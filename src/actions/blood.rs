//! Blood debts, feuds, wergild and bounties.

use super::*;

/// Trust in one who owes you blood stands at most this, whatever the night writes: it shows them
/// among one's foes for a bounty.
pub const BLOOD_TRUST: i32 = -3;

/// Holding blood against `by`, trust in them goes no higher than BLOOD_TRUST.
pub fn sour(o: &mut Character, by: &str) {
    let r = o.mind.relations.entry(by.to_string()).or_default();
    r.trust = r.trust.min(BLOOD_TRUST);
}

/// The death `by` owes `holder` that they know of (the first).
pub fn owes_blood<'a>(world: &'a World, holder: &str, by: &str) -> Option<&'a crate::state::Grudge> {
    world.characters.get(holder)?.grudges.iter().find(|g| g.against == by && !g.unknown)
}

/// A death leaves blood: the slain (who may rise), their spouse, their people and those sworn
/// with them in an oath hold it against its doer (not trust: 383 of 778 relations in w1 stood at 5). A death touched no one who was not there: Corvin trusted
/// Rufus 5 after Rufus slew him, and nobody of his avenged him (w1, Nov 2 2026). A poisoner unseen
/// is unknown to them until worked out.
pub fn blood(world: &mut World, content: &Content, victim: &str, by: &str, unknown: bool, log: &mut Log) {
    let (tick, Some(v)) = (world.tick, world.characters.get(victim).cloned()) else { return };
    if by == victim || !world.characters.contains_key(by) {
        return;
    }
    let holders: Vec<String> = world.characters.values().filter(|o| o.id != by && (o.id == victim || (o.alive
        && (o.id == v.spouse || (!v.faction.is_empty() && o.faction == v.faction) || world.oaths.iter().any(|p| p.members.contains(&o.id) && p.members.contains(&v.id))))))
        .map(|o| o.id.clone()).collect();
    for h in &holders {
        let o = world.characters.get_mut(h).unwrap();
        o.grudges.retain(|g| !(g.against == by && g.victim == victim));
        o.grudges.push(crate::state::Grudge { against: by.into(), victim: victim.into(), tick, place: v.place.clone(), unknown, taken: 0, asked: 0 });
        if !unknown {
            sour(o, by);
        }
    }
    let at = if unknown { "" } else { by };
    for h in holders.iter().filter(|h| **h != victim) {
        let (kind, strength) = if *h == v.spouse { ("grief", 90.0) } else if unknown { ("grief", 55.0) } else { ("anger", 70.0) };
        crate::mood::feel(world, content, h, kind, strength, at, format!("{} slain", v.name), log);
    }
    let mut names: Vec<String> = holders.iter().filter(|h| *h != victim).take(4).map(|h| world.char_name(h)).collect();
    if holders.len() > 5 {
        names.push(format!("{} more", holders.len() - 5));
    }
    let kin = if names.is_empty() { String::new() } else { format!(" {} hold it with them", names.join(", ")) };
    let mut told: Vec<&str> = holders.iter().map(|h| h.as_str()).collect();
    let text = if unknown {
        format!("Someone poisoned {}: they hold the blood against whoever did it, unknown to them;{kin}.", v.name)
    } else {
        told.push(by);
        format!("{} owes blood for {}:{kin}, until they die, pay a blood price of {BLOOD_PRICE} coins or are forgiven.", world.char_name(by), v.name)
    };
    log.push(tick, "blood", None, &told, text.replace(";.", ".").replace(":,", ":"));
}

/// The blood `by` owed for `victim` (any death, None) ends for all who held it, as they are told.
pub fn end_blood(world: &mut World, by: &str, victim: Option<&str>, why: &str, log: &mut Log) {
    let mut told: Vec<String> = vec![];
    let mut dead: Vec<String> = vec![];
    for o in world.characters.values_mut() {
        let n = o.grudges.len();
        o.grudges.retain(|g| {
            let ends = g.against == by && victim.is_none_or(|v| v == g.victim);
            if ends && !dead.contains(&g.victim) {
                dead.push(g.victim.clone());
            }
            !ends
        });
        if o.grudges.len() < n {
            told.push(o.id.clone());
        }
    }
    if told.is_empty() {
        return;
    }
    told.push(by.to_string());
    let who: Vec<String> = dead.iter().map(|v| world.char_name(v)).collect();
    let told: Vec<&str> = told.iter().map(|s| s.as_str()).collect();
    log.push(world.tick, "avenged", None, &told, format!("{why}: the blood {} owed for {} is settled.", world.char_name(by), who.join(" and ")));
}

/// Deaths one people's living folk hold against another people's, as (doer, slain), each once.
pub fn blood_between(world: &World, fid: &str, other: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for o in world.characters.values().filter(|o| o.alive && o.faction == fid) {
        for g in o.grudges.iter().filter(|g| !g.unknown && world.characters.get(&g.against).is_some_and(|d| d.faction == other)) {
            if !out.iter().any(|(a, v)| *a == g.against && *v == g.victim) {
                out.push((g.against.clone(), g.victim.clone()));
            }
        }
    }
    out
}

/// A feud: blood `me` holds for one of their own people slain by one of `fid`'s, its wergild not
/// yet paid nor taken. It opens `fid`'s store to `me`'s raids as at war, up to what is left of the
/// price, with no war voted: the Pact voted war on the Brotherhood down four times for Bob, set
/// 3,872 coins on Corvin, and the Brotherhood's council never heard of it (w1, session 1764).
/// A grievance (a theft claim `fid`'s council refused) opens it the same way, up to what is left of
/// the claim: the Brotherhood paid the small claims and refused every large one, as a refusal cost
/// nothing and councils never vote war (sessions 1855-1859).
pub fn feud(world: &World, me: &Character, fid: &str) -> Option<Feud> {
    let of = |id: &str| world.characters.get(id).map(|o| o.faction.as_str());
    (!me.faction.is_empty() && me.faction != fid).then_some(())?;
    let blood = me.grudges.iter().find(|g| !g.unknown && g.taken < BLOOD_PRICE && of(&g.against) == Some(fid) && of(&g.victim) == Some(&me.faction)).cloned().map(Feud::Blood);
    blood.or_else(|| world.wrongs.iter().find(|w| w.until > world.tick && w.from == me.faction && w.against == fid && w.taken < w.by_force()).cloned().map(Feud::Claim))
}

/// What opens another people's store to one's raids with no war: blood unpaid, or a claim refused.
#[derive(Debug, Clone)]
pub enum Feud {
    Blood(crate::state::Grudge),
    Claim(crate::state::Wrong),
}

impl Feud {
    /// Coins' worth still to take.
    pub fn left(&self) -> u32 {
        match self {
            Feud::Blood(g) => BLOOD_PRICE.saturating_sub(g.taken),
            Feud::Claim(w) => w.by_force().saturating_sub(w.taken),
        }
    }
    /// What it is taken for: "the wergild for Bob", "the claim for Alban's thefts".
    pub fn what(&self, world: &World) -> String {
        match self {
            Feud::Blood(g) => format!("the wergild for {}", world.char_name(&g.victim)),
            Feud::Claim(w) => format!("the claim for {}'s thefts", world.true_name(&w.thief)),
        }
    }
}

/// May `me` raid `fid`'s store as an enemy's: at war, held enemy, or in a feud.
pub fn foe_of(world: &World, me: &Character, fid: &str) -> bool {
    world.at_odds(&me.faction, fid) || feud(world, me, fid).is_some()
}

/// What is left of the wergild for `victim`, slain by `by`, once feud raids took their share.
pub(super) fn wergild_left(world: &World, by: &str, victim: &str) -> u32 {
    let taken = world.characters.values().flat_map(|o| &o.grudges).filter(|g| g.against == by && g.victim == victim).map(|g| g.taken).max();
    BLOOD_PRICE.saturating_sub(taken.unwrap_or(0))
}

/// A feud raid's haul cut to what is left of the wergild, the rest left in the store; the worth kept.
pub(super) fn feud_cap(world: &mut World, content: &Content, fid: &str, g: &Feud, goods: &mut Bag, share: &mut u32, n: u32) -> u32 {
    let mut left = g.left();
    *share = (*share).min(left / n.max(1));
    left -= *share * n;
    let mut keep = Bag::new();
    for (k, v) in std::mem::take(goods) {
        let each = theft_worth(content, &Bag::from([(k.clone(), 1)])).max(1);
        let t = v.min(left / each);
        left -= t * each;
        if t > 0 {
            keep.insert(k.clone(), t);
        }
        if v > t {
            bag_add(&mut world.factions.get_mut(fid).unwrap().stockpile, &k, v - t);
        }
    }
    *goods = keep;
    g.left() - left
}

/// What a feud raid took counts toward the wergild for every holder (the whole taken, the blood
/// ends), or toward the claim (the whole taken, the grievance ends).
pub(super) fn feud_taken(world: &mut World, g: &Feud, us: &str, fid: &str, worth: u32, log: &mut Log) {
    let g = match g {
        Feud::Blood(g) => g,
        Feud::Claim(w) => return distrained(world, w, worth, log),
    };
    let mut taken = 0;
    for o in world.characters.values_mut() {
        for h in o.grudges.iter_mut().filter(|h| h.against == g.against && h.victim == g.victim) {
            h.taken = (h.taken.max(g.taken) + worth).min(BLOOD_PRICE);
            taken = h.taken;
        }
    }
    let (them, ours, v) = (people_name(world, fid).to_string(), people_name(world, us).to_string(), world.char_name(&g.victim));
    log.push_data(world.tick, "feud", None, &[], format!("{ours} take {worth} coins' worth from {them} in feud for {v}: {taken} of the {BLOOD_PRICE} wergild."), json!({"news_for": fid, "worth": worth}));
    if taken >= BLOOD_PRICE {
        end_blood(world, &g.against.clone(), Some(&g.victim.clone()), &format!("{ours} take the wergild for {v} from {them} by feud"), log);
    }
}

/// A raid under a grievance took `worth` of the claim, booked to that very claim (two on one thief
/// once read "580 of the 25 claimed"); the whole taken, the claim is settled. It is the law, not a
/// theft: the raid leaves no trail to investigate (each distraint bred a counter-claim, 1880-1892).
pub(super) fn distrained(world: &mut World, w: &crate::state::Wrong, worth: u32, log: &mut Log) {
    let Some(i) = world.wrongs.iter().position(|x| x.from == w.from && x.against == w.against && x.thief == w.thief && x.tick == w.tick && x.until > 0) else { return };
    world.wrongs[i].taken = (world.wrongs[i].taken + worth).min(world.wrongs[i].by_force());
    let x = world.wrongs[i].clone();
    let (ours, them, t) = (people_name(world, &x.from).to_string(), people_name(world, &x.against).to_string(), world.true_name(&x.thief));
    log.push_data(world.tick, "distraint", None, &[], format!("{ours} lawfully take {worth} coins' worth from {them}'s store under their grievance for what {t} stole ({} coins claimed, refused): {} of the {} they may take by force. No theft: there is nothing to claim back.", x.coins, x.taken, x.by_force()), json!({"news_for": x.against, "worth": worth}));
    if x.taken >= x.by_force() {
        world.wrongs.remove(i);
        log.push_data(world.tick, "claim", None, &[&x.thief], format!("{ours} take by force the {} coins {t} stole from them and half again: the claim on {them} is settled.", x.coins), json!({"news_for": x.against, "answer": "taken"}));
    }
}

/// At dawn the doer's people's council is asked the wergild for each death another people's folk
/// hold against one of theirs, again a week after a refusal; one whose blood has ended is struck.
pub fn lay_wergilds(world: &mut World, log: &mut Log) {
    let tick = world.tick;
    for f in world.factions.keys().cloned().collect::<Vec<_>>() {
        let held: Vec<(String, String)> = world.factions.keys().filter(|o| **o != f).flat_map(|o| blood_between(world, o, &f)).collect();
        let fac = world.factions.get_mut(&f).unwrap();
        fac.proposals.retain(|p| !matches!(&p.motion, Motion::Wergild { killer: by, victim, .. } if !held.iter().any(|(a, v)| a == by && v == victim)));
    }
    let mut due: Vec<(String, String, String, String, String)> = vec![];
    for o in world.characters.values().filter(|o| o.alive && !o.faction.is_empty()) {
        for g in o.grudges.iter().filter(|g| !g.unknown && (g.asked == 0 || tick >= g.asked + 7 * 24)) {
            let Some(b) = world.characters.get(&g.against).map(|d| d.faction.clone()).filter(|b| *b != o.faction && world.factions.contains_key(b)) else { continue };
            if world.characters.get(&g.victim).is_none_or(|v| v.faction != o.faction) || due.iter().any(|d| d.2 == g.against && d.3 == g.victim) {
                continue;
            }
            if world.factions[&b].proposals.iter().any(|p| matches!(&p.motion, Motion::Wergild { killer, victim, .. } if *killer == g.against && *victim == g.victim)) {
                continue;
            }
            due.push((o.faction.clone(), b, g.against.clone(), g.victim.clone(), o.id.clone()));
        }
    }
    for (a, b, by, victim, holder) in due {
        for o in world.characters.values_mut() {
            for g in o.grudges.iter_mut().filter(|g| g.against == by && g.victim == victim) {
                g.asked = tick;
            }
        }
        let (id, why) = (world.new_id(), format!("{} of ours slew {} of {}", world.char_name(&by), world.char_name(&victim), people_name(world, &a)));
        let coins = wergild_left(world, &by, &victim);
        world.factions.get_mut(&b).unwrap().proposals.push(Proposal { id, by: holder.clone(), motion: Motion::Wergild { from: a.clone(), killer: by.clone(), victim: victim.clone(), coins }, why, tick, ballots: BTreeMap::new() });
        let (us, them, v, k) = (people_name(world, &a).to_string(), people_name(world, &b).to_string(), world.char_name(&victim), world.char_name(&by));
        log.push_data(tick, "claim", None, &[&by], format!("{us} ask the wergild of {them} for {v}, whom {k} slew: {coins} coins from their treasury (motion #{id} before {}), or their kin may take it from their store by raid.", council_of(&them)), json!({"news_for": b, "wergild": "asked"}));
        log.push_data(tick, "claim", None, &[&holder], format!("Your people ask {them} the wergild for {v}: {coins} coins from their treasury; until it is paid, you may raid their store for it (a feud, no war needed)."), json!({"news_for": a}));
    }
}

/// "Rufus for Corvin, Nick for Ted", at most `n`.
pub fn blood_text(world: &World, list: &[(String, String)], n: usize) -> String {
    list.iter().take(n).map(|(a, v)| format!("{} for {}", world.char_name(a), world.char_name(v))).collect::<Vec<_>>().join(", ")
}

/// The night's "forgive": blood one held against these is let go, and they hear of it.
pub fn forgive(world: &mut World, cid: &str, v: &Value, log: &mut Log) {
    let ids: Vec<String> = v.get("forgive").and_then(|f| f.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.trim().trim_matches(['[', ']']).to_string())).collect()).unwrap_or_default();
    for by in ids {
        let c = world.characters.get_mut(cid).unwrap();
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut c.grudges).into_iter().partition(|g| g.against == by && !g.unknown);
        c.grudges = kept;
        if let Some(g) = gone.first() {
            let text = format!("{} forgives {} the blood of {}.", world.char_name(cid), world.char_name(&by), if g.victim == cid { "their own death".to_string() } else { world.char_name(&g.victim) });
            log.push(world.tick, "forgive", None, &[cid, &by], text);
        }
    }
}

/// The least a bounty may be.
pub const BOUNTY_MIN: u32 = 100;

/// Coins set on someone's head, all bounties together.
pub fn bounty_on(world: &World, cid: &str) -> u32 {
    world.bounties.iter().filter(|b| b.target == cid).map(|b| b.coins).sum()
}

/// Coins on a head past which any not of their people may band against them, war or none: five
/// heads of 600-1,634 coins went unhunted while councils voted war down 0-12, and no band was
/// raised in 20 sessions (w1, session 1418).
pub const OUTLAW: u32 = 500;

/// May one of `fid` band against `target`: an enemy, an enemy people's store (not the wyrm's
/// hoard: its lair is fought, not raided), or an outlaw.
/// A lord of the wild keeping coins in its nest is any people's band's prey: the Carrion Drake bore
/// 17,819 coins of the Pact's store to the Wyrm's Bed, 3h from Bloodbriar, and Roadman fought it
/// alone twice and fell, while a band could be raised only against a person or a store and no
/// night named it (session 1676).
/// A nest of goods counts as one of coins: the Sunken Cantor dragged four masterworks from three
/// homes to the Whispering Fen and beat Corvin, Vaelith, Iven and Mikey one by one, while no band
/// could be raised on him, for he kept no coin (sessions 2259-2262).
pub fn hoarder<'a>(world: &'a World, target: &str) -> Option<&'a Creature> {
    world.foe_beast(target).filter(|m| m.faction.is_none() && hoards(m, 1))
}

pub(super) fn hoards(m: &Creature, coins: u32) -> bool {
    m.carrying.iter().any(|(k, n)| if k == COINS { *n >= coins } else { *n > 0 })
}

/// Hoarding lords within a day's road of `c` (100 coins or more, or goods), nearest first, with the hours.
pub fn hoarders_near<'a>(world: &'a World, c: &Character) -> Vec<(&'a Creature, u64)> {
    let roads = world.distances(&c.place, &c.id);
    let mut out: Vec<(&Creature, u64)> = world.creatures.iter().filter(|m| m.faction.is_none() && hoards(m, 100))
        .filter_map(|m| Some((m, if m.place == c.place { 0 } else { *roads.get(&m.place)? }))).filter(|x| x.1 <= 24).collect();
    out.sort_by_key(|x| x.1);
    out
}

/// What a band of `ids` would make of beast `m`: win in 100.
pub fn beast_odds(world: &World, content: &Content, ids: &[&Character], m: &Creature) -> String {
    let fs: Vec<crate::combat::Fighter> = ids.iter().map(|x| crate::combat::person(x, content, 0, "steady", "")).chain([crate::combat::creature(world, content, m, 1)]).collect();
    crate::combat::percent(crate::combat::chance(&fs))
}

pub fn band_foe(world: &World, target: &str, fid: &str) -> bool {
    if target.starts_with("creature:") {
        return hoarder(world, target).is_some();
    }
    // The Old Wyrm is every people's foe: Roadman George bore the whole chart into its lair alone with
    // a greataxe (24 of 3000) while nine of the Pact carried fourteen (session 1542).
    if world.characters.get(target).is_some_and(|o| crate::wyrm::is(o) && o.alive) {
        return crate::wyrm::of_people(world, fid).is_none();
    }
    world.foe_people(target).is_some_and(|f| (world.is_hostile(f, fid) && (target != f || crate::wyrm::of_people(world, f).is_none())) || (target != f && f != fid && bounty_on(world, target) >= OUTLAW))
}

/// The bounties on one slain in a fight go to their killer (one's own comes back to oneself).
pub fn claim_bounty(world: &mut World, victim: &str, killer: &str, log: &mut Log) {
    let total = bounty_on(world, victim);
    if total == 0 {
        return;
    }
    let setters: Vec<String> = world.bounties.iter().filter(|b| b.target == victim).map(|b| b.by.clone()).collect();
    world.bounties.retain(|b| b.target != victim);
    let place = world.characters[killer].place.clone();
    // A band hunting them shares the price alike among those of it at the kill.
    let mut hunters: Vec<String> = world.band_of(killer).filter(|b| b.target == victim).map_or(vec![], |b| std::iter::once(&b.leader).chain(&b.members).filter(|m| *m != killer && world.characters.get(*m).is_some_and(|x| x.alive && x.place == place)).cloned().collect());
    hunters.insert(0, killer.to_string());
    let each = total / hunters.len() as u32;
    for (i, h) in hunters.iter().enumerate() {
        world.characters.get_mut(h).unwrap().coins += if i == 0 { total - each * (hunters.len() as u32 - 1) } else { each };
    }
    let mut told: Vec<&str> = hunters.iter().map(String::as_str).chain([victim]).collect();
    told.extend(setters.iter().map(|s| s.as_str()));
    let shared = if hunters.len() > 1 { format!(", shared alike, {each} to each of the {} of the band who stood", hunters.len()) } else { String::new() };
    let text = format!("{} takes the bounty of {total} coins on the head of {}{shared}.", world.char_name(killer), world.char_name(victim));
    log.push(world.tick, "bounty", Some(&place), &told, text);
}
