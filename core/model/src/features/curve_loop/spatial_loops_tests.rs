// SPDX-License-Identifier: MIT
//! The closed flat profiles of a 3D sketch out of its sketch plane
//! (mitcad#7383): which loops are offered, and what each is taken by.

use mitcad_model_base::curves::curve_ends;

use super::*;

const SKETCH: FeatureUid = FeatureUid(7);

fn line(id: u32, start: [f64; 3], end: [f64; 3]) -> (EntityUid, Curve3) {
    (EntityUid(id), Curve3::Line { start, end })
}

/// A circle in the plane of `normal` through its centre.
fn circle(id: u32, center: [f64; 3], normal: [f64; 3], radius: f64) -> (EntityUid, Curve3) {
    let normal = unit(normal).expect("a normal");
    let x_axis = unit(cross(normal, [0.0, 1.0, 0.0])).expect("not along y");
    (
        EntityUid(id),
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major: radius,
            minor: radius,
            start: 0.0,
            end: std::f64::consts::TAU,
            closed: true,
        },
    )
}

/// The lines round `corners`, the first numbered `id`.
fn outline(id: u32, corners: &[[f64; 3]]) -> Vec<(EntityUid, Curve3)> {
    (0..corners.len())
        .map(|k| {
            line(
                id + u32::try_from(k).unwrap(),
                corners[k],
                corners[(k + 1) % corners.len()],
            )
        })
        .collect()
}

fn found(curves: &[(EntityUid, Curve3)]) -> Vec<SpatialLoop> {
    // The curves in the sketch plane, XY.
    let in_plane = curves
        .iter()
        .filter(|(_, c)| path::samples(c).iter().all(|p| p[2] == 0.0))
        .map(|(id, _)| *id)
        .collect();
    Reader::new(SKETCH, SketchFrame::XY, curves.iter().cloned()).loops(&in_plane)
}

/// Each profile's curves, sorted, and its area.
fn listed(loops: &[SpatialLoop]) -> Vec<(Vec<u32>, f64)> {
    loops
        .iter()
        .map(|l| {
            let mut ids: Vec<u32> = l.curves.curves.iter().map(|id| id.0).collect();
            ids.sort_unstable();
            (ids, l.region.area_and_centre().0)
        })
        .collect()
}

fn assert_listed(loops: &[SpatialLoop], expected: &[(&[u32], f64)]) {
    let mut have = listed(loops);
    have.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    assert_eq!(have.len(), expected.len(), "{have:?}");
    for ((ids, area), (want, size)) in have.iter().zip(expected) {
        assert_eq!(ids, want, "{have:?}");
        assert!((area - size).abs() < 1e-6 * size, "{area} against {size}");
    }
}

/// The reported outline: a triangle standing on a line of the sketch plane.
/// Without its base, or with a corner that does not close, it is none.
#[test]
fn a_triangle_leaning_out_of_the_sketch_plane_is_a_profile_only_when_it_closes() {
    let corners = [[0.0, 0.0, 0.0], [30.0, 0.0, 0.0], [15.0, 15.0, 12.0]];
    let triangle = outline(1, &corners);
    let loops = found(&triangle);
    assert_listed(&loops, &[(&[1, 2, 3], 15.0 * 369.0_f64.sqrt())]);
    assert!(loops[0].curves.portions.is_empty() && !loops[0].curves.chain);
    // Along the plane's normal nearer the sketch's.
    let normal = loops[0].frame.normal();
    let length = 369.0_f64.sqrt();
    for (have, want) in normal.iter().zip([0.0, -12.0 / length, 15.0 / length]) {
        assert!((have - want).abs() < 1e-9, "{normal:?}");
    }
    // The base missing.
    assert!(found(&triangle[1..]).is_empty());
    // An end that passes the corner by in depth.
    let mut open = triangle;
    open[2] = line(3, [15.0, 15.0, 13.0], [0.0, 0.0, 0.0]);
    assert!(found(&open).is_empty());
}

/// Loops in several planes of one sketch are each a profile; one in the
/// sketch plane is the sketch's own region and a twisted one is none.
#[test]
fn each_flat_loop_is_a_profile_in_its_own_plane() {
    let mut curves = outline(
        1,
        &[
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
        ],
    );
    // Parallel to the sketch plane, with a hole.
    curves.extend(outline(
        5,
        &[
            [0.0, 0.0, 20.0],
            [10.0, 0.0, 20.0],
            [10.0, 10.0, 20.0],
            [0.0, 10.0, 20.0],
        ],
    ));
    curves.push(circle(9, [5.0, 5.0, 20.0], [0.0, 0.0, 1.0], 2.0));
    // Upright, on an edge of the first.
    curves.extend([
        line(10, [10.0, 0.0, 0.0], [10.0, 5.0, 8.0]),
        line(11, [10.0, 5.0, 8.0], [10.0, 10.0, 0.0]),
    ]);
    // Twisted.
    curves.extend(outline(
        12,
        &[
            [40.0, 0.0, 0.0],
            [50.0, 0.0, 3.0],
            [50.0, 10.0, 0.0],
            [40.0, 10.0, 5.0],
        ],
    ));
    let hole = std::f64::consts::PI * 4.0;
    assert_listed(
        &found(&curves),
        &[
            (&[2, 10, 11], 40.0),
            (&[5, 6, 7, 8, 9], 100.0 - hole),
            (&[9], hole),
        ],
    );
}

/// Two areas that share a line are each taken by the curves that bound
/// them; the two sides of a chord across a circle, bound by the same
/// curves, also by the part of the circle to keep. Loops that cross are
/// each a profile whole.
#[test]
fn shared_cut_and_crossing_curves_give_whole_areas() {
    // In the plane y = 0.
    let at = |x: f64, z: f64| [x, 0.0, z];
    let square = outline(
        1,
        &[at(0.0, 5.0), at(10.0, 5.0), at(10.0, 15.0), at(0.0, 15.0)],
    );
    let mut curves = square.clone();
    curves.push(line(5, at(0.0, 9.0), at(10.0, 9.0)));
    let loops = found(&curves);
    assert_listed(&loops, &[(&[1, 2, 4, 5], 40.0), (&[2, 3, 4, 5], 60.0)]);
    assert!(loops.iter().all(|l| l.curves.portions.is_empty()));
    // The chord of 120 degrees.
    let disc = circle(1, [0.0, 0.0, 20.0], [1.0, 0.0, 1.0], 5.0);
    let Curve3::Conic { center, x_axis, .. } = &disc.1 else {
        panic!("a circle");
    };
    let end = |side: f64| {
        let across = 5.0 * 0.75_f64.sqrt() * side;
        let on: [f64; 3] = std::array::from_fn(|k| center[k] + 2.5 * x_axis[k]);
        [on[0], on[1] + across, on[2]]
    };
    let curves = [disc.clone(), line(2, end(-1.0), end(1.0))];
    let loops = found(&curves);
    let turn = std::f64::consts::TAU / 3.0;
    let cap = 12.5 * (turn - turn.sin());
    let rest = 25.0 * std::f64::consts::PI - cap;
    assert_listed(&loops, &[(&[1, 2], cap), (&[1, 2], rest)]);
    assert_ne!(loops[0].key, loops[1].key);
    let reader = Reader::new(SKETCH, SketchFrame::XY, curves.iter().cloned());
    for l in &loops {
        let cut: Vec<u32> = l.curves.portions.iter().map(|p| p.curve.0).collect();
        assert_eq!(cut, [1]);
        // An edited feature's own profile is found again among them.
        let (_, areas) = reader.read(&l.curves).expect("a profile");
        let same: Vec<_> = loops
            .iter()
            .filter(|o| same_area(&o.region, &areas[0]))
            .collect();
        assert_eq!(same, [l]);
    }
    // Two squares that overlap.
    let mut curves = square;
    curves.extend(outline(
        5,
        &[at(6.0, 8.0), at(20.0, 8.0), at(20.0, 12.0), at(6.0, 12.0)],
    ));
    assert_listed(
        &found(&curves),
        &[(&[1, 2, 3, 4], 100.0), (&[5, 6, 7, 8], 56.0)],
    );
}

/// Far from the origin, small, and with a bent curve: a half disc of an
/// arc and its chord.
#[test]
fn a_half_disc_far_from_the_origin_is_a_profile() {
    let center = [1000.0, -2000.0, 500.0];
    let normal = unit([1.0, 0.0, 1.0]).unwrap();
    let x_axis = [0.0, 1.0, 0.0];
    let radius = 0.8;
    let arc = Curve3::Conic {
        center,
        normal,
        x_axis,
        major: radius,
        minor: radius,
        start: 0.0,
        end: std::f64::consts::PI,
        closed: false,
    };
    let (start, end) = curve_ends(&arc).unwrap();
    let curves = [line(1, end, start), (EntityUid(2), arc)];
    let half = std::f64::consts::PI * radius * radius / 2.0;
    assert_listed(&found(&curves), &[(&[1, 2], half)]);
}
