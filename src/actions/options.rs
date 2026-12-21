//! Options by kind of work: work, build, trade, bands, fights, crime, travel, covert.

use super::*;

/// Gathering and crafting here.
pub(super) fn work_choices(world: &World, content: &Content, c: &Character, out: &mut Vec<Choice>) {
    let place = &world.places[&c.place];
    let usable = usable_bag(world, c);
    // Gathering takes from the fullest source of an item here, so one option per item.
    let mut listed = vec![];
    let mut fullest: Vec<&Resource> = place.resources.iter().filter(|r| r.def.stock >= 1.0).collect();
    fullest.sort_by(|a, b| b.def.stock.total_cmp(&a.def.stock));
    // Seraphine, woodcutting marked down, starved marooned on Black Rock Isle beside 12 driftwood while
    // her day said "craft lash_raft (10 wood)" and never offered the wood (session 2026): a raft's goods stay offered.
    let marooned = world.marooned(&c.id);
    let raft_goods = |item: &str| marooned && content.recipes.values().any(|rc| rc.station.is_none() && rc.inputs.contains_key(item) && rc.outputs.keys().any(|k| content.items.get(k).is_some_and(|d| d.sails)));
    for r in fullest {
        let keeper = r.building.and_then(|id| place.buildings.iter().find(|b| b.id == id));
        // Rufus and Corvin, foraging marked down by their player, were never offered the water beside
        // them, tried "drink_water" as a craft and died of thirst (session 1563): food and drink stay offered.
        let sustains = world.has_needs(c) && content.items.get(&r.def.item).is_some_and(|d| d.hunger > 0 || d.thirst > 0) || raft_goods(&r.def.item);
        if listed.contains(&&r.def.item) || (marked_down(c, &r.def.skill) && !sustains) || keeper.is_some_and(|b| !b.open_to(c) || b.fee_for(c) > c.coins) || held_from(world, c, &c.place, r).is_some() || untooled(content, c, r).is_some() {
            continue;
        }
        // Bennet, undead at the Athenaeum, drew its well's water 5 times in session 921 though the well feeds
        // every craft there; his pack full, parching failed 3 times and the store refused it. At home a drawn
        // source is offered only to one who thirsts and carries none, to fill for the road.
        if world.drawn_at_home(&c.faction, &r.def.item, content) && world.factions[&c.faction].home == c.place && (!world.has_needs(c) || c.inventory.get(&r.def.item).is_some_and(|n| *n > 0)) {
            continue;
        }
        listed.push(&r.def.item);
        // Velora, starving at the Blackthorn by night, tired and unskilled, got 0 boar meat in 2h, so
        // the meat her food hint named was never offered; she cut wood 5 times and died (session 495).
        // A slow source is offered over the fewest hours that yield something.
        let room = gather_room(world, content, c, &r.def.item);
        let Some((h, y)) = (2..=6).map(|h| (h, gather_yield(c, content, r, h, pace(world, content, c)).min(room))).find(|(_, y)| *y > 0) else { continue };
        // Wells and farms carry no source text; name the building instead.
        let from = match keeper {
            Some(b) => format!("{} #{}", content.buildings[&b.kind].name, b.id),
            None => r.def.source.clone(),
        };
        out.push(Choice {
            label: format!(
                "gather {} from {} ({} left, {} in {h}h{}{})",
                content.item_name(&r.def.item), from, r.def.stock.floor(), y, match keeper.map_or(0, |b| b.fee_for(c)) {
                    0 => String::new(),
                    fee => format!("; fee {fee}c"),
                },
                match finds(content, c, &r.def.item, &r.def.skill).map(|(k, _)| content.item_name(k)).collect::<Vec<_>>() {
                    f if f.is_empty() => String::new(),
                    f => format!("; may find {}", f.join(" or ")),
                }
            ),
            template: json!({"verb":"gather","item":r.def.item,"hours":h,"at":r.building}),
            args: "hours 1-6",
        });
    }
    // A workshop town offered Mara 22 recipes in a 39-line list (w1, session 69). Those
    // that touch her pack, best skills, goals or needs get a full line; the rest one line of names.
    // A trade's skills it barely knows go by id: a builder and carpenter had 37 full lines, glazing,
    // painting and pottery among them at nothing (second_hand, Oct 30 2026).
    let top: Vec<&String> = c.professions.iter().filter_map(|p| content.professions.get(p)).flat_map(|d| {
        let best = d.skills.iter().max_by_key(|k| (skill_level(c, k), std::cmp::Reverse(d.skills.iter().position(|x| x == *k))));
        d.skills.iter().filter(move |k| skill_level(c, k) >= 10 || Some(*k) == best)
    }).collect();
    let top = if c.professions.is_empty() { top_skills(c) } else { top };
    let aims = aims_with_whisper(c);
    let mut others = vec![];
    let mut drills = vec![];
    let mut full = vec![];
    // What one's goals, the building sites at home or the home store lack: Ted's saw_planks went
    // unshown beside clay and fireclay while the Stair's palisade wanted 223 plank (Nov 2 2026).
    let lacks = goal_short(world, content, c);
    let home = world.factions.get(&c.faction);
    let site_wants = |k: &str| home.is_some_and(|f| world.places.get(&f.home).is_some_and(|p| p.sites.iter().any(|s| s.needed.contains_key(k))));
    let short = |k: &str| lacks.contains_key(k) || site_wants(k) || home.is_some_and(|f| f.stockpile.get(k).copied().unwrap_or(0) == 0);
    // A trade's first work is shown in its untrained skills too when home has hardly any of it: no
    // one tanned in 14 days, as carpenters saw leatherwork only past 10, while 25 recipes, the
    // Pact's wyrm greataxes among them, wanted leather and the Pact held 1 (session 1582).
    let trade: BTreeSet<&String> = c.professions.iter().filter_map(|p| content.professions.get(p)).flat_map(|d| d.skills.iter()).collect();
    let scarce = |k: &str| lacks.contains_key(k) || site_wants(k) || home.is_some_and(|f| f.stockpile.get(k).copied().unwrap_or(0) < 5);
    let mut leads = 0;
    for (rid, r) in &content.recipes {
        let meets_need = r.outputs.keys().filter_map(|k| content.items.get(k)).any(|d| (c.hunger >= 50.0 && d.kind == "food") || (c.thirst >= 50.0 && d.thirst > 0));
        // As with gathering, what feeds one stays offered under a mark down: Velora and Alban, fishing
        // marked ▼, were told by their hunger "craft hang_stockfish (all at hand here)" with 7 fish
        // in the pack and no such option, and gave the fish to themselves 3 times (session 1744).
        if (marked_down(c, &r.skill) && !meets_need) || !can_craft(world, content, c, rid) || struck(world, c, &format!("craft {rid}")) {
            continue;
        }
        let table;
        let usable = if shared_table(r) { table = rite_bag(world, c, r); &table } else { &usable };
        let max = r.inputs.iter().map(|(k, v)| usable.get(k).copied().unwrap_or(0) / v).min().unwrap_or(5);
        // The yard's drills share a line, those short of arrows or stones too: a drill missing its
        // inputs once left no line at all, and Old Dirty Bastard slept instead (Day 2612).
        if r.drill() {
            let cost = if r.inputs.is_empty() { String::new() } else if max == 0 { format!(" needs {}, none at hand", content.bag_text(&r.inputs)) } else { format!(" takes {}", content.bag_text(&r.inputs)) };
            drills.push(format!("{rid} ({} {}{cost})", r.skill, skill_level(c, &r.skill)));
            continue;
        }
        if max == 0 {
            // A rite whose implement one carries (craft_blocker asks for it) keeps its line short of its
            // goods, saying what is lacking: the Pact's litter drill left the day whenever bread ran
            // short, and Bob, carrying litter and salve at the infirmary with 4 of its 6 bread, talked
            // of "shouldering the litter" with his company for hours instead (session 1689).
            if r.rite.as_ref().is_some_and(|x| x.with.is_some()) {
                // Choosing it while short makes the first lacking good, if it is made of what is at hand
                // here: Will, Nick, Jack and Mikey chose the drill 18 times in 20 sessions short of bread,
                // each told "bake_bread (all at hand here)", and failed each time (session 1698).
                let mut first: Option<(String, u32)> = None;
                let lack: Vec<String> = r.inputs.iter().filter(|(k, v)| usable.get(*k).copied().unwrap_or(0) < **v).map(|(k, v)| {
                    let short = v - usable.get(k).copied().unwrap_or(0);
                    let src = rite_ways(world, content, c, r, k, short);
                    if first.is_none() {
                        first = src.first().filter(|s| s.ends_with("all at hand here)")).and_then(|s| s.strip_prefix("craft ")?.split(' ').next())
                            .and_then(|m| content.recipes.get(m).map(|mr| (m.to_string(), short.div_ceil(mr.outputs.get(k).copied().unwrap_or(1).max(1)))));
                    }
                    format!("{short} more {}{}", content.item_name(k), src.first().map_or(String::new(), |s| format!(" ({s})")))
                }).collect();
                let (then, template) = match &first {
                    Some((m, n)) => (format!(": this makes it first by {m} x{n}"), json!({"verb":"craft","recipe":m,"times":n})),
                    None => (String::new(), json!({"verb":"craft","recipe":rid,"times":1})),
                };
                // Carrying its implement is meaning to work it: ranked with what the plan names.
                full.push(((false, true, true, false, std::cmp::Reverse(r.min_skill)), rid.as_str(), Choice {
                    label: format!("craft {rid}: {} -> {}; you lack {}{then}", content.bag_text(&r.inputs), r.rite.as_ref().unwrap().text(), lack.join(", ")),
                    template,
                    args: "times",
                }));
            }
            continue;
        }
        // Carrying the inputs no longer earns a line: nine full crafts a prompt (session 466)
        // drew people off their trades; the rest are counted below and made by id.
        let first_work = r.min_skill == 0 && !top.contains(&&r.skill) && trade.contains(&r.skill) && r.outputs.keys().any(|k| scarce(k));
        let relevant = r.creature.is_some()
            || r.feast
            || r.rite.is_some()
            || top.contains(&&r.skill)
            || first_work
            || meets_need
            || r.outputs.keys().any(|k| aims.contains(k.as_str()) || aims.contains(&content.item_name(k).to_lowercase()));
        if !relevant {
            others.push(rid.as_str());
            continue;
        }
        let out_text = match &r.creature {
            // A hired hand is no guard: told to gather, it fills the store at twice a sellsword's pace.
            Some(k) => match world.creature_kinds.get(k) {
                Some(d) if d.strength < 6 => format!("a {} (strength {}; command to gather for your store{})", d.name, d.strength, keep_text(world, content, k)),
                d => format!("a {k} (strength {}; command to guard home and store{}{})", d.map_or(3, |d| d.strength), d.filter(|d| d.watch > 0).map_or(String::new(), |d| format!(", thief detection {} vs usual 25", d.watch)), keep_text(world, content, k)),
            },
            None if r.feast && r.drunk > 0 => format!("a carouse for the {} others here: they {}eat and drink their fill, trust you and each other more, and sleep it off {}h while you stay sober{}", present(world, &c.id).len(), if r.admission > 0 { format!("pay you {} coins each at the door, ", (r.admission as f64 * sway(world, content, &c.place)).round()) } else { String::new() }, r.drunk, if r.loosens > 0 { format!("; for {}h after, prying into them hardly fails", r.loosens) } else { String::new() }),
            // The Library's open reading loosens tongues, its whole worth, and the label never said so,
            // nor that its own folk were most of the room (uptake wake 2187).
            None if r.feast => format!("a feast for the {} others here{}: they {}eat and drink their fill and trust you more{}{}", present(world, &c.id).len(),
                match present(world, &c.id).iter().filter(|o| o.faction != c.faction).count() { n if r.loosens > 0 => format!(", {n} of other peoples"), _ => String::new() },
                if r.admission > 0 { format!("pay you {} coins each at the door, ", (r.admission as f64 * sway(world, content, &c.place)).round()) } else { String::new() }, if r.boons.is_empty() { String::new() } else { format!(", then: {}", crate::content::boons_text(&r.boons)) },
                if r.loosens > 0 { format!("; for {}h after, prying into them hardly fails", r.loosens) } else { String::new() }) + &r.rite.as_ref().map_or(String::new(), |x| format!("; and {}", x.text())),
            None if r.rite.as_ref().is_some_and(|x| x.lull > 0) => {
                let (own, others): (Vec<&Character>, Vec<&Character>) = lulled(world, &c.id).into_iter().partition(|o| o.faction == c.faction);
                let names = |v: &[&Character]| v.iter().map(|o| world.char_name(&o.id)).collect::<Vec<_>>().join(", ");
                let who = match (own.is_empty(), others.is_empty()) {
                    (true, true) => "no one awake here now".to_string(),
                    (true, false) => format!("now: {}", names(&others)),
                    (false, true) => format!("now only your own people: {}", names(&own)),
                    (false, false) => format!("now: {}, and your own {}", names(&others), names(&own)),
                };
                format!("{} ({who})", r.rite.as_ref().unwrap().text())
            }
            None if r.rite.is_some() => r.rite.as_ref().unwrap().text(),
            None if r.sows => format!("{} to gather here{}", content.bag_text(&r.outputs),
                r.boost.iter().next().filter(|(k, _)| bag_has(&usable_bag(world, c), &Bag::from([((*k).clone(), 1)])))
                    .map_or(String::new(), |(k, m)| format!(", {m} more for 1 {} at hand", content.item_name(k)))),
            None => content.bag_text(&r.outputs),
        };
        // What an item does was a third of a craft line, 11 of them a prompt (1.6k characters, Nov 2
        // 2026): its first clause names it, the whole is told for what the plan or goals name.
        let planned = |k: &str| aims.contains(rid.as_str()) || aims.contains(k) || aims.contains(&content.item_name(k).to_lowercase());
        let at = r.station.as_ref().and_then(|st| world.station_for(c, st, content));
        let hours = (10.0 * r.hours as f32 / at.map_or(1.0, |b| b.power())).round() / 10.0;
        let fee = at.map_or(0, |b| b.fee_for(c));
        let fee = if fee > 0 { format!(", {} fee {fee}c", content.building_name(&at.unwrap().kind)) } else { String::new() };
        // A band's member is told first of what heartens it before the hunt (uptake wake 2259).
        let named = r.outputs.keys().any(|k| planned(k)) || (r.rite.as_ref().is_some_and(|x| x.hearten > 0) && world.band_of(&c.id).is_some());
        // A trade's first work sorted last of what is short (min skill 0) and fell to the ids, so no
        // smith ever twisted a gold ring and goldsmithing stood at 0-1 in all 30 living, its 6
        // recipes unmade, while 72 grave gold lay in stores (session 1630): two lead the lacking.
        let lead = first_work && { leads += 1; leads <= 2 };
        let rank = (!(named || meets_need), !(first_work || r.outputs.keys().any(|k| short(k))), !lead, !(r.creature.is_some() || r.feast || r.rite.is_some()), std::cmp::Reverse(r.min_skill));
        full.push((rank, rid.as_str(), Choice {
            label: format!(
                "craft {rid}: {} -> {} ({hours}h each{fee}, max {})",
                content.bag_text(&r.inputs), out_text + &r.outputs.keys().map(|k| headline(content.item_use(k), planned(k)) + &unwielded(c, content, k)).collect::<String>(), max.min(5)
            ),
            template: json!({"verb":"craft","recipe":rid,"times":1}),
            args: "times",
        }));
    }
    // A trade's every recipe in full ran to 28 lines for Ted and 1.6k characters a prompt (Nov 2 2026):
    // ten in full: what the plan or a need names, then what is lacking, then the hardest work one's hand can do.
    full.sort_by_key(|x| x.0);
    let rest = full.split_off(full.len().min(10));
    let mut rest: Vec<&str> = rest.into_iter().map(|x| x.1).collect();
    rest.sort();
    full.sort_by_key(|x| x.1);
    out.extend(full.into_iter().map(|x| x.2));
    if !rest.is_empty() {
        out.push(Choice {
            label: format!("craft in your trade by its id: {}", rest.join(", ")),
            template: json!({"verb":"craft","recipe":"","times":1}),
            args: "recipe, times",
        });
    }
    if !drills.is_empty() {
        out.push(Choice {
            label: format!("drill 2h, practice only: {}", drills.join(", ")),
            template: json!({"verb":"craft","recipe":"","times":1}),
            args: "recipe, times",
        });
    }
    // Every other recipe by id ran to 1,500 characters for Mordekai (session 466): the night
    // catalog names them, and the day only says that more can be made.
    if !others.is_empty() {
        // Naming six of them, what home lacks first, ended even (craft_ids, session 1967: failed 8.6%
        // vs 8.8%, deeds 45.2% vs 44.7%, 3,029 decisions, 1% longer).
        out.push(Choice {
            label: format!("craft another recipe by its id ({} more possible here)", others.len()),
            template: json!({"verb":"craft","recipe":"","times":1}),
            args: "recipe, times",
        });
    }
}

/// A warning for a building whose yield a place already has as freely: Bloodbriar's well stood
/// beside a spring as good, everyone drew from the spring, and the well fell to ruin unused (chat note 4.1).
/// Not one that works the store's goods too: the wax-house (candles) beside the Athenaeum's apiary, the
/// great maltings (ale) beside any water, were never offered, and Ilyra planned hers two nights in vain (fix wake 2540).
pub fn spare_yield(world: &World, content: &Content, place: &str, kind: &str) -> String {
    let Some((d, r)) = content.buildings.get(kind).filter(|d| d.cures.is_empty()).and_then(|d| Some((d, d.resource.as_ref()?))) else { return String::new() };
    match world.places[place].resources.iter().find(|x| x.def.item == r.item && x.def.regen_per_day >= r.regen_per_day) {
        Some(x) => format!(" - NOTE: {} here already gives {} ({} a day); a {} beside it would stand unused and fall to ruin", if x.def.source.is_empty() { "a source".to_string() } else { x.def.source.clone() }, content.item_name(&r.item), x.def.regen_per_day, d.name),
        None => String::new(),
    }
}

/// Building, upgrading, tearing down and council motions here, and work on sites.
pub(super) fn build_choices(world: &World, content: &Content, c: &Character, out: &mut Vec<Choice>) {
    let cid = c.id.as_str();
    // No builder raises their own, not their people's.
    let mine = set_aside(content, c, "build").is_some().then_some(cid);
    let place = &world.places[&c.place];
    let usable = usable_bag(world, c);
    let hostile_home = in_enemy_home(world, c);
    // The work a people's pass commissioned of one, on their land.
    if let Some(p) = commission(world, c, |p| p.site == 0 && !p.build.is_empty()) {
        let host = world.people_name(&p.by);
        let host = if host.ends_with('s') { format!("{host}'") } else { format!("{host}'s") };
        let purse = if p.purse > 0 { format!("; {} coins wait for its purse", p.purse) } else { String::new() };
        match p.build.strip_prefix('#').and_then(|n| n.parse::<u64>().ok()) {
            Some(id) => if let Some(x) = place.buildings.iter().find(|x| x.id == id) {
                out.push(Choice { label: format!("raise {host} {} #{id} to level {}, as they commissioned, with their stores{purse}", content.building_name(&x.kind), x.level + 1), template: json!({"verb":"upgrade","building":id}), args: "" });
            },
            None => out.push(Choice { label: format!("build the {} {} commissioned, here or elsewhere on their land, with their stores at home{purse}", content.building_name(&p.build), world.people_name(&p.by)), template: json!({"verb":"build","building":p.build}), args: "" }),
        }
    }
    // What the voice (or the council) wished raised at a place of the people's land, to its builders: laid
    // there, or worked on, wherever they stand (the user, Dec 2 2026: not everything at the capital).
    if let Some(f) = world.factions.get(&c.faction).filter(|_| mine.is_none() && !hostile_home) {
        let roads = world.distances(&c.place, cid);
        let goods = if f.wagons.is_empty() { "its goods carried there from your store" } else { "your wagons bring its goods from the store at home" };
        for (kind, at) in f.build.iter().filter_map(|w| match wish_parts(w) { (k, Some(p)) => Some((k, p)), _ => None }) {
            let (Some(d), Some(p)) = (content.buildings.get(kind), world.places.get(at)) else { continue };
            let site = p.sites.iter().find(|s| s.kind == kind && s.upgrade.is_none() && s.faction.as_deref() == Some(c.faction.as_str()));
            let here = at == c.place;
            let Some(h) = (if here { Some(0) } else { roads.get(at).copied() }) else { continue };
            match site {
                // Here, the work on it is offered as any construction's.
                Some(_) if here => {}
                Some(s) => out.push(Choice {
                    label: format!("go to {} ({h}h) to work on the {} #{} your people wish raised there ({:.0}/{:.0} work{})", p.name, d.name, s.id, s.work_done, s.work_needed, if s.needed.is_empty() { String::new() } else { format!("; {goods}") }),
                    template: json!({"verb":"move","to":at}),
                    args: "",
                }),
                None if build_blocker(world, content, c, at, kind).is_some() => {}
                None if here => out.push(Choice {
                    label: format!("lay the foundations of the {} your people wish raised here (free now; {goods} as the work goes)", d.name),
                    template: json!({"verb":"build","building":kind}),
                    args: "",
                }),
                None => out.push(Choice {
                    label: format!("go to {} ({h}h) to lay the {} your people wish raised there (free; {goods})", p.name, d.name),
                    template: json!({"verb":"move","to":at}),
                    args: "",
                }),
            }
        }
    }
    if let Some(p) = commission(world, c, |p| !p.craft.is_empty() && p.done < p.count) {
        let left = p.count - p.done;
        let each = p.purse / left.max(1);
        let why = craft_blocker(world, content, &for_host(c.clone(), &Some(p.by.clone())), &p.craft).map_or(String::new(), |w| format!(" - NOW: {w}"));
        out.push(Choice {
            label: format!("make {} for {} as they commissioned ({left} left), at their stations from their store, into it: {each} coins each to you{why}", p.craft, world.people_name(&p.by)),
            template: json!({"verb":"craft","recipe":p.craft,"times":left.min(5)}),
            args: "times",
        });
    }
    if !hostile_home {
        let top = world.top_paths(content, &c.faction);
        for (bid, b) in &content.buildings {
            let cost = World::priced(content, b, 0, &top);
            let x2 = World::off_note(b, &top);
            // One that would stand unused beside as good a yield was offered with a warning and
            // never built (0 of 1,700 shown, w1 sessions 740-746): it is not offered.
            if bag_has(&usable, &cost) && build_blocker_for(world, content, c, &c.place, bid, mine).is_none() && spare_yield(world, content, &c.place, bid).is_empty() {
                // Session 2 built a second oven right after the first was finished.
                let existing = place.buildings.iter().filter(|x| &x.kind == bid).count();
                let note = if existing > 0 { format!(" - NOTE: {existing} already stand here") } else { String::new() };
                out.push(match mine {
                    Some(me) => Choice {
                        label: format!("build your own {} here ({}{x2}; {} work hours){note}", b.name, content.bag_text(&cost), b.work),
                        template: json!({"verb":"build","building":bid,"owner":me}),
                        args: "",
                    },
                    None => Choice {
                        label: format!("build a {} here ({}{x2}; {} work hours){note}", b.name, content.bag_text(&cost), b.work),
                        template: json!({"verb":"build","building":bid}),
                        args: "owner (you or another member's id, default common)",
                    },
                });
            }
        }
        // Short of materials, a foundation still costs nothing: they come as people work on it.
        let waiting = own_waiting_site(world, c, &c.place).is_some();
        let short: Vec<&str> = content.buildings.iter().filter(|(id, b)| !bag_has(&usable, &World::priced(content, b, 0, &top)) && build_blocker_for(world, content, c, &c.place, id, mine).is_none()).map(|(id, _)| id.as_str()).collect();
        if !short.is_empty() && !waiting {
            // Ted laid a well, a cart shed and a stone pit at full Bloodbriar six times, the option
            // saying only "free now" (sessions 915-954): with no plot free, name what may still go up.
            let full = if world.free_plots(&c.place, content) < 1 { format!("; no plot is free here, only what adds plots or rises over one of yours: {}", short.join(", ")) } else { String::new() };
            // On the dead's own ground the examples are theirs.
            let ground = world.species_grounds.iter().find(|(_, g)| g.contains(&place.kind)).map_or(String::new(), |(s, _)| {
                format!("; only the {s}'s own rise here: {}", content.buildings.iter().filter(|(_, b)| b.species == [s.to_string()]).map(|(id, _)| id.as_str()).collect::<Vec<_>>().join(", "))
            });
            out.push(Choice {
                // Sessions 577-580: Jaquki laid four wells meant for Bloodbriar, at Ashford, Old Barrow and the Red Hand Warcamp.
                label: format!("lay the foundations of a building here at {}, though its materials are not at hand (free now; the work puts them in as they come; it stands where you lay it, so to build elsewhere go there first{ground}{full})", world.place_name(&c.place)),
                template: match mine { Some(me) => json!({"verb":"build","building":"","owner":me}), None => json!({"verb":"build","building":""}) },
                args: if mine.is_some() { "building (id)" } else { "building (id), owner (you or another member's id, default common)" },
            });
        }
        // Alike buildings share one entry, "well #121 #125": with the plan gone every one is offered.
        let mut ups: BTreeMap<&str, u32> = BTreeMap::new();
        for b in place.buildings.iter().filter(|b| b.faction.as_deref() == Some(&c.faction) && content.buildings.get(&b.kind).is_some_and(|d| d.levels() && b.level < d.top_level()) && foreign_ground(world, content, &c.place, &b.kind).is_none() && !stalled_upgrade(world, content, c, b) && no_need(world, content, c, &c.place, &b.kind, b.owner.as_deref(), Some(b)).is_none()) {
            *ups.entry(&content.buildings[&b.kind].name).or_default() += 1;
        }
        if !ups.is_empty() {
            let ups: Vec<String> = ups.iter().map(|(n, k)| if *k > 1 { format!("{n} x{k}") } else { n.to_string() }).collect();
            out.push(Choice {
                label: format!("upgrade here: {}", ups.join(", ")),
                template: json!({"verb":"upgrade","building":0}),
                args: "building (kind, lowest level first)",
            });
        }
    }
    // In session 285 Aki, who laid nothing, tried 4 times to "abandon" a house to put timber into
    // one, and his "house" fell on a finished house: the option names the foundations one laid.
    let laid: Vec<String> = place.sites.iter().filter(|s| s.started_by == c.id).map(|s| format!("{} #{}", content.building_name(&s.kind), s.id)).collect();
    if place.buildings.iter().any(|b| b.faction.as_deref() == Some(&c.faction)) {
        let label = match world.factions.get(&c.faction).map(|f| f.governance.as_str()) {
            _ if world.rules(c) => Some("tear down one of your faction's buildings here (half its cost comes back; frees its plot, but a wall takes its plots with it), or abandon an unfinished foundation by its #id".to_string()),
            Some("despot") => None,
            _ if !laid.is_empty() => Some(format!("abandon an unfinished foundation you laid, its materials lost: {}", laid.join(", "))),
            _ => None,
        };
        if let Some(label) = label {
            out.push(Choice { label, template: json!({"verb":"demolish","building":0}), args: "building (its kind, or a foundation's #id)" });
        }
    }
    // Jaquki's home stayed at Ashford when the Pact moved to Bloodbriar, and one each barred a new
    // one there; no option ever said one may pull down one's own (sessions 580-589).
    if let Some(h) = home_of(world, content, &c.id).filter(|(pid, _)| *pid == c.place && !world.rules(c)).map(|(_, h)| h) {
        out.push(Choice {
            label: format!("pull down your own {} #{} (2h; its coins go into your purse, its goods onto the ground here; then you may make a home elsewhere)", content.building_name(&h.kind), h.id),
            template: json!({"verb":"demolish","building":h.id}),
            args: "building (#id)",
        });
    }
    // Idle buildings are anyone's to pull down: nobody needs them, and their plots and materials go back to use.
    let spare: Vec<String> = place.buildings.iter().filter_map(|b| idle(world, content, &c.place, b).map(|why| format!("{} #{} ({}'s; {why})", content.building_name(&b.kind), b.id, b.faction.as_deref().and_then(|f| world.factions.get(f)).map_or("nobody", |f| f.name.as_str())))).take(4).collect();
    if !spare.is_empty() {
        out.push(Choice {
            label: format!("pull down an idle building here and carry off half its materials (2h; anyone may; its plot is freed; another people's think less of you for it): {}", spare.join(", ")),
            template: json!({"verb":"demolish","building":0}),
            args: "building (#id)",
        });
    }
    // Wear: one's people's buildings here mendable with what is at hand, and who pays for the mending.
    // Bennet, Garrick and Vaelith chose buildings listed "not at hand: bring it" some 45 times in
    // sessions 896-900 and never fetched stone: the rest go to the day's goal lines (view).
    let hour = REPAIR_PER_HOUR * skill_mult(c, "building") * tool_mult(c, content, "building");
    let worn: Vec<(&Building, Bag, bool)> = worn_here(world, content, c).into_iter().filter(|w| w.2).collect();
    if !worn.is_empty() {
        // Alike ones go together: four houses each told their wage and cost made it 669 characters (w1 session 740).
        let mut alike: Vec<(String, Vec<String>)> = Vec::new();
        for (b, need, _) in worn.iter().take(5) {
            let payer = match &b.owner {
                Some(o) if o == cid => "yours".to_string(),
                Some(o) => format!("{} pays {}c/h", world.char_name(o), b.wage),
                None => format!("the treasury pays {}c/h", b.repair_wage()),
            };
            let terms = format!("{payer}; an hour takes {}", content.bag_text(need));
            let kind = content.building_name(&b.kind);
            let one = format!("#{} {:.0}%", b.id, b.condition);
            match alike.iter_mut().find(|(t, ids)| *t == terms && ids[0].starts_with(&format!("{kind} #"))) {
                Some((_, ids)) => ids.push(one),
                None => alike.push((terms, vec![format!("{kind} {one}")])),
            }
        }
        let list: Vec<String> = alike.iter().map(|(t, ids)| format!("{} ({t})", ids.join(", "))).collect();
        out.push(Choice {
            label: format!("repair a building here: {} (an hour mends about {hour:.0} points)", list.join("; ")),
            template: json!({"verb":"repair","building":worn[0].0.id,"hours":2}),
            args: "building (#id), hours 1-6",
        });
    }
    // Broken gear one carries, or that one's trade makes in one's home or store here, mended where what makes it stands.
    let have = usable_bag(world, c);
    let top = top_skills(c);
    let mut stored = 0;
    // The best-known skill's first: Adanneon (seafaring 28) was offered his store's broken boots
    // (leatherwork 2) and broadaxe, never its broken cog (Nov 19 2026).
    let mut broken: Vec<(&str, &RecipeDef, Bag)> = have.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| k.strip_prefix("broken_")).filter_map(|i| content.mend(i, &have).map(|(r, need)| (i, r, need))).collect();
    broken.sort_by(|a, b| skill_level(c, &b.1.skill).cmp(&skill_level(c, &a.1.skill)));
    for (item, r, need) in broken {
        let carried = c.inventory.contains_key(&format!("broken_{item}"));
        // A stored kit that serves as a station (a dummy, a kettle) is mended by whoever drills or works at it:
        // Bob of the Pact tried 8 ways to mend a dummy in session 1158 while 6 broken ones lay in his store.
        let kit = content.items.get(item).is_some_and(|d| d.serves.is_some());
        // Offered with what it takes at hand: in a lab on a local model 13 of 126 failed
        // tries were mends without the hide, linen or dagger it takes.
        if !bag_has(&have, &need) || skill_level(c, &r.skill) < r.min_skill / 2 || !(carried || (top.contains(&&r.skill) || kit) && stored < 2) {
            continue;
        }
        stored += usize::from(!carried);
        let at = r.station.as_ref().map_or(String::new(), |st| match world.station_for(c, st, content) {
            Some(_) => format!(" at the {st} here"),
            None if carries_kit(c, content, st) => format!(" at your carried {st}"),
            None => format!(" at a {st}{}", station_where(world, content, c, st)),
        });
        out.push(Choice {
            label: format!("mend {} broken {} ({}h, {} {}+; takes {}{at})", if carried { "your" } else { "a stored" }, content.item_name(item), r.hours.div_ceil(2).max(1), r.skill, r.min_skill / 2, content.bag_text(&need)),
            template: json!({"verb":"mend","item":item}),
            args: "item",
        });
    }
    // Broken gear one carries, or that one's trade makes in the store here, broken down where it is made.
    let mut parts: Vec<(bool, String)> = have.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| k.strip_prefix("broken_")).filter_map(|item| {
        let (r, _) = scrap_yield(content, item)?;
        let carried = c.inventory.contains_key(&format!("broken_{item}"));
        let fits = (carried || top.contains(&&r.skill)) && r.station.as_ref().is_none_or(|st| world.station_for(c, st, content).is_some());
        fits.then(|| (!carried, item.to_string()))
    }).collect();
    parts.sort();
    if !parts.is_empty() {
        out.push(Choice {
            // Each one's parts ran to 124 characters a prompt for 0.2% of picks (w1 sessions 740-746): its name will do.
            label: format!("break broken gear down for parts (1h): {}", parts.iter().take(3).map(|p| content.item_name(&p.1)).collect::<Vec<_>>().join(", ")),
            template: json!({"verb":"scrap","item":parts[0].1}),
            args: "item",
        });
    }
    let ruler = world.rules(&c);
    // A lone ruler sets the terms of their people's common buildings where they stand.
    let mut mine: Vec<&Building> = world.places.values().flat_map(|p| &p.buildings).filter(|b| b.owner.as_deref() == Some(cid)).collect();
    if ruler {
        mine.extend(place.buildings.iter().filter(|b| b.owner.is_none() && b.faction.as_deref() == Some(c.faction.as_str()) && content.buildings.get(&b.kind).is_some_and(|d| d.station.is_some() || d.resource.is_some())));
    }
    if !mine.is_empty() {
        let list: Vec<String> = mine.iter().take(6).map(|b| format!("{} #{}", content.building_name(&b.kind), b.id)).collect();
        out.push(Choice {
            label: format!("set the terms of a building you hold: {}", list.join(", ")),
            template: json!({"verb":"manage","building":mine[0].id}),
            args: "building, rule (open|people|owner), fee, wage, price",
        });
    }
    // At home goods are one pile with the pack, unpacked and packed by the engine (docs/goods.md): what
    // is left to choose is where one's coins lie (the user, Nov 8 2026: the home's coin stash stays).
    // Raivo, purse empty and worn out, took 100 coins from a home holding none in a replay of session 1296.
    let home_here = home_of(world, content, cid).filter(|(pid, _)| *pid == c.place).map(|(_, h)| (format!("home #{}", h.id), h.stash.get(COINS).copied().unwrap_or(0)));
    let keep = home_here.or_else(|| has_chest(world, content, c).then(|| ("chest".to_string(), c.chest.get(COINS).copied().unwrap_or(0))));
    // `c.coins` here counts the home's coins too (see `choices`): Beard, purse empty, read "you carry
    // 33155 coins, 33155 in it" and tried to put all 33155 away (session 1299, as Jaquki and Garrick).
    let purse = world.characters[cid].coins;
    // Roadman, purse empty and 258 coins in his chest, chose "put coins away" 5 times in session 1515
    // (24 such failures in sessions 1501-1515): offer only the way the coins can go.
    // "you moved N coins the other way" was the first failure of sessions 2425-2444 (16): what went in
    // or out within six hours stays put (deeds.rs), so offer only the way still open.
    let moved = c.mind.stashed.get(COINS).filter(|(t, _)| world.tick < t + 6).map(|(_, putting)| *putting);
    if let Some((word, purse, stored)) = keep.map(|(w, n)| (w, if moved == Some(false) { 0 } else { purse }, if moved == Some(true) { 0 } else { n }))
        .filter(|(_, purse, n)| *n > 0 || *purse > KEEP_COINS) {
        let (label, args) = match (purse, stored) {
            (0, _) => (format!("take coins out of your {word} ({stored} in it; at home they are spent as if carried, so take only what you carry away)"), "take {\"coins\": n}"),
            (_, 0) => (format!("put coins away in your {word} (you carry {purse} coins; at home they are spent as if carried)"), "put {\"coins\": n}"),
            _ => (format!("put coins away in your {word} or take them out (you carry {purse} coins, {stored} in it; at home they are spent as if carried)"), "put {\"coins\": n}, take {\"coins\": n}"),
        };
        out.push(Choice { label, template: json!({"verb":"stash","put":{},"take":{}}), args });
    }
    match home_of(world, content, cid) {
        Some(_) => {}
        None if home_blocker(world, content, c).is_ok() => {
            let empty: Vec<String> = place.buildings.iter().filter(|b| b.owner.is_none() && b.price.is_none() && b.faction.as_deref() == Some(c.faction.as_str()) && content.buildings.get(&b.kind).is_some_and(|d| d.stash > 0)).take(3).map(|b| format!("{} #{}", content.building_name(&b.kind), b.id)).collect();
            if !empty.is_empty() {
                out.push(Choice {
                    label: format!("take an empty home of your people's here as your own (free; one each): keep goods and coins in it that only you open; {}", empty.join(", ")),
                    template: json!({"verb":"acquire","building":0}),
                    args: "building (#id)",
                });
            }
        }
        None => {}
    }
    for b in place.buildings.iter().filter(|b| b.price.is_some() && b.faction.as_deref() == Some(c.faction.as_str()) && b.owner.as_deref() != Some(cid)) {
        let price = b.price.unwrap();
        if c.coins >= price {
            out.push(Choice {
                label: format!("buy the {} #{} for {price} coins ({}): yours to use, keep and charge for", content.building_name(&b.kind), b.id, keeper_terms(world, b)),
                template: json!({"verb":"acquire","building":b.id}),
                args: "",
            });
        }
    }
    // Guards are offered only where they can be hired: an inn at home (chat note 16.1).
    // ...and only while a bed is free: the Brotherhood, told "guards may be hired" with its inn's one
    // bed taken, proposed guards five times in session 795 and was refused each time.
    let hire = |f: &Faction| world.minion_room(&c.faction, content) > 0 && guard_hire(content).is_some_and(|(_, r)| r.station.as_ref().is_none_or(|st| world.station_level(&f.home, st, content) > 0));
    if let Some(f) = world.factions.get(&c.faction).filter(|f| f.governance != "despot" && f.home == c.place) {
        if !f.proposals.iter().any(|p| p.by == cid) {
            let when = if world.rules(c) { "as your people's only living member you decide it at once".to_string() } else { format!("vote at {}", next_council(world)) };
            out.push(Choice {
                // What each motion does is the night's to tell: told here it ran to 1,350 characters
                // for one pick in a hundred (w1 sessions 740-746).
                label: format!("propose a council motion ({when}; treasury {} coins, tax {}, toll {}, laws {} of {LAWS}, aims {} of {AIMS}{})", f.treasury, f.tax, f.toll, f.laws.len(), f.aims.len(), if !hire(f) { "" } else if world.station_level(&f.home, "barracks", content) > 0 { "; guards may be hired, troops mustered (coins: how many)" } else { "; guards may be hired (coins: how many)" }),
                template: json!({"verb":"propose","motion":"","why":""}),
                // Each motion's own fields were spelt out here, 1,300 characters for 2 picks in 1,620 days
                // (w1 sessions 1295-1296); a missing field's failure names it.
                args: "motion (demolish|pay|bounty|guards|tax|toll|terms|sell|law|repeal|aim|creed|war|peace|ally|pact|treaty|break|produce|trade|route|wagon|spy|war_aim|war_plan|expand), why, its own fields beside them: building (#id), to (whom), coins, faction (another people), rule, law (the words of a law, aim or creed; #N first rewrites number N), clauses (of a treaty, peace or alliance)",
            });
        }
    }
    // Withdrawing waits a day, unless the ballots cast run against it: offered at once, proposers took
    // it back within hours, 3 of 5 alliance offers, 4 of 14 wars and 6 of 12 wagon motions against 4
    // of 1,097 aims and sliders in sessions 2106-2310 ("or risk a commitment I no longer want"), and
    // Ashford, whose course asked for allies, never had one answered. A plan to withdraw it still may.
    let plan = c.mind.plan.to_lowercase();
    let meant = plan.contains("withdraw") && (plan.contains("motion") || plan.contains('#'));
    let losing = |p: &Proposal| p.ballots.values().filter(|y| !**y).count() > p.ballots.values().filter(|y| **y).count();
    if let Some(p) = world.factions.get(&c.faction).filter(|f| f.governance != "despot").and_then(|f| f.proposals.iter().find(|p| p.by == cid)).filter(|p| meant || world.tick >= p.tick + 24 || losing(p)) {
        out.push(Choice {
            label: format!("withdraw your motion #{} ({}) before the council votes", p.id, motion_text(world, content, &p.motion)),
            template: json!({"verb":"propose","motion":"withdraw"}),
            args: "",
        });
    }
    // A ruler decides war and peace alone, and answers offers and calls wherever word reaches them.
    if let Some(f) = world.factions.get(&c.faction).filter(|f| f.governance == "despot" && c.leader || world.rules(c)) {
        if f.governance == "despot" && f.home == c.place {
            out.push(Choice {
                label: format!("declare war, offer peace, a treaty or an alliance, open or secret (their council answers), break an alliance or treaty, give or take back a pass (pass, to, or anyone for posted work; rule a building kind or a recipe and how many to commission), {}or set the tax on sales here (now {} in a hundred) or the toll each outsider pays on coming here or past your watch posts (now {}): you decide alone (treasury {} coins)", if hire(f) { "hire guards for home from the treasury, " } else { "" }, f.tax, f.toll, f.treasury),
                template: json!({"verb":"propose","motion":"","faction":"","why":""}),
                args: "motion (war|peace|ally|pact|treaty|break|guards|tax|toll), faction, why; peace, ally, pact (an alliance no other people hears of): coins (paid them from the treasury), ask (coins asked of theirs); treaty, peace, ally: clauses {daily (coins a day paid them: their folk spare our wagons), tribute (a day asked of them: ours spare theirs), days, trade (true), cede, claim (place ids given, asked), goods, wants ({\"<item>\": n} from our store, asked of theirs), terms (promises, words), seal (a notary people), union (true: the two become one people, the smaller folding into the larger)}; guards: coins (how many, 1-10); tax, tithe: coins (in a hundred, 0-50); toll: coins (0-50)",
            });
        }
        for p in f.proposals.iter().filter(|p| matches!(p.motion, Motion::Accept { .. } | Motion::JoinWar { .. } | Motion::Redress { .. } | Motion::Wergild { .. })) {
            out.push(Choice {
                label: format!("answer #{}: {} (accept or refuse)", p.id, motion_text(world, content, &p.motion)),
                template: json!({"verb":"propose","motion":"accept","building":p.id}),
                args: "motion (accept|refuse)",
            });
        }
    }
    if let Some(f) = world.factions.get(&c.faction).filter(|f| f.governance == "despot" && f.home == c.place && c.leader) {
        out.push(Choice {
            label: format!("decree or rewrite a law for your people and land ({} of {LAWS}), strike one off, set or rewrite an aim, a deed first ('hall:forge: why'; {} of {AIMS}; a new one past them drops the oldest), or write your people's creed", f.laws.len(), f.aims.len()),
            template: json!({"verb":"propose","motion":"law","law":""}),
            args: "motion (law|repeal|aim|creed), law (its words, #N first to rewrite law or aim N; the number to strike; or the creed up to 500 characters), why",
        });
    }
    for s in &place.sites {
        let name = content.building_name(&s.kind);
        if !s.needed.is_empty() {
            // A building of one's own takes only what one carries, as `bring` does: Mordekai's
            // ossuary was offered the House's 166 ashlar and nine works failed (session 246).
            let have = cover(content, &site_goods(world, content, c, s), &s.needed).0;
            // Not to one shut out of the store: Velori and Artefici, barred for robbing each other,
            // were offered the store's 3 stone for their reeve's office and failed 3 times (session 1808).
            let mut stored = if own_site(content, s) && have.is_empty() && world.tick >= c.barred { cover(content, &unclaimed(world, content, &c.faction, usable.clone(), &s.needed), &s.needed).0 } else { Bag::new() };
            // Only what the pack has room for: offered 108 plank or 84 stone into full packs, some 20
            // takes for buildings failed "your pack is full" (sessions 2150-2276).
            let mut room = content.room(&c.inventory);
            stored.retain(|k, n| {
                let w = content.items.get(k).map_or(1, |d| d.weight.max(1));
                *n = (*n).min(room / w);
                room -= *n * w;
                *n > 0
            });
            // Nor while others at work on it already use all its goods allow: 67 works failed "Garrick
            // already does all the work on the Great Granary", most of them its builders' (sessions 2213-2232).
            let capped = have.is_empty() && (s.work_done + 0.01 >= s.work_allowed() || site_room(world, content, &c.id, s).0 < 0.5);
            if capped && stored.is_empty() {
                continue;
            }
            // Offered work on Tilda's house that only the stores' plank could feed, she and
            // Hester worked it seven times for nothing (session 465): offer the withdraw itself.
            if capped {
                out.push(Choice {
                    label: format!("take {} from your people's stores for the {name} #{} ({:.0}/{:.0} work done; it still wants {}; no more work until it is carried in)", content.bag_text(&stored), s.id, s.work_done, s.work_needed, content.bag_text(&s.needed)),
                    template: json!({"verb":"withdraw","items":stored}),
                    args: "items {\"<item>\": n}",
                });
                continue;
            }
            let brings = if !have.is_empty() {
                format!("; working puts in your {}", content.bag_text(&have))
            } else if !stored.is_empty() {
                format!("; it is {}'s own, so it takes only what is carried: withdraw {} from your people's stores first", world.char_name(s.owner.as_ref().unwrap()), content.bag_text(&stored))
            } else {
                String::new()
            };
            let paid = purse_text(world, content, s);
            let crew = crew_text(world, c, s.id);
            out.push(Choice {
                label: format!("work on the {name} construction #{} ({:.0}/{:.0} work done{}; it still wants {}{brings}{paid}){crew}", s.id, s.work_done, s.work_needed, site_whose(world, c, s), content.bag_text(&s.needed)),
                template: json!({"verb":"work","site":s.id,"hours":3}),
                args: "hours 1-6",
            });
            continue;
        }
        out.push(Choice {
            label: format!(
                "work on the {} construction ({:.0}/{:.0} work done{}{}){}",
                content.building_name(&s.kind), s.work_done, s.work_needed, site_whose(world, c, s), purse_text(world, content, s), crew_text(world, c, s.id)
            ),
            template: json!({"verb":"work","site":s.id,"hours":3}),
            args: "hours 1-6",
        });
    }
}

/// Talking, giving and trading: with those here, the stockpile, the caravan and stalls; the ground and the board.
pub(super) fn trade_choices(world: &World, content: &Content, c: &Character, out: &mut Vec<Choice>) {
    let cid = c.id.as_str();
    let place = &world.places[&c.place];
    // The rich may pay for a building rather than lay its stones themselves.
    if c.coins >= 100 && !place.sites.is_empty() {
        let sites: Vec<String> = place.sites.iter().map(|s| format!("{} #{}{}{}", content.building_name(&s.kind), s.id, site_whose(world, c, s), if s.purse > 0 { format!(" (purse {})", s.purse) } else { String::new() })).collect();
        out.push(Choice {
            label: format!("put coins in a construction's purse ({})", sites.join(", ")),
            template: json!({"verb":"give","to":format!("#{}", place.sites[0].id),"items":{"coins":0}}),
            args: "to (#site id), items {\"coins\": n}",
        });
    }
    let top = top_skills(c);
    let aims = aims_with_whisper(c);
    let others = present(world, cid);
    // A sleeper hears no talk and answers no offer (Slimey Jaimie and Adanneon were offered trades asleep).
    let mut talkable: Vec<&str> = others.iter().filter(|o| !o.asleep && can_talk(world, c, o)).map(|o| o.id.as_str()).collect();
    talkable.extend(beside(world, cid).into_iter().filter(|o| crate::wyrm::is(o) && crate::wyrm::awake(world, o) && can_talk(world, c, o)).map(|o| o.id.as_str()));
    if !talkable.is_empty() {
        out.push(Choice {
            label: format!("talk with someone here (deals, oaths; your charisma: performing {}): {}", skill_level(c, "performing"), whom(&talkable, others.len())),
            template: json!({"verb":"talk","to":talkable[0],"about":""}),
            args: "to, about",
        });
    }
    // Going with someone named in a plan, goal or whisper, and parting.
    let said = format!("{} {} {}", c.mind.plan, c.mind.goals.iter().map(|g| g.text.as_str()).collect::<Vec<_>>().join(" "), c.whisper.as_ref().map_or("", |w| &w.text)).to_lowercase();
    let said: BTreeSet<&str> = said.split(|ch: char| !ch.is_alphanumeric()).collect();
    let named = |o: &Character| o.name.split_whitespace().map(str::to_lowercase).filter(|w| w.len() >= 4).chain([o.id.trim_end_matches('_').to_string()]).any(|w| said.contains(w.as_str()));
    band_choices(world, content, c, out);
    // Ted switched between Archeon and Nick, who went with Archeon, seven times in 48 hours (lab
    // muster): one in a company is offered only parting, and none who go with oneself.
    // The marooned are offered every friendly sailor here, even one in their own company (Alban, session 1608).
    let marooned = world.marooned(&c.id);
    if world.band_of(&c.id).is_none() && (c.follows.is_empty() || marooned && world.ship_of(&c.follows).is_none()) {
        let mates: Vec<&str> = others.iter().filter(|o| !world.is_hostile(&o.faction, &c.faction) && if marooned { world.ship_of(&o.id).is_some() } else { o.follows != c.id && named(o) }).map(|o| o.id.as_str()).collect();
        if !mates.is_empty() {
            out.push(Choice {
                label: format!("go with someone here as their company: {}", mates.join(", ")),
                template: json!({"verb":"follow","target":""}),
                args: "target",
            });
        }
    } else if world.band_of(&c.id).is_none() && !held(world, c) {
        out.push(Choice {
            label: format!("part from {}'s company (setting off alone parts you too)", world.char_name(&c.follows)),
            template: json!({"verb":"follow","target":""}),
            args: "",
        });
    }
    // Mara and Aki agreed a paid queen-rearing lesson, Severine and Grist the mending
    // rite, through sessions 312-318, and nothing let one teach.
    // Jaquki (performing 29) tried three times to teach Aki (34), and 7 of 29 lessons failed
    // so in session 327, the option naming every pupil and none of their levels.
    // Grouped by what they could learn: the same four skills after each of thirteen names (session 466).
    // One's three best trade skills by level: in trade order Archeon, a weaver at 32, was shown
    // "building 18, glazing 3, painting 0" (session 586).
    let mut best3 = top.clone();
    best3.sort_by_key(|k| std::cmp::Reverse(skill_level(c, k)));
    best3.truncate(3);
    // Seraphine and Adanneon taught Raivo stealing in session 2148, listed as a pupil beside their
    // stealing 66 while his voice lets it fade (22 such failures): a pupil who can learn only some is named with them.
    let (mut pupils, mut first) = (Vec::new(), None);
    for o in others.iter().filter(|o| !o.asleep) {
        let lead: Vec<&str> = best3.iter().filter(|k| skill_level(c, k) > skill_level(o, k) && !marked_down(o, k)).map(|k| k.as_str()).collect();
        if !lead.is_empty() {
            first.get_or_insert(o.id.as_str());
            pupils.push(if lead.len() == best3.len() { o.id.clone() } else { format!("{} ({})", o.id, lead.join(", ")) });
        }
    }
    if let Some(first) = first.filter(|_| done_today(world, c, "teach") < 2) {
        let best: Vec<String> = best3.iter().map(|k| format!("{k} {}", skill_level(c, k))).collect();
        let all = pupils.iter().all(|p| !p.contains(' '));
        out.push(Choice {
            label: format!("teach someone awake here (2h; your {}): {}", best.join(", "), if all { whom(&pupils.iter().map(|p| p.as_str()).collect::<Vec<_>>(), others.len()) } else { pupils.join(", ") }),
            template: json!({"verb":"teach","to":first,"skill":""}),
            args: "to, skill",
        });
    }
    let givable: Vec<&str> = others.iter().map(|o| o.id.as_str()).collect();
    // Velora gave her whole purse, 6,604 coins, into the sleeping wyrm's hoard "for tribute" (chat 406.1,
    // session 1623): its hoard is no store to give to; tribute goes to the circling wyrm itself.
    let stockpile_here = world.factions.iter().find(|(fid, f)| f.home == c.place && (**fid != c.faction || !stored_twice(world, c)) && crate::wyrm::of_people(world, fid).is_none());
    if !givable.is_empty() {
        out.push(Choice {
            // Most failed gives went to someone elsewhere (27 in sessions 172-174): name who is here.
            // Thieves at the Crossroads gave to "brotherhood_of_thieves" 17 times, told "a faction id here"
            // and reading their own (sessions 475-480): name the one whose store this is.
            // What one carries stands under YOU; repeated here it made this the second longest
            // option (357 characters a prompt, session 552).
            // Handyman Pete of the Pact gave 12 stone "into the common store" at Ashford: it was
            // Ashford Folk's, and he hunted for it at Bloodbriar after (session 915): a gift says so.
            // "From your own pack": variant own_pack_gift won (deeds 55.0% vs plain 52.0%, failed 8.8%
            // vs 9.0%, 1% shorter, 3,105 decisions, session 2072), as gifts of stone not carried led failures.
            label: format!("give items or coins from your own pack to someone here ({}{})", whom(&givable, others.len()), stockpile_here.map_or(String::new(), |(fid, f)| format!("; or {fid}: {}{}", stockpile_of(&f.name), if *fid == c.faction { ", coins to treasury" } else { ", gift to them" }))),
            template: json!({"verb":"give","to":"","items":{}}),
            // Away from home, Mordekai gave planks to "house_of_vel" 6 times in 8 (lab, Day 98).
            args: "to, items {\"<item>\": n, \"coins\": n}",
        });
    }
    // Asking goods on credit was picked 0.1% of the times it was shown and no offer was taken in
    // a hundred sessions (w1 640-746), 128 characters a prompt: the day no longer offers it.
    // With it gone no offer was made in w1's last 20 sessions, across peoples or within, while
    // stores overflowed: a trade paid at once is offered beside one who carries what one's goals
    // lack (what others carry is seen, as a need's sources say; what they lack is their own).
    let mut mine = goal_short(world, content, c);
    // Stellari, starving at Ashford, was told "bread: offer Velora Goldsmile a trade for it" with no offer
    // here (bread was no goal's), and bought it of her stall as "has only kilju", 13 such in session 2100:
    // food or drink the alarm names, carried by none of one's own, is wanted as a goal's goods are.
    let needs: [(f32, fn(&crate::content::ItemDef) -> bool); 2] = [(c.hunger, |d| d.kind == "food" || d.kind == "raw_food"), (c.thirst, |d| d.thirst > 0)];
    for (level, fits) in needs.into_iter().filter(|_| world.has_needs(c)) {
        if level >= 60.0 && !c.inventory.keys().any(|k| content.items.get(k).is_some_and(|d| fits(d) && d.kind != "raw_food")) {
            for k in others.iter().flat_map(|o| o.inventory.keys()).filter(|k| content.items.get(*k).is_some_and(fits)) {
                mine.entry(k.clone()).or_insert(1);
            }
        }
    }
    // Seraphine Voss offered to Corvin Thorne four times while he would hear none from her (session 1245): who turned one down stays off it till they will.
    // Kin bid for each other's goods that both their goals lack, the holder putting them into the same
    // works first: 60 offers failed "carries only 0" so in sessions 2048-2068, most of them the Pact's
    // wax candles for its envoys' court. A kinsman's goods his own goals want are not named.
    let deals: Vec<String> = others.iter().filter(|o| !o.asleep && turned_down(world, c, &o.id).is_none()).filter_map(|o| {
        let theirs = if o.faction == c.faction { goal_short(world, content, o) } else { Bag::new() };
        let has: Vec<String> = mine.keys().filter(|k| !theirs.contains_key(*k)).filter_map(|k| o.inventory.get(k).filter(|n| **n > 0).map(|n| format!("{n} {}", content.item_name(k)))).collect();
        (!has.is_empty()).then(|| format!("{} ({})", o.id, has.join(", ")))
    }).collect();
    if !deals.is_empty() {
        out.push(Choice {
            label: format!("offer a trade for what your goals lack, your goods or coins for theirs, settled at once if they agree: {}", deals.join(", ")),
            template: json!({"verb":"offer","to":"","give":{},"want":{}}),
            args: "to, give, want (each {\"<item>\": n, \"coins\": n})",
        });
    }
    // Shown 84 times in sessions 2026-2027 and taken never: it named only a penniless stranger (Ilyra,
    // robbed bare), never what stands behind the debt, while the League, its course to fill its
    // treasury, held a counting house that takes a broken debt from purse, pack and chest.
    let borrowers: Vec<String> = others.iter().filter(|o| !o.asleep && o.faction != c.faction && (o.coins + world.home_coins(o)) * 10 < c.coins).map(|o| format!("{} (pack worth {})", o.id, theft_worth(content, &o.inventory))).collect();
    if c.coins >= 100 && !borrowers.is_empty() {
        let house = if world.collects(&c.id, content) { "unpaid by the hour, your counting house takes it from their purse, pack and chest" } else { "unpaid, only your word claims it, as no counting house of your people's stands" };
        out.push(Choice {
            label: format!("lend coins to someone here at interest, a fifth more is common ({house}): {}", borrowers.join(", ")),
            template: json!({"verb":"lend","to":"","coins":0,"back":0}),
            // "back (all they owe)" came back as the string "all they owe" in all 4 unreadable lends of sessions 1295-1299.
            args: "to, coins, back (coins owed in all), hours 24-336",
        });
    }
    if let Some(f) = world.factions.get(&c.faction) {
        if f.home == c.place {
            let the = if f.name.starts_with("The ") { "" } else { "the " };
            // A full pack or stockpile is said, and what cannot be done is not offered.
            let room = world.stock_capacity(&c.faction, content).saturating_sub(world.stock_held(&c.faction, content));
            let pack = content.room(&c.inventory);
            // "your stockpile" read as a private store: in session 111 Liora put her
            // own winter wheat in it seven times "to keep it from Edda".
            if !c.inventory.is_empty() && room > 0 && !stored_twice(world, c) {
                // What of one's pack its treasury buys (store_buys), the two dearest; the room only when it runs short.
                // Not the gear and road food one keeps in the pack: Garrick was offered 90c for his lockpicks.
                let kept = kept_in_pack(content, c, &Bag::new());
                let mut buys: Vec<(u32, String)> = c.inventory.iter().filter(|(k, _)| f.treasury > 0 && store_buys_kind(content, k) && !world.drawn_at_home(&c.faction, k, content)).filter_map(|(k, n)| {
                    let m = n.saturating_sub(c.drawn.get(k).copied().unwrap_or(0) + kept.get(k).copied().unwrap_or(0)).min(STORE_WANTS.saturating_sub(f.stockpile.get(k).copied().unwrap_or(0)));
                    let p = going_price(world, content, k);
                    (m > 0 && p > 0).then(|| (m * p, format!("{m} {} at {p}c", content.item_name(k))))
                }).collect();
                buys.sort_by_key(|(w, _)| std::cmp::Reverse(*w));
                let buys: Vec<String> = buys.into_iter().take(2).map(|(_, s)| s).collect();
                let buys = if buys.is_empty() { String::new() } else { format!("; its treasury buys {}", buys.join(", ")) };
                let room = if room < 200 { format!("; room {room}") } else { String::new() };
                out.push(Choice {
                    // Coins deposited go to one's own chest: Aki put 200 meant for the treasury in and out of
                    // the chest 13 times over 80 hours (session 1614), as did some 35 decisions in sessions 1610-1614.
                    label: format!("deposit items into {the}{} stockpile (pack goods{buys}; coins to your chest, use give to {} for treasury{room})", f.name, c.faction),
                    template: json!({"verb":"deposit","items":{}}),
                    args: "items {\"<item>\": n}",
                });
            }
            let purse = if world.rules(c) && f.treasury > 0 { format!("; you alone may take coins from its treasury of {}", f.treasury) } else { String::new() };
            if (!f.stockpile.is_empty() || !purse.is_empty()) && pack > 0 && world.tick >= c.barred {
                out.push(Choice {
                    label: format!("take items from {the}{} stockpile (pack room {pack}; under {STORE_WANTS} held costs its price{purse})", f.name),
                    template: json!({"verb":"withdraw","items":{}}),
                    args: "items {\"<item>\": n}",
                });
            }
        }
    }
    if let Some((mut label, sells)) = crate::economy::market_label(world, content, c).filter(|_| !c.lich) {
        // Only a thief carrying what they took this week hears of the fence.
        // A relic no market deals in was named to the fence: Adanneon, told the den's fence takes their
        // stolen Colossus's Binding-Heart, offered it there twice and was refused as one of a kind,
        // and tried 4 times to buy a 135c black pearl with the coin it never fetched (session 1848).
        let hot_goods: Vec<&String> = c.inventory.keys().filter(|k| hot(world, &c.id, k) > 0 && crate::economy::price_at(content, 0, k) > 0).collect();
        // Any relic, stolen or not: Velora offered an abbey's mazer she held unflagged here 3 times,
        // and 360 relic sales failed "no market deals in" since tick 200000 (session 2580).
        let unsold: Vec<&String> = c.inventory.keys().filter(|k| crate::economy::price_at(content, 0, k) == 0 && content.items.get(*k).is_some_and(|d| d.renown > 0)).collect();
        let (prizes, unsold): (Vec<&String>, Vec<&String>) = unsold.into_iter().partition(|k| prize_price(world, content, c, k) > 0);
        let names = |v: &[&String]| v.iter().map(|k| content.item_name(k)).collect::<Vec<_>>().join(", ");
        // Told the fence takes his stolen 4,499c bow saw at full worth, Bob offered it 4 times to a purse
        // of 8-120 coins (session 2164): what the purse cannot pay half of is named apart.
        let (hot_goods, dear): (Vec<&String>, Vec<&String>) = hot_goods.into_iter().partition(|k| crate::economy::pays(world, content, &c.place, k) > 0);
        if !dear.is_empty() {
            label += &format!("; its purse of {}c cannot pay for your stolen {}: sell to folk (offer) or a richer market", world.markets[&c.place].purse, names(&dear));
        }
        if sells && !hot_goods.is_empty() {
            let den = world.places[&c.place].buildings.iter().any(|b| content.buildings.get(&b.kind).is_some_and(|d| d.fence));
            label += &format!("; your {} are stolen: {}", names(&hot_goods), if den { "the fence here takes them at full worth, a fifth to its people" } else { "this market pays half for them and onlookers learn whose they were; a fence's shop here would pay full" });
        }
        if sells && !prizes.is_empty() {
            let each: Vec<String> = prizes.iter().map(|k| format!("{} {}c", content.item_name(k), prize_price(world, content, c, k))).collect();
            label += &format!("; your people's treasury buys for its store, sold here by themselves: {}", each.join(", "));
        }
        if sells && !unsold.is_empty() {
            label += &format!("; no market or fence takes your relic {}: sell it to folk (offer), or store it at home for your people's renown", names(&unsold));
        }
        out.push(if sells { Choice { label, template: json!({"verb":"market","sell":{},"buy":{}}), args: "sell {\"<item>\": n}, buy {\"<item>\": n}" } } else { Choice { label, template: json!({"verb":"market","buy":{}}), args: "buy {\"<item>\": n}" } });
    }
    if caravan_here(world, content, &c.place) && !c.lich {
        let pays = caravan_offers(world, content, c);
        if !pays.is_empty() && world.caravan.purse >= CARAVAN_SPENT && caravan_buys_at(world, content, &c.place) {
            // The abacus sets what stalls here ask beside what the caravan pays, and its daily edge.
            let h = haggle(content, c);
            let reckon = if h == 0 { String::new() } else {
                let mut asks: BTreeMap<String, u32> = BTreeMap::new();
                for (_, st, _) in stalls_here(world, c) {
                    for k in st.goods.keys().filter(|k| c.inventory.contains_key(content.sold_as(k))) {
                        let p = st.prices[k];
                        let e = asks.entry(content.sold_as(k).to_string()).or_insert(p);
                        *e = (*e).min(p);
                    }
                }
                let asks: Vec<String> = asks.iter().take(4).map(|(k, p)| format!("{} {p}c", content.item_name(k))).collect();
                let asks = if asks.is_empty() { String::new() } else { format!("; stalls here ask {}", asks.join(", ")) };
                let edge = if c.haggled < day_of(world.tick) { format!("; your abacus haggles today's first sale up {h}%") } else { String::new() };
                format!("{asks}{edge}")
            };
            out.push(Choice {
                label: format!("sell to the caravan for coin (each: {pays}; each one sold lowers its price; its purse holds {} coins{}{reckon})", world.caravan.purse, caravan_glut(world, content, c.inventory.keys())),
                template: json!({"verb":"sell","items":{}}),
                args: "items {\"<item>\": n}",
            });
        }
        let port = boats_at(world, content, &c.place);
        let stock = world.caravan.stock_at(port);
        // Only while something is within the purse: Archeon at 0 coins and Corvin at 2 chose it
        // with every ware named beyond their purse (about 30 failed buys in sessions 1355-1374).
        if stock.keys().any(|k| caravan_asks(content, k) <= c.coins) && content.room(&c.inventory) > 0 {
            // Hester's wares sat on her stall, so nothing offered to sell them: she took this for
            // selling and bought 885 coins of the caravan's wares, selling them back for 469 (session 520).
            let stall = match world.stalls.get(&c.id) {
                Some(st) if pays.is_empty() && st.place == c.place && !st.goods.is_empty() => "; this does not sell: the caravan buys nothing off your stall, only from your pack, so take wares back off the stall to sell them to it",
                _ => "",
            };
            out.push(Choice {
                label: {
                    // The boats' few overseas wares are why one comes to the cove: name them all.
                    let ups = upgrades(c, content, stock.keys());
                    let (shown, rest): (Bag, Bag) = stock.iter().map(|(k, n)| (k.clone(), *n)).partition(|(k, _)| port || wanted(content, &aims, &top, k) || ups.contains(k));
                    let rest = if rest.is_empty() { String::new() } else { format!(" and {} other wares (name any)", rest.len()) };
                    // Named apart as at stalls: Nick asked thrice for a 90c cut garnet with 49-58 coins,
                    // and 17 caravan buys failed on the purse in session 1182.
                    let (can, dear): (Bag, Bag) = shown.into_iter().partition(|(k, _)| caravan_asks(content, k) <= c.coins);
                    let dear = if dear.is_empty() { String::new() } else {
                        format!("; beyond your purse: {}", dear.keys().map(|k| format!("{} {}c", content.item_name(k), caravan_asks(content, k))).collect::<Vec<_>>().join(", "))
                    };
                    format!("buy from the caravan (you have {} coins){stall}: {}{dear}{rest}", c.coins, can.iter().map(|(k, n)| format!("{} {}c ({n} left)", ware_name(content, &ups, k), caravan_asks(content, k))).collect::<Vec<_>>().join(", "))
                },
                template: json!({"verb":"buy","items":{}}),
                args: "items {\"<item>\": n}",
            });
        }
    }
    let black = &content.caravan.black;
    if c.place == content.caravan.port && !black.wares.is_empty() && !c.lich && content.room(&c.inventory) > 0 {
        let day = day_of(world.tick);
        let wares: Vec<String> = black.wares.iter().map(|k| format!("{} {}c", content.item_name(k), black.asks(content, k, day))).collect();
        out.push(Choice {
            label: format!("buy at the black market (you have {} coins; up to {} each; today: {})", c.coins, black.most, wares.join(", ")),
            template: json!({"verb":"buy","items":{}}),
            args: "items {\"<item>\": n}",
        });
    }
    // Each ware once, at its cheapest here: every stall and pack listed apart ran to 314 characters
    // a prompt, 9 stalls of the same spice and silk at the Stair (w1 sessions 740-746).
    // Hesk's stall alone listed seven wares; only what one's work or aims want is named.
    let mut best: BTreeMap<&str, (u32, &str, u32)> = BTreeMap::new();
    let sellers = stalls_here(world, c);
    let ups = upgrades(c, content, sellers.iter().flat_map(|(_, st, _)| st.goods.keys()));
    for (o, st, _) in &sellers {
        for (k, n) in st.goods.iter().filter(|(k, _)| wanted(content, &aims, &top, content.sold_as(k)) || ups.contains(*k)) {
            let p = st.prices[k];
            let e = best.entry(content.sold_as(k)).or_insert((p, o.as_str(), *n));
            if p < e.0 {
                *e = (p, o.as_str(), *n);
            }
        }
    }
    // What one cannot pay for is named apart, so it is known where it is sold (sessions 238-242: 70 buys failed on the purse).
    let (can, dear): (Vec<_>, Vec<_>) = best.iter().partition(|(_, (p, _, _))| *p <= c.coins);
    // An abacus carried names what the caravan asks for the same, to buy where it is cheaper.
    let carried = if world.caravan.kept { &world.caravan.stock } else { &content.caravan.sells };
    let vs = |k: &str| if haggle(content, c) > 0 && carried.get(k).is_some_and(|n| *n > 0) { format!(", caravan {}c", caravan_asks(content, k)) } else { String::new() };
    let mut wares: Vec<String> = can.iter().map(|(k, (p, o, n))| format!("{} {p}c from {o} ({n} left{})", ware_name(content, &ups, k), vs(k))).collect();
    if !dear.is_empty() {
        wares.push(format!("beyond your purse: {}", dear.iter().map(|(k, (p, o, _))| format!("{} {p}c from {o}", content.item_name(k))).collect::<Vec<_>>().join(", ")));
    }
    if !can.is_empty() && content.room(&c.inventory) > 0 {
        out.push(Choice {
            label: format!("buy here (you have {} coins): {}", c.coins, wares.join(", ")),
            template: json!({"verb":"buy","from":"","items":{}}),
            args: "from (owner id), items {\"<item>\": n}",
        });
    }
    // Four offers in five were turned down, each a model's answer (sessions 469-473): wares one
    // cries are bought at once wherever one stands, as from a stall.
    if !c.inventory.is_empty() {
        // Re-crying the same prices was the most failed try in w1 and in labs (17-21 a session):
        // "to keep the offer active". Once wares are cried the option is to change them.
        // What one carries is in YOU: repeated here it made this the longest option but one (368
        // characters a prompt, session 531), and wares sold out read "crying now: nothing".
        let cried = tray(world, c);
        let label = if cried.goods.is_empty() {
            "cry prices on goods you carry: anyone here, now or later, may buy them".to_string()
        } else {
            // Told "unsold means too dear" of kilju cried at 1-3c (worth 4c), Alban re-priced it 22
            // times in session 1948 and sold one: below its going price, a cut sells no more.
            let mut cheap: Vec<String> = Vec::new();
            for k in cried.goods.keys().filter(|k| cried.prices[*k] <= going_price(world, content, k)) {
                let name = content.item_name(content.sold_as(k));
                if !cheap.contains(&name) { cheap.push(name); }
            }
            let why = if cheap.is_empty() { "unsold means too dear".to_string() } else { format!("{} at or below going price: try elsewhere before cutting", cheap.join(", ")) };
            format!("change the prices you cry (still active: {}; {why})", stall_wares(content, &cried))
        };
        out.push(Choice {
            label,
            template: json!({"verb":"hawk","prices":{}}),
            args: "prices {\"<item>\": coins each, 0 = off}",
        });
    }
    // One stall each: one with goods elsewhere must be cleared there first.
    let mine = world.stalls.get(&c.id).filter(|st| !st.goods.is_empty());
    let home_here = home_of(world, content, &c.id).is_some_and(|(p, h)| p == c.place && !h.stash.is_empty());
    if mine.map_or(!c.inventory.is_empty() || home_here, |st| st.place == c.place) {
        // Wild session 72: a pre-filled put rode along on every take or price call.
        out.push(Choice {
            label: "keep your one stall here (sells while you are away)".to_string(),
            template: json!({"verb":"stall"}),
            args: "put {\"<item>\": n}, prices {\"<item>\": coins}, take {\"<item>\": n}, name",
        });
    }
    // Only what fits is named: Roadman George, his pack at 105 of 100, reached three times for an
    // iron ingot the option listed (session 2196; 36 such pickups failed since tick 203000).
    let room = content.room(&c.inventory);
    let fits: Bag = place.ground.iter().filter(|(k, _)| *k == COINS || content.items.get(*k).map_or(1, |d| d.weight) <= room).map(|(k, n)| (k.clone(), *n)).collect();
    let heavy = !place.ground.is_empty() && content.weight(&place.ground) > room;
    if !fits.is_empty() {
        // Dead characters' belongings lay on the ground for good: nothing could lift them (balance study).
        // Saint Aud's Bell lay unguarded among 20 kinds of litter for 3 sessions after its Sexton fell
        // (sessions 1008-1010); Jack and Adanneon stood over it and boiled salt: a relic says so.
        let relics: String = place.ground.keys().filter_map(|k| content.items.get(k).filter(|d| d.renown > 0)).map(|d| format!("; {} is a relic: {} renown to the people that carries or stores it", d.name, d.renown)).collect();
        let heavy = if heavy { "; more lies here than your pack can take: drop, store or sell some first" } else { "" };
        out.push(Choice {
            label: format!("pick up what lies on the ground here (your pack has room for weight {room}): {}{heavy}{relics}", bag_text_coins(content, &fits)),
            template: json!({"verb":"pickup","items":{}}),
            args: "items {\"<item>\": n} (empty: all)",
        });
    }
    if let Some((k, d)) = c.inventory.iter().filter(|(_, n)| **n > 0).find_map(|(k, _)| content.items.get(k).filter(|d| d.fills > 0 && trap_catch(content, place, d).is_some()).map(|d| (k, d))) {
        let catch = &place.resources[trap_catch(content, place, d).unwrap()].def.item;
        out.push(Choice {
            label: format!("set your {} here (left on the ground, it draws up to {} {} a dawn beside it; anyone here may lift the catch, or the trap)", d.name, d.fills, content.item_name(catch)),
            template: json!({"verb":"drop","items":{k: 1}}),
            args: "items {\"<item>\": n}",
        });
    }
    if let Some((_, d)) = c.inventory.iter().filter(|(_, n)| **n > 0).find_map(|(k, _)| content.items.get(k).filter(|d| d.trap > 0.0).map(|d| (k, d))) {
        out.push(Choice {
            label: format!("leave goods on the ground here for anyone to take (a {} among them springs on whoever lifts it unspotted; word of it may draw them)", d.name),
            template: json!({"verb":"drop","items":{}}),
            args: "items {\"<item>\": n}",
        });
    } else if room == 0 || heavy {
        // Told to drop some first, no one but a trapper could: Roadman George twice left the pay-train's
        // silver at the Split Crag for a pack of cheap charcoal (session 2468).
        out.push(Choice {
            label: "drop goods on the ground here to free your pack (anyone may take them)".to_string(),
            template: json!({"verb":"drop","items":{}}),
            args: "items {\"<item>\": n}",
        });
    }
    let seals = c.inventory.iter().filter(|(k, _)| content.items.get(*k).is_some_and(|d| d.forges)).map(|(_, n)| *n).sum::<u32>();
    let forge = if seals > 0 { format!("; as: someone living, to write it under their name and seal (spends a counterfeit seal, you have {seals})") } else { String::new() };
    // The game master's found documents were only carried and stored: the Silent One's Drafts ran
    // five beats with no way to use them (sessions 2354-2358).
    if proclaim_place(world, &c.place) {
        for (k, p) in proofs_at_hand(world, content, c) {
            let t = &world.characters[&p.against];
            let teeth = match p.kind.as_str() {
                "theft" => ", branded a thief a week",
                "faith" => ", their faith shaken",
                _ => "",
            };
            out.push(Choice {
                label: format!("proclaim {k} to all here and their people: {} {} (they lose name{teeth} and turn on you)", t.name, p.deed),
                template: json!({"verb":"proclaim","item":k}),
                args: "",
            });
        }
    }
    if !posted_today(world, cid) {
        out.push(Choice {
            label: format!("post a notice on the {} board (one a day; it comes down by itself after a day){forge}", place.name),
            template: if seals > 0 { json!({"verb":"post","text":"","as":""}) } else { json!({"verb":"post","text":""}) },
            args: "text",
        });
    }
    if let Some((bird, n, hand)) = bird_at_hand(world, content, c) {
        let have = match hand {
            "store" => format!("your people's stockpile here has {n}"),
            "market" => format!("bought of the market here, {} coins", crate::economy::asks(world, content, &c.place, &bird)),
            _ => format!("you have {n}"),
        };
        let tied = amends_carried(content, c).map_or(String::new(), |l| format!("; your {} goes tied with it", content.item_name(&l)));
        let counts = fresh_counts(world, c);
        let tied = if counts.is_empty() { tied } else { format!("{tied}; it carries your count of {}'s home", counts.iter().map(|i| world.people_name(&i.about)).collect::<Vec<_>>().join(" and ")) };
        out.push(Choice {
            label: format!("send a message by {} to anyone in the valley or a people, wherever they are; only they read it, and an offer to one away goes sealed by it ({have}){forge}{tied}", content.item_name(&bird)),
            template: if seals > 0 { json!({"verb":"send","to":"","text":"","as":""}) } else { json!({"verb":"send","to":"","text":""}) },
            args: "to (a person), text",
        });
    }
}

/// A messenger bird in the pack, else in one's people's stockpile here (true): no one carried one in
/// session 702 while Ashford's stockpile held 158 pigeons and Mikey crafted "send_bird" four times by the Pact's 6.
/// Else one for sale at the market here ("market"), bought as it is sent: no letter flew in sessions
/// 1912-1931 once the stored pigeons were spent, while Ashford's, Bloodbriar's and the Athenaeum's
/// markets held 48 at 6 coins, as the send option showed only with a bird already at hand.
pub(super) fn bird_at_hand(world: &World, content: &Content, c: &Character) -> Option<(String, u32, &'static str)> {
    good_at_hand(world, content, c, |d| d.sends)
}

/// A good of the kind `pick` in the pack (""), the people's store at home ("store") or for sale at the
/// market here that one can pay for ("market"); spend it with spend_bird.
pub(super) fn good_at_hand(world: &World, content: &Content, c: &Character, pick: fn(&crate::content::ItemDef) -> bool) -> Option<(String, u32, &'static str)> {
    let bird = |bag: &Bag| bag.iter().find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(pick)).map(|(k, n)| (k.clone(), *n));
    if let Some((k, n)) = bird(&c.inventory) {
        return Some((k, n, ""));
    }
    if let Some((k, n)) = world.factions.get(&c.faction).filter(|f| f.home == c.place).and_then(|f| bird(&f.stockpile)) {
        return Some((k, n, "store"));
    }
    world.markets.get(&c.place).and_then(|m| bird(&m.stock)).filter(|(k, _)| crate::economy::asks(world, content, &c.place, k) <= c.coins).map(|(k, n)| (k, n, "market"))
}

/// Spends the bird where bird_at_hand found it, paying the market for one bought there.
pub(super) fn spend_bird(world: &mut World, content: &Content, cid: &str, bird: &str, hand: &str) {
    let (fid, here) = (world.characters[cid].faction.clone(), world.characters[cid].place.clone());
    match hand {
        "store" => {
            bag_take(&mut world.factions.get_mut(&fid).unwrap().stockpile, bird, 1);
        }
        "market" => {
            let p = crate::economy::asks(world, content, &here, bird);
            world.characters.get_mut(cid).unwrap().coins -= p;
            let m = world.markets.get_mut(&here).unwrap();
            bag_take(&mut m.stock, bird, 1);
            m.purse += p;
        }
        _ => {
            bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, bird, 1);
        }
    }
}

/// A mask carried (""), one from the people's store at home ("store") or from one's own stall
/// where one stands ("stall"). Thirty-eight masks lay in four stores and none in a pack, so going
/// masked, and the masked raid, was offered to nobody (w1, sessions 1433-1436: 0 raids in 20
/// sessions). The Brotherhood's last mask lay on Seraphine's stall at home, its store had none, and
/// no steal-in was made after tick 157k (w1, session 1721).
pub fn mask_at_hand(world: &World, content: &Content, c: &Character) -> Option<(String, &'static str)> {
    let mask = |bag: &Bag| bag.iter().find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.disguises)).map(|(k, _)| k.clone());
    if let Some(k) = mask(&c.inventory) {
        return Some((k, ""));
    }
    if let Some(k) = world.factions.get(&c.faction).filter(|f| f.home == c.place).and_then(|f| mask(&f.stockpile)) {
        return Some((k, "store"));
    }
    world.stalls.get(&c.id).filter(|st| st.place == c.place).and_then(|st| mask(&st.goods)).map(|k| (k, "stall"))
}

/// Puts the mask `mask_at_hand` found `from` the store or one's stall into one's pack.
pub(super) fn pack_mask(world: &mut World, cid: &str, mask: &str, from: &str) {
    let fid = world.characters[cid].faction.clone();
    match from {
        "store" => bag_take(&mut world.factions.get_mut(&fid).unwrap().stockpile, mask, 1),
        "stall" => bag_take(&mut world.stalls.get_mut(cid).unwrap().goods, mask, 1),
        _ => return,
    };
    bag_add(&mut world.characters.get_mut(cid).unwrap().inventory, mask, 1);
}

/// The counts of an enemy people's home one made oneself in the last two days, newest per people:
/// a bird carries them. The Pact's voice held its band at Bloodbriar for "Ted's firsthand Stair
/// report" while Ted and Roadman George stood by the Stair with counts a day old, 14h from home
/// (w1, sessions 1350-1352: a band gathered, 0 raids in 20 sessions).
pub(super) fn fresh_counts(world: &World, c: &Character) -> Vec<Intel> {
    let mut out: Vec<Intel> = Vec::new();
    for i in c.intel.iter().rev().filter(|i| i.guard.is_some() && i.from.is_none() && i.tick + 48 >= world.tick && world.is_hostile(&i.about, &c.faction)) {
        if !out.iter().any(|o| o.about == i.about) {
            out.push(i.clone());
        }
    }
    out
}

/// Enemies one's goals, plan or people's aims name, or the strongest of an enemy people they name
/// ("smash Vel's dead"). A people is named by its id or the longest word of its name: the Pact's aim
/// waited on "a willing, supplied raid band" against the Brotherhood, and Bob's goal on "a Brotherhood
/// opening", but "brotherhood_of_thieves" never matched a word, so no one was offered a band (0 bands
/// in 20 sessions, session 1211).
pub fn named_foes<'a>(world: &'a World, content: &Content, c: &Character) -> Vec<&'a Character> {
    named_foes_and_peoples(world, content, c).0
}

/// Enemies named (as `named_foes`) and the enemy peoples named.
pub(super) fn named_foes_and_peoples<'a>(world: &'a World, content: &Content, c: &Character) -> (Vec<&'a Character>, Vec<&'a String>) {
    let f = world.factions.get(&c.faction);
    let aims = f.map_or(String::new(), |f| f.aims.iter().map(|a| a.text.as_str()).chain(f.course.as_ref().map(|l| l.text.as_str())).collect::<Vec<_>>().join(" "));
    let heard: Vec<&str> = c.whisper.iter().chain(&c.path).map(|w| w.text.as_str()).collect();
    let raw = format!("{} {} {aims} {}", c.mind.goals.iter().map(|g| g.text.as_str()).collect::<Vec<_>>().join(" "), c.mind.plan, heard.join(". "));
    let text = raw.to_lowercase();
    let said: BTreeSet<&str> = text.split(|ch: char| !ch.is_alphanumeric()).collect();
    // A person is named by a capitalised word or their exact id: the Brotherhood's aim "Alban will
    // establish..." offered all seven of them a band against Will the Farmer (session 1215).
    let proper: BTreeSet<String> = raw.split(|ch: char| !ch.is_alphanumeric() && ch != '_').filter(|w| w.contains('_') || w.starts_with(char::is_uppercase)).map(str::to_lowercase).collect();
    let named = |o: &Character| o.name.split_whitespace().map(str::to_lowercase).filter(|w| w.len() >= 4 && !["lord", "lady", "brother", "sister"].contains(&w.as_str())).chain([o.id.trim_end_matches('_').to_string(), o.id.clone()]).any(|w| proper.contains(&w));
    let foes = world.characters.values().filter(|o| o.alive && o.id != c.id && world.is_hostile(&o.faction, &c.faction));
    let mut picked: Vec<&Character> = foes.clone().filter(|o| named(o)).collect();
    let people_named = |fid: &str| said.contains(fid) || world.factions[fid].name.split_whitespace().map(str::to_lowercase).max_by_key(|w| w.len()).is_some_and(|w| said.contains(w.as_str()));
    let peoples: Vec<&String> = world.factions.keys().filter(|f| world.is_hostile(f, &c.faction) && people_named(f)).collect();
    for fid in &peoples {
        if let Some(o) = foes.clone().filter(|o| &o.faction == *fid).max_by_key(|o| strength(o, content)) {
            if !picked.iter().any(|p| p.id == o.id) {
                picked.push(o);
            }
        }
    }
    picked.truncate(2);
    (picked, peoples)
}

/// Ted, Nick, Raivo and Gareth met again and again to "agree on a definite departure" against
/// Vel and never marched; one with a whisper to lead set a meeting and went at once (labs muster,
/// muster-lead): a band has one leader who decides, and the rest come when called.
pub(super) fn band_choices(world: &World, content: &Content, c: &Character, out: &mut Vec<Choice>) {
    match world.band_of(&c.id) {
        Some(b) if b.leader == c.id => {
            let away = b.members.iter().filter(|m| world.characters[*m].place != c.place).count();
            if !b.members.is_empty() && !b.rally && world.tick >= b.march {
                out.push(Choice { label: format!("rally your band: {away} of its {} away come to you here; gathered, they go where you set off for a day", b.members.len()), template: json!({"verb":"band","rally":true}), args: "" });
            }
            // Nick's band gathered at Bloodbriar for the Stair; the rally left his list, "disband" took
            // its number, and the next step of his plan "rally band and raid" disbanded it (session 1296).
            let foe = foe_at(world, &b.target);
            // The foe on the road is lain in wait for where they are going.
            if let Some((to, at)) = world.characters.get(&b.target).filter(|o| !crate::wyrm::is(o)).and_then(bound_for).filter(|(to, _)| *to != c.place && !(b.rally && b.at == *to)) {
                if let Some(h) = world.distances(&c.place, &c.id).get(to) {
                    let p = crate::combat::percent(hunt_odds_at(world, content, b, &[], to));
                    out.push(Choice { label: format!("rally your band at {} ({h}h), where {} comes at {}: all of you there win {p}; you and they go there", world.place_name(to), b.target, clock(at)), template: json!({"verb":"band","rally":true,"target":to}), args: "" });
                }
            }
            if world.tick < b.march && foe != c.place {
                if let Some(h) = world.distances(&c.place, &c.id).get(&foe) {
                    out.push(Choice { label: format!("march your band on {} at {} ({h}h): they go with you", world.foe_name(&b.target), world.place_name(&foe)), template: json!({"verb":"move","to":foe}), args: "" });
                }
            }
            if band_holds(world, c).is_none() {
                out.push(Choice { label: "disband your band".into(), template: json!({"verb":"band","leave":true}), args: "" });
            }
        }
        Some(_) if band_holds(world, c).is_some() => {}
        Some(b) => out.push(Choice { label: format!("leave {}'s band", world.char_name(&b.leader)), template: json!({"verb":"band","leave":true}), args: "" }),
        None => {
            // Bob's band of two stood at the Stair at 52 in 100 for all seven chart pieces and a twentieth
            // of 114,746 coins each, while Nick, Jack and Jaquki at home saw only "(2 strong)" and none
            // joined (session 1265; no raid in 20 sessions): the join names the odds with them and the prize.
            let open: Vec<(u64, String)> = world.bands.iter().filter(|b| b.target != c.id && !world.is_hostile(&world.characters[&b.leader].faction, &c.faction) && band_foe(world, &b.target, &c.faction)).map(|b| {
                let side = strength(c, content) + crate::creatures::band_strength(world, content, &[&[b.leader.clone()][..], &b.members].concat());
                let stake = match world.factions.get(&b.target) {
                    Some(f) => {
                        let def = settlement_defense(world, content, &b.target, &f.home);
                        let treasures: Vec<&str> = f.stockpile.iter().filter(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.renown > 0)).map(|(k, _)| k.as_str()).collect();
                        let treasures = if treasures.is_empty() { String::new() } else { format!("; their treasures {}", treasures.join(", ")) };
                        // Each of Nick, Jack and Jaquki read "with you 385 vs 423: win 0 in 100" alone and none
                        // joined, though two of them together carried it (session 1268): name who else it takes.
                        let more = match who_carries(world, content, c, side, def, &[&[b.leader.clone()][..], &b.members].concat()) {
                            Some((names, sum)) => format!("; with {} also: {sum}, win {}", names.join(", "), raid_chance(sum, def)),
                            None => String::new(),
                        };
                        // Bob's band of 5 read "a twentieth of their 1 coins to each raider" against a store
                        // of 297 iron ingots and 154 wyrm scales, and went baking (session 1589).
                        format!("with you {side} vs their store's defense about {def}: win {} in 100{more}; {}{treasures}", raid_chance(side, def), raid_prize(world, content, &b.target))
                    }
                    None if b.target.starts_with("creature:") => {
                        let m = world.foe_beast(&b.target).unwrap();
                        let all: Vec<&Character> = std::iter::once(c).chain(std::iter::once(&b.leader).chain(&b.members).map(|x| &world.characters[x])).collect();
                        format!("all of you vs it: win {}; it keeps {}, its coins alike to all who stand at its fall", beast_odds(world, content, &all, m), bag_text_coins(content, &m.carrying))
                    }
                    None if crate::wyrm::is(&world.characters[&b.target]) => match world.wyrm.bane.as_ref() {
                        Some(k) if c.inventory.get(k).is_some_and(|n| *n > 0) => format!("you bear {k}, the one blade that wounds it, in its lair"),
                        Some(k) => format!("only {k} wounds it, and you carry none"),
                        None => "what wounds it is carved in its lair".into(),
                    },
                    // Handyman read "with you 400 vs their 73" while Raivo, leading, saw "win about 0%" against Corvin
                    // among the Brotherhood: eight joined a band that never marched (the bug hunt, Nov 20 2026).
                    None => format!("with you it wins {}{}", crate::combat::percent(hunt_odds(world, content, b, &[c])), match bounty_on(world, &b.target) { 0 => String::new(), n => format!(", split {n}c equally") }),
                };
                (b.id, format!("#{} {}'s against {} ({} strong; {stake})", b.id, b.leader, b.target, b.members.len() + 1))
            }).collect();
            if !open.is_empty() {
                // What a band does is the night's to tell (107 characters a prompt, 0.2% picked, w1 sessions 740-746).
                // One band open is joined with no args: 5 joins sent {} and failed, sessions 1453-1478 (chat note 183.1).
                let one = if open.len() == 1 { open[0].0 } else { 0 };
                let open: Vec<&str> = open.iter().map(|(_, s)| s.as_str()).collect();
                out.push(Choice { label: format!("join a band, wherever its leader is: {}", open.join(", ")), template: json!({"verb":"band","join":one}), args: "join (its #)" });
            }
            let (named, peoples) = named_foes_and_peoples(world, content, c);
            let stores = peoples.into_iter().filter(|f| crate::wyrm::of_people(world, f).is_none());
            // One who knows what wounds the wyrm, or bears the chart to its lair, may raise a band on it.
            let wyrm = world.characters.values().find(|o| crate::wyrm::is(o) && o.alive && o.faction != c.faction).filter(|_| crate::wyrm::knows_bane(c) || crate::wyrm::whole_chart(world, &c.id)).map(|o| &o.id);
            // An enemy store near enough to steal in on but too strong for one's side alone is the band's,
            // named or not, with what it takes (its raid is not offered under RAID_FLOOR).
            let alone: Vec<(&String, String)> = world.factions.iter().filter(|(fid, f)| world.is_hostile(fid, &c.faction) && steal_in_targets(world, content, c).iter().any(|(h, _)| h == &f.home)).filter_map(|(fid, f)| {
                let (_, atk, asleep, _) = raid_by_dark(world, content, c, &f.home)?;
                let p = raid_chance(atk, asleep);
                (p < RAID_FLOOR && slip_by_dark(world, content, c, &f.home) < RAID_FLOOR).then(|| (fid, match who_carries(world, content, c, atk, asleep, &[]) {
                    Some((names, sum)) => format!("{fid}: you and your people here win {p} in 100 by dark, with {} {}", names.join(", "), raid_chance(sum, asleep)),
                    None => format!("{fid}: you and your people here win {p} in 100 by dark"),
                }))
            }).collect();
            let mut foes: Vec<&str> = named.into_iter().map(|o| &o.id).chain(stores).chain(wyrm).map(String::as_str).collect();
            foes.extend(alone.iter().map(|(f, _)| f.as_str()).filter(|f| !foes.contains(f)).collect::<Vec<_>>());
            foes.retain(|t| !world.bands.iter().any(|b| b.target == *t));
            if !foes.is_empty() {
                let alone: Vec<&str> = alone.iter().filter(|(f, _)| foes.contains(&f.as_str())).map(|(_, t)| t.as_str()).collect();
                let alone = if alone.is_empty() { String::new() } else { format!(" (too strong alone: {})", alone.join("; ")) };
                out.push(Choice { label: format!("raise and lead a band against an enemy or their people's store: {}{alone}", foes.join(", ")), template: json!({"verb":"band","target":""}), args: "target" });
            }
            let kin: Vec<&Character> = crate::creatures::band(world, &c.faction, &c.place).iter().filter(|x| **x != c.id).map(|x| &world.characters[x]).chain(std::iter::once(c)).collect();
            let lords: Vec<String> = hoarders_near(world, c).into_iter().filter(|(m, _)| !world.bands.iter().any(|b| b.target == format!("creature:{}", m.id))).map(|(m, h)| {
                let name = content.wild.get(&m.kind).map_or(m.kind.as_str(), |d| d.name.as_str());
                format!("creature:{} the {name} at {} ({h}h; {}; you and your people here win {})", m.id, world.place_name(&m.place), bag_text_coins(content, &m.carrying), beast_odds(world, content, &kin, m))
            }).collect();
            if !lords.is_empty() {
                out.push(Choice { label: format!("raise a band against a beast keeping a hoard in its nest, any people may join (rally, then fall on it together; its coins go alike to all who stand at its fall, its goods to who slays it): {}", lords.join(", ")), template: json!({"verb":"band","target":""}), args: "target" });
            }
            // Outlaws whose price one's people helped set, dearest first: a band shares it alike.
            let mut heads: Vec<(u32, &str)> = world.characters.values().filter(|o| o.id != c.id && !world.bands.iter().any(|b| b.target == o.id) && band_foe(world, &o.id, &c.faction) && !world.is_hostile(&o.faction, &c.faction)
                && world.bounties.iter().any(|b| b.target == o.id && (b.by == c.faction || world.characters.get(&b.by).is_some_and(|s| s.faction == c.faction)))).map(|o| (bounty_on(world, &o.id), o.id.as_str())).collect();
            heads.sort_by_key(|h| std::cmp::Reverse(h.0));
            if !heads.is_empty() {
                let list: Vec<String> = heads.iter().take(2).map(|(n, id)| format!("{id} ({n} coins)")).collect();
                out.push(Choice { label: format!("raise a band to hunt an outlaw, war or none (whoever of it stands at the kill shares the price alike): {}", list.join(", ")), template: json!({"verb":"band","target":""}), args: "target" });
            }
        }
    }
}

/// Fights to pick here: enemies, beasts and enemy minions.
pub(super) fn fight_choices(world: &World, content: &Content, c: &Character, out: &mut Vec<Choice>) {
    let others = present(world, &c.id);
    // One option for every enemy here: ten Ashford folk made ten long options for Severine (lab).
    // Grouped by the odds, by id (the people here are named above): "0%: cerys_, corvin, enna".
    let (mut odds, mut down): (BTreeMap<String, Vec<&str>>, Vec<&str>) = (BTreeMap::new(), vec![]);
    let (mut together, mut allies): (BTreeMap<String, Vec<&str>>, Vec<&str>) = (BTreeMap::new(), vec![]);
    // A masked one is an enemy only if the people they pass as are.
    for o in others.iter().filter(|o| world.is_hostile(world.masked(c, o).as_deref().map_or(&o.faction, |g| &g.faction), &c.faction)) {
        if senseless(o) {
            down.push(&o.id);
            continue;
        }
        // Guards join on their people's side at once; the people here may, if they choose.
        let side = |fid: &str, first: &Character, s: usize, also: &[&Character]| -> Vec<crate::combat::Fighter> {
            std::iter::once(first).chain(also.iter().copied()).map(|x| crate::combat::person(x, content, s, "steady", "")).chain(crate::combat::guards(world, content, fid, &c.place, s)).collect()
        };
        let p = crate::combat::percent(crate::combat::chance(&[side(&c.faction, c, 0, &[]), side(&o.faction, o, 1, &[])].concat()));
        odds.entry(p.trim_start_matches("about ").to_string()).or_default().push(&o.id);
        // Hester, Aki, Orla and Gareth stood at Ashford against Corvin, Rufus and Alban, each told
        // only their own odds alone (lab captive2).
        let able = |f: &str| -> Vec<&Character> { others.iter().filter(|x| x.faction == f && x.id != o.id && !x.asleep && !senseless(x) && !travelling(x)).copied().collect() };
        // Any of the living at war with them may join, not only one's own people: Raivo (Ashford),
        // Sherlock (Wardens) and four of the Pact stood at the Crossroads against Nagash, each
        // counting only their own (session 682).
        let mine: Vec<&Character> = others.iter().filter(|x| x.id != o.id && !x.asleep && !senseless(x) && !travelling(x) && (x.faction == c.faction || (world.is_hostile(&x.faction, &o.faction) && !world.is_hostile(&x.faction, &c.faction)))).copied().collect();
        let theirs = able(&o.faction);
        if !mine.is_empty() {
            let p = crate::combat::percent(crate::combat::chance(&[side(&c.faction, c, 0, &mine), side(&o.faction, o, 1, &theirs)].concat()));
            together.entry(p.trim_start_matches("about ").to_string()).or_default().push(&o.id);
            allies = mine.iter().map(|x| x.id.as_str()).collect();
        }
    }
    let foes: Vec<String> = odds.iter().map(|(p, ids)| format!("{p}: {}", ids.join(", "))).collect();
    let band = if together.is_empty() { String::new() } else { format!("; if {} here join you, against all of their people here: {}", allies.join(", "), together.iter().map(|(p, ids)| format!("{p}: {}", ids.join(", "))).collect::<Vec<_>>().join("; ")) };
    // Veyra stood at Ashford beside Alban, whose thefts she had worked out, sure to win, and never
    // fought (lab captive): a thief one knows of here is named, and what capture would do.
    let thieves: Vec<&str> = others.iter().filter(|o| !senseless(o) && world.is_hostile(&o.faction, &c.faction) && world.clues.iter().any(|k| k.thief == o.id && !k.poison && k.solved_by.contains(&c.id))).map(|o| o.id.as_str()).collect();
    let caught = if thieves.is_empty() { String::new() } else { format!("; {} stole from you: capture leads them to any gaol", thieves.join(", ")) };
    if !foes.is_empty() {
        let spells = fight_spells(content, c);
        let open = if spells.is_empty() { String::new() } else { format!("; you may open with a spell: {}", spells.join(", ")) };
        out.push(Choice {
            label: format!("attack an enemy here; you alone{} would win against {}{band} {caught}{open}", if crate::combat::guards(world, content, &c.faction, &c.place, 0).is_empty() { "" } else { " (with your people's guards here)" }, foes.join("; ")),
            template: json!({"verb":"attack","target":"","stance":"steady","mercy":"rob"}),
            args: if spells.is_empty() { FOE_ARGS } else { FOE_SPELL_ARGS },
        });
    }
    // Severine tried to rob Gareth, lying senseless and robbed, three times in w1 session 504: the
    // one attack option listed him and came with mercy "rob" filled in.
    if !down.is_empty() {
        out.push(Choice {
            label: format!("finish an enemy lying senseless here, already beaten and robbed: {}", down.join(", ")),
            template: json!({"verb":"attack","target":"","stance":"steady","mercy":"capture"}),
            args: "target, mercy (kill | capture; capture binds them and leads them with you to a gaol)",
        });
    }
    out.extend(crate::mood::call_choice(world, content, c));
    // Blood owed by one not of an enemy people: an enemy is in the list above, marked in "here".
    for o in others.iter().filter(|o| world.masked(c, o).is_none() && !senseless(o) && !world.is_hostile(&o.faction, &c.faction) && !pass_binds(world, c, o)) {
        if let Some(g) = owes_blood(world, &c.id, &o.id) {
            let p = crate::combat::percent(crate::combat::chance(&[crate::combat::person(c, content, 0, "steady", ""), crate::combat::person(o, content, 1, "steady", "")]));
            out.push(Choice {
                label: format!("avenge {}: attack {} [{}], who owes you their blood (you would win {p}); no murder, but their kin will hold it against you", if g.victim == c.id { "your death".to_string() } else { world.char_name(&g.victim) }, o.name, o.id),
                template: json!({"verb":"attack","target":o.id,"stance":"steady","mercy":"kill"}),
                args: "stance (bold|steady|careful), mercy (spare|rob|kill|capture)",
            });
        }
    }
    let band = crate::creatures::band(world, &c.faction, &c.place);
    let people = |ids: &[String]| -> Vec<crate::combat::Fighter> { ids.iter().map(|b| crate::combat::person(&world.characters[b], content, 0, "steady", "")).collect() };
    let company = match band.len() {
        0 | 1 => "alone".to_string(),
        n => format!("with {} of yours here", n - 1),
    };
    // One option per kind and owner: twenty skeletons made twenty options (session 46).
    let here: Vec<&Creature> = world.creatures.iter().filter(|m| m.place == c.place && m.busy_until <= world.tick).collect();
    for (i, m) in here.iter().enumerate() {
        if here[..i].iter().any(|o| o.kind == m.kind && o.faction == m.faction) {
            continue;
        }
        let n = here.iter().filter(|o| o.kind == m.kind && o.faction == m.faction).count();
        let more = if n > 1 { format!(" ({n} here)") } else { String::new() };
        if let Some(d) = content.wild.get(&m.kind).filter(|_| m.faction.is_none()) {
            // A beast with the bait in one's pack and room for it at home may be won over instead.
            let stock = |t: &crate::content::TameDef| content.items.get(&t.into);
            if let Some(t) = d.tame.as_ref().filter(|t| bait_of(c, t).is_some() && (stock(t).is_some() || world.minion_room(&c.faction, content) > 0)) {
                let does = match stock(t) {
                    Some(i) if i.herd.is_some() => format!("a {} you lead home to your people's pens", i.name),
                    Some(i) => format!("a {} in your pack{}", i.name, ride_text(i)),
                    // "carries nothing" stood on every beast, and a boar worth only its keep went untamed
                    // 15 times at 80% beside Garrick (session 1731); a boar now roots for its people.
                    None => world.creature_kinds.get(&t.into).map_or(String::new(), |k| format!("it fights, guards and holds for you{}, carries {}, and eats {}{} a dawn", k.gathers.as_ref().filter(|g| !g.is_empty() && k.gather_rate > 0.0).map_or(String::new(), |g| format!(", and works your people's land by {} like a hand", g.join(", "))), if k.carry == 0 { "nothing".to_string() } else { k.carry.to_string() }, content.bag_text(&k.upkeep), k.upkeep_or.first().map_or(String::new(), |o| format!(" or {}", content.bag_text(o))))),
                };
                out.push(Choice {
                    label: format!("tame the {} #{} with {} as bait (2h; your husbandry {}: about {:.0}%; failing, {}; tamed, {does})", d.name, m.id, content.bag_text(bait_of(c, t).unwrap()), skill_level(c, "husbandry"), 100.0 * tame_odds(c, content, t.skill), if d.aggressive { "it mauls you" } else { "it eats the bait" }),
                    template: json!({"verb":"tame","target":format!("creature:{}", m.id)}),
                    args: "",
                });
            }
            let (verb, what) = if d.aggressive { ("fight", "dangerous") } else { ("hunt", "game") };
            out.push(Choice {
                label: format!("{verb} the {} #{}{more} ({what}; {company}: win {}; it drops {}{})", d.name, m.id, crate::combat::percent(crate::combat::chance(&[people(&band), vec![crate::combat::creature(world, content, m, 1)]].concat())), content.bag_text(&crate::creatures::drops(content, m)), crate::creatures::drops_text(content, &m.kind)),
                template: json!({"verb":"attack","target":format!("creature:{}", m.id)}),
                args: "",
            });
        }
        if let Some(f) = m.faction.as_deref().filter(|f| world.is_hostile(f, &c.faction)) {
            let holders = crate::creatures::holders(world, f, &c.place);
            let foes: Vec<&Creature> = if holders.contains(&m.id) { here.iter().copied().filter(|x| holders.contains(&x.id)).collect() } else { vec![*m] };
            let foes: Vec<crate::combat::Fighter> = foes.iter().map(|x| crate::combat::creature(world, content, x, 1)).collect();
            let p = crate::combat::chance(&[people(&[c.id.clone()]), foes.clone()].concat());
            let odds = if foes.len() > 1 { format!(" (they hold this place and fight together; you alone win {}, others here may join you)", crate::combat::percent(p)) } else { format!(" (you alone win {})", crate::combat::percent(p)) };
            out.push(Choice {
                label: format!("attack the enemy {} #{}{more}{odds}", m.kind, m.id),
                template: json!({"verb":"attack","target":format!("creature:{}", m.id),"stance":"steady","mercy":"rob"}),
                args: FIGHT_ARGS,
            });
        }
    }
}

/// The goods of `fid`'s store, dearest first, and the worth of the 8 a raider carries off.
pub fn store_take<'a>(world: &'a World, content: &Content, fid: &str) -> (Vec<(&'a String, u32)>, u32) {
    let value = |k: &str| content.items.get(k).map_or(0, |d| d.value);
    let mut goods: Vec<(&String, u32)> = world.factions[fid].stockpile.iter().filter(|(k, n)| **n > 0 && value(k) > 0).map(|(k, n)| (k, *n)).collect();
    goods.sort_by_key(|(k, n)| (std::cmp::Reverse(value(k)), std::cmp::Reverse(*n)));
    let (mut worth, mut left) = (0, 8);
    for (k, n) in &goods {
        let t = (*n).min(left);
        worth += t * value(k);
        left -= t;
    }
    (goods, worth)
}

/// What a won raid carries off, as its option tells it: 8 goods a raider, dearest first, and a
/// twentieth of the treasury each. With every treasury near 0 the options named only "a twentieth
/// of their 1 coins" while the stores held tens of thousands in goods, and 1 raid was made in a
/// session (w1, session 1517).
pub fn raid_prize(world: &World, content: &Content, fid: &str) -> String {
    let f = &world.factions[fid];
    let value = |k: &str| content.items.get(k).map_or(0, |d| d.value);
    let (goods, worth) = store_take(world, content, fid);
    let top: Vec<String> = goods.iter().take(3).map(|(k, n)| format!("{n} {} {}c", content.item_name(k), value(k))).collect();
    let share = f.treasury * RAID_TAKE / 100;
    match (top.is_empty(), share) {
        (true, 0) => "their store and treasury bare, nothing to take".into(),
        (true, s) => format!("their store bare, {s} coins of their treasury shared among you"),
        (false, 0) => format!("each raider carries off 8 goods, dearest first (their {}: some {worth} coins' worth)", top.join(", ")),
        (false, s) => format!("each raider carries off 8 goods, dearest first (their {}: some {worth} coins' worth), and {s} coins of their treasury shared among you", top.join(", ")),
    }
}

/// Stealing, poisoning and raiding here.
pub(super) fn crime_choices(world: &World, content: &Content, c: &Character, out: &mut Vec<Choice>) {
    let others = present(world, &c.id);
    if let Some(fid) = arson_target(world, content, c) {
        let p = slip_chance(world, content, &[c], &fid, &c.place, &crate::creatures::band(world, &fid, &c.place));
        let f = &world.weather.fire;
        out.push(Choice {
            label: format!("set fire to {}'s home here with your {} (1h, used up): unseen {p} times in 100, it burns their buildings and store up to {}h unless {} hours of hands douse it, and in its smoke thieves are seen half as often; seen, it is stamped out and you are known for a week", world.people_name(&fid), content.item_name(&firepot(c, content).unwrap_or_default()), f.hours, f.hands),
            template: json!({"verb":"arson"}),
            args: "",
        });
    }
    // A people whose creed forbids it never rob each other or their own store (the Brotherhood of Thieves).
    let locked = |fid: &str| picks(c, content).is_none() && store_lock(world, content, fid).is_some();
    let stores: Vec<(&String, &Faction)> = world.factions.iter().filter(|(fid, f)| f.home == c.place && !spared_people(world, content, c, fid) && !world.hideout(fid, &c.place)).collect();
    // Only a store a thief can find is offered: Roadman, told his picks would lift 162 items from
    // "the stockpile" at the Stair, tried the Brotherhood's hideout for the stolen chart piece (session 1239).
    let stockpile_here = !stores.is_empty();
    // A padlocked store is not a target without lockpicks: listed as one, Slimey,
    // Alban and Adanneon tried the Wardens' padlock 12 times (session 252).
    // One carrying nothing a hand finds is no mark: Corvin and Seraphine reached 9 times into gaoled
    // Beard's emptied pack in session 2568 ("find nothing worth taking", 27 since tick 230000).
    let from: Vec<String> = others.iter().filter(|o| !spared(world, content, c, o) && (o.coins > 0 || exposed(&o.inventory, content).values().any(|n| *n > 0))).map(|o| if picks(c, content).is_none() && coffer(o, content).is_some() { format!("{} (coins in a coffer: lockpicks only)", o.id) } else if purse_cut(c, content, o.coins) > haul(c, content, 1).1 { format!("{} (a heavy purse: up to {} coins)", o.id, purse_cut(c, content, o.coins)) } else { o.id.clone() })
        .chain(stores.iter().filter(|(fid, _)| !locked(fid)).map(|(fid, _)| fid.to_string()))
        .collect();
    let mut padlocked: Vec<String> = stores.iter().filter(|(fid, _)| locked(fid)).map(|(_, f)| stockpile_of(&f.name)).collect();
    // Others' homes here open to lockpicks only.
    let homes: Vec<(u64, String)> = world.places[&c.place].buildings.iter()
        .filter(|b| content.buildings.get(&b.kind).is_some_and(|d| d.stash > 0))
        .filter_map(|b| Some((b.id, world.characters.get(b.owner.as_deref()?)?)))
        .filter(|(_, o)| o.id != c.id && !spared(world, content, c, o) && !spared_people(world, content, c, &o.faction) && (o.faction == c.faction || !world.hideout(&o.faction, &c.place)))
        .map(|(id, o)| (id, format!("{}'s home", o.name))).collect();
    let mut from = from;
    // A lord's keep here: what its dead dragged off, lifted unseen or not at all.
    from.extend(world.creatures.iter().filter(|m| m.faction.is_none() && m.place == c.place && keeper(content, &m.kind)).filter_map(|m| {
        let held: Bag = m.carrying.iter().filter(|(k, n)| **n > 0 && (content.items.contains_key(*k) || *k == COINS)).map(|(k, n)| (k.clone(), *n)).collect();
        (!held.is_empty()).then(|| format!("{} (its keep: {}; seen, it falls on you)", m.kind, content.bag_text(&held)))
    }));
    match picks(c, content) {
        Some(_) => from.extend(homes.iter().map(|(id, n)| format!("#{id} ({n})"))),
        // Every home's owner named made the steal option the longest one (400 characters, session 531).
        None if homes.len() == 1 => padlocked.push(homes[0].1.clone()),
        None if !homes.is_empty() => padlocked.push(format!("the {} homes here", homes.len())),
        None => {}
    }
    // Not offered at all until the nerve returns; in the first lab run Wren emptied a treasury in five straight hours.
    if world.tick >= steal_again(content, c) && !from.is_empty() {
        let picked = match picks(c, content).filter(|_| stockpile_here) {
            Some((k, n)) => {
                let (i, m) = haul(c, content, n);
                format!("; with your {} up to {i} items or {m} coins from the stockpile, lost if caught", content.item_name(&k))
            }
            None => String::new(),
        };
        let picked = match picks(c, content) {
            Some(_) => format!("{picked}; your picks open a padlock {:.0}% of the time", 100.0 * pick_odds(c, content, 0)),
            None => picked,
        };
        let watched: Vec<String> = stores.iter().copied().filter(|(fid, _)| **fid != c.faction).filter(|(fid, _)| {
            world.creatures.iter().any(|m| m.faction.as_deref() == Some(fid.as_str()) && m.place == c.place && (m.order == crate::state::Order::Guard || m.order == crate::state::Order::Hold { place: c.place.clone() }))
                || world.places[&c.place].buildings.iter().any(|b| b.faction.as_deref() == Some(fid.as_str()) && (b.kind == "watchtower" || b.kind == "lookout"))
        }).map(|(_, f)| stockpile_of(&f.name)).collect();
        let picked = if watched.is_empty() { picked } else { format!("{picked}; {} is watched by guards or a tower, awake or not", watched.join(" and ")) };
        let picked = if padlocked.is_empty() { picked } else { format!("{picked}; padlocked, only lockpicks open them: {}", padlocked.join(", ")) };
        // Robbing kin is the one theft whose cost one's own people make felt (session 1802).
        let kin_home = |id: &u64| world.places[&c.place].buildings.iter().any(|b| b.id == *id && b.owner.as_ref().and_then(|o| world.characters.get(o)).is_some_and(|o| o.faction == c.faction));
        let kin = others.iter().any(|o| o.faction == c.faction && !spared(world, content, c, o)) || stores.iter().any(|(fid, _)| **fid == c.faction) || homes.iter().any(|(id, _)| kin_home(id));
        let picked = if kin { format!("{picked}; your own: caught or traced, your people's store shuts to you 14 days") } else { picked };
        let hoard = world.factions.iter().find(|(fid, f)| f.home == c.place && crate::wyrm::of_people(world, fid).is_some()).map(|(fid, f)| (fid, f.treasury));
        let (i, m) = haul(c, content, 1);
        let picked = if picked.is_empty() { String::new() } else { format!(" ({})", picked.trim_start_matches("; ")) };
        // The hoard's own cut leads: told "steal up to 75 coins" with the hoard's 5,721 in brackets after,
        // Corvin lifted 39 and Rufus 50 of 264,000, though a lift wakes it as often whatever it takes (session 1608).
        let label = match hoard.filter(|(fid, _)| from.contains(fid)) {
            Some((fid, t)) => {
                let chart = (1..=7).filter(|n| world.factions[fid].stockpile.get(&crate::wyrm::chart_item(*n)).is_some_and(|k| *k > 0)).count();
                let chart = if chart > 0 { format!(", {chart} pieces of the Wardens' Chart on it") } else { String::new() };
                let rest: Vec<&String> = from.iter().filter(|o| *o != fid).collect();
                let rest = if rest.is_empty() { String::new() } else { format!("; or up to {i} items or {m} coins from {}", rest.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")) };
                format!("steal up to {} coins or {i} items a lift here from {fid}, the wyrm's hoard ({t} coins{chart}; a lift may wake it, a great one no likelier than a small){rest}{picked}", hoard_cut(c, content, t))
            }
            // Thieves reached for coins in some 20 of 25 thefts (6-77 each) while the 3 blind reaches
            // for goods took masterworks (chat note 501.1, Days 6759-6819).
            None => format!("steal up to {i} goods ({{}} lifts the dearest there, mostly worth far more than coins) or {m} coins here from {}{picked}", from.join(", ")),
        };
        // Thieves named the absent (18 times) and stockpiles elsewhere (11) in sessions 163-165.
        out.push(Choice {
            // How often and how one is caught is the night's to tell (253 characters a prompt, 0.3% picked, w1 sessions 740-746).
            label,
            template: json!({"verb":"steal","from":"","items":{}}),
            args: "from (character or faction id, or a home's #id), items {\"<item>\": n, \"coins\": n} or {}",
        });
    }
    // In sessions 440-441 the Brotherhood drugged its own Velora 14 times, then could not rob her.
    let marks: Vec<&str> = others.iter().filter(|o| world.has_needs(o) && !o.asleep && !spared(world, content, c, o)).map(|o| o.id.as_str()).collect();
    let eaters = !marks.is_empty();
    let marks = marks.join(", ");
    // The template names the poison: without it the first dose in the pack was used, and a sleeping draught sorts before it.
    // Told "they only fall sick", the valley's best poisoner passed it 5 times in session 1803 (none in
    // 20 sessions) with nightshade in his pack, though one dose leaves the hale at 10 health and any fight lost.
    let fresh: Vec<&str> = others.iter().filter(|o| world.has_needs(o) && !o.asleep && !o.dosed && !spared(world, content, c, o)).map(|o| o.id.as_str()).collect();
    if let Some(k) = c.inventory.keys().find(|k| content.items.get(*k).is_some_and(|d| d.harm > 0)).filter(|_| !fresh.is_empty()) {
        let marks = fresh.join(", ");
        let harm = (content.items[k].harm as f64 * (1.0 + 0.05 * skill_level(c, "poisoning") as f64)).round();
        out.push(Choice {
            label: format!("slip {} into the food of someone here ({marks}) (unseen: -{harm} health, down to 10 at worst from above half, 1 if senseless; so weak, they lose a fight or a backstab to you after; each onlooker awake may catch you)", content.item_name(k)),
            template: json!({"verb":"poison","target":"","item":k}),
            args: "target (character id), item",
        });
    }
    let dead: Vec<&str> = others.iter().filter(|o| !world.has_needs(o) && !o.asleep && !spared(world, content, c, o)).map(|o| o.id.as_str()).collect();
    if let Some(k) = c.inventory.keys().find(|k| content.items.get(*k).is_some_and(|d| d.stills)).filter(|_| !dead.is_empty()) {
        out.push(Choice {
            label: format!("still one of the dead here ({}) with {} (they lie {}h seeing nothing; then rob or bind them)", dead.join(", "), content.item_name(k), content.items[k].sleep),
            template: json!({"verb":"poison","target":"","item":k}),
            args: "target (character id), item",
        });
    }
    if let Some(k) = c.inventory.keys().find(|k| content.items.get(*k).is_some_and(|d| d.sleep > 0 && !d.stills)).filter(|_| eaters) {
        let d = &content.items[k];
        let needle = if c.inventory.keys().any(|n| content.items.get(n).is_some_and(|i| i.needle)) { ", pricked in by your needle: half as often seen" } else { "" };
        out.push(Choice {
            label: format!("drug someone here ({marks}) with {}{needle} (they sleep {}h, seeing nothing; then steal from them or their stockpile with fewer eyes awake)", d.name, d.sleep),
            template: json!({"verb":"poison","target":"","item":k}),
            args: "target (character id), item",
        });
    }
    if let Some(k) = c.inventory.keys().find(|k| content.items.get(*k).is_some_and(|d| d.fever)).filter(|_| eaters) {
        out.push(Choice {
            label: format!("sicken someone here ({marks}) with {} (fever for {}h, -{} health an hour until someone tends it; spreads to those sleeping beside them; a fever ward keeps it off)", content.item_name(k), content.fever.hours, content.fever.harm),
            template: json!({"verb":"poison","target":"","item":k}),
            args: "target (character id), item",
        });
    }
    if let Some(k) = c.inventory.keys().find(|k| content.items.get(*k).is_some_and(|d| d.loosens > 0)).filter(|_| eaters) {
        out.push(Choice {
            label: format!("loosen the tongue of someone here ({marks}) with {} (for {}h prying into them hardly fails, is never caught and finds more, and a sermon in a church may win them from any faith)", content.item_name(k), content.items[k].loosens),
            template: json!({"verb":"poison","target":"","item":k}),
            args: "target (character id), item",
        });
    }
    let helpless: Vec<&str> = others.iter().filter(|o| (o.asleep || senseless(o)) && fettered_by(world, o).is_none() && !pass_binds(world, c, o)).map(|o| o.id.as_str()).collect();
    if let Some((k, h)) = binds(c, content).filter(|_| !helpless.is_empty()) {
        out.push(Choice {
            label: format!("bind someone here asleep or senseless ({}) in your {}: they cannot travel for {h}h unless you strike them off or someone with picks frees them; name your price for their freedom", helpless.join(", "), content.item_name(&k)),
            template: json!({"verb":"fetter","target":""}),
            args: "target (character id)",
        });
    }
    let lying: Vec<&str> = others.iter().filter(|o| (o.asleep || senseless(o)) && !pass_binds(world, c, o)).map(|o| o.id.as_str()).collect();
    // Session 2047: no one ever branded (0 in 20 sessions) while 25 irons lay on five markets and no
    // pack held one; an iron in the store or for sale here is taken or bought as it is pressed.
    if let Some((k, _, hand)) = good_at_hand(world, content, c, |d| d.brands).filter(|_| !lying.is_empty()) {
        let k = match hand {
            "store" => format!("{} from your people's store", content.item_name(&k)),
            "market" => format!("{} bought here for {} coins", content.item_name(&k), crate::economy::asks(world, content, &c.place, &k)),
            _ => content.item_name(&k),
        };
        out.push(Choice {
            label: format!("brand someone here asleep or senseless ({}) with a {k}: all who meet them take them for a caught thief for a week, guilty or not; the burn wakes a sleeper", lying.join(", ")),
            template: json!({"verb":"brand","target":""}),
            args: "target (character id)",
        });
    }
    // A thief one has worked out may be seized anywhere for the goods they still carry, and held
    // where a gaol stands: with a gaol only at the Stair, a thief worked out elsewhere walked off
    // with the goods (the Brotherhood's proposal, session 1659).
    let wanted: Vec<&str> = others.iter().filter(|o| world.masked(c, o).is_none() && o.gaoled <= world.tick && !in_sanctuary(o) && !pass_binds(world, c, o) && world.clues.iter().any(|k| k.thief == o.id && !k.poison && k.solved_by.contains(&c.id))).map(|o| o.id.as_str()).collect();
    if !wanted.is_empty() {
        let company = others.iter().filter(|o| !o.asleep && o.faction == c.faction && world.clues.iter().any(|k| wanted.contains(&k.thief.as_str()) && k.solved_by.contains(&o.id))).count();
        let gaol = gaol_at(world, content, &c.place).map_or(String::new(), |(_, d)| format!(" and put them in the {}, for longer the more they took", d.name));
        out.push(Choice {
            label: format!("seize a thief you have worked out ({}): take back what of it they still carry{gaol}; awake and unbound they may slip away, {}", wanted.join(", "), if company > 0 { format!("less likely with {company} of your people here who know it too") } else { "less likely with more of your people beside you".to_string() }),
            template: json!({"verb":"arrest","who":""}),
            args: "who (character id)",
        });
    }
    for (t, by, goods) in alarms(world, content, c).into_iter().take(2) {
        let at = if t.place == c.place { "here".to_string() } else { format!("at {} ({}h)", world.place_name(&t.place), world.road_hours(&c.place, &t.place)) };
        out.push(Choice {
            label: format!("answer the alarm: help {by}, who worked it out, take back {goods} from {} [{}], {at}", t.name, t.id),
            template: json!({"verb":"alarm","thief": t.id}),
            args: "",
        });
    }
    // The gaol here: free those held in it, or bring in a captive.
    if let Some((_, d)) = gaol_at(world, content, &c.place) {
        let held: Vec<String> = others.iter().filter(|o| o.gaoled > world.tick).map(|o| format!("{} until {}, bail {}", o.id, clock(o.gaoled), o.bail)).collect();
        let lockpicks = picks(c, content).is_some();
        if !held.is_empty() {
            let brk = if lockpicks { format!("; or (bail false) break them out with your lockpicks, your odds {:.0}%, caught at it and you may be held instead", 100.0 * pick_odds(c, content, 0)) } else { String::new() };
            out.push(Choice {
                label: format!("free someone held in the {} ({}): pay their bail to its people (you have {} coins){brk}", d.name, held.join("; "), c.coins),
                template: json!({"verb":"free","who":"","bail":true}),
                args: if lockpicks { "who (character id), bail (true or false)" } else { "who (character id)" },
            });
        }
    }
    // A captive is handed over at a gaol of one's own, a friend's or an ally's; away from one, the
    // nearest is a road off (bound thieves walked free when no gaol stood where they were seized).
    let led: Vec<String> = captives(world, &c.id).into_iter().filter(|o| !wanted.contains(&o.as_str())).collect();
    if !led.is_empty() {
        let keeper = gaol_at(world, content, &c.place).filter(|(b, _)| b.faction.as_deref().is_some_and(|k| welcomes(world, &c.faction, k)));
        if let Some((b, d)) = keeper {
            out.push(Choice {
                label: format!("hand over your captive ({}) to the {} of {}: held there, for ransom or their theft", led.join(", "), d.name, world.people_name(b.faction.as_deref().unwrap_or_default())),
                template: json!({"verb":"arrest","who":""}),
                args: "who (character id)",
            });
        } else if let Some((p, h, g)) = nearest_gaol(world, content, c) {
            out.push(Choice { label: format!("lead your captive ({}) to the {g} at {} ({h}h) to hand them over", led.join(", "), world.place_name(&p)), template: json!({"verb":"move","to":p}), args: "" });
        }
    }
    let bound: Vec<&str> = others.iter().filter(|o| fettered_by(world, o).is_some_and(|by| by == c.id || picks(c, content).is_some())).map(|o| o.id.as_str()).collect();
    if !bound.is_empty() {
        out.push(Choice {
            label: format!("take the fetters off someone here ({}): your own you strike off, another's you pick", bound.join(", ")),
            template: json!({"verb":"fetter","target":""}),
            args: "target (character id)",
        });
    }
    // Severine raided Ashford seven times at ~25 against ~120 though the odds
    // were on the option (lab, Day 241): a raid no roll can win is not offered.
    if let Some((fid, atk, def, _, _)) = raid_sides(world, content, c, &c.place).filter(|(_, a, d, _, _)| raid_chance(*a, *d) >= RAID_FLOOR && world.tick >= steal_again(content, c)) {
        let treasures: Vec<String> = world.factions[&fid].stockpile.iter().filter(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.renown > 0)).map(|(k, _)| k.clone()).collect();
        let treasures = if treasures.is_empty() { String::new() } else { format!(" (their treasures: {}; name them in want and they go first)", treasures.join(", ")) };
        // Mordekai raided Ashford seven times at ~25 against ~210 and died of it
        // (w1, tick 3308): the odds and the wound must be on the option.
        let mut over = ladder(c, content).into_iter().chain(firepot(c, content)).map(|l| format!(" (your {} takes you past their walls and is used up)", content.item_name(&l))).collect::<String>();
        if let Some(r) = ram(c, content).filter(|_| world.strongest_wall(&c.place, content).is_some()) {
            over += &format!(" (your {} batters their strongest wall a level down, win or lose, and splits)", content.item_name(&r));
        }
        let feud = feud(world, c, &fid).filter(|_| !world.at_odds(&c.faction, &fid));
        if let Some(g) = &feud {
            over += &format!(" (no war needed: it takes at most {} coins' worth, what is left of {})", g.left(), g.what(world));
        } else if !world.at_odds(&c.faction, &fid) {
            over += " (masked, no war needed: only your masked people here join; the blame falls on your mask's people unless one awake sees through)";
        }
        out.push(Choice {
            label: format!("raid this settlement's stockpile with your people here: your side {atk} vs their defense {def}{over}: you win {} times in 100, {}{treasures}, and one of their people's secrets; {}; then no theft for a while", raid_chance(atk, def), raid_prize(world, content, &fid), raid_cost(world, content, c, &c.place, atk, def)),
            template: json!({"verb":"raid","want":{}}),
            args: "want {\"<item>\": n} (optional)",
        });
    }
    if world.tick < steal_again(content, c) {
        return;
    }
    for (fid, i) in wagons_passing(world, c) {
        let (company, atk, def) = waylay_sides(world, content, c, &fid, i);
        let w = &world.factions[&fid].wagons[i];
        let goods: u32 = w.cargo.values().chain(w.wares.values()).chain(w.sent.values()).sum();
        let side = if company.len() > 1 { "you and your people here" } else { "you" };
        out.push(Choice {
            label: format!("waylay {}'s wagon on the road here ({} coins, {goods} goods; {side} {atk} vs its drivers and guards {def}: you win {} in 100): its purse shared among you, its goods left on the road; a loss costs each {RAID_LOSS} health; they learn whose people (or mask's) did it (seen: claimed of your people)", world.factions[&fid].name, w.purse, waylay_chance(atk, def)),
            template: json!({"verb":"waylay","wagon":fid}),
            args: "",
        });
    }
    let kit_ids = store_siege_kit(world, content, c);
    let pot = firepot(c, content).or_else(|| kit_ids.iter().find(|k| content.items[*k].burns).cloned()).map_or(String::new(), |k| format!("; unseen, your {} goes to their roofs as you creep out", content.item_name(&k)));
    let kit: Vec<String> = kit_ids.iter().map(|k| content.item_name(k)).collect();
    let kit = if kit.is_empty() { String::new() } else { format!(", your store's {} over its walls", kit.join(" and ")) };
    for (home, road) in steal_in_targets(world, content, c) {
        let Some((fid, atk, asleep, def)) = raid_by_dark(world, content, c, &home) else { continue };
        let slip = slip_by_dark(world, content, c, &home);
        let war = foe_of(world, c, &fid);
        if (!war || raid_chance(atk, asleep) < RAID_FLOOR) && slip < RAID_FLOOR {
            continue;
        }
        let wear = if war || world.guise(c).is_some() { "" } else { ", your mask put on as you set out" };
        // Seen at peace, a thief is named and held, not fought: the steal-in is only as good as its stealth.
        let seen = if war { format!("you fight: your side {atk} vs {asleep} if its folk sleep then, {def} if those awake now stand: you win {} or {} times in 100; {}", raid_chance(atk, asleep), raid_chance(atk, def), raid_cost(world, content, c, &home, atk, asleep)) } else { "the masks come off, you take nothing and are known as thieves a week, held where a gaol stands".into() };
        // The Pact saw this at 100 and 100 in 100 for days and kept "every guard home", none told the
        // march leaves its minions on guard nor that each raider pockets ~3,100 coins (w1, session 1373).
        let prize = match feud(world, c, &fid).filter(|_| !world.at_odds(&c.faction, &fid)) {
            Some(g) => format!("you carry off at most {} coins' worth, what is left of {} (no war needed)", g.left(), g.what(world)),
            None => raid_prize(world, content, &fid),
        };
        out.push(Choice {
            label: format!("set out now with your {}people here to steal in on {} by dark ({road}h with any wait for dusk{wear}, past its guards' toll{kit}; your minions stay on guard at home): you creep in unseen {slip} times in 100 if its folk sleep{}, and with no blow struck {prize}{pot}; seen, {seen}", if war { "" } else { "masked " }, world.factions[&fid].name, bolted_text(world, &fid)),
            template: json!({"verb":"raid","on":home,"want":{}}),
            args: "want {\"<item>\": n} (optional)",
        });
    }
}

/// Orders for the minions one commands.
pub(super) fn command_choices(world: &World, content: &Content, c: &Character, out: &mut Vec<Choice>) {
    // Severine re-sent the same hold eight times, Raivo six (sessions 163-165).
    // Give each standing order once, with the numbers of each kind following it.
    let mut now = BTreeMap::new();
    let mut kinds = BTreeSet::new();
    for m in world.creatures.iter().filter(|m| commands(world, c, m)) {
        kinds.insert(&m.kind);
        let name = world.creature_kinds.get(&m.kind).map_or(&m.kind, |k| &k.name);
        let group = now.entry(order_text(world, content, &m.order)).or_insert_with(BTreeMap::new);
        *group.entry(name).or_insert(0) += 1;
    }
    if !now.is_empty() {
        let now: Vec<String> = now.iter().map(|(order, group)| {
            let units = group.iter().map(|(kind, n)| format!("{n} {kind}")).collect::<Vec<_>>().join(", ");
            format!("{order}: {units}")
        }).collect();
        // Old Dirty Bastard sent a tamed boar and bear to gather wheat three times (session 726)
        // under "gather (...the wits for: tamed boar )": beasts gather nothing, so gather is not offered.
        // 392 orders failed in sessions 1446-1494, 95 for goods the store held 30 of already and
        // 55 for goods beyond the minions' wits, the option naming their wits but never a target:
        // name the place+item pairs they can gather and the store lacks, as the failure did.
        let gather = if kinds.iter().filter_map(|k| world.creature_kinds.get(*k)).all(|k| k.gathers.as_ref().is_some_and(|g| g.is_empty())) {
            String::new()
        } else {
            let wants = minion_wants(world, content, c, "");
            if wants.is_empty() {
                "gather (place+item, no new targets suggested), ".into()
            } else {
                format!("gather (place+item; your stores lack {}), ", wants.join(", "))
            }
        };
        out.push(Choice {
            // Mordekai re-sent standing orders "so as not to waste the hour" (10-15 failures a session);
            // under "orders stand" 655 of 961 refusals in sessions 2093-2128 restated the very order standing.
            label: format!("command your minions (now: {}; they keep at it unasked: order only to change it): {gather}guard (place), mend, patrol (at war), raid (enemy home), idle, dismiss", now.join("; ")),
            template: json!({"verb":"command","order":"","place":"","item":"","count":0}),
            args: if kinds.len() > 1 { "order, place, item, count (minions, 0 = all), kind" } else { "order, place, item, count (minions, 0 = all)" },
        });
    }
}

/// Where to travel, and the wild country to explore.
pub(super) fn travel_choices(world: &World, content: &Content, c: &Character, out: &mut Vec<Choice>) {
    let place = &world.places[&c.place];
    let aims = aims_with_whisper(c);
    let hours = world.distances(&c.place, &c.id);
    let mut dests: Vec<(u64, String)> = world
        .places
        .keys()
        .filter(|p| **p != c.place)
        .filter_map(|p| hours.get(p).map(|&h| (ride_hours(world, content, c, h), p.clone())))
        .collect();
    dests.sort();
    if !dests.is_empty() {
        // Raivo, the one who hunts the dead, walked Old Barrow and the Kings' Barrow
        // empty while a ghoul, drowned, trolls and an ashen sat unfought (session 159).
        let mine = strength(c, content);
        // The Kings' Reckoner sat on 3650 coins an hour from Ashford, told to every people, and nobody
        // went (sessions 530-532): too strong for one, it was not listed, and its hoard was never named.
        let hoarder = |m: &Creature| m.faction.is_none() && content.wild.get(&m.kind).is_some_and(|d| d.hoards && d.aggressive);
        // Keyed (your kind, game to hunt, what): six grey whales calved unhunted 2h from the League,
        // whose Vittoria lives to hunt one, as the line named only what fights (sessions 1496-1502).
        let beasts = |p: &str| {
            let mut b: BTreeMap<(bool, bool, String), u32> = BTreeMap::new();
            for m in world.creatures.iter().filter(|m| m.place == p && m.faction.is_none()) {
                let risky = |d: &crate::content::WildDef| crate::creatures::odds(mine, d.strength) == "risky";
                if let Some(d) = content.wild.get(&m.kind).filter(|d| d.game && !d.aggressive && d.strength >= 15) {
                    let band = if risky(d) { ", too strong for one: hunt it with others" } else { "" };
                    *b.entry((false, true, format!("{}{band}", d.name))).or_default() += 1;
                } else if let Some(d) = content.wild.get(&m.kind).filter(|d| d.aggressive && (d.hoards || d.drags > 0.0 || !risky(d))) {
                    let band = if risky(d) { ", too strong for one: go with others, who share its coins alike" } else { "" };
                    let hoard = if d.drags > 0.0 { format!(" keeping {} dragged from the homes{band} (or a thief's to lift unseen)", content.bag_text(&m.carrying)) } else { m.carrying.get(COINS).filter(|_| d.hoards).map_or(String::new(), |n| format!(" hoarding {n} coins{band}{}", if d.keeps { ", or a thief's to lift," } else { "" })) };
                    let sick = if m.sickened_until > world.tick { format!(" (sick with bane until {})", clock(m.sickened_until)) } else { String::new() };
                    *b.entry((d.species == c.species, false, format!("{}{sick}{hoard}", d.name))).or_default() += 1;
                }
            }
            b
        };
        // Alban, health 17 and 60h awake, read "The King's Saw-Mill 1h (1 corsair, 2 drowned one to
        // fight)" by his strength unhurt, walked back from the Crowfield eight times in a day and was
        // beaten each time (session 2696): say when one's odds as one is now, wounds and weariness told, are poor.
        let me = crate::combat::person(c, content, 0, "steady", "");
        let beaten = |p: &str| world.creatures.iter().filter(|m| m.place == p && m.faction.is_none())
            .filter(|m| content.wild.get(&m.kind).is_some_and(|d| d.aggressive && !d.bounty && d.species != c.species))
            .any(|m| crate::combat::chance(&[me.clone(), crate::combat::creature(world, content, m, 1)]) < 0.3);
        let fight = |p: &str| {
            let all = beasts(p);
            let list = |kin: bool, game: bool| all.iter().filter(|((k, g, _), _)| *k == kin && *g == game).map(|((_, _, w), n)| format!("{n} {w}")).collect::<Vec<_>>().join(", ");
            let foes = list(false, false);
            let to_fight = if !foes.is_empty() && beaten(p) { " to fight, too strong for you now" } else { " to fight" };
            let parts: Vec<String> = [(foes, to_fight), (list(false, true), " to hunt"), (list(true, false), ": your kind, they leave you be")]
                .into_iter()
                .filter(|(l, _)| !l.is_empty())
                .map(|(l, t)| format!("{l}{t}"))
                .collect();
            if parts.is_empty() { String::new() } else { format!(" ({})", parts.join("; ")) }
        };
        let hunts: Vec<&String> = dests.iter().map(|(_, p)| p).filter(|p| !beasts(p).is_empty()).take(3).collect();
        // Eight nearest ran the line to 420 characters (Nov 2 2026): five, and the way home.
        let home = world.factions.get(&c.faction).map_or(String::new(), |f| f.home.clone());
        // Nick's band against the Stair, 14h off, found it among "62 places farther" (session 1295).
        let foe = world.band_of(&c.id).filter(|b| b.leader == c.id).map(|b| world.foe_place(&b.target));
        // Hester at Ashford saw all 27 places to 12h away every hour. The nearest,
        // those her plan or goals name, or the nearest beasts to fight are listed. What lies on the
        // ground is known by going there (every pile in the valley stood here, 900 characters, after
        // the ruins of session 484); the need lines name the piles one saw.
        // The Weir-Wife's needle and the Salamander's tongs lay unfound 15-35 sessions (2251), told only
        // in the night's relics roll, while Seraphine (exploring 65) searched the spent Ashen Ruins a
        // dozen times: the day names where a relic lies that one's own exploring can find.
        let relic = |p: &str| untold_relic(world, content, p).filter(|r| r.min_skill <= explore_level(c, content, &world.places[p].kind)).map_or(String::new(), |r| format!(" ({} lies hidden here, for your exploring)", content.item_name(&r.item)));
        let (near, far): (Vec<_>, Vec<_>) = dests.iter().enumerate().partition(|(i, (_, p))| {
            *i < 5 || **p == home || foe.as_ref() == Some(p) || hunts.contains(&p) || world.creatures.iter().any(|m| m.place == **p && hoarder(m)) || aims.contains(p.as_str()) || aims.contains(&world.place_name(p).to_lowercase()) || !relic(p).is_empty()
        });
        let held = |p: &str| crate::creatures::held_against(world, c, p).map_or(String::new(), |(n, f)| format!(" ({n} of {f} hold it against you)"));
        let list: Vec<String> = near.iter().map(|(_, (h, p))| format!("{} {h}h{}{}{}", world.place_name(p), fight(p), relic(p), held(p))).collect();
        let far = if far.is_empty() { String::new() } else { format!(", or {} places farther (name any)", far.len()) };
        // Björn set off 6h to Old Barrow at hunger 69 with no food, was beaten down there and starved (session 241).
        // Vaelith, robbed of their water at hunger 46, saw no warning and set off 22h with neither (session 914).
        // Stellari, health 17 and no food, set off 32h home to Isola Ardente told only "starving in
        // about 23h", and died on the road (session 1554): name the listed places one would not reach.
        let longest = near.iter().map(|(_, (h, _))| *h as f32).fold(24.0, f32::max);
        let warn = if let Some((hours, what)) = want_in(world, content, c, longest) {
            let beyond: Vec<String> = near.iter().filter(|(_, (h, _))| *h as f32 > hours).map(|(_, (h, p))| format!("{} {h}h", world.place_name(p))).collect();
            let past = if beyond.is_empty() { String::new() } else { format!("; you would be starving, every skill at half, on the road to {}", beyond.join(", ")) };
            // Enna Holt, starving with bread 2h off, was told a fall on the road leaves little to
            // live on; she rested four times, slept and died (session 481).
            if hours < 6.0 { format!(" (you carry no {what} and are starving: get {what} here or go to the nearest now; till then every skill counts at half)") } else if hours >= 24.0 && beyond.is_empty() { String::new() } else { format!(" (WARNING: you carry no {what}; you will be starving in about {hours:.0}h awake, every skill at half; take some first{past})") }
        } else {
            String::new()
        };
        // Leaving home the engine packs gear, food, coins and what is ordered there; the rest stays.
        let store = world.factions.get(&c.faction).is_some_and(|f| f.home == c.place && !f.stockpile.is_empty() && world.tick >= c.barred);
        let stored = store || own_goods(world, c).len() > c.inventory.keys().filter(|k| *k != COINS).count();
        let carry = match (store, stored) {
            (true, _) => " (carry {good: n} from home and store)",
            (_, true) => " (carry {good: n} from home)",
            _ => "",
        };
        out.push(Choice {
            label: format!("travel to {}{far}{warn}{carry}", list.join(", ")),
            template: json!({"verb":"move","to":""}),
            args: if stored { "to, carry" } else { "to" },
        });
    }
    // Raivo tried to explore Old Barrow three times with no food for the road (lab).
    let supplied = road_fed(world, content, c);
    let cost = road_cost(world, c);
    // A hidden home beyond counts too: the way to the Old Wyrm's lair is found from the Kings' Barrow.
    let (roads, homes) = unknown_roads(world, &c.id, &c.place);
    if supplied && sea_open(world, content, c, &c.place) {
        out.push(Choice {
            label: format!("explore the sea beyond {} in your ship (4h, {cost}; {} finds left out there: an island no one knows, or a wreck; your seafaring, your ship's pace and a sounding reel find more)", place.name, sea_left(world, content, &c.place)),
            template: json!({"verb":"explore"}),
            args: "",
        });
    } else if supplied && (!roads.is_empty() || !homes.is_empty()) {
        out.push(Choice {
            label: format!("explore the wild beyond {} (4h, {cost})", place.name),
            template: json!({"verb":"explore"}),
            args: "",
        });
    } else if supplied && (finds_left(world, content, &c.place) > 0 || untold_relic(world, content, &c.place).is_some()) {
        out.push(Choice {
            label: format!(
                "explore the country around {} (4h; takes {cost}; {} finds still hidden here: {}a shorter road, a vein{} or a lost cache; your exploring {} with your kit finds rarer things the higher it is; a wayfinder's kit, chart or lodestone needle adds to it{})",
                place.name,
                finds_left(world, content, &c.place),
                untold_relic(world, content, &c.place).map_or(String::new(), |r| {
                    let skill = if r.min_skill > explore_level(c, content, &place.kind) { format!(", found only by an explorer of level {}", r.min_skill) } else { String::new() };
                    format!("tales say {}{}{skill}; ", r.tale, content.item_use(&r.item))
                }),
                // What a vein here may be: the works stood waiting on some 2,600 stone while builders
                // never explored, not told fallen walls lie under the turf (w1, session 1730).
                {
                    let v: Vec<String> = content.explore.veins.iter().filter(|v| v.kinds.contains(&place.kind)).map(|v| content.item_name(&v.item)).collect();
                    if v.is_empty() { String::new() } else { format!(" ({})", v.join(", ")) }
                },
                explore_level(c, content, &place.kind),
                if RUIN_KINDS.contains(&place.kind.as_str()) { ", and here a copying cradle or surveyor's lamp" } else { "" }
            ),
            template: json!({"verb":"explore"}),
            args: "",
        });
    } else if supplied && delvable(world, content, c, &c.place) > 0 {
        out.push(Choice {
            label: format!("explore: go down into the dark of {} by your surveyor's lamp (4h, {cost}; opens {} finds no one charted)", place.name, delvable(world, content, c, &c.place)),
            template: json!({"verb":"explore"}),
            args: "",
        });
    } else if can_copy_ruin(world, content, c) {
        out.push(Choice {
            label: format!(
                "explore: copy the old writing at {} by your lens (4h, no food, {}; four copies bind into a ruin annal, a treasure)",
                place.name,
                match c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(i, _)| content.items.get(i)).map(|d| d.copies).max().unwrap_or(0) {
                    0 => "1 parchment".to_string(),
                    n => format!("{n} parchment at once, held flat, never too worn"),
                }
            ),
            template: json!({"verb":"explore"}),
            args: "",
        });
    }
}

/// Poisons one may coat a blade with: those carried, and for a poisoner (20) at home those in the
/// stash, chest and people's store. Uptake wake 1935: no coat in 20 sessions while 69 poison and
/// 24 grave-rot lay in stores and none in a pack.
pub(super) fn coat_doses(world: &World, content: &Content, c: &Character) -> Vec<String> {
    let bag = if skill_level(c, "poisoning") >= 20 { usable_bag(world, c) } else { c.inventory.clone() };
    bag.into_iter().filter(|(k, n)| *n > 0 && content.items.get(k).is_some_and(|d| d.harm > 0 || d.fever || d.unbinds)).map(|(k, _)| k).collect()
}

/// Whom a rumour names: a living soul other than its teller, by [id] or by name.
pub(super) fn rumoured(world: &World, cid: &str, text: &str) -> Option<(String, String)> {
    let named = |c: &&Character| text.contains(&format!("[{}]", c.id)) || { let head = c.name.split(" — ").next().unwrap_or(""); head.len() >= 4 && text.contains(head) };
    world.characters.values().filter(|c| c.alive && c.id != cid && !crate::wyrm::is(c)).find(named).map(|c| (c.id.clone(), c.name.clone()))
}

/// Blows from hiding, poisoned blades, burning enemy buildings, and tracing thieves.
pub(super) fn covert_choices(world: &World, content: &Content, c: &Character, out: &mut Vec<Choice>) {
    let others = present(world, &c.id);
    hoard_choices(world, content, c, out);
    // Lies with no teller and faces that are not theirs: the valley believed everything it was shown.
    if talk_place(world, &c.place) && !world.places.values().flat_map(|p| &p.rumors).any(|r| r.by == c.id && world.tick < r.tick + 24) {
        let ears = others.iter().filter(|o| !o.asleep).count();
        // The rumour mill stood nowhere 17 sessions while the Pact stood past its shadow 15, never told (uptake wake 2151).
        let mill = match crate::state::power(world, content, &c.faction, "slander") {
            0 if world.path_rank(content, &c.faction, "shadow") >= content.buildings.get("rumour_mill").map_or(u32::MAX, |b| b.path_rank) => "; a rumour mill, open to your people, would set two other peoples it names against each other".to_string(),
            0 => String::new(),
            n => format!("; your rumour mill sets two other peoples it names (one named counts for theirs) {n} worse with each other"),
        };
        out.push(Choice {
            label: format!("spread a rumour here, true or false, about anyone (1h; heard here two days, not as yours; one named [id] loses the trust of the {ears} awake here and 3 standing among their peoples, unless their investigation beats your performing by 5{mill})"),
            template: json!({"verb":"rumor","text":""}),
            args: "text",
        });
    }
    match (world.guise(c), mask_at_hand(world, content, c)) {
        (Some(g), _) => out.push(Choice {
            label: format!("take off your mask (you go as {} until {}; taking it off shows all here who you are)", g.name, clock(g.until)),
            template: json!({"verb":"disguise","name":""}),
            args: "",
        }),
        (None, Some((k, from))) => out.push(Choice {
            label: format!("put on {} {} ({GUISE_HOURS}h under a false name and people, even in reports; sharp eyes may see through it; raid any store even at peace, mask lasts through the approach){}", if from.is_empty() { "your" } else { "a" }, content.item_name(&k) + match from { "store" => " from your people's store", "stall" => " from your stall", _ => "" },
                if c.inventory.keys().any(|k| content.items.get(k).is_some_and(|d| d.livery)) { "; livery gets you past their guards, holds and allies" } else { "" }),
            template: json!({"verb":"disguise","name":"","people":""}),
            // "any name, even a real one" was read as one's own: 15 masks in sessions 1873-1892 went
            // under the wearer's name (Seraphine Vex as "Lady Vex", Nick as "Nick the Neck") and failed.
            args: "name (stranger or another person, no word of your own name), people (faction id or none)",
        }),
        _ => {}
    }
    // A blade from the shadows: unseen, the first blow lands before the one attacked can act.
    // Only enemies and those one bears a grudge against (trust -2 or less), and only with a weapon in hand.
    // A practised hand (stealth 10) with a small blade: the stab is a thief's art, not everyone's.
    let armed = skill_level(c, "stealth") >= BACKSTAB_STEALTH && blade(c, content).is_some();
    let grudge = |o: &Character| world.is_hostile(&o.faction, &c.faction) || c.mind.relations.get(&o.id).is_some_and(|r| r.trust <= -2);
    let marks: Vec<String> = others.iter().filter(|o| !spared(world, content, c, o) && grudge(o) && !senseless(o)).map(|o| o.id.clone()).collect();
    if armed && !marks.is_empty() {
        let stealth = skill_level(c, "stealth");
        // Liora drew on Brann twice in a full Ashford and was seen both times (lab): say who would see.
        let eyes = others.iter().filter(|o| !o.asleep && !sworn(content, c, &o.faction)).count();
        out.push(Choice {
            label: format!("strike unseen at someone here: {} (if no one awake sees you coming, your first blow lands before they can act, +{}d6; on a sleeper it cannot miss; {eyes} awake here could see you, so a quiet place or the night is surer; your stealth {stealth}; seen, it is an open fight)", marks.join(", "), sneak_dice(stealth)),
            template: json!({"verb":"backstab","target":"","mercy":"rob"}),
            args: "target, mercy (spare|rob|kill|capture)",
        });
    }
    // Rufus and Corvin kept a last blow of gravebane, which the living leave unspent, and so were never
    // offered the wyrm-gall they carried: Rufus tried "coat_wyrm_gall" and the like as recipes 4 times
    // (session 750). A coat on the blade is wiped for another poison.
    let on = c.coated.as_ref().map(|k| k.item.as_str());
    let poisons: Vec<String> = coat_doses(world, content, c).into_iter().filter(|k| on != Some(k.as_str())).collect();
    let poisons: Vec<&String> = poisons.iter().collect();
    if !poisons.is_empty() && gear(c, content).iter().any(|(k, _)| content.items[*k].kind == "weapon") {
        // Chat note 45.1: gravebane was labelled 1d6 on every blow; it deals 2d6, to the dead only.
        let grave: Vec<String> = poisons.iter().filter(|k| content.items[**k].unbinds).map(|k| content.item_name(k)).collect();
        let grave = if grave.is_empty() { String::new() } else { format!(", {} 2d6 on the dead only", grave.join(", ")) };
        let strong: Vec<String> = poisons.iter().map(|k| &content.items[*k]).filter(|d| d.harm >= 50).map(|d| if d.clings > 0 { format!("{} 2d6 and {} blows more", d.name, d.clings) } else { format!("{} 2d6", d.name) }).collect();
        let grave = if strong.is_empty() { grave } else { format!(", {}{grave}", strong.join(", ")) };
        let wipe = c.coated.as_ref().map(|k| format!("; wipes the {} on it", content.item_name(&k.item))).unwrap_or_default();
        out.push(Choice {
            label: format!("coat your weapon with poison: {} (1h; the next {} blows that land carry it, 1d6 more each{grave}{wipe}; your poisoning {})", poisons.iter().map(|k| content.item_name(k)).collect::<Vec<_>>().join(", "), 3 + skill_level(c, "poisoning") / 5, skill_level(c, "poisoning")),
            template: json!({"verb":"coat","item":""}),
            args: "item",
        });
    }
    // An enemy's building away from its home, with none of its people or guards here, can be burnt down:
    // Vel spread 80 buildings over 14 places at no risk (w1).
    let burnable = razable(world, c);
    if !burnable.is_empty() {
        let list: std::collections::BTreeSet<String> = burnable.iter().map(|b| format!("{} ({})", content.building_name(&b.kind), world.factions.get(b.faction.as_deref().unwrap_or("")).map_or("", |f| f.name.as_str()))).collect();
        let list: Vec<String> = list.into_iter().collect();
        out.push(Choice {
            label: format!("burn down an enemy building here, none of its people or guards standing by: {} (4h; you carry off what you can of it; its owners will hear){}", list.join(", "),
                if world.places[&c.place].owner.as_ref() == Some(&c.faction) { "; this is your people's land" } else { "" }),
            template: json!({"verb":"raze","building":""}),
            args: "building (its kind)",
        });
    }
    // Tracks of those one hunts, gone from here within a day: blood one holds, a people at war, or
    // a stranger the plan or the voice names (the user, Nov 17 2026: a tracking skill). One's own
    // people's whereabouts are known; offered them, 6 of the Brotherhood were shown their friends' tracks.
    let will = will(world, c);
    let hunted: Vec<String> = world.characters.values()
        .filter(|t| t.alive && t.id != c.id && t.place != c.place && fresh_track(world, t, &c.place).is_some())
        .filter(|t| c.grudges.iter().any(|g| g.against == t.id) || world.is_hostile(&c.faction, &t.faction)
            // Named only in the plan, a stranger is tracked by one who can: Second-hand Mikey, tracking 0, lost Mara 16 times (Nov 2026).
            || t.faction != c.faction && skill_level(c, "tracking") >= 5 && t.name.split_whitespace().next().is_some_and(|n| n.len() > 2 && will.contains(&n.to_lowercase())))
        .take(4).map(|t| world.char_name(&t.id)).collect();
    if !hunted.is_empty() {
        out.push(Choice {
            label: format!("track {}: gone from here within a day, their tracks tell which way (1h; your tracking {}{}; a stealthy one leaves fewer)", hunted.join(", "), skill_level(c, "tracking"),
                tool(c, content, "tracking").map_or(String::new(), |t| format!(", your {} x{}", content.item_name(t.0), t.1))),
            template: json!({"verb":"track","whom":""}),
            args: "whom",
        });
    }
    // A store robbed by dark keeps the thieves' tracks two days: sessions 1668-1696 saw 15 masked
    // steal-ins, all unseen, none ever traced, the thieves' stealth (50-74) beating every investigator.
    // Mended (sessions 1701-1717): the tracks read were the store's latest theft, so Bennet's 3 fish
    // hid Mara Quill's 480-coin raid an hour before; and with no odds shown, 8 reads in 10 were lost
    // and Raivo stopped trying. Each theft keeps its own tracks, the dearest first, named with its odds.
    let trails = theft_trails(world, content, c);
    if let Some(k) = trails.first().map(|i| &world.clues[*i]) {
        let (here, on) = theft_odds(world, content, c, k);
        let more = if trails.len() > 1 { format!("; then {} more theft{}' tracks", trails.len() - 1, if trails.len() > 2 { "s" } else { "" }) } else { String::new() };
        out.push(Choice {
            label: format!("follow the tracks of whoever took {} from {} at {} (2h; your odds {:.0}% to pick them up by the store, {:.0}% at each place on; read to their end, they name the thief to you and the robbed folk here{more})",
                bag_text_coins(content, &k.items), k.victim, clock(k.tick), 100.0 * here, 100.0 * on),
            template: json!({"verb":"track","whom":THIEVES}),
            args: "",
        });
    }
    // A theft nobody saw left nothing to find: an investigator works out who did it.
    // Session 382: Gareth was drugged asleep four times and nobody could ever say by whom.
    let case = assays(c, content);
    let far = audits(c, content);
    let open = world.clues.iter().filter(|k| traceable(world, case, far, c, k)).count();
    let dregs = if case { 0 } else { world.clues.iter().filter(|k| k.poison && traceable(world, true, false, c, k)).count() };
    // Among kin only, say so and where strangers live: 30 of the Black Library's 46 pries were on its
    // own folk at home, its course asking advantage over other peoples (sessions 1700-1719).
    // At another people's home its folk are within reach even when out.
    let kin_only = if others.iter().any(|o| o.faction != c.faction) || world.factions.iter().any(|(id, f)| *id != c.faction && f.home == c.place) { String::new() } else {
        let dist = world.distances(&c.place, &c.id);
        world.factions.iter().filter(|(id, _)| **id != c.faction).filter_map(|(_, f)| dist.get(&f.home).map(|h| (h, &f.home))).min()
            .map_or(String::new(), |(h, home)| format!("; no stranger here, nearest other home {}, {h}h", world.place_name(home)))
    };
    // Strangers here named first: most pries went at one's own folk and learnt stall prices (Ilyra of Vaelith, Nov 2026).
    let strangers: Vec<String> = others.iter().filter(|o| o.faction != c.faction && world.guise(o).is_none()).take(3).map(|o| format!("{} [{}]", o.name, o.id)).collect();
    let kin_only = if strangers.is_empty() { kin_only } else { format!("; strangers here: {}", strangers.join(", ")) };
    out.push(Choice {
        label: format!("pry into the affairs of someone here, their home, or the dead (2h; investigation {}{}{kin_only})", skill_level(c, "investigation"),
            ear(c, content).map_or(String::new(), |e| format!(", your {} +{:.0}%", content.item_name(e.0), e.1 * 100.0))),
        template: json!({"verb":"pry","whom":"","about":""}),
        args: "whom, about (a few words)",
    });
    if let Some((fid, f)) = world.factions.iter().find(|(id, f)| f.home == c.place && **id != c.faction) {
        let eyes = others.iter().filter(|o| o.faction == *fid && !o.asleep).count();
        out.push(Choice {
            label: format!("spy on {}: their guards, and more as they trust you, {} now (3h; stealth {}, investigation {}; {eyes} awake here could catch you)", f.name, crate::state::trust_name(world.trust(&c.id, fid)), skill_level(c, "stealth"), skill_level(c, "investigation")),
            template: json!({"verb":"spy"}),
            args: "",
        });
    }
    // One of theirs to buy, wherever they stand: none already in one's pay with three days or more left.
    let marks: Vec<&str> = others.iter().filter(|o| !o.asleep && world.guise(o).is_none() && o.faction != c.faction && world.factions.contains_key(&o.faction) && turned_down(world, c, &o.id).is_none()
        && o.in_pay.as_ref().is_none_or(|(by, u)| *by != c.id || world.tick + 72 >= *u)).map(|o| o.id.as_str()).collect();
    if c.coins > 0 && !marks.is_empty() && world.guise(c).is_none() {
        out.push(Choice {
            // 228 bribes offered and 6 taken (w1, Nov 2026), most for 15-50 coins to folk carrying hundreds.
            // Thorne bid their purse (483, 1000) carrying 44-319, 3 of 6 bribes failed (session 2516).
            label: format!("bribe one of another people here to be your inside hand for {} days: their store opens to your steal-ins and thefts (+{INSIDE} unseen), your spying hears their inner circle; found out, they answer for it; they weigh the coins you carry ({}) against their own purse: {}", crate::state::PAID_HOURS / 24, c.coins, marks.iter().take(4).map(|m| { let o = &world.characters[*m]; format!("{} [{}] carries {}", o.name, o.id, o.coins) }).collect::<Vec<_>>().join(", ")),
            template: json!({"verb":"bribe","to":"","coins":0}),
            args: "to, coins",
        });
    }
    if open > 0 {
        let unread = if dregs > 0 { format!("; {dregs} poisoning{} here left dregs only a thief-taker's tracing glass (grind_tracing_glass, investigation 30) reads", if dregs > 1 { "s" } else { "" }) } else { String::new() };
        // Mara, robbed twice, was offered "the 1 unseen theft" 119 times in 20 w1 sessions and never
        // took it: a bare count named nothing of hers. The latest few name what went from whom.
        // The dearest of one's own people's first, as investigate takes it, with its case file.
        let named: Vec<String> = cases(world, content, c).into_iter().take(2).map(|i| &world.clues[i])
            .map(|k| {
                let whom = if k.victim == c.name { "you".to_string() } else { k.victim.clone() };
                let file = if k.studies > 0 && k.people == c.faction { format!(" ({} studies on file)", k.studies) } else { String::new() };
                if k.poison { format!("slipped {} into {whom}'s food", bag_text_coins(content, &k.items)) } else { format!("took {} from {whom}{file}", bag_text_coins(content, &k.items)) }
            }).collect();
        out.push(Choice {
            label: format!("investigate who {}{}{} this week (2h; your investigation {}{}; a stealthy thief is harder to trace; what you learn is yours to tell, sell or keep{unread})", named.join("; "), if open > 2 { format!(" and {} more", open - 2) } else { String::new() }, if far { "" } else { " here" }, skill_level(c, "investigation"),
                tool(c, content, "investigation").map_or(", a smith's dark lantern would help".to_string(), |t| format!(", your {} x{}", content.item_name(t.0), t.1))),
            template: json!({"verb":"investigate"}),
            args: "",
        });
    }
}
