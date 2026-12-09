// SPDX-License-Identifier: MIT
//! Printable Circle (mitcad#3791): a circle with a pointed cap, the profile
//! of a hole that is printed lying down without support. One major
//! circular arc around the picked centre and two straight flanks tangent
//! to it that meet at the cap's tip; normal sketch entities sharing their
//! points, held by normal constraints and two driving dimensions:
//!
//! - the arc's Diameter;
//! - the Cap Angle, the angle between the two flanks at the tip (an angle
//!   dimension between the flanks, both measured from the tip).
//!
//! Each flank is Tangent to the arc where they meet. A construction axis
//! from the centre to the tip is Vertical, so the tip starts along the
//! sketch's +Y; the tangent points from one tip are always mirror images
//! about that axis, so the cap stays symmetric without a Symmetry
//! constraint (which would be redundant). Only the centre is free: placed
//! where it was picked, the shape has two degrees of freedom left, as a
//! dimensioned circle has.

use std::f64::consts::{FRAC_PI_2, PI};

use crate::edit::{PointInput, SketchEdit};
use crate::geometry::{P2, add};
use crate::ids::EntityUid;
use crate::values::ValueInput;
use crate::{ConstraintKind, DimensionKind, Entity, EntityKind};
use mitcad_expr::Unit;

/// The cap angle when none is given: 90 degrees, a 45 degree overhang on
/// each flank.
pub const DEFAULT_CAP_ANGLE: f64 = FRAC_PI_2;

/// The smallest margin of the cap angle from 0 and from 180 degrees, in
/// radians: closer, the tip runs off to far away or the flanks vanish.
const ANGLE_MARGIN: f64 = 1e-6;

/// What a printable circle made: its outline (the arc, the flank from the
/// tip to the arc's end on the right, the flank to its start on the left),
/// the construction axis, the tip, and its two dimensions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrintableCircle {
    pub arc: EntityUid,
    pub right: EntityUid,
    pub left: EntityUid,
    pub axis: EntityUid,
    pub tip: EntityUid,
    pub diameter: crate::ConstraintUid,
    pub cap_angle: crate::ConstraintUid,
}

impl PrintableCircle {
    /// The outline's curves: the arc, then the right and the left flank.
    pub fn outline(&self) -> Vec<EntityUid> {
        vec![self.arc, self.right, self.left]
    }
}

/// Where a printable circle's points lie: the tip and the tangent points on
/// the right and the left, for the centre `c`, the radius `r` and the cap
/// angle `angle` (radians), the tip along +Y.
pub fn printable_points(c: P2, r: f64, angle: f64) -> (P2, P2, P2) {
    let half = angle / 2.0;
    let tip = add(c, [0.0, r / half.sin()]);
    // The tangent points are `90° - half` from the axis on each side.
    let right = add(c, [r * half.cos(), r * half.sin()]);
    let left = add(c, [-r * half.cos(), r * half.sin()]);
    (tip, right, left)
}

/// Why a cap angle (radians) is refused, in words.
pub fn check_cap_angle(angle: f64) -> Result<(), String> {
    if (ANGLE_MARGIN..=PI - ANGLE_MARGIN).contains(&angle) {
        return Ok(());
    }
    Err(format!(
        "the cap angle must be more than 0° and less than 180°, got {}°",
        short(angle.to_degrees())
    ))
}

/// Why a diameter (mm) is refused, in words.
pub fn check_diameter(diameter: f64) -> Result<(), String> {
    if diameter.is_finite() && diameter > 0.0 {
        return Ok(());
    }
    Err(format!(
        "the diameter must be more than 0 mm, got {} mm",
        short(diameter)
    ))
}

fn short(v: f64) -> String {
    if !v.is_finite() {
        return format!("{v}");
    }
    let rounded = (v * 1e6).round() / 1e6;
    format!("{}", rounded + 0.0)
}

impl SketchEdit<'_> {
    /// A printable circle around `center` (an existing point is the
    /// centre) of `diameter` (mm) and `cap_angle` (radians as a number;
    /// 90 degrees when None), the tip along the sketch's +Y. Both values may
    /// be numbers, parameter names or expressions; they become the driving
    /// Diameter and Cap Angle dimensions. An invalid diameter or angle is
    /// refused before anything is added. With `construction` the outline is
    /// construction geometry; the axis always is.
    pub fn printable_circle(
        &mut self,
        center: PointInput,
        diameter: &ValueInput,
        cap_angle: Option<&ValueInput>,
        construction: bool,
    ) -> Result<PrintableCircle, String> {
        let d = self.value_of(diameter, Unit::MM)?;
        check_diameter(d)?;
        let angle = match cap_angle {
            Some(value) => self.value_of(value, Unit::DEG)?,
            None => DEFAULT_CAP_ANGLE,
        };
        check_cap_angle(angle)?;
        let at = self.input_position(center)?;
        let (tip_at, right_at, left_at) = printable_points(at, d / 2.0, angle);
        // The curves' ids first, as the other shapes take theirs: the arc,
        // the right flank, the left flank, the axis.
        let curves = self.ids(4);
        let (arc, right, left, axis) = (curves[0], curves[1], curves[2], curves[3]);
        let c = self.point(center)?;
        let tip = self.add_point(tip_at);
        let right_point = self.add_point(right_at);
        let left_point = self.add_point(left_at);
        // The major arc runs counter-clockwise from the left tangent point
        // round the bottom to the right one.
        self.shape_curve(
            arc,
            EntityKind::Arc {
                center: c,
                start: left_point,
                end: right_point,
            },
            construction,
        );
        self.shape_curve(right, flank(tip, right_point), construction);
        self.shape_curve(left, flank(tip, left_point), construction);
        self.shape_curve(axis, flank(c, tip), true);
        self.add_constraint(ConstraintKind::tangent(right, arc));
        self.add_constraint(ConstraintKind::tangent(left, arc));
        self.add_constraint(ConstraintKind::Vertical { line: axis });
        let diameter = self.add_dimension(
            DimensionKind::Diameter { curve: arc },
            Some(diameter),
            false,
            Some("diameter"),
        )?;
        let angle_value = ValueInput::Number(angle);
        let cap_angle = self.add_dimension(
            DimensionKind::Angle {
                a: right,
                b: left,
                reverse_a: Some(false),
                reverse_b: Some(false),
            },
            Some(cap_angle.unwrap_or(&angle_value)),
            false,
            Some("cap angle"),
        )?;
        Ok(PrintableCircle {
            arc,
            right,
            left,
            axis,
            tip,
            diameter,
            cap_angle,
        })
    }

    /// A curve of the shape with its id, construction or not.
    fn shape_curve(&mut self, id: EntityUid, kind: EntityKind, construction: bool) {
        let mut e = Entity::new(id, kind);
        e.construction = construction;
        self.push(e);
    }
}

/// A straight line from `start` to `end`.
fn flank(start: EntityUid, end: EntityUid) -> EntityKind {
    EntityKind::Line {
        start,
        end,
        centerline: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{dist, dot, sub};

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-9 * b.abs().max(1.0)
    }

    /// The reported example: Ø12, 120° at the tip, and 90°: each flank
    /// touches the circle square to its radius, the angle between the
    /// flanks at the tip is the cap angle and the shape is mirrored about
    /// the vertical axis.
    #[test]
    fn the_points_make_tangent_flanks_at_the_cap_angle() {
        for (d, degrees) in [(12.0, 120.0), (12.0, 90.0), (5.0, 100.0)] {
            let c = [3.0, -2.0];
            let r: f64 = d / 2.0;
            let angle = f64::to_radians(degrees);
            let (tip, right, left) = printable_points(c, r, angle);
            assert!(close(dist(c, right), r) && close(dist(c, left), r));
            assert!(dot(sub(tip, right), sub(right, c)).abs() < 1e-9);
            assert!(dot(sub(tip, left), sub(left, c)).abs() < 1e-9);
            let (a, b) = (sub(right, tip), sub(left, tip));
            let between = (dot(a, b) / (dist(right, tip) * dist(left, tip))).acos();
            assert!(close(between, angle), "{degrees}: {}", between.to_degrees());
            assert!(close(tip[0], c[0]) && tip[1] > c[1] + r);
            assert!(close(right[0] - c[0], c[0] - left[0]) && close(right[1], left[1]));
        }
        // Ø12 and 120°: the tip 4√3 mm above the centre, the tangent points
        // 3 mm to each side of the axis, 3√3 mm above the centre.
        let (tip, right, _) = printable_points([0.0, 0.0], 6.0, f64::to_radians(120.0));
        assert!(close(tip[1], 12.0 / 3f64.sqrt()));
        assert!(close(right[0], 3.0) && close(right[1], 3.0 * 3f64.sqrt()));
    }

    #[test]
    fn degenerate_values_are_refused_in_words() {
        for degrees in [0.0, -10.0, 180.0, 200.0, f64::NAN] {
            let error = check_cap_angle(f64::to_radians(degrees)).unwrap_err();
            assert!(
                error.starts_with("the cap angle must be more than 0°"),
                "{error}"
            );
        }
        for ok in [1.0, 90.0, 120.0, 179.0] {
            assert!(check_cap_angle(f64::to_radians(ok)).is_ok());
        }
        for d in [0.0, -1.0, f64::INFINITY] {
            let error = check_diameter(d).unwrap_err();
            assert!(
                error.starts_with("the diameter must be more than 0 mm"),
                "{error}"
            );
        }
        assert!(check_diameter(0.5).is_ok());
    }
}
