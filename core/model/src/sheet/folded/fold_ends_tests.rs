// SPDX-License-Identifier: MIT
//! How a fold's bend runs on past an end of its line (mitcad#4595), on
//! panels given in the swapped operation frame (`[v, u]`: along the line,
//! then across it, the moving side positive), the line at `u = 0` ending at
//! `v = 10`, the bend's reach `u = -4..4`.

use super::*;

const TANGENT: f64 = -4.0;
const FAR: f64 = 4.0;

/// A region of the corners `(u, v)`, counter-clockwise in the operation
/// frame, given in the swapped frame.
fn swapped(corners: &[[f64; 2]]) -> MaterialRegion {
    let points: Vec<[f64; 2]> = corners.iter().rev().map(|p| [p[1], p[0]]).collect();
    polygon(FeatureUid(0), 1, &points).expect("region")
}

#[test]
fn a_line_along_an_edge_has_no_material_on_one_side() {
    // Across the panel (and across a window over most of it): material on
    // both sides.
    let across = [swapped(&[
        [-5.0, 0.0],
        [5.0, 0.0],
        [5.0, 10.0],
        [-5.0, 10.0],
    ])];
    assert_eq!(no_material_beside(&across, 10.0), Ok(None));
    let window = [MaterialRegion {
        loops: vec![
            across[0].loops[0].clone(),
            swapped(&[[-3.0, 0.5], [-3.0, 9.5], [3.0, 9.5], [3.0, 0.5]]).loops[0].clone(),
        ],
    }];
    assert_eq!(no_material_beside(&window, 10.0), Ok(None));
    // Along the panel's edge, its material on the fixed side only; along
    // the other edge, on the moving side only.
    let fixed = [swapped(&[
        [-5.0, 0.0],
        [0.0, 0.0],
        [0.0, 10.0],
        [-5.0, 10.0],
    ])];
    let refusal = no_material_beside(&fixed, 10.0).expect("probed");
    assert!(refusal.is_some_and(|r| r.contains("moving side")));
    let moving = [swapped(&[[0.0, 0.0], [5.0, 0.0], [5.0, 10.0], [0.0, 10.0]])];
    let refusal = no_material_beside(&moving, 10.0).expect("probed");
    assert!(refusal.is_some_and(|r| r.contains("fixed side")));
}

#[test]
fn a_bend_runs_on_to_an_oblique_edge_and_no_further() {
    // The end on an edge from (5, 12) to (-5, 8): past it the material
    // within reach narrows to the edge's crossing of the far tangent line
    // at v = 11.6, and nothing comes into reach again.
    let panel = [swapped(&[
        [-5.0, 0.0],
        [5.0, 0.0],
        [5.0, 12.0],
        [-5.0, 8.0],
    ])];
    assert_eq!(
        run_on(&panel, 10.0, 1.0, TANGENT, FAR),
        Ok(RunOn::Through(None))
    );
}

#[test]
fn a_bend_stops_halfway_to_another_wall_in_its_reach() {
    // Past the end, a slice of the moving side within reach to v = 14,
    // then no material until another wall across the line at v = 20: the
    // bend runs on to v = 14 and its extent ends halfway, at v = 17.
    let panel = [
        swapped(&[
            [-5.0, 0.0],
            [5.0, 0.0],
            [5.0, 14.0],
            [3.0, 14.0],
            [3.0, 10.0],
            [-5.0, 10.0],
        ]),
        swapped(&[[-5.0, 20.0], [5.0, 20.0], [5.0, 25.0], [-5.0, 25.0]]),
    ];
    assert_eq!(
        run_on(&panel, 10.0, 1.0, TANGENT, FAR),
        Ok(RunOn::Through(Some(7.0)))
    );
    // From the line's other end, outward the other way: nothing past it.
    assert_eq!(
        run_on(&panel, 0.0, -1.0, TANGENT, FAR),
        Ok(RunOn::Through(None))
    );
}

#[test]
fn a_bend_tears_from_material_that_runs_on_across_the_line() {
    // Past the end, the fixed side runs on beside a slot (u -5..-1) and
    // then across the line's continuation (v 20..30) before the outline
    // closes across the bend: the bend ends at the line's end, torn.
    let panel = [swapped(&[
        [-5.0, 0.0],
        [5.0, 0.0],
        [5.0, 10.0],
        [-1.0, 10.0],
        [-1.0, 20.0],
        [5.0, 20.0],
        [5.0, 30.0],
        [-5.0, 30.0],
    ])];
    assert_eq!(run_on(&panel, 10.0, 1.0, TANGENT, FAR), Ok(RunOn::Tear));
}

/// The ends of the tool's line of the fold's slot `slot`.
fn line_of(tool: &MaterialRegion, slot: u32) -> Option<([f64; 2], [f64; 2])> {
    let curve = generated(FeatureUid(0), slot).curve;
    tool.loops
        .iter()
        .flat_map(|l| &l.edges)
        .find(|e| e.piece.curve == curve)
        .map(|e| e.curve.ends().expect("ends"))
}

#[test]
fn the_moving_tool_takes_all_past_the_bend_and_keeps_its_seam_line() {
    // No end stops short: the rectangle past the far tangent line.
    let plain = moving_tool(
        FeatureUid(0),
        0,
        TANGENT,
        FAR,
        -100.0,
        100.0,
        -50.0,
        60.0,
        None,
        None,
    )
    .expect("tool");
    assert_eq!(
        plain,
        rectangle(FeatureUid(0), 50, [FAR, -50.0], [100.0, 60.0]).expect("rectangle")
    );
    // Torn past v = 10 (the material past it from 10.5), stopping at -2
    // at the start: the seam line runs from v = 10 to v = -2, the line
    // across the continuation on the fixed side at v = 10.5 and v = -2.
    let tool = moving_tool(
        FeatureUid(0),
        0,
        TANGENT,
        FAR,
        -100.0,
        100.0,
        -50.0,
        60.0,
        Some([-2.0, -2.0]),
        Some([10.0, 10.5]),
    )
    .expect("tool");
    assert_eq!(line_of(&tool, SEAM), Some(([FAR, 10.0], [FAR, -2.0])));
    assert_eq!(line_of(&tool, 55), Some(([-100.0, 10.5], [TANGENT, 10.5])));
    assert_eq!(line_of(&tool, 57), Some(([FAR, 10.5], [FAR, 10.0])));
    assert_eq!(line_of(&tool, 60), Some(([TANGENT, -2.0], [-100.0, -2.0])));
    // No line of no length where the material past the bend starts at
    // its end.
    assert_eq!(line_of(&tool, 58), None);
}
