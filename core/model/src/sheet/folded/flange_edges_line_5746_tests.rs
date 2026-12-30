// SPDX-License-Identifier: MIT
//! A flange on edges that go on from each other in a line (mitcad#5746):
//! a straight side of a face split in two pieces is one edge of the
//! flange, its run, with no corner between the pieces; a real corner, edges
//! in one line on two panels and the refusal of edges that leave a corner
//! the same way stay as they were. On a synthetic sheet with no kernel; the
//! walls themselves are checked with OCCT by the CLI fixture
//! `cli.sheet_flange_edges_line`.

use super::*;
use std::f64::consts::FRAC_PI_2;

fn uid(text: &str) -> FeatureUid {
    text.parse().unwrap()
}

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

fn panel(slot: u32) -> PanelId {
    PanelId {
        feature: uid("F3"),
        slot,
    }
}

fn curve(panel: u32, side: u32) -> SheetCurveId {
    SheetCurveId::Generated {
        feature: uid("F3"),
        slot: 10 * panel + side,
    }
}

/// Side `side` of panel `slot`.
fn side(slot: u32, side: u32) -> BoundaryRef {
    BoundaryRef {
        panel: panel(slot),
        curve: curve(slot, side),
        piece: None,
        range: None,
        at: None,
    }
}

/// The frame of the plane through `origin` with the axes `x_axis` and
/// `y_axis`.
fn frame(origin: V3, x_axis: V3, y_axis: V3) -> SketchFrame {
    SketchFrame {
        origin,
        x_axis,
        y_axis,
    }
}

/// The plane z = 0.
fn xy() -> SketchFrame {
    frame([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0])
}

/// Panel `slot` on `frame`, its outline the polygon `corners`
/// (counter-clockwise), its side `i + 1` from corner `i` to the next.
fn polygon(slot: u32, frame: SketchFrame, corners: &[[f64; 2]]) -> SheetPatch {
    let n = corners.len();
    let region = MaterialRegion::from_legacy(&SheetRegion {
        loops: vec![SheetLoop {
            segments: (0..n)
                .map(|i| SheetSegment {
                    id: curve(slot, i as u32 + 1),
                    geometry: SegmentGeometry::Line {
                        start: corners[i],
                        end: corners[(i + 1) % n],
                    },
                })
                .collect(),
        }],
    })
    .unwrap();
    SheetPatch {
        domain: SheetDomainRef::Panel(panel(slot)),
        regions: vec![region],
        embedding: SheetEmbedding::Plane {
            front_frame: frame,
            front_to_back_sign: MaterialParity::Positive,
        },
    }
}

/// A sheet of the panels `charts`, no bends, joins or gaps.
fn sheet(charts: Vec<SheetPatch>) -> SheetState {
    SheetState {
        schema: 2,
        algorithm: ALGORITHM_VERSION,
        body: BodyUid::new(uid("F3"), 0),
        owner: crate::ids::ComponentUid::ROOT,
        shape_generation: String::new(),
        rules: uid("F1"),
        rules_version: String::new(),
        panels: Vec::new(),
        charts,
        bends: Vec::new(),
        joins: Vec::new(),
        opened: Vec::new(),
        opened_panels: Vec::new(),
        lineage: Vec::new(),
        overlays: Vec::new(),
        gaps: Vec::new(),
        invalidated: None,
        cut_walls: Vec::new(),
        copiers: Vec::new(),
        blockers: Vec::new(),
        approximation: None,
    }
}

/// A 40 x 20 plate on z = 0 whose side y = 0 is split at x = 20: sides 1
/// (x 0 to 20) and 2 (x 20 to 40) on one line, 3 the end x = 40.
fn split_plate() -> SheetPatch {
    polygon(
        0,
        xy(),
        &[
            [0.0, 0.0],
            [20.0, 0.0],
            [40.0, 0.0],
            [40.0, 20.0],
            [0.0, 20.0],
        ],
    )
}

fn close(a: V3, b: V3) -> bool {
    norm(sub(a, b)) < 1e-9
}

#[test]
fn pieces_of_a_split_side_are_one_run_along_the_whole_side() {
    let state = sheet(vec![split_plate()]);
    let (left, right, end) = (side(0, 1), side(0, 2), side(0, 3));
    // The two pieces are one run, in their order along the line, whatever
    // the list's order; the end is an edge of its own.
    assert_eq!(
        runs(&state, &[&left, &right, &end]),
        vec![vec![0, 1], vec![2]]
    );
    assert_eq!(
        runs(&state, &[&right, &end, &left]),
        vec![vec![2, 0], vec![1]]
    );
    // Pieces that do not touch stay apart: the end and the first piece.
    assert_eq!(runs(&state, &[&left, &end]), vec![vec![0], vec![1]]);
    // The run's frame is the whole side's, as on a plate whose side y = 0
    // is one edge.
    let run = edge_frame(&state, &[&left, &right]).unwrap();
    let whole = sheet(vec![polygon(
        0,
        xy(),
        &[[0.0, 0.0], [40.0, 0.0], [40.0, 20.0], [0.0, 20.0]],
    )]);
    let one = port_frame(&whole, &side(0, 1)).unwrap();
    assert!((run.width - 40.0).abs() < 1e-9, "{}", run.width);
    assert!((one.width - run.width).abs() < 1e-9);
    for (a, b) in [
        (run.origin, one.origin),
        (run.e, one.e),
        (run.m, one.m),
        (run.n, one.n),
    ] {
        assert!(close(a, b), "{a:?} {b:?}");
    }
    let ends = EdgeEnds::of_run(&state, &[&left, &right]).unwrap();
    assert!(
        ends.points.iter().any(|p| close(*p, [0.0; 3]))
            && ends.points.iter().any(|p| close(*p, [40.0, 0.0, 0.0])),
        "{:?}",
        ends.points
    );
}

#[test]
fn a_split_side_makes_no_corner_and_its_real_corner_stays() {
    let state = sheet(vec![split_plate()]);
    let (left, right, end) = (side(0, 1), side(0, 2), side(0, 3));
    // Between the pieces: no corner, so no miter and no corner gap.
    assert!(
        edge_corners(&state, 1.0, &[left.clone(), right.clone()])
            .unwrap()
            .is_empty()
    );
    // With the end: the one real corner at (40, 0), the run named by its
    // first index in the list.
    let found = edge_corners(&state, 1.0, &[left.clone(), right.clone(), end.clone()]).unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, [0, 2]);
    assert!(close(found[0].1, [40.0, 0.0, 0.0]), "{found:?}");
    let found = edge_corners(&state, 1.0, &[right, end, left]).unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, [0, 1]);
    assert!(close(found[0].1, [40.0, 0.0, 0.0]), "{found:?}");
}

#[test]
fn a_corner_miter_between_pieces_of_a_run_names_no_corner() {
    let state = sheet(vec![split_plate()]);
    let (left, right, end) = (side(0, 1), side(0, 2), side(0, 3));
    let edges = [&left, &right, &end];
    let (members, slots, group_of) = grouped(&state, &edges);
    assert_eq!(members.len(), 2);
    assert_eq!(slots, vec![0, 2]);
    assert_eq!(group_of, vec![0, 0, 1]);
    let d: SheetFlangeDef<f64> = serde_json::from_value(serde_json::json!({
        "body": "F3.b0",
        "boundary": serde_json::to_value(&left).unwrap(),
        "boundaries": [serde_json::to_value(&right).unwrap(), serde_json::to_value(&end).unwrap()],
        "angle": FRAC_PI_2,
        "length": {"mode": "tangent", "value": 10.0},
        "corner_miters": [
            {"edges": [0, 1], "miter": "bisect"},
            {"edges": [1, 2], "miter": "earlier_runs_past"}
        ]
    }))
    .unwrap();
    let by = by_runs(&d, &group_of);
    // The miter between the pieces is left out; the one at the end names
    // the run and the end by their groups.
    assert_eq!(by.corner_miters.len(), 1, "{:?}", by.corner_miters);
    assert_eq!(by.corner_miters[0].edges, [0, 1]);
    assert_eq!(by.corner_miters[0].miter, SheetMiter::EarlierRunsPast);
}

#[test]
fn edges_in_one_line_on_two_panels_keep_their_corner() {
    // Panel 1 beside the plate in its plane, x 40 to 60: its side y = 0
    // goes on from the plate's in a line, but on another panel, so the
    // flange's walls there still meet at a corner (mitred, as before).
    let beside = polygon(
        1,
        xy(),
        &[[40.0, 0.0], [60.0, 0.0], [60.0, 20.0], [40.0, 20.0]],
    );
    let state = sheet(vec![split_plate(), beside]);
    let (plate, other) = (side(0, 2), side(1, 1));
    assert_eq!(runs(&state, &[&plate, &other]), vec![vec![0], vec![1]]);
    let found = edge_corners(&state, 1.0, &[plate, other]).unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(close(found[0].1, [40.0, 0.0, 0.0]), "{found:?}");
}

#[test]
fn edges_that_leave_a_corner_the_same_way_are_still_refused() {
    // Panel 0 on z = 0 and panel 1 on y = 0, their sides y = 0 and z = 0
    // the same line from (0, 0, 0) to (40, 0, 0): at each end the two edges
    // leave the corner the same way.
    let state = sheet(vec![
        polygon(
            0,
            xy(),
            &[[0.0, 0.0], [40.0, 0.0], [40.0, 20.0], [0.0, 20.0]],
        ),
        polygon(
            1,
            frame([0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            &[[0.0, 0.0], [40.0, 0.0], [40.0, 20.0], [0.0, 20.0]],
        ),
    ]);
    let (a, b) = (side(0, 1), side(1, 1));
    // Not a run: two panels.
    assert_eq!(runs(&state, &[&a, &b]), vec![vec![0], vec![1]]);
    let rules = rules();
    let metrics = BendMetrics::past_half_turn(FRAC_PI_2, None, &rules).unwrap();
    let tangent = metrics.offset(SheetPosition::Inside).unwrap();
    let geometry = [&a, &b].map(|edge| EdgeGeometry::new(&state, edge, tangent, &metrics).unwrap());
    let ends = [&a, &b].map(|edge| EdgeEnds::of(&state, edge).unwrap());
    let found = corners(&state, 1.0, &ends, &[&a, &b]).unwrap();
    assert!(!found.is_empty());
    let d: SheetFlangeDef<f64> = serde_json::from_value(serde_json::json!({
        "body": "F3.b0",
        "boundary": serde_json::to_value(&a).unwrap(),
        "boundaries": [serde_json::to_value(&b).unwrap()],
        "angle": FRAC_PI_2,
        "length": {"mode": "tangent", "value": 10.0}
    }))
    .unwrap();
    let mut end_rules = vec![[EndRule::default(), EndRule::default()]; 2];
    let opened = vec![false; found.len()];
    let refusal = corner_rules(
        &d,
        &[&a, &b],
        &geometry,
        &ends,
        &found,
        &opened,
        &opened,
        1.0,
        &mut end_rules,
        false,
    )
    .unwrap_err();
    assert!(
        refusal.contains("Two of the flange's edges meet running the same way"),
        "{refusal}"
    );
}
