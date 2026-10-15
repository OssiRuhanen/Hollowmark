mod actions;
mod brain;
mod content;
mod creatures;
mod events;
mod health;
mod server;
mod sim;
mod state;
mod view;

use clap::{Parser, Subcommand};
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
        /// hermes (real models) or scripted (offline, no model calls)
        #[arg(long, default_value = "hermes")]
        brain: String,
        #[arg(long, default_value = "gpt-6-luna")]
        day_model: String,
        #[arg(long, default_value = "gpt-6-astra")]
        night_model: String,
        #[arg(long, default_value_t = 16)]
        parallel: usize,
    },
    /// Print the prompt a character would see now (for tuning).
    Prompt {
        world: PathBuf,
        character: String,
        #[arg(long)]
        night: bool,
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
    },
    /// Add a group of 1-3 new characters (JSON, see docs/groups.md).
    Join { world: PathBuf, group: PathBuf },
    /// Copy a world to try something without touching the original.
    Branch { from: PathBuf, to: PathBuf },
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
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let content = content::Content::load(&cli.content)?;
    match cli.cmd {
        Cmd::New { world } => {
            if world.join("state.json").exists() {
                anyhow::bail!("{} already has a world", world.display());
            }
            std::fs::create_dir_all(&world)?;
            let def = content::load_world_def(&cli.content)?;
            let w = state::World::from_def(&def, &content);
            w.save(&world)?;
            println!("Created {} at {}", w.name, world.display());
        }
        Cmd::Run { world, ticks, brain, day_model, night_model, parallel } => {
            let w = state::World::load(&world)?;
            let hermes = brain::Hermes { day_model, night_model, reasoning_day: "low".into(), reasoning_night: "medium".into(), timeout_secs: 180 };
            let b: &dyn brain::Brain = match brain.as_str() {
                "hermes" => &hermes,
                "scripted" => &brain::Scripted,
                other => anyhow::bail!("unknown brain '{other}'"),
            };
            let mut s = sim::Sim::new(w, &content, &world, b, parallel);
            s.world.session += 1;
            let session = s.world.session;
            let start_tick = s.world.tick;
            health::mark_session(&world, session, start_tick)?;
            eprintln!("Session {session}: {ticks} ticks from {}", state::clock(start_tick));
            s.run(ticks)?;
            let report = health::report(&world, &content, Some(session))?;
            println!("{report}");
        }
        Cmd::Prompt { world, character, night } => {
            let w = state::World::load(&world)?;
            let c = w.characters.get(&character).ok_or_else(|| anyhow::anyhow!("no character '{character}'"))?;
            if night {
                println!("{}", view::night_prompt(&w, &content, c, false));
            } else {
                let ch = actions::choices(&w, &content, &character);
                println!("{}", view::day_prompt(&w, &content, c, &ch));
            }
        }
        Cmd::Lab { world, character, n, model } => {
            let w = state::World::load(&world)?;
            let c = w.characters.get(&character).ok_or_else(|| anyhow::anyhow!("no character '{character}'"))?;
            let ch = actions::choices(&w, &content, &character);
            let prompt = view::day_prompt(&w, &content, c, &ch);
            let hermes = brain::Hermes { day_model: model.clone(), night_model: model, reasoning_day: "low".into(), reasoning_night: "low".into(), timeout_secs: 180 };
            let runs: Vec<_> = std::thread::scope(|s| {
                let hs: Vec<_> = (0..n).map(|_| s.spawn(|| brain::Brain::decide(&hermes, &w, c, &ch, view::DAY_SYSTEM, &prompt))).collect();
                hs.into_iter().map(|h| h.join().unwrap()).collect()
            });
            println!("{} options, prompt {} chars\n", ch.len(), prompt.len());
            for r in runs {
                match r {
                    Ok((d, _)) => println!("- {} {}\n  \"{}\"", ch[d.choice].label, d.args, d.why),
                    Err(e) => println!("- error: {e}"),
                }
            }
        }
        Cmd::Join { world, group } => {
            let mut w = state::World::load(&world)?;
            let g: state::GroupDef = serde_json::from_str(&std::fs::read_to_string(&group)?)?;
            let ids = w.add_group(&g)?;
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
        Cmd::Health { world, session } => {
            println!("{}", health::report(&world, &content, session)?);
        }
        Cmd::Export { world, out, viewer } => {
            server::export(&world, &viewer, &out)?;
            println!("Exported to {}", out.display());
        }
        Cmd::Serve { world, port, viewer } => server::serve(&world, &viewer, port)?,
    }
    Ok(())
}
