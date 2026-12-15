//! Councils, treaties, passes, aims, motions and grievances.

use super::*;

/// The hour of a council meeting, at its home; motions wait until then.
pub const COUNCIL_HOUR: u64 = 20;
/// Councils meet once a week: daily meetings turned into politicking (session 33).
pub const COUNCIL_EVERY: u64 = 7;

/// Do councils meet now? Weekly.
pub fn council_now(world: &World) -> bool {
    hour_of(world.tick) == COUNCIL_HOUR && day_of(world.tick) % COUNCIL_EVERY == 0
}

/// When a faction's next council meets, as the characters read it.
pub fn next_council(world: &World) -> String {
    let mut day = day_of(world.tick);
    if hour_of(world.tick) >= COUNCIL_HOUR {
        day += 1;
    }
    day = day.div_ceil(COUNCIL_EVERY) * COUNCIL_EVERY;
    format!("Day {day} {COUNCIL_HOUR}:00")
}

pub fn find_faction(world: &World, s: &str) -> String {
    // "crimson_pact", "the_grey_wardens", "ashfordfolk" all name a faction (wild session 87).
    let key = |x: &str| norm(x).trim_start_matches("the_").replace('_', "");
    let n = key(s);
    if let Some((k, _)) = world.factions.iter().find(|(k, f)| key(k) == n || key(&f.name) == n) {
        return k.clone();
    }
    // Velora's peace motion "to": "Pact" failed twice as "not another faction" (session 1287):
    // one word of a single people's name names it, unless it is someone's id. So do words around a
    // stray letter: "c_crimson_pact", "c_t_crimson_pact", "c_pact" failed 24 gifts and thefts (ticks 150,000-165,000).
    let s = norm(s);
    let want: Vec<&str> = s.split(|ch: char| !ch.is_alphanumeric()).filter(|w| w.len() > 2 && !matches!(*w, "the" | "them")).collect();
    let word = |f: &crate::state::Faction| {
        let name = f.name.to_lowercase();
        let words: Vec<&str> = name.split(|ch: char| !ch.is_alphanumeric()).collect();
        !want.is_empty() && want.iter().all(|w| words.contains(w))
    };
    let mut hits = world.factions.iter().filter(|(_, f)| word(f));
    match (hits.next(), hits.next()) {
        (Some((k, _)), None) if !world.characters.contains_key(&s) => k.clone(),
        _ => s,
    }
}

/// The construction a pay motion's "#id" names.
pub(super) fn site_named<'a>(world: &'a World, to: &str) -> Option<&'a Site> {
    let id = to.strip_prefix('#')?.parse::<u64>().ok()?;
    world.places.values().flat_map(|p| &p.sites).find(|s| s.id == id)
}

pub(super) fn offer_what(ally: bool, secret: bool, treaty: bool) -> String {
    if secret { "a secret alliance".into() } else if ally { "an alliance".into() } else if treaty { "a treaty".into() } else { format!("peace and a truce of {TRUCE_DAYS} days") }
}

pub(super) fn people_name<'a>(world: &'a World, fid: &'a str) -> &'a str {
    world.factions.get(fid).map_or(fid, |f| &f.name)
}

/// ", they paying 100 coins and asking 50" from the offering side; `to` names the other side.
pub(super) fn terms_text(give: u32, ask: u32, to: &str) -> String {
    match (give, ask) {
        (0, 0) => String::new(),
        (g, 0) => format!(", {g} coins paid to {to}"),
        (0, a) => format!(", {a} coins asked of {to}"),
        (g, a) => format!(", {g} coins paid to {to} and {a} asked of {to}"),
    }
}

/// Most a treaty may pay or ask a day, and run.
pub const TRIBUTE: u32 = 500;
pub const TREATY_DAYS: u32 = 360;

/// A treaty's clauses in words, its offerer called `we` and its answerer `them`.
pub fn clauses_text(world: &World, content: &Content, c: &Clauses, them: &str, we: &str) -> String {
    let lands = |ps: &[String]| ps.iter().map(|p| world.place_name(p)).collect::<Vec<_>>().join(", ");
    let mut parts = vec![];
    if c.daily > 0 {
        parts.push(format!("{} coins a day paid to {them}, whose folk spare our wagons", c.daily));
    }
    if c.tribute > 0 {
        parts.push(format!("{} coins a day asked of {them}, whose wagons our folk spare", c.tribute));
    }
    if c.trade {
        parts.push("no tax or toll on each other's people".to_string());
    }
    if !c.cede.is_empty() {
        parts.push(format!("{we} give up {}", lands(&c.cede)));
    }
    if !c.claim.is_empty() {
        parts.push(format!("{} asked of {them}", lands(&c.claim)));
    }
    if !c.goods.is_empty() {
        parts.push(format!("{we} hand over {} from our store", content.bag_text(&c.goods)));
    }
    if !c.wants.is_empty() {
        parts.push(format!("{} asked of {them}'s store", content.bag_text(&c.wants)));
    }
    if !c.terms.is_empty() {
        parts.push(format!("promising \"{}\"", c.terms));
    }
    if c.union {
        parts.push(format!("{we} and {them} become one people, the smaller folding into the larger with its folk, store, lands and home"));
    }
    if parts.is_empty() {
        return String::new();
    }
    let days = if c.days > 0 { format!(", for {} days", c.days) } else if c.standing() { ", until broken".to_string() } else { String::new() };
    let seal = if c.seal.is_empty() { String::new() } else { format!(", under the seal of {}", people_name(world, &c.seal)) };
    format!("; {}{days}{seal}", parts.join(", "))
}

/// Why `fid` may not offer `other` these clauses, if it may not: lands named must be the giver's
/// own and no people's home.
pub(super) fn clauses_bar(world: &World, content: &Content, fid: &str, other: &str, c: &Clauses) -> Option<String> {
    let homes: Vec<&str> = world.factions.values().map(|f| f.home.as_str()).collect();
    for (lands, whose) in [(&c.cede, fid), (&c.claim, other)] {
        for p in lands {
            let Some(place) = world.places.get(p) else { return Some(format!("there is no place '{p}'")) };
            if homes.contains(&p.as_str()) {
                return Some(format!("{} is a people's home and is not given in a treaty", place.name));
            }
            if place.owner.as_deref() != Some(whose) {
                return Some(format!("{} is not {}'s land", place.name, people_name(world, whose)));
            }
            // In war one asks only what one holds: land is won by occupying it (docs/factions.md).
            if whose == other && world.is_hostile(fid, other) && place.occupier.as_deref() != Some(fid) {
                return Some(format!("{} is not occupied by {}: at war a people asks only for land it has occupied", place.name, people_name(world, fid)));
            }
        }
    }
    for (goods, whose) in [(&c.goods, fid), (&c.wants, other)] {
        let store = &world.factions[whose].stockpile;
        if let Some((k, n)) = goods.iter().find(|(k, n)| store.get(*k).copied().unwrap_or(0) < **n) {
            return Some(format!("{}'s store holds {} {}, not {n}", people_name(world, whose), store.get(k).copied().unwrap_or(0), content.item_name(k)));
        }
    }
    if c.daily > TRIBUTE || c.tribute > TRIBUTE || c.days > TREATY_DAYS {
        return Some(format!("a treaty pays or asks at most {TRIBUTE} coins a day and runs at most {TREATY_DAYS} days"));
    }
    if !c.seal.is_empty() {
        let fee = world.notary(&c.seal, content);
        if fee == 0 || c.seal == fid || c.seal == other {
            return Some(format!("{} cannot seal it: only a third people with a notary's house seals a treaty", people_name(world, &c.seal)));
        }
        if !c.standing() {
            return Some("a seal binds only terms that run on (daily, tribute, trade or terms)".into());
        }
        if world.factions.get(fid).is_some_and(|f| f.treasury < fee) || world.factions.get(other).is_some_and(|f| f.treasury < fee) {
            return Some(format!("each side pays {} {fee} coins from its treasury to seal it", people_name(world, &c.seal)));
        }
    }
    None
}

/// What a treaty's clauses do once both peoples agree (`a` offered them, `b` accepted): lands and
/// their common buildings change hands, and terms that run on are kept as the pair's treaty.
pub(super) fn sign_clauses(world: &mut World, content: &Content, a: &str, b: &str, c: &Clauses) {
    let tick = world.tick;
    let fee = if c.standing() { world.notary(&c.seal, content) } else { 0 };
    for x in [a, b] {
        world.factions.get_mut(x).unwrap().treasury -= fee;
    }
    if let Some(n) = world.factions.get_mut(&c.seal) {
        n.treasury += 2 * fee;
    }
    for (goods, from, to) in [(&c.goods, a, b), (&c.wants, b, a)] {
        for (k, n) in goods {
            bag_take(&mut world.factions.get_mut(from).unwrap().stockpile, k, *n);
            bag_add(&mut world.factions.get_mut(to).unwrap().stockpile, k, *n);
        }
    }
    for (lands, from, to) in [(&c.cede, a, b), (&c.claim, b, a)] {
        for p in lands {
            let place = world.places.get_mut(p).unwrap();
            place.owner = Some(to.to_string());
            (place.occupier, place.taking) = (None, None);
            for bl in place.buildings.iter_mut().filter(|bl| bl.faction.as_deref() == Some(from) && bl.owner.is_none()) {
                bl.faction = Some(to.to_string());
            }
        }
    }
    if c.standing() {
        world.treaties.retain(|t| !((t.a == a && t.b == b) || (t.a == b && t.b == a)));
        let id = world.new_id();
        let until = (c.days > 0).then(|| tick + c.days as u64 * 24);
        world.treaties.push(Treaty { id, a: a.into(), b: b.into(), clauses: Clauses { cede: vec![], claim: vec![], goods: Bag::new(), wants: Bag::new(), ..c.clone() }, since: tick, until });
    }
}

/// Word of a treaty broken goes to every people, with the breaker's tally.
pub(super) fn tell_broken(world: &World, t: &Treaty, by: &str, other: &str, how: &str, log: &mut Log) {
    let n = world.factions[by].broken;
    let seal = if t.clauses.seal.is_empty() { String::new() } else { format!(", sealed by {}, who take their forfeit (it counts twice)", people_name(world, &t.clauses.seal)) };
    log.push(world.tick, "council", None, &[], format!("The {} {how} their treaty with {}{seal}: they have broken {n} treat{} now.", people_name(world, by), people_name(world, other), if n == 1 { "y" } else { "ies" }));
}

/// Each dawn treaties pay what they owe: a treasury that cannot breaks its treaty; one run its
/// days ends, and both hear.
pub fn treaty_dawn(world: &mut World, content: &Content, log: &mut Log) {
    let tick = world.tick;
    // Passes lapsed, or whose giver or holder is gone: an unspent commission's coins go back.
    let gone = |w: &World, p: &crate::state::Pass| (p.ends != 0 && p.ends <= tick) || !w.factions.contains_key(&p.by) || !(p.to.is_empty() || w.factions.contains_key(&p.to) || w.characters.get(&p.to).is_some_and(|c| c.alive));
    let (lapsed, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut world.passes).into_iter().partition(|p| gone(world, p));
    world.passes = kept;
    for p in lapsed {
        if let Some(f) = world.factions.get_mut(&p.by) {
            f.treasury += p.purse;
        }
    }
    for t in world.treaties.clone() {
        if t.until.is_some_and(|u| u <= tick) {
            world.treaties.retain(|x| x.id != t.id);
            for (x, y) in [(&t.a, &t.b), (&t.b, &t.a)] {
                log.push_data(tick, "council", None, &[], format!("Your treaty with {} has run its days and ends.", people_name(world, y)), json!({"news_for": x}));
            }
            continue;
        }
        for (payer, to, coins) in [(&t.a, &t.b, t.clauses.daily), (&t.b, &t.a, t.clauses.tribute)] {
            if coins == 0 || !world.factions.contains_key(to) {
                continue;
            }
            match world.factions.get_mut(payer) {
                Some(f) if f.treasury >= coins => {
                    f.treasury -= coins;
                    world.factions.get_mut(to).unwrap().treasury += coins;
                }
                _ => {
                    if let Some(t) = world.break_treaty(payer, to, content) {
                        tell_broken(world, &t, payer, to, &format!("fail to pay the {coins} coins a day of"), log);
                    }
                    break;
                }
            }
        }
    }
}

/// ", and commission them to raise a keep with our stores, 500 coins for its purse".
pub(super) fn commission_text(world: &World, content: &Content, build: &str, craft: &str, count: u32, coins: u32) -> String {
    if !craft.is_empty() {
        let pay = if coins > 0 { format!(", {coins} coins from the treasury paid out piece by piece") } else { String::new() };
        return format!(", and commission {count} x {craft} made at our stations from our store, into it{pay}");
    }
    if build.is_empty() {
        return String::new();
    }
    let what = match build.strip_prefix('#').and_then(|n| n.parse::<u64>().ok()) {
        Some(id) => world.places.values().flat_map(|p| &p.buildings).find(|b| b.id == id).map_or(format!("building #{id}"), |b| format!("the {} #{id} a level", content.building_name(&b.kind))),
        None => format!("a {}", content.building_name(build)),
    };
    let purse = if coins > 0 { format!(", {coins} coins from the treasury for its purse") } else { String::new() };
    format!(", and commission the raising of {what} with our stores{purse}")
}

/// A people takes back its passes to one person or a whole people: they lapse after a while to
/// leave in, and an unspent commission's coins come back.
pub(super) fn revoke_pass(world: &mut World, fid: &str, to: &str) -> String {
    let leave = world.tick + PASS_LEAVE;
    let mut back = 0;
    let mut n = 0;
    for p in world.passes.iter_mut().filter(|p| p.by == fid && (p.ends == 0 || p.ends > leave)) {
        let of = world.characters.get(&p.to).map_or(p.to.as_str(), |o| o.faction.as_str());
        if p.to == to || of == to || (to.is_empty() && p.site == 0 && p.done == 0) {
            p.ends = leave;
            back += std::mem::take(&mut p.purse);
            n += 1;
        }
    }
    world.factions.get_mut(fid).unwrap().treasury += back;
    match (n, back) {
        (0, _) => " No pass of ours was theirs.".into(),
        (_, 0) => format!(" It lapses in {PASS_LEAVE}h."),
        _ => format!(" It lapses in {PASS_LEAVE}h, and {back} coins unspent come back to the treasury."),
    }
}

pub fn motion_text(world: &World, content: &Content, m: &Motion) -> String {
    match m {
        Motion::Demolish { building } => {
            let kind = world.places.values().flat_map(|p| &p.buildings).find(|b| b.id == *building).map_or("building".to_string(), |b| content.building_name(&b.kind));
            format!("tear down the {kind} #{building}")
        }
        Motion::Pay { to, coins } => match site_named(world, to) {
            Some(s) => format!("pay {coins} coins from the treasury into the purse of the {} #{}", content.building_name(&s.kind), s.id),
            None => format!("pay {coins} coins from the treasury to {}", world.char_name(to)),
        },
        Motion::Terms { building, rule, fee, wage } => {
            let kind = world.places.values().flat_map(|p| &p.buildings).find(|b| b.id == *building).map_or("building".to_string(), |b| content.building_name(&b.kind));
            let who = match rule.as_str() { "" => "anyone", _ => "only its people" };
            format!("open the {kind} #{building} to {who} at {fee} coins a use, its repairers paid {wage} an hour")
        }
        Motion::Sell { building, to, coins } => {
            let kind = world.places.values().flat_map(|p| &p.buildings).find(|b| b.id == *building).map_or("building".to_string(), |b| content.building_name(&b.kind));
            format!("sell the {kind} #{building} to {} for {coins} coins", world.char_name(to))
        }
        Motion::Bounty { target, coins } => format!("set {coins} coins from the treasury on the head of {}", world.char_name(target)),
        Motion::Redress { from, thief, coins, give_up } => {
            let (them, t) = (people_name(world, from), world.true_name(thief));
            if *give_up {
                format!("answer {them}'s claim for what {t} stole from them ({coins} coins' worth) by giving {t} up to their gaol")
            } else {
                let before = world.characters.get(thief).and_then(|c| world.factions.get(&c.faction)).and_then(|f| f.thief_debts.get(thief)).filter(|d| d.claims > 0)
                    .map_or(String::new(), |d| format!("; we paid {} for {t}'s thefts already in {} claims", d.cost, d.claims));
                let allied = world.characters.get(thief).and_then(|c| world.factions.get(&c.faction)).is_some_and(|f| f.allies.contains(from));
                if !world.wrongs.iter().any(|w| w.from == *from && w.thief == *thief && w.until == 0) {
                    return format!("pay {them} late the {coins} coins they claimed for what {t} stole from them, from the treasury ({t} owes it back): their grievance ends, and their market and wagons open to us again");
                }
                format!("answer {them}'s claim for what {t} stole from them by paying them {coins} coins from the treasury, which {t} then owes it back, paid from their coins{before} (refused or left unanswered, they may take up to {} by force: their folk may raid our store for it, war or none, {t} known to all as a thief, and their market and wagons shut to us till paid{})", coins + coins / 2, if allied { "; and our alliance with them ends" } else { "" })
            }
        }
        Motion::Wergild { from, killer: by, victim, coins } => format!("pay {} the wergild for {}, whom {} of ours slew: {coins} coins from the treasury, and the blood ends (unpaid, their kin may raid our store for it, war or none)", people_name(world, from), world.char_name(victim), world.char_name(by)),
        Motion::War { faction } => format!("declare war on {}", world.factions.get(faction).map_or(faction.as_str(), |f| &f.name)),
        Motion::Peace { faction, give, ask, clauses } => format!("offer peace to {}{}{}", people_name(world, faction), terms_text(*give, *ask, "them"), clauses_text(world, content, clauses, "them", "we")),
        Motion::Ally { faction, give, ask, secret, clauses } => format!("offer {} to {}{}{}", if *secret { "a secret alliance" } else { "an alliance" }, people_name(world, faction), terms_text(*give, *ask, "them"), clauses_text(world, content, clauses, "them", "we")),
        Motion::Treaty { faction, give, ask, clauses } => format!("offer a treaty to {}{}{}", people_name(world, faction), terms_text(*give, *ask, "them"), clauses_text(world, content, clauses, "them", "we")),
        Motion::Break { faction } => format!("break the alliance and treaty with {}", people_name(world, faction)),
        Motion::Accept { from, ally, give, ask, secret, clauses, treaty } => {
            let what = offer_what(*ally, *secret, *treaty);
            format!("accept the offer of {what} from {}{}{}", people_name(world, from), terms_text(*give, *ask, "us"), clauses_text(world, content, clauses, "us", "they"))
        }
        Motion::JoinWar { ally, against, free: true } => format!("join our ally {}'s war against {}, which they made (no keeps the alliance)", people_name(world, ally), people_name(world, against)),
        Motion::JoinWar { ally, against, free: false } => format!("come to our ally {}'s defense against {}, who made war on them (no breaks the alliance)", people_name(world, ally), people_name(world, against)),
        Motion::Law { text, replaces: None } => format!("make it law: \"{text}\""),
        Motion::Law { text, replaces: Some(n) } => format!("rewrite law {n} as: \"{text}\""),
        Motion::Repeal { law } => format!("strike law {law} off the book"),
        Motion::Creed { text } => format!("make their creed: \"{text}\""),
        Motion::Aim { text, replaces: None } => format!("set the people an aim: \"{text}\""),
        Motion::Aim { text, replaces: Some(n) } => format!("rewrite aim {n} as: \"{text}\""),
        Motion::Tax { rate } => format!("set the tax on every sale at home to {rate} coins in a hundred, for the treasury"),
        // Old motions of levies no longer kept (the tithe and the caravan duty, removed Nov 10 2026): a state may still hold one.
        Motion::Tithe { .. } | Motion::Duty { .. } => "set a levy no longer kept".to_string(),
        Motion::Lever { said, .. } => said.clone(),
        Motion::Toll { coins } => format!("set the toll each outsider pays the treasury on coming into our home or past our watch posts to {coins} coins"),
        Motion::Pass { to, build, coins, craft, count } if to.is_empty() => format!("post work to anyone not at war with us{}: whoever takes it up holds our pass while it lasts", commission_text(world, content, build, craft, *count, *coins)),
        Motion::Pass { to, build, coins, craft, count } => format!("give {} our pass: on our land none of us lays hands on them, nor they on us or ours{}", world.char_name(to), commission_text(world, content, build, craft, *count, *coins)),
        Motion::Revoke { to } => format!("take back our pass from {} ({PASS_LEAVE}h to leave our land unharmed)", if to.is_empty() { "the work we posted".to_string() } else { world.char_name(to) }),
        Motion::Guards { count, kind, patrol } => match troop_recipe(content, kind) {
            Some((k, r)) => format!("{} {count} {}(s) from the treasury and stores to {} ({} each, and their keep each dawn)", if kind.is_empty() { "hire" } else { "muster" }, k.replace('_', " "), if *patrol { "patrol at war" } else { "guard home" }, bag_text_coins(content, &r.inputs)),
            None => format!("hire {count} guards"),
        },
    }
}

/// Whether one's night may put an aim forward: their people has none and none waits. Three Pact
/// members put three near-alike aims of winter food the same night, and all passed (lab, Oct 26).
/// Aims and aim motions that name no deed (set before deeds were asked) neither fill a slot nor wait.
pub fn may_aim(world: &World, c: &Character) -> bool {
    let deed = |t: &str| ["path:", "hall:", "trade:", "take:", "treasure"].iter().any(|k| t.trim_start().to_lowercase().starts_with(k));
    world.factions.get(&c.faction).is_some_and(|f| f.aims.iter().filter(|a| !a.deed.is_empty()).count() < AIMS && (f.governance != "despot" || c.leader)
        && !f.proposals.iter().any(|p| p.by == c.id || matches!(&p.motion, Motion::Aim { text, .. } if deed(text))))
}

/// An aim the night puts forward goes to the council as one's motion, or stands as a ruler's
/// decree: no member proposed one by day in a lab of 96 hours (Oct 26 2026).
/// Who sets how a people holds the others: its leader, or with none its first living member (the
/// night's chancellor), weighing what its voice beyond wishes.
pub fn chancellor(world: &World, c: &Character) -> bool {
    let Some(f) = world.factions.get(&c.faction) else { return false };
    let mut members = world.characters.values().filter(|o| o.alive && o.faction == c.faction);
    c.alive && (c.leader || !world.characters.values().any(|o| o.alive && o.faction == c.faction && o.leader) && members.next().is_some_and(|o| o.id == c.id)) && !f.home.is_empty()
}

pub fn night_aim(world: &mut World, content: &Content, cid: &str, v: &Value, log: &mut Log) {
    if let Some(m) = v.get("stances").and_then(|x| x.as_object()).filter(|_| chancellor(world, &world.characters[cid])) {
        let fid = world.characters[cid].faction.clone();
        for (other, st) in m {
            let other = find_faction(world, other);
            if world.set_stance(&fid, &other, st.as_str().unwrap_or("")) {
                let text = format!("{} holds {} as {} now.", world.factions[&fid].name, people_name(world, &other), world.stance(&fid, &other));
                log.push_data(world.tick, "council", None, &[cid], text, json!({"news_for": fid}));
            }
        }
    }
    let c = &world.characters[cid];
    // Cut at a word, past the deed's own words: at 160 letters the League's and the Pact's aims ended
    // "...the supplies Ashford needs, rat" on the council page (Nov 30 2026).
    let text = crate::view::short(v.get("people_aim").and_then(|x| x.as_str()).unwrap_or("").trim(), 220);
    if text.is_empty() || !may_aim(world, c) {
        return;
    }
    let (tick, fid, me, home) = (world.tick, c.faction.clone(), world.char_name(cid), world.factions[&c.faction].home.clone());
    if let Err(e) = aim_deed(world, content, &fid, &text) {
        world.characters.get_mut(cid).unwrap().last_failure = Some(format!("your people's aim \"{text}\" was not put forward -> {e}"));
        return;
    }
    let m = Motion::Aim { text, replaces: None };
    let what = motion_text(world, content, &m);
    if world.rules(c) {
        enact_law(world, content, &fid, cid, &m);
        log.push_data(tick, "council", Some(&home), &[cid], format!("{me} decrees for {}: {what}.", world.factions[&fid].name), json!({"news_for": fid}));
        return;
    }
    let id = world.new_id();
    let text = format!("{me} puts a motion #{id} to {}: {what}. The council votes at {}.", council_of(&world.factions[&fid].name), next_council(world));
    world.factions.get_mut(&fid).unwrap().proposals.push(Proposal { id, by: cid.into(), motion: m, why: String::new(), tick, ballots: BTreeMap::new() });
    log.push_data(tick, "council", Some(&home), &[cid], text, json!({"news_for": fid}));
}

/// The deeds an aim may name, as the night and a refused motion are told them.
pub const AIM_KINDS: &str = "path:<path> (its rank up 5), hall:<path> (its hall up a level), trade:<people id> (6 trades, deliveries, filled orders or oaths with them; an oath sworn in talk counts 1, kept 14 days 2 more), take:<place id> (hold it), treasure (one more treasure or relic in your hands)";

/// An aim's words as its deed and its why: "hall:forge: our smiths first" -> ("hall:forge", "our smiths first").
/// A free aim is refused: the engine never saw one kept, and councils set chores no verb does (the
/// Pact's "voluntary casualty-recovery circuit", voted in again when it lapsed, session 1833).
pub fn aim_deed(world: &World, content: &Content, fid: &str, s: &str) -> Result<(String, String), String> {
    let s = s.trim();
    let end = s.find(char::is_whitespace).unwrap_or(s.len());
    let (head, rest) = s.split_at(end);
    let head = head.trim_end_matches([':', ',', '.', ';', '-']).to_lowercase();
    let cut = |t: &str| t.trim().trim_start_matches([':', ',', ';', '-', '\u{2014}', ' ']).trim().to_string();
    let mut why = cut(rest);
    let (kind, mut target) = head.split_once(':').map_or((head.clone(), String::new()), |(k, t)| (k.to_string(), t.to_string()));
    // "hall: forge, for our smiths": the target is the next word.
    if target.is_empty() && kind != "treasure" {
        let end = why.find(char::is_whitespace).unwrap_or(why.len());
        target = why[..end].trim_end_matches([':', ',', '.', ';']).to_lowercase();
        why = cut(&why[end..]);
    }
    let deed = match kind.as_str() {
        "path" | "hall" if content.paths.contains_key(&target) => format!("{kind}:{target}"),
        "path" | "hall" => return Err(format!("there is no path '{target}'; the paths are {}", content.paths.keys().cloned().collect::<Vec<_>>().join(", "))),
        "trade" => {
            let o = find_faction(world, &target);
            if o == fid || !world.factions.contains_key(&o) {
                return Err(format!("'{target}' is no other people; name one by its id: {}", world.factions.keys().filter(|k| *k != fid).cloned().collect::<Vec<_>>().join(", ")));
            }
            format!("trade:{o}")
        }
        "take" => {
            let pid = find_place(world, &target);
            if !world.places.contains_key(&pid) {
                return Err(format!("there is no place '{target}' to take"));
            }
            if holds_place(world, fid, &pid) {
                return Err(format!("{} is yours already", world.place_name(&pid)));
            }
            format!("take:{pid}")
        }
        "treasure" => "treasure".into(),
        _ => return Err(format!("an aim names its deed first, then why in a sentence: {AIM_KINDS}")),
    };
    Ok((deed, why))
}

/// Whether a people holds a place: its own land not taken from it, or land it occupies.
pub(super) fn holds_place(world: &World, fid: &str, pid: &str) -> bool {
    world.places.get(pid).is_some_and(|p| p.occupier.as_deref() == Some(fid) || (p.owner.as_deref() == Some(fid) && p.occupier.is_none()))
}

/// Where an aim's deed stands now: a path's rank, its hall's level, a place held (1), treasures and relics held.
pub(super) fn aim_measure(world: &World, content: &Content, fid: &str, deed: &str) -> u32 {
    match deed.split_once(':') {
        Some(("path", p)) => world.path_rank(content, fid, p),
        Some(("hall", p)) => content.paths.get(p).map_or(0, |d| world.places.values().flat_map(|x| &x.buildings).filter(|b| b.kind == d.hall && b.faction.as_deref() == Some(fid)).map(|b| b.level).max().unwrap_or(0)),
        Some(("take", p)) => holds_place(world, fid, p) as u32,
        _ if deed == "treasure" => {
            let store: u32 = world.factions.get(fid).map_or(0, |f| f.stockpile.iter().filter(|(k, _)| content.items.get(*k).is_some_and(|d| d.treasure)).map(|(_, n)| *n).sum());
            store + world.holdings(fid).iter().filter(|(k, _)| content.items.get(*k).is_some_and(|d| d.renown > 0 && !d.treasure)).map(|(_, n)| *n).sum::<u32>()
        }
        _ => 0,
    }
}

/// An aim's deed done so far and what keeping it asks; None for an aim of no deed.
pub fn aim_progress(world: &World, content: &Content, fid: &str, a: &Law) -> Option<(u32, u32)> {
    if a.deed.is_empty() {
        return None;
    }
    let now = aim_measure(world, content, fid, &a.deed);
    Some(match a.deed.split(':').next() {
        Some("path") => (now.saturating_sub(a.base), AIM_RANKS),
        Some("trade") => (a.done, AIM_TRADES),
        Some("take") => (now, 1),
        _ => (now.saturating_sub(a.base), 1),
    })
}

/// An aim's deed in words, how far it is and the days left: "Smiths' Guildhall a level (0/1, 9 days left)".
pub fn aim_line(world: &World, content: &Content, fid: &str, a: &Law) -> String {
    let mut ready = String::new();
    let what = match a.deed.split_once(':') {
        // The open work of the path its store already holds, most ranks first: the Pact's faith +5 aim
        // lapsed while its pilgrims' road (faith 30, every good in store) stood laid nowhere 140 sessions,
        // told only to its builders' nights, never to who set the aim (uptake wake 2275).
        Some(("path", p)) => {
            let (rank, top, store) = (world.path_rank(content, fid, p), world.top_paths(content, fid), world.factions.get(fid).map(|f| &f.stockpile));
            ready = content.buildings.iter().filter(|(k, d)| d.path.as_deref() == Some(p) && d.path_rank > 0 && d.path_rank <= rank && d.max_level < 999
                && !world.places.values().flat_map(|x| &x.buildings).any(|b| &b.kind == *k && b.faction.as_deref() == Some(fid))
                && store.is_some_and(|s| World::priced(content, d, 0, &top).iter().all(|(i, n)| s.get(i).copied().unwrap_or(0) >= *n)))
                .max_by_key(|(_, d)| d.ranks.max(1)).map_or(String::new(), |(_, d)| format!("; {} adds {} a level, laid nowhere, all in store", d.name, d.ranks.max(1)));
            format!("{p} path rank +{AIM_RANKS}")
        }
        Some(("hall", p)) => format!("{} a level", content.paths.get(p).map_or(p.to_string(), |d| content.building_name(&d.hall))),
        Some(("trade", o)) => format!("{AIM_TRADES} trades, deliveries, filled orders or oaths with {}", people_name(world, o)),
        Some(("take", p)) => format!("hold {}", world.place_name(p)),
        _ if a.deed == "treasure" => "one more treasure or relic".into(),
        _ => return a.text.clone(),
    };
    let left = AIM_DAYS.saturating_sub(world.tick.saturating_sub(a.since) / 24);
    let (have, need) = aim_progress(world, content, fid, a).unwrap_or((0, 1));
    format!("{what} ({have}/{need}, {left} days left{ready})")
}

/// At dawn an aim whose deed is done is kept: renown for its people and pride for its folk. One older
/// than AIM_DAYS lapses, shaming who set it, and the night may put a fresh one in its place. An aim
/// that names no deed (set before deeds were asked) is set down.
pub fn aims_fade(world: &mut World, content: &Content, log: &mut Log) {
    let tick = world.tick;
    let mut felt: Vec<(String, &str, String, String)> = vec![];
    for fid in world.factions.keys().cloned().collect::<Vec<_>>() {
        // An aim motion most of its living folk voted yes on in their nights carries now: councils meet
        // weekly, and an aim put forward waited up to 7 of its 20 days for one (the well, session 1430).
        let folk = world.characters.values().filter(|o| o.alive && o.faction == fid).count();
        let carried: Vec<Proposal> = world.factions[&fid].proposals.iter().filter(|p| matches!(p.motion, Motion::Aim { .. })
            && 2 * (p.ballots.values().filter(|y| **y).count() + !p.ballots.contains_key(&p.by) as usize) > folk).cloned().collect();
        for p in carried {
            world.factions.get_mut(&fid).unwrap().proposals.retain(|x| x.id != p.id);
            let what = motion_text(world, content, &p.motion);
            if enact_law(world, content, &fid, &p.by, &p.motion) {
                let text = format!("Most of {} have voted yes, and motion #{} carries before the council meets: {what}.", world.factions[&fid].name, p.id);
                log.push_data(tick, "aim_set", Some(&world.factions[&fid].home), &[&p.by], text, json!({"news_for": fid}));
            }
        }
        let (name, home, aims) = { let f = &world.factions[&fid]; (f.name.clone(), f.home.clone(), f.aims.clone()) };
        let mut stay = vec![];
        for a in aims {
            let line = aim_line(world, content, &fid, &a);
            let (kind, text) = match aim_progress(world, content, &fid, &a) {
                None => ("council", format!("{name}'s aim is set down, as it names no deed: {}", a.text)),
                Some((have, need)) if have >= need => {
                    *world.factions.get_mut(&fid).unwrap().glory.entry("aims kept".into()).or_default() += AIM_GLORY;
                    // The aim's words alone: its tally and days left stood in every day view a week.
                    let what = line.split(" (").next().unwrap_or(&line);
                    for m in world.characters.values().filter(|o| o.alive && o.faction == fid) {
                        felt.push((m.id.clone(), "pride", String::new(), format!("{name} kept its aim: {what}")));
                    }
                    ("aim_kept", format!("{name} keeps its aim, {line}, and wins {AIM_GLORY} renown."))
                }
                Some(_) if tick.saturating_sub(a.since) > AIM_DAYS * 24 => {
                    felt.push((a.by.clone(), "shame", fid.clone(), format!("the aim you set {name} lapsed unmet: {line}")));
                    ("aim_failed", format!("{name} fails its aim, {line}: {}", a.text))
                }
                Some(_) => {
                    stay.push(a);
                    continue;
                }
            };
            log.push_data(tick, kind, Some(&home), &[], text, json!({"news_for": fid}));
        }
        // A motion of an aim with no deed, put before deeds were asked, would only fail at the council.
        let props = std::mem::take(&mut world.factions.get_mut(&fid).unwrap().proposals);
        let props: Vec<Proposal> = props.into_iter().filter(|p| !matches!(&p.motion, Motion::Aim { text, .. } if aim_deed(world, content, &fid, text).is_err())).collect();
        let f = world.factions.get_mut(&fid).unwrap();
        (f.aims, f.proposals) = (stay, props);
    }
    for (who, kind, target, cause) in felt {
        feel(world, content, &who, kind, 60.0, &target, cause, log);
    }
}

/// Write a law into a people's book, or strike one off; false when it cannot be done. An aim is
/// set with where its deed stands now and who set it (`by`).
pub(super) fn enact_law(world: &mut World, content: &Content, fid: &str, by: &str, m: &Motion) -> bool {
    let tick = world.tick;
    let aim = match m {
        Motion::Aim { text, .. } => match aim_deed(world, content, fid, text) {
            Ok((deed, why)) => Some(Law { base: aim_measure(world, content, fid, &deed), text: if why.is_empty() { deed.clone() } else { why }, deed, since: tick, done: 0, by: by.into() }),
            Err(_) => return false,
        },
        _ => None,
    };
    let f = world.factions.get_mut(fid).unwrap();
    match m {
        Motion::Law { text, replaces: None } if f.laws.len() < LAWS => f.laws.push(Law { text: text.clone(), since: tick, ..Default::default() }),
        Motion::Law { text, replaces: Some(n) } if (1..=f.laws.len()).contains(n) => f.laws[n - 1] = Law { text: text.clone(), since: tick, ..Default::default() },
        Motion::Repeal { law } if (1..=f.laws.len()).contains(law) => {
            f.laws.remove(law - 1);
        }
        Motion::Creed { text } => f.creed = text.clone(),
        Motion::Aim { replaces: None, .. } => {
            f.aims.retain(|a| !a.deed.is_empty());
            if f.aims.len() >= AIMS {
                f.aims.remove(0);
            }
            f.aims.push(aim.unwrap());
        }
        Motion::Aim { replaces: Some(n), .. } if (1..=f.aims.len()).contains(n) => f.aims[n - 1] = aim.unwrap(),
        _ => return false,
    }
    true
}

/// Take a building down; half its cost comes back to its owner's stockpile
/// (or the ground when that is elsewhere, or when someone salvages it).
pub fn tear_down(world: &mut World, content: &Content, here: &str, building: u64, salvage: bool) -> Bag {
    let place = world.places.get_mut(here).unwrap();
    let Some(b) = place.buildings.iter().find(|x| x.id == building).cloned() else { return Bag::new() };
    place.buildings.retain(|x| x.id != building);
    place.resources.retain(|r| r.building != Some(building));
    // A home's stash falls where it stood: Edda pulled down her own house and its bread and coins
    // were gone (engine review, Oct 22).
    for (k, v) in &b.stash {
        bag_add(&mut place.ground, k, *v);
    }
    world.orphaned_upgrades(here, content);
    let back: Bag = content.buildings[&b.kind].cost.iter().map(|(k, v)| (k.clone(), v / 2)).filter(|(_, v)| *v > 0).collect();
    // An owner's salvage lies on the ground for them, not in the common store.
    match b.faction.as_ref().and_then(|fid| world.factions.get_mut(fid)).filter(|f| f.home == here && b.owner.is_none() && !salvage) {
        Some(f) => back.iter().for_each(|(k, v)| bag_add(&mut f.stockpile, k, *v)),
        None => back.iter().for_each(|(k, v)| bag_add(&mut world.places.get_mut(here).unwrap().ground, k, *v)),
    }
    back
}

/// Why a people may not now make war on, peace with or an alliance with another, if they may not.
pub(super) fn diplomacy_bar(world: &World, fid: &str, other: &str, what: &str) -> Option<String> {
    let Some(o) = world.factions.get(other).filter(|_| other != fid) else { return Some("that people is gone".into()) };
    let f = &world.factions[fid];
    let (war, allied) = (f.hostile.iter().any(|h| h == other), f.allies.iter().any(|h| h == other));
    match what {
        "war" if war => Some(format!("you are already at war with {}", o.name)),
        "war" if allied => Some(format!("{} are your allies; break the alliance first", o.name)),
        "peace" if !war => Some(format!("you are not at war with {}", o.name)),
        "treaty" if war => Some(format!("you are at war with {}; offer peace, which may carry the same terms", o.name)),
        "ally" if war => Some(format!("you are at war with {}; make peace first", o.name)),
        "ally" if allied => Some(format!("{} are your allies already", o.name)),
        _ => None,
    }
}

/// Word of an alliance sworn or broken: a secret one to its two peoples only, an open one to all.
pub(super) fn tell_pact(world: &World, a: &str, b: &str, text: String, log: &mut Log) {
    if world.factions[a].secret.iter().any(|x| x == b) {
        for f in [a, b] {
            log.push_data(world.tick, "council", None, &[], text.clone(), json!({"news_for": f}));
        }
    } else {
        log.push(world.tick, "council", None, &[], text);
    }
}

/// War before a truce's day breaks the peace's word before the whole valley, as a sealed treaty
/// counts: the Pact and the Brotherhood each wanted war under theirs, 13 motions refused with no
/// way through (sessions 1012-1029).
pub(super) fn break_truce(world: &mut World, by: &str, other: &str, log: &mut Log) {
    let Some(t) = world.truce(by, other) else { return };
    let f = world.factions.get_mut(by).unwrap();
    f.broken += 2;
    let n = f.broken;
    log.push(world.tick, "council", None, &[], format!("The {} break the truce of their peace with {} before its day (Day {}): a broken word that counts twice; they have broken {n} treaties now.", people_name(world, by), people_name(world, other), day_of(t)));
}

/// A war's allies on both sides are called to it: each one's council (or ruler) answers; one in
/// truce with the foe is not called. An alliance is for defense: the allies of `b`, made war on by
/// `a`, must come or break it; `a`'s own allies choose freely (the user, Nov 16 2026: the
/// Brotherhood's allies loved the Pact it fought, and Ashford's refusal broke their alliance).
pub(super) fn call_allies(world: &mut World, a: &str, b: &str, by: &str, log: &mut Log) {
    let tick = world.tick;
    for (side, foe, free) in [(a, b, true), (b, a, false)] {
        let called: Vec<String> = world.factions[side].allies.iter().filter(|x| *x != foe && world.truce(x, foe).is_none() && diplomacy_bar(world, x, foe, "war").is_none()).cloned().collect();
        for x in called {
            let id = world.new_id();
            let call = Motion::JoinWar { ally: side.to_string(), against: foe.to_string(), free };
            world.factions.get_mut(&x).unwrap().proposals.push(Proposal { id, by: by.to_string(), motion: call, why: String::new(), tick, ballots: BTreeMap::new() });
            let text = if free {
                format!("Your allies {} made war on {} and ask you to join it: your {} answers, and refusing keeps the alliance.", people_name(world, side), people_name(world, foe), council_of(&world.factions[&x].name))
            } else {
                format!("{} made war on your allies {}, who call you to their defense: your {} answers, and refusing breaks the alliance.", people_name(world, foe), people_name(world, side), council_of(&world.factions[&x].name))
            };
            log.push_data(tick, "council", None, &[], text, json!({"news_for": x}));
        }
    }
}

/// Count a meeting's votes and carry out what passed. A motion passes with
/// more yes than no and at least two yes (one in a faction of one).
pub fn settle_motions(world: &mut World, content: &Content, fid: &str, votes: &BTreeMap<u64, (u32, u32)>, log: &mut Log) {
    let tick = world.tick;
    let members = world.characters.values().filter(|c| c.alive && c.faction == fid).count() as u32;
    let f = world.factions.get_mut(fid).unwrap();
    let (mut decided, waiting): (Vec<Proposal>, Vec<Proposal>) = std::mem::take(&mut f.proposals).into_iter().partition(|p| votes.contains_key(&p.id));
    // Repeals go last, the highest law first: repealing laws 2 and 3 at one meeting struck 2 and then 4.
    decided.sort_by_key(|p| match p.motion { Motion::Repeal { law } => (1, std::cmp::Reverse(law)), _ => (0, std::cmp::Reverse(0)) });
    f.proposals = waiting;
    let (name, home) = (f.name.clone(), f.home.clone());
    let head = if name.starts_with("The ") { format!("{name} council") } else { format!("The {name} council") };
    for p in decided {
        // Folded into another people by a union passed before this one.
        if !world.factions.contains_key(fid) {
            break;
        }
        let (yes, no) = votes[&p.id];
        let what = motion_text(world, content, &p.motion);
        if yes <= no || yes < 2.min(members) {
            log.push_data(tick, "council", Some(&home), &[&p.by], format!("{} rejects motion #{} to {what} ({yes} for, {no} against).", head, p.id), json!({"news_for": fid}));
            match &p.motion {
                Motion::Accept { from, .. } => log.push_data(tick, "council", None, &[], format!("The {name} refuse your offer."), json!({"news_for": from})),
                Motion::Wergild { from, victim, .. } => log.push_data(tick, "wergild", None, &[], format!("{} refuse the wergild for {}: your kin may take it from their store by raid.", people_name(world, fid), world.char_name(victim)), json!({"news_for": from, "wergild": "refused"})),
                Motion::JoinWar { ally, against, free: true } => {
                    log.push_data(tick, "council", None, &[], format!("The {name} stay out of your war against {}; the alliance stands.", people_name(world, against)), json!({"news_for": ally}));
                }
                // A call to defense refused breaks the alliance, and the valley hears of it.
                Motion::JoinWar { ally, against, free: false } => {
                    let text = format!("The {name} refuse {}'s call to war against {}, and their alliance is broken.", people_name(world, ally), people_name(world, against));
                    tell_pact(world, fid, ally, text, log);
                    world.ally(fid, ally, false, false);
                }
                _ => {}
            }
            continue;
        }
        let mut done = format!("{} passes motion #{} to {what} ({yes} for, {no} against).", head, p.id);
        match &p.motion {
            Motion::Demolish { building } => {
                let back = tear_down(world, content, &home, *building, false);
                done += &format!(" {} is salvaged.", content.bag_text(&back));
            }
            Motion::Tax { rate } => world.factions.get_mut(fid).unwrap().tax = *rate,
            Motion::Tithe { .. } | Motion::Duty { .. } => {}
            Motion::Toll { coins } => world.factions.get_mut(fid).unwrap().toll = *coins,
            // Tried on a copy when it was put; what changed since may still undo it.
            Motion::Lever { kind, text, .. } => {
                if let Err(e) = crate::economy::lever(world, content, fid, kind, text, log) {
                    done += &format!(" It comes to nothing: {e}.");
                }
            }
            Motion::Guards { count, kind, patrol } => done += &hire_guards(world, content, fid, *count, kind, *patrol),
            Motion::Pass { to, build, coins, craft, count } => {
                let f = world.factions.get_mut(fid).unwrap();
                if f.treasury < *coins {
                    done += &format!(" It comes to nothing: the treasury holds only {} coins.", f.treasury);
                } else {
                    f.treasury -= coins;
                    let id = world.new_id();
                    world.passes.push(crate::state::Pass { id, by: fid.to_string(), to: to.clone(), build: build.clone(), craft: craft.clone(), count: *count, purse: *coins, ..Default::default() });
                    let what = commission_text(world, content, build, craft, *count, *coins);
                    if to.is_empty() {
                        log.push(tick, "council", Some(&home), &[], format!("The {name} post work to anyone not at war with them{what}."));
                    } else {
                        let of = world.characters.get(to).map_or(to.clone(), |o| o.faction.clone());
                        log.push_data(tick, "council", None, &[], format!("The {name} give {} their pass{what}.", world.char_name(to)), json!({"news_for": of}));
                    }
                }
            }
            Motion::Revoke { to } => done += &revoke_pass(world, fid, to),
            Motion::Pay { to, coins } => {
                // Into a construction's purse, if it is one: Tilda put the palisade's planks to a
                // vote five times as pay to "100" or "300" (session 483).
                let site = site_named(world, to).map(|s| s.id);
                let f = world.factions.get_mut(fid).unwrap();
                let purse = match site {
                    Some(id) => world.places.values_mut().flat_map(|p| p.sites.iter_mut()).find(|s| s.id == id).map(|s| &mut s.purse),
                    None => world.characters.get_mut(to).filter(|o| o.alive).map(|o| &mut o.coins),
                };
                match purse {
                    Some(purse) if f.treasury >= *coins => {
                        f.treasury -= coins;
                        *purse += coins;
                    }
                    _ => done += " But it cannot be paid now.",
                }
            }
            // Set by the people (`by` is its id): it comes back to the treasury if they die otherwise.
            Motion::Bounty { target, coins } => match world.characters.get(target).filter(|t| t.alive) {
                Some(t) if world.factions[fid].treasury >= *coins => {
                    world.factions.get_mut(fid).unwrap().treasury -= coins;
                    world.bounties.push(crate::state::Bounty { target: target.clone(), by: fid.to_string(), coins: *coins });
                    done += &format!(" {} coins lie on {}'s head now.", bounty_on(world, target), t.name);
                }
                _ => done += " But it cannot be paid now.",
            },
            // A fresh claim first; else a grievance standing, paid late.
            Motion::Redress { from, thief, coins, give_up } => match world.wrongs.iter().position(|w| w.from == *from && w.thief == *thief && w.against == fid && w.until == 0)
                .or_else(|| world.wrongs.iter().position(|w| w.from == *from && w.thief == *thief && w.against == fid && w.until > tick && w.taken < w.by_force())) {
                None => done += " But that claim is answered already.",
                Some(i) => {
                    let t = world.true_name(thief);
                    let late = world.wrongs[i].until > 0;
                    // Paid late, what their raids took already is off the bill.
                    let coins = &if late { (*coins).min(world.wrongs[i].by_force() - world.wrongs[i].taken) } else { *coins };
                    let paid = if *give_up {
                        let home = world.factions.get(from).map(|o| o.home.clone()).unwrap_or_default();
                        let alive = world.characters.get(thief).is_some_and(|c| c.alive && c.gaoled <= tick);
                        if alive && gaol_at(world, content, &home).is_some() {
                            // Led there under guard.
                            world.characters.get_mut(thief).unwrap().place = home;
                            let held = hold(world, content, thief, *coins, log).replacen(", and is put", " and is put", 1);
                            Some(format!("{head} gives {t} up to {}{held}", people_name(world, from)))
                        } else {
                            done += &format!(" But {t} cannot be handed over now.");
                            None
                        }
                    } else if world.factions[fid].treasury >= *coins {
                        world.factions.get_mut(fid).unwrap().treasury -= coins;
                        if let Some(o) = world.factions.get_mut(from) {
                            o.treasury += coins;
                        }
                        // The thief owes it back to their own people, paid at once from their coins as far as they go.
                        let d = world.factions.get_mut(fid).unwrap().thief_debts.entry(thief.clone()).or_default();
                        (d.cost, d.claims, d.owes, d.tick) = (d.cost + coins, d.claims + 1, d.owes + coins, tick);
                        let repaid = repay(world, fid, thief);
                        let owes = world.factions[fid].thief_debts.get(thief).map_or(0, |d| d.owes);
                        let back = match (repaid, owes) {
                            (0, _) => format!("; {t} owes it all back to the treasury"),
                            (r, 0) => format!("; {t} pays the treasury the {r} back from their own coins"),
                            (r, o) => format!("; {t} pays the treasury {r} of it back from their own coins and owes {o} more"),
                        };
                        log.push_data(tick, "repay", None, &[thief], format!("{} paid {coins} coins for {t}'s theft{back}.", people_name(world, fid)), json!({"news_for": fid}));
                        Some(format!("{head} pays {} {coins} coins back for what {t} stole from them", people_name(world, from)))
                    } else {
                        done += &format!(" But the treasury holds only {} coins.", world.factions[fid].treasury);
                        None
                    };
                    if let Some(text) = paid {
                        world.wrongs.remove(i);
                        // Paid for, the thefts it covered are no more to answer: Raivo still raised the alarm on
                        // Archeon and tried to seize the goods of Ashford's store the Pact had paid 4,877 for (session 2327).
                        world.clues.retain(|k| !(k.claimed && k.people == *from && k.thief == *thief));
                        world.factions.get_mut(fid).unwrap().proposals.retain(|q| !matches!(&q.motion, Motion::Redress { from: x, thief: y, .. } if x == from && y == thief));
                        let (text, answer) = if late {
                            (format!("{text}, late: the claim is settled, the grievance ends, and {}'s market and wagons open to {} again", people_name(world, from), people_name(world, fid)), "paid late")
                        } else {
                            (format!("{text}: the claim is settled"), if *give_up { "given up" } else { "paid" })
                        };
                        log.push_data(tick, "claim", None, &[thief], format!("{text}."), json!({"news_for": from, "answer": answer, "ally": world.factions[fid].allies.contains(from)}));
                    }
                }
            },
            Motion::Wergild { from, killer: by, victim, coins } => {
                // A feud raid after the asking took part of it: the Brotherhood got 386 by raid and the
                // full 500 by vote for Corvin (w1, session 1787).
                let coins = &(*coins).min(wergild_left(world, by, victim));
                if !blood_between(world, from, fid).iter().any(|(a, v)| a == by && v == victim) {
                    done += " But that blood is settled already.";
                } else if world.factions[fid].treasury < *coins {
                    done += &format!(" But the treasury holds only {} coins.", world.factions[fid].treasury);
                } else {
                    world.factions.get_mut(fid).unwrap().treasury -= coins;
                    if let Some(o) = world.factions.get_mut(from) {
                        o.treasury += coins;
                    }
                    let text = format!("{} pays {} the wergild for {}, {coins} coins", name, people_name(world, from), world.char_name(victim));
                    log.push_data(tick, "wergild", None, &[by], format!("{text}."), json!({"news_for": from, "wergild": "paid"}));
                    end_blood(world, by, Some(victim), &text, log);
                }
            }
            Motion::Terms { building, rule, fee, wage } => match world.places.values_mut().flat_map(|p| p.buildings.iter_mut()).find(|b| b.id == *building && b.owner.is_none()) {
                Some(b) => (b.rule, b.fee, b.wage) = (rule.clone(), *fee, *wage),
                None => done += " But it is no longer theirs in common.",
            },
            Motion::Sell { building, to, coins } => {
                let paid = world.characters.get(to).is_some_and(|o| o.alive && o.faction == fid && o.coins >= *coins);
                match world.places.values_mut().flat_map(|p| p.buildings.iter_mut()).find(|b| b.id == *building && b.owner.is_none()).filter(|_| paid) {
                    Some(b) => {
                        b.owner = Some(to.clone());
                        world.characters.get_mut(to).unwrap().coins -= coins;
                        world.factions.get_mut(fid).unwrap().treasury += coins;
                    }
                    None => done += " But it cannot be sold now.",
                }
            }
            Motion::War { faction } => match diplomacy_bar(world, fid, faction, "war") {
                Some(why) => done += &format!(" But {why}."),
                None => {
                    if let Some(t) = world.break_treaty(fid, faction, content) {
                        tell_broken(world, &t, fid, faction, "declare war and break", log);
                    }
                    break_truce(world, fid, faction, log);
                    // A war with no cause (no claim to their land, no blood owed) sets every other people against its maker.
                    let owed = blood_between(world, fid, faction);
                    let claim = !world.claimed(fid, faction).is_empty();
                    let grieved: Vec<String> = world.wrongs.iter().filter(|w| w.from == fid && w.against == *faction && w.until > tick).map(|w| world.true_name(&w.thief)).collect();
                    world.war(fid, faction);
                    crate::war::guarantors(world, fid, faction, log);
                    if !grieved.is_empty() {
                        done += &format!(" It is war for the thefts of {} they would not answer for.", grieved.join(", "));
                    }
                    if owed.is_empty() && !claim && grieved.is_empty() {
                        for o in world.factions.keys().filter(|o| *o != fid && *o != faction).cloned().collect::<Vec<_>>() {
                            world.relate(fid, &o, -10);
                        }
                        done += " It is a war without cause (no claim to their land, no blood owed): every other people thinks the worse of yours.";
                    }
                    let cause = if owed.is_empty() { String::new() } else { format!(", for the blood of {}", owed.iter().take(3).map(|(_, v)| world.char_name(v)).collect::<Vec<_>>().join(", ")) };
                    if !cause.is_empty() {
                        done += &format!(" It is war{cause}.");
                    }
                    log.push_data(tick, "council", None, &[], format!("The {name} have declared war on you{cause}."), json!({"news_for": faction}));
                    call_allies(world, fid, faction, &p.by, log);
                }
            },
            Motion::Peace { faction, give, ask, clauses } | Motion::Ally { faction, give, ask, clauses, .. } | Motion::Treaty { faction, give, ask, clauses } => {
                let (ally, secret, treaty) = (matches!(p.motion, Motion::Ally { .. }), matches!(p.motion, Motion::Ally { secret: true, .. }), matches!(p.motion, Motion::Treaty { .. }));
                match diplomacy_bar(world, fid, faction, if ally { "ally" } else if treaty { "treaty" } else { "peace" }).or_else(|| clauses_bar(world, content, fid, faction, clauses)) {
                    Some(why) => done += &format!(" But {why}."),
                    None => {
                        let id = world.new_id();
                        let offer = Motion::Accept { from: fid.to_string(), ally, give: *give, ask: *ask, secret, clauses: clauses.clone(), treaty };
                        // "The Brotherhood of Thieves offer you a secret alliance from Brotherhood of Thieves: your the Ashford Folk council answers it" (w1, Oct 29 2026).
                        let text = format!("{} offer you {}{}{}: {} answers it.", people_name(world, fid), offer_what(ally, secret, treaty), terms_text(*give, *ask, "us"), clauses_text(world, content, clauses, "us", "they"), council_of(&world.factions[faction].name));
                        let them = world.factions.get_mut(faction).unwrap();
                        them.proposals.retain(|q| !matches!(&q.motion, Motion::Accept { from, .. } if from == fid));
                        them.proposals.push(Proposal { id, by: p.by.clone(), motion: offer, why: p.why.clone(), tick, ballots: BTreeMap::new() });
                        log.push_data(tick, "council", None, &[], text, json!({"news_for": faction}));
                    }
                }
            }
            Motion::Break { faction } => {
                if let Some(t) = world.break_treaty(fid, faction, content) {
                    tell_broken(world, &t, fid, faction, "break", log);
                }
                if world.factions[fid].allies.contains(faction) {
                    tell_pact(world, fid, faction, format!("The {name} break their alliance with {}.", people_name(world, faction)), log);
                    world.ally(fid, faction, false, false);
                }
            }
            Motion::Accept { from, ally, give, ask, secret, clauses, treaty } => {
                let bar = diplomacy_bar(world, fid, from, if *ally { "ally" } else if *treaty { "treaty" } else { "peace" }).or_else(|| clauses_bar(world, content, from, fid, clauses));
                let fee = if clauses.standing() { world.notary(&clauses.seal, content) } else { 0 };
                let paid = world.factions.get(from).is_some_and(|o| o.treasury >= *give + fee) && world.factions[fid].treasury >= *ask + fee;
                match bar {
                    Some(why) => done += &format!(" But {why}."),
                    None if !paid => done += " But the coins are not in the treasuries, and the offer falls.",
                    None => {
                        world.factions.get_mut(from).unwrap().treasury -= give;
                        world.factions.get_mut(fid).unwrap().treasury += give;
                        world.factions.get_mut(fid).unwrap().treasury -= ask;
                        world.factions.get_mut(from).unwrap().treasury += ask;
                        sign_clauses(world, content, from, fid, clauses);
                        let terms = clauses_text(world, content, clauses, &format!("the {name}"), people_name(world, from));
                        if clauses.union {
                            let other = people_name(world, from).to_string();
                            let (gone, _) = world.unite(from, fid);
                            let (gone, into) = if gone == fid { (&name, &other) } else { (&other, &name) };
                            log.push(tick, "council", None, &[], format!("The {name} and {other} sign a treaty{terms}: {gone} are folded into {into}, one people now."));
                        } else if *treaty {
                            log.push(tick, "council", None, &[], format!("The {name} and {} sign a treaty{terms}.", people_name(world, from)));
                        } else if *ally {
                            world.ally(fid, from, true, *secret);
                            let text = format!("The {name} and {} swear {}{terms}.", people_name(world, from), if *secret { "an alliance in secret: no other people hears of it" } else { "an alliance" });
                            tell_pact(world, fid, from, text, log);
                        } else {
                            world.peace(fid, from, tick + TRUCE_DAYS * 24);
                            log.push(tick, "council", None, &[], format!("The {name} and {} make peace{terms}; neither may make war on the other until Day {}.", people_name(world, from), day_of(tick) + TRUCE_DAYS));
                        }
                    }
                }
            }
            Motion::JoinWar { ally, against, .. } => match diplomacy_bar(world, fid, against, "war") {
                Some(why) => done += &format!(" But {why}."),
                None => {
                    // Marching breaks a treaty with the foe as declaring war does: it once ran on, tribute and all, between enemies.
                    if let Some(t) = world.break_treaty(fid, against, content) {
                        tell_broken(world, &t, fid, against, "march to war and break", log);
                    }
                    break_truce(world, fid, against, log);
                    world.war(fid, against);
                    // A secret ally who marches comes to light.
                    let out = if world.factions[fid].secret.contains(ally) { world.ally(fid, ally, true, false); " Their secret alliance is out." } else { "" };
                    log.push_data(tick, "council", None, &[], format!("The {name} join {}'s war and declare war on you.{out}", people_name(world, ally)), json!({"news_for": against}));
                }
            },
            Motion::Law { .. } | Motion::Repeal { .. } | Motion::Creed { .. } | Motion::Aim { .. } => {
                if !enact_law(world, content, fid, &p.by, &p.motion) {
                    done += match p.motion { Motion::Law { replaces: None, .. } => " But the book of laws is full.", Motion::Aim { .. } => " But that aim is gone or names no deed.", _ => " But that law is already gone." };
                }
            }
        }
        log.push_data(tick, "council", Some(&home), &[&p.by], done, json!({"news_for": fid}));
    }
    // A claim whose every answer was voted down stands refused.
    let refused: Vec<usize> = world.wrongs.iter().enumerate().filter(|(_, w)| w.against == fid && w.until == 0 && !world.factions.get(fid).is_some_and(|f| f.proposals.iter().any(|q| matches!(&q.motion, Motion::Redress { from, thief, .. } if *from == w.from && *thief == w.thief)))).map(|(i, _)| i).collect();
    for i in refused {
        grieve(world, i, "refuse", log);
    }
}

/// The tick of the council meeting that answers a claim laid at `tick` (a ruler answers before it).
pub fn claim_due(tick: u64) -> u64 {
    let mut day = day_of(tick);
    if hour_of(tick) >= COUNCIL_HOUR {
        day += 1;
    }
    (day.div_ceil(COUNCIL_EVERY) * COUNCIL_EVERY - 1) * 24 + COUNCIL_HOUR
}
/// How many days a grievance stands as a cause of war.
pub const GRIEVANCE_DAYS: u64 = 20;
/// The least theft, in coins, laid before another people's council (a pinch of beeswax, 3 coins,
/// went before the Library, Nov 18 2026).
pub const CLAIM_MIN: u32 = 20;
/// The shadow rank at which a people's thefts are claimed at half their worth.
pub const SHADOW_BOOKS: u32 = 30;

/// What a theft took, in coins.
pub fn theft_worth(content: &Content, items: &Bag) -> u32 {
    items.iter().map(|(i, n)| if i == COINS { *n } else { n * content.items.get(i).map_or(0, |d| d.value) }).sum()
}

/// A theft one of the robbed people worked out (or saw) becomes their claim before the thief's
/// people's council: pay back its worth from the treasury, or give the thief up to the robbed
/// people's gaol. Only a thief known by face: one who saw only a mask knows no people to claim of
/// (Roadman George laid "a masked stranger's" theft before the Brotherhood, trial of Nov 17 2026).
/// Learning the truth was a dead end: Ashford named five thieves of three peoples for 80,815 coins taken, and arrest was chosen once in 20 sessions, a bounty never (sessions 1630-1649).
pub fn lay_claims(world: &mut World, content: &Content, log: &mut Log) {
    for i in 0..world.clues.len() {
        let k = &world.clues[i];
        if k.claimed || k.poison || k.solved_by.is_empty() {
            continue;
        }
        let from = k.people.clone();
        let Some(against) = world.characters.get(&k.thief).map(|t| t.faction.clone()).filter(|a| *a != from && world.factions.contains_key(a) && world.factions.contains_key(&from)) else { continue };
        let Some(solver) = k.solved_by.iter().find(|s| !k.masked.contains(s) && world.characters.get(*s).is_some_and(|o| o.alive && o.faction == from)).cloned() else { continue };
        let mut owned = k.items.clone();
        for (i, n) in &k.hot {
            bag_take(&mut owned, i, *n);
        }
        let (thief, what, mut coins) = (k.thief.clone(), bag_text_coins(content, &owned), theft_worth(content, &owned));
        // Deep in shadow, the thief's people's fences and false books halve the reckoning: else a
        // claim took back all a theft was worth and thieving paid nothing (Dec 4 2026).
        let books = if world.path_rank(content, &against, "shadow") >= SHADOW_BOOKS {
            coins /= 2;
            " (their fences and false books halve what can be proven of it)"
        } else {
            ""
        };
        world.clues[i].claimed = true;
        let why = format!("{} worked out that {} stole {what}{books}", world.true_name(&solver), world.true_name(&thief));
        lay_claim(world, content, &from, &against, &thief, &solver, coins, &format!("stole {what} from them"), why, log);
    }
}

/// A robbery by force seen face to face (a wagon waylaid, one beaten and robbed) is claimed as a
/// proven theft is: Roadman George beat and robbed four of the League of 13,708 coins at Isola
/// Ardente and 107 wagons were waylaid in ~93 sessions with no claim, while the Brotherhood's
/// council faced 8 for stealth thefts (session 2071). Not at war, nor as distraint on a grievance.
pub fn claim_robbery(world: &mut World, content: &Content, from: &str, robber: &str, coins: u32, deed: &str, log: &mut Log) {
    let Some(against) = world.characters.get(robber).map(|t| t.faction.clone()) else { return };
    if against == from || world.is_hostile(from, &against) || crate::economy::grievance_shut(world, &against, from) {
        return;
    }
    let why = format!("{} {deed}", world.true_name(robber));
    lay_claim(world, content, from, &against, robber, robber, coins, deed, why, log);
}

/// A claim of people `from` before `against`'s council for `thief`'s deed, laid by `by`.
#[allow(clippy::too_many_arguments)]
pub(super) fn lay_claim(world: &mut World, content: &Content, from: &str, against: &str, thief: &str, by: &str, coins: u32, deed: &str, why: String, log: &mut Log) {
    let tick = world.tick;
    if coins < CLAIM_MIN || !world.factions.contains_key(from) || !world.factions.contains_key(against) {
        return;
    }
    let (from, against, thief) = (from.to_string(), against.to_string(), thief.to_string());
    {
        // One claim a thief and people, growing with each deed while it waits.
        let total = match world.wrongs.iter_mut().find(|w| w.from == from && w.thief == thief && w.until == 0) {
            Some(w) => {
                w.coins += coins;
                w.coins
            }
            None => {
                world.wrongs.push(crate::state::Wrong { from: from.clone(), against: against.clone(), thief: thief.clone(), coins, tick, until: 0, taken: 0 });
                coins
            }
        };
        let gaol = world.factions.get(&from).is_some_and(|f| gaol_at(world, content, &f.home).is_some());
        let mut answers = vec![false];
        if gaol {
            answers.push(true);
        }
        for give_up in answers {
            let f = world.factions.get_mut(&against).unwrap();
            match f.proposals.iter_mut().find(|q| matches!(&q.motion, Motion::Redress { from: x, thief: y, give_up: g, .. } if *x == from && *y == thief && *g == give_up)) {
                Some(q) => q.motion = Motion::Redress { from: from.clone(), thief: thief.clone(), coins: total, give_up },
                None => {
                    let id = world.new_id();
                    world.factions.get_mut(&against).unwrap().proposals.push(Proposal { id, by: by.to_string(), motion: Motion::Redress { from: from.clone(), thief: thief.clone(), coins: total, give_up }, why: why.clone(), tick, ballots: BTreeMap::new() });
                }
            }
        }
        let due = day_of(claim_due(world.wrongs.iter().find(|w| w.from == from && w.thief == thief && w.until == 0).map_or(tick, |w| w.tick)));
        let (t, us, them) = (world.true_name(&thief), people_name(world, &from).to_string(), people_name(world, &against).to_string());
        let or = if gaol { format!(" or give {t} up to their gaol") } else { String::new() };
        let actors: Vec<&str> = if by == thief { vec![&thief] } else { vec![by, &thief] };
        log.push_data(tick, "claim", None, &actors, format!("{us} lay a claim before {}: {t} {deed}. Pay them {total} coins now{or}, or they may take up to {} by force: refused or left unanswered at your council of Day {due}, {us} hold a grievance: their folk may raid your store for it, war or none, {t} known to all as a thief{}.", council_of(&them), total + total / 2, if world.holds_power(&against, "smuggles") { "" } else { ", and their market and wagons close to you till paid" }), json!({"news_for": against}));
        log.push_data(tick, "claim", None, &actors[..actors.len() - 1], format!("{us} lay a claim before {}: {t} {deed}; {total} coins back{or}, answered at their council of Day {due}.", council_of(&them)), json!({"news_for": from}));
    }
}

/// What is still owed on a standing grievance: the claim, or what force may still take if less.
pub fn grievance_owed(w: &crate::state::Wrong) -> u32 {
    w.coins.min(w.by_force().saturating_sub(w.taken))
}

/// What a thief still carries of their thefts from `from`, handed back first in amends, at the
/// claim's own worth, up to what is owed: the Brotherhood's council refused claims of 6,047 to
/// 11,734 coins against a treasury of 1,830 while Velora kept Ashford's masterwork greataxe and
/// psaltery in her pack (sessions 2057-2065).
pub(super) fn stolen_held(world: &World, content: &Content, c: &Character, from: &str, owed: u32) -> (Bag, u32) {
    let (mut back, mut worth) = (Bag::new(), 0);
    for k in world.clues.iter().filter(|k| k.thief == c.id && k.people == from && !k.poison) {
        for (item, n) in k.items.iter().filter(|(i, _)| *i != COINS && !k.hot.contains_key(*i)) {
            let v = content.items.get(item).map_or(0, |d| d.value);
            let held = c.inventory.get(item).copied().unwrap_or(0).saturating_sub(back.get(item).copied().unwrap_or(0));
            for _ in 0..(*n).min(held) {
                if v == 0 || worth + v > owed {
                    break;
                }
                bag_add(&mut back, item, 1);
                worth += v;
            }
        }
    }
    (back, worth)
}

/// Claim `i` now stands at `left` coins, in the motions before the council too; at nothing it ends.
fn lower_claim(world: &mut World, i: usize, left: u32) {
    let w = world.wrongs[i].clone();
    if left == 0 {
        world.wrongs.remove(i);
        // Settled by amends or seizure, its thefts are no more to answer, as when the council pays:
        // Adanneon, Vex and Velora answered the alarm on Mara for 15,924 coins she had made amends for (session 2620).
        world.clues.retain(|k| !(k.claimed && k.people == w.from && k.thief == w.thief));
    } else {
        world.wrongs[i].coins = left;
    }
    let Some(f) = world.factions.get_mut(&w.against) else { return };
    f.proposals.retain_mut(|q| match &mut q.motion {
        Motion::Redress { from, thief, coins, .. } if *from == w.from && *thief == w.thief => {
            *coins = left;
            left > 0
        }
        _ => true,
    });
}

/// Goods of a claimed theft seized back off the thief come off the claim: Bennet took back all Beard
/// had robbed, and the Library's claim stood at its full 4,276 coins (session 2419).
pub(super) fn claim_seized(world: &mut World, content: &Content, k: &Clue, back: &Bag, log: &mut Log) {
    let Some(i) = world.wrongs.iter().position(|w| k.claimed && w.from == k.people && w.thief == k.thief && w.taken < w.by_force()) else { return };
    // What carried no claim (goods stolen before) lowers none; a claim half hidden falls by half.
    let mut owned = back.clone();
    for (item, n) in &k.hot {
        let held = owned.get(item).copied().unwrap_or(0);
        bag_take(&mut owned, item, held.min(*n));
    }
    let w = world.wrongs[i].clone();
    let half = if world.path_rank(content, &w.against, "shadow") >= SHADOW_BOOKS { 2 } else { 1 };
    let worth = theft_worth(content, &owned) / half;
    if worth == 0 {
        return;
    }
    let left = grievance_owed(&w).saturating_sub(worth);
    lower_claim(world, i, left);
    let (t, us, them) = (world.true_name(&k.thief), people_name(world, &w.from).to_string(), people_name(world, &w.against).to_string());
    let rest = if left == 0 { "is settled and falls".to_string() } else { format!("falls to {left} coins") };
    for fid in [&w.from, &w.against] {
        log.push_data(world.tick, "claim", None, &[], format!("{} was seized back from {t}: {us}'s claim on {them} for it {rest}.", bag_text_coins(content, &owned)), json!({"news_for": fid, "answer": "seized"}));
    }
}

/// The thief answers a grievance over their own theft from their own pack: what they still hold
/// of it goes back, then coins from their purse; covered, the grievance ends as one paid late.
pub(super) fn amends(world: &mut World, content: &Content, cid: &str, people: &str, coins: u32, log: &mut Log) -> Result<(u32, bool), String> {
    let tick = world.tick;
    let i = world.wrongs.iter().position(|w| w.thief == cid && w.until > tick && w.taken < w.by_force() && (people.is_empty() || w.from == people)).ok_or("no grievance stands over a theft of yours from that people")?;
    let w = world.wrongs[i].clone();
    let owed = grievance_owed(&w);
    let c = world.characters[cid].clone();
    let (back, worth) = stolen_held(world, content, &c, &w.from, owed);
    let pay = coins.min(c.coins).min(owed.saturating_sub(worth));
    if worth == 0 && pay == 0 {
        return Err(format!("you hold none of what you stole from them and no coins to pay; {owed} coins are owed"));
    }
    let ch = world.characters.get_mut(cid).unwrap();
    ch.coins -= pay;
    for (k, n) in &back {
        bag_take(&mut ch.inventory, k, *n);
    }
    if let Some(f) = world.factions.get_mut(&w.from) {
        f.treasury += pay;
        for (k, n) in &back {
            bag_add(&mut f.stockpile, k, *n);
        }
    }
    let paid = worth + pay;
    let (t, us, them) = (world.true_name(cid), people_name(world, &w.from).to_string(), people_name(world, &w.against).to_string());
    let what = [content.bag_text(&back), if pay > 0 { format!("{pay} coins") } else { String::new() }].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" and ");
    let settled = paid >= owed;
    lower_claim(world, i, owed.saturating_sub(paid));
    if settled {
        log.push_data(tick, "claim", None, &[cid], format!("{t} makes amends to {us} for their theft with {what}: the claim is settled, the grievance ends, and {us}'s market and wagons open to {them} again."), json!({"news_for": w.from, "answer": "amends"}));
    }
    let rest = if settled { "the grievance ends".to_string() } else { format!("{} coins still owed", owed - paid) };
    log.push_data(tick, "amends", None, &[cid], format!("{t} makes amends to {us} for their theft: {what} handed back ({paid} of {owed} owed; {rest})."), json!({"news_for": w.from, "worth": paid, "settled": settled, "against": w.against}));
    Ok((paid, settled))
}

/// What a thief owes their people for claims paid, taken from their coins as far as they go
/// (one gone from the people owes it nothing more). Returns what was paid.
pub(super) fn repay(world: &mut World, fid: &str, thief: &str) -> u32 {
    let Some(owes) = world.factions.get(fid).and_then(|f| f.thief_debts.get(thief)).map(|d| d.owes) else { return 0 };
    let Some(c) = world.characters.get_mut(thief).filter(|c| c.alive && c.faction == fid) else {
        world.factions.get_mut(fid).unwrap().thief_debts.remove(thief);
        return 0;
    };
    let paid = owes.min(c.coins);
    c.coins -= paid;
    let f = world.factions.get_mut(fid).unwrap();
    f.treasury += paid;
    f.thief_debts.get_mut(thief).unwrap().owes -= paid;
    paid
}

/// At dawn: claims proven since are laid, one left past its days stands refused, and a grievance
/// past its days is let go; thieves' debts to their people are paid from what they hold.
pub fn claims_dawn(world: &mut World, content: &Content, log: &mut Log) {
    lay_claims(world, content, log);
    lay_wergilds(world, log);
    let tick = world.tick;
    let debts: Vec<(String, String)> = world.factions.iter().flat_map(|(fid, f)| f.thief_debts.keys().map(|t| (fid.clone(), t.clone()))).collect();
    for (fid, thief) in debts {
        let paid = repay(world, &fid, &thief);
        let Some(d) = world.factions[&fid].thief_debts.get(&thief).cloned() else { continue };
        if paid > 0 {
            let more = if d.owes > 0 { format!(", and owes {} more", d.owes) } else { ": the debt is paid".into() };
            log.push_data(tick, "repay", None, &[&thief], format!("{} pays {paid} coins into {}'s treasury for the claims it paid for their thefts{more}.", world.true_name(&thief), people_name(world, &fid)), json!({"news_for": fid}));
        }
        // Paid off and twenty days clean, the record is let go.
        if d.owes == 0 && tick > d.tick + GRIEVANCE_DAYS * 24 {
            world.factions.get_mut(&fid).unwrap().thief_debts.remove(&thief);
        }
    }
    world.wrongs.retain(|w| world.factions.contains_key(&w.from) && world.factions.contains_key(&w.against) && (w.until == 0 || w.until > tick));
    // A late offer whose grievance ended (its days out, or taken by force) is struck; one voted down
    // waits again from the next dawn while the grievance and its shut stand.
    let wrongs = &world.wrongs;
    for (fid, f) in world.factions.iter_mut() {
        f.proposals.retain(|q| !matches!(&q.motion, Motion::Redress { from, thief, .. } if !wrongs.iter().any(|w| w.from == *from && w.thief == *thief && w.against == *fid)));
    }
    let standing: Vec<crate::state::Wrong> = world.wrongs.iter().filter(|w| w.until > tick && w.taken < w.by_force()).cloned().collect();
    for w in standing {
        if world.factions[&w.against].proposals.iter().any(|q| matches!(&q.motion, Motion::Redress { from, thief, .. } if *from == w.from && *thief == w.thief)) {
            continue;
        }
        let why = if world.holds_power(&w.against, "smuggles") { "may raid our store for it till it is paid" } else { "shut their market and wagons to us till it is paid" };
        let (id, why) = (world.new_id(), format!("{} {why}", people_name(world, &w.from)));
        world.factions.get_mut(&w.against).unwrap().proposals.push(Proposal { id, by: w.thief.clone(), motion: Motion::Redress { from: w.from.clone(), thief: w.thief.clone(), coins: w.coins, give_up: false }, why, tick, ballots: BTreeMap::new() });
    }
    let late: Vec<usize> = world.wrongs.iter().enumerate().filter(|(_, w)| w.until == 0 && tick > claim_due(w.tick)).map(|(i, _)| i).collect();
    for i in late {
        let (from, thief, against) = (world.wrongs[i].from.clone(), world.wrongs[i].thief.clone(), world.wrongs[i].against.clone());
        world.factions.get_mut(&against).unwrap().proposals.retain(|q| !matches!(&q.motion, Motion::Redress { from: x, thief: y, .. } if *x == from && *y == thief));
        grieve(world, i, "leave unanswered", log);
    }
}

/// A claim refused becomes a grievance before the valley: a cause of war, the thief known to all as one.
pub(super) fn grieve(world: &mut World, i: usize, how: &str, log: &mut Log) {
    let tick = world.tick;
    let w = &mut world.wrongs[i];
    w.until = tick + GRIEVANCE_DAYS * 24;
    let w = w.clone();
    if let Some(t) = world.characters.get_mut(&w.thief).filter(|t| t.alive) {
        t.caught = tick;
    }
    world.relate(&w.from, &w.against, -10);
    let (us, them, t) = (people_name(world, &w.from).to_string(), people_name(world, &w.against).to_string(), world.true_name(&w.thief));
    log.push_data(tick, "claim", None, &[&w.thief], format!("{them} {how} the claim of {us} for what {t} stole from them ({} coins): {us} hold a grievance against {them} till Day {}: their folk may raid {them}'s store for up to {} coins' worth, war or none, all will know {t} as a thief for a week, and {us}'s market and wagons are shut to {them} till it is paid{}.", w.coins, day_of(w.until), w.by_force(), if world.holds_power(&w.against, "smuggles") { " (but for their smugglers' route)" } else { "" }), json!({"grievance": w.from, "answer": how, "shut": true}));    // An ally's claim refused breaks the alliance, as a call to defense refused does: the Brotherhood
    // refused its allies Ashford's and the Library's claims some 16 times in 10 sessions and both
    // alliances stood as if nothing had happened (sessions 2023-2033). Every people hears of it.
    if world.factions.get(&w.against).is_some_and(|f| f.allies.contains(&w.from)) {
        let secret = world.factions[&w.against].secret.contains(&w.from);
        let text = format!("{them} {how} their allies {us}'s claim for what {t} stole from them; their alliance is broken.");
        let hear: Vec<String> = if secret { vec![w.from.clone(), w.against.clone()] } else { world.factions.keys().cloned().collect() };
        for f in hear {
            log.push_data(tick, "unally", None, &[], text.clone(), json!({"news_for": f, "by": w.against, "ally": w.from}));
        }
        world.ally(&w.from, &w.against, false, false);
    }
}
