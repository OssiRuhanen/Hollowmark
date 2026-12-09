//! Fights, wounds, raids, stealing in, waylaying, sieges.

use super::*;

/// How one fights, chosen with an attack.
pub const FOE_ARGS: &str = "target, stance (bold|steady|careful), mercy (spare|rob|kill|capture)";
pub const FIGHT_ARGS: &str = "stance (bold|steady|careful), mercy (spare|rob|kill|capture)";
pub const FOE_SPELL_ARGS: &str = "target, stance (bold|steady|careful), mercy (spare|rob|kill|capture), spell (optional, cast as the fight opens)";

/// The spells one can open a fight with now, said with what they burn and do.
pub fn fight_spells(content: &Content, c: &Character) -> Vec<String> {
    content.spells.iter().filter(|(_, d)| d.in_fight() && can_cast(content, c, d, &c.inventory).is_ok()).map(|(id, d)| format!("{id} ({}: {})", content.bag_text(&d.reagents), d.note)).collect()
}

pub fn strength(c: &Character, content: &Content) -> i32 {
    let off = wielded(c, content).1;
    5 + 2 * arm_level(c, content) as i32 + gear(c, content).iter().filter(|g| Some(g.0) != off).map(|g| g.1).sum::<i32>() + (c.health / 25.0) as i32 + 2 * heart(c)
}

/// What a rite or a fighting meal adds to one's blows.
/// The d6 a blow from hiding adds: at 1 a d6 for every 3 stealth, Rufus (stealth 50) struck for
/// 17d6 and every stab felled its man; a true strike now does that, now and then (Nov 2026).
pub fn sneak_dice(stealth: u32) -> u32 {
    1 + stealth / 10
}

pub fn heart(c: &Character) -> i32 {
    c.heartened.map_or(0, |h| h.1) + c.boons.contains_key("fight") as i32
}

/// A wild beast is fought at once; a person or minions are fought within the hour, once the
/// one attacked has answered and others here have chosen sides (sim::fights).
/// A sleeper's trip-cord or chattering skull may wake them as someone steals up on them, so the
/// blow is not sure and they fight, run or yield: Rufus killed Archeon and Tamsin in their sleep
/// in session 529, with nothing a sleeper could carry against it.
pub(super) fn roused(world: &mut World, content: &Content, cid: &str, target: &str, log: &mut Log) -> bool {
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

pub(super) fn attack(world: &mut World, content: &Content, cid: &str, target: &str, stance: &str, mercy: &str, sneak: (u32, bool, u32), log: &mut Log) -> Result<(), String> {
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
            let faith = world.characters[target].faith.clone();
            crate::state::legend(world, &faith, format!("{me} broke sanctuary to lay hands on {them} in the church at {} ({})", world.place_name(&here), clock(world.tick)));
        }
        if let Some(t) = world.characters.get_mut(target) {
            t.mind.relations.entry(cid.to_string()).or_default().shift(-3);
        }
        if let Some(g) = owes_blood(world, cid, target) {
            let text = format!("{} falls on {} for the blood of {}.", world.char_name(cid), world.char_name(target), world.char_name(&g.victim));
            log.push(world.tick, "avenge", Some(&here), &[cid, target], text);
        }
    }
    world.ambushes.push(a);
    Ok(())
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
        // Slain by a foe at war (one of theirs by name, or a hand of that people), it counts in the war.
        let slayer = world.characters.values().find(|k| k.name == by).map(|k| k.faction.clone()).or_else(|| world.factions.iter().find(|(_, f)| by.contains(&f.name)).map(|(k, _)| k.clone()));
        if let Some(s) = slayer {
            let own = world.characters[cid].faction.clone();
            crate::war::points(world, &s, &own, crate::war::SLAIN);
        }
        // A believer slain is told among their faith (by=name of who struck, if anyone).
        let faith = world.characters[cid].faith.clone();
        if !by.is_empty() {
            let name = world.char_name(cid);
            crate::state::legend(world, &faith, format!("{name} died keeping the faith at {at}, felled by {by} ({})", clock(tick)));
        }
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
                // The fallen and their people know where they fell: Roadman George starved at High Fold
                // with 4,503 coins, 22 star iron and his sword (session 1381), and risen at Ashford he
                // sought a sword while he and his people still knew the pasture as 20 stone.
                let left = ground.clone();
                for o in world.characters.values_mut().filter(|o| o.id == cid || (o.alive && o.faction == faction)) {
                    let s = o.seen.entry(place.clone()).or_default();
                    (s.tick, s.ground) = (tick, left.clone());
                }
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
        c.whispers_die(tick);
        // Their people would ask their voices how to answer it (Character::struck).
        if by != "hard times" {
            for o in world.characters.values_mut().filter(|o| o.faction == faction) {
                o.struck = tick;
            }
        }
        world.contracts.retain(|k| k.debtor != cid && k.creditor != cid);
        // Dead by no one's hand in a fight, the price on their head goes back to whoever set it.
        for b in world.bounties.iter().filter(|b| b.target == cid) {
            if let Some(s) = world.characters.get_mut(&b.by) {
                s.coins += b.coins;
            } else if let Some(f) = world.factions.get_mut(&b.by) {
                f.treasury += b.coins;
            }
        }
        world.bounties.retain(|b| b.target != cid);
        if leader {
            world.pass_leadership(&faction);
        }
        // A player's character's goods go to their people at once; others' wait a week (sim's dawn).
        if world.characters[cid].player {
            release(world, cid);
        }
        log.push(tick, "death", Some(&place), &[cid], format!("{name} dies, killed by {by}. {heir}.{spirit}"));
        end_blood(world, cid, None, &format!("{name} is dead by {by}"), log);
    }
}

/// The health a lost raid costs each raider, and nothing more: the Pact held every raid for "a
/// safe return", Bob told of one "two-thirds cut down", and no raid was made in 20 sessions (w1,
/// session 1313), while the night never said what losing costs.
pub const RAID_LOSS: u32 = 15;

/// The share of a store's treasury a won raid takes in all, in 100, shared among the raiders, and
/// what a raid costs each raider won or lost (the user, Nov 15 2026: the Pact raided the Brotherhood
/// some 18 times in ten days, each raider pocketing a twentieth, until 2,245 coins were none, and no
/// raider was ever hurt winning: "raids a percentage, so not all goes; attacking really costs even
/// at an advantage, and walls can kill an attacker").
pub const RAID_TAKE: u32 = 10;

/// Health each raider loses: 5 even in an easy win, more the closer the fight (a loss as the closest),
/// and the store's walls shoot their defense among the raiders, so a weak raider may fall.
pub fn raid_toll(atk: i32, def: i32, wall: i32, n: usize, won: bool) -> u32 {
    let close = if won { (RAID_LOSS as i32 * def / atk.max(1)).clamp(0, RAID_LOSS as i32) as u32 } else { RAID_LOSS };
    5 + close + (wall.max(0) as u32) / n.max(1) as u32
}

/// A side's strength in a raid on a roll of 1-20: from three quarters of it to near five, and the roll.
/// The dice were 1-20 beside sides of 500 to 2,000, so a raid was lost or won before it began: Nick's
/// band of three read "507 against 712: win 0 times in 100", a fourth made it 100, and it gathered
/// at home three times and never marched; no raid in 30 sessions of w1 (to session 1371, Nov 2026).
pub fn raid_roll(strength: i32, roll: i32) -> i32 {
    strength * (29 + roll) / 40 + roll
}

/// A raid one's side would win fewer times in 100 than this is not offered: the band is (the Brotherhood's
/// player, Nov 15 2026: "Leroy Jenkins every time"; Adanneon set out alone on the Pact at 4 and 3 in 100,
/// Rufus at 12, and were driven off, while the Pact came four to seven at a time and carried it).
pub const RAID_FLOOR: u32 = 25;

/// Who more of one's people (strongest first, past `skip`) would bring `side` to 75 in 100 against `def`.
pub fn who_carries<'a>(world: &'a World, content: &Content, c: &Character, side: i32, def: i32, skip: &[String]) -> Option<(Vec<&'a str>, i32)> {
    if raid_chance(side, def) >= 75 {
        return None;
    }
    let mut kin: Vec<&Character> = world.characters.values().filter(|o| o.alive && o.faction == c.faction && o.id != c.id && !skip.contains(&o.id)).collect();
    kin.sort_by_key(|o| -strength(o, content));
    let (mut sum, mut names) = (side, vec![]);
    for o in kin {
        if raid_chance(sum, def) >= 75 {
            break;
        }
        sum += strength(o, content);
        names.push(o.id.as_str());
    }
    (!names.is_empty()).then_some((names, sum))
}

/// What a raid on the store at `home` costs each raider of `c`'s side here, won and lost.
pub fn raid_cost(world: &World, content: &Content, c: &Character, home: &str, atk: i32, def: i32) -> String {
    let (wall, n) = (world.defense_at(home, content), crew(world, c, &c.place).len() + 1);
    let walls = if wall >= 5 * n as i32 { format!(", {} of it their walls' shot", wall / n as i32) } else { String::new() };
    format!("won, it costs each raider about {} health, lost {}{walls}", raid_toll(atk, def, wall, n, true), raid_toll(atk, def, wall, n, false))
}

/// Whether the best roll of the attack beats the worst roll of the defense.
pub fn raid_winnable(atk: i32, def: i32) -> bool {
    raid_roll(atk, 20) > raid_roll(def, 1)
}

/// In how many of 100 raids the attack wins, both sides rolling 1-20.
/// The Pact's best four stood 746 against the Stair's counted 520, a win on any roll, and the night
/// said only "could win": Jack held off "while the numbers swing too wildly" (w1, session 1247).
pub fn raid_chance(atk: i32, def: i32) -> u32 {
    (1..=20).flat_map(|a| (1..=20).map(move |d| (a, d))).filter(|(a, d)| raid_roll(atk, *a) > raid_roll(def, *d)).count() as u32 / 4
}

/// A people's minions at `place` and not on their way elsewhere: they join a raid or a robbery.
pub(super) fn at_hand<'a>(world: &'a World, faction: &str, place: &str) -> Vec<&'a Creature> {
    world.creatures.iter().filter(|m| m.place == place && m.busy_until <= world.tick && m.faction.as_deref() == Some(faction)).collect()
}

/// My people at `here` and not on the road, me left out: they join my raid as one heist.
pub(super) fn crew(world: &World, me: &Character, here: &str) -> Vec<String> {
    crate::creatures::band(world, &me.faction, here).into_iter().filter(|b| *b != me.id && !holds_back(world, &world.characters[b])).collect()
}

/// A raid with no war: masked, one may fall on any other people's store. Raids need a war, and
/// in 20 sessions none was declared (votes 0-12), the Pact and the Brotherhood bound by truce to
/// Day 5672 at -97, Bob carrying four mummer's masks "for covert work", Jaquki wanting an answer
/// for Bob "but I will not break our truce" (w1, session 1424): no raid in 20 sessions.
/// A blow struck at a people one's own is at war with or calls enemy: the doers are proud of it and,
/// where it is known for theirs, their own folk trust them more. A defender who drove off a raid was
/// proud and a raider never; raids fell 107 times on the rich ally Ashford against 56 between the
/// sworn enemies, the Brotherhood and the Pact (w1, Nov 2026).
pub fn honour_blow(world: &mut World, content: &Content, doers: &[String], foe: &str, known: bool, what: &str, log: &mut Log) {
    for d in doers {
        let Some(own) = world.characters.get(d).map(|c| c.faction.clone()).filter(|f| !f.is_empty() && f != foe) else { continue };
        if !world.at_odds(&own, foe) {
            continue;
        }
        feel(world, content, d, "pride", 55.0, "", format!("{what} {}", world.people_name(foe)), log);
        if known {
            let kin: Vec<String> = world.characters.values().filter(|o| o.alive && o.faction == own && o.id != *d).map(|o| o.id.clone()).collect();
            for k in kin {
                world.characters.get_mut(&k).unwrap().mind.relations.entry(d.clone()).or_default().shift(1);
            }
        }
    }
}

pub fn masked_raid(world: &World, me: &Character, fid: &str) -> bool {
    fid != me.faction && world.guise(me).is_some()
}

/// Who of my people here raid with me on `fid`'s store: at peace, only the masked, and at home as
/// many unmasked as the store has masks for (they put them on as they set out, `steal_in`).
pub(super) fn raid_crew(world: &World, content: &Content, me: &Character, here: &str, fid: &str) -> Vec<String> {
    let all = crew(world, me, here);
    if foe_of(world, me, fid) {
        return all;
    }
    let mut spare = if here == me.place { home_kit(world, content, me, |d| d.disguises).map_or(0, |(_, n)| n) } else { 0 };
    all.into_iter().filter(|r| world.guise(&world.characters[r]).is_some() || (spare > 0 && { spare -= 1; true })).collect()
}

/// The first good of a kind in my people's store, standing at home, and how many of it.
pub(super) fn home_kit(world: &World, content: &Content, me: &Character, kind: impl Fn(&crate::content::ItemDef) -> bool) -> Option<(String, u32)> {
    let f = world.factions.get(&me.faction).filter(|f| f.home == me.place)?;
    f.stockpile.iter().find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(&kind)).map(|(k, n)| (k.clone(), *n))
}

/// The scaling ladder, wax firepot and smoke pot a company setting out from home takes from its
/// store, one each, if the leader carries none. Session 1442: no raid in 20 sessions; at the Stair three
/// ladders and six firepots lay in the Brotherhood's store and none in a pack, so the Pact by dark
/// stood at 515 against the Brotherhood's 301 and was never offered; with both, 200.
pub(super) fn store_siege_kit(world: &World, content: &Content, me: &Character) -> Vec<String> {
    let ladder = Some(()).filter(|_| ladder(me, content).is_none()).and_then(|_| home_kit(world, content, me, |d| d.scales));
    let pot = Some(()).filter(|_| firepot(me, content).is_none()).and_then(|_| home_kit(world, content, me, |d| d.burns));
    let smoke = Some(()).filter(|_| smoke_pot(&[me], content).is_none()).and_then(|_| home_kit(world, content, me, |d| d.smoke > 0.0));
    ladder.into_iter().chain(pot).chain(smoke).map(|(k, _)| k).collect()
}

/// Both sides of a raid on the enemy settlement at `here`, before the dice (1-20 each):
/// the enemy faction, my attack, its defense, my minions there, its defenders.
pub fn raid_sides(world: &World, content: &Content, me: &Character, here: &str) -> Option<(String, i32, i32, Vec<u64>, Vec<String>)> {
    // The wyrm's hoard is a thief's prize, not a war's: no raid reaches it.
    let fid = world.factions.iter().find(|(fid, f)| f.home == here && (foe_of(world, me, fid) || masked_raid(world, me, fid)) && crate::wyrm::of_people(world, fid).is_none()).map(|(k, _)| k.clone())?;
    // Masked, at peace, one's minions stay home: they would give the raiders away.
    let mine = if foe_of(world, me, &fid) { at_hand(world, &me.faction, here) } else { vec![] };
    // The Brotherhood asked to plan a heist (session 279): no thief alone could ever beat a store's defense.
    let atk = strength(me, content) + crate::mood::raid(content, world, me, &fid) + crate::creatures::band_strength(world, content, &raid_crew(world, content, me, here, &fid)) + mine.iter().map(|m| world.minion_strength(m)).sum::<i32>();
    // A masked raider's own people do not stand against their unseen kin at an ally's home.
    // Nor does one in the raider's pay: the inside hand looks away.
    let inside = world.bought(&me.id, &fid).map(|o| o.id.clone());
    let defenders: Vec<String> = crate::creatures::home_guard(world, &fid, here).into_iter().filter(|d| world.characters[d].faction != me.faction && inside.as_ref() != Some(d)).collect();
    let guards: i32 = world.creatures.iter().filter(|m| m.place == here && m.faction.as_deref() == Some(&fid)).map(|m| world.minion_strength(m)).sum();
    // The Pact sought the Brotherhood's 354,000 coins behind nine sellswords (w1, session 1099): a siege tower halves them.
    let guards = if tower(me, content).is_some() { guards / 2 } else { guards };
    let walls = 3 - if ladder(me, content).is_some() { 2 } else { 0 } - if firepot(me, content).is_some() { 1 } else { 0 };
    let rammed = ram(me, content).and(world.strongest_wall(here, content)).map_or(0, |(_, d)| d);
    let def = defenders.iter().map(|d| strength(&world.characters[d], content)).sum::<i32>() + guards + (world.defense_at(here, content) - rammed) * walls + world.banner(&fid, here, content);
    Some((fid, atk, def, mine.iter().map(|m| m.id).collect(), defenders))
}

/// What minions raiding the settlement of `fid` at `place` must beat, before the dice.
pub fn settlement_defense(world: &World, content: &Content, fid: &str, place: &str) -> i32 {
    let kin = |m: &Creature| world.minion_strength(m);
    home_folk(world, content, fid, place)
        + world.creatures.iter().filter(|m| m.place == place && m.heading.is_none() && m.faction.as_deref() == Some(fid)).map(kin).sum::<i32>()
        + world.defense_at(place, content) * 3
        + world.banner(fid, place, content)
}

/// What minions raiding the settlement of `fid` at `place` must beat now: its folk asleep do not
/// stand, as against a person's raid. Minions are 10-26 strong and counted every folk, so the Stair
/// stood some 640 against the Pact's ten (about 120) and no minion raid was made (w1, session 1364).
pub fn minion_raid_defense(world: &World, content: &Content, fid: &str, place: &str) -> i32 {
    settlement_defense(world, content, fid, place) - home_folk(world, content, fid, place) + crate::creatures::band_strength(world, content, &crate::creatures::home_guard(world, fid, place))
}

/// What a people's folk at `place` stand in its defense, awake or asleep, as anywhere: no home
/// ground (the user, Nov 15 2026: the defenders' edge at home was a bad move, even rules are better).
/// At its home its allies' folk there stand too (crate::creatures::home_guard).
pub(super) fn home_folk(world: &World, content: &Content, fid: &str, place: &str) -> i32 {
    let f = &world.factions[fid];
    let side = |x: &str| x == fid || (f.home == place && f.allies.iter().any(|a| a == x));
    world.characters.values().filter(|c| c.alive && c.place == place && side(&c.faction) && !travelling(c)).map(|c| strength(c, content)).sum()
}

/// A people's home as counted now. A raid passes the asleep by (creatures::band), but every count
/// told them in: the Pact's store stood 2146 in the Brotherhood's night and 1520 at its gate with
/// four asleep, and no raid was made in 20 sessions (w1, session 1358).
pub fn guard_of(world: &World, content: &Content, fid: &str) -> crate::state::Guard {
    let home = &world.factions[fid].home;
    crate::state::Guard {
        minions: world.creatures.iter().filter(|m| m.faction.as_deref() == Some(fid)).count() as u32,
        walls: world.defense_at(home, content),
        defense: settlement_defense(world, content, fid, home),
        folk: home_folk(world, content, fid, home),
        treasury: world.factions[fid].treasury,
    }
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

/// A siege tower (or the like) the raider carries.
pub fn tower(c: &Character, content: &Content) -> Option<String> {
    c.inventory.iter().find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.screens)).map(|(k, _)| k.clone())
}

/// A wax firepot (or the like) the raider carries.
pub fn firepot(c: &Character, content: &Content) -> Option<String> {
    c.inventory.iter().find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.burns)).map(|(k, _)| k.clone())
}

/// How far off a company may set out to steal in on an enemy home and come by dark.
pub const STEAL_IN_ROAD: u64 = 18;

/// The enemy homes `c` could steal in on from where they stand: setting out now, they come by dark.
/// The Brotherhood readied a "sleeping-store job" on Bloodbriar for days, eight smoke pots stored,
/// and never went: walking in, its guards fall on one first and who would be awake when they came
/// no night could tell (w1, session 1367). Then the march had to start one road off by dark, and
/// the Stair is 14h from Bloodbriar: none of them ever stood there, and no raid came (session 1370).
/// Masked, any people's home: no raid was made in 20 sessions (to 1433), the Pact and the Brotherhood
/// at truce, and a mask held 8h while the Stair lies 14h from Bloodbriar, so a masked raid was never
/// once offered; a masked company's masks now hold till it comes. Then 8 masks were worn in session
/// 1439 and the steal-in was offered in one prompt: the road had to end by dark, so a company
/// masked by day never saw it; one setting out by day now lies off the walls till dusk.
/// Session 1463: no raid in 20 sessions, no people at war, and the mask that opens a steal-in at peace
/// offered 232 times and worn once, as the steal-in showed only after it was on; so a mask at hand
/// counts as worn, and the leader puts it on as they set out.
pub fn steal_in_targets(world: &World, content: &Content, c: &Character) -> Vec<(String, u64)> {
    let c = &masked_as_set_out(world, content, c);
    world.factions.iter()
        .filter(|(fid, f)| f.home != c.place && (foe_of(world, c, fid) || masked_raid(world, c, fid)) && crate::wyrm::of_people(world, fid).is_none())
        .filter_map(|(_, f)| world.route(&c.place, &f.home, &c.id).map(|r| (f.home.clone(), r.0.max(1))))
        .filter(|(_, h)| *h <= STEAL_IN_ROAD)
        .map(|(home, h)| (home, (h..h + 24).find(|t| crate::sim::is_night(world.tick + t)).unwrap_or(h)))
        .collect()
}

/// `c` as they would set out to steal in: unmasked with a mask at hand, wearing it as a stranger.
pub(super) fn masked_as_set_out(world: &World, content: &Content, c: &Character) -> Character {
    if world.guise(c).is_none() && mask_at_hand(world, content, c).is_some() { masked(world, c) } else { c.clone() }
}

/// `c` masked as a stranger till a steal-in comes, mask or none: what a mask would open.
pub fn masked(world: &World, c: &Character) -> Character {
    let mut c = c.clone();
    c.guise = Some(Guise { name: "a masked stranger".into(), alias: String::new(), faction: String::new(), until: world.tick + STEAL_IN_ROAD + 24 });
    c
}

/// A raid on the enemy home `home` struck by dark with one's people here: the enemy, my side, its
/// defense with its folk asleep, and with those awake now standing.
pub fn raid_by_dark(world: &World, content: &Content, c: &Character, home: &str) -> Option<(String, i32, i32, i32)> {
    let mut kitted = masked_as_set_out(world, content, c);
    for k in store_siege_kit(world, content, c) {
        bag_add(&mut kitted.inventory, &k, 1);
    }
    let (fid, me, def, _, awake) = raid_sides(world, content, &kitted, home)?;
    let atk = me + crate::creatures::band_strength(world, content, &raid_crew(world, content, c, &c.place, &fid));
    Some((fid, atk, def - crate::creatures::band_strength(world, content, &awake), def))
}

/// In how many of 100 `c`'s company setting out from here comes unseen to the store at `home`, its folk asleep.
pub fn slip_by_dark(world: &World, content: &Content, c: &Character, home: &str) -> u32 {
    let Some((fid, _)) = world.factions.iter().find(|(_, f)| f.home == home) else { return 0 };
    let mut me = masked_as_set_out(world, content, c);
    for k in store_siege_kit(world, content, c) {
        bag_add(&mut me.inventory, &k, 1);
    }
    let crew = raid_crew(world, content, c, &c.place, fid);
    let company: Vec<&Character> = crew.iter().map(|r| &world.characters[r]).chain([&me]).collect();
    slip_chance(world, content, &company, fid, home, &[])
}

/// A company come by dark tries the store quietly first: unseen, it carries off what a won raid
/// would with no blow struck, and its people find the store lighter; seen, it is named (`noticed`),
/// and only at war is the raid then fought (`raid`).
pub(super) fn slip_in(world: &mut World, content: &Content, cid: &str, want: &Bag, log: &mut Log) -> bool {
    let (tick, me) = (world.tick, world.characters[cid].clone());
    let here = me.place.clone();
    let Some((fid, _, _, _, awake)) = raid_sides(world, content, &me, &here).filter(|_| tick >= steal_again(content, &me)) else { return false };
    let mut raiders = raid_crew(world, content, &me, &here, &fid);
    raiders.push(cid.to_string());
    let company: Vec<&Character> = raiders.iter().map(|r| &world.characters[r]).collect();
    let p = slip_chance(world, content, &company, &fid, &here, &awake);
    if let Some((who, pot, _)) = smoke_pot(&company, content) {
        bag_take(&mut world.characters.get_mut(&who).unwrap().inventory, pot, 1);
    }
    for r in &raiders {
        practice(tick, world.characters.get_mut(r).unwrap(), "stealth", 2.0);
    }
    let (fname, at) = (world.factions[&fid].name.clone(), world.place_name(&here));
    if rand::thread_rng().gen_range(0..100) >= p {
        noticed(world, content, &fid, &raiders, want, p, &awake, log);
        // At war the alarm calls its folk to arms and the raid is fought; at peace a thief is a thief.
        return !woken_to_arms(world, &me, &fid);
    }
    let name = world.char_name(cid);
    for r in &raiders {
        world.characters.get_mut(r).unwrap().stole = tick;
    }
    // A trap in the store springs on the first hand in, as on a lone thief's: masked companies
    // emptied Ashford's store (509 coins) and the Library's treasures by dark in session 2001,
    // and a hive-box or rot-box there met only a thief reaching in alone.
    match spring(&mut world.factions.get_mut(&fid).unwrap().stockpile, content, spot_odds(&me)) {
        Some((k, Some(harm))) => {
            let told: Vec<String> = world.characters.values().filter(|o| o.faction == fid).map(|o| o.id.clone()).collect();
            snared(world, content, cid, &k, harm, &format!("{fname}'s store"), &told, log);
            return true;
        }
        Some((k, None)) => char_give(world.characters.get_mut(cid).unwrap(), &Bag::from([(k, 1)])),
        None => {}
    }
    let mut all = steal(world, content, &fid, want, 8 * raiders.len() as u32);
    let mut share = world.factions[&fid].treasury * RAID_TAKE / 100 / raiders.len() as u32;
    let feud = feud(world, &me, &fid).filter(|_| !world.at_odds(&me.faction, &fid));
    let worth = feud.as_ref().map(|g| feud_cap(world, content, &fid, g, &mut all, &mut share, raiders.len() as u32));
    char_give(world.characters.get_mut(cid).unwrap(), &all);
    let f = world.factions.get_mut(&fid).unwrap();
    f.treasury -= share * raiders.len() as u32;
    for r in &raiders {
        world.characters.get_mut(r).unwrap().coins += share;
    }
    if share > 0 {
        bag_add(&mut all, COINS, share * raiders.len() as u32);
    }
    let took = if all.is_empty() { "nothing of value".to_string() } else { bag_text_coins(content, &all) };
    let with = if raiders.len() > 1 { format!(" with {} of their people", raiders.len() - 1) } else { String::new() };
    log.push_data(tick, "raid", Some(&here), &[cid], format!("{name}{with} slips into {fname}'s store at {at} by dark, unseen, and carries off {took}!"), json!({"success": true, "quiet": true, "feud": feud.is_some()}));
    if let (Some(g), Some(w)) = (&feud, worth) {
        feud_taken(world, g, &me.faction, &fid, w, log);
    }
    if feud.is_none() {
        let f = world.factions.get_mut(&fid).unwrap();
        f.bolted.retain(|t| tick < t + BOLT_HOURS);
        f.bolted.push(tick);
        let bolt = bolted(world, &fid).1;
        log.push_data(tick, "bolt", None, &[], format!("{fname} find their store at {at} lighter: thieves came by dark, unseen, and took {took}. They bolt the doors and keep a wakeful hand by it (watch +{bolt}, fading over 3 days)."), json!({"news_for": fid, "bolted": bolt}));
    }
    honour_blow(world, content, &raiders, &fid, false, "robbed the store of", log);
    // Arson was chosen 0 times in 20 sessions (to 1747): offered only to one already masked at a
    // foe's home with a fire-pot, while the masked come by the steal-in, which strikes at once. Who
    // creeps in unseen with a fire-pot now sets it to the roofs going out.
    if let Some(pot) = firepot(&world.characters[cid], content).filter(|_| !world.fires.iter().any(|b| b.place == here)) {
        bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, &pot, 1);
        log.push(tick, "arson", Some(&here), &[cid], format!("{name} slips a lit {} into {fname}'s roofs at {at} going out, and is gone before the flames rise.", content.item_name(&pot)));
        honour_blow(world, content, &[cid.to_string()], &fid, false, "set fire to the roofs of", log);
        crate::sim::kindle(world, &fid, &here, log);
    }
    // Unseen is not untraceable here either: masked companies emptied Ashford's store 46 times
    // (sessions 1600-1643, 7,462 coins in 1643 alone) and its folk had nothing to investigate.
    // A raid by right (a grievance, a wergild) is the law, not a theft: no clue, no counter-claim.
    world.clues.retain(|k| tick < k.until());
    if !world.places[&here].lawless && !all.is_empty() && feud.is_none() {
        let the = if fname.starts_with("The ") { "" } else { "the " };
        let hot = stolen_back(world, Some(&fid), "", &all);
        let k = Clue { tick, place: here, thief: cid.to_string(), victim: format!("{the}{fname} stockpile"), items: all, poison: false, solved_by: vec![], people: fid.clone(), hot, ..Default::default() };
        if let Some(r) = raiders.iter().find(|r| world.bought(r, &fid).is_some()).cloned() {
            inside_clue(world, content, &r, &fid, &k, log);
        }
        clue(world, k);
    }
    true
}

/// Whether a steal-in seen by a people is fought out as a raid: at war or by a feud's right, not for
/// an enemy stance alone. Held enemy without war, every caught steal-in of the Brotherhood on the
/// Pact became a lost raid that killed (w1 sessions 2140-2227: Rufus 13 deaths, Adanneon 12, some
/// 40 raisings at 2,500 coins from the Brotherhood's treasury); caught, they are named and held.
pub(super) fn woken_to_arms(world: &World, me: &Character, fid: &str) -> bool {
    world.is_hostile(&me.faction, fid) || feud(world, me, fid).is_some()
}

/// A company seen stealing in: the alarm wakes the home, the masks come off and the thieves are
/// named. At peace they carry nothing off, are known as thieves a week, and its folk there have
/// worked them out (to seize and gaol, or to answer at night); where a gaol stands they are held
/// unless they slip away. All 34 steal-ins of sessions 1603-1621 went unseen and none was ever
/// answered: Ashford Folk was robbed 17 times by three peoples behind masks.
pub(super) fn noticed(world: &mut World, content: &Content, fid: &str, raiders: &[String], want: &Bag, p: u32, awake: &[String], log: &mut Log) {
    let (tick, here) = (world.tick, world.characters[&raiders[raiders.len() - 1]].place.clone());
    let (fname, at) = (world.factions[fid].name.clone(), world.place_name(&here));
    let seer = Some(home_watch(world, content, fid, &here, awake).1).filter(|s| !s.is_empty()).unwrap_or_else(|| "someone stirring".into());
    let folk: Vec<String> = world.characters.values().filter(|o| o.alive && o.place == here && o.faction == fid && !travelling(o) && o.gaoled <= tick).map(|o| o.id.clone()).collect();
    for r in raiders {
        log.masks.remove(r);
        unmask(world, r);
    }
    let names: Vec<String> = raiders.iter().map(|r| world.char_name(r)).collect();
    let theirs = world.factions.get(&world.characters[&raiders[0]].faction).map_or(String::new(), |f| format!(" of {}", f.name));
    if woken_to_arms(world, &world.characters[&raiders[0]], fid) {
        log.push(tick, "notice", Some(&here), raiders.iter().map(String::as_str).collect::<Vec<_>>().as_slice(), format!("{} sees {}{theirs} creeping up on {fname}'s store at {at} by dark (unseen {p} in 100); the alarm goes up and the home wakes to arms.", cap_first(&seer), names.join(", ")));
        return;
    }
    // At peace the alarm wakes the home: its folk there have the thieves before them.
    for o in &folk {
        let t = world.characters.get_mut(o).unwrap();
        if t.asleep {
            (t.asleep, t.activity) = (false, None);
        }
    }
    let share = world.factions[fid].treasury * RAID_TAKE / 100 / raiders.len() as u32;
    let reached = if want.is_empty() { Bag::from([(COINS.to_string(), share)]) } else { want.clone() };
    let worth: u32 = reached.iter().map(|(k, n)| if k == COINS { *n } else { n * content.items.get(k).map_or(0, |d| d.value) }).sum();
    let mut held = vec![];
    for r in raiders {
        let t = world.characters.get_mut(r).unwrap();
        (t.caught, t.stole) = (tick, tick);
        // Nothing was taken, so nothing is claimed or got back: the clue is a name to seize.
        let the = if fname.starts_with("The ") { "" } else { "the " };
        world.clues.push(Clue { tick, place: here.clone(), thief: r.clone(), victim: format!("{the}{fname} stockpile"), solved_by: folk.clone(), people: fid.to_string(), ..Default::default() });
        let h = held_or_slipped(world, content, r, worth, log);
        if !h.is_empty() {
            held.push(format!("{}{h}", world.char_name(r)));
        }
        for o in world.characters.values_mut().filter(|o| o.faction == fid) {
            o.mind.relations.entry(r.clone()).or_default().shift(-2);
        }
    }
    let held = if held.is_empty() { String::new() } else { format!("; {}", held.join("; ")) };
    let actors: Vec<&str> = raiders.iter().map(String::as_str).collect();
    log.push_data(tick, "steal", Some(&here), &actors, format!("{} catches {}{theirs} stealing in on {fname}'s store at {at} by dark (unseen {p} in 100): the alarm goes up, the masks come off, nothing is taken, and all will know them as thieves for a week{held}!", cap_first(&seer), names.join(", ")), json!({"quiet": true, "caught": true, "bolted": bolted(world, fid).1}));
    log.push_data(tick, "notice", None, &[], format!("{fname}: thieves stole in on your store at {at} by dark and were seen and named: {}{theirs}. Nothing was taken.", names.join(", ")), json!({"news_for": fid}));
}

/// Where `c` may set fire to a people's home: at an enemy home (masked, any people's) with a
/// firepot in their pack, where no fire burns yet; the wyrm's lair does not burn.
pub(super) fn arson_target(world: &World, content: &Content, c: &Character) -> Option<String> {
    let (fid, _) = world.factions.iter().find(|(fid, f)| f.home == c.place && **fid != c.faction && (world.at_odds(&c.faction, fid) || masked_raid(world, c, fid)) && crate::wyrm::of_people(world, fid).is_none())?;
    (firepot(c, content).is_some() && !world.fires.iter().any(|b| b.place == c.place)).then(|| fid.clone())
}

/// Set out to steal in on the enemy home `on` with one's people here: all march together, past its
/// guards' toll, and the raid is struck as they come (`complete`).
pub(super) fn steal_in(world: &mut World, content: &Content, cid: &str, on: &str, want: &Bag, why: &str, log: &mut Log) -> Result<(), String> {
    let c = &world.characters[cid];
    let Some((_, road)) = steal_in_targets(world, content, c).into_iter().find(|t| t.0 == on) else {
        return Err(format!("you can steal in only on the home of a people you are at war with or hold enemy (or, masked, any people's) at most {STEAL_IN_ROAD}h away; {} is not one from here now", world.place_name(on)));
    };
    if world.tick < steal_again(content, c) {
        return Err("you stole or raided too lately; your nerve has not come back".into());
    }
    let fid = world.factions.iter().find(|(_, f)| f.home == on).map(|(k, _)| k.clone()).unwrap_or_default();
    if !foe_of(world, c, &fid) && world.guise(c).is_none() {
        let (mask, from) = mask_at_hand(world, content, c).ok_or("going masked wants a mask")?;
        let (name, alias) = (c.name.clone(), format!("stranger{}", world.new_id()));
        pack_mask(world, cid, &mask, from);
        world.characters.get_mut(cid).unwrap().guise = Some(Guise { name: "a masked stranger".into(), alias: alias.clone(), faction: String::new(), until: world.tick + road + 2 });
        log.push(world.tick, "disguise", None, &[cid], format!("{name} puts on a {} and sets out as a masked stranger.", content.item_name(&mask)));
        log.masks.insert(cid.to_string(), alias);
    }
    let c = &world.characters[cid];
    let mut company = raid_crew(world, content, c, &c.place, &fid);
    company.push(cid.to_string());
    let label = format!("stealing in on {} by dark", world.place_name(on));
    let with = format!("with {}", c.name);
    let tick = world.tick;
    let (kit, guise, home) = (store_siege_kit(world, content, c), c.guise.clone(), c.faction.clone());
    for k in kit {
        bag_take(&mut world.factions.get_mut(&home).unwrap().stockpile, &k, 1);
        bag_add(&mut world.characters.get_mut(cid).unwrap().inventory, &k, 1);
    }
    for r in company.iter().filter(|r| world.guise(&world.characters[*r]).is_none()).cloned().collect::<Vec<_>>() {
        let (Some(g), Some((mask, _))) = (guise.as_ref(), home_kit(world, content, &world.characters[&r], |d| d.disguises)) else { break };
        bag_take(&mut world.factions.get_mut(&home).unwrap().stockpile, &mask, 1);
        bag_add(&mut world.characters.get_mut(&r).unwrap().inventory, &mask, 1);
        let alias = format!("stranger{}", world.new_id());
        world.characters.get_mut(&r).unwrap().guise = Some(Guise { alias: alias.clone(), until: tick + road + 2, ..g.clone() });
        log.masks.insert(r.clone(), alias);
    }
    // The march is supplied as a road is, and who would still run dry on it stays home: it took
    // Handyman Pete from his well, feverish and without water, 22h to his death (session 1488).
    for r in company.clone() {
        let fill = provisions(world, content, &world.characters[&r], on);
        bring_out(world, &r, &fill);
        road_food(world, content, &r, road);
    }
    company.retain(|r| r == cid || want_in(world, content, &world.characters[r], road as f32 + 2.0).is_none());
    for r in company {
        if let Some(g) = world.characters.get_mut(&r).unwrap().guise.as_mut().filter(|g| tick < g.until) {
            g.until = g.until.max(tick + road + 2);
        }
        interrupt(world, content, &r, log);
        let why = if r == cid { why } else { &with };
        start(world, &r, Action::Raid { want: want.clone(), on: on.to_string() }, label.clone(), road, why, Bag::new());
    }
    Ok(())
}

/// Other peoples' wagons (no ally's) on the road where `c` stands now, with goods or coins: whose,
/// and which. The steal-in was offered 16 times in session 1448 and never taken: the Pact's store,
/// the one worth it, stood "100 or 0 in 100" with its folk awake through the night, the others held
/// 0-7 coins, and no raid was made in 20 sessions; while the peoples' wagons rolled unguarded with
/// 600-911 coins each, and only a people at war could touch one by land.
pub fn wagons_passing(world: &World, c: &Character) -> Vec<(String, usize)> {
    let tick = world.tick;
    let on_road = |w: &crate::state::Wagon| {
        let (n, span) = (w.way.len() as u64, w.busy_until.saturating_sub(w.set_out).max(1));
        w.heading.is_some() && w.busy_until > tick && (w.purse > 0 || !w.cargo.is_empty() || !w.wares.is_empty() || !w.sent.is_empty())
            && w.way[..w.way.len().saturating_sub(1)].get((tick.saturating_sub(w.set_out) * n / span) as usize).is_some_and(|p| *p == c.place)
    };
    // On the road, not at the market it makes for: there its people's trade is done.
    world.factions.iter().filter(|(fid, _)| **fid != c.faction && !world.spares_wagons(fid, &c.faction))
        .filter_map(|(fid, f)| f.wagons.iter().position(on_road).map(|i| (fid.clone(), i)))
        .collect()
}

/// Who falls on a wagon with me (my people awake here), our strength, and its drivers' and guards'.
pub fn waylay_sides(world: &World, content: &Content, c: &Character, fid: &str, i: usize) -> (Vec<String>, i32, i32) {
    let mut company = crew(world, c, &c.place);
    company.push(c.id.clone());
    let atk = company.iter().map(|r| strength(&world.characters[r], content)).sum();
    (company, atk, crate::economy::DRIVERS + crate::economy::GUARD * crate::economy::guards(world, content, fid, &world.factions[fid].wagons[i]) as i32)
}

/// In how many of 100 a waylaying wins: the attack rolls three quarters to five quarters of itself.
pub fn waylay_chance(atk: i32, def: i32) -> u32 {
    (((1.25 - def as f32 / atk.max(1) as f32) / 0.5).clamp(0.0, 1.0) * 100.0) as u32
}

pub(super) fn waylay(world: &mut World, content: &Content, cid: &str, fid: &str, log: &mut Log) -> Result<(), String> {
    let c = &world.characters[cid];
    let Some(i) = wagons_passing(world, c).into_iter().find(|(f, _)| f == fid).map(|t| t.1) else {
        return Err(format!("no wagon of {} is on the road here now (not your own people's, nor an ally's)", world.char_name(fid)));
    };
    if world.tick < steal_again(content, c) {
        return Err("you stole or raided too lately; your nerve has not come back".into());
    }
    let (company, atk, def) = waylay_sides(world, content, c, fid, i);
    // All masked, the blame falls on the people the leader's mask names; else on their own.
    let blamed = if company.iter().all(|r| world.guise(&world.characters[r]).is_some()) { world.guise(c).map(|g| g.faction.clone()).unwrap_or_default() } else { c.faction.clone() };
    let (tick, here, name, them) = (world.tick, c.place.clone(), world.char_name(cid), world.char_name(fid));
    let with = if company.len() > 1 { format!(" and {} of their people", company.len() - 1) } else { String::new() };
    for r in &company {
        world.characters.get_mut(r).unwrap().stole = tick;
    }
    if atk as f32 * (rand::random::<f32>() * 0.5 + 0.75) <= def as f32 {
        log.push(tick, "wagon", Some(&here), &[cid], format!("{name}{with} fall on {them}'s wagon on the road at {} and are beaten off by its drivers.", world.place_name(&here)));
        for r in &company {
            hurt(world, content, r, RAID_LOSS as f32, &format!("{them}'s wagon drivers"), log);
        }
        return Ok(());
    }
    if !blamed.is_empty() && blamed != fid {
        if world.is_hostile(&blamed, fid) { crate::war::points(world, &blamed, fid, crate::war::WAGON) } else { world.relate(&blamed, fid, -10) }
    }
    let w = &mut world.factions.get_mut(fid).unwrap().wagons[i];
    let (wid, coins, mut loot) = (w.id, std::mem::take(&mut w.purse), std::mem::take(&mut w.cargo));
    for (k, n) in std::mem::take(&mut w.wares).into_iter().chain(std::mem::take(&mut w.sent)) {
        bag_add(&mut loot, &k, n);
    }
    (w.sent_to, w.haul) = (None, None);
    for (k, n) in &loot {
        bag_add(&mut world.places.get_mut(&here).unwrap().ground, k, *n);
    }
    let share = coins / company.len() as u32;
    for r in &company {
        world.characters.get_mut(r).unwrap().coins += share + if r == cid { coins % company.len() as u32 } else { 0 };
    }
    let goods = if loot.is_empty() { String::new() } else { format!("; {} lie on the road there", content.bag_text(&loot)) };
    let ids: Vec<&str> = company.iter().map(String::as_str).collect();
    honour_blow(world, content, &company, fid, world.characters.get(cid).is_some_and(|c| c.faction == blamed), "robbed a wagon of", log);
    log.push_data(tick, "wagon_robbed", Some(&here), &ids, format!("{name}{with} fall on {them}'s wagon {wid} on the road at {} and share its purse of {coins} coins{goods}.", world.place_name(&here)), json!({"news_for": fid}));
    // Seen unmasked, it is claimed of the robbers' people as a theft is.
    if world.characters.get(cid).is_some_and(|c| c.faction == blamed) {
        let mut all = loot.clone();
        if coins > 0 {
            bag_add(&mut all, COINS, coins);
        }
        let crew = if company.len() > 1 { format!(" with {} of their people", company.len() - 1) } else { String::new() };
        let deed = format!("fell{crew} on their wagon on the road at {} and took {}", world.place_name(&here), bag_text_coins(content, &all));
        claim_robbery(world, content, fid, cid, theft_worth(content, &all), &deed, log);
    }
    Ok(())
}

pub(super) fn raid(world: &mut World, content: &Content, cid: &str, want: &Bag, log: &mut Log) -> Result<(), String> {
    let tick = world.tick;
    let me = world.characters[cid].clone();
    let here = me.place.clone();
    let (fid, atk, def, my_minions, defenders) = raid_sides(world, content, &me, &here).ok_or("this is not the home of a people you are at war with or hold enemy (masked, any people's)")?;
    if tick < steal_again(content, &me) {
        return Err("you stole or raided too lately; your nerve has not come back".into());
    }
    let mut raiders = raid_crew(world, content, &me, &here, &fid);
    raiders.push(cid.to_string());
    for r in &raiders {
        world.characters.get_mut(r).unwrap().stole = tick;
    }
    // Masked at peace: the blame falls on the people the mask names, unless a defender awake sees
    // through one of the masks; then on the raiders' own.
    let masked = !foe_of(world, &me, &fid);
    let feud = feud(world, &me, &fid).filter(|_| !world.at_odds(&me.faction, &fid));
    let seen = masked && defenders.iter().any(|d| raiders.iter().any(|r| world.masked(&world.characters[d], &world.characters[r]).is_none()));
    let blamed = if !masked || seen { Some(me.faction.clone()) } else { world.guise(&me).map(|g| g.faction.clone()).filter(|f| !f.is_empty() && *f != fid) };
    let me = Character { name: if masked && !seen { world.char_name(cid) } else { me.name.clone() }, ..me };
    let mut rng = rand::thread_rng();
    let atk = raid_roll(atk, rng.gen_range(1..=20));
    let def = raid_roll(def, rng.gen_range(1..=20));
    let fname = world.factions[&fid].name.clone();
    if let Some(l) = ladder(&me, content) {
        bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, &l, 1);
        log.push(tick, "notice", Some(&here), &[cid], format!("{} throws a {} against the walls of {} and goes over.", me.name, content.item_name(&l), world.place_name(&here)));
    }
    if let Some(f) = firepot(&me, content) {
        bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, &f, 1);
        log.push(tick, "notice", Some(&here), &[cid], format!("{} hurls a {} over the walls of {}, and the gate burns.", me.name, content.item_name(&f), world.place_name(&here)));
    }
    if let Some(t) = tower(&me, content) {
        bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, &t, 1);
        log.push(tick, "notice", Some(&here), &[cid], format!("{} rolls a {} up to the walls of {}; behind its hides the raiders cross under the guards' blows, and it is left burning there.", me.name, content.item_name(&t), world.place_name(&here)));
    }
    if let Some(r) = ram(&me, content) {
        bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, &r, 1);
        if let Some(wall) = world.batter_wall(&here, content) {
            log.push(tick, "notice", Some(&here), &[cid], format!("{} drives a {} against {}: the {} comes down a level, and the ram splits.", me.name, content.item_name(&r), world.place_name(&here), wall));
        }
    }
    if atk > def {
        let carry = 8 * raiders.len() as u32 + my_minions.len() as u32 * 6;
        let mut stolen = steal(world, content, &fid, want, carry);
        // A share of their treasury for each raider, into each raider's own purse: the leader
        // took it all, and the Pact, its members saving private purses, would join no band without
        // "agreed equal shares" (no raid in 20 sessions, w1 session 1253).
        let mut share = world.factions[&fid].treasury * RAID_TAKE / 100 / raiders.len() as u32;
        let worth = feud.as_ref().map(|g| feud_cap(world, content, &fid, g, &mut stolen, &mut share, raiders.len() as u32));
        let f = world.factions.get_mut(&fid).unwrap();
        f.treasury -= share * raiders.len() as u32;
        char_give(world.characters.get_mut(cid).unwrap(), &stolen);
        for r in &raiders {
            world.characters.get_mut(r).unwrap().coins += share;
        }
        for d in &defenders {
            hurt(world, content, d, 6.0, &me.name, log);
        }
        let toll = raid_toll(atk, def, world.defense_at(&here, content), raiders.len(), true);
        for r in &raiders {
            hurt(world, content, r, toll as f32, &format!("the defenders of {fname}"), log);
        }
        let with = if raiders.len() > 1 { format!(" with {} of their people", raiders.len() - 1) } else { String::new() };
        let each = if raiders.len() > 1 { format!(", and each raider pockets {share} coins of their treasury") } else { String::new() };
        let mut all = stolen;
        if share > 0 {
            bag_add(&mut all, COINS, share * raiders.len() as u32);
        }
        log.push_data(
            tick,
            "raid",
            Some(&here),
            &[cid],
            format!("{}{with} raids {} and carries off {}{each}!", me.name, fname, if all.is_empty() { "nothing of value".into() } else { bag_text_coins(content, &all) }),
            json!({"success": true, "attack": atk, "defense": def, "feud": feud.is_some()}),
        );
        if let (Some(g), Some(w)) = (&feud, worth) {
            feud_taken(world, g, &me.faction, &fid, w, log);
        }
        honour_blow(world, content, &raiders, &fid, blamed.as_deref() == Some(me.faction.as_str()), "raided", log);
        // Those at home are afraid of whom they blame; those away, furious.
        let by = blamed.clone().unwrap_or_default();
        let folk: Vec<(String, bool)> = world.characters.values().filter(|o| o.alive && o.faction == fid).map(|o| (o.id.clone(), o.place == here)).collect();
        for (id, home) in folk {
            let (kind, strength) = if home { ("fear", 55.0) } else { ("anger", 55.0) };
            feel(world, content, &id, kind, strength, &by, format!("{fname} raided by {}", if by.is_empty() { "unknown hands".to_string() } else { world.people_name(&by) }), log);
        }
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
        for d in &defenders {
            feel(world, content, d, "pride", 50.0, "", format!("drove off {}'s raid on {fname}", me.name), log);
        }
        let toll = raid_toll(atk, def, world.defense_at(&here, content), raiders.len(), false);
        for r in &raiders {
            hurt(world, content, r, toll as f32, &format!("the defenders of {fname}"), log);
        }
    }
    if masked {
        let by = blamed.as_deref().map_or("no people anyone knows".to_string(), |b| world.people_name(b));
        let how = if seen { "a mask was seen through" } else { "masked" };
        log.push_data(tick, "notice", Some(&here), &[], format!("{fname} lay the raid at the door of {by} ({how})."), json!({"news_for": fid}));
        if let Some(b) = &blamed {
            world.relate(b, &fid, -15);
        }
    } else if !world.is_hostile(&me.faction, &fid) {
        world.relate(&me.faction, &fid, -15);
    }
    if !masked || seen {
        for c in world.characters.values_mut().filter(|c| c.faction == fid && c.alive) {
            c.mind.relations.entry(cid.to_string()).or_default().shift(-2);
        }
    }
    Ok(())
}

/// Whether the caravan is at this place now.
pub fn caravan_here(world: &World, content: &Content, place: &str) -> bool {
    let d = &content.caravan;
    d.stay(world.tick).is_some() && (boats_at(world, content, place) || d.place_at(world.tick) == place) && !besieged_home(world, place)
}

/// The places where a harbour stands.
pub fn harbours(world: &World, content: &Content) -> Vec<String> {
    world.places.iter().filter(|(_, p)| p.buildings.iter().any(|b| content.buildings.get(&b.kind).is_some_and(|d| d.harbour))).map(|(k, _)| k.clone()).collect()
}

/// The places the caravan's boats or factors put in at besides the port: a harbour or a caravanserai.
pub fn calls(world: &World, content: &Content) -> Vec<String> {
    world.places.iter().filter(|(_, p)| p.buildings.iter().any(|b| content.buildings.get(&b.kind).is_some_and(|d| d.harbour || d.yard))).map(|(k, _)| k.clone()).collect()
}

/// Whether the caravan's boats alone are at `place`: the port, a harbour or a caravanserai, while the wagons are elsewhere.
pub fn boats_at(world: &World, content: &Content, place: &str) -> bool {
    let d = &content.caravan;
    d.place_at(world.tick) != place && (d.port == place || calls(world, content).iter().any(|h| h == place))
}

/// Whether the caravan buys at `place` while there: everywhere but the thieves' landing, unless `port_buys`
/// or a harbour stands there (chat note 214.1: four brothers built one at the Stair "to make overseas
/// captains pay", where it added nothing).
pub fn caravan_buys_at(world: &World, content: &Content, place: &str) -> bool {
    let d = &content.caravan;
    d.port_buys || place != d.port || d.place_at(world.tick) == place || calls(world, content).iter().any(|h| h == place)
}

/// Whether `place` is the home of a besieged people.
pub fn besieged_home(world: &World, place: &str) -> bool {
    world.factions.values().any(|f| f.besieged && f.home == place)
}

/// Roads from a people's home in two in three held by an enemy at war, at least one: then it is besieged.
pub const SIEGE_SHARE: (usize, usize) = (2, 3);

/// The places one road from a people's home that an enemy at war holds (its minions holding or
/// patrolling there, or the land its by occupation) with none of the home people's minions or folk
/// awake there, and how many roads there are.
pub fn siege_cut(world: &World, fid: &str) -> (Vec<String>, usize) {
    let Some(f) = world.factions.get(fid).filter(|f| world.places.contains_key(&f.home)) else { return (vec![], 0) };
    let roads: Vec<String> = world.roads_from(&f.home).into_iter().filter(|p| world.places.contains_key(p)).collect();
    let foes: Vec<&String> = world.factions.keys().filter(|e| world.is_hostile(e, fid)).collect();
    let cut = roads.iter().filter(|p| {
        let theirs = foes.iter().any(|e| !crate::creatures::holders(world, e, p).is_empty() || world.places[*p].occupier.as_deref() == Some(e.as_str()));
        let ours = !crate::creatures::holders(world, fid, p).is_empty() || world.characters.values().any(|c| c.alive && !c.asleep && c.faction == fid && &c.place == *p && !travelling(c));
        theirs && !ours
    }).cloned().collect();
    (cut, roads.len())
}

/// At dawn each believer of another people in a faith of the Tithe gives its founding people 2 coins
/// (as much as they hold): the founders gain by a faith spread abroad (Ossi, Nov 30 2026: founder
/// beliefs for the founding people, follower ones for all).
pub fn pilgrims(world: &mut World, log: &mut Log) {
    for name in world.faiths.keys().cloned().collect::<Vec<_>>() {
        let fid = crate::state::faith_people(world, &name);
        let per = if crate::state::holds(world, &name, "tithe") { 2 } else { 0 };
        if per == 0 || !world.factions.contains_key(&fid) {
            continue;
        }
        let (mut coins, mut from) = (0, 0);
        for c in world.characters.values_mut().filter(|c| c.alive && c.faith == name && c.faction != fid && c.coins > 0) {
            let give = per.min(c.coins);
            c.coins -= give;
            coins += give;
            from += 1;
        }
        if coins > 0 {
            let f = world.factions.get_mut(&fid).unwrap();
            f.treasury += coins;
            f.flow("pilgrims", coins as i64);
            let home = f.home.clone();
            let text = format!("{from} believers of {name} among other peoples send {coins} coins on the pilgrims' road to {}'s treasury.", f.name);
            log.push(world.tick, "pilgrims", Some(&home), &[], text);
        }
    }
}

/// The share of its roads an enemy must hold to besiege a people's home: half when an enemy's siege
/// works stand (BuildingDef besieges), else SIEGE_SHARE.
pub fn siege_share(world: &World, fid: &str) -> (usize, usize) {
    if world.factions.iter().any(|(e, f)| f.besieges && world.is_hostile(e, fid)) { (1, 2) } else { SIEGE_SHARE }
}

/// At dawn each people's home is found besieged or free, and the valley hears when it changes.
pub fn sieges(world: &mut World, log: &mut Log) {
    let tick = world.tick;
    for fid in world.factions.keys().cloned().collect::<Vec<_>>() {
        let (cut, roads) = siege_cut(world, &fid);
        let share = siege_share(world, &fid);
        let now = !cut.is_empty() && cut.len() * share.1 >= roads * share.0;
        let f = world.factions.get_mut(&fid).unwrap();
        if f.besieged == now {
            continue;
        }
        f.besieged = now;
        let (name, home) = (f.name.clone(), f.home.clone());
        let text = if now {
            format!("{name}'s home at {} is besieged: the enemy holds {} of its {roads} roads ({}). No other people trades at its market, its tax brings half, and its minions' keep is doubled until the roads are won back.", world.place_name(&home), cut.len(), cut.iter().map(|p| world.place_name(p)).collect::<Vec<_>>().join(", "))
        } else {
            format!("The siege of {name}'s home at {} is broken: its roads are open again.", world.place_name(&home))
        };
        log.push(tick, "siege", Some(&home), &[], text);
    }
}
