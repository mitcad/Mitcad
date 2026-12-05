// SPDX-License-Identifier: MIT
//! Construction planes, axes and points as sketch references (mitcad#3238):
//! the curves Project and Intersect make of a datum on a sketch's plane.
//!
//! - Project of a point: the point, which the projection then puts
//!   orthogonally onto the plane.
//! - Project of an axis: a guide line [`GUIDE_LENGTH`] long along the
//!   axis's direction in the plane, centred where the axis's origin falls
//!   on the plane; a point there when the axis is normal to the plane.
//! - Intersect of a plane: a guide line [`GUIDE_LENGTH`] long along the line
//!   where the plane crosses the sketch's plane, centred at the point of it
//!   nearest the plane's origin. Parallel planes and the sketch's own plane
//!   have no such line and are refused.
//! - Intersect of an axis: the point where it crosses the plane.
//!
//! The curves are in the coordinates of the sketch's component, as the
//! sketch's frame is; a datum of another component is moved there first
//! ([`placed`]). A linked projection makes them again from the datum
//! whenever the sketch is evaluated, so that the guides follow edits to the
//! construction feature.

use std::fmt;

use crate::datum::{ANGULAR, Datum, DatumAxis, DatumPlane, DatumPoint, LINEAR, OriginDatum};
use crate::ids::FeatureUid;
use crate::kernel::Curve3;
use crate::profile::SketchFrame;
use crate::transform::Transform;
use mitcad_vec3::{add, cross, dot, norm, scale, sub, unit_above};

/// How long a guide line of an axis or a plane is, mm: the size a
/// construction axis or plane is drawn at with nothing to measure.
pub const GUIDE_LENGTH: f64 = 100.0;

/// The construction plane, axis or point a projection follows: an origin
/// datum (`xy`, `x`, `origin`, …) or a construction feature's (`F5`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DatumSource {
    Origin(OriginDatum),
    Feature(FeatureUid),
}

impl DatumSource {
    /// `xy`, `origin` or `F5`; None for other text.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        OriginDatum::parse(text)
            .map(Self::Origin)
            .or_else(|| text.parse::<FeatureUid>().ok().map(Self::Feature))
    }

    /// The construction feature; None for an origin datum.
    pub fn feature(self) -> Option<FeatureUid> {
        match self {
            Self::Origin(_) => None,
            Self::Feature(uid) => Some(uid),
        }
    }
}

impl fmt::Display for DatumSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Origin(origin) => f.write_str(origin.id()),
            Self::Feature(uid) => uid.fmt(f),
        }
    }
}

/// Why a datum gives no curves on a sketch's plane, in plain words (no
/// names, ids or coordinates: callers add the datum's name for agents).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DatumRefusal {
    /// Project of a plane: it has no curve of its own to project.
    PlaneProjected,
    /// Intersect of a point: it does not cross the plane.
    PointIntersected,
    /// Intersect of a plane parallel to the sketch's.
    ParallelPlane,
    /// Intersect of the sketch's own plane (or one on it).
    SamePlane,
    /// Intersect of an axis parallel to the sketch's plane, off it.
    ParallelAxis,
    /// Intersect of an axis lying in the sketch's plane.
    AxisInPlane,
}

impl DatumRefusal {
    pub fn message(self) -> &'static str {
        match self {
            Self::PlaneProjected => {
                "a construction plane is not projected: use Intersect for the line where it \
                 crosses the sketch's plane"
            }
            Self::PointIntersected => {
                "a construction point does not cross the sketch's plane: use Project to place it \
                 on the plane"
            }
            Self::ParallelPlane => {
                "the construction plane is parallel to the sketch's plane, so they do not cross \
                 in a line"
            }
            Self::SamePlane => {
                "the construction plane lies on the sketch's plane, so there is no single line \
                 where they cross"
            }
            Self::ParallelAxis => {
                "the construction axis is parallel to the sketch's plane, so it does not cross it"
            }
            Self::AxisInPlane => {
                "the construction axis lies in the sketch's plane, so there is no single point \
                 where it crosses it: use Project for a guide line along it"
            }
        }
    }
}

impl fmt::Display for DatumRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

/// A datum moved by a rigid motion (from another component's coordinates
/// into the sketch's).
pub fn placed(datum: Datum, t: &Transform) -> Datum {
    match datum {
        Datum::Plane(p) => Datum::Plane(DatumPlane {
            origin: t.apply_point(p.origin),
            x_axis: t.apply_vector(p.x_axis),
            y_axis: t.apply_vector(p.y_axis),
        }),
        Datum::Axis(a) => Datum::Axis(DatumAxis {
            origin: t.apply_point(a.origin),
            direction: t.apply_vector(a.direction),
        }),
        Datum::Point(p) => Datum::Point(DatumPoint {
            point: t.apply_point(p.point),
        }),
    }
}

/// The curves of `datum` on the sketch's plane (`frame`): Project's
/// (`section` false) or Intersect's (`section` true), as the module
/// documentation describes them; in the coordinates of `frame`.
pub fn datum_curves(
    datum: &Datum,
    frame: &SketchFrame,
    section: bool,
) -> Result<Vec<Curve3>, DatumRefusal> {
    let normal = frame.normal();
    let on_plane = |p: [f64; 3]| sub(p, scale(normal, dot(sub(p, frame.origin), normal)));
    match (datum, section) {
        (Datum::Point(point), false) => Ok(vec![Curve3::Point(on_plane(point.point))]),
        (Datum::Point(_), true) => Err(DatumRefusal::PointIntersected),
        (Datum::Plane(_), false) => Err(DatumRefusal::PlaneProjected),
        (Datum::Axis(axis), false) => {
            let center = on_plane(axis.origin);
            // The axis's direction in the plane; none when it is normal to
            // the plane, which it then crosses at one point.
            let along = sub(axis.direction, scale(normal, dot(axis.direction, normal)));
            Ok(vec![match unit_above(along, ANGULAR) {
                Some(along) => guide(center, along),
                None => Curve3::Point(center),
            }])
        }
        (Datum::Axis(axis), true) => {
            let across = dot(axis.direction, normal);
            let height = dot(sub(axis.origin, frame.origin), normal);
            if across.abs() <= ANGULAR {
                return Err(if height.abs() <= LINEAR {
                    DatumRefusal::AxisInPlane
                } else {
                    DatumRefusal::ParallelAxis
                });
            }
            let at = add(axis.origin, scale(axis.direction, -height / across));
            Ok(vec![Curve3::Point(on_plane(at))])
        }
        (Datum::Plane(plane), true) => {
            let other = cross(plane.x_axis, plane.y_axis);
            let line = cross(normal, other);
            let Some(along) = unit_above(line, ANGULAR) else {
                let apart = dot(sub(plane.origin, frame.origin), normal);
                return Err(if apart.abs() <= LINEAR {
                    DatumRefusal::SamePlane
                } else {
                    DatumRefusal::ParallelPlane
                });
            };
            // A point on both planes: from the sketch's origin, along the
            // sketch's plane at right angles to the line, to the other
            // plane.
            let toward = cross(along, normal);
            let reach = dot(toward, other);
            let gap = dot(sub(plane.origin, frame.origin), other);
            let on_both = add(frame.origin, scale(toward, gap / reach));
            // The guide's middle: the point of the line nearest the plane's
            // origin, so that it stays where the plane is.
            let center = add(
                on_both,
                scale(along, dot(sub(plane.origin, on_both), along)),
            );
            Ok(vec![guide(center, along)])
        }
    }
}

/// A guide line [`GUIDE_LENGTH`] long through `center` along the unit
/// direction `along`.
fn guide(center: [f64; 3], along: [f64; 3]) -> Curve3 {
    let half = scale(along, GUIDE_LENGTH / 2.0);
    Curve3::Line {
        start: sub(center, half),
        end: add(center, half),
    }
}

/// Whether a curve of [`datum_curves`] is a guide line, which a sketch
/// keeps as construction geometry (it bounds no profile).
pub fn is_guide(curve: &Curve3) -> bool {
    matches!(curve, Curve3::Line { start, end } if norm(sub(*end, *start)) > LINEAR)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xy_at(z: f64) -> SketchFrame {
        SketchFrame {
            origin: [0.0, 0.0, z],
            x_axis: [1.0, 0.0, 0.0],
            y_axis: [0.0, 1.0, 0.0],
        }
    }

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        norm(sub(a, b)) < 1e-9
    }

    fn line(curves: &[Curve3]) -> ([f64; 3], [f64; 3]) {
        match curves {
            [Curve3::Line { start, end }] => (*start, *end),
            other => panic!("one line expected, got {other:?}"),
        }
    }

    fn point(curves: &[Curve3]) -> [f64; 3] {
        match curves {
            [Curve3::Point(p)] => *p,
            other => panic!("one point expected, got {other:?}"),
        }
    }

    #[test]
    fn a_point_off_the_plane_is_projected_orthogonally() {
        let datum = Datum::Point(DatumPoint {
            point: [3.0, 4.0, 25.0],
        });
        let at = point(&datum_curves(&datum, &xy_at(5.0), false).unwrap());
        assert!(close(at, [3.0, 4.0, 5.0]), "{at:?}");
        assert_eq!(
            datum_curves(&datum, &xy_at(5.0), true),
            Err(DatumRefusal::PointIntersected)
        );
    }

    #[test]
    fn an_oblique_axis_is_a_guide_line_along_its_direction_in_the_plane() {
        let s = 0.5f64.sqrt();
        let datum = Datum::Axis(DatumAxis {
            origin: [10.0, 0.0, 30.0],
            direction: [s, 0.0, s],
        });
        let curves = datum_curves(&datum, &xy_at(0.0), false).unwrap();
        let (start, end) = line(&curves);
        assert!(close(start, [-40.0, 0.0, 0.0]), "{start:?}");
        assert!(close(end, [60.0, 0.0, 0.0]), "{end:?}");
        assert!(is_guide(&curves[0]));
    }

    #[test]
    fn an_axis_normal_to_the_plane_is_a_point() {
        let datum = Datum::Axis(DatumAxis {
            origin: [7.0, -2.0, 40.0],
            direction: [0.0, 0.0, -1.0],
        });
        let at = point(&datum_curves(&datum, &xy_at(12.0), false).unwrap());
        assert!(close(at, [7.0, -2.0, 12.0]), "{at:?}");
    }

    #[test]
    fn an_axis_is_intersected_where_it_crosses_the_plane() {
        let s = 0.5f64.sqrt();
        let datum = Datum::Axis(DatumAxis {
            origin: [0.0, 0.0, 0.0],
            direction: [s, 0.0, s],
        });
        let at = point(&datum_curves(&datum, &xy_at(10.0), true).unwrap());
        assert!(close(at, [10.0, 0.0, 10.0]), "{at:?}");
        let flat = Datum::Axis(DatumAxis {
            origin: [0.0, 0.0, 3.0],
            direction: [1.0, 0.0, 0.0],
        });
        assert_eq!(
            datum_curves(&flat, &xy_at(10.0), true),
            Err(DatumRefusal::ParallelAxis)
        );
        assert_eq!(
            datum_curves(&flat, &xy_at(3.0), true),
            Err(DatumRefusal::AxisInPlane)
        );
    }

    #[test]
    fn a_crossing_plane_is_a_guide_along_the_line_where_the_planes_meet() {
        // A plane through x = 20 tilted 45 degrees about the y axis: it
        // crosses z = 0 along the line x = 20.
        let s = 0.5f64.sqrt();
        let datum = Datum::Plane(DatumPlane {
            origin: [20.0, 7.0, 0.0],
            x_axis: [s, 0.0, s],
            y_axis: [0.0, 1.0, 0.0],
        });
        let curves = datum_curves(&datum, &xy_at(0.0), true).unwrap();
        let (start, end) = line(&curves);
        let (low, high) = if start[1] < end[1] {
            (start, end)
        } else {
            (end, start)
        };
        assert!(close(low, [20.0, -43.0, 0.0]), "{low:?}");
        assert!(close(high, [20.0, 57.0, 0.0]), "{high:?}");
        assert!(is_guide(&curves[0]));
        // On a sketch plane above the origin plane the line moves with it.
        let (start, end) = line(&datum_curves(&datum, &xy_at(10.0), true).unwrap());
        assert!((start[0] - 30.0).abs() < 1e-9 && (end[0] - 30.0).abs() < 1e-9);
        assert!((start[2] - 10.0).abs() < 1e-9 && (end[2] - 10.0).abs() < 1e-9);
        assert_eq!(
            datum_curves(&datum, &xy_at(0.0), false),
            Err(DatumRefusal::PlaneProjected)
        );
    }

    #[test]
    fn parallel_and_coincident_planes_have_no_line() {
        let parallel = Datum::Plane(DatumPlane {
            origin: [0.0, 0.0, 15.0],
            x_axis: [1.0, 0.0, 0.0],
            y_axis: [0.0, 1.0, 0.0],
        });
        assert_eq!(
            datum_curves(&parallel, &xy_at(0.0), true),
            Err(DatumRefusal::ParallelPlane)
        );
        assert_eq!(
            datum_curves(&parallel, &xy_at(15.0), true),
            Err(DatumRefusal::SamePlane)
        );
    }

    #[test]
    fn a_datum_source_reads_origin_datums_and_features() {
        assert_eq!(
            DatumSource::parse("xy"),
            Some(DatumSource::Origin(OriginDatum::Xy))
        );
        let feature = DatumSource::parse("F5").unwrap();
        assert_eq!(feature.to_string(), "F5");
        assert!(feature.feature().is_some());
        assert_eq!(DatumSource::parse("F5.b0"), None);
    }
}
