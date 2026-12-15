//! Why something cannot be built, crafted or found here, and finds.

use super::*;

/// What bounds a people's minions: the buildings that house them, those `c`'s kind and people can raise named.
pub fn why_no_room(world: &World, content: &Content, fid: &str, species: Option<&str>) -> String {
    let cap = world.minion_capacity(fid, content);
    let ours = |d: &crate::content::BuildingDef| species.is_none_or(|s| d.species.is_empty() || d.species.iter().any(|x| x == s)) && (d.factions.is_empty() || d.factions.iter().any(|x| x == fid));
    let houses: Vec<String> = content.buildings.values().filter(|d| d.minion_capacity > 0 && ours(d)).map(|d| format!("a {} houses {} a level", d.name, d.minion_capacity)).collect();
    format!("your people's buildings lodge {cap}, all taken; build or upgrade one for more: {}", houses.join(", "))
}

/// Why this character cannot lay the foundations of `bid` here, if anything
/// but the materials stops them. Shared by options, validation and goal hints.
pub fn build_blocker(world: &World, content: &Content, c: &Character, at: &str, bid: &str) -> Option<String> {
    build_blocker_for(world, content, c, at, bid, None)
}

/// A people's builders and what they could raise, as its voice's Buildings panel shows them (the
/// user, Nov 16 2026: builder skills, buildable buildings, sorted by a recommended value). Each kind
/// its folk may raise is tried by its best builder at home, or on its own land where the land
/// yields what the kind needs; it is told why not where it cannot. Recommended: what the voice
/// wishes, then what can go up now, with the store holding its cost, standing nowhere of theirs,
/// a station its folk's crafts need, defence at war, a work that yields.
pub fn build_view(world: &World, content: &Content, fid: &str) -> serde_json::Value {
    use serde_json::json;
    let Some(f) = world.factions.get(fid) else { return json!({}) };
    let folk: Vec<&Character> = world.characters.values().filter(|c| c.alive && c.faction == fid).collect();
    let mut builders: Vec<&Character> = folk.iter().copied().filter(|c| set_aside(content, c, "build").is_none()).collect();
    builders.sort_by_key(|c| std::cmp::Reverse(skill_level(c, "building")));
    let Some(best) = builders.first().copied().or(folk.first().copied()) else { return json!({}) };
    let lands: Vec<&String> = world.places.keys().filter(|pid| world.places[*pid].owner.as_deref() == Some(fid) || **pid == f.home).collect();
    let at_war = !f.hostile.is_empty();
    let top = world.top_paths(content, fid);
    let on = |c: &Character, path: &crate::content::PathDef| World::on_path(content, c, path);
    let fit = |path: &crate::content::PathDef| -> u32 { folk.iter().map(|c| on(c, path)).sum() };
    let mut paths: Vec<(u32, &String, &crate::content::PathDef)> = content.paths.iter().map(|(id, p)| (fit(p), id, p)).collect();
    paths.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
    let suited: Vec<&String> = paths.iter().take(2).map(|p| p.1).collect();
    let paths: Vec<serde_json::Value> = paths.iter().map(|(fit, id, p)| {
        let rank = world.path_rank(content, fid, id);
        let hall = &content.buildings[&p.hall];
        let level = world.places.values().flat_map(|x| &x.buildings).filter(|b| b.kind == p.hall && b.faction.as_deref() == Some(fid)).map(|b| b.level).max().unwrap_or(0);
        let next_cost = World::priced(content, hall, level, &top);
        // The cheapest rank when it is not the hall's: the Brotherhood stood at shadow 8-9 from
        // session 1900 on, its night naming only the guild's fifth level (240 plank, 160 stone) while a
        // nightshade bed (30 plank, 2 tools, both in its store) would have opened its every
        // shadow recipe, the master picks and ghost-silk gloves never made (uptake wake 1979).
        // Three, kinds never raised first, not the one cheapest: the Brotherhood's aim of shadow +5 (0/5) was told only the bed's
        // second level, while a forgers' loft and a smugglers' cache, kinds it never raised, each added a
        // rank; the cache stood raised nowhere 69 sessions (uptake wake 1991).
        let units = |b: &crate::content::Bag| -> u32 { b.values().sum() };
        let mut cheap: Vec<_> = content.buildings.iter().filter(|(k, d)| **k != p.hall && d.ranks == 0 && d.path.as_deref() == Some(id.as_str()) && d.path_rank <= rank && d.requires.is_empty() && d.needs_land.is_none()
            && (d.factions.is_empty() || d.factions.iter().any(|x| x == fid)) && (d.species.is_empty() || folk.iter().any(|c| d.species.contains(&c.species))))
            .filter_map(|(k, d)| {
                let l = world.places.values().flat_map(|x| &x.buildings).filter(|b| &b.kind == k && b.faction.as_deref() == Some(fid)).map(|b| b.level).max().unwrap_or(0);
                (l < if d.max_level > 0 { d.max_level } else { crate::state::MAX_LEVEL }).then(|| (World::priced(content, d, l, &top), l, d))
            })
            .filter(|(c, _, _)| units(c) < units(&next_cost)).collect();
        cheap.sort_by_key(|(c, l, d)| (*l > 0, units(c), d.name.clone()));
        let cheap: Vec<String> = cheap.into_iter().take(3)
            .map(|(c, l, d)| if l == 0 { format!("a {} for {}{}", d.name, content.bag_text(&c), kind_layers(world, d, fid)) } else { format!("the {} to level {} for {}", d.name, l + 1, content.bag_text(&c)) }).collect();
        let cheap = (!cheap.is_empty()).then(|| cheap.join("; or "));
        let mut opens: Vec<(u32, String)> = content.recipes.iter().filter(|(_, r)| r.path_rank > 0 && content.path_of(&r.skill) == Some(id.as_str()))
            .map(|(rid, r)| (r.path_rank, r.outputs.keys().next().filter(|k| !content.recipes.values().any(|o| o.path_rank == 0 && o.outputs.contains_key(*k))).map_or(rid.replace('_', " "), |k| content.item_name(k))))
            .chain(content.buildings.values().filter(|d| d.path_rank > 0 && d.path.as_deref() == Some(id.as_str())).map(|d| (d.path_rank, d.name.clone()))).collect();
        opens.sort();
        let open: Vec<String> = opens.iter().filter(|(r, _)| *r <= rank).map(|(r, n)| format!("{n} ({r})")).collect();
        let next: Vec<String> = opens.iter().filter(|(r, _)| *r > rank).take(3).map(|(r, n)| format!("{n} ({r})")).collect();
        let mut best: Vec<(u32, &str)> = folk.iter().map(|c| (on(c, p), c.name.as_str())).filter(|(l, _)| *l >= 10).collect();
        best.sort_by(|a, b| b.0.cmp(&a.0));
        // A great work open to them and laid nowhere of theirs: in 60 sessions none was ever laid, the
        // night naming only the hall while the Library stood at faith 25 and land 11 (uptake wake 1719).
        // Only the great works that rise without end: a synod, war council or drove road (ranks, with a
        // top level) was hidden from both this and the unlaid list below (uptake wake 2207).
        let great = content.buildings.iter().filter(|(_, d)| d.ranks > 0 && d.max_level >= 999 && d.path.as_deref() == Some(id.as_str()) && d.path_rank <= rank)
            .find(|(k, _)| !world.places.values().flat_map(|x| &x.buildings).any(|b| &b.kind == *k && b.faction.as_deref() == Some(fid)));
        // Its whole cost in the store, so the night names it on any path: the Pact stood at faith 26
        // holding all its High Basilica asks (doubled), never told, as faith was neither its folk's
        // path, its deepest nor its highest hall (craft wake 2145).
        let ready = great.is_some_and(|(_, d)| World::priced(content, d, 0, &top).iter().all(|(k, n)| f.stockpile.get(k).copied().unwrap_or(0) >= *n));
        let great = great.map(|(_, d)| {
                let what = d.note.split_once(": ").map_or("", |(_, w)| w).split("; it rises without end").next().unwrap_or("");
                let opens = opens.iter().find(|(r, _)| *r > rank && *r <= rank + d.ranks).map_or(String::new(), |(r, n)| format!(", opening {n} ({r})"));
                // Its rare goods were never said to come from anywhere: the League's lighthouse wanted 4
                // sturgeon isinglass, turned up only by fishers at 50 (theirs stood at 30-41), while the
                // Brotherhood's sold each one to the Spice Isle market, 3 lying there (uptake wake 1723).
                let rare: Vec<String> = d.cost.iter().filter(|(k, n)| f.stockpile.get(*k).copied().unwrap_or(0) < **n).filter_map(|(k, _)| {
                    let fd = content.items.get(k)?.found.as_ref()?;
                    let sk = if fd.skill.is_empty() { world.places.values().flat_map(|p| &p.resources).find(|r| fd.with.contains(&r.def.item)).map_or("skill", |r| r.def.skill.as_str()) } else { fd.skill.as_str() };
                    let sold: Vec<String> = world.markets.iter().filter(|(_, m)| m.stock.get(k).copied().unwrap_or(0) > 0).map(|(pid, m)| format!("{} at {}", m.stock[k], world.places.get(pid).map_or(pid.as_str(), |x| x.name.as_str()))).collect();
                    let sold = if sold.is_empty() { String::new() } else { format!(", markets sell {}", sold.join(", ")) };
                    Some(format!("{} turns up gathering {} at {sk} {}{sold}", content.item_name(k), fd.with.iter().map(|w| content.item_name(w)).collect::<Vec<_>>().join(" or "), fd.min_skill))
                }).collect();
                let rare = if rare.is_empty() { String::new() } else { format!("; {}", rare.join("; ")) };
                let short = builders.first().filter(|b| skill_level(b, "building") < d.min_skill).map_or(String::new(), |b| format!(" (none of yours yet: best {} {})", b.name, skill_level(b, "building")));
                format!("{} is open to your people and laid nowhere ({}; {}h, laid by a builder of {}{short}, then all may help; laid free, its goods go in as they come{rare}): {what}; its first level counts {} ranks ({} {}{opens}) and {} renown", d.name, World::price_text(content, d, &top), d.work, d.min_skill, d.ranks, p.name, rank + d.ranks, d.renown)
            });
        // Openings already passed and raised nowhere of theirs: the Library stood at faith 30 for
        // sessions and never raised the stillroom opened at 20 (all it asks in its store or a smith's
        // hour away), its night naming only the next opening and a 40-row list cut before what it does
        // (uptake wake 1927).
        let unlaid: Vec<(String, bool, Option<(u32, String)>)> = content.buildings.iter().filter(|(k, d)| (d.ranks == 0 || d.max_level < 999) && d.path_rank > 0 && d.path_rank <= rank && d.path.as_deref() == Some(id.as_str()) && **k != p.hall)
            .filter(|(k, _)| !world.places.values().flat_map(|x| &x.buildings).any(|b| &b.kind == *k && b.faction.as_deref() == Some(fid)))
            .map(|(_, d)| {
                let what = d.note.split_once("): ").map_or(d.note.as_str(), |(_, w)| w).split("; ").next().unwrap_or("");
                // A note opening "a land people's wax-house, opened at land rank 30, ...: <what it does>" was cut
                // at 220 to its preamble, and the Library at land 33 never laid it in 20 sessions (craft wake 2029).
                let what = what.split_once(": ").filter(|(pre, _)| pre.contains(" rank ")).map_or(what, |(_, w)| w);
                let mut what = if what.len() <= 220 { what.to_string() } else { what[..what.floor_char_boundary(220)].rsplit_once(", ").map_or(what, |(a, _)| a).to_string() };
                // A cut inside "(the sea's quays, fleets and lofts, ...)" ran the flax garths' line into the
                // next building's, unclosed (uptake wake 2311): cut before the open parenthesis instead.
                if what.matches('(').count() > what.matches(')').count() { if let Some((a, _)) = what.rsplit_once(" (") { what = a.to_string(); } }
                let needs = if d.requires.is_empty() { String::new() } else { format!(", needs {}", d.requires.iter().map(|k| content.buildings.get(k).map_or(k.as_str(), |b| b.name.as_str())).collect::<Vec<_>>().join(", ")) };
                // What the store lacks of it, and that it may be laid now: the Pact stood at court 20 for
                // 8 sessions past its embassy, short only 31 candles and 92 plank the League's market
                // held, and its night named the cost alone (uptake wake 2155).
                let lack: Bag = World::priced(content, d, 0, &top).into_iter().filter_map(|(k, n)| { let h = f.stockpile.get(&k).copied().unwrap_or(0); (h < n).then(|| (k, n - h)) }).collect();
                let ready = lack.is_empty();
                let lack = if ready { "; all of it in your store".to_string() } else {
                    let sold: Vec<String> = lack.keys().filter_map(|k| world.markets.iter().filter(|(_, m)| m.stock.get(k).copied().unwrap_or(0) > 0).max_by_key(|(_, m)| m.stock[k]).map(|(pid, m)| format!("{} {} at {}", m.stock[k], content.item_name(k), world.places.get(pid).map_or(pid.as_str(), |x| x.name.as_str())))).collect();
                    let sold = if sold.is_empty() { String::new() } else { format!(" (markets sell {})", sold.join(", ")) };
                    format!("; your store lacks {}{sold}; laid free, its goods go in as they come", content.bag_text(&lack))
                };
                // What its ranks would open: the League stood at land 74 and its drove road's 3 ranks a level
                // would have opened the provender barns (75), unsaid, raised nowhere 60 sessions (uptake wake 2215).
                let ranks = if d.ranks > 1 { format!("{} ranks", d.ranks) } else { "one".into() };
                // Over all its levels, not the first alone: the League stood at land 123 with the flax garths'
                // whole cost in store (3 ranks a level, up to 3), whose levels would open the yeomen's stud
                // (130), while its night named only the harvest hall's 7 levels; laid nowhere 13 sessions (uptake wake 2311).
                let per = d.ranks.max(1);
                let tops = if d.max_level > 0 && d.max_level < 999 { d.max_level } else { 1 };
                let reach = opens.iter().find(|(r, _)| *r > rank && *r <= rank + per * tops).map(|(r, n)| ((r - rank).div_ceil(per), n, r));
                let opening = reach.map_or(String::new(), |(k, n, r)| if k == 1 { format!(", so its first opens {n} ({r})") } else { format!(", so {k} of its levels open {n} ({r})") });
                let sooner = reach.filter(|_| ready && d.ranks > 1).map(|(k, _, _)| (k, d.name.clone()));
                (format!("{} ({}; a builder of {}{needs}{lack}; each level adds {ranks} to the rank{opening}): {what}", d.name, World::price_text(content, d, &top), d.min_skill), ready, sooner)
            }).collect();
        let sooner = unlaid.iter().filter_map(|(_, _, s)| s.clone()).min().map(|(k, n)| if k == 1 { format!("a {n}, all in your store") } else { format!("{k} levels of a {n}, the first all in your store") });
        // Off its own paths too, once the store holds the whole (doubled) cost, as a great work is: the Pact
        // stood at faith 26 with an infirmary, a still and all but one pot still of the stillroom in store,
        // never told, raised nowhere in 150+ sessions (uptake wake 2171).
        let unlaid_ready: Vec<&String> = unlaid.iter().filter(|(_, r, _)| *r).map(|(s, _, _)| s).collect();
        let unlaid: Vec<&String> = unlaid.iter().map(|(s, _, _)| s).collect();
        let r = rank as f32;
        json!({"path": id, "name": p.name, "icon": p.icon, "fit": fit, "rank": rank, "pace": ((r / (r + 20.0)) * 100.0).round() as u32, "hall": p.hall, "hall_name": hall.name, "hall_level": level, "next_cost": content.bag_text(&next_cost), "cheap": cheap, "sooner": sooner,
            "next_rank": opens.iter().find(|(r, _)| *r > rank).map(|(r, _)| *r), "open": open, "next": next, "great": great, "great_ready": ready, "unlaid": unlaid, "unlaid_ready": unlaid_ready, "folk": best.iter().take(4).map(|(l, n)| format!("{n} {l}")).collect::<Vec<_>>(), "suited": suited.contains(id), "wish": f.build.iter().any(|w| wish_parts(w).0 == p.hall)})
    }).collect();
    let mut rows: Vec<(i32, serde_json::Value)> = vec![];
    for (bid, d) in &content.buildings {
        if (!d.factions.is_empty() && !d.factions.iter().any(|x| x == fid)) || (!d.species.is_empty() && !folk.iter().any(|c| d.species.contains(&c.species))) || d.cost.is_empty() {
            continue;
        }
        let tries: Vec<&String> = match &d.needs_land {
            Some(item) => lands.iter().copied().filter(|pid| world.places[*pid].resources.iter().any(|r| r.building.is_none() && &r.def.item == item)).collect(),
            None => vec![&f.home],
        };
        // A path's hall stands and rises on: its next level is what there is to raise.
        let hall = (d.max_level > 0).then(|| world.places[&f.home].buildings.iter().find(|b| b.kind == *bid && b.faction.as_deref() == Some(fid) && b.level < d.top_level())).flatten();
        let cost = World::priced(content, d, hall.map_or(0, |b| b.level), &top);
        let found = match hall {
            Some(_) => Some((&f.home, set_aside(content, best, "upgrade"))),
            None => tries.iter().map(|pid| (*pid, build_blocker(world, content, best, pid, bid))).min_by_key(|(_, why)| why.is_some()),
        };
        let (at, why) = match found {
            Some((pid, why)) => (world.place_name(pid), why),
            None => (String::new(), Some(format!("it goes only where the land yields {}, and none of your land does", content.item_name(d.needs_land.as_deref().unwrap_or_default())))),
        };
        let need: u32 = cost.values().sum();
        let have: u32 = cost.iter().map(|(k, n)| if k == COINS { f.treasury.min(*n) } else { f.stockpile.get(k).copied().unwrap_or(0).min(*n) }).sum();
        let cover = (100 * have / need.max(1)) as i32;
        let standing = world.places.values().flat_map(|p| &p.buildings).filter(|b| b.kind == *bid && b.faction.as_deref() == Some(fid)).count();
        let crafts = d.station.as_ref().map_or(0, |st| content.recipes.values().filter(|r| r.station.as_deref() == Some(st.as_str()) && folk.iter().any(|c| c.professions.iter().any(|p| content.professions.get(p).is_some_and(|t| t.skills.contains(&r.skill))) && skill_level(c, &r.skill) >= r.min_skill)).count());
        let wish = f.build.iter().position(|k| wish_parts(k).0 == bid);
        let mut score = if why.is_none() { 40 + cover * 3 / 10 } else { cover / 10 };
        if why.is_none() {
            score += if standing == 0 { 10 } else { 0 } + (crafts.min(5) as i32) * 3 + if at_war && d.defense > 0 { 15 } else { 0 } + if d.resource.is_some() { 5 } else { 0 };
            // A building on a path the folk are made for deepens what they do best.
            if d.path.as_ref().is_some_and(|p| suited.contains(&p)) {
                score += 8;
            }
        }
        if let Some(i) = wish {
            score += 200 - i as i32;
        }
        let able = builders.iter().filter(|c| skill_level(c, "building") >= d.min_skill).count();
        rows.push((score, json!({"kind": bid, "name": d.name, "up": hall.map(|b| b.level + 1), "cost": format!("{}{}", content.bag_text(&cost), World::off_note(d, &top)), "cover": cover, "at": at, "why": why, "score": score, "wish": wish.is_some(), "standing": standing, "min_skill": d.min_skill, "able": able, "crafts": crafts, "path": d.path, "note": format!("{}{}", d.note.chars().take(220).collect::<String>(), kind_layers(world, d, fid))})));
    }
    rows.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1["name"].as_str().cmp(&b.1["name"].as_str())));
    // Each wish as it stands: where, why not yet, or the foundation rising there and what it still wants.
    let wished: Vec<serde_json::Value> = f.build.iter().filter_map(|w| {
        let (kind, place) = wish_parts(w);
        let d = content.buildings.get(kind)?;
        let row = rows.iter().map(|r| &r.1).find(|r| r["kind"] == kind);
        let site = place.and_then(|p| world.places.get(p)).and_then(|x| x.sites.iter().find(|s| s.kind == kind && s.upgrade.is_none() && s.faction.as_deref() == Some(fid)));
        let (at, why) = match place {
            Some(p) => (world.place_name(p), if site.is_some() { None } else { build_blocker(world, content, best, p, kind) }),
            None => (row.and_then(|r| r["at"].as_str()).unwrap_or("").to_string(), row.and_then(|r| r["why"].as_str()).map(String::from)),
        };
        let rising = site.map(|s| format!("its foundation #{} rises, {:.0}/{:.0} work{}", s.id, s.work_done, s.work_needed, if s.needed.is_empty() { String::new() } else { format!(", still wanting {}", content.bag_text(&s.needed)) }));
        Some(json!({"wish": w, "kind": kind, "name": d.name, "place": place, "at": at, "why": why, "rising": rising}))
    }).collect();
    let builders: Vec<serde_json::Value> = builders.iter().map(|c| json!({"id": c.id, "name": c.name, "level": skill_level(c, "building"), "at": world.place_name(&c.place)})).collect();
    json!({"builders": builders, "paths": paths, "kinds": rows.into_iter().map(|r| r.1).collect::<Vec<_>>(), "wishes": f.build, "wished": wished})
}

/// A 🏗 wish's building kind, and the place it is wanted at when one was named ("watch_post@colliers_burn").
pub fn wish_parts(w: &str) -> (&str, Option<&str>) {
    w.split_once('@').map_or((w, None), |(k, p)| (k, Some(p)))
}

/// What a people's best builder could lay at each place of its land, for the map's 🏗 here (the user,
/// Dec 2 2026: the player picks what is built and where, so not everything rises at the capital).
pub fn build_here(world: &World, content: &Content, fid: &str) -> serde_json::Value {
    let Some(f) = world.factions.get(fid) else { return serde_json::json!({}) };
    let mut builders: Vec<&Character> = world.characters.values().filter(|c| c.alive && c.faction == fid && set_aside(content, c, "build").is_none()).collect();
    builders.sort_by_key(|c| std::cmp::Reverse(skill_level(c, "building")));
    let Some(best) = builders.first() else { return serde_json::json!({}) };
    let lands = world.places.keys().filter(|pid| land_of(world, pid, fid));
    lands.map(|pid| {
        let kinds: Vec<&String> = content.buildings.iter().filter(|(bid, d)| !d.cost.is_empty() && !f.build.contains(&format!("{bid}@{pid}")) && build_blocker(world, content, best, pid, bid).is_none()).map(|(bid, _)| bid).collect();
        (pid.clone(), serde_json::json!(kinds))
    }).collect::<serde_json::Map<_, _>>().into()
}

/// The foundation this character laid at `at` that still waits on materials: one each at a time.
/// Jaquki's keep, wanting 842 stone, kept the rest of the Pact from laying any at Bloodbriar,
/// while Beard was told to lay his forge's for free five nights running (session 621).
/// An upgrade takes no plot and does not count: Alban's watchtower upgrade, wanting 448 plank and
/// stone, hid the bathhouse foundation from him three nights while Velora beside him was offered it (session 918).
pub fn own_waiting_site<'a>(world: &'a World, c: &Character, at: &str) -> Option<&'a crate::state::Site> {
    world.places[at].sites.iter().find(|s| !s.needed.is_empty() && s.upgrade.is_none() && s.faction.as_deref() == Some(&c.faction) && s.started_by == c.id)
}

/// The Necropolis is the dead's own ground: none of the living's buildings rise or grow there (the
/// user's wish), and a house the living share with the dead is the living's too. Nagash raised a
/// storehouse there and went on to upgrade it.
pub fn foreign_ground(world: &World, content: &Content, at: &str, bid: &str) -> Option<String> {
    let b = &content.buildings[bid];
    let (s, _) = world.species_grounds.iter().find(|(s, g)| g.contains(&world.places[at].kind) && b.species != [s.to_string()])?;
    let theirs: Vec<&str> = content.buildings.values().filter(|d| d.species == [s.to_string()]).map(|d| d.name.as_str()).collect();
    Some(format!("{} is the {s}'s own ground: only their buildings rise and grow there ({})", world.place_name(at), theirs.join(", ")))
}

/// How a full place grows: the walls that could go up there next, or one's own raised a level.
pub fn enlarge(world: &World, content: &Content, c: &Character, at: &str) -> String {
    let fid = c.faction.as_str();
    // Name the walls that could go up here next: nobody guessed them.
    let walls: Vec<String> = content.buildings.iter()
        // Hester at full Ashford was told to raise the Brotherhood's thieves' den (session 243).
        .filter(|(id, d)| d.plots > 0 && (d.factions.is_empty() || d.factions.iter().any(|f| f == fid)) && (d.species.is_empty() || d.species.contains(&c.species)) && !world.has_building(at, id, content) && d.requires.iter().all(|r| world.has_required(at, r, content)) && foreign_ground(world, content, at, id).is_none()
            && path_short(world, content, fid, d.path.as_deref(), d.path_rank).is_none())
        .map(|(_, d)| format!("build a {} (+{} plots; {})", d.name, d.plots, content.bag_text(&d.cost)))
        // Session 75: Ashford and the Fields sat full while their own
        // palisades could be raised a level for more room.
        .chain(world.places[at].buildings.iter()
            .filter(|x| x.faction.as_deref() == Some(fid) && x.level < MAX_LEVEL && foreign_ground(world, content, at, &x.kind).is_none())
            .filter_map(|x| content.buildings.get(&x.kind).filter(|d| d.plots > 0).map(|d| (x, d)))
            .map(|(x, d)| format!("upgrade the {} #{} (+{} plots; {})", d.name, x.id, d.plots, content.bag_text(&World::upgrade_cost(content, d, x.level)))))
        .collect();
    if walls.is_empty() { "a wall would enlarge it".to_string() } else { format!("{} to enlarge it", walls.join(" or ")) }
}

/// Storage and housing count only at home: Vel raised 14 storehouses and 8 crypts across the valley for nothing (w1).
pub(super) fn home_only(b: &crate::content::BuildingDef) -> bool {
    (b.storage > 0 || b.housing > 0) && b.defense == 0 && b.station.is_none() && b.resource.is_none() && b.minion_capacity == 0 && b.plots == 0 || b.pens > 0
}

/// As `build_blocker`, for a building to be owned by `owner` (a character id), if any.
/// "needs your people's forge path at rank 5 (now 3: ...)": a path opens its best work as it deepens.
pub fn path_short(world: &World, content: &Content, fid: &str, path: Option<&str>, need: u32) -> Option<String> {
    let path = path.filter(|_| need > 0)?;
    let has = world.path_rank(content, fid, path);
    let p = &content.paths[path];
    (has < need).then(|| format!("needs your people's {} path at rank {need} (now {has}; each level of its buildings adds one, and its {} rises without end)", p.name, content.building_name(&p.hall)))
}

pub fn build_blocker_for(world: &World, content: &Content, c: &Character, at: &str, bid: &str, owner: Option<&str>) -> Option<String> {
    let b = &content.buildings[bid];
    // Adanneon carried all a cliff hideout costs to Smugglers' Stair four nights,
    // told "BUILD IT NOW" with no build choice: he was no builder (session 278).
    if let Some(why) = set_aside(content, c, "build").filter(|_| owner != Some(c.id.as_str()) || b.common()) {
        let own = if b.common() { String::new() } else { " in common; lay it as your own (owner: you)".to_string() };
        // Tobias, Petra, Mara and Ysolde planned houses, an inn, ovens and hearths four nights
        // running while Corvin, a builder of Tobias's people, stood beside him wanting work (session 312).
        let builders = || world.characters.values().filter(|o| o.alive && o.id != c.id && o.faction == c.faction && !o.professions.is_empty() && set_aside(content, o, "build").is_none());
        // Alban was sent to Adanneon, Bob and Corvin for a great hall (building 35) none of them could lay (session 786).
        let mut by: Vec<_> = builders().filter(|o| skill_level(o, "building") >= b.min_skill).collect();
        by.sort_by_key(|o| o.place != c.place);
        let by: Vec<_> = by.iter().take(3).map(|o| format!("{} [{}] at {}", o.name, o.id, world.place_name(&o.place))).collect();
        // Father Cain, no builder, was told 14 times in session 2384 to "lay it as your own, or pay a builder
        // to raise it" of the Pact's harvest hall, its aim a level on the one at The Eel-Garth.
        if let Some(hall) = raise_hall(world, content, c, bid, &format!("a builder's work: ask, hire or order one of your people{}, and bring what it costs", if by.is_empty() { String::new() } else { format!(" ({})", by.join(", ")) })) {
            return Some(hall);
        }
        if by.is_empty() {
            return Some(match builders().max_by_key(|o| skill_level(o, "building")) {
                Some(o) => format!("{why}{own}; no builder among your people has the building level {} a {} needs (best: {} at {})", b.min_skill, b.name, o.name, skill_level(o, "building")),
                None => format!("{why}{own}; no builder is among your people"),
            });
        }
        return Some(format!("{why}{own}, or pay a builder of your people ({}) to raise it", by.join(", ")));
    }
    if !b.species.is_empty() && !b.species.contains(&c.species) {
        // Severine and Grist, both undead, traded planks for a human house four nights running (s131).
        let instead = own_kind(content, &c.species, bid).map(|o| format!("; your kind raises a {} instead", content.buildings[o].name)).unwrap_or_default();
        return Some(format!("only the {} raise a {}{instead}{}", b.species.join(", "), b.name, kind_layers(world, b, &c.faction)));
    }
    if !b.factions.is_empty() && !b.factions.contains(&c.faction) {
        return Some(format!("only the {} raise a {}", peoples(world, &b.factions), b.name));
    }
    if let Some(why) = path_short(world, content, &c.faction, b.path.as_deref(), b.path_rank) {
        return Some(format!("a {} {why}", b.name));
    }
    if let Some(why) = foreign_ground(world, content, at, bid) {
        return Some(why);
    }
    // Storage counts wherever it stands (stock_capacity), so a storehouse may rise on one's own land:
    // the League's store at full Isola Ardente read 78 of 60 and 10 deposits of cooked fish failed,
    // told to lay a storehouse "here" where no plot was free (session 1551).
    let stores_on_land = b.housing == 0 && b.pens == 0 && world.places[at].owner.as_deref() == Some(c.faction.as_str());
    if let Some(f) = world.factions.get(&c.faction).filter(|f| home_only(b) && f.home != at && !stores_on_land) {
        return Some(format!("a {} away from home stores and houses nothing; raise it at {}", b.name, world.place_name(&f.home)));
    }
    let lvl = skill_level(c, "building");
    if lvl < b.min_skill {
        return Some(format!("laying the foundations of a {} needs building level {} (yours {lvl}); a skilled builder must start it, then anyone can help", b.name, b.min_skill));
    }
    site_blocker(world, content, at, bid, c, owner)
}

/// A foundation of `bid` one's people began at `at` and have not finished: one of a kind at a time,
/// whoever's it is, but for homes, each their own.
pub(super) fn begun_site<'a>(world: &'a World, at: &str, bid: &str, fid: &str, b: &crate::content::BuildingDef) -> Option<&'a crate::state::Site> {
    (b.stash == 0).then(|| world.places[at].sites.iter().find(|s| s.kind == bid && s.upgrade.is_none() && s.faction.as_deref() == Some(fid))).flatten()
}

/// A path's hall that rises without end, of which one's people already stand one: that one is raised, not
/// another laid, and its raising named if begun.
pub(super) fn raise_hall(world: &World, content: &Content, c: &Character, bid: &str, who: &str) -> Option<String> {
    let b = &content.buildings[bid];
    let fid = c.faction.as_str();
    if b.path.is_none() || b.max_level < 999 { return None; }
    let (pid, x) = world.places.iter()
        .flat_map(|(pid, p)| p.buildings.iter().map(move |x| (pid, x))).filter(|(_, x)| x.kind == bid && x.faction.as_deref() == Some(fid)).max_by_key(|(_, x)| x.level)?;
    // Adanneon, Alban and Seraphine Vex planned the Brotherhood's thieves' guild 2-3 nights each,
    // told "upgrade #144848" while its raising stood begun as #149304 wanting dripping and padlocks
    // (session 2268): a raising under way is named with what it wants.
    if let Some(s) = world.places[pid].sites.iter().find(|s| s.upgrade == Some(x.id)) {
        return Some(format!("your people's {} #{} at {} is being raised to level {} as #{} ({}/{} work; wants {}): work on #{} or bring its goods, anyone of your people may", b.name, x.id, world.place_name(pid), x.level + 1, s.id, s.work_done as u32, s.work_needed as u32, content.bag_text(&s.needed), s.id));
    }
    let cost = World::priced(content, b, x.level, &world.top_paths(content, fid));
    // The Pact's aim was its harvest hall at the Eel-Garth, 2h from Bloodbriar: some 55 day choices of
    // session 2616 heaped stone, bread and ale in chests "for my contribution", each waiting on another
    // to begin it, while its store held the plank and its wagons haul a far site's wants once begun.
    let far = if *pid == c.place { String::new() } else {
        let h = world.distances(&c.place, &c.id).get(pid.as_str()).map_or(String::new(), |h| format!(", {h}h away"));
        let haul = world.factions.get(fid).filter(|f| !f.wagons.is_empty() && f.home != *pid).map_or("", |_| ", and your wagons haul what it wants from the store at home");
        format!("; it is begun only there{h}, free{haul}")
    };
    Some(format!("your people's {} #{} at {} (level {}) is the one your {} rank counts, the highest of its kind; a second adds nothing: raise that one to level {} (upgrade #{}, costs {}), {who}{far}", b.name, x.id, world.place_name(pid), x.level, b.path.as_deref().unwrap_or_default(), x.level + 1, x.id, content.bag_text(&cost)))
}

/// What about the place itself stops faction `fid` putting a `bid` up there (one `owner`'s own, if named).
pub(super) fn site_blocker(world: &World, content: &Content, at: &str, bid: &str, c: &Character, own: Option<&str>) -> Option<String> {
    let fid = c.faction.as_str();
    let b = &content.buildings[bid];
    let place = &world.places[at];
    // Severine raised her first bone shrine at the Necropolis, where home already anchors (lab).
    if b.anchor && world.factions.get(fid).is_some_and(|f| f.home == at) {
        return Some(format!("home already anchors your minions; a {} counts out in the valley", b.name));
    }
    // The Pact laid three cathedrals at Bloodbriar, each some 118 of 120 work and waiting on 2-8 vault
    // arches, and the Brotherhood two harbours at the Pearl Shoals, neither finished (session 1434).
    if let Some(s) = begun_site(world, at, bid, fid, b) {
        let whose = s.owner.as_deref().map_or("your people's".to_string(), |o| format!("{}'s", world.char_name(o)));
        return Some(format!("{whose} {} #{} here is still unfinished (wants {}): work on it or bring its goods before laying another", b.name, s.id, content.bag_text(&s.needed)));
    }
    // A path counts only the highest hall of a kind (path_rank): the Pact stood three crafts guildhalls
    // at level 1 and laid a second smiths' guildhall, told "yours can go up at another place", while
    // its craft rank sat at 12 short of the wrights' lodge (session 1863). One hall a people; raise it.
    // So a great work: a fresh one at level 1 cost a third of raising the Pact's foundry to 4 and added
    // its renown, so it stood 16 Great Foundries and the Library 12 Great Granaries, and the Pact's folk
    // chased blue clay for the 17th (fix wake 2184).
    let who = if set_aside(content, c, "upgrade").is_none() { "anyone of your people may" } else { "a builder's work: ask, hire or order one of your people, and bring what it costs" };
    if let Some(why) = raise_hall(world, content, c, bid, who) {
        return Some(why);
    }
    // Ashford stood at Grey Quarry three days unable to start its own pit beside
    // the Wardens' (wild session 42): another people's workings block only walls and halls.
    let mine = |x: &Building| b.resource.is_none() || x.faction.as_deref() == Some(fid);
    // Mara, Oswin and Liora planned a second ditch at Ashford Fields, Corvin a
    // second tower, four sessions running beside ones at level 3 (session 93):
    // once every one here is at the highest level, another may go up.
    // One wall of each kind a place: Ashford dug 37 drainage ditches, 111 plots at 30 stone each (session 146).
    // Grist tried 10 times in session 150 to raise or tear down the Wardens' watchtower
    // and the Folk's saw pit at Greenwood, told to "raise its level": say whose it is.
    let owner = |x: &Building| match x.faction.as_deref() {
        Some(f) if f == fid => None,
        f => Some(f.and_then(|f| world.factions.get(f)).map_or("nobody's".to_string(), |f| format!("{}'{}", f.name, if f.name.ends_with('s') { "" } else { "s" }))),
    };
    if b.plots > 0 && world.has_building(at, bid, content) {
        let found = place.buildings.iter().find(|x| x.kind == bid);
        return Some(match found.and_then(owner) {
            Some(o) => format!("{} already has its {}, and it is {o}: only they raise it; yours can go up elsewhere", place.name, b.name),
            // Garrick laid a drainage ditch at the Athenaeum 3 times and crafted "raise_drainage_ditch"
            // twice (session 1038), told to raise one already at level 3: name what still adds room.
            None if found.is_some_and(|x| x.level >= MAX_LEVEL) => {
                let ups: Vec<String> = place.buildings.iter().filter(|x| x.faction.as_deref() == Some(fid) && x.level < MAX_LEVEL && content.buildings.get(&x.kind).is_some_and(|d| d.plots > 0)).map(|x| content.building_name(&x.kind)).collect();
                let new: Vec<&str> = content.buildings.iter().filter(|(id, d)| d.plots > 0 && d.species.is_empty() && !world.has_building(at, id, content)).map(|(_, d)| d.name.as_str()).collect();
                let ups = if ups.is_empty() { String::new() } else { format!("; upgrade (a builder's work) {}", ups.join(", ")) };
                let new = if new.is_empty() { String::new() } else { format!("; or build {}", new.join(", ")) };
                format!("{}'s {} is at its highest level ({MAX_LEVEL}) and can give no more room{ups}{new}", place.name, b.name)
            }
            None => format!("{} already has its {}; raise its level for more room", place.name, b.name),
        });
    }
    // Petra walked to the East Road Verge four times to lay her own oven beside the Wardens'
    // common one, told to use it or upgrade it (session 486): one's own goes up beside others'.
    // But not beside a fellow's own: Fuocanti laid a saw pit and Stellari a hearth at Cinder Wood beside
    // Vittoria's and Artefici's, open to all the League, and planned them 4 nights wanting 6 iron tools
    // and 23 stone none of them could get (session 1452, chat note 245.2).
    let theirs = |x: &Building| own.is_none_or(|o| x.owner.is_some() && x.faction.as_deref() == Some(fid) || x.owner.as_deref() == Some(o));
    // Stellari laid a second harbour for herself beside Artefici's finished one at Isola Ardente, and
    // Rufus one beside Alban's at the Pearl Shoals (chat notes 245.1-2): a quay serves its whole people.
    if b.harbour && let Some(x) = place.buildings.iter().find(|x| x.kind == bid && mine(x)) {
        let whose = x.owner.as_deref().map_or("your people's".to_string(), |o| format!("{}'s", world.char_name(o)));
        return Some(format!("{} already has {whose} {} #{}, and its quay serves all your people: fish its deep water from a ship, or lay a shipyard beside it", place.name, b.name, x.id));
    }
    if !b.stacks() && world.has_building(at, bid, content) && let Some(x) = place.buildings.iter().find(|x| x.kind == bid && mine(x) && theirs(x) && x.level < b.top_level()) {
        // Mordekai gathered stone for "the shrine's next elevation" all session 192, told to
        // upgrade a bone shrine, which has no levels: say so, and where another may go.
        return Some(match owner(x) {
            Some(o) => format!("{} already has a {}, {o}: anyone may use it, only they upgrade it", place.name, b.name),
            None if x.owner.as_deref().is_some_and(|o| Some(o) != own) => format!("{} already has {}'s {} #{}, open to all your people: use it; yours can go up at another place", place.name, world.char_name(x.owner.as_deref().unwrap_or_default()), b.name, x.id),
            None if !b.levels() => format!("{} already has a {}, and it has no levels to raise: one is all a place needs, so lay another at a different place", place.name, b.name),
            None if own.is_none() && !b.common() => format!("{} already has a {}; use it, upgrade it for more, or lay one of your own (owner \"you\")", place.name, b.name),
            None => format!("{} already has a {}; use it, or upgrade it for more", place.name, b.name),
        });
    }
    if let Some(why) = no_need(world, content, c, at, bid, own, None) {
        return Some(why);
    }
    // Thirty wells stood in w1, six at the Athenaeum, most full to the brim (Nov 2 2026): another
    // goes up only beside ones drawn low.
    if let Some((x, r)) = b.resource.as_ref().and_then(|_| place.buildings.iter().filter(|x| x.kind == bid && mine(x) && theirs(x)).find_map(|x| Some((x, place.resources.iter().find(|r| r.building == Some(x.id) && r.def.stock * 4.0 >= r.def.max)?)))) {
        return Some(format!("{}'s {} #{} still holds {} of {} {}: draw from it; another goes up only when those here run low", place.name, b.name, x.id, r.def.stock as u32, r.def.max as u32, content.item_name(&r.def.item)));
    }
    if let Some(item) = b.needs_land.as_ref().filter(|i| !place.resources.iter().any(|r| r.building.is_none() && &r.def.item == *i)) {
        return Some(format!("a {} goes only where the land itself yields {item}, not at {}", b.name, place.name));
    }
    // A work on a deposit goes only on one's people's own land (regions, Nov 8 2026): a watch post
    // claims free land a road from theirs.
    if b.needs_land.is_some() && b.resource.is_some() && place.owner.as_deref() != Some(fid) {
        return Some(match &place.owner {
            Some(o) => format!("a {} goes only on your people's land, and {} is {}'s", b.name, place.name, world.factions.get(o).map_or(o.as_str(), |f| f.name.as_str())),
            None => format!("a {} goes only on your people's land: lay a watch post at {} first; it claims free land a road from yours", b.name, place.name),
        });
    }
    if let Some(r) = b.requires.iter().find(|r| !world.has_required(at, r, content)) {
        // Wenna planned a hen coop at full Ashford four nights, told only it "needs a wheat farm
        // at Ashford first", while no plot was free for the farm either (session 903).
        let then = site_blocker(world, content, at, r, c, None).map_or(String::new(), |why| format!(", and that cannot go up yet: {why}"));
        return Some(format!("a {} needs a {} at {} first{then}", b.name, content.buildings[r].name, place.name));
    }
    // A building that replaces one of one's own rises on its plot: the Pact's barracks stood unbuilt
    // 24 sessions at full Bloodbriar, beside 17 watch posts of its own (w1, session 1319).
    let over = b.replaces.as_ref().is_some_and(|old| place.buildings.iter().any(|x| &x.kind == old && x.faction.as_deref() == Some(c.faction.as_str())));
    if b.plots == 0 && b.ranks == 0 && !over && world.free_plots(at, content) < 1 {
        let grow = enlarge(world, content, c, at);
        // Not "tear something down": Vel razed 13 of its own buildings over
        // two sessions hunting for one plot. Point at room next door instead,
        // but not for what counts only at home: Old Dirty Bastard walked between full
        // Ashford and the Fields with his sheepfold four nights (session 765).
        let room: Vec<String> = world.roads_from(at).iter()
            .filter(|n| !home_only(b) && world.free_plots(n, content) > 0)
            .map(|n| format!("{} ({} free)", world.places[n].name, world.free_plots(n, content)))
            .collect();
        let next = if room.is_empty() { String::new() } else { format!(", or build next door: {}", room.join(", ")) };
        // An idle building's plot is anyone's to clear.
        let spare: Vec<String> = place.buildings.iter().filter(|x| idle(world, content, at, x).is_some()).take(3).map(|x| format!("{} #{}", content.building_name(&x.kind), x.id)).collect();
        let next = if spare.is_empty() { next } else { format!("{next}, or pull down an idle one here ({}) to free its plot", spare.join(", ")) };
        return Some(format!("no free building plot at {}; {grow}{next}", place.name));
    }
    None
}

/// Why more room of a kind would serve nobody: storage while the stockpile is under three-quarters
/// full, beds beyond its people while no newcomers come, minion room beyond what they may keep.
/// Ashford's two kept 19 storehouses holding 4,402 of 88,060 and the Library 13 houses for 8 (w1,
/// Nov 2 2026). `up` is the building an upgrade would raise; one's own home grows its stash.
pub fn no_need(world: &World, content: &Content, c: &Character, at: &str, bid: &str, own: Option<&str>, up: Option<&Building>) -> Option<String> {
    let b = &content.buildings[bid];
    let fid = c.faction.as_str();
    let f = world.factions.get(fid)?;
    // A great work is raised for its path, not its room: the Great Granary's store and beds barred it;
    // so is any path's building: the bonded warehouse, a trade rank, stood nowhere (uptake wake 2007).
    if b.storage > 0 && b.ranks == 0 && b.path.is_none() && home_only(b) {
        let (held, cap) = (world.stock_held(fid, content), world.stock_capacity(fid, content));
        if held * 4 < cap * 3 {
            return Some(format!("your stockpile holds {held} of {cap}: room enough, and more {} stand idle until it is three-quarters full; build what your people lack", b.name));
        }
    }
    let alive = world.characters.values().filter(|o| o.alive).count();
    // Nor beds on a path's building: the Pact's caravanserai, its aim's trade rank, was barred as "92 beds
    // stand for your 11 people" in 5 tries and 87 day views over sessions 2254-2256 (fix wake 2256).
    if b.housing > 0 && b.ranks == 0 && b.path.is_none() && home_only(b) && alive >= crate::state::NEWCOMER_LIMIT && up.is_none_or(|x| x.owner.is_none()) {
        let houses = || world.places[&f.home].buildings.iter().filter(|x| x.faction.as_deref() == Some(fid) && content.buildings.get(&x.kind).is_some_and(|d| d.housing > 0 && home_only(d)));
        let empty = houses().find(|x| x.owner.is_none());
        match own {
            Some(o) if home_of(world, content, o).is_some() => return Some(format!("{} has a home already; one home each", world.char_name(o))),
            Some(_) if empty.is_none() && up.is_none() => {}
            _ => {
                let beds: u32 = houses().map(|x| content.buildings.get(&x.kind).map_or(0, |d| d.housing) * x.level).sum();
                let people = world.characters.values().filter(|o| o.alive && o.faction == fid).count() as u32;
                if beds >= people {
                    let take = empty.map_or(String::new(), |x| format!("; the empty {} #{} may be taken as one's home", content.building_name(&x.kind), x.id));
                    return Some(format!("{beds} beds stand for your {people} people and no newcomers come while the valley holds {alive}{take}"));
                }
            }
        }
    }
    // The Pact laid nine barracks at Bloodbriar, every one left at level 1, while archers, men-at-arms
    // and riders wait on levels 2-4 (w1, session 1341): one a level would open more to is raised, not doubled.
    if let Some(x) = up.is_none().then(|| world.places[at].buildings.iter().filter(|x| x.kind == bid && x.faction.as_deref() == Some(fid) && x.owner.as_deref().is_none_or(|o| own == Some(o))).min_by_key(|x| x.level)).flatten() {
        let opens = level_opens(content, x);
        if !opens.is_empty() {
            return Some(format!("your people's {} #{} stands here at level {}: upgrade it instead (a builder's work, no plot), and level {} opens {}", b.name, x.id, x.level, x.level + 1, opens.join(", ")));
        }
    }
    if room_only(b) && world.free_plots(at, content) >= b.plots as i32 {
        return Some(format!("{} plots stand free at {}: a {} only adds room, and there is room enough", world.free_plots(at, content), world.place_name(at), b.name));
    }
    // Walls guard only a home: the League raised a watch post at Cinder Wood to level 2 while its
    // forge, palisade and inn stood short of stone and planks (w1, session 1473, chat note 271.1).
    // A path's hall rises for its rank wherever it stands: the Pact's crafts guildhall at The Sundered
    // Hall was barred so, while its aim and goals bade them raise it (w1, session 1868).
    if up.is_some() && at != f.home && b.plots == 0 && b.path.is_none() && !b.stacks() && b.station.is_none() && b.resource.is_none() {
        return Some(format!("a higher level adds only walls, and walls stand only at your people's home, {}", world.place_name(&f.home)));
    }
    // A building a path's rank opens, or one with vats, is worth its level whatever its stock: the League's
    // wax-house fills its own comb into the store each dawn, never drew low, and four of its folk planned
    // its upgrade three nights each in vain (w1, session 2134).
    if let Some(r) = up.filter(|_| b.path_rank == 0 && b.cures.is_empty()).and_then(|x| world.places[at].resources.iter().find(|r| r.building == Some(x.id))).filter(|r| r.def.stock * 4.0 >= r.def.max) {
        return Some(format!("it still holds {} of {} {}: draw from it; a higher level helps only one drawn low", r.def.stock as u32, r.def.max as u32, content.item_name(&r.def.item)));
    }
    None
}

/// A building that gives nothing but plots (a new quarter): no walls, workshop or cellar.
pub(super) fn room_only(b: &crate::content::BuildingDef) -> bool {
    b.plots > 0 && b.defense == 0 && b.station.is_none() && b.storage == 0
}

/// Unfinished room-only works where the room already stands, to be given up: the Brotherhood's
/// quarter at Smugglers' Stair (37 plots free) wanted 5,445 stone for its third level, and its purse
/// held 9,600 coins, much of it put there by Seraphine and Velora to fill the treasury, which held 4
/// (session 1572). Each with what it was built of so far.
pub fn needless_sites(world: &World, content: &Content) -> Vec<(String, u64, Bag, &'static str)> {
    let built = || world.places.values().flat_map(|p| p.buildings.iter());
    let level = |s: &Site| s.upgrade.and_then(|u| built().find(|b| b.id == u)).map_or(0, |b| b.level);
    // A people raises one great work of a kind at a time (begun_site, fix wakes 2184 and 2204), but the
    // sites laid before stood: the Pact's 7 Great Foundry sites at Bloodbriar asked 2,232 blue clay of a
    // valley growing some 50 a day, none finished, three raising foundries at level 1 beside its 3 (fix
    // wake 2216). The one raising its highest with least still wanted is kept; the rest are given up.
    let kept = |s: &Site| -> bool {
        let top = built().filter(|b| b.kind == s.kind && b.faction == s.faction).map(|b| b.level).max().unwrap_or(0);
        let key = |x: &Site| (level(x) < top, x.needed.values().sum::<u32>(), x.id);
        world.places.values().flat_map(|p| p.sites.iter()).filter(|x| x.kind == s.kind && x.faction == s.faction).min_by_key(|x| key(x)).is_some_and(|x| x.id == s.id)
    };
    world.places.iter().flat_map(|(pid, p)| p.sites.iter().filter_map(move |s| {
        let d = content.buildings.get(&s.kind)?;
        let why = if room_only(d) && world.free_plots(pid, content) >= d.plots as i32 {
            "as plots enough stand free there"
        } else if d.path.is_some() && d.max_level >= 999 && !kept(s) {
            "as its people raises one of its kind at a time, the highest"
        } else {
            return None;
        };
        let level = level(s);
        let put = s.put_in(&if level > 0 { World::upgrade_cost(content, d, level) } else { d.cost.clone() });
        Some((pid.clone(), s.id, put, why))
    })).collect()
}

/// The recipes a building's next level opens at its station (a barracks of level 2 musters archers).
pub fn level_opens(content: &Content, x: &Building) -> Vec<String> {
    let Some(st) = content.buildings.get(&x.kind).and_then(|d| d.station.as_ref()).filter(|_| x.level < MAX_LEVEL) else { return vec![] };
    content.recipes.iter().filter(|(_, r)| r.station.as_ref() == Some(st) && r.station_level == x.level + 1).map(|(id, _)| id.clone()).collect()
}

/// Where a missing station stands, or what raising one takes. Petra tried
/// distill_mash three times, told only "needs a still, and there is none
/// here", while no still stood anywhere in the valley (session 450).
/// Where the station a way to a good needs stands, for its line: Seraphine, starving at the
/// Blackthorn with bones and water, was told "craft boil_broth from 2 bones, 2 water at a hearth"
/// and tried it 5 times with the nearest hearth 6h off, cooking twice more (session 1713).
pub fn station_at(world: &World, content: &Content, c: &Character, st: &str) -> String {
    if world.station_for(c, st, content).is_some() || carries_kit(c, content, st) || store_kit(world, content, c, st).is_some() || mate_kit(world, content, c, st).is_some() {
        return format!(" at the {st} here");
    }
    let hours = world.distances(&c.place, &c.id);
    let is = |kind: &str| content.buildings.get(kind).and_then(|d| d.station.as_deref()) == Some(st);
    match world.places.iter().filter(|(_, p)| p.buildings.iter().any(|b| is(&b.kind))).filter_map(|(pid, p)| Some((*hours.get(pid)?, &p.name))).min() {
        Some((h, name)) => format!(" at a {st} (none here; the nearest at {name}, {h}h away)"),
        None => format!(" at a {st} (none here)"),
    }
}

pub(super) fn station_where(world: &World, content: &Content, c: &Character, st: &str) -> String {
    let is = |kind: &str| content.buildings.get(kind).and_then(|d| d.station.as_deref()) == Some(st);
    let hours = world.distances(&c.place, &c.id);
    let near = world.places.iter().filter(|(_, p)| p.buildings.iter().any(|b| is(&b.kind)))
        .filter_map(|(pid, p)| Some((*hours.get(pid)?, &p.name))).min();
    if let Some((h, name)) = near {
        // The Brotherhood tried forge_hoops some 43 times at Smugglers' Stair (sessions 1162-1164),
        // builders and iron at hand, told only of a forge-kettle that itself needs a forge: at home, say one may be raised.
        let at_home = world.factions.get(&c.faction).is_some_and(|f| f.home == c.place);
        // Raivo, a builder at 40 by Ashford's hearth, failed bake_bread twice told only of Bloodbriar's
        // oven 5h off (session 1224): an oven is a human building, and any species list hid the hint.
        let raise = content.buildings.iter().find(|(k, d)| is(k) && (d.species.is_empty() || d.species.contains(&c.species)) && (d.factions.is_empty() || d.factions.contains(&c.faction)) && d.requires.iter().all(|r| world.places[&c.place].buildings.iter().any(|b| &b.kind == r)))
            .filter(|_| at_home).map_or(String::new(), |(_, d)| format!(", or raise a {} here at home ({}; its foundations cost nothing, anyone may bring the rest)", d.name, content.bag_text(&d.cost)));
        return format!("; the nearest stands at {name} ({h}h away){raise}");
    }
    // Wenna was told no cart shed stood in the valley while one stood at Bloodbriar, on a road she did not know (session 903).
    if world.places.values().any(|p| p.buildings.iter().any(|b| is(&b.kind))) {
        return "; one stands only where you know no road yet: ask its keepers the way, or explore".into();
    }
    if let Some((p, s)) = world.places.values().find_map(|p| Some((p, p.sites.iter().find(|s| is(&s.kind))?))) {
        return format!("; one is going up at {}, still wanting {}: bring it some", p.name, content.bag_text(&s.needed));
    }
    content.buildings.iter().find(|(k, _)| is(k)).map_or(String::new(), |(_, d)| {
        let by = if d.requires.is_empty() { String::new() } else { format!(", beside a {}", d.requires.iter().map(|r| content.building_name(r)).collect::<Vec<_>>().join(" and ")) };
        format!("; none stands in the valley: build a {} ({}{by}); its foundations cost nothing and anyone may bring the rest", d.name, content.bag_text(&d.cost))
    })
}

/// Why a recipe cannot be made here by this character, if it cannot. The
/// options and `begin` both ask this, so an offered craft does not fail.
pub fn craft_blocker(world: &World, content: &Content, c: &Character, rid: &str) -> Option<String> {
    blocker(world, content, c, rid, true)
}

/// Whether one can make a recipe here now, without the notes on broken kits: a broken kit's note
/// names where to get what mending takes, which names who can make it and what one could practise
/// instead, which asked this of every recipe of that skill again, round and round until the stack
/// overflowed and the world stopped (session 1266).
pub fn can_craft(world: &World, content: &Content, c: &Character, rid: &str) -> bool {
    blocker(world, content, c, rid, false).is_none()
}

fn blocker(world: &World, content: &Content, c: &Character, rid: &str, notes: bool) -> Option<String> {
    // Elspeth tried to craft "pick_lock" 11 times and Adanneon "cliff_hideout" twice (sessions 470-473).
    let Some(r) = content.recipes.get(rid) else {
        let building = content.buildings.iter().find(|(k, d)| *k == rid || d.name.replace(' ', "_") == rid);
        // Raivo crafted "straw_skep" 5 times, never told plait_skep makes it (session 480).
        let item = content.items.get_key_value(&find_item(content, rid.strip_prefix("make_").unwrap_or(rid)));
        return Some(match (building, item) {
            (Some((k, _)), _) => format!("{k} is a building, not a recipe: build it"),
            (_, Some((k, i))) => format!("no recipe '{rid}': {} is goods, not a recipe{}", i.name, where_to_get(world, content, c, k, false)),
            // Grist crafted "gather_stone" and "mine_stone", Sherlock "eat_raw_meat" (sessions 476-480).
            _ if ["gather_", "mine_", "dig_", "fish_", "chop_", "cut_", "hunt_", "forage_"].iter().any(|p| rid.starts_with(p)) => format!("no recipe '{rid}': gathering is its own option, gather, where the goods are found"),
            // Ted crafted "build_wall", "build_palisade", "build_battlement" and "build_spiked_barricade" 6 times
            // at Bloodbriar for "one defense addition", its bone spire site wanting only bones (session 768).
            // Alban crafted "lay_foundation" and "bathhouse_foundation" (session 918).
            // Jack crafted "build_well", "building_deed" and "work_on_construction" 7 times for the "unfinished
            // well #45964", one of four wells standing finished at Bloodbriar, never told so (session 957).
            _ if ["build_", "raise_", "construct_", "erect_", "fortify", "lay_"].iter().any(|p| rid.starts_with(p)) || ["wall", "palisade", "barricade", "battlement", "rampart", "foundation", "building", "construction", "site"].iter().any(|w| rid.contains(w)) => {
                let p = &world.places[&c.place];
                // Alban was told "here you can found palisade" four times while their own well site
                // still waited on stone, and so no foundation was offered him (session 792).
                let (usable, mine) = (usable_bag(world, c), own_waiting_site(world, c, &c.place));
                let ok: Vec<&str> = content.buildings.iter().filter(|(id, d)| build_blocker(world, content, c, &c.place, id).is_none() && (mine.is_none() || bag_has(&usable, &d.cost))).map(|(s, _)| s.as_str()).collect();
                let none = mine.map_or("nothing".into(), |w| format!("nothing more until the {} you laid here has all it wants", content.building_name(&w.kind)));
                let sites: Vec<String> = p.sites.iter().filter(|s| !s.needed.is_empty()).map(|s| format!("the {} site #{} here wants {}", content.building_name(&s.kind), s.id, content.bag_text(&s.needed))).collect();
                let ready: Vec<String> = p.sites.iter().filter(|s| s.needed.is_empty()).map(|s| format!("{} #{}", content.building_name(&s.kind), s.id)).collect();
                let named = |k: &str| rid.contains(k) || rid.contains(&content.building_name(k).replace(' ', "_"));
                let walls: Vec<String> = p.buildings.iter().filter(|b| named(&b.kind) || content.buildings.get(&b.kind).is_some_and(|d| d.defense > 0))
                    .map(|b| if named(&b.kind) { format!("{} #{}", content.building_name(&b.kind), b.id) } else { content.building_name(&b.kind) }).collect();
                format!("no recipe '{rid}': buildings and defenses go up by build, not craft; here you can found {}{}{}{}",
                    if ok.is_empty() { none } else { ok.join(", ") },
                    if sites.is_empty() { String::new() } else { format!("; {}: bring it or buy it delivered", sites.join("; ")) },
                    match (ready.is_empty(), sites.is_empty()) {
                        (false, _) => format!("; {} want only hands: work on it", ready.join(", ")),
                        (true, true) => "; no construction is open here, so there is none to work on".into(),
                        _ => String::new(),
                    },
                    if walls.is_empty() { String::new() } else { format!("; already standing here, finished: {} (a worn one is mended by repair)", walls.join(", ")) })
            }
            // Veyra crafted "mend_assay_case" and "repair_assay_case", her mend not offered for
            // want of what it takes, and was told only there is no such recipe (session 528).
            _ if ["upgrade", "strengthen", "improve"].iter().any(|w| rid.contains(w)) => match set_aside(content, c, "upgrade") {
                Some(why) => format!("no recipe '{rid}': raising a building a level is upgrade, not craft; {why}, or ask, hire or order a builder to raise it"),
                None => format!("no recipe '{rid}': raising a building a level is upgrade, not craft, offered beside your people's buildings that can rise"),
            },
            _ if ["mend_", "repair_", "fix_"].iter().any(|p| rid.starts_with(p)) => {
                let have = usable_bag(world, c);
                let whole = find_item(content, rid.split_once('_').map_or("", |s| s.1));
                // Seraphine Vex, mending her dummy at the Stair, was told the cost of all 70 broken things
                // in its store, 32,000 characters (session 1092): name the one asked for, else a few.
                let broken: Vec<&str> = have.keys().filter_map(|k| k.strip_prefix("broken_")).collect();
                let named: Vec<&str> = broken.iter().copied().filter(|i| *i == whole || rid.contains(*i)).collect();
                // Beard mended his master's tools, then crafted mend_master_tools six times more,
                // told each time the cost of five other broken things (session 1284): a known
                // item with nothing broken of it gets its own answer.
                let asked = !whole.is_empty() && content.items.contains_key(&whole);
                let more = if named.is_empty() && !asked { broken.len().saturating_sub(5) } else { 0 };
                let pick: Vec<&str> = if !named.is_empty() { named } else if asked { vec![] } else { broken.into_iter().take(5).collect() };
                // Mordekai, told only the whole cost, sought ingots in his home and invented recipes (session 580).
                let mut ways: Vec<String> = pick.into_iter().filter_map(|i| content.mend(i, &have).map(|(_, need)| {
                    let short: Vec<String> = need.iter().filter(|(k, n)| have.get(*k).copied().unwrap_or(0) < **n)
                        .map(|(k, n)| format!("{} {}{}", n - have.get(k).copied().unwrap_or(0), content.item_name(k), where_to_get(world, content, c, k, false))).collect();
                    format!("a broken {} takes {}{}", content.item_name(i), content.bag_text(&need), if short.is_empty() { String::new() } else { format!(" (you lack {})", short.join("; ")) })
                })).collect();
                if more > 0 && !ways.is_empty() {
                    ways.push(format!("and {more} more broken things"));
                }
                // Aki mended a whole harp six times after making it anew (session 630).
                let none = match (asked, have.contains_key(&whole)) {
                    (true, true) => format!("you hold no broken {0}; your {0} is whole: use it", content.item_name(&whole)),
                    (true, false) => format!("you hold no broken {}", content.item_name(&whole)),
                    _ => "you hold nothing broken".into(),
                };
                format!("no recipe '{rid}': mend is its own option, offered once what it takes is at hand; {}", if ways.is_empty() { none } else { ways.join(", ") })
            }
            // Cerys crafted "read_corvin_poison_tally" thrice to read it (session 580).
            _ if ["read_", "study_", "examine_", "consult_", "decipher_"].iter().any(|p| rid.starts_with(p)) => {
                let tools: Vec<String> = c.inventory.keys().filter_map(|k| content.items.get(k).filter(|d| d.kind == "tool").map(|d| format!("{} (your {} work x{})", d.name, d.skills.join(" and "), d.work))).collect();
                format!("no recipe '{rid}': nothing is read by a deed; a tool you carry, such as a ledger or tally, serves by itself when you use its skills (pry, investigate, forge...){}", if tools.is_empty() { String::new() } else { format!("; you carry {}", tools.join(", ")) })
            }
            // Old Dirty Bastard crafted "feed_boar" 6 times for the boar they tamed, Jaquki "pen_hens" 3 times (session 657).
            _ if rid.starts_with("feed_") || rid.starts_with("pen_") || rid.starts_with("tend_") => {
                let mut kinds: Vec<&str> = world.creatures.iter().filter(|m| m.owner.as_deref() == Some(c.id.as_str())).map(|m| m.kind.as_str()).collect();
                kinds.dedup();
                // He tried again in session 762 with 10 salt meat in his pack, told only "eats 2 raw meat":
                // name every keep it takes, and whether the pack already holds it.
                let keep: Vec<String> = kinds.iter().map(|k| {
                    let options = world.upkeeps_of(&c.faction, k);
                    let fed = options.iter().any(|b| !b.is_empty() && b.iter().all(|(i, n)| c.inventory.get(i).copied().unwrap_or(0) >= *n));
                    let eats: Vec<String> = options.iter().map(|b| content.bag_text(b)).collect();
                    format!("your {} eats {}{}", k.replace('_', " "), eats.join(" or "), if fed { ", and your pack holds it: nothing more to do" } else { "" })
                }).collect();
                format!("no recipe '{rid}': a beast you tamed eats its keep from your pack by itself each day ({}), else from your people's store, and each feeding from your pack teaches you husbandry; livestock (hens, pigs, sheep, cows) are penned by storing them in your people's stockpile at home, in the pens there (hen coop, pigsty, sheepfold, byre), and eat from it",
                    if keep.is_empty() { "you keep none now".into() } else { keep.join("; ") })
            }
            // Old Dirty Bastard crafted "tame_boar" 6 times at Greenwood with wheat and halter, where no
            // boar stood; Corvin "explore_cairn_ridge" twice with no food for the road (session 715).
            _ if ["tame", "taming", "explor"].iter().any(|w| rid.contains(w)) => {
                let near = |places: Vec<&String>| -> String {
                    let mut at: Vec<(u64, &str)> = places.into_iter().filter_map(|p| Some((world.route(&c.place, p, &c.id)?.0, world.places.get(p)?.name.as_str()))).collect();
                    at.sort();
                    at.dedup();
                    at.iter().take(3).map(|(h, n)| if *h == 0 { format!("{n} (here)") } else { format!("{n} ({h}h)") }).collect::<Vec<_>>().join(", ")
                };
                if !rid.contains("explor") {
                    let named: Vec<&String> = content.wild.iter().filter(|(k, d)| d.tame.is_some() && rid.contains(k.as_str())).map(|(k, _)| k).collect();
                    let kinds: Vec<&String> = if named.is_empty() { content.wild.iter().filter(|(_, d)| d.tame.is_some()).map(|(k, _)| k).collect() } else { named };
                    let seen: Vec<String> = kinds.iter().filter_map(|k| {
                        let (d, t) = (&content.wild[*k], content.wild[*k].tame.as_ref()?);
                        let at = near(world.creatures.iter().filter(|m| &m.kind == *k && m.owner.is_none() && m.faction.is_none()).map(|m| &m.place).collect());
                        (!at.is_empty()).then(|| format!("{} ({} as bait) at {at}", d.name, t.bait_text(content)))
                    }).collect();
                    format!("no recipe '{rid}': taming is its own option, tame, offered where a wild beast stands with its bait in your pack; {}", if seen.is_empty() { "none roams the country you know now".into() } else { format!("wild ones stand now: {}", seen.join("; ")) })
                } else {
                    format!("no recipe '{rid}': exploring is its own option, explore: {}", explore_terms(world, content, c).1)
                }
            }
            // Father Cain crafted "preach", "preach_incense", "preach_sermon" and Mikey "perform" once their
            // two a day were spent, some 58 times in sessions 780-828, told only of steal.
            _ if ["preach", "sermon", "perform", "sing_hymn"].iter().any(|p| rid.starts_with(p)) => {
                let (verb, done) = if rid.starts_with("perform") || rid.starts_with("sing") { ("perform", done_today(world, c, "perform for")) } else { ("preach", done_today(world, c, "preach")) };
                let why = if done >= 2 { format!("you did it {done} times today, all it gives a day; the next after midnight, so do other work now") } else { "it needs someone awake here to hear".into() };
                format!("no recipe '{rid}': {verb} is its own option, offered twice a day where someone awake hears it{}; {why}", if verb == "preach" { " and may still be moved (a flock is moved once a day)" } else { "" })
            }
            // Beard crafted "drill_smithing" 8 times toward his goal of smithing 35 by drills (session 723).
            _ if rid.starts_with("drill_") || rid.starts_with("practice_") || rid.starts_with("train_") => {
                let drills: Vec<&str> = content.recipes.iter().filter(|(_, r)| r.drill()).map(|(k, _)| k.as_str()).collect();
                let skill = rid.split_once('_').map_or("", |s| s.1);
                let mut work: Vec<(&String, u32)> = content.recipes.iter().filter(|(_, r)| r.skill == skill && !r.drill() && r.min_skill <= skill_level(c, skill)).map(|(k, r)| (k, r.min_skill)).collect();
                work.sort_by_key(|(_, m)| std::cmp::Reverse(*m));
                let work = if work.is_empty() { String::new() } else { format!("; {skill} grows by its own work, each {skill} recipe you make (beside a far better hand twice as much): {}", work.iter().take(3).map(|(k, _)| k.as_str()).collect::<Vec<_>>().join(", ")) };
                format!("no recipe '{rid}': drills train only arms at a training yard and a thief's hands at a cutpurse's dummy ({}){work}", drills.join(", "))
            }
            _ if rid.starts_with("eat_") || rid.starts_with("drink_") => format!("no recipe '{rid}': you eat and drink by yourself from what you carry (raw meat and fish once hunger reaches 85)"),
            // Mikey, Malachias, Will and others crafted "send_bird" and "private_bird" about 30 times in sessions 650-702.
            _ if ["bird", "pigeon", "message", "letter"].iter().any(|w| rid.contains(w)) => format!("no recipe '{rid}': a message goes by send, offered with a messenger pigeon in your pack or in your people's stockpile where you stand (Ashford's holds most); a farmer rears them (rear_pigeons)"),
            // Mikey crafted "wooden_shield" and "wood_shield" 3 times, boss_shield making the shield,
            // and Alban "flatbread" beside griddle_bread (session 942): name the recipes nearest the guess.
            _ => {
                let words: Vec<&str> = rid.split(|ch: char| !ch.is_alphanumeric()).filter(|w| w.len() >= 4).collect();
                let score = |s: &str| -> usize { s.split(|ch: char| !ch.is_alphanumeric()).filter(|w| w.len() >= 4)
                    .map(|w| words.iter().filter(|x| x.contains(w) || w.contains(**x)).map(|x| x.len().min(w.len())).max().unwrap_or(0)).sum() };
                let mut near: Vec<(usize, &String)> = content.recipes.iter()
                    .filter(|(_, r)| (r.species.is_empty() || r.species.contains(&c.species)) && (r.factions.is_empty() || r.factions.contains(&c.faction)))
                    .map(|(k, r)| (score(k).max(r.outputs.keys().map(|o| score(o).max(score(&content.item_name(o)))).max().unwrap_or(0)), k)).filter(|(s, _)| *s > 0).collect();
                near.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
                let near: Vec<String> = near.iter().take(4).map(|(_, k)| format!("{k} makes {}", content.bag_text(&content.recipes[*k].outputs))).collect();
                format!("no recipe '{rid}'; craft makes goods by a recipe id from your options{}, and deeds such as picking a lock or breaking into a store are done by steal",
                    if near.is_empty() { String::new() } else { format!(" (nearest your guess: {})", near.join("; ")) })
            }
        });
    };
    // A camp kettle carried serves as a hearth where none stands open: Brother Malachias failed
    // griddle_bread three times at St. Aud's for want of one (session 640).
    if let Some(st) = r.station.as_ref().filter(|st| world.station_for(c, st, content).is_none() && !carries_kit(c, content, st) && store_kit(world, content, c, st).is_none() && mate_kit(world, content, c, st).is_none()) {
        // A menu tests every recipe. Only a refused deed needs directions to an alternative kit.
        if !notes {
            return Some(String::new());
        }
        let serves: Vec<_> = content.items.iter().filter(|(_, d)| d.serves.as_ref() == Some(st)).collect();
        // One stands here but its owner keeps it, or asks more than one has.
        let shut: Vec<String> = world.places[&c.place].buildings.iter().filter(|b| content.buildings.get(&b.kind).and_then(|d| d.station.as_deref()) == Some(st.as_str())).map(|b| keeper_terms(world, b)).collect();
        let mut kit: String = serves.iter().filter_map(|(k, d)| content.recipes.iter().find(|(_, q)| q.outputs.contains_key(*k)).map(|(q, x)| format!("; a {} carried, or whole in your home, chest or people's store here, serves for one ({q}, {} {})", d.name, x.skill, x.min_skill))).collect();
        // Velora, Rufus and Corvin drilled stealing "with the working dummy I carry" 21 times in sessions
        // 1075-1077, carrying only broken ones: say a broken one serves for none, and what mending it takes.
        for (k, _) in serves {
            kit.push_str(&broken_note(world, content, c, k));
        }
        return Some(if shut.is_empty() { format!("{rid} needs a {st}, and there is none here{kit}") } else { format!("{rid} needs a {st}; the one here is {}{kit}", shut.join("; ")) });
    }
    if let Some(st) = r.station.as_ref().filter(|st| r.station_level > 1 && world.station_for(c, st, content).map_or(0, |b| b.level) < r.station_level) {
        return Some(format!("{rid} needs a {st} of level {} (upgrade the one here)", r.station_level));
    }
    // Raivo of Ashford learned necromancy gathering at Ashford's ossuary and raised his own skeletons (lab).
    if !r.species.is_empty() && !r.species.contains(&c.species) {
        return Some(format!("only the {} can {rid}", r.species.join(", ")));
    }
    if !r.factions.is_empty() && !r.factions.contains(&c.faction) {
        return Some(format!("only the {} can {rid}", peoples(world, &r.factions)));
    }
    if skill_level(c, &r.skill) < r.min_skill {
        return Some(format!("{rid} needs {} level {}", r.skill, r.min_skill));
    }
    if r.drill() && skill_level(c, &r.skill) >= DRILL_TOP {
        return Some(format!("the yard has nothing more to teach you past {DRILL_TOP}; {} rises now only in earnest: a fight, a raid, a theft, a hunt", r.skill));
    }
    if let Some(why) = path_short(world, content, &c.faction, content.path_of(&r.skill), r.path_rank) {
        return Some(format!("{rid} {why}"));
    }
    // Jaquki dipped candles from beeswax and melted them back 23 times in session 588, and with
    // Brenna and Aki some 100 melts in sessions 575-588: what one made today is not unmade at a loss.
    let recent = c.thoughts.iter().rev().take_while(|t| t.tick + 12 > world.tick).filter(|t| t.failed.is_none());
    if let Some(q) = recent.filter_map(|t| craft_key(&t.action)).map(|k| k.trim_start_matches("craft ").to_string()).find(|q| q != rid && content.recipes.get(q).is_some_and(|d| undoes(r, d))) {
        let names = |b: &Bag| b.keys().map(|k| content.item_name(k)).collect::<Vec<_>>().join(", ");
        return Some(format!("you made {} from {} by {q} within the last 12 hours, and {rid} would only turn it back at a loss: sell, stall or use it", names(&r.inputs), names(&r.outputs)));
    }
    // A drill is done once: Archeon, Ted and Mikey laid the litter drill five times in a day for the
    // same drilled folk at Bloodbriar (session 1980) while the far lord's wounded died unborne.
    if r.rite.as_ref().is_some_and(|x| x.drill > 0) && c.drilled > world.tick && present(world, &c.id).iter().all(|o| o.asleep || o.drilled > world.tick) {
        return Some(format!("you are a drilled bearer till {}, and so is everyone awake here: the drill is done and gives nothing more; {}", clock(c.drilled), crate::loot::wounded_near(world, content, c)));
    }
    if let Some(k) = r.rite.as_ref().and_then(|x| x.with.as_ref()).filter(|k| !rite_tool_at_hand(world, c, k)) {
        // Father Cain rang the dusk bell 5 times in session 1365, no sanctus bell in the valley, told only to carry one.
        return Some(format!("{rid} is played on a {} carried in your pack (not spent){}", content.item_name(k), if notes { where_to_get(world, content, c, k, true) } else { String::new() }));
    }
    if r.rite.as_ref().is_some_and(|x| x.blight > 0.0) && !world.places[&c.place].resources.iter().any(|x| x.def.skill == "farming" && x.def.stock >= 2.0) {
        return Some(format!("no crop stands in the fields here for {rid} to blight: wheat and flax grow at farms, flax fields and open fields"));
    }
    let lit = world.places[&c.place].lamplit;
    if r.rite.as_ref().is_some_and(|x| x.blight > 0.0) && lit > world.tick {
        return Some(format!("field-lamps burn over the fields here until {}, and no blight takes in their smoke; sow it elsewhere or after", crate::state::clock(lit)));
    }
    if r.rite.as_ref().is_some_and(|x| x.ward > 0) && !world.places[&c.place].resources.iter().any(|x| x.def.skill == "farming") {
        return Some(format!("no field grows here for {rid} to guard: light the lamps where wheat or flax stands"));
    }
    if r.rite.as_ref().is_some_and(|x| x.thaw > 0) {
        let (n, _) = crate::state::winter_days(world.tick);
        if n > 7 {
            return Some(format!("winter is {n} days off and nothing here is slowed yet: keep {rid} for the cold"));
        }
        if !world.places[&c.place].resources.iter().any(|x| world.winter.skills.contains(&x.def.skill)) {
            return Some(format!("nothing grows here that winter slows (fields, hives, herbs, game), so {rid} would warm bare ground"));
        }
    }
    // Velora made and beat 13 tabors in a day at the Stair (session 1050): each beat only reset the same 12h on the same minions.
    // A battle hymn also heartens one's folk, so it is sung where no minion stands.
    if let Some(x) = r.rite.as_ref().filter(|x| x.empower > 0 && x.hearten == 0 && !r.feast) {
        let mine: Vec<_> = world.creatures.iter().filter(|m| m.place == c.place && m.heading.is_none() && m.faction.as_deref() == Some(&c.faction)).collect();
        if mine.is_empty() {
            return Some(format!("no minion of your people stands here for {rid} to embolden; work it where your guards or minions are"));
        }
        if let Some(until) = mine.iter().all(|m| m.empower >= x.empower && m.empowered_until >= world.tick + x.hours / 2).then(|| mine.iter().map(|m| m.empowered_until).min().unwrap()) {
            return Some(format!("your {} minions here already fight {}% stronger until {}; {rid} again adds nothing before then: do other work", mine.len(), x.empower, crate::state::clock(until)));
        }
    }
    if r.rite.as_ref().is_some_and(|x| x.renew > 0.0) && !world.places[&c.place].buildings.iter().any(|b| b.condition < 100.0) {
        return Some(format!("every building here is sound, so {rid} has nothing to mend; work it where buildings stand worn"));
    }
    if r.rite.as_ref().is_some_and(|x| x.quicken > 0.0) && !world.places[&c.place].resources.iter().any(|x| x.def.skill == "farming" && x.def.max - x.def.stock >= 10.0) {
        return Some(format!("no field here stands short of full (or none grows here), so {rid} would waste its seed; work it where a farm or field is bare or blighted"));
    }
    if r.rite.as_ref().is_some_and(|x| x.survey > 0) && (finds_left(world, content, &c.place) > 0 || !content.explore.finds.contains_key(&world.places[&c.place].kind)) {
        return Some(format!("{rid} opens only searched-out wild country (wilds, deepwood, ruin, crag, barrow, mine...) with no find left; explore here first, or go where the country is charted"));
    }
    if r.rite.as_ref().is_some_and(|x| x.seam > 0.0) {
        let res = &world.places[&c.place].resources;
        if !res.iter().any(|x| x.def.item == "stone" && x.def.skill == "mining" && x.building.is_none()) {
            return Some(format!("no stone is quarried here, so {rid} has no rock to open; work it at a quarry, crag or other place where miners hew stone"));
        }
        if let Some(x) = res.iter().find(|x| x.found && x.def.item == "stone" && x.def.stock >= 1.0) {
            return Some(format!("a face opened here still holds {:.0} stone: hew it out (gather stone here) before {rid} opens another", x.def.stock));
        }
    }
    if r.rite.as_ref().is_some_and(|x| x.salvage > 0.0) {
        let res = &world.places[&c.place].resources;
        if let Some(x) = res.iter().find(|x| x.found && x.def.stock >= 1.0 && res.iter().any(|y| salvageable(y) && y.def.item == x.def.item)) {
            return Some(format!("a lifted haul of {:.0} {} still lies on the shore here: gather it before {rid} lifts more", x.def.stock, content.item_name(&x.def.item)));
        }
        if !res.iter().any(salvageable) {
            return Some(format!("no stripped sunken cargo lies here, so {rid} has nothing to lift; work it at a wreck whose hold divers have emptied"));
        }
    }
    if r.rite.as_ref().is_some_and(|x| x.quiet > 0) && c.flaw.is_empty() && !present(world, &c.id).iter().any(|o| !o.asleep && !o.flaw.is_empty()) {
        return Some(format!("no one here awake is held by a flaw, so {rid} would still no one; keep it where the greedy, the drunk or the fearful gather"));
    }
    if r.rite.as_ref().is_some_and(|x| x.solace > 0) && !present(world, &c.id).iter().any(|o| !o.asleep && o.faction != c.faction) {
        return Some(format!("no one of another people is here awake to share {rid}; hold it when guests, envoys or mourners from other peoples gather"));
    }
    if r.rite.as_ref().is_some_and(|x| x.brief) && !present(world, &c.id).iter().any(|o| !o.asleep && o.faction == c.faction) {
        return Some(format!("no one of your people is here awake to hear {rid}; read it out at home when they gather"));
    }
    if r.creature.is_some() && world.minion_room(&c.faction, content) == 0 {
        return Some(format!("no room for more minions; {}", why_no_room(world, content, &c.faction, Some(&c.species))));
    }
    if let Some(k) = r.creature.as_ref().filter(|k| !crate::creatures::keeps_one_more(world, &c.faction, k, &c.id, r.inputs.get(COINS).copied().unwrap_or(0))) {
        return Some(format!("your people and the masters of its minions could not keep a month of their hired hands' pay with one more {k} ({} coins a day each now, more with each one kept)", world.upkeep_of(&c.faction, k).get(COINS).copied().unwrap_or(0)));
    }
    if r.sows {
        let out = r.outputs.values().sum::<u32>() as f32;
        return match sown_field(world, content, c, r, false) {
            None => Some(match sown_field(world, content, c, r, true) {
                Some(i) => format!("the {} field here was sown today; it takes one sowing a day, the next from {}", r.outputs.keys().next().map_or(String::new(), |k| content.item_name(k)), clock(world.places[&c.place].resources[i].sown + SOW_GAP)),
                None => format!("{rid} wants a field of its own here"),
            }),
            Some(i) => {
                let f = &world.places[&c.place].resources[i];
                (f.def.stock + out > f.def.max).then(|| format!("the field stands at {:.0} of {:.0} {} already; gather it before sowing", f.def.stock, f.def.max, f.def.item))
            }
        };
    }
    if !craft_fits(world, content, c, r, 1) {
        return Some(content.full(&c.inventory));
    }
    None
}

/// Hours before a field may be sown again.
pub(super) const SOW_GAP: u64 = 24;

/// The emptiest field here that a sown recipe may go into: the yield of an open station of
/// its kind, not sown within the day unless `lately` (Aki sowed Ashford's hives 24 times in
/// session 479 and carried 136 honey).
pub(super) fn sown_field(world: &World, content: &Content, c: &Character, r: &RecipeDef, lately: bool) -> Option<usize> {
    let st = r.station.as_deref()?;
    let item = r.outputs.keys().next()?;
    let place = &world.places[&c.place];
    let open = |id: u64| place.buildings.iter().any(|b| b.id == id && content.buildings.get(&b.kind).and_then(|d| d.station.as_deref()) == Some(st) && b.open_to(c) && b.fee_for(c) <= c.coins);
    place.resources.iter().enumerate()
        .filter(|(_, x)| &x.def.item == item && x.building.is_some_and(open))
        .filter(|(_, x)| lately || x.sown == 0 || world.tick >= x.sown + SOW_GAP)
        .min_by(|a, b| (a.1.def.stock - a.1.def.max).total_cmp(&(b.1.def.stock - b.1.def.max)))
        .map(|(i, _)| i)
}

/// When a sown recipe may next be sown here, if its field here was sown within the day.
pub fn next_sowing(world: &World, content: &Content, c: &Character, r: &RecipeDef) -> Option<u64> {
    if !r.sows || sown_field(world, content, c, r, false).is_some() {
        return None;
    }
    sown_field(world, content, c, r, true).map(|i| world.places[&c.place].resources[i].sown + SOW_GAP)
}

/// Whether `n` batches' output fits the pack once their inputs are out of it, or the home one crafts at,
/// or one's people's store when crafting at its home.
pub(super) fn craft_fits(world: &World, content: &Content, c: &Character, r: &RecipeDef, n: u32) -> bool {
    let used: Bag = r.inputs.iter().map(|(k, v)| (k.clone(), (v * n).min(c.inventory.get(k).copied().unwrap_or(0)))).collect();
    let fits = content.weight(&r.outputs) * n <= content.room(&c.inventory) + content.weight(&used) + home_room(world, content, c).map_or(0, |h| h.1);
    fits || r.outputs.values().sum::<u32>() * n <= store_room(world, content, c)
}

/// Pieces one's people's store can still take, if one stands at its home. Will the Farmer, pack full
/// of bread and his chest full, failed to bake at Bloodbriar beside its store (session 1904).
pub(super) fn store_room(world: &World, content: &Content, c: &Character) -> u32 {
    let at_store = world.factions.get(&c.faction).is_some_and(|f| f.home == c.place);
    if at_store { world.stock_capacity(&c.faction, content).saturating_sub(world.stock_held(&c.faction, content)) } else { 0 }
}

/// One's home standing here and the room left in it. Lord Mordekai, pack full of toll-tokens,
/// was refused dressing ashlar six times at his own home in session 525.
pub(super) fn home_room(world: &World, content: &Content, c: &Character) -> Option<(u64, u32)> {
    home_of(world, content, &c.id).filter(|(pid, _)| *pid == c.place).map(|(_, h)| (h.id, (content.buildings[&h.kind].stash * h.level).saturating_sub(content.weight(&h.stash))))
}

/// How many of `item` a pack has room for; a drawn drink (water at a well) can always be taken for the day.
pub fn pack_room_for(content: &Content, c: &Character, item: &str) -> u32 {
    let d = content.items.get(item);
    let room = content.room(&c.inventory) / d.map_or(1, |d| d.weight.max(1));
    // A full pack may still draw a drink, but not a hoard: Liora, starving, was offered
    // only the well and carried 171 water at weight 276 of 100 (session 177).
    if d.is_some_and(|d| d.drawn) && c.inventory.get(item).copied().unwrap_or(0) < 6 { return room.max(6); }
    // So may the hungry gather a meal: Brother Malachias, weight 105 of 100, starved at Tidewood
    // beside 20 berries his view told him to gather but his options did not offer (session 468).
    match d.filter(|d| d.hunger > 0 && c.hunger >= 50.0 && (d.kind == "food" || c.hunger >= 85.0)) {
        Some(d) => room.max((c.hunger / d.hunger as f32).ceil() as u32),
        // And the makings of one: Velori Albavento, weight 103 of 100 with 67 wheat and no food, cut
        // wood at the Blackthorn to bake and starved there as it went to the League's store 30h away
        // (w1, Day 5668).
        None if c.hunger >= 50.0 && !c.inventory.keys().any(|k| content.items.get(k).is_some_and(|d| d.hunger > 0)) => room.max(4),
        None => room,
    }
}

/// Water a pack keeps when it is poured out: a road's share.
pub(super) const KEEP_DRAWN: u32 = 12;

/// Seraphine Voss failed to press honey three times under 52 water no store would take (session
/// 930); water was the heaviest load in half the full packs since tick 80000. A pack too full for
/// the next deed pours out water past a road's share where it can be drawn again.
pub(super) fn pour_out(world: &mut World, content: &Content, cid: &str, action: &Action, log: &mut Log) {
    let c = &world.characters[cid];
    if matches!(action, Action::Gather { item, .. } if content.items.get(item).is_some_and(|d| d.drawn)) || content.room(&c.inventory) >= 10 {
        return;
    }
    let place = &world.places[&c.place];
    let spill: Vec<(String, u32)> = c.inventory.iter()
        .filter(|(k, n)| **n > KEEP_DRAWN && content.items.get(*k).is_some_and(|d| d.drawn) && place.resources.iter().any(|r| &r.def.item == *k && r.def.stock >= 1.0))
        .map(|(k, n)| (k.clone(), n - KEEP_DRAWN)).collect();
    let here = c.place.clone();
    for (k, n) in spill {
        *world.characters.get_mut(cid).unwrap().inventory.get_mut(&k).unwrap() = KEEP_DRAWN;
        log.push(world.tick, "pour", Some(&here), &[cid], format!("{} pours out {n} {} to lighten their pack, keeping {KEEP_DRAWN}.", world.char_name(cid), content.item_name(&k)));
    }
}

/// How much of `item` a gatherer may bring in: what their pack holds, and all of it for one of a
/// people, whose overflow goes to its store. The Crimson Pact asked for it (session 629).
/// Not one shut out of it: Garrick, barred for robbing his own, fished and cut timber on a full pack
/// and saw it all go into a store he could not draw on, five nights running (sessions 2303-2308).
pub fn gather_room(world: &World, content: &Content, c: &Character, item: &str) -> u32 {
    let drawn = content.items.get(item).is_some_and(|d| d.drawn);
    if !drawn && world.factions.contains_key(&c.faction) && world.tick >= c.barred { u32::MAX } else { pack_room_for(content, c, item) }
}

/// A relic not yet found that the tales place in country like this (a kind of place, or one place by id).
pub fn untold_relic<'a>(world: &World, content: &'a Content, pid: &str) -> Option<&'a crate::content::RelicDef> {
    let kind = &world.places[pid].kind;
    content.explore.relics.iter().find(|r| r.kinds.iter().any(|k| k == kind || k == pid) && !world.relics_found.contains(&r.item))
}

/// Whether exploring at a place may still find something for this one.
pub fn hidden_at(world: &World, content: &Content, c: &Character, p: &str) -> bool {
    finds_left(world, content, p) > 0 || untold_relic(world, content, p).is_some() || !unknown_roads(world, &c.id, p).0.is_empty() || dowsable(world, content, c, p) || delvable(world, content, c, p) > 0 || sea_open(world, content, c, p)
}

/// Whether explore is offered here, and on what terms, with where something is still hidden nearby.
pub fn explore_terms(world: &World, content: &Content, c: &Character) -> (bool, String) {
    let hidden_at = |p: &String| hidden_at(world, content, c, p);
    let mut at: Vec<(u64, &str)> = world.places.keys().filter(|p| world.knows_way(&c.id, p) && hidden_at(p)).filter_map(|p| Some((world.route(&c.place, p, &c.id)?.0, world.places.get(p)?.name.as_str()))).collect();
    at.sort();
    at.dedup();
    let hidden = at.iter().take(3).map(|(h, n)| if *h == 0 { format!("{n} (here)") } else { format!("{n} ({h}h)") }).collect::<Vec<_>>().join(", ");
    let food: u32 = road_supplies(content, c).iter().map(|(_, n)| n).sum();
    let offered = road_fed(world, content, c) && hidden_at(&c.place) || can_copy_ruin(world, content, c);
    let lantern = if c.inventory.iter().any(|(i, n)| *n > 0 && content.items.get(i).is_some_and(|d| d.trails)) { "; your lantern shows hidden trails by night" } else { "" };
    let ridge = content.recipes.iter().find(|(_, r)| r.rite.as_ref().is_some_and(|x| x.survey > 0) && skill_level(c, &r.skill) >= r.min_skill).map_or(String::new(), |(id, _)| format!(", but {id} opens searched-out country again"));
    // Five of the Black Library planned "two hours exploring the Ashen Ruins" all session 1070,
    // a ruin searched out, told only "not offered here": its lens copying and lamp delving unnamed.
    // Still told only the lamp's recipe id, Seraphine Voss (exploring 25, carrying its needle and
    // lens) and four companions waited 40 times at the Ashen Ruins in session 1080: what it lacks.
    let ruin = if RUIN_KINDS.contains(&world.places[&c.place].kind.as_str()) && !hidden_at(&c.place) {
        let by = |f: fn(&crate::content::ItemDef) -> bool, what: &str| content.recipes.iter().filter(|(_, r)| r.outputs.keys().any(|o| content.items.get(o).is_some_and(f))).min_by_key(|(_, r)| r.min_skill).map(|(id, r)| {
            let held = c.inventory.iter().any(|(i, n)| *n > 0 && content.items.get(i).is_some_and(f));
            let lack: Vec<String> = r.inputs.iter().filter_map(|(i, n)| { let h = c.inventory.get(i).copied().unwrap_or(0); (h < *n).then(|| format!("{} {}", n - h, content.item_name(i))) }).collect();
            let terms = if held { "you carry one".to_string() } else if lack.is_empty() { "you carry all it takes".to_string() } else { format!("you lack {}", lack.join(", ")) };
            format!("{what} ({id}, {} {}: {terms})", r.skill, r.min_skill)
        });
        let ways: Vec<String> = [by(|d| d.reads_ruins > 0, "a copying cradle or surveyor's lamp and parchment carried copy its old writing"), by(|d| d.delves > 0, "a surveyor's lamp carried finds galleries below")].into_iter().flatten().collect();
        if ways.is_empty() { String::new() } else { format!(", but {} (copying takes no food)", ways.join(", and ")) }
    } else { String::new() };
    // Told food first and "searched out" last, Adanneon fetched bread Stair-Rime Barrow six times and
    // the Black Library walked Athenaeum-Ashen Ruins for a "two-hour search" all session 1101.
    let mut out = if hidden_at(&c.place) { "it is".to_string() } else { format!("{} is searched out: nothing is left to find here, however long one searches{ruin}; elsewhere exploring is", world.places[&c.place].name) };
    // Told only of where he stood, Bennet walked Stair-Rime Barrow 15 times in session 1206 for a
    // goal to "explore the Rime Barrow", learning it was searched out only on arrival each time.
    let aims = c.mind.goals.iter().map(|g| g.text.as_str()).chain([c.mind.plan.as_str()]).collect::<Vec<_>>().join(" ").to_lowercase();
    let mut named: Vec<&str> = world.places.iter().filter(|(p, pl)| **p != c.place && world.knows_way(&c.id, p) && aims.contains(pl.name.to_lowercase().trim_start_matches("the ")) && !hidden_at(p)).map(|(_, pl)| pl.name.as_str()).collect();
    named.sort();
    if !named.is_empty() {
        out = format!("searched out, so going there to search finds nothing: {}; {out}", named.join(", "));
    }
    let terms = if world.has_needs(c) { format!("with {SUPPLIES} food in your pack (you carry {food})") } else { "with no food, the dead needing none,".into() };
    (offered, format!("{out} offered {terms} where something is still hidden; {}{lantern}", if hidden.is_empty() { format!("the country you know is charted{ridge}") } else { format!("still hidden near you: {hidden}") }))
}

/// A dark ruin searched out where a surveyor's lamp carried finds galleries below: Seraphine Voss
/// wanted to read old writing and fix bearings in the dark ruins at once (session 1030), when
/// every relic was found, every ruin charted and exploring chosen 3 times in 20 sessions.
pub fn delvable(world: &World, content: &Content, c: &Character, pid: &str) -> u32 {
    if finds_left(world, content, pid) > 0 || !RUIN_KINDS.contains(&world.places[pid].kind.as_str()) {
        return 0;
    }
    c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(i, _)| content.items.get(i)).map(|d| d.delves).max().unwrap_or(0)
}

/// A sunken cargo stripped for good, which a salvage cradle can lift again.
pub fn salvageable(r: &Resource) -> bool {
    !r.found && r.building.is_none() && r.def.regen_per_day == 0.0 && r.def.stock < 1.0 && r.def.skill == "seafaring"
}

/// Finds still hidden in the country around a place.
pub fn finds_left(world: &World, content: &Content, pid: &str) -> u32 {
    let p = &world.places[pid];
    p.finds.unwrap_or_else(|| content.explore.finds.get(&p.kind).copied().unwrap_or(0))
}

/// Searched-out country opens again, slowly: each dawn one charted place of a kind that hides
/// finds gets one back. By session 1227 all 74 places lay charted, and Ilyra walked to
/// searched-out Wolf Gully eight times for a promised search, posting "if anyone knows an
/// unexplored nearby site".
pub fn reopen_ground(world: &mut World, content: &Content, log: &mut Log) {
    use rand::seq::SliceRandom;
    let spent: Vec<String> = world.places.iter().filter(|(p, q)| !q.hidden && content.explore.finds.contains_key(&q.kind) && finds_left(world, content, p) == 0).map(|(p, _)| p.clone()).collect();
    // Ground someone means to search opens first: 36 dawns (sessions 1225-1236) opened 36 places
    // at random and never Wolf Gully, while four of the Library walked there and back some 25 times
    // for an outing their goals and plans named.
    let named = |p: &String| {
        let n = world.place_name(p).to_lowercase();
        world.characters.values().any(|c| c.alive && (c.mind.plan.to_lowercase().contains(&n) || c.mind.goals.iter().any(|g| g.text.to_lowercase().contains(&n))))
    };
    let wanted: Vec<String> = spent.iter().filter(|p| named(p)).cloned().collect();
    let Some(p) = (if wanted.is_empty() { &spent } else { &wanted }).choose(&mut rand::thread_rng()).cloned() else { return };
    world.places.get_mut(&p).unwrap().finds = Some(1);
    log.push(world.tick, "reopened", Some(&p), &[], format!("A slip of earth, a fallen tree or a flood opens new ground around {}: something is hidden there again for whoever explores.", world.place_name(&p)));
}

/// Country searched out where a dowsing rod carried still finds a vein: its kind holds one and
/// the last found there is dug out. Miners stood idle at spent seams with no find left to make.
pub fn dowsable(world: &World, content: &Content, c: &Character, pid: &str) -> bool {
    let p = &world.places[pid];
    finds_left(world, content, pid) == 0
        && c.inventory.iter().any(|(i, n)| *n > 0 && content.items.get(i).is_some_and(|d| d.dowses))
        && content.explore.veins.iter().any(|v| v.kinds.contains(&p.kind))
        && !p.resources.iter().any(|r| r.found && r.def.stock >= 1.0)
}

/// One find spent from the country around `here`: a shorter road first (once
/// a place), else a vein its kind can hold or a cache left on the ground.
pub(super) fn find(world: &mut World, content: &Content, here: &str, cid: &str, me: &str, lvl: u32) -> String {
    let e = &content.explore;
    // Country searched out still hides its relic: then it is the only find.
    let sure = finds_left(world, content, here) == 0;
    if let Some(r) = untold_relic(world, content, here).filter(|r| r.min_skill <= lvl && (sure || rand::thread_rng().gen_bool(0.5))) {
        world.relics_found.insert(r.item.clone());
        let c = world.characters.get_mut(cid).unwrap();
        bag_add(&mut c.inventory, &r.item, 1);
        c.reputation += 5;
        return format!("{me} finds {} near {}, as the tales told: {}. There is no other like it.", content.item_name(&r.item), world.place_name(here), r.tale);
    }
    if !world.places[here].found_road {
        let known = world.roads_from(here);
        let far = world.distances(here, cid);
        let best = world.places.iter()
            .filter(|(p, q)| *p != here && !q.hidden && !known.contains(p))
            .filter_map(|(p, _)| {
                let hours = *far.get(p)?;
                let direct = world.road_hours(here, p);
                (direct as f32 <= hours as f32 * e.shortcut).then(|| (hours - direct, direct, p.clone()))
            })
            .max_by_key(|x| x.0);
        if let Some((saved, direct, to)) = best {
            world.routes.push((here.to_string(), to.clone()));
            world.places.get_mut(here).unwrap().found_road = true;
            return format!("{me} finds a straighter way from {} to {}: {direct}h, {saved}h shorter than any road before.", world.place_name(here), world.place_name(&to));
        }
    }
    use rand::seq::SliceRandom;
    let mut rng = rand::thread_rng();
    let place = &world.places[here];
    let veins: Vec<&crate::content::VeinDef> = e.veins.iter().filter(|v| v.kinds.contains(&place.kind) && v.min_skill <= lvl && !place.resources.iter().any(|r| r.found && r.def.stock >= 1.0)).collect();
    // Searched out, only a dowsing rod finds more, and only a vein.
    let caches: Vec<&crate::content::CacheDef> = e.caches.iter().filter(|c| c.min_skill <= lvl && !sure).collect();
    if let Some(v) = veins.choose(&mut rng).filter(|_| caches.is_empty() || rng.gen_bool(0.5)) {
        let def = crate::content::ResourceDef { item: v.item.clone(), stock: v.stock, max: v.stock, regen_per_day: 0.0, hours_per_unit: v.hours_per_unit, skill: v.skill.clone(), source: v.source.clone(), held: false, tool: false };
        world.places.get_mut(here).unwrap().resources.push(Resource { def, building: None, found: true, used: 0, sown: 0 });
        return format!("{me} finds {} {} in the country around {}: anyone may dig it out, and it does not grow back.", v.stock, content.item_name(&v.item), world.place_name(here));
    }
    let Some(c) = caches.choose(&mut rng) else { return format!("{me} charts the country around {}.", world.place_name(here)) };
    let ground = &mut world.places.get_mut(here).unwrap().ground;
    for (k, n) in &c.bag {
        bag_add(ground, k, *n);
    }
    format!("{me} finds {} near {}: {}, left lying for the taking.", c.text, world.place_name(here), bag_text_coins(content, &c.bag))
}

pub(super) fn in_enemy_home(world: &World, c: &Character) -> bool {
    world.factions.iter().any(|(fid, f)| f.home == c.place && world.is_hostile(fid, &c.faction))
}

pub fn can_command(world: &World, c: &Character) -> bool {
    world.creatures.iter().any(|m| commands(world, c, m))
}

/// A minion obeys whoever raised or hired it while they live; a leader or necromancer
/// commands the rest of the faction's. Severine and Ysolde turned the same two skeletons
/// between holding a road and gathering bones every hour for a day (lab).
/// Skeletons that wandered to Tidewood would be no one's: the dead stay near their house.
/// Home and the faction's shrines anchor them: an outpost is how a house of the dead grows.
/// Only the minions that would take the order count (of `kind`, or all one commands): Bennet's two
/// hired hands were refused the Fir Windthrow's plank 5 times in session 2140, 14h away, by the
/// Library's skeletons' 5h leash, while one of the two already gathered there.
pub(super) fn beyond_leash(world: &World, content: &Content, c: &Character, kind: &str, to: &str) -> Result<(), String> {
    let Some(home) = world.factions.get(&c.faction).map(|f| f.home.clone()) else { return Ok(()) };
    let leashes: Vec<u64> = world.creatures.iter().filter(|m| commands(world, c, m) && (kind.is_empty() || m.kind == kind)).map(|m| world.creature_kinds.get(&m.kind).map_or(0, |k| k.leash)).collect();
    if leashes.contains(&0) {
        return Ok(());
    }
    let anchors: Vec<String> = std::iter::once(home)
        .chain(world.places.iter().filter(|(_, p)| p.buildings.iter().any(|b| b.faction.as_deref() == Some(&c.faction) && content.buildings.get(&b.kind).is_some_and(|d| d.anchor))).map(|(pid, _)| pid.clone()))
        .collect();
    let far = anchors.iter().map(|a| world.route(a, to, &c.faction).map_or(0, |(h, _)| h)).min().unwrap_or(0);
    if let Some(leash) = leashes.into_iter().max().filter(|l| far > *l) {
        let from: Vec<String> = anchors.iter().map(|a| world.place_name(a)).collect();
        let reach: Vec<&str> = content.buildings.values().filter(|d| d.anchor).map(|d| d.name.as_str()).collect();
        let nearer = if reach.is_empty() { String::new() } else { format!(" (a {} of yours nearer would reach it)", reach.join(" or ")) };
        return Err(format!("your minions go at most {leash}h from {}; {} is {far}h away{nearer}", from.join(" or "), world.place_name(to)));
    }
    Ok(())
}

/// What `c`'s minions could gather that their people's stockpile lacks, nearest first, within their leash.
/// What the store lacks that `c`'s minions (of `kind`, when one is named) could gather within reach.
/// Aki's quarrymen were told the store lacked flax, honeycomb and fish, which only his sellswords
/// could gather, and he sent the quarrymen for honeycomb next (session 1329).
pub(super) fn minion_wants(world: &World, content: &Content, c: &Character, kind: &str) -> Vec<String> {
    let all = |kind: &str| world.creatures.iter().filter(|m| commands(world, c, m) && (kind.is_empty() || m.kind == kind)).collect::<Vec<&Creature>>();
    let mine = Some(all(kind)).filter(|v| !v.is_empty()).unwrap_or_else(|| all(""));
    let lk = if mine.first().is_some_and(|m| m.kind == kind) { kind } else { "" };
    let hours = world.distances(&c.place, &c.id);
    let mut found: BTreeSet<(std::cmp::Reverse<u32>, u64, String, &str)> = BTreeSet::new();
    // Adanneon sent hands after stone 13 times in sessions 1690-1695, the option saying "your stores
    // lack stone" while the Brotherhood's voice wanted less of it and the order was refused each time:
    // name only what the voice lets them gather (its less and its hold met stop them within the hour).
    // Aurelia and Vittoria were told "your stores lack stone" and refused 4 times in session 1772 as
    // half the people's hands already gathered it: nor what the half-of-hands rule in command refuses.
    let hand = |m: &Creature| world.creature_kinds.get(&m.kind).is_some_and(|k| k.gathers.is_some() && k.gather_rate > 0.0);
    let crowded = |f: &crate::state::Faction, item: &str| {
        let free = |m: &&&Creature| !matches!(&m.order, Order::Gather { item: i, mend: false, .. } if i == item);
        if f.produce.get(item).is_some_and(|w| *w > 0) || !mine.iter().filter(free).all(|m| hand(m)) {
            return false;
        }
        let hands = world.creatures.iter().filter(|m| m.faction.as_deref() == Some(c.faction.as_str()) && hand(m));
        let (n, on) = hands.fold((0usize, 0usize), |(a, o), m| (a + 1, o + matches!(&m.order, Order::Gather { item: i, .. } if i == item) as usize));
        on >= n.div_ceil(2)
    };
    // Nor what one's own minions fetch already: Vaelith's one guard gathered stone at the Ashen Ruins
    // while the option said "your stores lack stone at The Ashen Ruins", and he restated it 4 times,
    // Mikey, Corvin, Velora and Aurelia theirs too: 28 of 99 failures in session 2096.
    let fetched: BTreeSet<&str> = world.creatures.iter().filter(|m| commands(world, c, m)).filter_map(|m| match &m.order { Order::Gather { item, mend: false, .. } => Some(item.as_str()), _ => None }).collect();
    let wanted =|f: &crate::state::Faction, item: &str| {
        let held = f.stockpile.get(item).copied().unwrap_or(0);
        !fetched.contains(item) && held < crate::creatures::STOCK_ENOUGH && !f.produce.get(item).is_some_and(|w| *w < 0) && !f.hold.get(item).is_some_and(|n| held >= *n) && !crowded(f, item)
    };
    // The Pact's store asked for 37 healing salve in vain while its hands were offered only the
    // nearest berries, wheat and fish; herbs grew 3h off and nobody sent them (session 1800). What
    // the store wants most, or a gathered good its making takes, goes first.
    let mut asked: BTreeMap<&str, u32> = BTreeMap::new();
    if let Some(f) = world.factions.get(&c.faction) {
        for (k, n) in crate::economy::wants(world, &c.faction) {
            let Some(short) = n.checked_sub(f.stockpile.get(&k).copied().unwrap_or(0)).filter(|s| *s > 0) else { continue };
            let made = content.recipes.values().filter(|r| r.outputs.contains_key(&k));
            for i in made.flat_map(|r| r.inputs.keys()).chain([&k]).filter_map(|i| content.items.get_key_value(i).map(|(i, _)| i.as_str())) {
                let e = asked.entry(i).or_default();
                *e = (*e).max(short);
            }
        }
    }
    for (pid, p) in &world.places {
        let Some(h) = hours.get(pid).copied().or((*pid == c.place).then_some(0)) else { continue };
        // Nor another people's held land: Stellari's hands were offered Ashford's saw-pit plank, theirs and their allies' alone (wake 2038).
        for r in p.resources.iter().filter(|r| r.def.stock >= 1.0 && held_from(world, c, pid, r).is_none() && world.factions.get(&c.faction).is_some_and(|f| wanted(f, &r.def.item))) {
            if mine.iter().any(|m| world.creature_kinds.get(&m.kind).is_none_or(|k| k.can_gather(&r.def.skill))) && beyond_leash(world, content, c, lk, pid).is_ok() {
                let short = asked.get(r.def.item.as_str()).copied().unwrap_or(0);
                found.insert((std::cmp::Reverse(short), h as u64, format!("{} at {} [{pid}]", r.def.item, p.name), r.def.item.as_str()));
            }
        }
    }
    let mut seen = BTreeSet::new();
    found.into_iter().filter(|(.., i)| seen.insert(*i)).map(|(_, _, s, _)| s).take(4).collect()
}

pub(crate) fn commands(world: &World, c: &Character, m: &Creature) -> bool {
    if m.faction.as_deref() != Some(&c.faction) {
        return false;
    }
    match m.owner.as_deref().filter(|o| world.characters.get(*o).is_some_and(|x| x.alive)) {
        Some(o) => o == c.id,
        // The Pact's council-hired sellswords were set idle by Corvin, its one necromancer, from
        // afar before he fell on Jaquki; Ted and Mikey beside them could not put them back (session 1002).
        // The Brotherhood's council voted to hold Bloodbriar's roads with its four sellswords at
        // the Swarm-Elm, but no brother led or raised the dead, and the Swarm-Elm is 14h from the
        // Stair: no one could send them (0 raids in 20 sessions, session 1361). A people with no
        // leader is answered by any of its folk.
        None => c.leader || skill_level(c, "necromancy") >= 1 || m.place == c.place || !world.characters.values().any(|x| x.alive && x.leader && x.faction == c.faction),
    }
}

/// What `c` reads with the masked here shown as they go: their guise's name for the real one,
/// their alias for the real id (whole words only: corvin is not corvin_).
pub fn veil(world: &World, c: &Character, text: &str) -> String {
    let mut out = text.to_string();
    for o in world.characters.values().filter(|o| o.place == c.place) {
        let Some(g) = world.masked(c, o) else { continue };
        out = out.replace(&o.name, &g.name);
        let mut s = String::new();
        let mut word = String::new();
        for ch in out.chars().chain(std::iter::once(' ')) {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                word.push(ch);
                continue;
            }
            s += if word == o.id { &g.alias } else { &word };
            word.clear();
            s.push(ch);
        }
        s.pop();
        out = s;
    }
    out
}

/// Caught in the act, a mask is torn off: "; the mask comes off: it is Velora Goldsmile".
pub(super) fn unmask(world: &mut World, cid: &str) -> String {
    let c = world.characters.get_mut(cid).unwrap();
    if c.guise.take().is_some_and(|g| world.tick < g.until) { format!("; the mask comes off: it is {}", c.name) } else { String::new() }
}

/// Hours a mask is worn.
pub const GUISE_HOURS: u64 = 8;

/// Where people talk: an inn or a crossroads. Rumours and gossip go round there.
pub fn talk_place(world: &World, place: &str) -> bool {
    let p = &world.places[place];
    p.kind == "crossroads" || p.buildings.iter().any(|b| b.kind == "inn")
}

/// Documents naming someone living's deed that one has at hand: carried, or in one's people's
/// store while at home (the game master's papers were put in stores, never read out), or in one's
/// own house here: Cain's tally lay in Raivo's house at Ashford from session 2407, never at hand.
pub fn proofs_at_hand<'a>(world: &World, content: &'a Content, c: &Character) -> Vec<(&'a str, &'a crate::content::Proof)> {
    let store = world.factions.get(&c.faction).filter(|f| f.home == c.place).map(|f| &f.stockpile);
    let own = own_goods(world, c);
    let mut out: Vec<(&str, &crate::content::Proof)> = content.items.iter()
        .filter(|(k, _)| own.get(*k).is_some_and(|n| *n > 0) || store.is_some_and(|s| s.get(*k).is_some_and(|n| *n > 0)))
        .filter_map(|(k, d)| d.proof.as_ref().filter(|p| p.against != c.id && world.characters.get(&p.against).is_some_and(|t| t.alive)).map(|p| (k.as_str(), p)))
        .collect();
    out.truncate(2);
    out
}

/// Where a document may be proclaimed: a people's home, an inn or a crossroads.
pub(super) fn proclaim_place(world: &World, place: &str) -> bool {
    talk_place(world, place) || world.factions.values().any(|f| f.home == place)
}

/// One notice a day: boards were a quarter of all decisions.
pub(super) fn posted_today(world: &World, cid: &str) -> bool {
    world.places.values().flat_map(|p| &p.notices).any(|n| n.hand() == cid && world.tick < n.tick + 24)
}

/// Writing under another living person's name spends a counterfeit seal: (seal, their id).
pub(super) fn forged_hand(world: &World, content: &Content, cid: &str, under: &str) -> Result<Option<(String, String)>, String> {
    if under.is_empty() || under == cid {
        return Ok(None);
    }
    let seal = world.characters[cid].inventory.iter().find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.forges)).map(|(k, _)| k.clone());
    let seal = seal.ok_or("writing in another's name wants a counterfeit seal (cut_false_seal, forgery 0)")?;
    let name = world.characters.get(under).map(|o| o.name.clone()).unwrap_or_default();
    let o = world.characters.values().find(|o| o.alive && o.id != cid && (o.id == under || o.name == name)).ok_or(format!("nobody living called {under} to write as"))?;
    Ok(Some((seal, o.id.clone())))
}

/// As much of `items` as `purse` pays for, the dearest cut first; None when it pays for none.
/// "That costs N coins and you have M" was the most failed buy of sessions 1125-1191 (482 times:
/// Bob asked 31c of the caravan with 27, Handyman Pete 30c of stalls with 6): one buys what one can.
pub(super) fn within_purse(items: &Bag, price: impl Fn(&str) -> u32, purse: u32) -> Option<Bag> {
    let mut items = items.clone();
    loop {
        let cost: u32 = items.iter().map(|(k, n)| price(k) * n).sum();
        if cost <= purse {
            return Some(items).filter(|b| b.values().any(|n| *n > 0));
        }
        let k = items.keys().max_by_key(|k| price(k)).cloned()?;
        let rest = cost - price(&k) * items[&k];
        match purse.checked_sub(rest).map(|left| left / price(&k).max(1)).filter(|n| *n > 0) {
            Some(n) => { items.insert(k, n); }
            None => { items.remove(&k); }
        }
    }
}

/// The false coin a buyer's pack pays of a cost before real coins (the Brotherhood's proposal, session 608),
/// the biggest faces first and none past the cost, and the coins it passes for.
pub(super) fn false_coins(content: &Content, c: &Character, cost: u32) -> (Bag, u32) {
    let mut left = cost;
    let mut fake = Bag::new();
    let mut kinds: Vec<(&String, u32, u32)> = c.inventory.iter()
        .filter_map(|(k, n)| content.items.get(k).filter(|d| d.false_coin).map(|d| (k, *n, d.face.max(1)))).collect();
    kinds.sort_by_key(|(_, _, f)| std::cmp::Reverse(*f));
    for &(k, n, f) in &kinds {
        let m = n.min(left / f);
        if m > 0 {
            fake.insert(k.clone(), m);
            left -= m * f;
        }
    }
    // The purse counts a bill's whole face, so where real coin cannot make up the rest, one more
    // piece pays it with no change: Vaelith, 0 coins and a bill of 50, bought 3c of parchment and
    // her purse wrapped to 4294967287 (session 1410).
    if left > c.coins && cost != u32::MAX {
        if let Some(&(k, _, _)) = kinds.iter().rev().find(|(k, n, f)| *f >= left && fake.get(*k).copied().unwrap_or(0) < *n) {
            *fake.entry(k.clone()).or_default() += 1;
            left = 0;
        }
    }
    (fake, cost - left)
}

/// A seller awake here whose investigation beats the payer's forgery by 10 rings false coin and
/// will not sell; the caravan's assayer sees as investigation 20. Spending it hands the pieces over.
pub(super) fn pass_false_coins(world: &mut World, cid: &str, seller: Option<&str>, (fake, n): &(Bag, u32), log: &mut Log) -> Result<u32, String> {
    let n = *n;
    if n == 0 {
        return Ok(0);
    }
    let c = &world.characters[cid];
    let (here, me, forgery) = (c.place.clone(), c.name.clone(), skill_level(c, "forgery"));
    let eye = seller.map_or(20, |o| world.characters.get(o).filter(|o| !o.asleep && o.place == here).map_or(0, |o| skill_level(o, "investigation")));
    let who = seller.map_or("the caravan's assayer".to_string(), |o| world.char_name(o));
    if eye > forgery + 10 {
        let hour = hour_of(world.tick);
        if let Some(o) = seller.and_then(|o| world.characters.get_mut(o)) {
            o.mind.today.push_back(format!("{hour:02}:00 {me} tried to pay you in false coin; you rang it and refused."));
        }
        log.push(world.tick, "market", Some(&here), &[cid], format!("{who} rings {me}'s coin on the counter: false, and says so for all to hear."));
        return Err(format!("{who} rang your false coin and will not sell (their eye beats your forgery {forgery} by more than 10): leave the false pieces in a stash or store to pay in real coin, or pass them where eyes are duller"));
    }
    let buyer = world.characters.get_mut(cid).unwrap();
    char_take(buyer, fake);
    if let Some(o) = seller.and_then(|o| world.characters.get_mut(o)) {
        char_give(o, fake);
    }
    Ok(n)
}

/// Food an exploring trip eats.
pub(super) const SUPPLIES: u32 = 3;

/// Food an explorer carries for the road, raw catch included: Roadman George (exploring 26)
/// walked to the Kings' Barrow, where wake 878 hid the Low-Water Town, with fish in his pack and
/// was not offered explore, as raw fish did not count; none explored in 20 sessions (881).
pub(super) fn road_supplies(content: &Content, c: &Character) -> Vec<(String, u32)> {
    let food = |k: &str| content.items.get(k).is_some_and(|i| i.kind == "food" || i.kind == "raw_food");
    c.inventory.iter().filter(|(k, n)| **n > 0 && food(k)).map(|(k, n)| (k.clone(), *n)).collect()
}

/// Whether one may set out exploring: 3 food for the road, or none for the dead, who never eat.
/// Ilyra (undead, exploring 22 of the 25 her goal wanted) stood at the Ashen Ruins with a find
/// still hidden and was told "not offered (you carry 0)"; Bennet asked the Stair's stores for
/// "food" he could not eat and walked the Rime Barrow road 8 times (session 1194).
/// At home the people's store feeds the road too: Alban stood at the Stair's harbour with a
/// fishing skiff and an empty pack while the store held 113 fish, was never offered the sea, and
/// sold the skiff; nine skiffs were made and all sold (session 1468).
pub(super) fn road_fed(world: &World, content: &Content, c: &Character) -> bool {
    let stored: u32 = home_store_food(world, content, c).iter().map(|(_, n)| n).sum();
    !world.has_needs(c) || road_supplies(content, c).iter().map(|(_, n)| n).sum::<u32>() + stored >= SUPPLIES
}

/// Food for the road in one's people's store, when one stands at home.
pub(super) fn home_store_food(world: &World, content: &Content, c: &Character) -> Vec<(String, u32)> {
    let food = |k: &str| content.items.get(k).is_some_and(|i| i.kind == "food" || i.kind == "raw_food");
    world.factions.get(&c.faction).filter(|f| f.home == c.place).map_or(vec![], |f| f.stockpile.iter().filter(|(k, n)| **n > 0 && food(k)).map(|(k, n)| (k.clone(), *n)).collect())
}

/// What exploring costs one: "3 food", or nothing for the dead.
pub(super) fn road_cost(world: &World, c: &Character) -> String {
    if world.has_needs(c) { format!("{SUPPLIES} food") } else { "no food: the dead need none".into() }
}
