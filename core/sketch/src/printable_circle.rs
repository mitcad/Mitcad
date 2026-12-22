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
//!
//! A Rotation (mitcad#5821, GitHub mitcad/Mitcad#1824) turns the whole
//! shape about its centre, counter-clockwise from the sketch's +Y. The
//! axis then holds the direction instead of the plain Vertical: Vertical
//! for the tip up or down, Horizontal for it left or right, and otherwise
//! a driving angle dimension from the sketch's y axis to the axis, the
//! rotation's size (one constraint either way, so the degrees of freedom
//! stay as they were and nothing is redundant). The points are placed on
//! the chosen side, which the solve keeps.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use crate::edit::{PointInput, SketchEdit};
use crate::geometry::{P2, add};
use crate::ids::EntityUid;
use crate::values::ValueInput;
use crate::{ConstraintKind, DimensionKind, Entity, EntityKind, SketchAxis};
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
    /// The angle dimension that holds a rotation off the axes' directions
    /// (mitcad#5821); None when Vertical or Horizontal holds the axis.
    pub rotation: Option<crate::ConstraintUid>,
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
    rotated_printable_points(c, r, angle, 0.0)
}

/// [`printable_points`] turned about the centre `c` by `rotation`
/// (radians, counter-clockwise from the sketch's +Y): all three points
/// about the same centre, the tip along the turned axis (mitcad#5821).
pub fn rotated_printable_points(c: P2, r: f64, angle: f64, rotation: f64) -> (P2, P2, P2) {
    let half = angle / 2.0;
    let (sin, cos) = rotation.sin_cos();
    let turn = |v: P2| add(c, [v[0] * cos - v[1] * sin, v[0] * sin + v[1] * cos]);
    let tip = turn([0.0, r / half.sin()]);
    // The tangent points are `90° - half` from the axis on each side.
    let right = turn([r * half.cos(), r * half.sin()]);
    let left = turn([-r * half.cos(), r * half.sin()]);
    (tip, right, left)
}

/// The constraint that keeps the axis of a printable circle turned by
/// `rotation` (radians, counter-clockwise from the sketch's +Y).
#[derive(Debug, Clone, PartialEq)]
pub enum AxisHold {
    /// The tip up or down (0° or 180°).
    Vertical,
    /// The tip left or right (90° or 270°).
    Horizontal,
    /// Any other direction: an angle dimension from the sketch's y axis
    /// (its ray from the origin along +Y) to the axis (from the centre to
    /// the tip), with this value, between 0 and 180 degrees.
    Angle(ValueInput),
}

/// How far from an axis's direction (radians) a rotation is still taken as
/// along it, as the Line tool's typed angle is (mitcad#3598).
const AXIS_TOLERANCE: f64 = 1e-9;

/// The hold of a rotation of `rotation` radians, given as `typed`: an
/// axial direction is Vertical or Horizontal; any other an angle dimension
/// from the sketch's y axis of the rotation's size within a half turn
/// either way. A typed value that names parameters stays a formula of
/// them (`-(tilt)` for a clockwise one, `(tilt) - 360 deg` past a half
/// turn), so the parameters still drive the direction; a plain number
/// becomes the angle measured, or stays as typed when it is that.
pub fn axis_hold(rotation: f64, typed: &ValueInput) -> AxisHold {
    // The rotation within a half turn either way, and the whole turns off.
    let turns = (rotation / TAU).round();
    let within = rotation - turns * TAU;
    let quarter = FRAC_PI_2;
    let quarters = (within / quarter).round();
    if (within - quarters * quarter).abs() <= AXIS_TOLERANCE {
        return if (quarters as i64).rem_euclid(2) == 0 {
            AxisHold::Vertical
        } else {
            AxisHold::Horizontal
        };
    }
    let formula = match typed {
        ValueInput::Name(text) => mitcad_expr::Expr::parse(text)
            .ok()
            .filter(|e| !e.references().is_empty())
            .map(|_| text.trim().to_owned()),
        ValueInput::Number(_) => None,
    };
    let Some(formula) = formula else {
        // A number: as typed when it is the angle measured.
        return AxisHold::Angle(if within > 0.0 && turns == 0.0 {
            typed.clone()
        } else {
            ValueInput::Number(within.abs())
        });
    };
    let whole = turns * 360.0;
    let value = match (within > 0.0, whole == 0.0) {
        (true, true) => formula,
        (true, false) => format!(
            "({formula}) {} {} deg",
            if whole > 0.0 { "-" } else { "+" },
            short(whole.abs())
        ),
        (false, true) => format!("-({formula})"),
        (false, false) => format!("{} deg - ({formula})", short(whole)),
    };
    AxisHold::Angle(ValueInput::Name(value))
}

/// Why a rotation (radians) is refused, in words.
pub fn check_rotation(rotation: f64) -> Result<(), String> {
    if rotation.is_finite() {
        return Ok(());
    }
    Err("the rotation must be a finite angle".to_owned())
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
    /// 90 degrees when None), the tip along the sketch's +Y, turned about
    /// the centre by `rotation` (radians as a number, counter-clockwise;
    /// none when None, mitcad#5821). The values may be numbers, parameter
    /// names or expressions; the diameter and the cap angle become the
    /// driving Diameter and Cap Angle dimensions, a rotation off the axes'
    /// directions a driving angle dimension from the sketch's y axis
    /// ([`axis_hold`]). An invalid value is refused before anything is
    /// added. With `construction` the outline is construction geometry; the
    /// axis always is.
    pub fn printable_circle(
        &mut self,
        center: PointInput,
        diameter: &ValueInput,
        cap_angle: Option<&ValueInput>,
        rotation: Option<&ValueInput>,
        construction: bool,
    ) -> Result<PrintableCircle, String> {
        let d = self.value_of(diameter, Unit::MM)?;
        check_diameter(d)?;
        let angle = match cap_angle {
            Some(value) => self.value_of(value, Unit::DEG)?,
            None => DEFAULT_CAP_ANGLE,
        };
        check_cap_angle(angle)?;
        let (turn, hold) = match rotation {
            Some(value) => {
                let turn = self.value_of(value, Unit::DEG)?;
                check_rotation(turn)?;
                (turn, axis_hold(turn, value))
            }
            None => (0.0, AxisHold::Vertical),
        };
        let at = self.input_position(center)?;
        let (tip_at, right_at, left_at) = rotated_printable_points(at, d / 2.0, angle, turn);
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
        match hold {
            AxisHold::Vertical => {
                self.add_constraint(ConstraintKind::Vertical { line: axis });
            }
            AxisHold::Horizontal => {
                self.add_constraint(ConstraintKind::Horizontal { line: axis });
            }
            // Added after the two dimensions, so that they keep their
            // order in the answer.
            AxisHold::Angle(_) => {}
        }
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
        let rotation = match hold {
            AxisHold::Angle(value) => {
                // From the sketch's y axis (made now when the sketch lacks
                // it) to the axis, over the sector the tip lies in, so a new
                // value keeps the side.
                let y_axis = self.axis(SketchAxis::Y);
                Some(self.add_dimension(
                    DimensionKind::Angle {
                        a: y_axis,
                        b: axis,
                        reverse_a: Some(false),
                        reverse_b: Some(false),
                    },
                    Some(&value),
                    false,
                    Some("rotation"),
                )?)
            }
            AxisHold::Vertical | AxisHold::Horizontal => None,
        };
        Ok(PrintableCircle {
            arc,
            right,
            left,
            axis,
            tip,
            diameter,
            cap_angle,
            rotation,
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

    /// A rotation turns all three points about the centre: +90° puts the
    /// tip left, −90° right, 180° down, and an oblique one along its
    /// direction, the flanks still tangent and the cap angle kept
    /// (mitcad#5821).
    #[test]
    fn a_rotation_turns_all_three_points_about_the_centre() {
        let c = [3.0, -2.0];
        let (r, angle) = (6.0, f64::to_radians(120.0));
        let reach = r / (angle / 2.0).sin();
        let (_, upright_right, upright_left) = printable_points(c, r, angle);
        for degrees in [0.0, 90.0, -90.0, 180.0, 30.0, -135.0, 400.0] {
            let turn = f64::to_radians(degrees);
            let (tip, right, left) = rotated_printable_points(c, r, angle, turn);
            // The tip along the turned +Y.
            let want = [c[0] - reach * turn.sin(), c[1] + reach * turn.cos()];
            assert!(
                close(tip[0], want[0]) && close(tip[1], want[1]),
                "{degrees}: {tip:?}"
            );
            assert!(close(dist(c, right), r) && close(dist(c, left), r));
            assert!(dot(sub(tip, right), sub(right, c)).abs() < 1e-9);
            assert!(dot(sub(tip, left), sub(left, c)).abs() < 1e-9);
            let (a, b) = (sub(right, tip), sub(left, tip));
            let between = (dot(a, b) / (dist(right, tip) * dist(left, tip))).acos();
            assert!(close(between, angle), "{degrees}: {}", between.to_degrees());
            // The same distances from the upright points' turned places.
            assert!(close(
                dist(right, tip),
                dist(upright_right, add(c, [0.0, reach]))
            ));
            assert!(close(dist(left, right), dist(upright_left, upright_right)));
        }
        let (tip, ..) = rotated_printable_points([0.0, 0.0], r, angle, f64::to_radians(90.0));
        assert!(
            close(tip[0], -reach) && tip[1].abs() < 1e-9,
            "left: {tip:?}"
        );
        let (tip, ..) = rotated_printable_points([0.0, 0.0], r, angle, f64::to_radians(-90.0));
        assert!(
            close(tip[0], reach) && tip[1].abs() < 1e-9,
            "right: {tip:?}"
        );
        let (tip, ..) = rotated_printable_points([0.0, 0.0], r, angle, PI);
        assert!(
            tip[0].abs() < 1e-9 && close(tip[1], -reach),
            "down: {tip:?}"
        );
    }

    /// Axial rotations are held by Vertical or Horizontal; any other by an
    /// angle from the sketch's y axis of the rotation's size, a formula of
    /// the parameters it names kept as one (mitcad#5821).
    #[test]
    fn the_axis_is_held_by_an_axis_constraint_or_an_angle_from_the_y_axis() {
        let deg = |d: f64| ValueInput::Number(f64::to_radians(d));
        for (degrees, want) in [
            (0.0, AxisHold::Vertical),
            (180.0, AxisHold::Vertical),
            (-180.0, AxisHold::Vertical),
            (360.0, AxisHold::Vertical),
            (90.0, AxisHold::Horizontal),
            (-90.0, AxisHold::Horizontal),
            (270.0, AxisHold::Horizontal),
        ] {
            assert_eq!(
                axis_hold(f64::to_radians(degrees), &deg(degrees)),
                want,
                "{degrees}"
            );
        }
        let measured = |hold: AxisHold| match hold {
            AxisHold::Angle(ValueInput::Number(v)) => v.to_degrees(),
            other => panic!("{other:?}"),
        };
        assert!(close(
            measured(axis_hold(f64::to_radians(30.0), &deg(30.0))),
            30.0
        ));
        assert!(close(
            measured(axis_hold(f64::to_radians(-30.0), &deg(-30.0))),
            30.0
        ));
        assert!(close(
            measured(axis_hold(f64::to_radians(200.0), &deg(200.0))),
            160.0
        ));
        assert!(close(
            measured(axis_hold(f64::to_radians(400.0), &deg(400.0))),
            40.0
        ));
        let name = |t: &str| ValueInput::Name(t.to_owned());
        // A plain number as text stays as typed where it is the angle.
        assert_eq!(
            axis_hold(f64::to_radians(30.0), &name("30")),
            AxisHold::Angle(name("30"))
        );
        assert!(close(
            measured(axis_hold(f64::to_radians(-30.0), &name("-30 deg"))),
            30.0
        ));
        // Formulas of parameters keep driving the direction.
        for (degrees, typed, want) in [
            (30.0, "tilt", "tilt"),
            (-30.0, "tilt", "-(tilt)"),
            (-30.0, "-tilt", "-(-tilt)"),
            (200.0, "tilt * 2", "360 deg - (tilt * 2)"),
            (-200.0, "tilt", "(tilt) + 360 deg"),
            (400.0, "tilt", "(tilt) - 360 deg"),
            (-400.0, "tilt", "-360 deg - (tilt)"),
        ] {
            assert_eq!(
                axis_hold(f64::to_radians(degrees), &name(typed)),
                AxisHold::Angle(name(want)),
                "{degrees} {typed}"
            );
        }
        assert!(check_rotation(f64::NAN).is_err() && check_rotation(-7.0).is_ok());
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
