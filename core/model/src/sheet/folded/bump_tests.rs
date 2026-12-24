// SPDX-License-Identifier: MIT
//! Bump Bending's hits (mitcad#5823), without a kernel: the count, angle
//! and deviation of a circular turn (the reported 90° turn of 100 mm inside
//! radius with a 2 mm tool), the flats' places on a profile turning either
//! way, a turn along an elliptical arc, and the refusals. The sheets, Flat
//! Patterns, bend tables and DXF are the CLI test `cli.sheet_bump_bend`
//! (OCCT).

use super::*;
use std::f64::consts::{FRAC_PI_2, PI};

fn limits(count: Option<usize>, max_angle: Option<f64>) -> Limits {
    Limits {
        tooling: 2.0,
        min_radius: None,
        count,
        max_angle,
        deviation: 0.5,
    }
}

fn near(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

#[test]
fn the_deviation_of_n_hits_is_the_rounded_corners_bulge() {
    // (100 - 2) (sec(45° / n) - 1): seven hits miss 0.5 mm, eight pass.
    let seven = circular_deviation(100.0, 2.0, FRAC_PI_2, 7);
    let eight = circular_deviation(100.0, 2.0, FRAC_PI_2, 8);
    assert!(near(seven, 0.620, 5e-4), "{seven}");
    assert!(near(eight, 0.474, 5e-4), "{eight}");
    assert!(near(eight, 98.0 * (1.0 / (PI / 32.0).cos() - 1.0), 1e-12));
}

#[test]
fn automatic_takes_the_fewest_hits_within_the_deviation_and_the_angle_cap() {
    let plan = plan_circular(100.0, FRAC_PI_2, &limits(None, None)).unwrap();
    assert_eq!(plan.count, 8);
    assert!(near(plan.angle.to_degrees(), 11.25, 1e-9));
    assert!(plan.deviation <= 0.5);
    // A 10° cap: nine hits of 10°.
    let capped = plan_circular(100.0, FRAC_PI_2, &limits(None, Some(10f64.to_radians()))).unwrap();
    assert_eq!(capped.count, 9);
    assert!(near(capped.angle.to_degrees(), 10.0, 1e-9));
    // The sign of the turn is kept.
    let back = plan_circular(100.0, -FRAC_PI_2, &limits(None, None)).unwrap();
    assert_eq!(back.count, 8);
    assert!(near(back.angle.to_degrees(), -11.25, 1e-9));
}

#[test]
fn manual_keeps_its_count_and_its_deviation() {
    let nine = plan_circular(100.0, FRAC_PI_2, &limits(Some(9), None)).unwrap();
    assert_eq!(nine.count, 9);
    assert!(near(nine.angle.to_degrees(), 10.0, 1e-9));
    assert!(near(
        nine.deviation,
        98.0 * (1.0 / 5f64.to_radians().cos() - 1.0),
        1e-12
    ));
    // Past the Maximum Deviation Manual still makes its count.
    let three = plan_circular(100.0, FRAC_PI_2, &limits(Some(3), None)).unwrap();
    assert_eq!(three.count, 3);
    assert!(three.deviation > 0.5);
}

#[test]
fn the_tooling_limits_are_refused_in_words() {
    let mut below = limits(None, None);
    below.min_radius = Some(3.0);
    let e = plan_circular(100.0, FRAC_PI_2, &below).unwrap_err();
    assert!(e.contains("Minimum Inside Radius"), "{e}");
    let mut large = limits(None, None);
    large.tooling = 100.0;
    let e = plan_circular(100.0, FRAC_PI_2, &large).unwrap_err();
    assert!(
        e.contains("not smaller than the turn's Inside Radius"),
        "{e}"
    );
    let e = plan_circular(100.0, PI, &limits(None, None)).unwrap_err();
    assert!(e.contains("180 degrees"), "{e}");
    let mut tight = limits(None, Some(1e-4));
    tight.deviation = 0.5;
    let e = plan_circular(100.0, FRAC_PI_2, &tight).unwrap_err();
    assert!(e.contains("no number of bends"), "{e}");
}

/// The reported section: 200 along x, a quarter arc of radius 100 about
/// (200, 100) turning left, then 200 up; `flip` mirrors it in the x axis
/// (turning right).
fn quarter(flip: bool) -> Turn {
    let y = |v: f64| if flip { -v } else { v };
    Turn {
        before: [[0.0, 0.0], [200.0, 0.0]],
        after: [[300.0, y(100.0)], [300.0, y(300.0)]],
        target: Target::Arc {
            center: [200.0, y(100.0)],
            radius: 100.0,
        },
    }
}

#[test]
fn nine_hits_put_their_flats_tangent_to_the_inside_at_equal_steps() {
    for flip in [false, true] {
        let made = facet(&quarter(flip), 0.0, &limits(Some(9), None)).unwrap();
        assert_eq!(made.plan.count, 9);
        assert_eq!(made.corners.len(), 9);
        // The first virtual sharp on the wall before, 100 tan(5°) past
        // where the arc began; the last on the wall after.
        let first = made.corners[0];
        assert!(near(
            first[0],
            200.0 + 100.0 * 5f64.to_radians().tan(),
            1e-9
        ));
        assert!(near(first[1], 0.0, 1e-9));
        let last = made.corners[8];
        assert!(near(last[0], 300.0, 1e-9), "{last:?}");
        // Every flat 2 (100 - 2) tan(5°) on the inside.
        let gap = 2.0 * 98.0 * 5f64.to_radians().tan();
        assert!(near(gap, 17.1478, 1e-4));
        let (lo, hi) = made.flats.unwrap();
        assert!(near(lo, gap, 1e-9) && near(hi, gap, 1e-9), "{lo} {hi}");
        // Every flat tangent to the inside circle: its virtual sharps
        // 100 sec(5°) from the centre.
        let center = [200.0, if flip { -100.0 } else { 100.0 }];
        for corner in &made.corners {
            let r = g2::dist(*corner, center);
            assert!(near(r, 100.0 / 5f64.to_radians().cos(), 1e-9), "{r}");
        }
        // The formed section starts and ends where the arc does and lies
        // outside it by at most the deviation.
        assert!(g2::dist(made.formed[0], [200.0, 0.0]) < 1e-9);
        let bulge = made
            .formed
            .iter()
            .map(|p| g2::dist(*p, center) - 100.0)
            .fold(0.0, f64::max);
        assert!(near(bulge, made.plan.deviation, 1e-9), "{bulge}");
    }
}

#[test]
fn the_inside_of_a_turn_towards_the_material_lies_a_thickness_in() {
    // The drawn arc is the outside (radius 102 for 2 mm): the inside is
    // 100, the same eight hits as the bend of 100 inside radius.
    let mut turn = quarter(false);
    turn.target = Target::Arc {
        center: [200.0, 100.0],
        radius: 102.0,
    };
    turn.before = [[0.0, -2.0], [200.0, -2.0]];
    turn.after = [[302.0, 100.0], [302.0, 300.0]];
    let made = facet(&turn, 2.0, &limits(None, None)).unwrap();
    assert_eq!(made.plan.count, 8);
    assert!(near(
        made.plan.deviation,
        circular_deviation(100.0, 2.0, FRAC_PI_2, 8),
        1e-12
    ));
}

#[test]
fn a_curve_is_measured_like_the_arc_it_is() {
    // The quarter arc as a curve: the deviation is measured, and comes out
    // as computed.
    let mut turn = quarter(false);
    turn.target = Target::Curve {
        curve: g2::Curve2::Arc {
            center: [200.0, 100.0],
            radius: 100.0,
            start: -FRAC_PI_2,
            end: 0.0,
        },
        from: -FRAC_PI_2,
        to: 0.0,
    };
    let made = facet(&turn, 0.0, &limits(Some(8), None)).unwrap();
    let computed = circular_deviation(100.0, 2.0, FRAC_PI_2, 8);
    assert!(
        near(made.plan.deviation, computed, 1e-3),
        "{}",
        made.plan.deviation
    );
    let auto = facet(&turn, 0.0, &limits(None, None)).unwrap();
    assert_eq!(auto.plan.count, 8);
}

#[test]
fn an_elliptical_turn_takes_hits_where_its_tangent_turns_equally() {
    // A quarter ellipse 100 by 60 about (200, 60) from (200, 0) to
    // (300, 60), tangent to the lines beside it.
    let ellipse = g2::Curve2::EllipticalArc {
        center: [200.0, 60.0],
        major: 100.0,
        minor: 60.0,
        rotation: 0.0,
        start: -FRAC_PI_2,
        end: 0.0,
    };
    let turn = Turn {
        before: [[0.0, 0.0], [200.0, 0.0]],
        after: [[300.0, 60.0], [300.0, 260.0]],
        target: Target::Curve {
            curve: ellipse,
            from: -FRAC_PI_2,
            to: 0.0,
        },
    };
    let made = facet(&turn, 0.0, &limits(None, None)).unwrap();
    assert!(made.plan.deviation <= 0.5);
    assert!(made.plan.count >= 2);
    assert_eq!(made.corners.len(), made.plan.count);
    assert!(near(
        made.plan.angle * made.plan.count as f64,
        FRAC_PI_2,
        1e-12
    ));
    // The flats differ along a curve whose curvature does.
    let (lo, hi) = made.flats.unwrap();
    assert!(hi - lo > 1e-3, "{lo} {hi}");
    // More hits, a closer fit.
    let few = facet(&turn, 0.0, &limits(Some(3), None)).unwrap();
    let many = facet(&turn, 0.0, &limits(Some(12), None)).unwrap();
    assert!(many.plan.deviation < few.plan.deviation);
}

#[test]
fn a_profile_is_one_chain_of_lines_with_curves_between_them() {
    let line = |a: P2, b: P2| g2::Curve2::Line { a, b };
    let arc = g2::Curve2::Arc {
        center: [200.0, 100.0],
        radius: 100.0,
        start: -FRAC_PI_2,
        end: 0.0,
    };
    // Listed from the far end, each drawn against the run.
    let backwards = [
        line([300.0, 300.0], [300.0, 100.0]),
        arc.clone(),
        line([200.0, 0.0], [0.0, 0.0]),
    ];
    let pieces = chain_of(&backwards).unwrap();
    assert_eq!(pieces.len(), 3);
    assert_eq!(pieces[0], Piece::Line([300.0, 300.0], [300.0, 100.0]));
    let (points, inside, turns) = faceted_chain(&pieces, &limits(Some(9), None), &|_| 0.0).unwrap();
    assert_eq!(turns.len(), 1);
    assert_eq!(points.len(), 11);
    assert_eq!(inside, vec![Some(2.0); 9]);
    assert!(turns[0].plan.angle < 0.0, "turning right as it runs");
    // A curve at an end, two in a row, lines only and a gap are refused.
    let e = chain_of(&[arc.clone(), line([300.0, 100.0], [300.0, 300.0])]).unwrap_err();
    assert!(e.contains("ends in a curve"), "{e}");
    let lines = [
        line([0.0, 0.0], [10.0, 0.0]),
        line([10.0, 0.0], [10.0, 10.0]),
    ];
    let e = faceted_chain(&chain_of(&lines).unwrap(), &limits(None, None), &|_| 0.0).unwrap_err();
    assert!(e.contains("no curve between two lines"), "{e}");
    let apart = [
        line([0.0, 0.0], [10.0, 0.0]),
        line([20.0, 0.0], [30.0, 0.0]),
    ];
    assert!(chain_of(&apart).unwrap_err().contains("not joined"));
    // An arc off tangent to its lines.
    let off = [
        line([0.0, 0.0], [200.0, 0.0]),
        g2::Curve2::Arc {
            center: [300.0, 0.0],
            radius: 100.0,
            start: FRAC_PI_2,
            end: PI,
        },
        line([300.0, 100.0], [300.0, 300.0]),
    ];
    let pieces = chain_of(&off).unwrap();
    let mut curve = quarter(false);
    let Piece::Curve { curve: c, from, to } = pieces[1].clone() else {
        panic!("a curve")
    };
    curve.target = Target::Curve { curve: c, from, to };
    let e = facet(&curve, 0.0, &limits(None, None)).unwrap_err();
    assert!(e.contains("tangent"), "{e}");
}

#[test]
fn tight_turns_and_values_are_refused_in_words() {
    // The walls run on past where the arc began, so a short wall still
    // takes the hits; a tool as large as the turn does not.
    let mut turn = quarter(false);
    turn.before = [[199.0, 0.0], [200.0, 0.0]];
    assert!(facet(&turn, 0.0, &limits(Some(2), None)).is_ok());
    let mut large = limits(Some(2), None);
    large.tooling = 120.0;
    let e = facet(&turn, 0.0, &large).unwrap_err();
    assert!(e.contains("Tooling Radius"), "{e}");
    // A drawn arc no larger than the thickness on its inside.
    turn.target = Target::Arc {
        center: [200.0, 100.0],
        radius: 1.5,
    };
    let e = facet(&turn, 2.0, &limits(None, None)).unwrap_err();
    assert!(e.contains("no inside radius"), "{e}");
    use crate::features::sheet_bump::values_refusal;
    assert!(
        values_refusal(None, None, None, Some(2.5), None, None)
            .unwrap()
            .contains("whole number")
    );
    assert!(
        values_refusal(None, Some(0.0), None, None, None, None)
            .unwrap()
            .contains("Tooling Radius")
    );
    assert!(
        values_refusal(None, None, None, None, Some(PI), None)
            .unwrap()
            .contains("Maximum Angle per Bend")
    );
    assert!(
        values_refusal(None, None, None, None, None, Some(0.0))
            .unwrap()
            .contains("Maximum Deviation")
    );
    assert_eq!(
        values_refusal(
            Some(800.0),
            Some(2.0),
            Some(1.0),
            Some(9.0),
            None,
            Some(0.5)
        ),
        None
    );
}

/// A replaced bend's seam along `y` from 0 to 700 at `x = 0`, the bend on
/// `x > 0`, a rectangular bend relief 2 wide and 3 deep beside each end
/// (mitcad#6029); nine hits of the 2 mm tool on a 100 mm turn put the first
/// hit `98 tan(5°)` past the old seam.
fn nine_hits_reach() -> f64 {
    98.0 * 5f64.to_radians().tan()
}

const SPAN: f64 = 700.0;

/// The `x` of the outlines' corners: the old seam's line and the reliefs'
/// backs.
const CORNERS: &[f64] = &[0.0, -3.0];

fn in_slot(p: P2) -> bool {
    (-2.0..=0.0).contains(&p[1]) || (SPAN..=SPAN + 2.0).contains(&p[1])
}

#[test]
fn a_relief_at_the_edge_is_filled_in_where_nothing_lies_beside_the_hits() {
    // A flange on part of an 800 mm edge at Edge: the panel's edge is the
    // old seam's line (x = 0), its reliefs 3 deep notches beside the ends.
    let reach = nine_hits_reach();
    // (Points within 1e-7 of the outline count as material, as
    // `flat::contains` has them: the refill ends on the outline itself.)
    let inside = |p: P2| p[0] <= 1e-7 && !(in_slot(p) && p[0] >= -3.0);
    let start = end_relief(&inside, (0.0, false), reach, (2.0, 3.0), CORNERS).unwrap();
    let ([x0, y0], [x1, y1]) = start.refill.unwrap();
    assert_eq!((x0, y0, x1, y1), (-3.0, -2.0, 0.0, 0.0));
    assert!(!start.cut, "nothing beside the first hit's end");
    let end = end_relief(&inside, (SPAN, true), reach, (2.0, 3.0), CORNERS).unwrap();
    let ([_, y0], [x1, y1]) = end.refill.unwrap();
    assert_eq!((y0, x1, y1), (SPAN, 0.0, SPAN + 2.0));
    assert!(!end.cut);
    // Many hits leave the first one closer than the relief's depth: the
    // notch is filled in up to where its relief begins, which is cut.
    let close = 2.0;
    let near_hit = end_relief(&inside, (0.0, false), close, (2.0, 3.0), CORNERS).unwrap();
    let (_, [x1, _]) = near_hit.refill.unwrap();
    assert!(near(x1, close - 3.0, 1e-12), "{x1}");
    assert!(near_hit.cut);
}

#[test]
fn a_relief_beside_a_bend_set_into_the_sheet_moves_to_the_first_hit() {
    // A flange set 100 mm into the sheet: the panel goes on beside the
    // bend's ends to its edge (x = 100); its relief slots run from 3 behind
    // the old seam out through that edge.
    let reach = nine_hits_reach();
    let inside = |p: P2| {
        p[0] <= 100.0
            && !(in_slot(p) && p[0] >= -3.0)
            && !((0.0..=SPAN).contains(&p[1]) && p[0] > 0.0)
    };
    for (end, upper, band) in [(0.0, false, (-2.0, 0.0)), (SPAN, true, (SPAN, SPAN + 2.0))] {
        let made = end_relief(&inside, (end, upper), reach, (2.0, 3.0), CORNERS).unwrap();
        let ([x0, y0], [x1, y1]) = made.refill.unwrap();
        assert_eq!((x0, y0, y1), (-3.0, band.0, band.1));
        assert!(near(x1, reach - 3.0, 1e-12), "{x1}");
        assert!(made.cut, "the relief is cut 3 behind the first hit");
    }
    // No relief was cut (none beside the end yet): nothing to fill in, the
    // hit's relief is cut.
    let whole = |p: P2| p[0] <= 100.0 && !((0.0..=SPAN).contains(&p[1]) && p[0] > 0.0);
    let made = end_relief(&whole, (0.0, false), reach, (2.0, 3.0), CORNERS).unwrap();
    assert_eq!(made.refill, None);
    assert!(made.cut);
}

#[test]
fn a_bend_over_its_walls_whole_edge_takes_no_relief() {
    // Nothing beside the ends: the wall ends where the bend does.
    let inside = |p: P2| p[0] <= 0.0 && (0.0..=SPAN).contains(&p[1]);
    let reach = nine_hits_reach();
    assert_eq!(
        end_relief(&inside, (0.0, false), reach, (2.0, 3.0), CORNERS),
        None
    );
    assert_eq!(
        end_relief(&inside, (SPAN, true), reach, (2.0, 3.0), CORNERS),
        None
    );
}
