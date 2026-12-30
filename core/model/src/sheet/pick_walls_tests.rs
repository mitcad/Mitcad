// SPDX-License-Identifier: MIT
//! Walls of a sheet told by where they lie (mitcad#7820), on a synthetic
//! sheet with no kernel; the kernel's own walls and names are checked by the
//! CLI fixture `cli.sheet_ordinary_walls`.

use super::*;
use crate::ids::FeatureUid;
use crate::profile::SketchFrame;

fn uid(text: &str) -> FeatureUid {
    text.parse().unwrap()
}

fn curve(slot: u32) -> SheetCurveId {
    SheetCurveId::Generated {
        feature: uid("F5"),
        slot,
    }
}

fn panel() -> PanelId {
    PanelId {
        feature: uid("F3"),
        slot: 0,
    }
}

/// A panel of F3, 1 thick, x = 0 ... 10, y = 0 ... 10, its right side in two
/// pieces that go on in one line (curves 2 up to y = 4 and 3 from there), as
/// a Join leaves it whose side continues the panel's; its other sides are 1
/// (bottom), 4 (top) and 5 (left), where a bend joins on.
fn sheet() -> SheetState {
    let corners = [
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 4.0],
        [10.0, 10.0],
        [0.0, 10.0],
    ];
    let edges = (0..5)
        .map(|i| MaterialEdge {
            piece: CurvePieceRef {
                curve: curve(i as u32 + 1),
                piece: 0,
            },
            curve: BoundedCurve2::from_geometry(crate::profile::SegmentGeometry::Line {
                start: corners[i],
                end: corners[(i + 1) % 5],
            })
            .unwrap(),
        })
        .collect();
    let side = |domain, piece| ShapePortSide {
        boundary: BoundaryPieceRef {
            domain,
            piece: CurvePieceRef {
                curve: piece,
                piece: 0,
            },
        },
        span: ParamSpan {
            first: 0.0,
            last: 1.0,
        },
        axial: AxialMap {
            offset: 0.0,
            scale: 1.0,
        },
    };
    let bend = SheetDomainRef::Bend(BendId {
        feature: uid("F4"),
        slot: 0,
    });
    SheetState {
        schema: 2,
        algorithm: ALGORITHM_VERSION,
        body: crate::ids::BodyUid::new(uid("F3"), 0),
        owner: crate::ids::ComponentUid::ROOT,
        shape_generation: String::new(),
        rules: uid("F1"),
        rules_version: String::new(),
        panels: Vec::new(),
        charts: vec![SheetPatch {
            domain: SheetDomainRef::Panel(panel()),
            regions: vec![MaterialRegion {
                loops: vec![MaterialLoop { edges }],
            }],
            embedding: SheetEmbedding::Plane {
                front_frame: SketchFrame {
                    origin: [0.0, 0.0, 0.0],
                    x_axis: [1.0, 0.0, 0.0],
                    y_axis: [0.0, 1.0, 0.0],
                },
                front_to_back_sign: MaterialParity::Positive,
            },
        }],
        bends: Vec::new(),
        joins: vec![ShapePort {
            token: 0,
            axial_interval: ParamSpan {
                first: 0.0,
                last: 10.0,
            },
            first: side(SheetDomainRef::Panel(panel()), curve(5)),
            second: side(bend, curve(43)),
        }],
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

fn line(start: [f64; 3], end: [f64; 3]) -> Curve3 {
    Curve3::Line { start, end }
}

/// The boundary of the wall over the segment from `a` to `b`.
fn wall_curves(a: [f64; 2], b: [f64; 2]) -> Vec<Curve3> {
    let at = |p: [f64; 2], z: f64| [p[0], p[1], z];
    vec![
        line(at(a, 0.0), at(b, 0.0)),
        line(at(b, 0.0), at(b, 1.0)),
        line(at(b, 1.0), at(a, 1.0)),
        line(at(a, 1.0), at(a, 0.0)),
    ]
}

/// The body's one edge, or wall, along two pieces of the panel's side
/// answers both, in the outline's order, with the piece at the point picked
/// as its boundary; an edge where a bend joins on, one inside the material
/// and the front face are no walls.
#[test]
fn an_edge_along_two_pieces_of_a_side_answers_both() {
    let state = sheet();
    let face: FaceName = "F7:side(c1)".parse().unwrap();
    let curves = |answer: &Value| -> Vec<Value> {
        answer["boundaries"]
            .as_array()
            .map(|all| all.iter().map(|b| b["curve"].clone()).collect())
            .unwrap_or_default()
    };
    // The kernel runs the edge down, against the outline.
    let side = line([10.0, 10.0, 1.0], [10.0, 0.0, 1.0]);
    let both = vec![json!(curve(2)), json!(curve(3))];
    for (at, piece, along) in [([10.0, 1.0, 1.0], 2, 0.25), ([10.0, 7.0, 1.0], 3, 0.5)] {
        let answer = edge(&state, 1.0, &side, Some(at)).unwrap().unwrap();
        assert_eq!(answer["boundary"]["curve"], json!(curve(piece)), "{answer}");
        assert_eq!(curves(&answer), both, "{answer}");
        assert_eq!(answer["surface"], "back", "{answer}");
        assert!(
            (answer["along"].as_f64().unwrap() - along).abs() < 1e-9,
            "{answer}"
        );
        let around = wall_curves([10.0, 0.0], [10.0, 10.0]);
        let answer = wall(&state, 1.0, &face, &around, Some(at), None)
            .unwrap()
            .unwrap();
        assert_eq!(answer["boundary"]["curve"], json!(curve(piece)), "{answer}");
        assert_eq!(curves(&answer), both, "{answer}");
        assert_eq!(answer["flat_face"], json!(true), "{answer}");
    }
    // The bottom is one piece.
    let answer = edge(&state, 1.0, &line([2.0, 0.0, 0.0], [8.0, 0.0, 0.0]), None)
        .unwrap()
        .unwrap();
    assert_eq!(answer["boundary"]["curve"], json!(curve(1)), "{answer}");
    assert!(answer.get("boundaries").is_none(), "{answer}");
    for none in [
        line([0.0, 0.0, 0.0], [0.0, 10.0, 0.0]),
        line([2.0, 5.0, 0.0], [8.0, 5.0, 0.0]),
        line([8.0, 0.0, 0.0], [12.0, 0.0, 0.0]),
        line([10.0, 0.0, 0.0], [10.0, 0.0, 1.0]),
    ] {
        assert!(edge(&state, 1.0, &none, None).is_none(), "{none:?}");
    }
    let front = [
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [10.0, 10.0, 0.0],
        [0.0, 10.0, 0.0],
    ];
    let front: Vec<Curve3> = (0..4).map(|i| line(front[i], front[(i + 1) % 4])).collect();
    assert!(wall(&state, 1.0, &face, &front, Some([5.0, 5.0, 0.0]), None).is_none());
}

/// A wall a rounding took the front rim of is told by the sheet's record of
/// the cut's walls, and the boundary an edit stored on it is answered as it
/// was stored.
#[test]
fn a_wall_without_its_rim_is_told_by_the_record() {
    let mut state = sheet();
    let face: FaceName = "F5:side(c1)".parse().unwrap();
    let mut around = wall_curves([0.0, 0.0], [10.0, 0.0]);
    around[0] = line([0.0, 0.0, 0.2], [10.0, 0.0, 0.2]);
    assert!(wall(&state, 1.0, &face, &around, None, None).is_none());
    state.cut_walls.push(CutWall {
        domain: SheetDomainRef::Panel(panel()),
        curve: curve(1),
        face: face.clone(),
        copy: None,
        of: None,
    });
    let answer = wall(&state, 1.0, &face, &around, None, None)
        .unwrap()
        .unwrap();
    assert_eq!(answer["boundary"]["curve"], json!(curve(1)), "{answer}");
    assert_eq!(answer["flat_face"], json!(true), "{answer}");
    let stored = BoundaryRef {
        panel: panel(),
        curve: curve(1),
        piece: Some(0),
        range: None,
        at: Some([5.0, 0.0]),
    };
    let answer = wall(&state, 1.0, &face, &around, None, Some(&stored))
        .unwrap()
        .unwrap();
    assert_eq!(answer["boundary"], json!(stored), "{answer}");
}
