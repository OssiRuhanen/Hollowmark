//! Masterworks and rolled gear, taming, burglary, rites, defection, poison, finished work.

use super::*;

/// Skill level at which one's works bear one's name.
pub const GRANDMASTER: u32 = 100;

/// Skill level from which some of one's works bear one's name.
pub const NAMED_FROM: u32 = 60;

/// In 100 pieces of durable goods, how many a maker at this level makes under their name:
/// none below 60, rising to all at 100.
pub fn named_in_100(level: u32) -> u32 {
    if level < NAMED_FROM { 0 } else { ((level - NAMED_FROM) * 100 / (GRANDMASTER - NAMED_FROM)).min(100) }
}

/// What is worn, wielded or kept can bear a maker's name: treasures, and pieces that last (wear under
/// 0.3 a use), not what is eaten or spent. Ammo is spent: Nick's wax_edges at blades 60+ made 26
/// edge_wax@N (the bug hunt, Nov 20 2026); and of 124 named works in w1 sessions 1719-1727 some 40%
/// were rope, holy water, calling birds, ballad sheets and firepots, used up and sold for 14c.
pub fn durable(d: &crate::content::ItemDef) -> bool {
    (d.treasure || d.marks || (d.wear > 0.0 && d.wear < 0.3)) && d.kind != "ammo" && d.hunger == 0 && d.thirst == 0 && d.heal == 0
}

/// Whether a skill's recipes make gear that rolls powers (an affix pool).
pub fn makes_rolled(content: &Content, skill: &str) -> bool {
    content.recipes.values().any(|r| r.skill == skill && r.outputs.keys().any(|k| content.items.get(k).is_some_and(|d| !affixes_for(content, d).is_empty())))
}

/// Of a hundred pieces of rolled gear made at `level` (by a recipe of least skill 0), how many come
/// out magic and how many rare (roll_gear).
/// The most a people's craft works lift its makers' rolls, in levels.
pub const FINESSE_MAX: u32 = 30;

pub fn rolled_in_100(level: u32) -> (u32, u32) {
    let rare = if level >= GRANDMASTER { 40 } else if level >= 80 { 10 + (level - 80) * 15 / 19 } else { 0 };
    let magic = if level >= GRANDMASTER { 60 } else { (level / 2).min(30).min(100 - rare) };
    (magic, rare)
}

/// Whether a skill's recipes make anything that can bear its maker's name.
pub fn makes_named(content: &Content, skill: &str) -> bool {
    content.recipes.values().any(|r| r.skill == skill && r.outputs.keys().any(|k| content.items.get(k).is_some_and(durable)))
}

/// Made gear rolls (the user, Nov 16 and 25 2026: Diablo-style itemisation): a weapon, armour,
/// ward or tool with an affix pool comes out magic now and then for anyone past the recipe's
/// skill ((skill - its least)/2 in a hundred, 30 at most), rare from skill 80 (10 in a hundred,
/// 25 at 99), and a grandmaster's (100) always at least magic, rare 4 in 10, its tiers rolled
/// twice, now and then one of the world's uniques; the maker's skill caps the tiers (0, 40, 70,
/// 100). Other durables a grandmaster makes are works of the old kind: a masterwork, one in ten
/// exceptional, one in fifty legendary; from 60 a master's hand shows in (skill-60)/40 of them,
/// as a plain masterwork: Mikey at carpentry 83 made what a novice makes (trial, Nov 19 2026).
/// Goods that are eaten or spent stay plain.
pub(super) fn masterworks(world: &mut World, content: &Content, cid: &str, recipe: &str, made: Bag, log: &mut Log) -> Bag {
    let Some(r) = content.recipes.get(recipe) else { return made };
    let c = &world.characters[cid];
    let fine = crate::state::works_sum(world, content, &c.faction, |d, l| d.finesse * l).min(FINESSE_MAX);
    let lvl = skill_level(c, &r.skill);
    let lvl = if lvl >= GRANDMASTER { lvl } else { (lvl + fine).min(GRANDMASTER - 1) };
    let (maker, place) = (c.name.clone(), c.place.clone());
    let mut out = Bag::new();
    for (k, n) in made {
        if !content.items.get(&k).is_some_and(durable) || k.contains('@') {
            bag_add(&mut out, &k, n);
            continue;
        }
        let pooled = !affixes_for(content, &content.items[&k]).is_empty();
        for _ in 0..n {
            let w = if pooled {
                roll_gear(world, content, &k, lvl, r.min_skill, &maker, false)
            } else if lvl < NAMED_FROM || (lvl < GRANDMASTER && rand::random::<u32>() % 100 >= named_in_100(lvl)) {
                None
            } else {
                let roll = rand::random::<f64>();
                let tier = if lvl < GRANDMASTER { 1 } else if roll < 0.02 { 3 } else if roll < 0.12 { 2 } else { 1 };
                Some(crate::content::Work { item: k.clone(), maker: maker.clone(), tier, tick: world.tick, ..Default::default() })
            };
            let Some(w) = w else {
                bag_add(&mut out, &k, 1);
                continue;
            };
            let (rarity, tier, unique) = (w.rarity, w.tier, w.unique.clone());
            let id = add_work(world, w);
            bag_add(&mut out, &id, 1);
            let what = match (rarity, tier) {
                (3, _) => format!(": one of a kind, {}", content.uniques[&unique].about),
                (2, _) => ": a rare work".into(),
                (1, _) => String::new(),
                (_, 3) => ": a legendary work, such as the valley sees once in an age".into(),
                (_, 2) => ": an exceptional work, finer than a master's".into(),
                _ => String::new(),
            };
            log.push(world.tick, "masterwork", Some(&place), &[cid], format!("{maker} makes {}{what}.", content.item_name(&id)));
            if rarity != 1 {
                let pride = 40.0 + 15.0 * tier.max(rarity) as f32;
                crate::mood::feel(world, content, cid, "pride", pride, "", format!("made {}", content.item_name(&id)), log);
            }
        }
    }
    out
}

/// The affixes an item may roll, by its kind and the powers it has.
pub(super) fn affixes_for<'a>(content: &'a Content, d: &crate::content::ItemDef) -> Vec<(&'a String, &'a crate::content::AffixDef)> {
    let Some(slot) = crate::content::slot(d) else { return vec![] };
    content.affixes.affixes.iter()
        .filter(|(_, a)| a.slots.iter().any(|s| s == slot || (s == "ward" && d.kind == "ward")) && crate::content::has_power(d, &a.needs))
        .collect()
}

/// A work into the world, known everywhere by "<item>@<n>"; its id.
pub fn add_work(world: &mut World, mut w: crate::content::Work) -> String {
    w.tick = world.tick;
    // Past the highest number: spent goods' works folded back to plain leave gaps.
    let id = format!("{}@{}", w.item, world.works.keys().filter_map(|w| w.rsplit_once('@')?.1.parse::<usize>().ok()).max().unwrap_or(0) + 1);
    world.works.insert(id.clone(), w);
    crate::content::know_works(&world.works);
    id
}

/// Gear a slain beast leaves (the user, Nov 25 2026: loot drops from lords, the wyrm and strong
/// beasts): each piece of its drops rolls as made by a hand of twice its strength; a beast of
/// renown (glory) leaves one piece more, rolled at least magic, and a lord (glory 100) now and then
/// one of the world's uniques. Spoils give fighting a reason beyond coin.
pub fn spoils_gear(world: &mut World, content: &Content, kind: &str, dropped: Bag) -> Bag {
    let Some(d) = content.wild.get(kind) else { return dropped };
    let lvl = (2 * d.strength.max(0) as u32).min(GRANDMASTER);
    let pooled = |k: &str| content.items.get(k).is_some_and(|i| !i.treasure && !affixes_for(content, i).is_empty());
    let mut out = Bag::new();
    let mut found: Vec<crate::content::Work> = vec![];
    for (k, n) in dropped {
        for _ in 0..n {
            match roll_gear(world, content, &k, lvl, 0, "", false).filter(|_| pooled(&k)) {
                Some(w) => found.push(w),
                None => bag_add(&mut out, &k, 1),
            }
        }
    }
    if d.glory > 0 {
        found.extend(hoard_piece(world, content, lvl, if d.glory >= 100 { 10 } else { 0 }));
    }
    for w in found {
        let id = add_work(world, w);
        bag_add(&mut out, &id, 1);
    }
    out
}

/// A piece of gear lying in a hoard, rolled at least magic as by a hand of `lvl`, or now and then
/// (`unique` in a hundred) one of the world's uniques.
pub fn hoard_piece(world: &World, content: &Content, lvl: u32, unique: u32) -> Option<crate::content::Work> {
    use rand::seq::SliceRandom;
    if rand::random::<u32>() % 100 < unique {
        if let Some(w) = unique_work(world, content, None, "") {
            return Some(w);
        }
    }
    let gear: Vec<&String> = content.items.iter().filter(|(k, i)| i.power > 0 && i.kind != "tool" && i.kind != "ammo" && !i.treasure
        && !affixes_for(content, i).is_empty() && content.recipes.values().any(|r| r.outputs.contains_key(*k))).map(|(k, _)| k).collect();
    roll_gear(world, content, gear.choose(&mut rand::thread_rng())?, lvl, 0, "", true)
}

/// One of the world's uniques not yet come into it, of `base`'s kind (any gear when None), as a work.
pub(super) fn unique_work(world: &World, content: &Content, base: Option<&crate::content::ItemDef>, maker: &str) -> Option<crate::content::Work> {
    use rand::seq::SliceRandom;
    let free: Vec<&String> = content.uniques.iter()
        .filter(|(id, u)| !world.works.values().any(|w| &w.unique == *id)
            && content.items.get(&u.base).is_some_and(|b| base.is_none_or(|d| b.kind == d.kind && b.arm == d.arm) && (base.is_some() || b.kind != "tool")))
        .map(|(id, _)| id).collect();
    let id = free.choose(&mut rand::thread_rng())?;
    let u = &content.uniques[*id];
    let mut mods = u.mods.clone();
    if !u.gift.is_empty() {
        mods.insert(format!("gift_{}", u.gift), 1);
    }
    Some(crate::content::Work { item: u.base.clone(), maker: maker.into(), rarity: 3, name: u.name.clone(), mods, grand: true, unique: (*id).clone(), ..Default::default() })
}

/// A made or found piece's roll: None stays plain; else its rarity, affixes and name (masterworks,
/// drops). `lvl` is its maker's skill (a beast's, for spoils); `sure` rolls it at least magic.
pub(crate) fn roll_gear(world: &World, content: &Content, item: &str, lvl: u32, least: u32, maker: &str, sure: bool) -> Option<crate::content::Work> {
    use rand::seq::SliceRandom;
    let mut rng = rand::thread_rng();
    let d = &content.items[item];
    let grand = lvl >= GRANDMASTER;
    let pct = rand::random::<u32>() % 100;
    let rarity = if grand {
        if pct < 2 {
            if let Some(w) = unique_work(world, content, Some(d), maker) {
                return Some(w);
            }
        }
        if pct < 42 { 2 } else { 1 }
    } else if lvl >= 80 && pct < 10 + (lvl - 80) * 15 / 19 {
        2
    } else if sure || pct < (lvl.saturating_sub(least) / 2).min(30) {
        1
    } else {
        return None;
    };
    let top = [0, 40, 70, 100].iter().filter(|t| lvl >= **t).count() - 1;
    let (n, each) = if rarity == 2 { (3 + rand::random::<usize>() % 3, 3) } else { (1 + rand::random::<usize>() % 2, 1) };
    let mut pool = affixes_for(content, d);
    pool.shuffle(&mut rng);
    let (mut fixes, mut mods, mut names) = ((0, 0), std::collections::BTreeMap::new(), (String::new(), String::new()));
    let mut taken = 0;
    for (_, a) in pool {
        let open: Vec<usize> = (0..=top).filter(|t| a.tiers[*t] > 0).collect();
        let side = if a.fix == "prefix" { &mut fixes.0 } else { &mut fixes.1 };
        if taken == n || open.is_empty() || *side == each {
            continue;
        }
        *side += 1;
        taken += 1;
        let mut t = *open.choose(&mut rng)?;
        if grand {
            t = t.max(*open.choose(&mut rng)?);
        }
        let hi = a.tiers[t];
        let lo = if t == 0 { (hi + 1) / 2 } else { (a.tiers[t - 1] + 1).min(hi) };
        *mods.entry(a.stat.clone()).or_insert(0) += lo + rand::random::<i32>().rem_euclid(hi - lo + 1);
        let word = a.names[t.min(a.names.len() - 1)].clone();
        if a.fix == "prefix" { names.0 = word } else { names.1 = word }
    }
    if mods.is_empty() {
        return None;
    }
    let mine = if (grand || rarity == 2) && !maker.is_empty() { format!("{maker}'s ") } else { String::new() };
    let name = if rarity == 2 {
        let r = &content.affixes.rare_names;
        let second = r.second.get(crate::content::slot(d).unwrap_or("")).and_then(|s| s.choose(&mut rng)).cloned().unwrap_or_default();
        format!("{mine}{} {second} {}", r.first.choose(&mut rng).cloned().unwrap_or_default(), d.name)
    } else {
        [mine + &names.0, d.name.clone(), names.1].iter().map(|x| x.trim()).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ")
    };
    Some(crate::content::Work { item: item.into(), maker: maker.into(), rarity, name, mods, grand, ..Default::default() })
}

/// The best tamer's gear carried (a rope halter).
pub(super) fn halter<'a>(c: &Character, content: &'a Content) -> Option<(&'a str, f32)> {
    c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(id, _)| content.items.get_key_value(id.as_str()))
        .filter(|(_, i)| i.tames > 0.0).map(|(id, i)| (id.as_str(), i.tames)).max_by(|a, b| a.1.total_cmp(&b.1))
}

/// A building stands: whose it is trusts each who helped raise it, a people each helper of
/// another people, and every hand's name grows. Of 86 constructions in w1 sessions 780-820, 26
/// went up by one pair of hands, and helpers of another people worked on a handful.
pub(super) fn thank_hands(chars: &mut BTreeMap<String, Character>, s: &crate::state::Site, hands: &[&str]) {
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
pub(super) fn trap_catch(content: &Content, place: &crate::state::Place, d: &crate::content::ItemDef) -> Option<usize> {
    let skill = d.skills.first()?;
    place.resources.iter().position(|r| r.building.is_none() && &r.def.skill == skill && r.def.stock >= 1.0 && content.items.get(&r.def.item).is_some_and(|i| i.kind.contains("food")))
}

/// Dawn at the vats: a people's building that `cures` works its recipes by itself from the
/// store at home into it. Nobody in the valley was a tanner: 276 hides lay in one store,
/// bark in two others, and leather stood at 0-6 everywhere (session 943).
pub fn cure_vats(world: &mut World, content: &Content, log: &mut Log) {
    let tick = world.tick;
    for fid in world.factions.keys().cloned().collect::<Vec<_>>() {
        let home = world.factions[&fid].home.clone();
        let Some(place) = world.places.get_mut(&home) else { continue };
        let mut news = vec![];
        // Its own yield feeds its vats: wild comb stood full in every wood, no store held a
        // candle, and the wax-house at land rank 30 rose nowhere, its presses waiting on comb
        // nobody gathered (session 2037).
        for b in place.buildings.iter().filter(|b| b.faction.as_deref() == Some(&fid)) {
            let Some(d) = content.buildings.get(&b.kind) else { continue };
            let wants = |item: &str| d.cures.keys().any(|rid| content.recipes.get(rid).is_some_and(|r| r.inputs.contains_key(item)));
            for r in place.resources.iter_mut().filter(|r| r.building == Some(b.id) && wants(&r.def.item)) {
                let n = r.def.stock.floor() as u32;
                r.def.stock -= n as f32;
                bag_add(&mut world.factions.get_mut(&fid).unwrap().stockpile, &r.def.item, n);
            }
        }
        // What its path buildings at home ask for their next level: a good that keeps is made on
        // to that. The Pact's great foundry rested at 60 ingots beside 2,057 iron ore while its
        // smiths' guildhall waited on 170 for level 18 (craft wake 2137).
        let mut wanted = Bag::new();
        for b in place.buildings.iter().filter(|b| b.faction.as_deref() == Some(&fid)) {
            let Some(d) = content.buildings.get(&b.kind).filter(|d| d.path.is_some() && (d.max_level == 0 || b.level < d.max_level)) else { continue };
            for (k, v) in World::upgrade_cost(content, d, b.level) {
                let w = wanted.entry(k).or_insert(0);
                *w = (*w).max(v);
            }
        }
        for b in place.buildings.iter_mut().filter(|b| b.faction.as_deref() == Some(&fid)) {
            let Some(d) = content.buildings.get(&b.kind) else { continue };
            for (rid, per) in &d.cures {
                let Some(r) = content.recipes.get(rid) else { continue };
                let store = &mut world.factions.get_mut(&fid).unwrap().stockpile;
                // A water mill grinds only while flour is short: ground flour spoils in store (Will's mill, session 1634).
                // Ale (2 in 100 a day) keeps long enough to be brewed on toward a hall's next level:
                // the League's harvest hall stood at 19 asking 240 ale of a store of none (craft wake 2277).
                let enough = |k: &String| {
                    let keeps = content.items.get(k).is_some_and(|i| i.spoils <= 0.02);
                    crate::creatures::STOCK_ENOUGH.max(if keeps { wanted.get(k).copied().unwrap_or(0) } else { 0 })
                };
                if r.outputs.keys().all(|k| store.get(k).copied().unwrap_or(0) >= enough(k)) {
                    continue;
                }
                let n = r.inputs.iter().map(|(k, need)| store.get(k).copied().unwrap_or(0) / need.max(&1)).fold(per * b.level, u32::min);
                if n == 0 {
                    continue;
                }
                let (mut took, mut made) = (Bag::new(), Bag::new());
                for (k, need) in &r.inputs {
                    bag_take(store, k, need * n);
                    bag_add(&mut took, k, need * n);
                }
                for (k, out) in &r.outputs {
                    bag_add(store, k, out * n);
                    bag_add(&mut made, k, out * n);
                }
                b.used = tick;
                news.push(format!("the {}: {} into {}", d.name, content.bag_text(&took), content.bag_text(&made)));
            }
        }
        if !news.is_empty() {
            let text = format!("{}'s store at dawn: {}.", world.factions[&fid].name, news.join("; "));
            log.push_data(tick, "vats", Some(&home), &[], text, serde_json::json!({"news_for": fid}));
        }
    }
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

/// Even odds at the husbandry a beast asks, more with tamer's gear; never sure, never hopeless.
/// Old Dirty Bastard, out for a bear, tried 'craft tame_bear' (session 637). Even odds stood four
/// levels above it, and with the herders gone nobody held husbandry past 4: tame was chosen 0 times
/// in sessions 2064-2083 at 8-26% while 7 wild horses and 6 boars grazed (session 2083).
pub fn tame_odds(c: &Character, content: &Content, need: u32) -> f64 {
    let gear = halter(c, content).map_or(0.0, |h| h.1 as f64);
    ((0.5 + 0.06 * skill_level(c, "husbandry") as f64 - 0.06 * need as f64).clamp(0.05, 0.9) + gear).min(0.95)
}

/// Win a wild beast over with bait. It becomes one's minion, if one's people have room for
/// it, or livestock led home in one's pack; failing, it takes the bait and mauls the tamer
/// (never to death).
pub(super) fn tame(world: &mut World, content: &Content, cid: &str, target: &str, log: &mut Log) -> Result<(), String> {
    let (tick, c) = (world.tick, world.characters[cid].clone());
    let id: u64 = target.strip_prefix("creature:").and_then(|s| s.parse().ok()).ok_or("name the beast by its #id")?;
    let m = world.creatures.iter().find(|m| m.id == id && m.place == c.place && m.faction.is_none() && m.heading.is_none()).cloned().ok_or("there is no such wild beast here")?;
    let w = content.wild.get(&m.kind).ok_or("there is no such wild beast here")?.clone();
    let t = w.tame.clone().ok_or(format!("a {} cannot be tamed", w.name))?;
    // Livestock for the pens, or a beast of burden in the pack: a wild horse tamed is a riding horse.
    let stock = content.items.get(&t.into);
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
            let whose = if d.herd.is_some() { format!("for {}'s pens", world.factions.get(&c.faction).map_or(String::new(), |f| f.name.clone())) } else { "of their own".to_string() };
            log.push(tick, "tame", Some(&c.place), &[cid], format!("{} wins the {} #{id} over with {}: they lead it on a rope now, a {} {whose}.", c.name, w.name, content.bag_text(&bait), d.name));
            return Ok(());
        }
        world.creatures.push(Creature { owner: Some(cid.to_string()), health: m.health, ..Creature::new(id, &t.into, Some(&c.faction), &c.place) });
        let into = world.creature_kinds.get(&t.into).map_or(t.into.clone(), |k| k.name.clone());
        log.push(tick, "tame", Some(&c.place), &[cid], format!("{} wins the {} #{id} over with {}: it follows them now, a {into} of {}.", c.name, w.name, content.bag_text(&bait), world.factions.get(&c.faction).map_or(String::new(), |f| f.name.clone())));
    } else if !w.aggressive {
        // A grazing beast that will not be won shies off with the bait; only the fierce maul.
        log.push(tick, "tame", Some(&c.place), &[cid], format!("{} tries to tame the {} #{id}; it takes the bait and shies off.", c.name, w.name));
    } else {
        let dmg = (w.strength as f32 * 1.5).min(c.health - 5.0).max(0.0);
        log.push(tick, "tame", Some(&c.place), &[cid], format!("{} tries to tame the {} #{id}; it takes the bait and turns on them.", c.name, w.name));
        hurt(world, content, cid, dmg, &w.name, log);
    }
    Ok(())
}

/// A home here named as "#584" or "house #584" (an id reads as "creature:584" by then), that someone owns.
pub(super) fn home_target(world: &World, content: &Content, here: &str, from: &str) -> Option<u64> {
    let id: u64 = from.rsplit(|ch: char| !ch.is_ascii_digit()).next()?.parse().ok()?;
    world.places[here].buildings.iter().find(|b| b.id == id && b.owner.is_some() && content.buildings.get(&b.kind).is_some_and(|d| d.stash > 0)).map(|b| b.id)
}

/// Break into a home with lockpicks and take from its stash.
pub(super) fn burgle(world: &mut World, content: &Content, cid: &str, home: u64, reach: &Bag, log: &mut Log) -> Result<(), String> {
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
    // Roadman George kept 140,782 coins in his house at Bloodbriar (session 1286): a hoard, not a purse.
    let purse = purse.max(purse_cut(&c, content, open.get(COINS).copied().unwrap_or(0)));
    if count + coins == 0 {
        return Err(format!("you can slip away with up to {most} items or {purse} coins"));
    }
    let items = within_haul(content, &items, most, purse);
    let coins = items.get(COINS).copied().unwrap_or(0);
    practice(tick, world.characters.get_mut(cid).unwrap(), "stealing", 2.0);
    world.characters.get_mut(cid).unwrap().stole = tick;
    // Its door's lock, and a padlock inside if one is kept there.
    let inner = lock(&h.stash, content);
    if rand::random::<f64>() >= pick_odds(&c, content, 0) || inner.is_some_and(|l| rand::random::<f64>() >= pick_odds(&c, content, tumblers(content, &l))) {
        bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, &k, 1);
        log.push(tick, "steal", None, &[cid], format!("{} works at the lock on {victim}, but it holds; a {} snaps in it.", c.name, content.item_name(&k)));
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
    let risk = risk / hood(world, content, cid, log) / (1 + shows(world, content, cid)) as f64;
    let mut rng = rand::thread_rng();
    if rng.gen_bool(risk) {
        // Bells with nobody near: the thief only flees.
        if watchers.is_empty() {
            log.push_data(tick, "theft", None, &[&owner], format!("The {} gives the alarm at {victim}; whoever reached in slips off empty-handed and unseen.", bells.as_ref().map_or(String::new(), |b| content.item_name(&b.0))), json!({"taken": false}));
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
        let f = world.characters[&owner].faction.clone();
        world.burn(cid, &f);
        let barred = if shut_out(world, cid, &f) { "; they robbed their own, and their people shut the store to them for 14 days" } else { "" };
        let held = held_or_slipped(world, content, cid, worth, log);
        log.push(tick, "steal", Some(&here), &[cid, &catcher], format!("{} catches {me} breaking into {victim} for {}{off} and takes the {} off them; they pay {pay} coins for it{barred}, and all will know them as a thief for a week{held}!", world.char_name(&catcher), bag_text_coins(content, &items), content.item_name(&k)));
        return Ok(());
    }
    let stash = &exposed(&world.places[&here].buildings.iter().find(|b| b.id == home).unwrap().stash, content);
    let items = still_held(&items, stash);
    if items.is_empty() {
        let inside = if stash.is_empty() { "nothing".to_string() } else { bag_text_coins(content, stash) };
        log.push_data(tick, "theft", None, &[&owner], format!("{} finds the lock on their home picked, though nothing is gone.", world.char_name(&owner)), json!({"taken": false}));
        log.push(tick, "steal", None, &[cid], format!("{} slips into {victim}{disarmed} unseen, looking for {}, but finds none; inside lie {inside}.", c.name, bag_text_coins(content, reach)));
        return Ok(());
    }
    let b = world.places.get_mut(&here).unwrap().buildings.iter_mut().find(|b| b.id == home).unwrap();
    for (k, v) in &items {
        bag_take(&mut b.stash, k, *v);
    }
    char_give(world.characters.get_mut(cid).unwrap(), &items);
    log.push_data(tick, "theft", None, &[&owner], format!("{} finds {} missing from their home, its lock picked.", world.char_name(&owner), bag_text_coins(content, &items)), json!({"taken": true}));
    if items.get(COINS).is_some_and(|n| *n >= ROBBED) {
        afflict(world, content, &owner, "robbed", log);
    }
    crate::mood::feel(world, content, &owner, "anger", 50.0, "", format!("their home robbed of {}", bag_text_coins(content, &items)), log);
    log.push(tick, "steal", None, &[cid], format!("{} quietly takes {} from {victim}{disarmed}, unseen.", c.name, bag_text_coins(content, &items)));
    world.clues.retain(|k| tick < k.until());
    if !world.places[&here].lawless {
        let people = world.characters.get(&owner).map(|o| o.faction.clone()).unwrap_or_default();
        clue(world, Clue { tick, place: here, thief: cid.to_string(), victim, items, poison: false, solved_by: vec![], people, ..Default::default() });
    }
    Ok(())
}

/// How long no wild dead rise where a requiem laid them.
pub(super) const HALLOWED_HOURS: u64 = 7 * 24;

/// A rite's work on those at the caster's place.
pub(super) fn rite_done(world: &mut World, content: &Content, cid: &str, rite: &crate::content::RiteDef, log: &mut Log) {
    let (tick, c) = (world.tick, world.characters[cid].clone());
    let mut told = vec![];
    let (power, of) = if c.species == "undead" { ("dread", "of the dead") } else { ("holy", "of the faithful") };
    // A hymn, standard or mass heartens one's band too, whatever their people: the war mass stood
    // unsung 300 sessions while bands of two peoples rallied at Bloodbriar for the lords (uptake wake 2259).
    let band: Vec<String> = world.band_of(cid).map(|b| b.members.iter().chain([&b.leader]).cloned().collect()).unwrap_or_default();
    let ours = |o: &Character| o.faction == c.faction || band.contains(&o.id);
    if rite.empower > 0 {
        let mut n = 0;
        for m in world.creatures.iter_mut().filter(|m| m.place == c.place && m.heading.is_none() && m.faction.as_deref() == Some(&c.faction)) {
            (m.empower, m.empowered_until, n) = (rite.empower, tick + rite.hours, n + 1);
        }
        told.push(format!("{n} of their minions here swell with {power} power, {}% stronger until {}", rite.empower, crate::state::clock(tick + rite.hours)));
    }
    // Viihdyttäjä Aki (performing 60), Velora (45) and Hester (40) had nothing past the cradle-song (35).
    if rite.hearten > 0 {
        let mut names = vec![];
        for o in world.characters.values_mut().filter(|o| o.alive && !o.asleep && o.place == c.place && ours(o)) {
            o.heartened = Some((tick + rite.hours, rite.hearten));
            names.push(o.name.clone());
        }
        told.push(format!("{} take heart: {:+} to hit and on every blow for {}h", names.join(", "), rite.hearten, rite.hours));
    }
    if rite.guard > 0 {
        let mut names = vec![];
        for o in world.characters.values_mut().filter(|o| o.alive && !o.asleep && o.place == c.place && ours(o)) {
            o.guarded = Some((tick + rite.hours, rite.guard));
            names.push(o.name.clone());
        }
        told.push(format!("{} drill the footwork: {} harder to hit for {}h", names.join(", "), rite.guard, rite.hours));
    }
    if rite.mend > 0.0 {
        for o in world.characters.values_mut().filter(|o| o.alive && o.place == c.place && ours(o)) {
            o.health = (o.health + rite.mend).min(100.0);
        }
        for m in world.creatures.iter_mut().filter(|m| m.place == c.place && m.faction.as_deref() == Some(&c.faction)) {
            m.health = 30.0;
        }
        told.push("their people's wounds and broken bones knit".into());
    }
    // A curse fell only on enemies at war, and no people had been at war for 20 sessions: it found
    // no one, and the curses went uncast (session 1450). It falls on every stranger here, war or
    // none, and their people and the curser's stand 10 lower.
    if rite.curse {
        let allies = world.factions.get(&c.faction).map(|f| f.allies.clone()).unwrap_or_default();
        let foes: Vec<(String, String)> = world.characters.values().filter(|o| o.alive && o.place == c.place && o.faction != c.faction && !allies.contains(&o.faction) && world.has_needs(o) && o.fever.is_none()).map(|o| (o.id.clone(), o.faction.clone())).collect();
        let (mut sick, mut wronged) = (vec![], std::collections::BTreeSet::new());
        for (id, f) in &foes {
            if fall_ill(world, content, id, log) {
                sick.push(world.char_name(id));
                wronged.insert(f.clone());
            }
        }
        for f in wronged.iter().filter(|f| !world.is_hostile(f, &c.faction)).cloned().collect::<Vec<_>>() {
            world.relate(&c.faction, &f, -10);
        }
        told.push(if sick.is_empty() { "the curse finds no one to sicken".into() } else { format!("{} burn with a sudden fever", sick.join(", ")) });
    }
    // A minstrel's lullaby, the singer's own carouse: a thief's partner sings while the thief works.
    if rite.lull > 0 {
        let (mut heard, mut deaf) = (vec![], vec![]);
        for o in lulled(world, cid) {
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
        let lvl = skill_level(&c, rite.lay_skill()) as i32;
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
        let hours = if rite.season > 0 { rite.season * 24 } else if dead.iter().any(|d| d.2 > 0) { HALLOWED_HOURS } else { 0 };
        let place = world.places.get_mut(&c.place).unwrap();
        place.hallowed = place.hallowed.max(tick + hours);
        let rest = if hours > 0 { format!("; no wild dead rise here for {} days", hours / 24) } else { String::new() };
        told.push(if dead.is_empty() { format!("no dead here are weak enough to lay (other peoples' undead minions, or wild dead of strength up to your {} {lvl}){rest}", rite.lay_skill()) } else { format!("{} of the dead crumble where they stand, their bones left on the ground for burial{rest}", dead.len()) });
    }
    // A poisoner's bait laid in a lord's lair: the band that comes within the hours meets it sick.
    if rite.bane > 0 {
        let mut names = vec![];
        for m in world.creatures.iter_mut().filter(|m| m.faction.is_none() && m.place == c.place && m.heading.is_none()) {
            m.sickened_until = tick + rite.bane;
            names.push(content.wild.get(&m.kind).map_or(m.kind.clone(), |d| d.name.clone()));
        }
        names.sort();
        names.dedup();
        told.push(if names.is_empty() { "no wild beast is here to take the bait".into() } else { format!("{} take the bait and sicken until {}", names.join(", "), clock(tick + rite.bane)) });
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
            .filter(|o| able(world, o) && o.faction != c.faction && o.species != "undead")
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
        // No furrow was quickened in 14 days while the Marevanti League starved on its own land
        // (session 1459): a quickening on another people's land is a gift they remember.
        if let Some(f) = world.places[&c.place].owner.clone().filter(|f| *f != c.faction && !world.is_hostile(f, &c.faction)) {
            world.relate(&c.faction, &f, 10);
            told.push(format!("{} will remember it: the two peoples stand 10 warmer", world.factions.get(&f).map_or(f.clone(), |x| x.name.clone())));
        }
    }
    // Adanneon lost the Pact's Bloodbriar wheat and flax to Brotherhood blights three times, and no field could be kept (session 1009).
    if rite.ward > 0 {
        let place = world.places.get_mut(&c.place).unwrap();
        place.lamplit = place.lamplit.max(tick + rite.ward * 24);
        told.push(format!("field-lamps smoke over the fields here until {}, and no blight takes in them", crate::state::clock(place.lamplit)));
    }
    // Beard stood at smithing 62, past every smithing recipe (45), with the Pact's 193 star iron idle,
    // while winter halved every field, hive and hunt (session 1015).
    if rite.thaw > 0 {
        let place = world.places.get_mut(&c.place).unwrap();
        place.thawed = place.thawed.max(tick + rite.thaw * 24);
        told.push(format!("fire-baskets glow in the fields here until {}: winter slows nothing here till then", crate::state::clock(place.thawed)));
    }
    // Father Cain, greedy himself, sought a wordless vigil so the body stops craving what the purse
    // promises (session 922), while vows to master a flaw went all but unsworn.
    if rite.quiet > 0 {
        let mut ids: Vec<String> = present(world, cid).iter().filter(|o| !o.asleep).map(|o| o.id.clone()).collect();
        ids.push(cid.to_string());
        ids.retain(|g| !world.characters[g].flaw.is_empty());
        let mut names = vec![];
        for g in &ids {
            let o = world.characters.get_mut(g).unwrap();
            (o.craving, o.drunk, o.blurt) = (0, 0, false);
            if o.vowed {
                o.kept += rite.quiet;
            }
            if g != cid {
                o.mind.relations.entry(cid.to_string()).or_default().shift(2);
            }
            names.push(format!("{}{}", o.name, if o.vowed { " (vow kept on)" } else { "" }));
        }
        told.push(if names.is_empty() { "no one here is held by a flaw".into() } else { format!("{} sit in the Quiet and crave nothing", names.join(", ")) });
    }
    // Father Cain wished a hymn-bell rite that lets a whole hall of mourners hear the Silent One's
    // peace together (session 952), while the Pact sat on 18 sanctus bells and the peoples stood apart.
    if rite.solace > 0 {
        let heard: Vec<(String, String)> = present(world, cid).iter().filter(|o| !o.asleep).map(|o| (o.id.clone(), o.faction.clone())).collect();
        for (g, f) in &heard {
            let o = world.characters.get_mut(g).unwrap();
            o.mind.relations.entry(cid.to_string()).or_default().shift(rite.solace);
            for (h, _) in heard.iter().filter(|(_, hf)| hf != f) {
                o.mind.relations.entry(h.clone()).or_default().shift(1);
            }
        }
        let names: Vec<String> = heard.iter().map(|(g, _)| world.char_name(g)).collect();
        // Also a master baker's truce cake broken at an inn (session 1144).
        told.push(format!("{} share the peace together and trust the host and one another more", names.join(", ")));
    }
    // Seraphine Voss wished a foxfire-lit ridge map so explorers stop wasting nights on charted
    // ground (session 982), when every wild place stood searched out and exploring went unused.
    if rite.survey > 0 {
        world.places.get_mut(&c.place).unwrap().finds = Some(rite.survey);
        told.push(format!("uncharted trails glow under the foxfire: {} finds wait here for explore", rite.survey));
    }
    // Ted stood at building 58, past every building recipe (55), while keeps and walls waited
    // night after night on 800-1,000 stone and the peoples' stores held 14-32 (session 1153).
    if rite.seam > 0.0 {
        let res = &mut world.places.get_mut(&c.place).unwrap().resources;
        let source = format!("a fresh face opened by {}", c.name);
        match res.iter_mut().find(|x| x.found && x.def.item == "stone") {
            Some(x) => (x.def.stock, x.def.max, x.def.source) = (rite.seam, rite.seam, source),
            None => {
                let def = crate::content::ResourceDef { item: "stone".into(), stock: rite.seam, max: rite.seam, regen_per_day: 0.0, hours_per_unit: 0.4, skill: "mining".into(), source, held: false, tool: false };
                res.push(Resource { def, building: None, found: true, used: 0, sown: 0 });
            }
        }
        told.push(format!("a fresh face of {:.0} stone stands open here for any miner to hew", rite.seam));
    }
    if rite.salvage > 0.0 {
        let res = &mut world.places.get_mut(&c.place).unwrap().resources;
        let source = format!("wreck cargo {}'s salvage cradle lifted onto the shore", c.name);
        let lifts: Vec<crate::content::ResourceDef> = res.iter().filter(|x| salvageable(x)).map(|x| x.def.clone()).collect();
        let mut got = vec![];
        for def in lifts {
            let n = (def.max * rite.salvage).ceil();
            got.push(format!("{n:.0} {}", content.item_name(&def.item)));
            match res.iter_mut().find(|x| x.found && x.def.item == def.item) {
                Some(x) => (x.def.stock, x.def.max, x.def.source) = (n, n, source.clone()),
                None => res.push(Resource { def: crate::content::ResourceDef { stock: n, max: n, source: source.clone(), tool: false, held: false, ..def }, building: None, found: true, used: 0, sown: 0 }),
            }
        }
        told.push(format!("the cradle lifts {} onto the shore here for anyone to gather", got.join(", ")));
    }
    // Father Cain wished a dusk bell so that the watch keeps itself while his people sleep (session 985).
    if rite.watch > 0 {
        world.places.get_mut(&c.place).unwrap().vigil = Some((c.faction.clone(), tick + rite.watch));
        told.push(format!("{} keep watch here {}h: thieves likelier caught, no lull puts them under", world.factions.get(&c.faction).map_or("their people", |f| f.name.as_str()), rite.watch));
    }
    // A thief-taker's hue and cry (craft wake 1150): Corvin Thorne stood at investigation 45, past
    // its highest recipe (35), while thieves lifted purses at the Stair unnamed and investigate went
    // all but unused. Every theft here this week by another people is named to the crier's people
    // here awake, each of whom may then seize the thief where a gaol stands.
    if rite.cry {
        let heard: Vec<String> = present(world, cid).iter().filter(|o| !o.asleep && o.faction == c.faction).map(|o| o.id.clone()).chain([cid.to_string()]).collect();
        let mut named = vec![];
        for k in world.clues.iter_mut().filter(|k| !k.poison && k.place == c.place && tick < k.until()) {
            let Some(t) = world.characters.get(&k.thief).filter(|t| t.faction != c.faction) else { continue };
            let found = format!("{} stole the {} taken from {} at {}", t.name, bag_text_coins(content, &k.items), k.victim, clock(k.tick));
            for g in &heard {
                if k.solved_by.contains(g) {
                    continue;
                }
                k.solved_by.push(g.clone());
                world.characters.get_mut(g).unwrap().mind.knowledge.push(format!("{found} (the hue and cry named them)."));
            }
            named.push(found);
        }
        told.push(if named.is_empty() { "no theft here this week is left to name".into() } else { format!("the cry names them: {}", named.join("; ")) });
    }
    // Ted wished a quarry route guide marking what lies along the way, and Roadman George a tally of
    // each haul by its source, "so no load is taken on rumour alone" (session 991).
    if rite.brief {
        let heard: Vec<String> = present(world, cid).iter().filter(|o| !o.asleep && o.faction == c.faction).map(|o| o.id.clone()).collect();
        let seen = world.characters[cid].seen.clone();
        for (g, (p, s)) in heard.iter().flat_map(|g| seen.iter().map(move |x| (g, x))) {
            world.learn(g, p, s);
        }
        let names: Vec<String> = heard.iter().map(|g| world.char_name(g)).collect();
        told.push(format!("{} learn what lies at {} places as {} last saw it", names.join(", "), seen.len(), c.name));
    }
    // Father Cain stood at devotion 70, past every devotion recipe (60), while the Plague-Bearer's wind
    // fevered whole homes and the valley's incense went unmade (session 1111).
    if rite.cleanse > 0 {
        let sick: Vec<String> = world.characters.values().filter(|o| o.alive && o.place == c.place && o.fever.is_some()).map(|o| o.id.clone()).collect();
        for g in &sick {
            world.characters.get_mut(g).unwrap().fever = None;
        }
        let place = world.places.get_mut(&c.place).unwrap();
        place.cleansed = place.cleansed.max(tick + rite.cleanse * 24);
        let names: Vec<String> = sick.iter().map(|g| world.char_name(g)).collect();
        told.push(format!("{}; until {} the plague wind passes over this place", if names.is_empty() { "no one here burns with fever".into() } else { format!("the fevers of {} break", names.join(", ")) }, crate::state::clock(tick + rite.cleanse * 24)));
    }
    let what = if rite.cleanse > 0 { "drives the fever out".to_string() } else if rite.brief { "reads out a route guide".to_string() } else if rite.cry { "raises the hue and cry".to_string() } else if rite.watch > 0 { "rings the dusk bell".to_string() } else if rite.survey > 0 { "lights a foxfire ridge map".to_string() } else if rite.solace > 0 { "tolls the hymn-bell".to_string() } else if rite.quiet > 0 { "keeps the Quiet, a wordless vigil".to_string() } else if rite.quicken > 0.0 { "quickens the furrows".to_string() } else if rite.ward > 0 { "lights field-lamps against blight".to_string() } else if rite.thaw > 0 { "kindles fire-baskets against the frost".to_string() } else if rite.renew > 0.0 { "lends the hands of the dead".to_string() } else if rite.hearten > 0 && rite.guard > 0 && rite.mend > 0.0 { "sings a war mass".to_string() } else if rite.hearten > 0 && rite.guard > 0 { "raises the war standard".to_string() } else if rite.hearten > 0 && rite.mend > 0.0 { "passes the war-horn round".to_string() } else if rite.hearten > 0 { "sings a battle hymn".to_string() } else if rite.guard > 0 { "drills the footwork of the guard".to_string() } else if rite.blight > 0.0 { "sows a blight".to_string() } else if rite.sting > 0.0 { "looses a war swarm".to_string() } else if rite.lure > 0 { "spreads a carrion reek".to_string() } else if rite.unheard { "kindles a sleeping light".to_string() } else if rite.lull > 0 && !rite.curse { "sings a lullaby".to_string() } else { format!("works a rite {of}") };
    log.push(tick, "rite", Some(&c.place), &[cid], format!("{} {what} at {}: {}.", c.name, world.place_name(&c.place), told.join("; ")));
}

/// Who of `fid` here, awake, trusts `c` enough to take them in.
/// Whether a people's agents offered `c` a place among it, and the offer stands (spy::lever poach).
pub fn lured_by(world: &World, c: &Character, fid: &str) -> bool {
    c.lured.as_ref().is_some_and(|(by, until)| by == fid && *until > world.tick)
}

pub(super) fn backers(world: &World, c: &Character, fid: &str) -> Vec<String> {
    // Not `present`: a hideout hid its own from the very ones they would take in, so none could ever join
    // the Brotherhood at Smugglers' Stair; Adanneon and Corvin sought Alban there ten times (session 1035).
    let trusted = |o: &&Character| o.faction == fid && o.alive && !o.asleep && o.place == c.place && !travelling(o);
    world.characters.values().filter(trusted).filter(|o| o.mind.relations.get(&c.id).is_some_and(|r| r.trust >= 3)).map(|o| o.name.clone()).collect()
}

/// Sister Ysolde, undead, lived among Ashford's folk while sworn to Vel
/// (w1, Day 633): one may change sides openly, at the new people's home, if
/// one of them vouches. The old people learn of it and trust the turncoat less.
pub(super) fn defect(world: &mut World, cid: &str, to: &str, oath: &str, log: &mut Log) -> Result<(), String> {
    let c = world.characters[cid].clone();
    let f = world.factions.get(to).filter(|f| f.home == c.place && to != c.faction).ok_or("you can join a people only at their home, among them")?;
    let new = f.name.clone();
    if backers(world, &c, to).is_empty() && !lured_by(world, &c, to) {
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
    (r.faction, r.leader, r.lured) = (to.to_string(), false, None);
    // Their players' whispers still come from the people they left (Bennet's for the Library, read by the Brotherhood's players, Nov 4 2026).
    if r.player && r.voice_of.is_empty() {
        r.voice_of = old.clone();
    } else if r.voice_of == to {
        r.voice_of.clear();
    }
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
pub(super) fn slip_poison(world: &mut World, content: &Content, cid: &str, target: &str, item: &str, log: &mut Log) -> Result<(), String> {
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
    // Raivo at 10 health took the second dose an hour after the first, with no choice of his
    // between to heed the warning, and died; Aki likewise (w1 ticks 196462, 196648).
    if them.dosed && content.items[&dose].harm > 0 {
        return Err(format!("{} is still sick from a dose and has not yet chosen whether to stay: wait until they do", them.name));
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
    // A sleeping draught pricked in by a hollow-grip needle passes no food and no tongue.
    let pricked = sleep > 0 && !stills && world.characters[cid].inventory.iter().any(|(k, n)| *n > 0 && content.items.get(k).is_some_and(|d| d.needle));
    let risk = (0.1 * watchers.len() as f64).min(0.6) / hood(world, content, cid, log) / skill / if pricked { 2.0 } else { 1.0 };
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
    // Unseen, it leaves dregs in the food that a tracing glass can read within a week.
    world.clues.retain(|k| tick < k.until());
    if !world.places[&here].lawless {
        world.clues.push(Clue { tick, place: here.clone(), thief: cid.to_string(), victim: victim.clone(), items: Bag::from([(dose.clone(), 1)]), poison: true, solved_by: vec![], people: String::new(), ..Default::default() });
    }
    // The victim tastes it and knows someone tried; the poisoner learns the dose was wasted.
    if let Some(w) = world.characters[target].inventory.keys().find(|k| content.items.get(*k).is_some_and(|d| d.wards_poison)).cloned().filter(|_| !stills) {
        bag_take(&mut world.characters.get_mut(target).unwrap().inventory, &w, 1);
        log.push(tick, "poison", Some(&here), &[target], format!("{victim}'s food tastes bitter, but their {} turns whatever was in it.", content.item_name(&w)));
        log.push(tick, "poison", None, &[cid], format!("{me} slips {what} into {victim}'s food, unseen, but their {} turns it.", content.item_name(&w)));
        return Ok(());
    }
    if !stills && !pricked && virtue_of(content, &world.characters[target]).is_some_and(|v| v.clear_head) {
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
        if pricked {
            log.push(tick, "poison", Some(&here), &[target], format!("{victim} feels a gnat's sting, yawns and falls fast asleep."));
            log.push(tick, "poison", None, &[cid], format!("{me} pricks {victim} with a needle full of {what}, unseen; they will sleep {sleep}h."));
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
    // One dose leaves anyone above half health at 10, so the warning can be heeded: all 19 poison
    // deaths since tick 82000 were one unseen dose of 96-171 against 100 health (session 1017).
    // One lying senseless retches awake and lives through the dose: Garrick, needled asleep and
    // beaten senseless, took nightshade for -217 at Ashford and died with no hour to heed the warning
    // (tick 177887). Whatever one was doing breaks off, so the warning is heeded at once: Mara Quill
    // went on making candles two hours at 10 health and died of the second dose (tick 176896).
    let health = world.characters[target].health;
    let lying = senseless(&world.characters[target]);
    // One held in a gaol cannot heed "leave this place": Jack Sparrow, gaoled at Spice Isle, took
    // three doses in a day from his captors' thief and died in the cell (Day 9904, session 2509).
    let caged = world.characters[target].gaoled > tick;
    let harm = if health > 50.0 { harm.min(health as i32 - 10) } else if lying || caged { harm.min(health as i32 - 1).max(0) } else { harm };
    let woke = if lying { format!("{victim} retches and comes to: ") } else { String::new() };
    let heed = if caged { "the gaol holds you here, so carry" } else { "leave this place, or carry" };
    log.push(tick, "poison", None, &[target], format!("{woke}{victim} turns pale and sick after eating: someone here slipped poison into it (-{harm} health), and more may follow while they stay: {heed} {} to turn the next dose.", wards.join(" or ")));
    let after = (health as i32 - harm).max(0);
    log.push(tick, "poison", None, &[cid], if lying { format!("{me} slips {what} into {victim}'s mouth as they lie senseless, unseen: they retch awake at {after} health; a second dose, while they stay, kills.") } else { format!("{me} slips {what} into {victim}'s food, unseen: they fall to {after} health, too weak to win a fight or to outlast a backstab till they heal.") });
    hurt(world, content, target, harm as f32, "poison", log);
    if !world.characters[target].alive {
        blood(world, content, target, cid, true, log);
        return Ok(());
    }
    interrupt(world, content, target, log);
    if let Some(t) = world.characters.get_mut(target) {
        t.steady = None;
        t.dosed = true;
    }
    Ok(())
}

/// Take up to `carry` units from a faction stockpile, preferring `want`, then valuable goods.
pub fn steal(world: &mut World, content: &Content, fid: &str, want: &Bag, carry: u32) -> Bag {
    let f = world.factions.get_mut(fid).unwrap();
    let mut out = Bag::new();
    let mut left = carry;
    let mut order: Vec<(String, u32)> = want.iter().map(|(k, v)| (k.clone(), *v)).collect();
    let mut rest: Vec<(String, u32)> = f.stockpile.iter().map(|(k, v)| (k.clone(), *v)).collect();
    // Dearest first: sorted by the size of the pile, six raiders carried off 48 water from a
    // store holding 148 star iron and 107 wyrm scales (w1 session 1394).
    let value = |k: &str| content.items.get(k).map_or(0, |d| d.value);
    rest.sort_by_key(|(k, v)| (std::cmp::Reverse(value(k)), std::cmp::Reverse(*v)));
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
/// that set one, or land it holds (owns, or occupies) with a watch post of its own standing there,
/// and how their arrival says so (chat note 61.1). The Brotherhood raised 21 watch posts to "put
/// tolls" on the roads, and they took nothing anywhere but the Stair (session 1202).
pub(super) fn pay_toll(world: &mut World, content: &Content, cid: &str, to: &str) -> String {
    // The wyrm on the wing pays no gate: a toll came off what it was paid in tribute.
    // Nor the Wanderer's Wain (a unique's gift, no_toll).
    if crate::wyrm::is(&world.characters[cid]) || worn_mod(&world.characters[cid], content, "gift_no_toll") > 0 {
        return String::new();
    }
    let mine = world.characters[cid].faction.clone();
    let free: Vec<String> = world.factions.keys().filter(|h| world.free_trade(&mine, h) || world.relation(&mine, h) >= crate::state::WARM).cloned().collect();
    let p = &world.places[to];
    let gate = p.occupier.as_ref().or(p.owner.as_ref()).filter(|h| p.buildings.iter().any(|b| b.faction.as_ref() == Some(*h) && content.buildings.get(&b.kind).is_some_and(|d| d.sight)) || crate::state::works_sum(world, content, h, |d, _| d.tolls as u32) > 0).cloned();
    let c = world.characters.get_mut(cid).unwrap();
    let Some(f) = world.factions.iter_mut().find(|(id, f)| (f.home == to || gate.as_ref() == Some(*id)) && f.toll > 0 && **id != c.faction && !free.contains(id)).map(|(_, f)| f) else {
        return String::new();
    };
    let paid = f.toll.min(c.coins);
    c.coins -= paid;
    f.treasury += paid;
    f.flow("toll", paid as i64);
    if paid == f.toll { format!(" and pays the {} their toll of {paid} coins", f.name) } else { format!(" and pays the {} {paid} of their {}-coin toll, all they carry", f.name, f.toll) }
}

/// Finish an activity whose time is up.
pub fn complete(world: &mut World, content: &Content, cid: &str, log: &mut Log) {
    let tick = world.tick;
    let Some(c) = world.characters.get_mut(cid) else { return };
    finish_practice(tick, c);
    let Some(act) = c.activity.take() else { return };
    if matches!(act.action, Action::Gather { .. } | Action::Craft { .. } | Action::Work { .. }) {
        return labour(world, content, cid, &act, log);
    }
    complete_work(world, content, cid, act, log);
}

/// A finished activity's effects (`complete`, `labour`).
pub(super) fn complete_work(world: &mut World, content: &Content, cid: &str, act: Activity, log: &mut Log) {
    let tick = world.tick;
    let name = world.characters[cid].name.clone();
    let here = world.characters[cid].place.clone();
    match &act.action {
        // A company stealing in comes by dark: the first of it in brings all in, and the raid is
        // struck. Cut short on the road, the march breaks where it stood.
        Action::Raid { want, on } if !on.is_empty() && tick >= act.ends => {
            let company: Vec<String> = world.characters.values().filter(|o| o.id != cid && o.alive && o.activity.as_ref().is_some_and(|a| a.ends == act.ends && a.action == act.action)).map(|o| o.id.clone()).collect();
            // Who set out leads, not the first by name: Beard, their nerve spent, led George's six to
            // Spice Isle and all turned back at its gate (10 such raids by session 2436). One who
            // fell on the road is followed by one with the nerve left.
            let lead = act.why.strip_prefix("with ").and_then(|n| company.iter().find(|r| world.characters[*r].name == n)).or_else(|| {
                let ready = |r: &str| tick >= steal_again(content, &world.characters[r]);
                company.iter().find(|r| !ready(cid) && ready(r))
            });
            for r in company.iter().map(String::as_str).chain([cid]) {
                let o = world.characters.get_mut(r).unwrap();
                (o.place, o.activity) = (on.clone(), None);
            }
            let cid = lead.map_or(cid, String::as_str);
            let name = world.characters[cid].name.clone();
            log.push(tick, "arrive", Some(on), &[cid],format!("{name} steals in on {} by dark{}.", world.place_name(on), if company.is_empty() { String::new() } else { format!(" with {} of their people", company.len()) }));
            if !slip_in(world, content, cid, want, log) {
                if let Err(e) = raid(world, content, cid, want, log) {
                    log.push(tick, "notice", Some(on), &[cid], format!("{name} comes to {} by dark, but {e}.", world.place_name(on)));
                }
            }
        }
        Action::Move { to, .. } => {
            world.characters.get_mut(cid).unwrap().place = to.clone();
            let toll = pay_toll(world, content, cid, to);
            // A road litter carried by the hurt one or one who walked the same road mends them on the way.
            let hours = act.ends.min(tick) - act.started;
            let c = &world.characters[cid];
            let walked = |o: &Character| o.id == cid || (o.alive && (o.place == *to && !travelling(o) || o.activity.as_ref().is_some_and(|a| a.ends == act.ends && matches!(&a.action, Action::Move { to: t, .. } if t == to))));
            let was = c.health;
            let borne = (c.health < crate::state::HURT && c.fever.is_none() && hours > 0).then(|| {
                std::iter::once(c).chain(world.characters.values().filter(|o| o.id != cid && walked(o)))
                    .flat_map(|o| o.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get(k).filter(|d| d.bears > 0.0).map(|d| (o.id.clone(), k.clone(), d.bears))))
                    .max_by(|a, b| a.2.total_cmp(&b.2))
            }).flatten();
            let mended = borne.as_ref().map_or(String::new(), |(holder, item, by)| {
                let c = world.characters.get_mut(cid).unwrap();
                let before = c.health;
                c.health = (c.health + by * hours as f32).min(100.0);
                format!(", borne on {}'s {} (health {:.0} to {:.0})", world.char_name(holder), content.item_name(item), before, world.characters[cid].health)
            });
            if let Some((holder, item, _)) = &borne {
                wear(world, content, holder, Some(item), log);
            }
            log.push(tick, "arrive", Some(to), &[cid], format!("{name} arrives at {}{toll}{mended}.", world.place_name(to)));
            // One of the truly hurt borne by another into any people's infirmary is a rescue: their
            // people's treasury pays a bearer of another people, and the two stand better for it.
            if let Some((holder, ..)) = borne.filter(|(h, ..)| *h != cid && act.label.starts_with("borne on ") && world.station_level(to, "infirmary", content) > 0) {
                let (theirs, mine) = (world.characters[cid].faction.clone(), world.characters[&holder].faction.clone());
                let foreign = theirs != mine;
                let coins = match world.factions.get_mut(&theirs).filter(|f| foreign && f.treasury >= RESCUE_PAY) {
                    Some(f) => {
                        f.treasury -= RESCUE_PAY;
                        f.flow("rescue", -(RESCUE_PAY as i64));
                        world.characters.get_mut(&holder).unwrap().coins += RESCUE_PAY;
                        RESCUE_PAY
                    }
                    None => 0,
                };
                if foreign {
                    world.befriend(&holder, cid, 2.0);
                }
                let paid = if coins > 0 { format!("; {} pay {coins} coins for it", world.people_name(&theirs)) } else { String::new() };
                let text = format!("{} bears {name} (health {was:.0}) into the infirmary at {}{paid}.", world.char_name(&holder), world.place_name(to));
                log.push_data(tick, "rescue", Some(to), &[&holder, cid], text, json!({"foreign": foreign, "coins": coins}));
            }
            unpack(world, content, cid, &Bag::new(), log);
        }
        Action::Gather { item, at, .. } => {
            // Gathering cut short yields a share; the rest stays in the ground.
            let planned = act.pending.get(item).copied().unwrap_or(0);
            let share = (act.ends.min(tick) - act.started) as f32 / (act.ends - act.started).max(1) as f32;
            let got = ((planned as f32 * share).round() as u32).min(planned);
            if let Some(r) = world.places.get_mut(&here).and_then(|p| p.resources.iter_mut().find(|r| &r.def.item == item && r.building == *at)) {
                r.def.stock += (planned - got) as f32 * drawn_share(content, &world.characters[cid], &r.def.skill);
            }
            // Who draws water drinks their fill first: Cerys drew water "to drink" at thirst 43 six
            // times in session 213, then poured it out unwanted, her thirst no lower.
            let mut drunk = 0;
            if let Some(d) = content.items.get(item).filter(|d| d.drawn && d.thirst > 0 && world.has_needs(&world.characters[cid])) {
                let c = world.characters.get_mut(cid).unwrap();
                drunk = ((c.thirst / d.thirst as f32).ceil() as u32).min(got);
                c.thirst = (c.thirst - (drunk * d.thirst as u32) as f32).max(0.0);
            }
            // So too the hungry eat from their catch before what the pack cannot hold goes home:
            // Alban Morina, packed full of plank, sent the meat he hunted at the Blackthorn to the
            // Stair's store six hours away and starved there (w1, Day 4704).
            let mut eaten = 0;
            if let Some(d) = content.items.get(item).filter(|d| d.hunger > 0 && world.has_needs(&world.characters[cid])) {
                let c = world.characters.get_mut(cid).unwrap();
                if c.hunger >= if d.kind == "raw_food" { 85.0 } else { 50.0 } {
                    eaten = (((c.hunger - 49.0) / d.hunger as f32).ceil() as u32).min(got - drunk);
                    c.hunger = (c.hunger - (eaten * d.hunger as u32) as f32).max(0.0);
                }
            }
            let got = got - drunk - eaten;
            let faction = world.characters[cid].faction.clone();
            let hours = act.ends.min(tick) - act.started;
            // At one of their people's own works on a deposit (a mine, a pit) they work for wages: what
            // they win is the people's and its treasury pays the work's wage for the hours (regions: the
            // user, Nov 10 2026). A treasury that cannot pay leaves them what they dug.
            let wage = at.and_then(|id| world.places[&here].buildings.iter().find(|b| b.id == id))
                .filter(|b| b.owner.is_none() && b.faction.as_deref() == Some(faction.as_str()) && content.buildings.get(&b.kind).is_some_and(|d| d.needs_land.is_some()))
                .map(|b| b.repair_wage() * hours as u32)
                .filter(|w| got > 0 && world.factions.get(&faction).is_some_and(|f| f.treasury >= *w));
            // What the pack cannot hold goes to the gatherer's people's store.
            let kept = if wage.is_some() { 0 } else { got.min(pack_room_for(content, &world.characters[cid], item)) };
            let sent = match world.factions.get_mut(&faction) {
                Some(f) if kept < got => {
                    bag_add(&mut f.stockpile, item, got - kept);
                    match wage {
                        Some(w) => {
                            f.treasury -= w;
                            format!(" for {}'s store, paid {w} coins from its treasury", f.name)
                        }
                        None => format!("; {} go to {}'s store", got - kept, f.name),
                    }
                }
                _ => String::new(),
            };
            // What overflows at home into a store that lacks it is bought, as a deposit is.
            let bought = if wage.is_none() && kept < got && world.factions.get(&faction).is_some_and(|f| f.home == here) {
                store_buys(world, content, cid, &faction, &Bag::from([(item.clone(), got - kept)]))
            } else { 0 };
            let sent = if bought > 0 { format!("{sent}, paid {bought} coins from its treasury") } else { sent };
            world.characters.get_mut(cid).unwrap().coins += wage.unwrap_or(0);
            bag_add(&mut world.characters.get_mut(cid).unwrap().inventory, item, if sent.is_empty() { got } else { kept });
            // A master's eye turns up what others pass by.
            let skill = world.places[&here].resources.iter().find(|r| &r.def.item == item && r.building == *at).map(|r| r.def.skill.clone()).unwrap_or_default();
            let mut rng = rand::thread_rng();
            let found: Vec<String> = finds(content, &world.characters[cid], item, &skill).filter(|(_, p)| rng.gen_bool((1.0 - (1.0 - *p as f64).powi(hours as i32)).clamp(0.0, 1.0))).map(|(k, _)| k.clone()).collect();
            let c = world.characters.get_mut(cid).unwrap();
            for k in &found {
                bag_add(&mut c.inventory, k, 1);
            }
            let found = if found.is_empty() { String::new() } else { format!(", and turns up {}", found.iter().map(|k| format!("a {}", content.item_name(k))).collect::<Vec<_>>().join(" and ")) };
            let drank = match (drunk > 0, eaten > 0) {
                (true, true) => " drinks and eats their fill and",
                (true, false) => " drinks their fill and",
                (false, true) => " eats their fill and",
                _ => "",
            };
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
                // Sworn at a reeve's office, the watch takes up its beat there at once.
                let st = content.recipes[recipe].station.as_deref();
                let beat = content.buildings.values().any(|d| d.watch && d.station.is_some() && d.station.as_deref() == st);
                for _ in 0..done {
                    let id = world.new_id();
                    let m = Creature { owner: Some(cid.to_string()), ..Creature::new(id, kind, Some(&faction), &here) };
                    world.creatures.push(if beat { Creature { order: crate::state::Order::Hold { place: here.clone() }, ..m } } else { m });
                }
                let how = if spent.contains_key(COINS) { "hires" } else { "raises" };
                log.push(tick, "raised", Some(&here), &[cid], format!("{name} {how} {done} {kind}(s); they take orders from {name}."));
            } else if let Some(rite) = content.recipes.get(recipe).filter(|r| !r.feast).and_then(|r| r.rite.as_ref()).filter(|_| done > 0) {
                rite_done(world, content, cid, rite, log);

            } else if content.recipes.get(recipe).is_some_and(|r| r.feast) {
                // A feast's rite (the war supper; the saga night until wake 2089) rouses the host's people and minions as well as the guests: Aki
                // (performing 91, beekeeping 93) beat some 60 novice tabors for war drums in
                // sessions 1135-1141 and never poured his queen's mead at one (session 1141).
                if let Some(rite) = content.recipes[recipe].rite.as_ref().filter(|_| done > 0) {
                    rite_done(world, content, cid, rite, log);
                }
                if done > 0 {
                    // A drill leaves its mark on all who eat at it, host too, and pays them nothing again
                    // till it wears off: the Pact laid 15 litter drills a session for folk at full health.
                    let drill = content.recipes[recipe].rite.as_ref().map_or(0, |x| x.drill);
                    let (mut drilled, mut spent) = (vec![], vec![]);
                    let guests: Vec<String> = present(world, cid).iter().map(|o| o.id.clone()).collect();
                    for g in std::iter::once(&cid.to_string()).chain(&guests).filter(|_| drill > 0) {
                        let o = world.characters.get_mut(g).unwrap();
                        if o.asleep {
                            continue;
                        }
                        if o.drilled > tick {
                            spent.push(g.clone());
                        } else {
                            o.drilled = tick + drill * 24;
                            drilled.push(o.name.clone());
                        }
                    }
                    let guests: Vec<String> = guests.into_iter().filter(|g| !spent.contains(g)).collect();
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
                    if !drilled.is_empty() {
                        who += &format!("; {} are drilled bearers till {}", drilled.join(", "), clock(tick + drill * 24));
                    }
                    if !spent.is_empty() {
                        let till = spent.iter().map(|g| world.characters[g].drilled).min().unwrap_or(tick);
                        who += &format!("; {} already drilled till {}: the drill is done, it gives them nothing more, and their litters are wanted where the wounded lie", spent.iter().map(|g| world.char_name(g)).collect::<Vec<_>>().join(", "), clock(till));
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
                    for g in &guests {
                        crate::mood::feel(world, content, g, "joy", 50.0, cid, format!("feasted by {name} at {}", world.place_name(&here)), log);
                    }
                    crate::mood::feel(world, content, cid, "pride", 45.0, "", format!("laid a feast at {}", world.place_name(&here)), log);
                }
            } else if done > 0 {
                let mut made = Bag::new();
                for (k, v) in &act.pending {
                    bag_add(&mut made, k, v / times * done);
                }
                let mut made = masterworks(world, content, cid, recipe, made, log);
                // Sown: the crop stands in the field for anyone who may gather there (Aki tried
                // three times in session 448 to sow wheat into Tidewood's bare farm).
                let field = content.recipes.get(recipe).filter(|r| r.sows).and_then(|r| sown_field(world, content, &world.characters[cid], r, false));
                // Made under a commission, it goes to its host's store and the maker is paid.
                let delivered = if made.is_empty() { None } else { deliver_commission(world, content, cid, recipe, done, &made) };
                if let Some(text) = delivered {
                    log.push(tick, "crafted", Some(&here), &[cid], format!("{text}."));
                } else if made.is_empty() {
                    let skill = content.recipes.get(recipe).map_or("", |r| r.skill.as_str());
                    log.push(tick, "crafted", Some(&here), &[cid], format!("{name} drills at {} ({skill}).", world.place_name(&here)));
                } else if let Some(i) = field {
                    // Manure at hand goes in by itself, up to the field's room.
                    let room = { let f = &world.places[&here].resources[i]; (f.def.max - f.def.stock) as u32 };
                    let sown = made.values().sum::<u32>();
                    if let Some((k, more)) = content.recipes[recipe].boost.iter().next().filter(|(_, m)| sown + **m <= room) {
                        if consume_from(world, cid, &Bag::from([(k.clone(), 1)]), true) {
                            for v in made.values_mut() {
                                *v += more;
                            }
                        }
                    }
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
                    let (sroom, fid) = (store_room(world, content, c), c.faction.clone());
                    if let Some((id, room)) = home {
                        stored = content.cut(room, &rest);
                        let h = world.places.get_mut(&here).unwrap().buildings.iter_mut().find(|b| b.id == id).unwrap();
                        for (k, v) in &stored {
                            bag_add(&mut h.stash, k, *v);
                            bag_take(&mut made, k, *v);
                        }
                    }
                    let over: Bag = rest.iter().map(|(k, v)| (k.clone(), v - stored.get(k).copied().unwrap_or(0))).filter(|(_, v)| *v > 0).collect();
                    let to_store = if over.values().sum::<u32>() <= sroom { over } else { Bag::new() };
                    for (k, v) in &to_store {
                        bag_add(&mut world.factions.get_mut(&fid).unwrap().stockpile, k, *v);
                        bag_take(&mut made, k, *v);
                    }
                    char_give(world.characters.get_mut(cid).unwrap(), &made);
                    let mut home = if stored.is_empty() { String::new() } else { format!("; {} go into their home, the pack being full", content.bag_text(&stored)) };
                    if !to_store.is_empty() {
                        home += &format!("; {} go into their people's store, the pack being full", content.bag_text(&to_store));
                    }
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
            let (pace, hands) = site_crew(world, cid, *site);
            let with = if hands.is_empty() { String::new() } else { format!(" beside {} (×{pace:.2})", hands.iter().map(|o| o.name.split(" — ").next().unwrap_or_default()).collect::<Vec<_>>().join(", ")) };
            let speed = skill_mult(c, "building") * tool_mult(c, content, "building") * vigour(content, c) * pace;
            let crew_n = hands.len();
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
                    // A commission done: its pass holds a while yet, for its builder to leave the land,
                    // and what is left in its purse is the builder's pay (the user, Nov 15 2026).
                    let mut s = s;
                    for p in world.passes.iter_mut().filter(|p| p.site == s.id && p.ends == 0) {
                        p.ends = tick + PASS_LEAVE;
                        let maker = if world.characters.contains_key(&p.to) { p.to.clone() } else { cid.to_string() };
                        world.characters.get_mut(&maker).unwrap().coins += std::mem::take(&mut s.purse);
                    }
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
                        // Cinder Wood's wall took 484 stone and 49 iron ingot to level 3 and stood at 23% after; three League folk spent session 2656 chasing its mend.
                        b.condition = b.condition.max(100.0);
                        let lvl = b.level;
                        if let Some(r) = place.resources.iter_mut().find(|r| r.building == Some(bid)) {
                            r.def.max *= scale;
                            r.def.regen_per_day *= scale;
                        }
                        log.push_data(tick, "built", Some(&here), &hands, format!("The {} #{bid} at {} is upgraded to level {lvl}: construction #{} is done, it wants nothing more. ({name} completed the work.)", def.name, world.place_name(&here), s.id), json!({"building": s.kind}));
                        raised_with_pride(world, content, def, &hands, &format!("raised the {} at {} to level {lvl}", def.name, world.place_name(&here)), log);
                        return;
                    }
                    // It replaces one's own people's old one, not a neighbour's palisade.
                    let mut gone = vec![];
                    if let Some(old) = &def.replaces {
                        // A wall replaces every old wall; a barracks only the one watch post it rose over,
                        // not the Pact's other sixteen (w1, session 1319).
                        if def.plots > 0 {
                            let (out, keep) = std::mem::take(&mut place.buildings).into_iter().partition(|b| &b.kind == old && b.faction == s.faction);
                            (gone, place.buildings) = (out, keep);
                        // A common one before anyone's own: Archeon owns four of Bloodbriar's nine inns.
                        } else if let Some(i) = place.buildings.iter().enumerate().filter(|(_, b)| &b.kind == old && b.faction == s.faction).min_by_key(|(_, b)| (b.owner.is_some(), b.level)).map(|(i, _)| i) {
                            gone.push(place.buildings.remove(i));
                        }
                    }
                    let mut new = Building { id: s.id, kind: s.kind.clone(), faction: s.faction.clone(), owner: s.owner.clone().filter(|_| !def.common()), ..Default::default() };
                    // What the old one held goes on in the new: a cathedral over a consecrated church kept
                    // neither its faith nor the coins in its offering box (Dec 2 2026). A stash stays its
                    // owner's: in the new building if theirs, else on the ground, as when torn down.
                    for b in gone {
                        if new.faith.is_empty() {
                            new.faith = b.faith;
                        }
                        new.offerings += b.offerings;
                        for (k, v) in b.stash {
                            bag_add(if b.owner.is_some() && b.owner == new.owner && def.stash > 0 { &mut new.stash } else { &mut place.ground }, &k, v);
                        }
                    }
                    place.buildings.push(new);
                    if let Some(r) = &def.resource {
                        let mut r = r.clone();
                        r.stock = r.max / 2.0;
                        place.resources.push(Resource { def: r, building: Some(s.id), found: false, used: 0, sown: 0 });
                    }
                    log.push_data(tick, "built", Some(&here), &hands, format!("The {} #{} at {} is finished! ({name} completed the work.)", def.name, s.id, world.place_name(&here)), json!({"building": s.kind}));
                    // A wish for one here is done once it stands; a wish with no place stays.
                    if let Some(f) = s.faction.as_ref().and_then(|f| world.factions.get_mut(f)) {
                        f.build.retain(|w| *w != format!("{}@{here}", s.kind));
                    }
                    raised_with_pride(world, content, def, &hands, &format!("finished the {} at {}", def.name, world.place_name(&here)), log);
                    // Ships sail from a new harbour to the port and every other harbour.
                    if def.harbour {
                        let roads = world.roads_from(&here);
                        let lanes: Vec<String> = std::iter::once(content.caravan.port.clone()).chain(harbours(world, content))
                            .filter(|p| *p != here && world.places.contains_key(p) && !roads.contains(p)).collect::<BTreeSet<_>>().into_iter().collect();
                        for p in &lanes {
                            world.routes.push((here.clone(), p.clone()));
                            world.lanes.push((here.clone(), p.clone()));
                        }
                        if !lanes.is_empty() {
                            let to: Vec<String> = lanes.iter().map(|p| world.place_name(p)).collect();
                            log.push(tick, "notice", Some(&here), &[], format!("Ships now sail from {} to {}.", world.place_name(&here), to.join(", ")));
                        }
                    }
                    // An upgrade under way on the replaced wall is given back, not lost on completion.
                    if def.replaces.is_some() {
                        world.orphaned_upgrades(&here, content);
                    }
                } else {
                    log.push_data(tick, "work", Some(&here), &[cid], format!("{name} works on the {}{with} ({:.0}/{:.0}).", s.kind, s.work_done, s.work_needed), json!({"site": s.id, "crew": crew_n}));
                }
            }
        }
        Action::Rest { .. } => {
            let hours = act.ends.min(tick) - act.started;
            let c = &world.characters[cid];
            let bore = litter(world, content, c).filter(|_| c.health < crate::state::HURT && c.fever.is_none() && hours > 0);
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
/// The best fire pump at hand for a fire at `owner`'s home at `place`: in one's pack or that
/// people's store, or a fire-main standing there; its name and how much an hour counts.
pub(super) fn fire_pump(world: &World, content: &Content, c: &Character, owner: &str, place: &str) -> Option<(String, u32)> {
    let store = world.factions.get(owner).map(|f| &f.stockpile);
    let held = |k: &str| c.inventory.get(k).is_some_and(|n| *n > 0) || store.is_some_and(|s| s.get(k).is_some_and(|n| *n > 0));
    let carried = content.items.iter().filter(|(k, d)| d.pumps > 0 && held(k)).map(|(_, d)| (d.name.clone(), d.pumps));
    let mains = world.places.get(place).into_iter().flat_map(|p| &p.buildings).filter(|b| b.condition > 50.0)
        .filter_map(|b| content.buildings.get(&b.kind).filter(|d| d.pumps > 0).map(|d| (d.name.clone(), d.pumps)));
    carried.chain(mains).max_by_key(|p| p.1)
}

pub(super) fn finds<'a>(content: &'a Content, c: &Character, item: &str, skill: &str) -> impl Iterator<Item = (&'a String, f32)> {
    let lvl = skill_level(c, skill);
    content.items.iter().filter_map(move |(k, d)| {
        d.found.as_ref().filter(|f| lvl >= f.min_skill && f.with.iter().any(|w| w == item) && (f.tool.is_empty() || c.inventory.get(&f.tool).is_some_and(|n| *n > 0)) && (f.skill.is_empty() || f.skill == skill)).map(|f| (k, f.chance))
    })
}

/// Why `c` may not gather a source the land holds (the King's Saw-Mill's race): only the people
/// whose land the place is, and their allies, work it; anyone while no people holds the land.
pub fn held_from(world: &World, c: &Character, place: &str, r: &Resource) -> Option<String> {
    let rulers = if r.def.held { world.rulers(place) } else { vec![] };
    if rulers.is_empty() || rulers.iter().any(|f| **f == c.faction || world.factions[*f].allies.contains(&c.faction)) {
        return None;
    }
    let names: Vec<&str> = rulers.iter().map(|f| world.factions[*f].name.as_str()).collect();
    Some(format!("held by {}, whose land this is: only they and their allies work it; at war, hold the place 10 days to take it, or buy from them", names.join(" and ")))
}
