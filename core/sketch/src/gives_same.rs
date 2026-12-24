// SPDX-License-Identifier: MIT
//! Whether a feature takes the same from two evaluations of a sketch
//! (mitcad#5920). A copied component's sketch that projects a neighbour's
//! edge is evaluated on the neighbour's body in another state than its
//! source was. Where that edge is where it was, the two evaluations differ
//! by rounding alone: the edge's numbers went through the later features'
//! operations, and a zero comes back as 1e-17.
//!
//! [`SketchOutput::difference`] compares what a feature takes of a sketch:
//! kinds, names and counts exactly, positions within [`SAME`]. Angles,
//! directions and a spline's parameters count by how far they move the
//! geometry they turn, and a full turn is no difference (an arc that starts
//! at 0 and one that starts just below 2π start at the same point).

use std::f64::consts::TAU;
use std::fmt;

use crate::def::{OwnRegions, SketchOutput};
use crate::geometry::Curve2;
use crate::profile::{ProfileRegion, SegmentGeometry, SketchFrame};
use crate::regions::RegionCurve;
use crate::solve::Solved;

/// How far apart (mm) the geometry of two evaluations of a sketch may be and
/// still be the same: a tenth of the distance within which the geometry
/// kernel takes two points for one (1e-7 mm), and a millionth of the import's
/// tolerance (0.01 mm).
pub const SAME: f64 = 1e-8;

/// What a feature would not take the same from two evaluations of a sketch,
/// for a trace: the first part of it that differs, by one word (the
/// translations' message scan takes two for a message to a person).
#[derive(Debug, Clone, PartialEq)]
pub struct SketchDifference {
    pub what: &'static str,
    /// The largest difference of its positions (mm); None where it is of
    /// another kind, name or count.
    pub by: Option<f64>,
}

impl fmt::Display for SketchDifference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.by {
            Some(by) => write!(f, "{} by {by:.1e} mm", self.what),
            None => f.write_str(self.what),
        }
    }
}

impl SketchOutput {
    /// What a feature made of this sketch would not take the same from
    /// `other`, another evaluation of it; None when it takes the same all
    /// through. `named` gives a name of this sketch's (a supporting face's
    /// edge names features) as `other` has it.
    ///
    /// Not compared: how the linked projections followed their sources
    /// (`follow`) and where that put them (`moved`), which queries and edits
    /// read of each sketch itself, and what follows from the curves compared
    /// (the regions' measures, and how they lie against each other). An
    /// evaluation that made the definition again (`retrimmed`) is never the
    /// same, as the definitions name what each was made from.
    pub fn difference(
        &self,
        other: &Self,
        named: &dyn Fn(&str) -> String,
    ) -> Option<SketchDifference> {
        // (By name, so that a new field is decided on here.)
        let Self {
            frame,
            plane,
            base,
            regions,
            region_info: _,
            layout: _,
            solved,
            texts,
            moved: _,
            follow: _,
            offset_point_aliases,
            own,
            retrimmed,
            developed,
        } = self;
        let differs = |what, by| Some(SketchDifference { what, by });
        if retrimmed.is_some() || other.retrimmed.is_some() {
            return differs("offsets", None);
        }
        let as_is = |name: &str| name.to_owned();
        // How far a turn of the sketch, or a change of a spline's parameters,
        // can move its points.
        let reach = extent(solved).max(extent(&other.solved));
        let compared = |what, a: Parts, b: Parts| a.apart(&b).map(|by| (what, by));
        let frames = |of: [&SketchFrame; 3]| {
            let mut parts = Parts::default();
            for frame in of {
                parts.frame(frame, reach);
            }
            parts
        };
        let geometry = |of: &Solved| {
            let mut parts = Parts::default();
            parts.solved(of, reach);
            parts
        };
        let profiles = |of: &[ProfileRegion], named: &dyn Fn(&str) -> String| {
            let mut parts = Parts::default();
            parts.regions(of, reach, named);
            parts
        };
        let owned = |of: &OwnRegions, named: &dyn Fn(&str) -> String| {
            let mut parts = Parts::default();
            for curves in of.curves() {
                parts.region_curves(curves, reach, named);
            }
            for region in of.earlier() {
                parts.regions(std::slice::from_ref(&region.profile), reach, named);
            }
            parts
        };
        let found = compared(
            "plane",
            frames([frame, plane, base]),
            frames([&other.frame, &other.plane, &other.base]),
        )
        .or_else(|| compared("geometry", geometry(solved), geometry(&other.solved)))
        .or_else(|| {
            compared(
                "regions",
                profiles(regions, named),
                profiles(&other.regions, &as_is),
            )
        })
        .or_else(|| compared("curves", owned(own, named), owned(&other.own, &as_is)));
        if let Some((what, by)) = found {
            return differs(what, by);
        }
        if *texts != other.texts {
            return differs("texts", None);
        }
        if *offset_point_aliases != other.offset_point_aliases {
            return differs("joins", None);
        }
        if *developed != other.developed {
            return differs("development", None);
        }
        None
    }
}

/// The farthest coordinate of the solved points from the sketch's origin, at
/// least 1.
fn extent(solved: &Solved) -> f64 {
    let far = solved.points.values().flatten().map(|v| v.abs());
    far.fold(1.0, f64::max)
}

/// A part of a sketch's output taken apart for a comparison.
#[derive(Debug, Default)]
struct Parts {
    /// What is the same or not: kinds, names and counts.
    marks: Vec<String>,
    numbers: Vec<Number>,
}

#[derive(Debug, Clone, Copy)]
struct Number {
    value: f64,
    /// How far (mm) a change of the value by 1 moves the geometry.
    reach: f64,
    /// An angle, the same a full turn on.
    angle: bool,
}

impl Number {
    fn apart(self, other: Self) -> f64 {
        if self.value == other.value {
            return 0.0;
        }
        let mut by = (self.value - other.value).abs();
        if self.angle {
            by %= TAU;
            by = by.min(TAU - by);
        }
        by * self.reach.max(other.reach)
    }
}

impl Parts {
    /// None for the same; else the largest difference (mm), None for one of
    /// kind, name or count.
    fn apart(&self, other: &Self) -> Option<Option<f64>> {
        if self.marks != other.marks || self.numbers.len() != other.numbers.len() {
            return Some(None);
        }
        let mut most = 0.0_f64;
        for (a, b) in self.numbers.iter().zip(&other.numbers) {
            let by = a.apart(*b);
            if by.is_nan() {
                return Some(None);
            }
            most = most.max(by);
        }
        (most > SAME).then_some(Some(most))
    }

    fn mark(&mut self, mark: impl Into<String>) {
        self.marks.push(mark.into());
    }

    fn scaled(&mut self, value: f64, reach: f64) {
        self.numbers.push(Number {
            value,
            reach,
            angle: false,
        });
    }

    fn lengths(&mut self, values: &[f64]) {
        for value in values {
            self.scaled(*value, 1.0);
        }
    }

    fn angle(&mut self, value: f64, radius: f64) {
        self.numbers.push(Number {
            value,
            reach: radius,
            angle: true,
        });
    }

    /// An arc's angles, and how far it runs counter-clockwise from its start
    /// (one of nearly a full turn is not one of nearly none).
    fn sweep(&mut self, start: f64, end: f64, radius: f64) {
        self.angle(start, radius);
        self.angle(end, radius);
        let end = if end <= start { end + TAU } else { end };
        self.scaled(end - start, radius);
    }

    fn frame(&mut self, frame: &SketchFrame, reach: f64) {
        self.lengths(&frame.origin);
        for v in frame.x_axis.iter().chain(&frame.y_axis) {
            self.scaled(*v, reach);
        }
    }

    fn curve(&mut self, curve: &Curve2, reach: f64) {
        match curve {
            Curve2::Line { a, b } => {
                self.mark("line");
                self.lengths(a);
                self.lengths(b);
            }
            Curve2::Circle {
                center,
                radius,
                start,
            } => {
                self.mark("circle");
                self.lengths(center);
                self.lengths(&[*radius]);
                self.angle(*start, *radius);
            }
            Curve2::Arc {
                center,
                radius,
                start,
                end,
            } => {
                self.mark("arc");
                self.lengths(center);
                self.lengths(&[*radius]);
                self.sweep(*start, *end, *radius);
            }
            Curve2::Ellipse {
                center,
                major,
                minor,
                rotation,
            } => {
                self.mark("ellipse");
                self.lengths(center);
                self.lengths(&[*major, *minor]);
                self.angle(*rotation, *major);
            }
            Curve2::EllipticalArc {
                center,
                major,
                minor,
                rotation,
                start,
                end,
            } => {
                self.mark("elliptical arc");
                self.lengths(center);
                self.lengths(&[*major, *minor]);
                self.angle(*rotation, *major);
                self.sweep(*start, *end, *major);
            }
            Curve2::Nurbs(spline) => {
                self.mark(format!(
                    "spline {} {} {} {}",
                    spline.degree,
                    spline.control.len(),
                    spline.weights.len(),
                    spline.knots.len()
                ));
                for point in &spline.control {
                    self.lengths(point);
                }
                for v in spline.weights.iter().chain(&spline.knots) {
                    self.scaled(*v, reach);
                }
            }
        }
    }

    fn segment(&mut self, geometry: &SegmentGeometry, reach: f64) {
        match geometry {
            SegmentGeometry::Line { start, end } => {
                self.mark("line");
                self.lengths(start);
                self.lengths(end);
            }
            SegmentGeometry::Arc {
                center,
                radius,
                start_angle,
                end_angle,
            } => {
                self.mark("arc");
                self.lengths(center);
                self.lengths(&[*radius]);
                self.sweep(*start_angle, *end_angle, *radius);
            }
            SegmentGeometry::Circle {
                center,
                radius,
                start,
            } => {
                self.mark("circle");
                self.lengths(center);
                self.lengths(&[*radius]);
                self.angle(*start, *radius);
            }
            SegmentGeometry::Ellipse {
                center,
                major_radius,
                minor_radius,
                rotation,
            } => {
                self.mark("ellipse");
                self.lengths(center);
                self.lengths(&[*major_radius, *minor_radius]);
                self.angle(*rotation, *major_radius);
            }
            SegmentGeometry::EllipseArc {
                center,
                major_radius,
                minor_radius,
                rotation,
                start_angle,
                end_angle,
            } => {
                self.mark("elliptical arc");
                self.lengths(center);
                self.lengths(&[*major_radius, *minor_radius]);
                self.angle(*rotation, *major_radius);
                self.sweep(*start_angle, *end_angle, *major_radius);
            }
            SegmentGeometry::BSpline {
                degree,
                poles,
                weights,
                knots,
                multiplicities,
                periodic,
            } => {
                self.mark(format!(
                    "spline {degree} {} {} {} {multiplicities:?} {periodic}",
                    poles.len(),
                    weights.len(),
                    knots.len()
                ));
                for point in poles {
                    self.lengths(point);
                }
                for v in weights.iter().chain(knots) {
                    self.scaled(*v, reach);
                }
            }
        }
    }

    /// The solved geometry. Of the solve's status only what has a value or
    /// a place: the driven dimensions and the curves that collapsed; the
    /// rest (freedom, conflicts) tells of the sketch itself.
    fn solved(&mut self, solved: &Solved, reach: f64) {
        let Solved {
            points,
            curves,
            radii,
            status,
            tangents,
            fit_handles,
        } = solved;
        for (id, at) in points {
            self.mark(format!("p{}", id.0));
            self.lengths(at);
        }
        for (id, curve) in curves {
            self.mark(format!("c{}", id.0));
            self.curve(curve, reach);
        }
        for (id, radius) in radii {
            self.mark(format!("radius {}", id.0));
            self.lengths(&[*radius]);
        }
        for (id, list) in tangents {
            for (point, tangent) in list {
                self.mark(format!("tangent {} {}", id.0, point.0));
                self.lengths(tangent);
            }
        }
        for (id, list) in fit_handles {
            for handle in list {
                self.mark(format!(
                    "handle {} {} {} {}",
                    id.0,
                    handle.point.0,
                    handle.before.is_some(),
                    handle.after.is_some()
                ));
                self.lengths(&handle.at);
                for tip in handle.before.iter().chain(&handle.after) {
                    self.lengths(tip);
                }
            }
        }
        for (id, value) in &status.driven {
            self.mark(format!("driven {}", id.0));
            self.scaled(*value, reach);
        }
        for id in &status.degenerate {
            self.mark(format!("collapsed {}", id.0));
        }
    }

    fn regions(&mut self, regions: &[ProfileRegion], reach: f64, named: &dyn Fn(&str) -> String) {
        for region in regions {
            self.mark(named(&region.key.to_string()));
            for boundary in &region.loops {
                self.mark("loop");
                for segment in &boundary.segments {
                    self.mark(named(&segment.key.to_string()));
                    self.segment(&segment.geometry, reach);
                }
            }
        }
    }

    fn region_curves(
        &mut self,
        curves: &[RegionCurve],
        reach: f64,
        named: &dyn Fn(&str) -> String,
    ) {
        self.mark("curves");
        for curve in curves {
            self.mark(named(&curve.uid.to_string()));
            self.mark(format!("{:?}", curve.edges));
            self.curve(&curve.curve, reach);
            for part in &curve.parts {
                self.curve(part, reach);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arc(center: [f64; 2], start: f64, end: f64) -> Parts {
        let mut parts = Parts::default();
        let radius = 20.0;
        parts.curve(
            &Curve2::Arc {
                center,
                radius,
                start,
                end,
            },
            100.0,
        );
        parts
    }

    #[test]
    fn rounding_is_no_difference_and_what_is_larger_is_told() {
        let made = arc([0.0, 5.0], 0.5, 2.0);
        assert_eq!(made.apart(&arc([-1e-15, 5.0], 0.5, 2.0)), None);
        assert_eq!(made.apart(&arc([0.0, 5.0 + 1e-9], 0.5, 2.0)), None);
        let by = made.apart(&arc([0.0, 5.0 + 1e-6], 0.5, 2.0));
        assert!(matches!(by, Some(Some(mm)) if (mm - 1e-6).abs() < 1e-9));
        // An angle counts by how far it moves the arc's end.
        let by = made.apart(&arc([0.0, 5.0], 0.5, 2.0 + 1e-8));
        assert!(matches!(by, Some(Some(mm)) if (mm - 2e-7).abs() < 1e-9));
    }

    #[test]
    fn an_arc_from_just_below_a_full_turn_starts_at_none() {
        let made = arc([0.0, 0.0], 0.0, 2.0);
        assert_eq!(made.apart(&arc([0.0, 0.0], TAU - 1e-14, 2.0)), None);
        // One of nearly a full turn is not one of nearly none.
        let whole = arc([0.0, 0.0], 0.0, TAU - 1e-14);
        let none = arc([0.0, 0.0], 0.0, 1e-14);
        assert!(whole.apart(&none).is_some());
    }

    #[test]
    fn another_kind_or_a_number_that_is_none_differs() {
        let made = arc([0.0, 0.0], 0.0, 2.0);
        let mut line = Parts::default();
        line.curve(
            &Curve2::Line {
                a: [0.0, 0.0],
                b: [1.0, 0.0],
            },
            100.0,
        );
        assert_eq!(made.apart(&line), Some(None));
        assert_eq!(made.apart(&arc([f64::NAN, 0.0], 0.0, 2.0)), Some(None));
    }
}
