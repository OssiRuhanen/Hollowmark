//! What a night may look up when it does not know how a thing is done: the players' wiki
//! (viewer/rules.md, built in) and the content's own buildings, recipes and goods. The Brotherhood
//! asked one another for the "materials" of a guard's bed for two days; a guard's berth is a
//! building's lodging (an inn 1 a level, a kennel 2), told only in a harm line they never saw (lab, Oct 29 2026).

use crate::content::Content;

const RULES: &str = include_str!("../viewer/rules.md");
/// Characters a look brings back, all queries together.
const ROOM: usize = 3000;

fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|ch: char| !ch.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase)
}

/// Stems of a query's words: no plural s, cut to the part that "lodging" and "lodge" share.
fn stems(q: &str) -> Vec<String> {
    let mut out: Vec<String> = words(q)
        .filter(|w| w.len() >= 3 && !["the", "and", "for", "how", "what", "with", "can", "get", "make", "more", "add", "one", "our", "your"].contains(&w.as_str()))
        .map(|w| {
            let w = w.strip_suffix('s').filter(|r| r.len() >= 3).unwrap_or(&w).to_string();
            let n = w.chars().count();
            if n <= 4 { w } else { w.chars().take((n - 3).max(4)).collect() }
        })
        .collect();
    out.dedup();
    out
}

/// The stems that begin a word of the text.
fn found<'a>(text: &str, stems: &'a [String]) -> Vec<&'a String> {
    let ws: Vec<String> = words(text).collect();
    stems.iter().filter(|s| ws.iter().any(|w| w.starts_with(s.as_str()))).collect()
}

fn hits(text: &str, stems: &[String]) -> usize {
    found(text, stems).len()
}

/// One thing of the content, as a line: what it costs, wants and gives.
fn building(c: &Content, id: &str) -> String {
    let d = &c.buildings[id];
    let mut s = format!("Building {} ({id}): costs {}, {}h of work", d.name, c.bag_text(&d.cost), d.work);
    if !d.requires.is_empty() {
        s += &format!(", needs {} at the place first", d.requires.iter().map(|r| c.building_name(r)).collect::<Vec<_>>().join(", "));
    }
    if d.min_skill > 0 {
        s += &format!(", building {}", d.min_skill);
    }
    for (n, what) in [(d.minion_capacity, "guards or minions"), (d.housing, "people"), (d.storage, "storage")] {
        if n > 0 {
            s += &format!(", lodges {n} {what} a level");
        }
    }
    if !d.note.is_empty() {
        s += &format!(". {}", d.note);
    }
    s
}

fn recipe(c: &Content, id: &str) -> String {
    let r = &c.recipes[id];
    let at = r.station.as_ref().map_or(String::new(), |st| format!(" at a {}", c.building_name(st)));
    format!("Recipe {id}: {} -> {} ({}h{at}, {} {})", c.bag_text(&r.inputs), c.bag_text(&r.outputs), r.hours, r.skill, r.min_skill)
}

fn item(c: &Content, id: &str) -> String {
    let made: Vec<&str> = c.recipes.iter().filter(|(_, r)| r.outputs.contains_key(id)).map(|(k, _)| k.as_str()).take(3).collect();
    let used: Vec<&str> = c.recipes.iter().filter(|(_, r)| r.inputs.contains_key(id)).map(|(k, _)| k.as_str()).take(4).collect();
    let mut s = format!("Item {} ({id}): {}", c.item_name(id), c.item_use(id));
    if !made.is_empty() {
        s += &format!("; made by {}", made.iter().map(|k| recipe(c, k)).collect::<Vec<_>>().join("; "));
    }
    if !used.is_empty() {
        s += &format!("; goes into {}", used.join(", "));
    }
    s
}

/// The content things a query names best: by id or name, else by the most of its words.
fn things(c: &Content, q: &str) -> Vec<String> {
    let norm = q.trim().to_lowercase().replace([' ', '-'], "_");
    let st = stems(q);
    let mut all: Vec<(usize, String)> = vec![];
    let mut score = |id: &str, name: &str, note: &str, line: &dyn Fn() -> String| {
        let s = if id == norm || name.to_lowercase().replace([' ', '-'], "_") == norm { 100 } else { 3 * hits(&format!("{id} {name}"), &st) + hits(note, &st) };
        if s >= 3 {
            all.push((s, line()));
        }
    };
    for (id, d) in &c.buildings {
        score(id, &d.name, &d.note, &|| building(c, id));
    }
    for id in c.recipes.keys() {
        score(id, "", "", &|| recipe(c, id));
    }
    for (id, d) in c.items.iter().filter(|(id, _)| !id.starts_with("broken_")) {
        score(id, &d.name, "", &|| item(c, id));
    }
    all.sort_by(|a, b| b.0.cmp(&a.0));
    all.into_iter().take(3).map(|(_, l)| l).collect()
}

/// The wiki's sentences that tell most of a query, a rarer word weighing more, each with the title
/// of the paragraph it stands in (two at most from one paragraph).
fn rules(q: &str) -> Vec<String> {
    let st = stems(q);
    let sentences: Vec<(&str, &str)> = RULES
        .split("\n\n")
        .flat_map(|p| {
            let title = p.strip_prefix("**").and_then(|t| t.split_once("**")).map_or("", |(t, _)| t);
            p.split(". ").map(move |s| (title, s))
        })
        .collect();
    let n = sentences.len() as f32;
    let weight: Vec<f32> = st.iter().map(|s| (n / (1.0 + sentences.iter().filter(|(_, x)| found(x, std::slice::from_ref(s)).len() > 0).count() as f32)).ln()).collect();
    let mut scored: Vec<(f32, &str, &str)> = sentences.iter().map(|(t, s)| (found(s, &st).iter().map(|f| weight[st.iter().position(|x| x == *f).unwrap()]).sum::<f32>(), *t, *s)).filter(|(w, ..)| *w > 0.0).collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out: Vec<String> = vec![];
    let mut from: Vec<&str> = vec![];
    for (_, title, s) in scored {
        if out.len() == 3 {
            break;
        }
        if from.iter().filter(|t| **t == title).count() < 2 {
            from.push(title);
            out.push(format!("Wiki{}: {}", if title.is_empty() { String::new() } else { format!(", {title}") }, s.trim().chars().take(600).collect::<String>()));
        }
    }
    out
}

/// What a night's look brings back, for up to two queries.
pub fn look(c: &Content, queries: &[String]) -> String {
    let mut out = String::new();
    for q in queries.iter().take(2) {
        out += &format!("You looked up \"{q}\":\n");
        let found: Vec<String> = things(c, q).into_iter().chain(rules(q)).collect();
        if found.is_empty() {
            out += "- nothing in the valley's lore names it\n";
        }
        for f in found {
            out += &format!("- {f}\n");
        }
    }
    out.chars().take(ROOM).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Bug: the Brotherhood asked for a guard bed's "materials" two days, not knowing a berth is a
    // building's lodging (lab, Oct 29 2026): a look for it tells which buildings lodge guards.
    #[test]
    fn a_look_for_guard_room_finds_the_lodging() {
        let content = Content::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content")).unwrap();
        let found = look(&content, &["room for more guards".into()]);
        assert!(found.contains("kennel 2"), "{found}");
    }
}
