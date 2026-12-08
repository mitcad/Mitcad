// SPDX-License-Identifier: MIT
//! A profile region's exact area and centre (mitcad#3714, GitHub
//! mitcad/Mitcad#1288: the `profiles` query measures on the region's
//! curves) agree with the arrangement's own, which integrates along the
//! same curves: a slot with a circle as its hole, an ellipse, half an
//! ellipse, a cubic spline closed by a line and a quarter circle as a
//! rational spline.

use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI};

use super::EntityUid;
use super::geometry::{Curve2, Nurbs, P2};
use super::regions::{RegionCurve, regions};

fn curve(id: u32, curve: Curve2) -> RegionCurve {
    RegionCurve::new(EntityUid(id), curve)
}

fn line(id: u32, a: P2, b: P2) -> RegionCurve {
    curve(id, Curve2::Line { a, b })
}

/// Every region's measure on its profile against the arrangement's, to a
/// part in ten million (the arrangement integrates between its own sample points); `count` regions.
fn agree(curves: &[RegionCurve], count: usize) {
    let found = regions(curves);
    assert_eq!(found.len(), count);
    for region in &found {
        let (area, centre) = region.profile.area_and_centre();
        let key = &region.profile.key;
        let scale = region.area.abs().max(1.0);
        assert!(
            (area - region.area).abs() <= 1e-7 * scale,
            "{key}: {area} against {}",
            region.area
        );
        for i in 0..2 {
            assert!(
                (centre[i] - region.centroid[i]).abs() <= 1e-7 * (1.0 + region.centroid[i].abs()),
                "{key}: {centre:?} against {:?}",
                region.centroid
            );
        }
    }
}

#[test]
fn a_slot_with_a_hole() {
    let (length, r) = (190.001, 4.2857 / 2.0);
    let curves = vec![
        line(1, [0.0, -r], [length, -r]),
        curve(
            2,
            Curve2::Arc {
                center: [length, 0.0],
                radius: r,
                start: -FRAC_PI_2,
                end: FRAC_PI_2,
            },
        ),
        line(3, [0.0, r], [length, r]),
        curve(
            4,
            Curve2::Arc {
                center: [0.0, 0.0],
                radius: r,
                start: FRAC_PI_2,
                end: 3.0 * FRAC_PI_2,
            },
        ),
        curve(
            5,
            Curve2::Circle {
                center: [100.0, 0.5],
                radius: 1.0,
                start: 0.0,
            },
        ),
    ];
    agree(&curves, 2);
    let slot = regions(&curves)
        .into_iter()
        .find(|region| region.profile.loops.len() == 2)
        .expect("the slot with its hole");
    let expected = length * 2.0 * r + PI * r * r - PI;
    assert!((slot.profile.area_and_centre().0 - expected).abs() < 1e-9 * expected);
}

#[test]
fn ellipses() {
    agree(
        &[curve(
            1,
            Curve2::Ellipse {
                center: [3.0, -2.0],
                major: 6.0,
                minor: 2.5,
                rotation: 0.7,
            },
        )],
        1,
    );
    let (s, c) = 0.7_f64.sin_cos();
    agree(
        &[
            curve(
                1,
                Curve2::EllipticalArc {
                    center: [3.0, -2.0],
                    major: 6.0,
                    minor: 2.5,
                    rotation: 0.7,
                    start: 0.0,
                    end: PI,
                },
            ),
            line(
                2,
                [3.0 - 6.0 * c, -2.0 - 6.0 * s],
                [3.0 + 6.0 * c, -2.0 + 6.0 * s],
            ),
        ],
        1,
    );
}

#[test]
fn splines() {
    let cubic = Nurbs {
        degree: 3,
        control: vec![[0.0, 0.0], [1.0, 3.0], [3.0, 3.0], [4.0, 0.0]],
        weights: Vec::new(),
        knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
    };
    agree(
        &[
            curve(1, Curve2::Nurbs(cubic)),
            line(2, [0.0, 0.0], [4.0, 0.0]),
        ],
        1,
    );
    let quarter = Nurbs {
        degree: 2,
        control: vec![[3.0, 0.0], [3.0, 3.0], [0.0, 3.0]],
        weights: vec![1.0, FRAC_1_SQRT_2, 1.0],
        knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
    };
    let curves = [
        line(1, [0.0, 0.0], [3.0, 0.0]),
        curve(2, Curve2::Nurbs(quarter)),
        line(3, [0.0, 3.0], [0.0, 0.0]),
    ];
    agree(&curves, 1);
    let (area, centre) = regions(&curves)[0].profile.area_and_centre();
    assert!((area - PI * 9.0 / 4.0).abs() < 1e-9);
    let off = 4.0 / PI;
    assert!((centre[0] - off).abs() < 1e-9 && (centre[1] - off).abs() < 1e-9);
}
