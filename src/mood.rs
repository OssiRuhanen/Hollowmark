//! Moods: one ruling feeling a character holds, raised by the engine where something befalls them
//! (a kinsman slain, a purse cut, a raid, a feast), fading by itself, told in one line and felt in play
//! as fixed modifiers (the user, Nov 20 2026: "a simulation of people"). Kinds and effects are content.

use crate::combat::Fighter;
use crate::content::{Content, MoodDef};
use crate::events::Log;
use crate::actions::Choice;
use crate::state::{Character, Deal, Mood, World};
use std::fmt::Write;

/// Strength at which a mood is felt in play (its effects hold).
pub const FELT: f32 = 30.0;
/// Below this it is gone.
const GONE: f32 = 12.0;
/// Hours in which a mood halves.
const HALF: f32 = 48.0;
/// Trust in a speaker at which their feeling passes to the listener, and how much of it.
const CATCH_TRUST: i32 = 2;
const CATCH: f32 = 0.5;

/// One's mood, if strong enough to be felt, with its kind.
pub fn felt<'a>(content: &'a Content, c: &'a Character) -> Option<(&'a MoodDef, &'a Mood)> {
    let m = c.mood.as_ref().filter(|m| m.strength >= FELT)?;
    Some((content.moods.get(&m.kind)?, m))
}

/// Does `m`'s target-bound effect hold against `foe` (a character) or `people`? A mood with no target holds against all.
fn against(world: &World, m: &Mood, foe: Option<&str>, people: &str) -> bool {
    if m.target.is_empty() {
        return true;
    }
    foe == Some(m.target.as_str()) || m.target == people || world.characters.get(&m.target).is_some_and(|t| t.faction == people && !people.is_empty())
}

/// A feeling comes over `who`: it takes the place of a weaker one, and renews the same one.
/// A strong one stirs them to choose anew. Returns whether it took.
pub fn feel(world: &mut World, content: &Content, who: &str, kind: &str, strength: f32, target: &str, cause: String, log: &mut Log) -> bool {
    let tick = world.tick;
    if !content.moods.contains_key(kind) || target == who {
        return false;
    }
    let Some(c) = world.characters.get_mut(who).filter(|c| c.alive) else { return false };
    let same = c.mood.as_ref().is_some_and(|m| m.kind == kind && m.target == target);
    let before = c.mood.as_ref().map_or(0.0, |m| m.strength);
    if strength <= before && !same {
        return false;
    }
    let strength = strength.max(if same { before } else { 0.0 }).min(100.0);
    c.mood = Some(Mood { kind: kind.into(), strength, cause: cause.chars().take(120).collect(), target: target.into(), tick });
    // Told once as it rises, not each hour it is renewed.
    if same && strength < before + 20.0 {
        return true;
    }
    if strength >= 50.0 {
        c.stirred = true;
    }
    let (name, place, m) = (c.name.clone(), c.place.clone(), c.mood.clone().unwrap());
    let text = format!("{name} is {}: {}.", words(world, content, &m), m.cause);
    log.push_data(tick, "mood", Some(&place), &[who], text, serde_json::json!({"kind": kind, "strength": strength.round(), "target": target}));
    true
}

/// "furious with Rufus [rufus_]" or "grieving".
fn words(world: &World, content: &Content, m: &Mood) -> String {
    let Some(d) = content.moods.get(&m.kind) else { return m.kind.clone() };
    if m.target.is_empty() {
        return d.alone.clone();
    }
    let who = match world.characters.get(&m.target) {
        Some(t) => format!("{} [{}]", t.name, t.id),
        None => world.people_name(&m.target),
    };
    format!("{} {who}", d.felt)
}

/// The one line one sees of one's mood (day, talk and night), with what one knows of its target now.
/// By day (`choices` given) it points at the options that answer it. Of 110 angers at someone in
/// sessions 1740-1749 a handful came to a deed: the line told neither where the target was nor what
/// they still owed, and the robbed who knew no thief were told to "strike them" (Stellari, Day 6871).
pub fn line(world: &World, content: &Content, c: &Character, choices: &[Choice]) -> String {
    let Some(m) = c.mood.as_ref().filter(|m| m.strength >= GONE) else { return String::new() };
    let Some(d) = content.moods.get(&m.kind) else { return String::new() };
    let how = if m.strength >= 70.0 { "deeply " } else if m.strength < FELT { "faintly " } else { "" };
    let said = if m.target.is_empty() && !d.effect_alone.is_empty() { &d.effect_alone } else { &d.effect };
    let effect = if m.strength >= FELT && !said.is_empty() { format!(" While it lasts {said}.") } else { String::new() };
    let mut s = format!("You are {how}{}: {}, Day {}.{}{effect}", words(world, content, m), m.cause, crate::state::day_of(m.tick), known(world, content, c, m));
    let first = choices.first().filter(|ch| hostile(content, c).is_some() && leads(world, c, m, ch));
    if first.is_some() && m.target.is_empty() {
        s.push_str(" Finding them out is listed first below.");
    } else if first.is_some() {
        s.push_str(" What you can do to them here is listed first below.");
    } else if hostile(content, c).is_some() && world.characters.get(&m.target).is_some_and(|t| t.alive && !world.is_hostile(&c.faction, &t.faction)) {
        s.push_str(" Where you meet them you may call them out: a fair fight to yield, no assault; the loser pays what they owe the winner, else a tenth of their purse; lose over their debt and it only waits.");
    }
    s.push('\n');
    s
}

/// Where its target is as far as one knows, and what they still owe one.
fn known(world: &World, content: &Content, c: &Character, m: &Mood) -> String {
    if let Some(f) = world.factions.get(&m.target).filter(|f| !f.home.is_empty()) {
        return format!(" Their home is {}.", world.place_name(&f.home));
    }
    let Some(t) = world.characters.get(&m.target).filter(|t| t.alive) else { return String::new() };
    // Roadman, Bob and Jack were told Vaelith "is here" at the Library's hideout and asked her in talk
    // for nothing, 3 of 48 failures (session 2380): one hidden from outsiders is not seen here.
    let hid = t.faction != c.faction && world.hideout(&t.faction, &t.place);
    let at = if t.place == c.place && world.masked(c, t).is_none() && !hid {
        "is here".to_string()
    } else if let Some(x) = c.sighted.get(&t.id) {
        format!("was last seen at {} on Day {}", world.place_name(&x.place), crate::state::day_of(x.tick))
    } else {
        "is where you do not know".to_string()
    };
    let owed: Vec<String> = world.contracts.iter().filter(|k| k.debtor == t.id && k.creditor == c.id && matches!(k.status, Deal::Open | Deal::Broken))
        .map(|k| crate::actions::bag_text_coins(content, &k.owed)).collect();
    let owes = if owed.is_empty() { String::new() } else { format!(" and still owes you {}", owed.join(", ")) };
    format!(" {} {at}{owes}.", t.name)
}

/// One's felt mood that turns one against its target (anger), if any.
fn hostile<'a>(content: &'a Content, c: &'a Character) -> Option<&'a Mood> {
    felt(content, c).filter(|(d, _)| d.might > 0).map(|(_, m)| m)
}

/// Does this option answer the mood: a demand, theft, blow, arrest or scheme naming its target or
/// one of their people standing here, or, with no one to blame, finding a thief out.
fn leads(world: &World, c: &Character, m: &Mood, ch: &Choice) -> bool {
    let verb = ch.template["verb"].as_str().unwrap_or("");
    if m.target.is_empty() {
        return matches!(verb, "investigate" | "pry");
    }
    const ANSWERS: [&str; 19] = ["call_out", "talk", "steal", "attack", "backstab", "poison", "fetter", "brand", "arrest", "alarm", "raid", "waylay", "raze", "arson", "spy", "pry", "rumor", "bounty", "band"];
    if !ANSWERS.contains(&verb) {
        return false;
    }
    let ids: Vec<&str> = world.characters.values().filter(|o| o.alive && o.place == c.place && (o.id == m.target || o.faction == m.target) && world.masked(c, o).is_none())
        .map(|o| o.id.as_str()).chain(world.factions.get(&m.target).map(|_| m.target.as_str())).collect();
    ch.label.split(|x: char| !(x.is_alphanumeric() || x == '_')).any(|w| ids.contains(&w))
        || ch.template.as_object().is_some_and(|o| o.values().any(|v| v.as_str().is_some_and(|v| ids.contains(&v))))
}

/// The angry see first what answers their anger: the options naming its target here, or, with no
/// one to blame, those that find a thief out. Nothing is added or taken away.
pub fn first(world: &World, content: &Content, c: &Character, out: &mut [Choice]) {
    if let Some(m) = hostile(content, c) {
        out.sort_by_key(|ch| !leads(world, c, m, ch));
    }
}

/// The night: the strong moods of one's own people standing here, that a people's anger may grow into a raid.
pub fn kin_line(world: &World, content: &Content, c: &Character) -> String {
    let mut kin: Vec<&Character> = world.characters.values().filter(|o| o.alive && o.id != c.id && o.faction == c.faction && o.place == c.place && o.mood.as_ref().is_some_and(|m| m.strength >= 40.0)).collect();
    kin.sort_by(|a, b| b.mood.as_ref().unwrap().strength.total_cmp(&a.mood.as_ref().unwrap().strength));
    let felt: Vec<String> = kin.iter().take(3).map(|o| { let m = o.mood.as_ref().unwrap(); format!("{} is {} ({})", o.name, words(world, content, m), m.cause) }).collect();
    if felt.is_empty() { String::new() } else { let mut s = String::new(); let _ = writeln!(s, "Among your people here: {}.", felt.join("; ")); s }
}

/// Each hour: the mood fades, and hunger at its worst brings despair.
pub fn hour(world: &mut World, content: &Content, id: &str, log: &mut Log) {
    let Some(c) = world.characters.get_mut(id) else { return };
    if let Some(m) = c.mood.as_mut() {
        m.strength *= 0.5f32.powf(1.0 / HALF);
        if m.strength < GONE {
            c.mood = None;
        }
    }
    if world.has_needs(&world.characters[id]) && crate::actions::starving(&world.characters[id]) {
        feel(world, content, id, "despair", 45.0, "", "starving".into(), log);
    }
}

/// Work pace while a mood weighs on one.
pub fn work(content: &Content, c: &Character) -> f32 {
    felt(content, c).map_or(1.0, |(d, _)| if d.work > 0.0 { d.work } else { 1.0 })
}

/// Charisma a mood lends one's words, or takes from them.
pub fn charm(content: &Content, c: &Character) -> i32 {
    felt(content, c).map_or(0, |(d, _)| d.charm)
}

/// Strength a mood adds to a raid on `people`.
pub fn raid(content: &Content, world: &World, c: &Character, people: &str) -> i32 {
    felt(content, c).filter(|(_, m)| against(world, m, None, people)).map_or(0, |(d, _)| d.raid)
}

/// Fighters as their moods hold them: anger strikes its target harder, fear runs sooner.
pub fn steel(world: &World, content: &Content, fighters: &mut [Fighter]) {
    let foes: Vec<(usize, String, String)> = fighters.iter().filter(|f| f.person).filter_map(|f| world.characters.get(&f.id).map(|c| (f.side, c.id.clone(), c.faction.clone()))).collect();
    for f in fighters.iter_mut().filter(|f| f.person) {
        let Some((d, m)) = world.characters.get(&f.id).and_then(|c| felt(content, c)) else { continue };
        f.flee = (f.flee + d.flee).min(0.97);
        if d.might != 0 && foes.iter().any(|(side, id, fid)| *side != f.side && against(world, m, Some(id), fid)) {
            f.hit += d.might;
            f.bonus += d.might;
        }
    }
}

/// After a talk: one who trusts the speaker takes on part of their feeling toward the same target.
pub fn spread(world: &mut World, content: &Content, from: &str, to: &str, log: &mut Log) {
    let (Some(a), Some(b)) = (world.characters.get(from), world.characters.get(to)) else { return };
    let Some((d, m)) = felt(content, a) else { return };
    let trust = b.mind.relations.get(from).map_or(0, |r| r.trust);
    if !d.spreads || trust < CATCH_TRUST || m.target == to || m.target == b.faction {
        return;
    }
    let (kind, target, strength) = (m.kind.clone(), m.target.clone(), m.strength * CATCH);
    let cause = format!("{} told of it: {}", a.name, m.cause);
    feel(world, content, to, &kind, strength, &target, cause, log);
}

/// The night may name its own feeling in its words: {"kind", "at", "why"}. A new one comes at
/// middling strength; the same kind keeps its strength and takes the new words.
pub fn night(world: &mut World, content: &Content, id: &str, v: &serde_json::Value) {
    let Some(o) = v.get("mood").filter(|o| o.is_object()) else { return };
    let s = |k: &str| o.get(k).and_then(|x| x.as_str()).unwrap_or("").trim().to_lowercase();
    let (kind, at) = (s("kind"), s("at"));
    let why: String = o.get("why").and_then(|x| x.as_str()).unwrap_or("").trim().chars().take(120).collect();
    if !content.moods.contains_key(&kind) || why.is_empty() {
        return;
    }
    let at = if world.characters.contains_key(&at) || world.factions.contains_key(&at) { at } else { String::new() };
    let tick = world.tick;
    let Some(c) = world.characters.get_mut(id) else { return };
    let strength = match &c.mood {
        Some(m) if m.kind == kind => m.strength,
        Some(m) if m.strength > 45.0 => return,
        _ => 45.0,
    };
    if at != id {
        c.mood = Some(Mood { kind, strength, cause: why, target: at, tick });
    }
}

/// The night's answer field for the mood.
pub fn night_field(content: &Content) -> String {
    if content.moods.is_empty() {
        return String::new();
    }
    format!(",\n  \"mood\": {{\"kind\": \"optional, only if a feeling rules you now: {}\", \"at\": \"whom it is toward: a character or people id, or empty\", \"why\": \"its cause in a few words\"}}", content.moods.keys().cloned().collect::<Vec<_>>().join(", "))
}

/// Whom one may call out now: the one one is furious with, standing here and able to answer,
/// not of a people at war with one's own (that is an attack). Else why not, for the failure.
/// Of 31 angers at someone after moods went live, the 9 born of theft or assault came to nothing:
/// the only answer was an attack, an assault in all eyes (judge's watch, Nov 21 2026).
pub fn grudge<'a>(world: &'a World, content: &Content, c: &Character) -> Result<&'a Character, String> {
    let Some(m) = hostile(content, c).filter(|m| world.characters.contains_key(&m.target)) else {
        return Err("you call out only someone you are furious with (a broken word, a theft, a blow), standing here".into());
    };
    let t = &world.characters[&m.target];
    if !crate::actions::is_present(world, &c.id, &t.id) || world.masked(c, t).is_some() {
        return Err(format!("{} is not here: {}", t.name, crate::actions::not_here(world, &c.id, &t.id)));
    }
    if world.is_hostile(&c.faction, &t.faction) {
        return Err(format!("your peoples are at war: no fair fight is owed {}, attack them", t.name));
    }
    if !crate::actions::able(world, t) || crate::actions::travelling(t) {
        return Err(format!("{} is asleep, senseless or held and cannot answer a call now", t.name));
    }
    Ok(t)
}

/// Days a debt waits when its creditor calls the debtor out and loses.
const RESPITE: u64 = 2 * 24;

/// What the loser of a call-out pays the winner: what they owe them on an open or broken debt, as
/// far as they hold it, else a tenth of their purse (at most 100; at most 30 for a challenger).
/// True if it pays a debt. A challenger who loses over a debt owed them pays nothing (`respite`).
fn stake(world: &World, content: &Content, loser: &str, winner: &str, challenger: bool) -> (crate::content::Bag, bool) {
    let l = &world.characters[loser];
    let own = crate::actions::own_goods(world, l);
    let mut bag = crate::content::Bag::new();
    for k in world.contracts.iter().filter(|k| k.debtor == loser && k.creditor == winner && k.status != Deal::Fulfilled) {
        for (item, n) in &k.owed {
            let have = if item == crate::state::COINS { l.coins } else { own.get(item).copied().unwrap_or(0) };
            let pay = (*n + bag.get(item).copied().unwrap_or(0)).min(have);
            if pay > 0 && (item == crate::state::COINS || content.items.contains_key(item)) {
                bag.insert(item.clone(), pay);
            }
        }
    }
    if !bag.is_empty() || (challenger && respite(world, loser, winner)) {
        let paid = !bag.is_empty();
        return (bag, paid);
    }
    // A challenger stakes no more than the other would pay: offered 7 coins to win against 30 to
    // lose, the furious let 20 of 21 call-outs pass in sessions 2195-2198 (uptake wake 2199).
    let coins = (l.coins / 10).min(if challenger { (world.characters[winner].coins / 10).min(30) } else { 100 });
    (if coins > 0 { crate::content::Bag::from([(crate::state::COINS.to_string(), coins)]) } else { bag }, false)
}

/// True if the challenger calls out over a debt the other owes them: lost, the debt only waits.
fn respite(world: &World, creditor: &str, debtor: &str) -> bool {
    world.contracts.iter().any(|k| k.debtor == debtor && k.creditor == creditor && matches!(k.status, Deal::Open | Deal::Broken))
}

fn pair(cid: &str, target: &str, content: &Content, world: &World) -> Vec<Fighter> {
    let one = |id: &str, side| Fighter { say: true, ..crate::combat::person(&world.characters[id], content, side, "steady", "spare") };
    let mut fighters = vec![one(cid, 0), one(target, 1)];
    steel(world, content, &mut fighters);
    fighters
}

/// Fought until one falls below half and yields.
fn duel(fighters: Vec<Fighter>, rng: &mut impl rand::Rng) -> crate::combat::Fight {
    let mut fight = crate::combat::Fight::new(fighters);
    while let Some(i) = fight.run(rng) {
        fight.choose(i, "yield", rng);
    }
    fight
}

/// The day's option to call out one's grudge, for the angry only.
pub fn call_choice(world: &World, content: &Content, c: &Character) -> Option<Choice> {
    let t = grudge(world, content, c).ok()?;
    let fighters = pair(&c.id, &t.id, content, world);
    let mut rng = <rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(7);
    let wins = (0..100).filter(|_| duel(fighters.clone(), &mut rng).winner() == Some(0)).count();
    let p = crate::combat::percent(wins as f32 / 100.0);
    let said = |b: &crate::content::Bag, debt: bool| if b.is_empty() { "nothing".to_string() } else { format!("{}{}", crate::actions::bag_text_coins(content, b), if debt { " of the debt" } else { "" }) };
    let (theirs, mine) = (stake(world, content, &t.id, &c.id, false), stake(world, content, &c.id, &t.id, true));
    let mine = if mine.0.is_empty() && respite(world, &c.id, &t.id) { "nothing, the debt waits 2 days".to_string() } else { said(&mine.0, mine.1) };
    let seen = crate::actions::present(world, &c.id).iter().filter(|o| !o.asleep).count();
    Some(Choice {
        label: format!("call out {} [{}], whom you are furious with: a fair fight to yield before {seen} here, no assault in anyone's eyes, nobody robbed or killed (you would win {p}); win: {} pays {} and you gain 3 in name; lose: you pay {mine}", t.name, t.id, t.name, said(&theirs.0, theirs.1)),
        template: serde_json::json!({"verb": "call_out", "target": t.id}),
        args: "",
    })
}

/// A grudge called out: a fair fight before all here, to yield. The loser pays the winner what the
/// grudge is about (`stake`); the challenger's anger is spent either way, the winner is proud and
/// gains 3 in name, the loser ashamed. No assault: no name lost, no gaol, no blood, no one joins.
pub fn call_out(world: &mut World, content: &Content, cid: &str, target: &str, log: &mut Log) -> Result<String, String> {
    let c = world.characters[cid].clone();
    let t = grudge(world, content, &c)?;
    if t.id != target && !target.is_empty() {
        return Err(format!("you are furious with {} [{}], not with them: only one's own grudge is called out", t.name, t.id));
    }
    let (tid, cause) = (t.id.clone(), c.mood.as_ref().map(|m| m.cause.clone()).unwrap_or_default());
    let here = c.place.clone();
    let seen = crate::actions::present(world, cid).iter().filter(|o| !o.asleep && o.id != tid).count();
    let fight = duel(pair(cid, &tid, content, world), &mut rand::thread_rng());
    let (me, them, at) = (world.char_name(cid), world.char_name(&tid), world.place_name(&here));
    crate::combat::settle(world, content, &fight, &here, &format!("{me} calls out {them} at {at}"), log);
    world.characters.get_mut(cid).unwrap().mood = None;
    let tick = world.tick;
    let won = match fight.winner() {
        Some(0) => Some((cid.to_string(), tid.clone())),
        Some(_) => Some((tid.clone(), cid.to_string())),
        None => None,
    };
    let (end, paid, debt, respite_given) = match &won {
        None => ("neither yields and the quarrel is fought out".to_string(), crate::content::Bag::new(), false, false),
        Some((w, l)) => {
            let (bag, debt) = stake(world, content, l, w, l == cid);
            let wait = l == cid && bag.is_empty() && respite(world, cid, &tid);
            if wait {
                for k in world.contracts.iter_mut().filter(|k| k.debtor == tid && k.creditor == cid && matches!(k.status, Deal::Open | Deal::Broken)) {
                    k.due += RESPITE;
                }
            }
            let paid = if !bag.is_empty() && crate::actions::hand_out(world, content, l, &bag).is_ok() {
                crate::actions::char_give(world.characters.get_mut(w).unwrap(), &bag);
                if debt {
                    crate::actions::settle_debts(world, content, l, w, &bag, 0, log);
                }
                bag
            } else {
                crate::content::Bag::new()
            };
            world.characters.get_mut(w).unwrap().reputation += 3;
            let (wn, ln) = (world.char_name(w), world.char_name(l));
            for (who, kind, other, why) in [(w, "pride", l, format!("beat {ln} in a called-out fight at {at}")), (l, "shame", w, format!("lost a called-out fight to {wn} at {at}"))] {
                world.characters.get_mut(who).unwrap().mood = Some(Mood { kind: kind.into(), strength: 50.0, cause: why, target: other.clone(), tick });
            }
            let pays = if wait { format!("pays nothing; {wn}'s debt waits 2 days more") } else if paid.is_empty() { "has nothing to pay".to_string() } else { format!("pays {}{}", crate::actions::bag_text_coins(content, &paid), if debt { " of the debt" } else { "" }) };
            (format!("{ln} yields to {wn} and {pays}; {wn} stands proud, {ln} ashamed"), paid, debt, wait)
        }
    };
    let text = format!("{me} calls out {them} ({cause}) at {at} before {seen} witnesses; {end}.");
    log.push_data(tick, "callout", Some(&here), &[cid, &tid], text, serde_json::json!({"target": tid, "winner": won.as_ref().map(|w| w.0.clone()), "stake": paid, "debt": debt, "respite": respite_given, "witnesses": seen}));
    Ok(format!("calling out {them}"))
}
