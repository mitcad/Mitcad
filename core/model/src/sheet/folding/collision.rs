// SPDX-License-Identifier: MIT
//! Where a folding sheet first runs into itself (mitcad#6759).
//!
//! The walls are moved as the stages move them. Each is taken a hundredth
//! of a millimetre in from its surfaces and free edges, so that walls that
//! only touch or slide along each other (a closed corner without a gap, a
//! hem pressed flat) pass. Within a step the parts of the sheet that hold
//! still among themselves are rigid pieces, the folds that turn are pieces
//! that change; two pieces can only meet when the way they can have come
//! since they were last looked at is as long as the gap they had then
//! (conservative advancement), so a pair is looked at again just before
//! that and none is passed over. Pieces that slide close along each other
//! are looked at every [`LEAST_MOVE`]. The first pair found crossing is
//! halved down to where it began.
//!
//! Only the sheet itself is looked at: no punch, die or back gauge.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

use mitcad_vec3::{Vec3 as V3, add, distance, scale};

use super::mesh::Outline;
use super::{FoldingPlan, Map, Material, Progress, Stage, inverted, turning};
use crate::mesh_tools::bvh::{Bvh, Nearest};
use crate::monitor::Cancelled;
use crate::sheet::*;

/// How far in from its surfaces and free edges a wall is looked at, mm; a
/// tenth of a thinner sheet.
const INSET: f64 = 0.01;
/// The least way (mm) two pieces come nearer between two looks at them.
const LEAST_MOVE: f64 = 0.05;
/// Gaps up to this are none.
const TOUCH: f64 = 1e-9;
const HALVINGS: usize = 40;

/// One of the two places of the sheet that meet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CollisionPlace {
    pub domain: SheetDomainRef,
    /// The domain as the stages' drawing numbers it
    /// ([`super::StageMesh::owners`]).
    pub owner: usize,
}

/// The first stage at which the sheet runs into itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Collision {
    pub progress: Progress,
    /// The step under way and its share; none when all fold together.
    pub step: Option<(usize, f64)>,
    pub places: [CollisionPlace; 2],
    /// Where they meet, at that stage.
    pub at: V3,
}

/// A domain's walls, a little in from its surfaces.
struct Skin {
    points: Vec<Material>,
    triangles: Vec<[u32; 3]>,
}

/// What moves as one within a step: domains that hold still among
/// themselves, or one that turns.
struct Piece {
    domains: Vec<usize>,
    turns: bool,
    /// The triangles' tree where the step starts, each triangle with its
    /// domain and the least and greatest `u` of its chart points.
    tree: Bvh,
    own: Vec<(usize, [f64; 2])>,
    /// Its largest extent where the step starts, mm.
    size: f64,
}

struct Pair {
    a: usize,
    b: usize,
    /// How much nearer the two can come over the whole step, mm.
    way: f64,
}

/// Of each triangle its domain and the least and greatest `u` of its corners.
type DomainSpans = Vec<(usize, [f64; 2])>;

/// How two domains that share a seam are left out of the search: the end
/// (`u`) of the bend's strip they meet at.
type Seams = BTreeMap<(usize, usize), f64>;

fn extent(points: impl Iterator<Item = V3>) -> f64 {
    let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in points {
        for k in 0..3 {
            min[k] = min[k].min(p[k]);
            max[k] = max[k].max(p[k]);
        }
    }
    if min[0] > max[0] {
        0.0
    } else {
        distance(min, max)
    }
}

impl FoldingPlan {
    /// The first stage between the flat pattern and `until` at which the
    /// sheet runs into itself; None when it does not. [`Cancelled`] once
    /// `cancelled` says so.
    pub fn first_collision(
        &self,
        until: Progress,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<Collision>, Cancelled> {
        let inset = INSET.min(self.thickness / 10.0);
        let skins: Vec<Skin> = self
            .domains
            .iter()
            .enumerate()
            .map(|(i, d)| {
                // (A chart drawn once is drawn again.)
                let (points, triangles) = Outline::of(d, inset)
                    .unwrap_or_default()
                    .skin(self, i, inset);
                Skin { points, triangles }
            })
            .collect();
        let seams = self.seam_ends();
        if until.together {
            let turning: Vec<usize> = self.steps.iter().flat_map(|s| s.folds.clone()).collect();
            let found = self.search(&skins, &seams, &turning, until.share, cancelled, |share| {
                self.shares(Progress {
                    share,
                    together: true,
                })
            })?;
            return Ok(found.map(|(share, places, at)| Collision {
                progress: Progress {
                    share,
                    together: true,
                },
                step: None,
                places,
                at,
            }));
        }
        let Some((last, part)) = self.step_at(until) else {
            return Ok(None);
        };
        for step in 0..=last {
            let end = if step == last { part } else { 1.0 };
            let found = self.search(
                &skins,
                &seams,
                &self.steps[step].folds,
                end,
                cancelled,
                |share| self.shares(self.progress_in(step, share)),
            )?;
            if let Some((share, places, at)) = found {
                return Ok(Some(Collision {
                    progress: self.progress_in(step, share),
                    step: Some((step, share)),
                    places,
                    at,
                }));
            }
        }
        Ok(None)
    }

    /// What the search does not look at, in words.
    pub fn collision_notes(&self) -> Vec<String> {
        let mut notes = vec![
            "Only the sheet itself is looked at: the punches, dies and gauges of a press brake \
             are not."
                .to_owned(),
        ];
        if self
            .domains
            .iter()
            .any(|d| matches!(d.map, Map::Strips(_) | Map::Roll(_)))
        {
            notes.push(
                "A rolled or formed face is looked at against the other walls, not against itself."
                    .to_owned(),
            );
        }
        if self.formed_volume != 0.0 {
            notes.push("Beads and punched forms are looked at as plain sheet.".to_owned());
        }
        notes
    }

    /// The domains that meet at a seam, with the end of the bend's strip
    /// they meet at (0 for two panels).
    fn seam_ends(&self) -> Seams {
        let mut seams = Seams::new();
        let mut add = |a: (usize, [f64; 2]), b: (usize, [f64; 2])| {
            // The bend of the two gives the `u`.
            let u = match (&self.domains[a.0].map, &self.domains[b.0].map) {
                (Map::Bend(_), _) => a.1[0],
                _ => b.1[0],
            };
            seams.insert((a.0.min(b.0), a.0.max(b.0)), u);
        };
        for (i, d) in self.domains.iter().enumerate() {
            if let Some((parent, at)) = d.parent {
                let entry = match &d.map {
                    Map::Bend(b) => b.entry,
                    _ => 0.0,
                };
                add((parent, at), (i, [entry, 0.0]));
            }
        }
        for c in &self.closures {
            add(c.a, c.b);
        }
        seams
    }

    /// Whether two triangles' walls are too near along the sheet to meet: a
    /// bend and the wall it runs into, or two parts of a bend, meet only
    /// where the bend turns more than half a turn between them.
    fn beside(&self, seams: &Seams, a: (usize, [f64; 2]), b: (usize, [f64; 2])) -> bool {
        let half = std::f64::consts::PI;
        if a.0 == b.0 {
            return match &self.domains[a.0].map {
                Map::Bend(m) => {
                    let apart = (a.1[0] - b.1[1]).max(b.1[0] - a.1[1]);
                    apart / m.neutral_radius <= half
                }
                _ => true,
            };
        }
        let Some(end) = seams.get(&(a.0.min(b.0), a.0.max(b.0))) else {
            return false;
        };
        let (bend, triangle) = match (&self.domains[a.0].map, &self.domains[b.0].map) {
            (Map::Bend(m), _) => (m, a),
            (_, Map::Bend(m)) => (m, b),
            _ => return true,
        };
        let apart = (triangle.1[0] - end).max(end - triangle.1[1]);
        apart / bend.neutral_radius <= half
    }

    /// The angle (radians) a domain turns by itself with these folds.
    fn turn_of(&self, domain: usize, folds: &[usize]) -> f64 {
        let d = &self.domains[domain];
        match (&d.map, &d.finished) {
            (Map::Bend(b), SheetEmbedding::Cylinder(c)) if folds.contains(&b.fold) => {
                c.angle_extent
            }
            (Map::Strips(s), _) => s
                .hinges
                .iter()
                .filter(|h| folds.contains(&h.fold))
                .map(|h| h.angle.abs())
                .sum(),
            (Map::Roll(m), SheetEmbedding::Rolled(r)) => r
                .arcs()
                .iter()
                .zip(&m.folds)
                .filter(|(_, f)| f.is_some_and(|f| folds.contains(&f)))
                .map(|(arc, _)| match arc {
                    RolledArc::Section(i) => r.pieces[*i].sweep.abs(),
                    RolledArc::Path(i) => r.path[*i].turn.abs(),
                    RolledArc::Turn => r.angle_extent,
                })
                .sum(),
            _ => 0.0,
        }
    }

    /// The pieces of a step where it starts.
    fn pieces(&self, skins: &[Skin], start: &Stage<'_>, folds: &[usize]) -> Vec<Piece> {
        let turns = |i: usize| {
            turning(&self.domains[i].map)
                .iter()
                .any(|f| folds.contains(f))
        };
        let mut piece_of: Vec<usize> = Vec::with_capacity(self.domains.len());
        let mut members: Vec<(Vec<usize>, bool)> = Vec::new();
        for (i, d) in self.domains.iter().enumerate() {
            let own = turns(i);
            let with = d.parent.map(|(p, _)| p).filter(|p| !own && !turns(*p));
            let piece = match with {
                Some(parent) => piece_of[parent],
                None => {
                    members.push((Vec::new(), own));
                    members.len() - 1
                }
            };
            members[piece].0.push(i);
            piece_of.push(piece);
        }
        members
            .into_iter()
            .map(|(domains, turns)| {
                let (triangles, own) = triangles_of(skins, start, &domains);
                Piece {
                    size: extent(triangles.iter().flatten().copied()),
                    tree: Bvh::of_triangles(triangles),
                    own,
                    domains,
                    turns,
                }
            })
            .collect()
    }

    /// The pairs of pieces that can meet, with how much nearer they can
    /// come.
    fn pairs(&self, pieces: &[Piece], folds: &[usize]) -> Vec<Pair> {
        let mut piece_of = vec![0; self.domains.len()];
        for (k, piece) in pieces.iter().enumerate() {
            for d in &piece.domains {
                piece_of[*d] = k;
            }
        }
        // A turning piece's angle, and its size laid flat.
        let turn: Vec<(f64, f64)> = pieces
            .iter()
            .map(|p| {
                if !p.turns {
                    return (0.0, 0.0);
                }
                let d = &self.domains[p.domains[0]];
                let laid = match (&d.map, &d.finished) {
                    (Map::Bend(b), SheetEmbedding::Cylinder(c)) => {
                        b.neutral_radius * c.angle_extent
                    }
                    _ => {
                        let s = crate::sheet::folded::develop::station(&d.flat, 0.0, 0.0);
                        extent(
                            d.regions
                                .iter()
                                .flat_map(|r| &r.loops)
                                .flat_map(|l| &l.edges)
                                .filter_map(|e| super::mesh::curve_points(&e.curve).ok())
                                .flatten()
                                .map(|p| add(s.origin, add(scale(s.x, p[0]), scale(s.y, p[1])))),
                        )
                    }
                };
                (self.turn_of(p.domains[0], folds), laid + self.thickness)
            })
            .collect();
        let size = |k: usize| pieces[k].size.max(turn[k].1);
        let mut out = Vec::new();
        for a in 0..pieces.len() {
            for b in a..pieces.len() {
                if a == b {
                    // Only a bend of more than half a turn meets itself.
                    let d = &self.domains[pieces[a].domains[0]];
                    let long = pieces[a].turns
                        && matches!((&d.map, &d.finished),
                            (Map::Bend(_), SheetEmbedding::Cylinder(c))
                                if c.angle_extent > std::f64::consts::PI);
                    if long {
                        out.push(Pair {
                            a,
                            b,
                            way: turn[a].0 * 2.0 * size(a),
                        });
                    }
                    continue;
                }
                let mut path: Vec<usize> = self
                    .path(pieces[a].domains[0], pieces[b].domains[0])
                    .into_iter()
                    .map(|d| piece_of[d])
                    .collect();
                path.dedup();
                // What a turn moves by is no longer than what lies on its
                // shorter side.
                let way: f64 = path
                    .iter()
                    .enumerate()
                    .map(|(k, m)| {
                        let before: f64 = path[..k].iter().map(|p| size(*p)).sum();
                        let after: f64 = path[k + 1..].iter().map(|p| size(*p)).sum();
                        turn[*m].0 * (turn[*m].1 + before.min(after))
                    })
                    .sum();
                if way > 0.0 {
                    out.push(Pair { a, b, way });
                }
            }
        }
        out
    }

    /// The first share of a step up to `end` at which two pieces cross.
    #[allow(clippy::type_complexity)]
    fn search(
        &self,
        skins: &[Skin],
        seams: &Seams,
        folds: &[usize],
        end: f64,
        cancelled: &dyn Fn() -> bool,
        shares: impl Fn(f64) -> Vec<f64>,
    ) -> Result<Option<(f64, [CollisionPlace; 2], V3)>, Cancelled> {
        let start = self.stage_of(shares(0.0));
        let pieces = self.pieces(skins, &start, folds);
        let pairs = self.pairs(&pieces, folds);
        let look = |pair: &Pair, share: f64, within: f64| -> Option<Nearest> {
            let stage = self.stage_of(shares(share));
            let (a, b) = (&pieces[pair.a], &pieces[pair.b]);
            // Where a piece is now, from where its tree has it.
            let now = |p: &Piece| {
                let d = p.domains[0];
                let at =
                    |s: &Stage<'_>| s.placed[d].motion(&self.domains[d], self.thickness, [0.0; 2]);
                at(&stage).after(&inverted(&at(&start)))
            };
            let tree = |p: &Piece| {
                p.turns
                    .then(|| Bvh::of_triangles(triangles_of(skins, &stage, &p.domains).0))
            };
            let (own_a, own_b) = (tree(a), tree(b));
            let from = if a.turns { Transform::IDENTITY } else { now(a) };
            let to = if b.turns { Transform::IDENTITY } else { now(b) };
            let found = own_a.as_ref().unwrap_or(&a.tree).least_distance(
                own_b.as_ref().unwrap_or(&b.tree),
                &inverted(&from).after(&to),
                within,
                |s, t| self.beside(seams, a.own[s], b.own[t]),
            )?;
            Some(Nearest {
                at: from.apply_point(found.at),
                ..found
            })
        };
        // When each pair is to be looked at next: the earliest first.
        let mut next: BinaryHeap<Reverse<(u64, usize)>> = (0..pairs.len())
            .map(|k| Reverse((0.0_f64.to_bits(), k)))
            .collect();
        let mut clear = vec![0.0; pairs.len()];
        while let Some(Reverse((bits, k))) = next.pop() {
            if cancelled() {
                return Err(Cancelled);
            }
            let share = f64::from_bits(bits);
            let pair = &pairs[k];
            let left = pair.way * (end - share);
            let Some(found) = look(pair, share, left + LEAST_MOVE) else {
                continue;
            };
            if found.distance > TOUCH {
                if share < end {
                    clear[k] = share;
                    let then = share + found.distance.max(LEAST_MOVE) / pair.way;
                    next.push(Reverse((then.min(end).to_bits(), k)));
                }
                continue;
            }
            let (mut low, mut high, mut hit) = (clear[k], share, found);
            for _ in 0..HALVINGS {
                let middle = (low + high) / 2.0;
                match look(pair, middle, 2.0 * TOUCH) {
                    Some(n) if n.distance <= TOUCH => (high, hit) = (middle, n),
                    _ => low = middle,
                }
            }
            let place = |p: &Piece, t: usize| {
                let owner = p.own[t].0;
                CollisionPlace {
                    domain: self.domains[owner].id,
                    owner,
                }
            };
            return Ok(Some((
                high,
                [
                    place(&pieces[pair.a], hit.triangles.0),
                    place(&pieces[pair.b], hit.triangles.1),
                ],
                hit.at,
            )));
        }
        Ok(None)
    }
}

/// The triangles of some domains at a stage, each with its domain and the
/// least and greatest `u` of its corners.
fn triangles_of(
    skins: &[Skin],
    stage: &Stage<'_>,
    domains: &[usize],
) -> (Vec<[V3; 3]>, DomainSpans) {
    let (mut triangles, mut own) = (Vec::new(), Vec::new());
    for d in domains {
        let skin = &skins[*d];
        let points: Vec<V3> = skin.points.iter().map(|m| stage.point(m)).collect();
        for t in &skin.triangles {
            triangles.push(t.map(|i| points[i as usize]));
            let u = t.map(|i| skin.points[i as usize].at[0]);
            own.push((*d, [u[0].min(u[1]).min(u[2]), u[0].max(u[1]).max(u[2])]));
        }
    }
    (triangles, own)
}
