//! A character's hands and body: gifts, skills, tools, gear, illness, flaws, sleep.

use super::*;

/// What one pays for in a trade is bought to keep, as at a stall: Ted cried bread at 1c long ago,
/// then got 14 bread in handshakes for 76 coins and a salve, and his pack sold them on at 1c: Nick
/// sold him 4 for 40 coins and bought them back for 4 the next hour, and 3 buyers' racing failed (session 1936).
pub fn bought(world: &mut World, cid: &str, items: &Bag) {
    if let Some(c) = world.characters.get_mut(cid) {
        c.wares.retain(|k, _| !items.contains_key(k));
    }
}

/// Goods priced in a pack, sold as from a stall to anyone where its owner stands awake.
/// Roadman George hauled 26 planks 14h for Alban's order #44418 (525 coins), and on arrival Corvin
/// bought them out of his pack at 6 each (session 912): what an open order of oneself or one's
/// people wants is not cried. Nor is what the armoury lent: Raivo bought the greataxe lent Ted
/// out of Ted's pack for 30 coins (chat note 302.1).
pub fn tray(world: &World, o: &Character) -> Stall {
    let owed = |k: &str| world.orders.iter().filter(|w| !w.ready && w.item == k && w.by != o.id && (w.maker == o.id || w.maker == o.faction)).map(|w| w.count).sum::<u32>() + o.lent.get(k).copied().unwrap_or(0);
    let goods: Bag = o.wares.keys().filter_map(|k| o.inventory.get(k).map(|n| n.saturating_sub(owed(k))).filter(|n| *n > 0).map(|n| (k.clone(), n))).collect();
    Stall { place: o.place.clone(), name: format!("{}'s pack", world.char_name(&o.id)), goods, prices: o.wares.clone(), till: 0 }
}

/// What a buyer asking a stall for `k` gets: `k`, else what passes for it there (the paste garnets
/// the Brotherhood asked for to sell as cut ones, proposal of session 518).
pub(super) fn stall_key(content: &Content, goods: &Bag, k: &str) -> String {
    if goods.contains_key(k) {
        return k.into();
    }
    // A pack crying only "Raivo Marko's masterwork valley-steel greataxe" sells it to one asking for a
    // valley-steel greataxe: Ilyra was told twice his pack had only that (session 2056).
    goods.keys().find(|g| content.sold_as(g) == k)
        .or_else(|| goods.keys().find(|g| g.split_once('@').is_some_and(|(b, _)| b == k)))
        .cloned().unwrap_or_else(|| k.into())
}

/// What `c` may buy here: the stalls, then the packs of those here who cry their wares (true), by owner.
pub fn stalls_here(world: &World, c: &Character) -> Vec<(String, Stall, bool)> {
    let stalls = world.stalls.iter().filter(|(o, st)| **o != c.id && st.place == c.place).map(|(o, st)| (o.clone(), st.clone(), false));
    let packs = present(world, &c.id).into_iter().filter(|o| !o.asleep && !o.wares.is_empty()).map(|o| (o.id.clone(), tray(world, o), true));
    stalls.chain(packs).filter(|(_, st, _)| !st.goods.is_empty()).collect()
}

/// Those an option reaches, or "anyone here" when it reaches all who stand here (HERE names them):
/// the same six to eight names ran in talk, teach and give at Bloodbriar (Oct 30 2026).
pub(super) fn whom(ids: &[&str], here: usize) -> String {
    if ids.len() >= 3 && ids.len() == here { "anyone here".into() } else { ids.join(", ") }
}

pub fn present<'a>(world: &'a World, cid: &str) -> Vec<&'a Character> {
    // The Old Wyrm is no one to rob, bind, teach or trade with: it is told of apart (wyrm::line)
    // and offered only to talk with.
    // It sees all beneath it, a hideout's folk too: it could not hear the Brotherhood out at their
    // Stair (lab wyrm, Nov 3 2026).
    let me = &world.characters[cid];
    if crate::wyrm::is(me) {
        return world.characters.values().filter(|c| c.id != cid && c.alive && c.place == me.place && !travelling(c)).collect();
    }
    beside(world, cid).into_iter().filter(|c| !crate::wyrm::is(c)).collect()
}

/// Everyone here, the Old Wyrm too.
pub(super) fn beside<'a>(world: &'a World, cid: &str) -> Vec<&'a Character> {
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

pub fn is_present(world: &World, cid: &str, other: &str) -> bool {
    beside(world, cid).iter().any(|c| c.id == other)
}

/// Carry out an agreed offer: `to` gets `give` (or a debt for it), `from`
/// gets `want`, if both still stand together and hold their side.
pub fn settle(world: &mut World, content: &Content, o: &Offer, log: &mut Log) -> Result<(), String> {
    // At home each side pays from home or chest as from the pack.
    if !o.loan {
        bring_out(world, &o.to, &o.want);
    }
    if o.loan || o.pay_later_hours == 0 {
        bring_out(world, &o.from, &o.give);
    }
    let (from, to) = (&world.characters[&o.from], &world.characters[&o.to]);
    let (from_name, to_name, here) = (from.name.clone(), to.name.clone(), from.place.clone());
    if (to.place != here && !o.bird) || !to.alive || !from.alive {
        return Err(format!("{to_name} is no longer beside {from_name}"));
    }
    if o.bribe {
        if !char_has(from, &o.give) {
            return Err(format!("{from_name} no longer carries {}", bag_text_coins(content, &o.give)));
        }
        char_take(world.characters.get_mut(&o.from).unwrap(), &o.give);
        char_give(world.characters.get_mut(&o.to).unwrap(), &o.give);
        let tick = world.tick;
        let t = world.characters.get_mut(&o.to).unwrap();
        let since = t.in_pay.as_ref().filter(|(by, u)| *by == o.from && tick < *u).map_or(tick, |(_, u)| *u);
        t.in_pay = Some((o.from.clone(), since + crate::state::PAID_HOURS));
        let people = world.factions.get(&t.faction).map_or(String::new(), |f| f.name.clone());
        log.push(tick, "bribe", None, &[&o.from, &o.to], format!("{to_name} takes {from_name}'s {}: for {} days more {to_name} is {from_name}'s inside hand among the {people}.", bag_text_coins(content, &o.give), (since + crate::state::PAID_HOURS - tick) / 24));
        return Ok(());
    }
    if o.loan {
        if !char_has(from, &o.give) {
            return Err(format!("{from_name} no longer carries {}", bag_text_coins(content, &o.give)));
        }
        char_take(world.characters.get_mut(&o.from).unwrap(), &o.give);
        crate::wyrm::received(world, &o.to, &o.give);
        char_give(world.characters.get_mut(&o.to).unwrap(), &o.give);
        let (tick, id) = (world.tick, world.new_id());
        world.contracts.push(Contract { id, debtor: o.to.clone(), creditor: o.from.clone(), owed: o.want.clone(), due: tick + o.pay_later_hours as u64, status: Deal::Open });
        let (give, want) = (bag_text_coins(content, &o.give), bag_text_coins(content, &o.want));
        log.push(tick, "trade", Some(&here), &[&o.from, &o.to], format!("{from_name} lends {to_name} {give}; {to_name} owes {from_name} {want} within {}h.", o.pay_later_hours));
        return Ok(());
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
        crate::wyrm::received(world, &o.to, &o.give);
        char_give(world.characters.get_mut(&o.to).unwrap(), &o.give);
    } else {
        let id = world.new_id();
        world.contracts.push(Contract { id, debtor: o.from.clone(), creditor: o.to.clone(), owed: o.give.clone(), due: tick + o.pay_later_hours as u64, status: Deal::Open });
    }
    char_take(world.characters.get_mut(&o.to).unwrap(), &o.want);
    crate::wyrm::received(world, &o.from, &o.want);
    char_give(world.characters.get_mut(&o.from).unwrap(), &o.want);
    bought(world, &o.from, &o.want);
    bought(world, &o.to, &o.give);
    eat_now(world, content, &o.from);
    eat_now(world, content, &o.to);
    // "accepts offer #2142: 4 bread for 2 wheat" left Edda handing Petra the bread again (lab, Day 98).
    let (give, want) = (bag_text_coins(content, &o.give), bag_text_coins(content, &o.want));
    let done = if o.pay_later_hours > 0 { format!("{from_name} gets {want} now and owes {to_name} {give} within {}h", o.pay_later_hours) } else { format!("{to_name} got {give}, {from_name} got {want}") };
    let (place, how) = if o.bird { (None, "seal it by bird") } else { (Some(here.as_str()), "shake on it") };
    log.push(tick, "trade", place, &[&o.from, &o.to], format!("{to_name} and {from_name} {how}; {done}."));
    world.befriend(&o.from, &o.to, 1.0);
    let (a, b) = (world.characters[&o.from].faction.clone(), world.characters[&o.to].faction.clone());
    world.aim_trade(&a, &b);
    Ok(())
}

/// Move goods or coins from one person to another beside them, at once. Used
/// by the give verb and by a gift made while talking.
/// A treasure given to another people, to one of them or their store, is a gift of state: the giver
/// stands a point higher among them for each STATE_GIFT of its worth, up to their inner circle. The
/// valley's one weaver past 80 never wove the house tapestry (650) in 25 sessions: its renown was
/// nothing to a people of 146k coins, and as a gift it moved one heart and its people by 2 (uptake wake 2263).
pub(super) fn state_gift(world: &mut World, from: &str, fid: &str, worth: u32) {
    let Some(s) = world.characters.get(from).map(|c| c.trust.get(fid).copied().unwrap_or(0.0)) else { return };
    if worth > 0 && s < INNER {
        world.keep_standing(from, fid, (worth as f32 / STATE_GIFT).min(INNER - s));
    }
}
pub const STATE_GIFT: f32 = 25.0;

pub fn hand_over(world: &mut World, content: &Content, from: &str, to: &str, items: &Bag, log: &mut Log) -> Result<(), String> {
    let items = norm_bag(content, items);
    bag_parse_check(content, &items)?;
    if !is_present(world, from, to) && !at_their_door(world, from, to) {
        return Err(not_here(world, from, to));
    }
    // Beard gave Pete the greataxe the Pact's armoury lent him and Pete sold it at market (chat
    // note 261.1): what was lent stays lent in a fellow's hands; given to a stranger it is gone.
    let g = &world.characters[from];
    let lent: Bag = items.iter().map(|(k, n)| (k.clone(), g.lent.get(k).copied().unwrap_or(0).min(g.inventory.get(k).copied().unwrap_or(0)).min(*n))).filter(|(_, n)| *n > 0).collect();
    let fellow = g.faction == world.characters[to].faction;
    hand_out(world, content, from, &items)?;
    crate::wyrm::received(world, to, &items);
    char_give(world.characters.get_mut(to).unwrap(), &items);
    for (k, n) in &lent {
        bag_take(&mut world.characters.get_mut(from).unwrap().lent, k, *n);
        if fellow {
            bag_add(&mut world.characters.get_mut(to).unwrap().lent, k, *n);
        }
    }
    eat_now(world, content, to);
    let (mine, theirs) = (world.characters[from].faction.clone(), world.characters[to].faction.clone());
    world.warm(&mine, &theirs);
    let text = format!("{} gives {} to {}.", world.char_name(from), bag_text_coins(content, &items), world.char_name(to));
    log.push(world.tick, "give", Some(&world.characters[from].place.clone()), &[from, to], text);
    // A gift worth having from another people gladdens.
    let worth: u32 = items.iter().map(|(k, n)| if k == COINS { *n } else { going_price(world, content, k) * n }).sum();
    if !fellow && worth >= 50 {
        feel(world, content, to, "joy", (30 + worth / 20).min(70) as f32, from, format!("a gift of {} from {}", bag_text_coins(content, &items), world.char_name(from)), log);
    }
    // Rufus and Corvin spent ten ideas in session 700 on a casket whose lid poisons whoever opens
    // it, not a thief who reaches in: a gift springs on the one handed it. Rufus wanted a catch
    // so a casket could pass between brothers unsprung (four ideas, session 745): the giver warns their own.
    let caught = mine == theirs;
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
    let credence: f32 = items.iter().filter_map(|(k, n)| content.items.get(k).filter(|d| d.credence > 0.0).map(|d| d.credence * *n as f32)).sum();
    if credence > 0.0 && mine != theirs && world.guise(&world.characters[from]).is_none() {
        let t = world.characters.get_mut(to).unwrap();
        for (k, n) in items.iter().filter(|(k, _)| content.items.get(*k).is_some_and(|d| d.credence > 0.0)) {
            bag_take(&mut t.inventory, k, *n);
        }
        let cap = if items.keys().any(|k| content.items.get(k).is_some_and(|d| d.embassy)) { INNER } else { crate::state::TRUSTED };
        let s = world.characters.get_mut(from).unwrap().trust.entry(theirs.clone()).or_default();
        *s = s.max((*s + credence).min(cap));
    }
    // A gift, not a debt paid: it keeps generosity, and the generous win the one given to.
    if !world.contracts.iter().any(|k| k.status != Deal::Fulfilled && k.debtor == from && k.creditor == to) {
        // A treasure given wins the one given it, by its worth: the masterworks were made by no one.
        let worth: u32 = items.iter().filter_map(|(k, n)| content.items.get(k).filter(|d| d.treasure).map(|d| d.value * n)).sum();
        let won = if worth > 0 { (worth / crate::state::TREASURE_TRUST).max(1) as i32 } else { 0 };
        if mine != theirs && world.guise(&world.characters[from]).is_none() {
            state_gift(world, from, &theirs, worth);
        }
        let generous = i32::from(virtue_of(content, &world.characters[from]).is_some_and(|v| v.generous));
        if won + generous > 0 {
            let r = world.characters.get_mut(to).unwrap().mind.relations.entry(from.to_string()).or_default();
            r.shift(won + generous);
        }
        live(world, content, from, "give", log);
    }
    settle_debts(world, content, from, to, &items, 0, log);
    if items.get(COINS).copied().unwrap_or(0) >= BLOOD_PRICE {
        if let Some(v) = owes_blood(world, to, from).map(|g| g.victim.clone()) {
            let why = format!("{} pays {} a blood price for {}", world.char_name(from), world.char_name(to), world.char_name(&v));
            end_blood(world, from, Some(&v), &why, log);
        }
    }
    Ok(())
}

/// Jaquki brought Iven the 24 plank he owed him to the Library's hidden Athenaeum, Beard after him,
/// told six times Iven was nowhere to be seen, and the debt went to coin (session 2040; Father Cain's
/// loaf, 2033): what one owes someone hidden at their hideout is left at their door for them.
pub(super) fn at_their_door(world: &World, from: &str, to: &str) -> bool {
    let (Some(g), Some(o)) = (world.characters.get(from), world.characters.get(to)) else { return false };
    o.alive && !travelling(o) && o.place == g.place && g.faction != o.faction && world.hideout(&o.faction, &o.place)
        && world.contracts.iter().any(|k| k.status != Deal::Fulfilled && k.debtor == from && k.creditor == to)
}

/// The first letter of amends one carries, to go by bird with a message.
pub(super) fn amends_carried(content: &Content, c: &Character) -> Option<String> {
    c.inventory.iter().find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.amends > 0)).map(|(k, _)| k.clone())
}

/// A letter of amends read: trust lost comes back, up to a fair word (a love token: fondness), never past it.
pub(super) fn make_amends(world: &mut World, from: &str, to: &str, by: i32, cap: i32) {
    let r = world.characters.get_mut(to).unwrap().mind.relations.entry(from.to_string()).or_default();
    r.trust = r.trust.max((r.trust + by).min(cap));
}

/// The hungry eat what they are handed at once. Rufus Slyshread, hunger 100, was given a
/// loaf and in the same hour gave it to the Wardens' stockpile, then starved (session 231).
pub(super) fn eat_now(world: &mut World, content: &Content, cid: &str) {
    if world.has_needs(&world.characters[cid]) {
        crate::sim::auto_consume(world.characters.get_mut(cid).unwrap(), content);
    }
}

pub fn skill_level(c: &Character, skill: &str) -> u32 {
    let l = level(c.skills.get(skill).copied().unwrap_or(0.0));
    if starving(c) { l / 2 } else { l }
}

/// Hunger or thirst at 100 does not kill: every skill counts at half until one eats and drinks
/// (the user, Nov 15 2026, after Alban died of thirst marooned on Black Rock Isle).
pub fn starving(c: &Character) -> bool {
    c.hunger >= 100.0 || c.thirst >= 100.0
}

/// A master works faster with a flattening curve: level 9 2.5x, 25 3.5x, 100 6x. At
/// 1 + 0.2 a level Edda milled 10.4 times a novice at level 47 and Ashford held 2000 flour (session 146).
pub(super) fn skill_mult(c: &Character, skill: &str) -> f32 {
    (1.0 + 0.5 * (skill_level(c, skill) as f32).sqrt()) * if c.boons.contains_key("work") { crate::content::WELL_FED } else { 1.0 }
        * if c.boons.contains_key("hangover") { crate::content::HANGOVER } else { 1.0 }
}

/// The best tool held for a skill.
/// Whether a thing serves this one: some answer only to the hand they were made for.
pub(super) fn serves(i: &crate::content::ItemDef, c: &Character) -> bool {
    i.only.is_empty() || i.only == c.id
}

pub(super) fn tool<'a>(c: &Character, content: &'a Content, skill: &str) -> Option<(&'a str, f32)> {
    c.inventory
        .iter()
        .filter(|(_, n)| **n > 0)
        .filter_map(|(id, _)| content.items.get_key_value(id.as_str()))
        // A tool helps the work it is made for: iron tools baked, brewed and played a tune once.
        .filter(|(_, i)| i.work > 0.0 && i.skills.iter().any(|s| s == skill) && serves(i, c) && skill_level(c, skill) >= i.handles)
        .map(|(id, i)| (id.as_str(), i.work))
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

pub fn tool_mult(c: &Character, content: &Content, skill: &str) -> f32 {
    tool(c, content, skill).map_or(1.0, |t| t.1)
}

/// Why `c` cannot gather a source worked only with a tool in hand (fish of the deep sea, from a ship).
pub(crate) fn untooled(content: &Content, c: &Character, r: &Resource) -> Option<String> {
    if !r.def.tool || tool(c, content, &r.def.skill).is_some() {
        return None;
    }
    let mut kinds: Vec<(&String, &crate::content::ItemDef)> = content.items.iter().filter(|(_, d)| d.work > 0.0 && d.skills.contains(&r.def.skill)).collect();
    kinds.sort_by_key(|(_, d)| d.handles);
    let kinds: Vec<String> = kinds.iter().map(|(k, d)| format!("{} ({k}, {} {})", d.name, r.def.skill, d.handles)).collect();
    Some(format!("{}, worked only with one of these in your pack, at your {} level or above: {}", r.def.source, r.def.skill, kinds.join(", ")))
}

/// The League went hungry at Isola Ardente, its shore fished out, beside its harbour's 120 deep-water
/// fish untouched for 450 hours: the deep is worked only from a ship, the gather option was hidden and
/// nothing said so, though its own market sold a skiff (session 1481). Such a source is named in HERE.
/// Every such source here of the largest one's skill is named: the League's lighter wharf (84 stone
/// by ship) was hidden behind the deep's 120 fish, and its folk asked their empty store for stone 20
/// times with no ship among them, while the market sold a skiff for 26c (session 1976).
pub fn untooled_line(world: &World, content: &Content, c: &Character) -> String {
    let rs: Vec<&Resource> = world.places[&c.place].resources.iter().filter(|r| r.def.stock >= 1.0 && untooled(content, c, r).is_some()).collect();
    let Some(r) = rs.iter().max_by(|a, b| a.def.stock.total_cmp(&b.def.stock)) else { return String::new() };
    let lots: Vec<String> = rs.iter().filter(|x| x.def.skill == r.def.skill).map(|x| format!("{} {} lie in {}", x.def.stock.floor(), content.item_name(&x.def.item), x.def.source)).collect();
    format!("{} here, which you cannot work without {}.\n", lots.join("; "), tool_ways(world, content, c, &r.def.skill))
}

/// "a fishing skiff in your pack: the market here sells ..., or craft ...": the tool a source worked only with one wants.
pub fn tool_ways(world: &World, content: &Content, c: &Character, skill: &str) -> String {
    let mut kinds: Vec<(&String, &crate::content::ItemDef)> = content.items.iter().filter(|(_, d)| d.work > 0.0 && d.skills.iter().any(|s| s == skill) && skill_level(c, skill) >= d.handles).collect();
    // The lasting tool first: a raft is lashed of 10 wood but comes apart under the work.
    kinds.sort_by(|(_, a), (_, b)| a.handles.cmp(&b.handles).then(a.wear.total_cmp(&b.wear)));
    let mut ways: Vec<String> = kinds.iter().filter_map(|(k, d)| Some(crate::economy::asks(world, content, &c.place, k)).filter(|p| *p > 0).map(|p| format!("the market here sells a {} for {p}c", d.name))).take(1).collect();
    ways.extend(kinds.iter().find_map(|(k, _)| content.recipes.iter().find(|(_, rd)| rd.min_skill <= skill_level(c, &rd.skill) && rd.outputs.contains_key(*k))).map(|(id, rd)| format!("craft {id} ({}{})", content.bag_text(&rd.inputs), rd.station.as_ref().map_or(String::new(), |s| format!(", at a {s}")))));
    format!("a {} in your pack{}", kinds.first().map_or("tool", |(_, d)| d.name.as_str()), if ways.is_empty() { String::new() } else { format!(": {}", ways.join(", or ")) })
}

/// An explorer's kit, chart or needle counts as levels of exploring: work 1.3 is +3.
/// A ruin-reader's lens adds its levels where old writing lies (Seraphine's idea, session 901).
/// "ruins" is the Black Library's Ashen Ruins, made a region with that word: its scribes searched
/// there for old writing session after session and no lens ever read it (session 1063).
pub const RUIN_KINDS: [&str; 6] = ["ruin", "ruins", "barrow", "necropolis", "abbey", "strongroom"];

pub fn explore_level(c: &Character, content: &Content, kind: &str) -> u32 {
    let ruin = RUIN_KINDS.contains(&kind);
    let lens = if ruin { c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(i, _)| content.items.get(i)).map(|d| d.reads_ruins).max().unwrap_or(0) } else { 0 };
    skill_level(c, "exploring") + ((tool_mult(c, content, "exploring") - 1.0) * 10.0).round() as u32 + lens
}

/// Boots name "travel" in their skills; iron tools do not shorten a road.
pub fn boots<'a>(c: &Character, content: &'a Content) -> Option<(&'a str, f32)> {
    c.inventory
        .iter()
        .filter(|(_, n)| **n > 0)
        .filter_map(|(id, _)| content.items.get_key_value(id.as_str()))
        .filter(|(_, i)| i.work > 0.0 && i.skills.iter().any(|s| s == "travel"))
        .map(|(id, i)| (id.as_str(), i.work))
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

/// A mantle carried that the living lying in wait pass over (Jaquki's march-mantle, session 1691).
pub fn mantle<'a>(c: &Character, content: &'a Content) -> Option<&'a str> {
    c.inventory.iter().filter(|(_, n)| **n > 0).find_map(|(id, _)| content.items.get_key_value(id.as_str()).filter(|(_, d)| d.cloaks).map(|(k, _)| k.as_str()))
}

/// What a mount carried in the pack does, for a tame label: " that carries you 2.5x as fast as you walk".
pub fn ride_text(i: &crate::content::ItemDef) -> String {
    if i.work > 1.0 && i.skills.iter().any(|s| s == "travel") { format!(" that carries you {}x as fast as you walk", i.work) } else { String::new() }
}

/// A journey's hours, cut by the boots one wears.
pub fn journey(c: &Character, content: &Content, hours: u64) -> u64 {
    boots(c, content).map_or(hours, |(_, w)| ((hours as f32 / w).round() as u64).max(1))
}

/// A beast one tamed that bears a rider, here and at rest, with its saddle in one's pack.
/// Old Dirty Bastard went for a Tidewood bear "to ride once it trusts me" (session 709).
pub(super) fn mount(world: &World, c: &Character) -> Option<(u64, f32)> {
    world.creatures.iter().filter(|m| m.owner.as_deref() == Some(c.id.as_str()) && m.place == c.place && m.heading.is_none() && m.busy_until <= world.tick)
        .filter_map(|m| world.creature_kinds.get(&m.kind).filter(|k| k.rides > 1.0 && c.inventory.get(&k.saddle).is_some_and(|n| *n > 0)).map(|k| (m.id, k.rides)))
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

/// A journey's hours on the faster of one's boots and one's mount.
pub fn ride_hours(world: &World, content: &Content, c: &Character, hours: u64) -> u64 {
    let walked = journey(c, content, hours);
    mount(world, c).map_or(walked, |(_, r)| walked.min(((hours as f32 / r).round() as u64).max(1)))
}

/// The best thing carried to pry with (a listening cup, a whisper-cord).
pub(super) fn ear<'a>(c: &Character, content: &'a Content) -> Option<(&'a str, f32)> {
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
            .max_by_key(|(id, i)| (kitted(c, id), skill_level(c, &i.arm), gear_score(i), i.value)).map(|(id, _)| id.as_str())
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
/// An item's use, " (a; b; c)", cut to its first clause " (a)" unless the whole is asked for.
pub(super) fn headline(using: String, whole: bool) -> String {
    let mut depth = 0;
    for (i, ch) in using.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            ';' if depth == 1 && !whole => return format!("{})", &using[..i]),
            _ => {}
        }
    }
    using
}

pub(super) fn unwielded(c: &Character, content: &Content, k: &str) -> String {
    let Some(d) = content.items.get(k).filter(|d| d.kind == "weapon") else { return String::new() };
    match weapons(c, content)[d.ranged as usize].map(|m| &content.items[m]) {
        Some(h) if skill_level(c, &h.arm) > skill_level(c, &d.arm) => format!(" (you would fight on with your {}, your {} being the greater)", h.name, h.arm),
        _ => String::new(),
    }
}

/// What a piece of gear is worth in a fight, in tenths of a point of strength: its strength and
/// its rolled powers by what each adds to a blow or takes off one (fire 1-20 adds some 10 harm a
/// blow at most, a point of strength 2-4). Picks what one fights with and what is "better than
/// yours", so a Fiery sword of Swiftness beats a plain one as strong (docs/items.md, gear score).
pub fn gear_score(d: &crate::content::ItemDef) -> i32 {
    let w = |k: &str, v: i32| match k {
        "hit" | "dmg" | "deflect" => 10 * v,
        "crit" | "regen" | "bleed" | "poison" => 8 * v,
        "fire" | "cold" | "lightning" => 2 * v,
        "holy" | "thorns" | "evade" | "double" => v,
        "hp" => v / 2,
        k if k.starts_with("gift_") => 20,
        _ => v / 5, // resists, slaying, telling-blow harm
    };
    10 * d.power + 4 * d.pierce + (d.drains * 100.0) as i32 + d.mods.iter().map(|(k, v)| w(k, *v)).sum::<i32>()
}

/// A rolled power one bears outside a fight (stealth of the Shadow, healing of the Hearth, a
/// unique's gift): the sum over the gear one fights with, and the best of anything else carried.
pub fn worn_mod(c: &Character, content: &Content, stat: &str) -> i32 {
    let worn = gear(c, content);
    let of = |k: &str| content.items.get(k).and_then(|d| d.mods.get(stat)).copied().unwrap_or(0);
    worn.iter().map(|g| of(g.0)).sum::<i32>()
        + c.inventory.iter().filter(|(k, n)| **n > 0 && k.contains('@') && !worn.iter().any(|g| g.0 == k.as_str())).map(|(k, _)| of(k)).max().unwrap_or(0)
}

/// Whether their player set them this piece (`Character::kit`).
pub fn kitted(c: &Character, item: &str) -> bool {
    c.kit.values().any(|k| k == item)
}

/// The kit slot a piece goes in: weapons near or far, else its kind (gear one can set one's own).
pub fn kit_slot(d: &crate::content::ItemDef) -> Option<&'static str> {
    match d.kind.as_str() {
        "weapon" if d.ranged => Some("far"),
        "weapon" => Some("near"),
        "armor" => Some("armor"),
        "shield" => Some("shield"),
        "ammo" => Some("ammo"),
        "ward" => Some("ward"),
        "tool" => Some("tool"),
        _ => None,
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
                .max_by_key(|(id, i)| (kitted(c, id), gear_score(i), i.value))
                .map(|(id, i)| (id.as_str(), i.power))
        })
        .collect();
    [arms, rest].concat()
}

/// Whether one of `item` would be what one fights with, over what one carries now: the engine
/// tells it beside a ware (the user, Nov 16 2026: folk sell gear good for them and do not see
/// which pieces are better for them).
pub fn betters(c: &Character, content: &Content, item: &str) -> bool {
    // A tool of one's trades that works faster than the one carried: 7 damask rock-drills (mining
    // x5) sat on three markets, forged and sold at ~1,000c, and no miner was ever told (session 2011).
    if let Some(d) = content.items.get(item).filter(|d| d.kind == "tool" && d.work > 0.0) {
        return !c.inventory.get(item).is_some_and(|n| *n > 0) && serves(d, c)
            && d.skills.iter().any(|s| c.profession_skills.contains(s) && skill_level(c, s) >= d.handles && d.work > tool_mult(c, content, s) + 0.5);
    }
    if c.inventory.get(item).is_some_and(|n| *n > 0) || !content.items.get(item).is_some_and(|d| d.power > 0 && matches!(d.kind.as_str(), "weapon" | "armor" | "shield" | "ward")) {
        return false;
    }
    // Better than a piece one has, not a slot one leaves empty: every bow and firepot was "better"
    // for those who fight near and carry nothing far (w1, Nov 16 2026).
    let mut t = c.clone();
    bag_add(&mut t.inventory, item, 1);
    let (now, then) = (gear(c, content), gear(&t, content));
    then.iter().any(|(k, _)| *k == item) && now.iter().any(|old| !then.contains(old))
}

/// The one piece one fights with of its kind, not a treasure and not of a trade of one's own: no
/// market, caravan or stall takes what one wears (handed to someone, it goes). Nick the Neck sold
/// his iron mail for 16 coins and Bob his at the market among odds and ends (sessions 1630-1639).
pub fn worn_kept(content: &Content, c: &Character, item: &str) -> bool {
    if kitted(c, item) && c.inventory.get(item).is_some_and(|n| *n > 0) {
        return true;
    }
    c.inventory.get(item).copied().unwrap_or(0) == 1
        && content.items.get(item).is_some_and(|d| d.kind != "ammo" && !d.treasure) && !unique(content, item)
        && gear(c, content).iter().any(|(k, _)| *k == item)
        && !content.recipes.values().any(|r| r.outputs.contains_key(item) && skill_level(c, &r.skill) >= r.min_skill)
}

/// Of wares on offer, the two best pieces better than one's own, the strongest of each kind:
/// every arm and coat on a market was better than the weak gear most folk carry (w1, Nov 16 2026).
pub fn upgrades<'a>(c: &Character, content: &Content, wares: impl Iterator<Item = &'a String>) -> BTreeSet<String> {
    let mut best: BTreeMap<&str, (f32, &String)> = BTreeMap::new();
    for k in wares.filter(|k| betters(c, content, k)) {
        let d = &content.items[k.as_str()];
        let score = gear_score(d) as f32 / 10.0 + d.work;
        if best.get(d.kind.as_str()).is_none_or(|b| score > b.0) {
            best.insert(d.kind.as_str(), (score, k));
        }
    }
    let mut v: Vec<(f32, &String)> = best.into_values().collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    v.into_iter().take(2).map(|(_, k)| k.clone()).collect()
}

/// A ware's name as a buyer sees it: "(better than yours)" when it is one of their `ups`.
pub fn ware_name(content: &Content, ups: &BTreeSet<String>, item: &str) -> String {
    match content.items.get(item).filter(|d| ups.contains(item) && d.power == 0) {
        Some(d) => format!("{} ({} x{:.1}, better than yours)", d.name, d.skills.join("/"), d.work),
        None if ups.contains(item) => format!("{} (better than yours)", content.item_name(item)),
        None => content.item_name(item),
    }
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
        Some("mantle") => mantle(c, content).into_iter().collect(),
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
            // A grandmaster's work breaks into its kind's broken piece, mended as any.
            let broken = format!("broken_{}", id.split('@').next().unwrap_or(id));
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
/// A stronger remedy breaks a fever surer, half its heal in points: in session 1138 the Yellow Jack's
/// fever bled treasuries while Aki (beekeeping 93) sold honey at 1c and no royal jelly was drawn.
pub(super) fn cure_odds(world: &World, c: &Character, content: &Content, cure: &str) -> f32 {
    let beds = if world.station_level(&c.place, "infirmary", content) > 0 { 0.3 } else { 0.0 };
    let strength = content.items[cure].heal as f32 / 200.0;
    (0.3 + beds + strength + 0.04 * skill_level(c, &content.fever.skill) as f32).min(1.0)
}

/// The strongest healing item one carries, spent on a fever.
pub(super) fn fever_remedy(c: &Character, content: &Content) -> Option<String> {
    c.inventory.iter().filter(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.heal > 0)).max_by_key(|(k, _)| content.items[*k].heal).map(|(k, _)| k.clone())
}

/// The least of the healing items one carries.
pub(super) fn rousing(c: &Character, content: &Content) -> Option<String> {
    c.inventory.iter().find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.rouses)).map(|(k, _)| k.clone())
}

/// A healer's hands get more from a remedy than its hurt bearer does: x1 untrained, x2 at
/// herbalism 25, more with a surgeon's kit (Veyra, herbalism 33, could only hand salves over, session 454).
pub(super) fn dressing(c: &Character, content: &Content) -> f32 {
    (1.0 + skill_level(c, &content.fever.skill) as f32 / 25.0) * tool_mult(c, content, &content.fever.skill)
}

pub(super) fn remedy(c: &Character, content: &Content) -> Option<String> {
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

/// The yard and the dummy teach up to this level; past it a skill rises only in earnest. Masters
/// of 64-94 drilled some 140 times in sessions ~2000-2002 while caches, raids and bounties waited.
pub const DRILL_TOP: u32 = 60;

/// Practice teaches the same up to level 80, then steeply less: a third as much at 88, a sixth at 100.
/// It once slowed from the first level (a third as much at 50): masters rose a level a month.
/// Past the cap, the skill longest unused fades a level at a time.
pub fn practice(tick: u64, c: &mut Character, skill: &str, hours: f32) {
    match c.marks.get(skill).map(String::as_str) {
        Some("down") => return,
        Some("lock") => {
            c.skill_used.insert(skill.to_string(), tick);
            return;
        }
        _ => {}
    }
    c.skill_used.insert(skill.to_string(), tick);
    let slow = 1.0 + skill_level(c, skill).saturating_sub(80) as f32 / 4.0;
    *c.skills.entry(skill.to_string()).or_insert(0.0) += hours / slow;
    while skill_total(c) > SKILL_CAP {
        let Some(old) = fading_skill(c).filter(|k| k != skill) else { break };
        // Bug (w1 hung 12 h, Nov 17 2026): a starving person's skills count at half, so a fading level 1
        // read as 0, 0 - 1 wrapped and set it back to 1 forever; the fade works on the real level.
        let l = level(c.skills[&old]) - 1;
        // Bug (the user, Nov 15 2026: "a skill lowered goes back up"): at nothing the mark went with it,
        // and work still offered (water to a forager marked down) grew it again unmarked; it stays at 0, marked.
        if l == 0 && !marked_down(c, &old) {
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

/// Who builds on construction `site` beside one, awake, and the pace one works at among them: a
/// quarter more for each other hand, half for one of another people, up to four others. A flat
/// quarter left five at one site no faster each than one beside one, and the Pact spent its days
/// on make-believe litter circuits while no hall rose (sessions 1671-1681).
pub fn site_crew<'a>(world: &'a World, cid: &str, site: u64) -> (f32, Vec<&'a Character>) {
    let mine = &world.characters[cid].faction;
    let mut crew: Vec<&Character> = present(world, cid).into_iter()
        .filter(|o| !o.asleep && o.activity.as_ref().is_some_and(|a| matches!(a.action, Action::Work { site: s, .. } if s == site)))
        .collect();
    crew.sort_by_key(|o| o.faction == *mine);
    crew.truncate(4);
    (1.0 + crew.iter().map(|o| if o.faction == *mine { 0.25 } else { 0.5 }).sum::<f32>(), crew)
}

/// Who builds on a site now, and the pace one would work at beside them, for its day option.
pub(super) fn crew_text(world: &World, c: &Character, site: u64) -> String {
    let (pace, crew) = site_crew(world, &c.id, site);
    if crew.is_empty() {
        return String::new();
    }
    let names: Vec<String> = crew.iter().map(|o| world.masked(c, o).map_or(o.name.clone(), |g| g.name.clone()).split(" — ").next().unwrap_or_default().to_string()).collect();
    format!(": {} build{} here, you'd work ×{pace:.2}", names.join(", "), if crew.len() == 1 { "s" } else { "" })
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
pub(super) fn treatise<'a>(world: &World, content: &'a Content, c: &Character, skill: &str) -> Option<(&'a str, bool)> {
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
pub(super) fn crew_up(world: &mut World, content: &Content, cid: &str, skill: &str, log: &mut Log) {
    let book = treatise(world, content, &world.characters[cid], skill);
    let (crew, mentor) = (crew_count(world, cid, skill), book.is_some() || mentored(world, cid, skill));
    if let Some((b, false)) = book {
        wear(world, content, cid, Some(b), log);
    }
    let mine = skill_level(&world.characters[cid], skill);
    // The Hand of the Hearth (a unique's gift, teach): a crew at its bearer's work learns as beside a master.
    let teaches = |o: &Character| worn_mod(o, content, "gift_teach") > 0;
    let others: Vec<String> = present(world, cid).into_iter().filter(|o| !o.asleep).map(|o| o.id.clone()).collect();
    let taught = others.iter().any(|o| teaches(&world.characters[o]) && world.characters[o].activity.as_ref().is_some_and(|a| a.practice.as_deref() == Some(skill)));
    let teacher = teaches(&world.characters[cid]);
    for o in others {
        let o = world.characters.get_mut(&o).unwrap();
        let theirs = skill_level(o, skill);
        if let Some(a) = o.activity.as_mut().filter(|a| a.practice.as_deref() == Some(skill)) {
            a.crew = true;
            a.crew_size = a.crew_size.max(crew);
            a.mentor |= leads(mine, theirs) || teacher;
        }
    }
    if let Some(a) = world.characters.get_mut(cid).unwrap().activity.as_mut() {
        (a.practice, a.crew, a.crew_size, a.mentor) = (Some(skill.to_string()), crew > 0, crew, mentor || taught);
    }
}

/// How much more one learns beside others: a quarter for each other at the work, up to three (the
/// user, Oct 30 2026: together one learns better), twice beside a far better hand.
pub(super) fn learning(crew: u32, mentor: bool) -> f32 {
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

/// The skill that fades first once the cap is reached: one marked down, else the one used longest
/// ago; never one locked.
pub fn fading_skill(c: &Character) -> Option<String> {
    let mark = |k: &str| c.marks.get(k).map_or("", String::as_str);
    c.skills.iter().filter(|(k, x)| level(**x) > 0 && mark(k) != "lock").min_by_key(|(k, _)| (mark(k) != "down", c.skill_used.get(*k).copied().unwrap_or(0))).map(|(k, _)| k.clone())
}

/// Whether one's player marked `skill` down: it is not offered by day.
pub fn marked_down(c: &Character, skill: &str) -> bool {
    c.marks.get(skill).is_some_and(|m| m == "down")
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
    shaky * crate::mood::work(content, c) * if c.tired >= SPENT { 0.5 } else if c.tired >= TIRED { 0.75 } else { 1.0 }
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

/// A path's hall or great work risen makes its hands proud (a great work more so); a plain building does not.
pub(super) fn raised_with_pride(world: &mut World, content: &Content, def: &crate::content::BuildingDef, hands: &[&str], what: &str, log: &mut Log) {
    if def.path.is_some() {
        for h in hands {
            feel(world, content, h, "pride", if def.ranks > 1 { 70.0 } else { 45.0 }, "", what.to_string(), log);
        }
    }
}

/// Debts repaid and orders delivered in a row, no debt broken, that make a good word.
pub const WORD: u32 = 10;

/// One's virtue, if one has one.
pub fn virtue_of<'a>(content: &'a Content, c: &Character) -> Option<&'a crate::content::VirtueDef> {
    content.virtues.get(&c.virtue)
}

/// A virtue grows from a flaw mastered (by its name), or from "word" kept; a new one takes the old one's place.
pub(super) fn grant(world: &mut World, content: &Content, cid: &str, from: &str, log: &mut Log) {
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

pub(super) fn in_the_dark(world: &World, c: &Character) -> bool {
    crate::sim::is_night(world.tick) && world.has_needs(c)
}

/// The best lamp one carries and the pace it gives by night.
pub(super) fn lamp<'a>(c: &Character, content: &'a Content) -> Option<(&'a str, f32)> {
    c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get_key_value(k).filter(|(_, d)| d.lamp > 0.0).map(|(id, d)| (id.as_str(), d.lamp))).max_by(|a, b| a.1.total_cmp(&b.1))
}

/// Where one would sleep here and how much tiredness an hour of it gives back: one's own home
/// best, a roof of one's people's or an inn open to one well, the bare ground poorly. An inn
/// that charges is named, to be paid. Bedding one carries (a woollen blanket) beats a poorer one.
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
pub(super) fn drum<'a>(world: &World, content: &'a Content, c: &Character) -> Option<(String, &'a str, f32)> {
    std::iter::once(c)
        .chain(present(world, &c.id))
        .flat_map(|o| o.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get_key_value(k).filter(|(_, d)| d.lulls > 0.0).map(|(id, d)| (o.id.clone(), id.as_str(), d.lulls))))
        .max_by(|a, b| a.2.total_cmp(&b.2))
}

/// The best litter a hurt one may rest on, carried by them or anyone beside them: its bearer, the
/// litter and the health more an hour it mends. Mikey invented a casualty litter five times (session 739).
pub(super) fn litter<'a>(world: &World, content: &'a Content, c: &Character) -> Option<(String, &'a str, f32)> {
    std::iter::once(c)
        .chain(present(world, &c.id))
        .flat_map(|o| o.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get_key_value(k).filter(|(_, d)| d.mends > 0.0).map(|(id, d)| (o.id.clone(), id.as_str(), d.mends))))
        .max_by(|a, b| a.2.total_cmp(&b.2))
}

/// The best bedding one carries and how much an hour asleep in it rests.
pub(super) fn bedding<'a>(c: &Character, content: &'a Content) -> Option<(&'a str, f32)> {
    c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get_key_value(k).filter(|(_, d)| d.beds > 0.0).map(|(id, d)| (id.as_str(), d.beds))).max_by(|a, b| a.1.total_cmp(&b.1))
}

pub(super) fn shelter<'a>(world: &'a World, content: &Content, c: &Character) -> (f32, String, Option<&'a Building>) {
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

/// The share of one's catch at `skill` drawn from the land's stock: less with a smoker carried.
pub(super) fn drawn_share(content: &Content, c: &Character, skill: &str) -> f32 {
    let spares = c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get(k)).filter(|d| d.skills.iter().any(|s| s == skill)).map(|d| d.spares).fold(0.0, f32::max);
    1.0 - spares.clamp(0.0, 0.9)
}

/// `land`: pace where the gatherer stands.
pub fn gather_yield(c: &Character, content: &Content, r: &Resource, hours: u32, land: f32) -> u32 {
    let rate = skill_mult(c, &r.def.skill) * tool_mult(c, content, &r.def.skill) * land / r.def.hours_per_unit;
    ((rate * hours as f32).floor() as u32).min(r.def.stock.floor() as u32)
}

/// "missing 4 plank", and where to get it: Cerys tried the Fields storehouse
/// upgrade 19 times "missing 4 plank", then set off 5h to saw her own, while
/// her people's stockpile 2h away held 320 (session 78).
pub(super) fn missing_text(world: &World, content: &Content, c: &Character, missing: &Bag) -> String {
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
pub fn where_to_get(world: &World, content: &Content, c: &Character, item: &str, store: bool) -> String {
    where_to_get_for(world, content, c, item, store, None)
}

/// Whether `q` turns `r`'s outputs back into its inputs (melt_swords for forge_sword).
pub fn undoes(r: &RecipeDef, q: &RecipeDef) -> bool {
    !r.inputs.is_empty() && !r.outputs.is_empty() && r.inputs.keys().all(|i| q.outputs.contains_key(i)) && r.outputs.keys().all(|o| q.inputs.contains_key(o))
}

/// `where_to_get` for an input of `r`, leaving out recipes that undo `r`: Beard's goal line sent him
/// to melt a sword for the ingot of forge_sword, which the undo rule then barred 6 times (session 1952).
pub fn where_to_get_for(world: &World, content: &Content, c: &Character, item: &str, store: bool, r: Option<&RecipeDef>) -> String {
    let mut src = if store { crate::view::sources(world, content, c, item) } else { crate::view::missing_sources(world, content, c, item) };
    if let Some(r) = r {
        src.retain(|s| !content.recipes.iter().any(|(q, d)| s.starts_with(&format!("craft {q} ")) && undoes(r, d)));
    }
    // Sherlock asked an empty store for charcoal 10 times, told of an order, a stall 8h off
    // and a 60-stone kiln, never of burn_charcoal from 3 wood (session 489): ranked as the day view ranks.
    crate::view::rank_sources(c, &mut src);
    if src.is_empty() { return String::new() }
    format!("; {}: {}", content.item_name(item), src.iter().take(3).cloned().collect::<Vec<_>>().join(", "))
}
