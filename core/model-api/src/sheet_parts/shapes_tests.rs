// SPDX-License-Identifier: MIT
//! Insert Sheet Parts' geometry without a document (mitcad#5795): the same
//! shape turned and mirrored, gaps closed by the tolerance and no further,
//! duplicates removed, open ends found, and an ellipse carried the drawing's
//! way round.

use mitcad_dxf::{Drawing, Geometry, Point2, Units};
use mitcad_model::ids::EntityUid;
use mitcad_model::profile::{ProfileLoop, ProfileRegion, ProfileSegment, SegmentGeometry};
use mitcad_model::sketch::dxf::DxfRole;
use mitcad_model::topo::SegmentKey;

use super::*;

/// A region of the loops, the first the outline; its segments keyed `c1`,
/// `c2`, … (the keys do not matter here).
fn region(loops: Vec<Vec<SegmentGeometry>>) -> ProfileRegion {
    let mut n = 0;
    ProfileRegion {
        key: "r{c1}".parse().expect("a key"),
        loops: loops
            .into_iter()
            .map(|segments| ProfileLoop {
                segments: segments
                    .into_iter()
                    .map(|geometry| {
                        n += 1;
                        ProfileSegment {
                            key: SegmentKey::closed(EntityUid(n)),
                            geometry,
                        }
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// The closed polygon's sides.
fn sides(points: &[P2]) -> Vec<SegmentGeometry> {
    (0..points.len())
        .map(|i| SegmentGeometry::Line {
            start: points[i],
            end: points[(i + 1) % points.len()],
        })
        .collect()
}

fn circle(center: P2, radius: f64) -> SegmentGeometry {
    SegmentGeometry::Circle {
        center,
        radius,
        start: 0.0,
    }
}

/// A 100 x 50 panel at `at` with a hole of 5 at 20, 10 from its corner,
/// turned a quarter turn left when `turned`.
fn panel(at: P2, turned: bool) -> ProfileRegion {
    let p = |x: f64, y: f64| {
        if turned {
            [at[0] - y, at[1] + x]
        } else {
            [at[0] + x, at[1] + y]
        }
    };
    region(vec![
        sides(&[p(0.0, 0.0), p(100.0, 0.0), p(100.0, 50.0), p(0.0, 50.0)]),
        vec![circle(p(20.0, 10.0), 5.0)],
    ])
}

/// An L of arms 60 and 40, 10 wide, at `at`; mirrored across the y axis
/// when `mirrored`.
fn ell(at: P2, mirrored: bool) -> ProfileRegion {
    let p = |x: f64, y: f64| {
        let x = if mirrored { -x } else { x };
        [at[0] + x, at[1] + y]
    };
    let mut points = vec![
        p(0.0, 0.0),
        p(60.0, 0.0),
        p(60.0, 10.0),
        p(10.0, 10.0),
        p(10.0, 40.0),
        p(0.0, 40.0),
    ];
    if mirrored {
        points.reverse();
    }
    region(vec![sides(&points)])
}

#[test]
fn a_turned_and_moved_panel_is_the_same_shape() {
    let a = panel([0.0, 0.0], false);
    let b = panel([500.0, 300.0], true);
    let placement = same_shape(&a, &b, false, SAME_SHAPE).expect("the same shape");
    assert!(!placement.mirrored);
    // Its hole's centre lands on the other's.
    let hole = placement.apply([20.0, 10.0]);
    assert!(
        distance(hole, [500.0 - 10.0, 300.0 + 20.0]) < 1e-6,
        "{hole:?}"
    );
    // A hole elsewhere is another shape.
    let other = region(vec![
        sides(&[[0.0, 0.0], [100.0, 0.0], [100.0, 50.0], [0.0, 50.0]]),
        vec![circle([30.0, 10.0], 5.0)],
    ]);
    assert_eq!(same_shape(&a, &other, true, SAME_SHAPE), None);
    // As is one a tenth of a millimetre longer.
    let longer = region(vec![
        sides(&[[0.0, 0.0], [100.1, 0.0], [100.1, 50.0], [0.0, 50.0]]),
        vec![circle([20.0, 10.0], 5.0)],
    ]);
    assert_eq!(same_shape(&a, &longer, true, SAME_SHAPE), None);
}

#[test]
fn a_mirrored_part_is_the_same_shape_only_when_mirrors_are_allowed() {
    let a = ell([0.0, 0.0], false);
    let b = ell([200.0, 0.0], true);
    assert_eq!(same_shape(&a, &b, false, SAME_SHAPE), None);
    let placement = same_shape(&a, &b, true, SAME_SHAPE).expect("mirrored");
    assert!(placement.mirrored);
    // The long arm's end lands on the other's.
    let end = placement.apply([60.0, 0.0]);
    assert!(distance(end, [140.0, 0.0]) < 1e-6, "{end:?}");
}

/// A 40 x 20 rectangle of four lines whose last corner is open by `gap`
/// along y, on layer Panel.
fn open_square(gap: f64) -> (Drawing, Vec<DxfRole>) {
    let mut drawing = Drawing::new(Units::Millimeters);
    let line = |a: [f64; 2], b: [f64; 2]| Geometry::Line {
        start: Point2::new(a[0], a[1]),
        end: Point2::new(b[0], b[1]),
    };
    drawing.push("Panel", line([0.0, 0.0], [40.0, 0.0]));
    drawing.push("Panel", line([40.0, 0.0], [40.0, 20.0]));
    drawing.push("Panel", line([40.0, 20.0], [0.0, 20.0]));
    drawing.push("Panel", line([0.0, 20.0], [0.0, gap]));
    let roles = vec![DxfRole::Profile; 4];
    (drawing, roles)
}

#[test]
fn a_gap_closes_up_to_the_tolerance_and_no_further() {
    let (mut drawing, mut roles) = open_square(0.05);
    assert_eq!(close_gaps(&mut drawing, &mut roles, 0.01), 0);
    let open = open_ends(&drawing, &roles);
    assert_eq!(open.len(), 2, "{open:?}");
    for end in &open {
        let nearest = end.nearest.expect("the other end");
        assert!((nearest - 0.05).abs() < 1e-9, "{nearest}");
    }
    assert_eq!(close_gaps(&mut drawing, &mut roles, 0.1), 1);
    assert!(open_ends(&drawing, &roles).is_empty());
    // A line's end moved: no line was added.
    assert_eq!(drawing.entities.len(), 4);
    // Construction geometry is no outline: its ends are not open.
    let (mut drawing, mut roles) = open_square(0.05);
    roles[3] = DxfRole::Construction;
    roles[0] = DxfRole::Construction;
    assert_eq!(close_gaps(&mut drawing, &mut roles, 1.0), 0);
}

#[test]
fn a_curve_drawn_twice_is_kept_once() {
    let (mut drawing, mut roles) = open_square(0.0);
    drawing.push(
        "Panel",
        Geometry::Line {
            start: Point2::new(40.0, 0.0),
            end: Point2::new(0.0, 0.0),
        },
    );
    roles.push(DxfRole::Profile);
    drawing.push(
        "Panel",
        Geometry::Circle {
            center: Point2::new(10.0, 10.0),
            radius: 3.0,
        },
    );
    roles.push(DxfRole::Profile);
    assert_eq!(remove_duplicates(&mut drawing, &mut roles), 1);
    assert_eq!(drawing.entities.len(), 5);
    assert_eq!(roles.len(), 5);
    assert!(open_ends(&drawing, &roles).is_empty());
}

#[test]
fn an_ellipse_taller_than_wide_keeps_its_points() {
    let ellipse = SegmentGeometry::Ellipse {
        center: [10.0, 5.0],
        major_radius: 3.0,
        minor_radius: 8.0,
        rotation: 0.3,
    };
    let entities =
        loops_as_entities(&region(vec![vec![ellipse.clone()]]), [10.0, 5.0]).expect("an ellipse");
    let Geometry::Ellipse {
        center,
        major_axis,
        ratio,
        ..
    } = &entities[0]
    else {
        panic!("{entities:?}");
    };
    assert!(*ratio <= 1.0, "{ratio}");
    assert!((major_axis.length() - 8.0).abs() < 1e-9);
    assert!(center.x.abs() < 1e-12 && center.y.abs() < 1e-12);
    // Each point of the segment lies on the drawing's ellipse.
    let minor = major_axis.perp() * *ratio;
    for p in sample(&ellipse, 12) {
        let q = [p[0] - 10.0, p[1] - 5.0];
        let along = (q[0] * major_axis.x + q[1] * major_axis.y) / major_axis.length().powi(2);
        let across = (q[0] * minor.x + q[1] * minor.y) / minor.length().powi(2);
        assert!(
            (along * along + across * across - 1.0).abs() < 1e-9,
            "{p:?}"
        );
    }
    // A point inside the panel's outline and outside it.
    let outline = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
    assert!(inside([5.0, 5.0], &outline));
    assert!(!inside([15.0, 5.0], &outline));
}

/// The refusal names what was chosen, a profile, and what is made of it, a
/// sheet part, in a full sentence (mitcad#6238); for a hole as for the
/// outline.
#[test]
fn a_closed_spline_is_refused_in_the_command_s_terms() {
    let spline = SegmentGeometry::BSpline {
        degree: 3,
        poles: vec![[2.0, 2.0], [8.0, 2.0], [8.0, 8.0], [2.0, 8.0]],
        weights: Vec::new(),
        knots: vec![0.0, 1.0, 2.0, 3.0, 4.0],
        multiplicities: vec![1; 5],
        periodic: true,
    };
    let square = sides(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]);
    for loops in [vec![vec![spline.clone()]], vec![square, vec![spline]]] {
        assert_eq!(
            loops_as_entities(&region(loops), [0.0, 0.0]).expect_err("a closed spline"),
            "A chosen profile has a closed spline, which its sheet part's own sketch cannot take yet."
        );
    }
}
