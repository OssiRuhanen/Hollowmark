//! The ground a fight is fought on: a small grid of squares, laid from the place's kind (trees in
//! a forest, bog in a marsh, a river and its ford, a settlement's buildings), and the shortest
//! way across it. The user (Nov 25 2026): a fight as a better simulation, starting squares and
//! movement, as in D&D.

use rand::{Rng, SeedableRng};

pub type Pos = (i32, i32);

/// Open ground; trees (slow, cover from shots); bog or shallows (slow); rock, wall or building
/// and deep water (no way through).
pub const OPEN: u8 = b'.';
pub const TREE: u8 = b'T';
pub const BOG: u8 = b',';
pub const ROCK: u8 = b'#';
pub const WATER: u8 = b'~';

/// Squares each side keeps clear at its edge to stand in as the fight opens.
const EDGE: i32 = 4;

#[derive(Clone, Debug)]
pub struct Field {
    pub w: i32,
    pub h: i32,
    pub ground: Vec<u8>,
}

/// Squares between two (a step aside counts as one, as in most tabletop games).
pub fn dist(a: Pos, b: Pos) -> i32 {
    (a.0 - b.0).abs().max((a.1 - b.1).abs())
}

impl Field {
    /// An open field wide enough that blades meet only in the second round (bows and spears
    /// strike first), and tall enough for each side in two ranks of two columns.
    pub fn open(per_side: usize) -> Field {
        let (w, h) = (17, ((per_side as i32 + 3) / 4 * 2 + 1).clamp(9, 19));
        Field { w, h, ground: vec![OPEN; (w * h) as usize] }
    }

    pub fn at(&self, p: Pos) -> u8 {
        if p.0 < 0 || p.1 < 0 || p.0 >= self.w || p.1 >= self.h { ROCK } else { self.ground[(p.1 * self.w + p.0) as usize] }
    }

    fn set(&mut self, p: Pos, c: u8) {
        if p.0 >= EDGE && p.0 < self.w - EDGE && p.1 >= 0 && p.1 < self.h {
            self.ground[(p.1 * self.w + p.0) as usize] = c;
        }
    }

    /// Steps it takes to enter a square, None where none can go.
    pub fn cost(&self, p: Pos) -> Option<u32> {
        match self.at(p) {
            ROCK | WATER => None,
            TREE | BOG => Some(2),
            _ => Some(1),
        }
    }

    /// The ground of a place by its kind, the same each time for the same place; the edges where
    /// the sides stand stay open. `buildings`: how many stand there (a settlement's streets).
    pub fn lay(&mut self, kind: &str, name: &str, buildings: usize) {
        let mut rng = rand::rngs::StdRng::seed_from_u64(name.bytes().fold(1469598103934665603u64, |h, b| (h ^ b as u64).wrapping_mul(1099511628211)));
        let (w, h) = (self.w, self.h);
        let scatter = |f: &mut Field, c: u8, share: f64, rng: &mut rand::rngs::StdRng| {
            for y in 0..h {
                for x in EDGE..w - EDGE {
                    if rng.gen_bool(share) {
                        f.set((x, y), c);
                    }
                }
            }
        };
        match kind {
            "forest" | "lair" => scatter(self, TREE, 0.15, &mut rng),
            "deepwood" | "grove" => scatter(self, TREE, 0.25, &mut rng),
            "bog" | "marsh" => {
                scatter(self, BOG, 0.3, &mut rng);
                scatter(self, WATER, 0.05, &mut rng);
            }
            "crag" | "quarry" | "mine" | "volcano" | "crater" | "pipe" => scatter(self, ROCK, 0.12, &mut rng),
            "barrow" | "queensbarrow" | "ruin" | "ruins" | "grave" | "necropolis" | "battlefield" | "abbey" | "altar" | "wreck" => {
                scatter(self, ROCK, 0.07, &mut rng);
                scatter(self, TREE, 0.04, &mut rng);
            }
            // A river down the middle, crossed only at a ford of shallows.
            "ford" | "weir" | "lowwater" | "burn" => {
                let (x, ford) = (w / 2, rng.gen_range(1..h - 3));
                for y in 0..h {
                    let c = if (ford..ford + 3).contains(&y) { BOG } else { WATER };
                    self.set((x, y), c);
                    self.set((x + 1, y), c);
                }
            }
            // The water's edge along one side, shallows before it.
            "lake" | "coast" | "strand" | "reef" | "isle" | "port" => {
                let top = rng.gen_bool(0.5);
                for x in EDGE..w - EDGE {
                    let (deep, shallow) = if top { (0, 1) } else { (h - 1, h - 2) };
                    self.set((x, deep), WATER);
                    if rng.gen_bool(0.6) {
                        self.set((x, shallow), BOG);
                    }
                }
            }
            _ => scatter(self, TREE, 0.03, &mut rng),
        }
        // A settlement's buildings stand as blocks with lanes between.
        for _ in 0..buildings.min(6) {
            let (x, y) = (rng.gen_range(EDGE..w - EDGE - 1), rng.gen_range(0..h - 1));
            for p in [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)] {
                self.set(p, ROCK);
            }
        }
    }

    /// The ground as rows of letters, for the site's replay.
    pub fn rows(&self) -> Vec<String> {
        self.ground.chunks(self.w as usize).map(|r| String::from_utf8_lossy(r).into_owned()).collect()
    }

    /// The way from `from` to the nearest square within `reach` of `to`, or failing that to the
    /// square nearest it that can be reached, through squares `free` lets one stand in; each
    /// square entered with what it cost so far. Squares cost 1 or 2, so a bucket queue suffices.
    pub fn way(&self, from: Pos, to: Pos, reach: i32, free: impl Fn(Pos) -> bool) -> Vec<(Pos, u32)> {
        let n = (self.w * self.h) as usize;
        let idx = |p: Pos| (p.1 * self.w + p.0) as usize;
        let mut cost = vec![u32::MAX; n];
        let mut prev = vec![usize::MAX; n];
        let mut buckets: Vec<Vec<Pos>> = vec![vec![from]];
        cost[idx(from)] = 0;
        let key = |p: Pos, c: u32| ((dist(p, to) - reach).max(0), c);
        let (mut best, mut best_key) = (from, key(from, 0));
        let mut c = 0;
        // Squares cost more the farther out, so the first one within reach found is the nearest.
        while c < buckets.len() && best_key.0 > 0 {
            while let Some(p) = buckets[c].pop() {
                if cost[idx(p)] != c as u32 {
                    continue;
                }
                if key(p, c as u32) < best_key {
                    (best, best_key) = (p, key(p, c as u32));
                }
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                    let q = (p.0 + dx, p.1 + dy);
                    let Some(step) = self.cost(q) else { continue };
                    if !free(q) {
                        continue;
                    }
                    let nc = c as u32 + step;
                    if nc < cost[idx(q)] {
                        cost[idx(q)] = nc;
                        prev[idx(q)] = idx(p);
                        if buckets.len() <= nc as usize {
                            buckets.resize(nc as usize + 1, vec![]);
                        }
                        buckets[nc as usize].push(q);
                    }
                }
            }
            c += 1;
        }
        let mut path = vec![];
        let mut at = idx(best);
        while at != idx(from) {
            let p = ((at as i32) % self.w, (at as i32) / self.w);
            path.push((p, cost[at]));
            at = prev[at];
        }
        path.reverse();
        path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Rule: a river is crossed only at its ford, and the way there goes round the water.
    #[test]
    fn the_way_goes_round_water_to_the_ford() {
        let mut f = Field::open(2);
        f.lay("ford", "Old Ford", 0);
        let way = f.way((2, 0), (14, 0), 1, |_| true);
        assert_eq!(dist(way.last().unwrap().0, (14, 0)), 1);
        assert!(way.iter().all(|(p, _)| f.at(*p) != WATER));
        assert!(way.iter().any(|(p, _)| f.at(*p) == BOG), "it crossed at the ford");
    }
}
