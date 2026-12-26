// SPDX-License-Identifier: MIT
//! Clean Up Projections (mitcad#232): projected curves that are the same as
//! another (a face projected twice, faces that share an edge) go, and with
//! `merge` projected lines that lie on a longer collinear one go too, or
//! two collinear unlinked ones that overlap become one. What referred to a
//! removed curve and its points (constraints, dimensions, other curves'
//! ends, a text's frame, a pattern's centre) refers to the kept curve and
//! its points, as points merged into one do (`points.rs`); constraints that
//! then say nothing (a curve parallel to itself) go.
//!
//! The kept curve is the one with the lower id, the one that lies along
//! the other, or the longer: the region finder keeps the lower id of
//! curves that lie on each other, so removing the same curve twice keeps
//! the regions' names. A kept curve follows only its own projection's
//! source: the removed one's link is gone with it.

use std::collections::{BTreeMap, BTreeSet};

use super::edit::SketchEdit;
use super::geometry::{P2, cross, dist, dot, norm, scale, sub};
use super::points::{block_point, pattern_centre, pattern_lists};
use super::project::{SAME, unlikeness};
use super::{ConstraintKind, DimensionKind, Entity, EntityIndex, EntityKind, Ref};
use crate::ids::EntityUid;

/// Why a curve was removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Removal {
    /// The same as the kept curve.
    Same,
    /// A line on the kept, longer one.
    On,
    /// A line joined to the kept one it overlaps.
    Joined,
}

impl Removal {
    pub fn name(self) -> &'static str {
        match self {
            Self::Same => "same",
            Self::On => "on",
            Self::Joined => "joined",
        }
    }
}

/// A curve the clean-up removed.
#[derive(Debug, Clone, PartialEq)]
pub struct Removed {
    pub curve: EntityUid,
    pub kept: EntityUid,
    pub how: Removal,
    /// The source the removed curve followed when the kept one does not
    /// follow it (another projection's, or none).
    pub link: Option<String>,
}

impl SketchEdit<'_> {
    /// Removes projected curves the same as another and, with `merge`,
    /// projected lines on or overlapping another (see the module
    /// documentation). Fails when there is nothing to clean up.
    pub fn clean_up_projections(&mut self, merge: bool) -> Result<Vec<Removed>, String> {
        let mut removed = Vec::new();
        let rounds: &[Removal] = if merge {
            &[Removal::Same, Removal::On, Removal::Joined]
        } else {
            &[Removal::Same]
        };
        for how in rounds {
            for (curve, kept, join) in self.cleanups(*how) {
                // An earlier removal of this round may have taken one.
                if self.def.entity(curve).is_none() || self.def.entity(kept).is_none() {
                    continue;
                }
                let link = self.lost_link(curve, kept);
                if self.remove_into(curve, kept, join) {
                    removed.push(Removed {
                        curve,
                        kept,
                        how: *how,
                        link,
                    });
                }
            }
        }
        if removed.is_empty() {
            return Err(
                "nothing to clean up: no projected curve is the same as another or \
                        lies on another"
                    .to_owned(),
            );
        }
        Ok(removed)
    }

    /// The source of the linked projection `curve` is in, when `kept` is
    /// not in it.
    fn lost_link(&self, curve: EntityUid, kept: EntityUid) -> Option<String> {
        let of = |id: EntityUid| {
            self.def
                .projections
                .iter()
                .position(|p| p.entities.iter().any(|r| r.uid() == id))
        };
        let from = &self.def.projections[of(curve)?];
        // Another projection of the same source (projected twice) is no
        // link lost.
        let same = of(kept).is_some_and(|k| {
            let to = &self.def.projections[k];
            to.source == from.source && to.body == from.body && to.link == from.link
        });
        (!same).then(|| from.source.to_string())
    }

    /// The removals of one kind: (removed, kept, the kept line's new ends
    /// for a join), each curve removed or kept once.
    fn cleanups(&self, how: Removal) -> Vec<(EntityUid, EntityUid, Option<[EntityUid; 2]>)> {
        self.cleanups_of(how, &|e: &Entity| e.reference)
    }

    /// [`SketchEdit::cleanups`] among the curves `take` takes (Remove
    /// Duplicates and Check Sketch take the sketch's own curves,
    /// mitcad#5835).
    pub(crate) fn cleanups_of(
        &self,
        how: Removal,
        take: &dyn Fn(&Entity) -> bool,
    ) -> Vec<(EntityUid, EntityUid, Option<[EntityUid; 2]>)> {
        let index = EntityIndex::new(&self.def.entities);
        let at = |id: EntityUid| index.point(id);
        let curves: Vec<&Entity> = self
            .def
            .entities
            .iter()
            .filter(|e| take(e) && !e.is_point())
            .collect();
        let mut size = 1.0_f64;
        for e in &curves {
            for p in e.kind.points() {
                size = size.max(at(p).map_or(0.0, norm));
            }
        }
        let tol = SAME * size;
        let linked = |id: EntityUid| {
            self.def
                .projections
                .iter()
                .any(|p| p.entities.iter().any(|r| r.uid() == id))
        };
        let line = |e: &Entity| match e.kind {
            EntityKind::Line { start, end, .. } => Some((start, end, at(start)?, at(end)?)),
            _ => None,
        };
        let mut out = Vec::new();
        let mut used: BTreeSet<EntityUid> = BTreeSet::new();
        for (i, a) in curves.iter().enumerate() {
            for b in &curves[i + 1..] {
                if used.contains(&a.id) || used.contains(&b.id) || a.construction != b.construction
                {
                    continue;
                }
                match how {
                    Removal::Same => {
                        if unlikeness(&a.kind, &at, &b.kind, &at).is_some_and(|(c, _)| c <= tol) {
                            out.push((b.id, a.id, None));
                            used.insert(b.id);
                        }
                    }
                    Removal::On | Removal::Joined => {
                        let (Some(la), Some(lb)) = (line(a), line(b)) else {
                            continue;
                        };
                        let Some((lo, hi)) = along(la.2, la.3, lb.2, lb.3, tol) else {
                            continue;
                        };
                        let length = dist(la.2, la.3);
                        let a_holds_b = lo >= -tol && hi <= length + tol;
                        let b_holds_a = lo <= tol && hi >= length - tol;
                        let overlap = hi.min(length) - lo.max(0.0);
                        if how == Removal::On {
                            if a_holds_b {
                                out.push((b.id, a.id, None));
                                used.insert(b.id);
                            } else if b_holds_a {
                                out.push((a.id, b.id, None));
                                used.insert(a.id);
                            }
                        } else if overlap > tol && !linked(a.id) && !linked(b.id) {
                            // The joined line from the outer ends, in a's
                            // direction.
                            let (s0, s1) = (param(la.2, la.3, lb.2), param(la.2, la.3, lb.3));
                            let (b_lo, b_hi) = if s0 <= s1 { (lb.0, lb.1) } else { (lb.1, lb.0) };
                            let start = if lo < -tol { b_lo } else { la.0 };
                            let end = if hi > length + tol { b_hi } else { la.1 };
                            out.push((b.id, a.id, Some([start, end])));
                            used.insert(a.id);
                            used.insert(b.id);
                        }
                    }
                }
            }
        }
        out
    }

    /// Removes `curve` in favour of `kept` (with its new ends for a join):
    /// what referred to the removed curve and its points refers to the kept
    /// one and the kept one's points where they are
    /// ([`SketchEdit::merge_into`]); the kept curve is fixed when the
    /// removed one was and all of its points are the kept one's. False
    /// (nothing done) when a pattern, an offset or a text uses the removed
    /// curve, or two of the curves' points can neither become the other
    /// ([`SketchEdit::merge_order`]).
    pub(crate) fn remove_into(
        &mut self,
        curve: EntityUid,
        kept: EntityUid,
        join: Option<[EntityUid; 2]>,
    ) -> bool {
        // A pattern's guide does not become one of its own curves.
        let guided = self.def.patterns.iter().any(|p| {
            p.guide().is_some_and(|g| g.curve == curve) && pattern_lists(&self.def, p, kept)
        });
        if guided || self.used_by_others(curve) {
            return false;
        }
        let index = EntityIndex::new(&self.def.entities);
        let (Some(removed), Some(target)) = (index.get(curve), index.get(kept)) else {
            return false;
        };
        let removed_points = removed.kind.points();
        let kept_before = target.kind.points();
        let kept_points = join.map_or_else(|| kept_before.clone(), |ends| ends.to_vec());
        let mut size = 1.0_f64;
        for p in removed_points.iter().chain(&kept_points) {
            size = size.max(index.point(*p).map_or(0.0, norm));
        }
        let tol = SAME * size;
        // The removed curve's points and the kept one's where they are.
        let mut pairs: Vec<(EntityUid, EntityUid)> = Vec::new();
        let mut whole = true;
        for p in &removed_points {
            if kept_points.contains(p) {
                continue;
            }
            let same = index.point(*p).and_then(|at| {
                kept_points
                    .iter()
                    .find(|k| index.point(**k).is_some_and(|q| dist(at, q) <= tol))
            });
            match same {
                Some(k) => match self.merge_order(*k, *p) {
                    Some(pair) => pairs.push(pair),
                    None => return false,
                },
                None => whole = false,
            }
        }
        // A kept line that runs the other way: the angle dimensions on the
        // removed one keep their sides (mitcad#296).
        let direction = |kind: &EntityKind| match kind {
            EntityKind::Line { start, end, .. } => {
                Some(sub(index.point(*end)?, index.point(*start)?))
            }
            _ => None,
        };
        let reversed = matches!(
            (direction(&removed.kind), direction(&target.kind)),
            (Some(r), Some(k)) if dot(r, k) < 0.0
        );
        let fixed = whole && removed.fixed;
        if let Some(k) = self.def.entity_mut(kept) {
            k.fixed |= fixed;
            if let (
                Some([start, end]),
                EntityKind::Line {
                    start: s, end: e, ..
                },
            ) = (join, &mut k.kind)
            {
                *s = start;
                *e = end;
            }
        }
        if reversed {
            for d in &mut self.def.dimensions {
                reverse_angle_ray(&mut d.kind, curve);
            }
        }
        self.rename_item(curve, kept);
        let mut now: BTreeMap<EntityUid, EntityUid> = BTreeMap::new();
        for (keep, gone) in pairs {
            // Two of the removed curve's points at one of the kept one's.
            let keep = now.get(&keep).copied().unwrap_or(keep);
            let gone = now.get(&gone).copied().unwrap_or(gone);
            if keep != gone {
                self.merge_into(keep, gone);
                now.insert(gone, keep);
            }
        }
        self.drop_idle();
        // The removed curve, and its points and a joined line's former ends
        // that nothing else uses.
        let mut entities: BTreeSet<EntityUid> = BTreeSet::from([curve]);
        for p in removed_points.into_iter().chain(kept_before) {
            if self.def.entity(p).is_some() && !self.referred_to(p, curve) {
                entities.insert(p);
            }
        }
        self.drop_entities(&entities);
        true
    }

    /// Removes the constraints and dimensions that name one item twice or a
    /// tangent handle its spline no longer has (mitcad#6584), or hold a
    /// point on a curve it is a point of.
    fn drop_idle(&mut self) {
        let index = EntityIndex::new(&self.def.entities);
        let mut gone: BTreeSet<_> = self
            .def
            .constraints
            .iter()
            .filter(|c| {
                c.kind.names_twice()
                    || crate::spline_handles::any_lost(&index, &c.kind.handles())
                    || matches!(c.kind, ConstraintKind::Coincident { point: Ref::Point(point), entity: Ref::Curve(on) }
                        if index.get(on).is_some_and(|e| e.kind.points().contains(&point)))
            })
            .map(|c| c.id)
            .collect();
        gone.extend(
            self.def
                .dimensions
                .iter()
                .filter(|d| {
                    d.kind.names_twice()
                        || crate::spline_handles::any_lost(&index, &d.kind.handles())
                })
                .map(|d| d.id),
        );
        self.drop_constraints(&gone);
    }

    /// Whether a pattern, an offset, a text or an airfoil uses a curve.
    pub(super) fn used_by_others(&self, curve: EntityUid) -> bool {
        self.def.patterns.iter().any(|p| {
            p.entities.iter().any(|r| r.uid() == curve)
                || p.copies.iter().any(|c| {
                    c.entities
                        .iter()
                        .any(|(o, m)| o.uid() == curve || m.uid() == curve)
                })
        }) || self
            .def
            .offsets
            .iter()
            .any(|o| o.curves.contains(&curve) || o.results.contains(&curve))
            || self
                .def
                .texts
                .iter()
                .any(|t| t.path.is_some_and(|p| p.curve == curve))
            || self.airfoil_of(curve).is_some()
    }

    /// Whether anything but the curve `except` refers to a point: another
    /// curve, a constraint, a dimension, a pattern (its originals, its
    /// centre, its guided point), a text or a block instance.
    pub(super) fn referred_to(&self, point: EntityUid, except: EntityUid) -> bool {
        self.def
            .constraints
            .iter()
            .any(|c| c.kind.refs().iter().any(|r| r.uid() == point))
            || self.referred_beside_constraints(point, except)
    }

    /// [`SketchEdit::referred_to`], the constraints not looked at.
    pub(super) fn referred_beside_constraints(&self, point: EntityUid, except: EntityUid) -> bool {
        self.def
            .entities
            .iter()
            .any(|e| e.id != except && e.kind.points().contains(&point))
            || self
                .def
                .dimensions
                .iter()
                .any(|d| d.kind.refs().iter().any(|r| r.uid() == point))
            || self.pattern_names(point)
            || self.def.texts.iter().any(|t| t.frame.contains(&point))
            || block_point(&self.def, point)
    }

    /// Whether a pattern names a point: one of its originals, its centre or
    /// its guided point.
    pub(super) fn pattern_names(&self, point: EntityUid) -> bool {
        self.def.patterns.iter().any(|p| {
            p.entities.iter().any(|r| r.uid() == point)
                || pattern_centre(p) == Some(point)
                || p.guide().is_some_and(|g| g.point == point)
        })
    }
}

/// Where a line `(q0, q1)` lies along the line `(p0, p1)`: the lowest and
/// highest parameters (distances from `p0` towards `p1`) of its ends, or
/// None when it is not on the line through `p0` and `p1`.
fn along(p0: P2, p1: P2, q0: P2, q1: P2, tol: f64) -> Option<(f64, f64)> {
    let length = dist(p0, p1);
    if length <= tol {
        return None;
    }
    let u = scale(sub(p1, p0), 1.0 / length);
    let off = |q: P2| cross(u, sub(q, p0)).abs();
    if off(q0) > tol || off(q1) > tol {
        return None;
    }
    let (s0, s1) = (param(p0, p1, q0), param(p0, p1, q1));
    Some((s0.min(s1), s0.max(s1)))
}

/// The distance of `q` from `p0` towards `p1`.
fn param(p0: P2, p1: P2, q: P2) -> f64 {
    let length = dist(p0, p1).max(f64::MIN_POSITIVE);
    dot(sub(p1, p0), sub(q, p0)) / length
}

/// An angle dimension with a side (mitcad#296) measuring from the other
/// ray of `line`: for a line that is to run the other way. A full circle's
/// inside tangent distance to it keeps its cap where it is, now on the
/// line's other side as the line runs (mitcad#3971).
pub(super) fn reverse_angle_ray(kind: &mut DimensionKind, line: EntityUid) {
    if let DimensionKind::TangentDistance {
        line: l,
        cap: Some(cap),
        ..
    } = kind
        && *l == line
    {
        *cap = cap.other();
        return;
    }
    if kind.angle_side().is_none() {
        return;
    }
    if let DimensionKind::Angle {
        a,
        b,
        reverse_a,
        reverse_b,
    } = kind
    {
        for (l, reverse) in [(*a, reverse_a), (*b, reverse_b)] {
            if l == line {
                *reverse = Some(!reverse.unwrap_or(false));
            }
        }
    }
}

/// A dimension's entities replaced by `map`.
pub(super) fn remap_dimension(kind: &mut DimensionKind, map: &BTreeMap<EntityUid, EntityUid>) {
    let m = |u: &mut EntityUid| {
        if let Some(c) = map.get(u) {
            *u = *c;
        }
    };
    // A midpoint is its curve's (mitcad#4587), a handle's tip its spline's
    // and fit point's (mitcad#6707).
    let mr = |r: &mut Ref| *r = r.remapped(|u| map.get(&u).copied().unwrap_or(u));
    use DimensionKind as D;
    match kind {
        D::Distance { a, b }
        | D::HorizontalDistance { a, b, .. }
        | D::VerticalDistance { a, b, .. } => {
            mr(a);
            mr(b);
        }
        D::LineDistance { a, b } | D::ConcentricDistance { a, b } | D::Angle { a, b, .. } => {
            m(a);
            m(b);
        }
        D::PointLineDistance { point, line } => {
            mr(point);
            m(line);
        }
        D::TangentDistance { circle, line, .. } => {
            m(circle);
            m(line);
        }
        D::Length { line } => m(line),
        D::Radius { curve } | D::Diameter { curve } => m(curve),
        D::ArcLength { arc } | D::ArcAngle { arc } => m(arc),
        D::MajorRadius { ellipse } | D::MinorRadius { ellipse } => m(ellipse),
        D::LinearDiameter { axis, entity } => {
            m(axis);
            mr(entity);
        }
        D::Spacing { .. } => {}
        D::TangentCircleDistance { a, b, .. } => {
            m(a);
            m(b);
        }
        D::TangentPointDistance { circle, point, .. } => {
            m(circle);
            m(point);
        }
        // Tangent handles: their spline's and fit point's (mitcad#3619).
        D::HandleLength { handle } => {
            *handle = handle.remapped(|u| map.get(&u).copied().unwrap_or(u));
        }
        D::HandleAngle { handle, to, .. } => {
            *handle = handle.remapped(|u| map.get(&u).copied().unwrap_or(u));
            *to = to.remapped(|u| map.get(&u).copied().unwrap_or(u));
        }
        // Control polygon segments: their spline's and points
        // (mitcad#4706).
        D::SegmentLength { segment } => {
            *segment = segment.remapped(|u| map.get(&u).copied().unwrap_or(u));
        }
        D::SegmentAngle { segment, to, .. } => {
            *segment = segment.remapped(|u| map.get(&u).copied().unwrap_or(u));
            *to = to.remapped(|u| map.get(&u).copied().unwrap_or(u));
        }
    }
}
