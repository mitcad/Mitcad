// SPDX-License-Identifier: MIT
//! Constraints and dimensions on the tangent handles of fit point splines
//! (mitcad#3619): a handle ([`HandleRef`], `"c4:p3:after"`) is the tip
//! before or after a fit point (`spline_tangents.rs`, mitcad#2627) of an
//! editable fit point spline, and the handle constraints
//! (`handle_horizontal`, `handle_vertical`, `handle_parallel`,
//! `handle_perpendicular`, `handle_equal`) and dimensions
//! (`handle_length`, `handle_angle`) hold it as a line from its fit point
//! to its tip, so that a spline can be fully constrained without
//! construction lines.
//!
//! - A fit point named by an active handle constraint or a driving handle
//!   dimension has a free tangent in the solve
//!   ([`mitcad_solver::System::add_fitted_spline_with_handles`]): two
//!   degrees of freedom, its own tangent (or the automatic one it had) as
//!   the start, which the handles' constraints take away. The solved
//!   tangent is stored as the fit point's own tangent ([`Solved::store`]),
//!   so that the curve keeps its shape when the constraints go.
//! - The two sides of a fit point share its tangent: they stay opposite,
//!   also at a closed spline's seam, and a relation between them is
//!   refused. An end a tangency holds keeps its direction (only the
//!   length is free); an end a smooth join holds follows the join, so a
//!   handle constraint there is redundant or in conflict as any other.
//! - A merge of points and the repairs keep a relation of the handles of two
//!   fit points; it goes when both are then at one fit point
//!   (`share_fit_point`) or the spline no longer has one (`any_lost`,
//!   mitcad#6584). Remove Point drops what names a handle it takes away
//!   (`SketchEdit::drop_lost_handles`, mitcad#6586), and so do Trim, Break
//!   and Split at Point, whose pieces are splines by control points without
//!   handles (`reshape` in `modify.rs`, mitcad#6891).
//! - Handle lengths are in sketch millimetres (fit point to tip, as drawn);
//!   angles go from the handle to a line's direction (start to end,
//!   reversed with `reverse`), a sketch axis's, or another handle's.
//! - With other geometry (mitcad#6707): a handle as long as a line
//!   (`handle_equal`), on one line with one (`handle_collinear`) and
//!   tangent to a circle or an arc (`handle_tangent`); and its tip as a
//!   point ([`crate::Ref::Tip`], written as the handle) in the point slots
//!   of Coincident, Horizontal, Vertical, Symmetry and the distances. In
//!   the solve a point of its own stands at the tip
//!   ([`mitcad_solver::Constraint::HandleTip`]) and a line from the fit
//!   point to it for the handle; neither adds freedom.
//!
//! [`Solved::store`]: crate::solve::Solved::store

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use super::geometry::{Curve2, Nurbs, P2, add, cross, dot, scale, sub};
use super::spline_tangents::HandleSide;
use crate::ids::{EntityUid, IdError};

/// A tangent handle of a fit point spline: the tip on `side` of its fit
/// point `point`. Written `"c4:p3:after"` or `"c4:p3:before"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct HandleRef {
    pub curve: EntityUid,
    pub point: EntityUid,
    pub side: HandleSide,
}

impl fmt::Display for HandleRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:p{}:{}",
            self.curve.curve_name(),
            self.point.0,
            match self.side {
                HandleSide::Before => "before",
                HandleSide::After => "after",
            }
        )
    }
}

impl FromStr for HandleRef {
    type Err = IdError;

    fn from_str(text: &str) -> Result<Self, IdError> {
        let bad = || IdError::new("handle", text, "c<number>:p<number>:before or after");
        let mut parts = text.split(':');
        let (Some(curve), Some(point), Some(side), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(bad());
        };
        let curve = EntityUid::parse_curve(curve).map_err(|_| bad())?;
        let point = crate::point_serde::parse(point).map_err(|_| bad())?;
        let side = match side {
            "before" => HandleSide::Before,
            "after" => HandleSide::After,
            _ => return Err(bad()),
        };
        Ok(Self { curve, point, side })
    }
}

impl Serialize for HandleRef {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for HandleRef {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text: String = Deserialize::deserialize(d)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

impl HandleRef {
    /// The same handle on the copies of its spline and fit point.
    pub fn remapped(self, map: impl Fn(EntityUid) -> EntityUid) -> Self {
        Self {
            curve: map(self.curve),
            point: map(self.point),
            side: self.side,
        }
    }

    /// The handle on the other side of the same fit point.
    pub fn opposite(self) -> Self {
        Self {
            side: match self.side {
                HandleSide::Before => HandleSide::After,
                HandleSide::After => HandleSide::Before,
            },
            ..self
        }
    }

    /// The fit point it is at, the same for both sides.
    pub fn fit_point(self) -> (EntityUid, EntityUid) {
        (self.curve, self.point)
    }

    /// Whether a spline through `points` (in order; `closed` for a closed
    /// one) has it: an open spline has no handle before its start or after
    /// its end.
    pub fn is_in(self, points: &[EntityUid], closed: bool) -> bool {
        let Some(j) = points.iter().position(|p| *p == self.point) else {
            return false;
        };
        closed
            || match self.side {
                HandleSide::Before => j > 0,
                HandleSide::After => j + 1 < points.len(),
            }
    }
}

/// Whether two of the handles a constraint or dimension names are at one
/// fit point of one spline, so that it says nothing (mitcad#6584): the same
/// handle twice, or its two sides, which share one tangent and which
/// [`check_two`] refuses. The handles of two fit points of one spline are
/// two, as are those of two splines that share a fit point.
pub(crate) fn share_fit_point(handles: &[HandleRef]) -> bool {
    handles
        .iter()
        .enumerate()
        .any(|(i, h)| handles[..i].iter().any(|o| o.fit_point() == h.fit_point()))
}

/// Whether a spline no longer has one of the `handles` a constraint or
/// dimension names (mitcad#6584): a spline whose own two ends a repair
/// joined, or one a removed duplicate that ran the other way went into, has
/// no handle where one of its ends had it.
pub(crate) fn any_lost(index: &crate::EntityIndex<'_>, handles: &[HandleRef]) -> bool {
    handles
        .iter()
        .any(|h| match index.get(h.curve).map(|e| &e.kind) {
            Some(crate::EntityKind::FittedSpline { points, closed, .. }) => {
                !h.is_in(points, *closed)
            }
            _ => true,
        })
}

impl crate::edit::SketchEdit<'_> {
    /// Drops the constraints and dimensions that name a tangent handle its
    /// spline no longer has ([`any_lost`], mitcad#6586). The fit point's own
    /// tangent stays, so the curve keeps its direction there. Returns what
    /// it dropped.
    pub(crate) fn drop_lost_handles(&mut self) -> std::collections::BTreeSet<crate::ConstraintUid> {
        let index = crate::EntityIndex::new(&self.def.entities);
        let lost: std::collections::BTreeSet<crate::ConstraintUid> = self
            .def
            .constraints
            .iter()
            .filter(|c| any_lost(&index, &c.kind.handles()))
            .map(|c| c.id)
            .chain(
                self.def
                    .dimensions
                    .iter()
                    .filter(|d| any_lost(&index, &d.kind.handles()))
                    .map(|d| d.id),
            )
            .collect();
        if !lost.is_empty() {
            self.drop_constraints(&lost);
        }
        lost
    }
}

/// What a handle relation refers to: a line (a sketch axis is a line) or
/// another handle. Written as its id: `"c5"` or `"c4:p3:after"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandleTo {
    Line(EntityUid),
    Handle(HandleRef),
}

impl fmt::Display for HandleTo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Line(line) => f.write_str(&line.curve_name()),
            Self::Handle(h) => h.fmt(f),
        }
    }
}

impl FromStr for HandleTo {
    type Err = IdError;

    fn from_str(text: &str) -> Result<Self, IdError> {
        if text.contains(':') {
            text.parse().map(Self::Handle)
        } else {
            EntityUid::parse_curve(text)
                .map(Self::Line)
                .map_err(|_| IdError::new("line or handle", text, "c<number> or a handle"))
        }
    }
}

impl Serialize for HandleTo {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for HandleTo {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text: String = Deserialize::deserialize(d)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

impl HandleTo {
    /// The same reference on copies.
    pub fn remapped(self, map: impl Fn(EntityUid) -> EntityUid) -> Self {
        match self {
            Self::Line(line) => Self::Line(map(line)),
            Self::Handle(h) => Self::Handle(h.remapped(map)),
        }
    }

    /// The handle it is, if it is one.
    pub fn handle(self) -> Option<HandleRef> {
        match self {
            Self::Handle(h) => Some(h),
            Self::Line(_) => None,
        }
    }
}

/// The handles of one fit point of a solved fit point spline, as the
/// solve leaves them (for measuring handle dimensions).
#[derive(Debug, Clone, PartialEq)]
pub struct FitHandle {
    pub point: EntityUid,
    pub at: P2,
    pub before: Option<P2>,
    pub after: Option<P2>,
}

/// The handles of a solved fit point spline through `points` (in order;
/// `closed` for a closed one) placed at `place`, from its solved curve:
/// each fit point's tips a third of the neighbouring stretch's parameter
/// span along the derivative there, as `spline_tangents::tangent_handles`
/// places them. None for a curve not solved as a spline through them.
pub fn fit_handles(
    points: &[EntityUid],
    closed: bool,
    place: impl Fn(EntityUid) -> Option<P2>,
    curve: &Curve2,
) -> Option<Vec<FitHandle>> {
    let Curve2::Nurbs(nurbs) = curve else {
        return None;
    };
    let n = points.len();
    let stretches = if closed { n } else { n.checked_sub(1)? };
    if stretches == 0 {
        return None;
    }
    // Every inner fit point's parameter is a knot (twice where it has its
    // own tangent), and there are no other inner knots.
    let (lo, hi) = nurbs.domain();
    let mut params = vec![lo];
    for &k in &nurbs.knots {
        if k > lo && k < hi && params.last() != Some(&k) {
            params.push(k);
        }
    }
    params.push(hi);
    if params.len() != stretches + 1 {
        return None;
    }
    let mut out = Vec::with_capacity(n);
    for (j, point) in points.iter().enumerate() {
        let at = place(*point)?;
        let d1 = curve.eval(params[j])[1];
        let before = if j > 0 {
            Some(params[j] - params[j - 1])
        } else if closed {
            Some(params[n] - params[n - 1])
        } else {
            None
        };
        let after = (closed || j + 1 < n).then(|| params[j + 1] - params[j]);
        out.push(FitHandle {
            point: *point,
            at,
            before: before.map(|span| sub(at, scale(d1, span / 3.0))),
            after: after.map(|span| add(at, scale(d1, span / 3.0))),
        });
    }
    Some(out)
}

/// A handle's vector from its fit point to its tip in `handles` (a
/// solve's), none for one it does not have.
pub fn handle_vector(
    handles: &std::collections::BTreeMap<EntityUid, Vec<FitHandle>>,
    h: HandleRef,
) -> Option<P2> {
    let fit = handles.get(&h.curve)?.iter().find(|f| f.point == h.point)?;
    let tip = match h.side {
        HandleSide::Before => fit.before,
        HandleSide::After => fit.after,
    }?;
    Some(sub(tip, fit.at))
}

/// Where a handle's tip is in `handles` (a solve's, mitcad#6707), none for
/// a handle it does not have.
pub fn handle_tip(
    handles: &std::collections::BTreeMap<EntityUid, Vec<FitHandle>>,
    h: HandleRef,
) -> Option<P2> {
    let fit = handles.get(&h.curve)?.iter().find(|f| f.point == h.point)?;
    match h.side {
        HandleSide::Before => fit.before,
        HandleSide::After => fit.after,
    }
}

/// Where a handle's tip is by a spline as stored (mitcad#6707): the curve
/// the solve makes through its fit points where `at` has them, with their
/// own tangents. None for another curve and a side it has no handle on.
pub(crate) fn stored_tip(
    kind: &crate::EntityKind,
    h: HandleRef,
    at: impl Fn(EntityUid) -> Option<P2>,
) -> Option<P2> {
    let crate::EntityKind::FittedSpline {
        points,
        closed,
        tangents,
    } = kind
    else {
        return None;
    };
    let places: Vec<P2> = points.iter().map(|p| at(*p)).collect::<Option<_>>()?;
    let own = super::spline_tangents::by_point(points, tangents);
    let made = mitcad_solver::fitted_spline_2d(&places, *closed, &own)?;
    let curve = Curve2::Nurbs(Nurbs {
        degree: made.degree,
        control: made.control_points,
        weights: made.weights,
        knots: made.knots,
    });
    let handles = fit_handles(points, *closed, &at, &curve)?;
    handle_tip(&[(h.curve, handles)].into_iter().collect(), h)
}

/// The angle from a handle's vector `a` to the direction `b` (reversed
/// with `reverse`), 0 to pi.
pub fn handle_angle(a: P2, b: P2, reverse: bool) -> f64 {
    let b = if reverse { scale(b, -1.0) } else { b };
    cross(a, b).abs().atan2(dot(a, b))
}

/// Checks a handle against the sketch (`what` names the constraint or
/// dimension): a fit point of a fit point spline that is no equation
/// curve, on a side the spline has there (an open spline has no handle
/// before its start or after its end).
pub(crate) fn check_handle(
    index: &crate::EntityIndex<'_>,
    equations: &[crate::equation::EquationCurve],
    what: &str,
    h: HandleRef,
) -> Result<(), String> {
    let curve = h.curve.curve_name();
    let e = index
        .get(h.curve)
        .ok_or_else(|| format!("{what}: {curve} does not exist"))?;
    // Whole messages, without the curve's kind as a word in them
    // (mitcad#4798).
    let crate::EntityKind::FittedSpline { points, closed, .. } = &e.kind else {
        return Err(format!("{what}: {curve} is not a fit point spline"));
    };
    let j = points
        .iter()
        .position(|p| *p == h.point)
        .ok_or_else(|| format!("{what}: p{} is not a fit point of {curve}", h.point.0))?;
    if equations.iter().any(|q| q.curve == h.curve) {
        return Err(format!(
            "{what}: an equation curve follows its formulas and has no tangent handles"
        ));
    }
    if !closed && j == 0 && h.side == HandleSide::Before {
        return Err(format!(
            "{what}: an open spline has no handle before its start"
        ));
    }
    if !closed && j + 1 == points.len() && h.side == HandleSide::After {
        return Err(format!(
            "{what}: an open spline has no handle after its end"
        ));
    }
    Ok(())
}

/// Checks what a handle relation refers to: a line or another handle,
/// not the other side of the same fit point (both sides share its
/// tangent).
pub(crate) fn check_handle_to(
    index: &crate::EntityIndex<'_>,
    equations: &[crate::equation::EquationCurve],
    what: &str,
    handle: HandleRef,
    to: HandleTo,
) -> Result<(), String> {
    match to {
        HandleTo::Line(line) => {
            let name = line.curve_name();
            let e = index
                .get(line)
                .ok_or_else(|| format!("{what}: {name} does not exist"))?;
            if !matches!(e.kind, crate::EntityKind::Line { .. }) {
                return Err(format!("{what}: {name} is not a line"));
            }
            Ok(())
        }
        HandleTo::Handle(other) => {
            check_handle(index, equations, what, other)?;
            check_two(what, handle, other)
        }
    }
}

/// Refuses a relation between a handle and itself or the other side of
/// its fit point.
pub(crate) fn check_two(what: &str, a: HandleRef, b: HandleRef) -> Result<(), String> {
    if a.fit_point() == b.fit_point() {
        return Err(format!(
            "{what}: the two sides of a fit point share one tangent"
        ));
    }
    Ok(())
}

/// Checks the handles of a constraint (`what` names it) against the
/// sketch: [`check_handle`] for each and [`check_handle_to`] for what it
/// relates them to, and the handles whose tips it takes as points
/// (mitcad#6707). Nothing for a kind that names none.
pub(crate) fn check_constraint(
    index: &crate::EntityIndex<'_>,
    equations: &[crate::equation::EquationCurve],
    what: &str,
    kind: &crate::ConstraintKind,
) -> Result<(), String> {
    use crate::ConstraintKind as K;
    match kind {
        K::HandleHorizontal { handle } | K::HandleVertical { handle } => {
            check_handle(index, equations, what, *handle)
        }
        K::HandleParallel { handle, to }
        | K::HandlePerpendicular { handle, to }
        | K::HandleCollinear { handle, to }
        | K::HandleEqual { a: handle, b: to } => {
            check_handle(index, equations, what, *handle)?;
            check_handle_to(index, equations, what, *handle, *to)
        }
        K::HandleTangent { handle, curve } => {
            check_handle(index, equations, what, *handle)?;
            let name = curve.curve_name();
            let e = index
                .get(*curve)
                .ok_or_else(|| format!("{what}: {name} does not exist"))?;
            if !matches!(
                e.kind,
                crate::EntityKind::Circle { .. } | crate::EntityKind::Arc { .. }
            ) {
                return Err(format!("{what}: {name} is not a circle or an arc"));
            }
            Ok(())
        }
        _ => {
            check_tips(index, equations, what, &kind.tips())?;
            let K::Coincident { point, entity } = kind else {
                return Ok(());
            };
            // The tip on what it hangs on says nothing it could keep.
            for (tip, other) in [(point, entity), (entity, point)] {
                let Some(h) = tip.tip() else {
                    continue;
                };
                if *other == crate::Ref::Point(h.point) {
                    return Err(format!(
                        "{what}: a handle's tip cannot be at the handle's own fit point"
                    ));
                }
                if *other == crate::Ref::Curve(h.curve) {
                    return Err(format!(
                        "{what}: a handle's tip cannot be held on its own spline"
                    ));
                }
            }
            Ok(())
        }
    }
}

/// Checks the handles whose tips a constraint or dimension takes as points
/// (mitcad#6707): each one its spline has, and not the two sides of one
/// fit point.
fn check_tips(
    index: &crate::EntityIndex<'_>,
    equations: &[crate::equation::EquationCurve],
    what: &str,
    tips: &[HandleRef],
) -> Result<(), String> {
    for (i, h) in tips.iter().enumerate() {
        check_handle(index, equations, what, *h)?;
        for other in &tips[..i] {
            check_two(what, *other, *h)?;
        }
    }
    Ok(())
}

/// Whether a constraint or dimension that names these handles says nothing
/// (mitcad#6707): one fit point's handles twice, or, for a `coincident`, a
/// tip at its own fit point or on its own spline. `operands` are its
/// references with a tip as itself.
pub(crate) fn names_twice(
    operands: &[crate::Ref],
    handles: &[HandleRef],
    coincident: bool,
) -> bool {
    let shared = handles.iter().enumerate().any(|(i, h)| {
        handles[..i]
            .iter()
            .any(|other| other.fit_point() == h.fit_point())
    });
    shared
        || (coincident
            && operands.iter().any(|r| match *r {
                crate::Ref::Point(p) => handles.iter().any(|h| h.point == p),
                crate::Ref::Curve(c) => handles.iter().any(|h| h.curve == c),
                crate::Ref::Mid(_) | crate::Ref::Tip(_) => false,
            }))
}

/// [`check_constraint`] for a handle dimension.
pub(crate) fn check_dimension(
    index: &crate::EntityIndex<'_>,
    equations: &[crate::equation::EquationCurve],
    what: &str,
    kind: &crate::DimensionKind,
) -> Result<(), String> {
    use crate::DimensionKind as D;
    match kind {
        D::HandleLength { handle } => check_handle(index, equations, what, *handle),
        D::HandleAngle { handle, to, .. } => {
            check_handle(index, equations, what, *handle)?;
            check_handle_to(index, equations, what, *handle, *to)
        }
        _ => check_tips(index, equations, what, &kind.tips()),
    }
}

impl crate::edit::SketchEdit<'_> {
    /// How many degrees of freedom the constraint `id` just added gives the
    /// sketch before it takes any (mitcad#6707): two for each fit point it
    /// is the first to name a handle of, whose tangent the solve `before`
    /// took as given, one where a tangency holds the direction there, none
    /// where a smooth join holds the end. With them in the freedom before,
    /// a constraint that is redundant only in part (Collinear with a line
    /// the fit point lies on already) still takes some away
    /// ([`crate::edit::Freedom::implied_in_full`]).
    pub fn freed_by(&self, id: crate::ConstraintUid, before: &crate::solve::Solved) -> usize {
        use super::spline_tangents::{HandleDrag, held_ends};
        let Some(c) = self.def.constraints.iter().find(|c| c.id == id) else {
            return 0;
        };
        let mut fit_points: Vec<(EntityUid, EntityUid)> =
            c.kind.handles().iter().map(|h| h.fit_point()).collect();
        fit_points.sort();
        fit_points.dedup();
        fit_points
            .into_iter()
            .filter(|(curve, point)| {
                let free = before.tangents.get(curve);
                !free.is_some_and(|f| f.iter().any(|(p, _)| p == point))
            })
            .map(|(curve, point)| {
                let Some(crate::EntityKind::FittedSpline { points, closed, .. }) =
                    self.def.entity(curve).map(|e| &e.kind)
                else {
                    return 0;
                };
                let ends = held_ends(&self.def, before, curve, points, *closed);
                let held = if points.first() == Some(&point) {
                    ends[0]
                } else if points.last() == Some(&point) {
                    ends[1]
                } else {
                    HandleDrag::Free
                };
                match held {
                    HandleDrag::Held => 0,
                    HandleDrag::Length => 1,
                    _ => 2,
                }
            })
            .sum()
    }

    /// For the constraint `id` just added between a handle or its tip and
    /// other geometry (mitcad#6707): the sketch's positions set to its
    /// solution with everything but the handles' own splines held still
    /// (fixes the definition does not keep), the splines' points held too,
    /// so that the handle goes to the geometry. That solution is the start
    /// of the edit's own solve, which then has nothing to move. Whether it
    /// did: nothing changes for any other constraint, nor where the handle
    /// cannot meet the geometry as it is, when the solve moves both.
    pub fn place_handle(&mut self, id: crate::ConstraintUid) -> bool {
        use crate::ConstraintKind as K;
        let Some(kind) = self
            .def
            .constraints
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.kind.clone())
        else {
            return false;
        };
        let with_geometry = match &kind {
            K::HandleCollinear { to, .. } | K::HandleEqual { b: to, .. } => to.handle().is_none(),
            K::HandleTangent { .. } => true,
            _ => !kind.tips().is_empty(),
        };
        if !with_geometry {
            return false;
        }
        let handles = kind.handles();
        let mut held = self.def.clone();
        for e in &mut held.entities {
            if !handles.iter().any(|h| h.curve == e.id) {
                e.fixed = true;
            }
        }
        match self.solve_def(&held) {
            Ok(solved) if solved.status.conflicts.is_empty() => {
                solved.store(&mut self.def.entities);
                true
            }
            _ => false,
        }
    }
}
