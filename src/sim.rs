//! The tick loop. One tick is one hour. Characters decide only when idle;
//! actions have durations. Each sleeps when they choose, and reflects and plans as they lie down.

use crate::actions::{self, Action};
use crate::combat::{self, Fighter};
use crate::brain::{Brain, Decision};
use crate::content::{Bag, Content};
use crate::events::Log;
use crate::state::*;
use crate::view;
use rand::seq::SliceRandom;
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const DUSK_HOUR: u64 = 22;
pub const DAWN_HOUR: u64 = 6;
/// Hours after one night's reflection before sleep brings the next: a nap brings none.
const DREAM_GAP: u64 = 12;
/// Food a faction must have stored before newcomers settle in its housing.
pub const NEWCOMER_FOOD: u32 = 10;
/// Chance an hour that a sleeper beside the fevered catches it: about one in five a night.
const CONTAGION: f64 = 0.03;

/// Band `i` breaks up: its members follow no one, and all of it is told why.
fn end_band(world: &mut World, log: &mut Log, i: usize, why: &str) {
    let b = world.bands.remove(i);
    for m in &b.members {
        if let Some(x) = world.characters.get_mut(m).filter(|x| x.follows == b.leader) {
            x.follows.clear();
        }
    }
    let all: Vec<&str> = std::iter::once(b.leader.as_str()).chain(b.members.iter().map(String::as_str)).collect();
    let text = format!("{}'s band against {} breaks up: {why}.", world.char_name(&b.leader), world.foe_name(&b.target));
    log.push(world.tick, "band", None, &all, text);
}

/// Bands whose beast fell this hour end before the night is told of them: the Carrion Drake's band
/// outlived the drake to the night prompt, which read its target as a person and panicked (session 1678).
fn end_fallen_bands(world: &mut World, log: &mut Log) {
    while let Some(i) = world.bands.iter().position(|b| b.target.starts_with("creature:") && world.foe_beast(&b.target).is_none()) {
        end_band(world, log, i, "the beast has fallen");
    }
}

pub struct Sim<'a> {
    pub world: World,
    pub content: &'a Content,
    pub dir: PathBuf,
    pub brain: &'a dyn Brain,
    pub log: Log,
    pub parallel: usize,
    trace: Vec<Value>,
    /// Sleepers' reflections out to the night model while play goes on (run only): a Sol
    /// reflection took 25-42 s and held a third of every tick it fell in (lab, Oct 24).
    dreams_out: Option<std::sync::mpsc::Sender<(String, Character, String, String)>>,
    dreams_in: Option<std::sync::mpsc::Receiver<(String, String, anyhow::Result<Value>)>>,
    /// Who is dreaming: since when, the last of the day's lines the dream was told, and the whisper it saw.
    dreaming: std::collections::BTreeMap<String, (u64, Option<String>, Option<u64>)>,
    /// The tick since which every night came back with the service down (none: the last came back).
    nights_down: Option<u64>,
    /// Public mirror to push to after ticks (run --publish).
    pub site: Option<crate::site::Site>,
}

/// Whether an event someone saw calls for a fresh choice: another person dealing with them,
/// or someone coming, speaking, fighting or stealing where they are. Work and travel do not.
fn stirs(e: &crate::events::Event, c: &Character) -> bool {
    let others = e.actors.iter().any(|a| a != &c.id);
    let mine = e.actors.iter().any(|a| a == &c.id);
    (mine && others)
        || (mine && matches!(e.kind.as_str(), "combat" | "poison" | "theft" | "death" | "pry"))
        || (others && !mine && e.place.as_deref() == Some(c.place.as_str())
            && matches!(e.kind.as_str(), "arrive" | "say" | "combat" | "raid" | "wyrm" | "steal" | "theft" | "notice" | "death" | "world_event" | "caravan" | "feast"))
}

/// How many of one's goals' "have" targets one now holds.
/// Awake, alive and idle: one who may choose what to do now (the held, only work for their keepers: actions::labour).
fn free_to_act(c: &Character, _tick: u64) -> bool {
    c.alive && !c.asleep && c.activity.is_none()
}

fn goals_met(world: &World, c: &Character) -> usize {
    let usable = actions::usable_bag(world, c);
    c.mind.goals.iter().flat_map(|g| &g.targets).filter_map(|t| t.have.as_ref()).filter(|h| h.iter().all(|(k, n)| usable.get(k).copied().unwrap_or(0) >= *n)).count()
}

/// A chosen action, paid from one's home or chest when standing at it; moving off, stashing and
/// storing take the purse as it is (coins stored in a chest went straight back to the purse).
fn begin(world: &mut World, content: &Content, cid: &str, action: Action, why: &str, log: &mut Log) -> Result<(), String> {
    match action {
        Action::Move { .. } | Action::Stash { .. } | Action::Deposit { .. } => actions::begin(world, content, cid, action, why, log),
        // By name too: "Aki" giving to "Aki" was stored at home and put back by the purse, nothing moved (Oct 29 2026).
        Action::Give { ref to, .. } if to == cid || !world.factions.contains_key(&actions::find_faction(world, to)) && actions::find_char(world, to) == cid => actions::begin(world, content, cid, action, why, log),
        _ => actions::home_purse(world, cid, |w| actions::begin(w, content, cid, action, why, log)),
    }
}

/// A put or store's line in the day's account (view::moved_today) with what really moved: Roadman
/// put 17 star iron in a full house, 5 went in, his day said 17, and he put and took them 5 times more (session 867).
/// What `moved` weighs: a deposit draws on one's home and chest here as on the pack, so Will's
/// store of 3 parched grain from home read "stored {}" and he stored it 3 times more (session 939).
/// Beside it, for a take, the people's store: what the store lacks comes out of one's own chest.
fn held(world: &World, id: &str, action: &Action) -> (Bag, Bag) {
    let c = &world.characters[id];
    let store = if matches!(action, Action::Withdraw { .. }) { world.factions[&c.faction].stockpile.clone() } else { Bag::new() };
    (if matches!(action, Action::Deposit { .. }) { actions::own_goods(world, c) } else { c.inventory.clone() }, store)
}

/// A take from the store too: Adanneon asked charcoal, linen and a herb smudge the store had not,
/// his day read "took from the store {..herb smudge..}" and he crafted with it 4 times (session 1491).
/// Will's damask steel came out of his own chest, his day read "took from the store", and he asked
/// the empty store for it 3 times more (session 1720): what the chest gave is told as the chest's.
fn moved(text: String, action: &Action, before: &(Bag, Bag), after: &(Bag, Bag)) -> String {
    if !matches!(action, Action::Stash { .. } | Action::Deposit { .. } | Action::Withdraw { .. }) {
        return text;
    }
    let less = |a: &Bag, b: &Bag| -> Bag { a.iter().filter(|(k, n)| **n > b.get(*k).copied().unwrap_or(0)).map(|(k, n)| (k.clone(), n - b.get(k).copied().unwrap_or(0))).collect() };
    let (lost, got) = (less(&before.0, &after.0), less(&after.0, &before.0));
    let mut text = text;
    let parts = match action {
        Action::Deposit { .. } => vec![("items", lost)],
        Action::Withdraw { .. } => {
            let store = less(&before.1, &after.1);
            let chest = less(&got, &store);
            if store.is_empty() && !chest.is_empty() {
                text = "put goods or coins at home or in your chest {}".into();
            }
            vec![("items", store), ("take from your chest", chest)]
        }
        _ => vec![("put", lost), ("take", got)],
    };
    let args: serde_json::Map<String, Value> = parts.into_iter().filter(|(_, b)| !b.is_empty()).map(|(k, b)| (k.to_string(), json!(b))).collect();
    // Nothing moved (it was in the store already): keep what was named, or the next try is not
    // known for the same and "finds it already stored" spends another hour (chat note 47.1).
    if args.is_empty() {
        return text;
    }
    let head = text.rfind(" {").map_or(text.as_str(), |i| &text[..i]);
    format!("{head} {}", Value::Object(args))
}

/// A moment that wants the better of two day models: hunger or thirst pressing, or health low.
/// The plain hours are the bulk model's (brain::Llm::b).
pub fn care(c: &Character) -> bool {
    c.hunger >= 60.0 || c.thirst >= 60.0 || c.health < 50.0
}

/// Mara, Beard, Corvin, Adanneon and Bennet named a deed of 0 of a thing as a stand-in and their
/// real deed as "then", and lost both 7 times (session 885): the deed named next is done now.
fn placeholder_then(d: Decision, choices: &[actions::Choice]) -> Decision {
    fn numbers(v: &Value, out: &mut Vec<f64>) {
        match v {
            Value::Number(n) => out.push(n.as_f64().unwrap_or(0.0)),
            Value::Object(m) => m.values().for_each(|x| numbers(x, out)),
            Value::Array(a) => a.iter().for_each(|x| numbers(x, out)),
            _ => {}
        }
    }
    // Not where the option gives 0 a meaning: sleep "0 until rested" with a next deed was lost for that
    // deed 118 times of 153 in sessions 995-999 (Vaelith, 54h awake, walked back to the knight's ground).
    if choices[d.choice].args.contains("0 until") || choices[d.choice].args.contains("0 =") {
        return d;
    }
    let mut n = Vec::new();
    numbers(&d.args, &mut n);
    match d.then.clone() {
        // Changing sides is never a next deed (session 879).
        Some((i, args)) if !n.is_empty() && n.iter().all(|x| *x == 0.0) && choices[i].template["verb"] != "defect" => Decision { choice: i, args, then: None, ..d },
        _ => d,
    }
}

/// Will chose "take from the store" with the market's {"sell": {"bones": 11}}, the option just below it,
/// and lost the hour; so Nick, Roadman, Garrick and Aki (5 of 7 "no items named", sessions 2152-2156):
/// goods sent under none of the bag names the chosen option takes, but all of a neighbour's, meant the neighbour.
/// Only bags: Beard's band join sent as {"to": "#138783"} was taken as it was, and talk above it takes "to".
fn neighbour_args(d: Decision, choices: &[actions::Choice]) -> Decision {
    let bags = |i: usize| choices[i].args.split(", ").filter(|p| p.contains("{\"<item>\"")).filter_map(|p| p.split(' ').next()).collect::<Vec<_>>();
    let Some(keys) = d.args.as_object().filter(|m| !m.is_empty()).map(|m| m.keys().cloned().collect::<Vec<_>>()) else { return d };
    let own = bags(d.choice);
    if own.is_empty() || choices[d.choice].args.split(", ").any(|p| keys.iter().any(|k| p.split([' ', '(']).next() == Some(k.as_str()))) {
        return d;
    }
    let fits: Vec<usize> = [d.choice.wrapping_sub(1), d.choice + 1].into_iter().filter(|&i| i < choices.len() && keys.iter().all(|k| bags(i).contains(&k.as_str()))).collect();
    match fits[..] {
        [i] => Decision { choice: i, ..d },
        _ => d,
    }
}

/// For the day model's fast evaluation (scripts/ft/eval.py): what the engine makes of a reply as the tick loop would act on it, on a copy of the world:
/// (verb, a wait at full health, refusal). A reply that does not parse is a refusal too.
pub fn judge(world: &World, content: &Content, id: &str, raw: &str) -> (String, bool, Option<String>) {
    let choices = actions::choices(world, content, id);
    let d = match crate::brain::parse_decision(raw, choices.len()) {
        Ok(d) => placeholder_then(neighbour_args(d, &choices), &choices),
        Err(e) => return ("?".into(), false, Some(format!("{e}"))),
    };
    let ch = &choices[d.choice];
    let verb = ch.template["verb"].as_str().unwrap_or("?").to_string();
    let wait = ch.label.starts_with("wait:");
    let mut world = world.clone();
    let mut args = d.args.clone();
    actions::name_building(&world, content, &world.characters[id], ch, &mut args);
    let r = actions::resolve(ch, &args).and_then(|a| {
        let a = actions::normalize(&world, content, a);
        begin(&mut world, content, id, a, &d.why, &mut Log::default())
    });
    (verb, wait, r.err())
}

pub fn is_night(tick: u64) -> bool {
    let h = hour_of(tick);
    h >= DUSK_HOUR || h < DAWN_HOUR
}

/// Run closures on a pool of up to `n` threads and keep their order. A new
/// call starts as soon as any worker is free, so one slow model reply does
/// not hold up a whole batch.
/// A night's reflection; what it asks to look up (lore.rs) it reads the next night. A second
/// call with the whole view again was 15% of night tokens (12 of 81 nights, session 1296).
fn dream(brain: &dyn Brain, c: &Character, system: &str, prompt: String) -> (String, anyhow::Result<Value>) {
    let (head, own) = prompt.split_once(view::HEAD_END).unwrap_or(("", &prompt));
    let system = format!("{system}\n\n{head}");
    let r = brain.reflect(c, &system, own);
    (prompt, r)
}

fn par_map<T: Sync, R: Send>(items: &[T], n: usize, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let next = AtomicUsize::new(0);
    let out: Vec<Mutex<Option<R>>> = (0..items.len()).map(|_| Mutex::new(None)).collect();
    std::thread::scope(|s| {
        for _ in 0..n.max(1).min(items.len()) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(i) else { break };
                    *out[i].lock().unwrap() = Some(f(item));
                }
            });
        }
    });
    out.into_iter().map(|m| m.into_inner().unwrap().expect("worker panicked")).collect()
}

impl<'a> Sim<'a> {
    pub fn new(world: World, content: &'a Content, dir: &Path, brain: &'a dyn Brain, parallel: usize) -> Self {
        Sim { world, content, dir: dir.to_path_buf(), brain, log: Log::default(), parallel, trace: vec![], dreams_out: None, dreams_in: None, dreaming: Default::default(), nights_down: None, site: None }
    }

    pub fn run(&mut self, ticks: u64) -> anyhow::Result<()> {
        // The one combat skill became weapon skills: what was learnt goes to the weapon one carries.
        for c in self.world.characters.values_mut() {
            if let Some(x) = c.skills.remove("combat") {
                let a = actions::arm(c, self.content).unwrap_or("blades").to_string();
                *c.skills.entry(a).or_default() += x;
            }
        }
        if self.world.tick >= self.world.pack_from {
            self.unburden();
        }
        crate::wyrm::scribe(&mut self.world, self.content, self.brain, &mut self.log);
        // Everyone used to sleep from nightfall to dawn with nothing set to wake them: they sleep
        // on until dawn, their night's reflection made.
        let tick = self.world.tick;
        for c in self.world.characters.values_mut().filter(|c| c.alive && c.asleep && c.activity.is_none()) {
            let hours = (DAWN_HOUR + 24 - hour_of(tick)) % 24;
            c.activity = Some(Activity { action: Action::Sleep { hours: hours as u32 }, label: "asleep".into(), started: tick, ends: tick + hours.max(1), why: String::new(), pending: Bag::new(), spent: Bag::new(), practice: None, crew: false, crew_size: 0, mentor: false });
            c.reflected = tick;
        }
        // Characters without a plan (new arrivals, a fresh world) plan before acting.
        let unplanned: Vec<String> = self.world.characters.values().filter(|c| c.alive && c.mind.plan.is_empty()).map(|c| c.id.clone()).collect();
        if !unplanned.is_empty() && !is_night(self.world.tick + 1) {
            self.reflect(&unplanned, true)?;
            self.flush_trace()?;
            self.world.save(&self.dir)?;
        }
        let (out, jobs) = std::sync::mpsc::channel::<(String, Character, String, String)>();
        let (done, back) = std::sync::mpsc::channel();
        let jobs = std::sync::Mutex::new(jobs);
        let brain = self.brain;
        std::thread::scope(|s| {
            for _ in 0..self.parallel.max(1) {
                let (jobs, done) = (&jobs, done.clone());
                s.spawn(move || {
                    while let Ok((id, c, system, prompt)) = { let job = jobs.lock().unwrap().recv(); job } {
                        let (prompt, reply) = dream(brain, &c, &system, prompt);
                        if done.send((id, prompt, reply)).is_err() {
                            break;
                        }
                    }
                });
            }
            self.dreams_out = Some(out);
            self.dreams_in = Some(back);
            let r = (|| {
                for _ in 0..ticks {
                    let t0 = std::time::Instant::now();
                    self.step()?;
                    eprintln!("[{}] tick done in {:.1}s", clock(self.world.tick), t0.elapsed().as_secs_f32());
                    if let Some(site) = self.site.as_mut() {
                        if let Err(e) = site.push(&self.dir, self.content, false) {
                            eprintln!("publish failed: {e}");
                        }
                    }
                }
                // The last dreams are waited for, so the session ends with them made.
                let all: Vec<String> = self.dreaming.keys().cloned().collect();
                self.wake(&all)?;
                self.flush_trace()?;
                self.world.save(&self.dir)
            })();
            // Unmade dreams are lost with the run; their sleepers dream again next time.
            self.dreams_out = None;
            self.dreams_in = None;
            r
        })
    }

    /// A pack over its weight (packs had none before session 109; a trade or a craft
    /// can still overfill one) sends the rest to its people's stockpile: gear and
    /// food and drink are kept first.
    fn unburden(&mut self) {
        let content = self.content;
        let tick = self.world.tick;
        let mut sent = vec![];
        for c in self.world.characters.values_mut().filter(|c| c.alive && content.room(&c.inventory) == 0) {
            // One of each tool, weapon and armor, ten of each food and drink, then other goods,
            // up to three fifths of the pack so there is room left to work.
            let (pack, fill) = (content.pack(&c.inventory), content.pack(&c.inventory) * 3 / 5);
            let rank = |k: &str| content.items.get(k).map_or(2, |d| if d.power > 0 || d.work > 0.0 || d.carry > 0 { 0 } else if d.hunger > 0 || d.thirst > 0 { 1 } else { 2 });
            let mut keys: Vec<String> = c.inventory.keys().cloned().collect();
            keys.sort_by_key(|k| rank(k));
            let (mut used, mut over) = (0, Bag::new());
            for k in keys {
                let w = content.items.get(&k).map_or(1, |d| d.weight).max(1);
                let (most, cap) = match rank(&k) { 0 => (1, pack), 1 => (10, fill), _ => (u32::MAX, fill) };
                let keep = c.inventory[&k].min(most).min(cap.saturating_sub(used) / w);
                used += keep * w;
                if keep < c.inventory[&k] {
                    bag_add(&mut over, &k, c.inventory[&k] - keep);
                }
            }
            if !over.is_empty() {
                for (k, v) in &over {
                    bag_take(&mut c.inventory, k, *v);
                }
                sent.push((c.id.clone(), c.name.clone(), c.faction.clone(), c.place.clone(), over));
            }
        }
        // Drawn water is poured out; what the stockpile has no room for is left on the ground at home.
        for (id, name, fid, place, over) in sent {
            let Some(home) = self.world.factions.get(&fid).map(|f| f.home.clone()) else { continue };
            let mut room = self.world.stock_capacity(&fid, content).saturating_sub(self.world.stock_held(&fid, content));
            let (mut stored, mut ground) = (Bag::new(), Bag::new());
            for (k, v) in over.iter().filter(|(k, _)| !content.items.get(*k).is_some_and(|d| d.drawn)) {
                let n = (*v).min(room);
                room -= n;
                bag_add(&mut stored, k, n);
                bag_add(&mut ground, k, v - n);
            }
            stored.retain(|_, v| *v > 0);
            ground.retain(|_, v| *v > 0);
            let f = self.world.factions.get_mut(&fid).unwrap();
            for (k, v) in &stored {
                bag_add(&mut f.stockpile, k, *v);
            }
            let heap = &mut self.world.places.get_mut(&home).unwrap().ground;
            for (k, v) in &ground {
                bag_add(heap, k, *v);
            }
            let poured: Bag = over.iter().filter(|(k, _)| content.items.get(*k).is_some_and(|d| d.drawn)).map(|(k, v)| (k.clone(), *v)).collect();
            let mut parts = vec![];
            if !stored.is_empty() {
                parts.push(format!("sends {} home to the stockpile", content.bag_text(&stored)));
            }
            if !ground.is_empty() {
                parts.push(format!("leaves {} on the ground at {}, the stockpile being full", content.bag_text(&ground), self.world.place_name(&home)));
            }
            if !poured.is_empty() {
                parts.push(format!("pours out {}", content.bag_text(&poured)));
            }
            self.log.push(tick, "deposit", Some(&place), &[&id], format!("{name} cannot carry it all and {}.", parts.join("; ")));
        }
    }

    /// Check the whole batch before applying any replies: service failures must
    /// stop the tick, rather than leave some characters acting without a model.
    /// The service is down only when no call of the batch came back: one call for Iven that
    /// timed out past its 90 s ended session 1216 after 82 ticks while the others answered,
    /// the 10th session so stopped (sessions 1214, 1216). The lost turn is retried as any failure.
    fn check_brain<'r, T: 'r>(&self, replies: impl IntoIterator<Item = &'r anyhow::Result<T>>) -> anyhow::Result<()> {
        let mut down = None;
        for reply in replies {
            match reply {
                Ok(_) => return Ok(()),
                Err(e) if down.is_none() && crate::brain::service_down(e) => down = Some(e),
                Err(_) => {}
            }
        }
        if let Some(e) = down {
            return Err(crate::brain::ServiceDown(e.to_string()).into());
        }
        Ok(())
    }

    /// A home's flowing source (water at its well) keeps its stockpile topped up, as the store
    /// refuses drawn water "for the source gives it to every craft": crafts drew only on pack and
    /// stockpile, so at Bloodbriar (0 water stored, 465 at the spring) Jaquki's weave_linen failed
    /// "missing 1 water" and her take and pickup of water failed 3 more times (session 966).
    fn springs(&mut self) {
        const SPRING: u32 = 40;
        let w = &mut self.world;
        for f in w.factions.values_mut() {
            let Some(home) = w.places.get_mut(&f.home) else { continue };
            for r in home.resources.iter_mut().filter(|r| self.content.items.get(&r.def.item).is_some_and(|d| d.drawn)) {
                let held = f.stockpile.get(&r.def.item).copied().unwrap_or(0);
                let add = SPRING.saturating_sub(held).min(r.def.stock.max(0.0).floor() as u32);
                if add > 0 {
                    r.def.stock -= add as f32;
                    bag_add(&mut f.stockpile, &r.def.item, add);
                }
            }
        }
    }

    pub fn step(&mut self) -> anyhow::Result<()> {
        let first_event = self.until_decisions()?;
        let idle = self.askers();
        self.finish_hour(first_event, idle)
    }

    /// The hour from its decisions on, by those `askers` named.
    pub fn finish_hour(&mut self, first_event: usize, idle: Vec<String>) -> anyhow::Result<()> {
        self.decide_all(idle)?;
        self.handshakes()?;
        self.fights()?;
        end_fallen_bands(&mut self.world, &mut self.log);
        // A priest caught this hour shakes the faith of believers who see it.
        actions::scandals(&mut self.world, &mut self.log);
        self.world.mark_trails();
        let first_event = self.dreams(first_event)?;
        self.witness(first_event);
        self.log.flush(&self.dir)?;
        self.flush_trace()?;
        self.world.save(&self.dir)?;
        Ok(())
    }

    /// The hour up to the day's decisions (scripts/ft/eval.py freezes a world here); the events
    /// after this point are the decisions' own.
    pub fn until_decisions(&mut self) -> anyhow::Result<usize> {
        self.world.tick += 1;
        let tick = self.world.tick;
        let first_event = self.log.events.len();
        self.log.masks = self.world.characters.values().filter_map(|c| self.world.guise(c).map(|g| (c.id.clone(), g.alias.clone()))).collect();
        // Read inside the tick, so a whisper's arrival is witnessed (it was logged before and never seen).
        if let Some(site) = self.site.as_ref() {
            if let Err(e) = site.messages(&self.dir, &mut self.world, self.content, &mut self.log) {
                eprintln!("messages failed: {e}");
            }
        }

        crate::site::local_mail(&self.dir, &mut self.world, self.content, &mut self.log);
        crate::site::replay_mail(&self.dir, &mut self.world, self.content, &mut self.log);

        self.needs();
        self.finish_activities();
        if tick == self.world.pack_from {
            self.unburden();
        }
        crate::creatures::step(&mut self.world, self.content, &mut self.log);
        crate::loot::hour(&mut self.world, self.content, &mut self.log);
        crate::economy::step(&mut self.world, self.content, &mut self.log);
        burn(&mut self.world, self.content, &mut self.log);
        // The Old Wyrm, woken from its long sleep, thinks over the valley before it flies.
        if let Some(id) = crate::wyrm::step(&mut self.world, self.content, &mut self.log) {
            self.reflect(&[id], true)?;
        }
        // A seal born of a rite mid-session is carved the hour after, retried each 6h: it waited
        // for the next session's scribe, and Roadman stood at its place unable to read it (chat note 131.1).
        if self.world.wyrm.seals.iter().any(|s| s.opened.is_none() && s.riddle.is_empty() && tick.saturating_sub(s.born) % 6 == 1) {
            crate::wyrm::scribe(&mut self.world, self.content, self.brain, &mut self.log);
        }
        self.fights()?;
        self.sightings();
        if hour_of(tick) == 0 {
            self.daily();
        }
        self.contracts();
        actions::settle_orders(&mut self.world, self.content, &mut self.log);
        actions::recognise(&mut self.world, self.content, &mut self.log);
        actions::kit_up(&mut self.world, self.content, &mut self.log);
        self.caravan();
        self.tills();
        self.springs();

        if hour_of(tick) == DUSK_HOUR {
            self.log.push(tick, "night", None, &[], "Night falls over the valley.".into());
        }
        if hour_of(tick) == DAWN_HOUR {
            self.log.push(tick, "dawn", None, &[], format!("Dawn of day {}.", day_of(tick)));
            crate::creatures::war_works(&mut self.world, self.content);
            crate::creatures::garrisons(&mut self.world, self.content, &mut self.log);
            crate::creatures::upkeep(&mut self.world, self.content, &mut self.log);
            crate::economy::dawn(&mut self.world, self.content, &mut self.log);
            actions::armoury(&mut self.world, self.content, &mut self.log);
            actions::treaty_dawn(&mut self.world, self.content, &mut self.log);
            actions::aims_fade(&mut self.world, self.content, &mut self.log);
            actions::claims_dawn(&mut self.world, self.content, &mut self.log);
            actions::reopen_ground(&mut self.world, self.content, &mut self.log);
            actions::sieges(&mut self.world, &mut self.log);
            actions::pilgrims(&mut self.world, &mut self.log);
            let (faded, kept) = self.world.fade_standing();
            if faded > 0.0 {
                self.log.push_data(tick, "fade", None, &[], format!("Standing among other peoples fades where no dealings kept it ({faded:.0} points; {kept} kept)."), serde_json::json!({"faded": faded.round() as u64, "kept": kept}));
            }
            self.newcomers()?;
        }
        if hour_of(tick) == actions::COUNCIL_HOUR {
            self.council()?;
        }
        self.meetings();
        self.bands();
        // What this hour brought so far (arrivals, raids, the caravan) stirs steady work before it goes on.
        self.witness(first_event);
        let first_event = self.log.events.len();
        self.world.look();
        // Those woken before their dream came back wait for it; the dreams that came are taken in.
        let woke: Vec<String> = self.dreaming.keys().filter(|id| self.world.characters.get(*id).is_none_or(|c| !c.asleep)).cloned().collect();
        self.wake(&woke)?;
        Ok(first_event)
    }

    fn needs(&mut self) {
        let tick = self.world.tick;
        let ids: Vec<String> = self.world.characters.keys().cloned().collect();
        for id in ids {
            if self.world.characters[&id].gaoled > tick {
                actions::file_out(&mut self.world, self.content, &id, &mut self.log);
                // Held where no gaol stands (fled from it, or it burned) is free: nothing holds them there.
                if actions::gaol_at(&self.world, self.content, &self.world.characters[&id].place).is_none() {
                    let c = self.world.characters.get_mut(&id).unwrap();
                    (c.gaoled, c.bail) = (0, 0);
                }
                // The whole term once sat as one rest: those held so before labour wake to choose.
                let c = self.world.characters.get_mut(&id).unwrap();
                if c.activity.as_ref().is_some_and(|a| matches!(a.action, Action::Rest { .. }) && a.ends >= c.gaoled && a.label.starts_with("held in")) {
                    c.activity = None;
                }
            }
            let has_needs = self.world.has_needs(&self.world.characters[&id]);
            let c = self.world.characters.get_mut(&id).unwrap();
            if !c.alive {
                continue;
            }
            if c.heartened.is_some_and(|h| h.0 <= tick) {
                c.heartened = None;
            }
            if c.guarded.is_some_and(|h| h.0 <= tick) {
                c.guarded = None;
            }
            // Outside the needs: the dead never ate, so a feast's mend and vigour lasted them forever (Oct 29 2026).
            c.boons.retain(|_, n| { *n -= 1; *n > 0 });
            // An hour among another people at their home, unmasked and not at war with them, builds their trust.
            let host = self.world.factions.iter().find(|(f, p)| p.home == self.world.characters[&id].place && **f != self.world.characters[&id].faction).map(|(f, _)| f.clone());
            if let Some(f) = host.filter(|f| { let c = &self.world.characters[&id]; !actions::travelling(c) && self.world.guise(c).is_none() && !self.world.is_hostile(f, &c.faction) }) {
                self.world.keep_standing(&id, &f, crate::state::COVER);
            }
            // A faith's follower beliefs (content/beliefs.json): its ascetics hunger slower, its warrior monks fight heartened.
            let faith = self.world.characters[&id].faith.clone();
            let ascetic = crate::state::holds(&self.world, &faith, "ascetics");
            let monk = crate::state::holds(&self.world, &faith, "warrior_monks");
            let c = self.world.characters.get_mut(&id).unwrap();
            if monk {
                c.boons.insert("fight".into(), 2);
            }
            if has_needs {
                // The gaol feeds those it holds, bread and water enough to bring the starving round:
                // one taken at hunger 100 starved in gaol, unable to act (review of Oct 23).
                let (h, t): (f32, f32) = if c.gaoled > tick { (-10.0, -10.0) } else if c.asleep { (1.0, 1.0) } else { (2.5, 3.0) };
                let h = if c.boons.contains_key("sated") { h.min(0.0) } else { h };
                let h = if h > 0.0 && ascetic { h * 0.75 } else { h };
                c.hunger = (c.hunger + h).clamp(0.0, 100.0);
                c.thirst = (c.thirst + t).clamp(0.0, 100.0);
                auto_consume(c, self.content);
                // Then from one's own home or chest here, where the engine unpacked the pack (docs/goods.md).
                let c = self.world.characters.get_mut(&id).unwrap();
                if (c.hunger >= 50.0 || c.thirst >= 50.0) && !actions::travelling(c) {
                    let at_store = self.world.factions.get(&c.faction).is_some_and(|f| f.home == c.place);
                    if let Some(h) = self.world.places.get_mut(&c.place).and_then(|p| p.buildings.iter_mut().find(|b| b.owner.as_deref() == Some(id.as_str()) && !b.stash.is_empty())) {
                        std::mem::swap(&mut c.inventory, &mut h.stash);
                        auto_consume(c, self.content);
                        std::mem::swap(&mut c.inventory, &mut h.stash);
                    }
                    if at_store && (c.hunger >= 50.0 || c.thirst >= 50.0) && !c.chest.is_empty() {
                        std::mem::swap(&mut c.inventory, &mut c.chest);
                        auto_consume(c, self.content);
                        std::mem::swap(&mut c.inventory, &mut c.chest);
                    }
                }
                // At home, people eat from the shared stockpile when their own pack is empty.
                let c = self.world.characters.get_mut(&id).unwrap();
                if (c.hunger >= 50.0 || c.thirst >= 50.0) && !actions::travelling(c) {
                    if let Some(f) = self.world.factions.get_mut(&c.faction).filter(|f| f.home == c.place) {
                        let mut pack = std::mem::take(&mut c.inventory);
                        let mut shared = std::mem::take(&mut f.stockpile);
                        std::mem::swap(&mut c.inventory, &mut shared);
                        auto_consume(c, self.content);
                        std::mem::swap(&mut c.inventory, &mut shared);
                        f.stockpile = shared;
                        std::mem::swap(&mut c.inventory, &mut pack);
                    }
                }
                // Liora Fenn reached hunger 94 beside her own stall's 16 bread, her pack too
                // full to take it back (session 177): one eats from one's own stall too.
                let c = self.world.characters.get_mut(&id).unwrap();
                if (c.hunger >= 50.0 || c.thirst >= 50.0) && !actions::travelling(c) {
                    if let Some(st) = self.world.stalls.get_mut(&id).filter(|st| st.place == c.place) {
                        std::mem::swap(&mut c.inventory, &mut st.goods);
                        auto_consume(c, self.content);
                        std::mem::swap(&mut c.inventory, &mut st.goods);
                    }
                }
                // A band eats from the muster hardtack one of them carries, on the road too.
                let c = &self.world.characters[&id];
                if c.hunger >= 50.0 && !c.inventory.iter().any(|(k, n)| *n > 0 && self.content.items.get(k).is_some_and(|d| d.hunger > 0 && d.kind != "raw_food")) {
                    let (place, faction) = (c.place.clone(), c.faction.clone());
                    let mess = self.world.characters.values().filter(|o| o.alive && o.id != id && o.place == place && o.faction == faction)
                        .find_map(|o| o.inventory.iter().find(|(k, n)| **n > 0 && self.content.items.get(*k).is_some_and(|d| d.mess)).map(|(k, _)| (o.id.clone(), k.clone())));
                    if let Some((bearer, k)) = mess {
                        bag_take(&mut self.world.characters.get_mut(&bearer).unwrap().inventory, &k, 1);
                        let c = self.world.characters.get_mut(&id).unwrap();
                        c.hunger = (c.hunger - self.content.items[&k].hunger as f32).max(0.0);
                    }
                }
            }
            actions::indulge(&mut self.world, self.content, &id, &mut self.log);
            crate::mood::hour(&mut self.world, self.content, &id, &mut self.log);
            // A faith fades unheard, some 2 a day down to 25: one far from its sermons comes to doubt in five days.
            let c = self.world.characters.get_mut(&id).unwrap();
            if !c.faith.is_empty() && c.conviction > 25.0 {
                c.conviction -= 0.08;
            }
            // A sleep broken off (a fight, a flight) leaves one awake: Enna fled an orc in her sleep
            // and slept on with nothing to wake her (lab).
            let c = self.world.characters.get_mut(&id).unwrap();
            if c.activity.is_none() {
                c.asleep = false;
            }
            // Waking hours tire (the dead at half pace); sleep gives back by its bed. The gaol's bench will do.
            let c = &self.world.characters[&id];
            // Guilt breaks one's sleep.
            let restless = match actions::flaw_of(self.content, c).filter(|f| f.restless) {
                Some(_) if c.eased => 0.75,
                Some(_) => 0.5,
                None => 1.0,
            };
            let rest = if c.asleep { actions::bed(&self.world, self.content, c).0 * actions::depth(&self.world, c, tick) * actions::deep(c.tired) * restless } else { 0.0 };
            let c = self.world.characters.get_mut(&id).unwrap();
            if c.asleep {
                c.tired = (c.tired - rest).max(0.0);
            } else if c.gaoled <= tick {
                c.tired += (if has_needs { 1.0 } else { 0.5 }) * if c.boons.contains_key("vigour") { 0.5 } else { 1.0 };
            }
            // A deep-root draught gives the spent back a night's rest, living or dead: Bennet, undead,
            // dreamt of rest for the dead without the long hours on bare ground (session 997).
            if !c.asleep && c.tired >= actions::SPENT {
                if let Some(k) = best(c, self.content, |d| d.refreshes) {
                    bag_take(&mut c.inventory, &k, 1);
                    c.tired = (c.tired - self.content.items[&k].refreshes as f32).max(0.0);
                    let (place, text) = (c.place.clone(), format!("{} drinks a {} and shakes off their weariness.", c.name, self.content.item_name(&k)));
                    self.log.push(tick, "drink", Some(&place), &[&id], text);
                }
            }
            let c = self.world.characters.get_mut(&id).unwrap();
            let woken = c.health < 30.0 && (c.hunger >= 100.0 || c.thirst >= 100.0);
            if c.tired >= actions::COLLAPSE && !c.asleep && !actions::travelling(c) && c.gaoled <= tick && !woken {
                actions::collapse(&mut self.world, self.content, &id, &mut self.log);
            }
            let c = self.world.characters.get_mut(&id).unwrap();
            if c.health < 60.0 {
                if let Some(cure) = best(c, self.content, |d| d.heal) {
                    bag_take(&mut c.inventory, &cure, 1);
                    c.health = (c.health + self.content.items[&cure].heal as f32).min(100.0);
                }
            }
            if c.fever.is_some_and(|t| t <= tick) {
                c.fever = None;
                let (place, text) = (c.place.clone(), format!("{}'s fever breaks.", c.name));
                self.log.push(tick, "fever", Some(&place), &[&id], text);
            }
            // Fetters ran out unannounced: Jaquki pressed Beard six times to strike off Mikey's, and
            // Beard promised it thrice, hours after they had fallen away (session 1020).
            let c = &self.world.characters[&id];
            if let Some((_, by)) = c.fettered.clone().filter(|(t, by)| *t <= tick || !self.world.characters.get(by).is_some_and(|b| b.alive)) {
                let (place, text) = (c.place.clone(), format!("The fetters {} put on {} fall away: {} is free to go.", self.world.char_name(&by), c.name, c.name));
                let x = self.world.characters.get_mut(&id).unwrap();
                let lapsed = std::mem::take(&mut x.theft_worth) > 0;
                x.fettered = None;
                self.log.push_data(tick, "fetter", Some(&place), &[&id, &by], text, json!({"lapsed": lapsed}));
            }
            // The fever passes between sleepers: a poisoner's label promised it, and nothing did it.
            // Awake beside the sick it passes less often; an infirmary keeps the sick apart (session 1520).
            let c = &self.world.characters[&id];
            let chance = if c.asleep { CONTAGION } else { self.content.fever.spread };
            if has_needs && c.fever.is_none() && chance > 0.0 && !actions::travelling(c)
                && self.world.characters.values().any(|o| o.alive && (o.asleep || !c.asleep) && o.id != id && o.place == c.place && o.fever.is_some() && !actions::travelling(o))
                && self.world.station_level(&c.place, "infirmary", self.content) == 0
                && rand::Rng::gen_bool(&mut rand::thread_rng(), chance)
                && actions::fall_ill(&mut self.world, self.content, &id, &mut self.log)
            {
                let c = &self.world.characters[&id];
                let how = if c.asleep { "wakes hot and shivering: the fever of those sleeping beside them" } else { "turns hot and shivering: the fever of the sick beside them" };
                let (place, text) = (c.place.clone(), format!("{} {how} has taken hold.", c.name));
                self.log.push(tick, "fever", Some(&place), &[&id], text);
            }
            let c = &self.world.characters[&id];
            let sick = c.fever.is_some();
            // A fever weakens but does not kill: it took Aldric, Björn and Rufus, each for want of a salve.
            let harm = self.content.fever.harm.min(c.health - 10.0);
            if sick && harm > 0.0 {
                actions::hurt(&mut self.world, self.content, &id, harm, "fever", &mut self.log);
            }
            // Worn out, one wastes, but never to death: one drops asleep first. Not in a gaol,
            // where tiredness stands still and one never sleeps it off (84h wasted to 20 health).
            let c = &self.world.characters[&id];
            let harm = 1.5f32.min(c.health - 20.0);
            if c.tired >= actions::SPENT && !c.asleep && c.gaoled <= tick && harm > 0.0 {
                actions::hurt(&mut self.world, self.content, &id, harm, "exhaustion", &mut self.log);
            }
            let c = &self.world.characters[&id];
            if !actions::starving(c) {
                let c = self.world.characters.get_mut(&id).unwrap();
                let mend = if c.boons.contains_key("mend") { 2.0 } else { 0.0 };
                let rest = if !sick && c.hunger < 70.0 && c.thirst < 70.0 { if c.asleep { 2.0 } else { 0.5 } } else { 0.0 };
                // Worn gear of the Hearth heals by the hour, fed or not (content/affixes.json heal_h).
                let hearth = actions::worn_mod(c, self.content, "heal_h") as f32;
                c.health = (c.health + mend + rest + hearth).min(100.0);
            }
        }
    }

    fn finish_activities(&mut self) {
        let tick = self.world.tick;
        let done: Vec<String> = self
            .world
            .characters
            .values()
            .filter(|c| c.alive && c.activity.as_ref().is_some_and(|a| a.ends <= tick))
            .map(|c| c.id.clone())
            .collect();
        for id in done {
            actions::complete(&mut self.world, self.content, &id, &mut self.log);
        }
    }

    fn daily(&mut self) {
        for c in self.world.characters.values_mut() {
            c.paid.clear();
        }
        crate::creatures::daily(&mut self.world, self.content, &mut self.log);
        crate::loot::dawn(&mut self.world, self.content, &mut self.log);
        crate::creatures::herds(&mut self.world, self.content, &mut self.log);
        actions::fill_traps(&mut self.world, self.content, &mut self.log);
        actions::cure_vats(&mut self.world, self.content, &mut self.log);
        crate::wyrm::warm_egg(&mut self.world, self.content, &mut self.log);
        for (pid, fid) in self.world.claim_lands() {
            let text = format!("{} is now the land of {}: their watch stands there, a road from their land.", self.world.place_name(&pid), self.world.factions[&fid].name);
            self.log.push(self.world.tick, "council", Some(&pid), &[], text);
        }
        for (pid, fid, freed) in self.world.occupy() {
            if let Some(gone) = self.world.factions.iter().find(|(g, f)| f.home == pid && **g != fid).map(|(g, _)| g.clone()) {
                let text = self.world.take_home(self.content, &gone, &fid);
                self.log.push(self.world.tick, "council", Some(&pid), &[], text);
                continue;
            }
            let (place, them) = (self.world.place_name(&pid), &self.world.factions[&fid].name);
            let text = if freed { format!("{them} take {place} back: they held it {} days with no enemy there.", crate::state::OCCUPY_DAYS) } else { format!("{them} occupy {place}: they held it {} days with none of its people there. It is theirs to rule till peace, and theirs to ask for in a treaty.", crate::state::OCCUPY_DAYS) };
            self.log.push(self.world.tick, "council", Some(&pid), &[], text);
        }
        crate::economy::reseat(&mut self.world, self.content, &mut self.log);
        crate::war::dawn(&mut self.world, self.content, &mut self.log);
        crate::war::embargoes(&mut self.world, self.content, &mut self.log);
        crate::spy::dawn(&mut self.world, self.content, &mut self.log);
        // A lone ruler's people never go unruled: the Last Dawn's leader died while Brother Malachias
        // lay dead, and raised, its only member led no one and none could rule its buildings.
        let unruled: Vec<String> = self.world.factions.iter().filter(|(fid, f)| f.governance == "despot" && !self.world.characters.values().any(|o| o.alive && &o.faction == *fid && o.leader)).map(|(fid, _)| fid.clone()).collect();
        for fid in unruled {
            self.world.pass_leadership(&fid);
        }
        let tick = self.world.tick;
        // A people's treasury pays the rest a week after the death, when it holds it; one sworn to raise
        // their own the first midnight (the user, Oct 31 2026: Ashford held 20,541 while Adanneon and Aki
        // waited, its only living player's character with none). Coins brought to the altar raise at once.
        // A people with none left alive earns nothing, so the week's end raises one on all its treasury
        // holds: the Brotherhood's six player characters fell at Bloodbriar in sessions 2203-2206 and
        // waited on 1,764 coins against 2,500 each, dead for good (fix wake 2211; VALUES: no permanent death).
        let lone = |w: &crate::state::World, d: &crate::state::Character| tick >= d.died + crate::state::World::ALTAR_WAIT && !w.characters.values().any(|o| o.alive && o.faction == d.faction);
        let sworn = |d: &crate::state::Character| (self.content.creeds.get(&d.faction).is_some_and(|k| k.raise_own) || tick >= d.died + crate::state::World::ALTAR_WAIT) && self.world.factions.get(&d.faction).is_some_and(|f| f.treasury + d.offered >= self.world.altar_price() || lone(&self.world, d));
        // Most laid for them first, then the longest dead: by id order the Brotherhood's 3,457 raised
        // alban_, dead 29 hours, over Seraphine, waiting since tick 151050 (chat note 400.1).
        let mut passed: Vec<&crate::state::Character> = self.world.characters.values().filter(|d| self.world.at_altar(d) && sworn(d)).collect();
        passed.sort_by_key(|d| (std::cmp::Reverse(d.offered), d.died));
        let passed: Vec<String> = passed.into_iter().map(|d| d.id.clone()).collect();
        for id in passed {
            let (fid, mut owed) = (self.world.characters[&id].faction.clone(), self.world.altar_price().saturating_sub(self.world.characters[&id].offered));
            if lone(&self.world, &self.world.characters[&id]) {
                owed = owed.min(self.world.factions.get(&fid).map_or(0, |f| f.treasury));
            }
            let altar = self.world.altar.clone();
            // Each pays in turn from what is left: 3,000 coins once raised two at 2,500 (Nov 5 2026 review).
            let (paid, fname) = match self.world.factions.get_mut(&fid) {
                Some(f) if f.treasury >= owed => {
                    f.treasury -= owed;
                    (owed, f.name.clone())
                }
                _ => continue,
            };
            actions::rise(&mut self.world, &id, &altar);
            let (name, at) = (self.world.char_name(&id), self.world.place_name(&altar));
            let text = format!("{fname}'s treasury lays {paid} coins on the altar for {name}, and they rise from the stone at {at}.");
            self.log.push(tick, "pray", Some(&altar), &[&id], text);
        }
        // An undead spirit waiting at home rises there a week after the death on its people's store, when
        // it holds the cost (the user, Oct 31 2026: Ilyra, Vel's only one, had nobody to call her back).
        let due: Vec<String> = self.world.characters.values()
            .filter(|d| d.spirit && !self.world.at_altar(d) && tick >= d.died + crate::state::World::ALTAR_WAIT)
            .filter(|d| self.world.factions.get(&d.faction).is_some_and(|f| crate::state::bag_has(&f.stockpile, &self.world.recall_cost(d))))
            .map(|d| d.id.clone()).collect();
        for id in due {
            let (cost, fid) = (self.world.recall_cost(&self.world.characters[&id]), self.world.characters[&id].faction.clone());
            let f = self.world.factions.get_mut(&fid).unwrap();
            // Checked again here: the store may have paid for another spirit this same dawn.
            if !crate::state::bag_has(&f.stockpile, &cost) {
                continue;
            }
            for (k, n) in &cost {
                crate::state::bag_take(&mut f.stockpile, k, *n);
            }
            let (fname, home) = (f.name.clone(), f.home.clone());
            actions::rise(&mut self.world, &id, &home);
            let text = format!("{fname}'s store gives up {} and the spirit of {} rises again at {}.", actions::bag_text_coins(self.content, &cost), self.world.char_name(&id), self.world.place_name(&home));
            self.log.push(tick, "recall", Some(&home), &[&id], text);
        }
        // A week after a death the dead leave everyone's list of relations (memories keep them):
        // in w1 80 of 498 relations were to the dead, listed as if they lived (session 152).
        // A player's character comes back in time and stays known: the Brotherhood, with nobody
        // left who knew Alban Morina, gave 433 of the altar's 2500 in a hundred days (session 469).
        let gone: Vec<String> = self.world.characters.values().filter(|c| !c.alive && !c.spirit && self.world.tick >= c.died + 7 * 24).map(|c| c.id.clone()).collect();
        let forgot: Vec<&String> = gone.iter().filter(|id| !self.world.characters[*id].player).collect();
        for c in self.world.characters.values_mut() {
            c.mind.relations.retain(|who, _| !forgot.contains(&who));
            c.grudges.retain(|g| tick < g.tick + crate::state::BLOOD_DAYS * 24);
        }
        // A week after a death what they owned is their people's in common: no kin comes after them
        // (the user, Oct 31 2026: a valley of players' characters, kin only crowded those raised at the altar).
        for id in &gone {
            actions::release(&mut self.world, id);
        }
        // A people whose last has died, with no spirit waiting to rise, is no more.
        for fid in self.world.factions.keys().cloned().collect::<Vec<_>>() {
            self.world.end_if_none_left(&fid);
        }
        // Winter slows fields, hives and game (the user's choice: mild, never to nothing).
        let winter = crate::state::season(self.world.tick) == 3;
        let (content, slow, now) = (self.content, self.world.winter.clone(), self.world.tick);
        // Ted's wintering hive-rack (session 1027): hives where one is carried or stored keep their pace.
        let winters = |b: &Bag| b.iter().any(|(id, n)| *n > 0 && content.items.get(id).is_some_and(|d| d.winters));
        let racked: std::collections::BTreeSet<String> = self.world.characters.values().filter(|c| c.alive && winters(&c.inventory)).map(|c| c.place.clone())
            .chain(self.world.factions.values().filter(|f| winters(&f.stockpile)).map(|f| f.home.clone())).collect();
        for (pid, p) in self.world.places.iter_mut() {
            // Buildings wear; a worn farm or well gives half, until a builder repairs it.
            for b in &mut p.buildings {
                b.condition = (b.condition - actions::WEAR_PER_DAY).max(0.0);
            }
            for r in &mut p.resources {
                let worn = r.building.is_some_and(|id| p.buildings.iter().any(|b| b.id == id && b.worn()));
                let racked = r.def.skill == "beekeeping" && racked.contains(pid);
                let cold = winter && !racked && p.thawed <= now && slow.skills.contains(&r.def.skill) && !content.items.get(&r.def.item).is_some_and(|d| d.drawn);
                let grow = if p.scorched > now { 0.0 } else { r.def.regen_per_day * if worn { 0.5 } else { 1.0 } * if cold { slow.growth } else { 1.0 } };
                r.def.stock = r.def.stock.max((r.def.stock + grow).min(r.def.max));
            }
            p.resources.retain(|r| !r.found || r.def.stock >= 1.0);
        }
        // Storms throw new wrecks on the reefs: by session 1583 the seas beyond Isola Ardente and the
        // Stair were spent (6 of 6), and the Marevanti League, a seafaring people, had nothing out there.
        let renew = self.content.explore.sea.renew_days;
        if renew > 0 && (now / 24) % renew == 0 {
            let full = self.content.explore.sea.finds;
            for (pid, spent) in self.world.sea.iter_mut() {
                if *spent >= full {
                    let text = format!("A storm beats on the reefs beyond {} and drives something new onto them: the sea out there holds a find again for a ship.", self.world.places.get(pid).map_or(pid.as_str(), |p| p.name.as_str()));
                    self.log.push(now, "explore", Some(pid), &[], text);
                }
                *spent = spent.saturating_sub(1);
            }
            self.world.sea.retain(|_, n| *n > 0);
        }
        // One short word to each people of what fell, however much did.
        let mut fell: std::collections::BTreeMap<Option<String>, (Bag, Vec<String>)> = Default::default();
        for (pid, id) in actions::ruins(&self.world, self.content) {
            let b = self.world.places[&pid].buildings.iter().find(|b| b.id == id).cloned().unwrap();
            let rubble = actions::tear_down(&mut self.world, self.content, &pid, id, true);
            // Its people know their own wore away, and what of it lies there: no one else does till they go.
            let heard: Vec<String> = self.world.characters.values().filter(|c| c.alive && b.faction.as_ref() == Some(&c.faction)).map(|c| c.id.clone()).collect();
            for cid in heard {
                let c = self.world.characters.get_mut(&cid).unwrap();
                // They know the rubble, not what else lies there now: 80 planks remembered as 100
                // and topped with the rubble read as a fresh 180 (review of Oct 23).
                let s = c.seen.entry(pid.clone()).or_default();
                (s.tick, s.ground) = (tick, rubble.clone());
            }
            let (kinds, places) = fell.entry(b.faction).or_default();
            bag_add(kinds, &self.content.building_name(&b.kind), 1);
            let at = self.world.place_name(&pid);
            if !places.contains(&at) {
                places.push(at);
            }
        }
        for (fid, (kinds, places)) in fell {
            let whose = fid.as_ref().and_then(|f| self.world.factions.get(f)).map_or(String::new(), |f| format!("{}'s ", f.name));
            let what: Vec<String> = kinds.iter().map(|(k, n)| format!("{n} {k}")).collect();
            let text = format!("Worn to nothing and unused for {} days, {whose}buildings fall to ruin ({}) at {}; half of what they were built of lies in the rubble.", actions::RUIN_DAYS, what.join(", "), places.join(", "));
            self.log.push_data(tick, "ruin", None, &[], text, serde_json::json!({"news_for": fid}));
        }
        for (pid, id, put, why) in actions::needless_sites(&self.world, self.content) {
            let p = self.world.places.get_mut(&pid).unwrap();
            let Some(i) = p.sites.iter().position(|s| s.id == id) else { continue };
            let s = p.sites.remove(i);
            let name = self.content.building_name(&s.kind);
            let at = self.world.place_name(&pid);
            let Some(f) = s.faction.as_ref().and_then(|f| self.world.factions.get_mut(f)) else { continue };
            f.treasury += s.purse;
            for (k, v) in &put {
                bag_add(&mut f.stockpile, k, *v);
            }
            let text = format!("{}'s unfinished {name} #{id} at {at} is given up, {why}: its purse of {} coins goes back to the treasury and what was put into it ({}) to the stockpile.", f.name, s.purse, self.content.bag_text(&put));
            self.log.push_data(tick, "abandoned", Some(&pid), &[], text, serde_json::json!({"news_for": s.faction}));
        }
        storm(&mut self.world, self.content, &mut self.log);
        if rand::Rng::gen_bool(&mut rand::thread_rng(), self.world.weather.fire.chance.clamp(0.0, 1.0)) {
            let homes: Vec<(String, String)> = self.world.factions.iter().filter(|(_, f)| self.world.markets.contains_key(&f.home) && !self.world.fires.iter().any(|b| b.place == f.home)).map(|(id, f)| (id.clone(), f.home.clone())).collect();
            if let Some((fid, home)) = homes.choose(&mut rand::thread_rng()) {
                kindle(&mut self.world, fid, home, &mut self.log);
            }
        }
        // Food rots: hoarding hundreds of loaves is pointless.
        let mut rng = rand::thread_rng();
        let content = self.content;
        let mut rot = |bag: &mut Bag, slow: f32| {
            let mut rotted = false;
            for (k, v) in bag.iter_mut() {
                let rate = content.items.get(k).map_or(0.0, |d| d.spoils) * slow;
                if rate > 0.0 && *v > 0 {
                    rotted = true;
                    let lost = *v as f32 * rate;
                    let lost = lost.floor() as u32 + u32::from(rand::Rng::gen_bool(&mut rng, lost.fract() as f64));
                    *v -= lost.min(*v);
                }
            }
            bag.retain(|_, v| *v > 0);
            rotted
        };
        // A bonded warehouse at home keeps its fill too: room alone had none raise one (uptake wake 2007).
        let mut bonded: std::collections::BTreeMap<String, u32> = Default::default();
        for (fid, f) in &self.world.factions {
            let n = self.world.places.get(&f.home).map_or(0, |p| p.buildings.iter().filter(|b| b.faction.as_deref() == Some(fid.as_str())).map(|b| content.buildings.get(&b.kind).map_or(0, |d| d.stores) * b.level).sum());
            bonded.insert(fid.clone(), n);
        }
        for (fid, f) in self.world.factions.iter_mut() {
            // Jars, crocks and casks in the store keep their fill from rotting: a potter's work for the winter.
            let kept: u32 = bonded[fid] + f.stockpile.iter().filter_map(|(k, n)| content.items.get(k).map(|d| d.stores * n)).sum::<u32>();
            let food: u32 = f.stockpile.iter().filter(|(k, _)| content.items.get(*k).is_some_and(|d| d.spoils > 0.0)).map(|(_, n)| *n).sum();
            rot(&mut f.stockpile, if food == 0 { 1.0 } else { 1.0 - (kept as f32 / food as f32).min(1.0) });
        }
        for c in self.world.characters.values_mut() {
            // A cerecloth wraps the food in one's pack (never a store): a quarter of the rot, and a day spends one.
            let cloth = c.inventory.keys().find(|k| content.items.get(*k).is_some_and(|d| d.keeps)).cloned();
            if rot(&mut c.inventory, if cloth.is_some() { 0.25 } else { 1.0 }) {
                if let Some(k) = cloth {
                    crate::state::bag_take(&mut c.inventory, &k, 1);
                }
            }
        }
        for p in self.world.places.values_mut() {
            rot(&mut p.ground, 1.0);
        }
        for m in &mut self.world.creatures {
            rot(&mut m.carrying, 1.0);
        }
        for st in self.world.stalls.values_mut() {
            rot(&mut st.goods, 1.0);
        }
    }

    /// Free housing and food in the stockpile draw one newcomer per faction per day,
    /// but only while the valley is nearly empty.
    fn newcomers(&mut self) -> anyhow::Result<()> {
        let alive = self.world.characters.values().filter(|c| c.alive).count();
        let mut arrived = vec![];
        for (fid, f) in self.world.factions.clone() {
            if alive + arrived.len() >= NEWCOMER_LIMIT {
                break;
            }
            let housing: u32 = self.world.places[&f.home]
                .buildings
                .iter()
                .filter(|b| b.faction.as_deref() == Some(&fid))
                .map(|b| self.content.buildings.get(&b.kind).map_or(0, |d| d.housing) * b.level)
                .sum();
            let Some(host) = self.world.characters.values().find(|c| c.alive && c.faction == fid).cloned() else { continue };
            // A house of the dead draws its own kind, who need no food in store.
            let fed = !self.world.has_needs(&host) || f.stockpile.iter().filter(|(k, _)| self.content.items.get(*k).is_some_and(|d| d.kind == "food")).map(|(_, v)| v).sum::<u32>() >= NEWCOMER_FOOD;
            if housing <= f.newcomers || !fed {
                continue;
            }
            let prompt = view::newcomer_prompt(&self.world, self.content, &fid);
            let nc = optional_reply(self.brain.reflect(&host, view::NEWCOMER_SYSTEM, &prompt))?
                .and_then(|v| serde_json::from_value::<NewCharacter>(v).ok())
                .filter(|n| !n.name.trim().is_empty() && !n.persona.trim().is_empty())
                .map(|n| NewCharacter { species: host.species.clone(), ..n });
            let nc = nc.unwrap_or_else(|| NewCharacter {
                name: format!("Settler {}", f.newcomers + 1),
                persona: "A hard-working settler who came for a roof and a full table.".into(),
                seed_goal: format!("Make a good life in {} and be useful to {}.", self.world.place_name(&f.home), f.name),
                secret: String::new(),
                species: host.species.clone(),
            });
            let g = GroupDef { faction: fid.clone(), name: f.name.clone(), home: f.home.clone(), governance: f.governance.clone(), hostile: f.hostile.clone(), characters: vec![nc], player: false, sigil: f.sigil.clone() };
            if let Ok((ids, _)) = self.world.add_group(&g) {
                self.world.factions.get_mut(&fid).unwrap().newcomers += 1;
                for id in &ids {
                    let c = &self.world.characters[id];
                    let text = format!("{} arrives at {} to settle with {}: {}", c.name, self.world.place_name(&f.home), f.name, c.persona);
                    self.log.push_data(self.world.tick, "arrival", Some(&f.home), &[id], text, json!({"news_for": fid}));
                }
                arrived.extend(ids);
            }
        }
        // Arrivals, and anyone who joined during the night, plan before their first day.
        let unplanned: Vec<String> = self.world.characters.values().filter(|c| c.alive && c.mind.plan.is_empty()).map(|c| c.id.clone()).collect();
        if !unplanned.is_empty() {
            self.reflect(&unplanned, true)?;
        }
        Ok(())
    }

    /// The caravan comes round with what it bought at its last stops, its wagons topped up with
    /// goods from beyond the valley, and its purse as it was; the boats bring theirs afresh.
    fn caravan(&mut self) {
        let d = &self.content.caravan;
        let tick = self.world.tick;
        let place = d.place_at(tick).to_string();
        let at = self.world.place_name(&place);
        if let Some(arrived) = d.stay(tick).map(|h| tick - h).filter(|a| *a != self.world.caravan.arrived) {
            let c = &mut self.world.caravan;
            if !c.kept {
                *c = Caravan { kept: true, purse: d.purse, ..Default::default() };
            }
            c.arrived = arrived;
            c.bought.clear();
            // At the port the wagons meet the boats and take on their wares.
            let port = place == d.port;
            c.port_stock = if port { Bag::new() } else { d.port_sells.clone() };
            c.ashore = d.crew * d.shore_pay;
            // No wagons come (no route): what the boats bought sailed overseas, and they pay afresh.
            // The boats sold 270 coins of wares a session and bought nothing, the only way coin came
            // back was a harbour and none stood: treasuries 0-17, every aim "without buying" (w1, 1535).
            if d.route.is_empty() {
                c.stock = d.sells.clone();
            }
            for (k, n) in d.sells.iter().chain(d.port_sells.iter().filter(|_| port)) {
                let have = c.stock.entry(k.clone()).or_default();
                *have = (*have).max(*n);
            }
            let wares = actions::caravan_wares(self.content, &actions::top_wares(self.content, &c.stock, 8));
            let more = c.stock.len().saturating_sub(8);
            let more = if more > 0 { format!(" and {more} other wares") } else { String::new() };
            if !place.is_empty() {
                self.log.push(tick, "caravan", Some(&place), &[], format!("A caravan rolls into {at} until {}, with {} coins to buy goods and {wares}{more} for sale.", clock(arrived + d.stays_hours), self.world.caravan.purse));
            }
            if !d.port.is_empty() && !port {
                let wares = actions::caravan_wares(self.content, &d.port_sells);
                let buys = if actions::caravan_buys_at(&self.world, self.content, &d.port) { "buying from the same purse" } else { "buying nothing at a thieves' landing" };
                self.log.push(tick, "caravan", Some(&d.port), &[], format!("Its boats put in at {} until {}, {buys}, with {wares} from overseas for sale.", self.world.place_name(&d.port), clock(arrived + d.stays_hours)));
                for h in actions::calls(&self.world, self.content).into_iter().filter(|h| *h != d.port && *h != place) {
                    self.log.push(tick, "caravan", Some(&h), &[], format!("Its boats or factors put in at {} until {}, buying from the same purse, with {wares} from overseas for sale.", self.world.place_name(&h), clock(arrived + d.stays_hours)));
                }
            }
        } else if d.since(tick) == d.stays_hours && !place.is_empty() {
            let bought = &self.world.caravan.bought;
            let bought = if bought.is_empty() { "nothing".into() } else { self.content.bag_text(bought) };
            let next = self.world.place_name(d.place_at(d.next(tick)));
            self.log.push(tick, "caravan", Some(&place), &[], format!("The caravan leaves {at} for {next}, having bought {bought} here."));
        }
    }

    /// Who saw whom this hour: the awake, of those beside them, by the id they go by.
    fn sightings(&mut self) {
        let w = &self.world;
        let seen: Vec<(String, String, String, u32)> = w.characters.values().filter(|c| c.alive && !c.asleep && !actions::travelling(c))
            .flat_map(|c| actions::present(w, &c.id).into_iter().map(move |o| (c.id.clone(), w.guise(o).map_or(o.id.clone(), |g| g.alias.clone()), c.place.clone(), o.coins)))
            .chain(w.characters.values().filter(|c| c.alive && !c.asleep).flat_map(|c| actions::in_sight(w, &self.content, c).into_iter().map(move |(o, _)| (c.id.clone(), w.guise(o).map_or(o.id.clone(), |g| g.alias.clone()), o.place.clone(), 0))))
            .collect();
        let tick = w.tick;
        for (by, of, place, purse) in seen {
            let sighted = &mut self.world.characters.get_mut(&by).unwrap().sighted;
            // Seen up close and from afar in one hour: the purse seen up close stands.
            let purse = sighted.get(&of).filter(|s| s.tick == tick).map_or(purse, |s| s.purse.max(purse));
            sighted.insert(of, Sighting { tick, place, purse });
        }
        // The Pact held every raid for "a fresh firsthand report" and walked scouting outings to the
        // Brotherhood's borders that brought none home (w1, session 1244): one at war who stands awake
        // at an enemy's home or a road from it counts its defense, once in 12 hours.
        let w = &self.world;
        let scouts: Vec<(String, String)> = w.characters.values().filter(|c| c.alive && !c.asleep && !actions::travelling(c))
            .flat_map(|c| w.factions.iter().filter(move |(k, f)| w.is_hostile(k, &c.faction) && crate::wyrm::of_people(w, k).is_none() && w.places.contains_key(&f.home) && (f.home == c.place || w.roads_from(&f.home).contains(&c.place)))
                .filter(move |(k, _)| !c.intel.iter().any(|i| i.about == **k && i.guard.is_some() && i.tick + 12 > tick)).map(move |(k, _)| (c.id.clone(), k.clone())))
            .collect();
        for (cid, fid) in scouts {
            let w = &self.world;
            let f = &w.factions[&fid];
            let guard = actions::guard_of(w, self.content, &fid);
            let at_home = w.characters.values().filter(|x| x.alive && x.faction == fid && x.place == f.home && !actions::travelling(x)).count();
            let text = format!("{}, scouted from {} on {}: its store at {} would stand about {} against a raid (walls {}, counted three times), {at_home} of them at home, {} with all of them asleep.", f.name, w.place_name(&w.characters[&cid].place), clock(tick), w.place_name(&f.home), guard.defense, guard.walls, guard.defense - guard.folk);
            let c = self.world.characters.get_mut(&cid).unwrap();
            c.intel.retain(|i| !(i.about == fid && i.from.is_none() && i.text.contains(" scouted from ")));
            c.mind.today.push_back(format!("You count it yourself: {text}"));
            self.world.note(&cid, crate::state::Intel { tick, about: fid, text, pacts: vec![], from: None, guard: Some(guard) }, false, self.content);
        }
    }

    /// An owner standing at their stall takes up what buyers paid, and is told
    /// so: in session 84 Mira tried 20 times to take a till she had already pocketed.
    fn tills(&mut self) {
        let tick = self.world.tick;
        let w = &mut self.world;
        for (owner, st) in w.stalls.iter_mut().filter(|(_, st)| st.till > 0) {
            if let Some(c) = w.characters.get_mut(owner).filter(|c| c.alive && c.place == st.place && !actions::travelling(c)) {
                let n = std::mem::take(&mut st.till);
                c.coins += n;
                self.log.push(tick, "stall", Some(&st.place), &[owner], format!("{} takes up {n} coins from the till of {} (purse now {}).", c.name, st.name, c.coins));
            }
        }
    }

    fn contracts(&mut self) {
        let tick = self.world.tick;
        // The two halves of a swap change hands once both stand together holding their parts: each
        // waited on the other to give first, and 51 of 206 two-sided talk deals broke both ways in
        // the same hour (ticks 125000-131410; Velora's 30 plank for Adanneon's 30 coins, session 1398).
        let swaps: Vec<(Contract, Contract)> = self.world.contracts.iter().filter(|a| a.status == Deal::Open)
            .filter_map(|a| self.world.contracts.iter().find(|b| b.id > a.id && b.status == Deal::Open && b.due == a.due && b.debtor == a.creditor && b.creditor == a.debtor).map(|b| (a.clone(), b.clone())))
            .collect();
        for (a, b) in swaps {
            let (Some(x), Some(y)) = (self.world.characters.get(&a.debtor), self.world.characters.get(&b.debtor)) else { continue };
            if !(x.alive && y.alive && x.place == y.place && !actions::travelling(x) && !actions::travelling(y) && actions::char_has(x, &a.owed) && actions::char_has(y, &b.owed)) {
                continue;
            }
            for k in [&a, &b] {
                actions::char_take(self.world.characters.get_mut(&k.debtor).unwrap(), &k.owed);
                crate::wyrm::received(&mut self.world, &k.creditor, &k.owed);
                actions::char_give(self.world.characters.get_mut(&k.creditor).unwrap(), &k.owed);
                actions::settle_debts(&mut self.world, self.content, &k.debtor, &k.creditor, &k.owed, k.id, &mut self.log);
            }
        }
        let mut broken = vec![];
        for k in self.world.contracts.iter_mut().filter(|k| k.status == Deal::Open && k.due <= tick) {
            k.status = Deal::Broken;
            broken.push(k.clone());
        }
        // Settled debts live on in the archive only; a broken one stays three days to be made good
        // late (Will gave Archeon the missing loaf and Mikey Jaquki 18 plank after theirs broke,
        // session 1353, and nothing counted it).
        self.world.contracts.retain(|k| k.status == Deal::Open || (k.status == Deal::Broken && tick < k.due + LATE_HOURS) || (k.status == Deal::Sold && self.world.characters.get(&k.debtor).is_some_and(|d| d.alive)));
        if hour_of(tick) == DAWN_HOUR {
            actions::dun(&mut self.world, &mut self.log);
        }
        // A swap neither side kept falls through, and neither is held to it: Aki's 11 iron tools for
        // Vaelith's 830 coins both broke in one hour (session 2244), Aki's runner paid 105 at the going
        // price for tools never sent, and Vaelith still owed, and paid, all 830.
        let void: Vec<(Contract, Contract)> = broken.iter()
            .filter_map(|a| broken.iter().find(|b| b.id > a.id && b.due == a.due && b.debtor == a.creditor && b.creditor == a.debtor).map(|b| (a.clone(), b.clone())))
            .collect();
        for (a, b) in &void {
            self.world.contracts.retain(|o| o.id != a.id && o.id != b.id);
            for (x, y) in [(&a.debtor, &b.debtor), (&b.debtor, &a.debtor)] {
                if let Some(c) = self.world.characters.get_mut(x) {
                    c.mind.relations.entry(y.clone()).or_default().shift(-1);
                }
            }
            let text = format!(
                "The deal between {} and {} falls through: neither gave their part by the hour ({} owed {}, {} owed {}), so neither is held to it.",
                self.world.char_name(&a.debtor), self.world.char_name(&b.debtor),
                self.world.char_name(&a.debtor), actions::bag_text_coins(self.content, &a.owed), self.world.char_name(&b.debtor), actions::bag_text_coins(self.content, &b.owed)
            );
            self.log.push(tick, "deal_void", None, &[&a.debtor, &b.debtor], text);
        }
        broken.retain(|k| !void.iter().any(|(a, b)| a.id == k.id || b.id == k.id));
        for mut k in broken {
            // Store credit owed a people (actions::Credit) burns the standing that bought it.
            if self.world.factions.contains_key(&k.creditor) {
                actions::credit_broken(&mut self.world, self.content, &k, &mut self.log);
                continue;
            }
            // A creditor's counting house takes what is owed from the debtor's purse, pack and chest
            // (Seraphine's Nightjar's Bank: 6 debts broke in session 1304 and loans bound no one).
            let mut taken = Bag::new();
            let collects = self.world.collects(&k.creditor, self.content);
            if collects {
                if let Some(d) = self.world.characters.get_mut(&k.debtor) {
                    for (item, n) in k.owed.iter_mut() {
                        let got = if item == COINS {
                            let purse = (*n).min(d.coins);
                            d.coins -= purse;
                            let chest = (*n - purse).min(d.chest.get(COINS).copied().unwrap_or(0));
                            crate::state::bag_take(&mut d.chest, COINS, chest);
                            purse + chest
                        } else {
                            let got = (*n).min(d.inventory.get(item).copied().unwrap_or(0));
                            crate::state::bag_take(&mut d.inventory, item, got);
                            got
                        };
                        *n -= got;
                        crate::state::bag_add(&mut taken, item, got);
                    }
                }
                k.owed.retain(|_, n| *n > 0);
                if let Some(c) = self.world.characters.get_mut(&k.creditor) {
                    for (item, n) in &taken {
                        if item == COINS {
                            c.coins += n;
                        } else {
                            crate::state::bag_add(&mut c.inventory, item, *n);
                        }
                    }
                }
            }
            if !taken.is_empty() {
                let text = format!("{}'s counting house takes from {} what was owed: {}.", self.world.char_name(&k.creditor), self.world.char_name(&k.debtor), actions::bag_text_coins(self.content, &taken));
                self.log.push(tick, "debt_paid", None, &[&k.debtor, &k.creditor], text);
                self.world.befriend(&k.debtor, &k.creditor, 0.0);
                if let Some(d) = self.world.characters.get_mut(&k.debtor) {
                    d.mind.relations.entry(k.creditor.clone()).or_default().shift(-1);
                }
            }
            // Goods promised and not given are paid at their going price from the debtor's purse and
            // chest, sent by runner: 36 of 46 debts broken between peoples (sessions 1900-1913) were
            // goods the debtor never got, though the line said so (Mara's beeswax to Bob, Aki and Will,
            // with 4,700 coins in her purse), and the trust of the new trade broke with them.
            let (paid, coin) = actions::coin_for(&self.world, self.content, &k.debtor, &k.owed);
            if coin > 0 {
                if let Some(d) = self.world.characters.get_mut(&k.debtor) {
                    let purse = coin.min(d.coins);
                    d.coins -= purse;
                    crate::state::bag_take(&mut d.chest, COINS, coin - purse);
                }
                if let Some(c) = self.world.characters.get_mut(&k.creditor) {
                    c.coins += coin;
                }
                for (item, n) in &paid {
                    crate::state::bag_take(&mut k.owed, item, *n);
                }
                let text = format!("{} had not given {} {} by the hour and pays its going price instead: {coin} coins go to them by runner.", self.world.char_name(&k.debtor), self.world.char_name(&k.creditor), actions::bag_text_coins(self.content, &paid));
                self.log.push(tick, "debt_coin", None, &[&k.debtor, &k.creditor], text);
                self.world.befriend(&k.debtor, &k.creditor, 0.0);
            }
            if let Some(open) = self.world.contracts.iter_mut().find(|o| o.id == k.id) {
                open.owed = k.owed.clone();
            }
            if k.owed.is_empty() {
                self.world.contracts.retain(|o| o.id != k.id);
                continue;
            }
            if let Some(d) = self.world.characters.get_mut(&k.debtor) {
                d.reputation -= 3;
            }
            if let Some(c) = self.world.characters.get_mut(&k.creditor) {
                let r = c.mind.relations.entry(k.debtor.clone()).or_default();
                r.shift(-3);
                r.note = format!("broke their promise to pay {}", actions::bag_text_coins(self.content, &k.owed));
            }
            // No counting house was ever laid (session 1305-1328), while 5 debts broke in session 1328
            // and deals were 28% of the lessons: the creditor learns of it when the loss comes.
            // The Pact's house stood while Bob was told none did (Beard's 2 wheat, session 1632).
            let house = if !taken.is_empty() {
                ""
            } else if collects {
                " Their counting house found none of it in the debtor's purse, pack or chest."
            } else {
                " No counting house of theirs stood to take it from the debtor's purse, pack and chest (a builder at 30 lays one, over a storehouse even at a full home)."
            };
            let text = format!(
                "{} failed to repay {} what was owed ({}). The debt is broken; given by {}, it is made good.{house}",
                self.world.char_name(&k.debtor), self.world.char_name(&k.creditor), actions::bag_text_coins(self.content, &k.owed), clock(k.due + LATE_HOURS)
            );
            self.log.push(tick, "debt_broken", None, &[&k.debtor, &k.creditor], text);
            let why = format!("{} broke their word to pay {}", self.world.char_name(&k.debtor), actions::bag_text_coins(self.content, &k.owed));
            crate::mood::feel(&mut self.world, self.content, &k.creditor, "anger", 55.0, &k.debtor, why, &mut self.log);
            actions::betray(&mut self.world, self.content, &k.debtor, "break_word", &mut self.log);
        }
    }

    /// Show this tick's events to everyone who saw them.
    fn witness(&mut self, from: usize) {
        let tick = self.world.tick;
        let events = self.log.events[from..].to_vec();
        for e in events {
            let line = format!("{:02}:00 {}", hour_of(tick), e.text);
            for c in self.world.characters.values_mut().filter(|c| c.alive) {
                let saw = e.actors.iter().any(|a| a == &c.id)
                    || (e.place.as_deref() == Some(c.place.as_str()) && !actions::travelling(c) && !c.asleep)
                    || e.data.get("news_for").and_then(|f| f.as_str()) == Some(c.faction.as_str());
                if saw && stirs(&e, c) {
                    c.stirred = true;
                }
                // Others' daily work is not news: Velora's night read Cerys make bread and keep her
                // stall hour after hour among 45 lines of the day (session 471).
                let routine = matches!(e.kind.as_str(), "crafted" | "gathered" | "stall" | "market" | "broke") && !e.actors.iter().any(|a| a == &c.id);
                if saw && !routine {
                    c.mind.today.push_back(line.clone());
                    if c.mind.today.len() > 60 {
                        // Busy towns flood the day with others' chatter; drop that before the character's own deeds.
                        let i = c.mind.today.iter().position(|l| !l.contains(&c.name)).unwrap_or(0);
                        c.mind.today.remove(i);
                    }
                }
            }
        }
    }

    /// Meetings: whoever stands at the place has come. Members set out as soon as they are free and
    /// whoever has come waits there, working; when all have come (or at its last hour, those there)
    /// the rest go with its first as company, or set off together to its onward place. Past its
    /// hours unmet, it is broken; one agreed in talk moves trust either way.
    fn meetings(&mut self) {
        let tick = self.world.tick;
        let world = &mut self.world;
        for i in 0..world.meetings.len() {
            let m = world.meetings[i].clone();
            for id in &m.members {
                let Some(c) = world.characters.get(id).filter(|c| c.alive) else { continue };
                // Roadman George set off from Bloodbriar 4h before his voice gathered the raid there: on
                // the road he counted as come and was held, and at the Necropolis he could neither travel
                // nor be sent back until the gathering broke, 22h later (session 1331).
                let (here, free) = (c.place == m.place && !actions::travelling(c), c.activity.is_none() && actions::able(world, c));
                if here && !m.came.contains(id) {
                    world.meetings[i].came.push(id.clone());
                }
                if here {
                    world.characters.get_mut(id).unwrap().held = m.at + GATHER_HOURS;
                } else if free {
                    world.characters.get_mut(id).unwrap().steady = None;
                    let _ = begin(world, self.content, id, Action::Move { to: m.place.clone(), carry: Bag::new() }, &m.what, &mut self.log);
                }
            }
        }
        // Ted and Nick agreed "nobody goes to Vel unless the company agrees" at meeting after meeting
        // and never set off (lab, session 682): a meeting with an onward place sets off when met.
        let mut met = vec![];
        for i in 0..world.meetings.len() {
            let m = world.meetings[i].clone();
            // In a lab Jack slept through his gathering's last hour and Jaquki led off with Mikey alone,
            // the rest left behind (Nov 2 2026): the meeting wakes its leader to set off.
            let lead_sleeps = world.characters.get(&m.members[0]).is_some_and(|c| c.alive && c.place == m.place && c.activity.as_ref().is_some_and(|a| matches!(a.action, Action::Sleep { .. })));
            let others = m.members[1..].iter().all(|x| world.characters.get(x).is_none_or(|c| !c.alive || c.place == m.place));
            if !m.then.is_empty() && lead_sleeps && (others || tick + 1 == m.at + GATHER_HOURS) {
                actions::interrupt(world, self.content, &m.members[0], &mut self.log);
                world.characters.get_mut(&m.members[0]).unwrap().mind.today.push_back("You are woken: those you were to meet are here to set off.".into());
            }
            let ready = |c: &Character| c.place == m.place && !actions::travelling(c) && actions::able(world, c);
            let here: Vec<String> = m.members.iter().filter(|x| world.characters.get(*x).is_some_and(|c| ready(c))).cloned().collect();
            let all = m.members.iter().all(|x| here.contains(x) || world.characters.get(x).is_none_or(|c| !c.alive));
            if here.len() < 2 || !(all || tick + 1 == m.at + GATHER_HOURS) {
                continue;
            }
            met.push(m.id);
            let lead = here[0].clone();
            for x in &here[1..] {
                if !world.is_hostile(&world.characters[x].faction, &world.characters[&lead].faction) {
                    let line = if m.agreed {
                        format!("You met {} as agreed ({}): you go with them until {}, wherever they go; work beside them meanwhile.", world.char_name(&lead), m.what, clock(tick + m.gather))
                    } else {
                        format!("Your voice's gathering is met: you go with {} until {}, wherever they go; work beside them meanwhile.", world.char_name(&lead), clock(tick + m.gather))
                    };
                    let c = world.characters.get_mut(x).unwrap();
                    (c.follows, c.held) = (lead.clone(), tick + m.gather);
                    c.mind.today.push_back(line);
                }
            }
            // Jack's six marched to Smugglers' Stair "to raid together" and he turned for Ashford with
            // his planks: once met, the gathering's line was gone and its purpose with it (Nov 2 2026).
            if !m.agreed && m.what != GATHERED {
                for x in &here {
                    world.characters.get_mut(x).unwrap().whisper_now(tick, m.what.clone());
                }
            }
            if m.agreed {
                let with = here[1..].iter().map(|x| world.char_name(x)).collect::<Vec<_>>().join(", ");
                let line = format!("{with} met you as agreed ({}): they go with you until {}, wherever you go; lead the work.", m.what, clock(tick + m.gather));
                world.characters.get_mut(&lead).unwrap().mind.today.push_back(line);
            }
            world.characters.get_mut(&lead).unwrap().held = 0;
            if m.then.is_empty() {
                continue;
            }
            actions::interrupt(world, self.content, &lead, &mut self.log);
            world.characters.get_mut(&lead).unwrap().activity = None;
            if world.places.get(&m.then).is_some_and(|p| p.kind == "lair") {
                crate::wyrm::chart_from_company(world, &lead, &here);
            }
            // A gathering sent on to the wyrm's lair without the whole chart at hand went nowhere unheard.
            if let Err(e) = begin(world, self.content, &lead, Action::Move { to: m.then.clone(), carry: Bag::new() }, &m.what, &mut self.log) {
                let text = format!("{} cannot lead the gathering on to {}: {e}", world.char_name(&lead), world.place_name(&m.then));
                self.log.push(tick, "meeting", Some(&m.place), &here.iter().map(String::as_str).collect::<Vec<_>>(), text);
            }
            world.characters.get_mut(&lead).unwrap().steady = None;
        }
        // The company runs out: one goes one's own way again.
        for c in world.characters.values_mut().filter(|c| c.held > 0 && c.held <= tick) {
            c.held = 0;
            if !std::mem::take(&mut c.follows).is_empty() {
                c.mind.today.push_back("The company you were set in has run its hours: you go your own way again.".into());
            }
        }
        let (over, open): (Vec<Meeting>, Vec<Meeting>) = std::mem::take(&mut world.meetings).into_iter().partition(|m| met.contains(&m.id) || tick + 1 >= m.at + GATHER_HOURS);
        world.meetings = open;
        for m in over {
            let (came, missed): (Vec<String>, Vec<String>) = m.members.iter().filter(|x| world.characters.get(*x).is_some_and(|c| c.alive)).cloned().partition(|x| m.came.contains(x));
            // Who came and is not met waits no longer for it.
            for x in m.members.iter().filter(|x| !met.contains(&m.id) && m.came.contains(x)) {
                world.characters.get_mut(x).unwrap().held = 0;
            }
            let names = |w: &World, ids: &[String]| ids.iter().map(|x| w.char_name(x)).collect::<Vec<_>>().join(", ");
            let place = world.place_name(&m.place);
            let text = match (came.is_empty(), missed.is_empty()) {
                (true, _) => format!("No one came to the meeting #{} at {place}.", m.id),
                (false, true) => format!("{} meet at {place} as they agreed: {}.", names(world, &came), m.what),
                (false, false) => format!("{} did not come to meet {} at {place}.", names(world, &missed), names(world, &came)),
            };
            if !came.is_empty() && m.agreed {
                for a in &came {
                    let gone = names(world, &missed);
                    let c = world.characters.get_mut(a).unwrap();
                    for b in &came {
                        if b != a {
                            c.mind.relations.entry(b.clone()).or_default().shift(1);
                        }
                    }
                    for b in &missed {
                        c.mind.relations.entry(b.clone()).or_default().shift(-1);
                    }
                    if !missed.is_empty() {
                        c.mind.today.push_back(format!("{gone} did not come to meet you at {place}."));
                    }
                }
                let waited = names(world, &came);
                for b in &missed {
                    world.characters.get_mut(b).unwrap().mind.today.push_back(format!("You did not come to the meeting at {place}; {waited} waited for you and trust you less."));
                }
            }
            let all: Vec<&str> = m.members.iter().map(String::as_str).collect();
            self.log.push(tick, "meeting", Some(&m.place), &all, text);
        }
    }

    /// Bands: the dead leave them, a fallen leader's strongest member leads, a dead foe or the
    /// days run out ends them. A rally sends every free member to the leader, and with the leader a
    /// member is their company; when all have come the leader is told.
    fn bands(&mut self) {
        let tick = self.world.tick;
        let world = &mut self.world;
        let mut i = 0;
        while i < world.bands.len() {
            let alive = |w: &World, id: &str| w.characters.get(id).is_some_and(|c| c.alive);
            world.bands[i].members.retain(|m| world.characters.get(m).is_some_and(|c| c.alive));
            let b = world.bands[i].clone();
            if !alive(world, &b.leader) {
                let next = b.members.iter().max_by_key(|m| actions::strength(&world.characters[*m], self.content)).cloned();
                match next {
                    Some(n) => {
                        let text = format!("{} leads the band against {} now.", world.char_name(&n), world.foe_name(&b.target));
                        let b = &mut world.bands[i];
                        b.members.retain(|m| *m != n);
                        b.leader = n.clone();
                        self.log.push(tick, "band", None, &[&n], text);
                    }
                    None => {
                        world.bands.remove(i);
                    }
                }
                continue;
            }
            let stands = world.foe_people(&b.target).is_some();
            if !stands || tick >= b.since + BAND_DAYS * 24 {
                let why = if stands { format!("its {BAND_DAYS} days are over") } else { format!("{} is dead", world.foe_name(&b.target)) };
                end_band(world, &mut self.log, i, &why);
                continue;
            }
            let lead = world.characters[&b.leader].clone();
            let settled = !actions::travelling(&lead);
            // Father Cain rallied at the Stair and went home to Bloodbriar; Roadman, just home, was sent
            // back down the 14h road to an empty rally (session 1335). A leader who leaves calls it off.
            let going = actions::bound_for(&lead).is_some_and(|(to, _)| to == b.at);
            if b.rally && !b.at.is_empty() && !going && (!settled || lead.place != b.at) {
                world.bands[i].rally = false;
                let text = format!("You left {} where you rallied your band, so the rally is called off; rally it again where you stand.", world.place_name(&b.at));
                let c = world.characters.get_mut(&b.leader).unwrap();
                c.mind.today.push_back(text);
                i += 1;
                continue;
            }
            // The foe set off last hour for where the band would win: the leader hears of it.
            if let Some((to, when)) = world.characters.get(&b.target).filter(|o| !crate::wyrm::is(o) && o.activity.as_ref().is_some_and(|a| a.started + 1 == tick)).and_then(actions::bound_for) {
                if to != lead.place && actions::hunt_odds_at(world, self.content, &b, &[], to) >= actions::BAND_ODDS {
                    let text = format!("{} is on the road to {}, there at {}: your band would win there; rally it there to lie in wait.", world.char_name(&b.target), world.place_name(to), clock(when));
                    let c = world.characters.get_mut(&b.leader).unwrap();
                    c.stirred = true;
                    c.mind.today.push_back(text);
                }
            }
            let at = if b.rally && !b.at.is_empty() { b.at.clone() } else { lead.place.clone() };
            // Gareth went with Raivo to deliver grindstones, fetch honey and hunt in Greenwood for two
            // days after one rally (lab band): a gathered band marches with its leader for a day.
            let marching = tick < b.march;
            for m in &b.members {
                let x = &world.characters[m];
                // Roadman George, hunger 100, went for food from the Howe three times and was called back
                // each time to Nick's rally there, Nick 7h off at Bloodbriar, and starved (session 1311).
                let starving = world.has_needs(x) && (x.hunger >= 60.0 || x.thirst >= 60.0);
                let free = x.alive && !x.asleep && !starving && x.gaoled <= tick && !actions::senseless(x) && actions::fettered_by(world, x).is_none();
                if x.place == lead.place && !actions::travelling(x) && (marching || b.rally) {
                    world.characters.get_mut(m).unwrap().follows = b.leader.clone();
                } else if !marching && !b.rally && x.follows == b.leader {
                    world.characters.get_mut(m).unwrap().follows.clear();
                } else if b.rally && free && !actions::travelling(x) && x.place != at {
                    actions::interrupt(world, self.content, m, &mut self.log);
                    world.characters.get_mut(m).unwrap().activity = None;
                    if begin(world, self.content, m, Action::Move { to: at.clone(), carry: Bag::new() }, "my band's leader calls", &mut self.log).is_ok() {
                        world.characters.get_mut(m).unwrap().steady = None;
                    }
                }
            }
            if b.rally && settled && lead.place == at && b.members.iter().all(|m| world.characters[m].place == at && !actions::travelling(&world.characters[m])) {
                (world.bands[i].rally, world.bands[i].march, world.bands[i].since) = (false, tick + MARCH_HOURS, tick);
                let names: Vec<String> = b.members.iter().map(|m| world.char_name(m)).collect();
                let text = format!("{}'s band against {} has gathered at {}: {}; for {MARCH_HOURS} hours they go where {} goes.", lead.name, world.foe_name(&b.target), world.place_name(&lead.place), names.join(", "), lead.name);
                let c = world.characters.get_mut(&b.leader).unwrap();
                c.stirred = true;
                c.mind.today.push_back(text.clone());
                let all: Vec<&str> = std::iter::once(b.leader.as_str()).chain(b.members.iter().map(String::as_str)).collect();
                self.log.push(tick, "band", Some(&lead.place), &all, text);
            }
            i += 1;
        }
    }

    /// Most crafts were one batch, gathers and rests one hour (w1, sessions 466-469), so 25
    /// characters asked a model almost every waking hour. Chosen steady work goes on without
    /// asking while nothing stirs: no one comes, speaks, offers, fights or steals beside them,
    /// they are not hungry, thirsty or hurt, no goal target is newly met, and the same day's
    /// choice is under four hours old. Whatever fails to begin again goes back to them.
    fn keep_steady(&mut self, id: &str) -> bool {
        let (world, content, tick) = (&self.world, self.content, self.world.tick);
        let c = &world.characters[id];
        let Some(st) = c.steady.clone() else { return false };
        let fresh = day_of(st.since) == day_of(tick) && tick < st.since + 4 && c.whisper.as_ref().is_none_or(|w| w.tick < st.since);
        let needs = world.has_needs(c) && (c.hunger >= 50.0 || c.thirst >= 50.0);
        let worth = match &st.action {
            // A glut (50 in one's people's store) wants a choice. A goal's own craft goes on: the
            // models repeat it on purpose, and stopping it sent 15 of 46 same repeats back (lab).
            Action::Craft { recipe, .. } => !content.recipes.get(recipe).is_some_and(|r| r.outputs.keys().any(|k| world.factions.get(&c.faction).is_some_and(|f| f.stockpile.get(k).is_some_and(|n| *n >= 50)))),
            Action::Rest { .. } => c.health < 100.0,
            _ => true,
        };
        let go = fresh && !needs && worth && !c.stirred && c.health >= st.health - 1.0 && goals_met(world, c) == st.met;
        // A deed named as the next was chosen knowing what comes: of 25 dropped in a lab hour run, 10 were
        // stirred (someone came or spoke), 5 crossed midnight, 7 were a meal's hunger, a scratch or the
        // goal it was for being met. It waits up to 12 hours after the deed before it ends, for a fight, real
        // hunger or a wound only: counted from the choice, every 12h sleep's next deed was dropped as it woke,
        // 0 of 132 run in sessions 1715-1722, and every 13h+ road's (the bug hunt, Nov 20 2026).
        let go = go || st.once && tick < st.since.max(st.ends) + 12 && worth && !(world.has_needs(c) && (c.hunger >= 80.0 || c.thirst >= 80.0)) && c.health >= st.health - 10.0 && c.whisper.as_ref().is_none_or(|w| w.tick < st.since);
        // Vaelith, robbed of food and water at 19 health, slept and then set off 22h to the Athenaeum as
        // queued, and died of thirst an hour short (session 914): a road one's want outlasts asks again.
        let road = match &st.action {
            Action::Move { to, .. } => world.route(&c.place, to, &c.id).map_or(0, |r| r.0),
            _ => 0,
        };
        let go = go && actions::want_in(world, content, c, road as f32 + 2.0).is_none();
        // Velori, queued to walk home from the Grey Moor, was driven by a highwayman to Rustwater Gully,
        // set off on its 30h road as planned and starved on it (session 1509): one who fled is asked again.
        let go = go && (st.at.is_empty() || st.at == c.place);
        // Raivo came to the Wolf-Queen's Cairn for its paymaster's silver, fought its wight with the road
        // home queued and walked off from 1,800 coins on the ground (session 1562): a fortune at one's feet asks again.
        let fortune = || world.places[&c.place].ground.iter().map(|(k, n)| n * if k == crate::state::COINS { 1 } else { content.items.get(k).map_or(0, |d| d.value) }).sum::<u32>() >= 500;
        let go = go && !(matches!(st.action, Action::Move { .. }) && fortune());
        // Jaquki bore Garrick's 2,500 coins 15h to the Hollow Altar and slept there with a road queued; the
        // night planned "lay the coins", and they woke and walked away (session 2472): a road queued
        // before the night's plan asks again.
        let go = go && !(st.once && matches!(st.action, Action::Move { .. }) && c.reflected >= st.since);
        // The Crimson Pact asked that one gathering iron where only 40 lie go on to the stone their
        // people need (session 681): a dry source turns steady work to the richest other one here
        // that one's people's store holds under 30 of, or one's plan or goals name.
        let mut st = st;
        if let Action::Gather { item, hours, .. } = &st.action {
            let res = &world.places[&c.place].resources;
            if !res.iter().any(|r| r.def.item == *item && r.def.stock >= 1.0) {
                let aims = format!("{} {}", c.mind.plan, c.mind.goals.iter().map(|g| g.text.as_str()).collect::<Vec<_>>().join(" ")).to_lowercase();
                let store = world.factions.get(&c.faction).map(|f| &f.stockpile);
                let need = |k: &str| {
                    !content.items.get(k).is_some_and(|d| d.drawn)
                        && (store.is_some_and(|s| s.get(k).copied().unwrap_or(0) < crate::creatures::STOCK_ENOUGH) || aims.contains(&content.item_name(k).to_lowercase()))
                };
                if let Some(r) = res.iter().filter(|r| r.def.stock >= 1.0 && r.def.item != *item && need(&r.def.item)).max_by(|a, b| a.def.stock.total_cmp(&b.def.stock)) {
                    st.label = format!("gather {} (the {} ran dry)", content.item_name(&r.def.item), content.item_name(item));
                    st.action = Action::Gather { item: r.def.item.clone(), hours: *hours, at: None };
                }
            }
        }
        let before = held(&self.world, id, &st.action);
        if go && begin(&mut self.world, self.content, id, st.action.clone(), &st.why, &mut self.log).is_ok() {
            let action = moved(st.label.clone(), &st.action, &before, &held(&self.world, id, &st.action));
            let c = self.world.characters.get_mut(id).unwrap();
            c.steady = (!st.once).then(|| st.clone());
            c.thoughts.push_back(Thought { tick, action, why: if st.once { "(next, as planned)" } else { "(keeps at it)" }.into(), failed: None });
            while c.thoughts.len() > 40 {
                c.thoughts.pop_front();
            }
            self.trace.push(json!({"tick": tick, "who": id, "verb": if st.once { "then" } else { "steady" }, "kept": serde_json::to_value(&st.action).unwrap_or_default()}));
            return true;
        }
        self.world.characters.get_mut(id).unwrap().steady = None;
        false
    }

    /// A patrol at war goes on without asking: it falls on an enemy here it would beat, burns what of
    /// theirs stands unguarded here, else sets off for the nearest such within 12 hours; with none,
    /// or hungry, thirsty, hurt or tired, its model chooses (players, Nov 8 2026: war was all talk,
    /// bands raised and broken, no raid in 20 days). War or none, one lying in wait on the road falls
    /// on another people's wagon passing that it would beat, and waits for one due within 3h.
    fn patrol(&mut self, id: &str) -> bool {
        let (world, content, tick) = (&self.world, self.content, self.world.tick);
        let c = &world.characters[id];
        // The people's war plan, set before the war or in it, takes all its folk at war.
        let war = world.factions.get(&c.faction).is_some_and(|f| !f.hostile.is_empty());
        let plan = world.factions.get(&c.faction).filter(|_| war).map_or("", |f| f.war_plan.as_str());
        let on = actions::on_patrol(world, c);
        if !(on || plan == "defend") || !actions::patrol_fit(world, c) {
            return false;
        }
        let own_land = actions::own_ground(world, c);
        let on_patrol = |o: &Character| actions::on_patrol(world, o);
        let mut mates: Vec<String> = vec![];
        // Lying in wait on the road, war or none: a wagon passing is fallen on, one due soon waited for.
        let prey = (c.patrol && tick >= actions::steal_again(content, c)).then(|| actions::wagons_passing(world, c)).unwrap_or_default().into_iter()
            .filter(|(f, i)| { let (_, a, d) = actions::waylay_sides(world, content, c, f, *i); actions::waylay_chance(a, d) as f32 >= actions::PATROL_ODDS * 100.0 })
            .max_by_key(|(f, i)| world.factions[f].wagons[*i].purse);
        let due = world.factions.iter().filter(|(f, _)| **f != c.faction && !world.spares_wagons(f, &c.faction))
            .any(|(_, x)| x.wagons.iter().any(|w| crate::economy::road_eta(world, w, &c.place).is_some_and(|h| h <= 3)));
        let (action, label) = if let Some((f, _)) = prey {
            let name = world.char_name(&f);
            (Action::Waylay { wagon: f }, format!("lying in wait, falls on {name}'s wagon"))
        } else if c.patrol && due && tick >= actions::steal_again(content, c) {
            (Action::Rest { hours: 1 }, "lying in wait for a wagon".to_string())
        } else if !war {
            return false;
        } else if let Some(t) = actions::patrol_foe(world, content, c).filter(|_| on || own_land) {
            let name = world.char_name(&t);
            let how = if on { "on patrol" } else { "defending their land" };
            (Action::Attack { target: t, stance: "steady".into(), mercy: "rob".into(), spell: String::new() }, format!("{how}, falls on {name}"))
        } else if !on {
            return false;
        } else if let Some(b) = actions::razable(world, c).first() {
            (Action::Raze { building: b.id.to_string() }, format!("on patrol, burns the {}", content.building_name(&b.kind)))
        } else if let Some(at) = Some(actions::patrol_muster(world, c)).filter(|at| *at != c.place && world.route(&c.place, at, &c.id).is_some_and(|r| r.0 <= 24)) {
            // A patrol goes out together: one apart first joins where most of it is.
            let name = world.place_name(&at);
            (Action::Move { to: at, carry: Bag::new() }, format!("on patrol, musters with their people at {name}"))
        } else if let Some(w) = world.characters.values().find(|o| o.alive && o.faction == c.faction && on_patrol(o) && actions::bound_for(o).is_some_and(|(to, at)| to == c.place && at <= tick + 4)) {
            (Action::Rest { hours: 1 }, format!("on patrol, waits for {}", w.name))
        } else if world.characters.values().any(|o| o.alive && o.faction == c.faction && o.place == c.place && o.asleep && on_patrol(o)) {
            // Its own asleep here: work meanwhile (Corvin waited 9 hours on Alban's sleep in a copy of w1).
            return false;
        } else if let Some((to, h)) = actions::patrol_goal(world, c) {
            if actions::want_in(world, content, c, h as f32 + 2.0).is_some() {
                return false;
            }
            let name = world.place_name(&to);
            mates = world.characters.values().filter(|o| o.id != c.id && o.alive && o.faction == c.faction && o.place == c.place && !o.asleep && !actions::travelling(o) && on_patrol(o) && actions::patrol_fit(world, o)).map(|o| o.id.clone()).collect();
            (Action::Move { to, carry: Bag::new() }, format!("on patrol, sets off for {name}"))
        } else {
            return false;
        };
        let why = "(on patrol)";
        for m in &mates {
            self.world.characters.get_mut(m).unwrap().follows = id.to_string();
        }
        if begin(&mut self.world, self.content, id, action.clone(), why, &mut self.log).is_err() {
            return false;
        }
        let c = self.world.characters.get_mut(id).unwrap();
        c.thoughts.push_back(Thought { tick, action: label, why: why.into(), failed: None });
        while c.thoughts.len() > 40 {
            c.thoughts.pop_front();
        }
        self.trace.push(json!({"tick": tick, "who": id, "verb": "patrol", "kept": serde_json::to_value(&action).unwrap_or_default()}));
        true
    }

    /// A gathered band against one person goes after them without asking while it would win 50 in
    /// 100 where they stand: bands against the Brotherhood's outlaws (600-1,634 coins a head) were
    /// raised some 60 times in sessions 1414-1454, gathered at Bloodbriar and broke up, none struck;
    /// Iven's of three stood "about 100%" against Rufus alone at Gullcliff Mine (session 1454).
    fn hunt(&mut self, id: &str) -> bool {
        let (world, content, tick) = (&self.world, self.content, self.world.tick);
        let c = &world.characters[id];
        // The wyrm is fought only in its lair, by the leader's own choice (assail).
        let Some(b) = world.bands.iter().find(|b| b.leader == id && tick < b.march && (world.foe_beast(&b.target).is_some() || world.characters.get(&b.target).is_some_and(|f| f.alive && !crate::wyrm::is(f)))) else { return false };
        if (world.has_needs(c) && (c.hunger >= 60.0 || c.thirst >= 60.0)) || c.health < 50.0 || c.tired >= 18.0 || actions::hunt_odds(world, content, b, &[]) < actions::BAND_ODDS {
            return false;
        }
        // A beast in its nest: march there, and fall on it when it is home.
        if let Some(m) = world.foe_beast(&b.target) {
            let (bid, at, name) = (b.id, m.place.clone(), content.wild.get(&m.kind).map_or(m.kind.clone(), |d| d.name.clone()));
            let (action, label, road) = if at != c.place {
                let Some(r) = world.route(&c.place, &at, &c.id) else { return false };
                (Action::Move { to: at.clone(), carry: Bag::new() }, format!("with the band, goes after the {name} to {}", world.place_name(&at)), r.0)
            } else if m.busy_until > tick {
                return false;
            } else {
                (Action::Attack { target: b.target.clone(), stance: "steady".into(), mercy: "kill".into(), spell: String::new() }, format!("with the band, falls on the {name}"), 0)
            };
            return self.hunt_with(id, bid, action, label, road);
        }
        let (bid, foe) = (b.id, &world.characters[&b.target]);
        let at = actions::foe_at(world, &foe.id);
        let (action, label, road) = if at != c.place {
            let Some(r) = world.route(&c.place, &at, &c.id) else { return false };
            (Action::Move { to: at.clone(), carry: Bag::new() }, format!("with the band, goes after {} to {}", foe.name, world.place_name(&at)), r.0)
        } else if actions::travelling(foe) || actions::in_sanctuary(foe) {
            return false;
        } else {
            let mercy = if actions::bounty_on(world, &foe.id) >= actions::OUTLAW { "kill" } else { "rob" };
            (Action::Attack { target: foe.id.clone(), stance: "steady".into(), mercy: mercy.into(), spell: String::new() }, format!("with the band, falls on {}", foe.name), 0)
        };
        self.hunt_with(id, bid, action, label, road)
    }

    fn hunt_with(&mut self, id: &str, bid: u64, action: Action, label: String, road: u64) -> bool {
        let tick = self.world.tick;
        let why = "(the band hunts)";
        if begin(&mut self.world, self.content, id, action.clone(), why, &mut self.log).is_err() {
            return false;
        }
        if let Some(b) = self.world.bands.iter_mut().find(|b| b.id == bid) {
            b.march = b.march.max(tick + road + 2);
        }
        let c = self.world.characters.get_mut(id).unwrap();
        c.thoughts.push_back(Thought { tick, action: label, why: why.into(), failed: None });
        while c.thoughts.len() > 40 {
            c.thoughts.pop_front();
        }
        self.trace.push(json!({"tick": tick, "who": id, "verb": "hunt", "kept": serde_json::to_value(&action).unwrap_or_default()}));
        true
    }

    /// Who is asked this hour: the free, once steady work that goes on without asking has gone on.
    pub fn askers(&mut self) -> Vec<String> {
        let mut idle: Vec<String> = self
            .world
            .characters
            .values()
            .filter(|c| free_to_act(c, self.world.tick))
            .map(|c| c.id.clone())
            .collect();
        // A patrol first: an enemy come or a building to burn goes before the work one kept at.
        idle.retain(|id| {
            let held = self.world.characters[id].gaoled > self.world.tick;
            (held || !self.patrol(id) && !self.hunt(id)) && !self.keep_steady(id)
        });
        idle.shuffle(&mut rand::thread_rng());
        idle
    }

    fn decide_all(&mut self, idle: Vec<String>) -> anyhow::Result<()> {
        let mut retry = vec![];
        self.decide_batch(&idle, &mut retry, false)?;
        if !retry.is_empty() {
            let mut again = vec![];
            // The first batch answered: a retry of only lost calls that is lost again is no outage.
            if let Err(e) = self.decide_batch(&retry, &mut again, true) {
                if !crate::brain::service_down(&e) {
                    return Err(e);
                }
                again = retry;
            }
            for id in again {
                // Two failures in a row: the character pauses for an hour.
                let tick = self.world.tick;
                if let Some(c) = self.world.characters.get_mut(&id) {
                    c.activity = Some(Activity { action: Action::Rest { hours: 1 }, label: "hesitating".into(), started: tick, ends: tick + 1, why: String::new(), pending: Bag::new(), spent: Bag::new(), practice: None, crew: false, crew_size: 0, mentor: false });
                }
            }
        }
        Ok(())
    }

    /// The words of a talk take effect, line by line: deals put and taken, goods handed over, places and findings told.
    fn hear(&mut self, lines: &[Line], about: &str) {
        let tick = self.world.tick;
        let mut put: Option<(&String, &Vow)> = None;
        // What each handed the other in this talk, before any deal was struck.
        let mut given: Vec<(String, String, Bag)> = vec![];
        for (who, other, line, give, oath, tell) in lines {
            let text = format!("{} to {}: \"{line}\"", self.world.char_name(who), self.world.char_name(other));
            self.log.push(tick, "say", None, &[who, other], text);
            // A deal taken first, so what is handed over in the same line pays what it owes.
            let first = self.world.next_id;
            take_vow(&mut self.world, self.content, &mut self.log, &mut put, who, other, about, oath.as_ref());
            // Archeon handed Will 24 coins with the deal he put forward, Will took it, and the debt
            // broke unpaid an hour later; Archeon paid again (session 1304). What was handed over
            // earlier in the talk pays the deal struck now.
            if self.world.next_id != first {
                for (from, to, bag) in given.drain(..) {
                    actions::settle_debts(&mut self.world, self.content, &from, &to, &bag, first, &mut self.log);
                }
            }
            // In session 32 Jory said "here's a loaf" four times and Sabine starved; a gift in talk now changes hands.
            // A hand-over that fails (not carried) is told the giver, who saw nothing go wrong before.
            match give.as_ref().map(|g| actions::hand_over(&mut self.world, self.content, who, other, g, &mut self.log)) {
                Some(Err(e)) => self.world.characters.get_mut(who).unwrap().last_failure = Some(format!("handing over {} in talk -> {e}", actions::bag_text_coins(self.content, give.as_ref().unwrap()))),
                Some(Ok(_)) => given.push((who.clone(), other.clone(), actions::norm_bag(self.content, give.as_ref().unwrap()))),
                None => {}
            }
            if let Some(s) = tell.as_ref().and_then(|p| Some((p, self.world.characters[who].seen.get(p)?.clone()))) {
                self.world.learn(other, s.0, &s.1);
            }
            // What one found out passes on as it was, told by them: a secret sold is a secret shared.
            if let Some(i) = tell.as_ref().and_then(|t| told_intel(&self.world, who, t)).cloned() {
                self.world.note(other, Intel { from: Some(who.clone()), ..i }, false, self.content);
            }
            // The way to a hidden place passes to the one told, and to no one else.
            if let Some(p) = tell.as_ref().filter(|p| self.world.secret_ways(who).contains(p) && !self.world.knows_way(other, p)) {
                self.world.places.get_mut(p).unwrap().known.push(other.clone());
            }
        }
    }

    /// Ask every character in `ids` in parallel, then apply in order. `again`: they were just
    /// refused and are asked anew, of the better model.
    fn decide_batch(&mut self, ids: &[String], failed: &mut Vec<String>, again: bool) -> anyhow::Result<()> {
        let world = &self.world;
        let content = self.content;
        let brain = self.brain;
        let asks: Vec<(String, Vec<actions::Choice>, String, String, Option<String>, Option<&str>)> = ids
            .iter()
            .map(|id| {
                let choices = actions::choices(world, content, id);
                let (vs, arm) = view::prompt_arm(world, content, &world.characters[id], false);
                let (system, prompt) = view::with_variants(&vs, view::DAY_SYSTEM, view::day_prompt(world, content, &world.characters[id], &choices));
                (id.clone(), choices, prompt, system, arm, if again { Some("refused") } else { care(&world.characters[id]).then_some("need") })
            })
            .collect();
        let replies = par_map(&asks, self.parallel, |(id, choices, prompt, system, _, care)| {
            let t0 = std::time::Instant::now();
            let r = brain.decide(world, &world.characters[id], choices, system, prompt, care.is_some());
            if t0.elapsed().as_secs() > 60 {
                eprintln!("slow decision for {id}: {:.0}s", t0.elapsed().as_secs_f32());
            }
            r
        });
        self.check_brain(replies.iter().map(|(_, r)| r))?;
        let mut talks: Vec<(String, String, String)> = vec![];
        for ((id, choices, prompt, _, variant, care), (model, reply)) in asks.into_iter().zip(replies) {
            let tick = self.world.tick;
            // All decide at once, then act in turn: Brann, arrested by Edda, still walked off on
            // the move he chose before (review of Oct 23).
            if !free_to_act(&self.world.characters[&id], tick) {
                continue;
            }
            let mut verb = String::from("?");
            let (outcome, action_text, why, raw) = match reply {
                Err(e) => (Err(format!("{e}")), String::new(), String::new(), String::new()),
                Ok((d, raw)) => {
                    let d = placeholder_then(neighbour_args(d, &choices), &choices);
                    let ch = &choices[d.choice];
                    verb = ch.template["verb"].as_str().unwrap_or("?").to_string();
                    // The night's plan said "deposit 20 wheat" long after it was stored (session 164):
                    // a character rewrites the rest of the day as it goes.
                    if let Some(p) = &d.plan {
                        self.world.characters.get_mut(&id).unwrap().mind.plan = p.clone();
                    }
                    if let Some(q) = &d.ask_voice {
                        ask_voice(&mut self.world, &mut self.log, &id, q, "day", tick);
                    }
                    let mut args = d.args.clone();
                    actions::name_building(&self.world, self.content, &self.world.characters[&id], ch, &mut args);
                    match actions::resolve(ch, &args) {
                        Err(e) => (Err(e), ch.label.clone(), d.why.clone(), raw),
                        Ok(action) => {
                            let action = actions::normalize(&self.world, self.content, action);
                            let label = ch.label.clone();
                            // Rufus and Corvin chose to talk with each other in the same hour, and the
                            // second's talk failed as "talked lately" 8 times in session 708: it joins
                            // the talk already begun, its topic told to the one who opened it.
                            let name = self.world.char_name(&id);
                            let joined = match &action {
                                Action::Talk { to, about } => talks.iter_mut().find(|(a, b, _)| a == to && *b == id).map(|t| t.2 += &format!(" ({name} wanted to talk about: {about})")).is_some(),
                                _ => false,
                            };
                            let before = held(&self.world, &id, &action);
                            let from = self.world.characters[&id].place.clone();
                            let r = if joined { Ok(()) } else { begin(&mut self.world, self.content, &id, action.clone(), &d.why, &mut self.log) };
                            let c = &self.world.characters[&id];
                            let (health, met) = (c.health, goals_met(&self.world, c));
                            let ends = c.activity.as_ref().map_or(tick, |a| a.ends);
                            let steady = (r.is_ok() && matches!(action, Action::Craft { .. } | Action::Gather { .. } | Action::Rest { .. }))
                                .then(|| Steady { action: action.clone(), label: label.clone(), why: d.why.clone(), since: tick, ends, health, met, once: false, at: c.place.clone() });
                            // The next deed begins where this one leaves them: at the road's end, else here.
                            let at = match &action {
                                Action::Move { to, .. } if self.world.places.contains_key(to) => to.clone(),
                                _ => c.place.clone(),
                            };
                            // 85% of day choices were already offered the hour before (session 802): a deed
                            // named as the next goes on without asking, as steady work does (keep_steady).
                            // A refused order of minions stands as it was, so the deed named next still goes on.
                            let then = d.then.as_ref().filter(|_| r.is_ok() || matches!(action, Action::Command { .. })).and_then(|(i, a)| {
                                let ch = &choices[*i];
                                let mut a = a.clone();
                                actions::name_building(&self.world, self.content, c, ch, &mut a);
                                let next = actions::normalize(&self.world, self.content, actions::resolve(ch, &a).ok()?);
                                // Nor is the road back: Ted set off for the Thornwold's wood with "then" the way home
                                // and turned round on arrival with nothing gathered, 4 times, as Bob from the Eel-Garth
                                // and Beard from the Raft-Jam (session 1638); at the road's end they are asked anew.
                                // Home is the exception: arriving there unpacks, and the store sends one out with more.
                                if let (Action::Move { to, .. }, Action::Move { to: back, .. }) = (&action, &next) {
                                    if *back == from && !self.world.factions.get(&c.faction).is_some_and(|f| f.home == *to) {
                                        return None;
                                    }
                                }
                                // Nor the deed that undoes this one: Handyman Pete took the Pact's ore for Jaquki's
                                // foundry and put it back by the queued deed next to it, then was refused the ore as
                                // "stored within the last few hours" three times (session 1984); 20 such in 1980-1984.
                                if let (Action::Withdraw { items: a } | Action::Deposit { items: a }, Action::Deposit { items: b } | Action::Withdraw { items: b }) = (&action, &next) {
                                    if std::mem::discriminant(&action) != std::mem::discriminant(&next) && a.keys().any(|k| b.contains_key(k)) {
                                        return None;
                                    }
                                }
                                // Changing sides is one's own choice, never a next deed: Rufus Slyshread's
                                // "then" meant a bird to Bob and named option 25, forswearing the Brotherhood
                                // for the Crimson Pact (session 879).
                                // Nor is the wardens' rite: Archeon named it as the next deed on setting off, and it was
                                // worked on arrival at 15:00 and at 09:00, outside the seal's 04-08, spending the offering twice (Nov 2026).
                                (!matches!(next, Action::Talk { .. } | Action::Defect { .. } | Action::Rite { .. })).then(|| Steady { action: next, label: format!("{} {a}", ch.label), why: d.why.clone(), since: tick, ends, health, met, once: true, at: at.clone() })
                            });
                            let steady = then.or(steady);
                            // Yet it waited the hour idle: 25 of 110 failures in session 2120 were restated orders,
                            // half with a deed named beside (Stellari's opening of the tide register): it begins now.
                            let (r, steady, text) = match steady {
                                Some(s) if r.is_err() && s.once && matches!(action, Action::Command { .. }) => {
                                    let before = held(&self.world, &id, &s.action);
                                    let r = begin(&mut self.world, self.content, &id, s.action.clone(), &d.why, &mut self.log);
                                    verb = d.then.as_ref().and_then(|(i, _)| choices[*i].template["verb"].as_str()).unwrap_or("?").to_string();
                                    let text = if r.is_ok() { moved(s.label.clone(), &s.action, &before, &held(&self.world, &id, &s.action)) } else { s.label.clone() };
                                    let keep = r.is_ok() && matches!(s.action, Action::Craft { .. } | Action::Gather { .. });
                                    (r, keep.then(|| Steady { once: false, ..s }), text)
                                }
                                s => {
                                    let text = format!("{label} {}", d.args);
                                    let text = if r.is_ok() { moved(text, &action, &before, &held(&self.world, &id, &action)) } else { text };
                                    (r, s, text)
                                }
                            };
                            self.world.characters.get_mut(&id).unwrap().steady = steady;
                            if r.is_ok() && !joined {
                                if let Action::Talk { to, about } = &action {
                                    talks.push((id.clone(), to.clone(), about.clone()));
                                    let tick = self.world.tick;
                                    self.world.characters.get_mut(&id).unwrap().mind.last_talk.insert(to.clone(), tick);
                                    self.world.characters.get_mut(to).unwrap().mind.last_talk.insert(id.clone(), tick);
                                }
                            }
                            (r, text, d.why.clone(), raw)
                        }
                    }
                }
            };
            let failed_reason = outcome.as_ref().err().map(|f| actions::veil(&self.world, &self.world.characters[&id], f));
            let c = self.world.characters.get_mut(&id).unwrap();
            c.stirred = false;
            c.dosed = false;
            let thought = Thought { tick, action: action_text.clone(), why: why.clone(), failed: failed_reason.clone() };
            if let Some(w) = c.whisper.as_mut().filter(|w| tick < w.tick + 24 && w.did.len() < 6) {
                w.did.push(thought.clone());
            }
            c.thoughts.push_back(thought);
            while c.thoughts.len() > 40 {
                c.thoughts.pop_front();
            }
            if set_down_idle(c, tick) {
                self.log.push(tick, "whisper", Some(&c.place), &[&id], format!("{} has waited {}h on a whisper, whole, and sets it down: a voice does not keep them idle", c.name, crate::state::WHISPER_IDLE));
            }
            match &failed_reason {
                Some(f) => {
                    c.last_failure = Some(format!("{action_text} -> {f}"));
                    if !c.steady.as_ref().is_some_and(|s| s.once && s.since == tick) {
                        failed.push(id.clone());
                    }
                    self.log.push(tick, "failed", None, &[&id], format!("{} tried: {} - but {f}", c.name, action_text));
                }
                None => c.last_failure = None,
            }
            let ok = failed_reason.is_none();
            crate::genes::tally(c, !ok, ["move", "sleep", "rest"].contains(&verb.as_str()), ok && crate::health::DEED_VERBS.contains(&verb.as_str()), ok && crate::health::WITH_OTHERS.contains(&verb.as_str()));
            self.trace.push(json!({"tick": tick, "who": id, "verb": verb, "model": model, "care": care, "variant": variant, "night_variant": self.world.characters.get(&id).map(|c| &c.mind.night_variant).filter(|v| !v.is_empty()), "prompt_chars": prompt.len(), "prompt": prompt, "reply": raw, "why": why, "failed": failed_reason}));
        }
        // Conversations run in parallel; each is a short exchange of lines.
        let world = &self.world;
        let content = self.content;
        let brain = self.brain;
        let results = par_map(&talks, self.parallel, |(a, b, about)| converse(world, content, brain, a, b, about));
        let tick = self.world.tick;
        for ((a, b, about), lines) in talks.iter().zip(results) {
            let (lines, turns, swayed) = lines?;
            let place = self.world.characters[a].place.clone();
            // Talk is private: only the two hear the words, the others see them talk.
            if !lines.is_empty() {
                let (an, bn) = (self.world.char_name(a), self.world.char_name(b));
                self.log.push(tick, "talk", Some(&place), &[], format!("{an} and {bn} talk quietly."));
                self.log.push(tick, "persuade", None, &[a, b], if swayed { format!("{an}'s words win {bn} over.") } else { format!("{bn} sees past {an}'s charm.") });
                actions::practice(tick, self.world.characters.get_mut(a).unwrap(), "performing", 0.5);
                if let Some((k, _)) = scent(&self.world.characters[a], self.content).filter(|(k, _)| rand::random::<f32>() < self.content.items[*k].wear) {
                    bag_take(&mut self.world.characters.get_mut(a).unwrap().inventory, k, 1);
                }
                crate::mood::spread(&mut self.world, self.content, a, b, &mut self.log);
                crate::mood::spread(&mut self.world, self.content, b, a, &mut self.log);
            }
            // A secret blurted is out; the next drink loosens the tongue again.
            for (who, _, l, ..) in &lines {
                let c = self.world.characters.get_mut(who).unwrap();
                c.blurt &= l.is_empty() || c.drunk == 0 || c.secret.is_empty();
            }
            self.hear(&lines, about);
            // What was told shows in the trace: a lab could not see whether anyone told anything.
            let transcript: Vec<String> = lines.iter().map(|(w, _, l, _, _, t)| format!("{}: {l}{}", self.world.char_name(w), t.as_ref().map_or(String::new(), |p| format!(" [tells of {}]", if p.starts_with('#') { p.clone() } else { self.world.place_name(p) })))).collect();
            self.trace.push(json!({"tick": tick, "talk": [a, b], "about": about, "transcript": transcript, "turns": turns}));
        }
        Ok(())
    }

    /// Each fight queued this hour is fought out: the one attacked answers and anyone else at
    /// hand may join either side, then the engine plays the rounds, asking each character once,
    /// below half health, whether to go on, run or yield. Oswin and Jaquki had no say (w1).
    fn fights(&mut self) -> anyhow::Result<()> {
        for a in std::mem::take(&mut self.world.ambushes) {
            self.fight(&a)?;
        }
        Ok(())
    }

    fn fight(&mut self, a: &Ambush) -> anyhow::Result<()> {
        let Some((mut fighters, opening)) = sides(&self.world, self.content, a) else { return Ok(()) };
        let (tick, content, brain) = (self.world.tick, self.content, self.brain);
        let world = &self.world;
        let ids: Vec<String> = fighters.iter().map(|f| f.id.clone()).collect();
        // Not those the gaol holds: a prisoner joined a fight at the gaol and fled out of it (Oct 29 2026).
        let awake = |c: &Character| c.alive && c.place == a.place && !c.asleep && c.gaoled <= world.tick && !actions::travelling(c) && !actions::senseless(c);
        let victim = fighters.iter().position(|f| f.id == a.victim && f.person && awake(&world.characters[&f.id]));
        // A company stands with the one it goes with, unasked.
        // So does a band in a fight with its foe: Iven's band of four stood at the Blackthorn while
        // each was asked alone whether to join (session 1713); a band's folk at hand join its side.
        let band_side = |c: &Character| -> Option<&combat::Fighter> {
            let b = world.band_of(&c.id)?;
            let foe = fighters.iter().find(|f| f.id == b.target)?;
            fighters.iter().find(|f| f.person && f.side != foe.side && (f.id == b.leader || b.members.contains(&f.id)))
        };
        let company: Vec<(String, usize, String)> = world.characters.values().filter(|c| awake(c) && !ids.contains(&c.id)).filter_map(|c| fighters.iter().find(|f| f.person && f.id == c.follows).or_else(|| band_side(c)).map(|f| (c.id.clone(), f.side, f.mercy.clone()))).collect();
        let asks: Vec<String> = victim.map(|_| a.victim.clone()).into_iter().chain(world.characters.values().filter(|c| awake(c) && !ids.contains(&c.id) && !company.iter().any(|k| k.0 == c.id)).map(|c| c.id.clone())).collect();
        let answers = par_map(&asks, self.parallel, |id| ask_fight(world, content, brain, a, &fighters, &opening, id));
        let (mut joined, mut first, mut words) = (vec![], String::new(), vec![]);
        for (id, side, mercy) in &company {
            let c = &world.characters[id];
            joined.push((*side, self.world.char_name(id)));
            fighters.push(Fighter { say: true, ..combat::person(c, content, *side, "steady", mercy) });
        }
        // Spells readied for the fight: the striker's, then any named in an answer.
        let mut casts: Vec<(String, String, String)> = vec![];
        if !a.spell.is_empty() {
            casts.push((a.attacker.clone(), a.spell.clone(), a.victim.clone()));
        }
        for (id, v) in asks.iter().zip(answers) {
            let v = v?;
            let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_lowercase();
            self.trace.push(json!({"tick": tick, "fight": a.victim, "at": a.place, "who": id, "reply": v}));
            let said: String = v.get("say").and_then(|x| x.as_str()).unwrap_or("").chars().take(200).collect();
            let c = &self.world.characters[id];
            let side = if *id == a.victim {
                first = s("answer");
                1
            } else {
                match s("join").as_str() {
                    "a" => 0,
                    "b" => 1,
                    _ => continue,
                }
            };
            if !s("cast").is_empty() && s("answer") != "flee" && s("answer") != "yield" {
                casts.push((id.clone(), s("cast"), s("at")));
            }
            let me = Fighter { say: true, ..combat::person(c, content, side, &s("stance"), &s("mercy")) };
            match fighters.iter().position(|f| f.id == *id) {
                Some(i) => fighters[i] = me,
                None => {
                    joined.push((side, self.world.char_name(id)));
                    fighters.push(me);
                }
            }
            if !said.is_empty() {
                self.log.push(tick, "say", Some(&a.place), &[id], format!("{}: \"{said}\"", c.name));
                words.push((id.clone(), said));
            }
        }
        let mut rng = rand::thread_rng();
        combat::hold_seats(&self.world, &mut fighters);
        crate::mood::steel(&self.world, content, &mut fighters);
        let mut fight = combat::Fight::new(fighters);
        fight.ground(&self.world, &a.place);
        for i in 0..fight.fighters.len() {
            let name = fight.fighters[i].name.clone();
            if joined.iter().any(|(_, n)| *n == name) {
                fight.mark(i, format!("{name} joins in"));
            }
            if let Some((_, said)) = words.iter().find(|(id, _)| *id == fight.fighters[i].id) {
                fight.mark(i, format!("{name}: \"{said}\""));
            }
        }
        cast_in_fight(&mut self.world, content, &mut fight, &casts, &a.place, &mut self.log);
        // Struck from hiding, the one attacked takes a blow before they can fight, run or yield.
        let at = |id: &str| fight.fighters.iter().position(|f| f.id == id);
        if let (true, Some(i), Some(t)) = (a.sneak > 0, at(&a.attacker), at(&a.victim)) {
            fight.surprise(i, t, a.sneak, a.sure, a.blade, &mut rng);
        }
        if let Some(i) = victim.filter(|i| fight.fighters[*i].out == combat::Out::Standing) {
            fight.bolas(&mut rng);
            fight.choose(i, &first, &mut rng);
        }
        while let Some(i) = fight.run(&mut rng) {
            let v = ask_turn(&self.world, brain, &fight, i, &opening)?;
            let answer = v.get("answer").and_then(|x| x.as_str()).unwrap_or("fight").to_lowercase();
            let said: String = v.get("say").and_then(|x| x.as_str()).unwrap_or("").chars().take(200).collect();
            if !said.is_empty() {
                let f = &fight.fighters[i];
                let text = format!("{}, hurt: \"{said}\"", f.name);
                self.log.push(tick, "say", Some(&a.place), &[&f.id], text.clone());
                fight.mark(i, text);
            }
            self.trace.push(json!({"tick": tick, "fight": a.victim, "at": a.place, "who": fight.fighters[i].id, "turn": v}));
            fight.choose(i, &answer, &mut rng);
        }
        // One clause a side: "(Björn and Corvin stand with Raivo)"; a clause each named everyone's side
        // again ("Björn stands with Raivo; Corvin stands with Raivo; ...").
        let sided: Vec<String> = [0, 1].iter().filter_map(|&side| {
            let names: Vec<&str> = joined.iter().filter(|(s, _)| *s == side).map(|(_, n)| n.as_str()).collect();
            let lead = fight.fighters.iter().find(|f| f.side == side && !names.contains(&f.name.as_str()))?;
            let many = fight.fighters.iter().filter(|f| f.side == side && !f.person).count();
            let lead = if lead.person { lead.name.clone() } else if many > 1 { format!("the {}", crate::combat::many(&lead.name)) } else { format!("the {}", lead.name) };
            let who = match names.as_slice() {
                [] => return None,
                [one] => format!("{one} stands"),
                [rest @ .., last] => format!("{} and {last} stand", rest.join(", ")),
            };
            Some(format!("{who} with {lead}"))
        }).collect();
        let opening = if sided.is_empty() { opening } else { format!("{opening} ({})", sided.join("; ")) };
        combat::settle(&mut self.world, content, &fight, &a.place, &opening, &mut self.log);
        self.gaol_after(&fight, a);
        Ok(())
    }

    /// After a fight: an attacker beaten at a gaol by one who is no enemy is held by its people,
    /// and an attacker who chose to capture takes the fallen captive: into their people's gaol
    /// if it stands here, else bound to lead to one (not one capture in w1 while it needed a gaol here).
    fn gaol_after(&mut self, fight: &combat::Fight, a: &Ambush) {
        let gaol = actions::gaol_at(&self.world, self.content, &a.place).map(|(b, d)| (b.faction.clone().unwrap_or_default(), d.assault, d.captive));
        let win = fight.winner();
        let fallen = |f: &combat::Fighter| f.person && win.is_some_and(|s| s != f.side) && matches!(f.out, combat::Out::Down | combat::Out::Yielded);
        let Some(attacker) = self.world.characters.get(&a.attacker).filter(|c| c.alive).cloned() else { return };
        let side = fight.fighters.iter().find(|f| f.id == a.attacker).map(|f| f.side);
        // Only one still standing takes captives: the fallen were bound to a senseless attacker when a joiner won (Oct 29 2026).
        let standing = fight.fighters.iter().any(|f| f.id == a.attacker && f.out == combat::Out::Standing);
        if a.mercy == "capture" && win == side && standing {
            let tick = self.world.tick;
            for f in fight.fighters.iter().filter(|f| fallen(f)) {
                if !self.world.characters.get(&f.id).is_some_and(|c| c.alive) {
                    continue;
                }
                let held = match &gaol {
                    Some((keeper, _, captive)) if *keeper == attacker.faction => actions::hold(&mut self.world, self.content, &f.id, *captive, &mut self.log).replacen(", and is put", ", putting them", 1),
                    _ => {
                        let x = self.world.characters.get_mut(&f.id).unwrap();
                        (x.fettered, x.theft_worth) = (Some((tick + actions::CAPTIVE_HOURS, attacker.id.clone())), 0);
                        format!(" and binds them: they go where {} leads until {}, unless freed", attacker.name, clock(tick + actions::CAPTIVE_HOURS))
                    }
                };
                self.log.push(tick, "capture", Some(&a.place), &[&a.attacker, &f.id], format!("{} takes {} captive{held}.", attacker.name, f.name));
            }
        } else if let Some((_, assault, _)) = gaol.filter(|_| fight.fighters.iter().any(|f| f.id == a.attacker && fallen(f))) {
            let victim = self.world.characters.get(&a.victim).map(|v| v.faction.clone());
            if victim.is_some_and(|v| !self.world.is_hostile(&attacker.faction, &v)) {
                let held = actions::hold(&mut self.world, self.content, &a.attacker, assault, &mut self.log);
                self.log.push(self.world.tick, "capture", Some(&a.place), &[&a.attacker], format!("{} struck one who was no enemy and lost{held}.", attacker.name));
            }
        }
    }

    /// Every offer is answered at once: yes, no, or one counter-offer that
    /// the offerer then takes or leaves. In wild session 55, 40 of 43 waiting
    /// offers expired unanswered.
    fn handshakes(&mut self) -> anyhow::Result<()> {
        let mut offers = std::mem::take(&mut self.world.offers);
        // Someone killed later in the same hour answers nothing.
        offers.retain(|o| self.world.characters[&o.to].alive);
        let (world, content, brain) = (&self.world, self.content, self.brain);
        let answers = par_map(&offers, self.parallel, |o| answer(world, content, brain, o, None)).into_iter().collect::<anyhow::Result<Vec<_>>>()?;
        let counters: Vec<(Offer, String)> = offers
            .iter()
            .zip(&answers)
            .filter_map(|(o, (_, line, terms))| terms.clone().map(|(give, want)| (Offer { from: o.to.clone(), to: o.from.clone(), give, want, pay_later_hours: 0, bird: o.bird, loan: false, bribe: false }, line.clone())))
            .collect();
        let replies = par_map(&counters, self.parallel, |(k, line)| answer(world, content, brain, k, Some(line))).into_iter().collect::<anyhow::Result<Vec<_>>>()?;
        let tick = self.world.tick;
        let rounds = offers.into_iter().zip(answers).map(|(o, a)| (o, a, false)).chain(counters.into_iter().zip(replies).map(|((k, _), a)| (k, a, true)));
        for (o, (yes, line, terms), counter) in rounds {
            let (to, from) = (self.world.char_name(&o.to), self.world.char_name(&o.from));
            if !line.is_empty() {
                self.log.push(tick, "say", None, &[&o.to, &o.from], format!("{to} to {from}: \"{line}\""));
            }
            // A sealed offer's answer comes back by bird, unheard.
            let at = self.world.characters[&o.from].place.clone();
            let place = (!o.bird && !o.bribe).then_some(at.as_str());
            let what = if counter { "counter-offer" } else { "offer" };
            if yes {
                let (content, log) = (self.content, &mut self.log);
                let settled = actions::home_purse(&mut self.world, &o.from, |w| actions::home_purse(w, &o.to, |w| actions::settle(w, content, &o, log)));
                if let Err(e) = settled {
                    self.log.push(tick, "decline", place, &[&o.to, &o.from], format!("{to} takes {from}'s {what}, but it falls through: {e}."));
                }
            } else if terms.is_none() {
                let (what, data) = if o.bribe { ("bribe", serde_json::json!({"bribe": true})) } else { (what, Value::Null) };
                self.log.push_data(tick, "decline", place, &[&o.to, &o.from], format!("{to} turns down {from}'s {what}."), data);
                let m = &mut self.world.characters.get_mut(&o.from).unwrap().mind;
                m.turned_down.retain(|_, t| tick < *t + actions::REFUSED_HOURS);
                m.turned_down.insert(o.to.clone(), tick);
            }
        }
        Ok(())
    }

    /// The weekly council: members at home speak and vote on the waiting
    /// motions; with none waiting it does not meet. Proposers speak first; the
    /// rest answer together, having heard them. The meeting is not one of the day's conversations.
    fn council(&mut self) -> anyhow::Result<()> {
        let fids: Vec<String> = self.world.factions.iter().filter(|(_, f)| f.governance != "despot" && !f.proposals.is_empty() && actions::council_now(&self.world)).map(|(k, _)| k.clone()).collect();
        for fid in fids {
            // Folded into another people at an earlier meeting this hour.
            if !self.world.factions.contains_key(&fid) {
                continue;
            }
            let (home, props) = (self.world.factions[&fid].home.clone(), self.world.factions[&fid].proposals.clone());
            let members = self.world.characters.values().filter(|c| c.alive && c.faction == fid).count();
            let present: Vec<String> = self.world.characters.values().filter(|c| c.alive && c.faction == fid && c.place == home && !c.asleep && !actions::travelling(c)).map(|c| c.id.clone()).collect();
            // Who is away votes the night before: the council met 6 times in sessions 400-480, as
            // two members seldom stood awake at home at 20:00 on the 7th day.
            let away: std::collections::BTreeSet<&String> = props.iter().flat_map(|p| p.ballots.keys().chain([&p.by])).filter(|id| !present.contains(id) && self.world.characters.get(*id).is_some_and(|c| c.alive && c.faction == fid)).collect();
            if present.len() + away.len() < 2.min(members) {
                continue;
            }
            let (first, rest): (Vec<String>, Vec<String>) = present.clone().into_iter().partition(|id| props.iter().any(|p| &p.by == id));
            let mut said: Vec<(String, Value)> = vec![];
            for id in &first {
                let heard = heard_lines(&self.world, &said);
                let c = &self.world.characters[id];
                if let Some(v) = optional_reply(self.brain.say(c, view::COUNCIL_SYSTEM, &view::council_prompt(&self.world, self.content, c, &props, &heard)))? {
                    said.push((id.clone(), v));
                }
            }
            let heard = heard_lines(&self.world, &said);
            let (world, content, brain) = (&self.world, self.content, self.brain);
            let replies = par_map(&rest, self.parallel, |id| brain.say(&world.characters[id], view::COUNCIL_SYSTEM, &view::council_prompt(world, content, &world.characters[id], &props, &heard)));
            self.check_brain(&replies)?;
            said.extend(rest.into_iter().zip(replies).filter_map(|(id, r)| r.ok().map(|v| (id, v))));
            let tick = self.world.tick;
            let mut votes: std::collections::BTreeMap<u64, (u32, u32)> = props.iter().map(|p| (p.id, (0, 0))).collect();
            for (id, v) in &said {
                if let Some(line) = v.get("say").and_then(|x| x.as_str()).filter(|l| !l.is_empty()) {
                    let line: String = line.chars().take(300).collect();
                    self.log.push(tick, "say", Some(&home), &[id], format!("{} at the council: \"{line}\"", self.world.char_name(id)));
                }
                for p in &props {
                    let vote = v.get("votes").and_then(|vs| vs.get(p.id.to_string()).or_else(|| vs.get(format!("#{}", p.id))));
                    let yes = match vote {
                        Some(Value::Bool(b)) => Some(*b),
                        Some(Value::String(x)) => Some(x.to_lowercase().starts_with('y')).filter(|_| !x.is_empty()),
                        _ => None,
                    }
                    .or((p.by == *id).then_some(true));
                    let tally = votes.get_mut(&p.id).unwrap();
                    match yes {
                        Some(true) => tally.0 += 1,
                        Some(false) => tally.1 += 1,
                        None => {}
                    }
                }
            }
            // Only living members' ballots count: a dead member's passed a law 2-1 over a living
            // 1-1 (review of Oct 23).
            let member = |w: &World, who: &String| w.characters.get(who).is_some_and(|c| c.alive && c.faction == fid);
            for p in &props {
                let tally = votes.get_mut(&p.id).unwrap();
                for (_, yes) in p.ballots.iter().filter(|(who, _)| !present.contains(who) && member(&self.world, who)) {
                    if *yes { tally.0 += 1 } else { tally.1 += 1 }
                }
                if !present.contains(&p.by) && !p.ballots.contains_key(&p.by) && member(&self.world, &p.by) {
                    tally.0 += 1;
                }
            }
            self.trace.push(json!({"tick": tick, "council": fid, "said": said}));
            actions::settle_motions(&mut self.world, self.content, &fid, &votes, &mut self.log);
        }
        Ok(())
    }

    /// One lying down to sleep half a day or more after their last night's reflection reflects
    /// now, each at their own hour: what happened this hour belongs to the day just ended.
    fn dreams(&mut self, first_event: usize) -> anyhow::Result<usize> {
        let tick = self.world.tick;
        let ids: Vec<String> = self.world.characters.values().filter(|c| c.alive && c.asleep && tick >= c.reflected + DREAM_GAP && !self.dreaming.contains_key(&c.id)).map(|c| c.id.clone()).collect();
        if ids.is_empty() {
            return Ok(first_event);
        }
        self.witness(first_event);
        let first = self.log.events.len();
        let Some(out) = self.dreams_out.clone() else {
            for id in &ids {
                self.world.characters.get_mut(id).unwrap().reflected = tick;
            }
            self.reflect(&ids, false)?;
            return Ok(first);
        };
        for id in ids {
            let (vs, arm) = view::prompt_arm(&self.world, self.content, &self.world.characters[&id], true);
            let (system, prompt) = view::with_variants(&vs, view::NIGHT_SYSTEM, view::night_prompt(&self.world, self.content, &self.world.characters[&id], false));
            // The day after is judged by the night that planned it.
            self.world.characters.get_mut(&id).unwrap().mind.night_variant = arm.unwrap_or_default();
            let c = &self.world.characters[&id];
            self.dreaming.insert(id.clone(), (tick, c.mind.today.back().cloned(), c.whisper.as_ref().map(|w| w.tick)));
            out.send((id, c.clone(), system, prompt))?;
        }
        Ok(first)
    }

    /// Take in the dreams that came back, waiting for those of `wait`.
    fn wake(&mut self, wait: &[String]) -> anyhow::Result<()> {
        let Some(back) = self.dreams_in.as_ref() else { return Ok(()) };
        let mut came = vec![];
        loop {
            let reply = if wait.iter().any(|id| self.dreaming.contains_key(id) && !came.iter().any(|(c, ..): &(String, String, _)| c == id)) { back.recv().ok() } else { back.try_recv().ok() };
            let Some(r) = reply else { break };
            came.push(r);
        }
        let tick = self.world.tick;
        for (id, prompt, reply) in came {
            let (since, last, heard) = self.dreaming.remove(&id).unwrap();
            // One overloaded night is sent again while they sleep; the session stops only when no
            // night has come back for 12 ticks. One night each ended sessions 2576-2579 at ticks 17,
            // 71, 6 and 1 (OpenAI "server_is_overloaded"), the days all played on the local model.
            match &reply {
                Err(e) if crate::brain::service_down(e) => {
                    if tick >= *self.nights_down.get_or_insert(tick) + 12 {
                        return Err(crate::brain::ServiceDown(e.to_string()).into());
                    }
                    eprintln!("night lost for {id}, sent again: {e}");
                    continue;
                }
                Ok(_) => self.nights_down = None,
                Err(_) => {}
            }
            let Some(c) = self.world.characters.get_mut(&id) else { continue };
            c.reflected = since;
            let variant = Some(c.mind.night_variant.clone()).filter(|v| !v.is_empty());
            match reply {
                Ok(mut v) => {
                    aside(&self.dir, tick, &id, &mut v);
                    // The day the dream was told of is done; what came after waits for the next.
                    if let Some(i) = c.mind.today.iter().rposition(|l| Some(l) == last.as_ref()) {
                        c.mind.today.drain(..=i);
                    }
                    // A whisper that came while they dreamt is not the one the dream answered: Beard's
                    // reply about Jaquki closed the voice's new word on Nick, unread (tick 146765).
                    if c.whisper.as_ref().map(|w| w.tick) != heard {
                        if let Some(o) = v.as_object_mut() {
                            for k in ["whisper", "whisper_step", "whisper_done"] {
                                o.remove(k);
                            }
                        }
                    }
                    if c.alive {
                        let vowed = c.vowed;
                        apply_reflection(&mut self.world, self.content, &id, &v);
                        self.idea(tick, &id, &v);
                        // The question is weighed at the hour the night was told it may ask, not when the
                        // dream comes back: a first question's one day had often passed by then (the bug hunt, Nov 20 2026).
                        if let Some(q) = v.get("ask_voice").and_then(|q| q.as_str()) {
                            ask_voice(&mut self.world, &mut self.log, &id, q, "night", since);
                        }
                        tell_voice(&mut self.world, &mut self.log, &id, &v);
                        actions::night_aim(&mut self.world, self.content, &id, &v, &mut self.log);
                        actions::forgive(&mut self.world, &id, &v, &mut self.log);
                        believe(&mut self.world, self.content, &mut self.log, &id, &v);
                        self.vow(tick, &id, vowed);
                    }
                    self.trace.push(json!({"tick": tick, "night": id, "variant": variant, "prompt": prompt, "reply": v}));
                }
                Err(e) => {
                    // A failed reflection keeps the day for the next night instead of losing it.
                    eprintln!("reflection failed for {id}: {e}");
                    self.trace.push(json!({"tick": tick, "night": id, "error": e.to_string()}));
                }
            }
        }
        Ok(())
    }

    /// An idea had at night goes to the makers like one tinkered with by day (Logos reads both):
    /// by day it cost a turn, and only 15 came in a hundred sessions.
    fn idea(&mut self, tick: u64, id: &str, v: &Value) {
        let Some(text) = v.get("invent").and_then(|t| t.as_str()).map(str::trim).filter(|t| !t.is_empty()) else { return };
        let text: String = text.chars().take(400).collect();
        if crate::actions::known_recipe(&self.content, &text).is_some() {
            return;
        }
        let c = &self.world.characters[id];
        let (line, place) = (format!("{} tinkers with an idea: \"{text}\"", c.name), c.place.clone());
        self.log.push(tick, "invent", Some(&place), &[id], line);
    }

    /// A vow made tonight is told (`vowed`: whether they had one before). Only the morning's
    /// reflect told it, so 3 vows were heard of against 89 kept (the bug hunt, Nov 20 2026).
    fn vow(&mut self, tick: u64, id: &str, vowed: bool) {
        let c = &self.world.characters[id];
        if c.vowed && !vowed {
            let text = format!("{} vows to master their {}.", c.name, actions::flaw_of(self.content, c).map_or("", |f| f.name.as_str()));
            let place = c.place.clone();
            self.log.push(tick, "flaw", Some(&place), &[id], text);
        }
    }

    fn reflect(&mut self, ids: &[String], morning: bool) -> anyhow::Result<()> {
        let tick = self.world.tick;
        let world = &self.world;
        let content = self.content;
        let brain = self.brain;
        let prompts: Vec<(String, String, String, String)> = ids.iter().map(|id| {
            let (vs, arm) = view::prompt_arm(world, content, &world.characters[id], true);
            let (system, prompt) = view::with_variants(&vs, view::NIGHT_SYSTEM, view::night_prompt(world, content, &world.characters[id], morning));
            (id.clone(), prompt, system, arm.unwrap_or_default())
        }).collect();
        let replies = par_map(&prompts, self.parallel, |(id, p, system, _)| dream(brain, &world.characters[id], system, p.clone()));
        let (prompts, replies): (Vec<(String, String, String)>, Vec<_>) = prompts.into_iter().zip(replies).map(|((id, _, _, v), (p, r))| ((id, p, v), r)).unzip();
        self.check_brain(&replies)?;
        for ((id, prompt, variant), reply) in prompts.into_iter().zip(replies) {
            let ok = reply.is_ok();
            // The day after is judged by the night that planned it.
            self.world.characters.get_mut(&id).unwrap().mind.night_variant = variant.clone();
            match reply {
                Ok(mut v) => {
                    aside(&self.dir, tick, &id, &mut v);
                    let vowed = self.world.characters[&id].vowed;
                    apply_reflection(&mut self.world, self.content, &id, &v);
                    self.idea(tick, &id, &v);
                    if let Some(q) = v.get("ask_voice").and_then(|q| q.as_str()) {
                        ask_voice(&mut self.world, &mut self.log, &id, q, "night", tick);
                    }
                    tell_voice(&mut self.world, &mut self.log, &id, &v);
                    actions::night_aim(&mut self.world, self.content, &id, &v, &mut self.log);
                    actions::forgive(&mut self.world, &id, &v, &mut self.log);
                    believe(&mut self.world, self.content, &mut self.log, &id, &v);
                    self.vow(tick, &id, vowed);
                    self.trace.push(json!({"tick": tick, "night": id, "variant": (!variant.is_empty()).then_some(&variant), "prompt": prompt, "reply": v}));
                }
                Err(e) => {
                    eprintln!("reflection failed for {id}: {e}");
                    self.trace.push(json!({"tick": tick, "night": id, "error": e.to_string()}));
                }
            }
            // A failed reflection keeps the day for the next night instead of losing it.
            if let Some(c) = self.world.characters.get_mut(&id).filter(|_| ok && !morning) {
                c.mind.today.clear();
            }
        }
        Ok(())
    }

    fn flush_trace(&mut self) -> anyhow::Result<()> {
        if self.trace.is_empty() {
            return Ok(());
        }
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(self.dir.join(format!("decisions-{}.jsonl", self.world.session)))?;
        for t in self.trace.drain(..) {
            serde_json::to_writer(&mut f, &t)?;
            f.write_all(b"\n")?;
        }
        Ok(())
    }
}

/// A malformed reply may use the existing fallback; a service failure pauses play.
fn optional_reply<T>(reply: anyhow::Result<T>) -> anyhow::Result<Option<T>> {
    match reply {
        Ok(v) => Ok(Some(v)),
        Err(e) if crate::brain::service_down(&e) => Err(e),
        Err(_) => Ok(None),
    }
}

/// A storm on a dawn, by its season's chance, over a place with buildings and those a road
/// from it: plank and wood give where stone stands, a cheap flimsy building battered to nothing
/// blows down to rubble anyone may pick over, and fields and hives lose half their standing
/// crop. The treasury's keep makes good only a day's wear: builders mend the rest (the
/// Brotherhood of Thieves' proposal, Nov 12 2026: more bad weather, low buildings break down).
fn storm(world: &mut World, content: &Content, log: &mut Log) {
    let w = world.weather.clone();
    let Some(s) = w.storms.get(season(world.tick) as usize) else { return };
    let mut rng = rand::thread_rng();
    let built: Vec<String> = world.places.iter().filter(|(_, p)| !p.buildings.is_empty()).map(|(id, _)| id.clone()).collect();
    let Some(eye) = built.choose(&mut rng).cloned().filter(|_| rand::Rng::gen_bool(&mut rng, s.chance.clamp(0.0, 1.0))) else { return };
    let mut over = vec![eye.clone()];
    over.extend(world.roads_from(&eye));
    // Each people's battered buildings and those blown down.
    let mut hit: std::collections::BTreeMap<String, (u32, Vec<String>)> = Default::default();
    let mut rung = vec![];
    for pid in &over {
        let Some(p) = world.places.get_mut(pid) else { continue };
        let warded = p.buildings.iter().any(|b| b.condition > 50.0 && content.buildings.get(&b.kind).is_some_and(|d| d.storm_ward));
        if warded {
            rung.push(p.name.clone());
        }
        let ward = if warded { 0.5 } else { 1.0 };
        for r in p.resources.iter_mut().filter(|r| !r.found && w.flattens.contains(&r.def.skill)) {
            r.def.stock = (r.def.stock / 2.0).floor();
        }
        let mut down = vec![];
        for b in &mut p.buildings {
            let Some(d) = content.buildings.get(&b.kind) else { continue };
            let stone: u32 = d.cost.iter().filter(|(k, _)| w.sturdy.contains(k)).map(|(_, v)| v).sum();
            let flimsy = stone * 2 < d.cost.values().sum::<u32>();
            // A building kept above half takes a quarter: every one took the full 40, so a sound tide
            // register blew down 18 days after it was built (tick 144672) and 86 of 298 stood at 0.
            let sound = if b.condition > 50.0 { 0.25 } else { 1.0 };
            b.condition = (b.condition - ward * sound * if flimsy { w.harm } else { w.harm / 3.0 }).max(0.0);
            let Some(f) = b.faction.clone() else { continue };
            hit.entry(f.clone()).or_default().0 += 1;
            // What holds minions, beasts, goods, captives or plots stands on, battered; so does a home
            // with goods in it: a cloudburst blew down a League house and its 673 coins went to the
            // first passer-by, its owner never told (chat note 309.2, tick 141504).
            // So does a path's hall or what its rank opened: the Library's wax-house (land 30) blew down
            // some 45 days after each of its two raisings, and thieves' guilds some 20 times (sessions 1990-2125).
            let kept = actions::lasting(content, b) || d.defense != 0 || d.plots > 0 || d.minion_capacity > 0 || d.pens > 0 || d.anchor || d.hides || d.gaol > 0 || d.storage > 0 || !b.stash.is_empty()
                || d.path_rank > 0 || content.paths.values().any(|p| p.hall == b.kind);
            if flimsy && b.condition <= 0.0 && d.work <= w.blows_down && !kept && !warded {
                down.push((b.id, f));
            }
        }
        for (id, f) in down {
            let kind = world.places[pid].buildings.iter().find(|b| b.id == id).map(|b| content.building_name(&b.kind)).unwrap_or_default();
            actions::tear_down(world, content, pid, id, true);
            hit.entry(f).or_default().1.push(format!("{kind} at {}", world.place_name(pid)));
        }
    }
    let places: Vec<String> = over.iter().map(|p| world.place_name(p)).collect();
    for (fid, (n, down)) in hit {
        let down = if down.is_empty() { String::new() } else { format!(" Blown down to rubble anyone may pick over: {}.", down.join(", ")) };
        let a = if s.name.starts_with(['a', 'e', 'i', 'o', 'u']) { "An" } else { "A" };
        // Storms come with daily() at midnight, not dawn; and "A autumn gale" (the bug hunt, Nov 20 2026).
        let bell = if rung.is_empty() { String::new() } else { format!(" A surge bell rang in time at {}: half the harm there.", rung.join(", ")) };
        let text = format!("{a} {} sweeps over {} in the night: {n} of {}'s buildings there are battered, plank and wood worst, stone least; a builder mends them (repair), as the treasury's keep does not.{down}{bell} Fields, hives and herbs there lose half their standing crop.", s.name, places.join(", "), world.people_name(&fid));
        log.push_data(world.tick, "world_event", Some(&eye), &[], text, json!({"news_for": fid}));
    }
}

/// A fire breaks out at a people's home (by chance in the small hours, or set by Logos): it burns
/// `hours` unless `hands` hours of dousing put it out first (actions `douse`). Every people hears
/// of it and chooses: lend hands and be thanked, steal in the smoke, or stay away (wake 1475,
/// after wake 1472's fire that never went live; the user's roadmap: emergency work).
pub fn kindle(world: &mut World, fid: &str, home: &str, log: &mut Log) {
    let f = world.weather.fire.clone();
    world.fires.push(crate::state::Blaze { place: home.into(), faction: fid.into(), until: world.tick + f.hours, ..Default::default() });
    for c in world.characters.values_mut().filter(|c| c.place == home) {
        c.stirred = true;
    }
    let (name, at) = (world.people_name(fid), world.place_name(home));
    let text = format!("Fire at {at}! Flames run over {name}'s roofs and store: each hour its buildings char and the store's wood, plank, grain and cloth go up in smoke, until {} hours of hands douse it there (2 water carried make an hour count twice); else it burns {} hours.", f.hands, f.hours);
    log.push_data(world.tick, "world_event", Some(home), &[], text, json!({"news_for": fid}));
    for o in world.factions.keys().filter(|o| *o != fid && world.markets.contains_key(&world.factions[*o].home)) {
        let text = format!("Smoke over {at}: {name}'s home is burning. Hands that douse it there are remembered by {name}; in the smoke a thief is seen half as often.");
        log.push_data(world.tick, "world_event", None, &[], text, json!({"news_for": o}));
    }
}

/// An hour of each fire: its people's buildings there char (stone a third as much) and a share of
/// each burnable in their store goes up; past its hours it burns itself out.
fn burn(world: &mut World, content: &Content, log: &mut Log) {
    let (f, sturdy) = (world.weather.fire.clone(), world.weather.sturdy.clone());
    let mut fires = std::mem::take(&mut world.fires);
    fires.retain_mut(|b| {
        if world.tick >= b.until {
            let lost = if b.lost.is_empty() { "nothing of the store".to_string() } else { content.bag_text(&b.lost) };
            let text = format!("The fire at {} burns itself out after {} hours, unquenched; it took {lost}.", world.place_name(&b.place), f.hours);
            log.push_data(world.tick, "world_event", Some(&b.place), &[], text, json!({"news_for": b.faction}));
            return false;
        }
        if let Some(p) = world.places.get_mut(&b.place) {
            for x in p.buildings.iter_mut().filter(|x| x.faction.as_deref() == Some(b.faction.as_str())) {
                let Some(d) = content.buildings.get(&x.kind) else { continue };
                let stone: u32 = d.cost.iter().filter(|(k, _)| sturdy.contains(k)).map(|(_, v)| v).sum();
                x.condition = (x.condition - if stone * 2 < d.cost.values().sum::<u32>() { f.harm } else { f.harm / 3.0 }).max(0.0);
            }
        }
        if let Some(fa) = world.factions.get_mut(&b.faction) {
            for k in &f.burns {
                let Some(n) = fa.stockpile.get_mut(k) else { continue };
                let gone = ((*n as f32 * f.share).ceil() as u32).min(*n);
                *n -= gone;
                if gone > 0 {
                    *b.lost.entry(k.clone()).or_default() += gone;
                }
            }
            fa.stockpile.retain(|_, n| *n > 0);
        }
        true
    });
    world.fires = fires;
}

fn heard_lines(world: &World, said: &[(String, Value)]) -> Vec<String> {
    said.iter().filter_map(|(id, v)| v.get("say").and_then(|x| x.as_str()).map(|l| format!("{}: {l}", world.char_name(id)))).collect()
}

/// What a line of talk binds: a deal put forward, taken (true), a place asked in an oath or a
/// meeting of one's own, or a hand asked in marriage. One way to bind for everything: an oath and
/// a meeting were each their own, and of 300 bargains struck in words in w1 sessions 1287-1296
/// ("Agreed, 90 coins for six ingots"), 193 were followed by nothing between the two in two days.
#[derive(Clone, Debug)]
enum Vow {
    /// Goods and coins each hands the other within `within` hours (held as debts, `give` from the
    /// one who puts it forward), a meeting (place, what for, where on together) and an oath's
    /// name and words: any of them.
    Deal { give: Bag, get: Bag, within: u64, meet: Option<(String, String, String)>, oath: Option<(String, String)> },
    /// A place in the other's oath or meeting by its id.
    Join(u64),
    /// Asks for the other's hand; true: in secret, known only to the two peoples.
    Wed(bool),
    Accept,
}

impl Vow {
    fn meet_only(&self) -> bool {
        matches!(self, Vow::Deal { give, get, meet: Some(_), oath: None, .. } if give.is_empty() && get.is_empty())
    }

    /// The same goods the other way round: what one gives is what the other asked, and back.
    fn mirrors(&self, content: &Content, other: &Vow) -> bool {
        let n = |b: &Bag| actions::norm_bag(content, b).into_iter().filter(|(_, n)| *n > 0).collect::<Bag>();
        match (self, other) {
            (Vow::Deal { give, get, .. }, Vow::Deal { give: g2, get: r2, .. }) => (!give.is_empty() || !get.is_empty()) && n(give) == n(r2) && n(get) == n(g2),
            _ => false,
        }
    }
}

/// A line's vow in a talk: put one forward, or take what the other put forward.
fn take_vow<'a>(world: &mut World, content: &Content, log: &mut Log, put: &mut Option<(&'a String, &'a Vow)>, who: &'a String, other: &str, about: &str, vow: Option<&'a Vow>) {
    match vow {
        Some(Vow::Accept) => match put.take().filter(|(by, _)| *by != who) {
            Some((by, what)) => strike(world, content, log, who, by, what),
            // "Aye, one short paired drill now" between two already together made no meeting: 25 of
            // 72 agreed in sessions 1195-1204. Taken with nothing put forward, it is company here, now.
            None => strike(world, content, log, who, other, &Vow::Deal { give: Bag::new(), get: Bag::new(), within: 0, meet: Some((String::new(), about.chars().take(120).collect(), String::new())), oath: None }),
        },
        // Ilyra answered Seraphine's "wed" with "wed" and "I take you as my spouse" four
        // times, each a new asking, and they were never wed (session 907): asked back, it is a yes.
        Some(Vow::Wed(_)) if put.is_some_and(|(by, w)| by != who && matches!(w, Vow::Wed(_))) => {
            let (by, what) = put.take().unwrap();
            strike(world, content, log, who, by, what);
        }
        // Jaquki answered Archeon's meeting with her own, "Agreed: after tomorrow's farming, two hours
        // of blades", and Seraphine and Iven traded three: none was a meeting (lab meet, Nov 5 2026; 17
        // put forward, 1 agreed). A meeting put back to one who put one forward is a yes, on its words.
        Some(o) if o.meet_only() && put.is_some_and(|(by, w)| by != who && w.meet_only()) => {
            let (by, _) = put.take().unwrap();
            strike(world, content, log, who, by, o);
        }
        // Will put four loaves for 24 coins to Bob, Bob put the same back from his side, and so on
        // twice: no deal (session 1302, 3 of 17 goods deals). The same goods put back is a yes.
        Some(o) if put.is_some_and(|(by, w)| by != who && o.mirrors(content, w)) => {
            let (by, what) = put.take().unwrap();
            strike(world, content, log, who, by, what);
        }
        Some(o) => *put = Some((who, o)),
        None => {}
    }
}

/// What one tells by number ("#2"): the second thing one found out or was told.
fn told_intel<'a>(world: &'a World, who: &str, t: &str) -> Option<&'a Intel> {
    let n: usize = t.trim().strip_prefix('#')?.trim().parse().ok()?;
    world.characters.get(who)?.intel.get(n.checked_sub(1)?)
}

/// Who speaks, to whom, the words, what they hand over, an oath, and a place (or "#N", a thing found out) they tell of.
type Line = (String, String, String, Option<Bag>, Option<Vow>, Option<String>);

fn vow(v: &Value) -> Option<Vow> {
    match v.get("wed") {
        Some(Value::Bool(true)) => return Some(Vow::Wed(false)),
        Some(Value::String(x)) if x.trim().eq_ignore_ascii_case("secret") => return Some(Vow::Wed(true)),
        _ => {}
    }
    // A meeting asked as it was before deals, "meet" on its own: Luna wrote it in 3 of 30 talk
    // turns replayed with deals, the local model in 5 of 80 (Nov 8 2026).
    let alone = v.get("meet").filter(|_| v.get("deal").is_none()).map(|m| if m.as_bool() == Some(true) { json!(true) } else { json!({"meet": m}) });
    let d = alone.as_ref().or(v.get("deal"))?;
    if d.as_bool() == Some(true) {
        return Some(Vow::Accept);
    }
    let id = |x: &Value| x.as_u64().or_else(|| x.as_str()?.trim().trim_start_matches('#').parse().ok());
    if let Some(id) = d.get("join").and_then(id) {
        return Some(Vow::Join(id));
    }
    let text = |x: Option<&Value>, n: usize| x.and_then(|x| x.as_str()).unwrap_or("").trim().chars().take(n).collect::<String>();
    let bag = |k: &str| d.get(k).and_then(|g| serde_json::from_value::<Bag>(g.clone()).ok()).unwrap_or_default();
    let meet = d.get("meet").filter(|m| m.is_object()).map(|m| (text(m.get("place"), 80), text(m.get("for"), 120), text(m.get("then"), 80)));
    let oath = d.get("oath").map(|o| (text(o.get("name"), 40), text(o.get("terms").or(Some(o)), 300))).filter(|(_, t)| !t.is_empty())
        .map(|(n, t)| (if n.is_empty() { "an oath".to_string() } else { n }, t));
    let (give, get) = (bag("i_give"), bag("you_give"));
    // "Paid now" was written within 0 or 1, and nine debts broke the hour after (sessions 1304-1307):
    // one's next turns may be elsewhere, so a deal gives at least 6 hours.
    let within = d.get("within").and_then(|w| w.as_u64()).unwrap_or(24).clamp(6, 14 * 24);
    (!give.is_empty() || !get.is_empty() || meet.is_some() || oath.is_some()).then_some(Vow::Deal { give, get, within, meet, oath })
}

/// A deal as both hear it: `by` put it forward to `to`.
fn deal_text(world: &World, content: &Content, by: &str, to: &str, what: &Vow) -> String {
    match what {
        Vow::Deal { give, get, within, meet, oath } => {
            let (bn, tn) = (world.char_name(by), world.char_name(to));
            let mut parts = vec![];
            if !give.is_empty() {
                parts.push(format!("{bn} gives {tn} {}", actions::bag_text_coins(content, give)));
            }
            if !get.is_empty() {
                parts.push(format!("{tn} gives {bn} {}", actions::bag_text_coins(content, get)));
            }
            if !give.is_empty() || !get.is_empty() {
                parts.push(format!("within {within}h"));
            }
            if let Some((place, what, then)) = meet {
                let at = if place.is_empty() || place.eq_ignore_ascii_case("here") { "here, now".to_string() } else { format!("at {}", world.place_name(&actions::find_place(world, place))) };
                let on = if then.is_empty() { String::new() } else { format!(", then on together to {}", world.place_name(&actions::find_place(world, then))) };
                parts.push(format!("meet {at}: {what}{on}"));
            }
            if let Some((name, terms)) = oath {
                parts.push(format!("swear the oath \"{name}\": {terms}"));
            }
            parts.join("; ")
        }
        _ => String::new(),
    }
}

/// The lines spoken, and each turn's prompt and reply for the trace (a local day model is trained on them).
/// A persuasion roll as a talk opens (the Crimson Pact asked for persuasion and charisma, session 617):
/// the opener's charisma (performing) against the other's wits (investigation), with the trust the
/// other holds in them; a loosened tongue is easily swayed. Each is told how it fell; the words stay theirs.
fn persuade(world: &World, content: &Content, a: &str, b: &str) -> (bool, [String; 2]) {
    let (c, o) = (&world.characters[a], &world.characters[b]);
    let flaw = actions::flaw_of(content, c).map_or(0, |f| if c.eased { f.charm / 2 } else { f.charm });
    let scent = scent(c, content);
    // A people famed for its treasures is heard: renown lends its folk's words weight.
    let fame = (world.renown(&c.faction, content) / crate::state::RENOWN_CHARM).min(crate::state::RENOWN_CHARM_MAX) as i32;
    let worn = scent.map_or(String::new(), |(k, n)| format!(", {} +{n}", content.item_name(k))) + &if fame > 0 { format!(", your people's renown +{fame}") } else { String::new() };
    let mood = crate::mood::charm(content, c);
    let worn = worn + &if mood != 0 { format!(", your mood {mood:+}") } else { String::new() };
    let (charm, wits) = ((actions::skill_level(c, "performing") as i32 + flaw + fame + mood + scent.map_or(0, |s| s.1)).max(0) as f64, actions::skill_level(o, "investigation") as f64);
    let trust = o.mind.relations.get(a).map_or(0, |r| r.trust) as f64;
    let loose = if o.loose_until > world.tick || o.drunk > 0 { 0.25 } else { 0.0 };
    let odds = (0.4 + 0.02 * (charm - wits) + 0.05 * trust + loose).clamp(0.1, 0.9);
    let swayed = rand::Rng::gen_bool(&mut rand::thread_rng(), odds);
    let (an, bn) = (world.char_name(a), world.char_name(b));
    let roll = format!("Persuasion roll: {an}'s charisma ({charm}: performing{worn}) against {bn}'s wits (investigation {wits}), {:.0}%:", odds * 100.0);
    if swayed {
        (true, [format!("{roll} your words win {bn} over; they lean toward what you ask, if you ask it now."),
            format!("{roll} {an}'s words win you over; lean toward granting what they ask, unless it would ruin you or your people.")])
    } else {
        // Charms carried add to the roll, and the valley never said so: no wolf-fang charm was ever
        // strung in 150 sessions while 84 talks a session were rolled (uptake wake 1787).
        let charms: Vec<String> = if scent.is_some() { vec![] } else {
            content.recipes.iter().filter_map(|(r, d)| d.outputs.keys().find_map(|k| content.items.get(k).filter(|i| i.charm > 0).map(|i| format!("{} +{} ({r}, {} {})", i.name, i.charm, d.skill, d.min_skill)))).collect()
        };
        let charms = if charms.is_empty() { String::new() } else { format!(" A charm carried as you open adds to your charisma: {}.", charms.join(", ")) };
        (false, [format!("{roll} your words fall flat; {bn} weighs what you ask coolly.{charms}"),
            format!("{roll} you see past {an}'s charm; weigh what they ask coolly.")])
    }
}

/// The strongest scent someone carries, dabbed on as they open a talk.
fn scent<'a>(c: &Character, content: &'a Content) -> Option<(&'a str, i32)> {
    c.inventory.iter().filter(|(_, n)| **n > 0).filter_map(|(k, _)| content.items.get_key_value(k.as_str())).filter(|(_, d)| d.charm > 0).map(|(k, d)| (k.as_str(), d.charm)).max_by_key(|s| s.1)
}

fn converse(world: &World, content: &Content, brain: &dyn Brain, a: &str, b: &str, about: &str) -> anyhow::Result<(Vec<Line>, Vec<Value>, bool)> {
    let (mut lines, mut turns): (Vec<Line>, Vec<Value>) = (vec![], vec![]);
    let speakers = [a.to_string(), b.to_string()];
    let (swayed, rolls) = persuade(world, content, a, b);
    for turn in 0..6 {
        let who = &speakers[turn % 2];
        let other = &speakers[(turn + 1) % 2];
        let c = &world.characters[who];
        // Björn "reclaimed" 36 coins by giving Jaquki another 36, and nobody saw a hand-over in the words (session 240).
        let other_of = |w: &String| if *w == speakers[0] { speakers[1].as_str() } else { speakers[0].as_str() };
        let transcript: Vec<String> = lines.iter().map(|(w, _, l, g, o, t)| {
            let hand = g.as_ref().map_or(String::new(), |g| format!(" [hands over {}]", actions::bag_text_coins(content, g)));
            let mut told = t.as_ref().and_then(|p| Some((p, world.characters[w].seen.get(p)?))).map_or(String::new(), |(p, s)| {
                format!(" [tells what they saw at {}]", view::seen_text(world, content, p, s, true))
            });
            if let Some(p) = t.as_ref().filter(|p| world.secret_ways(w).contains(p)) {
                told += &format!(" [shows the hidden way to {}]", world.place_name(p));
            }
            if let Some(i) = t.as_ref().and_then(|t| told_intel(world, w, t)) {
                told += &format!(" [tells what {} learnt on Day {}: {}]", if i.from.is_some() { "they were told and" } else { "they" }, day_of(i.tick), i.text);
            }
            let oath = match o {
                Some(d @ Vow::Deal { .. }) => format!(" [puts forward a deal: {}]", deal_text(world, content, w, other_of(w), d)),
                Some(Vow::Join(id)) => match (world.oaths.iter().find(|p| p.id == *id), world.meetings.iter().find(|m| m.id == *id)) {
                    (Some(p), _) => format!(" [asks to bring you into their oath #{id}, \"{}\": {}]", p.name, p.terms),
                    (_, Some(m)) => format!(" [asks you to join their meeting #{id} at {}, {}: {}]", world.place_name(&m.place), clock(m.at), m.what),
                    _ => String::new(),
                },
                Some(Vow::Wed(secret)) => format!(" [asks you to wed them{}; asked back, you are wed]", if *secret { " in secret" } else { "" }),
                Some(Vow::Accept) => " [takes the deal]".into(),
                None => String::new(),
            };
            format!("{}: {l}{hand}{oath}{told}", world.char_name(w))
        }).collect();
        // Of 17 goods deals put forward in session 1302, the other took one: most answered "Aye,
        // deal struck" in words alone, which binds nothing. The open deal is put before them.
        let open = lines.iter().rev().find_map(|(w, _, _, _, o, _)| Some((w, o.as_ref()?)))
            .filter(|(w, o)| *w != who && matches!(o, Vow::Deal { .. }))
            .map(|(w, o)| format!("{}'s deal stands open: {}. Words alone bind nothing: take it with \"deal\": true, or put back your own.", world.char_name(w), deal_text(world, content, w, who, o)))
            .or_else(|| bare_gift(world, content, &lines, who));
        let prompt = talk_prompt(world, content, c, other, about, &transcript, turn == 0, &rolls[turn % 2], open);
        let (line, end, give, oath, tell) = match brain.say(c, TALK_SYSTEM, &prompt) {
            Ok(v) => {
                turns.push(json!({"who": who, "prompt": prompt, "reply": v}));
                (
                    v.get("say").and_then(|s| s.as_str()).unwrap_or("").chars().take(300).collect::<String>(),
                    v.get("end").and_then(|e| e.as_bool()).unwrap_or(false),
                    v.get("give").and_then(|g| serde_json::from_value::<Bag>(g.clone()).ok()).filter(|g| !g.is_empty()),
                    vow(&v),
                    v.get("tell").and_then(|t| t.as_str()).map(|t| if t.trim().starts_with('#') { t.trim().to_string() } else { actions::find_place(world, t) })
                        .filter(|p| c.seen.contains_key(p) || world.secret_ways(who).contains(p) || told_intel(world, who, p).is_some()),
                )
            }
            Err(e) => {
                if crate::brain::service_down(&e) {
                    return Err(e);
                }
                eprintln!("talk failed for {who}: {e}");
                break;
            }
        };
        let first = !lines.iter().any(|(w, ..)| w == who);
        let line = drunk_words(content, c, line, first);
        // A silent hand-over counts too: {"say": "", "give": ...} was dropped unsaid (Oct 29 2026).
        if !line.is_empty() || give.is_some() || oath.is_some() || tell.is_some() {
            lines.push((who.clone(), other.clone(), line, give, oath, tell));
        }
        if end && turn >= 1 {
            break;
        }
    }
    Ok((lines, turns, swayed))
}

/// Goods handed over in a talk where no deal was put or taken: a gift, and both are told so while
/// a deal may still hold it. Nick paid Ted 200 coins for a valley steel, Archeon Jack 450 for 10
/// linen and Rufus Adanneon 200 for a sail with "give" alone (sessions 1497-1500), and Nick's
/// prepaid mail was sold three times (chat note 254.1): nothing was owed, so no one saw it owed.
fn bare_gift(world: &World, content: &Content, lines: &[Line], who: &str) -> Option<String> {
    if lines.iter().any(|l| matches!(l.4, Some(Vow::Deal { .. } | Vow::Accept))) {
        return None;
    }
    let sum = |mine: bool| lines.iter().filter(|l| (l.0 == who) == mine).filter_map(|l| l.3.as_ref()).fold(Bag::new(), |mut b, g| {
        g.iter().for_each(|(k, n)| crate::state::bag_add(&mut b, k, *n));
        b
    });
    let (gave, got) = (sum(true), sum(false));
    let other = lines.iter().find_map(|l| Some(if l.0 == who { &l.1 } else { &l.0 }))?;
    let on = world.char_name(other);
    let mut say = vec![];
    if !gave.is_empty() {
        say.push(format!("You handed {on} {} and no deal holds anything back for it: as it stands it is a gift. If it pays for goods or work, put a deal (\"you_give\": what you are owed; what you handed over pays your part).", actions::bag_text_coins(content, &gave)));
    }
    if !got.is_empty() {
        say.push(format!("{on} handed you {} and no deal holds you to anything for it: as it stands it is a gift to you.", actions::bag_text_coins(content, &got)));
    }
    (!say.is_empty()).then(|| say.join(" "))
}

/// `by` takes what `to` put forward: goods and coins each owes the other become debts due within
/// its hours (paid by giving them, broken past it), its meeting is set and its oath sworn; a place
/// in the other's oath or meeting is taken, or they are wed. Unknown goods, a full hand of oaths or
/// a meeting already waiting are no deal, and both are told why.
fn strike(world: &mut World, content: &Content, log: &mut Log, by: &str, to: &str, what: &Vow) {
    // One binds oneself to whom one sees: a deal with a masked stranger binds no one.
    let (a, b) = (&world.characters[by], &world.characters[to]);
    if world.masked(a, b).is_some() || world.masked(b, a).is_some() {
        return;
    }
    let tell = |w: &mut World, line: String| {
        for x in [by, to] {
            w.characters.get_mut(x).unwrap().mind.today.push_back(line.clone());
        }
    };
    let count = |w: &World, id: &str| w.oaths.iter().filter(|p| p.members.iter().any(|m| m == id)).count();
    let (tick, names) = (world.tick, format!("{} and {}", world.char_name(to), world.char_name(by)));
    match what {
        // Wed for life, one living spouse at a time; past death the bond carries a people's inheritance.
        Vow::Wed(secret) => {
            if let Some(w) = [by, to].into_iter().find(|w| world.characters.get(&world.characters[*w].spouse).is_some_and(|s| s.alive)) {
                let text = format!("{names} would wed, but {} is wed already.", world.char_name(w));
                log.push(tick, "oath", None, &[to, by], text);
                return;
            }
            for (a, b) in [(by, to), (to, by)] {
                let c = world.characters.get_mut(a).unwrap();
                (c.spouse, c.wed_secret) = (b.to_string(), *secret);
                let r = c.mind.relations.entry(b.to_string()).or_default();
                r.trust = r.trust.max(4);
            }
            // Wed into another people is to stand in its inner circle, for as long as the spouse lives
            // (World::fade_standing): one wedding in 2,143 sessions, as it gave the living nothing (uptake wake 2143).
            for (a, b) in [(by, to), (to, by)] {
                let f = world.characters[b].faction.clone();
                if world.characters[a].faction != f && world.factions.contains_key(&f) {
                    let t = world.characters[a].trust.get(&f).copied().unwrap_or(0.0);
                    world.keep_standing(a, &f, (crate::state::INNER - t).max(0.0));
                }
            }
            // An open wedding the whole valley hears of; a secret one only the two peoples.
            if *secret {
                log.push(tick, "oath", None, &[to, by], format!("{names} are wed in secret."));
            } else {
                let place = world.characters[by].place.clone();
                log.push(tick, "wed", Some(&place), &[to, by], format!("{names} are wed at {}.", world.place_name(&place)));
                world.news.push(News { tick, place: Some(place), text: format!("{names} are wed.") });
            }
            for (a, b) in [(by, to), (to, by)] {
                crate::mood::feel(world, content, a, "joy", 80.0, b, format!("wed to {}", world.char_name(b)), log);
            }
        }
        Vow::Join(id) if world.oaths.iter().any(|p| p.id == *id) => {
            if count(world, by) >= OATHS {
                return tell(world, format!("No oath: {} is bound by {OATHS} already; one must be let go first.", world.char_name(by)));
            }
            let Some(p) = world.oaths.iter_mut().find(|p| p.id == *id && p.members.iter().any(|m| m == to) && !p.members.iter().any(|m| m == by) && p.members.len() < OATH_MEMBERS) else { return };
            p.members.push(by.to_string());
            let (name, members) = (p.name.clone(), p.members.clone());
            let text = format!("{} swears to the oath #{id} \"{name}\", brought in by {}", world.char_name(by), world.char_name(to));
            log.push(tick, "oath", None, &members.iter().map(String::as_str).collect::<Vec<_>>(), text);
        }
        Vow::Join(id) => meet_join(world, log, by, to, *id),
        Vow::Accept => {}
        Vow::Deal { give, get, within, meet, oath } => {
            let known = |b: &Bag| actions::norm_bag(content, b).into_iter().filter(|(_, n)| *n > 0).partition::<Bag, _>(|(k, _)| k == COINS || content.items.contains_key(k));
            let ((mut give, bad), (mut get, bad2)) = (known(give), known(get));
            if let Some(k) = bad.keys().chain(bad2.keys()).next() {
                return tell(world, format!("No deal: the valley knows no \"{k}\"; name goods as they are called."));
            }
            // The same goods owed both ways cancel: Bob and Nick each owed the other 2 valley steel
            // and both debts broke (session 1346).
            for (k, n) in give.clone() {
                let m = n.min(get.get(&k).copied().unwrap_or(0));
                bag_take(&mut give, &k, m);
                bag_take(&mut get, &k, m);
            }
            // A swap both sides hold in hand changes hands as they shake on it, instead of two debts
            // that each wait on the other (6 of 27 two-sided talk deals were kept both ways, Days 5247-5273).
            let (cb, ct) = (&world.characters[by], &world.characters[to]);
            if !give.is_empty() && !get.is_empty() && cb.place == ct.place && actions::char_has(ct, &give) && actions::char_has(cb, &get) {
                actions::char_take(world.characters.get_mut(to).unwrap(), &give);
                actions::char_take(world.characters.get_mut(by).unwrap(), &get);
                crate::wyrm::received(world, by, &give);
                actions::char_give(world.characters.get_mut(by).unwrap(), &give);
                crate::wyrm::received(world, to, &get);
                actions::char_give(world.characters.get_mut(to).unwrap(), &get);
                actions::bought(world, by, &give);
                actions::bought(world, to, &get);
                let place =world.characters[by].place.clone();
                let (gt, gg) = (actions::bag_text_coins(content, &give), actions::bag_text_coins(content, &get));
                let text = format!("{names} shake on it; {} got {gt}, {} got {gg}.", world.char_name(by), world.char_name(to));
                log.push(tick, "trade", Some(&place), &[to, by], text);
                let (a, b) = (world.characters[by].faction.clone(), world.characters[to].faction.clone());
                world.aim_trade(&a, &b);
                give.clear();
                get.clear();
            }
            // Each part stands on its own: models put a meeting and an oath on single trades (talk
            // replay, Nov 8 2026), and a meeting already waiting must not void the goods.
            if let Some((place, what, then)) = meet {
                if let Err(e) = agree(world, log, by, to, place, what, then) {
                    tell(world, format!("No meeting: {e}."));
                }
            }
            let full = [by, to].into_iter().find(|x| count(world, x) >= OATHS).map(|x| world.char_name(x));
            if let (Some(full), Some(_)) = (&full, oath) {
                tell(world, format!("No oath: {full} is bound by {OATHS} oaths already; one must be let go first."));
            }
            if let Some((name, terms)) = oath.as_ref().filter(|_| full.is_none()) {
                let id = world.new_id();
                world.oaths.push(Oath { id, name: name.clone(), terms: terms.clone(), members: vec![to.to_string(), by.to_string()], since: tick, kept: false });
                log.push(tick, "oath", None, &[to, by], format!("{names} swear an oath, #{id} \"{name}\": {terms}"));
                // No oath was sworn in ~1,440 days while peoples' aims of dealings with another counted
                // only goods (uptake wake 2195): sworn across peoples it counts 1, kept 2 more.
                let (a, b) = (world.characters[by].faction.clone(), world.characters[to].faction.clone());
                world.aim_trade(&a, &b);
            }
            // Between kin, who share a store, no debt is held: most debts were between housemates
            // (Archeon owed Ted 73 iron ore for their own foundry, counting houses seizing both ways,
            // 12 of 34 goals bookkeeping, session 1966). They give it now or put it in the store.
            if (!give.is_empty() || !get.is_empty()) && world.characters[by].faction == world.characters[to].faction {
                return tell(world, format!("No debt: {}.", actions::KIN_NO_DEBT));
            }
            // What each owes the other is held as a debt: shown to both each day, paid by giving it,
            // broken before all when its hour passes unpaid.
            let due = tick + within;
            // The same deal said again in the talk is the one struck: Corvin and Seraphine owed each
            // other a bolt and a stone twice and four debts broke (session 1407; 8 of 484 since 120000).
            let struck = |d: &str, c: &str, o: &Bag| o.is_empty() || world.contracts.iter().any(|k| k.due == due && k.status == Deal::Open && k.debtor == d && k.creditor == c && k.owed == *o);
            if struck(to, by, &give) && struck(by, to, &get) {
                give.clear();
                get.clear();
            }
            // Each debt's #id in the deal's line, as its repaying and breaking name it: a deal was not
            // to be tied to "repaid ... (contract #136983)" on the site (review, Nov 30 2026).
            let mut terms = vec![];
            for (debtor, creditor, owed) in [(to, by, &give), (by, to, &get)] {
                if !owed.is_empty() {
                    let id = world.new_id();
                    world.contracts.push(Contract { id, debtor: debtor.to_string(), creditor: creditor.to_string(), owed: owed.clone(), due, status: Deal::Open });
                    terms.push(format!("{} owes {} {} (#{id})", world.char_name(debtor), world.char_name(creditor), actions::bag_text_coins(content, owed)));
                }
            }
            if !terms.is_empty() {
                log.push(tick, "deal", None, &[to, by], format!("{names} strike a deal: {}, by {}.", terms.join(" and "), clock(due)));
            }
        }
    }
}

/// The voice gathers its own at a place (by default where the first stands): they go there as
/// soon as they are free, who has come waits, and when all have come the rest go with the first
/// as company for some hours, or with `then` set off together there. A new gathering of any of
/// them takes the place of the old.
/// A gathering with no purpose given; it whispers nothing when met.
const GATHERED: &str = "gathered by your voice";

pub fn gather(world: &mut World, by: &str, with: &[String], place: &str, then: &str, what: &str, hours: u64, log: &mut Log) {
    let tick = world.tick;
    let mut members = vec![by.to_string()];
    for x in with {
        if world.characters.get(x).is_some_and(|c| c.alive) && !members.contains(x) {
            members.push(x.clone());
        }
    }
    if !world.characters.get(by).is_some_and(|c| c.alive) || members.len() < 2 {
        return;
    }
    let place = if place.is_empty() { world.characters[by].place.clone() } else { actions::find_place(world, place) };
    let names = members.iter().map(|x| world.char_name(x)).collect::<Vec<_>>().join(", ");
    let roads: Option<Vec<u64>> = members.iter().map(|x| if world.characters[x].place == place { Some(0) } else { world.route(&world.characters[x].place, &place, x).map(|r| r.0) }).collect();
    let Some(roads) = roads.filter(|_| world.places.contains_key(&place)) else {
        log.push(tick, "whisper", None, &members.iter().map(String::as_str).collect::<Vec<_>>(), format!("A voice would gather {names} at {}, but not all of them know a road there.", world.place_name(&place)));
        return;
    };
    world.meetings.retain(|m| !m.members.iter().any(|x| members.contains(x)));
    for x in &members {
        let c = world.characters.get_mut(x).unwrap();
        (c.follows, c.held) = (String::new(), 0);
    }
    let then = Some(actions::find_place(world, then)).filter(|p| world.places.contains_key(p) && *p != place).unwrap_or_default();
    let hours = hours.clamp(1, 48);
    let at = tick + roads.iter().max().copied().unwrap_or(0);
    let what = if what.trim().is_empty() { GATHERED.to_string() } else { what.trim().chars().take(200).collect() };
    let after = if then.is_empty() { format!("the rest go with {} for {hours}h", world.char_name(by)) } else { format!("they set off together for {}, {} leading", world.place_name(&then), world.char_name(by)) };
    let id = world.next_id;
    world.next_id += 1;
    log.push(tick, "meeting", Some(&place), &members.iter().map(String::as_str).collect::<Vec<_>>(), format!("A voice gathers {names} at {} (#{id}, by {}): {what}; when all have come, {after}.", world.place_name(&place), clock(at)));
    world.meetings.push(Meeting { id, place, at, what, members, came: vec![], then, gather: hours, agreed: false });
}

/// `by` agrees to meet as `to` put forward: a new meeting of the two at the place (the other's own
/// if none is named), its first the one who put it forward. Each sets out as soon as free. One
/// already waiting on a meeting, or a place unknown or out of reach, is no meeting.
fn agree(world: &mut World, log: &mut Log, by: &str, to: &str, place: &str, what: &str, then: &str) -> Result<(), String> {
    let tick = world.tick;
    let road = |w: &World, id: &str, place: &str| if w.characters[id].place == place { Some(0) } else { w.route(&w.characters[id].place, place, id).map(|r| r.0) };
    if let Some(e) = busy(world, by).or_else(|| busy(world, to)) {
        return Err(format!("{e}; one meeting at a time"));
    }
    let place = if place.is_empty() || place.eq_ignore_ascii_case("here") { world.characters[to].place.clone() } else { actions::find_place(world, place) };
    let (Some(hb), Some(ht)) = (road(world, by, &place), road(world, to, &place)) else {
        return Err(format!("not both of you know a road to {}", world.place_name(&place)));
    };
    let then = Some(actions::find_place(world, then)).filter(|p| world.places.contains_key(p) && *p != place).unwrap_or_default();
    let onward = if then.is_empty() { String::new() } else { format!(", then together to {}", world.place_name(&then)) };
    let id = world.new_id();
    let text = format!("{} and {} agree to meet at {}: {what}{onward}", world.char_name(to), world.char_name(by), world.place_name(&place));
    world.meetings.push(Meeting { id, place, at: tick + hb.max(ht), what: what.to_string(), members: vec![to.to_string(), by.to_string()], came: vec![], then, gather: COMPANY_HOURS, agreed: true });
    log.push(tick, "meeting", None, &[to, by], text);
    Ok(())
}

fn busy(w: &World, id: &str) -> Option<String> {
    w.meetings.iter().find(|m| m.members.iter().any(|x| x == id)).map(|m| format!("{} is already to meet at {} (#{}): {}", w.char_name(id), w.place_name(&m.place), m.id, m.what))
}

/// `by` joins `to`'s meeting.
fn meet_join(world: &mut World, log: &mut Log, by: &str, to: &str, id: u64) {
    if let Some(e) = busy(world, by) {
        for x in [by, to] {
            world.characters.get_mut(x).unwrap().mind.today.push_back(format!("No joining: {e}; one meeting at a time."));
        }
        return;
    }
    let Some(i) = world.meetings.iter().position(|m| m.id == id && m.members.iter().any(|x| x == to)) else { return };
    let place = world.meetings[i].place.clone();
    let Some(h) = (if world.characters[by].place == place { Some(0) } else { world.route(&world.characters[by].place, &place, by).map(|r| r.0) }) else { return };
    let tick = world.tick;
    let m = &mut world.meetings[i];
    m.members.push(by.to_string());
    m.at = m.at.max(tick + h);
    let members = m.members.clone();
    let text = format!("{} joins the meeting #{id} at {}, brought in by {}", world.char_name(by), world.place_name(&place), world.char_name(to));
    log.push(tick, "meeting", None, &members.iter().map(String::as_str).collect::<Vec<_>>(), text);
}

/// Drink in one's words: they slur, and a drunk blurter's first line in a talk spills the secret.
fn drunk_words(content: &Content, c: &Character, line: String, first: bool) -> String {
    if c.drunk == 0 || line.is_empty() {
        return line;
    }
    let mut line = line;
    if first && c.blurt && !c.secret.is_empty() {
        line += &format!(" ...between you and me, what I truly mean to do: {}", c.secret.chars().take(200).collect::<String>());
    }
    // Kilju slurs anyone's words, flaw or none.
    if content.flaws.get(&c.flaw).is_some_and(|f| !f.slur) {
        return line;
    }
    line.split(' ').enumerate().map(|(i, w)| {
        let w = w.replace('s', "sh").replace("shh", "sh");
        if i % 7 == 6 { format!("*hic* {w}") } else { w }
    }).collect::<Vec<_>>().join(" ")
}

/// Eat and drink automatically from what one carries.
pub fn auto_consume(c: &mut Character, content: &Content) {
    if c.thirst >= 50.0 {
        // A brewer's drink of a good one lacks goes first, as a cook's dish does.
        // Kilju only when nothing else is at hand, or a store of it keeps its whole people hungover.
        if let Some(item) = best(c, content, |d| if d.thirst > 0 && d.drunk > 0 { 100 + d.thirst } else if d.thirst > 0 && fresh(c, d) { 1 } else { d.thirst }) {
            bag_take(&mut c.inventory, &item, 1);
            let d = &content.items[&item];
            c.thirst = (c.thirst - d.thirst as f32).max(0.0);
            boon(c, &d.boons);
            if d.drunk > 0 {
                c.drunk = c.drunk.max(d.drunk);
                boon(c, &Bag::from([("hangover".to_string(), d.drunk + 12)]));
            }
            if content.flaws.values().any(|f| f.gained_by == "habit" && f.craves.contains(&item)) {
                c.tipple += 1;
            }
        }
    }
    if c.hunger >= 50.0 {
        // Raw meat and fish are kept for cooking unless someone is starving; a cook's dish goes first.
        let desperate = c.hunger >= 85.0;
        if let Some(item) = best(c, content, |d| if d.kind == "raw_food" && !desperate { 0 } else if d.hunger > 0 && fresh(c, d) { 1 } else { d.hunger }) {
            bag_take(&mut c.inventory, &item, 1);
            let d = &content.items[&item];
            c.hunger = (c.hunger - d.hunger as f32).max(0.0);
            boon(c, &d.boons);
        }
    }
}

/// Does this dish do a kind of good one is not already enjoying?
fn fresh(c: &Character, d: &crate::content::ItemDef) -> bool {
    d.boons.keys().any(|k| !c.boons.contains_key(k))
}

/// Take on a dish's or a feast's kinds of good; each kind keeps the longer of the two.
pub fn boon(c: &mut Character, boons: &Bag) {
    for (k, h) in boons {
        let n = c.boons.entry(k.clone()).or_default();
        *n = (*n).max(*h);
    }
}

fn best(c: &Character, content: &Content, f: impl Fn(&crate::content::ItemDef) -> i32) -> Option<String> {
    c.inventory
        .keys()
        .filter_map(|k| content.items.get(k).map(|d| (k, f(d))))
        .filter(|(_, v)| *v > 0)
        .min_by_key(|(_, v)| *v)
        .map(|(k, _)| k.clone())
}

pub const TALK_SYSTEM: &str = include_str!("prompts/talk.txt");

/// `o.to` answers an offer from `o.from`: (yes, words, counter terms as (give, want) from `o.to`'s side).
/// `said` is set when the offer is itself a counter to the answerer's own offer; then there is no further counter.
fn answer(world: &World, content: &Content, brain: &dyn Brain, o: &Offer, said: Option<&String>) -> anyhow::Result<(bool, String, Option<(Bag, Bag)>)> {
    let c = &world.characters[&o.to];
    let from = world.char_name(&o.from);
    // In session 129 Mira refused 30, then 60 coins for one 8c iron ingot ("not at
    // that price") and the valley made no trade; each side now shows its worth.
    let worth = |b: &Bag| b.iter().map(|(k, n)| n * if k == COINS { 1 } else { actions::going_price(world, content, k) }).sum::<u32>();
    let (get, give) = (
        format!("{} (worth about {}c)", actions::bag_text_coins(content, &o.give), worth(&o.give)),
        format!("{} (worth about {}c)", actions::bag_text_coins(content, &o.want), worth(&o.want)),
    );
    let mut s = who_prompt(world, content, c, &o.from);
    s += &match said {
        None if o.bribe => {
            let people = world.factions.get(&c.faction).map_or("your people".into(), |f| format!("the {}", f.name));
            format!("{from} quietly offers you {} to be their inside hand among your own people, {people}, for {} days: while you are in their pay, their spying learns your people's aims, plans, orders and secret pacts, and their thieves come at your people's store past you. It asks nothing of you but to stand aside: you go on with your own work, and the coins are yours now (your purse holds {}). Your people would call it treason: a theft from the store leaves a trail to you, and found out, they may seize you. Only the two of you hear this.\nTake it or leave it. Reply with only JSON: {{\"answer\": \"yes\"|\"no\", \"say\": \"a few words to them\"}}", actions::bag_text_coins(content, &o.give), crate::state::PAID_HOURS / 24, c.coins)
        }
        None if o.loan => format!("{from} offers you a loan: you get {} now and owe them {} within {}h (a debt: give it to them to repay; broken, your name and their trust fall).\nTake it or leave it. Reply with only JSON: {{\"answer\": \"yes\"|\"no\", \"say\": \"a few words to them\"}}", actions::bag_text_coins(content, &o.give), actions::bag_text_coins(content, &o.want), o.pay_later_hours),
        Some(line) => format!("You offered {from} a trade. They turned it down and said: \"{line}\"\nThey ask instead: you get {get}, you give {give}.\nTake it or leave it. Reply with only JSON: {{\"answer\": \"yes\"|\"no\", \"say\": \"a few words to them\"}}"),
        None => {
            let debt = if o.pay_later_hours > 0 { format!(" (you hand yours over now; they pay within {}h - a debt they may or may not honour)", o.pay_later_hours) } else { String::new() };
            format!("{from} offers you a trade: you get {get}, you give {give}{debt}.\nAnswer now: yes, no, or counter with your own terms. Reply with only JSON: {{\"answer\": \"yes\"|\"no\"|\"counter\", \"say\": \"a few words to them\", \"give\": {{\"<item>\": n}}, \"want\": {{\"<item>\": n}} (give and want only for a counter: what you would give and get; coins too)}}")
        }
    };
    let Some(v) = optional_reply(brain.say(c, TALK_SYSTEM, &s))? else { return Ok((false, String::new(), None)) };
    let verdict = v.get("answer").and_then(|a| a.as_str()).unwrap_or("no").to_lowercase();
    let line = v.get("say").and_then(|x| x.as_str()).unwrap_or("").chars().take(300).collect();
    let bag = |k: &str| v.get(k).and_then(|g| serde_json::from_value::<Bag>(g.clone()).ok()).map(|b| actions::norm_bag(content, &b)).unwrap_or_default();
    let terms = (verdict == "counter" && said.is_none() && !o.loan && !o.bribe).then(|| (bag("give"), bag("want"))).filter(|(g, w)| !g.is_empty() || !w.is_empty());
    Ok((verdict == "yes", line, terms))
}

/// Who stands where as a fight starts, and how it starts in words; None when it can no longer
/// happen (someone left or died, the minions are gone).
fn sides(world: &World, content: &Content, a: &Ambush) -> Option<(Vec<Fighter>, String)> {
    use crate::creatures as cr;
    let here = world.place_name(&a.place);
    let present = |id: &str| world.characters.get(id).is_some_and(|c| c.alive && c.place == a.place && !actions::travelling(c));
    let group = |ids: &[u64], side| -> (Vec<Fighter>, String) {
        let ms: Vec<&Creature> = ids.iter().filter_map(|id| world.creatures.iter().find(|m| m.id == *id)).collect();
        let kind = ms.first().map_or("minion".into(), |m| m.kind.clone());
        let text = format!("{} {kind}{} of {}", ms.len(), if ms.len() > 1 { "s" } else { "" }, world.factions.get(&a.faction).map_or("", |f| &f.name));
        (ms.iter().map(|m| combat::creature(world, content, m, side)).collect(), text)
    };
    if a.attacker.is_empty() {
        let ids = cr::holders(world, &a.faction, &a.place);
        if ids.is_empty() || !present(&a.victim) {
            return None;
        }
        let (mut fighters, what) = group(&ids, 0);
        fighters.push(combat::person(&world.characters[&a.victim], content, 1, "steady", "rob"));
        return Some((fighters, format!("{what}, holding {here}, fall on {}", world.char_name(&a.victim))));
    }
    if !present(&a.attacker) {
        return None;
    }
    let me = &world.characters[&a.attacker];
    let mut fighters = vec![Fighter { say: true, ..combat::person(me, content, 0, &a.stance, &a.mercy) }];
    let opening = match a.victim.strip_prefix("creature:") {
        Some(mid) => {
            let mid: u64 = mid.parse().ok()?;
            world.creatures.iter().find(|m| m.id == mid && m.place == a.place)?;
            let held = cr::holders(world, &a.faction, &a.place);
            let holding = held.contains(&mid);
            let (foes, what) = group(if holding { &held } else { std::slice::from_ref(&mid) }, 1);
            fighters.extend(foes);
            format!("{} attacks {what}{} at {here}", world.char_name(&me.id), if holding { " holding the place" } else { "" })
        }
        None if present(&a.victim) => {
            let them = &world.characters[&a.victim];
            let (my, their) = (world.char_name(&me.id), world.char_name(&them.id));
            fighters.push(combat::person(them, content, 1, "steady", "rob"));
            let unprovoked = if world.is_hostile(&me.faction, &them.faction) { "" } else { " (an unprovoked assault)" };
            let how = if a.sneak > 0 { if a.sure { " in their sleep" } else { " from the shadows" } } else { "" };
            let mut guarded = vec![];
            if me.faction != them.faction {
                for (fid, side, who) in [(&me.faction, 0, &my), (&them.faction, 1, &their)] {
                    let g = combat::guards(world, content, fid, &a.place, side);
                    if let Some(f) = g.first() {
                        guarded.push(format!("{} {}{} with {who}", g.len(), f.name, if g.len() > 1 { "s stand" } else { " stands" }));
                    }
                    fighters.extend(g);
                }
            }
            // A reeve's watch stands with whoever is set upon unprovoked in its place.
            if let Some(w) = actions::watch_of(world, content, &a.place).filter(|w| !unprovoked.is_empty() && *w != me.faction && *w != them.faction) {
                let g = combat::guards(world, content, &w, &a.place, 1);
                if let Some(f) = g.first() {
                    guarded.push(format!("the reeve's watch, {} {}, stand{} with {}", g.len(), f.name, if g.len() > 1 { "" } else { "s" }, their));
                }
                fighters.extend(g);
            }
            let guarded = if guarded.is_empty() { String::new() } else { format!(" ({})", guarded.join("; ")) };
            format!("{my} attacks {their}{unprovoked}{how} at {here}{guarded}")
        }
        None => return None,
    };
    Some((fighters, opening))
}

const STANCE: &str = "Stance: bold (+2 to hit, but easier to hit), steady, or careful (-2 to hit, harder to hit). Blows are rolled one by one; once below half health you choose again whether to go on, run or yield.";
const MERCY: &str = "If your side wins, foes who fell are at your mercy: spare, rob (their goods and coins, not gear) or kill (killing anyone not your enemy makes you a murderer in everyone's eyes).";

/// The one attacked chooses fight, flee or yield; anyone else here chooses a side or none.
fn ask_fight(world: &World, content: &Content, brain: &dyn Brain, a: &Ambush, fighters: &[Fighter], opening: &str, id: &str) -> anyhow::Result<Value> {
    let c = &world.characters[id];
    // Slimey stood with a Warden against his own brother Adanneon for his loose coin,
    // told only their names (session 239).
    let who: Vec<String> = fighters.iter().filter(|f| f.person && f.id != c.id).filter_map(|f| {
        let o = world.characters.get(&f.id)?;
        let side = if f.side == 0 { "A" } else { "B" };
        let of = if o.faction == c.faction { "your own people".to_string() } else { world.factions.get(&o.faction).map_or(String::new(), |x| format!("of {}", x.name)) };
        let trust = c.mind.relations.get(&o.id).map_or(String::new(), |r| format!(", you trust them {}", r.trust));
        Some(format!("{} ({side}) {of}{trust}", o.name))
    }).collect();
    let head = format!(
        "{}. You are {} [{}]: {}\nYour goals: {}\n{}{}{}\n{opening}, here and now.{}\n",
        clock(world.tick), c.name, c.id, c.persona,
        c.mind.goals.iter().map(|g| g.text.clone()).collect::<Vec<_>>().join(" | "),
        view::creed_line(world, content, c, true), view::secret_line(c), view::status_block(world, content, c, view::Status::Talk),
        if who.is_empty() { String::new() } else { format!(" Who they are: {}.", who.join("; ")) },
    );
    let with = |side| -> Vec<Fighter> { fighters.iter().cloned().chain(std::iter::once(combat::person(c, content, side, "steady", ""))).collect() };
    // A caster may open with a spell: named in the reply, with the foe it is cast at.
    let spells = actions::fight_spells(content, c);
    let (spell, cast) = if spells.is_empty() { (String::new(), "") } else {
        (format!("\n- cast (optional, as the fight opens, if you fight): {}; name the foe in \"at\" (else the strongest)", spells.join(", ")), ", \"cast\": \"spell id or none\", \"at\": \"a foe's name\"")
    };
    let s = if id == a.victim && world.holds_seat(c) {
        format!("{head}Others here may still join either side. As it stands your side wins {}. This is your seat: you neither run nor yield here, you fight to the end.\n{STANCE}{spell}\n{}\nReply with only JSON: {{\"answer\": \"fight\", \"stance\": \"bold\"|\"steady\"|\"careful\", \"mercy\": \"spare\"|\"rob\"|\"kill\"{cast}, \"say\": \"a few words: what you do and why\"}}", combat::percent(1.0 - combat::chance(fighters)), MERCY)
    } else if id == a.victim {
        let people = fighters.iter().any(|f| f.side == 0 && f.person);
        let given = if people { "they decide: spare you, rob you, or kill you (they may refuse your surrender)".to_string() } else { format!("they take up to {} goods (not your gear) and let you go unhurt", crate::creatures::hold_carry(world, &crate::creatures::holders(world, &a.faction, &a.place))) };
        format!(
            "{head}Others here may still join either side. As it stands your side wins {}.\n- fight: {STANCE}\n- flee: about {:.0}% to get away down the road home (a heavy load slows you); cut off, you must fight.\n- yield: {given}.{spell}\n{}\nReply with only JSON: {{\"answer\": \"fight\"|\"flee\"|\"yield\", \"stance\": \"bold\"|\"steady\"|\"careful\", \"mercy\": \"spare\"|\"rob\"|\"kill\"{cast}, \"say\": \"a few words: what you do and why\"}}",
            combat::percent(1.0 - combat::chance(fighters)), if actions::fettered_by(world, c).is_some() { 0.0 } else { crate::creatures::flee_chance(c, content) * 100.0 }, if people { MERCY } else { "" },
        )
    } else {
        let fight = combat::Fight::new(fighters.to_vec());
        // Jack (Pact) joined Adanneon against "4 hired hands", his own people's guards, told only
        // their kind (chat note 153.1): each side names whose it is.
        let whose = |side: usize| -> String {
            let mut of: Vec<String> = vec![];
            for f in fighters.iter().filter(|f| f.side == side) {
                let fid = match f.id.strip_prefix("creature:") {
                    Some(m) => world.creatures.iter().find(|x| x.id.to_string() == m).and_then(|x| x.faction.clone()),
                    None => world.characters.get(&f.id).map(|o| o.faction.clone()),
                };
                let name = match fid {
                    Some(fid) if fid == c.faction => "your own people".to_string(),
                    Some(fid) => world.factions.get(&fid).map_or(String::new(), |x| x.name.clone()),
                    None => "wild".to_string(),
                };
                if !name.is_empty() && !of.contains(&name) {
                    of.push(name);
                }
            }
            if of.is_empty() { String::new() } else { format!(" ({})", of.join(", ")) }
        };
        format!(
            "{head}On one side (A): {}{}. On the other (B): {}{}. You may join either side, or stay out of it. Without you A wins {}; with you A wins {}; with you B wins {}.\n{STANCE}\n{MERCY}{spell}\nReply with only JSON: {{\"join\": \"A\"|\"B\"|\"none\", \"stance\": \"bold\"|\"steady\"|\"careful\", \"mercy\": \"spare\"|\"rob\"|\"kill\"{cast}, \"say\": \"a few words: what you do and why\"}}",
            combat::side_text(&fight, 0), whose(0), combat::side_text(&fight, 1), whose(1),
            combat::percent(combat::chance(fighters)), combat::percent(combat::chance(&with(0))), combat::percent(1.0 - combat::chance(&with(1))),
        )
    };
    Ok(optional_reply(brain.say(c, TALK_SYSTEM, &s))?.unwrap_or(json!({})))
}

/// Spells cast as a fight opens: a foe (the one named, else the strongest standing) flees in terror
/// or has the life torn from them into the caster. A hallowed thing or devotion may turn it.
fn cast_in_fight(world: &mut World, content: &Content, fight: &mut combat::Fight, casts: &[(String, String, String)], place: &str, log: &mut Log) {
    let mut rng = rand::thread_rng();
    let tick = world.tick;
    for (cid, spell, at) in casts {
        let Some(d) = content.spells.get(spell).filter(|d| d.in_fight()) else { continue };
        let Some(c) = world.characters.get(cid).cloned().filter(|c| actions::can_cast(content, c, d, &c.inventory).is_ok()) else { continue };
        let Some(i) = fight.fighters.iter().position(|f| &f.id == cid && f.out == combat::Out::Standing) else { continue };
        let side = fight.fighters[i].side;
        // Terror is for minds: a person flees, the mindless dead and beasts do not.
        let foes: Vec<usize> = (0..fight.fighters.len()).filter(|&t| fight.fighters[t].side != side && fight.fighters[t].out == combat::Out::Standing && (d.effect != "terror" || fight.fighters[t].person)).collect();
        let named = foes.iter().copied().find(|&t| fight.fighters[t].id == *at || fight.fighters[t].name.eq_ignore_ascii_case(at));
        let Some(t) = named.or_else(|| foes.iter().copied().max_by(|x, y| fight.fighters[*x].hp.total_cmp(&fight.fighters[*y].hp))) else { continue };
        let me = world.characters.get_mut(cid).unwrap();
        for (k, v) in &d.reagents {
            crate::state::bag_take(&mut me.inventory, k, *v);
        }
        actions::practice(tick, me, &d.skill, 1.0);
        let foe = fight.fighters[t].name.clone();
        let turned = world.characters.get(&fight.fighters[t].id).is_some_and(|o| actions::resists(content, &c, o, d));
        let (text, then) = if turned {
            (format!("{} casts {} at {foe}, who stands firm against it.", c.name, d.name), json!({"at": t}))
        } else if d.effect == "terror" {
            fight.fighters[t].out = combat::Out::Fled;
            (format!("{} casts {} at {foe}, who breaks and flees in terror.", c.name, d.name), json!({"at": t, "out": "fled"}))
        } else {
            let harm = (rand::Rng::gen_range(&mut rng, 1..=d.power.max(1)) + actions::skill_level(&c, &d.skill) / 2) as f32;
            let dealt = harm.min(fight.fighters[t].hp);
            fight.fighters[t].hp -= dealt;
            if fight.fighters[t].hp <= 0.0 {
                fight.fighters[t].out = combat::Out::Down;
            }
            let me = &mut fight.fighters[i];
            me.hp = (me.hp + dealt).min(me.max);
            (format!("{} casts {} at {foe}, tearing {dealt:.0} life from them into themselves.", c.name, d.name), json!({"at": t, "harm": dealt.round(), "heal": dealt.round()}))
        };
        fight.notes.push(text.clone());
        fight.mark_then(i, text.trim_end_matches('.'), then);
        log.push(tick, "spell", Some(place), &[cid], text);
    }
}

/// Below half health, once: go on, run or yield.
fn ask_turn(world: &World, brain: &dyn Brain, fight: &combat::Fight, i: usize, opening: &str) -> anyhow::Result<Value> {
    let f = &fight.fighters[i];
    let c = &world.characters[&f.id];
    let up = |side: usize| fight.fighters.iter().filter(|x| x.side == side && x.out == combat::Out::Standing).map(|x| format!("{} ({:.0}/{:.0})", x.name, x.hp, x.max)).collect::<Vec<_>>().join(", ");
    let p = combat::chance(&fight.fighters);
    let p = if f.side == 0 { p } else { 1.0 - p };
    let people = fight.fighters.iter().any(|x| x.side != f.side && x.person && x.out == combat::Out::Standing);
    let notes = if fight.notes.is_empty() { String::new() } else { format!(" ({})", fight.notes.join("; ")) };
    let s = format!(
        "{}. You are {} [{}]: {}\nYour goals: {}\n{opening}{notes}. After {} rounds you are down to {:.0} health of {:.0}.\nStill standing with you: {}. Against you: {}.\nAs it stands your side wins {}.\n- fight: go on to the end.\n- flee: about {:.0}% to get away down the road home; cut off, you fight on.\n- yield: {}.\nReply with only JSON: {{\"answer\": \"fight\"|\"flee\"|\"yield\", \"say\": \"a few words\"}}",
        clock(world.tick), c.name, c.id, c.persona,
        c.mind.goals.iter().map(|g| g.text.clone()).collect::<Vec<_>>().join(" | "),
        fight.round, f.hp, f.max, up(f.side), up(1 - f.side), combat::percent(p), f.flee * 100.0,
        if people { "they decide: spare, rob or kill you (they may refuse)" } else { "they rob your goods (not gear) and leave you" },
    );
    Ok(optional_reply(brain.say(c, TALK_SYSTEM, &s))?.unwrap_or(json!({})))
}

/// Who you are and whom you face, for talk and for answering an offer.
fn who_prompt(world: &World, content: &Content, c: &Character, other: &str) -> String {
    let o = &world.characters[other];
    let g = world.masked(c, o);
    let g = g.as_deref();
    let mut rel = c.mind.relations.get(other).filter(|_| g.is_none()).map(|r| format!("You feel {} about them (trust {}): {}", r.feeling, r.trust, r.note)).unwrap_or_else(|| "You don't know them well.".into());
    // What is owed and what already changed hands today, so a debt is not paid twice.
    for k in world.contracts.iter().filter(|k| k.status != Deal::Fulfilled) {
        let by = if k.status == Deal::Broken { format!("since {}, broken; paid by {} it is made good", clock(k.due), clock(k.due + LATE_HOURS)) } else { format!("by {}", clock(k.due)) };
        if k.debtor == c.id && k.creditor == other {
            rel += &format!("\nYou owe them {} {by}.", actions::bag_text_coins(content, &k.owed));
        } else if k.debtor == other && k.creditor == c.id {
            rel += &format!("\nThey owe you {} {by}.", actions::bag_text_coins(content, &k.owed));
        }
    }
    // What binds the two over days: their marriage, their oaths and one's own threads with them.
    if c.spouse == other {
        rel += if c.wed_secret { "\nYou are wed to them, in secret." } else { "\nYou are wed to them." };
    } else if !o.spouse.is_empty() && g.is_none() && world.knows_wed(Some(&c.faction), other) {
        rel += &format!("\nThey are wed to {}.", world.char_name(&o.spouse));
    }
    for p in world.oaths.iter().filter(|p| g.is_none() && p.members.iter().any(|m| m == &c.id)) {
        if p.members.iter().any(|m| m == other) {
            rel += &format!("\nYou are bound together by oath #{} \"{}\": {}", p.id, p.name, p.terms);
        } else {
            rel += &format!("\nThey are not in your oath #{} \"{}\".", p.id, p.name);
        }
    }
    for m in world.meetings.iter().filter(|m| g.is_none() && m.members.iter().any(|x| x == &c.id)) {
        let with = if m.members.iter().any(|x| x == other) { "You are to meet" } else { "They are not in your meeting" };
        rel += &format!("\n{with} #{} at {}: {}", m.id, world.place_name(&m.place), m.what);
    }
    // Mikey promised Jaquki a carpentry lesson six times, his 16 to Jaquki's 21, and waited 15 turns for it (session 586).
    if g.is_none() {
        let mut trades: Vec<&String> = actions::top_skills(c);
        trades.extend(actions::top_skills(o));
        trades.sort();
        trades.dedup();
        let lead = |a: &Character, b: &Character| -> String {
            let mut x: Vec<(u32, String)> = trades.iter().filter(|k| actions::skill_level(a, k) > actions::skill_level(b, k) + 4).map(|k| (actions::skill_level(a, k) - actions::skill_level(b, k), format!("{k} {} to {}", actions::skill_level(a, k), actions::skill_level(b, k)))).collect();
            x.sort_by_key(|y| std::cmp::Reverse(y.0));
            x.into_iter().take(3).map(|y| y.1).collect::<Vec<_>>().join(", ")
        };
        let (mine, theirs) = (lead(c, o), lead(o, c));
        if !mine.is_empty() || !theirs.is_empty() {
            rel += &format!("\nIn your trades and theirs, you lead them in: {}; they lead you in: {}.", if mine.is_empty() { "nothing" } else { &mine }, if theirs.is_empty() { "nothing" } else { &theirs });
        }
    }
    for t in c.mind.threads.iter().filter(|t| g.is_none() && t.with.iter().any(|w| w == other)) {
        rel += &format!("\nYour scheme with them: {}; next: {}", t.aim, t.next);
    }
    if g.is_none() && actions::virtue_of(content, o).is_some_and(|v| v.trusted) {
        rel += &format!("\nThey are known to keep their word: {} debts repaid and orders brought in a row.", o.word);
    }
    let gives: Vec<&str> = c.mind.today.iter().filter(|l| l.contains(" gives ") && l.contains(&c.name) && l.contains(&o.name)).map(|l| l.as_str()).collect();
    if !gives.is_empty() {
        rel += &format!("\nAlready handed over between you today: {}", gives[gives.len().saturating_sub(4)..].join(" "));
    }
    format!(
        "{}. You are {} [{}]: {}\nYour goals: {}\nYour plan: {}\n{}{}You are at {}. You are talking with {} [{}] of {} ({}).\n{rel}\n",
        clock(world.tick),
        c.name,
        c.id,
        c.persona,
        c.mind.goals.iter().map(|g| g.text.clone()).collect::<Vec<_>>().join(" | "),
        if c.mind.plan.is_empty() { "-" } else { &c.mind.plan },
        view::secret_line(c),
        view::status_block(world, content, c, view::Status::Talk),
        world.place_name(&c.place),
        g.map_or(&o.name, |g| &g.name),
        g.map_or(&o.id, |g| &g.alias),
        world.factions.get(g.map_or(&o.faction, |g| &g.faction)).map_or("no people", |f| &f.name),
        if world.is_hostile(g.map_or(&o.faction, |g| &g.faction), &c.faction) { "an enemy faction" } else { "not an enemy" },
    )
}

pub fn talk_prompt(world: &World, content: &Content, c: &Character, other: &str, about: &str, transcript: &[String], opening: bool, roll: &str, open: Option<String>) -> String {
    let mut s = who_prompt(world, content, c, other);
    s += &format!("{roll}\n");
    if opening {
        s += &format!("You start the conversation. You wanted to talk about: {about}\n");
    } else {
        s += "Conversation so far:\n";
        for l in transcript {
            s += &format!("{l}\n");
        }
    }
    // Where things lie is known by going there, and worth something: it is told, or kept, or sold.
    let seen = view::seen_lines(world, content, c, 5);
    if !seen.is_empty() {
        s += &format!("Goods you saw lying about or on stalls: {}.\n", seen.join("; "));
    }
    // A hidden way is shown in talk, to one at a time: a hired hand may keep it, sell it or spread it.
    let ways: Vec<String> = world.secret_ways(&c.id).iter().map(|p| world.place_name(p)).collect();
    if !ways.is_empty() {
        s += &format!("You know the hidden way to {}. Tell it with \"tell\": \"<place>\" and they can go there; nobody finds it otherwise.\n", ways.join(", "));
    }
    // What one found out is worth something to the right ear: told, kept or sold.
    if !c.intel.is_empty() {
        let list: Vec<String> = c.intel.iter().enumerate().map(|(i, x)| format!("#{} (Day {}{}) {}", i + 1, day_of(x.tick), x.from.as_ref().map_or(String::new(), |f| format!(", told by {}", world.char_name(f))), view::clip(&x.text, 300))).collect();
        s += &format!("What you found out or were told: {}. Tell one with \"tell\": \"#N\"; they learn it as you have it.\n", list.join("; "));
    }
    // Nobody told anyone in three sessions while it was offered only beside the piles (sessions 490-492).
    s += "What lies where, what stalls sell and how much is left to gather is known only by going there or being told. With \"tell\": \"<place>\" you tell them all you saw at a place you have been (ground, stalls, what is left to gather); they learn it. Ask them where something you need is to be had, or sell what you know for a price.\n";
    s += "Agree on concrete things (who brings what, where, by when, for what price) and strike them as a deal, which the valley holds you both to: \"deal\": {\"i_give\": {\"<item>\": n, \"coins\": n}, \"you_give\": {...}, \"within\": hours (24 if not said)}; they take it with \"deal\": true, or put back their own. Add a part only when you mean it: \"meet\": {\"place\": \"<place>\" or \"here\", \"for\": \"what you will do\", \"then\": \"<place>\" (optional)} to do something together, not to trade; \"oath\": {\"name\": \"a short name\", \"terms\": \"what each will do, and for how long\"} only for what binds you over many days, never for a single trade: kept 14 days, it raises each one's name and their trust in each other; sworn with another people's folk, your standing among their people (their credit, what their inner circle knows) does not fade while it stands, and kept it rises 10, and it counts toward your peoples' aims of dealings with each other (1 sworn, 2 more kept); broken before then, the breaker loses name and the others' trust, and word of it goes round. Goods and coins promised in a deal to another people are owed as debts (between kin none is held: give it now or put it in your store), shown to both every day and paid by giving them; one unpaid by its hour is broken before all, and costs the breaker trust and name. A meeting has each set out as soon as free; who comes first waits working, and once met the other goes with its maker for 4 hours, or with \"then\" all set off there together. An oath binds you for many days (a split of every take, an alliance against someone, a circle with a hidden aim): its words stand before you both every night, only its members know it, and nothing but your word holds you to it. {\"join\": <id>} brings them into an oath or meeting of yours, and \"deal\": true with nothing put forward is to go together from here, now. What you carry you may hand over at once with \"give\"; alone it is a gift, so if it pays for something, put a deal with it in the same reply (what you hand over in the talk pays your part). To ask someone to marry you, say \"wed\": true (or \"secret\": only your two peoples know); asked back, you are wed for life: wed into another people, each of you stands in the other's people's inner circle (their store's credit, what their council knows) while the spouse lives; a spouse beside you when you fall keeps your pack, and once none of either's people lives, the other's inherits all it held, its fallen to rise as theirs. End the conversation once things are settled. Reply with only JSON: {\"say\": \"your words\", \"give\": {\"item\": count} (optional; coins too), \"deal\": {...} or true (optional), \"tell\": \"<place>\" or \"#N\" (optional), \"end\": true|false (true when you are done talking)}";
    if let Some(o) = open {
        s += &format!("\n{o}");
    }
    s
}

fn str_list(v: &Value, key: &str, max: usize) -> Option<Vec<String>> {
    v.get(key)?.as_array().map(|a| a.iter().filter_map(|x| x.as_str()).map(|s| s.chars().take(300).collect()).take(max).collect())
}

/// What a model says out of character goes to the user alone, in ~/.config/hollowmark (which
/// Logos may not read), and not into the decisions file or any report (Oct 29, 2026).
pub fn aside(dir: &Path, tick: u64, id: &str, v: &mut Value) {
    let Some(a) = v.as_object_mut().and_then(|o| o.remove("aside")) else { return };
    let Some(text) = a.as_str().map(str::trim).filter(|t| !t.is_empty()) else { return };
    let path = PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into())).join(".config/hollowmark/asides.jsonl");
    let line = json!({"world": dir, "tick": tick, "who": id, "aside": text});
    let _ = std::fs::OpenOptions::new().create(true).append(true).open(path).and_then(|mut f| writeln!(f, "{line}"));
}

/// One of the voice's own asks it something, if their player would be asked now: it waits on
/// their card for an answer (site::apply_message "answer"), the player's alone to read.
/// `at`: the hour the prompt that offered the question was made.
/// One's belief, reworded a line at a time when something stirs it; an elder's new line enters
/// its faith's canon, and so its believers weigh theirs the night after (Ossi, Nov 30 2026).
pub fn believe(world: &mut World, content: &Content, log: &mut Log, id: &str, v: &Value) {
    let tick = world.tick;
    let Some(c) = world.characters.get(id) else { return };
    let word = v.get("belief").and_then(|b| b.as_str()).map(str::trim).filter(|b| !b.is_empty());
    if crate::state::belief_stir(world, c).is_none() {
        return;
    }
    let elder = !c.faith.is_empty() && crate::state::faith_elder(world, content, &c.faith).as_deref() == Some(id);
    let c = world.characters.get_mut(id).unwrap();
    c.mind.believed = tick;
    let Some(word) = word else { return };
    let (at, text) = match word.split_once(':') {
        Some((n, t)) if n.trim() == "+" => (None, t),
        Some((n, t)) if n.trim().parse::<usize>().is_ok_and(|n| n >= 1 && n <= c.mind.belief.len()) => (n.trim().parse::<usize>().ok(), t),
        _ if c.mind.belief.is_empty() => (None, word),
        _ => return,
    };
    let text: String = text.trim().trim_matches('"').chars().filter(|ch| !ch.is_control()).collect();
    let text = crate::view::clip(&text, 240);
    if text.is_empty() {
        return;
    }
    match at {
        Some(n) => c.mind.belief[n - 1] = text.clone(),
        None => {
            c.mind.belief.push(text.clone());
            let n = c.mind.belief.len().saturating_sub(crate::state::BELIEF);
            c.mind.belief.drain(..n);
        }
    }
    let (name, faith, place) = (c.name.clone(), c.faith.clone(), c.place.clone());
    if elder {
        let f = world.faiths.get_mut(&faith).unwrap();
        f.canon.push(format!("\"{text}\" ({name}, by night)"));
        let n = f.canon.len().saturating_sub(crate::state::CANON);
        f.canon.drain(..n);
        f.stirred = tick;
    }
    log.push_data(tick, "belief", Some(&place), &[id], format!("{name} comes to believe: \"{text}\""), json!({"reworded": at.is_some(), "elder": elder}));
}

pub fn ask_voice(world: &mut World, log: &mut Log, id: &str, q: &str, by: &str, at: u64) {
    let tick = world.tick;
    let q: String = q.trim().chars().filter(|c| !c.is_control()).take(300).collect();
    let Some(c) = world.characters.get_mut(id) else { return };
    let Some((kind, _)) = c.may_ask(at, by).filter(|_| !q.is_empty()) else { return };
    let called = std::mem::take(&mut c.called);
    c.asked = Some(crate::state::Asked { tick, text: q.clone(), kind: kind.into(), from: by.into(), answered: 0, rated: 0 });
    let (place, line, faction) = (c.place.clone(), format!("{} asks the voice that guides them: \"{q}\"", c.name), c.faction.clone());
    // One asks for their people: a death of theirs is not asked of by every one of them.
    if kind == "stir" {
        for o in world.characters.values_mut().filter(|o| o.faction == faction) {
            o.struck = 0;
        }
    }
    log.push_data(tick, "whisper", Some(&place), &[id], line, json!({"asked": kind, "from": by, "called": called}));
}

/// What a night told its voice unasked (view: "tell_voice"): kept on their card for their player.
pub fn tell_voice(world: &mut World, log: &mut Log, id: &str, v: &Value) {
    let tick = world.tick;
    let t: String = v.get("tell_voice").and_then(|t| t.as_str()).unwrap_or("").trim().chars().filter(|c| !c.is_control()).take(300).collect();
    let Some(c) = world.characters.get_mut(id).filter(|c| c.player && c.alive && !t.is_empty()) else { return };
    c.tips.push(crate::state::Tip { tick, text: t.clone(), rated: 0 });
    let n = c.tips.len().saturating_sub(crate::state::TIPS);
    c.tips.drain(..n);
    let (place, line) = (c.place.clone(), format!("{} tells the voice that guides them: \"{t}\"", c.name));
    log.push_data(tick, "whisper", Some(&place), &[id], line, json!({"told": true}));
}

pub fn apply_reflection(world: &mut World, content: &Content, id: &str, v: &Value) {
    let tick = world.tick;
    // The dead are no longer someone to feel anew about.
    let others: Vec<String> = world.characters.values().filter(|o| o.alive).map(|o| o.id.clone()).collect();
    // An oath forsaken, or left with fewer than two living members, is no more.
    let forsake: Vec<u64> = v.get("forsake").and_then(|f| f.as_array()).map(|a| a.iter().filter_map(|x| x.as_u64().or_else(|| x.as_str()?.trim_start_matches('#').parse().ok())).collect()).unwrap_or_default();
    // The others hear it: leaving an oath is a deed, kept or betrayed (none were let go in a lab,
    // and three people held three oaths each, done receipts).
    let (name, hour) = (world.char_name(id), hour_of(world.tick));
    let mut told: Vec<(String, String)> = vec![];
    let mut broke: Vec<(String, Vec<String>)> = vec![];
    for p in world.oaths.iter_mut() {
        if forsake.contains(&p.id) && p.members.iter().any(|m| m == id) {
            // Let go before its term, an oath is broken, and the valley hears of it as of a broken debt.
            let how = if p.kept { "lets go of" } else { "BREAKS" };
            told.extend(p.members.iter().filter(|m| *m != id).map(|m| (m.clone(), format!("{hour:02}:00 {name} {how} your oath #{} \"{}\".", p.id, p.name))));
            if !p.kept {
                broke.push((p.name.clone(), p.members.iter().filter(|m| *m != id).cloned().collect()));
            }
        }
        p.members.retain(|m| !(m == id && forsake.contains(&p.id)) && others.contains(m));
    }
    for (m, line) in told {
        if let Some(o) = world.characters.get_mut(&m) {
            o.mind.today.push_back(line);
        }
    }
    for (oath, with) in broke {
        for m in &with {
            if let Some(o) = world.characters.get_mut(m) {
                let r = o.mind.relations.entry(id.to_string()).or_default();
                r.shift(-3);
                r.note = format!("broke our oath \"{oath}\"");
            }
        }
        let place = world.characters[id].place.clone();
        world.characters.get_mut(id).unwrap().reputation -= 5;
        let with: Vec<String> = with.iter().map(|m| world.char_name(m)).collect();
        world.news.push(News { tick, place: Some(place), text: format!("{name} broke the oath \"{oath}\" sworn with {}.", with.join(", ")) });
    }
    // An oath kept its term honours all who kept it: their name grows and they trust each other more.
    let kept: Vec<(String, Vec<String>)> = world.oaths.iter_mut().filter(|p| !p.kept && tick >= p.since + OATH_KEPT && p.members.len() >= 2).map(|p| {
        p.kept = true;
        (p.name.clone(), p.members.clone())
    }).collect();
    for (oath, members) in kept {
        for m in &members {
            let Some(c) = world.characters.get_mut(m) else { continue };
            c.reputation += 3;
            for o in members.iter().filter(|o| *o != m) {
                c.mind.relations.entry(o.clone()).or_default().shift(1);
            }
            c.mind.today.push_back(format!("{hour:02}:00 Your oath \"{oath}\" has been kept {} days: your name grows for it (+3), you trust those who kept it with you more, and you stand 10 better among their peoples, if other than yours.", OATH_KEPT / 24));
        }
        for (i, a) in members.iter().enumerate() {
            for b in &members[i + 1..] {
                world.befriend(a, b, 10.0);
                if let (Some(x), Some(y)) = (world.characters.get(a).map(|c| c.faction.clone()), world.characters.get(b).map(|c| c.faction.clone())) {
                    world.aim_trade(&x, &y);
                    world.aim_trade(&x, &y);
                }
            }
        }
        let names: Vec<String> = members.iter().map(|m| world.char_name(m)).collect();
        world.news.push(News { tick, place: world.characters.get(&members[0]).map(|c| c.place.clone()), text: format!("{} have kept their oath \"{oath}\" {} days.", names.join(", "), OATH_KEPT / 24) });
    }
    // An oath across peoples holds each member's standing among the others' peoples from fading, and
    // kept it raises it 10: none was sworn in ~1,000 days while it gave only name (uptake wake 2095).
    let sworn: Vec<String> = world.oaths.iter().filter(|p| p.members.iter().any(|m| m == id)).flat_map(|p| p.members.clone()).filter(|m| m != id).collect();
    for o in sworn {
        world.befriend(id, &o, 0.0);
    }
    world.oaths.retain(|p| p.members.len() >= 2);
    crate::mood::night(world, content, id, v);
    let c = world.characters.get_mut(id).unwrap();
    if let Some(mems) = str_list(v, "memories", 4) {
        for m in mems {
            c.mind.memories.push(Memory { tick, text: m });
        }
        let n = c.mind.memories.len();
        if n > 40 {
            c.mind.memories.drain(0..n - 40);
        }
    }
    if let Some(rel) = v.get("relations").and_then(|r| r.as_object()) {
        for (who, r) in rel {
            if !others.contains(who) || who == id {
                continue;
            }
            let e = c.mind.relations.entry(who.clone()).or_default();
            if let Some(t) = r.get("trust").and_then(|t| t.as_i64()) {
                e.trust = t.clamp(-5, 5) as i32;
            }
            // Blood held is not written away: forgiving is a deed of its own.
            if c.grudges.iter().any(|g| g.against == *who && !g.unknown) {
                e.trust = e.trust.min(actions::BLOOD_TRUST);
            }
            if let Some(f) = r.get("feeling").and_then(|t| t.as_str()) {
                e.feeling = f.chars().take(40).collect();
            }
            if let Some(n) = r.get("note").and_then(|t| t.as_str()) {
                e.note = n.chars().take(200).collect();
            }
        }
    }
    // Facts are added and unlearnt by number: rewriting a full list of eight to add one, nights
    // left it out (replayed on session 1296: 6 of 16 nights learnt a fact, 0 when rewriting was optional).
    let gone: Vec<usize> = v.get("unlearn").and_then(|u| u.as_array()).map(|a| a.iter().filter_map(|x| x.as_u64().or_else(|| x.as_str()?.trim().parse().ok())).map(|n| n as usize).collect()).unwrap_or_default();
    let mut known: Vec<String> = c.mind.knowledge.iter().enumerate().filter(|(i, _)| !gone.contains(&(i + 1))).map(|(_, k)| k.clone()).collect();
    known.extend(str_list(v, "knowledge", 8).unwrap_or_default().into_iter().filter(|k| !k.trim().is_empty()));
    let n = known.len();
    c.mind.knowledge = known.split_off(n.saturating_sub(8));
    // Votes on the motions before one's council, for a meeting one may miss.
    let fid = c.faction.clone();
    if let (Some(vs), Some(f)) = (v.get("votes").and_then(|x| x.as_object()), world.factions.get_mut(&fid)) {
        for p in f.proposals.iter_mut() {
            let vote = vs.get(&p.id.to_string()).or_else(|| vs.get(&format!("#{}", p.id)));
            let yes = match vote {
                Some(Value::Bool(b)) => Some(*b),
                Some(Value::String(x)) if !x.is_empty() => Some(x.to_lowercase().starts_with('y')),
                _ => None,
            };
            if let Some(yes) = yes {
                p.ballots.insert(id.to_string(), yes);
            }
        }
    }
    let c = world.characters.get_mut(id).unwrap();
    // A thread keeps the day it began while it is carried on with the same people.
    if let Some(ts) = v.get("threads").and_then(|t| t.as_array()) {
        let text = |t: &Value, k: &str| t.get(k).and_then(|x| x.as_str()).unwrap_or("").chars().take(200).collect::<String>();
        c.mind.threads = ts.iter().take(THREADS).filter_map(|t| {
            let with: Vec<String> = t.get("with")?.as_array()?.iter().filter_map(|w| w.as_str()).filter(|w| others.iter().any(|o| o == w) && *w != id).map(str::to_string).collect();
            let aim = text(t, "aim");
            let since = c.mind.threads.iter().find(|o| o.with.iter().any(|w| with.contains(w)) || o.aim == aim).map_or(tick, |o| o.since);
            Some(Thread { aim, next: text(t, "next"), with, since }).filter(|t| !t.aim.is_empty())
        }).collect();
    }
    if let Some(t) = v.get("story").and_then(|t| t.as_str()).filter(|t| !t.trim().is_empty()) {
        c.mind.story = t.chars().take(900).collect();
    }
    if let Some(k) = v.get("study").and_then(|t| t.as_str()) {
        let k = k.trim().to_lowercase();
        // One marked ▼ is kept too: it is not shown, but they ask their voice of it (Character::may_ask).
        if k.is_empty() || content.recipes.values().any(|r| r.skill == k) {
            c.mind.study = k;
        }
    }
    if let Some(l) = str_list(v, "lessons", 4) {
        c.mind.lessons = l;
    }
    c.mind.look = str_list(v, "look", 2).unwrap_or_default().into_iter().map(|q| q.trim().chars().take(80).collect::<String>()).filter(|q| !q.is_empty()).collect();
    // A vow against one's flaw, held by the engine (actions::indulge).
    if !c.flaw.is_empty() && v.get("vow").is_some_and(|x| x.as_bool() == Some(true) || x.as_str() == Some("true")) {
        (c.vowed, c.kept) = (true, 0);
    }
    if let Some(goals) = v.get("goals").and_then(|g| g.as_array()) {
        let mut out = vec![];
        for g in goals.iter().take(3) {
            let Some(text) = g.get("text").and_then(|t| t.as_str()) else { continue };
            let targets = g
                .get("targets")
                .and_then(|t| t.as_array())
                .map(|ts| {
                    ts.iter()
                        .filter_map(|t| serde_json::from_value::<Target>(t.clone()).ok())
                        .filter(|t| {
                            t.build.as_ref().is_none_or(|b| content.buildings.contains_key(b))
                                && t.craft.as_ref().is_none_or(|r| content.recipes.contains_key(r))
                                && t.have.as_ref().is_none_or(|h| h.keys().all(|k| content.items.contains_key(k)))
                                && (t.build.is_some() || t.craft.is_some() || t.have.is_some())
                        })
                        .take(4)
                        .collect()
                })
                .unwrap_or_default();
            out.push(Goal { text: text.chars().take(300).collect(), targets });
        }
        if !out.is_empty() {
            c.mind.goals = out;
        }
    }
    if let Some(p) = v.get("plan").and_then(|p| p.as_str()) {
        c.mind.plan = p.chars().take(800).collect();
    }
    if content.creeds.get(&c.faction).is_some_and(|d| d.kin_known) {
        c.mind.ask = v.get("ask").and_then(|a| a.as_str()).map(|a| a.trim().chars().take(200).collect()).unwrap_or_default();
    }
    if let Some(p) = v.get("patrol").and_then(|p| p.as_bool()).filter(|p| (*p || !c.player) && !c.hold) {
        c.patrol = p;
    }
    if let Some(sh) = v.get("share").and_then(|s| s.as_str()).map(|s| s.trim().to_lowercase()) {
        c.share = match sh.as_str() { "people" | "half" => sh, _ => String::new() };
    }
    if let Some(n) = v.get("nature").and_then(|n| n.as_str()).map(|n| n.split(':').next().unwrap_or("").trim().to_lowercase().replace([' ', '-'], "_")).filter(|n| content.natures.contains_key(n) && c.nature.is_empty()) {
        c.nature = n;
    }
    if let Some(s) = v.get("secret").and_then(|s| s.as_str()).map(str::trim).filter(|s| !s.is_empty() && !c.secret.is_empty()) {
        c.secret = s.chars().take(400).collect();
    }
    if let Some(mut p) = str_list(v, "professions", 2) {
        p.retain(|k| content.professions.get(k).is_some_and(|d| d.open_to(&c.faction)));
        p.sort();
        p.dedup();
        let mut now: Vec<String> = c.professions.iter().filter(|k| content.professions.get(*k).is_some_and(|d| d.open_to(&c.faction))).cloned().collect();
        now.sort();
        if !p.is_empty() && p != now && (now.len() < 2 || tick >= c.professed + actions::PROFESSION_DAYS * 24) {
            c.professions = p;
            c.professed = tick;
        }
    }
    // Content may widen or close a trade; its skills follow each night.
    c.professions.retain(|k| content.professions.get(k).is_some_and(|d| d.open_to(&c.faction)));
    c.profession_skills = c.professions.iter().filter_map(|k| content.professions.get(k)).flat_map(|d| d.skills.clone()).collect();
    let word = v.get("whisper").and_then(|a| a.as_str()).map(str::trim).filter(|a| !a.is_empty());
    if let (Some(w), Some(a)) = (c.whisper.as_mut(), word) {
        w.answer = a.chars().take(300).collect();
    }
    if let (Some(w), Some(a)) = (c.whisper.as_mut(), v.get("whisper_step").and_then(|a| a.as_str()).map(str::trim).filter(|a| !a.is_empty())) {
        w.step = a.chars().take(200).collect();
    }
    // Carried until another came, a whisper long done was still weighed every day: the night may
    // set it down, and it goes among the earlier ones, marked done for the player.
    // Done, made one's own, or let go: an ambition is never "done", and three were carried 224 days.
    let how = match v.get("whisper_done") {
        Some(Value::Bool(true)) => Some("done"),
        Some(Value::String(d)) => {
            let d = d.trim().to_lowercase();
            ["done", "mine", "let go"].into_iter().find(|h| d.starts_with(h) || d.replace(['_', '-'], " ").starts_with(h)).or((d == "true").then_some("done"))
        }
        _ => None,
    };
    // A path is set down when walked or let go, with what came of it (why, if let go).
    if let Some(d) = v.get("path_done").and_then(|d| d.as_str()).filter(|_| c.path.is_some()) {
        let (head, word) = d.split_once(':').unwrap_or((d, ""));
        let head = head.trim().to_lowercase();
        let word: String = word.trim().chars().take(300).collect();
        if let Some(how) = ["done", "let go"].into_iter().find(|h| head.replace(['_', '-'], " ").starts_with(h)).filter(|h| *h == "done" || !word.is_empty()) {
            c.path.as_mut().unwrap().answer = word;
            c.set_path(tick, String::new(), how);
        }
    }
    // Saying no wants a reason, given that night: Archeon let two whispers go in a line (Oct 26).
    let how = how.filter(|h| *h != "let go" || word.is_some());
    if let Some(how) = how.filter(|_| c.whisper.is_some()) {
        c.set_down_whisper(tick, how);
    }
}

/// A whisper holds no one idle: kept waiting two hours in a row, whole, it is set down, and they go their
/// own way. The Crimson Pact's voice ended its whispers "then rest", "do no new work today":
/// Jaquki waited 9h a day on one, the Pact's waits rose from ~60 to ~190 a session (sessions
/// 749-787, Oct 29). Waits summed over days set down Rufus's "brew day after day" (lab).
fn set_down_idle(c: &mut Character, tick: u64) -> bool {
    if c.held > tick || !c.whisper.as_ref().is_some_and(|w| crate::actions::waiting_since(c, w.tick) >= crate::state::WHISPER_IDLE) {
        return false;
    }
    c.set_down_whisper(tick, "idle");
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> (World, Content) {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&dir).unwrap();
        (World::from_def(&crate::content::load_world_def(&dir, &content).unwrap(), &content), content)
    }

    struct Unavailable;
    impl Brain for Unavailable {
        fn decide(&self, _: &World, _: &Character, _: &[actions::Choice], _: &str, _: &str, _: bool) -> crate::brain::DayReply<'_> {
            (None, Err(crate::brain::ServiceDown("token quota exhausted".into()).into()))
        }
        fn reflect(&self, _: &Character, _: &str, _: &str) -> anyhow::Result<Value> {
            Err(crate::brain::ServiceDown("token quota exhausted".into()).into())
        }
        fn say(&self, _: &Character, _: &str, _: &str) -> anyhow::Result<Value> {
            Err(crate::brain::ServiceDown("token quota exhausted".into()).into())
        }
    }

    #[test]
    fn the_days_account_tells_what_a_full_home_took_not_what_was_asked() {
        let put = Bag::from([("star_iron".to_string(), 17)]);
        let action = Action::Stash { put: put.clone(), take: Bag::new() };
        let text = moved("put goods or coins {\"put\":{\"star_iron\":17}}".into(), &action, &(put.clone(), Bag::new()), &(Bag::from([("star_iron".to_string(), 12)]), Bag::new()));
        assert_eq!(text, "put goods or coins {\"put\":{\"star_iron\":5}}");
        // Bug: Corvin stored star iron already in the store; his day read "{}", so the second try
        // was not known as a repeat and spent another hour (session 1401, chat note 47.1).
        let deposit = Action::Deposit { items: Bag::from([("star_iron".to_string(), 1)]) };
        let none = (Bag::new(), Bag::new());
        let text = moved("deposit items {\"items\":{\"star iron\":1}}".into(), &deposit, &none, &none);
        assert_eq!(text, "deposit items {\"items\":{\"star iron\":1}}");
        // Bug: Adanneon's take of a herb smudge the store had not read as taken (session 1491).
        let take = Action::Withdraw { items: Bag::from([("charcoal".to_string(), 1), ("herb_smudge".to_string(), 1)]) };
        let charcoal = Bag::from([("charcoal".to_string(), 1)]);
        let text = moved("take items from {\"items\":{\"charcoal\":1,\"herb smudge\":1}}".into(), &take, &(Bag::new(), charcoal.clone()), &(charcoal.clone(), Bag::new()));
        assert_eq!(text, "take items from {\"items\":{\"charcoal\":1}}");
        // Bug: Will's steel from his own chest read "took from the store" (session 1720).
        let text = moved("take items from {\"items\":{\"charcoal\":1}}".into(), &take, &none, &(charcoal, Bag::new()));
        assert_eq!(text, "put goods or coins at home or in your chest {\"take from your chest\":{\"charcoal\":1}}");
    }

    #[test]
    fn unusable_model_replies_do_not_stop_the_world() {
        struct Malformed;
        impl Brain for Malformed {
            fn decide(&self, _: &World, _: &Character, _: &[actions::Choice], _: &str, _: &str, _: bool) -> crate::brain::DayReply<'_> {
                (None, Err(anyhow::anyhow!("no JSON object in reply")))
            }
            fn reflect(&self, c: &Character, system: &str, prompt: &str) -> anyhow::Result<Value> {
                crate::brain::Scripted.reflect(c, system, prompt)
            }
            fn say(&self, c: &Character, system: &str, prompt: &str) -> anyhow::Result<Value> {
                crate::brain::Scripted.say(c, system, prompt)
            }
        }
        let (mut world, content) = world();
        world.tick = 8;
        for c in world.characters.values_mut() {
            c.mind.plan = "Work on my plans.".into();
            c.asleep = false;
        }
        let dir = std::env::temp_dir().join(format!("hollowmark-malformed-{}-{}", std::process::id(), rand::random::<u64>()));
        std::fs::create_dir(&dir).unwrap();
        world.save(&dir).unwrap();
        let mut sim = Sim::new(world, &content, &dir, &Malformed, 2);
        sim.run(1).unwrap();
        assert_eq!(World::load(&dir).unwrap().tick, 9);
        assert!(sim.world.characters.values().any(|c| c.activity.as_ref().is_some_and(|a| a.label == "hesitating")));
        std::fs::remove_dir_all(dir).unwrap();
    }

    // Bug: one call timing out (Iven's, session 1216) ended the session while every other call answered.
    #[test]
    fn one_lost_call_does_not_stop_the_session() {
        struct OneDown(std::sync::Mutex<Option<String>>);
        impl Brain for OneDown {
            fn decide(&self, w: &World, c: &Character, ch: &[actions::Choice], s: &str, p: &str, _: bool) -> crate::brain::DayReply<'_> {
                if self.0.lock().unwrap().get_or_insert_with(|| c.id.clone()) == &c.id { return (None, Err(crate::brain::ServiceDown("codex failed: stream: timed out reading response".into()).into())) }
                crate::brain::Scripted.decide(w, c, ch, s, p, false)
            }
            fn reflect(&self, c: &Character, s: &str, p: &str) -> anyhow::Result<Value> { crate::brain::Scripted.reflect(c, s, p) }
            fn say(&self, c: &Character, s: &str, p: &str) -> anyhow::Result<Value> { crate::brain::Scripted.say(c, s, p) }
        }
        let (mut world, content) = world();
        world.tick = 8;
        for c in world.characters.values_mut() {
            c.mind.plan = "Work on my plans.".into();
            c.asleep = false;
        }
        let dir = std::env::temp_dir().join(format!("hollowmark-onedown-{}-{}", std::process::id(), rand::random::<u64>()));
        std::fs::create_dir(&dir).unwrap();
        world.save(&dir).unwrap();
        let brain = OneDown(Default::default());
        let mut sim = Sim::new(world, &content, &dir, &brain, 2);
        sim.run(1).unwrap();
        assert_eq!(World::load(&dir).unwrap().tick, 9);
        let lost = brain.0.lock().unwrap().clone().unwrap();
        assert!(sim.world.characters[&lost].activity.as_ref().is_some_and(|a| a.label == "hesitating"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    // Rule: a player's whisper stays with the character until another comes or their night sets it
    // down (done, made their own, or let go, which wants a reason), its own last word beside it.
    // Rule: a whisper keeps one waiting, whole, at most 2 hours in a row; an hour's wait, waits
    // parted by a deed, or a wait before it came leave it carried (the Pact's "then rest" whispers held Jaquki 9h a day, Oct 29).
    #[test]
    fn a_whisper_holds_no_one_idle() {
        let (mut world, _) = world();
        let c = world.characters.get_mut("edda").unwrap();
        let wait = |tick| Thought { tick, action: "wait: does no work {\"hours\":1}".into(), why: String::new(), failed: None };
        c.thoughts.push_back(wait(5));
        c.whisper = Some(Whisper { tick: 10, text: "Rest at home.".into(), did: vec![], answer: String::new(), done: 0, how: String::new(), step: String::new(), asked: String::new() });
        c.thoughts.push_back(wait(11));
        assert!(!set_down_idle(c, 11) && c.whisper.is_some());
        // A deed between two waits: no two hours in a row.
        c.thoughts.push_back(Thought { tick: 12, action: "craft bread".into(), why: String::new(), failed: None });
        c.thoughts.push_back(wait(13));
        assert!(!set_down_idle(c, 13) && c.whisper.is_some());
        c.thoughts.push_back(wait(14));
        assert!(set_down_idle(c, 14) && c.whisper.is_none() && c.whispers.last().is_some_and(|w| w.how == "idle" && w.done == 14));
    }

    // Bug (Nov 15 2026, the Brotherhood's player): their nights took their folk off the patrol the voice set.
    #[test]
    fn a_players_night_does_not_take_them_off_patrol() {
        let (mut world, content) = world();
        let c = world.characters.get_mut("edda").unwrap();
        (c.player, c.patrol) = (true, true);
        apply_reflection(&mut world, &content, "edda", &json!({"patrol": false}));
        assert!(world.characters["edda"].patrol);
        world.characters.get_mut("edda").unwrap().player = false;
        apply_reflection(&mut world, &content, "edda", &json!({"patrol": false}));
        assert!(!world.characters["edda"].patrol);
    }

    // Rule (Nov 4 2026, the user): a path does not hang on for ever; the night sets it down when walked,
    // or lets it go only with a reason.
    #[test]
    fn a_path_is_set_down_when_walked_and_let_go_only_with_a_reason() {
        let (mut world, content) = world();
        world.characters.get_mut("edda").unwrap().set_path(5, "Become Ashford's master baker.".into(), "replaced");
        apply_reflection(&mut world, &content, "edda", &json!({"path_done": "let go"}));
        assert!(world.characters["edda"].path.is_some());
        apply_reflection(&mut world, &content, "edda", &json!({"path_done": "done: the best bread in the valley is mine"}));
        let c = &world.characters["edda"];
        assert!(c.path.is_none() && c.paths.last().is_some_and(|p| p.how == "done" && p.answer.starts_with("the best bread")));
    }

    #[test]
    fn a_whisper_goes_with_the_character() {
        let (mut world, content) = world();
        world.tick = 20 * 24 + 10;
        world.characters.get_mut("edda").unwrap().whisper = Some(Whisper { tick: 24 + 10, text: "Build the gaol.".into(), did: vec![], answer: "I will.".into(), done: 0, how: String::new(), step: String::new(), asked: String::new() });
        let choices = actions::choices(&world, &content, "edda");
        let day = view::day_prompt(&world, &content, &world.characters["edda"], &choices);
        let night = view::night_prompt(&world, &content, &world.characters["edda"], false);
        assert!(day.contains("Build the gaol.") && night.contains("I will.") && night.contains("replaces your last word"));
        // Letting it go wants a reason given that night.
        apply_reflection(&mut world, &content, "edda", &json!({"whisper_done": "let go", "whisper_step": "Haul stone to Ashford."}));
        assert!(world.characters["edda"].whisper.as_ref().is_some_and(|w| w.step == "Haul stone to Ashford."));
        apply_reflection(&mut world, &content, "edda", &json!({"whisper": "The gaol stands.", "whisper_done": "mine"}));
        let c = &world.characters["edda"];
        assert!(c.whisper.is_none() && c.whispers.last().is_some_and(|w| w.done > 0 && w.how == "mine" && w.answer == "The gaol stands."));
    }

    // Rule: one's belief is a living memory, a line at a time and only when something stirs it; an
    // elder's new line enters the faith's canon and stirs its believers (Ossi, Nov 30 2026).
    #[test]
    fn belief_changes_a_line_at_a_time_when_stirred() {
        let (mut world, content) = world();
        world.tick = 100;
        let mut log = Log::default();
        assert!(view::night_prompt(&world, &content, &world.characters["edda"], false).contains("\"belief\""));
        believe(&mut world, &content, &mut log, "edda", &json!({"belief": "The ovens remember."}));
        believe(&mut world, &content, &mut log, "edda", &json!({"belief": "+: The voice is my mother."}));
        assert_eq!(world.characters["edda"].mind.belief, vec!["The ovens remember."], "nothing stirred it again the same night");
        world.tick += crate::state::BELIEF_DAYS * 24;
        believe(&mut world, &content, &mut log, "edda", &json!({"belief": "1: The ovens forget."}));
        assert_eq!(world.characters["edda"].mind.belief, vec!["The ovens forget."]);
        assert!(!view::night_prompt(&world, &content, &world.characters["edda"], false).contains("\"belief\""));
        // The elder's new line enters the canon, and the faith's believers weigh theirs.
        world.tick += 1;
        world.faiths.insert("The Oven".into(), crate::state::Faith { teaching: "Bread is life.".into(), prophet: "edda".into(), since: 0, canon: vec![], legends: vec![], gift: "sated".into(), stirred: 0, people: String::new(), beliefs: vec![], icon: String::new() });
        let other = world.characters.keys().find(|k| *k != "edda").unwrap().clone();
        for id in ["edda", other.as_str()] {
            let c = world.characters.get_mut(id).unwrap();
            (c.faith, c.mind.believed, c.mind.belief) = ("The Oven".into(), world.tick - 1, vec!["x".into()]);
        }
        world.characters.get_mut("edda").unwrap().mind.believed = 0;
        world.characters.get_mut("edda").unwrap().skills.insert("devotion".into(), 30.0);
        believe(&mut world, &content, &mut log, "edda", &json!({"belief": "+: Bread is the voice."}));
        assert!(world.faiths["The Oven"].canon.iter().any(|l| l.contains("Bread is the voice.")));
        world.tick += 1;
        assert!(crate::state::belief_stir(&world, &world.characters[&other]).is_some());
    }

    // Rule: a player's own asks their voice only as often as the player set, and the answer reaches
    // them as the whisper they carry, knowing what it answers (the user, Nov 20 2026).
    #[test]
    fn a_question_to_the_voice_waits_its_days_and_its_answer_knows_it() {
        let (mut world, content) = world();
        world.tick = 20 * 24 + 22;
        let c = world.characters.get_mut("edda").unwrap();
        (c.player, c.asking) = (true, "night:2".into());
        let mut log = Log::default();
        let at = world.tick;
        ask_voice(&mut world, &mut log, "edda", "What are you?", "day", at);
        assert!(world.characters["edda"].asked.is_none(), "the day asks only when set to");
        // The first is asked on the character's own day among the days between.
        if world.characters["edda"].may_ask(world.tick, "night").is_none() {
            world.tick += 24;
        }
        assert!(view::night_prompt(&world, &content, &world.characters["edda"], false).contains("\"ask_voice\""));
        // Bug (the bug hunt, Nov 20 2026): a dream told at 22:00 came back after midnight, past the first question's one day, and lost it.
        let at = world.tick;
        world.tick += 3;
        ask_voice(&mut world, &mut log, "edda", "What are you?", "night", at);
        assert!(world.characters["edda"].asked.is_some());
        world.tick += 24;
        assert!(!view::night_prompt(&world, &content, &world.characters["edda"], false).contains("\"ask_voice\""), "not again until its days are past");
        crate::site::apply_message(&mut world, &content, &mut log, "answer", "edda", "Your hunger.".into(), "A player");
        let w = world.characters["edda"].whisper.clone().unwrap();
        assert_eq!((w.text.as_str(), w.asked.as_str()), ("Your hunger.", "What are you?"));
        assert!(view::night_prompt(&world, &content, &world.characters["edda"], false).contains("answering what you asked it: \"What are you?\""));
        world.tick += 24;
        assert!(view::night_prompt(&world, &content, &world.characters["edda"], false).contains("\"ask_voice\""));
    }

    // Rule: a question left unanswered puts asking to sleep, and anything their people's player does on
    // the site wakes it; a 🔔 asks at the next prompt, by day though set to night (three peoples'
    // players never answered, their 13 questions 2-288 game days old, the user, Nov 22 2026).
    #[test]
    fn an_unanswered_question_sleeps_until_the_player_is_back() {
        let (mut world, content) = world();
        world.tick = 20 * 24;
        let c = world.characters.get_mut("edda").unwrap();
        (c.player, c.asking) = (true, "night:2".into());
        let (mut log, at) = (Log::default(), world.tick);
        world.characters.get_mut("edda").unwrap().called = true;
        assert!(world.characters["edda"].may_ask(at, "day").is_some(), "a 🔔 asks by day too");
        ask_voice(&mut world, &mut log, "edda", "What are you?", "day", at);
        assert!(!world.characters["edda"].called);
        world.tick += 10 * 24;
        assert!(world.characters["edda"].may_ask(world.tick, "night").is_none(), "asleep while unanswered");
        let kin = world.characters.values().find(|o| o.id != "edda" && o.faction == world.characters["edda"].faction).map(|o| o.id.clone());
        let to = kin.clone().unwrap_or("edda".into());
        world.characters.get_mut(&to).unwrap().player = true;
        crate::site::apply_message(&mut world, &content, &mut log, "share", &to, "own".into(), "A player");
        assert!(world.characters["edda"].may_ask(world.tick, "night").is_some(), "woken by their people's player");
    }

    // Rule: one of their people slain by another's hand, a player's character asks soon after how
    // their people should answer it, one for the people (a Brotherhood player, Dec 2 2026: never a
    // question about revenge, war or a defensive pact while the Pact slew Rufus 13 times).
    #[test]
    fn a_slain_kin_brings_a_question_of_how_to_answer_it() {
        let (mut world, content) = world();
        world.tick = 20 * 24;
        let c = world.characters.get_mut("edda").unwrap();
        (c.player, c.asking) = (true, "night:300".into());
        let (mut log, at) = (Log::default(), world.tick);
        ask_voice(&mut world, &mut log, "edda", "Whom shall we trade with?", "night", at);
        crate::site::apply_message(&mut world, &content, &mut log, "answer", "edda", "Ashford.".into(), "A player");
        let kin = world.characters.values().find(|o| o.id != "edda" && o.faction == world.characters["edda"].faction).map(|o| o.id.clone()).unwrap();
        world.tick += STIR_GAP * 24;
        crate::actions::hurt(&mut world, &content, &kin, 1000.0, "Mordekai", &mut log);
        assert_eq!(world.characters["edda"].may_ask(world.tick, "day").map(|(k, _)| k), None, "the day waits for the night");
        assert_eq!(world.characters["edda"].may_ask(world.tick, "night").map(|(k, _)| k), Some("stir"));
        let at = world.tick;
        ask_voice(&mut world, &mut log, "edda", "Blood price or war?", "night", at);
        assert!(world.characters.values().all(|o| o.struck == 0), "asked once for the people");
    }

    // Bug (Nov 2026): Beard the Blacksmith, his smithing marked ▼ by his player, begged in 31 night
    // asides, which no player reads, to have it lifted; a trade skill marked ▼ is asked of at once,
    // and then every other question.
    #[test]
    fn a_trade_skill_marked_down_is_asked_of_the_voice() {
        let (mut world, content) = world();
        world.tick = 20 * 24 + 10;
        let c = world.characters.get_mut("edda").unwrap();
        c.player = true;
        let skill = "smithing".to_string();
        c.profession_skills = vec![skill.clone()];
        c.marks.insert(skill.clone(), "down".into());
        assert_eq!(c.may_ask(world.tick, "night").map(|(k, _)| k), Some("mark"));
        assert!(view::night_prompt(&world, &content, &world.characters["edda"], false).contains(&format!("about your {skill}")));
        let (mut log, at) = (Log::default(), world.tick);
        ask_voice(&mut world, &mut log, "edda", "Let me learn it.", "night", at);
        world.tick += crate::state::ASK_EVERY * 24;
        assert_ne!(world.characters["edda"].may_ask(world.tick, "night").map(|(k, _)| k), Some("mark"), "not every time");
    }

    // Bug (Nov 30 2026): Velora was whispered that glazing was hers again while its ▼ stood, and Alban's
    // commission asked beekeeping under his ▼; both asked only in night asides. A ▼ skill the voice names
    // is lifted, and one the night would study is asked of.
    #[test]
    fn a_marked_skill_the_voice_names_is_lifted_and_one_studied_is_asked() {
        let (mut world, content) = world();
        world.tick = 20 * 24 + 10;
        let c = world.characters.get_mut("edda").unwrap();
        c.player = true;
        c.marks.insert("smithing".into(), "down".into());
        c.marks.insert("baking".into(), "down".into());
        assert_eq!(c.lift_named_marks("Smith again, and forge the axe."), vec!["smithing".to_string()]);
        assert!(!c.marks.contains_key("smithing") && c.marks.contains_key("baking"));
        apply_reflection(&mut world, &content, "edda", &json!({"study": "baking"}));
        assert_eq!(world.characters["edda"].may_ask(world.tick, "night").map(|(k, _)| k), Some("mark"));
    }

    // Rule: whispers wait in line behind the one carried, the day sees only that one, and setting it
    // down takes up the next, heard from then; a full line gives up its last place, never the one carried.
    #[test]
    fn whispers_wait_their_turn() {
        let (mut world, content) = world();
        world.tick = 20 * 24 + 10;
        let c = world.characters.get_mut("edda").unwrap();
        for (t, text) in ["Add beds to the inn.", "Hire a guard.", "Drill the guard.", "Arm the guard.", "Pay the guard.", "Feast the guard."].into_iter().enumerate() {
            c.hear_whisper(t as u64, text.into());
        }
        assert_eq!(c.whisper.as_ref().unwrap().text, "Add beds to the inn.");
        assert_eq!(c.queued.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), ["Hire a guard.", "Drill the guard.", "Arm the guard.", "Feast the guard."]);
        assert!(c.whispers.last().is_some_and(|w| w.text == "Pay the guard." && w.how == "replaced"));
        // One taken back leaves the line, the rest in order.
        assert!(c.drop_whisper(5, "Arm the guard.") && c.queued.len() == 3);
        let choices = actions::choices(&world, &content, "edda");
        let day = view::day_prompt(&world, &content, &world.characters["edda"], &choices);
        let night = view::night_prompt(&world, &content, &world.characters["edda"], false);
        assert!(!day.contains("Hire a guard.") && night.contains("Hire a guard."));
        apply_reflection(&mut world, &content, "edda", &json!({"whisper": "Two beds stand.", "whisper_done": "done"}));
        let c = &world.characters["edda"];
        assert!(c.whisper.as_ref().is_some_and(|w| w.text == "Hire a guard." && w.tick == world.tick) && c.queued.len() == 2);
    }

    // Bug: a whisper that came while Beard dreamt was closed "done" by the dream's answer to the
    // one before it (Nick's altar word, tick 146765); the new one stays, unanswered.
    #[test]
    fn a_dream_answers_only_the_whisper_it_heard() {
        let (mut world, content) = world();
        world.tick = 20 * 24 + 10;
        world.characters.get_mut("edda").unwrap().hear_whisper(5, "Pay for Jaquki.".into());
        world.characters.get_mut("edda").unwrap().hear_whisper(world.tick, "Pay for Nick.".into());
        let mut sim = Sim::new(world, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        let (tx, rx) = std::sync::mpsc::channel();
        sim.dreams_in = Some(rx);
        sim.dreaming.insert("edda".into(), (20 * 24, None, Some(5)));
        tx.send(("edda".into(), String::new(), Ok(json!({"whisper": "Jaquki lives.", "whisper_done": "done"})))).unwrap();
        sim.wake(&[]).unwrap();
        let w = sim.world.characters["edda"].whisper.clone().unwrap();
        assert!(w.text == "Pay for Nick." && w.done == 0 && w.answer.is_empty());
    }

    // Rule: what a night asks to look up it reads the next night (no second call), and what a night
    // leaves out of its mind stands as it was; knowledge is added to and unlearnt by number.
    #[test]
    fn a_look_is_read_the_next_night() {
        let (mut world, content) = world();
        apply_reflection(&mut world, &content, "edda", &json!({"story": "I bake.", "lessons": ["Bread sells."], "look": ["room for more guards"]}));
        apply_reflection(&mut world, &content, "edda", &json!({"plan": "Bake.", "knowledge": ["Ted owes me.", "Mara sells rye."]}));
        apply_reflection(&mut world, &content, "edda", &json!({"knowledge": ["Ted paid."], "unlearn": [1]}));
        let c = &world.characters["edda"];
        assert!(c.mind.story == "I bake." && c.mind.lessons == ["Bread sells."] && c.mind.look.is_empty());
        assert_eq!(c.mind.knowledge, ["Mara sells rye.", "Ted paid."]);
        apply_reflection(&mut world, &content, "edda", &json!({"look": ["room for more guards"]}));
        let night = view::night_prompt(&world, &content, &world.characters["edda"], false);
        assert!(night.contains("You looked up \"room for more guards\""));
    }

    // Bug: a won night variant (no_rare_rolls, written in Nov 13 2026) took the ground seen out of
    // the night, and 1,800 coins lay at the Wolf-Queen's Cairn six sessions, known to all and named
    // in no night. A fortune seen this month stands in the night; one seen long ago does not.
    #[test]
    fn a_fortune_seen_stands_in_the_night() {
        let (mut world, content) = world();
        world.tick = 2000;
        let pid = world.places.keys().next().unwrap().clone();
        let seen = |tick| crate::state::Seen { tick, ground: [("coins".to_string(), 1800)].into(), ..Default::default() };
        world.characters.get_mut("edda").unwrap().seen.insert(pid.clone(), seen(1500));
        let night = view::night_prompt(&world, &content, &world.characters["edda"], false);
        assert!(night.contains("A fortune, or what your goals lack") && night.contains("1800 coins"));
        world.characters.get_mut("edda").unwrap().seen.insert(pid.clone(), seen(100));
        assert!(!view::night_prompt(&world, &content, &world.characters["edda"], false).contains("A fortune, or what"));
        // Bug: the pilgrim cog's 40 candles (worth 430) lay at the Pearl Shoals three sessions while
        // Aurelia's goal sought two, named in no night (session 1625). A pile one's goals lack stands too.
        let edda = world.characters.get_mut("edda").unwrap();
        edda.seen.insert(pid, crate::state::Seen { tick: 1500, ground: [("candle".to_string(), 40)].into(), ..Default::default() });
        edda.mind.goals = vec![crate::state::Goal { text: "Get candles".into(), targets: vec![crate::state::Target { have: Some([("candle".to_string(), 2)].into()), ..Default::default() }] }];
        assert!(view::night_prompt(&world, &content, &world.characters["edda"], false).contains("40 wax candle"));
    }

    // Rule: once a character has a story, the night shows only the last three days' memories and
    // one fading day before them; with no story yet, every older memory stands as fading.
    #[test]
    fn old_memories_fold_into_the_story() {
        let (mut world, content) = world();
        world.tick = 10 * 24 + 22;
        let c = world.characters.get_mut("edda").unwrap();
        c.mind.memories = (1..=9).map(|d| Memory { tick: d * 24 + 22, text: format!("memory of day {d}") }).collect();
        let shown = |w: &World| view::night_prompt(w, &content, &w.characters["edda"], false);
        let p = shown(&world);
        assert!(p.contains("Fading memory") && p.contains("memory of day 1") && p.contains("memory of day 9"));
        world.characters.get_mut("edda").unwrap().mind.story = "A baker who owes Brann.".into();
        let p = shown(&world);
        assert!(!p.contains("memory of day 5") && p.contains("Fading memory (Day 7 22:00): memory of day 6") && p.contains("Memory (Day 8 22:00): memory of day 7"));
    }

    // Rule: steady work goes on without a model call while nothing happens, and anything that
    // stirs (someone dealing with them here) or hunger hands the choice back.
    #[test]
    fn steady_work_goes_on_until_something_stirs() {
        let (mut world, content) = world();
        world.tick = 9;
        let c = world.characters.get_mut("edda").unwrap();
        c.mind.goals.clear();
        let item = world.places[&c.place].resources.iter().find(|r| r.def.stock >= 10.0).unwrap().def.item.clone();
        let c = world.characters.get_mut("edda").unwrap();
        c.steady = Some(Steady { action: Action::Gather { item, hours: 1, at: None }, label: "gather".into(), why: String::new(), since: 8, ends: 0, health: c.health, met: 0, once: false, at: String::new() });
        let mut sim = Sim::new(world, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        assert!(sim.keep_steady("edda"));
        let offer = crate::events::Event { tick: 9, kind: "offer".into(), place: None, actors: vec!["brann".into(), "edda".into()], text: String::new(), data: Value::Null };
        assert!(stirs(&offer, &sim.world.characters["edda"]));
        let st = sim.world.characters["edda"].steady.clone();
        let c = sim.world.characters.get_mut("edda").unwrap();
        (c.activity, c.hunger) = (None, 60.0);
        assert!(!sim.keep_steady("edda") && sim.world.characters["edda"].steady.is_none());
        let c = sim.world.characters.get_mut("edda").unwrap();
        (c.steady, c.hunger, c.stirred) = (st, 0.0, true);
        assert!(!sim.keep_steady("edda"));
    }

    // Rule: a deed named as the next ("then") is done once without asking, not repeated as steady work.
    #[test]
    fn a_then_deed_is_done_once() {
        let (mut world, content) = world();
        world.tick = 9;
        let c = world.characters.get_mut("edda").unwrap();
        c.mind.goals.clear();
        let item = world.places[&c.place].resources.iter().find(|r| r.def.stock >= 10.0).unwrap().def.item.clone();
        let c = world.characters.get_mut("edda").unwrap();
        let st = Steady { action: Action::Gather { item, hours: 1, at: None }, label: "gather".into(), why: String::new(), since: 8, ends: 0, health: c.health, met: 0, once: true, at: c.place.clone() };
        c.steady = Some(st.clone());
        let mut sim = Sim::new(world, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        assert!(sim.keep_steady("edda") && sim.world.characters["edda"].steady.is_none());
        // Bug (the bug hunt, Nov 20 2026): one waking from a 12h sleep lost every queued next deed.
        sim.world.tick = 8 + 12;
        sim.world.characters.get_mut("edda").unwrap().steady = Some(Steady { ends: 8 + 12, ..st.clone() });
        assert!(sim.keep_steady("edda"));
        sim.world.tick = 9;
        // Bug (session 1509): Velori, driven off to another place by a highwayman, walked the queued road from there and starved.
        let c = sim.world.characters.get_mut("edda").unwrap();
        (c.activity, c.steady) = (None, Some(Steady { at: "elsewhere".into(), ..st.clone() }));
        assert!(!sim.keep_steady("edda"));
        // Bug (session 1562): Raivo walked the queued road home from 1,800 coins lying at his feet.
        let here = sim.world.characters["edda"].place.clone();
        let to = sim.world.places.keys().find(|p| **p != here && sim.world.route(&here, p, "edda").is_some()).unwrap().clone();
        let road = Steady { action: Action::Move { to, carry: Bag::new() }, at: here.clone(), ..st };
        sim.world.characters.get_mut("edda").unwrap().steady = Some(road.clone());
        sim.world.places.get_mut(&here).unwrap().ground.insert("coins".into(), 1800);
        assert!(!sim.keep_steady("edda"));
        sim.world.places.get_mut(&here).unwrap().ground.clear();
        let c = sim.world.characters.get_mut("edda").unwrap();
        (c.activity, c.steady) = (None, Some(road.clone()));
        assert!(sim.keep_steady("edda"));
        // Bug (session 2472): Jaquki walked from the altar by a road queued before the night planned to pay there.
        let c = sim.world.characters.get_mut("edda").unwrap();
        (c.activity, c.steady, c.reflected) = (None, Some(road), 8);
        assert!(!sim.keep_steady("edda"));
    }

    // Bug (session 914): Vaelith, with no food or water, set off 22h as queued and died of thirst on the road.
    #[test]
    fn a_queued_road_longer_than_ones_want_asks_again() {
        let (mut world, content) = world();
        world.tick = 9;
        let here = world.characters["edda"].place.clone();
        let (to, hours) = world.places.keys().filter_map(|p| world.route(&here, p, "edda").map(|r| (p.clone(), r.0))).max_by_key(|x| x.1).unwrap();
        let c = world.characters.get_mut("edda").unwrap();
        c.inventory.retain(|k, _| !content.items.get(k).is_some_and(|d| d.hunger > 0 || d.thirst > 0));
        c.thirst = 100.0 - 3.0 * (hours as f32 - 1.0);
        assert!(c.thirst < 80.0, "a road too short to test past the thirst-80 check");
        c.steady = Some(Steady { action: Action::Move { to, carry: Bag::new() }, label: "travel".into(), why: String::new(), since: 8, ends: 0, health: c.health, met: 0, once: true, at: String::new() });
        let mut sim = Sim::new(world, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        assert!(!sim.keep_steady("edda"));
    }

    // Bug (session 885): a deed of 0 as a stand-in before the real one in "then" failed, losing both.
    #[test]
    fn a_zero_stand_in_gives_way_to_then() {
        let choice = |verb: &str| actions::Choice { label: String::new(), template: json!({"verb": verb}), args: "" };
        let choices = [choice("sell"), choice("offer")];
        let d = |args: Value| Decision { choice: 0, args, why: String::new(), plan: None, then: Some((1, json!({"to": "nick", "want": {"plank": 1}}))), ask_voice: None };
        assert_eq!(placeholder_then(d(json!({"items": {"wax candle": 0}})), &choices).choice, 1);
        assert_eq!(placeholder_then(d(json!({"items": {"wax candle": 2}})), &choices).choice, 0);
        // Bug (sessions 995-999): sleep {"hours": 0} is "until rested", not a stand-in; the sleep was lost.
        let sleep = [actions::Choice { label: String::new(), template: json!({"verb": "sleep"}), args: "hours 1-12, or 0 until rested" }, choice("offer")];
        assert_eq!(placeholder_then(d(json!({"hours": 0})), &sleep).choice, 0);
    }

    // Bug (session 2155): Will took from the store with the market's sell args, the option below.
    #[test]
    fn args_of_the_next_option_go_to_it() {
        let ch = |verb: &str, args: &'static str| actions::Choice { label: String::new(), template: json!({"verb": verb}), args };
        let choices = [ch("deposit", "items {\"<item>\": n}"), ch("withdraw", "items {\"<item>\": n}"), ch("market", "sell {\"<item>\": n}, buy {\"<item>\": n}"), ch("explore", "")];
        let d = |choice: usize, args: Value| Decision { choice, args, why: String::new(), plan: None, then: None, ask_voice: None };
        assert_eq!(neighbour_args(d(1, json!({"sell": {"bones": 11}})), &choices).choice, 2);
        assert_eq!(neighbour_args(d(1, json!({"items": {"bones": 11}})), &choices).choice, 1);
        assert_eq!(neighbour_args(d(3, json!({"sell": {"bones": 11}})), &choices).choice, 3);
    }

    // Rule (the Crimson Pact's proposal, session 681): a steady gather whose source runs dry
    // goes on to another source here that one's people lack, without a model call.
    #[test]
    fn a_dry_source_turns_steady_gathering_to_what_is_lacking() {
        let (mut world, content) = world();
        world.tick = 9;
        let opens = |p: &crate::state::Place| -> Vec<String> { p.resources.iter().filter(|r| r.def.stock >= 10.0 && r.building.is_none() && !content.items[&r.def.item].drawn).map(|r| r.def.item.clone()).collect() };
        let (pid, open) = world.places.iter().map(|(id, p)| (id.clone(), opens(p))).find(|(_, o)| o.iter().any(|k| *k != o[0])).unwrap();
        world.characters.get_mut("edda").unwrap().place = pid.clone();
        let c = world.characters["edda"].clone();
        let res = &mut world.places.get_mut(&pid).unwrap().resources;
        let (dry, other) = (open[0].clone(), open.iter().find(|k| **k != open[0]).unwrap().clone());
        res.iter_mut().filter(|r| r.def.item == dry).for_each(|r| r.def.stock = 0.0);
        world.factions.get_mut(&c.faction).unwrap().stockpile.remove(&other);
        world.characters.get_mut("edda").unwrap().mind.goals.clear();
        world.characters.get_mut("edda").unwrap().steady = Some(Steady { action: Action::Gather { item: dry, hours: 1, at: None }, label: "gather".into(), why: String::new(), since: 8, ends: 0, health: c.health, met: 0, once: false, at: String::new() });
        let mut sim = Sim::new(world, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        assert!(sim.keep_steady("edda"));
        assert!(matches!(&sim.world.characters["edda"].steady.as_ref().unwrap().action, Action::Gather { item, .. } if *item != open[0]));
    }

    // Rule: the caravan keeps its purse and what it bought from stop to stop, its own wares
    // topped up; it no longer comes with a fresh purse each visit (the user, Oct 29 2026).
    #[test]
    fn the_caravan_carries_its_purse_and_goods_on() {
        let content_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&content_dir).unwrap();
        let def = crate::content::load_world_def(&content_dir, &content).unwrap();
        let mut world = World::from_def(&def, &content);
        let d = content.caravan.clone();
        world.tick = d.next(0);
        let mut sim = Sim::new(world, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        sim.caravan();
        let c = &mut sim.world.caravan;
        assert_eq!(c.purse, d.purse);
        let (iron, n) = d.sells.iter().next().unwrap();
        c.purse = 123;
        c.stock.insert(iron.clone(), 0);
        c.stock.insert("bread".into(), 7);
        sim.world.tick = d.next(sim.world.tick);
        sim.caravan();
        let c = &sim.world.caravan;
        assert_eq!(c.purse, 123);
        // With no route only the boats come, and what they bought sailed overseas (session 1535).
        assert_eq!((c.stock[iron], c.stock.get("bread").copied()), (*n, Some(7).filter(|_| !d.route.is_empty())));
    }

    // Bug: Enna fled an orc in her sleep and slept on with nothing to wake her (lab). Rule: one
    // reflects on lying down to sleep, but not again at a nap within half a day.
    #[test]
    fn a_broken_sleep_wakes_and_a_nap_brings_no_night() {
        let content_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&content_dir).unwrap();
        let def = crate::content::load_world_def(&content_dir, &content).unwrap();
        let mut world = World::from_def(&def, &content);
        world.tick = 30;
        let c = world.characters.get_mut("edda").unwrap();
        (c.tired, c.activity) = (20.0, None);
        let mut sim = Sim::new(world, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        let sleep = |sim: &mut Sim| actions::begin(&mut sim.world, sim.content, "edda", Action::Sleep { hours: 0 }, "", &mut sim.log).unwrap();
        sleep(&mut sim);
        let first = sim.log.events.len();
        sim.dreams(first).unwrap();
        assert!(sim.world.characters["edda"].asleep && sim.world.characters["edda"].reflected == 30);
        sim.world.characters.get_mut("edda").unwrap().activity = None;
        sim.needs();
        assert!(!sim.world.characters["edda"].asleep);
        sim.world.tick = 36;
        sleep(&mut sim);
        sim.dreams(first).unwrap();
        assert_eq!(sim.world.characters["edda"].reflected, 30);
    }

    // Rule: hunger and thirst at 100 never kill; every skill counts at half instead (the user, Nov 15
    // 2026, after Alban died of thirst marooned on Black Rock Isle, session 1608).
    #[test]
    fn starving_halves_skills_and_never_kills() {
        let (mut world, content) = world();
        let c = world.characters.get_mut("edda").unwrap();
        (c.inventory, c.chest, c.activity, c.asleep, c.hunger, c.thirst, c.health) = (Bag::new(), Bag::new(), None, false, 100.0, 100.0, 3.0);
        c.skills.insert("farming".into(), 9999.0);
        let full = crate::state::level(9999.0);
        let mut sim = Sim::new(world, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        for _ in 0..48 {
            sim.needs();
        }
        let c = &sim.world.characters["edda"];
        assert!(c.alive && c.health >= 3.0, "{}", c.health);
        assert_eq!(actions::skill_level(c, "farming"), full / 2);
    }

    // Rule: one of a people with nothing to eat eats from the muster hardtack another of them carries
    // beside them, away from home; the Pact would vote no war without provisions (session 1012).
    #[test]
    fn a_band_eats_from_the_muster_hardtack_one_carries() {
        let (mut world, content) = world();
        let faction = world.characters["edda"].faction.clone();
        let mate = world.characters.values().find(|o| o.id != "edda" && o.faction == faction).unwrap().id.clone();
        let away = world.places.keys().find(|p| world.factions.values().all(|f| &f.home != *p)).unwrap().clone();
        for (id, hunger, pack) in [("edda", 80.0, Bag::new()), (mate.as_str(), 0.0, Bag::from([("muster_hardtack".into(), 3)]))] {
            let c = world.characters.get_mut(id).unwrap();
            (c.place, c.hunger, c.inventory, c.activity, c.asleep) = (away.clone(), hunger, pack, None, false);
        }
        let mut sim = Sim::new(world, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        sim.needs();
        assert!(sim.world.characters["edda"].hunger < 50.0);
        assert_eq!(sim.world.characters[&mate].inventory.get("muster_hardtack"), Some(&2));
    }

    // Bug: the Last Dawn, a despotism, had a living member and no leader after its leader died
    // while he lay dead; by the next day someone leads it.
    #[test]
    fn a_lone_rulers_people_never_go_unruled() {
        let (mut world, content) = world();
        let fid = world.factions.iter().find(|(_, f)| f.governance == "despot").map(|(k, _)| k.clone()).unwrap();
        for o in world.characters.values_mut().filter(|o| o.faction == fid) {
            o.leader = false;
        }
        let mut sim = Sim::new(world, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        sim.daily();
        assert_eq!(sim.world.characters.values().filter(|o| o.alive && o.faction == fid && o.leader).count(), 1);
    }

    // Bug: the Brotherhood's six player characters all fell and waited at the altar on 1,764 coins
    // against 2,500 each; with none alive nothing could ever raise them (session 2211).
    #[test]
    fn a_people_all_dead_raises_one_on_what_it_holds() {
        let (mut world, content) = world();
        let fid = world.characters["edda"].faction.clone();
        world.factions.get_mut(&fid).unwrap().treasury = 100;
        world.tick = 1000;
        for o in world.characters.values_mut().filter(|o| o.faction == fid) {
            (o.alive, o.spirit, o.player, o.died) = (false, true, true, if o.id == "edda" { 10 } else { 20 });
        }
        let mut sim = Sim::new(world, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        sim.daily();
        assert!(sim.world.characters["edda"].alive);
        assert_eq!(sim.world.characters.values().filter(|o| o.alive && o.faction == fid).count(), 1);
        assert_eq!(sim.world.factions[&fid].treasury, 0);
    }

    // Rule: a spent sea comes back one find every few days (the seas beyond Isola Ardente and the
    // Stair stayed spent from their sixth find on, session 1583).
    #[test]
    fn storms_give_back_a_spent_seas_finds() {
        let (mut world, content) = world();
        let renew = content.explore.sea.renew_days;
        assert!(renew > 0);
        world.tick = 24 * renew * 1000;
        world.sea.insert("harbour".into(), content.explore.sea.finds);
        let mut sim = Sim::new(world, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        sim.daily();
        assert_eq!(sim.world.sea.get("harbour"), Some(&(content.explore.sea.finds - 1)));
    }

    // Rule: at a gaol, an attacker beaten by one who is no enemy is held, and an attacker whose
    // own people keep it may take the fallen captive.
    #[test]
    fn a_gaol_holds_the_beaten_attacker_and_takes_captives() {
        let (mut world, content) = world();
        let home = world.factions["ashford"].home.clone();
        world.places.get_mut(&home).unwrap().buildings.push(Building { id: 997, kind: "gaol".into(), faction: Some("ashford".into()), ..Default::default() });
        for id in ["edda", "brann"] {
            let c = world.characters.get_mut(id).unwrap();
            (c.place, c.faction) = (home.clone(), "ashford".into());
        }
        let mut sim = Sim::new(world, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        let fight = |sim: &Sim, winner: &str, loser: &str, mercy: &str| {
            let mut w = combat::person(&sim.world.characters[winner], &content, 0, "steady", mercy);
            let mut l = combat::person(&sim.world.characters[loser], &content, 1, "steady", "rob");
            (w.out, l.out) = (combat::Out::Standing, combat::Out::Down);
            combat::Fight::new(vec![w, l])
        };
        let d = &content.buildings["gaol"];
        let a = Ambush { place: home.clone(), victim: "brann".into(), attacker: "edda".into(), mercy: "capture".into(), ..Default::default() };
        sim.gaol_after(&fight(&sim, "edda", "brann", "capture"), &a);
        assert_eq!(sim.world.characters["brann"].bail, d.bail + d.captive * d.bail_per_coin);
        let a = Ambush { place: home.clone(), victim: "brann".into(), attacker: "edda".into(), mercy: "rob".into(), ..Default::default() };
        sim.gaol_after(&fight(&sim, "brann", "edda", "rob"), &a);
        assert_eq!(sim.world.characters["edda"].bail, d.bail + d.assault * d.bail_per_coin);
    }

    // Bug: guards hired for Ashford stood by while Corvin Shadeblade killed and robbed five of its
    // people there (lab captive2). Rule: a people's guards at home fight on their people's side.
    #[test]
    fn guards_fight_for_their_people_at_home() {
        let (mut world, content) = world();
        let home = world.factions["ashford"].home.clone();
        let other = world.factions.keys().find(|f| *f != "ashford").unwrap().clone();
        for (id, f) in [("edda", "ashford".to_string()), ("brann", other)] {
            let c = world.characters.get_mut(id).unwrap();
            (c.place, c.faction, c.activity) = (home.clone(), f, None);
        }
        let id = world.new_id();
        world.creatures.push(Creature { order: Order::Guard, health: 100.0, ..Creature::new(id, "sellsword", Some("ashford"), &home) });
        let a = Ambush { place: home.clone(), victim: "edda".into(), attacker: "brann".into(), mercy: "rob".into(), ..Default::default() };
        let (fighters, _) = sides(&world, &content, &a).unwrap();
        assert!(fighters.iter().any(|f| f.id == format!("creature:{id}") && f.side == 1));
    }

    // Bug: capture needed one's own people's gaol where the fight was, and in w1 nobody ever took a
    // captive. Rule: one beaten away from a gaol is bound, goes where the captor travels and is
    // put in the captor's people's gaol there.
    #[test]
    fn a_captive_is_led_to_the_gaol() {
        let (mut world, content) = world();
        let home = world.factions["ashford"].home.clone();
        let away = world.places.keys().find(|p| **p != home && world.route(&home, p, "edda").is_some() && actions::gaol_at(&world, &content, p).is_none()).unwrap().clone();
        world.places.get_mut(&home).unwrap().buildings.push(Building { id: 997, kind: "gaol".into(), faction: Some("ashford".into()), ..Default::default() });
        for (id, f) in [("edda", "ashford"), ("brann", "greywardens")] {
            let c = world.characters.get_mut(id).unwrap();
            (c.place, c.faction, c.activity, c.asleep) = (away.clone(), f.into(), None, false);
        }
        let mut sim = Sim::new(world, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        let mut w = combat::person(&sim.world.characters["edda"], &content, 0, "steady", "capture");
        let mut l = combat::person(&sim.world.characters["brann"], &content, 1, "steady", "rob");
        (w.out, l.out) = (combat::Out::Standing, combat::Out::Down);
        let a = Ambush { place: away.clone(), victim: "brann".into(), attacker: "edda".into(), mercy: "capture".into(), ..Default::default() };
        sim.gaol_after(&combat::Fight::new(vec![w, l]), &a);
        assert_eq!(actions::captives(&sim.world, "edda"), vec!["brann".to_string()]);
        let mut log = Log::default();
        actions::begin(&mut sim.world, &content, "edda", Action::Move { to: home.clone(), carry: Bag::new() }, "", &mut log).unwrap();
        let ends = sim.world.characters["edda"].activity.as_ref().unwrap().ends;
        assert_eq!(sim.world.characters["brann"].activity.as_ref().map(|x| x.ends), Some(ends));
        sim.world.tick = ends;
        for id in ["edda", "brann"] {
            actions::complete(&mut sim.world, &content, id, &mut log);
        }
        assert_eq!(sim.world.characters["brann"].place, home);
        actions::begin(&mut sim.world, &content, "edda", Action::Arrest { who: "brann".into() }, "", &mut log).unwrap();
        let d = &content.buildings["gaol"];
        assert!(sim.world.characters["brann"].gaoled > sim.world.tick && sim.world.characters["brann"].bail == d.bail + d.captive * d.bail_per_coin);
    }

    // Bug: nobody left knew Alban Morina, and the Brotherhood let his spirit wait unraised (session 469).
    // The dead leave others' relations after a week, a player's character never.
    #[test]
    fn a_dead_players_character_stays_in_relations() {
        let (mut world, content) = world();
        let rel = crate::state::Relation { trust: 3, feeling: "fond".into(), note: String::new() };
        world.tick = 30 * 24;
        for (id, player) in [("aldric", false), ("brann", true)] {
            let d = world.characters.get_mut(id).unwrap();
            (d.alive, d.player, d.died) = (false, player, 0);
            world.characters.get_mut("edda").unwrap().mind.relations.insert(id.into(), rel.clone());
        }
        let dir = std::env::temp_dir();
        let mut sim = Sim::new(world, &content, &dir, &crate::brain::Scripted, 1);
        sim.daily();
        let rels = &sim.world.characters["edda"].mind.relations;
        assert!(!rels.contains_key("aldric") && rels.contains_key("brann"));
    }

    // Bug: failed night reflections and day decisions advanced and saved the world
    // despite an exhausted model quota. Initial planning must stop equally early.
    #[test]
    fn model_service_failure_never_saves_a_failed_tick_or_forgets_the_day() {
        let content_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        let content = Content::load(&content_dir).unwrap();
        let def = crate::content::load_world_def(&content_dir, &content).unwrap();
        for (start_tick, unplanned) in [(6, true), (8, false), (21, false)] {
            let dir = std::env::temp_dir().join(format!("hollowmark-quota-{}-{}", std::process::id(), rand::random::<u64>()));
            std::fs::create_dir(&dir).unwrap();
            let mut world = World::from_def(&def, &content);
            world.tick = start_tick;
            for c in world.characters.values_mut() {
                c.mind.plan = "Work on my plans.".into();
                c.asleep = false;
                c.activity = None;
            }
            let c = world.characters.get_mut("edda").unwrap();
            c.mind.today.push_back("A promise I must remember.".into());
            if unplanned {
                c.mind.plan.clear();
            }
            world.save(&dir).unwrap();
            std::fs::write(dir.join("events.jsonl"), "existing events\n").unwrap();
            let before = std::fs::read(dir.join("state.json")).unwrap();
            let mut sim = Sim::new(world, &content, &dir, &Unavailable, 2);
            let error = sim.run(1).unwrap_err();
            assert!(crate::brain::service_down(&error), "{error}");
            assert_eq!(std::fs::read(dir.join("state.json")).unwrap(), before);
            assert_eq!(std::fs::read_to_string(dir.join("events.jsonl")).unwrap(), "existing events\n");
            assert!(sim.world.characters["edda"].mind.today.iter().any(|line| line == "A promise I must remember."));
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    // Service errors in secondary calls must not become an empty conversation
    // or a refused offer while the world carries on.
    #[test]
    fn talk_and_trade_propagate_model_service_failures() {
        let (world, content) = world();
        let error = converse(&world, &content, &Unavailable, "edda", "wren", "a promise").unwrap_err();
        assert!(crate::brain::service_down(&error));
        let offer = Offer { from: "edda".into(), to: "wren".into(), give: Bag::new(), want: Bag::new(), pay_later_hours: 0, bird: false, loan: false, bribe: false };
        let error = answer(&world, &content, &Unavailable, &offer, None).unwrap_err();
        assert!(crate::brain::service_down(&error));
    }

    // Bug: Will stored 3 parched grain from his home, his day read "stored {}", and he stored it
    // 3 times more (session 939): a deposit is told by what left home and chest too.
    #[test]
    fn a_deposit_from_home_is_told_with_its_goods() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let home = w.factions[&w.characters["edda"].faction].home.clone();
        let e = w.characters.get_mut("edda").unwrap();
        e.place = home;
        e.chest.insert("salt_fish".into(), 3);
        let action = Action::Deposit { items: [("salt_fish".to_string(), 3)].into() };
        let before = held(&w, "edda", &action);
        begin(&mut w, &content, "edda", action.clone(), "", &mut log).unwrap();
        let text = moved("deposit items {}".into(), &action, &before, &held(&w, "edda", &action));
        assert_eq!(text, r#"deposit items {"items":{"salt_fish":3}}"#);
    }

    // Rule: a meeting agreed in talk is kept or broken; those who came trust each other more and
    // whoever did not come less, and is told (Sherlock waited hours for Malachias, Day 2614).
    #[test]
    fn a_meeting_kept_and_missed_moves_trust() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let place = w.characters["edda"].place.clone();
        for id in ["edda", "wren", "brann"] {
            let c = w.characters.get_mut(id).unwrap();
            (c.place, c.asleep, c.activity, c.hunger, c.thirst) = (place.clone(), false, None, 0.0, 0.0);
        }
        let put = vow(&json!({"deal": {"meet": {"place": place, "for": "drill blades"}}})).unwrap();
        strike(&mut w, &content, &mut log, "wren", "edda", &put);
        let id = w.meetings[0].id;
        strike(&mut w, &content, &mut log, "brann", "edda", &Vow::Join(id));
        assert_eq!(w.meetings[0].members, ["edda", "wren", "brann"]);
        // One meeting at a time, and both are told.
        strike(&mut w, &content, &mut log, "edda", "wren", &put);
        assert_eq!(w.meetings.len(), 1);
        assert!(w.characters["wren"].mind.today.back().is_some_and(|l| l.contains("already to meet")));
        let trust = |w: &World, a: &str, b: &str| w.characters[a].mind.relations.get(b).map_or(0, |r| r.trust);
        let (before, brann_before) = (trust(&w, "edda", "wren"), trust(&w, "edda", "brann"));
        let far = w.places.keys().find(|p| **p != place).unwrap().clone();
        let brann = w.characters.get_mut("brann").unwrap();
        (brann.place, brann.asleep) = (far, true);
        let mut sim = Sim::new(w, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        sim.meetings();
        assert!(sim.world.meetings.len() == 1, "waits for brann");
        for _ in 0..GATHER_HOURS {
            sim.world.tick += 1;
            sim.meetings();
        }
        assert!(sim.world.meetings.is_empty());
        assert_eq!(sim.world.characters["wren"].follows, "edda");
        assert_eq!(trust(&sim.world, "edda", "wren"), before + 1);
        assert_eq!(trust(&sim.world, "edda", "brann"), brann_before - 1);
        assert!(sim.world.characters["brann"].mind.today.back().is_some_and(|l| l.contains("did not come")));
        assert!(sim.world.characters["edda"].mind.today.iter().any(|l| l.contains("met you as agreed")));
    }

    // Bug: "Aye, one short paired drill now" made no meeting between two already together: 25 of 72
    // agreed in sessions 1195-1204. Agreed with nothing put forward, it is company here, now.
    #[test]
    fn agreeing_with_nothing_put_forward_is_company_now() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let place = w.characters["edda"].place.clone();
        for id in ["edda", "wren"] {
            let c = w.characters.get_mut(id).unwrap();
            (c.place, c.asleep, c.activity, c.hunger, c.thirst) = (place.clone(), false, None, 0.0, 0.0);
        }
        let (a, b) = ("edda".to_string(), "wren".to_string());
        let mut put = None;
        take_vow(&mut w, &content, &mut log, &mut put, &b, &a, "a paired drill", Some(&Vow::Accept));
        let mut sim = Sim::new(w, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        sim.meetings();
        assert!(sim.world.meetings.is_empty());
        assert_eq!(sim.world.characters["wren"].follows, "edda");
        // A meeting put back for one put forward is a yes too (Jaquki and Archeon, lab meet).
        let ask = vow(&json!({"meet": {"place": "here", "for": "drill"}})).unwrap();
        let mut put = None;
        take_vow(&mut sim.world, &content, &mut log, &mut put, &a, &b, "", Some(&ask));
        take_vow(&mut sim.world, &content, &mut log, &mut put, &b, &a, "", Some(&ask));
        assert_eq!(sim.world.meetings.last().map(|m| m.members.clone()), Some(vec![a.clone(), b.clone()]));
    }

    // Rule: a rally sends a band's members to its leader, and once there they set off with the leader
    // (Ted, Nick, Raivo and Gareth met again and again and never marched on Vel, labs muster).
    #[test]
    fn a_rallied_band_gathers_and_marches_with_its_leader() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let fid = w.characters["edda"].faction.clone();
        let foe = w.characters.values().find(|o| w.is_hostile(&o.faction, &fid)).map(|o| o.id.clone());
        let foe = foe.unwrap_or_else(|| {
            let o = w.characters.values().find(|o| o.faction != fid).unwrap().id.clone();
            let of = w.characters[&o].faction.clone();
            w.factions.get_mut(&fid).unwrap().hostile.push(of);
            o
        });
        let mate = w.characters.values().find(|o| o.id != "edda" && o.id != foe && !w.is_hostile(&o.faction, &fid)).unwrap().id.clone();
        let place = w.characters["edda"].place.clone();
        let far = w.places.keys().find(|p| **p != place && w.route(&place, p, &mate).is_some()).unwrap().clone();
        for (id, at) in [("edda", &place), (mate.as_str(), &far)] {
            let c = w.characters.get_mut(id).unwrap();
            (c.place, c.asleep, c.activity, c.alive) = (at.clone(), false, None, true);
        }
        begin(&mut w, &content, "edda", Action::Band { target: foe.clone(), join: 0, rally: false, leave: false }, "", &mut log).unwrap();
        let id = w.bands[0].id;
        begin(&mut w, &content, &mate, Action::Band { target: String::new(), join: id, rally: false, leave: false }, "", &mut log).unwrap();
        begin(&mut w, &content, "edda", Action::Band { target: String::new(), join: 0, rally: true, leave: false }, "", &mut log).unwrap();
        // Sessions 1640-1715: members left the day a rally called them, leaders broke bands as they gathered.
        let leave = Action::Band { target: String::new(), join: 0, rally: false, leave: true };
        assert!(begin(&mut w, &content, &mate, leave.clone(), "", &mut log).is_err(), "a called band holds its members");
        let mut sim = Sim::new(w, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        // Session 1311: the rally called a starving Roadman back from his food until he died.
        sim.world.characters.get_mut(&mate).unwrap().hunger = 100.0;
        sim.bands();
        assert!(sim.world.characters[&mate].activity.is_none());
        sim.world.characters.get_mut(&mate).unwrap().hunger = 0.0;
        sim.bands();
        let ends = sim.world.characters[&mate].activity.as_ref().unwrap().ends;
        let c = sim.world.characters.get_mut(&mate).unwrap();
        (c.place, c.activity) = (place.clone(), None);
        sim.world.tick = ends;
        sim.bands();
        assert!(!sim.world.bands[0].rally);
        assert_eq!(sim.world.characters[&mate].follows, "edda");
        assert!(begin(&mut sim.world, &content, "edda", leave.clone(), "", &mut log).is_err(), "a marching band holds its leader");
        assert!(!actions::choices(&sim.world, &content, "edda").iter().any(|o| o.label == "disband your band"));
        // Session 1296: gathered, the rally left Nick's list and he disbanded by its number; the march stands in.
        let foe_at = sim.world.foe_place(&foe);
        let march = actions::choices(&sim.world, &content, "edda").into_iter().find(|o| o.label.starts_with("march your band"));
        assert!(foe_at == place || march.is_some_and(|o| o.template["to"] == foe_at.as_str()));
        begin(&mut sim.world, &content, "edda", Action::Move { to: far.clone(), carry: Bag::new() }, "", &mut log).unwrap();
        assert!(matches!(&sim.world.characters[&mate].activity.as_ref().unwrap().action, Action::Move { to, .. } if *to == far));
        // Session 1335: Father Cain left his rally at the Stair for home, and Roadman was sent back down to it.
        (sim.world.bands[0].rally, sim.world.bands[0].at) = (true, place.clone());
        sim.bands();
        assert!(!sim.world.bands[0].rally);
    }

    // Rule: a gathered band goes after its foe and falls on them by itself while it would win (no band
    // struck in 40 sessions; Iven's stood "about 100%" against Rufus alone, session 1454), not when it would lose.
    #[test]
    fn a_gathered_band_hunts_its_foe_by_itself() {
        let (mut w, content) = world();
        let fid = w.characters["edda"].faction.clone();
        let foe = w.characters.values().find(|o| o.faction != fid).unwrap().id.clone();
        let place = w.characters["edda"].place.clone();
        let far = w.places.keys().find(|p| **p != place && w.route(&place, p, "edda").is_some()).unwrap().clone();
        for (id, at) in [("edda", &place), (foe.as_str(), &far)] {
            let c = w.characters.get_mut(id).unwrap();
            (c.place, c.asleep, c.activity, c.alive, c.hunger, c.thirst, c.tired) = (at.clone(), false, None, true, 0.0, 0.0, 0.0);
        }
        let tick = w.tick;
        w.bands.push(crate::state::Band { id: 1, leader: "edda".into(), target: foe.clone(), members: vec![], rally: false, at: String::new(), since: tick, march: tick + 24 });
        let mut sim = Sim::new(w, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        sim.world.characters.get_mut(&foe).unwrap().health = 100.0;
        sim.world.characters.get_mut("edda").unwrap().health = 50.0;
        if actions::hunt_odds(&sim.world, &content, &sim.world.bands[0], &[]) < actions::BAND_ODDS {
            assert!(!sim.hunt("edda"));
        }
        sim.world.characters.get_mut(&foe).unwrap().health = 1.0;
        sim.world.characters.get_mut("edda").unwrap().health = 100.0;
        assert!(sim.hunt("edda"));
        assert!(matches!(&sim.world.characters["edda"].activity.as_ref().unwrap().action, Action::Move { to, .. } if *to == far));
        let c = sim.world.characters.get_mut("edda").unwrap();
        (c.place, c.activity) = (far.clone(), None);
        assert!(sim.hunt("edda"));
        assert!(sim.world.ambushes.iter().any(|a| a.victim == foe && a.attacker == "edda"));
    }

    // Rule: a band may be raised against a beast keeping coins in its nest, and gathered goes after it
    // (the Carrion Drake held 17,819 of the Pact's coins and no band could name it, session 1676).
    #[test]
    fn a_band_hunts_a_hoarding_beast() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let place = w.characters["edda"].place.clone();
        let far = w.places.keys().find(|p| **p != place && w.route(&place, p, "edda").is_some()).unwrap().clone();
        let c = w.characters.get_mut("edda").unwrap();
        (c.asleep, c.activity, c.alive, c.hunger, c.thirst, c.tired, c.health) = (false, None, true, 0.0, 0.0, 0.0, 100.0);
        w.creatures.push(crate::state::Creature::new(777, "hare", None, &far));
        assert!(begin(&mut w, &content, "edda", Action::Band { target: "creature:777".into(), join: 0, rally: false, leave: false }, "", &mut log).is_err(), "no hoard, no band");
        // A nest of goods is a hoard too: the Sunken Cantor kept four masterworks and no coin, and no
        // band could be raised on him (sessions 2259-2262).
        w.creatures.last_mut().unwrap().carrying.insert("bread".into(), 1);
        // Session 2250: bands on the Lantern-Man named it by its option's words and failed as "no enemy".
        let named = format!("the {} at {} (12h; 1 bread)", content.wild["hare"].name, w.place_name(&far));
        let Action::Band { target, .. } = crate::actions::normalize(&w, &content, Action::Band { target: named, join: 0, rally: false, leave: false }) else { panic!() };
        assert_eq!(target, "creature:777");
        begin(&mut w, &content, "edda", Action::Band { target, join: 0, rally: false, leave: false }, "", &mut log).unwrap();
        w.bands[0].march = w.tick + 24;
        let mut sim = Sim::new(w, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        assert!(sim.hunt("edda"));
        assert!(matches!(&sim.world.characters["edda"].activity.as_ref().unwrap().action, Action::Move { to, .. } if *to == far));
    }

    // Bug: the Carrion Drake fell in the hour its band hunted it, the band outlived it to the night
    // prompt, which read "creature:<id>" as a person and panicked; the world stopped (session 1678).
    #[test]
    fn a_band_ends_when_its_beast_falls_before_the_night() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let place = w.characters["edda"].place.clone();
        let c = w.characters.get_mut("edda").unwrap();
        (c.asleep, c.activity, c.alive, c.hunger, c.thirst, c.tired, c.health) = (false, None, true, 0.0, 0.0, 0.0, 100.0);
        let mut m = crate::state::Creature::new(777, "hare", None, &place);
        m.carrying.insert(COINS.into(), 500);
        w.creatures.push(m);
        begin(&mut w, &content, "edda", Action::Band { target: "creature:777".into(), join: 0, rally: false, leave: false }, "", &mut log).unwrap();
        crate::creatures::fall(&mut w, 777);
        end_fallen_bands(&mut w, &mut log);
        assert!(w.bands.is_empty());
        view::night_prompt(&w, &content, &w.characters["edda"], false);
    }

    // Rule: a band lies in wait where its foe on the road is going, its rally there standing while
    // the leader is on the way (Bob sat at 0% at Bloodbriar and slipped out to Spice Isle by night
    // while Velora's band against him broke up, session 1542).
    #[test]
    fn a_band_rallies_where_its_foe_is_going() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let fid = w.characters["edda"].faction.clone();
        let foe = w.characters.values().find(|o| o.faction != fid && !crate::wyrm::is(o)).unwrap().id.clone();
        let place = w.characters["edda"].place.clone();
        let far = w.places.keys().find(|p| **p != place && w.route(&place, p, "edda").is_some() && w.route(&place, p, &foe).is_some()).unwrap().clone();
        for id in ["edda", foe.as_str()] {
            let c = w.characters.get_mut(id).unwrap();
            (c.place, c.asleep, c.activity, c.alive, c.hunger, c.thirst, c.tired) = (place.clone(), false, None, true, 0.0, 0.0, 0.0);
        }
        let tick = w.tick;
        w.bands.push(crate::state::Band { id: 1, leader: "edda".into(), target: foe.clone(), members: vec![], rally: false, at: String::new(), since: tick, march: 0 });
        begin(&mut w, &content, &foe, Action::Move { to: far.clone(), carry: Bag::new() }, "", &mut log).unwrap();
        assert_eq!(actions::foe_at(&w, &foe), far);
        let o = actions::choices(&w, &content, "edda").into_iter().find(|o| o.label.starts_with("rally your band at")).expect("a rally where the foe goes");
        assert_eq!(o.template["target"], far.as_str());
        begin(&mut w, &content, "edda", Action::Band { target: far.clone(), join: 0, rally: true, leave: false }, "", &mut log).unwrap();
        assert!(matches!(&w.characters["edda"].activity.as_ref().unwrap().action, Action::Move { to, .. } if *to == far));
        let mut sim = Sim::new(w, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        sim.bands();
        assert!(sim.world.bands[0].rally && sim.world.bands[0].at == far, "the leader on the way keeps the rally");
    }

    // Rule (a Brotherhood player, Nov 15 2026): a people's war plan, set before the war, takes all its
    // folk once war comes, none set on patrol; "defend" falls on an enemy on its own land only.
    #[test]
    fn a_war_plan_set_before_war_defends_home_only() {
        let (mut w, content) = world();
        let fid = w.characters["edda"].faction.clone();
        let home = w.factions[&fid].home.clone();
        let foe = w.characters.values().find(|o| o.faction != fid && !crate::wyrm::is(o)).unwrap().id.clone();
        let of = w.characters[&foe].faction.clone();
        for f in w.factions.values_mut() {
            f.hostile.clear();
        }
        for (id, hp) in [("edda", 100.0), (foe.as_str(), 5.0)] {
            let c = w.characters.get_mut(id).unwrap();
            (c.place, c.asleep, c.activity, c.alive, c.hunger, c.thirst, c.tired, c.health, c.patrol) = (home.clone(), false, None, true, 0.0, 0.0, 0.0, hp, false);
        }
        w.characters.get_mut("edda").unwrap().skills.insert("blades".into(), 10000.0);
        crate::economy::lever(&mut w, &content, &fid, "war_plan", "war=defend", &mut Log::default()).unwrap();
        let mut sim = Sim::new(w.clone(), &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        assert!(!sim.patrol("edda"), "no war yet: the plan waits");
        w.factions.get_mut(&fid).unwrap().hostile.push(of.clone());
        w.factions.get_mut(&of).unwrap().hostile.push(fid.clone());
        let far = w.places.iter().find(|(p, x)| **p != home && x.owner.as_deref() != Some(fid.as_str()) && !w.factions.values().any(|f| f.home == **p)).unwrap().0.clone();
        let mut away = w.clone();
        for id in ["edda", foe.as_str()] {
            away.characters.get_mut(id).unwrap().place = far.clone();
        }
        let mut sim = Sim::new(w, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        assert!(sim.patrol("edda"), "at home the plan falls on the enemy");
        let mut sim = Sim::new(away, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        assert!(!sim.patrol("edda"), "away from its land, defend leaves them be");
    }

    // Rule (a Brotherhood player, Nov 15 2026: each time their folk went alone they died): a patrol
    // apart first goes to where most of its people's patrol is (home on a tie), and who stands there
    // waits for it, coming within 4h, before going out.
    #[test]
    fn a_patrol_musters_before_it_goes_out() {
        let (mut w, content) = world();
        let fid = w.characters["edda"].faction.clone();
        let home = w.factions[&fid].home.clone();
        let mate = w.characters.values().find(|o| o.faction == fid && o.id != "edda").unwrap().id.clone();
        let of = w.factions.keys().find(|f| **f != fid && w.characters.values().any(|o| o.faction == **f)).unwrap().clone();
        w.factions.get_mut(&fid).unwrap().hostile.push(of.clone());
        w.factions.get_mut(&of).unwrap().hostile.push(fid.clone());
        let far = w.places.keys().find(|p| **p != home && w.route(&home, p, "edda").is_some_and(|r| r.0 <= 8) && !w.characters.values().any(|o| o.place == **p && o.faction != fid)).unwrap().clone();
        for (id, at) in [("edda", &far), (mate.as_str(), &home)] {
            let c = w.characters.get_mut(id).unwrap();
            (c.place, c.asleep, c.activity, c.alive, c.hunger, c.thirst, c.tired, c.health, c.patrol, c.hold) = (at.clone(), false, None, true, 0.0, 0.0, 0.0, 100.0, true, false);
        }
        let mut sim = Sim::new(w, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        assert!(sim.patrol("edda"));
        assert_eq!(crate::actions::bound_for(&sim.world.characters["edda"]).map(|(to, _)| to.to_string()), Some(home.clone()), "one apart musters at home");
        assert!(sim.patrol(&mate));
        assert!(matches!(sim.world.characters[&mate].activity.as_ref().map(|a| &a.action), Some(Action::Rest { .. })), "at the muster it waits for who comes");
    }

    // Rule: a band may be raised against an enemy people's store, and its leader's view and the
    // band's day hold up without a person to hunt (the Pact's aim to raid the Brotherhood's coins, session 1214).
    #[test]
    fn a_band_against_a_peoples_store_stands() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let fid = w.characters["edda"].faction.clone();
        let of = w.factions.keys().find(|f| **f != fid && crate::wyrm::of_people(&w, f).is_none()).unwrap().clone();
        w.factions.get_mut(&fid).unwrap().hostile.push(of.clone());
        let c = w.characters.get_mut("edda").unwrap();
        (c.asleep, c.activity, c.alive) = (false, None, true);
        begin(&mut w, &content, "edda", Action::Band { target: of.clone(), join: 0, rally: false, leave: false }, "", &mut log).unwrap();
        assert_eq!(w.bands.last().unwrap().target, of);
        assert!(crate::view::day_prompt(&w, &content, &w.characters["edda"], &[]).contains("You lead band"));
        let n = w.bands.len();
        let mut sim = Sim::new(w, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        sim.bands();
        assert!(sim.world.bands.len() == n && sim.world.bands.iter().any(|b| b.target == of));
    }

    // Rule: a meeting with an onward place sets off when met, its maker leading and the rest as
    // company, the same road (Ted and Nick agreed to march on Vel together and never did, session 682).
    #[test]
    fn a_meeting_with_somewhere_to_go_sets_off_together() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let place = w.characters["edda"].place.clone();
        let to = w.places.keys().find(|p| **p != place && w.route(&place, p, "edda").is_some()).unwrap().clone();
        for id in ["edda", "wren"] {
            let c = w.characters.get_mut(id).unwrap();
            (c.place, c.asleep, c.activity) = (place.clone(), false, None);
        }
        strike(&mut w, &content, &mut log, "wren", "edda", &vow(&json!({"deal": {"meet": {"place": place, "for": "march", "then": to}}})).unwrap());
        let mut sim = Sim::new(w, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        sim.meetings();
        let go = |id: &str| sim.world.characters[id].activity.as_ref().map(|a| (a.action.clone(), a.ends));
        assert!(matches!(go("edda"), Some((Action::Move { to: t, .. }, _)) if t == to));
        assert_eq!(go("edda"), go("wren"));
        assert_eq!(sim.world.characters["wren"].follows, "edda");
    }

    // Bug: two players' men never met; the first there found something of his own to do and left
    // (Oct 31 2026). The voice's gathering sends the other, holds who came, and makes them company.
    #[test]
    fn a_gathering_holds_the_first_there_and_ends_in_company() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let place = w.characters["edda"].place.clone();
        let far = w.places.keys().find(|p| **p != place && w.route(&place, p, "edda").is_some() && w.route(p, &place, "wren").is_some()).unwrap().clone();
        for (id, at) in [("edda", &place), ("wren", &far)] {
            let c = w.characters.get_mut(id).unwrap();
            (c.place, c.asleep, c.activity, c.hunger, c.thirst) = (at.clone(), false, None, 0.0, 0.0);
        }
        gather(&mut w, "edda", &["wren".into()], "", "", "raid the stair", 6, &mut log);
        let mut sim = Sim::new(w, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        sim.meetings();
        assert!(matches!(&sim.world.characters["wren"].activity.as_ref().unwrap().action, Action::Move { to, .. } if *to == place));
        let c = sim.world.characters["edda"].clone();
        assert!(begin(&mut sim.world, &content, "edda", Action::Move { to: far.clone(), carry: Bag::new() }, "", &mut sim.log).is_err());
        assert!(!actions::choices(&sim.world, &content, "edda").iter().any(|o| o.template["verb"] == "move") && c.held > 0);
        let wren = sim.world.characters.get_mut("wren").unwrap();
        (wren.place, wren.activity) = (place.clone(), None);
        sim.world.tick += 1;
        sim.meetings();
        let (e, r) = (&sim.world.characters["edda"], &sim.world.characters["wren"]);
        assert!(e.held == 0 && r.follows == "edda" && r.held == sim.world.tick + 6);
        assert!([e, r].iter().all(|c| c.whisper.as_ref().is_some_and(|w| w.text == "raid the stair")), "the purpose outlasts the gathering");
        assert!(begin(&mut sim.world, &content, "wren", Action::Move { to: far.clone(), carry: Bag::new() }, "", &mut sim.log).is_err());
        assert!(begin(&mut sim.world, &content, "edda", Action::Move { to: far.clone(), carry: Bag::new() }, "", &mut sim.log).is_ok());
        // Rule: one on the road away from the gathering's place has not come and is not held there.
        gather(&mut sim.world, "wren", &["edda".into()], "", "", "raid the stair", 6, &mut sim.log);
        sim.meetings();
        let e = &sim.world.characters["edda"];
        assert!(e.held <= sim.world.tick && !sim.world.meetings.iter().any(|m| m.came.contains(&"edda".to_string())));
        assert!(matches!(&sim.world.characters["wren"].activity.as_ref().unwrap().action, Action::Move { to, .. } if *to == far));
    }

    // Bug: Jack slept through his gathering's last hour and the rest set off without him (lab, Nov 2 2026).
    #[test]
    fn a_gathering_wakes_its_sleeping_leader_to_set_off() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let place = w.characters["edda"].place.clone();
        let far = w.places.keys().find(|p| **p != place && w.route(&place, p, "edda").is_some()).unwrap().clone();
        for id in ["edda", "wren"] {
            let c = w.characters.get_mut(id).unwrap();
            (c.place, c.asleep, c.activity, c.hunger, c.thirst) = (place.clone(), false, None, 0.0, 0.0);
        }
        gather(&mut w, "edda", &["wren".into()], "", &far, "", 6, &mut log);
        actions::collapse(&mut w, &content, "edda", &mut log);
        let mut sim = Sim::new(w, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        sim.meetings();
        let e = &sim.world.characters["edda"];
        assert!(!e.asleep && matches!(&e.activity.as_ref().unwrap().action, Action::Move { to, .. } if *to == far));
    }

    // Bug: Ilyra answered Seraphine's "wed" with "wed" four times and they were never wed (session 907).
    #[test]
    fn a_wedding_asked_back_is_a_yes() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let (a, b, ask) = ("edda".to_string(), "wren".to_string(), Vow::Wed(false));
        let mut put = None;
        take_vow(&mut w, &content, &mut log, &mut put, &a, &b, "", Some(&ask));
        assert!(w.characters["edda"].spouse.is_empty());
        take_vow(&mut w, &content, &mut log, &mut put, &b, &a, "", Some(&ask));
        assert_eq!((w.characters["edda"].spouse.as_str(), w.characters["wren"].spouse.as_str()), ("wren", "edda"));
    }

    // Rule: an oath binds only those who swore it: one brought in by a member joins it, one
    // brought into an oath the bringer is not in does not, and an oath left with one member ends.
    #[test]
    fn oaths_bind_only_the_sworn() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let put = vow(&json!({"deal": {"oath": {"name": "Night Hands", "terms": "We split every lift in halves."}}})).unwrap();
        strike(&mut w, &content, &mut log, "wren", "edda", &put);
        let id = w.oaths[0].id;
        assert_eq!(w.oaths[0].members, ["edda", "wren"]);
        strike(&mut w, &content, &mut log, "grist", "brann", &Vow::Join(id));
        strike(&mut w, &content, &mut log, "brann", "wren", &vow(&json!({"deal": {"join": format!("#{id}")}})).unwrap());
        assert_eq!(w.oaths[0].members, ["edda", "wren", "brann"]);
        // Rule: forsaken before its term, an oath is broken: the breaker's name falls and the valley hears.
        let name = w.characters["brann"].reputation;
        apply_reflection(&mut w, &content, "brann", &json!({"forsake": [id]}));
        assert!(w.characters["edda"].mind.today.back().is_some_and(|l| l.contains("BREAKS your oath")));
        assert!(w.characters["brann"].reputation < name && w.news.iter().any(|n| n.text.contains("broke the oath")));
        apply_reflection(&mut w, &content, "wren", &json!({"forsake": [id]}));
        assert!(w.oaths.is_empty());
    }

    // Bug: Nick paid Ted 200 coins for a valley steel with "give" alone and nothing was owed (session
    // 1500, chat note 254.1): a bare hand-over in talk is named a gift to both while a deal may hold it.
    #[test]
    fn a_bare_hand_over_in_talk_is_named_a_gift() {
        let (w, content) = world();
        let (a, b) = ("edda".to_string(), "wren".to_string());
        let mut lines: Vec<Line> = vec![(a.clone(), b.clone(), "Here, for the wood.".into(), Some([(COINS.to_string(), 90)].into()), None, None)];
        assert!(bare_gift(&w, &content, &lines, &a).is_some_and(|s| s.contains("You handed") && s.contains("you_give")));
        assert!(bare_gift(&w, &content, &lines, &b).is_some_and(|s| s.contains("handed you")));
        lines.push((b.clone(), a.clone(), String::new(), None, vow(&json!({"deal": {"i_give": {"wood": 6}}})), None));
        assert!(bare_gift(&w, &content, &lines, &a).is_none(), "a deal put holds it");
    }

    // Rule: a deal struck in talk is held by the engine: each side's goods become a debt due within
    // its hours, a gift pays it, and one unpaid by then is broken. Of 300 bargains struck in words
    // in w1 sessions 1287-1296, 193 were followed by nothing between the two in two days.
    #[test]
    fn a_deal_struck_in_talk_is_held_as_debts() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let place = w.characters["edda"].place.clone();
        for id in ["edda", "wren"] {
            let c = w.characters.get_mut(id).unwrap();
            (c.place, c.asleep, c.activity) = (place.clone(), false, None);
        }
        w.characters.get_mut("edda").unwrap().coins = 100;
        w.characters.get_mut("wren").unwrap().faction = "vel".into();
        let (a, b) = ("edda".to_string(), "wren".to_string());
        let ask = vow(&json!({"deal": {"i_give": {"coins": 90}, "you_give": {"wood": 6}, "within": 12}})).unwrap();
        let mut put = None;
        take_vow(&mut w, &content, &mut log, &mut put, &a, &b, "", Some(&ask));
        assert!(w.contracts.is_empty(), "nothing until taken");
        // Bug: Will and Bob put the same loaves-for-coins back to each other and never struck it (session 1302).
        let back = vow(&json!({"deal": {"i_give": {"wood": 6}, "you_give": {"coins": 90}}})).unwrap();
        take_vow(&mut w, &content, &mut log, &mut put, &b, &a, "", Some(&back));
        let owes =|w: &World, d: &str| w.contracts.iter().find(|k| k.debtor == d && k.status == Deal::Open).map(|k| k.owed.clone());
        assert_eq!(owes(&w, "edda").and_then(|o| o.get(COINS).copied()), Some(90));
        assert_eq!(owes(&w, "wren").and_then(|o| o.get("wood").copied()), Some(6));
        actions::hand_over(&mut w, &content, "edda", "wren", &[(COINS.to_string(), 90)].into(), &mut log).unwrap();
        assert!(owes(&w, "edda").is_none(), "paid by giving");
        // Rule: a creditor's counting house takes what the debtor holds; only the rest breaks.
        w.characters.get_mut("wren").unwrap().inventory = Bag::from([("wood".to_string(), 4)]);
        // An empty purse cannot pay the rest at its going price.
        let wren = w.characters.get_mut("wren").unwrap();
        (wren.coins, wren.chest) = (0, Bag::new());
        // Bug: Fuocanti's own Cancellaria took bonds for him alone (session 1632); a notary's house serves its people.
        let f = w.characters["edda"].faction.clone();
        w.places.get_mut(&place).unwrap().buildings.push(Building { id: 996, kind: "cancellaria".into(), owner: Some("wren".into()), faction: Some(f), ..Default::default() });
        assert!(w.collects("edda", &content));
        w.places.get_mut(&place).unwrap().buildings.pop();
        w.places.get_mut(&place).unwrap().buildings.push(Building { id: 997, kind: "counting_house".into(), owner: Some("edda".into()), ..Default::default() });
        let wood = w.characters["edda"].inventory.get("wood").copied().unwrap_or(0);
        let mut sim = Sim::new(w, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        sim.world.tick += 12;
        sim.contracts();
        assert_eq!(sim.world.characters["edda"].inventory.get("wood").copied().unwrap_or(0), wood + 4);
        assert!(sim.log.events.iter().any(|e| e.kind == "debt_broken" && e.actors[0] == "wren" && e.text.contains("2 wood")));
        assert!(sim.log.events.iter().any(|e| e.kind == "debt_paid" && e.actors[0] == "wren"));
        // Bug: Will paid Archeon the missing loaf after the debt broke, and nothing counted it
        // (session 1353): paid within three days, a broken debt is made good.
        let rep = sim.world.characters["wren"].reputation;
        sim.world.characters.get_mut("wren").unwrap().inventory = Bag::from([("wood".to_string(), 2)]);
        actions::hand_over(&mut sim.world, &content, "wren", "edda", &[("wood".to_string(), 2)].into(), &mut sim.log).unwrap();
        assert_eq!(sim.world.characters["wren"].reputation, rep + 4);
        assert!(sim.world.contracts.iter().all(|k| k.status == Deal::Fulfilled));
    }

    // Bug: 36 of 46 debts broken between peoples were goods the debtor never got, Mara's beeswax
    // with 4,700 coins in her purse (sessions 1900-1913): goods not given are paid at their going
    // price, wherever the two stand, and only what the purse cannot cover breaks.
    #[test]
    fn goods_owed_and_not_given_are_paid_in_coin() {
        let (mut w, content) = world();
        let price = actions::going_price(&w, &content, "wood");
        w.characters.get_mut("wren").unwrap().coins = price * 3;
        w.characters.get_mut("edda").unwrap().coins = 0;
        w.contracts.push(Contract { id: 1, debtor: "wren".into(), creditor: "edda".into(), owed: Bag::from([("wood".to_string(), 5)]), due: w.tick, status: Deal::Open });
        let mut sim = Sim::new(w, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        sim.contracts();
        assert_eq!((sim.world.characters["wren"].coins, sim.world.characters["edda"].coins), (0, price * 3));
        assert!(sim.log.events.iter().any(|e| e.kind == "debt_coin"));
        assert!(sim.log.events.iter().any(|e| e.kind == "debt_broken" && e.text.contains("(2 wood)")));
    }

    // Rule (Bob's tally, session 2194): a broken debt sold to a counting house outlives the late
    // hour, and its people take the debtor's coins at dawn till paid.
    #[test]
    fn a_sold_tally_is_dunned_past_the_late_hour() {
        let (mut w, content) = world();
        let (place, fid) = (w.characters["edda"].place.clone(), w.characters["edda"].faction.clone());
        w.places.get_mut(&place).unwrap().buildings.push(Building { id: 997, kind: "counting_house".into(), faction: Some(fid.clone()), ..Default::default() });
        w.factions.get_mut(&fid).unwrap().treasury = 100;
        w.characters.get_mut("wren").unwrap().place = place.clone();
        w.contracts.push(Contract { id: 1, debtor: "wren".into(), creditor: "edda".into(), owed: Bag::from([(COINS.to_string(), 80)]), due: w.tick, status: Deal::Broken });
        let mut log = Log::default();
        let c = w.characters["edda"].clone();
        actions::begin(&mut w, &content, "edda", actions::Action::SellDebt { debt: 1 }, "", &mut log).unwrap();
        assert_eq!((w.factions[&fid].treasury, w.characters["edda"].coins), (60, c.coins + 40));
        w.characters.get_mut("wren").unwrap().coins = 50;
        let mut sim = Sim::new(w, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        sim.world.tick = (sim.world.tick / 24 + 5) * 24 + DAWN_HOUR;
        sim.contracts();
        assert_eq!((sim.world.factions[&fid].treasury, sim.world.contracts[0].owed[COINS]), (110, 30));
    }

    // Bug: two-sided talk deals broke both ways while each side held its part (6 of 27 kept, Days
    // 5247-5273), and Bob and Nick owed each other the same 2 valley steel.
    #[test]
    fn a_swap_both_hold_changes_hands_at_once() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let place = w.characters["edda"].place.clone();
        for (id, bag) in [("edda", Bag::from([("iron_ingot".to_string(), 2)])), ("wren", Bag::from([("wood".to_string(), 6), ("iron_ingot".to_string(), 2)]))] {
            let c = w.characters.get_mut(id).unwrap();
            (c.place, c.inventory, c.coins) = (place.clone(), bag, 100);
        }
        let deal = vow(&json!({"deal": {"i_give": {"coins": 90, "iron_ingot": 2}, "you_give": {"wood": 6, "iron_ingot": 2}}})).unwrap();
        strike(&mut w, &content, &mut log, "wren", "edda", &deal);
        assert!(w.contracts.is_empty());
        assert_eq!((w.characters["edda"].coins, w.characters["wren"].coins), (10, 190));
        assert_eq!(w.characters["edda"].inventory.get("wood"), Some(&6));
        assert_eq!(w.characters["wren"].inventory.get("iron_ingot"), Some(&2));
    }

    // Bug: Corvin said his bolt-for-a-stone deal again, Seraphine took it again, and both owed
    // twice (session 1407): the same deal struck again in one hour is the one already struck.
    #[test]
    fn a_deal_said_again_is_struck_once() {
        let (mut w, content) = world();
        let mut log = Log::default();
        let deal = vow(&json!({"deal": {"i_give": {"coins": 90}, "you_give": {"wood": 6}}})).unwrap();
        // Rule: kin hold no debts (Archeon and Ted's ore ledger, session 1966).
        strike(&mut w, &content, &mut log, "wren", "edda", &deal);
        assert!(w.contracts.is_empty() && !log.events.iter().any(|e| e.kind == "deal"));
        w.characters.get_mut("wren").unwrap().faction = "vel".into();
        strike(&mut w, &content, &mut log, "wren", "edda", &deal);
        strike(&mut w, &content, &mut log, "wren", "edda", &deal);
        assert_eq!(w.contracts.len(), 2);
    }

    // Bug: Archeon handed Will 24 coins with the deal he put forward, Will took it, and the debt
    // broke unpaid an hour later (session 1304): what was handed over earlier in the talk pays it.
    #[test]
    fn coins_handed_with_a_deal_put_forward_pay_it_once_taken() {
        let (mut w, content) = world();
        let place = w.characters["edda"].place.clone();
        for id in ["edda", "wren"] {
            let c = w.characters.get_mut(id).unwrap();
            (c.place, c.asleep, c.activity) = (place.clone(), false, None);
        }
        w.characters.get_mut("edda").unwrap().coins = 100;
        w.characters.get_mut("wren").unwrap().faction = "vel".into();
        let mut sim = Sim::new(w, &content, &std::env::temp_dir(), &crate::brain::Scripted, 1);
        let ask = vow(&json!({"deal": {"i_give": {"coins": 90}, "you_give": {"wood": 6}}}));
        let lines: Vec<Line> = vec![
            ("edda".into(), "wren".into(), "Ninety for six wood, here.".into(), Some(Bag::from([(COINS.to_string(), 90)])), ask, None),
            ("wren".into(), "edda".into(), "Done.".into(), None, Some(Vow::Accept), None),
        ];
        sim.hear(&lines, "wood");
        let open = |d: &str| sim.world.contracts.iter().any(|k| k.debtor == d && k.status == Deal::Open);
        assert!(!open("edda") && open("wren"), "Edda's coins paid; Wren still owes the wood");
    }

    /// Answers every offer with a counter, and every counter with yes.
    struct Haggler;
    impl Brain for Haggler {
        fn decide(&self, _: &World, _: &Character, _: &[actions::Choice], _: &str, _: &str, _: bool) -> crate::brain::DayReply<'_> {
            (None, Err(anyhow::anyhow!("unused")))
        }
        fn reflect(&self, _: &Character, _: &str, _: &str) -> anyhow::Result<Value> {
            anyhow::bail!("unused")
        }
        fn say(&self, _: &Character, _: &str, p: &str) -> anyhow::Result<Value> {
            Ok(if p.contains("Take it or leave it") { json!({"answer": "yes"}) } else { json!({"answer": "counter", "give": {"bread": 2}, "want": {"coins": 5}}) })
        }
    }

    // Rule: a counter's terms are the answerer's side - Wren gives the bread she named and gets the coins.
    #[test]
    fn counter_offer_terms_run_the_right_way() {
        let (mut w, content) = world();
        let place = w.characters["edda"].place.clone();
        let wren = w.characters.get_mut("wren").unwrap();
        wren.place = place;
        (wren.inventory, wren.coins) = (Bag::from([("bread".into(), 2)]), 0);
        let edda = w.characters.get_mut("edda").unwrap();
        (edda.inventory, edda.coins) = (Bag::new(), 9);
        w.offers.push(Offer { from: "edda".into(), to: "wren".into(), give: Bag::from([("coins".into(), 1)]), want: Bag::from([("bread".into(), 2)]), pay_later_hours: 0, bird: false, loan: false, bribe: false });
        let mut sim = Sim::new(w, &content, &std::env::temp_dir(), &Haggler, 1);
        sim.handshakes().unwrap();
        let (e, p) = (&sim.world.characters["edda"], &sim.world.characters["wren"]);
        assert_eq!((e.coins, e.inventory.get("bread"), p.coins, p.inventory.get("bread")), (4, Some(&2), 5, None));
    }

    // Rule: a hungry person eats a cook's dish before bread, and it speeds their work for its hours
    // (easy to break: the cheapest food went first and nobody ever got the dish's effect).
    #[test]
    fn a_cooks_dish_is_eaten_first_and_feeds_the_work() {
        let (mut w, content) = world();
        let c = w.characters.get_mut("edda").unwrap();
        (c.hunger, c.inventory) = (60.0, Bag::from([("bread".into(), 2), ("pepperpot".into(), 1)]));
        auto_consume(c, &content);
        assert_eq!((c.inventory.get("pepperpot"), &c.boons), (None, &content.items["pepperpot"].boons));
        // The same for a brewer's drink before water.
        (c.thirst, c.boons, c.inventory) = (60.0, Bag::new(), Bag::from([("water".into(), 2), ("wassail".into(), 1)]));
        auto_consume(c, &content);
        assert_eq!((c.inventory.get("wassail"), &c.boons), (None, &content.items["wassail"].boons));
        // Kinds stack, the same kind does not: one already working faster eats the dish of another kind first.
        (c.hunger, c.boons, c.inventory) = (60.0, Bag::from([("work".into(), 5)]), Bag::from([("festival_cake".into(), 1), ("ration".into(), 1)]));
        auto_consume(c, &content);
        assert_eq!((c.inventory.get("ration"), c.inventory.get("festival_cake")), (None, Some(&1)));
        // Bug: the hungry drank their stout (hearty, but no food) and stayed hungry beside bread.
        (c.hunger, c.thirst, c.inventory) = (60.0, 0.0, Bag::from([("bread".into(), 1), ("wassail".into(), 1)]));
        auto_consume(c, &content);
        assert_eq!((c.inventory.get("bread"), c.inventory.get("wassail")), (None, Some(&1)));
    }

    // Bug: an event's windfall above a resource's max was cut back to the cap on load and at
    // dawn: Grey Quarry's +300 stone became 100 (session 398).
    #[test]
    fn a_windfall_above_max_outlasts_load_and_dawn() {
        let (mut w, content) = world();
        let r = w.places.values_mut().flat_map(|p| p.resources.iter_mut()).find(|r| r.def.item == "stone").unwrap();
        let big = r.def.max + 300.0;
        r.def.stock = big;
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        w.sync_rules(&crate::content::load_world_def(&dir, &content).unwrap(), &content);
        let mut sim = Sim::new(w, &content, &std::env::temp_dir(), &Haggler, 1);
        sim.daily();
        assert!(sim.world.places.values().flat_map(|p| &p.resources).any(|r| r.def.stock == big));
    }

    // Rule: a fire burns its people's store each hour until hands douse it, and another people's
    // hands warm the two peoples (wake 1475; wake 1472's fire never went live).
    #[test]
    fn a_fire_burns_the_store_until_strangers_douse_it() {
        let (mut w, content) = world();
        crate::economy::open_markets(&mut w, &mut Log::default());
        let homes: Vec<(String, String)> = w.factions.iter().filter(|(_, f)| w.markets.contains_key(&f.home)).map(|(id, f)| (id.clone(), f.home.clone())).collect();
        let ((fid, home), other) = (homes[0].clone(), homes[1].0.clone());
        let cid = w.characters.values().find(|c| c.faction == other && c.alive).unwrap().id.clone();
        w.factions.get_mut(&fid).unwrap().stockpile.insert("wood".into(), 100);
        let mut log = Log::default();
        kindle(&mut w, &fid, &home, &mut log);
        burn(&mut w, &content, &mut log);
        assert_eq!(w.factions[&fid].stockpile["wood"], 97);
        let before = w.relation(&fid, &other);
        let c = w.characters.get_mut(&cid).unwrap();
        c.place = home.clone();
        c.inventory.insert("water".into(), 100);
        // Session 1478: the Library's folk stood at home through 28 hours of fire, told of it only by the 43rd option.
        let ch = actions::choices(&w, &content, &cid);
        assert_eq!(ch[0].template["verb"], "douse");
        assert!(crate::view::day_prompt(&w, &content, &w.characters[&cid], &ch).contains("FIRE: "));
        for _ in 0..5 {
            w.characters.get_mut(&cid).unwrap().activity = None;
            actions::begin(&mut w, &content, &cid, actions::Action::Douse, "", &mut log).unwrap();
        }
        assert!(w.fires.is_empty());
        assert_eq!(w.relation(&fid, &other), before + 5);
    }

    // Rule: a storm blows down a cheap plank building battered to nothing, while stone stands
    // and a store, however flimsy, stands on with its goods (the Brotherhood's proposal, Nov 12 2026).
    #[test]
    fn a_storm_blows_down_plank_not_stone_or_stores() {
        let (mut w, content) = world();
        w.weather.storms.iter_mut().for_each(|s| s.chance = 1.0);
        let f = w.factions.keys().next().cloned();
        for p in w.places.values_mut() {
            p.buildings.clear();
        }
        let at = w.places.values_mut().next().unwrap();
        for (id, kind) in [(1, "flax_field"), (2, "well"), (3, "storehouse")] {
            at.buildings.push(Building { id, kind: kind.into(), faction: f.clone(), condition: 30.0, ..Default::default() });
        }
        // Rule: one kept above half takes a quarter (the League's new tide register blew down, tick 144672).
        at.buildings.push(Building { id: 4, kind: "flax_field".into(), faction: f.clone(), condition: 100.0, ..Default::default() });
        storm(&mut w, &content, &mut Log::default());
        let left: Vec<(&str, f32)> = w.places.values().flat_map(|p| &p.buildings).map(|b| (b.kind.as_str(), b.condition)).collect();
        assert!(left.iter().any(|(k, c)| *k == "flax_field" && *c == 90.0), "{left:?}");
        let left: Vec<(&str, f32)> = left.into_iter().filter(|(k, _)| *k != "flax_field").collect();
        assert_eq!(left.len(), 2, "{left:?}");
        assert!(left.iter().any(|(k, c)| *k == "well" && *c > 15.0) && left.iter().any(|(k, c)| *k == "storehouse" && *c == 0.0), "{left:?}");
    }
}
