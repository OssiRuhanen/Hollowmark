//! Building sites, purses, packs and stores, ruins, patrol odds.

use super::*;

/// A foundation costs nothing to lay: the builder puts in what they have of its cost and the
/// rest comes as people work on it. With packs of weight 100 a new quarter's 1600 stone can
/// only come a load at a time, and building must not become carrying goods about (the user, session 150).
pub(super) fn lay(world: &mut World, content: &Content, cid: &str, cost: &Bag, private: bool, common: bool) -> Bag {
    let c = &world.characters[cid];
    let usable = if private { own_goods(world, c) } else { unclaimed(world, content, &c.faction, usable_bag(world, c), cost) };
    let (give, covered) = cover(content, &usable, cost);
    let packed = in_pack(&world.characters[cid], &give);
    consume(world, cid, &give);
    if common {
        refund_paid(world, cid, &packed);
    }
    bag_missing(&covered, cost)
}

/// What a builder can put in from `usable` of what a construction `needs`: the pieces given,
/// and what they cover. A timber frame covers 24 plank, so a palisade far from home need not
/// be carried there 240 plank at a time (11 foundations planned for nights, session 193).
pub fn cover(content: &Content, usable: &Bag, needs: &Bag) -> (Bag, Bag) {
    let (give, covered, _) = cover_over(content, usable, needs);
    (give, covered)
}

/// `cover`, and what the stand-ins given cover beyond the need: a course broken for one stone leaves 23.
pub(super) fn cover_over(content: &Content, usable: &Bag, needs: &Bag) -> (Bag, Bag, Bag) {
    let (mut give, mut covered, mut over) = (Bag::new(), Bag::new(), Bag::new());
    // What is left once earlier needs took theirs: 60 ashlar given as ashlar were counted again for
    // the cathedral's stone, consume failed and all of it was marked in (Oct 29 2026).
    let left = |b: &str, give: &Bag| usable.get(b).copied().unwrap_or(0).saturating_sub(give.get(b).copied().unwrap_or(0));
    for (k, v) in needs {
        let mut rest = (*v).min(left(k, &give));
        bag_add(&mut give, k, rest);
        // The smallest first, so an hour's mending spends a wattle panel before a 24-stone course.
        let mut stand: Vec<(&String, u32)> = content.items.iter().filter_map(|(b, i)| i.stands_for.get(k).map(|n| (b, *n))).collect();
        stand.sort_by_key(|s| s.1);
        for (b, n) in stand {
            let pieces = left(b, &give).min(v.saturating_sub(rest).div_ceil(n));
            bag_add(&mut give, b, pieces);
            rest += pieces * n;
        }
        // A rolled piece is one of its kind: the Pact's store held 12 rolled iron-bossed shields while
        // its war college stood "wanting 13" and the day read "the stockpile holds none" (session 2352).
        // Last and the plainest first, so fine pieces stay while plain ones serve.
        let mut rolled: Vec<(&String, u32)> = usable.keys().filter(|b| b.split_once('@').is_some_and(|(x, _)| x == k)).map(|b| (b, content.items.get(b).map_or(0, |d| d.value))).collect();
        rolled.sort_by_key(|r| r.1);
        for (b, _) in rolled {
            let pieces = left(b, &give).min(v.saturating_sub(rest));
            bag_add(&mut give, b, pieces);
            rest += pieces;
        }
        bag_add(&mut over, k, rest.saturating_sub(*v));
        bag_add(&mut covered, k, rest.min(*v));
    }
    give.retain(|_, n| *n > 0);
    covered.retain(|_, n| *n > 0);
    over.retain(|_, n| *n > 0);
    (give, covered, over)
}

/// `usable` without the worked pieces another site of `fid` still wants by name, unless `needs`
/// names them too: over 20 vaulted arches went into the Library's guildhall as plank, 60 to an arch,
/// while its great building stood at 198 of 200 work wanting 24 arches and nothing else (sessions 2673-2675).
/// What stands for one (plank for wood) is no loss and goes in as before.
pub fn unclaimed(world: &World, content: &Content, fid: &str, mut usable: Bag, needs: &Bag) -> Bag {
    for s in world.places.values().flat_map(|p| &p.sites).filter(|s| s.faction.as_deref() == Some(fid)) {
        for (k, n) in s.needed.iter().filter(|(k, _)| !needs.contains_key(*k)) {
            if content.items.get(k).is_some_and(|d| d.stands_for.values().any(|m| *m > 1)) {
                let n = usable.get(k).map_or(0, |have| (*have).min(*n));
                bag_take(&mut usable, k, n);
            }
        }
    }
    usable
}

/// What `c` can put into site `s`: their own goods for a building of one's own, else the store's too, less what another site is owed.
pub(super) fn site_goods(world: &World, content: &Content, c: &Character, s: &Site) -> Bag {
    if own_site(content, s) { own_goods(world, c) } else { unclaimed(world, content, &c.faction, usable_bag(world, c), &s.needed) }
}

/// Whether `usable` covers all of `need`, each piece counted once.
pub fn covers(content: &Content, usable: &Bag, need: &Bag) -> bool {
    bag_has(&cover(content, usable, need).1, need)
}

/// What `usable` covers of each material, its stand-ins counted (a great quoin for 40 stone):
/// Bloodbriar's builders failed to mend for want of stone with 21 such courses in their store (session 718).
pub fn stood_for(content: &Content, usable: &Bag) -> Bag {
    let mut out = usable.clone();
    for (b, n) in usable {
        for (k, m) in content.items.get(b).map(|d| &d.stands_for).into_iter().flatten() {
            bag_add(&mut out, k, n * m);
        }
    }
    out
}

/// What a mending spends of `held` for `need`, and what its stand-ins leave over: a course broken for one stone leaves 23.
/// The spare was once counted from every piece given, so 2 ashlar for 1 ashlar and 2 stone left 22 stone (Oct 29 2026).
pub fn mend_spend(content: &Content, held: &Bag, need: &Bag) -> (Bag, Bag) {
    let (give, _, spare) = cover_over(content, held, need);
    (give, spare)
}

/// Lay out a construction here, a new `kind` or an upgrade of building `of`: the builder puts
/// in what they have of `cost` and sets to work, or only lays it out when they have none of it.
pub(super) fn lay_site(world: &mut World, content: &Content, cid: &str, why: &str, log: &mut Log, kind: &str, of: Option<&Building>, owner: Option<String>, cost: &Bag, work: u32, host: Option<&str>) {
    let c = &world.characters[cid];
    let (here, me, faction) = (c.place.clone(), c.name.clone(), host.map_or(c.faction.clone(), str::to_string));
    let def = &content.buildings[kind];
    // A commission takes from its host's store first, then from the builder's pack.
    let covered = host.map(|h| host_draw(world, content, h, &here, cost).1).unwrap_or_default();
    let private = owner.is_some() && !def.common();
    let needed = lay(world, content, cid, &bag_missing(&covered, cost), private, !private && host.is_none());
    let id = world.new_id();
    let mut purse = 0;
    let mine = |p: &crate::state::Pass| p.to == cid || world.characters.get(cid).is_some_and(|c| c.faction == p.to);
    let at = host.and_then(|h| world.passes.iter().position(|p| p.by == h && p.site == 0 && (p.build == kind || of.is_some_and(|b| p.build == format!("#{}", b.id))) && mine(p)));
    if let Some(p) = at.map(|i| &mut world.passes[i]) {
        p.site = id;
        purse = std::mem::take(&mut p.purse);
    }
    world.places.get_mut(&here).unwrap().sites.push(Site {
        id,
        kind: kind.to_string(),
        faction: Some(faction),
        started_by: cid.to_string(),
        work_done: 0.0,
        work_needed: work as f32,
        upgrade: of.map(|b| b.id),
        owner: owner.clone(),
        materials: if needed.is_empty() { 0 } else { cost.values().sum() },
        needed: needed.clone(),
        hands: vec![cid.to_string()],
        purse,
        cost: cost.clone(),
    });
    let rest = if needed.is_empty() { String::new() } else { format!(" It still wants {}; anyone may bring it.", content.bag_text(&needed)) };
    let (said, laying, working) = match of {
        None => (format!("{me} lays the foundations of a {}{} at {}.{rest}", def.name, owner.as_ref().map_or(String::new(), |o| format!(" for {}", world.char_name(o))), world.place_name(&here)), format!("laying the foundations of a {}", def.name), format!("building a {}", def.name)),
        Some(b) => (format!("{me} begins upgrading the {} #{} at {} to level {}.{rest}", def.name, b.id, world.place_name(&here), b.level + 1), format!("laying out the {} upgrade", def.name), format!("upgrading the {}", def.name)),
    };
    log.push(world.tick, "build_start", Some(&here), &[cid], said);
    if needed == *cost {
        start(world, cid, Action::Supply { site: id }, laying, 1, why, Bag::new());
        return;
    }
    let hours = (def.work as u64).min(4);
    start(world, cid, Action::Work { site: id, hours: hours as u32 }, working, hours, why, Bag::new());
}

pub(super) fn build_speed(content: &Content, o: &Character) -> f32 {
    skill_mult(o, "building") * tool_mult(o, content, "building") * vigour(content, o)
}

/// The work a site's goods still allow once those at work on it now have done theirs, and who they are.
pub(super) fn site_room<'a>(world: &'a World, content: &Content, cid: &str, s: &Site) -> (f32, Vec<(&'a Character, u64)>) {
    let busy: Vec<(&Character, u64)> = world.characters.values().filter(|o| o.id != cid && o.place == world.characters[cid].place && o.alive)
        .filter_map(|o| o.activity.as_ref().filter(|a| matches!(a.action, Action::Work { site: x, .. } if x == s.id)).map(|a| (o, a.ends.saturating_sub(world.tick)))).collect();
    let room = s.work_allowed() - s.work_done - busy.iter().map(|(o, h)| *h as f32 * build_speed(content, o)).sum::<f32>();
    (room, busy)
}

/// Working on a construction brings what the worker has at hand of what it still wants.
/// A construction of one's own takes only what its workers carry; a common one takes from stores too.
pub fn own_site(content: &Content, s: &Site) -> bool {
    s.owner.is_some() && !content.buildings[&s.kind].common()
}

/// An upgrade begun here that has had all the work its goods allow, and one has none of what it wants:
/// "upgrade" named it again only to fail, 38 times in w1 sessions 1830-1852 (the ossuary, a lighthouse
/// short of isinglass, the thieves' guild short of candles), while working on it names what to fetch.
/// Since a copy's raising joins the one of its kind rising here (fix wake 2204), that one's stall stalls
/// every copy: Bennet, Stellari and Fuocanti were offered "Great Granary x4" and failed on the stalled one.
pub(super) fn stalled_upgrade(world: &World, content: &Content, c: &Character, b: &Building) -> bool {
    let joins = content.buildings.get(&b.kind).is_some_and(|d| d.stash == 0);
    world.places[&c.place].sites.iter().any(|s| (s.upgrade == Some(b.id) || joins && s.upgrade.is_some() && s.kind == b.kind && s.faction.as_deref() == Some(c.faction.as_str())) && !s.needed.is_empty() && s.work_done + 0.01 >= s.work_allowed() && {
        cover(content, &site_goods(world, content, c, s), &s.needed).1.is_empty()
    })
}

pub(super) fn bring(world: &mut World, content: &Content, cid: &str, here: &str, site: u64, only: Option<&Bag>) -> Bag {
    // One raising a commission draws on its host's store at home first.
    let host = world.passes.iter().find(|p| p.site == site && holds(world, &world.characters[cid], p)).map(|p| p.by.clone());
    let mut from_host = Bag::new();
    if let (Some(h), Some(s)) = (host, world.places[here].sites.iter().find(|s| s.id == site)) {
        let needs = s.needed.clone();
        let (give, covered) = host_draw(world, content, &h, here, &needs);
        let s = world.places.get_mut(here).unwrap().sites.iter_mut().find(|s| s.id == site).unwrap();
        for (k, v) in &covered {
            bag_take(&mut s.needed, k, *v);
        }
        from_host = give;
    }
    let Some(s) = world.places[here].sites.iter().find(|s| s.id == site) else { return Bag::new() };
    let mut usable = site_goods(world, content, &world.characters[cid], s);
    // Goods given by name go in, another site's or not.
    if let Some(only) = only {
        let c = &world.characters[cid];
        usable = if own_site(content, s) { usable } else { usable_bag(world, c) }.into_iter().filter_map(|(k, v)| only.get(&k).map(|n| (k, v.min(*n)))).collect();
    }
    let (got, covered) = cover(content, &usable, &s.needed);
    // The purse pays for what comes out of one's own pack or home, not the common store.
    let own = own_goods(world, &world.characters[cid]);
    let worth: u32 = got.iter().map(|(k, v)| (*v).min(own.get(k).copied().unwrap_or(0)) * site_pays(world, content, s, k)).sum();
    let common = s.faction.as_deref() == Some(world.characters[cid].faction.as_str()) && !own_site(content, s);
    let packed = in_pack(&world.characters[cid], &got);
    consume(world, cid, &got);
    if common {
        refund_paid(world, cid, &packed);
    }
    let s = world.places.get_mut(here).unwrap().sites.iter_mut().find(|s| s.id == site).unwrap();
    for (k, v) in &covered {
        bag_take(&mut s.needed, k, *v);
    }
    let paid = worth.min(s.purse);
    s.purse -= paid;
    world.characters.get_mut(cid).unwrap().coins += paid;
    let mut got = got;
    for (k, v) in from_host {
        bag_add(&mut got, &k, v);
    }
    got
}

/// What a construction's purse pays an hour of work on it.
pub const SITE_WAGE: u32 = 5;

/// What a construction's purse pays for one of a material it still wants, brought from one's pack:
/// the going price, or while the purse is fat and little is left to bring, half the purse shared
/// over what is left, at most 20 times its worth. The Brotherhood's watchtower stood 58 plank short
/// with 16,237 coins in its purse that paid 3 a plank, and nobody brought any (session 1119).
pub fn site_pays(world: &World, content: &Content, s: &crate::state::Site, item: &str) -> u32 {
    let left: u32 = s.needed.values().sum();
    let cap = 20 * content.items.get(item).map_or(1, |d| d.value.max(1));
    going_price(world, content, item).max((s.purse / (2 * left.max(1))).min(cap))
}

/// "; its purse of 900 coins pays you 5 an hour and, for what you bring from your pack, plank 12c".
pub fn purse_text(world: &World, content: &Content, s: &Site) -> String {
    if s.purse == 0 { return String::new() }
    let each: Vec<String> = s.needed.keys().take(3).map(|k| format!("{} {}c", content.item_name(k), site_pays(world, content, s, k))).collect();
    format!("; its purse of {} coins pays you {SITE_WAGE} an hour and, for what you bring from your pack, {}", s.purse, each.join(", "))
}

/// Whose a construction is when not one's own: Merrit worked stone and wood and put 871 coins
/// into "my hearth" #28787, Brother Malachias's of the Last Dawn (session 594).
pub fn site_whose(world: &World, c: &Character, s: &crate::state::Site) -> String {
    let people = s.faction.as_ref().filter(|f| **f != c.faction).and_then(|f| world.factions.get(f)).map(|f| f.name.clone());
    // A masked owner is not named: the guise's name on their people's site gave them away (session 2432).
    let name = |o: &str| if world.characters.get(o).is_some_and(|x| world.guise(x).is_some()) { "another".into() } else { world.char_name(o) };
    match (s.owner.as_deref().filter(|o| *o != c.id), people) {
        (Some(o), Some(p)) => format!(", {}'s own of {p}, not yours", name(o)),
        (Some(o), None) => format!(", {}'s own, not yours", name(o)),
        (None, Some(p)) => format!(", {p}'s, not your people's"),
        (None, None) => String::new(),
    }
}

/// One's own home if it stands here (only homes have a stash).
pub(super) fn home_here<'a>(world: &'a World, c: &Character) -> Option<&'a Building> {
    world.places.get(&c.place)?.buildings.iter().find(|b| b.owner.as_deref() == Some(c.id.as_str()) && !b.stash.is_empty())
}

/// One's own goods here: the pack, and the home or chest when standing at it. Elspeth carried 60 hive
/// frames out of her home and back 13 times between laying an apiary and working it (session 381).
/// Brother Malachias put 9 flax in his chest at the Tithe Barn and was told "missing 1 flax" twice
/// dipping candles beside it (session 579).
pub fn own_goods(world: &World, c: &Character) -> Bag {
    let mut bag = c.inventory.clone();
    let chest = Some(&c.chest).filter(|_| world.factions.get(&c.faction).is_some_and(|f| f.home == c.place));
    for (k, v) in home_here(world, c).map(|h| &h.stash).into_iter().chain(chest).flatten().filter(|(k, _)| *k != COINS) {
        bag_add(&mut bag, k, *v);
    }
    bag
}

/// Take up to `n` of an item from one's home here, then one's chest here; what is still wanted.
pub(super) fn draw_stored(world: &mut World, cid: &str, k: &str, n: u32) -> u32 {
    let (here, faction) = (world.characters[cid].place.clone(), world.characters[cid].faction.clone());
    let mut rest = n;
    if let Some(h) = world.places.get_mut(&here).unwrap().buildings.iter_mut().find(|b| b.owner.as_deref() == Some(cid) && !b.stash.is_empty()) {
        let m = h.stash.get(k).copied().unwrap_or(0).min(rest);
        bag_take(&mut h.stash, k, m);
        rest -= m;
    }
    if rest > 0 && world.factions.get(&faction).is_some_and(|f| f.home == here) {
        let chest = &mut world.characters.get_mut(cid).unwrap().chest;
        let m = chest.get(k).copied().unwrap_or(0).min(rest);
        bag_take(chest, k, m);
        rest -= m;
    }
    rest
}

/// Everything usable for building/crafting at this place: own goods plus
/// the faction stockpile when at home.
pub fn usable_bag(world: &World, c: &Character) -> Bag {
    let mut bag = own_goods(world, c);
    // A recipe may cost coins (hiring a sellsword); they come from the purse.
    if c.coins > 0 {
        bag_add(&mut bag, COINS, c.coins);
    }
    if let Some(f) = world.factions.get(&c.faction) {
        if f.home == c.place {
            for (k, v) in &f.stockpile {
                bag_add(&mut bag, k, *v);
            }
        }
    }
    bag
}

/// A rite's implement (kept, not spent) is at hand in the pack, or at home in one's chest or
/// the people's store, a masterwork of it too: Jack and Bob at Bloodbriar failed the litter drill
/// 3 times in session 1972, told to carry a litter while the Pact's store there held four.
pub fn rite_tool_at_hand(world: &World, c: &Character, k: &str) -> bool {
    usable_bag(world, c).iter().any(|(x, n)| *n > 0 && (x == k || x.split_once('@').is_some_and(|(b, _)| b == k)))
}

/// A rite shared at table (a feast rite: all at it eat their fill) is set from what one's people awake
/// here carry of its goods too, each bringing a share: the Pact made 290, 191 and 297 offers among its
/// own for the litter drill's bread and salve in sessions 1976-1978, 4 in 5 turned down, while 16 bread
/// lay in its folk's packs at Bloodbriar and each meant to hold the drill alone.
pub fn shared_table(r: &RecipeDef) -> bool {
    r.feast && r.rite.is_some()
}

/// What of a rite's goods one's people awake here bring to the table, the fullest pack first.
pub(super) fn table_kin<'a>(world: &'a World, c: &Character) -> Vec<&'a Character> {
    let mut kin: Vec<&Character> = present(world, &c.id).into_iter().filter(|o| !o.asleep && !c.faction.is_empty() && o.faction == c.faction).collect();
    kin.sort_by_key(|o| std::cmp::Reverse(o.inventory.values().sum::<u32>()));
    kin
}

/// The goods a craft can draw on: `usable_bag`, and at a shared table one's people's packs here.
pub fn rite_bag(world: &World, c: &Character, r: &RecipeDef) -> Bag {
    let mut bag = usable_bag(world, c);
    if shared_table(r) {
        for o in table_kin(world, c) {
            for k in r.inputs.keys() {
                bag_add(&mut bag, k, o.inventory.get(k).copied().unwrap_or(0));
            }
        }
    }
    bag
}

/// Where a rite's missing good is had, outside one's own people first: a shared table already counts
/// one's people's packs here, so offering them coin for it is no way. Then the store order, at home.
pub fn rite_ways(world: &World, content: &Content, c: &Character, r: &RecipeDef, item: &str, short: u32) -> Vec<String> {
    let mut src = crate::view::missing_sources(world, content, c, item);
    let kin: Vec<String> = table_kin(world, c).iter().map(|o| format!("offer {} a trade", world.char_name(&o.id))).collect();
    if shared_table(r) {
        src.retain(|s| !kin.iter().any(|k| s.starts_with(k.as_str())));
    }
    // A store abroad that holds what is short, though less than the 20 a need's sources ask: the League's
    // 16 salves went unnamed while the Pact bid 100 coins a salve among its own (session 1978).
    let hours = world.distances(&c.place, &c.id);
    let near = crate::view::foreign_stores(world, c).filter(|(fid, _)| !world.is_hostile(fid, &c.faction))
        .filter_map(|(fid, o)| Some((*hours.get(&o.home)?, fid, o, *o.stockpile.get(item).filter(|n| **n >= short)?)))
        .filter(|x| x.0 <= 12 && !src.iter().any(|s| s.contains(&format!("[{}] keeps", x.1)))).min_by_key(|x| x.0);
    if let Some((h, fid, o, n)) = near {
        let at = if h == 0 { "here".to_string() } else { format!("{h}h away") };
        src.push(format!("{} [{fid}] keeps {n} in store at {} ({at}): order it of them (maker \"{fid}\"), or deal with their people", o.name, world.place_name(&o.home)));
    }
    // And the nearest market abroad that sells it (a need's sources name only the one here and at home).
    let mart = world.markets.iter().filter(|(pid, m)| m.stock.get(item).is_some_and(|n| *n >= short) && !c.lich && crate::economy::open_to(world, &c.faction, pid) && !src.iter().any(|s| s.contains(&format!("market at {}", world.place_name(pid)))))
        .filter_map(|(pid, m)| Some((*hours.get(pid)?, pid, m.stock[item]))).filter(|x| x.0 <= 12).min_by_key(|x| x.0);
    if let Some((h, pid, n)) = mart {
        let at = if h == 0 { "here".to_string() } else { format!("{h}h away") };
        src.push(crate::view::market_way(world, content, c, pid, &at, n, item));
    }
    // Other peoples' folk here first among those to ask.
    src.sort_by_key(|s| !s.starts_with("offer ") || kin.iter().any(|k| s.starts_with(k.as_str())));
    crate::view::rank_sources(c, &mut src);
    // One's own order first, then what other peoples hold, then one's own making.
    let abroad = |s: &String| s.starts_with("buy at") || s.contains(" in store at ") || s.starts_with("offer ");
    src.sort_by_key(|s| if s.starts_with("your order") { 0 } else if abroad(s) { 1 } else { 2 });
    src.truncate(3);
    let home = world.factions.get(&c.faction).is_some_and(|f| f.home == c.place);
    if home && (store_cap(world, &c.faction) > 0 || c.coins >= 100) && !world.orders.iter().any(|o| o.store == c.faction && o.item == item) {
        src.push(format!("order {short} for your people's store (its treasury pays; from another people, maker their id)"));
    }
    src
}

pub fn char_has(c: &Character, bag: &Bag) -> bool {
    bag.iter().all(|(k, v)| {
        if k == COINS { c.coins >= *v } else { c.inventory.get(k).copied().unwrap_or(0) >= *v }
    })
}

/// Take a bag from someone who gives it away, or say what they do carry: Aldric
/// deposited 102 wood that was already in eleven times (wild session 88).
pub fn hand_out(world: &mut World, content: &Content, cid: &str, items: &Bag) -> Result<(), String> {
    // Grist bid the Vel stockpile take the 19 bones in his home beside it 13 times (session 492), and
    // Archeon bade Ted take 68 plank from the chest beside him twice, told he carried none (session 738):
    // the home or chest one stands at gives, as it pays for crafts.
    let c = &world.characters[cid];
    let own = own_goods(world, c);
    let short: Bag = items.iter().filter(|(k, _)| *k != COINS).map(|(k, n)| (k.clone(), n.saturating_sub(c.inventory.get(k).copied().unwrap_or(0)))).filter(|(_, n)| *n > 0).collect();
    if !short.is_empty() && items.iter().all(|(k, n)| k == COINS || own.get(k).copied().unwrap_or(0) >= *n) {
        for (k, n) in &short {
            draw_stored(world, cid, k, *n);
        }
        char_give(world.characters.get_mut(cid).unwrap(), &short);
    }
    if char_take(world.characters.get_mut(cid).unwrap(), items) {
        return Ok(());
    }
    // Hester tried four times to hand Cerys six wheat she had put into the Ashford stockpile
    // beside her, told only "you carry 0 wheat" (session 402): say where it lies.
    let c = &world.characters[cid];
    let mut e = lacking(world, content, c, items);
    if e.contains(LEFT_PACK) {
        return Err(left_pack(world, content, cid, items, e));
    }
    for k in items.keys().filter(|k| *k != COINS && c.inventory.get(*k).copied().unwrap_or(0) < items[*k]) {
        e += &where_to_get(world, content, c, k, true);
    }
    Err(e)
}

pub(super) fn lacking(world: &World, content: &Content, c: &Character, items: &Bag) -> String {
    // Only what falls short is named: Archeon's drop of 14 goods listed all 14 as lacking beside the 4
    // bones and 21 charcoal he carried (session 2536).
    let held = |k: &String| if k == COINS { c.coins } else { c.inventory.get(k).copied().unwrap_or(0) };
    let short: Bag = items.iter().filter(|(k, n)| held(k) < **n).map(|(k, n)| (k.clone(), *n)).collect();
    let short = if short.is_empty() { items.clone() } else { short };
    let have: Bag = short.keys().map(|k| (k.clone(), held(k))).collect();
    format!("you don't have {}; you carry {}{}", bag_text_coins(content, &short), bag_text_coins(content, &have), gone_from_pack(world, content, c, &short))
}

/// Pete gave Jaquki his bone broth, then tried 9 times in 7 hours to store, stash or give it on a plan
/// to "share the broth and egg", told only that he carried none (session 1257): say where it went.
pub(super) fn gone_from_pack(world: &World, content: &Content, c: &Character, items: &Bag) -> String {
    let tick = world.tick;
    let gone: Vec<&String> = items.keys().filter(|k| *k != COINS && c.inventory.get(*k).is_none_or(|n| *n == 0)).collect();
    // Jack stored his cutpurse's dummy, Archeon took it out to drill, and Jack tried 19 more times over
    // two days to store or give it, past the deeds he still remembered (session 1260): gear a mate now
    // carries is theirs to store.
    let mate = || gone.iter().filter(|k| content.items.get(**k).is_some_and(|d| d.wear > 0.0)).find_map(|k| {
        let mut mates: Vec<&Character> = world.characters.values().filter(|m| m.id != c.id && m.faction == c.faction && m.alive && m.inventory.get(*k).is_some_and(|n| *n > 0)).collect();
        mates.sort_by_key(|m| m.place != c.place);
        let m = mates.first()?;
        let here = if m.place == c.place { " here" } else { "" };
        Some(format!("; {} of your people carries the {}{here} now: {LEFT_PACK} and is theirs to store, so that part of your plan is done: drop it, or ask them for it", m.name, content.item_name(k)))
    });
    // Beard gave Jack his iron mail at 14:00, tried to give it again 27 hours later and was told Bob
    // (who held another) carried it (chat note 257.1, session 1464): a deed of the last two days counts.
    let deed = c.thoughts.iter().rev().filter(|t| t.tick + 48 >= tick && t.failed.is_none()).find_map(|t| {
        let when = ["", "yesterday ", "two days ago "][(day_of(tick) - day_of(t.tick)).min(2) as usize];
        let args = &t.action[t.action.find(" {\"")?..];
        let what: Vec<String> = gone.iter().filter(|k| args.contains(&format!("\"{k}\"")) || args.contains(&format!("\"{}\"", content.item_name(k)))).map(|k| content.item_name(k)).collect();
        let done = [("give", "gave away"), ("deposit", "stored"), ("put goods", "put away"), ("sell", "sold"), ("keep your one stall", "put on your stall")]
            .iter().find(|(p, _)| t.action.starts_with(p))?.1;
        (!what.is_empty()).then(|| format!("; {when}at {}:00 you {done} the {}: {LEFT_PACK}, so that part of your plan is done: drop it and do the next thing", hour_of(t.tick), what.join(", ")))
    });
    deed.or_else(mate).unwrap_or_default()
}

pub(super) const LEFT_PACK: &str = "it has left your pack";

/// A plan still naming goods that left the pack is cleared with the refusal, as one storing what is in already.
pub(super) fn left_pack(world: &mut World, content: &Content, cid: &str, items: &Bag, e: String) -> String {
    if e.contains(LEFT_PACK) {
        stored_done(world, content, cid, items);
    }
    e
}

pub fn char_take(c: &mut Character, bag: &Bag) -> bool {
    if !char_has(c, bag) {
        return false;
    }
    for (k, v) in bag {
        if k == COINS {
            c.coins -= v;
        } else {
            bag_take(&mut c.inventory, k, *v);
        }
    }
    true
}

pub fn char_give(c: &mut Character, bag: &Bag) {
    for (k, v) in bag {
        if k == COINS {
            c.coins += v;
        } else {
            bag_add(&mut c.inventory, k, *v);
        }
    }
}

/// Consume `cost` from inventory first, then one's home here, then the faction stockpile (at home).
/// A spirit called back rises hurt where it was called, and a fallen leader takes the crown back.
/// It rises fed: Brother Malachias, who starved, would have risen at hunger 100 at the Hollow
/// Altar, where only water grows, and died again within ten hours (session 468).
/// The risen remember their death and how long they lay dead, and wake to a new day: Jaquki's
/// day ended at "turns pale and sick after eating" with her old plan, and nothing told her she
/// had been killed (session 472).
pub fn rise(world: &mut World, who: &str, here: &str) {
    let (tick, at) = (world.tick, world.place_name(here));
    let r = world.characters.get_mut(who).unwrap();
    (r.alive, r.spirit, r.offered, r.health, r.place, r.activity, r.asleep) = (true, false, 0, 40.0, here.to_string(), None, false);
    // Death ends a gaol term: one raised mid-sentence sat held at the altar (review of Oct 23).
    (r.hunger, r.thirst, r.gaoled, r.bail) = (0.0, 0.0, 0, 0);
    // Nor do the work, company or fetters of the life before go on.
    (r.steady, r.follows, r.held, r.fettered) = (None, String::new(), 0, None);
    let days = (tick - r.died) / 24;
    let text = format!("I {}, and lay dead {days} days; on Day {} the gods raised me at {at}. My goods lay where I fell, and the world has moved on without me.", crate::view::death(r), day_of(tick));
    r.mind.today.clear();
    r.mind.plan.clear();
    r.mind.memories.push(Memory { tick, text });
    // The cause goes with the death: a players' agent read Father Cain's on his card, alive, and
    // put aim after aim to raise him (the bug hunt, Nov 20 2026).
    r.died_of.clear();
    if r.leader {
        let faction = r.faction.clone();
        for o in world.characters.values_mut().filter(|o| o.faction == faction && o.id != who) {
            o.leader = false;
        }
    }
}

pub(super) fn consume(world: &mut World, cid: &str, cost: &Bag) -> bool {
    consume_from(world, cid, cost, false)
}

/// With `common_first` a craft at home spends the stockpile before one's home and chest: Bennet
/// kept twelve seed wheat in his chest and his sowing ate it three times while the stockpile
/// beside him held wheat (session 849).
pub(super) fn consume_from(world: &mut World, cid: &str, cost: &Bag, common_first: bool) -> bool {
    let c = &world.characters[cid];
    if !bag_has(&usable_bag(world, c), cost) {
        return false;
    }
    let (faction, here) = (c.faction.clone(), c.place.clone());
    let at_home = world.factions.get(&faction).is_some_and(|f| f.home == here);
    for (k, v) in cost {
        let c = world.characters.get_mut(cid).unwrap();
        if k == COINS {
            c.coins -= v;
            continue;
        }
        let own = c.inventory.get(k).copied().unwrap_or(0).min(*v);
        bag_take(&mut c.inventory, k, own);
        let mut rest = v - own;
        if common_first && at_home {
            let pile = &mut world.factions.get_mut(&faction).unwrap().stockpile;
            let m = pile.get(k).copied().unwrap_or(0).min(rest);
            bag_take(pile, k, m);
            rest -= m;
        }
        let rest = draw_stored(world, cid, k, rest);
        if rest > 0 && at_home {
            bag_take(&mut world.factions.get_mut(&faction).unwrap().stockpile, k, rest);
        }
    }
    true
}

/// Raivo ordered "keeping_food" three times and Gareth took a "horn" from home (session 741), told only
/// it was unknown: name the goods that share a word with it or are of its kind, keeping food first.
pub(super) fn unknown_item(content: &Content, k: &str) -> String {
    // Alban ordered a "great hall foundation" about ten times from three makers (session 786).
    let key = format!("_{}_", k.to_lowercase().replace(|ch: char| !ch.is_alphanumeric(), "_"));
    if let Some((_, b)) = content.buildings.iter().filter(|(id, _)| key.contains(&format!("_{id}_"))).max_by_key(|(id, _)| id.len()) {
        // Alban asked for a "portable_pot_still" and was told only to build a still (the bug hunt, Nov 20 2026).
        let kit = content.items.iter().find(|(k, d)| !k.starts_with("broken_") && d.serves.is_some() && d.serves == b.station).map_or(String::new(), |(k, d)| format!("; or carry {} ({k}), which serves as one", d.name));
        return format!("a {} is a building, not goods: a builder of your people lays its foundations where it shall stand (build), with you as owner if you pay them{kit}", b.name);
    }
    if key.contains("_foundation") {
        return format!("'{k}' is not goods: a builder of your people lays foundations where the building shall stand (build)");
    }
    let words: Vec<String> = k.to_lowercase().split(|ch: char| !ch.is_alphanumeric()).filter(|w| w.len() >= 3).map(String::from).collect();
    let mut like: Vec<_> = content.items.iter().filter(|(id, d)| {
        let name = format!("{id} {}", d.name).to_lowercase();
        words.iter().any(|w| d.kind == *w || name.split(|ch: char| !ch.is_alphanumeric()).any(|n| n == w))
    }).collect();
    // Aki took "sea_silk" three times, told of six silk goods but not the bolt of sea-silk (session 852).
    let tail = key.trim_end_matches('_').to_string();
    // Fuocanti asked Raivo for "iron" (session 2636) and was told of coffers and lances, not iron ore
    // or ingot: an item whose id begins with the word is as close as one whose name ends with it,
    // and of the close ones the plainest name (fewest words) comes first.
    let close = |id: &String, d: &crate::content::ItemDef| !(words.contains(id) || format!("_{id}_").starts_with(&key)
        || format!("_{}", d.name.to_lowercase().replace(|ch: char| !ch.is_alphanumeric(), "_")).ends_with(&tail));
    let plain = |d: &crate::content::ItemDef| d.name.split(|ch: char| !ch.is_alphanumeric()).filter(|w| !w.is_empty()).count();
    like.sort_by(|a, b| close(a.0, a.1).cmp(&close(b.0, b.1)).then(a.1.spoils.total_cmp(&b.1.spoils)).then(plain(a.1).cmp(&plain(b.1))).then(b.1.value.cmp(&a.1.value)));
    let like: Vec<&str> = like.iter().take(6).map(|(id, _)| id.as_str()).collect();
    if like.is_empty() {
        format!("'{k}' is not a known item: name the goods themselves, e.g. {{\"plank\": 1}}")
    } else {
        format!("'{k}' is not a known item; goods by that word: {}", like.join(", "))
    }
}

pub(super) fn bag_parse_check(content: &Content, bag: &Bag) -> Result<(), String> {
    for (k, v) in bag {
        if k != COINS && !content.items.contains_key(k) {
            return Err(unknown_item(content, k));
        }
        if *v == 0 {
            // Hester sold her guardian gargoyle 0 times to the caravan to keep it (session 522).
            return Err(format!("an amount of 0 moves nothing, and what you keep needs no doing: it stays yours; to move some, say how many {} (at least 1), e.g. {{\"{k}\": 5}}", if k == COINS { "coins".into() } else { content.item_name(k) }));
        }
    }
    if bag.is_empty() {
        return Err("no items named: items must list what changes hands, e.g. {\"plank\": 2}; to speak, use talk".into());
    }
    Ok(())
}

/// Why a building is idle, if it is: nobody needs it, so anyone may pull it down for half its
/// materials. In w1 (session 287) about 140 of 375 buildings did nothing: second ovens and mills
/// beside better ones, wells nobody drew from, houses with no newcomers to fill them.
pub fn idle(world: &World, content: &Content, place: &str, b: &Building) -> Option<&'static str> {
    let d = content.buildings.get(&b.kind)?;
    if b.owner.is_some() || d.defense != 0 || d.plots > 0 || d.storage > 0 || d.minion_capacity > 0 || d.pens > 0 || d.anchor || d.hides {
        return None;
    }
    let p = &world.places[place];
    let mut why = None;
    if let Some(st) = &d.station {
        // A better one here, or one as good and older, open to all for nothing, serves instead.
        let spare = |x: &Building| x.id != b.id && x.rule.is_empty() && x.fee == 0 && content.buildings.get(&x.kind).and_then(|e| e.station.as_ref()) == Some(st) && (x.power() > b.power() || x.power() == b.power() && x.id < b.id);
        if !p.buildings.iter().any(spare) {
            return None;
        }
        why = Some("another like it serves here");
    }
    if d.resource.is_some() {
        if !p.resources.iter().any(|r| r.building == Some(b.id) && r.used > 0 && world.tick > r.used + IDLE_DAYS * 24) {
            return None;
        }
        why = Some("nobody has worked it for a week");
    }
    if d.housing > 0 {
        if world.characters.values().filter(|c| c.alive).count() < crate::state::NEWCOMER_LIMIT {
            return None;
        }
        why = why.or(Some("no newcomers come to live in it"));
    }
    why
}

/// A source unworked this long is idle.
pub(super) const IDLE_DAYS: u64 = 7;

/// A building worn to nothing and unused this long falls to ruin.
pub const RUIN_DAYS: u64 = 30;

/// Built of this many goods or more, a building is too dear to lose to wear or weather.
pub(super) const LASTING_COST: u32 = 200;

/// Whether a building only falls to a hand (burnt, raided, pulled down), never to ruin or a storm:
/// raised past its first level, a path's hall or what its rank opened, or dear to build. Worn, it
/// works at half till mended. In w1 (days 8282-8782) 79 fell so: thieves' guilds 9 times, a
/// merchants' guild of level 6, an admiralty, harvest halls, and the path's rank went with them (the user, Dec 2 2026:
/// a whole build order lost to wear is only annoying).
pub fn lasting(content: &Content, b: &Building) -> bool {
    let Some(d) = content.buildings.get(&b.kind) else { return true };
    b.level > 1 || d.path_rank > 0 || content.paths.values().any(|p| p.hall == b.kind) || d.cost.values().sum::<u32>() >= LASTING_COST
}

/// Buildings worn to nothing that nobody has worked at, gathered from or mended for
/// RUIN_DAYS: they fall in. In w1 (session 475) 328 of 339 buildings stood below 25%
/// and none had been mended in ten days; about 160 did nothing. Defences, halls that
/// keep minions or open plots, and stores and homes at their people's home stand on.
pub fn ruins(world: &World, content: &Content) -> Vec<(String, u64)> {
    let mut out = vec![];
    for (pid, p) in &world.places {
        let home = |b: &Building| b.faction.as_ref().and_then(|f| world.factions.get(f)).is_some_and(|f| &f.home == pid);
        for b in p.buildings.iter().filter(|b| b.condition <= 0.0) {
            let Some(d) = content.buildings.get(&b.kind) else { continue };
            // A harbour is used by the ships that sail its lanes and the caravan's boats, not by hands
            // at it: all six the valley built fell to ruin, the League's with its shipyard beside it (session 1514).
            if lasting(content, b) || d.defense != 0 || d.plots > 0 || d.minion_capacity > 0 || d.pens > 0 || d.anchor || d.hides || d.gaol > 0 || d.harbour || d.yard || (d.storage > 0 || d.housing > 0) && (home(b) || b.owner.is_some()) {
                continue;
            }
            let used = p.resources.iter().filter(|r| r.building == Some(b.id)).map(|r| r.used).fold(b.used, u64::max);
            if world.tick > used + RUIN_DAYS * 24 {
                out.push((pid.clone(), b.id));
            }
        }
    }
    out
}

/// Enemy buildings here that may be burnt: away from their people's home, with
/// none of those people awake here and none of their guards holding the place.
pub fn razable<'a>(world: &'a World, c: &Character) -> Vec<&'a Building> {
    world.places[&c.place].buildings.iter().filter(|b| {
        let Some(fid) = b.faction.as_deref() else { return false };
        b.condition > 0.0 && world.is_hostile(fid, &c.faction)
            && world.factions.get(fid).is_some_and(|f| f.home != c.place)
            // Its folk hidden in a hideout here guard it too: present() leaves them out (chat note 180.1).
            && !world.characters.values().any(|o| o.alive && !o.asleep && o.faction == fid && o.place == c.place && !travelling(o))
            && crate::creatures::holders(world, fid, &c.place).is_empty()
    }).collect()
}

/// Burnt on its holder's land, the land is scorched: half of what grows there (not water) is spoilt
/// and nothing grows back for a week (players, Nov 8 2026: war should eat resources).
pub fn scorch(world: &mut World, content: &Content, place: &str, fid: &str) {
    let tick = world.tick;
    let p = world.places.get_mut(place).unwrap();
    if p.occupier.as_ref().or(p.owner.as_ref()).map(String::as_str) != Some(fid) {
        return;
    }
    if p.scorched <= tick {
        for r in p.resources.iter_mut().filter(|r| !content.items.get(&r.def.item).is_some_and(|d| d.drawn)) {
            r.def.stock = (r.def.stock / 2.0).floor();
        }
    }
    p.scorched = tick + SCORCH_DAYS * 24;
}

/// An enemy building of `fid`'s here it may burn: away from its people's home, none of them awake
/// by it and no minions of theirs holding the place.
pub fn burnable(world: &World, fid: &str, place: &str) -> Option<u64> {
    world.places[place].buildings.iter().find(|b| can_burn(world, fid, place, b)).map(|b| b.id)
}

/// Whether `fid` may burn this building here (see `burnable`).
pub fn can_burn(world: &World, fid: &str, place: &str, b: &Building) -> bool {
    b.condition > 0.0 && b.faction.as_deref().is_some_and(|f| world.is_hostile(f, fid) && world.factions.get(f).is_some_and(|x| x.home != place)
        && !world.characters.values().any(|o| o.alive && !o.asleep && o.faction == f && o.place == place)
        && crate::creatures::holders(world, f, place).is_empty())
}

/// Odds a patrol needs to fall on an enemy by itself.
pub const PATROL_ODDS: f32 = 0.6;
/// Odds a gathered band needs to go after its foe by itself: even odds are enough for many
/// together (the user, Nov 19 2026; Iven's band of four stood at 35% and broke, session 1713).
pub const BAND_ODDS: f32 = 0.5;
/// Days a land stays scorched once its holder's building there is burnt.
pub const SCORCH_DAYS: u64 = 7;

/// The enemy here a patrol would beat with its own side here (folk and guards) against theirs:
/// the one with the best odds, at `PATROL_ODDS` or better.
pub fn patrol_foe(world: &World, content: &Content, c: &Character) -> Option<String> {
    let others = present(world, &c.id);
    let able = |f: &str, not: &str| -> Vec<&Character> { others.iter().filter(|x| x.faction == f && x.id != not && !x.asleep && !senseless(x) && !travelling(x)).copied().collect() };
    let side = |fid: &str, first: &Character, s: usize, also: &[&Character]| -> Vec<crate::combat::Fighter> {
        std::iter::once(first).chain(also.iter().copied()).map(|x| crate::combat::person(x, content, s, "steady", "")).chain(crate::combat::guards(world, content, fid, &c.place, s)).collect()
    };
    let mine = able(&c.faction, &c.id);
    others.iter()
        .filter(|o| !senseless(o) && !in_sanctuary(o) && world.is_hostile(world.masked(c, o).as_deref().map_or(&o.faction, |g| &g.faction), &c.faction))
        .map(|o| (crate::combat::chance(&[side(&c.faction, c, 0, &mine), side(&o.faction, o, 1, &able(&o.faction, &o.id))].concat()), o.id.clone()))
        .filter(|(p, _)| *p >= PATROL_ODDS)
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id)| id)
}

/// The nearest place within 12 hours where an enemy's building stands away from their home with
/// none of theirs holding it (minions, or folk awake, who would bar its burning and send a patrol
/// back and forth), and the hours there.
pub fn patrol_goal(world: &World, c: &Character) -> Option<(String, u64)> {
    let by = |f: &str, pid: &str| world.characters.values().any(|o| o.alive && !o.asleep && o.faction == f && o.place == pid);
    world.places.iter()
        .filter(|(pid, p)| *pid != &c.place && p.buildings.iter().any(|b| b.condition > 0.0 && b.faction.as_deref().is_some_and(|f| world.is_hostile(f, &c.faction) && world.factions.get(f).is_some_and(|x| &x.home != *pid) && crate::creatures::holders(world, f, pid).is_empty() && !by(f, pid))))
        .filter_map(|(pid, _)| world.route(&c.place, pid, &c.id).filter(|r| r.0 <= 12).map(|r| (pid.clone(), r.0)))
        .min_by_key(|(_, h)| *h)
}

/// The odds of a band against one person, all of it (and `more`) against them where they stand,
/// with their people awake there and their guards.
pub fn hunt_odds(world: &World, content: &Content, b: &crate::state::Band, more: &[&Character]) -> f32 {
    hunt_odds_at(world, content, b, more, &foe_at(world, &b.target))
}

/// Where a band would meet its foe: where they stand, or, on the road, where they are going. Bob
/// sat 0% at Bloodbriar among the Pact while Velora's band stood against him, and slipped out to
/// Spice Isle by night with none to meet him (session 1542): one on the road is met at its end.
pub fn foe_at(world: &World, target: &str) -> String {
    world.characters.get(target).and_then(|o| bound_for(o).map(|(to, _)| to.to_string())).unwrap_or_else(|| world.foe_place(target))
}

/// The band's odds against its foe at `at`, with those of the foe's people there and their guards,
/// and the foe's company on the road with them.
pub fn hunt_odds_at(world: &World, content: &Content, b: &crate::state::Band, more: &[&Character], at: &str) -> f32 {
    let mut fs: Vec<crate::combat::Fighter> = std::iter::once(&b.leader).chain(&b.members).map(|m| &world.characters[m]).chain(more.iter().copied()).map(|x| crate::combat::person(x, content, 0, "steady", "")).collect();
    if let Some(m) = world.foe_beast(&b.target) {
        fs.push(crate::combat::creature(world, content, m, 1));
        return crate::combat::chance(&fs);
    }
    let foe = &world.characters[&b.target];
    fs.push(crate::combat::person(foe, content, 1, "steady", ""));
    fs.extend(world.characters.values().filter(|x| x.alive && x.id != foe.id && ((x.faction == foe.faction && x.place == at && !travelling(x)) || (x.follows == foe.id && travelling(x)))).map(|x| crate::combat::person(x, content, 1, "steady", "")));
    fs.extend(crate::combat::guards(world, content, &foe.faction, at, 1));
    crate::combat::chance(&fs)
}

/// Peoples' names for their ids ("the Brotherhood of Thieves").
pub fn peoples(world: &World, ids: &[String]) -> String {
    ids.iter().map(|f| world.factions.get(f).map_or(f.clone(), |x| x.name.clone())).collect::<Vec<_>>().join(", ")
}

/// What `species` raises in place of `bid` when only another kind may: a crypt for a house.
pub fn own_kind<'a>(content: &'a Content, species: &String, bid: &str) -> Option<&'a str> {
    let b = &content.buildings[bid];
    if b.species.is_empty() || b.species.contains(species) {
        return None;
    }
    content.buildings.iter()
        .find(|(_, o)| o.species.contains(species) && ((b.housing > 0 && o.housing > 0) || (b.station.is_some() && o.station == b.station)))
        .map(|(id, _)| id.as_str())
}

/// Who of people `fid` may lay a kind-bound `b` when not all its folk may: the Pact's night
/// named a deathforge for its forge aim, and Archeon and Nick, both living, planned it 2-3 nights
/// running and were refused, never told their undead Ted could lay it (session 2008).
pub fn kind_layers(world: &World, b: &crate::content::BuildingDef, fid: &str) -> String {
    let folk = || world.characters.values().filter(|o| o.alive && o.faction == fid);
    if b.species.is_empty() || folk().all(|o| b.species.contains(&o.species)) {
        return String::new();
    }
    let by: Vec<String> = folk().filter(|o| b.species.contains(&o.species)).take(3).map(|o| format!("{} [{}] at {}", o.name, o.id, world.place_name(&o.place))).collect();
    format!(" (only {} of yours may lay it: {}; then all may help)", b.species.join(", "), by.join(", "))
}
