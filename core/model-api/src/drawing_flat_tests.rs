// SPDX-License-Identifier: MIT
//! A Flat Pattern view's Tears (mitcad#4188), with no kernel: the edges a
//! projection gives of a blank with a Tear's slit, as the Flange of
//! `cli.sheet_tear_relief_flange` has one at x = 50 (the slit the
//! clearance wide from x = 50 to 50 + c, from its mouth on the edge y = 20
//! down to y = 15 - c; the flange's end x = 50 running on up to y = 40),
//! become the outline without the notch and one line per tear.

use super::*;

const C: f64 = TEAR_CLEARANCE;

fn line(a: P2, b: P2, visible: bool, source: Option<usize>) -> ViewEdge {
    ViewEdge {
        visible,
        kind: ViewEdgeKind::Sharp,
        curve: ViewCurve::Line(a, b),
        source,
    }
}

/// The blank's edges about the slit, as the projection gives them: the
/// edge y = 20 up to the mouth, the slit's short side, its bottom, and its
/// long side split where the bend starts (y = 15) and running on past the
/// mouth, with the hidden ones of the far side under them.
fn notched(source: Option<usize>) -> Vec<ViewEdge> {
    let mut edges = Vec::new();
    for visible in [true, false] {
        edges.push(line([60.0, 20.0], [50.0 + C, 20.0], visible, source));
        edges.push(line(
            [50.0 + C, 20.0],
            [50.0 + C, 15.0 - C],
            visible,
            source,
        ));
        edges.push(line(
            [50.0 + C, 15.0 - C],
            [50.0, 15.0 - C],
            visible,
            source,
        ));
        edges.push(line([50.0, 15.0 - C], [50.0, 15.0], visible, source));
        edges.push(line([50.0, 15.0], [50.0, 40.0], visible, source));
        // The thickness's edges at the slit's corners, seen end on.
        edges.push(line([50.0, 15.0 - C], [50.0, 15.0 - C], visible, source));
    }
    edges
}

/// The tear's line: from the middle of its mouth to the middle of its
/// bottom.
const TEAR: [P2; 2] = [[50.0 + C / 2.0, 20.0], [50.0 + C / 2.0, 15.0 - C]];

fn ends(edge: &ViewEdge) -> (P2, P2) {
    match edge.curve {
        ViewCurve::Line(a, b) => (a, b),
        _ => panic!("a line: {edge:?}"),
    }
}

/// An edge from `a` to `b` (within 1e-9 mm) of the visibility asked.
fn has(edges: &[ViewEdge], a: P2, b: P2, visible: bool) -> bool {
    let near = |p: P2, q: P2| (p[0] - q[0]).hypot(p[1] - q[1]) <= 1e-9;
    edges.iter().any(|e| {
        let (p, q) = ends(e);
        e.visible == visible && near(p, a) && near(q, b)
    })
}

fn length(edge: &ViewEdge) -> f64 {
    let (a, b) = ends(edge);
    (b[0] - a[0]).hypot(b[1] - a[1])
}

#[test]
fn a_tears_notch_is_one_line_from_its_mouth_to_its_bottom() {
    let edges = with_tears(notched(Some(0)), &[TEAR], 0);
    // One line for the tear, no edge of the notch: none shorter than
    // 0.001 mm, none along the slit but the tear's.
    let tears: Vec<&ViewEdge> = edges
        .iter()
        .filter(|e| ends(e) == (TEAR[0], TEAR[1]))
        .collect();
    assert_eq!(tears.len(), 1, "{edges:?}");
    assert!(tears[0].visible);
    assert!((length(tears[0]) - (5.0 + C)).abs() < 1e-12);
    for edge in &edges {
        assert!(length(edge) > 1e-3, "{edge:?}");
        if ends(edge) == (TEAR[0], TEAR[1]) {
            continue;
        }
        let (a, b) = ends(edge);
        for p in [a, b] {
            assert!(
                p[1] >= 20.0 - 1e-12 || p[0] > 50.0 + C + 1e-9 || p[0] < 50.0 - 1e-9,
                "a notch's edge left: {edge:?}"
            );
        }
    }
    // The edge y = 20 up to the mouth, and the long side from the mouth
    // up: both visible and hidden, as they were.
    for visible in [true, false] {
        assert!(
            has(&edges, [60.0, 20.0], [50.0 + C, 20.0], visible),
            "{edges:?}"
        );
        assert!(
            has(&edges, [50.0, 20.0], [50.0, 40.0], visible),
            "{edges:?}"
        );
    }
    assert_eq!(edges.len(), 5, "{edges:?}");
}

#[test]
fn edges_the_kernel_did_not_name_a_shape_of_are_the_blanks() {
    let edges = with_tears(notched(None), &[TEAR], 0);
    assert_eq!(edges.len(), 5, "{edges:?}");
}

#[test]
fn other_shapes_edges_and_views_without_tears_are_kept() {
    let others = notched(Some(1));
    assert_eq!(with_tears(others.clone(), &[], 1), others);
    let edges = with_tears(others.clone(), &[TEAR], 0);
    assert_eq!(edges.len(), others.len() + 1);
    assert_eq!(&edges[..others.len()], &others[..]);
}

#[test]
fn a_rectangular_relief_beside_another_end_is_kept() {
    // A Rectangular relief 2 wide and 5 deep at the flange's other end
    // (x = 10): its sides, its bottom and the flange's end beside it are
    // kept as the projection gives them.
    let rectangular = vec![
        line([0.0, 20.0], [8.0, 20.0], true, Some(0)),
        line([8.0, 20.0], [8.0, 15.0], true, Some(0)),
        line([8.0, 15.0], [10.0, 15.0], true, Some(0)),
        line([10.0, 15.0], [10.0, 40.0], true, Some(0)),
    ];
    let edges = with_tears(rectangular.clone(), &[TEAR], 0);
    assert_eq!(&edges[..rectangular.len()], &rectangular[..]);
    assert_eq!(edges.len(), rectangular.len() + 1);
}

#[test]
fn a_tear_at_the_edge_is_the_clearances_square() {
    // At position Edge: the notch is c x c behind the edge y = 20.
    let tear = [[50.0 + C / 2.0, 20.0], [50.0 + C / 2.0, 20.0 - C]];
    let edges = vec![
        line([60.0, 20.0], [50.0 + C, 20.0], true, Some(0)),
        line([50.0 + C, 20.0], [50.0 + C, 20.0 - C], true, Some(0)),
        line([50.0 + C, 20.0 - C], [50.0, 20.0 - C], true, Some(0)),
        line([50.0, 20.0 - C], [50.0, 40.0], true, Some(0)),
    ];
    let edges = with_tears(edges, &[tear], 0);
    assert_eq!(edges.len(), 3, "{edges:?}");
    assert!(has(&edges, [60.0, 20.0], [50.0 + C, 20.0], true));
    assert!(has(&edges, [50.0, 20.0], [50.0, 40.0], true));
    assert!(has(&edges, tear[0], tear[1], true));
}
