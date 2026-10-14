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
        #[arg(long, default_value_t = 8)]
        parallel: usize,
    },
    /// Print the prompt a character would see now (for tuning).
    Prompt {
        world: PathBuf,
        character: String,
        #[arg(long)]
        night: bool,
    },
    /// Copy a world to try something without touching the original.
    Branch { from: PathBuf, to: PathBuf },
    /// Summarise a session (or the latest) into reports/.
    Health {
        world: PathBuf,
        #[arg(long)]
        session: Option<u64>,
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
        Cmd::Serve { world, port, viewer } => server::serve(&world, &viewer, port)?,
    }
    Ok(())
}
