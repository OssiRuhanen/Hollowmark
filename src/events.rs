//! Append-only event history. Written once, never read back by the game loop.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    pub tick: u64,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actors: Vec<String>,
    pub text: String,
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub data: serde_json::Value,
}

/// Events produced during one tick, flushed to `events.jsonl` at the end.
#[derive(Default)]
pub struct Log {
    pub events: Vec<Event>,
    /// Masks worn now (wearer → alias), kept by the tick loop: a line a masked one does notes it in
    /// data.masked, and the mirror shows the alias in its actors (a masked letter's sender was found
    /// by filtering the log by their real id, Oct 29, 2026).
    pub masks: BTreeMap<String, String>,
}

impl Log {
    pub fn push(&mut self, tick: u64, kind: &str, place: Option<&str>, actors: &[&str], text: String) {
        self.events.push(Event {
            tick,
            kind: kind.to_string(),
            place: place.map(str::to_string),
            actors: actors.iter().map(|s| s.to_string()).collect(),
            text,
            data: self.masked(actors),
        });
    }

    pub fn push_data(&mut self, tick: u64, kind: &str, place: Option<&str>, actors: &[&str], text: String, mut data: serde_json::Value) {
        self.push(tick, kind, place, actors, text);
        let e = self.events.last_mut().unwrap();
        if data.is_null() {
            return;
        }
        if let (Some(m), Some(d)) = (e.data.get("masked").cloned(), data.as_object_mut()) {
            d.insert("masked".into(), m);
        }
        e.data = data;
    }

    fn masked(&self, actors: &[&str]) -> serde_json::Value {
        let m: serde_json::Map<String, serde_json::Value> = actors.iter().filter_map(|a| self.masks.get(*a).map(|al| (a.to_string(), al.clone().into()))).collect();
        if m.is_empty() { serde_json::Value::Null } else { serde_json::json!({ "masked": m }) }
    }

    pub fn flush(&mut self, dir: &Path) -> anyhow::Result<()> {
        if self.events.is_empty() {
            return Ok(());
        }
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("events.jsonl"))?;
        let mut buf = Vec::new();
        for e in &self.events {
            serde_json::to_writer(&mut buf, e)?;
            buf.push(b'\n');
        }
        f.write_all(&buf)?;
        self.events.clear();
        Ok(())
    }
}
