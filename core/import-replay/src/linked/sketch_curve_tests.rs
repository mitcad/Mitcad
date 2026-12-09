// SPDX-License-Identifier: MIT
//! Linked curves that follow an earlier sketch's curves (mitcad#3767).
//!
//! A reported storage bin's label sketch traces the rectangle the bin's
//! pocket is cut from (an earlier sketch's four lines). A rounding of the
//! pocket's corners shortened the pocket's edges on the body, so no edge
//! follows a whole line, the four lines stayed fixed, and the label stayed
//! where it was when the bin was made larger: its cut found nothing to cut.

use super::*;
use mitcad_model::FeatureUid;

fn frame() -> SketchFrame {
    SketchFrame::XY
}

fn line(a: [f64; 2], b: [f64; 2]) -> Curve3 {
    Curve3::Line {
        start: [a[0], a[1], 0.0],
        end: [b[0], b[1], 0.0],
    }
}

fn uid(n: u32) -> FeatureUid {
    format!("F{n}").parse().unwrap()
}

/// The pocket's rectangle, its corners and its lines, the far one drawn
/// the other way round, all linked; and a linked line no sketch has.
fn label_sketch() -> SketchParts {
    let point = |id: &str, x: f64, y: f64| json!({"id": id, "type": "point", "at": [x, y], "fixed": true, "reference": true});
    let reference_line = |id: &str, a: &str, b: &str| {
        json!({"id": id, "type": "line", "start": a, "end": b,
               "fixed": true, "reference": true})
    };
    SketchParts {
        entities: vec![
            point("p1", 3.25, 3.25),
            point("p2", 80.75, 3.25),
            point("p3", 80.75, 122.75),
            point("p4", 3.25, 122.75),
            point("p5", 93.75, 83.75),
            point("p6", 80.0, 83.75),
            reference_line("c7", "p1", "p2"),
            reference_line("c8", "p2", "p3"),
            // Drawn from left to right; the earlier sketch's line runs the
            // other way.
            reference_line("c9", "p4", "p3"),
            reference_line("c10", "p4", "p1"),
            reference_line("c11", "p5", "p6"),
        ],
        linked: 5,
        ..SketchParts::default()
    }
}

/// The earlier sketch's own rectangle (F15), a sketch before it that has
/// a reference line on one side of it (F14), and a line elsewhere.
fn earlier_curves() -> Vec<SketchCurve> {
    let f = frame();
    let own = |n: u32, a, b| SketchCurve::new(uid(15), EntityUid(n), true, line(a, b), &f);
    vec![
        SketchCurve::new(
            uid(14),
            EntityUid(6),
            false,
            line([3.25, 3.25], [80.75, 3.25]),
            &f,
        ),
        own(32, [3.25, 3.25], [80.75, 3.25]),
        own(33, [80.75, 3.25], [80.75, 122.75]),
        own(34, [80.75, 122.75], [3.25, 122.75]),
        own(35, [3.25, 122.75], [3.25, 3.25]),
        own(36, [0.25, 0.25], [83.75, 0.25]),
    ]
}

#[test]
fn linked_lines_on_an_earlier_sketch_s_lines_become_their_projections() {
    let mut parts = label_sketch();
    let mut resolved = Resolved::default();
    let made = resolve_sketch_curves(&mut parts, &frame(), &earlier_curves(), &mut resolved);
    assert_eq!(made, 4, "{:?}", resolved.projections);
    let source = |curve: &str| json!({"sketch": "F15", "curve": curve});
    assert_eq!(
        resolved.projections,
        vec![
            // The sketch's own line, not the reference line of F14 on it.
            json!({"source": source("c32"), "entities": ["p1", "p2", "c7"], "by_geometry": true}),
            json!({"source": source("c33"), "entities": ["p2", "p3", "c8"], "by_geometry": true}),
            json!({"source": source("c34"), "entities": ["p3", "p4", "c9"], "by_geometry": true}),
            json!({"source": source("c35"), "entities": ["p4", "p1", "c10"], "by_geometry": true}),
        ]
    );
    // The line drawn the other way is turned to run as its source.
    let c9 = &parts.entities[8];
    assert_eq!((&c9["start"], &c9["end"]), (&json!("p3"), &json!("p4")));
    // A line no sketch has stays as it was.
    assert!(
        resolved.projections.iter().all(|p| p["entities"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e != "c11"))
    );
}

/// A curve already a projection of an edge is left to it, and a curve
/// where two sketches' own curves project is kept fixed.
#[test]
fn edges_first_and_ties_kept_fixed() {
    let mut parts = label_sketch();
    let mut resolved = Resolved {
        projections: vec![json!({"source": "E1", "body": "F2.b0",
                                 "entities": ["p1", "p2", "c7"]})],
        other: 0,
        relinked: 0,
    };
    let f = frame();
    let mut curves = earlier_curves();
    curves.push(SketchCurve::new(
        uid(16),
        EntityUid(3),
        true,
        line([80.75, 3.25], [80.75, 122.75]),
        &f,
    ));
    let made = resolve_sketch_curves(&mut parts, &f, &curves, &mut resolved);
    assert_eq!(made, 2, "{:?}", resolved.projections);
    let sources: Vec<&Value> = resolved.projections.iter().map(|p| &p["source"]).collect();
    assert_eq!(
        sources,
        vec![
            &json!("E1"),
            &json!({"sketch": "F15", "curve": "c34"}),
            &json!({"sketch": "F15", "curve": "c35"}),
        ]
    );
}
