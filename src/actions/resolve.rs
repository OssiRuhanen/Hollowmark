//! Turning a model's answer into an action: names, items, places, packing.

use super::*;

pub fn resolve(choice: &Choice, args: &Value) -> Result<Action, String> {
    let mut v = choice.template.clone();
    let mut no_building = None;
    // A motion's fields nested under the label's words, {"and":{"what":{"coins":1000,"to":"rufus_"}}},
    // or its target as "target": 6 bounty motions failed as "name whom" (session 1302).
    let flat = (v["verb"] == "propose").then(|| args.as_object().map(|a| {
        fn lift(into: &mut serde_json::Map<String, Value>, from: &serde_json::Map<String, Value>) {
            for (k, val) in from {
                match val.as_object() {
                    Some(inner) if k != "clauses" => lift(into, inner),
                    _ if k == "clauses" => { into.entry("clauses").or_insert_with(|| clause_words(val)); }
                    _ => { into.entry(if k == "target" { "to" } else { k.as_str() }).or_insert_with(|| val.clone()); }
                }
            }
        }
        let mut m = serde_json::Map::new();
        lift(&mut m, a);
        // Guards are counted: Mikey's {"coins":500,"count":2} was refused as 500 sellswords (session 1308).
        if let Some(n) = m.remove("count") {
            m.insert("coins".into(), n);
        }
        Value::Object(m)
    })).flatten();
    let args = flat.as_ref().unwrap_or(args);
    if let (Some(obj), Some(a)) = (v.as_object_mut(), args.as_object()) {
        for (k, val) in a {
            // An option with no args is whole: Liora's {"target":"hare"} replaced "hunt the hare #7928"'s creature twice (session 177).
            let fixed = choice.args.is_empty() && obj.get(k).is_some_and(|t| t.as_str().is_some_and(|s| !s.is_empty()) || t.as_u64().is_some_and(|n| n > 0));
            if k != "verb" && !val.is_null() && !fixed {
                // A foundation names a kind, not a number: Garrick's "counting_house #171720" and Archeon's
                // "barracks #90045" failed as "invalid type: integer" (session 2500).
                // A bare "#140820" stays whole, for build to say what stands there (session 2588).
                let kind = val.as_str().filter(|s| k == "building" && !s.trim().starts_with('#') && obj.get(k).is_some_and(Value::is_string)).map(|s| Value::from(s.split('#').next().unwrap_or("").trim()));
                let val = kind.as_ref().unwrap_or(val);
                // Ids and counts sent as "1653", "#1653" (session 29) or "mill #304" (session 45) are numbers,
                // and a label's "#43106 nick's against ilyra" its number (session 888: Jack's band join failed twice).
                let num = val.as_str().and_then(|s| s.rsplit('#').next()?.trim().split(|ch: char| !ch.is_ascii_digit()).next()?.parse::<u64>().ok());
                // A building named by its kind, "watch post" or "bread_oven", is the one the option lists by that name
                // (session 894: Garrick's repair; some 40 such failures since session 640).
                let num = num.or_else(|| val.as_str().filter(|_| matches!(k.as_str(), "building" | "site")).and_then(|s| named_in_label(&choice.label, s)));
                // A good named where a building goes: Beard's sell motion {"building":"spring_trap"} for two traps
                // failed thrice as "expected u64" (session 1269); goods for the treasury's coins are a pay motion.
                if let Some(s) = val.as_str().filter(|s| num.is_none() && !s.trim().is_empty() && matches!(k.as_str(), "building" | "site")) {
                    let pay = if obj["verb"] == "propose" { "; sell gives away a common building: to pay one of your people for goods, propose pay with to and coins" } else { "" };
                    // The League's builders asked to upgrade a great maltings they had never laid, 3 times in sessions
                    // 2298-2306, and were told only that it "is no building": a first one is laid, not upgraded.
                    no_building = Some(if obj["verb"] == "upgrade" {
                        format!("you have no {} here to upgrade: a first one is laid with \"lay the foundations of a building here\" (building: its id), then upgraded", s.replace('_', " "))
                    } else {
                        format!("\"{s}\" is no building: name one by its #number{pay}")
                    });
                }
                // Numbers and bags crossed: a minion order's {"kind": 0} meant every kind (6 failed, sessions 1347-1349),
                // Beard's {"put": 2743} his coins and his loan's {"back": {"coins": 1}} a number (session 1350).
                // So is {"kind": "all"}: Roadman George's 7 minions at Grey Quarry "had not the wits" for stone (session 1400).
                // Any count there is no word either: {"kind": 1} lost Ted's, Aurelia's and Beard's minion orders and
                // {"item": 1} Rufus's drugging (sessions 2150-2156).
                if (val.is_number() && matches!(k.as_str(), "kind" | "item" | "place")) || (k == "kind" && matches!(val.as_str(), Some("all" | "any"))) {
                    continue;
                }
                // An option's own goods sent back as the args' placeholder: Mara's "take 9 plank from your
                // people's stores for the crafts guildhall" came as {"<item>": 9} and failed twice (session 2572).
                if val.as_object().is_some_and(|o| o.keys().any(|i| i.starts_with('<'))) && obj.get(k).and_then(Value::as_object).is_some_and(|t| !t.is_empty()) {
                    continue;
                }
                let val = match val.as_u64() {
                    Some(n) if matches!(k.as_str(), "put" | "take") => json!({ COINS: n }),
                    _ => val.as_object().filter(|o| o.len() == 1 && matches!(k.as_str(), "coins" | "back" | "count" | "pay")).and_then(|o| o.get(COINS)).filter(|n| n.is_u64()).cloned().unwrap_or_else(|| val.clone()),
                };
                // The market's bags too: Nick's {"buy": [{"item": "sword", "count": 1}, ...]} failed (session 2160).
                let val = if matches!(k.as_str(), "items" | "give" | "want" | "prices" | "put" | "take" | "buy" | "sell") { one_bag(&val) } else { val };
                // A flag sent as a word, {"mock": "true"}: 6 ballads failed in sessions 885-897.
                let val = match val.as_str() { Some("true") => Value::Bool(true), Some("false") => Value::Bool(false), _ => val };
                // Any other word in a flag: "", "no" is no; a line of jeering ("they tread the wet stones
                // like drunk gulls") is a yes. 13 ballads failed so in sessions 910-978.
                let val = match val.as_str().filter(|_| matches!(k.as_str(), "mock" | "rally" | "leave")) {
                    Some(s) => Value::Bool(!matches!(s.trim().to_lowercase().as_str(), "" | "no" | "none" | "0" | "n/a")),
                    None => val,
                };
                // An order id too: "#8420" failed 6 call-offs in sessions 185-186; a minion's order is a word.
                let numeric = matches!(k.as_str(), "site" | "building" | "hours" | "times" | "count" | "coins" | "back" | "pay_later_hours" | "join")
                    || (k == "order" && obj["verb"] != "command");
                // A construction named by its bare number, {"to": 22940}, is a word here (session 483: 3 purses unfilled),
                // and so is a band or beast as {"target": 148784}: 13 band joins and raises failed so by session 2264.
                let word = val.as_u64().filter(|_| matches!(k.as_str(), "to" | "target")).map(|n| Value::from(format!("#{n}")));
                // Half hours, {"hours": 1.5}, are whole ones: Fuocanti's gather failed (session 2153).
                let val = match val.as_f64().filter(|_| val.is_f64() && numeric) { Some(f) => Value::from(f.round().max(0.0) as u64), None => val };
                obj.insert(k.clone(), num.filter(|_| numeric).map(Value::from).or(word).unwrap_or(val));
            }
        }
        // A band's number sent as "band" or "id" is the one to join: {"id":"#66831"} failed 3 joins in session 1331,
        // and {"to":75008} or {"":"#74486"} 6 more by session 1484 (chat note 183.1).
        if obj["verb"] == "band" && obj.get("join").and_then(Value::as_u64).unwrap_or(0) == 0 {
            let n = ["band", "id", "to", ""].iter().filter_map(|k| obj.get(*k)).find_map(|v| v.as_u64().or_else(|| v.as_str()?.trim().trim_start_matches('#').parse().ok()));
            if let Some(n) = n {
                obj.insert("join".into(), Value::from(n));
            }
        }
        // A show named as "what": Corvin's harp tune failed as unnamed (session 2180).
        if obj["verb"] == "perform" && obj.get("act").and_then(Value::as_str).is_none_or(|s| s.trim().is_empty()) {
            if let Some(w) = obj.remove("what").filter(Value::is_string) {
                obj.insert("act".into(), w);
            }
        }
        // The take-back option's goods named as "items": Will's stall stayed full, "say what to put out" (session 1760).
        if obj["verb"] == "stall" && choice.template.get("take").is_some() && obj.get("take").and_then(Value::as_object).is_some_and(|b| b.is_empty()) {
            if let Some(items) = obj.remove("items").filter(Value::is_object) {
                obj.insert("take".into(), items);
            }
        }
        // A bare count, {"coins": 68} or {"n": 68}, goes the one way the coin option offers: some 25 "put coins
        // away" failed as "name the coins" in sessions 1490-1524, most with the chest empty (Mikey, Will).
        if obj["verb"] == "stash" && obj["put"].as_object().is_some_and(|b| b.is_empty()) && obj["take"].as_object().is_some_and(|b| b.is_empty()) {
            let way = if choice.label.starts_with("take coins out") { "take" } else if choice.label.contains(" or take") { "" } else { "put" };
            if let Some(n) = ["coins", "n"].iter().find_map(|k| obj.get(*k)?.as_u64()).filter(|_| !way.is_empty()) {
                obj.insert(way.into(), json!({ COINS: n }));
            }
        }
        // Goods named bare, {"charcoal":1,"grave_gold":5}, are the bag: Velora's buy was told "the smugglers
        // deal no , " (session 2444).
        if choice.args.starts_with("items") && !a.is_empty() && !a.contains_key("items") && a.keys().all(|k| k != COINS && choice.template.get(k).is_none() && !choice.args.contains(k.as_str())) && a.values().all(Value::is_u64) {
            obj.insert("items".into(), Value::Object(a.clone()));
        }
        // Coins sent beside items ({"items":{},"coins":41}) go into the bag, for every verb.
        if let Some(n) = obj.get("coins").and_then(Value::as_u64).filter(|_| obj.get("items").is_some_and(Value::is_object)) {
            obj.remove("coins");
            let items = obj["items"].as_object_mut().unwrap();
            let had = items.get(COINS).and_then(Value::as_u64).unwrap_or(0);
            items.insert(COINS.into(), Value::from(had + n));
        }
    }
    let e = match serde_json::from_value(v.clone()) {
        Ok(a) => return Ok(a),
        Err(e) => e,
    };
    // A refused field is tried in the shapes it could mean, one field at a time: some 45 choices failed so in
    // sessions 2290-2560, each key patched above one by one ("200" or "5c" for a number, two order ids in a list,
    // 1108 for bail's yes, {"arrack": 1} for Corvin's item, 0 for a carry bag, a building's number for its kind).
    if let (None, Some(obj)) = (&no_building, v.as_object()) {
        for (k, val) in obj.iter().filter(|(k, _)| *k != "verb") {
            for s in shapes(val) {
                let mut w = v.clone();
                w[k.as_str()] = s;
                if let Ok(a) = serde_json::from_value(w) {
                    return Ok(a);
                }
            }
        }
    }
    Err(no_building.unwrap_or_else(|| format!("could not understand the arguments: {e}")))
}

/// What a value of the wrong shape may have meant, likeliest first.
fn shapes(val: &Value) -> Vec<Value> {
    let one = |k: &str| Value::Object([(k.to_string(), Value::from(1))].into_iter().collect());
    match val {
        Value::String(s) => {
            let t = s.trim().trim_start_matches('#').trim_end_matches("coins").trim_end_matches('c').trim();
            let mut out: Vec<Value> = t.parse::<u64>().ok().map(Value::from).into_iter().collect();
            out.push(if s.trim().is_empty() { Value::from(0) } else { one(s.trim()) });
            out
        }
        Value::Number(n) => {
            let f = n.as_f64().unwrap_or(0.0);
            vec![Value::from(f.round().max(0.0) as u64), Value::from(n.to_string()), Value::Bool(f > 0.0), json!({})]
        }
        Value::Array(a) => a.first().map(|f| [vec![f.clone()], shapes(f)].concat()).unwrap_or_default(),
        Value::Object(m) if m.len() == 1 => m.iter().map(|(k, x)| vec![Value::from(k.clone()), x.clone()]).next().unwrap_or_default(),
        _ => vec![],
    }
}

pub fn start(world: &mut World, cid: &str, action: Action, label: String, hours: u64, why: &str, pending: Bag) {
    let tick = world.tick;
    let c = world.characters.get_mut(cid).unwrap();
    c.activity = Some(Activity { action, label, started: tick, ends: tick + hours.max(1), why: why.to_string(), pending, spent: Bag::new(), practice: None, crew: false, crew_size: 0, mentor: false });
}

pub fn norm(s: &str) -> String {
    s.trim().to_lowercase().replace([' ', '-'], "_")
}

/// The place a move "to" a person or their home means: their home's place if it names a home
/// (by word or number), else where they are or are travelling to; never into a hideout.
pub(super) fn whither(world: &World, content: &Content, cid: &str, to: &str) -> Option<(String, String)> {
    let words: Vec<&str> = to.split(|ch: char| !ch.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let homeward = words.iter().any(|w| ["home", "house", "hut", "cottage"].contains(w));
    let o = world.characters.values().filter(|o| o.alive && o.id != cid).find(|o| {
        home_of(world, content, &o.id).is_some_and(|(_, b)| words.contains(&b.id.to_string().as_str()))
            || o.name.to_lowercase().split(' ').any(|n| n.len() > 2 && words.contains(&n))
    })?;
    let (p, what) = match (home_of(world, content, &o.id), o.activity.as_ref().map(|a| &a.action)) {
        (Some((p, _)), _) if homeward || o.place == p => (p.to_string(), format!("{}'s home stands", o.name)),
        (_, Some(Action::Move { to, .. })) => (to.clone(), format!("{} is bound", o.name)),
        _ => (o.place.clone(), format!("{} is", o.name)),
    };
    (!world.hideout(&o.faction, &p) && !world.hideout(&o.faction, &o.place)).then_some((p, what))
}

/// Accept ids, display names, "the X" or a first name.
pub fn find_place(world: &World, s: &str) -> String {
    let n = norm(s);
    // Sherlock set off 8 times for "St. Aud’s Tithe Barn" with a curly apostrophe (session 282):
    // names match without their apostrophes and stops.
    let key = |s: &str| norm(s).replace(['\'', '’', '‘', '.'], "").trim_start_matches("the_").to_string();
    let n2 = key(s);
    world
        .places
        .iter()
        .find(|(id, p)| **id == n || key(&p.name) == n2)
        .map(|(id, _)| id.clone())
        // "Ashford Infirmary" is a building at Ashford: Mara set off for it eight times (session 171).
        .or_else(|| world.places.iter().filter(|(_, p)| n2.starts_with(&format!("{}_", key(&p.name)))).max_by_key(|(_, p)| p.name.len()).map(|(id, _)| id.clone()))
        // A people means its home: Ted set off 5 times for "Vel" (session 674).
        .or_else(|| world.factions.get(&find_faction(world, s)).map(|f| f.home.clone()))
        // A part of one place's name means it: "East Road", "St. Aud's", "Wolf's Queen Cairn"
        // failed some 25 travels in sessions 640-674.
        .or_else(|| {
            let words = |s: &str| s.to_lowercase().split(|ch: char| !ch.is_alphanumeric()).filter(|w| !w.is_empty() && *w != "the").map(String::from).collect::<Vec<_>>();
            let want = words(s);
            let mut hits = world.places.iter().filter(|(_, p)| !want.is_empty() && want.iter().all(|w| words(&p.name).contains(w)));
            match (hits.next(), hits.next()) {
                (Some((id, _)), None) => Some(id.clone()),
                _ => None,
            }
        })
        // A building by its number means where it stands: Aki and Father Cain sent minions to
        // "apiary #6512" and "coppice #35911" (session 1329).
        .or_else(|| {
            let id: u64 = s.rsplit('#').next().filter(|_| s.contains('#'))?.trim().parse().ok()?;
            world.places.iter().find(|(_, p)| p.buildings.iter().any(|b| b.id == id)).map(|(pid, _)| pid.clone())
        })
        .unwrap_or(n)
}

/// A prayer or a calling-back means the spirit its id names, not the living heir find_char
/// turns a dead id to: Alban laid coins for Seraphine Vex [seraphine] 10 times in session 1493
/// and each went to her living namesake [seraphine_] and failed.
pub(super) fn find_spirit(world: &World, s: &str) -> String {
    let n = norm(s);
    if world.characters.get(&n).is_some_and(|d| d.spirit) {
        return n;
    }
    find_char(world, s)
}

pub fn find_char(world: &World, s: &str) -> String {
    if s.starts_with("creature:") {
        return s.to_string();
    }
    let n = norm(s);
    // An id is that person, whoever wears their name: Wren's letter to "brann" went to Edda,
    // masked as Brann far off (review of Oct 23).
    // Seraphine gave to "rufus", a dead namesake, and was told her living crewmate Rufus [rufus_] was dead (session 580).
    if world.characters.get(&n).is_some_and(|c| !c.alive) {
        let heir = format!("{n}_");
        if world.characters.get(&heir).is_some_and(|c| c.alive) {
            return heir;
        }
    }
    if world.characters.contains_key(&n) {
        return n;
    }
    // A masked one's alias, or the guise's name, means the wearer (a real namesake comes after).
    if let Some(c) = world.characters.values().find(|c| world.guise(c).is_some_and(|g| g.alias == n || norm(&g.name) == n)) {
        return c.id.clone();
    }
    // A name's first words mean its bearer: "corvin_thorne" for Corvin Thorne — The Keeper of Whispers [corvin__]
    // and "mara_quill" failed 21 birds in session 819.
    let head = |name: &str| n.contains('_') && format!("{}_", norm(&name.replace(',', ""))).starts_with(&format!("{n}_"));
    world
        .characters
        .iter()
        .filter(|(id, c)| **id == n || norm(&c.name) == n || c.name.split_whitespace().any(|w| norm(w) == n) || head(&c.name))
        // The living first: "Voss" meant dead Ansel, not Seraphine, and her gifts failed "not here" (Oct 29 2026).
        .min_by_key(|(_, c)| !c.alive)
        .map(|(id, _)| id.clone())
        // Viihdyttäjä Aki's id "viihdyttj" came back as "viihddyttj", "viihdytтj" and three more (session 300),
        // and as "viihdyttja_aki" (session 819): a name off by a letter or two means the one person it is closest to.
        .or_else(|| {
            let near = |c: &crate::state::Character, id: &str| c.name.split_whitespace().map(norm).chain([norm(&c.name), id.to_string()]).map(|w| edits(&w, &n)).min().unwrap_or(9);
            let mut d: Vec<(usize, &String)> = world.characters.iter().map(|(id, c)| (near(c, id), id)).filter(|(d, _)| *d <= 2 && n.chars().count() > 4).collect();
            d.sort();
            (d.len() == 1 || d.len() > 1 && d[0].0 < d[1].0).then(|| d[0].1.clone())
        })
        // Beasts sent as "deer #2766" or "2766": 40 hunts failed so in session 46.
        .or_else(|| Some(format!("creature:{}", s.rsplit('#').next()?.trim().parse::<u64>().ok()?)))
        .unwrap_or(n)
}

/// A nest-keeping beast named by its option's words: "the Lantern-Man at The Grey Moor (12h; 18000 coins...)"
/// came back for creature:147216, and every band on its 21,000-coin nest failed as "no enemy" (session 2250).
pub(super) fn hoard_named(world: &World, content: &Content, s: &str) -> Option<String> {
    let s = s.to_lowercase();
    if s.starts_with("creature:") || world.characters.contains_key(&s) {
        return None;
    }
    world.creatures.iter().filter(|m| m.faction.is_none() && hoards(m, 1))
        .filter(|m| content.wild.get(&m.kind).is_some_and(|d| s.contains(&d.name.to_lowercase())))
        .max_by_key(|m| s.contains(&world.place_name(&m.place).to_lowercase()))
        .map(|m| format!("creature:{}", m.id))
}

/// Letters to add, drop or change to turn `a` into `b`.
fn edits(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for j in 0..b.len() {
            let cur = row[j + 1];
            row[j + 1] = (prev + (x != b[j]) as usize).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

/// Ids, display names and their plurals ("iron_tool" for "iron tools",
/// "healing_salves"); stray characters such as zero-width spaces are dropped
/// (all seen in session 29).
pub fn find_item(content: &Content, s: &str) -> String {
    // Names are cleaned the same way: "mason's maul" failed 13 times in session 59.
    let clean = |s: &str| {
        let mut n = norm(s);
        n.retain(|ch| ch.is_alphanumeric() || ch == '_');
        n
    };
    // A count copied into the name is not part of it: {"1 sneering gargoyle": 1} and
    // {"3_matched_weights": 3} failed 157 times by session 375; the amount given counts.
    let n = clean(s);
    let n = match n.trim_start_matches(|ch: char| ch.is_ascii_digit()).strip_prefix('_') {
        Some(rest) if !rest.is_empty() && n.as_bytes()[0].is_ascii_digit() => rest.to_string(),
        _ => n,
    };
    if n == "coin" || n == "coins" || n == "gold" {
        return COINS.into();
    }
    // A grandmaster's work, by its id ("greataxe@3") or its name.
    let raw = s.trim().trim_start_matches(|ch: char| ch.is_ascii_digit() || ch == ' ');
    if raw.contains('@') && content.items.contains_key(raw) {
        return raw.to_string();
    }
    if let Some(k) = crate::content::work_ids().into_iter().find(|k| content.items.get(k).is_some_and(|d| clean(&d.name) == n)) {
        return k;
    }
    // A work named short is its good, which own_works reads as the piece one holds: "masterwork_brigandine",
    // "2nd_hand_mikeys_masterwork_iron_bossed_shield" and "masterwork_garnet_hilted_masters_sword" failed as
    // unknown 5 times in sessions 1766-1776, the good after the tier's word known each time.
    if let Some(good) = crate::content::TIERS[1..].iter().find_map(|t| n.rsplit_once(&format!("{t}_")).map(|(_, g)| g)).filter(|g| !g.is_empty()) {
        let k = find_item(content, good);
        if content.items.contains_key(&k) {
            return k;
        }
    }
    let forms = [n.clone(), n.strip_suffix('s').unwrap_or(&n).to_string(), format!("{n}s")];
    // The name as written wins over it without its "s": "star-iron picks" meant the star-iron
    // pick (a weapon), and Corvin's 4 sales of his picks failed so (session 1177).
    forms
        .iter()
        .find_map(|f| content.items.contains_key(f).then(|| f.clone()).or_else(|| content.items.iter().find(|(_, d)| clean(&d.name) == *f).map(|(k, _)| k.clone())))
        // Session 33: "healing_sal_ve" failed 11 times; a stray break is not a new item.
        .or_else(|| {
            let bare = |s: &str| s.replace('_', "");
            content.items.iter().find(|(k, d)| bare(k) == bare(&n) || bare(&clean(&d.name)) == bare(&n)).map(|(k, _)| k.clone())
        })
        // "gold bar", "soot powder", "vel bone toll token" and "silver pilgrim medal" failed 20
        // times in sessions 590-606: words that fit one item's name alone mean that item.
        .or_else(|| {
            let words = |s: &str| s.split('_').filter(|w| !w.is_empty()).map(|w| w.trim_end_matches('s').to_string()).collect::<Vec<_>>();
            let want = words(&n);
            // A broken twin yields to its whole one: "iron pot still" fit the iron pot still and worm and its
            // broken twin, and Alban was told 7 times a still is a building (the bug hunt, Nov 20 2026).
            let fits = |d: &crate::content::ItemDef| want.len() > 1 && want.iter().all(|w| words(&clean(&d.name)).contains(w));
            let hits: Vec<_> = content.items.iter().filter(|(k, d)| fits(d) && !k.strip_prefix("broken_").is_some_and(|w| content.items.get(w).is_some_and(fits))).collect();
            // "bell_hung_cutpurse_dummy" fit the dummy and its broken twin alike and failed 6 times
            // (sessions 1162-1167): a name of just those words wins over one with more. A name's head
            // before its comma is name enough: Ted's "wintering hive-rack" fit the rack and its broken
            // twin and failed 5 times (session 1185).
            let exact: Vec<_> = hits.iter().filter(|(_, d)| words(&clean(d.name.split(',').next().unwrap_or(""))).len() == want.len()).collect();
            match (hits.as_slice(), exact.as_slice()) {
                ([(k, _)], _) | (_, [(k, _)]) => Some((*k).clone()),
                _ => None,
            }
            // A name ends in the thing it is: "sea_silk" fit the bolt of sea-silk, the sea-silk gloves and
            // calling bird alike and failed 14 times (sessions 1500-1533), and "drum", "smoker" and
            // "hatchet" failed so too; the one whole good whose name ends in those words is meant.
            .or_else(|| {
                let tail: Vec<_> = content.items.keys().filter(|k| !k.starts_with("broken_") && words(&clean(content.items[*k].name.split(',').next().unwrap_or(""))).ends_with(&want)).collect();
                match tail.as_slice() {
                    [k] if !want.is_empty() => Some((*k).clone()),
                    _ => None,
                }
            })
        })
        // A slip of the pen is the good it nearly names: "heartshorn_salts" failed 6 times, "bee_wax" 5,
        // "iron_bound_coffier", "decroy_strongbox", "steel_arbalast" and "iron_hoos" more (sessions
        // 2330-2512), each told of other goods. One letter off, two in a long name, if one good alone is so near.
        .or_else(|| {
            let b = n.replace('_', "");
            let most = if b.chars().count() >= 12 { 2 } else { 1 };
            if b.chars().count() < 6 {
                return None;
            }
            let near: Vec<(usize, &String)> = content.items.iter().filter(|(k, _)| !k.starts_with("broken_") && !k.contains('@'))
                .map(|(k, d)| (edits(&b, &k.replace('_', "")).min(edits(&b, &clean(&d.name).replace('_', ""))), k)).filter(|(d, _)| *d <= most).collect();
            let best = near.iter().map(|(d, _)| *d).min()?;
            match near.iter().filter(|(d, _)| *d == best).collect::<Vec<_>>().as_slice() {
                [(_, k)] => Some((*k).clone()),
                _ => None,
            }
        })
        .unwrap_or(n)
}

/// A recipe by its id, or by the goods only it makes: Severine crafted "grave_rot_powder"
/// 4 times and others "make_vel_toll_token", "make_wax_candle" (sessions 590-606).
pub(super) fn find_recipe(content: &Content, s: &str) -> String {
    let n = norm(s);
    if content.recipes.contains_key(&n) {
        return n;
    }
    let item = find_item(content, n.strip_prefix("make_").unwrap_or(&n));
    let mut makers = content.recipes.iter().filter(|(_, r)| r.outputs.contains_key(&item));
    match (makers.next(), makers.next()) {
        (Some((k, _)), None) => k.clone(),
        _ => n,
    }
}

pub fn norm_bag(content: &Content, b: &Bag) -> Bag {
    // An amount of 0 stays so validation can name it: thirteen sent {"coins": 0} or
    // {"stone": 0} and were told only "no items named" (session 180).
    let mut out = Bag::new();
    for (k, v) in b {
        *out.entry(find_item(content, k)).or_insert(0) += v;
    }
    // Beside real amounts a 0 only pads: Gareth's {"bread": 0, "water": 6}, Mordekai's
    // {"coins": 0, "dressed ashlar": 2} and seven more failed whole for it (session 372).
    if out.values().any(|v| *v > 0) {
        out.retain(|_, v| *v > 0);
    }
    out
}

/// Asked to move more than there is, one moves what there is: 241 of 590 failures in w1
/// sessions 238-242 named goods not at hand, often only too many of them.
pub(super) fn fit(world: &World, c: &Character, a: Action) -> Action {
    let clamp = |want: &Bag, have: &Bag| -> Option<Bag> {
        let got: Bag = want.iter().map(|(k, v)| (k.clone(), (*v).min(have.get(k).copied().unwrap_or(0)))).filter(|(_, v)| *v > 0).collect();
        (got.len() == want.len() && got != *want).then_some(got)
    };
    // What one's home and chest here hold too: 1 bone carried cut a deposit of 20 to 1, the 19 at home never drawn (Oct 29 2026).
    let mut pack = own_goods(world, c);
    if c.coins > 0 {
        pack.insert(COINS.into(), c.coins);
    }
    let store = world.factions.get(&c.faction).filter(|f| f.home == c.place).map(|f| f.stockpile.clone());
    match a {
        Action::Deposit { items } => Action::Deposit { items: clamp(&items, &pack).unwrap_or(items) },
        Action::Give { to, items } => {
            // A gift to someone at home may come from the stockpile too (session 870).
            let mut have = pack.clone();
            let stall = world.stalls.get(&c.id).filter(|st| st.place == c.place).map(|st| &st.goods);
            for (k, v) in store.iter().flatten().chain(stall.into_iter().flatten()).filter(|_| world.characters.contains_key(&to) && to != c.id) {
                bag_add(&mut have, k, *v);
            }
            Action::Give { items: clamp(&items, &have).unwrap_or(items), to }
        }
        Action::Sell { items } => Action::Sell { items: clamp(&items, &c.inventory).unwrap_or(items) },
        Action::Withdraw { items } => match &store {
            Some(s) => Action::Withdraw { items: clamp(&items, s).unwrap_or(items) },
            None => Action::Withdraw { items },
        },
        // Vaelith and Bennet "repaired" the stone wall #43431 still being raised, told there was no such building (session 900).
        Action::Repair { building, hours } if world.places[&c.place].sites.iter().any(|s| s.id == building) => Action::Work { site: building, hours },
        a => a,
    }
}

/// A work named by its name is the one(s) one holds of that name, not the world's first: all of
/// Nick's masterwork edge wax read as edge_wax@1, which he had given away, and his sales by name
/// failed 6 times while he carried 23 (the bug hunt, Nov 20 2026); Mikey's shields and carts too.
pub(super) fn own_works(world: &World, content: &Content, cid: &str, a: Action) -> Action {
    let c = &world.characters[cid];
    let mut have = own_goods(world, c);
    let store = world.factions.get(&c.faction).filter(|f| f.home == c.place).map(|f| &f.stockpile);
    let stall = world.stalls.get(cid).filter(|st| st.place == c.place).map(|st| &st.goods);
    for (k, v) in store.into_iter().chain(stall).flatten() {
        bag_add(&mut have, k, *v);
    }
    // A work named by its plain good is a work of that good: Corvin held Will's masterwork plough
    // (heartwood_plough@N) and his cries, offers and sales of "heartwood_plough" failed 8 times, and
    // Beard's stall of his "masters_sword" twice (sessions 1745-1756).
    let twins = |k: &str, have: &Bag| -> Vec<(String, u32)> {
        let name = content.items.get(k).map(|d| d.name.as_str()).filter(|_| k.contains('@'));
        let of = |w: &str| w.split_once('@').is_some_and(|(b, _)| if name.is_some() { content.items.get(w).map(|d| d.name.as_str()) == name } else { b == k });
        have.iter().filter(|(w, _)| of(w)).map(|(w, m)| (w.clone(), *m)).collect()
    };
    // What one carries comes first: Mikey's treatise in his pack read as the store's two of its name
    // (shut to him for theft), and his cries, stall, sales and gifts of it failed 13 times (session 1832).
    let carried = |w: &str| c.inventory.contains_key(w);
    let from = |b: Bag, have: &Bag| -> Bag {
        let mut out = Bag::new();
        for (k, n) in b {
            let mut held = twins(&k, have);
            if !held.iter().any(|(w, _)| *w == k) {
                held.extend(have.get(&k).map(|m| (k.clone(), *m)));
            }
            held.sort_by_key(|(w, _)| (!carried(w), *w != k));
            let mut rest = n;
            for (w, m) in held {
                let m = m.min(rest);
                bag_add(&mut out, &w, m);
                rest -= m;
            }
            if rest > 0 {
                bag_add(&mut out, &k, rest);
            }
        }
        out
    };
    let mine = |b: Bag| from(b, &have);
    // Amounts all 0 stay for validation to name (session 180), here too: Ilyra put "a token" of
    // {"coins": 0} in a guildhall's purse 4 times, Bennet sold {"bones": 0, "fish": 0} to the caravan,
    // and 21 such gifts, sales and deposits were told only "no items named" (sessions 2485-2584).
    let named = |b: Bag| if !b.is_empty() && b.values().all(|n| *n == 0) { b } else { mine(b) };
    // A price named by a work's name prices each piece of that name one holds: Pete's shield@11 was
    // asked 84c as shield@1 and never priced (session 1724).
    let priced = |b: Bag| -> Bag {
        let mut out = Bag::new();
        for (k, p) in b {
            let mut held = twins(&k, &have);
            let carry = carried(&k) || held.iter().any(|(w, _)| carried(w));
            if carry {
                held.retain(|(w, _)| carried(w));
            }
            if held.is_empty() || have.contains_key(&k) && (carried(&k) || !carry) {
                out.insert(k, p);
            }
            out.extend(held.into_iter().map(|(w, _)| (w, p)));
        }
        out
    };
    // Taken back or bought off a stall, a work is the stall's own of that name: Pete's "take back"
    // of his shield failed 8 times in session 1724, told his stall held only that very shield.
    let none = Bag::new();
    let goods_of = |who: &str| world.stalls.get(who).filter(|st| st.place == c.place).map_or(&none, |st| &st.goods);
    match a {
        Action::Stall { put, prices, take, name } => Action::Stall { put: mine(put), prices: priced(prices), take: from(take, goods_of(cid)), name },
        Action::Hawk { prices } => Action::Hawk { prices: priced(prices) },
        Action::Buy { items, from: who } if !who.is_empty() => Action::Buy { items: from(items, goods_of(&who)), from: who },
        // On credit, the piece in their store: Ashford's "Tireless plain plank altar of Endurance" and cups "of the
        // Mule" read as namesakes elsewhere, and Vittoria and Aurelia were told it held 0 six times (sessions 2669-2670).
        Action::Credit { people, items } => Action::Credit { items: from(items, world.factions.get(&people).map_or(&none, |f| &f.stockpile)), people },
        Action::Give { to, items } => Action::Give { to, items: named(items) },
        Action::Sell { items } => Action::Sell { items: named(items) },
        Action::Deposit { items } => Action::Deposit { items: named(items) },
        Action::Tribute { coins, items } => Action::Tribute { coins, items: mine(items) },
        Action::Offer { to, give, want, pay_later_hours } => Action::Offer { to, give: mine(give), want, pay_later_hours },
        Action::Market { sell, buy } => Action::Market { sell: mine(sell), buy },
        Action::Stash { put, take } => Action::Stash { put: mine(put), take },
        Action::Move { to, carry } => Action::Move { to, carry: mine(carry) },
        // Jack's drop of his loaded dice of Endurance (@6676) read as the world's first of that name and
        // failed his whole pack (session 2536).
        Action::Drop { items } => Action::Drop { items: mine(norm_bag(content, &items)) },
        a => a,
    }
}

/// Models often use names instead of ids; map them before validation.
pub fn normalize(world: &World, content: &Content, a: Action) -> Action {
    match a {
        Action::Move { to, carry } => Action::Move { to: find_place(world, &to), carry: norm_bag(content, &carry) },
        Action::Gather { item, hours, at } => Action::Gather { item: find_item(content, &item), hours, at },
        Action::Craft { recipe, times } => Action::Craft { recipe: find_recipe(content, &recipe), times },
        Action::Mend { item } => Action::Mend { item: find_item(content, &item).trim_start_matches("broken_").to_string() },
        Action::Scrap { item } => Action::Scrap { item: find_item(content, &item).trim_start_matches("broken_").to_string() },
        // "bread oven" is the oven's name; Petra's foundation failed six times on it (session 164).
        Action::Build { building, owner } => {
            let n = norm(&building);
            // A people named as owner means in common: Father Cain's chapel for "the_crimson_pact" was
            // refused as not one of his people, 15 of 20 such refusals (session 636).
            let people = world.factions.iter().any(|(id, f)| norm(id) == norm(&owner) || norm(&f.name) == norm(&owner));
            // Ted laid a well for "in common", refused as not one of his people, 3 times (sessions 949-951).
            let owner = if owner.is_empty() || matches!(norm(&owner).as_str(), "common" | "in_common") || people { String::new() } else { find_char(world, &owner) };
            Action::Build { building: content.buildings.iter().find(|(id, d)| **id == n || norm(&d.name) == n).map_or(n, |(id, _)| id.clone()), owner }
        }
        Action::Talk { to, about } => Action::Talk { to: find_char(world, &to), about },
        Action::Perform { act, of, mock } if !of.is_empty() => {
            let f = find_faction(world, &of);
            Action::Perform { act, of: if world.factions.contains_key(&f) { f } else { find_char(world, &of) }, mock }
        }
        Action::Send { to, text, under } => Action::Send { to: find_char(world, &to), text, under: if under.is_empty() { under } else { find_char(world, &under) } },
        Action::Post { text, under } => Action::Post { text, under: if under.is_empty() { under } else { find_char(world, &under) } },
        Action::Proclaim { item } => Action::Proclaim { item: find_item(content, &item) },
        Action::Disguise { name, people } => Action::Disguise { name, people: if matches!(people.trim().to_lowercase().as_str(), "" | "none" | "stranger") { String::new() } else { find_faction(world, &people) } },
        Action::Teach { to, skill } => Action::Teach { to: find_char(world, &to), skill: norm(&skill) },
        Action::Give { to, items } => {
            // A faction's id or name means its stockpile, even when it is also a word of someone's name ("vel").
            let f = find_faction(world, &to);
            let to = if world.factions.contains_key(&f) { f } else { find_char(world, &to) };
            Action::Give { to, items: norm_bag(content, &items) }
        }
        // Petra and Ansel, out of coin, offered {"coins": 0} for a flour 4 times: giving nothing is a plea (session 210).
        Action::Offer { to, give, want, pay_later_hours } => Action::Offer { to: find_char(world, &to), give: norm_bag(content, &give).into_iter().filter(|(_, n)| *n > 0).collect(), want: norm_bag(content, &want), pay_later_hours },
        Action::Lend { to, coins, back, hours } => Action::Lend { to: find_char(world, &to), coins, back, hours },
        Action::Bribe { to, coins } => Action::Bribe { to: find_char(world, &to), coins },
        Action::Deposit { items } => Action::Deposit { items: norm_bag(content, &items) },
        Action::Credit { people, items } => Action::Credit { people: find_faction(world, &people), items: norm_bag(content, &items) },
        Action::Withdraw { items } => Action::Withdraw { items: norm_bag(content, &items) },
        Action::Sell { items } => Action::Sell { items: norm_bag(content, &items) },
        // "market" came back as Raivo Marko, two letters off "marko", and 14 buys failed as "Raivo Marko keeps
        // no stall here" (the bug hunt, Nov 20 2026): the market, a stall or the caravan is no one by name.
        Action::Buy { items, from } => Action::Buy { items: norm_bag(content, &items), from: if matches!(norm(&from).trim_start_matches("the_"), "" | "caravan" | "market" | "black_market" | "stall") { String::new() } else { find_char(world, &from) } },
        // A 0 here takes a ware off, so it is kept: Alban's {"golden elixir": 0, "wheat spirit": 14}
        // lost the 0 and failed as "cried already", 13 times (session 501).
        Action::Hawk { prices } => Action::Hawk { prices: prices.iter().map(|(k, p)| (find_item(content, k), *p)).collect() },
        Action::Market { sell, buy } => Action::Market { sell: norm_bag(content, &sell), buy: norm_bag(content, &buy) },
        Action::Stall { put, prices, take, name } => Action::Stall { put: norm_bag(content, &put), prices: norm_bag(content, &prices), take: norm_bag(content, &take), name },
        Action::Stash { put, take } => Action::Stash { put: norm_bag(content, &put), take: norm_bag(content, &take) },
        Action::Tame { target } => Action::Tame { target: find_char(world, &target) },
        Action::Follow { target } => Action::Follow { target: if target.is_empty() || target == "none" { String::new() } else { find_char(world, &target) } },
        // A band named by its number as the target, {"target":"#66831"}, is joined (session 1331: Ted and Archeon).
        // So is one named by the option's words, "father's against rufus_" (sessions 1453, 1484: Ted and Roadman).
        Action::Band { target, join: 0, rally, leave } if world.bands.iter().any(|b| target.trim().trim_start_matches('#').parse() == Ok(b.id) || target.contains(&format!("{}'s against {}", b.leader, b.target))) => {
            let b = world.bands.iter().find(|b| target.trim().trim_start_matches('#').parse() == Ok(b.id) || target.contains(&format!("{}'s against {}", b.leader, b.target))).unwrap();
            Action::Band { target: String::new(), join: b.id, rally, leave }
        }
        Action::Band { target, join, rally, leave } => Action::Band { target: if target.is_empty() || world.factions.contains_key(&target) { target } else if rally { find_place(world, &target) } else { hoard_named(world, content, &target).unwrap_or_else(|| find_char(world, &target)) }, join, rally, leave },
        // A masked prisoner is offered as "stranger999": freeing that name found nobody (review of Oct 23).
        Action::Free { who, bail } => Action::Free { who: find_char(world, &who), bail },
        Action::Arrest { who } => Action::Arrest { who: find_char(world, &who) },
        Action::Alarm { thief } => Action::Alarm { thief: find_char(world, &thief) },
        Action::Propose { motion, building, to, coins, faction, why, rule, wage, law, ask, clauses } => {
            let lands = |ps: Vec<String>| ps.iter().map(|p| find_place(world, p)).collect();
            let seal = if clauses.seal.trim().is_empty() { String::new() } else { find_faction(world, &clauses.seal) };
            let clauses = Clauses { cede: lands(clauses.cede), claim: lands(clauses.claim), terms: clauses.terms.trim().chars().take(200).collect(), seal, goods: norm_bag(content, &clauses.goods), wants: norm_bag(content, &clauses.wants), ..clauses };
            // A lever's what=how keeps its spaces: "sea_salt=sell 10" became "sell_10" and every trade
            // motion with a number failed (Fuocanti, 5 of 5 since tick 144315); so did a spy's "=claim the ...".
            let rule = if rule.contains('=') { rule.trim().to_string() } else { norm(&rule) };
            Action::Propose { motion: norm(&motion), building, to: find_char(world, &to), coins, faction: find_faction(world, &faction), why, rule, wage, law, ask, clauses }
        }
        Action::Attack { target, stance, mercy, spell } => Action::Attack { target: find_char(world, &target), stance: norm(&stance), mercy: norm(&mercy), spell: norm(&spell) },
        Action::Cast { spell, target, text, about } => Action::Cast { spell: norm(&spell), target: find_char(world, &target), text, about: if about.is_empty() { about } else { find_char(world, &about) } },
        Action::Backstab { target, mercy } => Action::Backstab { target: find_char(world, &target), mercy: norm(&mercy) },
        Action::CallOut { target } => Action::CallOut { target: if target.is_empty() { target } else { find_char(world, &target) } },
        Action::Coat { item } => Action::Coat { item: find_item(content, &item) },
        Action::Raid { want, on } => Action::Raid { want: norm_bag(content, &want).into_iter().filter(|(_, v)| *v > 0).collect(), on: if on.is_empty() { on } else { find_place(world, &on) } },
        Action::Waylay { wagon } => Action::Waylay { wagon: find_faction(world, &wagon) },
        Action::Steal { from, items } => {
            // Padlocked stores are named "The Crimson Pact' stockpile": "the_crimson_pact_stockpile" and
            // "ashford_folk_stockpile" failed as "neither someone here nor a stockpile here" (the bug hunt, Nov 20 2026).
            let bare = norm(&from).replace('\'', "");
            let f = find_faction(world, bare.strip_suffix("_stockpile").or(bare.strip_suffix("_store")).unwrap_or(&bare));
            let from = if world.factions.contains_key(&f) { f } else if keeper(content, &norm(&from)) { norm(&from) } else { find_char(world, &from) };
            Action::Steal { from, items: norm_bag(content, &items) }
        }
        Action::Poison { target, item } => Action::Poison { target: find_char(world, &target), item: find_item(content, &item) },
        Action::Fetter { target } => Action::Fetter { target: find_char(world, &target) },
        Action::Brand { target } => Action::Brand { target: find_char(world, &target) },
        Action::Pry { whom, about } => Action::Pry { whom: find_char(world, &whom), about },
        Action::Track { whom } if whom == THIEVES => Action::Track { whom },
        Action::Track { whom } => Action::Track { whom: find_char(world, &whom) },
        Action::Tend { who, wake } => Action::Tend { who: find_char(world, &who), wake },
        Action::Order { item, count, pay, maker, store } => {
            // A recipe's name means what it makes: Severine ordered "lace_lamellar" (session 176).
            let id = find_item(content, &item);
            let id = if content.items.contains_key(&id) { id } else { content.recipes.get(&norm(&item)).and_then(|r| r.outputs.keys().next().cloned()).unwrap_or(id) };
            Action::Order { item: id, count, pay, maker: if maker.trim().is_empty() { String::new() } else {
                let f = find_faction(world, &maker);
                if world.factions.contains_key(&f) && !world.characters.contains_key(&norm(&maker)) { f } else { find_char(world, &maker) }
            }, store }
        }
        Action::Recall { who } => Action::Recall { who: find_spirit(world, &who) },
        Action::Pray { who, coins } => Action::Pray { who: find_spirit(world, &who), coins },
        Action::Amends { people, coins } => Action::Amends { people: if people.is_empty() { people } else { find_faction(world, &people) }, coins },
        Action::Bounty { target, coins } => Action::Bounty { target: find_char(world, &target), coins },
        Action::Defect { to, oath } => Action::Defect { to: find_faction(world, &to), oath },
        Action::Command { order, place, item, count, kind } => {
            // "bone knight", "bone knights" and "bone_knight" all name the kind.
            let k = norm(&kind);
            let kind = world.creature_kinds.iter().find(|(id, d)| [id.as_str(), norm(&d.name).as_str()].iter().any(|n| k == *n || k.strip_suffix('s') == Some(n))).map_or(k.clone(), |(id, _)| id.clone());
            // The day view says "2 bone_knight hold Grey Quarry", and Severine and Mordekai sent
            // "hold" and "hold Grey Quarry" back four times (session 303): hold is guarding a place.
            let order = norm(&order).split('_').next().unwrap_or_default().to_string();
            let order = if order == "hold" { "guard".into() } else { order };
            Action::Command { order, place: find_place(world, &place), item: find_item(content, &item), count, kind }
        }
        other => other,
    }
}

/// What one carries of `items`; all of them when one carries none, so the failure names them.
pub(super) fn carried_of(c: &Character, items: Bag) -> Bag {
    let carried: Bag = items.iter().map(|(k, v)| (k.clone(), (*v).min(if k == COINS { c.coins } else { c.inventory.get(k).copied().unwrap_or(0) }))).filter(|(_, v)| *v > 0).collect();
    if carried.is_empty() { items } else { carried }
}

/// What one keeps back from the shared store: Brother Malachias went to the Tithe Barn
/// with no coin and no bread, and begged and stole for it (w1 session 266).
pub(super) const KEEP_COINS: u32 = 10;
pub(super) const KEEP_FOOD: u32 = 2;

/// The last coins stay in the pack. Food goes in freely, for one eats from the store at home:
/// keeping the last 2 back failed storing for years, Raivo's last ham 6 times (session 732);
/// one leaving home with none takes some for the road instead (`road_food`).
pub(super) fn keep_back(c: &Character, mut items: Bag) -> Bag {
    if let Some(n) = items.get_mut(COINS) {
        *n = (*n).min(c.coins.saturating_sub(KEEP_COINS));
    }
    items.retain(|_, n| *n > 0);
    items
}

/// One setting off from home takes from the store food and drink for the road there and back and
/// a few hours there, cooked food first, then raw (eaten at 85), the most plentiful first, as the
/// pack has room (Malachias stored all his food and went begging, session 266; Handyman Pete, swept
/// into a 22h march by dark with no water, died of thirst an hour short of the Stair, session 1488;
/// the Brotherhood's lifters left the Stair for the wyrm's lair, 19h, with 2 food each and all
/// went off fishing on arrival, Seraphine Vex starving at Mirelake, session 1604).
pub(super) fn road_food(world: &mut World, content: &Content, cid: &str, hours: u64) -> String {
    let c = &world.characters[cid];
    if !world.has_needs(c) {
        return String::new();
    }
    let (faction, place) = (c.faction.clone(), c.place.clone());
    let Some(store) = world.factions.get(&faction).filter(|f| f.home == place).map(|f| f.stockpile.clone()) else { return String::new() };
    let trip = (2 * hours + 6).min(48) as f32;
    let worth = |k: &str, food: bool| content.items.get(k).map_or(0, |d| if food { d.hunger.max(0) } else if d.hunger <= 0 { d.thirst.max(0) } else { 0 }) as u32;
    let mut take = Bag::new();
    for (food, rate) in [(true, 2.5), (false, 3.0)] {
        let held: u32 = c.inventory.iter().map(|(k, n)| worth(k, food) * n).sum();
        let mut need = ((rate * trip) as u32).max(KEEP_FOOD * 10).saturating_sub(held);
        let mut stored: Vec<(&String, u32)> = store.iter().filter(|(k, n)| **n > 0 && worth(k, food) > 0).map(|(k, n)| (k, *n)).collect();
        // Cooked before raw, then the most plentiful.
        stored.sort_by_key(|(k, n)| (content.items[*k].kind == "raw_food", std::cmp::Reverse(*n)));
        for (k, n) in stored {
            if need == 0 {
                break;
            }
            let m = n.min(need.div_ceil(worth(k, food)));
            need = need.saturating_sub(m * worth(k, food));
            take.insert(k.clone(), m);
        }
    }
    let take = content.cut(content.room(&c.inventory), &take);
    if take.is_empty() {
        return String::new();
    }
    let f = world.factions.get_mut(&faction).unwrap();
    for (k, n) in &take {
        bag_take(&mut f.stockpile, k, *n);
        let me = world.characters.get_mut(cid).unwrap();
        bag_add(&mut me.inventory, k, *n);
        bag_add(&mut me.drawn, k, *n);
    }
    format!(", taking {} from the store for the road", content.bag_text(&take))
}

/// What stays in the pack when the engine unpacks it: a piece of each weapon, armor, shield, tool,
/// ward and other gear, a cart, all ammunition, medicine and poison, 3 food and 3 drink, cried wares,
/// treasures and one-of-a-kind things, and `keep`.
pub(super) fn kept_in_pack(content: &Content, c: &Character, keep: &Bag) -> Bag {
    let (mut food, mut drink) = (0, 0);
    c.inventory.iter().filter(|(k, n)| *k != COINS && **n > 0).filter_map(|(k, n)| {
        let d = content.items.get(k)?;
        let m = match d.kind.as_str() {
            // Relics, charts, eggs and treasures stay carried: the wyrm's door asks the chart in hand,
            // and a people's renown counts packs, chests and its store, not homes.
            _ if c.wares.contains_key(k) || d.treasure || d.marks || unique(content, k) => *n,
            _ if d.carry > 0 || d.gear && d.kind == "material" => 1,
            "ammo" | "medicine" | "poison" => *n,
            "weapon" | "armor" | "shield" | "tool" | "ward" => 1,
            "food" | "raw_food" => { let m = (*n).min(3u32.saturating_sub(food)); food += m; m }
            "drink" => { let m = (*n).min(3u32.saturating_sub(drink)); drink += m; m }
            _ => 0,
        };
        Some((k.clone(), m.max(keep.get(k).copied().unwrap_or(0).min(*n))))
    }).filter(|(_, n)| *n > 0).collect()
}

/// At home the engine unpacks: what one carries beyond `kept_in_pack` goes where one's share says
/// (one's own home or chest, one's people's store, or half to each; a people holding goods in common
/// takes it all). Will put his wheat away and took it out 30 times in sessions 1004-1026, and 14.5%
/// of w1's day decisions moved goods between pack, home, chest and store, a third of them failing
/// (sessions 1286-1295): at home they are one, and the pack matters only on the road.
pub fn unpack(world: &mut World, content: &Content, cid: &str, keep: &Bag, log: &mut Log) {
    let c = &world.characters[cid];
    let at_store = world.factions.get(&c.faction).is_some_and(|f| f.home == c.place);
    let common = at_store && content.creeds.get(&c.faction).is_some_and(|d| d.shared_goods);
    let home = home_room(world, content, c);
    let chest = has_chest(world, content, c).then(|| CHEST.saturating_sub(content.weight(&c.chest)));
    if !at_store && home.is_none() {
        return;
    }
    // What one took out of the store lately was taken to carry: Archeon took 18 bread for the road and
    // left 11 in his own home, Bennet the Library's tanned leather, 66 times since tick 130000.
    let mut keep = keep.clone();
    for (k, m) in c.mind.stocked.iter().filter(|(_, m)| !m.1 && world.tick < m.0 + 6) {
        let e = keep.entry(k.clone()).or_default();
        *e = (*e).max(m.2);
    }
    let kept = kept_in_pack(content, c, &keep);
    let goods: Bag = c.inventory.iter().filter(|(k, _)| *k != COINS).map(|(k, n)| (k.clone(), n - kept.get(k).copied().unwrap_or(0))).filter(|(_, n)| *n > 0).collect();
    if goods.is_empty() {
        return;
    }
    let to_people: Bag = match c.share.as_str() {
        _ if common => goods.clone(),
        _ if !at_store => Bag::new(),
        // Greed keeps back half of what one would give one's people (a fixed lean, no ban).
        "people" if c.flaw != "greed" => goods.clone(),
        "people" | "half" => goods.iter().map(|(k, n)| (k.clone(), n.div_ceil(2))).collect(),
        _ => Bag::new(),
    };
    let fid = c.faction.clone();
    let mut room = world.stock_capacity(&fid, content).saturating_sub(world.stock_held(&fid, content));
    let to_people: Bag = to_people.into_iter().map(|(k, n)| { let m = n.min(room); room -= m; (k, m) }).filter(|(_, n)| *n > 0).collect();
    let rest: Bag = goods.iter().map(|(k, n)| (k.clone(), n - to_people.get(k).copied().unwrap_or(0))).filter(|(_, n)| *n > 0).collect();
    let to_own = match (home, chest) {
        (Some((_, r)), _) | (None, Some(r)) => content.cut(r, &rest),
        _ => Bag::new(),
    };
    let me = world.characters.get_mut(cid).unwrap();
    char_take(me, &to_people);
    char_take(me, &to_own);
    let (mut said, mut kind) = (Vec::new(), "stash");
    if !to_people.is_empty() {
        let f = world.factions.get_mut(&fid).unwrap();
        for (k, v) in &to_people {
            bag_add(&mut f.stockpile, k, *v);
        }
        let name = f.name.clone();
        let paid = store_buys(world, content, cid, &fid, &to_people);
        let paid = if paid > 0 { kind = "store_buy"; format!(", paid {paid} coins from its treasury for what it lacked") } else { String::new() };
        said.push(format!("puts {} in {name}'s store{paid}", content.bag_text(&to_people)));
    }
    if !to_own.is_empty() {
        match home {
            Some((id, _)) => {
                let here = world.characters[cid].place.clone();
                let h = world.places.get_mut(&here).unwrap().buildings.iter_mut().find(|b| b.id == id).unwrap();
                for (k, v) in &to_own {
                    bag_add(&mut h.stash, k, *v);
                }
                said.push(format!("puts {} away at home", content.bag_text(&to_own)));
            }
            None => {
                let me = world.characters.get_mut(cid).unwrap();
                for (k, v) in &to_own {
                    bag_add(&mut me.chest, k, *v);
                }
                said.push(format!("puts {} in their chest", content.bag_text(&to_own)));
            }
        }
    }
    if !said.is_empty() {
        let (tick, here, name) = (world.tick, world.characters[cid].place.clone(), world.char_name(cid));
        log.push(tick, kind, Some(&here), &[cid], format!("{name} unpacks: {}.", said.join(" and ")));
    }
}

/// Food and drink from one's home or chest here to fill the pack to 3 of each for the road,
/// the most plentiful first, beside what one carries; for a place still hiding something, food
/// enough to search it on arrival too.
pub(super) fn provisions(world: &World, content: &Content, c: &Character, to: &str) -> Bag {
    if !world.has_needs(c) {
        return Bag::new();
    }
    let own = own_goods(world, c);
    let mut out = Bag::new();
    for is in [|d: &crate::content::ItemDef| d.hunger > 0 && d.kind != "raw_food", |d: &crate::content::ItemDef| d.thirst > 0 && d.hunger <= 0] {
        let have: u32 = c.inventory.iter().filter(|(k, _)| content.items.get(*k).is_some_and(is)).map(|(_, n)| n).sum();
        let mut need = 3u32.saturating_sub(have);
        let mut stored: Vec<(&String, u32)> = own.iter().filter(|(k, _)| content.items.get(*k).is_some_and(is)).map(|(k, n)| (k, n - c.inventory.get(k).copied().unwrap_or(0))).filter(|(_, n)| *n > 0).collect();
        stored.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        for (k, n) in stored {
            let m = n.min(need);
            if m > 0 {
                out.insert(k.clone(), c.inventory.get(k).copied().unwrap_or(0) + m);
                need -= m;
            }
        }
    }
    // Seraphine Voss left home with 3 food, ate one on the 2h road and was not offered explore at
    // the Hollow Lantern (it asks 3), so walked home for food and back 20 times (session 1422).
    if hidden_at(world, content, c, to) {
        let road = |k: &str| content.items.get(k).is_some_and(|d| d.kind == "food" || d.kind == "raw_food");
        let held = |out: &Bag, k: &str| out.get(k).or(c.inventory.get(k)).copied().unwrap_or(0);
        let mut keys: Vec<&String> = c.inventory.keys().chain(out.keys()).filter(|k| road(k)).collect();
        keys.sort();
        keys.dedup();
        let mut need = (SUPPLIES + 2).saturating_sub(keys.iter().map(|k| held(&out, k)).sum());
        let mut stored: Vec<(String, u32)> = own.iter().filter(|(k, _)| road(k)).map(|(k, n)| (k.clone(), n.saturating_sub(held(&out, k)))).filter(|(_, n)| *n > 0).collect();
        stored.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        for (k, n) in stored {
            let m = n.min(need);
            if m > 0 {
                out.insert(k.clone(), held(&out, &k) + m);
                need -= m;
            }
        }
    }
    out
}

/// What one leaving for `to` keeps in the pack besides gear and food: what one names to carry, and
/// what is ordered of one there (one's own orders, or one's people's).
pub(super) fn depart_keep(world: &World, c: &Character, to: &str, carry: &Bag) -> Bag {
    let mut keep = carry.clone();
    for o in world.orders.iter().filter(|o| !o.ready && (o.maker == c.id || o.maker == c.faction) && (o.place == to || world.characters.get(&o.by).is_some_and(|b| b.place == to))) {
        bag_add(&mut keep, &o.item, o.count);
    }
    keep
}

/// Goods a deed spends that one does not carry come out of one's home or chest here, as if carried
/// (coins too): at home the pack and home are one. Beard cried coffers from his chest (session 1122),
/// Garrick took planks out to sell to the caravan, and an offer paid now asked for the pack alone.
pub fn bring_out(world: &mut World, cid: &str, want: &Bag) {
    if !world.places.contains_key(&world.characters[cid].place) {
        return;
    }
    for (k, n) in want {
        let c = &world.characters[cid];
        let have = if k == COINS { c.coins } else { c.inventory.get(k).copied().unwrap_or(0) };
        if have >= *n {
            continue;
        }
        let short = n - have;
        let got = short - draw_stored(world, cid, k, short);
        if got > 0 {
            let c = world.characters.get_mut(cid).unwrap();
            if k == COINS { c.coins += got } else { bag_add(&mut c.inventory, k, got) }
        }
    }
}

/// Whether one holds `bag` among one's own goods here, coins in one's home or chest counted.
pub(super) fn has_own(world: &World, c: &Character, bag: &Bag) -> bool {
    let mut own = own_goods(world, c);
    let at_store = world.factions.get(&c.faction).is_some_and(|f| f.home == c.place);
    let stored_coins = home_here(world, c).map_or(0, |h| h.stash.get(COINS).copied().unwrap_or(0))
        + if at_store { c.chest.get(COINS).copied().unwrap_or(0) } else { 0 };
    bag_add(&mut own, COINS, c.coins + stored_coins);
    bag_has(&own, bag)
}

/// Put goods into a faction's stockpile, coins into its treasury, if it has room for them.
pub(super) fn store(world: &mut World, content: &Content, cid: &str, fid: &str, items: &Bag) -> Result<(), String> {
    stock_room(world, content, cid, fid, items).map_err(|e| left_pack(world, content, cid, items, e))?;
    hand_out(world, content, cid, items)?;
    let f = world.factions.get_mut(fid).unwrap();
    for (k, v) in items {
        if k == COINS { f.treasury += v } else { bag_add(&mut f.stockpile, k, *v) }
    }
    // Beard stored 4 ingots, and the next hour his whisper's step still said "Deposit my four
    // carried iron ingots": 34 of 134 failures in session 756 stored again what was stored.
    let c = world.characters.get_mut(cid).unwrap();
    stored_step(&mut c.mind.plan);
    if let Some(w) = &mut c.whisper {
        stored_step(&mut w.step);
    }
    Ok(())
}

/// Below this many of a good in its store, a people's treasury buys it from its own folk.
pub const STORE_WANTS: u32 = 10;

/// The treasury pays the going price for goods just stored that its store held fewer than
/// STORE_WANTS of, as far as it can pay; what one took out of the store and puts back is not
/// bought. The store paid nothing, so food stayed in packs and was haggled among kin while
/// treasuries of 3,000-22,000 coins sat idle and the stores held no wheat or bread (w1, session 1986).
/// Called after the goods are in; returns the coins paid.
pub(super) fn store_buys(world: &mut World, content: &Content, cid: &str, fid: &str, items: &Bag) -> u32 {
    let back = if world.characters[cid].faction == fid { refund_paid(world, cid, items) } else { 0 };
    let mut paid = 0;
    // Nor what the home's own spring gives all for nothing.
    let bought: Vec<(&String, &u32)> = items.iter().filter(|(k, _)| store_buys_kind(content, k) && !world.drawn_at_home(fid, k, content)).collect();
    for (k, n) in bought {
        let c = world.characters.get_mut(cid).unwrap();
        let back = c.drawn.get(k).copied().unwrap_or(0).min(*n);
        if back > 0 {
            bag_take(&mut c.drawn, k, back);
        }
        let price = store_price(world, content, k);
        let f = &world.factions[fid];
        let before = f.stockpile.get(k).copied().unwrap_or(0).saturating_sub(*n);
        let m = (n - back).min(STORE_WANTS.saturating_sub(before)).min((f.treasury - paid).checked_div(price).unwrap_or(0));
        paid += m * price;
    }
    if paid > 0 {
        let f = world.factions.get_mut(fid).unwrap();
        f.treasury -= paid;
        f.flow("store buys", -(paid as i64));
        world.characters.get_mut(cid).unwrap().coins += paid;
    }
    paid + back
}

/// The store sells back what it buys: a good it holds fewer than STORE_WANTS of (counted before the
/// take) costs its taker the going price a piece into the treasury, as far as the purse goes; the
/// rest goes free. Treasuries paid their folk 80,000 coins in 22 sessions for goods taken out again
/// free (Bloodbriar: 533 plank sold to its store, 2,550 taken), and the Pact's fell to 58. Returns the coins paid.
pub(super) fn store_sells(world: &mut World, content: &Content, cid: &str, goods: &Bag) -> u32 {
    let c = &world.characters[cid];
    let fid = c.faction.clone();
    let mut purse = c.coins;
    let mut paid = Vec::new();
    for (k, n) in goods {
        if !store_buys_kind(content, k) || world.drawn_at_home(&fid, k, content) || world.factions[&fid].stockpile.get(k).copied().unwrap_or(0) >= STORE_WANTS {
            continue;
        }
        let price = store_price(world, content, k);
        let m = (*n).min(purse.checked_div(price).unwrap_or(0));
        if m > 0 {
            purse -= m * price;
            paid.push((k.clone(), m, m * price));
        }
    }
    let total = world.characters[cid].coins - purse;
    if total > 0 {
        let c = world.characters.get_mut(cid).unwrap();
        c.coins = purse;
        for (k, m, coins) in paid {
            let e = c.paid.entry(k).or_default();
            (e.0, e.1) = (e.0 + m, e.1 + coins);
        }
        let f = world.factions.get_mut(&fid).unwrap();
        f.treasury += total;
        f.flow("store sells", total as i64);
    }
    total
}

/// What of `goods` comes out of one's pack (consume spends the pack first).
pub(super) fn in_pack(c: &Character, goods: &Bag) -> Bag {
    goods.iter().map(|(k, n)| (k.clone(), (*n).min(c.inventory.get(k).copied().unwrap_or(0)))).filter(|(_, n)| *n > 0).collect()
}

/// What one paid today for goods taken from one's store (store_sells) comes back from the treasury
/// when they go back into the store or into one's people's building, repair or great work.
pub(super) fn refund_paid(world: &mut World, cid: &str, goods: &Bag) -> u32 {
    let c = world.characters.get_mut(cid).unwrap();
    if c.paid.is_empty() {
        return 0;
    }
    let mut back = 0;
    for (k, n) in goods {
        if let Some(e) = c.paid.get_mut(k).filter(|e| e.0 > 0) {
            let m = (*n).min(e.0);
            let coins = e.1 * m / e.0;
            (e.0, e.1) = (e.0 - m, e.1 - coins);
            back += coins;
        }
    }
    c.paid.retain(|_, e| e.0 > 0);
    let fid = c.faction.clone();
    let Some(f) = world.factions.get_mut(&fid) else { return 0 };
    let back = back.min(f.treasury);
    f.treasury -= back;
    f.flow("store sells", -(back as i64));
    world.characters.get_mut(cid).unwrap().coins += back;
    back
}

/// Working goods and far prizes only: no coins, treasures, other relics or one-of-a-kind things.
pub fn store_buys_kind(content: &Content, k: &str) -> bool {
    k != COINS && content.items.get(k).is_some_and(|d| d.prize || !d.treasure && !unique(content, k))
}

/// What a store pays and asks for one of a good: its going price, a far prize its worth (one stall
/// asking 500c for a chaplet worth 150 would have set what every treasury paid).
pub fn store_price(world: &World, content: &Content, k: &str) -> u32 {
    content.items.get(k).filter(|d| d.prize).map_or_else(|| going_price(world, content, k), |d| d.value)
}

/// What one's people's treasury pays, at home, for one far prize (`prize`) of one's own; 0 if it does not
/// buy it. No market takes a relic, and 22 of 26 such sales in sessions 2645-2680 were tried at the
/// seller's own home, whatever the label said.
pub fn prize_price(world: &World, content: &Content, c: &Character, k: &str) -> u32 {
    let Some(f) = world.factions.get(&c.faction).filter(|f| f.home == c.place && world.tick >= c.barred) else { return 0 };
    let own = own_goods(world, c).get(k).copied().unwrap_or(0);
    let theirs = c.drawn.get(k).copied().unwrap_or(0) + c.lent.get(k).copied().unwrap_or(0);
    let price = store_price(world, content, k);
    let buys = content.items.get(k).is_some_and(|d| d.prize) && own > theirs && f.stockpile.get(k).copied().unwrap_or(0) < STORE_WANTS && f.treasury >= price;
    if buys { price } else { 0 }
}

/// Drop a plan's first step if it was to store something: it is done.
pub(super) fn stored_step(text: &mut String) {
    let cut = ["; ", ". ", ", then "].iter().filter_map(|s| text.find(s).map(|i| (i, i + s.len()))).min();
    let (head, rest) = cut.unwrap_or((text.len(), text.len()));
    if text[..head].to_lowercase().split(|ch: char| !ch.is_alphanumeric()).any(|w| matches!(w, "deposit" | "store" | "stores" | "storing" | "stockpile")) {
        *text = text[rest..].trim().to_string();
    }
}
