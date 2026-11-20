//! Moods: one ruling feeling a character holds, raised by the engine where something befalls them
//! (a kinsman slain, a purse cut, a raid, a feast), fading by itself, told in one line and felt in play
//! as fixed modifiers (the user, Nov 20 2026: "a simulation of people"). Kinds and effects are content.

use crate::combat::Fighter;
use crate::content::{Content, MoodDef};
use crate::events::Log;
use crate::state::{Character, Mood, World};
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

/// The one line one sees of one's mood (day, talk and night).
pub fn line(world: &World, content: &Content, c: &Character) -> String {
    let Some(m) = c.mood.as_ref().filter(|m| m.strength >= GONE) else { return String::new() };
    let Some(d) = content.moods.get(&m.kind) else { return String::new() };
    let how = if m.strength >= 70.0 { "deeply " } else if m.strength < FELT { "faintly " } else { "" };
    let effect = if m.strength >= FELT && !d.effect.is_empty() { format!(" While it lasts {}.", d.effect) } else { String::new() };
    format!("You are {how}{}: {}, Day {}.{effect}\n", words(world, content, m), m.cause, crate::state::day_of(m.tick))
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
