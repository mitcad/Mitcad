// SPDX-License-Identifier: MIT
//! Check Sketch (mitcad#5835, `repair.rs`): what keeps the sketch's own
//! profile curves from being closed regions, each at its place.
//!
//! - **Loose end**: a curve's end no other curve ends at and that does not
//!   lie on another curve (where it does, the profile regions take it as a
//!   joint, as a T).
//! - **Crossing**: two curves of different outlines crossing between their
//!   ends; **self-intersection**: two curves of one outline crossing, or a
//!   spline crossing itself. Curves that only touch (their directions the
//!   same there) are not told; overlapping lines are duplicates.
//! - **Duplicate**: a curve the same as another, or a line lying on or
//!   overlapping a collinear one; **zero-length**: a piece of no length.
//!
//! With `v_carve`, a crossing of two closed outlines that do not cross
//! themselves is a valid overlap (V-Carve carves the area they fill
//! together, as a font's overlapping strokes): told, but as tolerated.
//!
//! The check changes nothing. Its safe repairs (`sketch.check` with
//! `repair`) remove exact duplicates and pieces of no length only
//! ([`SketchEdit::remove_duplicates`] with `exact_only`).

use std::collections::BTreeSet;

use crate::cleanup::Removal;
use crate::edit::SketchEdit;
use crate::geometry::{Curve2, P2, cross, dist, norm};
use crate::ids::EntityUid;
use crate::intersect::intersections;
use crate::project::SAME;
use crate::regions::for_near_pairs;
use crate::repair::{Counts, Duplicate, network, size_of};
use crate::{Entity, EntityIndex};

/// What is wrong at a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProblemKind {
    LooseEnd,
    Crossing,
    SelfIntersection,
    Duplicate,
    ZeroLength,
}

impl ProblemKind {
    pub const ALL: [Self; 5] = [
        Self::LooseEnd,
        Self::Crossing,
        Self::SelfIntersection,
        Self::Duplicate,
        Self::ZeroLength,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::LooseEnd => "loose_end",
            Self::Crossing => "crossing",
            Self::SelfIntersection => "self_intersection",
            Self::Duplicate => "duplicate",
            Self::ZeroLength => "zero_length",
        }
    }

    /// What is wrong, in words for a person.
    pub fn words(self) -> &'static str {
        match self {
            Self::LooseEnd => "an outline ends here without meeting another curve",
            Self::Crossing => "two outlines cross here",
            Self::SelfIntersection => "an outline crosses itself here",
            Self::Duplicate => "a curve lies on another here",
            Self::ZeroLength => "a piece of no length is here",
        }
    }
}

/// A place Check Sketch found.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub kind: ProblemKind,
    /// Where, in the sketch's coordinates.
    pub at: P2,
    /// The curves it is about.
    pub curves: Vec<EntityUid>,
    /// The point it is about (a loose end's).
    pub point: Option<EntityUid>,
    /// A valid overlap V-Carve takes (`v_carve`), not counted as a problem.
    pub tolerated: bool,
}

/// How Check Sketch looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CheckOptions {
    /// Crossings of closed outlines that do not cross themselves are
    /// tolerated, as V-Carve takes them.
    pub v_carve: bool,
}

/// The problems that are not tolerated.
pub fn unresolved(problems: &[Problem]) -> usize {
    problems.iter().filter(|p| !p.tolerated).count()
}

/// What Check Sketch found, with the outlines counted and what its safe
/// repairs removed first.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Checked {
    pub problems: Vec<Problem>,
    pub counts: Counts,
    pub repaired: Vec<Duplicate>,
}

impl SketchEdit<'_> {
    /// Check Sketch (see the module documentation): the problems, by
    /// kind and then along x.
    pub fn check_sketch(
        &self,
        only: Option<&[EntityUid]>,
        options: &CheckOptions,
    ) -> Result<Vec<Problem>, String> {
        let scope = self.repair_scope(only)?;
        self.check_in(&scope, options)
    }

    /// Check Sketch with the outlines counted; with `repair` its safe
    /// repairs first (exact duplicates and pieces of no length).
    pub fn checked(
        &mut self,
        only: Option<&[EntityUid]>,
        options: &CheckOptions,
        repair: bool,
    ) -> Result<Checked, String> {
        let mut scope = self.repair_scope(only)?;
        let mut out = Checked::default();
        if repair {
            let mark = self.next_entity_number();
            out.repaired = self.duplicates_in(&scope, true);
            scope = self.carried(&scope, mark);
        }
        out.problems = self.check_in(&scope, options)?;
        out.counts = network(&self.def, &scope).counts;
        Ok(out)
    }

    pub(crate) fn check_in(
        &self,
        scope: &BTreeSet<EntityUid>,
        options: &CheckOptions,
    ) -> Result<Vec<Problem>, String> {
        let solved = self.solved()?;
        let net = network(&self.def, scope);
        let tol = SAME * size_of(&self.def, scope);
        let near = 10.0 * tol;
        let curves: Vec<(EntityUid, Curve2)> = scope
            .iter()
            .filter_map(|id| Some((*id, solved.curves.get(id)?.clone())))
            .collect();
        let mut out = Vec::new();
        // Pieces of no length.
        let zero: BTreeSet<EntityUid> = self.zero_length(scope).into_iter().collect();
        for id in &zero {
            out.push(Problem {
                kind: ProblemKind::ZeroLength,
                at: self.middle_at(*id),
                curves: vec![*id],
                point: None,
                tolerated: false,
            });
        }
        // Duplicates: what Remove Duplicates would remove.
        // Both curves of each pair, and the ones Remove Duplicates removes.
        let mut doubled: BTreeSet<EntityUid> = BTreeSet::new();
        let mut repeats: BTreeSet<EntityUid> = BTreeSet::new();
        let others = |e: &Entity| scope.contains(&e.id) && !zero.contains(&e.id);
        let mut found: Vec<(EntityUid, EntityUid)> = Vec::new();
        for how in [Removal::Same, Removal::On, Removal::Joined] {
            found.extend(
                self.cleanups_of(how, &others)
                    .into_iter()
                    .map(|(curve, kept, _)| (curve, kept)),
            );
        }
        let live: BTreeSet<EntityUid> = scope.difference(&zero).copied().collect();
        found.extend(self.same_free_form(&live));
        for (curve, kept) in found {
            if !repeats.insert(curve) {
                continue;
            }
            doubled.insert(curve);
            doubled.insert(kept);
            out.push(Problem {
                kind: ProblemKind::Duplicate,
                at: self.middle_at(curve),
                curves: vec![curve, kept],
                point: None,
                tolerated: false,
            });
        }
        // Loose ends that do not lie on another curve (of those that
        // stay: a repeat's ends are the curve's it repeats).
        let index = EntityIndex::new(&self.def.entities);
        let staying = |id: &EntityUid| !zero.contains(id) && !repeats.contains(id);
        for end in &net.loose {
            if !staying(&end.curve) {
                continue;
            }
            let at = solved
                .points
                .get(&end.point)
                .copied()
                .or_else(|| index.point(end.point))
                .unwrap_or(end.at);
            let on_another = curves
                .iter()
                .any(|(id, c)| *id != end.curve && staying(id) && c.closest(at).1 <= near);
            if !on_another {
                out.push(Problem {
                    kind: ProblemKind::LooseEnd,
                    at,
                    curves: vec![end.curve],
                    point: Some(end.point),
                    tolerated: false,
                });
            }
        }
        // Crossings between the ends of two curves.
        let bounds: Vec<(P2, P2)> = curves.iter().map(|(_, c)| c.bounds()).collect();
        let mut near_pairs: Vec<(usize, usize)> = Vec::new();
        for_near_pairs(&bounds, near, |i, j| near_pairs.push((i, j)));
        near_pairs.sort_unstable();
        let mut crossings: Vec<(P2, EntityUid, EntityUid, bool)> = Vec::new();
        for (i, j) in near_pairs {
            let ((a, ca), (b, cb)) = (&curves[i], &curves[j]);
            if zero.contains(a) || zero.contains(b) || doubled.contains(a) || doubled.contains(b) {
                continue;
            }
            for hit in intersections(ca, cb, near) {
                if at_end(ca, hit.point, near) || at_end(cb, hit.point, near) {
                    continue;
                }
                if !transversal(ca, hit.ta, cb, hit.tb) {
                    continue;
                }
                if crossings
                    .iter()
                    .any(|(p, x, y, _)| *x == *a && *y == *b && dist(*p, hit.point) <= near)
                {
                    continue;
                }
                let same = net.outline.contains_key(a) && net.outline.get(a) == net.outline.get(b);
                crossings.push((hit.point, *a, *b, same));
            }
        }
        // A spline crossing itself.
        for (id, c) in &curves {
            if zero.contains(id) || !matches!(c, Curve2::Nurbs(_)) {
                continue;
            }
            if let Some(at) = self_crossing(c) {
                crossings.push((at, *id, *id, true));
            }
        }
        // The outlines that cross themselves: their crossings with others
        // are not valid overlaps.
        let crossed_selves: BTreeSet<usize> = crossings
            .iter()
            .filter(|c| c.3)
            .filter_map(|c| net.outline.get(&c.1).copied())
            .collect();
        for (at, a, b, same) in crossings {
            let tolerated = options.v_carve && !same && {
                let ok = |id: EntityUid| {
                    net.outline
                        .get(&id)
                        .is_some_and(|k| !net.open[*k] && !crossed_selves.contains(k))
                };
                ok(a) && ok(b)
            };
            out.push(Problem {
                kind: if same {
                    ProblemKind::SelfIntersection
                } else {
                    ProblemKind::Crossing
                },
                at,
                curves: if a == b { vec![a] } else { vec![a, b] },
                point: None,
                tolerated,
            });
        }
        out.sort_by(|p, q| {
            p.kind
                .cmp(&q.kind)
                .then(p.at[0].total_cmp(&q.at[0]))
                .then(p.at[1].total_cmp(&q.at[1]))
        });
        Ok(out)
    }
}

/// Whether `p` is an end of an open curve.
fn at_end(c: &Curve2, p: P2, near: f64) -> bool {
    c.ends()
        .is_some_and(|(s, e)| dist(s, p) <= near || dist(e, p) <= near)
}

/// Whether two curves cross where they meet, rather than touch or run
/// along each other.
fn transversal(a: &Curve2, ta: f64, b: &Curve2, tb: f64) -> bool {
    let (da, db) = (a.eval(ta)[1], b.eval(tb)[1]);
    let (la, lb) = (norm(da), norm(db));
    if la <= 0.0 || lb <= 0.0 {
        return false;
    }
    (cross(da, db) / (la * lb)).abs() > 1e-6
}

/// Where a spline crosses itself, from its samples: two segments that are
/// not neighbours crossing. None for one that does not.
fn self_crossing(c: &Curve2) -> Option<P2> {
    let (lo, hi) = c.domain();
    let points = c.sample(lo, hi);
    let n = points.len();
    if n < 4 {
        return None;
    }
    let closed = c.is_closed();
    for i in 0..n - 1 {
        for j in i + 2..n - 1 {
            // A closed curve's first and last segments are neighbours.
            if closed && i == 0 && j == n - 2 {
                continue;
            }
            if let Some(p) = segments_cross(points[i], points[i + 1], points[j], points[j + 1]) {
                return Some(p);
            }
        }
    }
    None
}

/// Where two segments cross between their ends.
fn segments_cross(a: P2, b: P2, c: P2, d: P2) -> Option<P2> {
    let r = [b[0] - a[0], b[1] - a[1]];
    let s = [d[0] - c[0], d[1] - c[1]];
    let denom = cross(r, s);
    if denom.abs() <= 1e-15 * (norm(r) * norm(s)).max(f64::MIN_POSITIVE) {
        return None;
    }
    let ac = [c[0] - a[0], c[1] - a[1]];
    let t = cross(ac, s) / denom;
    let u = cross(ac, r) / denom;
    const INSIDE: f64 = 1e-9;
    (t > INSIDE && t < 1.0 - INSIDE && u > INSIDE && u < 1.0 - INSIDE)
        .then(|| [a[0] + t * r[0], a[1] + t * r[1]])
}
