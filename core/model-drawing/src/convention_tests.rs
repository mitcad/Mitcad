// SPDX-License-Identifier: MIT
//! The line set, details smaller than the pen and threads by ISO 6410
//! (mitcad#1112), on views as the kernel would project them.

use std::f64::consts::{FRAC_PI_2, TAU};

use super::*;
use crate::sheet::{Group, Sheet};

fn line(a: P2, b: P2) -> ViewEdge {
    ViewEdge {
        visible: true,
        kind: ViewEdgeKind::Sharp,
        curve: ViewCurve::Line(a, b),
        source: None,
    }
}

fn kind_line(kind: ViewEdgeKind, visible: bool, a: P2, b: P2) -> ViewEdge {
    ViewEdge {
        visible,
        kind,
        curve: ViewCurve::Line(a, b),
        source: None,
    }
}

fn arc(center: P2, radius: f64, start: f64, end: f64) -> ViewEdge {
    ViewEdge {
        visible: true,
        kind: ViewEdgeKind::Sharp,
        curve: ViewCurve::Arc {
            center,
            radius,
            start,
            end,
        },
        source: None,
    }
}

fn polyline(kind: ViewEdgeKind, points: Vec<P2>) -> ViewEdge {
    ViewEdge {
        visible: true,
        kind,
        curve: ViewCurve::Polyline(points),
        source: None,
    }
}

fn near(a: P2, b: P2) -> bool {
    vec2::distance(a, b) < 1e-6
}

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn lines(edges: &[ViewEdge]) -> Vec<(P2, P2)> {
    edges
        .iter()
        .filter_map(|e| match e.curve {
            ViewCurve::Line(a, b) => Some((a, b)),
            _ => None,
        })
        .collect()
}

/// Whether a line joins the two points (either way round).
fn has_line(edges: &[ViewEdge], p: P2, q: P2) -> bool {
    lines(edges)
        .iter()
        .any(|(a, b)| (near(*a, p) && near(*b, q)) || (near(*a, q) && near(*b, p)))
}

/// A 20 x 20 square whose upper right corner is rounded by `corner`,
/// which runs from (20, 20 - r) to (20 - r, 20).
fn square_with(r: f64, corner: Vec<ViewEdge>) -> Vec<ViewEdge> {
    let mut edges = vec![
        line([0.0, 0.0], [20.0, 0.0]),
        line([20.0, 0.0], [20.0, 20.0 - r]),
    ];
    edges.extend(corner);
    edges.push(line([20.0 - r, 20.0], [0.0, 20.0]));
    edges.push(line([0.0, 20.0], [0.0, 0.0]));
    edges
}

fn front() -> ViewSpec {
    ViewSpec {
        toward_eye: [0.0, -1.0, 0.0],
        x_axis: [1.0, 0.0, 0.0],
        hidden: true,
        smooth: true,
        exact: true,
        quick: false,
        section: None,
        deflection: 0.01,
        scale: None,
        uncut: Vec::new(),
        local: Vec::new(),
        section_path: None,
    }
}

fn right() -> ViewSpec {
    ViewSpec {
        toward_eye: [1.0, 0.0, 0.0],
        x_axis: [0.0, 1.0, 0.0],
        ..front()
    }
}

#[test]
fn the_default_line_set_is_iso_128s_lighter_one() {
    assert!(same(Pen::Thick.width(), 0.35));
    assert!(same(Pen::Thin.width(), 0.18));
    assert!(same(Pen::Chain.width(), 0.18));
    assert!(same(Pen::Hidden.width(), 0.18));
    assert!(same(Pen::Hatch.width(), 0.13));
    assert!(same(Pen::Frame.width(), 0.5));
    // Extra wide twice wide (mitcad#1402), on its own DXF layer.
    assert!(same(Pen::ExtraThick.width(), 2.0 * Pen::Thick.width()));
    assert_eq!(Pen::ExtraThick.layer(), "EXTRA_THICK");
    assert_eq!(Pen::ExtraThick.name(), "extra_thick");
    assert!((detail_size() - 0.7).abs() < 1e-12);
    // The writers draw with that table.
    let mut g = Group::new("view");
    g.line(Pen::Thick, [10.0, 10.0], [50.0, 10.0]);
    g.line(Pen::Hidden, [10.0, 20.0], [50.0, 20.0]);
    let sheet = Sheet {
        width: 297.0,
        height: 210.0,
        title: "Lines".to_owned(),
        groups: vec![g],
        widths: Default::default(),
    };
    let svg = crate::svg::write(&sheet);
    assert!(svg.contains(r#"stroke-width="0.35""#), "{svg}");
    assert!(svg.contains(r#"stroke-width="0.18""#), "{svg}");
    assert!(!svg.contains(r#"stroke-width="0.5""#), "{svg}");
    let pdf = String::from_utf8_lossy(&crate::pdf::write(&[sheet], "Lines")).into_owned();
    assert!(pdf.contains("0.35 w"), "{pdf}");
    assert!(pdf.contains("0.18 w"), "{pdf}");
}

#[test]
fn a_fillet_smaller_than_the_pen_is_a_sharp_corner() {
    // A 0.2 mm fillet at 1:1: its arc goes and the sides meet at the
    // corner.
    let r = 0.2;
    let edges = square_with(r, vec![arc([20.0 - r, 20.0 - r], r, 0.0, FRAC_PI_2)]);
    let drawn = simplified(&edges, 1.0);
    assert!(
        drawn.iter().all(|e| matches!(e.curve, ViewCurve::Line(..))),
        "{drawn:?}"
    );
    assert_eq!(drawn.len(), 4, "{drawn:?}");
    assert!(has_line(&drawn, [20.0, 0.0], [20.0, 20.0]), "{drawn:?}");
    assert!(has_line(&drawn, [20.0, 20.0], [0.0, 20.0]), "{drawn:?}");
    // At 1:2 a 0.5 mm fillet is 0.25 mm on the sheet: a corner too.
    let r = 0.5;
    let edges = square_with(r, vec![arc([20.0 - r, 20.0 - r], r, 0.0, FRAC_PI_2)]);
    let drawn = simplified(&edges, 0.5);
    assert!(has_line(&drawn, [20.0, 0.0], [20.0, 20.0]), "{drawn:?}");
    assert!(has_line(&drawn, [20.0, 20.0], [0.0, 20.0]), "{drawn:?}");
}

#[test]
fn a_fillet_from_a_triangulation_is_a_sharp_corner_too() {
    // The quick path's fillet: three short lines along the arc.
    let r = 0.2;
    let c = [20.0 - r, 20.0 - r];
    let at = |k: f64| arc_point(c, r, k * FRAC_PI_2 / 3.0);
    let corner = vec![
        line(at(0.0), at(1.0)),
        line(at(1.0), at(2.0)),
        line(at(2.0), at(3.0)),
    ];
    let drawn = simplified(&square_with(r, corner), 1.0);
    assert_eq!(drawn.len(), 4, "{drawn:?}");
    assert!(has_line(&drawn, [20.0, 0.0], [20.0, 20.0]), "{drawn:?}");
    assert!(has_line(&drawn, [20.0, 20.0], [0.0, 20.0]), "{drawn:?}");
    // And as one polyline.
    let points: Vec<P2> = (0..=6)
        .map(|k| arc_point(c, r, f64::from(k) * FRAC_PI_2 / 6.0))
        .collect();
    let drawn = simplified(
        &square_with(r, vec![polyline(ViewEdgeKind::Sharp, points)]),
        1.0,
    );
    assert_eq!(drawn.len(), 4, "{drawn:?}");
    assert!(has_line(&drawn, [20.0, 20.0], [0.0, 20.0]), "{drawn:?}");
}

#[test]
fn a_chamfer_smaller_than_the_pen_is_a_sharp_corner() {
    let c = 0.3;
    let edges = square_with(c, vec![line([20.0, 20.0 - c], [20.0 - c, 20.0])]);
    let drawn = simplified(&edges, 1.0);
    assert_eq!(drawn.len(), 4, "{drawn:?}");
    assert!(has_line(&drawn, [20.0, 0.0], [20.0, 20.0]), "{drawn:?}");
    assert!(has_line(&drawn, [20.0, 20.0], [0.0, 20.0]), "{drawn:?}");
    // A 2 mm chamfer stays.
    let c = 2.0;
    let edges = square_with(c, vec![line([20.0, 20.0 - c], [20.0 - c, 20.0])]);
    assert_eq!(simplified(&edges, 1.0), edges);
}

#[test]
fn a_large_fillet_is_still_an_arc() {
    let r = 5.0;
    let edges = square_with(r, vec![arc([20.0 - r, 20.0 - r], r, 0.0, FRAC_PI_2)]);
    let drawn = simplified(&edges, 1.0);
    assert_eq!(drawn, edges);
    // The same fillet at 1:10 is 0.5 mm on the sheet: a corner.
    let drawn = simplified(&edges, 0.1);
    assert!(
        drawn.iter().all(|e| matches!(e.curve, ViewCurve::Line(..))),
        "{drawn:?}"
    );
    assert!(has_line(&drawn, [20.0, 20.0], [0.0, 20.0]), "{drawn:?}");
}

#[test]
fn a_small_fillets_tangent_edges_go_with_it() {
    // A shaft of 8 against a shoulder at x 10, with a fillet of 0.2 in the
    // corner, seen from the side: the shaft's outline, the fillet's
    // outline (a quarter circle), the shoulder's line and the fillet's two
    // tangent edges across.
    let r = 0.2;
    let quarter = |sign: f64| -> Vec<P2> {
        (0..=8)
            .map(|k| {
                let a = -FRAC_PI_2 + f64::from(k) * FRAC_PI_2 / 8.0;
                [10.0 - r + r * a.cos() + r, sign * (4.0 + r + r * a.sin())]
            })
            .map(|p| [p[0] - r, p[1]])
            .collect()
    };
    let edges = vec![
        kind_line(ViewEdgeKind::Outline, true, [0.0, 4.0], [10.0 - r, 4.0]),
        kind_line(ViewEdgeKind::Outline, true, [0.0, -4.0], [10.0 - r, -4.0]),
        polyline(ViewEdgeKind::Outline, quarter(1.0)),
        polyline(ViewEdgeKind::Outline, quarter(-1.0)),
        line([10.0, -8.0], [10.0, 8.0]),
        kind_line(
            ViewEdgeKind::Smooth,
            true,
            [10.0 - r, -4.0],
            [10.0 - r, 4.0],
        ),
        kind_line(
            ViewEdgeKind::Smooth,
            true,
            [10.0, -4.0 - r],
            [10.0, 4.0 + r],
        ),
    ];
    let drawn = simplified(&edges, 1.0);
    assert!(
        drawn.iter().all(|e| e.kind != ViewEdgeKind::Smooth),
        "{drawn:?}"
    );
    assert!(
        drawn.iter().all(|e| matches!(e.curve, ViewCurve::Line(..))),
        "{drawn:?}"
    );
    assert!(has_line(&drawn, [0.0, 4.0], [10.0, 4.0]), "{drawn:?}");
    assert!(has_line(&drawn, [0.0, -4.0], [10.0, -4.0]), "{drawn:?}");
    assert!(has_line(&drawn, [10.0, -8.0], [10.0, 8.0]), "{drawn:?}");
    // A tangent edge 0.5 mm from an edge all along goes; one 2 mm away
    // stays.
    let edges = vec![
        line([0.0, 0.0], [30.0, 0.0]),
        kind_line(ViewEdgeKind::Smooth, true, [0.0, 0.5], [30.0, 0.5]),
        kind_line(ViewEdgeKind::Smooth, true, [0.0, 2.0], [30.0, 2.0]),
    ];
    let drawn = simplified(&edges, 1.0);
    assert_eq!(drawn, vec![edges[0].clone(), edges[2].clone()]);
}

#[test]
fn edges_shorter_than_the_pen_go() {
    let edges = vec![
        line([0.0, 0.0], [30.0, 0.0]),
        // Seen end on.
        line([5.0, 5.0], [5.0, 5.0]),
        line([10.0, 5.0], [10.2, 5.0]),
        // A hole of 0.2.
        arc([20.0, 5.0], 0.1, 0.0, TAU),
        // A hole of 1 stays.
        arc([25.0, 5.0], 0.5, 0.0, TAU),
    ];
    let drawn = simplified(&edges, 1.0);
    assert_eq!(drawn, vec![edges[0].clone(), edges[4].clone()]);
}

/// M8: major 8, minor 6.647, pitch 1.25.
const MAJOR: f64 = 8.0;
const MINOR: f64 = 6.647;
const PITCH: f64 = 1.25;

/// A shaft of 8 along X from 0 to 30 with an M8 thread from 10 to its end,
/// seen from the front: the plain part's lines, the end faces, and the
/// thread as its geometry: a helix polyline per turn at the crest and at
/// the root, and the crests' wavy outlines.
fn threaded_shaft() -> Vec<ViewEdge> {
    let mut edges = vec![
        line([0.0, 4.0], [10.0, 4.0]),
        line([0.0, -4.0], [10.0, -4.0]),
        line([0.0, -4.0], [0.0, 4.0]),
        line([30.0, -4.0], [30.0, 4.0]),
    ];
    let turns = (20.0 / PITCH) as usize;
    for k in 0..turns {
        for radius in [MAJOR / 2.0, MINOR / 2.0] {
            let points = (0..=12)
                .map(|i| {
                    let a = f64::from(i) / 12.0 * std::f64::consts::PI;
                    [10.0 + PITCH * (k as f64 + a / TAU), radius * a.cos()]
                })
                .collect();
            edges.push(polyline(ViewEdgeKind::Sharp, points));
        }
    }
    for sign in [-1.0, 1.0] {
        let points = (0..=64)
            .map(|i| {
                let x = 10.0 + 20.0 * f64::from(i) / 64.0;
                [x, sign * (3.9 + 0.1 * (x * TAU / PITCH).cos().abs())]
            })
            .collect();
        edges.push(polyline(ViewEdgeKind::Outline, points));
    }
    edges
}

#[test]
fn a_modelled_thread_is_drawn_by_iso_6410_across_its_axis() {
    let thread = ThreadInput {
        start: [10.0, 0.0, 0.0],
        end: [30.0, 0.0, 0.0],
        major: MAJOR,
        minor: MINOR,
        internal: false,
        taper: 0.0,
        source: None,
        start_known: false,
    };
    let projection = ViewProjection {
        edges: threaded_shaft(),
        ..ViewProjection::default()
    };
    let drawn = with_threads(&projection, &front(), &[thread]).edges;
    // No helix or crest edges.
    assert!(
        drawn.iter().all(|e| matches!(e.curve, ViewCurve::Line(..))),
        "{drawn:?}"
    );
    let pen_of = |a: P2, b: P2| {
        drawn
            .iter()
            .filter(|e| match e.curve {
                ViewCurve::Line(p, q) => (near(p, a) && near(q, b)) || (near(p, b) && near(q, a)),
                _ => false,
            })
            .map(|e| edge_pen(e.visible, e.kind))
            .collect::<Vec<_>>()
    };
    // The major diameter wide, the minor narrow, from 10 to 30.
    let (crest, root) = (MAJOR / 2.0, MINOR / 2.0);
    for side in [-1.0, 1.0] {
        assert_eq!(
            pen_of([10.0, side * crest], [30.0, side * crest]),
            [Pen::Thick],
            "{drawn:?}"
        );
        assert_eq!(
            pen_of([10.0, side * root], [30.0, side * root]),
            [Pen::Thin],
            "{drawn:?}"
        );
    }
    // The thread's end across the major diameter at 10; the shaft's end
    // face at 30 ends it there.
    assert_eq!(pen_of([10.0, -crest], [10.0, crest]), [Pen::Thick]);
    assert_eq!(pen_of([30.0, -crest], [30.0, crest]), [Pen::Thick]);
    // The plain part as it was.
    assert!(has_line(&drawn, [0.0, 4.0], [10.0, 4.0]));
    assert!(has_line(&drawn, [0.0, -4.0], [0.0, 4.0]));
    assert_eq!(drawn.len(), 4 + 4 + 1, "{drawn:?}");
    // On the sheet: what the thread leaves of the view needs no more
    // simplifying at 1:1.
    assert_eq!(simplified(&drawn, 1.0).len(), drawn.len());
}

#[test]
fn a_thread_seen_end_on_has_a_three_quarter_root_circle() {
    // The shaft from its threaded end: the crest and root helices as
    // circles in pieces, the end face's chamfer circle, a flange of 20.
    let mut edges = Vec::new();
    for radius in [MAJOR / 2.0, MINOR / 2.0] {
        for k in 0..4 {
            let a = f64::from(k) * FRAC_PI_2;
            edges.push(arc([0.0, 0.0], radius, a, a + FRAC_PI_2));
        }
    }
    edges.push(arc([0.0, 0.0], 3.0, 0.0, TAU));
    edges.push(arc([0.0, 0.0], 10.0, 0.0, TAU));
    let thread = ThreadInput {
        start: [30.0, 0.0, 0.0],
        end: [10.0, 0.0, 0.0],
        major: MAJOR,
        minor: MINOR,
        internal: false,
        taper: 0.0,
        source: None,
        start_known: false,
    };
    let projection = ViewProjection {
        edges,
        ..ViewProjection::default()
    };
    let drawn = with_threads(&projection, &right(), &[thread]).edges;
    let arcs: Vec<(f64, f64, Pen)> = drawn
        .iter()
        .filter_map(|e| match e.curve {
            ViewCurve::Arc {
                radius, start, end, ..
            } => Some((radius, end - start, edge_pen(e.visible, e.kind))),
            _ => None,
        })
        .collect();
    assert_eq!(arcs.len(), 3, "{arcs:?}");
    // The flange stays.
    assert!(arcs.iter().any(|a| same(a.0, 10.0) && a.2 == Pen::Thick));
    // The crest circle whole and wide.
    assert!(
        arcs.iter()
            .any(|a| same(a.0, MAJOR / 2.0) && (a.1 - TAU).abs() < 1e-9 && a.2 == Pen::Thick),
        "{arcs:?}"
    );
    // The root about three quarters of a circle, narrow.
    let root = arcs
        .iter()
        .find(|a| same(a.0, MINOR / 2.0))
        .unwrap_or_else(|| panic!("{arcs:?}"));
    assert_eq!(root.2, Pen::Thin);
    assert!(root.1 > 0.7 * TAU && root.1 < 0.76 * TAU, "{arcs:?}");
}

#[test]
fn a_cosmetic_thread_in_a_hole_is_drawn_the_same_way() {
    // A plate 20 x 10 (Z up) with a hole tapped M8 through it along Z at
    // x 10: the hole's bore is the thread's minor diameter, no flanks.
    let thread = ThreadInput {
        start: [10.0, 0.0, 10.0],
        end: [10.0, 0.0, 0.0],
        major: MAJOR,
        minor: MINOR,
        internal: true,
        taper: 0.0,
        source: None,
        start_known: false,
    };
    let (crest, root) = (MINOR / 2.0, MAJOR / 2.0);
    // From the front the hole is hidden: two dashed lines.
    let mut edges = vec![
        line([0.0, 0.0], [20.0, 0.0]),
        line([20.0, 0.0], [20.0, 10.0]),
        line([20.0, 10.0], [0.0, 10.0]),
        line([0.0, 10.0], [0.0, 0.0]),
    ];
    for side in [-1.0, 1.0] {
        edges.push(kind_line(
            ViewEdgeKind::Sharp,
            false,
            [10.0 + side * crest, 0.0],
            [10.0 + side * crest, 10.0],
        ));
    }
    let projection = ViewProjection {
        edges,
        ..ViewProjection::default()
    };
    let drawn = with_threads(&projection, &front(), std::slice::from_ref(&thread)).edges;
    let at_x = |x: f64| {
        drawn
            .iter()
            .filter(|e| match e.curve {
                ViewCurve::Line(a, b) => (a[0] - x).abs() < 1e-6 && (b[0] - x).abs() < 1e-6,
                _ => false,
            })
            .map(|e| edge_pen(e.visible, e.kind))
            .collect::<Vec<_>>()
    };
    for side in [-1.0, 1.0] {
        // The crests (the minor diameter) and the roots, hidden.
        assert_eq!(at_x(10.0 + side * crest), [Pen::Hidden], "{drawn:?}");
        assert_eq!(at_x(10.0 + side * root), [Pen::Hidden], "{drawn:?}");
    }
    let root_kind = drawn
        .iter()
        .filter(|e| e.kind == ViewEdgeKind::ThreadRoot)
        .count();
    assert_eq!(root_kind, 2, "{drawn:?}");
    // The plate's faces end the thread at both ends: no end lines.
    assert_eq!(drawn.len(), 4 + 4, "{drawn:?}");

    // From above: the crest circle (the minor diameter) wide, the root
    // (the major) a narrow three-quarter arc; the plate's outline stays.
    let top = ViewSpec {
        toward_eye: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        ..front()
    };
    let mut edges = vec![
        line([0.0, -5.0], [20.0, -5.0]),
        line([20.0, -5.0], [20.0, 5.0]),
        line([20.0, 5.0], [0.0, 5.0]),
        line([0.0, 5.0], [0.0, -5.0]),
    ];
    edges.push(arc([10.0, 0.0], crest, 0.0, TAU));
    let projection = ViewProjection {
        edges,
        ..ViewProjection::default()
    };
    let drawn = with_threads(&projection, &top, &[thread]).edges;
    assert_eq!(lines(&drawn).len(), 4);
    let arcs: Vec<(f64, f64, Pen)> = drawn
        .iter()
        .filter_map(|e| match e.curve {
            ViewCurve::Arc {
                radius, start, end, ..
            } => Some((radius, end - start, edge_pen(e.visible, e.kind))),
            _ => None,
        })
        .collect();
    assert_eq!(arcs.len(), 2, "{arcs:?}");
    assert!(
        arcs.iter()
            .any(|a| same(a.0, crest) && same(a.1, TAU) && a.2 == Pen::Thick),
        "{arcs:?}"
    );
    assert!(
        arcs.iter()
            .any(|a| same(a.0, root) && a.1 < 0.76 * TAU && a.2 == Pen::Thin),
        "{arcs:?}"
    );
}

/// A circle of radius `r` about the X axis at `x`, as a view shows it.
fn circle_about_x(spec: &ViewSpec, x: f64, r: f64) -> ViewEdge {
    let points = (0..=48)
        .map(|i| {
            let a = f64::from(i) / 48.0 * TAU;
            spec.project([x, r * a.cos(), r * a.sin()])
        })
        .collect();
    polyline(ViewEdgeKind::Sharp, points)
}

#[test]
fn an_isometric_view_of_a_bolt_draws_its_thread_by_convention() {
    // An M8 thread along X from 10 to the bolt's end at 30, seen from the
    // front, right and above: its crest and root helices a polyline per
    // turn, and the circles of the bolt's end and of its shank's end at 0.
    let iso = ViewSpec {
        toward_eye: [FRAC_1_SQRT_3, -FRAC_1_SQRT_3, FRAC_1_SQRT_3],
        x_axis: [FRAC_1_SQRT_2, FRAC_1_SQRT_2, 0.0],
        ..front()
    };
    let mut helices = Vec::new();
    for k in 0..16 {
        for radius in [MAJOR / 2.0, MINOR / 2.0] {
            let points = (0..=24)
                .map(|i| {
                    let a = f64::from(i) / 24.0 * TAU;
                    iso.project([
                        10.0 + PITCH * (f64::from(k) + a / TAU),
                        radius * a.cos(),
                        radius * a.sin(),
                    ])
                })
                .collect();
            helices.push(polyline(ViewEdgeKind::Sharp, points));
        }
    }
    let end = circle_about_x(&iso, 30.0, MAJOR / 2.0);
    let shank = circle_about_x(&iso, 0.0, MAJOR / 2.0);
    let mut edges = helices.clone();
    edges.push(end.clone());
    edges.push(shank.clone());
    let projection = ViewProjection {
        edges,
        ..ViewProjection::default()
    };
    let thread = ThreadInput {
        start: [10.0, 0.0, 0.0],
        end: [30.0, 0.0, 0.0],
        major: MAJOR,
        minor: MINOR,
        internal: false,
        taper: 0.0,
        source: None,
        start_known: false,
    };
    let drawn = with_threads(&projection, &iso, &[thread]).edges;
    // No helix edges; the faces' circles stay.
    assert!(helices.iter().all(|h| !drawn.contains(h)), "{drawn:?}");
    assert!(drawn.contains(&end) && drawn.contains(&shank), "{drawn:?}");
    // The crests' outlines wide, the roots' narrow, and the thread's end
    // at 10 (no face ends it there) as the half of its crest circle the
    // eye sees.
    let count = |kind: ViewEdgeKind, line: bool| {
        drawn
            .iter()
            .filter(|e| e.kind == kind && matches!(e.curve, ViewCurve::Line(..)) == line)
            .count()
    };
    assert_eq!(count(ViewEdgeKind::Sharp, true), 2, "{drawn:?}");
    assert_eq!(count(ViewEdgeKind::ThreadRoot, true), 2, "{drawn:?}");
    assert_eq!(count(ViewEdgeKind::Sharp, false), 3, "{drawn:?}");
    assert!(drawn.iter().all(|e| e.visible));
}

#[test]
fn a_tapered_threads_crests_follow_its_taper() {
    // An external taper pipe thread (1:16 on the diameter) along X from the
    // shaft's end at 10, where it starts at 8, to 30, seen from the front.
    let taper = 1.0 / 16.0;
    let radius_at = |x: f64| MAJOR / 2.0 + taper / 2.0 * (x - 10.0);
    let mut edges = vec![line([10.0, -4.0], [10.0, 4.0])];
    for k in 0..16 {
        for depth in [0.0, (MAJOR - MINOR) / 2.0] {
            let points = (0..=12)
                .map(|i| {
                    let a = f64::from(i) / 12.0 * std::f64::consts::PI;
                    let x = 10.0 + PITCH * (f64::from(k) + a / TAU);
                    [x, (radius_at(x) - depth) * a.cos()]
                })
                .collect();
            edges.push(polyline(ViewEdgeKind::Sharp, points));
        }
    }
    let thread = ThreadInput {
        start: [10.0, 0.0, 0.0],
        end: [30.0, 0.0, 0.0],
        major: MAJOR,
        minor: MINOR,
        internal: false,
        taper,
        source: None,
        start_known: false,
    };
    let projection = ViewProjection {
        edges,
        ..ViewProjection::default()
    };
    let drawn = with_threads(&projection, &front(), &[thread]).edges;
    assert!(
        drawn.iter().all(|e| matches!(e.curve, ViewCurve::Line(..))),
        "{drawn:?}"
    );
    // The upper crest line starts at the end's 8 and widens along the
    // axis by 1/32 a side: not parallel to it.
    let crest = lines(&drawn)
        .into_iter()
        .zip(
            drawn
                .iter()
                .filter(|e| matches!(e.curve, ViewCurve::Line(..))),
        )
        .find(|((a, b), e)| e.kind == ViewEdgeKind::Sharp && near(*a, [10.0, 4.0]) && b[0] > 20.0)
        .map(|(l, _)| l)
        .unwrap_or_else(|| panic!("no crest line: {drawn:?}"));
    let (a, b) = crest;
    assert!(b[1] - a[1] > 0.5, "{crest:?}");
    assert!(
        same((b[1] - a[1]) / (b[0] - a[0]), taper / 2.0),
        "{crest:?}"
    );
    // The root line too, a thread's depth inside.
    assert!(
        drawn.iter().any(|e| match e.curve {
            ViewCurve::Line(p, q) => {
                e.kind == ViewEdgeKind::ThreadRoot
                    && near(p, [10.0, MINOR / 2.0])
                    && same((q[1] - p[1]) / (q[0] - p[0]), taper / 2.0)
            }
            _ => false,
        }),
        "{drawn:?}"
    );
}

#[test]
fn a_nut_hides_the_bolts_thread_behind_it() {
    // An M8 bolt along X, threaded from its end at 0 to 30 and its shank on
    // to 40, with a nut 13 across from 10 to 17.5, seen from the front with
    // hidden edges: the thread's helices behind the nut are hidden.
    let (nut_from, nut_to) = (10.0, 17.5);
    let mut edges = vec![
        line([0.0, -4.0], [0.0, 4.0]),
        line([30.0, 4.0], [40.0, 4.0]),
        line([30.0, -4.0], [40.0, -4.0]),
        line([nut_from, 6.5], [nut_to, 6.5]),
        line([nut_from, -6.5], [nut_to, -6.5]),
        line([nut_from, -6.5], [nut_from, 6.5]),
        line([nut_to, -6.5], [nut_to, 6.5]),
    ];
    for k in 0..24 {
        let from = PITCH * f64::from(k);
        let behind = from >= nut_from && from + PITCH / 2.0 <= nut_to;
        for radius in [MAJOR / 2.0, MINOR / 2.0] {
            let points = (0..=12)
                .map(|i| {
                    let a = f64::from(i) / 12.0 * std::f64::consts::PI;
                    [from + PITCH * a / TAU, radius * a.cos()]
                })
                .collect();
            edges.push(ViewEdge {
                visible: !behind,
                kind: ViewEdgeKind::Sharp,
                curve: ViewCurve::Polyline(points),
                source: None,
            });
        }
    }
    let thread = ThreadInput {
        start: [0.0, 0.0, 0.0],
        end: [30.0, 0.0, 0.0],
        major: MAJOR,
        minor: MINOR,
        internal: false,
        taper: 0.0,
        source: None,
        start_known: false,
    };
    let projection = ViewProjection {
        edges,
        ..ViewProjection::default()
    };
    let drawn = with_threads(&projection, &front(), &[thread]).edges;
    // Whether a wide line at height y runs over x, seen or hidden.
    let over = |y: f64, x: f64, visible: bool| {
        drawn.iter().any(|e| match e.curve {
            ViewCurve::Line(a, b) => {
                e.kind == ViewEdgeKind::Sharp
                    && e.visible == visible
                    && same(a[1], y)
                    && same(b[1], y)
                    && a[0].min(b[0]) <= x
                    && a[0].max(b[0]) >= x
            }
            _ => false,
        })
    };
    let middle = (nut_from + nut_to) / 2.0;
    for side in [-1.0, 1.0] {
        let crest = side * MAJOR / 2.0;
        assert!(!over(crest, middle, true), "{drawn:?}");
        assert!(over(crest, middle, false), "{drawn:?}");
        assert!(over(crest, 5.0, true), "{drawn:?}");
        assert!(over(crest, 25.0, true), "{drawn:?}");
    }
    // The nut's faces stay.
    assert!(has_line(&drawn, [nut_from, -6.5], [nut_from, 6.5]));
    assert!(has_line(&drawn, [nut_to, -6.5], [nut_to, 6.5]));
}

/// An edge of the shape `source`.
fn of(source: usize, edge: ViewEdge) -> ViewEdge {
    ViewEdge {
        source: Some(source),
        ..edge
    }
}

#[test]
fn a_nut_seen_end_on_keeps_its_bore() {
    // An M8 bolt (shape 0) along X with a nut (shape 1) on it, seen from
    // the bolt's end: the bolt's crest circle hidden behind the nut, its
    // end's chamfer circle seen through the bore; the nut's bore (the
    // thread's minor diameter) and its outline.
    let hidden_crest = ViewEdge {
        visible: false,
        ..arc([0.0, 0.0], MAJOR / 2.0, 0.0, TAU)
    };
    let bore = of(1, arc([0.0, 0.0], MINOR / 2.0, 0.0, TAU));
    let outline = of(1, arc([0.0, 0.0], 7.0, 0.0, TAU));
    let bolt = vec![of(0, hidden_crest), of(0, arc([0.0, 0.0], 3.0, 0.0, TAU))];
    let mut edges = bolt.clone();
    edges.extend([bore.clone(), outline.clone()]);
    let thread = ThreadInput {
        start: [30.0, 0.0, 0.0],
        end: [10.0, 0.0, 0.0],
        major: MAJOR,
        minor: MINOR,
        internal: false,
        taper: 0.0,
        source: Some(0),
        start_known: false,
    };
    let projection = ViewProjection {
        edges,
        ..ViewProjection::default()
    };
    let drawn = with_threads(&projection, &right(), &[thread]).edges;
    // The nut's lines stay as they were.
    assert!(drawn.contains(&bore), "{drawn:?}");
    assert!(drawn.contains(&outline), "{drawn:?}");
    // The bolt's crest circle, hidden behind the nut, as such: the bolt's
    // line (mitcad#4573: with its body's pen where it is seen).
    assert!(
        drawn.iter().any(|e| e.kind == ViewEdgeKind::Sharp
            && !e.visible
            && e.source == Some(0)
            && matches!(e.curve, ViewCurve::Arc { radius, .. } if same(radius, MAJOR / 2.0))),
        "{drawn:?}"
    );
    // None of the bolt's own circles is left: of the bolt, only the
    // convention's circles, a whole crest and the root's arc. The crest,
    // carrying the bolt's source, equals the bolt's own hidden circle, so
    // the count shows that it is drawn once.
    assert!(!drawn.contains(&bolt[1]), "{drawn:?}");
    assert_eq!(
        drawn.iter().filter(|e| e.source == Some(0)).count(),
        1,
        "{drawn:?}"
    );
    assert!(
        drawn.iter().filter(|e| e.source == Some(0)).all(
            |e| matches!(e.curve, ViewCurve::Arc { radius, start, end, .. }
                if same(radius, MAJOR / 2.0) && same(end - start, TAU))
        ),
        "{drawn:?}"
    );
}

#[test]
fn another_bodys_lines_over_a_thread_stay() {
    // The threaded shaft (shape 0) with a pin's end (shape 1, a circle of
    // 1.6 in front of it) inside the thread's outline, seen from the front.
    let pin = of(1, arc([20.0, 1.0], 0.8, 0.0, TAU));
    let mut edges: Vec<ViewEdge> = threaded_shaft().into_iter().map(|e| of(0, e)).collect();
    edges.push(pin.clone());
    let thread = ThreadInput {
        start: [10.0, 0.0, 0.0],
        end: [30.0, 0.0, 0.0],
        major: MAJOR,
        minor: MINOR,
        internal: false,
        taper: 0.0,
        source: Some(0),
        start_known: false,
    };
    let projection = ViewProjection {
        edges,
        ..ViewProjection::default()
    };
    let drawn = with_threads(&projection, &front(), &[thread]).edges;
    assert!(drawn.contains(&pin), "{drawn:?}");
    // The thread's own geometry is gone all the same.
    assert!(
        drawn
            .iter()
            .all(|e| !matches!(e.curve, ViewCurve::Polyline(..))),
        "{drawn:?}"
    );
    assert_eq!(drawn.len(), 4 + 1 + 4 + 1, "{drawn:?}");
}

/// An M8 thread along X from 10 to 30, of shape 0, as `threaded_shaft`
/// has it.
fn shaft_thread() -> ThreadInput {
    ThreadInput {
        start: [10.0, 0.0, 0.0],
        end: [30.0, 0.0, 0.0],
        major: MAJOR,
        minor: MINOR,
        internal: false,
        taper: 0.0,
        source: Some(0),
        start_known: false,
    }
}

/// Whether a line of `kind` runs at height `y` from x 10 (where the
/// thread starts) to at least `to`.
fn runs(edges: &[ViewEdge], kind: ViewEdgeKind, y: f64, to: f64) -> bool {
    edges.iter().any(|e| match e.curve {
        ViewCurve::Line(a, b) => {
            e.kind == kind
                && same(a[1], y)
                && same(b[1], y)
                && same(a[0].min(b[0]), 10.0)
                && a[0].max(b[0]) >= to - 1e-6
        }
        _ => false,
    })
}

#[test]
fn a_cross_hole_through_a_thread_stays() {
    // The threaded shaft (shape 0) with a hole of 3 through it across the
    // thread at x 20, seen along the hole: its circle lies within the
    // thread's outline, but on no helix (mitcad#1145).
    let hole = of(0, arc([20.0, 0.0], 1.5, 0.0, TAU));
    let mut edges: Vec<ViewEdge> = threaded_shaft().into_iter().map(|e| of(0, e)).collect();
    edges.push(hole.clone());
    let projection = ViewProjection {
        edges,
        ..ViewProjection::default()
    };
    let drawn = with_threads(&projection, &front(), &[shaft_thread()]).edges;
    assert!(drawn.contains(&hole), "{drawn:?}");
    // The thread's own geometry is gone, and the thread drawn by convention.
    assert!(
        drawn
            .iter()
            .all(|e| !matches!(e.curve, ViewCurve::Polyline(..))),
        "{drawn:?}"
    );
    for side in [-1.0, 1.0] {
        assert!(
            runs(&drawn, ViewEdgeKind::Sharp, side * MAJOR / 2.0, 30.0),
            "{drawn:?}"
        );
        assert!(
            runs(&drawn, ViewEdgeKind::ThreadRoot, side * MINOR / 2.0, 30.0),
            "{drawn:?}"
        );
    }
    assert_eq!(drawn.len(), 4 + 1 + 4 + 1, "{drawn:?}");
}

#[test]
fn a_cross_hole_in_pieces_a_flat_and_a_socket_stay() {
    // The threaded shaft (shape 0) with, within the thread's outline: a
    // cross hole's circle in eight pieces (where the thread's faces cut
    // its edge), a flat 3.5 from the axis seen edge on, and a hex socket in
    // the shaft's end at 30, hidden: its sides 2 from the axis and its
    // drill point's cone.
    let pieces: Vec<ViewEdge> = (0..8)
        .map(|k| {
            let points = (0..=8)
                .map(|i| {
                    let a = (f64::from(k) + f64::from(i) / 8.0) * TAU / 8.0;
                    [20.0 + 1.5 * a.cos(), 1.5 * a.sin()]
                })
                .collect();
            of(0, polyline(ViewEdgeKind::Sharp, points))
        })
        .collect();
    let flat = of(0, line([12.0, 3.5], [28.0, 3.5]));
    let socket: Vec<ViewEdge> = [
        ([25.0, 2.0], [30.0, 2.0]),
        ([25.0, -2.0], [30.0, -2.0]),
        ([25.0, 2.0], [24.0, 0.0]),
        ([25.0, -2.0], [24.0, 0.0]),
    ]
    .into_iter()
    .map(|(a, b)| of(0, kind_line(ViewEdgeKind::Sharp, false, a, b)))
    .collect();
    let mut edges: Vec<ViewEdge> = threaded_shaft().into_iter().map(|e| of(0, e)).collect();
    edges.extend(pieces.iter().cloned());
    edges.push(flat.clone());
    edges.extend(socket.iter().cloned());
    let projection = ViewProjection {
        edges,
        ..ViewProjection::default()
    };
    let drawn = with_threads(&projection, &front(), &[shaft_thread()]).edges;
    for kept in pieces.iter().chain([&flat]).chain(&socket) {
        assert!(drawn.contains(kept), "{kept:?} in {drawn:?}");
    }
    // The helices and the crests' outlines are gone all the same.
    assert_eq!(
        drawn
            .iter()
            .filter(|e| matches!(e.curve, ViewCurve::Polyline(..)))
            .count(),
        pieces.len(),
        "{drawn:?}"
    );
    assert!(runs(&drawn, ViewEdgeKind::Sharp, MAJOR / 2.0, 30.0));
}

#[test]
fn a_triangulated_threads_straight_pieces_go_with_it() {
    // The threaded shaft as a triangulated view gives it: each half turn of
    // its helices as twelve straight pieces; a cross hole's circle and a
    // hex socket's hidden lines (sides and drill point) within its outline.
    let mut edges = vec![
        line([0.0, 4.0], [10.0, 4.0]),
        line([0.0, -4.0], [10.0, -4.0]),
        line([0.0, -4.0], [0.0, 4.0]),
        line([30.0, -4.0], [30.0, 4.0]),
    ];
    let mut helices = Vec::new();
    for k in 0..16 {
        for radius in [MAJOR / 2.0, MINOR / 2.0] {
            let at = |i: i32| {
                let a = f64::from(i) / 12.0 * std::f64::consts::PI;
                [10.0 + PITCH * (f64::from(k) + a / TAU), radius * a.cos()]
            };
            for i in 0..12 {
                helices.push(line(at(i), at(i + 1)));
            }
        }
    }
    let hole = arc([20.0, 0.0], 1.5, 0.0, TAU);
    let socket: Vec<ViewEdge> = [
        ([25.0, 2.0], [30.0, 2.0]),
        ([25.0, -2.0], [30.0, -2.0]),
        ([25.0, 2.0], [24.0, 0.0]),
        ([25.0, -2.0], [24.0, 0.0]),
    ]
    .into_iter()
    .map(|(a, b)| kind_line(ViewEdgeKind::Sharp, false, a, b))
    .collect();
    edges.extend(helices.iter().cloned());
    edges.push(hole.clone());
    edges.extend(socket.iter().cloned());
    let projection = ViewProjection {
        edges,
        polygonal: true,
        ..ViewProjection::default()
    };
    let thread = ThreadInput {
        source: None,
        ..shaft_thread()
    };
    let drawn = with_threads(&projection, &front(), &[thread]).edges;
    assert!(helices.iter().all(|h| !drawn.contains(h)), "{drawn:?}");
    assert!(drawn.contains(&hole), "{drawn:?}");
    for kept in &socket {
        assert!(drawn.contains(kept), "{kept:?} in {drawn:?}");
    }
    // Drawn by convention over the half turns, from 10 to 29.375.
    for side in [-1.0, 1.0] {
        assert!(
            runs(&drawn, ViewEdgeKind::Sharp, side * MAJOR / 2.0, 29.0),
            "{drawn:?}"
        );
        assert!(
            runs(&drawn, ViewEdgeKind::ThreadRoot, side * MINOR / 2.0, 29.0),
            "{drawn:?}"
        );
    }
}

#[test]
fn a_bore_below_a_tapped_hole_stays_end_on() {
    // A block (shape 0) with an M8 hole tapped along X from its face at 30
    // to 15 and drilled on with 6 below it, seen from that face: the tapped
    // hole's bore (the thread's minor diameter), the narrower bore's circle
    // at the bottom of the thread (mitcad#1145) and the block's outline.
    let tapped = of(0, arc([0.0, 0.0], MINOR / 2.0, 0.0, TAU));
    let below = of(0, arc([0.0, 0.0], 3.0, 0.0, TAU));
    let outline: Vec<ViewEdge> = [
        ([-10.0, -10.0], [10.0, -10.0]),
        ([10.0, -10.0], [10.0, 10.0]),
        ([10.0, 10.0], [-10.0, 10.0]),
        ([-10.0, 10.0], [-10.0, -10.0]),
    ]
    .into_iter()
    .map(|(a, b)| of(0, line(a, b)))
    .collect();
    let mut edges = vec![tapped, below.clone()];
    edges.extend(outline.iter().cloned());
    let thread = ThreadInput {
        start: [30.0, 0.0, 0.0],
        end: [15.0, 0.0, 0.0],
        major: MAJOR,
        minor: MINOR,
        internal: true,
        taper: 0.0,
        source: Some(0),
        start_known: false,
    };
    let projection = ViewProjection {
        edges,
        ..ViewProjection::default()
    };
    let drawn = with_threads(&projection, &right(), &[thread]).edges;
    assert!(drawn.contains(&below), "{drawn:?}");
    // The tapped bore's own circle gives way to the convention's crest
    // circle, which carries the block's source (mitcad#4573) and so may
    // equal it: the two arcs counted below show it is drawn once.
    for kept in &outline {
        assert!(drawn.contains(kept), "{kept:?} in {drawn:?}");
    }
    // The crest circle (the minor diameter) whole and wide, the root (the
    // major) a narrow three-quarter arc: what the convention added.
    let arcs: Vec<(f64, f64, Pen)> = drawn
        .iter()
        .filter(|e| **e != below && !outline.contains(e))
        .filter_map(|e| match e.curve {
            ViewCurve::Arc {
                radius, start, end, ..
            } => Some((radius, end - start, edge_pen(e.visible, e.kind))),
            _ => None,
        })
        .collect();
    assert_eq!(arcs.len(), 2, "{arcs:?}");
    assert!(
        arcs.iter()
            .any(|a| same(a.0, MINOR / 2.0) && same(a.1, TAU) && a.2 == Pen::Thick),
        "{arcs:?}"
    );
    assert!(
        arcs.iter()
            .any(|a| same(a.0, MAJOR / 2.0) && a.1 < 0.76 * TAU && a.2 == Pen::Thin),
        "{arcs:?}"
    );
}

#[test]
fn a_flat_on_a_thread_stays_end_on() {
    // The M8 shaft from its threaded end with a flat 3.5 from the axis:
    // what the flat leaves of the crest circle, the root circle, and the
    // flat's chord across the crest circle, which dips inside the thread's
    // circles but is none of them.
    let half_chord = (MAJOR * MAJOR / 4.0 - 3.5 * 3.5).sqrt();
    let cut = half_chord.atan2(3.5);
    let crest = arc([0.0, 0.0], MAJOR / 2.0, cut, TAU - cut);
    let chord = line([3.5, -half_chord], [3.5, half_chord]);
    let edges = vec![
        crest.clone(),
        arc([0.0, 0.0], MINOR / 2.0, 0.0, TAU),
        chord.clone(),
    ];
    let thread = ThreadInput {
        start: [30.0, 0.0, 0.0],
        end: [10.0, 0.0, 0.0],
        major: MAJOR,
        minor: MINOR,
        internal: false,
        taper: 0.0,
        source: None,
        start_known: false,
    };
    let projection = ViewProjection {
        edges,
        ..ViewProjection::default()
    };
    let drawn = with_threads(&projection, &right(), &[thread]).edges;
    assert!(drawn.contains(&chord), "{drawn:?}");
    assert!(!drawn.contains(&crest), "{drawn:?}");
    assert_eq!(drawn.len(), 1 + 2, "{drawn:?}");
}

const FRAC_1_SQRT_2: f64 = std::f64::consts::FRAC_1_SQRT_2;
const FRAC_1_SQRT_3: f64 = 0.577_350_269_189_625_8;

// --- Coincident lines drawn once (mitcad#2772) ---------------------------

fn hidden(a: P2, b: P2) -> ViewEdge {
    kind_line(ViewEdgeKind::Sharp, false, a, b)
}

fn hidden_arc(center: P2, radius: f64, start: f64, end: f64) -> ViewEdge {
    ViewEdge {
        visible: false,
        ..arc(center, radius, start, end)
    }
}

/// The spans along x of the lines at height `y` that are hidden or not.
fn spans_at(edges: &[ViewEdge], visible: bool, y: f64) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = edges
        .iter()
        .filter(|e| e.visible == visible)
        .filter_map(|e| match e.curve {
            ViewCurve::Line(a, b) if same(a[1], y) && same(b[1], y) => {
                Some([a[0].min(b[0]), a[0].max(b[0])])
            }
            _ => None,
        })
        .collect();
    out.sort_by(|p, q| p[0].total_cmp(&q[0]));
    out
}

fn hidden_arcs(edges: &[ViewEdge]) -> Vec<(P2, f64, f64, f64)> {
    edges
        .iter()
        .filter(|e| !e.visible)
        .filter_map(|e| match e.curve {
            ViewCurve::Arc {
                center,
                radius,
                start,
                end,
            } => Some((center, radius, start, end)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_hollow_parts_inner_edges_one_over_another_are_one_hidden_line() {
    // The front view of a closed hollow part 130 wide and 38 high whose
    // cavity's top lies 12 below its top: the cavity's edges at the front
    // and at the back fall on one another, the back ones running the other
    // way and on past the front ones' rounded corner (R6), the front top
    // one in two pieces where the hidden-line removal split it. Each
    // pattern starting from its own end, they filled each other's gaps and
    // read as continuous lines.
    let edges = vec![
        line([0.0, 0.0], [130.0, 0.0]),
        line([130.0, 0.0], [130.0, 38.0]),
        line([130.0, 38.0], [0.0, 38.0]),
        line([0.0, 38.0], [0.0, 0.0]),
        // At the front.
        hidden([6.0, 26.0], [60.0, 26.0]),
        hidden([60.0, 26.0], [118.0, 26.0]),
        hidden([6.0, 6.0], [118.0, 6.0]),
        hidden([6.0, 6.0], [6.0, 26.0]),
        hidden_arc([118.0, 20.0], 6.0, 0.0, FRAC_PI_2),
        // At the back.
        hidden([124.0, 26.0], [6.0, 26.0]),
        hidden([118.0, 6.0], [6.0, 6.0]),
        hidden([6.0, 26.0], [6.0, 6.0]),
        hidden([124.0, 6.0], [124.0, 20.0]),
    ];
    let drawn = simplified(&edges, 1.0);
    assert_eq!(spans_at(&drawn, false, 26.0), [[6.0, 124.0]], "{drawn:?}");
    assert_eq!(spans_at(&drawn, false, 6.0), [[6.0, 118.0]], "{drawn:?}");
    let left: Vec<_> = lines(&drawn)
        .into_iter()
        .filter(|(a, b)| same(a[0], 6.0) && same(b[0], 6.0))
        .collect();
    assert_eq!(left.len(), 1, "{drawn:?}");
    // The visible outline and the lines on nothing else as they were.
    for kept in [
        &edges[0], &edges[1], &edges[2], &edges[3], &edges[8], &edges[12],
    ] {
        assert!(drawn.contains(kept), "{kept:?} in {drawn:?}");
    }
    assert_eq!(drawn.len(), 4 + 3 + 2, "{drawn:?}");
    // The view's lines as they are: none of them was changed.
    assert_eq!(simplified(&drawn, 1.0), drawn);
}

#[test]
fn only_dashed_lines_on_one_another_are_drawn_once() {
    // Hidden lines on one line but apart, and parallel ones farther apart
    // than the tolerance on the sheet: as they were.
    let apart = vec![
        hidden([0.0, 0.0], [10.0, 0.0]),
        hidden([20.0, 0.0], [30.0, 0.0]),
        hidden([0.0, 0.1], [30.0, 0.1]),
    ];
    assert_eq!(simplified(&apart, 1.0), apart);
    // At 1:20 the parallel ones are 0.005 apart on the sheet: one line.
    let close = vec![
        hidden([0.0, 0.0], [60.0, 0.0]),
        hidden([10.0, 0.1], [65.0, 0.1]),
    ];
    let drawn = simplified(&close, 0.05);
    assert_eq!(drawn.len(), 1, "{drawn:?}");
    assert_eq!(spans_at(&drawn, false, 0.0), [[0.0, 65.0]], "{drawn:?}");
    // Continuous lines over one another stay: they draw alike either way.
    let solid = vec![
        line([0.0, 0.0], [50.0, 0.0]),
        line([50.0, 0.0], [10.0, 0.0]),
        kind_line(ViewEdgeKind::Smooth, true, [0.0, 5.0], [50.0, 5.0]),
        kind_line(ViewEdgeKind::Smooth, true, [0.0, 5.0], [50.0, 5.0]),
    ];
    assert_eq!(simplified(&solid, 1.0), solid);
    // A visible line from the kernel keeps its own pen: left alone even
    // over another.
    let mut own = line([0.0, 0.0], [50.0, 0.0]);
    own.source = Some(0);
    let kernel = vec![own.clone(), own];
    assert_eq!(simplified(&kernel, 1.0), kernel);
    // Up bend lines the drawing adds (long dash dotted) over one another:
    // one, down bends (another pattern) beside them left alone.
    let up = ViewEdgeKind::Bend { up: true };
    let down = ViewEdgeKind::Bend { up: false };
    let bends = vec![
        kind_line(up, true, [0.0, 0.0], [0.0, 40.0]),
        kind_line(up, true, [0.0, 30.0], [0.0, 60.0]),
        kind_line(down, true, [0.0, 50.0], [0.0, 80.0]),
    ];
    let drawn = simplified(&bends, 1.0);
    assert_eq!(drawn.len(), 2, "{drawn:?}");
    assert!(drawn.contains(&bends[2]), "{drawn:?}");
    assert!(
        drawn.iter().any(|e| e.kind == up
            && match e.curve {
                ViewCurve::Line(a, b) =>
                    (near(a, [0.0, 0.0]) && near(b, [0.0, 60.0]))
                        || (near(a, [0.0, 60.0]) && near(b, [0.0, 0.0])),
                _ => false,
            }),
        "{drawn:?}"
    );
}

#[test]
fn coincident_lines_are_found_whichever_way_they_run() {
    // Along x, one a hair below it (its direction just under 0, the
    // other's at pi): one line.
    let edges = vec![
        hidden([0.0, 0.0], [50.0, -1e-9]),
        hidden([80.0, 0.0], [40.0, 0.0]),
        hidden([70.0, 1e-9], [100.0, 0.0]),
    ];
    let drawn = simplified(&edges, 1.0);
    assert_eq!(drawn.len(), 1, "{drawn:?}");
    assert_eq!(spans_at(&drawn, false, 0.0), [[0.0, 100.0]], "{drawn:?}");
    // Upright and slanted ones too.
    let edges = vec![
        hidden([5.0, 0.0], [5.0, 20.0]),
        hidden([5.0, 30.0], [5.0, 10.0]),
        hidden([0.0, 0.0], [20.0, 20.0]),
        hidden([30.0, 30.0], [10.0, 10.0]),
    ];
    let drawn = simplified(&edges, 1.0);
    assert_eq!(drawn.len(), 2, "{drawn:?}");
    assert!(has_line(&drawn, [5.0, 0.0], [5.0, 30.0]), "{drawn:?}");
    assert!(has_line(&drawn, [0.0, 0.0], [30.0, 30.0]), "{drawn:?}");
}

#[test]
fn hidden_arcs_on_one_circle_are_one_arc() {
    // Overlapping quarters: one half.
    let edges = vec![
        hidden_arc([0.0, 0.0], 6.0, 0.0, FRAC_PI_2),
        hidden_arc([0.0, 0.0], 6.0, FRAC_PI_2 / 2.0, 2.0 * FRAC_PI_2),
    ];
    let arcs = hidden_arcs(&simplified(&edges, 1.0));
    assert_eq!(arcs.len(), 1, "{arcs:?}");
    let (center, radius, start, end) = arcs[0];
    assert!(near(center, [0.0, 0.0]) && same(radius, 6.0), "{arcs:?}");
    assert!(same(start, 0.0) && same(end, 2.0 * FRAC_PI_2), "{arcs:?}");
    // Across the turn from 2 pi to 0.
    let edges = vec![
        hidden_arc([10.0, 10.0], 6.0, 5.0, 7.0),
        hidden_arc([10.0, 10.0], 6.0, 0.2, 1.0),
    ];
    let arcs = hidden_arcs(&simplified(&edges, 1.0));
    assert_eq!(arcs.len(), 1, "{arcs:?}");
    let (_, _, start, end) = arcs[0];
    assert!(same(start, 5.0) && same(end, 1.0 + TAU), "{arcs:?}");
    // Round the whole circle: the circle.
    let edges = vec![
        hidden_arc([0.0, 0.0], 6.0, 0.0, 4.0),
        hidden_arc([0.0, 0.0], 6.0, 3.0, 6.5),
    ];
    let arcs = hidden_arcs(&simplified(&edges, 1.0));
    assert_eq!(arcs.len(), 1, "{arcs:?}");
    let (_, _, start, end) = arcs[0];
    assert!(same(start, 0.0) && same(end, TAU), "{arcs:?}");
    // Another radius, or apart on the circle: as they were.
    let edges = vec![
        hidden_arc([0.0, 0.0], 6.0, 0.0, 1.0),
        hidden_arc([0.0, 0.0], 6.5, 0.0, 1.0),
        hidden_arc([0.0, 0.0], 6.0, 2.0, 3.0),
    ];
    assert_eq!(simplified(&edges, 1.0), edges);
}

/// The lines near a curve are those near each of its points (mitcad#6056:
/// the cells about it are looked up once, not again for each point), but
/// the curve's own.
#[test]
fn the_lines_near_a_curve_are_those_near_each_of_its_points() {
    let mut edges = Vec::new();
    for k in 0..40 {
        let y = f64::from(k) * 0.7;
        edges.push(line([0.0, y], [30.0, y + f64::from(k % 5)]));
        edges.push(arc([f64::from(k), 10.0], 1.0 + 0.2 * y, 0.0, 4.0));
    }
    let snake = (0..60)
        .map(|k| [f64::from(k) * 0.5, 12.0 + (f64::from(k) * 0.4).sin() * 9.0])
        .collect();
    edges.push(polyline(ViewEdgeKind::Sharp, snake));
    let work: Vec<Option<ViewEdge>> = edges.into_iter().map(Some).collect();
    let slots: Vec<usize> = (0..work.len()).collect();
    let grid = grid_of(&work, &slots, 0.5);
    let mut some = 0;
    for slot in slots {
        let curve = &work[slot].as_ref().unwrap().curve;
        let mut each: Vec<usize> = fine_points(curve, grid.cell / 2.0, 100_000)
            .into_iter()
            .flat_map(|p| grid.near(p))
            .filter(|&other| other != slot)
            .collect();
        each.sort_unstable();
        each.dedup();
        some += usize::from(!each.is_empty() && each.len() + 1 < work.len());
        assert_eq!(near_curve(&grid, curve, slot), each, "line {slot}");
    }
    assert!(some > 0, "every line near all the others or none");
}

// --- Coincident polylines and splines, hidden under visible (mitcad#2780) --

/// A spline through `points` (of degree 1: the convention reads its
/// polyline).
fn spline(visible: bool, points: Vec<P2>) -> ViewEdge {
    let n = points.len();
    let knots = std::iter::once(0.0)
        .chain((0..n).map(|i| i as f64))
        .chain(std::iter::once(n.saturating_sub(1) as f64))
        .collect();
    ViewEdge {
        visible,
        kind: ViewEdgeKind::Sharp,
        curve: ViewCurve::Spline(ViewSpline {
            degree: 1,
            knots,
            poles: points.clone(),
            weights: Vec::new(),
            points,
        }),
        source: None,
    }
}

fn hidden_polyline(points: Vec<P2>) -> ViewEdge {
    ViewEdge {
        visible: false,
        ..polyline(ViewEdgeKind::Sharp, points)
    }
}

/// Points on a wave (neither straight nor round) from `from` to `to` along
/// x, `step` apart.
fn wave(from: f64, to: f64, step: f64) -> Vec<P2> {
    let n = ((to - from) / step).round() as usize;
    (0..=n)
        .map(|i| {
            let x = from + (to - from) * i as f64 / n as f64;
            [x, 2.0 * (x / 10.0).sin()]
        })
        .collect()
}

/// The polylines among some lines, hidden or not.
fn polylines(edges: &[ViewEdge], visible: bool) -> Vec<Vec<P2>> {
    edges
        .iter()
        .filter(|e| e.visible == visible)
        .filter_map(|e| match &e.curve {
            ViewCurve::Polyline(points) => Some(points.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_reported_hollow_parts_hidden_runs_are_drawn_once() {
    // The front view of the reported part as the kernel can give it: 130
    // wide and 38 high, its top edge on the right rounded by R18 (centre
    // 112, 20), its upright corner on the right rounded by R18 too (seen
    // from the front, its tangent edge a visible thin line at x 112); the
    // cavity 12 below its top, 6 above its bottom and 12 in from its left,
    // its corners R6 about the same centres. The cavity's edges at the
    // back are splines of the shelled body that run straight and a
    // triangulated quarter circle; the inner corner's tangent edge, hidden,
    // lies on the outer one's at x 112.
    let quarter: Vec<P2> = (0..=6)
        .map(|k| arc_point([112.0, 20.0], 6.0, f64::from(k) * FRAC_PI_2 / 6.0))
        .collect();
    let edges = vec![
        line([0.0, 0.0], [130.0, 0.0]),
        line([130.0, 0.0], [130.0, 20.0]),
        arc([112.0, 20.0], 18.0, 0.0, FRAC_PI_2),
        line([112.0, 38.0], [0.0, 38.0]),
        line([0.0, 38.0], [0.0, 0.0]),
        kind_line(ViewEdgeKind::Smooth, true, [112.0, 0.0], [112.0, 38.0]),
        // At the front.
        hidden([12.0, 26.0], [112.0, 26.0]),
        hidden_arc([112.0, 20.0], 6.0, 0.0, FRAC_PI_2),
        hidden([118.0, 20.0], [118.0, 6.0]),
        hidden([112.0, 6.0], [12.0, 6.0]),
        hidden([12.0, 6.0], [12.0, 26.0]),
        kind_line(ViewEdgeKind::Smooth, false, [112.0, 6.0], [112.0, 26.0]),
        // At the back.
        spline(
            false,
            vec![[112.0, 26.0], [80.0, 26.0], [40.0, 26.0], [12.0, 26.0]],
        ),
        hidden_polyline(quarter),
        spline(false, vec![[12.0, 6.0], [60.0, 6.0], [112.0, 6.0]]),
    ];
    let drawn = simplified(&edges, 1.0);
    // Each long inner run one hidden line.
    assert_eq!(spans_at(&drawn, false, 26.0), [[12.0, 112.0]], "{drawn:?}");
    assert_eq!(spans_at(&drawn, false, 6.0), [[12.0, 112.0]], "{drawn:?}");
    // The inner corner one arc.
    let arcs = hidden_arcs(&drawn);
    assert_eq!(arcs.len(), 1, "{drawn:?}");
    let (center, radius, start, end) = arcs[0];
    assert!(near(center, [112.0, 20.0]) && same(radius, 6.0), "{arcs:?}");
    let ends = [
        arc_point(center, radius, start),
        arc_point(center, radius, end),
    ];
    assert!(near(ends[0], [118.0, 20.0]), "{arcs:?}");
    assert!(near(ends[1], [112.0, 26.0]), "{arcs:?}");
    // No hidden line on the visible tangent edge, which stays.
    assert!(
        !drawn.iter().any(|e| !e.visible
            && matches!(e.curve, ViewCurve::Line(a, b) if same(a[0], 112.0) && same(b[0], 112.0))),
        "{drawn:?}"
    );
    // The visible lines and the cavity's sides as they were; no polyline
    // or spline left.
    for kept in edges[..6].iter().chain([&edges[8], &edges[10]]) {
        assert!(drawn.contains(kept), "{kept:?} in {drawn:?}");
    }
    assert!(
        drawn
            .iter()
            .all(|e| matches!(e.curve, ViewCurve::Line(..) | ViewCurve::Arc { .. })),
        "{drawn:?}"
    );
    assert_eq!(drawn.len(), 6 + 5, "{drawn:?}");
    assert_eq!(simplified(&drawn, 1.0), drawn);
}

#[test]
fn straight_and_round_polylines_join_the_lines_and_arcs_they_lie_on() {
    // A straight hidden polyline over part of a hidden line and on past
    // it: one line.
    let edges = vec![
        hidden([0.0, 0.0], [50.0, 0.0]),
        hidden_polyline(vec![[30.0, 0.0], [45.0, 0.0], [60.0, 0.0], [80.0, 0.0]]),
    ];
    let drawn = simplified(&edges, 1.0);
    assert_eq!(drawn.len(), 1, "{drawn:?}");
    assert_eq!(spans_at(&drawn, false, 0.0), [[0.0, 80.0]], "{drawn:?}");
    // A round spline going clockwise over half a hidden arc: one arc, from
    // the arc's start to the spline's end.
    let back: Vec<P2> = (0..=8)
        .map(|k| arc_point([0.0, 0.0], 10.0, 2.0 - f64::from(k) * 0.125))
        .collect();
    let edges = vec![hidden_arc([0.0, 0.0], 10.0, 0.0, 1.5), spline(false, back)];
    let arcs = hidden_arcs(&simplified(&edges, 1.0));
    assert_eq!(arcs.len(), 1, "{arcs:?}");
    let (center, radius, start, end) = arcs[0];
    assert!(near(center, [0.0, 0.0]) && same(radius, 10.0), "{arcs:?}");
    assert!(
        near(arc_point(center, radius, start), [10.0, 0.0]),
        "{arcs:?}"
    );
    assert!(
        near(
            arc_point(center, radius, end),
            arc_point([0.0, 0.0], 10.0, 2.0)
        ),
        "{arcs:?}"
    );
    // Apart along their line, or a polyline that turns back: as they were.
    let edges = vec![
        hidden([0.0, 0.0], [20.0, 0.0]),
        hidden_polyline(vec![[30.0, 0.0], [40.0, 0.0]]),
        hidden_polyline(vec![[0.0, 5.0], [20.0, 5.0], [10.0, 5.0]]),
    ];
    assert_eq!(simplified(&edges, 1.0), edges);
}

#[test]
fn free_form_hidden_curves_on_one_another_are_drawn_once() {
    // One wave twice, sampled apart and the other way round: one of them.
    let mut other = wave(0.0, 60.0, 2.5);
    other.reverse();
    let edges = vec![hidden_polyline(wave(0.0, 60.0, 2.0)), spline(false, other)];
    let drawn = simplified(&edges, 1.0);
    assert_eq!(drawn, [edges[1].clone()], "{drawn:?}");
    // Overlapping in part: the first keeps its stretch before the second.
    let edges = vec![
        hidden_polyline(wave(0.0, 60.0, 2.0)),
        hidden_polyline(wave(40.0, 100.0, 2.5)),
    ];
    let drawn = simplified(&edges, 1.0);
    assert_eq!(drawn.len(), 2, "{drawn:?}");
    assert!(drawn.contains(&edges[1]), "{drawn:?}");
    let rest = polylines(&drawn, false);
    let first = &rest[0];
    assert!(near(first[0], [0.0, 0.0]), "{first:?}");
    assert!(same(first[first.len() - 1][0], 40.0), "{first:?}");
    // The wave beside it, farther than the tolerance: both stay.
    let lifted: Vec<P2> = wave(0.0, 60.0, 2.0)
        .into_iter()
        .map(|p| [p[0], p[1] + 0.1])
        .collect();
    let edges = vec![
        hidden_polyline(wave(0.0, 60.0, 2.0)),
        hidden_polyline(lifted),
    ];
    assert_eq!(simplified(&edges, 1.0), edges);
}

#[test]
fn hidden_lines_are_left_out_where_they_lie_on_visible_ones() {
    // Partly under a visible line (a kernel's, with its body): the rest
    // stays; wholly under one: gone; beside or across it: as it was.
    let mut seen = line([0.0, 0.0], [100.0, 0.0]);
    seen.source = Some(0);
    let edges = vec![
        seen,
        hidden([20.0, 0.0], [140.0, 0.0]),
        line([0.0, 20.0], [50.0, 20.0]),
        hidden([40.0, 20.0], [10.0, 20.0]),
        hidden([0.0, 0.1], [100.0, 0.1]),
        hidden([50.0, -10.0], [50.0, 10.0]),
    ];
    let drawn = simplified(&edges, 1.0);
    assert_eq!(spans_at(&drawn, false, 0.0), [[100.0, 140.0]], "{drawn:?}");
    assert_eq!(spans_at(&drawn, true, 0.0), [[0.0, 100.0]], "{drawn:?}");
    assert!(spans_at(&drawn, false, 20.0).is_empty(), "{drawn:?}");
    for kept in [&edges[0], &edges[2], &edges[4], &edges[5]] {
        assert!(drawn.contains(kept), "{kept:?} in {drawn:?}");
    }
    assert_eq!(drawn.len(), 5, "{drawn:?}");
    // A hidden arc under part of a visible one on its circle: the rest.
    let edges = vec![
        arc([0.0, 50.0], 6.0, FRAC_PI_2, 4.0),
        hidden_arc([0.0, 50.0], 6.0, 0.0, 3.0),
    ];
    let arcs = hidden_arcs(&simplified(&edges, 1.0));
    assert_eq!(arcs.len(), 1, "{arcs:?}");
    let (_, _, start, end) = arcs[0];
    assert!(same(start, 0.0) && same(end, FRAC_PI_2), "{arcs:?}");
    // A hidden free-form curve under a visible one over its first half.
    let edges = vec![
        polyline(ViewEdgeKind::Sharp, wave(0.0, 30.0, 2.5)),
        hidden_polyline(wave(0.0, 60.0, 2.0)),
    ];
    let drawn = simplified(&edges, 1.0);
    assert!(drawn.contains(&edges[0]), "{drawn:?}");
    let rest = polylines(&drawn, false);
    assert_eq!(rest.len(), 1, "{drawn:?}");
    assert!(same(rest[0][0][0], 30.0), "{rest:?}");
    assert!(same(rest[0][rest[0].len() - 1][0], 60.0), "{rest:?}");
    // Lines the drawing adds in a dashed pen (an up bend's long dash
    // dotted) do not hide one: both stay.
    let edges = vec![
        kind_line(
            ViewEdgeKind::Bend { up: true },
            true,
            [0.0, 0.0],
            [0.0, 40.0],
        ),
        hidden([0.0, 0.0], [0.0, 40.0]),
    ];
    assert_eq!(simplified(&edges, 1.0), edges);
}

// --- Tangent edges and short pieces drawn whole (mitcad#2976) --------------

fn smooth_arc(visible: bool, center: P2, radius: f64, start: f64, end: f64) -> ViewEdge {
    ViewEdge {
        visible,
        kind: ViewEdgeKind::Smooth,
        ..arc(center, radius, start, end)
    }
}

/// A half circle of radius `radius` about the origin in four tangent edge
/// pieces, as the quick path fits a fillet's boundary.
fn tangent_pieces(visible: bool, radius: f64) -> Vec<ViewEdge> {
    (0..4)
        .map(|k| {
            let step = FRAC_PI_2 / 2.0;
            smooth_arc(
                visible,
                [0.0, 0.0],
                radius,
                f64::from(k) * step,
                f64::from(k + 1) * step,
            )
        })
        .collect()
}

#[test]
fn a_seen_tangent_edge_beside_a_hidden_line_stays() {
    // Seen from above at 1:2 (the visible pen's 0.7 mm twice is 1.4 mm in
    // the view): a tube's hidden end circle (R10) behind a fillet whose
    // seen tangent edge runs 1 mm inside it, in pieces. A hidden line is
    // drawn after a seen one by ISO 128: the tangent edge stays whole.
    let mut edges = vec![hidden_arc([0.0, 0.0], 10.0, 0.0, TAU)];
    edges.extend(tangent_pieces(true, 9.0));
    let drawn = simplified(&edges, 0.5);
    for kept in &edges {
        assert!(drawn.contains(kept), "{kept:?} in {drawn:?}");
    }
    assert_eq!(drawn.len(), edges.len(), "{drawn:?}");
    // Beside a seen circle all its pieces go: they would merge with it.
    let mut edges = vec![arc([0.0, 0.0], 10.0, 0.0, TAU)];
    edges.extend(tangent_pieces(true, 9.0));
    assert_eq!(simplified(&edges, 0.5), vec![edges[0].clone()]);
    // A hidden tangent edge beside a seen or a hidden circle goes.
    for circle in [
        arc([0.0, 0.0], 10.0, 0.0, TAU),
        hidden_arc([0.0, 0.0], 10.0, 0.0, TAU),
    ] {
        let mut edges = vec![circle];
        edges.extend(tangent_pieces(false, 9.0));
        assert_eq!(simplified(&edges, 0.5), vec![edges[0].clone()]);
    }
}

#[test]
fn a_tangent_edge_running_into_an_outline_stays_whole() {
    // An isometric view's tangent edge that runs into the outline (y 0) at
    // a shallow angle, in four pieces: the last one lies within the pen
    // of the outline all along, the others do not. It is drawn whole.
    let outline = kind_line(ViewEdgeKind::Outline, true, [0.0, 0.0], [40.0, 0.0]);
    let points = [
        [0.0, 5.0],
        [10.0, 10.0 / 3.0],
        [20.0, 5.0 / 3.0],
        [26.0, 2.0 / 3.0],
        [30.0, 0.0],
    ];
    let mut edges = vec![outline.clone()];
    for w in points.windows(2) {
        edges.push(kind_line(ViewEdgeKind::Smooth, true, w[0], w[1]));
    }
    assert_eq!(simplified(&edges, 1.0), edges);
    // One within half a millimetre of it all along goes, all its pieces.
    let mut edges = vec![outline.clone()];
    let close = [[0.0, 0.5], [10.0, 0.4], [20.0, 0.3], [30.0, 0.2]];
    for w in close.windows(2) {
        edges.push(kind_line(ViewEdgeKind::Smooth, true, w[0], w[1]));
    }
    assert_eq!(simplified(&edges, 1.0), vec![outline]);
}

#[test]
fn a_run_of_short_pieces_stays_whole() {
    // An outline drawn in pieces where it runs onto a fillet: a line, six
    // pieces of 0.25 mm and a line. Each piece is shorter than the visible
    // pen (0.35 mm); together they are 1.5 mm long, a gap the lines' round
    // caps would not cover, and they stay.
    let outline = |a: P2, b: P2| kind_line(ViewEdgeKind::Outline, true, a, b);
    let mut edges = vec![outline([0.0, 0.0], [10.0, 0.0])];
    for k in 0..6 {
        let x = 10.0 + 0.25 * f64::from(k);
        edges.push(outline([x, 0.0], [x + 0.25, 0.0]));
    }
    edges.push(outline([11.5, 0.0], [20.0, 0.0]));
    assert_eq!(simplified(&edges, 1.0), edges);
    // One short piece, or two together shorter than the pen, still go.
    let one = vec![
        outline([0.0, 0.0], [10.0, 0.0]),
        outline([10.0, 0.0], [10.2, 0.0]),
        outline([10.2, 0.0], [20.0, 0.0]),
    ];
    assert_eq!(simplified(&one, 1.0), vec![one[0].clone(), one[2].clone()]);
    let two = vec![
        outline([0.0, 0.0], [10.0, 0.0]),
        outline([10.0, 0.0], [10.15, 0.0]),
        outline([10.15, 0.0], [10.3, 0.0]),
        outline([10.3, 0.0], [20.0, 0.0]),
    ];
    assert_eq!(simplified(&two, 1.0), vec![two[0].clone(), two[3].clone()]);
    // At 1:2 the run is 0.75 mm on the sheet, longer than the pen too.
    assert_eq!(simplified(&edges, 0.5), edges);
}

// --- A frame's rounded tubes in an oblique view (mitcad#3344) ---------------

/// A tube 1000 long with rounded corners seen from an angle, as the
/// projection gives it: its axis along x, its end faces diamonds of
/// half-diagonal `S` (a 50 mm tube), the corner facing the eye at
/// (S, 0) rounded by an arc of radius 4 at each end, the tube's outlines
/// along its upper and lower corners, and the rounded corner's two
/// tangent edges along the tube from one end's arc to the other's.
/// `pieces`: each tangent edge in two pieces, a short one at the near end
/// and the rest, as the quick path can fit it.
fn oblique_tube(pieces: bool) -> Vec<ViewEdge> {
    const S: f64 = 50.0 * FRAC_1_SQRT_2;
    const L: f64 = 1000.0;
    let r = 4.0;
    let q = r * FRAC_1_SQRT_2;
    let at = |p: P2, dx: f64| [p[0] + dx, p[1]];
    let mut edges = Vec::new();
    for dx in [0.0, L] {
        let center = [S - r * std::f64::consts::SQRT_2 + dx, 0.0];
        edges.push(line([dx, S], [S - q + dx, q]));
        edges.push(arc(
            center,
            r,
            -std::f64::consts::FRAC_PI_4,
            std::f64::consts::FRAC_PI_4,
        ));
        edges.push(line([S - q + dx, -q], [dx, -S]));
    }
    edges.push(line([0.0, -S], [-S, 0.0]));
    edges.push(line([-S, 0.0], [0.0, S]));
    edges.push(kind_line(ViewEdgeKind::Outline, true, [0.0, S], [L, S]));
    edges.push(kind_line(ViewEdgeKind::Outline, true, [0.0, -S], [L, -S]));
    for start in [[S - q, q], [S - q, -q]] {
        if pieces {
            edges.push(kind_line(ViewEdgeKind::Smooth, true, start, at(start, 5.0)));
            edges.push(kind_line(
                ViewEdgeKind::Smooth,
                true,
                at(start, 5.0),
                at(start, L),
            ));
        } else {
            edges.push(kind_line(ViewEdgeKind::Smooth, true, start, at(start, L)));
        }
    }
    edges
}

#[test]
fn a_tubes_rounded_corner_seen_from_an_angle_keeps_a_tangent_line() {
    const S: f64 = 50.0 * FRAC_1_SQRT_2;
    // At 1:20 the arcs (4 in the view, 0.2 mm on the sheet) are sharp
    // corners, and the tangent edges, 5.7 apart (0.28 mm on the sheet),
    // are drawn once: one thin line along the whole tube, where before
    // both went with the arcs they end at. It runs from the corner at one
    // end to the corner at the other (mitcad#3454), where before it
    // started where the arcs ended, 2.8 off the corners (0.14 mm on the
    // sheet), its pieces too.
    for pieces in [false, true] {
        let drawn = simplified(&oblique_tube(pieces), 0.05);
        assert!(
            drawn
                .iter()
                .all(|e| !matches!(e.curve, ViewCurve::Arc { .. })),
            "{drawn:?}"
        );
        assert!(has_line(&drawn, [0.0, S], [S, 0.0]), "{drawn:?}");
        assert!(has_line(&drawn, [S, 0.0], [0.0, -S]), "{drawn:?}");
        assert!(
            has_line(&drawn, [1000.0, S], [1000.0 + S, 0.0]),
            "{drawn:?}"
        );
        let smooth: Vec<(P2, P2)> = drawn
            .iter()
            .filter(|e| e.kind == ViewEdgeKind::Smooth)
            .filter_map(|e| match e.curve {
                ViewCurve::Line(a, b) => Some((a, b)),
                _ => None,
            })
            .collect();
        assert_eq!(smooth.len(), if pieces { 2 } else { 1 }, "{drawn:?}");
        // One line from corner to corner, all its pieces on it.
        assert!(
            smooth
                .iter()
                .all(|(a, b)| same(a[1], 0.0) && same(b[1], 0.0)),
            "{smooth:?}"
        );
        let along: f64 = smooth.iter().map(|(a, b)| (b[0] - a[0]).abs()).sum();
        assert!(same(along, 1000.0), "{smooth:?}");
        let xs: Vec<f64> = smooth.iter().flat_map(|(a, b)| [a[0], b[0]]).collect();
        assert!(
            same(xs.iter().copied().fold(f64::INFINITY, f64::min), S),
            "{smooth:?}"
        );
        assert!(
            same(
                xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                1000.0 + S
            ),
            "{smooth:?}"
        );
        if !pieces {
            assert!(has_line(&drawn, [S, 0.0], [1000.0 + S, 0.0]), "{drawn:?}");
        }
        assert!(drawn.iter().all(|e| e.visible), "{drawn:?}");
    }
    // At 1:2 the arcs and both tangent edges are drawn as they are.
    for pieces in [false, true] {
        let edges = oblique_tube(pieces);
        assert_eq!(simplified(&edges, 0.5), edges);
    }
}

#[test]
fn a_tubes_tangent_edges_beside_its_outline_follow_the_scale() {
    // The same tube from the front: its outlines at y 0 and 50, the
    // tangent edges of its rounded corners (R6) at y 6 and 44 along the
    // whole tube. At 1:20 they lie 0.3 mm from the outline on the sheet
    // all along and are left out; at 1:5 (1.2 mm) they are drawn.
    let edges = vec![
        kind_line(ViewEdgeKind::Outline, true, [0.0, 0.0], [1000.0, 0.0]),
        kind_line(ViewEdgeKind::Outline, true, [0.0, 50.0], [1000.0, 50.0]),
        line([0.0, 0.0], [0.0, 50.0]),
        line([1000.0, 0.0], [1000.0, 50.0]),
        kind_line(ViewEdgeKind::Smooth, true, [0.0, 6.0], [1000.0, 6.0]),
        kind_line(ViewEdgeKind::Smooth, true, [0.0, 44.0], [1000.0, 44.0]),
    ];
    assert_eq!(simplified(&edges, 0.05), edges[..4].to_vec());
    assert_eq!(simplified(&edges, 0.2), edges);
}

#[test]
fn close_tangent_edges_not_from_a_sharp_corner_both_stay() {
    // A fillet's two tangent edges where it runs out to a point, in an
    // isometric view at 1:2 (as cli.drawing_tube_sheet_reported's Y tube):
    // a short one within the pen of a longer one all along, neither ending
    // at a detail drawn as a sharp corner. Both are drawn, as before
    // mitcad#3344.
    let edges = vec![
        kind_line(ViewEdgeKind::Outline, true, [0.0, -20.0], [40.0, -20.0]),
        kind_line(ViewEdgeKind::Smooth, true, [0.0, 0.0], [30.0, 0.0]),
        kind_line(ViewEdgeKind::Smooth, true, [24.0, 1.0], [30.0, 0.2]),
    ];
    assert_eq!(simplified(&edges, 0.5), edges);
    // The tube's tangent edges with one end hidden behind another body
    // (no arc there) still go as one line from the end with the sharp
    // corner: the end at x 0 only.
    let tube: Vec<ViewEdge> = oblique_tube(false)
        .into_iter()
        .filter(|e| {
            ends_of(&e.curve).is_none_or(|[a, b]| a[0] < 500.0 || b[0] < 500.0)
                || e.kind == ViewEdgeKind::Outline
        })
        .collect();
    let drawn = simplified(&tube, 0.05);
    let smooth = drawn
        .iter()
        .filter(|e| e.kind == ViewEdgeKind::Smooth)
        .count();
    assert_eq!(smooth, 1, "{drawn:?}");
}

// --- A kept tangent line reaches the drawn corner (mitcad#3454) -------------

/// The drawn tangent edges' lines and polylines, as point lists.
fn smooth_paths(edges: &[ViewEdge]) -> Vec<Vec<P2>> {
    edges
        .iter()
        .filter(|e| e.kind == ViewEdgeKind::Smooth)
        .map(|e| points_of(&e.curve))
        .collect()
}

#[test]
fn a_kept_tangent_line_runs_from_the_corner_to_its_other_end() {
    // The tube with its far end hidden behind another body (no arc there):
    // the line kept starts at the near end's drawn corner (S, 0) and still
    // ends where it did at the far end, straight between them.
    const S: f64 = 50.0 * FRAC_1_SQRT_2;
    let q = 4.0 * FRAC_1_SQRT_2;
    let tube: Vec<ViewEdge> = oblique_tube(false)
        .into_iter()
        .filter(|e| {
            ends_of(&e.curve).is_none_or(|[a, b]| a[0] < 500.0 || b[0] < 500.0)
                || e.kind == ViewEdgeKind::Outline
        })
        .collect();
    let drawn = simplified(&tube, 0.05);
    let smooth = lines(
        &drawn
            .iter()
            .filter(|e| e.kind == ViewEdgeKind::Smooth)
            .cloned()
            .collect::<Vec<_>>(),
    );
    assert_eq!(smooth.len(), 1, "{drawn:?}");
    let (a, b) = smooth[0];
    let (start, end) = if a[0] < b[0] { (a, b) } else { (b, a) };
    assert!(near(start, [S, 0.0]), "{smooth:?}");
    assert!(same(end[0], S - q + 1000.0), "{smooth:?}");
    assert!(same(end[1].abs(), q), "{smooth:?}");
    // The far end at its arc again (seen, not reaching the near end's
    // corner): the line from corner to corner.
    let drawn = simplified(&oblique_tube(false), 0.05);
    assert!(has_line(&drawn, [S, 0.0], [1000.0 + S, 0.0]), "{drawn:?}");
}

#[test]
fn a_kept_tangent_polyline_moves_onto_the_corners_and_stays_straight() {
    // The tube's tangent edges as the triangulated projection gives them,
    // each a polyline of five points along the tube: the one kept at 1:20
    // lies on the line through both drawn corners, its points in their
    // order along it.
    const S: f64 = 50.0 * FRAC_1_SQRT_2;
    let tube: Vec<ViewEdge> = oblique_tube(false)
        .into_iter()
        .map(|e| match (e.kind, e.curve.clone()) {
            (ViewEdgeKind::Smooth, ViewCurve::Line(a, b)) => polyline(
                ViewEdgeKind::Smooth,
                (0..=4)
                    .map(|k| vec2::lerp(a, b, f64::from(k) / 4.0))
                    .collect(),
            ),
            _ => e,
        })
        .collect();
    let drawn = simplified(&tube, 0.05);
    let paths = smooth_paths(&drawn);
    assert_eq!(paths.len(), 1, "{drawn:?}");
    let path = &paths[0];
    assert_eq!(path.len(), 5, "{path:?}");
    assert!(path.iter().all(|p| same(p[1], 0.0)), "{path:?}");
    let (first, last) = (path[0][0].min(path[4][0]), path[0][0].max(path[4][0]));
    assert!(same(first, S) && same(last, 1000.0 + S), "{path:?}");
    assert!(
        path.windows(2)
            .all(|w| (w[1][0] - w[0][0]).abs() > 249.0 && (w[1][0] - w[0][0]).abs() < 251.0),
        "{path:?}"
    );
}

#[test]
fn tangent_lines_not_from_a_sharp_corner_keep_their_ends() {
    // At 1:5 the tube's arcs (0.8 mm on the sheet) are drawn: its tangent
    // edges both stay, each from the end of an arc, as before.
    let edges = oblique_tube(false);
    assert_eq!(simplified(&edges, 0.2), edges);
    // A hidden tangent edge running on from a seen rounding drawn as a
    // sharp corner is not moved onto it: only a tangent edge of the
    // rounding's own visibility is.
    const S: f64 = 50.0 * FRAC_1_SQRT_2;
    let q = 4.0 * FRAC_1_SQRT_2;
    let mut edges: Vec<ViewEdge> = oblique_tube(false)
        .into_iter()
        .filter(|e| e.kind != ViewEdgeKind::Smooth)
        .collect();
    let behind = kind_line(ViewEdgeKind::Smooth, false, [S - q, q], [S - q + 1000.0, q]);
    edges.push(behind.clone());
    let drawn = simplified(&edges, 0.05);
    assert!(drawn.contains(&behind), "{drawn:?}");
}

/// A block 20 wide and 10 high (Z up, shape 0) with an M8 hole tapped
/// through it along Z at x 10, cut `offset` from the hole's axis and seen
/// from the front: the cut faces' outlines on either side of the hole
/// (their sides at the bore lie on the thread's crest), the far half of the
/// thread's helices at its crest and its root, and the hole's mouth at the
/// top and the bottom, which the kernel gives as straight polylines across
/// the hole. The outlines, then the mouths.
fn tapped_block_cut(offset: f64) -> (Vec<ViewEdge>, Vec<ViewEdge>) {
    let edge = ((MINOR / 2.0).powi(2) - offset * offset).sqrt();
    let outline: Vec<ViewEdge> = [
        ([0.0, 0.0], [10.0 - edge, 0.0]),
        ([10.0 - edge, 10.0], [0.0, 10.0]),
        ([0.0, 10.0], [0.0, 0.0]),
        ([10.0 + edge, 0.0], [20.0, 0.0]),
        ([20.0, 0.0], [20.0, 10.0]),
        ([20.0, 10.0], [10.0 + edge, 10.0]),
    ]
    .into_iter()
    .map(|(a, b)| of(0, line(a, b)))
    .collect();
    let mouth = |y: f64| {
        let points = (0..=8)
            .map(|i| [10.0 - edge + 2.0 * edge * f64::from(i) / 8.0, y])
            .collect();
        of(0, polyline(ViewEdgeKind::Sharp, points))
    };
    (outline, vec![mouth(10.0), mouth(0.0)])
}

/// The thread's own lines in [`tapped_block_cut`]'s view: the cut faces'
/// sides at the bore and the far half of the helices.
fn tapped_block_thread_edges(offset: f64) -> Vec<ViewEdge> {
    let edge = ((MINOR / 2.0).powi(2) - offset * offset).sqrt();
    let mut edges = Vec::new();
    for x in [10.0 - edge, 10.0 + edge] {
        edges.push(of(0, line([x, 0.0], [x, 10.0])));
    }
    for k in 0..8 {
        for radius in [MAJOR / 2.0, MINOR / 2.0] {
            let points = (0..=12)
                .map(|i| {
                    let a = f64::from(i) / 12.0 * std::f64::consts::PI;
                    [10.0 + radius * a.cos(), PITCH * (f64::from(k) + a / TAU)]
                })
                .collect();
            edges.push(of(0, polyline(ViewEdgeKind::Sharp, points)));
        }
    }
    edges
}

#[test]
fn a_section_through_a_tapped_hole_keeps_its_mouths() {
    // mitcad#4240: the hole's mouths stay, so that the block's top and
    // bottom run on to the hole, on the hole's axis and off it; the
    // thread's own lines are replaced by ISO 6410's as before.
    let thread = ThreadInput {
        start: [10.0, 0.0, 10.0],
        end: [10.0, 0.0, 0.0],
        major: MAJOR,
        minor: MINOR,
        internal: true,
        taper: 0.0,
        source: Some(0),
        start_known: false,
    };
    let (crest, root) = (MINOR / 2.0, MAJOR / 2.0);
    for offset in [0.0, 0.5] {
        let (outline, mouths) = tapped_block_cut(offset);
        let mut edges = outline.clone();
        edges.extend(mouths.iter().cloned());
        edges.extend(tapped_block_thread_edges(offset));
        let projection = ViewProjection {
            edges,
            ..ViewProjection::default()
        };
        let drawn = with_threads(&projection, &front(), std::slice::from_ref(&thread)).edges;
        for kept in outline.iter().chain(&mouths) {
            assert!(drawn.contains(kept), "{offset}: {kept:?} in {drawn:?}");
        }
        // No helix is left: the only polylines are the mouths.
        assert_eq!(
            drawn
                .iter()
                .filter(|e| matches!(e.curve, ViewCurve::Polyline(..)))
                .count(),
            2,
            "{offset}: {drawn:?}"
        );
        // The crests (the minor diameter) wide and the roots narrow, all
        // through the block; the block's faces end the thread, so no end
        // line across it.
        for side in [-1.0, 1.0] {
            for (x, kind, pen) in [
                (10.0 + side * crest, ViewEdgeKind::Sharp, Pen::Thick),
                (10.0 + side * root, ViewEdgeKind::ThreadRoot, Pen::Thin),
            ] {
                assert!(
                    drawn.iter().any(|e| e.kind == kind
                        && edge_pen(e.visible, e.kind) == pen
                        && match e.curve {
                            ViewCurve::Line(a, b) => {
                                same(a[0], x)
                                    && same(b[0], x)
                                    && same(a[1].min(b[1]), 0.0)
                                    && same(a[1].max(b[1]), 10.0)
                            }
                            _ => false,
                        }),
                    "{offset}: {x} in {drawn:?}"
                );
            }
        }
        assert_eq!(drawn.len(), 6 + 2 + 4, "{offset}: {drawn:?}");
    }
}

#[test]
fn a_shafts_end_face_as_a_straight_polyline_ends_its_thread() {
    // The threaded shaft whose end face at 30 the kernel gives as a
    // straight polyline (mitcad#4240): it stays and ends the thread there;
    // the thread's end at 10, where no face ends it, is drawn as before.
    let end_face = polyline(
        ViewEdgeKind::Sharp,
        (0..=8).map(|i| [30.0, -4.0 + f64::from(i)]).collect(),
    );
    let mut edges: Vec<ViewEdge> = threaded_shaft()
        .into_iter()
        .filter(
            |e| !matches!(e.curve, ViewCurve::Line(a, b) if same(a[0], 30.0) && same(b[0], 30.0)),
        )
        .collect();
    edges.push(end_face.clone());
    let projection = ViewProjection {
        edges,
        ..ViewProjection::default()
    };
    let thread = ThreadInput {
        source: None,
        ..shaft_thread()
    };
    let drawn = with_threads(&projection, &front(), &[thread]).edges;
    assert!(drawn.contains(&end_face), "{drawn:?}");
    let crest = MAJOR / 2.0;
    assert!(has_line(&drawn, [10.0, -crest], [10.0, crest]), "{drawn:?}");
    assert!(
        !has_line(&drawn, [30.0, -crest], [30.0, crest]),
        "{drawn:?}"
    );
    for side in [-1.0, 1.0] {
        assert!(
            runs(&drawn, ViewEdgeKind::Sharp, side * crest, 30.0),
            "{drawn:?}"
        );
        assert!(
            runs(&drawn, ViewEdgeKind::ThreadRoot, side * MINOR / 2.0, 30.0),
            "{drawn:?}"
        );
    }
    // The plain part's three lines, the end face, four thread lines and
    // the end line at 10.
    assert_eq!(drawn.len(), 3 + 1 + 4 + 1, "{drawn:?}");
}

#[test]
fn a_threads_crests_and_end_take_its_bodys_pen_and_its_roots_stay_thin() {
    // mitcad#4573: the M8 shaft (shape 0) in a view whose line style draws
    // its body's lines extra wide. The thread's crests and its end line are
    // the shaft's lines and are drawn as extra wide as its other lines (the
    // end line was left at the plain wide pen, and read as a thin line among
    // them); its roots stay thin. Without a style the plain pens, as before.
    let projection = ViewProjection {
        edges: threaded_shaft().into_iter().map(|e| of(0, e)).collect(),
        ..ViewProjection::default()
    };
    let drawn = with_threads(&projection, &front(), &[shaft_thread()]).edges;
    let styled = crate::compose::LinePens {
        bodies: vec![(0, Pen::ExtraThick.into())],
        ..crate::compose::LinePens::default()
    };
    let plain = crate::compose::LinePens::default();
    let pens_of = |pens: &crate::compose::LinePens, a: P2, b: P2| {
        drawn
            .iter()
            .filter(|e| match e.curve {
                ViewCurve::Line(p, q) => (near(p, a) && near(q, b)) || (near(p, b) && near(q, a)),
                _ => false,
            })
            .map(|e| pens.pen(e))
            .collect::<Vec<_>>()
    };
    let (crest, root) = (MAJOR / 2.0, MINOR / 2.0);
    // The end line across the major diameter at 10.
    let end = ([10.0, -crest], [10.0, crest]);
    assert_eq!(
        pens_of(&styled, end.0, end.1),
        [Pen::ExtraThick],
        "{drawn:?}"
    );
    assert_eq!(pens_of(&plain, end.0, end.1), [Pen::Thick], "{drawn:?}");
    // The shaft's own lines beside it, as wide.
    assert_eq!(
        pens_of(&styled, [0.0, 4.0], [10.0, 4.0]),
        [Pen::ExtraThick],
        "{drawn:?}"
    );
    for side in [-1.0, 1.0] {
        let (a, b) = ([10.0, side * crest], [30.0, side * crest]);
        assert_eq!(pens_of(&styled, a, b), [Pen::ExtraThick], "{drawn:?}");
        assert_eq!(pens_of(&plain, a, b), [Pen::Thick], "{drawn:?}");
        let (a, b) = ([10.0, side * root], [30.0, side * root]);
        assert_eq!(pens_of(&styled, a, b), [Pen::Thin], "{drawn:?}");
        assert_eq!(pens_of(&plain, a, b), [Pen::Thin], "{drawn:?}");
    }
    // On the sheet as drawn: the details pass keeps the end line's pen.
    let sheet = simplified(&drawn, 1.0);
    assert_eq!(
        sheet
            .iter()
            .filter(|e| matches!(e.curve, ViewCurve::Line(p, q)
                if (near(p, [10.0, -crest]) && near(q, [10.0, crest]))
                    || (near(p, [10.0, crest]) && near(q, [10.0, -crest]))))
            .map(|e| styled.pen(e))
            .collect::<Vec<_>>(),
        [Pen::ExtraThick],
        "{sheet:?}"
    );
}

#[test]
fn a_threads_crest_circle_end_on_takes_its_bodys_pen() {
    // mitcad#4573: the M8 shaft (shape 0) seen from its threaded end, its
    // body's lines extra wide by the view's line style: the crest circle
    // as wide as they are, the root's three-quarter circle thin.
    let points = |radius: f64| -> Vec<P2> {
        (0..=32)
            .map(|i| {
                let a = TAU * f64::from(i) / 32.0;
                [radius * a.cos(), radius * a.sin()]
            })
            .collect()
    };
    let projection = ViewProjection {
        edges: vec![
            of(0, polyline(ViewEdgeKind::Sharp, points(MAJOR / 2.0))),
            of(0, polyline(ViewEdgeKind::Sharp, points(MINOR / 2.0))),
        ],
        ..ViewProjection::default()
    };
    let thread = ThreadInput {
        start: [30.0, 0.0, 0.0],
        end: [10.0, 0.0, 0.0],
        ..shaft_thread()
    };
    let drawn = with_threads(&projection, &right(), &[thread]).edges;
    let styled = crate::compose::LinePens {
        bodies: vec![(0, Pen::ExtraThick.into())],
        ..crate::compose::LinePens::default()
    };
    let arcs: Vec<(f64, Pen)> = drawn
        .iter()
        .filter_map(|e| match e.curve {
            ViewCurve::Arc { radius, .. } => Some((radius, styled.pen(e))),
            _ => None,
        })
        .collect();
    assert_eq!(arcs.len(), 2, "{drawn:?}");
    assert!(
        arcs.iter()
            .any(|(r, pen)| same(*r, MAJOR / 2.0) && *pen == Pen::ExtraThick),
        "{arcs:?}"
    );
    assert!(
        arcs.iter()
            .any(|(r, pen)| same(*r, MINOR / 2.0) && *pen == Pen::Thin),
        "{arcs:?}"
    );
}

// --- A thread whose face does not fit it (mitcad#4628) --------------------

/// An M40x3's basic minor diameter: its crests, 0.376 off a bore of 36.
const M40X3_MINOR: f64 = 36.752;
/// A custom 40 x 3.7's basic minor diameter (D - 5H/4): within its tenth of
/// a thread's depth (0.2) of a bore of 36.
const CUSTOM_40X3_7_MINOR: f64 = 35.995;

/// An internal thread of 40 and `minor` along X from 0 to 20 in a bore of
/// shape 0.
fn bore_thread(minor: f64) -> ThreadInput {
    ThreadInput {
        start: [0.0, 0.0, 0.0],
        end: [20.0, 0.0, 0.0],
        major: 40.0,
        minor,
        internal: true,
        taper: 0.0,
        source: Some(0),
        start_known: false,
    }
}

/// A section through the axis of a bore of `diameter` along X from 0 to
/// 50 (shape 0), seen from the front: its cut lines either side of the
/// axis, as lines or (`polylines`) as the straight polylines a kernel may
/// give for them, over `to` from 0.
fn bore_cut(diameter: f64, to: f64, polylines: bool) -> Vec<ViewEdge> {
    [-1.0, 1.0]
        .into_iter()
        .map(|side| {
            let y = side * diameter / 2.0;
            of(
                0,
                if polylines {
                    polyline(
                        ViewEdgeKind::Sharp,
                        (0..=8).map(|i| [to * f64::from(i) / 8.0, y]).collect(),
                    )
                } else {
                    line([0.0, y], [to, y])
                },
            )
        })
        .collect()
}

fn threaded_bore(
    edges: Vec<ViewEdge>,
    thread: ThreadInput,
    spec: &ViewSpec,
) -> (Vec<ViewEdge>, Vec<ThreadMiss>) {
    let projection = ViewProjection {
        edges,
        ..ViewProjection::default()
    };
    let (drawn, misses) = with_threads_noted(&projection, spec, &[thread]);
    (drawn.edges, misses)
}

fn roots(drawn: &[ViewEdge]) -> usize {
    drawn
        .iter()
        .filter(|e| e.kind == ViewEdgeKind::ThreadRoot)
        .count()
}

#[test]
fn a_bore_that_does_not_fit_its_thread_is_noted_and_its_lines_stay() {
    // An M40x3 on a bore of 36: no line on its crests (36.752) or roots
    // (40); the bore's lines stay and the thread is noted with both
    // diameters and the lines that show it.
    for polylines in [false, true] {
        let bore = bore_cut(36.0, 50.0, polylines);
        let (drawn, misses) = threaded_bore(bore.clone(), bore_thread(M40X3_MINOR), &front());
        assert_eq!(drawn, bore, "polylines {polylines}");
        assert_eq!(misses.len(), 1, "{misses:?}");
        let miss = &misses[0];
        assert_eq!(miss.thread, 0);
        assert!(same(miss.measured, 36.0), "{miss:?}");
        assert!(same(miss.expected, M40X3_MINOR), "{miss:?}");
        assert_eq!(miss.lines, bore, "{miss:?}");
    }
    // A bore between the crests and the roots (38) does not fit either.
    let (drawn, misses) = threaded_bore(
        bore_cut(38.0, 50.0, false),
        bore_thread(M40X3_MINOR),
        &front(),
    );
    assert_eq!(roots(&drawn), 0);
    assert_eq!(misses.len(), 1, "{misses:?}");
    assert!(same(misses[0].measured, 38.0), "{misses:?}");
}

#[test]
fn a_bore_that_fits_its_thread_draws_it_without_a_note() {
    // The reported custom 40 x 3.7 on the bore of 36, and an M40x3 on a
    // bore of its minor diameter: drawn by convention, the bore's straight
    // polylines taken for its crests as its lines are.
    for (diameter, minor) in [(36.0, CUSTOM_40X3_7_MINOR), (M40X3_MINOR, M40X3_MINOR)] {
        for polylines in [false, true] {
            let (drawn, misses) = threaded_bore(
                bore_cut(diameter, 50.0, polylines),
                bore_thread(minor),
                &front(),
            );
            assert_eq!(roots(&drawn), 2, "{diameter} {polylines}: {drawn:?}");
            assert!(misses.is_empty(), "{misses:?}");
        }
    }
}

#[test]
fn a_thread_not_drawn_for_other_reasons_is_not_noted() {
    let thread = || bore_thread(M40X3_MINOR);
    // No line of the bore in the view (hidden where the view shows no
    // hidden lines, or behind a section's plane).
    let (_, misses) = threaded_bore(Vec::new(), thread(), &front());
    assert!(misses.is_empty(), "{misses:?}");
    // A bore far from the thread's diameters (30): no face of its.
    let (_, misses) = threaded_bore(bore_cut(30.0, 50.0, false), thread(), &front());
    assert!(misses.is_empty(), "{misses:?}");
    // A bore of 36 over a quarter of the thread's length only (a short
    // counterbore at its start).
    let (_, misses) = threaded_bore(bore_cut(36.0, 5.0, false), thread(), &front());
    assert!(misses.is_empty(), "{misses:?}");
    // Another body's lines say nothing of the thread.
    let other: Vec<ViewEdge> = bore_cut(36.0, 50.0, false)
        .into_iter()
        .map(|e| of(1, e))
        .collect();
    let (_, misses) = threaded_bore(other, thread(), &front());
    assert!(misses.is_empty(), "{misses:?}");
    // A taper pipe thread's diameters change along it: not judged.
    let taper = ThreadInput {
        taper: 1.0 / 16.0,
        ..thread()
    };
    let (_, misses) = threaded_bore(bore_cut(36.0, 50.0, false), taper, &front());
    assert!(misses.is_empty(), "{misses:?}");
}

#[test]
fn a_bore_that_does_not_fit_its_thread_end_on_is_noted() {
    // The bore of 36 seen along its axis: its circle lies inside the
    // M40x3's crests (18.376) by more than the convention takes for one of
    // its lines.
    let thread = ThreadInput {
        start: [20.0, 0.0, 0.0],
        end: [0.0, 0.0, 0.0],
        ..bore_thread(M40X3_MINOR)
    };
    let circle = of(0, arc([0.0, 0.0], 18.0, 0.0, TAU));
    let (drawn, misses) = threaded_bore(vec![circle.clone()], thread.clone(), &right());
    assert_eq!(drawn, std::slice::from_ref(&circle));
    assert_eq!(misses.len(), 1, "{misses:?}");
    assert!(same(misses[0].measured, 36.0), "{misses:?}");
    assert!(same(misses[0].expected, M40X3_MINOR), "{misses:?}");
    // The custom 40 x 3.7 on it: drawn, no note.
    let custom = ThreadInput {
        minor: CUSTOM_40X3_7_MINOR,
        ..thread
    };
    let (drawn, misses) = threaded_bore(vec![circle], custom, &right());
    assert_eq!(roots(&drawn), 1, "{drawn:?}");
    assert!(misses.is_empty(), "{misses:?}");
}

// --- A thread's lines and Edit Line's pens (mitcad#4683) ------------------

#[test]
fn a_threads_crests_take_the_edges_and_the_bodys_pen_and_its_roots_stay_thin() {
    // mitcad#4683: the custom 40 x 3.7 in the bore of 36 (which fits it).
    // Edit Line's Extra Thick on the body draws its crests and its end line
    // extra wide, its roots thin.
    let (drawn, misses) = threaded_bore(
        bore_cut(36.0, 50.0, false),
        bore_thread(CUSTOM_40X3_7_MINOR),
        &front(),
    );
    assert!(misses.is_empty(), "{misses:?}");
    let body = crate::compose::LinePens {
        bodies: vec![(0, Pen::ExtraThick.into())],
        ..crate::compose::LinePens::default()
    };
    let lines: Vec<(P2, P2, ViewEdgeKind, Pen)> = drawn
        .iter()
        .filter_map(|e| match e.curve {
            ViewCurve::Line(a, b) => Some((a, b, e.kind, body.pen(e))),
            _ => None,
        })
        .collect();
    let roots: Vec<_> = lines
        .iter()
        .filter(|l| l.2 == ViewEdgeKind::ThreadRoot)
        .collect();
    assert_eq!(roots.len(), 2, "{lines:?}");
    assert!(roots.iter().all(|l| l.3 == Pen::Thin), "{lines:?}");
    // The crests, along the bore's wall over the thread's length.
    for side in [-1.0, 1.0] {
        assert!(
            lines.iter().any(|(a, b, _, pen)| {
                (a[1] - side * 18.0).abs() < 0.01
                    && (b[1] - side * 18.0).abs() < 0.01
                    && a[0].min(b[0]) < 1.0
                    && a[0].max(b[0]) > 19.0
                    && *pen == Pen::ExtraThick
            }),
            "{lines:?}"
        );
    }
    // Its end line, across the bore where the thread ends.
    assert!(
        lines.iter().any(|(a, b, _, pen)| {
            same(a[0], 20.0) && same(b[0], 20.0) && *pen == Pen::ExtraThick
        }),
        "{lines:?}"
    );

    // Seen end on, the crest circle drawn on the bore's mouth circle takes
    // that edge's pen (This Edge), the root's circle stays thin.
    let thread = ThreadInput {
        start: [20.0, 0.0, 0.0],
        end: [0.0, 0.0, 0.0],
        ..bore_thread(CUSTOM_40X3_7_MINOR)
    };
    let (drawn, misses) = threaded_bore(
        vec![of(0, arc([0.0, 0.0], 18.0, 0.0, TAU))],
        thread,
        &right(),
    );
    assert!(misses.is_empty(), "{misses:?}");
    let mouth = crate::compose::LinePens {
        edges: vec![(
            0,
            crate::compose::EdgeSeen::Seen(crate::annotate::Seen::Circle {
                center: [0.0, 0.0],
                radius: 18.0,
                end_on: true,
                across: [1.0, 0.0],
                arc: None,
            }),
            Pen::ExtraThick.into(),
        )],
        tolerance: 0.01,
        ..crate::compose::LinePens::default()
    };
    let arcs: Vec<(f64, ViewEdgeKind, Pen)> = drawn
        .iter()
        .filter_map(|e| match e.curve {
            ViewCurve::Arc { radius, .. } => Some((radius, e.kind, mouth.pen(e))),
            _ => None,
        })
        .collect();
    assert!(
        arcs.iter().any(|(r, kind, pen)| (r - 18.0).abs() < 0.01
            && *kind != ViewEdgeKind::ThreadRoot
            && *pen == Pen::ExtraThick),
        "{arcs:?}"
    );
    assert!(
        arcs.iter().any(|(r, kind, pen)| same(*r, 20.0)
            && *kind == ViewEdgeKind::ThreadRoot
            && *pen == Pen::Thin),
        "{arcs:?}"
    );
}

// --- A drawing's Line Widths (mitcad#4683) -------------------------------

/// The widths of a drawing whose Line Widths are `set` (Custom's thick
/// one 0.5 mm, its others left out).
fn widths_of(set: mitcad_model::drawing::def::LineWidthSet) -> LineWidths {
    LineWidths::of_drawing(&mitcad_model::drawing::def::DrawingDefaults {
        line_widths: set,
        thick_width: Some(0.5),
        ..Default::default()
    })
}

#[test]
fn a_drawings_line_widths_set_every_pen_of_a_width_class_and_leave_hatching_and_frame() {
    use mitcad_model::drawing::def::LineWidthSet;
    // ISO 128, the default: today's table, a Custom width kept aside
    // changes nothing.
    let iso = widths_of(LineWidthSet::Iso128);
    assert_eq!(iso, LineWidths::ISO_128);
    assert_eq!(
        LineWidths::of_drawing(&Default::default()),
        LineWidths::ISO_128
    );
    for pen in Pen::ALL {
        assert!(same(pen.width_in(&iso), pen.width()), "{pen:?}");
    }
    // The ASME Y14.2 preset: the standard's thin 0.3 and thick 0.6 mm, and
    // MitCad's own extra thick 1.2 mm, twice the thick line (the standard
    // has no extra-thick width; mitcad#5914).
    let asme = widths_of(LineWidthSet::AsmeY142);
    let custom = widths_of(LineWidthSet::Custom);
    for (pen, asme_width, custom_width) in [
        (Pen::Thin, 0.3, 0.18),
        (Pen::Hidden, 0.3, 0.18),
        (Pen::Chain, 0.3, 0.18),
        (Pen::Phantom, 0.3, 0.18),
        (Pen::Thick, 0.6, 0.5),
        (Pen::DashedThick, 0.6, 0.5),
        (Pen::ChainThick, 0.6, 0.5),
        (Pen::PhantomThick, 0.6, 0.5),
        (Pen::ExtraThick, 1.2, 0.7),
        (Pen::DashedExtraThick, 1.2, 0.7),
        (Pen::ChainExtraThick, 1.2, 0.7),
        (Pen::PhantomExtraThick, 1.2, 0.7),
        // Hatching and the frame keep theirs.
        (Pen::Hatch, 0.13, 0.13),
        (Pen::Frame, 0.5, 0.5),
    ] {
        assert!(same(pen.width_in(&asme), asme_width), "{pen:?}");
        assert!(same(pen.width_in(&custom), custom_width), "{pen:?}");
    }
    // A detail smaller than the pen is measured by the drawing's wide line.
    assert!(same(detail_size_with(&iso), 0.7));
    assert!(same(detail_size_with(&asme), 1.2));
    // A 0.9 mm fillet at 1:1 stays under ISO 128's pens (0.7 mm), and is a
    // sharp corner under the ASME Y14.2 preset's wider ones (1.2 mm).
    let r = 0.9;
    let edges = square_with(r, vec![arc([20.0 - r, 20.0 - r], r, 0.0, FRAC_PI_2)]);
    let arcs = |drawn: &[ViewEdge]| {
        drawn
            .iter()
            .filter(|e| matches!(e.curve, ViewCurve::Arc { .. }))
            .count()
    };
    assert_eq!(arcs(&simplified_with(&edges, 1.0, &iso)), 1);
    assert_eq!(simplified_with(&edges, 1.0, &iso), simplified(&edges, 1.0));
    assert_eq!(arcs(&simplified_with(&edges, 1.0, &asme)), 0);
}

#[test]
fn the_writers_draw_a_sheet_with_its_drawings_line_widths() {
    use mitcad_model::drawing::def::LineWidthSet;
    let mut g = Group::new("view");
    g.line(Pen::Thick, [10.0, 10.0], [50.0, 10.0]);
    g.line(Pen::Hidden, [10.0, 20.0], [50.0, 20.0]);
    g.line(Pen::ExtraThick, [10.0, 30.0], [50.0, 30.0]);
    g.line(Pen::Hatch, [10.0, 40.0], [50.0, 40.0]);
    let sheet = |widths: LineWidths| Sheet {
        width: 297.0,
        height: 210.0,
        title: "Lines".to_owned(),
        groups: vec![g.clone()],
        widths,
    };
    let asme = sheet(widths_of(LineWidthSet::AsmeY142));
    let svg = crate::svg::write(&asme);
    for width in ["0.3", "0.6", "1.2", "0.13"] {
        assert!(
            svg.contains(&format!(r#"stroke-width="{width}""#)),
            "{width}: {svg}"
        );
    }
    for width in ["0.18", "0.35", "0.7"] {
        assert!(
            !svg.contains(&format!(r#"stroke-width="{width}""#)),
            "{width}: {svg}"
        );
    }
    let pdf = String::from_utf8_lossy(&crate::pdf::write(std::slice::from_ref(&asme), "Lines"))
        .into_owned();
    for width in ["0.3 w", "0.6 w", "1.2 w", "0.13 w"] {
        assert!(pdf.contains(width), "{width}: {pdf}");
    }
    assert!(!pdf.contains("0.35 w"), "{pdf}");
    // The DXF's (and the DWG's) layers carry the widths as line weights;
    // a Custom width the nearest standard weight (0.27 mm: 25).
    let weight = |sheet: &Sheet, layer: &str| {
        crate::dxf::drawing(sheet)
            .layer(layer)
            .and_then(|l| l.lineweight)
    };
    assert_eq!(weight(&asme, "VISIBLE"), Some(60));
    assert_eq!(weight(&asme, "THIN"), Some(30));
    assert_eq!(weight(&asme, "HIDDEN"), Some(30));
    assert_eq!(weight(&asme, "EXTRA_THICK"), Some(120));
    assert_eq!(weight(&asme, "HATCH"), Some(13));
    assert_eq!(weight(&asme, "FRAME"), Some(50));
    let iso = sheet(LineWidths::ISO_128);
    assert_eq!(weight(&iso, "VISIBLE"), Some(35));
    assert_eq!(weight(&iso, "THIN"), Some(18));
    assert_eq!(weight(&iso, "EXTRA_THICK"), Some(70));
    let odd = sheet(LineWidths {
        thin: 0.27,
        ..LineWidths::ISO_128
    });
    assert_eq!(weight(&odd, "THIN"), Some(25));

    // The DWG's layers the same (mitcad#5403: every one had the default
    // weight and Continuous): each layer's weight and line type, the
    // dashed pens' line types with their dashes, and line weights shown
    // when the file is opened.
    let dwg = |sheet: &Sheet| {
        let file = mitcad_dwg::read(&crate::dwg::write(sheet).unwrap()).unwrap();
        assert!(file.failed.is_empty(), "{:?}", file.failed);
        assert_eq!(file.header.as_ref().and_then(|h| h.lwdisplay), Some(true));
        mitcad_dwg::flat::drawing(&file)
    };
    for sheet in [&asme, &iso, &odd] {
        let expected = crate::dxf::drawing(sheet);
        let back = dwg(sheet);
        for layer in &expected.layers {
            let got = back
                .layer(&layer.name)
                .unwrap_or_else(|| panic!("{}", layer.name));
            assert_eq!(got.lineweight, layer.lineweight, "{}", layer.name);
            assert!(
                got.linetype.eq_ignore_ascii_case(&layer.linetype),
                "{}: {}",
                layer.name,
                got.linetype
            );
        }
        assert_eq!(back.linetypes, expected.linetypes);
    }
    let back = dwg(&iso);
    let layer = |name: &str| {
        back.layer(name)
            .map(|l| (l.lineweight, l.linetype.to_ascii_uppercase()))
    };
    assert_eq!(layer("VISIBLE"), Some((Some(35), "CONTINUOUS".into())));
    assert_eq!(layer("THIN"), Some((Some(18), "CONTINUOUS".into())));
    assert_eq!(layer("EXTRA_THICK"), Some((Some(70), "CONTINUOUS".into())));
    assert_eq!(layer("HIDDEN"), Some((Some(18), "DASHED".into())));
    assert_eq!(layer("TEXT"), Some((None, "CONTINUOUS".into())));
    assert_eq!(dwg(&odd).layer("THIN").and_then(|l| l.lineweight), Some(25));
    assert_eq!(
        dwg(&asme).layer("VISIBLE").and_then(|l| l.lineweight),
        Some(60)
    );
}
