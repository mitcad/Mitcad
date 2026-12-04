// SPDX-License-Identifier: MIT
//! A Contour Flange's cross-section on an edge (mitcad#3127): its chain
//! put in order from the edge, and its bends and walls, without a kernel.
//! The bodies, the Flat Pattern and the refusals on a real sheet are the
//! CLI fixture `sheet_contour_flange` and the model tests of
//! `core/model-tests/sheet` (`sheet_contour_flange_tests.rs`).

use super::*;
use std::f64::consts::FRAC_PI_2;

/// Rules of thickness 1 and bend radius 1.
fn rules() -> SheetRulesDef<f64> {
    serde_json::from_value(serde_json::json!({
        "thickness": 1, "bend_radius": 1,
        "allowance": {"type": "k_factor", "k": 0.44}, "reference_side": "front",
        "bend_relief": {"type": "round", "width": 1, "depth": 2},
        "corner_relief": {"type": "round", "width": 1, "depth": 2}
    }))
    .expect("rules")
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9
}

#[test]
fn the_chain_runs_from_the_edge_whatever_order_its_lines_are_listed_in() {
    // Up 20 from the edge, then 15 outwards; the second line listed first
    // and drawn backwards.
    let lines = [([15.0, 20.0], [0.0, 20.0]), ([0.0, 0.0], [0.0, 20.0])];
    let points = ordered(&lines, [0.0, 0.0]).expect("one open chain");
    assert_eq!(points, vec![[0.0, 0.0], [0.0, 20.0], [15.0, 20.0]]);
}

#[test]
fn a_disconnected_branching_or_closed_chain_is_refused_in_words() {
    let up = ([0.0, 0.0], [0.0, 20.0]);
    let out = ([0.0, 20.0], [15.0, 20.0]);
    let apart = ([30.0, 30.0], [40.0, 30.0]);
    let e = ordered(&[up, out, apart], [0.0, 0.0]).expect_err("a line apart");
    assert!(e.contains("not joined end to end"), "{e}");
    let other = ([0.0, 20.0], [-15.0, 20.0]);
    let e = ordered(&[up, out, other], [0.0, 0.0]).expect_err("a branch");
    assert!(e.contains("branch"), "{e}");
    let back = ([15.0, 20.0], [0.0, 0.0]);
    let e = ordered(&[up, out, back], [0.0, 0.0]).expect_err("closed");
    assert!(e.contains("closed"), "{e}");
}

#[test]
fn a_chain_on_the_front_is_inside_its_first_bend_up_and_outside_the_next() {
    // Up from the front (towards the front: negative), then outwards over
    // the wall's top (towards the back: positive), r = t = 1: the first
    // bend's inner setback 1, the second's outer 2.
    let (built, position) =
        steps(&[-FRAC_PI_2, 0.0], &[20.0, 15.0], false, None, &rules()).expect("two bends");
    assert_eq!(position, SheetPosition::Outside);
    assert_eq!(built.len(), 2);
    assert!(close(built[0].angle, -FRAC_PI_2) && close(built[1].angle, FRAC_PI_2));
    assert!(close(built[0].radius, 1.0) && close(built[1].radius, 1.0));
    assert!(close(built[0].wall, 17.0), "{}", built[0].wall);
    assert!(close(built[1].wall, 13.0), "{}", built[1].wall);
}

#[test]
fn a_chain_on_the_back_takes_the_other_setbacks() {
    let (built, position) =
        steps(&[-FRAC_PI_2, 0.0], &[20.0, 15.0], true, None, &rules()).expect("two bends");
    assert_eq!(position, SheetPosition::Inside);
    assert!(close(built[0].wall, 17.0), "{}", built[0].wall);
    assert!(close(built[1].wall, 14.0), "{}", built[1].wall);
    // Its own radius 2: setbacks 3 and 2.
    let (built, _) =
        steps(&[-FRAC_PI_2, 0.0], &[20.0, 15.0], true, Some(2.0), &rules()).expect("radius 2");
    assert!(close(built[0].radius, 2.0));
    assert!(close(built[0].wall, 15.0), "{}", built[0].wall);
    assert!(close(built[1].wall, 13.0), "{}", built[1].wall);
}

#[test]
fn sections_without_a_bend_or_too_short_are_refused_in_words() {
    let e = steps(&[0.0], &[20.0], false, None, &rules()).expect_err("no bend at the edge");
    assert!(e.contains("runs on in the plane of the face"), "{e}");
    let e = steps(
        &[-FRAC_PI_2, -FRAC_PI_2],
        &[20.0, 15.0],
        false,
        None,
        &rules(),
    )
    .expect_err("two lines in one");
    assert!(e.contains("run on in one line"), "{e}");
    let e = steps(&[-FRAC_PI_2, 0.0], &[20.0, 1.5], false, None, &rules())
        .expect_err("a line shorter than its setback");
    assert!(e.contains("too short"), "{e}");
    let e = steps(
        &[-FRAC_PI_2, FRAC_PI_2],
        &[20.0, 15.0],
        false,
        None,
        &rules(),
    )
    .expect_err("folded back");
    assert!(e.contains("folds back"), "{e}");
}

#[test]
fn offsets_between_limits_on_the_edge() {
    let o = offsets_between(10.0, 70.0, 100.0).expect("inside the edge");
    assert!(close(o.start, 10.0) && close(o.end, 30.0));
    // Within the tolerance of an end: at the end.
    let o = offsets_between(-1e-4, 100.0 + 1e-4, 100.0).expect("the whole edge");
    assert!(close(o.start, 0.0) && close(o.end, 0.0));
    let e = offsets_between(-5.0, 50.0, 100.0).expect_err("past the start");
    assert!(e.contains("runs past an end"), "{e}");
    let e = offsets_between(50.0, 50.0, 100.0).expect_err("no width");
    assert!(e.contains("leave no width"), "{e}");
}
