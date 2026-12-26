// SPDX-License-Identifier: MIT
//! Sketch repair for imported outlines (mitcad#5835, follow-up of
//! mitcad#5828; GitHub mitcad/Mitcad#1280): the commands that make an
//! imported drawing's outlines closed regions again.
//!
//! - **Join Open Ends** ([`SketchEdit::join_open_ends`]): loose ends of
//!   different curves within the tolerance (0.05 mm by default) become one
//!   point, nearest pairs first, each end joined once. A line's or a
//!   spline's end moves onto an arc's, which cannot move without bending
//!   the arc; two ends of one kind meet halfway, and a fixed end stays
//!   where it is (mitcad#6467). Constraints, dimensions, text frames and
//!   patterns on either end stay on the joined one. A Fit Point Spline's
//!   own two ends, one of them with a tangent of its own, are held together
//!   by a Coincident instead (`hold_ends`, mitcad#6586): one point has one
//!   tangent, so as one point an end would lose its shape. A repair that
//!   removes the spline takes that Coincident and the two points along
//!   (`drop_held_ends`, mitcad#6870). The open and closed outlines are
//!   counted before and after. Wider gaps are only bridged with lines on
//!   request (`bridge`, the widest gap to bridge); otherwise the ones up to
//!   a reach are told, for the person to decide.
//! - **Close with a Line** ([`SketchEdit::close_with_line`]): the two loose
//!   ends of one open chain joined by a line.
//! - **Remove Duplicates** ([`SketchEdit::remove_duplicates`]): pieces of
//!   no length (their ends joined), curves the same as another (any kind),
//!   and lines lying on or overlapping a collinear one (as Clean Up
//!   Projections does for projected curves, `cleanup.rs`).
//! - **Merge Regions** (`repair_merge.rs`), **Fit to Lines and Arcs**
//!   (`repair_fit.rs`), **Check Sketch** (`repair_check.rs`) and **Clean
//!   Up** ([`SketchEdit::clean_up`]: Remove Duplicates, Join Open Ends,
//!   Merge Regions and Fit to Lines and Arcs when asked, then Check Sketch,
//!   in one edit).
//!
//! The repairs work on the sketch's own profile curves: not construction
//! geometry, center lines, projected curves, the axes, nor the curves of
//! offsets, patterns, texts' paths, linked Convert to Curve records and
//! block instances, which follow something else. A list of curves limits
//! them further.
//!
//! How curves join: two ends join where they are one point, or where an
//! active Coincident holds two points together. An outline is a set of
//! curves joined end to end; it is open when one of its ends is loose
//! (no other curve of the set ends there), closed otherwise. A circle, an
//! ellipse and a closed spline are closed outlines of their own.

use std::collections::{BTreeMap, BTreeSet};

use crate::cleanup::{Removal, remap_dimension};
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{Curve2, P2, dist, norm};
use crate::ids::EntityUid;
use crate::modify::remap;
use crate::project::SAME;
use crate::regions::for_near_pairs;
use crate::repair_check::{CheckOptions, Problem};
use crate::repair_fit::{LineArcOptions, LinesAndArcs};
use crate::repair_merge::Merged;
use crate::{ConstraintKind, ConstraintUid, Entity, EntityIndex, EntityKind, Ref};

/// Join Open Ends' default tolerance (mm).
pub const JOIN_TOLERANCE: f64 = 0.05;

/// How far apart loose ends may be and still be told as a gap wider than
/// the tolerance (mm), at least; twenty tolerances when that is more.
const WIDE_REACH: f64 = 1.0;

/// How many outlines are open and closed, and the loose ends.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub open: usize,
    pub closed: usize,
    pub loose_ends: usize,
}

/// A loose end: the end point of a curve no other curve of the set ends
/// at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LooseEnd {
    pub point: EntityUid,
    pub curve: EntityUid,
    pub at: P2,
}

/// How a set of curves joins (see the module documentation).
#[derive(Debug, Clone, Default)]
pub(crate) struct Network {
    pub counts: Counts,
    pub loose: Vec<LooseEnd>,
    /// Each curve's outline (an index into `open` and `branched`).
    pub outline: BTreeMap<EntityUid, usize>,
    /// Whether each outline has a loose end.
    pub open: Vec<bool>,
    /// Whether more than two curves end at one place of an outline.
    pub branched: Vec<bool>,
    /// The place each end point is at (the lowest point held there).
    pub place: BTreeMap<EntityUid, EntityUid>,
    /// How many curve ends each place has.
    pub degree: BTreeMap<EntityUid, usize>,
}

/// Points or places joined into classes.
#[derive(Debug, Default)]
struct Classes {
    parent: BTreeMap<EntityUid, EntityUid>,
}

impl Classes {
    fn find(&mut self, p: EntityUid) -> EntityUid {
        let mut root = p;
        while let Some(&up) = self.parent.get(&root) {
            if up == root {
                break;
            }
            root = up;
        }
        let mut at = p;
        while at != root {
            let up = self.parent.get(&at).copied().unwrap_or(root);
            self.parent.insert(at, root);
            at = up;
        }
        root
    }

    fn union(&mut self, a: EntityUid, b: EntityUid) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.parent.insert(ra.max(rb), ra.min(rb));
        }
    }
}

/// How the curves `scope` of `def` join.
pub(crate) fn network(def: &SketchDef, scope: &BTreeSet<EntityUid>) -> Network {
    let index = EntityIndex::new(&def.entities);
    let mut points = Classes::default();
    for c in &def.constraints {
        if !c.active {
            continue;
        }
        if let ConstraintKind::Coincident {
            point: Ref::Point(a),
            entity: Ref::Point(b),
        } = c.kind
        {
            points.union(a, b);
        }
    }
    let mut net = Network::default();
    let mut outlines = Classes::default();
    let mut ends: Vec<(EntityUid, EntityUid, EntityUid)> = Vec::new();
    let mut closed_curves: Vec<EntityUid> = Vec::new();
    for &id in scope {
        let Some(e) = index.get(id) else { continue };
        if e.is_point() {
            continue;
        }
        match e.kind.ends() {
            Some((s, t)) => {
                let (ps, pt) = (points.find(s), points.find(t));
                net.place.insert(s, ps);
                net.place.insert(t, pt);
                *net.degree.entry(ps).or_default() += 1;
                *net.degree.entry(pt).or_default() += 1;
                outlines.union(ps, pt);
                ends.push((id, s, t));
            }
            None => closed_curves.push(id),
        }
    }
    let mut numbers: BTreeMap<EntityUid, usize> = BTreeMap::new();
    for &(id, s, _) in &ends {
        let root = outlines.find(net.place[&s]);
        let next = net.open.len();
        let k = *numbers.entry(root).or_insert(next);
        if k == next {
            net.open.push(false);
            net.branched.push(false);
        }
        net.outline.insert(id, k);
    }
    for &(id, s, t) in &ends {
        let k = net.outline[&id];
        for p in [s, t] {
            let degree = net.degree[&net.place[&p]];
            if degree == 1 {
                net.open[k] = true;
                net.loose.push(LooseEnd {
                    point: p,
                    curve: id,
                    at: index.point(p).unwrap_or([f64::NAN; 2]),
                });
            } else if degree > 2 {
                net.branched[k] = true;
            }
        }
    }
    for id in closed_curves {
        net.outline.insert(id, net.open.len());
        net.open.push(false);
        net.branched.push(false);
    }
    net.counts = Counts {
        open: net.open.iter().filter(|o| **o).count(),
        closed: net.open.iter().filter(|o| !**o).count(),
        loose_ends: net.loose.len(),
    };
    net
}

/// The open and closed outlines of a sketch's own profile curves (not
/// construction geometry, center lines, projected curves or the axes),
/// worked out from the definition alone: what an insert tells, cheap
/// enough for a drawing of tens of thousands of curves.
pub fn profile_counts(def: &SketchDef) -> Counts {
    let scope: BTreeSet<EntityUid> = def
        .entities
        .iter()
        .filter(|e| {
            !e.is_point()
                && !e.construction
                && !e.reference
                && e.axis.is_none()
                && !matches!(
                    e.kind,
                    EntityKind::Line {
                        centerline: true,
                        ..
                    }
                )
        })
        .map(|e| e.id)
        .collect();
    network(def, &scope).counts
}

/// The size of the curves' points, at least 1 mm: what [`SAME`] is
/// relative to, as Clean Up Projections takes it.
pub(crate) fn size_of(def: &SketchDef, scope: &BTreeSet<EntityUid>) -> f64 {
    let index = EntityIndex::new(&def.entities);
    let mut size = 1.0_f64;
    for id in scope {
        if let Some(e) = index.get(*id) {
            for p in e.kind.points() {
                size = size.max(index.point(p).map_or(0.0, norm));
            }
        }
    }
    size
}

/// Join Open Ends' settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JoinOptions {
    /// Ends at most this far apart are joined (mm).
    pub tolerance: f64,
    /// Gaps wider than the tolerance, up to this (mm), closed with a line;
    /// none unless asked for.
    pub bridge: Option<f64>,
}

impl Default for JoinOptions {
    fn default() -> Self {
        Self {
            tolerance: JOIN_TOLERANCE,
            bridge: None,
        }
    }
}

impl JoinOptions {
    /// Refuses settings that join nothing sensible.
    pub fn check(&self) -> Result<(), String> {
        if !(self.tolerance.is_finite() && self.tolerance > 0.0) {
            return Err(crate::said(
                "the tolerance must be more than zero",
                format!("tolerance {}", self.tolerance),
            ));
        }
        if let Some(bridge) = self.bridge
            && !(bridge.is_finite() && bridge > self.tolerance)
        {
            return Err(crate::said(
                "the widest gap to bridge must be more than the tolerance",
                format!("bridge {bridge}, tolerance {}", self.tolerance),
            ));
        }
        Ok(())
    }

    /// How far apart loose ends are told as a wider gap.
    fn reach(&self) -> f64 {
        self.bridge
            .unwrap_or(0.0)
            .max(WIDE_REACH)
            .max(20.0 * self.tolerance)
    }
}

/// Two ends joined: the point kept, the one that went, how far apart they
/// were and where they meet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Join {
    pub kept: EntityUid,
    /// The other end's point. It stays when `held` says so.
    pub gone: EntityUid,
    /// The Coincident that holds the two points together in place of making
    /// them one: a Fit Point Spline's own two ends, one of them with a
    /// tangent of its own (mitcad#6586).
    pub held: Option<ConstraintUid>,
    pub gap: f64,
    pub at: P2,
}

/// A gap between two loose ends wider than the tolerance, left open.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gap {
    /// Halfway between the ends.
    pub at: P2,
    pub width: f64,
    pub ends: [EntityUid; 2],
}

/// What Join Open Ends did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Joined {
    pub before: Counts,
    pub after: Counts,
    pub joined: Vec<Join>,
    /// The lines that bridge wider gaps.
    pub bridged: Vec<EntityUid>,
    /// The gaps wider than the tolerance still open, narrowest first.
    pub wider: Vec<Gap>,
}

impl Joined {
    pub fn changed(&self) -> bool {
        !self.joined.is_empty() || !self.bridged.is_empty()
    }
}

/// Why a curve was removed as a duplicate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DuplicateKind {
    /// A piece of no length; its ends joined.
    ZeroLength,
    /// The same as the kept curve.
    Same,
    /// A line on the kept, longer one.
    On,
    /// A line joined into the kept one it overlaps.
    Joined,
}

impl DuplicateKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::ZeroLength => "zero_length",
            Self::Same => "same",
            Self::On => "on",
            Self::Joined => "joined",
        }
    }

    fn of(how: Removal) -> Self {
        match how {
            Removal::Same => Self::Same,
            Removal::On => Self::On,
            Removal::Joined => Self::Joined,
        }
    }
}

/// A curve Remove Duplicates removed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Duplicate {
    pub curve: EntityUid,
    /// The curve kept in its place; none for a piece of no length.
    pub kept: Option<EntityUid>,
    pub how: DuplicateKind,
    /// Where it was (its middle).
    pub at: P2,
}

/// What Close with a Line did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClosedChain {
    /// The line; none when the ends met already and were only joined.
    pub line: Option<EntityUid>,
    pub gap: f64,
    pub before: Counts,
    pub after: Counts,
}

/// Clean Up's settings: Join Open Ends' and whether Merge Regions and Fit
/// to Lines and Arcs run (both off by default), and how Check Sketch
/// looks.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CleanUpOptions {
    pub join: JoinOptions,
    pub merge_regions: bool,
    pub fit: Option<LineArcOptions>,
    pub check: CheckOptions,
}

/// What Clean Up did, step by step, and what is left.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CleanedUp {
    pub before: Counts,
    pub after: Counts,
    pub duplicates: Vec<Duplicate>,
    pub joined: Joined,
    pub merged: Option<Merged>,
    pub fitted: Option<LinesAndArcs>,
    /// What Check Sketch finds afterwards.
    pub problems: Vec<Problem>,
}

impl CleanedUp {
    pub fn changed(&self) -> bool {
        !self.duplicates.is_empty()
            || self.joined.changed()
            || self.merged.as_ref().is_some_and(Merged::changed)
            || self.fitted.as_ref().is_some_and(|f| !f.made.is_empty())
    }
}

impl SketchEdit<'_> {
    /// Whether a repair takes the curve (see the module documentation).
    pub(crate) fn repairable(&self, e: &Entity) -> bool {
        !e.is_point()
            && !e.construction
            && !e.reference
            && e.axis.is_none()
            && !matches!(
                e.kind,
                EntityKind::Line {
                    centerline: true,
                    ..
                }
            )
            && !self.used_by_others(e.id)
            && self.shape_editable(e.id).is_ok()
    }

    /// The curves a repair works on: the sketch's own profile curves, or
    /// those of `only` a repair takes.
    pub(crate) fn repair_scope(
        &self,
        only: Option<&[EntityUid]>,
    ) -> Result<BTreeSet<EntityUid>, String> {
        let Some(only) = only else {
            return Ok(self
                .def
                .entities
                .iter()
                .filter(|e| self.repairable(e))
                .map(|e| e.id)
                .collect());
        };
        let mut out = BTreeSet::new();
        for id in only {
            let e = self.curve(*id)?;
            if self.repairable(e) {
                out.insert(*id);
            }
        }
        if out.is_empty() {
            return Err(crate::said(
                "none of the picked curves can be repaired: pick profile curves of the sketch's \
                 own, not construction, projected, offset or pattern geometry",
                format!(
                    "none of {} is a repairable profile curve",
                    only.iter()
                        .map(|c| Ref::Curve(*c).to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ));
        }
        Ok(out)
    }

    /// The curves of `scope` still there that a repair takes, with the
    /// ones made since the entity number `mark` (Clean Up's steps).
    pub(crate) fn carried(&self, scope: &BTreeSet<EntityUid>, mark: u32) -> BTreeSet<EntityUid> {
        self.def
            .entities
            .iter()
            .filter(|e| (scope.contains(&e.id) || e.id.0 >= mark) && self.repairable(e))
            .map(|e| e.id)
            .collect()
    }

    /// How the curves join: the open and closed outlines.
    pub fn outline_counts(&self, only: Option<&[EntityUid]>) -> Result<Counts, String> {
        let scope = self.repair_scope(only)?;
        Ok(network(&self.def, &scope).counts)
    }

    /// Join Open Ends (see the module documentation).
    pub fn join_open_ends(
        &mut self,
        only: Option<&[EntityUid]>,
        options: &JoinOptions,
    ) -> Result<Joined, String> {
        options.check()?;
        let scope = self.repair_scope(only)?;
        self.join_in(&scope, options)
    }

    pub(crate) fn join_in(
        &mut self,
        scope: &BTreeSet<EntityUid>,
        options: &JoinOptions,
    ) -> Result<Joined, String> {
        let before = network(&self.def, scope);
        let mut out = Joined {
            before: before.counts,
            ..Joined::default()
        };
        for (a, b, gap) in self.end_pairs(&before.loose, None, options.tolerance, false) {
            out.joined.extend(self.join_pair(a, b, gap));
        }
        let mut scope = scope.clone();
        if let Some(widest) = options.bridge {
            let now = network(&self.def, &scope);
            for (a, b, _) in self.end_pairs(&now.loose, Some(options.tolerance), widest, true) {
                let line = self.add_curve(EntityKind::Line {
                    start: a.point,
                    end: b.point,
                    centerline: false,
                });
                out.bridged.push(line);
                scope.insert(line);
            }
        }
        let after = network(&self.def, &scope);
        out.after = after.counts;
        out.wider = self
            .end_pairs(&after.loose, Some(options.tolerance), options.reach(), true)
            .into_iter()
            .map(|(a, b, width)| Gap {
                at: [(a.at[0] + b.at[0]) / 2.0, (a.at[1] + b.at[1]) / 2.0],
                width,
                ends: [a.point, b.point],
            })
            .collect();
        Ok(out)
    }

    /// Pairs of loose ends more than `above` (when given) and at most
    /// `within` apart, nearest first, each end in one pair. Two ends of one
    /// curve pair only where the curve can close on itself: a spline when
    /// joining, anything but a line when bridging.
    fn end_pairs(
        &self,
        loose: &[LooseEnd],
        above: Option<f64>,
        within: f64,
        bridging: bool,
    ) -> Vec<(LooseEnd, LooseEnd, f64)> {
        let boxes: Vec<(P2, P2)> = loose.iter().map(|e| (e.at, e.at)).collect();
        let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
        for_near_pairs(&boxes, within, |i, j| {
            let (a, b) = (&loose[i], &loose[j]);
            let d = dist(a.at, b.at);
            if d.is_nan() || d > within || above.is_some_and(|t| d <= t) || a.point == b.point {
                return;
            }
            if a.curve == b.curve {
                let closes = self.def.entity(a.curve).is_some_and(|e| {
                    if bridging {
                        !matches!(e.kind, EntityKind::Line { .. })
                    } else {
                        match &e.kind {
                            EntityKind::Spline { control, .. } => control.len() >= 3,
                            EntityKind::FittedSpline { points, .. } => points.len() >= 3,
                            _ => false,
                        }
                    }
                });
                if !closes {
                    return;
                }
            }
            pairs.push((d, i, j));
        });
        pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        let mut used: BTreeSet<usize> = BTreeSet::new();
        let mut out = Vec::new();
        for (d, i, j) in pairs {
            if used.contains(&i) || used.contains(&j) {
                continue;
            }
            used.insert(i);
            used.insert(j);
            out.push((loose[i], loose[j], d));
        }
        out
    }

    /// Joins two loose ends into one point (see the module documentation);
    /// None when both are fixed and neither can become the other.
    pub(crate) fn join_pair(&mut self, a: LooseEnd, b: LooseEnd, gap: f64) -> Option<Join> {
        let of =
            |s: &Self, id: EntityUid, is: fn(&Entity) -> bool| s.def.entity(id).is_some_and(is);
        let round = |s: &Self, end: LooseEnd| {
            of(s, end.curve, |e| {
                matches!(
                    e.kind,
                    EntityKind::Arc { .. } | EntityKind::EllipticalArc { .. }
                )
            })
        };
        // A fixed point, a projected one among them, or an end of a fixed
        // curve.
        let fixed = |s: &Self, end: LooseEnd| {
            of(s, end.point, |e| e.fixed) || of(s, end.curve, |e| e.fixed)
        };
        let still = (fixed(self, a), fixed(self, b));
        let (keep, go, at) = match (still, round(self, a), round(self, b)) {
            ((true, false), _, _) => (a, b, a.at),
            ((false, true), _, _) => (b, a, b.at),
            (_, true, false) => (a, b, a.at),
            (_, false, true) => (b, a, b.at),
            _ => {
                // The point constraints or dimensions name stays, else the
                // older one.
                let held = |p: EntityUid| self.conditioned(p);
                let first = match (held(a.point), held(b.point)) {
                    (true, false) => true,
                    (false, true) => false,
                    _ => a.point <= b.point,
                };
                let (keep, go) = if first { (a, b) } else { (b, a) };
                // Two fixed ends do not meet halfway: the kept one stays.
                let at = if still == (true, true) {
                    keep.at
                } else {
                    [(a.at[0] + b.at[0]) / 2.0, (a.at[1] + b.at[1]) / 2.0]
                };
                (keep, go, at)
            }
        };
        if still == (true, true) && self.merge_order(keep.point, go.point).is_none() {
            return None;
        }
        for end in [keep, go] {
            self.follow_end(end, at);
            self.place_point(end.point, at);
        }
        // (Both ends were placed at `at` above.)
        let (kept, gone, held) = if self.ends_with_own_tangent(keep.point, go.point) {
            let held = self.hold_ends(keep.point, go.point);
            (keep.point, go.point, Some(held))
        } else {
            let (kept, gone) = self.unite_points(keep.point, go.point)?;
            (kept, gone, None)
        };
        Some(Join {
            kept,
            gone,
            held,
            gap,
            at,
        })
    }

    /// Whether two points are the two ends of one open Fit Point Spline,
    /// one of them at least with a tangent of its own (mitcad#6586). A fit
    /// point has one tangent: as one point both ends would run along it, or
    /// it would have two.
    fn ends_with_own_tangent(&self, a: EntityUid, b: EntityUid) -> bool {
        self.def.entities.iter().any(|e| {
            let EntityKind::FittedSpline { tangents, .. } = &e.kind else {
                return false;
            };
            e.kind
                .ends()
                .is_some_and(|(s, t)| (s, t) == (a, b) || (s, t) == (b, a))
                && tangents.iter().any(|t| t.point == a || t.point == b)
        })
    }

    /// Holds two points at one place together with a Coincident, as the
    /// constraint of that name does with the two ends of one curve
    /// (`SketchEdit::coincident_merge`). The constraints and dimensions that
    /// would say nothing were they one point (a distance between the two)
    /// go, as a merge drops them (`points.rs`); one between the
    /// handles at the two stays. Of two fixed points `kept` stays fixed,
    /// which holds the other too.
    fn hold_ends(&mut self, kept: EntityUid, other: EntityUid) -> ConstraintUid {
        let map: BTreeMap<EntityUid, EntityUid> = [(other, kept)].into_iter().collect();
        let gone: BTreeSet<ConstraintUid> = self
            .def
            .constraints
            .iter()
            .filter(|c| {
                let mut one = c.kind.clone();
                remap(&mut one, &map);
                c.kind.handles().is_empty() && !c.kind.names_twice() && one.names_twice()
            })
            .map(|c| c.id)
            .chain(
                self.def
                    .dimensions
                    .iter()
                    .filter(|d| {
                        let mut one = d.kind.clone();
                        remap_dimension(&mut one, &map);
                        d.kind.handles().is_empty() && !d.kind.names_twice() && one.names_twice()
                    })
                    .map(|d| d.id),
            )
            .collect();
        if !gone.is_empty() {
            self.drop_constraints(&gone);
        }
        if self.def.entity(kept).is_some_and(|e| e.fixed)
            && let Some(e) = self.def.entity_mut(other)
        {
            e.fixed = false;
        }
        self.add_constraint(ConstraintKind::coincident(other, Ref::Point(kept)))
    }

    /// Whether a constraint or a dimension names a point.
    fn conditioned(&self, point: EntityUid) -> bool {
        let names = |refs: Vec<Ref>| refs.iter().any(|r| r.uid() == point);
        self.def.constraints.iter().any(|c| names(c.kind.refs()))
            || self.def.dimensions.iter().any(|d| names(d.kind.refs()))
    }

    /// Whether a curve other than `except` uses a point.
    fn used_by_curves(&self, point: EntityUid, except: EntityUid) -> bool {
        self.def
            .entities
            .iter()
            .any(|e| e.id != except && !e.is_point() && e.kind.points().contains(&point))
    }

    /// A spline's control point next to the end that moves to `to` moves
    /// with it, so that the end keeps its direction (as an SVG path's
    /// closing does), when nothing else holds it.
    fn follow_end(&mut self, end: LooseEnd, to: P2) {
        let Some(EntityKind::Spline {
            degree, control, ..
        }) = self.def.entity(end.curve).map(|e| &e.kind)
        else {
            return;
        };
        let n = control.len();
        if *degree < 2 || n < 4 {
            return;
        }
        let next = if control[0] == end.point {
            control[1]
        } else if control[n - 1] == end.point {
            control[n - 2]
        } else {
            return;
        };
        if self.used_by_curves(next, end.curve) || self.conditioned(next) {
            return;
        }
        let shift = [to[0] - end.at[0], to[1] - end.at[1]];
        if let Some(e) = self.def.entity_mut(next)
            && let EntityKind::Point { at } = &mut e.kind
        {
            at[0] += shift[0];
            at[1] += shift[1];
        }
    }

    /// Puts a point at `at`.
    pub(crate) fn place_point(&mut self, id: EntityUid, at: P2) {
        if let Some(e) = self.def.entity_mut(id)
            && let EntityKind::Point { at: p } = &mut e.kind
        {
            *p = at;
        }
    }

    /// Removes curves and their points that nothing else uses, with the
    /// Coincidents that only held the curves' ends together.
    pub(crate) fn drop_curves(&mut self, curves: &BTreeSet<EntityUid>) {
        let mut points: BTreeSet<EntityUid> = BTreeSet::new();
        let mut ends: BTreeSet<EntityUid> = BTreeSet::new();
        for id in curves {
            if let Some(e) = self.def.entity(*id) {
                points.extend(e.kind.points());
                if let Some((s, t)) = e.kind.ends() {
                    ends.extend([s, t]);
                }
            }
        }
        self.drop_entities(curves);
        self.drop_held_ends(&ends);
        let lonely: BTreeSet<EntityUid> = points
            .into_iter()
            .filter(|p| self.def.entity(*p).is_some() && !self.referred_to(*p, *p))
            .collect();
        if !lonely.is_empty() {
            self.drop_entities(&lonely);
        }
    }

    /// Removes each of `ends`, the end points of curves just removed, that
    /// only a Coincident with another of them still names, and that
    /// Coincident with it (mitcad#6870): one spline's own two ends, as
    /// `hold_ends` holds them, or the ends of two curves that both went. The
    /// other point is left for the caller, fixed when the one that goes was.
    /// Where something else names both, both stay held together.
    fn drop_held_ends(&mut self, ends: &BTreeSet<EntityUid>) {
        while let Some((gone, kept, active)) = self.idle_held_end(ends) {
            if active
                && self.def.entity(gone).is_some_and(|e| e.fixed)
                && let Some(e) = self.def.entity_mut(kept)
            {
                e.fixed = true;
            }
            // (The Coincident names it, so it goes too.)
            self.drop_entities(&BTreeSet::from([gone]));
        }
    }

    /// The next point [`SketchEdit::drop_held_ends`] removes, the one it is
    /// held at, and whether the Coincident is active. A point that a repair
    /// may not make another (`merge_order`: a pattern's, a block
    /// instance's, a projected one) is none.
    fn idle_held_end(&self, ends: &BTreeSet<EntityUid>) -> Option<(EntityUid, EntityUid, bool)> {
        let pair = |kind: &ConstraintKind| match *kind {
            ConstraintKind::Coincident {
                point: Ref::Point(a),
                entity: Ref::Point(b),
            } if a != b => Some((a, b)),
            _ => None,
        };
        let only_held = |gone: EntityUid, kept: EntityUid| {
            self.def.constraints.iter().all(|c| {
                c.kind.refs().iter().all(|r| r.uid() != gone)
                    || pair(&c.kind).is_some_and(|p| p == (gone, kept) || p == (kept, gone))
            }) && !self.referred_beside_constraints(gone, gone)
        };
        self.def
            .constraints
            .iter()
            .filter_map(|c| pair(&c.kind).map(|(a, b)| (a, b, c.active)))
            .filter(|(a, b, _)| ends.contains(a) && ends.contains(b))
            .flat_map(|(a, b, active)| [(a, b, active), (b, a, active)])
            .find(|&(gone, kept, _)| {
                only_held(gone, kept) && self.merge_order(kept, gone) == Some((kept, gone))
            })
    }

    /// Close with a Line: the two loose ends of the open outline `curve` is
    /// in joined by a line.
    pub fn close_with_line(&mut self, curve: EntityUid) -> Result<ClosedChain, String> {
        let e = self.curve(curve)?;
        if !self.repairable(e) {
            return Err(crate::said(
                "Close with a Line takes a profile curve of the sketch's own, not construction, \
                 projected, offset or pattern geometry",
                format!("{} is not a repairable profile curve", Ref::Curve(curve)),
            ));
        }
        let scope = self.repair_scope(None)?;
        let before = network(&self.def, &scope);
        let Some(&outline) = before.outline.get(&curve) else {
            return Err(format!("{} is not in the sketch", Ref::Curve(curve)));
        };
        let ends: Vec<LooseEnd> = before
            .loose
            .iter()
            .filter(|l| before.outline.get(&l.curve) == Some(&outline))
            .copied()
            .collect();
        if ends.is_empty() {
            return Err(crate::said(
                "the outline is closed already",
                format!("the outline of {} has no loose end", Ref::Curve(curve)),
            ));
        }
        if ends.len() != 2 {
            return Err(crate::said(
                "the outline branches and has more than two loose ends, so one line cannot close \
                 it: join its ends with Join Open Ends or draw the lines",
                format!(
                    "the outline of {} has {} loose ends",
                    Ref::Curve(curve),
                    ends.len()
                ),
            ));
        }
        let (a, b) = (ends[0], ends[1]);
        let gap = dist(a.at, b.at);
        let tiny = SAME * size_of(&self.def, &scope);
        let line = if gap <= tiny {
            self.join_pair(a, b, gap);
            None
        } else {
            if a.curve == b.curve
                && self
                    .def
                    .entity(a.curve)
                    .is_some_and(|e| matches!(e.kind, EntityKind::Line { .. }))
            {
                return Err(crate::said(
                    "a single line cannot be closed with another line",
                    format!("{} is one line", Ref::Curve(curve)),
                ));
            }
            Some(self.add_curve(EntityKind::Line {
                start: a.point,
                end: b.point,
                centerline: false,
            }))
        };
        let mut scope = scope;
        scope.extend(line);
        let after = network(&self.def, &scope).counts;
        Ok(ClosedChain {
            line,
            gap,
            before: before.counts,
            after,
        })
    }

    /// Remove Duplicates (see the module documentation); with
    /// `exact_only` only pieces of no length and curves the same as
    /// another (Check Sketch's safe repairs).
    pub fn remove_duplicates(
        &mut self,
        only: Option<&[EntityUid]>,
        exact_only: bool,
    ) -> Result<Vec<Duplicate>, String> {
        let scope = self.repair_scope(only)?;
        Ok(self.duplicates_in(&scope, exact_only))
    }

    pub(crate) fn duplicates_in(
        &mut self,
        scope: &BTreeSet<EntityUid>,
        exact_only: bool,
    ) -> Vec<Duplicate> {
        let mut out = Vec::new();
        for id in self.zero_length(scope) {
            if let Some(d) = self.remove_zero(id) {
                out.push(d);
            }
        }
        let rounds: &[Removal] = if exact_only {
            &[Removal::Same]
        } else {
            &[Removal::Same, Removal::On, Removal::Joined]
        };
        for how in rounds {
            let live: BTreeSet<EntityUid> = scope
                .iter()
                .copied()
                .filter(|id| self.def.entity(*id).is_some())
                .collect();
            let mut found = self.cleanups_of(*how, &|e: &Entity| live.contains(&e.id));
            if *how == Removal::Same {
                found.extend(
                    self.same_free_form(&live)
                        .into_iter()
                        .map(|(curve, kept)| (curve, kept, None)),
                );
            }
            for (curve, kept, join) in found {
                if self.def.entity(curve).is_none() || self.def.entity(kept).is_none() {
                    continue;
                }
                let at = self.middle_at(curve);
                if self.remove_into(curve, kept, join) {
                    out.push(Duplicate {
                        curve,
                        kept: Some(kept),
                        how: DuplicateKind::of(*how),
                        at,
                    });
                }
            }
        }
        out
    }

    /// The curve's middle as the definition places it (its first point
    /// when its shape is not known there).
    pub(crate) fn middle_at(&self, curve: EntityUid) -> P2 {
        let index = EntityIndex::new(&self.def.entities);
        let at = |p: EntityUid| index.point(p);
        let Some(e) = index.get(curve) else {
            return [0.0, 0.0];
        };
        if let Some(c) = crate::again::placed(&e.kind, &at) {
            let (lo, hi) = c.domain();
            return c.point(0.5 * (lo + hi));
        }
        e.kind
            .points()
            .first()
            .and_then(|p| at(*p))
            .unwrap_or([0.0, 0.0])
    }

    /// The curves of `scope` of no length (within [`SAME`] of the size).
    pub(crate) fn zero_length(&self, scope: &BTreeSet<EntityUid>) -> Vec<EntityUid> {
        let tiny = SAME * size_of(&self.def, scope);
        let index = EntityIndex::new(&self.def.entities);
        let at = |p: EntityUid| index.point(p);
        scope
            .iter()
            .copied()
            .filter(|id| {
                let Some(e) = index.get(*id) else {
                    return false;
                };
                match &e.kind {
                    EntityKind::FittedSpline { points, .. } => {
                        let places: Vec<P2> = points.iter().filter_map(|p| at(*p)).collect();
                        places
                            .first()
                            .is_some_and(|first| places.iter().all(|p| dist(*p, *first) <= tiny))
                    }
                    kind => crate::again::placed(kind, &at).is_some_and(|c| length(&c) <= tiny),
                }
            })
            .collect()
    }

    /// Removes a curve of no length, its ends joined into one point.
    fn remove_zero(&mut self, id: EntityUid) -> Option<Duplicate> {
        let e = self.def.entity(id)?.clone();
        let index = EntityIndex::new(&self.def.entities);
        let at = e
            .kind
            .ends()
            .map(|(s, _)| s)
            .or_else(|| e.kind.points().first().copied())
            .and_then(|p| index.point(p))
            .unwrap_or([0.0, 0.0]);
        if let Some((s, t)) = e.kind.ends()
            && s != t
        {
            let (kept, gone) = if self.used_by_curves(t, id) && !self.used_by_curves(s, id) {
                (t, s)
            } else {
                (s, t)
            };
            if self.ends_with_own_tangent(kept, gone) {
                // The piece closed a Fit Point Spline whose ends keep their
                // tangents (mitcad#6586).
                let place = EntityIndex::new(&self.def.entities).point(kept);
                if let Some(place) = place {
                    self.place_point(gone, place);
                }
                self.hold_ends(kept, gone);
            } else {
                self.unite_points(kept, gone);
            }
        }
        self.drop_curves(&[id].into_iter().collect());
        Some(Duplicate {
            curve: id,
            kept: None,
            how: DuplicateKind::ZeroLength,
            at,
        })
    }

    /// Fit point splines and conics the same as another of `scope` (Clean
    /// Up Projections compares the other kinds): (removed, kept), each
    /// removed once.
    pub(crate) fn same_free_form(
        &self,
        scope: &BTreeSet<EntityUid>,
    ) -> Vec<(EntityUid, EntityUid)> {
        let index = EntityIndex::new(&self.def.entities);
        let at = |p: EntityUid| index.point(p);
        let tol = SAME * size_of(&self.def, scope);
        let curves: Vec<&Entity> = scope
            .iter()
            .filter_map(|id| index.get(*id))
            .filter(|e| {
                matches!(
                    e.kind,
                    EntityKind::FittedSpline { .. } | EntityKind::Conic { .. }
                )
            })
            .collect();
        let places =
            |e: &Entity| -> Option<Vec<P2>> { e.kind.points().iter().map(|p| at(*p)).collect() };
        let boxes: Vec<(P2, P2)> = curves
            .iter()
            .map(|e| bounds(&places(e).unwrap_or_default()))
            .collect();
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        for_near_pairs(&boxes, tol, |i, j| pairs.push((i, j)));
        pairs.sort_unstable();
        let mut out = Vec::new();
        let mut used: BTreeSet<EntityUid> = BTreeSet::new();
        for (i, j) in pairs {
            let (a, b) = (curves[i], curves[j]);
            if used.contains(&a.id) || used.contains(&b.id) || a.construction != b.construction {
                continue;
            }
            let (Some(pa), Some(pb)) = (places(a), places(b)) else {
                continue;
            };
            let same_points = |reversed: bool| {
                pa.len() == pb.len()
                    && if reversed {
                        pa.iter()
                            .zip(pb.iter().rev())
                            .all(|(p, q)| dist(*p, *q) <= tol)
                    } else {
                        pa.iter().zip(pb.iter()).all(|(p, q)| dist(*p, *q) <= tol)
                    }
            };
            let same = match (&a.kind, &b.kind) {
                (
                    EntityKind::FittedSpline {
                        closed: ca,
                        tangents: ta,
                        ..
                    },
                    EntityKind::FittedSpline {
                        closed: cb,
                        tangents: tb,
                        ..
                    },
                ) => {
                    ca == cb
                        && ta.is_empty()
                        && tb.is_empty()
                        && (same_points(false) || (!ca && same_points(true)))
                }
                (EntityKind::Conic { rho: ra, .. }, EntityKind::Conic { rho: rb, .. }) => {
                    (ra - rb).abs() <= 1e-9 && (same_points(false) || same_points(true))
                }
                _ => false,
            };
            if same {
                let (kept, removed) = if a.id < b.id {
                    (a.id, b.id)
                } else {
                    (b.id, a.id)
                };
                used.insert(removed);
                out.push((removed, kept));
            }
        }
        out
    }

    /// Clean Up: Remove Duplicates, Join Open Ends, Merge Regions and Fit
    /// to Lines and Arcs when asked, then Check Sketch, as one edit.
    pub fn clean_up(
        &mut self,
        only: Option<&[EntityUid]>,
        options: &CleanUpOptions,
    ) -> Result<CleanedUp, String> {
        options.join.check()?;
        if let Some(fit) = &options.fit {
            fit.check()?;
        }
        let mut scope = self.repair_scope(only)?;
        let mark = self.next_entity_number();
        let mut out = CleanedUp {
            before: network(&self.def, &scope).counts,
            ..CleanedUp::default()
        };
        out.duplicates = self.duplicates_in(&scope, false);
        scope = self.carried(&scope, mark);
        out.joined = self.join_in(&scope, &options.join)?;
        scope = self.carried(&scope, mark);
        if options.merge_regions {
            out.merged = Some(self.merge_in(&scope)?);
            scope = self.carried(&scope, mark);
        }
        if let Some(fit) = &options.fit {
            out.fitted = Some(self.fit_in(&scope, fit)?);
            scope = self.carried(&scope, mark);
        }
        out.problems = self.check_in(&scope, &options.check)?;
        out.after = network(&self.def, &scope).counts;
        Ok(out)
    }
}

/// A curve's length, by its samples.
pub(crate) fn length(c: &Curve2) -> f64 {
    match c {
        Curve2::Line { a, b } => dist(*a, *b),
        Curve2::Circle { radius, .. } => std::f64::consts::TAU * radius.abs(),
        Curve2::Arc {
            radius, start, end, ..
        } => radius.abs() * (end - start).abs(),
        _ => {
            let (lo, hi) = c.domain();
            c.sample(lo, hi).windows(2).map(|w| dist(w[0], w[1])).sum()
        }
    }
}

/// The bounds of points.
fn bounds(points: &[P2]) -> (P2, P2) {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for p in points {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    (lo, hi)
}
