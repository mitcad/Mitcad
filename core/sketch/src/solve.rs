// SPDX-License-Identifier: MIT
//! Solving a sketch with `mitcad-solver`: the system is built from the
//! stored positions every time (so the same definition and values always
//! give the same result), solved, and read back as point positions and
//! curves, with the status the solver's analysis gives: degrees of
//! freedom, fully constrained entities, redundant and conflicting
//! constraints by id.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use mitcad_solver::{
    Constraint as S, ConstraintId, DragGoal, EntityId, PointId, SolveOptions, SolveStatus,
    SplineEnd, System,
};
// Equal spacing (mitcad#221).
use mitcad_solver::{Anchor as SolverAnchor, SpacingMode as SolverSpacing};

use super::conflict;
use super::geometry::{
    Curve2, Nurbs, P2, angle_after, angle_on_side, cross, dist, dot, norm, sub, unit,
};
use super::pattern::{Binding, BindingKind};
use super::{Constraint, ConstraintKind, ConstraintUid, DimensionKind, Entity, EntityKind, Ref};
use super::{SpacingMode, spacing};
use crate::ids::EntityUid;
// Tangent dimensions to a far side (mitcad#2451).
use super::{LineSide, TangentSide};
// Points held on derived offsets (mitcad#2278).
use crate::offset_hold::{DerivedOffset, Holds, Ids};
// Tangent handles of fit point splines (mitcad#3619).
use crate::spline_handles::{
    FitHandle, HandleRef, HandleTo, fit_handles, handle_angle, handle_tip, handle_vector,
};
use crate::spline_tangents::HandleSide;
// Control polygon segments of control point splines (mitcad#4706).
use crate::polygon_segments::{SegmentRef, SegmentTo};

/// The tolerance of a second solve where the first did not converge
/// (relative to the sketch size, as [`SolveOptions::tolerance`]; 1e-5 mm
/// on a sketch 100 mm across).
const LOOSE_TOLERANCE: f64 = 1e-7;

/// What a solver equation comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SolverItem {
    /// A constraint or dimension.
    Constraint(ConstraintUid),
    /// A fixed entity.
    Fixed(Ref),
}

impl fmt::Display for SolverItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Constraint(id) => id.fmt(f),
            Self::Fixed(entity) => write!(f, "{entity} (fixed)"),
        }
    }
}

/// Degrees of freedom and constraint status after a solve.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SketchStatus {
    /// Remaining degrees of freedom; 0 when fully constrained.
    pub dof: usize,
    /// Points and curves whose position is fully determined.
    pub fully_constrained: BTreeSet<EntityUid>,
    /// Constraints that follow from the others.
    pub redundant: Vec<SolverItem>,
    /// Sets of constraints that contradict each other.
    pub conflicts: Vec<Vec<SolverItem>>,
    /// Measured values of driven dimensions (mm, rad).
    pub driven: BTreeMap<ConstraintUid, f64>,
    /// Lines that collapsed to a point, circles of zero radius.
    pub degenerate: Vec<EntityUid>,
    /// The constraints and dimensions the stored positions did not
    /// satisfy before the solve (those of an imported sketch the file's
    /// own solution does not keep).
    pub stored_violations: Vec<SolverItem>,
    /// For each redundant constraint, the set it follows from (itself
    /// included), so that a refusal can name them (mitcad#221).
    pub redundant_sets: Vec<Vec<SolverItem>>,
    /// The inactive constraints and dimensions (mitcad#721) the solved
    /// geometry does not meet (1e-4 mm): those that would move it when
    /// activated. An import finds with it what of a sketch its file does not
    /// keep.
    pub unmet_inactive: Vec<ConstraintUid>,
    /// The line distances between lines that are not parallel in the
    /// solved sketch (mitcad#1774): a line distance holds (or measures) the
    /// distance of the second line's middle from the first line, which is
    /// the lines' distance only where they are parallel; the sketch warns
    /// and shows them as in conflict.
    pub not_parallel: Vec<ConstraintUid>,
    /// The linked Convert to Curve records whose splines this solve could
    /// not fit again (mitcad#4153), with the reason: their splines keep
    /// their last inner control points.
    pub out_of_date_fits: BTreeMap<ConstraintUid, String>,
}

impl SketchStatus {
    /// The sketch warnings about linked Convert to Curve records whose
    /// splines no longer follow their pieces (mitcad#4153), one per record
    /// with its reason ([`crate::curve_fits::out_of_date_warning`]).
    pub fn out_of_date_warnings(&self) -> Vec<(ConstraintUid, String)> {
        self.out_of_date_fits
            .iter()
            .map(|(id, reason)| (*id, crate::curve_fits::out_of_date_warning(*id, reason)))
            .collect()
    }

    /// The sketch warning about line distances between lines that are not
    /// parallel (mitcad#1774), `None` when there is none: counted in plain
    /// words; [`not_parallel`] names them.
    ///
    /// [`not_parallel`]: SketchStatus::not_parallel
    pub fn not_parallel_warning(&self) -> Option<String> {
        Some(match self.not_parallel.len() {
            0 => return None,
            1 => "a distance between lines that are not parallel: it holds the middle of one \
                  line, not the lines' distance (the Dimension tool gives an angle for such \
                  lines)"
                .to_owned(),
            n => format!(
                "{n} distances between lines that are not parallel: each holds the middle of \
                 one line, not the lines' distance (the Dimension tool gives an angle for such \
                 lines)"
            ),
        })
    }

    /// The sketch warning about collapsed curves (mitcad#365), `None` when
    /// none has collapsed: counted in plain words (mitcad#1612). The palette
    /// shows it; [`degenerate`] names what it is about.
    ///
    /// [`degenerate`]: SketchStatus::degenerate
    pub fn degenerate_warning(&self) -> Option<String> {
        if self.degenerate.is_empty() {
            return None;
        }
        // Counted, not named (mitcad#1612): `degenerate` and the query's
        // `warning_entities` name them, and the palette selects them.
        // Whole messages for one and for several (mitcad#1284: no word
        // ending put on a value).
        Some(match self.degenerate.len() {
            1 => "a curve collapsed (a line of no length or a circle or arc of no radius) and \
                  makes no region"
                .to_owned(),
            n => format!(
                "{n} curves collapsed (a line of no length or a circle or arc of no radius) and \
                 make no region"
            ),
        })
    }
}

/// The solved sketch geometry.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Solved {
    pub points: BTreeMap<EntityUid, P2>,
    pub curves: BTreeMap<EntityUid, Curve2>,
    /// Circle radii and ellipse minor radii.
    pub radii: BTreeMap<EntityUid, f64>,
    pub status: SketchStatus,
    /// The free tangents of fit points (mitcad#3619), by spline: each fit
    /// point a handle constraint or dimension names, with its solved
    /// tangent `dC/ds` (stored as the point's own tangent).
    pub tangents: BTreeMap<EntityUid, Vec<(EntityUid, P2)>>,
    /// The handles of the fit point splines as solved (mitcad#3619), for
    /// measuring handle dimensions.
    pub fit_handles: BTreeMap<EntityUid, Vec<FitHandle>>,
}

impl Solved {
    /// Writes the solved positions into the definition, as the next
    /// solve's start.
    pub fn store(&self, entities: &mut [Entity]) {
        for entity in entities {
            match &mut entity.kind {
                EntityKind::Point { at } => {
                    if let Some(p) = self.points.get(&entity.id) {
                        *at = *p;
                    }
                }
                EntityKind::Circle { radius, .. } => {
                    if let Some(r) = self.radii.get(&entity.id) {
                        *radius = *r;
                    }
                }
                EntityKind::Ellipse { minor_radius, .. }
                | EntityKind::EllipticalArc { minor_radius, .. } => {
                    if let Some(r) = self.radii.get(&entity.id) {
                        *minor_radius = *r;
                    }
                }
                // Free tangents as the fit points' own (mitcad#3619), so
                // that the curve keeps its shape when the handle
                // constraints go.
                EntityKind::FittedSpline { tangents, .. } => {
                    for (point, tangent) in self.tangents.get(&entity.id).into_iter().flatten() {
                        match tangents.iter_mut().find(|t| t.point == *point) {
                            Some(own) => own.tangent = *tangent,
                            None => tangents.push(crate::spline_tangents::FitTangent {
                                point: *point,
                                tangent: *tangent,
                            }),
                        }
                    }
                }
                // Rho as solved (a parameter's value, mitcad#2236).
                EntityKind::Conic { rho, .. } => {
                    // Middle weight 1 (a parabola) is stored without
                    // weights.
                    if let Some(Curve2::Nurbs(n)) = self.curves.get(&entity.id) {
                        let w = n.weights.get(1).copied().unwrap_or(1.0);
                        *rho = crate::conic::rho_of_weight(w);
                    }
                }
                _ => {}
            }
        }
    }
}

/// A sketch that does not solve.
#[derive(Debug, Clone, PartialEq)]
pub struct SolveError {
    pub message: String,
    /// What the solver could tell: conflicts in particular.
    pub status: Box<SketchStatus>,
}

impl SolveError {
    pub fn new(message: String) -> Self {
        Self {
            message,
            status: Box::default(),
        }
    }
}

impl fmt::Display for SolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

/// A dimension to solve: driving with its value (mm, rad), or driven.
/// Inactive dimensions (mitcad#721) are not solver inputs; see
/// [`unmet`] for them.
#[derive(Debug, Clone, Copy)]
pub struct DimensionInput<'a> {
    pub id: ConstraintUid,
    pub kind: &'a DimensionKind,
    pub value: Option<f64>,
}

/// A goal of a drag: a point toward a position, or a circle's radius.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Goal {
    Point(EntityUid, P2),
    Radius(EntityUid, f64),
}

/// What a solve takes besides the stored constraints: the bindings of
/// pattern copies, the entities it leaves out (curves of derived offsets,
/// computed after it), and where its orientation choices come from.
#[derive(Debug, Clone, Copy)]
pub struct Extra<'a> {
    pub bindings: &'a [Binding],
    pub skip: &'a BTreeSet<EntityUid>,
    /// The positions the solver takes its orientation choices from (the
    /// side of a point-line, line-line or tangent distance, of a tangency,
    /// the quadrant of an angle) instead of the positions the solve starts
    /// from: the sketch as stored, when linked projections have moved to
    /// their sources' new places before the solve (mitcad#1047). Each
    /// point (by id) and each circle's radius and ellipse's minor radius is
    /// taken from here where it has one of the same kind.
    pub oriented: Option<&'a [Entity]>,
    /// Stored constraints and dimensions the solve leaves out: those of the
    /// offsets made by constraints that their tangent corners and helper
    /// anchors (in `bindings`) imply (mitcad#1171,
    /// [`crate::offset::independent`]). They stay in the definition.
    pub left_out: &'a BTreeSet<ConstraintUid>,
    /// The owners of bindings that only restate their own definition (the
    /// offsets made by constraints, mitcad#1171): a dependent set of their
    /// bindings and fixes alone is theirs, not redundant to the user (the
    /// closing corner of a closed chain of tangent arcs).
    pub restating: &'a BTreeSet<ConstraintUid>,
    /// The derived offsets with their distances (mitcad#2278): a Coincident
    /// of a point of the sketch with what one computes (in `skip`) holds the
    /// point on the exact offset of its source ([`crate::offset_hold`]).
    pub offsets: &'a [DerivedOffset<'a>],
}

static NOTHING: BTreeSet<EntityUid> = BTreeSet::new();
static NONE_LEFT_OUT: BTreeSet<ConstraintUid> = BTreeSet::new();

impl Default for Extra<'_> {
    fn default() -> Self {
        Self {
            bindings: &[],
            skip: &NOTHING,
            oriented: None,
            left_out: &NONE_LEFT_OUT,
            restating: &NONE_LEFT_OUT,
            offsets: &[],
        }
    }
}

/// Where the solver system is built: each entity of `entities` as
/// `oriented` has it (same id and kind), else as it is (mitcad#1047).
fn placed<'a>(oriented: &BTreeMap<EntityUid, &'a EntityKind>, e: &'a Entity) -> &'a EntityKind {
    match oriented.get(&e.id) {
        Some(&kind) if kind.type_name() == e.kind.type_name() => kind,
        _ => &e.kind,
    }
}

/// The solver system of a sketch with the mapping back to ids.
struct Built {
    system: System,
    points: BTreeMap<EntityUid, PointId>,
    curves: BTreeMap<EntityUid, EntityId>,
    items: BTreeMap<ConstraintId, SolverItem>,
    /// What equal spacings measure from (mitcad#221): points, circle and
    /// arc centres, line midpoints.
    anchors: BTreeMap<Ref, SolverAnchor>,
    /// The equal spacings, for their spacing dimensions.
    spacings: BTreeMap<ConstraintUid, (Vec<Ref>, SpacingMode, Option<EntityUid>)>,
    /// The points that stand in for the midpoints of lines and arcs the
    /// constraints name (mitcad#3356), by curve: points of the system
    /// only, each held at its curve's midpoint.
    mids: BTreeMap<EntityUid, PointId>,
    /// The curves the last converged solve left collapsed.
    degenerate: Vec<EntityId>,
    /// [`Extra::restating`].
    restating: BTreeSet<ConstraintUid>,
    /// The fit point splines (mitcad#3619): their fit points in order and
    /// whether each is closed.
    fits: BTreeMap<EntityUid, (Vec<EntityUid>, bool)>,
    /// The fit points (spline, point) whose tangent is free (mitcad#3619).
    freed: BTreeSet<(EntityUid, EntityUid)>,
    /// The lines of the system that stand for the control polygon
    /// segments the constraints and driving dimensions name
    /// (mitcad#4706): between the segments' two control points, no curve
    /// of the sketch's and with no unknowns of their own.
    segments: BTreeMap<SegmentRef, EntityId>,
    /// The points of the system held at the tips of the tangent handles
    /// the constraints and driving dimensions take as points or lines
    /// (mitcad#6707).
    tips: BTreeMap<HandleRef, PointId>,
    /// The lines of the system from a handle's fit point to its tip, for
    /// the constraints that take the handle as a line (mitcad#6707).
    handle_lines: BTreeMap<HandleRef, EntityId>,
}

impl Built {
    fn new(
        entities: &[Entity],
        constraints: &[Constraint],
        dimensions: &[DimensionInput<'_>],
        extra: &Extra<'_>,
    ) -> Result<Self, String> {
        let mut system = System::new();
        let mut points = BTreeMap::new();
        let all = entities;
        let entities: Vec<&Entity> = entities
            .iter()
            .filter(|e| !extra.skip.contains(&e.id))
            .collect();
        // Built where `oriented` has the geometry, so that the constraints
        // take their orientation choices there, and moved to `entities`'
        // positions once they are in (mitcad#1047).
        let oriented: BTreeMap<EntityUid, &EntityKind> = extra
            .oriented
            .map(|o| o.iter().map(|e| (e.id, &e.kind)).collect())
            .unwrap_or_default();
        for e in &entities {
            if let EntityKind::Point { at } = placed(&oriented, e) {
                points.insert(e.id, system.add_point(at[0], at[1]));
            }
        }
        // A circle's radius or an ellipse's minor radius where it is built.
        let size = |e: &Entity, own: f64| match placed(&oriented, e) {
            EntityKind::Circle { radius, .. } => *radius,
            EntityKind::Ellipse { minor_radius, .. }
            | EntityKind::EllipticalArc { minor_radius, .. } => *minor_radius,
            _ => own,
        };
        let p = |uid: EntityUid| {
            points
                .get(&uid)
                .copied()
                .ok_or_else(|| format!("point p{} does not exist", uid.0))
        };
        // The fit points whose tangent is free (mitcad#3619): those the
        // active handle constraints and the driving handle dimensions name.
        // Every other spline is built as before; a fixed one's free
        // tangents are held by its fix.
        let freed: BTreeSet<(EntityUid, EntityUid)> = constraints
            .iter()
            .filter(|c| c.active && !extra.left_out.contains(&c.id))
            .flat_map(|c| c.kind.handles())
            .chain(
                dimensions
                    .iter()
                    .filter(|d| d.value.is_some() && !extra.left_out.contains(&d.id))
                    .flat_map(|d| d.kind.handles()),
            )
            .map(HandleRef::fit_point)
            .collect();
        let mut fits = BTreeMap::new();
        let mut curves = BTreeMap::new();
        for e in &entities {
            let what = |error: mitcad_solver::Error| format!("c{}: {error}", e.id.0);
            let id = match &e.kind {
                EntityKind::Point { .. } => continue,
                EntityKind::Line { start, end, .. } => {
                    system.add_line(p(*start)?, p(*end)?).map_err(what)?
                }
                EntityKind::Circle { center, radius, .. } => system
                    .add_circle(p(*center)?, size(e, *radius))
                    .map_err(what)?,
                EntityKind::Arc { center, start, end } => system
                    .add_arc(p(*center)?, p(*start)?, p(*end)?)
                    .map_err(what)?,
                EntityKind::Ellipse {
                    center,
                    major,
                    minor_radius,
                } => system
                    .add_ellipse(p(*center)?, p(*major)?, size(e, *minor_radius))
                    .map_err(what)?,
                EntityKind::EllipticalArc {
                    center,
                    major,
                    minor_radius,
                    start,
                    end,
                } => system
                    .add_elliptical_arc(
                        p(*center)?,
                        p(*major)?,
                        size(e, *minor_radius),
                        p(*start)?,
                        p(*end)?,
                    )
                    .map_err(what)?,
                EntityKind::Spline {
                    degree,
                    control,
                    weights,
                    knots,
                } => {
                    let control = control
                        .iter()
                        .map(|u| p(*u))
                        .collect::<Result<Vec<_>, _>>()?;
                    system
                        .add_bspline(
                            *degree as usize,
                            &control,
                            (!weights.is_empty()).then_some(weights.as_slice()),
                            (!knots.is_empty()).then_some(knots.as_slice()),
                        )
                        .map_err(what)?
                }
                EntityKind::FittedSpline {
                    points: fit,
                    closed,
                    tangents,
                } => {
                    // The fit points' own tangents (mitcad#2627).
                    let own = crate::spline_tangents::by_point(fit, tangents);
                    // Free where a handle constraint names it (mitcad#3619).
                    let free: Vec<bool> = fit.iter().map(|u| freed.contains(&(e.id, *u))).collect();
                    fits.insert(e.id, (fit.clone(), *closed));
                    let fit = fit.iter().map(|u| p(*u)).collect::<Result<Vec<_>, _>>()?;
                    // A closed one is periodic (mitcad#783).
                    let end = if *closed {
                        SplineEnd::Periodic
                    } else {
                        SplineEnd::Natural
                    };
                    system
                        .add_fitted_spline_with_handles(&fit, [end, end], &own, &free)
                        .map_err(what)?
                }
                // A conic (mitcad#2236): the rational quadratic Bezier of
                // its ends and apex, Rho fixed in its middle weight.
                EntityKind::Conic {
                    start,
                    end,
                    apex,
                    rho,
                } => {
                    crate::conic::check_rho(*rho)
                        .map_err(|error| format!("c{}: {error}", e.id.0))?;
                    let control = [p(*start)?, p(*apex)?, p(*end)?];
                    let weights = [1.0, crate::conic::weight(*rho), 1.0];
                    system
                        .add_bspline(2, &control, Some(&weights), None)
                        .map_err(what)?
                }
            };
            curves.insert(e.id, id);
        }
        let mut anchors = BTreeMap::new();
        for e in &entities {
            let anchor = match &e.kind {
                EntityKind::Point { .. } => points.get(&e.id).map(|p| SolverAnchor::Point(*p)),
                EntityKind::Circle { center, .. } | EntityKind::Arc { center, .. } => {
                    points.get(center).map(|p| SolverAnchor::Point(*p))
                }
                EntityKind::Line { start, end, .. } => points
                    .get(start)
                    .zip(points.get(end))
                    .map(|(a, b)| SolverAnchor::Mid(*a, *b)),
                _ => None,
            };
            if let Some(anchor) = anchor {
                anchors.insert(e.as_ref(), anchor);
            }
        }
        // Inactive constraints are left out (mitcad#721).
        let constraints: Vec<&Constraint> = constraints.iter().filter(|c| c.active).collect();
        // The midpoints of lines and arcs the constraints name (mitcad#3356):
        // a point of the system at each, held there by a midpoint
        // constraint of its own, which is no item of the sketch's (its two
        // unknowns and two equations leave the degrees of freedom as they
        // are). A constraint names it in place of a point.
        // So do the driving dimensions that measure from a midpoint
        // (mitcad#4587).
        let mut mids = BTreeMap::new();
        let dimension_refs = dimensions
            .iter()
            .filter(|d| d.value.is_some() && !extra.left_out.contains(&d.id))
            .flat_map(|d| d.kind.refs());
        for r in constraints
            .iter()
            .filter(|c| !extra.left_out.contains(&c.id))
            .flat_map(|c| c.kind.refs())
            .chain(dimension_refs)
        {
            let Ref::Mid(u) = r else {
                continue;
            };
            if mids.contains_key(&u) {
                continue;
            }
            let (Some(&curve), Some(e)) = (curves.get(&u), entities.iter().find(|e| e.id == u))
            else {
                continue;
            };
            let at = |q: EntityUid| points.get(&q).and_then(|p| system.point(*p));
            let Some(mid) = mid_position(placed(&oriented, e), at) else {
                continue;
            };
            let point = system.add_point(mid[0], mid[1]);
            system
                .add_constraint(S::Midpoint(point, curve))
                .map_err(|error| format!("{r}: {error}"))?;
            mids.insert(u, point);
        }
        // The control polygon segments the constraints and driving
        // dimensions name (mitcad#4706): a line of the system between the
        // two control points of each, which adds no unknowns. Constraints
        // on it move those points, and so reshape the spline.
        let mut segments = BTreeMap::new();
        for s in constraints
            .iter()
            .filter(|c| !extra.left_out.contains(&c.id))
            .flat_map(|c| c.kind.segments())
            .chain(
                dimensions
                    .iter()
                    .filter(|d| d.value.is_some() && !extra.left_out.contains(&d.id))
                    .flat_map(|d| d.kind.segments()),
            )
        {
            if segments.contains_key(&s) {
                continue;
            }
            let line = system
                .add_line(p(s.a)?, p(s.b)?)
                .map_err(|error| format!("{s}: {error}"))?;
            segments.insert(s, line);
        }
        // The tangent handles whose tip the constraints and driving
        // dimensions take as a point, and those they take as a line
        // (mitcad#6707): a point of the system held at the tip, its two
        // unknowns and two equations leaving the freedom as it is, and for
        // a line one from the fit point to it.
        let mut tips: BTreeMap<HandleRef, PointId> = BTreeMap::new();
        let mut handle_lines: BTreeMap<HandleRef, EntityId> = BTreeMap::new();
        for (h, as_line) in constraints
            .iter()
            .filter(|c| !extra.left_out.contains(&c.id))
            .flat_map(|c| {
                let lines = c.kind.handle_lines().into_iter().map(|h| (h, true));
                lines.chain(c.kind.tips().into_iter().map(|h| (h, false)))
            })
            .chain(
                dimensions
                    .iter()
                    .filter(|d| d.value.is_some() && !extra.left_out.contains(&d.id))
                    .flat_map(|d| d.kind.tips())
                    .map(|h| (h, false)),
            )
        {
            // One the spline does not have is refused where the constraint
            // asks for its stand-in.
            let Some(handle) = solver_handle(&fits, &curves, h) else {
                continue;
            };
            let tip = match tips.get(&h) {
                Some(tip) => *tip,
                None => {
                    let Some(at) = system.handle_tip(handle) else {
                        continue;
                    };
                    let tip = system.add_point(at[0], at[1]);
                    system
                        .add_constraint(S::HandleTip(handle, tip))
                        .map_err(|error| format!("{h}: {error}"))?;
                    tips.insert(h, tip);
                    tip
                }
            };
            if as_line && !handle_lines.contains_key(&h) {
                let line = system
                    .add_line(p(h.point)?, tip)
                    .map_err(|error| format!("{h}: {error}"))?;
                handle_lines.insert(h, line);
            }
        }
        let spacings = constraints
            .iter()
            .filter_map(|c| match &c.kind {
                ConstraintKind::EqualSpacing {
                    anchors,
                    mode,
                    direction,
                } => Some((c.id, (anchors.clone(), *mode, *direction))),
                _ => None,
            })
            .collect();
        let mut built = Self {
            system,
            points,
            curves,
            items: BTreeMap::new(),
            anchors,
            spacings,
            mids,
            degenerate: Vec::new(),
            restating: extra.restating.clone(),
            fits,
            freed,
            segments,
            tips,
            handle_lines,
        };
        // A fixed line whose both end points are fixed (the sketch's axis
        // lines, mitcad#500) is held by its points' fixes; fixing the line
        // too would only repeat them and be reported redundant
        // (mitcad#877). So is a spline made only of fixed control or fit
        // points (mitcad#1171). A circle or an ellipse has a radius of its
        // own and keeps its fix. An arc keeps its fix too, even with its
        // centre and ends fixed (a projected one): its own equation puts its
        // end on the circle through its start, and without the fix the solve
        // takes another path through the fixed points' equations, which
        // moves a point that a sketch puts where two tangent circles meet
        // (where only the solve's last steps place it) by micrometres. A
        // linked profile of an imported design moved that much no longer
        // joined its body (mitcad#1171, found by a FreeCAD document). That
        // its fix only repeats the points' is not reported: a redundant set
        // of fixes alone is left out (`Built::analyze`). The curve stays fixed
        // in the definition.
        let fixed_points: BTreeSet<EntityUid> = entities
            .iter()
            .filter(|e| e.fixed && e.is_point())
            .map(|e| e.id)
            .collect();
        // A fit point spline with free tangents keeps its fix, which holds
        // them (mitcad#3619).
        let freed_curves: BTreeSet<EntityUid> = built.freed.iter().map(|k| k.0).collect();
        let held_by_points = |e: &Entity| {
            let all = |points: &[EntityUid]| points.iter().all(|p| fixed_points.contains(p));
            match &e.kind {
                EntityKind::Line { start, end, .. } => all(&[*start, *end]),
                EntityKind::Spline { control, .. } => all(control),
                EntityKind::FittedSpline { points, .. } => {
                    all(points) && !freed_curves.contains(&e.id)
                }
                EntityKind::Conic {
                    start, end, apex, ..
                } => all(&[*start, *end, *apex]),
                _ => false,
            }
        };
        for e in entities.iter().filter(|e| e.fixed && !held_by_points(e)) {
            let c = if e.is_point() {
                S::FixPoint(built.points[&e.id])
            } else {
                S::FixEntity(built.curves[&e.id])
            };
            built.add(c, SolverItem::Fixed(e.as_ref()))?;
        }
        // A Coincident of a point of the sketch with what a derived offset
        // computes holds the point on the exact offset of its source
        // (mitcad#2278).
        let names_derived = |kind: &ConstraintKind| {
            !extra.skip.is_empty() && kind.refs().iter().any(|r| extra.skip.contains(&r.uid()))
        };
        let holds = if constraints
            .iter()
            .any(|c| !extra.left_out.contains(&c.id) && names_derived(&c.kind))
        {
            let by_id: BTreeMap<EntityUid, &Entity> = entities.iter().map(|e| (e.id, *e)).collect();
            let curve = |uid: EntityUid| {
                let e = by_id.get(&uid)?;
                let id = *built.curves.get(&uid)?;
                built.curve_now(&e.kind, id).map(|(c, _)| c)
            };
            Some(Holds::new(extra.offsets, all, &curve)?)
        } else {
            None
        };
        // The points a held point may not be moved from where the solve
        // starts: fixed ones and those of fixed curves, which their fixes
        // keep where they start.
        let pinned: BTreeSet<EntityUid> = entities
            .iter()
            .filter(|e| e.fixed)
            .flat_map(|e| {
                if e.is_point() {
                    vec![e.id]
                } else {
                    e.kind.points()
                }
            })
            .collect();
        for c in constraints
            .iter()
            .filter(|c| !extra.left_out.contains(&c.id))
        {
            let item = SolverItem::Constraint(c.id);
            let list = match &holds {
                Some(holds) if names_derived(&c.kind) => {
                    let (s, moves) = {
                        let point = |u: EntityUid| built.point(u);
                        let curve = |u: EntityUid| built.curve(u);
                        let at = |u: EntityUid| {
                            built.points.get(&u).and_then(|p| built.system.point(*p))
                        };
                        let ids = Ids {
                            point: &point,
                            curve: &curve,
                            at: &at,
                        };
                        holds.hold(&c.id, &c.kind, extra.skip, &ids)?
                    };
                    // The held point starts where the hold puts it, so that
                    // the solve moves it there and leaves the source
                    // (mitcad#2278, `Holds::hold`); a circle tangent to the
                    // offset with its centre (an arc with its ends,
                    // mitcad#3847), unless one of them may not move.
                    if !moves.iter().any(|(user, _)| pinned.contains(user)) {
                        for (user, place) in moves {
                            if let Some(&p) = built.points.get(&user) {
                                built
                                    .system
                                    .set_point(p, place)
                                    .map_err(|e| format!("{}: {e}", c.id))?;
                            }
                        }
                    }
                    s
                }
                _ => built
                    .constraint(&c.kind)
                    .map_err(|e| format!("{}: {e}", c.id))?,
            };
            // A Perpendicular of a line and a spline picked at a place
            // (mitcad#3946): its own contact starts at the crossing there,
            // the branch the solve keeps.
            let picked = match c.kind {
                ConstraintKind::Perpendicular { at: Some(t), .. } => Some(t),
                _ => None,
            };
            for s in list {
                let id = built.add(s, item)?;
                if let Some(t) = picked {
                    built
                        .system
                        .seat_perpendicular_contact(id, t)
                        .map_err(|e| format!("{}: {e}", c.id))?;
                }
            }
        }
        for d in dimensions
            .iter()
            .filter(|d| !extra.left_out.contains(&d.id))
        {
            if let Some(value) = d.value {
                let s = built
                    .dimension(d.kind, value)
                    .map_err(|e| format!("{}: {e}", d.id))?;
                built.add(s, SolverItem::Constraint(d.id))?;
            }
        }
        for b in extra.bindings {
            let s = built
                .binding(&b.kind)
                .map_err(|e| format!("{}: {e}", b.owner))?;
            built.add(s, SolverItem::Constraint(b.owner))?;
        }
        if !oriented.is_empty() {
            built.start_at(&entities)?;
        }
        Ok(built)
    }

    /// Moves the system's points, circle radii and ellipse minor radii to
    /// where `entities` have them: the solve starts there, while the
    /// orientation choices the constraints took where the system was built
    /// stay (mitcad#1047); elliptical arcs' end parameters follow their
    /// moved ends (mitcad#2408).
    fn start_at(&mut self, entities: &[&Entity]) -> Result<(), String> {
        for e in entities {
            let what = |error: mitcad_solver::Error| format!("{}: {error}", e.as_ref());
            match &e.kind {
                EntityKind::Point { at } => {
                    if let Some(&id) = self.points.get(&e.id) {
                        self.system.set_point(id, *at).map_err(what)?;
                    }
                }
                EntityKind::Circle { radius, .. } => {
                    if let Some(&id) = self.curves.get(&e.id) {
                        self.system.set_radius(id, *radius).map_err(what)?;
                    }
                }
                EntityKind::Ellipse { minor_radius, .. }
                | EntityKind::EllipticalArc { minor_radius, .. } => {
                    if let Some(&id) = self.curves.get(&e.id) {
                        self.system
                            .set_minor_radius(id, *minor_radius)
                            .map_err(what)?;
                    }
                }
                _ => {}
            }
        }
        // The midpoints' stand-ins at their curves' midpoints there
        // (mitcad#3356).
        for e in entities {
            if let Some(&mid) = self.mids.get(&e.id) {
                let place = {
                    let at = |q: EntityUid| self.points.get(&q).and_then(|p| self.system.point(*p));
                    mid_position(&e.kind, at)
                };
                if let Some(place) = place {
                    self.system
                        .set_point(mid, place)
                        .map_err(|error| format!("{}: {error}", e.as_ref()))?;
                }
            }
        }
        // The handle tips' stand-ins at the tips there (mitcad#6707).
        for (h, tip) in &self.tips {
            let place =
                solver_handle(&self.fits, &self.curves, *h).and_then(|h| self.system.handle_tip(h));
            if let Some(place) = place {
                self.system
                    .set_point(*tip, place)
                    .map_err(|error| format!("{h}: {error}"))?;
            }
        }
        // An elliptical arc's end parameters where its moved ends are on
        // its moved ellipse: a fixed one (a linked projection) holds them,
        // and kept where the arc was built they contradicted its fixed ends
        // (mitcad#2408: a section of a cone followed a drafted face).
        for e in entities {
            if let EntityKind::EllipticalArc { .. } = e.kind
                && let Some(&id) = self.curves.get(&e.id)
            {
                self.system
                    .seat_elliptical_arc_ends(id)
                    .map_err(|error| format!("{}: {error}", e.as_ref()))?;
            }
        }
        Ok(())
    }

    fn binding(&self, kind: &BindingKind) -> Result<S, String> {
        planar_binding(self, kind)
    }

    fn add(&mut self, c: S, item: SolverItem) -> Result<ConstraintId, String> {
        let id = self
            .system
            .add_constraint(c)
            .map_err(|e| format!("{item}: {e}"))?;
        self.items.insert(id, item);
        Ok(id)
    }

    fn point(&self, uid: EntityUid) -> Result<PointId, String> {
        self.points
            .get(&uid)
            .copied()
            .ok_or_else(|| format!("p{} is not a point", uid.0))
    }

    fn curve(&self, uid: EntityUid) -> Result<EntityId, String> {
        self.curves
            .get(&uid)
            .copied()
            .ok_or_else(|| format!("c{} is not a curve", uid.0))
    }

    fn constraint(&self, kind: &ConstraintKind) -> Result<Vec<S>, String> {
        planar_constraint(self, kind)
    }

    fn dimension(&self, kind: &DimensionKind, value: f64) -> Result<S, String> {
        planar_dimension(self, kind, value)
    }

    fn items(&self, ids: &[ConstraintId]) -> Vec<SolverItem> {
        let mut items: Vec<SolverItem> = ids
            .iter()
            .filter_map(|id| self.items.get(id))
            .copied()
            .collect();
        items.sort();
        items.dedup();
        items
    }

    /// The items the stored positions do not satisfy (1e-4 mm), before
    /// the first solve.
    fn violated(&mut self) -> Vec<SolverItem> {
        let ids = self.system.violated(1e-4);
        self.items(&ids)
    }

    /// Solves; a conflict is told in words from `words` (mitcad#1566),
    /// its items by id in the status.
    fn solve(&mut self, words: &conflict::Context<'_>) -> Result<(), SolveError> {
        let mut result = self.system.solve(&SolveOptions::default());
        if result.status == SolveStatus::NotConverged {
            // Geometry that is fixed but not exact (a linked curve whose
            // stored end lies a few millionths of a millimetre off its arc)
            // leaves a residual no solve can remove: a looser tolerance
            // takes it, one that still holds the constraints far below
            // anything a design means.
            let loose = SolveOptions {
                tolerance: LOOSE_TOLERANCE,
                ..SolveOptions::default()
            };
            let again = self.system.solve(&loose);
            if again.status == SolveStatus::Converged {
                result = again;
            }
        }
        match result.status {
            SolveStatus::Converged => {
                self.degenerate = result.degenerate.clone();
                // A second, tighter pass so that curves meet their shared
                // points within the geometry kernel's tolerance; if it does
                // not converge, the first solution stays.
                let tight = SolveOptions {
                    tolerance: 1e-13,
                    ..SolveOptions::default()
                };
                self.system.solve(&tight);
                Ok(())
            }
            SolveStatus::Conflicting => {
                let conflicts: Vec<Vec<SolverItem>> = result
                    .conflicts
                    .iter()
                    .map(|d| self.items(&d.involved))
                    .collect();
                let mut all: Vec<SolverItem> = conflicts.iter().flatten().copied().collect();
                all.sort();
                all.dedup();
                // In the user's words, without ids (mitcad#1566): the ids
                // are the status' `conflicts`.
                Err(SolveError {
                    message: conflict::sentence(words, &all),
                    status: Box::new(SketchStatus {
                        conflicts,
                        ..SketchStatus::default()
                    }),
                })
            }
            SolveStatus::NotConverged => Err(SolveError::new(
                "the sketch cannot be solved: the dimensions do not fit the geometry".to_owned(),
            )),
        }
    }

    fn read(
        &self,
        entities: &[Entity],
        constraints: &[Constraint],
        dimensions: &[DimensionInput<'_>],
    ) -> Solved {
        let s = &self.system;
        let mut solved = Solved::default();
        for (uid, id) in &self.points {
            solved
                .points
                .insert(*uid, s.point(*id).expect("live point"));
        }
        let mut curves = BTreeMap::new();
        let mut radii = BTreeMap::new();
        for e in entities {
            let Some(&id) = self.curves.get(&e.id) else {
                continue;
            };
            let Some((curve, radius)) = self.curve_now(&e.kind, id) else {
                continue;
            };
            if let Some(r) = radius {
                radii.insert(e.id, r);
            }
            curves.insert(e.id, curve);
        }
        solved.curves = curves;
        solved.radii = radii;
        // The free tangents and the handles the handle constraints and
        // dimensions name (mitcad#3619).
        for (&(curve, point), id) in self
            .freed
            .iter()
            .filter_map(|k| Some((k, *self.curves.get(&k.0)?)))
        {
            let Some(j) = self
                .fits
                .get(&curve)
                .and_then(|(fit, _)| fit.iter().position(|u| *u == point))
            else {
                continue;
            };
            if let Some(t) = s.free_tangent(id, j) {
                solved.tangents.entry(curve).or_default().push((point, t));
            }
        }
        // Every fit point spline's (a handle dimension added later is
        // measured on this solve).
        for (curve, (fit, closed)) in &self.fits {
            let Some(geometry) = solved.curves.get(curve) else {
                continue;
            };
            if let Some(handles) =
                fit_handles(fit, *closed, |u| solved.points.get(&u).copied(), geometry)
            {
                solved.fit_handles.insert(*curve, handles);
            }
        }
        for d in dimensions.iter().filter(|d| d.value.is_none()) {
            if let Some(value) = measure_in(d.kind, &solved, constraints) {
                solved.status.driven.insert(d.id, value);
            }
        }
        solved
    }

    /// A curve of the system where its unknowns are now, with a circle's
    /// radius or an ellipse's minor radius; None for a point.
    fn curve_now(&self, kind: &EntityKind, id: EntityId) -> Option<(Curve2, Option<f64>)> {
        let s = &self.system;
        let at = |u: &EntityUid| {
            self.points
                .get(u)
                .and_then(|p| s.point(*p))
                .unwrap_or([0.0, 0.0])
        };
        let mut size = None;
        let curve = {
            let radii = &mut size;
            match kind {
                EntityKind::Point { .. } => return None,
                EntityKind::Line { start, end, .. } => Curve2::Line {
                    a: at(start),
                    b: at(end),
                },
                EntityKind::Circle { center, start, .. } => {
                    let radius = s.radius(id).expect("a circle");
                    *radii = Some(radius);
                    Curve2::Circle {
                        center: at(center),
                        radius,
                        start: *start,
                    }
                }
                EntityKind::Arc { center, start, end } => {
                    let (c, a, b) = (at(center), at(start), at(end));
                    let (va, vb) = (sub(a, c), sub(b, c));
                    let start = va[1].atan2(va[0]);
                    Curve2::Arc {
                        center: c,
                        radius: norm(va),
                        start,
                        end: angle_after(start, vb[1].atan2(vb[0])),
                    }
                }
                EntityKind::Ellipse { center, major, .. } => {
                    let (c, m) = (at(center), at(major));
                    let minor = s.minor_radius(id).expect("an ellipse");
                    *radii = Some(minor);
                    let axis = sub(m, c);
                    Curve2::Ellipse {
                        center: c,
                        major: norm(axis),
                        minor,
                        rotation: axis[1].atan2(axis[0]),
                    }
                }
                EntityKind::EllipticalArc {
                    center,
                    major,
                    start,
                    end,
                    ..
                } => {
                    let (c, m) = (at(center), at(major));
                    let minor = s.minor_radius(id).expect("an elliptical arc");
                    *radii = Some(minor);
                    let axis = sub(m, c);
                    let a = norm(axis);
                    let u = unit(axis);
                    let param = |p: P2| {
                        let d = sub(p, c);
                        (dot(d, [-u[1], u[0]]) / minor).atan2(dot(d, u) / a)
                    };
                    let t0 = param(at(start));
                    Curve2::EllipticalArc {
                        center: c,
                        major: a,
                        minor,
                        rotation: axis[1].atan2(axis[0]),
                        start: t0,
                        end: angle_after(t0, param(at(end))),
                    }
                }
                EntityKind::Spline { .. }
                | EntityKind::FittedSpline { .. }
                | EntityKind::Conic { .. } => {
                    let g = s.spline(id).expect("a spline");
                    let rational = g.weights.iter().any(|w| *w != 1.0);
                    Curve2::Nurbs(Nurbs {
                        degree: g.degree,
                        control: g.control_points,
                        weights: if rational { g.weights } else { Vec::new() },
                        knots: g.knots,
                    })
                }
            }
        };
        Some((curve, size))
    }

    fn analyze(&mut self, solved: &mut Solved) {
        let a = self.system.analyze();
        let status = &mut solved.status;
        status.dof = a.dof;
        let by_point: BTreeMap<PointId, EntityUid> =
            self.points.iter().map(|(u, p)| (*p, *u)).collect();
        let by_curve: BTreeMap<EntityId, EntityUid> =
            self.curves.iter().map(|(u, c)| (*c, *u)).collect();
        status.degenerate = self
            .degenerate
            .iter()
            .filter_map(|e| by_curve.get(e).copied())
            .collect();
        status.fully_constrained = a
            .fully_constrained_points
            .iter()
            .filter_map(|p| by_point.get(p))
            .chain(
                a.fully_constrained_entities
                    .iter()
                    .filter_map(|e| by_curve.get(e)),
            )
            .copied()
            .collect();
        // Fixed geometry that follows from other fixed geometry is not
        // redundant to the user (mitcad#1171): the three fixed points of a
        // projected arc, whose end the arc's own equation puts on the
        // circle through its start; a projected circle's fixed centre and
        // its own fix. A set that only fixes take part in is left out, and
        // so is one of fixes and an offset's own bindings, which restate
        // what the offset holds (the closing corner of a closed chain of
        // tangent arcs, whose arcs' equations and corners close the loop).
        let restating = &self.restating;
        let internal = |s: &[SolverItem]| {
            s.iter().all(|i| match i {
                SolverItem::Fixed(_) => true,
                SolverItem::Constraint(k) => restating.contains(k),
            })
        };
        let dependent: Vec<_> = a
            .redundant
            .iter()
            .map(|d| (self.items(&[d.constraint]), self.items(&d.involved)))
            .filter(|(_, set)| !internal(set))
            .collect();
        let mut redundant: Vec<SolverItem> = dependent
            .iter()
            .flat_map(|(item, _)| item.iter().copied())
            .collect();
        redundant.sort();
        redundant.dedup();
        status.redundant = redundant;
        status.redundant_sets = dependent.into_iter().map(|(_, set)| set).collect();
        status.conflicts = a
            .conflicts
            .iter()
            .map(|d| self.items(&d.involved))
            .collect();
    }
}

/// The solver ids that planar constraints and dimensions are mapped onto:
/// the planar sketch's own system, or the in-plane relations of a 3D sketch
/// converted from a planar one (mitcad#1521, `crate::spatial`), whose
/// points and curves stand in for the spatial ones.
pub(crate) trait PlanarIds {
    fn point_id(&self, uid: EntityUid) -> Result<PointId, String>;
    fn curve_id(&self, uid: EntityUid) -> Result<EntityId, String>;
    /// The point that stands in for the midpoint of a line or an arc
    /// (mitcad#3356); none in a 3D sketch.
    fn mid_id(&self, curve: EntityUid) -> Result<PointId, String> {
        Err(format!("{} is not a point", Ref::Mid(curve)))
    }
    /// What an equal spacing measures from.
    fn anchor_of(&self, r: Ref) -> Result<SolverAnchor, String>;
    /// A tangent handle of a fit point spline (mitcad#3619); none in a 3D
    /// sketch.
    fn handle_id(&self, h: HandleRef) -> Result<mitcad_solver::Handle, String> {
        Err(format!("{h} is not a handle of a planar sketch"))
    }
    /// The point that stands at a handle's tip (mitcad#6707); none in a 3D
    /// sketch.
    fn tip_id(&self, h: HandleRef) -> Result<PointId, String> {
        Err(format!("{h} is not a handle of a planar sketch"))
    }
    /// The line that stands for a handle (mitcad#6707); none in a 3D
    /// sketch.
    fn handle_line_id(&self, h: HandleRef) -> Result<EntityId, String> {
        Err(format!("{h} is not a handle of a planar sketch"))
    }
    /// The line that stands for a control polygon segment (mitcad#4706);
    /// none in a 3D sketch's in-plane relations.
    fn segment_id(&self, s: SegmentRef) -> Result<EntityId, String> {
        Err(format!(
            "{s} is not a control polygon segment of a planar sketch"
        ))
    }
    /// An equal spacing's anchors, mode and direction, by its id.
    fn spacing_of(&self, constraint: ConstraintUid) -> Option<SpacingDef<'_>>;
}

/// An equal spacing's anchors, mode and direction.
pub(crate) type SpacingDef<'a> = (&'a [Ref], SpacingMode, Option<EntityUid>);

/// The solver point of a constraint's point slot: a point, or the one that
/// stands in for a curve's midpoint (mitcad#3356) or a handle's tip
/// (mitcad#6707).
fn position_id(ids: &dyn PlanarIds, r: Ref) -> Result<PointId, String> {
    match r {
        Ref::Point(u) => ids.point_id(u),
        Ref::Mid(u) => ids.mid_id(u),
        Ref::Tip(h) => ids.tip_id(h),
        Ref::Curve(_) => Err(format!("{r} is not a point")),
    }
}

/// Where the midpoint of a line or an arc is (mitcad#3356), its points at
/// `at`; None for another kind or a point not there.
pub(crate) fn mid_position(kind: &EntityKind, at: impl Fn(EntityUid) -> Option<P2>) -> Option<P2> {
    match kind {
        EntityKind::Line { start, end, .. } => {
            let (a, b) = (at(*start)?, at(*end)?);
            Some([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0])
        }
        EntityKind::Arc { center, start, end } => {
            let (c, a, b) = (at(*center)?, at(*start)?, at(*end)?);
            let (va, vb) = (sub(a, c), sub(b, c));
            let from = va[1].atan2(va[0]);
            let half = (from + angle_after(from, vb[1].atan2(vb[0]))) / 2.0;
            let r = norm(va);
            Some([c[0] + r * half.cos(), c[1] + r * half.sin()])
        }
        _ => None,
    }
}

impl PlanarIds for Built {
    fn point_id(&self, uid: EntityUid) -> Result<PointId, String> {
        self.point(uid)
    }

    fn mid_id(&self, curve: EntityUid) -> Result<PointId, String> {
        self.mids
            .get(&curve)
            .copied()
            .ok_or_else(|| format!("{} is not a point", Ref::Mid(curve)))
    }

    fn curve_id(&self, uid: EntityUid) -> Result<EntityId, String> {
        self.curve(uid)
    }

    fn anchor_of(&self, r: Ref) -> Result<SolverAnchor, String> {
        self.anchors
            .get(&r)
            .copied()
            .ok_or_else(|| format!("{r} is not a point, line, circle or arc to space"))
    }

    fn spacing_of(&self, constraint: ConstraintUid) -> Option<SpacingDef<'_>> {
        let (anchors, mode, direction) = self.spacings.get(&constraint)?;
        Some((anchors.as_slice(), *mode, *direction))
    }

    fn handle_id(&self, h: HandleRef) -> Result<mitcad_solver::Handle, String> {
        solver_handle(&self.fits, &self.curves, h)
            .ok_or_else(|| format!("{h} is not a handle of a fit point spline"))
    }

    fn tip_id(&self, h: HandleRef) -> Result<PointId, String> {
        self.tips
            .get(&h)
            .copied()
            .ok_or_else(|| format!("{h} is not a handle of a fit point spline"))
    }

    fn handle_line_id(&self, h: HandleRef) -> Result<EntityId, String> {
        self.handle_lines
            .get(&h)
            .copied()
            .ok_or_else(|| format!("{h} is not a handle of a fit point spline"))
    }

    fn segment_id(&self, s: SegmentRef) -> Result<EntityId, String> {
        self.segments
            .get(&s)
            .copied()
            .ok_or_else(|| format!("{s} is not a control polygon segment"))
    }
}

/// The solver's handle for `h` (mitcad#3619): of the splines through `fits`
/// (their fit points in order) among `curves`; none when it names no fit
/// point of one.
fn solver_handle(
    fits: &BTreeMap<EntityUid, (Vec<EntityUid>, bool)>,
    curves: &BTreeMap<EntityUid, EntityId>,
    h: HandleRef,
) -> Option<mitcad_solver::Handle> {
    let (fit, _) = fits.get(&h.curve)?;
    Some(mitcad_solver::Handle {
        spline: *curves.get(&h.curve)?,
        fit: fit.iter().position(|u| *u == h.point)?,
        after: h.side == HandleSide::After,
    })
}

/// The solver line a handle's Collinear refers to (mitcad#6707): a line of
/// the sketch or another handle's stand-in.
fn handle_to_line(ids: &dyn PlanarIds, to: HandleTo) -> Result<EntityId, String> {
    match to {
        HandleTo::Line(line) => ids.curve_id(line),
        HandleTo::Handle(h) => ids.handle_line_id(h),
    }
}

/// The solver line a segment relation refers to (mitcad#4706): a line of
/// the sketch or another segment's stand-in.
fn segment_to_id(ids: &dyn PlanarIds, to: SegmentTo) -> Result<EntityId, String> {
    match to {
        SegmentTo::Curve(line) => ids.curve_id(line),
        SegmentTo::Segment(s) => ids.segment_id(s),
    }
}

/// The solver direction a handle relation refers to (mitcad#3619).
fn handle_dir(ids: &dyn PlanarIds, to: HandleTo) -> Result<mitcad_solver::HandleDir, String> {
    Ok(match to {
        HandleTo::Line(line) => mitcad_solver::HandleDir::Line(ids.curve_id(line)?),
        HandleTo::Handle(h) => mitcad_solver::HandleDir::Handle(ids.handle_id(h)?),
    })
}

/// The solver constraint of a pattern's or an offset's binding (a 3D
/// sketch's in-plane patterns and offsets too, mitcad#1550).
pub(crate) fn planar_binding(ids: &dyn PlanarIds, kind: &BindingKind) -> Result<S, String> {
    let p = |u| ids.point_id(u);
    let c = |u| ids.curve_id(u);
    Ok(match *kind {
        BindingKind::Translated { a, b, by } => S::Translated {
            a: p(a)?,
            b: p(b)?,
            by,
        },
        BindingKind::Rotated {
            center,
            a,
            b,
            angle,
        } => S::Rotated {
            center: p(center)?,
            a: p(a)?,
            b: p(b)?,
            angle,
        },
        BindingKind::TurnedDirection {
            a_center,
            a,
            b_center,
            b,
            angle,
        } => S::TurnedDirection {
            a_center: p(a_center)?,
            a: p(a)?,
            b_center: p(b_center)?,
            b: p(b)?,
            angle,
        },
        BindingKind::EqualSize(a, b) => S::EqualSize(c(a)?, c(b)?),
        BindingKind::TangentAt { a, b, at } => S::TangentAt {
            a: c(a)?,
            b: c(b)?,
            at: p(at)?,
        },
        BindingKind::Midpoint { point, curve } => S::Midpoint(p(point)?, c(curve)?),
        BindingKind::HorizontalPoints { a, b } => S::HorizontalPoints(p(a)?, p(b)?),
        BindingKind::Distance { a, b, value } => S::Distance {
            a: p(a)?,
            b: p(b)?,
            value,
        },
        BindingKind::Radius { curve, value } => S::Radius {
            entity: c(curve)?,
            value,
        },
        BindingKind::MinorRadius { curve, value } => S::MinorRadius {
            ellipse: c(curve)?,
            value,
        },
        // Radial rows of circular patterns (mitcad#2693).
        BindingKind::MovedOut {
            center,
            a,
            b,
            angle,
            distance,
            ref middle,
        } => S::MovedOut {
            center: p(center)?,
            a: p(a)?,
            b: p(b)?,
            angle,
            distance,
            middle: middle.iter().map(|u| p(*u)).collect::<Result<_, _>>()?,
        },
        BindingKind::TurnedVector {
            a0,
            a,
            b0,
            b,
            angle,
        } => S::TurnedVector {
            a0: p(a0)?,
            a: p(a)?,
            b0: p(b0)?,
            b: p(b)?,
            angle,
        },
        // Guided copies and size increments of rectangular patterns
        // (mitcad#3525).
        BindingKind::Slid {
            a,
            b,
            by,
            direction,
        } => S::Slid {
            a: p(a)?,
            b: p(b)?,
            by,
            direction,
        },
        BindingKind::OnCurve { point, curve } => S::PointOnCurve(p(point)?, c(curve)?),
        BindingKind::RadiusStep { a, b, by } => S::RadiusStep {
            a: c(a)?,
            b: c(b)?,
            by,
        },
    })
}

/// The binding's points and curves, as references.
pub(crate) fn binding_refs(kind: &BindingKind) -> Vec<Ref> {
    use Ref::{Curve, Point};
    match *kind {
        BindingKind::Translated { a, b, .. } => vec![Point(a), Point(b)],
        BindingKind::Rotated { center, a, b, .. } => vec![Point(center), Point(a), Point(b)],
        BindingKind::TurnedDirection {
            a_center,
            a,
            b_center,
            b,
            ..
        } => vec![Point(a_center), Point(a), Point(b_center), Point(b)],
        BindingKind::EqualSize(a, b) => vec![Curve(a), Curve(b)],
        BindingKind::TangentAt { a, b, at } => vec![Curve(a), Curve(b), Point(at)],
        BindingKind::Midpoint { point, curve } => vec![Point(point), Curve(curve)],
        BindingKind::HorizontalPoints { a, b } => vec![Point(a), Point(b)],
        BindingKind::Distance { a, b, .. } => vec![Point(a), Point(b)],
        BindingKind::Radius { curve, .. } | BindingKind::MinorRadius { curve, .. } => {
            vec![Curve(curve)]
        }
        // Radial rows of circular patterns (mitcad#2693).
        BindingKind::MovedOut {
            center,
            a,
            b,
            ref middle,
            ..
        } => [center, a, b]
            .into_iter()
            .chain(middle.iter().copied())
            .map(Point)
            .collect(),
        BindingKind::TurnedVector { a0, a, b0, b, .. } => {
            vec![Point(a0), Point(a), Point(b0), Point(b)]
        }
        // Guided copies and size increments of rectangular patterns
        // (mitcad#3525).
        BindingKind::Slid { a, b, .. } => vec![Point(a), Point(b)],
        BindingKind::OnCurve { point, curve } => vec![Point(point), Curve(curve)],
        BindingKind::RadiusStep { a, b, .. } => vec![Curve(a), Curve(b)],
    }
}

/// The solver constraints of a planar constraint.
pub(crate) fn planar_constraint(
    ids: &dyn PlanarIds,
    kind: &ConstraintKind,
) -> Result<Vec<S>, String> {
    use ConstraintKind as K;
    let (p, c) = (|u| ids.point_id(u), |u| ids.curve_id(u));
    Ok(match kind {
        // A point slot may be a curve's midpoint (mitcad#3356).
        K::Coincident { point, entity } => vec![match entity {
            Ref::Curve(e) => S::PointOnCurve(position_id(ids, *point)?, c(*e)?),
            _ => S::Coincident(position_id(ids, *point)?, position_id(ids, *entity)?),
        }],
        K::Horizontal { line } => vec![S::Horizontal(c(*line)?)],
        K::Vertical { line } => vec![S::Vertical(c(*line)?)],
        K::HorizontalPoints { a, b } => vec![S::HorizontalPoints(
            position_id(ids, *a)?,
            position_id(ids, *b)?,
        )],
        K::VerticalPoints { a, b } => vec![S::VerticalPoints(
            position_id(ids, *a)?,
            position_id(ids, *b)?,
        )],
        K::Parallel { a, b } => vec![S::Parallel(c(*a)?, c(*b)?)],
        // Its picked place (mitcad#3946) seats the contact once added
        // (`Built::new`).
        K::Perpendicular { a, b, .. } => vec![S::Perpendicular(c(*a)?, c(*b)?)],
        K::Collinear { a, b } => vec![S::Collinear(c(*a)?, c(*b)?)],
        K::Tangent { a, b, at: None } => vec![S::Tangent(c(*a)?, c(*b)?)],
        K::Smooth { a, b, at: None } => vec![S::Smooth(c(*a)?, c(*b)?)],
        // At a chosen end (mitcad#783).
        K::Tangent { a, b, at: Some(q) } => vec![S::TangentAt {
            a: c(*a)?,
            b: c(*b)?,
            at: p(*q)?,
        }],
        K::Smooth { a, b, at: Some(q) } => vec![S::SmoothAt {
            a: c(*a)?,
            b: c(*b)?,
            at: p(*q)?,
        }],
        K::Equal { a, b } => vec![S::Equal(c(*a)?, c(*b)?)],
        K::Concentric { a, b } => vec![S::Concentric(c(*a)?, c(*b)?)],
        K::Midpoint { point, curve } => vec![S::Midpoint(p(*point)?, c(*curve)?)],
        // About a centre point (mitcad#3394): half a turn apart.
        K::Symmetric {
            a, b, axis, radii, ..
        } if axis.is_position() => {
            let center = position_id(ids, *axis)?;
            vec![match (a, b) {
                (a, b) if a.is_position() && b.is_position() => S::Rotated {
                    center,
                    a: position_id(ids, *a)?,
                    b: position_id(ids, *b)?,
                    angle: std::f64::consts::PI,
                },
                (Ref::Curve(a), Ref::Curve(b)) => S::SymmetricAbout {
                    a: c(*a)?,
                    b: c(*b)?,
                    center,
                    radii: *radii,
                },
                _ => return Err("symmetric entities must be two points or two curves".to_owned()),
            }]
        }
        K::Symmetric {
            a,
            b,
            axis,
            radii,
            centres,
        } => {
            let Ref::Curve(axis) = axis else {
                unreachable!("a position is handled above");
            };
            vec![match (a, b) {
                // Points or curves' midpoints (mitcad#3356).
                (a, b) if a.is_position() && b.is_position() => S::SymmetricPoints {
                    a: position_id(ids, *a)?,
                    b: position_id(ids, *b)?,
                    axis: c(*axis)?,
                },
                // Two arcs' ends, their centres held elsewhere
                // (mitcad#3491).
                (Ref::Curve(a), Ref::Curve(b)) if !*centres => S::SymmetricEnds {
                    a: c(*a)?,
                    b: c(*b)?,
                    axis: c(*axis)?,
                },
                (Ref::Curve(a), Ref::Curve(b)) if *radii => S::SymmetricEntities {
                    a: c(*a)?,
                    b: c(*b)?,
                    axis: c(*axis)?,
                },
                // The positions only (mitcad#865).
                (Ref::Curve(a), Ref::Curve(b)) => S::SymmetricCentres {
                    a: c(*a)?,
                    b: c(*b)?,
                    axis: c(*axis)?,
                },
                _ => return Err("symmetric entities must be two points or two curves".to_owned()),
            }]
        }
        K::EqualSpacing {
            anchors,
            mode,
            direction,
        } => vec![S::EqualSpacing {
            anchors: anchors
                .iter()
                .map(|r| ids.anchor_of(*r))
                .collect::<Result<Vec<_>, _>>()?,
            mode: spacing_mode(ids, *mode, *direction)?,
        }],
        // Tangent handles of fit point splines (mitcad#3619).
        K::HandleHorizontal { handle } => vec![S::HandleHorizontal(ids.handle_id(*handle)?)],
        K::HandleVertical { handle } => vec![S::HandleVertical(ids.handle_id(*handle)?)],
        K::HandleParallel { handle, to } => vec![S::HandleParallel(
            ids.handle_id(*handle)?,
            handle_dir(ids, *to)?,
        )],
        K::HandlePerpendicular { handle, to } => vec![S::HandlePerpendicular(
            ids.handle_id(*handle)?,
            handle_dir(ids, *to)?,
        )],
        K::HandleEqual { a, b } => {
            vec![S::HandleEqual(ids.handle_id(*a)?, handle_dir(ids, *b)?)]
        }
        // As a line's, by the handle's stand-in (mitcad#6707); the line
        // first, whose own ends the shared points are taken from.
        K::HandleCollinear { handle, to } => vec![S::Collinear(
            handle_to_line(ids, *to)?,
            ids.handle_line_id(*handle)?,
        )],
        K::HandleTangent { handle, curve } => {
            vec![S::Tangent(ids.handle_line_id(*handle)?, c(*curve)?)]
        }
        // Control polygon segments (mitcad#4706): their stand-in lines.
        K::SegmentHorizontal { segment } => vec![S::Horizontal(ids.segment_id(*segment)?)],
        K::SegmentVertical { segment } => vec![S::Vertical(ids.segment_id(*segment)?)],
        K::SegmentParallel { segment, to } => vec![S::Parallel(
            ids.segment_id(*segment)?,
            segment_to_id(ids, *to)?,
        )],
        K::SegmentPerpendicular { segment, to } => vec![S::Perpendicular(
            ids.segment_id(*segment)?,
            segment_to_id(ids, *to)?,
        )],
        K::SegmentEqual { segment, to } => vec![S::Equal(
            ids.segment_id(*segment)?,
            segment_to_id(ids, *to)?,
        )],
        // As on a line (mitcad#6573).
        K::SegmentCoincident { point, segment } => vec![S::PointOnCurve(
            position_id(ids, *point)?,
            ids.segment_id(*segment)?,
        )],
        K::SegmentMidpoint { point, segment } => {
            vec![S::Midpoint(p(*point)?, ids.segment_id(*segment)?)]
        }
        K::SegmentCollinear { segment, to } => vec![S::Collinear(
            ids.segment_id(*segment)?,
            segment_to_id(ids, *to)?,
        )],
    })
}

fn spacing_mode(
    ids: &dyn PlanarIds,
    mode: SpacingMode,
    direction: Option<EntityUid>,
) -> Result<SolverSpacing, String> {
    Ok(match mode {
        SpacingMode::Horizontal => SolverSpacing::Horizontal,
        SpacingMode::Vertical => SolverSpacing::Vertical,
        SpacingMode::Along => SolverSpacing::Along(
            ids.curve_id(direction.ok_or("an along spacing needs a direction line")?)?,
        ),
        SpacingMode::PointToPoint => SolverSpacing::PointToPoint,
    })
}

/// The solver constraint of a driving planar dimension at `value`.
pub(crate) fn planar_dimension(
    ids: &dyn PlanarIds,
    kind: &DimensionKind,
    value: f64,
) -> Result<S, String> {
    use DimensionKind as D;
    let (p, c) = (|u| ids.point_id(u), |u| ids.curve_id(u));
    // A point, or the midpoint of a line or an arc (mitcad#4587).
    let at = |r: Ref| position_id(ids, r);
    Ok(match kind {
        D::Distance { a, b } => S::Distance {
            a: at(*a)?,
            b: at(*b)?,
            value,
        },
        // The stored direction (mitcad#5804): `b - a` at the value, or
        // `a - b`. One whose direction is still to be read (never one the
        // model settled) holds its size on the side its point is.
        D::HorizontalDistance {
            a,
            b,
            signed,
            reversed,
        } => S::HorizontalDistance {
            a: at(*a)?,
            b: at(*b)?,
            value: if *reversed { -value } else { value },
            signed: *signed,
        },
        D::VerticalDistance {
            a,
            b,
            signed,
            reversed,
        } => S::VerticalDistance {
            a: at(*a)?,
            b: at(*b)?,
            value: if *reversed { -value } else { value },
            signed: *signed,
        },
        D::PointLineDistance { point, line } => S::PointLineDistance {
            point: at(*point)?,
            line: c(*line)?,
            value,
        },
        D::LineDistance { a, b } => S::LineDistance {
            a: c(*a)?,
            b: c(*b)?,
            value,
        },
        D::TangentDistance {
            circle,
            line,
            side,
            cap,
        } => S::TangentDistance {
            circle: c(*circle)?,
            line: c(*line)?,
            value,
            far: side.far(),
            inside: side.inside(),
            // A full circle's cap keeps its side of the line (mitcad#3971).
            left: cap
                .filter(|_| side.inside())
                .map(|cap| cap == LineSide::Left),
        },
        D::ConcentricDistance { a, b } => S::RadiusGap {
            a: c(*a)?,
            b: c(*b)?,
            value,
        },
        D::Length { line } => S::Length {
            line: c(*line)?,
            value,
        },
        D::Angle { a, b, .. } => S::Angle {
            a: c(*a)?,
            b: c(*b)?,
            value,
            // Reversing both rays keeps the angle.
            supplement: kind.angle_side().map(|[ra, rb]| ra != rb),
        },
        D::Radius { curve } => S::Radius {
            entity: c(*curve)?,
            value,
        },
        D::Diameter { curve } => S::Diameter {
            entity: c(*curve)?,
            value,
        },
        D::ArcLength { arc } => S::ArcLength {
            arc: c(*arc)?,
            value,
        },
        D::ArcAngle { arc } => S::ArcSweep {
            arc: c(*arc)?,
            value,
        },
        D::MajorRadius { ellipse } => S::MajorRadius {
            ellipse: c(*ellipse)?,
            value,
        },
        D::MinorRadius { ellipse } => S::MinorRadius {
            ellipse: c(*ellipse)?,
            value,
        },
        D::LinearDiameter { axis, entity } => match entity {
            Ref::Point(point) => S::PointLineDistance {
                point: p(*point)?,
                line: c(*axis)?,
                value: value / 2.0,
            },
            Ref::Curve(line) => S::LineDistance {
                a: c(*axis)?,
                b: c(*line)?,
                value: value / 2.0,
            },
            Ref::Mid(_) | Ref::Tip(_) => return Err(format!("{entity} is not a point")),
        },
        // The first interval; the equal spacing passes it on.
        D::Spacing { constraint } => {
            let Some((anchors, mode, direction)) = ids.spacing_of(*constraint) else {
                return Err(format!("{constraint} is not an equal spacing"));
            };
            let [a, b, ..] = anchors else {
                return Err(format!("{constraint} has fewer than two anchors"));
            };
            S::Spacing {
                a: ids.anchor_of(*a)?,
                b: ids.anchor_of(*b)?,
                mode: spacing_mode(ids, mode, direction)?,
                value,
            }
        }
        D::TangentCircleDistance { a, b, side } => {
            let (far_a, far_b) = side.far_pair();
            S::TangentCircleDistance {
                a: c(*a)?,
                b: c(*b)?,
                value,
                inside: side.inside(),
                far_a,
                far_b,
            }
        }
        D::TangentPointDistance {
            circle,
            point,
            side,
        } => S::TangentPointDistance {
            circle: c(*circle)?,
            point: p(*point)?,
            value,
            inside: side.inside(),
            far: side.far(),
        },
        // Tangent handles of fit point splines (mitcad#3619).
        D::HandleLength { handle } => S::HandleLength {
            handle: ids.handle_id(*handle)?,
            value,
        },
        D::HandleAngle {
            handle,
            to,
            reverse,
        } => S::HandleAngle {
            handle: ids.handle_id(*handle)?,
            to: handle_dir(ids, *to)?,
            value,
            reverse: *reverse,
        },
        // Control polygon segments (mitcad#4706): their stand-in lines.
        D::SegmentLength { segment } => S::Length {
            line: ids.segment_id(*segment)?,
            value,
        },
        D::SegmentAngle {
            segment,
            to,
            reverse,
        } => S::Angle {
            a: ids.segment_id(*segment)?,
            b: segment_to_id(ids, *to)?,
            value,
            supplement: Some(*reverse),
        },
    })
}

/// The side of `line` the cap of an inside tangent distance on the full
/// circle `circle` is on in solved geometry (mitcad#3971). Without
/// `value`, the side away from the centre, where a newly placed one
/// measures; with the value the dimension holds now, the side whose depth
/// in this geometry is nearer to it: across from the centre for a depth
/// within the radius, the centre's own side once a depth past the radius
/// has taken the centre across. None for an arc (its middle tells), for
/// anything else, and for a centre on the line.
pub fn circle_cap(
    solved: &Solved,
    circle: EntityUid,
    line: EntityUid,
    value: Option<f64>,
) -> Option<LineSide> {
    let Curve2::Circle { center, radius, .. } = solved.curves.get(&circle)? else {
        return None;
    };
    let Curve2::Line { a, b } = solved.curves.get(&line)? else {
        return None;
    };
    let across = cross(sub(*b, *a), sub(*center, *a)).abs() / norm(sub(*b, *a));
    let own = LineSide::of(*center, *a, *b);
    let beyond = value.is_some_and(|v| (radius + across - v).abs() < (radius - across - v).abs());
    if beyond {
        own
    } else {
        own.map(LineSide::other)
    }
}

/// The value a dimension measures in solved geometry.
pub fn measure(kind: &DimensionKind, solved: &Solved) -> Option<f64> {
    use DimensionKind as D;
    let p = |u: &EntityUid| solved.points.get(u).copied();
    // A point, the midpoint of a line or an arc (mitcad#4587), or a
    // handle's tip (mitcad#6707).
    let at = |r: &Ref| match r {
        Ref::Point(u) => p(u),
        Ref::Mid(u) => solved.curves.get(u)?.middle(),
        Ref::Tip(h) => handle_tip(&solved.fit_handles, *h),
        Ref::Curve(_) => None,
    };
    let line = |u: &EntityUid| match solved.curves.get(u)? {
        Curve2::Line { a, b } => Some((*a, *b)),
        _ => None,
    };
    let point_line = |q: P2, (a, b): (P2, P2)| cross(sub(q, a), unit(sub(b, a))).abs();
    let radius = |u: &EntityUid| match solved.curves.get(u)? {
        Curve2::Circle { radius, .. } | Curve2::Arc { radius, .. } => Some(*radius),
        _ => None,
    };
    let centre = |u: &EntityUid| match solved.curves.get(u)? {
        Curve2::Circle { center, .. } | Curve2::Arc { center, .. } => Some(*center),
        _ => None,
    };
    Some(match kind {
        D::Distance { a, b } => dist(at(a)?, at(b)?),
        D::HorizontalDistance { a, b, .. } => directed(at(b)?[0] - at(a)?[0], kind),
        D::VerticalDistance { a, b, .. } => directed(at(b)?[1] - at(a)?[1], kind),
        D::PointLineDistance { point, line: l } => point_line(at(point)?, line(l)?),
        D::LineDistance { a, b } => {
            let (b0, b1) = line(b)?;
            point_line([(b0[0] + b1[0]) / 2.0, (b0[1] + b1[1]) / 2.0], line(a)?)
        }
        D::TangentDistance {
            circle,
            line: l,
            side,
            cap,
        } => {
            let centre = match solved.curves.get(circle)? {
                Curve2::Circle { center, .. } | Curve2::Arc { center, .. } => *center,
                _ => return None,
            };
            let to_centre = point_line(centre, line(l)?);
            // To the far side (mitcad#2451); inside, a line that cuts the
            // circle, the depth of the cap across it (mitcad#3901): an
            // arc's on the side of its middle, a full circle's on the side
            // it keeps (mitcad#3971), which takes the centre's distance as
            // well once the centre is across too, as the solver measures
            // it.
            if side.inside() {
                let (a, b) = line(l)?;
                let across = |q: P2| cross(sub(q, a), unit(sub(b, a)));
                let beyond = match (cap, solved.curves.get(circle)?) {
                    (Some(cap), _) => LineSide::of(centre, a, b) == Some(*cap),
                    (
                        None,
                        Curve2::Arc {
                            center,
                            radius,
                            start,
                            end,
                        },
                    ) => {
                        let at = (start + end) / 2.0;
                        let middle = [center[0] + radius * at.cos(), center[1] + radius * at.sin()];
                        (across(middle) < 0.0) == (across(centre) < 0.0)
                    }
                    _ => false,
                };
                if beyond {
                    radius(circle)? + to_centre
                } else {
                    radius(circle)? - to_centre
                }
            } else if side.far() {
                to_centre + radius(circle)?
            } else {
                to_centre - radius(circle)?
            }
        }
        D::ConcentricDistance { a, b } => (radius(b)? - radius(a)?).abs(),
        D::Length { line: l } => {
            let (a, b) = line(l)?;
            dist(a, b)
        }
        D::Angle { a, b, .. } => angle_on_side(
            line(a)?,
            line(b)?,
            kind.angle_side().unwrap_or([false, false]),
        ),
        D::Radius { curve } => radius(curve)?,
        D::Diameter { curve } => 2.0 * radius(curve)?,
        D::ArcLength { arc } => match solved.curves.get(arc)? {
            Curve2::Arc {
                radius, start, end, ..
            } => radius * (end - start),
            _ => return None,
        },
        D::ArcAngle { arc } => match solved.curves.get(arc)? {
            Curve2::Arc { start, end, .. } => end - start,
            _ => return None,
        },
        D::MajorRadius { ellipse } => match solved.curves.get(ellipse)? {
            Curve2::Ellipse { major, .. } | Curve2::EllipticalArc { major, .. } => *major,
            _ => return None,
        },
        D::MinorRadius { ellipse } => match solved.curves.get(ellipse)? {
            Curve2::Ellipse { minor, .. } | Curve2::EllipticalArc { minor, .. } => *minor,
            _ => return None,
        },
        D::LinearDiameter { axis, entity } => {
            let axis = line(axis)?;
            2.0 * match entity {
                Ref::Point(q) => point_line(p(q)?, axis),
                Ref::Curve(l) => {
                    let (b0, b1) = line(l)?;
                    point_line([(b0[0] + b1[0]) / 2.0, (b0[1] + b1[1]) / 2.0], axis)
                }
                Ref::Mid(_) | Ref::Tip(_) => return None,
            }
        }
        // Measured on its constraint: see `measure_in`.
        D::Spacing { .. } => return None,
        D::TangentCircleDistance { a, b, side } => {
            let gap = dist(centre(a)?, centre(b)?);
            let (ra, rb) = (radius(a)?, radius(b)?);
            // Far sides add the radius (mitcad#2451).
            let (far_a, far_b) = side.far_pair();
            let from = |far: bool, r: f64| if far { r } else { -r };
            if side.inside() {
                (ra - rb).abs() - gap
            } else {
                gap + from(far_a, ra) + from(far_b, rb)
            }
        }
        D::TangentPointDistance {
            circle,
            point,
            side,
        } => {
            let to_centre = dist(centre(circle)?, p(point)?);
            match side {
                TangentSide::Far => to_centre + radius(circle)?,
                TangentSide::Inside => radius(circle)? - to_centre,
                TangentSide::Outside | TangentSide::NearFar => to_centre - radius(circle)?,
            }
        }
        // Tangent handles of fit point splines (mitcad#3619).
        D::HandleLength { handle } => norm(handle_vector(&solved.fit_handles, *handle)?),
        D::HandleAngle {
            handle,
            to,
            reverse,
        } => {
            let a = handle_vector(&solved.fit_handles, *handle)?;
            let b = match to {
                HandleTo::Line(l) => {
                    let (b0, b1) = line(l)?;
                    sub(b1, b0)
                }
                HandleTo::Handle(o) => handle_vector(&solved.fit_handles, *o)?,
            };
            handle_angle(a, b, *reverse)
        }
        // Control polygon segments (mitcad#4706): from the first control
        // point to the second.
        D::SegmentLength { segment } => dist(p(&segment.a)?, p(&segment.b)?),
        D::SegmentAngle {
            segment,
            to,
            reverse,
        } => {
            let a = sub(p(&segment.b)?, p(&segment.a)?);
            let b = match to {
                SegmentTo::Curve(l) => {
                    let (b0, b1) = line(l)?;
                    sub(b1, b0)
                }
                SegmentTo::Segment(o) => sub(p(&o.b)?, p(&o.a)?),
            };
            handle_angle(a, b, *reverse)
        }
    })
}

/// A horizontal or vertical distance's measure of the offset `b - a`
/// (mitcad#5804): the offset in its stored direction, or the size for one
/// whose direction is still to be read.
fn directed(offset: f64, kind: &DimensionKind) -> f64 {
    match kind.stored_direction() {
        Some(true) => -offset,
        Some(false) => offset,
        None => offset.abs(),
    }
}

/// [`measure`], also of a spacing dimension: the size of its equal
/// spacing's first interval (mitcad#221).
pub fn measure_in(
    kind: &DimensionKind,
    solved: &Solved,
    constraints: &[Constraint],
) -> Option<f64> {
    if let DimensionKind::Spacing { constraint } = kind {
        let ConstraintKind::EqualSpacing {
            anchors,
            mode,
            direction,
        } = &constraints.iter().find(|c| c.id == *constraint)?.kind
        else {
            return None;
        };
        return spacing::intervals(solved, anchors, *mode, *direction)?
            .first()
            .map(|v| v.abs());
    }
    measure(kind, solved)
}

/// What a conflict of a solve is told with (mitcad#1566).
fn words<'a>(
    entities: &'a [Entity],
    constraints: &'a [Constraint],
    dimensions: &'a [DimensionInput<'a>],
    extra: &'a Extra<'a>,
) -> conflict::Context<'a> {
    conflict::Context {
        entities,
        constraints,
        dimensions,
        bindings: extra.bindings,
    }
}

std::thread_local! {
    /// The solves made on this thread ([`solves_made`]).
    static SOLVES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How many times this thread solved a planar sketch, a drag counted as
/// one: the tests count an edit's solves with it (mitcad#6627).
#[doc(hidden)]
pub fn solves_made() -> u64 {
    SOLVES.with(std::cell::Cell::get)
}

fn count_solve() {
    SOLVES.with(|n| n.set(n.get() + 1));
}

/// Solves the sketch from its stored positions.
pub fn solve(
    entities: &[Entity],
    constraints: &[Constraint],
    dimensions: &[DimensionInput<'_>],
) -> Result<Solved, SolveError> {
    solve_extra(entities, constraints, dimensions, &Extra::default())
}

/// [`solve`] with pattern bindings and entities left out.
pub fn solve_extra(
    entities: &[Entity],
    constraints: &[Constraint],
    dimensions: &[DimensionInput<'_>],
    extra: &Extra<'_>,
) -> Result<Solved, SolveError> {
    count_solve();
    let mut built =
        Built::new(entities, constraints, dimensions, extra).map_err(SolveError::new)?;
    let violated = built.violated();
    built.solve(&words(entities, constraints, dimensions, extra))?;
    let mut solved = built.read(entities, constraints, dimensions);
    built.analyze(&mut solved);
    solved.status.stored_violations = violated;
    solved.status.not_parallel = not_parallel(dimensions, &solved);
    Ok(solved)
}

/// How far apart the distances of a line's two ends from the other line
/// of a line distance may be (millimetres) before the lines count as not
/// parallel (mitcad#1774); well above what a solve leaves of a Parallel.
const NOT_PARALLEL_GAP: f64 = 1e-5;

/// The line distances of `dimensions` between lines that are not parallel
/// in `solved` (mitcad#1774, [`SketchStatus::not_parallel`]): the ends of
/// the second line lie at distances from the first that differ by more
/// than [`NOT_PARALLEL_GAP`].
fn not_parallel(dimensions: &[DimensionInput<'_>], solved: &Solved) -> Vec<ConstraintUid> {
    let line = |id: &EntityUid| match solved.curves.get(id) {
        Some(Curve2::Line { a, b }) => Some((*a, *b)),
        _ => None,
    };
    dimensions
        .iter()
        .filter_map(|d| {
            let DimensionKind::LineDistance { a, b } = d.kind else {
                return None;
            };
            let ((a0, a1), (b0, b1)) = (line(a)?, line(b)?);
            let along = sub(a1, a0);
            let length = norm(along);
            if !(length.is_finite() && length > 0.0) {
                return None;
            }
            let from_a = |p: P2| cross(along, sub(p, a0)) / length;
            ((from_a(b1) - from_a(b0)).abs() > NOT_PARALLEL_GAP).then_some(d.id)
        })
        .collect()
}

/// The constraints and dimensions that `entities`' positions do not meet
/// (1e-4 mm), without solving: every one of `constraints` (active or not)
/// and the driving ones of `dimensions`. Empty when they cannot be built
/// into a system. The solve's [`SketchStatus::unmet_inactive`] (mitcad#721)
/// is this on the solved positions, for the inactive ones.
pub fn unmet(
    entities: &[Entity],
    constraints: &[Constraint],
    dimensions: &[DimensionInput<'_>],
    extra: &Extra<'_>,
) -> Vec<ConstraintUid> {
    let all: Vec<Constraint> = constraints
        .iter()
        .map(|c| Constraint {
            active: true,
            ..c.clone()
        })
        .collect();
    let Ok(mut built) = Built::new(entities, &all, dimensions, extra) else {
        return Vec::new();
    };
    built
        .violated()
        .into_iter()
        .filter_map(|item| match item {
            SolverItem::Constraint(k) => Some(k),
            SolverItem::Fixed(_) => None,
        })
        .collect()
}

/// Solves, then pulls the goals toward their targets as far as the
/// constraints allow (the solver's drag).
pub fn drag(
    entities: &[Entity],
    constraints: &[Constraint],
    dimensions: &[DimensionInput<'_>],
    goals: &[Goal],
) -> Result<Solved, SolveError> {
    drag_extra(entities, constraints, dimensions, &Extra::default(), goals)
}

/// [`drag`] with pattern bindings and entities left out.
pub fn drag_extra(
    entities: &[Entity],
    constraints: &[Constraint],
    dimensions: &[DimensionInput<'_>],
    extra: &Extra<'_>,
    goals: &[Goal],
) -> Result<Solved, SolveError> {
    count_solve();
    let mut built =
        Built::new(entities, constraints, dimensions, extra).map_err(SolveError::new)?;
    let told = words(entities, constraints, dimensions, extra);
    built.solve(&told)?;
    let mut solver_goals = Vec::new();
    for goal in goals {
        solver_goals.push(match *goal {
            Goal::Point(uid, target) => DragGoal::Point {
                point: built.point(uid).map_err(SolveError::new)?,
                target,
            },
            Goal::Radius(uid, target) => DragGoal::Radius {
                entity: built.curve(uid).map_err(SolveError::new)?,
                target,
            },
        });
    }
    built.system.drag(&solver_goals, &SolveOptions::default());
    // The drag leaves the constraints satisfied; tighten as after a solve.
    built.solve(&told)?;
    let mut solved = built.read(entities, constraints, dimensions);
    built.analyze(&mut solved);
    solved.status.not_parallel = not_parallel(dimensions, &solved);
    Ok(solved)
}
