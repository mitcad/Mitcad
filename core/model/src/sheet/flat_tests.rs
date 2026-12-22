// SPDX-License-Identifier: MIT
//! The bends' tangent lines a Flat Pattern drawing shows (mitcad#5719):
//! only where material lies on both their sides, each once, on a blank of
//! 100 x 40 with a square hole from (40, 10) to (60, 30).

use super::*;
use crate::ids::FeatureUid;
use crate::sheet::folded::{polygon, rectangle};

fn line(start: [f64; 2], end: [f64; 2]) -> FlatLine {
    FlatLine { start, end }
}

fn blank() -> Vec<MaterialRegion> {
    let mut region = rectangle(FeatureUid(3), 0, [0.0, 0.0], [100.0, 40.0]).unwrap();
    let hole = polygon(
        FeatureUid(4),
        0,
        &[[40.0, 10.0], [40.0, 30.0], [60.0, 30.0], [60.0, 10.0]],
    )
    .unwrap();
    region.loops.push(hole.loops[0].clone());
    vec![region]
}

/// A line from `a` to `b` (either way, within 1e-9 mm) among `lines`.
fn has(lines: &[FlatLine], a: [f64; 2], b: [f64; 2]) -> bool {
    let near = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) <= 1e-9;
    lines
        .iter()
        .any(|l| (near(l.start, a) && near(l.end, b)) || (near(l.start, b) && near(l.end, a)))
}

#[test]
fn tangent_lines_run_only_inside_the_material_each_once() {
    let regions = blank();
    let lines = [
        // Across the blank clear of the hole: whole.
        line([20.0, 0.0], [20.0, 40.0]),
        // The same line the other way (two bends meeting there): once.
        line([20.0, 40.0], [20.0, 0.0]),
        // Across the hole: the pieces on either side of it.
        line([50.0, 0.0], [50.0, 40.0]),
        // Along the outline: none.
        line([0.0, 0.0], [0.0, 40.0]),
        // Along the hole's bottom edge for 40 to 60: the pieces beside it.
        line([0.0, 10.0], [100.0, 10.0]),
        // Running out past the outline: the pieces on the material.
        line([-10.0, 20.0], [110.0, 20.0]),
    ];
    let drawn = interior_lines(&regions, &lines);
    assert_eq!(drawn.len(), 7, "{drawn:?}");
    for (a, b) in [
        ([20.0, 0.0], [20.0, 40.0]),
        ([50.0, 0.0], [50.0, 10.0]),
        ([50.0, 30.0], [50.0, 40.0]),
        ([0.0, 10.0], [40.0, 10.0]),
        ([60.0, 10.0], [100.0, 10.0]),
        ([0.0, 20.0], [40.0, 20.0]),
        ([60.0, 20.0], [100.0, 20.0]),
    ] {
        assert!(has(&drawn, a, b), "{a:?} to {b:?}: {drawn:?}");
    }
    // A line of no length, or none, draws nothing.
    assert!(interior_lines(&regions, &[line([20.0, 5.0], [20.0, 5.0])]).is_empty());
    assert!(interior_lines(&regions, &[]).is_empty());
}
