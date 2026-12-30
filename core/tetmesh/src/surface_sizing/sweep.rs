// SPDX-License-Identifier: MIT
//! The moves of the surface's points, found at the same time and the same as
//! one after another (mitcad#7201).
//!
//! The points move in the order of their numbers, and where one goes depends
//! on where its neighbours are at its turn. Found for a lot of points at a
//! time and again in order for each with a neighbour moved in between, many
//! were found twice, the second time on one thread: neighbours often have
//! numbers near each other. So a point is found once the neighbours before it have
//! moved ([`Turns`]), all such points at the same time.
//!
//! Whether a move crosses another sheet is asked once every point has its
//! place, of the surface as it is at the point's turn: the points up to it
//! where they go, those after it where they were. If none crosses, that is the
//! surface. If one does, the points after the first such are gone through in
//! order ([`Work::settle`]): what was found holds for each but those beside a
//! point that is not where it was thought to go.

use mitcad_vec3::Vec3;

use super::{Goes, Near, TRIES, Work};

/// The fewest points one task places.
const FEWEST: usize = 8;

/// The points of a surface divided so that each comes after its neighbours of
/// a lower number, and no two of a group are neighbours.
struct Turns {
    points: Vec<u32>,
    /// Where each group ends in `points`.
    ends: Vec<usize>,
}

impl Turns {
    fn new(work: &Work, rings: &[Vec<u32>]) -> Self {
        // The group of each point that has one, from 1.
        let mut group = vec![0usize; rings.len()];
        let mut ends: Vec<usize> = Vec::new();
        for (v, ring) in rings.iter().enumerate() {
            if ring.is_empty() {
                continue;
            }
            // A point after `v` has none yet.
            let last = ring
                .iter()
                .flat_map(|&t| work.triangle(t))
                .filter_map(|w| group.get(w as usize).copied())
                .max()
                .unwrap_or(0);
            group[v] = last + 1;
            if ends.len() == last {
                ends.push(0);
            }
            ends[last] += 1;
        }
        let mut next = Vec::with_capacity(ends.len());
        let mut sum = 0;
        for end in &mut ends {
            next.push(sum);
            sum += *end;
            *end = sum;
        }
        let mut points = vec![0; sum];
        for (v, &group) in group.iter().enumerate() {
            if group > 0 {
                points[next[group - 1]] = v as u32;
                next[group - 1] += 1;
            }
        }
        Self { points, ends }
    }

    fn groups(&self) -> impl Iterator<Item = &[u32]> + '_ {
        let mut from = 0;
        self.ends.iter().map(move |&end| {
            let group = &self.points[from..end];
            from = end;
            group
        })
    }
}

/// The points' moves as they were found, each as if none crossed anything.
struct Moves {
    before: Vec<Vec3>,
    after: Vec<Vec3>,
    /// Whether to ask what it crosses, for each point that goes.
    asks: Vec<Option<bool>>,
    /// The triangle it crosses.
    met: Vec<Option<u32>>,
}

impl Work {
    /// Moves the points in the order of their numbers where `goes` says (the
    /// place, and whether the triangles must be asked if they cross others),
    /// each where its triangles, `rings`, cross no other; the points moved.
    /// `goes` reads the places of the point and its neighbours only. The
    /// surface is the same on any number of threads.
    pub(super) fn sweep(&mut self, rings: &[Vec<u32>], goes: Goes<'_>) -> usize {
        let mut near = self.take_grid();
        let before = self.points.clone();
        let mut asks: Vec<Option<bool>> = vec![None; before.len()];
        let threads = fieldcraft_parallel::current_threads().max(1);
        let turns = Turns::new(self, rings);
        for group in turns.groups() {
            let grain = (group.len() / (4 * threads)).clamp(FEWEST, TRIES);
            let found = {
                let work = &*self;
                fieldcraft_parallel::map_grained(group.len(), grain, |i| goes(work, group[i]))
            };
            for (&v, found) in group.iter().zip(found) {
                if let Some((to, ask)) = found {
                    self.points[v as usize] = to;
                    asks[v as usize] = Some(ask);
                }
            }
        }
        if asks.iter().all(Option::is_none) {
            self.grid = Some(near);
            return 0;
        }
        for (t, tri) in self.triangles.iter().enumerate() {
            if one_goes(tri, &asks) {
                let was = tri.map(|w| before[w as usize]);
                near.spread(t as u32, &was, &tri.map(|w| self.point(w)));
            }
        }
        let met = {
            let (work, near, before, asks) = (&*self, &near, &before, &asks);
            fieldcraft_parallel::map_grained(before.len(), TRIES, |v| {
                if asks[v] != Some(true) {
                    return None;
                }
                let ring = &rings[v];
                // Where a point is at the turn of `v`, itself moved.
                let at = |w: u32| {
                    if w as usize <= v {
                        work.point(w)
                    } else {
                        before[w as usize]
                    }
                };
                let new: Vec<([u32; 3], [Vec3; 3])> = ring
                    .iter()
                    .map(|&t| {
                        let tri = work.triangle(t);
                        (tri, tri.map(at))
                    })
                    .collect();
                work.crossed(near, &new, ring, at, |_| true)
            })
        };
        let mut moves = Moves {
            before,
            after: Vec::new(),
            asks,
            met,
        };
        if let Some(first) = moves.met.iter().position(Option::is_some) {
            self.settle(rings, goes, first, &mut moves, &mut near);
        }
        for t in 0..self.triangles.len() {
            if one_goes(&self.triangles[t], &moves.asks) {
                self.touch(&[t as u32]);
            }
        }
        self.grid = Some(near);
        moves.asks.iter().flatten().count()
    }

    /// The moves from point `first` on, the first that crosses a triangle,
    /// one after another. A triangle is odd once a corner of it is not where
    /// it was found to go: a move that crossed nothing can cross an odd one
    /// only, and one that crossed something still does unless that is odd. A
    /// point beside one that is not where it was found to go is found again.
    fn settle(
        &mut self,
        rings: &[Vec<u32>],
        goes: Goes<'_>,
        first: usize,
        moves: &mut Moves,
        near: &mut Near,
    ) {
        moves.after = std::mem::replace(&mut self.points, moves.before.clone());
        self.points[..first].copy_from_slice(&moves.after[..first]);
        let mut again = vec![false; self.points.len()];
        let mut odd = vec![false; self.triangles.len()];
        // The odd triangles alone.
        let mut among = Near::empty(near.cell);
        for (v, ring) in rings.iter().enumerate().skip(first) {
            let id = v as u32;
            let found = if again[v] {
                goes(self, id)
            } else {
                moves.asks[v].map(|ask| (moves.after[v], ask))
            };
            let place = found.filter(|&(to, ask)| {
                let clear_of = |near: &Near| !self.crosses(near, &self.moved(id, to, ring), ring);
                match (ask, again[v], moves.met[v]) {
                    (false, ..) => true,
                    (true, true, _) => clear_of(near),
                    (true, false, None) => clear_of(&among),
                    (true, false, Some(by)) => odd[by as usize] && clear_of(near),
                }
            });
            moves.asks[v] = place.map(|(_, ask)| ask);
            let from = self.points[v];
            let to = place.map_or(from, |(to, _)| to);
            self.points[v] = to;
            let strays = to != moves.after[v];
            for &t in ring {
                let tri = self.triangle(t);
                if strays {
                    for w in tri {
                        again[w as usize] = true;
                    }
                }
                if !strays && !odd[t as usize] {
                    // In the cells it was listed in for where it goes.
                    continue;
                }
                let now = tri.map(|w| self.point(w));
                let was = tri.map(|w| if w == id { from } else { self.point(w) });
                near.moved(t, &was, &now);
                if odd[t as usize] {
                    among.moved(t, &was, &now);
                } else {
                    odd[t as usize] = true;
                    among.insert(t, &now);
                }
            }
        }
    }
}

/// Whether a corner of the triangle `tri` goes somewhere; not for one that is
/// gone.
fn one_goes(tri: &[u32; 3], asks: &[Option<bool>]) -> bool {
    tri.iter()
        .any(|&w| asks.get(w as usize).is_some_and(Option::is_some))
}
