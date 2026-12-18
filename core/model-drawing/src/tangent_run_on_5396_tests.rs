// SPDX-License-Identifier: MIT
//! A tangent edge that runs on through a point where another tangent edge
//! ends on it is one tangent edge on the sheet (mitcad#5396): its last
//! piece, running into the outline at a shallow angle in an isometric view
//! at 1:2, lies within the pen of the outline all along but is drawn with
//! the rest of it. A tangent edge that branches off there keeps its own
//! way.

use super::convention::simplified;
use super::{P2, ViewCurve, ViewEdge, ViewEdgeKind};

fn seen(kind: ViewEdgeKind, curve: ViewCurve) -> ViewEdge {
    ViewEdge {
        visible: true,
        kind,
        curve,
        source: None,
    }
}

fn smooth_line(a: P2, b: P2) -> ViewEdge {
    seen(ViewEdgeKind::Smooth, ViewCurve::Line(a, b))
}

fn smooth_polyline(points: Vec<P2>) -> ViewEdge {
    seen(ViewEdgeKind::Smooth, ViewCurve::Polyline(points))
}

/// The point where the pieces meet.
const FORK: P2 = [4.2426, 44.0908];

/// The outline the tangent edge runs into, and the tangent edge in two
/// straight pieces through [`FORK`]: the first one ends 1.5 mm from the
/// outline (beyond the pen's 1.4 mm in the view at 1:2), the second one
/// runs into it and lies within 0.7 mm of it all along.
fn outline_and_run() -> Vec<ViewEdge> {
    vec![
        seen(
            ViewEdgeKind::Outline,
            ViewCurve::Polyline(vec![
                [2.813, 45.734],
                [3.532, 45.121],
                [4.218, 44.803],
                [4.961, 44.660],
                [5.529, 44.672],
            ]),
        ),
        smooth_line([3.3586, 43.5092], FORK),
        smooth_line(FORK, [5.5264, 44.6944]),
    ]
}

/// A tangent edge of the rounding that ends on the run at [`FORK`] (0.02
/// mm off it, as the projection drew it), coming in 15 degrees off the
/// run's last piece and far from the outline.
fn ending_on_it() -> ViewEdge {
    smooth_polyline(vec![
        [0.116, 44.861],
        [1.070, 44.362],
        [2.103, 44.059],
        [3.175, 43.961],
        [3.981, 44.026],
        [4.246, 44.074],
    ])
}

#[test]
fn a_tangent_edge_through_a_point_where_another_ends_stays_whole() {
    // Alone, the two pieces are one tangent edge: drawn whole.
    let edges = outline_and_run();
    assert_eq!(simplified(&edges, 0.5), edges);
    // With a third tangent edge ending where they meet, still whole: the
    // pieces that run on into each other there are joined. Before, none
    // was, and the last piece went alone.
    let mut edges = outline_and_run();
    edges.push(ending_on_it());
    let drawn = simplified(&edges, 0.5);
    for kept in &edges {
        assert!(drawn.contains(kept), "{kept:?} in {drawn:?}");
    }
    assert_eq!(drawn.len(), edges.len(), "{drawn:?}");
}

#[test]
fn a_tangent_edge_branching_off_there_keeps_its_own_way() {
    // A fourth tangent edge leaves the point at a sharp turn towards the
    // outline and lies within the pen of it all along: it is not joined to
    // the run and goes alone; the run and the edge ending on it stay.
    let mut edges = outline_and_run();
    edges.push(ending_on_it());
    let branch = smooth_line(FORK, [4.0, 44.85]);
    edges.push(branch.clone());
    let drawn = simplified(&edges, 0.5);
    assert!(!drawn.contains(&branch), "{drawn:?}");
    for kept in &edges[..edges.len() - 1] {
        assert!(drawn.contains(kept), "{kept:?} in {drawn:?}");
    }
    assert_eq!(drawn.len(), edges.len() - 1, "{drawn:?}");
}
