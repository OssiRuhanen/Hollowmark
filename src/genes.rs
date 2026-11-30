//! Prompt lineages (the user, Nov 30 2026): half the folk keep their prompt variants for good, as
//! genes (two to begin with, one for the day and one for the night), by night and by day alike, where the other half are dealt anew each day (view::variant).
//! Every GENE_ROUND sessions the quarter whose days went most worse than in their last window take
//! up the genes of one of the quarter that went most better, with one gene added or dropped. A gene
//! that spreads through the lineage folk over many rounds is one the plain prompt may take up.

use crate::content::{Content, VariantDef};
use crate::state::{Character, World};
use rand::seq::SliceRandom;
use rand::Rng;
use std::collections::BTreeMap;

/// Sessions between choosings: some 170 asked decisions a character.
pub const GENE_ROUND: u64 = 10;
/// Fewer asked decisions than this in a window and one is not weighed yet.
const MIN_ASKED: u32 = 40;
/// Genes one holds at most: past it a mutation drops one.
const MAX_GENES: usize = 6;

/// Whether this character thinks with genes kept for good rather than a variant dealt each day.
pub fn lineage(id: &str) -> bool {
    id.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)) % 2 == 0
}

/// A variant can be a gene unless it won (the plain prompt holds it already) or is new view code
/// whose trial ended (its code is gone).
fn alive(v: &VariantDef) -> bool {
    !v.ended.starts_with("won") && !v.ended.starts_with("superseded") && (v.show.is_empty() || v.ended.is_empty())
}

/// The variants this character's genes put on its day's (or night's) prompt.
pub fn expressed<'a>(content: &'a Content, c: &Character, night: bool) -> Vec<&'a VariantDef> {
    c.genome.genes.iter().filter_map(|g| content.variants.iter().find(|v| v.id == *g && v.night == night && alive(v))).collect()
}

/// An asked day decision's outcome, counted toward the next choosing.
pub fn tally(c: &mut Character, failed: bool, idle: bool, deed: bool, with_others: bool) {
    if lineage(&c.id) {
        for (i, on) in [true, failed, idle, deed, with_others].into_iter().enumerate() {
            c.genome.tally[i] += on as u32;
        }
    }
}

/// Deeds and deeds with others less failed and idle, in points of a hundred.
fn score(t: &[u32; 5]) -> f32 {
    100.0 * (t[3] as f32 + t[4] as f32 - t[1] as f32 - t[2] as f32) / t[0].max(1) as f32
}

/// At a session's start: newcomers to a lineage take two genes, dead genes fall away, and every
/// GENE_ROUND sessions the choosing runs.
pub fn choose(world: &mut World, content: &Content) {
    let session = world.session;
    let pool: Vec<&str> = content.variants.iter().filter(|v| alive(v)).map(|v| v.id.as_str()).collect();
    let (days, nights): (Vec<&VariantDef>, Vec<&VariantDef>) = content.variants.iter().filter(|v| alive(v)).partition(|v| !v.night);
    if pool.is_empty() {
        return;
    }
    let mut rng = rand::thread_rng();
    let folk: Vec<String> = world.characters.values().filter(|c| c.alive && lineage(&c.id)).map(|c| c.id.clone()).collect();
    for id in &folk {
        let g = &mut world.characters.get_mut(id).unwrap().genome;
        g.genes.retain(|x| pool.contains(&x.as_str()));
        if g.since == 0 {
            // One for the day and one for the night.
            g.genes = days.choose(&mut rng).into_iter().chain(nights.choose(&mut rng)).map(|v| v.id.clone()).collect();
            g.since = session;
        }
    }
    if session % GENE_ROUND != 0 {
        return;
    }
    let mut weighed: Vec<(String, f32)> = folk.iter().filter_map(|id| {
        let g = &world.characters[id].genome;
        (g.tally[0] >= MIN_ASKED).then(|| g.last.map(|l| (id.clone(), score(&g.tally) - l))).flatten()
    }).collect();
    weighed.sort_by(|a, b| a.1.total_cmp(&b.1));
    let q = weighed.len() / 4;
    let best: Vec<String> = weighed[weighed.len() - q..].iter().map(|w| w.0.clone()).collect();
    for (id, _) in &weighed[..q] {
        let Some(from) = best.choose(&mut rng) else { break };
        let (name, mut genes) = (world.characters[from].name.clone(), world.characters[from].genome.genes.clone());
        let free: Vec<&&str> = pool.iter().filter(|p| !genes.iter().any(|g| g == **p)).collect();
        if !free.is_empty() && (genes.is_empty() || (genes.len() < MAX_GENES && rng.gen_bool(0.5))) {
            genes.push(free.choose(&mut rng).unwrap().to_string());
        } else if !genes.is_empty() {
            genes.remove(rng.gen_range(0..genes.len()));
        }
        let g = &mut world.characters.get_mut(id).unwrap().genome;
        (g.genes, g.since, g.from) = (genes, session, name);
    }
    for id in &folk {
        let g = &mut world.characters.get_mut(id).unwrap().genome;
        if g.tally[0] >= MIN_ASKED {
            (g.last, g.tally) = (Some(score(&g.tally)), [0; 5]);
        }
    }
    let mut counts: BTreeMap<String, u32> = BTreeMap::new();
    for id in &folk {
        for g in &world.characters[id].genome.genes {
            *counts.entry(g.clone()).or_default() += 1;
        }
    }
    world.gene_counts.push((session, counts));
    let n = world.gene_counts.len();
    world.gene_counts.drain(..n.saturating_sub(50));
    eprintln!("genes: {} lineage folk weighed, {q} took up a better one's genes", weighed.len());
}
