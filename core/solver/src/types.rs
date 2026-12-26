// SPDX-License-Identifier: MIT
//! Public identifiers, constraint definitions, options and results.

use std::fmt;

/// A point of the sketch. Entities refer to points, and entities that share a
/// point are joined there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PointId(pub(crate) u32);

/// A curve: line, circle, arc, ellipse, elliptical arc or spline.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EntityId(pub(crate) u32);

/// A constraint or dimension.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ConstraintId(pub(crate) u32);

impl PointId {
    /// Index in creation order (stable for the lifetime of the system).
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

impl EntityId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

impl ConstraintId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Kind of an entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntityKind {
    Line,
    Circle,
    /// Counter-clockwise from the start point to the end point.
    Arc,
    Ellipse,
    /// Counter-clockwise (in the ellipse parameter) from start to end.
    EllipticalArc,
    /// B-spline defined by control points (degree, knots and weights fixed).
    BSpline,
    /// Cubic spline interpolating fit points.
    FittedSpline,
}

/// End condition of a fitted spline.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SplineEnd {
    /// Zero second derivative (a natural spline end). Dropped automatically
    /// when a tangent constraint controls this end, which leaves the tangent
    /// magnitude free.
    #[default]
    Natural,
    /// The end tangent is free (two degrees of freedom: direction and
    /// magnitude), to be constrained by the caller.
    Free,
    /// A closed (periodic) spline (mitcad#783), given for both ends: the
    /// curve runs on from the last fit point back to the first and has the
    /// same first and second derivatives at both ends (C2 through the
    /// first fit point). The fit points are listed once, at least three.
    Periodic,
}

/// Where an equal spacing measures from: a point (a sketch point, the centre
/// of a circle or an arc), or the middle of two points (the midpoint of a
/// line).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Point(PointId),
    Mid(PointId, PointId),
}

impl Anchor {
    /// The points the anchor is made of.
    pub fn points(self) -> Vec<PointId> {
        match self {
            Anchor::Point(p) => vec![p],
            Anchor::Mid(p, q) => vec![p, q],
        }
    }
}

/// What the intervals of an equal spacing measure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpacingMode {
    /// The x offset of successive anchors (their y is left free).
    Horizontal,
    /// The y offset of successive anchors (their x is left free).
    Vertical,
    /// The offset projected on the direction of a line (the offset across
    /// it is left free).
    Along(EntityId),
    /// The distance between successive anchors.
    PointToPoint,
}

/// A constraint or a dimension. Dimensions carry a target `value` in
/// millimetres or radians, which [`crate::System::set_dimension_value`]
/// changes later.
///
/// Orientation choices (the side of a point-line distance, the side of a
/// tangency, the quadrant of an angle, internal or external tangency of
/// circles) are taken from the geometry when the constraint is added and
/// kept afterwards, so dimension changes do not mirror the geometry.
#[derive(Clone, Debug, PartialEq)]
pub enum Constraint {
    /// Two points at the same place.
    Coincident(PointId, PointId),
    /// A point on a curve: the infinite line, the full circle of an arc, the
    /// full ellipse of an elliptical arc, or the parameter range of a spline.
    PointOnCurve(PointId, EntityId),
    /// A horizontal line.
    Horizontal(EntityId),
    /// A vertical line.
    Vertical(EntityId),
    /// Two points on a horizontal line.
    HorizontalPoints(PointId, PointId),
    /// Two points on a vertical line.
    VerticalPoints(PointId, PointId),
    Parallel(EntityId, EntityId),
    /// Two lines at right angles; a line and a circle or arc (either
    /// order) with the center on the infinite line; or two circles or arcs
    /// whose circles cross at right angles, `|c1 c2|^2 = r1^2 + r2^2`
    /// (mitcad#2114). Circles with a common center (coincident centers or a
    /// concentric constraint) conflict with it.
    Perpendicular(EntityId, EntityId),
    /// Tangency between a line, circle, arc or spline and a circle, arc or
    /// spline (or a line and a spline). When the curves share a point (a
    /// common end point, a coincident constraint, or a point held on a curve
    /// by point-on-curve, midpoint or collinear constraints, mitcad#2006),
    /// the tangency is at that point (a G1 join). An elliptical arc is
    /// tangent to a spline only where their ends meet (mitcad#2107).
    Tangent(EntityId, EntityId),
    /// Curvature continuity (G2) where a spline joins a line, an arc, an
    /// elliptical arc or another spline at a shared end point: tangent there
    /// and with equal curvature (zero for a line). The splines need clamped
    /// knots.
    Smooth(EntityId, EntityId),
    /// Equal length (lines), equal radius (circles and arcs) or equal minor
    /// radius (ellipses and elliptical arcs).
    Equal(EntityId, EntityId),
    /// The point does not move (its position at the start of each solve).
    FixPoint(PointId),
    /// All points and radii of the entity stay where they are.
    FixEntity(EntityId),
    /// The point at the midpoint of a line or of an arc.
    Midpoint(PointId, EntityId),
    /// Circles, arcs, ellipses or elliptical arcs with the same centre.
    Concentric(EntityId, EntityId),
    /// Two lines on the same infinite line.
    Collinear(EntityId, EntityId),
    /// Two points mirrored about a line.
    SymmetricPoints {
        a: PointId,
        b: PointId,
        axis: EntityId,
    },
    /// Two lines, circles or arcs mirrored about a line.
    SymmetricEntities {
        a: EntityId,
        b: EntityId,
        axis: EntityId,
    },
    /// Two circles or arcs mirrored about a line with their radii left to
    /// other constraints (mitcad#865): the centres mirrored, and an arc's
    /// ends mirrored in direction from its centre. Two lines as
    /// [`Constraint::SymmetricEntities`].
    SymmetricCentres {
        a: EntityId,
        b: EntityId,
        axis: EntityId,
    },
    /// Two arcs mirrored about a line with their centres left to other
    /// constraints (mitcad#3491): the end of `a` and the start of `b`
    /// mirrored, and the end of `b` in the mirrored direction of `a`'s
    /// start, as [`Constraint::SymmetricEntities`] holds them.
    SymmetricEnds {
        a: EntityId,
        b: EntityId,
        axis: EntityId,
    },
    /// Distance between two points.
    Distance {
        a: PointId,
        b: PointId,
        value: f64,
    },
    /// Distance of a point from an (infinite) line.
    PointLineDistance {
        point: PointId,
        line: EntityId,
        value: f64,
    },
    /// Distance between two lines (meant for parallel lines): the distance of
    /// the midpoint of `b` from the line `a`.
    LineDistance {
        a: EntityId,
        b: EntityId,
        value: f64,
    },
    /// The gap between a circle (or arc) and a line (meant for a line the
    /// circle does not cross): the distance of its centre from the line
    /// minus its radius; with `far` (mitcad#2451) plus its radius, to the
    /// circle's far side. With `inside` (mitcad#3901), for a line that cuts
    /// the circle: the depth of the cap across the line, the radius minus
    /// the centre's distance on the cap's side (plus it once the centre is
    /// across too). The cap is chosen when the dimension is added: an
    /// arc's is on the side of the arc's middle, a circle's on the side
    /// away from its centre, unless `left` says which (mitcad#3971).
    TangentDistance {
        circle: EntityId,
        line: EntityId,
        value: f64,
        far: bool,
        inside: bool,
        /// Inside: the side of the line the cap is on, left of the line's
        /// direction from its first point to its second (`Some(true)`) or
        /// right of it (`Some(false)`), whatever the geometry is when the
        /// constraint is added. A full circle has nothing else that tells
        /// its cap once a depth past the radius has taken its centre across
        /// the line (mitcad#3971); None takes the cap from the geometry as
        /// above. Not used without `inside`.
        left: Option<bool>,
    },
    /// The gap between two circles or arcs (meant for concentric ones): the
    /// difference of their radii, on the side `b` is when the dimension is
    /// added (mitcad#445).
    RadiusGap {
        a: EntityId,
        b: EntityId,
        value: f64,
    },
    /// The gap between two circles or arcs at their nearest sides
    /// (mitcad#1540): for circles outside each other `|c_b - c_a| - r_a -
    /// r_b`; with `inside`, one within the other, the larger radius (when
    /// the dimension is added) minus the smaller one minus `|c_b - c_a|`.
    /// Not inside, `far_a` and `far_b` (mitcad#2451) measure from that
    /// circle's far side instead, its radius added: both far, the outer
    /// tangents `|c_b - c_a| + r_a + r_b`.
    TangentCircleDistance {
        a: EntityId,
        b: EntityId,
        value: f64,
        inside: bool,
        far_a: bool,
        far_b: bool,
    },
    /// The gap between a circle or arc and a point at the circle's nearest
    /// side (mitcad#1540): `|p - c| - r` for a point outside it; with
    /// `inside`, `r - |p - c|`; with `far` (mitcad#2451), from the circle's
    /// far side, `|p - c| + r`.
    TangentPointDistance {
        circle: EntityId,
        point: PointId,
        value: f64,
        inside: bool,
        far: bool,
    },
    /// Horizontal distance between two points: `|b.x - a.x|`, on the side
    /// `b` is when the dimension is added; with `signed` (mitcad#404),
    /// `b.x - a.x` itself, which may be negative.
    HorizontalDistance {
        a: PointId,
        b: PointId,
        value: f64,
        signed: bool,
    },
    /// Vertical distance between two points: as [`Self::HorizontalDistance`]
    /// in y.
    VerticalDistance {
        a: PointId,
        b: PointId,
        value: f64,
        signed: bool,
    },
    /// Length of a line.
    Length {
        line: EntityId,
        value: f64,
    },
    /// Angle between two lines in radians. `supplement` says which angle:
    /// `Some(false)` the one between their directions (start to end),
    /// `Some(true)` its supplement (between `a`'s direction and `b`'s
    /// reversed), `None` the one of the two closest to `value` where the
    /// lines are when the dimension is added.
    Angle {
        a: EntityId,
        b: EntityId,
        value: f64,
        supplement: Option<bool>,
    },
    /// Radius of a circle or arc.
    Radius {
        entity: EntityId,
        value: f64,
    },
    /// Diameter of a circle or arc.
    Diameter {
        entity: EntityId,
        value: f64,
    },
    /// Length of an arc.
    ArcLength {
        arc: EntityId,
        value: f64,
    },
    /// Major radius of an ellipse or elliptical arc.
    MajorRadius {
        ellipse: EntityId,
        value: f64,
    },
    /// Minor radius of an ellipse or elliptical arc.
    MinorRadius {
        ellipse: EntityId,
        value: f64,
    },
    // Copies of sketch patterns: the copy's points follow the original's.
    /// `b` is `a` moved by `by`.
    Translated {
        a: PointId,
        b: PointId,
        by: [f64; 2],
    },
    /// `b` is `a` turned by `angle` (radians, counter-clockwise) about
    /// `center`.
    Rotated {
        center: PointId,
        a: PointId,
        b: PointId,
        angle: f64,
    },
    /// The direction from `b_center` to `b` is the direction from
    /// `a_center` to `a` turned by `angle`: one equation, for a point its
    /// curve already keeps at its distance from the centre (the end of an
    /// arc, the ends of an elliptical arc).
    TurnedDirection {
        a_center: PointId,
        a: PointId,
        b_center: PointId,
        b: PointId,
        angle: f64,
    },
    /// The size the points of a circle or an ellipse leave free: equal
    /// radii of circles, equal minor radii of ellipses and elliptical arcs.
    EqualSize(EntityId, EntityId),
    // Equal spacing (mitcad#221).
    /// Successive intervals between the anchors, in the order given, are
    /// equal: `interval(a[i], a[i+1]) = interval(a[i+1], a[i+2])` measured
    /// by `mode` (signed for the directional modes, so the order holds),
    /// n - 2 equations for n anchors. Their common size stays free; a
    /// [`Constraint::Spacing`] drives it. Nothing else of the anchors is
    /// constrained (no alignment).
    EqualSpacing {
        anchors: Vec<Anchor>,
        mode: SpacingMode,
    },
    /// The interval from `a` to `b` measured by `mode`: the common spacing
    /// of an equal spacing whose first two anchors they are. Directional
    /// modes measure it the way the anchors are apart when it is added.
    Spacing {
        a: Anchor,
        b: Anchor,
        mode: SpacingMode,
        value: f64,
    },
    // Tangency at a chosen end (mitcad#783).
    /// [`Constraint::Tangent`] at the end of each curve that is at `at` (by
    /// coincidence, else the nearest end), so that a curve can be tangent at
    /// both ends to different curves, or to the same curve at both ends.
    /// Lines, circles and arcs touch there when the curves share the point.
    /// `a` and `b` may be the same open spline whose two ends are at `at`:
    /// the spline is then smooth (G1) where it closes.
    TangentAt {
        a: EntityId,
        b: EntityId,
        at: PointId,
    },
    /// [`Constraint::Smooth`] at the end of each curve that is at `at`, as
    /// [`Constraint::TangentAt`].
    SmoothAt {
        a: EntityId,
        b: EntityId,
        at: PointId,
    },
    // Points on offsets of curves (mitcad#2278).
    /// The point on the offset of `curve` by `left` along its left normal
    /// (the left of the curve's own direction; a negative `left` is the
    /// right): `p = S(t) + left n(t)`, `S` the curve, `n` its unit left
    /// normal, at the parameter `at` gives. The parameter is the curve's
    /// own: 0 to 1 from the start to the end of a line, the angle (from the
    /// x axis) on a circle or an arc, the ellipse parameter on an ellipse
    /// or an elliptical arc, the spline parameter on a spline. Past a
    /// spline's end (an [`OffsetAt::Along`] range that reaches beyond it)
    /// the spline runs on straight along its end tangent, `S(end) + (t -
    /// end) S'(end)`, as a sharp offset's corner does (mitcad#5533). The
    /// offset itself is not an entity: what a sketch computes from the solved
    /// curve after the solve (an offset of a spline) stays exactly where
    /// the point is.
    PointOnOffset {
        point: PointId,
        curve: EntityId,
        left: f64,
        at: OffsetAt,
    },
    /// The point on the round corner of an offset (mitcad#2278): at the
    /// distance `|a_left|` from `corner` (the point where curves `a` and
    /// `b` meet), in a direction between the offset directions of `a` at
    /// `a_at` (`a_left` times its left normal) and of `b` at `b_at`, which
    /// should be less than a half turn apart: `p = corner + |a_left|
    /// unit((1 - s) a_left n_a + s b_left n_b)` with an unknown `s` kept
    /// between 0 and 1 (starting at `s`). `a_at` and `b_at` are not
    /// [`OffsetAt::Along`].
    PointOnOffsetCorner {
        point: PointId,
        corner: PointId,
        a: EntityId,
        a_at: OffsetAt,
        a_left: f64,
        b: EntityId,
        b_at: OffsetAt,
        b_left: f64,
        s: f64,
    },
    // Radial rows of sketch circular patterns (mitcad#2693).
    /// `b` is `a` turned by `angle` (radians, counter-clockwise) about
    /// `center` and moved `distance` outward along the direction from
    /// `center` to the middle of `middle` (the mean of its points), turned
    /// by `angle` too: `b = c + R (a - c) + distance R unit(mean(middle) -
    /// c)`. The direction follows the points and the centre, so a row of
    /// copies stays on the line from the centre through them. `middle` is
    /// not empty.
    MovedOut {
        center: PointId,
        a: PointId,
        b: PointId,
        angle: f64,
        distance: f64,
        middle: Vec<PointId>,
    },
    /// The vector from `b0` to `b` is the vector from `a0` to `a` turned by
    /// `angle`: `b - b0 = R (a - a0)`, so that `b` keeps its place next to
    /// `b0` as `a` next to `a0` (the other points of a copy whose first
    /// point [`Constraint::MovedOut`] places).
    TurnedVector {
        a0: PointId,
        a: PointId,
        b0: PointId,
        b: PointId,
        angle: f64,
    },
    // Arc sweeps (mitcad#3389).
    /// An arc's sweep: the angle from its start to its end,
    /// counter-clockwise, in `(0, 2 pi)`.
    ArcSweep {
        arc: EntityId,
        value: f64,
    },
    // Symmetry about a point (mitcad#3394).
    /// Two lines, two circles or two arcs a half turn apart about `center`:
    /// each defining point of `b` is the half-turn image of the matching
    /// one of `a` (`q = 2 center - p`), so that `center` is the middle of
    /// each pair. A line's ends pair as they are nearest when the
    /// constraint is added; an arc's start pairs with the other's start (a
    /// half turn keeps the direction of an arc). Without `radii` (as
    /// [`Constraint::SymmetricCentres`]) the radii of circles and arcs are
    /// left to other constraints: the centres are a half turn apart and
    /// each end of an arc lies in the turned direction of the other's. A
    /// direction is held by the wrapped oriented angle (mitcad#3455), which
    /// is not zero at the opposite direction: a large drag does not flip
    /// an arc's end to the far side of its circle. Two points a half turn
    /// apart are [`Constraint::Rotated`] by pi.
    SymmetricAbout {
        a: EntityId,
        b: EntityId,
        center: PointId,
        radii: bool,
    },
    // Tangent handles of fitted splines (mitcad#3619). Each needs the
    // handle's tangent free
    // ([`crate::System::add_fitted_spline_with_handles`]).
    /// The handle level: its tip at its fit point's height.
    HandleHorizontal(Handle),
    /// The handle plumb.
    HandleVertical(Handle),
    /// The handle along a line or another handle (either way).
    HandleParallel(Handle, HandleDir),
    /// The handle at right angles to a line or another handle.
    HandlePerpendicular(Handle, HandleDir),
    /// A handle as long (fit point to tip) as a line or another handle
    /// (a line since mitcad#6707).
    HandleEqual(Handle, HandleDir),
    /// The point at the handle's tip (mitcad#6707): two equations, for a
    /// point that stands in for the tip in constraints on points, and with
    /// the fit point in a line that stands in for the handle.
    HandleTip(Handle, PointId),
    /// The length of a handle from its fit point to its tip.
    HandleLength {
        handle: Handle,
        value: f64,
    },
    /// The angle from a handle (fit point to tip) to a line (start to end,
    /// reversed with `reverse`) or another handle, 0 to pi, on the side
    /// it is when the dimension is added.
    HandleAngle {
        handle: Handle,
        to: HandleDir,
        value: f64,
        reverse: bool,
    },
    // Guided copies and size increments of sketch rectangular patterns
    // (mitcad#3525).
    /// `b` is `a` moved by `by` and then any distance along `direction`
    /// (a unit vector): `(b - a - by) x direction = 0`, one equation, so
    /// that another constraint (the point on a guide curve) sets how far.
    Slid {
        a: PointId,
        b: PointId,
        by: [f64; 2],
        direction: [f64; 2],
    },
    /// The radius of circle `b` is that of circle `a` plus `by` (signed):
    /// `r_b - r_a - by = 0`.
    RadiusStep {
        a: EntityId,
        b: EntityId,
        by: f64,
    },
    // Circles tangent to offsets of curves (mitcad#3847).
    /// The circle or arc `circle` tangent to the offset of `curve` by
    /// `left` (as [`Constraint::PointOnOffset`]'s): its centre on the
    /// offset of `curve` by `left + side r`, `r` its radius and `side` 1 or
    /// -1 (the side of the offset the circle is on, along the curve's left
    /// normal), so that it touches the offset where its normal is the
    /// curve's: `c = S(t) + (left + side r) n(t)`, at the parameter `at`
    /// gives (the contact's).
    TangentToOffset {
        circle: EntityId,
        curve: EntityId,
        left: f64,
        side: f64,
        at: OffsetAt,
    },
    // Perpendicular to the offset of a curve (mitcad#3902).
    /// The line `line` at right angles to the offset of `curve` by `left`
    /// (as [`Constraint::PointOnOffset`] takes it, the offset itself not an
    /// entity) where they meet: along the curve's normal at the place `at`
    /// gives, the offset point there on the line. Where a
    /// [`Constraint::PointOnOffset`] of the same curve and side holds a
    /// point of the line (its end, or a point on it), the contact is that
    /// point's: only the direction is added. Else the contact is free
    /// along the curve as `at` says ([`OffsetAt::Along`] starting where the
    /// offset is most nearly at right angles to the line and on it).
    OffsetPerpendicular {
        line: EntityId,
        curve: EntityId,
        left: f64,
        at: OffsetAt,
    },
}

// Tangent handles of fitted splines (mitcad#3619).
/// A tangent handle of a fitted spline: the tip before (`after` false) or
/// after its fit point number `fit` (in the order the fit points were
/// given), a third of the stretch's parameter span along the derivative
/// `C'(t)` there, as a Bezier control point of a cubic stretch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handle {
    pub spline: EntityId,
    pub fit: usize,
    pub after: bool,
}

/// The direction a handle relation refers to: a line's (start to end) or
/// another handle's (fit point to tip).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandleDir {
    Line(EntityId),
    Handle(Handle),
}

// Points on offsets of curves (mitcad#2278).
/// Where on its curve a [`Constraint::PointOnOffset`] holds its point, by
/// the curve's parameter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OffsetAt {
    /// Free, starting at `t`: kept between the ends of `range` (lower
    /// first), or all round a closed curve (a circle or an ellipse) with
    /// none.
    Along { t: f64, range: Option<(f64, f64)> },
    /// At the parameter `t`.
    At(f64),
    /// At the curve's start: its start point's parameter (a line's 0, an
    /// arc's or an elliptical arc's start point, a spline's first).
    Start,
    /// At the curve's end, as [`OffsetAt::Start`].
    End,
}

impl Constraint {
    /// Target value of a dimension, `None` for geometric constraints.
    pub fn value(&self) -> Option<f64> {
        use Constraint::*;
        match *self {
            Distance { value, .. }
            | PointLineDistance { value, .. }
            | LineDistance { value, .. }
            | TangentDistance { value, .. }
            | RadiusGap { value, .. }
            | TangentCircleDistance { value, .. }
            | TangentPointDistance { value, .. }
            | HorizontalDistance { value, .. }
            | VerticalDistance { value, .. }
            | Length { value, .. }
            | Angle { value, .. }
            | Radius { value, .. }
            | Diameter { value, .. }
            | ArcLength { value, .. }
            | MajorRadius { value, .. }
            | MinorRadius { value, .. }
            | ArcSweep { value, .. }
            | HandleLength { value, .. }
            | HandleAngle { value, .. }
            | Spacing { value, .. } => Some(value),
            _ => None,
        }
    }

    pub fn is_dimension(&self) -> bool {
        self.value().is_some()
    }

    pub(crate) fn set_value(&mut self, v: f64) {
        use Constraint::*;
        match self {
            Distance { value, .. }
            | PointLineDistance { value, .. }
            | LineDistance { value, .. }
            | TangentDistance { value, .. }
            | RadiusGap { value, .. }
            | TangentCircleDistance { value, .. }
            | TangentPointDistance { value, .. }
            | HorizontalDistance { value, .. }
            | VerticalDistance { value, .. }
            | Length { value, .. }
            | Angle { value, .. }
            | Radius { value, .. }
            | Diameter { value, .. }
            | ArcLength { value, .. }
            | MajorRadius { value, .. }
            | MinorRadius { value, .. }
            | ArcSweep { value, .. }
            | HandleLength { value, .. }
            | HandleAngle { value, .. }
            | Spacing { value, .. } => *value = v,
            _ => {}
        }
    }

    /// True for dimensions measured as an angle (radians).
    pub(crate) fn is_angular(&self) -> bool {
        matches!(
            self,
            Constraint::Angle { .. } | Constraint::ArcSweep { .. } | Constraint::HandleAngle { .. }
        )
    }
}

/// Errors of the editing operations.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    UnknownPoint(PointId),
    UnknownEntity(EntityId),
    UnknownConstraint(ConstraintId),
    /// The entity has the wrong kind for this use.
    WrongEntityKind {
        entity: EntityId,
        expected: &'static str,
    },
    /// A value or definition is out of range (negative length, too few
    /// control points, ...).
    InvalidValue(&'static str),
    /// The constraint is not a dimension.
    NotADimension(ConstraintId),
    /// The combination is not supported.
    Unsupported(&'static str),
    /// The point or entity is still used by an entity or constraint.
    InUse,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::UnknownPoint(p) => write!(f, "unknown point {}", p.0),
            Error::UnknownEntity(e) => write!(f, "unknown entity {}", e.0),
            Error::UnknownConstraint(c) => write!(f, "unknown constraint {}", c.0),
            Error::WrongEntityKind { entity, expected } => {
                write!(f, "entity {} is not {expected}", entity.0)
            }
            Error::InvalidValue(what) => write!(f, "invalid value: {what}"),
            Error::NotADimension(c) => write!(f, "constraint {} is not a dimension", c.0),
            Error::Unsupported(what) => write!(f, "unsupported: {what}"),
            Error::InUse => write!(f, "still in use"),
        }
    }
}

impl std::error::Error for Error {}

/// Options of [`crate::System::solve`] and [`crate::System::drag`].
#[derive(Clone, Debug)]
pub struct SolveOptions {
    /// Convergence tolerance relative to the sketch size: every residual
    /// (in millimetres, angles scaled by the sketch size) must be below
    /// `tolerance * size`.
    pub tolerance: f64,
    /// Iteration limit of one Newton/Levenberg-Marquardt run.
    pub max_iterations: usize,
    /// Apply large dimension changes in steps (continuation), which keeps the
    /// geometry on the branch it started on.
    pub continuation: bool,
}

impl Default for SolveOptions {
    fn default() -> Self {
        SolveOptions {
            tolerance: 1e-9,
            max_iterations: 100,
            continuation: true,
        }
    }
}

/// Outcome of a solve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SolveStatus {
    /// All constraints hold within the tolerance.
    Converged,
    /// Some constraints contradict each other; see [`SolveResult::conflicts`].
    /// The geometry of the affected parts is left where it was.
    Conflicting,
    /// No solution was found from the current geometry, although no
    /// contradiction was detected where the iterations ended. (A distance
    /// larger than the geometry allows is usually told as `Conflicting`:
    /// the constraints depend on each other where the solve ends.) The
    /// affected parts are left where they were.
    NotConverged,
}

/// A constraint that depends on others, with the set of constraints involved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dependency {
    /// The constraint that is redundant or over-constrains (the most recently
    /// added one of the set).
    pub constraint: ConstraintId,
    /// All constraints of the dependent set, `constraint` included, ascending.
    pub involved: Vec<ConstraintId>,
}

/// Result of [`crate::System::solve`] or [`crate::System::drag`].
#[derive(Clone, Debug, PartialEq)]
pub struct SolveResult {
    pub status: SolveStatus,
    /// Iterations of the longest run (over independent parts and steps).
    pub iterations: usize,
    /// Largest remaining residual in millimetres.
    pub residual: f64,
    /// Contradicting constraint sets when the status is `Conflicting`.
    pub conflicts: Vec<Dependency>,
    /// Lines that collapsed to a point or circles and arcs whose radius
    /// became zero (a warning; the constraints hold).
    pub degenerate: Vec<EntityId>,
}

impl SolveResult {
    pub fn is_ok(&self) -> bool {
        self.status == SolveStatus::Converged
    }

    /// All constraints of all conflicting sets, ascending.
    pub fn conflicting(&self) -> Vec<ConstraintId> {
        let mut v: Vec<ConstraintId> = self
            .conflicts
            .iter()
            .flat_map(|d| d.involved.iter().copied())
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }
}

/// A soft goal for [`crate::System::drag`]: pulled toward its target as far as
/// the constraints allow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DragGoal {
    Point {
        point: PointId,
        target: [f64; 2],
    },
    /// Radius of a circle (arcs: drag an end point instead), or the minor
    /// radius of an ellipse or an elliptical arc (mitcad#3899), whose ends
    /// then keep their ellipse parameters as far as the constraints allow.
    Radius {
        entity: EntityId,
        target: f64,
    },
}

/// Degrees of freedom and constraint status of the sketch.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Analysis {
    /// Remaining degrees of freedom (0: fully constrained).
    pub dof: usize,
    /// Points whose position is fully determined, ascending.
    pub fully_constrained_points: Vec<PointId>,
    /// Entities whose points and radii are all determined, ascending.
    pub fully_constrained_entities: Vec<EntityId>,
    /// Constraints that follow from the others (consistent).
    pub redundant: Vec<Dependency>,
    /// Constraints that contradict the others.
    pub conflicts: Vec<Dependency>,
}

impl Analysis {
    pub fn is_point_fully_constrained(&self, p: PointId) -> bool {
        self.fully_constrained_points.binary_search(&p).is_ok()
    }

    pub fn is_entity_fully_constrained(&self, e: EntityId) -> bool {
        self.fully_constrained_entities.binary_search(&e).is_ok()
    }

    /// Ids of the redundant constraints, ascending.
    pub fn redundant_constraints(&self) -> Vec<ConstraintId> {
        let mut v: Vec<ConstraintId> = self.redundant.iter().map(|d| d.constraint).collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// All constraints of all conflicting sets, ascending.
    pub fn conflicting_constraints(&self) -> Vec<ConstraintId> {
        let mut v: Vec<ConstraintId> = self
            .conflicts
            .iter()
            .flat_map(|d| d.involved.iter().copied())
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }
}
