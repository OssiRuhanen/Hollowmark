//! Building, stalls, withdrawals, commands, repairs, hiring, motions, voyages, credit.

use super::*;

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
pub(super) fn treasury_of(people: &str) -> String {
    if people.starts_with("The ") { format!("{people}' treasury") } else { format!("the {people} treasury") }
}

/// "A guarding bone knight" at the head of a sentence.
pub(super) fn cap_first(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}

/// "the Ashford Folk council", "The Crimson Pact council" (not "The The Crimson Pact").
pub fn council_of(people: &str) -> String {
    if people.starts_with("The ") { format!("{people} council") } else { format!("the {people} council") }
}

/// "the Ashford Folk stockpile", "The Grey Wardens' stockpile".
pub(super) fn stockpile_of(people: &str) -> String {
    if people.starts_with("The ") { format!("{people}' stockpile") } else { format!("the {people} stockpile") }
}

/// The fee for a use goes to the owner, or to its people's treasury when it is theirs in common.
pub(super) fn pay_fee(world: &mut World, content: &Content, cid: &str, b: &Building, log: &mut Log) {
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
pub(super) fn build(world: &mut World, content: &Content, cid: &str, building: String, owner: String, why: &str, log: &mut Log) -> Result<(), String> {
    let tick = world.tick;
    let c = world.characters[cid].clone();
    let here = c.place.clone();
    let me = world.char_name(&c.id);
    // Ansel tried to found a 'table' and a 'ledger_table' five times, told to pick from a
    // night list his day view never showed (session 396).
    let Some(b) = content.buildings.get(&building).cloned() else {
        // A standing building's number: Jack's "#140820" (the Pact's great granary) and "#109102" (its thieves'
        // guild), Mikey's harvest hall at 70% and four more were told "no building type ''" in sessions 2560-2588.
        if let Ok(id) = building.trim_start_matches('#').parse::<u64>() {
            let s = building_here(world, content, &here, id)?;
            let mend = if s.condition < 80.0 && s.faction.as_deref() == Some(c.faction.as_str()) { "mend it with \"repair a building here\"" } else { "it wants no mending" };
            return Err(format!("the {} #{id} stands ({:.0}%): {mend}, or raise it with upgrade; a foundation names a kind, laid anew", content.building_name(&s.kind), s.condition));
        }
        // Velora, no builder, planned her own house three nights and guessed 'pleasure_house' and
        // 'private_house', told she could found none here, as the list asked for a builder's (session 1581);
        // one who is no builder lays their own, and the id the guess holds says why it does not rise here.
        let mine = set_aside(content, &c, "build").is_some().then_some(cid);
        let ok: Vec<&str> = content.buildings.keys().filter(|id| build_blocker_for(world, content, &c, &here, id, mine).is_none()).map(|s| s.as_str()).collect();
        let near = content.buildings.keys().filter(|id| building.contains(id.as_str())).max_by_key(|id| id.len())
            .and_then(|id| build_blocker_for(world, content, &c, &here, id, mine).map(|why| format!("; the {} is '{id}', and {why}", content.buildings[id].name)))
            .unwrap_or_default();
        return Err(if ok.is_empty() { format!("no building type '{building}', and you can found none here{near}") }
            else { format!("no building type '{building}'{near}; here you can found: {}", ok.join(", ")) });
    };
    if in_enemy_home(world, &c) {
        return Err("you cannot build in an enemy settlement".into());
    }
    // A commission is raised in its host's name, in common, with their stores.
    let taken = commission(world, &c, |p| p.site == 0 && p.build == building).map(|p| (p.id, p.by.clone()));
    if let Some((id, _)) = taken {
        take_up(world, cid, id);
    }
    let host = taken.map(|t| t.1);
    let c = for_host(c, &host);
    let owner = if host.is_some() { String::new() } else { owner };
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
    let same = world.places[&here].sites.iter().find(|s| s.kind == building && s.upgrade.is_none() && s.faction.as_deref() == Some(&c.faction) && s.owner == owner).map(|s| s.id);
    if let Some(site) = same.or_else(|| begun_site(world, &here, &building, &c.faction, &b).map(|s| s.id)) {
        let hours = (b.work as u64).min(4);
        log.push(tick, "work", Some(&here), &[cid], format!("{me} joins the work on the {} already begun here.", b.name));
        start(world, cid, Action::Work { site, hours: hours as u32 }, format!("building a {}", b.name), hours, why, Bag::new());
        return Ok(());
    }
    if let Some(why) = build_blocker_for(world, content, &c, &here, &building, owner.as_deref()) {
        return Err(why);
    }
    // One construction waiting on materials at a time, or free foundations would fill every plot.
    let cost = World::priced(content, &b, 0, &world.top_paths(content, &c.faction));
    if let Some(w) = own_waiting_site(world, &c, &here).filter(|_| !bag_has(&usable_bag(world, &c), &cost)) {
        return Err(format!("the {} #{} you laid here still wants {}; work on it or bring materials before laying another foundation without them",content.building_name(&w.kind), w.id, content.bag_text(&w.needed)));
    }
    if let Some(o) = owner.as_ref().filter(|_| b.stash > 0) {
        home_blocker(world, content, &world.characters[o])?;
    }
    lay_site(world, content, cid, why, log, &building, None, owner, &cost, b.work, host.as_deref());
    Ok(())
}

/// Begin raising one of one's buildings here a level, or join the work on it.
pub(super) fn upgrade(world: &mut World, content: &Content, cid: &str, building: u64, why: &str, log: &mut Log) -> Result<(), String> {
    let tick = world.tick;
    let c = world.characters[cid].clone();
    let here = c.place.clone();
    let me = world.char_name(&c.id);
    if in_enemy_home(world, &c) {
        return Err("you cannot build in an enemy settlement".into());
    }
    let b = building_here(world, content, &here, building)?;
    let def = content.buildings[&b.kind].clone();
    let taken = commission(world, &c, |p| p.site == 0 && p.build == format!("#{building}")).map(|p| (p.id, p.by.clone()));
    if let Some((id, _)) = taken {
        take_up(world, cid, id);
    }
    let host = taken.map(|t| t.1);
    let c = for_host(c, &host);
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
        // Velori "joined" the saw pit's upgrade at Cinder Wood twice, 4h each, though it had all the
        // work its 158 missing stone allowed and he brought none (w1, session 1784): joining is
        // working, which brings what one carries and is refused on a site that waits on goods.
        begin_here(world, content, cid, Action::Work { site, hours: (def.work as u32).min(4) }, why, log)?;
        log.push(tick, "work", Some(&here), &[cid], format!("{me} joins the work on upgrading the {}.", def.name));
        return Ok(());
    }
    if b.level >= def.top_level() {
        return Err(format!("the {} is already at the highest level ({})", def.name, def.top_level()));
    }
    // One raising of a kind at a time a place, as one foundation (begun_site): naming "great foundry"
    // picks the lowest copy whose upgrade is not stalled, so each try laid a fresh one beside the
    // stalled, and the Pact stood 8 Great Foundry upgrades at Bloodbriar on 2,600 clay, the Library 4
    // Great Granaries on 3,000 stone, none finished (fix wake 2204). Joining it says what it waits on.
    if def.stash == 0 && let Some(site) = world.places[&here].sites.iter().find(|s| s.kind == b.kind && s.upgrade.is_some() && s.faction.as_deref() == Some(c.faction.as_str())).map(|s| s.id) {
        begin_here(world, content, cid, Action::Work { site, hours: (def.work as u32).min(4) }, why, log)?;
        log.push(tick, "work", Some(&here), &[cid], format!("{me} joins the work on raising the {} #{site}, the one of its kind already rising here.", def.name));
        return Ok(());
    }
    if let Some(why) = no_need(world, content, &c, &here, &b.kind, b.owner.as_deref(), Some(&b)) {
        return Err(why);
    }
    let lvl = skill_level(&c, "building");
    if lvl < def.min_skill {
        return Err(format!("upgrading a {} needs building level {} (yours {lvl})", def.name, def.min_skill));
    }
    lay_site(world, content, cid, why, log, &b.kind, Some(&b), b.owner.clone(), &World::priced(content, &def, b.level, &world.top_paths(content, &c.faction)), def.work * b.level, host.as_deref());
    Ok(())
}

/// Set out, price or take back goods on one's stall here, or empty its till.
pub(super) fn stall(world: &mut World, content: &Content, cid: &str, mut put: Bag, mut prices: Bag, mut take: Bag, name: String, log: &mut Log) -> Result<(), String> {
    // Keepers list every ware with 0 for "none of it" ({"put": {"bread": 0, "flour": 0}},
    // take {"linen": 0} beside put 12 linen): nine stalls failed so in session 183.
    put.retain(|_, v| *v > 0);
    take.retain(|_, v| *v > 0);
    // A ware put out with no price, or priced 0, is cried at the going price: some 45 stalls
    // failed asking for one in sessions 1500-1530 (Aurelia's fish, Seraphine Voss's dye-snare,
    // Mikey's water at 0 sank his whole stall of bread, fish and planks).
    // Will took his 4 sun-loaf off with price 0 beside it and was told to take it off (session 2364).
    prices.retain(|k, v| *v > 0 || !(put.contains_key(k) || take.contains_key(k)));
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
    // What the armoury lent is the people's: it goes on no stall (chat note 302.1).
    // Nor what one fights with (worn_kept).
    let mut have: Bag = c.inventory.iter().map(|(k, n)| (k.clone(), n.saturating_sub(c.lent.get(k).copied().unwrap_or(0) + worn_kept(content, &c, k) as u32))).filter(|(_, n)| *n > 0).collect();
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
        // Will stored his bread at 21:00, then twice asked his empty stall for it, told only "your
        // stall holds only nothing" (session 2368): say where it went, as give and deposit do.
        let pack = if held.is_empty() { gone_from_pack(world, content, &c, &take_asked) } else { format!("; the {} you carry is in your pack already", content.bag_text(&held)) };
        let holds = if st.goods.is_empty() { "nothing".to_string() } else { format!("only {}", stall_wares(content, &st)) };
        return Err(format!("your stall holds {holds}{pack}"));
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
    for k in put.keys() {
        if !st.prices.contains_key(k) {
            st.prices.insert(k.clone(), going_price(world, content, k).max(1));
        }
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
/// (session 747); the return then stays, so the loop still ends. Only what the store still holds:
/// Iven was told to leave a stored vaulted arch there, the building had taken it, and he gave it
/// three times more to the store (session 1056).
pub(super) fn stock_back(world: &World, content: &Content, c: &Character, items: &mut Bag) -> Bag {
    let store = world.factions.get(&c.faction).map(|f| &f.stockpile);
    // A private building here takes only carried goods, so taking out what it still wants undoes nothing:
    // Artefici stored 3 bought stone, then the lighthouse option "take 3 stone from your people's stores"
    // failed twice on this rule (session 2048), as it had some 18 times since session 1900.
    let sites = world.places.get(&c.place).map(|p| p.sites.as_slice()).unwrap_or(&[]);
    let back = |k: &String| {
        if sites.iter().any(|s| own_site(content, s) && s.needed.contains_key(k)) {
            return 0;
        }
        let food = content.items.get(k).is_some_and(|d| d.hunger > 0 || d.thirst > 0);
        let m = c.mind.stocked.get(k).filter(|m| k != COINS && (!food || m.3) && m.1 && world.tick < m.0 + 6);
        m.map_or(0, |m| m.2).min(store.and_then(|s| s.get(k)).copied().unwrap_or(0))
    };
    let undone: Bag = items.iter().map(|(k, v)| (k.clone(), back(k).min(*v))).filter(|(_, n)| *n > 0).collect();
    for (k, n) in &undone {
        bag_take(items, k, *n);
    }
    undone
}

pub(super) fn stock_moved(world: &mut World, cid: &str, items: &Bag, putting: bool) {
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

/// A tally-slate in the store counts each member's take less what they put in, at the goods' worth:
/// Corvin Shadeblade's idea, to see who skims the common chest (session 955). Gone, its count is wiped.
pub(super) fn tally(world: &mut World, content: &Content, cid: &str, items: &Bag, putting: bool) {
    let Some(f) = world.factions.get_mut(&world.characters[cid].faction) else { return };
    if !f.stockpile.iter().any(|(k, n)| *n > 0 && content.items.get(k).is_some_and(|d| d.tallies)) {
        f.tally.clear();
        return;
    }
    let worth: i64 = items.iter().map(|(k, n)| *n as i64 * if k == COINS { 1 } else { content.items.get(k).map_or(0, |d| d.value as i64) }).sum();
    *f.tally.entry(cid.to_string()).or_default() += if putting { -worth } else { worth };
}

/// Take goods (and, under a leader, coins) from one's people's stockpile.
pub(super) fn withdraw(world: &mut World, content: &Content, cid: &str, items: Bag, log: &mut Log) -> Result<(), String> {
    let tick = world.tick;
    let c = world.characters[cid].clone();
    let here = c.place.clone();
    let me = world.char_name(&c.id);
    bag_parse_check(content, &items)?;
    let alone = world.rules(&c);
    // Will stored his seed wheat, then took it out again five times to keep it "at home" in his
    // house, which takes only coins (session 1323): the store here is where home goods lie.
    let house = home_of(world, content, cid).filter(|(p, _)| *p == here).map_or(String::new(), |(_, h)| format!("; goods kept at home lie here in your people's store (your house #{} takes only coins), so they are at home already", h.id));
    let f = world.factions.get_mut(&c.faction).ok_or("you have no faction")?;
    if f.home != here {
        return Err("the stockpile is at your home settlement".into());
    }
    if tick < c.barred {
        return Err(format!("your people's store is shut to you until {}: you robbed your own; buy, order, or ask kin for what you need", clock(c.barred)));
    }
    // Raivo asked twice for "boxwood dice" for his inn, offered the store's one boxwood dice of Endurance
    // (wood_dice@4948), and was told it held none (session 2396): a plain name takes a rolled piece.
    let mut items: Bag = items.into_iter().map(|(k, n)| match f.stockpile.get(&k) {
        Some(h) if *h > 0 => (k, n),
        _ => (f.stockpile.iter().find(|(g, h)| **h > 0 && g.split_once('@').is_some_and(|(b, _)| b == k)).map(|(g, _)| g.clone()).unwrap_or(k), n),
    }).collect();
    let mut coins = items.get(COINS).copied().unwrap_or(0);
    // Corvin asked the treasury's coins with his smoke pot and vinegar and got neither, and the
    // Brotherhood asked its treasury 38 times in sessions 1370-1377: goods asked with coins still go.
    let mut kept = "";
    if coins > 0 && !alone {
        if items.keys().any(|k| k != COINS) {
            items.remove(COINS);
            coins = 0;
            kept = if f.governance == "despot" { " (no coins: only the ruler spends the treasury)" } else { " (no coins: the treasury is spent only by a council's pay motion)" };
        } else if f.governance == "despot" {
            return Err("only your ruler spends the treasury".into());
        } else {
            return Err(format!("the treasury is spent only by council vote: propose a payment (motion pay, to, coins); the council meets at {}", next_council(world)));
        }
    }
    if f.treasury < coins {
        return Err(format!("the treasury holds only {} coins", f.treasury));
    }
    // What the stockpile holds of what was asked is taken: Jory's twelve bandages stayed
    // in a store of 205 because it had no salve, and half of all withdrawals failed (session 158).
    let undone = stock_back(world, content, &c, &mut items);
    if items.is_empty() {
        return Err(format!("you stored {} in the stockpile within the last few hours: leave it there; a craft here draws on the stockpile without taking it out{house}", content.bag_text(&undone)));
    }
    // Jaquki took 1 bread an hour eight times and put the 7 back, Jack the same with cooked fish,
    // Pete his kit five times (session 783): what was taken and is still carried is not taken again.
    // Asking more than one carries is not taking it twice: Pete took the store's last iron ore, asked 4 more
    // for a bloom of 5 and was told he "took 4 and carries it still" four times (session 927).
    let taken = |k: &String, n: u32| c.mind.stocked.get(k).filter(|m| !m.1 && tick < m.0 + 6 && c.inventory.get(k).copied().unwrap_or(0) >= m.2.max(n));
    if coins == 0 && items.iter().all(|(k, n)| taken(k, *n).is_some()) {
        let at = items.iter().filter_map(|(k, n)| taken(k, *n)).map(|m| m.0).max().unwrap_or(tick);
        stored_done(world, content, cid, &items);
        return Err(format!("you took {} from the stockpile at {}:00 already and carry it still: taking it again would take it twice; you eat and drink from your pack by yourself, and at home from the stockpile itself, so do the next thing", content.bag_text(&items), hour_of(at)));
    }
    // Jack asked the empty store four times for the sword in his own chest beside it, and Raivo for the
    // planks in his house (session 1389): what the store lacks comes out of one's own home or chest here.
    let own = own_goods(world, &c);
    let stock = &world.factions[&c.faction].stockpile;
    let mine: Bag = items.iter().filter(|(k, _)| *k != COINS).map(|(k, v)| {
        let stored = own.get(k).copied().unwrap_or(0).saturating_sub(c.inventory.get(k).copied().unwrap_or(0));
        (k.clone(), v.saturating_sub(stock.get(k).copied().unwrap_or(0)).min(stored))
    }).filter(|(_, n)| *n > 0).collect();
    let mine = content.fit(&c.inventory, &mine)?;
    let own_text = if mine.is_empty() { String::new() } else { format!("{} out of their own {}", content.bag_text(&mine), if home_here(world, &c).is_some() { "home" } else { "chest" }) };
    for (k, n) in &mine {
        draw_stored(world, cid, k, *n);
        bag_add(&mut world.characters.get_mut(cid).unwrap().inventory, k, *n);
        bag_take(&mut items, k, *n);
    }
    let c = world.characters[cid].clone();
    if !mine.is_empty() && coins == 0 && items.keys().all(|k| k == COINS) {
        log.push(tick, "withdraw", Some(&here), &[cid], format!("{me} takes {own_text}."));
        return Ok(());
    }
    let f = world.factions.get_mut(&c.faction).unwrap();
    let held = |k: &String| f.stockpile.get(k).copied().unwrap_or(0);
    let goods: Bag = items.iter().filter(|(k, _)| *k != COINS && held(k) > 0).map(|(k, v)| (k.clone(), (*v).min(held(k)))).collect();
    let none: Vec<String> = items.iter().filter(|(k, v)| *k != COINS && held(k) < **v).map(|(k, _)| content.item_name(k)).collect();
    // Corvin twice asked his store for the loaded dice in his own pack, meaning to sell them to it, and its
    // wagons went out buying dice (session 2544): what one carries is not asked of the store.
    let carried: Vec<&String> = items.keys().filter(|k| *k != COINS && held(k) == 0 && c.inventory.get(*k).is_some_and(|n| *n > 0)).collect();
    // Its wagons buy what was asked in vain (economy::rules).
    for (k, v) in items.iter().filter(|(k, v)| *k != COINS && held(k) < **v && !carried.contains(k) && content.items.get(*k).is_some_and(|d| d.value > 0) && !unique(content, k)) {
        let e = f.asked.entry(k.clone()).or_insert(0);
        *e = (*e).max(*v).min(ASKED_MOST);
    }
    if goods.is_empty() && coins == 0 && mine.is_empty() {
        // Merrin asked an empty store for iron tools four times while Vel held 23 (session 402).
        if !carried.is_empty() {
            let had: Bag = carried.iter().map(|k| ((*k).clone(), c.inventory[*k])).collect();
            return Err(format!("the stockpile holds no {}, and you carry {} yourself: to put them in the store (or sell them to its treasury), deposit them; to use them, they are at hand already", none.join(", no "), content.bag_text(&had)));
        }
        let c = &world.characters[cid];
        let mut e = format!("the stockpile holds no {}: it must be gathered, made or bought first", none.join(", no "));
        for k in items.keys().filter(|k| *k != COINS) {
            if let Some(st) = content.items.get(k).and_then(|d| d.serves.as_deref()) && let Some(w) = kit_at_hand(world, content, c, st) {
                return Err(format!("{e}; but {w}: work that needs a {st} goes now, with no need to take one"));
            }
            e += &broken_note(world, content, c, k);
            e += &where_to_get(world, content, c, k, false);
        }
        return Err(e);
    }
    // Beard and Will, packs full of stone, failed 4 times to take the store's clay for the Pact's great
    // foundries beside it (session 2064; 19 site takes so in 20 sessions): what a site of one's people
    // here wants goes into it straight from the store when the pack has no room for it. A stand-in
    // the take named stays in the store: Seraphine's 413 plank and a wattle panel for the crafts
    // guildhall failed 3 times on a full pack, as the panel was not on the site's list (session 2248).
    if coins == 0 && content.cut(content.room(&c.inventory), &goods) != goods
        && let Some(s) = world.places.get_mut(&here).unwrap().sites.iter_mut().find(|s| s.faction.as_ref() == Some(&c.faction) && goods.keys().any(|k| s.needed.contains_key(k)))
    {
        let put: Bag = goods.iter().filter(|(k, _)| s.needed.contains_key(*k)).map(|(k, v)| (k.clone(), (*v).min(s.needed[k]))).collect();
        for (k, v) in &put {
            bag_take(&mut s.needed, k, *v);
        }
        if !s.hands.iter().any(|h| h == cid) {
            s.hands.push(cid.to_string());
        }
        let rest = if s.needed.is_empty() { String::new() } else { format!("; it still wants {}", content.bag_text(&s.needed)) };
        let text = format!("{me}, their pack full, has {} carried from the stockpile straight into the {} #{}{rest}.", content.bag_text(&put), content.building_name(&s.kind), s.id);
        let f = world.factions.get_mut(&c.faction).unwrap();
        for (k, v) in &put {
            bag_take(&mut f.stockpile, k, *v);
        }
        log.push(tick, "supply", Some(&here), &[cid], text);
        return Ok(());
    }
    let goods = content.fit(&c.inventory, &goods)?;
    let sold = store_sells(world, content, cid, &goods);
    let f = world.factions.get_mut(&c.faction).unwrap();
    let mut items = goods.clone();
    if coins > 0 {
        items.insert(COINS.into(), coins);
    }
    f.treasury -= coins;
    for (k, v) in &goods {
        bag_take(&mut f.stockpile, k, *v);
    }
    let me_c = world.characters.get_mut(cid).unwrap();
    char_give(me_c, &items);
    me_c.declined.retain(|k| !goods.contains_key(k));
    for (k, v) in &goods {
        bag_add(&mut me_c.drawn, k, *v);
    }
    stock_moved(world, cid, &goods, false);
    tally(world, content, cid, &items, false);
    // A treasure leaving the store is marked there, with the taker's name if another of the people saw it:
    // Bennet carried three of the Brotherhood's relics to the Library and nobody could know (Nov 4 2026).
    let witness = world.characters.values().find(|o| o.id != cid && o.alive && !o.asleep && o.faction == c.faction && o.place == here && !travelling(o)).map(|o| o.id.clone());
    let f = world.factions.get_mut(&c.faction).unwrap();
    for k in goods.keys().filter(|k| content.items.get(*k).is_some_and(|d| d.renown > 0)) {
        f.taken.retain(|t| &t.item != k);
        let (by, seen_by) = witness.as_ref().map_or((String::new(), String::new()), |w| (cid.to_string(), w.clone()));
        f.taken.push(crate::state::Taken { item: k.clone(), tick, by, seen_by });
    }
    if f.taken.len() > 8 {
        f.taken.remove(0);
    }
    let short = if none.is_empty() { String::new() } else { format!(" (it had no more {})", none.join(", ")) };
    let taken = [(!items.is_empty()).then(|| format!("{} from the stockpile{short}{kept}", bag_text_coins(content, &items))), (!own_text.is_empty()).then_some(own_text)];
    let paid = if sold > 0 { format!(", and paid {sold} coins into its treasury, as the store held few") } else { String::new() };
    log.push_data(tick, "withdraw", Some(&here), &[cid], format!("{me} takes {}{paid}.", taken.into_iter().flatten().collect::<Vec<_>>().join(" and ")), json!({"paid": sold}));
    Ok(())
}

/// Give the minions one commands a new order.
pub(super) fn command(world: &mut World, content: &Content, cid: &str, order: String, place: String, item: String, count: u32, kind: String, log: &mut Log) -> Result<(), String> {
    let tick = world.tick;
    let c = world.characters[cid].clone();
    let here = c.place.clone();
    let me = world.char_name(&c.id);
    if !can_command(world, &c) {
        return Err("you cannot command any minions".into());
    }
    // Jaquki sent kind "stone" to a militia and a sellsword, others "minions", "hired", "hire_hand", "quarry",
    // "fish": no minion matched, so ~30 orders since tick 140000 failed "none has the wits", each kind
    // listed as gathering anything (session 1629). A kind one commands none of is the one sharing a word
    // ("hired" is a hired hand), else all of them; dismissing still names one.
    let mine: BTreeSet<String> = world.creatures.iter().filter(|m| commands(world, &c, m)).map(|m| m.kind.clone()).collect();
    let kind = if kind.is_empty() || mine.contains(&kind) { kind } else {
        let words = |s: &str| s.split('_').map(|w| w.trim_end_matches('s').to_string()).filter(|w| w.len() > 2).collect::<Vec<_>>();
        let asked = words(&kind);
        match mine.iter().find(|k| words(k).iter().any(|w| asked.iter().any(|a| w.starts_with(a.as_str()) || a.starts_with(w.as_str())))) {
            Some(k) => k.clone(),
            None if order == "dismiss" => return Err(format!("you command no {kind}; your minions are {}", mine.iter().map(|k| k.replace('_', " ")).collect::<Vec<_>>().join(", "))),
            None => String::new(),
        }
    };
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
    let mut moved = String::new();
    let new = match order.as_str() {
        "gather" => {
            // Ted and Jaquki sent sellswords for wood to spent Bloodbriar, Corvin for clay to the Swarm-Elm
            // and Bennet for fish to "the_weirs" (session 1680), each refused and told where it lay: the
            // order goes to the nearest place that holds it, as a minion finding its source spent goes on.
            // Adanneon's oarsmen were sent from the held saw-pits of Ashford and the Raft-Jam to the mill's
            // carpentry plank, and refused 7 times as lacking "the wits" while the Fir Windthrow lay open to
            // their woodcutting (session 2104): they go where they can gather it, if any such place there is.
            let theirs = |s: &str| world.creatures.iter().any(|m| commands(world, &c, m) && (kind.is_empty() || m.kind == kind) && world.creature_kinds.get(&m.kind).is_none_or(|k| k.can_gather(s)));
            let open = |pid: &String, wits: bool| world.places[pid].resources.iter().any(|r| r.def.item == item && r.def.stock >= 1.0 && held_from(world, &c, pid, r).is_none() && (!wits || theirs(&r.def.skill)));
            let anywhere = world.places.keys().any(|pid| open(pid, true) && beyond_leash(world, content, &c, &kind, pid).is_ok());
            let holds = |pid: &String| open(pid, anywhere);
            let place = if world.places.contains_key(&place) && holds(&place) { place } else {
                let hours = world.distances(&here, &c.id);
                let near = world.places.keys().filter(|pid| holds(pid) && beyond_leash(world, content, &c, &kind, pid).is_ok())
                    .filter_map(|pid| hours.get(pid).copied().or((*pid == here).then_some(0)).map(|h| (h, pid.clone()))).min();
                match near {
                    Some((h, to)) => {
                        // Artefici's archers could not saw Ashford's 3 plank, told "Ashford holds none".
                        let some = world.places.get(&place).is_some_and(|p| p.resources.iter().any(|r| r.def.item == item && r.def.stock >= 1.0));
                        let none = if some { "has none they may gather" } else { "holds none" };
                        moved = format!(" ({} {none}, so they go to {}, {h}h from here)", world.place_name(&place), world.place_name(&to));
                        to
                    }
                    None => place,
                }
            };
            let p = world.places.get(&place).ok_or(format!("'{place}' is not a place"))?;
            // Raivo sent his quarrymen for wood to Ashford and Ashford Fields 5 times in session 1248,
            // told where stone, clay and ore lay but never where wood grows, nor that his store held 85.
            let grows_at = |ok: &dyn Fn(&str) -> bool| {
                let hours = world.distances(&here, &c.id);
                let mut at: Vec<(u64, String)> = world.places.iter()
                    .filter(|(pid, q)| **pid != place && q.resources.iter().any(|r| r.def.item == item && r.def.stock >= 1.0 && held_from(world, &c, pid, r).is_none() && ok(&r.def.skill)))
                    .filter_map(|(pid, q)| hours.get(pid).copied().or((*pid == here).then_some(0)).filter(|_| beyond_leash(world, content, &c, &kind, pid).is_ok()).map(|h| (h, format!("{} [{pid}] {h}h", q.name))))
                    .collect();
                at.sort();
                at.into_iter().take(3).map(|(_, t)| t).collect::<Vec<_>>().join(", ")
            };
            if !p.resources.iter().any(|r| r.def.item == item) {
                let held = world.factions.get(&c.faction).and_then(|f| f.stockpile.get(&item)).copied().unwrap_or(0);
                let name = content.item_name(&item);
                let mut s = format!("there is no {name} at {}", p.name);
                let at = grows_at(&|_| true);
                if !at.is_empty() {
                    s += &format!("; {name} grows at {at}");
                } else if !world.places.values().any(|q| q.resources.iter().any(|r| r.def.item == item)) {
                    // The Pact sent minions to gather wax candle for its envoys' court 13 times in session
                    // 2108 (Bloodbriar, Spice Isle), never told no place yields it, nor who makes or keeps it.
                    // A find is no made good: the League's folk ordered minions to sunwheat ears 11 times
                    // in session 2130, each told it "is made, not gathered" beside where it is found.
                    let how = if content.items.get(&item).is_some_and(|d| d.found.is_some()) { "minions never turn it up: one's own hands find it" } else if content.wild.values().any(|d| d.loot.contains_key(&item)) { "beasts give it when slain" } else { "it is made, not gathered" };
                    s += &format!("; no place yields {name}: {how}{}", where_to_get(world, content, &c, &item, false));
                    return Err(s);
                }
                if held >= crate::creatures::STOCK_ENOUGH {
                    s += &format!("; your people's stockpile holds {held} {name} already: draw on it");
                } else {
                    let lacks = minion_wants(world, content, &c, &kind);
                    if !lacks.is_empty() {
                        s += &format!("; your people's stockpile lacks {}", lacks.join(", "));
                    }
                }
                return Err(s);
            }
            // The voice's less and hold stop them within the hour (creatures::step), so say it here.
            let f = &world.factions[&c.faction];
            if f.produce.get(&item).is_some_and(|w| *w < 0) {
                let lacks = minion_wants(world, content, &c, &kind);
                let other = if lacks.is_empty() { String::new() } else { format!("; it lacks {}", lacks.join(", ")) };
                // The Brotherhood set stone less holding 1,219; with none left, Adanneon, Velora and Corvin
                // sent hands after it 28 times in sessions 1682-1701 for the harbour and guild, never told
                // how a less is lifted (w1).
                let held = f.stockpile.get(&item).copied().unwrap_or(0);
                let lift = if held < crate::creatures::STOCK_ENOUGH {
                    format!("; your store holds {held}: gather it yourself, buy it, or lift the less in council: propose motion produce, rule \"{item}=normal\" (or \"{item}=hold 200\": gathered only while the store holds fewer)")
                } else { String::new() };
                return Err(format!("your people's voice wants less {} gathered, so they would quit within the hour{lift}{other}", content.item_name(&item)));
            }
            if let Some(n) = f.hold.get(&item).filter(|n| f.stockpile.get(&item).copied().unwrap_or(0) >= **n) {
                return Err(format!("your people's voice would have the store hold about {n} {} and it holds that already, so they would quit within the hour", content.item_name(&item)));
            }
            // A full store takes nothing more: Mordekai sent his knights for bones four times and each time
            // they stopped within the hour, never told why (session 315).
            if crate::creatures::no_room(world, content, &c.faction, &item) {
                let (n, cap) = (world.stock_held(&c.faction, content), world.stock_capacity(&c.faction, content));
                // A drawn good stops at STOCK_ENOUGH long before the store fills: Iven, Vittoria, Jack and
                // others sent hands for water 8 times since tick 200000, told the store was full at 2,922 of
                // 96,160 (w1, session 2348).
                let held = f.stockpile.get(&item).copied().unwrap_or(0);
                if n < cap && content.items.get(&item).is_some_and(|d| d.drawn) {
                    return Err(format!("{} is drawn fresh where it is needed, and your people's store holds {held} already, so they would quit within the hour: draw it yourself, or set them to other work", content.item_name(&item)));
                }
                let most = f.stockpile.iter().filter(|(k, _)| *k != COINS).max_by_key(|(_, v)| **v).map_or(String::new(), |(k, v)| format!(", most of it {v} {}", content.item_name(k)));
                return Err(format!("your people's stockpile is full ({n} of {cap} items{most}), so they would quit within the hour: build a storehouse, or use or sell what it holds; a site at home that wants {} takes it past full", content.item_name(&item)));
            }
            if p.resources.iter().filter(|r| r.def.item == item).map(|r| r.def.stock).sum::<f32>() < 1.0 {
                // The Brotherhood's 7 minions sat at the spent Saw-Mill (6 plank a day) and three leaders
                // ordered them there again, never told plank is sawn from wood, 100 lying at the Blackthorn (session 1134).
                let grows = |k: &String| world.places.values().any(|q| q.resources.iter().any(|r| &r.def.item == k && r.def.regen_per_day > 0.0));
                let made = content.recipes.iter().filter(|(_, r)| r.outputs.contains_key(&item) && r.station.is_none() && r.inputs.len() == 1 && r.inputs.keys().all(grows)).min_by_key(|(_, r)| r.min_skill);
                let then = made.map_or(String::new(), |(rid, r)| {
                    let k = r.inputs.keys().next().unwrap();
                    format!("; {} is made by {rid} from {}: send them for {} and craft it{}", content.item_name(&item), content.bag_text(&r.inputs), content.item_name(k), where_to_get(world, content, &c, k, false))
                });
                // The Pact sent sellswords 3 times to the spent Split Crag for stone (session 1641), 293 lying
                // at the Old Barrow, and were told only that an enemy stockpile may hold some.
                let at = grows_at(&|_| true);
                let still = if at.is_empty() { String::new() } else { format!("; {} still lies at {at}", content.item_name(&item)) };
                // The Pact sent hands to the spent Mirelake clay 5 times in session 2168, told an enemy
                // stockpile may hold some, while Ashford's store held 32 and the Brotherhood's Rustwater 120.
                let regen: f32 = p.resources.iter().filter(|r| r.def.item == item).map(|r| r.def.regen_per_day).sum();
                let grows = if regen >= 1.0 { format!(" (it grows back about {regen:.0} a day; hands sent there already wait on it)") } else { String::new() };
                let elsewhere = where_to_get(world, content, &c, &item, false);
                let other = if elsewhere.is_empty() && still.is_empty() { "; an enemy stockpile may hold some".to_string() } else { elsewhere };
                return Err(format!("{} has no {} left to gather{grows}{still}{then}{other}", p.name, content.item_name(&item)));
            }
            if let Some(why) = p.resources.iter().filter(|r| r.def.item == item).map(|r| held_from(world, &c, &place, r)).collect::<Option<Vec<_>>>().and_then(|v| v.into_iter().next()) {
                return Err(format!("the {item} at {} is {why}", p.name));
            }
            // A hound does not quarry stone: each kind gathers only what it has the wits for.
            let skills: BTreeSet<&str> = p.resources.iter().filter(|r| r.def.item == item).map(|r| r.def.skill.as_str()).collect();
            let able = |m: &Creature| world.creature_kinds.get(&m.kind).is_none_or(|k| skills.iter().any(|s| k.can_gather(s)));
            let skill = skills.iter().copied().collect::<Vec<_>>().join(" or ");
            if !world.creatures.iter().any(|m| commands(world, &c, m) && (kind.is_empty() || m.kind == kind) && able(m)) {
                let can: Vec<String> = world.creatures.iter().filter(|m| commands(world, &c, m)).filter_map(|m| world.creature_kinds.get(&m.kind)).map(|k| format!("a {} {}", k.name, k.gathers.as_ref().map_or("gathers anything".into(), |g| if g.is_empty() { "gathers nothing".into() } else { format!("gathers only by {}", g.join(", ")) }))).collect::<BTreeSet<_>>().into_iter().collect();
                // Vittoria sent oarsmen 7 times for the lighthouse's stone at Isola Ardente, quarried there
                // only from a ship, never told where stone lay for their mining (session 2072).
                let at = grows_at(&theirs);
                let there = if at.is_empty() { String::new() } else { format!("; they can gather {} at {at}", content.item_name(&item)) };
                return Err(format!("none of your minions has the wits to gather {item} ({skill}): {}{there}", can.join("; ")));
            }
            Order::Gather { place: place.clone(), item: item.clone(), mend: false }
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
        "patrol" => Order::Patrol,
        "raid" => {
            let target = world.factions.iter().find(|(_, f)| f.home == place).map(|(k, _)| k.clone());
            match target {
                Some(t) if world.at_odds(&c.faction, &t) => Order::Raid { place: place.clone() },
                _ => return Err(format!("'{place}' is not the home of a people you are at war with or hold enemy")),
            }
        }
        _ => return Err("order must be gather, guard, mend, patrol, raid, idle or dismiss".into()),
    };
    if let Some(to) = order_place(&new) {
        beyond_leash(world, content, &c, &kind, to)?;
    }
    // Idle minions take new orders first, so "1 to gather bones, 1 to gather
    // stone" assigns two different skeletons (bug seen in session 1). Then the largest
    // group gives: "8 to hold Grey Quarry" emptied Old Barrow, not the 18 on the East Road
    // Verge, and Severine swapped the two holds 7 times (session 459).
    // Minions fetching for the mending are mending: Handyman's mend order called them home from the
    // Barrow's bones each hour, five times in a day (w1, session 1362).
    let on = |o: &Order| *o == new || (new == Order::Mend && matches!(o, Order::Gather { mend: true, .. }));
    let group = |o: &Order| world.creatures.iter().filter(|x| commands(world, &c, x) && &x.order == o).count();
    let mut ids: Vec<(bool, std::cmp::Reverse<usize>, u64)> = world
        .creatures
        .iter()
        // Minions already on this order are not taken again: "1 to hold Old Barrow"
        // took the quarry's guard, and Severine moved one skeleton back and forth 22 times (lab).
        .filter(|m| commands(world, &c, m) && !on(&m.order) && (kind.is_empty() || m.kind == kind))
        .filter(|m| match &new {
            Order::Gather { place, item, .. } => world.creature_kinds.get(&m.kind).is_none_or(|k| world.places[place].resources.iter().any(|r| &r.def.item == item && k.can_gather(&r.def.skill))),
            _ => true,
        })
        .filter(|m| order_place(&new).is_none_or(|to| beyond_leash(world, content, &c, &m.kind, to).is_ok()))
        .map(|m| (m.order != Order::Idle, std::cmp::Reverse(group(&m.order)), m.id))
        .collect();
    if ids.is_empty() && !kind.is_empty() && !world.creatures.iter().any(|m| commands(world, &c, m) && m.kind == kind) {
        return Err(format!("you command no {kind}"));
    }
    // A count is how many in all should have the order: Severine's "7 to hold Old Barrow", with 7
    // there already, pulled the 7 off Ashford Fields, and she swapped the two holds 9 times (session 435).
    let have = world.creatures.iter().filter(|m| commands(world, &c, m) && on(&m.order) && (kind.is_empty() || m.kind == kind)).count();
    // Severine sent "3 to hold Old Barrow" five times with her one skeleton already there, the
    // other 13 being Mordekai's; the bare "already has that order" never said whose they were (session 207).
    let theirs = || {
        let mut others: Vec<(String, usize)> = Vec::new();
        for m in world.creatures.iter().filter(|m| m.faction.as_deref() == Some(&c.faction) && !commands(world, &c, m)) {
            let o = m.owner.as_deref().and_then(|o| world.characters.get(o)).map_or("nobody".into(), |x| format!("{} [{}]", x.name, x.id));
            match others.iter_mut().find(|(n, _)| *n == o) {
                Some(e) => e.1 += 1,
                None => others.push((o, 1)),
            }
        }
        let list: Vec<String> = others.iter().map(|(o, n)| format!("{n} answer to {o}")).collect();
        if list.is_empty() { String::new() } else { format!("; of your people's other minions {}: ask them, or raise or hire more of your own", list.join(", ")) }
    };
    // Mordekai and Severine restated standing orders 30 times in sessions 470-473, and Nagash 55 times in
    // sessions 801-810, each refused, which dropped the deed planned next: a restated order stands, and says how to add.
    // Artefici's "gather wood, count 20" with his one quarryman on it was refused 3 times in session 1569, Ted's
    // "count 100" stone too: some 50 refusals since tick 140000, nearly all a goods amount put in count.
    // Beard's "10 to gather wood" with 30 on it and Corvin's "7 to guard home" with 12 there were refused as
    // restated, some 20 such since session 2610: a count below those on the order sends the rest to other work.
    if count != 0 && have > count as usize {
        let back: Vec<u64> = world.creatures.iter().filter(|m| commands(world, &c, m) && on(&m.order) && (kind.is_empty() || m.kind == kind)).map(|m| m.id).take(have - count as usize).collect();
        for m in world.creatures.iter_mut().filter(|m| back.contains(&m.id)) {
            m.order = Order::Idle;
        }
        log.push(tick, "command", Some(&here), &[cid], format!("{me} keeps {count} minions {} and sends {} to other work{moved}.", order_text(world, content, &new), back.len()));
        return Ok(());
    }
    if have > 0 && (ids.is_empty() || count != 0 && have >= count as usize) {
        let more = if !ids.is_empty() {
            format!(" (count is the total: count {} adds one)", have + 1)
        } else if count as usize > have {
            format!(" (count is how many minions, not how much they bring: you have no more to send{})", theirs())
        } else {
            String::new()
        };
        // Yet a restated order that stood took the hour: 70 of 148 commands in session 2092 were
        // restatements, Velora's 25 among them while her site waited on dripping. It is refused, so
        // the hour goes to a deed and three a day take the choice away; a deed named next still goes on.
        // Artefici asked plank at Ashford twice more after his archers went on to the Eel-Garth, never
        // told why the order he restated named another place (session 2136).
        return Err(format!("your orders stand already: {have} minions {}{moved}{more}; they keep at it unasked while you do other work", order_text(world, content, &new)));
    }
    if ids.is_empty() {
        return Err(format!("every minion you command already has that order: {}{}", order_text(world, content, &new), theirs()));
    }
    ids.sort();
    let take = if count == 0 { ids.len() } else { count as usize - have };
    // A master sends at most half the people's hands after one good, unless its voice marks it more: the
    // rest keep to the voice's marks and the spread of work (the user, Nov 19 2026: Velora sent all eight
    // after flax, Corvin "60" after plank, and the hands went as one herd, the marked goods ungathered).
    // Only hands count and are held back: sellswords gather only when sent, and Ashford's eight were
    // refused every gather as "0 of your people's 0 hands" (the bug hunt, Nov 20 2026).
    let hand = |id: u64| world.creatures.iter().find(|m| m.id == id).and_then(|m| world.creature_kinds.get(&m.kind)).is_some_and(|k| k.gathers.is_some() && k.gather_rate > 0.0);
    let mut room = usize::MAX;
    // A hand already on the good, moved to another place, adds none to it: Bennet's one stone hand
    // of two, sent from The Old Delving to stone nearer home, was refused 4 times in session 2080.
    let on_good = |id: u64| world.creatures.iter().find(|m| m.id == id).is_some_and(|m| matches!((&m.order, &new), (Order::Gather { item: i, .. }, Order::Gather { item: j, .. }) if i == j));
    if let Order::Gather { item, mend: false, .. } = &new {
        let fac = &world.factions[&c.faction];
        if !fac.produce.get(item).is_some_and(|w| *w > 0) {
            let hands = world.creatures.iter().filter(|m| m.faction.as_deref() == Some(c.faction.as_str()) && hand(m.id));
            let (all, on_it) = hands.fold((0usize, 0usize), |(a, o), m| (a + 1, o + matches!(&m.order, Order::Gather { item: i, .. } if i == item) as usize));
            room = all.div_ceil(2).saturating_sub(on_it);
            if room == 0 && ids.iter().all(|&(_, _, id)| hand(id) && !on_good(id)) {
                return Err(format!("{on_it} of your people's {all} hands already gather {}, half of them; the rest go where your people's voice marks (a council motion produce, rule \"{item}=more\", lets more go)", content.item_name(item)));
            }
        }
    }
    let chosen: Vec<u64> = ids.into_iter().map(|(_, _, id)| id).filter(|&id| !hand(id) || on_good(id) || room.checked_sub(1).map(|r| room = r).is_some()).take(take).collect();
    // Severine sent nine skeletons (36) at the Crossroads and all fell in one hour (lab).
    if let Order::Raid { place } = &new {
        let fid = world.factions.iter().find(|(_, f)| &f.home == place).map(|(k, _)| k.clone()).unwrap_or_default();
        let atk: i32 = world.creatures.iter().filter(|m| chosen.contains(&m.id) || m.order == new).map(|m| world.minion_strength(m)).sum();
        // They strike by night, so they are weighed against the store with its folk asleep.
        let def = settlement_defense(world, content, &fid, place) - home_folk(world, content, &fid, place);
        if !raid_winnable(atk, def) {
            return Err(format!("{} minions (strength {atk}) cannot beat {}'s defense {def} even by night with its folk asleep; send more (a guards motion hires sellswords), or hold a place outside it instead", chosen.len(), world.place_name(place)));
        }
    }
    for m in world.creatures.iter_mut().filter(|m| chosen.contains(&m.id)) {
        m.order = new.clone();
    }
    let n = chosen.len();
    log.push(tick, "command", Some(&here), &[cid], format!("{me} orders {n} minions: {}{moved}.", order_text(world, content, &new)));
    Ok(())
}

/// A building's state an hour of repair mends (before skill and tools), and the share of its cost a full mending takes.
pub const REPAIR_PER_HOUR: f32 = 5.0;
pub const REPAIR_SHARE: f32 = 0.05;
/// What a building wears each day.
/// 1 a day wore the whole valley to nothing (Oct 26 2026: 146 of 166 buildings at 0, every station
/// at half): keeping 166 buildings sound took 33 builder-hours a day that nobody gave.
pub const WEAR_PER_DAY: f32 = 0.25;
/// Of one good, the most a people's wagons go to buy because its folk asked the store in vain.
pub(super) const ASKED_MOST: u32 = 40;

/// What a building holds at least this many of is its bulk, which wears; fewer are fitted parts, which do not.
/// Each mending took one of every part, rounded up: a gaol's fetters, a stone pit's tools, a weir's rope
/// failed 17 repairs in 22 days, and an inn would have wanted paint and dice each time (Oct 27 2026).
pub const REPAIR_BULK: u32 = 20;

/// A building's bulk, which wears and is mended.
pub(super) fn fabric<'a>(content: &'a Content, kind: &str) -> impl Iterator<Item = (&'a String, &'a u32)> {
    content.buildings[kind].cost.iter().filter(|(k, v)| k.as_str() != COINS && **v >= REPAIR_BULK
        && content.items.get(k.as_str()).is_none_or(|i| i.hunger <= 0 && i.thirst <= 0))
}

/// The materials mending a building `mended` points takes: a share of its bulk.
/// Food and drink are a building's opening feast, not its fabric: the market court's 24 ale had every
/// hour's mending ask 1 ale, and Fuocanti walked Isola-Cinder Wood 17 times for it (session 1996).
pub fn mend_need(content: &Content, b: &Building, mended: f32) -> Bag {
    fabric(content, &b.kind).map(|(k, v)| (k.clone(), (*v as f32 * mended / 100.0 * REPAIR_SHARE).ceil() as u32)).filter(|(_, v)| *v > 0).collect()
}

/// Where a mending's materials come from: an owned building's from the pack, a common one's from the pack and the people's store here.
pub fn mend_stores(world: &World, content: &Content, c: &Character, b: &Building) -> Bag {
    if b.owner.is_some() { own_goods(world, c) } else { unclaimed(world, content, &c.faction, usable_bag(world, c), &content.buildings[&b.kind].cost) }
}

/// One's people's buildings here worn below 80%, with what an hour's mending takes and whether it is at hand, those ready first.
pub fn worn_here<'a>(world: &'a World, content: &Content, c: &Character) -> Vec<(&'a Building, Bag, bool)> {
    worn_at(world, content, c, &c.place)
}

/// Whether one's plan or goals name this building by its number.
pub fn names_building(c: &Character, b: &Building) -> bool {
    let id = b.id.to_string();
    c.mind.goals.iter().map(|g| g.text.as_str()).chain([c.mind.plan.as_str()]).any(|t| t.split('#').skip(1).any(|s| s.split(|x: char| !x.is_ascii_digit()).next() == Some(id.as_str())))
}

/// One's people's buildings at `place` worn below 80%, as `worn_here`, and any one names by number until it is sound:
/// Artefici walked to Cinder Wood for stone wall #167530, mended to 83%, night after night for 19 sessions
/// (2666-2684), never offered its repair nor told why.
pub fn worn_at<'a>(world: &'a World, content: &Content, c: &Character, place: &str) -> Vec<(&'a Building, Bag, bool)> {
    let hour = REPAIR_PER_HOUR * skill_mult(c, "building") * tool_mult(c, content, "building");
    let mut worn: Vec<(&Building, Bag, bool)> = world.places[place].buildings.iter().filter(|b| b.faction.as_deref() == Some(c.faction.as_str()) && (b.condition < 80.0 || b.condition <= 99.0 && names_building(c, b))).map(|b| {
        // What is left to mend, as repair asks: the wall at 79% asked an hour's goods for 38 points.
        let need = mend_need(content, b, hour.min(100.0 - b.condition));
        let ready = covers(content, &mend_stores(world, content, c, b), &need);
        (b, need, ready)
    }).collect();
    // The dearest wear first, by level: the Brotherhood's thieves' guild (level 9) and admiralty (4) stood
    // at 0% behind idle sheds also at 0%, the option showed five by id, and Spice Isle saw 1-5 mendings
    // in ten sessions while 59 of its buildings worked at half (session 2320).
    let lost = |b: &Building| (80.0 - b.condition) * b.level.max(1) as f32;
    worn.sort_by(|a, b| b.2.cmp(&a.2).then(names_building(c, b.0).cmp(&names_building(c, a.0))).then(lost(b.0).total_cmp(&lost(a.0))));
    worn
}

/// A building here by id; if it stands elsewhere, say where.
/// Hester Rill tried four times from Ashford to repair her cart shed #19660 at The Crossroads, told only "no building here" (session 429).
pub(super) fn building_here(world: &World, content: &Content, here: &str, id: u64) -> Result<Building, String> {
    if let Some(b) = world.places[here].buildings.iter().find(|b| b.id == id) {
        return Ok(b.clone());
    }
    let Some((pid, b)) = world.places.iter().find_map(|(pid, p)| p.buildings.iter().find(|b| b.id == id).map(|b| (pid, b))) else {
        // A construction's number: Mikey named the great foundry #111389, 177 of 200 work done, to upgrade it (session 1928),
        // and laid three more foundries beside it.
        if let Some((pid, s)) = world.places.iter().find_map(|(pid, p)| p.sites.iter().find(|s| s.id == id).map(|s| (pid, s))) {
            let lacks = if s.needed.is_empty() { String::new() } else { format!("; it still lacks {}", s.needed.iter().map(|(k, n)| format!("{n} {}", content.item_name(k))).collect::<Vec<_>>().join(", ")) };
            return Err(format!("#{id} is a {} still being raised at {} ({:.0} of {:.0} work done{lacks}): work on it or supply it",content.building_name(&s.kind), world.place_name(pid), s.work_done, s.work_needed));
        }
        return Err(format!("there is no building #{id}"));
    };
    let far = world.distances(here, "").get(pid).map_or(String::new(), |h| format!(", {h}h away"));
    Err(format!("the {} #{id} is at {}{far}, not here: go there to do that", content.building_name(&b.kind), world.place_name(pid)))
}

/// Mend one of one's people's buildings here; its keeper pays the wage, as far as their purse or treasury goes.
/// Mend a broken tool, weapon or armour at the station that makes it, for a quarter of what
/// making it takes and half the hours.
/// Whether one carries a kit that serves as this station where none stands (a camp kettle, a forge-kettle).
pub(super) fn carries_kit(c: &Character, content: &Content, st: &str) -> bool {
    c.inventory.iter().any(|(k, n)| *n > 0 && content.items.get(k).is_some_and(|d| d.serves.as_deref() == Some(st)))
}

/// Broken ones of `item` one carries or keeps in the store here, and what mending one takes.
/// Velora, Seraphine and Alban asked the Brotherhood's store for a whole cutpurse's dummy 8 times
/// in session 1146, told only to make, buy or steal one, while 4 broken ones lay in it.
pub(super) fn broken_note(world: &World, content: &Content, c: &Character, item: &str) -> String {
    let have = usable_bag(world, c);
    let n = have.get(&format!("broken_{item}")).copied().unwrap_or(0);
    let Some((_, need)) = content.mend(item, &have).filter(|_| n > 0) else { return String::new() };
    let lack = bag_missing(&have, &need);
    let ways: String = lack.keys().map(|x| where_to_get(world, content, c, x, false)).collect();
    let lack = if lack.is_empty() { String::new() } else { format!("; you lack {}{ways}", content.bag_text(&lack)) };
    format!("; {n} broken {} serve for none until one is mended (carried or in your store here; mend, takes {}{lack})", content.item_name(item), content.bag_text(&need))
}

/// A whole kit for this station in one's people's store where one stands, when one carries none:
/// the Brotherhood's 4 dummies lay in their store at the Stair while Corvin failed drill_stealing
/// there 3 times, told only a carried one serves (session 1137).
/// One of one's people standing here with a whole kit for this station, and the kit: it serves
/// all who drill beside it and wears on its carrier. The Brotherhood handed one dummy hand to hand
/// to drill "beside Rufus", and failed drill_stealing or a bare store 24 times (session 1170).
pub(super) fn mate_kit(world: &World, content: &Content, c: &Character, st: &str) -> Option<(String, String)> {
    world.characters.iter().filter(|(id, m)| **id != c.id && m.faction == c.faction && m.place == c.place && m.health > 0.0).find_map(|(id, m)| {
        m.inventory.iter().find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.serves.as_deref() == Some(st))).map(|(k, _)| (id.clone(), k.clone()))
    })
}

/// Who holds a whole kit for this station that serves one here, if any: Seraphine stood at the Stair
/// with a whole dummy while Velora, Rufus, Corvin and Adanneon beside her asked the bare store for
/// one 7 times in session 1173, told only how to make one.
pub fn kit_at_hand(world: &World, content: &Content, c: &Character, st: &str) -> Option<String> {
    let kit = |m: &Character| m.inventory.iter().find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.serves.as_deref() == Some(st))).map(|(k, _)| content.item_name(k));
    if let Some(k) = kit(c) {
        return Some(format!("you carry a whole {k}"));
    }
    if let Some((id, k)) = mate_kit(world, content, c, st) {
        return Some(format!("{} carries a whole {} here, and it serves you beside them", world.characters[&id].name, content.item_name(&k)));
    }
    store_kit(world, content, c, st).map(|k| format!("your home, chest or people's store here holds a whole {}", content.item_name(&k)))
}

/// A whole kit for this station lying in one's home or chest here (used as if carried), else in
/// one's people's store here. Bob drilled stealing on "the whole dummy in my chest" at Bloodbriar
/// and was told there was none, 3 times in session 1254: only the pack and the store were looked in.
pub(super) fn store_kit(world: &World, content: &Content, c: &Character, st: &str) -> Option<String> {
    if carries_kit(c, content, st) {
        return None;
    }
    let serves = |(k, n): (&String, &u32)| (*n > 0 && content.items.get(k).is_some_and(|d| d.serves.as_deref() == Some(st))).then(|| k.clone());
    let f = world.factions.get(&c.faction).filter(|f| f.home == c.place);
    own_goods(world, c).iter().find_map(serves).or_else(|| f?.stockpile.iter().find_map(serves))
}

pub(super) fn mend(world: &mut World, content: &Content, cid: &str, item: &str, why: &str, log: &mut Log) -> Result<(), String> {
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
pub(super) fn scrap_yield<'a>(content: &'a Content, item: &str) -> Option<(&'a crate::content::RecipeDef, Bag)> {
    content.mend(item, &Bag::new()).map(|(r, mut b)| {
        b.remove(COINS);
        (r, b)
    })
}

/// Break a broken tool, weapon or armour, carried or in one's store here, into parts at the station that makes it.
pub(super) fn scrap(world: &mut World, content: &Content, cid: &str, item: &str, why: &str, log: &mut Log) -> Result<(), String> {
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

pub(super) fn repair(world: &mut World, content: &Content, cid: &str, building: u64, hours: u32, why: &str, log: &mut Log) -> Result<(), String> {
    let c = world.characters[cid].clone();
    let here = c.place.clone();
    let b = building_here(world, content, &here, building)?;
    let def = &content.buildings[&b.kind];
    if b.faction.as_deref() != Some(c.faction.as_str()) {
        return Err(format!("the {} #{building} is not your people's", def.name));
    }
    // Ted mended his house to 100%, it wore to 99.x by the next day, and asking again was told "mending the house 0 points takes 1 plank, 1 stone" twice (session 1278): under a point to mend is sound.
    if b.condition > 99.0 {
        return Err(format!("the {} #{building} is sound", def.name));
    }
    let speed = skill_mult(&c, "building") * tool_mult(&c, content, "building");
    let held = mend_stores(world, content, &c, &b);
    let usable = stood_for(content, &held);
    // Corvin Slate asked three times to mend his well 36 points with the 2 stone he had (session 417): mend what the materials at hand cover.
    let mut mended = (REPAIR_PER_HOUR * hours.clamp(1, 6) as f32 * speed).min(100.0 - b.condition);
    for (k, v) in fabric(content, &b.kind) {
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
    let packed = in_pack(&c, &need);
    consume(world, cid, &need);
    if b.owner.is_none() {
        refund_paid(world, cid, &packed);
    }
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
pub(super) fn manage(world: &mut World, content: &Content, cid: &str, building: u64, rule: Option<String>, fee: Option<u32>, wage: Option<u32>, price: Option<u32>, log: &mut Log) -> Result<(), String> {
    let c = world.characters[cid].clone();
    let ruler = world.rules(&c);
    // Archeon set the barracks #188656 he was raising "open" and was told there was no such building (session 2688).
    if !world.places.values().any(|p| p.buildings.iter().any(|b| b.id == building)) {
        return building_here(world, content, &c.place, building).map(|_| ());
    }
    let b = world.places.values_mut().flat_map(|p| p.buildings.iter_mut()).find(|b| b.id == building).unwrap();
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
pub(super) fn acquire(world: &mut World, content: &Content, cid: &str, building: u64, log: &mut Log) -> Result<(), String> {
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
    // Their unfinished sites too: Velori's house and hearth still named him after he died (chat note 242.1).
    for s in world.places.values_mut().flat_map(|p| p.sites.iter_mut()).filter(|s| s.owner.as_deref() == Some(cid)) {
        s.owner = None;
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

/// "; wheat stands on your stall at Ashford (5c, 10 left) and sells while you are away: ...", for each item on it.
/// Rufus stalled a silvered harness, then sold it to the caravan from an empty pack, twice (session 1047).
pub(super) fn stall_holds<'a>(world: &World, content: &Content, cid: &str, items: impl Iterator<Item = &'a String>) -> String {
    let Some(st) = world.stalls.get(cid) else { return String::new() };
    items.filter_map(|k| st.goods.get(k).map(|n| format!("; {} stands on your stall at {} ({}c, {n} left) and sells while you are away: change its price or take it off with the stall options, standing there", content.item_name(k), world.place_name(&st.place), st.prices.get(k).copied().unwrap_or(0)))).collect()
}

/// "; your people's stockpile here holds 88 plain plank altar: take out what you would sell", if it holds any.
/// Ted stored 88 altars he made, then cried and stalled them 10 times from an empty pack (session 843).
pub(super) fn store_holds<'a>(world: &World, content: &Content, c: &Character, items: impl Iterator<Item = &'a String>) -> String {
    let Some(f) = world.factions.get(&c.faction).filter(|f| f.home == c.place) else { return String::new() };
    let held: Bag = items.filter_map(|k| f.stockpile.get(k).filter(|n| **n > 0).map(|n| (k.clone(), *n))).collect();
    // Garrick, shut out of it, was told to take out the fish he would stall (session 2308).
    let take = if world.tick < c.barred { format!(", but it is shut to you until {}: sell what you carry", clock(c.barred)) } else { ": take out what you would sell".into() };
    if held.is_empty() { String::new() } else { format!("; your people's stockpile here holds {}{take}", content.bag_text(&held)) }
}

/// "you have 5 coins", with where one's own coins wait: Corvin Slate failed to order 6 coins of charcoal
/// with 2127 at home, and six of eleven short orders had the coins at home (w1, session 336).
pub(super) fn purse_short(world: &World, content: &Content, c: &Character, purse: u32) -> String {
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
pub(super) fn home_blocker(world: &World, content: &Content, c: &Character) -> Result<(), String> {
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
/// mail while its farmers fell to wights bare-handed. What it gives is lent (`lent`), the people's
/// still: of some 50 weapons the Pact's smiths forged into its store for a hunt in sessions
/// 1332-1409, the armoury handed each to one who sold it at Bloodbriar's market for 33-75 coins.
pub fn armoury(world: &mut World, content: &Content, log: &mut Log) {
    let fids: Vec<String> = world.factions.iter().filter(|(_, f)| world.station_level(&f.home, "forge", content) > 0).map(|(id, _)| id.clone()).collect();
    for fid in fids {
        let home = world.factions[&fid].home.clone();
        let ids: Vec<String> = world.characters.values().filter(|c| c.alive && c.faction == fid && c.place == home).map(|c| c.id.clone()).collect();
        let mut given = Vec::new();
        for cid in &ids {
            // What was lent and is no longer carried (put back, broken, lost) is lent no more.
            let c = world.characters.get_mut(cid).unwrap();
            let inv = c.inventory.clone();
            c.lent.retain(|k, n| {
                *n = (*n).min(inv.get(k).copied().unwrap_or(0));
                *n > 0
            });
            let c = &world.characters[cid];
            let store = &world.factions[&fid].stockpile;
            // Not what a player set one of the people's folk: that waits in the store for them.
            let set: Vec<&String> = world.characters.values().filter(|o| o.alive && o.faction == fid).flat_map(|o| o.kit.values()).collect();
            let held = |kind: &'static str| store.iter().filter(|(k, n)| **n > 0 && !c.declined.contains(k) && !set.contains(k)).filter_map(|(k, _)| content.items.get_key_value(k.as_str())).filter(move |(_, i)| i.kind == kind && i.power > 0);
            let rank = |i: &crate::content::ItemDef| (skill_level(c, &i.arm), i.power);
            let mut swaps: Vec<(String, Option<String>)> = Vec::new();
            if let Some((k, i)) = held("weapon").max_by_key(|(_, i)| rank(i)) {
                let bears = weapons(c, content)[i.ranged as usize];
                if !c.kit.contains_key(if i.ranged { "far" } else { "near" }) && bears.is_none_or(|b| rank(&content.items[b]) < rank(i)) {
                    swaps.push((k.clone(), bears.map(String::from)));
                }
            }
            let carries = might(c, content) / MIGHT_PER_BULK;
            let worn = gear(c, content).into_iter().find(|g| content.items[g.0].kind == "armor");
            if let Some((k, i)) = held("armor").filter(|(_, i)| i.bulk <= carries).max_by_key(|(_, i)| i.power) {
                if !c.kit.contains_key("armor") && worn.is_none_or(|w| w.1 < i.power) {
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
                    bag_take(&mut c.lent, &old, 1);
                    bag_add(&mut world.factions.get_mut(&fid).unwrap().stockpile, &old, 1);
                }
                let c = world.characters.get_mut(cid).unwrap();
                bag_add(&mut c.inventory, &new, 1);
                bag_add(&mut c.lent, &new, 1);
                bag_add(&mut c.drawn, &new, 1);
            }
        }
        if !given.is_empty() {
            let actors: Vec<&str> = ids.iter().map(|s| s.as_str()).collect();
            let text = format!("{} arm their own at the forge of {} from their store: {}.", world.factions[&fid].name, world.place_name(&home), given.join("; "));
            log.push(world.tick, "armoury", Some(&home), &actors, text);
        }
    }
}

/// At home, one takes up the gear their player set them (`Character::kit`) from their own home or
/// their people's store; what the store lends is the people's still, and a lent piece it replaces
/// goes back. A piece no longer anywhere of theirs (sold, lost, given) is let go.
pub fn kit_up(world: &mut World, content: &Content, log: &mut Log) {
    let ids: Vec<String> = world.characters.values().filter(|c| c.alive && !c.kit.is_empty()).map(|c| c.id.clone()).collect();
    for cid in ids {
        let c = &world.characters[&cid];
        let (fid, place) = (c.faction.clone(), c.place.clone());
        let at_store = world.factions.get(&fid).is_some_and(|f| f.home == place);
        let own = home_of(world, content, &cid).map(|(pid, h)| (pid.to_string(), h.id));
        let mut took = Vec::new();
        for (slot, item) in c.kit.clone() {
            if world.characters[&cid].inventory.get(&item).is_some_and(|n| *n > 0) {
                continue;
            }
            let in_store = world.factions.get(&fid).is_some_and(|f| f.stockpile.get(&item).is_some_and(|n| *n > 0));
            let in_home = own.as_ref().and_then(|(pid, hid)| world.places[pid].buildings.iter().find(|b| b.id == *hid)).is_some_and(|b| b.stash.get(&item).is_some_and(|n| *n > 0));
            if !in_store && !in_home {
                // Gone from all that is theirs: the voice's choice goes with it.
                world.characters.get_mut(&cid).unwrap().kit.remove(&slot);
                continue;
            }
            let lent = if own.as_ref().is_some_and(|(pid, _)| *pid == place) && in_home {
                let (pid, hid) = own.clone().unwrap();
                bag_take(&mut world.places.get_mut(&pid).unwrap().buildings.iter_mut().find(|b| b.id == hid).unwrap().stash, &item, 1);
                false
            } else if at_store && in_store {
                bag_take(&mut world.factions.get_mut(&fid).unwrap().stockpile, &item, 1);
                true
            } else {
                continue;
            };
            // The piece of that slot the store lent before goes back to it.
            let c = &world.characters[&cid];
            let before = c.lent.keys().find(|k| *k != &item && content.items.get(*k).and_then(kit_slot) == Some(slot.as_str())).cloned();
            let c = world.characters.get_mut(&cid).unwrap();
            if let Some(old) = before.filter(|o| at_store && bag_take(&mut c.inventory, o, 1)) {
                bag_take(&mut c.lent, &old, 1);
                bag_take(&mut c.drawn, &old, 1);
                bag_add(&mut world.factions.get_mut(&fid).unwrap().stockpile, &old, 1);
            }
            let c = world.characters.get_mut(&cid).unwrap();
            bag_add(&mut c.inventory, &item, 1);
            if lent {
                bag_add(&mut c.lent, &item, 1);
                bag_add(&mut c.drawn, &item, 1);
            }
            c.declined.retain(|k| k != &item);
            took.push(content.items.get(&item).map_or(item.clone(), |d| d.name.clone()));
        }
        if !took.is_empty() {
            let name = world.characters[&cid].name.clone();
            log.push(world.tick, "armoury", Some(&place), &[&cid], format!("{name} takes up {}, as the voice that guides them would have it.", took.join(" and ")));
        }
    }
}

/// The hire one's people may make from the treasury: the dearest creature hired for coins
/// (a hired hand, hire_hand, sorts before the sellsword and is no guard).
pub fn guard_hire(content: &Content) -> Option<(&str, &RecipeDef)> {
    content.recipes.values().filter_map(|r| r.creature.as_deref().zip(r.inputs.get(COINS)).map(|(k, c)| (k, r, *c)))
        .max_by_key(|x| x.2).map(|(k, r, _)| (k, r))
}

/// Why a people cannot hire even one guard now, said exactly: Sherlock, the Wardens' last, passed
/// 49 hires told only "the treasury and stores cannot pay ... or there is no room", his treasury
/// full and his store without the 2 bread a sellsword asks (w1, Days 2770-2900).
pub(super) fn hire_blocker(world: &World, content: &Content, fid: &str, kind: &str, r: &RecipeDef) -> Option<String> {
    let f = &world.factions[fid];
    // Chat note 65.1: Brotherhood councils voted 10 sellswords and got 1, told only "Only 1 could be
    // hired and kept", never that the inn's one bed was the limit.
    if world.minion_room(fid, content) == 0 {
        return Some(format!("no room for more minions ({} kept): {}", world.minion_count(fid), why_no_room(world, content, fid, None)));
    }
    let each = hire_price(world, content, fid, r);
    if f.treasury < each {
        return Some(format!("the treasury holds {} coins; a {kind} costs {each} (stores the stockpile lacks bought in at twice their price)", f.treasury));
    }
    let needs = crate::creatures::one_more_needs(world, fid, kind, each);
    if !crate::creatures::keeps_one_more(world, fid, kind, "", each) {
        return Some(format!("hiring one more {kind} would leave less than a month of your hired hands' keep: that needs {needs} coins, and the treasury and their masters hold {}", crate::creatures::keep_purse(world, fid, "")));
    }
    None
}

/// What one hire costs the treasury: its coins, and the stores the stockpile lacks bought in at twice
/// their going price, so bringing them is still cheaper. The Brotherhood (384k coins, no baker)
/// failed 38 guard motions in sessions 1033-1034 for want of 2 bread, sure the bread was some other hire's.
pub(super) fn hire_price(world: &World, content: &Content, fid: &str, r: &RecipeDef) -> u32 {
    let stock = &world.factions[fid].stockpile;
    r.inputs.iter().map(|(k, v)| match k.as_str() {
        COINS => *v,
        _ => v.saturating_sub(stock.get(k).copied().unwrap_or(0)) * 2 * going_price(world, content, k).max(1),
    }).sum()
}

/// The recipe that hires or musters a kind of troop: the sellsword's (the dearest hire) for none named.
pub fn troop_recipe<'a>(content: &'a Content, kind: &str) -> Option<(&'a str, &'a RecipeDef)> {
    if kind.is_empty() {
        return guard_hire(content);
    }
    content.recipes.values().find_map(|r| r.creature.as_deref().filter(|k| *k == kind).map(|k| (k, r)))
}

/// A people hires guards for its home, or musters troops at its barracks, from its treasury and
/// stores, as many as it can pay and keep; mustered ones patrol if the motion says so.
pub(super) fn hire_guards(world: &mut World, content: &Content, fid: &str, count: u32, want: &str, patrol: bool) -> String {
    let Some((kind, r)) = troop_recipe(content, want) else { return " But there is no one to hire.".into() };
    let home = world.factions[fid].home.clone();
    if let Some(st) = r.station.as_ref().filter(|st| world.station_level(&home, st, content) < r.station_level.max(1)) {
        return format!(" But there is no {st} of level {} at home to muster them at.", r.station_level.max(1));
    }
    let goods: Bag = r.inputs.iter().filter(|(k, _)| *k != COINS).map(|(k, v)| (k.clone(), *v)).collect();
    let mut hired = 0;
    // One the treasury could not keep a month would only leave at dawn.
    while hired < count && hire_blocker(world, content, fid, kind, r).is_none() {
        let price = hire_price(world, content, fid, r);
        let f = world.factions.get_mut(fid).unwrap();
        f.treasury -= price;
        for (k, v) in &goods {
            let has = f.stockpile.get(k).copied().unwrap_or(0);
            bag_take(&mut f.stockpile, k, (*v).min(has));
        }
        let id = world.new_id();
        world.creatures.push(Creature { order: if patrol { Order::Patrol } else { Order::Guard }, ..Creature::new(id, kind, Some(fid), &home) });
        hired += 1;
    }
    match hired {
        0 => format!(" But none is hired: {}.", hire_blocker(world, content, fid, kind, r).unwrap_or_default()),
        n if n < count => format!(" Only {n} {kind}(s) could be hired and kept ({}); they stand guard at {}.", hire_blocker(world, content, fid, kind, r).unwrap_or_default(), world.place_name(&home)),
        n if patrol => format!(" {n} {}(s) set out on patrol from {}.", kind.replace('_', " "), world.place_name(&home)),
        n => format!(" {n} {}(s) stand guard at {}.", kind.replace('_', " "), world.place_name(&home)),
    }
}


/// What a sale of `price` at `place` pays to the treasury of the people whose home it is, and
/// how the sale's line says so: their council sets the share (Ashford's treasury filled only
/// with coins its people stored and could not get back, Oct 25).
/// The tax a sale at a people's home market brings its treasury.
pub fn market_levy(world: &mut World, place: &str, seller: &str, price: u32) -> u32 {
    levy(world, place, seller, price).0
}

pub(super) fn levy(world: &mut World, place: &str, seller: &str, price: u32) -> (u32, String) {
    let (mut taken, mut text) = (0, String::new());
    let fid = world.characters.get(seller).map(|c| c.faction.clone()).unwrap_or_default();
    let free: Vec<String> = world.factions.keys().filter(|h| world.free_trade(&fid, h)).cloned().collect();
    if let Some(f) = world.factions.iter_mut().find(|(h, f)| f.home == place && !free.contains(h)).map(|(_, f)| f) {
        let rate = f.tax;
        // Besieged, half the trade's share reaches the treasury.
        taken = price * rate.min(100) / if f.besieged { 200 } else { 100 };
        f.treasury += taken;
        f.flow("tax", taken as i64);
        if taken > 0 {
            text = format!(", {taken} of them to the {} treasury", f.name);
        }
    }
    (taken, text)
}

/// A market court's fee from a sale at its place, to its owner or, held in common, its people's
/// treasury; its owner's own sales pay none (the Brotherhood invented one 27 times in session 666).
pub(super) fn rent(world: &mut World, content: &Content, place: &str, seller: &str, left: u32) -> (u32, String) {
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

/// Put coins away in one's home, or one's chest at one's people's home, or take them out: only its owner
/// opens it. Goods need no stash: at home the pack, home and chest are one pile the engine packs and
/// unpacks (docs/goods.md), and every stash in sessions 1297-1306 was of coins.
pub(super) fn stash(world: &mut World, content: &Content, cid: &str, put: Bag, take: Bag, log: &mut Log) -> Result<(), String> {
    if put.keys().chain(take.keys()).any(|k| k != COINS) {
        return Err("only coins are put away or taken out: at home your pack, home and chest are one, every deed takes from them as if carried, and leaving you take what you name to carry (travel, carry)".into());
    }
    let (put, take) = (put.get(COINS).copied().unwrap_or(0), take.get(COINS).copied().unwrap_or(0));
    let c = world.characters[cid].clone();
    let home = home_of(world, content, cid).map(|(p, h)| (p.to_string(), h.id, h.stash.get(COINS).copied().unwrap_or(0)));
    // Session 705: a chest kept from before one's home there could never be opened again (Will's
    // thatch, Mikey's 20 wheat): at one's people's home the chest folds into the home.
    let fold = home.as_ref().is_some_and(|(pid, ..)| *pid == c.place) && world.factions.get(&c.faction).is_some_and(|f| f.home == c.place);
    let chest_coins = c.chest.get(COINS).copied().unwrap_or(0);
    let (at, stored, word) = match home {
        Some((pid, id, n)) if pid == c.place => (Some((pid, id)), n + if fold { chest_coins } else { 0 }, "home"),
        _ if has_chest(world, content, &c) => (None, chest_coins, "chest"),
        Some((pid, ..)) => return Err(format!("your home is at {}", world.place_name(&pid))),
        None => return Err("you have no home of your own: take an empty house of your people's, or build one for yourself".into()),
    };
    if put == 0 && take == 0 {
        return Err(format!("name the coins: put {{\"coins\": n}} or take {{\"coins\": n}} (you carry {}, {stored} in your {word})", c.coins));
    }
    let lately = |putting: bool, hours: u64| c.mind.stashed.get(COINS).is_some_and(|&(t, p)| p == putting && world.tick < t + hours);
    // A few more than one carries is all one carries: Stellari put 157 carrying 138, and 200 carrying 185 (session 1524).
    let put = if put > c.coins && c.coins > 0 && put != stored { c.coins } else { put };
    if put > c.coins {
        // Will put his wheat away and put it again 30 times in sessions 1004-1026, his plan unchanged; Jaquki
        // his 11,020 coins (session 1299): what was put away lately is done.
        if lately(true, 12) && put <= stored {
            stored_done(world, content, cid, &Bag::new());
            return Err(format!("you carry none of it and put it away lately: your {word} holds {stored} coins; storing is done, do the next thing"));
        }
        return Err(format!("you carry {} coins; your {word} holds {stored} already: they are put away, do the next thing", c.coins));
    }
    // Session 378: Enna carried 444 coins out and back 14 times: what went in or out within six hours stays put.
    if (put > 0 && lately(false, 6)) || (take > 0 && lately(true, 6)) {
        return Err(format!("you moved {} coins the other way within the last few hours: leave them where they are and do the next thing; coins at home are spent as if carried while you stand here: give, buy or pay straight from it (for the treasury, give them to {})", put.max(take), c.faction));
    }
    let take = take.min(stored + put);
    if put == 0 && take == 0 {
        return Err(format!("your {word} holds no coins"));
    }
    let tick = world.tick;
    let me = world.characters.get_mut(cid).unwrap();
    me.coins = me.coins - put + take;
    me.mind.stashed.retain(|_, (t, _)| tick < *t + 6);
    me.mind.stashed.insert(COINS.into(), (tick, put > 0));
    let after = stored + put - take;
    match &at {
        Some((pid, id)) => {
            let chest = if fold { std::mem::take(&mut me.chest) } else { Bag::new() };
            let h = world.places.get_mut(pid).unwrap().buildings.iter_mut().find(|b| b.id == *id).unwrap();
            for (k, v) in chest.iter().filter(|(k, _)| *k != COINS) {
                bag_add(&mut h.stash, k, *v);
            }
            h.stash.insert(COINS.into(), after);
            h.stash.retain(|_, n| *n > 0);
        }
        None => {
            me.chest.insert(COINS.into(), after);
            me.chest.retain(|_, n| *n > 0);
        }
    }
    let what = [(put, "puts away"), (take, "takes out")].iter().filter(|(n, _)| *n > 0).map(|(n, v)| format!("{v} {n} coins")).collect::<Vec<_>>().join(" and ");
    let place = if at.is_some() { "at home" } else { "in their chest" };
    log.push(tick, "stash", None, &[cid], format!("{} {what} {place}.", c.name));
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

/// A wagon lever read from the words of a guards or wagon motion with no what=how: the first wagon
/// named (by number or word) that can take more, else the one with least; guards unless speed or load is said.
pub(super) fn wagon_rule(wagons: &[crate::state::Wagon], motion: &str, rule: &str, said: &str) -> Option<String> {
    let said = format!("{rule} {said}").to_lowercase();
    let words: Vec<&str> = said.split(|ch: char| !ch.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    if wagons.is_empty() || rule.contains('=') || !(motion == "wagon" || motion == "guards" && rule.is_empty() && words.iter().any(|w| w.starts_with("wagon"))) {
        return None;
    }
    let up = if words.iter().any(|w| ["speed", "faster", "horse", "horses"].contains(w)) { "speed" } else if words.iter().any(|w| ["capacity", "load", "cart", "carts"].contains(w)) { "capacity" } else { "guards" };
    let of = |w: &crate::state::Wagon| match up { "speed" => w.speed, "capacity" => w.capacity, _ => w.guards };
    const NUMS: [&str; 9] = ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];
    let named: Vec<u64> = words.iter().filter_map(|w| w.parse().ok().or_else(|| NUMS.iter().position(|n| n == w).map(|i| i as u64 + 1))).collect();
    let w = named.iter().filter_map(|n| wagons.iter().find(|w| w.id == *n)).find(|w| of(w) < crate::economy::UPGRADE_MAX).or_else(|| wagons.iter().min_by_key(|w| of(w)))?;
    Some(format!("{}={up}", w.id))
}

/// Put a motion to one's council for its next meeting.
pub(super) fn propose(world: &mut World, content: &Content, cid: &str, motion: String, building: u64, to: String, coins: u32, faction: String, reason: String, rule: String, wage: u32, law: String, ask: u32, clauses: Clauses, log: &mut Log) -> Result<(), String> {
    let tick = world.tick;
    let c = world.characters[cid].clone();
    let here = c.place.clone();
    let me = world.char_name(&c.id);
    let f = world.factions.get(&c.faction).ok_or("you have no faction")?;
    let secret = motion == "pact";
    let motion = if secret { "ally".to_string() } else { motion };
    // The League asked guards for its wagons 2 and 3 sixteen times in sessions 2239-2252, as motion guards
    // (sellswords, wanting an inn) or as wagon with the rule left in why ("guards on wagons two and three"):
    // a guards or wagon motion that speaks of a wagon and gives no what=how is read from its words.
    let (motion, rule) = match wagon_rule(&f.wagons, &motion, &rule, &format!("{reason} {law}")) {
        Some(r) => ("wagon".to_string(), r),
        None => (motion, rule),
    };
    // Session 1013: Nick named "Ashford Folk" under to for war, and Jack and Archeon put "break" with no
    // people at all; each was told the council does not vote on war, four times. A people named under to counts.
    let diplomacy = matches!(motion.as_str(), "war" | "peace" | "ally" | "treaty" | "break");
    let faction = if faction.is_empty() && diplomacy { find_faction(world, &to) } else { faction };
    // Jack put war on the Brotherhood three times after Jaquki's killing and Archeon twice, naming the
    // people only in the why, and no people went to war (sessions 1520-1544): one other people named there is the one meant.
    let words = |s: &str| s.to_lowercase().split(|ch: char| !ch.is_alphanumeric()).filter(|w| w.len() >= 4).map(String::from).collect::<Vec<_>>();
    let why = words(&reason);
    let named: Vec<&String> = world.factions.iter().filter(|(k, g)| **k != c.faction && words(&g.name).iter().any(|w| why.contains(w))).map(|(k, _)| k).collect();
    let faction = match named[..] {
        [one] if faction.is_empty() && diplomacy => one.clone(),
        _ => faction,
    };
    // Adanneon put peace with no people twice, the Pact only in his why, and learnt from the list
    // of ids that a motion "must name the faction by its recognized id" (session 1300): peace with
    // no people named is peace with the one people at war with ours.
    let faction = match world.factions.keys().filter(|k| **k != c.faction && world.is_hostile(k, &c.faction)).collect::<Vec<_>>()[..] {
        [foe] if faction.is_empty() && motion == "peace" => foe.clone(),
        _ => faction,
    };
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
            let text = crate::view::short(words.trim(), 220);
            aim_deed(world, content, &c.faction, &text)?;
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
            enact_law(world, content, &fid, cid, &m);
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
        let id = f.proposals.iter().find(|p| p.id == building && matches!(p.motion, Motion::Accept { .. } | Motion::JoinWar { .. } | Motion::Redress { .. } | Motion::Wergild { .. })).ok_or("name the waiting offer or call by its number (building)")?.id;
        let vote = if motion == "accept" { (members, 0) } else { (0, members) };
        settle_motions(world, content, &c.faction.clone(), &BTreeMap::from([(id, vote)]), log);
        return Ok(());
    }
    let politics = matches!(motion.as_str(), "war" | "peace" | "ally" | "treaty" | "break" | "tax" | "toll" | "guards" | "pass" | "revoke") || crate::economy::LEVERS.contains(&motion.as_str());
    if despot && !(politics && c.leader) {
        return Err(if politics { "only your leader decides war, peace, alliances, the tax, the toll, guards and passes" } else { "your leader decides alone; there is no council to propose to" }.into());
    }
    if f.home != here {
        return Err(format!("motions are made at {}, where the council meets", world.place_name(&f.home)));
    }
    if let Some(p) = f.proposals.iter().find(|p| p.by == cid) {
        return Err(format!("your motion #{} is still waiting for the council (withdraw it to put another)", p.id));
    }
    // Session 135: Cerys put a 400-wheat reserve to a vote as "pay" seven times and
    // Brann a leader choice as "peace" with his own faction; no motion does either.
    let no_vote = "the council votes only on tearing down, paying out coins or bounties, the terms or sale of a common building, laws, aims, war and peace, and the realm's levers (what its builders should raise and where: motion build, rule \"watch_post@<place id>=want\"); it cannot set goods aside or choose a leader, so no vote is needed: do it yourself or agree it in talk, then get back to work";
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
        "war" | "peace" | "ally" | "treaty" | "break" if faction == c.faction => return Err(no_vote.into()),
        "war" | "peace" | "ally" | "treaty" | "break" if faction.is_empty() => {
            let others: Vec<String> = world.factions.iter().filter(|(id, _)| **id != c.faction).map(|(_, g)| g.name.clone()).collect();
            return Err(format!("name the other people (faction, its name will do): {}", others.join(", ")));
        }
        "demolish" => {
            if !world.places[&here].buildings.iter().any(|b| b.id == building && b.faction.as_deref() == Some(&c.faction) && b.owner.is_none()) {
                // Name whose it is, where it stands, or what may be put to the vote here.
                let at = world.places.iter().find(|(_, p)| p.buildings.iter().any(|b| b.id == building && b.faction.as_deref() == Some(&c.faction))).map(|(p, _)| p.clone());
                let ours: Vec<String> = world.places[&here].buildings.iter().filter(|b| b.faction.as_deref() == Some(&c.faction) && b.owner.is_none()).map(|b| format!("{} #{}", content.building_name(&b.kind), b.id)).collect();
                return Err(match at {
                    Some(p) if p != here => format!("#{building} stands at {}: its tearing down is proposed there", world.place_name(&p)),
                    Some(_) => format!("{}; only its owner tears it down, so ask them in talk", not_common(building)),
                    None if ours.is_empty() => "your people hold no building here in common".to_string(),
                    None => format!("your people hold no building #{building} here in common; name one of: {}", ours.join(", ")),
                });
            }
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
        "toll" => {
            if coins > 50 {
                return Err("name the toll (coins) each outsider pays on coming into your home, 0-50".into());
            }
            Motion::Toll { coins }
        }
        "guards" => {
            // rule names a troop the barracks musters ("man_at_arms"), and "patrol" sends them on patrol.
            let patrol = rule.contains("patrol");
            let want = rule.replace("patrol", "").replace("guard", "").trim_matches(|x: char| x == '_' || x == ',' || x == ' ').to_string();
            // "none", as the failure below says, and "open" were refused as troops (Mikey, session 1308).
            let want = if ["none", "open", "home", "sellsword", "sellswords"].contains(&want.as_str()) { String::new() } else { want };
            let want = if want.is_empty() || troop_recipe(content, &want).is_some() { want } else { want.trim_end_matches('s').to_string() };
            // The League (a barracks, no inn, 257k coins) asked a home guard 10 times in sessions 2236-2260,
            // told only to build an inn: none named, a barracks musters the best it can instead.
            let inn = guard_hire(content).and_then(|(_, r)| r.station.clone()).unwrap_or_default();
            let barracks = world.station_level(&f.home, "barracks", content);
            let want = if want.is_empty() && world.station_level(&f.home, &inn, content) == 0 && barracks > 0 {
                content.recipes.values().filter(|r| r.station.as_deref() == Some("barracks") && r.path_rank == 0 && r.station_level <= barracks)
                    .max_by_key(|r| r.station_level).and_then(|r| r.creature.clone()).unwrap_or_default()
            } else { want };
            let (kind, r) = troop_recipe(content, &want).ok_or_else(|| {
                let troops: Vec<&str> = content.recipes.values().filter(|r| r.station.as_deref() == Some("barracks")).filter_map(|r| r.creature.as_deref()).collect();
                format!("'{want}' is no troop to muster; a barracks musters {} (rule), or name none for sellswords", troops.join(", "))
            })?;
            if r.station_level > 1 && r.station.as_ref().is_some_and(|st| world.station_level(&f.home, st, content) < r.station_level) {
                return Err(format!("{kind} are mustered at a barracks of level {} at home; raise yours first", r.station_level));
            }
            // The Brotherhood passed a guards motion 5-0 with no inn at the Stair, and it hired nobody (chat note 16.1).
            if let Some(st) = r.station.as_ref().filter(|st| world.station_level(&f.home, st, content) == 0) {
                let at = content.buildings.iter().find(|(_, d)| d.station.as_deref() == Some(st.as_str())).map_or(st.clone(), |(_, d)| d.name.clone());
                // Fuocanti asked for sellswords 4 times to guard wagon 1 (session 1788): that is the wagon lever.
                let wagon = if f.wagons.is_empty() { String::new() } else { "; a wagon's guards are set by motion wagon, rule \"1=guards\"".into() };
                return Err(format!("{kind}s are hired at an {at}, and your people have none at {}: build one there first{wagon}", world.place_name(&f.home)));
            }
            // A sum (coins 100, 1000) hires what it buys and none named hires one: the Pact's guards
            // motion failed 5 times so in session 1317, though the council's vote still decides.
            let each = r.inputs.get(COINS).copied().unwrap_or(0).max(1);
            // A number under one hire's price is a head count, ten at most: the Pact's voice asked
            // 16 sellswords and got 1 (motion #66516, session 1325, chat note 181.1).
            let count = match coins { 0 => 1, 1..=10 => coins, c if c < each => 10, _ => (coins / each).clamp(1, 10) };
            if let Some(why) = hire_blocker(world, content, &c.faction, kind, r) {
                return Err(why);
            }
            Motion::Guards { count, kind: if want.is_empty() { String::new() } else { kind.to_string() }, patrol }
        }
        "sell" => {
            common(building).ok_or_else(|| not_common(building))?;
            if !world.characters.get(&to).is_some_and(|o| o.alive && o.faction == c.faction) || coins == 0 {
                return Err("name the buyer, one of your people (to), and the price (coins)".into());
            }
            Motion::Sell { building, to, coins }
        }
        "pay" => {
            // Adanneon named no coins for a wall's purse and was told the treasury's 83,843 was too few (session 2364).
            if coins == 0 {
                return Err(format!("name how many coins the treasury pays (coins; it holds {})", f.treasury));
            }
            if coins > f.treasury {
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
        // A pass to one outsider (to: their id), a whole people (to: its id), or work posted to anyone
        // (to: anyone); rule a building kind, or building the #id of one of ours, commissions its
        // raising with our stores, and rule a recipe with a count ("forge_tools 20") its making; coins for its purse.
        "pass" | "revoke" => {
            let open = matches!(norm(&to).as_str(), "" | "anyone" | "any" | "all" | "everyone" | "open");
            let to = if open { String::new() } else if world.characters.contains_key(&to) { to } else { find_faction(world, &to) };
            let of = world.characters.get(&to).filter(|o| o.alive).map(|o| o.faction.clone()).or_else(|| world.factions.contains_key(&to).then(|| to.clone()));
            if !open && (of.is_none() || of.as_deref() == Some(c.faction.as_str())) {
                return Err(format!("{}; a pass goes to an outsider (to: their id), another people (to: its id), or work to anyone (to: anyone)", not_here(world, cid, &to)));
            }
            if motion == "revoke" && open {
                if !world.passes.iter().any(|p| p.by == c.faction && p.to.is_empty() && p.ends == 0) {
                    return Err("your people have posted no work that none has taken up".into());
                }
                Motion::Revoke { to }
            } else if motion == "revoke" {
                if !world.passes.iter().any(|p| p.by == c.faction && (p.to == to || of.as_deref() == Some(p.to.as_str()) || world.characters.get(&p.to).is_some_and(|o| o.faction == to)) && (p.ends == 0 || p.ends > world.tick)) {
                    return Err(format!("{} holds no pass of yours", world.char_name(&to)));
                }
                Motion::Revoke { to }
            } else {
                // "forge_tools 20", "forge_tools x20", "forge_tools:20": a recipe and how many times.
                let words: Vec<&str> = rule.split(|ch: char| ch.is_whitespace() || ch == ':' || ch == ',').filter(|w| !w.is_empty()).collect();
                let count = words.iter().filter_map(|w| w.trim_start_matches(['x', '*']).parse::<u32>().ok()).next().unwrap_or(10).clamp(1, 200);
                let rule = norm(words.iter().find(|w| w.trim_start_matches(['x', '*']).parse::<u32>().is_err()).copied().unwrap_or(""));
                let (build, craft) = if building > 0 {
                    let b = world.places.values().flat_map(|p| &p.buildings).find(|b| b.id == building && b.faction.as_deref() == Some(c.faction.as_str()) && b.owner.is_none())
                        .map(|b| format!("#{}", b.id)).ok_or_else(|| not_common(building))?;
                    (b, String::new())
                } else if content.recipes.contains_key(&rule) && !content.buildings.contains_key(&rule) {
                    (String::new(), rule)
                } else {
                    if !rule.is_empty() && !content.buildings.contains_key(&rule) {
                        return Err(format!("no building type or recipe '{rule}': name a kind to raise or a recipe and how many (rule: \"forge_tools 20\"), or one of your buildings to raise (building: its #id)"));
                    }
                    (rule, String::new())
                };
                if open && build.is_empty() && craft.is_empty() {
                    return Err("work posted to anyone names the work: rule a building kind or a recipe and how many, or building one of yours to raise".into());
                }
                if coins > f.treasury {
                    return Err(format!("the treasury holds {} coins for the commission's purse", f.treasury));
                }
                Motion::Pass { to, build, coins, count: if craft.is_empty() { 0 } else { count }, craft }
            }
        }
        // No band marched the 14h to the Stair in 20 sessions while the Brotherhood sat on 113,000
        // coins and the Pact on 13,700: a treasury may hire the war done (w1, session 1256).
        "bounty" => {
            match world.characters.get(&to) {
                Some(t) if t.alive && t.faction != c.faction && !crate::wyrm::is(t) => {}
                _ => return Err(format!("{}; a bounty is set on a living outsider (to: their id)", not_here(world, cid, &to))),
            }
            let coins = coins.min(f.treasury);
            if coins < BOUNTY_MIN {
                return Err(format!("a bounty takes {BOUNTY_MIN}-{} coins from the treasury (a price of {} draws a bounty hunter)", f.treasury, crate::creatures::HUNTED));
            }
            Motion::Bounty { target: to, coins }
        }
        "war" | "peace" | "ally" | "treaty" | "break" => {
            if !world.factions.contains_key(&faction) || faction == c.faction {
                return Err(format!("'{faction}' is not another faction"));
            }
            // The Old Wyrm is a beast on a hoard, not a people to treat with (the user, Nov 10 2026):
            // the Brotherhood kept a note to "pursue fair treaties" with it.
            if crate::wyrm::of_people(world, &faction).is_some() {
                return Err(format!("{} is a beast, not a people: no council makes war, peace or treaty with it; a band hunts it in its lair", world.people_name(&faction)));
            }
            if motion == "break" && !f.allies.contains(&faction) && world.treaty(&c.faction, &faction).is_none() {
                // The Pact broke its treaty 12-2 to renew war and put "break" again next session: the truce outlives it.
                let truce = world.truce(&c.faction, &faction).map_or(String::new(), |t| format!("; the truce of your peace holds until Day {}; only a war motion breaks it, before the valley (it counts as two broken treaties)", day_of(t)));
                return Err(format!("you have neither alliance nor treaty with {}{truce}", world.factions[&faction].name));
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
        // A lever of the realm, tried on a copy first: one that could not be carried out is not put to a vote.
        k if crate::economy::LEVERS.contains(&k) => {
            // Session 1768: the Crimson Pact put a war aim against the Brotherhood to the council eight
            // times to answer Bob's killing, at war with nobody, and were told only "write it as what=how"
            // with "pact=land", their own name, as the example: a war aim follows a war declared.
            let foes: Vec<String> = world.factions.keys().filter(|o| world.is_hostile(&c.faction, o)).map(|o| world.people_name(o)).collect();
            if k == "war_aim" && foes.is_empty() {
                return Err("your people are at war with no one, and a war aim is what a war is fought for: to make war, first propose motion war with faction (the people's id); once it is declared, set the aim. A bounty answers one killer without a war".into());
            }
            let eg = match k {
                "produce" => "rule \"iron_ore=more\"".to_string(),
                "trade" => "rule \"wood=sell 100\"".into(),
                "route" => "rule \"1=mirelake,ashford\" (wagon number=places)".into(),
                "wagon" => "rule \"1=guards\" (wagon number=capacity, speed or guards)".into(),
                "spy" => "rule \"<people id>=on\"".into(),
                "war_aim" => format!("rule \"<foe's people id>=land\" (land, tribute or any; at war with {})", foes.join(", ")),
                "war_plan" => "rule \"war=defend\" (attack, defend or off)".into(),
                "build" => "rule \"<building>=want\", or \"<building>@<place id>=want\" for a place of your land".into(),
                _ => "rule \"<place id>=on\"".into(),
            };
            let text = if rule.is_empty() { law.clone() } else { rule.clone() };
            // Session 1788: Fuocanti put the wagon-guard motion 5 times with no rule, its words in why or
            // law, told only "write it as what=how": name the empty field and show the whole reply.
            if !text.contains('=') {
                let ex = eg.split('"').nth(1).unwrap_or("");
                return Err(format!("no rule given: a {k} motion's what=how goes in its own field beside why, {{\"motion\":\"{k}\",\"rule\":\"{ex}\",\"why\":\"...\"}} ({eg})"));
            }
            let said = crate::economy::lever(&mut world.clone(), content, &c.faction, k, &text, &mut Log::default()).map_err(|e| format!("{e} (write it as {eg})"))?;
            Motion::Lever { kind: k.to_string(), text, said }
        }
        _ => return Err("motion must be demolish, pay, terms, sell, tax, guards, pass, revoke, law, repeal, war, peace, ally, pact, treaty, break, produce, trade, route, wagon, spy, war_aim, war_plan, expand or build (what the builders should raise, rule \"<building>=want\" or \"<building>@<place id>=want\"); laying a building needs nobody's leave".into()),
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
pub const RUIN_COPY: &str = "ruin_transcript";

/// At a ruin with a ruin-reader's lens and a parchment carried: old writing can be copied.
pub(super) fn can_copy_ruin(world: &World, content: &Content, c: &Character) -> bool {
    RUIN_KINDS.contains(&world.places[&c.place].kind.as_str())
        && c.inventory.get("parchment").is_some_and(|n| *n > 0)
        && c.inventory.iter().any(|(i, n)| *n > 0 && content.items.get(i).is_some_and(|d| d.reads_ruins > 0))
}

pub(super) fn explore(world: &mut World, content: &Content, cid: &str, log: &mut Log) -> Result<(), String> {
    let tick = world.tick;
    // Setting out from home, one takes what the pack lacks of the road's food from the store.
    let me_c = &world.characters[cid];
    let mut short = if world.has_needs(me_c) { SUPPLIES.saturating_sub(road_supplies(content, me_c).iter().map(|(_, n)| n).sum()) } else { 0 };
    let mut stored = home_store_food(world, content, me_c);
    stored.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let fid = me_c.faction.clone();
    for (k, n) in stored {
        if short == 0 {
            break;
        }
        let m = n.min(short);
        bag_take(&mut world.factions.get_mut(&fid).unwrap().stockpile, &k, m);
        bag_add(&mut world.characters.get_mut(cid).unwrap().inventory, &k, m);
        short -= m;
    }
    let c = world.characters[cid].clone();
    let here = c.place.clone();
    let me = world.char_name(&c.id);
    let (unknown, homes) = unknown_roads(world, cid, &here);
    let left = finds_left(world, content, &here);
    let dowse = dowsable(world, content, &c, &here);
    let delve = delvable(world, content, &c, &here);
    let at_sea = sea_open(world, content, &c, &here);
    let charted = !at_sea && unknown.is_empty() && left == 0 && homes.is_empty() && untold_relic(world, content, &here).is_none() && !dowse && delve == 0;
    // Supplies for the road: whatever food the explorer carries most of. Copying a ruin's writing
    // is no road and takes none: Ilyra and Iven walked the Ashen Ruins to the Athenaeum and back
    // for fish to copy there, and Ilyra copied twice with 14 parchment and a lens (session 1071).
    let mut food = road_supplies(content, &c);
    let fed = road_fed(world, content, &c);
    let copy = !at_sea && (charted || !fed) && can_copy_ruin(world, content, &c);
    if charted && !copy {
        return Err(format!("the country around {} is charted; nothing more is hidden here", world.place_name(&here)));
    }
    if copy || !world.has_needs(&c) {
        food.clear();
    }
    food.sort_by(|a, b| b.1.cmp(&a.1));
    if !copy && !fed {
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
    if at_sea {
        voyage(world, content, cid, &me, log);
        return Ok(());
    }
    practice(world.tick, world.characters.get_mut(cid).unwrap(), "exploring", 4.0);
    let level = explore_level(&c, content, &world.places[&here].kind);
    wear(world, content, cid, Some("exploring"), log);
    // A survey-lantern's light by night shows faint trails: Seraphine Voss wanted explorers not
    // to stop at nightfall (session 931), and twelve hidden places wait to be found.
    let lit = crate::sim::is_night(tick) && c.inventory.iter().any(|(i, n)| *n > 0 && content.items.get(i).is_some_and(|d| d.trails));
    let chance = (0.25 + 0.1 * level as f64).min(if lit { 0.95 } else { 0.8 });
    let relic = untold_relic(world, content, &here).is_some_and(|r| r.min_skill <= level);
    if delve > 0 && unknown.is_empty() && !copy {
        world.places.get_mut(&here).unwrap().finds = Some(delve);
        // The candles burn down in the dark whatever finer kit is carried.
        if let Some(id) = c.inventory.iter().find(|(i, n)| **n > 0 && content.items.get(*i).is_some_and(|d| d.delves == delve)).map(|(i, _)| i.clone()) {
            wear(world, content, cid, Some(&id), log);
        }
        log.push(tick, "discovered", Some(&here), &[cid], format!("{me} rings the candles round the needle in the dark of {} and finds a way down to galleries no one charted: {delve} finds wait there for explore, to whoever goes first.", world.place_name(&here)));
    } else if copy {
        // Seraphine Voss's faithful transcription (session 967): charted ruins still bear old
        // writing, copied by lens onto parchment, worn passages left marked as uncertain.
        // Seraphine's copying cradle (session 1024) holds the worn original flat: never too worn,
        // and more than one sheet a sitting.
        let cradle = c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(i, _)| content.items.get(i)).map(|d| d.copies).max().unwrap_or(0);
        let text = if cradle > 0 || rand::thread_rng().gen_bool(chance) {
            let sheets = cradle.max(1).min(c.inventory.get("parchment").copied().unwrap_or(0));
            let me_c = world.characters.get_mut(cid).unwrap();
            bag_take(&mut me_c.inventory, "parchment", sheets);
            *me_c.inventory.entry(RUIN_COPY.into()).or_default() += sheets;
            format!("{me} reads the old writing at {} through a lens and copies it faithfully onto {sheets} parchment, the worn passages marked uncertain.", world.place_name(&here))
        } else {
            format!("{me} pores over the old writing at {} but it is too worn to read today.", world.place_name(&here))
        };
        log.push(tick, "explore", Some(&here), &[cid], text);
    } else if unknown.is_empty() && (left > 0 || relic || dowse) && rand::thread_rng().gen_bool(chance) {
        let text = find(world, content, &here, cid, &me, level);
        if left > 0 {
            world.places.get_mut(&here).unwrap().finds = Some(left - 1);
        }
        log.push(tick, "discovered", Some(&here), &[cid], text);
    } else if !unknown.is_empty() && rand::thread_rng().gen_bool(chance) {
        let found = &unknown[0];
        world.places.get_mut(found).unwrap().known.push(cid.to_string());
        let p = &world.places[found];
        log.push(tick, "discovered", Some(&here), &[cid], format!("{me} finds a way from {} to a place they never knew: {}. {} Only they know the way, unless they tell it.", world.place_name(&here), p.name, p.description));
    } else if let Some(found) = homes.first().filter(|_| rand::thread_rng().gen_bool(if lit { chance } else { chance / 4.0 })) {
        // Told where they stand, so its people learn their hideout is found, and by whom.
        world.places.get_mut(found).unwrap().known.push(cid.to_string());
        let people = world.factions.values().find(|f| &f.home == found).map_or(String::new(), |f| f.name.clone());
        let p = &world.places[found];
        if crate::wyrm::sealed(world, cid, found) {
            let text = format!("{me} follows a faint path from {} to the door of {}: {}. Only they know the way, unless they tell it.", world.place_name(&here), p.name, crate::wyrm::DOOR);
            log.push(tick, "discovered", Some(&here), &[cid], text);
            return Ok(());
        }
        log.push(tick, "discovered", Some(found), &[cid], format!("{me} follows a faint path from {} and comes out at {}, the hidden home of {people}: {} Only they know the way, unless they tell it.", world.place_name(&here), p.name, p.description));
    } else {
        log.push(tick, "explore", Some(&here), &[cid], format!("{me} searches the wild country beyond {} and finds only old tracks.", world.place_name(&here)));
    }
    Ok(())
}

/// Whether exploring at `p` goes to sea: a harbour, a ship carried that `c` can sail, and the sea
/// beyond still holding finds.
pub fn sea_open(world: &World, content: &Content, c: &Character, p: &str) -> bool {
    world.sail_pace(&c.id) > 1.0 && sea_left(world, content, p) > 0 && harbours(world, content).iter().any(|h| h == p)
}

pub fn sea_left(world: &World, content: &Content, p: &str) -> u32 {
    content.explore.sea.finds.saturating_sub(world.sea.get(p).copied().unwrap_or(0))
}

/// A voyage out from a harbour: by seafaring and the ship's pace it may find an island no one
/// knew (once each in the world) or a wreck, and spends one of the sea's finds there.
pub(super) fn voyage(world: &mut World, content: &Content, cid: &str, me: &str, log: &mut Log) {
    use rand::seq::SliceRandom;
    let (tick, here) = (world.tick, world.characters[cid].place.clone());
    // Artefici's sevenfold sounding reel (session 1585): the depths read, the deeper wrecks found.
    let reel = world.characters[cid].inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(i, _)| content.items.get(i).filter(|d| d.sounds > 0).map(|d| (i.clone(), d.sounds))).max_by_key(|r| r.1);
    let level = skill_level(&world.characters[cid], "seafaring") + ((world.sail_pace(cid) - 1.0) * 5.0).round() as u32 + reel.as_ref().map_or(0, |r| r.1);
    if let Some((id, _)) = &reel {
        wear(world, content, cid, Some(id), log);
    }
    practice(tick, world.characters.get_mut(cid).unwrap(), "seafaring", 4.0);
    let mut rng = rand::thread_rng();
    if !rng.gen_bool((0.25 + 0.1 * level as f64).min(0.8)) {
        log.push(tick, "explore", Some(&here), &[cid], format!("{me} sails out beyond {} and finds only open water.", world.place_name(&here)));
        return;
    }
    *world.sea.entry(here.clone()).or_default() += 1;
    let isles: Vec<&crate::content::IsleDef> = content.explore.sea.isles.iter().filter(|d| !world.places.values().any(|p| p.name == d.name)).collect();
    let wrecks: Vec<&crate::content::CacheDef> = content.explore.sea.wrecks.iter().filter(|w| w.min_skill <= level).collect();
    if let Some(d) = isles.choose(&mut rng).filter(|_| wrecks.is_empty() || rng.gen_bool(0.5)) {
        let id = world.add_isle(&here, d, cid);
        let goods: Vec<String> = world.places[&id].resources.iter().map(|r| content.item_name(&r.def.item)).collect();
        log.push(tick, "discovered", Some(&here), &[cid], format!("{me} sails out beyond {} and sights land no one knew: {}, {}h away by sea. {} It holds {}. Only they know the way, unless they tell it; a watch post there makes it their people's land.", world.place_name(&here), d.name, world.road_hours(&here, &id), d.description, goods.join(", ")));
    } else if let Some(w) = wrecks.choose(&mut rng) {
        let ground = &mut world.places.get_mut(&here).unwrap().ground;
        for (k, n) in &w.bag {
            bag_add(ground, k, *n);
        }
        log.push(tick, "discovered", Some(&here), &[cid], format!("{me} sails out beyond {} and finds {}: {} brought ashore, left lying for the taking.", world.place_name(&here), w.text, bag_text_coins(content, &w.bag)));
    } else {
        log.push(tick, "explore", Some(&here), &[cid], format!("{me} sails out beyond {} and finds only open water.", world.place_name(&here)));
    }
}

/// How often the drowned rise under a ship setting out over a sea lane, and what they tear.
pub(super) const DEEP: f64 = 0.3;
pub(super) const DEEP_HARM: f32 = 15.0;

/// Vittoria's sea rite (session 1598): the drowned rise under a ship over a sea lane. Something
/// hallowed aboard (hallowed salt, holy water, red coral spent; a reliquary or silver held), or
/// in the people's store when setting out from home, turns them back; else the living aboard are
/// torn, never below 10.
pub(super) fn drowned_rise(world: &mut World, content: &Content, aboard: &[String], log: &mut Log) {
    if !rand::thread_rng().gen_bool(DEEP) {
        return;
    }
    let (tick, here) = (world.tick, world.characters[&aboard[0]].place.clone());
    let me = world.char_name(&aboard[0]);
    let living: Vec<String> = aboard.iter().filter(|o| world.characters[*o].species != "undead").cloned().collect();
    if living.is_empty() {
        return;
    }
    let spent = |k: &str| content.items.get(k).is_some_and(|d| d.kind == "material");
    let held = living.iter().find_map(|o| crate::combat::hallowed(&world.characters[o], content).map(|k| (o.clone(), k)));
    let ward = if let Some((o, k)) = held {
        if spent(&k) {
            bag_take(&mut world.characters.get_mut(&o).unwrap().inventory, &k, 1);
        }
        Some(k)
    } else {
        let home = living.iter().find_map(|o| world.factions.get(&world.characters[o].faction).filter(|f| f.home == here).map(|_| world.characters[o].faction.clone()));
        home.and_then(|f| {
            let s = &mut world.factions.get_mut(&f).unwrap().stockpile;
            let k = s.iter().find(|(k, n)| **n > 0 && spent(k) && content.items.get(*k).is_some_and(|d| d.hallows)).map(|(k, _)| k.clone())?;
            bag_take(s, &k, 1);
            Some(k)
        })
    };
    if let Some(k) = ward {
        log.push(tick, "deep", Some(&here), &[aboard[0].as_str()], format!("Off {}, the drowned rise under {me}'s ship, but the {} aboard turns them back into the deep.", world.place_name(&here), content.item_name(&k)));
        return;
    }
    for o in &living {
        let c = world.characters.get_mut(o).unwrap();
        if c.health > 10.0 {
            c.health = (c.health - DEEP_HARM).max(10.0);
        }
    }
    let names: Vec<String> = living.iter().map(|o| world.char_name(o)).collect();
    let told: Vec<&str> = living.iter().map(String::as_str).collect();
    log.push(tick, "deep", Some(&here), &told, format!("Off {}, the drowned rise under {me}'s ship and claw at all aboard: {} torn (up to {DEEP_HARM:.0} health). Something hallowed carried aboard (hallowed salt, holy water, red coral spent; a reliquary or a mariner's pearl drowned-ward, knot_drowned_ward, kept) or in one's people's store at home when setting out turns them back.", world.place_name(&here), names.join(", ")));
}

pub(super) fn order_place(o: &Order) -> Option<&String> {
    match o {
        Order::Gather { place, .. } | Order::Raid { place } | Order::Hold { place } => Some(place),
        Order::Idle | Order::Guard | Order::Mend | Order::Patrol => None,
    }
}

/// ", keeps 3 coins a day" for a minion that takes upkeep.
pub fn keep_text(world: &World, content: &Content, kind: &str) -> String {
    match world.creature_kinds.get(kind).filter(|d| !d.upkeep.is_empty()) {
        Some(d) => {
            let or: String = d.upkeep_or.iter().map(|b| format!(" or {}", bag_text_coins(content, b))).collect();
            format!("; it takes {}{or} each dawn and a fifth more for each other of its kind your people keep, or leaves", bag_text_coins(content, &d.upkeep))
        }
        None => String::new(),
    }
}

pub fn order_text(world: &World, content: &Content, o: &Order) -> String {
    match o {
        Order::Idle => "idle".into(),
        Order::Guard => "guard home".into(),
        Order::Gather { place, item, mend } => {
            let spent = world.places.get(place).is_some_and(|p| p.resources.iter().filter(|r| &r.def.item == item).all(|r| r.def.stock < 1.0));
            let why = if *mend { " for the mending" } else { "" };
            format!("gather {} at {}{why}{}", content.item_name(item), world.place_name(place), if spent { " (spent: they wait on its regrowth)" } else { "" })
        }
        Order::Raid { place } => format!("raid {}", world.place_name(place)),
        Order::Hold { place } => format!("hold {}", world.place_name(place)),
        Order::Mend => "mend worn buildings at home".into(),
        Order::Patrol => "patrol: burn the enemy's unguarded buildings near by, fall on its weaker folk".into(),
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

/// Store credit: trust among a people never bought anything but a spy's report (thefts through an
/// inside hand 0, bribes 0-3 a session, sessions 1780-1789, while six outsiders stood 93-100 among
/// the Pact). One they trust takes goods from their store on their word, 10 coins' worth for each
/// point past 20, and repays it within two days by any gift to their store or treasury. It once
/// asked the inner circle (60), but since standing fades no one stood past 52 anywhere and no store
/// lent in 20 sessions (session 2063); a bribe's borrowed standing lends nothing.
pub const CREDIT_HOURS: u64 = 48;

pub fn credit_limit(world: &World, cid: &str, fid: &str) -> u32 {
    let t = world.trust(cid, fid);
    if crate::wyrm::of_people(world, fid).is_some() || world.bought(cid, fid).is_some() || t < crate::state::TRUSTED {
        return 0;
    }
    ((t - 20.0) * 10.0) as u32
}

/// Their treasures and relics, kept for renown, are not lent: the Pact's store offered Saint Aud's Bell first.
pub(super) fn lendable(content: &Content, item: &str) -> bool {
    content.items.get(item).is_some_and(|d| !d.treasure && d.renown == 0)
}

/// One's unpaid credit with people `fid`, open or broken and not yet made good.
pub fn credit_of<'a>(world: &'a World, cid: &str, fid: &str) -> Option<&'a Contract> {
    world.contracts.iter().find(|k| k.debtor == cid && k.creditor == fid && k.status != Deal::Fulfilled)
}

/// A gift to people `fid`'s store or treasury pays down one's credit there at going prices.
pub(super) fn repay_credit(world: &mut World, content: &Content, cid: &str, fid: &str, items: &Bag, log: &mut Log) {
    let worth: u32 = items.iter().map(|(k, n)| if k == COINS { *n } else { n * going_price(world, content, k).max(1) }).sum();
    let tick = world.tick;
    let Some(k) = world.contracts.iter_mut().find(|k| k.debtor == cid && k.creditor == fid && k.status != Deal::Fulfilled) else { return };
    let owed = k.owed.entry(COINS.to_string()).or_default();
    *owed = owed.saturating_sub(worth);
    let left = *owed;
    if left > 0 {
        log.push_data(tick, "credit_paid", None, &[cid], format!("{} pays down their credit with {}: {left} coins' worth still owed.", world.char_name(cid), world.people_name(fid)), json!({"news_for": fid, "left": left}));
        return;
    }
    let late = k.status != Deal::Open;
    k.status = Deal::Fulfilled;
    let id = k.id;
    world.contracts.retain(|k| k.id != id);
    world.characters.get_mut(cid).unwrap().reputation += if late { 4 } else { 1 };
    // Paid on time, their word is worth more among them; late, the standing it burned stays gone.
    if !late {
        world.keep_standing(cid, fid, 5.0);
    }
    let how = if late { "late, and makes good the broken word" } else { "in full, and stands higher among them" };
    log.push_data(tick, "debt_paid", None, &[cid], format!("{} repays their credit with {} {how}.", world.char_name(cid), world.people_name(fid)), json!({"news_for": fid, "credit": true}));
    live(world, content, cid, "keep_word", log);
}

/// The people whose counting house stands at `place`, who buy broken tallies there.
pub fn debt_buyer(world: &World, content: &Content, place: &str) -> Option<String> {
    world.places.get(place)?.buildings.iter().find(|b| content.buildings.get(&b.kind).is_some_and(|d| d.collects)).and_then(|b| b.faction.clone())
}

/// What is owed, in coins at going prices.
pub fn debt_worth(world: &World, content: &Content, owed: &Bag) -> u32 {
    owed.iter().map(|(k, n)| if k == COINS { *n } else { n * going_price(world, content, k).max(1) }).sum()
}

/// Each dawn a sold tally's people take what coins its debtor's purse and chest hold, till paid.
pub fn dun(world: &mut World, log: &mut Log) {
    let tick = world.tick;
    for i in 0..world.contracts.len() {
        let k = &world.contracts[i];
        let (Some(d), Some(f)) = (world.characters.get(&k.debtor), world.factions.get(&k.creditor)) else { continue };
        let owed = k.owed.get(COINS).copied().unwrap_or(0);
        if k.status != Deal::Sold || owed == 0 || (d.coins == 0 && d.chest.get(COINS).copied().unwrap_or(0) == 0) {
            continue;
        }
        let (debtor, fid, people, name) = (k.debtor.clone(), k.creditor.clone(), f.name.clone(), d.name.clone());
        let d = world.characters.get_mut(&debtor).unwrap();
        let purse = owed.min(d.coins);
        d.coins -= purse;
        let chest = (owed - purse).min(d.chest.get(COINS).copied().unwrap_or(0));
        bag_take(&mut d.chest, COINS, chest);
        let left = owed - purse - chest;
        world.factions.get_mut(&fid).unwrap().treasury += purse + chest;
        world.contracts[i].owed.insert(COINS.to_string(), left);
        if left == 0 {
            world.contracts[i].status = Deal::Fulfilled;
        }
        let rest = if left == 0 { "the tally is paid".to_string() } else { format!("{left} still owed") };
        log.push_data(tick, "dun", None, &[&debtor], format!("{people}'s counting house takes {} coins from {name}'s purse and chest on the debt it bought: {rest}.", purse + chest), json!({"news_for": fid}));
    }
    world.contracts.retain(|k| k.status != Deal::Fulfilled);
}

/// Credit unpaid by its day: the people's trust is gone at once, and its folk are angry.
pub fn credit_broken(world: &mut World, content: &Content, k: &Contract, log: &mut Log) {
    let (tick, fid, cid) = (world.tick, k.creditor.as_str(), k.debtor.as_str());
    world.burn(cid, fid);
    if let Some(d) = world.characters.get_mut(cid) {
        d.reputation -= 3;
    }
    let (me, people) = (world.true_name(cid), world.people_name(fid));
    let owed = bag_text_coins(content, &k.owed);
    log.push_data(tick, "debt_broken", None, &[cid], format!("{me} took goods from {people}'s store on their trust and never paid ({owed}): their standing among {people} is gone. Paid by {}, the debt is made good.", clock(k.due + crate::state::LATE_HOURS)), json!({"news_for": fid, "credit": true}));
    let folk: Vec<String> = world.characters.values().filter(|o| o.alive && o.faction == fid).map(|o| o.id.clone()).collect();
    for o in folk {
        crate::mood::feel(world, content, &o, "anger", 40.0, cid, format!("{me} took from our store on our trust and never paid {owed}"), log);
    }
    betray(world, content, cid, "break_word", log);
}

/// Gifts from a debtor to a creditor pay down open contracts (those from id `since` on).
pub fn settle_debts(world: &mut World, content: &Content, from: &str, to: &str, items: &Bag, since: u64, log: &mut Log) {
    let tick = world.tick;
    let mut left = items.clone();
    let mut done = vec![];
    for k in world.contracts.iter_mut().filter(|k| k.status != Deal::Fulfilled && k.debtor == from && k.creditor == to && k.id >= since) {
        for (item, owed) in k.owed.iter_mut() {
            let pay = left.get(item).copied().unwrap_or(0).min(*owed);
            *owed -= pay;
            if pay > 0 {
                bag_take(&mut left, item, pay);
            }
        }
        k.owed.retain(|_, v| *v > 0);
        if k.owed.is_empty() {
            done.push((k.id, k.status == Deal::Broken));
            k.status = Deal::Fulfilled;
        }
    }
    for (id, late) in done {
        // Paid late, the broken word is mended: the name it cost comes back, and part of the trust.
        if let Some(c) = world.characters.get_mut(from) {
            c.reputation += if late { 4 } else { 1 };
        }
        if late {
            let r = world.characters.get_mut(to).unwrap().mind.relations.entry(from.to_string()).or_default();
            r.shift(2);
            r.note = "broke their word on a debt, then paid it late".into();
        }
        let place = world.characters[from].place.clone();
        let how = if late { "late, and made good the broken" } else { "their" };
        log.push(tick, "debt_paid", Some(&place), &[from, to], format!("{} has repaid {how} debt to {} (contract #{id}).", world.char_name(from), world.char_name(to)));
        world.befriend(from, to, 0.0);
        live(world, content, from, "keep_word", log);
    }
}
