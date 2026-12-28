// SPDX-License-Identifier: MIT
//! A Contour Flange's chain with arcs (mitcad#5489), without a kernel: an
//! arc between two lines, tangent to both, is the bend at their corner, the
//! lines' virtual sharp, of the arc's radius; the refusals. The bodies and
//! Flat Patterns are the CLI fixture `sheet_contour_arc` (OCCT).

use super::*;
use std::f64::consts::{FRAC_PI_2, PI};

fn line(a: [f64; 2], b: [f64; 2]) -> g2::Curve2 {
    g2::Curve2::Line { a, b }
}

/// Counter-clockwise about `center` from the angle `start` to `end`.
fn arc(center: [f64; 2], radius: f64, start: f64, end: f64) -> g2::Curve2 {
    g2::Curve2::Arc {
        center,
        radius,
        start,
        end,
    }
}

fn names(n: usize) -> Vec<String> {
    (1..=n).map(|k| format!("c{k}")).collect()
}

fn close(a: [f64; 2], b: [f64; 2]) -> bool {
    g2::dist(a, b) <= 1e-9
}

/// (0, 0) to (40, 0), a quarter arc of radius 10 about (40, 10) to
/// (50, 10), then up to (50, 40).
fn l_with_arc() -> Vec<g2::Curve2> {
    vec![
        line([0.0, 0.0], [40.0, 0.0]),
        arc([40.0, 10.0], 10.0, -FRAC_PI_2, 0.0),
        line([50.0, 10.0], [50.0, 40.0]),
    ]
}

#[test]
fn an_arc_between_two_lines_is_the_bend_at_their_virtual_sharp() {
    let chains = chains_of(&l_with_arc(), &names(3)).unwrap();
    assert_eq!(chains.len(), 1);
    let c = &chains[0];
    assert_eq!(c.points.len(), 3);
    assert!(close(c.points[0], [0.0, 0.0]));
    assert!(close(c.points[1], [50.0, 0.0]), "{:?}", c.points);
    assert!(close(c.points[2], [50.0, 40.0]));
    assert_eq!(c.arcs.len(), 1);
    assert!((c.arcs[0].unwrap() - 10.0).abs() < 1e-12);
}

#[test]
fn the_chain_with_an_arc_runs_either_way_and_keeps_corners_of_two_lines() {
    // Listed from the far end, each curve drawn against the run.
    let backwards = [
        line([50.0, 40.0], [50.0, 10.0]),
        arc([40.0, 10.0], 10.0, -FRAC_PI_2, 0.0),
        line([40.0, 0.0], [0.0, 0.0]),
    ];
    let c = &chains_of(&backwards, &names(3)).unwrap()[0];
    assert!(close(c.points[0], [50.0, 40.0]));
    assert!(close(c.points[1], [50.0, 0.0]));
    assert!(close(c.points[2], [0.0, 0.0]));
    assert_eq!(c.arcs, [Some(10.0)]);
    // A line more at the end: its corner with the last line has no arc.
    let mut more = l_with_arc();
    more.push(line([50.0, 40.0], [80.0, 40.0]));
    let c = &chains_of(&more, &names(4)).unwrap()[0];
    assert_eq!(c.points.len(), 4);
    assert!(close(c.points[2], [50.0, 40.0]));
    assert_eq!(c.arcs, [Some(10.0), None]);
    // Lines alone are as before.
    let lines = [
        line([0.0, 0.0], [40.0, 0.0]),
        line([40.0, 0.0], [40.0, 30.0]),
    ];
    let c = &chains_of(&lines, &names(2)).unwrap()[0];
    assert_eq!(c.points.len(), 3);
    assert_eq!(c.arcs, [None]);
}

#[test]
fn an_arc_at_an_end_two_arcs_in_a_row_and_arcs_off_tangent_are_refused() {
    // The arc first.
    let first = [
        arc([40.0, 10.0], 10.0, -FRAC_PI_2, 0.0),
        line([50.0, 10.0], [50.0, 40.0]),
    ];
    let e = chains_of(&first, &names(2)).unwrap_err();
    assert!(e.contains("ends the contour's chain"), "{e}");
    // Two arcs in a row: a quarter arc on to a second one about (60, 10).
    let two = [
        line([0.0, 0.0], [40.0, 0.0]),
        arc([40.0, 10.0], 10.0, -FRAC_PI_2, 0.0),
        arc([60.0, 10.0], 10.0, PI / 2.0, PI),
        line([60.0, 20.0], [90.0, 20.0]),
    ];
    let e = chains_of(&two, &names(4)).unwrap_err();
    assert!(e.contains("follow each other"), "{e}");
    // An arc joining the lines' ends but not tangent to them: about
    // (50, 0) from (50, 10) to (40, 0).
    let off = [
        line([0.0, 0.0], [40.0, 0.0]),
        arc([50.0, 0.0], 10.0, FRAC_PI_2, PI),
        line([50.0, 10.0], [50.0, 40.0]),
    ];
    let e = chains_of(&off, &names(3)).unwrap_err();
    assert!(e.contains("c2") && e.contains("tangent"), "{e}");
    // The long way round between the same ends: it leaves the first line
    // backwards.
    let long = [
        line([0.0, 0.0], [40.0, 0.0]),
        arc([40.0, 10.0], 10.0, 0.0, 1.5 * PI),
        line([50.0, 10.0], [50.0, 40.0]),
    ];
    assert!(chains_of(&long, &names(3)).is_err());
}

// Tangent Length (mitcad#7307).

/// Rules of the thickness `t` and bend radius 3, the front on the chain.
fn rules(t: f64) -> SheetRulesDef<f64> {
    serde_json::from_value(serde_json::json!({
        "thickness": t, "bend_radius": 3,
        "allowance": {"type": "k_factor", "k": 0.3}, "reference_side": "front",
        "bend_relief": {"type": "round", "width": 1, "depth": 2},
        "corner_relief": {"type": "round", "width": 1, "depth": 2}
    }))
    .expect("rules")
}

/// A contour of the curves `c1` to `c<n>` with `more` fields.
fn contour_def(n: usize, more: serde_json::Value) -> SheetContourDef<f64> {
    let mut def = serde_json::json!({"rules": "F1", "sketch": "F2", "width": 50,
        "curves": names(n)});
    for (key, value) in more.as_object().expect("fields") {
        def[key] = value.clone();
    }
    serde_json::from_value(def).expect("a contour")
}

/// The reported section: (0, 0), (40, 0), (40, 30), (70, 30).
fn z_section() -> Vec<g2::Curve2> {
    vec![
        line([0.0, 0.0], [40.0, 0.0]),
        line([40.0, 0.0], [40.0, 30.0]),
        line([40.0, 30.0], [70.0, 30.0]),
    ]
}

fn finished(curves: &[g2::Curve2], more: serde_json::Value, t: f64) -> Vec<[f64; 2]> {
    let path = chains_of(curves, &names(curves.len())).unwrap().remove(0);
    let d = contour_def(curves.len(), more);
    finished_chain(&d, &rules(t), path).unwrap().points
}

fn all_close(points: &[[f64; 2]], expected: &[[f64; 2]]) {
    assert_eq!(points.len(), expected.len());
    for (p, q) in points.iter().zip(expected) {
        assert!(close(*p, *q), "{points:?}, not {expected:?}");
    }
}

#[test]
fn a_chain_of_tangent_lengths_is_longer_by_the_setbacks_of_its_bends() {
    // Setbacks 3 (the chain inside the first bend) and r + t = 5.
    let tangent = serde_json::json!({"length": "tangent"});
    let expected = [[0.0, 0.0], [43.0, 0.0], [43.0, 38.0], [78.0, 38.0]];
    all_close(&finished(&z_section(), tangent.clone(), 2.0), &expected);
    // Another thickness moves what comes after, the first point stays.
    let expected = [[0.0, 0.0], [43.0, 0.0], [43.0, 37.0], [77.0, 37.0]];
    all_close(&finished(&z_section(), tangent, 1.0), &expected);
    // The material on the left: the setbacks the other way round; centred:
    // 4 at both.
    let left = serde_json::json!({"length": "tangent", "side": "left"});
    let expected = [[0.0, 0.0], [45.0, 0.0], [45.0, 38.0], [78.0, 38.0]];
    all_close(&finished(&z_section(), left, 2.0), &expected);
    let centre = serde_json::json!({"length": "tangent", "side": "center"});
    let expected = [[0.0, 0.0], [44.0, 0.0], [44.0, 38.0], [78.0, 38.0]];
    all_close(&finished(&z_section(), centre, 2.0), &expected);
}

#[test]
fn a_line_of_its_own_reading_changes_that_line_alone() {
    let drawn = [[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [70.0, 30.0]];
    // Virtual Sharp, the default: the chain as drawn.
    all_close(&finished(&z_section(), serde_json::json!({}), 2.0), &drawn);
    let one = serde_json::json!({"lines": [{"curve": "c2", "length": "tangent"}]});
    let expected = [[0.0, 0.0], [40.0, 0.0], [40.0, 38.0], [70.0, 38.0]];
    all_close(&finished(&z_section(), one, 2.0), &expected);
    let but_one = serde_json::json!({"length": "tangent",
        "lines": [{"curve": "c2", "length": "virtual_sharp"}]});
    let expected = [[0.0, 0.0], [43.0, 0.0], [43.0, 30.0], [78.0, 30.0]];
    all_close(&finished(&z_section(), but_one, 2.0), &expected);
}

#[test]
fn the_lines_beside_an_arc_are_tangent_lengths_already() {
    let tangent = serde_json::json!({"length": "tangent"});
    let expected = [[0.0, 0.0], [50.0, 0.0], [50.0, 40.0]];
    all_close(&finished(&l_with_arc(), tangent.clone(), 2.0), &expected);
    // A corner of two lines after it gives its setback, 3, to both.
    let mut more = l_with_arc();
    more.push(line([50.0, 40.0], [20.0, 40.0]));
    let expected = [[0.0, 0.0], [50.0, 0.0], [50.0, 43.0], [17.0, 43.0]];
    all_close(&finished(&more, tangent, 2.0), &expected);
}

#[test]
fn lines_that_turn_back_have_no_corner_to_find() {
    let back = [
        line([0.0, 0.0], [40.0, 0.0]),
        line([40.0, 0.0], [10.0, 0.0]),
    ];
    let path = chains_of(&back, &names(2)).unwrap().remove(0);
    let d = contour_def(2, serde_json::json!({"length": "tangent"}));
    let e = finished_chain(&d, &rules(2.0), path).unwrap_err();
    assert!(
        e.contains("Lines 1 and 2") && e.contains("turn back"),
        "{e}"
    );
}
