// SPDX-License-Identifier: MIT
//! Profile regions where a circle touches an ellipse (mitcad#3744, GitHub
//! mitcad/Mitcad#1304). The intersection of the two stopped anywhere
//! along the stretch where they are within the tolerance of each other, so
//! at the contact vertex their directions differed by more than the
//! arrangement takes as touching: the pieces leaving it on one side were
//! sorted the wrong way round, and the areas on both sides of the contact
//! were lost. The contact is now one vertex at the point where the curves'
//! tangents are parallel, and two crossings close together are each found.
//!
//! - The first figure: a circle inside an ellipse, touching it off its
//!   axes: the disc and the ellipse with the disc as its hole.
//! - The second: a circle touching the ellipse's upper outline from inside
//!   and crossing its lower one, a rectangle across its left end: six
//!   areas, the ellipse's rest on either side of the circle two of them.
//! - Each also with the circle a little apart, crossing shallowly, and
//!   within the tolerance either way, and with the curves in reverse order.

use std::f64::consts::PI;

use super::EntityUid;
use super::geometry::{Curve2, P2, dot, norm, sub};
use super::regions::{Region, RegionCurve, deep_point, regions};

/// The areas the regions should cover.
enum Shape {
    Ellipse {
        center: P2,
        major: f64,
        minor: f64,
        rotation: f64,
    },
    Circle {
        center: P2,
        radius: f64,
    },
}

impl Shape {
    fn curve(&self) -> Curve2 {
        match *self {
            Self::Ellipse {
                center,
                major,
                minor,
                rotation,
            } => Curve2::Ellipse {
                center,
                major,
                minor,
                rotation,
            },
            Self::Circle { center, radius } => Curve2::Circle {
                center,
                radius,
                start: 0.0,
            },
        }
    }

    fn area(&self) -> f64 {
        match *self {
            Self::Ellipse { major, minor, .. } => PI * major * minor,
            Self::Circle { radius, .. } => PI * radius * radius,
        }
    }

    fn contains(&self, p: P2) -> bool {
        match *self {
            Self::Ellipse {
                center,
                major,
                minor,
                rotation,
            } => {
                let (s, c) = rotation.sin_cos();
                let q = sub(p, center);
                let (x, y) = (dot(q, [c, s]) / major, dot(q, [-s, c]) / minor);
                x * x + y * y < 1.0
            }
            Self::Circle { center, radius } => norm(sub(p, center)) < radius,
        }
    }
}

/// A circle of `radius` inside `ellipse`, its centre on the inward normal
/// at the ellipse's parameter `t`, `radius + off` from the ellipse there:
/// touching it for `off` 0, apart by `off` above, poking out by `-off`
/// below (when the ellipse bends less there than the circle).
fn circle_at(ellipse: &Shape, t: f64, radius: f64, off: f64) -> Shape {
    let [p, d, _] = ellipse.curve().eval(t);
    let n = [-d[1] / norm(d), d[0] / norm(d)];
    let r = radius + off;
    Shape::Circle {
        center: [p[0] + r * n[0], p[1] + r * n[1]],
        radius,
    }
}

fn keys(regions: &[Region]) -> Vec<String> {
    regions.iter().map(|r| r.profile.key.to_string()).collect()
}

/// The regions of `curves`, in their order and in reverse: `count` of
/// them, the same in both orders, none a sliver, and each shape's area
/// the sum of those of the regions inside it (no area missing, none
/// covered twice).
fn check(curves: &[RegionCurve], shapes: &[Shape], count: usize) -> Vec<Region> {
    let mut reversed = curves.to_vec();
    reversed.reverse();
    let first = regions(curves);
    for found in [regions(curves), regions(&reversed)] {
        assert_eq!(found.len(), count, "{:?}", keys(&found));
        assert_eq!(keys(&found), keys(&first));
        let inside: Vec<P2> = found
            .iter()
            .map(|r| {
                deep_point(&r.outline, &r.holes, r.centroid)
                    .unwrap_or_else(|| panic!("{} has no inside", r.profile.key))
            })
            .collect();
        for region in &found {
            assert!(
                region.area > 1e-3,
                "{} is a sliver: {}",
                region.profile.key,
                region.area
            );
        }
        for shape in shapes {
            let covered: f64 = found
                .iter()
                .zip(&inside)
                .filter(|(_, p)| shape.contains(**p))
                .map(|(r, _)| r.area)
                .sum();
            assert!(
                (covered - shape.area()).abs() <= 1e-6 * shape.area(),
                "{covered} of {} covered: {:?}",
                shape.area(),
                keys(&found)
            );
        }
    }
    first
}

/// The first figure: an ellipse tilted by 0.3 (radii 20 and 10) and a
/// circle of radius 4 inside it (less than the ellipse's least radius of
/// curvature, 5) at the ellipse's parameter 2.2, its upper left, `off` as
/// [`circle_at`] takes it. The ellipse is c1 and the circle c2, or the
/// other way round.
fn first_figure(off: f64, ellipse_first: bool) -> (Vec<RegionCurve>, [Shape; 2]) {
    let ellipse = Shape::Ellipse {
        center: [5.0, -3.0],
        major: 20.0,
        minor: 10.0,
        rotation: 0.3,
    };
    let circle = circle_at(&ellipse, 2.2, 4.0, off);
    let (e, c) = if ellipse_first { (1, 2) } else { (2, 1) };
    let curves = vec![
        RegionCurve::new(EntityUid(e), ellipse.curve()),
        RegionCurve::new(EntityUid(c), circle.curve()),
    ];
    (curves, [ellipse, circle])
}

#[test]
fn a_circle_touching_an_ellipse_inside_off_its_axes_is_a_disc_and_a_hole() {
    // Touching, and within the tolerance (1e-6 mm) of touching from
    // either side: the contact is one point, the ellipse's area with the
    // disc as its hole (open at the point) and the disc.
    for off in [0.0, 1e-8, -1e-8, 5e-7, -5e-7] {
        for ellipse_first in [true, false] {
            let (curves, shapes) = first_figure(off, ellipse_first);
            let found = check(&curves, &shapes, 2);
            assert_eq!(
                keys(&found),
                ["r{c1[c2,c2]}", "r{c2[c1,c1]}"],
                "{off} {ellipse_first}"
            );
            let ring = if ellipse_first { &found[0] } else { &found[1] };
            assert_eq!(ring.profile.loops.len(), 2, "the disc is a hole");
            assert!((ring.area - PI * (200.0 - 16.0)).abs() < 1e-6);
        }
    }
}

#[test]
fn a_circle_apart_from_an_ellipse_or_poking_out_of_it() {
    for ellipse_first in [true, false] {
        // Apart by 0.05 mm: the two closed curves, the disc a hole.
        let (curves, shapes) = first_figure(0.05, ellipse_first);
        let found = check(&curves, &shapes, 2);
        assert_eq!(keys(&found), ["r{c1}", "r{c2}"]);
        // Out by 0.05 mm: crossing twice 1.4 mm apart, the disc's part
        // inside, the ellipse's rest and the small lens outside.
        let (curves, shapes) = first_figure(-0.05, ellipse_first);
        check(&curves, &shapes, 3);
    }
}
