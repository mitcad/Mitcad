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
