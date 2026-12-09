//! World events set off between sessions.

use super::*;

/// A happening the game master (Logos) sets off between sessions, often from
/// a player's proposal: news heard nearby for a day, plus optional effects.
#[derive(Deserialize)]
pub struct WorldEvent {
    pub text: String,
    #[serde(default)]
    pub place: Option<String>,
    /// Change a resource's stock at the place.
    #[serde(default)]
    pub resource: Option<ResourceChange>,
    /// Add to or take from a faction's stockpile (coins: its treasury).
    #[serde(default)]
    pub stockpile: Option<StockpileChange>,
    /// Health everyone at the place loses (a sickness, an attack); at most 40.
    #[serde(default)]
    pub harm: f32,
    /// A sickness at the place: each of the living there takes a fever, unless a ward holds it off.
    #[serde(default)]
    pub fever: bool,
    /// Wild creatures set loose at the place: kind -> how many, at most 6.
    #[serde(default)]
    pub beasts: Bag,
    /// A blight across the valley: item -> share (0-1) that rots in every
    /// stockpile and stall, and all of it standing in the fields. Packs keep theirs.
    #[serde(default)]
    pub blight: BTreeMap<String, f32>,
    /// Goods left lying at the place for whoever gets there first: a wreck, a cache.
    #[serde(default)]
    pub ground: Bag,
    /// Finds newly hidden in the country around the place, for explore: seven of the Library met
    /// at the searched-out Ashen Ruins to "explore the eastern arc" for sessions and had no
    /// explore to choose (1088-1091).
    #[serde(default)]
    pub finds: u32,
    /// Hired swords at the place (minions kept for coin) who take a recruiter's purse and leave
    /// the valley, newest first, what they carried dropped: the Brotherhood's thirteen at the
    /// Stair kept every raid off its 359,000 coins for 21 sessions (1080-1100).
    #[serde(default)]
    pub desert: u32,
    /// A fire breaks out at the place, a people's home (see sim::kindle).
    #[serde(default)]
    pub fire: bool,
}

#[derive(Deserialize)]
pub struct ResourceChange {
    pub item: String,
    pub delta: f32,
}

#[derive(Deserialize)]
pub struct StockpileChange {
    pub faction: String,
    pub items: BTreeMap<String, i64>,
}

pub fn world_event(world: &mut World, content: &Content, ev: &WorldEvent, log: &mut Log) -> Result<String, String> {
    let text = ev.text.trim();
    if text.is_empty() {
        return Err("the event needs a text".into());
    }
    let place = match &ev.place {
        Some(p) if !world.places.contains_key(p) => return Err(format!("unknown place {p}")),
        p => p.clone(),
    };
    let needs_place = || place.clone().ok_or_else(|| "this effect needs a place".to_string());
    if let Some(r) = &ev.resource {
        let p = needs_place()?;
        if !world.places[&p].resources.iter().any(|x| x.def.item == r.item) {
            return Err(format!("no {} at {p}", r.item));
        }
    }
    if let Some(sc) = &ev.stockpile {
        if !world.factions.contains_key(&sc.faction) {
            return Err(format!("unknown faction {}", sc.faction));
        }
        if let Some(k) = sc.items.keys().find(|k| *k != COINS && !content.items.contains_key(*k)) {
            return Err(format!("unknown item {k}"));
        }
    }
    if ev.harm > 0.0 || ev.fever || ev.finds > 0 || ev.desert > 0 {
        needs_place()?;
    }
    if !ev.beasts.is_empty() {
        needs_place()?;
        if let Some(k) = ev.beasts.keys().find(|k| !content.wild.contains_key(*k)) {
            return Err(format!("unknown beast {k}"));
        }
        if ev.beasts.values().sum::<u32>() > 6 {
            return Err("at most 6 beasts".into());
        }
    }
    if !ev.ground.is_empty() {
        needs_place()?;
        if let Some(k) = ev.ground.keys().find(|k| *k != COINS && !content.items.contains_key(*k)) {
            return Err(format!("unknown item {k}"));
        }
    }
    if let Some((k, _)) = ev.blight.iter().find(|(k, s)| !content.items.contains_key(*k) || !(0.0..=1.0).contains(*s)) {
        return Err(format!("blight needs a known item and a share 0-1: {k}"));
    }
    let burning = match (ev.fire, &place) {
        (false, _) => None,
        (true, Some(p)) => Some(world.factions.iter().find(|(_, f)| &f.home == p && world.markets.contains_key(p)).map(|(id, _)| id.clone()).ok_or("a fire needs a people's home")?),
        (true, None) => return Err("a fire needs a place".into()),
    };
    if let (Some(fid), Some(p)) = (&burning, &place) {
        if !world.fires.iter().any(|b| &b.place == p) {
            crate::sim::kindle(world, fid, p, log);
        }
    }
    let mut text = text.to_string();
    let mut rotted: Vec<String> = Vec::new();
    let mut fields = false;
    for (k, share) in &ev.blight {
        let rot = |n: &mut u32| {
            let r = (*n as f32 * share).round() as u32;
            *n -= r;
            r
        };
        let mut lost = Bag::new();
        for f in world.factions.values_mut() {
            if let Some(n) = f.stockpile.get_mut(k) {
                let r = rot(n);
                if r > 0 {
                    bag_add(&mut lost, &f.name, r);
                }
            }
        }
        for s in world.stalls.values_mut() {
            if let Some(n) = s.goods.get_mut(k) {
                let r = rot(n);
                if r > 0 {
                    bag_add(&mut lost, &format!("{}'s stall", s.name), r);
                }
            }
        }
        // What rots away entirely leaves no entry: a stall of only that ware was listed, empty, as selling (Oct 29 2026).
        for f in world.factions.values_mut() {
            f.stockpile.retain(|_, n| *n > 0);
        }
        for s in world.stalls.values_mut() {
            s.goods.retain(|_, n| *n > 0);
        }
        for r in world.places.values_mut().flat_map(|p| p.resources.iter_mut()).filter(|r| &r.def.item == k) {
            r.def.stock = 0.0;
            fields = true;
        }
        let name = &content.items[k].name;
        rotted.extend(lost.iter().map(|(who, n)| format!("{who} {n} {name}")));
    }
    if !ev.blight.is_empty() {
        let lost = if rotted.is_empty() { "nothing".into() } else { rotted.join(", ") };
        text += &format!(" Rotted in store: {lost}{}.", if fields { "; what stood in the fields is gone" } else { "" });
    }
    if !ev.ground.is_empty() {
        let p = place.as_ref().unwrap();
        text += &format!(" Lying at {} for whoever comes first: {}.", world.place_name(p), bag_text_coins(content, &ev.ground));
        for (k, v) in &ev.ground {
            bag_add(&mut world.places.get_mut(p).unwrap().ground, k, *v);
        }
    }
    if ev.finds > 0 {
        let p = place.as_ref().unwrap();
        let n = finds_left(world, content, p) + ev.finds;
        world.places.get_mut(p).unwrap().finds = Some(n);
        text += &format!(" {n} finds wait hidden around {} for whoever explores.", world.place_name(p));
    }
    let tick = world.tick;
    for (k, n) in &ev.beasts {
        for _ in 0..*n {
            let id = world.new_id();
            world.creatures.push(Creature::new(id, k, None, place.as_ref().unwrap()));
        }
    }
    if let Some(r) = &ev.resource {
        let res = world.places.get_mut(place.as_ref().unwrap()).unwrap().resources.iter_mut().find(|x| x.def.item == r.item).unwrap();
        res.def.stock = (res.def.stock + r.delta).max(0.0);
    }
    // The word goes wherever the way is known: 40 ashlar lay three sessions at the Kings'
    // Barrow, known to the one monk who heard it, while two peoples starved for stone (701).
    // What is left to gather goes with it, told after the change: told before, the Burnt Mint's
    // 60 new grave gold read "water (8)" to all and lay undug three sessions (1526-1529).
    if let Some(p) = &place {
        word_goes_round(world, p);
    }
    if let Some(sc) = &ev.stockpile {
        let f = world.factions.get_mut(&sc.faction).unwrap();
        for (k, v) in &sc.items {
            let held = if k == COINS { &mut f.treasury } else { f.stockpile.entry(k.clone()).or_default() };
            *held = (*held as i64 + v).max(0) as u32;
        }
        f.stockpile.retain(|_, v| *v > 0);
    }
    if ev.desert > 0 {
        let p = place.as_ref().unwrap();
        let mut hired: Vec<(u64, String)> = world.creatures.iter().filter(|m| &m.place == p && m.faction.is_some() && world.creature_kinds.get(&m.kind).is_some_and(|d| d.upkeep.contains_key(COINS))).map(|m| (m.id, m.faction.clone().unwrap())).collect();
        hired.sort_by_key(|h| std::cmp::Reverse(h.0));
        hired.truncate(ev.desert as usize);
        let mut gone = Bag::new();
        for (id, fid) in &hired {
            let i = world.creatures.iter().position(|m| m.id == *id).unwrap();
            let m = world.creatures.remove(i);
            for (k, v) in &m.carrying {
                bag_add(&mut world.places.get_mut(p).unwrap().ground, k, *v);
            }
            bag_add(&mut gone, &format!("{}(s) of {}", world.creature_kinds[&m.kind].name, world.factions[fid].name), 1);
        }
        if !gone.is_empty() {
            let left: Vec<String> = gone.iter().map(|(k, n)| format!("{n} {k}")).collect();
            text += &format!(" Gone with the recruiter: {}.", left.join(", "));
        }
    }
    if ev.fever {
        let p = place.as_ref().unwrap();
        let here: Vec<String> = world.characters.values().filter(|c| c.alive && &c.place == p && world.has_needs(c) && c.fever.is_none()).map(|c| c.id.clone()).collect();
        let sick: Vec<String> = here.into_iter().filter(|id| fall_ill(world, content, id, log)).collect();
        if !sick.is_empty() {
            text += &format!(" Taken by the fever: {}.", sick.iter().map(|id| world.char_name(id)).collect::<Vec<_>>().join(", "));
        }
    }
    log.push(tick, "world_event", place.as_deref(), &[], text.clone());
    if ev.harm > 0.0 {
        let p = place.as_ref().unwrap();
        let here: Vec<String> = world.characters.values().filter(|c| c.alive && &c.place == p).map(|c| c.id.clone()).collect();
        for id in here {
            hurt(world, content, &id, ev.harm.min(40.0), "hard times", log);
        }
    }
    world.news.push(News { tick, place, text: text.clone() });
    world.news.retain(|n| tick < n.tick + 24);
    Ok(text)
}

/// All who know the way to a place hear what lies and grows there now.
pub fn word_goes_round(world: &mut World, p: &str) {
    let mut stock = Bag::new();
    for r in world.places[p].resources.iter().filter(|r| r.def.stock >= 1.0) {
        bag_add(&mut stock, &r.def.item, r.def.stock.floor() as u32);
    }
    let (ground, now) = (world.places[p].ground.clone(), world.tick);
    let heard: Vec<String> = world.characters.values().filter(|c| c.alive && world.knows_way(&c.id, p)).map(|c| c.id.clone()).collect();
    for cid in heard {
        let s = world.characters.get_mut(&cid).unwrap().seen.entry(p.to_string()).or_default();
        (s.tick, s.ground, s.stock) = (now, ground.clone(), Some(stock.clone()));
    }
}
