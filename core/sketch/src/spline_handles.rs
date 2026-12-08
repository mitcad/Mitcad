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
//! - Handle lengths are in sketch millimetres (fit point to tip, as drawn);
//!   angles go from the handle to a line's direction (start to end,
//!   reversed with `reverse`), a sketch axis's, or another handle's.
//!
//! [`Solved::store`]: crate::solve::Solved::store

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use super::geometry::{Curve2, P2, add, cross, dot, scale, sub};
use super::spline_tangents::HandleSide;
use crate::ids::{EntityUid, IdError};

/// A tangent handle of a fit point spline: the tip on `side` of its fit
/// point `point`. Written `"c4:p3:after"` or `"c4:p3:before"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    let crate::EntityKind::FittedSpline { points, closed, .. } = &e.kind else {
        return Err(format!(
            "{what}: {curve} is a {}, expected fitted_spline",
            e.kind.type_name()
        ));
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
                return Err(format!(
                    "{what}: {name} is a {}, expected line",
                    e.kind.type_name()
                ));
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

/// Checks the handles of a handle constraint (`what` names it) against the
/// sketch: [`check_handle`] for each and [`check_handle_to`] or
/// [`check_two`] for what it relates them to. Nothing for another kind.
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
        K::HandleParallel { handle, to } | K::HandlePerpendicular { handle, to } => {
            check_handle(index, equations, what, *handle)?;
            check_handle_to(index, equations, what, *handle, *to)
        }
        K::HandleEqual { a, b } => {
            check_handle(index, equations, what, *a)?;
            check_handle(index, equations, what, *b)?;
            check_two(what, *a, *b)
        }
        _ => Ok(()),
    }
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
        _ => Ok(()),
    }
}
