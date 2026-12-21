use super::*;

fn world() -> (World, Content) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
    let content = Content::load(&dir).unwrap();
    let def = crate::content::load_world_def(&dir, &content).unwrap();
    (World::from_def(&def, &content), content)
}

// Only tests of the travelling caravan need a land route. The valley now trades by boat.
fn world_with_caravan() -> (World, Content) {
    let (w, mut content) = world();
    content.caravan.route = vec!["ashford".into(), "crossroads".into(), "necropolis".into()];
    (w, content)
}

// Rule (trial, Nov 21 2026): the angry see first what they can do to the one they are angry with
// here; of 110 angers at someone in sessions 1740-1749 a handful came to a deed.
#[test]
fn anger_puts_its_target_first() {
    let (mut w, c) = world();
    let mut raivo = w.characters["edda"].clone();
    (raivo.id, raivo.name) = ("raivo".into(), "Raivo Marko".into());
    w.characters.insert("raivo".into(), raivo);
    w.characters.get_mut("edda").unwrap().mood = Some(crate::state::Mood { kind: "anger".into(), strength: 60.0, cause: "robbed".into(), target: "raivo".into(), tick: w.tick });
    let first = &choices(&w, &c, "edda")[0];
    assert!(first.label.contains("raivo") || first.label.contains("Raivo"), "{}", first.label);
    assert!(crate::view::day_prompt(&w, &c, &w.characters["edda"], &choices(&w, &c, "edda")).contains("Raivo Marko is here. While it lasts"));
}

// Bug (the bug hunt, Nov 20 2026): a buy "from" the market went to Raivo Marko, two letters off, and a
// theft from "The Crimson Pact' stockpile" found no stockpile.
#[test]
fn the_market_and_a_stockpile_are_no_one() {
    let (mut w, c) = world();
    let mut raivo = w.characters["edda"].clone();
    (raivo.id, raivo.name) = ("raivo".into(), "Raivo Marko".into());
    w.characters.insert("raivo".into(), raivo);
    assert!(matches!(normalize(&w, &c, Action::Buy { items: Bag::new(), from: "market".into() }), Action::Buy { ref from, .. } if from.is_empty()));
    let (fid, name) = w.factions.iter().next().map(|(k, f)| (k.clone(), f.name.clone())).unwrap();
    assert!(matches!(normalize(&w, &c, Action::Steal { from: stockpile_of(&name), items: Bag::new() }), Action::Steal { ref from, .. } if *from == fid));
}

// Bug (session 2584): own_works dropped amounts of 0, so Ilyra's {"coins": 0} for a guildhall's
// purse was told "no items named" (21 so, sessions 2485-2584), not that 0 moves nothing.
#[test]
fn an_amount_of_zero_is_named() {
    let (w, c) = world();
    let zero = Bag::from([(COINS.to_string(), 0)]);
    let a = own_works(&w, &c, "edda", Action::Give { to: "#1".into(), items: zero.clone() });
    assert!(matches!(a, Action::Give { ref items, .. } if *items == zero));
    assert!(bag_parse_check(&c, &zero).unwrap_err().contains("amount of 0"));
}

// Rule (the user, Nov 17 2026): a spy learns only what a people's trust lets it near, and one caught
// with its own face loses that trust; a mask in the name of one of a people's own fools none of them.
#[test]
fn a_spy_learns_what_trust_allows() {
    let (mut w, c) = world();
    let fid = w.characters["edda"].faction.clone();
    let (host, home) = w.factions.iter().find(|(f, _)| **f != fid).map(|(f, p)| (f.clone(), p.home.clone())).unwrap();
    for o in w.characters.values_mut().filter(|o| o.faction == host) {
        o.asleep = true;
    }
    let e = w.characters.get_mut("edda").unwrap();
    e.place = home.clone();
    e.skills.insert("stealth".into(), 1e4);
    let mut log = Log::default();
    let mut unseen = |w: &mut World| (0..500).map(|_| spy(w, &c, "edda", &mut log).unwrap()).find(|t| t.contains("spies unseen")).unwrap();
    let t = unseen(&mut w);
    assert!(!t.contains("fattest purses") && !t.contains("their plans") && t.contains("a stranger to them"), "{t}");
    w.characters.get_mut("edda").unwrap().trust.insert(host.clone(), TRUSTED);
    let t = unseen(&mut w);
    assert!(t.contains("fattest purses") && t.contains("their plans") && !t.contains("a stranger"), "{t}");
    w.burn("edda", &host);
    assert_eq!(w.trust("edda", &host), 0.0);
    let kin = w.characters.values().find(|o| o.faction == host).unwrap().clone();
    w.characters.get_mut("edda").unwrap().guise = Some(Guise { name: kin.name.clone(), alias: "stranger1".into(), faction: host.clone(), until: u64::MAX });
    let e = w.characters["edda"].clone();
    assert_eq!(w.masked(&kin, &e).unwrap().name, STRANGER);
    let other = w.characters.values().find(|o| o.faction != host && o.id != "edda").unwrap().clone();
    assert_eq!(w.masked(&other, &e).unwrap().name, kin.name);
}

// Rule (tended standing, trial Nov 26 2026): standing above known falls each dawn after 3 days
// without dealings, never below known; a dealing from afar (a debt paid by runner) keeps it.
#[test]
fn standing_fades_without_dealings_but_not_below_known() {
    let (mut w, _) = world();
    let fid = w.characters["edda"].faction.clone();
    let host = w.factions.keys().find(|k| **k != fid).unwrap().clone();
    w.characters.get_mut("edda").unwrap().trust.insert(host.clone(), 70.0);
    w.fade_standing();
    assert_eq!(w.characters["edda"].trust[&host], 70.0 - crate::state::FADE);
    w.keep_standing("edda", &host, 0.0);
    w.tick += crate::state::TENDED - 1;
    assert_eq!(w.fade_standing().1, 1, "dealt with in 3 days: kept");
    w.tick += 1;
    assert_eq!(w.fade_standing().1, 0, "3 days on: fades");
    let other = w.characters.values().find(|o| o.faction == host).unwrap().id.clone();
    w.befriend("edda", &other, 0.0);
    assert_eq!(w.fade_standing().1, 1, "a debt paid or letter sent from afar keeps it");
    w.tick += crate::state::TENDED;
    w.characters.get_mut("edda").unwrap().trust.insert(host.clone(), 11.0);
    w.fade_standing();
    assert_eq!(w.characters["edda"].trust[&host], crate::state::KNOWN, "a face once known stays known");
}

// Rule (store credit, Nov 22 2026): one of a people's inner circle draws on their store on their word
// once at a time; a gift to that store pays it off and raises their trust, and unpaid it burns it.
#[test]
fn store_credit_repaid_raises_trust_and_broken_burns_it() {
    let (mut w, c) = world();
    let fid = w.characters["edda"].faction.clone();
    let host = w.factions.keys().find(|k| **k != fid && crate::wyrm::of_people(&w, k).is_none()).unwrap().clone();
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.coins) = (w.factions[&host].home.clone(), 500);
    e.trust.insert(host.clone(), 90.0);
    bag_add(&mut w.factions.get_mut(&host).unwrap().stockpile, "wood", 20);
    let mut log = Log::default();
    let draw = || Action::Credit { people: host.clone(), items: Bag::from([("wood".to_string(), 5)]) };
    begin(&mut w, &c, "edda", draw(), "", &mut log).unwrap();
    assert_eq!(w.characters["edda"].inventory.get("wood"), Some(&5));
    assert!(begin(&mut w, &c, "edda", draw(), "", &mut log).is_err(), "one open credit per people");
    let owed = credit_of(&w, "edda", &host).unwrap().owed[COINS];
    begin(&mut w, &c, "edda", Action::Give { to: host.clone(), items: Bag::from([(COINS.to_string(), owed)]) }, "", &mut log).unwrap();
    assert!(credit_of(&w, "edda", &host).is_none());
    assert_eq!(w.trust("edda", &host), 95.0);
    begin(&mut w, &c, "edda", draw(), "", &mut log).unwrap();
    let k = credit_of(&w, "edda", &host).unwrap().clone();
    credit_broken(&mut w, &c, &k, &mut log);
    assert_eq!(w.trust("edda", &host), 0.0);
}

// Rule (the user, Nov 17 2026: bribery as the road to a people's inner circle): one of them who takes
// the coins makes the briber inner circle there until it runs out or the briber is caught unmasked.
#[test]
fn a_bribe_taken_opens_the_inner_circle_till_caught() {
    let (mut w, c) = world();
    let fid = w.characters["edda"].faction.clone();
    let mark = w.characters.values().find(|o| o.faction != fid && o.alive).unwrap().clone();
    let host = mark.faction.clone();
    w.characters.get_mut("edda").unwrap().place = mark.place.clone();
    w.characters.get_mut("edda").unwrap().coins = 100;
    let mut log = Log::default();
    begin(&mut w, &c, "edda", Action::Bribe { to: mark.id.clone(), coins: 40 }, "", &mut log).unwrap();
    let o = w.offers.pop().unwrap();
    assert!(o.bribe);
    settle(&mut w, &c, &o, &mut log).unwrap();
    assert_eq!(w.characters["edda"].coins, 60);
    assert_eq!(w.trust("edda", &host), INNER);
    assert!(w.standing("edda").iter().any(|(f, _, via)| *f == host && via.as_deref() == Some(mark.name.as_str())));
    w.tick += crate::state::PAID_HOURS - 1;
    assert_eq!(w.trust("edda", &host), INNER);
    w.burn("edda", &host);
    assert_eq!(w.trust("edda", &host), 0.0, "caught, the bought one lies low");
}

// Rule (bribe trial, Nov 18 2026): a bought one is an inside hand at their people's store: the
// briber comes unseen more often, and the theft leaves a trail to the inside hand (not hot goods).
#[test]
fn an_inside_hand_opens_the_store_and_is_traced() {
    let (mut w, c) = world();
    let fid = w.characters["edda"].faction.clone();
    let mark = w.characters.values().find(|o| o.faction != fid && o.alive).unwrap().clone();
    let (host, home) = (mark.faction.clone(), w.factions[&mark.faction].home.clone());
    let awake = [mark.id.clone()];
    let without = slip_chance(&w, &c, &[&w.characters["edda"]], &host, &home, &awake);
    w.characters.get_mut(&mark.id).unwrap().in_pay = Some(("edda".into(), w.tick + 24));
    let with = slip_chance(&w, &c, &[&w.characters["edda"]], &host, &home, &awake);
    assert_eq!(with, (without + INSIDE).min(95).max(without));
    let k = Clue { tick: w.tick, place: home, thief: "edda".into(), victim: "the store".into(), items: Bag::from([(COINS.to_string(), 50)]), people: host, ..Default::default() };
    let mut log = Log::default();
    inside_clue(&mut w, &c, "edda", &k.people.clone(), &k, &mut log);
    assert!(w.clues.iter().any(|t| t.thief == mark.id && t.let_in == "edda"));
    assert_eq!(hot(&w, &mark.id, COINS), 0);
}

#[test]
fn invent_naming_a_known_recipe_is_turned_away() {
    // Chat note 270.1: "pit_saw" and "Craft saw_planks from 2 wood" were logged as inventions.
    let (_, content) = world();
    assert_eq!(known_recipe(&content, "Craft saw_planks from 2 wood."), Some("saw_planks"));
    assert_eq!(known_recipe(&content, "A tidal bilge pump with leather flap valves"), None);
}

#[test]
fn raiders_carry_off_the_dearest_goods_not_the_biggest_pile() {
    // Six raiders took 48 water from a store of star iron and wyrm scales (session 1394).
    let (mut w, c) = world();
    let s = &mut w.factions.get_mut("ashford").unwrap().stockpile;
    s.clear();
    s.insert("water".into(), 500);
    s.insert("sword".into(), 3);
    let took = steal(&mut w, &c, "ashford", &Bag::new(), 5);
    assert_eq!(took.get("sword"), Some(&3), "{took:?}");
}

// Rule: goods are listed "a, b, c", so a name with a comma reads as two goods: Seraphine Voss sold
// "a lens over a linen-slung frame" three times, half of her copying cradle's old name (session 1359).
#[test]
fn no_item_name_holds_a_comma() {
    let (_, c) = world();
    let bad: Vec<_> = c.items.iter().filter(|(_, d)| d.name.contains(',')).map(|(id, _)| id).collect();
    assert!(bad.is_empty(), "{bad:?}");
}

// Rule (players, Nov 7 2026): a skill marked down learns nothing and is not offered by day; a locked
// one neither grows nor fades. Bug (the user, Nov 15 2026): it faded a level every midnight, under the
// cap too, and the Brotherhood lost skills for good; now it gives way only to another skill's gain
// past the cap, as in Ultima Online.
#[test]
fn a_skill_marked_down_is_not_offered_and_gives_way_only_at_the_cap() {
    let (mut w, c) = world();
    let edda = w.characters.get_mut("edda").unwrap();
    edda.skills.insert("performing".into(), 400.0);
    edda.profession_skills = vec!["baking".into(), "cooking".into()];
    // Rule (Brotherhood proposal, session 1303): skill alone does not open the stage to one not of the trade.
    assert!(!choices(&w, &c, "edda").iter().any(|x| x.template["verb"] == "perform"));
    w.characters.get_mut("edda").unwrap().mind.plan = "Sing for tips at the square.".into();
    assert!(choices(&w, &c, "edda").iter().any(|x| x.template["verb"] == "perform"));
    let edda = w.characters.get_mut("edda").unwrap();
    edda.marks.insert("performing".into(), "down".into());
    practice(1, edda, "performing", 50.0);
    assert_eq!(skill_level(edda, "performing"), 20);
    assert!(!choices(&w, &c, "edda").iter().any(|x| x.template["verb"] == "perform"));
    let edda = w.characters.get_mut("edda").unwrap();
    let total = skill_total(edda);
    assert!(total < SKILL_CAP);
    practice(2, edda, "cooking", 2000.0);
    assert_eq!(skill_level(edda, "performing"), 20, "under the cap a skill marked down keeps its levels");
    edda.skills.insert("filler".into(), ((SKILL_CAP - skill_total(edda)) as f32).powi(2));
    practice(3, edda, "cooking", 300.0);
    assert!(skill_level(edda, "performing") < 20, "past the cap it gives way first");
    assert_eq!(skill_total(edda), SKILL_CAP);
    practice(4, edda, "cooking", 20000.0);
    assert_eq!(skill_level(edda, "performing"), 0);
    practice(5, edda, "performing", 50.0);
    assert_eq!(skill_level(edda, "performing"), 0, "faded out, it keeps its mark and does not grow back");
    edda.skills.insert("performing".into(), 100.0);
    edda.marks.insert("performing".into(), "lock".into());
    let p = skill_level(edda, "performing");
    practice(4, edda, "performing", 50.0);
    practice(5, edda, "cooking", 300.0);
    assert_eq!(skill_level(edda, "performing"), p);
    // Bug (w1 hung on Day 6479): starving at the cap with the fading skill at level 1, practice never returned.
    edda.marks.insert("performing".into(), "down".into());
    edda.skills.insert("performing".into(), 1.0);
    edda.skill_used.insert("performing".into(), 0);
    edda.hunger = 100.0;
    edda.skills.insert("filler".into(), 0.0);
    edda.skills.insert("filler".into(), ((SKILL_CAP - skill_total(edda)) as f32).powi(2));
    practice(9, edda, "cooking", 300.0);
    assert_eq!(level(edda.skills["performing"]), 0);
    assert!(skill_total(edda) <= SKILL_CAP);
}

// Bug: Rufus and Corvin, foraging marked down, were never offered water and died of thirst (session 1563).
#[test]
fn a_skill_marked_down_still_offers_water() {
    let (mut w, c) = world();
    let well = w.places.iter().find(|(_, p)| p.resources.iter().any(|r| r.def.item == "water" && r.def.skill == "foraging")).unwrap().0.clone();
    let edda = w.characters.get_mut("edda").unwrap();
    edda.place = well;
    edda.marks.insert("foraging".into(), "down".into());
    assert!(choices(&w, &c, "edda").iter().any(|x| x.template["verb"] == "gather" && x.template["item"] == "water"));
}

// Bug: Velora's peace motion to "Pact" was "not another faction" twice (session 1287).
#[test]
fn one_word_of_a_peoples_name_names_it() {
    let (mut w, _) = world();
    w.factions.values_mut().next().unwrap().name = "The Crimson Pact".into();
    let k = w.factions.iter().find(|(_, f)| f.name == "The Crimson Pact").unwrap().0.clone();
    assert_eq!(find_faction(&w, "Pact"), k);
    assert_eq!(find_faction(&w, "the"), "the");
}

// Bug: Brother Malachias, his pack over full, starved beside berries he was not offered to gather (session 468).
#[test]
fn the_hungry_gather_a_meal_into_a_full_pack() {
    let (w, content) = world();
    let mut c = w.characters["edda"].clone();
    c.inventory = Bag::from([("stone".to_string(), 500)]);
    assert_eq!(pack_room_for(&content, &c, "berries"), 0);
    c.hunger = 90.0;
    assert_eq!(pack_room_for(&content, &c, "berries"), 9);
    // Bug: Velori, over full with wheat and no food, starved as the wood to bake it went home (session 1446).
    assert_eq!(pack_room_for(&content, &c, "wood"), 4);
}

// Bug: a night's sleep gave back only what a day costs, so 16 of 27 carried a debt past 36h
// awake that no night repaid, and 24 dropped asleep where they stood (session 906).
#[test]
fn a_long_sleep_repays_a_debt_of_tiredness() {
    let (mut w, content) = world();
    w.tick = 22;
    let mut c = w.characters["edda"].clone();
    c.tired = 60.0;
    assert!(sleep_hours(&w, &content, &c).1 > 30.0);
}

// Rule: one held in a gaol waits, fed, until bail paid to its people frees them, both growing
// with the worth of the theft up to a month; only one who has worked out a theft may bring its thief in.
#[test]
fn a_gaol_holds_a_thief_until_bail() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    w.places.get_mut(&home).unwrap().buildings.push(Building { id: 997, kind: "gaol".into(), faction: Some("ashford".into()), ..Default::default() });
    for id in ["edda", "brann"] {
        let o = w.characters.get_mut(id).unwrap();
        (o.place, o.asleep, o.activity, o.coins) = (home.clone(), false, None, 100);
    }
    assert!(begin(&mut w, &c, "edda", Action::Arrest { who: "brann".into() }, "", &mut log).is_err());
    assert!(hold(&mut w, &c, "brann", 30, &mut log).contains("gaol"));
    let d = &c.buildings["gaol"];
    assert_eq!((w.characters["brann"].gaoled, w.characters["brann"].bail), (w.tick + d.gaol + 30 * d.gaol_per_coin, d.bail + 30 * d.bail_per_coin));
    assert!(hold(&mut w, &c, "edda", 100_000, &mut log).contains("gaol") && w.characters["edda"].gaoled == w.tick + d.gaol_max);
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.gaoled, edda.activity, edda.coins) = (0, None, 200);
    let before = w.factions["ashford"].treasury;
    begin(&mut w, &c, "edda", Action::Free { who: "brann".into(), bail: true }, "", &mut log).unwrap();
    assert_eq!((w.characters["brann"].gaoled, w.factions["ashford"].treasury), (0, before + d.bail + 30 * d.bail_per_coin));
    // Rule: a file loaf brought in is taken at the gate; one handed over later files the bars.
    char_give(w.characters.get_mut("brann").unwrap(), &Bag::from([("file_loaf".to_string(), 1)]));
    hold(&mut w, &c, "brann", 0, &mut log);
    file_out(&mut w, &c, "brann", &mut log);
    assert!(w.characters["brann"].gaoled > w.tick && !w.characters["brann"].inventory.contains_key("file_loaf"));
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.activity, edda.inventory) = (None, Bag::from([("file_loaf".to_string(), 1)]));
    begin(&mut w, &c, "edda", Action::Give { to: "brann".into(), items: Bag::from([("file_loaf".to_string(), 1)]) }, "", &mut log).unwrap();
    file_out(&mut w, &c, "brann", &mut log);
    assert_eq!(w.characters["brann"].gaoled, 0);
}

// Rule: a craft short one good one can make here from what is at hand makes that first (Ted's
// forge_padlock failed 4 times "missing 2 iron hoops" at the forge, the ingot at hand, session 2124).
#[test]
fn a_craft_makes_its_one_missing_good_first() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let f = w.characters["edda"].faction.clone();
    let home = w.factions[&f].home.clone();
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.asleep, e.activity, e.inventory) = (home, false, None, Bag::new());
    let pile = &mut w.factions.get_mut(&f).unwrap().stockpile;
    pile.insert("wood".into(), 20);
    pile.remove("plank");
    begin(&mut w, &c, "edda", Action::Craft { recipe: "make_frame".into(), times: 1 }, "", &mut log).unwrap();
    assert!(matches!(&w.characters["edda"].activity.as_ref().unwrap().action, Action::Craft { recipe, .. } if recipe == "saw_planks"));
}

// Rule (trial, Nov 25 2026): one held abroad may only work for their keepers there, from their store
// into it, each hour taking LABOUR off the time and the bail in step; their own pack stays theirs.
#[test]
fn the_held_work_for_their_keepers() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    w.places.get_mut(&home).unwrap().buildings.push(Building { id: 997, kind: "gaol".into(), faction: Some("ashford".into()), ..Default::default() });
    let y = w.characters.get_mut("ysolde").unwrap();
    (y.place, y.asleep, y.activity, y.inventory) = (home.clone(), false, None, Bag::from([("bread".to_string(), 2)]));
    w.factions.get_mut("ashford").unwrap().stockpile.insert("wood".into(), 20);
    w.factions.get_mut("ashford").unwrap().stockpile.remove("plank");
    hold(&mut w, &c, "ysolde", 0, &mut log);
    let (until, bail) = (w.characters["ysolde"].gaoled, w.characters["ysolde"].bail);
    assert!(choices(&w, &c, "ysolde").iter().all(|x| labour_verb(x.template["verb"].as_str().unwrap())));
    assert!(begin(&mut w, &c, "ysolde", Action::Attack { target: "edda".into(), stance: String::new(), mercy: String::new(), spell: String::new() }, "", &mut log).is_err());
    begin(&mut w, &c, "ysolde", Action::Craft { recipe: "saw_planks".into(), times: 1 }, "", &mut log).unwrap();
    assert_eq!(w.characters["ysolde"].faction, "vel");
    let act = w.characters["ysolde"].activity.clone().unwrap();
    w.tick = act.ends;
    complete(&mut w, &c, "ysolde", &mut log);
    let y = &w.characters["ysolde"];
    assert!(w.factions["ashford"].stockpile.get("plank").copied().unwrap_or(0) > 0 && !y.inventory.contains_key("plank"), "{:?}", y.inventory);
    assert_eq!(y.inventory.get("bread"), Some(&2));
    let off = LABOUR * (act.ends - act.started);
    assert_eq!(y.gaoled, until - off);
    assert!(y.bail < bail);
}

// Rule: the caravan visits its route's places in turn.
#[test]
fn the_caravan_takes_turns_along_its_route() {
    let (_, c) = world_with_caravan();
    let d = &c.caravan;
    let first = 24 * (d.day - 1) + d.arrive_hour;
    let at: Vec<&str> = (0..d.route.len() as u64 + 1).map(|v| d.place_at(first + v * 24 * d.every_days + 1)).collect();
    assert_eq!(at[0], d.route[0]);
    assert_eq!(at[1], d.route[1 % d.route.len()]);
    assert_eq!(at[d.route.len()], d.route[0]);
}

// Rule: one fights with the near and far weapon of the skills one knows best, not the strongest
// carried (hoarding arms of every kind paid), and a two-handed weapon leaves the shield unused.
#[test]
fn one_fights_as_one_has_learnt() {
    let (w, c) = world();
    let mut ch = w.characters.values().next().unwrap().clone();
    ch.inventory.clear();
    ch.skills.clear();
    for k in ["boar_spear", "greataxe", "javelins", "shield"] {
        ch.inventory.insert(k.into(), 1);
    }
    ch.skills.insert("spears".into(), 100.0);
    ch.skills.insert("throwing".into(), 25.0);
    assert_eq!(wielded(&ch, &c), (Some("boar_spear"), Some("javelins")));
    let f = crate::combat::person(&ch, &c, 0, "steady", "rob");
    assert!(f.reach && f.shield > 0 && f.other.is_some_and(|o| o.ranged));
    ch.skills.insert("axes".into(), 400.0);
    assert_eq!(wielded(&ch, &c).0, Some("greataxe"));
    assert_eq!(crate::combat::person(&ch, &c, 0, "steady", "rob").shield, 0);
}

// Rule: a council writes a law into its people's book by vote and strikes it off the same way;
// a lone ruler decrees one at once, and none of their people but the ruler can.
#[test]
fn peoples_make_their_own_laws() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let law = |m: &str, text: &str| Action::Propose { motion: m.into(), building: 0, to: String::new(), coins: 0, faction: String::new(), why: "order".into(), rule: String::new(), wage: 0, law: text.into(), ask: 0, clauses: Clauses::default() };
    let council = w.factions.iter().find(|(_, f)| f.governance != "despot").map(|(k, _)| k.clone()).unwrap();
    let member = w.characters.values().find(|o| o.alive && o.faction == council).unwrap().id.clone();
    w.characters.get_mut(&member).unwrap().place = w.factions[&council].home.clone();
    begin(&mut w, &c, &member, law("law", "Thieves sit a month in the gaol."), "", &mut log).unwrap();
    let id = w.factions[&council].proposals[0].id;
    settle_motions(&mut w, &c, &council, &BTreeMap::from([(id, (5, 0))]), &mut log);
    assert_eq!(w.factions[&council].laws[0].text, "Thieves sit a month in the gaol.");
    w.characters.get_mut(&member).unwrap().activity = None;
    begin(&mut w, &c, &member, law("repeal", "1"), "", &mut log).unwrap();
    let id = w.factions[&council].proposals[0].id;
    settle_motions(&mut w, &c, &council, &BTreeMap::from([(id, (5, 0))]), &mut log);
    assert!(w.factions[&council].laws.is_empty());
    // Bug: repealing laws 2 and 3 at one meeting struck 2, then the law that had moved up to 3.
    let f = w.factions.get_mut(&council).unwrap();
    f.laws = ["A", "B", "C", "D"].map(|t| Law { text: t.into(), since: 0, ..Default::default() }).into();
    f.proposals = [2, 3].map(|n| Proposal { id: 900 + n as u64, by: member.clone(), motion: Motion::Repeal { law: n }, why: String::new(), tick: 0, ballots: BTreeMap::new() }).into();
    settle_motions(&mut w, &c, &council, &BTreeMap::from([(902, (5, 0)), (903, (5, 0))]), &mut log);
    assert_eq!(w.factions[&council].laws.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["A", "D"]);
    // Bug: a law could only be added, so the Wardens filled their book with six wordings of one gaol law.
    w.characters.get_mut(&member).unwrap().activity = None;
    begin(&mut w, &c, &member, law("law", "#2: Thieves sit a week."), "", &mut log).unwrap();
    let id = w.factions[&council].proposals[0].id;
    settle_motions(&mut w, &c, &council, &BTreeMap::from([(id, (5, 0))]), &mut log);
    assert_eq!(w.factions[&council].laws.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["A", "Thieves sit a week."]);
    w.factions.get_mut(&council).unwrap().laws.clear();
    let despot = w.factions.iter().find(|(_, f)| f.governance == "despot").map(|(k, _)| k.clone()).unwrap();
    let home = w.factions[&despot].home.clone();
    let ruler = w.characters.values().find(|o| o.alive && o.faction == despot && o.leader).unwrap().id.clone();
    let subject = w.characters.values().find(|o| o.alive && o.faction == despot && !o.leader).map(|o| o.id.clone());
    w.characters.get_mut(&ruler).unwrap().place = home.clone();
    begin(&mut w, &c, &ruler, law("law", "The dead serve the House."), "", &mut log).unwrap();
    assert_eq!(w.factions[&despot].laws.len(), 1);
    // Rule: a people writes its own creed, and its members are told it in place of content's.
    begin(&mut w, &c, &ruler, law("creed", "We keep the old roads."), "", &mut log).unwrap();
    assert!(crate::view::creed_line(&w, &c, &w.characters[&ruler], false).contains("We keep the old roads."));
    // Bug: no member proposed an aim by day (lab, Oct 26): the night's people_aim puts one forward,
    // one at a time (three near-alike ones passed together).
    let both: Vec<String> = w.characters.values().filter(|o| o.alive && o.faction == council).map(|o| o.id.clone()).take(2).collect();
    assert_eq!(both.len(), 2);
    for (who, t) in both.iter().zip(["treasure: a month of bread.", "treasure: bread for winter."]) {
        night_aim(&mut w, &c, who, &json!({"people_aim": t}), &mut log);
    }
    assert_eq!(w.factions[&council].proposals.iter().filter(|p| matches!(p.motion, Motion::Aim { .. })).count(), 1);
    // Rule: a people keeps AIMS aims; a new one past them drops the oldest, and #N rewrites aim N.
    for t in ["treasure: A", "treasure B", "treasure: C", "treasure: D", "#1 treasure: E"] {
        begin(&mut w, &c, &ruler, law("aim", t), "", &mut log).unwrap();
    }
    assert_eq!(w.factions[&despot].aims.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["E", "C", "D"]);
    // Bug: a free aim was never checked, and councils set chores no verb does (session 1833): it names a deed.
    assert!(begin(&mut w, &c, &ruler, law("aim", "Complete one voluntary recovery circuit."), "", &mut log).unwrap_err().contains("treasure"));
    // Bug: aims never went, w1's up to 980 days old (session 1349): past AIM_DAYS they lapse.
    w.tick += AIM_DAYS * 24 + 1;
    aims_fade(&mut w, &c, &mut log);
    assert!(w.factions[&despot].aims.is_empty());
    // Rule: trades with the named people count on the aim, and a deed done is kept for renown.
    let other = w.factions.keys().find(|k| **k != despot).unwrap().clone();
    begin(&mut w, &c, &ruler, law("aim", &format!("trade:{other} for salt")), "", &mut log).unwrap();
    for _ in 0..AIM_TRADES {
        w.aim_trade(&other, &despot);
    }
    let renown = w.renown(&despot, &c);
    aims_fade(&mut w, &c, &mut log);
    assert!(w.factions[&despot].aims.is_empty());
    assert_eq!(w.renown(&despot, &c), renown + AIM_GLORY);
    // Rule: an aim motion most folk voted yes on in their nights carries at dawn, not at the weekly council.
    let folk: Vec<String> = w.characters.values().filter(|o| o.alive && o.faction == council).map(|o| o.id.clone()).collect();
    let p = w.factions.get_mut(&council).unwrap().proposals.iter_mut().find(|p| matches!(p.motion, Motion::Aim { .. })).unwrap();
    p.ballots = folk.iter().map(|id| (id.clone(), true)).collect();
    aims_fade(&mut w, &c, &mut log);
    assert_eq!(w.factions[&council].aims.iter().map(|a| a.deed.as_str()).collect::<Vec<_>>(), ["treasure"]);
    if let Some(sub) = subject {
        w.characters.get_mut(&sub).unwrap().place = home;
        assert!(begin(&mut w, &c, &sub, law("law", "Free bread."), "", &mut log).is_err());
    }
}

// Bug: Mikey crafted "wooden_shield" 3 times, told only there is no such recipe (session 942).
#[test]
fn a_guessed_recipe_names_the_nearest() {
    let (w, c) = world();
    let why = craft_blocker(&w, &c, &w.characters["edda"], "wooden_shield").unwrap();
    assert!(why.contains("boss_shield makes"), "{why}");
    let why = craft_blocker(&w, &c, &w.characters["edda"], "flatbread").unwrap();
    assert!(why.contains("griddle_bread makes"), "{why}");
}

// Bug: Seraphine Vex's "mend_bell_hung_cutpurse_dummy" was told the mend of 70 broken things, 32k chars (session 1092).
#[test]
fn a_guessed_mend_names_only_the_broken_thing_asked() {
    let (mut w, c) = world();
    let e = w.characters.get_mut("edda").unwrap();
    e.inventory = Bag::from([("broken_cutpurse_dummy".to_string(), 1), ("broken_sword".to_string(), 1), ("broken_pickaxe".to_string(), 1)]);
    let why = craft_blocker(&w, &c, &w.characters["edda"], "mend_bell_hung_cutpurse_dummy").unwrap();
    assert!(why.contains("cutpurse's dummy takes") && !why.contains("sword"), "{why}");
}

// Rule: a drill at a training yard makes nothing and teaches its weapon as work teaches a trade
// (nobody's weapon passed 27 while their trades passed 50, sessions 484-488).
#[test]
fn a_drill_teaches_the_weapon() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let here = w.characters["edda"].place.clone();
    w.places.get_mut(&here).unwrap().buildings.push(Building { id: 996, kind: "training_yard".into(), ..Default::default() });
    let before = w.characters["edda"].skills.get("blades").copied().unwrap_or(0.0);
    let goods = w.characters["edda"].inventory.values().sum::<u32>();
    assert!(choices(&w, &c, "edda").iter().any(|x| x.label.starts_with("drill 2h") && x.label.contains("drill_blades")));
    begin(&mut w, &c, "edda", Action::Craft { recipe: "drill_blades".into(), times: 1 }, "", &mut log).unwrap();
    w.tick = w.characters["edda"].activity.as_ref().unwrap().ends;
    complete(&mut w, &c, "edda", &mut log);
    assert!(w.characters["edda"].skills["blades"] >= before + 2.0);
    assert_eq!(w.characters["edda"].inventory.values().sum::<u32>(), goods);
}

// Rule: the yard teaches to 60, the field past it (masters drilled ~140 times a session, 2000-2002).
#[test]
fn the_yard_teaches_only_to_sixty() {
    let (mut w, c) = world();
    let here = w.characters["edda"].place.clone();
    w.places.get_mut(&here).unwrap().buildings.push(Building { id: 996, kind: "training_yard".into(), ..Default::default() });
    let offered = |w: &World| choices(w, &c, "edda").iter().any(|x| x.label.contains("drill_blades"));
    w.characters.get_mut("edda").unwrap().skills.insert("blades".into(), 59.5 * 59.5);
    assert_eq!(skill_level(&w.characters["edda"], "blades"), 59);
    assert!(offered(&w));
    w.characters.get_mut("edda").unwrap().skills.insert("blades".into(), 61.5 * 61.5);
    assert!(!offered(&w));
    assert!(craft_blocker(&w, &c, &w.characters["edda"], "drill_blades").is_some_and(|e| e.contains("only in earnest")));
}

// Rule: the first at work learns with the crew that joins them (the view says "all of you"),
// and beside a far better hand one learns twice as much (Sherlock drilled alone, Day 2614).
#[test]
fn a_crew_teaches_the_first_too_and_a_master_twice() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let here = w.characters["edda"].place.clone();
    w.places.get_mut(&here).unwrap().buildings.push(Building { id: 996, kind: "training_yard".into(), ..Default::default() });
    w.characters.get_mut("aldric").unwrap().place = here;
    w.characters.get_mut("edda").unwrap().skills.insert("blades".into(), 4.0);
    w.characters.get_mut("aldric").unwrap().skills.insert("blades".into(), 400.0);
    let drill = Action::Craft { recipe: "drill_blades".into(), times: 1 };
    begin(&mut w, &c, "edda", drill.clone(), "", &mut log).unwrap();
    begin(&mut w, &c, "aldric", drill, "", &mut log).unwrap();
    let (e, a) = (w.characters["edda"].activity.as_ref().unwrap(), w.characters["aldric"].activity.as_ref().unwrap());
    assert!(e.crew && e.mentor && a.crew && !a.mentor);
    // Company does not cut a drill short: its hours are the practice.
    assert_eq!(e.ends - e.started, 2);
    w.tick = e.ends;
    complete(&mut w, &c, "edda", &mut log);
    assert!((w.characters["edda"].skills["blades"] - (4.0 + 2.0 * CREW * 2.0)).abs() < 0.01);
}

// Bug: Grist crafted "dressed_ashlar" 9 times and was told it is goods, not a recipe (sessions 545-555).
#[test]
fn crafting_goods_by_name_crafts_what_makes_them() {
    let (mut w, c) = world();
    let mut log = Log::default();
    bag_add(&mut w.characters.get_mut("edda").unwrap().inventory, "beeswax", 1);
    begin(&mut w, &c, "edda", Action::Craft { recipe: "wax_candle".into(), times: 1 }, "", &mut log).unwrap();
    assert!(matches!(&w.characters["edda"].activity.as_ref().unwrap().action, Action::Craft { recipe, .. } if recipe == "dip_candles"));
    // Bennet crafted "brew_healing_salve", a deed and the goods' name, six times (session 852).
    let (mut w, c) = world();
    bag_add(&mut w.characters.get_mut("edda").unwrap().inventory, "beeswax", 1);
    begin(&mut w, &c, "edda", Action::Craft { recipe: "pour_wax_candle".into(), times: 1 }, "", &mut log).unwrap();
    assert!(matches!(&w.characters["edda"].activity.as_ref().unwrap().action, Action::Craft { recipe, .. } if recipe == "dip_candles"));
}

// Rule: a cutpurse's dummy carried serves thieves' drills and wears with them, so it is
// spent like the yard's arrows (Seraphine asked twice to drill with no mark, session 742).
#[test]
fn a_cutpurse_dummy_serves_drills_and_wears() {
    let (mut w, mut c) = world();
    let mut log = Log::default();
    c.items.get_mut("cutpurse_dummy").unwrap().wear = 1.0;
    assert!(craft_blocker(&w, &c, &w.characters["edda"], "drill_stealth").is_some_and(|e| e.contains("rig_cutpurse_dummy")));
    bag_add(&mut w.characters.get_mut("edda").unwrap().inventory, "cutpurse_dummy", 1);
    begin(&mut w, &c, "edda", Action::Craft { recipe: "drill_stealth".into(), times: 1 }, "", &mut log).unwrap();
    assert_eq!(w.characters["edda"].inventory.get("cutpurse_dummy").copied().unwrap_or(0), 0);
    // Bug: thieves carrying only broken dummies drilled "with the dummy I carry" 21 times (sessions 1075-1077).
    bag_add(&mut w.characters.get_mut("edda").unwrap().inventory, "broken_cutpurse_dummy", 1);
    assert!(craft_blocker(&w, &c, &w.characters["edda"], "drill_stealth").is_some_and(|e| e.contains("broken bell-hung cutpurse's dummy serve for none")));
    // Bug: the Brotherhood passed one dummy hand to hand to drill beside its carrier, 24 fails (session 1170).
    let e = w.characters["edda"].clone();
    let mate = w.characters.values().find(|m| m.id != e.id && m.faction == e.faction).unwrap().id.clone();
    let m = w.characters.get_mut(&mate).unwrap();
    m.place = e.place.clone();
    bag_add(&mut m.inventory, "cutpurse_dummy", 1);
    assert!(craft_blocker(&w, &c, &w.characters["edda"], "drill_stealth").is_none());
    // Bug: beside Seraphine's whole dummy, four thieves asked their bare store for one 7 times (session 1173).
    let take = Action::Withdraw { items: Bag::from([("cutpurse_dummy".to_string(), 1)]) };
    let name = w.characters[&mate].name.clone();
    assert!(begin(&mut w, &c, "edda", take, "", &mut log).is_err_and(|e| e.contains(&format!("{name} carries a whole"))));
    begin(&mut w, &c, "edda", Action::Craft { recipe: "drill_stealth".into(), times: 1 }, "", &mut log).unwrap();
    assert_eq!(w.characters[&mate].inventory.get("cutpurse_dummy").copied().unwrap_or(0), 0);
}

// Bug: a broken kit's note named where to get what mending it takes, that named who makes it and
// what to practise, that asked again of each recipe needing the kit, until the stack overflowed (session 1266).
#[test]
fn a_broken_kit_note_does_not_ask_itself_round() {
    let (mut w, mut c) = world();
    c.recipes.get_mut("string_tell_bells").unwrap().station = Some("dummy".into());
    let e = w.characters.get_mut("edda").unwrap();
    e.skills.remove("investigation");
    bag_add(&mut e.inventory, "broken_cutpurse_dummy", 1);
    assert!(craft_blocker(&w, &c, &w.characters["edda"], "drill_stealth").is_some_and(|e| e.contains("serve for none")));
}

// Bug: Jaquki dipped candles and melted them back to beeswax 23 times in session 588.
#[test]
fn what_was_made_today_is_not_unmade() {
    let (mut w, mut c) = world();
    // The candle-end melt is folded into dip_candles (session 1552); the rule holds for any inverse.
    let mut melt = c.recipes["dip_candles"].clone();
    std::mem::swap(&mut melt.inputs, &mut melt.outputs);
    c.recipes.insert("melt_candle_ends".into(), melt);
    let e = w.characters.get_mut("edda").unwrap();
    bag_add(&mut e.inventory, "candle", 4);
    assert!(craft_blocker(&w, &c, &w.characters["edda"], "melt_candle_ends").is_none());
    let e = w.characters.get_mut("edda").unwrap();
    e.thoughts.push_back(Thought { tick: w.tick, action: "craft another recipe by its id {\"recipe\":\"dip_candles\"}".into(), why: String::new(), failed: None });
    assert!(craft_blocker(&w, &c, &w.characters["edda"], "melt_candle_ends").is_some_and(|e| e.contains("dip_candles")));
    assert!(craft_blocker(&w, &c, &w.characters["edda"], "dip_candles").is_none());
}

// Rule: what lies on the ground and what stalls sell is known by going there or being told, as it was then; every
// pile in the valley stood in everyone's travel line after the ruins of session 484.
#[test]
fn the_ground_and_stalls_are_known_by_going_there() {
    let (mut w, c) = world();
    let (a, b) = ("edda", "wren");
    let far = w.places.keys().find(|p| **p != w.characters[a].place && **p != w.characters[b].place).unwrap().clone();
    bag_add(&mut w.places.get_mut(&far).unwrap().ground, "plank", 300);
    // So are the stalls there: Hesk's bread was named at its price in every prompt in the valley.
    let seller = w.characters.keys().find(|k| *k != a && *k != b).unwrap().clone();
    w.stalls.insert(seller, Stall { place: far.clone(), name: "Bread".into(), goods: Bag::from([("bread".into(), 5)]), prices: Bag::from([("bread".into(), 4)]), till: 0 });
    let knows = |w: &World, who: &str| crate::view::sources(w, &c, &w.characters[who], "plank").iter().any(|s| s.starts_with("pick up from the ground"))
        && crate::view::sources(w, &c, &w.characters[who], "bread").iter().any(|s| s.starts_with("buy at Bread"));
    w.look();
    assert!(!knows(&w, a));
    assert!(!choices(&w, &c, a).iter().any(|x| x.label.contains("plank") && x.label.contains(&w.places[&far].name)));
    w.characters.get_mut(a).unwrap().place = far.clone();
    w.look();
    assert!(knows(&w, a));
    // Gone from where it lay, it is still remembered as it was; told, the other knows it too.
    w.places.get_mut(&far).unwrap().ground.clear();
    w.characters.get_mut(a).unwrap().place = w.characters[b].place.clone();
    w.look();
    assert!(knows(&w, a) && !knows(&w, b));
    let s = w.characters[a].seen[&far].clone();
    w.learn(b, &far, &s);
    assert!(knows(&w, b));
}

// Bug: Jaquki, the Crimson Pact's only living member while Archeon lay dead, could not spend
// its 24,866 coins on Archeon's raising: the treasury waited for a council of one.
#[test]
fn a_council_of_one_decides_alone() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let council = w.factions.iter().find(|(_, f)| f.governance != "despot").map(|(k, _)| k.clone()).unwrap();
    let ids: Vec<String> = w.characters.values().filter(|o| o.alive && o.faction == council).map(|o| o.id.clone()).collect();
    let (last, others) = ids.split_first().unwrap();
    for o in others {
        w.characters.get_mut(o).unwrap().alive = false;
    }
    w.characters.get_mut(last).unwrap().place = w.factions[&council].home.clone();
    w.factions.get_mut(&council).unwrap().treasury = 500;
    assert!(w.rules(&w.characters[last]));
    let pay = Action::Propose { motion: "pay".into(), building: 0, to: last.clone(), coins: 100, faction: String::new(), why: "a raising".into(), rule: String::new(), wage: 0, law: String::new(), ask: 0, clauses: Clauses::default() };
    begin(&mut w, &c, last, pay, "", &mut log).unwrap();
    assert_eq!(w.factions[&council].treasury, 400);
    assert!(w.factions[&council].proposals.is_empty());
    w.characters.get_mut(last).unwrap().activity = None;
    begin(&mut w, &c, last, Action::Withdraw { items: BTreeMap::from([(COINS.to_string(), 50)]) }, "", &mut log).unwrap();
    assert_eq!(w.factions[&council].treasury, 350);
    // Bug: Tilda put the palisade's planks to a vote as pay to "100" five times (session 483):
    // a pay to a construction's number fills its purse.
    let home = w.factions[&council].home.clone();
    w.places.get_mut(&home).unwrap().sites.push(Site { id: 901, kind: "palisade".into(), faction: Some(council.clone()), started_by: last.clone(), work_done: 0.0, work_needed: 60.0, upgrade: None, owner: None, needed: Bag::new(), materials: 0, hands: vec![], purse: 0, cost: Bag::new() });
    w.characters.get_mut(last).unwrap().activity = None;
    let choice = Choice { label: String::new(), template: json!({"verb":"propose","motion":"pay"}), args: "to, coins" };
    let pay = normalize(&w, &c, resolve(&choice, &json!({"to": 901, "coins": 50})).unwrap());
    begin(&mut w, &c, last, pay, "", &mut log).unwrap();
    assert_eq!((w.factions[&council].treasury, w.places[&home].sites.iter().find(|s| s.id == 901).unwrap().purse), (300, 50));
    // Bug: Merrit named his hearth as building, "#28973", with no to, four times (session 597).
    w.characters.get_mut(last).unwrap().activity = None;
    let pay = normalize(&w, &c, resolve(&choice, &json!({"building": "#901", "coins": 50})).unwrap());
    begin(&mut w, &c, last, pay, "", &mut log).unwrap();
    assert_eq!(w.places[&home].sites.iter().find(|s| s.id == 901).unwrap().purse, 100);
    // Bug: Beard's sell motion for two traps, {"building":"spring_trap"}, failed thrice as "expected u64" (session 1269).
    let Err(e) = resolve(&choice, &json!({"motion": "sell", "building": "spring_trap", "to": "beard", "coins": 40})) else { panic!() };
    assert!(e.contains("propose pay"), "{e}");
    // Bug: bounty motions nested under the label's "and what it takes", or named "target", failed as
    // "name whom" 6 times (session 1302).
    let Ok(Action::Propose { to, coins, .. }) = resolve(&choice, &json!({"motion": "bounty", "and": {"what": {"coins": 1000, "to": "rufus_"}}})) else { panic!() };
    assert_eq!((to.as_str(), coins), ("rufus_", 1000));
    let Ok(Action::Propose { to, .. }) = resolve(&choice, &json!({"motion": "bounty", "and": {"coins": 1000, "target": "rufus_"}})) else { panic!() };
    assert_eq!(to, "rufus_");
    // Bug: a peace motion's clauses sent as a sentence, a list or keys no clause has failed or
    // stood with its terms dropped (Alban, session 1305); they are its words now.
    for clauses in [json!("Crossroads goes back."), json!([{"type": "return", "land": "Crossroads"}, {"tribute": 0}]), json!({"return": "Crossroads goes back.", "tribute": 5})] {
        let Ok(Action::Propose { clauses: cl, .. }) = resolve(&choice, &json!({"motion": "peace", "faction": "x", "clauses": clauses})) else { panic!() };
        assert!(cl.terms.contains("Crossroads"), "{cl:?}");
    }
    let Ok(Action::Propose { clauses: cl, .. }) = resolve(&choice, &json!({"motion": "peace", "clauses": {"return": "Crossroads", "tribute": 5}})) else { panic!() };
    assert_eq!((cl.tribute, cl.terms.as_str()), (5, "return: Crossroads"));
    // Bug: a purse given with no coins in hand wrapped the giver's to four billion (review of Oct 23).
    w.characters.get_mut(last).unwrap().activity = None;
    w.characters.get_mut(last).unwrap().coins = 0;
    assert!(begin(&mut w, &c, last, Action::Give { to: "#901".into(), items: Bag::from([(COINS.to_string(), 100)]) }, "", &mut log).is_err());
    assert_eq!(w.characters[last].coins, 0);
    // Abandoned, its purse goes back to the treasury.
    begin(&mut w, &c, last, Action::Demolish { building: 901 }, "", &mut log).unwrap();
    assert_eq!(w.factions[&council].treasury, 350);
    // With another back among the living, the council votes again.
    if let Some(o) = others.first() {
        w.characters.get_mut(o).unwrap().alive = true;
        assert!(!w.rules(&w.characters[last]));
    }
}

#[test]
fn a_misspelt_id_finds_the_one_person_closest() {
    // Viihdyttäjä Aki's "viihdyttj" came back as "viihddyttj" and failed 5 times in session 300.
    let (w, _) = world();
    assert_eq!(find_char(&w, "eddda"), "edda");
    assert_eq!(find_char(&w, "brannn"), "brann");
    assert_eq!(find_char(&w, "zzzzzz"), "zzzzzz");
}

// Bug: Aki failed weave_linen 8 times through a recipe list that changed by the hour (session 387).
#[test]
fn a_craft_is_counted_by_its_recipe() {
    assert_eq!(craft_key("craft something else here: bind_thatch, boil_glue {\"recipe\":\"weave_linen\",\"times\":1}").as_deref(), Some("craft weave_linen"));
    assert_eq!(craft_key("craft something else here: boil_glue, cut_shuttle {\"recipe\":\"weave_linen\",\"times\":2}").as_deref(), Some("craft weave_linen"));
    assert_eq!(craft_key("craft weave_linen: 3 flax, 1 water -> 2 linen (2h each, max 1) {\"times\":1}").as_deref(), Some("craft weave_linen"));
    assert_eq!(craft_key("gather flax from a field (9 left) {}"), None);
}

// Rule: asked to move more than one has, one moves what one has; with none of it, it still fails.
#[test]
fn too_many_moves_what_there_is() {
    let (w, _) = world();
    let mut c = w.characters["edda"].clone();
    c.inventory = Bag::from([("wheat".to_string(), 10)]);
    let Action::Deposit { items } = fit(&w, &c, Action::Deposit { items: Bag::from([("wheat".to_string(), 37)]) }) else { panic!() };
    assert_eq!(items, Bag::from([("wheat".to_string(), 10)]));
    let Action::Deposit { items } = fit(&w, &c, Action::Deposit { items: Bag::from([("stone".to_string(), 5)]) }) else { panic!() };
    assert_eq!(items, Bag::from([("stone".to_string(), 5)]));
}

// Bug: gifts "to bloodbriar" and "to stockpile" failed as no one by that name (sessions 1010-1023).
#[test]
fn a_gift_to_ones_home_or_store_is_stored() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions[&w.characters["edda"].faction].home.clone();
    let fid = w.characters["edda"].faction.clone();
    for to in [home.clone(), "common_store".to_string()] {
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.place, edda.activity, edda.inventory) = (home.clone(), None, Bag::from([("wheat".to_string(), 2)]));
        let before = w.factions[&fid].stockpile.get("wheat").copied().unwrap_or(0);
        begin(&mut w, &c, "edda", Action::Give { to, items: Bag::from([("wheat".to_string(), 2)]) }, "", &mut log).unwrap();
        assert_eq!(w.factions[&fid].stockpile.get("wheat").copied().unwrap_or(0), before + 2);
    }
}

// Rule: a use of someone's building pays its owner the fee, and one they keep for themselves is shut to others.
#[test]
fn an_owner_charges_for_and_keeps_their_building() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let brann = w.characters["brann"].clone();
    let inn = Building { id: 998, kind: "inn".into(), faction: Some(brann.faction.clone()), owner: Some("brann".into()), fee: 5, ..Default::default() };
    w.places.get_mut("ashford").unwrap().buildings.push(inn);
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.place, edda.coins, edda.faction) = ("ashford".into(), 100, brann.faction.clone());
    edda.inventory.insert("bread".into(), 2);
    w.factions.get_mut(&brann.faction).unwrap().treasury = 1000;
    let before = w.characters["brann"].coins;
    begin(&mut w, &c, "edda", Action::Craft { recipe: "hire_sellsword".into(), times: 1 }, "", &mut log).unwrap();
    assert_eq!((w.characters["edda"].coins, w.characters["brann"].coins), (15, before + 5));
    w.places.get_mut("ashford").unwrap().buildings.iter_mut().find(|b| b.id == 998).unwrap().rule = "owner".into();
    assert!(craft_blocker(&w, &c, &w.characters["edda"], "hire_sellsword").is_some_and(|e| e.contains("Brann")));
}

// Rule: minions told to mend repair their people's most worn building at home from the stockpile.
#[test]
fn minions_mend_worn_buildings_at_home() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let f = w.characters["edda"].faction.clone();
    let home = w.factions[&f].home.clone();
    w.places.get_mut(&home).unwrap().buildings.push(Building { id: 998, kind: "inn".into(), faction: Some(f.clone()), condition: 0.0, ..Default::default() });
    for b in w.places.get_mut(&home).unwrap().buildings.iter_mut().filter(|b| b.id != 998) {
        b.condition = 100.0;
    }
    w.factions.get_mut(&f).unwrap().stockpile = Bag::from([("plank".to_string(), 500), ("stone".to_string(), 500)]);
    w.creatures.push(Creature { order: Order::Mend, ..Creature::new(9001, "skeleton", Some(&f), &home) });
    crate::creatures::step(&mut w, &c, &mut log);
    assert!(w.places[&home].buildings.iter().find(|b| b.id == 998).unwrap().condition > 0.0);
    // Bug: Nagash's knights idled for want of 2 stone, 30 mend orders in a day (session 780).
    // Rule: minions short of mending stuff go and gather it.
    w.places.get_mut(&home).unwrap().buildings.iter_mut().find(|b| b.id == 998).unwrap().condition = 0.0;
    w.factions.get_mut(&f).unwrap().stockpile = Bag::from([("plank".to_string(), 50)]);
    w.creatures.iter_mut().find(|m| m.id == 9001).unwrap().order = Order::Mend;
    w.tick += 1;
    crate::creatures::step(&mut w, &c, &mut log);
    assert!(matches!(&w.creatures.iter().find(|m| m.id == 9001).unwrap().order, Order::Gather { item, .. } if item == "stone"));
    // Bug: the Pact's minions fetched bones for the mending, then idled, and Handyman's mend orders
    // called them home each hour (session 1362). Rule: a mend order stands for them, and once
    // the store has it they mend.
    let before = w.creatures.iter().find(|m| m.id == 9001).unwrap().order.clone();
    let _ = command(&mut w, &c, "edda", "mend".into(), String::new(), String::new(), 0, String::new(), &mut log);
    assert_eq!(w.creatures.iter().find(|m| m.id == 9001).unwrap().order, before);
    w.factions.get_mut(&f).unwrap().stockpile.insert("stone".into(), 500);
    w.tick += 1;
    crate::creatures::step(&mut w, &c, &mut log);
    assert_eq!(w.creatures.iter().find(|m| m.id == 9001).unwrap().order, Order::Mend);
}

// Bug: Nagash's skeletons dug Grey Quarry's spent stone for days (session 682). Rule: minions
// at a dry source go on to the nearest place that holds some.
#[test]
fn minions_leave_a_dry_source_for_the_nearest_with_some() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let f = w.characters["edda"].faction.clone();
    w.places.get_mut("quarry").unwrap().resources.iter_mut().filter(|r| r.def.item == "stone").for_each(|r| r.def.stock = 0.0);
    w.creatures.push(Creature { order: Order::Gather { place: "quarry".into(), item: "stone".into(), mend: false }, ..Creature::new(9002, "skeleton", Some(&f), "quarry") });
    crate::creatures::step(&mut w, &c, &mut log);
    let m = w.creatures.iter().find(|m| m.id == 9002).unwrap();
    assert!(matches!(&m.order, Order::Gather { place, .. } if place != "quarry" && w.places[place].resources.iter().any(|r| r.def.item == "stone" && r.def.stock >= 10.0)));
    // Bug (w1, session 1671): the Brotherhood set stone -1, yet its quarrymen went on from pit to pit.
    w.factions.get_mut(&f).unwrap().produce.insert("stone".into(), -1);
    w.creatures.push(Creature { order: Order::Gather { place: "quarry".into(), item: "stone".into(), mend: false }, ..Creature::new(9003, "skeleton", Some(&f), "quarry") });
    crate::creatures::step(&mut w, &c, &mut log);
    assert!(!matches!(&w.creatures.iter().find(|m| m.id == 9003).unwrap().order, Order::Gather { item, .. } if item == "stone"));
}

// Bug (w1, Nov 18 2026): the Brotherhood marked ten goods more and its hands went on gathering salt
// and belladonna. Rule: a produce mark sorts the hands again at once; hold stops them at its count.
#[test]
fn a_produce_mark_resets_hands_and_hold_stops_them() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let f = w.characters["edda"].faction.clone();
    w.creatures.push(Creature { order: Order::Gather { place: "quarry".into(), item: "stone".into(), mend: false }, ..Creature::new(9004, "skeleton", Some(&f), "quarry") });
    crate::economy::lever(&mut w, &c, &f, "produce", "wood=more", &mut log).unwrap();
    assert!(matches!(w.creatures.iter().find(|m| m.id == 9004).unwrap().order, Order::Idle));
    w.factions.get_mut(&f).unwrap().stockpile.insert("stone".into(), 50);
    crate::economy::lever(&mut w, &c, &f, "produce", "stone=hold", &mut log).unwrap();
    assert_eq!(w.factions[&f].hold.get("stone"), Some(&50));
    assert!(crate::creatures::no_room(&w, &c, &f, "stone"));
    crate::economy::lever(&mut w, &c, &f, "produce", "stone=normal", &mut log).unwrap();
    assert!(w.factions[&f].hold.is_empty());
}

// Bug (w1, sessions 1683-1712): seven hands after berries emptied each bush in an hour and went on
// together 176 times; eight after wood circled three woods, the store holding 241. Rule: a spent
// source with 30 in store sends them to other work; with less, the herd splits over the sources;
// a master sends at most half the people's hands after a good its voice does not mark more.
#[test]
fn a_herd_of_hands_splits_and_masters_send_half() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let f = w.characters["edda"].faction.clone();
    w.creatures.retain(|m| m.faction.as_deref() != Some(&f));
    w.places.get_mut("quarry").unwrap().resources.iter_mut().filter(|r| r.def.item == "stone").for_each(|r| r.def.stock = 0.0);
    w.factions.get_mut(&f).unwrap().stockpile.insert("stone".into(), 40);
    w.creatures.push(Creature { order: Order::Gather { place: "quarry".into(), item: "stone".into(), mend: false }, ..Creature::new(9020, "skeleton", Some(&f), "quarry") });
    crate::creatures::step(&mut w, &c, &mut log);
    assert!(!matches!(&w.creatures.iter().find(|m| m.id == 9020).unwrap().order, Order::Gather { place, item, .. } if item == "stone" && place != "quarry"), "40 in store: no chase");
    w.factions.get_mut(&f).unwrap().stockpile.insert("stone".into(), 0);
    let near: Vec<String> = w.places.iter().filter(|(p, pl)| *p != "quarry" && pl.resources.iter().any(|r| r.def.item == "stone" && r.building.is_none())).map(|(p, _)| p.clone()).collect();
    assert!(!near.is_empty());
    for p in &near {
        w.places.get_mut(p).unwrap().resources.iter_mut().filter(|r| r.def.item == "stone").for_each(|r| r.def.stock = 10.0);
    }
    w.creatures.retain(|m| m.id != 9020);
    for id in 9021..9023 {
        w.creatures.push(Creature { order: Order::Gather { place: "quarry".into(), item: "stone".into(), mend: false }, ..Creature::new(id, "skeleton", Some(&f), "quarry") });
    }
    crate::creatures::step(&mut w, &c, &mut log);
    let to: Vec<String> = w.creatures.iter().filter(|m| m.id >= 9021).filter_map(|m| match &m.order { Order::Gather { place, .. } if place != "quarry" => Some(place.clone()), _ => None }).collect();
    assert!(to.len() < 2 || to[0] != to[1], "the herd splits: {to:?}");
    w.creatures.retain(|m| m.faction.as_deref() != Some(&f));
    for id in 9030..9034 {
        w.creatures.push(Creature { owner: Some("edda".into()), ..Creature::new(id, "skeleton", Some(&f), "quarry") });
    }
    w.places.get_mut("quarry").unwrap().resources.iter_mut().filter(|r| r.def.item == "stone").for_each(|r| r.def.stock = 100.0);
    w.characters.get_mut("edda").unwrap().place = "quarry".into();
    let sent = |w: &World| w.creatures.iter().filter(|m| matches!(&m.order, Order::Gather { item, .. } if item == "stone")).count();
    let a = Action::Command { order: "gather".into(), place: "quarry".into(), item: "stone".into(), count: 0, kind: String::new() };
    let _ = begin(&mut w, &c, "edda", a.clone(), "", &mut log);
    assert_eq!(sent(&w), 2, "half of four");
    // Bug (session 2080): Bennet's one stone hand of two, moved to stone nearer home, was refused 4 times.
    let hours = w.distances(&w.factions[&f].home, "edda");
    let p = near.iter().min_by_key(|p| hours.get(*p).copied().unwrap_or(u64::MAX)).unwrap().clone();
    let b = Action::Command { order: "gather".into(), place: p.clone(), item: "stone".into(), count: 0, kind: String::new() };
    begin(&mut w, &c, "edda", b, "", &mut log).unwrap();
    assert_eq!(w.creatures.iter().filter(|m| matches!(&m.order, Order::Gather { place, .. } if *place == p)).count(), 2, "the half moves, none more");
    assert_eq!(sent(&w), 2);
    // Bug (the bug hunt, Nov 20 2026): Ashford's eight sellswords were refused every gather as
    // "0 of your people's 0 hands": sellswords are no hands and are not held back.
    w.creatures.retain(|m| m.faction.as_deref() != Some(&f));
    for id in 9040..9043 {
        w.creatures.push(Creature { owner: Some("edda".into()), ..Creature::new(id, "sellsword", Some(&f), "quarry") });
    }
    begin(&mut w, &c, "edda", a, "", &mut log).unwrap();
    assert_eq!(sent(&w), 3, "every sellsword goes");
}

// Bug (w1, Nov 18 2026): hands set free at once all went after the same good, the store not
// changing till the first came back. Rule: each good marked more gets a hand before any gets two.
#[test]
fn idle_hands_spread_over_the_goods_marked_more() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let f = w.characters["edda"].faction.clone();
    let home = w.factions[&f].home.clone();
    w.creatures.retain(|m| m.faction.as_deref() != Some(&f));
    let goods: Vec<String> = w.places.values().flat_map(|p| p.resources.iter()).filter(|r| r.building.is_none() && r.def.stock >= 10.0 && c.items.contains_key(&r.def.item) && w.creature_kinds["skeleton"].can_gather(&r.def.skill)).map(|r| r.def.item.clone()).collect::<BTreeSet<_>>().into_iter().take(2).collect();
    assert_eq!(goods.len(), 2);
    for g in &goods {
        w.factions.get_mut(&f).unwrap().produce.insert(g.clone(), 1);
    }
    w.creatures.push(Creature::new(9010, "skeleton", Some(&f), &home));
    w.creatures.push(Creature::new(9011, "skeleton", Some(&f), &home));
    crate::creatures::step(&mut w, &c, &mut log);
    let on: BTreeSet<String> = w.creatures.iter().filter(|m| m.id >= 9010).filter_map(|m| match &m.order { Order::Gather { item, .. } => Some(item.clone()), _ => None }).collect();
    assert_eq!(on.len(), 2, "one hand on each: {on:?}");
}

// Rule (regions, Nov 8 2026): the engine sets a people's idle labourers to work its production
// buildings, a mine before the bare seam, two hands a level; soldiers stay idle. In w1 five of
// nine quarrymen and hired hands stood idle at home.
#[test]
fn idle_labourers_go_to_work_their_peoples_mine() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let f = w.characters["edda"].faction.clone();
    let home = w.factions[&f].home.clone();
    let mut def = c.buildings["iron_mine"].resource.clone().unwrap();
    def.stock = 30.0;
    let q = w.places.get_mut("quarry").unwrap();
    q.buildings.push(Building { id: 995, kind: "iron_mine".into(), faction: Some(f.clone()), level: 1, ..Default::default() });
    q.resources.push(Resource { def, building: Some(995), found: false, used: 0, sown: 0 });
    for id in [9101, 9102, 9103] {
        w.creatures.push(Creature::new(id, "quarryman", Some(&f), &home));
    }
    w.creatures.push(Creature::new(9104, "sellsword", Some(&f), &home));
    crate::creatures::step(&mut w, &c, &mut log);
    let at_mine = |w: &World, id| matches!(&w.creatures.iter().find(|m| m.id == id).unwrap().order, Order::Gather { place, item, .. } if place == "quarry" && item == "iron_ore");
    assert_eq!([9101, 9102, 9103].iter().filter(|id| at_mine(&w, **id)).count(), crate::creatures::JOBS);
    assert!(matches!(w.creatures.iter().find(|m| m.id == 9104).unwrap().order, Order::Idle));
    // At the mine they dig the mine's face, not the seam by hand.
    let m = w.creatures.iter_mut().find(|m| m.id == 9101).unwrap();
    (m.place, m.heading, m.busy_until) = ("quarry".into(), None, 0);
    for _ in 0..10 {
        w.tick += 1;
        crate::creatures::step(&mut w, &c, &mut log);
    }
    assert!(w.places["quarry"].resources.iter().find(|r| r.building == Some(995)).unwrap().def.stock < 30.0);
}

// Rule (the user, Nov 15 2026): a people half again as mighty as the next is feared, and each dawn
// the others warm to one another; folk at their own home stand half again in a raid.
#[test]
fn the_mightiest_is_feared_and_the_others_warm_to_each_other() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let top = w.characters["edda"].faction.clone();
    let other = w.factions.keys().find(|f| **f != top && crate::wyrm::of_people(&w, f).is_none()).unwrap().clone();
    let mut third = w.factions[&other].clone();
    third.name = "Third Folk".into();
    w.factions.insert("third".into(), third);
    for f in [top.clone(), other.clone()] {
        let h = w.factions[&f].home.clone();
        w.markets.insert(h, crate::state::Market { stock: Default::default(), purse: 0 });
    }
    for m in w.characters.values_mut().filter(|m| m.faction == top) {
        m.inventory.insert("iron_mail".into(), 1);
    }
    for i in 0..30 {
        w.creatures.push(Creature { order: crate::state::Order::Guard, ..Creature::new(9500 + i, "man_at_arms", Some(&top), &w.factions[&top].home.clone()) });
    }
    assert_eq!(crate::war::dominant(&w, &c).map(|d| d.0), Some(top.clone()), "{:?}", w.factions.keys().map(|f| (f, crate::war::power(&w, &c, f))).collect::<Vec<_>>());
    let rest: Vec<String> = w.factions.keys().filter(|f| **f != top && w.markets.contains_key(&w.factions[*f].home)).cloned().collect();
    let (a, b) = (&rest[0], &rest[1]);
    let before = w.relation(a, b);
    w.tick = w.tick / 24 * 24 + 24;
    crate::war::dawn(&mut w, &c, &mut log);
    assert!(w.relation(a, b) > before);
    assert!(crate::war::balance_line(&w, &c, a).contains("mightiest"));
}

// Rule (grand strategy, Nov 10 2026): a war is counted and ends: at 100 the leader takes the land it
// claims (else its store's 10 dearest goods and a quarter of its treasury; the loser keeps a claim to what it lost), and a war
// nobody leads ends when both are spent.
#[test]
fn a_war_is_counted_and_ends_on_the_leaders_terms_or_spent() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let a = w.characters["edda"].faction.clone();
    let b = w.factions.keys().find(|f| **f != a).unwrap().clone();
    w.war(&a, &b);
    crate::war::dawn(&mut w, &c, &mut log);
    // A place of theirs held counts; with the foes slain it passes 100.
    let p = w.places.get_mut("quarry").unwrap();
    (p.owner, p.occupier) = (Some(b.clone()), Some(a.clone()));
    w.claims.insert("quarry".into(), a.clone());
    for _ in 0..9 {
        crate::war::points(&mut w, &a, &b, crate::war::SLAIN);
    }
    assert_eq!(crate::war::standing(&w, &a, &b).unwrap().0, 105);
    assert_eq!(crate::war::standing(&w, &b, &a).unwrap().0, -105);
    w.tick += 24;
    crate::war::dawn(&mut w, &c, &mut log);
    assert!(!w.is_hostile(&a, &b), "the war ends");
    assert_eq!((w.places["quarry"].owner.clone(), w.places["quarry"].occupier.clone()), (Some(a.clone()), None), "the place claimed is the winner's");
    assert_eq!(w.claims.get("quarry"), Some(&b), "and the loser keeps a claim to it");
    w.claims.clear();
    // No claim: a quarter of the loser's treasury and its store's 10 dearest goods (session 1586:
    // the Pact's treasury held 6 coins, so a won war took 1 while its store held the Staff of Power).
    w.factions.get_mut(&a).unwrap().truces.clear();
    w.factions.get_mut(&b).unwrap().truces.clear();
    w.war(&a, &b);
    (w.factions.get_mut(&a).unwrap().treasury, w.factions.get_mut(&b).unwrap().treasury) = (400, 0);
    let dear = c.items.iter().max_by_key(|(_, d)| d.value).unwrap().0.clone();
    let store = &mut w.factions.get_mut(&a).unwrap().stockpile;
    store.clear();
    store.extend([(dear.clone(), 1), ("wood".to_string(), 30)]);
    for _ in 0..10 {
        crate::war::points(&mut w, &b, &a, crate::war::SLAIN);
    }
    assert!(crate::war::line(&w, &c, &b, false).unwrap().contains(&c.item_name(&dear)), "the night sees the prize");
    crate::war::dawn(&mut w, &c, &mut log);
    assert_eq!((w.factions[&a].treasury, w.factions[&b].treasury), (300, 100));
    assert_eq!((w.factions[&b].stockpile.get(&dear).copied(), w.factions[&a].stockpile.get("wood").copied()), (Some(1), Some(21)), "the dearest first, ten in all");
    // Nobody leading, both spent: it ends with no winner.
    w.factions.get_mut(&a).unwrap().truces.clear();
    w.factions.get_mut(&b).unwrap().truces.clear();
    w.war(&a, &b);
    for _ in 0..crate::war::SPENT - 1 {
        w.tick += 24;
        crate::war::dawn(&mut w, &c, &mut log);
    }
    assert!(w.is_hostile(&a, &b));
    w.tick += 24;
    crate::war::dawn(&mut w, &c, &mut log);
    assert!(!w.is_hostile(&a, &b), "a spent war ends");
}

// Bug (Nov 11 2026): markets opened once, so the Marevanti League, come a day later, never had
// one, nor a wagon. A people's home without a market gets one, from the caravan's purse.
#[test]
fn a_people_come_late_gets_a_market() {
    let (mut w, _c) = world();
    let mut log = Log::default();
    crate::economy::open_markets(&mut w, &mut log);
    let home = w.factions[&w.characters["edda"].faction].home.clone();
    w.markets.remove(&home);
    crate::economy::open_markets(&mut w, &mut log);
    assert!(w.markets.contains_key(&home));
}

// Rule (grand strategy, Nov 10 2026): two peoples' standing is one number: war sours it, and below
// SHUT each one's market is shut to the other.
#[test]
fn two_peoples_standing_shuts_their_markets() {
    let (mut w, _c) = world();
    let mut log = Log::default();
    crate::economy::open_markets(&mut w, &mut log);
    let a = w.characters["edda"].faction.clone();
    let b = w.factions.keys().find(|f| **f != a && w.markets.contains_key(&w.factions[*f].home)).unwrap().clone();
    let there = w.factions[&b].home.clone();
    w.peace(&a, &b, 0);
    w.relations.clear();
    assert!(crate::economy::open_to(&w, &a, &there));
    w.war(&a, &b);
    w.peace(&a, &b, 0);
    assert_eq!(w.relation(&a, &b), -20);
    assert!(crate::economy::open_to(&w, &a, &there), "not friends, but they deal");
    crate::war::points(&mut w, &a, &b, 25);
    assert!(w.relation(&b, &a) < crate::state::SHUT && !crate::economy::open_to(&w, &a, &there), "harm enough shuts the market");
}

// Rules (the user, Nov 29 2026): holding a people enemy opens raids on it without a war, and
// trade warms two peoples only to WARM_CAP unless a treaty or alliance binds them.
#[test]
fn enemy_stance_opens_raids_and_trade_warms_to_a_cap() {
    let (mut w, _c) = world();
    let mut log = Log::default();
    crate::economy::open_markets(&mut w, &mut log);
    let me = w.characters["edda"].clone();
    let b = w.factions.keys().find(|f| **f != me.faction && w.markets.contains_key(&w.factions[*f].home)).unwrap().clone();
    w.peace(&me.faction, &b, 0);
    assert!(!foe_of(&w, &me, &b));
    w.factions.get_mut(&me.faction).unwrap().stance.insert(b.clone(), "enemy".into());
    assert!(foe_of(&w, &me, &b), "held enemy, its store is open to raids");
    w.relations.insert(if me.faction < b { format!("{}|{b}", me.faction) } else { format!("{b}|{}", me.faction) }, crate::state::WARM_CAP);
    w.warm(&me.faction, &b);
    assert_eq!(w.relation(&me.faction, &b), crate::state::WARM_CAP, "no treaty, no warmer");
    w.factions.get_mut(&me.faction).unwrap().allies.push(b.clone());
    w.warm(&me.faction, &b);
    assert_eq!(w.relation(&me.faction, &b), crate::state::WARM_CAP + 1);
}

// Rule (trial, Nov 29 2026): a robbery by force seen is claimed of the robber's people, but not
// at war, nor when the robbers' people hold a grievance against the robbed (distraint).
#[test]
fn a_seen_robbery_is_claimed_but_not_at_war_or_as_distraint() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let a = w.characters["edda"].faction.clone();
    let b = w.factions.keys().find(|f| **f != a).unwrap().clone();
    let redress = |w: &World| w.factions[&a].proposals.iter().filter(|p| matches!(p.motion, Motion::Redress { .. })).count();
    w.peace(&a, &b, 0);
    w.wrongs.push(crate::state::Wrong { from: a.clone(), against: b.clone(), thief: "x".into(), coins: 300, tick: 0, until: w.tick + 100, taken: 0 });
    claim_robbery(&mut w, &c, &b, "edda", 600, "fell on their wagon", &mut log);
    assert_eq!(redress(&w), 0, "distraint on a grievance");
    w.wrongs.clear();
    w.war(&a, &b);
    claim_robbery(&mut w, &c, &b, "edda", 600, "fell on their wagon", &mut log);
    assert_eq!(redress(&w), 0, "at war");
    w.peace(&a, &b, 0);
    claim_robbery(&mut w, &c, &b, "edda", 600, "fell on their wagon", &mut log);
    assert!(redress(&w) > 0 && w.wrongs.iter().any(|x| x.from == b && x.thief == "edda" && x.coins == 600));
}

// Rule (trial, Nov 29 2026): a standing grievance shuts the robbed people's market to the thief's,
// not the thief's to the robbed; "seek" reopens it, and paying late ends it.
#[test]
fn a_grievance_shuts_the_robbed_market_till_paid() {
    let (mut w, c) = world();
    let mut log = Log::default();
    crate::economy::open_markets(&mut w, &mut log);
    let a = w.characters["edda"].faction.clone();
    let b = w.factions.keys().find(|f| **f != a && w.markets.contains_key(&w.factions[*f].home)).unwrap().clone();
    let (there, mine) = (w.factions[&b].home.clone(), w.factions[&a].home.clone());
    w.factions.get_mut(&a).unwrap().treasury = 10_000;
    w.peace(&a, &b, 0);
    w.relations.clear();
    assert!(crate::economy::open_to(&w, &a, &there));
    w.wrongs.push(crate::state::Wrong { from: b.clone(), against: a.clone(), thief: "edda".into(), coins: 300, tick: w.tick, until: 0, taken: 0 });
    grieve(&mut w, 0, "refuse", &mut log);
    assert!(!crate::economy::open_to(&w, &a, &there) && (!w.markets.contains_key(&mine) || crate::economy::open_to(&w, &b, &mine)));
    w.factions.get_mut(&b).unwrap().toward.insert(a.clone(), crate::state::Toward { trade: "seek".into(), ..Default::default() });
    assert!(crate::economy::open_to(&w, &a, &there), "seeking their trade reopens it");
    w.factions.get_mut(&b).unwrap().toward.clear();
    // Rule (Dec 4 2026): a smugglers' route trades past it, else thieves paid all back to buy again.
    w.powers.entry("smuggles".into()).or_default().insert("smugglers_route".into());
    w.places.get_mut(&mine).unwrap().buildings.push(crate::state::Building { id: 996, kind: "smugglers_route".into(), level: 1, condition: 1.0, faction: Some(a.clone()), ..Default::default() });
    assert!(crate::economy::open_to(&w, &a, &there), "the smugglers' route trades past a grievance");
    w.places.get_mut(&mine).unwrap().buildings.retain(|x| x.id != 996);
    claims_dawn(&mut w, &c, &mut log);
    let id =w.factions[&a].proposals.iter().find(|p| matches!(p.motion, Motion::Redress { .. })).expect("the late offer waits").id;
    settle_motions(&mut w, &c, &a, &BTreeMap::from([(id, (5, 0))]), &mut log);
    assert!(w.wrongs.is_empty() && crate::economy::open_to(&w, &a, &there), "paid late, it opens");
}

// Rule (trial, Nov 29 2026): the thief may make amends from their own purse; part of it lowers
// what is owed and the late offer, the rest ends the grievance and reopens the market.
#[test]
fn amends_from_the_thiefs_purse_end_a_grievance() {
    let (mut w, c) = world();
    let mut log = Log::default();
    crate::economy::open_markets(&mut w, &mut log);
    let a = w.characters["edda"].faction.clone();
    let b = w.factions.keys().find(|f| **f != a && w.markets.contains_key(&w.factions[*f].home)).unwrap().clone();
    let there = w.factions[&b].home.clone();
    w.peace(&a, &b, 0);
    w.relations.clear();
    w.wrongs.push(crate::state::Wrong { from: b.clone(), against: a.clone(), thief: "edda".into(), coins: 300, tick: w.tick, until: 0, taken: 0 });
    grieve(&mut w, 0, "refuse", &mut log);
    claims_dawn(&mut w, &c, &mut log);
    w.characters.get_mut("edda").unwrap().coins = 100;
    begin(&mut w, &c, "edda", Action::Amends { people: b.clone(), coins: 300 }, "", &mut log).unwrap();
    assert_eq!(w.wrongs[0].coins, 200);
    assert!(w.factions[&a].proposals.iter().any(|p| matches!(p.motion, Motion::Redress { coins: 200, .. })));
    assert!(!crate::economy::open_to(&w, &a, &there));
    w.clues.push(crate::state::Clue { thief: "edda".into(), people: b.clone(), claimed: true, items: Bag::from([(COINS.to_string(), 300)]), tick: w.tick, ..Default::default() });
    w.characters.get_mut("edda").unwrap().coins = 500;
    begin(&mut w, &c, "edda", Action::Amends { people: b.clone(), coins: 500 }, "", &mut log).unwrap();
    assert!(w.wrongs.is_empty() && crate::economy::open_to(&w, &a, &there) && w.characters["edda"].coins == 300);
    assert!(w.clues.is_empty(), "made amends for, no alarm sends kin after it (Mara, session 2620)");
}

// Rule: at war with no claim to the foe's land, a web of 60 forges one by itself (no council set the
// lever in 20 days of a copy of w1, and a war without a claim wins no land).
#[test]
fn a_web_at_war_forges_a_claim_by_itself() {
    let (mut w, _c) = world();
    let mut log = Log::default();
    crate::economy::open_markets(&mut w, &mut log);
    let a = w.characters["edda"].faction.clone();
    let b = w.factions.keys().find(|f| **f != a && w.markets.contains_key(&w.factions[*f].home)).unwrap().clone();
    w.factions.get_mut(&a).unwrap().treasury = 10_000;
    w.places.get_mut("quarry").unwrap().owner = Some(b.clone());
    w.factions.get_mut(&a).unwrap().truces.clear();
    w.factions.get_mut(&b).unwrap().truces.clear();
    w.war(&a, &b);
    // Found out one dawn in thirty at this strength: tried until it holds.
    for _ in 0..20 {
        w.spies.insert(format!("{a}>{b}"), (70, true));
        crate::spy::dawn(&mut w, &_c, &mut log);
        if !w.claims.is_empty() { break; }
    }
    assert_eq!(w.claims.get("quarry"), Some(&a));
    assert!(crate::spy::strength(&w, &a, &b) < 40);
}

// Rule: a web with eyes shows its folk the hidden way to the foe's posts afield (Archeon sought an
// exposed Brotherhood post all session 1385, never knowing the roads to the two that stood).
#[test]
fn a_web_with_eyes_shows_the_way_to_the_foes_posts() {
    let (mut w, _c) = world();
    let mut log = Log::default();
    crate::economy::open_markets(&mut w, &mut log);
    let a = w.characters["edda"].faction.clone();
    let b = w.factions.keys().find(|f| **f != a && w.markets.contains_key(&w.factions[*f].home)).unwrap().clone();
    let q = w.places.get_mut("quarry").unwrap();
    (q.hidden, q.known) = (true, vec![]);
    q.buildings.push(Building { id: 995, kind: "watch_post".into(), faction: Some(b.clone()), ..Default::default() });
    // Flake (gate, Nov 23 2026): Ashford's 40 coins paid the web only two days; found out twice
    // (1.65% each), it sank below eyes for good and the test failed about once in 3,600 runs.
    w.factions.get_mut(&a).unwrap().treasury = 20 * crate::spy::COST;
    for _ in 0..20 {
        w.spies.insert(format!("{a}>{b}"), (crate::spy::EYES, true));
        crate::spy::dawn(&mut w, &_c, &mut log);
        if w.knows_way("edda", "quarry") { break; }
    }
    assert!(w.knows_way("edda", "quarry"));
}

// Rule (grand strategy, Nov 10 2026): a people's paid web of spies grows a day at a time, and at
// its strengths forges a claim (the place it takes at a war's end) and stirs labourers.
#[test]
fn a_web_of_spies_grows_claims_and_stirs() {
    let (mut w, c) = world();
    let mut log = Log::default();
    crate::economy::open_markets(&mut w, &mut log);
    let a = w.characters["edda"].faction.clone();
    let b = w.factions.keys().find(|f| **f != a && w.markets.contains_key(&w.factions[*f].home)).unwrap().clone();
    w.factions.get_mut(&a).unwrap().treasury = 10_000;
    crate::spy::lever(&mut w, &c, &a, &format!("{b}=on"), &mut log).unwrap();
    assert!(crate::spy::lever(&mut w, &c, &a, &format!("{b}=unrest"), &mut log).is_err(), "a new web can do nothing yet");
    w.tick += 24;
    crate::spy::dawn(&mut w, &c, &mut log);
    assert!(w.factions[&a].treasury == 10_000 - crate::spy::COST && [0, crate::spy::GROW].contains(&crate::spy::strength(&w, &a, &b)), "paid, it grows (unless found out)");
    w.spies.insert(format!("{a}>{b}"), (100, true));
    w.places.get_mut("quarry").unwrap().owner = Some(b.clone());
    crate::spy::lever(&mut w, &c, &a, &format!("{b}=claim quarry"), &mut log).unwrap();
    crate::spy::lever(&mut w, &c, &a, &format!("{b}=unrest"), &mut log).unwrap_err();
    assert!(w.claims.get("quarry") == Some(&a) && crate::spy::strength(&w, &a, &b) == 60);
    // The claimed place is the leader's at the war's end, though it never held it.
    w.peace(&a, &b, 0);
    w.factions.get_mut(&a).unwrap().truces.clear();
    w.factions.get_mut(&b).unwrap().truces.clear();
    w.war(&a, &b);
    for _ in 0..10 {
        crate::war::points(&mut w, &a, &b, crate::war::SLAIN);
    }
    crate::war::dawn(&mut w, &c, &mut log);
    assert_eq!(w.places["quarry"].owner, Some(a.clone()));
    w.spies.insert(format!("{a}>{b}"), (90, true));
    crate::spy::lever(&mut w, &c, &a, &format!("{b}=unrest"), &mut log).unwrap();
    assert!(crate::spy::slowed(&w, &b) && !crate::spy::slowed(&w, &a));
}

// Rule (regions, Nov 10 2026): at their people's own mine one works for wages: the ore is the
// store's and the treasury pays; a treasury that cannot pay leaves them what they dug.
#[test]
fn work_at_the_peoples_mine_is_paid_from_its_treasury() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let f = w.characters["edda"].faction.clone();
    let mut def = c.buildings["iron_mine"].resource.clone().unwrap();
    def.stock = 30.0;
    let q = w.places.get_mut("quarry").unwrap();
    q.buildings.push(Building { id: 995, kind: "iron_mine".into(), faction: Some(f.clone()), level: 1, ..Default::default() });
    q.resources.push(Resource { def, building: Some(995), found: false, used: 0, sown: 0 });
    let dig = |w: &mut World, log: &mut Log| {
        w.characters.get_mut("edda").unwrap().place = "quarry".into();
        begin(w, &c, "edda", Action::Gather { item: "iron_ore".into(), hours: 2, at: Some(995) }, "", log).unwrap();
        w.tick = w.characters["edda"].activity.as_ref().unwrap().ends;
        complete(w, &c, "edda", log);
    };
    w.factions.get_mut(&f).unwrap().treasury = 1000;
    let (coins, ore) = (w.characters["edda"].coins, w.characters["edda"].inventory.get("iron_ore").copied().unwrap_or(0));
    dig(&mut w, &mut log);
    let paid = w.characters["edda"].coins - coins;
    assert!(paid > 0 && w.factions[&f].treasury == 1000 - paid, "the treasury pays the wage");
    assert!(w.factions[&f].stockpile.get("iron_ore").copied().unwrap_or(0) > 0 && w.characters["edda"].inventory.get("iron_ore").copied().unwrap_or(0) == ore, "the ore is the store's");
    w.factions.get_mut(&f).unwrap().treasury = 0;
    dig(&mut w, &mut log);
    assert!(w.characters["edda"].inventory.get("iron_ore").copied().unwrap_or(0) > ore, "unpaid, they keep what they dug");
}

// Rule (regions, Nov 8 2026): the voice's "less" keeps labourers off a good. Bug (Nov 16 2026):
// they stopped at 30 in store and stood idle with no works of their people at hand; now they
// gather on past it, and on the open land when their people has no works.
#[test]
fn labourers_gather_on_and_the_voice_steers_them() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let f = w.characters["edda"].faction.clone();
    let home = w.factions[&f].home.clone();
    let mut def = c.buildings["iron_mine"].resource.clone().unwrap();
    def.stock = 30.0;
    let q = w.places.get_mut("quarry").unwrap();
    q.buildings.push(Building { id: 995, kind: "iron_mine".into(), faction: Some(f.clone()), level: 1, ..Default::default() });
    q.resources.push(Resource { def, building: Some(995), found: false, used: 0, sown: 0 });
    w.factions.get_mut(&f).unwrap().stockpile.insert("iron_ore".into(), crate::creatures::STOCK_ENOUGH + 5);
    w.creatures.push(Creature::new(9101, "quarryman", Some(&f), &home));
    crate::creatures::step(&mut w, &c, &mut log);
    assert!(matches!(&w.creatures.iter().find(|m| m.id == 9101).unwrap().order, Order::Gather { item, .. } if item == "iron_ore"), "past 30 in store they still work the mine: {:?}", w.creatures.iter().find(|m| m.id == 9101).unwrap().order);
    w.factions.get_mut(&f).unwrap().produce.insert("iron_ore".into(), -1);
    w.creatures.push(Creature::new(9102, "quarryman", Some(&f), &home));
    w.tick += 1;
    crate::creatures::step(&mut w, &c, &mut log);
    let o = &w.creatures.iter().find(|m| m.id == 9102).unwrap().order;
    assert!(matches!(o, Order::Gather { item, .. } if item != "iron_ore"), "less keeps them off the ore; with no other works they gather on the open land: {o:?}");
    // Bug (sessions 1690-1695): the command option told Adanneon "your stores lack stone" while
    // the voice wanted less of it, and he sent hands after it 13 times, refused each time.
    let edda = w.characters["edda"].clone();
    w.creatures.iter_mut().for_each(|m| m.order = Order::Idle);
    assert!(minion_wants(&w, &c, &edda, "").iter().any(|s| s.starts_with("bones ")), "bones are named as lacking");
    // Bug (session 1772): Aurelia was told "your stores lack stone" while half the hands gathered it.
    let i = w.creatures.iter().position(|m| m.id == 9101).unwrap();
    w.creatures[i].order = Order::Gather { place: "quarry".into(), item: "bones".into(), mend: false };
    assert!(!minion_wants(&w, &c, &edda, "").iter().any(|s| s.starts_with("bones ")), "what half the hands gather is not named");
    // Bug (session 2096): Vaelith was told his stores lacked the stone his one guard already gathered.
    w.factions.get_mut(&f).unwrap().produce.insert("bones".into(), 1);
    assert!(!minion_wants(&w, &c, &edda, "").iter().any(|s| s.starts_with("bones ")), "what one's own minions fetch is not named");
    w.creatures[i].order = Order::Idle;
    w.factions.get_mut(&f).unwrap().produce.insert("bones".into(), -1);
    assert!(!minion_wants(&w, &c, &edda, "").iter().any(|s| s.starts_with("bones ")), "what the voice wants less of is not named as lacking");
}

// Bug (session 1548): the League's store was full of iron ore while its forge wanted stone, and
// Stellari's hired quarrymen stood idle, told the store "already holds 0 stone".
#[test]
fn a_full_store_still_gathers_what_a_home_site_wants() {
    let (mut w, c) = world();
    let f = w.characters["edda"].faction.clone();
    let home = w.factions[&f].home.clone();
    let cap = w.stock_capacity(&f, &c);
    w.factions.get_mut(&f).unwrap().stockpile.insert("iron_ore".into(), cap + 5);
    assert!(crate::creatures::no_room(&w, &c, &f, "stone"), "a full store wants no more");
    w.places.get_mut(&home).unwrap().sites.push(Site { id: 901, kind: "palisade".into(), faction: Some(f.clone()), started_by: "edda".into(), work_done: 0.0, work_needed: 60.0, upgrade: None, owner: None, needed: Bag::from([("stone".into(), 193)]), materials: 0, hands: vec![], purse: 0, cost: Bag::new() });
    assert!(!crate::creatures::no_room(&w, &c, &f, "stone"), "the site at home draws it from the store");
}

// Bug (session 1551): the League's home had no plot free and its store was full, but a storehouse,
// which counts wherever it stands, was barred from its own land as "away from home".
#[test]
fn a_storehouse_may_rise_on_ones_own_land() {
    let (mut w, c) = world();
    let f = w.characters["edda"].faction.clone();
    let home = w.factions[&f].home.clone();
    let cap = w.stock_capacity(&f, &c);
    w.factions.get_mut(&f).unwrap().stockpile.insert("stone".into(), cap);
    let at = w.places.keys().find(|p| **p != home).unwrap().clone();
    let edda = w.characters["edda"].clone();
    let away = |w: &World| build_blocker_for(w, &c, &edda, &at, "storehouse", None).is_some_and(|e| e.contains("away from home"));
    w.places.get_mut(&at).unwrap().owner = None;
    assert!(away(&w), "not on one's land");
    w.places.get_mut(&at).unwrap().owner = Some(f.clone());
    assert!(!away(&w), "on one's own land it counts");
}

// Rule (the Brotherhood's proposal, session 1659): goods taken unseen this week are hot: a lawful
// market pays half and onlookers learn the thief; where a thieves' den stands it pays full, a fifth
// to the den's people.
#[test]
fn stolen_goods_sell_at_half_but_a_den_fences_them() {
    let (mut w, c) = world();
    let mut log = Log::default();
    crate::economy::open_markets(&mut w, &mut log);
    let home = w.characters["edda"].place.clone();
    for f in w.factions.values_mut() {
        f.tax = 0;
    }
    let other = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
    (w.characters.get_mut(&other).unwrap().place, w.characters.get_mut(&other).unwrap().asleep) = (home.clone(), false);
    w.markets.get_mut(&home).unwrap().purse = 10_000;
    let sell = |w: &mut World, log: &mut Log| {
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.coins, edda.activity) = (0, None);
        edda.inventory.insert("sword".into(), 2);
        w.markets.get_mut(&home).unwrap().stock.clear();
        let fid = w.characters["edda"].faction.clone();
        let p = crate::economy::folk_pays(w, &c, &home, "sword", &fid);
        begin(w, &c, "edda", Action::Market { sell: Bag::from([("sword".into(), 1)]), buy: Bag::new() }, "", log).unwrap();
        (p, w.characters["edda"].coins)
    };
    let (p, got) = sell(&mut w, &mut log);
    assert_eq!(got, p, "nothing stolen, full price");
    w.clues.push(Clue { tick: w.tick, place: home.clone(), thief: "edda".into(), victim: "Bram".into(), items: Bag::from([("sword".to_string(), 1)]), poison: false, solved_by: vec![], people: String::new(), ..Default::default() });
    let (p, got) = sell(&mut w, &mut log);
    assert_eq!(got, p - p / 2);
    assert!(w.clues[0].solved_by.contains(&other), "an onlooker learns the thief");
    let fid = w.characters["edda"].faction.clone();
    w.places.get_mut(&home).unwrap().buildings.push(Building { id: 995, kind: "den".into(), faction: Some(fid.clone()), ..Default::default() });
    let treasury = w.factions[&fid].treasury;
    let (p, got) = sell(&mut w, &mut log);
    assert_eq!((got, w.factions[&fid].treasury), (p - p / 5, treasury + p / 5));
}

// Rule (regions, Nov 8 2026): a market makes no coin: what it pays comes from its purse, what it
// takes in goes to it; each sold lowers its price, and it sells back dearer than it buys.
#[test]
fn a_market_passes_coin_on_and_its_price_falls_with_its_stock() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.caravan.purse = 10_000;
    crate::economy::open_markets(&mut w, &mut log);
    let home = w.characters["edda"].place.clone();
    assert!(w.markets.contains_key(&home));
    for f in w.factions.values_mut() {
        f.tax = 0;
    }
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.coins, edda.activity) = (0, None);
    edda.inventory.insert("bread".into(), 30);
    let before = crate::economy::pays(&w, &c, &home, "bread");
    let total = w.markets[&home].purse + w.characters["edda"].coins;
    begin(&mut w, &c, "edda", Action::Market { sell: Bag::from([("bread".into(), 30)]), buy: Bag::new() }, "", &mut log).unwrap();
    assert_eq!(w.markets[&home].purse + w.characters["edda"].coins, total);
    assert!(crate::economy::pays(&w, &c, &home, "bread") < before);
    assert!(crate::economy::asks(&w, &c, &home, "bread") > crate::economy::pays(&w, &c, &home, "bread"));
    // Sessions 1374-1383: some 30 sales refused for a purse a little short; it pays what it holds,
    // down to half the price. Trial (Nov 28 2026): one's own people's market pays its folk half
    // of that, and keeps the rest.
    let sword = crate::economy::pays(&w, &c, &home, "sword");
    w.markets.get_mut(&home).unwrap().purse = sword - 1;
    let fid = w.characters["edda"].faction.clone();
    let half = crate::economy::folk_pays(&w, &c, &home, "sword", &fid);
    assert_eq!(half, (sword - 1).div_ceil(2), "its own market pays its folk half");
    w.characters.get_mut("edda").unwrap().inventory.insert("sword".into(), 2);
    let coins = w.characters["edda"].coins;
    begin(&mut w, &c, "edda", Action::Market { sell: Bag::from([("sword".into(), 1)]), buy: Bag::new() }, "", &mut log).unwrap();
    assert_eq!((w.characters["edda"].coins, w.markets[&home].purse), (coins + half, sword - 1 - half));
    // Bug (session 1392): Jack, with no coin, sold for 24 and bought for 24 in one deed, the levy took 2
    // after, and his purse wrapped to 4294967294; what one buys leaves room for the levy.
    w.markets.get_mut(&home).unwrap().purse = 1000;
    w.factions.values_mut().for_each(|f| f.tax = 20);
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.coins, edda.activity) = (0, None);
    edda.inventory.insert("sword".into(), 2);
    begin(&mut w, &c, "edda", Action::Market { sell: Bag::from([("sword".into(), 1)]), buy: Bag::from([("bread".into(), 50)]) }, "", &mut log).unwrap();
    assert!(w.characters["edda"].coins < sword);
}

// Rule (session 1448: no raid in 20 sessions while wagons rolled with 600-911 coins and no guard):
// anyone may waylay another people's wagon on the road where they stand, war or none, but not at
// the market it makes for; won, the purse is theirs and the goods lie on the road.
#[test]
fn a_wagon_on_the_road_is_waylaid_not_at_its_market() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let me = w.characters["edda"].clone();
    let foe = w.factions.keys().find(|k| **k != me.faction).unwrap().clone();
    let mut wares = Bag::new();
    wares.insert("stone".into(), 30);
    let (tick, here) = (w.tick, me.place.clone());
    let wagon = crate::state::Wagon { id: 1, place: "far".into(), heading: Some("mart".into()), busy_until: tick + 2, set_out: tick, way: vec![here.clone(), "mart".into()], purse: 700, wares, ..Default::default() };
    w.factions.get_mut(&foe).unwrap().wagons.push(wagon);
    assert_eq!(wagons_passing(&w, &me), vec![(foe.clone(), 0)]);
    // Session 1451 offered waylay 0 times: those who lie in wait must be told where wagons pass.
    assert_eq!(crate::economy::road_eta(&w, &w.factions[&foe].wagons[0], &here), Some(0));
    assert_eq!(crate::economy::road_eta(&w, &w.factions[&foe].wagons[0], "mart"), None, "not at the market it makes for");
    assert_eq!(crate::economy::roads_due(&w, &c, &me).len(), 1);
    w.factions.get_mut(&foe).unwrap().wagons[0].way = vec![here.clone()];
    assert!(wagons_passing(&w, &me).is_empty(), "not at the market it makes for");
    w.factions.get_mut(&foe).unwrap().wagons[0].way = vec![here.clone(), "mart".into()];
    w.characters.get_mut("edda").unwrap().skills.insert("blades".into(), 10000.0);
    let coins = me.coins;
    begin(&mut w, &c, "edda", Action::Waylay { wagon: foe.clone() }, "", &mut log).unwrap();
    assert!(w.characters["edda"].coins >= coins + 100, "the purse is shared among the company: {} {:?}", w.characters["edda"].coins - coins, log.events.last().map(|e| &e.text));
    assert_eq!(w.factions[&foe].wagons[0].purse, 0);
    assert_eq!(w.places[&here].ground.get("stone"), Some(&30));
}

// Rule (regions): a labourer at a remote work leaves its load there when its people has a wagon,
// the wagon brings it home, and an enemy hold at war where it calls takes the load.
#[test]
fn wagons_bring_the_works_home_and_can_be_waylaid() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let f = w.characters["edda"].faction.clone();
    let home = w.factions[&f].home.clone();
    let near = w.roads_from(&home)[0].clone();
    let mut def = c.buildings["stone_pit"].resource.clone().unwrap();
    def.stock = 40.0;
    let p = w.places.get_mut(&near).unwrap();
    p.buildings.push(Building { id: 995, kind: "stone_pit".into(), faction: Some(f.clone()), level: 1, ..Default::default() });
    p.resources.push(Resource { def, building: Some(995), found: false, used: 0, sown: 0 });
    w.factions.get_mut(&f).unwrap().wagons.push(crate::state::Wagon { id: 1, place: home.clone(), ..Default::default() });
    let mut m = Creature::new(9101, "quarryman", Some(&f), &near);
    m.order = Order::Gather { place: near.clone(), item: "stone".into(), mend: false };
    m.carrying.insert("stone".into(), 12);
    w.creatures.push(m);
    crate::creatures::step(&mut w, &c, &mut log);
    assert_eq!(w.places[&near].buildings.iter().find(|b| b.id == 995).unwrap().stash.get("stone"), Some(&12));
    let before = w.factions[&f].stockpile.get("stone").copied().unwrap_or(0);
    for _ in 0..40 {
        w.tick += 1;
        crate::economy::step(&mut w, &c, &mut log);
    }
    assert!(w.factions[&f].stockpile.get("stone").copied().unwrap_or(0) >= before + 12, "the wagon brought the stone home");
    // An enemy at war holding the work's place takes what the wagon carries there.
    let foe = w.factions.keys().find(|k| **k != f && w.factions[*k].home != home).unwrap().clone();
    w.war(&f, &foe);
    w.places.get_mut(&near).unwrap().buildings.iter_mut().find(|b| b.id == 995).unwrap().stash.insert("stone".into(), 50);
    for i in 0..4 {
        w.creatures.push(Creature { order: Order::Hold { place: near.clone() }, ..Creature::new(9200 + i, "sellsword", Some(&foe), &near) });
    }
    for _ in 0..40 {
        w.tick += 1;
        crate::economy::step(&mut w, &c, &mut log);
    }
    assert!(log.events.iter().any(|e| e.kind == "wagon_robbed"));
}

// Bug: every wagon filled with wares at home and none had room to call at the works, while the
// Pact's iron mine held 7,716 clay its foundry wanted (session 2224): a full load waiting there
// sends one out empty to fetch it.
#[test]
fn a_full_load_at_the_works_is_fetched_before_wares_are_sold() {
    let (mut w, c) = world();
    let mut log = Log::default();
    crate::economy::open_markets(&mut w, &mut log);
    let f = w.characters["edda"].faction.clone();
    let home = w.factions[&f].home.clone();
    let near = w.roads_from(&home)[0].clone();
    for x in w.factions.values_mut() {
        (x.hostile, x.wagons, x.trade) = Default::default();
    }
    w.places.values_mut().for_each(|p| p.sites.clear());
    w.places.get_mut(&near).unwrap().buildings.push(Building { id: 995, kind: "stone_pit".into(), faction: Some(f.clone()), level: 1, stash: Bag::from([("stone".to_string(), 300)]), ..Default::default() });
    let fac = w.factions.get_mut(&f).unwrap();
    (fac.asked, fac.stockpile) = (Default::default(), Bag::from([("padlock".to_string(), 400)]));
    fac.close_day(0);
    w.tick = 24 * 11;
    let fac = w.factions.get_mut(&f).unwrap();
    fac.close_day(11);
    fac.wagons.push(crate::state::Wagon { id: 1, place: home.clone(), ..Default::default() });
    crate::economy::step(&mut w, &c, &mut log);
    let wg = &w.factions[&f].wagons[0];
    assert_eq!((wg.heading.as_deref(), wg.wares.is_empty()), (Some(near.as_str()), true), "it went to fetch, not to sell");
}

// Bug (Dec 2 2026): a wagon went out empty for what it would never take up (coins, a character's own
// house bearing the people's name), and loading took from that house beside the people's pit.
#[test]
fn a_wagon_fetches_only_what_it_may_take_and_leaves_ones_own_home_be() {
    let (mut w, c) = world();
    let mut log = Log::default();
    crate::economy::open_markets(&mut w, &mut log);
    let f = w.characters["edda"].faction.clone();
    let home = w.factions[&f].home.clone();
    let near = w.roads_from(&home)[0].clone();
    for x in w.factions.values_mut() {
        (x.hostile, x.wagons, x.trade) = Default::default();
    }
    w.places.values_mut().for_each(|p| p.sites.clear());
    let p = w.places.get_mut(&near).unwrap();
    p.buildings.push(Building { id: 995, kind: "stone_pit".into(), faction: Some(f.clone()), level: 1, stash: Bag::from([(COINS.to_string(), 300)]), ..Default::default() });
    p.buildings.push(Building { id: 996, kind: "house".into(), faction: Some(f.clone()), owner: Some("edda".into()), stash: Bag::from([("stone".to_string(), 300)]), ..Default::default() });
    let fac = w.factions.get_mut(&f).unwrap();
    (fac.asked, fac.stockpile) = (Default::default(), Bag::from([("padlock".to_string(), 400)]));
    fac.close_day(0);
    w.tick = 24 * 11;
    let fac = w.factions.get_mut(&f).unwrap();
    fac.close_day(11);
    fac.wagons.push(crate::state::Wagon { id: 1, place: home.clone(), ..Default::default() });
    crate::economy::step(&mut w, &c, &mut log);
    assert!(w.factions[&f].wagons[0].heading.as_deref() != Some(near.as_str()), "nothing there it may take");
    let pit = w.places.get_mut(&near).unwrap().buildings.iter_mut().find(|b| b.id == 995).unwrap();
    pit.stash.insert("stone".into(), 20);
    let fac = w.factions.get_mut(&f).unwrap();
    fac.wagons = vec![crate::state::Wagon { id: 2, place: near.clone(), ..Default::default() }];
    crate::economy::step(&mut w, &c, &mut log);
    assert_eq!(w.factions[&f].wagons[0].cargo.get("stone"), Some(&20));
    assert_eq!(w.places[&near].buildings.iter().find(|b| b.id == 996).unwrap().stash.get("stone"), Some(&300));
}

// Rule: each dawn a treasury fills its market's purse up to a hundredth of itself, and no coin is made
// (the purses stood at 2-118 coins beside treasuries of 189,000 in the w2 copy).
#[test]
fn a_treasury_stands_behind_its_market() {
    let (mut w, c) = world();
    let mut log = Log::default();
    crate::economy::open_markets(&mut w, &mut log);
    let f = w.factions.keys().find(|k| w.markets.contains_key(&w.factions[*k].home)).unwrap().clone();
    let home = w.factions[&f].home.clone();
    w.places.values_mut().for_each(|p| p.buildings.retain(|b| b.faction.as_deref() != Some(f.as_str())));
    w.factions.get_mut(&f).unwrap().treasury = 50_000;
    w.markets.get_mut(&home).unwrap().purse = 20;
    crate::economy::dawn(&mut w, &c, &mut log);
    assert_eq!((w.markets[&home].purse, w.factions[&f].treasury), (500, 49_520));
    crate::economy::dawn(&mut w, &c, &mut log);
    assert_eq!(w.markets[&home].purse, 500, "a purse at its share is left be");
}

// Bug: 16 fish, a glut, lay at three markets for good (sessions 1523-1527): a twentieth of 16 is
// 0, so the townsfolk never used one up and the market never bought fish again.
#[test]
fn a_glutted_lot_is_used_up_however_small() {
    let (mut w, c) = world();
    let mut log = Log::default();
    crate::economy::open_markets(&mut w, &mut log);
    let home = w.markets.keys().next().unwrap().clone();
    let glut = (1..20).find(|n| crate::economy::price_at(&c, *n, "fish") == 0).expect("fish gluts under 20");
    w.markets.get_mut(&home).unwrap().stock = Bag::from([("fish".to_string(), glut), ("iron_ingot".to_string(), 5)]);
    crate::economy::dawn(&mut w, &c, &mut log);
    assert_eq!((w.markets[&home].stock.get("fish").copied(), w.markets[&home].stock.get("iron_ingot").copied()), (Some(glut - 1), Some(5)));
}

// Rule: with no trade set, a people's wagons buy at other markets what its folk asked their store
// for in vain, with coin from its treasury: in a copy of w1 wagons only sold and the markets ran dry.
// Bug: Beard, pack full of stone, could not take the store's clay for the foundry beside it (session 2064).
#[test]
fn a_full_pack_takes_store_goods_straight_into_a_site_here() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let f = w.characters["edda"].faction.clone();
    let home = w.factions[&f].home.clone();
    let e = w.characters.get_mut("edda").unwrap();
    e.place = home.clone();
    e.inventory = Bag::from([("stone".to_string(), 200)]);
    w.factions.get_mut(&f).unwrap().stockpile.insert("plank".into(), 10);
    w.places.get_mut(&home).unwrap().sites.push(Site { id: 901, kind: "palisade".into(), faction: Some(f.clone()), started_by: "edda".into(), work_done: 0.0, work_needed: 60.0, upgrade: None, owner: None, needed: Bag::from([("plank".into(), 16)]), materials: 16, hands: vec![], purse: 0, cost: Bag::new() });
    begin(&mut w, &c, "edda", Action::Withdraw { items: Bag::from([("plank".to_string(), 10)]) }, "", &mut log).unwrap();
    assert_eq!(w.places[&home].sites.iter().find(|s| s.id == 901).unwrap().needed.get("plank"), Some(&6));
    assert!(!w.factions[&f].stockpile.contains_key("plank"));
}

#[test]
fn wagons_buy_what_folk_asked_the_store_for_in_vain() {
    let (mut w, c) = world();
    let mut log = Log::default();
    crate::economy::open_markets(&mut w, &mut log);
    let f = w.characters["edda"].faction.clone();
    let home = w.factions[&f].home.clone();
    let other = w.markets.keys().find(|p| **p != home).unwrap().clone();
    w.markets.get_mut(&other).unwrap().stock.insert("plank".into(), 30);
    for o in w.factions.values_mut() {
        o.hostile.clear();
    }
    let purse = w.markets[&other].purse;
    w.characters.get_mut("edda").unwrap().place = home.clone();
    w.factions.get_mut(&f).unwrap().stockpile.remove("plank");
    w.factions.get_mut(&f).unwrap().treasury = 500;
    assert!(begin(&mut w, &c, "edda", Action::Withdraw { items: Bag::from([("plank".to_string(), 6)]) }, "", &mut log).is_err());
    assert_eq!(w.factions[&f].asked.get("plank"), Some(&6));
    w.factions.get_mut(&f).unwrap().wagons.push(crate::state::Wagon { id: 1, place: home.clone(), ..Default::default() });
    for _ in 0..80 {
        w.tick += 1;
        crate::economy::step(&mut w, &c, &mut log);
    }
    assert_eq!(w.factions[&f].stockpile.get("plank"), Some(&6), "the wagon brought the planks home");
    assert!(w.markets[&other].purse > purse, "the treasury's coin came to the market");
    assert!(w.factions[&f].asked.is_empty());
}

// Rule: a wagon at home hauls its own store to its people's far site, keeping back what folk asked
// for: 11 of w1's 12 unfinished sites stood away from home with the goods in store (sessions 1680-1693).
#[test]
fn wagons_haul_the_store_to_far_sites() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let f = w.characters["edda"].faction.clone();
    let home = w.factions[&f].home.clone();
    for x in w.factions.values_mut() {
        x.wagons.clear();
    }
    for p in w.places.values_mut() {
        p.sites.clear();
    }
    let far = w.distances(&home, "").into_iter().find(|(p, _)| *p != home).unwrap().0;
    w.places.get_mut(&far).unwrap().sites.push(Site { id: 7, kind: "well".into(), faction: Some(f.clone()), started_by: "edda".into(), work_done: 1.0, work_needed: 18.0, upgrade: None, owner: None, needed: Bag::from([("plank".to_string(), 30)]), materials: 30, hands: vec![], purse: 0, cost: Bag::new() });
    let fac = w.factions.get_mut(&f).unwrap();
    fac.stockpile.insert("plank".into(), 60);
    fac.asked = Bag::from([("plank".to_string(), 10)]);
    fac.wagons.push(crate::state::Wagon { id: 1, place: home.clone(), ..Default::default() });
    for _ in 0..200 {
        w.tick += 1;
        crate::economy::step(&mut w, &c, &mut log);
    }
    assert!(w.places[&far].sites[0].needed.is_empty(), "the wagon brought the site its planks");
    assert_eq!(w.factions[&f].stockpile.get("plank"), Some(&30), "it kept back what folk asked for and a little more");
    assert!(log.events.iter().any(|e| e.kind == "supply" && e.data["haul"] == 7));
}

// Rule (Ossi, Dec 2 2026: the player picks what is built and where, not all at the capital): a 🏗 wish
// with a place, only on one's own land, draws the people's builders there by day to lay it, and is
// done once it stands there.
#[test]
fn a_wish_at_a_place_draws_builders_there() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let f = w.characters["edda"].faction.clone();
    let home = w.factions[&f].home.clone();
    for p in w.places.values_mut() {
        p.sites.clear();
    }
    let homes: Vec<String> = w.factions.values().map(|x| x.home.clone()).collect();
    let far = w.distances(&home, "edda").into_keys().find(|p| !homes.contains(p)).unwrap();
    assert!(crate::economy::lever(&mut w, &c, &f, "build", &format!("well@{far}=want"), &mut log).is_err(), "not their land yet");
    w.places.get_mut(&far).unwrap().owner = Some(f.clone());
    let e = w.characters.get_mut("edda").unwrap();
    (e.professions, e.place) = (vec!["builder".into()], home.clone());
    e.skills.insert("building".into(), 100.0);
    let kind = build_here(&w, &c, &f)[&far][0].as_str().unwrap().to_string();
    crate::economy::lever(&mut w, &c, &f, "build", &format!("{kind}@{far}=want"), &mut log).unwrap();
    assert!(choices(&w, &c, "edda").iter().any(|ch| ch.template["verb"] == "move" && ch.template["to"] == far.as_str()), "drawn there from home");
    w.characters.get_mut("edda").unwrap().place = far.clone();
    assert!(choices(&w, &c, "edda").iter().any(|ch| ch.template["verb"] == "build" && ch.template["building"] == kind.as_str()), "laid there");
    begin(&mut w, &c, "edda", Action::Build { building: kind.clone(), owner: String::new() }, "", &mut log).unwrap();
    let s = &mut w.places.get_mut(&far).unwrap().sites[0];
    s.needed.clear();
    let site = s.id;
    w.characters.get_mut("edda").unwrap().activity = None;
    begin(&mut w, &c, "edda", Action::Work { site, hours: 1 }, "", &mut log).unwrap();
    w.places.get_mut(&far).unwrap().sites[0].work_done = 999.0;
    complete(&mut w, &c, "edda", &mut log);
    assert!(w.places[&far].buildings.iter().any(|b| b.kind == kind), "it stands");
    assert!(w.factions[&f].build.is_empty(), "the wish is done");
}

// Rule: a wagon takes what another people wants and its own store can spare to their home, and they
// buy it into their store from their treasury: the Pact held 4,162 wood while every other people
// asked for wood, and no wagon carried any across (Day 5683 of w1).
#[test]
fn wagons_bring_other_peoples_what_they_want() {
    let (mut w, c) = world();
    let mut log = Log::default();
    crate::economy::open_markets(&mut w, &mut log);
    let f = w.characters["edda"].faction.clone();
    let home = w.factions[&f].home.clone();
    let o = w.factions.iter().find(|(k, of)| **k != f && w.markets.contains_key(&of.home)).unwrap().0.clone();
    for x in w.factions.values_mut() {
        x.hostile.clear();
        x.wagons.clear();
        x.trade.clear();
    }
    for p in w.places.values_mut() {
        p.sites.clear();
    }
    let wood = w.factions[&f].stockpile.get("wood").copied().unwrap_or(0);
    w.factions.get_mut(&f).unwrap().stockpile.insert("wood".into(), wood + 100);
    w.factions.get_mut(&f).unwrap().asked.clear();
    w.factions.get_mut(&o).unwrap().stockpile.remove("wood");
    w.factions.get_mut(&o).unwrap().asked = Bag::from([("wood".to_string(), 30)]);
    w.factions.get_mut(&o).unwrap().treasury = 500;
    w.factions.get_mut(&f).unwrap().wagons.push(crate::state::Wagon { id: 1, place: home.clone(), ..Default::default() });
    let before = w.factions[&f].treasury;
    for _ in 0..200 {
        w.tick += 1;
        crate::economy::step(&mut w, &c, &mut log);
    }
    assert_eq!(w.factions[&o].stockpile.get("wood"), Some(&30), "they got the wood they asked for");
    assert!(w.factions[&o].asked.is_empty());
    assert!(w.factions[&o].treasury < 500 && w.factions[&f].treasury > before, "they paid, and the coin came home");
}

// Rule: a people's wagons sell made goods left untouched in its store 10 days (arms past 10), not
// what was used lately, food or one of a kind: Ashford held ~48,000 coins of goods with 1 coin in
// its treasury while its wagon sold only flax, the one good past 300 (Day 5683 of w1).
#[test]
fn wagons_sell_goods_left_unused_in_the_store() {
    let (mut w, c) = world();
    let f = w.characters["edda"].faction.clone();
    for p in w.places.values_mut() {
        p.sites.clear();
    }
    let fac = w.factions.get_mut(&f).unwrap();
    (fac.trade, fac.asked, fac.stockpile) = (Default::default(), Default::default(), Bag::from([("padlock".to_string(), 5), ("lantern".to_string(), 5), ("shield".to_string(), 15), ("bread".to_string(), 50)]));
    fac.close_day(0);
    w.tick = 24 * 11;
    let fac = w.factions.get_mut(&f).unwrap();
    fac.stockpile.insert("lantern".into(), 4);
    fac.close_day(11);
    let sell: BTreeMap<String, u32> = crate::economy::selling(&w, &c, &f).into_iter().collect();
    assert_eq!(sell.get("padlock"), Some(&0), "untouched 11 days: all sold");
    assert_eq!(sell.get("shield"), Some(&10), "arms: ten kept");
    assert!(!sell.contains_key("lantern"), "taken from today");
    assert!(!sell.contains_key("bread"), "food is eaten, not sold");
    // ...nor the bolts its scorpions shoot at the wyrm (chat note 296.1: 62 of 72 quarrels).
    let fac = w.factions.get_mut(&f).unwrap();
    fac.stockpile.insert("wyrm_quarrels".into(), 72);
    fac.drawn.insert("wyrm_quarrels".into(), 0);
    let home = fac.home.clone();
    let b: Building = serde_json::from_value(serde_json::json!({"id": 9_999_999, "kind": "scorpion", "faction": f, "level": 3})).unwrap();
    w.places.get_mut(&home).unwrap().buildings.push(b);
    assert!(!crate::economy::selling(&w, &c, &f).iter().any(|(k, _)| k == "wyrm_quarrels"), "scorpions keep their bolts");
}

// Rule: a people's treasury pays its townsfolk to keep its common buildings: the coins go to its home
// market's purse (none made, none lost), a kept building does not wear, one it cannot pay for does.
#[test]
fn a_peoples_keep_goes_to_its_home_market_and_the_unkept_wear() {
    let (mut w, c) = world();
    let mut log = Log::default();
    crate::economy::open_markets(&mut w, &mut log);
    let f = w.factions.keys().find(|k| w.markets.contains_key(&w.factions[*k].home)).unwrap().clone();
    let home = w.factions[&f].home.clone();
    w.places.get_mut(&home).unwrap().buildings.retain(|b| b.faction.as_deref() != Some(f.as_str()));
    for (id, used) in [(981, 5), (982, 1)] {
        w.places.get_mut(&home).unwrap().buildings.push(Building { id, kind: "storehouse".into(), faction: Some(f.clone()), level: 1, used, condition: 80.0, ..Default::default() });
    }
    w.factions.get_mut(&f).unwrap().wagon_given = true;
    w.factions.get_mut(&f).unwrap().treasury = crate::economy::KEEP;
    let (purse, coins) = (w.markets[&home].purse, w.factions[&f].treasury);
    crate::economy::dawn(&mut w, &c, &mut log);
    assert_eq!(w.factions[&f].treasury, 0);
    assert_eq!(w.markets[&home].purse, purse + coins, "the keep is the townsfolk's to spend");
    let cond = |w: &World, id: u64| w.places[&home].buildings.iter().find(|b| b.id == id).unwrap().condition;
    assert!(cond(&w, 981) > 80.0, "the one last used is kept: the day's wear is made good");
    assert_eq!(cond(&w, 982), 80.0, "the other is left to wear");
}

// Rule: a lich slain is gone for good, and every minion of its people crumbles with it.
#[test]
fn a_slain_lich_takes_its_dead_with_it() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let e = w.characters.get_mut("edda").unwrap();
    (e.lich, e.player) = (true, true);
    let (f, home) = (e.faction.clone(), e.place.clone());
    w.creatures.push(Creature::new(9001, "skeleton", Some(&f), &home));
    w.creatures.push(Creature::new(9002, "skeleton", None, &home));
    hurt(&mut w, &c, "edda", 1000.0, "a hero", &mut log);
    assert!(!w.characters["edda"].alive && !w.characters["edda"].spirit);
    assert_eq!(w.creatures.iter().map(|m| m.id).filter(|id| *id >= 9001).collect::<Vec<_>>(), vec![9002]);
}

// Bug: Beard's whisper stood as carried some 570 hours after he died (chat note 372.1).
#[test]
fn the_dead_carry_no_whisper() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let e = w.characters.get_mut("edda").unwrap();
    e.hear_whisper(1, "Pay the guard.".into());
    e.hear_whisper(2, "Then bake.".into());
    hurt(&mut w, &c, "edda", 1000.0, "a hero", &mut log);
    let e = &w.characters["edda"];
    assert!(e.whisper.is_none() && e.queued.is_empty() && e.whispers.last().is_some_and(|w| w.how == "died"));
}

// Bug: Roadman George's 4,503 coins and sword lay at High Fold where he starved, known to nobody (session 1381).
#[test]
fn the_fallen_and_their_people_know_where_their_belongings_lie() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let e = w.characters.get_mut("edda").unwrap();
    (e.coins, e.spouse) = (4503, String::new());
    let (f, at) = (e.faction.clone(), e.place.clone());
    hurt(&mut w, &c, "edda", 1000.0, "hunger", &mut log);
    let kin = w.characters.values().find(|o| o.alive && o.faction == f).unwrap();
    for o in [&w.characters["edda"], kin] {
        assert_eq!(o.seen[&at].ground.get(COINS), Some(&4503), "{}", o.id);
    }
}

// Rule: a repair mends a worn building and its keeper (here the treasury) pays the repairer by the hour.
#[test]
fn a_repair_is_paid_by_the_keeper() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let edda = w.characters["edda"].clone();
    let f = edda.faction.clone();
    w.places.get_mut(&edda.place).unwrap().buildings.push(Building { id: 998, kind: "inn".into(), faction: Some(f.clone()), condition: 40.0, ..Default::default() });
    w.factions.get_mut(&f).unwrap().treasury = 100;
    let e = w.characters.get_mut("edda").unwrap();
    (e.inventory, e.coins) = (Bag::from([("plank".to_string(), 50), ("stone".to_string(), 50)]), 0);
    begin(&mut w, &c, "edda", Action::Repair { building: 998, hours: 2 }, "", &mut log).unwrap();
    let b = w.places[&edda.place].buildings.iter().find(|b| b.id == 998).unwrap();
    assert!(b.condition > 40.0);
    assert_eq!((w.factions[&f].treasury, w.characters["edda"].coins), (80, 20));
}

// Bug (session 417): Corvin Slate asked three times to mend his well with too little stone and was refused each time.
#[test]
fn a_repair_mends_what_the_materials_at_hand_cover() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let edda = w.characters["edda"].clone();
    w.places.get_mut(&edda.place).unwrap().buildings.push(Building { id: 998, kind: "well".into(), faction: Some(edda.faction.clone()), owner: Some("edda".into()), condition: 40.0, ..Default::default() });
    w.characters.get_mut("edda").unwrap().inventory = Bag::from([("stone".to_string(), 2)]);
    begin(&mut w, &c, "edda", Action::Repair { building: 998, hours: 6 }, "", &mut log).unwrap();
    assert!(w.places[&edda.place].buildings.iter().find(|b| b.id == 998).unwrap().condition > 40.0);
    assert_eq!(w.characters["edda"].inventory.get("stone").copied().unwrap_or(0), 0);
}

#[test]
fn an_unknown_item_names_goods_by_its_word() {
    let (_, c) = world();
    let e = unknown_item(&c, "keeping_food");
    assert!(e.contains("ration"), "{e}");
    assert!(unknown_item(&c, "horn").contains("horn"));
    // Session 2636: "iron" named coffers and lances but not iron ore or ingot.
    let e = unknown_item(&c, "iron");
    assert!(e.contains("iron_ingot") && e.contains("iron_ore"), "{e}");
}

// Bug (sessions 1162-1167): "bell_hung_cutpurse_dummy" fit the dummy and its broken twin and was unknown.
#[test]
fn a_name_without_its_marks_finds_the_whole_item_over_its_broken_twin() {
    let (_, c) = world();
    assert_eq!(find_item(&c, "bell_hung_cutpurse_dummy"), "cutpurse_dummy");
    assert_eq!(find_item(&c, "broken bell hung cutpurse dummy"), "broken_cutpurse_dummy");
    // Session 1185: a name's head before its comma, "wintering hive-rack", failed 5 times.
    assert_eq!(find_item(&c, "wintering_hive_rack"), "hive_rack");
    // Sessions 1500-1533: "sea_silk" fit the bolt, the gloves and the calling bird, failed 14 times.
    assert_eq!(find_item(&c, "sea_silk"), "silk");
    assert_eq!(find_item(&c, "hand-axe"), "hand_axe");
    assert_eq!(find_item(&c, "pot"), "pot");
}

// Bug (session 1177): "star-iron picks" found the star-iron pick, a weapon, so selling the picks failed.
// Bug (session 1386): Bob owed George a star-iron pick, gave him star-iron picks (a thief's), failed
// three times more and broke the debt; the thief's are "star-iron lockpicks" now.
#[test]
fn a_plural_name_is_its_own_item_before_its_singular() {
    let (_, c) = world();
    assert_eq!(find_item(&c, "star-iron lockpicks"), "star_picks");
    assert_eq!(find_item(&c, "star-iron picks"), "star_pick");
    assert_eq!(find_item(&c, "star-iron pick"), "star_pick");
    assert_eq!(find_item(&c, "lockpicks"), "picks");
}

// Bug (session 718): Bloodbriar's builders could not mend for want of stone with 21 star-cramped
// courses in their store. A stand-in mends; the smallest goes first and its rest is left as stone.
#[test]
fn a_repair_takes_what_stands_for_stone() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let edda = w.characters["edda"].clone();
    w.places.get_mut(&edda.place).unwrap().buildings.push(Building { id: 998, kind: "well".into(), faction: Some(edda.faction.clone()), owner: Some("edda".into()), condition: 90.0, ..Default::default() });
    w.characters.get_mut("edda").unwrap().inventory = Bag::from([("great_quoin".to_string(), 1), ("wattle_daub".to_string(), 1)]);
    begin(&mut w, &c, "edda", Action::Repair { building: 998, hours: 1 }, "", &mut log).unwrap();
    assert!(w.places[&edda.place].buildings.iter().find(|b| b.id == 998).unwrap().condition > 90.0);
    let inv = &w.characters["edda"].inventory;
    assert_eq!((inv.get("great_quoin").copied(), inv.get("wattle_daub").copied().unwrap_or(0)), (Some(1), 0));
    assert!(inv.get("stone").copied().unwrap_or(0) > 0);
}

// Rule (session 1590): a plank stands for a wood in building, and a plank given as plank is
// not counted again: the Brotherhood held 418 plank while its Stair harbour waited on 70 wood.
#[test]
fn planks_stand_for_wood_once() {
    let (_, c) = world();
    let (give, covered) = cover(&c, &Bag::from([("plank".into(), 10)]), &Bag::from([("plank".into(), 4), ("wood".into(), 70)]));
    assert_eq!(give, Bag::from([("plank".into(), 10)]));
    assert_eq!(covered, Bag::from([("plank".into(), 4), ("wood".into(), 6)]));
}

// Bug (Oct 29 2026): ashlar given as ashlar was counted again for stone, consume failed
// and a cathedral's 400 stone went in for nothing; a mend's spare came out of nothing.
#[test]
fn a_stand_in_is_given_once() {
    let (_, c) = world();
    let have = Bag::from([("ashlar".into(), 60)]);
    let (give, covered) = cover(&c, &have, &Bag::from([("ashlar".into(), 60), ("stone".into(), 400)]));
    assert_eq!((give, covered), (have.clone(), have));
    let (give, spare) = mend_spend(&c, &Bag::from([("ashlar".into(), 2)]), &Bag::from([("ashlar".into(), 1), ("stone".into(), 2)]));
    assert_eq!((give, spare), (Bag::from([("ashlar".into(), 2)]), Bag::from([("stone".into(), 10)])));
}

// Bug (sessions 2673-2675): the Library's arches went into its guildhall as plank while its great building wanted them by name.
#[test]
fn a_piece_wanted_by_name_is_not_spent_as_plank() {
    let (mut w, c) = world();
    let edda = w.characters["edda"].clone();
    w.places.get_mut("crossroads").unwrap().sites.push(Site { id: 997, kind: "cathedral".into(), faction: Some(edda.faction.clone()), needed: Bag::from([("vault_arch".into(), 2)]), ..Default::default() });
    let have = Bag::from([("vault_arch".into(), 3), ("plank".into(), 5)]);
    let free = |needs: &str| unclaimed(&w, &c, &edda.faction, have.clone(), &Bag::from([(needs.to_string(), 9)]));
    assert_eq!(free("plank"), Bag::from([("vault_arch".into(), 1), ("plank".into(), 5)]));
    assert_eq!(free("vault_arch"), have);
}

// Bug (session 2352): the Pact's war college wanted 13 shields beside 12 rolled ones in its store.
#[test]
fn rolled_pieces_go_into_a_building() {
    let (_, c) = world();
    let have = Bag::from([("shield".into(), 1), ("shield@7".into(), 2), ("shield@9".into(), 1)]);
    let (give, covered) = cover(&c, &have, &Bag::from([("shield".into(), 3)]));
    assert_eq!((give.values().sum::<u32>(), give.get("shield"), covered), (3, Some(&1), Bag::from([("shield".into(), 3)])));
}

// Rule: necromancy binds stronger dead, a necromancer may keep more, and an order by kind
// moves only that kind (easy to break: knights sent gathering with the skeletons).
#[test]
fn necromancers_bind_knights_and_command_them_by_kind() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let m = w.characters.get_mut("mordekai").unwrap();
    (m.species, m.place, m.activity) = ("undead".into(), "necropolis".into(), None);
    m.skills.insert("necromancy".into(), 16.0);
    m.inventory = Bag::from([("bones".into(), 6), ("iron_ingot".into(), 2)]);
    begin(&mut w, &c, "mordekai", Action::Craft { recipe: "bind_bone_knight".into(), times: 1 }, "", &mut log).unwrap();
    w.tick += 4;
    complete(&mut w, &c, "mordekai", &mut log);
    assert!(w.creatures.iter().any(|x| x.kind == "bone_knight"));
    w.characters.get_mut("mordekai").unwrap().activity = None;
    // "hold", as the view words a guard order, is guard too (session 303).
    begin(&mut w, &c, "mordekai", Action::Command { order: "hold Old Barrow".into(), place: "barrow".into(), item: String::new(), count: 0, kind: "bone knights".into() }, "", &mut log).unwrap();
    for x in w.creatures.iter().filter(|x| x.faction.as_deref() == Some("vel")) {
        assert_eq!(matches!(x.order, Order::Hold { .. }), x.kind == "bone_knight");
    }
}

// Bug: Severine repeated "3 to hold Old Barrow" with her one skeleton there, never told the
// rest were Mordekai's (session 207). Since session 1569 such an order stands, as count was mostly
// a goods amount (Artefici's "count 20" wood with one quarryman), and says so; since session 2092
// it is refused, as 70 of 148 commands restated orders and each took the hour.
#[test]
fn a_repeated_order_names_who_commands_the_rest() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.characters.get_mut("edda").unwrap().faction = "vel".into();
    let id = w.new_id();
    w.creatures.push(Creature { order: Order::Hold { place: "barrow".into() }, owner: Some("edda".into()), ..Creature::new(id, "skeleton", Some("vel"), "barrow") });
    let id = w.new_id();
    w.creatures.push(Creature { owner: Some("mordekai".into()), ..Creature::new(id, "skeleton", Some("vel"), "necropolis") });
    let e = command(&mut w, &c, "edda", "guard".into(), "barrow".into(), String::new(), 3, String::new(), &mut log).unwrap_err();
    assert!(e.contains("not how much they bring") && e.contains("1 answer to Lord Mordekai Vel [mordekai]"), "{e}");
}

// Bug: a count was how many more, so Severine's "7 to hold Old Barrow" with 7 there pulled the
// other 7 off their hold, and she swapped the two holds 9 times (session 435).
#[test]
fn an_order_count_is_how_many_in_all() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.characters.get_mut("edda").unwrap().faction = "vel".into();
    for hold in [true, true, false, false] {
        let id = w.new_id();
        let order = if hold { Order::Hold { place: "barrow".into() } } else { Order::Guard };
        w.creatures.push(Creature { order, owner: Some("edda".into()), ..Creature::new(id, "skeleton", Some("vel"), "barrow") });
    }
    // A restated order stands and moves no one; it is refused, the next deed kept (sim.rs), as refusing
    // it once dropped Nagash's next deed 55 times (sessions 801-810).
    command(&mut w, &c, "edda", "guard".into(), "barrow".into(), String::new(), 2, String::new(), &mut log).unwrap_err();
    assert_eq!(w.creatures.iter().filter(|m| m.order == Order::Guard).count(), 2);
    command(&mut w, &c, "edda", "guard".into(), "barrow".into(), String::new(), 3, String::new(), &mut log).unwrap();
    assert_eq!(w.creatures.iter().filter(|m| m.order == Order::Guard).count(), 1);
}

// Bug: "2 to hold the quarry" took Old Barrow's two, not two of the four at home, and
// Severine swapped the two holds 7 times (session 459).
#[test]
fn a_new_hold_draws_on_the_largest_group() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.characters.get_mut("edda").unwrap().faction = "vel".into();
    for hold in [true, true, false, false, false, false] {
        let id = w.new_id();
        let order = if hold { Order::Hold { place: "barrow".into() } } else { Order::Guard };
        w.creatures.push(Creature { order, owner: Some("edda".into()), ..Creature::new(id, "skeleton", Some("vel"), "barrow") });
    }
    command(&mut w, &c, "edda", "guard".into(), "quarry".into(), String::new(), 2, String::new(), &mut log).unwrap();
    assert_eq!(w.creatures.iter().filter(|m| m.order == Order::Hold { place: "barrow".into() }).count(), 2);
    assert_eq!(w.creatures.iter().filter(|m| m.order == Order::Guard).count(), 2);
}

// Rule: furrows quickened on another people's land warm the two peoples 10 (session 1459: no furrow
// was quickened in 14 days while the Marevanti League starved).
#[test]
fn quickening_anothers_fields_warms_their_people() {
    let (mut w, c) = world();
    let mut log = Log::default();
    crate::economy::open_markets(&mut w, &mut log);
    let a = w.characters["edda"].faction.clone();
    let b = w.factions.keys().find(|f| **f != a && w.markets.contains_key(&w.factions[*f].home)).unwrap().clone();
    w.peace(&a, &b, 0);
    w.relations.clear();
    let fields = w.places.get_mut("fields").unwrap();
    fields.owner = Some(b.clone());
    for r in fields.resources.iter_mut().filter(|r| r.def.skill == "farming") { r.def.stock = 0.0; }
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.activity, e.asleep) = ("fields".into(), None, false);
    e.skills.insert("farming".into(), 4000.0);
    e.inventory = Bag::from([("harvest_crown".into(), 1), ("bone_meal".into(), 2), ("wheat".into(), 20), ("holy_water".into(), 2), ("water".into(), 2)]);
    begin(&mut w, &c, "edda", Action::Craft { recipe: "quicken_furrows".into(), times: 1 }, "", &mut log).unwrap();
    w.tick += 4;
    complete(&mut w, &c, "edda", &mut log);
    assert_eq!(w.relation(&a, &b), 10);
    assert!(w.places["fields"].lamplit >= w.tick + 29 * 24);
}

// Rule: a lullaby puts everyone else here to sleep, never the singer (session 268).
#[test]
fn a_lullaby_sleeps_all_but_the_singer() {
    let (mut w, c) = world();
    let mut log = Log::default();
    for id in ["mordekai", "edda", "grist"] {
        let o = w.characters.get_mut(id).unwrap();
        (o.place, o.activity, o.asleep) = ("necropolis".into(), None, false);
    }
    let m = w.characters.get_mut("edda").unwrap();
    m.skills.insert("performing".into(), 1000.0);
    m.inventory = Bag::from([("candle".into(), 2)]);
    // Wax in the ears keeps one awake and is spent.
    w.characters.get_mut("grist").unwrap().inventory = Bag::from([("ear_stoppers".into(), 2)]);
    // Its option names who would sleep: the Stair fumed its own folk asleep taking the smoke for an item (session 1290).
    let sleeper = w.char_name("mordekai");
    assert!(choices(&w, &c, "edda").iter().any(|x| x.label.contains("falls asleep") && x.label.contains(&sleeper)));
    begin(&mut w, &c, "edda", Action::Craft { recipe: "sing_lullaby".into(), times: 1 }, "", &mut log).unwrap();
    w.tick += 1;
    complete(&mut w, &c, "edda", &mut log);
    assert!(w.characters["mordekai"].asleep && !w.characters["grist"].asleep && !w.characters["edda"].asleep);
    assert_eq!(w.characters["grist"].inventory.get("ear_stoppers"), Some(&1));
}

// Rule: dice only move coins between the players, a sharp eye spotting loaded dice or not;
// a spot chance over 1 from investigation 100 would panic.
#[test]
fn dice_keep_the_coins_they_move() {
    let (mut w, c) = world();
    let mut log = Log::default();
    for id in ["mordekai", "edda", "grist"] {
        let o = w.characters.get_mut(id).unwrap();
        (o.place, o.activity, o.asleep, o.hunger, o.coins) = ("necropolis".into(), None, false, 0.0, 200);
        o.skills.insert("investigation".into(), 100000.0);
    }
    let e = w.characters.get_mut("edda").unwrap();
    (e.coins, e.inventory) = (3, Bag::from([("loaded_dice".into(), 1)]));
    let all = |w: &World| w.characters.values().map(|o| o.coins).sum::<u32>();
    let before = all(&w);
    begin(&mut w, &c, "edda", Action::Dice { stake: 50 }, "", &mut log).unwrap();
    assert_eq!(all(&w), before);
}

// Rule: a bone shrine makes the dead's land only while its people's minions hold the place.
#[test]
fn dead_land_needs_shrine_and_holders() {
    let (mut w, c) = world();
    let id = w.new_id();
    w.places.get_mut("quarry").unwrap().buildings.push(Building { id, kind: "bone_shrine".into(), faction: Some("vel".into()), ..Default::default() });
    let edda = w.characters.get_mut("edda").unwrap();
    edda.place = "quarry".into();
    assert_eq!(land_mult(&w, &c, &w.characters["edda"]), 1.0);
    let m = w.creatures.iter_mut().find(|m| m.faction.as_deref() == Some("vel")).unwrap();
    (m.place, m.order) = ("quarry".into(), Order::Hold { place: "quarry".into() });
    assert_eq!(land_mult(&w, &c, &w.characters["edda"]), 0.6);
}

// Rule: the caravan never sells for less than it would pay (buy-and-resell would print coins).
#[test]
fn the_caravan_cannot_be_resold_to_for_profit() {
    let (w, c) = world();
    for k in c.items.keys() {
        assert!(caravan_asks(&c, k) > caravan_pays(&w, &c, k), "{k}");
    }
}

// Rule: an order's pay is held until delivery, and goods left for someone away wait
// where they ordered them until they come (easy to break: pay twice, or goods lost).
#[test]
fn an_order_pays_on_delivery_and_waits_for_its_buyer() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.characters["edda"].place.clone();
    let away = w.places.keys().find(|p| **p != home).unwrap().clone();
    w.characters.get_mut("edda").unwrap().coins = 50;
    w.characters.get_mut("brann").unwrap().inventory.insert("sword".into(), 1);
    begin(&mut w, &c, "edda", Action::Order { item: "sword".into(), count: 1, pay: 40, maker: "brann".into(), store: false }, "", &mut log).unwrap();
    assert_eq!(w.characters["edda"].coins, 10);
    let id = w.orders[0].id;
    let brann = w.characters.get_mut("brann").unwrap();
    (brann.place, brann.activity, brann.coins) = (away.clone(), None, 0);
    brann.inventory.insert("sword".into(), 1);
    assert!(begin(&mut w, &c, "brann", Action::Deliver { order: id }, "", &mut log).is_err());
    w.characters.get_mut("brann").unwrap().place = home.clone();
    w.characters.get_mut("edda").unwrap().place = away.clone();
    begin(&mut w, &c, "brann", Action::Deliver { order: id }, "", &mut log).unwrap();
    assert_eq!(w.characters["brann"].coins, 40);
    assert!(w.orders[0].ready && !w.characters["edda"].inventory.contains_key("sword"));
    settle_orders(&mut w, &c, &mut log);
    assert_eq!(w.orders.len(), 1);
    w.characters.get_mut("edda").unwrap().place = home;
    settle_orders(&mut w, &c, &mut log);
    assert!(w.orders.is_empty() && w.characters["edda"].inventory["sword"] == 1);
}

// Bug seen in session 2528: Ted gave Iven the hoops Iven had on order, unpaid; such a gift fills the order.
#[test]
fn a_gift_of_what_is_on_order_is_paid() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.characters.get_mut("edda").unwrap().coins = 50;
    w.characters.get_mut("brann").unwrap().inventory.insert("sword".into(), 1);
    begin(&mut w, &c, "edda", Action::Order { item: "sword".into(), count: 1, pay: 40, maker: "brann".into(), store: false }, "", &mut log).unwrap();
    let home = w.characters["edda"].place.clone();
    let brann = w.characters.get_mut("brann").unwrap();
    (brann.place, brann.activity, brann.coins) = (home, None, 0);
    brann.inventory.insert("sword".into(), 1);
    begin(&mut w, &c, "brann", Action::Give { to: "edda".into(), items: Bag::from([("sword".into(), 1)]) }, "", &mut log).unwrap();
    assert_eq!(w.characters["brann"].coins, 40);
}

// Bug seen in sessions 1484-1503: 33 orders sent with "pay":0 failed; a pay of 0 is the going price.
#[test]
fn an_order_with_no_pay_offers_the_going_price() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.characters.get_mut("edda").unwrap().coins = 500;
    begin(&mut w, &c, "edda", Action::Order { item: "stone".into(), count: 10, pay: 0, maker: String::new(), store: false }, "", &mut log).unwrap();
    let want = (going_price(&w, &c, "stone") * 10).max(10);
    assert_eq!((w.orders[0].pay, w.characters["edda"].coins), (want, 500 - want));
}

// Bug seen in session 960: Garrick's pack held 30 of Ted's 50 stone and he could never deliver;
// in person a part goes, paid its share, and the rest stays ordered.
#[test]
fn an_order_may_be_delivered_in_part_in_person() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.characters.get_mut("edda").unwrap().coins = 50;
    w.characters.get_mut("brann").unwrap().inventory.insert("stone".into(), 1);
    begin(&mut w, &c, "edda", Action::Order { item: "stone".into(), count: 10, pay: 50, maker: "brann".into(), store: false }, "", &mut log).unwrap();
    let id = w.orders[0].id;
    let brann = w.characters.get_mut("brann").unwrap();
    (brann.place, brann.activity, brann.coins) = (w.orders[0].place.clone(), None, 0);
    brann.inventory.insert("stone".into(), 4);
    begin(&mut w, &c, "brann", Action::Deliver { order: id }, "", &mut log).unwrap();
    assert_eq!((w.characters["brann"].coins, w.characters["edda"].inventory["stone"]), (20, 4));
    assert_eq!((w.orders[0].count, w.orders[0].pay), (6, 30));
}

// Bug seen in session 2520: Alban's 2 coffers ordered of Beard stood while Beard was home with 4 in
// the Pact's store; an order of oneself, like one of one's people, goes from the store by runner.
#[test]
fn an_order_of_oneself_is_sent_from_the_store_at_home() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let fid = w.factions.keys().find(|f| **f != w.characters["edda"].faction).unwrap().clone();
    w.characters.get_mut("brann").unwrap().faction = fid.clone();
    let home = w.factions[&fid].home.clone();
    let away = w.places.keys().find(|p| **p != home && w.route(&home, p, "brann").is_some()).unwrap().clone();
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.place, edda.coins) = (away, 50);
    begin(&mut w, &c, "edda", Action::Order { item: "stone".into(), count: 4, pay: 40, maker: "brann".into(), store: false }, "", &mut log).unwrap();
    let id = w.orders[0].id;
    w.factions.get_mut(&fid).unwrap().stockpile.insert("stone".into(), 10);
    let brann = w.characters.get_mut("brann").unwrap();
    (brann.place, brann.activity) = (home, None);
    brann.inventory.remove("stone");
    begin(&mut w, &c, "brann", Action::Deliver { order: id }, "", &mut log).unwrap();
    assert!(w.orders[0].ready && w.factions[&fid].stockpile["stone"] == 6);
}

// Rule (trial, Nov 21 2026): a store order is paid from the treasury, capped at a fiftieth, filled
// only by another people into the stockpile, and lapsed its pay goes back to the treasury, not a purse.
#[test]
fn a_store_order_pays_from_the_treasury_into_the_stockpile() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let fid = w.characters["edda"].faction.clone();
    let other = w.factions.keys().find(|f| **f != fid).unwrap().clone();
    let home = w.factions[&fid].home.clone();
    w.factions.get_mut(&fid).unwrap().treasury = 5000;
    w.factions.get_mut(&fid).unwrap().stockpile.remove("stone");
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.place, edda.coins) = (home.clone(), 0);
    begin(&mut w, &c, "edda", Action::Order { item: "stone".into(), count: 10, pay: 500, maker: String::new(), store: true }, "", &mut log).unwrap();
    assert_eq!((w.orders[0].pay, w.factions[&fid].treasury), (100, 4900));
    let id = w.orders[0].id;
    let brann = w.characters.get_mut("brann").unwrap();
    (brann.place, brann.activity, brann.coins, brann.faction) = (home.clone(), None, 0, fid.clone());
    brann.inventory.insert("stone".into(), 10);
    assert!(begin(&mut w, &c, "brann", Action::Deliver { order: id }, "", &mut log).is_err());
    w.characters.get_mut("brann").unwrap().faction = other;
    begin(&mut w, &c, "brann", Action::Deliver { order: id }, "", &mut log).unwrap();
    assert_eq!((w.characters["brann"].coins, w.factions[&fid].stockpile["stone"]), (100, 10));
    assert!(w.orders.is_empty() && !w.characters["edda"].inventory.contains_key("stone"));
    w.characters.get_mut("edda").unwrap().activity = None;
    begin(&mut w, &c, "edda", Action::Order { item: "wood".into(), count: 5, pay: 50, maker: String::new(), store: true }, "", &mut log).unwrap();
    w.tick += 7 * 24;
    settle_orders(&mut w, &c, &mut log);
    assert_eq!((w.orders.len(), w.factions[&fid].treasury, w.characters["edda"].coins), (0, 4900, 0));
    // Trial 1121-0702 retried: 0 deliveries in 3 shadows, as only a carrier at the board could fill one.
    // One of another people fills it from their own store at home by runner, keeping a quarter of the pay.
    let other = w.characters["brann"].faction.clone();
    let theirs = w.factions[&other].home.clone();
    assert_ne!(theirs, home);
    w.factions.get_mut(&other).unwrap().stockpile.insert("stone".into(), 20);
    let t0 = w.factions[&other].treasury;
    w.characters.get_mut("edda").unwrap().activity = None;
    begin(&mut w, &c, "edda", Action::Order { item: "stone".into(), count: 10, pay: 80, maker: String::new(), store: true }, "", &mut log).unwrap();
    let id = w.orders[0].id;
    let brann = w.characters.get_mut("brann").unwrap();
    (brann.place, brann.activity, brann.coins) = (theirs, None, 0);
    brann.inventory.remove("stone");
    let mut out = Vec::new();
    order_choices(&w, &c, &w.characters["brann"], &mut out);
    assert!(out.iter().any(|x| x.label.starts_with(&format!("fill order #{id}:"))), "{:?}", out.iter().map(|x| &x.label).collect::<Vec<_>>());
    begin(&mut w, &c, "brann", Action::Deliver { order: id }, "", &mut log).unwrap();        assert_eq!((w.characters["brann"].coins, w.factions[&other].treasury - t0, w.factions[&other].stockpile["stone"]), (20, 60, 10));
    w.tick += 7 * 24;
    settle_orders(&mut w, &c, &mut log);
    assert_eq!((w.orders.len(), w.factions[&fid].stockpile["stone"]), (0, 20));
}

// Rule (trial, Nov 25 2026): below 500 in the treasury a store order is paid from the poster's purse,
// and lapsed or called off its pay goes back to that purse, not the treasury.
#[test]
fn a_patron_store_order_pays_from_and_back_to_the_purse() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let fid = w.characters["edda"].faction.clone();
    let home = w.factions[&fid].home.clone();
    w.factions.get_mut(&fid).unwrap().treasury = 100;
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.place, edda.coins) = (home, 1000);
    begin(&mut w, &c, "edda", Action::Order { item: "stone".into(), count: 10, pay: 300, maker: String::new(), store: true }, "", &mut log).unwrap();
    assert_eq!((w.orders[0].patron, w.characters["edda"].coins, w.factions[&fid].treasury), (true, 700, 100));
    w.tick += 7 * 24;
    settle_orders(&mut w, &c, &mut log);
    assert_eq!((w.orders.len(), w.characters["edda"].coins, w.factions[&fid].treasury), (0, 1000, 100));
}

// Bug (live 1914-1921): store orders named token pay (Bennet 50 plank for 10 coins) and the store's spare
// goods never paid; a store order under a third of the going worth pays that worth, here all in kind.
#[test]
fn a_token_store_order_pays_the_going_worth() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let fid = w.characters["edda"].faction.clone();
    let home = w.factions[&fid].home.clone();
    let f = w.factions.get_mut(&fid).unwrap();
    (f.treasury, f.stockpile) = (0, Bag::from([("wood".into(), 300)]));
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.place, edda.coins) = (home, 0);
    begin(&mut w, &c, "edda", Action::Order { item: "stone".into(), count: 20, pay: 1, maker: String::new(), store: true }, "", &mut log).unwrap();
    let o = &w.orders[0];
    assert!(o.count == 20 && o.worth * 3 >= (going_price(&w, &c, "stone") * 20).max(20), "{o:?}");
}

// Rule (trial, Nov 24 2026): a store order past the treasury and purse pays in the store's spare goods,
// set aside: filled, they go to the filler's people's store; lapsed, back to the stockpile, none lost or made.
#[test]
fn a_store_order_pays_in_kind_and_its_goods_are_kept() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let fid = w.characters["edda"].faction.clone();
    let home = w.factions[&fid].home.clone();
    let f = w.factions.get_mut(&fid).unwrap();
    (f.treasury, f.stockpile) = (0, Bag::from([("wood".into(), 300)]));
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.place, edda.coins) = (home.clone(), 0);
    begin(&mut w, &c, "edda", Action::Order { item: "stone".into(), count: 10, pay: 30, maker: String::new(), store: true }, "", &mut log).unwrap();
    let o = w.orders[0].clone();
    assert!(o.pay == 0 && o.goods["wood"] > 0 && o.worth > 0, "{o:?}");
    assert_eq!(w.factions[&fid].stockpile["wood"] + o.goods["wood"], 300);
    let other = w.factions.keys().find(|f| **f != fid).unwrap().clone();
    let brann = w.characters.get_mut("brann").unwrap();
    (brann.place, brann.activity, brann.faction) = (home.clone(), None, other.clone());
    brann.inventory.insert("stone".into(), 10);
    let had = w.factions[&other].stockpile.get("wood").copied().unwrap_or(0);
    begin(&mut w, &c, "brann", Action::Deliver { order: o.id }, "", &mut log).unwrap();
    assert_eq!((w.factions[&other].stockpile["wood"] - had, w.factions[&fid].stockpile["stone"]), (o.goods["wood"], 10));
    w.characters.get_mut("edda").unwrap().activity = None;
    w.tick += 24;
    begin(&mut w, &c, "edda", Action::Order { item: "iron_ore".into(), count: 5, pay: 20, maker: String::new(), store: true }, "", &mut log).unwrap();
    let before = w.factions[&fid].stockpile["wood"] + w.orders[0].goods["wood"];
    w.tick += 7 * 24;
    settle_orders(&mut w, &c, &mut log);
    assert_eq!((w.orders.len(), w.factions[&fid].stockpile["wood"]), (0, before));
}

// Rule: ordering an item again replaces the standing order and its held pay comes back
// (14 re-orders to change maker or pay failed in session 240; easy to break: pay twice).
#[test]
fn a_new_order_for_the_same_item_replaces_the_old() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.characters.get_mut("edda").unwrap().coins = 50;
    // Bug seen in session 2004: the League ordered bread of its own folk ~20 times, none carrying any, no oven at home.
    let e = begin(&mut w, &c, "edda", Action::Order { item: "sword".into(), count: 1, pay: 40, maker: "brann".into(), store: false }, "", &mut log).unwrap_err();
    assert!(e.contains("of your people carries no sword"), "{e}");
    w.characters.get_mut("brann").unwrap().inventory.insert("sword".into(), 1);
    begin(&mut w, &c, "edda", Action::Order { item: "sword".into(), count: 1, pay: 40, maker: "brann".into(), store: false }, "", &mut log).unwrap();
    w.characters.get_mut("edda").unwrap().activity = None;
    begin(&mut w, &c, "edda", Action::Order { item: "sword".into(), count: 1, pay: 45, maker: String::new(), store: false }, "", &mut log).unwrap();
    assert_eq!((w.orders.len(), w.orders[0].pay, w.characters["edda"].coins), (1, 45, 5));
}

// Bug seen in sessions 1533-1536 (chat note 309.1): Corvin re-posted the same board order 25 times
// at new prices, an hour each; within a day it stands, and a named maker still takes it over.
#[test]
fn a_board_order_is_not_reposted_at_a_new_price_the_same_day() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.characters.get_mut("edda").unwrap().coins = 100;
    w.characters.get_mut("brann").unwrap().skills.insert("smithing".into(), 10000.0);
    begin(&mut w, &c, "edda", Action::Order { item: "sword".into(), count: 1, pay: 40, maker: "none".into(), store: false }, "", &mut log).unwrap();
    w.characters.get_mut("edda").unwrap().activity = None;
    let e = begin(&mut w, &c, "edda", Action::Order { item: "sword".into(), count: 1, pay: 30, maker: String::new(), store: false }, "", &mut log).unwrap_err();
    assert!(e.contains("has stood on the board"), "{e}");
    // Session 1545: Seraphine's dearer bids for honey (40, 50, 100) were refused as churn; a raise stands in place.
    begin(&mut w, &c, "edda", Action::Order { item: "sword".into(), count: 1, pay: 60, maker: String::new(), store: false }, "", &mut log).unwrap();
    w.characters.get_mut("edda").unwrap().activity = None;
    assert_eq!((w.orders.len(), w.orders[0].pay, w.characters["edda"].coins), (1, 60, 40));
    // Session 1539: the option still said "ordering again replaces it", and 9 re-posts failed.
    let mut out = Vec::new();
    order_choices(&w, &c, &w.characters["edda"], &mut out);
    assert!(out[0].label.contains("on the board till") && !out[0].label.contains("ordering again replaces it"), "{}", out[0].label);
    w.characters.get_mut("brann").unwrap().inventory.insert("sword".into(), 1);
    begin(&mut w, &c, "edda", Action::Order { item: "sword".into(), count: 1, pay: 60, maker: "brann".into(), store: false }, "", &mut log).unwrap();
    assert_eq!((w.orders.len(), w.orders[0].maker.as_str(), w.characters["edda"].coins), (1, "brann", 40));
    // Session 1635: Fuocanti swung his steel between Raivo and the board 8 times in 30 hours; a maker's order stands its day too.
    w.characters.get_mut("edda").unwrap().activity = None;
    let e = begin(&mut w, &c, "edda", Action::Order { item: "sword".into(), count: 1, pay: 60, maker: String::new(), store: false }, "", &mut log).unwrap_err();
    assert!(e.contains("has stood with"), "{e}");
    // Session 1692: Beard raised Will's plough order to 2,000 coins, told only to order it of Will; the
    // refusal names the recipe the maker lacks parts for, not the maker it already stands with.
    let (rid, _) = crate::view::order_lack(&w, &c, &w.characters["brann"], "sword", &Bag::new()).expect("brann makes swords");
    assert!(e.contains(&format!("makes it by {rid}")) && !e.contains("[brann]"), "{e}");
    // Session 1884: the hardest recipe was named, smiths sent to melt swords for iron ingots.
    assert_eq!(crate::view::order_lack(&w, &c, &w.characters["brann"], "iron_ingot", &Bag::new()).unwrap().0, "smelt_iron");
    // Session 1683: Vittoria re-posted her biscuits ~20 times from one board to the next; it stands from elsewhere too.
    let far = w.places.keys().find(|p| **p != w.characters["edda"].place).unwrap().clone();
    w.characters.get_mut("edda").unwrap().place = far;
    let e = begin(&mut w, &c, "edda", Action::Order { item: "sword".into(), count: 1, pay: 60, maker: String::new(), store: false }, "", &mut log).unwrap_err();
    assert!(e.contains("has stood with") && w.orders.len() == 1, "{e}");
}

// Bug seen in session 864: told "Ashford Folk [ashford] keeps 1 in store", Ted and Nick ordered
// from "ashford" four times and were refused; any of that people fills it.
#[test]
fn an_order_may_name_a_people() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let other = w.factions.keys().find(|f| **f != w.characters["edda"].faction).unwrap().clone();
    w.characters.get_mut("brann").unwrap().faction = other.clone();
    w.characters.get_mut("edda").unwrap().coins = 50;
    begin(&mut w, &c, "edda", Action::Order { item: "sword".into(), count: 1, pay: 40, maker: other.clone(), store: false }, "", &mut log).unwrap();
    assert_eq!(w.orders[0].maker, other);
    let brann = w.characters.get_mut("brann").unwrap();
    (brann.place, brann.activity) = (w.orders[0].place.clone(), None);
    brann.inventory.insert("sword".into(), 1);
    let (id, coins) = (w.orders[0].id, w.characters["brann"].coins);
    begin(&mut w, &c, "brann", Action::Deliver { order: id }, "", &mut log).unwrap();
    assert_eq!(w.characters["brann"].coins, coins + 40);
}

// Bug seen in session 1125: Vaelith ordered 2 plank of the Pact from 14h off, and the Pact at
// Bloodbriar tried 4 times to hand them to her absent self: a people sends it from home by runner.
#[test]
fn a_people_sends_an_order_from_home_by_runner() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let other = w.factions.keys().find(|f| **f != w.characters["edda"].faction).unwrap().clone();
    let home = w.factions[&other].home.clone();
    w.characters.get_mut("brann").unwrap().faction = other.clone();
    w.characters.get_mut("edda").unwrap().coins = 50;
    begin(&mut w, &c, "edda", Action::Order { item: "sword".into(), count: 1, pay: 40, maker: other, store: false }, "", &mut log).unwrap();
    assert_ne!(w.orders[0].place, home);
    let brann = w.characters.get_mut("brann").unwrap();
    (brann.place, brann.activity) = (home, None);
    brann.inventory.insert("sword".into(), 1);
    let id = w.orders[0].id;
    begin(&mut w, &c, "brann", Action::Deliver { order: id }, "", &mut log).unwrap();
    assert!(w.orders[0].ready && w.orders[0].due > w.tick);
    w.characters.get_mut("edda").unwrap().activity = None;
    settle_orders(&mut w, &c, &mut log);
    assert_eq!(w.orders.len(), 1);
    w.tick = w.orders[0].due;
    settle_orders(&mut w, &c, &mut log);
    assert!(w.orders.is_empty() && w.characters["edda"].inventory["sword"] == 1);
}

// Bug seen in the first live session: Luna wrote "Old Barrow" for a place id.
#[test]
fn names_resolve_to_ids() {
    let (w, c) = world();
    assert_eq!(find_place(&w, "Old Barrow"), "barrow");
    assert_eq!(find_place(&w, "the crossroads"), "crossroads");
    assert_eq!(find_place(&w, "Ashford Infirmary"), "ashford");
    assert_eq!(find_place(&w, "St. Aud’s Tithe Barn"), "abbey");
    assert_eq!(find_place(&w, "smugglers_stair"), "smugglers");
    // Session 674: a people or part of one place's name.
    assert_eq!(find_place(&w, "Vel"), "necropolis");
    assert_eq!(find_place(&w, "East Road"), "eastroad");
    assert_eq!(find_place(&w, "Wolf's Queen Cairn"), "wolfcairn");
    assert_eq!(find_place(&w, "Hartsfell"), "hartsfell");
    // Session 1329: minions sent to "apiary #6512", a building by its number.
    if let Some((pid, b)) = w.places.iter().find_map(|(pid, p)| p.buildings.first().map(|b| (pid.clone(), b))) {
        assert_eq!(find_place(&w, &format!("{} #{}", b.kind, b.id)), pid);
    }
    assert_eq!(find_char(&w, "Mordekai"), "mordekai");
    assert_eq!(find_char(&w, "Sister Ysolde"), "ysolde");
    // Session 819: a titled name's first words, and the whole name off by a letter or two.
    let mut w2 = w.clone();
    w2.characters.get_mut("mordekai").unwrap().name = "Mordekai Vane — The Keeper of Whispers".into();
    assert_eq!(find_char(&w2, "mordekai_vane"), "mordekai");
    w2.characters.get_mut("ysolde").unwrap().name = "Viihdyttäjä Aki".into();
    assert_eq!(find_char(&w2, "viihdyttja_aki"), "ysolde");
    assert_eq!(find_char(&w, "deer #2766"), "creature:2766");
    assert_eq!(find_char(&w, "2766"), "creature:2766");
    assert_eq!(find_item(&c, "iron ore"), "iron_ore");
    assert_eq!(find_item(&c, "planks"), "plank");
    assert_eq!(find_item(&c, "coins"), COINS);
    assert_eq!(find_item(&c, "bone"), "bones");
    assert_eq!(find_item(&c, "iron_tool"), "tools");
    assert_eq!(find_item(&c, "healing salves"), "salve");
    assert_eq!(find_item(&c, "healing_sal\u{200b}ve"), "salve");
    assert_eq!(find_item(&c, "healing_sal_ve"), "salve");
    assert_eq!(find_item(&c, "mason's maul"), "maul");
    assert_eq!(find_item(&c, "vel_bone_toll_token"), find_item(&c, "Vel's bone toll-token"));
    assert_eq!(find_recipe(&c, "grave_rot_powder"), "grind_grave_rot");
}

// The skill cap: past 700 levels the skill used longest ago fades, never the one practised.
#[test]
fn past_the_skill_cap_the_oldest_skill_fades() {
    let (mut w, _) = world();
    let edda = w.characters.get_mut("edda").unwrap();
    edda.skills = (0..7).map(|i| (format!("s{i}"), 10000.0)).collect();
    edda.skill_used = (0..7).map(|i| (format!("s{i}"), 100 + i as u64)).collect();
    edda.skills.insert("weaving".into(), 0.0);
    practice(200, edda, "weaving", 4.0);
    assert_eq!(skill_total(edda), SKILL_CAP);
    assert_eq!(skill_level(edda, "weaving"), 2);
    assert_eq!(skill_level(edda, "s0"), 98);
    assert_eq!(skill_level(edda, "s1"), 100);
}

// Bugs seen in review: "times": 1000 made 1000 batches for the price of
// five, and a craft cut short at nightfall still gave every batch.
#[test]
fn craft_is_clamped_and_cut_short() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let edda = w.characters.get_mut("edda").unwrap();
    edda.inventory.insert("wood".into(), 20);
    edda.inventory.remove("plank");
    begin(&mut w, &c, "edda", Action::Craft { recipe: "saw_planks".into(), times: 1000 }, "", &mut log).unwrap();
    assert_eq!(w.characters["edda"].inventory["wood"], 10);
    let act = w.characters["edda"].activity.as_ref().unwrap();
    w.tick = act.started + (act.ends - act.started) / 2;
    complete(&mut w, &c, "edda", &mut log);
    let inv = &w.characters["edda"].inventory;
    assert!(inv["plank"] < 10 && inv["wood"] + inv["plank"] == 20, "{inv:?}");
}

// Bug: work cut off by a fight or a gaol lost its inputs (Edda, felled while sawing 20 wood,
// kept 10 wood and no planks; engine review, Oct 22).
#[test]
fn work_cut_off_by_a_gaol_keeps_its_inputs() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let here = w.characters["edda"].place.clone();
    w.places.get_mut(&here).unwrap().buildings.push(Building { id: 997, kind: "gaol".into(), faction: Some("ashford".into()), ..Default::default() });
    let edda = w.characters.get_mut("edda").unwrap();
    edda.inventory.insert("wood".into(), 20);
    edda.inventory.remove("plank");
    begin(&mut w, &c, "edda", Action::Craft { recipe: "saw_planks".into(), times: 1000 }, "", &mut log).unwrap();
    let act = w.characters["edda"].activity.as_ref().unwrap();
    w.tick = act.started + (act.ends - act.started) / 2;
    assert!(!hold(&mut w, &c, "edda", 0, &mut log).is_empty());
    let inv = &w.characters["edda"].inventory;
    assert_eq!(inv["wood"] + inv.get("plank").copied().unwrap_or(0), 20, "{inv:?}");
}

// Rule: sown wheat stands in the farm's field to gather, not in the sower's pack (Aki, session 448).
#[test]
fn sown_wheat_stands_in_the_field() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.characters["edda"].place.clone();
    let mut field = Resource { def: c.buildings["farm"].resource.clone().unwrap(), building: Some(992), found: false, used: 0, sown: 0 };
    field.def.stock = 0.0;
    let p = w.places.get_mut(&home).unwrap();
    p.buildings.push(Building { id: 992, kind: "farm".into(), faction: Some("ashford".into()), ..Default::default() });
    p.resources.push(field);
    w.characters.get_mut("edda").unwrap().inventory = Bag::from([("wheat".to_string(), 4)]);
    begin(&mut w, &c, "edda", Action::Craft { recipe: "sow_wheat".into(), times: 5 }, "", &mut log).unwrap();
    w.tick = w.characters["edda"].activity.as_ref().unwrap().ends;
    complete(&mut w, &c, "edda", &mut log);
    assert_eq!(w.places[&home].resources.iter().find(|r| r.building == Some(992)).unwrap().def.stock, 12.0);
    assert!(!w.characters["edda"].inventory.contains_key("wheat"));
    assert!(craft_blocker(&w, &c, &w.characters["edda"], "sow_wheat").is_some(), "a field of 12 of 20 takes no more 12");
    // Rule: a field takes one sowing a day (Aki sowed Ashford's hives 24 times in session 479).
    w.places.get_mut(&home).unwrap().resources.iter_mut().find(|r| r.building == Some(992)).unwrap().def.stock = 0.0;
    w.characters.get_mut("edda").unwrap().inventory = Bag::from([("wheat".to_string(), 4)]);
    assert!(craft_blocker(&w, &c, &w.characters["edda"], "sow_wheat").is_some_and(|why| why.contains("one sowing a day")));
    w.tick += SOW_GAP;
    assert_eq!(craft_blocker(&w, &c, &w.characters["edda"], "sow_wheat"), None);
    // Rule: bone meal at hand goes in with the seed by itself, 18 not 12 (session 1588: no one
    // chose the manured sowing in 14 days while Bloodbriar's fields ran bare).
    w.characters.get_mut("edda").unwrap().inventory = Bag::from([("wheat".to_string(), 4), ("bone_meal".to_string(), 2)]);
    begin(&mut w, &c, "edda", Action::Craft { recipe: "sow_wheat".into(), times: 1 }, "", &mut log).unwrap();
    w.tick = w.characters["edda"].activity.as_ref().unwrap().ends;
    complete(&mut w, &c, "edda", &mut log);
    assert_eq!(w.places[&home].resources.iter().find(|r| r.building == Some(992)).unwrap().def.stock, 18.0);
    assert_eq!(w.characters["edda"].inventory.get("bone_meal"), Some(&1));
}

#[test]
fn pry_naming_no_one_means_the_dead_named_in_the_asking() {
    // Veyra pried into "the dead" for Hesk's casebook 3 times for nothing (session 564).
    let (mut w, c) = world();
    let mut log = Log::default();
    let dead = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
    w.characters.get_mut(&dead).unwrap().alive = false;
    let name = w.characters[&dead].name.clone();
    assert!(pry(&mut w, &c, "edda", "the dead", "the gold", &mut log).is_err_and(|e| e.contains(&format!("[{dead}]"))));
    assert!(pry(&mut w, &c, "edda", "the dead", &format!("{name}'s casebook"), &mut log).is_ok());
}

#[test]
fn pry_naming_a_people_or_a_first_name_picks_one_here() {
    // Vaelith pried into "the_black_library" and Mara into "Corvin Shadeblade" for nothing (Nov 2026).
    let (mut w, c) = world();
    let mut log = Log::default();
    let other = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
    let place = w.characters["edda"].place.clone();
    let o = w.characters.get_mut(&other).unwrap();
    o.place = place;
    let (first, folk) = (o.name.split_whitespace().next().unwrap().to_string(), o.faction.clone());
    assert!(pry(&mut w, &c, "edda", &format!("{first} Shadeblade"), "the gold", &mut log).is_ok());
    assert!(folk.is_empty() || pry(&mut w, &c, "edda", &folk, "the gold", &mut log).is_ok());
    // Corvin Thorne pried "black_library" for the_black_library twice (session 1626); or the place one stands in.
    assert!(folk.is_empty() || pry(&mut w, &c, "edda", folk.trim_start_matches("the_"), "the gold", &mut log).is_ok());
    let here = w.place_name(&w.characters["edda"].place);
    assert!(pry(&mut w, &c, "edda", &here, "the gold", &mut log).is_ok());
    w.characters.get_mut(&other).unwrap().place = "nowhere".into();
    assert!(pry(&mut w, &c, "edda", "the ruins", "the gold", &mut log).is_err_and(|e| e.contains("spying")));
}

#[test]
fn pry_by_a_far_ones_id_means_a_namesake_here() {
    // Corvin Thorne pried "seraphine" (Seraphine Vex, far) meaning Seraphine Voss at home here, 3 times (session 1263).
    let (mut w, c) = world();
    let mut log = Log::default();
    let other = w.characters.keys().find(|k| *k != "edda" && *k != "brann").unwrap().clone();
    let place = w.characters["edda"].place.clone();
    w.characters.get_mut("brann").unwrap().place = "nowhere".into();
    let o = w.characters.get_mut(&other).unwrap();
    o.place = place;
    o.name = "Brann Voss".into();
    assert!(pry(&mut w, &c, "edda", "brann", "the gold", &mut log).is_ok());
    w.characters.get_mut(&other).unwrap().place = "nowhere".into();
    assert!(pry(&mut w, &c, "edda", "brann", "the gold", &mut log).is_err_and(|e| e.contains("is not here")));
}

#[test]
fn interrupted_gathering_and_crafting_teach_only_elapsed_hours() {
    for (action, skill) in [
        (Action::Gather { item: "wood".into(), hours: 6, at: None }, "woodcutting"),
        (Action::Craft { recipe: "saw_planks".into(), times: 3 }, "carpentry"),
    ] {
        for elapsed in [0, 1, 6, 8] {
            let (mut w, c) = world();
            let mut log = Log::default();
            w.tick = 21;
            let edda = w.characters.get_mut("edda").unwrap();
            edda.place = "greenwood".into();
            edda.inventory = Bag::from([("wood".into(), 20)]);
            begin(&mut w, &c, "edda", action.clone(), "", &mut log).unwrap();
            assert!(!w.characters["edda"].skills.contains_key(skill));
            assert!(!w.characters["edda"].skill_used.contains_key(skill));
            // Deferred practice survives a save and reload mid-activity.
            let saved = serde_json::to_value(&w.characters["edda"].activity).unwrap();
            w.characters.get_mut("edda").unwrap().activity = serde_json::from_value(saved).unwrap();
            w.tick += elapsed;
            complete(&mut w, &c, "edda", &mut log);
            assert_eq!(w.characters["edda"].skills.get(skill).copied().unwrap_or(0.0), elapsed.min(6) as f32);
            if elapsed == 0 {
                assert!(!w.characters["edda"].skill_used.contains_key(skill));
            }
            // Completing an already-finished activity cannot award it again.
            complete(&mut w, &c, "edda", &mut log);
            assert_eq!(w.characters["edda"].skills.get(skill).copied().unwrap_or(0.0), elapsed.min(6) as f32);
        }
    }
}

// Bug: Archeon and Gideon gathered a "1 per 2h" gold bar for 1h and failed (session 612).
#[test]
fn too_few_gather_hours_stretch_to_one_unit() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.characters.get_mut("edda").unwrap().place = "greenwood".into();
    w.places.get_mut("greenwood").unwrap().resources.iter_mut().for_each(|r| r.def.hours_per_unit = 3.0);
    begin(&mut w, &c, "edda", Action::Gather { item: "wood".into(), hours: 1, at: None }, "", &mut log).unwrap();
    let act = w.characters["edda"].activity.as_ref().unwrap();
    assert!(act.pending["wood"] >= 1 && act.ends > w.tick + 1);
}

// Rule (the King's Saw-Mill, Logos wake 1127): a held source is worked only by the people whose land it is.
#[test]
fn a_held_source_is_the_lands_own() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let other = w.factions.keys().find(|f| **f != w.characters["edda"].faction).unwrap().clone();
    w.characters.get_mut("edda").unwrap().place = "greenwood".into();
    let g = w.places.get_mut("greenwood").unwrap();
    g.resources.iter_mut().for_each(|r| r.def.held = true);
    g.owner = Some(other);
    let wood = Action::Gather { item: "wood".into(), hours: 6, at: None };
    assert!(begin(&mut w, &c, "edda", wood.clone(), "", &mut log).unwrap_err().contains("whose land"));
    w.places.get_mut("greenwood").unwrap().owner = Some(w.characters["edda"].faction.clone());
    begin(&mut w, &c, "edda", wood, "", &mut log).unwrap();
}

// Rule (the Crimson Pact's proposal, session 629): a full pack does not stop gathering;
// the overflow goes to the gatherer's people's store.
#[test]
fn gathering_past_a_full_pack_fills_the_peoples_store() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let e = w.characters.get_mut("edda").unwrap();
    e.place = "greenwood".into();
    e.inventory.insert("stone".into(), 200);
    let faction = e.faction.clone();
    let before = w.factions[&faction].stockpile.get("wood").copied().unwrap_or(0);
    begin(&mut w, &c, "edda", Action::Gather { item: "wood".into(), hours: 6, at: None }, "", &mut log).unwrap();
    let planned = w.characters["edda"].activity.as_ref().unwrap().pending["wood"];
    w.tick = w.characters["edda"].activity.as_ref().unwrap().ends;
    complete(&mut w, &c, "edda", &mut log);
    assert_eq!(w.factions[&faction].stockpile["wood"], before + planned);
    assert!(!w.characters["edda"].inventory.contains_key("wood"));
}

// Rule (seafaring, Nov 11 2026): a harbour's deep water is fished only from a ship, and a ship
// serves only one who can sail it (a cog at seafaring 15).
#[test]
fn deep_water_wants_a_ship_one_can_sail() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let here = w.characters["edda"].place.clone();
    let def = c.buildings["harbour"].resource.clone().unwrap();
    w.places.get_mut(&here).unwrap().resources = vec![Resource { def: crate::content::ResourceDef { stock: 50.0, ..def }, building: None, found: false, used: 0, sown: 0 }];
    let fish = Action::Gather { item: "fish".into(), hours: 2, at: None };
    w.characters.get_mut("edda").unwrap().inventory.insert("cog".into(), 1);
    assert!(begin(&mut w, &c, "edda", fish.clone(), "", &mut log).is_err());
    w.characters.get_mut("edda").unwrap().inventory.insert("skiff".into(), 1);
    begin(&mut w, &c, "edda", fish, "", &mut log).unwrap();
}

// Rule (seafaring, Nov 11 2026; Nov 12 a lane only by ship): a ship one can sail crosses a sea lane
// at its pace, and with none (or one too big to sail) there is no way over; a wagon come in by sea is
// fallen on by a pirate there, war or none.
#[test]
fn ships_cross_lanes_faster_and_pirates_fall_on_wagons_by_sea() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let (a, b) = ("ashford".to_string(), "saltmere".to_string());
    w.routes.retain(|(x, y)| !((x == &a && y == &b) || (x == &b && y == &a)));
    let walk = w.route(&a, &b, "edda").map(|r| r.0);
    w.routes.push((a.clone(), b.clone()));
    w.lanes.push((a.clone(), b.clone()));
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.faction) = (a.clone(), "ashford".into());
    w.characters.get_mut("edda").unwrap().inventory.insert("cog".into(), 1);
    assert_eq!(w.route(&a, &b, "edda").map(|r| r.0), walk, "a cog she cannot sail takes her nowhere by sea");
    w.characters.get_mut("edda").unwrap().inventory.insert("skiff".into(), 1);
    assert!(w.route(&a, &b, "edda").unwrap().0 < walk.unwrap_or(u64::MAX));
    assert!(begin(&mut w, &c, "edda", Action::Move { to: b.clone(), carry: Bag::new() }, "", &mut log).is_ok());
    assert!(w.characters["edda"].activity.as_ref().unwrap().label.starts_with("sailing"), "the map draws her ship");
    w.characters.get_mut("edda").unwrap().activity = None;
    // Bug (mend, Nov 23 2026): setting sail may wear the skiff to a broken one (about 1 in 70), and
    // with no ship she was no pirate, so this failed the gate at random and stopped the world.
    w.characters.get_mut("edda").unwrap().inventory.insert("skiff".into(), 1);
    // Edda of Ashford lies in wait at Saltmere for a sea people's wagon from Ashford, no war between them.
    let mut sea = w.factions["ashford"].clone();
    (sea.name, sea.home) = ("Sea Folk".into(), "tidewood".into());
    (sea.hostile, sea.allies) = (Default::default(), Default::default());
    let fid = "sea".to_string();
    w.factions.insert(fid.clone(), sea);
    assert!(!w.is_hostile(&fid, "ashford"));
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.patrol, e.asleep, e.activity) = (b.clone(), true, false, None);
    let tick = w.tick;
    w.factions.get_mut(&fid).unwrap().wagons = vec![Wagon { id: 1, place: a.clone(), heading: Some(b.clone()), way: vec![b.clone()], busy_until: tick, cargo: [("sword".to_string(), 3)].into(), ..Default::default() }];
    crate::economy::step(&mut w, &c, &mut log);
    assert!(w.places[&b].ground.get("sword").is_some_and(|n| *n >= 3), "{:?}", w.factions[&fid].wagons);
}

// Rule: the drowned on a sea lane spend one hallowed thing aboard, and tear the unwarded
// living never below 10 (a cruel sea, not a killing one).
#[test]
fn the_drowned_spend_a_ward_or_tear_never_below_ten() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.health) = ("saltmere".into(), 12.0);
    e.inventory.insert("hallowed_salt".into(), 1);
    let aboard = vec!["edda".to_string()];
    for _ in 0..200 {
        drowned_rise(&mut w, &c, &aboard, &mut log);
        assert!(w.characters["edda"].health >= 10.0);
    }
    assert_eq!(w.characters["edda"].inventory.get("hallowed_salt").copied().unwrap_or(0), 0, "the salt is cast over");
    assert_eq!(w.characters["edda"].health, 10.0, "then the drowned tear her, down to 10");
}

#[test]
// Bug (session 1481): the League went hungry beside its harbour's 120 deep-water fish, for the
// deep is fished only from a ship and the shipless saw no word of it.
fn the_shipless_hear_of_the_deep_water_and_where_a_ship_is_had() {
    let (mut w, c) = world();
    let here = w.characters["edda"].place.clone();
    let mut def = c.buildings["harbour"].resource.clone().unwrap();
    def.stock = 120.0;
    w.places.get_mut(&here).unwrap().resources.push(Resource { def, building: Some(1), found: false, used: 0, sown: 0 });
    let line = untooled_line(&w, &c, &w.characters["edda"]);
    assert!(line.contains("120 fish") && line.contains("fishing skiff") && line.contains("build_skiff"), "{line}");
    w.characters.get_mut("edda").unwrap().inventory.insert("skiff".into(), 1);
    assert!(untooled_line(&w, &c, &w.characters["edda"]).is_empty());
}

// Bug (session 1484): the Stair's cove fished bare, the shipless were told only of the deep water
// and sent "here, 120 left" by the hints, and tried gather_fish as a recipe some 20 times.
#[test]
fn a_bare_shore_is_named_not_the_deep_a_ship_works() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let here = w.characters["edda"].place.clone();
    let deep = c.buildings["harbour"].resource.clone().unwrap();
    let shore = crate::content::ResourceDef { item: "fish".into(), stock: 0.0, regen_per_day: 6.0, source: "the hidden cove".into(), tool: false, ..deep.clone() };
    w.places.get_mut(&here).unwrap().resources = vec![
        Resource { def: shore, building: None, found: false, used: 0, sown: 0 },
        Resource { def: crate::content::ResourceDef { stock: 120.0, ..deep }, building: None, found: false, used: 0, sown: 0 },
    ];
    let err = begin(&mut w, &c, "edda", Action::Gather { item: "fish".into(), hours: 2, at: None }, "", &mut log).unwrap_err();
    assert!(err.contains("no fish is left here") && err.contains("the hidden cove"), "{err}");
    let hints = crate::view::sources(&w, &c, &w.characters["edda"], "fish").join("; ");
    assert!(!hints.contains("120 left") && hints.contains("the hidden cove refills"), "{hints}");
}

// Rule (seafaring, Nov 11 2026): exploring from a harbour with a ship one can sail goes to sea,
// where an island is found once in the world: a hidden place a sea lane out, known to its finder.
// Even a master finds open water one voyage in five (spending no find), so six voyages came
// back empty once in 15,625 runs and stopped the gate (Dec 4, 2026): sail until land is sighted.
#[test]
fn a_voyage_finds_an_island_a_lane_away() {
    let (mut w, mut c) = world();
    c.explore.sea.wrecks.clear();
    let mut log = Log::default();
    let here = w.characters["edda"].place.clone();
    w.places.get_mut(&here).unwrap().buildings.push(Building { id: 1, kind: "harbour".into(), ..Default::default() });
    let e = w.characters.get_mut("edda").unwrap();
    e.inventory.insert("skiff".into(), 1);
    e.skills.insert("seafaring".into(), 1_000_000.0);
    assert!(sea_open(&w, &c, &w.characters["edda"], &here));
    let found = |w: &World| w.places.iter().find(|(_, p)| c.explore.sea.isles.iter().any(|d| d.name == p.name)).map(|(k, _)| k.clone());
    for _ in 0..60 {
        if found(&w).is_some() {
            break;
        }
        let e = w.characters.get_mut("edda").unwrap();
        (e.activity, e.place) = (None, here.clone());
        e.inventory.insert("bread".into(), 10);
        begin(&mut w, &c, "edda", Action::Explore, "", &mut log).unwrap();
    }
    let isle = found(&w).expect("no island in sixty voyages at master seafaring");
    assert!(w.is_lane(&here, &isle) && w.knows_way("edda", &isle) && !w.knows_way("grist", &isle));
}

// Bug (Alban, session 1468): at home with a skiff and no food in the pack, the sea was never
// offered though the store was full of fish, and every skiff made was sold; the store feeds the road.
#[test]
fn a_ship_at_home_goes_to_sea_on_the_store_food() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let fid = w.characters["edda"].faction.clone();
    let home = w.factions[&fid].home.clone();
    w.places.get_mut(&home).unwrap().buildings.push(Building { id: 1, kind: "harbour".into(), ..Default::default() });
    w.factions.get_mut(&fid).unwrap().stockpile.insert("fish".into(), 10);
    let e = w.characters.get_mut("edda").unwrap();
    e.place = home.clone();
    e.inventory.retain(|k, _| c.items.get(k).is_none_or(|d| d.kind != "food" && d.kind != "raw_food"));
    e.inventory.insert("skiff".into(), 1);
    assert!(choices(&w, &c, "edda").iter().any(|o| o.label.starts_with("explore the sea")));
    begin(&mut w, &c, "edda", Action::Explore, "", &mut log).unwrap();
    assert_eq!(w.factions[&fid].stockpile["fish"], 7);
}

// Rule: a region behind hidden places stays out of reach; exploring
// reveals one place at a time.
#[test]
fn hidden_places_open_one_at_a_time() {
    let (mut w, c) = world();
    let mut log = Log::default();
    assert!(w.route("quarry", "cairnridge", "grist").is_none());
    let grist = w.characters.get_mut("grist").unwrap();
    grist.place = "quarry".into();
    grist.inventory.insert("bread".into(), 200);
    for _ in 0..40 {
        if w.knows_way("grist", "rustwater") {
            break;
        }
        begin(&mut w, &c, "grist", Action::Explore, "", &mut log).unwrap();
    }
    assert!(w.route("quarry", "rustwater", "grist").is_some());
    assert!(w.route("quarry", "cairnridge", "grist").is_none());
}

// Rule: a watch post makes unowned land its people's when a road joins it to their land or home,
// and sees a road away (the user, Oct 29 2026; a road at a time since regions, Nov 8 2026).
#[test]
fn a_watch_post_takes_the_land_next_to_its_peoples_and_sees_the_roads() {
    let (mut w, _) = world();
    w.claim_lands();
    let near = |w: &World, pid: &str| w.roads_from(pid).iter().any(|r| w.places[r].owner.as_deref() == Some("ashford"));
    let free = |w: &World, by: bool| w.places.iter().find(|(pid, p)| p.owner.is_none() && !w.factions.values().any(|f| &f.home == *pid) && p.buildings.is_empty() && near(w, pid) == by).map(|(k, _)| k.clone());
    let post = Building { id: 0, kind: "watch_post".into(), faction: Some("ashford".into()), ..Default::default() };
    if let Some(far) = free(&w, false) {
        w.places.get_mut(&far).unwrap().buildings.push(post.clone());
        assert!(w.claim_lands().is_empty(), "a post with no road to its people's land claims nothing");
    }
    let place = free(&w, true).unwrap();
    w.places.get_mut(&place).unwrap().buildings.push(post);
    assert_eq!(w.claim_lands(), vec![(place.clone(), "ashford".to_string())]);
    let road = w.roads_from(&place)[0].clone();
    assert!(w.watched("ashford").contains(&road) && !w.watched("vel").contains(&road));
}

// Rule: a people's land grows toward the place it makes for a road at a time: the next step is the
// free place on the way that a road joins to its land, another people's land shuts a way, and the
// aim is let go once the place is anyone's (the user, Nov 10 2026: the player picks the direction).
#[test]
fn land_grows_toward_the_place_made_for_a_road_at_a_time() {
    let (mut w, c) = world();
    w.claim_lands();
    let free = |w: &World, p: &str| w.places[p].owner.is_none() && !w.factions.values().any(|f| f.home == p);
    // A free place two roads from Ashford's home, by a free place between.
    let (mid, far) = w.roads_from("ashford").into_iter().filter(|m| free(&w, m)).find_map(|m| w.roads_from(&m).into_iter().find(|t| free(&w, t) && !w.roads_from(t).contains(&"ashford".to_string())).map(|t| (m, t))).unwrap();
    crate::economy::lever(&mut w, &c, "ashford", "expand", &format!("{far}=on"), &mut Log::default()).unwrap();
    let (to, step) = w.expand_step("ashford").unwrap();
    assert_eq!(to, far);
    let step = step.unwrap();
    assert!(free(&w, &step) && w.roads_from(&step).contains(&"ashford".to_string()) && w.roads_from(&step).contains(&far), "the step is a road from Ashford and a road from {far}: {step} (or {mid})");
    assert!(crate::economy::lever(&mut w, &c, "ashford", "expand", "ashford=on", &mut Log::default()).is_err(), "land held is not grown toward");
    w.places.get_mut(&far).unwrap().owner = Some("vel".into());
    w.claim_lands();
    assert_eq!(w.factions["ashford"].expand, None);
}

// Rule (a player, Nov 12 2026: take an island, move the capital there): a people's seat moves to its
// own land with a roof of its people's, SEAT_DAYS after the lever is set; the old home stays its land.
#[test]
fn a_seat_moves_to_own_land_after_its_days() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    let isle = w.places.keys().find(|p| **p != home && !w.factions.values().any(|f| &f.home == *p)).unwrap().clone();
    assert!(crate::economy::lever(&mut w, &c, "ashford", "seat", &format!("{isle}=on"), &mut log).is_err(), "not our land");
    w.places.get_mut(&isle).unwrap().owner = Some("ashford".into());
    assert!(crate::economy::lever(&mut w, &c, "ashford", "seat", &format!("{isle}=on"), &mut log).is_err(), "no roof there");
    let id = w.new_id();
    let kind = c.buildings.iter().find(|(_, d)| d.housing > 0).unwrap().0.clone();
    w.places.get_mut(&isle).unwrap().buildings.push(Building { id, kind, level: 1, condition: 1.0, faction: Some("ashford".into()), ..Default::default() });
    crate::economy::lever(&mut w, &c, "ashford", "seat", &format!("{isle}=on"), &mut log).unwrap();
    crate::economy::reseat(&mut w, &c, &mut log);
    assert_eq!(w.factions["ashford"].home, home, "not before its day");
    w.tick += crate::economy::SEAT_DAYS * 24;
    crate::economy::reseat(&mut w, &c, &mut log);
    assert_eq!(w.factions["ashford"].home, isle);
    assert_eq!(w.places[&home].owner.as_deref(), Some("ashford"));
    // Bug (session 1505): the Brotherhood's hideout on Spice Isle, whose plots it filled, was no roof.
    let cove = w.places.keys().find(|p| **p != home && **p != isle && !w.factions.values().any(|f| &f.home == *p)).unwrap().clone();
    w.places.get_mut(&cove).unwrap().owner = Some("ashford".into());
    let kind = w.hiding.iter().next().unwrap().clone();
    let id = w.new_id();
    w.places.get_mut(&cove).unwrap().buildings.push(Building { id, kind, level: 1, condition: 1.0, faction: Some("ashford".into()), ..Default::default() });
    assert!(crate::economy::seat_bar(&w, &c, "ashford", &cove).is_none(), "a hideout is a roof");
}

// Rule: land once owned is not built away (the user's wish, Oct 23: the map must not flip with
// every shed); and when outposts came, a people kept only its home, posts and works (choice a).
#[test]
fn land_once_owned_is_not_built_away_and_the_reset_keeps_posts_and_works() {
    let (mut w, c) = world();
    w.claim_lands();
    let place = w.places.iter().find(|(pid, p)| p.owner.is_none() && !w.factions.values().any(|f| &f.home == *pid) && p.buildings.is_empty()).map(|(k, _)| k.clone()).unwrap();
    w.places.get_mut(&place).unwrap().owner = Some("ashford".into());
    w.places.get_mut(&place).unwrap().buildings.extend((0..3).map(|i| Building { id: 900 + i, kind: "watch_post".into(), faction: Some("vel".into()), ..Default::default() }));
    w.claim_lands();
    assert_eq!(w.places[&place].owner.as_deref(), Some("ashford"));
    w.places.get_mut(&place).unwrap().buildings.clear();
    let other = w.places.iter().find(|(pid, p)| p.owner.is_none() && **pid != place && !w.factions.values().any(|f| &f.home == *pid)).map(|(k, _)| k.clone()).unwrap();
    w.places.get_mut(&other).unwrap().owner = Some("ashford".into());
    w.places.get_mut(&other).unwrap().buildings.push(Building { id: 910, kind: "watch_post".into(), faction: Some("ashford".into()), ..Default::default() });
    w.reset_lands(&c);
    assert_eq!(w.places[&place].owner, None);
    assert_eq!(w.places[&other].owner.as_deref(), Some("ashford"));
    let home = w.factions["ashford"].home.clone();
    assert_eq!(w.places[&home].owner.as_deref(), Some("ashford"));
}

// Rule: at war a watch post holds an enemy's land for its people, its masters' coming starts the
// count over, a home is not occupied while one of its people lives, and peace hands what was
// occupied back (Oct 31 2026).
#[test]
fn towers_occupy_enemy_land_till_peace() {
    let (mut w, _) = world();
    w.sights.insert("watch_post".into());
    w.characters.retain(|_, c| c.faction == "vel");
    w.creatures.clear();
    let place = w.places.iter().find(|(pid, _)| !w.factions.values().any(|f| &f.home == *pid)).map(|(k, _)| k.clone()).unwrap();
    let home = w.factions["vel"].home.clone();
    let post = |f: &str| Building { id: 0, kind: "watch_post".into(), faction: Some(f.into()), condition: 100.0, ..Default::default() };
    for p in [&place, &home] {
        let p = w.places.get_mut(p).unwrap();
        (p.owner, p.buildings) = (Some("vel".into()), vec![post("ashford")]);
    }
    w.war("ashford", "vel");
    for _ in 1..crate::state::OCCUPY_DAYS {
        assert!(w.occupy().is_empty());
    }
    w.places.get_mut(&place).unwrap().buildings.push(post("vel"));
    assert!(w.occupy().is_empty() && w.places[&place].taking.is_none());
    w.places.get_mut(&place).unwrap().buildings.pop();
    for _ in 1..crate::state::OCCUPY_DAYS {
        w.occupy();
    }
    assert_eq!(w.occupy(), vec![(place.clone(), "ashford".to_string(), false)]);
    assert_eq!(w.places[&place].occupier.as_deref(), Some("ashford"));
    assert!(w.places[&home].occupier.is_none() && w.places[&home].taking.is_none());
    w.peace("ashford", "vel", w.tick + 10);
    assert!(w.places[&place].occupier.is_none());
    assert_eq!(w.places[&place].owner.as_deref(), Some("vel"));
}

// Rule: a war is both sides', and only a peace both accept ends it, with a truce after ("their
// war: only they can end it" before Oct 23); an ally who refuses the call to war breaks the alliance.
#[test]
fn peace_is_made_by_both_and_allies_are_called() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let (a, b, x) = ("ashford".to_string(), "vel".to_string(), "wardens".to_string());
    let mut third = w.factions[&a].clone();
    (third.hostile, third.proposals) = (vec![], vec![]);
    w.factions.insert(x.clone(), third);
    w.factions.get_mut(&a).unwrap().hostile.clear();
    w.factions.get_mut(&b).unwrap().hostile = vec![a.clone()];
    w.sync_rules(&crate::content::load_world_def(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content"), &c).unwrap(), &c);
    assert!(w.factions[&a].hostile.contains(&b));
    let by = w.characters.values().find(|o| o.faction == a).unwrap().id.clone();
    let motion = |w: &mut World, f: &str, m: Motion| {
        let id = w.new_id();
        w.factions.get_mut(f).unwrap().proposals.push(Proposal { id, by: by.clone(), motion: m, why: String::new(), tick: 0, ballots: BTreeMap::new() });
        id
    };
    w.factions.get_mut(&a).unwrap().treasury = 100;
    let id = motion(&mut w, &a, Motion::Peace { faction: b.clone(), give: 40, ask: 0, clauses: Clauses::default() });
    settle_motions(&mut w, &c, &a, &BTreeMap::from([(id, (9, 0))]), &mut log);
    assert!(w.is_hostile(&a, &b));
    let offer = w.factions[&b].proposals.iter().find(|p| matches!(p.motion, Motion::Accept { .. })).unwrap().id;
    let theirs = w.factions[&b].treasury;
    settle_motions(&mut w, &c, &b, &BTreeMap::from([(offer, (9, 0))]), &mut log);
    assert!(!w.is_hostile(&a, &b));
    assert_eq!((w.factions[&a].treasury, w.factions[&b].treasury), (60, theirs + 40));
    assert!(w.truce(&b, &a).is_some());
    // Ashford's ally is called when Vel makes war on Ashford, and refusing ends the alliance.
    // Vel's war comes inside the truce: it holds no vote back, but stains Vel's word twice.
    w.ally(&a, &x, true, false);
    let id = motion(&mut w, &b, Motion::War { faction: a.clone() });
    settle_motions(&mut w, &c, &b, &BTreeMap::from([(id, (9, 0))]), &mut log);
    assert!(w.is_hostile(&a, &b) && w.truce(&b, &a).is_none());
    assert_eq!((w.factions[&b].broken, w.factions[&a].broken), (2, 0));
    let call = w.factions[&x].proposals.iter().find(|p| matches!(p.motion, Motion::JoinWar { .. })).unwrap().id;
    settle_motions(&mut w, &c, &x, &BTreeMap::from([(call, (0, 9))]), &mut log);
    assert!(!w.factions[&a].allies.contains(&x) && !w.is_hostile(&x, &b));
    // An alliance is for defense: Vel's ally, asked to join the war Vel made, may say no and stay allied.
    w.factions.get_mut(&x).unwrap().proposals.clear();
    w.ally(&b, &x, true, false);
    w.factions.get_mut(&a).unwrap().hostile.clear();
    w.factions.get_mut(&b).unwrap().hostile.clear();
    w.factions.get_mut(&b).unwrap().truces.clear();
    w.factions.get_mut(&a).unwrap().truces.clear();
    let id = motion(&mut w, &b, Motion::War { faction: a.clone() });
    settle_motions(&mut w, &c, &b, &BTreeMap::from([(id, (9, 0))]), &mut log);
    let call = w.factions[&x].proposals.iter().find(|p| matches!(p.motion, Motion::JoinWar { free: true, .. })).unwrap().id;
    settle_motions(&mut w, &c, &x, &BTreeMap::from([(call, (0, 9))]), &mut log);
    assert!(w.factions[&b].allies.contains(&x) && !w.is_hostile(&x, &a));
}

// Rule: an ally who answers the call to war breaks its own treaty with the foe, as a declared
// war does (the call path left it running: tribute and free trade between enemies, Nov 8 2026).
#[test]
fn answering_a_call_to_war_breaks_a_treaty_with_the_foe() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let (a, b, x) = ("ashford".to_string(), "vel".to_string(), "wardens".to_string());
    let mut third = w.factions[&a].clone();
    (third.hostile, third.proposals, third.allies) = (vec![], vec![], vec![]);
    w.factions.insert(x.clone(), third);
    for f in [&a, &b] {
        w.factions.get_mut(f).unwrap().hostile.clear();
    }
    w.ally(&a, &x, true, false);
    let id = w.new_id();
    w.treaties.push(Treaty { id, a: x.clone(), b: b.clone(), clauses: Clauses { tribute: 10, trade: true, ..Clauses::default() }, since: 0, until: None });
    let by = w.characters.values().find(|o| o.faction == b).unwrap().id.clone();
    let id = w.new_id();
    w.factions.get_mut(&b).unwrap().proposals.push(Proposal { id, by, motion: Motion::War { faction: a.clone() }, why: String::new(), tick: 0, ballots: BTreeMap::new() });
    settle_motions(&mut w, &c, &b, &BTreeMap::from([(id, (9, 0))]), &mut log);
    let call = w.factions[&x].proposals.iter().find(|p| matches!(p.motion, Motion::JoinWar { .. })).unwrap().id;
    settle_motions(&mut w, &c, &x, &BTreeMap::from([(call, (9, 0))]), &mut log);
    assert!(w.is_hostile(&x, &b));
    assert!(w.treaty(&x, &b).is_none() && !w.free_trade(&x, &b));
    assert_eq!(w.factions[&x].broken, 1);
}

// Rule: a treaty's clauses do what they say: land and its common buildings change hands, free
// trade lifts the toll, tribute is paid at dawn, and a treasury that cannot pay breaks it and
// stains the payer's word (diplomacy went unused once nothing agreed ran on, Oct 29 2026).
#[test]
fn a_treaty_runs_on_and_breaks_when_unpaid() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let (a, b) = ("ashford".to_string(), "vel".to_string());
    for f in [&a, &b] {
        w.factions.get_mut(f).unwrap().hostile.clear();
    }
    let land = w.places.keys().find(|p| !w.factions.values().any(|f| &f.home == *p)).unwrap().clone();
    w.places.get_mut(&land).unwrap().owner = Some(a.clone());
    let by = w.characters.values().find(|o| o.faction == a).unwrap().id.clone();
    // Goods change stores at signing too: bread from the offerer's, bones asked of theirs.
    w.factions.get_mut(&a).unwrap().stockpile = Bag::from([("bread".to_string(), 10)]);
    w.factions.get_mut(&b).unwrap().stockpile = Bag::from([("bones".to_string(), 5)]);
    let clauses = Clauses { tribute: 30, trade: true, cede: vec![land.clone()], goods: Bag::from([("bread".to_string(), 4)]), wants: Bag::from([("bones".to_string(), 2)]), ..Clauses::default() };
    let id = w.new_id();
    w.factions.get_mut(&a).unwrap().proposals.push(Proposal { id, by, motion: Motion::Treaty { faction: b.clone(), give: 0, ask: 0, clauses }, why: String::new(), tick: 0, ballots: BTreeMap::new() });
    settle_motions(&mut w, &c, &a, &BTreeMap::from([(id, (9, 0))]), &mut log);
    let offer = w.factions[&b].proposals.iter().find(|p| matches!(p.motion, Motion::Accept { treaty: true, .. })).unwrap().id;
    settle_motions(&mut w, &c, &b, &BTreeMap::from([(offer, (9, 0))]), &mut log);
    assert_eq!(w.places[&land].owner.as_deref(), Some(b.as_str()));
    assert!(w.free_trade(&a, &b) && w.free_trade(&b, &a));
    assert_eq!((w.factions[&a].stockpile.get("bread"), w.factions[&a].stockpile.get("bones")), (Some(&6), Some(&2)));
    assert_eq!((w.factions[&b].stockpile.get("bread"), w.factions[&b].stockpile.get("bones")), (Some(&4), Some(&3)));
    // Vel pays Ashford its tribute each dawn while it can.
    w.factions.get_mut(&b).unwrap().treasury = 40;
    let ours = w.factions[&a].treasury;
    treaty_dawn(&mut w, &c, &mut log);
    assert_eq!((w.factions[&a].treasury, w.factions[&b].treasury), (ours + 30, 10));
    treaty_dawn(&mut w, &c, &mut log);
    assert!(w.treaty(&a, &b).is_none());
    assert_eq!((w.factions[&b].broken, w.factions[&a].broken), (1, 0));
}

// Rule: a sealed treaty pays its notary at signing, and its breaker forfeits to them and has it
// counted twice (the Black Library as the valley's notary, Oct 29 2026).
#[test]
fn a_sealed_treaty_broken_costs_the_breaker() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let (a, b) = ("ashford".to_string(), "vel".to_string());
    let n = "the_black_library".to_string();
    let lib = Faction { name: "Black Library".into(), treasury: 0, proposals: vec![], ..w.factions[&a].clone() };
    w.factions.insert(n.clone(), lib);
    for f in [&a, &b] {
        w.factions.get_mut(f).unwrap().hostile.clear();
        w.factions.get_mut(f).unwrap().treasury = 1000;
    }
    let home = w.factions[&n].home.clone();
    let id = w.new_id();
    let lib: Building = Building { id, kind: "black_library".into(), faction: Some(n.clone()), ..w.places[&home].buildings[0].clone() };
    w.places.get_mut(&home).unwrap().buildings.push(lib);
    let before = w.factions[&n].treasury;
    let by = w.characters.values().find(|o| o.faction == a).unwrap().id.clone();
    let clauses = Clauses { trade: true, seal: n.clone(), ..Clauses::default() };
    let id = w.new_id();
    w.factions.get_mut(&a).unwrap().proposals.push(Proposal { id, by, motion: Motion::Treaty { faction: b.clone(), give: 0, ask: 0, clauses }, why: String::new(), tick: 0, ballots: BTreeMap::new() });
    settle_motions(&mut w, &c, &a, &BTreeMap::from([(id, (9, 0))]), &mut log);
    let offer = w.factions[&b].proposals.iter().find(|p| matches!(p.motion, Motion::Accept { treaty: true, .. })).unwrap().id;
    settle_motions(&mut w, &c, &b, &BTreeMap::from([(offer, (9, 0))]), &mut log);
    assert_eq!((w.factions[&a].treasury, w.factions[&n].treasury), (950, before + 100));
    let id = w.new_id();
    let by = w.characters.values().find(|o| o.faction == b).unwrap().id.clone();
    w.factions.get_mut(&b).unwrap().proposals.push(Proposal { id, by, motion: Motion::Break { faction: a.clone() }, why: String::new(), tick: 0, ballots: BTreeMap::new() });
    settle_motions(&mut w, &c, &b, &BTreeMap::from([(id, (9, 0))]), &mut log);
    assert_eq!((w.factions[&b].broken, w.factions[&b].treasury, w.factions[&n].treasury), (2, 450, before + 600));
}

// Rule: the way to a hidden place is known by one alone: its own people, and each who found it
// or was told; it never passes to the finder's people (the Crimson Pact's hideout, Oct 23).
#[test]
fn a_hidden_way_is_known_by_one_alone() {
    let (mut w, _) = world();
    let (member, guest, kin) = ("grist", "edda", "wren");
    let fid = w.characters[member].faction.clone();
    w.characters.get_mut(kin).unwrap().faction = w.characters[guest].faction.clone();
    assert_ne!(fid, w.characters[guest].faction);
    w.places.get_mut("rustwater").unwrap().hidden = true;
    w.factions.get_mut(&fid).unwrap().home = "rustwater".into();
    assert!(w.knows_way(member, "rustwater") && w.knows_way(&fid, "rustwater"));
    assert!(!w.knows_way(guest, "rustwater"));
    w.places.get_mut("rustwater").unwrap().known.push(guest.into());
    assert!(w.knows_way(guest, "rustwater") && w.route("quarry", "rustwater", guest).is_some());
    assert!(!w.knows_way(kin, "rustwater") && w.route("quarry", "rustwater", kin).is_none());
}

// Bug: Vaelith went out in Seraphine's company by hidden gullies, never learnt them, and was
// told "no road leads there" six times going home (session 831): company learns the road.
#[test]
fn who_walks_a_hidden_road_in_company_knows_it() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.places.get_mut("rustwater").unwrap().hidden = true;
    w.places.get_mut("rustwater").unwrap().known.push("edda".into());
    for id in ["edda", "grist"] {
        let x = w.characters.get_mut(id).unwrap();
        (x.place, x.asleep, x.activity) = ("quarry".into(), false, None);
    }
    let e = begin(&mut w, &c, "grist", Action::Move { to: "rustwater".into(), carry: Bag::new() }, "", &mut log).unwrap_err();
    assert!(e.contains("hidden"), "{e}");
    w.characters.get_mut("grist").unwrap().follows = "edda".into();
    begin(&mut w, &c, "edda", Action::Move { to: "rustwater".into(), carry: Bag::new() }, "", &mut log).unwrap();
    assert!(w.knows_way("grist", "rustwater"));
}

// Bug: only the leader took food for the road; Jack's band waited at home for "provisions"
// (session 1355). One who sets off in company from home is supplied from the store too.
#[test]
fn company_leaving_home_takes_road_food() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let fid = w.characters["grist"].faction.clone();
    let home = w.factions[&fid].home.clone();
    w.factions.get_mut(&fid).unwrap().stockpile.insert("bread".into(), 20);
    for id in ["edda", "grist"] {
        let x = w.characters.get_mut(id).unwrap();
        (x.place, x.asleep, x.activity, x.faction) = (home.clone(), false, None, fid.clone());
        x.inventory.clear();
        x.species = "human".into();
    }
    w.characters.get_mut("grist").unwrap().follows = "edda".into();
    // The farthest road: food for there and back, not 2 loaves for 19h (the wyrm's lair, session 1604).
    let to = w.places.keys().filter(|p| **p != home).filter_map(|p| w.route(&home, p, "edda").map(|r| (r.0, p))).max().unwrap().1.clone();
    let hours = w.route(&home, &to, "edda").unwrap().0;
    begin(&mut w, &c, "edda", Action::Move { to, carry: Bag::new() }, "", &mut log).unwrap();
    for id in ["edda", "grist"] {
        let fed = w.characters[id].inventory.get("bread").copied().unwrap_or(0) * c.items["bread"].hunger as u32;
        assert!(fed as f32 >= 2.5 * (2 * hours + 6).min(48) as f32, "{id}: {fed} for {hours}h");
    }
}

// Bug: Seraphine Voss left home with 3 food for the Hollow Lantern, ate one on the road and was
// not offered explore there, 20 times (session 1422): one leaving for hidden country packs more.
#[test]
fn leaving_for_hidden_country_packs_food_to_search() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let fid = w.characters["edda"].faction.clone();
    let home = w.factions[&fid].home.clone();
    let to = w.places.keys().find(|p| **p != home && w.route(&home, p, "edda").is_some()).unwrap().clone();
    w.places.get_mut(&to).unwrap().finds = Some(3);
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.asleep, e.activity, e.species) = (home, false, None, "human".into());
    e.inventory.clear();
    e.chest.insert("fish".into(), 20);
    begin(&mut w, &c, "edda", Action::Move { to, carry: Bag::new() }, "", &mut log).unwrap();
    let food: u32 = road_supplies(&c, &w.characters["edda"]).iter().map(|(_, n)| n).sum();
    assert!(food >= SUPPLIES + 2, "{food}");
}

// Rule: one in gaol does not walk out, whatever sets them going: a meeting set off a gaoled
// member whose held rest had been cut short (Nov 8 2026).
#[test]
fn the_gaoled_do_not_walk_out() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let to = w.places.keys().find(|p| **p != w.characters["edda"].place).unwrap().clone();
    let e = w.characters.get_mut("edda").unwrap();
    (e.asleep, e.activity, e.gaoled) = (false, None, 10);
    let err = begin(&mut w, &c, "edda", Action::Move { to: to.clone(), carry: Bag::new() }, "", &mut log).unwrap_err();
    assert!(err.contains("gaol"), "{err}");
    assert!(!able(&w, &w.characters["edda"]));
    w.characters.get_mut("edda").unwrap().gaoled = 0;
    assert!(able(&w, &w.characters["edda"]));
}

// Rule: the country around a place holds a few finds and no more: at most
// one shorter road and one vein, then exploring there is refused, unless the tales place a
// relic there not yet found (the user, Oct 29 2026).
#[test]
fn exploring_spends_a_place_s_finds() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let roads = w.roads_from("downs").len();
    let grist = w.characters.get_mut("grist").unwrap();
    grist.place = "downs".into();
    grist.inventory.insert("bread".into(), 400);
    for _ in 0..80 {
        if finds_left(&w, &c, "downs") == 0 {
            break;
        }
        begin(&mut w, &c, "grist", Action::Explore, "", &mut log).unwrap();
    }
    assert_eq!(finds_left(&w, &c, "downs"), 0);
    assert!(w.roads_from("downs").len() <= roads + 1);
    assert!(w.places["downs"].resources.iter().filter(|r| r.found).count() <= 1);
    w.relics_found.extend(c.explore.relics.iter().map(|r| r.item.clone()));
    assert!(begin(&mut w, &c, "grist", Action::Explore, "", &mut log).is_err());
}

// Bug seen in session 158: a withdrawal asking for one good the stockpile
// lacked took nothing, and half of all withdrawals failed.
#[test]
fn a_withdrawal_takes_what_the_stockpile_holds() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    w.characters.get_mut("edda").unwrap().place = home;
    w.factions.get_mut("ashford").unwrap().stockpile.insert("bread".into(), 5);
    w.factions.get_mut("ashford").unwrap().stockpile.remove("salve");
    let had = w.characters["edda"].inventory.get("bread").copied().unwrap_or(0);
    let ask = Action::Withdraw { items: Bag::from([("bread".into(), 3), ("salve".into(), 2)]) };
    begin(&mut w, &c, "edda", ask, "", &mut log).unwrap();
    assert_eq!(w.characters["edda"].inventory["bread"], had + 3);
    let none = Action::Withdraw { items: Bag::from([("salve".into(), 2)]) };
    assert!(begin(&mut w, &c, "edda", none, "", &mut log).is_err());
    // Bug (sessions 1370-1377): Corvin asked the council's coins with his smoke pot and vinegar and got neither.
    w.factions.get_mut("ashford").unwrap().treasury = 100;
    let coins = w.characters["edda"].coins;
    w.factions.get_mut("ashford").unwrap().stockpile.insert("water".into(), 5);
    let water = w.characters["edda"].inventory.get("water").copied().unwrap_or(0);
    let ask = Action::Withdraw { items: Bag::from([("water".into(), 1), (COINS.into(), 50)]) };
    begin(&mut w, &c, "edda", ask, "", &mut log).unwrap();
    assert_eq!((w.characters["edda"].inventory["water"], w.characters["edda"].coins, w.factions["ashford"].treasury), (water + 1, coins, 100));
    // Bug (session 1389): Jack asked the empty store four times for the sword in his own chest.
    w.characters.get_mut("edda").unwrap().chest.insert("salve".into(), 1);
    let ask = Action::Withdraw { items: Bag::from([("salve".into(), 1)]) };
    begin(&mut w, &c, "edda", ask, "", &mut log).unwrap();
    assert_eq!((w.characters["edda"].inventory.get("salve").copied(), w.characters["edda"].chest.get("salve")), (Some(1), None));
}

// Bug (Nov 4 2026): Bennet carried three of the Brotherhood's relics out of its store to the Library
// and none of them could ever know; a treasure gone is told at home, the taker named if one saw.
#[test]
fn a_treasure_gone_from_the_store_is_told_at_home() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    let other = w.characters.values().find(|o| o.alive && o.faction == "ashford" && o.id != "edda").unwrap().id.clone();
    for id in ["edda", other.as_str()] {
        let ch = w.characters.get_mut(id).unwrap();
        (ch.place, ch.asleep, ch.activity) = (home.clone(), false, None);
    }
    w.factions.get_mut("ashford").unwrap().stockpile.insert("mere_pearl".into(), 1);
    begin(&mut w, &c, "edda", Action::Withdraw { items: Bag::from([("mere_pearl".into(), 1)]) }, "", &mut log).unwrap();
    let seen = |w: &World| crate::view::day_prompt(w, &c, &w.characters[&other], &[]);
    assert!(!seen(&w).contains("Gone from your store"), "still the people's while one of them carries it");
    w.characters.get_mut("edda").unwrap().inventory.remove("mere_pearl");
    w.factions.get_mut("vel").unwrap().stockpile.insert("mere_pearl".into(), 1);
    let line = seen(&w);
    assert!(line.contains("Gone from your store: the Mere-Witch's Pearl") && line.contains("take it") && line.contains("holds it now"), "{line}");
}

// Bug seen in session 747: Bob, Beard and Ted could not put back what they took (ten
// failures); the rule of session 651 holds: what went back does not come out again soon.
#[test]
fn what_was_taken_goes_back_once() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    w.characters.get_mut("edda").unwrap().place = home;
    w.factions.get_mut("ashford").unwrap().stockpile.insert("bread".into(), 5);
    let bread = || Bag::from([("bread".into(), 1)]);
    begin(&mut w, &c, "edda", Action::Withdraw { items: bread() }, "", &mut log).unwrap();
    begin(&mut w, &c, "edda", Action::Deposit { items: bread() }, "", &mut log).unwrap();
    assert_eq!(w.factions["ashford"].stockpile["bread"], 5);
    assert!(begin(&mut w, &c, "edda", Action::Withdraw { items: bread() }, "", &mut log).is_err());
}

// Rule (trial, Nov 28 2026): the store sells back what it buys: a good it holds under STORE_WANTS of costs
// its taker the going price, as far as the purse goes, and put back the same day the coins come back.
#[test]
fn the_store_sells_what_it_holds_few_of() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    w.characters.get_mut("edda").unwrap().place = home;
    w.characters.get_mut("edda").unwrap().coins = 1000;
    w.factions.get_mut("ashford").unwrap().treasury = 0;
    w.factions.get_mut("ashford").unwrap().stockpile.insert("plank".into(), 5);
    let price = going_price(&w, &c, "plank");
    let plank = || Bag::from([("plank".into(), 2)]);
    begin(&mut w, &c, "edda", Action::Withdraw { items: plank() }, "", &mut log).unwrap();
    assert_eq!((w.characters["edda"].coins, w.factions["ashford"].treasury), (1000 - 2 * price, 2 * price));
    begin(&mut w, &c, "edda", Action::Deposit { items: plank() }, "", &mut log).unwrap();
    assert_eq!((w.characters["edda"].coins, w.factions["ashford"].treasury), (1000, 0));
    w.factions.get_mut("ashford").unwrap().stockpile.insert("plank".into(), 30);
    w.characters.get_mut("edda").unwrap().mind.stocked.clear();
    begin(&mut w, &c, "edda", Action::Withdraw { items: plank() }, "", &mut log).unwrap();
    assert_eq!(w.characters["edda"].coins, 1000, "plenty goes free");
}

// Bug seen in sessions 2645-2680: 22 far prizes offered at the seller's own home market failed "no market
// deals in": the treasury buys them for the store, but never the store's own back.
#[test]
fn a_far_prize_sold_at_home_goes_to_the_store_for_coin() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    w.factions.get_mut("ashford").unwrap().treasury = 1000;
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.activity, e.coins, e.inventory) = (home, None, 0, Bag::from([("queens_harp".into(), 1)]));
    let sell = || Action::Market { sell: Bag::from([("queens_harp".into(), 1)]), buy: Bag::new() };
    begin(&mut w, &c, "edda", sell(), "", &mut log).unwrap();
    let price = c.items["queens_harp"].value;
    assert_eq!((w.characters["edda"].coins, w.factions["ashford"].treasury, w.factions["ashford"].stockpile["queens_harp"]), (price, 1000 - price, 1));
    let e = w.characters.get_mut("edda").unwrap();
    (e.activity, e.inventory, e.drawn) = (None, Bag::from([("queens_harp".into(), 1)]), Bag::from([("queens_harp".into(), 1)]));
    assert!(begin(&mut w, &c, "edda", sell(), "", &mut log).is_err());
}

// Bug seen in session 1056: Iven was told to leave a stored arch in the store after a
// building had used it, and gave it to the store three times more.
#[test]
fn stored_goods_gone_from_the_store_are_not_said_to_lie_there() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    w.characters.get_mut("edda").unwrap().place = home;
    w.characters.get_mut("edda").unwrap().inventory.insert("plank".into(), 2);
    w.factions.get_mut("ashford").unwrap().stockpile.remove("plank");
    let plank = || Bag::from([("plank".into(), 2)]);
    begin(&mut w, &c, "edda", Action::Deposit { items: plank() }, "", &mut log).unwrap();
    w.factions.get_mut("ashford").unwrap().stockpile.remove("plank");
    let e = begin(&mut w, &c, "edda", Action::Withdraw { items: plank() }, "", &mut log).unwrap_err();
    assert!(!e.contains("leave it there"), "{e}");
}

// Bug seen in session 783: Jaquki took 1 bread an hour eight times while carrying it.
// Once eaten, it may be taken again.
#[test]
fn what_is_taken_and_still_carried_is_not_taken_again() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    w.characters.get_mut("edda").unwrap().place = home;
    w.factions.get_mut("ashford").unwrap().stockpile.insert("bread".into(), 5);
    let bread = || Bag::from([("bread".into(), 1)]);
    begin(&mut w, &c, "edda", Action::Withdraw { items: bread() }, "", &mut log).unwrap();
    assert!(begin(&mut w, &c, "edda", Action::Withdraw { items: bread() }, "", &mut log).is_err());
    // Bug seen in session 927: asking more than one carries is a new take, not the same one twice.
    w.characters.get_mut("edda").unwrap().inventory.insert("bread".into(), 1);
    begin(&mut w, &c, "edda", Action::Withdraw { items: Bag::from([("bread".into(), 3)]) }, "", &mut log).unwrap();
    w.characters.get_mut("edda").unwrap().inventory.remove("bread");
    begin(&mut w, &c, "edda", Action::Withdraw { items: bread() }, "", &mut log).unwrap();
}

// Bug seen in w1: a stall was a store without bounds (Mira's held 14,820 planks).
#[test]
fn a_stall_holds_only_so_much() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.characters.get_mut("edda").unwrap().inventory.insert("bread".into(), STALL_HOLDS + 50);
    let put = |n: u32| Action::Stall { put: [("bread".to_string(), n)].into(), prices: [("bread".to_string(), 3)].into(), take: Bag::new(), name: String::new() };
    begin(&mut w, &c, "edda", put(STALL_HOLDS + 50), "", &mut log).unwrap();
    assert_eq!(c.weight(&w.stalls["edda"].goods), STALL_HOLDS);
    let more = Action::Stall { put: [("bread".to_string(), 10)].into(), prices: Bag::new(), take: Bag::new(), name: String::new() };
    assert!(begin(&mut w, &c, "edda", more, "", &mut log).is_err());
}

// Bug seen in w1 session 495: boar meat gave Velora 0 in 2h, so it was never offered and she starved beside it.
#[test]
fn a_slow_source_is_offered_over_more_hours() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.characters.get_mut("edda").unwrap().place = "greenwood".into();
    for r in &mut w.places.get_mut("greenwood").unwrap().resources {
        r.def.hours_per_unit = 2.5;
    }
    let ch = choices(&w, &c, "edda").into_iter().find(|ch| ch.template["verb"] == "gather" && ch.template["item"] == "wood").unwrap();
    assert!(ch.template["hours"].as_u64().unwrap() > 2);
    let Ok(gather) = resolve(&ch, &json!({})) else { panic!() };
    begin(&mut w, &c, "edda", gather, "", &mut log).unwrap();
}

// Bug seen in w1 session 267: after three stall keepings a day, Rowena could not take her wheat back off her stall.
#[test]
fn a_kept_stall_still_gives_goods_back() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.characters.get_mut("edda").unwrap().inventory.insert("bread".into(), 10);
    begin(&mut w, &c, "edda", Action::Stall { put: [("bread".to_string(), 10)].into(), prices: [("bread".to_string(), 3)].into(), take: Bag::new(), name: String::new() }, "", &mut log).unwrap();
    let tick = w.tick;
    let kept = Thought { tick, action: "keep your one stall here".into(), why: String::new(), failed: None };
    w.characters.get_mut("edda").unwrap().thoughts.extend([kept.clone(), kept.clone(), kept]);
    let back = choices(&w, &c, "edda").into_iter().find(|ch| ch.template["verb"] == "stall").unwrap();
    let Ok(take) = resolve(&back, &json!({"take":{"bread":4}})) else { panic!() };
    begin(&mut w, &c, "edda", take, "", &mut log).unwrap();
    assert_eq!(w.characters["edda"].inventory["bread"], 4, "{:?} {:?} {:?}", w.characters["edda"].chest, w.characters["edda"].inventory, log.events.iter().rev().take(4).map(|e| &e.text).collect::<Vec<_>>());
}

// Bug seen in w1 sessions 1500-1530: some 45 stalls failed for a ware put out with no price (or 0).
#[test]
fn a_stall_ware_without_a_price_takes_the_going_price() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.characters.get_mut("edda").unwrap().inventory.extend([("bread".to_string(), 10), ("ale".to_string(), 5)]);
    begin(&mut w, &c, "edda", Action::Stall { put: [("bread".to_string(), 10), ("ale".to_string(), 5)].into(), prices: [("ale".to_string(), 0)].into(), take: Bag::new(), name: String::new() }, "", &mut log).unwrap();
    let st = &w.stalls["edda"];
    assert_eq!(st.prices["bread"], going_price(&w, &c, "bread").max(1));
    assert!(st.prices["ale"] >= 1 && st.goods["ale"] == 5);
}

// Bug seen in w1 session 447: Tobias's bread sold out beside unsold ale, and after three keepings he could not restock it.
#[test]
fn a_kept_stall_takes_a_sold_out_ware_again() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.characters.get_mut("edda").unwrap().inventory.extend([("bread".to_string(), 10), ("ale".to_string(), 5)]);
    begin(&mut w, &c, "edda", Action::Stall { put: [("bread".to_string(), 10), ("ale".to_string(), 5)].into(), prices: [("bread".to_string(), 3), ("ale".to_string(), 2)].into(), take: Bag::new(), name: String::new() }, "", &mut log).unwrap();
    w.stalls.get_mut("edda").unwrap().goods.remove("bread");
    w.characters.get_mut("edda").unwrap().inventory.insert("bread".into(), 6);
    let kept = Thought { tick: w.tick, action: "keep your one stall here".into(), why: String::new(), failed: None };
    w.characters.get_mut("edda").unwrap().thoughts.extend([kept.clone(), kept.clone(), kept]);
    let keep = choices(&w, &c, "edda").into_iter().find(|ch| ch.template["verb"] == "stall").unwrap();
    assert!(keep.args.contains("put"), "{}", keep.label);
}

// Rule: hired minions cost their keep and a fifth more for each other one of the kind kept,
// and the newest leaves while the treasury and masters' purses hold less than a month of it.
#[test]
fn sellswords_cost_more_the_more_are_kept_and_leave_short_of_a_month() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.creatures.retain(|m| m.faction.as_deref() != Some("ashford"));
    w.creature_kinds.get_mut("sellsword").unwrap().upkeep = Bag::from([(COINS.to_string(), 5)]);
    let ids: Vec<u64> = (0..2).map(|_| w.new_id()).collect();
    for id in &ids {
        w.creatures.push(Creature { order: Order::Guard, health: 100.0, owner: Some("edda".into()), ..Creature::new(*id, "sellsword", Some("ashford"), "ashford") });
    }
    w.characters.get_mut("edda").unwrap().coins = 360;
    w.factions.get_mut("ashford").unwrap().treasury = 0;
    crate::creatures::upkeep(&mut w, &c, &mut log);
    assert_eq!((w.creatures.iter().filter(|m| ids.contains(&m.id)).count(), w.characters["edda"].coins), (2, 348));
    crate::creatures::upkeep(&mut w, &c, &mut log);
    assert!(!w.creatures.iter().any(|m| m.id == ids[1]));
    assert_eq!(w.characters["edda"].coins, 343);
}

// Bug: Velora paid 80,308 coins and 777 bread of the keep of hands gathering for the Brotherhood's
// store, starving 36 times, while its treasury stood untouched (Dec 2026): the treasury pays first,
// the master only what it lacks, and never with the bread in their pack.
#[test]
fn the_treasury_keeps_hired_hands_before_their_master() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.creatures.retain(|m| m.faction.as_deref() != Some("ashford"));
    let id = w.new_id();
    w.creatures.push(Creature { health: 100.0, owner: Some("edda".into()), ..Creature::new(id, "hired_hand", Some("ashford"), "ashford") });
    let e = w.characters.get_mut("edda").unwrap();
    (e.coins, e.inventory) = (500, Bag::from([("bread".to_string(), 3)]));
    let f = w.factions.get_mut("ashford").unwrap();
    (f.treasury, f.stockpile) = (500, Bag::new());
    crate::creatures::upkeep(&mut w, &c, &mut log);
    assert_eq!((w.characters["edda"].coins, w.characters["edda"].inventory["bread"]), (500, 3));
    assert!(w.factions["ashford"].treasury < 500);
    w.factions.get_mut("ashford").unwrap().treasury = 0;
    crate::creatures::upkeep(&mut w, &c, &mut log);
    assert_eq!(w.characters["edda"].inventory["bread"], 3);
    assert!(w.characters["edda"].coins < 500);
}

// Rule (the user, Nov 25 2026): a keep's garrison takes no wage, one fallen is replaced at dawn,
// it leaves no arms behind (a free sword a day), and a second keep beside it musters none.
#[test]
fn a_keeps_garrison_is_free_replaced_at_dawn_and_drops_no_arms() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.creatures.retain(|m| m.faction.as_deref() != Some("ashford"));
    for id in [995, 996] {
        w.places.get_mut("ashford").unwrap().buildings.push(Building { id, kind: "keep".into(), faction: Some("ashford".into()), level: 1, ..Default::default() });
    }
    w.factions.get_mut("ashford").unwrap().treasury = 0;
    crate::creatures::garrisons(&mut w, &c, &mut log);
    crate::creatures::upkeep(&mut w, &c, &mut log);
    crate::creatures::garrisons(&mut w, &c, &mut log);
    let posted: Vec<u64> = w.creatures.iter().filter(|m| m.post != 0).map(|m| m.id).collect();
    assert_eq!(posted.len(), 1);
    let ground = w.places["ashford"].ground.clone();
    crate::creatures::fall(&mut w, posted[0]);
    assert_eq!(w.places["ashford"].ground, ground);
    crate::creatures::garrisons(&mut w, &c, &mut log);
    assert_eq!(w.creatures.iter().filter(|m| m.post != 0).count(), 1);
}

// Rule (Ossi, Nov 30 2026): the war path's works cut a people's minions' keep and make them
// stronger, all together at most half, and siege works besiege an enemy at half its roads.
#[test]
fn war_works_cut_keep_add_strength_at_most_half_and_siege_at_half_the_roads() {
    let (mut w, c) = world();
    w.creatures.retain(|m| m.faction.as_deref() != Some("ashford"));
    let id = w.new_id();
    w.creatures.push(Creature::new(id, "sellsword", Some("ashford"), "ashford"));
    let (keep, strength) = (w.upkeep_of("ashford", "sellsword")[COINS], w.minion_strength(&w.creatures.last().unwrap().clone()));
    for (n, kind, level) in [(990, "mercenary_hall", 2), (991, "muster_field", 3), (992, "war_council", 3), (993, "siege_works", 1)] {
        w.places.get_mut("ashford").unwrap().buildings.push(Building { id: n, kind: kind.into(), faction: Some("ashford".into()), level, ..Default::default() });
    }
    crate::creatures::war_works(&mut w, &c);
    assert_eq!((w.factions["ashford"].keep_cut, w.factions["ashford"].drills), (60, 55));
    assert_eq!(w.upkeep_of("ashford", "sellsword")[COINS], keep.div_ceil(2));
    assert_eq!(w.minion_strength(&w.creatures.last().unwrap().clone()), strength * 3 / 2);
    let other = w.factions.keys().find(|k| *k != "ashford").unwrap().clone();
    assert_eq!(siege_share(&w, &other), SIEGE_SHARE);
    w.factions.get_mut("ashford").unwrap().hostile.push(other.clone());
    w.factions.get_mut(&other).unwrap().hostile.push("ashford".into());
    assert_eq!(siege_share(&w, &other), (1, 2));
}

// Bug: Petra could not let her idle sellswords go and paid them every dawn (session 201).
#[test]
fn a_hired_sellsword_can_be_dismissed() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let id = w.new_id();
    let place = w.characters["edda"].place.clone();
    w.creatures.push(Creature { owner: Some("edda".into()), ..Creature::new(id, "sellsword", Some(&w.characters["edda"].faction.clone()), &place) });
    let dismiss = Action::Command { order: "dismiss".into(), place: String::new(), item: String::new(), count: 0, kind: String::new() };
    begin(&mut w, &c, "edda", dismiss, "", &mut log).unwrap();
    assert!(!w.creatures.iter().any(|m| m.id == id));
}

#[test]
fn shared_orders_keep_counts_by_kind_and_the_kind_argument() {
    let (mut w, c) = world();
    let edda = &w.characters["edda"];
    w.creatures.clear();
    for (id, kind, order) in [(1, "a", Order::Idle), (2, "a", Order::Idle), (3, "b", Order::Idle), (4, "a", Order::Guard)] {
        let mut m = Creature::new(id, kind, Some(&edda.faction), &edda.place);
        m.order = order;
        w.creatures.push(m);
    }
    let mut menu = vec![];
    command_choices(&w, &c, edda, &mut menu);
    assert!(menu[0].label.contains("idle: 2 a, 1 b") && menu[0].label.contains("guard home: 1 a"));
    assert!(menu[0].args.contains("kind"));
}

// Bug: Corvin idled the Pact's council-hired sellswords from afar and no one of the Pact
// beside them could set them back on guard (session 1002).
#[test]
fn a_people_beside_their_unowned_guards_may_command_them() {
    let (mut w, _) = world();
    let (place, f) = (w.characters["edda"].place.clone(), w.characters["edda"].faction.clone());
    let id = w.new_id();
    w.creatures.push(Creature::new(id, "sellsword", Some(&f), &place));
    w.characters.get_mut("edda").unwrap().leader = false;
    assert!(can_command(&w, &w.characters["edda"]));
    w.creatures.last_mut().unwrap().place = "elsewhere".into();
    // Rule: with no leader, any of the people commands them from afar: the Brotherhood's
    // council voted its Swarm-Elm sellswords onto Bloodbriar's roads, 14h off, and none could send them (session 1361).
    assert!(can_command(&w, &w.characters["edda"]));
    let other = w.characters.iter().find(|(k, x)| *k != "edda" && x.faction == f && x.alive).map(|(k, _)| k.clone()).expect("a second of edda's people");
    w.characters.get_mut(&other).unwrap().leader = true;
    assert!(!can_command(&w, &w.characters["edda"]));
}

// Rule: a heavy purse gives a deft hand a share of it, not a pickpocket's 27 coins of 140,715
// (Roadman George, session 1286), and the steal option names it.
#[test]
fn a_heavy_purse_gives_a_deft_hand_a_share_of_it() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let place = w.characters["edda"].place.clone();
    w.characters.get_mut("edda").unwrap().skills.insert("stealing".into(), 900.0);
    let mark = w.characters.keys().find(|k| *k != "edda" && !crate::wyrm::is(&w.characters[*k])).unwrap().clone();
    let v = w.characters.get_mut(&mark).unwrap();
    (v.place, v.faction, v.coins, v.asleep) = (place, "vel".into(), 300_000, true);
    let cut = purse_cut(&w.characters["edda"], &c, 300_000);
    assert!(cut > 10 * haul(&w.characters["edda"], &c, 1).1, "{cut}");
    let steal = choices(&w, &c, "edda").into_iter().find(|ch| ch.template["verb"] == "steal").unwrap();
    assert!(steal.label.contains(&format!("{mark} (a heavy purse: up to {cut} coins)")), "{}", steal.label);
    begin(&mut w, &c, "edda", Action::Steal { from: mark, items: Bag::from([(COINS.to_string(), cut)]) }, "", &mut log).unwrap();
}

// Bug: Raivo and Aki died of a second dose an hour after the first, with no choice of
// their own between to heed the warning (w1 ticks 196462, 196648).
#[test]
fn a_second_dose_waits_for_the_victims_choice() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let place = w.characters["edda"].place.clone();
    for id in ["edda", "brann"] {
        let x = w.characters.get_mut(id).unwrap();
        (x.place, x.asleep) = (place.clone(), false);
    }
    w.characters.get_mut("brann").unwrap().faction = "vel".into();
    w.characters.get_mut("edda").unwrap().inventory.insert("nightshade".into(), 2);
    let dose = || Action::Poison { target: "brann".into(), item: "nightshade".into() };
    for _ in 0..20 {
        if w.characters["brann"].dosed {
            break;
        }
        w.characters.get_mut("edda").unwrap().inventory.insert("nightshade".into(), 2);
        let _ = begin(&mut w, &c, "edda", dose(), "", &mut log);
        w.characters.get_mut("edda").unwrap().activity = None;
    }
    assert!(w.characters["brann"].dosed);
    let offered = |w: &World| choices(w, &c, "edda").into_iter().any(|ch| ch.template["verb"] == "poison" && ch.template["item"] == "nightshade" && ch.label.contains("brann"));
    assert!(!offered(&w));
    assert!(begin(&mut w, &c, "edda", dose(), "", &mut log).is_err_and(|e| e.contains("not yet chosen")));
    w.characters.get_mut("brann").unwrap().dosed = false;
    assert!(offered(&w));
}

// Rule: a people whose creed forbids it are never offered, nor allowed, to rob each other.
#[test]
fn a_creed_keeps_brothers_from_robbing_each_other() {
    let (mut w, mut c) = world();
    let mut log = Log::default();
    c.creeds.insert("ashford".into(), crate::content::CreedDef { text: "honour".into(), day: String::new(), no_theft_within: true, kin_known: false, calling_card: false, shared_goods: false, raise_own: false });
    let place = w.characters["edda"].place.clone();
    w.characters.get_mut("brann").unwrap().place = place.clone();
    let steal = choices(&w, &c, "edda").into_iter().find(|ch| ch.template["verb"] == "steal");
    assert!(steal.is_none_or(|ch| !ch.label.contains("brann")));
    let rob = Action::Steal { from: "brann".into(), items: Bag::from([(COINS.to_string(), 1)]) };
    assert!(begin(&mut w, &c, "edda", rob, "", &mut log).is_err());
    // Nor drug one asleep only to find they cannot be robbed (Velora, 14 times in sessions 440-441).
    w.characters.get_mut("edda").unwrap().inventory.insert("draught".into(), 1);
    w.characters.get_mut("brann").unwrap().asleep = false;
    let drug = begin(&mut w, &c, "edda", Action::Poison { target: "brann".into(), item: String::new() }, "", &mut log);
    assert!(drug.is_err_and(|e| e.contains("creed")));
    // Nor does a brother give a brother away: with only brothers awake around, nobody catches the thief.
    for o in w.characters.values_mut().filter(|o| o.place == place && o.id != "edda") {
        o.faction = "ashford".into();
        o.asleep = false;
    }
    let stranger = w.characters.keys().find(|k| w.characters[*k].place != place).unwrap().clone();
    w.characters.get_mut(&stranger).unwrap().place = place.clone();
    w.characters.get_mut(&stranger).unwrap().asleep = true;
    w.characters.get_mut(&stranger).unwrap().faction = "vel".into();
    w.characters.get_mut(&stranger).unwrap().coins = 100;
    for _ in 0..20 {
        w.characters.get_mut("edda").unwrap().stole = 0;
        let before = w.characters["edda"].coins;
        begin(&mut w, &c, "edda", Action::Steal { from: stranger.clone(), items: Bag::from([(COINS.to_string(), 1)]) }, "", &mut log).unwrap();
        assert_eq!(w.characters["edda"].coins, before + 1);
    }
    // Rule: a calling card names the people to the valley, never the brother.
    c.creeds.get_mut("ashford").unwrap().calling_card = true;
    w.characters.get_mut("edda").unwrap().stole = 0;
    begin(&mut w, &c, "edda", Action::Steal { from: stranger.clone(), items: Bag::from([(COINS.to_string(), 1)]) }, "", &mut log).unwrap();
    let word = &w.news.last().unwrap().text;
    assert!(word.contains(&w.factions["ashford"].name) && !word.contains(&w.characters["edda"].name), "{word}");
    // Rule: a calling bird carried is left with the robbed and signs over the people's mark.
    w.characters.get_mut("edda").unwrap().inventory.insert("calling_bird".into(), 1);
    w.characters.get_mut("edda").unwrap().stole = 0;
    begin(&mut w, &c, "edda", Action::Steal { from: stranger.clone(), items: Bag::from([(COINS.to_string(), 1)]) }, "", &mut log).unwrap();
    let word = &w.news.last().unwrap().text;
    assert!(word.contains("calling bird") && !word.contains(&w.characters["edda"].name), "{word}");
    assert_eq!(w.characters[&stranger].inventory.get("calling_bird"), Some(&1));
}

// Rule: outside the Brotherhood one tries stealing once a week, caught or not, and is
// not even offered it before then (24 of 26 people in w1 stole, sessions 175-208).
#[test]
fn a_thief_outside_the_brotherhood_waits_a_week() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let place = w.characters["edda"].place.clone();
    w.characters.get_mut("brann").unwrap().place = place;
    w.characters.get_mut("brann").unwrap().coins = 100;
    let offered = |w: &World| choices(w, &c, "edda").into_iter().any(|ch| ch.template["verb"] == "steal");
    assert!(offered(&w));
    begin(&mut w, &c, "edda", Action::Steal { from: "brann".into(), items: Bag::from([(COINS.to_string(), 1)]) }, "", &mut log).unwrap();
    w.tick += THIEF_WEEK - 1;
    assert!(!offered(&w));
    assert!(begin(&mut w, &c, "edda", Action::Steal { from: "brann".into(), items: Bag::from([(COINS.to_string(), 1)]) }, "", &mut log).is_err());
    w.tick += 1;
    assert!(offered(&w));
}

// Rule (session 1802, ~9 thefts on kin): one caught robbing a kinsman's pack, not only the
// store, is shut out of their people's store for 14 days, and the steal option says so.
#[test]
fn a_kin_thief_caught_is_shut_out_of_the_store() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let (place, fid) = (w.characters["edda"].place.clone(), w.characters["edda"].faction.clone());
    let b = w.characters.get_mut("brann").unwrap();
    (b.place, b.faction, b.asleep, b.coins) = (place, fid, false, 1000);
    let steal = choices(&w, &c, "edda").into_iter().find(|ch| ch.template["verb"] == "steal").unwrap();
    assert!(steal.label.contains("your own: caught or traced"), "{}", steal.label);
    for _ in 0..200 {
        w.characters.get_mut("edda").unwrap().stole = 0;
        begin(&mut w, &c, "edda", Action::Steal { from: "brann".into(), items: Bag::from([(COINS.to_string(), 1)]) }, "", &mut log).unwrap();
        if w.characters["edda"].caught > 0 {
            break;
        }
    }
    assert_eq!(w.characters["edda"].barred, w.tick + KIN_SHUT);
}

// Rule: a pigeon's message reaches its one reader wherever they are, and nobody standing by.
#[test]
fn a_pigeon_finds_its_reader_anywhere_and_only_them() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.characters.get_mut("brann").unwrap().place = "nowhere_near".into();
    w.characters.get_mut("edda").unwrap().inventory.insert("pigeon".into(), 2);
    begin(&mut w, &c, "edda", Action::Send { to: "brann".into(), text: "meet me at dusk".into(), under: String::new() }, "", &mut log).unwrap();
    let e = log.events.last().unwrap();
    assert!(e.place.is_none() && e.actors.contains(&"brann".to_string()) && e.text.contains("meet me at dusk"));
    assert_eq!(w.characters["edda"].inventory["pigeon"], 1);
    // Session 702: nobody carried one while Ashford's stockpile held 158; one there flies from it.
    w.characters.get_mut("edda").unwrap().inventory.remove("pigeon");
    let home = w.factions["ashford"].home.clone();
    w.characters.get_mut("edda").unwrap().place = home;
    w.characters.get_mut("edda").unwrap().activity = None;
    bag_add(&mut w.factions.get_mut("ashford").unwrap().stockpile, "pigeon", 3);
    begin(&mut w, &c, "edda", Action::Send { to: "brann".into(), text: "again".into(), under: String::new() }, "", &mut log).unwrap();
    assert_eq!(w.factions["ashford"].stockpile["pigeon"], 2);
    // Sessions 1350-1352: the Pact's band waited at home on a scout's count a day old, 14h off.
    // The bird carries a fresh count of an enemy home one made oneself; an old one stays behind.
    let foe = w.factions.keys().find(|k| *k != "ashford").unwrap().clone();
    w.factions.get_mut("ashford").unwrap().hostile.push(foe.clone());
    let guard = Some(crate::state::Guard { minions: 2, walls: 10, defense: 300, folk: 0, treasury: 0 });
    let edda = w.characters.get_mut("edda").unwrap();
    edda.activity = None;
    edda.intel.push(Intel { tick: w.tick, about: foe.clone(), text: "their store would stand 300".into(), pacts: vec![], from: None, guard });
    begin(&mut w, &c, "edda", Action::Send { to: "brann".into(), text: "come".into(), under: String::new() }, "", &mut log).unwrap();
    let got = w.characters["brann"].intel.iter().find(|i| i.about == foe).unwrap();
    assert!(got.guard.is_some() && got.from.as_deref() == Some("edda"));
}

// Rule: an offer to one away goes only by bird, unheard, and is settled across the valley.
#[test]
fn a_sealed_offer_flies_to_one_away_and_is_struck_there() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.characters.get_mut("brann").unwrap().place = "nowhere_near".into();
    w.characters.get_mut("brann").unwrap().inventory.insert("flour".into(), 2);
    w.characters.get_mut("edda").unwrap().coins = 10;
    let offer = || Action::Offer { to: "brann".into(), give: Bag::from([("coins".into(), 5)]), want: Bag::from([("flour".into(), 2)]), pay_later_hours: 0 };
    assert!(begin(&mut w, &c, "edda", offer(), "", &mut log).unwrap_err().contains("messenger bird"));
    w.characters.get_mut("edda").unwrap().inventory.insert("pigeon".into(), 1);
    begin(&mut w, &c, "edda", offer(), "", &mut log).unwrap();
    assert!(log.events.last().unwrap().place.is_none() && !w.characters["edda"].inventory.contains_key("pigeon"));
    let o = w.offers.pop().unwrap();
    settle(&mut w, &c, &o, &mut log).unwrap();
    assert_eq!(w.characters["edda"].inventory["flour"], 2);
}

// Bug (session 2552): 9 of 13 failed offers asked one who carried none of the goods, read off
// another's name beside them in the list; the offer goes to one here who carries it all.
#[test]
fn an_offer_to_one_with_none_goes_to_who_here_carries_it() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let place = w.characters["edda"].place.clone();
    for id in ["brann", "ysolde"] {
        let o = w.characters.get_mut(id).unwrap();
        (o.place, o.asleep, o.activity) = (place.clone(), false, None);
    }
    w.characters.get_mut("brann").unwrap().inventory.remove("flour");
    w.characters.get_mut("ysolde").unwrap().inventory.insert("flour".into(), 2);
    w.characters.get_mut("edda").unwrap().coins = 10;
    let offer = Action::Offer { to: "brann".into(), give: Bag::from([("coins".into(), 5)]), want: Bag::from([("flour".into(), 2)]), pay_later_hours: 0 };
    begin(&mut w, &c, "edda", offer, "", &mut log).unwrap();
    assert_eq!(w.offers.last().unwrap().to, "ysolde");
}

// Rule: a mask hides its wearer everywhere one names people here (the list, the options, talk)
// and its alias leads back to them; a sharper eye sees through it, and being caught tears it off.
#[test]
fn a_masked_one_is_seen_as_their_guise_and_caught_unmasked() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let place = w.characters["edda"].place.clone();
    w.characters.get_mut("brann").unwrap().place = place.clone();
    w.characters.get_mut("brann").unwrap().inventory.insert("mummers_mask".into(), 1);
    // Bug (session 1439): Bob went masked as "Bob"; one's own name is refused.
    let own = format!("{} (masked)", w.characters["brann"].name);
    assert!(begin(&mut w, &c, "brann", Action::Disguise { name: own, people: String::new() }, "", &mut log).unwrap_err().contains("your own name"));
    // Bug (session 1647): "Ted the slave" was refused "Jack Sparrow The Captain" for the shared "the".
    w.characters.get_mut("brann").unwrap().name = "Brann the Smith".into();
    begin(&mut w, &c, "brann", Action::Disguise { name: "Jasper the Silent".into(), people: String::new() }, "", &mut log).unwrap();
    w.characters.get_mut("brann").unwrap().activity = None;
    begin(&mut w, &c, "brann", Action::Disguise { name: "Brother Anselm".into(), people: "vel".into() }, "", &mut log).unwrap();
    let alias = w.characters["brann"].guise.as_ref().unwrap().alias.clone();
    // Bug (session 2432): after talking with "Kaelen", Raivo read "talk again only with Corvin Thorne".
    let tick = w.tick;
    w.characters.get_mut("edda").unwrap().mind.last_talk.insert("brann".into(), tick);
    assert!(talk_note(&w, "edda").unwrap().contains("Brother Anselm"));
    let view = crate::view::day_prompt(&w, &c, &w.characters["edda"], &choices(&w, &c, "edda"));
    assert!(view.contains(&format!("Brother Anselm [{alias}] of")) && !view.contains("[brann]") && !view.contains("Brann"));
    assert_eq!(find_char(&w, &alias), "brann");
    w.characters.get_mut("edda").unwrap().skills.insert("investigation".into(), 400.0);
    let view = crate::view::day_prompt(&w, &c, &w.characters["edda"], &choices(&w, &c, "edda"));
    assert!(view.contains("[brann]") && view.contains("see through it"));
    w.characters.get_mut("brann").unwrap().activity = None;
    begin(&mut w, &c, "brann", Action::Disguise { name: String::new(), people: String::new() }, "", &mut log).unwrap();
    assert!(w.guise(&w.characters["brann"]).is_none());
    // Bug (session 537): the option says "none for a stranger", and "none" failed as no people.
    let a = normalize(&w, &c, Action::Disguise { name: "a stranger".into(), people: "none".into() });
    begin(&mut w, &c, "brann", a, "", &mut log).unwrap();
    assert_eq!(w.characters["brann"].guise.as_ref().unwrap().faction, "");
}

// Rule: guards and holds let pass one going as their people only in a turncoat's livery, not a bare mask.
#[test]
fn a_livery_not_a_mask_passes_a_peoples_holds() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.characters.get_mut("brann").unwrap().inventory.insert("mummers_mask".into(), 1);
    begin(&mut w, &c, "brann", Action::Disguise { name: "Brother Anselm".into(), people: "vel".into() }, "", &mut log).unwrap();
    assert!(!crate::creatures::in_livery(&w, &c, &w.characters["brann"], "vel"));
    w.characters.get_mut("brann").unwrap().inventory.insert("turncoat_livery".into(), 1);
    assert!(crate::creatures::in_livery(&w, &c, &w.characters["brann"], "vel"));
}

// Rule (Ossi, Nov 30 2026): the trade ladder's works add wagons, and a toll house takes its people's
// toll on all their land, not only home and watch posts.
#[test]
fn caravan_yard_adds_wagons_and_a_toll_house_tolls_all_ones_land() {
    let (mut w, c) = world();
    let fid = w.characters["edda"].faction.clone();
    let outsider = w.characters.values().find(|o| o.faction != fid && o.alive).unwrap().id.clone();
    let home = w.factions[&fid].home.clone();
    let land = w.places.keys().find(|p| **p != home && w.places[*p].buildings.is_empty()).unwrap().clone();
    w.places.get_mut(&land).unwrap().owner = Some(fid.clone());
    w.factions.get_mut(&fid).unwrap().toll = 3;
    w.characters.get_mut(&outsider).unwrap().coins = 10;
    assert_eq!(pay_toll(&mut w, &c, &outsider, &land), "");
    assert_eq!(crate::economy::wagons_max(&w, &c, &fid), crate::economy::WAGONS_MAX);
    for (id, kind, level) in [(990, "toll_house", 1), (991, "caravan_yard", 2)] {
        w.places.get_mut(&home).unwrap().buildings.push(Building { id, kind: kind.into(), faction: Some(fid.clone()), level, ..Default::default() });
    }
    assert_eq!(crate::economy::wagons_max(&w, &c, &fid), crate::economy::WAGONS_MAX + 2);
    assert!(!pay_toll(&mut w, &c, &outsider, &land).is_empty());
    assert_eq!(w.characters[&outsider].coins, 7);
}

// Rule (Ossi, Nov 30 2026): a faith's belief slots open from its founding people's faith works and
// only their player picks (the site's faith message); the Tithe takes coins from believers abroad.
#[test]
fn the_founding_peoples_player_picks_beliefs_for_slots_their_faith_works_open() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let fid = w.characters["edda"].faction.clone();
    w.faiths.insert("The Old Ways".into(), Faith { teaching: "Keep the hearth.".into(), prophet: "edda".into(), since: 0, canon: vec![], legends: vec![], gift: "work".into(), stirred: 0, people: fid.clone(), beliefs: vec![], icon: String::new() });
    let other = w.characters.values().find(|o| o.faction != fid && o.alive).unwrap().id.clone();
    for id in ["edda".to_string(), other.clone()] {
        w.characters.get_mut(&id).unwrap().faith = "The Old Ways".into();
    }
    let pick = |w: &mut World, to: &str, text: &str| crate::site::apply_message(w, &c, &mut Log::default(), "faith", to, text.into(), "");
    pick(&mut w, "edda", r#"{"faith": "The Old Ways", "belief": "tithe"}"#);
    assert!(w.faiths["The Old Ways"].beliefs.is_empty());
    let home = w.factions[&fid].home.clone();
    w.places.get_mut(&home).unwrap().buildings.push(Building { id: 990, kind: "pilgrim_road".into(), faction: Some(fid.clone()), level: 1, ..Default::default() });
    pick(&mut w, &other, r#"{"faith": "The Old Ways", "belief": "tithe"}"#);
    pick(&mut w, "edda", r#"{"faith": "The Old Ways", "belief": "ascetics"}"#);
    assert!(w.faiths["The Old Ways"].beliefs.is_empty());
    pick(&mut w, "edda", r#"{"faith": "The Old Ways", "belief": "tithe", "icon": null}"#);
    pick(&mut w, "edda", r#"{"faith": "The Old Ways", "belief": "world_church"}"#);
    pick(&mut w, "edda", r#"{"faith": "The Old Ways", "icon": "🔥"}"#);
    assert_eq!((w.faiths["The Old Ways"].beliefs.clone(), w.faiths["The Old Ways"].icon.as_str()), (vec!["tithe".to_string()], "🔥"));
    w.characters.get_mut(&other).unwrap().coins = 5;
    let treasury = w.factions[&fid].treasury;
    pilgrims(&mut w, &mut log);
    assert_eq!((w.characters[&other].coins, w.factions[&fid].treasury), (3, treasury + 2));
}

// Rule: a faith is founded with its teaching, taken up by name, and a sermon heartens its believers for an offering.
#[test]
fn a_sermon_heartens_believers_for_an_offering() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let place = w.characters["edda"].place.clone();
    w.characters.get_mut("brann").unwrap().place = place;
    w.characters.get_mut("brann").unwrap().coins = 50;
    let preach = |f: &str, t: &str| Action::Preach { faith: f.into(), teaching: t.into(), gift: String::new() };
    assert!(begin(&mut w, &c, "edda", preach("The Silent One", ""), "", &mut log).is_err());
    begin(&mut w, &c, "edda", preach("The Silent One", "Silence above toil."), "", &mut log).unwrap();
    begin(&mut w, &c, "brann", preach("the silent one", ""), "", &mut log).unwrap();
    assert_eq!(w.characters["brann"].faith, "The Silent One");
    w.characters.get_mut("edda").unwrap().activity = None;
    w.characters.get_mut("brann").unwrap().activity = None;
    // Bug: the elder's sermon with words only set the common work, with no offering (Father Cain, session 825).
    let before = w.characters["edda"].coins;
    begin(&mut w, &c, "edda", preach("The Silent One", "Keep the hush."), "", &mut log).unwrap();
    assert_eq!(w.faiths["The Silent One"].canon, vec!["\"Keep the hush.\" (Edda Marrow)".to_string()]);
    assert!(w.characters["brann"].boons.contains_key("vigour") && w.characters["edda"].coins == before + 1);
    assert_eq!(w.characters["brann"].sermon.as_ref().unwrap().words, "Keep the hush.");
    // Rule: a flock is moved once a day, and the sermon that moves no one keeps the day's timer (trial choir-once).
    w.characters.get_mut("edda").unwrap().activity = None;
    let heard_at = w.characters["brann"].sermon.as_ref().unwrap().tick;
    let (coins, conviction) = (w.characters["edda"].coins, w.characters["brann"].conviction);
    w.tick += 3;
    begin(&mut w, &c, "edda", preach("The Silent One", "Again."), "", &mut log).unwrap();
    assert_eq!((w.characters["edda"].coins, w.characters["brann"].conviction), (coins, conviction));
    assert_eq!(w.characters["brann"].sermon.as_ref().unwrap().tick, heard_at);
    // Rule: one leaves a faith only in doubt (Ted took up three faiths in an hour, w1 Nov 25 2026).
    w.faiths.insert("The Old Ways".into(), Faith { teaching: "Keep the hearth.".into(), prophet: "edda".into(), since: 0, canon: vec![], legends: vec![], gift: "work".into(), stirred: 0, people: String::new(), beliefs: vec![], icon: String::new() });
    w.characters.get_mut("brann").unwrap().activity = None;
    assert!(begin(&mut w, &c, "brann", preach("The Old Ways", ""), "", &mut log).is_err());
    w.characters.get_mut("brann").unwrap().conviction = 30.0;
    begin(&mut w, &c, "brann", preach("The Old Ways", ""), "", &mut log).unwrap();
    assert_eq!(w.characters["brann"].faith, "The Old Ways");
}

// Rule: one most of a faith trusts above its elder may found a branch though firm in it, and those
// who trust them more follow with its canon; others keep the faith (Ossi, Nov 29 2026).
#[test]
fn a_trusted_believer_founds_a_branch_and_is_followed() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let ids: Vec<String> = w.characters.keys().take(5).cloned().collect();
    w.faiths.insert("The Old Ways".into(), Faith { teaching: "Keep the hearth.".into(), prophet: ids[0].clone(), since: 0, canon: vec!["\"Hold.\" (x)".into()], legends: vec![], gift: "work".into(), stirred: 0, people: String::new(), beliefs: vec![], icon: String::new() });
    for id in &ids {
        let o = w.characters.get_mut(id).unwrap();
        (o.faith, o.conviction, o.activity) = ("The Old Ways".into(), 90.0, None);
    }
    w.characters.get_mut(&ids[0]).unwrap().skills.insert("devotion".into(), 900.0);
    let preach = Action::Preach { faith: "The New Hearth Fire".into(), teaching: "Kindle anew.".into(), gift: String::new() };
    assert!(begin(&mut w, &c, &ids[1], preach.clone(), "", &mut log).is_err());
    for id in &ids[2..4] {
        w.characters.get_mut(id).unwrap().mind.relations.entry(ids[1].clone()).or_default().trust = 3;
    }
    begin(&mut w, &c, &ids[1], preach, "", &mut log).unwrap();
    let faiths: Vec<&str> = ids.iter().map(|i| w.characters[i].faith.as_str()).collect();
    assert_eq!(faiths, ["The Old Ways", "The New Hearth Fire", "The New Hearth Fire", "The New Hearth Fire", "The Old Ways"]);
    assert_eq!(w.faiths["The New Hearth Fire"].canon, w.faiths["The Old Ways"].canon);
}

// Bug: "The Quiet", "The Silent One" and "The Silent One's Quiet" were three faiths of four believers (w1, Oct 26).
#[test]
fn a_faith_named_like_one_preached_is_that_one() {
    let (mut w, _) = world();
    w.faiths.insert("The Silent One's Quiet".into(), Faith { teaching: "Cherish silence.".into(), prophet: "edda".into(), since: 0, canon: vec![], legends: vec![], gift: "vigour".into(), stirred: 0, people: String::new(), beliefs: vec![], icon: String::new() });
    // And "the_silent_one's_quiet" and "The Silent One’s Quiet" split it again in three (w1, Oct 29).
    // And "The Quiet of the Silent One" kept 10 of 22 apart, its words turned about (w1, chat note 231.1).
    for name in ["the quiet", "The Silent One", "Silent One's Quiet", "the_silent_one's_quiet", "The Silent One’s Quiet", "The Quiet of the Silent One"] {
        assert_eq!(same_faith(&w, name).as_deref(), Some("The Silent One's Quiet"), "{name}");
    }
    assert_eq!(same_faith(&w, "The Old Ways"), None);
}

// Bug: sermons with "gift": false or {"wheat": 4} failed as arguments not understood (session 1924).
#[test]
fn a_sermons_stray_gift_is_no_gift() {
    for gift in [json!(false), json!({"wheat": 4})] {
        let a = serde_json::from_value::<Action>(json!({"verb": "preach", "faith": "The Quiet", "gift": gift})).unwrap();
        assert!(matches!(a, Action::Preach { gift, .. } if gift.is_empty()));
    }
}

// Rule: one in sanctuary cannot be arrested and guards pass them by; who attacks them breaks it before all.
#[test]
fn sanctuary_shelters_and_an_attack_breaks_it() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let here = w.characters["edda"].place.clone();
    w.places.get_mut(&here).unwrap().buildings.push(Building { id: 994, kind: "church".into(), ..Default::default() });
    w.characters.get_mut("brann").unwrap().place = here.clone();
    begin(&mut w, &c, "edda", Action::Sanctuary, "", &mut log).unwrap();
    assert!(in_sanctuary(&w.characters["edda"]));
    let rep = w.characters["brann"].reputation;
    attack(&mut w, &c, "brann", "edda", "steady", "rob", (0, false, 0), &mut log).unwrap();
    assert!(w.characters["brann"].reputation <= rep - 15);
}

// Rule (P163474): a buried hoard's map outlives a reload (spent goods' works fold back to plain) and
// opens it to its bearer alone.
#[test]
fn a_buried_hoard_opens_to_its_maps_bearer() {
    let (mut w, c) = world();
    let mut log = Log::default();
    for id in ["edda", "brann"] {
        w.characters.get_mut(id).unwrap().place = "crossroads".into();
    }
    w.characters.get_mut("edda").unwrap().coins = 300;
    begin(&mut w, &c, "edda", Action::Bury { items: Bag::from([("coins".into(), 200)]), name: "the old gold".into() }, "", &mut log).unwrap();
    w.sync_rules(&crate::content::load_world_def(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content"), &c).unwrap(), &c);
    assert!(begin(&mut w, &c, "brann", Action::Dig, "", &mut log).is_err());
    let map = w.hoards[0].map.clone();
    let mine = &mut w.characters.get_mut("edda").unwrap().inventory;
    assert!(bag_take(mine, &map, 1), "{mine:?}");
    let brann = w.characters.get_mut("brann").unwrap();
    brann.inventory.insert(map, 1);
    let had = brann.coins;
    assert!(choices(&w, &c, "brann").iter().any(|ch| ch.template["verb"] == "dig"));
    begin(&mut w, &c, "brann", Action::Dig, "", &mut log).unwrap();
    assert!(w.characters["brann"].coins == had + 200 && w.hoards.is_empty());
}

// Rule (Dec 7 2026): a found document that names a deed is proclaimed where people gather, once,
// and has teeth; the game master's papers were only carried and stored (sessions 2354-2358).
#[test]
fn a_proclaimed_document_brands_whom_it_names() {
    let (mut w, mut c) = world();
    let mut page = c.items["ashford_mask_note"].clone();
    page.proof = Some(crate::content::Proof { against: "edda".into(), deed: "robs the dead".into(), kind: "theft".into() });
    c.items.insert("page".into(), page);
    let mut log = Log::default();
    for id in ["edda", "brann"] {
        w.characters.get_mut(id).unwrap().place = "crossroads".into();
    }
    w.characters.get_mut("brann").unwrap().inventory.insert("page".into(), 1);
    assert!(choices(&w, &c, "brann").iter().any(|ch| ch.template["verb"] == "proclaim"));
    begin(&mut w, &c, "brann", Action::Proclaim { item: "page".into() }, "", &mut log).unwrap();
    let edda = &w.characters["edda"];
    assert!(edda.caught == w.tick && edda.mood.as_ref().is_some_and(|m| m.kind == "anger" && m.target == "brann"));
    assert!(!w.characters["brann"].inventory.contains_key("page") || w.characters["brann"].inventory["page"] == 0);
}

// Rule: a rumour is heard (by night, where one sleeps) at a talking place without its teller,
// but never by the teller as news; the day sees none (variant evens_again).
#[test]
fn a_rumour_is_heard_without_its_teller() {
    let (mut w, c) = world();
    let mut log = Log::default();
    for id in ["edda", "brann"] {
        w.characters.get_mut(id).unwrap().place = "crossroads".into();
    }
    begin(&mut w, &c, "edda", Action::Rumor { text: "the Vel store lies unguarded tonight".into() }, "", &mut log).unwrap();
    assert!(!crate::view::day_prompt(&w, &c, &w.characters["brann"], &choices(&w, &c, "brann")).contains("Word going round here"));
    let heard = |w: &World, id: &str| crate::view::night_prompt(w, &c, &w.characters[id], false);
    assert!(heard(&w, "brann").contains("Word going round here: \"the Vel store lies unguarded tonight\"\n"));
    assert!(!heard(&w, "edda").contains("Word going round here"));
    w.characters.get_mut("edda").unwrap().activity = None;
    assert!(begin(&mut w, &c, "edda", Action::Rumor { text: "again".into() }, "", &mut log).is_err());
    // Uptake wake 2075: a rumour naming someone turns those awake against them and costs them
    // standing among the listeners' peoples.
    w.characters.get_mut("grist").unwrap().place = "crossroads".into();
    w.characters.get_mut("edda").unwrap().trust.insert("vel".into(), 20.0);
    begin(&mut w, &c, "brann", Action::Rumor { text: "Edda Marrow robs the dead".into() }, "", &mut log).unwrap();
    assert_eq!(w.characters["grist"].mind.relations["edda"].trust, -1);
    assert_eq!(w.characters["edda"].trust["vel"], 17.0);
}

// Bug (w1, session 2185): the Brotherhood's rumour mill fell to ruin as unused while its word set
// peoples against each other; a rumour it carries marks it used.
#[test]
fn a_rumour_mill_is_used_by_its_word() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.tick = 5000;
    w.places.get_mut("ashford").unwrap().buildings.push(Building { id: 990, kind: "rumour_mill".into(), faction: Some("ashford".into()), level: 1, ..Default::default() });
    w.characters.get_mut("edda").unwrap().place = "crossroads".into();
    begin(&mut w, &c, "edda", Action::Rumor { text: "Vel and the Wyrm plot together".into() }, "", &mut log).unwrap();
    assert_eq!(w.places["ashford"].buildings.iter().find(|b| b.id == 990).unwrap().used, 5000);
}

// Rule: a deed a profession names (a builder's foundations) is that trade's alone.
#[test]
fn a_trade_deed_is_that_professions_alone() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let e = w.characters.get_mut("edda").unwrap();
    e.professions = vec!["baker".into(), "farmer".into()];
    e.profession_skills = vec!["baking".into(), "milling".into(), "farming".into(), "husbandry".into()];
    let err = begin(&mut w, &c, "edda", Action::Build { building: "well".into(), owner: String::new() }, "", &mut log).unwrap_err();
    assert!(err.contains("builder"), "{err}");
    assert!(set_aside(&c, &w.characters["edda"], "offer").is_none());
    // Rule: one's own building is anyone's to lay (69 trades given up for builder in w1 to lay one's own).
    begin(&mut w, &c, "edda", Action::Build { building: "well".into(), owner: "you".into() }, "", &mut log).unwrap();
    assert!(w.places[&w.characters["edda"].place].sites.iter().any(|s| s.kind == "well" && s.owner.as_deref() == Some("edda")));
    // Bug: Velora, no builder, guessed 'private_house' and was told she could found none here (session 1581).
    let err = begin(&mut w, &c, "edda", Action::Build { building: "private_oven".into(), owner: "you".into() }, "", &mut log).unwrap_err();
    assert!(!err.contains("found none") && err.contains("'oven'") && err.contains("you can found:"), "{err}");
}

// Bug: no one tanned in 14 days, carpenters shown leatherwork only past 10 while 25 recipes wanted
// leather (session 1582): a trade's first work shows in its untrained skill when home lacks it.
#[test]
fn a_carpenter_sees_tanning_when_home_lacks_leather() {
    let (mut w, c) = world();
    let e = w.characters.get_mut("edda").unwrap();
    e.professions = vec!["carpenter".into()];
    e.skills.insert("carpentry".into(), 400.0);
    e.skills.remove("leatherwork");
    e.inventory.extend([("hide".to_string(), 4), ("wood".to_string(), 4), ("water".to_string(), 4)]);
    let tans = |w: &World| choices(w, &c, "edda").iter().any(|x| x.label.starts_with("craft bark_tan_hides") || x.label.starts_with("craft in your trade") && x.label.contains("bark_tan_hides"));
    assert!(tans(&w));
    let f = w.characters["edda"].faction.clone();
    w.factions.get_mut(&f).unwrap().stockpile.insert("leather".into(), 20);
    assert!(!tans(&w));
}

// Bug: Petra could not lay her own oven beside her people's common one, told to use or upgrade it (session 486).
#[test]
fn ones_own_oven_goes_up_beside_a_common_one() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let (here, f) = (w.characters["edda"].place.clone(), Some(w.characters["edda"].faction.clone()));
    w.characters.get_mut("edda").unwrap().skills.insert("building".into(), 100.0);
    let p = w.places.get_mut(&here).unwrap();
    p.buildings.retain(|b| b.kind != "oven");
    p.buildings.push(Building { id: 996, kind: "hearth".into(), faction: f.clone(), level: 1, ..Default::default() });
    p.buildings.push(Building { id: 997, kind: "oven".into(), faction: f, level: 1, ..Default::default() });
    let err = begin(&mut w, &c, "edda", Action::Build { building: "oven".into(), owner: String::new() }, "", &mut log).unwrap_err();
    assert!(err.contains("of your own"), "{err}");
    begin(&mut w, &c, "edda", Action::Build { building: "oven".into(), owner: "you".into() }, "", &mut log).unwrap();
    assert!(w.places[&here].sites.iter().any(|s| s.kind == "oven" && s.owner.as_deref() == Some("edda")));
}

// Bug: the Pact laid three cathedrals at Bloodbriar, the Brotherhood two harbours at the Pearl Shoals,
// none finished (session 1434): one unfinished foundation of a kind a place, whoever's it is.
#[test]
fn a_second_foundation_of_a_kind_joins_the_first() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let here = w.characters["edda"].place.clone();
    w.characters.get_mut("edda").unwrap().skills.insert("building".into(), 100.0);
    w.places.get_mut(&here).unwrap().buildings.retain(|b| b.kind != "oven");
    begin(&mut w, &c, "edda", Action::Build { building: "oven".into(), owner: String::new() }, "", &mut log).unwrap();
    begin(&mut w, &c, "edda", Action::Build { building: "oven".into(), owner: "you".into() }, "", &mut log).unwrap();
    assert_eq!(w.places[&here].sites.iter().filter(|s| s.kind == "oven").count(), 1);
    assert!(build_blocker(&w, &c, &w.characters["edda"], &here, "oven").is_some_and(|e| e.contains("unfinished")));
}

// Bug: Stellari laid a second harbour for herself beside Artefici's finished one (chat note 245.1-2).
#[test]
fn no_second_harbour_beside_ones_peoples() {
    let (mut w, c) = world();
    let here = w.characters["edda"].place.clone();
    let fid = w.characters["edda"].faction.clone();
    w.characters.get_mut("edda").unwrap().skills.insert("building".into(), 100.0);
    w.places.get_mut(&here).unwrap().buildings.push(Building { id: 995, kind: "harbour".into(), faction: Some(fid), owner: Some("brann".into()), ..Default::default() });
    assert!(build_blocker(&w, &c, &w.characters["edda"], &here, "harbour").is_some_and(|e| e.contains("#995")));
    // Nor one's own oven beside a fellow's, open to all (session 1452: a saw pit and a hearth at Cinder Wood).
    w.places.get_mut(&here).unwrap().buildings.retain(|b| b.kind != "oven");
    w.places.get_mut(&here).unwrap().buildings.push(Building { id: 994, kind: "oven".into(), faction: Some(w.characters["edda"].faction.clone()), owner: Some("brann".into()), level: 1, ..Default::default() });
    assert!(build_blocker_for(&w, &c, &w.characters["edda"], &here, "oven", Some("edda")).is_some_and(|e| e.contains("#994")), "own beside a fellow's");
}

// Bug: Father Cain's chapel "for the_crimson_pact", his own people, was refused (session 636).
#[test]
fn building_for_ones_people_is_in_common() {
    let (w, c) = world();
    let f = w.characters["edda"].faction.clone();
    let Action::Build { owner, .. } = normalize(&w, &c, Action::Build { building: "well".into(), owner: f }) else { panic!() };
    assert!(owner.is_empty());
}

// Rule: bells ring at a store with nobody awake to catch the thief; there is no
// catcher to pick (an empty pick crashed session 37), so the thief flees, and each try springs one.
#[test]
fn bells_on_an_unwatched_store_ring_without_a_catcher() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let fid = w.factions.keys().find(|f| **f != w.characters["edda"].faction).unwrap().clone();
    let f = w.factions.get_mut(&fid).unwrap();
    f.treasury = 1000;
    f.stockpile.insert("tell_bells".into(), 30);
    let home = f.home.clone();
    for o in w.characters.values_mut() {
        o.asleep = o.id != "edda";
    }
    w.characters.get_mut("edda").unwrap().place = home;
    for _ in 0..30 {
        w.characters.get_mut("edda").unwrap().stole = 0;
        begin(&mut w, &c, "edda", Action::Steal { from: fid.clone(), items: Bag::from([(COINS.to_string(), 2)]) }, "", &mut log).unwrap();
    }
    assert_eq!(w.factions[&fid].stockpile.get("tell_bells").copied().unwrap_or(0), 0);
    assert!(w.factions[&fid].treasury > 1000 - 60, "some tries rang and took nothing");
}

// Rule: the Old Wyrm's hoard gives a thief ten purses a lift; asleep, a lift may wake it, and the
// woken wyrm takes nothing from the thief but marks their people.
#[test]
fn the_wyrms_hoard_gives_ten_purses_and_may_wake_it() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let id = w.characters.values().find(|o| crate::wyrm::is(o)).unwrap().id.clone();
    let fid = w.characters[&id].faction.clone();
    let lair = w.factions[&fid].home.clone();
    w.factions.get_mut(&fid).unwrap().treasury = 50_000;
    for o in w.characters.values_mut() {
        o.asleep = o.id != "edda";
    }
    let purse = haul(&w.characters["edda"], &c, 1).1;
    w.characters.get_mut("edda").unwrap().place = lair.clone();
    w.characters.get_mut(&id).unwrap().place = lair;
    // Bug: padlocks the wyrm carried off locked its hoard, and no thief at the lair was offered the lift (session 1604).
    let padlock = c.items.iter().find(|(_, d)| d.locks).unwrap().0.clone();
    w.factions.get_mut(&fid).unwrap().stockpile.insert(padlock, 3);
    assert!(choices(&w, &c, "edda").iter().any(|o| o.label.contains("the wyrm's hoard")));
    // Bug: the pocket's 75 coins led the label, the hoard's cut came after, and thieves took 39 (session 1608).
    assert!(choices(&w, &c, "edda").iter().any(|o| o.label.starts_with(&format!("steal up to {} coins", hoard_cut(&w.characters["edda"], &c, 50_000)))));
    let (mine, had, held) = (w.characters["edda"].faction.clone(), w.characters["edda"].coins, w.factions[&w.characters["edda"].faction].treasury);
    begin(&mut w, &c, "edda", Action::Steal { from: fid.clone(), items: Bag::from([(COINS.to_string(), purse * 10)]) }, "", &mut log).unwrap();
    assert_eq!(w.factions[&fid].treasury, 50_000 - purse * 10);
    // The lift is shared by itself, a fifth to the lifter's people: the Brotherhood haggled
    // over shares 48 days with the whole chart in its store (sessions 1274-1277).
    assert_eq!(w.factions[&mine].treasury, held + purse * 2);
    assert_eq!(w.characters["edda"].coins, had + purse * 8);
    // Rule: a great hoard gives a share of the heap at a lift, not ten purses (40 of 278,000, session 1544).
    w.characters.get_mut("edda").unwrap().skills.insert("stealing".into(), 2500.0);
    w.factions.get_mut(&fid).unwrap().treasury = 300_000;
    w.characters.get_mut("edda").unwrap().stole = 0;
    let cut = hoard_cut(&w.characters["edda"], &c, 300_000);
    assert!(cut >= 4_000, "{cut}");
    begin(&mut w, &c, "edda", Action::Steal { from: fid.clone(), items: Bag::from([(COINS.to_string(), cut)]) }, "", &mut log).unwrap();
    assert_eq!(w.factions[&fid].treasury, 300_000 - cut);
    w.characters.get_mut("edda").unwrap().stole = 0;
    w.wyrm.sleeps_until = w.tick + 500;
    for _ in 0..40 {
        w.characters.get_mut("edda").unwrap().stole = 0;
        begin(&mut w, &c, "edda", Action::Steal { from: fid.clone(), items: Bag::from([(COINS.to_string(), purse)]) }, "", &mut log).unwrap();
        if w.wyrm.sleeps_until == w.tick {
            break;
        }
    }
    assert_eq!(w.wyrm.sleeps_until, w.tick, "a clumsy thief wakes it");
    assert_eq!(w.wyrm.wronged.as_deref(), Some(w.characters["edda"].faction.as_str()));
}

// Rule: a theft from a people's store worked out by its folk, the thief known by face, is claimed before the thief's people's
// council; refused, the grievance is a cause of war (Ashford named five thieves and nothing
// followed, sessions 1648-1649).
#[test]
fn a_proven_theft_refused_is_a_cause_of_war() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let sleuth = w.characters.values().find(|o| o.faction == "ashford").unwrap().id.clone();
    let thief = w.characters.values().find(|o| o.faction == "vel").unwrap().id.clone();
    let victim = format!("the {} stockpile", w.factions["ashford"].name);
    // Seen only through a mask, the thief's people is unknown: no claim (trial of Nov 17 2026).
    w.clues.push(Clue { tick: w.tick, place: "ashford".into(), thief: thief.clone(), victim, items: Bag::from([(COINS.to_string(), 500)]), poison: false, solved_by: vec![sleuth.clone()], people: "ashford".into(), masked: vec![sleuth], ..Default::default() });
    lay_claims(&mut w, &c, &mut log);
    assert!(w.wrongs.is_empty());
    w.clues[0].masked.clear();
    lay_claims(&mut w, &c, &mut log);
    lay_claims(&mut w, &c, &mut log);
    let ids: Vec<u64> = w.factions["vel"].proposals.iter().filter(|p| matches!(p.motion, Motion::Redress { coins: 500, .. })).map(|p| p.id).collect();
    assert!(!ids.is_empty() && w.wrongs.len() == 1, "claimed once: {:?}", w.wrongs);
    settle_motions(&mut w, &c, "vel", &ids.iter().map(|i| (*i, (0, 5))).collect(), &mut log);
    assert!(w.wrongs[0].until > w.tick && w.characters[&thief].caught == w.tick);
    w.factions.get_mut("ashford").unwrap().proposals.push(Proposal { id: 9901, by: "x".into(), motion: Motion::War { faction: "vel".into() }, why: String::new(), tick: w.tick, ballots: BTreeMap::new() });
    settle_motions(&mut w, &c, "ashford", &BTreeMap::from([(9901, (5, 0))]), &mut log);
    assert!(w.factions["ashford"].hostile.contains(&"vel".to_string()));
    assert!(!log.events.iter().any(|e| e.text.contains("without cause")));
}

// Rule: a claim paid becomes the thief's debt to their own people, taken from their coins; and
// goods the robbed had stolen themselves carry no claim (Archeon robbed Ashford again after the
// Pact paid for him, and the Library was paid for Ashford's goods Mara had taken, sessions 1668-1717).
#[test]
fn a_paid_claim_is_the_thiefs_debt_and_stolen_goods_carry_none() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let sleuth = w.characters.values().find(|o| o.faction == "ashford").unwrap().id.clone();
    let thief = w.characters.values().find(|o| o.faction == "vel").unwrap().id.clone();
    let sword = Bag::from([("sword".to_string(), 1)]);
    w.clues.push(Clue { tick: w.tick, place: "ashford".into(), thief: thief.clone(), victim: "x".into(), items: sword.clone(), solved_by: vec![sleuth.clone()], people: "ashford".into(), hot: sword, ..Default::default() });
    lay_claims(&mut w, &c, &mut log);
    assert!(w.wrongs.is_empty(), "stolen goods carry no claim");
    w.clues.push(Clue { tick: w.tick, place: "ashford".into(), thief: thief.clone(), victim: "x".into(), items: Bag::from([(COINS.to_string(), 500)]), solved_by: vec![sleuth], people: "ashford".into(), ..Default::default() });
    lay_claims(&mut w, &c, &mut log);
    let id = w.factions["vel"].proposals.iter().find(|p| matches!(p.motion, Motion::Redress { give_up: false, .. })).unwrap().id;
    (w.factions.get_mut("vel").unwrap().treasury, w.characters.get_mut(&thief).unwrap().coins) = (1000, 200);
    settle_motions(&mut w, &c, "vel", &BTreeMap::from([(id, (5, 0))]), &mut log);
    assert_eq!((w.factions["vel"].treasury, w.characters[&thief].coins, w.factions["vel"].thief_debts[&thief].owes), (700, 0, 300));
    assert!(!w.clues.iter().any(|k| k.claimed), "paid for, no alarm seizes the goods again (Raivo on Archeon, session 2327)");
    w.characters.get_mut(&thief).unwrap().coins = 100;
    claims_dawn(&mut w, &c, &mut log);
    assert_eq!((w.factions["vel"].treasury, w.factions["vel"].thief_debts[&thief].owes), (800, 200));
}

// Bug: the Library seized back all Beard had robbed, and its claim stood at 4,276 coins (session 2419).
#[test]
fn goods_seized_back_come_off_the_claim() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let sleuth = w.characters.values().find(|o| o.faction == "ashford").unwrap().id.clone();
    let thief = w.characters.values().find(|o| o.faction == "vel").unwrap().id.clone();
    w.clues.push(Clue { tick: w.tick, place: "ashford".into(), thief: thief.clone(), victim: "x".into(), items: Bag::from([(COINS.to_string(), 500)]), solved_by: vec![sleuth.clone()], people: "ashford".into(), ..Default::default() });
    lay_claims(&mut w, &c, &mut log);
    let k = w.clues[0].clone();
    claim_seized(&mut w, &c, &k, &Bag::from([(COINS.to_string(), 200)]), &mut log);
    assert_eq!(w.wrongs[0].coins, 300);
    let here = w.characters[&sleuth].place.clone();
    let t = w.characters.get_mut(&thief).unwrap();
    (t.place, t.asleep, t.coins, t.activity) = (here, true, 300, None);
    begin(&mut w, &c, &sleuth, Action::Arrest { who: thief }, "", &mut log).unwrap();
    assert!(w.wrongs.is_empty() && !w.factions["vel"].proposals.iter().any(|p| matches!(p.motion, Motion::Redress { .. })));
}

// Rule: an ally's claim refused breaks the alliance, heard by all (the Brotherhood refused its
// allies' claims some 16 times in 10 sessions while both alliances stood, sessions 2023-2033).
#[test]
fn an_allys_claim_refused_breaks_the_alliance() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let sleuth = w.characters.values().find(|o| o.faction == "ashford").unwrap().id.clone();
    let thief = w.characters.values().find(|o| o.faction == "vel").unwrap().id.clone();
    w.ally("ashford", "vel", true, false);
    w.clues.push(Clue { tick: w.tick, place: "ashford".into(), thief, victim: "x".into(), items: Bag::from([(COINS.to_string(), 500)]), solved_by: vec![sleuth], people: "ashford".into(), ..Default::default() });
    lay_claims(&mut w, &c, &mut log);
    let ids: BTreeMap<u64, (u32, u32)> = w.factions["vel"].proposals.iter().filter(|p| matches!(p.motion, Motion::Redress { .. })).map(|p| (p.id, (0, 5))).collect();
    assert!(motion_text(&w, &c, &w.factions["vel"].proposals.iter().find(|p| ids.contains_key(&p.id)).unwrap().motion).contains("our alliance with them ends"));
    settle_motions(&mut w, &c, "vel", &ids, &mut log);
    assert!(!w.factions["vel"].allies.contains(&"ashford".to_string()) && !w.factions["ashford"].allies.contains(&"vel".to_string()));
    assert!(log.events.iter().any(|e| e.kind == "unally"));
}

// Rule: a theft nobody saw leaves a clue at the place, and investigating there can name the thief.
#[test]
fn an_unseen_theft_can_be_traced() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let place = w.characters["edda"].place.clone();
    for o in w.characters.values_mut() {
        o.asleep = o.id != "edda";
    }
    let victim = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
    w.characters.get_mut(&victim).unwrap().place = place.clone();
    w.characters.get_mut(&victim).unwrap().coins = 50;
    begin(&mut w, &c, "edda", Action::Steal { from: victim.clone(), items: Bag::from([(COINS.to_string(), 2)]) }, "", &mut log).unwrap();
    assert_eq!(w.clues.len(), 1);
    // The thief has no case against themself.
    assert!(begin(&mut w, &c, "edda", Action::Investigate, "", &mut log).is_err());
    // Bug: a theft by one's own people could not be traced ("you know already"), so the Black
    // Library could not find who robbed the Athenaeum, its people's aim, while its own folk stole
    // from each other a dozen times unseen (sessions 1405-1412): a kin sleuth traces it too.
    let sleuth = w.characters.values().find(|o| o.id != victim && o.id != "edda" && o.faction == w.characters["edda"].faction).unwrap().id.clone();
    let s = w.characters.get_mut(&sleuth).unwrap();
    s.place = place;
    s.asleep = false;
    s.skills.insert("investigation".into(), 10000.0);
    for _ in 0..40 {
        if !w.clues[0].solved_by.is_empty() {
            break;
        }
        begin(&mut w, &c, &sleuth, Action::Investigate, "", &mut log).unwrap();
    }
    assert_eq!(w.clues[0].solved_by, vec![sleuth.clone()]);
    assert!(w.characters[&sleuth].mind.knowledge.iter().any(|k| k.contains(&w.characters["edda"].name)));
    assert!(begin(&mut w, &c, &sleuth, Action::Investigate, "", &mut log).is_err());
}

// Rule (trial, Nov 23 2026): a people's studies of one theft add up, and the dearest it lost is
// studied first. Sessions 1730-1814: a fresh 8 wheat hid a 2103-coin raid, and each of 16 studies
// was a fresh 10% roll against a stealthy thief.
#[test]
fn a_peoples_studies_of_the_dearest_theft_add_up() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let sleuth = w.characters.values().find(|o| o.faction == "ashford").unwrap().id.clone();
    let thief = w.characters.values().find(|o| o.faction == "vel").unwrap().id.clone();
    let place = w.characters[&sleuth].place.clone();
    w.characters.get_mut(&sleuth).unwrap().skills.remove("investigation");
    w.characters.get_mut(&thief).unwrap().skills.insert("stealth".into(), 1e4);
    let theft = |n: u32| Clue { tick: w.tick, place: place.clone(), thief: thief.clone(), victim: "x".into(), items: Bag::from([(COINS.to_string(), n)]), people: "ashford".into(), ..Default::default() };
    let (dear, trifle) = (theft(500), theft(2));
    w.clues.extend([dear, trifle]);
    for _ in 0..14 {
        if !w.clues[0].solved_by.is_empty() {
            break;
        }
        begin(&mut w, &c, &sleuth, Action::Investigate, "", &mut log).unwrap();
    }
    assert!(w.clues[0].solved_by.contains(&sleuth), "{:?}", log.events.iter().map(|e| &e.text).collect::<Vec<_>>());
    assert_eq!(w.clues[1].studies, 0, "the trifle waits");
}

// Rule: a theft at a lawless place leaves no clue (players' proposal, session 663: Smugglers' Stair).
#[test]
fn a_theft_where_no_law_reaches_leaves_no_trail() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let place = w.characters["edda"].place.clone();
    w.places.get_mut(&place).unwrap().lawless = true;
    for o in w.characters.values_mut() {
        o.asleep = o.id != "edda";
    }
    let victim = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
    w.characters.get_mut(&victim).unwrap().place = place;
    w.characters.get_mut(&victim).unwrap().coins = 50;
    begin(&mut w, &c, "edda", Action::Steal { from: victim, items: Bag::from([(COINS.to_string(), 2)]) }, "", &mut log).unwrap();
    assert!(w.clues.is_empty());
}

// Bug: 19 w1 poison deaths in a row came from one unseen dose, so "leave this place" was never heeded (session 1017).
#[test]
fn one_dose_does_not_kill_the_healthy() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let place = w.characters["edda"].place.clone();
    let victim = w.characters.values().find(|o| o.faction != w.characters["edda"].faction && w.has_needs(o)).unwrap().id.clone();
    for o in w.characters.values_mut().filter(|o| o.id != "edda") {
        o.asleep = o.place == place;
    }
    let v = w.characters.get_mut(&victim).unwrap();
    (v.place, v.asleep, v.health, v.virtue) = (place, false, 100.0, String::new());
    v.inventory.clear();
    let e = w.characters.get_mut("edda").unwrap();
    e.skills.insert("poisoning".into(), 10000.0);
    e.inventory.insert("widows_kiss".into(), 2);
    slip_poison(&mut w, &c, "edda", &victim, "widows_kiss", &mut log).unwrap();
    assert_eq!(w.characters[&victim].health, 10.0);
    // Once they have chosen and stayed, the second kills.
    w.characters.get_mut(&victim).unwrap().dosed = false;
    slip_poison(&mut w, &c, "edda", &victim, "widows_kiss", &mut log).unwrap();
    assert!(!w.characters[&victim].alive);
    // Bug: Garrick, beaten senseless at 30 health, died of one dose he could not answer (tick 177887):
    // one lying senseless wakes at 1 at worst, free to act.
    let v = w.characters.get_mut(&victim).unwrap();
    (v.alive, v.health) = (true, 30.0);
    v.activity = Some(Activity { action: Action::Rest { hours: 4 }, label: crate::combat::SENSELESS_LABEL.into(), started: w.tick, ends: w.tick + 4, why: String::new(), pending: Bag::new(), spent: Bag::new(), practice: None, crew: false, crew_size: 0, mentor: false });
    w.characters.get_mut("edda").unwrap().inventory.insert("widows_kiss".into(), 1);
    slip_poison(&mut w, &c, "edda", &victim, "widows_kiss", &mut log).unwrap();
    let v = &w.characters[&victim];
    assert!(v.alive && v.health >= 1.0 && v.activity.is_none());
}

#[test]
fn a_new_whisper_opens_unplanned_deeds_once_without_revealing_the_queue() {
    let (mut w, c) = world();
    let e = w.characters.get_mut("edda").unwrap();
    e.mind.plan = "Bake bread.".into();
    w.clues.push(Clue { tick: w.tick, place: e.place.clone(), thief: "brann".into(), victim: "someone".into(), items: Bag::from([(COINS.into(), 5)]), ..Default::default() });
    let offered = |w: &World| choices(w, &c, "edda").iter().any(|ch| ch.template["verb"] == "investigate");
    assert!(!offered(&w));
    let e = w.characters.get_mut("edda").unwrap();
    e.hear_whisper(w.tick, "Investigate the missing coins.".into());
    e.whisper_now(w.tick, "Something is amiss here.".into());
    assert!(offered(&w));
    w.characters.get_mut("edda").unwrap().marks.insert("investigation".into(), "down".into());
    assert!(!offered(&w));
    let e = w.characters.get_mut("edda").unwrap();
    e.marks.clear();
    e.whisper.as_mut().unwrap().did.push(Thought { tick: w.tick, action: "talk".into(), why: String::new(), failed: None });
    assert!(!offered(&w));
    w.characters.get_mut("edda").unwrap().set_down_whisper(w.tick, "done");
    w.characters.get_mut("edda").unwrap().whisper.as_mut().unwrap().answer = "I will.".into();
    assert!(offered(&w));
    w.characters.get_mut("edda").unwrap().set_down_whisper(w.tick, "done");
    assert!(!offered(&w));
}

// Bug: nobody investigated in 20 w1 sessions; the robbed, no sleuths, were never offered it.
#[test]
fn the_robbed_may_investigate_where_it_happened() {
    let (mut w, c) = world();
    let place = w.characters["edda"].place.clone();
    let victim = w.characters.values().find(|o| o.faction != w.characters["edda"].faction).unwrap().id.clone();
    let v = w.characters.get_mut(&victim).unwrap();
    (v.place, v.asleep) = (place.clone(), false);
    v.skills.clear();
    let name = v.name.clone();
    let offered = |w: &World| choices(w, &c, &victim).iter().any(|ch| ch.template["verb"] == "investigate");
    w.clues.push(Clue { tick: w.tick, place: place.clone(), thief: "edda".into(), victim: "someone".into(), items: Bag::from([(COINS.to_string(), 5)]), poison: false, solved_by: vec![], people: String::new(), ..Default::default() });
    assert!(!offered(&w));
    w.clues[0].victim = name;
    assert!(offered(&w));
    // Rule: away from the theft only a tracing-glass bearer traces it (Mara's ledger-lens, session 1006).
    w.clues[0].place = "nowhere".into();
    assert!(!offered(&w));
    w.characters.get_mut(&victim).unwrap().inventory.insert("tracing_glass".into(), 1);
    assert!(offered(&w));
}

// Rule: a thief worked out is seized with no gaol by, the goods they still carry come back, and
// the robbed people's record shows it (the Brotherhood's proposal, session 1659); a fellow armed
// and fed hears the alarm.
#[test]
fn a_seized_thief_gives_back_the_goods() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let place = w.characters["edda"].place.clone();
    let (sleuth, mate) = { let mut v = w.characters.values().filter(|o| o.faction != w.characters["edda"].faction && o.faction == w.characters.values().find(|o| o.faction != w.characters["edda"].faction).unwrap().faction).map(|o| o.id.clone()); (v.next().unwrap(), v.next().unwrap()) };
    let fid = w.characters[&sleuth].faction.clone();
    for id in ["edda", sleuth.as_str(), mate.as_str()] {
        let o = w.characters.get_mut(id).unwrap();
        (o.place, o.asleep, o.activity, o.hunger, o.gaoled) = (place.clone(), true, None, 0.0, 0);
    }
    w.places.get_mut(&place).unwrap().buildings.retain(|b| !c.buildings.get(&b.kind).is_some_and(|d| d.gaol > 0));
    w.characters.get_mut("edda").unwrap().coins = 30;
    w.characters.get_mut(&mate).unwrap().inventory.insert("sword".into(), 1);
    let tick = w.tick;
    clue(&mut w, Clue { tick, place: place.clone(), thief: "edda".into(), victim: "someone".into(), items: Bag::from([(COINS.to_string(), 50)]), poison: false, solved_by: vec![sleuth.clone()], people: fid.clone(), ..Default::default() });
    assert!(choices(&w, &c, &mate).iter().any(|ch| ch.template["verb"] == "alarm"));
    w.characters.get_mut(&sleuth).unwrap().asleep = false;
    let before = w.characters[&sleuth].coins;
    begin(&mut w, &c, &sleuth, Action::Arrest { who: "edda".into() }, "", &mut log).unwrap();
    assert_eq!((w.characters["edda"].coins, w.characters[&sleuth].coins), (0, before + 30));
    assert_eq!(w.factions[&fid].kept.last(), Some(&(w.tick, true)));
    // Rule: seized where no gaol stands, the thief is bound to the seizer for the theft's worth,
    // not let go (14 of 19 arrests walked free, w1 ticks 186000-188400).
    assert_eq!((fettered_by(&w, &w.characters["edda"]), w.characters["edda"].theft_worth), (Some(sleuth.as_str()), 50));
}

// Rule: an enemy building away from its people's home burns only while none of them or their guards stand by.
#[test]
fn an_unguarded_enemy_building_can_be_burnt() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.factions.get_mut("vel").unwrap().hostile = vec!["ashford".into()];
    let place = w.characters["edda"].place.clone();
    for o in w.characters.values_mut().filter(|o| o.faction == "vel") {
        o.place = "necropolis".into();
    }
    let id = w.new_id();
    w.places.get_mut(&place).unwrap().buildings.push(Building { id, kind: "crypt".into(), faction: Some("vel".into()), ..Default::default() });
    let guard = w.new_id();
    w.creatures.push(Creature { order: Order::Hold { place: place.clone() }, health: 100.0, ..Creature::new(guard, "skeleton", Some("vel"), &place) });
    assert!(begin(&mut w, &c, "edda", Action::Raze { building: "crypt".into() }, "", &mut log).is_err());
    w.creatures.retain(|m| m.id != guard);
    begin(&mut w, &c, "edda", Action::Raze { building: "crypt".into() }, "", &mut log).unwrap();
    assert!(!w.places[&place].buildings.iter().any(|b| b.id == id));
}

// Rule (the user, Nov 8 2026): a home whose roads an enemy holds, two in three, is besieged at dawn:
// its minions' keep doubles; won back, the siege is broken.
#[test]
fn holding_a_homes_roads_besieges_it() {
    let (mut w, _) = world();
    let mut log = Log::default();
    w.factions.get_mut("vel").unwrap().hostile = vec!["ashford".into()];
    w.factions.get_mut("ashford").unwrap().hostile = vec!["vel".into()];
    let home = w.factions["ashford"].home.clone();
    for o in w.characters.values_mut() {
        o.place = if o.faction == "ashford" { home.clone() } else { "necropolis".into() };
    }
    let roads: Vec<String> = w.roads_from(&home).into_iter().filter(|p| w.places.contains_key(p)).collect();
    for p in &roads {
        let id = w.new_id();
        w.creatures.push(Creature { order: Order::Hold { place: p.clone() }, health: 100.0, ..Creature::new(id, "skeleton", Some("vel"), p) });
    }
    let id = w.new_id();
    w.creatures.push(Creature { order: Order::Guard, health: 100.0, ..Creature::new(id, "sellsword", Some("ashford"), &home) });
    let keep = w.upkeep_of("ashford", "sellsword").get(COINS).copied().unwrap_or(0);
    sieges(&mut w, &mut log);
    assert!(w.factions["ashford"].besieged);
    assert_eq!(w.upkeep_of("ashford", "sellsword").get(COINS).copied().unwrap_or(0), keep * 2);
    w.creatures.retain(|m| m.faction.as_deref() != Some("vel"));
    sieges(&mut w, &mut log);
    assert!(!w.factions["ashford"].besieged);
}

// Rule (the user, Nov 8 2026): a council musters troops at its barracks from its store's arms, to
// patrol if the motion says so, and its people see where its troops stand.
#[test]
fn a_council_musters_troops_to_patrol_and_sees_through_them() {
    let (mut w, c) = world();
    let home = w.factions["ashford"].home.clone();
    let bid = w.new_id();
    w.places.get_mut(&home).unwrap().buildings.push(Building { id: bid, kind: "barracks".into(), faction: Some("ashford".into()), condition: 100.0, level: 1, ..Default::default() });
    let f = w.factions.get_mut("ashford").unwrap();
    f.treasury = 10_000;
    f.stockpile = Bag::from([("hardened_spear".into(), 2), ("jerkin".into(), 2), ("bread".into(), 20)]);
    let said = hire_guards(&mut w, &c, "ashford", 2, "militia", true);
    assert!(said.contains("patrol"), "{said}");
    let troops: Vec<&Creature> = w.creatures.iter().filter(|m| m.kind == "militia").collect();
    assert_eq!(troops.len(), 2);
    assert!(troops.iter().all(|m| m.order == Order::Patrol));
    assert_eq!(w.factions["ashford"].stockpile.get("hardened_spear").copied().unwrap_or(0), 0);
    let away = w.routes.iter().find(|(a, _)| *a == home).map(|(_, b)| b.clone()).unwrap();
    w.creatures.iter_mut().find(|m| m.kind == "militia").unwrap().place = away.clone();
    assert!(w.sees("ashford").contains(&away));
}

// Rule (the Marevanti League's proposal, Nov 11 2026): a watchman sworn at a reeve's office walks
// its beat there at once (an idle one would watch nothing), and the office's people keep its peace.
#[test]
fn a_watchman_sworn_at_a_reeves_office_holds_its_place() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let here = w.characters["edda"].place.clone();
    let bid = w.new_id();
    w.places.get_mut(&here).unwrap().buildings.push(Building { id: bid, kind: "reeve_office".into(), faction: Some("ashford".into()), condition: 100.0, level: 1, ..Default::default() });
    w.characters.get_mut("edda").unwrap().inventory = Bag::from([("hardened_spear".into(), 1), ("lantern".into(), 1), ("bread".into(), 4)]);
    begin(&mut w, &c, "edda", Action::Craft { recipe: "swear_watchman".into(), times: 1 }, "", &mut log).unwrap();
    w.tick = w.characters["edda"].activity.as_ref().unwrap().ends;
    complete(&mut w, &c, "edda", &mut log);
    let m = w.creatures.iter().find(|m| m.kind == "watchman").unwrap();
    assert_eq!(m.order, Order::Hold { place: here.clone() });
    assert_eq!(watch_of(&w, &c, &here).as_deref(), Some("ashford"));
}

// Rule (the user, Nov 8 2026): troops on patrol set an enemy building alight and it burns down only
// after 4 hours with none of its people come; better troops want a barracks raised higher.
#[test]
fn troops_on_patrol_burn_after_the_fire_takes_and_barracks_levels_gate_troops() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.factions.get_mut("vel").unwrap().hostile = vec!["ashford".into()];
    w.factions.get_mut("ashford").unwrap().hostile = vec!["vel".into()];
    for o in w.characters.values_mut().filter(|o| o.faction == "vel") {
        o.place = "necropolis".into();
    }
    let here = w.characters["edda"].place.clone();
    let id = w.new_id();
    w.places.get_mut(&here).unwrap().buildings.push(Building { id, kind: "crypt".into(), faction: Some("vel".into()), condition: 100.0, ..Default::default() });
    let mid = w.new_id();
    w.creatures.push(Creature { order: Order::Patrol, health: 100.0, ..Creature::new(mid, "militia", Some("ashford"), &here) });
    crate::creatures::step(&mut w, &c, &mut log);
    assert!(w.places[&here].buildings.iter().any(|b| b.id == id));
    w.tick += 4;
    crate::creatures::step(&mut w, &c, &mut log);
    assert!(!w.places[&here].buildings.iter().any(|b| b.id == id));
    let bid = w.new_id();
    w.places.get_mut(&here).unwrap().buildings.push(Building { id: bid, kind: "barracks".into(), faction: Some("ashford".into()), condition: 100.0, level: 1, ..Default::default() });
    let edda = w.characters.get_mut("edda").unwrap();
    edda.skills.insert("blades".into(), 400.0);
    assert!(craft_blocker(&w, &c, &w.characters["edda"], "arm_man_at_arms").is_some_and(|e| e.contains("level 3")));
    w.places.get_mut(&here).unwrap().buildings.iter_mut().find(|b| b.id == bid).unwrap().level = 3;
    assert!(!craft_blocker(&w, &c, &w.characters["edda"], "arm_man_at_arms").is_some_and(|e| e.contains("level 3")));
}

// Bug (Dec 2 2026): the fire was checked by any burnable building there, not the one set alight:
// with A's and B's side by side, A's defender came, and A's burnt down as B's stood unguarded.
#[test]
fn a_defended_building_is_spared_though_another_burnable_stands_by() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let mut rival = w.factions["vel"].clone();
    rival.home = "crossroads".into();
    w.factions.insert("rival".into(), rival);
    w.factions.get_mut("ashford").unwrap().hostile = vec!["vel".into(), "rival".into()];
    for o in w.characters.values_mut().filter(|o| o.faction == "vel") {
        o.place = "necropolis".into();
    }
    let here = w.characters["edda"].place.clone();
    let (a, b) = (w.new_id(), w.new_id());
    let p = w.places.get_mut(&here).unwrap();
    p.buildings.push(Building { id: a, kind: "crypt".into(), faction: Some("vel".into()), condition: 100.0, ..Default::default() });
    p.buildings.push(Building { id: b, kind: "crypt".into(), faction: Some("rival".into()), condition: 100.0, ..Default::default() });
    let mid = w.new_id();
    w.creatures.push(Creature { order: Order::Patrol, health: 100.0, ..Creature::new(mid, "militia", Some("ashford"), &here) });
    crate::creatures::step(&mut w, &c, &mut log);
    assert_eq!(w.creatures.iter().find(|m| m.id == mid).unwrap().burning, Some(a));
    let defender = w.characters.values_mut().find(|o| o.faction == "vel" && o.alive).unwrap();
    (defender.place, defender.asleep) = (here.clone(), false);
    w.tick += 4;
    crate::creatures::step(&mut w, &c, &mut log);
    assert!(w.places[&here].buildings.iter().any(|x| x.id == a));
}

// Rule (players, Nov 8 2026): a patrol finds the nearest unguarded enemy building to burn, and
// burnt on its holder's land it scorches the land: half of what grows there is spoilt.
#[test]
fn a_patrol_finds_enemy_buildings_and_burning_scorches_their_land() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.factions.get_mut("vel").unwrap().hostile = vec!["ashford".into()];
    w.factions.get_mut("ashford").unwrap().hostile = vec!["vel".into()];
    for o in w.characters.values_mut().filter(|o| o.faction == "vel") {
        o.place = "necropolis".into();
    }
    let here = w.characters["edda"].place.clone();
    let grows = |p: &Place| p.resources.iter().filter(|r| !c.items.get(&r.def.item).is_some_and(|d| d.drawn)).map(|r| r.def.stock).sum::<f32>();
    let there = w.routes.iter().find(|(a, b)| *a == here && b != "necropolis" && grows(&w.places[b]) > 0.0).map(|(_, b)| b.clone()).unwrap();
    let id = w.new_id();
    let p = w.places.get_mut(&there).unwrap();
    p.buildings.push(Building { id, kind: "crypt".into(), faction: Some("vel".into()), condition: 100.0, ..Default::default() });
    p.owner = Some("vel".into());
    let stock = grows(p);
    assert_eq!(patrol_goal(&w, &w.characters["edda"]).map(|g| g.0), Some(there.clone()));
    w.characters.get_mut("edda").unwrap().place = there.clone();
    begin(&mut w, &c, "edda", Action::Raze { building: "crypt".into() }, "", &mut log).unwrap();
    assert!(w.places[&there].scorched > w.tick);
    assert!(grows(&w.places[&there]) <= stock / 2.0 + 1.0);
}

// Rule: a blade drawn on a sleeper with no one awake to see lands from hiding; a creed's brothers are spared.
#[test]
fn a_backstab_on_a_sleeper_goes_unseen() {
    let (mut w, mut c) = world();
    let mut log = Log::default();
    let place = w.characters["edda"].place.clone();
    let mark = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
    for o in w.characters.values_mut() {
        o.asleep = o.id != "edda";
        if o.id == mark {
            o.place = place.clone();
        }
    }
    // Only a practised hand with a small blade may strike from hiding.
    assert!(begin(&mut w, &c, "edda", Action::Backstab { target: mark.clone(), mercy: "rob".into() }, "", &mut log).is_err());
    let edda = w.characters.get_mut("edda").unwrap();
    edda.skills.insert("stealth".into(), (BACKSTAB_STEALTH * BACKSTAB_STEALTH) as f32);
    edda.inventory.insert("dagger".into(), 1);
    begin(&mut w, &c, "edda", Action::Backstab { target: mark.clone(), mercy: "rob".into() }, "", &mut log).unwrap();
    let a = w.ambushes.last().unwrap();
    assert!(a.sneak >= 1 && a.sure && a.victim == mark);
    // Rule: a sleeper's trip-cord wakes them, so the blow is not sure, and it is spent.
    c.items.get_mut("trip_cord").unwrap().wakes = 1.0;
    w.characters.get_mut(&mark).unwrap().inventory.insert("trip_cord".into(), 1);
    begin(&mut w, &c, "edda", Action::Backstab { target: mark.clone(), mercy: "rob".into() }, "", &mut log).unwrap();
    assert!(!w.ambushes.last().unwrap().sure && !w.characters[&mark].asleep && !w.characters[&mark].inventory.contains_key("trip_cord"));
    let fid = w.characters["edda"].faction.clone();
    w.characters.get_mut(&mark).unwrap().faction = fid.clone();
    c.creeds.insert(fid, crate::content::CreedDef { text: "honour".into(), day: String::new(), no_theft_within: true, kin_known: false, calling_card: false, shared_goods: false, raise_own: false });
    assert!(begin(&mut w, &c, "edda", Action::Backstab { target: mark, mercy: "rob".into() }, "", &mut log).is_err());
}

// Bug (session 285): "abandon {"building":"house"}" fell on a finished house, not one's own foundation.
#[test]
fn abandoning_a_kind_finds_ones_foundation() {
    let (mut w, c) = world();
    let site: Site = serde_json::from_value(json!({"id": 999, "kind": "house", "faction": "ashford", "started_by": "edda", "work_done": 0.0, "work_needed": 10.0})).unwrap();
    w.places.get_mut("ashford").unwrap().sites.push(site);
    let choice = Choice { label: String::new(), template: json!({"verb":"demolish","building":0}), args: "building" };
    let mut args = json!({"building": "house"});
    name_building(&w, &c, &w.characters["edda"], &choice, &mut args);
    assert_eq!(args["building"], 999);
    // The label's count, "Great Granary x5", is no part of the name (13 upgrades failed, ticks 226560-249850).
    let mut args = json!({"building": "house x2"});
    name_building(&w, &c, &w.characters["edda"], &choice, &mut args);
    assert_eq!(args["building"], 999);
    // Nor is it when sent as a list, ["Great Granary", 5] (7 upgrades failed, sessions 2619-2635).
    let mut args = json!({"building": ["house", 2]});
    name_building(&w, &c, &w.characters["edda"], &choice, &mut args);
    assert_eq!(args["building"], 999);
}

// Bug: Edric promised for two days to withdraw his motion and could not (session 588).
#[test]
fn a_motion_can_be_withdrawn() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let house = w.places["ashford"].buildings.iter().find(|b| b.kind == "house").unwrap().id;
    let motion = |m: &str| Action::Propose { motion: m.into(), building: house, to: String::new(), coins: 0, faction: String::new(), why: "x".into(), rule: String::new(), wage: 0, law: String::new(), ask: 0, clauses: Clauses::default() };
    begin(&mut w, &c, "edda", motion("demolish"), "", &mut log).unwrap();
    let e = w.characters.get_mut("edda").unwrap();
    (e.activity, e.mind.plan) = (None, "Withdraw #28596.".into());
    assert!(choices(&w, &c, "edda").iter().any(|ch| ch.template["motion"] == "withdraw"));
    begin(&mut w, &c, "edda", motion("withdraw"), "", &mut log).unwrap();
    assert!(w.factions["ashford"].proposals.is_empty());
}

// Bug: Jaquki's home stayed at Ashford when the Pact moved to Bloodbriar; one each barred a new
// one and no option offered pulling the old one down (sessions 580-589).
#[test]
fn one_pulls_down_ones_own_home() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let house = w.places["ashford"].buildings.iter().find(|b| b.kind == "house").unwrap().id;
    let h = w.places.get_mut("ashford").unwrap().buildings.iter_mut().find(|b| b.id == house).unwrap();
    (h.owner, h.stash) = (Some("edda".into()), Bag::from([(COINS.to_string(), 50), ("bread".to_string(), 3)]));
    let e = w.characters.get_mut("edda").unwrap();
    (e.activity, e.mind.plan, e.coins) = (None, "Pull down my home to move.".into(), 0);
    assert!(choices(&w, &c, "edda").iter().any(|ch| ch.template["verb"] == "demolish" && ch.template["building"] == house));
    begin(&mut w, &c, "edda", Action::Demolish { building: house }, "", &mut log).unwrap();
    assert_eq!(w.characters["edda"].coins, 50);
    assert_eq!(w.places["ashford"].ground.get("bread"), Some(&3));
}

// Bug: Ilyra put her own ossuary's tearing down to the council 10 times (sessions 1610-1620),
// always refused as "no building here in common": an owner's motion tears it down.
#[test]
fn an_owners_demolish_motion_tears_it_down() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let house = w.places["ashford"].buildings.iter().find(|b| b.kind == "house").unwrap().id;
    w.places.get_mut("ashford").unwrap().buildings.iter_mut().find(|b| b.id == house).unwrap().owner = Some("edda".into());
    let propose = Action::Propose { motion: "demolish".into(), building: house, to: String::new(), coins: 0, faction: String::new(), why: "x".into(), rule: String::new(), wage: 0, law: String::new(), ask: 0, clauses: Clauses::default() };
    begin(&mut w, &c, "edda", propose, "", &mut log).unwrap();
    assert!(!w.places["ashford"].buildings.iter().any(|b| b.id == house));
}

// Rule: in a council a building comes down only by the evening vote, and
// one voice is not enough.
#[test]
fn council_demolition_needs_a_vote() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let house = w.places["ashford"].buildings.iter().find(|b| b.kind == "house").unwrap().id;
    assert!(begin(&mut w, &c, "edda", Action::Demolish { building: house }, "", &mut log).is_err());
    let propose = Action::Propose { motion: "demolish".into(), building: house, to: String::new(), coins: 0, faction: String::new(), why: "x".into(), rule: String::new(), wage: 0, law: String::new(), ask: 0, clauses: Clauses::default() };
    begin(&mut w, &c, "edda", propose.clone(), "", &mut log).unwrap();
    assert!(begin(&mut w, &c, "edda", propose.clone(), "", &mut log).is_err());
    let id = w.factions["ashford"].proposals[0].id;
    settle_motions(&mut w, &c, "ashford", &BTreeMap::from([(id, (1, 0))]), &mut log);
    assert!(w.places["ashford"].buildings.iter().any(|b| b.id == house));
    assert!(w.factions["ashford"].proposals.is_empty());
    begin(&mut w, &c, "edda", propose, "", &mut log).unwrap();
    let id = w.factions["ashford"].proposals[0].id;
    settle_motions(&mut w, &c, "ashford", &BTreeMap::from([(id, (2, 1))]), &mut log);
    assert!(!w.places["ashford"].buildings.iter().any(|b| b.id == house));
}

// Rule: walls add plots, times their level, without taking one; everything else takes one.
#[test]
fn walls_add_plots() {
    let (mut w, c) = world();
    let free = w.free_plots("ashford", &c);
    w.places.get_mut("ashford").unwrap().buildings.push(Building { id: 999, kind: "palisade".into(), faction: Some("ashford".into()), ..Default::default() });
    assert_eq!(w.free_plots("ashford", &c), free + 4);
    w.places.get_mut("ashford").unwrap().buildings.last_mut().unwrap().level = 2;
    assert_eq!(w.free_plots("ashford", &c), free + 8);
}

// Rule: a scaling ladder counts the walls once, not three times, a firepot
// once fewer, both not at all, and the raid uses them up.
#[test]
fn ladder_gets_over_walls_once() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.places.get_mut("ashford").unwrap().buildings.push(Building { id: 999, kind: "palisade".into(), faction: Some("ashford".into()), ..Default::default() });
    w.characters.get_mut("grist").unwrap().place = "ashford".into();
    let def = |w: &World| raid_sides(w, &c, &w.characters["grist"], "ashford").unwrap().2;
    let without = def(&w);
    w.characters.get_mut("grist").unwrap().inventory.insert("ladder".into(), 1);
    assert_eq!(def(&w), without - 2 * w.defense_at("ashford", &c));
    w.characters.get_mut("grist").unwrap().inventory.insert("firepot".into(), 1);
    assert_eq!(def(&w), without - 3 * w.defense_at("ashford", &c));
    let _ = begin(&mut w, &c, "grist", Action::Raid { want: Bag::new(), on: String::new() }, "", &mut log);
    assert!(!w.characters["grist"].inventory.contains_key("ladder"));
    assert!(!w.characters["grist"].inventory.contains_key("firepot"));
}

// Session 1424: no war for 20 sessions, so no raid; masked, one raids any people's store at
// peace, and the raided blame the people the mask names.
#[test]
fn a_masked_raid_needs_no_war_and_blames_the_mask() {
    let (mut w, c) = world();
    let mut log = Log::default();
    for f in w.factions.values_mut() {
        f.hostile.clear();
    }
    let mine = w.characters["grist"].faction.clone();
    let other = w.factions.keys().find(|f| **f != mine && **f != "ashford").unwrap().clone();
    let g = w.characters.get_mut("grist").unwrap();
    (g.place, g.activity, g.stole) = ("ashford".into(), None, 0);
    assert!(raid_sides(&w, &c, &w.characters["grist"], "ashford").is_none(), "no raid at peace unmasked");
    w.characters.get_mut("grist").unwrap().guise = Some(Guise { name: "Red Hood".into(), alias: "stranger9".into(), faction: other.clone(), until: w.tick + 8 });
    assert!(raid_sides(&w, &c, &w.characters["grist"], "ashford").is_some());
    for o in w.characters.values_mut().filter(|o| o.faction == "ashford") {
        o.place = "nowhere".into();
    }
    raid(&mut w, &c, "grist", &Bag::new(), &mut log).unwrap();
    let blamed = format!("at the door of {} (masked)", w.people_name(&other));
    assert!(log.events.iter().any(|e| e.text.contains(&blamed)));
}

// Rule (the Brotherhood's player, Nov 15 2026, "Leroy Jenkins"): a raid one's side would win under
// RAID_FLOOR in 100 is not offered; the band is, saying what it takes.
#[test]
fn a_hopeless_raid_is_not_offered_and_the_band_says_what_it_takes() {
    let (mut w, c) = world();
    let road = w.roads_from("ashford")[0].clone();
    let g = w.characters.get_mut("grist").unwrap();
    (g.place, g.activity, g.stole) = (road.clone(), None, 0);
    let steal = |w: &World| { let mut out = vec![]; crime_choices(w, &c, &w.characters["grist"], &mut out); out.iter().any(|o| o.label.contains("steal in on")) };
    assert!(steal(&w));
    for i in 0..40 {
        w.creatures.push(Creature { order: crate::state::Order::Guard, ..Creature::new(9000 + i, "man_at_arms", Some("ashford"), "ashford") });
    }
    assert!(!steal(&w));
    let gf = w.characters["grist"].faction.clone();
    w.factions.get_mut("ashford").unwrap().hostile.push(gf.clone());
    w.factions.get_mut(&gf).unwrap().hostile.push("ashford".into());
    let mut out = vec![];
    band_choices(&w, &c, &w.characters["grist"], &mut out);
    assert!(out.iter().any(|o| o.label.contains("ashford: you and your people here win")), "{:?}", out.iter().map(|o| &o.label).collect::<Vec<_>>());
}

// Sessions 1367-1370: the Brotherhood readied a sleeping-store raid on Bloodbriar, 14h from the
// Stair, and never went, nor stood one road off by dark; a company sets out to come by dark and
// strikes as it comes. Session 1439: 8 masks worn by day, the steal-in offered once, as the road
// had to end by dark; setting out by day, it waits for dusk.
#[test]
fn a_company_sets_out_by_day_and_steals_in_at_dusk() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let road = w.roads_from("ashford")[0].clone();
    let g = w.characters.get_mut("grist").unwrap();
    (g.place, g.activity, g.stole) = (road.clone(), None, 0);
    let h = w.route(&road, "ashford", "grist").unwrap().0.max(1);
    w.tick = w.tick / 24 * 24 + 24 + 12 - h;
    assert_eq!(steal_in_targets(&w, &c, &w.characters["grist"]).first(), Some(&("ashford".to_string(), h + 10)));
    begin(&mut w, &c, "grist", Action::Raid { want: Bag::new(), on: "ashford".into() }, "", &mut log).unwrap();
    assert_eq!(w.characters["grist"].place, road);
    w.tick += h + 10;
    assert!(crate::sim::is_night(w.tick));
    complete(&mut w, &c, "grist", &mut log);
    assert_eq!(w.characters["grist"].place, "ashford");
}

// Session 2436: Beard, first by name and their nerve spent, "led" George's six in, and all turned back.
#[test]
fn who_set_out_leads_the_company_in() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let mate = w.characters.values().find(|o| o.faction == w.characters["grist"].faction && o.id != "grist").unwrap().id.clone();
    w.tick = w.tick / 24 * 24 + 24 + 23;
    let name = w.characters["grist"].name.clone();
    for (id, why, stole) in [("grist", "gold".to_string(), 0), (mate.as_str(), format!("with {name}"), w.tick - 1)] {
        start(&mut w, id, Action::Raid { want: Bag::new(), on: "ashford".into() }, String::new(), 1, &why, Bag::new());
        w.characters.get_mut(id).unwrap().stole = stole;
    }
    w.tick += 1;
    complete(&mut w, &c, &mate, &mut log);
    assert!(log.events.iter().any(|e| e.kind == "arrive" && e.actors == ["grist"]));
}

// Session 1442: no raid in 20 sessions; a masked thief at home was offered no steal-in on the Pact,
// as the ladders, firepots and masks lay in the store and only what one carried or wore counted.
#[test]
fn a_masked_company_fits_out_from_its_store() {
    let (mut w, c) = world();
    let mut log = Log::default();
    for f in w.factions.values_mut() {
        f.hostile.clear();
    }
    let mine = w.characters["grist"].faction.clone();
    let home = w.factions[&mine].home.clone();
    let mate = w.characters.values().find(|o| o.faction == mine && o.id != "grist").unwrap().id.clone();
    for id in ["grist", mate.as_str()] {
        let g = w.characters.get_mut(id).unwrap();
        (g.place, g.activity, g.stole, g.guise) = (home.clone(), None, 0, None);
        g.inventory.clear();
    }
    let s = &mut w.factions.get_mut(&mine).unwrap().stockpile;
    s.extend([("mummers_mask".to_string(), 1), ("ladder".into(), 1), ("firepot".into(), 1)]);
    w.characters.get_mut("grist").unwrap().guise = Some(Guise { name: "Red Hood".into(), alias: "stranger9".into(), faction: String::new(), until: w.tick + 8 });
    let (on, _) = steal_in_targets(&w, &c, &w.characters["grist"]).into_iter().next().expect("a home in reach");
    begin(&mut w, &c, "grist", Action::Raid { want: Bag::new(), on }, "", &mut log).unwrap();
    assert!(w.characters[&mate].guise.is_some(), "the mate masks from the store");
    assert!(w.characters["grist"].inventory.contains_key("ladder") && w.characters["grist"].inventory.contains_key("firepot"));
    assert_eq!(w.factions[&mine].stockpile.get("ladder").copied().unwrap_or(0), 0);
}

// Session 1488: Archeon's company stealing in on the Stair took Handyman Pete from his well,
// thirsty with nothing to drink, and he died on the 22h march beside a store of 133 water.
#[test]
fn a_company_stealing_in_takes_water_from_the_store_or_stays_home() {
    for water in [0, 9] {
        let (mut w, c) = world();
        let mut log = Log::default();
        let mine = w.characters["grist"].faction.clone();
        let home = w.factions[&mine].home.clone();
        let mates: Vec<String> = w.characters.values().filter(|o| o.faction == mine && o.id != "grist").map(|o| o.id.clone()).take(2).collect();
        assert!(!mates.is_empty());
        for id in std::iter::once("grist").chain(mates.iter().map(String::as_str)) {
            let g = w.characters.get_mut(id).unwrap();
            (g.place, g.activity, g.stole, g.thirst, g.hunger, g.asleep) = (home.clone(), None, 0, 95.0, 0.0, false);
            (g.inventory, g.chest) = (Bag::from([("mummers_mask".to_string(), 1), ("bread".into(), 3)]), Bag::new());
        }
        w.characters.get_mut("grist").unwrap().guise = Some(Guise { name: "Red Hood".into(), alias: "stranger9".into(), faction: String::new(), until: w.tick + 8 });
        let (on, _) = steal_in_targets(&w, &c, &w.characters["grist"]).into_iter().next().expect("a home in reach");
        w.factions.get_mut(&mine).unwrap().stockpile = Bag::from([("water".to_string(), water), ("mummers_mask".into(), 2)]);
        begin(&mut w, &c, "grist", Action::Raid { want: Bag::new(), on }, "", &mut log).unwrap();
        for m in &mates {
            let (goes, drinks) = (travelling(&w.characters[m]), w.characters[m].inventory.get("water").copied().unwrap_or(0));
            assert_eq!((goes, drinks > 0), (water > 0, water > 0), "{m} with {water} water in the store");
        }
    }
}

// Sessions 1413-1433: no raid in 20 sessions, all at truce; a mask held 8h and the Stair lies
// 14h from Bloodbriar, so a masked raid was never offered. Masked, one steals in at peace.
#[test]
fn a_masked_company_steals_in_at_peace() {
    let (mut w, c) = world();
    let mut log = Log::default();
    for f in w.factions.values_mut() {
        f.hostile.clear();
    }
    let road = w.roads_from("ashford")[0].clone();
    let g = w.characters.get_mut("grist").unwrap();
    (g.place, g.activity, g.stole) = (road.clone(), None, 0);
    let h = w.route(&road, "ashford", "grist").unwrap().0.max(1);
    w.tick = w.tick / 24 * 24 + 24 + 23 - h;
    w.characters.get_mut("grist").unwrap().inventory.remove("mummers_mask");
    assert!(steal_in_targets(&w, &c, &w.characters["grist"]).is_empty(), "with no mask, no steal-in at peace");
    w.characters.get_mut("grist").unwrap().guise = Some(Guise { name: "Red Hood".into(), alias: "stranger9".into(), faction: String::new(), until: w.tick + 1 });
    assert!(steal_in_targets(&w, &c, &w.characters["grist"]).iter().any(|t| t.0 == "ashford"));
    begin(&mut w, &c, "grist", Action::Raid { want: Bag::new(), on: "ashford".into() }, "", &mut log).unwrap();
    assert!(w.characters["grist"].guise.as_ref().unwrap().until > w.tick + h, "the mask holds till they come");
}

// Nov 15 2026: the Brotherhood (stealth 53-71) stole in on Bloodbriar and was cut down twice by
// strength; a steal-in is tried quietly first, and the clumsiest of the company gives it away.
// Sessions 1603-1621: all 34 steal-ins went unseen; the folk awake at home watch by their eyes.
#[test]
fn the_homes_best_watch_against_the_clumsiest_and_smoke_hides_it() {
    let (mut w, c) = world();
    let fid = w.factions.iter().find(|(_, f)| f.home == "ashford").unwrap().0.clone();
    w.places.get_mut("ashford").unwrap().buildings.retain(|b| b.faction.as_deref() != Some(fid.as_str()));
    w.creatures.retain(|m| m.faction.as_deref() != Some(fid.as_str()));
    w.factions.get_mut(&fid).unwrap().stockpile.clear();
    let eye = w.characters.values().find(|o| o.faction == fid).unwrap().id.clone();
    w.characters.get_mut(&eye).unwrap().skills.insert("investigation".into(), 900.0);
    let mut sly = w.characters["grist"].clone();
    sly.skills.insert("stealth".into(), 3600.0);
    let clumsy = Character { skills: Default::default(), ..sly.clone() };
    let watch = [eye];
    assert!(slip_chance(&w, &c, &[&sly], &fid, "ashford", &[]) >= 95, "no one watching, nothing sees");
    let alone = slip_chance(&w, &c, &[&sly], &fid, "ashford", &watch);
    let pair = slip_chance(&w, &c, &[&sly, &clumsy], &fid, "ashford", &watch);
    assert!(alone < 85 && pair + 25 < alone, "alone {alone}, with a clumsy one {pair}");
    // Session 1600: all of stealth's own recipes unmade while both sides stole in; a carried smoke pot hides too.
    let mut potted = clumsy.clone();
    potted.inventory.insert("smoke_pot".into(), 1);
    assert!(slip_chance(&w, &c, &[&sly, &potted], &fid, "ashford", &watch) > pair, "a smoke pot hides them");
    w.fires.push(crate::state::Blaze { place: "ashford".into(), faction: fid.clone(), until: w.tick + 5, ..Default::default() });
    assert!(slip_chance(&w, &c, &[&sly, &clumsy], &fid, "ashford", &watch) > pair, "smoke hides them");
    // Sessions 2022-2066: Ashford's store emptied 29 times running, 0 seen; a robbed store
    // bolts its doors, a fresh theft watches hardest, an old one is forgotten.
    w.fires.clear();
    w.tick += 200;
    let before = slip_chance(&w, &c, &[&sly], &fid, "ashford", &watch);
    w.factions.get_mut(&fid).unwrap().bolted = vec![w.tick, w.tick, w.tick.saturating_sub(BOLT_HOURS)];
    assert_eq!(bolted(&w, &fid).0, 2, "a theft 3 days old is forgotten");
    assert!(slip_chance(&w, &c, &[&sly], &fid, "ashford", &watch) + 5 < before, "a robbed store watches harder");
}

// Rule: a steal-in seen at peace carries nothing off; the masks come off, the home wakes, and
// its folk there have worked the thieves out (Ashford Folk robbed 17 times, none answered).
#[test]
fn a_steal_in_seen_at_peace_names_the_thieves_and_takes_nothing() {
    let (mut w, c) = world();
    let mut log = Log::default();
    for f in w.factions.values_mut() {
        f.hostile.clear();
    }
    let fid = w.factions.iter().find(|(_, f)| f.home == "ashford").unwrap().0.clone();
    assert_ne!(w.characters["grist"].faction, fid);
    let sleeper = w.characters.values().find(|o| o.faction == fid && o.alive).unwrap().id.clone();
    let s = w.characters.get_mut(&sleeper).unwrap();
    (s.place, s.asleep, s.activity) = ("ashford".into(), true, None);
    let g = w.characters.get_mut("grist").unwrap();
    (g.place, g.activity) = ("ashford".into(), None);
    g.guise = Some(Guise { name: "a masked stranger".into(), alias: "stranger9".into(), faction: String::new(), until: w.tick + 8 });
    w.factions.get_mut(&fid).unwrap().treasury = 1000;
    let store = w.factions[&fid].stockpile.clone();
    noticed(&mut w, &c, &fid, &["grist".to_string()], &Bag::new(), 50, &[], &mut log);
    let g = &w.characters["grist"];
    assert!(g.guise.is_none() && g.caught == w.tick);
    assert!(!w.characters[&sleeper].asleep, "the alarm wakes the home");
    assert!(w.clues.iter().any(|k| k.thief == "grist" && k.solved_by.contains(&sleeper)));
    assert_eq!((w.factions[&fid].treasury, &w.factions[&fid].stockpile), (1000, &store));
}

// Bug (w1, sessions 2140-2227): the Brotherhood and the Pact held each other enemy without war, and
// every caught steal-in became a lost raid that killed (Rufus 13 times). Seen, they are named, not fought.
#[test]
fn a_steal_in_seen_by_an_enemy_without_war_is_not_fought() {
    let (mut w, c) = world();
    let mut log = Log::default();
    for f in w.factions.values_mut() {
        f.hostile.clear();
    }
    let fid = w.factions.iter().find(|(_, f)| f.home == "ashford").unwrap().0.clone();
    let theirs = w.characters["grist"].faction.clone();
    w.set_stance(&fid, &theirs, "enemy");
    w.set_stance(&theirs, &fid, "enemy");
    assert!(w.at_odds(&fid, &theirs));
    w.characters.get_mut("grist").unwrap().place = "ashford".into();
    noticed(&mut w, &c, &fid, &["grist".to_string()], &Bag::new(), 50, &[], &mut log);
    assert_eq!(w.characters["grist"].caught, w.tick, "caught and named, as at peace");
    assert!(!woken_to_arms(&w, &w.characters["grist"], &fid));
}

// Session 1463: no raid in 20 sessions, none at war, a mask offered 232 times and worn once, and
// the steal-in shown only once it was on; a mask carried opens it, and is put on as they set out.
#[test]
fn a_mask_carried_opens_the_steal_in_and_goes_on_as_they_set_out() {
    let (mut w, c) = world();
    let mut log = Log::default();
    for f in w.factions.values_mut() {
        f.hostile.clear();
    }
    let road = w.roads_from("ashford")[0].clone();
    let g = w.characters.get_mut("grist").unwrap();
    (g.place, g.activity, g.stole, g.guise) = (road, None, 0, None);
    g.inventory.insert("mummers_mask".into(), 1);
    assert!(steal_in_targets(&w, &c, &w.characters["grist"]).iter().any(|t| t.0 == "ashford"));
    begin(&mut w, &c, "grist", Action::Raid { want: Bag::new(), on: "ashford".into() }, "", &mut log).unwrap();
    assert!(w.guise(&w.characters["grist"]).is_some_and(|g| g.faction.is_empty()));
}

// Sessions 1433-1436: 38 masks lay in four peoples' stores and none in a pack, so going masked
// (and the masked raid) was offered to nobody; at home a mask comes from the store.
#[test]
fn a_mask_in_the_store_at_home_can_be_worn() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let f = w.characters["grist"].faction.clone();
    let home = w.factions[&f].home.clone();
    let g = w.characters.get_mut("grist").unwrap();
    (g.place, g.activity) = (home, None);
    g.inventory.remove("mummers_mask");
    bag_add(&mut w.factions.get_mut(&f).unwrap().stockpile, "mummers_mask", 2);
    assert!(mask_at_hand(&w, &c, &w.characters["grist"]).is_some_and(|m| m.1 == "store"));
    begin(&mut w, &c, "grist", Action::Disguise { name: "Red Hood".into(), people: String::new() }, "", &mut log).unwrap();
    assert!(w.characters["grist"].guise.is_some());
    assert_eq!(w.factions[&f].stockpile.get("mummers_mask"), Some(&1));
    assert_eq!(w.characters["grist"].inventory.get("mummers_mask"), Some(&1));
}

// Session 1721: the Brotherhood's last mask lay on Seraphine's stall at home, unseen by any steal-in.
#[test]
fn a_mask_on_ones_own_stall_here_can_be_worn() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let g = w.characters.get_mut("grist").unwrap();
    g.activity = None;
    g.inventory.remove("mummers_mask");
    let place = g.place.clone();
    w.stalls.insert("grist".into(), crate::state::Stall { place, goods: [("mummers_mask".to_string(), 1)].into(), ..Default::default() });
    begin(&mut w, &c, "grist", Action::Disguise { name: "Red Hood".into(), people: String::new() }, "", &mut log).unwrap();
    assert!(w.stalls["grist"].goods.get("mummers_mask").is_none_or(|n| *n == 0));
    assert_eq!(w.characters["grist"].inventory.get("mummers_mask"), Some(&1));
}

// Session 1358: a raid passes the asleep by, but every count told them in, so the Brotherhood's
// night weighed the Pact's store at 2146 while it stood 1520 at its gate; a count keeps their share.
#[test]
fn a_count_tells_what_the_store_stands_with_all_asleep() {
    let (mut w, c) = world();
    w.creatures.clear();
    w.characters.get_mut("grist").unwrap().place = "ashford".into();
    let fid = w.factions.iter().find(|(_, f)| f.home == "ashford").map(|(k, _)| k.clone()).unwrap();
    for m in w.characters.values_mut().filter(|m| m.faction == fid) {
        (m.place, m.alive, m.activity) = ("ashford".into(), true, None);
    }
    let g = guard_of(&w, &c, &fid);
    assert!(g.folk > 0 && g.defense == raid_sides(&w, &c, &w.characters["grist"], "ashford").unwrap().2);
    for m in w.characters.values_mut().filter(|m| m.faction == fid) {
        m.asleep = true;
    }
    assert_eq!(raid_sides(&w, &c, &w.characters["grist"], "ashford").unwrap().2, g.defense - g.folk);
    // Session 1364: minions raiding counted every folk, asleep or not, and none ever raided.
    assert_eq!(minion_raid_defense(&w, &c, &fid, "ashford"), g.defense - g.folk);
}

// Session 2206: raiding minions come by night struck each as it landed, before the rest had, and
// fell alone: every minion raid in 40 sessions failed. They lie up the hour they arrive.
#[test]
fn raiders_arriving_by_night_strike_together() {
    let (mut w, c) = world();
    w.creatures.clear();
    w.tick = w.tick / 24 * 24 + 23;
    let fid = w.factions.iter().find(|(_, f)| f.home == "ashford").map(|(k, _)| k.clone()).unwrap();
    let foe = w.factions.keys().find(|k| **k != fid).unwrap().clone();
    for id in [1, 2] {
        let m = Creature { order: Order::Raid { place: "ashford".into() }, heading: Some("ashford".into()), ..Creature::new(id, "man_at_arms", Some(&foe), "crossroads") };
        w.creatures.push(m);
    }
    let mut log = Log::default();
    crate::creatures::step(&mut w, &c, &mut log);
    assert!(log.events.iter().all(|e| e.kind != "raid") && w.creatures.iter().filter(|m| m.place == "ashford").count() == 2);
}

// Rule: at a people's home its allies' folk there stand against a raid, war or none (the user,
// Nov 16 2026: in peace an alliance meant nothing).
#[test]
fn allies_stand_at_a_raided_home() {
    let (mut w, c) = world();
    w.creatures.clear();
    w.characters.get_mut("grist").unwrap().place = "ashford".into();
    let (fid, x) = ("ashford".to_string(), "wardens".to_string());
    let mut third = w.factions[&fid].clone();
    (third.hostile, third.proposals, third.allies, third.home) = (vec![], vec![], vec![], "fields".into());
    w.factions.insert(x.clone(), third);
    w.characters.get_mut("brann").unwrap().faction = x.clone();
    let alone = raid_sides(&w, &c, &w.characters["grist"], "ashford").unwrap();
    w.ally(&fid, &x, true, false);
    let allied = raid_sides(&w, &c, &w.characters["grist"], "ashford").unwrap();
    assert!(!alone.4.contains(&"brann".to_string()) && allied.4.contains(&"brann".to_string()) && allied.2 > alone.2);
}

// Rule: a won raid's treasury share goes into every raider's own purse, not the leader's alone
// (the Pact joined no band while the leader took all, session 1253).
#[test]
fn each_raider_pockets_a_share() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let fid = w.factions.iter().find(|(_, f)| f.home == "ashford").map(|(k, _)| k.clone()).unwrap();
    for m in w.characters.values_mut().filter(|m| m.faction == fid) {
        m.place = "fields".into();
    }
    w.creatures.clear();
    let mine = w.characters["grist"].faction.clone();
    let other = w.characters.keys().find(|k| *k != "grist").unwrap().clone();
    for id in ["grist", other.as_str()] {
        let m = w.characters.get_mut(id).unwrap();
        (m.place, m.faction, m.coins, m.asleep) = ("ashford".into(), mine.clone(), 0, false);
    }
    for _ in 0..200 {
        w.factions.get_mut(&fid).unwrap().treasury = 2000;
        for id in ["grist", other.as_str()] {
            let m = w.characters.get_mut(id).unwrap();
            (m.stole, m.health, m.coins) = (0, 100.0, 0);
        }
        w.tick += 1000;
        let _ = raid(&mut w, &c, "grist", &Bag::new(), &mut log);
        if w.factions[&fid].treasury < 2000 {
            break;
        }
    }
    assert_eq!(w.factions[&fid].treasury, 1800, "no raid was won");
    assert_eq!((w.characters["grist"].coins, w.characters[&other].coins), (100, 100));
    // Rule (the user, Nov 15 2026): a won raid takes a tenth in all, and costs each raider health.
    assert!(w.characters["grist"].health <= 95.0 && w.characters[&other].health <= 95.0);
    assert!(raid_toll(500, 50, 0, 5, true) < raid_toll(100, 90, 0, 5, true) && raid_toll(500, 50, 100, 2, true) >= 55);
}

// Rule: wild beasts wound but never kill, so people can always flee.
#[test]
fn beasts_never_kill() {
    let (mut w, c) = world();
    let mut log = Log::default();
    for _ in 0..50 {
        let id = w.new_id();
        w.creatures.push(Creature::new(id, "wight", None, "ashford"));
        w.characters.get_mut("edda").unwrap().health = 12.0;
        crate::creatures::fight_wild(&mut w, &c, id, "edda", true, &mut log);
        assert!(w.characters["edda"].alive);
    }
}

// Rule: a wyrm at a settlement takes from the fattest purse there when it is worth more than any store.
#[test]
fn wyrm_robs_fattest_purse() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.creatures.clear();
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.place, edda.coins) = ("ashford".into(), 100_000);
    w.creatures.push(Creature::new(999, "wyrm", None, "ashford"));
    crate::creatures::step(&mut w, &c, &mut log);
    assert_eq!(w.characters["edda"].coins, 100_000 - 100);
}

// Bug: the Brotherhood's aim "Alban will establish..." named Will the Farmer, and all seven
// were offered a band against him (session 1215): a plain lowercase word names no one.
#[test]
fn a_common_word_names_no_foe() {
    let (mut w, c) = world();
    let fid = w.characters["edda"].faction.clone();
    let foe = w.characters.values().find(|o| o.faction != fid && o.name.split_whitespace().next().is_some_and(|n| n.len() >= 4)).unwrap();
    let (of, first) = (foe.faction.clone(), foe.name.split_whitespace().next().unwrap().to_string());
    w.factions.get_mut(&fid).unwrap().hostile.push(of);
    let say = |w: &mut World, s: String| w.characters.get_mut("edda").unwrap().mind.plan = s;
    say(&mut w, format!("we {} go home", first.to_lowercase()));
    assert!(named_foes(&w, &c, &w.characters["edda"]).is_empty());
    say(&mut w, format!("we go after {first}"));
    assert_eq!(named_foes(&w, &c, &w.characters["edda"]).len(), 1);
}

// Bug: each raider at a settlement raided for itself and only the first moved on, so two
// highwaymen broke into Smugglers' Stair twice an hour all evening (w1, session 198).
#[test]
fn a_raiding_band_raids_once_and_moves_on() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.creatures.clear();
    for id in 990..996 {
        w.creatures.push(Creature::new(id, "highwayman", None, "ashford"));
    }
    for _ in 0..3 {
        crate::creatures::step(&mut w, &c, &mut log);
        w.tick += 1;
    }
    assert_eq!(log.events.iter().filter(|e| e.text.starts_with("Raiders")).count(), 1);
}

// Rule: a plunderer that beats someone cuts a quarter of their purse (at most 100) and its killer gets it back.
#[test]
fn highwayman_cuts_purse_for_its_killer() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.creatures.clear();
    let place = "fields".to_string();
    w.characters.get_mut("edda").unwrap().place = place.clone();
    // A lucky win kills it before it robs her: set it loose again. Each win taught her
    // combat until she could not lose, and the loop ate 119 GB and the machine (Oct 17):
    // she starts each try as she was, and a few hundred tries are plenty.
    let edda0 = w.characters["edda"].clone();
    for _ in 0..500 {
        if w.characters["edda"].coins == 900 {
            break;
        }
        if w.creatures.is_empty() {
            w.creatures.push(Creature::new(999, "highwayman", None, &place));
        }
        *w.characters.get_mut("edda").unwrap() = edda0.clone();
        w.characters.get_mut("edda").unwrap().coins = 1000;
        log = Log::default();
        crate::creatures::fight_wild(&mut w, &c, 999, "edda", true, &mut log);
    }
    assert_eq!(w.characters["edda"].coins, 900, "the highwayman never won in 500 fights");
    // Beaten, she lay senseless; she gets up before going after it again.
    *w.characters.get_mut("edda").unwrap() = Character { coins: 900, ..edda0.clone() };
    w.characters.get_mut("edda").unwrap().skills.insert("blades".into(), 1e6);
    w.characters.get_mut("edda").unwrap().inventory.insert("sword".into(), 1);
    crate::creatures::fight_wild(&mut w, &c, 999, "edda", false, &mut log);
    assert_eq!(w.characters["edda"].coins, 1008);
}

// Bug (world wake 1990): the great granary's wheat fell from 1,000 to 250 a level, but the
// Library's five open sites went on asking 6,750 wheat: a site asks no more than it now costs.
#[test]
fn a_site_asks_no_more_than_its_building_now_costs() {
    let (mut w, c) = world();
    let site = Site { id: 901, kind: "palisade".into(), faction: Some("ashford".into()), started_by: "edda".into(), work_done: 0.0, work_needed: 60.0, upgrade: None, owner: None, needed: Bag::from([("plank".into(), 9999)]), materials: 9999, hands: vec![], purse: 0, cost: Bag::new() };
    w.places.get_mut("greenwood").unwrap().sites.push(site);
    w.sync_rules(&crate::content::load_world_def(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content"), &c).unwrap(), &c);
    let s = w.places["greenwood"].sites.iter().find(|s| s.id == 901).unwrap();
    let cost = World::priced(&c, &c.buildings["palisade"], 0, &w.top_paths(&c, "ashford"));
    assert_eq!((s.needed["plank"], s.materials), (cost["plank"], cost.values().sum()));
}

// Bug: a hill giant felled the Stair's level-1 palisade and its upgrade site went on asking
// 480 plank for a wall no longer there; it now builds the wall anew, what was brought counting.
#[test]
fn a_fallen_walls_upgrade_builds_it_anew() {
    let (mut w, c) = world();
    let p = w.places.get_mut("greenwood").unwrap();
    p.buildings.retain(|b| c.buildings[&b.kind].defense == 0);
    p.buildings.push(Building { id: 900, kind: "palisade".into(), level: 1, ..Default::default() });
    p.sites.push(Site { id: 901, kind: "palisade".into(), faction: Some("ashford".into()), started_by: "edda".into(), work_done: 11.0, work_needed: 60.0, upgrade: Some(900), owner: None, needed: Bag::from([("plank".into(), 308)]), materials: 480, hands: vec![], purse: 0, cost: Bag::new() });
    w.batter_wall("greenwood", &c).unwrap();
    let s = &w.places["greenwood"].sites[0];
    assert_eq!((s.upgrade, s.needed["plank"], s.work_needed), (None, 68, 30.0));
}

// Rule: a death leaves blood with the slain's people that the night cannot write away, and it
// ends with a blood price or the doer's death. Corvin trusted Rufus 5 after Rufus slew him (w1, Nov 2 2026).
#[test]
fn a_death_leaves_blood_until_paid_or_avenged() {
    let (mut w, c) = world();
    let mut log = Log::default();
    hurt(&mut w, &c, "edda", 1000.0, "Mordekai", &mut log);
    blood(&mut w, &c, "edda", "mordekai", false, &mut log);
    assert!(owes_blood(&w, "brann", "mordekai").is_some() && owes_blood(&w, "ysolde", "mordekai").is_none());
    // And a feeling toward the slayer (moods, Nov 20 2026): the engine raises it where the death is.
    assert!(w.characters["brann"].mood.as_ref().is_some_and(|m| m.target == "mordekai" && m.strength >= crate::mood::FELT));
    crate::sim::apply_reflection(&mut w, &c, "brann", &json!({"relations": {"mordekai": {"trust": 5}}}));
    assert_eq!(w.characters["brann"].mind.relations["mordekai"].trust, BLOOD_TRUST);
    w.characters.get_mut("mordekai").unwrap().coins = BLOOD_PRICE;
    w.characters.get_mut("mordekai").unwrap().place = w.characters["brann"].place.clone();
    hand_over(&mut w, &c, "mordekai", "brann", &Bag::from([(COINS.to_string(), BLOOD_PRICE)]), &mut log).unwrap();
    assert!(w.characters.values().all(|o| o.grudges.is_empty()));
    blood(&mut w, &c, "aldric", "mordekai", false, &mut log);
    hurt(&mut w, &c, "mordekai", 1000.0, "Wren", &mut log);
    assert!(w.characters.values().all(|o| o.grudges.is_empty()));
}

// Rule: blood held against another people's folk asks their council the wergild and opens their
// store to a feud raid that takes no more than it, and taking it all ends the blood. The Pact
// voted war down four times for Bob and the Brotherhood's council never heard of it (session 1764).
#[test]
fn a_feud_takes_at_most_the_wergild_and_ends_the_blood() {
    let (mut w, c) = world();
    let mut log = Log::default();
    blood(&mut w, &c, "edda", "mordekai", false, &mut log);
    let fid = w.characters["mordekai"].faction.clone();
    lay_wergilds(&mut w, &mut log);
    assert!(w.factions[&fid].proposals.iter().any(|p| matches!(&p.motion, Motion::Wergild { killer, .. } if killer == "mordekai")));
    let g = feud(&w, &w.characters["brann"], &fid).expect("a feud on the killer's people");
    let mut goods = Bag::from([(COINS.to_string(), 900)]);
    let mut share = 400;
    let worth = feud_cap(&mut w, &c, &fid, &g, &mut goods, &mut share, 1);
    assert_eq!((worth, share + goods[COINS]), (BLOOD_PRICE, BLOOD_PRICE));
    let us = w.characters["brann"].faction.clone();
    feud_taken(&mut w, &g, &us, &fid, worth, &mut log);
    assert!(w.characters.values().all(|o| o.grudges.is_empty()));
    lay_wergilds(&mut w, &mut log);
    assert!(!w.factions[&fid].proposals.iter().any(|p| matches!(p.motion, Motion::Wergild { .. })));
}

// Rule: a refused theft claim (a grievance) opens the thief's people's store to the robbed folk's
// raids, war or none, up to what is left of the claim and half again, and taking it all ends the grievance. The
// Brotherhood paid small claims and refused every large one, refusal costing nothing (1855-1859).
#[test]
fn a_grievance_raid_takes_at_most_the_claim_and_ends_it() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let (us, fid) = (w.characters["brann"].faction.clone(), w.characters["mordekai"].faction.clone());
    assert!(feud(&w, &w.characters["brann"], &fid).is_none());
    w.wrongs.push(crate::state::Wrong { from: us.clone(), against: fid.clone(), thief: "mordekai".into(), coins: 300, tick: w.tick, until: w.tick + 100, taken: 0 });
    let g = feud(&w, &w.characters["brann"], &fid).expect("a grievance opens the thief's people's store");
    let mut goods = Bag::from([(COINS.to_string(), 900)]);
    let mut share = 100;
    let worth = feud_cap(&mut w, &c, &fid, &g, &mut goods, &mut share, 1);
    assert_eq!((worth, share + goods[COINS]), (450, 450), "the claim and half again");
    feud_taken(&mut w, &g, &us, &fid, worth, &mut log);
    assert!(w.wrongs.is_empty());
    assert!(feud(&w, &w.characters["brann"], &fid).is_none());
}

// Bug (w1, sessions 1880-1892): a raid under a grievance by dark left a theft trail, and every
// distraint bred a counter-claim against its raiders (Rufus, Alban after the Pact's). Rule: it is
// the law, not a theft: no clue, no claim, booked to its own claim, and it may take 1.5× the claim.
#[test]
fn a_grievance_raid_lays_no_new_claim_against_its_raiders() {
    let (mut w, c) = world();
    let mut log = Log::default();
    for f in w.factions.values_mut() {
        f.hostile.clear();
    }
    let fid = w.factions.iter().find(|(_, f)| f.home == "ashford").unwrap().0.clone();
    let us = w.characters["grist"].faction.clone();
    w.wrongs.push(crate::state::Wrong { from: us.clone(), against: fid.clone(), thief: "x".into(), coins: 400, tick: w.tick, until: w.tick + 100, taken: 0 });
    w.factions.get_mut(&fid).unwrap().treasury = 50_000;
    let mut quiet = false;
    for _ in 0..200 {
        let g = w.characters.get_mut("grist").unwrap();
        (g.place, g.activity, g.stole, g.guise) = ("ashford".into(), None, 0, None);
        if slip_in(&mut w, &c, "grist", &Bag::new(), &mut log) {
            quiet = true;
            break;
        }
    }
    assert!(quiet, "the company slips in unseen at last");
    assert!(!w.clues.iter().any(|k| k.thief == "grist"), "a lawful raid leaves no trail");
    lay_claims(&mut w, &c, &mut log);
    assert!(!w.wrongs.iter().any(|x| x.from == fid), "no counter-claim");
    assert!(w.wrongs.is_empty(), "a full treasury pays the claim and half again: {:?}", w.wrongs);
    assert!(log.events.iter().any(|e| e.kind == "distraint" && e.text.contains("600 of the 600")));
}

// Bug: a wergild asked again after a feud raid asked the whole price; the Brotherhood got 386 by
// raid and then 500 by vote for Corvin (w1, session 1787).
#[test]
fn a_wergild_asks_only_what_the_feud_left() {
    let (mut w, c) = world();
    let mut log = Log::default();
    blood(&mut w, &c, "edda", "mordekai", false, &mut log);
    let fid = w.characters["mordekai"].faction.clone();
    let g = feud(&w, &w.characters["brann"], &fid).unwrap();
    let us = w.characters["brann"].faction.clone();
    feud_taken(&mut w, &g, &us, &fid, 300, &mut log);
    lay_wergilds(&mut w, &mut log);
    assert!(w.factions[&fid].proposals.iter().any(|p| matches!(p.motion, Motion::Wergild { coins, .. } if coins == BLOOD_PRICE - 300)));
}

// Rule: a killed undead's spirit goes home and their people can call it back there for its price.
#[test]
fn an_undead_spirit_can_be_called_back() {
    // Rule: a fallen leader's spirit gets the crown back on the recall (Grist kept Vel after Mordekai rose).
    let (mut w, c) = world();
    let mut log = Log::default();
    w.characters.get_mut("mordekai").unwrap().species = "undead".into();
    assert!(w.characters["mordekai"].leader);
    hurt(&mut w, &c, "mordekai", 1000.0, "Raivo", &mut log);
    assert!(!w.characters["mordekai"].alive && w.characters["mordekai"].spirit);
    assert!(w.characters.values().any(|o| o.alive && o.faction == "vel" && o.leader));
    let home = w.factions["vel"].home.clone();
    w.characters.get_mut("ysolde").unwrap().place = home.clone();
    w.factions.get_mut("vel").unwrap().stockpile = Bag::from([("bones".into(), 100), ("grave_gold".into(), 10)]);
    begin(&mut w, &c, "ysolde", Action::Recall { who: "mordekai".into() }, "", &mut log).unwrap();
    let m = &w.characters["mordekai"];
    assert!(m.alive && !m.spirit && m.place == home);
    assert_eq!(w.factions["vel"].stockpile["bones"], 40);
    assert!(w.characters.values().all(|o| o.faction != "vel" || o.leader == (o.id == "mordekai")));
}

// Rule: an outlaw (OUTLAW coins on their head) may be hunted by a band without a war, and the
// band at the kill shares the price alike (five heads went unhunted at peace, session 1418).
#[test]
fn a_band_hunts_an_outlaw_without_war_and_shares_the_price() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let (lead, mate) = ("edda", "aldric");
    let foe = "brann".to_string();
    w.characters.get_mut(&foe).unwrap().faction = "vel".into();
    for f in w.factions.values_mut() {
        f.hostile.clear();
    }
    w.characters.get_mut(mate).unwrap().faction = w.characters[lead].faction.clone();
    w.bounties.push(crate::state::Bounty { target: foe.clone(), by: lead.into(), coins: OUTLAW - 1 });
    begin(&mut w, &c, lead, Action::Band { target: foe.clone(), join: 0, rally: false, leave: false }, "", &mut log).unwrap_err();
    w.bounties.push(crate::state::Bounty { target: foe.clone(), by: lead.into(), coins: 101 });
    begin(&mut w, &c, lead, Action::Band { target: foe.clone(), join: 0, rally: false, leave: false }, "", &mut log).unwrap();
    let id = w.bands[0].id;
    begin(&mut w, &c, mate, Action::Band { target: String::new(), join: id, rally: false, leave: false }, "", &mut log).unwrap();
    let place = w.characters[lead].place.clone();
    w.characters.get_mut(mate).unwrap().place = place;
    let before = (w.characters[lead].coins, w.characters[mate].coins);
    claim_bounty(&mut w, &foe, lead, &mut log);
    assert_eq!((w.characters[lead].coins - before.0, w.characters[mate].coins - before.1), (300, 300));
}

// Rule: a bounty goes to whoever kills its target in a fight (claimed before the death, which
// would hand it back), and back to its setter when the target dies some other way.
#[test]
fn a_bounty_pays_the_killer_and_comes_back_on_another_death() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.characters.get_mut("edda").unwrap().coins = 500;
    // Not on one's own folk: it only drew the hunter home to be slain for renown (Nov 5 2026).
    assert_eq!(w.characters["edda"].faction, w.characters["brann"].faction);
    begin(&mut w, &c, "edda", Action::Bounty { target: "brann".into(), coins: 300 }, "", &mut log).unwrap_err();
    w.characters.get_mut("brann").unwrap().faction = "vel".into();
    begin(&mut w, &c, "edda", Action::Bounty { target: "brann".into(), coins: 300 }, "", &mut log).unwrap();
    begin(&mut w, &c, "mordekai", Action::Bounty { target: "aldric".into(), coins: 0 }, "", &mut log).unwrap_err();
    assert_eq!((w.characters["edda"].coins, bounty_on(&w, "brann")), (200, 300));
    let before = w.characters["mordekai"].coins;
    claim_bounty(&mut w, "brann", "mordekai", &mut log);
    hurt(&mut w, &c, "brann", 1000.0, "Mordekai", &mut log);
    assert_eq!((w.characters["mordekai"].coins - before, w.characters["edda"].coins), (300, 200));
    w.bounties.push(crate::state::Bounty { target: "aldric".into(), by: "edda".into(), coins: 100 });
    hurt(&mut w, &c, "aldric", 1000.0, "a cave troll", &mut log);
    assert_eq!((w.characters["edda"].coins, w.bounties.len()), (300, 0));
    // A council's bounty is set by the people: it goes back to the treasury, not into a purse.
    let fid = w.characters["edda"].faction.clone();
    let treasury = w.factions[&fid].treasury;
    w.bounties.push(crate::state::Bounty { target: "mordekai".into(), by: fid.clone(), coins: 2000 });
    hurt(&mut w, &c, "mordekai", 1000.0, "a cave troll", &mut log);
    assert_eq!((w.factions[&fid].treasury - treasury, w.characters["edda"].coins), (2000, 300));
}

// Rule: a slain player's character waits at the altar, where anyone's coins add up until the gods
// raise them there (nothing else does); others leave kin, not a spirit.
#[test]
fn a_slain_players_character_waits_at_the_altar_and_coins_raise_them() {
    let (mut w, c) = world();
    let mut log = Log::default();
    hurt(&mut w, &c, "aldric", 1000.0, "a cave troll", &mut log);
    assert!(!w.characters["aldric"].spirit);
    w.characters.get_mut("brann").unwrap().player = true;
    w.characters.get_mut("brann").unwrap().hunger = 100.0;
    hurt(&mut w, &c, "brann", 1000.0, "a cave troll", &mut log);
    assert!(w.at_altar(&w.characters["brann"]));
    let home = w.factions["ashford"].home.clone();
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.place, edda.coins) = (home, 5000);
    assert!(begin(&mut w, &c, "edda", Action::Recall { who: "brann".into() }, "", &mut log).is_err());
    let altar = w.altar.clone();
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.place, edda.coins) = (altar.clone(), 1000);
    begin(&mut w, &c, "edda", Action::Pray { who: "brann".into(), coins: 1000 }, "", &mut log).unwrap();
    assert!(!w.characters["brann"].alive && w.characters["brann"].offered == 1000);
    // Bug (session 1493): a prayer for a spirit whose id a living heir [brann_] extends went to the heir and failed.
    let mut heir = w.characters["edda"].clone();
    heir.id = "brann_".into();
    w.characters.insert("brann_".into(), heir);
    assert!(matches!(normalize(&w, &c, Action::Pray { who: "brann".into(), coins: 1 }), Action::Pray { ref who, .. } if who == "brann"));
    let mordekai = w.characters.get_mut("mordekai").unwrap();
    (mordekai.place, mordekai.coins, mordekai.activity) = (altar.clone(), 3000, None);
    begin(&mut w, &c, "mordekai", Action::Pray { who: "brann".into(), coins: 3000 }, "", &mut log).unwrap();
    let b = &w.characters["brann"];
    assert!(b.alive && b.place == altar && b.offered == 0 && b.hunger == 0.0);
    // And they remember their death, waking to a new day.
    assert!(b.mind.memories.last().is_some_and(|m| m.text.contains("a cave troll") && m.text.contains("lay dead")) && b.mind.plan.is_empty());
    assert_eq!(w.characters["mordekai"].coins, 3000 - (w.altar_price() - 1000));
}

// Rule: one changes sides only at the new people's home with one of them vouching and in sworn words; a defecting
// leader leaves the crown behind and the old people trust the turncoat less.
#[test]
fn a_defector_needs_a_backer_and_leaves_the_crown() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    for o in w.characters.values_mut() {
        (o.place, o.asleep, o.activity) = (home.clone(), false, None);
    }
    assert!(begin(&mut w, &c, "mordekai", Action::Defect { to: "ashford".into(), oath: "yours".into() }, "", &mut log).is_err());
    w.characters.get_mut("edda").unwrap().mind.relations.entry("mordekai".into()).or_default().trust = 3;
    assert!(begin(&mut w, &c, "mordekai", Action::Defect { to: "Ashford Folk".into(), oath: String::new() }, "", &mut log).is_err());
    assert_eq!(w.characters["mordekai"].faction, "vel", "a bare pick of the option changed sides (Rufus, session 893)");
    begin(&mut w, &c, "mordekai", Action::Defect { to: "Ashford Folk".into(), oath: "yours".into() }, "", &mut log).unwrap();
    let m = &w.characters["mordekai"];
    assert!(m.faction == "ashford" && !m.leader);
    assert!(w.characters.values().any(|o| o.faction == "vel" && o.leader));
    assert!(w.characters["grist"].mind.relations["mordekai"].trust <= -5);
}

// Rule: the last of a people may change sides, and the people ends, its store left at its
// home (Sherlock, the last Warden, was refused three times: "nobody to forswear").
#[test]
fn the_last_of_a_people_may_defect() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    let vel_home = w.factions["vel"].home.clone();
    w.characters.retain(|id, o| o.faction != "vel" || id == "mordekai");
    w.factions.get_mut("vel").unwrap().treasury = 77;
    for o in w.characters.values_mut() {
        (o.place, o.asleep, o.activity) = (home.clone(), false, None);
    }
    w.characters.get_mut("edda").unwrap().mind.relations.entry("mordekai".into()).or_default().trust = 3;
    begin(&mut w, &c, "mordekai", Action::Defect { to: "ashford".into(), oath: "yours".into() }, "", &mut log).unwrap();
    assert!(w.characters["mordekai"].faction == "ashford" && !w.factions.contains_key("vel"));
    assert_eq!(w.places[&vel_home].ground.get(COINS), Some(&77));
}

// Rule: a people of the dead alone ends; one whose spirit waits at the altar keeps it (the Grey
// Wardens' eight lay dead with no kin to come, their 7,792 coins in a people of none, Oct 29).
#[test]
fn a_people_of_the_dead_ends() {
    let (mut w, _) = world();
    let vel_home = w.factions["vel"].home.clone();
    w.factions.get_mut("vel").unwrap().treasury = 77;
    let dead: Vec<String> = w.characters.values().filter(|o| o.faction == "vel").map(|o| o.id.clone()).collect();
    for id in &dead {
        w.characters.get_mut(id).unwrap().alive = false;
    }
    w.characters.get_mut(&dead[0]).unwrap().spirit = true;
    w.end_if_none_left("vel");
    assert!(w.factions.contains_key("vel"));
    w.characters.get_mut(&dead[0]).unwrap().spirit = false;
    w.end_if_none_left("vel");
    assert!(!w.factions.contains_key("vel") && w.places[&vel_home].ground.get(COINS) == Some(&77));
}

// Rule: a people none of whose folk lives, one of them wed to a living stranger, goes to the
// spouse's people at once, its waiting spirits too (the Black Library's proposal, Oct 30; Vel
// waited 300 days on Ilyra's spirit with its home, coins and lands, the user, Nov 1 2026).
#[test]
fn a_marriage_inherits_a_people() {
    let (mut w, _) = world();
    let treasury = w.factions["ashford"].treasury;
    w.factions.get_mut("vel").unwrap().treasury = 77;
    let dead: Vec<String> = w.characters.values().filter(|o| o.faction == "vel").map(|o| o.id.clone()).collect();
    for id in &dead {
        w.characters.get_mut(id).unwrap().alive = false;
    }
    w.characters.get_mut(&dead[0]).unwrap().spirit = true;
    w.characters.get_mut(&dead[0]).unwrap().spouse = "edda".into();
    w.end_if_none_left("vel");
    assert!(!w.factions.contains_key("vel") && w.factions["ashford"].treasury == treasury + 77);
    assert!(w.characters[&dead[0]].spirit && w.characters[&dead[0]].faction == "ashford");
}

// Rule: the home of a people none of whose folk lives is taken like other land, and taking it
// ends them, its hoard the taker's (the user, Nov 1 2026: if the Necropolis is taken, it is taken).
#[test]
fn taking_an_empty_peoples_home_ends_them() {
    let (mut w, _) = world();
    w.sights.insert("watch_post".into());
    w.creatures.clear();
    let home = w.factions["vel"].home.clone();
    w.factions.get_mut("vel").unwrap().treasury = 77;
    let treasury = w.factions["ashford"].treasury;
    let dead: Vec<String> = w.characters.values().filter(|o| o.faction == "vel").map(|o| o.id.clone()).collect();
    let p = w.places.get_mut(&home).unwrap();
    (p.owner, p.buildings) = (Some("vel".into()), vec![Building { id: 0, kind: "watch_post".into(), faction: Some("ashford".into()), condition: 100.0, ..Default::default() }]);
    w.war("ashford", "vel");
    for (i, id) in dead.iter().enumerate() {
        (w.characters.get_mut(id).unwrap().alive, w.characters.get_mut(id).unwrap().spirit) = (false, i == 0);
    }
    w.end_if_none_left("vel");
    assert!(w.factions.contains_key("vel"), "a spirit waiting keeps them");
    // Rule (the user, Nov 10 2026): the home falls last: not while its people has other land left.
    w.places.get_mut("quarry").unwrap().owner = Some("vel".into());
    for _ in 0..crate::state::OCCUPY_DAYS {
        assert!(w.occupy().is_empty(), "a home is not taken while its people has other land");
    }
    w.places.get_mut("quarry").unwrap().occupier = Some("ashford".into());
    for _ in 1..crate::state::OCCUPY_DAYS {
        assert!(w.occupy().is_empty());
    }
    assert_eq!(w.occupy(), vec![(home.clone(), "ashford".to_string(), false)]);
    w.conquer("vel", "ashford");
    assert!(!w.factions.contains_key("vel") && w.factions["ashford"].treasury == treasury + 77);
    assert_eq!(w.places[&home].owner.as_deref(), Some("ashford"));
    assert!(!w.characters[&dead[0]].spirit);
}

// Rule (path-ladders §6b, Ossi Nov 30 2026): a home taken while its folk live sends them into exile, not
// out of the game: the taker has its buildings and store, every other people thinks the worse of it,
// the fallen keep a claim an ally may fight for, and their new home is sheltered from harm and capture.
#[test]
fn a_fallen_home_sends_its_folk_into_exile_sheltered_with_a_claim() {
    let (mut w, c) = world();
    w.sights.insert("watch_post".into());
    w.creatures.clear();
    let home = w.factions["vel"].home.clone();
    for f in ["vel", "ashford"] {
        let h = w.factions[f].home.clone();
        w.markets.insert(h, crate::state::Market::default());
    }
    w.factions.insert("third".into(), crate::state::Faction { name: "Third".into(), home: "quarry".into(), ..Default::default() });
    w.markets.insert("quarry".into(), crate::state::Market::default());
    w.factions.get_mut("vel").unwrap().treasury = 77;
    w.factions.get_mut("vel").unwrap().stockpile.insert("stone".into(), 5);
    let p = w.places.get_mut(&home).unwrap();
    (p.owner, p.buildings) = (Some("vel".into()), vec![Building { id: 0, kind: "watch_post".into(), faction: Some("ashford".into()), condition: 100.0, ..Default::default() }, Building { id: 1, kind: "house".into(), faction: Some("vel".into()), condition: 100.0, ..Default::default() }]);
    for o in w.characters.values_mut().filter(|o| o.faction == "vel") {
        o.place = "quarry".into();
    }
    w.war("ashford", "vel");
    let (third, mut taken) = (w.relation("ashford", "third"), vec![]);
    for _ in 0..crate::state::OCCUPY_DAYS {
        taken = w.occupy();
    }
    assert_eq!(taken, vec![(home.clone(), "ashford".to_string(), false)], "a home falls while its folk live");
    w.take_home(&c, "vel", "ashford");
    let v = &w.factions["vel"];
    assert!(v.exiled && v.home != home && v.treasury == 0 && v.stockpile.is_empty() && v.shelter > w.tick, "exiled, sheltered, nothing from nothing");
    assert!(w.places[&home].buildings.iter().all(|b| b.faction.as_deref() == Some("ashford")) && w.factions["ashford"].treasury >= 77);
    assert!(w.relation("ashford", "third") < third, "every people thinks the worse of the taker");
    w.factions.get_mut("third").unwrap().allies.push("vel".into());
    assert_eq!(w.claimed("third", "ashford"), vec![(home.clone(), "vel".to_string())], "an ally may fight for the fallen's claim");
    // Its new home is not taken in its shelter.
    let refuge = w.factions["vel"].home.clone();
    w.places.get_mut(&refuge).unwrap().owner = Some("vel".into());
    for o in w.characters.values_mut().filter(|o| o.faction == "vel") {
        o.place = "quarry".into();
    }
    w.places.get_mut(&refuge).unwrap().buildings.push(Building { id: 9, kind: "watch_post".into(), faction: Some("ashford".into()), condition: 100.0, ..Default::default() });
    for _ in 0..crate::state::OCCUPY_DAYS * 2 {
        assert!(w.occupy().is_empty(), "a sheltered home is not taken");
    }
}

// Rule (path-ladders §3, Ossi Nov 30 2026: court never forces another people): a guarantee needs a hall
// of guarantees and binds only its guarantor, who is at war with whoever makes war on the guaranteed;
// a shadow council's lure lets one come over with no one vouching.
#[test]
fn a_guarantee_binds_its_guarantor_and_a_lure_needs_no_voucher() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    w.factions.insert("third".into(), crate::state::Faction { name: "Third".into(), home: "quarry".into(), ..Default::default() });
    assert!(crate::war::court(&mut w, &c, "third", "vel=guarantee", &mut log).is_err(), "no hall, no guarantee");
    w.places.get_mut("quarry").unwrap().buildings.push(Building { id: 77, kind: "hall_of_guarantees".into(), faction: Some("third".into()), condition: 100.0, level: 1, ..Default::default() });
    crate::war::court(&mut w, &c, "third", "vel=guarantee", &mut log).unwrap();
    assert!(crate::war::court(&mut w, &c, "third", "ashford=guarantee", &mut log).is_err(), "one people a level");
    w.war("ashford", "vel");
    crate::war::guarantors(&mut w, "ashford", "vel", &mut log);
    assert!(w.is_hostile("third", "ashford") && !w.is_hostile("third", "vel"));
    // A lure: one of Vel at Ashford's home may forswear with no one vouching.
    let v = w.characters.values().find(|o| o.faction == "vel" && o.alive).unwrap().id.clone();
    w.characters.get_mut(&v).unwrap().place = home.clone();
    for o in w.characters.values_mut().filter(|o| o.faction == "ashford") {
        o.mind.relations.clear();
    }
    assert!(defect(&mut w, &v, "ashford", "yours", &mut log).is_err());
    w.characters.get_mut(&v).unwrap().lured = Some(("ashford".into(), w.tick + 24));
    defect(&mut w, &v, "ashford", "yours", &mut log).unwrap();
    assert_eq!(w.characters[&v].faction, "ashford");
}

// Rule: a loan taken hands the lender's coins over now and makes the borrower the debtor
// (the Brotherhood's bank proposal, session 1203); swapped sides would make the lender owe.
#[test]
fn a_loan_makes_the_borrower_owe() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let place = w.characters["edda"].place.clone();
    let brann = w.characters.get_mut("brann").unwrap();
    (brann.place, brann.activity, brann.asleep, brann.coins) = (place, None, false, 0);
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.activity, edda.coins) = (None, 200);
    let lend = normalize(&w, &c, Action::Lend { to: "brann".into(), coins: 100, back: 122, hours: 0 });
    // Rule: kin hold no debts (session 1966); a loan is to another people.
    assert!(begin(&mut w, &c, "edda", lend.clone(), "", &mut log).unwrap_err().contains("kin"));
    w.characters.get_mut("brann").unwrap().faction = "vel".into();
    begin(&mut w, &c, "edda", lend, "", &mut log).unwrap();
    let o = w.offers.pop().unwrap();
    settle(&mut w, &c, &o, &mut log).unwrap();
    assert_eq!((w.characters["edda"].coins, w.characters["brann"].coins), (100, 100));
    let k = w.contracts.last().unwrap();
    assert_eq!((k.debtor.as_str(), k.creditor.as_str(), k.owed[COINS], k.due), ("brann", "edda", 122, w.tick + 72));
}

// Rule: a plea (nothing, or {"coins": 0}, given) is no offer: 6 of 448 were taken (sessions 338-348).
#[test]
fn a_plea_is_no_offer() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let place = w.characters["edda"].place.clone();
    let brann = w.characters.get_mut("brann").unwrap();
    (brann.place, brann.activity, brann.asleep) = (place, None, false);
    brann.inventory.insert("flour".into(), 3);
    brann.faction = "vel".into();
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.activity, edda.coins) = (None, 0);
    let plea = Action::Offer { to: "brann".into(), give: Bag::from([("coins".into(), 0)]), want: Bag::from([("flour".into(), 1)]), pay_later_hours: 24 };
    let plea = normalize(&w, &c, plea);
    assert!(begin(&mut w, &c, "edda", plea, "", &mut log).unwrap_err().contains("plea"));
    assert!(w.offers.is_empty());
    // Rule: a plea for goods from a full purse offers their worth in coins (Tilda, session 405).
    w.characters.get_mut("edda").unwrap().coins = 50;
    let plea = Action::Offer { to: "brann".into(), give: Bag::new(), want: Bag::from([("flour".into(), 1)]), pay_later_hours: 24 };
    begin(&mut w, &c, "edda", plea, "", &mut log).unwrap();
    assert_eq!(w.offers[0].give[COINS], c.items["flour"].value.max(1));
    w.offers.clear();
    w.characters.get_mut("edda").unwrap().activity = None;
    // Rule: one turned down asks the same person again only after REFUSED_HOURS (Hester, session 345).
    let tick = w.tick;
    w.characters.get_mut("edda").unwrap().mind.turned_down.insert("brann".into(), tick);
    w.characters.get_mut("edda").unwrap().coins = 50;
    let again = Action::Offer { to: "brann".into(), give: Bag::from([("coins".into(), 2)]), want: Bag::from([("flour".into(), 1)]), pay_later_hours: 24 };
    assert!(begin(&mut w, &c, "edda", again, "", &mut log).unwrap_err().contains("turned down"));
    // Rule: a trade paid at once is an offer, settled hand to hand with no debt: refused
    // outright, no offer was made in w1's last 20 sessions while stores overflowed.
    w.characters.get_mut("edda").unwrap().mind.turned_down.clear();
    w.characters.get_mut("edda").unwrap().activity = None;
    let now = Action::Offer { to: "brann".into(), give: Bag::from([("coins".into(), 5)]), want: Bag::from([("flour".into(), 2)]), pay_later_hours: 0 };
    begin(&mut w, &c, "edda", now, "", &mut log).unwrap();
    let o = w.offers.pop().unwrap();
    settle(&mut w, &c, &o, &mut log).unwrap();
    assert_eq!((w.characters["edda"].coins, w.characters["brann"].inventory["flour"]), (45, 1));
    assert!(w.contracts.is_empty());
}

// Rule: wares cried from a pack are bought at once, the coins to the seller, without asking them
// (four offers in five were turned down, each a model's answer, sessions 469-473).
#[test]
fn cried_wares_sell_from_the_pack() {
    let (mut w, c) = world();
    for f in w.factions.values_mut() {
        f.tax = 0;
    }
    let mut log = Log::default();
    let place = w.characters["edda"].place.clone();
    let brann = w.characters.get_mut("brann").unwrap();
    (brann.place, brann.activity, brann.asleep, brann.coins) = (place, None, false, 0);
    brann.inventory.insert("flour".into(), 3);
    begin(&mut w, &c, "brann", Action::Hawk { prices: Bag::from([("flour".into(), 4)]) }, "", &mut log).unwrap();
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.activity, edda.coins) = (None, 20);
    edda.inventory.remove("flour");
    // Bug: Mikey named the price beside the maul ({"coins":10,...}) and the buy failed (session 2548).
    begin(&mut w, &c, "edda", Action::Buy { items: Bag::from([("flour".into(), 5), ("coins".into(), 20)]), from: "brann".into() }, "", &mut log).unwrap();
    assert_eq!((w.characters["edda"].inventory["flour"], w.characters["edda"].coins, w.characters["brann"].coins), (3, 8, 12));
    assert!(!w.characters["brann"].inventory.contains_key("flour"));
}

// Bug: Fuocanti asked to buy the honeycomb in Aki's pack three times, told he did not cry it (session 2424).
#[test]
fn buying_what_another_carries_uncried_is_an_offer() {
    let (mut w, c) = world();
    let place = w.characters["edda"].place.clone();
    let brann = w.characters.get_mut("brann").unwrap();
    (brann.place, brann.activity, brann.asleep) = (place, None, false);
    brann.inventory.insert("flour".into(), 3);
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.activity, edda.coins) = (None, 100);
    begin(&mut w, &c, "edda", Action::Buy { items: Bag::from([("flour".into(), 5)]), from: "brann".into() }, "", &mut Log::default()).unwrap();
    assert_eq!((w.offers[0].want["flour"], w.offers[0].give.contains_key("coins"), w.characters["edda"].coins), (3, true, 100));
}

// Bug: Beard cried the coffers in his chest from an empty pack, told he carried none (session 1122).
#[test]
fn a_cry_takes_up_wares_from_ones_chest_here() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions[&w.characters["brann"].faction].home.clone();
    let brann = w.characters.get_mut("brann").unwrap();
    (brann.place, brann.activity, brann.asleep) = (home, None, false);
    brann.inventory.remove("flour");
    brann.chest.insert("flour".into(), 3);
    begin(&mut w, &c, "brann", Action::Hawk { prices: Bag::from([("flour".into(), 4)]) }, "", &mut log).unwrap();
    assert_eq!((w.characters["brann"].inventory.get("flour"), w.characters["brann"].chest.get("flour")), (Some(&3), None));
}

// Bug: a bill of 50 counted in the purse but paid nothing of a 3c cost, so real coin paid and
// Vaelith's empty purse wrapped to 4294967287 (session 1410).
#[test]
fn a_bill_pays_a_small_cost_whole_when_the_purse_is_empty() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let place = w.characters["edda"].place.clone();
    let brann = w.characters.get_mut("brann").unwrap();
    (brann.place, brann.activity, brann.asleep, brann.coins) = (place, None, false, 0);
    brann.inventory.insert("flour".into(), 3);
    begin(&mut w, &c, "brann", Action::Hawk { prices: Bag::from([("flour".into(), 4)]) }, "", &mut log).unwrap();
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.activity, edda.coins) = (None, 0);
    edda.inventory.insert("bill_of_exchange".into(), 1);
    begin(&mut w, &c, "edda", Action::Buy { items: Bag::from([("flour".into(), 1)]), from: "brann".into() }, "", &mut log).unwrap();
    assert_eq!((w.characters["edda"].coins, w.characters["brann"].inventory["bill_of_exchange"]), (0, 1));
}

// Bug: a hawk's 0 beside a price was dropped as padding, so the ware stayed cried and the try
// failed as "cried already" (13 times, session 501).
#[test]
fn a_hawk_price_of_zero_takes_a_ware_off_beside_others() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let brann = w.characters.get_mut("brann").unwrap();
    (brann.activity, brann.asleep) = (None, false);
    brann.inventory.extend([("flour".into(), 3), ("wood".into(), 3)]);
    brann.wares = Bag::from([("flour".into(), 4), ("wood".into(), 2)]);
    let a = normalize(&w, &c, Action::Hawk { prices: Bag::from([("flour".into(), 0), ("wood".into(), 2)]) });
    begin(&mut w, &c, "brann", a, "", &mut log).unwrap();
    assert_eq!(w.characters["brann"].wares, Bag::from([("wood".into(), 2)]));
}

// Bug: Corvin bought the 26 planks Roadman George hauled 14h for Alban's order out of his pack (session 912).
#[test]
fn a_pack_does_not_cry_what_an_order_of_ones_people_wants() {
    let (mut w, _) = world();
    let brann = w.characters.get_mut("brann").unwrap();
    brann.inventory.insert("wood".into(), 5);
    brann.wares = Bag::from([("wood".into(), 2)]);
    let (place, faction) = (brann.place.clone(), brann.faction.clone());
    w.orders.push(WorkOrder { id: 1, by: "someone".into(), maker: faction, place, item: "wood".into(), count: 3, pay: 30, tick: 0, ready: false, due: 0, store: String::new(), patron: false, goods: Bag::new(), worth: 0 });
    assert_eq!(tray(&w, &w.characters["brann"]).goods, Bag::from([("wood".into(), 2)]));
}

// Bug: Raivo bought the greataxe the Pact's armoury lent Ted out of Ted's pack for 30 coins (chat note 302.1).
#[test]
fn a_pack_does_not_cry_what_the_armoury_lent() {
    let (mut w, _) = world();
    let brann = w.characters.get_mut("brann").unwrap();
    brann.inventory.insert("wood".into(), 3);
    brann.lent.insert("wood".into(), 2);
    brann.wares = Bag::from([("wood".into(), 2)]);
    assert_eq!(tray(&w, &w.characters["brann"]).goods, Bag::from([("wood".into(), 1)]));
}

// Bug: Bob, Corvin and Velora cried what stood on their stalls where they stood, and failed
// 11 times (session 672): the cry reprices the stall.
#[test]
fn crying_a_ware_on_ones_stall_here_reprices_it() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let brann = w.characters.get_mut("brann").unwrap();
    (brann.activity, brann.asleep) = (None, false);
    brann.inventory.remove("bread");
    let place = brann.place.clone();
    w.stalls.insert("brann".into(), Stall { place, name: "Brann's".into(), goods: Bag::from([("bread".into(), 5)]), prices: Bag::from([("bread".into(), 9)]), till: 0 });
    begin(&mut w, &c, "brann", Action::Hawk { prices: Bag::from([("bread".into(), 4)]) }, "", &mut log).unwrap();
    assert_eq!(w.stalls["brann"].prices["bread"], 4);
}

// Bug: flax, worth 1, cried at 70c on seven stalls became its "going price", and the day told
// every holder to ask as much (session 1395).
#[test]
fn a_cry_far_past_worth_is_no_going_price() {
    let (mut w, c) = world();
    let place = w.characters["brann"].place.clone();
    for (i, p) in [70, 70, 2].into_iter().enumerate() {
        w.stalls.insert(format!("s{i}"), Stall { place: place.clone(), name: "s".into(), goods: Bag::from([("flax".into(), 5)]), prices: Bag::from([("flax".into(), p)]), till: 0 });
    }
    assert_eq!(going_price(&w, &c, "flax"), 2);
}

// Bug: Alban cried the wyrm scale in his people's store from an empty pack 4 times (session 1344).
#[test]
fn a_cry_at_home_takes_up_the_stores_goods() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.activity, e.asleep) = (home, None, false);
    e.inventory.remove("plank");
    e.chest.remove("plank");
    bag_add(&mut w.factions.get_mut("ashford").unwrap().stockpile, "plank", 5);
    begin(&mut w, &c, "edda", Action::Hawk { prices: Bag::from([("plank".into(), 4)]) }, "", &mut log).unwrap();
    assert!(w.characters["edda"].inventory.get("plank").is_some_and(|n| *n > 0));
    assert!(log.events.iter().any(|e| e.kind == "withdraw"));
}

// Bug: Adanneon asked Velora for a harp off her stall and a songbook from her pack, both listed
// "from velora", and was told 3 times her stall had no songbook (session 1062).
#[test]
fn one_buy_takes_from_a_sellers_stall_and_pack_both() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let brann = w.characters.get_mut("brann").unwrap();
    (brann.activity, brann.asleep) = (None, false);
    brann.inventory.insert("flour".into(), 3);
    brann.wares = Bag::from([("flour".into(), 4)]);
    let place = brann.place.clone();
    w.stalls.insert("brann".into(), Stall { place: place.clone(), name: "Brann's".into(), goods: Bag::from([("bread".into(), 5)]), prices: Bag::from([("bread".into(), 9)]), till: 0 });
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.activity, edda.asleep, edda.place, edda.coins) = (None, false, place, 100);
    edda.inventory.remove("bread");
    edda.inventory.remove("flour");
    let buy = Action::Buy { items: Bag::from([("bread".into(), 1), ("flour".into(), 1)]), from: "brann".into() };
    begin(&mut w, &c, "edda", buy, "", &mut log).unwrap();
    let edda = &w.characters["edda"];
    assert_eq!((edda.inventory.get("bread"), edda.inventory.get("flour"), edda.coins), (Some(&1), Some(&1), 87));
}

// Bug: Severine cried her arms at 1c and took them off at 0 by turns, 16 times (session 582).
#[test]
fn a_ware_just_cried_is_not_taken_off_at_once() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let brann = w.characters.get_mut("brann").unwrap();
    (brann.activity, brann.asleep) = (None, false);
    brann.inventory.insert("flour".into(), 3);
    begin(&mut w, &c, "brann", Action::Hawk { prices: Bag::from([("flour".into(), 4)]) }, "", &mut log).unwrap();
    w.characters.get_mut("brann").unwrap().activity = None;
    let off = || Action::Hawk { prices: Bag::from([("flour".into(), 0)]) };
    assert!(begin(&mut w, &c, "brann", off(), "", &mut log).is_err());
    w.tick += 6;
    begin(&mut w, &c, "brann", off(), "", &mut log).unwrap();
    assert!(w.characters["brann"].wares.is_empty());
}

// Bug: a buy past one's purse failed whole, 482 times in sessions 1125-1191: it buys what the purse pays.
#[test]
fn a_buy_past_the_purse_buys_what_it_pays_for() {
    let price = |k: &str| if k == "bread" { 9 } else { 5 };
    let ask = Bag::from([("bread".into(), 3), ("wax".into(), 2)]);
    assert_eq!(within_purse(&ask, price, 27), Some(Bag::from([("bread".into(), 1), ("wax".into(), 2)])));
    assert_eq!(within_purse(&ask, price, 6), Some(Bag::from([("wax".into(), 1)])));
    assert_eq!(within_purse(&ask, price, 4), None);
    assert_eq!(within_purse(&ask, price, 37), Some(ask.clone()));
}

// Rule: a 0 beside real amounts is dropped, not a failure; alone it is still named (session 372).
#[test]
fn a_zero_beside_real_amounts_is_dropped() {
    let (_, c) = world();
    let b = norm_bag(&c, &Bag::from([("coins".into(), 0), ("wood".into(), 2)]));
    assert_eq!(b, Bag::from([("wood".into(), 2)]));
    assert_eq!(norm_bag(&c, &Bag::from([("coins".into(), 0)])).len(), 1);
}

// Bug: a count copied into the name, {"2 wood": 2}, was "not a known item" (session 375).
#[test]
fn a_count_in_the_item_name_is_dropped() {
    let (_, c) = world();
    assert_eq!(find_item(&c, "2 wood"), "wood");
    assert_eq!(find_item(&c, "12_coins"), COINS);
}

/// A storehouse goes up only when the store is three-quarters full: site tests that raise
/// one fill it first.
fn fill_store(w: &mut World, c: &Content) {
    let cap = w.stock_capacity("ashford", c);
    w.factions.get_mut("ashford").unwrap().stockpile.insert("wood".into(), cap + 10_000);
}

// Rule: room goes up only when it is wanted: Ashford's two kept 19 storehouses holding 4,402
// of 88,060 (w1, Nov 2 2026).
#[test]
fn a_storehouse_waits_for_a_full_store() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.factions.get_mut("ashford").unwrap().stockpile.clear();
    w.characters.get_mut("edda").unwrap().skills.insert("building".into(), 100.0);
    let err = begin(&mut w, &c, "edda", Action::Build { building: "storehouse".into(), owner: String::new() }, "", &mut log).unwrap_err();
    assert!(err.contains("room enough"), "{err}");
    fill_store(&mut w, &c);
    begin(&mut w, &c, "edda", Action::Build { building: "storehouse".into(), owner: String::new() }, "", &mut log).unwrap();
}

// Rule: a foundation costs nothing, working puts in what the worker carries, and the work
// goes only as far as the materials allow (building must not become carrying goods about).
#[test]
fn foundations_are_free_and_work_follows_materials() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.factions.get_mut("ashford").unwrap().stockpile.clear();
    fill_store(&mut w, &c);
    let edda = w.characters.get_mut("edda").unwrap();
    edda.skills.insert("building".into(), 100.0);
    edda.inventory.clear();
    begin(&mut w, &c, "edda", Action::Build { building: "storehouse".into(), owner: String::new() }, "", &mut log).unwrap();
    let site = w.places["ashford"].sites[0].id;
    assert_eq!(w.places["ashford"].sites[0].needed, c.buildings["storehouse"].cost);
    w.characters.get_mut("edda").unwrap().activity = None;
    assert!(begin(&mut w, &c, "edda", Action::Work { site, hours: 6 }, "", &mut log).is_err());
    w.characters.get_mut("edda").unwrap().inventory.extend([("plank".to_string(), 60), ("stone".to_string(), 20)]);
    begin(&mut w, &c, "edda", Action::Work { site, hours: 6 }, "", &mut log).unwrap();
    w.places.get_mut("ashford").unwrap().sites[0].work_done = 0.0;
    w.tick += 99;
    complete(&mut w, &c, "edda", &mut log);
    let s = &w.places["ashford"].sites[0];
    assert!(s.work_done <= s.work_needed / 2.0 + 0.01 && !w.places["ashford"].buildings.iter().any(|b| b.id == site));
}

// Bug seen in session 246: work on Mordekai's own ossuary was offered the House's stored
// ashlar, which only a common building takes, and nine works failed.
#[test]
fn work_on_ones_own_building_is_not_offered_the_stores() {
    let (mut w, c) = world();
    let mut log = Log::default();
    fill_store(&mut w, &c);
    let edda = w.characters.get_mut("edda").unwrap();
    edda.skills.insert("building".into(), 100.0);
    edda.inventory.clear();
    begin(&mut w, &c, "edda", Action::Build { building: "storehouse".into(), owner: "edda".into() }, "", &mut log).unwrap();
    w.characters.get_mut("edda").unwrap().activity = None;
    w.factions.get_mut("ashford").unwrap().stockpile.extend([("plank".to_string(), 999), ("stone".to_string(), 999)]);
    // Session 465: with no work left that its materials allow, the stores' share is offered as a withdraw, not as work.
    let all = choices(&w, &c, "edda");
    assert!(!all.iter().any(|o| o.label.starts_with("work on")));
    let take = all.into_iter().find(|o| o.label.contains("for the storehouse")).unwrap();
    assert!(take.template["verb"] == "withdraw" && take.template["items"]["plank"].as_u64() > Some(0), "{}", take.label);
}

// Rule (great works, the user, Nov 17 2026): each level of a great work counts its `ranks` on its
// path, and its renown again, so the late sink of stone and planks keeps paying as it rises.
#[test]
fn a_great_work_counts_its_ranks_and_renown_each_level() {
    let (mut w, c) = world();
    let before = w.renown("ashford", &c);
    let d = &c.buildings["great_foundry"];
    w.places.get_mut("ashford").unwrap().buildings.push(Building { id: 989, kind: "great_foundry".into(), faction: Some("ashford".into()), level: 2, ..Default::default() });
    assert_eq!(w.path_rank(&c, "ashford", "forge"), 2 * d.ranks);
    assert_eq!(w.renown("ashford", &c), before + 2 * d.renown);
}

// Rule (paths, the user, Nov 16 2026): a path's hall rises past MAX_LEVEL without end, the rank
// counts each kind's highest level (not every shrine), and a recipe waits for its rank.
#[test]
fn a_path_hall_rises_on_and_its_rank_opens_recipes() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let p = w.places.get_mut("ashford").unwrap();
    p.buildings.push(Building { id: 990, kind: "smiths_guild".into(), faction: Some("ashford".into()), level: MAX_LEVEL, ..Default::default() });
    p.buildings.push(Building { id: 991, kind: "forge".into(), faction: Some("ashford".into()), level: 1, ..Default::default() });
    assert_eq!(w.path_rank(&c, "ashford", "forge"), MAX_LEVEL + 1);
    let need = c.recipes["crucible_steel"].path_rank;
    assert!(path_short(&w, &c, "ashford", Some("forge"), need).is_some());
    w.places.get_mut("ashford").unwrap().buildings.push(Building { id: 992, kind: "forge".into(), faction: Some("ashford".into()), level: 2, ..Default::default() });
    assert_eq!(w.path_rank(&c, "ashford", "forge"), MAX_LEVEL + 2);
    assert!(path_short(&w, &c, "ashford", Some("forge"), need).is_none());
    let edda = w.characters.get_mut("edda").unwrap();
    edda.skills.insert("building".into(), 1e9);
    edda.inventory.extend([("plank".to_string(), 999), ("stone".to_string(), 999), ("iron_ingot".to_string(), 99), ("tools".to_string(), 9)]);
    begin(&mut w, &c, "edda", Action::Upgrade { building: 990 }, "", &mut log).unwrap();
}

// Bug (w1, session 2204): the Pact stood 8 Great Foundry upgrades at Bloodbriar at once, each laid
// beside a stalled one; a second copy's raising joins the one already rising there instead.
#[test]
fn one_upgrade_of_a_kind_rises_at_a_time() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let p = w.places.get_mut("ashford").unwrap();
    p.buildings.push(Building { id: 993, kind: "forge".into(), faction: Some("ashford".into()), level: 1, ..Default::default() });
    p.buildings.push(Building { id: 994, kind: "forge".into(), faction: Some("ashford".into()), level: 1, ..Default::default() });
    w.characters.get_mut("edda").unwrap().skills.insert("building".into(), 1e9);
    begin(&mut w, &c, "edda", Action::Upgrade { building: 993 }, "", &mut log).unwrap();
    let _ = begin(&mut w, &c, "edda", Action::Upgrade { building: 994 }, "", &mut log);
    assert_eq!(w.places["ashford"].sites.iter().filter(|s| s.kind == "forge").count(), 1);
}

// Bug (w1, session 1572): the Brotherhood raised a quarter's third level at the Stair with 37 plots
// free, 5,445 stone short and 9,600 coins in its purse; room-only works are not raised where room
// stands, and such a site gives back its purse and goods.
#[test]
fn no_quarter_rises_where_plots_stand_free() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let p = w.places.get_mut("ashford").unwrap();
    p.plots = 40;
    p.buildings.push(Building { id: 997, kind: "quarter".into(), faction: Some("ashford".into()), level: 2, ..Default::default() });
    let edda = w.characters.get_mut("edda").unwrap();
    edda.skills.insert("building".into(), 100.0);
    assert!(begin(&mut w, &c, "edda", Action::Upgrade { building: 997 }, "", &mut log).unwrap_err().contains("room enough"));
    let mut needed = World::upgrade_cost(&c, &c.buildings["quarter"], 2);
    needed.insert("stone".into(), needed["stone"] - 100);
    w.places.get_mut("ashford").unwrap().sites.push(Site { id: 996, kind: "quarter".into(), faction: Some("ashford".into()), upgrade: Some(997), needed, purse: 500, started_by: "edda".into(), work_done: 0.0, work_needed: 400.0, owner: None, materials: 0, hands: vec![], cost: Bag::new() });
    let gone = needless_sites(&w, &c);
    assert_eq!(gone.len(), 1);
    assert_eq!(gone[0].2.get("stone"), Some(&100));
    // Off its paths a site costs double: one given up gave back today's base cost less what it
    // still wanted, 0 of 80 stone put in (Dec 2 2026). Its cost is kept; an older site's is guessed.
    let cost: Bag = World::upgrade_cost(&c, &c.buildings["quarter"], 2).into_iter().map(|(k, v)| (k, v * 2)).collect();
    let mut needed = cost.clone();
    needed.insert("stone".into(), cost["stone"] - 80);
    let s = &mut w.places.get_mut("ashford").unwrap().sites[0];
    (s.needed, s.cost) = (needed, cost.clone());
    assert_eq!(needless_sites(&w, &c)[0].2, Bag::from([("stone".into(), 80)]));
    let s = &mut w.places.get_mut("ashford").unwrap().sites[0];
    (s.cost, s.materials) = (Bag::new(), cost.values().sum());
    assert_eq!(needless_sites(&w, &c)[0].2, Bag::from([("stone".into(), 80)]));
}

// Bug (w1, session 1523): the Brotherhood moved its seat to Spice Isle, its storehouse stayed at
// the Stair, and its store read 6,914 of 560: every deposit failed. A people's storehouses hold
// its store wherever they stand.
#[test]
fn a_storehouse_left_at_the_old_seat_still_holds_the_store() {
    let (mut w, c) = world();
    let before = w.stock_capacity("ashford", &c);
    let away = w.places.keys().find(|p| *p != "ashford").unwrap().clone();
    w.places.get_mut(&away).unwrap().buildings.push(Building { id: 997, kind: "storehouse".into(), faction: Some("ashford".into()), level: 1, ..Default::default() });
    assert_eq!(w.stock_capacity("ashford", &c), before + 2000);
}

// Bug (w1, session 1473, chat note 271.1): a watch post away from home was raised a level, which
// adds nothing there; at home its walls still count.
#[test]
fn a_watch_post_away_from_home_is_not_raised() {
    let (mut w, c) = world();
    let mut log = Log::default();
    for at in ["ashford", "greenwood"] {
        w.places.get_mut(at).unwrap().buildings.push(Building { id: if at == "ashford" { 998 } else { 999 }, kind: "watch_post".into(), faction: Some("ashford".into()), condition: 100.0, level: 1, ..Default::default() });
    }
    let edda = w.characters.get_mut("edda").unwrap();
    edda.skills.insert("building".into(), 100.0);
    edda.inventory.extend([("plank".to_string(), 999), ("stone".to_string(), 999)]);
    w.characters.get_mut("edda").unwrap().place = "greenwood".into();
    let e = begin(&mut w, &c, "edda", Action::Upgrade { building: 999 }, "", &mut log).unwrap_err();
    assert!(e.contains("only walls"), "{e}");
    w.characters.get_mut("edda").unwrap().place = "ashford".into();
    begin(&mut w, &c, "edda", Action::Upgrade { building: 998 }, "", &mut log).unwrap();
}

// Bug (w1, session 1319): the barracks stood unbuilt 24 sessions, Bloodbriar full beside 17 Pact
// watch posts; it rises over one of them on its plot, and takes only that one.
#[test]
fn a_barracks_rises_over_one_watch_post_at_a_full_home() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let p = w.places.get_mut("ashford").unwrap();
    for (id, kind) in [(997, "well"), (998, "watch_post"), (999, "watch_post")] {
        p.buildings.push(Building { id, kind: kind.into(), faction: Some("ashford".into()), condition: 100.0, level: 1, ..Default::default() });
    }
    let free = w.free_plots("ashford", &c);
    w.places.get_mut("ashford").unwrap().plots -= free as u32;
    assert_eq!(w.free_plots("ashford", &c), 0);
    w.characters.get_mut("edda").unwrap().skills.insert("building".into(), 100.0);
    begin(&mut w, &c, "edda", Action::Build { building: "barracks".into(), owner: String::new() }, "", &mut log).unwrap();
    let site = w.places["ashford"].sites.iter().position(|s| s.kind == "barracks").unwrap();
    let s = &mut w.places.get_mut("ashford").unwrap().sites[site];
    (s.work_done, s.needed) = (999.0, Default::default());
    let id = s.id;
    w.characters.get_mut("edda").unwrap().activity = None;
    begin(&mut w, &c, "edda", Action::Work { site: id, hours: 1 }, "", &mut log).unwrap();
    complete(&mut w, &c, "edda", &mut log);
    let kinds = |k: &str| w.places["ashford"].buildings.iter().filter(|b| b.kind == k).count();
    assert_eq!((kinds("barracks"), kinds("watch_post")), (1, 1));
    assert_eq!(w.free_plots("ashford", &c), 0);
    // Bug (w1, session 1341): nine barracks at level 1 and no archer ever mustered; a second
    // is refused while the first's next level opens a muster.
    let e = begin(&mut w, &c, "edda", Action::Build { building: "barracks".into(), owner: String::new() }, "", &mut log).unwrap_err();
    assert!(e.contains("upgrade it instead") && e.contains("muster_archer"), "{e}");
}

// Bug (Dec 2 2026): a cathedral finished over a consecrated church was a new building with
// defaults: the church's faith and the 37 coins in its offering box were gone.
#[test]
fn a_cathedral_keeps_its_churchs_faith_and_offering_box() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let p = w.places.get_mut("ashford").unwrap();
    p.buildings.push(Building { id: 998, kind: "church".into(), faction: Some("ashford".into()), faith: "the Lamp".into(), offerings: 37, ..Default::default() });
    p.sites.push(Site { id: 999, kind: "cathedral".into(), faction: Some("ashford".into()), started_by: "edda".into(), work_done: 999.0, work_needed: 1000.0, upgrade: None, owner: None, needed: Bag::new(), materials: 0, hands: vec![], purse: 0, cost: Bag::new() });
    w.characters.get_mut("edda").unwrap().skills.insert("building".into(), 100.0);
    w.characters.get_mut("edda").unwrap().activity = None;
    begin(&mut w, &c, "edda", Action::Work { site: 999, hours: 1 }, "", &mut log).unwrap();
    complete(&mut w, &c, "edda", &mut log);
    let b = w.places["ashford"].buildings.iter().find(|b| b.kind == "cathedral").unwrap();
    assert_eq!((b.faith.as_str(), b.offerings), ("the Lamp", 37));
    assert!(!w.places["ashford"].buildings.iter().any(|b| b.kind == "church"));
}

// Bug (session 918): Alban's watchtower upgrade, waiting on plank and stone, counted as his one
// waiting foundation, so the bathhouse he planned three nights was never offered him.
#[test]
fn a_waiting_upgrade_does_not_hold_back_a_new_foundation() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.factions.get_mut("ashford").unwrap().stockpile.clear();
    fill_store(&mut w, &c);
    w.places.get_mut("ashford").unwrap().buildings.push(Building { id: 998, kind: "storehouse".into(), faction: Some("ashford".into()), ..Default::default() });
    let edda = w.characters.get_mut("edda").unwrap();
    edda.skills.insert("building".into(), 100.0);
    edda.inventory.clear();
    begin(&mut w, &c, "edda", Action::Upgrade { building: 998 }, "", &mut log).unwrap();
    assert!(!w.places["ashford"].sites[0].needed.is_empty());
    // Session 1784: joining an upgrade by upgrading again idled 4h on a site its goods held back.
    w.characters.get_mut("brann").unwrap().inventory.clear();
    let e = begin(&mut w, &c, "brann", Action::Upgrade { building: 998 }, "", &mut log).unwrap_err();
    assert!(e.contains("all the work its materials allow"), "{e}");
    // Sessions 2190-2212: 191 works added nothing, begun beside another who would use up the room
    // the site's goods allowed. One joining is told so; one alone works only as long as it takes.
    let s = &mut w.places.get_mut("ashford").unwrap().sites[0];
    (s.work_needed, s.work_done, s.materials, s.needed) = (4.0, 0.0, 10, [("plank".to_string(), 5)].into());
    let id = s.id;
    w.characters.get_mut("edda").unwrap().activity = None;
    begin(&mut w, &c, "edda", Action::Work { site: id, hours: 6 }, "", &mut log).unwrap();
    let a = w.characters["edda"].activity.as_ref().unwrap();
    assert!(a.ends - a.started < 6, "{}", a.ends - a.started);
    // Session 2240: nine such fails on the Pact's guildhall; one gathers here what it wants instead.
    begin(&mut w, &c, "brann", Action::Work { site: id, hours: 2 }, "", &mut log).unwrap();
    assert!(matches!(&w.characters["brann"].activity.as_ref().unwrap().action, Action::Gather { item, .. } if item == "plank"));
    w.characters.get_mut("edda").unwrap().activity = None;
    begin(&mut w, &c, "edda", Action::Build { building: "storehouse".into(), owner: String::new() }, "", &mut log).unwrap();
}

// Bug (session 204): Liora worked oven #8574 four more nights after Petra
// finished it, since only the finisher heard and not by its number.
#[test]
fn every_hand_hears_its_site_finished() {
    let (mut w, c) = world();
    let mut log = Log::default();
    fill_store(&mut w, &c);
    w.places.get_mut("ashford").unwrap().buildings.push(Building { id: 998, kind: "storehouse".into(), faction: Some("ashford".into()), ..Default::default() });
    for who in ["edda", "brann"] {
        w.characters.get_mut(who).unwrap().skills.insert("building".into(), 100.0);
    }
    w.characters.get_mut("edda").unwrap().inventory.extend([("plank".to_string(), 999), ("stone".to_string(), 999)]);
    begin(&mut w, &c, "edda", Action::Upgrade { building: 998 }, "", &mut log).unwrap();
    let site = w.places["ashford"].sites[0].id;
    begin(&mut w, &c, "brann", Action::Work { site, hours: 1 }, "", &mut log).unwrap();
    w.places.get_mut("ashford").unwrap().sites[0].work_done = 999.0;
    complete(&mut w, &c, "edda", &mut log);
    let e = log.events.last().unwrap();
    assert!(e.kind == "built" && e.actors.contains(&"brann".to_string()) && e.text.contains(&format!("#{site}")));
}

// Rule: building grows with the crew on one site, a hand of another people counting double
// (a flat quarter left five at one site no faster than two, sessions 1671-1681).
#[test]
fn a_crew_on_one_site_builds_faster() {
    let (mut w, c) = world();
    let mut log = Log::default();
    fill_store(&mut w, &c);
    w.places.get_mut("ashford").unwrap().buildings.push(Building { id: 998, kind: "storehouse".into(), faction: Some("ashford".into()), ..Default::default() });
    for who in ["edda", "brann"] {
        w.characters.get_mut(who).unwrap().skills.insert("building".into(), 100.0);
    }
    w.characters.get_mut("edda").unwrap().inventory.extend([("plank".to_string(), 999), ("stone".to_string(), 999)]);
    begin(&mut w, &c, "edda", Action::Upgrade { building: 998 }, "", &mut log).unwrap();
    let site = w.places["ashford"].sites[0].id;
    assert_eq!(site_crew(&w, "edda", site).0, 1.0);
    begin(&mut w, &c, "brann", Action::Work { site, hours: 1 }, "", &mut log).unwrap();
    assert_eq!(site_crew(&w, "edda", site).0, 1.25);
    w.characters.get_mut("brann").unwrap().faction = "elsewhere".into();
    assert_eq!(site_crew(&w, "edda", site).0, 1.5);
}

// Rule: the engine's winter is the viewer's (the last quarter of a 365-day year), and its
// warning counts down to the day the season turns.
#[test]
fn winter_falls_where_the_viewer_paints_it() {
    for day in 0..800u64 {
        let t = day * 24 + 12;
        assert_eq!(crate::state::season(t) == 3, crate::state::winter_days(t).0 == 0, "day {day}");
        let (n, _) = crate::state::winter_days(t);
        if n > 0 {
            assert_eq!(crate::state::season(t + n * 24), 3, "day {day}");
            assert_ne!(crate::state::season(t + (n - 1) * 24), 3, "day {day}");
        }
    }
}

// Rule: a construction's purse pays its hands a wage, and what is left goes to whose it will be
// (Nella would not work on the gaol without a definite wage, session 480).
#[test]
fn a_site_purse_pays_its_hands() {
    let (mut w, c) = world();
    let mut log = Log::default();
    fill_store(&mut w, &c);
    w.places.get_mut("ashford").unwrap().buildings.push(Building { id: 998, kind: "storehouse".into(), faction: Some("ashford".into()), ..Default::default() });
    for who in ["edda", "brann"] {
        w.characters.get_mut(who).unwrap().skills.insert("building".into(), 100.0);
    }
    let edda = w.characters.get_mut("edda").unwrap();
    edda.inventory.extend([("plank".to_string(), 999), ("stone".to_string(), 999)]);
    edda.coins = 200;
    begin(&mut w, &c, "edda", Action::Upgrade { building: 998 }, "", &mut log).unwrap();
    let site = w.places["ashford"].sites[0].id;
    w.characters.get_mut("edda").unwrap().activity = None;
    begin(&mut w, &c, "edda", Action::Give { to: format!("#{site}"), items: Bag::from([(COINS.to_string(), 100)]) }, "", &mut log).unwrap();
    assert_eq!((w.characters["edda"].coins, w.places["ashford"].sites[0].purse), (100, 100));
    let before = w.characters["brann"].coins;
    begin(&mut w, &c, "brann", Action::Work { site, hours: 2 }, "", &mut log).unwrap();
    w.tick = w.characters["brann"].activity.as_ref().unwrap().ends;
    complete(&mut w, &c, "brann", &mut log);
    assert_eq!(w.characters["brann"].coins, before + 2 * SITE_WAGE);
    let treasury = w.factions["ashford"].treasury;
    w.places.get_mut("ashford").unwrap().sites[0].work_done = 999.0;
    begin(&mut w, &c, "brann", Action::Work { site, hours: 1 }, "", &mut log).unwrap();
    w.tick = w.characters["brann"].activity.as_ref().unwrap().ends;
    complete(&mut w, &c, "brann", &mut log);
    assert_eq!(w.factions["ashford"].treasury, treasury + 100 - 3 * SITE_WAGE);
}

#[test]
fn materials_given_to_a_construction_named_by_kind_go_in() {
    // Session 1200: bones given "to wall_of_skulls" or "#58768" were refused.
    let (mut w, c) = world();
    let mut log = Log::default();
    fill_store(&mut w, &c);
    w.places.get_mut("ashford").unwrap().buildings.push(Building { id: 998, kind: "storehouse".into(), faction: Some("ashford".into()), ..Default::default() });
    w.characters.get_mut("edda").unwrap().skills.insert("building".into(), 100.0);
    begin(&mut w, &c, "edda", Action::Upgrade { building: 998 }, "", &mut log).unwrap();
    w.places.get_mut("ashford").unwrap().sites[0].needed = Bag::from([("stone".to_string(), 10)]);
    w.characters.get_mut("brann").unwrap().inventory.insert("stone".into(), 4);
    begin(&mut w, &c, "brann", Action::Give { to: "storehouse".into(), items: Bag::from([("stone".to_string(), 4)]) }, "", &mut log).unwrap();
    assert_eq!(w.places["ashford"].sites[0].needed.get("stone"), Some(&6));
    assert_eq!(w.characters["brann"].inventory.get("stone").copied().unwrap_or(0), 0);
}


// Rule: a lord of the wild comes once in a world, keeping its relic at its grave; killed, it
// does not come again (the user, Oct 29 2026).
#[test]
fn a_lord_of_the_wild_comes_once() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let lord = |w: &World| w.creatures.iter().filter(|m| m.kind == "crow_king").map(|m| (m.place.clone(), m.carrying.get("crow_banner").copied())).collect::<Vec<_>>();
    crate::creatures::daily(&mut w, &c, &mut log);
    assert_eq!(lord(&w), vec![("crowfield".to_string(), Some(1))]);
    w.creatures.retain(|m| m.kind != "crow_king");
    crate::creatures::daily(&mut w, &c, &mut log);
    assert!(lord(&w).is_empty());
}

// Rule: relics stay in the valley; three left it in the caravan's wagons (the user, Oct 27 2026).
#[test]
fn the_caravan_buys_no_relic() {
    let (mut w, c) = world_with_caravan();
    let d = c.caravan.clone();
    w.tick = d.next(w.tick);
    let relic = c.explore.relics[0].item.clone();
    let edda = w.characters.get_mut("edda").unwrap();
    edda.place = d.place_at(w.tick).to_string();
    edda.inventory.insert(relic.clone(), 1);
    w.caravan = Caravan { arrived: w.tick, purse: 5000, stock: d.sells.clone(), ..Default::default() };
    let e = begin(&mut w, &c, "edda", Action::Sell { items: [(relic.clone(), 1)].into() }, "", &mut Log::default()).unwrap_err();
    assert!(e.contains("one of a kind") && w.characters["edda"].inventory[&relic] == 1, "{e}");
}

// Bug: Beard sold the greataxe the Pact's armoury lent him to the caravan (chat note 332.1).
#[test]
fn the_caravan_buys_nothing_the_armoury_lent() {
    let (mut w, c) = world_with_caravan();
    let d = c.caravan.clone();
    w.tick = d.next(w.tick);
    let edda = w.characters.get_mut("edda").unwrap();
    edda.place = d.place_at(w.tick).to_string();
    edda.inventory.insert("bread".into(), 3);
    edda.lent.insert("bread".into(), 2);
    w.caravan = Caravan { arrived: w.tick, purse: 5000, stock: d.sells.clone(), ..Default::default() };
    let e = begin(&mut w, &c, "edda", Action::Sell { items: [("bread".to_string(), 2)].into() }, "", &mut Log::default()).unwrap_err();
    assert!(e.contains("lent you") && w.characters["edda"].inventory["bread"] == 3, "{e}");
    begin(&mut w, &c, "edda", Action::Sell { items: [("bread".to_string(), 1)].into() }, "", &mut Log::default()).unwrap();
}

// Rule: the caravan pays less for each one it buys, never beyond its
// purse, sells only what it brought, and only while it is here.
#[test]
fn caravan_prices_fall_and_purse_limits() {
    let (mut w, c) = world_with_caravan();
    for f in w.factions.values_mut() {
        f.tax = 0;
    }
    let mut log = Log::default();
    let d = c.caravan.clone();
    w.tick = d.next(w.tick);
    let edda = w.characters.get_mut("edda").unwrap();
    edda.place = d.place_at(w.tick).to_string();
    edda.inventory.insert("bread".into(), 500);
    w.caravan = Caravan { arrived: w.tick, purse: 40, stock: d.sells.clone(), ..Default::default() };
    let fresh = caravan_pays(&w, &c, "bread");
    begin(&mut w, &c, "edda", Action::Sell { items: [("bread".to_string(), 500)].into() }, "", &mut log).unwrap();
    assert!(w.caravan.bought["bread"] < 500 && w.caravan.purse < fresh && w.characters["edda"].coins + w.caravan.purse == 48);
    assert!(caravan_pays(&w, &c, "bread") < fresh);
    // What it buys it carries on to sell (the user, Oct 29 2026).
    assert_eq!(w.caravan.stock["bread"], w.caravan.bought["bread"]);
    w.characters.get_mut("edda").unwrap().activity = None;
    // The unsold bread would leave no room in her pack to buy.
    w.characters.get_mut("edda").unwrap().inventory.insert("bread".into(), 1);
    assert!(begin(&mut w, &c, "edda", Action::Buy { items: [("iron_ingot".to_string(), 99)].into(), from: String::new() }, "", &mut log).is_err());
    // Ten asked the caravan for goods it does not sell in session 600: it says where else they are.
    let e = begin(&mut w, &c, "edda", Action::Buy { items: [("flour".to_string(), 1)].into(), from: String::new() }, "", &mut log).unwrap_err();
    assert!(e.contains("; flour: "), "{e}");
    begin(&mut w, &c, "edda", Action::Buy { items: [("iron_ingot".to_string(), 1)].into(), from: String::new() }, "", &mut log).unwrap();
    w.tick += d.stays_hours;
    w.characters.get_mut("edda").unwrap().activity = None;
    assert!(begin(&mut w, &c, "edda", Action::Sell { items: [("bread".to_string(), 1)].into() }, "", &mut log).is_err());
}

// Rule: the black market at the port deals any hour, caravan or not, up to `most` a ware
// (the Brotherhood's proposal, session 631); a "buy" there must not fall to the caravan's arm.
#[test]
fn black_market_deals_with_the_caravan_away() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let d = c.caravan.clone();
    w.tick = d.next(w.tick) - 1;
    let edda = w.characters.get_mut("edda").unwrap();
    edda.place = d.port.clone();
    edda.coins = 1000;
    edda.inventory.clear();
    // Bug, session 936: a pack crying the ware here took the black market's buys at its own price.
    let brann = w.characters.get_mut("brann").unwrap();
    (brann.place, brann.activity, brann.asleep) = (d.port.clone(), None, false);
    brann.inventory.insert("beeswax".into(), 9);
    brann.wares = Bag::from([("beeswax".into(), 900)]);
    begin(&mut w, &c, "edda", Action::Buy { items: [("beeswax".to_string(), 9)].into(), from: String::new() }, "", &mut log).unwrap();
    let edda = &w.characters["edda"];
    assert_eq!(edda.coins, 1000 - 5 * d.black.asks(&c, "beeswax", day_of(w.tick)));
    assert!(edda.inventory.get("beeswax").copied().unwrap_or(0) <= 5);
    // Rule: without port_buys the boats at the port buy nothing (the Brotherhood's proposal, session 667).
    w.tick += 1;
    w.characters.get_mut("edda").unwrap().activity = None;
    let mut wary = c.clone();
    wary.caravan.port_buys = false;
    assert!(begin(&mut w, &wary, "edda", Action::Sell { items: [("beeswax".to_string(), 1)].into() }, "", &mut log).unwrap_err().contains("buy nothing"));
    // Bug, session 945: a ware asked with goods the smugglers lack fell to the absent caravan.
    w.characters.get_mut("edda").unwrap().activity = None;
    begin(&mut w, &c, "edda", Action::Buy { items: [("beeswax".to_string(), 1), ("bread".to_string(), 1)].into(), from: String::new() }, "", &mut log).unwrap();
}

// Bug, Nov 3 2026: sailors tipped in coin from nowhere, 785,000 to the Stair's performers.
// Their tips come from their shore pay, and spent, they are no crowd.
#[test]
fn sailors_tip_only_their_shore_pay() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let d = c.caravan.clone();
    while d.stay(w.tick).is_none() {
        w.tick += 1;
    }
    for o in w.characters.values_mut() {
        o.place = "nowhere".into();
    }
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.place, edda.coins, edda.hunger) = (d.port.clone(), 0, 0.0);
    edda.skills.insert("performing".into(), 10000.0);
    w.caravan.ashore = 10;
    begin(&mut w, &c, "edda", Action::Perform { act: "a song".into(), of: String::new(), mock: false }, "", &mut log).unwrap();
    assert_eq!(w.characters["edda"].coins + w.caravan.ashore, 10);
    w.caravan.ashore = 0;
    assert_eq!(sailors(&w, &c, &d.port), 0);
}

// Rule, session 1416 (the Marevanti League's seaport): the boats put in at a harbour and buy
// there, though they buy nothing at the thieves' landing until a harbour stands there too
// (chat note 214.1, session 1421).
#[test]
fn boats_put_in_and_buy_at_a_harbour() {
    let (mut w, c) = world();
    while c.caravan.stay(w.tick).is_none() {
        w.tick += 1;
    }
    let here = w.places.keys().find(|p| **p != c.caravan.port && *p != c.caravan.place_at(w.tick)).unwrap().clone();
    assert!(!boats_at(&w, &c, &here));
    w.places.get_mut(&here).unwrap().buildings.push(Building { id: 9, kind: "harbour".into(), ..Default::default() });
    assert!(boats_at(&w, &c, &here) && caravan_here(&w, &c, &here) && caravan_buys_at(&w, &c, &here));
    let port = c.caravan.port.clone();
    assert!(!caravan_buys_at(&w, &c, &port) || c.caravan.port_buys);
    w.places.get_mut(&port).unwrap().buildings.push(Building { id: 10, kind: "harbour".into(), ..Default::default() });
    assert!(caravan_buys_at(&w, &c, &port));
}

// Bug, session 948: 96 ballads of "the sailors" or a people ("the_crimson_pact") failed as
// nobody known. A people's ballad sways the crowd on its members; an unknown subject is a show.
#[test]
fn ballad_of_a_people_or_the_sailors_is_sung() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let here = w.characters["edda"].place.clone();
    let people = w.characters["edda"].faction.clone();
    let name = w.factions[&people].name.clone();
    let edda = w.characters.get_mut("edda").unwrap();
    edda.skills.insert("performing".into(), 10000.0);
    let brann = w.characters.get_mut("brann").unwrap();
    (brann.place, brann.activity, brann.asleep) = (here.clone(), None, false);
    let sing = |of: &str| normalize(&w, &c, Action::Perform { act: "a song".into(), of: of.into(), mock: false });
    let (sailors, kin) = (sing("the sailors"), sing(&name));
    begin(&mut w, &c, "edda", sailors, "", &mut log).unwrap();
    w.characters.get_mut("edda").unwrap().activity = None;
    begin(&mut w, &c, "edda", kin, "", &mut log).unwrap();
}

// Wild session 72: a pre-filled put rode along on every take-only stall call (44 failures).
// A sale pays into the till, which waits for its owner.
#[test]
fn stall_takes_only_what_is_asked_and_sales_fill_the_till() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let stall = choices(&w, &c, "edda").into_iter().find(|ch| ch.template["verb"] == "stall").unwrap();
    let Ok(Action::Stall { put, .. }) = resolve(&stall, &json!({"take":{"bread":1}})) else { panic!() };
    assert!(put.is_empty());
    let here = w.characters["edda"].place.clone();
    w.characters.get_mut("edda").unwrap().inventory.insert("bread".into(), 5);
    w.characters.get_mut("brann").unwrap().place = here.clone();
    w.characters.get_mut("brann").unwrap().coins = 10;
    let coins = w.characters["edda"].coins;
    begin(&mut w, &c, "edda", Action::Stall { put: [("bread".to_string(), 5)].into(), prices: [("bread".to_string(), 3)].into(), take: Bag::new(), name: String::new() }, "", &mut log).unwrap();
    begin(&mut w, &c, "brann", Action::Buy { items: [("bread".to_string(), 2)].into(), from: "edda".into() }, "", &mut log).unwrap();
    assert_eq!((w.stalls["edda"].till, w.stalls["edda"].goods["bread"], w.characters["brann"].coins, w.characters["edda"].coins), (6, 3, 4, coins));
    // Session 666: a market court's owner takes its fee from each sale at another's stall there.
    let aldric = w.characters["aldric"].coins;
    w.places.get_mut(&here).unwrap().buildings.push(crate::state::Building { id: 999, kind: "market_court".into(), owner: Some("aldric".into()), fee: 2, ..Default::default() });
    w.characters.get_mut("brann").unwrap().activity = None;
    begin(&mut w, &c, "brann", Action::Buy { items: [("bread".to_string(), 1)].into(), from: "edda".into() }, "", &mut log).unwrap();
    assert_eq!((w.stalls["edda"].till, w.characters["aldric"].coins), (7, aldric + 2));
    w.places.get_mut(&here).unwrap().buildings.retain(|b| b.id != 999);
    w.characters.get_mut("brann").unwrap().coins = 4;
    // Session 180: asking 14 of a stall's 5 bread bought none; one buys what is left.
    w.characters.get_mut("brann").unwrap().activity = None;
    begin(&mut w, &c, "brann", Action::Buy { items: [("bread".to_string(), 1)].into(), from: "edda".into() }, "", &mut log).unwrap();
    w.characters.get_mut("brann").unwrap().activity = None;
    w.characters.get_mut("brann").unwrap().coins = 10;
    begin(&mut w, &c, "brann", Action::Buy { items: [("bread".to_string(), 14)].into(), from: "edda".into() }, "", &mut log).unwrap();
    assert!(!w.stalls["edda"].goods.contains_key("bread"));
    // Session 260: buyers named a stall by its name, not its keeper.
    w.characters.get_mut("brann").unwrap().activity = None;
    w.characters.get_mut("brann").unwrap().coins = 10;
    let st = w.stalls.get_mut("edda").unwrap();
    (st.goods, st.name) = ([("bread".to_string(), 3)].into(), "Lucky the".into());
    begin(&mut w, &c, "brann", Action::Buy { items: [("bread".to_string(), 1)].into(), from: "lucky".into() }, "", &mut log).unwrap();
    // Proposal of session 518: paste on a stall shows and sells as a cut garnet.
    w.characters.get_mut("brann").unwrap().activity = None;
    let st = w.stalls.get_mut("edda").unwrap();
    (st.goods, st.prices) = ([("paste_garnet".to_string(), 1)].into(), [("paste_garnet".to_string(), 5)].into());
    assert!(stall_wares(&c, st).starts_with("cut garnet 5c"));
    begin(&mut w, &c, "brann", Action::Buy { items: [("garnet".to_string(), 1)].into(), from: "edda".into() }, "", &mut log).unwrap();
    assert_eq!(w.characters["brann"].inventory.get("paste_garnet"), Some(&1));
    let st = w.stalls.get_mut("edda").unwrap();
    (st.goods, st.till) = ([("bread".to_string(), 3)].into(), 6);
    // Session 60: keepers restated stock already out ("put 39 ale", none carried) to
    // change a price, and failed 30 times; the price changes and the stock stays.
    w.characters.get_mut("edda").unwrap().activity = None;
    begin(&mut w, &c, "edda", Action::Stall { put: [("bread".to_string(), 5)].into(), prices: [("bread".to_string(), 2)].into(), take: Bag::new(), name: String::new() }, "", &mut log).unwrap();
    assert_eq!((w.stalls["edda"].goods["bread"], w.stalls["edda"].prices["bread"]), (3, 2));
    // Session 105: Mira asked 11 times to take her till as take {"coins": n} with her
    // planks and was refused; the till goes to the purse and the rest stands.
    w.characters.get_mut("edda").unwrap().activity = None;
    begin(&mut w, &c, "edda", Action::Stall { put: Bag::new(), prices: [("bread".to_string(), 4)].into(), take: [("coins".to_string(), 99)].into(), name: String::new() }, "", &mut log).unwrap();
    assert_eq!((w.stalls["edda"].till, w.characters["edda"].coins, w.stalls["edda"].prices["bread"]), (0, coins + 6, 4));
    // Session 183: a 0 in put or take means none of it, not a failed stall.
    w.characters.get_mut("edda").unwrap().activity = None;
    let zero: Bag = [("bread".to_string(), 0)].into();
    begin(&mut w, &c, "edda", Action::Stall { put: zero.clone(), prices: [("bread".to_string(), 5)].into(), take: zero, name: String::new() }, "", &mut log).unwrap();
    assert_eq!(w.stalls["edda"].prices["bread"], 5);
}

// Session 123: Mara deposited 18 candles she no longer carried 20 times; after
// three failures today the choice leaves the menu.
#[test]
fn a_choice_failed_three_times_today_is_gone() {
    let (mut w, c) = world();
    let deposit = |w: &World| choices(w, &c, "edda").into_iter().any(|ch| ch.template["verb"] == "deposit");
    assert!(deposit(&w));
    let label = choices(&w, &c, "edda").into_iter().find(|ch| ch.template["verb"] == "deposit").unwrap().label;
    let tick = w.tick;
    for _ in 0..3 {
        let t = crate::state::Thought { tick, action: format!("{label} {{\"items\":{{\"wax_candle\":18}}}}"), why: String::new(), failed: Some("you don't have".into()) };
        w.characters.get_mut("edda").unwrap().thoughts.push_back(t);
    }
    assert!(!deposit(&w));
}

// Rule: a lesson closes the gap to the teacher but never lifts the pupil past them.
#[test]
fn a_pupil_never_passes_the_teacher() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.characters.get_mut("edda").unwrap().skills.insert("necromancy".into(), 24.0 * 24.0);
    w.characters.get_mut("aldric").unwrap().skills.remove("necromancy");
    for _ in 0..30 {
        w.characters.get_mut("edda").unwrap().activity = None;
        begin(&mut w, &c, "edda", Action::Teach { to: "aldric".into(), skill: "necromancy".into() }, "", &mut log).unwrap();
    }
    let l = skill_level(&w.characters["aldric"], "necromancy");
    assert!(l > 15 && l < 24, "{l}");
}

// Bug seen in session 909: Seraphine "taught" Aki, who knew performing better and trusted her 5,
// five times to take the lessons she had paid for; each failed. A trusting master now gives it.
#[test]
fn a_lesson_asked_of_a_trusting_master_is_given() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.characters.get_mut("aldric").unwrap().skills.insert("necromancy".into(), 30.0 * 30.0);
    w.characters.get_mut("edda").unwrap().skills.insert("necromancy".into(), 10.0 * 10.0);
    let ask = |w: &mut World, log: &mut Log| begin(w, &c, "edda", Action::Teach { to: "aldric".into(), skill: "necromancy".into() }, "", log);
    assert!(ask(&mut w, &mut log).is_err());
    w.characters.get_mut("aldric").unwrap().mind.relations.entry("edda".into()).or_default().trust = 4;
    ask(&mut w, &mut log).unwrap();
    assert!(skill_level(&w.characters["edda"], "necromancy") > 10);
    assert_eq!(skill_level(&w.characters["aldric"], "necromancy"), 30);
}

// Bug (the user, Nov 17 2026): Corvin paid for investigation lessons his player had marked down,
// and they taught him nothing, unsaid; the lesson is refused with the reason.
#[test]
fn a_lesson_in_a_skill_marked_down_is_refused_with_why() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.characters.get_mut("aldric").unwrap().skills.insert("necromancy".into(), 30.0 * 30.0);
    w.characters.get_mut("aldric").unwrap().mind.relations.entry("edda".into()).or_default().trust = 4;
    w.characters.get_mut("edda").unwrap().marks.insert("necromancy".into(), "down".into());
    let e = begin(&mut w, &c, "edda", Action::Teach { to: "aldric".into(), skill: "necromancy".into() }, "", &mut log).unwrap_err();
    assert!(e.contains("fade"), "{e}");
    let e = begin(&mut w, &c, "aldric", Action::Teach { to: "edda".into(), skill: "necromancy".into() }, "", &mut log).unwrap_err();
    assert!(e.contains("fade"), "{e}");
}

// Rule (the user, Nov 17 2026: a tracking skill): tracks read where one stands tell the next place
// the tracked went from there, not where they stand now, and are gone after a day.
#[test]
fn tracks_lead_one_place_on_and_fade() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.tick = 100;
    let places: Vec<String> = w.places.keys().take(3).cloned().collect();
    let (a, b, z) = (places[0].clone(), places[1].clone(), places[2].clone());
    // Gate of session 1678 failed here: an untrained tracker reads at 10-25 in 100, and all 12 tries
    // came up lost; a master tracker (95 in 100) keeps the rule tested, not the dice.
    let e = w.characters.get_mut("edda").unwrap();
    e.place = a.clone();
    e.skills.insert("tracking".into(), 1e4);
    let al = w.characters.get_mut("aldric").unwrap();
    al.place = z.clone();
    al.skills.remove("stealth");
    al.trail = vec![Sighting { tick: 95, place: a.clone(), purse: 0 }, Sighting { tick: 98, place: b.clone(), purse: 0 }, Sighting { tick: 100, place: z.clone(), purse: 0 }];
    for _ in 0..12 {
        track(&mut w, &c, "edda", "aldric", &mut log).unwrap();
    }
    let today: Vec<&String> = w.characters["edda"].mind.today.iter().collect();
    assert!(today.iter().any(|l| l.contains(&format!("toward {}", w.place_name(&b)))), "{today:?}");
    assert!(!today.iter().any(|l| l.contains(&format!("toward {}", w.place_name(&z)))), "{today:?}");
    w.tick = 95 + TRACKS_KEEP + 1;
    assert!(track(&mut w, &c, "edda", "aldric", &mut log).unwrap_err().contains("no tracks"));
}

// Rule (trial, Nov 19 2026: 15 masked steal-ins in sessions 1668-1696, none traced): a robbed
// store's thieves' tracks, read to their end, name the thief to the robbed folk standing by, so
// a claim can follow; and only for two days.
#[test]
fn thieves_tracks_from_a_store_name_the_thief() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.tick = 100;
    let fid = w.characters["edda"].faction.clone();
    let other = w.factions.keys().find(|f| **f != fid).unwrap().clone();
    let places: Vec<String> = w.places.keys().take(3).cloned().collect();
    let (a, b, z) = (places[0].clone(), places[1].clone(), places[2].clone());
    let e = w.characters.get_mut("edda").unwrap();
    e.place = a.clone();
    e.skills.insert("tracking".into(), 1e4);
    let al = w.characters.get_mut("aldric").unwrap();
    (al.place, al.faction) = (z.clone(), other);
    al.skills.remove("stealth");
    al.trail = vec![Sighting { tick: 96, place: a.clone(), purse: 0 }, Sighting { tick: 98, place: b.clone(), purse: 0 }, Sighting { tick: 100, place: z.clone(), purse: 0 }];
    w.clues.push(Clue { tick: 96, place: a.clone(), thief: "aldric".into(), victim: "the Folk stockpile".into(), items: Bag::from([(COINS.to_string(), 50)]), people: fid.clone(), ..Default::default() });
    // Bug seen in session 1712: a later petty theft (Bennet's 3 fish) hid the raid an hour
    // before (Mara Quill's 480 coins) and the tracks named Bennet. Each theft keeps its own
    // tracks, the dearest followed first.
    let bran = w.characters.keys().find(|id| *id != "edda" && *id != "aldric").unwrap().clone();
    let theirs = w.characters["aldric"].faction.clone();
    let br = w.characters.get_mut(&bran).unwrap();
    (br.place, br.faction, br.alive) = (a.clone(), theirs, true);
    br.trail = vec![Sighting { tick: 99, place: a.clone(), purse: 0 }];
    w.clues.push(Clue { tick: 99, place: a.clone(), thief: bran.clone(), victim: "the Folk stockpile".into(), items: Bag::from([(COINS.to_string(), 3)]), people: fid, ..Default::default() });
    assert_eq!(theft_trails(&w, &c, &w.characters["edda"]), vec![0, 1]);
    for _ in 0..20 {
        if track_thieves(&mut w, &c, "edda", &mut log).is_err() {
            break;
        }
    }
    assert!(w.clues[0].solved_by.contains(&"edda".to_string()), "{:?}", log.events.iter().map(|e| &e.text).collect::<Vec<_>>());
    w.clues[0].solved_by.clear();
    w.tick = 96 + THEFT_TRACKS;
    assert!(!theft_trails(&w, &c, &w.characters["edda"]).contains(&0));
}

// Bug seen in session 132: Mara stored 240 candles, tried again, took them out and stored them again.
// Session 687: told it failed, Aki and Raivo stored theirs again 16 times; it is done, not failed.
#[test]
fn storing_what_is_already_stored_says_it_is_done() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    let e = w.characters.get_mut("edda").unwrap();
    e.place = home;
    e.inventory.insert("candle".into(), 5);
    e.mind.plan = "Deposit my 5 candles, then sell bread.".into();
    let deposit = Action::Deposit { items: Bag::from([("candle".into(), 5)]) };
    begin(&mut w, &c, "edda", deposit.clone(), "", &mut log).unwrap();
    // Session 756: the plan's step stayed after the deposit, and 34 tries stored again.
    assert_eq!(w.characters["edda"].mind.plan, "sell bread.");
    w.characters.get_mut("edda").unwrap().activity = None;
    begin(&mut w, &c, "edda", deposit.clone(), "", &mut log).unwrap();
    assert_eq!(w.factions["ashford"].stockpile["candle"], 5);
    // Sessions 692-693: told it was done, Rufus and Pete stored it again and again; the next time it fails.
    let e = w.characters.get_mut("edda").unwrap();
    e.activity = None;
    e.thoughts.push_back(Thought { tick: w.tick, action: "deposit items into the stockpile {\"items\":{\"candle\":5}}".into(), why: String::new(), failed: None });
    e.mind.plan = "Store my 5 candles, then sell bread.".into();
    let goal = |t: &str| crate::state::Goal { text: t.into(), ..Default::default() };
    // Session 1560: Ted's goal named his "greataxe", not the "valley-steel greataxe", and stayed.
    assert_ne!(c.item_name("candle"), "candle");
    e.mind.goals = vec![goal(&format!("Put the {} into stock.", c.item_name("candle"))), goal("Put my new candle in the reserve."), goal("Sell bread.")];
    assert!(begin(&mut w, &c, "edda", deposit, "", &mut log).is_err_and(|e| e.contains("storing is done")));
    // Session 714: the plan still said "store", so 31 more tries; it goes with the refusal.
    // Session 729: so must a goal naming the goods (Beard's silver-edged sword, 13 more tries).
    assert!(w.characters["edda"].mind.plan.is_empty());
    assert_eq!(w.characters["edda"].mind.goals.len(), 1);
    // Sessions 961-972: Will tried 12 more times a day, Pete 13; told twice, storing leaves the menu.
    let e = w.characters.get_mut("edda").unwrap();
    e.inventory.insert("wood".into(), 3);
    let stores = |w: &World| choices(w, &c, "edda").iter().any(|x| x.template["verb"] == "deposit");
    assert!(stores(&w));
    for _ in 0..2 {
        let t = Thought { tick: w.tick, action: "deposit".into(), why: String::new(), failed: Some("you carry none of it and stored it earlier today".into()) };
        w.characters.get_mut("edda").unwrap().thoughts.push_back(t);
    }
    assert!(!stores(&w));
}

// Bug: Pete gave Jaquki his bone broth, then tried 9 times in 7 hours to store, stash or give it
// on a plan to share it, told only he carried none (session 1257): say where it went, drop the plan.
#[test]
fn goods_given_away_are_named_and_the_plan_dropped() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    w.factions.get_mut("ashford").unwrap().stockpile.remove("egg");
    let e = w.characters.get_mut("edda").unwrap();
    e.place = home;
    e.activity = None;
    e.inventory.remove("egg");
    e.thoughts.push_back(Thought { tick: w.tick, action: "give items or coins to someone here {\"to\":\"x\",\"items\":{\"egg\":2}}".into(), why: String::new(), failed: None });
    e.mind.plan = "Share the eggs with the household.".into();
    let r = begin(&mut w, &c, "edda", Action::Deposit { items: Bag::from([("egg".into(), 2)]) }, "", &mut log);
    assert!(r.is_err_and(|e| e.contains("you gave away the egg")), "{:?}", w.characters["edda"].thoughts.back());
    assert!(w.characters["edda"].mind.plan.is_empty());
}

// Bug: Jack stored his cutpurse's dummy, Archeon took it out, and Jack tried 19 times in two days
// to store or give it, past the deeds he remembered (session 1260): name the mate, drop the plan.
#[test]
fn gear_a_mate_carries_is_named_and_the_plan_dropped() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    w.factions.get_mut("ashford").unwrap().stockpile.remove("cutpurse_dummy");
    let mate = w.characters.iter().find(|(id, m)| *id != "edda" && m.faction == "ashford").map(|(id, _)| id.clone()).unwrap();
    bag_add(&mut w.characters.get_mut(&mate).unwrap().inventory, "cutpurse_dummy", 1);
    let e = w.characters.get_mut("edda").unwrap();
    e.place = home;
    e.activity = None;
    e.inventory.remove("cutpurse_dummy");
    e.thoughts.clear();
    e.mind.plan = "Put the dummy in the store.".into();
    let r = begin(&mut w, &c, "edda", Action::Deposit { items: Bag::from([("cutpurse_dummy".into(), 1)]) }, "", &mut log);
    let name = w.characters[&mate].name.clone();
    assert!(r.is_err_and(|e| e.contains(&format!("{name} of your people carries"))));
    assert!(w.characters["edda"].mind.plan.is_empty());
}

// Bug: Will the Farmer drew water and poured it out at home 20 times in session 730, for a reserve
// the spring already is; a second pour in a day fails, keeps the water and drops the plan.
#[test]
fn water_is_poured_out_at_home_once_a_day() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    assert!(w.drawn_at_home("ashford", "water", &c));
    let e = w.characters.get_mut("edda").unwrap();
    e.place = home;
    e.inventory.insert("water".into(), 16);
    let pour = Action::Deposit { items: Bag::from([("water".into(), 8)]) };
    begin(&mut w, &c, "edda", pour.clone(), "", &mut log).unwrap();
    let e = w.characters.get_mut("edda").unwrap();
    e.activity = None;
    e.thoughts.push_back(Thought { tick: w.tick, action: "deposit items into the stockpile {\"items\":{\"water\":8}}".into(), why: String::new(), failed: None });
    e.mind.plan = "Store 8 water for the volunteers.".into();
    assert!(begin(&mut w, &c, "edda", pour.clone(), "", &mut log).is_err_and(|e| e.contains("already today")));
    assert_eq!(w.characters["edda"].inventory["water"], 8);
    assert!(w.characters["edda"].mind.plan.is_empty());
    // Session 846: with none left in the pack it is still "already today", not "you do not carry".
    w.characters.get_mut("edda").unwrap().inventory.remove("water");
    assert!(begin(&mut w, &c, "edda", pour, "", &mut log).is_err_and(|e| e.contains("already today")));
    // Bug: Bennet, carrying 48 water, drew the home well 5 times more in session 921: one who carries some is not offered it.
    let draw = |w: &World| choices(w, &c, "edda").iter().any(|ch| ch.template["verb"] == "gather" && ch.template["item"] == "water");
    assert!(draw(&w));
    w.characters.get_mut("edda").unwrap().inventory.insert("water".into(), 5);
    assert!(!draw(&w));
}

// Rule: a tamed beast is its tamer's minion, of their people; the bait goes either way.
#[test]
fn a_tamed_wolf_follows_its_tamer() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["vel"].home.clone();
    w.creatures.retain(|m| m.faction.as_deref() != Some("vel"));
    let id = w.next_id;
    w.next_id += 1;
    w.creatures.push(Creature::new(id, "wolf", None, &home));
    let m = w.characters.get_mut("mordekai").unwrap();
    m.place = home.clone();
    m.skills.insert("husbandry".into(), 1e6);
    for _ in 0..50 {
        let m = w.characters.get_mut("mordekai").unwrap();
        (m.activity, m.health) = (None, 100.0);
        // Rule: meat that keeps does for raw meat, which rots a fifth a day.
        m.inventory.insert("salt_meat".into(), 1);
        begin(&mut w, &c, "mordekai", Action::Tame { target: format!("#{id}") }, "", &mut log).unwrap();
        assert!(!w.characters["mordekai"].inventory.contains_key("salt_meat"));
        if w.creatures.iter().any(|m| m.id == id && m.faction.is_some()) {
            break;
        }
    }
    let t = w.creatures.iter().find(|m| m.id == id).unwrap();
    assert_eq!((t.kind.as_str(), t.faction.as_deref(), t.owner.as_deref()), ("tamed_wolf", Some("vel"), Some("mordekai")));
    // Rule: it eats meat that keeps as well, and feeding it teaches its master husbandry.
    let m = w.characters.get_mut("mordekai").unwrap();
    m.inventory.insert("jerky".into(), 1);
    m.skills.insert("husbandry".into(), 100.0);
    let xp = 100.0;
    crate::creatures::upkeep(&mut w, &c, &mut log);
    assert!(w.creatures.iter().any(|m| m.id == id) && !w.characters["mordekai"].inventory.contains_key("jerky"));
    assert!(w.characters["mordekai"].skills["husbandry"] > xp);
    // Bug: Raivo's tamed bear left unfed while his home held 4 jerky (session 858); the home pays.
    for item in ["raw_meat", "jerky", "salt_meat"] {
        w.factions.get_mut("vel").unwrap().stockpile.remove(item);
    }
    w.places.get_mut(&home).unwrap().buildings.push(Building { id: 995, kind: "house".into(), owner: Some("mordekai".into()), stash: Bag::from([("jerky".to_string(), 1)]), ..Default::default() });
    crate::creatures::upkeep(&mut w, &c, &mut log);
    assert!(w.creatures.iter().any(|m| m.id == id));
    assert!(!w.places[&home].buildings.iter().any(|b| b.id == 995 && b.stash.contains_key("jerky")));
    // Bug: the Pact's wyrmling, unfed at its first dawn, was gone from the valley (session 1640);
    // a tamed beast unfed runs wild where it stands.
    w.creatures.iter_mut().find(|m| m.id == id).unwrap().carrying.insert("bones".into(), 1);
    crate::creatures::upkeep(&mut w, &c, &mut log);
    let t = w.creatures.iter().find(|m| m.id == id).unwrap();
    assert_eq!((t.kind.as_str(), t.faction.as_deref(), t.owner.as_deref(), t.carrying.is_empty()), ("wolf", None, None, true));
}

// Rule: livestock in the store lays into its pens at dawn and breeds only into room; unfed, one
// strays and the rest give nothing (sheep tamed in the pack must reach the store to count).
#[test]
fn hens_lay_into_their_coop_and_breed_only_into_room() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    w.creatures.retain(|m| m.faction.is_some());
    w.places.get_mut(&home).unwrap().buildings.push(Building { id: 995, kind: "coop".into(), faction: Some("ashford".into()), ..Default::default() });
    let egg = c.buildings["coop"].resource.clone().unwrap();
    w.places.get_mut(&home).unwrap().resources.push(Resource { def: egg, building: Some(995), found: false, used: 0, sown: 0 });
    let f = w.factions.get_mut("ashford").unwrap();
    f.stockpile.insert("hen".into(), 10);
    f.stockpile.insert("wheat".into(), 10);
    crate::creatures::herds(&mut w, &c, &mut log);
    let f = &w.factions["ashford"];
    assert_eq!((f.stockpile["hen"], f.stockpile["wheat"]), (10, 7));
    let laid = |w: &World| w.places[&home].resources.iter().find(|r| r.building == Some(995)).unwrap().def.stock;
    assert!((laid(&w) - 7.0).abs() < 0.01);
    w.factions.get_mut("ashford").unwrap().stockpile.remove("wheat");
    crate::creatures::herds(&mut w, &c, &mut log);
    assert_eq!(w.factions["ashford"].stockpile["hen"], 9);
    assert!((laid(&w) - 7.0).abs() < 0.01);
}

// Rule: a minion gathers only what its kind has the wits for: a hound hunts, it does not quarry stone.
#[test]
fn a_hound_does_not_quarry_stone() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let quarry = w.places.iter().find(|(_, p)| p.resources.iter().any(|r| r.def.item == "stone" && r.def.stock >= 1.0)).map(|(k, _)| k.clone()).unwrap();
    let home = w.factions["vel"].home.clone();
    w.characters.get_mut("mordekai").unwrap().place = home.clone();
    w.creatures.retain(|m| m.faction.as_deref() != Some("vel"));
    let id = w.next_id;
    w.next_id += 1;
    w.creatures.push(Creature { owner: Some("mordekai".into()), ..Creature::new(id, "hound", Some("vel"), &home) });
    let order = || Action::Command { order: "gather".into(), place: quarry.clone(), item: "stone".into(), count: 0, kind: String::new() };
    let err = begin(&mut w, &c, "mordekai", order(), "", &mut log).unwrap_err();
    assert!(err.contains("wits"), "{err}");
    w.characters.get_mut("mordekai").unwrap().activity = None;
    w.creatures.push(Creature { owner: Some("mordekai".into()), ..Creature::new(id + 1, "skeleton", Some("vel"), &home) });
    begin(&mut w, &c, "mordekai", order(), "", &mut log).unwrap();
    assert!(w.creatures.iter().find(|m| m.id == id).unwrap().order == Order::Idle);
    assert!(matches!(w.creatures.iter().find(|m| m.id == id + 1).unwrap().order, Order::Gather { .. }));
    // Bug (session 1629): kind "stone" or "skeletons" matched no minion and failed "none has the wits".
    for kind in ["stone", "skeletons"] {
        w.characters.get_mut("mordekai").unwrap().activity = None;
        w.creatures.iter_mut().for_each(|m| m.order = Order::Idle);
        begin(&mut w, &c, "mordekai", Action::Command { order: "gather".into(), place: quarry.clone(), item: "stone".into(), count: 0, kind: kind.into() }, "", &mut log).unwrap();
        assert!(matches!(w.creatures.iter().find(|m| m.id == id + 1).unwrap().order, Order::Gather { .. }));
    }
    // Bug (session 1680): sent for stone to a place with none (Ted's wood at spent Bloodbriar), the
    // order was refused; it goes to the nearest place that holds it.
    w.characters.get_mut("mordekai").unwrap().activity = None;
    w.creatures.iter_mut().for_each(|m| m.order = Order::Idle);
    let bare = w.places.iter().find(|(_, p)| !p.resources.iter().any(|r| r.def.item == "stone")).map(|(k, _)| k.clone()).unwrap();
    begin(&mut w, &c, "mordekai", Action::Command { order: "gather".into(), place: bare.clone(), item: "stone".into(), count: 0, kind: String::new() }, "", &mut log).unwrap();
    let Order::Gather { place, .. } = &w.creatures.iter().find(|m| m.id == id + 1).unwrap().order else { panic!() };
    assert!(*place != bare && w.places[place].resources.iter().any(|r| r.def.item == "stone" && r.def.stock >= 1.0));
}

#[test]
// Rule: broken gear is kept and mended at the station that makes it, for a quarter of its inputs.
fn broken_gear_is_mended() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let (r, need) = c.mend("hand_axe", &Bag::new()).unwrap();
    let st = r.station.clone().unwrap();
    let kind = c.buildings.iter().find(|(_, d)| d.station.as_deref() == Some(st.as_str())).unwrap().0.clone();
    let place = w.characters["edda"].place.clone();
    w.places.get_mut(&place).unwrap().buildings.push(Building { id: 990, kind, ..Default::default() });
    let e = w.characters.get_mut("edda").unwrap();
    e.inventory = need.clone();
    e.inventory.insert("broken_hand_axe".into(), 1);
    e.skills.insert(r.skill.clone(), 10000.0);
    begin(&mut w, &c, "edda", Action::Mend { item: "broken_hand_axe".into() }, "", &mut log).unwrap();
    let inv = &w.characters["edda"].inventory;
    assert!(inv.get("hand_axe") == Some(&1) && inv.get("broken_hand_axe").copied().unwrap_or(0) == 0);
    assert!(need.keys().all(|k| inv.get(k).copied().unwrap_or(0) == 0));
}

#[test]
// Rule: broken gear breaks down for what mending one takes, so two broken mend one (session 610),
// and one in the store mends too: only carried ones could, and stores filled with them (session 630).
fn two_broken_mend_one() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let st = c.mend("hand_axe", &Bag::new()).unwrap().0.station.clone().unwrap();
    let kind = c.buildings.iter().find(|(_, d)| d.station.as_deref() == Some(st.as_str())).unwrap().0.clone();
    let (place, f) = (w.characters["edda"].place.clone(), w.characters["edda"].faction.clone());
    w.places.get_mut(&place).unwrap().buildings.push(Building { id: 990, kind, ..Default::default() });
    let store = w.factions.get_mut(&f).unwrap();
    store.home = place;
    store.stockpile.insert("broken_hand_axe".into(), 1);
    let e = w.characters.get_mut("edda").unwrap();
    e.inventory = Bag::from([("broken_hand_axe".into(), 1)]);
    e.skills.insert("smithing".into(), 10000.0);
    begin(&mut w, &c, "edda", Action::Scrap { item: "broken_hand_axe".into() }, "", &mut log).unwrap();
    w.characters.get_mut("edda").unwrap().activity = None;
    begin(&mut w, &c, "edda", Action::Mend { item: "broken_hand_axe".into() }, "", &mut log).unwrap();
    assert!(w.characters["edda"].inventory.get("hand_axe") == Some(&1));
}

#[test]
// Bug: Beard, the best smith, beside his people's forge, was told 6 times to buy iron mail he
// could not pay for, never to forge it (session 1143): one's own trade's craft here is named first.
fn a_smith_at_a_forge_is_told_to_forge_what_the_store_lacks() {
    let (mut w, c) = world();
    let home = w.factions["ashford"].home.clone();
    w.places.get_mut(&home).unwrap().buildings.push(Building { id: 996, kind: "forge".into(), faction: Some("ashford".into()), level: 1, ..Default::default() });
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.faction, e.profession_skills) = (home, "ashford".into(), vec!["smithing".into()]);
    e.skills.insert("smithing".into(), 10000.0);
    let place = e.place.clone();
    let other = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
    let o = w.characters.get_mut(&other).unwrap();
    (o.place, o.asleep) = (place, false);
    o.inventory.insert("mail".into(), 1);
    let e = where_to_get(&w, &c, &w.characters["edda"], "mail", false);
    assert!(e.starts_with("; iron mail: craft forge_mail"), "{e}");
}

#[test]
// Rule (the user, Nov 30 2026): gear the player sets one is taken up from the people's store or
// one's own home and fought with over a stronger piece, no market takes it, and the dawn armoury does not swap it out.
fn gear_the_voice_sets_is_taken_up_fought_with_and_kept() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    w.places.get_mut(&home).unwrap().buildings.push(Building { id: 996, kind: "forge".into(), faction: Some("ashford".into()), level: 1, ..Default::default() });
    w.factions.get_mut("ashford").unwrap().stockpile = Bag::from([("dagger".to_string(), 1), ("kings_blade".to_string(), 1)]);
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.faction, e.inventory) = (home, "ashford".into(), Bag::from([("sword".to_string(), 1)]));
    e.kit.insert("near".into(), "dagger".into());
    e.kit.insert("shield".into(), "shield".into());
    let at = e.place.clone();
    w.places.get_mut(&at).unwrap().buildings.push(Building { id: 997, kind: "house".into(), owner: Some("edda".into()), level: 1, stash: Bag::from([("shield".to_string(), 1)]), ..Default::default() });
    kit_up(&mut w, &c, &mut log);
    armoury(&mut w, &c, &mut log);
    let e = &w.characters["edda"];
    assert_eq!((e.inventory.get("dagger"), e.lent.get("dagger"), e.inventory.get("kings_blade")), (Some(&1), Some(&1), None));
    assert_eq!(weapons(e, &c)[0], Some("dagger"));
    assert!(worn_kept(&c, e, "dagger"));
    // From one's own home it is one's own, not lent.
    assert_eq!((e.inventory.get("shield"), e.lent.get("shield")), (Some(&1), None));
}

#[test]
// Bug: the armoury handed the Pact's store weapons, forged for a hunt, to members who sold each at
// Bloodbriar's market for 33-75 coins (some 50 in sessions 1332-1409): what it lends no market buys.
fn what_the_armoury_lends_no_market_buys() {
    let (mut w, c) = world();
    let mut log = Log::default();
    crate::economy::open_markets(&mut w, &mut log);
    let home = w.factions["ashford"].home.clone();
    w.places.get_mut(&home).unwrap().buildings.push(Building { id: 996, kind: "forge".into(), faction: Some("ashford".into()), level: 1, ..Default::default() });
    w.factions.get_mut("ashford").unwrap().stockpile = Bag::from([("sword".to_string(), 1)]);
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.faction, e.inventory) = (home, "ashford".into(), Bag::new());
    for o in w.characters.values_mut().filter(|o| o.id != "edda") {
        o.place = "quarry".into();
    }
    armoury(&mut w, &c, &mut log);
    assert_eq!(w.characters["edda"].inventory.get("sword"), Some(&1));
    let sell = Bag::from([("sword".to_string(), 1)]);
    let err = crate::economy::trade(&mut w, &c, "edda", &sell, &Bag::new(), &mut log).unwrap_err();
    assert!(err.contains("lent you"), "{err}");
    // Nor does it spoil the rest of a sale: Father Cain's nine goods went unsold over a lent mail (session 1464).
    w.markets.get_mut(&w.characters["edda"].place.clone()).unwrap().purse = 1000;
    bag_add(&mut w.characters.get_mut("edda").unwrap().inventory, "mail", 2);
    crate::economy::trade(&mut w, &c, "edda", &Bag::from([("sword".to_string(), 1), ("mail".to_string(), 1)]), &Bag::new(), &mut log).unwrap();
    assert_eq!((w.characters["edda"].inventory.get("sword"), w.characters["edda"].inventory.get("mail")), (Some(&1), Some(&1)));
    // Nor does a fellow it is given to sell it (chat note 261.1: Beard gave Pete a lent greataxe, Pete sold it).
    let pete = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
    let here = w.characters["edda"].place.clone();
    let p = w.characters.get_mut(&pete).unwrap();
    (p.place, p.faction) = (here, "ashford".into());
    hand_over(&mut w, &c, "edda", &pete, &sell, &mut log).unwrap();
    let err = crate::economy::trade(&mut w, &c, &pete, &sell, &Bag::new(), &mut log).unwrap_err();
    assert!(err.contains("lent you"), "{err}");
}

#[test]
// Bug: Nick the Neck sold his iron mail for 16 coins and Bob his among odds and ends (sessions
// 1630-1639): the one piece one fights with goes to no market (a second one does, as does what
// one's own trade makes), and a better piece on the market is said to be so.
fn no_market_buys_what_one_fights_with() {
    let (mut w, c) = world();
    let mut log = Log::default();
    crate::economy::open_markets(&mut w, &mut log);
    let home = w.factions["ashford"].home.clone();
    w.markets.get_mut(&home).unwrap().purse = 1000;
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.faction, e.inventory, e.skills) = (home.clone(), "ashford".into(), Bag::from([("dagger".to_string(), 1), ("hide".to_string(), 3)]), Default::default());
    let sell = Bag::from([("dagger".to_string(), 1)]);
    let err = crate::economy::trade(&mut w, &c, "edda", &sell, &Bag::new(), &mut log).unwrap_err();
    assert!(err.contains("you fight with"), "{err}");
    bag_add(&mut w.markets.get_mut(&home).unwrap().stock, "sword", 3);
    let label = crate::economy::market_label(&w, &c, &w.characters["edda"]).unwrap().0;
    assert!(label.contains("sword (better than yours)") && !label.contains("dagger"), "{label}");
    bag_add(&mut w.characters.get_mut("edda").unwrap().inventory, "dagger", 1);
    crate::economy::trade(&mut w, &c, "edda", &sell, &Bag::new(), &mut log).unwrap();
    assert_eq!(w.characters["edda"].inventory.get("dagger"), Some(&1));
}

#[test]
// Bug (chat note 358.1): Adanneon sold the skiff he had just built, first on the market's list, some
// 15 times; one's last boat is offered to no buyer, a second one is, and it still sells by name.
fn the_market_does_not_offer_to_buy_ones_last_ride() {
    let (mut w, c) = world();
    let mut log = Log::default();
    crate::economy::open_markets(&mut w, &mut log);
    let home = w.factions["ashford"].home.clone();
    w.markets.get_mut(&home).unwrap().purse = 1000;
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.faction, e.inventory) = (home, "ashford".into(), Bag::from([("skiff".to_string(), 1), ("sword".to_string(), 2)]));
    let label = |w: &World| crate::economy::market_label(w, &c, &w.characters["edda"]).unwrap().0;
    assert!(!label(&w).contains("fishing skiff") && label(&w).contains("sword"), "{}", label(&w));
    bag_add(&mut w.characters.get_mut("edda").unwrap().inventory, "skiff", 1);
    assert!(label(&w).contains("fishing skiff"), "{}", label(&w));
    crate::economy::trade(&mut w, &c, "edda", &Bag::from([("skiff".to_string(), 2)]), &Bag::new(), &mut log).unwrap();
    assert_eq!(w.characters["edda"].inventory.get("skiff"), None);
    // Bug (session 1503): Iven sold the horse he had tamed, first on the list, saying he would keep it.
    bag_add(&mut w.characters.get_mut("edda").unwrap().inventory, "horse", 1);
    assert!(!label(&w).contains("riding horse"), "{}", label(&w));
}

#[test]
// Bug (chat note 388.1): the Brotherhood's goals and asks bade "keep every fume pot unsold", and its
// thieves sold 14 of them at the top of the market's list; what a line keeps is not offered, what a
// line bids sold still is.
fn the_market_does_not_offer_to_buy_what_ones_goals_keep() {
    let (mut w, c) = world();
    let mut log = Log::default();
    crate::economy::open_markets(&mut w, &mut log);
    let home = w.factions["ashford"].home.clone();
    w.markets.get_mut(&home).unwrap().purse = 1000;
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.faction, e.inventory) = (home, "ashford".into(), Bag::from([("sword".to_string(), 2), ("hide".to_string(), 3)]));
    e.mind.goals = vec![Goal { text: "Keep my swords for the raid on the lair.".into(), ..Default::default() }];
    let label = |w: &World| crate::economy::market_label(w, &c, &w.characters["edda"]).unwrap().0;
    assert!(!label(&w).contains("sword") && label(&w).contains("hide"), "{}", label(&w));
    w.characters.get_mut("edda").unwrap().mind.goals[0].text = "Sell my sword for coin.".into();
    assert!(label(&w).contains("sword"), "{}", label(&w));
}

#[test]
// Bug: Beard and Ted stored their lent greataxes for the Pact's reserve and each dawn the armoury
// lent them back, seven times in session 1557 (chat notes 348.1, 350.1).
fn what_one_puts_back_the_armoury_does_not_lend_again() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    w.places.get_mut(&home).unwrap().buildings.push(Building { id: 996, kind: "forge".into(), faction: Some("ashford".into()), level: 1, ..Default::default() });
    w.factions.get_mut("ashford").unwrap().stockpile = Bag::from([("sword".to_string(), 1)]);
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.faction, e.inventory) = (home, "ashford".into(), Bag::new());
    for o in w.characters.values_mut().filter(|o| o.id != "edda") {
        o.place = "quarry".into();
    }
    armoury(&mut w, &c, &mut log);
    assert_eq!(w.characters["edda"].lent.get("sword"), Some(&1));
    begin(&mut w, &c, "edda", Action::Deposit { items: Bag::from([("sword".to_string(), 1)]) }, "", &mut log).unwrap();
    assert!(w.characters["edda"].lent.is_empty(), "the lent mark goes with it");
    armoury(&mut w, &c, &mut log);
    assert_eq!((w.characters["edda"].inventory.get("sword"), w.factions["ashford"].stockpile.get("sword")), (None, Some(&1)));
}

#[test]
// Bug: asking a market to buy more than one has (the count on one's stall or the people's store,
// or a price) failed outright: 21 failed sales in session 1419. One sells what one has.
fn selling_more_than_one_has_sells_what_one_has() {
    let (mut w, c) = world();
    let mut log = Log::default();
    crate::economy::open_markets(&mut w, &mut log);
    let home = w.factions["ashford"].home.clone();
    w.markets.get_mut(&home).unwrap().purse = 1000;
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.faction, e.inventory) = (home, "ashford".into(), Bag::from([("sword".to_string(), 2)]));
    let sell = Bag::from([("sword".to_string(), 90)]);
    crate::economy::trade(&mut w, &c, "edda", &sell, &Bag::new(), &mut log).unwrap();
    assert_eq!(w.characters["edda"].inventory.get("sword"), None);
    // What lies only in the people's store is sold for them, into the treasury (session 1596: the
    // Brotherhood sold common iron and grave gold "to bank the coins", 7 failed, 13 withdrawals).
    w.factions.get_mut("ashford").unwrap().stockpile = Bag::from([("sword".to_string(), 3)]);
    let (coins, treasury) = (w.characters["edda"].coins, w.factions["ashford"].treasury);
    crate::economy::trade(&mut w, &c, "edda", &sell, &Bag::new(), &mut log).unwrap();
    assert_eq!((w.factions["ashford"].stockpile.get("sword"), w.characters["edda"].coins), (None, coins));
    assert!(w.factions["ashford"].treasury > treasury);
}

#[test]
// Rule: only a building worn to nothing and unused for RUIN_DAYS falls; work or mending keeps it,
// and a storehouse at its people's home stands regardless; so does a harbour, which ships use
// (all six harbours in w1 fell by session 1514).
fn a_worn_unused_building_falls_to_ruin() {
    let (mut w, c) = world();
    w.tick = RUIN_DAYS * 24 + 100;
    let home = w.factions["ashford"].home.clone();
    let b = |id, kind: &str, used| Building { id, kind: kind.into(), faction: Some("ashford".into()), condition: 0.0, used, ..Default::default() };
    let site = w.places.get_mut(&home).unwrap();
    site.buildings.extend([b(990, "oven", 50), b(991, "oven", w.tick - 24), b(992, "storehouse", 50), b(993, "harbour", 50)]);
    // Rule: what took levels, a path's hall or a dear building never falls to wear (w1 lost nine thieves' guilds, Dec 2026).
    let mut raised = b(994, "oven", 50);
    raised.level = 2;
    site.buildings.extend([raised, b(995, "thieves_guild", 50), b(996, "house", 50)]);
    let fell: Vec<u64> = ruins(&w, &c).into_iter().map(|(_, id)| id).collect();
    assert_eq!(fell, vec![990]);
}

// Rule: a building nobody needs (a second oven, a source unworked for a week) is anyone's to pull
// down, its salvage in the puller's pack; the best one of its kind stays.
#[test]
fn an_idle_building_is_anyones_to_pull_down() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.tick = 1000;
    let home = w.factions["ashford"].home.clone();
    for id in [990, 991] {
        w.places.get_mut(&home).unwrap().buildings.push(Building { id, kind: "oven".into(), faction: Some("ashford".into()), ..Default::default() });
    }
    let at = |w: &World, id: u64| w.places[&home].buildings.iter().find(|b| b.id == id).cloned().unwrap();
    assert!(idle(&w, &c, &home, &at(&w, 990)).is_none());
    assert!(idle(&w, &c, &home, &at(&w, 991)).is_some());
    let m = w.characters.get_mut("mordekai").unwrap();
    (m.place, m.inventory) = (home.clone(), Bag::new());
    begin(&mut w, &c, "mordekai", Action::Demolish { building: 991 }, "", &mut log).unwrap();
    assert!(!w.places[&home].buildings.iter().any(|b| b.id == 991));
    assert!(!w.characters["mordekai"].inventory.is_empty());
    assert!(w.characters["edda"].mind.relations["mordekai"].trust < 0);
    // A well unworked for a week.
    let well = Building { id: 992, kind: "well".into(), faction: Some("ashford".into()), ..Default::default() };
    let mut r = Resource { def: c.buildings["well"].resource.clone().unwrap(), building: Some(992), found: false, used: 500, sown: 0 };
    w.places.get_mut(&home).unwrap().buildings.push(well.clone());
    w.places.get_mut(&home).unwrap().resources.push(r.clone());
    assert!(idle(&w, &c, &home, &well).is_some());
    r.used = 990;
    w.places.get_mut(&home).unwrap().resources.retain(|x| x.building != Some(992));
    w.places.get_mut(&home).unwrap().resources.push(r);
    assert!(idle(&w, &c, &home, &well).is_none());
}

// Rule: one takes an empty home of one's people free, one each, and keeps a stash in it that
// goes back to one's people when one leaves them; a people holding all in common has no homes.
#[test]
fn a_home_of_ones_own_keeps_a_stash() {
    let (mut w, mut c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    for id in [995, 996] {
        w.places.get_mut(&home).unwrap().buildings.push(Building { id, kind: "house".into(), faction: Some("ashford".into()), ..Default::default() });
    }
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.inventory, e.coins) = (home.clone(), Bag::new(), 50);
    begin(&mut w, &c, "edda", Action::Acquire { building: 995 }, "", &mut log).unwrap();
    assert!(begin(&mut w, &c, "edda", Action::Acquire { building: 996 }, "", &mut log).unwrap_err().contains("one each"));
    let coins = |n: u32| Bag::from([(COINS.to_string(), n)]);
    begin(&mut w, &c, "edda", Action::Stash { put: coins(40), take: Bag::new() }, "", &mut log).unwrap();
    assert_eq!(home_of(&w, &c, "edda").unwrap().1.stash[COINS], 40);
    // Sessions 1004-1026: Will put away his wheat and put it again some 30 times, his plan unchanged
    // (Jaquki his 11,020 coins, session 1299).
    w.characters.get_mut("edda").unwrap().mind.plan = "put the coins away".into();
    let err = begin(&mut w, &c, "edda", Action::Stash { put: coins(40), take: Bag::new() }, "", &mut log).unwrap_err();
    assert!(err.contains("storing is done") && w.characters["edda"].mind.plan.is_empty(), "{err}");
    w.places.get_mut(&home).unwrap().buildings.iter_mut().find(|b| b.id == 995).unwrap().stash.insert("bread".into(), 5);
    let before = w.factions["ashford"].stockpile.get("bread").copied().unwrap_or(0);
    // Chat note 242.1: a dead owner's sites kept their name, so they would stand as the dead one's.
    w.places.get_mut(&home).unwrap().sites.push(Site { id: 997, kind: "house".into(), faction: Some("ashford".into()), started_by: "edda".into(), work_done: 0.0, work_needed: 9.0, upgrade: None, owner: Some("edda".into()), needed: Bag::new(), materials: 0, hands: vec![], purse: 0, cost: Bag::new() });
    release(&mut w, "edda");
    assert_eq!(w.factions["ashford"].stockpile["bread"], before + 5);
    assert!(w.places[&home].sites.iter().all(|s| s.owner.is_none()));
    c.creeds.insert("ashford".into(), serde_json::from_value(json!({"text": "", "shared_goods": true})).unwrap());
    assert!(begin(&mut w, &c, "aldric", Action::Acquire { building: 996 }, "", &mut log).is_err());
}

// Rule: only coins are stashed; goods at home are one pile with the pack, which the engine packs
// and unpacks (every stash in sessions 1297-1306 was of coins).
#[test]
fn goods_are_not_stashed() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    w.places.get_mut(&home).unwrap().buildings.push(Building { id: 995, kind: "house".into(), level: 1, faction: Some("ashford".into()), owner: Some("edda".into()), ..Default::default() });
    let edda = w.characters.get_mut("edda").unwrap();
    edda.place = home;
    bag_add(&mut edda.inventory, "plank", 2);
    let err = begin(&mut w, &c, "edda", Action::Stash { put: Bag::from([("plank".to_string(), 2)]), take: Bag::new() }, "", &mut log).unwrap_err();
    assert!(err.contains("only coins"), "{err}");
}

// Rule: leaving home, what one names to carry comes from one's people's store when it is not one's own:
// a sixth of w1's withdrawals were followed by a craft that draws on the store anyway (sessions 1297-1306),
// and carrying common goods away took a withdrawal first.
#[test]
fn leaving_carries_from_the_store() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.inventory, e.activity) = (home.clone(), Bag::new(), None);
    bag_add(&mut w.factions.get_mut("ashford").unwrap().stockpile, "plank", 9);
    let to = w.places.keys().find(|p| **p != home && w.route(&home, p, "edda").is_some()).unwrap().clone();
    begin(&mut w, &c, "edda", Action::Move { to, carry: Bag::from([("plank".to_string(), 6)]) }, "", &mut log).unwrap();
    assert_eq!(w.characters["edda"].inventory.get("plank"), Some(&6));
    assert_eq!(w.factions["ashford"].stockpile["plank"], 3);
    assert!(log.events.iter().any(|e| e.kind == "withdraw"), "the store's goods leave as a withdrawal");
}

// Session 651: Will and Nick put the same wheat into the stockpile and took it out 27 times.
#[test]
fn what_went_into_the_stockpile_stays_a_while() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    let edda = w.characters.get_mut("edda").unwrap();
    edda.place = home;
    edda.inventory.insert("plank".into(), 7);
    begin(&mut w, &c, "edda", Action::Deposit { items: Bag::from([("plank".to_string(), 7)]) }, "", &mut log).unwrap();
    w.characters.get_mut("edda").unwrap().activity = None;
    assert!(begin(&mut w, &c, "edda", Action::Withdraw { items: Bag::from([("plank".to_string(), 7)]) }, "", &mut log).unwrap_err().contains("leave it there"));
    // Session 690: only the 7 stay; Pete stored 20 planks and was refused the 100 he meant to haul.
    bag_add(&mut w.factions.get_mut("ashford").unwrap().stockpile, "plank", 20);
    let before = w.factions["ashford"].stockpile["plank"];
    begin(&mut w, &c, "edda", Action::Withdraw { items: Bag::from([("plank".to_string(), 10)]) }, "", &mut log).unwrap();
    assert_eq!(w.factions["ashford"].stockpile["plank"], before - 3);
}

// Rule: the treasury buys only what the store lacks and one brings in: what one took out of the
// store and puts back, even a day later, is not paid, or a store of 9 wheat pays out daily for nothing.
#[test]
fn the_store_buys_what_it_lacks_but_not_its_own_goods_back() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    let f = w.factions.get_mut("ashford").unwrap();
    (f.treasury, f.stockpile) = (1000, Bag::from([("wheat".to_string(), 6)]));
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.activity, e.inventory, e.coins) = (home.clone(), None, Bag::new(), 0);
    begin(&mut w, &c, "edda", Action::Withdraw { items: Bag::from([("wheat".to_string(), 6)]) }, "", &mut log).unwrap();
    w.tick += 30;
    w.characters.get_mut("edda").unwrap().activity = None;
    bag_add(&mut w.characters.get_mut("edda").unwrap().inventory, "wheat", 6);
    begin(&mut w, &c, "edda", Action::Deposit { items: Bag::from([("wheat".to_string(), 12)]) }, "", &mut log).unwrap();
    let p = going_price(&w, &c, "wheat");
    // Six were the store's own; of the six brought, all are bought, as the store held under 10 before.
    assert_eq!(w.characters["edda"].coins, 6 * p);
    assert_eq!(w.factions["ashford"].treasury, 1000 - 6 * p);
    assert!(w.characters["edda"].drawn.is_empty());
}

#[test]
fn a_full_pack_crafts_into_the_home_here() {
    // Session 525: Lord Mordekai, pack full, was refused dressing ashlar at his own home six times.
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    w.places.get_mut(&home).unwrap().buildings.push(Building { id: 995, kind: "house".into(), faction: Some("ashford".into()), owner: Some("edda".into()), ..Default::default() });
    bag_add(&mut w.factions.get_mut("ashford").unwrap().stockpile, "stone", 10);
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.activity) = (home.clone(), None);
    e.skills.insert("building".into(), 100.0);
    e.inventory = Bag::from([("iron_ore".into(), 200)]);
    begin(&mut w, &c, "edda", Action::Craft { recipe: "dress_ashlar".into(), times: 1 }, "", &mut log).unwrap();
    w.tick = w.characters["edda"].activity.as_ref().unwrap().ends;
    complete(&mut w, &c, "edda", &mut log);
    assert_eq!(home_of(&w, &c, "edda").unwrap().1.stash["ashlar"], 1);
    assert!(!w.characters["edda"].inventory.contains_key("ashlar"));
    // Session 1904: with no home of one's own, Will failed to bake beside Bloodbriar's store; it goes there.
    w.places.get_mut(&home).unwrap().buildings.retain(|b| b.id != 995);
    bag_add(&mut w.factions.get_mut("ashford").unwrap().stockpile, "stone", 10);
    w.characters.get_mut("edda").unwrap().activity = None;
    begin(&mut w, &c, "edda", Action::Craft { recipe: "dress_ashlar".into(), times: 1 }, "", &mut log).unwrap();
    w.tick = w.characters["edda"].activity.as_ref().unwrap().ends;
    complete(&mut w, &c, "edda", &mut log);
    assert_eq!(w.factions["ashford"].stockpile["ashlar"], 1);
}

#[test]
fn what_went_home_stays_a_while() {
    // Session 378: Enna carried 444 coins out and back 14 times.
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    w.places.get_mut(&home).unwrap().buildings.push(Building { id: 995, kind: "house".into(), faction: Some("ashford".into()), ..Default::default() });
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.coins) = (home.clone(), 50);
    begin(&mut w, &c, "edda", Action::Acquire { building: 995 }, "", &mut log).unwrap();
    let coins = |n: u32| Bag::from([(COINS.to_string(), n)]);
    begin(&mut w, &c, "edda", Action::Stash { put: coins(30), take: Bag::new() }, "", &mut log).unwrap();
    assert!(begin(&mut w, &c, "edda", Action::Stash { put: Bag::new(), take: coins(30) }, "", &mut log).unwrap_err().contains("the other way"));
    w.tick += 6;
    begin(&mut w, &c, "edda", Action::Stash { put: Bag::new(), take: coins(30) }, "", &mut log).unwrap();
    assert_eq!(w.characters["edda"].coins, 50);
}

// Session 933: Seraphine Vex tried 5 times to store calling birds that stood on her stall, told storing was done;
// sessions 1060-1074: told to take them back first, Beard tried 12 times: storing takes them off the stall.
#[test]
fn storing_what_stands_on_ones_stall_takes_it_off() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    w.characters.get_mut("edda").unwrap().place = home.clone();
    w.stalls.insert("edda".into(), Stall { place: home, name: "Edda's".into(), goods: Bag::from([("stone".to_string(), 23)]), prices: Bag::from([("stone".to_string(), 3)]), till: 0 });
    let before = w.factions["ashford"].stockpile.get("stone").copied().unwrap_or(0);
    begin(&mut w, &c, "edda", Action::Deposit { items: Bag::from([("stone".to_string(), 6)]) }, "", &mut log).unwrap();
    assert_eq!(w.stalls["edda"].goods["stone"], 17);
    assert_eq!(w.factions["ashford"].stockpile["stone"], before + 6);
}

// Session 390: Tobias moved bread between home, pack and stall some 20 times; a stall fills from the pack, then the home here.
// Session 855: Aki, barred from taking back the beeswax he had just stored, failed seven times to stall it: then the stockpile.
#[test]
fn a_stall_fills_from_the_home_here() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    let stash = Bag::from([("bread".to_string(), 8)]);
    w.places.get_mut(&home).unwrap().buildings.push(Building { id: 995, kind: "house".into(), owner: Some("edda".into()), stash, ..Default::default() });
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.inventory) = (home.clone(), Bag::from([("bread".to_string(), 2)]));
    let put = Action::Stall { put: [("bread".to_string(), 7)].into(), prices: [("bread".to_string(), 2)].into(), take: Bag::new(), name: String::new() };
    begin(&mut w, &c, "edda", put, "", &mut log).unwrap();
    assert_eq!(w.stalls["edda"].goods["bread"], 7);
    assert!(!w.characters["edda"].inventory.contains_key("bread"));
    assert_eq!(home_of(&w, &c, "edda").unwrap().1.stash["bread"], 3);
    w.factions.get_mut("ashford").unwrap().stockpile.insert("wood".into(), 10);
    w.characters.get_mut("edda").unwrap().activity = None;
    let put = Action::Stall { put: [("wood".to_string(), 4)].into(), prices: [("wood".to_string(), 1)].into(), take: Bag::new(), name: String::new() };
    begin(&mut w, &c, "edda", put, "", &mut log).unwrap();
    assert_eq!(w.stalls["edda"].goods["wood"], 4);
    assert_eq!(w.factions["ashford"].stockpile["wood"], 6);
}

// Rule: at home one pays from the home's coins and what one earns goes into it; the purse
// stays as it was (394 stash calls in sessions 469-473, coins carried out to spend and back).
#[test]
fn at_home_the_homes_coins_pay_and_earnings_go_home() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    w.places.get_mut(&home).unwrap().buildings.push(Building { id: 995, kind: "house".into(), owner: Some("edda".into()), stash: Bag::from([(COINS.to_string(), 50)]), ..Default::default() });
    w.stalls.insert("aldric".into(), Stall { place: home.clone(), name: "Aldric's".into(), goods: Bag::from([("bread".to_string(), 5)]), prices: Bag::from([("bread".to_string(), 5)]), till: 0 });
    for id in ["edda", "aldric"] {
        w.characters.get_mut(id).unwrap().place = home.clone();
    }
    w.characters.get_mut("edda").unwrap().coins = 3;
    assert!(choices(&w, &c, "edda").iter().any(|ch| ch.label.starts_with("buy here") && ch.label.contains("you have 53")));
    let buy = Action::Buy { items: Bag::from([("bread".to_string(), 2)]), from: "aldric".into() };
    home_purse(&mut w, "edda", |w| begin(w, &c, "edda", buy, "", &mut log)).unwrap();
    let coins = |w: &World| (w.characters["edda"].coins, w.home_coins(&w.characters["edda"]));
    assert_eq!(coins(&w), (3, 40));
    home_purse(&mut w, "edda", |w| w.characters.get_mut("edda").unwrap().coins += 7);
    assert_eq!(coins(&w), (3, 47));
}

// Bug: coins stored in the people's store went to its treasury, where only a council could spend
// them (Ashford 26,577 coins, its people 120, Oct 25). Rule: at home they go into one's own
// chest, which pays what one buys there; a sale at a people's home pays its tax to them.
#[test]
fn stored_coins_stay_ones_own_and_sales_at_home_are_taxed() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    w.stalls.insert("aldric".into(), Stall { place: home.clone(), name: "Aldric's".into(), goods: Bag::from([("bread".to_string(), 5)]), prices: Bag::from([("bread".to_string(), 10)]), till: 0 });
    for id in ["edda", "aldric"] {
        let ch = w.characters.get_mut(id).unwrap();
        (ch.place, ch.faction, ch.activity) = (home.clone(), "ashford".into(), None);
    }
    w.characters.get_mut("edda").unwrap().coins = 60;
    let treasury = w.factions["ashford"].treasury;
    begin(&mut w, &c, "edda", Action::Deposit { items: Bag::from([(COINS.to_string(), 50)]) }, "", &mut log).unwrap();
    assert_eq!((w.characters["edda"].coins, w.characters["edda"].chest[COINS], w.factions["ashford"].treasury), (10, 50, treasury));
    w.characters.get_mut("edda").unwrap().activity = None;
    let buy = Action::Buy { items: Bag::from([("bread".to_string(), 2)]), from: "aldric".into() };
    home_purse(&mut w, "edda", |w| begin(w, &c, "edda", buy, "", &mut log)).unwrap();
    assert_eq!((w.characters["edda"].coins, w.characters["edda"].chest[COINS]), (10, 30));
    assert_eq!((w.stalls["aldric"].till, w.factions["ashford"].treasury), (18, treasury + 2));
}

// Bug: coins given to one's own people went into one's chest, so no member could fill the
// treasury a council spends (Sherlock, session 717). Rule: given coins go to the treasury.
#[test]
fn coins_given_to_ones_people_fill_the_treasury() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    let ch = w.characters.get_mut("edda").unwrap();
    (ch.place, ch.faction, ch.activity, ch.coins) = (home, "ashford".into(), None, 60);
    let treasury = w.factions["ashford"].treasury;
    begin(&mut w, &c, "edda", Action::Give { to: "ashford".into(), items: Bag::from([(COINS.to_string(), 50)]) }, "", &mut log).unwrap();
    assert_eq!((w.characters["edda"].coins, w.factions["ashford"].treasury), (10, treasury + 50));
    // Bug: coins one no longer had wrapped the purse to four billion (Corvin, session 743).
    let ch = w.characters.get_mut("edda").unwrap();
    (ch.activity, ch.coins) = (None, 0);
    assert!(begin(&mut w, &c, "edda", Action::Give { to: "ashford".into(), items: Bag::from([(COINS.to_string(), 50)]) }, "", &mut log).is_err());
    assert_eq!(w.characters["edda"].coins, 0);
}

// Rule: a toll falls on outsiders coming into a people's home, never on its own (the
// Brotherhood's admission law, chat note 61.1).
#[test]
fn a_toll_is_paid_by_outsiders_only() {
    let (mut w, content) = world();
    let home = w.factions["ashford"].home.clone();
    let f = w.factions.get_mut("ashford").unwrap();
    (f.toll, f.treasury) = (5, 0);
    let other = w.factions.keys().find(|k| *k != "ashford").unwrap().clone();
    for (id, fid, coins) in [("aldric", "ashford", 20), ("edda", other.as_str(), 3)] {
        let ch = w.characters.get_mut(id).unwrap();
        (ch.faction, ch.coins) = (fid.into(), coins);
        pay_toll(&mut w, &content, id, &home);
    }
    assert_eq!((w.characters["aldric"].coins, w.characters["edda"].coins, w.factions["ashford"].treasury), (20, 0, 3));
    // Rule: held land takes the toll only where the people's own watch post stands (session 1202).
    let land = w.places.keys().find(|p| **p != home).unwrap().clone();
    w.places.get_mut(&land).unwrap().owner = Some("ashford".into());
    w.characters.get_mut("edda").unwrap().coins = 10;
    pay_toll(&mut w, &content, "edda", &land);
    assert_eq!(w.characters["edda"].coins, 10);
    w.places.get_mut(&land).unwrap().buildings.push(Building { kind: "watch_post".into(), faction: Some("ashford".into()), ..Default::default() });
    pay_toll(&mut w, &content, "edda", &land);
    assert_eq!(w.characters["edda"].coins, 5);
}

// Bug: the Brotherhood passed a guards motion 5-0 with no inn at the Stair and hired nobody (chat note 16.1).
#[test]
fn a_guards_motion_wants_an_inn_at_home() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    w.places.get_mut(&home).unwrap().buildings.retain(|b| b.kind != "inn");
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.place, edda.faction) = (home.clone(), "ashford".into());
    w.factions.get_mut("ashford").unwrap().treasury = 10_000;
    let guards = Action::Propose { motion: "guards".into(), building: 0, to: String::new(), coins: 2, faction: String::new(), why: "thieves".into(), rule: String::new(), wage: 0, law: String::new(), ask: 0, clauses: Clauses::default() };
    let e = begin(&mut w, &c, "edda", guards, "", &mut log).unwrap_err();
    assert!(e.contains("inn"), "{e}");
}

// Bug: Mikey's guards motion failed four times in session 1308: rule "none" (as the failure told
// him) and "open" were no troop, and {"count":2} beside "coins":500 was read as 500 sellswords.
#[test]
fn a_guards_motion_takes_count_and_none_for_sellswords() {
    let choice = Choice { label: String::new(), template: json!({"verb":"propose","motion":"","why":""}), args: "motion, why, coins, rule" };
    let a = resolve(&choice, &json!({"motion":"guards","why":"x","its_own_fields":{"coins":500,"count":2,"rule":"none"}})).unwrap();
    let Action::Propose { coins, .. } = &a else { panic!("{a:?}") };
    assert_eq!(*coins, 2);
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.place, edda.faction) = (home, "ashford".into());
    w.factions.get_mut("ashford").unwrap().treasury = 10_000;
    for rule in ["none", "open", "sellswords"] {
        let Action::Propose { motion, coins, why, .. } = a.clone() else { unreachable!() };
        let guards = Action::Propose { motion, building: 0, to: String::new(), coins, faction: String::new(), why, rule: rule.into(), wage: 0, law: String::new(), ask: 0, clauses: Clauses::default() };
        let e = begin(&mut w, &c, "edda", guards, "", &mut log).err().unwrap_or_default();
        assert!(!e.contains("no troop") && !e.contains("how many"), "{rule}: {e}");
        w.factions.get_mut("ashford").unwrap().proposals.clear();
        w.characters.get_mut("edda").unwrap().activity = None;
    }
}

// Bug: the Pact's guards motion failed 5 times in session 1317, given coins 1000, 100 or none
// (a sum, not a count); a sum now hires what it buys, up to 10, and none hires one.
#[test]
fn a_guards_motion_reads_a_sum_as_hires() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.place, edda.faction) = (home.clone(), "ashford".into());
    let (_, r) = guard_hire(&c).unwrap();
    if let Some(st) = r.station.as_ref().filter(|st| w.station_level(&home, st, &c) == 0) {
        let b = c.buildings.iter().find(|(_, d)| d.station.as_deref() == Some(st.as_str())).unwrap().0.clone();
        w.places.get_mut(&home).unwrap().buildings.push(Building { id: 996, kind: b, faction: Some("ashford".into()), level: 1, ..Default::default() });
    }
    w.factions.get_mut("ashford").unwrap().treasury = 100_000;
    for (coins, want) in [(1000, 10), (100, 1), (0, 1), (3, 3), (16, 10)] {
        let guards = Action::Propose { motion: "guards".into(), building: 0, to: String::new(), coins, faction: String::new(), why: "x".into(), rule: String::new(), wage: 0, law: String::new(), ask: 0, clauses: Clauses::default() };
        begin(&mut w, &c, "edda", guards, "", &mut log).unwrap();
        let f = w.factions.get_mut("ashford").unwrap();
        assert!(matches!(f.proposals[0].motion, Motion::Guards { count, .. } if count == want), "{coins}: {:?}", f.proposals[0].motion);
        f.proposals.clear();
        w.characters.get_mut("edda").unwrap().activity = None;
    }
}

// Rule: the Old Wyrm is a beast, not a people: no council moves war, peace or treaty with the
// people its hoard is kept as (the user, Nov 10 2026).
#[test]
fn no_council_treats_with_the_wyrm() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.place, edda.faction) = (home, "ashford".into());
    let (foe, name) = w.factions.iter().find(|(k, _)| *k != "ashford").map(|(k, f)| (k.clone(), f.name.clone())).unwrap();
    let beast = w.characters.values().find(|x| x.faction == foe && x.alive).unwrap().id.clone();
    w.characters.get_mut(&beast).unwrap().species = "dragon".into();
    let motion = |m: &str, to: &str| Action::Propose { motion: m.into(), building: 0, to: to.into(), coins: 0, faction: String::new(), why: "x".into(), rule: String::new(), wage: 0, law: String::new(), ask: 0, clauses: Clauses::default() };
    for m in ["war", "peace", "ally", "treaty"] {
        let e = begin(&mut w, &c, "edda", motion(m, &name), "", &mut log).unwrap_err();
        assert!(e.contains("a beast, not a people"), "{m}: {e}");
    }
}

// Bug: Nick put war on "Ashford Folk" under to, and Jack "break" with no people; each was told the
// council does not vote on war (w1, session 1013).
#[test]
fn a_war_motion_takes_the_people_from_to_or_asks_for_one() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.place, edda.faction) = (home, "ashford".into());
    let (foe, name) = w.factions.iter().find(|(k, _)| *k != "ashford" && crate::wyrm::of_people(&w, k).is_none()).map(|(k, f)| (k.clone(), f.name.clone())).unwrap();
    let motion = |m: &str, to: &str| Action::Propose { motion: m.into(), building: 0, to: to.into(), coins: 0, faction: String::new(), why: "x".into(), rule: String::new(), wage: 0, law: String::new(), ask: 0, clauses: Clauses::default() };
    let e = begin(&mut w, &c, "edda", motion("break", ""), "", &mut log).unwrap_err();
    assert!(e.contains("name the other people") && e.contains(&name), "{e}");
    // Named under to, the people is found: the motion goes on to their standing (here, a war already on).
    let e = begin(&mut w, &c, "edda", motion("war", &name), "", &mut log).err().unwrap_or_default();
    assert!(!e.contains("votes only on"), "{e}");
    // Bug: Adanneon's peace named no people and taught him motions need ids (session 1300):
    // peace with no people named goes to the one people at war with ours.
    for f in w.factions.values_mut() {
        f.hostile.clear();
    }
    let ours = w.factions.get_mut("ashford").unwrap();
    (ours.hostile, ours.proposals) = (vec![foe.clone()], vec![]);
    begin(&mut w, &c, "edda", motion("peace", ""), "", &mut log).unwrap();
    assert!(w.factions["ashford"].proposals.iter().any(|p| matches!(&p.motion, Motion::Peace { faction, .. } if *faction == foe)));
    // Bug: Jack's and Archeon's war named the Brotherhood only in its why (sessions 1520-1544).
    for f in w.factions.values_mut() {
        (f.hostile, f.proposals) = (vec![], vec![]);
    }
    let war = Action::Propose { motion: "war".into(), building: 0, to: String::new(), coins: 0, faction: String::new(), why: format!("{name} must be declared an enemy"), rule: String::new(), wage: 0, law: String::new(), ask: 0, clauses: Clauses::default() };
    begin(&mut w, &c, "edda", war, "", &mut log).unwrap();
    assert!(w.factions["ashford"].proposals.iter().any(|p| matches!(&p.motion, Motion::War { faction } if *faction == foe)));
}

// Rule (grand strategy, Nov 10 2026): a council sets a lever of the realm by motion; one that could
// not be carried out is refused when put, and one passed is set.
#[test]
fn a_council_sets_a_realm_lever_by_motion() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.place, edda.faction) = (home, "ashford".into());
    let motion = |m: &str, rule: &str| Action::Propose { motion: m.into(), building: 0, to: String::new(), coins: 0, faction: String::new(), why: "x".into(), rule: rule.into(), wage: 0, law: String::new(), ask: 0, clauses: Clauses::default() };
    let e = begin(&mut w, &c, "edda", motion("produce", "moonbeams=more"), "", &mut log).unwrap_err();
    assert!(e.contains("no good called") && e.contains("iron_ore=more"), "{e}");
    assert!(w.factions["ashford"].proposals.is_empty() && w.factions["ashford"].produce.is_empty(), "the trial on a copy sets nothing");
    begin(&mut w, &c, "edda", motion("produce", "wheat=more"), "", &mut log).unwrap();
    let id = w.factions["ashford"].proposals[0].id;
    assert_eq!(motion_text(&w, &c, &w.factions["ashford"].proposals[0].motion), "have its works make more Wheat".to_lowercase().replace("wheat", &c.item_name("wheat")));
    settle_motions(&mut w, &c, "ashford", &BTreeMap::from([(id, (5, 0))]), &mut log);
    assert_eq!(w.factions["ashford"].produce.get("wheat"), Some(&1));
    // Bug: Fuocanti's "sea_salt=sell 10" was normed to "sell_10" and failed 5 of 5 (session 1593).
    w.characters.get_mut("edda").unwrap().activity = None;
    let m = normalize(&w, &c, motion("trade", "wheat=sell 10"));
    begin(&mut w, &c, "edda", m, "", &mut log).unwrap();
}

// Bug: the League asked guards for wagons 2 and 3 sixteen times (sessions 2239-2252), the wagon only in
// why or under motion guards, and every motion failed: the words name the wagon and the upgrade.
#[test]
fn a_wagon_motion_is_read_from_its_words() {
    let ws: Vec<crate::state::Wagon> = (1..=3).map(|id| crate::state::Wagon { id, guards: if id == 1 { 2 } else { 1 }, ..Default::default() }).collect();
    assert_eq!(wagon_rule(&ws, "guards", "", "Protect wagon three with guards.").as_deref(), Some("3=guards"));
    assert_eq!(wagon_rule(&ws, "wagon", "", "Set the rule for wagon three to 1=guards").as_deref(), Some("3=guards"));
    assert_eq!(wagon_rule(&ws, "guards", "", "We need protection for our exposed wagon").as_deref(), Some("2=guards"));
    assert_eq!(wagon_rule(&ws, "guards", "", "thieves at the store"), None, "sellswords stay sellswords");
}

// Bug: Sherlock, the Wardens' last, passed 49 guard hires that hired nobody, his store without the bread a
// sellsword asks (w1, Day 2900); the Brotherhood, 384k coins, failed 38 guards motions so (sessions 1033-1034).
// Rule: what the store lacks the treasury buys in at twice its going price.
#[test]
fn a_guards_motion_buys_in_what_the_store_lacks() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let Some((_, r)) = guard_hire(&c) else { return };
    let Some((item, _)) = r.inputs.iter().find(|(k, _)| *k != COINS) else { return };
    let home = w.factions["ashford"].home.clone();
    if let Some(st) = &r.station {
        if w.station_level(&home, st, &c) == 0 {
            let b = c.buildings.iter().find(|(_, d)| d.station.as_deref() == Some(st.as_str())).unwrap().0.clone();
            w.places.get_mut(&home).unwrap().buildings.push(Building { id: 996, kind: b, faction: Some("ashford".into()), level: 1, ..Default::default() });
        }
    }
    let f = w.factions.get_mut("ashford").unwrap();
    (f.treasury, f.governance) = (10_000, "council".into());
    f.stockpile.remove(item);
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.place, edda.faction) = (home.clone(), "ashford".into());
    let guards = Action::Propose { motion: "guards".into(), building: 0, to: String::new(), coins: 2, faction: String::new(), why: "thieves".into(), rule: String::new(), wage: 0, law: String::new(), ask: 0, clauses: Clauses::default() };
    let price = hire_price(&w, &c, "ashford", r);
    assert!(price > r.inputs[COINS], "{price}");
    let e = begin(&mut w, &c, "edda", guards, "", &mut log).err().unwrap_or_default();
    assert!(!e.contains(&c.item_name(item)), "{e}");
    let treasury = w.factions["ashford"].treasury;
    let said = hire_guards(&mut w, &c, "ashford", 1, "", false);
    assert!(said.contains("stand guard"), "{said}");
    assert_eq!(w.factions["ashford"].treasury, treasury - price);
}

// Rule: a treasure kept counts to its people's renown, and given, it wins the one given it by its worth
// (masterworks with no use but their price were made by no master, w1 sessions 740-749); a second of
// a kind counts half and the treasury its square root (the user, Oct 29 2026: no spamming one recipe).
#[test]
fn a_treasure_is_renown_kept_and_trust_given() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let Some((k, d)) = c.items.iter().find(|(_, d)| d.treasure && d.value >= 200) else { return };
    let (k, value) = (k.clone(), d.value);
    bag_add(&mut w.factions.get_mut("ashford").unwrap().stockpile, &k, 2);
    w.factions.get_mut("ashford").unwrap().treasury = 10_000;
    let renown = value + value / 2 + 100 * crate::state::RENOWN_WEALTH;
    assert_eq!(w.renown("ashford", &c), renown);
    let home = w.factions["ashford"].home.clone();
    assert_eq!(w.banner("ashford", &home, &c), (renown / crate::state::RENOWN_BANNER) as i32);
    let here = w.characters["edda"].place.clone();
    w.characters.get_mut("brann").unwrap().place = here;
    bag_add(&mut w.characters.get_mut("edda").unwrap().inventory, &k, 1);
    let before = w.characters["brann"].mind.relations.get("edda").map_or(0, |r| r.trust);
    hand_over(&mut w, &c, "edda", "brann", &Bag::from([(k.clone(), 1)]), &mut log).unwrap();
    assert_eq!(w.characters["brann"].mind.relations["edda"].trust, (before + (value / crate::state::TREASURE_TRUST) as i32).min(5));
}

// Rule: a letter of amends is spent on reading, and wins trust back only up to a fair word,
// or it would be passed on and on, a charm that buys friendship.
#[test]
fn a_letter_of_amends_is_spent_and_stops_at_a_fair_word() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let here = w.characters["edda"].place.clone();
    w.characters.get_mut("brann").unwrap().place = here;
    w.characters.get_mut("brann").unwrap().mind.relations.entry("edda".into()).or_default().trust = -3;
    bag_add(&mut w.characters.get_mut("edda").unwrap().inventory, "amends_letter", 3);
    for _ in 0..3 {
        hand_over(&mut w, &c, "edda", "brann", &Bag::from([("amends_letter".to_string(), 1)]), &mut log).unwrap();
    }
    assert_eq!(w.characters["brann"].mind.relations["edda"].trust, AMENDS_TRUST);
    assert_eq!(w.characters["brann"].inventory.get("amends_letter").copied().unwrap_or(0), 0);
}

// Bug: Bloodbriar had to raise a well beside its spring to build at all; the well stood unused and fell (chat note 4.1).
#[test]
fn a_spring_serves_as_a_well() {
    let (w, c) = world();
    let edda = &w.characters["edda"];
    assert!(w.has_required("bloodbriar", "well", &c));
    assert!(spare_yield(&w, &c, "bloodbriar", "well").contains("spring"));
    assert!(!build_blocker(&w, &c, edda, "bloodbriar", "tannery").unwrap_or_default().contains("well"));
}

// Session 381: Elspeth carried 60 hive frames out of her home and back 13 times to build beside it.
#[test]
fn building_and_crafting_draw_on_ones_home_here() {
    let (mut w, c) = world();
    let home = w.factions["ashford"].home.clone();
    w.factions.get_mut("ashford").unwrap().stockpile.remove("plank");
    let stash = Bag::from([("plank".to_string(), 4)]);
    w.places.get_mut(&home).unwrap().buildings.push(Building { id: 995, kind: "house".into(), owner: Some("edda".into()), stash, ..Default::default() });
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.inventory) = (home.clone(), Bag::from([("plank".to_string(), 1)]));
    assert!(consume(&mut w, "edda", &Bag::from([("plank".to_string(), 3)])));
    assert_eq!((w.characters["edda"].inventory.get("plank"), w.places[&home].buildings.last().unwrap().stash["plank"]), (None, 2));
    // Session 462: Corvin Slate, told to take out home stone a craft here already counted, did so six times.
    assert!(!crate::view::missing_sources(&w, &c,&w.characters["edda"], "plank").iter().any(|s| s.starts_with("your home")));
}

// Session 738: Archeon bade Ted take 68 plank from the chest beside him twice, told he carried none.
#[test]
fn a_gift_draws_on_ones_chest_at_home() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    w.factions.get_mut("ashford").unwrap().stockpile.remove("plank");
    w.characters.get_mut("brann").unwrap().place = home.clone();
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.inventory, e.chest) = (home, Bag::new(), Bag::from([("plank".to_string(), 5)]));
    let before = w.characters["brann"].inventory.get("plank").copied().unwrap_or(0);
    begin(&mut w, &c, "edda", Action::Give { to: "brann".into(), items: Bag::from([("plank".to_string(), 4)]) }, "", &mut log).unwrap();
    assert_eq!((w.characters["brann"].inventory["plank"], w.characters["edda"].chest["plank"]), (before + 4, 1));
    // Asked for more than pack and chest hold, one gives what there is (Oct 29 2026: the chest was left out of it).
    w.characters.get_mut("edda").unwrap().activity = None;
    begin(&mut w, &c, "edda", Action::Give { to: "brann".into(), items: Bag::from([("plank".to_string(), 3)]) }, "", &mut log).unwrap();
    assert_eq!((w.characters["brann"].inventory["plank"], w.characters["edda"].chest.get("plank").copied().unwrap_or(0)), (before + 5, 0));
}

// Session 1314: Aki owed Raivo 36 wax candles, gave the 9 she carried, 35 on her stall beside her; the debt broke.
#[test]
fn a_gift_draws_on_ones_stall_here() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let place = w.characters["edda"].place.clone();
    w.characters.get_mut("brann").unwrap().place = place.clone();
    w.characters.get_mut("edda").unwrap().inventory = Bag::from([("plank".to_string(), 1)]);
    w.stalls.insert("edda".into(), Stall { place, name: "Edda's".into(), goods: Bag::from([("plank".into(), 5)]), prices: Bag::from([("plank".into(), 3)]), till: 0 });
    let before = w.characters["brann"].inventory.get("plank").copied().unwrap_or(0);
    begin(&mut w, &c, "edda", Action::Give { to: "brann".into(), items: Bag::from([("plank".to_string(), 4)]) }, "", &mut log).unwrap();
    assert_eq!((w.characters["brann"].inventory["plank"], w.stalls["edda"].goods["plank"]), (before + 4, 2));
}

// Session 870: Ilyra stored a grimoire for Seraphine, then could neither take it out nor give it.
#[test]
fn a_gift_at_home_draws_on_the_stockpile() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    w.factions.get_mut("ashford").unwrap().stockpile.insert("plank".into(), 3);
    w.characters.get_mut("brann").unwrap().place = home.clone();
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.inventory, e.chest) = (home, Bag::from([("plank".to_string(), 1)]), Bag::new());
    let before = w.characters["brann"].inventory.get("plank").copied().unwrap_or(0);
    begin(&mut w, &c, "edda", Action::Give { to: "brann".into(), items: Bag::from([("plank".to_string(), 3)]) }, "", &mut log).unwrap();
    assert_eq!((w.characters["brann"].inventory["plank"], w.factions["ashford"].stockpile.get("plank").copied().unwrap_or(0)), (before + 3, 1));
}

// Rule: at home the pack, home and chest are one; coming home the engine unpacks by one's share,
// gear and 3 food kept; a gift at home comes out of the chest; leaving takes what one names to carry
// (14.5% of w1's day decisions moved goods between them, a third failing, sessions 1286-1295).
#[test]
fn home_goods_are_one_pile_unpacked_by_share() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    let far = w.places.keys().find(|p| **p != home && w.route(&home, p, "edda").is_some()).unwrap().clone();
    w.characters.get_mut("brann").unwrap().place = home.clone();
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.activity, e.asleep, e.fettered, e.chest, e.share) = (far, None, false, None, Bag::new(), "half".into());
    e.inventory = Bag::from([("plank".to_string(), 4), ("bread".to_string(), 5), ("dagger".to_string(), 1)]);
    let stock = |w: &World| w.factions["ashford"].stockpile.get("plank").copied().unwrap_or(0);
    let before = stock(&w);
    begin(&mut w, &c, "edda", Action::Move { to: home.clone(), carry: Bag::new() }, "", &mut log).unwrap();
    w.tick = w.characters["edda"].activity.as_ref().unwrap().ends;
    complete(&mut w, &c, "edda", &mut log);
    let e = &w.characters["edda"];
    assert_eq!((e.inventory.get("plank"), e.inventory["bread"], e.inventory["dagger"], e.chest["plank"], stock(&w) - before), (None, 3, 1, 2, 2));
    begin(&mut w, &c, "edda", Action::Give { to: "brann".into(), items: Bag::from([("plank".to_string(), 2)]) }, "", &mut log).unwrap();
    assert!(!w.characters["edda"].chest.contains_key("plank"));
    let to = w.places.keys().find(|p| **p != home && w.route(&home, p, "edda").is_some()).unwrap().clone();
    begin(&mut w, &c, "edda", Action::Move { to, carry: Bag::from([("bread".to_string(), 4)]) }, "", &mut log).unwrap();
    assert_eq!(w.characters["edda"].inventory["bread"], 4, "{:?} {:?} {:?}", w.characters["edda"].chest, w.characters["edda"].inventory, log.events.iter().rev().take(4).map(|e| &e.text).collect::<Vec<_>>());
}

// Session 1455: Artefici set off 29h with no food or water at hunger 48 and died on the road.
#[test]
fn a_road_one_cannot_outlast_is_refused_while_a_nearer_place_can_be_reached() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    let mut far: Vec<(u64, String)> = w.places.keys().filter(|p| **p != home && !w.places[*p].hidden).filter_map(|p| w.route(&home, p, "edda").map(|r| (r.0, p.clone()))).collect();
    far.sort();
    let (hours, to) = far.last().unwrap().clone();
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.asleep, e.activity, e.chest, e.inventory) = (to.clone(), false, None, Bag::new(), Bag::new());
    (e.hunger, e.thirst) = (100.0 - (hours as f32 - 6.0).max(1.0) * 2.5, 0.0);
    e.inventory.insert("water".into(), 3);
    let err = begin(&mut w, &c, "edda", Action::Move { to: home.clone(), carry: Bag::new() }, "", &mut log).unwrap_err();
    assert!(err.contains("carry no food"), "{err}");
    w.characters.get_mut("edda").unwrap().inventory.insert("bread".into(), 3);
    begin(&mut w, &c, "edda", Action::Move { to: home, carry: Bag::new() }, "", &mut log).unwrap();
}

// Session 1404: what was taken from the store went into one's own home on leaving (Archeon's
// 18 bread for the road, 11 of them; 66 times since tick 130000).
#[test]
fn leaving_keeps_what_was_taken_from_the_store() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    w.factions.get_mut("ashford").unwrap().stockpile.insert("plank".into(), 6);
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.asleep, e.activity, e.share, e.chest, e.inventory) = (home.clone(), false, None, String::new(), Bag::new(), Bag::new());
    begin(&mut w, &c, "edda", Action::Withdraw { items: Bag::from([("plank".into(), 4)]) }, "", &mut log).unwrap();
    w.characters.get_mut("edda").unwrap().activity = None;
    let to = w.places.keys().find(|p| **p != home && !w.places[*p].hidden && w.route(&home, p, "edda").is_some()).unwrap().clone();
    begin(&mut w, &c, "edda", Action::Move { to, carry: Bag::new() }, "", &mut log).unwrap();
    assert_eq!(w.characters["edda"].inventory.get("plank"), Some(&4));
}

// Session 705: Will's chest from before his crypt at Bloodbriar could never be opened again.
#[test]
fn a_home_takes_in_the_old_chest_there() {
    let (mut w, c) = world();
    let home = w.factions["ashford"].home.clone();
    w.places.get_mut(&home).unwrap().buildings.push(Building { id: 995, kind: "house".into(), owner: Some("edda".into()), ..Default::default() });
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.coins, e.chest) = (home.clone(), 0, Bag::from([("thatch".to_string(), 4), (COINS.to_string(), 4)]));
    stash(&mut w, &c, "edda", Bag::new(), Bag::from([(COINS.to_string(), 3)]), &mut Log::default()).unwrap();
    assert_eq!((w.characters["edda"].coins, w.characters["edda"].chest.len()), (3, 0));
    let h = w.places[&home].buildings.last().unwrap();
    assert_eq!((h.stash["thatch"], h.stash[COINS]), (4, 1));
}

// Session 266: Brother Malachias stored his food and coin and went begging; a deposit keeps coins
// back. Session 732: Raivo failed 6 times storing his last ham; it goes in, and leaving takes food.
#[test]
fn a_deposit_keeps_coins_back_and_leaving_takes_food() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.asleep, e.activity) = (home.clone(), false, None);
    e.inventory = Bag::from([("bread".into(), 5)]);
    e.coins = 15;
    w.factions.get_mut("ashford").unwrap().treasury = 0;
    begin(&mut w, &c, "edda", Action::Deposit { items: Bag::from([("bread".into(), 5), (COINS.into(), 15)]) }, "", &mut log).unwrap();
    assert_eq!((w.characters["edda"].inventory.get("bread"), w.characters["edda"].coins), (None, KEEP_COINS));
    w.characters.get_mut("edda").unwrap().activity = None;
    let to = w.places.keys().find(|p| **p != home && !w.places[*p].hidden && w.route(&home, p, "edda").is_some()).unwrap().clone();
    begin(&mut w, &c, "edda", Action::Move { to, carry: Bag::new() }, "", &mut log).unwrap();
    assert!(w.characters["edda"].inventory.get("bread").is_some());
}

// Session 504: {"hive_frame": 48} picked up none of the 48 Mara's branded hive frames lying there.
#[test]
fn a_shortened_name_picks_up_what_lies_there() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let here = w.characters["edda"].place.clone();
    w.places.get_mut(&here).unwrap().ground = Bag::from([("masters_sword".into(), 3)]);
    begin(&mut w, &c, "edda", Action::Pickup { items: Bag::from([("sword".into(), 2)]) }, "", &mut log).unwrap();
    assert_eq!(w.characters["edda"].inventory.get("masters_sword"), Some(&2));
    // Session 513: "Rowena's tally board" came as "rowenas_tally_board", and the apostrophe kept it apart.
    begin(&mut w, &c, "edda", Action::Pickup { items: Bag::from([(find_item(&c, "garnet-hilted master's"), 1)]) }, "", &mut log).unwrap();
    assert_eq!(w.characters["edda"].inventory.get("masters_sword"), Some(&3));
    // Session 2187: a kind's name failed on two makers' works of it, a broken one beside them.
    for (i, m) in ["Jaquki", "Pete"].iter().enumerate() {
        w.works.insert(format!("wrights_saw@{}", 950 + i), crate::content::Work { item: "wrights_saw".into(), maker: (*m).into(), tier: 1, ..Default::default() });
    }
    crate::content::know_works(&w.works);
    w.places.get_mut(&here).unwrap().ground = Bag::from([("wrights_saw@950".into(), 1), ("wrights_saw@951".into(), 1), (find_item(&c, "broken wright's damask bow saw"), 1)]);
    begin(&mut w, &c, "edda", Action::Pickup { items: Bag::from([(find_item(&c, "wright's damask bow saw"), 1)]) }, "", &mut log).unwrap();
    assert_eq!(w.places[&here].ground.len(), 2);
}

// Session 2537: Mikey lifted the 27 plank Ted reached for in the same hour, and Ted was told only
// "nothing of that lies on the ground here": the slower hand is told who was quicker.
#[test]
fn the_slower_hand_at_the_ground_is_told_who_was_quicker() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let here = w.characters["edda"].place.clone();
    let other = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
    w.characters.get_mut(&other).unwrap().place = here.clone();
    w.places.get_mut(&here).unwrap().ground = Bag::from([("plank".into(), 5)]);
    begin(&mut w, &c, &other, Action::Pickup { items: Bag::from([("plank".into(), 5)]) }, "", &mut log).unwrap();
    let e = begin(&mut w, &c, "edda", Action::Pickup { items: Bag::from([("plank".into(), 5)]) }, "", &mut log).unwrap_err();
    assert!(e.contains(&w.characters[&other].name), "{e}");
}

// Seraphine Voss failed three crafts under 52 water no store would take (session 930):
// a full pack pours out water past a road's share where it can be drawn again.
#[test]
fn a_full_pack_pours_out_water_by_a_well() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let well = w.places.iter().find(|(_, p)| p.resources.iter().any(|r| r.def.item == "water" && r.def.stock >= 1.0)).unwrap().0.clone();
    let e = w.characters.get_mut("edda").unwrap();
    (e.place, e.inventory) = (well.clone(), Bag::from([("water".into(), 100)]));
    w.places.get_mut(&well).unwrap().ground = Bag::from([("bread".into(), 2)]);
    begin(&mut w, &c, "edda", Action::Pickup { items: Bag::new() }, "", &mut log).unwrap();
    assert_eq!(w.characters["edda"].inventory.get("water"), Some(&KEEP_DRAWN));
    assert_eq!(w.characters["edda"].inventory.get("bread"), Some(&2));
}

// Bug seen in session 22: payments sent as {"to":..,"items":{},"coins":1} failed "no items given";
// in wild session 76 a reeve's withdraw {"items":{},"coins":41} failed the same way.
#[test]
fn coins_beside_items_go_into_the_bag() {
    let give = Choice { label: String::new(), template: json!({"verb":"give","to":"","items":{}}), args: "" };
    let Ok(Action::Give { items, .. }) = resolve(&give, &json!({"to":"brann","items":{},"coins":1})) else { panic!() };
    assert_eq!(items[COINS], 1);
    let withdraw = Choice { label: String::new(), template: json!({"verb":"withdraw","items":{}}), args: "" };
    let Ok(Action::Withdraw { items }) = resolve(&withdraw, &json!({"items":{},"coins":"41"})) else { panic!() };
    assert_eq!(items[COINS], 41);
    // Sessions 1819-1828: pickups of the slain's goods as a list of names or {"28 bread": true}.
    let pickup = Choice { label: String::new(), template: json!({"verb":"pickup","items":{}}), args: "" };
    let Ok(Action::Pickup { items }) = resolve(&pickup, &json!({"items":["1 Bob's gloves","quiver"]})) else { panic!() };
    assert_eq!((items["Bob's gloves"], items["quiver"]), (1, 1));
    let Ok(Action::Pickup { items }) = resolve(&pickup, &json!({"items":{"28 bread":true,"2 water":""}})) else { panic!() };
    assert_eq!((items["bread"], items["water"]), (28, 2));
    // Sessions 2380-2620: {"13": "charcoal"} crossed, and {"all": true} for all there is.
    let Ok(Action::Pickup { items }) = resolve(&pickup, &json!({"items":{"13":"charcoal","2":"stone"}})) else { panic!() };
    assert_eq!((items["charcoal"], items["stone"]), (13, 2));
    let Ok(Action::Pickup { items }) = resolve(&pickup, &json!({"items":{"all":true}})) else { panic!() };
    assert!(items.is_empty());
    // Session 888: Jaquki's and Seraphine's offers sent goods as a list of bags.
    let offer = Choice { label: String::new(), template: json!({"verb":"offer","to":"","give":{},"want":{}}), args: "" };
    let Ok(Action::Offer { give, .. }) = resolve(&offer, &json!({"to":"ilyra","give":[{"coins":30},{"sword":1}],"want":[{"iron hoops":2}]})) else { panic!() };
    assert_eq!((give[COINS], give["sword"]), (30, 1));
    // Sessions 880-891: Mikey's bags came wrapped in "items", Beard's as {"item","count"}.
    let Ok(Action::Offer { give, want, .. }) = resolve(&offer, &json!({"to":"jack","give":{"items":{"iron_shod_wheel":1}},"want":[{"item":"iron ingot","count":2}]})) else { panic!() };
    assert_eq!((give["iron_shod_wheel"], want["iron ingot"]), (1, 2));
    // Session 897: Raivo's wrapped bag had coins beside it, and Jaquki's ballad flag came as a word.
    let Ok(Action::Offer { give, .. }) = resolve(&offer, &json!({"to":"beard","give":{"items":{"tanned_leather":2},"coins":30},"want":{}})) else { panic!() };
    assert_eq!((give["tanned_leather"], give[COINS]), (2, 30));
    let perform = Choice { label: String::new(), template: json!({"verb":"perform","act":"","of":"","mock":false}), args: "" };
    let Ok(Action::Perform { mock, .. }) = resolve(&perform, &json!({"of":"vex","act":"a song","mock":"true"})) else { panic!() };
    assert!(mock);
    // Session 978: Aki's mock was the jeer itself, others' "" or "no".
    let Ok(Action::Perform { mock, .. }) = resolve(&perform, &json!({"of":"vex","act":"a song","mock":"they tread the wet stones like drunk gulls"})) else { panic!() };
    assert!(mock);
    let Ok(Action::Perform { mock, .. }) = resolve(&perform, &json!({"of":"vex","act":"a song","mock":"no"})) else { panic!() };
    assert!(!mock);
}

// Bug seen in session 29: Mordekai's {"building": "#1056"} could not be understood.
#[test]
fn ids_sent_as_strings_are_numbers() {
    let ch = Choice { label: String::new(), template: json!({"verb":"demolish","building":0}), args: "" };
    let Ok(Action::Demolish { building }) = resolve(&ch, &json!({"building":"#1056"})) else { panic!() };
    assert_eq!(building, 1056);
    // Session 45: the upgrade option lists "mill #304", and models sent that whole label.
    let Ok(Action::Demolish { building }) = resolve(&ch, &json!({"building":"mill #304"})) else { panic!() };
    assert_eq!(building, 304);
    // Session 2500: a foundation takes a kind, and "counting_house #171720" failed as an integer.
    let ch = Choice { label: String::new(), template: json!({"verb":"build","building":""}), args: "building" };
    let Ok(Action::Build { building, .. }) = resolve(&ch, &json!({"building":"counting_house #171720"})) else { panic!() };
    assert_eq!(building, "counting_house");
    // Session 2588: Jack's bare "#140820" became '' and failed as "no building type ''"; build reads the number.
    let Ok(Action::Build { building, .. }) = resolve(&ch, &json!({"building":"#140820"})) else { panic!() };
    assert_eq!(building.trim_start_matches('#'), "140820");
    // Session 888: Jack joined a band with its whole label, "#43106 nick's against ilyra".
    let ch = Choice { label: String::new(), template: json!({"verb":"band","join":0}), args: "join" };
    let Ok(Action::Band { join, .. }) = resolve(&ch, &json!({"join":"#43106 nick's against ilyra"})) else { panic!() };
    assert_eq!(join, 43106);
    // Session 1331: Archeon, Roadman George and Mikey named the band as "id" or "band", not "join".
    let Ok(Action::Band { join, .. }) = resolve(&ch, &json!({"id":"#66831"})) else { panic!() };
    assert_eq!(join, 66831);
    let Ok(Action::Band { join, .. }) = resolve(&ch, &json!({"band":66831})) else { panic!() };
    assert_eq!(join, 66831);
    // Sessions 1453-1484 (chat note 183.1): the band's number came as "to" and as "".
    let Ok(Action::Band { join, .. }) = resolve(&ch, &json!({"to":75008})) else { panic!() };
    assert_eq!(join, 75008);
    let Ok(Action::Band { join, .. }) = resolve(&ch, &json!({"":"#74486"})) else { panic!() };
    assert_eq!(join, 74486);
    // Session 2264: Artefici's {"target": 148784} failed as "expected a string" (13 such by then).
    let Ok(Action::Band { target, .. }) = resolve(&ch, &json!({"target":148784})) else { panic!() };
    assert_eq!(target, "#148784");
    // Sessions 1347-1350: {"kind": 0} failed 6 minion orders; {"put": 2743} and {"back": {"coins": 1}} failed Beard.
    let ch = Choice { label: String::new(), template: json!({"verb":"command","order":"","place":"","item":"","count":0}), args: "order" };
    let Ok(Action::Command { kind, .. }) = resolve(&ch, &json!({"order":"gather","item":"stone","count":0,"kind":0})) else { panic!() };
    assert_eq!(kind, "");
    let Ok(Action::Command { kind, .. }) = resolve(&ch, &json!({"order":"gather","item":"stone","count":0,"kind":"all"})) else { panic!() };
    assert_eq!(kind, "");
    // Sessions 2150-2156: {"kind": 1} lost three minion orders.
    let Ok(Action::Command { kind, .. }) = resolve(&ch, &json!({"order":"gather","item":"plank","count":1,"kind":1})) else { panic!() };
    assert_eq!(kind, "");
    let ch = Choice { label: String::new(), template: json!({"verb":"stash","put":{},"take":{}}), args: "put" };
    let Ok(Action::Stash { put, .. }) = resolve(&ch, &json!({"put":2743})) else { panic!() };
    assert_eq!(put.get(COINS), Some(&2743));
    // Sessions 1490-1524: a bare {"coins": 68} or {"n": 68} failed "put coins away" some 25 times.
    let Ok(Action::Stash { put, .. }) = resolve(&ch, &json!({"n":68})) else { panic!() };
    assert_eq!(put.get(COINS), Some(&68));
    let ch = Choice { label: "take coins out of your chest (40 in it)".into(), ..ch };
    let Ok(Action::Stash { take, .. }) = resolve(&ch, &json!({"coins":10})) else { panic!() };
    assert_eq!(take.get(COINS), Some(&10));
    let ch = Choice { label: String::new(), template: json!({"verb":"lend","to":"","coins":0,"back":0}), args: "to" };
    let Ok(Action::Lend { back, .. }) = resolve(&ch, &json!({"to":"handyman","coins":1,"back":{"coins":1}})) else { panic!() };
    assert_eq!(back, 1);
    // Session 894: Garrick named the building to repair by its kind, "watch post".
    let label = "repair a building here: bread oven #38881 45% (an hour takes 3 stone, 1 wood); watch post #41583 62% (an hour takes 1 plank)".to_string();
    let ch = Choice { label, template: json!({"verb":"repair","building":0,"hours":1}), args: "building, hours" };
    let Ok(Action::Repair { building, .. }) = resolve(&ch, &json!({"building":"watch_post"})) else { panic!() };
    assert_eq!(building, 41583);
    // Session 186: Nella and Hester sent "#8420" to call off their orders.
    let ch = Choice { label: String::new(), template: json!({"verb":"unorder","order":0}), args: "order (#id)" };
    let Ok(Action::Unorder { order }) = resolve(&ch, &json!({"order":"#8420"})) else { panic!() };
    assert_eq!(order, 8420);
    // Session 1644: Bennet sent {} for his one order #86513.
    let ch = Choice { label: String::new(), template: json!({"verb":"unorder","order":86513}), args: "order (#id)" };
    let Ok(Action::Unorder { order }) = resolve(&ch, &json!({})) else { panic!() };
    assert_eq!(order, 86513);
    // Sessions 2290-2560: a refused field is tried in other shapes; Vaelith's two ids failed a call-off.
    let Ok(Action::Unorder { order }) = resolve(&ch, &json!({"order":["#159959","#159968"]})) else { panic!() };
    assert_eq!(order, 159959);
}

// Bug found in review: "vel" (the faction) resolved to Lord Mordekai Vel.
#[test]
fn faction_id_means_the_stockpile() {
    let (w, c) = world();
    let a: Action = serde_json::from_str(r#"{"verb":"give","to":"vel","items":{"bones":1}}"#).unwrap();
    let Action::Give { to, .. } = normalize(&w, &c, a) else { panic!() };
    assert_eq!(to, "vel");
}

// Rule: lockpicks open a stockpile for five handfuls, not a pack; a
// padlock turns away a thief without them, and the picking breaks it.
#[test]
fn lockpicks_open_a_stockpile() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["vel"].home.clone();
    w.factions.get_mut("vel").unwrap().stockpile.extend([("bones".into(), 30), ("padlock".into(), 1)]);
    for o in w.characters.values_mut() {
        o.asleep = true;
    }
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.place, edda.asleep) = (home, false);
    let steal = || Action::Steal { from: "vel".into(), items: Bag::from([("bones".to_string(), 20)]) };
    assert!(begin(&mut w, &c, "edda", steal(), "", &mut log).is_err());
    let one = Action::Steal { from: "vel".into(), items: Bag::from([("bones".to_string(), 1)]) };
    assert!(begin(&mut w, &c, "edda", one, "", &mut log).is_err());
    // A holding lock snaps a pick since session 1426, so one pick made this test fail at random.
    w.characters.get_mut("edda").unwrap().inventory = Bag::from([("picks".to_string(), 50)]);
    // A lock may hold; tried again, it gives.
    while !w.characters["edda"].inventory.contains_key("bones") {
        let e = w.characters.get_mut("edda").unwrap();
        (e.stole, e.activity) = (0, None);
        begin(&mut w, &c, "edda", steal(), "", &mut log).unwrap();
    }
    assert_eq!(w.characters["edda"].inventory.get("bones"), Some(&20));
    assert_eq!(w.factions["vel"].stockpile.get("padlock").copied().unwrap_or(0), 0);
}

// Rule: a lord's keep is stolen from by its kind's id, and a woken lord never kills the thief
// (the Reeve's dragged relics lay out of reach of all but a band, sessions 1116-1121).
#[test]
fn a_thief_lifts_from_a_lords_keep() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let place = w.characters["edda"].place.clone();
    let mut m = Creature::new(w.new_id(), "drowned_reeve", None, &place);
    m.carrying = Bag::from([("bones".to_string(), 1)]);
    w.creatures.push(m);
    let mut out = Vec::new();
    crime_choices(&w, &c, &w.characters["edda"], &mut out);
    assert!(out.iter().any(|o| o.label.contains("drowned_reeve (its keep:")));
    while w.creatures.iter().any(|m| m.kind == "drowned_reeve" && !m.carrying.is_empty()) {
        let e = w.characters.get_mut("edda").unwrap();
        (e.stole, e.activity, e.health) = (0, None, 100.0);
        begin(&mut w, &c, "edda", Action::Steal { from: "Drowned_Reeve".into(), items: Bag::new() }, "", &mut log).unwrap();
        assert!(w.characters["edda"].alive);
    }
    assert_eq!(w.characters["edda"].inventory.get("bones"), Some(&1));
}

// Rule: a hideout hides its people at its place from outsiders, not from
// each other, and its people's store there from thieves.
#[test]
fn a_hideout_hides_its_people_and_store() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["vel"].home.clone();
    let vels: Vec<String> = w.characters.values().filter(|o| o.faction == "vel").map(|o| o.id.clone()).take(2).collect();
    for id in vels.iter().chain(["edda".to_string()].iter()) {
        w.characters.get_mut(id).unwrap().place = home.clone();
    }
    w.places.get_mut(&home).unwrap().buildings.push(Building { id: 999, kind: "hideout".into(), faction: Some("vel".into()), ..Default::default() });
    w.factions.get_mut("vel").unwrap().stockpile.insert("bones".into(), 30);
    assert!(present(&w, "edda").iter().all(|o| o.faction != "vel"));
    assert!(present(&w, &vels[0]).iter().any(|o| o.id == vels[1]) && present(&w, &vels[0]).iter().any(|o| o.id == "edda"));
    // Nor do the prompt's hints, its store line or the mirror show them (Oct 29 2026: all three did).
    w.characters.get_mut(&vels[0]).unwrap().inventory.insert("bread".into(), 3);
    w.characters.get_mut("edda").unwrap().hunger = 80.0;
    let prompt = crate::view::day_prompt(&w, &c, &w.characters["edda"], &choices(&w, &c, "edda"));
    assert!(!prompt.contains(&w.characters[&vels[0]].name) && !prompt.contains("30 bone"), "{prompt}");
    let fog = crate::fog::view(&w, &serde_json::to_value(&w).unwrap(), &crate::fog::Eyes::of(&w, Some("ashford")));
    assert!(fog["characters"][&vels[0]].get("place").is_none());
    let steal = Action::Steal { from: "vel".into(), items: Bag::from([("bones".to_string(), 1)]) };
    assert!(begin(&mut w, &c, "edda", steal, "", &mut log).unwrap_err().contains("hideout"));
    // One who has set off from it is on the road, not hidden (session 1008: Voss "nowhere to be seen").
    assert!(not_here(&w, "edda", &vels[0]).contains("nowhere"));
    w.characters.get_mut(&vels[0]).unwrap().activity = Some(Activity { action: Action::Move { to: "ashford".into(), carry: Bag::new() }, label: "travelling to Ashford".into(), started: 0, ends: 5, why: String::new(), pending: Bag::new(), spent: Bag::new(), practice: None, crew: false, crew_size: 0, mentor: false });
    assert!(not_here(&w, "edda", &vels[0]).contains("travelling to Ashford"));
    // Yet one of them who trusts a visitor takes them in there (session 1035: none could join the Brotherhood).
    let v = w.characters.get_mut(&vels[1]).unwrap();
    v.asleep = false;
    v.mind.relations.entry("edda".into()).or_default().trust = 3;
    begin(&mut w, &c, "edda", Action::Defect { to: "vel".into(), oath: "yours".into() }, "", &mut log).unwrap();
    assert_eq!(w.characters["edda"].faction, "vel");
}

// Bug: "Brann Holt does not carry 7 wheat" failed thefts 20 times (session 189); a thief takes what is there.
#[test]
fn a_thief_takes_what_is_there() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let vid = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
    for o in w.characters.values_mut() {
        o.asleep = true;
    }
    let place = w.characters[&vid].place.clone();
    w.characters.get_mut(&vid).unwrap().inventory = Bag::from([("wheat".to_string(), 3)]);
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.place, edda.asleep, edda.inventory) = (place, false, Bag::new());
    begin(&mut w, &c, "edda", Action::Steal { from: vid.clone(), items: Bag::from([("wheat".to_string(), 7)]) }, "", &mut log).unwrap();
    assert_eq!(w.characters["edda"].inventory.get("wheat"), Some(&3));
    assert!(begin(&mut w, &c, "edda", Action::Steal { from: vid, items: Bag::from([("wheat".to_string(), 7)]) }, "", &mut log).is_err());
}

// Bug: "c_crimson_pact" and "c_pact" failed 24 gifts and thefts to the_crimson_pact (ticks 150,000-165,000).
#[test]
fn a_stray_letter_still_names_a_people() {
    let (mut w, _) = world();
    let fid = w.factions.keys().next().unwrap().clone();
    w.factions.get_mut(&fid).unwrap().name = "The Crimson Pact".into();
    assert_eq!(find_faction(&w, "c_t_crimson_pact"), fid);
    assert_eq!(find_faction(&w, "c_pact"), fid);
}

// Rule: only a cloak hides a thief; iron tools do not.
#[test]
fn only_a_cloak_hides() {
    let (mut w, c) = world();
    let edda = w.characters.get_mut("edda").unwrap();
    edda.inventory = Bag::from([("tools".to_string(), 1)]);
    assert!(cloak(edda, &c).is_none());
    edda.inventory.insert("shadow_cloak".into(), 1);
    assert_eq!(cloak(edda, &c).map(|t| t.0), Some("shadow_cloak"));
}

// Rule: fetters keep a captive from travelling, but one wasting with thirst works free (none die bound).
#[test]
fn fetters_hold_until_thirst() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.tick = 24 * 5 + 9;
    let place = w.characters["edda"].place.clone();
    let v = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
    let victim = w.characters.get_mut(&v).unwrap();
    (victim.place, victim.asleep, victim.activity, victim.thirst) = (place, true, None, 20.0);
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.asleep, edda.activity, edda.inventory) = (false, None, Bag::from([("fetters".to_string(), 1)]));
    begin(&mut w, &c, "edda", Action::Fetter { target: v.clone() }, "", &mut log).unwrap();
    let to = w.places.keys().find(|p| **p != w.characters[&v].place && w.route(&w.characters[&v].place, p, &v).is_some()).unwrap().clone();
    let victim = w.characters.get_mut(&v).unwrap();
    victim.asleep = false;
    assert!(begin(&mut w, &c, &v, Action::Move { to: to.clone(), carry: Bag::new() }, "", &mut log).is_err());
    w.characters.get_mut(&v).unwrap().thirst = 90.0;
    assert!(begin(&mut w, &c, &v, Action::Move { to, carry: Bag::new() }, "", &mut log).is_ok());
}

// Bug (Alban, session 1608): Adanneon sailed him to Black Rock Isle, in his company, and left
// while he slept; with no ship he was offered no way off and no going with her when she came back.
#[test]
fn the_marooned_go_with_a_sailor_in_their_company() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let (isle, port) = ("saltmere".to_string(), "ashford".to_string());
    w.routes.retain(|(x, y)| x != &isle && y != &isle);
    w.routes.push((port.clone(), isle.clone()));
    w.lanes.push((port.clone(), isle.clone()));
    let fid = w.characters["edda"].faction.clone();
    let v = w.characters.values().find(|o| o.id != "edda" && !w.is_hostile(&o.faction, &fid)).unwrap().id.clone();
    for id in ["edda", v.as_str()] {
        let x = w.characters.get_mut(id).unwrap();
        (x.place, x.asleep, x.activity, x.fettered) = (isle.clone(), false, None, None);
    }
    w.characters.get_mut(&v).unwrap().inventory.insert("skiff".into(), 1);
    w.characters.get_mut(&v).unwrap().follows = "edda".into();
    assert!(w.marooned("edda") && !w.marooned(&v));
    let opts = choices(&w, &c, "edda");
    assert!(opts.iter().any(|o| o.label.starts_with("go with someone") && o.label.contains(v.as_str())), "{:?}", opts.iter().map(|o| &o.label).collect::<Vec<_>>());
    begin(&mut w, &c, "edda", Action::Follow { target: v.clone() }, "", &mut log).unwrap();
    assert!(w.characters["edda"].follows == v && w.characters[&v].follows.is_empty(), "the sailor leads");
}

// Rule: a company sets off with the one it goes with, the same road and hours, and one who sets
// off alone leaves the company (Ted and Nick agreed to go to Vel together and never did, session 682).
#[test]
fn a_company_sets_off_with_its_leader() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.tick = 24 * 5 + 9;
    let place = w.characters["edda"].place.clone();
    let fid = w.characters["edda"].faction.clone();
    let v = w.characters.values().find(|o| o.id != "edda" && !w.is_hostile(&o.faction, &fid)).unwrap().id.clone();
    for id in ["edda", v.as_str()] {
        let x = w.characters.get_mut(id).unwrap();
        (x.place, x.asleep, x.activity, x.fettered) = (place.clone(), false, None, None);
    }
    begin(&mut w, &c, &v, Action::Follow { target: "edda".into() }, "", &mut log).unwrap();
    assert!(begin(&mut w, &c, "edda", Action::Follow { target: v.clone() }, "", &mut log).is_err());
    let to = w.places.keys().find(|p| **p != place && w.route(&place, p, "edda").is_some()).unwrap().clone();
    begin(&mut w, &c, "edda", Action::Move { to: to.clone(), carry: Bag::new() }, "", &mut log).unwrap();
    let (a, b) = (w.characters["edda"].activity.clone().unwrap(), w.characters[&v].activity.clone().unwrap());
    assert!(matches!(&b.action, Action::Move { to: t, .. } if *t == to) && a.ends == b.ends);
    assert_eq!(w.characters[&v].follows, "edda");
    w.characters.get_mut(&v).unwrap().activity = None;
    let back = place.clone();
    w.characters.get_mut(&v).unwrap().place = to.clone();
    begin(&mut w, &c, &v, Action::Move { to: back, carry: Bag::new() }, "", &mut log).unwrap();
    assert!(w.characters[&v].follows.is_empty());
}

// Rule: a litter bears only the truly hurt, and one borne by another people into an infirmary is a
// paid rescue (session 1786: the Pact carried whole comrades in circles as rescues).
#[test]
fn a_litter_bears_only_the_hurt_and_a_rescue_is_paid() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.tick = 24 * 5 + 9;
    let place = w.characters["edda"].place.clone();
    let fid = w.characters["edda"].faction.clone();
    let mut others = w.characters.keys().filter(|k| *k != "edda").cloned();
    let (hurt, whole) = (others.next().unwrap(), others.next().unwrap());
    let theirs = w.factions.keys().find(|f| **f != fid && !w.is_hostile(f, &fid)).unwrap().clone();
    w.factions.get_mut(&theirs).unwrap().treasury = 100;
    for (id, health, f) in [("edda", 100.0, fid.clone()), (hurt.as_str(), 40.0, theirs.clone()), (whole.as_str(), 90.0, fid.clone())] {
        let x = w.characters.get_mut(id).unwrap();
        (x.place, x.asleep, x.activity, x.fettered, x.health, x.faction, x.alive, x.coins) = (place.clone(), false, None, None, health, f, true, 0);
    }
    w.characters.get_mut("edda").unwrap().inventory.insert("litter".into(), 3);
    let to = w.places.keys().find(|p| **p != place && w.route(&place, p, "edda").is_some()).unwrap().clone();
    w.places.get_mut(&to).unwrap().buildings.push(Building { id: 995, kind: "infirmary".into(), level: 1, ..Default::default() });
    begin(&mut w, &c, "edda", Action::Move { to: to.clone(), carry: Bag::new() }, "", &mut log).unwrap();
    assert!(w.characters[&whole].activity.is_none(), "a whole comrade is not borne");
    w.tick = w.characters["edda"].activity.as_ref().unwrap().ends;
    complete(&mut w, &c, "edda", &mut log);
    complete(&mut w, &c, &hurt, &mut log);
    assert!(w.characters[&hurt].place == to && w.characters[&hurt].health > 40.0);
    assert_eq!((w.characters["edda"].coins, w.factions[&theirs].treasury), (RESCUE_PAY, 100 - RESCUE_PAY));
}

// Rule: a shared table (the litter drill) takes what its holder lacks from their people awake here, not
// from a sleeper nor another people, and is held once: the Pact bid among its own for its bread and salve
// some 300 times a session, 4 in 5 turned down (sessions 1976-1978).
#[test]
fn a_shared_table_draws_on_ones_people_here() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let place = w.characters["edda"].place.clone();
    let fid = w.characters["edda"].faction.clone();
    let theirs = w.factions.keys().find(|f| **f != fid).unwrap().clone();
    w.factions.get_mut(&fid).unwrap().home = "nowhere".into();
    w.places.get_mut(&place).unwrap().buildings.push(Building { id: 996, kind: "infirmary".into(), level: 1, ..Default::default() });
    let mut others = w.characters.keys().filter(|k| *k != "edda").cloned();
    let (kin, sleeper, stranger) = (others.next().unwrap(), others.next().unwrap(), others.next().unwrap());
    for (id, f, asleep, bread) in [("edda", &fid, false, 1), (kin.as_str(), &fid, false, 4), (sleeper.as_str(), &fid, true, 9), (stranger.as_str(), &theirs, false, 9)] {
        let x = w.characters.get_mut(id).unwrap();
        (x.place, x.asleep, x.activity, x.fettered, x.faction, x.alive) = (place.clone(), asleep, None, None, f.clone(), true);
        x.inventory = Bag::from([("bread".into(), bread)]);
    }
    let e = w.characters.get_mut("edda").unwrap();
    e.skills.insert("blades".into(), 1000.0);
    e.inventory.extend([("litter".into(), 1), ("water".into(), 6), ("salve".into(), 1)]);
    assert!(begin(&mut w, &c, "edda", Action::Craft { recipe: "drill_litter_bearers".into(), times: 1 }, "", &mut log).is_err(), "5 bread awake of the people is short of 6");
    w.characters.get_mut(&kin).unwrap().inventory.insert("bread".into(), 8);
    begin(&mut w, &c, "edda", Action::Craft { recipe: "drill_litter_bearers".into(), times: 3 }, "", &mut log).unwrap();
    assert_eq!([&kin, &sleeper, &stranger].map(|o| w.characters[o].inventory.get("bread").copied().unwrap_or(0)), [3, 9, 9]);
    // Rule (trial, session 1980): a drill marks all who eat at it, pays the drilled nothing again, and
    // is not laid while all awake there are drilled: the Pact fed it five times a day to the same folk.
    w.tick = w.characters["edda"].activity.as_ref().unwrap().ends;
    complete(&mut w, &c, "edda", &mut log);
    assert!(w.characters["edda"].drilled > w.tick && w.characters[&kin].drilled > w.tick && w.characters[&sleeper].drilled == 0);
    w.characters.get_mut(&kin).unwrap().boons.clear();
    w.characters.get_mut(&stranger).unwrap().asleep = true;
    let e = w.characters.get_mut("edda").unwrap();
    e.inventory.extend([("bread".into(), 6), ("water".into(), 6), ("salve".into(), 1)]);
    assert!(begin(&mut w, &c, "edda", Action::Craft { recipe: "drill_litter_bearers".into(), times: 1 }, "", &mut log).is_err_and(|e| e.contains("drill is done")));
}

// Bug: Brother Malachias set off 7 times for "Viihdyttäjä Aki" to escort him (session 510).
#[test]
fn a_move_to_a_person_goes_where_they_are() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.tick = 24 * 5 + 9;
    let here = w.characters["edda"].place.clone();
    let to = w.places.keys().find(|p| **p != here && w.route(&here, p, "edda").is_some()).unwrap().clone();
    let v = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
    let victim = w.characters.get_mut(&v).unwrap();
    (victim.place, victim.activity, victim.faction) = (to.clone(), None, "nobody".into());
    let name = w.characters[&v].name.clone();
    w.characters.get_mut("edda").unwrap().activity = None;
    begin(&mut w, &c, "edda", Action::Move { to: name, carry: Bag::new() }, "", &mut log).unwrap();
    assert!(matches!(&w.characters["edda"].activity.as_ref().unwrap().action, Action::Move { to: t, .. } if *t == to));
}

// Rule: one held to defence by their player (a Brotherhood player, Nov 15 2026: each time their
// folk went alone they died) strikes no one off their people's land, by option or proposal,
// and at home still fights whoever comes.
#[test]
fn one_held_to_defence_strikes_only_on_own_land() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let ef = w.characters["edda"].faction.clone();
    let home = w.factions[&ef].home.clone();
    let away = w.places.keys().find(|p| **p != home && w.places[*p].owner.is_none()).unwrap().clone();
    let v = w.characters.keys().find(|k| *k != "edda" && w.characters[*k].faction != ef).unwrap().clone();
    let vf = w.characters[&v].faction.clone();
    w.factions.get_mut(&ef).unwrap().hostile.push(vf);
    for (id, at) in [("edda", &away), (v.as_str(), &away)] {
        let x = w.characters.get_mut(id).unwrap();
        (x.place, x.asleep, x.activity, x.health, x.hunger, x.thirst, x.tired) = (at.clone(), false, None, 100.0, 0.0, 0.0, 0.0);
    }
    let attacks = |w: &World| choices(w, &c, "edda").into_iter().any(|ch| ch.template["verb"] == "attack");
    assert!(attacks(&w), "free, the enemy here is offered");
    w.characters.get_mut("edda").unwrap().hold = true;
    assert!(!attacks(&w), "held, off its land no blow is offered");
    let hit = Action::Attack { target: v.clone(), stance: "steady".into(), mercy: "rob".into(), spell: String::new() };
    assert!(begin(&mut w, &c, "edda", hit.clone(), "", &mut log).unwrap_err().contains("defence"));
    assert!(begin(&mut w, &c, "edda", Action::Band { target: v.clone(), join: 0, rally: false, leave: false }, "", &mut log).unwrap_err().contains("defence"));
    for id in ["edda", v.as_str()] {
        w.characters.get_mut(id).unwrap().place = home.clone();
    }
    assert!(attacks(&w), "at home, held, it fights whoever comes");
}

// Bug: Velora and Corvin "robbed" Orren as he lay senseless six times in session 494, taking
// nothing and keeping him down; only killing or capturing is left to do to one lying senseless.
#[test]
fn the_senseless_are_not_fought_again() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let place = w.characters["edda"].place.clone();
    let v = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
    let victim = w.characters.get_mut(&v).unwrap();
    victim.place = place;
    victim.activity = Some(Activity { action: Action::Rest { hours: 4 }, label: crate::combat::SENSELESS_LABEL.into(), started: 0, ends: 4, why: String::new(), pending: Bag::new(), spent: Bag::new(), practice: None, crew: false, crew_size: 0, mentor: false });
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.asleep, edda.activity) = (false, None);
    let (ef, vf) = (w.characters["edda"].faction.clone(), w.characters[&v].faction.clone());
    w.factions.get_mut(&ef).unwrap().hostile.push(vf);
    // Severine tried "rob" three times in w1 session 504: the option offered it filled in.
    let finish = choices(&w, &c, "edda").into_iter().filter(|ch| ch.template["verb"] == "attack" && ch.label.contains(&v)).collect::<Vec<_>>();
    assert!(finish.len() == 1 && finish[0].template["mercy"] == "capture", "{:?}", finish.iter().map(|ch| &ch.label).collect::<Vec<_>>());
    let hit = |mercy: &str| Action::Attack { target: v.clone(), stance: "steady".into(), mercy: mercy.into(), spell: String::new() };
    assert!(begin(&mut w, &c, "edda", hit("rob"), "", &mut log).unwrap_err().contains("senseless"));
    assert!(begin(&mut w, &c, "edda", hit("kill"), "", &mut log).is_ok());
}

// Rule: hartshorn salts wake a drugged sleeper; without them tend says what it takes.
#[test]
fn salts_wake_a_sleeper() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.tick = 24 * 5 + 9;
    let place = w.characters["edda"].place.clone();
    let v = w.characters.keys().find(|k| *k != "edda").unwrap().clone();
    let victim = w.characters.get_mut(&v).unwrap();
    (victim.place, victim.asleep, victim.activity) = (place, true, None);
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.asleep, edda.activity, edda.inventory) = (false, None, Bag::new());
    assert!(begin(&mut w, &c, "edda", Action::Tend { who: v.clone(), wake: true }, "", &mut log).unwrap_err().contains("salts"));
    // Bug: dressing a hurt sleeper's wounds spent the salts and woke him instead.
    w.characters.get_mut(&v).unwrap().health = 50.0;
    w.characters.get_mut("edda").unwrap().inventory = Bag::from([("hartshorn".into(), 1), ("salve".into(), 1)]);
    begin(&mut w, &c, "edda", Action::Tend { who: v.clone(), wake: false }, "", &mut log).unwrap();
    assert!(w.characters[&v].asleep && w.characters[&v].health > 50.0);
    w.characters.get_mut("edda").unwrap().activity = None;
    begin(&mut w, &c, "edda", Action::Tend { who: v.clone(), wake: true }, "", &mut log).unwrap();
    assert!(!w.characters[&v].asleep);
}

// Bug (w1, sessions 1526-1529): the word of a resource event went round before the change, so
// the Burnt Mint's 60 new grave gold was seen by no one and lay undug.
#[test]
fn resource_event_is_heard_after_the_change() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let place = w.characters["edda"].place.clone();
    let item = w.places[&place].resources[0].def.item.clone();
    let before = w.places[&place].resources[0].def.stock.floor() as u32;
    let ev: WorldEvent = serde_json::from_value(json!({"text": "A find.", "place": place, "resource": {"item": item, "delta": 25}})).unwrap();
    world_event(&mut w, &c, &ev, &mut log).unwrap();
    let seen = w.characters["edda"].seen[&place].stock.clone().unwrap();
    assert!(seen.get(&item).copied().unwrap_or(0) >= before + 25);
}

// Rule: tending spends a healing item and a sure hand breaks the fever.
// Bug (test world, w1 session 1110): the option says "yourself", and Ivo, then Iven sending
// "self", were told no one by that name lives in the valley.
#[test]
fn tend_breaks_fever() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let edda = w.characters.get_mut("edda").unwrap();
    edda.fever = Some(99);
    edda.skills.insert("herbalism".into(), 1e6);
    edda.inventory = Bag::from([("salve".to_string(), 1)]);
    let a = normalize(&w, &c, Action::Tend { who: "self".into(), wake: false });
    begin(&mut w, &c, "edda", a, "", &mut log).unwrap();
    assert_eq!((w.characters["edda"].fever, w.characters["edda"].inventory.get("salve")), (None, None));
}

// Rule: boots cut a journey; iron tools do not.
#[test]
fn boots_shorten_roads_tools_do_not() {
    let (w, c) = world();
    let mut edda = w.characters["edda"].clone();
    edda.inventory = Bag::from([("tools".to_string(), 1)]);
    assert_eq!(journey(&edda, &c, 9), 9);
    edda.inventory.insert("boots".into(), 1);
    assert_eq!(journey(&edda, &c, 9), 6);
}

// Bug (session 231): Rufus starved after giving away, the same hour, the loaf he was handed.
#[test]
fn the_starving_eat_what_they_are_handed() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let brann = w.characters.get_mut("brann").unwrap();
    (brann.place, brann.hunger, brann.inventory) = ("ashford".into(), 100.0, Bag::new());
    w.characters.get_mut("edda").unwrap().inventory = Bag::from([("bread".to_string(), 1)]);
    begin(&mut w, &c, "edda", Action::Give { to: "brann".into(), items: Bag::from([("bread".to_string(), 1)]) }, "", &mut log).unwrap();
    assert!(w.characters["brann"].hunger < 100.0 && w.characters["brann"].inventory.is_empty());
}

// Bug (sessions 1870-1871): Rufus, hunger 82, gave himself raw fish and honeycomb eight times, refused.
#[test]
fn food_given_to_oneself_while_hungry_is_eaten() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.hunger, edda.inventory) = (82.0, Bag::from([("fish".to_string(), 3)]));
    begin(&mut w, &c, "edda", Action::Give { to: "edda".into(), items: Bag::from([("fish".to_string(), 3)]) }, "", &mut log).unwrap();
    assert!(w.characters["edda"].hunger < 82.0 && w.characters["edda"].inventory.get("fish").copied().unwrap_or(0) < 3);
}

// Rule: kilju makes anyone drunk and hungover, and the drunkenness wears off for one with no flaw
// too (easy to break: only a flaw's hunger counted the drunk hours down).
#[test]
fn kilju_makes_the_flawless_drunk_and_it_wears_off() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.flaw, edda.thirst, edda.inventory) = (String::new(), 60.0, Bag::from([("water".into(), 1), ("kilju".into(), 1)]));
    // Water goes first, or a store of kilju keeps a whole people hungover.
    crate::sim::auto_consume(edda, &c);
    assert!(edda.drunk == 0 && !edda.inventory.contains_key("water"));
    edda.thirst = 60.0;
    crate::sim::auto_consume(edda, &c);
    assert!(edda.drunk == 4 && edda.boons.contains_key("hangover") && !edda.inventory.contains_key("kilju"));
    for _ in 0..4 {
        indulge(&mut w, &c, "edda", &mut log);
    }
    assert_eq!(w.characters["edda"].drunk, 0);
}

// Rule: a vow kept a week weakens a flaw and a second week masters it; a drink taken breaks the
// vow and makes the flaw strong again (Malachias stopped carrying drink and shook for 22 days).
#[test]
fn a_kept_vow_masters_a_flaw_and_a_drink_breaks_it() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.flaw, edda.vowed) = ("drunkard".into(), true);
    for _ in 0..VOW_HOURS {
        indulge(&mut w, &c, "edda", &mut log);
    }
    assert!(w.characters["edda"].eased);
    let edda = w.characters.get_mut("edda").unwrap();
    edda.inventory = Bag::from([("ale".to_string(), 1)]);
    edda.craving = 2 * THIRST_AGAIN;
    indulge(&mut w, &c, "edda", &mut log);
    let edda = w.characters.get_mut("edda").unwrap();
    assert!(!edda.eased && !edda.vowed && edda.drunk > 0);
    (edda.vowed, edda.drunk) = (true, 0);
    for _ in 0..2 * VOW_HOURS {
        indulge(&mut w, &c, "edda", &mut log);
    }
    assert!(w.characters["edda"].flaw.is_empty());
}

// Rule: a flaw mastered leaves its virtue, and a virtue not lived fades and then is gone.
#[test]
fn a_mastered_fear_leaves_courage_that_fades_unused() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let edda = w.characters.get_mut("edda").unwrap();
    (edda.flaw, edda.eased, edda.vowed) = ("fear".into(), true, true);
    for _ in 0..VOW_HOURS {
        indulge(&mut w, &c, "edda", &mut log);
    }
    assert_eq!(w.characters["edda"].virtue, "courage");
    for _ in 0..14 * 24 {
        indulge(&mut w, &c, "edda", &mut log);
    }
    assert!(w.characters["edda"].fading);
    live(&mut w, &c, "edda", "fight", &mut log);
    assert!(!w.characters["edda"].fading);
    for _ in 0..28 * 24 {
        indulge(&mut w, &c, "edda", &mut log);
    }
    assert!(w.characters["edda"].virtue.is_empty());
}

// Bug (Oct 25): engine nudges ran trust past the scale, to -99 in w1; a saved one loads clamped.
#[test]
fn trust_stays_within_its_scale() {
    let mut r: Relation = serde_json::from_str(r#"{"trust":-99,"feeling":"","note":""}"#).unwrap();
    assert_eq!(r.trust, -5);
    r.shift(-10);
    assert_eq!(r.trust, -5);
    r.shift(12);
    assert_eq!(r.trust, 5);
}

// Bug (session 420): Velora gave to "brotherhood" at its own store three times and was told to deposit there.
#[test]
fn a_people_named_in_short_takes_the_gift() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.characters.get_mut("edda").unwrap().inventory = Bag::from([("plank".to_string(), 2)]);
    begin(&mut w, &c, "edda", Action::Give { to: "ash".into(), items: Bag::from([("plank".to_string(), 2)]) }, "", &mut log).unwrap();
    assert_eq!(w.factions["ashford"].stockpile.get("plank"), Some(&2));
}

// Bug (session 696): Corvin paid Bob the same 143 coins three times in twelve hours.
#[test]
fn the_same_gift_is_made_once() {
    let (mut w, c) = world();
    let mut log = Log::default();
    w.characters.get_mut("edda").unwrap().coins = 500;
    let pay = || Action::Give { to: "brann".into(), items: Bag::from([(COINS.to_string(), 143)]) };
    begin(&mut w, &c, "edda", pay(), "", &mut log).unwrap();
    let tick = w.tick;
    let e = w.characters.get_mut("edda").unwrap();
    e.activity = None;
    e.thoughts.push_back(Thought { tick, action: "give items or coins to someone here {\"items\":{\"coins\":143},\"to\":\"brann\"}".into(), why: String::new(), failed: None });
    e.mind.plan = "Pay Brann his 143 coins.".into();
    assert!(begin(&mut w, &c, "edda", pay(), "", &mut log).is_err());
    assert_eq!(w.characters["edda"].coins, 357);
    // Sessions 716-720: the plan still said "give", so 39 more tries; it goes with the refusal.
    assert!(w.characters["edda"].mind.plan.is_empty());
    begin(&mut w, &c, "edda", Action::Give { to: "brann".into(), items: Bag::from([(COINS.to_string(), 7)]) }, "", &mut log).unwrap();
}

// Bug (session 1320): Jack took a second casualty litter from the store for Nick and was told
// three times he had given it already.
#[test]
fn a_gift_fetched_anew_from_the_store_is_a_new_gift() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let home = w.factions["ashford"].home.clone();
    for id in ["edda", "brann"] {
        w.characters.get_mut(id).unwrap().place = home.clone();
    }
    w.factions.get_mut("ashford").unwrap().stockpile.insert("plank".into(), 5);
    let plank = || Bag::from([("plank".to_string(), 1)]);
    let give = || Action::Give { to: "brann".into(), items: plank() };
    w.characters.get_mut("edda").unwrap().inventory = plank();
    begin(&mut w, &c, "edda", give(), "", &mut log).unwrap();
    let tick = w.tick;
    let e = w.characters.get_mut("edda").unwrap();
    e.activity = None;
    e.thoughts.push_back(Thought { tick, action: "give items or coins to someone here {\"items\":{\"plank\":1},\"to\":\"brann\"}".into(), why: String::new(), failed: None });
    e.inventory = plank();
    assert!(begin(&mut w, &c, "edda", give(), "", &mut log).is_err());
    w.tick += 1;
    w.characters.get_mut("edda").unwrap().inventory.clear();
    begin(&mut w, &c, "edda", Action::Withdraw { items: plank() }, "", &mut log).unwrap();
    w.characters.get_mut("edda").unwrap().activity = None;
    begin(&mut w, &c, "edda", give(), "", &mut log).unwrap();
}

// Rule: a pass binds both sides on the giver's land (the user and a friend, Nov 15 2026: no
// builder would come to the Brotherhood's village, sure to be robbed): neither is offered the
// other to rob, nor takes it by args; off that land all is as before.
#[test]
fn a_pass_binds_both_sides_on_the_givers_land() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let hf = w.characters["edda"].faction.clone();
    let home = w.factions[&hf].home.clone();
    let g = w.characters.keys().find(|k| w.characters[*k].faction != hf && !sworn(&c, &w.characters[*k], &hf)).unwrap().clone();
    let away = w.places.keys().find(|p| **p != home && !land_of(&w, p, &hf) && !w.factions.values().any(|f| f.home == **p)).unwrap().clone();
    let put = |w: &mut World, at: &str| for id in ["edda", g.as_str()] {
        let x = w.characters.get_mut(id).unwrap();
        (x.place, x.asleep, x.activity, x.health, x.hunger, x.thirst, x.tired, x.coins) = (at.to_string(), false, None, 100.0, 0.0, 0.0, 0.0, 500);
    };
    put(&mut w, &home);
    let steal = |w: &World, who: &str| choices(w, &c, who).into_iter().find(|ch| ch.template["verb"] == "steal").map(|ch| ch.label).unwrap_or_default();
    assert!(steal(&w, "edda").contains(&g) && steal(&w, &g).contains("edda"), "without a pass each may rob the other");
    w.passes.push(Pass { id: 1, by: hf.clone(), to: g.clone(), ..Default::default() });
    assert!(!steal(&w, "edda").contains(&g), "the holder is not offered to the giver's folk");
    assert!(!steal(&w, &g).contains("edda") && !steal(&w, &g).contains(&format!("{hf} ")), "nor the giver's folk and store to the holder");
    let rob = |from: &str| Action::Steal { from: from.into(), items: Bag::from([(COINS.to_string(), 1)]) };
    assert!(begin(&mut w, &c, "edda", rob(&g), "", &mut log).unwrap_err().contains("pass"));
    assert!(begin(&mut w, &c, &g, rob("edda"), "", &mut log).unwrap_err().contains("pass"));
    assert!(begin(&mut w, &c, &g, rob(&hf), "", &mut log).unwrap_err().contains("pass"));
    let hit = Action::Attack { target: g.clone(), stance: "steady".into(), mercy: "rob".into(), spell: String::new() };
    assert!(begin(&mut w, &c, "edda", hit, "", &mut log).unwrap_err().contains("pass"));
    put(&mut w, &away);
    assert!(steal(&w, "edda").contains(&g), "off the giver's land all is as before");
    // War ends it, with a while to leave in.
    let gf = w.characters[&g].faction.clone();
    w.war(&hf, &gf);
    assert_eq!(w.passes[0].ends, w.tick + PASS_LEAVE);
}

// Rule: a commission is laid in its giver's name and from its store at home, its purse from the
// pass, and the holder lays only what was commissioned.
#[test]
fn a_commission_is_built_with_the_givers_stores() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let hf = w.characters["edda"].faction.clone();
    let home = w.factions[&hf].home.clone();
    let g = w.characters.keys().find(|k| w.characters[*k].faction != hf).unwrap().clone();
    {
        let x = w.characters.get_mut(&g).unwrap();
        (x.place, x.asleep, x.activity, x.professions, x.inventory) = (home.clone(), false, None, vec![], Bag::new());
        x.skills.insert("building".into(), 10000.0);
    }
    let gf = w.characters[&g].faction.clone();
    for (x, y) in [(&hf, &gf), (&gf, &hf)] {
        w.factions.get_mut(x).unwrap().hostile.retain(|h| h != y);
    }
    let host = for_host(w.characters[&g].clone(), &Some(hf.clone()));
    let kind = c.buildings.keys().cloned().find(|k| c.buildings[k].cost.len() == 1 && build_blocker_for(&w, &c, &host, &home, k, None).is_none()).expect("a building the guest may raise for its host");
    let cost = c.buildings[&kind].cost.clone();
    for (k, n) in &cost {
        *w.factions.get_mut(&hf).unwrap().stockpile.entry(k.clone()).or_default() += n;
    }
    let before = w.factions[&hf].stockpile.clone();
    w.passes.push(Pass { id: 1, by: hf.clone(), to: g.clone(), build: kind.clone(), purse: 50, ..Default::default() });
    assert!(choices(&w, &c, &g).iter().any(|ch| ch.template["verb"] == "build" && ch.template["building"] == kind.as_str()), "the commission is offered");
    begin(&mut w, &c, &g, Action::Build { building: kind.clone(), owner: String::new() }, "", &mut log).unwrap();
    let s = w.places[&home].sites.iter().find(|s| s.kind == kind).unwrap();
    assert_eq!(s.faction.as_deref(), Some(hf.as_str()));
    assert_eq!((s.purse, w.passes[0].site, w.passes[0].purse), (50, s.id, 0));
    let (k, n) = cost.iter().next().unwrap();
    assert_eq!(w.factions[&hf].stockpile.get(k).copied().unwrap_or(0) + n, before[k], "its materials came from the giver's store");
}

// Rule: a beast of renown leaves a piece of rolled gear, and gear among a beast's drops rolls by
// its strength (the user, Nov 25 2026: loot drops from lords, the wyrm and strong beasts).
#[test]
fn a_beast_of_renown_leaves_rolled_gear() {
    let (mut w, c) = world();
    let lord = c.wild.iter().find(|(_, d)| d.glory >= 100).unwrap().0.clone();
    for _ in 0..20 {
        let got = spoils_gear(&mut w, &c, &lord, Bag::new());
        assert!(got.keys().any(|k| w.works.get(k).is_some_and(|x| x.rarity > 0)), "{got:?}");
    }
    assert!(w.works.values().filter(|x| x.rarity == 3).count() <= c.uniques.len(), "each unique once");
}

// Rule: made gear rolls (the user, Nov 16 and 25 2026): plain at the recipe's least skill, magic
// now and then past it, rare from 80, and a grandmaster's always rolled and bearing their name;
// each a good the engine knows everywhere (by "<item>@<n>"); what is eaten stays plain.
#[test]
fn made_gear_rolls_by_its_makers_skill_and_food_stays_plain() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let (rid, r) = c.recipes.iter().find(|(_, r)| r.min_skill == 0 && r.outputs.keys().any(|k| c.items[k].power > 0 && c.items[k].kind == "weapon" && durable(&c.items[k]))).unwrap();
    let weapon = r.outputs.keys().find(|k| c.items[*k].power > 0 && durable(&c.items[k])).unwrap().clone();
    let food = c.items.iter().find(|(_, d)| d.hunger > 0).unwrap().0.clone();
    let made = Bag::from([(weapon.clone(), 20), (food.clone(), 3)]);
    w.characters.get_mut("edda").unwrap().skills.remove(&r.skill);
    assert_eq!(masterworks(&mut w, &c, "edda", rid, made.clone(), &mut log), made, "a novice's work is plain");
    w.characters.get_mut("edda").unwrap().skills.insert(r.skill.clone(), 6400.0);
    assert_eq!(skill_level(&w.characters["edda"], &r.skill), 80);
    let out = masterworks(&mut w, &c, "edda", rid, Bag::from([(weapon.clone(), 400)]), &mut log);
    let count = |x: u8| w.works.values().filter(|v| v.rarity == x).count();
    assert!(count(1) > 50 && count(2) > 15 && count(3) == 0 && out[&weapon] as usize == 400 - w.works.len(), "at 80: {} magic, {} rare", count(1), count(2));
    assert!(w.works.values().all(|x| !x.grand && !x.mods.is_empty()), "below 100 no grandmaster's work");
    w.works.clear();
    w.characters.get_mut("edda").unwrap().skills.insert(r.skill.clone(), 10000.0);
    let out = masterworks(&mut w, &c, "edda", rid, made, &mut log);
    assert_eq!(out[&food], 3);
    let works: Vec<&String> = out.keys().filter(|k| k.contains('@')).collect();
    assert_eq!((works.len(), w.works.len()), (20, 20), "a grandmaster's gear always rolls");
    let mine = works.iter().find(|k| w.works[k.as_str()].rarity < 3).unwrap();
    let d = &c.items[mine.as_str()];
    assert!(d.name.starts_with(&format!("{}'s ", w.characters["edda"].name)) && d.value > c.items[&weapon].value, "{}", d.name);
    assert_eq!(c.items.get_key_value(mine.as_str()).unwrap().0, *mine);
    assert_eq!(find_item(&c, mine), **mine, "named by its id");
    assert!(find_item(&c, &d.name).contains('@'), "or by its name");
    // Works of one name (the old masterworks: a grandmaster's goods with no affix pool).
    for i in 0..4 {
        w.works.insert(format!("{weapon}@{}", 900 + i), crate::content::Work { item: weapon.clone(), maker: "Nick".into(), tier: 1, ..Default::default() });
    }
    crate::content::know_works(&w.works);
    // Bug (the bug hunt, Nov 20 2026): every masterwork edge wax of Nick's read as edge_wax@1, which
    // he had given away, so his sales by name failed while he held 23; a name means what one holds.
    let name = c.items[&format!("{weapon}@900")].name.clone();
    let twins: Vec<String> = w.works.keys().filter(|k| c.items[k.as_str()].name == name).cloned().collect();
    assert!(twins.len() > 2);
    w.characters.get_mut("edda").unwrap().inventory = twins[1..].iter().map(|k| (k.clone(), 1)).collect();
    let Action::Sell { items } = own_works(&w, &c, "edda", normalize(&w, &c, Action::Sell { items: Bag::from([(name.clone(), 2)]) })) else { panic!() };
    assert_eq!(items, Bag::from([(twins[1].clone(), 1), (twins[2].clone(), 1)]));
    // Bug (sessions 1745-1756): Corvin's cries and sales of "heartwood_plough", Will's masterwork plough
    // in his pack, failed 8 times: a plain good's id means one's works of it too.
    let Action::Sell { items } = own_works(&w, &c, "edda", normalize(&w, &c, Action::Sell { items: Bag::from([(weapon.clone(), 1)]) })) else { panic!() };
    assert!(items.len() == 1 && items.keys().all(|k| k.starts_with(&format!("{weapon}@"))), "{items:?}");
    // Bug (sessions 1766-1776): "masterwork_brigandine" and "2nd_hand_mikeys_masterwork_iron_bossed_shield"
    // failed as unknown 5 times: a work named short, maker or not, is its good.
    assert_eq!(find_item(&c, &format!("2nd hand Mikey's masterwork {}", c.items[&weapon].name)), weapon);
    // Bug (session 1724): Pete's take of his shield off his own stall failed 8 times, read as the first twin.
    let place = w.characters["edda"].place.clone();
    w.stalls.insert("edda".into(), crate::state::Stall { place, name: String::new(), goods: Bag::from([(twins[2].clone(), 1)]), prices: Bag::new(), till: 0 });
    let Action::Stall { take, .. } = own_works(&w, &c, "edda", normalize(&w, &c, Action::Stall { put: Bag::new(), prices: Bag::new(), take: Bag::from([(name.clone(), 1)]), name: String::new() })) else { panic!() };
    assert_eq!(take, Bag::from([(twins[2].clone(), 1)]));
    // Bug (session 1832): Mikey's treatise in his pack read as the store's of its name; what one carries comes first.
    let first = find_item(&c, &name);
    let other = twins.iter().find(|t| **t != first).unwrap().clone();
    w.stalls.get_mut("edda").unwrap().goods = Bag::from([(first, 1)]);
    w.characters.get_mut("edda").unwrap().inventory = Bag::from([(other.clone(), 1)]);
    let Action::Sell { items } = own_works(&w, &c, "edda", normalize(&w, &c, Action::Sell { items: Bag::from([(name.clone(), 1)]) })) else { panic!() };
    assert_eq!(items, Bag::from([(other.clone(), 1)]));
    // Bug (session 2536): Jack's drop of his loaded dice of Endurance read as the world's first and failed.
    let Action::Drop { items } = own_works(&w, &c, "edda", normalize(&w, &c, Action::Drop { items: Bag::from([(name.clone(), 1)]) })) else { panic!() };
    assert_eq!(items, Bag::from([(other.clone(), 1)]));
    // Bug (sessions 2669-2670): a work named to draw on credit read as the world's first, not the one in their store.
    let host = w.factions.keys().find(|k| **k != w.characters["edda"].faction).unwrap().clone();
    bag_add(&mut w.factions.get_mut(&host).unwrap().stockpile, &other, 1);
    let Action::Credit { items, .. } = own_works(&w, &c, "edda", normalize(&w, &c, Action::Credit { people: host, items: Bag::from([(name.clone(), 1)]) })) else { panic!() };
    assert_eq!(items, Bag::from([(other, 1)]));
    // Bug (the same hunt): ammo is spent, yet Nick's edge wax came out as 26 works no drill took.
    let ammo = c.items.iter().find(|(_, d)| d.kind == "ammo").unwrap().0.clone();
    let (rid, _) = c.recipes.iter().find(|(_, r)| r.outputs.contains_key(&ammo)).unwrap();
    assert_eq!(masterworks(&mut w, &c, "edda", rid, Bag::from([(ammo.clone(), 5)]), &mut log), Bag::from([(ammo, 5)]));
    // Rule: what is used up stays plain: some 40% of named works in w1 sessions 1719-1727 were rope,
    // holy water and firepots, sold for 14c (trial, Nov 20 2026).
    for k in ["rope", "holy_water", "firepot", "ballad_sheet"] {
        assert!(c.items.get(k).is_none_or(|d| !durable(d)), "{k} is spent, not a master's piece");
    }
}

// Rule: work posted to anyone is taken up by whoever starts it (the user, Nov 15 2026: work that
// travels, every trade): a craft is made at the host's stations from its store, into it, and the
// maker is paid piece by piece, the pass theirs until the count is made.
#[test]
fn posted_craft_work_is_made_from_and_into_the_hosts_store() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let hf = w.characters["edda"].faction.clone();
    let home = w.factions[&hf].home.clone();
    let g = w.characters.keys().find(|k| w.characters[*k].faction != hf).unwrap().clone();
    let gf = w.characters[&g].faction.clone();
    for (x, y) in [(&hf, &gf), (&gf, &hf)] {
        w.factions.get_mut(x).unwrap().hostile.retain(|h| h != y);
    }
    {
        let x = w.characters.get_mut(&g).unwrap();
        (x.place, x.asleep, x.activity, x.professions, x.inventory, x.coins, x.tired) = (home.clone(), false, None, vec![], Bag::new(), 0, 0.0);
    }
    let rid = c.recipes.iter().find(|(_, r)| r.min_skill == 0 && !r.sows && r.creature.is_none() && !r.outputs.is_empty() && r.inputs.keys().all(|k| k != COINS)
        && r.station.as_ref().is_some_and(|st| w.station_level(&home, st, &c) >= r.station_level.max(1))).map(|(k, _)| k.clone()).expect("a craft at the host's station");
    for (k, n) in &c.recipes[&rid].inputs {
        *w.factions.get_mut(&hf).unwrap().stockpile.entry(k.clone()).or_default() += n * 4;
    }
    w.passes.push(Pass { id: 1, by: hf.clone(), craft: rid.clone(), count: 2, purse: 100, ..Default::default() });
    assert!(choices(&w, &c, &g).iter().any(|ch| ch.template["verb"] == "craft" && ch.template["recipe"] == rid.as_str()), "the work is offered at the host's home");
    begin(&mut w, &c, &g, Action::Craft { recipe: rid.clone(), times: 1 }, "", &mut log).unwrap();
    assert_eq!(w.passes[0].to, g, "taken up by who started it");
    assert_eq!(w.characters[&g].faction, gf, "the maker stays of their own people");
    let (k, n) = c.recipes[&rid].outputs.iter().next().map(|(k, n)| (k.clone(), *n)).unwrap();
    let before = w.factions[&hf].stockpile.get(&k).copied().unwrap_or(0);
    w.tick = w.characters[&g].activity.as_ref().unwrap().ends;
    complete(&mut w, &c, &g, &mut log);
    assert_eq!(w.factions[&hf].stockpile.get(&k).copied().unwrap_or(0), before + n, "made into the host's store");
    assert_eq!((w.characters[&g].coins, w.passes[0].done, w.passes[0].purse), (50, 1, 50), "paid for the piece");
}

// Rule: a grudge called out is no assault (no name lost, no blood, no fight left pending) and
// never kills; the loser pays the winner, and the challenger's anger is spent (trial, Nov 22 2026).
#[test]
fn called_out_grudge_never_kills_and_costs_no_name() {
    let (mut w, c) = world();
    let mut log = Log::default();
    let ef = w.characters["edda"].faction.clone();
    let v = w.characters.keys().find(|k| *k != "edda" && !w.is_hostile(&ef, &w.characters[*k].faction)).unwrap().clone();
    let at = w.characters["edda"].place.clone();
    for _ in 0..30 {
        for id in ["edda", v.as_str()] {
            let x = w.characters.get_mut(id).unwrap();
            (x.place, x.asleep, x.activity, x.health, x.coins, x.reputation) = (at.clone(), false, None, 100.0, 500, 0);
        }
        w.characters.get_mut("edda").unwrap().mood = Some(crate::state::Mood { kind: "anger".into(), strength: 60.0, cause: "a theft".into(), target: v.clone(), tick: w.tick });
        w.contracts.retain(|k| k.id != 99);
        let due = w.tick + 100;
        w.contracts.push(crate::state::Contract { id: 99, debtor: v.clone(), creditor: "edda".into(), owed: crate::content::Bag::from([(crate::state::COINS.to_string(), 10)]), due, status: Deal::Open });
        assert!(choices(&w, &c, "edda").iter().any(|ch| ch.template["verb"] == "call_out" && ch.label.contains("lose: you pay nothing, the debt waits 2 days")));
        begin(&mut w, &c, "edda", Action::CallOut { target: v.clone() }, "", &mut log).unwrap();
        let (a, b) = (&w.characters["edda"], &w.characters[&v]);
        // Bug (Nov 22 2026): a creditor who lost paid their own debtor a tenth of their purse.
        if a.mood.as_ref().is_some_and(|m| m.kind == "shame") {
            assert_eq!(a.coins, 500, "a creditor who loses pays their debtor nothing");
            assert_eq!(w.contracts.iter().find(|k| k.id == 99).map(|k| k.due), Some(due + 48), "the debt waits 2 days");
        }
        assert!(a.alive && b.alive && a.health >= 1.0 && b.health >= 1.0, "nobody dies");
        assert!(a.reputation >= 0 && b.reputation >= 0, "no name lost");
        assert!(a.mood.as_ref().is_none_or(|m| m.kind != "anger"), "the anger is spent");
        assert_eq!(a.coins + b.coins, 1000, "the stake moves, nothing more");
        assert!(w.ambushes.is_empty(), "no fight left for others to join");        }
}

// Bug (sessions 2330-2512): "heartshorn_salts" failed 6 times and "iron_hoos" was told of coffers
// and lances; a slip of one letter is the good, but a short word is not stretched to another.
#[test]
fn a_slip_of_the_pen_finds_the_good() {
    let (_, c) = world();
    assert_eq!(find_item(&c, "heartshorn_salts"), "hartshorn");
    assert_eq!(find_item(&c, "iron_hoos"), "hoops");
    assert_eq!(find_item(&c, "wool"), "wool");
}
