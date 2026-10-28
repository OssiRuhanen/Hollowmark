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
    for req in server.incoming_requests() {
        let url = req.url().to_string();
        let (path, query) = url.split_once('?').unwrap_or((&url, ""));
        let body: Option<(Vec<u8>, &str)> = match path {
            // As the mirror has it: with plots in use and fighting sheets the viewer shows.
            // The keeper's whole world; with ?code=<people> as that people's players see it on the mirror,
            // with any other code as a visitor does (there are no codes here).
            "/api/state" => match query.split('&').find_map(|q| q.strip_prefix("code=")).filter(|c| !c.is_empty()) {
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
                let lines: Vec<&str> = text.lines().collect();
                // With ?code=<people>, the lines that people sees as if they stood where they stand now.
                let eyes = query.split('&').find_map(|q| q.strip_prefix("code=")).filter(|c| !c.is_empty()).and_then(|p| Some(crate::fog::Eyes::of(&crate::state::World::load(world).ok()?, Some(p))));
                let seen = |l: &&&str| eyes.as_ref().is_none_or(|e| serde_json::from_str(l).is_ok_and(|ev| e.shows(&ev)));
                let tail = lines.get(since.min(lines.len())..).unwrap_or(&[]).iter().filter(seen).copied().collect::<Vec<_>>().join(",");
                Some((format!("{{\"from\":{},\"total\":{},\"events\":[{tail}]}}", since.min(lines.len()), lines.len()).into_bytes(), "application/json"))
            }
            "/api/reports" => Some((serde_json::to_vec(&reports(world))?, "application/json")),
            "/api/books" => Some((serde_json::to_vec(&stories(world).keys().collect::<Vec<_>>())?, "application/json")),
            p if p.starts_with("/api/stories/") => p["/api/stories/".len()..].parse::<u64>().ok().and_then(|n| stories(world).remove(&n)).map(|b| serde_json::to_vec(&b)).transpose()?.map(|b| (b, "application/json")),
            "/api/lives" => Some((lives(world), "application/json")),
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

/// Sessions a book of chapters spans: 1,550 chapters (4.3 MB) in the reports filled most of the mirror's blob.
pub const BOOK: u64 = 50;

/// The chronicler's chapters, by book (session / BOOK).
pub fn stories(world: &Path) -> std::collections::BTreeMap<u64, Vec<serde_json::Value>> {
    let mut out: std::collections::BTreeMap<u64, Vec<serde_json::Value>> = Default::default();
    for v in report_files(world, true) {
        let n = v["name"].as_str().and_then(|n| n.strip_suffix(".md")?.rsplit('-').next()?.parse::<u64>().ok()).unwrap_or(0);
        out.entry(n / BOOK).or_default().push(v);
    }
    out
}

fn report_files(world: &Path, chapters: bool) -> Vec<serde_json::Value> {
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(world.join("reports")) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.ends_with(".md") && name.starts_with("chronicle-") == chapters {
                out.push(serde_json::json!({"name": name, "text": std::fs::read_to_string(e.path()).unwrap_or_default()}));
            }
        }
    }
    out.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    out
}

/// Session and Logos reports; the chapters go by book (`stories`).
pub fn reports(world: &Path) -> Vec<serde_json::Value> {
    let mut out = report_files(world, false);
    // The last 20 session reports only: with all 267 (6.3 MB) the reports passed the mirror's 8 MiB
    // a blob, and from session 270 on the viewer showed day 1001's.
    let num = |v: &serde_json::Value| v["name"].as_str().and_then(|n| n.strip_prefix("session-")?.strip_suffix(".md")?.parse::<u64>().ok());
    let mut sessions: Vec<u64> = out.iter().filter_map(num).collect();
    sessions.sort_unstable();
    let from = sessions.iter().rev().nth(19).copied().unwrap_or(0);
    out.retain(|v| num(v).is_none_or(|n| n >= from));
    out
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
    std::fs::write(out.join("api/reports"), serde_json::to_vec(&reports(world))?)?;
    let books = stories(world);
    std::fs::create_dir_all(out.join("api/stories"))?;
    std::fs::write(out.join("api/books"), serde_json::to_vec(&books.keys().collect::<Vec<_>>())?)?;
    for (n, b) in books {
        std::fs::write(out.join(format!("api/stories/{n}")), serde_json::to_vec(&b)?)?;
    }
    std::fs::write(out.join("api/lives"), lives(world))?;
    Ok(())
}
