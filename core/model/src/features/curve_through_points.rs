// SPDX-License-Identifier: MIT
//! Curve Through Points (mitcad#4130, GitHub mitcad/Mitcad#1353): a curve
//! feature through points picked in order, without a sketch: rails for
//! surfaces, routes for pipes and cables. The points (`points`, in their
//! order) are construction points (Point Offset from Plane or Face,
//! Points from Coordinates and the others), sketch points of planar and
//! 3D sketches, vertices of bodies and fixed points: anything a point
//! reference resolves to ([`super::geom_ref::resolve_point`]). The curve
//! is made again from them on every recompute, so it follows them.
//!
//! Two forms:
//!
//! - **Spline** (the default): one smooth open cubic spline through every
//!   point, as a fit point spline of a sketch runs through the same points
//!   (`mitcad_solver::fit_spline_through`). Each end is free (a natural
//!   end, no bending there) or has a condition against a support, a plane
//!   or a face: **Perpendicular** leaves (or reaches) the end along the
//!   support's normal at the point of it nearest to the end, pointing the
//!   way the curve goes on; **Tangent** needs the end point on its support
//!   and leaves along the support, in the direction of the next point
//!   (the one before at the end) laid into the tangent plane there.
//! - **Straight**: a straight segment between each point and the next.
//!   An inner point may have a corner radius: a positive radius puts an
//!   arc tangent to both segments in the corner, shortening them; none or
//!   0 leaves a sharp corner. The ends have no corner.
//!
//! What cannot be made is refused in words, the place marked where it is
//! one: two points one after the other at the same place, a tangent end
//! whose point lies off its support or whose next point lies straight off
//! it along its normal, a corner radius whose arc runs past the end of a
//! segment beside it, two corners whose arcs together need more than the
//! segment between them, and a corner where the path turns straight back.
//!
//! The curve is the feature's [`Extras::curve`], its pieces named
//! `F7:curve1`, `F7:curve2`, ... in order along it (the spline is one
//! piece; the straight form a line per segment and an arc per rounded
//! corner): a path, a rail or a centre line for the features after it,
//! as every curve feature's.

use serde::{Deserialize, Serialize};

use super::geom_ref::{GeomRef, Want};
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, Extras, FeatureInfo, FeatureOutput,
    References,
};
use crate::kernel::{Curve3, Kernel};
use crate::notice::{NoticePlace, said, said_after, said_at};
use crate::parameters::ParamId;
use crate::sweeps::PathCurve;
use mitcad_vec3::{Vec3, add, cross, distance, dot, norm, scale, sub, unit};

/// Points closer than this are at one place, mm.
const SAME_PLACE: f64 = 1e-6;
/// How far a tangent end's point may lie off its support, mm.
const ON_SUPPORT: f64 = 1e-3;
/// A corner that turns less than this (radians) runs straight on: a radius
/// there has no corner to round.
const STRAIGHT_ON: f64 = 1e-9;

/// One point of the curve, in its place in the order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThroughPoint<P = ParamId> {
    /// The point: a construction point, a sketch point, a vertex, a fixed
    /// point.
    pub at: GeomRef,
    /// The Straight form's corner radius at an inner point (mm): none or 0
    /// is a sharp corner.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub radius: Option<P>,
}

/// The two forms of the curve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThroughForm {
    /// One smooth spline through every point.
    #[default]
    Spline,
    /// Straight segments between the points, corners rounded by their
    /// radii.
    Straight,
}

impl ThroughForm {
    fn is_spline(&self) -> bool {
        *self == ThroughForm::Spline
    }
}

/// How a spline's end runs against its support.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThroughEnd {
    /// Along the support's normal at its point nearest to the end.
    Perpendicular,
    /// Along the support, from an end point on it.
    Tangent,
}

/// A spline end's condition and its support; a free end has none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PointsEnd {
    pub condition: ThroughEnd,
    /// A plane (an origin or construction plane, a fixed plane) or a face
    /// of a body.
    pub support: GeomRef,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CurveThroughPointsDef<P = ParamId> {
    /// Spline (default) or Straight.
    #[serde(default, skip_serializing_if = "ThroughForm::is_spline")]
    pub form: ThroughForm,
    /// The points in the order the curve runs through them.
    pub points: Vec<ThroughPoint<P>>,
    /// The spline's first end: free when none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<PointsEnd>,
    /// The spline's last end: free when none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<PointsEnd>,
}

impl<P> CurveThroughPointsDef<P> {
    pub const TYPE: &'static str = "curve_through_points";
    pub const BASE_NAME: &'static str = "CurveThroughPoints";

    /// Converts the corner radii; slots `points.1.radius`, ….
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<CurveThroughPointsDef<Q>, E> {
        let points = self
            .points
            .iter()
            .enumerate()
            .map(|(i, point)| {
                Ok(ThroughPoint {
                    at: point.at.clone(),
                    radius: point
                        .radius
                        .as_ref()
                        .map(|r| f(&format!("points.{i}.radius"), r))
                        .transpose()?,
                })
            })
            .collect::<Result<Vec<_>, E>>()?;
        Ok(CurveThroughPointsDef {
            form: self.form,
            points,
            start: self.start.clone(),
            end: self.end.clone(),
        })
    }
}

/// A corner radius checked: finite and not negative.
fn corner_radius(value: f64, point: usize) -> Result<f64, String> {
    if !value.is_finite() {
        return Err(said(
            "a corner radius must be a finite length",
            format!("the radius at point {point} is {value}"),
        ));
    }
    if value < 0.0 {
        return Err(said(
            "a corner radius cannot be negative: give 0 for a sharp corner",
            format!("the radius at point {point} is {value} mm"),
        ));
    }
    Ok(value)
}

impl FeatureInfo for CurveThroughPointsDef {
    fn references(&self) -> References {
        let mut references = References::default();
        for point in &self.points {
            point.at.add_to(&mut references);
        }
        for end in self.start.iter().chain(&self.end) {
            end.support.add_to(&mut references);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if self.points.len() < 2 {
            return Err(said(
                "pick two points or more for the curve to run through",
                format!(
                    "a curve through points needs two points or more, got {}",
                    self.points.len()
                ),
            ));
        }
        for (i, point) in self.points.iter().enumerate() {
            point
                .at
                .check(ctx, Want::Point)
                .map_err(|e| said_after("", &format!("point {}: ", i + 1), &e))?;
            let inner = i > 0 && i + 1 < self.points.len();
            if point.radius.is_some() && !inner {
                return Err(said(
                    "the first and the last point have no corner: a corner radius belongs to an \
                     inner point",
                    format!("point {} has a radius", i + 1),
                ));
            }
            if point.radius.is_some() && self.form == ThroughForm::Spline {
                return Err(said(
                    "a spline has no corners: corner radii belong to a straight curve",
                    format!("point {} has a radius", i + 1),
                ));
            }
        }
        if self.form == ThroughForm::Straight && (self.start.is_some() || self.end.is_some()) {
            return Err(said(
                "a straight curve's ends follow their segments: end conditions belong to a spline",
                "start or end given with the straight form",
            ));
        }
        for (end, which) in [(&self.start, "start"), (&self.end, "end")] {
            if let Some(end) = end {
                end.support
                    .check(ctx, Want::FaceOrPlane)
                    .map_err(|e| said_after("", &format!("the {which}'s support: "), &e))?;
            }
        }
        Ok(())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        for (i, point) in self.points.iter().enumerate() {
            if let Some(radius) = point.radius {
                corner_radius(value(radius), i + 1)?;
            }
        }
        Ok(())
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        // Not stored: its curve is made again.
        false
    }
}

impl CurveThroughPointsDef {
    /// The points' places, in order; two following each other at one
    /// place refused.
    fn places<K: Kernel>(&self, ctx: &mut EvalContext<'_, K>) -> Result<Vec<Vec3>, String> {
        let mut places: Vec<Vec3> = Vec::with_capacity(self.points.len());
        for (i, point) in self.points.iter().enumerate() {
            let at = ctx
                .point(&point.at)
                .map_err(|e| said_after("", &format!("point {} ({}): ", i + 1, point.at), &e))?;
            if let Some(before) = places.last()
                && distance(*before, at) <= SAME_PLACE
            {
                return Err(said_at(
                    "two points one after the other are at the same place: the curve cannot run \
                     from a point to itself; pick each point once or move one",
                    format!("points {i} and {} are both at {at:?}", i + 1),
                    [NoticePlace::point(at)],
                ));
            }
            places.push(at);
        }
        Ok(places)
    }

    /// The direction the spline leaves `at` (its first point) or reaches
    /// it (its last) in, against the end's support; `along`: the way the
    /// curve runs there between its two points nearest the end.
    fn end_direction<K: Kernel>(
        ctx: &mut EvalContext<'_, K>,
        end: &PointsEnd,
        at: Vec3,
        along: Vec3,
        which: &str,
    ) -> Result<Vec3, String> {
        let support = ctx
            .face_point(&end.support, at)
            .map_err(|e| said_after("", &format!("the {which}'s support: "), &e))?;
        let normal = unit(support.normal).ok_or_else(|| {
            said_at(
                "the support has no normal at the end",
                format!("the {which}'s support {} has no normal there", end.support),
                [NoticePlace::point(at)],
            )
        })?;
        match end.condition {
            ThroughEnd::Perpendicular => Ok(if dot(normal, along) < 0.0 {
                scale(normal, -1.0)
            } else {
                normal
            }),
            ThroughEnd::Tangent => {
                let off = distance(support.point, at);
                if off > ON_SUPPORT {
                    return Err(said_at(
                        "a tangent end's point must lie on its support: the marked end point is \
                         off the face or plane; move the point onto it or take Perpendicular",
                        format!(
                            "the {which} point {at:?} is {off:.6} mm off its support {}",
                            end.support
                        ),
                        [NoticePlace::point(at)],
                    ));
                }
                let inside = sub(along, scale(normal, dot(along, normal)));
                unit(inside)
                    .filter(|_| norm(inside) > 1e-9 * norm(along))
                    .ok_or_else(|| {
                        said_at(
                            "the point next to the marked tangent end lies straight off its \
                             support along the normal: there is no direction along the support \
                             to leave in; move a point or take Perpendicular",
                            format!(
                                "the {which} at {at:?} has its neighbor along the normal of {}",
                                end.support
                            ),
                            [NoticePlace::point(at)],
                        )
                    })
            }
        }
    }

    fn spline<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        places: &[Vec3],
    ) -> Result<Vec<Curve3>, String> {
        let n = places.len() - 1;
        let start = match &self.start {
            Some(end) => Some(Self::end_direction(
                ctx,
                end,
                places[0],
                sub(places[1], places[0]),
                "start",
            )?),
            None => None,
        };
        let end = match &self.end {
            Some(end) => Some(Self::end_direction(
                ctx,
                end,
                places[n],
                sub(places[n], places[n - 1]),
                "end",
            )?),
            None => None,
        };
        let fitted = mitcad_solver::fit_spline_through(places, start, end).ok_or_else(|| {
            said(
                "no smooth spline runs through the points in their order",
                format!("no spline through {places:?} with the ends {start:?} and {end:?}"),
            )
        })?;
        Ok(vec![Curve3::BSpline {
            degree: fitted.degree as u32,
            poles: fitted.poles,
            weights: Vec::new(),
            knots: fitted.knots,
        }])
    }
}

/// The Straight form's pieces through `places`, `radii[i]` the corner
/// radius at point i (0: none; the ends' are not read): a line along each
/// segment, shortened at both ends by the arcs of its corners, and an arc
/// tangent to both segments at each rounded corner.
pub(crate) fn straight_pieces(places: &[Vec3], radii: &[f64]) -> Result<Vec<Curve3>, String> {
    let n = places.len() - 1;
    let mut lengths = Vec::with_capacity(n);
    let mut directions = Vec::with_capacity(n);
    for w in places.windows(2) {
        let along = sub(w[1], w[0]);
        lengths.push(norm(along));
        directions.push(unit(along).ok_or_else(|| {
            said(
                "two points one after the other are at the same place",
                format!("{:?} and {:?}", w[0], w[1]),
            )
        })?);
    }
    // Each corner's turn and how far its arc reaches along both sides (its
    // setback); 0 at the ends and at sharp corners.
    let mut setbacks = vec![0.0; n + 1];
    let mut turns = vec![0.0; n + 1];
    for i in 1..n {
        let radius = radii.get(i).copied().unwrap_or(0.0);
        if radius <= 0.0 {
            continue;
        }
        let turn = dot(directions[i - 1], directions[i])
            .clamp(-1.0, 1.0)
            .acos();
        if turn < STRAIGHT_ON {
            continue;
        }
        if std::f64::consts::PI - turn < 1e-9 {
            return Err(said_at(
                "the path turns straight back at the marked point: no arc rounds that corner; \
                 give it no radius or move a point",
                format!("point {} turns back on itself", i + 1),
                [NoticePlace::point(places[i])],
            ));
        }
        turns[i] = turn;
        setbacks[i] = radius * (turn / 2.0).tan();
    }
    // A corner whose arc runs past a whole segment beside it.
    for i in 1..n {
        let beside = lengths[i - 1].min(lengths[i]);
        if setbacks[i] > beside + SAME_PLACE {
            return Err(said_at(
                "the radius at the marked corner does not fit: its arc would run past the end \
                 of a straight segment beside it; give a smaller radius",
                format!(
                    "the radius {} mm at point {} reaches {:.6} mm along each side; the shorter \
                     side is {beside:.6} mm",
                    radii[i],
                    i + 1,
                    setbacks[i]
                ),
                [NoticePlace::point(places[i])],
            ));
        }
    }
    // Two corners whose arcs together need more than the segment between.
    for j in 1..n.saturating_sub(1) {
        let need = setbacks[j] + setbacks[j + 1];
        if need > lengths[j] + SAME_PLACE {
            return Err(said_at(
                "the radii at the two marked corners overlap: their arcs together need more \
                 than the straight segment between them; give smaller radii",
                format!(
                    "points {} and {} need {need:.6} mm of the {:.6} mm between them",
                    j + 1,
                    j + 2,
                    lengths[j]
                ),
                [
                    NoticePlace::point(places[j]),
                    NoticePlace::point(places[j + 1]),
                ],
            ));
        }
    }
    let mut pieces = Vec::new();
    for j in 0..n {
        let from = add(places[j], scale(directions[j], setbacks[j]));
        let to = sub(places[j + 1], scale(directions[j], setbacks[j + 1]));
        if distance(from, to) > SAME_PLACE {
            pieces.push(Curve3::Line {
                start: from,
                end: to,
            });
        }
        let corner = j + 1;
        if corner < n && setbacks[corner] > 0.0 {
            pieces.push(corner_arc(
                places[corner],
                directions[j],
                directions[corner],
                radii[corner],
                turns[corner],
                setbacks[corner],
            ));
        }
    }
    Ok(pieces)
}

/// The arc of radius `radius` tangent to the segment coming into `corner`
/// along `incoming` and the one leaving it along `outgoing`, which turn by
/// `turn` there: from `setback` before the corner to `setback` after it,
/// the way the path runs.
fn corner_arc(
    corner: Vec3,
    incoming: Vec3,
    outgoing: Vec3,
    radius: f64,
    turn: f64,
    setback: f64,
) -> Curve3 {
    let from = sub(corner, scale(incoming, setback));
    // The centre lies on the corner's bisector, inside the turn.
    let inward = unit(sub(outgoing, incoming)).unwrap_or(incoming);
    let center = add(corner, scale(inward, radius / (turn / 2.0).cos()));
    let normal = unit(cross(incoming, outgoing)).unwrap_or([0.0, 0.0, 1.0]);
    let x_axis = unit(sub(from, center)).unwrap_or(inward);
    Curve3::Conic {
        center,
        normal,
        x_axis,
        major: radius,
        minor: radius,
        start: 0.0,
        end: turn,
        closed: false,
    }
}

impl<K: Kernel> Evaluate<K> for CurveThroughPointsDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        if self.points.len() < 2 {
            return Err(said(
                "pick two points or more for the curve to run through",
                "a curve through points needs two points or more",
            ));
        }
        let places = self.places(ctx)?;
        let pieces = match self.form {
            ThroughForm::Spline => self.spline(ctx, &places)?,
            ThroughForm::Straight => {
                let mut radii = vec![0.0; places.len()];
                for (i, point) in self.points.iter().enumerate() {
                    if let Some(radius) = point.radius {
                        radii[i] = corner_radius(ctx.param(radius)?, i + 1)?;
                    }
                }
                straight_pieces(&places, &radii)?
            }
        };
        let uid = ctx.uid;
        Ok(FeatureOutput {
            extras: Extras::of_curve(
                pieces
                    .into_iter()
                    .enumerate()
                    .map(|(i, curve)| PathCurve {
                        name: format!("{uid}:curve{}", i + 1),
                        curve,
                    })
                    .collect(),
            ),
            ..FeatureOutput::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(error: &str) -> String {
        crate::notice::FeatureError::from_text(error)
            .message
            .clone()
    }

    fn near(a: Vec3, b: Vec3) -> bool {
        distance(a, b) < 1e-9
    }

    /// A conic's point at its parameter.
    fn conic_at(curve: &Curve3, t: f64) -> Vec3 {
        let Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            ..
        } = curve
        else {
            panic!("not an arc: {curve:?}");
        };
        let y = cross(*normal, *x_axis);
        add(
            *center,
            add(scale(*x_axis, major * t.cos()), scale(y, minor * t.sin())),
        )
    }

    #[test]
    fn sharp_corners_are_lines_point_to_point() {
        let places = [[0.0; 3], [10.0, 0.0, 0.0], [10.0, 10.0, 5.0]];
        let pieces = straight_pieces(&places, &[0.0; 3]).unwrap();
        assert_eq!(
            pieces,
            vec![
                Curve3::Line {
                    start: places[0],
                    end: places[1]
                },
                Curve3::Line {
                    start: places[1],
                    end: places[2]
                },
            ]
        );
    }

    #[test]
    fn a_radius_puts_a_tangent_arc_in_the_corner() {
        // A right angle at (10, 0, 0) with radius 2: the arc runs from
        // (8, 0, 0) to (10, 2, 0) about (8, 2, 0).
        let places = [[0.0; 3], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]];
        let pieces = straight_pieces(&places, &[0.0, 2.0, 0.0]).unwrap();
        assert_eq!(pieces.len(), 3);
        assert_eq!(
            pieces[0],
            Curve3::Line {
                start: [0.0; 3],
                end: [8.0, 0.0, 0.0]
            }
        );
        let Curve3::Conic {
            center, major, end, ..
        } = &pieces[1]
        else {
            panic!("{:?}", pieces[1]);
        };
        assert!(near(*center, [8.0, 2.0, 0.0]), "{center:?}");
        assert!((major - 2.0).abs() < 1e-12);
        assert!((end - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert!(near(conic_at(&pieces[1], 0.0), [8.0, 0.0, 0.0]));
        assert!(near(conic_at(&pieces[1], *end), [10.0, 2.0, 0.0]));
        let Curve3::Line { start, .. } = &pieces[2] else {
            panic!("{:?}", pieces[2]);
        };
        assert!(near(*start, [10.0, 2.0, 0.0]), "{start:?}");
    }

    #[test]
    fn an_arc_in_a_slanted_corner_meets_both_segments_tangentially() {
        let places = [[0.0; 3], [10.0, 0.0, 0.0], [15.0, 5.0, 7.0]];
        let pieces = straight_pieces(&places, &[0.0, 3.0, 0.0]).unwrap();
        let Curve3::Line { end: first_end, .. } = pieces[0] else {
            panic!()
        };
        let Curve3::Line {
            start: last_start, ..
        } = pieces[2]
        else {
            panic!()
        };
        let Curve3::Conic { end: turn, .. } = pieces[1] else {
            panic!()
        };
        assert!(near(conic_at(&pieces[1], 0.0), first_end));
        assert!(near(conic_at(&pieces[1], turn), last_start));
        // Its tangent at the start runs along the first segment.
        let h = 1e-6;
        let ahead = unit(sub(conic_at(&pieces[1], h), conic_at(&pieces[1], 0.0))).unwrap();
        assert!(dot(ahead, [1.0, 0.0, 0.0]) > 1.0 - 1e-9, "{ahead:?}");
    }

    #[test]
    fn a_radius_on_a_straight_run_leaves_it_straight() {
        let places = [[0.0; 3], [5.0, 0.0, 0.0], [10.0, 0.0, 0.0]];
        let pieces = straight_pieces(&places, &[0.0, 4.0, 0.0]).unwrap();
        assert_eq!(pieces.len(), 2);
    }

    #[test]
    fn radii_that_do_not_fit_or_overlap_are_said_with_their_corners() {
        let places = [
            [0.0; 3],
            [10.0, 0.0, 0.0],
            [10.0, 4.0, 0.0],
            [20.0, 4.0, 0.0],
        ];
        // 5 at a right angle needs 5 along each side: the side of 4 is short.
        let error = straight_pieces(&places, &[0.0, 5.0, 0.0, 0.0]).unwrap_err();
        assert!(message(&error).contains("does not fit"), "{error}");
        let places_of = |e: &str| crate::notice::FeatureError::from_text(e).places.clone();
        assert_eq!(places_of(&error), [NoticePlace::point([10.0, 0.0, 0.0])]);
        // 3 and 3 at both ends of the side of 4: together 6.
        let error = straight_pieces(&places, &[0.0, 3.0, 3.0, 0.0]).unwrap_err();
        assert_eq!(
            message(&error),
            "the radii at the two marked corners overlap: their arcs together need more than \
             the straight segment between them; give smaller radii"
        );
        assert_eq!(
            places_of(&error),
            [
                NoticePlace::point([10.0, 0.0, 0.0]),
                NoticePlace::point([10.0, 4.0, 0.0])
            ]
        );
        // 2 and 2 use the side whole: two arcs meet, no line between.
        let pieces = straight_pieces(&places, &[0.0, 2.0, 2.0, 0.0]).unwrap();
        assert_eq!(pieces.len(), 4, "{pieces:?}");
        assert!(
            matches!(pieces[1..3], [Curve3::Conic { .. }, Curve3::Conic { .. }]),
            "{pieces:?}"
        );
        // Turning straight back.
        let back = [[0.0; 3], [10.0, 0.0, 0.0], [5.0, 0.0, 0.0]];
        let error = straight_pieces(&back, &[0.0, 1.0, 0.0]).unwrap_err();
        assert!(message(&error).contains("turns straight back"), "{error}");
    }

    #[test]
    fn radii_are_checked() {
        assert_eq!(corner_radius(2.5, 2), Ok(2.5));
        assert_eq!(corner_radius(0.0, 2), Ok(0.0));
        assert!(message(&corner_radius(-1.0, 2).unwrap_err()).contains("negative"));
        assert!(message(&corner_radius(f64::NAN, 2).unwrap_err()).contains("finite"));
    }
}
