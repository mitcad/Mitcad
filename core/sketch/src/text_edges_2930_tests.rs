// SPDX-License-Identifier: MIT
//! A text's stored edges (mitcad#2930): pieces of a glyph contour that the
//! file made one side face of become one curve, smooth where they meet
//! tangentially, and one profile segment.

use std::collections::BTreeMap;

use crate::geometry::{Curve2, Nurbs, P2};
use crate::kernel::{FontGlyphs, Glyph};
use crate::profile::SegmentGeometry;
use crate::regions::{RegionCurve, regions_and_layout};
use crate::text::{self, composite, edge_curve};
use crate::topo::CurveId;
use crate::{EntityUid, SketchText, StoredGlyphs};

/// A quadratic Bézier piece.
fn quadratic(points: [P2; 3]) -> Curve2 {
    Curve2::Nurbs(Nurbs {
        degree: 2,
        control: points.to_vec(),
        weights: Vec::new(),
        knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
    })
}

/// The arch `[0, 0], [1, 2], [2, 0]` (a quadratic) in its two halves, then
/// the line back along its chord: one closed contour of three pieces.
fn arch() -> Vec<Curve2> {
    vec![
        quadratic([[0.0, 0.0], [0.5, 1.0], [1.0, 1.0]]),
        quadratic([[1.0, 1.0], [1.5, 1.0], [2.0, 0.0]]),
        Curve2::Line {
            a: [2.0, 0.0],
            b: [0.0, 0.0],
        },
    ]
}

/// The halves of one quadratic join smoothly: one knot between them, the
/// joint no control point, every point where the quadratic has it. A line
/// and a curve that turn where they meet keep their joint, the knot twice.
#[test]
fn pieces_that_meet_tangentially_become_one_smooth_curve() {
    let parts = arch();
    let Some(Curve2::Nurbs(n)) = edge_curve(&parts[..2]) else {
        panic!("one spline");
    };
    assert_eq!(n.degree, 2);
    assert_eq!(
        n.control,
        vec![[0.0, 0.0], [0.5, 1.0], [1.5, 1.0], [2.0, 0.0]]
    );
    assert_eq!(n.knots, vec![0.0, 0.0, 0.0, 1.0, 2.0, 2.0, 2.0]);
    let joined = Curve2::Nurbs(n);
    for k in 0..=8 {
        let s = k as f64 / 8.0;
        let p = joined.point(2.0 * s);
        let q = [2.0 * s, 4.0 * s * (1.0 - s)];
        assert!(
            (p[0] - q[0]).abs() < 1e-12 && (p[1] - q[1]).abs() < 1e-12,
            "{p:?} {q:?}"
        );
    }
    // The second half and the chord turn where they meet.
    let Some(Curve2::Nurbs(n)) = edge_curve(&parts[1..]) else {
        panic!("one spline");
    };
    assert_eq!(n.control.len(), 5);
    assert_eq!(n.knots, vec![0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 2.0]);
    assert_eq!(n.control[2], [2.0, 0.0]);
    // Pieces that do not meet are no edge.
    assert!(edge_curve(&[parts[0].clone(), parts[2].clone()]).is_none());
}

/// A contour whose edges take its two halves together bounds its region
/// with two segments (one curve, one line) instead of three.
#[test]
fn a_contour_s_edges_are_its_profile_segments() {
    let parts = arch();
    let curve = |edges: Vec<usize>| RegionCurve {
        uid: CurveId::Glyph {
            text: EntityUid(1),
            glyph: 0,
            contour: 0,
        },
        curve: composite(&parts).unwrap(),
        parts: parts.clone(),
        edges,
    };
    let segments = |c: RegionCurve| -> Vec<SegmentGeometry> {
        let (regions, _) = regions_and_layout(&[c]);
        let inside = regions
            .iter()
            .find(|r| r.area > 0.0)
            .expect("the arch's region");
        inside.profile.loops[0]
            .segments
            .iter()
            .map(|s| s.geometry.clone())
            .collect()
    };
    assert_eq!(segments(curve(Vec::new())).len(), 3);
    let joined = segments(curve(vec![2, 1]));
    assert_eq!(joined.len(), 2, "{joined:?}");
    assert!(
        joined
            .iter()
            .any(|g| matches!(g, SegmentGeometry::BSpline { poles, .. } if poles.len() == 4)),
        "{joined:?}"
    );
    assert_eq!(curve(vec![2, 1]).whole().len(), 2);
}

/// A text laid out from its stored glyphs takes their edges where they
/// add up to a contour's pieces, and its profile curves carry them.
#[test]
fn a_text_takes_its_stored_edges() {
    let points = |c: &Curve2| -> Vec<[f64; 2]> {
        match c {
            Curve2::Line { a, b } => vec![*a, *b],
            Curve2::Nurbs(n) => n.control.clone(),
            _ => Vec::new(),
        }
    };
    let contour: Vec<Vec<[f64; 2]>> = arch().iter().map(points).collect();
    let glyphs = FontGlyphs {
        family: "Arch".into(),
        fallback: false,
        ascender: 1.25,
        descender: -0.25,
        cap_height: 1.0,
        line_spacing: 1.5,
        glyphs: vec![Glyph {
            advance: 2.0,
            contours: vec![contour.clone()],
        }],
    };
    let text: SketchText = serde_json::from_value(serde_json::json!({
        "id": "t1", "text": "A", "at": [0.0, 0.0], "height": 1.0
    }))
    .unwrap();
    let stored = |edges: serde_json::Value| -> StoredGlyphs {
        serde_json::from_value(serde_json::json!({
            "text": "A", "font": "Arch",
            "glyphs": [{"advance": 2.0, "contours": [contour], "edges": edges}]
        }))
        .unwrap()
    };
    let mut outline = text::layout(&text, &glyphs, &BTreeMap::new(), &BTreeMap::new()).unwrap();
    outline.take_edges(&stored(serde_json::json!([[2, 1]])));
    assert_eq!(outline.contours[0].edges, vec![2, 1]);
    assert_eq!(outline.region_curves()[0].edges, vec![2, 1]);
    // Edges that do not add up to its pieces are not taken.
    let mut outline = text::layout(&text, &glyphs, &BTreeMap::new(), &BTreeMap::new()).unwrap();
    outline.take_edges(&stored(serde_json::json!([[1, 1]])));
    assert!(outline.contours[0].edges.is_empty());
}
