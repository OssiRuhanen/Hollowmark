//! Minimal HTTP server: the viewer's static files plus read-only world data.

use std::path::Path;
use tiny_http::{Header, Response, Server};

fn mime(path: &str) -> &'static str {
    match path.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json",
        Some("svg") => "image/svg+xml",
        _ => "text/plain; charset=utf-8",
    }
}

pub fn serve(world: &Path, viewer: &Path, port: u16, content: &crate::content::Content) -> anyhow::Result<()> {
    let server = Server::http(("127.0.0.1", port)).map_err(|e| anyhow::anyhow!("{e}"))?;
    eprintln!("Viewer at http://127.0.0.1:{port}/");
    for mut req in server.incoming_requests() {
        let url = req.url().to_string();
        let (path, query) = url.split_once('?').unwrap_or((&url, ""));
        let posted = (*req.method() == tiny_http::Method::Post).then(|| {
            let mut s = String::new();
            let _ = std::io::Read::read_to_string(&mut std::io::Read::take(req.as_reader(), 20_000), &mut s);
            s
        });
        let arg = |k: &str| query.split('&').find_map(|q| q.strip_prefix(k)?.strip_prefix('=')).filter(|c| !c.is_empty());
        // Whose eyes: a people's id as the code, or the keeper's ("keeper") looking as one (&as=), else the whole valley.
        let eyes = match arg("code") { Some("keeper") => arg("as"), c => c };
        let body: Option<(Vec<u8>, &str)> = match path {
            // As the mirror has it: with plots in use and fighting sheets the viewer shows.
            // The keeper's whole world; with ?code=<people> as that people's players see it on the mirror,
            // with any other code as a visitor does (there are no codes here).
            "/api/state" => match eyes {
                Some(p) => crate::site::fog_state(world, content, Some(p)),
                None => crate::site::public_state(world, content),
            }
            .ok()
            .map(|b| (b, "application/json")),
            // /api/log: content blockers drop paths like /api/events as analytics.
            "/api/log" | "/api/events" => {
                // ?since=<line number>: events appended after that many lines.
                let since: usize = query.split('&').find_map(|q| q.strip_prefix("since=")?.parse().ok()).unwrap_or(0);
                let text = std::fs::read_to_string(world.join("events.jsonl")).unwrap_or_default();
                let mut lines: Vec<&str> = text.lines().collect();
                // ?until=<line number>: the page ends there (the viewer's "Older", up to the lines it holds).
                if let Some(until) = query.split('&').find_map(|q| q.strip_prefix("until=")?.parse::<usize>().ok()) {
                    lines.truncate(until);
                }
                // With ?code=<people>, the lines that people sees as if they stood where they stand now.
                let eyes = eyes.and_then(|p| {
                    let mut w = crate::state::World::load(world).ok()?;
                    w.read_hiding(content);
                    Some(crate::fog::Eyes::of(&w, Some(p)))
                });
                let seen = |l: &&&str| eyes.as_ref().is_none_or(|e| serde_json::from_str(l).is_ok_and(|ev| e.shows(&ev)));
                let tail = lines.get(since.min(lines.len())..).unwrap_or(&[]).iter().filter(seen).copied().collect::<Vec<_>>().join(",");
                Some((format!("{{\"from\":{},\"total\":{},\"events\":[{tail}]}}", since.min(lines.len()), lines.len()).into_bytes(), "application/json"))
            }
            // A world played here has no mirror: a people's id is its players' code, "keeper" the keeper's, and
            // what they send waits in mail.jsonl for the next hour played (site::local_mail).
            p if p.starts_with("/api/groups/") => Some((serde_json::to_vec(&local_group(world, &p[12..]))?, "application/json")),
            "/api/messages" if posted.is_some() => Some((serde_json::to_vec(&local_message(world, posted.as_deref().unwrap_or("")))?, "application/json")),
            "/api/reports" => Some((serde_json::to_vec(&reports(world, true))?, "application/json")),
            "/api/lives" => Some((lives(world), "application/json")),
            "/api/show" => crate::state::World::load(world).ok().map(|w| (serde_json::to_vec(&crate::show::build(world, &w)).unwrap_or_default(), "application/json")),
            _ => {
                let rel = if path == "/" { "index.html" } else { path.trim_start_matches('/') };
                if rel.contains("..") {
                    None
                } else {
                    // The wiki reads the content files beside the viewer.
                    std::fs::read(viewer.join(rel)).or_else(|_| std::fs::read(viewer.parent().unwrap_or(viewer).join(rel))).ok().map(|b| (b, mime(rel)))
                }
            }
        };
        let resp = match body {
            Some((b, ct)) => Response::from_data(b)
                .with_header(Header::from_bytes("Content-Type", ct).unwrap())
                .with_header(Header::from_bytes("Cache-Control", "no-store").unwrap())
                .boxed(),
            None => Response::from_string("not found").with_status_code(404).boxed(),
        };
        let _ = req.respond(resp);
    }
    Ok(())
}

fn local_group(world: &Path, code: &str) -> serde_json::Value {
    let Ok(w) = crate::state::World::load(world) else { return serde_json::json!({"status": "unknown"}) };
    if code == "keeper" {
        return serde_json::json!({"status": "accepted", "keeper": true, "group": {"name": "the keeper"}, "ids": [], "founders": []});
    }
    let Some(f) = w.factions.get(code) else { return serde_json::json!({"status": "unknown"}) };
    let ids: Vec<&String> = w.characters.values().filter(|c| c.faction == code).map(|c| &c.id).collect();
    let voice: Vec<&String> = w.characters.values().filter(|c| c.faction == code && c.alive).map(|c| &c.id).take(1).collect();
    serde_json::json!({"status": "accepted", "group": {"name": f.name}, "ids": ids, "founders": voice})
}

/// A message from the viewer, kept only when it is for one of the sender's own (the keeper's for anyone).
fn local_message(world: &Path, body: &str) -> serde_json::Value {
    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    let (code, to) = (v["code"].as_str().unwrap_or(""), v["to"].as_str().unwrap_or(""));
    let Ok(w) = crate::state::World::load(world) else { return serde_json::json!({"error": "no world"}) };
    if !w.characters.get(to).is_some_and(|c| code == "keeper" || c.faction == code) {
        return serde_json::json!({"error": "not one of yours"});
    }
    let line = serde_json::json!({"kind": v["kind"], "to": to, "text": v["text"]}).to_string() + "\n";
    match std::fs::OpenOptions::new().create(true).append(true).open(world.join("mail.jsonl")).and_then(|mut f| std::io::Write::write_all(&mut f, line.as_bytes())) {
        Ok(()) => serde_json::json!({"ok": true}),
        Err(e) => serde_json::json!({"error": e.to_string()}),
    }
}

/// The mirror gets only Logos reports. Local views also get the last 20 session reports.
/// Choose by name before opening any files, since the archive grows every session.
pub fn reports(world: &Path, include_sessions: bool) -> Vec<serde_json::Value> {
    let Ok(rd) = std::fs::read_dir(world.join("reports")) else { return vec![] };
    let mut files = vec![];
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.ends_with(".md") && !name.starts_with("chronicle-") && (include_sessions || !name.starts_with("session-")) {
            files.push((name, e.path()));
        }
    }
    let num = |name: &str| name.strip_prefix("session-")?.strip_suffix(".md")?.parse::<u64>().ok();
    let mut sessions: Vec<u64> = files.iter().filter_map(|(name, _)| num(name)).collect();
    sessions.sort_unstable();
    let from = sessions.iter().rev().nth(19).copied().unwrap_or(0);
    files.retain(|(name, _)| num(name).is_none_or(|n| n >= from));
    files.sort_unstable();
    files.into_iter().map(|(name, path)| serde_json::json!({"name": name, "text": std::fs::read_to_string(path).unwrap_or_default()})).collect()
}

/// Every life counted after the last session (lives.rs), or null before the first.
pub fn lives(world: &Path) -> Vec<u8> {
    std::fs::read(world.join("reports/lives.json")).unwrap_or_else(|_| b"null".to_vec())
}

/// Write the viewer and a snapshot of the world as static files (GitHub Pages).
pub fn export(world: &Path, viewer: &Path, content_dir: &Path, out: &Path, content: &crate::content::Content) -> anyhow::Result<()> {
    std::fs::create_dir_all(out.join("api"))?;
    std::fs::create_dir_all(out.join("content"))?;
    // The whole viewer, and the content its wiki and map read: a list of five files left out the map.
    for e in std::fs::read_dir(viewer)?.flatten() {
        std::fs::copy(e.path(), out.join(e.file_name()))?;
    }
    for e in std::fs::read_dir(content_dir)?.flatten() {
        std::fs::copy(e.path(), out.join("content").join(e.file_name()))?;
    }
    std::fs::write(out.join("api/state"), crate::site::public_state(world, content)?)?;
    let text = std::fs::read_to_string(world.join("events.jsonl")).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    std::fs::write(out.join("api/log"), format!("{{\"from\":0,\"total\":{},\"events\":[{}]}}", lines.len(), lines.join(",")))?;
    std::fs::write(out.join("api/reports"), serde_json::to_vec(&reports(world, true))?)?;
    std::fs::write(out.join("api/lives"), lives(world))?;
    Ok(())
}

#[test]
fn session_reports_stay_local_and_the_last_twenty_are_chosen_by_number() {
    let dir = std::env::temp_dir().join(format!("hollowmark-reports-{}", std::process::id()));
    let path = dir.join("reports");
    std::fs::create_dir_all(&path).unwrap();
    std::fs::write(path.join("logos.md"), "public").unwrap();
    for n in 9..=29 {
        std::fs::write(path.join(format!("session-{n}.md")), "local").unwrap();
    }
    let local = reports(&dir, true);
    let public = reports(&dir, false);
    std::fs::remove_dir_all(dir).ok();
    assert_eq!(public, vec![serde_json::json!({"name": "logos.md", "text": "public"})]);
    assert_eq!(local.len(), 21);
    assert!(local.iter().all(|r| r["name"] != "session-9.md"));
}
