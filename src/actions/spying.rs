//! Tracking thieves, prying and spying.

use super::*;

/// What `track` takes for the thieves' tracks from a store robbed where one stands.
pub const THIEVES: &str = "thieves";
/// Hours a laden thief's tracks from a robbed store can be followed.
pub const THEFT_TRACKS: u64 = 48;

/// The thefts from a people's store here whose thieves' tracks `c` can still follow, the dearest
/// first: one who tracks, the thief of another people, the tracks from here still in their trail.
pub fn theft_trails(world: &World, content: &Content, c: &Character) -> Vec<usize> {
    if skill_level(c, "tracking") == 0 || c.faction.is_empty() {
        return vec![];
    }
    let mut out: Vec<usize> = (0..world.clues.len()).filter(|i| {
        let k = &world.clues[*i];
        !k.poison && !k.people.is_empty() && k.let_in.is_empty() && k.victim.ends_with("stockpile") && k.place == c.place && world.tick < k.tick + THEFT_TRACKS && !k.solved_by.contains(&c.id)
            && world.characters.get(&k.thief).is_some_and(|t| t.alive && t.faction != c.faction && t.trail.iter().any(|s| s.place == k.place && s.tick >= k.tick))
    }).collect();
    let worth = |i: &usize| world.clues[*i].items.iter().map(|(k, n)| if k == COINS { *n } else { n * content.items.get(k).map_or(1, |d| d.value.max(1)) }).sum::<u32>();
    out.sort_by_key(|i| (std::cmp::Reverse(worth(i)), std::cmp::Reverse(*i)));
    out
}

/// A tracker's odds on a theft's tracks: to pick them up by the store, and at each place on. A
/// laden thief leaves heavier tracks than one walking: their stealth counts a tenth.
pub(super) fn theft_odds(world: &World, content: &Content, c: &Character, k: &Clue) -> (f64, f64) {
    let stealth = world.characters.get(&k.thief).map_or(0, |t| skill_level(t, "stealth"));
    let ago = world.tick.saturating_sub(k.tick);
    let odds = ((0.45 + 0.05 * skill_level(c, "tracking") as f64 - 0.003 * stealth as f64 - 0.005 * ago as f64) * tool_mult(c, content, "tracking") as f64).clamp(0.15, 0.95);
    (odds, (odds + 0.3).min(0.95))
}

/// Read a robbed store's thieves' tracks from here to where they end, place by place: lost on the
/// way, they tell only how far they went; read to the end, they name the thief to the tracker and
/// to the robbed people's folk awake here, who may claim or seize (the tracker may be hired from
/// another people). A laden thief leaves heavier tracks than one walking: stealth counts a tenth.
pub(super) fn track_thieves(world: &mut World, content: &Content, cid: &str, log: &mut Log) -> Result<(String, serde_json::Value), String> {
    let c = world.characters[cid].clone();
    let i = *theft_trails(world, content, &c).first().ok_or("no store was robbed here in two days whose thieves' tracks you can still follow (one who tracks, of another people than the thief)")?;
    let k = world.clues[i].clone();
    let t = world.characters[&k.thief].clone();
    let from = t.trail.iter().rposition(|s| s.place == k.place && s.tick >= k.tick).unwrap();
    let mut path: Vec<String> = t.trail[from + 1..].iter().map(|s| s.place.clone()).collect();
    if path.last().unwrap_or(&k.place) != &t.place {
        path.push(t.place.clone());
    }
    let (odds, on) = theft_odds(world, content, &c, &k);
    practice(world.tick, world.characters.get_mut(cid).unwrap(), "tracking", 3.0);
    wear(world, content, cid, Some("tracking"), log);
    let mut rng = rand::thread_rng();
    // The first step from the store is the hard one; the road beyond follows more easily.
    let mut read = 0;
    while read < path.len() && rng.gen_bool(if read == 0 { odds } else { on }) {
        read += 1;
    }
    let lost = read < path.len() || path.is_empty() && !rng.gen_bool(odds);
    let at = format!("{:02}:00", hour_of(world.tick));
    let (me, store) = (c.name.clone(), k.victim.clone());
    let way: Vec<String> = path[..read].iter().map(|p| world.place_name(p)).collect();
    let data = json!({"theft": true, "people": k.people, "thief": if lost { "" } else { k.thief.as_str() }});
    if lost {
        let so_far = if way.is_empty() { "lose them in the trodden ground by the store".to_string() } else { format!("follow them toward {} and lose them there", way.join(", then ")) };
        world.characters.get_mut(cid).unwrap().mind.today.push_back(format!("{at} You read the tracks of whoever took {} from {store} and {so_far}; they lie till {}, each read another try ({:.0}% by the store, {:.0}% each place on; a better tracker or a tracking tool reads more).",
            bag_text_coins(content, &k.items), clock(k.tick + THEFT_TRACKS), 100.0 * odds, 100.0 * on));
        return Ok((format!("{me} reads the tracks of whoever took {} from {store} and {so_far}.", bag_text_coins(content, &k.items)), data));
    }
    let end = world.place_name(path.last().unwrap_or(&k.place));
    let what = bag_text_coins(content, &k.items);
    let robbed: Vec<String> = present(world, cid).iter().filter(|o| !o.asleep && o.faction == k.people).map(|o| o.id.clone()).collect();
    for s in std::iter::once(cid.to_string()).chain(robbed.iter().cloned()) {
        if !world.clues[i].solved_by.contains(&s) {
            world.clues[i].solved_by.push(s.clone());
        }
        world.characters.get_mut(&s).unwrap().mind.knowledge.push(format!("{} stole {what} from {store}: {me} followed the tracks to {end} (Day {}).", t.name, day_of(world.tick)));
    }
    let way = if way.len() > 1 { format!(" by {}", way[..way.len() - 1].join(", ")) } else { String::new() };
    let told = if robbed.is_empty() { String::new() } else { format!(", before {}", robbed.iter().map(|r| world.char_name(r)).collect::<Vec<_>>().join(", ")) };
    Ok((format!("{me} follows the thieves' tracks from {store}{way} to {end}: they are {}'s, who took {what}{told}!", t.name), data))
}

/// Where in `t`'s tracks they stood at `place` within TRACKS_KEEP hours, the latest.
pub fn fresh_track(world: &World, t: &Character, place: &str) -> Option<usize> {
    t.trail.iter().rposition(|s| s.place == place && s.tick + TRACKS_KEEP >= world.tick)
}

/// Tracks read where one stands: the next place someone went from here, not where they are now, so
/// a hunt is walked hop by hop. Tracking, and a tool for it, against their stealth and the tracks' age.
pub(super) fn track(world: &mut World, content: &Content, cid: &str, whom: &str, log: &mut Log) -> Result<String, String> {
    let c = world.characters[cid].clone();
    let Some(t) = world.characters.get(whom).filter(|t| t.alive && t.id != cid).cloned() else {
        return Err(format!("no one living called '{whom}' to track"));
    };
    let name = world.char_name(whom);
    if t.place == c.place {
        return Err(format!("{name} is here"));
    }
    let Some(i) = fresh_track(world, &t, &c.place) else {
        return Err(format!("no tracks of {name} here younger than a day; read them where they last stood"));
    };
    let to = world.place_name(&t.trail.get(i + 1).map_or(t.place.clone(), |s| s.place.clone()));
    let ago = world.tick - t.trail[i].tick;
    let odds = ((0.3 + 0.05 * skill_level(&c, "tracking") as f64 - 0.03 * skill_level(&t, "stealth") as f64 - 0.01 * ago as f64) * tool_mult(&c, content, "tracking") as f64).clamp(0.1, 0.95);
    practice(world.tick, world.characters.get_mut(cid).unwrap(), "tracking", 2.0);
    wear(world, content, cid, Some("tracking"), log);
    let at = format!("{:02}:00", hour_of(world.tick));
    let me = world.characters.get_mut(cid).unwrap();
    if !rand::thread_rng().gen_bool(odds) {
        me.mind.today.push_back(format!("{at} You lose {name}'s tracks in the trodden ground here."));
        return Ok(format!("{} looks for {name}'s tracks and loses them.", c.name));
    }
    me.mind.today.push_back(format!("{at} You read {name}'s tracks: {ago}h ago they went from here toward {to}."));
    Ok(format!("{} reads {name}'s tracks: gone toward {to}.", c.name))
}

/// Prying into someone's affairs finds what they hold true themselves: the lines of their own
/// story, beliefs, memories, secret and feelings that touch the words asked about. Orren hunted
/// "Marta's writing under the shed board" through 6 crafts, a steal of no item and 10 attacks, and
/// Cerys suspected Petra of poisoning her father for 53 days with no way to learn more (sessions 467-481).
/// The one pried on, if awake here, may notice; nothing found answers the question too.
/// Words too common to tell one line from another.
pub(super) const STOPWORDS: [&str; 24] = ["the", "and", "for", "with", "about", "their", "they", "them", "what", "where", "when", "who", "whom", "which", "that", "this", "from", "have", "has", "had", "any", "his", "her", "was"];

pub(super) fn pry(world: &mut World, content: &Content, cid: &str, whom: &str, about: &str, log: &mut Log) -> Result<String, String> {
    // Veyra pried into "the dead" for Hesk's casebook and Brenna into "the thieves' den" for Elspeth's
    // belongings, 7 times for nothing (session 564): naming no one means the dead one named in the asking.
    let asked: Vec<String> = about.to_lowercase().split(|ch: char| !ch.is_alphanumeric()).map(str::to_string).collect();
    let dead = || world.characters.values().filter(|o| !o.alive && o.id != cid);
    // Those one can pry on here: awake or asleep here (not in their own people's hideout) or living here.
    let place = world.characters[cid].place.clone();
    let mine = world.characters[cid].faction.clone();
    let near = |o: &&Character| o.alive && o.id != cid && (o.place == place && !(o.faction != mine && world.hideout(&o.faction, &place))
        || home_of(world, content, &o.id).is_some_and(|(pid, _)| pid == place));
    // 30 pries in 30 w1 sessions (Oct 31-Nov 3 2026) failed on a name, a people or a place for whom,
    // told only the dead: a name word picks one here, a people one of its folk here.
    let said: Vec<String> = whom.to_lowercase().split(|ch: char| !ch.is_alphanumeric()).filter(|w| w.len() > 2).map(str::to_string).collect();
    // Corvin Thorne pried "black_library" twice (the_black_library), others "ashford_folk", "The Whispering
    // Fen", "The Ashen Ruins" (13 of 36 failed pries since tick 140000): a people loosely named, or the place
    // one stands in, picks one of those here, a stranger first.
    let folk = Some(find_faction(world, whom)).filter(|f| world.factions.contains_key(f));
    let key = |x: &str| norm(x).trim_start_matches("the_").replace('_', "");
    let this_place = key(whom) == key(&place) || key(whom) == key(&world.place_name(&place));
    let by_word = || world.characters.values().filter(near).find(|o| o.name.to_lowercase().split(|ch: char| !ch.is_alphanumeric()).any(|w| w.len() > 2 && said.iter().any(|a| a == w)));
    let exact = world.characters.get(whom).filter(|o| o.id != cid);
    // Session 1263: Corvin Thorne pried "seraphine" three times meaning Seraphine Voss, whose home is
    // here, and the id took Seraphine Vex far off: a far id gives way to a namesake one can pry on here.
    let whom = match exact.filter(|o| !o.alive || near(o)).or_else(by_word).or(exact) {
        Some(o) => o.id.clone(),
        None => by_word()
            .or_else(|| world.characters.values().filter(near).find(|o| folk.as_deref() == Some(o.faction.as_str())))
            .or_else(|| world.characters.values().filter(near).filter(|_| this_place).min_by_key(|o| o.faction == mine))
            .or_else(|| dead().find(|o| o.name.to_lowercase().split_whitespace().any(|w| w.len() > 3 && asked.iter().any(|a| a == w))))
            .map(|o| o.id.clone()).ok_or_else(|| {
            let here: Vec<String> = world.characters.values().filter(near).map(|o| format!("{} [{}]", o.name, o.id)).collect();
            let names: Vec<String> = dead().map(|o| format!("{} [{}]", o.name, o.id)).collect();
            format!("name one person by id: here {}; or one of the dead ({}). A people's plans are found by spying, a theft by investigating",
                if here.is_empty() { "nobody".to_string() } else { here.join(", ") }, names.join(", "))
        })?,
    };
    let whom = whom.as_str();
    let o = world.characters[whom].clone();
    let c = world.characters[cid].clone();
    let home_here = home_of(world, content, whom).is_some_and(|(pid, _)| pid == c.place);
    // One at their people's hideout is not found there, nor their home (Oct 29 2026: pried by id).
    let hidden = o.faction != c.faction && world.hideout(&o.faction, &c.place);
    if o.alive && (hidden || o.place != c.place && !home_here) {
        let here: Vec<String> = world.characters.values().filter(near).map(|o| format!("{} [{}]", o.name, o.id)).collect();
        return Err(format!("{} is not here and has no home here; pry where they are or live, or into the affairs of the dead anywhere; here you may pry on {}", o.name,
            if here.is_empty() { "nobody".to_string() } else { here.join(", ") }));
    }
    let words: Vec<String> = about.to_lowercase().split(|ch: char| !ch.is_alphanumeric()).filter(|w| w.len() > 2 && !STOPWORDS.contains(w)).map(str::to_string).collect();
    if words.is_empty() {
        return Err("say what you want to learn of them (a few words: a deed, a person, a thing)".into());
    }
    let m = &o.mind;
    // A loose tongue babbles to anyone and never notices the asking; it gives away even a secret kept in cipher.
    let loose = o.loose_until > world.tick || o.drunk > 0;
    let ciphered = !loose && o.inventory.iter().any(|(k, n)| *n > 0 && content.items.get(k).is_some_and(|d| d.ciphers));
    let secret = if ciphered { String::new() } else { o.secret.clone() };
    let mut lines: Vec<String> = [secret, m.story.clone()].into_iter().chain(m.knowledge.iter().cloned()).chain(m.memories.iter().rev().take(12).map(|x| x.text.clone())).collect();
    lines.extend(m.relations.iter().map(|(w, r)| format!("of {}: {}", world.char_name(w), r.note)));
    // A secret alliance is held in its people's minds, and a loose tongue or a sharp ear gets it out.
    let shut = !loose && sealed(world, content, &o.faction, &o.inventory, &c);
    let mut sworn: Vec<(String, String)> = world.factions.get(&o.faction).filter(|_| !shut).map_or(vec![], |f| f.secret.iter().map(|x| (pact_key(&o.faction, x), format!("{} are secretly sworn allies of {}.", f.name, people_name(world, x)))).collect());
    // So is a secret marriage, and it is found out the same way.
    if o.wed_secret && !o.spouse.is_empty() && !shut {
        sworn.push((wed_key(whom, &o.spouse), format!("{} is secretly married to {}, wed as spouses.", o.name, world.char_name(&o.spouse))));
    }
    lines.extend(sworn.iter().map(|p| p.1.clone()));
    // What they saw lying about the valley: a pile is found out by asking of the place or the goods.
    let piles: Vec<(&String, &Seen, String)> = o.seen.iter().filter(|(_, s)| !s.ground.is_empty() || !s.stalls.is_empty()).map(|(pid, s)| (pid, s, format!("They saw at {}.", crate::view::seen_text(world, content, pid, s, false)))).collect();
    lines.extend(piles.iter().map(|p| p.2.clone()));
    let mut hits: Vec<(usize, String)> = lines.iter().flat_map(|l| l.split_inclusive(['.', '!', '?', ';'])).map(|x| x.trim().to_string())
        .map(|x| (words.iter().filter(|w| x.to_lowercase().contains(w.as_str())).count(), x)).filter(|(n, _)| *n > 0).collect();
    hits.sort_by_key(|h| std::cmp::Reverse(h.0));
    hits.dedup_by(|a, b| a.1 == b.1);
    let heard = ear(&c, content).map_or(0.0, |e| e.1 as f64) + insight(world, content, &c.faction);
    let odds = if loose { 0.95 } else { ((0.35 + 0.06 * skill_level(&c, "investigation") as f64 + 0.03 * skill_level(&c, "stealth") as f64 - 0.04 * skill_level(&o, "stealth") as f64).clamp(0.15, 0.9) + heard).min(0.95) };
    practice(world.tick, world.characters.get_mut(cid).unwrap(), "investigation", 2.0);
    wear(world, content, cid, Some("pry"), log);
    // As each sees the other: a masked one is pried on, or caught prying, by their guise.
    let them = world.masked(&c, &o).map_or(o.name.clone(), |g| g.name.clone());
    let (me, seen) = (c.name.clone(), world.masked(&o, &c).map_or(c.name.clone(), |g| g.name.clone()));
    if !rand::thread_rng().gen_bool(odds) {
        // Uptake wake 1847: the confessor's tincture went unmade 12 sessions at the Library (faith 28,
        // 45 nightshade, 644 wheat) while its sleuths (Ilyra, investigation 73) were never told it exists.
        let tip = content.recipes.values().filter_map(|r| r.outputs.keys().find(|k| content.items.get(*k).is_some_and(|d| d.loosens > 0)).map(|k| (r, k)))
            .max_by_key(|(_, k)| content.items[*k].loosens).map(|(r, k)| {
            let path = content.path_of(&r.skill).filter(|_| r.path_rank > 0).map_or(String::new(), |p| format!(" of a people {} deep on the {p} path", r.path_rank));
            format!(" A {} slipped into their cup first (steeped at {} {}, at {}{path}) loosens their tongue {}h: prying then hardly fails, is never caught and finds even what is kept in cipher.",
                content.item_name(k), r.skill, r.min_skill, r.station.as_deref().map_or("any hearth".to_string(), |s| format!("a {s}")), content.items[k].loosens)
        }).unwrap_or_default();
        let hushed = c.inventory.iter().any(|(k, n)| *n > 0 && content.items.get(k).is_some_and(|d| d.hushed));
        if o.alive && o.place == c.place && !o.asleep && !loose && !hushed {
            log.push(world.tick, "pry", None, &[whom], format!("{} catches {seen} prying into their affairs, asking about \"{}\".", o.name, about.chars().take(80).collect::<String>()));
            return Ok(format!("{me} pries into {them}'s affairs about \"{about}\", and {them} catches them at it.{tip}"));
        }
        return Ok(format!("{me} pries into {them}'s affairs about \"{about}\" but learns nothing yet.{tip}"));
    }
    if hits.is_empty() {
        return Ok(format!("{me} pries into {them}'s affairs about \"{about}\": nothing of it among their things, their words or what they keep in mind."));
    }
    // Veyra pried into dead Rufus four times in a row for the same lines (lab): what one knows already is not found again.
    let known: Vec<&String> = c.mind.knowledge.iter().chain(c.intel.iter().map(|i| &i.text)).collect();
    let found: Vec<String> = hits.into_iter().map(|h| h.1.chars().take(240).collect::<String>()).filter(|l| !known.iter().any(|k| k.contains(l.as_str()))).take(if loose { 3 } else { 2 }).collect();
    if found.is_empty() {
        return Ok(format!("{me} pries into {them}'s affairs about \"{about}\" and finds nothing more than they know already."));
    }
    for (pid, s, _) in piles.iter().filter(|p| found.iter().any(|l| p.2.contains(l.as_str()))) {
        world.learn(cid, pid, s);
    }
    let pacts = sworn.into_iter().filter(|p| found.iter().any(|l| l.contains(&p.1))).map(|p| p.0).collect();
    world.note(cid, Intel { tick: world.tick, about: whom.to_string(), text: format!("{them}'s own mind: \"{}\"", found.join(" ... ")), pacts, from: None, guard: None }, false, content);
    Ok(format!("{me} pries into {them}'s affairs and learns what they hold: \"{}\"", found.join(" ... ")))
}

/// A people's secret alliances and weddings are in cipher while a cipher wheel (once the sealed
/// cipher case, folded in at craft wake 1363) lies in their store, unless the one reading carries a cipher wheel: Corvin Thorne of the Library wanted a cipher
/// case for a spymaster (session 889), while Ashford and the Brotherhood kept a secret pact any pry could find.
/// So are one's own while they carry a cipher wheel (`own`, their pack; the letter case folded in, 1549): Seraphine Voss wanted
/// marriages and bargains kept in the hand of those who made them, not in any archive's (session 910).
pub(super) fn sealed(world: &World, content: &Content, fid: &str, own: &Bag, reader: &Character) -> bool {
    let has = |b: &Bag, f: fn(&crate::content::ItemDef) -> bool| b.iter().any(|(k, n)| *n > 0 && content.items.get(k).is_some_and(f));
    // A chancery of seals keeps its people's secrets sealed with no seal at hand, and a cipher breaks
    // its seal only so often (court 30: seals in a hundred a level, at most 90).
    let chancery = crate::state::power(world, content, fid, "seals").min(90);
    if chancery > 0 && (!has(&reader.inventory, |d| d.ciphers) || rand::random::<f32>() * 100.0 < chancery as f32) {
        return true;
    }
    (has(own, |d| d.seals) || world.factions.get(fid).is_some_and(|f| has(&f.stockpile, |d| d.seals))) && !has(&reader.inventory, |d| d.ciphers)
}

/// How much likelier a people's archive makes their prying and spying.
pub(super) fn insight(world: &World, content: &Content, fid: &str) -> f64 {
    world.works(fid, content).map(|d| d.insight).fold(0.0, f64::max)
}

/// A spy mission at another people's home learns what their stockpile there does not show: what
/// their people mean to do today and where they are, their guards, aims and fattest home purses. The Brotherhood asked for spy missions to learn
/// the state of affairs that is not common knowledge (session 748). Their own awake may catch it.
pub(super) fn spy(world: &mut World, content: &Content, cid: &str, log: &mut Log) -> Result<String, String> {
    let c = world.characters[cid].clone();
    let Some((fid, f)) = world.factions.iter().find(|(id, f)| f.home == c.place && **id != c.faction).map(|(id, f)| (id.clone(), f.clone())) else {
        return Err("spy where another people lives: their stores and council are at their home".into());
    };
    // Those hidden in a hideout watch too: they see everyone (Oct 29 2026: they never caught a spy).
    let eyes: Vec<Character> = world.characters.values().filter(|o| o.alive && o.place == c.place && !travelling(o) && o.faction == fid && !o.asleep).cloned().collect();
    let sharp = eyes.iter().map(|o| skill_level(o, "investigation")).max().unwrap_or(0);
    // A stranger is watched; one they know goes about their home unremarked.
    let trust = world.trust(cid, &fid);
    let eased = if trust >= INNER { 0.2 } else if trust >= TRUSTED { 0.1 } else if trust >= KNOWN { 0.0 } else { -0.15 };
    let odds = ((0.5 + eased + 0.03 * (skill_level(&c, "stealth") + skill_level(&c, "investigation")) as f64 - 0.08 * eyes.len() as f64 - 0.02 * sharp as f64).clamp(0.15, 0.9) + insight(world, content, &c.faction)).min(0.95);
    practice(world.tick, world.characters.get_mut(cid).unwrap(), "stealth", 2.0);
    practice(world.tick, world.characters.get_mut(cid).unwrap(), "investigation", 1.0);
    let me = c.name.clone();
    if !rand::thread_rng().gen_bool(odds) {
        if let Some(o) = eyes.first() {
            let seen = world.masked(o, &c).map_or(c.name.clone(), |g| g.name.clone());
            log.push(world.tick, "pry", None, &[o.id.as_str()], format!("{} catches {seen} spying on {}'s stores and council.", o.name, f.name));
            let burnt = trust >= KNOWN && world.guise(&c).is_none();
            world.burn(cid, &fid);
            return Ok(format!("{me} spies on {} and {} catches them at it{}.", f.name, o.name, if burnt { "; the trust they had among them is gone" } else { "" }));
        }
        return Ok(format!("{me} spies on {} but learns little yet: doors shut, nobody talks.", f.name));
    }
    // What standing at their home does not show already: where their people and guards are, what
    // each means to do today, and whose home holds the most coin.
    let guards = world.creatures.iter().filter(|m| m.faction.as_deref() == Some(fid.as_str())).count();
    let home = world.creatures.iter().filter(|m| m.faction.as_deref() == Some(fid.as_str()) && m.place == f.home).count();
    let folk: Vec<&Character> = world.characters.values().filter(|o| o.alive && o.faction == fid).collect();
    let short = |s: &str, n: usize| s.chars().take(n).collect::<String>();
    let plans: Vec<String> = folk.iter().take(6).map(|o| {
        let at = if o.place == f.home { String::new() } else { format!(" (at {})", world.place_name(&o.place)) };
        format!("{}{at}: {}", o.name, if o.mind.plan.is_empty() { "no plan".into() } else { short(&o.mind.plan, 90) })
    }).collect();
    // Coin is carried now, not stashed (32k in packs, 2 homes with any, w1 Nov 2026): every report
    // read "coins in homes: none". The fattest purses, packs and homes, and where they walk.
    let mut purses: Vec<(u32, String)> = folk.iter().map(|o| {
        let home = home_of(world, content, &o.id).map_or(0, |(_, h)| h.stash.get(COINS).copied().unwrap_or(0));
        let home_text = if home > 0 { format!(", {home} at home") } else { String::new() };
        (o.coins + home, format!("{} carries {} at {}{home_text}", o.name, o.coins, world.place_name(&o.place)))
    }).filter(|p| p.0 > 0).collect();
    purses.sort_by_key(|p| std::cmp::Reverse(p.0));
    let purses: Vec<String> = purses.into_iter().take(3).map(|p| p.1).collect();
    let aims: Vec<&str> = f.aims.iter().map(|a| a.text.as_str()).collect();
    // Their secret alliances and the offers before their council first: a told report is cut short.
    let shut = sealed(world, content, &fid, &Bag::new(), &c);
    let sworn: Vec<&str> = f.secret.iter().filter(|_| !shut).map(|x| people_name(world, x)).collect();
    let offers: Vec<String> = f.proposals.iter().filter(|p| matches!(p.motion, Motion::Accept { .. } | Motion::JoinWar { .. } | Motion::Redress { .. } | Motion::Wergild { .. })).map(|p| motion_text(world, content, &p.motion)).collect();
    let guard = guard_of(world, content, &fid);
    // What one learns is what they let one near: a stranger counts guards and walls (the user, Nov 17 2026).
    let inner = trust >= INNER;
    let sworn: Vec<&str> = sworn.into_iter().filter(|_| inner).collect();
    let offers: Vec<String> = offers.into_iter().filter(|_| inner).collect();
    let mut text = format!("{}, spied on {}: {}{}{guards} guards and minions, {home} at home; their store's defense about {} (walls {}, counted three times in a raid)",
        f.name, clock(world.tick),
        if sworn.is_empty() { String::new() } else { format!("secretly sworn allies of {}; ", sworn.join(", ")) },
        if offers.is_empty() { String::new() } else { format!("before their council: {}; ", offers.join("; ")) },
        guard.defense, guard.walls);
    if trust >= KNOWN {
        text += &format!("; fattest purses (a pickpocket's or a steal-in's): {}", if purses.is_empty() { "none".into() } else { purses.join(", ") });
    }
    if trust >= TRUSTED {
        text += &format!("; aims: {}; their plans: {}", if aims.is_empty() { "none".into() } else { short(&aims.join("; "), 160) }, plans.join("; "));
    }
    text += ".";
    let more = if inner { world.bought(cid, &fid).map_or(String::new(), |o| format!(" {} in your pay told you the rest.", o.name)) } else {
        let next = if trust >= TRUSTED { "their secret allies and council" } else if trust >= KNOWN { "their aims and plans" } else { "whose homes hold coin" };
        // The court path's letter of credence stood unsealed some 80 sessions while the Pact and the
        // Library stood at its rank, the Library's course asking spies; no spy was told of it (craft wake 1849).
        let letter = content.recipes.iter().find(|(_, r)| r.outputs.keys().any(|k| content.items.get(k).is_some_and(|d| d.credence > 0.0 && !d.embassy))
            && path_short(world, content, &c.faction, content.path_of(&r.skill), r.path_rank).is_none())
            .map_or(String::new(), |(_, r)| format!(", or hand one of them a letter of credence (+{} trust each; your people's {} of {} seal them of {})",
                r.outputs.keys().filter_map(|k| content.items.get(k)).map(|d| d.credence).fold(0.0, f32::max), r.skill, r.min_skill, bag_text_coins(content, &r.inputs)));
        format!(" You are {} to them (trust {:.0}); {next} you learn once they trust you more: deal with their folk unmasked, and keep among them uncaught{letter}.", trust_name(trust), trust)
    };
    let pacts = f.secret.iter().filter(|_| !shut && inner).map(|x| pact_key(&fid, x)).collect();
    world.note(cid, Intel { tick: world.tick, about: fid.clone(), text: text.clone(), pacts, from: None, guard: Some(guard) }, true, content);
    Ok(format!("{me} spies unseen on {text}{more}"))
}

/// A theft here this week that this person may still unravel: not their own people's (they know that work,
/// and Rufus traced his brother Alban 13 times for nothing), nor one they have solved.
/// Where a worked-out theft's goods lie now, read by a master's tracing glass: Sherlock and Gareth
/// named Corvin and Bob for Wardens' goods (session 786) but none could say where the take went.
pub(super) fn trail(world: &World, content: &Content, thief: &Character, items: &Bag) -> String {
    let home = home_of(world, content, &thief.id);
    let (mut pack, mut kept) = (Bag::new(), Bag::new());
    for (i, n) in items {
        let p = (if i == COINS { thief.coins } else { thief.inventory.get(i).copied().unwrap_or(0) }).min(*n);
        let h = home.and_then(|(_, b)| b.stash.get(i).copied()).unwrap_or(0).min(n - p);
        if p > 0 {
            pack.insert(i.clone(), p);
        }
        if h > 0 {
            kept.insert(i.clone(), h);
        }
    }
    let mut out = Vec::new();
    if !pack.is_empty() {
        out.push(format!("they still carry {} (now at {})", bag_text_coins(content, &pack), world.place_name(&thief.place)));
    }
    if let Some((pid, b)) = home.filter(|_| !kept.is_empty()) {
        out.push(format!("their home #{} at {} holds {}", b.id, world.place_name(pid), bag_text_coins(content, &kept)));
    }
    if out.is_empty() { "the glass finds none of it left with them: spent, sold or passed on".into() } else { format!("the glass traces the take: {}", out.join("; ")) }
}

pub(super) fn assays(c: &Character, content: &Content) -> bool {
    c.inventory.iter().any(|(i, n)| *n > 0 && content.items.get(i).is_some_and(|d| d.assays))
}

/// Carries a tracing glass: traces thefts from oneself or one's people from afar.
pub(super) fn audits(c: &Character, content: &Content) -> bool {
    c.inventory.iter().any(|(i, n)| *n > 0 && content.items.get(i).is_some_and(|d| d.audits))
}

/// The clue is of a theft from one's own pack or people's stockpile.
pub(super) fn robbed(world: &World, c: &Character, k: &Clue) -> bool {
    !k.poison && (k.victim == c.name || world.factions.get(&c.faction).is_some_and(|f| k.victim.ends_with(&format!("{} stockpile", f.name))))
}

/// Caught stealing this week, so known for a thief by all.
pub(super) fn known_thief(world: &World, o: &Character) -> bool {
    o.caught > 0 && world.tick < o.caught + THIEF_WEEK
}

/// An unseen theft from one's own pack or people's stockpile here is still to be traced.
pub(super) fn robbed_here(world: &World, c: &Character) -> bool {
    world.clues.iter().any(|k| traceable(world, false, false, c, k) && robbed(world, c, k))
}

/// The thefts `c` may investigate, in the order studied: the dearest their own people lost first,
/// then the newest. Taken newest-first, a fresh 8 wheat hid the Brotherhood's 2103-coin raid from
/// 13 studies in session 1814.
pub(super) fn cases(world: &World, content: &Content, c: &Character) -> Vec<usize> {
    let (case, far) = (assays(c, content), audits(c, content));
    let mut out: Vec<usize> = (0..world.clues.len()).filter(|i| traceable(world, case, far, c, &world.clues[*i])).collect();
    let ours = |k: &Clue| !k.poison && (!c.faction.is_empty() && k.people == c.faction || robbed(world, c, k));
    out.sort_by_key(|i| {
        let k = &world.clues[*i];
        (std::cmp::Reverse(if ours(k) { theft_worth(content, &k.items) + 1 } else { 0 }), std::cmp::Reverse(*i))
    });
    out
}

pub(super) fn traceable(world: &World, case: bool, far: bool, c: &Character, k: &Clue) -> bool {
    (case || !k.poison) && !k.items.is_empty() && (k.place == c.place || far && robbed(world, c, k)) && k.thief != c.id && world.characters.contains_key(&k.thief) && !k.solved_by.contains(&c.id) && world.tick < k.until()
}
