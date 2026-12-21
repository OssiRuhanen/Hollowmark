//! Validating a proposed action and starting it.

use super::*;

/// Validate and begin an action. Instant effects happen now; timed outputs
/// are delivered by `complete`. Talk is run by the simulation (it needs minds).
pub fn begin(world: &mut World, content: &Content, cid: &str, action: Action, why: &str, log: &mut Log) -> Result<(), String> {
    let a = action.clone();
    let orderer = match &a { Action::Deliver { order } => world.orders.iter().find(|o| o.id == *order).map(|o| o.by.clone()), _ => None };
    let c = &world.characters[cid];
    // A drill makes nothing for the keepers and takes nothing off (`labour`): Seraphine Vex, held
    // with 0 coins, chose drill_archery 3 times short of arrows instead of labour (session 2284).
    let drill = matches!(&a, Action::Craft { recipe, .. } if content.recipes.get(recipe).is_some_and(|r| r.drill()));
    if c.gaoled > world.tick && !matches!(&a, Action::Free { who, .. } if who == cid) && (drill || !serde_json::to_value(&a).ok().and_then(|v| v["verb"].as_str().map(labour_verb)).unwrap_or(false)) {
        let by = keepers(world, content, c).map_or("its keepers".into(), |k| world.people_name(&k));
        let what = if drill { "a drill takes nothing off your time; work" } else { "you may only work" };
        return Err(format!("you are held in gaol until {}: {what} here for {by} (gather, craft, work on their sites), talk or wait; each hour worked takes {LABOUR} off your time", clock(c.gaoled)));
    }
    as_keeper(world, content, cid, |w| as_guest(w, cid, &a, |w| begin_here(w, content, cid, action, why, log)))?;
    if let Some(by) = orderer {
        world.befriend(cid, &by, 2.0);
    }
    // Dealings across peoples build trust between them (a spy's way in).
    match &a {
        Action::Give { to, .. } if world.characters.contains_key(to) => world.befriend(cid, to, 2.0),
        // A gift to another people's store keeps one's standing there from fading (World::fade_standing).
        Action::Give { to, items } if world.factions.contains_key(to) && world.characters[cid].faction != *to && world.guise(&world.characters[cid]).is_none() => {
            world.keep_standing(cid, to, 0.0);
            state_gift(world, cid, to, items.iter().filter_map(|(k, n)| content.items.get(k).filter(|d| d.treasure).map(|d| d.value * n)).sum());
        }
        Action::Buy { from, .. } if !from.is_empty() => {
            let from = find_char(world, from);
            world.befriend(cid, &from, 1.0)
        }
        // Building or bringing stuff to another people's site keeps one's standing among them.
        Action::Work { site, .. } | Action::Supply { site } => {
            let c = &world.characters[cid];
            let host = world.places.get(&c.place).and_then(|p| p.sites.iter().find(|s| s.id == *site)).and_then(|s| s.faction.clone());
            if let Some(f) = host.filter(|f| *f != c.faction && world.guise(c).is_none()) {
                world.keep_standing(cid, &f, 0.0);
            }
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn begin_here(world: &mut World, content: &Content, cid: &str, action: Action, why: &str, log: &mut Log) -> Result<(), String> {
    // "self", "me", "myself" name the doer: the fever option says "yourself", and Iven, fevered
    // when the Plague-Bearer's wind fell on the Athenaeum, tended "self" and was told no one by
    // that name lives (session 1110); 5 such tends and 11 gifts to "self" failed so in w1.
    let me = |s: &str| matches!(s.trim().to_lowercase().as_str(), "self" | "me" | "myself" | "yourself" | "you");
    // A fevered one's tend with no one named is their own: the option read "tend a fever: yourself",
    // and Vittoria (twice, with royal jelly) and Jack sent it bare and were told to name whom (sessions 2664-2668).
    let own_fever = world.characters.get(cid).is_some_and(|c| c.fever.is_some());
    let action = match action {
        Action::Tend { who, wake } if me(&who) || (who.trim().is_empty() && own_fever && !wake) => Action::Tend { who: cid.to_string(), wake },
        Action::Give { to, items } if me(&to) => Action::Give { to: cid.to_string(), items },
        other => other,
    };
    let action = own_works(world, content, cid, normalize(world, content, action));
    let tick = world.tick;
    pour_out(world, content, cid, &action, log);
    let spends = match &action {
        Action::Give { items, .. } | Action::Sell { items } | Action::Tribute { items, .. } => items.clone(),
        Action::Offer { give, pay_later_hours: 0, .. } => give.clone(),
        Action::Lend { coins, .. } | Action::Bribe { coins, .. } | Action::Pray { coins, .. } | Action::Amends { coins, .. } | Action::Bounty { coins, .. } => Bag::from([(COINS.to_string(), *coins)]),
        Action::Deliver { order } => world.orders.iter().find(|o| o.id == *order).map(|o| Bag::from([(o.item.clone(), o.count)])).unwrap_or_default(),
        _ => Bag::new(),
    };
    bring_out(world, cid, &spends);
    let c = world.characters[cid].clone();
    let action = fit(world, &c, action);
    if holds_back(world, &c) && serde_json::to_value(&action).is_ok_and(|v| strikes_out(&v, own_ground(world, &c))) {
        return Err(if c.hold { "your voice holds you to defence: off your people's land you strike no one, and you raid, waylay, burn and band with no one, until it sends you out" } else { "your people's war plan is defend: off its land you strike no one, and you raid, waylay, burn and band with no one" }.into());
    }
    if let Some(why) = serde_json::to_value(&action).ok().and_then(|v| pass_bars(world, &c, &v)) {
        return Err(why);
    }
    // One's own building is anyone's to raise: 69 times in w1 someone gave up baking, farming or
    // smithing to become a builder only to lay their own mill, fold or house (sessions 638-818).
    let own = matches!(&action, Action::Build { owner, .. } if owner == cid || matches!(owner.as_str(), "you" | "me" | "myself" | "self"));
    if let Some(aside) = serde_json::to_value(&action).ok().and_then(|v| set_aside(content, &c, v["verb"].as_str()?)).filter(|_| !own) {
        return Err(aside);
    }
    if let Some(e) = crate::wyrm::beyond(world, &action) {
        return Err(e);
    }
    let here = c.place.clone();
    // Told under the guise while masked: "Brother Anselm steals...".
    let me = world.char_name(cid);
    match action.clone() {
        Action::Fly { .. } | Action::Circle { .. } | Action::Relent | Action::Slumber => return crate::wyrm::begin(world, content, cid, action, log),
        Action::ReadSeal if crate::wyrm::knows_lair(world, cid) && world.places.get(&here).is_some_and(|p| p.kind == "lair") => {
            crate::wyrm::read_bane(world, content, cid, log)?;
            start(world, cid, action, "reading the wardens' last carving".into(), 2, why, Bag::new());
        }
        Action::Assail => {
            crate::wyrm::assail(world, content, cid, log)?;
            start(world, cid, action, "fighting the Old Wyrm".into(), 1, why, Bag::new());
        }
        Action::ReadSeal => {
            crate::wyrm::read_seal(world, content, cid, log)?;
            start(world, cid, action, "reading the wardens' carving".into(), 2, why, Bag::new());
        }
        Action::Rite { ref items, ref words, hour } => {
            crate::wyrm::rite(world, content, cid, items, words, hour, log)?;
            start(world, cid, action, "working the wardens' rite".into(), 1, why, Bag::new());
        }
        Action::Tribute { coins, ref items } => {
            crate::wyrm::pay(world, content, cid, coins, items, log)?;
            start(world, cid, action, "paying the Old Wyrm's tribute".into(), 1, why, Bag::new());
        }
        Action::Move { mut to, carry } => {
            if !world.places.contains_key(&to) {
                // Merrin set off 9 times for a "care_house" by Ashford's east well while at Ashford (session 216).
                // Tamsin set off 9 times for "Rufus Slyshread's home" (sessions 475-479).
                // Brother Malachias set off 7 times for "Viihdyttäjä Aki", "Aki's house #3970" and the like
                // to escort Aki (session 510): a person or their home leads to where they are or it stands.
                match whither(world, content, cid, &to) {
                    Some((p, what)) if p == here => return Err(format!("you are already at {}, where {what}: a home is part of its place, so you are there; do the next thing here", world.place_name(&here))),
                    Some((p, _)) => to = p,
                    None => return Err(format!("'{to}' is not a place; a house, well or other building is part of the place it stands in, and you are at {}", world.place_name(&here))),
                }
            }
            if to == here {
                // Orren set off 10 times for "The Crossroads shed" while at the Crossroads (sessions 475-479).
                return Err(format!("you are already at {}: its buildings, stores and people are here, so act on them now", world.place_name(&here)));
            }
            if c.gaoled > tick {
                return Err(format!("you are held in gaol until {}: bail, a file or friends with picks free you sooner", crate::state::clock(c.gaoled)));
            }
            if let Some(by) = fettered_by(world, &c) {
                return Err(format!("you are in fetters {} put on you, until {}: they can strike them off, someone with picks can free you, or bargain for it", world.char_name(by), crate::state::clock(c.fettered.as_ref().unwrap().0)));
            }
            if held(world, &c) {
                return Err(held_why(world, &c));
            }
            if world.places.get(&to).is_some_and(|p| p.kind == "lair") {
                crate::wyrm::take_up_chart(world, cid);
            }
            // Grist set off 5 times for Bloodbriar, a hidden wood he never found, and heard only "no road" (session 543).
            if world.places.get(&to).is_some_and(|p| p.hidden) && !world.knows_way(cid, &to) {
                return Err(format!("the way to {} is hidden and you have not found it; {}", world.place_name(&to), way_guides(world, cid, &to)));
            }
            if crate::wyrm::sealed(world, cid, &to) {
                return Err(crate::wyrm::DOOR.into());
            }
            // Vaelith went out from the Athenaeum in Seraphine's company, never learnt the hidden
            // gullies between, and tried six times to go home to "no road" (session 831).
            let Some((hours, path)) = world.route(&here, &to, &c.id) else {
                let guides: Vec<&str> = world.characters.values().filter(|o| o.id != c.id && o.alive && world.route(&here, &to, &o.id).is_some()).take(4).map(|o| o.name.as_str()).collect();
                if world.route_at(&here, &to, &c.id, 2.0).is_some() {
                    return Err(format!("the way to {} lies over the sea: carry a ship you can sail (a skiff, build_skiff: 12 plank, 2 rope, 2 pitch), or go in the company of one who does (follow them)", world.place_name(&to)));
                }
                if guides.is_empty() {
                    return Err("no road leads there".into());
                }
                return Err(format!("the road to {} goes by hidden ways you have not found; {} know it: follow one of them there (you learn the way), or ask them to tell you it", world.place_name(&to), guides.join(", ")));
            };
            let ridden = mount(world, &c).filter(|_| ride_hours(world, content, &c, hours) < journey(&c, content, hours));
            let hours = ride_hours(world, content, &c, hours);
            // Artefici set off 29h from the Timber Hulk to Isola Ardente at hunger 48, thirst 45 with
            // neither, past the warning, and died on the road (session 1455); the Stair sold fish 2h off.
            // A road one cannot outlast is refused while a nearer place can be reached first.
            if let Some((left, what)) = want_in(world, content, &c, hours as f32 - 4.0) {
                let mut near: Vec<(u64, &String)> = world.places.keys().filter(|p| **p != here).filter_map(|p| world.route(&here, p, cid).filter(|r| (r.0 as f32) < left).map(|r| (r.0, p))).collect();
                near.sort();
                if !near.is_empty() {
                    let list: Vec<String> = near.iter().take(3).map(|(h, p)| format!("{} {h}h", world.place_name(p))).collect();
                    return Err(format!("the road is {hours}h and you carry no {what}: you would be wasting for want of it some {left:.0}h out; get {what} here or nearer first ({})", list.join(", ")));
                }
            }
            wear(world, content, cid, Some("travel"), log);
            // The mount goes the same road at the rider's pace and waits where they get down.
            let riding = ridden.map_or(String::new(), |(id, _)| {
                let m = world.creatures.iter_mut().find(|m| m.id == id).unwrap();
                (m.heading, m.busy_until, m.order) = (Some(to.clone()), tick + hours, Order::Idle);
                let kind = m.kind.clone();
                practice(tick, world.characters.get_mut(cid).unwrap(), "husbandry", 0.5);
                format!(", riding their {}", world.creature_kinds.get(&kind).map_or(kind, |k| k.name.clone()))
            });
            // A captive goes where the captor goes, the same road at the same pace.
            let led = captives(world, cid);
            let along = if led.is_empty() { String::new() } else { format!(", leading {} in fetters", led.iter().map(|o| world.char_name(o)).collect::<Vec<_>>().join(", ")) };
            // Ted and Nick agreed "we advance on Vel only together" night after night and never set
            // off (session 682): a company sets off with the one it goes with, the same road and pace.
            let company: Vec<String> = world.characters.values().filter(|o| o.follows == cid && o.alive && o.place == here && !o.asleep && !travelling(o) && !senseless(o) && o.gaoled <= tick && fettered_by(world, o).is_none()).map(|o| o.id.clone()).collect();
            let with = if company.is_empty() { String::new() } else { format!(", {} with them", company.iter().map(|o| world.char_name(o)).collect::<Vec<_>>().join(", ")) };
            // Nick wanted a litter to bear a senseless fighter home with his gear (session 1162): one
            // who sets off carrying litters bears as many senseless friends lying here along.
            let litters: u32 = c.inventory.iter().filter(|(k, _)| content.items.get(*k).is_some_and(|d| d.mends > 0.0)).map(|(_, n)| *n).sum();
            // Bound for an infirmary, it bears the hurt lying here awake (resting or idle) too: the
            // valley's real hurt went unborne while the Pact carried whole comrades (session 1786).
            let ward = world.station_level(&to, "infirmary", content) > 0;
            let lying = |o: &Character| senseless(o) || ward && o.health < crate::state::HURT && !o.asleep && !travelling(o) && o.activity.as_ref().is_none_or(|a| matches!(a.action, Action::Rest { .. }));
            let borne: Vec<String> = world.characters.values().filter(|o| o.id != cid && o.alive && o.place == here && lying(o) && !crate::wyrm::is(o) && !world.is_hostile(&o.faction, &c.faction) && fettered_by(world, o).is_none() && o.gaoled <= tick).take(litters as usize).map(|o| o.id.clone()).collect();
            let bearing = if borne.is_empty() { String::new() } else { format!(", bearing {} on a litter", borne.iter().map(|o| world.char_name(o)).collect::<Vec<_>>().join(", ")) };
            // Leaving home the engine packs: gear, food, coins, cried wares, what is ordered of one there
            // and what one names to carry go; the rest stays at home (or goes to the store, by one's share).
            let keep = depart_keep(world, &c, &to, &carry);
            unpack(world, content, cid, &keep, log);
            let me_c = &world.characters[cid];
            let more: Bag = keep.iter().filter(|(k, _)| *k != COINS).map(|(k, n)| (k.clone(), n.saturating_sub(me_c.inventory.get(k).copied().unwrap_or(0)))).filter(|(_, n)| *n > 0).collect();
            let mut want: Bag = content.cut(content.room(&me_c.inventory), &more).into_iter().map(|(k, n)| (k.clone(), n + me_c.inventory.get(&k).copied().unwrap_or(0))).collect();
            for (k, n) in provisions(world, content, me_c, &to) {
                let e = want.entry(k).or_insert(0);
                *e = (*e).max(n);
            }
            bring_out(world, cid, &want);
            // What one names to carry, or is ordered of one there, and has not of one's own comes out of
            // one's people's store as a withdrawal: 5.4% of day decisions were withdrawals, a sixth of them
            // followed by a craft that draws on the store anyway (sessions 1297-1306).
            let me_c = &world.characters[cid];
            let short: Bag = keep.iter().filter(|(k, _)| *k != COINS).map(|(k, n)| (k.clone(), n.saturating_sub(me_c.inventory.get(k).copied().unwrap_or(0)))).filter(|(_, n)| *n > 0).collect();
            if !short.is_empty() && world.factions.get(&me_c.faction).is_some_and(|f| f.home == here) {
                let _ = withdraw(world, content, cid, short, log);
            }
            // Jack held his gathered band at Bloodbriar until "provisions and a retreat are secured"
            // (session 1355), and rightly: only the leader took food for the road. Who goes along is
            // supplied from home and store as the leader is.
            for o in &company {
                let keep = depart_keep(world, &world.characters[o], &to, &Bag::new());
                unpack(world, content, o, &keep, log);
                let fill = provisions(world, content, &world.characters[o], &to);
                bring_out(world, o, &fill);
                road_food(world, content, o, hours);
            }
            let packed = road_food(world, content, cid, hours);
            log.push(tick, "depart", Some(&here), &[cid], format!("{me} sets off for {} ({hours}h){riding}{with}{bearing}{along}{packed}.", world.place_name(&to)));
            for o in &borne {
                if !senseless(&world.characters[o]) {
                    interrupt(world, content, o, log);
                }
                let label = format!("borne on {me}'s litter to {}", world.place_name(&to));
                start(world, o, Action::Move { to: to.clone(), carry: Bag::new() }, label, hours, "", Bag::new());
            }
            world.characters.get_mut(cid).unwrap().follows.clear();
            // Over a sea lane the road is sailed, and the map shows a ship (the user, Nov 12 2026).
            let by_sea = std::iter::once(&here).chain(&path).collect::<Vec<_>>().windows(2).any(|w| world.is_lane(w[0], w[1]));
            let (going, ship) = match world.ship_of(cid).filter(|_| by_sea) {
                Some(k) => ("sailing", format!(" on a {}", content.item_name(&k))),
                None => ("travelling", String::new()),
            };
            if by_sea {
                let aboard: Vec<String> = std::iter::once(cid.to_string()).chain(company.iter().cloned()).chain(borne.iter().cloned()).chain(led.iter().cloned()).collect();
                drowned_rise(world, content, &aboard, log);
                // A crossing wears the ship it is sailed on: a driftwood raft seldom makes two.
                if let Some(k) = world.ship_of(cid) {
                    wear(world, content, cid, Some(&k), log);
                }
            }
            start(world, cid, Action::Move { to: to.clone(), carry: Bag::new() }, format!("{going} to {}{ship}", world.place_name(&to)), hours, why, Bag::new());
            for o in &company {
                interrupt(world, content, o, log);
                let label = format!("{going} to {} with {me}", world.place_name(&to));
                start(world, o, Action::Move { to: to.clone(), carry: Bag::new() }, label, hours, "", Bag::new());
                world.characters.get_mut(o).unwrap().steady = None;
                // Who walks a hidden road beside its guide knows it after.
                for p in path.iter().filter(|p| !world.knows_way(o, p)).cloned().collect::<Vec<_>>() {
                    world.places.get_mut(&p).unwrap().known.push(o.clone());
                }
            }
            for o in &led {
                interrupt(world, content, o, log);
                let (by, place) = (world.char_name(cid), world.place_name(&to));
                let t = world.characters.get_mut(o).unwrap();
                t.asleep = false;
                t.activity = Some(Activity { action: Action::Move { to: to.clone(), carry: Bag::new() }, label: format!("led in fetters by {by} to {place}"), started: tick, ends: tick + hours.max(1), why: String::new(), pending: Bag::new(), spent: Bag::new(), practice: None, crew: false, crew_size: 0, mentor: false });
            }
        }
        Action::Gather { item, hours, at } => {
            let hours = hours.clamp(1, 6);
            let land = pace(world, content, &c);
            let place = &world.places[&here];
            // The source the option named; the richest other one if it is gone; not one its keeper keeps from you.
            let keeps = |r: &Resource| r.building.and_then(|id| place.buildings.iter().find(|b| b.id == id)).filter(|b| !b.open_to(&c) || b.fee_for(&c) > c.coins).map(|b| keeper_terms(world, b)).or_else(|| held_from(world, &c, &here, r));
            let keeps = |r: &Resource| keeps(r).or_else(|| untooled(content, &c, r));
            let mine = |r: &Resource| r.def.item == item && r.def.stock >= 1.0 && keeps(r).is_none();
            let Some(i) = place.resources.iter().position(|r| mine(r) && r.building == at)
                .or_else(|| place.resources.iter().enumerate().filter(|(_, r)| mine(r)).max_by(|a, b| a.1.def.stock.total_cmp(&b.1.def.stock)).map(|(i, _)| i))
            else {
                // Five of the Pact fished the Stair's cove bare in one hour, and the rest were told only of the
                // deep water a ship works, then sent "here, 120 left" by the hints and tried gather_fish as a
                // recipe some 20 times (session 1484): an emptied source of one's own is named first.
                if let Some(r) = place.resources.iter().find(|r| r.def.item == item && keeps(r).is_none()) {
                    let when = if r.building.is_some() { "at dawn" } else { "day by day" };
                    let src = if r.def.source.is_empty() { "its source".to_string() } else { r.def.source.clone() };
                    return Err(format!("no {} is left here now: {src} refills {when}; gather elsewhere or buy", content.item_name(&item)));
                }
                return Err(match place.resources.iter().find_map(|r| (r.def.item == item).then(|| keeps(r)).flatten()) {
                    Some(t) => format!("the {item} here is {t}"),
                    None => format!("there is no {item} to gather here"),
                });
            };
            let source = place.resources[i].building.and_then(|id| place.buildings.iter().find(|b| b.id == id)).cloned();
            let at = place.resources[i].building;
            let room = gather_room(world, content, &c, &item);
            if room == 0 {
                return Err(content.full(&c.inventory));
            }
            let skill = place.resources[i].def.skill.clone();
            let crewed = crewed(world, cid, &skill);
            let pace = world.path_pace(content, &c, &skill);
            let place = world.places.get_mut(&here).unwrap();
            let r = &mut place.resources[i];
            let crew = if crewed { CREW } else { 1.0 } * pace;
            let got_in = |h: u32| ((gather_yield(&c, content, r, h, land) as f32 * crew).round() as u32).min(r.def.stock.max(0.0) as u32).min(room);
            // Archeon and Gideon gathered the last gold bar ("1 per 2h") for 1h, and failed (session 612):
            // too few hours stretch to the fewest that bring one in.
            let Some(hours) = (hours..=6).find(|&h| got_in(h) > 0) else {
                return Err(format!("even 6h is too little time to gather any {} at your skill; take up a tool for it or let a better hand gather", content.item_name(&item)));
            };
            let got = got_in(hours);
            r.def.stock -= got as f32 * drawn_share(content, &c, &skill);
            r.used = world.tick;
            if let Some(b) = &source {
                pay_fee(world, content, cid, b, log);
            }
            let mut pending = Bag::new();
            bag_add(&mut pending, &item, got);
            wear(world, content, cid, Some(&skill), log);
            wear(world, content, cid, Some("light"), log);
            start(world, cid, Action::Gather { item: item.clone(), hours, at }, format!("gathering {}", content.item_name(&item)), hours as u64, why, pending);
            crew_up(world, content, cid, &skill, log);
        }
        Action::Craft { recipe, times } => {
            // Grist crafted "dressed_ashlar" 9 times and others "wax_candle", "salt_meat" (sessions 545-555):
            // naming the goods crafts a recipe that makes them, one that can be made here first.
            // Bennet crafted "brew_healing_salve" six times, a deed and the goods' name, and brew_salve
            // the hour after each (session 852): an id ending in the goods' name names them too.
            // Seraphine Vex crafted "archery" twice beside an offered drill_archery (session 1840), and
            // thieves "stealing", "steal", "stealth", "blades" some 60 times: a skill's name drills it.
            let bare = recipe.strip_prefix("craft_").unwrap_or(&recipe);
            let recipe = [bare.to_string(), format!("drill_{bare}"), format!("drill_{bare}s"), format!("drill_{bare}ing")].into_iter()
                .find(|k| content.recipes.contains_key(k)).unwrap_or(recipe);
            let slug = |i: &crate::content::ItemDef| i.name.to_lowercase().replace(|ch: char| !ch.is_alphanumeric(), "_");
            let named = |k: &String, i: &crate::content::ItemDef| *k == recipe || i.name.replace(' ', "_") == recipe || recipe.ends_with(&format!("_{}", slug(i))) || slug(i) == recipe;
            let recipe = match content.items.iter().filter(|(k, i)| !content.recipes.contains_key(&recipe) && named(k, i)).max_by_key(|(_, i)| slug(i).len()) {
                Some((k, _)) => {
                    let makers: Vec<&String> = content.recipes.iter().filter(|(_, r)| r.outputs.contains_key(k)).map(|(id, _)| id).collect();
                    makers.iter().find(|id| can_craft(world, content, &c, id)).or(makers.first()).map_or(recipe, |id| id.to_string())
                }
                None => recipe,
            };
            if let Some(why) = craft_blocker(world, content, &c, &recipe) {
                let st = content.recipes.get(&recipe).and_then(|r| r.station.as_deref()).filter(|_| why.contains("there is none here"));
                return Err(why + &st.map(|st| station_where(world, content, &c, st)).unwrap_or_default());
            }
            let r = content.recipes[&recipe].clone();
            // As many batches as the pack can hold and the goods at hand allow (craft_blocker made sure
            // of one): Mikey asked 15 ledger boards with candles for one and was refused 4 times, and
            // 39 crafts failed so in sessions 2069-2088.
            let field = if r.sows { sown_field(world, content, &c, &r, false) } else { None };
            let have = usable_bag(world, &c);
            let enough = |n: u32| r.inputs.iter().all(|(k, v)| have.get(k).copied().unwrap_or(0) >= v * n);
            let times = match field {
                // One sowing a day; one table serves all at it.
                Some(_) => 1,
                None if shared_table(&r) => 1,
                None => (1..=times.clamp(1, 5)).rev().find(|n| craft_fits(world, content, &c, &r, *n) && enough(*n)).unwrap_or(1),
            };
            let mut need = Bag::new();
            for (k, v) in &r.inputs {
                bag_add(&mut need, k, v * times);
            }
            // One's people here bring what one lacks of a shared table's goods.
            if shared_table(&r) && bag_has(&rite_bag(world, &c, &r), &need) {
                let mut short = bag_missing(&usable_bag(world, &c), &need);
                let mut brought: Vec<(String, Bag)> = vec![];
                for o in table_kin(world, &c).into_iter().map(|o| o.id.clone()).collect::<Vec<_>>() {
                    let mut gave = Bag::new();
                    for (k, n) in short.iter_mut().filter(|(_, n)| **n > 0) {
                        let inv = &mut world.characters.get_mut(&o).unwrap().inventory;
                        let m = inv.get(k).copied().unwrap_or(0).min(*n);
                        bag_take(inv, k, m);
                        bag_add(&mut gave, k, m);
                        *n -= m;
                    }
                    gave.retain(|_, n| *n > 0);
                    if !gave.is_empty() {
                        for (k, n) in &gave {
                            bag_add(&mut world.characters.get_mut(cid).unwrap().inventory, k, *n);
                        }
                        brought.push((o, gave));
                    }
                }
                if !brought.is_empty() {
                    let names: Vec<String> = brought.iter().map(|(o, g)| format!("{} {}", world.char_name(o), content.bag_text(g))).collect();
                    let mut actors: Vec<&str> = vec![cid];
                    actors.extend(brought.iter().map(|(o, _)| o.as_str()));
                    log.push(world.tick, "table", Some(&c.place), &actors, format!("For {}'s {recipe} their people bring to the table: {}.", c.name, names.join("; ")));
                }
            }
            if r.creature.is_some() {
                let room = world.minion_room(&c.faction, content);
                if room < times {
                    return Err(format!("only room for {room} more minions; {}", why_no_room(world, content, &c.faction, Some(&c.species))));
                }
            }
            if !consume_from(world, cid, &need, true) {
                let missing = bag_missing(&rite_bag(world, &c, &r), &need);
                if r.rite.is_some() {
                    let table = if shared_table(&r) { " even with what your people here carry" } else { "" };
                    let ways: String = missing.iter().filter(|(k, _)| *k != COINS).map(|(k, n)| {
                        let w = rite_ways(world, content, &c, &r, k, *n);
                        if w.is_empty() { String::new() } else { format!("; {}: {}", content.item_name(k), w.join(", ")) }
                    }).collect();
                    return Err(format!("missing {}{table}{ways}", content.bag_text(&missing)));
                }
                // One good short that one can make here now from what is at hand is made first: Ted tried
                // forge_padlock 4 times "missing 2 iron hoops", forge_hoops at the forge he stood at with
                // the ingot at hand, and some 50 crafts failed so in sessions 2064-2124.
                let short: Vec<(&String, &u32)> = missing.iter().filter(|(k, _)| *k != COINS).collect();
                let have = usable_bag(world, &c);
                let sub = match short[..] {
                    [(&ref item, &n)] => content.recipes.iter()
                        .filter(|(q, d)| *q != &recipe && d.rite.is_none() && d.creature.is_none() && !undoes(&r, d) && !undoes(d, &r))
                        .filter(|(q, d)| d.outputs.get(item).is_some_and(|o| *o > 0) && bag_has(&have, &d.inputs) && can_craft(world, content, &c, q))
                        .min_by_key(|(_, d)| d.min_skill)
                        .map(|(q, d)| (q.clone(), n.div_ceil(d.outputs[item]).min(5))),
                    _ => None,
                };
                if let Some((q, n)) = sub {
                    let item = content.item_name(short[0].0);
                    return begin_here(world, content, cid, Action::Craft { recipe: q, times: n }, &format!("first the {item} {recipe} lacks; {why}"), log);
                }
                return Err(missing_text(world, content, &c, &missing));
            }
            let mut pending = Bag::new();
            for (k, v) in &r.outputs {
                bag_add(&mut pending, k, v * times);
            }
            // An upgraded station works faster: a level 2 oven bakes twice as fast, a worn one at half.
            let station = r.station.as_ref().and_then(|st| world.station_for(&c, st, content)).cloned();
            let crewed = crewed(world, cid, &r.skill);
            // A drill's hours are its practice: neither skill nor company cuts them short.
            let speed = if r.drill() { 1.0 } else { skill_mult(&c, &r.skill) * tool_mult(&c, content, &r.skill) * station.as_ref().map_or(1.0, |b| b.power()) * vigour(content, &c) * if crewed { CREW } else { 1.0 } * world.path_pace(content, &c, &r.skill) };
            if let Some(b) = &station {
                pay_fee(world, content, cid, b, log);
                let tick = world.tick;
                if let Some(b) = world.places.get_mut(&c.place).unwrap().buildings.iter_mut().find(|x| x.id == b.id) {
                    b.used = tick;
                }
            }
            let hours = ((r.hours * times) as f32 / speed).ceil() as u64;
            wear(world, content, cid, Some(&r.skill), log);
            // A kit carried in a station's stead wears with its use (a cutpurse's dummy drilled on);
            // one lying in one's home, chest or people's store here is taken up first.
            if let Some(k) = r.station.as_ref().filter(|_| station.is_none()).and_then(|st| store_kit(world, content, &c, st)) {
                if draw_stored(world, cid, &k, 1) > 0 {
                    bag_take(&mut world.factions.get_mut(&c.faction).unwrap().stockpile, &k, 1);
                }
                bag_add(&mut world.characters.get_mut(cid).unwrap().inventory, &k, 1);
            }
            let me = &world.characters[cid];
            let kit = r.station.as_ref().filter(|_| station.is_none()).and_then(|st| me.inventory.iter().find(|(k, n)| **n > 0 && content.items.get(*k).is_some_and(|d| d.serves.as_ref() == Some(st)))).map(|(k, _)| k.clone());
            if let Some(k) = kit {
                wear(world, content, cid, Some(&k), log);
            } else if let Some((m, k)) = r.station.as_ref().filter(|_| station.is_none()).and_then(|st| mate_kit(world, content, &c, st)) {
                wear(world, content, &m, Some(&k), log);
            }
            start(world, cid, Action::Craft { recipe: recipe.clone(), times }, format!("crafting {recipe} x{times}"), hours, why, pending);
            // What was paid is kept with the work, so a recipe changed meanwhile cannot change it.
            let act = world.characters.get_mut(cid).unwrap().activity.as_mut().unwrap();
            act.spent = need;
            crew_up(world, content, cid, &r.skill, log);
        }
        Action::Build { building, owner } => {
            build(world, content, cid, building, owner, why, log)?;
        }
        Action::Upgrade { building } => {
            upgrade(world, content, cid, building, why, log)?;
        }
        Action::Work { site, hours } => {
            let hours = hours.clamp(1, 6);
            let s = world.places[&here].sites.iter().find(|s| s.id == site).ok_or("there is no such construction here")?;
            let name = content.building_name(&s.kind);
            let mut brought = false;
            if !s.needed.is_empty() {
                let got = bring(world, content, cid, &here, site, None);
                brought = !got.is_empty();
                let s = world.places[&here].sites.iter().find(|s| s.id == site).unwrap();
                if !got.is_empty() {
                    let rest = if s.needed.is_empty() { String::new() } else { format!("; it still wants {}", content.bag_text(&s.needed)) };
                    log.push(tick, "supply", Some(&here), &[cid], format!("{me} puts {} into the {name} #{site}{rest}.", content.bag_text(&got)));
                } else if s.work_done + 0.01 >= s.work_allowed() {
                    let stores = if own_site(content, s) && !cover(content, &usable_bag(world, &c), &s.needed).0.is_empty() { "; your people's stores do not go into a building of one's own: withdraw what it wants first" } else { "" };
                    // Tobias and Petra worked their still five times for 41 stone and Elspeth hers four nights, told only it "still wants" stone (session 456): name where to get it.
                    let get: String = s.needed.keys().map(|k| where_to_get(world, content, &c, k, true)).collect();
                    return Err(format!("the {name} #{site} has had all the work its materials allow; it still wants {}, and you have none of it at hand{stores}{get}", content.bag_text(&s.needed)));
                }
            }
            // What others at work on it now will still do comes off the room its goods allow: of 357
            // works that added nothing in sessions 2190-2212, 191 ended within 2 hours of another's on
            // the same site (Bloodbriar's granary at 199/200 four times, a foundry at 376/400 six). One
            // begins only for the room left, and works no longer than it takes.
            let s = world.places[&here].sites.iter().find(|s| s.id == site).unwrap();
            let (room, busy) = site_room(world, content, cid, s);
            if room < 0.5 && !s.needed.is_empty() && !brought && !busy.is_empty() {
                let who: Vec<&str> = busy.iter().map(|(o, _)| o.name.split(" — ").next().unwrap_or_default()).collect();
                let get: String = s.needed.keys().map(|k| where_to_get(world, content, &c, k, true)).collect();
                let does = if who.len() == 1 { "does" } else { "do" };
                let err = format!("{} already {does} all the work on the {name} #{site} that its materials allow; it still wants {}: bring some of it{get}", who.join(", "), content.bag_text(&s.needed));
                // Yet 115 works failed so in sessions 2221-2240, nine of the Pact's on its guildhall in one
                // session: chosen in the same hour, the first to begin put in all the store's stone the
                // others were offered. One turns to gathering here what it still wants, when it grows here.
                let wants: Vec<String> = s.needed.keys().cloned().collect();
                let wanted = wants.clone();
                for item in wants {
                    if begin_here(world, content, cid, Action::Gather { item: item.clone(), hours, at: None }, why, log).is_ok() {
                        log.push(tick, "supply", Some(&here), &[cid], format!("{me} finds the {name} #{site} worked as far as its goods allow and gathers {} for it.", content.item_name(&item)));
                        return Ok(());
                    }
                }
                // Or makes it of what is at hand, where it is made, not found: Aurelia, Stellari and Artefici
                // failed on the League's harvest hall wanting bread, Bennet and Vaelith on the Library's
                // guildhall wanting plank, each told "bake_bread"/"saw_planks (all at hand here)" (session 2296).
                let mut ways: Vec<(&String, &crate::content::RecipeDef)> = content.recipes.iter()
                    .filter(|(_, r)| r.outputs.keys().any(|k| wanted.contains(k)) && r.rite.is_none() && r.creature.is_none() && !r.drill()).collect();
                ways.sort_by_key(|(_, r)| r.min_skill);
                for (rid, r) in ways {
                    let times = (hours / r.hours.max(1)).clamp(1, 5);
                    if begin_here(world, content, cid, Action::Craft { recipe: rid.clone(), times }, why, log).is_ok() {
                        log.push(tick, "supply", Some(&here), &[cid], format!("{me} finds the {name} #{site} worked as far as its goods allow and makes {} for it ({rid}).", content.bag_text(&r.outputs)));
                        return Ok(());
                    }
                }
                return Err(err);
            }
            let hours = hours.min((room.max(0.5) / build_speed(content, &c)).ceil().max(1.0) as u32);
            let s = world.places.get_mut(&here).unwrap().sites.iter_mut().find(|s| s.id == site).unwrap();
            if !s.hands.iter().any(|h| h == cid) {
                s.hands.push(cid.to_string());
            }
            start(world, cid, action, format!("building a {name}"), hours as u64, why, Bag::new());
        }
        Action::Supply { .. } => return Err("bring materials by working on the site".into()),
        Action::Demolish { building } => {
            if let Some(s) = world.places[&here].sites.iter().find(|s| s.id == building && s.faction.as_deref() == Some(&c.faction)).cloned() {
                if s.started_by != cid && !c.leader {
                    return Err(format!("only {} or your leader can abandon this foundation", world.char_name(&s.started_by)));
                }
                world.places.get_mut(&here).unwrap().sites.retain(|x| x.id != building);
                // Its purse goes back to the people's treasury, not with the foundations (review of Oct 23).
                if let Some(f) = world.factions.get_mut(&c.faction) {
                    f.treasury += s.purse;
                }
                let name = content.building_name(&s.kind);
                let purse = if s.purse > 0 { format!("; its purse of {} coins goes back to the treasury", s.purse) } else { String::new() };
                log.push(tick, "abandoned", Some(&here), &[cid], format!("{me} abandons the unfinished {name} at {}{purse}.", world.place_name(&here)));
                start(world, cid, action, format!("clearing the {name} foundations"), 1, why, Bag::new());
                return Ok(());
            }
            let b = building_here(world, content, &here, building)?;
            // An idle building is anyone's to pull down: the salvager carries off what they can.
            if idle(world, content, &here, &b).is_some() {
                let name = content.building_name(&b.kind);
                let back = tear_down(world, content, &here, building, true);
                let took = content.cut(content.room(&c.inventory), &back);
                let ground = &mut world.places.get_mut(&here).unwrap().ground;
                for (k, v) in &took {
                    bag_take(ground, k, *v);
                }
                char_give(world.characters.get_mut(cid).unwrap(), &took);
                // Another people's: they hold it against the salvager.
                if let Some(fid) = b.faction.as_ref().filter(|f| **f != c.faction) {
                    for o in world.characters.values_mut().filter(|o| &o.faction == fid) {
                        o.mind.relations.entry(cid.to_string()).or_default().shift(-1);
                    }
                }
                let left = if took == back { String::new() } else { "; the rest lies on the ground".into() };
                log.push_data(tick, "demolished", Some(&here), &[cid], format!("{me} pulls down the idle {name} #{building} at {} and carries off {}{left}.", world.place_name(&here), content.bag_text(&took)), json!({"building": b.kind}));
                start(world, cid, action, format!("pulling down the {name}"), 2, why, Bag::new());
                return Ok(());
            }
            if b.faction.as_deref() != Some(&c.faction) {
                return Err("you can only tear down your own faction's buildings".into());
            }
            let def = content.buildings[&b.kind].clone();
            let despot = world.factions.get(&c.faction).is_some_and(|f| f.governance == "despot");
            if let Some(o) = b.owner.as_ref().filter(|o| *o != cid) {
                return Err(format!("the {} is {}'s; only they tear it down", def.name, world.char_name(o)));
            }
            if despot && !c.leader && b.owner.is_none() {
                return Err("only your leader decides what is torn down".into());
            }
            if !despot && b.owner.is_none() && !world.rules(&c) {
                return Err(format!("in your council a building comes down only by vote: propose it (motion demolish, building {building}) and the council decides at {}", next_council(world)));
            }
            // One's own home: its coins go into the purse, its goods fall here to be carried.
            let coins = b.stash.get(COINS).copied().filter(|_| b.owner.as_deref() == Some(cid)).unwrap_or(0);
            if let Some(h) = world.places.get_mut(&here).unwrap().buildings.iter_mut().find(|x| x.id == building).filter(|_| coins > 0) {
                h.stash.remove(COINS);
                world.characters.get_mut(cid).unwrap().coins += coins;
            }
            let back = tear_down(world, content, &here, building, false);
            let purse = if coins > 0 { format!("; {coins} coins from it go into {me}'s purse") } else { String::new() };
            log.push_data(tick, "demolished", Some(&here), &[cid], format!("{me} tears down the {} at {}; {} is salvaged{purse}.", def.name, world.place_name(&here), content.bag_text(&back)), json!({"building": b.kind}));
            start(world, cid, action, format!("tearing down the {}", def.name), 2, why, Bag::new());
        }
        Action::Talk { to, .. } => {
            if !is_present(world, cid, &to) {
                return Err(not_here(world, cid, &to));
            }
            if !can_talk(world, &c, &world.characters[&to]) {
                return Err(talk_note(world, cid).unwrap_or_default());
            }
            start(world, cid, action, format!("talking with {}", world.char_name(&to)), 1, why, Bag::new());
        }
        // A lesson of 2h counts as 2h of practice for each level the teacher leads by, so a
        // pupil closes in on the teacher but never passes them.
        Action::Teach { to, skill } => {
            if !is_present(world, cid, &to) {
                return Err(not_here(world, cid, &to));
            }
            let o = &world.characters[&to];
            // Artefici taught {} and heard "your  is 0" (session 1760).
            if skill.trim().is_empty() {
                let best = c.skills.iter().max_by(|a, b| a.1.total_cmp(b.1)).map_or("building", |(k, _)| k.as_str());
                return Err(format!("name the skill to teach {}: {{\"skill\": \"{best}\", \"to\": \"{to}\"}}", o.name));
            }
            let (mine, theirs) = (skill_level(&c, &skill), skill_level(o, &skill));
            if o.asleep {
                return Err(format!("{} is asleep", o.name));
            }
            if done_today(world, &c, "teach") >= 2 {
                return Err("you have taught or taken a lesson twice today; again tomorrow".into());
            }
            // Corvin Shadeblade paid Vex for investigation lessons his player had marked down, and they
            // taught him nothing, unsaid (the user, Nov 17 2026); a mark is the player's, so it is told, not lifted.
            if marked_down(&c, &skill) && mine < theirs {
                return Err(format!("the voice that guides your fate lets {skill} fade, and only that voice can lift the mark, not you: a lesson in it would teach you nothing; ask that voice when it is near, and learn another skill meanwhile"));
            }
            if marked_down(o, &skill) && mine > theirs {
                return Err(format!("the voice that guides {}'s fate lets {skill} fade: a lesson in it would teach them nothing", o.name));
            }
            // Asked of one who knows it better, the lesson goes the other way if they trust the
            // asker: Seraphine Vex, 70, "taught" Aki, 85, performing five times to take the lessons
            // she had paid him for, and Aki, trusting her 5, never thought to give them (session 909).
            if mine < theirs {
                let trust = o.mind.relations.get(cid).map_or(0, |r| r.trust);
                if trust < 3 {
                    return Err(format!("your {skill} is {mine} and {}'s {theirs}: they would teach you only trusting you more (trust {trust} of 3); until then they must choose to teach you", o.name));
                }
                let (master, pupil) = (o.name.clone(), world.characters.get_mut(cid).unwrap());
                practice(tick, pupil, &skill, 2.0 * (theirs - mine) as f32);
                let text = format!("{master} gives {me} a lesson in {skill} ({me} now {}).", skill_level(pupil, &skill));
                log.push(tick, "teach", Some(&here), &[to.as_str(), cid], text);
                start(world, cid, action, format!("taking a lesson from {master}"), 2, why, Bag::new());
                return Ok(());
            }
            if mine == theirs {
                return Err(format!("your {skill} is {mine}, as {}'s: you can only teach what you know better", o.name));
            }
            let o = world.characters.get_mut(&to).unwrap();
            practice(tick, o, &skill, 2.0 * (mine - theirs) as f32);
            let text = format!("{me} teaches {} {skill} ({} now {}).", o.name, o.name, skill_level(o, &skill));
            log.push(tick, "teach", Some(&here), &[cid, to.as_str()], text);
            start(world, cid, action, format!("teaching {}", world.char_name(&to)), 2, why, Bag::new());
        }
        Action::Give { to, items, .. } => {
            bag_parse_check(content, &items)?;
            // What one carries of it is given: Liora offered twelve bread she did not have,
            // thirty failed gifts in three sessions (163-165).
            let asked = items.clone();
            let own = own_goods(world, &c);
            // Ilyra stored a grimoire and a blade for Seraphine, then could neither take them out again
            // (stored within the hours) nor give them, carrying none (session 870): at home a gift to
            // someone may come from one's people's stockpile, as withdrawing would.
            let stocked = world.factions.get(&c.faction).filter(|f| f.home == here && tick >= c.barred && world.characters.contains_key(&to) && to != cid).map(|f| f.stockpile.clone()).unwrap_or_default();
            // Aki owed Raivo 36 wax candles and gave the 9 she carried, 35 on her own stall beside her,
            // and the debt broke for 27 (session 1314): a gift to someone here may come off one's stall here.
            let stall = world.stalls.get(cid).filter(|st| st.place == here && world.characters.contains_key(&to) && to != cid).map(|st| st.goods.clone()).unwrap_or_default();
            let held = |k: &str| own.get(k).copied().unwrap_or(0) + stall.get(k).copied().unwrap_or(0);
            let items = if items.iter().all(|(k, n)| k != COINS && held(k) + stocked.get(k).copied().unwrap_or(0) >= *n) { items } else { carried_of(&c, items) };
            // Coins into a construction's purse pay whoever works on it and brings what it wants.
            // A site named "#901" reads as "creature:901" by now, as a home's does. Mikey put coins
            // "to quarter" and George bones "to wall_of_skulls" and were told no one by that name
            // lives (session 1200): a construction here may be named by its kind. Ilyra's "crafts
            // guildhall" and Mikey's "merchants' guild" came normed to "crafts_guildhall" and never
            // matched the spaced name (sessions 2583, 2592): both sides are normed.
            let site_named = (!world.characters.contains_key(&to)).then(|| world.places[&here].sites.iter().find(|s| s.kind == to || norm(&content.building_name(&s.kind)) == norm(&to)).map(|s| s.id)).flatten();
            if let Some(id) = site_named.or_else(|| to.rsplit(|ch: char| !ch.is_ascii_digit()).next().and_then(|d| d.parse::<u64>().ok()).filter(|id| world.places[&here].sites.iter().any(|s| s.id == *id))) {
                let coins = items.get(COINS).copied().unwrap_or(0);
                // George and Jaquki gave bones to the Pact's wall of skulls, 236 bones short, and were
                // refused (session 1200): materials given go in, as working on it would bring them.
                if coins == 0 {
                    let got = bring(world, content, cid, &here, id, Some(&items));
                    let s = world.places[&here].sites.iter().find(|s| s.id == id).unwrap();
                    let name = content.building_name(&s.kind);
                    if got.is_empty() {
                        return Err(format!("the {name} #{id} wants {}, and you have none of what you named at hand", content.bag_text(&s.needed)));
                    }
                    let rest = if s.needed.is_empty() { "; it wants no more materials, only work".to_string() } else { format!("; it still wants {}", content.bag_text(&s.needed)) };
                    log.push(tick, "supply", Some(&here), &[cid], format!("{me} puts {} into the {name} #{id}{rest}.", content.bag_text(&got)));
                    start(world, cid, action, "giving".into(), 1, why, Bag::new());
                    return Ok(());
                }
                if items.len() > 1 {
                    return Err("give coins and materials to a construction one at a time".into());
                }
                // A purse given with no coins in hand wrapped them to four billion (review of Oct 23).
                if coins > c.coins {
                    return Err(format!("you carry only {} coins", c.coins));
                }
                world.characters.get_mut(cid).unwrap().coins -= coins;
                let s = world.places.get_mut(&here).unwrap().sites.iter_mut().find(|s| s.id == id).unwrap();
                s.purse += coins;
                let (name, purse) = (content.building_name(&s.kind), s.purse);
                log.push(tick, "give", Some(&here), &[cid], format!("{me} puts {coins} coins in the purse of the {name} #{id} ({purse} in all): it pays whoever works on it {SITE_WAGE} an hour and, the fatter it is, the more for what they bring."));
                start(world, cid, action, "giving".into(), 1, why, Bag::new());
                return Ok(());
            }
            // Pete gave panels to the well #46566 he had just finished, Will coins to the standing well
            // #45964, and were told "no one called creature:46566 lives in the valley now" (session 951).
            if let Some(id) = to.strip_prefix("creature:").and_then(|d| d.parse::<u64>().ok()).filter(|id| !world.creatures.iter().any(|m| m.id == *id)) {
                let p = &world.places[&here];
                let what = p.buildings.iter().find(|b| b.id == id).map_or(format!("no construction #{id} is open here (a finished one wants nothing more)"), |b| format!("the {} #{id} stands built, not under construction", content.building_name(&b.kind)));
                let sites: Vec<String> = p.sites.iter().map(|s| format!("{} #{}", content.building_name(&s.kind), s.id)).collect();
                let open = if sites.is_empty() { "nothing is under construction here".to_string() } else { format!("under construction here: {}: its purse takes coins, its materials go in by working on it", sites.join(", ")) };
                return Err(format!("{what}; {open}"));
            }
            // Velora, at Smugglers' Stair with 9 wheat spirit, gave to "brotherhood" three times
            // and was told to deposit there (session 420): a people's name in short is that people.
            let to = match world.factions.keys().find(|k| !world.characters.contains_key(&to) && k.starts_with(to.as_str())) {
                Some(k) if !to.is_empty() => k.clone(),
                _ => to,
            };
            // Pete and Jaquki gave eggs and honey "to bloodbriar", others "to stockpile" or "common_store",
            // six failures in sessions 1010-1023: a people's home, or the store itself, is that people's store.
            // Seraphine Vex at Ashford gave 500 coins "to Ashford Folk stockpile" and was sent to her
            // own people's store at Spice Isle (session 2524): a people named is that people's store.
            let named = world.factions.iter().find(|(_, f)| to.to_lowercase().contains(&f.name.to_lowercase()));
            let to = match world.factions.iter().find(|(_, f)| f.home == to).or(named) {
                _ if world.characters.contains_key(&to) || world.factions.contains_key(&to) => to,
                Some((k, _)) => k.clone(),
                None if ["stock", "store", "treasury"].iter().any(|w| to.contains(w)) => c.faction.clone(),
                None => to,
            };
            // Giving to a settlement (any faction, at its home) fills its stockpile. In session 36
            // gifts to "grey_wardens" away from the Crossroads were told no such people lived.
            if let Some(f) = world.factions.get(&to).filter(|f| f.home != here) {
                return Err(format!("{} is at {}; give it there, or to someone here", stockpile_of(&f.name), world.place_name(&f.home)));
            }
            // Giving to one's own stockpile is depositing (which pours drawn water out), but coins given
            // fill the treasury: Sherlock, the Wardens' last, voted a guard and had no way to fund it,
            // stored coins going to his chest (session 717).
            if to == c.faction {
                let mut items = items;
                let Some(coins) = items.remove(COINS).filter(|n| *n > 0) else {
                    return begin(world, content, cid, Action::Deposit { items }, why, log);
                };
                // Corvin gave Rufus 458 coins, then the treasury the same 458 he no longer had, and
                // his purse wrapped to four billion (session 743).
                if coins > c.coins {
                    return Err(format!("you carry only {} coins", c.coins));
                }
                // The goods first: coins put in before a full store refused them were given again on the retry (Oct 29 2026).
                let goods = !items.is_empty();
                if goods {
                    begin(world, content, cid, Action::Deposit { items }, why, log)?;
                }
                world.characters.get_mut(cid).unwrap().coins -= coins;
                let f = world.factions.get_mut(&to).unwrap();
                f.treasury += coins;
                log.push(tick, "give", Some(&here), &[cid], format!("{me} gives {coins} coins to the treasury of {} ({} in all), for their council to spend.", f.name, f.treasury));
                if !goods {
                    start(world, cid, action, "giving".into(), 1, why, Bag::new());
                }
                return Ok(());
            }
            if crate::wyrm::of_people(world, &to).is_some() {
                return Err("the Old Wyrm's hoard takes no gifts: what is laid there buys nothing; tribute is paid to the wyrm itself while it circles over a people's home".into());
            }
            // Corvin paid Bob his 143 coins three times in twelve hours, and Aki gave Gareth the same
            // 3 firepots twice more, told only he carried none (session 696): the same gift is made once.
            let since = tick.saturating_sub(GIVEN_HOURS);
            let wanted = norm_bag(content, &asked);
            let gave = |like: &dyn Fn(&Bag) -> bool| c.thoughts.iter().rev().filter(|t| t.tick >= since && t.failed.is_none() && t.action.starts_with("give"))
                .find(|t| t.action.find("{\"items\"").and_then(|i| serde_json::from_str::<Value>(&t.action[i..]).ok())
                    .is_some_and(|v| v["to"].as_str() == Some(to.as_str()) && serde_json::from_value::<Bag>(v["items"].clone()).is_ok_and(|b| like(&norm_bag(content, &b)))));
            let given = gave(&|b| *b == wanted);
            if world.factions.contains_key(&to) {
                // Aki "gave" the Pact's store 5 plank four times, carrying none, to take them from it (session 1056).
                if items.iter().all(|(k, _)| k != COINS && c.inventory.get(k).is_none_or(|n| *n == 0)) {
                    let f = &world.factions[&to];
                    // Jack gave Ashford's store his tell-bells and biscuits, then gave them again four times,
                    // told only that a gift never takes out (session 2016): a gift made is told as made.
                    if let Some(t) = gave(&|b| wanted.keys().all(|k| b.contains_key(k))) {
                        let msg = format!("you gave {} to {} at {}:00 already: it is theirs now; giving is done, do the next thing", bag_text_coins(content, &asked), stockpile_of(&f.name), hour_of(t.tick));
                        stored_done(world, content, cid, &asked);
                        return Err(msg);
                    }
                    return Err(format!("you carry none of it: a gift puts into {}, never takes out; to get goods from it, offer one of their people a trade or order it of them (maker \"{to}\")", stockpile_of(&f.name)));
                }
                store(world, content, cid, &to, &items)?;
                let own = world.factions.get(&c.faction).map_or("your people".to_string(), |f| f.name.clone());
                log.push(tick, "give", Some(&here), &[cid], format!("{me} gives {} to {}, a gift: theirs now, not {own}'s.", bag_text_coins(content, &items), stockpile_of(&world.factions[&to].name)));
                repay_credit(world, content, cid, &to, &items, log);
                start(world, cid, action, "giving".into(), 1, why, Bag::new());
                return Ok(());
            }
            // In session 31 Sabine starved beside bread, "giving" it to herself 14 times.
            // Cerys "gave" grain to herself five times to keep it behind her own doors, homeless,
            // her storehouse only room in Ashford's stockpile (session 360): giving to oneself puts away at home.
            if to == cid {
                // Rufus, hunger 82, was shown honeycomb and fish as food, eaten by themselves only
                // past 85, and gave himself honeycomb, wheat and fish eight times in two sessions
                // (1870-1871): food or drink given to oneself while hungry or thirsty is eaten.
                let ch = world.characters.get_mut(cid).unwrap();
                let mut ate = Bag::new();
                for (k, n) in &items {
                    let Some(d) = content.items.get(k) else { continue };
                    for _ in 0..*n {
                        if !((d.hunger > 0 && ch.hunger >= 50.0) || (d.thirst > 0 && ch.thirst >= 50.0)) || !bag_take(&mut ch.inventory, k, 1) { break; }
                        ch.hunger = (ch.hunger - d.hunger as f32).max(0.0);
                        ch.thirst = (ch.thirst - d.thirst as f32).max(0.0);
                        crate::sim::boon(ch, &d.boons);
                        bag_add(&mut ate, k, 1);
                    }
                }
                if !ate.is_empty() {
                    log.push(tick, "eat", Some(&here), &[cid], format!("{me} eats {}.", content.bag_text(&ate)));
                    start(world, cid, action, "eating".into(), 1, why, Bag::new());
                    return Ok(());
                }
                let home = home_of(world, content, cid).map(|(pid, h)| (pid.to_string(), h.id));
                return match home {
                    Some((pid, _)) if pid == here => begin(world, content, cid, Action::Stash { put: items, take: Bag::new() }, why, log),
                    _ if has_chest(world, content, &c) => begin(world, content, cid, Action::Stash { put: items, take: Bag::new() }, why, log),
                    Some((pid, id)) => Err(format!("you cannot give to yourself; your own goods keep in your home #{id} at {}: put them away there", world.place_name(&pid))),
                    None => Err(format!("you cannot give to yourself, and you have no home to keep goods only you open (a storehouse is only room for your people's stockpile): {}", home_blocker(world, content, &c).err().unwrap_or("take an empty house of your people's, or lay the foundations of a house with yourself as owner".into()))),
                };
            }
            // Ted gave Iven 5 iron hoops in a day "to earn the held payment", unpaid, while Iven ordered
            // hoops of the Pact at 149c (session 2528): a gift of what the one here has on order,
            // that the giver may fill, fills the order and is paid.
            let ordered = world.orders.iter().find(|o| o.by == to && !o.ready && o.store.is_empty() && (o.maker.is_empty() || o.maker == cid || o.maker == c.faction) && wanted.len() == 1 && wanted.contains_key(&o.item)).map(|o| o.id);
            if let Some(order) = ordered {
                return begin(world, content, cid, Action::Deliver { order }, why, log);
            }
            // Jack gave Nick a casualty litter, took a second from the store for him and was told three
            // times he had given it already (session 1320): what was fetched from the store since is a new gift.
            let fetched = |at: u64| asked.keys().all(|k| c.mind.stocked.get(k).is_some_and(|m| !m.1 && m.0 > at));
            if let Some(t) = given.filter(|t| !fetched(t.tick)) {
                stored_done(world, content, cid, &asked);
                // Bob gave Father Cain a bandage six more times on a two-day-old whisper that Cain was hurt,
                // Cain long whole (session 1053): a healing gift's refusal says how the one it was for stands.
                let hurt = match world.characters.get(&to) {
                    Some(p) if asked.keys().all(|k| content.items.get(k).is_some_and(|d| d.heal > 0)) => if p.health >= 100.0 {
                        format!("; {} is whole now (health 100): there is no wound to dress", p.name)
                    } else {
                        format!("; {} stands at health {:.0}: to mend them yourself, dress their wounds (tend), which uses the bandage from your own pack", p.name, p.health)
                    },
                    _ => format!("; it was a gift: {} has no order of it open to you, so no pay is held for it", world.char_name(&to)),
                };
                return Err(format!("you gave {} {} at {}:00 already, so it is in their hands: giving it again would give it twice{hurt}; do the next thing, or name another amount if you mean to give more", world.char_name(&to), bag_text_coins(content, &asked), hour_of(t.tick)));
            }
            let off: Bag = items.iter().map(|(k, n)| (k.clone(), n.saturating_sub(own.get(k).copied().unwrap_or(0)).min(stall.get(k).copied().unwrap_or(0)))).filter(|(_, n)| *n > 0).collect();
            if !off.is_empty() && is_present(world, cid, &to) {
                let st = world.stalls.get_mut(cid).unwrap();
                for (k, n) in &off {
                    bag_take(&mut st.goods, k, *n);
                }
                char_give(world.characters.get_mut(cid).unwrap(), &off);
                log.push(tick, "stall", Some(&here), &[cid], format!("{me} takes {} off their stall to give.", content.bag_text(&off)));
            }
            let short: Bag = items.iter().map(|(k, n)| (k.clone(), n.saturating_sub(held(k)))).filter(|(k, n)| *n > 0 && stocked.get(k).copied().unwrap_or(0) >= *n).collect();
            if !short.is_empty() && is_present(world, cid, &to) {
                let f = world.factions.get_mut(&c.faction).unwrap();
                for (k, n) in &short {
                    bag_take(&mut f.stockpile, k, *n);
                }
                char_give(world.characters.get_mut(cid).unwrap(), &short);
                if let Some(to_c) = world.characters.get_mut(&to) {
                    for (k, v) in &short {
                        bag_add(&mut to_c.drawn, k, *v);
                    }
                }
                log.push(tick, "withdraw", Some(&here), &[cid], format!("{me} takes {} from the stockpile to give.", content.bag_text(&short)));
            }
            hand_over(world, content, cid, &to, &items, log)?;
            start(world, cid, action, "giving".into(), 1, why, Bag::new());
        }
        Action::Offer { mut to, mut give, mut want, pay_later_hours } => {
            // 448 pleas (an empty give) in sessions 338-348 won 6 gifts: Petra, with 776 coins, begged
            // Edda for flour, Hester for plank and Tobias for 4 coins. Point at what can work instead.
            // Still 15 in session 405, Tilda with 1022 coins asking for one waybread: a plea for goods
            // from a full purse offers their worth in coins.
            let worth: u32 = want.iter().map(|(k, n)| n * content.items.get(k).map_or(0, |d| d.value.max(1))).sum();
            if give.is_empty() && !want.contains_key(COINS) && bag_parse_check(content, &want).is_ok() && (1..=c.coins).contains(&worth) {
                give.insert(COINS.into(), worth);
            }
            // Malachias, 4 coins in purse, asked 6 bread on credit with give {} twice (session 580).
            if give.is_empty() {
                return Err(format!("a bare plea is almost always turned down (6 of 448 were taken); offer coins (you have {}) or goods for it, buy it at a stall, order it, or ask in talk, where a gift can change hands; to hand over what you carry, give it{}", c.coins, if worth > c.coins { format!("; on credit, give names what you will pay later, e.g. {{\"coins\": {worth}}}") } else { String::new() }));
            }
            bag_parse_check(content, &give)?;
            // Asking nothing back is a gift: Ysolde's plank and coins for Liora failed so (session 180).
            if !give.is_empty() && want.values().all(|v| *v == 0) {
                return begin(world, content, cid, normalize(world, content, Action::Give { to, items: give }), why, log);
            }
            bag_parse_check(content, &want)?;
            // Corvin Thorne wanted sealed offers carried by bird to whoever is named, with no public
            // notice (session 853): 0 of 16 stall buys crossed peoples, every deal waiting on a meeting.
            let away = world.characters.get(&to).is_some_and(|o| o.alive && o.id != cid) && !is_present(world, cid, &to);
            let bird = if away { bird_at_hand(world, content, &c) } else { None };
            if !is_present(world, cid, &to) && bird.is_none() {
                let e = not_here(world, cid, &to);
                return Err(if away { format!("{e}, or send your offer sealed by a messenger bird (a farmer rears pigeons: rear_pigeons at a farm)") } else { e });
            }
            if world.characters[&to].asleep {
                return Err(format!("{} is asleep", world.char_name(&to)));
            }
            if let Some(t) = turned_down(world, &c, &to) {
                return Err(format!("{} turned down your offer {}h ago and will hear no other from you for {}h; trade with someone else, sell at a stall, or order what you need", world.char_name(&to), world.tick - t, t + REFUSED_HOURS - world.tick));
            }
            // Session 2552: 9 of 13 failed offers asked one who carried none of it, the goods listed
            // beside another here ("Raivo has charcoal" read off "ilyra (24 charcoal), raivo (1 flax
            // rope)"); 219 so in the 100 sessions before. Asked of one with none, the offer goes to one awake
            // here who carries it all.
            let goods: Vec<(&String, &u32)> = want.iter().filter(|(k, _)| *k != COINS).collect();
            let none = |o: &Character| goods.iter().all(|(k, _)| o.inventory.get(*k).copied().unwrap_or(0) == 0);
            if !goods.is_empty() && none(&world.characters[&to]) {
                let holder = beside(world, cid).into_iter().find(|o| o.id != cid && !o.asleep && turned_down(world, &c, &o.id).is_none()
                    && goods.iter().all(|(k, n)| o.inventory.get(*k).copied().unwrap_or(0) >= **n));
                if let Some(o) = holder {
                    to = o.id.clone();
                }
            }
            // Grist offered Mordekai coins for a bone he did not have 6 times (wild session 57).
            // Session 234: Cerys asked Hester for 11, 23, 50, 5 and 9 plank blind, and Mordekai for 4, 2, 3;
            // say what they hold, and what their stall here sells.
            let t = &world.characters[&to];
            // Session 1860: Vittoria asked Iven, shown carrying 1 fish, for 2, Second-hand Mikey asked Beard
            // (1 bread) for 6, Fuocanti asked Artefici (9 plank) for 10: 4 of 9 failed offers. Goods the
            // other carries some of are asked as many as they carry, the give cut to match the worth.
            let partly: Bag = want.iter().filter(|(k, n)| *k != COINS && (1..**n).contains(&t.inventory.get(*k).copied().unwrap_or(0))).map(|(k, _)| (k.clone(), t.inventory[k])).collect();
            if !partly.is_empty() && want.iter().all(|(k, n)| partly.contains_key(k) || (k != COINS && t.inventory.get(k).copied().unwrap_or(0) >= *n)) {
                let worth = |b: &Bag| b.iter().map(|(k, n)| *n as u64 * content.items.get(k).map_or(1, |d| d.value.max(1)) as u64).sum::<u64>().max(1);
                let before = worth(&want);
                want.extend(partly);
                let after = worth(&want);
                for n in give.values_mut() {
                    *n = ((*n as u64 * after).div_ceil(before) as u32).max(1);
                }
            }
            // Session 363: "Nella doesn't carry 3 iron hoops, 3 plank; they carry 2 iron hoops, 9 plank",
            // and sellers asked buyers for more coins than their purse 9 times: name only what falls short.
            if !has_own(world, t, &want) {
                let held = |k: &String| if k == COINS { t.coins } else { t.inventory.get(k).copied().unwrap_or(0) };
                let short: Bag = want.iter().filter(|(k, n)| held(k) < **n).map(|(k, n)| (k.clone(), *n)).collect();
                let have: Bag = short.keys().map(|k| (k.clone(), held(k))).collect();
                let mut e = format!("{} carries only {} (you asked {}): ask no more than they carry", t.name, bag_text_coins(content, &have), bag_text_coins(content, &short));
                if let Some(st) = world.stalls.get(&to).filter(|st| st.place == here) {
                    let sold: Bag = short.keys().filter_map(|k| st.goods.get(k).map(|n| (k.clone(), *n))).collect();
                    if !sold.is_empty() {
                        e += &format!(", and their stall here sells {}: buy it", content.bag_text(&sold));
                    }
                }
                let me = &world.characters[cid];
                for h in short.keys().filter(|k| *k != COINS).filter_map(|k| home_holds(world, content, me, k)) {
                    e += &format!("; {h}");
                }
                // Session 384: Old Hesk asked Petra (4 times), Lyra and Tobias for a ledger board none
                // of them had, while the Ashford and Vel stockpiles held 36: say where it is to be had.
                // Session 1668: Pete, Ted and Jack asked Father Cain, who carried 1, for 3 wax candles 9 times,
                // told only "ask no more than they carry": name the ways to the rest too.
                for k in short.keys().filter(|k| *k != COINS && home_holds(world, content, me, k).is_none()) {
                    e += &where_to_get(world, content, me, k, false);
                }
                return Err(e);
            }
            if pay_later_hours > 0 && world.characters[&to].faction == c.faction {
                return Err(KIN_NO_DEBT.into());
            }
            // A trade paid now hands over only what one carries.
            // Only what falls short, and where one's own is to be had: Jack, with 87,265 coins, offered
            // 200 coins and an iron ingot and was told he did not carry "200 coins, 1 iron ingot" (session 2480).
            if pay_later_hours == 0 && !char_has(&c, &give) {
                let held = |k: &String| if k == COINS { c.coins } else { c.inventory.get(k).copied().unwrap_or(0) };
                let short: Bag = give.iter().filter(|(k, n)| held(k) < **n).map(|(k, n)| (k.clone(), *n)).collect();
                let have: Bag = short.keys().map(|k| (k.clone(), held(k))).collect();
                let mut e = format!("you do not carry {} (you have {}): offer what is in your pack, or name pay_later_hours to owe it", bag_text_coins(content, &short), bag_text_coins(content, &have));
                for h in short.keys().filter(|k| *k != COINS).filter_map(|k| home_holds(world, content, &c, k)) {
                    e += &format!("; {h}");
                }
                return Err(e);
            }
            // Hester owed Petra 90 coins "within 1h", one hour of work (lab): a debt runs a day to a week.
            let pay_later_hours = if pay_later_hours == 0 { 0 } else { pay_later_hours.clamp(24, 168) };
            let later = if pay_later_hours > 0 { format!(" (paid within {pay_later_hours}h)") } else { String::new() };
            let (terms, by) = (format!("{} for {}{later}", bag_text_coins(content, &give), bag_text_coins(content, &want)), world.char_name(&to));
            if let Some((b, _, hand)) = &bird {
                spend_bird(world, content, cid, b, hand);
                log.push(tick, "offer", None, &[cid, &to], format!("{me}'s {} finds {by} with a sealed offer: {terms}.", content.item_name(b)));
            } else {
                log.push(tick, "offer", Some(&here), &[cid, &to], format!("{me} offers {by} {terms}."));
            }
            world.offers.push(Offer { from: cid.into(), to, give, want, pay_later_hours, bird: bird.is_some(), loan: false, bribe: false });
            start(world, cid, action, "making an offer".into(), 1, why, Bag::new());
        }
        // The Brotherhood asked to set up a bank lending at 22% (proposal, session 1203): a lender
        // could not offer coins now for more later, only a borrower ask on credit.
        Action::Lend { to, coins, back, hours } => {
            if coins == 0 || coins > c.coins {
                return Err(format!("lend only coins you carry (you have {})", c.coins));
            }
            if back < coins {
                return Err(format!("back is all they owe you, at least the {coins} lent: at a fifth more, {}", coins + coins / 5));
            }
            if !is_present(world, cid, &to) {
                return Err(not_here(world, cid, &to));
            }
            if world.characters[&to].faction == c.faction {
                return Err(KIN_NO_DEBT.into());
            }
            if world.characters[&to].asleep {
                return Err(format!("{} is asleep", world.char_name(&to)));
            }
            if let Some(t) = turned_down(world, &c, &to) {
                return Err(format!("{} turned down your offer {}h ago and will hear no other from you for {}h", world.char_name(&to), world.tick - t, t + REFUSED_HOURS - world.tick));
            }
            let hours = if hours == 0 { 72 } else { hours.clamp(24, 336) };
            log.push(tick, "offer", Some(&here), &[cid, &to], format!("{me} offers {} a loan of {coins} coins, {back} to be paid back within {hours}h.", world.char_name(&to)));
            world.offers.push(Offer { from: cid.into(), to, give: Bag::from([(COINS.into(), coins)]), want: Bag::from([(COINS.into(), back)]), pay_later_hours: hours, bird: false, loan: true, bribe: false });
            start(world, cid, action, "offering a loan".into(), 1, why, Bag::new());
        }
        // The user, Nov 17 2026: trust is the way to another people's secrets, and buying one of
        // their own the quick, dear and dangerous road to their inner circle.
        Action::Bribe { to, coins } => {
            if coins == 0 || coins > c.coins {
                return Err(format!("bribe only with coins you carry (you have {})", c.coins));
            }
            if world.guise(&c).is_some() {
                return Err("no one sells their own people to a face they cannot know: bribe unmasked".into());
            }
            // A masked one's people cannot be told: buying them buys nothing.
            let t = world.characters.get(&to).filter(|t| t.alive && t.id != cid && world.guise(t).is_none()).ok_or("name one of another people here, unmasked")?;
            if t.faction == c.faction || !world.factions.contains_key(&t.faction) {
                return Err(format!("{} is not of another people: bribe one of another people to be your eyes among them", t.name));
            }
            if !is_present(world, cid, &to) {
                return Err(not_here(world, cid, &to));
            }
            if t.asleep {
                return Err(format!("{} is asleep", t.name));
            }
            if let Some(h) = turned_down(world, &c, &to) {
                return Err(format!("{} turned you down {}h ago and will hear no other from you for {}h; try another of them", t.name, world.tick - h, h + REFUSED_HOURS - world.tick));
            }
            let people = world.factions[&t.faction].name.clone();
            log.push_data(tick, "offer", None, &[cid, &to], format!("{me} quietly offers {} {coins} coins to be their inside hand among the {people}.", t.name), json!({"bribe": true}));
            world.offers.push(Offer { from: cid.into(), to, give: Bag::from([(COINS.into(), coins)]), want: Bag::new(), pay_later_hours: 0, bird: false, loan: false, bribe: true });
            start(world, cid, action, "offering a bribe".into(), 1, why, Bag::new());
        }
        Action::Deposit { items } => {
            bag_parse_check(content, &items)?;
            let f = world.factions.get(&c.faction).ok_or("you have no faction")?;
            if f.home != here {
                return Err("you can only deposit at your home settlement".into());
            }
            // Drawn water is not stored but poured out: people emptied their packs of it 23 times
            // in vain once packs had a weight (lab).
            let (poured, items): (Bag, Bag) = items.into_iter().partition(|(k, _)| world.drawn_at_home(&c.faction, k, content));
            if !poured.is_empty() {
                // Will the Farmer drew water and poured it out at Bloodbriar 20 times in session 730, and Roadman
                // George 28 at a time in 731, for a winter reserve the spring already is: once a day, then it fails.
                // Before the pack check: Jaquki, his 62 water poured out, was told only "you do not carry 2 water"
                // and poured again 5 times in session 846, his plan kept.
                let day_start = world.tick - hour_of(world.tick);
                let named = |a: &str| poured.keys().any(|k| a.contains(&format!("\"{k}\"")) || a.contains(&format!("\"{}\"", content.item_name(k))));
                if c.thoughts.iter().any(|t| t.tick >= day_start && t.failed.is_none() && (t.action.starts_with("deposit") || t.action.starts_with("give")) && named(&t.action)) {
                    stored_done(world, content, cid, &poured);
                    return Err(format!("you poured out {} here already today: the source here gives it to every craft and thirst at home, so your people need no store of it; keep what you carry for the road and do the next thing", content.bag_text(&poured)));
                }
                if !char_has(&c, &poured) {
                    return Err(format!("you do not carry {}", content.bag_text(&poured)));
                }
                let me_c = world.characters.get_mut(cid).unwrap();
                for (k, v) in &poured {
                    bag_take(&mut me_c.inventory, k, *v);
                }
                log.push(tick, "deposit", Some(&here), &[cid], format!("{me} pours out {}: the source here gives it to every craft and thirst at home, so none is stored while it runs.", content.bag_text(&poured)));
                if items.is_empty() {
                    start(world, cid, Action::Deposit { items: poured }, "pouring out water".into(), 1, why, Bag::new());
                    return Ok(());
                }
            }
            // Aki and Raivo "stored" honey-cured meat and hams already in, 16 times in session 687,
            // told it failed though done: what pack and home hold none of, and the stockpile holds, is in.
            let own = own_goods(world, &c);
            // Seraphine Vex stored her pack's 9 calling birds, then tried 5 times to store the ones on her
            // stall, told storing was done and her plan cleared (session 933): name the stall and its take.
            let unowned: Vec<&String> = items.keys().filter(|k| *k != COINS && own.get(*k).is_none_or(|n| *n == 0)).collect();
            let on_stall: Bag = world.stalls.get(cid).filter(|s| s.place == here && unowned.len() == items.len())
                .map(|s| unowned.iter().filter_map(|k| s.goods.get(*k).filter(|n| **n > 0).map(|n| ((*k).clone(), *n))).collect()).unwrap_or_default();
            // Told so, Beard still tried 12 times to store the iron mail on his stall, and Aki his honey 6
            // (sessions 1060-1074): storing what stands on one's own stall here takes it off and stores it.
            if !on_stall.is_empty() {
                let take: Bag = on_stall.iter().map(|(k, n)| (k.clone(), (*n).min(items[k]))).filter(|(_, n)| *n > 0).collect();
                stall(world, content, cid, Bag::new(), Bag::new(), take, String::new(), log)?;
                return begin(world, content, cid, Action::Deposit { items }, why, log);
            }
            let held: Bag = items.keys().filter(|k| *k != COINS && own.get(*k).is_none_or(|n| *n == 0)).filter_map(|k| f.stockpile.get(k).filter(|n| **n > 0).map(|n| (k.clone(), *n))).collect();
            // Told it was done, Rufus, Pete and Mikey stored the same goods again 3-6 times a day (sessions 692-693):
            // a second time it fails, so three such leave the choice until tomorrow.
            let day_start = world.tick.saturating_sub(24);
            let again = |b: &Bag| {
                let mut args = c.thoughts.iter().filter(|t| t.tick > day_start && t.action.starts_with("deposit")).filter_map(|t| t.action.find("{\"items\"").map(|i| &t.action[i..]));
                args.any(|a| b.keys().any(|k| a.contains(&format!("\"{k}\"")) || a.contains(&format!("\"{}\"", content.item_name(k)))))
            };
            // Pete read "you carry none of 78 iron ore" as 3 still in his pack and stored them 5 more times (session 957).
            let done_again = |b: &Bag| format!("you carry none of it and stored it earlier today: the stockpile holds {}, and a craft here draws on it there; storing is done, do the next thing", content.bag_text(b));
            if !items.is_empty() && held.len() == items.len() && again(&held) {
                stored_done(world, content, cid, &held);
                return Err(done_again(&held));
            }
            if !items.is_empty() && held.len() == items.len() {
                log.push(tick, "deposit", Some(&here), &[cid], format!("{me} finds {} already in the stockpile: nothing more to store.", content.bag_text(&held)));
                // Recorded with what it named: kept as "{}", Alban "stored" a decoy strongbox already in twice,
                // never told storing was done, then took it out to store it again (session 972, chat note 96.1).
                start(world, cid, Action::Deposit { items: held }, "storing".into(), 1, why, Bag::new());
                return Ok(());
            }
            // What one carries of it is stored; the rest is named, or the deed is already done.
            // Cerys stored parched grain she did not carry and her last 2 cooked fish 10 times,
            // told only that she kept 2 food (session 288): name what she has, or that she has none.
            let carried = carried_of(&c, items);
            let items = keep_back(&c, carried.clone());
            if items.is_empty() {
                // Will stored 55,401 coins his chest at home already held, to pay a claim, and was
                // told only "you carry 0 coins" (session 2288): they are stored; the treasury is a give.
                let chest = c.chest.get(COINS).copied().unwrap_or(0);
                if carried.contains_key(COINS) && c.coins == 0 && chest > 0 && has_chest(world, content, &c) {
                    return Err(format!("your {chest} coins already lie in your chest here, where stored coins go, and at home they are spent as if carried; to put coins in your people's treasury give them to {}; to pay someone, give or offer to them", c.faction));
                }
                if !char_has(&c, &carried) {
                    let have: Bag = carried.keys().map(|k| (k.clone(), if k == COINS { c.coins } else { c.inventory.get(k).copied().unwrap_or(0) })).collect();
                    return Err(format!("you carry {}: nothing of it to store", bag_text_coins(content, &have)));
                }
                return Err(format!("your last {KEEP_COINS} coins never leave your pack; store goods, or coins above that; coins stored go to your own chest: for the treasury give them to {}, from pack or chest", c.faction));
            }
            let mut items = items;
            // Coins go into one's own chest, not the treasury, where only a council could spend them;
            // once the goods are in, so a store that refused them leaves the coins where they were (Oct 29 2026).
            let chest = items.get(COINS).copied().filter(|_| has_chest(world, content, &c));
            if chest.is_some() {
                items.remove(COINS);
            }
            // Will the Farmer put seed wheat away at home, then stored wheat he no longer carried: it came
            // from his home, told only "adds 8 wheat", and he put the reserve away 6 more times in vain (session 990).
            let from_home: Bag = items.iter().filter(|(k, _)| *k != COINS).map(|(k, n)| (k.clone(), n.saturating_sub(c.inventory.get(k).copied().unwrap_or(0)))).filter(|(_, n)| *n > 0).collect();
            let from_home = if from_home.is_empty() { String::new() } else { format!(", taking {} of it from their home or chest", content.bag_text(&from_home)) };
            if !items.is_empty() {
                store(world, content, cid, &c.faction, &items)?;
            }
            if let Some(n) = chest {
                let me_c = world.characters.get_mut(cid).unwrap();
                me_c.coins -= n;
                bag_add(&mut me_c.chest, COINS, n);
                log.push(tick, "stash", None, &[cid], format!("{me} puts away {n} coins in their own chest, not the treasury (coins for it are given to {}).", c.faction));
                if items.is_empty() {
                    start(world, cid, action, "storing goods".into(), 1, why, Bag::new());
                    return Ok(());
                }
            }
            // What the armoury lent goes back first, and is lent no more (chat notes 348.1, 350.1).
            let me_c = world.characters.get_mut(cid).unwrap();
            for (k, n) in &items {
                let back = me_c.lent.get(k).copied().unwrap_or(0).min(*n);
                if back > 0 {
                    bag_take(&mut me_c.lent, k, back);
                    if !me_c.declined.contains(k) {
                        me_c.declined.push(k.clone());
                    }
                }
            }
            stock_moved(world, cid, &items, true);
            tally(world, content, cid, &items, true);
            let paid = store_buys(world, content, cid, &c.faction, &items);
            let (kind, paid) = if paid > 0 { ("store_buy", format!(", paid {paid} coins from its treasury for what the store lacked")) } else { ("deposit", String::new()) };
            log.push(tick, kind, Some(&here), &[cid], format!("{me} adds {} to the stockpile{from_home}{paid}.", bag_text_coins(content, &items)));
            start(world, cid, action, "storing goods".into(), 1, why, Bag::new());
        }
        Action::Sell { items } => {
            caravan_open(world, content, &c, &here)?;
            let d = &content.caravan;
            if !caravan_buys_at(world, content, &here) {
                return Err(format!("the boats buy nothing at {}: wary of a thieves' landing, they only sell; sell to folk who come here, from a stall or your pack, or carry it to the caravan at {} until {}",
                    world.place_name(&here), world.place_name(d.place_at(tick)), clock(tick + d.stays_hours - d.stay(tick).unwrap_or(0))));
            }
            bag_parse_check(content, &items)?;
            if items.contains_key(COINS) {
                return Err("coins are not wares".into());
            }
            // Brenna, carrying two of three wares asked, was told she carried none (session 580).
            let short: Bag = items.iter().filter(|(k, n)| c.inventory.get(*k).copied().unwrap_or(0) < **n).map(|(k, n)| (k.clone(), *n)).collect();
            // Aki offered the caravan 40 and 10 beeswax off her stall six times (session 1281), each
            // time sent to take it off the stall, though it pays nothing for beeswax: say that first.
            if !short.is_empty() && items.keys().any(|k| caravan_pays(world, content, k) > 0) {
                let home: String = short.keys().filter_map(|k| home_holds(world, content, &c, k)).map(|h| format!("; {h}")).collect();
                return Err(format!("you do not carry {}{home}{}", content.bag_text(&short), stall_holds(world, content, cid, short.keys())));
            }
            // Beard sold the greataxe the Pact's armoury lent him to the boats at the Stair (chat
            // note 332.1): what was lent is the people's, and the caravan buys none of it either.
            let has = |k: &str| c.inventory.get(k).copied().unwrap_or(0);
            if let Some(k) = items.iter().find(|(k, n)| { let l = c.lent.get(*k).copied().unwrap_or(0).min(has(k)); l > 0 && **n + l > has(k) }).map(|(k, _)| k) {
                return Err(format!("the {} is your people's, lent you by their armoury: the caravan buys none of it; put it back in their store if you have no use for it", content.item_name(k)));
            }
            if let Some(k) = items.keys().find(|k| worn_kept(content, &c, k)) {
                return Err(format!("you fight with your {}: the caravan buys nothing you wear (a better one carried takes its place, and then it sells); hand it to someone if you mean to part with it", content.item_name(k)));
            }
            let (mut sold, mut got, mut hot_sold, mut hot_paid) = (Bag::new(), 0, Bag::new(), 0);
            for (k, n) in &items {
                let warm = hot(world, cid, k);
                for i in 0..*n {
                    let p = caravan_pays(world, content, k);
                    if p == 0 || world.caravan.purse < p {
                        break;
                    }
                    world.caravan.purse -= p;
                    bag_add(&mut world.caravan.bought, k, 1);
                    bag_add(&mut world.caravan.stock, k, 1);
                    bag_add(&mut sold, k, 1);
                    got += p;
                    if i < warm {
                        bag_add(&mut hot_sold, k, 1);
                        hot_paid += p;
                    }
                }
            }
            if let Some(k) = items.keys().find(|k| unique(content, k)).filter(|_| sold.is_empty()) {
                return Err(format!("the caravan will not carry {} out of the valley: it is one of a kind and stays here; sell or trade it to someone in the valley, or keep it", content.item_name(k)));
            }
            if sold.is_empty() {
                let buys = caravan_offers(world, content, &c);
                let buys = if buys.is_empty() { "nothing you carry".into() } else { buys };
                // Session 165: sellers came back to a spent purse 23 times; name who here could buy.
                let mut rich: Vec<_> = world.characters.values().filter(|o| o.place == here && o.id != cid && o.alive && o.coins >= 50).collect();
                rich.sort_by_key(|o| std::cmp::Reverse(o.coins));
                let rich: Vec<_> = rich.iter().take(3).map(|o| o.name.as_str()).collect();
                let rich = if rich.is_empty() { "; or".into() } else { format!("; {} here carry coins: offer them a trade, or", rich.join(", ")) };
                let glut = caravan_glut(world, content, items.keys());
                return Err(format!("the caravan will not pay for that (its purse holds {} coins{glut}); it would buy {buys}{rich} put it on a stall of your own", world.caravan.purse));
            }
            let (less, back, fenced) = fence(world, content, cid, &hot_sold, hot_paid);
            got -= less;
            world.caravan.purse += back;
            // Wares from a famed people fetch more: the caravan pays a share more for its renown.
            let pct = (world.renown(&c.faction, content) / crate::state::RENOWN_TRADE).min(crate::state::RENOWN_TRADE_MAX);
            let fame = (got * pct / 100).min(world.caravan.purse);
            world.caravan.purse -= fame;
            got += fame;
            // A reckoning tool betters one sale a day, never stacking (the Brotherhood's proposal, session 1097).
            let day = day_of(tick);
            let reckon = if c.haggled < day { (got * haggle(content, &c) / 100).min(world.caravan.purse) } else { 0 };
            world.caravan.purse -= reckon;
            got += reckon;
            let tax = levy(world, &here, cid, got);
            let seller = world.characters.get_mut(cid).unwrap();
            char_take(seller, &sold);
            seller.coins += got - tax.0;
            if reckon > 0 {
                seller.haggled = day;
            }
            let rest = if sold == items { "" } else { " (it would take no more)" };
            let mut famed = if fame > 0 { format!(" ({fame} of them for their people's renown)") } else { String::new() };
            if reckon > 0 {
                famed += &format!(" ({reckon} haggled up, reckoned on the abacus)");
            }
            log.push(tick, "market", Some(&here), &[cid], format!("{me} sells {} to the caravan for {got} coins{famed}{}{rest}.{fenced}", content.bag_text(&sold), tax.1));
            start(world, cid, action, "trading with the caravan".into(), 1, why, Bag::new());
        }
        Action::Buy { items, from } if from.is_empty() && here == content.caravan.port && !items.is_empty()
            && items.keys().any(|k| content.caravan.black.wares.contains(k))
            && !(caravan_here(world, content, &here) && bag_has(world.caravan.stock_at(boats_at(world, content, &here)), &items)) => {
            // A stall or pack here names its owner in "from": Corvin cried grave gold at 95c, and
            // buys meant for the black market at 28-84c went to him, or failed on his price (session 936).
            // The black market: rare goods any hour at wild prices, and the deal may go bad.
            let d = &content.caravan.black;
            if c.lich {
                return Err("the smugglers scatter into the dark at the sight of a lich".into());
            }
            // Velora and Seraphine asked parchment with dye or stone, and the whole buy fell to the absent
            // caravan: "there is no caravan here" 5 times (session 945). Buy the wares, name the rest.
            let (items, rest): (Bag, Bag) = items.into_iter().partition(|(k, _)| d.wares.contains(k));
            let rest = if rest.is_empty() { String::new() } else {
                format!(" (the smugglers deal no {}{})", rest.keys().map(|k| content.item_name(k)).collect::<Vec<_>>().join(", "), rest.keys().map(|k| where_to_get(world, content, &c, k, true)).collect::<String>())
            };
            let day = day_of(tick);
            let asked: Bag = content.fit(&c.inventory, &items.into_iter().map(|(k, n)| (k, n.min(d.most))).collect())?;
            // Adanneon asked 2 iron ingots at 16-48c with 14-59 coins and was turned away 4 times in
            // session 1812, though one was in his purse's reach: sell what the coins cover.
            let mut left = c.coins;
            let items: Bag = asked.iter().filter_map(|(k, n)| {
                let p = d.asks(content, k, day).max(1);
                let m = (*n).min(left / p);
                left -= m * p;
                (m > 0).then(|| (k.clone(), m))
            }).collect();
            let cost = c.coins - left;
            if items.is_empty() {
                let full: u32 = asked.iter().map(|(k, n)| d.asks(content, k, day) * n).sum();
                return Err(format!("the black market asks {full} coins today for {}, real coin only, and {}", content.bag_text(&asked), purse_short(world, content, &c, c.coins)));
            }
            let rest = if items == asked { rest } else { format!("{rest} (the coin ran out for the rest)") };
            world.characters.get_mut(cid).unwrap().coins -= cost;
            let roll: f32 = rand::thread_rng().r#gen();
            if roll < d.knife {
                log.push_data(tick, "theft", Some(&here), &[cid], format!("{me}'s deal at the black market goes bad: the smugglers take {cost} coins and put a knife in them instead of {}.", content.bag_text(&items)), json!({"taken": true}));
                hurt(world, content, cid, d.harm.min(c.health - 5.0).max(0.0), "the black market's knives", log);
            } else {
                let got: Bag = if roll < d.knife + d.short { items.iter().map(|(k, n)| (k.clone(), n / 2)).filter(|x| x.1 > 0).collect() } else { items.clone() };
                let short = if got == items { String::new() } else if got.is_empty() { ", and finds the bundle stuffed with rags".into() } else { format!(", and finds only {} in the bundle", content.bag_text(&got)) };
                char_give(world.characters.get_mut(cid).unwrap(), &got);
                log.push(tick, "market", Some(&here), &[cid], format!("{me} buys {} at the black market for {cost} coins{short}{rest}.", content.bag_text(&items)));
            }
            start(world, cid, action, "dealing at the black market".into(), 1, why, Bag::new());
        }
        // "buy" with no seller named and no caravan here, or one without it: the stall here that has it.
        // Many buys of bread, spice or beeswax where the caravan stood went to it, which lacked
        // them, while a stall there had them: told "the caravan has only ... for sale" (w1, Oct 2026).
        Action::Buy { items, from } if from.is_empty() && (!caravan_here(world, content, &here) || c.lich
            || !bag_has(world.caravan.stock_at(boats_at(world, content, &here)), &items)
                && stalls_here(world, &c).iter().any(|(_, st, _)| items.keys().all(|k| st.goods.contains_key(&stall_key(content, &st.goods, k))))) => {
            let Some(from) = stalls_here(world, &c).into_iter().find(|(_, st, _)| items.keys().all(|k| st.goods.contains_key(&stall_key(content, &st.goods, k)))).map(|(o, _, _)| o) else {
                // Seraphine and Velora asked the black market for linen, lampblack grease and gold wire,
                // which it does not deal, and were told only "there is no caravan here" 4 times (session 987).
                if here == content.caravan.port && !caravan_here(world, content, &here) && !c.lich {
                    let names: Vec<String> = items.keys().map(|k| content.item_name(k)).collect();
                    let srcs: String = items.keys().map(|k| where_to_get(world, content, &c, k, true)).collect();
                    let d = &content.caravan;
                    // With no wagon route the place was empty: "the caravan comes to  on" (session 1812).
                    let to = match d.place_now(tick) { "" => String::new(), p => format!(" to {}", world.place_name(p)) };
                    return Err(format!("the smugglers deal no {}, and the caravan comes{to} on {}{srcs}", names.join(", "), clock(d.next(tick))));
                }
                return caravan_open(world, content, &c, &here);
            };
            return begin(world, content, cid, Action::Buy { items, from }, why, log);
        }
        Action::Buy { items, from } if !from.is_empty() => {
            // Mikey asked Ted for a mason's maul as {"coins":10,"mason's maul":1}, the price beside the good,
            // told only "Ted's pack has only mason's maul 10c" (9 such buys, sessions 2380-2548): coins named
            // beside goods are the price, paid at the seller's.
            let items: Bag = if items.len() > 1 { items.into_iter().filter(|(k, _)| k != COINS).collect() } else { items };
            bag_parse_check(content, &items)?;
            // A stall by a word of its name: 18 buys from Petra's "Lucky the" as "lucky" failed (session 260).
            let here_now = stalls_here(world, &c);
            let from = if here_now.iter().any(|(o, _, _)| *o == from) { from } else {
                here_now.iter().find(|(_, st, _)| st.name.split_whitespace().any(|w| norm(w) == from)).map_or(from, |(o, _, _)| o.clone())
            };
            // One may keep a stall here and cry wares from the pack too: the one that has it all.
            let mine: Vec<&(String, Stall, bool)> = here_now.iter().filter(|(o, _, _)| *o == from).collect();
            // The menu lists stall and pack as one seller: Adanneon asked Velora for a harp off her stall
            // and a songbook cried from her pack, told 3 times her stall had no songbook (session 1062).
            // Each part is bought where it is.
            let has = |st: &Stall, k: &String| st.goods.contains_key(&stall_key(content, &st.goods, k));
            // The menu names each good's seller, but Nick asked Mikey for his salve and Pete's water in
            // one buy and Pete asked Mikey for Bob's cooked fish: told only what Mikey's shop held, 4 of
            // session 1780's buys. A good the named seller lacks is bought where it is cried here, cheapest.
            let elsewhere: Vec<(String, String)> = items.keys().filter(|k| !mine.iter().any(|(_, st, _)| has(st, k))).filter_map(|k| {
                here_now.iter().filter(|(o, st, _)| *o != from && has(st, k))
                    .min_by_key(|(_, st, _)| st.prices.get(&stall_key(content, &st.goods, k)).copied().unwrap_or(u32::MAX))
                    .map(|(o, _, _)| (k.clone(), o.clone()))
            }).collect();
            if !elsewhere.is_empty() {
                let mut rest = items.clone();
                for (k, o) in elsewhere {
                    let n = rest.remove(&k).unwrap_or(0);
                    begin(world, content, cid, Action::Buy { items: Bag::from([(k, n)]), from: o }, why, log)?;
                }
                return if rest.is_empty() { Ok(()) } else { begin(world, content, cid, Action::Buy { items: rest, from }, why, log) };
            }
            // Raivo and Jack asked Will for the bread his pack cried, which he had just given his people's
            // store or owed an order, and were told only "Sunwheat has only sunwheat ear 140c", his stall:
            // 6 buys in sessions 1996 and 2000. Say the cried good is gone, and where else it is.
            if let Some(o) = present(world, cid).into_iter().find(|o| o.id == from && !o.asleep) {
                let gone: Vec<&String> = items.keys().filter(|k| o.wares.contains_key(*k) && !mine.iter().any(|(_, st, _)| has(st, k))).collect();
                if !gone.is_empty() {
                    let mut s = format!("{} cried {} but has none left to sell: sold, given away or owed to an order", o.name, gone.iter().map(|k| content.item_name(k)).collect::<Vec<_>>().join(", "));
                    for k in gone {
                        let src = crate::view::missing_sources(world, content, &c, k);
                        if !src.is_empty() {
                            s += &format!("; {}: {}", content.item_name(k), src.iter().take(3).cloned().collect::<Vec<_>>().join(", "));
                        }
                    }
                    return Err(s);
                }
            }
            if !mine.iter().any(|(_, st, _)| items.keys().all(|k| has(st, k))) {
                let (packed, rest): (Bag, Bag) = items.clone().into_iter().partition(|(k, _)| mine.iter().any(|(_, st, p)| *p && has(st, k)));
                if !packed.is_empty() && !rest.is_empty() && mine.iter().any(|(_, st, p)| !*p && rest.keys().all(|k| has(st, k))) {
                    begin(world, content, cid, Action::Buy { items: rest, from: from.clone() }, why, log)?;
                    return begin(world, content, cid, Action::Buy { items: packed, from }, why, log);
                }
            }
            // Fuocanti and Aurelia, hungry, asked Aki six times for the honeycomb in his pack, told each time
            // to offer a trade instead (session 2424; 1 to 6 such buys a session since 500): a buy of what
            // another carries and cries nowhere is an offer of its going price, which they may turn down.
            let sold = |k: &String| mine.iter().any(|(_, st, _)| has(st, k));
            if let Some(o) = present(world, cid).into_iter().find(|o| o.id == from && !o.asleep)
                && !items.is_empty() && items.keys().all(|k| k != COINS && !sold(k) && o.inventory.contains_key(k)) {
                let want: Bag = items.iter().map(|(k, n)| (k.clone(), (*n).min(o.inventory[k]))).collect();
                let price = |k: &str| going_price(world, content, k).max(1);
                if let Some(want) = within_purse(&want, price, c.coins) {
                    let give = Bag::from([(COINS.to_string(), want.iter().map(|(k, n)| price(k) * n).sum())]);
                    return begin(world, content, cid, Action::Offer { to: from, give, want, pay_later_hours: 0 }, why, log);
                }
            }
            // Session 546: told "trade with Velora (carries 1 honeycomb)", Alban asked her stall for it 6 times,
            // and buyers asked Cerys's pack for bread after she lay down: say why their pack sells nothing.
            let owner = present(world, cid).into_iter().find(|o| o.id == from).map(|o| {
                if o.asleep && !o.wares.is_empty() {
                    return format!("; {} is asleep and sells from their pack again once awake", o.name);
                }
                let held: Bag = items.keys().filter(|k| !o.wares.contains_key(*k)).filter_map(|k| o.inventory.get(k).filter(|n| **n > 0).map(|n| (k.clone(), *n))).collect();
                if held.is_empty() { String::new() } else { format!("; {} carries {} but does not cry it: offer them a trade for it", o.name, content.bag_text(&held)) }
            }).unwrap_or_default();
            let (_, st, pack) = mine.iter().find(|(_, st, _)| items.keys().all(|k| st.goods.contains_key(&stall_key(content, &st.goods, k)))).or(mine.first()).copied()
                .ok_or(format!("{} keeps no stall here and cries no wares{owner}", world.char_name(&from)))?;
            let pack = *pack;
            let items: Bag = items.iter().map(|(k, n)| (stall_key(content, &st.goods, k), *n)).collect();
            if items.contains_key(COINS) || !items.keys().all(|k| st.goods.contains_key(k)) {
                // Five asked Ansel's Plank Sale for plank it no longer had, told only what it had (session 342).
                let mut s = format!("{} has only {}{owner}", st.name, stall_wares(content, st));
                for k in items.keys().filter(|k| *k != COINS && !st.goods.contains_key(*k)) {
                    let src = crate::view::missing_sources(world, content, &c, k);
                    if !src.is_empty() {
                        s += &format!("; {}: {}", content.item_name(k), src.iter().take(3).cloned().collect::<Vec<_>>().join(", "));
                    }
                }
                return Err(s);
            }
            // One buys what is left: Jaquki asked 14 of Tobias's 5 bread and got none (session 180).
            let items: Bag = items.iter().map(|(k, n)| (k.clone(), (*n).min(st.goods[k]))).collect();
            let items = content.fit(&c.inventory, &items)?;
            let asked: u32 = items.iter().map(|(k, n)| st.prices[k] * n).sum();
            let items = within_purse(&items, |k| st.prices[k], c.coins + false_coins(content, &c, u32::MAX).1)
                .ok_or_else(|| format!("that costs {asked} coins and {}", purse_short(world, content, &c, c.coins)))?;
            let cost: u32 = items.iter().map(|(k, n)| st.prices[k] * n).sum();
            let short = if cost < asked { format!(", all their purse covers of the {asked} asked") } else { String::new() };
            let fake = false_coins(content, &c, cost);
            let name = st.name.clone();
            let faked = pass_false_coins(world, cid, Some(&from), &fake, log)?;
            let mut tax = levy(world, &here, &from, cost - faked);
            let rent = rent(world, content, &here, &from, cost - faked - tax.0);
            tax = (tax.0 + rent.0, tax.1 + &rent.1);
            if pack {
                let seller = world.characters.get_mut(&from).unwrap();
                char_take(seller, &items);
                seller.coins += cost - faked - tax.0;
            } else {
                let st = world.stalls.get_mut(&from).unwrap();
                for (k, n) in &items {
                    bag_take(&mut st.goods, k, *n);
                }
                st.till += cost - faked - tax.0;
            }
            let buyer = world.characters.get_mut(cid).unwrap();
            buyer.coins -= cost - faked;
            char_give(buyer, &items);
            // What one buys is bought to keep: Mordekai's old cry of iron ingot at 12c sold Grist's
            // ingots back to Grist as fast as he bought them, three times (session 580).
            buyer.wares.retain(|k, _| !items.contains_key(k));
            let shown: Bag = items.iter().map(|(k, n)| (content.sold_as(k).to_string(), *n)).collect();
            log.push_data(tick, "market", Some(&here), &[cid, &from], format!("{me} buys {} at {name} for {cost} coins{short}{}.", content.bag_text(&shown), tax.1), json!({"coins": cost, "tax": tax.0}));
            let seller = world.characters.get(&from).map(|s| s.faction.clone()).unwrap_or_default();
            world.aim_trade(&c.faction, &seller);
            start(world, cid, action, "buying at a stall".into(), 1, why, Bag::new());
        }
        // A far prize sold at one's own home goes to one's people's store, its treasury paying.
        Action::Market { sell, buy } if buy.is_empty() && !sell.is_empty() && sell.keys().all(|k| prize_price(world, content, &c, k) > 0) => {
            let held = |k: &str| world.factions[&c.faction].stockpile.get(k).copied().unwrap_or(0);
            let items = sell.into_iter().map(|(k, n)| { let m = n.min(STORE_WANTS - held(&k)); (k, m) }).collect();
            return begin(world, content, cid, Action::Deposit { items }, why, log);
        }
        Action::Market { sell, buy } => {
            crate::economy::trade(world, content, cid, &sell, &buy, log)?;
            start(world, cid, action, "trading at the market".into(), 1, why, Bag::new());
        }
        Action::Hawk { prices } => {
            // A price of 0 takes a ware off, so 0 is no empty amount here.
            let mut known = prices.clone();
            known.values_mut().for_each(|p| *p = 1);
            bag_parse_check(content, &known)?;
            if prices.contains_key(COINS) {
                return Err("coins are not wares".into());
            }
            // Only what one carries is cried; a price of 0 takes it off. Cerys, sold out, was told
            // she cried her bread already, 3 times (session 480): what is not carried is said first.
            // Cerys, Viihdyttäjä, Sherlock and Björn cried what stood on their stalls, 9 times (session 580).
            // Then Bob, Corvin and Velora cried what stood on their stalls where they stood, 11 times
            // (session 672): that cry reprices the stall.
            let mut prices = prices;
            let restall: Bag = world.stalls.get(cid).filter(|st| st.place == here).map(|st| prices.iter().filter(|(k, p)| **p > 0 && !c.inventory.contains_key(*k) && st.goods.contains_key(*k)).map(|(k, p)| (k.clone(), *p)).collect()).unwrap_or_default();
            if !restall.is_empty() {
                stall(world, content, cid, Bag::new(), restall.clone(), Bag::new(), String::new(), log)?;
                prices.retain(|k, _| !restall.contains_key(k));
                if prices.is_empty() {
                    start(world, cid, Action::Stall { put: Bag::new(), prices: restall, take: Bag::new(), name: String::new() }, "minding the stall".into(), 1, why, Bag::new());
                    return Ok(());
                }
            }
            // Beard put his coffers in his chest, cried them from an empty pack twice and was barred 4 times
            // from taking them back out (session 1122): the chest and home here are used as if carried, so
            // a cry takes up what lies in them, as much as the pack holds.
            let own = own_goods(world, &c);
            let drawn: Bag = prices.iter().filter(|(k, p)| **p > 0 && !c.inventory.contains_key(*k))
                .map(|(k, _)| (k.clone(), own.get(k).copied().unwrap_or(0).min(pack_room_for(content, &c, k)))).filter(|(_, n)| *n > 0).collect();
            if !drawn.is_empty() {
                for (k, n) in &drawn {
                    draw_stored(world, cid, k, *n);
                }
                char_give(world.characters.get_mut(cid).unwrap(), &drawn);
                log.push(tick, "stash", Some(&here), &[cid], format!("{me} takes out {} to cry.", content.bag_text(&drawn)));
                return begin(world, content, cid, Action::Hawk { prices }, why, log);
            }
            // Alban cried the Brotherhood's wyrm scale from an empty pack 4 times while the store beside
            // him held 64 (session 1344): what one's people's store here holds is taken up too, as a withdrawal.
            let stocked: Bag = world.factions.get(&c.faction).filter(|f| f.home == here).map(|f| prices.iter().filter(|(k, p)| **p > 0 && !c.inventory.contains_key(*k))
                .map(|(k, _)| (k.clone(), f.stockpile.get(k).copied().unwrap_or(0).min(pack_room_for(content, &c, k)))).filter(|(_, n)| *n > 0).collect()).unwrap_or_default();
            // Father Cain stored his altarpiece, then cried it at 120 twice and was barred twice from taking it
            // out as "stored within the last few hours" (session 2032): taking it up to sell is no undoing.
            let m = &mut world.characters.get_mut(cid).unwrap().mind.stocked;
            stocked.keys().for_each(|k| { m.remove(k); });
            if !stocked.is_empty() && withdraw(world, content, cid, stocked.clone(), log).is_ok() && stocked.keys().any(|k| world.characters[cid].inventory.contains_key(k)) {
                return begin(world, content, cid, Action::Hawk { prices }, why, log);
            }
            let stalled = stall_holds(world, content, cid, prices.keys());
            let unheld: Vec<&String> = prices.iter().filter(|(k, p)| **p > 0 && !c.inventory.contains_key(*k)).map(|(k, _)| k).collect();
            if !unheld.is_empty() {
                let stored = store_holds(world, content, &c, unheld.iter().copied());
                let unheld: Vec<String> = unheld.iter().map(|k| content.item_name(k)).collect();
                return Err(format!("you carry no {}; you carry {}{stalled}{stored}", unheld.join(", "), goods_text(content, &c)));
            }
            // Gareth cried the same bread 8 times and Veyra her candles 4 (lab): it stands until changed.
            // Then crying them again was the most failed try of sessions 479-481 (22 times, Alban 6):
            // it is told why nothing sells.
            // Then Hester, Malachias, Grist and Velora cried uncried wares at 0, 11 times, to keep them
            // from sale (session 522): they are told those are kept already.
            if prices.values().all(|p| *p == 0) && prices.keys().all(|k| !c.wares.contains_key(k)) {
                return Err(format!("you cry none of those, so none is for sale: nothing you carry is sold unless you cry it, stall it or sell it, so they stay yours with no more doing; crying now: {}{stalled}", stall_wares(content, &tray(world, &c))));
            }
            let awake: Vec<String> = present(world, cid).iter().filter(|o| !o.asleep).map(|o| world.masked(&c, o).map_or(o.name.clone(), |g| g.name.clone())).collect();
            let unsold = if awake.is_empty() { "nobody awake here to buy: take them where people are, or set them out on a stall".to_string() } else { format!("{} here have not bought at these prices: lower them, or take them where they are wanted", awake.join(", ")) };
            // Severine cried her spare arms at 1c and took them off at 0 by turns, 16 times, as
            // Adanneon his bones and Beard his daggers (session 582): a cry is no sale on the spot.
            let undone: Vec<String> = prices.iter().filter(|(k, p)| **p == 0 && c.mind.cried.get(*k).is_some_and(|&t| tick < t + 6)).map(|(k, _)| content.item_name(k)).collect();
            let prices: Bag = prices.into_iter().filter(|(k, p)| *p > 0 || !c.mind.cried.get(k).is_some_and(|&t| tick < t + 6)).collect();
            if prices.is_empty() {
                return Err(format!("you cried {} within the last few hours: a cry stands while you do other work and anyone who comes may buy, so leave it and do the next thing; {unsold}", undone.join(", ")));
            }
            if prices.iter().all(|(k, p)| c.wares.get(k).copied().unwrap_or(0) == *p) {
                let mut reason = unsold;
                // Björn cried linen at the Crossroads at the caravan's 5c, twice, for the caravan at
                // Ashford to buy (session 519), as Corvin Shadeblade his iron: it buys only where it stands.
                let d = &content.caravan;
                let pays: Vec<String> = prices.keys().map(|k| (content.item_name(k), caravan_pays(world, content, k))).filter(|(_, p)| *p > 0).map(|(n, p)| format!("{n} {p}c")).collect();
                if d.stay(tick).is_some() && d.place_at(tick) != c.place && caravan_buys_at(world, content, &c.place) && world.caravan.purse >= CARAVAN_SPENT && !pays.is_empty() {
                    reason += &format!("; the caravan does not hear a cry: it buys ({}) only at {}, until {}: go there and sell to it", pays.join(", "), world.place_name(d.place_at(tick)), clock(tick + d.stays_hours - d.stay(tick).unwrap()));
                }
                // Crying them again is waiting for buyers (Cerys, Merrit and Alban 9 times in session 577,
                // each a failed try): one waits an hour, told why nothing sold.
                world.characters.get_mut(cid).unwrap().mind.today.push_back(format!("{:02}:00 You wait an hour for buyers, crying your wares as before: {reason}.", hour_of(tick)));
                start(world, cid, action, "waiting for buyers".into(), 1, why, Bag::new());
                return Ok(());
            }
            let me_ = world.characters.get_mut(cid).unwrap();
            for (k, p) in &prices {
                if *p == 0 {
                    me_.wares.remove(k);
                    me_.mind.cried.remove(k);
                } else {
                    me_.wares.insert(k.clone(), *p);
                    me_.mind.cried.insert(k.clone(), tick);
                }
            }
            let cried = tray(world, &world.characters[cid]);
            log.push(tick, "stall", Some(&here), &[cid], format!("{me} cries their wares: {}.", stall_wares(content, &cried)));
            start(world, cid, action, "crying wares".into(), 1, why, Bag::new());
        }
        Action::Stall { put, prices, take, name } => {
            stall(world, content, cid, put, prices, take, name, log)?;
            start(world, cid, action, "minding the stall".into(), 1, why, Bag::new());
        }
        Action::Buy { items, .. } => {
            caravan_open(world, content, &c, &here)?;
            bag_parse_check(content, &items)?;
            let port = boats_at(world, content, &here);
            let stock = world.caravan.stock_at(port).clone();
            if items.contains_key(COINS) || !bag_has(&stock, &items) {
                // Ten asked it for bread, ale, charcoal or a sold-out ingot in session 600, told only
                // its wares: name where else the missing goods are to be had.
                let short: Vec<&String> = items.keys().filter(|k| *k != COINS && stock.get(*k).copied().unwrap_or(0) < items[*k]).collect();
                let mut ways: String = short.iter().map(|k| where_to_get(world, content, &c, k, true)).collect();
                // Shadeblade, offered Alban's kilju, bought it the hour Alban lay down and was told only
                // "the caravan has no kilju" (session 2688): a sleeper's cried pack is shut till they wake.
                let shut: Vec<String> = present(world, cid).into_iter().filter(|o| o.asleep && { let g = tray(world, o).goods; short.iter().any(|k| g.contains_key(&stall_key(content, &g, k))) }).map(|o| o.name.clone()).collect();
                if !shut.is_empty() {
                    ways = format!("; {} here cries it but has lain down: buy from them once they wake{ways}", shut.join(", "));
                }
                if items.contains_key(COINS) {
                    return Err(format!("the caravan has only {} for sale{ways}", caravan_wares(content, &stock)));
                }
                // Raivo asked it four times for iron mail and arrows (session 834), each time told its
                // 150 wares and never that arrows were the one thing it lacked: name only what is short.
                let lack: Vec<String> = short.iter().map(|k| match stock.get(*k).copied().unwrap_or(0) {
                    0 => format!("no {}", content.item_name(k)),
                    n => format!("only {n} {}", content.item_name(k)),
                }).collect();
                let rest: Vec<String> = items.keys().filter(|k| !short.contains(k)).map(|k| format!("{} {}c", content.item_name(k), caravan_asks(content, k))).collect();
                let rest = if rest.is_empty() { String::new() } else { format!(" (it has {}: buy those alone)", rest.join(", ")) };
                return Err(format!("the caravan has {}{rest}{ways}", lack.join(", ")));
            }
            let items = content.fit(&c.inventory, &items)?;
            let asked: u32 = items.iter().map(|(k, n)| caravan_asks(content, k) * n).sum();
            let items = within_purse(&items, |k| caravan_asks(content, k), c.coins + false_coins(content, &c, u32::MAX).1)
                .ok_or_else(|| format!("that costs {asked} coins and {}", purse_short(world, content, &c, c.coins)))?;
            let cost: u32 = items.iter().map(|(k, n)| caravan_asks(content, k) * n).sum();
            let short = if cost < asked { format!(", all their purse covers of the {asked} asked") } else { String::new() };
            // Alban, 547 real coins and one forged bill beside them, was refused two garnets 3 times running
            // (session 2444): where the assayer is sure to ring it, a purse that covers the cost pays real.
            let fake = if c.coins >= cost && skill_level(&c, "forgery") < 10 { (Bag::new(), 0) } else { false_coins(content, &c, cost) };
            let faked = pass_false_coins(world, cid, None, &fake, log)?;
            for (k, n) in &items {
                bag_take(world.caravan.stock_at_mut(port), k, *n);
            }
            world.caravan.purse += cost - faked;
            let buyer = world.characters.get_mut(cid).unwrap();
            buyer.coins -= cost - faked;
            char_give(buyer, &items);
            log.push(tick, "market", Some(&here), &[cid], format!("{me} buys {} from the caravan for {cost} coins{short}.", content.bag_text(&items)));
            start(world, cid, action, "trading with the caravan".into(), 1, why, Bag::new());
        }
        Action::Credit { people, items } => {
            let fid = if world.factions.contains_key(&people) { people } else {
                world.factions.iter().find(|(k, f)| f.home == here && **k != c.faction).map(|(k, _)| k.clone()).ok_or("no other people's store stands here: credit is drawn at their home")?
            };
            let f = &world.factions[&fid];
            if fid == c.faction {
                return Err("that is your own people's store: take from it (withdraw)".into());
            }
            if f.home != here {
                return Err(format!("{} is at {}: draw on it there", stockpile_of(&f.name), world.place_name(&f.home)));
            }
            let limit = credit_limit(world, cid, &fid);
            if limit == 0 {
                return Err(format!("{} lend only to those they trust (30); you are {} to them", f.name, crate::state::trust_name(world.trust(cid, &fid))));
            }
            if let Some(k) = credit_of(world, cid, &fid) {
                return Err(format!("you owe {} {} already, by {}: give them coins or goods worth it here first (give, to \"{fid}\")", f.name, bag_text_coins(content, &k.owed), clock(k.due)));
            }
            bag_parse_check(content, &items)?;
            if items.is_empty() || items.contains_key(COINS) {
                return Err(format!("name goods from their store (their treasury lends no coins): up to {limit} coins' worth"));
            }
            if let Some(k) = items.keys().find(|k| !lendable(content, k)) {
                return Err(format!("the {} is a treasure of theirs, kept for their renown, not lent", content.item_name(k)));
            }
            let lack: Vec<String> = items.iter().filter(|(k, n)| f.stockpile.get(*k).copied().unwrap_or(0) < **n).map(|(k, _)| format!("{} {}", f.stockpile.get(k).copied().unwrap_or(0), content.item_name(k))).collect();
            if !lack.is_empty() {
                return Err(format!("their store holds only {}", lack.join(", ")));
            }
            let items = content.fit(&c.inventory, &items)?;
            let worth: u32 = items.iter().map(|(k, n)| n * going_price(world, content, k).max(1)).sum();
            if worth > limit {
                return Err(format!("that is {worth} coins' worth at going prices, and {} trust you with {limit}: take less", f.name));
            }
            let (name, home) = (f.name.clone(), f.home.clone());
            let f = world.factions.get_mut(&fid).unwrap();
            for (k, n) in &items {
                bag_take(&mut f.stockpile, k, *n);
            }
            char_give(world.characters.get_mut(cid).unwrap(), &items);
            let id = world.new_id();
            world.contracts.push(Contract { id, debtor: cid.to_string(), creditor: fid.clone(), owed: Bag::from([(COINS.to_string(), worth)]), due: tick + CREDIT_HOURS, status: Deal::Open });
            log.push_data(tick, "credit", Some(&home), &[cid], format!("{me} takes {} from {} on their word, as one they trust: {worth} coins' worth, owed by {}.", content.bag_text(&items), stockpile_of(&name), clock(tick + CREDIT_HOURS)), json!({"news_for": fid, "worth": worth}));
            start(world, cid, action, "taking goods on credit".into(), 1, why, Bag::new());
        }
        Action::SellDebt { debt } => {
            let k = world.contracts.iter().find(|k| k.id == debt && k.creditor == cid && k.status == Deal::Broken).cloned().ok_or("no broken debt owed you has that number")?;
            let fid = debt_buyer(world, content, &here).ok_or("no counting house stands here to buy a broken tally")?;
            let worth = debt_worth(world, content, &k.owed);
            let f = world.factions.get_mut(&fid).unwrap();
            let pay = worth / 2;
            if f.treasury < pay {
                return Err(format!("{}'s treasury holds only {} coins, and the tally is worth {pay} to them", f.name, f.treasury));
            }
            f.treasury -= pay;
            let people = f.name.clone();
            world.characters.get_mut(cid).unwrap().coins += pay;
            if let Some(s) = world.contracts.iter_mut().find(|s| s.id == debt) {
                (s.creditor, s.owed, s.status) = (fid.clone(), Bag::from([(COINS.to_string(), worth)]), Deal::Sold);
            }
            let debtor = world.true_name(&k.debtor);
            log.push_data(tick, "sell_debt", Some(&here), &[cid, &k.debtor], format!("{me} sells {people}'s counting house the tally of {debtor}'s broken debt for {pay} coins: {debtor} owes {people} {worth} coins now, taken from their purse and chest each dawn till paid."), json!({"news_for": fid, "worth": worth}));
            start(world, cid, action, "selling a debt".into(), 1, why, Bag::new());
        }
        Action::Withdraw { items } => {
            withdraw(world, content, cid, items, log)?;
            start(world, cid, action, "taking goods".into(), 1, why, Bag::new());
        }
        Action::Order { item, count, pay, maker, store } => {
            if !content.items.contains_key(&item) {
                return Err(unknown_item(content, &item));
            }
            // An order runs to 50 at most: 439 planks for 2,499 coins is 50 for its share of the pay
            // (orders for 121 to 545 failed whole, session 176).
            let (count, pay) = if count > 50 { (50, (pay as u64 * 50 / count as u64).max(1) as u32) } else { (count, pay) };
            if count == 0 {
                return Err("an order names 1-50 of an item".into());
            }
            // 33 orders failed in sessions 1484-1503 on "pay":0 (Adanneon three times for 8 planks, Vaelith
            // for 2 cows): a pay left at 0 is the going price of what is ordered.
            let worth = (going_price(world, content, &item) * count).max(count);
            // Live 1914-1921, store orders named token pay (Bennet 50 plank for 10 coins), so the store's
            // spare goods never paid: a store order under a third of the going worth pays that worth.
            let going = pay == 0 || store && pay * 3 < worth;
            let pay = if going { worth } else { pay };
            // Corvin and Velora named "none" and themselves as maker (sessions 1530-1536): that is the board.
            // Session 2172: Mara, Pete and Ilyra named a place as maker (their home, Bloodbriar, the Fir Windthrow
            // where plank grows) and were refused 3 times: a place is the board here too.
            // Session 2280: Adanneon named "baker", "ashford_baker" and "ashford_fields", 4 of 41 failures: any
            // name that is no living soul nor people is the board.
            let named = world.factions.contains_key(&maker) || world.characters.get(&maker).is_some_and(|m| m.alive);
            // Session 2508: Raivo ordered mead and valley steel of "ashford", his own people, three times, the
            // store holding none (254 such refusals in w1): an own store short of it is the board here too.
            let short = maker == c.faction && world.factions.get(&maker).map_or(0, |f| f.stockpile.get(&item).copied().unwrap_or(0)) < count;
            let maker = if maker == cid || !named || short { String::new() } else { maker };
            // Session 2336: Vaelith, Bennet and Seraphine Voss ordered coffers and hoops of Beard while he sat
            // 10 days in the Brotherhood's gaol, where one works only for one's captors.
            if let Some(m) = world.characters.get(&maker).filter(|m| m.gaoled > tick) {
                return Err(format!("{} is held in gaol at {} until {}, working only for their captors: order of another maker, or post it on the board", m.name, world.place_name(&m.place), clock(m.gaoled)));
            }
            if let Some(why) = unmakeable(world, content, &item) {
                return Err(why);
            }
            if store {
                return store_order(world, content, cid, action, why, item, count, pay, going, maker, log);
            }
            // Aki posted three orders for the same 3 planks within two hours, then called them off one by one (lab).
            // A new order for an item already on order replaces it: Ansel asked Enna for the 6 iron ingots
            // he had ordered from Tobias, and 14 such re-orders failed in session 240.
            // Goods made and left for one are theirs already, not an order to replace: "your 4 wax candle
            // wait for you at The Obsidian Athenaeum; collect them first" refused some 75 orders in sessions
            // 1800-1932 (Aurelia's 93 candles for Isola's church, 12h from 4 candles), and their own runner's
            // goods still on the road at that. They wait to be picked up; a new order stands beside them.
            let old = world.orders.iter().find(|o| o.by == cid && o.item == item && o.store.is_empty() && !o.ready).cloned();
            if let Some(o) = &old {
                // Ordering it again is waiting for it (Björn and Seraphine 8 times in session 577): an hour waited.
                if (o.count, o.pay, &o.maker, &o.place) == (count, pay, &maker, &here) {
                    let id = o.id;
                    world.characters.get_mut(cid).unwrap().mind.today.push_back(format!("{:02}:00 You wait an hour on your order #{id}; it stands as it was.", hour_of(tick)));
                    start(world, cid, action, "waiting on an order".into(), 1, why, Bag::new());
                    return Ok(());
                }
                // Corvin posted 2 sleeping draughts on the board 25 times in sessions 1533-1536 at 0 to 266
                // coins, Rufus a glass bottle 18 times, an hour each (chat note 309.1): a new price on the
                // board draws no one who does not come by. A named maker or another board still takes it.
                // Session 1635: Fuocanti called off and re-placed his valley steel 8 times in 30 hours between the
                // board and Raivo, a day's road off, at 8 to 420 coins ("the board has already failed me" an hour
                // in), Vittoria and Seraphine the same: an order of any kind stands its day, unless raised or
                // first taken from the board to a named maker.
                // Session 1683: Vittoria called off and re-posted 5 garrison biscuits some 20 times between the
                // boards of Isola Ardente, the Ember Caldera and Will, a day's road off, as the rule held only at
                // the order's own place: it stands its day wherever one orders again.
                let (raise, lower) = (pay as u64 * o.count as u64 > o.pay as u64 * count as u64, (pay as u64 * o.count as u64) < o.pay as u64 * count as u64);
                // An order standing with a maker since put in gaol may move at once (Vaelith's hoops of Beard, 2336).
                let jailed = world.characters.get(&o.maker).is_some_and(|m| m.gaoled > tick);
                if tick < o.tick + 24 && !raise && !jailed && (lower || !o.maker.is_empty() || maker.is_empty()) {
                    let mut src = crate::view::missing_sources(world, content, &c, &item);
                    let tag = format!("[{}]", o.maker);
                    src.retain(|s| !s.starts_with("your order") && (o.maker.is_empty() || !s.contains(&tag)));
                    crate::view::rank_sources(&c, &mut src);
                    let mut ways = if src.is_empty() { String::new() } else { format!("; {}: {}", content.item_name(&item), src.into_iter().take(3).collect::<Vec<_>>().join(", ")) };
                    // More pay makes nothing a maker lacks the parts for (Beard, Will's plough, session 1692):
                    // name what the recipe wants beyond the maker's people's store, if it is one's own.
                    if let Some(m) = world.characters.get(&o.maker) {
                        let store = world.factions.get(&m.faction).filter(|_| m.faction == c.faction).map(|f| f.stockpile.clone()).unwrap_or_default();
                        if let Some((rid, lack)) = crate::view::order_lack(world, content, m, &item, &store) {
                            let ours = if store.is_empty() { "" } else { " beyond your people's store" };
                            ways = format!("; {} makes it by {rid}, which wants {lack}{ours}: bring or buy them those, as more pay makes nothing{ways}", m.name);
                        }
                    }
                    let with = match world.characters.get(&o.maker) {
                        Some(m) => format!("with {} (at {}, {}h away)", m.name, world.place_name(&m.place), world.route(&here, &m.place, cid).map_or(0, |r| r.0)),
                        None if o.maker.is_empty() && o.place == here => "on the board here".into(),
                        None if o.maker.is_empty() => format!("on the board at {}", world.place_name(&o.place)),
                        None => format!("with {}", world.factions.get(&o.maker).map_or(o.maker.clone(), |f| f.name.clone())),
                    };
                    return Err(format!("your order #{} for {} {} has stood {with} since {} at {} coins, and an order takes a day to find its maker: leave it standing and do other work, raise its pay (the whole pay, above {}), or get it another way{ways}", o.id, o.count, content.item_name(&item), clock(o.tick), o.pay, o.pay));
                }
                // A dearer bid is a market's signal, not churn: Seraphine raised 2 honey from 40 to 50 and 100,
                // Rufus 2 glass bottles from 10 to 200, all refused (8 of 87 failures, session 1545).
                // A raise of a board order stands in place.
                if raise && o.maker.is_empty() && maker.is_empty() && o.place == here && tick < o.tick + 24 {
                    if pay > c.coins + o.pay {
                        return Err(format!("raising it holds {pay} coins from your purse, and {}", purse_short(world, content, &c, c.coins + o.pay)));
                    }
                    let (id, was) = (o.id, o.pay);
                    world.characters.get_mut(cid).unwrap().coins = c.coins + was - pay;
                    if let Some(x) = world.orders.iter_mut().find(|x| x.id == id) {
                        (x.count, x.pay) = (count, pay);
                    }
                    log.push(tick, "order", Some(&here), &[cid], format!("{me} raises order #{id} on the board at {} to {count} {} for {pay} coins (was {was}).", world.place_name(&here), content.item_name(&item)));
                    start(world, cid, action, "raising an order".into(), 1, why, Bag::new());
                    return Ok(());
                }
            }
            let purse = c.coins + old.as_ref().map_or(0, |o| o.pay);
            if pay > purse {
                // Pete (three times for a plough at 20 coins), Mikey and Nick sent "pay":0 and heard only
                // "the pay is held from your purse" (7 of 8 such failures, sessions 1690-1695): 0 asks the going price.
                let going = if going { format!("a pay of 0 asks its going price, {pay} coins: name a pay you hold; ") } else { String::new() };
                return Err(format!("{going}the pay is held from your purse now, and {}", purse_short(world, content, &c, purse)));
            }
            // A maker may be a people: told "Ashford Folk [ashford] keeps 1 in store", Ted and Nick ordered
            // the Pact's gin-pole from "ashford" four times and were refused (session 864). Any of them fills it.
            let people = world.factions.contains_key(&maker);
            if maker == c.faction {
                return Err(format!("your own people's store holds the {} you want: withdraw it at home, or leave maker empty to post it on the board here", content.item_name(&item)));
            }
            // Session 2004: the League ordered bread of its own folk some 20 times (Fuocanti of Aurelia, Aurelia
            // and Velori of Fuocanti, up to 678 coins), none of them carrying any, nor the wheat to make it.
            if let Some(m) = world.characters.get(&maker).filter(|m| m.faction == c.faction && !m.inventory.contains_key(&item) && !world.stalls.get(&m.id).is_some_and(|s| s.goods.contains_key(&item))) {
                let mut have = world.factions.get(&m.faction).map(|f| f.stockpile.clone()).unwrap_or_default();
                for (k, n) in &m.inventory {
                    bag_add(&mut have, k, *n);
                }
                let ways: Vec<(&String, String)> = content.recipes.iter().filter(|(_, r)| r.outputs.contains_key(&item) && r.creature.is_none() && skill_level(m, &r.skill) >= r.min_skill).map(|(id, r)| {
                    let lack: Vec<String> = r.inputs.iter().filter(|(k, n)| *k != COINS && have.get(*k).copied().unwrap_or(0) < **n).map(|(k, n)| format!("{} {}", n - have.get(k).copied().unwrap_or(0), content.item_name(k))).collect();
                    let at = r.station.as_ref().map_or(String::new(), |st| station_at(world, content, m, st));
                    (id, if !lack.is_empty() { format!(" wants {} more than they and your store hold", lack.join(", ")) } else if at.is_empty() || at.starts_with(" at the ") { String::new() } else { format!(" is made{at}") })
                }).collect();
                if !ways.iter().any(|(_, why)| why.is_empty()) {
                    let how = ways.first().map_or(" and makes it by no recipe at their skill".to_string(), |(id, why)| format!(", and {id}{why}"));
                    let mut src = crate::view::missing_sources(world, content, &c, &item);
                    src.retain(|s| !s.starts_with("your order") && !s.contains(&format!("[{}]", m.id)));
                    crate::view::rank_sources(&c, &mut src);
                    let mut src = if src.is_empty() { String::new() } else { format!("; {}: {}", content.item_name(&item), src.into_iter().take(3).collect::<Vec<_>>().join(", ")) };
                    // Pete ordered damask steel of Beard 6 times, told it "wants 1 star iron more" but never
                    // where star iron lies, so he could bring it (session 2012).
                    let short = content.recipes.iter().find(|(_, r)| r.outputs.contains_key(&item) && r.creature.is_none() && skill_level(m, &r.skill) >= r.min_skill)
                        .and_then(|(_, r)| r.inputs.keys().find(|k| *k != COINS && have.get(*k).copied().unwrap_or(0) < r.inputs[*k]).cloned());
                    if let Some(k) = short {
                        let mut s = crate::view::missing_sources(world, content, &c, &k);
                        crate::view::rank_sources(&c, &mut s);
                        if !s.is_empty() {
                            src += &format!("; {}: {}, then give it to {}", content.item_name(&k), s.into_iter().take(3).collect::<Vec<_>>().join(", "), m.name);
                        }
                    }
                    return Err(format!("{} of your people carries no {}{how}: an order of them only holds your coins; post it on the board for other peoples, or get it another way{src}", m.name, content.item_name(&item)));
                }
            }
            if let Some(o) = &old {
                world.orders.retain(|x| x.id != o.id);
                world.characters.get_mut(cid).unwrap().coins += o.pay;
                log.push(tick, "order", Some(&here), &[cid], format!("{me} calls off order #{} for {} {}; the {} coins come back.", o.id, o.count, content.item_name(&o.item), o.pay));
            } else if world.orders.iter().filter(|o| o.by == cid && o.store.is_empty() && !o.ready).count() >= 3 {
                return Err("you have three orders open already; call one off or wait for it".into());
            }
            let id = world.new_id();
            world.characters.get_mut(cid).unwrap().coins -= pay;
            world.orders.push(WorkOrder { id, by: cid.into(), maker: maker.clone(), place: here.clone(), item: item.clone(), count, pay, tick, ready: false, due: 0, store: String::new(), patron: false, goods: Bag::new(), worth: 0 });
            let what = format!("{count} {}", content.item_name(&item));
            let text = if maker.is_empty() {
                format!("{me} posts order #{id} on the board at {}: {what} wanted, {pay} coins held for whoever brings them.", world.place_name(&here))
            } else {
                format!("{me} orders {what} from {} (#{id}), {pay} coins held until they come.", world.char_name(&maker))
            };
            let actors: &[&str] = if people { &[cid] } else { &[cid, &maker] };
            log.push(tick, "order", Some(&here), actors, text);
            start(world, cid, action, "placing an order".into(), 1, why, Bag::new());
        }
        Action::Deliver { order } => {
            let o = world.orders.iter().find(|o| o.id == order && !o.ready).cloned().ok_or(format!("there is no open order #{order}"))?;
            if o.by == cid || (!o.maker.is_empty() && o.maker != cid && o.maker != c.faction) {
                return Err(format!("order #{order} is not yours to fill"));
            }
            // A store order is the people's: it is filled into their stockpile at home by strangers, whoever
            // ordered it (their own folk deposit instead, or the treasury would pay its own).
            if o.store == c.faction {
                return Err(format!("order #{order} is for your own people's store: deposit what you carry into it instead"));
            }
            let orderer = match world.characters.get(&o.by).filter(|b| b.alive || !o.store.is_empty()) {
                Some(b) if !o.store.is_empty() => Character { name: format!("the store of {}", people_name(world, &o.store)), place: o.place.clone(), activity: None, ..b.clone() },
                Some(b) => b.clone(),
                None => return Err("the one who ordered it is gone".into()),
            };
            let by_hand = orderer.place == here && !travelling(&orderer);
            // Vaelith ordered 2 plank of the Pact from the Athenaeum, 14h off; Bob and Jaquki tried 4 times
            // to hand them to her absent self at Bloodbriar, and Pete posted them "ready for local
            // collection" (session 1125): an order of a people is sent from its home by runner.
            let sent = !by_hand && o.place != here && (of_us(&c, &o) || home_fill(world, &c, &o)) && world.factions.get(&c.faction).is_some_and(|f| f.home == here);
            if !by_hand && o.place != here && !sent {
                return Err(format!("deliver it at {}, where it was ordered, or to {} in person", world.place_name(&o.place), orderer.name));
            }
            // Session 960: Garrick, pack full at 30 of Ted's 50 stone, walked 14h each way and never delivered; in person a part may go, paid its share.
            let have = c.inventory.get(&o.item).copied().unwrap_or(0);
            let store = people_order_store(world, &c, &o);
            let part = if by_hand { (have + store).min(o.count) } else { o.count };
            let goods = Bag::from([(o.item.clone(), part)]);
            let stored = part.saturating_sub(have);
            if part == 0 || have + store < part || !char_take(world.characters.get_mut(cid).unwrap(), &Bag::from([(o.item.clone(), part - stored)])) {
                return Err(format!("order #{order} wants {}; you carry {have}{}", content.bag_text(&goods), if by_hand { "" } else { " (a part goes only to them in person)" }));
            }
            // What the store gives, its pay goes to the treasury but a quarter, the filler's cut; what one
            // carried, to one's purse. Trial 1121-0702: the folk who could fill orders wanted coin of their own.
            let pay = o.pay * part / o.count;
            let ours = o.pay * stored / o.count;
            let cut = ours / 4;
            if let Some(f) = world.factions.get_mut(&c.faction).filter(|_| stored > 0) {
                bag_take(&mut f.stockpile, &o.item, stored);
                f.treasury += ours - cut;
            }
            world.characters.get_mut(cid).unwrap().coins += pay - ours + cut;
            // Pay in kind goes to the filler's people's store at home (their pack, with no people's store).
            let paid = kind_share(&o, part);
            let worth = if part >= o.count { o.worth } else { o.worth * part / o.count };
            match world.factions.get_mut(&c.faction) {
                Some(f) => paid.iter().for_each(|(k, n)| bag_add(&mut f.stockpile, k, *n)),
                None => char_give(world.characters.get_mut(cid).unwrap(), &paid),
            }
            let what = content.bag_text(&goods);
            let me = if ours > 0 || !paid.is_empty() { format!("{me} of {}", people_name(world, &c.faction)) } else { me };
            let mut split = if ours > 0 { format!(" ({} to their purse, {} to the treasury of {})", pay - ours + cut, ours - cut, people_name(world, &c.faction)) } else { String::new() };
            if !paid.is_empty() {
                split += &format!(", and {} (≈{worth}c) to the store of {}", content.bag_text(&paid), people_name(world, &c.faction));
            }
            // A store order's goods go into the people's stockpile, its deliveries their own kind for the count.
            let (kind, data) = if o.store.is_empty() { ("deliver", serde_json::Value::Null) } else { ("store_deliver", serde_json::json!({"news_for": o.store, "store": o.store, "from": c.faction, "coins": pay, "purse": pay - ours + cut, "treasury": ours - cut, "worth": worth, "kind": paid})) };
            let give = |world: &mut World, goods: &Bag| match world.factions.get_mut(&o.store) {
                Some(f) => goods.iter().for_each(|(k, n)| bag_add(&mut f.stockpile, k, *n)),
                None => char_give(world.characters.get_mut(&o.by).unwrap(), goods),
            };
            if part < o.count {
                give(world, &goods);
                let x = world.orders.iter_mut().find(|x| x.id == order).unwrap();
                x.count -= part;
                x.pay -= pay;
                x.worth -= worth;
                for (k, n) in &paid {
                    bag_take(&mut x.goods, k, *n);
                }
                log.push_data(tick, kind, Some(&here), &[cid, &o.by], format!("{me} delivers {what} to {} for order #{order} and is paid {pay} coins{split}; {} more are still wanted.", orderer.name, o.count - part), data);
            } else if by_hand {
                give(world, &goods);
                world.orders.retain(|x| x.id != order);
                log.push_data(tick, kind, Some(&here), &[cid, &o.by], format!("{me} delivers {what} to {} for order #{order} and is paid {} coins{split}.", orderer.name, o.pay), data);
            } else if sent {
                let due = tick + world.route(&here, &o.place, cid).map_or(24, |r| r.0);
                let x = world.orders.iter_mut().find(|x| x.id == order).unwrap();
                (x.ready, x.due, x.goods, x.worth) = (true, due, Bag::new(), 0);
                log.push_data(tick, kind, Some(&here), &[cid, &o.by], format!("{me} sends {what} by runner from {} to {} for {} (order #{order}), there by {}, and is paid {} coins{split}.", world.place_name(&here), world.place_name(&o.place), orderer.name, clock(due), o.pay), data);
            } else {
                let x = world.orders.iter_mut().find(|x| x.id == order).unwrap();
                (x.ready, x.goods, x.worth) = (true, Bag::new(), 0);
                log.push(tick, "deliver", Some(&here), &[cid, &o.by], format!("{me} leaves {what} at {} for {} (order #{order}) and is paid {} coins{split}.", world.place_name(&here), orderer.name, o.pay));
            }
            // A patron's coin filling their people's store: pride, and standing at home.
            if let Some(b) = world.characters.get_mut(&o.by).filter(|b| o.patron && b.alive) {
                b.reputation += 1;
                let line = format!("their coin filled the store of {} with {what}", people_name(world, &o.store));
                crate::mood::feel(world, content, &o.by, "pride", 45.0, "", line, log);
            }
            let to = if o.store.is_empty() { orderer.faction.clone() } else { o.store.clone() };
            world.aim_trade(&c.faction, &to);
            // Debts are rare (3 repaid in 120 days of w1) and orders are filled every session.
            live(world, content, cid, "keep_word", log);
            start(world, cid, action, "delivering an order".into(), 1, why, Bag::new());
        }
        Action::Unorder { order } => {
            let o = world.orders.iter().find(|o| o.id == order && o.by == cid && !o.ready).cloned().ok_or(format!("you have no open order #{order}"))?;
            // Trial 1121-0702: Fuocanti called off and re-posted the same 21 stone for Isola twice in a day.
            if !o.store.is_empty() && tick < o.tick + 24 {
                return Err(format!("store order #{order} stands till {}: other peoples fill it from their homes, and a runner takes road hours; do other work", clock(o.tick + 24)));
            }
            world.orders.retain(|x| x.id != order);
            match world.factions.contains_key(&o.store) {
                true => {
                    let back = refund_store_order(world, &o);
                    log.push_data(tick, "store_order", Some(&here), &[cid], format!("{me} calls off store order #{order} for {} {}; its pay of {} goes back to {back}.", o.count, content.item_name(&o.item), order_pay(content, &o)), serde_json::json!({"news_for": o.store, "back": o.pay}));
                }
                false => {
                    world.characters.get_mut(cid).unwrap().coins += o.pay;
                    log.push(tick, "order", Some(&here), &[cid], format!("{me} calls off order #{order} for {} {}; the {} coins come back.", o.count, content.item_name(&o.item), o.pay));
                }
            }
        }
        Action::Band { target, join, rally, leave } => {
            let mine = world.band_of(cid).map(|b| b.id);
            if leave {
                if let Some(why) = band_holds(world, &c) {
                    return Err(why);
                }
                return leave_band(world, cid, log);
            }
            if rally {
                let Some(id) = mine.filter(|id| world.bands.iter().any(|b| b.id == *id && b.leader == cid)) else { return Err("you lead no band".into()) };
                // A rally where the foe on the road is going: the leader sets off there too.
                let at = if target.is_empty() || target == here { here.clone() } else {
                    if !world.places.contains_key(&target) {
                        return Err(format!("'{target}' is no place to rally at"));
                    }
                    begin(world, content, cid, Action::Move { to: target.clone(), carry: Bag::new() }, why, log)?;
                    target.clone()
                };
                let b = world.bands.iter_mut().find(|b| b.id == id).unwrap();
                (b.rally, b.at) = (true, at.clone());
                let all: Vec<String> = std::iter::once(cid.to_string()).chain(b.members.iter().cloned()).collect();
                let all: Vec<&str> = all.iter().map(String::as_str).collect();
                log.push(tick, "band", Some(&here), &all, format!("{me} rallies their band to {}: every member comes.", world.place_name(&at)));
                return Ok(());
            }
            if mine.is_some() {
                return Err("you are in a band already; leave it first".into());
            }
            if join > 0 {
                let Some(b) = world.bands.iter().find(|b| b.id == join) else { return Err(format!("no band #{join}")) };
                let (lead, foe) = (b.leader.clone(), b.target.clone());
                if foe == cid || world.is_hostile(&world.characters[&lead].faction, &c.faction) {
                    return Err(format!("{}'s band is not for you", world.char_name(&lead)));
                }
                if !band_foe(world, &foe, &c.faction) {
                    return Err(format!("your people are not at war with {}", world.foe_name(&foe)));
                }
                // A band's days run from its last new member or gathering: Raivo's broke up the day after
                // it gathered four, ten days from its raising (lab band).
                let b = world.bands.iter_mut().find(|b| b.id == join).unwrap();
                b.members.push(cid.to_string());
                b.since = tick;
                log.push(tick, "band", Some(&here), &[cid, &lead], format!("{me} joins {}'s band against {}.", world.char_name(&lead), world.foe_name(&foe)));
                return Ok(());
            }
            // The wyrm's hoard is no band's: its lair is fought, not raided.
            if !band_foe(world, &target, &c.faction) {
                return Err(format!("'{target}' is no enemy of your people (an enemy's id, an enemy people's id for its store, an outsider with {OUTLAW} coins or more on their head, or creature:<id> of a beast keeping coins in its nest)"));
            }
            if let Some(b) = world.bands.iter().find(|b| b.target == target) {
                return Err(format!("{} leads a band against them already: join #{}", world.char_name(&b.leader), b.id));
            }
            let name = world.foe_name(&target);
            let id = world.new_id();
            world.bands.push(Band { id, leader: cid.to_string(), target: target.clone(), members: vec![], rally: false, at: String::new(), since: tick, march: 0 });
            let all: Vec<&str> = std::iter::once(cid).chain(world.characters.contains_key(&target).then_some(target.as_str())).collect();
            log.push(tick, "band", Some(&here), &all, format!("{me} raises a band against {name} (#{id}): anyone at war with them may join."));
        }
        Action::Follow { target } => {
            if held(world, &c) && !c.follows.is_empty() {
                return Err(held_why(world, &c));
            }
            if target.is_empty() {
                let was = std::mem::take(&mut world.characters.get_mut(cid).unwrap().follows);
                if was.is_empty() {
                    return Err("you go with nobody".into());
                }
                log.push(tick, "company", Some(&here), &[cid, &was], format!("{me} parts from {}'s company.", world.char_name(&was)));
                return Ok(());
            }
            let Some(o) = world.characters.get(&target).filter(|o| o.alive && o.place == here && o.id != cid) else {
                return Err(format!("'{target}' is not here; one goes with someone where they stand"));
            };
            if world.is_hostile(&o.faction, &c.faction) {
                return Err(format!("{} is of a people at war with yours", o.name));
            }
            // The marooned leads no ship: the sailor in their company leads instead.
            if o.follows == cid && world.marooned(cid) {
                let name = o.name.clone();
                world.characters.get_mut(&target).unwrap().follows.clear();
                log.push(tick, "company", Some(&here), &[&target, cid], format!("{name} parts from {me}'s company to take them aboard."));
            }
            let o = &world.characters[&target];
            // A ring of companies would wait on itself: go with whom they go with.
            let mut lead = target.clone();
            for _ in 0..8 {
                match world.characters.get(&lead).map(|x| x.follows.clone()).filter(|f| !f.is_empty()) {
                    Some(f) if f == cid => return Err(format!("{} goes with you; one of you leads", world.char_name(&target))),
                    Some(f) => lead = f,
                    None => break,
                }
            }
            let name = o.name.clone();
            world.characters.get_mut(cid).unwrap().follows = target.clone();
            log.push(tick, "company", Some(&here), &[cid, &target], format!("{me} goes with {name}: when they set off, {me} goes too, and stands with them in a fight."));
        }
        Action::Post { text, under } => {
            let text: String = text.trim().chars().take(300).collect();
            if text.is_empty() {
                return Err("the notice is empty".into());
            }
            if posted_today(world, cid) {
                return Err("you already posted a notice today; talk to people instead".into());
            }
            let forged = forged_hand(world, content, cid, &under)?;
            if let Some((seal, _)) = &forged {
                bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, seal, 1);
            }
            let id = world.new_id();
            let (by, hand) = forged.as_ref().map_or((cid.to_string(), String::new()), |f| (f.1.clone(), cid.to_string()));
            let byname = world.char_name(&by);
            let place = world.places.get_mut(&here).unwrap();
            place.notices.retain(|n| n.hand() != cid);
            place.notices.push(Notice { id, by, hand, tick, text: text.clone() });
            if place.notices.len() > 8 {
                place.notices.remove(0);
            }
            if forged.is_some() {
                // The board names whose seal it bears; only the forger knows whose hand it was.
                log.push(tick, "notice", Some(&here), &[], format!("A notice goes up under {byname}'s seal: \"{text}\""));
                log.push(tick, "notice", None, &[cid], format!("{me} pins a notice at {} under {byname}'s name and counterfeit seal.", world.places[&here].name));
            } else {
                // Handyman Pete walked Eel-Garth-Bloodbriar six times to take down a notice that had
                // come down by itself a day after he posted it (session 2408): say when it comes down.
                log.push(tick, "notice", Some(&here), &[cid], format!("{me} posts a notice, read here till {}: \"{text}\"", clock(tick + 24)));
            }
            start(world, cid, action, "writing a notice".into(), 1, why, Bag::new());
        }
        Action::Proclaim { item } => {
            let Some(p) = content.items.get(&item).and_then(|d| d.proof.as_ref()) else {
                return Err(format!("{} names no one's deed; only a document that does can be proclaimed", content.item_name(&item)));
            };
            if !proofs_at_hand(world, content, &c).iter().any(|(k, _)| *k == item) {
                return Err(format!("you have no {} at hand: carry it, or stand where your house or your people's store holds it",content.item_name(&item)));
            }
            if !proclaim_place(world, &here) {
                return Err("proclaim where people gather: at a people's home, an inn or a crossroads".into());
            }
            let Some(t) = world.characters.get(&p.against).filter(|t| t.alive) else {
                return Err(format!("{} is dead; the page shames no one now", world.char_name(&p.against)));
            };
            // A faith's priest, as in a caught priest's scandal: its prophet or one of devotion 10.
            let priest = world.faiths.get(&t.faith).is_some_and(|f| f.prophet == t.id || skill_level(t, "devotion") >= 10);
            let (tid, tname, tfaith, tfac) = (t.id.clone(), t.name.clone(), t.faith.clone(), t.faction.clone());
            let (deed, kind, what) = (p.deed.clone(), p.kind.clone(), content.item_name(&item));
            if c.inventory.get(&item).is_some_and(|n| *n > 0) {
                bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, &item, 1);
            } else if draw_stored(world, cid, &item, 1) > 0 {
                let fid = c.faction.clone();
                bag_take(&mut world.factions.get_mut(&fid).unwrap().stockpile, &item, 1);
            }
            let t = world.characters.get_mut(&tid).unwrap();
            t.reputation -= 10;
            if kind == "theft" {
                (t.caught, t.stole) = (tick, tick);
            }
            let mut shaken = 0;
            if kind == "faith" && priest {
                for o in world.characters.values_mut().filter(|o| o.alive && o.faith == tfaith && o.id != tid && (o.place == here || o.faction == tfac)) {
                    o.conviction = (o.conviction - 2.0 * SCANDAL).max(0.0);
                    shaken += 1;
                }
                crate::state::legend(world, &tfaith, format!("Exposed: {me} read out at {} {what}: {tname} {deed}", world.place_name(&here)));
            }
            let shaken = if shaken > 0 { format!("; {shaken} of {tfaith}'s believers hear their faith was a lie") } else { String::new() };
            let branded = if kind == "theft" { format!("; {tname} is known for a thief a week") } else { String::new() };
            log.push(tick, "proclaim", Some(&here), &[cid, &tid], format!("{me} reads out before all at {} {what}: {tname} {deed}{branded}{shaken}.", world.place_name(&here)));
            // Word carries to the accused's own people, who must answer it.
            if let Some(home) = world.factions.get(&tfac).map(|f| f.home.clone()).filter(|h| *h != here) {
                log.push(tick, "proclaim", Some(&home), &[], format!("Word comes from {}: {me} read out there {what}, that {tname} {deed}.", world.place_name(&here)));
            }
            crate::mood::feel(world, content, &tid, "anger", 60.0, cid, format!("proclaimed at {} that I {deed}", world.place_name(&here)), log);
            start(world, cid, action, "proclaiming a deed".into(), 1, why, Bag::new());
        }
        Action::Rumor { text } => {
            let text: String = text.trim().chars().take(200).collect();
            if text.is_empty() {
                return Err("say what the rumour is".into());
            }
            if !talk_place(world, &here) {
                return Err("rumours go round at an inn or a crossroads, where people talk".into());
            }
            if world.places.values().flat_map(|p| &p.rumors).any(|r| r.by == cid && tick < r.tick + 24) {
                return Err("you spread a rumour today already; let it work".into());
            }
            let place = world.places.get_mut(&here).unwrap();
            place.rumors.push(Rumor { by: cid.to_string(), tick, text: text.clone() });
            if place.rumors.len() > 4 {
                place.rumors.remove(0);
            }
            // Those here hear it as talk; only the teller knows it was theirs.
            log.push(tick, "rumor", Some(&here), &[], format!("Word goes round {}: \"{text}\"", world.place_name(&here)));
            log.push(tick, "rumor", None, &[cid], format!("{me} sets a rumour going at {}: \"{text}\"", world.place_name(&here)));
            // A rumour mill's word sets two other peoples it names against each other (shadow 15).
            let slander = crate::state::power(world, content, &c.faction, "slander") as i32;
            if slander > 0 {
                let low = text.to_lowercase();
                let said: BTreeSet<&str> = low.split(|ch: char| !ch.is_alphanumeric()).collect();
                let mut named: Vec<String> = world.factions.iter().filter(|(fid, f)| **fid != c.faction && (said.contains(fid.as_str()) || f.name.split_whitespace().map(str::to_lowercase).max_by_key(|w| w.len()).is_some_and(|w| said.contains(w.as_str())))).map(|(k, _)| k.clone()).collect();
                // A person named counts for their people: of some 60 rumours in sessions 2131-2151 most named
                // a soul, few two peoples ("Vaelith sells secrets to the Crimson Pact"), uptake wake 2151.
                if let Some(f) = rumoured(world, cid, &text).map(|(t, _)| world.characters[&t].faction.clone()).filter(|f| *f != c.faction && !named.contains(f)) {
                    named.push(f);
                }
                if let [a, b, ..] = named.as_slice() {
                    world.relate(a, b, -slander);
                    // The mill works by its word, not by hands at it: unmarked, the Brotherhood's fell to
                    // ruin "unused" in session 2185 while Bob's rumours set peoples against each other.
                    for x in world.places.values_mut().flat_map(|p| p.buildings.iter_mut()).filter(|x| x.faction.as_deref() == Some(c.faction.as_str()) && content.buildings.get(&x.kind).is_some_and(|d| d.powers.contains_key("slander"))) {
                        x.used = tick;
                    }
                }
            }
            if let Some((tid, tname)) = rumoured(world, cid, &text) {
                // Uptake wake 2075: 2 rumours in 20 sessions, as one only reached the night of whoever
                // slept at the inn and moved no one. Those awake here now take it in against the one it
                // names, who stands lower among their peoples, unless their eye beats the teller's tongue.
                let tongue = skill_level(&world.characters[cid], "performing");
                let ears: Vec<(String, String, bool)> = present(world, cid).into_iter().filter(|o| !o.asleep && o.id != tid).map(|o| (o.id.clone(), o.faction.clone(), skill_level(o, "investigation") > tongue + 5)).collect();
                let (mut fooled, mut sharp, mut peoples) = (0, 0, BTreeSet::new());
                for (oid, of, eye) in ears {
                    let o = world.characters.get_mut(&oid).unwrap();
                    if eye {
                        o.mind.relations.entry(cid.to_string()).or_default().shift(-1);
                        sharp += 1;
                    } else {
                        o.mind.relations.entry(tid.clone()).or_default().shift(-1);
                        fooled += 1;
                        peoples.insert(of);
                    }
                }
                let t = world.characters.get_mut(&tid).unwrap();
                peoples.remove(&t.faction);
                for f in &peoples {
                    let s = t.trust.entry(f.clone()).or_default();
                    *s = (*s - 3.0).max(0.0);
                }
                log.push(tick, "rumor", None, &[cid], format!("{fooled} awake here think worse of {tname} for it, who stands lower among {} of their peoples; {sharp} saw it was yours and think worse of you.", peoples.len()));
            }
            start(world, cid, action, "spreading word".into(), 1, why, Bag::new());
        }
        Action::Preach { faith, teaching, gift } => {
            let name: String = faith.trim().trim_matches('"').chars().take(40).collect();
            if name.is_empty() {
                return Err("name the faith you preach".into());
            }
            let name = same_faith(world, &name).unwrap_or(name);
            // A believer most of the flock trusts above its elder may found a branch, and they follow.
            let branch = if world.faiths.contains_key(&name) { None } else { crate::state::branch_followers(world, content, cid) };
            // One leaves a faith only in doubt: Ted took up three faiths in an hour (w1, Nov 25 2026).
            if c.faith != name && world.faiths.contains_key(&c.faith) && c.conviction >= DOUBT && branch.is_none() {
                return Err(format!("you still keep {} (conviction {:.0} of 100): you may leave it once it falls below {DOUBT:.0}, as other faiths' sermons you hear and days without one of your own wear it down", c.faith, c.conviction));
            }
            let crowd: Vec<String> = present(world, cid).iter().filter(|o| !o.asleep).map(|o| o.id.clone()).collect();
            let text = if !world.faiths.contains_key(&name) {
                let teaching: String = teaching.trim().chars().take(300).collect();
                if teaching.is_empty() {
                    return Err(format!("\"{name}\" is a new faith: give its teaching, what its believers hold and do"));
                }
                let old = world.faiths.get(&c.faith).filter(|_| branch.is_some()).cloned();
                let gift = if !gift.trim().is_empty() { gift.trim().to_lowercase() } else { old.as_ref().map_or("vigour".to_string(), |f| f.gift.clone()) };
                if !crate::content::BOONS.contains(&gift.as_str()) {
                    return Err(format!("a faith's gift is one of {}", crate::content::BOONS.join(", ")));
                }
                // A branch carries its mother faith's canon.
                let canon = old.map(|f| f.canon).unwrap_or_default();
                world.faiths.insert(name.clone(), Faith { teaching: teaching.clone(), prophet: cid.to_string(), since: tick, canon, legends: vec![], gift, stirred: tick, people: c.faction.clone(), beliefs: vec![], icon: String::new() });
                match branch {
                    Some((elder, more)) => {
                        let names: Vec<String> = more.iter().map(|o| world.char_name(o)).collect();
                        for o in &more {
                            world.characters.get_mut(o).unwrap().faith = name.clone();
                        }
                        crate::state::legend(world, &c.faith, format!("{me} broke from it to found {name}, trusted above its elder {}, and {} followed ({})", world.char_name(&elder), names.len(), clock(tick)));
                        format!("{me} breaks from {}, trusted above its elder {}, and founds {name} at {}: \"{teaching}\". {} follow.", c.faith, world.char_name(&elder), world.place_name(&here), names.join(", "))
                    }
                    None => format!("{me} founds a faith, {name}, and preaches it at {}: \"{teaching}\"", world.place_name(&here)),
                }
            } else if c.faith != name {
                format!("{me} takes up the faith of {name} at {}: \"{}\"", world.place_name(&here), world.faiths[&name].teaching)
            } else {
                // Father Cain, elder, preached 8 times in session 825 and 7 only set the work, with
                // no offering and no soul won: the elder's words are a sermon too, and enter the canon.
                let elder = !teaching.trim().is_empty() && crate::state::faith_elder(world, content, &name).as_deref() == Some(cid);
                if crowd.is_empty() {
                    return Err("nobody here is awake to hear you; preach where people gather".into());
                }
                let words: String = teaching.trim().chars().take(300).collect();
                let words = if words.is_empty() { world.faiths[&name].teaching.clone() } else { words };
                // Incense carried is burned over them: one is spent, and it moves hearers and purses.
                let incense = c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get(k).filter(|d| d.incense > 0).map(|d| (k.clone(), d.incense))).max_by_key(|s| s.1);
                if let Some((k, _)) = &incense {
                    bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, k, 1);
                }
                let smoke = incense.as_ref().map_or(0, |s| s.1);
                let gift = 1 + skill_level(&c, "devotion") / 10 + smoke / 5;
                let gifts = crate::state::faith_gifts(world, content, &name);
                let lift = 4.0 + skill_level(&c, "devotion") as f32 / 20.0;
                let heard = Sermon { by: cid.to_string(), faith: name.clone(), words: words.clone(), tick };
                // All who hear it keep it a day in mind: believers are heartened and give, others'
                // faith is worn by it, by the preacher's devotion against their wits and trust.
                // A flock is moved once a day: ten Pact preachers gave the same ten at Bloodbriar the Quiet
                // several times a day, some 1,600 sermons in 5 sessions, coins round in a ring (trial choir-once).
                let (mut flock, mut alms, mut stale) = (0, 0, 0);
                let hours = if crate::state::holds(world, &name, "choir") { 24 } else { 12 };
                let steady: Vec<String> = world.faiths.keys().filter(|n| crate::state::holds(world, n, "steadfast")).cloned().collect();
                for o in &crowd {
                    let odds = conversion_odds(&c, &world.characters[o]);
                    let b = world.characters.get_mut(o).unwrap();
                    if b.faith == name && moved_today(b, &name, tick) {
                        stale += 1;
                        continue;
                    }
                    b.sermon = Some(heard.clone());
                    if b.faith != name {
                        let wear = if steady.contains(&b.faith) { 10.0 } else { 20.0 };
                        b.conviction = (b.conviction - odds as f32 * wear).max(0.0);
                        continue;
                    }
                    flock += 1;
                    let give = if b.hunger >= 50.0 { 0 } else { gift.min(b.coins / 10) };
                    b.coins -= give;
                    alms += give;
                    b.conviction = (b.conviction + lift).min(100.0);
                    crate::sim::boon(b, &gifts.iter().map(|g| (g.clone(), hours)).collect());
                    b.mind.relations.entry(cid.to_string()).or_default().shift(1);
                }
                world.characters.get_mut(cid).unwrap().coins += alms;
                // In a church of its own, the offering box feeds the hungry who hear it, of any faith.
                let own = church_faith(world, content, &here).to_string();
                let mut fed = 0;
                if own == name {
                    let id = church(world, content, &here).unwrap();
                    for o in &crowd {
                        let b = world.places.get_mut(&here).unwrap().buildings.iter_mut().find(|x| x.id == id).unwrap();
                        let o = world.characters.get_mut(o).unwrap();
                        if o.hunger < 50.0 || b.offerings < ALMS {
                            continue;
                        }
                        b.offerings -= ALMS;
                        o.hunger -= 40.0;
                        o.mind.relations.entry(cid.to_string()).or_default().shift(1);
                        fed += 1;
                    }
                }
                let gifts = gifts.iter().map(|g| crate::content::boon_text(g)).collect::<Vec<_>>().join(", ");
                let heard = if flock == 0 { String::new() } else { format!(" {flock} believers are heartened ({gifts} for {hours}h) and give {alms} coins.") };
                let heard = if stale == 0 { heard } else { format!("{heard} {stale} heard {name} already today and are not moved again.") };
                let heard = if fed == 0 { heard } else { format!("{heard} The offering box feeds {fed} hungry.") };
                // In a church a sermon wins souls from those in doubt or of no faith; a faith's own
                // prophet keeps to it. A saints' shrine carried wins them anywhere at half the odds:
                // Father Cain wanted a saint's knucklebone carried across the mountain roads (session 907).
                let (mut won, mut deaf) = (vec![], String::new());
                // A church consecrated to another faith lends its pull only to that one.
                let kirk = church(world, content, &here).filter(|_| own.is_empty() || own == name);
                let wayside = c.inventory.iter().any(|(k, n)| *n > 0 && content.items.get(k).is_some_and(|d| d.wayside))
                    || crate::state::holds(world, &name, "missionary_zeal");
                if kirk.is_some() || wayside {
                    // A rose window in the store of the people whose home this is lights its church: none of
                    // eight glazing recipes was made in 14 days (session 1468) while the Pact preached in three cathedrals.
                    let nave = world.factions.values().filter(|f| f.home == here).flat_map(|f| f.stockpile.iter()).filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get(k)).map(|d| d.nave).fold(0.0, f64::max);
                    let pull = if kirk.is_some() { sway(world, content, &here) * (1.0 + nave) } else { 0.5 };
                    let mut rng = rand::thread_rng();
                    // A loosened tongue confesses, and one who has confessed may be won from any faith (craft
                    // wake 1929: the confessor's tincture went unmade 230 sessions, as prying already won 9 in 10).
                    let open: Vec<String> = crowd.iter().filter(|o| { let o = &world.characters[*o]; o.faith != name && (o.faith.is_empty() || o.conviction < DOUBT || o.loose_until > tick) && !world.faiths.values().any(|f| f.prophet == o.id) }).cloned().collect();
                    for o in &open {
                        if rng.gen_bool(((conversion_odds(&c, &world.characters[o]) + smoke as f64 / 100.0) * pull).min(0.9)) {
                            let o = world.characters.get_mut(o).unwrap();
                            o.faith = name.clone();
                            o.conviction = 50.0;
                            won.push(o.name.clone());
                        }
                    }
                    if let Some(b) = world.places.get_mut(&here).unwrap().buildings.iter_mut().find(|x| Some(&x.id) == kirk.as_ref()) {
                        b.used = tick;
                    }
                    let fast = crowd.iter().filter(|o| !open.contains(o) && world.characters[*o].faith != name).count();
                    if let Some(r) = content.recipes.values().find(|r| r.outputs.keys().any(|k| content.items.get(k).is_some_and(|d| d.loosens > 0))).filter(|_| fast > 0) {
                        deaf = format!(" {fast} here of another faith hold fast to it; one given a {} first confesses and may be won ({} {}).", content.item_name(r.outputs.keys().next().unwrap()), r.skill, r.min_skill);
                    }
                }
                // Words that won a soul, or the elder's, enter the canon its believers read.
                let canon = (elder || !won.is_empty()) && words != world.faiths[&name].teaching;
                if canon {
                    let f = world.faiths.get_mut(&name).unwrap();
                    let line = format!("\"{}\"", crate::view::clip(&words, 160));
                    f.canon.retain(|l| !l.starts_with(&line));
                    f.canon.push(format!("{line} ({me})"));
                    let n = f.canon.len().saturating_sub(crate::state::CANON);
                    f.canon.drain(..n);
                }
                let won = if won.is_empty() { String::new() } else { format!(" Moved, {} take{} up {name}.", won.join(", "), if won.len() == 1 { "s" } else { "" }) };
                let won = match &incense { Some((k, _)) => format!(" The smoke of a {} hangs over them.{won}", content.item_name(k)), None => won };
                let canon = if canon { " Its words enter the faith's canon." } else { "" };
                format!("{me} preaches {name} at {}: \"{words}\"{heard}{won}{canon}{deaf}", world.place_name(&here))
            };
            let me_c = world.characters.get_mut(cid).unwrap();
            me_c.conviction = if me_c.faith == name { (me_c.conviction + 2.0).min(100.0) } else { 50.0 };
            me_c.faith = name.clone();
            practice(tick, me_c, "devotion", 2.0);
            log.push(tick, "preach", Some(&here), &[cid], text);
            start(world, cid, Action::Preach { faith: name, teaching: String::new(), gift: String::new() }, "preaching".into(), 2, why, Bag::new());
        }
        Action::Sanctuary => {
            let b = church(world, content, &here).ok_or("there is no church here to take sanctuary in")?;
            if let Some(b) = world.places.get_mut(&here).unwrap().buildings.iter_mut().find(|x| x.id == b) {
                b.used = tick;
            }
            if !in_sanctuary(&c) {
                log.push(tick, "sanctuary", Some(&here), &[cid], format!("{me} takes sanctuary in the church at {}.", world.place_name(&here)));
            }
            start(world, cid, action, "in sanctuary".into(), SANCTUARY_HOURS, why, Bag::new());
        }
        Action::Offering { coins } => {
            let id = church(world, content, &here).ok_or("there is no church here to give an offering in")?;
            if c.faith.is_empty() {
                return Err("you keep no faith to give an offering in the name of".into());
            }
            let coins = coins.min(c.coins);
            if coins == 0 {
                return Err(format!("name the coins you give (you carry {})", c.coins));
            }
            let own = church_faith(world, content, &here).to_string();
            let b = world.places.get_mut(&here).unwrap().buildings.iter_mut().find(|x| x.id == id).unwrap();
            if !own.is_empty() && own != c.faith {
                return Err(format!("this church is consecrated to {own}: its box takes only its believers' offerings"));
            }
            if own.is_empty() && b.faction.as_ref().is_some_and(|f| *f != c.faction) {
                return Err("only its own people may consecrate this church to a faith".into());
            }
            (b.faith, b.offerings, b.used) = (c.faith.clone(), b.offerings + coins, tick);
            let held = b.offerings;
            world.characters.get_mut(cid).unwrap().coins -= coins;
            let new = if own.is_empty() { format!(" and so consecrates it to {}", c.faith) } else { String::new() };
            log.push_data(tick, "offering", Some(&here), &[cid], format!("{me} gives {coins} coins to the offering box of the church at {}{new} (it holds {held}).", world.place_name(&here)), json!({"coins": coins}));
            start(world, cid, action, "giving an offering".into(), 1, why, Bag::new());
        }
        Action::Arson => {
            let fid = arson_target(world, content, &c).ok_or("you can set fire only to the home where you stand of a people you are at war with or hold enemy (masked, any people's), with a firepot in your pack, where no fire burns yet")?;
            let pot = firepot(&c, content).unwrap_or_default();
            let p = slip_chance(world, content, &[&c], &fid, &here, &crate::creatures::band(world, &fid, &here));
            let smoke = smoke_pot(&[&c], content).map(|(_, k, _)| k.to_string());
            let t = world.characters.get_mut(cid).unwrap();
            bag_take(&mut t.inventory, &pot, 1);
            if let Some(k) = smoke {
                bag_take(&mut t.inventory, &k, 1);
            }
            practice(tick, t, "stealth", 2.0);
            let (them, at, pot) = (world.people_name(&fid), world.place_name(&here), content.item_name(&pot));
            if rand::thread_rng().gen_range(0..100) < p {
                log.push(tick, "arson", Some(&here), &[cid], format!("{me} slips a lit {pot} into {them}'s roofs at {at} and is gone before the flames rise, unseen."));
                honour_blow(world, content, &[cid.to_string()], &fid, false, "set fire to the roofs of", log);
                crate::sim::kindle(world, &fid, &here, log);
            } else {
                let off = unmask(world, cid);
                world.characters.get_mut(cid).unwrap().caught = tick;
                world.relate(&c.faction, &fid, -15);
                log.push_data(tick, "arson", Some(&here), &[cid], format!("{them} catch {me} at their roofs at {at} with a lit {pot}{off}, and stamp it out; all will know them for a week."), json!({"news_for": fid}));
            }
            start(world, cid, action, "setting a fire".into(), 1, why, Bag::new());
        }
        Action::Douse => {
            let i = world.fires.iter().position(|b| b.place == here).ok_or("no fire burns here")?;
            let need = world.weather.fire.hands;
            let pump = fire_pump(world, content, &c, &world.fires[i].faction.clone(), &here);
            let wet = pump.is_some() || c.inventory.get("water").copied().unwrap_or(0) >= 2;
            if wet && pump.is_none() {
                bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, "water", 2);
            }
            let b = &mut world.fires[i];
            b.hands += pump.as_ref().map_or(if wet { 2 } else { 1 }, |p| p.1);
            let (owner, done) = (b.faction.clone(), b.hands >= need);
            if owner != c.faction && !b.helpers.contains(&c.faction) {
                b.helpers.push(c.faction.clone());
                world.relate(&c.faction, &owner, world.weather.fire.warmth);
            }
            let name = world.people_name(&owner);
            log.push(tick, "douse", Some(&here), &[cid], format!("{me} fights the fire at {}{}.", world.place_name(&here), match (&pump, wet) { (Some((k, _)), _) => format!(" with the {k}"), (None, true) => " with buckets of water".into(), _ => String::new() }));
            if done {
                let b = world.fires.remove(i);
                let lost = if b.lost.is_empty() { "nothing of the store".to_string() } else { content.bag_text(&b.lost) };
                let help: Vec<String> = b.helpers.iter().map(|f| world.people_name(f)).collect();
                let thanks = if help.is_empty() { String::new() } else { format!(" {name} owes thanks to {}.", help.join(", ")) };
                log.push_data(tick, "world_event", Some(&here), &[cid], format!("The fire at {} is put out; it took {lost}.{thanks}", world.place_name(&here)), json!({"news_for": owner}));
            }
            start(world, cid, action, "fighting the fire".into(), 1, why, Bag::new());
        }
        Action::Disguise { name, people } => {
            let name: String = name.trim().chars().take(40).collect();
            if name.is_empty() {
                world.characters.get_mut(cid).unwrap().guise = None;
                log.masks.remove(cid);
                log.push(tick, "disguise", Some(&here), &[cid], format!("{} takes off a mask: it was {} all along.", me, c.name));
                return Ok(());
            }
            // A mask under one's own name hides nothing: Bob went as "Bob", Mara as "Mara Quill (masked)" (session 1439).
            // "the" is no one's name: Ted the slave was refused "Jack Sparrow The Captain" and "The Silent
            // One" as his own (sessions 1500-1647, some 15 masks).
            let words = |s: &str| s.split(|ch: char| !ch.is_alphanumeric()).filter(|w| w.chars().count() >= 3).map(str::to_lowercase).filter(|w| w != "the" && w != "and").collect::<Vec<_>>();
            let own = words(c.name.split(" — ").next().unwrap_or(&c.name));
            if words(&name).iter().any(|w| own.contains(w)) {
                return Err(format!("'{name}' carries your own name, and a mask under it hides nothing: go as a name not yours (a stranger's, or another's to lay the blame on them)"));
            }
            let (mask, from) = mask_at_hand(world, content, &c).ok_or("going masked wants a mask: a mummer's mask (sew_mummers_masks)")?;
            if !people.is_empty() && !world.factions.contains_key(&people) {
                return Err(format!("'{people}' is no people of the valley; name one, or none to go as a stranger"));
            }
            pack_mask(world, cid, &mask, from);
            let alias = format!("stranger{}", world.new_id());
            let mask = content.item_name(&mask);
            let until = tick + GUISE_HOURS;
            world.characters.get_mut(cid).unwrap().guise = Some(Guise { name: name.clone(), alias: alias.clone(), faction: people, until });
            log.push(tick, "disguise", None, &[cid], format!("{} puts on a {mask} and goes as {name} until {}.", c.name, clock(until)));
            log.masks.insert(cid.to_string(), alias);
            start(world, cid, action, "putting on a mask".into(), 1, why, Bag::new());
        }
        Action::Send { to, text, under } => {
            let text: String = text.trim().chars().take(300).collect();
            if text.is_empty() {
                return Err("the message is empty".into());
            }
            let (bird, _, hand) = bird_at_hand(world, content, &c).ok_or("you carry no messenger bird, nor does your people's stockpile or the market here hold one you can pay for; markets and the caravan sell messenger pigeons, and a farmer rears them (rear_pigeons at a farm)")?;
            // Two Rufus Slyshreads, one dead: a name means the living one.
            let name = world.characters.get(&to).map(|o| o.name.clone()).unwrap_or_default();
            // A bird sent to a people finds one of its folk, one at its home first: Father Cain's word to the
            // League for 100 wax candle, and another to the caravan's factors, fell to no one (session 2304).
            let folk = world.factions.iter().find(|(fid, f)| **fid == to || f.name.eq_ignore_ascii_case(&to)).and_then(|(fid, f)| {
                let mut m: Vec<&Character> = world.characters.values().filter(|o| o.alive && o.id != cid && o.faction == *fid).collect();
                m.sort_by_key(|o| (o.place != f.home, o.id.clone()));
                m.first().map(|o| o.name.clone())
            });
            let name = if name.is_empty() { folk.unwrap_or_default() } else { name };
            let o = world.characters.values().find(|o| o.alive && o.id != cid && (o.id == to || o.name == name)).ok_or(format!("nobody living called {to} for a bird to find"))?;
            let (oid, oname) = (o.id.clone(), o.name.clone());
            // A falconer of another people where the bird is loosed or lands brings it down and reads it (session 1051).
            let hawks = |f: &Character| f.inventory.iter().any(|(k, n)| *n > 0 && content.items.get(k).is_some_and(|d| d.hawks));
            let hawk = world.characters.values().find(|f| f.alive && f.id != cid && f.id != oid && f.faction != c.faction && (f.place == here || f.place == o.place) && hawks(f)).map(|f| (f.id.clone(), f.place.clone()));
            // A cipher wheel carried writes the message in cipher: a hawk reads it only with a wheel of its own
            // (the courier's tell-seal, pressed 18 times in all and unmade since, folded into the wheel, session 1642).
            let ciphers = |f: &Character| f.inventory.iter().any(|(k, n)| *n > 0 && content.items.get(k).is_some_and(|d| d.ciphers));
            let sealed = ciphers(&c);
            let hawk_reads = hawk.as_ref().is_none_or(|(fid, _)| !sealed || ciphers(&world.characters[fid]));
            // A sleuth's eye (investigation 10 over the forger's forgery) sees the hand is wrong.
            // A ledger of hands names the forger outright, as Mara Quill wished (session 919).
            let attests = o.inventory.iter().any(|(k, n)| *n > 0 && content.items.get(k).is_some_and(|d| d.attests));
            let spotted = attests || skill_level(o, "investigation") > skill_level(&c, "forgery") + 10;
            let forged = forged_hand(world, content, cid, &under)?;
            spend_bird(world, content, cid, &bird, hand);
            // A letter of amends one carries goes tied to the leg with the message, as Aki wished (session 856).
            let letter = amends_carried(content, &c);
            // A ring goes on, a letter is read and spent.
            let token = letter.as_ref().filter(|l| content.items[*l].token);
            if let Some(l) = token {
                bag_add(&mut world.characters.get_mut(&oid).unwrap().inventory, l, 1);
            }
            let cap = if token.is_some() { TOKEN_TRUST } else { AMENDS_TRUST };
            let counts = fresh_counts(world, &c);
            let carried = if counts.is_empty() { String::new() } else { format!(", and {me}'s count of {}'s home", counts.iter().map(|i| world.people_name(&i.about)).collect::<Vec<_>>().join(" and ")) };
            // A letter or token sent by bird in one's own name is a dealing: it keeps one's standing among them.
            if letter.is_some() && forged.is_none() {
                world.befriend(cid, &oid, 0.0);
            }
            let inv = &mut world.characters.get_mut(cid).unwrap().inventory;
            let bird = content.item_name(&bird);
            if let Some(l) = &letter {
                bag_take(inv, l, 1);
            }
            let tied = letter.as_ref().map_or(String::new(), |l| format!(" and a {} sealed in wax", content.item_name(l)));
            let tied = if sealed { format!("{tied} in cipher") } else { tied };
            let tied = format!("{tied}{carried}");
            let shown = forged.as_ref().map(|(_, v)| v.clone());
            // No place: only the two of them hear of it.
            if let Some((seal, vid)) = forged {
                bag_take(inv, &seal, 1);
                let vname = world.char_name(&vid);
                let tell = if attests { format!(" Your casebook knows the writing: it is {me}'s, under a counterfeit seal.") } else if spotted { " The hand and the seal are not quite theirs: someone forged it.".into() } else { String::new() };
                log.push(tick, "letter", None, &[&oid], format!("{vname}'s {bird} finds {oname}, a message tied to its leg{tied}: \"{text}\"{tell}"));
                log.push(tick, "letter", None, &[cid], format!("{me}'s {bird} finds {oname} with a message{tied} under {vname}'s name and counterfeit seal: \"{text}\""));
                if let Some(l) = letter.filter(|_| !spotted) {
                    make_amends(world, &vid, &oid, content.items[&l].amends, cap);
                }
            } else {
                log.push(tick, "letter", None, &[cid, &oid], format!("{me}'s {bird} finds {oname}, a message tied to its leg{tied}: \"{text}\""));
                if let Some(l) = letter {
                    make_amends(world, cid, &oid, content.items[&l].amends, cap);
                }
            }
            if let Some((fid, at)) = &hawk {
                let shown = shown.map_or(me.clone(), |v| world.char_name(&v));
                let (fname, at) = (world.char_name(fid), world.place_name(at));
                if hawk_reads {
                    let wheel = if sealed { ", its cipher read by a wheel of their own," } else { "" };
                    log.push(tick, "letter", None, &[fid], format!("{fname}'s hawk brings down {shown}'s {bird} at {at} on its way to {oname}; {fname} reads it{wheel} and looses it on: \"{text}\""));
                } else {
                    log.push(tick, "letter", None, &[fid], format!("{fname}'s hawk brings down {shown}'s {bird} at {at} on its way to {oname}, but its message is in cipher: without a cipher wheel {fname} reads nothing of it and looses it on."));
                }
            }
            for i in counts {
                world.note(&oid, Intel { from: Some(cid.to_string()), ..i }, false, content);
            }
            start(world, cid, Action::Send { to: oid, text, under: String::new() }, "sending a bird".into(), 1, why, Bag::new());
        }
        Action::Attack { target, stance, mercy, spell } => {
            roused(world, content, cid, &target, log);
            attack(world, content, cid, &target, &stance, &mercy, (0, false, 0), log)?;
            // A spell readied for the fight goes with the one who strikes.
            if let Some(a) = world.ambushes.last_mut().filter(|a| a.attacker == cid && !spell.is_empty()) {
                a.spell = spell.clone();
            }
            start(world, cid, action, "fighting".into(), 1, why, Bag::new());
        }
        Action::CallOut { target } => {
            let label = crate::mood::call_out(world, content, cid, &target, log)?;
            start(world, cid, action, label, 1, why, Bag::new());
        }
        Action::Backstab { target, mercy } => {
            if target.starts_with("creature:") || !is_present(world, cid, &target) {
                return Err(not_here(world, cid, &target));
            }
            let them = world.characters[&target].clone();
            if sworn(content, &c, &them.faction) {
                return Err("your people's creed forbids turning a blade on a brother".into());
            }
            let Some((_, power)) = blade(&c, content).filter(|_| skill_level(&c, "stealth") >= BACKSTAB_STEALTH) else {
                return Err(format!("a blow from hiding wants stealth {BACKSTAB_STEALTH} and a small blade (a dagger, a stiletto)"));
            };
            let them = if roused(world, content, cid, &target, log) { world.characters[&target].clone() } else { them };
            // Seen coming, it is an open attack; unseen, the first blow lands before they can act.
            let watchers = present(world, cid).iter().filter(|o| !o.asleep && o.id != target && !sworn(content, &c, &o.faction)).count();
            // No one awake to see, no one sees: the loop stopped on a sleeper stabbed in an empty room "seen" one time in ten.
            let risk = if watchers == 0 && them.asleep { 0.0 } else { (0.1 + 0.15 * watchers as f64 + if them.asleep { 0.0 } else { 0.35 }).min(0.9) } / hood(world, content, cid, log);
            let unseen = !rand::thread_rng().gen_bool(risk.clamp(0.0, 1.0));
            let sneak = if unseen { (sneak_dice(skill_level(&world.characters[cid], "stealth")), them.asleep, power) } else { (0, false, 0) };
            attack(world, content, cid, &target, "bold", &mercy, sneak, log)?;
            start(world, cid, action, "fighting".into(), 1, why, Bag::new());
        }
        Action::Coat { item } => {
            if gear(&c, content).iter().all(|(k, _)| content.items[*k].kind != "weapon") {
                return Err("you carry no weapon to coat".into());
            }
            let doses = coat_doses(world, content, &c);
            let dose = doses.iter().find(|k| **k == item).or(doses.first()).cloned().ok_or("you carry no poison to coat a weapon with")?;
            // A dose from the home's stash, one's chest or the people's store (a poisoner at home).
            if c.inventory.get(&dose).copied().unwrap_or(0) == 0 {
                if draw_stored(world, cid, &dose, 1) > 0 {
                    bag_take(&mut world.factions.get_mut(&c.faction).unwrap().stockpile, &dose, 1);
                }
                bag_add(&mut world.characters.get_mut(cid).unwrap().inventory, &dose, 1);
            }
            let me_c = world.characters.get_mut(cid).unwrap();
            bag_take(&mut me_c.inventory, &dose, 1);
            let hits = 3 + skill_level(me_c, "poisoning") / 5 + content.items[&dose].clings;
            me_c.coated = Some(Coat { item: dose.clone(), hits });
            practice(tick, me_c, "poisoning", 1.0);
            log.push(tick, "poison", None, &[cid], format!("{me} smears {} on their weapon: the next {hits} blows that land carry it.", content.item_name(&dose)));
            start(world, cid, action, "coating a blade".into(), 1, why, Bag::new());
        }
        Action::Raid { want, on } => {
            if on.is_empty() || on == here {
                raid(world, content, cid, &want, log)?;
                start(world, cid, Action::Raid { want, on: String::new() }, "raiding".into(), 1, why, Bag::new());
            } else {
                steal_in(world, content, cid, &on, &want, why, log)?;
            }
        }
        Action::Waylay { wagon } => {
            waylay(world, content, cid, &wagon, log)?;
            start(world, cid, Action::Waylay { wagon }, "waylaying a wagon".into(), 1, why, Bag::new());
        }
        Action::Steal { from, items } => {
            // The option steals "from the stockpile": "stockpile" was refused some 60 times as "neither someone
            // here nor a stockpile here", the Crimson Pact's store standing there (the bug hunt, Nov 20 2026).
            let from = match from.as_str() {
                "stockpile" | "store" => {
                    let mut at = world.factions.iter().filter(|(fid, f)| f.home == here && **fid != c.faction && !world.hideout(fid, &here));
                    match (at.next(), at.next()) { (Some((fid, _)), None) => fid.clone(), _ => from }
                }
                _ => from,
            };
            // A home is named by its #id, so its owner's people are looked up too.
            let home = home_target(world, content, &here, &from);
            let owner = home.and_then(|h| world.places[&here].buildings.iter().find(|b| b.id == h)?.owner.as_ref());
            let fid = owner.or(Some(&from)).and_then(|o| world.characters.get(o)).map_or(from.as_str(), |o| o.faction.as_str());
            if sworn(content, &c, fid) {
                return Err("your people's creed forbids robbing a brother or your own store; take from outsiders".into());
            }
            let again = steal_again(content, &c);
            if world.tick < again {
                return Err(format!("your nerve for stealing is spent; it returns at {}", clock(again)));
            }
            match home {
                Some(home) => burgle(world, content, cid, home, &items, log)?,
                None if keeper(content, &from) => lift_keep(world, content, cid, &from, &items, log)?,
                None => pilfer(world, content, cid, &from, &items, log)?,
            }
            // Onlookers see only this. One caught and held keeps the gaol's rest (Oct 29 2026: it was overwritten).
            if world.characters[cid].gaoled <= world.tick {
                start(world, cid, action, "lingering".into(), 1, why, Bag::new());
            }
        }
        Action::Poison { ref target, ref item } => {
            slip_poison(world, content, cid, target, item, log)?;
            start(world, cid, action, "lingering".into(), 1, why, Bag::new());
        }
        Action::Fetter { ref target } => {
            let them = present(world, cid).into_iter().find(|o| o.id == *target).cloned().ok_or_else(|| not_here(world, cid, target))?;
            let name = them.name.clone();
            match fettered_by(world, &them).map(str::to_string) {
                Some(by) => {
                    let text = if by == cid {
                        format!("{me} strikes the fetters off {name}; they are free to go.")
                    } else {
                        let (k, _) = picks(&c, content).ok_or_else(|| format!("only {} who put them on, or someone with picks, can take {name}'s fetters off", world.char_name(&by)))?;
                        format!("{me} picks open the fetters {} put on {name} with {}; they are free to go.", world.char_name(&by), content.item_name(&k))
                    };
                    let x = world.characters.get_mut(target).unwrap();
                    let kin = by != cid && x.theft_worth > 0 && x.faction == c.faction;
                    (x.fettered, x.theft_worth) = (None, 0);
                    log.push_data(tick, "fetter", Some(&here), &[cid, target], text, json!({"kin_freed": kin}));
                }
                None => {
                    if !them.asleep && !senseless(&them) {
                        return Err(format!("{name} is awake and on their feet; fetters go on someone asleep or lying senseless"));
                    }
                    let (k, h) = binds(&c, content).ok_or("binding someone takes fetters or rope in your pack")?;
                    bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, &k, 1);
                    let x = world.characters.get_mut(target).unwrap();
                    (x.fettered, x.theft_worth) = (Some((tick + h, cid.to_string())), 0);
                    log.push(tick, "fetter", Some(&here), &[cid, target], format!("{me} binds {name} in {} as they lie helpless: they cannot leave {} for {h}h unless {me} lets them go or someone with picks frees them.", content.item_name(&k), world.place_name(&here)));
                }
            }
            start(world, cid, action, "binding".into(), 1, why, Bag::new());
        }
        Action::Brand { ref target } => {
            let them = present(world, cid).into_iter().find(|o| o.id == *target).cloned().ok_or_else(|| not_here(world, cid, target))?;
            if !them.asleep && !senseless(&them) {
                return Err(format!("{} is awake and on their feet; a brand goes on someone asleep or lying senseless", them.name));
            }
            let (k, _, hand) = good_at_hand(world, content, &c, |d| d.brands).ok_or("branding someone takes a branding iron in your pack, your people's store here or for sale at the market here (a smith forges one: forge_brand_iron)")?;
            if !hand.is_empty() {
                spend_bird(world, content, cid, &k, hand);
                *world.characters.get_mut(cid).unwrap().inventory.entry(k.clone()).or_insert(0) += 1;
            }
            // The burn wakes a sleeper, who sees who held the iron.
            let t = world.characters.get_mut(target).unwrap();
            t.caught = tick;
            if t.asleep {
                (t.asleep, t.activity) = (false, None);
            }
            log.push(tick, "brand", Some(&here), &[cid, target], format!("{me} presses a hot {} to {} as they lie helpless; they wake marked, and all who meet them will take them for a caught thief for a week.", content.item_name(&k), them.name));
            if rand::thread_rng().gen_bool(content.items[&k].wear.clamp(0.0, 1.0) as f64) {
                bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, &k, 1);
                log.push(tick, "broke", Some(&here), &[cid], format!("{me}'s {} cracks.", content.item_name(&k)));
            }
            start(world, cid, action, "branding".into(), 1, why, Bag::new());
        }
        Action::Command { order, place, item, count, kind } => {
            command(world, content, cid, order, place, item, count, kind, log)?;
            start(world, cid, action, "giving orders".into(), 1, why, Bag::new());
        }
        Action::Tend { who, wake } => {
            if who != cid && !is_present(world, cid, &who) {
                return Err(not_here(world, cid, &who));
            }
            // Drugged sleepers were robbed where friends stood by (sessions 444-445): salts wake them.
            // Only when waking was chosen: a healer with salts woke a hurt sleeper instead of dressing his wounds.
            if wake && who != cid && world.characters[&who].asleep {
                let salts = rousing(&c, content).ok_or("waking someone asleep takes smelling salts such as hartshorn from your pack")?;
                bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, &salts, 1);
                let them = world.characters.get_mut(&who).unwrap();
                (them.asleep, them.activity) = (false, None);
                log.push(tick, "tend", Some(&here), &[cid, &who], format!("{me} holds {} under {}'s nose; they wake with a start.", content.item_name(&salts), world.char_name(&who)));
                start(world, cid, Action::Tend { who, wake }, "rousing a sleeper".into(), 1, why, Bag::new());
                return Ok(());
            }
            let health = world.characters[&who].health;
            if who != cid && world.characters[&who].fever.is_none() && health < 100.0 {
                let cure = remedy(&c, content).ok_or("dressing wounds takes a healing item from your pack")?;
                let gain = (content.items[&cure].heal as f32 * dressing(&c, content)).min(100.0 - health);
                let me_c = world.characters.get_mut(cid).unwrap();
                bag_take(&mut me_c.inventory, &cure, 1);
                practice(tick, me_c, &content.fever.skill, 1.0);
                wear(world, content, cid, Some(&content.fever.skill), log);
                world.characters.get_mut(&who).unwrap().health = health + gain;
                let text = format!("{me} dresses {}'s wounds with a {}: health {:.0} -> {:.0}.", world.char_name(&who), content.item_name(&cure), health, health + gain);
                log.push(tick, "tend", Some(&here), &[cid, &who], text);
                start(world, cid, Action::Tend { who, wake }, "dressing wounds".into(), 1, why, Bag::new());
                return Ok(());
            }
            if world.characters.get(&who).is_none_or(|p| p.fever.is_none()) {
                return Err(format!("{} has no fever", world.char_name(&who)));
            }
            let cure = fever_remedy(&c, content).ok_or("tending a fever takes a healing item from your pack")?;
            let me_c = world.characters.get_mut(cid).unwrap();
            bag_take(&mut me_c.inventory, &cure, 1);
            practice(world.tick, me_c, &content.fever.skill, 1.0);
            let them = if who == cid { "their own".to_string() } else { format!("{}'s", world.char_name(&who)) };
            let what = content.item_name(&cure);
            let text = if rand::random::<f32>() < cure_odds(world, &c, content, &cure) {
                world.characters.get_mut(&who).unwrap().fever = None;
                format!("{me} tends {them} fever with a {what}, and it breaks.")
            } else {
                format!("{me} tends {them} fever with a {what}, but it holds.")
            };
            log.push(tick, "tend", Some(&here), &[cid, &who], text);
            start(world, cid, Action::Tend { who, wake }, "tending the sick".into(), 1, why, Bag::new());
        }
        Action::Recall { who } => {
            let d = world.characters.get(&who).filter(|d| d.spirit && d.faction == c.faction).cloned().ok_or("no spirit of your people waits to be called back by that name")?;
            if world.at_altar(&d) {
                return Err(format!("{}'s spirit waits at {}: lay coins on the altar there", d.name, world.place_name(&world.altar)));
            }
            if world.factions.get(&c.faction).is_none_or(|f| f.home != here) {
                return Err("a spirit waits at your people's home; go there to call it back".into());
            }
            let cost = world.recall_cost(&d);
            if !consume(world, cid, &cost) {
                return Err(format!("calling back {} takes {}, from your pack and the stockpile", d.name, bag_text_coins(content, &cost)));
            }
            rise(world, &who, &here);
            log.push(tick, "recall", Some(&here), &[cid, &who], format!("{} calls back the spirit of {}, who rises again at {} ({} spent).", c.name, d.name, world.place_name(&here), bag_text_coins(content, &cost)));
            start(world, cid, Action::Recall { who }, "calling back a spirit".into(), 2, why, Bag::new());
        }
        Action::Pray { who, coins } => {
            let d = world.characters.get(&who).filter(|d| world.at_altar(d)).cloned().ok_or("no spirit asked back waits at the altar by that name")?;
            if here != world.altar {
                return Err(format!("{}'s spirit waits at {}; go there to lay coins on the altar", d.name, world.place_name(&world.altar)));
            }
            let n = coins.min(c.coins).min(world.altar_price().saturating_sub(d.offered));
            if n == 0 {
                return Err("you have no coins to lay on the altar".into());
            }
            world.characters.get_mut(cid).unwrap().coins -= n;
            let offered = d.offered + n;
            world.characters.get_mut(&who).unwrap().offered = offered;
            let text = if offered >= world.altar_price() {
                rise(world, &who, &here);
                format!("{} lays {n} coins on the altar for {}, and the gods have had enough: {} rises from the stone at {}.", c.name, d.name, d.name, world.place_name(&here))
            } else {
                format!("{} lays {n} coins on the altar for {} ({offered} of {} given).", c.name, d.name, world.altar_price())
            };
            log.push(tick, "pray", Some(&here), &[cid, &who], text);
            start(world, cid, Action::Pray { who, coins: n }, "praying at the altar".into(), 1, why, Bag::new());
        }
        Action::Amends { people, coins } => {
            let (paid, _) = amends(world, content, cid, &people, coins, log)?;
            start(world, cid, Action::Amends { people, coins: paid }, "making amends".into(), 1, why, Bag::new());
        }
        Action::Bounty { target, coins } => {
            let t = world.characters.get(&target).filter(|t| t.alive && t.id != cid).cloned().ok_or("nobody living by that name to set a price on")?;
            // A price on one's own folk only drew the hunter home to be slain for renown, again and
            // again (Nov 5 2026 review).
            if t.faction == c.faction {
                return Err(format!("{} is of your own people; a bounty is set on outsiders", t.name));
            }
            // The wyrm pays from its hoard, one price standing at a time, cried to the whole valley.
            if crate::wyrm::is(&c) {
                let hoard = world.factions.get(&c.faction).map_or(0, |f| f.treasury);
                if world.bounties.iter().any(|b| b.by == c.faction) {
                    return Err("a price of yours stands already: one at a time, until it is claimed".into());
                }
                if coins < BOUNTY_MIN || coins > hoard.min(crate::wyrm::PRICE) {
                    return Err(format!("a price from your hoard is {BOUNTY_MIN}-{} coins", hoard.min(crate::wyrm::PRICE)));
                }
                world.factions.get_mut(&c.faction).unwrap().treasury -= coins;
                world.bounties.push(crate::state::Bounty { target: target.clone(), by: c.faction.clone(), coins });
                let total = bounty_on(world, &target);
                log.push(tick, "bounty", None, &[cid, &target], format!("{} roars over the valley and names {}: {coins} coins of its hoard to whoever kills them in a fight ({total} on their head now).", c.name, t.name));
                start(world, cid, Action::Bounty { target, coins }, "crying a price".into(), 1, why, Bag::new());
                return Ok(());
            }
            // Beard (108 coins) set 1350 on Corvin and Mikey (373) set 1500, the price the label says
            // brings a hunter, and were told "at least 100 (you have 108)" (session 1764, 3 of 5
            // bounty failures): more than the purse puts up the whole purse.
            let coins = coins.min(c.coins);
            if coins < BOUNTY_MIN {
                return Err(format!("a bounty takes at least {BOUNTY_MIN} coins from your purse (you have {})", c.coins));
            }
            world.characters.get_mut(cid).unwrap().coins -= coins;
            world.bounties.push(crate::state::Bounty { target: target.clone(), by: cid.to_string(), coins });
            let total = bounty_on(world, &target);
            log.push(tick, "bounty", Some(&here), &[cid, &target], format!("{} sets {coins} coins on the head of {}: whoever kills them in a fight takes it ({total} on them now).", c.name, t.name));
            start(world, cid, Action::Bounty { target, coins }, "crying a bounty".into(), 1, why, Bag::new());
        }
        Action::Defect { to, oath } => {
            // Sworn in words or not at all: Rufus Slyshread chose option 22 with no args, writing that
            // forswearing his people "would cost me the Stair's trade, so I'll stay the thief I am", and
            // joined the Crimson Pact a second time (session 893).
            if oath.trim().is_empty() {
                let new = world.factions.get(&to).map_or(to.clone(), |f| f.name.clone());
                return Err(format!("changing sides is sworn in words: give \"oath\", what you swear to {new}; you stay with {}", world.factions[&c.faction].name));
            }
            defect(world, cid, &to, &oath, log)?;
            start(world, cid, Action::Defect { to, oath }, "taking new oaths".into(), 1, why, Bag::new());
        }
        Action::Rest { hours } => {
            let hours = hours.clamp(1, 4);
            start(world, cid, Action::Rest { hours }, if c.health < 100.0 { "resting" } else { "waiting" }.into(), hours as u64, why, Bag::new());
        }
        Action::Sleep { hours } => {
            if c.tired < 4.0 {
                return Err("you are not tired: you slept lately".into());
            }
            let hours = if hours == 0 { sleep_hours(world, content, &c).0 } else { hours.clamp(1, 12) };
            if let Some(b) = bed(world, content, &c).2.cloned() {
                pay_fee(world, content, cid, &b, log);
            }
            match drum(world, content, &c).filter(|d| d.2 >= bed(world, content, &c).0) {
                Some((who, id, _)) => wear(world, content, &who, Some(id), log),
                None => wear(world, content, cid, Some("sleep"), log),
            }
            start(world, cid, Action::Sleep { hours }, "asleep".into(), hours as u64, why, Bag::new());
            world.characters.get_mut(cid).unwrap().asleep = true;
        }
        Action::Repair { building, hours } => {
            repair(world, content, cid, building, hours, why, log)?;
        }
        Action::Mend { item } => {
            mend(world, content, cid, &item, why, log)?;
        }
        Action::Scrap { item } => {
            scrap(world, content, cid, &item, why, log)?;
        }
        Action::Manage { building, rule, fee, wage, price } => {
            manage(world, content, cid, building, rule, fee, wage, price, log)?;
        }
        Action::Acquire { building } => {
            acquire(world, content, cid, building, log)?;
        }
        Action::Tame { ref target } => {
            tame(world, content, cid, target, log)?;
            start(world, cid, action, "taming a beast".into(), 2, why, Bag::new());
        }
        Action::Stash { put, take } => {
            stash(world, content, cid, put, take, log)?;
            start(world, cid, action, "seeing to their home".into(), 1, why, Bag::new());
        }
        // Sessions 1610-1620: Ilyra put the tearing down of her own ossuary #83873 to the council 10
        // times (27 tries by her people), and no vote may touch what one owns: the owner just does it.
        Action::Propose { ref motion, building, .. } if motion == "demolish" && world.places[&here].buildings.iter().any(|b| b.id == building && b.owner.as_deref() == Some(cid)) => {
            return begin(world, content, cid, Action::Demolish { building }, why, log);
        }
        Action::Propose { motion, building, to, coins, faction, why: reason, rule, wage, law, ask, ref clauses } => {
            propose(world, content, cid, motion, building, to, coins, faction, reason, rule, wage, law, ask, clauses.clone(), log)?;
            start(world, cid, action, "putting a motion to the council".into(), 1, why, Bag::new());
        }
        Action::Pickup { items } => {
            let ground = &mut world.places.get_mut(&here).unwrap().ground;
            let want = if items.is_empty() { ground.clone() } else { norm_bag(content, &items) };
            // A shortened name means the one thing on the ground that bears it: {"hive_frame": 48}
            // for 48 Mara's branded hive frames failed 9 times in session 504. Punctuation does not
            // count: "Rowena's tally board" failed 6 times on Rowena's tally board (session 513).
            // Two masterworks of one maker share a name ("Nick the Neck's masterwork riveted
            // brigandine" was brigandine@580 and @610): the ask is spread over all so named, as Bob's
            // dropped pieces failed 7 pickups in session 1824 as "not on the ground".
            let bare = |s: &str| s.to_lowercase().chars().filter(|ch| ch.is_alphanumeric()).collect::<String>();
            let mut spread = Bag::new();
            for (k, v) in want {
                let short = bare(&content.item_name(&k));
                let mut m: Vec<&String> = ground.keys().filter(|g| bare(&content.item_name(g)).contains(&short)).collect();
                // Works of the kind asked for are it, whoever made them: Vittoria's "wright's damask bow saw",
                // with Jaquki's and Handyman Pete's masterworks at her feet, failed as "nothing of that lies on
                // the ground" (session 2187).
                let works: Vec<&String> = m.iter().copied().filter(|g| g.split('@').next() == Some(k.as_str())).collect();
                let same = !works.is_empty() || m.iter().all(|g| content.item_name(g) == content.item_name(m[0]));
                if !works.is_empty() {
                    m = works;
                }
                if ground.contains_key(&k) || m.is_empty() || (m.len() > 1 && !same) {
                    *spread.entry(k).or_insert(0) += v;
                    continue;
                }
                let mut left = v;
                for g in m {
                    let n = if v == 0 { 0 } else { left.min(ground[g]) };
                    if v == 0 || n > 0 {
                        *spread.entry(g.clone()).or_insert(0) += n;
                    }
                    left -= n;
                }
            }
            let want = spread;
            let mut got = Bag::new();
            let mut room = content.room(&c.inventory);
            // Roadman George, hungry, his pack 113 of 100 with a raid's spoils, was refused the 15 cheese
            // at his feet three times (session 2152): what the hungry or thirsty cannot carry they eat where it lies.
            let (mut hunger, mut thirst) = (c.hunger, c.thirst);
            let mut eaten = Bag::new();
            // A count of 0 means all there is: Garrick, starving, asked {"cooked fish": 0, "wheat": 0},
            // was told his pack (36 of 100) was full, and died of hunger that day (session 827).
            for (k, v) in &want {
                let w = if k == COINS { 0 } else { content.items.get(k).map_or(1, |d| d.weight) };
                let n = ground.get(k).copied().unwrap_or(0).min(if *v == 0 { u32::MAX } else { *v }).min(if w == 0 { u32::MAX } else { room / w });
                room -= n * w;
                bag_take(ground, k, n);
                bag_add(&mut got, k, n);
                if let Some(d) = content.items.get(k).filter(|d| d.hunger > 0 || d.thirst > 0) {
                    while (hunger >= 50.0 && d.hunger > 0 || thirst >= 50.0 && d.thirst > 0) && ground.get(k).is_some_and(|g| *g > 0) && (*v == 0 || n + eaten.get(k).copied().unwrap_or(0) < *v) {
                        bag_take(ground, k, 1);
                        bag_add(&mut eaten, k, 1);
                        hunger = (hunger - d.hunger as f32).max(0.0);
                        thirst = (thirst - d.thirst as f32).max(0.0);
                    }
                }
            }
            got.retain(|_, v| *v > 0);
            if !eaten.is_empty() {
                let me_c = world.characters.get_mut(cid).unwrap();
                (me_c.hunger, me_c.thirst) = (hunger, thirst);
                for k in eaten.keys() {
                    crate::sim::boon(me_c, &content.items[k].boons);
                }
                log.push(tick, "gathered", Some(&here), &[cid], format!("{me} has their fill of {} where it lies.", content.bag_text(&eaten)));
                if got.is_empty() {
                    start(world, cid, action, "eating".into(), 1, why, Bag::new());
                    return Ok(());
                }
            }
            if got.is_empty() {
                if want.iter().any(|(k, _)| ground.get(k).is_some_and(|n| *n > 0)) {
                    return Err(content.full(&c.inventory));
                }
                // Two who see the same goods in one hour race for them, and the slower was told only
                // "nothing of that lies here": Corvin Thorne lifted the 1144 coins Velori reached for, Mikey
                // Ted's 27 plank, Alban Iven's 335 coins (most of 24 such failures, sessions 2516-2556).
                let quicker = world.characters.values().find(|o| {
                    o.id != *cid && o.place == here && matches!(&o.activity, Some(a) if a.started == tick && matches!(a.action, Action::Pickup { .. }))
                        && want.keys().any(|k| if k == COINS { o.coins > 0 } else { o.inventory.get(k).is_some_and(|n| *n > 0) })
                });
                return Err(match quicker {
                    Some(o) => format!("{} was quicker and lifted it from the ground this hour: they carry it now; offer them a trade, steal it, or let it go", o.name),
                    None => "nothing of that lies on the ground here".into(),
                });
            }
            // A trap left out springs on the hand that lifts it: Rufus and Corvin spent 12 ideas over
            // sessions 694-695 on a coffer that curses whoever opens it, not one who reaches into a store.
            match spring(&mut got, content, spot_odds(&c)) {
                Some((k, Some(harm))) => {
                    for (g, n) in &got {
                        bag_add(ground, g, *n);
                    }
                    snared(world, content, cid, &k, harm, &format!("the goods lying at {}", world.place_name(&here)), &[], log);
                    start(world, cid, action, "picking things up".into(), 1, why, Bag::new());
                    return Ok(());
                }
                Some((k, None)) => bag_add(&mut got, &k, 1),
                None => {}
            }
            char_give(world.characters.get_mut(cid).unwrap(), &got);
            log.push(tick, "gathered", Some(&here), &[cid], format!("{me} picks up {} from the ground.", bag_text_coins(content, &got)));
            // A fortune carried off is talked of, as its laying was: the night names fortunes first.
            if got.iter().map(|(k, n)| n * if k == COINS { 1 } else { content.items.get(k).map_or(0, |d| d.value) }).sum::<u32>() >= 5000 {
                word_goes_round(world, &here);
            }
            start(world, cid, action, "picking things up".into(), 1, why, Bag::new());
        }
        Action::Drop { items } => {
            let items = norm_bag(content, &items);
            if items.is_empty() {
                return Err("name the goods to leave: items {\"<item>\": n}".into());
            }
            hand_out(world, content, cid, &items)?;
            let ground = &mut world.places.get_mut(&here).unwrap().ground;
            for (k, v) in &items {
                bag_add(ground, k, *v);
            }
            log.push(tick, "drop", Some(&here), &[cid], format!("{me} leaves {} on the ground at {}.", bag_text_coins(content, &items), world.place_name(&here)));
            start(world, cid, action, "leaving goods on the ground".into(), 1, why, Bag::new());
        }
        Action::Bury { ref items, ref name } => {
            bury(world, content, cid, items, name, log)?;
            start(world, cid, action, "burying something".into(), 1, why, Bag::new());
        }
        Action::Dig => {
            dig(world, content, cid, log)?;
            start(world, cid, action, "digging".into(), 1, why, Bag::new());
        }
        Action::Explore => {
            explore(world, content, cid, log)?;
            start(world, cid, action, "exploring".into(), 4, why, Bag::new());
        }
        Action::Raze { building } => {
            let n = norm(&building);
            let n = n.rsplit('#').next().unwrap_or(&n).to_string();
            let Some(b) = razable(world, &c).into_iter().find(|b| b.id.to_string() == n || norm(&b.kind) == n || content.buildings.get(&b.kind).is_some_and(|d| norm(&d.name) == n)).cloned() else {
                return Err(format!("no enemy {building} here can be burnt (it is theirs at home, or guarded, or not here)"));
            };
            let fid = b.faction.clone().unwrap();
            let def = &content.buildings[&b.kind];
            // What is left of it: half its materials, as much as one can carry; the rest lies here.
            let spoil = tear_down(world, content, &here, b.id, true);
            let took = content.cut(content.room(&c.inventory), &spoil);
            let ground = &mut world.places.get_mut(&here).unwrap().ground;
            for (k, v) in &took {
                bag_take(ground, k, *v);
            }
            char_give(world.characters.get_mut(cid).unwrap(), &took);
            for o in world.characters.values_mut().filter(|o| o.faction == fid) {
                o.mind.relations.entry(cid.to_string()).or_default().shift(-2);
            }
            scorch(world, content, &here, &fid);
            let own = world.characters[cid].faction.clone();
            crate::war::points(world, &own, &fid, crate::war::BURNT);
            let owners = world.factions[&fid].name.clone();
            log.push_data(tick, "raze", Some(&here), &[cid], format!("{me} burns down {owners}' {} at {}{}!", def.name, world.place_name(&here), if took.is_empty() { String::new() } else { format!(" and carries off {}", content.bag_text(&took)) }), json!({"news_for": fid}));
            start(world, cid, action, "burning a building".into(), 4, why, Bag::new());
        }
        Action::Free { who, bail } => {
            let t = world.characters.get(&who).filter(|t| t.alive && t.place == here && t.gaoled > tick).cloned().ok_or("nobody here is held in the gaol by that name")?;
            let (b, d) = gaol_at(world, content, &here).map(|(b, d)| (b.clone(), d.clone())).ok_or("there is no gaol here")?;
            // Without picks bail is the one way: Bob and Velori sent bail false meaning to pay, and were told
            // it "takes lockpicks" (22 times, the bug hunt, Nov 20 2026).
            if bail || picks(&c, content).is_none() {
                if c.coins < t.bail {
                    return Err(format!("{}'s bail is {} coins; you have {}", t.name, t.bail, c.coins));
                }
                world.characters.get_mut(cid).unwrap().coins -= t.bail;
                if let Some(f) = b.faction.as_ref().and_then(|f| world.factions.get_mut(f)) {
                    f.treasury += t.bail;
                }
                unhold(world, &who);
                log.push(tick, "free", Some(&here), &[cid, &who], format!("{me} pays {} coins bail, and {} walks free from the {}.", t.bail, t.name, d.name));
            } else {
                if rand::thread_rng().gen_bool(pick_odds(&c, content, 0)) {
                    unhold(world, &who);
                    log.push(tick, "free", Some(&here), &[cid, &who], format!("{me} picks the lock of the {}, and {} slips out.", d.name, t.name));
                } else {
                    world.characters.get_mut(cid).unwrap().caught = tick;
                    let held = held_or_slipped(world, content, cid, 0, log);
                    log.push(tick, "steal", Some(&here), &[cid, &who], format!("{me} is caught at the lock of the {} trying to free {}, and all will know them as a thief for a week{held}!", d.name, t.name));
                    if world.characters[cid].gaoled > tick {
                        return Ok(());
                    }
                }
            }
            start(world, cid, action, "at the gaol".into(), 1, why, Bag::new());
        }
        Action::Arrest { who } => {
            let t = world.characters.get(&who).filter(|t| t.alive && t.place == here && t.gaoled <= tick && t.id != cid).cloned().ok_or("they are not here to seize")?;
            if in_sanctuary(&t) {
                return Err(format!("{} has taken sanctuary in the church: none may seize them there; wait until they come out", t.name));
            }
            let captive = fettered_by(world, &t) == Some(cid);
            let Some(i) = world.clues.iter().position(|k| k.thief == who && !k.poison && k.solved_by.iter().any(|s| s == cid)) else {
                // A captive of a fight is held for ransom, in one's own people's gaol.
                if !captive {
                    return Err("you have worked out no theft of theirs (investigate one first)".into());
                }
                let further = nearest_gaol(world, content, &c).map_or(String::new(), |(p, h, g)| format!("; the nearest is the {g} at {} ({h}h)", world.place_name(&p)));
                let (b, d) = gaol_at(world, content, &here).ok_or_else(|| format!("there is no gaol here to hold them in{further}"))?;
                if !b.faction.as_deref().is_some_and(|k| welcomes(world, &c.faction, k)) {
                    return Err(format!("only a gaol of your people, a friend's or an ally's takes {} from you{further}; or bargain for their freedom", t.name));
                }
                let worth = if t.theft_worth > 0 { t.theft_worth } else { d.captive };
                let x = world.characters.get_mut(&who).unwrap();
                (x.fettered, x.theft_worth) = (None, 0);
                let held = hold(world, content, &who, worth, log).replacen(", and is put", ", putting them", 1);
                let theft = if t.theft_worth > 0 { " for their theft" } else { "" };
                log.push_data(tick, "arrest", Some(&here), &[cid, &who], format!("{me} hands over their captive {}{theft}{held}.", t.name), json!({"handed": t.theft_worth > 0}));
                start(world, cid, action, "handing over a captive".into(), 1, why, Bag::new());
                return Ok(());
            };
            let k = world.clues.remove(i);
            let what = if !k.let_in.is_empty() {
                // Named, the inside hand is no use to the one who bought them.
                world.characters.get_mut(&who).unwrap().in_pay = None;
                format!("taking {}'s coin to let them at {} of {}", world.true_name(&k.let_in), bag_text_coins(content, &k.items), k.victim)
            } else if k.items.is_empty() { format!("stealing in on {}", k.victim) } else { format!("stealing {} from {}", bag_text_coins(content, &k.items), k.victim) };
            // Each of one's people here awake who knows the theft too closes in: a company that
            // answered the alarm seldom lets the thief slip.
            let company = present(world, cid).iter().filter(|o| !o.asleep && o.faction == c.faction && k.solved_by.contains(&o.id)).count();
            world.characters.get_mut(&who).unwrap().caught = tick;
            world.characters.get_mut(&who).unwrap().fettered = None;
            let text = if !t.asleep && !captive && rand::thread_rng().gen_bool(slips_away(&t) / (1 + company) as f64) {
                format!("{me} names {} for {what} and tries to seize them, but they slip away; all will know them as a thief for a week.", t.name)
            } else {
                // What of the goods the thief still carries comes back, and the robbed people's record shows it.
                let mut back = Bag::new();
                let th = world.characters.get_mut(&who).unwrap();
                for (i, n) in &k.items {
                    let m = (*n).min(if i == COINS { th.coins } else { th.inventory.get(i).copied().unwrap_or(0) });
                    if m > 0 {
                        if i == COINS { th.coins -= m } else { bag_take(&mut th.inventory, i, m); }
                        back.insert(i.clone(), m);
                    }
                }
                char_give(world.characters.get_mut(cid).unwrap(), &back);
                if c.faction == k.people {
                    claim_seized(world, content, &k, &back, log);
                }
                if let Some(r) = world.factions.get_mut(&k.people).and_then(|f| f.kept.iter_mut().find(|r| r.0 == k.tick)) {
                    r.1 = true;
                }
                let got = if back.is_empty() { ", though none of it is left on them".to_string() } else { format!(", taking back {}", bag_text_coins(content, &back)) };
                let with = if company > 0 { format!(" with {company} of their people") } else { String::new() };
                let worth: u32 = k.items.iter().map(|(i, n)| if i == COINS { *n } else { n * content.items.get(i).map_or(0, |d| d.value) }).sum();
                // Seized where no gaol stood, the thief walked off unharmed (14 of 19 arrests, w1
                // ticks 186000-188400): now they are bound and led to a gaol, and their people hear.
                let held = if gaol_at(world, content, &here).is_some() {
                    hold(world, content, &who, worth, log).replacen(", and is put", ", putting them", 1)
                } else {
                    let until = tick + CAPTIVE_HOURS;
                    interrupt(world, content, &who, log);
                    let x = world.characters.get_mut(&who).unwrap();
                    (x.fettered, x.theft_worth, x.steady) = (Some((until, cid.to_string())), worth.max(1), None);
                    let fid = x.faction.clone();
                    log.push_data(tick, "bound", None, &[], format!("Word comes that {} is bound by {me} at {} for a theft, to be led to a gaol, until {}.", t.name, world.place_name(&here), clock(until)), json!({"news_for": fid}));
                    let to = nearest_gaol(world, content, &c).map_or(String::new(), |(p, _, g)| format!(" (the {g} at {})", world.place_name(&p)));
                    format!(", and binds them to lead to a gaol{to} until {}", clock(until))
                };
                format!("{me}{with} names {} for {what} and seizes them{got}{held}!", t.name)
            };
            let bound = world.characters[&who].theft_worth > 0 && fettered_by(world, &world.characters[&who]) == Some(cid);
            log.push_data(tick, "arrest", Some(&here), &[cid, &who], text, json!({"bound": bound}));
            start(world, cid, action, "seizing a thief".into(), 1, why, Bag::new());
        }
        Action::Alarm { ref thief } => {
            let (t, by, goods) = alarms(world, content, &c).into_iter().find(|a| a.0.id == *thief).map(|(t, by, g)| (t.clone(), by, g)).ok_or("no alarm of your people names them now (a thief a fellow worked out, within a road of you)")?;
            for k in world.clues.iter_mut().filter(|k| k.thief == t.id && k.people == c.faction && !k.solved_by.contains(&c.id)) {
                k.solved_by.push(cid.to_string());
            }
            world.characters.get_mut(cid).unwrap().mind.knowledge.push(format!("{} stole {goods} from us ({by} worked it out and raised the alarm).", t.name));
            let text = format!("{me} answers {by}'s alarm, to take back {goods} from {} at {}.", t.name, world.place_name(&t.place));
            log.push(tick, "alarm", Some(&here), &[cid, &t.id], text);
            let next = if t.place == here { Action::Arrest { who: t.id.clone() } } else { Action::Move { to: t.place.clone(), carry: Bag::new() } };
            return begin_here(world, content, cid, next, why, log);
        }
        Action::Investigate => {
            let Some(&i) = cases(world, content, &c).first() else {
                if world.places[&here].lawless {
                    return Err(format!("no law reaches {}: what is stolen or slipped into a cup here leaves no trail; guard your pack, or settle it yourself", world.place_name(&here)));
                }
                return Err("no theft here this week is left for you to unravel (a poisoning's dregs want a tracing glass)".into());
            };
            let k = world.clues[i].clone();
            let thief = world.characters[&k.thief].clone();
            // A tool for investigation (a dark lantern) multiplies the odds and may burn out.
            // A people's studies of one theft add up (the case file): sessions 1730-1814, the Pact's four
            // studied 8 wheat 16 times and the Brotherhood's 2103-coin raid 13 times, each a fresh 10% roll
            // against stealth 60-80, and named neither. Each earlier study of the robbed people adds 8%.
            let ours = !c.faction.is_empty() && k.people == c.faction;
            let file = if ours { k.studies } else { 0 };
            let odds = (((0.35 + 0.06 * skill_level(&c, "investigation") as f64 - 0.04 * skill_level(&thief, "stealth") as f64) * tool_mult(&c, content, "investigation") as f64).clamp(0.1, 0.9) + 0.08 * file as f64).min(0.9);
            let nth = if file == 0 { String::new() } else { format!(", study {} of your people's case", file + 1) };
            practice(tick, world.characters.get_mut(cid).unwrap(), "investigation", 2.0);
            wear(world, content, cid, Some("investigation"), log);
            let what = if k.poison {
                format!("the dregs of {} in {}'s food at {}", bag_text_coins(content, &k.items), k.victim, clock(k.tick))
            } else {
                format!("the {} taken from {} at {}", bag_text_coins(content, &k.items), k.victim, clock(k.tick))
            };
            let mut rng = rand::thread_rng();
            let text = if rng.gen_bool(odds) {
                world.clues[i].solved_by.push(cid.to_string());
                let found = if k.poison {
                    format!("{} slipped {} into {}'s food at {}", thief.name, bag_text_coins(content, &k.items), k.victim, clock(k.tick))
                } else if !k.let_in.is_empty() {
                    format!("{} was the inside hand, taking {}'s coin to let them at {what}", thief.name, world.true_name(&k.let_in))
                } else if c.inventory.iter().any(|(i, n)| *n > 0 && content.items.get(i).is_some_and(|d| d.traces)) {
                    format!("{} stole {what}; {}", thief.name, trail(world, content, &thief, &k.items))
                } else {
                    format!("{} stole {what}", thief.name)
                };
                world.characters.get_mut(cid).unwrap().mind.knowledge.push(format!("{found} (I worked it out)."));
                // A poisoner worked out is known to the investigator's people, and the blood is theirs.
                if k.poison {
                    let fid = c.faction.clone();
                    for o in world.characters.values_mut().filter(|o| o.id == cid || (!fid.is_empty() && o.faction == fid)) {
                        let mut found = false;
                        for g in o.grudges.iter_mut().filter(|g| g.unknown && g.against == k.thief) {
                            (g.unknown, found) = (false, true);
                        }
                        if found {
                            sour(o, &k.thief);
                        }
                    }
                }
                // Traced by their own: a kin-thief is shut out of the store as if caught.
                let shut = if !k.poison && thief.faction == c.faction && shut_out(world, &thief.id, &k.people) { format!("; {} robbed their own, and {} shuts its store to them for 14 days", thief.name, world.people_name(&c.faction)) } else { String::new() };
                format!("{me} works it out{nth}: {found}{shut}.")
            } else {
                // Each study of a case turns up a hint not yet found in it, and the file keeps the earlier
                // ones: "the thief was of the living" came 6 times in one case when hints were drawn at random.
                let people = world.factions.get(&thief.faction).map_or("strangers".to_string(), |f| f.name.clone());
                let hint = |n: u32| match n % 4 {
                    0 => format!("the thief was {}", if thief.species == "undead" { "cold-handed, one of the dead" } else { "of the living" }),
                    1 if cloak(&thief, content).is_some() => "the thief went hooded and cloaked".to_string(),
                    1 => "the thief went bare-faced".to_string(),
                    2 => format!("the trail leads toward {}", world.factions.get(&thief.faction).map_or("the wilds".to_string(), |f| world.place_name(&f.home))),
                    _ => format!("the thief is likely one of {people}"),
                };
                let new = hint(if ours { file } else { rng.gen_range(0..4) });
                let earlier = if file == 0 { String::new() } else { format!("; the file holds: {}", (file.saturating_sub(3)..file).map(hint).collect::<Vec<_>>().join("; ")) };
                let text = format!("{me} studies {what}{nth} and finds a hint: {new}{earlier}; your next study of it has {:.0}%.", 100.0 * (odds + if ours { 0.08 } else { 0.0 }).min(0.9));
                if ours {
                    world.clues[i].studies += 1;
                }
                text
            };
            // Only the investigator learns it; what they do with it is theirs.
            log.push(tick, "investigate", None, &[cid], text);
            lay_claims(world, content, log);
            start(world, cid, action, "investigating".into(), 2, why, Bag::new());
        }
        Action::Pry { ref whom, ref about } => {
            let text = pry(world, content, cid, whom, about, log)?;
            log.push(tick, "pry", None, &[cid], text);
            start(world, cid, action, "asking around".into(), 2, why, Bag::new());
        }
        Action::Track { ref whom } if whom == THIEVES => {
            let (text, data) = track_thieves(world, content, cid, log)?;
            log.push_data(tick, "track", Some(&here), &[cid], text, data);
            start(world, cid, action, "following thieves' tracks".into(), 2, why, Bag::new());
        }
        Action::Track { ref whom } => {
            let text = track(world, content, cid, whom, log)?;
            log.push(tick, "track", None, &[cid], text);
            start(world, cid, action, "reading tracks".into(), 1, why, Bag::new());
        }
        Action::Spy => {
            let text = spy(world, content, cid, log)?;
            log.push(tick, "pry", None, &[cid], text);
            start(world, cid, action, "spying".into(), 3, why, Bag::new());
        }
        Action::Perform { act, of, mock } => {
            // An unnamed act is a plain show: Aki's {} failed 3 times and Father Cain's once as "say what
            // you perform" in sessions 2160-2180, the deed itself never in doubt.
            let act: String = act.trim().chars().take(200).collect();
            let act = if act.is_empty() { "a show for those here".to_string() } else { act };
            // A ballad of oneself is a show like any other: tips and the crowd's liking, but the
            // valley's word of one rises only from another's song. Seraphine sang of herself 3 times
            // in session 711 and failed each time.
            // A ballad of a people sways the crowd toward or against its members; one of no one the
            // valley knows ("the sailors", 96 failed ballads by session 948) is sung as a show.
            let people = world.factions.get(&of).map(|f| f.name.clone());
            let of = if of == cid || (people.is_none() && !world.characters.contains_key(&of)) { String::new() } else { of };
            if !of.is_empty() && skill_level(&c, "performing") < BALLAD {
                return Err(format!("a ballad that sways the valley wants performing {BALLAD}; perform for tips meanwhile"));
            }
            let kin: Vec<String> = match &people {
                Some(_) => world.characters.values().filter(|o| o.alive && o.faction == of && o.id != cid).map(|o| o.id.clone()).collect(),
                None if !of.is_empty() => vec![of.clone()],
                None => vec![],
            };
            let crowd: Vec<String> = present(world, cid).iter().filter(|o| !o.asleep).map(|o| o.id.clone()).collect();
            let sailors = sailors(world, content, &here);
            let fleet = fleet_ashore(world, &here);
            // A road harp carried plays to the caravan's drovers where its wagons stand; they tip
            // from its purse (Viihdyttäjä Aki's idea, session 976).
            let drovers = drovers(world, content, &c);
            if crowd.is_empty() && sailors == 0 && drovers == 0 {
                return Err("nobody here is awake to watch".into());
            }
            let lvl = skill_level(&c, "performing");
            // A flute or lute moves more of the crowd and fills the hat; a great hall carries it further.
            let horn = instrument(&c, content).map_or(1.0, |t| t.1 as f64);
            let sway = sway(world, content, &here);
            // A stage holds every eye: strangers moved by the show talk freely after (uptake wake 2023:
            // the players' stage stood nowhere, worth only tips at home, where few strangers come).
            let stage = world.places[&here].buildings.iter().filter_map(|b| content.buildings.get(&b.kind)).map(|d| d.loosens).max().unwrap_or(0);
            let mut loosened = 0;
            let odds = (0.5 + 0.05 * lvl as f64 + 0.1 * (horn - 1.0)).min(0.95);
            let mut rng = rand::thread_rng();
            let (mut liked, mut tips, mut cheered) = (0, 0, 0);
            for o in &crowd {
                if !rng.gen_bool(odds) {
                    continue;
                }
                liked += 1;
                let fan = world.characters.get_mut(o).unwrap();
                // A show gives visitors a reason to come and stay (the Brotherhood's proposal, session 680:
                // Velora's Golden Hour shows at the Stair moved only brothers, whose tips went round in a ring).
                if fan.faction != c.faction {
                    crate::sim::boon(fan, &Bag::from([("vigour".to_string(), cheer_hours(&c))]));
                    cheered += 1;
                    if stage > 0 {
                        fan.loose_until = fan.loose_until.max(tick + stage);
                        loosened += 1;
                    }
                }
                // A hungry fan tips nothing and no one more than a tenth of their purse: Viihdyttäjä Aki's
                // shows took Brother Malachias's last 16 coins while he bought bread (session 260).
                // One's own people tip nothing: the Pact played some 80 shows to each other at Bloodbriar
                // in session 1250, its goals "grow my reserve through tips", while no raid was made in 20.
                let spare = if fan.hunger >= 50.0 || fan.faction == c.faction { 0 } else { fan.coins / 10 };
                let tip = spare.min(((1 + lvl / 10) as f64 * horn * sway).round() as u32);
                fan.coins -= tip;
                tips += tip;
                fan.mind.relations.entry(cid.to_string()).or_default().shift(1);
                for k in kin.iter().filter(|k| *k != o) {
                    fan.mind.relations.entry(k.clone()).or_default().shift(if mock { -1 } else { 1 });
                }
            }
            // Sailors ashore tip from their shore pay, as a fed fan would, until it is spent.
            let mut tars = 0;
            for _ in 0..sailors {
                let tip = (((1 + lvl / 10) as f64 * horn * sway).round() as u32).min(*shore_pay(world, fleet));
                if tip > 0 && rng.gen_bool(odds) {
                    tars += 1;
                    *shore_pay(world, fleet) -= tip;
                    tips += tip;
                }
            }
            let mut drove = 0;
            for _ in 0..drovers {
                let tip = (((1 + lvl / 10) as f64 * horn * sway).round() as u32).min(world.caravan.purse);
                if tip > 0 && rng.gen_bool(odds) {
                    drove += 1;
                    world.caravan.purse -= tip;
                    tips += tip;
                }
            }
            liked += tars + drove;
            let me_c = world.characters.get_mut(cid).unwrap();
            me_c.coins += tips;
            practice(tick, me_c, "performing", 2.0);
            if horn > 1.0 {
                wear(world, content, cid, Some("performing"), log);
            }
            let cheer = if cheered == 0 { String::new() } else { format!("; {cheered} visitors leave cheered (tire at half pace for {}h)", cheer_hours(&c)) };
            let cheer = if loosened == 0 { cheer } else { format!("{cheer}, {loosened} of them talking freely {stage}h: pry into them now") };
            let tars = if sailors == 0 { String::new() } else { format!(" ({tars} of {sailors} sailors ashore)") };
            let tars = if drovers == 0 { tars } else { format!("{tars} ({drove} of {drovers} caravan drovers, from its purse)") };
            let took = if liked == 0 { "nobody is moved".to_string() } else { format!("{liked} of {}{tars} enjoy it and tip {tips} coins{cheer}", crowd.len() + (sailors + drovers) as usize) };
            if of.is_empty() {
                log.push(tick, "perform", Some(&here), &[cid], format!("{me} performs at {}: {act}. {took}.", world.place_name(&here)));
            } else if let Some(p) = &people {
                let how = if mock { "mocking" } else { "praising" };
                let moved = if liked == 0 { String::new() } else { format!("; the crowd thinks {} of {p}", if mock { "less" } else { "better" }) };
                log.push(tick, "perform", Some(&here), &[cid], format!("{me} sings a ballad {how} {p} at {}: {act}. {took}{moved}.", world.place_name(&here)));
            } else {
                // The valley hears the name: Aki at performing 66 moves it by 4, 8 in a great hall.
                // A ballad sheet carries it further anywhere (Velora Goldsmile's idea, session 892).
                let sheet = broadside(&c, content);
                if let Some((k, _)) = &sheet {
                    bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, k, 1);
                }
                let far = sway + sheet.as_ref().map_or(0, |s| s.1) as f64;
                let by = if liked == 0 { 0 } else { ((1 + lvl / 20) as f64 * far).round() as i32 };
                let at = world.place_name(&here);
                let subject = world.characters.get_mut(&of).unwrap();
                subject.reputation += if mock { -by } else { by };
                let whose = subject.name.clone();
                let how = if mock { "mocking" } else { "praising" };
                if subject.place != here {
                    subject.mind.today.push_back(format!("{:02}:00 Word comes that {me} sang a ballad {how} you at {at}: \"{act}\".", hour_of(tick)));
                }
                let sheet = sheet.map_or(String::new(), |(k, _)| format!(" from a {}", content.item_name(&k)));
                log.push(tick, "perform", Some(&here), &[cid], format!("{me} sings a ballad {how} {whose}{sheet} at {at}: {act}. {took}{}.", if by > 0 { format!("; {whose}'s name {} by {by}", if mock { "falls" } else { "rises" }) } else { String::new() }));
            }
            start(world, cid, Action::Perform { act, of, mock }, "performing".into(), 2, why, Bag::new());
        }
        Action::Dice { stake } => {
            let Some((k, p)) = dice(world, &c, content) else { return Err("you carry no dice: carve_wood_dice makes boxwood dice of a wood".into()) };
            let k = k.to_string();
            let stake = stake.clamp(1, 100);
            // Like a show's tips: the hungry do not play, and no one stakes more than a tenth of their purse.
            let players: Vec<String> = present(world, cid).iter().filter(|o| !o.asleep && o.hunger < 50.0 && o.coins >= 10).map(|o| o.id.clone()).collect();
            let sailors = sailors(world, content, &here);
            let fleet = fleet_ashore(world, &here);
            if players.is_empty() && sailors == 0 {
                return Err("nobody here awake and fed has coins to stake".into());
            }
            // Dice from the store at home go into the pack, to be worn, lost or taken there.
            if !c.inventory.contains_key(&k) {
                if draw_stored(world, cid, &k, 1) > 0 {
                    bag_take(&mut world.factions.get_mut(&c.faction).unwrap().stockpile, &k, 1);
                }
                bag_add(&mut world.characters.get_mut(cid).unwrap().inventory, &k, 1);
            }
            let mut rng = rand::thread_rng();
            let (mut won, mut lines, mut spotted, mut lost) = (0i64, vec![], None, vec![]);
            // Sailors ashore stake up to 20 of their shore pay; their eye is a novice's (investigation 5).
            let (mut tars, mut tar_won) = (0, 0i64);
            for _ in 0..sailors {
                let bet = stake.min(20).min(world.characters[cid].coins).min(*shore_pay(world, fleet));
                if bet == 0 {
                    break;
                }
                if p > 0.5 && spotted.is_none() && rng.gen_bool((0.15 / sly(&c, content)).min(0.9)) {
                    spotted = Some("a sailor".to_string());
                }
                let win = rng.gen_bool(p as f64);
                let me_c = world.characters.get_mut(cid).unwrap();
                if win { me_c.coins += bet } else { me_c.coins -= bet }
                let purse = shore_pay(world, fleet);
                if win { *purse -= bet } else { *purse += bet }
                tars += 1;
                tar_won += if win { bet as i64 } else { -(bet as i64) };
            }
            won += tar_won;
            if tars > 0 {
                // What a cheat took from the sailors is paid back from the same purse if caught.
                if tar_won > 0 {
                    lost.push((String::new(), tar_won as u32));
                }
                lines.push(format!("{tars} sailors {} {}", if tar_won >= 0 { "lose" } else { "win" }, tar_won.abs()));
            }
            for o in &players {
                let (bet, eye) = { let oc = &world.characters[o]; (stake.min(oc.coins / 10).min(world.characters[cid].coins), skill_level(oc, "investigation")) };
                if bet == 0 {
                    continue;
                }
                if p > 0.5 && spotted.is_none() && rng.gen_bool(((0.05 + 0.02 * eye as f64) / sly(&c, content)).min(0.9)) {
                    spotted = Some(world.char_name(o));
                }
                let win = rng.gen_bool(p as f64);
                let (from, to) = if win { (o.as_str(), cid) } else { (cid, o.as_str()) };
                world.characters.get_mut(from).unwrap().coins -= bet;
                world.characters.get_mut(to).unwrap().coins += bet;
                won += if win { bet as i64 } else { -(bet as i64) };
                if win {
                    lost.push((o.clone(), bet));
                }
                lines.push(format!("{} {} {bet}", world.char_name(o), if win { "loses" } else { "wins" }));
            }
            let what = content.item_name(&k);
            let text = match spotted {
                // Spotted loaded dice: what each lost is paid back, the dice are taken and the cheat is known.
                // Every player once got the whole stake, those who bet nothing or won too (Oct 29 2026).
                Some(eye) => {
                    let mut paid = 0;
                    for o in &players {
                        world.characters.get_mut(o).unwrap().mind.relations.entry(cid.to_string()).or_default().shift(-2);
                    }
                    for (o, bet) in &lost {
                        let t = world.characters.get_mut(cid).unwrap();
                        let bet = (*bet).min(t.coins);
                        t.coins -= bet;
                        paid += bet;
                        match world.characters.get_mut(o) {
                            Some(o) => o.coins += bet,
                            None => *shore_pay(world, fleet) += bet,
                        }
                    }
                    let t = world.characters.get_mut(cid).unwrap();
                    bag_take(&mut t.inventory, &k, 1);
                    t.caught = tick;
                    format!("{eye} spots that {me}'s {what} are loaded ({}): {me} pays back {paid} coins, the dice are taken, and all will know them as a cheat for a week!", lines.join(", "))
                }
                None => {
                    if rng.gen_bool(content.items[&k].wear as f64) {
                        bag_take(&mut world.characters.get_mut(cid).unwrap().inventory, &k, 1);
                    }
                    format!("{me} throws {what} with those at {}: {}; {me} is {} {} coins.", world.place_name(&here), lines.join(", "), if won >= 0 { "up" } else { "down" }, won.abs())
                }
            };
            log.push(tick, "dice", Some(&here), &[cid], text);
            start(world, cid, Action::Dice { stake }, "throwing dice".into(), 1, why, Bag::new());
        }
        Action::Cast { spell, target, text, about } => {
            cast(world, content, cid, &spell, &target, &text, &about, log)?;
            start(world, cid, action, "casting a spell".into(), 1, why, Bag::new());
        }
        Action::Invent { text } => {
            let text: String = text.trim().chars().take(400).collect();
            if text.is_empty() {
                return Err("describe what you try to invent".into());
            }
            if let Some(r) = known_recipe(content, &text) {
                return Err(format!("{r} is already known in the valley: craft it if you can; invent only what does not exist yet"));
            }
            log.push(tick, "invent", Some(&here), &[cid], format!("{me} tinkers with an idea: \"{text}\""));
            start(world, cid, action, "thinking up something new".into(), 2, why, Bag::new());
        }
    }
    Ok(())
}
