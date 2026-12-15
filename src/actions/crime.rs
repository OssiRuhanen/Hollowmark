//! Clues, fences, pilfering, locks and watches, gaols, labour and traps.

use super::*;

/// Stealth one needs to strike from hiding.
pub const BACKSTAB_STEALTH: u32 = 10;

/// The best small blade one carries, and its power.
pub fn blade<'a>(c: &Character, content: &'a Content) -> Option<(&'a str, u32)> {
    c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get_key_value(k.as_str())).filter(|(_, d)| d.kind == "weapon" && d.light).map(|(k, d)| (k.as_str(), d.power as u32)).max_by_key(|x| x.1)
}
pub const CLUE_DAYS: u64 = 7;
/// How many of a people's last thefts its record keeps.
pub const KEPT: usize = 5;

/// The alarms `c` may answer: thieves a fellow of their people worked out this week for a theft
/// from it, standing free here or a road away, while `c` is fed and armed. The Brotherhood's
/// investigators named thieves alone and nobody came (the Brotherhood's proposal, session 1659).
/// Each: the thief, who worked it out, and the goods.
pub fn alarms<'a>(world: &'a World, content: &Content, c: &Character) -> Vec<(&'a Character, String, String)> {
    if c.faction.is_empty() || c.hunger >= 60.0 || weapons(c, content).iter().all(Option::is_none) {
        return vec![];
    }
    let near = world.neighbors(&c.place, &c.id);
    let mut out: Vec<(&Character, String, String)> = vec![];
    for k in world.clues.iter().filter(|k| !k.poison && !k.items.is_empty() && k.people == c.faction && k.thief != c.id && world.tick < k.until() && !k.solved_by.contains(&c.id) && (!k.claimed || world.wrongs.iter().any(|w| w.from == k.people && w.thief == k.thief))) {
        let Some(by) = k.solved_by.iter().filter(|s| !k.masked.contains(s)).filter_map(|s| world.characters.get(s)).find(|o| o.faction == c.faction) else { continue };
        let Some(t) = world.characters.get(&k.thief).filter(|t| t.alive && t.gaoled <= world.tick && !in_sanctuary(t) && (t.place == c.place || near.contains(&t.place))) else { continue };
        if !out.iter().any(|a| a.0.id == t.id) {
            out.push((t, by.name.clone(), bag_text_coins(content, &k.items)));
        }
    }
    out
}

/// A theft unseen leaves a clue, and a mark on the robbed people's record until got back.
pub(super) fn clue(world: &mut World, k: Clue) {
    if let Some(f) = world.factions.get_mut(&k.people) {
        f.kept.push((k.tick, false));
        let over = f.kept.len().saturating_sub(KEPT);
        f.kept.drain(..over);
    }
    world.clues.push(k);
}

/// Goods one took unseen this week (their clue stands) are hot.
pub fn hot(world: &World, cid: &str, item: &str) -> u32 {
    world.clues.iter().filter(|k| k.thief == cid && !k.poison && k.let_in.is_empty() && world.tick < k.until()).map(|k| k.items.get(item).copied().unwrap_or(0)).sum()
}

/// What of `item` others see `o` carry to trade: not what they took unseen while it is hot, so a
/// thief sells it by other roads (a fence, a den, a quiet word) rather than having every passer-by
/// told of it (Ossi, Dec 5 2026).
pub fn shown(world: &World, o: &Character, item: &str) -> u32 {
    o.inventory.get(item).copied().unwrap_or(0).saturating_sub(hot(world, &o.id, item))
}

/// Named works and relics: their owners know them on sight.
pub fn marked(content: &Content, item: &str) -> bool {
    item.contains('@') || content.items.get(item).is_some_and(|d| d.renown > 0)
}

/// Each hour, stolen named works and relics are known by their owners' eyes: the robbed (their
/// people, or the one robbed) awake where the thief fights with them (a pack is not seen), or at the thief's people's home
/// where they lie in its store and the robbed stand in its inner circle, work out the theft. Seen
/// on another's back, the robbed learn who carries them, not who stole them. Handyman Pete carried Second-hand Mikey's masterwork litter about Bloodbriar beside him and
/// nothing came of it, and the Pact's relics went Pact-Library-Pact by three masked thefts, each
/// unseen (session 1778).
pub fn recognise(world: &mut World, content: &Content, log: &mut Log) {
    let tick = world.tick;
    for i in 0..world.clues.len() {
        let k = &world.clues[i];
        // A thief who walks off at once is away before anyone looks twice.
        if k.poison || !k.let_in.is_empty() || tick >= k.until() || tick < k.tick + 2 {
            continue;
        }
        let marks: Vec<String> = k.items.keys().filter(|m| marked(content, m) && !k.hot.contains_key(*m)).cloned().collect();
        if marks.is_empty() {
            continue;
        }
        world.clues[i].marked = true;
        let k = &world.clues[i];
        let (thief, victim, day) = (k.thief.clone(), k.victim.clone(), day_of(k.tick));
        let owner = |o: &Character| o.id != thief && o.alive && !o.asleep && !travelling(o) && !k.solved_by.contains(&o.id) && (!k.people.is_empty() && o.faction == k.people || robbed(world, o, k));
        let names = |held: &Bag| marks.iter().filter(|m| held.get(*m).is_some_and(|n| *n > 0)).map(|m| content.item_name(m)).collect::<Vec<_>>().join(", ");
        // (who saw, who holds, the store they lie in or none for a back, what). Goods back with
        // the one robbed, or a people's back among its folk, are no one's to find.
        let mut found: Vec<(String, String, Option<String>, String)> = vec![];
        for h in world.characters.values().filter(|h| h.alive && !travelling(h) && h.name != victim && !(victim.ends_with("stockpile") && h.faction == k.people)) {
            // Only what one fights with is seen; a pack is one's own: 550 recognitions of loot in
            // thieves' packs laid most of the Brotherhood's claims (Dec 4 2026).
            let worn: Bag = gear(h, content).into_iter().map(|(g, _)| (g.to_string(), 1)).collect();
            let what = names(&worn);
            if !what.is_empty() {
                // One who saw them on another than the thief sees them so once; past four who
                // know, word goes by the alarm, not by more eyes.
                let known = if h.id == thief { k.solved_by.len() } else { k.eyed.len() };
                found.extend(present(world, &h.id).into_iter().filter(|o| known < 4 && owner(o) && (h.id == thief || !k.eyed.contains(&o.id))).map(|o| (o.id.clone(), h.id.clone(), None, what.clone())));
            }
        }
        if let Some(f) = world.characters.get(&thief).filter(|t| t.alive && t.faction != k.people).and_then(|t| world.factions.get(&t.faction)) {
            let kept = names(&f.stockpile);
            if !kept.is_empty() {
                for o in world.characters.values().filter(|o| o.place == f.home && owner(o) && world.trust(&o.id, &world.characters[&thief].faction) >= INNER) {
                    if !found.iter().any(|x| x.0 == o.id) {
                        found.push((o.id.clone(), thief.clone(), Some(f.name.clone()), kept.clone()));
                    }
                }
            }
        }
        // Those who saw the same, alike (a mask or a face), are told as one.
        let mut groups: Vec<(String, Option<String>, Option<String>, String, Vec<String>)> = vec![];
        for (o, h, store, what) in found {
            let mask = world.masked(&world.characters[&o], &world.characters[&h]).map(|g| g.name.clone());
            match groups.iter_mut().find(|g| g.0 == h && g.1 == store && g.2 == mask) {
                Some(g) => g.4.push(o),
                None => groups.push((h, store, mask, what, vec![o])),
            }
        }
        for (h, store, mask, what, seers) in groups {
            let here = world.characters[&seers[0]].place.clone();
            let hn = mask.clone().unwrap_or_else(|| world.true_name(&h));
            let on = seers.iter().map(|o| world.true_name(o)).collect::<Vec<_>>().join(", ");
            let know = if seers.len() == 1 { "knows" } else { "know" };
            let seen = store.as_ref().map_or(format!("on {hn}'s back"), |s| format!("in {s}'s store"));
            let k = &mut world.clues[i];
            let caught = h == thief;
            for o in &seers {
                if caught {
                    k.solved_by.push(o.clone());
                    if mask.is_some() {
                        k.masked.push(o.clone());
                    }
                } else {
                    k.eyed.push(o.clone());
                }
            }
            let (theirs, mine, text) = if caught {
                let mine = store.as_ref().map_or("on my back".to_string(), |s| format!("in {s}'s store"));
                (format!("{hn} stole {what} from {victim} on Day {day}: I saw it {seen}."), format!("{on} {know} {what}, which I took from {victim} on Day {day}: they saw it {mine}."), format!("{on} {know} {what} {seen}, stolen from {victim} on Day {day}: {hn} is the thief."))
            } else {
                (format!("{hn} carries {what}, stolen from {victim} on Day {day}; who stole it I do not know."), format!("{on} {know} {what} I carry: stolen from {victim} on Day {day}."), format!("{on} {know} {what} {seen}: stolen from {victim} on Day {day}."))
            };
            for o in &seers {
                world.characters.get_mut(o).unwrap().mind.knowledge.push(theirs.clone());
            }
            world.characters.get_mut(&h).unwrap().mind.knowledge.push(mine);
            let actors: Vec<&str> = seers.iter().map(String::as_str).chain([h.as_str()]).collect();
            log.push_data(tick, "recognise", Some(&here), &actors, text, json!({"store": store.is_some(), "thief": caught}));
        }
    }
}

/// Of goods taken from `from`'s pack or a people's store, those its holders had themselves stolen
/// this week (coins carry no marks): no claim is laid for them.
pub(super) fn stolen_back(world: &World, store: Option<&str>, from: &str, items: &Bag) -> Bag {
    let holders: Vec<&str> = match store {
        Some(fid) => world.characters.values().filter(|o| o.faction == fid).map(|o| o.id.as_str()).collect(),
        None => vec![from],
    };
    items.iter().filter(|(k, _)| *k != COINS).map(|(k, n)| (k.clone(), (*n).min(holders.iter().map(|h| hot(world, h, k)).sum()))).filter(|(_, n)| *n > 0).collect()
}

/// Hot goods sold to a market or the caravan, `paid` what they fetched: where a fence's building
/// stands (the Brotherhood's den) they go at full worth, a fifth of it to its people; elsewhere the
/// buyer knows another's marks on them and pays half, and all awake who stand by learn who took
/// them, to claim, seize or fight for it (the Brotherhood's proposal, session 1659: an underworld
/// trade with an investigator's counterplay). Returns what the seller does not get, what of it goes
/// back to the buyer, and what is told.
pub fn fence(world: &mut World, content: &Content, cid: &str, hot: &Bag, paid: u32) -> (u32, u32, String) {
    if hot.is_empty() || paid == 0 {
        return (0, 0, String::new());
    }
    let (here, tick) = (world.characters[cid].place.clone(), world.tick);
    let goods = content.bag_text(hot);
    let den = world.places[&here].buildings.iter().find(|b| content.buildings.get(&b.kind).is_some_and(|d| d.fence)).and_then(|b| b.faction.clone());
    if let Some(f) = den.and_then(|fid| world.factions.get_mut(&fid)) {
        let cut = paid / 5;
        f.treasury += cut;
        f.flow("fence", cut as i64);
        return (cut, 0, format!(" The {goods} were stolen: {}'s fence here takes them at full worth, {cut} coins of it to its treasury.", f.name));
    }
    let half = paid / 2;
    let seen: Vec<String> = present(world, cid).iter().filter(|o| !o.asleep).map(|o| o.id.clone()).collect();
    let masks: Vec<String> = seen.iter().filter(|s| world.masked(&world.characters[*s], &world.characters[cid]).is_some()).cloned().collect();
    let mut victims: Vec<String> = Vec::new();
    for k in world.clues.iter_mut().filter(|k| k.thief == cid && !k.poison && tick < k.until() && hot.keys().any(|i| k.items.contains_key(i))) {
        if !victims.contains(&k.victim) {
            victims.push(k.victim.clone());
        }
        for s in &seen {
            if !k.solved_by.contains(s) {
                k.solved_by.push(s.clone());
                // One who sees only the seller's mask knows the deed, not whose people did it.
                if masks.contains(s) {
                    k.masked.push(s.clone());
                }
            }
        }
    }
    let names: Vec<&str> = seen.iter().map(|s| world.characters[s].name.as_str()).collect();
    let by = if names.is_empty() { String::new() } else { format!(", and {} see whose they were", names.join(", ")) };
    (half, half, format!(" The {goods} bear {}'s marks: the buyer pays half for stolen goods{by} ({}).", victims.join(" and "), fence_shop_hint(content)))
}

/// Where no fence stands, the thief hears that any people may raise one. Adanneon sold some 70
/// stolen goods at half at Ashford and wrote "a proper fence would have paid better", while the
/// fence's shop was a bare id in a list of 120 and no people raised one in 20 sessions (session 1943).
pub fn fence_shop_hint(content: &Content) -> String {
    content.buildings.values().find(|d| d.fence && d.factions.is_empty()).map_or("a market with a thieves' den fences them at full worth".into(), |d| format!("a {} here would pay full worth and hide whose they were, a fifth to the people who raise it: a builder of {}, {}", d.name, d.min_skill, content.bag_text(&d.cost)))
}
pub const PILFER_ITEMS: u32 = 4;
pub const PILFER_COINS: u32 = 10;

/// What one theft can carry off: 4 items or 10 coins, 10% more for each level of
/// stealing (learnt by stealing), times one's picks against a stockpile. Stealth
/// decides whether one is caught; stealing, how much one gets away with.
pub fn haul(c: &Character, content: &Content, n: u32) -> (u32, u32) {
    let lvl = hand(c, content);
    ((PILFER_ITEMS + PILFER_ITEMS * lvl / 10) * n, (PILFER_COINS + PILFER_COINS * lvl / 10) * n)
}

/// What of `reach` one theft carries off: coins up to `purse`, goods up to `most`, the dearest first.
/// Over-reach failed the theft whole: Velora reached for 3,734 coins, Father Cain 1,068, Garrick 20
/// goods for 9, and 50 thefts came to nothing so in sessions 1595-1748.
pub(super) fn within_haul(content: &Content, reach: &Bag, most: u32, purse: u32) -> Bag {
    let mut out = Bag::new();
    let mut goods: Vec<(&String, &u32)> = reach.iter().filter(|(k, _)| *k != COINS).collect();
    goods.sort_by_key(|(k, _)| std::cmp::Reverse(content.items.get(*k).map_or(0, |d| d.value)));
    let mut room = most;
    for (k, n) in goods {
        let n = (*n).min(room);
        room -= n;
        out.insert(k.clone(), n);
    }
    out.insert(COINS.into(), reach.get(COINS).copied().unwrap_or(0).min(purse));
    out.retain(|_, v| *v > 0);
    out
}

/// From a heavy purse a deft hand lifts a share: a 3000th of it for each level of stealing.
/// Roadman George walked the valley with 140,715 coins in his pack while the Brotherhood's
/// thieves (stealing 52-59), told at night he carried a heavy purse, lifted 27 of it at a time (session 1286).
pub(super) const PURSE_SHARE: u64 = 3000;

/// The coins one theft may lift from a pack holding `coins`: a purse, or a share of a heavy one.
pub fn purse_cut(c: &Character, content: &Content, coins: u32) -> u32 {
    haul(c, content, 1).1.max((coins as u64 * hand(c, content) as u64 / PURSE_SHARE) as u32)
}

/// The coins one lift may take from the wyrm's hoard of `hoard`: ten purses, or a share of the heap
/// as of a heavy purse. Roadman's lift from 278,000 brought 40 coins for an 18h road (session 1544),
/// and the whole valley went broke on upkeep beside it, the Pact's chart idle in its store.
pub fn hoard_cut(c: &Character, content: &Content, hoard: u32) -> u32 {
    (haul(c, content, 1).1 * crate::wyrm::HEAP).max(purse_cut(c, content, hoard))
}

/// The deftest thief's gloves worn, and the levels of stealing they add.
pub fn gloves<'a>(c: &Character, content: &'a Content) -> Option<(&'a str, u32)> {
    c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get_key_value(k.as_str())).filter(|(_, d)| d.deft > 0).map(|(k, d)| (k.as_str(), d.deft)).max_by_key(|g| g.1)
}

/// Stealing with gloves on: Alban Morina thought up quiet-lined gloves that hush metal
/// against stone without making a lockpick clumsy (session 691).
pub(super) fn hand(c: &Character, content: &Content) -> u32 {
    skill_level(c, "stealing") + gloves(c, content).map_or(0, |g| g.1)
}

/// The best lockpicks (or the like) the thief carries, and how many handfuls
/// they open. Rufus and Adanneon carried slip-picks (x2) and false keys (x6)
/// and would rob with the slip-picks, first by name (session 367).
pub fn picks(c: &Character, content: &Content) -> Option<(String, u32)> {
    c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get(k).filter(|d| d.picks > 0).map(|d| (k.clone(), d.picks))).max_by_key(|p| p.1)
}

/// The strongest padlock a people keep in their stockpile.
/// The lock on people `fid`'s store, if any. The wyrm's padlocks are loot it carried off, not
/// hung on its hoard: with 3 on its pile the lift was offered to no thief, and the Brotherhood's
/// lifters at the lair went hungry for fish instead, Seraphine Vex starving (session 1604).
pub fn store_lock(world: &World, content: &Content, fid: &str) -> Option<String> {
    world.factions.get(fid).filter(|_| crate::wyrm::of_people(world, fid).is_none()).and_then(|f| lock(&f.stockpile, content))
}

pub fn lock(stockpile: &Bag, content: &Content) -> Option<String> {
    stockpile.iter().filter(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.locks)).max_by_key(|(k, _)| tumblers(content, k)).map(|(k, _)| k.clone())
}

pub(super) fn tumblers(content: &Content, k: &str) -> u32 {
    content.items.get(k).map_or(0, |d| d.tumblers)
}

/// A coffer someone carries their coins in.
pub fn coffer(c: &Character, content: &Content) -> Option<String> {
    c.inventory.iter().find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.coffer)).map(|(k, _)| k.clone())
}

/// The loudest bells strung on a store or a pack.
pub(super) fn alarm(bag: &Bag, content: &Content) -> Option<(String, f64)> {
    bag.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get(k).filter(|d| d.alarm > 0.0).map(|d| (k.clone(), d.alarm as f64))).max_by(|a, b| a.1.total_cmp(&b.1))
}

/// The people whose dusk bell keeps watch here now.
pub(super) fn vigil<'a>(world: &'a World, place: &str) -> Option<&'a str> {
    world.places.get(place).and_then(|p| p.vigil.as_ref()).filter(|v| v.1 > world.tick).map(|v| v.0.as_str())
}

/// Who a lullaby or sleeping smoke here would put to sleep, named in its option: from tick 110000
/// the Stair and Bloodbriar sang or fumed their own folk asleep some 50 times, and Rufus blew the
/// poppy smoke over four brothers taking it for escape smoke he could carry (session 1290).
pub(super) fn lulled<'a>(world: &'a World, cid: &str) -> Vec<&'a Character> {
    let kept = vigil(world, &world.characters[cid].place);
    present(world, cid).into_iter().filter(|o| !o.asleep && o.gaoled <= world.tick && kept != Some(o.faction.as_str())).collect()
}

/// Bells are sprung by every try; a watchdog only now and then falls to a thief
/// (the Wardens' store was bled unseen every session, 422-427).
pub(super) fn spend_alarm(bag: &mut Bag, k: &str, content: &Content) {
    let wear = content.items[k].wear;
    if wear == 0.0 || rand::random::<f32>() < wear {
        bag_take(bag, k, 1);
    }
}

/// What of the reached-for goods a store or pack still holds once its bells and traps are spent:
/// a pack of nightshade and a spring trap gave the thief both while its owner lost neither.
pub(super) fn still_held(items: &Bag, bag: &Bag) -> Bag {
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
pub(super) fn cloak<'a>(c: &Character, content: &'a Content) -> Option<(&'a str, f32)> {
    tool(c, content, "stealth")
}

/// The best instrument carried, for performing.
pub(super) fn instrument<'a>(c: &Character, content: &'a Content) -> Option<(&'a str, f32)> {
    tool(c, content, "performing")
}

/// How long a show cheers the visitors it moves: 2h, and 1h more for each 5 of performing, up to 12.
pub(super) fn cheer_hours(c: &Character) -> u32 {
    (2 + skill_level(c, "performing") / 5).min(12)
}


/// The dice at hand that win most often, and how often: carried, or at home in one's own or the
/// people's store, as a craft draws on them. Thrown 0 times in 20 sessions to 1743 while no pack in
/// the valley held dice and the League's two lay in its store.
pub fn dice<'a>(world: &World, c: &Character, content: &'a Content) -> Option<(&'a str, f32)> {
    usable_bag(world, c).into_keys().filter_map(|k| content.items.get_key_value(&k)).filter(|(_, d)| d.dice > 0.0).map(|(k, d)| (k.as_str(), d.dice)).max_by(|a, b| a.1.total_cmp(&b.1))
}

/// How many here are playing to a crowd: eyes on a show are off the purses. A dancer in a
/// moonlit cloak counts as two (Second-hand Mikey's idea, session 979).
pub(super) fn shows(world: &World, content: &Content, cid: &str) -> usize {
    let dazzles = |o: &Character| o.inventory.iter().any(|(k, n)| *n > 0 && content.items.get(k).is_some_and(|d| d.dazzles));
    present(world, cid).iter().filter(|o| o.activity.as_ref().is_some_and(|a| matches!(a.action, Action::Perform { .. }))).map(|o| if dazzles(o) { 2 } else { 1 }).sum()
}

/// Stealth, learnt by stealing and slipping doses, divides the chance of
/// being caught: 1.5-fold at level 5, 2-fold at 10 (a players' proposal, session 171).
pub fn sly(c: &Character, content: &Content) -> f64 {
    1.0 + 0.1 * (skill_level(c, "stealth") as i32 + worn_mod(c, content, "stealth")).max(0) as f64
}

/// How much a cloak and one's stealth divide the chance of being caught; the
/// cloak frays with each use, the skill grows.
pub(super) fn hood(world: &mut World, content: &Content, cid: &str, log: &mut Log) -> f64 {
    let tick = world.tick;
    let c = world.characters.get_mut(cid).unwrap();
    // The dark of night hides a thief half again as well.
    let s = sly(c, content) * if crate::sim::is_night(tick) { 1.5 } else { 1.0 };
    let s = s / clank(c, content);
    practice(tick, c, "stealth", 2.0);
    wear(world, content, cid, Some("deft"), log);
    let Some((_, w)) = cloak(&world.characters[cid], content) else { return s };
    wear(world, content, cid, Some("stealth"), log);
    s * w as f64
}

/// A people's watch over its store or purses at `here`: its guards on watch there (at most `cap`
/// count) and a watchtower, and what watches.
pub(super) fn sentry(world: &World, content: &Content, fid: &str, here: &str, reeve: bool, cap: usize) -> Option<(f64, String)> {
    let home = world.factions[fid].home == here;
    let on_watch = |m: &&crate::state::Creature| m.faction.as_deref() == Some(fid) && m.place == here && m.busy_until <= world.tick && ((home && m.order == crate::state::Order::Guard) || m.order == crate::state::Order::Hold { place: here.to_string() });
    let guards = world.creatures.iter().filter(on_watch).count().min(cap);
    let tower = world.places[here].buildings.iter().any(|b| b.faction.as_deref() == Some(fid) && (b.kind == "watchtower" || b.kind == "lookout" || content.buildings.get(&b.kind).is_some_and(|d| d.watch)));
    let kind = world.creatures.iter().find(on_watch).map_or(if reeve { "reeve's watch" } else { "watchtower's watch" }.to_string(), |m| format!("guarding {}", m.kind.replace('_', " ")));
    (guards > 0 || tower).then(|| (0.15 * guards as f64 + if tower { 0.1 } else { 0.0 }, kind))
}

/// How well one moves unseen: stealth, less in clanking armor, more under a cloak.
pub(super) fn quiet(c: &Character, content: &Content) -> f64 {
    sly(c, content) / clank(c, content) * cloak(c, content).map_or(1.0, |(_, w)| w as f64)
}

/// In how many of 100 a company comes unseen to `fid`'s store at `home` by dark: its folk `awake`
/// there, every guard on watch, tower, vigil and bells keep watch; the clumsiest of the company gives it away,
/// each more of it is heard, and smoke from a fire there hides it twice over. The Brotherhood stole
/// in on Bloodbriar twice in three days at 298 against 923 and 383 against 1420 and was cut down,
/// though its thieves stand at stealth 53-71 and the Pact's mostly under 30 (the user, Nov 15 2026:
/// thieves should win by stealth, not strength).
pub fn slip_chance(world: &World, content: &Content, company: &[&Character], fid: &str, home: &str, awake: &[String]) -> u32 {
    let (eye, _) = home_watch(world, content, fid, home, awake);
    let quiet = company.iter().map(|c| quiet(c, content)).fold(f64::MAX, f64::min);
    let pot = smoke_pot(company, content).map_or(1.0, |(_, _, s)| 1.0 + 2.0 * s as f64);
    let smoke = pot * if world.fires.iter().any(|b| b.place == home) { 2.0 } else { 1.0 };
    let one = 0.1 * eye as f64 / (0.1 * eye as f64 + quiet * 1.5 * smoke);
    let risk = (one * (1.0 + 0.25 * (company.len() as f64 - 1.0))).clamp(0.02, 0.95);
    let p = ((1.0 - risk) * 100.0).round() as u32;
    // One of theirs in the company's pay is the night's watch that looks away (bribe, Nov 18 2026:
    // 0 bribes in all of w1 while it bought only eyes).
    if company.iter().any(|c| world.bought(&c.id, fid).is_some()) { (p + INSIDE).min(95).max(p) } else { p }
}

/// How much an inside hand adds to a thief's unseen chance (in 100) at their people's store.
pub const INSIDE: u32 = 30;

/// A theft from people `fid`'s store by `thief` with one of them in `thief`'s pay: a second trail
/// leads to the inside hand, for their own people to work out and seize, and the archive hears it.
pub(super) fn inside_clue(world: &mut World, content: &Content, thief: &str, fid: &str, k: &Clue, log: &mut Log) {
    let Some((id, name)) = world.bought(thief, fid).map(|o| (o.id.clone(), o.name.clone())) else { return };
    log.push(k.tick, "inside", None, &[&id, thief], format!("{name} looked away while {} robbed {}: {}.", world.true_name(thief), k.victim, bag_text_coins(content, &k.items)));
    world.clues.push(Clue { thief: id, let_in: thief.to_string(), solved_by: vec![], masked: vec![], claimed: false, ..k.clone() });
}

/// The best watch over `fid`'s home and who keeps it, as a skill level against a thief's stealth:
/// its folk there awake (10 + investigation), a guard on watch 25, a watch post, tower or reeve's
/// office of theirs 30, the dusk bell's vigil 30, a boarhound or bells at the store 50x their alarm;
/// each other watcher adds 5. All 34 steal-ins went unseen from tick 150674 to 152782, Ashford Folk
/// robbed 17 times past its watch post (counted nowhere) and folk at home (counted as nobody's eyes).
pub fn home_watch(world: &World, content: &Content, fid: &str, home: &str, awake: &[String]) -> (u32, String) {
    let mut eyes: Vec<(u32, String)> = awake.iter().map(|a| (10 + skill_level(&world.characters[a], "investigation"), world.char_name(a))).collect();
    let guard = |m: &&crate::state::Creature| m.faction.as_deref() == Some(fid) && m.place == home && m.busy_until <= world.tick && m.order == crate::state::Order::Guard;
    eyes.extend(world.creatures.iter().filter(guard).map(|m| (world.creature_kinds.get(&m.kind).map_or(25, |d| d.eye()), format!("a guarding {}", m.kind.replace('_', " ")))));
    if let Some(b) = world.places[home].buildings.iter().find(|b| b.faction.as_deref() == Some(fid) && content.buildings.get(&b.kind).is_some_and(|d| d.sight || d.watch)) {
        eyes.push((30, format!("the {}'s watch", content.buildings[&b.kind].name)));
    }
    if vigil(world, home) == Some(fid) {
        eyes.push(((100.0 * crate::content::VIGIL) as u32, "the vigil".into()));
    }
    if let Some((k, a)) = alarm(&world.factions[fid].stockpile, content) {
        eyes.push(((50.0 * a) as u32, format!("the {}", content.item_name(&k))));
    }
    eyes.sort_by_key(|e| std::cmp::Reverse(e.0));
    let more = 5 * eyes.len().saturating_sub(1) as u32;
    let (_, bolt) = bolted(world, fid);
    eyes.into_iter().next().map_or_else(|| (bolt, if bolt > 0 { "a wakeful hand behind the bolted doors".into() } else { String::new() }), |(e, who)| (e + more + bolt, who))
}

/// A robbed store watches harder: each unseen steal-in of the last BOLT_HOURS adds BOLT to its
/// watch, fading as it ages, at most BOLT_MAX. 68 steal-ins in sessions 2022-2066, 2 seen;
/// Ashford's store emptied 29 times running (Seraphine alone 14), its treasury at 4 coins, the
/// same door costing a thief nothing more the tenth time than the first. (thefts, eye added)
pub fn bolted(world: &World, fid: &str) -> (usize, u32) {
    let Some(f) = world.factions.get(fid) else { return (0, 0) };
    let fresh: Vec<u64> = f.bolted.iter().filter(|t| world.tick < **t + BOLT_HOURS).map(|t| world.tick - t).collect();
    (fresh.len(), (fresh.iter().map(|a| BOLT * (BOLT_HOURS - a) / BOLT_HOURS).sum::<u64>() as u32).min(BOLT_MAX))
}
pub(super) const BOLT: u64 = 12;
pub(super) const BOLT_HOURS: u64 = 72;
pub(super) const BOLT_MAX: u32 = 40;

/// The line a thief's steal-in option carries of a store bolted after thefts.
pub fn bolted_text(world: &World, fid: &str) -> String {
    match bolted(world, fid) {
        (0, _) | (_, 0) => String::new(),
        (n, e) => format!(" ({} bolted its doors after {n} theft{} in 3 days: watch +{e})", world.factions[fid].name, if n == 1 { "" } else { "s" }),
    }
}

/// The thickest smoke a company carries (who, item, smoke): broken as it creeps in, it hides the
/// company 1+2x its smoke over (a smoke pot x1.5, a poppy-fume pot x1.9). All 7 of stealth's own
/// recipes went unmade 14 days while the Brotherhood and the Pact stole in on each other by dark
/// and the Pact's company stood under stealth 30 (w1, session 1600).
pub(super) fn smoke_pot<'a>(company: &[&Character], content: &'a Content) -> Option<(String, &'a str, f32)> {
    company.iter().flat_map(|c| c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get_key_value(k).filter(|(_, d)| d.smoke > 0.0).map(|(k, d)| (c.id.clone(), k.as_str(), d.smoke)))).max_by(|a, b| a.2.total_cmp(&b.2))
}

/// A lord of the wild that keeps what it takes in its lair, so a thief may reach into it.
pub(super) fn keeper(content: &Content, kind: &str) -> bool {
    content.wild.get(kind).is_some_and(|d| d.keeps)
}
/// How likely a lord wakes to a thief in its keep, before stealth, night, cloak and lookouts.
pub(super) const KEEP_WATCH: f64 = 0.6;
/// How hard a woken lord falls on the thief (never below WILD_FLOOR).
pub(super) const KEEP_BITE: f32 = 40.0;
/// Purses of coins a thief lifts from a keep at once: the Red Hand warlord carried 909 of
/// Ashford's coins off in 100s while no band went after him, and a pickpocket's purse (about
/// 17) was no reason to try (w1, session 1193).
pub(super) const KEEP_SACK: u32 = 10;

/// A thief lifts from a lord's keep what its dead dragged there, unseen or not at all: the
/// Drowned Reeve held the Black Library's phylactery, a songbook and the Shepherd-King's Crook
/// while every band talked and none set out, and the Brotherhood's thieves (stealth 44-57) had
/// no lock worth picking (w1, sessions 1116-1121). Seen, the lord falls on them.
pub(super) fn lift_keep(world: &mut World, content: &Content, cid: &str, kind: &str, items: &Bag, log: &mut Log) -> Result<(), String> {
    let tick = world.tick;
    let (me, here, mine) = { let c = &world.characters[cid]; (c.name.clone(), c.place.clone(), c.faction.clone()) };
    let name = content.wild[kind].name.clone();
    let mi = world.creatures.iter().position(|m| m.faction.is_none() && m.kind == kind && m.place == here).ok_or_else(|| format!("no {name} keeps its hoard here"))?;
    let held: Bag = world.creatures[mi].carrying.iter().filter(|(k, n)| **n > 0 && content.items.contains_key(*k)).map(|(k, n)| (k.clone(), *n)).collect();
    // What was reached for, else the dearest there, up to what one theft carries.
    let wanted: Bag = items.iter().filter_map(|(k, v)| Some((k.clone(), (*v).min(*held.get(k)?)))).filter(|(_, v)| *v > 0).collect();
    let mut order: Vec<(String, u32)> = if wanted.is_empty() { held } else { wanted }.into_iter().collect();
    order.sort_by_key(|(k, _)| std::cmp::Reverse(content.items[k].value));
    let ((mut room, purse), mut take) = (haul(&world.characters[cid], content, 1), Bag::new());
    for (k, n) in order {
        let n = n.min(room);
        if n == 0 { break; }
        room -= n;
        take.insert(k, n);
    }
    // Coins come out by the sackful, KEEP_SACK purses at once.
    let coins = world.creatures[mi].carrying.get(COINS).copied().unwrap_or(0).min(purse * KEEP_SACK);
    if coins > 0 {
        take.insert(COINS.into(), coins);
    }
    if take.is_empty() {
        return Err(format!("the {name}'s keep holds nothing a thief can lift"));
    }
    practice(tick, world.characters.get_mut(cid).unwrap(), "stealing", 2.0);
    world.characters.get_mut(cid).unwrap().stole = tick;
    let lookouts = present(world, cid).iter().filter(|o| !o.asleep && o.faction == mine).count();
    let risk = (KEEP_WATCH / hood(world, content, cid, log) / (1.0 + 0.5 * lookouts as f64)).min(0.9);
    let at = world.place_name(&here);
    if rand::thread_rng().gen_bool(risk) {
        let dmg = (world.characters[cid].health - crate::creatures::WILD_FLOOR).clamp(0.0, KEEP_BITE);
        if dmg > 0.0 {
            hurt(world, content, cid, dmg, &name, log);
        }
        log.push(tick, "steal", Some(&here), &[cid], format!("{me} reaches into the {name}'s keep at {at}, but it wakes and falls on them; they get away empty-handed and torn (health -{dmg:.0})."));
        return Ok(());
    }
    for (k, n) in &take {
        bag_take(&mut world.creatures[mi].carrying, k, *n);
    }
    let thief = world.characters.get_mut(cid).unwrap();
    thief.coins += take.remove(COINS).unwrap_or(0);
    char_give(thief, &take);
    if coins > 0 {
        take.insert(COINS.into(), coins);
    }
    log.push_data(tick, "steal", Some(&here), &[cid], format!("{me} slips into the {name}'s keep at {at} and lifts {} unseen, and it keeps on sleeping.", content.bag_text(&take)), json!({"taken": true}));
    Ok(())
}

/// Unseen, the thief keeps the goods and the victim only learns they are
/// gone; seen, everyone here learns who tried.
pub(super) fn pilfer(world: &mut World, content: &Content, cid: &str, from: &str, items: &Bag, log: &mut Log) -> Result<(), String> {
    // A thief who named nothing reaches in blind and takes what is worth most: Alban, Archeon, Will
    // and five more were told "no items named" with {"from": ..., "items": {}} (sessions 1780-1856).
    let blind = items.is_empty();
    if !blind {
        bag_parse_check(content, items)?;
    }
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
    if items.is_empty() && (blind || reach.values().any(|v| *v > 0)) {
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
        if items.is_empty() && blind && held(COINS) > 0 {
            items.insert(COINS.to_string(), held(COINS));
        }
        if items.is_empty() {
            return Err(format!("you reach for {} but find nothing worth taking there", if blind { "what lies there".into() } else { bag_text_coins(content, reach) }));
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
    // The Old Wyrm's hoard lies heaped in its lair: a thief who finds the way fills both hands.
    let lair = victim_faction.as_deref().and_then(|f| crate::wyrm::of_people(world, f));
    let purse = match lair.as_ref().zip(victim_faction.as_ref()) {
        Some((_, f)) => (purse * crate::wyrm::HEAP).max(hoard_cut(&world.characters[cid], content, world.factions[f].treasury)),
        None => purse,
    };
    let purse = match world.characters.get(from).filter(|_| victim_faction.is_none()) {
        Some(v) => purse.max(purse_cut(&world.characters[cid], content, v.coins)),
        None => purse,
    };
    if count + coins == 0 {
        return Err(format!("you can slip away with up to {most} items or {purse} coins"));
    }
    let items = &within_haul(content, items, most, purse);
    let coins = items.get(COINS).copied().unwrap_or(0);
    let goods: Bag = items.iter().filter(|(k, _)| *k != COINS).map(|(k, v)| (k.clone(), *v)).collect();
    let (victim_name, victim_awake) = match &victim_faction {
        Some(fid) => {
            let f = &world.factions[fid];
            let the = if f.name.starts_with("The ") { "" } else { "the " };
            if world.hideout(fid, &here) {
                return Err(format!("{the}{} keep their take hidden in their hideout; you cannot find it", f.name));
            }
            if picks.is_none() && store_lock(world, content, fid).is_some() {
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
        Some(fid) => store_lock(world, content, fid),
        None => coffer.clone(),
    };
    if let Some(l) = &locked {
        let odds = pick_odds(&world.characters[cid], content, tumblers(content, l));
        if rand::random::<f64>() >= odds {
            // Picks were spent only when caught, so 58 slip-picks and 54 jigs lay in the Brotherhood's store
            // and no thief made one in 14 days (session 1426): a lock that holds snaps one.
            let t = world.characters.get_mut(cid).unwrap();
            t.stole = tick;
            let snap = picks.as_ref().map_or(String::new(), |(k, _)| {
                bag_take(&mut t.inventory, k, 1);
                format!("; a {} snaps in it", content.item_name(k))
            });
            log.push(tick, "steal", None, &[cid], format!("{me} works at the {} on {victim_name}, but it holds (your odds {:.0}%){snap}.", content.item_name(l), 100.0 * odds));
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
    // One of the robbed people in the thief's pay looks away too, and keeps the others' eyes elsewhere.
    let inside = victim_faction.as_deref().and_then(|f| world.bought(cid, f)).map(|o| o.id.clone());
    let watchers: Vec<String> = present(world, cid).iter().filter(|o| !o.asleep && o.id != from && !sworn(content, me_c, &o.faction) && inside.as_ref() != Some(&o.id)).map(|o| o.id.clone()).collect();
    // Nobody awake, nobody to catch the thief: picking a catcher from no
    // watchers crashed session 37.
    let ring = bells.as_ref().map_or(0.0, |b| b.1);
    // A people's store is watched by its guards and towers too: the Brotherhood was caught 3 times
    // in about 136 tries, and Seraphine took 288 coins from Vel's store under 24 bone knights
    // (sessions 470-480). A minion guarding it counts as one awake (at most three), a watchtower
    // or lookout standing over it adds 0.1.
    // A reeve's office keeps watch over every purse and stall in its place, not only its store.
    let reeve = watch_of(world, content, &here);
    let keeper = victim_faction.clone().filter(|fid| world.factions[fid].home == here).or(reeve.clone());
    let sentry = keeper.as_deref().and_then(|fid| sentry(world, content, fid, &here, reeve.as_deref() == Some(fid), 3));
    let owner = victim_faction.as_deref().or_else(|| world.characters.get(from).map(|v| v.faction.as_str()));
    let sentry = match (sentry, owner.is_some() && vigil(world, &here) == owner) {
        (Some((w, k)), true) => Some((w + crate::content::VIGIL, k)),
        (None, true) => Some((crate::content::VIGIL, "kept vigil".to_string())),
        (s, false) => s,
    };
    let watch = sentry.as_ref().map_or(0.0, |x| x.0);
    let risk = if watchers.is_empty() && !victim_awake && ring == 0.0 && watch == 0.0 { 0.0 } else { (0.1 + 0.15 * watchers.len() as f64 + if victim_awake { 0.35 } else { 0.0 } + ring + watch).min(0.9) };
    // A brother awake nearby keeps watch and draws eyes away: a job done together is safer.
    let lookouts = present(world, cid).iter().filter(|o| !o.asleep && o.id != from && sworn(content, me_c, &o.faction)).count();
    // A show halves the risk: a thief and a player can work a crowd together.
    let sly = hood(world, content, cid, log);
    let smoke = if world.fires.iter().any(|b| b.place == here) { 2.0 } else { 1.0 };
    let risk = risk / sly / smoke / (1.0 + 0.5 * lookouts as f64) / (1 + shows(world, content, cid)) as f64;
    let risk = if inside.is_some() { (risk - INSIDE as f64 / 100.0).max(risk.min(0.05)) } else { risk };
    world.characters.get_mut(cid).unwrap().stole = tick;
    let mut rng = rand::thread_rng();
    if rng.gen_bool(risk) {
        // Bells on a pack wake its owner; on a store with nobody near, the thief only flees.
        let woken = victim_awake || (bells.is_some() && victim_faction.is_none());
        if let (Some(fid), Some((k, _)), true, None) = (&victim_faction, &bells, watchers.is_empty() && !woken, &sentry) {
            log.push_data(tick, "theft", None, &[cid], format!("The {} on {victim_name} gives the alarm; whoever reached in slips off empty-handed and unseen.", content.item_name(k)), json!({"news_for": fid, "taken": false}));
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
        let kin = victim_faction.clone().or_else(|| world.characters.get(from).map(|v| v.faction.clone())).unwrap_or_default();
        let own = shut_out(world, cid, &kin);
        match &victim_faction {
            Some(fid) => world.factions.get_mut(fid).unwrap().treasury += pay,
            None => world.characters.get_mut(from).unwrap().coins += pay,
        }
        let pays = if pay > 0 { format!("; they pay {pay} coins for it") } else { String::new() };
        let barred = if own { "; they robbed their own, and their people shut the store to them for 14 days" } else { "" };
        let off = unmask(world, cid);
        let clanking = burden(&world.characters[cid], content).1.map_or(String::new(), |k| format!(" in clanking {}", content.item_name(k)));
        let held = held_or_slipped(world, content, cid, worth, log);
        if let Some(f) = victim_faction.clone().or_else(|| world.characters.get(from).map(|v| v.faction.clone())) {
            world.burn(cid, &f);
        }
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
        // The thief is shamed before those they reached for; the robbed who are here are furious with them.
        let before = victim_faction.clone().unwrap_or_else(|| from.to_string());
        crate::mood::feel(world, content, cid, "shame", 60.0, &before, format!("caught stealing from {victim_name}"), log);
        let near: Vec<&String> = wronged.iter().filter(|id| world.characters.get(*id).is_some_and(|o| o.place == here || **id == from)).collect();
        for id in near {
            crate::mood::feel(world, content, id, "anger", 55.0, cid, format!("{me} caught stealing from {victim_name}"), log);
        }
        return Ok(());
    }
    if lair.as_deref().is_some_and(|w| crate::wyrm::stirs(world, content, cid, w, sly, log)) {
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
            let hung = store_lock(world, content, fid);
            let f = world.factions.get_mut(fid).unwrap();
            f.treasury -= coins;
            // What the bells and traps left of the reach: two bells reached for, one rung, left the
            // other both in the thief's pack and in the store (review of Oct 23).
            for (k, v) in items.iter().filter(|(k, _)| *k != COINS) {
                bag_take(&mut f.stockpile, k, *v);
            }
            let forced = match hung {
                Some(l) => {
                    bag_take(&mut f.stockpile, &l, 1);
                    format!(", its {} forced", content.item_name(&l))
                }
                // Nobody here kept a padlock (session 559): say what a smith could hang on the store.
                None => content.items.values().filter(|d| d.locks).max_by_key(|d| d.tumblers).map_or(String::new(), |d| format!("; a {} would have held all but the best thieves", d.name)),
            };
            // The robbed are told what would have kept watch, as a pack's owner is told of coffers.
            let dog = match &bells {
                None => content.items.values().filter(|d| d.alarm > 0.0 && d.bane).min_by_key(|d| d.value).map_or(String::new(), |d| format!("; a {} chained at the store would have bayed", d.name)),
                Some(_) => String::new(),
            };
            log.push_data(tick, "theft", None, &[], format!("{} has gone missing from {victim_name}{forced}{sign}{dog}.", bag_text_coins(content, items)), json!({"news_for": fid, "taken": true}));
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
            log.push_data(tick, "theft", None, &[from], format!("{victim_name} finds {} missing from their pack{forced}{sign}.", bag_text_coins(content, items)), json!({"taken": true}));
            if coins >= ROBBED {
                afflict(world, content, from, "robbed", log);
            }
            let marked = if token.is_none() && card.is_some() { world.characters[cid].faction.clone() } else { String::new() };
            crate::mood::feel(world, content, from, "anger", 50.0, &marked, format!("robbed of {} from their pack", bag_text_coins(content, items)), log);
        }
    }
    if let Some(p) = card {
        let text = format!("Word goes round {}: {p} has robbed {victim_name} of {}.", world.place_name(&here), bag_text_coins(content, items));
        world.news.retain(|n| tick < n.tick + 24);
        world.news.push(News { tick, place: Some(here.clone()), text });
    }
    // The Brotherhood kept all seven chart pieces 48 days at the Stair, six claimants haggling every
    // night over each one's share of the hoard (sessions 1274-1277): a lift in the lair is shared
    // as a raid's take is, a fifth to the lifter's people, the rest alike to the lifter and each of
    // their folk or company awake beside them.
    let items = &match lair.as_ref().filter(|_| coins > 0) {
        Some(_) => {
            let me_c = &world.characters[cid];
            let kin: Vec<String> = present(world, cid).iter().filter(|o| !o.asleep && (o.faction == me_c.faction || o.follows == cid || me_c.follows == o.id)).map(|o| o.id.clone()).collect();
            let fifth = coins / 5;
            let each = (coins - fifth) / (kin.len() as u32 + 1);
            let fid = me_c.faction.clone();
            if let Some(f) = world.factions.get_mut(&fid) {
                f.treasury += fifth;
            }
            for k in &kin {
                world.characters.get_mut(k).unwrap().coins += each;
            }
            let names: Vec<String> = kin.iter().map(|k| world.char_name(k)).collect();
            let with = if names.is_empty() { String::new() } else { format!(", {each} each to {} and the rest to {me}", names.join(", ")) };
            log.push(tick, "notice", Some(&here), &[cid], format!("The hoard's lift is shared: {fifth} coins to {}{with}.", world.people_name(&fid)));
            let mut kept = items.clone();
            kept.insert(COINS.to_string(), coins - fifth - each * kin.len() as u32);
            kept
        }
        None => items.clone(),
    };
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
    // Archeon's honest purse (session 994): an account book in the pack or store names who took
    // coins unseen to the robbed, who may seize them for it, unless the thief spots it and takes it too.
    let mut named = vec![];
    let book = match &victim_faction {
        Some(fid) => &world.factions[fid].stockpile,
        None => &world.characters[from].inventory,
    }
    .iter()
    .find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.ledgers))
    .map(|(k, _)| k.clone());
    if let Some(k) = book.filter(|_| items.get(COINS).is_some_and(|n| *n > 0) && world.characters[cid].caught != tick) {
        if rng.gen_bool(wary) {
            match &victim_faction {
                Some(fid) => bag_take(&mut world.factions.get_mut(fid).unwrap().stockpile, &k, 1),
                None => bag_take(&mut world.characters.get_mut(from).unwrap().inventory, &k, 1),
            };
            char_give(world.characters.get_mut(cid).unwrap(), &Bag::from([(k.clone(), 1)]));
            log.push(tick, "steal", None, &[cid], format!("{me} spots the {} that would have named them and takes it too.", content.item_name(&k)));
        } else {
            named = match &victim_faction {
                Some(fid) => world.characters.values().filter(|o| &o.faction == fid && o.alive).map(|o| o.id.clone()).collect(),
                None => vec![from.to_string()],
            };
            let found = format!("{} took {} from {victim_name} (the {} shows it)", world.true_name(cid), bag_text_coins(content, items), content.item_name(&k));
            for id in &named {
                let o = world.characters.get_mut(id).unwrap();
                o.mind.knowledge.push(format!("{found}."));
                o.mind.relations.entry(cid.to_string()).or_default().shift(-2);
            }
            let told: Vec<&str> = named.iter().map(String::as_str).collect();
            log.push_data(tick, "theft", None, &told, format!("The {} does not add up: {found}.", content.item_name(&k)), json!({"news_for": victim_faction.clone().unwrap_or_default()}));
        }
    }
    // Unseen is not untraceable: whoever investigates here within a week may work it out.
    world.clues.retain(|k| tick < k.until());
    if !world.places[&here].lawless {
        let people = victim_faction.clone().or_else(|| world.characters.get(from).map(|v| v.faction.clone())).unwrap_or_default();
        let hot = stolen_back(world, victim_faction.as_deref(), from, items);
        let k = Clue { tick, place: here, thief: cid.to_string(), victim: victim_name, items: items.clone(), poison: false, solved_by: named, people, hot, ..Default::default() };
        if let Some(fid) = &victim_faction {
            inside_clue(world, content, cid, fid, &k, log);
        }
        clue(world, k);
    }
    Ok(())
}

/// The chance lockpicks open one lock: stealing and better picks raise it, a lock's tumblers lower it.
pub(super) fn pick_odds(c: &Character, content: &Content, tumblers: u32) -> f64 {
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

/// Whether `fid` may hand a captive to `keeper`'s gaol: their own, a friend's or an ally's.
pub fn welcomes(world: &World, fid: &str, keeper: &str) -> bool {
    keeper == fid || world.stance(fid, keeper) == "friend" || world.factions.get(fid).is_some_and(|f| f.allies.iter().any(|a| a == keeper))
}

/// The nearest gaol `c` may hand a captive over at: (place, hours, gaol's name).
pub fn nearest_gaol(world: &World, content: &Content, c: &Character) -> Option<(String, u64, String)> {
    let mut d = world.distances(&c.place, &c.id);
    d.insert(c.place.clone(), 0);
    d.into_iter().filter_map(|(p, h)| gaol_at(world, content, &p).filter(|(b, _)| b.faction.as_deref().is_some_and(|k| welcomes(world, &c.faction, k))).map(|(_, g)| (p.clone(), h, g.name.clone()))).min_by_key(|x| x.1)
}

/// The people whose reeve's office keeps the peace here, if one stands.
pub fn watch_of(world: &World, content: &Content, place: &str) -> Option<String> {
    world.places.get(place)?.buildings.iter().find(|b| content.buildings.get(&b.kind).is_some_and(|d| d.watch)).and_then(|b| b.faction.clone())
}

/// The chance one caught slips away before they can be held.
pub(super) fn slips_away(c: &Character) -> f64 {
    (0.1 + 0.02 * skill_level(c, "stealth") as f64).min(0.5)
}

/// Where a gaol stands, one caught stealing there is held unless they slip away: the words
/// that end the catch's line. Stealing cost only coins and a name for a week, and the
/// Brotherhood got away with 123 of 127 tries in ten sessions (w1, sessions 463-472).
pub(super) fn held_or_slipped(world: &mut World, content: &Content, cid: &str, worth: u32, log: &mut Log) -> String {
    let place = world.characters[cid].place.clone();
    if gaol_at(world, content, &place).is_none() {
        return String::new();
    }
    if rand::thread_rng().gen_bool(slips_away(&world.characters[cid])) {
        return ", but slips away before they can be held".into();
    }
    hold(world, content, cid, worth, log)
}

/// Each hour the held work for their keepers takes this many off their time.
pub const LABOUR: u64 = 2;

/// The people whose gaol holds `c` now, if they are held: they may work only for it, at its gaol.
/// One in 33 sat out each session as a blank on bread and water (sessions 1849-1886).
pub fn keepers(world: &World, content: &Content, c: &Character) -> Option<String> {
    (c.gaoled > world.tick).then(|| gaol_at(world, content, &c.place).and_then(|(b, _)| b.faction.clone())).flatten()
}

/// What one held may do: work at the gaol's place for its people, talk, wait or sleep.
pub fn labour_verb(verb: &str) -> bool {
    matches!(verb, "gather" | "craft" | "work" | "rest" | "sleep" | "talk")
}

/// One held by another people works in their name, as a commission's maker does (`as_guest`):
/// their stations, store and sites, not one's own chest.
pub(super) fn as_keeper<T>(world: &mut World, content: &Content, cid: &str, f: impl FnOnce(&mut World) -> T) -> T {
    let Some(k) = keepers(world, content, &world.characters[cid]).filter(|k| *k != world.characters[cid].faction) else { return f(world) };
    let x = world.characters.get_mut(cid).unwrap();
    let (own, chest) = (std::mem::replace(&mut x.faction, k), std::mem::take(&mut x.chest));
    let out = f(world);
    let x = world.characters.get_mut(cid).unwrap();
    (x.faction, x.chest) = (own, chest);
    out
}

/// A held one's work done: what they made goes to their keepers' store, each hour takes LABOUR off
/// their time and the bail falls in step; told as one "labour" event.
pub(super) fn labour(world: &mut World, content: &Content, cid: &str, act: &Activity, log: &mut Log) {
    let tick = world.tick;
    let c = &world.characters[cid];
    let Some(k) = (c.gaoled > act.started).then(|| gaol_at(world, content, &c.place).and_then(|(b, _)| b.faction.clone())).flatten() else { return complete_work(world, content, cid, act.clone(), log) };
    let foreign = k != c.faction;
    let (inv, store) = (c.inventory.clone(), world.factions.get(&k).map(|f| f.stockpile.clone()).unwrap_or_default());
    if foreign {
        let x = world.characters.get_mut(cid).unwrap();
        let (own, chest) = (std::mem::replace(&mut x.faction, k.clone()), std::mem::take(&mut x.chest));
        complete_work(world, content, cid, act.clone(), log);
        let x = world.characters.get_mut(cid).unwrap();
        (x.faction, x.chest) = (own, chest);
        // So are the hands they hired: Jack, gaoled at Spice Isle, swore five lances the Brotherhood
        // could not order, nor he (session 2600).
        for m in world.creatures.iter_mut().filter(|m| m.owner.as_deref() == Some(cid) && m.faction.as_deref() == Some(k.as_str())) {
            m.owner = None;
        }
        let x = world.characters.get_mut(cid).unwrap();
        // What came into the pack is the keepers'.
        let gained: Bag = x.inventory.iter().filter(|(k, _)| *k != COINS).map(|(k, n)| (k.clone(), n.saturating_sub(inv.get(k).copied().unwrap_or(0)))).filter(|(_, n)| *n > 0).collect();
        char_take(x, &gained);
        if let Some(f) = world.factions.get_mut(&k) {
            for (i, n) in &gained {
                bag_add(&mut f.stockpile, i, *n);
            }
        }
    } else {
        complete_work(world, content, cid, act.clone(), log);
    }
    let c = &world.characters[cid];
    let after = world.factions.get(&k).map(|f| &f.stockpile);
    let mut goods: Bag = after.into_iter().flatten().map(|(i, n)| (i.clone(), n.saturating_sub(store.get(i).copied().unwrap_or(0)))).filter(|(_, n)| *n > 0).collect();
    if !foreign {
        for (i, n) in c.inventory.iter().filter(|(i, _)| *i != COINS) {
            let m = n.saturating_sub(inv.get(i).copied().unwrap_or(0));
            if m > 0 {
                bag_add(&mut goods, i, m);
            }
        }
    }
    let hours = act.ends.min(tick).saturating_sub(act.started).max(1);
    // A drill or a dry source makes nothing for them, and takes nothing off.
    if c.gaoled <= tick || goods.is_empty() && !matches!(act.action, Action::Work { .. }) {
        return;
    }
    let (left, off) = (c.gaoled - tick, LABOUR * hours);
    let bail = (c.bail as u64 * left.saturating_sub(off) / left) as u32;
    let gaol = gaol_at(world, content, &c.place).map_or("gaol".to_string(), |(_, d)| d.name.clone());
    let (name, place, people) = (c.name.clone(), c.place.clone(), world.people_name(&k));
    let what = match &act.action {
        Action::Gather { item, .. } => format!("gathers {}", content.item_name(item)),
        Action::Craft { recipe, .. } => format!("works at {recipe}"),
        _ => "builds".to_string(),
    };
    let made = if goods.is_empty() { String::new() } else { format!(": {} to their store", content.bag_text(&goods)) };
    let end = if off >= left {
        unhold(world, cid);
        "; their time is worked off and they walk free".to_string()
    } else {
        let x = world.characters.get_mut(cid).unwrap();
        (x.gaoled, x.bail) = (x.gaoled - off, bail);
        format!(" (-{off}h, free {}, bail {bail})", clock(x.gaoled))
    };
    log.push_data(tick, "labour", Some(&place), &[cid], format!("{name}, held in the {gaol} of {people}, {what} for them{made}{end}."), json!({"for": k, "hours": off, "goods": goods, "foreign": foreign}));
}

/// Put one here in the gaol: they work for its people at its place (`labour`) or wait (fed) until
/// their time is up or someone frees them. Their own people hear of it, so friends may come with
/// bail or picks. The time and the bail grow with the worth of what they reached for.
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
    (c.gaoled, c.bail, c.steady, c.activity) = (until, bail, None, None);
    let (who, fid) = (c.name.clone(), c.faction.clone());
    log.push_data(tick, "gaol", None, &[], format!("Word comes that {who} is held in the {name} at {} until {} (bail {bail} coins).", world.place_name(&place), clock(until)), json!({"news_for": fid, "hours": hours}));
    format!(", and is put in the {name}{keepers} until {} (bail {bail} coins)", clock(until))
}

pub(super) fn unhold(world: &mut World, who: &str) {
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
pub(super) fn spot_odds(c: &Character) -> f64 {
    (0.1 + 0.05 * skill_level(c, "stealth") as f64).min(0.8)
}

/// A trap set in a store, a stash or a pack: it is used up either way, and springs (with its
/// harm) unless the thief spots it, who then takes it.
pub(super) fn spring(bag: &mut Bag, content: &Content, spot: f64) -> Option<(String, Option<f32>)> {
    let (k, harm) = bag.iter().filter(|(_, n)| **n > 0).find_map(|(k, _)| content.items.get(k).filter(|d| d.trap > 0.0).map(|d| (k.clone(), d.trap)))?;
    bag_take(bag, &k, 1);
    Some((k, (rand::random::<f64>() >= spot).then_some(harm)))
}

/// A thief caught in a trap: hurt (never to death), nothing taken; the robbed learn a thief tried, not who.
pub(super) fn snared(world: &mut World, content: &Content, cid: &str, trap: &str, harm: f32, victim: &str, told: &[String], log: &mut Log) {
    let tick = world.tick;
    let name = content.item_name(trap);
    let dmg = harm.min(world.characters[cid].health - 5.0).max(0.0);
    log.push(tick, "steal", None, &[cid], format!("{} reaches into {victim} and a {name} snaps shut on them; they flee hurt and empty-handed.", world.char_name(cid)));
    let told: Vec<&str> = told.iter().map(|s| s.as_str()).collect();
    log.push_data(tick, "theft", None, &told, format!("The {name} in {victim} has sprung on someone's hand; blood, but nothing taken."), json!({"taken": false}));
    hurt(world, content, cid, dmg, name.as_str(), log);
    let c = &world.characters[cid];
    if content.items[trap].curses && c.alive && world.has_needs(c) && c.fever.is_none() && fall_ill(world, content, cid, log) {
        log.push(tick, "fever", None, &[cid], format!("The curse of the {name} clings to {}: a fever takes them.", world.char_name(cid)));
    }
}

/// Whether one may bury goods where `place` is: open land, no people's home.
fn buriable(world: &World, place: &str) -> bool {
    !world.places[place].hidden && !world.factions.values().any(|f| f.home == place)
}

/// Thieves hide their takings out in the land, with a map that may be sold, stolen or false (the
/// Brotherhood's players, P163474): no raid or thief reaches them, only the map's bearer and who
/// buried them. A map over a stone or a trap is a false one, and nothing on it says so.
pub(super) fn bury(world: &mut World, content: &Content, cid: &str, items: &Bag, name: &str, log: &mut Log) -> Result<(), String> {
    let place = world.characters[cid].place.clone();
    if !buriable(world, &place) {
        return Err("too many feet pass here: bury it out in the open land, away from any people's home".into());
    }
    let mut goods = norm_bag(content, items);
    goods.retain(|_, n| *n > 0);
    let Some((kind, _)) = content.items.iter().find(|(_, d)| d.marks).filter(|_| !goods.is_empty()) else {
        return Err("name what to bury: items {\"<item>\": n, \"coins\": n}".into());
    };
    hand_out(world, content, cid, &goods)?;
    let words: String = name.chars().filter(|ch| ch.is_alphanumeric() || " '-".contains(*ch)).take(40).collect();
    let words = if words.trim().is_empty() { "a buried hoard" } else { words.trim() };
    // No maker named: a false map would give its drawer away.
    let map = add_work(world, crate::content::Work { item: kind.clone(), rarity: 1, name: format!("{} \"{words}\"", content.item_name(kind)), ..Default::default() });
    char_give(world.characters.get_mut(cid).unwrap(), &Bag::from([(map.clone(), 1)]));
    log.push(world.tick, "hoard", Some(&place), &[cid], format!("{} buries something at {} and draws a map of the spot.", world.char_name(cid), world.place_name(&place)));
    world.hoards.push(Hoard { map, place, by: cid.to_string(), goods });
    Ok(())
}

/// The hoard one may dig up where they stand: by the map they carry, or their own.
fn hoard_here(world: &World, c: &Character) -> Option<usize> {
    world.hoards.iter().position(|h| h.place == c.place && (c.inventory.get(&h.map).is_some_and(|n| *n > 0) || h.by == c.id && !h.goods.is_empty()))
}

pub(super) fn dig(world: &mut World, content: &Content, cid: &str, log: &mut Log) -> Result<(), String> {
    let (tick, c) = (world.tick, world.characters[cid].clone());
    let Some(i) = hoard_here(world, &c) else { return Err("you carry no map of anything buried here, and buried nothing here yourself".into()) };
    let (mine, at, me) = (world.hoards[i].by == cid, world.place_name(&c.place), world.char_name(cid));
    let mut got = std::mem::take(&mut world.hoards[i].goods);
    if !mine && let Some((k, harm)) = spring(&mut got, content, spot_odds(&c)) {
        if let Some(harm) = harm {
            world.hoards[i].goods = got;
            snared(world, content, cid, &k, harm, &format!("a hoard buried at {at}"), &[], log);
            return Ok(());
        }
        bag_add(&mut got, &k, 1);
    }
    let took = content.cut(content.room(&c.inventory), &got);
    if took.is_empty() && !got.is_empty() {
        world.hoards[i].goods = got;
        return Err(content.full(&c.inventory));
    }
    let x = world.characters.get_mut(cid).unwrap();
    char_give(x, &took);
    for (k, n) in &took {
        bag_take(&mut got, k, *n);
    }
    got.retain(|_, n| *n > 0);
    // Dug out by who buried it, the spot stays on the map that another may still carry.
    if got.is_empty() && bag_take(&mut x.inventory, &world.hoards[i].map, 1) {
        world.hoards.remove(i);
    } else {
        world.hoards[i].goods = got;
    }
    let (kind, text) = match (took.is_empty(), mine) {
        (true, _) => ("hoard", format!("{me} digs at {at} where their map marks a hoard and finds nothing but earth: it is false, or another came first.")),
        (_, true) => ("hoard", format!("{me} digs up what they buried at {at}.")),
        _ => ("dug", format!("{me} follows a map to {at} and digs up a buried hoard: {}.", bag_text_coins(content, &took))),
    };
    log.push(tick, kind, Some(&c.place), &[cid], text);
    Ok(())
}

pub(super) fn hoard_choices(world: &World, content: &Content, c: &Character, out: &mut Vec<Choice>) {
    if hoard_here(world, c).is_some() {
        out.push(Choice { label: "dig here for the hoard your map marks or you buried (1h)".into(), template: json!({"verb":"dig"}), args: "" });
    }
    let plan = c.mind.plan.to_lowercase();
    let thief = content.creeds.get(&c.faction).is_some_and(|d| d.no_theft_within) && c.coins >= 100;
    if (thief || plan.contains("bury") || plan.contains("false map")) && buriable(world, &c.place) {
        out.push(Choice {
            label: "bury goods or coins here, where no raid or thief finds them (1h): you get a map, and only you or its bearer can dig them up; over a stone or a trap it is a false map, to sell or have stolen".into(),
            template: json!({"verb":"bury","items":{},"name":""}),
            args: "items {\"<item>\": n, \"coins\": n}, name (what the map promises)",
        });
    }
}

/// Where the maps one has mark a hoard; at night also one's own buried goods, and to thieves the way of it.
pub fn hoard_lines(world: &World, content: &Content, c: &Character, night: bool) -> String {
    let own = own_goods(world, c);
    let mut s = String::new();
    for h in &world.hoards {
        let has = own.get(&h.map).is_some_and(|n| *n > 0);
        let far = world.route(&c.place, &h.place, &c.id).map_or(String::new(), |(n, _)| if n == 0 { " (here)".into() } else { format!(" ({n}h from you)") });
        let at = world.place_name(&h.place);
        if h.by == c.id && (night || has) {
            if night {
                let map = if has { "you have its map" } else { "its map is out of your hands" };
                s += &format!("You buried {} at {at}{far}; {map}.\n", bag_text_coins(content, &h.goods));
            }
        } else if has {
            s += &format!("Your {} marks a hoard buried at {at}{far}: carry the map there and dig.\n", content.item_name(&h.map));
        }
    }
    if night && content.creeds.get(&c.faction).is_some_and(|d| d.no_theft_within) {
        s += "Out in the land, away from homes, you may bury takings (bury): no raid or thief finds them, and you get a map, the only other key to them. A map sells, and one over a trap or a stone is a false one.\n";
    }
    s
}

/// A poisoned gift opened: unspotted, it hurts (never to death), may fever, and is spent; the one
/// handed it knows who gave it. Spotted, they keep it shut.
pub(super) fn opened(world: &mut World, content: &Content, cid: &str, k: &str, harm: f32, from: &str, log: &mut Log) {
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
