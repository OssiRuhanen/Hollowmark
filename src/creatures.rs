//! Rule-driven creatures (skeletons and the like). No model calls: they follow
//! standing orders given by characters.

use crate::actions;
use crate::content::Content;
use crate::events::Log;
use crate::state::*;
use rand::Rng;

/// Stockpile amount at which gathering minions stop.
pub const STOCK_ENOUGH: u32 = 30;

fn travel(world: &World, m: &mut Creature, to: &str) {
    if let Some((h, _)) = world.route(&m.place, to) {
        m.busy_until = world.tick + h.max(1);
        m.heading = Some(to.to_string());
    }
}

pub fn step(world: &mut World, content: &Content, log: &mut Log) {
    let tick = world.tick;
    let mut rng = rand::thread_rng();
    let ids: Vec<u64> = world.creatures.iter().map(|m| m.id).collect();
    for id in ids {
        let Some(idx) = world.creatures.iter().position(|m| m.id == id) else { continue };
        let mut m = world.creatures[idx].clone();
        if m.busy_until > tick {
            continue;
        }
        if let Some(h) = m.heading.take() {
            m.place = h;
        }
        let kind = world.creature_kinds.get(&m.kind).cloned();
        let carry = kind.as_ref().map_or(4, |k| k.carry);
        let home = m.faction.as_ref().and_then(|f| world.factions.get(f)).map(|f| f.home.clone());
        let loaded: u32 = m.carrying.values().sum();
        // Anyone carrying goods brings them home first.
        if loaded > 0 && (loaded >= carry || matches!(m.order, Order::Raid { .. } | Order::Idle | Order::Guard)) {
            if let Some(home) = &home {
                if &m.place == home {
                    let f = world.factions.get_mut(m.faction.as_ref().unwrap()).unwrap();
                    for (k, v) in std::mem::take(&mut m.carrying) {
                        bag_add(&mut f.stockpile, &k, v);
                    }
                    if matches!(m.order, Order::Raid { .. }) {
                        m.order = Order::Idle;
                    }
                } else {
                    travel(world, &mut m, home);
                }
            }
            world.creatures[idx] = m;
            continue;
        }
        match m.order.clone() {
            Order::Idle => {}
            Order::Guard => {
                if let Some(home) = &home {
                    if &m.place != home {
                        travel(world, &mut m, home);
                    }
                }
            }
            Order::Gather { place, item } => {
                // Minions stop when the stockpile already holds plenty; the leader re-tasks them.
                let enough = m.faction.as_ref().and_then(|f| world.factions.get(f).map(|d| (f, d))).is_some_and(|(fid, f)| {
                    f.stockpile.get(&item).copied().unwrap_or(0) >= STOCK_ENOUGH || world.stock_held(fid, content) >= world.stock_capacity(fid, content)
                });
                if enough {
                    m.order = Order::Idle;
                    log.push(tick, "minion_idle", Some(&m.place), &[], format!("A {} of {} stops gathering {item}: the stockpile holds plenty.", m.kind, m.faction.as_deref().and_then(|f| world.factions.get(f)).map_or(String::new(), |f| f.name.clone())));
                } else if m.place != place {
                    travel(world, &mut m, &place);
                } else if let Some(r) = world.places.get_mut(&place).and_then(|p| p.resources.iter_mut().find(|r| r.def.item == item)) {
                    let rate = kind.as_ref().map_or(0.5, |k| k.gather_rate) / r.def.hours_per_unit;
                    let got = if rng.gen_bool((rate.fract() as f64).clamp(0.0, 1.0)) { rate.ceil() } else { rate.floor() } as u32;
                    let got = got.min(r.def.stock.floor() as u32);
                    r.def.stock -= got as f32;
                    bag_add(&mut m.carrying, &item, got);
                }
            }
            Order::Raid { place } => {
                if m.place != place {
                    travel(world, &mut m, &place);
                } else {
                    let target = world.factions.iter().find(|(_, f)| f.home == place).map(|(k, _)| k.clone());
                    if let Some(fid) = target {
                        // Raiders at the target fight together; alone a skeleton almost always fell (review).
                        let kin = |x: &Creature| world.creature_kinds.get(&x.kind).map_or(3, |k| k.strength);
                        let strength = kind.as_ref().map_or(3, |k| k.strength)
                            + world.creatures.iter().filter(|x| x.id != m.id && x.place == place && x.heading.is_none() && x.faction == m.faction && x.order == m.order).map(kin).sum::<i32>();
                        let defenders: i32 = world
                            .characters
                            .values()
                            .filter(|c| c.alive && c.place == place && c.faction == fid && !actions::travelling(c))
                            .map(actions::strength)
                            .sum::<i32>()
                            + world.creatures.iter().filter(|x| x.place == place && x.heading.is_none() && x.faction.as_deref() == Some(&fid)).map(kin).sum::<i32>()
                            + world.defense_at(&place, content) * 3;
                        let atk = strength + rng.gen_range(1..=20);
                        let def = defenders + rng.gen_range(1..=20);
                        let fname = world.factions[&fid].name.clone();
                        if atk > def {
                            let stolen = actions::steal(world, &fid, &Default::default(), carry);
                            log.push_data(tick, "raid", Some(&place), &[], format!("A {} of {} raids {} and makes off with {}!", m.kind, m.faction.as_deref().and_then(|f| world.factions.get(f)).map_or("nobody".into(), |f| f.name.clone()), fname, if stolen.is_empty() { "nothing".into() } else { content.bag_text(&stolen) }), serde_json::json!({"news_for": fid}));
                            m.carrying = stolen;
                            if m.carrying.is_empty() {
                                m.order = Order::Idle;
                            }
                        } else {
                            log.push_data(tick, "raid", Some(&place), &[], format!("A raiding {} is beaten back at {} and crumbles to dust.", m.kind, fname), serde_json::json!({"news_for": m.faction}));
                            world.creatures.remove(idx);
                            continue;
                        }
                    } else {
                        m.order = Order::Idle;
                    }
                }
            }
        }
        world.creatures[idx] = m;
    }
}
