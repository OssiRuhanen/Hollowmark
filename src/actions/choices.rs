//! The day's list of what a character can do now.

use super::*;

/// The options shown to a character this turn. Only things that can succeed
/// right now are listed; plan hints (view.rs) cover what is missing.
pub fn choices(world: &World, content: &Content, cid: &str) -> Vec<Choice> {
    if crate::wyrm::is(&world.characters[cid]) {
        return crate::wyrm::choices(world, content, cid);
    }
    // At home the home's coins are spent as if carried (see `home_purse`): offer what they buy.
    let c = &Character { coins: world.characters[cid].coins + world.home_coins(&world.characters[cid]), ..world.characters[cid].clone() };
    // The held work for their keepers there, as one of them: gather, craft, their sites; talk or wait.
    let keeper = keepers(world, content, c);
    let held_by = keeper.as_ref().map(|k| Character { faction: k.clone(), chest: if *k == c.faction { c.chest.clone() } else { Bag::new() }, ..c.clone() });
    let c = held_by.as_ref().unwrap_or(c);
    let mut out = choices_free(world, content, cid, c);
    if let Some(k) = keeper {
        let theirs = |s: u64| world.places[&c.place].sites.iter().any(|x| x.id == s && x.faction.as_deref() == Some(k.as_str()));
        out.retain(|x| x.template["verb"].as_str().is_some_and(labour_verb) && !x.label.starts_with("drill ") && (x.template["verb"] != "work" || x.template["site"].as_u64().is_some_and(theirs)));
        // Roadman George, held with 3,139 coins for a bail of 1,268, sent "craft pay_bail" 3 times
        // (session 1992): the free option listed only others, so none could buy themselves out.
        if c.gaoled > world.tick && c.coins >= c.bail {
            out.push(Choice {
                label: format!("pay your own bail, {} coins to {}, and walk free (you have {})", c.bail, world.people_name(&k), c.coins),
                template: json!({"verb":"free","who":cid,"bail":true}),
                args: "",
            });
        }
    }
    out
}

pub(super) fn choices_free(world: &World, content: &Content, cid: &str, c: &Character) -> Vec<Choice> {
    let mut out = vec![];
    work_choices(world, content, c, &mut out);
    build_choices(world, content, c, &mut out);
    trade_choices(world, content, c, &mut out);
    fight_choices(world, content, c, &mut out);
    crime_choices(world, content, c, &mut out);
    command_choices(world, content, c, &mut out);
    order_choices(world, content, c, &mut out);
    crate::wyrm::seal_choices(world, c, &mut out);
    crate::wyrm::lair_choices(world, content, c, &mut out);
    crate::wyrm::tribute_choices(world, content, c, &mut out);
    if !held(world, c) {
        travel_choices(world, content, c, &mut out);
    }
    if holds_back(world, c) {
        let home = own_ground(world, c);
        out.retain(|x| !strikes_out(&x.template, home));
    }
    out.retain(|x| pass_bars(world, c, &x.template).is_none());
    let others = present(world, cid);
    let sick: Vec<&Character> = std::iter::once(c).chain(others.iter().copied()).filter(|o| o.fever.is_some()).collect();
    if let (Some(cure), false) = (fever_remedy(c, content), sick.is_empty()) {
        let names: Vec<String> = sick.iter().map(|o| if o.id == c.id { "yourself".to_string() } else { o.name.clone() }).collect();
        out.push(Choice {
            label: format!("tend a fever: {} (uses a {}; breaks {:.0}% of the time)", names.join(", "), content.item_name(&cure), cure_odds(world, c, content, &cure) * 100.0),
            template: json!({"verb":"tend","who":""}),
            args: "who",
        });
    }
    let hurt: Vec<String> = others.iter().filter(|o| o.health < 90.0 && o.fever.is_none()).map(|o| format!("{} (health {:.0})", o.name, o.health)).collect();
    if let (Some(cure), false) = (remedy(c, content), hurt.is_empty()) {
        out.push(Choice {
            label: format!("dress someone's wounds: {} (uses a {}; your herbalism heals x{:.1} what it heals its own bearer; ask a fee first)", hurt.join(", "), content.item_name(&cure), dressing(c, content)),
            template: json!({"verb":"tend","who":""}),
            args: "who",
        });
    }
    let sleepers: Vec<&str> = others.iter().filter(|o| o.asleep).map(|o| o.name.as_str()).collect();
    if let (Some(salts), false) = (rousing(c, content), sleepers.is_empty()) {
        out.push(Choice {
            label: format!("wake someone asleep here ({}) with your {}: before a thief robs or binds them", sleepers.join(", "), content.item_name(&salts)),
            template: json!({"verb":"tend","who":"","wake":true}),
            args: "who",
        });
    }
    if world.factions.get(&c.faction).is_some_and(|f| f.home == c.place) {
        for d in world.characters.values().filter(|d| d.spirit && !world.at_altar(d) && d.faction == c.faction) {
            let cost = &world.recall_cost(d);
            out.push(Choice {
                label: format!("call back the spirit of {} ({}): they rise here again, hurt (costs {} from your pack and the stockpile{})", d.name, crate::view::death(d), bag_text_coins(content, cost), if bag_has(&usable_bag(world, c), cost) { "" } else { "; not enough yet" }),
                template: json!({"verb":"recall","who":d.id}),
                args: "",
            });
        }
    }
    if c.place == world.altar {
        let price = world.altar_price();
        for d in world.characters.values().filter(|d| world.at_altar(d)) {
            out.push(Choice {
                label: format!("lay coins on the altar for {} ({} of {price} given; they rise here when it is full; you have {})", d.name, d.offered, c.coins),
                template: json!({"verb":"pray","who":d.id,"coins":price - d.offered}),
                args: "coins",
            });
        }
    }
    // A broken debt's tally sold where a counting house stands (Bob's idea, session 2194: two debts
    // of 500-570 coins broke past every counting house and were lost at the late hour).
    if let Some(fid) = debt_buyer(world, content, &c.place) {
        for k in world.contracts.iter().filter(|k| k.creditor == c.id && k.status == Deal::Broken && k.debtor != c.id) {
            let worth = debt_worth(world, content, &k.owed);
            out.push(Choice {
                label: format!("sell the tally of {}'s broken debt to {}'s counting house: {} coins now for its {worth}; they collect it from the debtor", world.char_name(&k.debtor), world.people_name(&fid), worth / 2),
                template: json!({"verb":"sell_debt","debt":k.id}),
                args: "",
            });
        }
    }
    // Amends for one's own theft, to the thief alone, while the grievance shuts that market to their people.
    for w in world.wrongs.iter().filter(|w| w.thief == c.id && w.until > world.tick && w.taken < w.by_force()) {
        let owed = grievance_owed(w);
        let (back, worth) = stolen_held(world, content, c, &w.from, owed);
        if worth == 0 && c.coins == 0 {
            continue;
        }
        let names: BTreeSet<String> = back.keys().map(|k| content.item_name(k)).collect();
        let back = match back.values().sum::<u32>() {
            0 => String::new(),
            n => format!("{n} goods you stole and still hold ({}) back at {worth} coins, then ", names.into_iter().take(3).collect::<Vec<_>>().join(", ")),
        };
        let shut = if world.holds_power(&c.faction, "smuggles") { "your smugglers' route trades past their shut market, but their folk may raid your store for it" } else { "their market and wagons are shut to your people till paid" };
        out.push(Choice {
            label: format!("make amends to {} ({owed} coins owed; {shut}): {back}coins from your purse (you have {}); paid in full, the grievance ends", world.people_name(&w.from), c.coins),
            template: json!({"verb":"amends","people":w.from,"coins":owed.saturating_sub(worth)}),
            args: "coins",
        });
    }
    // A price on a foe's head: shown to one with the coins and someone they deeply distrust.
    // Named with ids, as `target` takes one: Rufus is [rufus_], not to be guessed (session 1041).
    // Offered some 500 times in sessions 1744-1751 and set 0: it named the first three foes by id,
    // own folk among them (refused), never the price on a head nor that HUNTED brings a hunter.
    let mut foes: Vec<(i32, &Character)> = c.mind.relations.iter().filter(|(_, r)| r.trust <= -3).filter_map(|(id, r)| world.characters.get(id).map(|o| (r.trust, o))).filter(|(_, o)| o.alive && o.id != c.id && o.faction != c.faction).collect();
    // A thief caught this week leads: a masked hand took 1,388 coins from Ashford's store in three
    // nights and Adanneon was unmasked at it, while Ashford's two rich folk (2,779 and 8,180 coins)
    // never saw a bounty, shown only for blood or a plan of killing (session 1967).
    foes.sort_by_key(|(t, o)| (!known_thief(world, o), *t, std::cmp::Reverse(bounty_on(world, &o.id))));
    let foes: Vec<String> = foes.iter().take(3).map(|(_, o)| {
        let thief = if known_thief(world, o) { ", caught stealing" } else { "" };
        match bounty_on(world, &o.id) {
            0 => format!("{} [{}]{thief}", o.name, o.id),
            n if n < crate::creatures::HUNTED => format!("{} [{}]{thief}, {n}c, +{} for hunter", o.name, o.id, crate::creatures::HUNTED - n),
            n => format!("{} [{}]{thief}, {n}c", o.name, o.id),
        }
    }).collect();
    if c.coins >= BOUNTY_MIN && !foes.is_empty() {
        out.push(Choice {
            label: format!("set a bounty on a foe's head ({}): pay {BOUNTY_MIN}-{}c to the slayer, {}c total draws a hunter", foes.join("; "), c.coins, crate::creatures::HUNTED),
            template: json!({"verb":"bounty","target":"","coins":BOUNTY_MIN}),
            args: "target, coins",
        });
    }
    if let Some((fid, f)) = world.factions.iter().find(|(k, f)| f.home == c.place && **k != c.faction) {
        let mut backers = backers(world, c, fid);
        if backers.is_empty() && lured_by(world, c, fid) {
            backers.push("their agents' offer".into());
        }
        if !backers.is_empty() {
            out.push(Choice {
                label: format!("forswear {} and join {} ({} would take you in): {}", world.factions[&c.faction].name, f.name, backers.join(", "), if world.characters.values().any(|o| o.faction == c.faction && o.id != c.id) { "your people will count you a traitor" } else { "you are the last of them, and they end with it, their store left at their home" }),
                template: json!({"verb":"defect","to":fid,"oath":""}),
                args: "oath (the words you swear them)",
            });
        }
        // Their store on one's word, named with what it holds that one's own people's lacks.
        let limit = credit_limit(world, &c.id, fid);
        // Not into a full pack: Corvin Shadeblade, weight 191 of 120, asked Ashford's herbs on his word 4 times (session 2276).
        if limit > 0 && credit_of(world, &c.id, fid).is_none() && content.room(&c.inventory) > 0 {
            let own = world.factions.get(&c.faction).map(|f| &f.stockpile);
            let mut goods: Vec<(u32, &String, u32)> = f.stockpile.iter().filter(|(k, n)| **n > 0 && lendable(content, k) && own.is_none_or(|s| s.get(*k).copied().unwrap_or(0) < 5))
                .map(|(k, n)| (going_price(world, content, k).max(1), k, *n)).filter(|(p, _, _)| *p <= limit).collect();
            // What one's plan and goals name first (Raivo paid 100-270 coins for valley steel), then the dearest.
            let aims = aims_with_whisper(c);
            let named = |k: &str| aims.contains(&k.replace('_', " ")) || aims.contains(k) || aims.contains(&content.item_name(k).to_lowercase());
            goods.sort_by_key(|(p, k, _)| (!named(k), std::cmp::Reverse(*p)));
            // How many one's word covers: "12 amberheart log (200c)" read as the twelve's price, Velora asked 5, 257, then 12 of them on a 257 word (session 2372).
            let goods: Vec<String> = goods.iter().take(5).map(|(p, k, n)| format!("{} {p}c each (up to {} of {n})", content.item_name(k), (limit / p).min(*n))).collect();
            if !goods.is_empty() {
                out.push(Choice {
                    label: format!("take goods from {}'s store on your word (they trust you): up to {limit} coins' worth, repaid in 2 days with coins or goods, or your standing there is gone; it holds {}", f.name, goods.join(", ")),
                    template: json!({"verb":"credit","people":fid,"items":{}}),
                    args: "items {\"<item>\": n}",
                });
            }
        }
    }
    // Rest was chosen 146 times of 182 at full health, "before the theft", "before handling the
    // saw", as if it eased tiredness (session 481); three starved resting with food 2h off.
    let starving = world.has_needs(c) && [(c.hunger, 0), (c.thirst, 1)].iter().any(|(l, i)| *l >= 85.0 && !c.inventory.keys().any(|k| content.items.get(k).is_some_and(|d| if *i == 0 { d.hunger > 0 } else { d.thirst > 0 })));
    let unfed = if starving { "; you are starving and it does not feed you" } else { "" };
    // By day only the tired are offered sleep: naps at 8-13h awake were a third of all sleeps.
    let bedtime = crate::sim::is_night(world.tick) || crate::sim::is_night(world.tick + 2);
    let sleepy = c.tired >= if bedtime { 8.0 } else { TIRED };
    // Hester, Jaquki and Raivo waited 23 times "to sleep" with no sleep offered (session 580).
    // "Not sleep: 2h awake is too few" read as a wait to grow tired enough: Second-hand Mikey waited 17
    // times at 0-17h awake "before tired hands turn work dangerous", and 55 of 87 waits came before 14h (session 678).
    let awake = if sleepy { String::new() } else { format!("; {:.0}h awake, fresh until {TIRED:.0}h, too early to sleep", c.tired) };
    let on = match litter(world, content, c).filter(|_| c.fever.is_none() && c.health < crate::state::HURT) {
        Some((who, id, m)) => format!(" (+{m:.0} on {} {})", if who == c.id { "your".to_string() } else { format!("{}'s", world.char_name(&who)) }, content.item_name(id)),
        None => String::new(),
    };
    // The Quiet's "one silent hour" was kept hour after hour at Bloodbriar, each wait the first in
    // the model's eyes: Will waited 36 of his last 40 choices, Ted 23 and Jack 15 (session 771).
    let day_start = world.tick - hour_of(world.tick);
    let waited = waited_since(c, day_start);
    let waited = if waited >= 2 { format!("; you have waited {waited}h today already, and nothing came of it") } else { String::new() };
    // The Brotherhood rested and waited at Spice Isle as "four sober stockpile hours" for some 70
    // sessions (2330-2400), while any of their folk awake there, at work or not, watches the store.
    let watch = if world.factions.get(&c.faction).is_some_and(|f| f.home == c.place) { "; you watch the store even while working" } else { "" };
    let rest = if c.health < 100.0 { format!("rest: mends 3 health an hour{on}{unfed}{awake}{watch}") } else { format!("wait: does no work; only sleep eases tiredness{unfed}{awake}{watch}{waited}") };
    out.push(Choice { label: rest, template: json!({"verb":"rest","hours":1}), args: "hours 1-4" });
    if sleepy {
        let ((h, got), at) = (sleep_hours(world, content, c), bed(world, content, c).1);
        // Twelve hours on the bare ground were offered as resting Hester from 39h awake; it gave back 12 (lab).
        let rests = if got >= c.tired { "rests you".to_string() } else { format!("rests only {got:.0} of") };
        // Björn, at 5 health by the Archive's keepers, chose sleep there 4 times of 5 under its DANGER
        // line and was felled twice in his sleep (session 498).
        let beast = world.creatures.iter().filter(|m| m.place == c.place && m.faction.is_none()).filter_map(|m| content.wild.get(&m.kind)).find(|d| d.aggressive && !d.bounty && d.species != c.species);
        let beast = beast.map_or(String::new(), |d| format!(" (DANGER: {} here falls on sleepers; sleep elsewhere)", crate::combat::a(&d.name)));
        // Bob slept three times at Spice Isle beside Corvin Shadeblade, who had beaten him senseless
        // there, and was fallen on asleep each time, robbed of 34,793 coins (session 2332).
        let foe = c.mood.as_ref().filter(|m| m.kind == "anger").and_then(|m| world.characters.get(&m.target)).filter(|o| o.alive && o.place == c.place && !travelling(o));
        // Sessions 2318-2415: some 30 Pact folk slept at Spice Isle after robbing the Brotherhood's store,
        // caught or holding blood against its folk, and were slain asleep; Pete's anger named the people,
        // Shadeblade was hidden, so the line above never came (Cain died three times in a day).
        let host = world.factions.iter().find(|(id, f)| f.home == c.place && **id != c.faction);
        let why = host.and_then(|(hid, f)| {
            let theirs = |id: &str| world.characters.get(id).is_some_and(|o| o.alive && o.faction == *hid);
            if world.is_hostile(hid, &c.faction) {
                Some(format!("{}'s home, a people hostile to yours", f.name))
            } else if c.caught > 0 && world.tick < c.caught + 48 {
                Some(format!("{}'s home, and you were caught stealing {}h ago", f.name, world.tick - c.caught))
            } else if let Some(g) = c.grudges.iter().find(|g| theirs(&g.against)) {
                Some(format!("{}'s home, and you hold blood against {} of theirs", f.name, world.char_name(&g.against)))
            } else {
                c.mood.as_ref().filter(|m| m.kind == "anger" && (m.target == *hid || theirs(&m.target))).map(|m| format!("{}'s home, and you are angry with them ({})", f.name, m.cause))
            }
        });
        let beast = match (foe, why) {
            (Some(o), _) if beast.is_empty() => format!(" (DANGER: {} is here, your foe ({}), and may fall on you asleep; sleep elsewhere)", o.name, c.mood.as_ref().map_or("", |m| m.cause.as_str())),
            (None, Some(why)) if beast.is_empty() => format!(" (DANGER: this is {why}; their folk may fall on you asleep; sleep elsewhere)"),
            _ => beast,
        };
        out.push(Choice {
            label: format!("sleep {at}{beast}{}: {h}h {rests} your {:.0}h awake", if starving { " (you are starving: sleep does not feed you, nor mend you; get food or drink first)" } else { "" }, c.tired),
            template: json!({"verb":"sleep","hours":0}),
            args: "hours 1-12, or 0 until rested",
        });
    }
    // Inventing repeats itself when the wanted action does not exist (seen
    // with drainage work): once a day is enough for the makers to hear it.
    let invented_today = done_today(world, c, "invent something") > 0;
    covert_choices(world, content, c, &mut out);
    // Viihdyttäjä Aki, an entertainer, rested 36 hours of 147 with nothing to perform (sessions 170-172).
    let performed = done_today(world, c, "perform for");
    let ashore = sailors(world, content, &c.place);
    let drove = drovers(world, content, c);
    let tars = if ashore == 0 { String::new() } else { format!(" and the {ashore} sailors ashore") };
    let tars = if drove == 0 { tars } else { format!("{tars} and {drove} caravan drovers") };
    if performed < 2 && (ashore + drove > 0 || others.iter().any(|o| !o.asleep)) {
        let stage = world.places[&c.place].buildings.iter().filter_map(|b| content.buildings.get(&b.kind)).map(|d| d.loosens).max().unwrap_or(0);
        let stage = if stage == 0 { String::new() } else { format!(" and, on the stage here, talk freely {stage}h after") };
        out.push(Choice {
            label: format!("perform for those here{tars}, for trust and other peoples' tips; visitors it moves tire at half pace {}h{stage} (2h; performing {}{})", cheer_hours(c), skill_level(c, "performing"), match instrument(c, content) {
                Some((k, w)) => format!("; your {} plays {w}-fold", content.item_name(k)),
                None => String::new(),
            }),
            template: json!({"verb":"perform","act":""}),
            args: "act (what you perform, in a few words)",
        });
    }
    if skill_level(c, "performing") >= BALLAD && done_today(world, c, "sing a ballad") == 0 && others.iter().any(|o| !o.asleep) {
        out.push(Choice {
            label: match broadside(c, content) {
                Some((k, n)) => format!("sing a ballad of someone (2h; spends one {}, carried {}x as far)", content.item_name(&k), n + 1),
                None => "sing a ballad of someone (2h)".into(),
            },
            template: json!({"verb":"perform","act":"","of":"","mock":false}),
            args: "of (whom, or a people), act (the ballad, in a few words), mock (true to shame them)",
        });
    }
    // Another faith is offered only to one free to take it up: of none, or in doubt.
    let free = !world.faiths.contains_key(&c.faith) || c.conviction < DOUBT;
    if done_today(world, c, "preach") < 2 && others.iter().any(|o| !o.asleep && (free || o.faith != c.faith || !moved_today(o, &c.faith, world.tick))) {
        let other: Vec<String> = world.faiths.keys().filter(|f| free && **f != c.faith).take(3).map(|f| format!("\"{f}\"")).collect();
        let other = if other.is_empty() { String::new() } else { format!("; or take up {}", other.join(", ")) };
        let other = match crate::state::branch_followers(world, content, &c.id) {
            Some((elder, more)) => format!("{other}; or found a branch of {} under a name and teaching of its own, as {} who trust you above its elder {} would follow", c.faith, more.len(), world.char_name(&elder)),
            None => other,
        };
        let other = match c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get(k)).filter(|d| d.incense > 0).max_by_key(|d| d.incense) {
            Some(d) if !c.faith.is_empty() => format!("; burns one {} (+{}% to win each)", d.name, d.incense) + &other,
            _ => other,
        };
        out.push(Choice {
            label: if c.faith.is_empty() { format!("preach: found a faith with its teaching{other}") } else { format!("preach {} here (2h; believers give offerings{}){other}", c.faith, if church(world, content, &c.place).is_some() && [c.faith.as_str(), ""].contains(&church_faith(world, content, &c.place)) { "; this church may win others over" } else if c.inventory.iter().any(|(k, n)| *n > 0 && content.items.get(k).is_some_and(|d| d.wayside)) { "; your reliquary may win others over" } else { "" }) },
            template: if c.faith.is_empty() { json!({"verb":"preach","faith":"","teaching":"","gift":""}) } else { json!({"verb":"preach","faith":c.faith,"teaching":""}) },
            args: "faith (name), teaching (sermon or new creed), gift (new faith: work|sated|vigour|mend|fight)",
        });
    }
    // An offering, to a believer in a church of their faith, or one of its people's own that is free.
    if let Some(b) = church(world, content, &c.place).and_then(|id| world.places[&c.place].buildings.iter().find(|b| b.id == id)).filter(|_| !c.faith.is_empty() && c.coins >= 10 && done_today(world, c, "give an offering") == 0) {
        let own = church_faith(world, content, &c.place);
        let label = if own == c.faith {
            Some(format!("give an offering to the box of {} in this church (1h; it holds {}; your faith's sermons here feed the hungry from it, {ALMS} coins each)", c.faith, b.offerings))
        } else if own.is_empty() && b.faction.as_ref().is_none_or(|f| *f == c.faction) {
            Some(format!("give an offering and so consecrate this church to {} (1h): then only its sermons win souls here, and its box feeds the hungry they preach to", c.faith))
        } else {
            None
        };
        if let Some(label) = label {
            out.push(Choice { label, template: json!({"verb":"offering","coins":0}), args: "coins" });
        }
    }
    // Sanctuary is offered to one in danger: enemies or their minions here, or caught at a theft this week.
    let danger = others.iter().any(|o| !o.asleep && world.is_hostile(&o.faction, &c.faction))
        || world.creatures.iter().any(|m| m.place == c.place && m.faction.as_ref().is_some_and(|f| world.is_hostile(f, &c.faction)))
        || c.caught > 0 && world.tick < c.caught + 7 * 24;
    if danger && church(world, content, &c.place).is_some() {
        out.push(Choice {
            label: format!("take sanctuary in the church ({SANCTUARY_HOURS}h): none may seize you there, guards and holds pass you by, and whoever attacks you breaks the peace before everyone"),
            template: json!({"verb":"sanctuary"}),
            args: "",
        });
    }
    if let Some(b) = world.fires.iter().find(|b| b.place == c.place) {
        let wet = match fire_pump(world, content, c, &b.faction, &b.place) {
            Some((k, n)) => format!("; the {k} makes it count {n}"),
            None if c.inventory.get("water").copied().unwrap_or(0) >= 2 => "; your 2 water make it count twice".into(),
            None => String::new(),
        };
        // Fires burned out unquenched at the League's, the Library's and Ashford's (sessions 1620-1639).
        let pump = content.items.values().filter(|d| d.pumps > 0).max_by_key(|d| d.pumps).filter(|_| !wet.contains(" makes it count"))
            .map_or(String::new(), |d| format!("; a {} kept in the store would make each hour count {}", d.name, d.pumps))
            + &content.buildings.values().filter(|d| d.pumps > 0 && !wet.contains(" makes it count")).max_by_key(|d| d.pumps)
                .map_or(String::new(), |d| format!(", a {} raised here {}", d.name, d.pumps));
        let wet = format!("{wet}{pump}");
        // First, not 43rd of 44 where no one took it (session 1478).
        out.insert(0, Choice {
            label: format!("douse the fire burning {}'s home (1h{wet}): {} of {} hours of hands so far; unquenched it burns until {}", world.people_name(&b.faction), b.hands, world.weather.fire.hands, crate::state::clock(b.until)),
            template: json!({"verb":"douse"}),
            args: "",
        });
    }
    if let Some((k, p)) = dice(world, c, content).filter(|_| done_today(world, c, "throw dice") < 2 && c.coins > 0 && (ashore > 0 || others.iter().any(|o| !o.asleep))) {
        let loaded = if p > 0.5 { "; loaded, so each player may spot it (their investigation against your stealth): spotted, you pay every stake, lose the dice and are known as a cheat for a week" } else { "" };
        out.push(Choice {
            label: format!("throw dice with those here{tars} (1h): each awake one not hungry stakes up to `stake` coins (at most a tenth of their purse) against yours, one throw each; your {} win {:.0}% of throws{loaded}; twice a day", content.item_name(k), p * 100.0),
            template: json!({"verb":"dice","stake":5}),
            args: "stake (coins a throw)",
        });
    }
    // Spells at someone anywhere, shown only to those who can cast one now.
    let have = usable_bag(world, c);
    let spells: Vec<String> = content.spells.iter().filter(|(_, d)| !d.in_fight() && can_cast(content, c, d, &have).is_ok())
        .map(|(id, d)| format!("{id} ({}{}: {})", content.bag_text(&d.reagents), match d.effect.as_str() { "plant" => "; text", "forget" => "; about", _ => "" }, d.note)).collect();
    if !spells.is_empty() {
        out.push(Choice {
            label: format!("cast a spell at anyone in the valley, near or far (1h; unseen; a hallowed thing or devotion may turn it): {}", spells.join(", ")),
            template: json!({"verb":"cast","spell":"","target":""}),
            args: "spell, target (anyone), text (the thought, for grave_whisper), about (whom they forget, for veil_of_forgetting)",
        });
    }
    if !invented_today {
        out.push(Choice {
            label: "invent something the valley lacks, a tool, good, building or rite (makers may add it)".into(),
            template: json!({"verb":"invent","text":""}),
            args: "text",
        });
    }
    // A model can lock onto one reply: Mara deposited 18 candles she no longer
    // carried 20 times, her "why" each time saying she would stop (session 123).
    // A choice that failed three times today leaves the menu until tomorrow.
    let day_start = world.tick - hour_of(world.tick);
    let failed: Vec<String> = c.thoughts.iter().filter(|t| t.tick >= day_start && t.failed.is_some()).map(|t| choice_head(&t.action)).collect();
    out.retain(|ch| failed.iter().filter(|f| **f == choice_head(&ch.label)).count() < 3);
    // Mara kept her stall 61 times in session 156, moving the same 7 bandages
    // in and out; a fifth of all choices were stall keeping. A stall sells and
    // its till pays without its keeper, so three times a day is enough.
    // But a stall that sold out may be filled again: Tobias's bread sold out by
    // noon and he stood with 6 loaves while customers asked for them (session 255).
    // So may one ware sold out of several: with ale still out, Tobias was left only "take
    // goods back" and tried 5 times to restock his 10 loaves through it (session 447).
    let sold_out = world.stalls.get(&c.id).is_some_and(|st| st.goods.is_empty() || st.prices.keys().any(|k| !st.goods.contains_key(k) && c.inventory.contains_key(k)));
    let stalled = done_today(world, c, "keep your one stall");
    if stalled >= 3 && !sold_out {
        out.retain(|ch| ch.template["verb"] != "stall");
        // But goods may still come back off it: Rowena's 285 wheat sat on her full
        // stall while she failed 4 times to take wheat for her household from an
        // empty stockpile, no choice left that could reach it (session 267).
        if world.stalls.get(&c.id).is_some_and(|st| st.place == c.place) && content.room(&c.inventory) > 0 {
            out.push(Choice {
                label: "take goods back off your stall into your pack".into(),
                template: json!({"verb":"stall","take":{}}),
                args: "take {\"<item>\": n}",
            });
        }
    }
    out.retain(|ch| ch.template["owner"] == c.id.as_str() || set_aside(content, c, ch.template["verb"].as_str().unwrap_or("")).is_none());
    // A skill its player marked down is not offered (gathering and crafts are left out where listed).
    out.retain(|ch| match ch.template["verb"].as_str().unwrap_or("") {
        "perform" => !marked_down(c, "performing"),
        "preach" => !marked_down(c, "devotion"),
        "steal" => !marked_down(c, "stealing"),
        "poison" => !marked_down(c, "poisoning"),
        "investigate" | "pry" => !marked_down(c, "investigation"),
        "track" => !marked_down(c, "tracking"),
        _ => true,
    });
    // What one's trade, skills, plan and goals never touch is not offered: in sessions 464-466 a
    // council motion was picked 0 times in 1,453 offers, pulling down an idle building 0 in 1,219,
    // razing 0 in 895, setting terms 8 in 2,577, repairs 5 in 1,506 and upgrades 5 in 1,492, and
    // only the sleuth investigated. The night's plan names the rest. Teaching stays, which a lab
    // without it lost (13 to 0).
    // The first decision after a whisper may need a deed the night's plan never named.
    // Keep the rules above. Only skip the relevance filter, until the first reply in w.did.
    let fresh = c.whisper.as_ref().is_some_and(|w| w.answer.is_empty() && w.did.is_empty() && world.tick < w.tick + 24);
    let aims = aims_with_whisper(c);
    let means = |words: &[&str]| words.iter().any(|w| aims.contains(w));
    // Some deeds also open to one's path and people's course.
    let will = will(world, c);
    let wills = |words: &[&str]| words.iter().any(|w| will.contains(w));
    let skilled = |k: &str| top_skills(c).iter().any(|s| *s == k);
    let council_day = day_of(world.tick) % COUNCIL_EVERY == 0;
    let mender = trade_does(content, c, "repair");
    out.retain(|ch| fresh || match ch.template["verb"].as_str().unwrap_or("") {
        // The stage is the minstrel's, or theirs whom the plan or the voice sends to it: the Brotherhood's
        // players asked that only Velora and Seraphine perform, "they are thieves, not stage performers",
        // while all six stood at performing 73-91 and four played at the Stair with no plan saying so
        // (session 1303).
        // Whole words: "sing" hid in "promising" and kept Adanneon on the stage.
        "perform" => skilled("performing") || wills(&["perform", "song", " sing ", " sing,", "singing", "music", "ballad", "audience", " tips", "minstrel", " stage"]),
        // In w1's last 20 sessions nobody investigated: the robbed, who alone knew of an unseen
        // theft, never saw the option unless investigation was among their best skills.
        "investigate" => skilled("investigation") || means(&["investigat", "culprit", "who stole", "thief who"]) || robbed_here(world, c) || audits(c, content),
        // 22 of 27 keep a secret: prying is for a sleuth and for a plan that means to find something out.
        "pry" => skilled("investigation") || means(&["pry", "proof", "evidence", "find out", "learn what", "spy on", "papers", "suspect"]) || present(world, &c.id).iter().any(|o| o.loose_until > world.tick || o.drunk > 0),
        "spy" => skilled("investigation") || skilled("stealth") || wills(&["spy", "scout", "their stores", "their treasury", "their guards", "weak", "raid", "heist"]),
        // Never chosen in all of w1 while shown only to sleuths and sneaks and buying only eyes (to
        // session 1677): one with coin to spend at another people's home, or a thief, may want a way in.
        "bribe" => skilled("investigation") || skilled("stealth") || wills(&["spy", "bribe", "informant", "in my pay", "their secrets", "their plans", "inner circle", "inside"])
            // One of their inner circle draws on their store by credit instead (session 1789).
            || (c.coins >= 200 && (c.stole > 0 && world.tick < c.stole + 720 || world.factions.iter().any(|(f, x)| x.home == c.place && *f != c.faction && credit_limit(world, &c.id, f) == 0))),
        // An offer or a call waiting for a ruler's word is always shown.
        "propose" => ch.template["motion"] == "accept" || council_day || peace_foe(world, c).is_some() || means(&["council", "motion", "withdraw", "vote", "law", "decree", "statute", "forbid", "outlaw", "creed", "declare war", "war on", "war against", "peace", "allian", "allies", "treaty", "truce"]),
        "demolish" => means(&["tear down", "pull down", "demolish", "salvage", "abandon"]) || ch.template["building"] != 0 && means(&["relinquish", "give up", "household", "move my home", "move home", "new home"]),
        // Bob stood at Mirelake beside the Brotherhood's unguarded hideout, his scheme saying "burn",
        // his goal "sabotage", Nick's plan "attack the Brotherhood hideout", and none was offered it:
        // 20 sessions of war passed with no burning (session 1221). Schemes and whispers count too.
        // And an enemy's building on one's own people's land: the day told the Pact "burn what holds
        // it" of the Brotherhood's watch post at the Crossroads, and Pact folk passed it some 60 times
        // in sessions 1210-1235 with no burn offered, their plans being of home and harvest.
        "raze" => {
            let war = format!("{will} {}", c.mind.threads.iter().map(|t| format!("{} {}", t.aim, t.next)).collect::<String>()).to_lowercase();
            ["burn", "raze", "arson", "torch", "sabotage", "hideout", "raid", "strike", "attack"].iter().any(|w| war.contains(w))
                || world.places[&c.place].owner.as_ref() == Some(&c.faction)
        }
        "preach" => !c.faith.is_empty() || skilled("devotion") || c.professions.iter().any(|p| p == "priest") || means(&["faith", "believ", "preach", "worship", "sermon", "prophet", "convert"]) || world.faiths.keys().any(|f| aims.contains(&f.to_lowercase())),
        // Shown to all with a foe and the coins, it was set 0 times in 1,118 days (sessions 1295-1296).
        "bounty" => !c.grudges.is_empty() || means(&["bounty", "kill", "revenge", "vengeance", "avenge", "his head", "her head", "dead"])
            || ch.label.contains(", caught stealing"),
        "manage" => means(&["fee", "terms", "rent", "wage", "price"]),
        // A builder sees what of their people's here is worn to half: nobody mended unasked. A voice
        // asking it opens the line below 80%: the League's course said "mend our delapitated
        // structures" while 14 of its buildings at Isola stood at 50-73%, no repair offered (session 1719).
        "repair" => wills(&MEND_WORDS) || mender && world.places[&c.place].buildings.iter().any(|b| b.worn() && b.faction.as_deref() == Some(c.faction.as_str())),
        // A commission a people's pass asks of one is always shown where it is to be done.
        "upgrade" => means(&["upgrade", "\"build\""]) || commission(world, c, |p| p.build == format!("#{}", ch.template["building"])).is_some(),
        "build" if ch.template["building"] == "" => means(&["build", "foundation"]),
        _ => true,
    });
    crate::mood::first(world, content, c, &mut out);
    for ch in &mut out {
        ch.label = veil(world, c, &ch.label);
    }
    out
}

/// Whether one can cast a spell now: the skill for it, and its reagents in `have` (the pack in a
/// fight; at home also one's home and people's store, as a craft draws on them).
pub fn can_cast(content: &Content, c: &Character, d: &crate::content::SpellDef, have: &Bag) -> Result<(), String> {
    let lvl = skill_level(c, &d.skill);
    if lvl < d.min_skill {
        return Err(format!("{} wants {} {} (yours {lvl})", d.name, d.skill, d.min_skill));
    }
    if !bag_has(have, &d.reagents) {
        return Err(format!("{} burns {} from your pack, or at home from your people's store", d.name, content.bag_text(&d.reagents)));
    }
    Ok(())
}

/// Whether a spell is turned: a hallowed thing carried, or devotion against the caster's skill.
pub fn resists(content: &Content, caster: &Character, t: &Character, d: &crate::content::SpellDef) -> bool {
    let dev = skill_level(t, "devotion") as f64;
    crate::combat::hallowed(t, content).is_some() || rand::thread_rng().gen_bool(dev / (dev + skill_level(caster, &d.skill).max(1) as f64))
}

/// An idea that names a recipe the valley already has ("pit_saw", "Craft saw_planks from 2 wood",
/// sessions 1440-1479) is a plan to craft, not an invention: it cost two hours and made nothing.
pub fn known_recipe<'a>(content: &'a Content, text: &str) -> Option<&'a str> {
    text.split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_')).filter(|w| w.contains('_'))
        .find_map(|w| content.recipes.get_key_value(w).map(|(k, _)| k.as_str()))
}

/// A spell at someone anywhere in the valley, unseen: their mind read, a thought planted in it, or
/// someone made to fall out of it. Nagash's powers, open to any with the skill.
pub(super) fn cast(world: &mut World, content: &Content, cid: &str, spell: &str, target: &str, text: &str, about: &str, log: &mut Log) -> Result<(), String> {
    let tick = world.tick;
    let Some(d) = content.spells.get(spell) else {
        return Err(format!("no spell '{spell}'; known: {}", content.spells.keys().cloned().collect::<Vec<_>>().join(", ")));
    };
    if d.in_fight() {
        return Err(format!("{} is cast in a fight: name it as you attack (spell) or when one asks you to join", d.name));
    }
    let c = world.characters[cid].clone();
    can_cast(content, &c, d, &usable_bag(world, &c))?;
    let Some(t) = world.characters.get(target).filter(|t| t.alive && t.id != cid).cloned() else {
        return Err(format!("no one living called '{target}' to cast at"));
    };
    let text: String = text.trim().chars().take(200).collect();
    if d.effect == "plant" && text.is_empty() {
        return Err("say the thought to plant (text)".into());
    }
    if d.effect == "forget" && !world.characters.contains_key(about) {
        return Err("name whom they are to forget (about)".into());
    }
    consume(world, cid, &d.reagents);
    practice(tick, world.characters.get_mut(cid).unwrap(), &d.skill, 1.0);
    let at = format!("{:02}:00", hour_of(tick));
    if resists(content, &c, &t, d) {
        world.characters.get_mut(target).unwrap().mind.today.push_back(format!("{at} Something cold brushed against your mind, and you shut it out."));
        log.push(tick, "spell", None, &[cid, target], format!("{} casts {} at {}, but their mind is shut to it.", c.name, d.name, t.name));
        return Ok(());
    }
    let what = match d.effect.as_str() {
        "read" => {
            let goals: Vec<&str> = t.mind.goals.iter().map(|g| g.text.as_str()).collect();
            let thoughts: Vec<&str> = t.mind.memories.iter().rev().take(3).map(|m| m.text.as_str()).collect();
            let seen = format!("{at} You read {}'s mind. Secret aim: {}. Plan: {}. Goals: {}. On their mind: {}.", t.name,
                if t.secret.is_empty() { "none" } else { &t.secret }, if t.mind.plan.is_empty() { "none" } else { &t.mind.plan }, goals.join(" | "), thoughts.join(" | "));
            world.characters.get_mut(cid).unwrap().mind.today.push_back(seen.clone());
            seen
        }
        "plant" => {
            let o = world.characters.get_mut(target).unwrap();
            o.mind.today.push_back(format!("{at} A thought comes to you: {text}"));
            o.mind.memories.push(Memory { tick, text: text.clone() });
            format!("plants a thought in {}: \"{text}\"", t.name)
        }
        "forget" => {
            let (gone, gone_name) = (about.to_string(), world.char_name(about));
            let o = world.characters.get_mut(target).unwrap();
            o.mind.relations.remove(&gone);
            o.mind.memories.retain(|m| !m.text.contains(&gone_name));
            o.mind.today.retain(|l| !l.contains(&gone_name));
            o.mind.knowledge.retain(|k| !k.contains(&gone_name));
            o.mind.threads.retain(|th| !th.with.contains(&gone));
            format!("makes {} forget {gone_name}", t.name)
        }
        e => return Err(format!("{} does nothing ({e})", d.name)),
    };
    // Unseen: only the caster knows (and the viewer's god's eye).
    log.push(tick, "spell", None, &[cid], format!("{} casts {} at {}: {what}", c.name, d.name, t.name));
    Ok(())
}

/// Whether one of one's trades does `verb` (a builder repairs).
pub fn trade_does(content: &Content, c: &Character, verb: &str) -> bool {
    c.professions.iter().any(|p| content.professions.get(p).is_some_and(|d| d.verbs.iter().any(|v| v == verb)))
}

/// What one carries besides gear, said where it is given or stored: the night's plan
/// said "deposit 20 wheat" after the wheat was stored, and 42 deposits and 30 gifts
/// failed on goods no longer carried (sessions 163-165).
pub(super) fn goods_text(content: &Content, c: &Character) -> String {
    let goods = goods(content, c);
    if goods.is_empty() { "no goods, only gear".into() } else { content.bag_text(&goods) }
}

pub(super) fn goods(content: &Content, c: &Character) -> Bag {
    const GEAR: [&str; 6] = ["tool", "weapon", "armor", "shield", "ammo", "ward"];
    c.inventory.iter().filter(|(k, _)| content.items.get(*k).is_none_or(|d| !GEAR.contains(&d.kind.as_str()))).map(|(k, v)| (k.clone(), *v)).collect()
}

/// One's professions' skills, or before taking any up one's three best skills.
pub fn top_skills(c: &Character) -> Vec<&String> {
    // Two trades may share a skill: a baker and brewer both mill (Cerys, session 466).
    if !c.profession_skills.is_empty() {
        let mut top: Vec<&String> = vec![];
        for k in &c.profession_skills {
            if !top.contains(&k) {
                top.push(k);
            }
        }
        return top;
    }
    let mut top: Vec<(&String, &f32)> = c.skills.iter().collect();
    top.sort_by(|a, b| b.1.total_cmp(a.1));
    top.into_iter().take(3).map(|(k, _)| k).collect()
}

/// One's plan and goals in lower case, to find what they name.
pub fn aims(c: &Character) -> String {
    format!("{} {}", c.mind.plan, c.mind.goals.iter().map(|g| format!("{} {}", g.text, json!(g.targets))).collect::<String>()).to_lowercase()
}

/// Only for one's own choices. Other people may infer one's aims, never a private whisper.
pub(super) fn aims_with_whisper(c: &Character) -> String {
    let mut text = aims(c);
    if let Some(w) = &c.whisper {
        text.push_str(". ");
        text.push_str(&w.text.to_lowercase());
    }
    text
}

/// Words by which a plan, course, path or whisper asks for mending.
pub const MEND_WORDS: [&str; 4] = ["repair", "mend", "dilapid", "delapid"];

/// The plan and goals, and beside them what the voice asks: one's path, one's people's course and
/// the whisper still heard. The Pact's course asked group raids on the Brotherhood for 20 sessions,
/// the Brotherhood's to take everything of value, and none of it opened a day's option, as only the
/// plan and goals did: 0 bands and 0 raids (sessions 1207-1228).
pub fn will(world: &World, c: &Character) -> String {
    let course = world.factions.get(&c.faction).and_then(|f| f.course.as_ref()).map_or("", |l| l.text.as_str());
    let path = c.path.as_ref().map_or("", |p| p.text.as_str());
    format!("{} {path} {course}", aims_with_whisper(c)).to_lowercase()
}

/// Whom the plan, goals or a whisper mean to fight though their people is at peace with one's own:
/// no attack is offered on them and no band can be raised or joined until a war. The Brotherhood
/// planned a "Nagash raid" for five days at peace with Vel, waiting for all six to agree, and no
/// line said a war was wanted first (sessions 816-818).
pub fn peace_foe(world: &World, c: &Character) -> Option<(String, String)> {
    if !world.factions.contains_key(&c.faction) {
        return None;
    }
    // The foe and the blow in one sentence: Raivo's goals named Beard, his band's own, beside a fight.
    let all = aims_with_whisper(c);
    let fights: Vec<&str> = all.split(['.', ';', '!', '?', '\n']).filter(|s| ["attack", "raid", "kill", "slay", "fight", "assault", "ambush", "strike", "march on"].iter().any(|w| s.contains(w))).collect();
    let at_peace = |fid: &str| fid != c.faction && world.factions.contains_key(fid) && !world.is_hostile(fid, &c.faction);
    let named = |n: &str| n.len() >= 4 && fights.iter().any(|s| s.contains(&n.to_lowercase()));
    world.characters.values().filter(|o| o.alive && at_peace(&o.faction)).find(|o| o.name.split([' ', ',']).next().is_some_and(named)).map(|o| (o.name.split(',').next().unwrap_or(&o.name).to_string(), o.faction.clone()))
        .or_else(|| world.factions.iter().find(|(fid, f)| at_peace(fid) && named(&f.name)).map(|(fid, f)| (f.name.clone(), fid.clone())))
}

/// What an item goes for: the middle of the prices stalls in the valley ask, else its worth in
/// content. Worth alone put most goods at 0c in the answer to an offer: a comb of honey asked for
/// 2 coins looked fair, and four offers in five were turned down (sessions 469-473).
/// What of a debt's goods the debtor's purse and chest pay for at going prices, and the coins it
/// takes; coins owed and goods of no known price stay owed.
pub fn coin_for(world: &World, content: &Content, debtor: &str, owed: &Bag) -> (Bag, u32) {
    let Some(d) = world.characters.get(debtor).filter(|d| d.alive) else { return (Bag::new(), 0) };
    let mut funds = d.coins + d.chest.get(COINS).copied().unwrap_or(0);
    let (mut paid, mut coin) = (Bag::new(), 0);
    for (item, n) in owed.iter().filter(|(i, _)| *i != COINS) {
        let p = going_price(world, content, item);
        let m = if p == 0 { 0 } else { (*n).min(funds / p) };
        if m > 0 {
            funds -= m * p;
            coin += m * p;
            paid.insert(item.clone(), m);
        }
    }
    (paid, coin)
}

pub fn going_price(world: &World, content: &Content, item: &str) -> u32 {
    let worth = content.items.get(item).map_or(0, |d| d.value);
    // Session 1395: flax (worth 1) went from 2c to 70c on stalls, as the day told each holder to
    // ask the going price, the middle of what was asked; Archeon paid some 4,500 coins for it and
    // eight sales at a market that buys no flax failed. A cry past five times worth is a hope.
    let mut asked: Vec<u32> = world.stalls.values().filter_map(|s| s.prices.get(item).copied()).filter(|p| *p > 0 && *p <= (5 * worth).max(10)).collect();
    asked.sort();
    let mid = asked.get(asked.len() / 2).copied().unwrap_or(worth);
    // Session 1371: Raivo cried far-port spice at its 35c "going price" six times and sold none,
    // while the caravan's wagons, holding 1234 of it, sold it at 27c: none pays above the caravan.
    if world.caravan.stock.get(item).is_some_and(|n| *n > 0) && content.items.contains_key(item) { mid.min(caravan_asks(content, item)) } else { mid }
}

/// What one's goals' crafts, buildings and holdings still lack beyond what one can reach.
pub fn goal_short(world: &World, content: &Content, c: &Character) -> Bag {
    let have = usable_bag(world, c);
    let mut short = Bag::new();
    for t in c.mind.goals.iter().flat_map(|g| &g.targets) {
        let rite = t.craft.as_ref().and_then(|r| content.recipes.get(r));
        let craft = rite.map(|r| &r.inputs);
        // What one's people bring to a shared table is not bargained for among them.
        let table = rite.filter(|r| shared_table(r)).map(|r| rite_bag(world, c, r));
        let build = t.build.as_ref().and_then(|b| content.buildings.get(b)).map(|b| &b.cost);
        for (k, n) in craft.into_iter().chain(build).chain(t.have.as_ref()).flatten().filter(|(k, _)| *k != COINS) {
            let lack = n.saturating_sub(table.as_ref().unwrap_or(&have).get(k).copied().unwrap_or(0));
            if lack > 0 {
                let e = short.entry(k.clone()).or_insert(0);
                *e = (*e).max(lack);
            }
        }
    }
    short
}

/// Whether goods are worth naming to someone: food, drink and remedies, what
/// their plan or goals name, or what their best skills work with.
pub fn wanted(content: &Content, aims: &str, top: &[&String], k: &str) -> bool {
    content.items.get(k).is_some_and(|d| d.hunger > 0 || d.thirst > 0 || d.heal > 0 || aims.contains(&d.name.to_lowercase()))
        || aims.contains(k)
        || content.recipes.values().any(|r| top.contains(&&r.skill) && r.inputs.contains_key(k))
}

/// Upgrade, demolish and motions may name a building by its kind ("storehouse"):
/// it is one's own of that kind here, the lowest level first. The view lists
/// kinds, not the dozens of ids a town has. Manage too, one's own first: Father Cain's
/// {"building":"chapel"} failed 4 times to parse (session 660).
pub fn name_building(world: &World, content: &Content, c: &Character, choice: &Choice, args: &mut Value) {
    if !matches!(choice.template["verb"].as_str(), Some("upgrade" | "demolish" | "propose" | "manage")) {
        return;
    }
    // Named with its count as a list, ["Great Granary", 5]: 7 upgrades by Aurelia, Vittoria, Mikey and
    // Archeon failed as "expected u64" (sessions 2619-2635).
    if let Some(first) = args.get("building").and_then(Value::as_array).and_then(|a| a.first()).filter(|f| f.is_string()).cloned() {
        args["building"] = first;
    }
    let Some(s) = args.get("building").and_then(Value::as_str) else { return };
    if s.rsplit('#').next().is_some_and(|n| n.trim().parse::<u64>().is_ok()) {
        return;
    }
    // Apostrophes aside: Mikey's {"building":"smiths_guildhall"} for the smiths' guildhall failed 6 times (sessions 1925-1928).
    let key = |s: &str| norm(s).replace(['\'', '’'], "");
    // The label's count is no part of the name: "Great Granary x5", "Great Foundry x17" or "wheat farm x2"
    // failed 13 upgrades by 10 folk (ticks 226560-249850).
    let s = s.trim().rsplit_once(" x").filter(|(_, k)| !k.is_empty() && k.chars().all(|ch| ch.is_ascii_digit())).map_or(s, |(name, _)| name);
    let n = key(s);
    // To demolish, a foundation one laid comes before a finished building.
    let kind = |k: &str| key(k) == n || content.buildings.get(k).is_some_and(|d| key(&d.name) == n);
    if let Some(site) = world.places[&c.place].sites.iter().find(|x| choice.template["verb"] == "demolish" && x.started_by == c.id && kind(&x.kind)) {
        args["building"] = Value::from(site.id);
        return;
    }
    // One's own anywhere may be managed: Nick's {"building":"training_yard"} failed away from Bloodbriar (session 807).
    let own = world.places.values().flat_map(|p| &p.buildings).find(|b| choice.template["verb"] == "manage" && b.owner.as_deref() == Some(c.id.as_str()) && kind(&b.kind));
    // To upgrade, one that can still rise comes first: Garrick and Vaelith each named "bat roost" and got
    // their own at the top level (3), while Iven's at level 1 beside them was the one offered (session 1836).
    let topped = |b: &Building| choice.template["verb"] == "upgrade" && (content.buildings.get(&b.kind).is_some_and(|d| b.level >= d.top_level()) || stalled_upgrade(world, content, c, b));
    let pick = own.into_iter().chain(world.places[&c.place].buildings.iter())
        .filter(|b| kind(&b.kind))
        .min_by_key(|b| (topped(b), b.owner.as_deref() != Some(c.id.as_str()), b.faction.as_deref() != Some(c.faction.as_str()), b.level));
    if let Some(b) = pick {
        args["building"] = Value::from(b.id);
    }
}

/// Goods in the shapes models send them, as one bag: a list of bags, [{"coins":30},{"sword":1}]
/// (session 888: 2 offers failed), a bag wrapped as {"items":{"beeswax":1}} or one good as
/// {"item":"wood","count":5} (sessions 880-891: Ilyra's, Mara's, Beard's and Mikey's offers failed).
pub(super) fn one_bag(val: &Value) -> Value {
    // Goods named in a list, ["1 Bob's masterwork sea-silk cutpurse gloves", "quiver of wyrm-scale quarrels"], or
    // ticked off, {"28 bread": true, "2 water": ""}: 5 pickups of slain Bob's and others' goods failed as "could not
    // understand the arguments" in sessions 1819-1828. A count leading the name is its number, else one.
    let counted = |name: &str, n: Option<u64>| match name.trim().split_once(' ').and_then(|(k, rest)| Some((k.parse::<u64>().ok()?, rest))) {
        Some((k, rest)) => (rest.trim().to_string(), Value::from(n.unwrap_or(k))),
        None => (name.trim().to_string(), Value::from(n.unwrap_or(1))),
    };
    if let Some(list) = val.as_array().filter(|l| !l.is_empty() && l.iter().all(Value::is_string)) {
        return Value::Object(list.iter().filter_map(Value::as_str).map(|s| counted(s, None)).collect());
    }
    if let Some(o) = val.as_object().filter(|o| o.values().any(|n| n.is_boolean() || n.is_string())) {
        // "All" in a bag is no good but every one: {"all": true} and {"<item>": "all"} failed 6 pickups as
        // "nothing of that lies on the ground" (sessions 2380-2620); an empty bag lifts all there is.
        let every = |k: &str, n: &Value| matches!(k.trim(), "all" | "everything" | "<item>") && !n.is_u64();
        return Value::Object(o.iter().filter(|(k, n)| n.as_bool() != Some(false) && !every(k, n)).map(|(k, n)| match n {
            // The count and the name crossed, {"13": "charcoal", "2": "stone"}: Bennet's pickups, Velora's and
            // Ilyra's gifts, some 10 failures in sessions 2380-2620.
            Value::String(s) if k.trim().parse::<u64>().is_ok() && s.trim().parse::<u64>().is_err() => counted(&format!("{k} {s}"), None),
            Value::Bool(_) | Value::String(_) => counted(k, n.as_str().and_then(|s| s.trim().split(|ch: char| !ch.is_ascii_digit()).next()?.parse().ok())),
            _ => (k.clone(), n.clone()),
        }).collect());
    }
    let Some(list) = val.as_array().cloned().or_else(|| val.is_object().then(|| vec![val.clone()])) else { return val.clone() };
    if !list.iter().all(Value::is_object) {
        return val.clone();
    }
    let mut bag = serde_json::Map::new();
    for o in list.iter().filter_map(Value::as_object) {
        // With coins beside it too, {"items":{"tanned_leather":2},"coins":30} (session 897: Raivo's offer).
        let one = match (o.get("items").filter(|i| i.is_object()), o.get("item").and_then(Value::as_str)) {
            (Some(inner), _) => {
                let rest: serde_json::Map<String, Value> = o.iter().filter(|(k, _)| *k != "items").map(|(k, v)| (k.clone(), v.clone())).collect();
                one_bag(&Value::Array(vec![inner.clone(), Value::Object(rest)])).as_object().cloned().unwrap_or_default()
            }
            (_, Some(item)) => serde_json::Map::from_iter([(item.to_string(), o.get("count").or(o.get("amount")).or(o.get("price")).cloned().unwrap_or(Value::from(1)))]),
            _ => o.clone(),
        };
        for (item, n) in one {
            let had = bag.get(&item).and_then(Value::as_u64).unwrap_or(0);
            bag.insert(item, n.as_u64().map_or(n.clone(), |n| Value::from(had + n)));
        }
    }
    Value::Object(bag)
}

/// A treaty's clauses as the engine reads them: what fits a clause is kept, anything else (words, a
/// list, a key it has no clause for) goes into `terms` as words. Alban's peace motion failed 3 times
/// in session 1305 ("clauses" as a sentence or a list) and twice stood with his terms dropped unseen.
pub(super) fn clause_words(val: &Value) -> Value {
    fn walk(val: &Value, key: &str, out: &mut serde_json::Map<String, Value>, words: &mut Vec<String>) {
        let fits = match key {
            "daily" | "tribute" | "days" => val.is_u64(),
            "trade" | "union" => val.is_boolean(),
            "cede" | "claim" => val.as_array().is_some_and(|a| a.iter().all(Value::is_string)),
            "goods" | "wants" => val.as_object().is_some_and(|o| o.values().all(Value::is_u64)),
            "seal" => val.is_string(),
            _ => false,
        };
        match val {
            _ if fits => { out.insert(key.into(), val.clone()); }
            Value::String(s) if matches!(key, "cede" | "claim") => { out.insert(key.into(), json!([s])); }
            Value::Object(o) => o.iter().for_each(|(k, v)| walk(v, k, out, words)),
            Value::Array(a) => a.iter().for_each(|v| walk(v, key, out, words)),
            Value::Null => {}
            _ => {
                let v = val.as_str().map_or_else(|| val.to_string(), str::to_string);
                words.push(if key.is_empty() || key == "terms" { v } else { format!("{}: {v}", key.replace('_', " ")) });
            }
        }
    }
    let (mut out, mut words) = (serde_json::Map::new(), vec![]);
    walk(val, "", &mut out, &mut words);
    if !words.is_empty() {
        out.insert("terms".into(), Value::String(words.join("; ")));
    }
    Value::Object(out)
}

/// Merge model args into a choice template and parse the action.
/// The one "#id" an option's label lists beside `name`, when only one is.
pub(super) fn named_in_label(label: &str, name: &str) -> Option<u64> {
    let name = name.trim().trim_start_matches('#').trim().to_lowercase().replace('_', " ");
    if name.is_empty() {
        return None;
    }
    let mut ids = label.split([',', ';', ':', '(', ')']).filter(|seg| seg.to_lowercase().replace('_', " ").contains(&name)).filter_map(|seg| {
        seg.split_once('#')?.1.split(|ch: char| !ch.is_ascii_digit()).next()?.parse::<u64>().ok()
    });
    let id = ids.next()?;
    ids.all(|other| other == id).then_some(id)
}
