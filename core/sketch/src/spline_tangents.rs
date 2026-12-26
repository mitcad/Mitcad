// SPDX-License-Identifier: MIT
//! Tangent handles of fit point splines (mitcad#2627): Bezier-style
//! handles that shape a spline through fit points without moving them.
//!
//! - A fit point's tangent is automatic (the cubic through the points
//!   chooses it, as before) or its own: [`FitTangent`], kept in the
//!   spline's `tangents`. Its value is the derivative `dC/ds` in the chord
//!   length `s` (millimetres along the chords between the fit points): its
//!   direction is the curve's there and its length the tangent's influence,
//!   one about the speed of an automatic tangent. It does not depend on
//!   the sketch's size, so it stays as the fit points move or the sketch
//!   scales; a turn or a mirror of the spline turns it with it.
//! - The solver ([`mitcad_solver::System::add_fitted_spline_with_tangents`])
//!   keeps that tangent at the point: an inner point's two sides stay
//!   aligned (the curve is C1 there, C2 elsewhere), and an end takes it in
//!   place of its natural end condition. Splines without own tangents are
//!   exactly as before.
//! - Each fit point has a handle ([`tangent_handles`]): a tip before it
//!   and one after it (an open spline's ends one), a third of the
//!   neighbouring stretch's parameter span along the curve's derivative:
//!   for a cubic stretch, its Bezier control points next to the fit point.
//!   Dragging a tip ([`SketchEdit::set_spline_tangent`] with
//!   [`TangentChange::Handle`]) gives the point its own tangent: the tip's
//!   direction and its distance, three times its distance over the
//!   stretch's chord. The point stays where it is.
//! - Constraints keep acting: an end held tangent to another curve keeps
//!   the tangency's direction, and its handle changes only the tangent's
//!   length ([`HandleDrag::Length`]); an end joined smoothly (curvature
//!   too) is held by the join entirely ([`HandleDrag::Held`]).
//! - A handle keeps to its own relations as a point keeps to a point's
//!   (mitcad#4728): a driving handle length holds the tangent's length, so
//!   a drag only turns it ([`HandleDrag::Turn`]); a driving handle angle,
//!   or a handle made level, plumb, parallel, perpendicular or collinear
//!   to a line or tangent to a circle (mitcad#6707), holds its direction,
//!   so a drag only changes its length ([`HandleDrag::Length`]); both held,
//!   or its tip held on a point (mitcad#6707), a drag is refused in words
//!   ([`HandleDrag::Fixed`]). Relations to another handle (equal lengths,
//!   an angle or parallel to it), a length equal to a line's and a tip on
//!   a curve leave the drag to the solve, which keeps them as before.

use serde::{Deserialize, Serialize};

use super::def::SketchDef;
use super::edit::SketchEdit;
use super::geometry::{Curve2, P2, add, dist, dot, norm, scale, sub, unit};
use super::solve::Solved;
use super::{ConstraintKind, EntityKind};
use crate::ids::EntityUid;
use crate::spatial::SpatialSplineEnd;

/// A fit point's own tangent (mitcad#2627): `tangent` is `dC/ds` in the
/// chord length (see the module documentation).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FitTangent {
    #[serde(with = "crate::point_serde")]
    pub point: EntityUid,
    pub tangent: [f64; 2],
}

/// Each fit point's own tangent, in the order of `points`, none where it
/// is automatic: what the solver takes.
pub fn by_point(points: &[EntityUid], tangents: &[FitTangent]) -> Vec<Option<[f64; 2]>> {
    points
        .iter()
        .map(|p| tangents.iter().find(|t| t.point == *p).map(|t| t.tangent))
        .collect()
}

/// Checks a spline's own tangents: each at one of its fit points, once,
/// finite and of a length.
pub(crate) fn check(points: &[EntityUid], tangents: &[FitTangent]) -> Result<(), String> {
    for (i, t) in tangents.iter().enumerate() {
        if !points.contains(&t.point) {
            return Err(format!(
                "the tangent of p{} is at no fit point of the spline",
                t.point.0
            ));
        }
        if tangents[..i].iter().any(|o| o.point == t.point) {
            return Err(format!("p{} has two tangents", t.point.0));
        }
        check_value(t.tangent)?;
    }
    Ok(())
}

/// A tangent value: finite and of a length.
fn check_value(tangent: P2) -> Result<(), String> {
    if !tangent.iter().all(|v| v.is_finite()) {
        return Err("a fit point's tangent must be finite".to_owned());
    }
    if norm(tangent) <= MIN_LENGTH {
        return Err("a fit point's tangent needs a length: it cannot be zero".to_owned());
    }
    Ok(())
}

/// The shortest own tangent (`dC/ds`): shorter ones are refused, as a
/// tangent of no length gives the curve a cusp.
const MIN_LENGTH: f64 = 1e-6;

/// Maps the own tangents of a fit point spline by the linear part `m` of a
/// map of its points (a turn, a mirror, a scaling): `m d` over the map's
/// scale, as the chord length scales with the map. Other kinds are left.
pub(crate) fn map_tangents(kind: &mut EntityKind, m: [[f64; 2]; 2]) {
    let EntityKind::FittedSpline { tangents, .. } = kind else {
        return;
    };
    let size = (m[0][0] * m[1][1] - m[0][1] * m[1][0]).abs().sqrt();
    if !(size > 0.0 && size.is_finite()) {
        return;
    }
    for t in tangents.iter_mut() {
        let d = t.tangent;
        t.tangent = [
            (m[0][0] * d[0] + m[0][1] * d[1]) / size,
            (m[1][0] * d[0] + m[1][1] * d[1]) / size,
        ];
    }
}

/// How a handle's drag changes its fit point's tangent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HandleDrag {
    /// Its direction and length.
    Free,
    /// Its length only: a tangency with another curve holds the direction
    /// at this end, or a handle angle or a handle relation to a line does
    /// (mitcad#4728).
    Length,
    /// Nothing: a smooth join with another curve holds this end's tangent
    /// and curvature.
    Held,
    /// Its direction only: a driving handle length holds its length
    /// (mitcad#4728).
    Turn,
    /// Nothing: its handle dimensions or relations hold its length and its
    /// direction (mitcad#4728). Its tips are shown, and a drag of one is
    /// refused in words.
    Fixed,
}

/// What the relations of the fit point `point` of the fit point spline
/// `curve` hold of its tangent (mitcad#4728): its length (a driving handle
/// length on either side), its direction (a driving handle angle to a
/// line, a handle made level, plumb, parallel or perpendicular to a
/// line, on one line with it or tangent to a circle or an arc,
/// mitcad#6707). A tip held on a point (mitcad#6707), or both across and up
/// from points, holds both. Inactive ones and driven dimensions hold
/// nothing; relations to another handle, a handle as long as a line, a tip
/// on a curve and one with a single distance are left to the solve.
fn relations_hold(def: &SketchDef, curve: EntityUid, point: EntityUid) -> (bool, bool) {
    use crate::DimensionKind as D;
    use crate::Ref;
    use crate::spline_handles::HandleTo;
    let ours = |h: &crate::spline_handles::HandleRef| h.fit_point() == (curve, point);
    // The other of two positions when one is our tip, as far as it holds
    // the tip: not another handle's tip, which may move with it.
    let from = |a: &Ref, b: &Ref| {
        let our_tip = |r: &Ref| r.tip().is_some_and(|h| ours(&h));
        let holds = |r: &Ref| matches!(r, Ref::Point(_) | Ref::Mid(_));
        (our_tip(a) && holds(b)) || (our_tip(b) && holds(a))
    };
    let mut length = false;
    let mut direction = false;
    // Whether the tip is held across (x) and up (y).
    let mut place = [false; 2];
    for d in def
        .dimensions
        .iter()
        .filter(|d| d.active && d.value.is_some())
    {
        match &d.kind {
            D::HandleLength { handle } if ours(handle) => length = true,
            D::HandleAngle {
                handle,
                to: HandleTo::Line(_),
                ..
            } if ours(handle) => direction = true,
            D::HorizontalDistance { a, b, .. } if from(a, b) => place[0] = true,
            D::VerticalDistance { a, b, .. } if from(a, b) => place[1] = true,
            _ => {}
        }
    }
    for c in def.constraints.iter().filter(|c| c.active) {
        match &c.kind {
            ConstraintKind::HandleHorizontal { handle }
            | ConstraintKind::HandleVertical { handle }
            | ConstraintKind::HandleParallel {
                handle,
                to: HandleTo::Line(_),
            }
            | ConstraintKind::HandlePerpendicular {
                handle,
                to: HandleTo::Line(_),
            }
            | ConstraintKind::HandleCollinear {
                handle,
                to: HandleTo::Line(_),
            }
            | ConstraintKind::HandleTangent { handle, .. }
                if ours(handle) =>
            {
                direction = true;
            }
            ConstraintKind::Coincident { point, entity } if from(point, entity) => {
                place = [true; 2];
            }
            ConstraintKind::VerticalPoints { a, b } if from(a, b) => place[0] = true,
            ConstraintKind::HorizontalPoints { a, b } if from(a, b) => place[1] = true,
            _ => {}
        }
    }
    let placed = place == [true; 2];
    (length || placed, direction || placed)
}

/// Whether an active Coincident holds a tip of the fit point `point` of
/// the spline `curve` on a point or a midpoint (mitcad#6707).
fn tip_on_point(def: &SketchDef, curve: EntityUid, point: EntityUid) -> bool {
    use crate::Ref;
    let ours = |r: Ref| r.tip().is_some_and(|h| h.fit_point() == (curve, point));
    let holds = |r: Ref| matches!(r, Ref::Point(_) | Ref::Mid(_));
    def.constraints
        .iter()
        .filter(|c| c.active)
        .any(|c| match c.kind {
            ConstraintKind::Coincident {
                point: a,
                entity: b,
            } => (ours(a) && holds(b)) || (ours(b) && holds(a)),
            _ => false,
        })
}

/// How a drag changes a fit point's tangent, its end held as `end`
/// ([`held_ends`]) and its relations holding its length and direction as
/// `held` ([`relations_hold`]).
fn drag_of(end: HandleDrag, held: (bool, bool)) -> HandleDrag {
    if end == HandleDrag::Held {
        return HandleDrag::Held;
    }
    let direction = held.1 || end == HandleDrag::Length;
    match (held.0, direction) {
        (true, true) => HandleDrag::Fixed,
        (true, false) => HandleDrag::Turn,
        (false, true) => HandleDrag::Length,
        (false, false) => HandleDrag::Free,
    }
}

/// The handle of one fit point of a solved fit point spline.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TangentHandle {
    #[serde(with = "crate::point_serde")]
    pub point: EntityUid,
    /// Where the fit point is.
    pub at: P2,
    /// The curve's tangent `dC/ds` there as solved (the fit point's own
    /// tangent, or its automatic one).
    pub tangent: P2,
    /// Whether the fit point has a tangent of its own.
    pub own: bool,
    /// The tip before the point (none at an open spline's start).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<P2>,
    /// The tip after the point (none at an open spline's end).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<P2>,
    pub drag: HandleDrag,
}

/// The side of a fit point a handle's tip is on.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum HandleSide {
    /// Towards the previous fit point.
    Before,
    /// Towards the next fit point.
    #[default]
    After,
}

/// What [`SketchEdit::set_spline_tangent`] does to a fit point's tangent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TangentChange {
    /// Its own tangent `dC/ds` (where a tangency holds the direction, only
    /// its length counts).
    Set(P2),
    /// Its handle's tip on `side` dragged to `to`.
    Handle { side: HandleSide, to: P2 },
    /// Automatic again.
    Automatic,
}

/// A solved fit point spline: its fit points, where they are, their curve
/// parameters (one more than the points for a closed spline: its closing
/// point's) and the solved curve.
struct SolvedFit {
    points: Vec<EntityUid>,
    places: Vec<P2>,
    params: Vec<f64>,
    closed: bool,
    geometry: Curve2,
}

/// The fit points of a solved fit point spline with their places and
/// parameters.
fn solved_fit(def: &SketchDef, solved: &Solved, curve: EntityUid) -> Option<SolvedFit> {
    let EntityKind::FittedSpline { points, closed, .. } = &def.entity(curve)?.kind else {
        return None;
    };
    let places: Vec<P2> = points
        .iter()
        .map(|p| solved.points.get(p).copied())
        .collect::<Option<_>>()?;
    let geometry = solved.curves.get(&curve)?.clone();
    let Curve2::Nurbs(n) = &geometry else {
        return None;
    };
    // Every inner fit point's parameter is a knot (twice where it has its
    // own tangent), and there are no other inner knots.
    let (lo, hi) = n.domain();
    let mut params = vec![lo];
    for &k in &n.knots {
        if k > lo && k < hi && params.last() != Some(&k) {
            params.push(k);
        }
    }
    params.push(hi);
    let stretches = if *closed {
        points.len()
    } else {
        points.len().checked_sub(1)?
    };
    (params.len() == stretches + 1 && stretches > 0).then(|| SolvedFit {
        points: points.clone(),
        places,
        params,
        closed: *closed,
        geometry,
    })
}

/// Refuses an own tangent on an equation curve (mitcad#2741): its points
/// and the automatic cubic through them are what its formulas place
/// (mitcad#2237); an own tangent would bend it off them, and Edit Equation
/// Curve drops own tangents anyway.
fn formulas_hold(def: &SketchDef, curve: EntityUid) -> Result<(), String> {
    if def.equations.iter().any(|q| q.curve == curve) {
        return Err(
            "an equation curve follows its formulas and has no tangent handles: change its formulas"
                .to_owned(),
        );
    }
    Ok(())
}

/// The handles of a solved fit point spline, one per fit point in its
/// order; empty for another curve, one not solved as a fit point spline
/// and an equation curve, whose formulas shape it (mitcad#2741: its handle
/// tips, a sixth of a stretch from where it is double-clicked, took the
/// double-click that opens Edit Equation Curve).
pub fn tangent_handles(def: &SketchDef, solved: &Solved, curve: EntityUid) -> Vec<TangentHandle> {
    if formulas_hold(def, curve).is_err() {
        return Vec::new();
    }
    let Some(SolvedFit {
        points,
        places,
        params,
        closed,
        geometry,
    }) = solved_fit(def, solved, curve)
    else {
        return Vec::new();
    };
    let Some(EntityKind::FittedSpline { tangents, .. }) = def.entity(curve).map(|e| &e.kind) else {
        return Vec::new();
    };
    let n = points.len();
    let mut chord = 0.0;
    for i in 0..if closed { n } else { n - 1 } {
        chord += dist(places[i], places[(i + 1) % n]);
    }
    if chord <= 0.0 {
        return Vec::new();
    }
    let ends = held_ends(def, solved, curve, &points, closed);
    (0..n)
        .map(|j| {
            let t = params[j];
            let d1 = geometry.eval(t)[1];
            let at = places[j];
            let before = if j > 0 {
                Some(params[j] - params[j - 1])
            } else if closed {
                Some(params[n] - params[n - 1])
            } else {
                None
            };
            let after = (j + 1 < params.len()).then(|| params[j + 1] - params[j]);
            let after = if !closed && j + 1 == n { None } else { after };
            let end = if closed {
                HandleDrag::Free
            } else if j == 0 {
                ends[0]
            } else if j + 1 == n {
                ends[1]
            } else {
                HandleDrag::Free
            };
            // Its own handle relations (mitcad#4728).
            let drag = drag_of(end, relations_hold(def, curve, points[j]));
            TangentHandle {
                point: points[j],
                at,
                tangent: scale(d1, 1.0 / chord),
                own: tangents.iter().any(|o| o.point == points[j]),
                before: before.map(|span| sub(at, scale(d1, span / 3.0))),
                after: after.map(|span| add(at, scale(d1, span / 3.0))),
                drag,
            }
        })
        .collect()
}

/// How constraints hold an open spline's start and end: a smooth join
/// entirely, a tangency the direction. A tangent or smooth constraint
/// takes the spline's end at its `at`, at the point it shares with the
/// other curve, or (as the solver does) its end nearer the other curve's.
/// Auto Constrain holds the other ends' tangents (mitcad#4728).
pub(crate) fn held_ends(
    def: &SketchDef,
    solved: &Solved,
    curve: EntityUid,
    points: &[EntityUid],
    closed: bool,
) -> [HandleDrag; 2] {
    let mut ends = [HandleDrag::Free; 2];
    if closed || points.len() < 2 {
        return ends;
    }
    let first = points[0];
    let last = points[points.len() - 1];
    let place = |p: EntityUid| solved.points.get(&p).copied();
    for c in def.constraints.iter().filter(|c| c.active) {
        let (a, b, at, smooth) = match &c.kind {
            ConstraintKind::Tangent { a, b, at } => (*a, *b, *at, false),
            ConstraintKind::Smooth { a, b, at } => (*a, *b, *at, true),
            _ => continue,
        };
        if a != curve && b != curve {
            continue;
        }
        let hold = if smooth {
            HandleDrag::Held
        } else {
            HandleDrag::Length
        };
        let mut take = |end: usize| {
            if ends[end] != HandleDrag::Held {
                ends[end] = hold;
            }
        };
        if a == b {
            // Tangent or smooth to itself where its ends meet.
            take(0);
            take(1);
            continue;
        }
        let other = if a == curve { b } else { a };
        let near = |p: P2| {
            let (Some(s), Some(e)) = (place(first), place(last)) else {
                return None;
            };
            Some(usize::from(dist(e, p) < dist(s, p)))
        };
        let end = match at {
            Some(at) if at == first => Some(0),
            Some(at) if at == last => Some(1),
            Some(at) => place(at).and_then(near),
            None => {
                let other_points = def
                    .entity(other)
                    .map(|e| e.kind.points())
                    .unwrap_or_default();
                if other_points.contains(&first) {
                    Some(0)
                } else if other_points.contains(&last) {
                    Some(1)
                } else {
                    // The end nearer the other curve's points.
                    other_points
                        .iter()
                        .filter_map(|p| place(*p))
                        .filter_map(|p| {
                            let (s, e) = (place(first)?, place(last)?);
                            Some((dist(s, p).min(dist(e, p)), near(p)?))
                        })
                        .min_by(|x, y| x.0.total_cmp(&y.0))
                        .map(|(_, end)| end)
                }
            }
        };
        if let Some(end) = end {
            take(end);
        }
    }
    ends
}

impl SketchEdit<'_> {
    /// Changes the tangent of the fit point `point` of the fit point spline
    /// `curve` (mitcad#2627): its own tangent, its handle's tip dragged to a
    /// place, or automatic again. The point stays where it is. Refused for
    /// another curve, a projected spline or one a derived offset computes,
    /// a point that is no fit point of it, a side without a handle (before
    /// an open spline's start, after its end), a tangent of no length, and
    /// an end a smooth join holds; at an end a tangency holds only the
    /// tangent's length changes, so its handle stays on the side the curve
    /// runs to. A handle keeps to its own relations (mitcad#4728): one
    /// whose length and direction they hold is refused, one whose length a
    /// handle length holds only turns, one whose direction a handle angle
    /// or relation holds only changes its length.
    pub fn set_spline_tangent(
        &mut self,
        curve: EntityUid,
        point: EntityUid,
        change: TangentChange,
    ) -> Result<(), String> {
        let kind = self.curve(curve)?.kind.clone();
        let EntityKind::FittedSpline { points, .. } = &kind else {
            return Err(crate::said(
                "only a spline through fit points has tangent handles",
                format!(
                    "c{} is not a fit point spline, which alone has tangent handles",
                    curve.0
                ),
            ));
        };
        self.shape_editable(curve)?;
        formulas_hold(&self.def, curve)?;
        if !points.contains(&point) {
            return Err(crate::said(
                "the point is not a fit point of the spline",
                format!("p{} is not a fit point of c{}", point.0, curve.0),
            ));
        }
        let tangent = match change {
            TangentChange::Automatic => None,
            TangentChange::Set(_) | TangentChange::Handle { .. } => {
                let solved = self.solved()?;
                let handles = tangent_handles(&self.def, &solved, curve);
                let index = points
                    .iter()
                    .position(|p| *p == point)
                    .expect("a fit point");
                let handle = handles.get(index).ok_or_else(|| {
                    format!(
                        "c{} is not solved as a spline through its fit points",
                        curve.0
                    )
                })?;
                if handle.drag == HandleDrag::Held {
                    return Err(crate::said(
                        "a smooth join holds the spline's tangent at this end",
                        format!(
                            "a smooth constraint holds the tangent of c{} at p{}",
                            curve.0, point.0
                        ),
                    ));
                }
                if handle.drag == HandleDrag::Fixed && tip_on_point(&self.def, curve, point) {
                    return Err(crate::said(
                        "the handle's tip is held on a point; move the point or delete the \
                         constraint to change the tangent",
                        format!(
                            "a coincident constraint holds a handle's tip of c{} at p{}",
                            curve.0, point.0
                        ),
                    ));
                }
                if handle.drag == HandleDrag::Fixed {
                    return Err(crate::said(
                        "dimensions hold this handle's length and direction; \
                         change their values to change the tangent",
                        format!(
                            "handle dimensions or relations hold the tangent of c{} at p{}",
                            curve.0, point.0
                        ),
                    ));
                }
                let d = match change {
                    TangentChange::Set(d) => {
                        check_value(d)?;
                        match handle.drag {
                            // Where a tangency or a relation holds the
                            // direction: its length.
                            HandleDrag::Length => scale(unit(handle.tangent), norm(d)),
                            // Where a handle length holds the length: its
                            // direction (mitcad#4728).
                            HandleDrag::Turn => scale(unit(d), norm(handle.tangent)),
                            _ => d,
                        }
                    }
                    TangentChange::Handle { side, to } => {
                        let by_relation = relations_hold(&self.def, curve, point).1;
                        handle_tangent(
                            handle,
                            &points[..],
                            &solved,
                            index,
                            (side, to),
                            by_relation,
                        )?
                    }
                    TangentChange::Automatic => unreachable!("no tangent to set"),
                };
                check_value(d)?;
                Some(d)
            }
        };
        if let Some(EntityKind::FittedSpline { tangents, .. }) =
            self.def.entity_mut(curve).map(|e| &mut e.kind)
        {
            tangents.retain(|t| t.point != point);
            if let Some(tangent) = tangent {
                tangents.push(FitTangent { point, tangent });
            }
        }
        Ok(())
    }
}

impl SketchEdit<'_> {
    /// Gives the fit points of the spline `curve` the own tangents
    /// `tangents` lists in their order (`dC/ds`, none for an automatic
    /// one), as Fit Point Spline sets them while its points are placed
    /// (mitcad#2627). Refused for a curve that is no fit point spline, a
    /// list of another length and a tangent of no length.
    pub fn set_spline_tangents(
        &mut self,
        curve: EntityUid,
        tangents: &[Option<P2>],
    ) -> Result<(), String> {
        let kind = self.curve(curve)?.kind.clone();
        let EntityKind::FittedSpline { points, .. } = &kind else {
            return Err("only a spline through fit points takes tangents".to_owned());
        };
        formulas_hold(&self.def, curve)?;
        if tangents.len() != points.len() {
            return Err(format!(
                "one tangent or none per fit point: {} for {} points",
                tangents.len(),
                points.len()
            ));
        }
        let mut own = Vec::new();
        for (p, t) in points.iter().zip(tangents) {
            if let Some(d) = t {
                check_value(*d)?;
                if !own.iter().any(|o: &FitTangent| o.point == *p) {
                    own.push(FitTangent {
                        point: *p,
                        tangent: *d,
                    });
                }
            }
        }
        if let Some(EntityKind::FittedSpline { tangents, .. }) =
            self.def.entity_mut(curve).map(|e| &mut e.kind)
        {
            *tangents = own;
        }
        Ok(())
    }
}

/// The tangent a handle dragged to `to` gives its fit point (the
/// `index`th of `points`): its tip is a third of the stretch's chord on
/// `side` along the tangent `dC/ds`; where a tangency (or, `by_relation`,
/// a handle relation) holds the direction, the drag along it; where a
/// handle length holds the length, the drag's direction (mitcad#4728).
fn handle_tangent(
    handle: &TangentHandle,
    points: &[EntityUid],
    solved: &Solved,
    index: usize,
    (side, to): (HandleSide, P2),
    by_relation: bool,
) -> Result<P2, String> {
    if !to.iter().all(|v| v.is_finite()) {
        return Err(format!("the handle's place must be finite, got {to:?}"));
    }
    let tip = match side {
        HandleSide::Before => handle.before,
        HandleSide::After => handle.after,
    };
    if tip.is_none() {
        return Err(match side {
            HandleSide::Before => "the spline's start has its handle after it only".to_owned(),
            HandleSide::After => "the spline's end has its handle before it only".to_owned(),
        });
    }
    let n = points.len();
    let neighbour = match side {
        HandleSide::Before => (index + n - 1) % n,
        HandleSide::After => (index + 1) % n,
    };
    let chord = solved
        .points
        .get(&points[neighbour])
        .map_or(0.0, |p| dist(*p, handle.at));
    if chord <= 0.0 {
        return Err("the fit point has no stretch on that side".to_owned());
    }
    let mut d = scale(sub(to, handle.at), 3.0 / chord);
    if side == HandleSide::Before {
        d = scale(d, -1.0);
    }
    if handle.drag == HandleDrag::Length {
        // Along the direction the tangency holds.
        let along = dot(d, unit(handle.tangent));
        if along <= MIN_LENGTH {
            return Err(if by_relation {
                "a dimension or relation holds the handle's direction here: drag its tip \
                 along the handle, away from the point"
                    .to_owned()
            } else {
                "a tangency holds the direction here: drag the handle along the curve, \
                 away from the point"
                    .to_owned()
            });
        }
        d = scale(unit(handle.tangent), along);
    }
    if handle.drag == HandleDrag::Turn {
        // A handle length holds the length (mitcad#4728): the drag turns
        // the tangent towards it.
        if norm(d) <= MIN_LENGTH {
            return Err(
                "a dimension holds the handle's length here: drag its tip around the point"
                    .to_owned(),
            );
        }
        d = scale(unit(d), norm(handle.tangent));
    }
    Ok(d)
}

/// A planar fit point spline's own end tangents as a 3D sketch's ends
/// (mitcad#2627, Convert to 3D Sketch and pasting into a 3D sketch): an
/// end with its own tangent becomes a free end whose tangent `C'(t)` is
/// the same (`place` puts the planar coordinates into the 3D sketch,
/// `position` is where a fit point is). 3D sketch splines have tangents at
/// their ends only: an inner fit point's own tangent is not kept there,
/// and its tangent becomes automatic. A closed spline has no ends.
pub(crate) fn spatial_ends(
    points: &[EntityUid],
    closed: bool,
    tangents: &[FitTangent],
    position: impl Fn(EntityUid) -> Option<P2>,
    place: impl Fn(P2) -> [f64; 3],
) -> ([SpatialSplineEnd; 2], [Option<[f64; 3]>; 2]) {
    let mut ends = [SpatialSplineEnd::Natural; 2];
    let mut out = [None, None];
    if closed || points.len() < 2 || tangents.is_empty() {
        return (ends, out);
    }
    let Some(places) = points
        .iter()
        .map(|p| position(*p))
        .collect::<Option<Vec<P2>>>()
    else {
        return (ends, out);
    };
    let chord: f64 = places.windows(2).map(|w| dist(w[0], w[1])).sum();
    if chord <= 0.0 {
        return (ends, out);
    }
    let own = by_point(points, tangents);
    for (end, j) in [(0, 0), (1, points.len() - 1)] {
        if let Some(d) = own[j] {
            // The derivative in the 3D sketch's parameter (0 to 1 over the
            // same chord length): the map of the planar one.
            let from = place(places[j]);
            let to = place(add(places[j], scale(d, chord)));
            ends[end] = SpatialSplineEnd::Free;
            out[end] = Some([to[0] - from[0], to[1] - from[1], to[2] - from[2]]);
        }
    }
    (ends, out)
}
