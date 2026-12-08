// SPDX-License-Identifier: MIT
//! Convert to Curve (mitcad#3633): one path of joined sketch pieces
//! replaced by one smooth, editable spline that approximates it.
//!
//! - **What it takes:** joined lines, an open path or a simple closed loop
//!   (three lines or more), or a line and one open curve joined to it (an
//!   arc, an elliptical arc, a spline or a conic), in either pick order.
//!   The pieces are put in order by how they join (a shared end point, or
//!   two end points held by a point-to-point coincident), whatever order
//!   they were picked in. A fork, pieces that do not join into one path, a
//!   closed loop with a curve in it and any other piece are refused in
//!   words.
//! - **The spline:** a cubic B-spline fitted by [`crate::point_fit`] to
//!   points sampled along every piece and at every joint, so that the
//!   deviation is measured along the whole pieces, not only at their ends;
//!   it is then measured the other way too, from points along the spline to
//!   the path. The fit starts with the fewest control points and adds
//!   knots only where the path is still further away than the tolerance,
//!   up to a budget of three control points more than the pieces need
//!   (a line one, an arc one per quarter turn and one, a spline its own),
//!   so that the result is smooth instead of hugging every corner. When
//!   no spline within that budget stays within the tolerance, the path is
//!   kept and the refusal says how far off the closest one is.
//! - **Tolerance:** a length; when left out, 5 % of the median length of
//!   the pieces that have one ([`default_tolerance`]).
//! - **Ends:** an open path's two end points stay (the same point
//!   entities), so curves, constraints and dimensions on them keep holding
//!   the spline's ends. A closed loop becomes a closed spline through one
//!   of its joints, its first and last control point that one point, with
//!   the same tangent there (smooth at the join, still a profile).
//! - **Refused before anything changes:** a projected, fixed, offset,
//!   patterned or block piece or point, a text along a piece, an equation
//!   curve, a conic whose Rho follows a parameter, another curve using a
//!   joint or another point of the path, a constraint that ties the path to
//!   geometry outside it and a driving dimension on it. Constraints among
//!   the path's own pieces (horizontal, parallel, equal, tangent between
//!   two pieces, ...) and driven dimensions among them go with the pieces:
//!   they held the shape that is replaced. Later features that use the
//!   path are checked by the model api (`sketch_convert_curve.rs`).

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::FRAC_PI_2;

use super::edit::SketchEdit;
use super::geometry::{Curve2, P2, dist};
use super::modify::Item;
use super::point_fit::{self, Ends, MAX_CONTROL};
use super::{ConstraintKind, ConstraintUid, EntityKind, Ref};
use crate::ids::EntityUid;

/// The default tolerance as a share of the median piece length.
pub const DEFAULT_TOLERANCE_SHARE: f64 = 0.05;

/// Points sampled along each piece for the fit (its start included, its
/// end the next piece's start).
const SAMPLES_PER_PIECE: usize = 24;

/// Points along the fitted spline per piece at which its distance from the
/// path is measured.
const CHECK_SAMPLES_PER_PIECE: usize = 48;

/// One path of pieces, in order, ready to be converted: what
/// [`SketchEdit::curve_chain`] found.
#[derive(Debug, Clone, PartialEq)]
pub struct CurveChain {
    /// The pieces in path order; `true` when a piece runs against its own
    /// direction along the path.
    pub pieces: Vec<(EntityUid, bool)>,
    /// A closed loop.
    pub closed: bool,
    /// The point the spline starts at (kept); a closed loop's join.
    pub start: EntityUid,
    /// The point the spline ends at (kept); `start` for a closed loop.
    pub end: EntityUid,
    /// The pieces' points that go with them.
    pub removed_points: Vec<EntityUid>,
    /// The constraints and driven dimensions among the pieces that go with
    /// them.
    pub dropped: Vec<ConstraintUid>,
    /// All pieces are construction geometry: so is the spline.
    pub construction: bool,
}

/// What [`SketchEdit::convert_to_curve`] made.
#[derive(Debug, Clone, PartialEq)]
pub struct ConvertedCurve {
    /// The new spline.
    pub spline: EntityUid,
    /// The pieces it replaced, in path order.
    pub replaced: Vec<EntityUid>,
    /// Their points that went.
    pub removed_points: Vec<EntityUid>,
    /// The constraints and driven dimensions among the pieces that went.
    pub dropped: Vec<ConstraintUid>,
    pub closed: bool,
    /// The tolerance used (mm): the one given or the default.
    pub tolerance: f64,
    /// The largest distance between the path and the spline (mm), both
    /// ways.
    pub deviation: f64,
    /// The spline's control points.
    pub control_points: usize,
}

/// 5 % of the median of the lengths greater than zero; None when no piece
/// has a length.
pub fn default_tolerance(lengths: &[f64]) -> Option<f64> {
    let mut lengths: Vec<f64> = lengths
        .iter()
        .copied()
        .filter(|l| l.is_finite() && *l > 1e-12)
        .collect();
    if lengths.is_empty() {
        return None;
    }
    lengths.sort_by(f64::total_cmp);
    let n = lengths.len();
    let median = if n % 2 == 1 {
        lengths[n / 2]
    } else {
        0.5 * (lengths[n / 2 - 1] + lengths[n / 2])
    };
    Some(DEFAULT_TOLERANCE_SHARE * median)
}

/// The length of a solved curve, along its samples.
pub fn curve_length(curve: &Curve2) -> f64 {
    let (lo, hi) = curve.domain();
    curve
        .sample(lo, hi)
        .windows(2)
        .map(|w| dist(w[0], w[1]))
        .sum()
}

/// A length for a message: three decimals at most, without trailing
/// zeros.
fn mm(value: f64) -> String {
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    format!("{text} mm")
}

/// Points, joined by point-to-point coincidents into one place.
struct Places {
    parent: BTreeMap<EntityUid, EntityUid>,
}

impl Places {
    fn find(&self, mut p: EntityUid) -> EntityUid {
        while let Some(&up) = self.parent.get(&p) {
            if up == p {
                break;
            }
            p = up;
        }
        p
    }

    fn join(&mut self, a: EntityUid, b: EntityUid) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.parent.insert(ra.max(rb), ra.min(rb));
        }
    }
}

/// How many control points a piece needs, for the fit's budget.
fn budget(curve: &Curve2) -> usize {
    match curve {
        Curve2::Line { .. } => 1,
        Curve2::Arc { start, end, .. } | Curve2::EllipticalArc { start, end, .. } => {
            1 + ((end - start).abs() / FRAC_PI_2).ceil() as usize
        }
        Curve2::Nurbs(n) => n.control.len().saturating_sub(1).max(2),
        Curve2::Circle { .. } | Curve2::Ellipse { .. } => 4,
    }
}

/// Points along `curve` from its start (or, `reversed`, its end): `count`
/// intervals, the far end left out.
fn samples(curve: &Curve2, reversed: bool, count: usize) -> Vec<P2> {
    let (lo, hi) = curve.domain();
    (0..count)
        .map(|i| {
            let s = i as f64 / count as f64;
            let t = if reversed {
                hi - (hi - lo) * s
            } else {
                lo + (hi - lo) * s
            };
            curve.point(t)
        })
        .collect()
}

impl SketchEdit<'_> {
    /// The path the curves `curves` make for Convert to Curve
    /// (mitcad#3633), checked: see the module documentation. Changes
    /// nothing.
    pub fn curve_chain(&self, curves: &[EntityUid]) -> Result<CurveChain, String> {
        let mut pieces: Vec<EntityUid> = Vec::new();
        for c in curves {
            if !pieces.contains(c) {
                pieces.push(*c);
            }
        }
        let named = || {
            pieces
                .iter()
                .map(|c| Ref::Curve(*c).to_string())
                .collect::<Vec<_>>()
                .join(", ")
        };
        if pieces.len() < 2 {
            return Err(crate::said(
                "pick at least two joined pieces of a path to convert",
                format!("curves Convert to Curve got: {}: {}", pieces.len(), named()),
            ));
        }
        let mut lines = 0;
        let mut curved = 0;
        for &c in &pieces {
            let e = self.curve(c)?;
            match &e.kind {
                EntityKind::Line {
                    centerline: false, ..
                } => lines += 1,
                EntityKind::Arc { .. }
                | EntityKind::EllipticalArc { .. }
                | EntityKind::Spline { .. }
                | EntityKind::FittedSpline { closed: false, .. }
                | EntityKind::Conic { .. } => curved += 1,
                _ => {
                    return Err(crate::said(
                        "Convert to Curve takes joined lines, or a line and an arc or open \
                         spline joined to it",
                        format!(
                            "{} is a {}, which Convert to Curve does not take",
                            Ref::Curve(c),
                            e.kind.type_name()
                        ),
                    ));
                }
            }
        }
        if curved > 0 && !(pieces.len() == 2 && lines == 1) {
            return Err(crate::said(
                "Convert to Curve takes joined lines, or a line and an arc or open spline \
                 joined to it",
                format!(
                    "{} has curves besides lines: curves: {curved}, lines: {lines}",
                    named()
                ),
            ));
        }
        self.chain_pieces_free(&pieces)?;
        let construction = self.curve(pieces[0])?.construction;
        if pieces.iter().any(|c| {
            self.def
                .entity(*c)
                .is_some_and(|e| e.construction != construction)
        }) {
            return Err(crate::said(
                "the path mixes construction and ordinary curves: make them all one kind first",
                format!("{} are not all construction or all ordinary", named()),
            ));
        }

        // The ends, and the places where they join.
        let mut ends: Vec<(EntityUid, EntityUid)> = Vec::with_capacity(pieces.len());
        for &c in &pieces {
            let kind = &self.curve(c)?.kind;
            match kind.ends() {
                Some((s, e)) if s != e => ends.push((s, e)),
                _ => {
                    return Err(crate::said(
                        "a closed curve has no ends to join into a path",
                        format!("{} is closed", Ref::Curve(c)),
                    ));
                }
            }
        }
        let end_points: BTreeSet<EntityUid> = ends.iter().flat_map(|(s, e)| [*s, *e]).collect();
        let mut places = Places {
            parent: BTreeMap::new(),
        };
        for k in &self.def.constraints {
            if let ConstraintKind::Coincident {
                point: Ref::Point(a),
                entity: Ref::Point(b),
            } = k.kind
                && end_points.contains(&a)
                && end_points.contains(&b)
            {
                places.join(a, b);
            }
        }
        // Each place: the piece ends there (piece index, at its end).
        let mut at: BTreeMap<EntityUid, Vec<(usize, bool)>> = BTreeMap::new();
        for (i, (s, e)) in ends.iter().enumerate() {
            at.entry(places.find(*s)).or_default().push((i, false));
            at.entry(places.find(*e)).or_default().push((i, true));
        }
        if at.values().any(|v| v.len() > 2) {
            return Err(crate::said(
                "the pieces fork: Convert to Curve takes one path without branches",
                format!("{} meet three or more at one point", named()),
            ));
        }
        let free: Vec<EntityUid> = at
            .iter()
            .filter(|(_, v)| v.len() == 1)
            .map(|(p, _)| *p)
            .collect();
        let closed = free.is_empty();
        if !closed && free.len() != 2 {
            return Err(crate::said(
                "the pieces do not join into one path: pick pieces that join end to end",
                format!("{} have {} free ends", named(), free.len()),
            ));
        }
        if closed && (curved > 0 || pieces.len() < 3) {
            return Err(crate::said(
                "a closed path converts only when it is three lines or more",
                format!("{} close on themselves with a curve among them", named()),
            ));
        }

        // The points that go: every point of a piece but the kept ends.
        let piece_set: BTreeSet<EntityUid> = pieces.iter().copied().collect();
        let mut points: BTreeSet<EntityUid> = BTreeSet::new();
        for &c in &pieces {
            points.extend(self.curve(c)?.kind.points());
        }
        // A point is attached outside the path when another curve uses
        // it, or a constraint or dimension names it with something that is
        // not a piece or a point of the path.
        let outside_users = |p: EntityUid| -> bool {
            self.def
                .entities
                .iter()
                .any(|e| !piece_set.contains(&e.id) && e.kind.points().contains(&p))
        };
        let inside = |r: &Ref| piece_set.contains(&r.uid()) || points.contains(&r.uid());
        let named_outside = |p: EntityUid| -> bool {
            let holds =
                |refs: Vec<Ref>| refs.contains(&Ref::Point(p)) && refs.iter().any(|r| !inside(r));
            self.def.constraints.iter().any(|k| holds(k.kind.refs()))
                || self.def.dimensions.iter().any(|d| holds(d.kind.refs()))
        };

        // The kept ends, and the join of a closed loop.
        let (first, start_place) = if closed {
            let attached: Vec<EntityUid> = at
                .keys()
                .copied()
                .filter(|place| {
                    at[place].iter().any(|(i, at_end)| {
                        let p = if *at_end { ends[*i].1 } else { ends[*i].0 };
                        outside_users(p) || named_outside(p)
                    })
                })
                .collect();
            if attached.len() > 1 {
                return Err(crate::said(
                    "other geometry holds the loop at more than one joint: a closed loop \
                     converts through one joint only",
                    format!("{} is held at {} joints", named(), attached.len()),
                ));
            }
            let place = attached
                .first()
                .copied()
                .unwrap_or_else(|| places.find(ends[0].0));
            let (i, at_end) = at[&place][0];
            (i, (place, at_end))
        } else {
            let place = free[0];
            let (i, at_end) = at[&place][0];
            (i, (place, at_end))
        };
        // Walk the path from there.
        let mut order: Vec<(EntityUid, bool)> = Vec::with_capacity(pieces.len());
        let mut used = vec![false; pieces.len()];
        let (mut i, mut reversed) = (first, start_place.1);
        loop {
            used[i] = true;
            order.push((pieces[i], reversed));
            let far = if reversed { ends[i].0 } else { ends[i].1 };
            let place = places.find(far);
            let next = at[&place].iter().find(|(j, _)| !used[*j]).copied();
            match next {
                Some((j, at_end)) => {
                    i = j;
                    reversed = at_end;
                }
                None => break,
            }
        }
        if order.len() != pieces.len() {
            return Err(crate::said(
                "the pieces do not join into one path: pick pieces that join end to end",
                format!("{} are not one connected path", named()),
            ));
        }
        let oriented = |(c, reversed): (EntityUid, bool)| -> (EntityUid, EntityUid) {
            let index = pieces.iter().position(|p| *p == c).expect("a piece");
            let (s, e) = ends[index];
            if reversed { (e, s) } else { (s, e) }
        };
        let start = oriented(order[0]).0;
        let end = if closed {
            start
        } else {
            oriented(order[order.len() - 1]).1
        };
        let removed: BTreeSet<EntityUid> = points
            .iter()
            .copied()
            .filter(|p| *p != start && *p != end)
            .collect();

        // The points that go are the path's own.
        for &p in &removed {
            let Some(e) = self.def.entity(p) else {
                continue;
            };
            if outside_users(p) {
                let joint = end_points.contains(&p);
                return Err(if joint {
                    crate::said(
                        "another curve meets the path at a joint: Convert to Curve takes a \
                         path whose joints only its own pieces use",
                        format!("{} is used by a curve outside {}", Ref::Point(p), named()),
                    )
                } else {
                    crate::said(
                        "another curve uses a point of the path",
                        format!("{} is used by a curve outside {}", Ref::Point(p), named()),
                    )
                });
            }
            if e.fixed {
                return Err(crate::said(
                    "a point of the path is fixed: unfix it first",
                    format!("{} is fixed", Ref::Point(p)),
                ));
            }
            if !self.mergeable_point(p) {
                return Err(crate::said(
                    "a point of the path belongs to a projection, an offset, a pattern or a \
                     block: free it first",
                    format!("{} cannot be removed", Ref::Point(p)),
                ));
            }
        }

        // Constraints and dimensions on the path.
        let gone = |r: &Ref| piece_set.contains(&r.uid()) || removed.contains(&r.uid());
        let kept_end = |r: &Ref| matches!(r, Ref::Point(p) if *p == start || *p == end);
        let mut dropped = Vec::new();
        for k in &self.def.constraints {
            let refs = k.kind.refs();
            if !refs.iter().any(gone) {
                continue;
            }
            if refs.iter().all(|r| gone(r) || kept_end(r)) {
                dropped.push(k.id);
                continue;
            }
            let what = k.kind.type_name().replace('_', " ");
            return Err(crate::said(
                format!(
                    "a {what} constraint ties the path to other geometry: delete it first, then \
                     convert"
                ),
                format!("{} ties {} to geometry outside it", k.id, named()),
            ));
        }
        for d in &self.def.dimensions {
            let refs = d.kind.refs();
            if !refs.iter().any(gone) {
                continue;
            }
            if d.value.is_none() && refs.iter().all(|r| gone(r) || kept_end(r)) {
                dropped.push(d.id);
                continue;
            }
            return Err(crate::said(
                "a dimension holds the path: delete it first, then convert",
                format!("dimension {} holds {}", d.id, named()),
            ));
        }
        Ok(CurveChain {
            pieces: order,
            closed,
            start,
            end,
            removed_points: removed.into_iter().collect(),
            dropped,
            construction,
        })
    }

    /// Refuses pieces that something else keeps or computes.
    fn chain_pieces_free(&self, pieces: &[EntityUid]) -> Result<(), String> {
        for &c in pieces {
            let e = self.curve(c)?;
            let named = Ref::Curve(c);
            if self.projected(c) {
                return Err(crate::said(
                    "a piece of the path is projected and keeps the shape of its source: use \
                     Convert to Unlinked Sketch Geometry first",
                    format!("{named} is projected"),
                ));
            }
            if self.computing_offset(c).is_some()
                || self
                    .def
                    .offsets
                    .iter()
                    .any(|o| o.curves.contains(&c) || o.results.contains(&c))
            {
                return Err(crate::said(
                    "an offset follows a piece of the path: delete or free the offset first",
                    format!("{named} is the source or a result of an offset"),
                ));
            }
            if self.def.instance_of(c).is_some() {
                return Err(crate::said(
                    "a piece of the path is part of a block instance, which keeps the shape of \
                     its block: explode it first (Explode Block)",
                    format!("{named} is part of a block instance"),
                ));
            }
            let patterned = self.def.patterns.iter().any(|p| {
                p.entities.iter().any(|r| r.uid() == c)
                    || p.copies.iter().any(|copy| {
                        copy.entities
                            .iter()
                            .any(|(a, b)| a.uid() == c || b.uid() == c)
                    })
            });
            if patterned {
                return Err(crate::said(
                    "a pattern repeats a piece of the path: delete the pattern first",
                    format!("{named} is an original or a copy of a pattern"),
                ));
            }
            if e.fixed {
                return Err(crate::said(
                    "a piece of the path is fixed: unfix it first",
                    format!("{named} is fixed"),
                ));
            }
            if self
                .def
                .texts
                .iter()
                .any(|t| t.path.as_ref().is_some_and(|p| p.curve == c))
            {
                return Err(crate::said(
                    "a text runs along a piece of the path: move the text off it first",
                    format!("a text runs along {named}"),
                ));
            }
            if self.def.equations.iter().any(|q| q.curve == c) {
                return Err(crate::said(
                    "a piece of the path is an equation curve, which its formulas place",
                    format!("{named} is an equation curve"),
                ));
            }
            if self.def.conic_rhos.iter().any(|r| r.curve == c) {
                return Err(crate::said(
                    "the Rho of a conic of the path follows a parameter: give it a plain value \
                     first",
                    format!("the Rho of {named} follows a parameter"),
                ));
            }
        }
        Ok(())
    }

    /// Convert to Curve (mitcad#3633): replaces the path `curves` make by
    /// one smooth spline within `tolerance` (mm; the default when None),
    /// as one edit: see the module documentation.
    pub fn convert_to_curve(
        &mut self,
        curves: &[EntityUid],
        tolerance: Option<f64>,
    ) -> Result<ConvertedCurve, String> {
        let chain = self.curve_chain(curves)?;
        let solved = self.solved()?;
        let mut geometry: Vec<(Curve2, bool)> = Vec::with_capacity(chain.pieces.len());
        for (c, reversed) in &chain.pieces {
            let curve = solved
                .curves
                .get(c)
                .ok_or_else(|| format!("curve {} has no solved geometry", Ref::Curve(*c)))?;
            geometry.push((curve.clone(), *reversed));
        }
        let lengths: Vec<f64> = geometry.iter().map(|(g, _)| curve_length(g)).collect();
        let tolerance = match tolerance {
            Some(t) if t.is_finite() && t > 0.0 => t,
            Some(t) => {
                return Err(crate::said(
                    "the tolerance must be greater than zero",
                    format!("tolerance {t}"),
                ));
            }
            None => default_tolerance(&lengths).ok_or_else(|| {
                crate::said(
                    "the pieces of the path have no length",
                    "every piece of the path has zero length".to_owned(),
                )
            })?,
        };
        let start_at = solved
            .points
            .get(&chain.start)
            .copied()
            .ok_or_else(|| format!("{} has no solved position", Ref::Point(chain.start)))?;
        let end_at = solved
            .points
            .get(&chain.end)
            .copied()
            .ok_or_else(|| format!("{} has no solved position", Ref::Point(chain.end)))?;
        let mut points: Vec<P2> = Vec::new();
        for (curve, reversed) in &geometry {
            points.extend(samples(curve, *reversed, SAMPLES_PER_PIECE));
        }
        points.push(end_at);
        // The kept points exactly.
        points[0] = start_at;
        let budget_total: usize = geometry.iter().map(|(g, _)| budget(g)).sum();
        let max_control = (budget_total + 3).min(MAX_CONTROL);
        let ends = if chain.closed {
            Ends::Closed
        } else {
            Ends::Open
        };
        let fit = point_fit::fit(&points, tolerance, max_control, ends).map_err(|e| {
            crate::said(
                "no smooth curve fits the path",
                format!("the fit of the path failed: {e}"),
            )
        })?;
        // The other way: points along the spline, each to the nearest piece.
        let nurbs = fit.nurbs();
        let checks = CHECK_SAMPLES_PER_PIECE * geometry.len();
        let back = (0..=checks)
            .map(|i| {
                let p = nurbs.point(i as f64 / checks as f64);
                geometry
                    .iter()
                    .map(|(g, _)| g.closest(p).1)
                    .fold(f64::INFINITY, f64::min)
            })
            .fold(0.0, f64::max);
        let deviation = fit.deviation.max(back);
        if deviation.is_nan() || deviation > tolerance {
            return Err(crate::said(
                format!(
                    "the closest smooth curve is {} off the path, more than the tolerance of {}: \
                     raise the tolerance or convert fewer pieces",
                    mm(deviation),
                    mm(tolerance)
                ),
                format!(
                    "the fit with {} control points is {deviation} mm off, tolerance {tolerance} mm",
                    fit.control.len()
                ),
            ));
        }
        // The spline on the kept points, then the pieces and their other
        // points go (one edit).
        let last = fit.control.len() - 1;
        let mut control = Vec::with_capacity(fit.control.len());
        for (i, c) in fit.control.iter().enumerate() {
            control.push(match i {
                0 => chain.start,
                i if i == last => chain.end,
                _ => self.add_point(*c),
            });
        }
        let control_points = control.len();
        let spline = self.add_curve(EntityKind::Spline {
            degree: crate::bspline::DEGREE as u32,
            control,
            weights: Vec::new(),
            knots: fit.knots.clone(),
        });
        if chain.construction
            && let Some(e) = self.def.entity_mut(spline)
        {
            e.construction = true;
        }
        let replaced: Vec<EntityUid> = chain.pieces.iter().map(|(c, _)| *c).collect();
        let items: Vec<Item> = replaced
            .iter()
            .map(|c| Item::Entity(Ref::Curve(*c)))
            .collect();
        self.remove(&items)?;
        Ok(ConvertedCurve {
            spline,
            replaced,
            removed_points: chain.removed_points,
            dropped: chain.dropped,
            closed: chain.closed,
            tolerance,
            deviation,
            control_points,
        })
    }
}
