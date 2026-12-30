// SPDX-License-Identifier: MIT
//! One side where a flange's trim continues the outline (mitcad#3877) with
//! no kernel: the panel's chart as the trim leaves it, with the lineage
//! records the trim writes. The flange with the real kernel is the CLI
//! test `cli.sheet_flange_relief_continues_side`.

use super::*;
use crate::ids::ComponentUid;

const PANEL: SheetDomainRef = SheetDomainRef::Panel(PanelId {
    feature: FeatureUid(3),
    slot: 0,
});

/// An outline curve of the panel (feature 3) or a curve of the flange's
/// tools (feature 4).
fn piece(feature: u64, slot: u32) -> CurvePieceRef {
    generated(FeatureUid(feature), slot)
}

fn edge(piece: CurvePieceRef, start: [f64; 2], end: [f64; 2]) -> MaterialEdge {
    MaterialEdge {
        piece,
        curve: BoundedCurve2 {
            geometry: SegmentGeometry::Line { start, end },
            range: ParamSpan {
                first: 0.0,
                last: 1.0,
            },
        },
    }
}

/// The trim's record of `edge`: the panel's outline (`outline`, its own
/// piece) and the tools' curves `tools` it lies on.
fn record(edge: &MaterialEdge, outline: bool, tools: &[CurvePieceRef]) -> CurveLineage {
    let span = ParamSpan {
        first: 0.0,
        last: 1.0,
    };
    let mut sources = Vec::new();
    if outline {
        sources.push(SourceSpan {
            source: TrimSource::Domain {
                boundary: BoundaryPieceRef {
                    domain: PANEL,
                    piece: edge.piece.clone(),
                },
            },
            span,
        });
    }
    for tool in tools {
        sources.push(SourceSpan {
            source: TrimSource::Tool {
                piece: tool.clone(),
            },
            span,
        });
    }
    let mut aliases = vec![edge.piece.clone()];
    aliases.extend(tools.iter().cloned());
    canonical_aliases(&mut aliases);
    CurveLineage {
        boundary: BoundaryPieceRef {
            domain: PANEL,
            piece: edge.piece.clone(),
        },
        curve_generation: CurveLineage::generation(&edge.curve),
        aliases,
        sources,
    }
}

/// A one-panel sheet whose loop is `edges` with the trim's records
/// (`origins`: outline or not, the tools' curves each lies on).
fn sheet(edges: Vec<MaterialEdge>, origins: &[(bool, Vec<CurvePieceRef>)]) -> SheetState {
    let lineage = edges
        .iter()
        .zip(origins)
        .map(|(e, (outline, tools))| record(e, *outline, tools))
        .collect();
    SheetState {
        schema: 2,
        algorithm: ALGORITHM_VERSION,
        body: BodyUid::new(FeatureUid(3), 0),
        owner: ComponentUid::ROOT,
        shape_generation: String::new(),
        rules: FeatureUid(1),
        rules_version: String::new(),
        panels: Vec::new(),
        charts: vec![SheetPatch {
            domain: PANEL,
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
        joins: Vec::new(),
        opened: Vec::new(),
        opened_panels: Vec::new(),
        lineage,
        overlays: Vec::new(),
        gaps: Vec::new(),
        invalidated: None,
        cut_walls: Vec::new(),
        copiers: Vec::new(),
        blockers: Vec::new(),
        approximation: None,
    }
}

fn loop_edges(state: &SheetState) -> &[MaterialEdge] {
    &state.charts[0].regions[0].loops[0].edges
}

fn reference(curve: &CurvePieceRef) -> BoundaryRef {
    BoundaryRef {
        panel: PanelId {
            feature: FeatureUid(3),
            slot: 0,
        },
        curve: curve.curve.clone(),
        piece: None,
        range: None,
        at: None,
    }
}

/// The L-shaped panel of the ticket after a flange's trim: the 60 x 50
/// panel with a 20 x 20 notch above x > 40, y > 30, its flange on the edge
/// y = 30 from x = 60 to the notch's inner corner at x = 40, cut back to
/// y = 25 (the port line, the flange's curve 13), and the bend relief at
/// the inner corner inside the span: x 40 to 44, down to y = 22 (the
/// flange's curves 21 to 23). The relief's side at x = 40 (the tools'
/// alone) ends where the notch's side (x = 40 up to y = 50, the outline,
/// which the relief's tool also covers) begins.
#[test]
fn a_relief_side_on_the_line_of_the_notch_side_is_one_side_with_it() {
    let notch = piece(3, 4);
    let relief_side = piece(4, 23);
    let edges = vec![
        edge(piece(3, 1), [0.0, 0.0], [60.0, 0.0]),
        edge(piece(3, 2), [60.0, 0.0], [60.0, 25.0]),
        edge(piece(4, 13), [60.0, 25.0], [44.0, 25.0]),
        edge(piece(4, 21), [44.0, 25.0], [44.0, 22.0]),
        edge(piece(4, 22), [44.0, 22.0], [40.0, 22.0]),
        edge(relief_side.clone(), [40.0, 22.0], [40.0, 30.0]),
        edge(notch.clone(), [40.0, 30.0], [40.0, 50.0]),
        edge(piece(3, 5), [40.0, 50.0], [0.0, 50.0]),
        edge(piece(3, 6), [0.0, 50.0], [0.0, 0.0]),
    ];
    let origins = [
        (true, vec![]),
        (true, vec![]),
        (false, vec![piece(4, 13)]),
        (false, vec![piece(4, 21)]),
        (false, vec![piece(4, 22)]),
        (false, vec![relief_side.clone()]),
        (true, vec![relief_side.clone()]),
        (true, vec![]),
        (true, vec![]),
    ];
    let mut state = sheet(edges, &origins);
    merge_continued_sides(&mut state, PANEL, &[piece(4, 13)]);
    let edges = loop_edges(&state);
    // One edge less: the relief's side and the notch's side are one edge
    // from the relief's bottom to the notch's end, the notch side's piece.
    assert_eq!(edges.len(), 8);
    let side = edges
        .iter()
        .find(|e| e.piece == notch)
        .expect("the notch's side");
    assert_eq!(side.curve.ends().unwrap(), ([40.0, 22.0], [40.0, 50.0]));
    assert!(edges.iter().all(|e| e.piece != relief_side));
    // Every other edge as the trim left it (the port line, the relief's
    // other sides and the outline).
    for (slot, feature) in [(13, 4), (21, 4), (22, 4), (1, 3), (2, 3), (5, 3), (6, 3)] {
        assert_eq!(
            edges
                .iter()
                .filter(|e| e.piece == piece(feature, slot))
                .count(),
            1
        );
    }
    // A reference to either side resolves to the one edge.
    for curve in [&notch, &relief_side] {
        let found = boundary(&state, &reference(curve)).unwrap();
        assert_eq!(found, side);
    }
    // Its lineage keeps both sides' sources.
    let record = state
        .lineage
        .iter()
        .rev()
        .find(|l| l.applies_to(PANEL, side))
        .expect("the joined side's lineage");
    assert!(record.aliases.contains(&notch) && record.aliases.contains(&relief_side));
    assert_eq!(record.sources.len(), 3);
}

/// The panel's outline goes on along the port line beyond the cut: a
/// 30 x 10 panel cut back on its top y = 10 from x = 30 to 10 (the port
/// line, the flange's curve 13, the tools' alone), its top from x = 10 to
/// 0 left as it was, on the same line.
fn port_line_sheet() -> SheetState {
    let edges = vec![
        edge(piece(3, 1), [0.0, 0.0], [30.0, 0.0]),
        edge(piece(3, 2), [30.0, 0.0], [30.0, 10.0]),
        edge(piece(4, 13), [30.0, 10.0], [10.0, 10.0]),
        edge(piece(3, 3), [10.0, 10.0], [0.0, 10.0]),
        edge(piece(3, 4), [0.0, 10.0], [0.0, 0.0]),
    ];
    let origins = [
        (true, vec![]),
        (true, vec![]),
        (false, vec![piece(4, 13)]),
        (true, vec![]),
        (true, vec![]),
    ];
    sheet(edges, &origins)
}

#[test]
fn the_port_line_a_joined_edge_and_the_outline_stay_as_they_are() {
    // The port line the flange binds next stays its own edge.
    let mut state = port_line_sheet();
    merge_continued_sides(&mut state, PANEL, &[piece(4, 13)]);
    assert_eq!(loop_edges(&state).len(), 5);
    // So does an outline edge joined to another domain.
    let mut state = port_line_sheet();
    let side = |domain: SheetDomainRef, piece: CurvePieceRef| ShapePortSide {
        boundary: BoundaryPieceRef { domain, piece },
        span: ParamSpan {
            first: 0.0,
            last: 1.0,
        },
        axial: AxialMap {
            offset: 0.0,
            scale: 10.0,
        },
    };
    let other = SheetDomainRef::Panel(PanelId {
        feature: FeatureUid(5),
        slot: 0,
    });
    state.joins = vec![ShapePort {
        token: 0,
        axial_interval: ParamSpan {
            first: 0.0,
            last: 10.0,
        },
        first: side(PANEL, piece(3, 3)),
        second: side(other, piece(5, 1)),
    }];
    merge_continued_sides(&mut state, PANEL, &[]);
    assert_eq!(loop_edges(&state).len(), 5);
    // Without either, the cut's side goes on along the outline: one edge,
    // the outline's piece.
    let mut state = port_line_sheet();
    merge_continued_sides(&mut state, PANEL, &[]);
    let edges = loop_edges(&state);
    assert_eq!(edges.len(), 4);
    let top = edges.iter().find(|e| e.piece == piece(3, 3)).unwrap();
    assert_eq!(top.curve.ends().unwrap(), ([30.0, 10.0], [0.0, 10.0]));
    // Two outline edges on one line (separate before the trim) stay two.
    let mut state = port_line_sheet();
    let cut = loop_edges(&state)[2].clone();
    state.lineage[2] = record(&cut, true, &[]);
    merge_continued_sides(&mut state, PANEL, &[]);
    assert_eq!(loop_edges(&state).len(), 5);
}
