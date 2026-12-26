// SPDX-License-Identifier: MIT
//! Convert to Curve (mitcad#3633, mitcad#4133): one path of joined sketch
//! pieces replaced by one smooth, editable spline that approximates it, or
//! by one spline per stretch between its sharp corners.
//!
//! - **What it takes:** two or more joined pieces, each a line, an arc, an
//!   elliptical arc, an open spline (either kind) or a conic, in any mix
//!   (mitcad#4133; before, curved pieces only as a line and one curve),
//!   forming one open path or one simple closed loop, in any pick order.
//!   The pieces are put in order by how they join (a shared end point, or
//!   two end points held by a point-to-point coincident), whatever order
//!   they were picked in. A fork, pieces that do not join into one path, a
//!   closed loop of fewer than three lines and any other piece (a circle, a
//!   closed spline, a centerline) are refused in words.
//! - **The spline:** a cubic B-spline fitted by [`crate::point_fit`] to
//!   points sampled along every piece and at every joint, so that the
//!   deviation is measured along the whole pieces, not only at their ends;
//!   it is then measured the other way too, from points along the spline to
//!   the path. The fit starts with the fewest control points and adds
//!   knots only where the path is still further away than the tolerance,
//!   up to a budget: Maximum Control Points when given (4 to 60,
//!   mitcad#4133), else three control points more than the pieces need (a
//!   line one, an arc one per quarter turn and one, a spline its own), at
//!   most 60 ([`fit_budget`]), so that the result is smooth instead of
//!   hugging every corner. When no spline within that budget stays within
//!   the tolerance, the path is kept and the refusal says how far off the
//!   closest one is.
//! - **Tolerance:** a length; when left out, 5 % of the median length of
//!   the pieces that have one ([`default_tolerance`]).
//! - **Ends:** an open path's two end points stay (the same point
//!   entities), so curves, constraints and dimensions on them keep holding
//!   the spline's ends. A closed loop becomes a closed spline through one
//!   of its joints, its first and last control point that one point, with
//!   the same tangent there (smooth at the join, still a profile).
//! - **End conditions** (mitcad#4133, open paths): at each end Position
//!   (only the point) or Tangent (the spline leaves or arrives in the end
//!   piece's own direction there, its length free). Tangent by default
//!   where the end piece has a Tangent or Smooth relation there to a curve
//!   outside the path, else Position. Without Keep Originals such a Tangent
//!   relation moves to the spline; with Position there it ties the path to
//!   other geometry and is refused, as is a Smooth relation.
//! - **Keep Sharp Corners** (mitcad#4133, open paths): a join where the
//!   pieces' directions turn by more than the corner angle (30 degrees by
//!   default) is a corner. The path is split there; each stretch of two or
//!   more pieces becomes a spline of its own on the corner points, leaving
//!   and arriving in its end pieces' directions there, and a stretch of one
//!   piece stays as it is. The tolerance is worked out once from all
//!   pieces, the budget per stretch; one stretch that cannot be fitted
//!   keeps the whole path.
//! - **Keep Originals** (mitcad#4133): the pieces stay, as construction
//!   geometry, with their points, constraints and dimensions; the spline is
//!   a one-time fit on the same end points. What blocked only because the
//!   pieces went (other geometry on an inner point, a constraint tying a
//!   piece to other geometry, a driving dimension, a fixed or shared inner
//!   point) no longer does.
//! - **Linked** (mitcad#4153, with Keep Originals): the sketch keeps a
//!   record of the conversion (`curve_fits`, [`crate::curve_fits`]) and
//!   fits the splines again from their original pieces after every solve.
//! - **Refused before anything changes:** a projected, fixed, offset,
//!   patterned or block piece, a text along a piece, an equation curve, a
//!   conic whose Rho follows a parameter, a mix of construction and
//!   ordinary pieces; without Keep Originals also a fixed, projected or
//!   shared point that would go, another curve using a joint or another
//!   point of the path, a constraint that ties the path to geometry
//!   outside it and a driving dimension on it. Constraints among the
//!   path's own pieces (horizontal, parallel, equal, tangent between two
//!   pieces, ...) and driven dimensions among them go with the pieces: they
//!   held the shape that is replaced. Later features that use the path are
//!   checked by the model api (`sketch_convert_curve.rs`).

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::FRAC_PI_2;

use serde::{Deserialize, Serialize};

use super::curve_fits::{FitResult, FitSettings, FitSource, FitState, SketchCurveFit};
use super::edit::SketchEdit;
use super::geometry::{Curve2, P2, dist};
use super::modify::Item;
use super::point_fit::{self, EndTangents, Ends, MAX_CONTROL};
use super::{ConstraintKind, ConstraintUid, EntityKind, Ref};
use crate::ids::EntityUid;

/// The default tolerance as a share of the median piece length.
pub const DEFAULT_TOLERANCE_SHARE: f64 = 0.05;

/// The fewest control points Maximum Control Points may ask for
/// (mitcad#4133); the most is [`MAX_CONTROL`].
pub const MIN_CONTROL_POINTS: usize = 4;

/// The corner angle of Keep Sharp Corners when none is given, in degrees
/// (mitcad#4133).
pub const DEFAULT_CORNER_ANGLE: f64 = 30.0;

/// How much more than the corner angle a join must turn to be a corner,
/// in radians: a turn of exactly the angle is no corner.
const CORNER_SLACK: f64 = 1e-9;

/// Points sampled along each piece for the fit (its start included, its
/// end the next piece's start).
const SAMPLES_PER_PIECE: usize = 24;

/// Points along the fitted spline per piece at which its distance from the
/// path is measured.
const CHECK_SAMPLES_PER_PIECE: usize = 48;

/// How a spline made by Convert to Curve ends at one of the path's ends
/// (mitcad#4133).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndCondition {
    /// On the end point only.
    #[default]
    Position,
    /// On the end point, in the end piece's own direction there.
    Tangent,
}

impl EndCondition {
    /// From its name in the command: `position` or `tangent`.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "position" => Some(Self::Position),
            "tangent" => Some(Self::Tangent),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Position => "position",
            Self::Tangent => "tangent",
        }
    }
}

/// What Convert to Curve is asked for beyond the path (mitcad#4133); the
/// default is the conversion of mitcad#3633.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConvertOptions {
    /// How far the spline may be from the path (mm); None: the default
    /// ([`default_tolerance`]).
    pub tolerance: Option<f64>,
    /// The pieces stay, as construction geometry.
    pub keep_originals: bool,
    /// The most control points a spline may have (4 to 60); None: the
    /// pieces' need plus three ([`fit_budget`]).
    pub max_control_points: Option<usize>,
    /// Joins turning by more than `corner_angle` stay sharp.
    pub keep_corners: bool,
    /// The corner angle in degrees (0 to 180); None:
    /// [`DEFAULT_CORNER_ANGLE`].
    pub corner_angle: Option<f64>,
    /// End conditions asked for at the path's end points; an end not named
    /// takes its default (see the module documentation).
    pub endpoint_conditions: Vec<(EntityUid, EndCondition)>,
    /// The splines follow their original pieces (mitcad#4153): the sketch
    /// keeps a record of the conversion; needs `keep_originals`.
    pub linked: bool,
}

impl ConvertOptions {
    /// The options a plain conversion with `tolerance` has.
    pub fn with_tolerance(tolerance: Option<f64>) -> Self {
        Self {
            tolerance,
            ..Self::default()
        }
    }

    /// Refuses values out of range before anything is looked at.
    pub fn check(&self) -> Result<(), String> {
        if let Some(t) = self.tolerance
            && !(t.is_finite() && t > 0.0)
        {
            return Err(crate::said(
                "the tolerance must be greater than zero",
                format!("tolerance {t}"),
            ));
        }
        if let Some(n) = self.max_control_points
            && !(MIN_CONTROL_POINTS..=MAX_CONTROL).contains(&n)
        {
            return Err(crate::said(
                "Maximum Control Points must be a whole number from 4 to 60",
                format!("max_control_points {n}"),
            ));
        }
        if let Some(a) = self.corner_angle
            && !(a.is_finite() && (0.0..=180.0).contains(&a))
        {
            return Err(crate::said(
                "the corner angle must be from 0 to 180 degrees",
                format!("corner_angle {a}"),
            ));
        }
        if self.linked && !self.keep_originals {
            return Err(crate::said(
                "Linked needs Keep Originals: a linked spline follows the original pieces, \
                 which must stay",
                "linked without keep_originals".to_owned(),
            ));
        }
        Ok(())
    }

    fn corner_radians(&self) -> f64 {
        self.corner_angle
            .unwrap_or(DEFAULT_CORNER_ANGLE)
            .to_radians()
    }
}

/// A run of the path's pieces between two sharp corners, or the whole
/// path (mitcad#4133).
#[derive(Debug, Clone, PartialEq)]
pub struct Stretch {
    /// Its first piece, an index into [`CurveChain::pieces`].
    pub first: usize,
    /// How many pieces it has.
    pub count: usize,
    /// The point it starts at (kept).
    pub start: EntityUid,
    /// The point it ends at (kept); `start` for a closed loop.
    pub end: EntityUid,
}

impl Stretch {
    /// Whether it becomes a spline: two pieces or more.
    pub fn converted(&self) -> bool {
        self.count >= 2
    }

    fn range(&self) -> std::ops::Range<usize> {
        self.first..self.first + self.count
    }
}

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
    /// The pieces' points that go with them (none with Keep Originals).
    pub removed_points: Vec<EntityUid>,
    /// The constraints and driven dimensions among the pieces that go with
    /// them (none with Keep Originals).
    pub dropped: Vec<ConstraintUid>,
    /// All pieces are construction geometry: so is the spline.
    pub construction: bool,
    /// The stretches between kept corners, in path order; one for the
    /// whole path without Keep Sharp Corners.
    pub stretches: Vec<Stretch>,
    /// The end conditions at the path's start and end (Position for a
    /// closed loop).
    pub end_conditions: [EndCondition; 2],
    /// Tangent relations between an end piece and a curve outside the
    /// path that move to the spline: the relation, the piece it names now
    /// and whether it is at the path's end (else its start).
    pub moved: Vec<(ConstraintUid, EntityUid, bool)>,
    /// The pieces stay as construction geometry.
    pub keep_originals: bool,
}

impl CurveChain {
    /// The pieces that become splines, in path order: those of the
    /// stretches of two or more.
    pub fn converted_pieces(&self) -> Vec<EntityUid> {
        self.stretches
            .iter()
            .filter(|s| s.converted())
            .flat_map(|s| self.pieces[s.range()].iter().map(|(c, _)| *c))
            .collect()
    }
}

/// One stretch converted, or a piece left as it was (mitcad#4133).
#[derive(Debug, Clone, PartialEq)]
pub struct ConvertedStretch {
    /// Its pieces in path order.
    pub pieces: Vec<EntityUid>,
    /// Its spline; None for a piece left as it was.
    pub spline: Option<EntityUid>,
    /// The largest distance between its pieces and its spline (mm), both
    /// ways; 0 for a piece left as it was.
    pub deviation: f64,
    /// Its spline's control points; 0 for a piece left as it was.
    pub control_points: usize,
}

/// What [`SketchEdit::convert_to_curve`] made.
#[derive(Debug, Clone, PartialEq)]
pub struct ConvertedCurve {
    /// The new spline (the first one with Keep Sharp Corners).
    pub spline: EntityUid,
    /// Every new spline, in path order.
    pub splines: Vec<EntityUid>,
    /// The pieces they replaced, in path order (kept as construction
    /// geometry with Keep Originals).
    pub replaced: Vec<EntityUid>,
    /// Their points that went.
    pub removed_points: Vec<EntityUid>,
    /// The constraints and driven dimensions among the pieces that went.
    pub dropped: Vec<ConstraintUid>,
    /// The Tangent relations that moved from an end piece to a spline.
    pub moved: Vec<ConstraintUid>,
    pub closed: bool,
    /// The tolerance used (mm): the one given or the default.
    pub tolerance: f64,
    /// The largest distance between the path and a spline (mm), both
    /// ways, over all stretches.
    pub deviation: f64,
    /// The most control points a spline has.
    pub control_points: usize,
    /// Each stretch, in path order.
    pub stretches: Vec<ConvertedStretch>,
    /// The pieces stayed as construction geometry.
    pub kept_originals: bool,
    /// The record of a linked conversion (mitcad#4153).
    pub fit: Option<ConstraintUid>,
}

/// One stretch fitted: the spline's control points (its first and last on
/// the stretch's end points), knots and its largest distance from the
/// pieces, both ways (mitcad#4153: shared by the conversion and the refit
/// of a linked one).
#[derive(Debug, Clone, PartialEq)]
pub struct StretchFit {
    pub control: Vec<P2>,
    pub knots: Vec<f64>,
    pub deviation: f64,
}

impl StretchFit {
    /// The fitted spline.
    pub fn nurbs(&self) -> crate::geometry::Nurbs {
        crate::geometry::Nurbs {
            degree: crate::bspline::DEGREE,
            control: self.control.clone(),
            weights: Vec::new(),
            knots: self.knots.clone(),
        }
    }
}

/// Fits one stretch of pieces `parts` (in path order, `true` when a piece
/// runs against its own direction) from `start` to `end` (the same for a
/// closed loop) within `tolerance`, at most `max_control` control points
/// (None: [`fit_budget`]); with `start_tangent` or `end_tangent` the spline
/// leaves or arrives in its end piece's direction there. Refused in words
/// when no spline within the budget meets the tolerance.
#[allow(clippy::too_many_arguments)]
pub fn fit_stretch(
    parts: &[(Curve2, bool)],
    start: P2,
    end: P2,
    closed: bool,
    start_tangent: bool,
    end_tangent: bool,
    tolerance: f64,
    max_control: Option<usize>,
) -> Result<StretchFit, String> {
    let mut points: Vec<P2> = Vec::new();
    for (curve, reversed) in parts {
        points.extend(samples(curve, *reversed, SAMPLES_PER_PIECE));
    }
    points.push(end);
    // The kept points exactly.
    points[0] = start;
    let (first, first_reversed) = &parts[0];
    let (last, last_reversed) = &parts[parts.len() - 1];
    let tangents = if closed {
        EndTangents::default()
    } else {
        EndTangents {
            start: start_tangent.then(|| leaving(first, *first_reversed)),
            end: end_tangent.then(|| arriving(last, *last_reversed)),
        }
    };
    let curves: Vec<Curve2> = parts.iter().map(|(g, _)| g.clone()).collect();
    let budget = fit_budget(&curves, max_control);
    let ends = if closed { Ends::Closed } else { Ends::Open };
    let fit = point_fit::fit_with(&points, tolerance, budget, ends, tangents).map_err(|e| {
        crate::said(
            "no smooth curve fits the path",
            format!("the fit of the path failed: {e}"),
        )
    })?;
    // The other way: points along the spline, each to the nearest piece.
    let nurbs = fit.nurbs();
    let checks = CHECK_SAMPLES_PER_PIECE * parts.len();
    let back = (0..=checks)
        .map(|i| {
            let p = nurbs.point(i as f64 / checks as f64);
            parts
                .iter()
                .map(|(g, _)| g.closest(p).1)
                .fold(f64::INFINITY, f64::min)
        })
        .fold(0.0, f64::max);
    let deviation = fit.deviation.max(back);
    if deviation.is_nan() || deviation > tolerance {
        return Err(match max_control {
            Some(n) => crate::said(
                format!(
                    "the closest smooth curve with at most {n} control points is {} off the \
                     path, more than the tolerance of {}: raise the tolerance or Maximum \
                     Control Points",
                    mm(deviation),
                    mm(tolerance)
                ),
                format!(
                    "the fit with {} control points (at most {n}) is {deviation} mm off, \
                     tolerance {tolerance} mm",
                    fit.control.len()
                ),
            ),
            None => crate::said(
                format!(
                    "the closest smooth curve is {} off the path, more than the tolerance of \
                     {}: raise the tolerance or convert fewer pieces",
                    mm(deviation),
                    mm(tolerance)
                ),
                format!(
                    "the fit with {} control points is {deviation} mm off, tolerance \
                     {tolerance} mm",
                    fit.control.len()
                ),
            ),
        });
    }
    if !fit.within {
        return Err(crate::said(
            "no smooth curve keeps the direction of the path at its ends within the \
             tolerance: set the ends to Position or raise the tolerance",
            format!(
                "the fit with {} control points turns back at an end kept tangent",
                fit.control.len()
            ),
        ));
    }
    Ok(StretchFit {
        control: fit.control,
        knots: fit.knots,
        deviation,
    })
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

/// The most control points the fit of `pieces` may use: `max_control`
/// when given (Maximum Control Points, mitcad#4133), else three more than
/// the pieces need, at most [`MAX_CONTROL`].
pub fn fit_budget(pieces: &[Curve2], max_control: Option<usize>) -> usize {
    match max_control {
        Some(n) => n,
        None => (pieces.iter().map(budget).sum::<usize>() + 3).min(MAX_CONTROL),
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

/// The unit direction of `curve` along its parameter at its start or end
/// (`at_end`), one-sided; from a short chord where the derivative
/// vanishes (a spline whose end control points coincide).
fn end_direction(curve: &Curve2, at_end: bool) -> P2 {
    let (lo, hi) = curve.domain();
    let t = if at_end { hi } else { lo };
    let [p, d, _] = curve.eval(t);
    let unit = |v: P2| {
        let l = v[0].hypot(v[1]);
        if l > 1e-12 {
            Some([v[0] / l, v[1] / l])
        } else {
            None
        }
    };
    unit(d)
        .or_else(|| {
            let step = 1e-6 * (hi - lo);
            let q = curve.point(if at_end { hi - step } else { lo + step });
            if at_end {
                unit([p[0] - q[0], p[1] - q[1]])
            } else {
                unit([q[0] - p[0], q[1] - p[1]])
            }
        })
        .unwrap_or([0.0, 0.0])
}

/// The direction a piece run along the path (`reversed` against its own)
/// leaves its first point in.
fn leaving(curve: &Curve2, reversed: bool) -> P2 {
    if reversed {
        let d = end_direction(curve, true);
        [-d[0], -d[1]]
    } else {
        end_direction(curve, false)
    }
}

/// The direction a piece run along the path arrives at its last point in.
fn arriving(curve: &Curve2, reversed: bool) -> P2 {
    if reversed {
        let d = end_direction(curve, false);
        [-d[0], -d[1]]
    } else {
        end_direction(curve, true)
    }
}

/// The angle by which the direction `u` turns into `v`, in radians, 0 to
/// pi.
fn turn(u: P2, v: P2) -> f64 {
    (u[0] * v[1] - u[1] * v[0])
        .atan2(u[0] * v[0] + u[1] * v[1])
        .abs()
}

/// The stretches between the joins of `geometry` (the pieces in path
/// order) that turn by more than `angle` radians.
pub fn corner_stretches(geometry: &[(Curve2, bool)], angle: f64) -> Vec<(usize, usize)> {
    let mut stretches = Vec::new();
    let mut first = 0;
    for i in 0..geometry.len().saturating_sub(1) {
        let (a, ra) = &geometry[i];
        let (b, rb) = &geometry[i + 1];
        if turn(arriving(a, *ra), leaving(b, *rb)) > angle + CORNER_SLACK {
            stretches.push((first, i + 1 - first));
            first = i + 1;
        }
    }
    stretches.push((first, geometry.len() - first));
    stretches
}

impl SketchEdit<'_> {
    /// The path the curves `curves` make for Convert to Curve
    /// (mitcad#3633), checked: see the module documentation. Changes
    /// nothing.
    pub fn curve_chain(&self, curves: &[EntityUid]) -> Result<CurveChain, String> {
        self.curve_chain_with(curves, &ConvertOptions::default())
    }

    /// [`SketchEdit::curve_chain`] with the options of mitcad#4133 (Keep
    /// Originals, Keep Sharp Corners, end conditions). Changes nothing.
    pub fn curve_chain_with(
        &self,
        curves: &[EntityUid],
        options: &ConvertOptions,
    ) -> Result<CurveChain, String> {
        options.check()?;
        let keep = options.keep_originals;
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
        let mut curved = 0;
        for &c in &pieces {
            let e = self.curve(c)?;
            match &e.kind {
                EntityKind::Line {
                    centerline: false, ..
                } => {}
                EntityKind::Arc { .. }
                | EntityKind::EllipticalArc { .. }
                | EntityKind::Spline { .. }
                | EntityKind::FittedSpline { closed: false, .. }
                | EntityKind::Conic { .. } => curved += 1,
                _ => {
                    return Err(crate::said(
                        "Convert to Curve takes joined lines, arcs, elliptical arcs, open \
                         splines and conics",
                        format!("Convert to Curve does not take {}", Ref::Curve(c)),
                    ));
                }
            }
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
        if closed && curved == 0 && pieces.len() < 3 {
            return Err(crate::said(
                "a closed path of lines converts only when it is three lines or more",
                format!("{} are two lines on top of each other", named()),
            ));
        }
        if closed && options.keep_corners {
            return Err(crate::said(
                "Keep Sharp Corners takes an open path: turn it off to convert a closed loop",
                format!("{} close on themselves", named()),
            ));
        }
        if closed && !options.endpoint_conditions.is_empty() {
            return Err(crate::said(
                "a closed loop has no ends to give end conditions to",
                format!("{} close on themselves", named()),
            ));
        }

        // The points of the pieces.
        let piece_set: BTreeSet<EntityUid> = pieces.iter().copied().collect();
        let mut points: BTreeSet<EntityUid> = BTreeSet::new();
        for &c in &pieces {
            points.extend(self.curve(c)?.kind.points());
        }
        // A point is attached outside the path when another curve uses
        // it, or a constraint or dimension names it with something that is
        // not a piece or a point of the path.
        let outside_users = |p: EntityUid, inside: &BTreeSet<EntityUid>| -> bool {
            self.def
                .entities
                .iter()
                .any(|e| !inside.contains(&e.id) && e.kind.points().contains(&p))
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
                        outside_users(p, &piece_set) || named_outside(p)
                    })
                })
                .collect();
            // With Keep Originals the pieces keep what holds them: the
            // loop's spline starts at the first held joint.
            if attached.len() > 1 && !keep {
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

        // The stretches between kept corners.
        let stretch = |first: usize, count: usize| -> Stretch {
            let s = oriented(order[first]).0;
            let e = if closed {
                s
            } else {
                oriented(order[first + count - 1]).1
            };
            Stretch {
                first,
                count,
                start: s,
                end: e,
            }
        };
        let stretches: Vec<Stretch> = if options.keep_corners {
            let solved = self.solved()?;
            let mut geometry = Vec::with_capacity(order.len());
            for (c, reversed) in &order {
                let curve = solved
                    .curves
                    .get(c)
                    .ok_or_else(|| format!("curve {} has no solved geometry", Ref::Curve(*c)))?;
                geometry.push((curve.clone(), *reversed));
            }
            corner_stretches(&geometry, options.corner_radians())
                .into_iter()
                .map(|(f, n)| stretch(f, n))
                .collect()
        } else {
            vec![stretch(0, order.len())]
        };
        if !stretches.iter().any(Stretch::converted) {
            return Err(crate::said(
                "every join of the path is a sharp corner: there is no stretch of two or more \
                 pieces to convert",
                format!(
                    "{} turn by more than the corner angle at every join",
                    named()
                ),
            ));
        }
        // What becomes splines, and the points that stay: every stretch's
        // ends and the points of the pieces left as they are.
        let converted: BTreeSet<EntityUid> = stretches
            .iter()
            .filter(|s| s.converted())
            .flat_map(|s| order[s.range()].iter().map(|(c, _)| *c))
            .collect();
        let mut kept_points: BTreeSet<EntityUid> =
            stretches.iter().flat_map(|s| [s.start, s.end]).collect();
        for c in piece_set.difference(&converted) {
            kept_points.extend(self.curve(*c)?.kind.points());
        }
        let mut converted_points: BTreeSet<EntityUid> = BTreeSet::new();
        for c in &converted {
            converted_points.extend(self.curve(*c)?.kind.points());
        }
        let removed: BTreeSet<EntityUid> = if keep {
            BTreeSet::new()
        } else {
            converted_points
                .iter()
                .copied()
                .filter(|p| !kept_points.contains(p))
                .collect()
        };

        // The end conditions asked for: at the path's ends, once each.
        let mut asked: [Option<EndCondition>; 2] = [None, None];
        for (p, condition) in &options.endpoint_conditions {
            let side = if *p == start {
                0
            } else if *p == end {
                1
            } else {
                return Err(crate::said(
                    "an end condition is given for a point that is not an end of the path",
                    format!("{} is not an end of {}", Ref::Point(*p), named()),
                ));
            };
            if asked[side].is_some() {
                return Err(crate::said(
                    "an end of the path is given two end conditions",
                    format!("{} has more than one end condition", Ref::Point(*p)),
                ));
            }
            asked[side] = Some(*condition);
        }
        // The relations at each end between its end piece, when it becomes
        // a spline, and a curve outside the path.
        let end_piece = |side: usize| -> Option<EntityUid> {
            let (c, _) = if side == 0 {
                order[0]
            } else {
                order[order.len() - 1]
            };
            (!closed && converted.contains(&c)).then_some(c)
        };
        let point_place = |p: EntityUid| places.find(p);
        let end_relation = |side: usize, kind: &ConstraintKind| -> Option<EntityUid> {
            let piece = end_piece(side)?;
            let end_point = if side == 0 { start } else { end };
            let (a, b, at) = match kind {
                ConstraintKind::Tangent { a, b, at } | ConstraintKind::Smooth { a, b, at } => {
                    (*a, *b, *at)
                }
                _ => return None,
            };
            let other = if a == piece {
                b
            } else if b == piece {
                a
            } else {
                return None;
            };
            if piece_set.contains(&other) {
                return None;
            }
            let there = match at {
                Some(p) => p == end_point || point_place(p) == point_place(end_point),
                None => self
                    .def
                    .entity(other)
                    .is_some_and(|e| e.kind.points().contains(&end_point)),
            };
            there.then_some(piece)
        };
        let end_conditions: [EndCondition; 2] = std::array::from_fn(|side| {
            asked[side].unwrap_or_else(|| {
                let related = self
                    .def
                    .constraints
                    .iter()
                    .any(|k| end_relation(side, &k.kind).is_some());
                if related {
                    EndCondition::Tangent
                } else {
                    EndCondition::Position
                }
            })
        });

        // Without Keep Originals, the points that go are the path's own.
        for &p in &removed {
            let Some(e) = self.def.entity(p) else {
                continue;
            };
            if outside_users(p, &piece_set) {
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

        // Constraints and dimensions on the pieces that go.
        let mut dropped = Vec::new();
        let mut moved = Vec::new();
        if !keep {
            let gone = |r: &Ref| converted.contains(&r.uid()) || removed.contains(&r.uid());
            // What stays of the path: the kept points, and the pieces left
            // as they are between corners.
            let stays = |r: &Ref| match r {
                Ref::Point(p) => kept_points.contains(p),
                _ => piece_set.contains(&r.uid()) && !converted.contains(&r.uid()),
            };
            for k in &self.def.constraints {
                let refs = k.kind.refs();
                if !refs.iter().any(gone) {
                    continue;
                }
                if refs.iter().all(|r| gone(r) || stays(r)) {
                    dropped.push(k.id);
                    continue;
                }
                // A Tangent relation at an end kept Tangent moves to the
                // spline there.
                let at_end = (0..2).find(|side| {
                    end_relation(*side, &k.kind).is_some()
                        && end_conditions[*side] == EndCondition::Tangent
                        && matches!(k.kind, ConstraintKind::Tangent { .. })
                });
                if let Some(side) = at_end
                    && let Some(piece) = end_relation(side, &k.kind)
                {
                    moved.push((k.id, piece, side == 1));
                    continue;
                }
                // Whole messages, the constraint's kind no value
                // (mitcad#5071): a Tangent relation at an end of the path
                // (its end not kept Tangent) has its own; the id in the
                // detail.
                let tangent_end = matches!(k.kind, ConstraintKind::Tangent { .. })
                    && (0..2).any(|side| end_relation(side, &k.kind).is_some());
                return Err(if tangent_end {
                    crate::said(
                        "a Tangent constraint at an end of the path ties it to other geometry: \
                         make that end Tangent or delete the constraint, then convert",
                        format!("{} at an end ties {} to geometry outside it", k.id, named()),
                    )
                } else {
                    crate::said(
                        "a constraint ties the path to other geometry: delete it first, then \
                         convert",
                        format!("{} ties {} to geometry outside it", k.id, named()),
                    )
                });
            }
            for d in &self.def.dimensions {
                let refs = d.kind.refs();
                if !refs.iter().any(gone) {
                    continue;
                }
                if d.value.is_none() && refs.iter().all(|r| gone(r) || stays(r)) {
                    dropped.push(d.id);
                    continue;
                }
                return Err(crate::said(
                    "a dimension holds the path: delete it first, then convert",
                    format!("dimension {} holds {}", d.id, named()),
                ));
            }
        }
        Ok(CurveChain {
            pieces: order,
            closed,
            start,
            end,
            removed_points: removed.into_iter().collect(),
            dropped,
            construction,
            stretches,
            end_conditions,
            moved,
            keep_originals: keep,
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
            if self.fit_of_entity(c).is_some() {
                return Err(crate::said(
                    "a piece of the path is a spline that follows its original pieces: unlink it \
                     first (Convert to Unlinked Sketch Geometry)",
                    format!("{named} is a result of a linked Convert to Curve"),
                ));
            }
            // An airfoil follows its values (mitcad#6184).
            self.airfoil_editable(c)?;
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
        self.convert_to_curve_with(curves, &ConvertOptions::with_tolerance(tolerance))
    }

    /// [`SketchEdit::convert_to_curve`] with the options of mitcad#4133:
    /// every stretch is fitted before anything changes; one that misses
    /// the tolerance keeps the whole path.
    pub fn convert_to_curve_with(
        &mut self,
        curves: &[EntityUid],
        options: &ConvertOptions,
    ) -> Result<ConvertedCurve, String> {
        let chain = self.curve_chain_with(curves, options)?;
        let solved = self.solved()?;
        let mut geometry: Vec<(Curve2, bool)> = Vec::with_capacity(chain.pieces.len());
        for (c, reversed) in &chain.pieces {
            let curve = solved
                .curves
                .get(c)
                .ok_or_else(|| format!("curve {} has no solved geometry", Ref::Curve(*c)))?;
            geometry.push((curve.clone(), *reversed));
        }
        // The tolerance from all pieces, also those left as they are.
        let lengths: Vec<f64> = geometry.iter().map(|(g, _)| curve_length(g)).collect();
        let tolerance = match options.tolerance {
            Some(t) => t,
            None => default_tolerance(&lengths).ok_or_else(|| {
                crate::said(
                    "the pieces of the path have no length",
                    "every piece of the path has zero length".to_owned(),
                )
            })?,
        };
        let position = |p: EntityUid| -> Result<P2, String> {
            solved
                .points
                .get(&p)
                .copied()
                .ok_or_else(|| format!("{} has no solved position", Ref::Point(p)))
        };
        let last_stretch = chain.stretches.len() - 1;
        // Every stretch fitted first: all or nothing.
        let mut fits = Vec::new();
        for (k, stretch) in chain.stretches.iter().enumerate() {
            if !stretch.converted() {
                continue;
            }
            // A corner keeps the direction of the stretch's own end piece;
            // an end of the path its end condition.
            let start_tangent = k > 0 || chain.end_conditions[0] == EndCondition::Tangent;
            let end_tangent = k < last_stretch || chain.end_conditions[1] == EndCondition::Tangent;
            let fit = fit_stretch(
                &geometry[stretch.range()],
                position(stretch.start)?,
                position(stretch.end)?,
                chain.closed,
                start_tangent,
                end_tangent,
                tolerance,
                options.max_control_points,
            )?;
            let deviation = fit.deviation;
            fits.push((k, fit, deviation));
        }

        // The splines on the kept points.
        let mut splines: BTreeMap<usize, (EntityUid, f64, usize)> = BTreeMap::new();
        for (k, fit, deviation) in &fits {
            let stretch = &chain.stretches[*k];
            let last = fit.control.len() - 1;
            let mut control = Vec::with_capacity(fit.control.len());
            for (i, c) in fit.control.iter().enumerate() {
                control.push(match i {
                    0 => stretch.start,
                    i if i == last => stretch.end,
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
            splines.insert(*k, (spline, *deviation, control_points));
        }
        let replaced = chain.converted_pieces();
        let mut moved = Vec::new();
        if chain.keep_originals {
            // The pieces stay, as construction geometry.
            for c in &replaced {
                if let Some(e) = self.def.entity_mut(*c) {
                    e.construction = true;
                }
            }
        } else {
            // A Tangent relation at an end now holds the spline there.
            for (id, piece, at_end) in &chain.moved {
                let k = if *at_end { last_stretch } else { 0 };
                let Some((spline, _, _)) = splines.get(&k) else {
                    continue;
                };
                if let Some(constraint) = self.def.constraints.iter_mut().find(|c| c.id == *id)
                    && let ConstraintKind::Tangent { a, b, .. } = &mut constraint.kind
                {
                    if *a == *piece {
                        *a = *spline;
                    } else if *b == *piece {
                        *b = *spline;
                    }
                    moved.push(*id);
                }
            }
            // Then the pieces and their other points go (one edit).
            let items: Vec<Item> = replaced
                .iter()
                .map(|c| Item::Entity(Ref::Curve(*c)))
                .collect();
            self.remove(&items)?;
        }
        let stretches: Vec<ConvertedStretch> = chain
            .stretches
            .iter()
            .enumerate()
            .map(|(k, s)| {
                let pieces = chain.pieces[s.range()].iter().map(|(c, _)| *c).collect();
                match splines.get(&k) {
                    Some((spline, deviation, control_points)) => ConvertedStretch {
                        pieces,
                        spline: Some(*spline),
                        deviation: *deviation,
                        control_points: *control_points,
                    },
                    None => ConvertedStretch {
                        pieces,
                        spline: None,
                        deviation: 0.0,
                        control_points: 0,
                    },
                }
            })
            .collect();
        let made: Vec<EntityUid> = splines.values().map(|(s, _, _)| *s).collect();
        // A linked conversion (mitcad#4153): the record the splines are
        // fitted again from after every solve.
        let fit = if options.linked {
            let id = self.constraint_id();
            self.def.curve_fits.push(SketchCurveFit {
                id,
                sources: chain
                    .pieces
                    .iter()
                    .map(|(curve, reversed)| FitSource {
                        curve: *curve,
                        reversed: *reversed,
                    })
                    .collect(),
                closed: chain.closed,
                settings: FitSettings {
                    tolerance: options.tolerance,
                    max_control_points: options.max_control_points,
                    keep_corners: options.keep_corners,
                    corner_angle: options.corner_angle,
                    start: chain.end_conditions[0],
                    end: chain.end_conditions[1],
                },
                results: stretches
                    .iter()
                    .filter_map(|s| {
                        Some(FitResult {
                            spline: s.spline?,
                            pieces: s.pieces.clone(),
                        })
                    })
                    .collect(),
                state: FitState::Current,
                reason: None,
            });
            self.report.constraints.push(id);
            Some(id)
        } else {
            None
        };
        Ok(ConvertedCurve {
            spline: made[0],
            splines: made,
            replaced,
            removed_points: chain.removed_points,
            dropped: chain.dropped,
            moved,
            closed: chain.closed,
            tolerance,
            deviation: splines.values().map(|v| v.1).fold(0.0, f64::max),
            control_points: splines.values().map(|v| v.2).max().unwrap_or(0),
            stretches,
            kept_originals: chain.keep_originals,
            fit,
        })
    }
}
