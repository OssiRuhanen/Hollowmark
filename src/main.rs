mod actions;
mod brain;
mod codex;
mod combat;
mod content;
mod creatures;
mod economy;
mod war;
mod spy;
mod events;
mod field;
mod fog;
mod genes;
mod health;
mod lives;
mod loot;
mod lore;
mod mood;
mod server;
mod sim;
mod show;
mod site;
mod state;
mod view;
mod wyrm;

use clap::{Parser, Subcommand};
use std::io::Write;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "hollowmark", about = "A persistent fantasy world inhabited by LLM characters")]
struct Cli {
    /// Directory with items/recipes/buildings/world JSON.
    #[arg(long, global = true, default_value = "content")]
    content: PathBuf,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Create a new world directory from content/world.json.
    New { world: PathBuf },
    /// Run a session of N ticks (hours).
    Run {
        world: PathBuf,
        #[arg(long, default_value_t = 30)]
        ticks: u64,
        /// codex (models on the Codex API), hermes (models via Hermes CLI)
        /// or scripted (offline, no model calls)
        #[arg(long, default_value = "codex")]
        brain: String,
        #[arg(long, default_value = "gpt-6-luna")]
        day_model: String,
        /// A claude-* model runs through the Claude CLI, a local:* one on this machine.
        #[arg(long, default_value = "gpt-6.1-sol")]
        night_model: String,
        /// Day effort: low answers at once, higher thinks first (a local or OpenRouter teacher).
        #[arg(long, default_value = "low")]
        day_reasoning: String,
        /// Reasoning effort for night planning, including the second night model.
        #[arg(long, default_value = "medium")]
        night_reasoning: String,
        #[arg(long, default_value_t = 16)]
        parallel: usize,
        /// A second day model for a share of the characters (by id, the same each session),
        /// to compare models in one world, e.g. api:claude-haiku-5-5.
        #[arg(long, default_value = "")]
        day_model_b: String,
        #[arg(long, default_value_t = 0.0)]
        b_share: f32,
        /// The day model while the Codex week runs ahead of its pace or is spent, e.g. local:ft5000c.
        #[arg(long, default_value = "")]
        day_model_pace: String,
        /// A second night model for a share of the characters, e.g. claude-sonnet-5-5 on the Claude plan,
        /// used only while the plan has room (five hours under 60%, the week on pace).
        #[arg(long, default_value = "")]
        night_model_b: String,
        #[arg(long, default_value_t = 0.0)]
        night_b_share: f32,
        /// Codex service tier, e.g. "priority" (Fast).
        #[arg(long)]
        tier: Option<String>,
        /// Take in groups from the public mirror, then keep the mirror up to date.
        #[arg(long)]
        publish: bool,
    },
    /// Print the prompt a character would see now (for tuning).
    Prompt {
        world: PathBuf,
        character: String,
        #[arg(long)]
        night: bool,
        /// What they see as their voice says these words to them on the site (site voice).
        #[arg(long)]
        voice: Option<String>,
        /// The prompt as this variant (content/variants.json) has it, its system words first.
        #[arg(long)]
        variant: Option<String>,
    },
    /// Print the world as a people knows it, as its players see it on the site (no people: a visitor's).
    Fog {
        world: PathBuf,
        people: Option<String>,
    },
    /// Ask a character for its decision N times on the current snapshot
    /// without changing the world (prompt tuning).
    Lab {
        world: PathBuf,
        character: String,
        #[arg(long, default_value_t = 5)]
        n: usize,
        #[arg(long, default_value = "gpt-6-luna")]
        model: String,
        #[arg(long, default_value = "codex")]
        brain: String,
    },
    /// One model call for evaluations: the prompt on stdin, its JSON reply on stdout, through
    /// the transports play uses. --system is a file, or "day" for the day system prompt.
    Ask {
        model: String,
        #[arg(long, default_value = "day")]
        system: String,
        /// low asks as by day (no thinking on a local model); any other as by night.
        #[arg(long, default_value = "low")]
        reasoning: String,
    },
    /// The day model's fast evaluation (scripts/ft/eval.py). With --prompts, <world>/state.json (a
    /// backup) plays on through --trace (its session's decisions-N.jsonl) and is frozen at each of
    /// --hours where decisions are asked: <world>/h<N>/state.json and <world>/prompts.jsonl (who
    /// and when; render the prompts again with --render, as the engine that judges builds them).
    /// Otherwise JSON lines {"who", "reply"} on stdin are judged on <world> (a frozen h<N> dir) as
    /// play would act on each, (verb, wait, failed) on stdout.
    Judge {
        world: PathBuf,
        #[arg(long)]
        prompts: bool,
        /// JSON lines {"who"} on stdin -> {"who", "prompt"}: the day prompt as this engine renders it (with "other", "about", "transcript": a talk turn)
        /// on a frozen world (a prompt rendered by an older engine may number its menu otherwise).
        #[arg(long)]
        render: bool,
        #[arg(long)]
        trace: Option<PathBuf>,
        #[arg(long, value_delimiter = ',', default_value = "0")]
        hours: Vec<u64>,
    },
    /// Sign in to the Codex API once (device code) so hollowmark has its own token.
    Login,
    /// Count every character's, people's and the valley's life from the archive into reports/lives.json
    /// (done after each session; this rebuilds it by hand).
    Lives { world: PathBuf },
    /// Build the region a player group asked for (JSON: places, see logos/PROMPT.md) and admit the group.
    /// With --check only says whether it would work and changes nothing.
    Region {
        world: PathBuf,
        code: String,
        spec: String,
        #[arg(long)]
        check: bool,
    },
    /// Set off a world event between sessions (JSON: text, place, resource, stockpile, harm, beasts, blight, ground).
    /// With --check only says whether it would work and changes nothing.
    Event {
        world: PathBuf,
        event: String,
        #[arg(long)]
        check: bool,
    },
    /// Add a group of 1-3 new characters (JSON, see docs/groups.md).
    Join { world: PathBuf, group: PathBuf },
    /// Send a character away for good, as the valley does to make room (between sessions).
    Depart { world: PathBuf, character: String },
    /// Put a mailbox message into a world between sessions, as a player's would come from the site
    /// (for a world that is not published: a lab copy). Kinds as the site's: whisper, path, course,
    /// share, patrol, produce ("iron_ore=more"), stance, toward, levy, motion (JSON) and the rest.
    Mail { world: PathBuf, character: String, kind: String, text: String },
    /// Copy a world to try something without touching the original.
    Branch { from: PathBuf, to: PathBuf },
    /// The visitors' showcase the mirror gets after each session (moments and a mind, 20 sessions back).
    Show { world: PathBuf },
    /// Summarise a session (or the latest) into reports/.
    Health {
        world: PathBuf,
        #[arg(long)]
        session: Option<u64>,
    },
    /// Write the viewer plus a snapshot of the world as static files (for GitHub Pages).
    Export {
        world: PathBuf,
        out: PathBuf,
        #[arg(long, default_value = "viewer")]
        viewer: PathBuf,
    },
    /// Serve the viewer and the world's state over HTTP.
    Serve {
        world: PathBuf,
        #[arg(long, default_value_t = 8787)]
        port: u16,
        #[arg(long, default_value = "viewer")]
        viewer: PathBuf,
    },
    /// The public mirror (worker/): invite codes, groups, syncing a world.
    Site {
        #[command(subcommand)]
        cmd: SiteCmd,
    },
}

#[derive(Subcommand)]
enum SiteCmd {
    /// List invite codes, or make new ones with --new N.
    Codes {
        #[arg(long)]
        new: Option<usize>,
        /// Who the new codes are for.
        #[arg(long)]
        note: Option<String>,
    },
    /// Accounts made on the site: those waiting, with any made from the same place; let one in with
    /// --approve NAME, turn one away with --refuse NAME, open N seats for new accounts with --seats N (0 closes).
    Accounts {
        #[arg(long)]
        approve: Option<String>,
        #[arg(long)]
        refuse: Option<String>,
        #[arg(long)]
        seats: Option<u64>,
    },
    /// Feedback sent from the site, oldest first; --after N shows only what came after id N.
    Feedback {
        #[arg(long, default_value_t = 0)]
        after: u64,
    },
    /// How often each group's agent called each MCP tool, by day.
    Tools,
    /// Take submitted groups into a world now (not while it runs).
    Groups { world: PathBuf },
    /// Make this world the public one: replace the mirror with it.
    Sync { world: PathBuf },
    /// Send the mirror what changed since its last update, reports included.
    Push { world: PathBuf },
    /// Answer what players said to their own characters on the site, each as the character (the
    /// world only read; the talk reaches them through the mailbox). scripts/voice.sh runs it.
    Voice {
        world: PathBuf,
        #[arg(long, default_value = "gpt-6.1-sol")]
        model: String,
        #[arg(long, default_value = "medium")]
        reasoning: String,
    },
}

fn main() -> anyhow::Result<()> {
    // A panic ends the process with its backtrace (release builds abort): a lab's run panicked
    // on a bad chance with no trace, and its other threads kept it alive, so it was never retried (Oct 26).
    std::panic::set_hook(Box::new(|info| eprintln!("{info}\n{}", std::backtrace::Backtrace::force_capture())));
    let cli = Cli::parse();
    let content = content::Content::load(&cli.content)?;
    match cli.cmd {
        Cmd::New { world } => {
            if world.join("state.json").exists() {
                anyhow::bail!("{} already has a world", world.display());
            }
            std::fs::create_dir_all(&world)?;
            let def = content::load_world_def(&cli.content, &content)?;
            let w = state::World::from_def(&def, &content);
            w.save(&world)?;
            println!("Created {} at {}", w.name, world.display());
        }
        Cmd::Run { world, ticks, brain, day_model, night_model, day_reasoning, night_reasoning, day_model_b, b_share, day_model_pace, night_model_b, night_b_share, parallel, tier, publish } => {
            let _ = codex::LIMITS.set(world.join("limits.jsonl"));
            // Nights on the Claude plan only while it has room: Logos and the user's own sessions share it.
            let plan = if night_model_b.starts_with("claude-") { brain::claude_plan() } else { None };
            let room = plan.as_ref().is_some_and(|p| p["five_hour"].as_f64() < Some(60.0) && p["ahead"] == false);
            if !night_model_b.is_empty() {
                eprintln!("{night_model_b} for nights: {}", if room { "yes" } else { "no room" });
            }
            let night_b = Some((night_model_b.as_str(), if room || !night_model_b.starts_with("claude-") { night_b_share } else { 0.0 }));
            let mut b = brain::make(&brain, &day_model, &night_model, &day_reasoning, &night_reasoning, tier.clone(), Some((&day_model_b, b_share)), &day_model_pace, night_b)?;
            if let Ok(own) = std::fs::read_to_string(world.join("adapters.json")) {
                b.set_own(serde_json::from_str(&own)?);
            }
            let mut w = state::World::load(&world)?;
            // Check both models before intake, session bookkeeping, or any saved changes.
            b.check_ready()?;
            // The account gauge can move between sessions, when limits.jsonl sees no step.
            let week_start = codex::weekly_usage();
            let paused = world.join("MODEL_PAUSED");
            if paused.exists() {
                std::fs::remove_file(&paused)?;
            }
            w.sync_rules(&content::load_world_def(&cli.content, &content)?, &content);
            let site = if publish {
                let site = site::Site::load()?;
                let mut log = events::Log::default();
                for line in site.intake(&mut w, &content::load_world_def(&cli.content, &content)?, &mut log)? {
                    eprintln!("groups: {line}");
                }
                log.flush(&world)?;
                w.save(&world)?;
                site.send_verdicts(&mut w);
                w.save(&world)?;
                Some(site)
            } else {
                None
            };
            let mut s = sim::Sim::new(w, &content, &world, b.as_ref(), parallel);
            s.site = site;
            s.world.session += 1;
            genes::choose(&mut s.world, &content);
            // Those at home unpack as on coming home (docs/goods.md): the first session after the change
            // sets every pack right, and later ones find nothing to do.
            let home: Vec<String> = s.world.characters.values().filter(|c| c.alive && !actions::travelling(c)).map(|c| c.id.clone()).collect();
            for id in home {
                actions::unpack(&mut s.world, &content, &id, &Default::default(), &mut s.log);
            }
            let session = s.world.session;
            let start_tick = s.world.tick;
            health::mark_session(&world, session, start_tick)?;
            eprintln!("Session {session}: {ticks} ticks from {}", state::clock(start_tick));
            // Who played on the B model this session, for comparing the two afterwards.
            let on_b: Vec<String> = s.world.characters.values().filter(|c| c.alive && b_share > 0.0 && !day_model_b.is_empty() && brain::on_b(&c.id, b_share)).map(|c| c.id.clone()).collect();
            if !on_b.is_empty() {
                eprintln!("{day_model_b} plays {}", on_b.join(", "));
            }
            s.run(ticks)?;
            let usage = b.usage();
            if !usage.is_null() {
                eprintln!("tokens: {usage}");
                let mut f = std::fs::OpenOptions::new().create(true).append(true).open(world.join("usage.jsonl"))?;
                let b = if on_b.is_empty() { serde_json::Value::Null } else { serde_json::json!({"model": day_model_b, "characters": on_b}) };
                writeln!(f, "{}", serde_json::json!({
                    "session": session, "ticks": ticks, "tier": tier, "tokens": usage, "b": b, "claude_plan": plan,
                    "night_model": night_model, "night_reasoning": night_reasoning,
                    "codex_week_start": week_start, "codex_week_last": codex::weekly_usage()
                }))?;
            }
            let report = health::report(&world, &content, Some(session))?;
            println!("{report}");
            lives::write(&world, &content)?;
            // The session is played and saved: a busy mirror (fog 503s, Oct 29 2026) failed it whole, as in play it does not.
            if let Some(site) = s.site.as_mut() {
                if let Err(e) = site.push(&world, &content, true) {
                    eprintln!("publish failed: {e}");
                }
            }
        }
        Cmd::Prompt { world, character, night, voice, variant } => {
            let mut w = state::World::load(&world)?;
            w.read_hiding(&content);
            let c = w.characters.get(&character).ok_or_else(|| anyhow::anyhow!("no character '{character}'"))?;
            if let Some(id) = &variant {
                let _ = view::FORCED.set(id.clone());
            }
            let (system, prompt) = if let Some(said) = &voice {
                (view::VOICE_SYSTEM, view::voice_prompt(&w, &content, c, &[], said))
            } else if night {
                (view::NIGHT_SYSTEM, view::night_prompt(&w, &content, c, false))
            } else {
                (view::DAY_SYSTEM, view::day_prompt(&w, &content, c, &actions::choices(&w, &content, &character)))
            };
            match variant {
                Some(id) => {
                    let v = content.variants.iter().find(|v| v.id == id).ok_or_else(|| anyhow::anyhow!("no variant '{id}' in variants.json"))?;
                    let (sys, prompt) = view::with_variant(Some(v), system, prompt);
                    println!("[system] {}\n\n{prompt}", &sys[system.len()..]);
                }
                // A lineage character's own genes, as it sees them (genes.rs).
                None if voice.is_none() => {
                    let (vs, arm) = view::prompt_arm(&w, &content, c, night);
                    let (sys, prompt) = view::with_variants(&vs, system, prompt);
                    if !vs.is_empty() {
                        let what = if arm.as_deref() == Some("lineage") { "genes" } else { "dealt today" };
                        println!("[{what}: {}] {}\n", vs.iter().map(|v| v.id.as_str()).collect::<Vec<_>>().join(", "), &sys[system.len()..]);
                    }
                    println!("{prompt}")
                }
                None => println!("{prompt}"),
            }
        }
        Cmd::Fog { world, people } => {
            std::io::stdout().write_all(&site::fog_state(&world, &content, people.as_deref())?)?;
        }
        Cmd::Lab { world, character, n, model, brain } => {
            let mut w = state::World::load(&world)?;
            w.read_hiding(&content);
            let c = w.characters.get(&character).ok_or_else(|| anyhow::anyhow!("no character '{character}'"))?;
            let ch = actions::choices(&w, &content, &character);
            let prompt = view::day_prompt(&w, &content, c, &ch);
            let b = brain::make(&brain, &model, &model, "low", "low", None, None, "", None)?;
            let runs: Vec<_> = std::thread::scope(|s| {
                let hs: Vec<_> = (0..n).map(|_| s.spawn(|| b.decide(&w, c, &ch, view::DAY_SYSTEM, &prompt, false))).collect();
                hs.into_iter().map(|h| h.join().unwrap()).collect()
            });
            println!("{} options, prompt {} chars\n", ch.len(), prompt.len());
            for (_, r) in runs {
                match r {
                    Ok((d, _)) => println!("- {} {}\n  \"{}\"", ch[d.choice].label, d.args, d.why),
                    Err(e) => println!("- error: {e}"),
                }
            }
            println!("\ntokens: {}", b.usage());
        }
        Cmd::Region { world, code, spec, check } => {
            let mut w = state::World::load(&world)?;
            let i = w.region_requests.iter().position(|r| r.code == code).ok_or_else(|| anyhow::anyhow!("no region request with code {code}"))?;
            let spec: state::RegionSpec = serde_json::from_str(&spec)?;
            // Built on a copy: a group that cannot join leaves no region behind.
            let mut w2 = w.clone();
            let mut log = events::Log::default();
            let mut g = w2.region_requests.remove(i).group;
            let home = w2.add_region(&spec, &content::load_world_def(&cli.content, &content)?)?;
            g["home"] = home.clone().into();
            // The verdict reaches the mailbox with the next published session.
            let ids = site::admit(&mut w2, &g, &mut log)?;
            w2.verdicts.insert(code.clone(), site::verdict(&Ok(ids.clone())));
            if check {
                println!("would work: {} at {home}", g["name"].as_str().unwrap_or("?"));
                return Ok(());
            }
            let names: Vec<&str> = spec.places.iter().map(|p| p.name.trim()).collect();
            log.push(w2.tick, "region", Some(&home), &[], format!("Far beyond the known roads, {} settle a land of their own: {}.", g["name"].as_str().unwrap_or("newcomers"), names.join(", ")));
            w = w2;
            log.flush(&world)?;
            w.save(&world)?;
            println!("{} at {home}: {}", g["name"].as_str().unwrap_or("?"), ids.join(", "));
        }
        Cmd::Depart { world, character } => {
            let mut w = state::World::load(&world)?;
            if !w.characters.get(&character).is_some_and(|c| c.alive) {
                anyhow::bail!("no living character '{character}'");
            }
            let mut log = events::Log::default();
            let (name, place) = w.depart(&character);
            log.push(w.tick, "leave", Some(&place), &[&character], format!("{name} sets off on a long journey beyond the valley and does not return."));
            log.flush(&world)?;
            w.save(&world)?;
            println!("{name} has left the valley");
        }
        Cmd::Mail { world, character, kind, text } => {
            let mut w = state::World::load(&world)?;
            if !w.characters.get(&character).is_some_and(|c| c.alive) {
                anyhow::bail!("no living character '{character}'");
            }
            let mut log = events::Log::default();
            site::apply_message(&mut w, &content, &mut log, &kind, &character, text, "A player");
            log.flush(&world)?;
            w.save(&world)?;
            println!("{kind} put to {character}");
        }
        Cmd::Event { world, event, check } => {
            let mut w = state::World::load(&world)?;
            // An event may fall on a place this wake added to the world file.
            w.sync_rules(&content::load_world_def(&cli.content, &content)?, &content);
            let ev: actions::WorldEvent = serde_json::from_str(&event)?;
            let mut log = events::Log::default();
            let text = actions::world_event(&mut w, &content, &ev, &mut log).map_err(|e| anyhow::anyhow!(e))?;
            if check {
                println!("would work: {text}");
                return Ok(());
            }
            log.flush(&world)?;
            w.save(&world)?;
            println!("{text}");
        }
        Cmd::Join { world, group } => {
            let mut w = state::World::load(&world)?;
            let g: state::GroupDef = serde_json::from_str(&std::fs::read_to_string(&group)?)?;
            let (ids, _) = w.add_group(&g)?;
            w.save(&world)?;
            println!("{} arrive at {}: {}", g.name, w.place_name(&g.home), ids.join(", "));
        }
        Cmd::Branch { from, to } => {
            if to.exists() {
                anyhow::bail!("{} exists", to.display());
            }
            std::fs::create_dir_all(&to)?;
            for f in ["state.json", "events.jsonl", "sessions.jsonl"] {
                if from.join(f).exists() {
                    std::fs::copy(from.join(f), to.join(f))?;
                }
            }
            println!("Branched {} -> {}", from.display(), to.display());
        }
        Cmd::Show { world } => {
            println!("{}", serde_json::to_string_pretty(&show::build(&world, &state::World::load(&world)?))?);
        }
        Cmd::Health { world, session } => {
            println!("{}", health::report(&world, &content, session)?);
        }
        Cmd::Export { world, out, viewer } => {
            server::export(&world, &viewer, &cli.content, &out, &content)?;
            println!("Exported to {}", out.display());
        }
        Cmd::Serve { world, port, viewer } => server::serve(&world, &viewer, port, &content)?,
        Cmd::Ask { model, system, reasoning } => {
            let system = match system.as_str() { "day" => view::DAY_SYSTEM.to_string(), "talk" => sim::TALK_SYSTEM.to_string(), _ => std::fs::read_to_string(&system)? };
            let mut prompt = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut prompt)?;
            let b = brain::make("codex", &model, &model, "low", &reasoning, None, None, "", None)?;
            let w = state::World::from_def(&content::load_world_def(&cli.content, &content)?, &content);
            let c = w.characters.values().next().unwrap();
            let v = if reasoning == "low" { b.say(c, &system, &prompt)? } else { b.reflect(c, &system, &prompt)? };
            println!("{v}");
            eprintln!("usage {}", b.usage());
        }
        Cmd::Judge { world, prompts, render, trace, hours } => {
            let mut w = state::World::load(&world)?;
            w.read_hiding(&content);
            if prompts {
                // A backup is saved mid-hour, everyone busy, and every w1 session starts at the same
                // hour: the backup plays on through its session's recorded replies and is frozen at
                // each of `hours` (hours after it) where the day's decisions are asked.
                let b: Box<dyn brain::Brain> = match &trace {
                    Some(t) => Box::new(brain::Replay::new(t)?),
                    None => brain::make("scripted", "", "", "low", "low", None, None, "", None)?,
                };
                let tmp = world.join("tmp");
                std::fs::create_dir_all(&tmp)?;
                let mut s = sim::Sim::new(w, &content, &tmp, b.as_ref(), 8);
                let mut out = std::fs::File::create(world.join("prompts.jsonl"))?;
                for h in 0..=hours.iter().copied().max().unwrap_or(0) {
                    let first = s.until_decisions()?;
                    let ids = s.askers();
                    if hours.contains(&h) {
                        let at = format!("h{h}");
                        for id in &ids {
                            let ch = actions::choices(&s.world, &content, id);
                            writeln!(out, "{}", serde_json::json!({"at": at, "who": id, "prompt": view::day_prompt(&s.world, &content, &s.world.characters[id], &ch)}))?;
                        }
                        std::fs::create_dir_all(world.join(&at))?;
                        s.world.save(&world.join(&at))?;
                        println!("{at}: {} asked at tick {}", ids.len(), s.world.tick);
                    }
                    s.finish_hour(first, ids)?;
                }
                std::fs::remove_dir_all(&tmp)?;
            } else if render {
                for line in std::io::stdin().lines() {
                    let r: serde_json::Value = serde_json::from_str(&line?)?;
                    let who = r["who"].as_str().unwrap_or_default();
                    let c = w.characters.get(who).ok_or_else(|| anyhow::anyhow!("no character '{who}'"))?;
                    // With "other": a talk turn, opening on "about" or answering "transcript" (scripts/ft/persona.py).
                    if let Some(other) = r["other"].as_str().filter(|o| w.characters.contains_key(*o)) {
                        let lines: Vec<String> = r["transcript"].as_array().into_iter().flatten().filter_map(|l| l.as_str().map(String::from)).collect();
                        let prompt = sim::talk_prompt(&w, &content, c, other, r["about"].as_str().unwrap_or_default(), &lines, lines.is_empty(), "", None);
                        println!("{}", serde_json::json!({"who": who, "other": other, "prompt": prompt}));
                        continue;
                    }
                    println!("{}", serde_json::json!({"who": who, "prompt": view::day_prompt(&w, &content, c, &actions::choices(&w, &content, who))}));
                }
            } else {
                for line in std::io::stdin().lines() {
                    let r: serde_json::Value = serde_json::from_str(&line?)?;
                    let who = r["who"].as_str().unwrap_or_default();
                    let (verb, wait, failed) = sim::judge(&w, &content, who, r["reply"].as_str().unwrap_or_default());
                    println!("{}", serde_json::json!({"who": who, "verb": verb, "wait": wait, "failed": failed}));
                }
            }
        }
        Cmd::Login => codex::login()?,
        Cmd::Lives { world } => lives::write(&world, &content)?,
        Cmd::Site { cmd } => {
            let mut site = site::Site::load()?;
            match cmd {
                SiteCmd::Codes { new: Some(n), note } => {
                    for c in site.new_codes(n, note.as_deref())? {
                        println!("{c}");
                    }
                }
                SiteCmd::Codes { new: None, .. } => {
                    for c in site.codes()? {
                        println!("{}  {}  {}  {}  {}", c["code"].as_str().unwrap_or(""), c["name"].as_str().unwrap_or("-"), c["note"].as_str().unwrap_or("-"), c["status"].as_str().unwrap_or("unused"), c["reason"].as_str().unwrap_or(""));
                    }
                }
                SiteCmd::Accounts { approve, refuse, seats } => {
                    for (who, state) in [(approve, "open"), (refuse, "refused")] {
                        if let Some(who) = who {
                            for a in site.set_account(&who, state)? {
                                println!("{} ({}): {state}", a["name"].as_str().unwrap_or("-"), a["code"].as_str().unwrap_or(""));
                            }
                        }
                    }
                    let codes = site.codes()?;
                    let place = |c: &serde_json::Value| c["place"].as_str().unwrap_or("").to_string();
                    for c in codes.iter().filter(|c| c["state"].as_str() == Some("waiting")) {
                        let same: Vec<&str> = codes.iter().filter(|o| o["code"] != c["code"] && !place(o).is_empty() && place(o) == place(c)).map(|o| o["name"].as_str().or(o["code"].as_str()).unwrap_or("")).collect();
                        let also = if same.is_empty() { String::new() } else { format!("  ⚠ same place as {}", same.join(", ")) };
                        println!("waiting  {}  {}{also}", c["name"].as_str().unwrap_or("-"), c["code"].as_str().unwrap_or(""));
                    }
                    println!("seats open: {}", site.seats(seats)?);
                }
                SiteCmd::Feedback { after } => {
                    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs() as i64;
                    for f in site.feedback(after)? {
                        let hours = (now - f["created"].as_i64().unwrap_or(now)) / 3600;
                        let who = [f["name"].as_str(), f["code"].as_str()].into_iter().flatten().collect::<Vec<_>>().join(" / ");
                        println!("#{} {hours}h ago, {}\n{}\n", f["id"], if who.is_empty() { "anonymous" } else { &who }, f["text"].as_str().unwrap_or(""));
                    }
                }
                SiteCmd::Voice { world, model, reasoning } => {
                    let b = brain::make("codex", &model, &model, "low", &reasoning, None, None, "", None)?;
                    while let Some(m) = site.voice_next()? {
                        let id = m["id"].as_u64().unwrap_or(0);
                        let mut w = state::World::load(&world)?;
                        w.read_hiding(&content);
                        let Some(c) = m["to"].as_str().and_then(|t| w.characters.get(t)).filter(|c| c.alive) else {
                            site.voice_reply(id, None)?;
                            continue;
                        };
                        let talk: Vec<(String, String)> = m["talk"].as_array().into_iter().flatten()
                            .map(|t| (t["said"].as_str().unwrap_or("").to_string(), t["reply"].as_str().unwrap_or("").to_string())).collect();
                        let prompt = view::voice_prompt(&w, &content, c, &talk, m["said"].as_str().unwrap_or(""));
                        match b.reflect(c, view::VOICE_SYSTEM, &prompt) {
                            Ok(mut v) => {
                                sim::aside(&world, w.tick, &c.id, &mut v);
                                let say: String = v["say"].as_str().unwrap_or("").trim().chars().take(800).collect();
                                site.voice_reply(id, Some(&say).filter(|s| !s.is_empty()).map(|s| s.as_str()))?;
                                eprintln!("{} answered the voice ({})", c.id, b.usage());
                            }
                            Err(e) => {
                                eprintln!("{} could not answer: {e}", c.id);
                                site.voice_reply(id, None)?;
                            }
                        }
                    }
                }
                SiteCmd::Tools => {
                    for t in site.tools()? {
                        println!("{}  {:<28} {:<14} {}", t["day"].as_str().unwrap_or(""), t["grp"].as_str().unwrap_or(""), t["tool"].as_str().unwrap_or(""), t["n"]);
                    }
                }
                SiteCmd::Groups { world } => {
                    let mut w = state::World::load(&world)?;
                    let mut log = events::Log::default();
                    for line in site.intake(&mut w, &content::load_world_def(&cli.content, &content)?, &mut log)? {
                        println!("{line}");
                    }
                    log.flush(&world)?;
                    w.save(&world)?;
                    site.send_verdicts(&mut w);
                    w.save(&world)?;
                }
                SiteCmd::Push { world } => site.push(&world, &content, true)?,
                SiteCmd::Sync { world } => {
                    site.sync(&world, &content)?;
                    println!("Mirror now shows {}", world.display());
                }
            }
        }
    }
    Ok(())
}
