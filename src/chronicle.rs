//! The chronicler: after a session, a slow model writes one chapter for each
//! player group about its own characters, read from the event archive after
//! play (never during it). Chapters land in reports/ as
//! chronicle-<faction>-<session>.md and reach the viewer with the reports.

use crate::brain::Call;
use crate::events::Event;
use crate::state::{Character, World, clock};
use std::collections::BTreeMap;
use std::path::Path;

const SYSTEM: &str = "You are the chronicler of Hollowmark, a living fantasy valley. You turn a log of what really happened into one chapter of a chronicle about a few of its people: vivid, warm or grim as the events demand, in plain English prose, past tense, third person. Never invent outcomes the log does not show; small sensory detail and inner life are yours to add. Write 300-500 words. Start with one line: '# <chapter title>'.";

/// Write the chapters of the last session that are still missing.
pub fn write(dir: &Path, model: &str) -> anyhow::Result<()> {
    let world = World::load(dir)?;
    let sessions = std::fs::read_to_string(dir.join("sessions.jsonl"))?;
    let last: serde_json::Value = serde_json::from_str(sessions.lines().last().unwrap_or("{}"))?;
    let (session, start) = (last["session"].as_u64().unwrap_or(0), last["start_tick"].as_u64().unwrap_or(0));
    let events: Vec<Event> = std::fs::read_to_string(dir.join("events.jsonl"))?
        .lines()
        .filter_map(|l| serde_json::from_str::<Event>(l).ok())
        .filter(|e| e.tick > start)
        .collect();
    // A player's group, or the one character they sent.
    let mut groups: BTreeMap<&str, Vec<&Character>> = BTreeMap::new();
    for c in world.characters.values().filter(|c| c.player) {
        groups.entry(&c.faction).or_default().push(c);
    }
    let codex = crate::codex::Codex::new(None);
    for (fid, people) in groups {
        let path = dir.join("reports").join(format!("chronicle-{fid}-{session}.md"));
        if path.exists() {
            continue;
        }
        let ids: Vec<&str> = people.iter().map(|c| c.id.as_str()).collect();
        let lines: Vec<String> = events
            .iter()
            .filter(|e| e.actors.iter().any(|a| ids.contains(&a.as_str())) || e.data.get("news_for").and_then(|v| v.as_str()) == Some(fid))
            .map(|e| format!("{} {}", clock(e.tick), e.text))
            .collect();
        if lines.is_empty() {
            continue;
        }
        let lines = &lines[lines.len().saturating_sub(500)..];
        let who: Vec<String> = people.iter().map(|c| format!("- {} [{}]: {}{}", c.name, c.id, c.persona, if c.alive { "" } else { " (now dead)" })).collect();
        let before = (1..session)
            .rev()
            .find_map(|n| std::fs::read_to_string(dir.join("reports").join(format!("chronicle-{fid}-{n}.md"))).ok())
            .map(|t| format!("The previous chapter ended:\n{}\n\n", t.chars().rev().take(1500).collect::<Vec<_>>().into_iter().rev().collect::<String>()))
            .unwrap_or_default();
        let faction = world.factions.get(fid).map_or(fid.to_string(), |f| f.name.clone());
        let prompt = format!(
            "The chronicle follows these people of {faction}:\n{}\n\n{before}What happened from {} to {}:\n{}\n\nWrite the next chapter.",
            who.join("\n"),
            clock(start),
            clock(world.tick),
            lines.join("\n")
        );
        match codex.call(model, "high", SYSTEM, &prompt) {
            Ok(text) => std::fs::write(&path, text.trim())?,
            Err(e) => eprintln!("chronicle for {fid} failed: {e}"),
        }
    }
    Ok(())
}
