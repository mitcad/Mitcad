// SPDX-License-Identifier: MIT
//! Face and edge names of sheet bodies as semantic picks (mitcad#210).

use super::*;

fn uid(text: &str) -> crate::ids::FeatureUid {
    text.parse().unwrap()
}

#[test]
fn face_names_name_their_domain_and_wall() {
    let panel = |f: &str, slot| {
        SheetDomainRef::Panel(PanelId {
            feature: uid(f),
            slot,
        })
    };
    let bend = |f: &str, slot| {
        SheetDomainRef::Bend(BendId {
            feature: uid(f),
            slot,
        })
    };
    assert_eq!(
        parse_face("F3:sheet_front(0)"),
        Some(PickedFace::Surface(panel("F3", 0)))
    );
    assert_eq!(
        parse_face("F4:sheet_back(1)#2"),
        Some(PickedFace::Surface(panel("F4", 1)))
    );
    assert_eq!(
        parse_face("F4:sheet_bend_front(0)"),
        Some(PickedFace::Surface(bend("F4", 0)))
    );
    assert_eq!(
        parse_face("F3:sheet_side0(F2:sheet_curve(c2[c1,c3]))"),
        Some(PickedFace::Wall(
            panel("F3", 0),
            SheetCurveId::Sketch {
                sketch: uid("F2"),
                segment: "c2[c1,c3]".parse().unwrap()
            }
        ))
    );
    assert_eq!(
        parse_face("F4:sheet_side12(F4:sheet_curve(7))#0"),
        Some(PickedFace::Wall(
            panel("F4", 12),
            SheetCurveId::Generated {
                feature: uid("F4"),
                slot: 7
            }
        ))
    );
    assert_eq!(
        parse_face("F4:sheet_bend_side0(F4:sheet_curve(3))"),
        Some(PickedFace::Wall(
            bend("F4", 0),
            SheetCurveId::Generated {
                feature: uid("F4"),
                slot: 3
            }
        ))
    );
    // Faces of other features are not sheet picks.
    assert_eq!(parse_face("F2:end(r{c1[c4,c2],c2[c1,c3]})"), None);
    assert_eq!(parse_face("F2:side(c1[c4,c2])"), None);
    assert_eq!(parse_face("F3:sheet_side0(c2)"), None);
    // A mirror's or pattern's copy of a sheet body keeps its domains
    // (mitcad#1450): the copies' wrappers name the same domain and wall.
    assert_eq!(
        parse_face("F6:inst1(F3:sheet_back(0))"),
        Some(PickedFace::Surface(panel("F3", 0)))
    );
    assert_eq!(
        parse_face("F9:inst2(F6:inst1(F4:sheet_bend_front(0)))#1"),
        Some(PickedFace::Surface(bend("F4", 0)))
    );
    assert_eq!(
        parse_face("F6:inst1(F3:sheet_side0(F2:sheet_curve(c2[c1,c3]))#2)"),
        Some(PickedFace::Wall(
            panel("F3", 0),
            SheetCurveId::Sketch {
                sketch: uid("F2"),
                segment: "c2[c1,c3]".parse().unwrap()
            }
        ))
    );
    assert_eq!(parse_face("F6:inst1(F2:side(c1[c4,c2]))"), None);
}

#[test]
fn edge_names_split_at_their_own_bar() {
    assert_eq!(
        edge_faces("E{F3:sheet_front(0)|F3:sheet_side0(F2:sheet_curve(c2[c1,c3]))}#1"),
        Some((
            "F3:sheet_front(0)".to_owned(),
            "F3:sheet_side0(F2:sheet_curve(c2[c1,c3]))".to_owned()
        ))
    );
    // A bar inside a key (a nested edge name) is not the edge's.
    assert_eq!(
        edge_faces("E{F5:fillet(E{F2:a|F2:b})|F2:c}"),
        Some(("F5:fillet(E{F2:a|F2:b})".to_owned(), "F2:c".to_owned()))
    );
    assert_eq!(edge_faces("F3:sheet_front(0)"), None);
}

/// The panel of [`panel_beside_bend`].
fn beside_panel() -> PanelId {
    PanelId {
        feature: uid("F3"),
        slot: 0,
    }
}

/// A side of the panel of [`panel_beside_bend`].
fn beside_curve(slot: u32) -> SheetCurveId {
    SheetCurveId::Generated {
        feature: uid("F3"),
        slot,
    }
}

/// A 10 x 10 panel of F3 whose right side (curve 2) is its tangent line
/// to the bend of F4 (mitcad#1765); its sides 1 (bottom), 2, 3 and 4
/// (left) run counter-clockwise.
fn panel_beside_bend() -> SheetState {
    let panel = beside_panel();
    let bend = BendId {
        feature: uid("F4"),
        slot: 0,
    };
    let curve = beside_curve;
    let corners = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
    let region = MaterialRegion::from_legacy(&SheetRegion {
        loops: vec![SheetLoop {
            segments: (0..4)
                .map(|i| SheetSegment {
                    id: curve(i as u32 + 1),
                    geometry: crate::profile::SegmentGeometry::Line {
                        start: corners[i],
                        end: corners[(i + 1) % 4],
                    },
                })
                .collect(),
        }],
    })
    .unwrap();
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
            domain: SheetDomainRef::Panel(panel),
            regions: vec![region],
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
            first: side(SheetDomainRef::Panel(panel), curve(2)),
            second: side(
                SheetDomainRef::Bend(bend),
                SheetCurveId::Generated {
                    feature: uid("F4"),
                    slot: 43,
                },
            ),
        }],
        opened: Vec::new(),
        opened_panels: Vec::new(),
        lineage: Vec::new(),
        overlays: Vec::new(),
        gaps: Vec::new(),
        invalidated: None,
        blockers: Vec::new(),
        approximation: None,
    }
}

#[test]
fn the_edge_between_a_wall_and_a_bend_side_is_the_corner_beside_the_bend() {
    let state = panel_beside_bend();
    let panel = beside_panel();
    let curve = beside_curve;
    let picked = |edge: &str| reference(&state, 1.0, None, Some(edge), None).unwrap();
    let ends = |answer: &Value| -> (SheetCurveId, SheetCurveId) {
        (
            serde_json::from_value(answer["corner"]["incoming"].clone()).unwrap(),
            serde_json::from_value(answer["corner"]["outgoing"].clone()).unwrap(),
        )
    };
    // The bottom wall meets the bend's side where the tangent line starts,
    // whichever face the edge name gives first.
    for edge in [
        "E{F3:sheet_side0(F3:sheet_curve(1))|F4:sheet_bend_side0(F4:sheet_curve(40))}",
        "E{F4:sheet_bend_side0(F4:sheet_curve(40))|F3:sheet_side0(F3:sheet_curve(1))}",
    ] {
        let answer = picked(edge);
        assert_eq!(ends(&answer), (curve(1), curve(2)), "{answer}");
        assert_eq!(answer["straight"], json!(true), "{answer}");
    }
    // The top wall where it ends.
    let answer =
        picked("E{F3:sheet_side0(F3:sheet_curve(3))|F4:sheet_bend_side0(F4:sheet_curve(42))}");
    assert_eq!(ends(&answer), (curve(2), curve(3)), "{answer}");
    // The left wall does not meet the bend: the panel alone.
    let answer =
        picked("E{F3:sheet_side0(F3:sheet_curve(4))|F4:sheet_bend_side0(F4:sheet_curve(42))}");
    assert!(answer.get("corner").is_none(), "{answer}");
    assert_eq!(
        serde_json::from_value::<SheetDomainRef>(answer["domain"].clone()).unwrap(),
        SheetDomainRef::Panel(panel)
    );
}

/// A point picked on a straight wall (mitcad#3378, a Rip's Single Point):
/// the boundary's ends in its own direction, and how far along it the
/// point lies.
#[test]
fn a_point_picked_on_a_wall_says_how_far_along_its_boundary_it_lies() {
    let state = panel_beside_bend();
    let wall = "F3:sheet_side0(F3:sheet_curve(1))";
    let answer = reference(&state, 1.0, Some(wall), None, Some([3.0, 0.0, 0.5])).unwrap();
    assert_eq!(answer["line"]["start"], json!([0.0, 0.0, 0.0]), "{answer}");
    assert_eq!(answer["line"]["end"], json!([10.0, 0.0, 0.0]), "{answer}");
    let along = answer["along"].as_f64().unwrap();
    assert!((along - 0.3).abs() < 1e-12, "{answer}");
    // The left side runs down: a point near its top is near its start.
    let answer = reference(
        &state,
        1.0,
        Some("F3:sheet_side0(F3:sheet_curve(4))"),
        None,
        Some([0.0, 8.0, 0.2]),
    )
    .unwrap();
    let along = answer["along"].as_f64().unwrap();
    assert!((along - 0.2).abs() < 1e-12, "{answer}");
    // Without the point picked, the line alone.
    let answer = reference(&state, 1.0, Some(wall), None, None).unwrap();
    assert!(answer.get("along").is_none(), "{answer}");
    assert!(answer.get("line").is_some(), "{answer}");
}

#[test]
fn a_stored_corner_finds_the_edge_it_lies_on() {
    // The `sheet_corner_edges` query (mitcad#1766): among the body's
    // edges, the one `reference` answers as the stored corner.
    let state = panel_beside_bend();
    let stored = |incoming: u32, outgoing: u32| SheetCorner {
        panel: beside_panel(),
        incoming: beside_curve(incoming),
        outgoing: beside_curve(outgoing),
        incoming_piece: None,
        outgoing_piece: None,
    };
    let beside = "E{F3:sheet_side0(F3:sheet_curve(1))|F4:sheet_bend_side0(F4:sheet_curve(40))}";
    let walls = "E{F3:sheet_side0(F3:sheet_curve(1))|F3:sheet_side0(F3:sheet_curve(4))}";
    let listed = [
        "E{F3:sheet_front(0)|F3:sheet_side0(F3:sheet_curve(1))}",
        "E{F3:sheet_side0(F3:sheet_curve(4))|F4:sheet_bend_side0(F4:sheet_curve(42))}",
        beside,
        walls,
    ]
    .map(String::from);
    let nowhere = |_: &str| -> Option<[f64; 3]> { None };
    let found =
        |corner: &SheetCorner, names: &[String]| corner_edge(&state, 1.0, corner, names, &nowhere);
    // Beside the bend: the edge between the wall and the bend's side.
    assert_eq!(found(&stored(1, 2), &listed).as_deref(), Some(beside));
    // Between two walls: the edge between them.
    assert_eq!(found(&stored(4, 1), &listed).as_deref(), Some(walls));
    // A corner the body has no edge for.
    assert_eq!(found(&stored(2, 3), &listed), None);
    // Curves that do not meet.
    assert_eq!(found(&stored(1, 3), &listed), None);
    // A kernel that lists no edges: the edge between the two walls.
    let unlisted: [String; 0] = [];
    assert_eq!(found(&stored(4, 1), &unlisted).as_deref(), Some(walls));
    assert_eq!(found(&stored(1, 3), &unlisted), None);
}

#[test]
fn a_refusal_of_meeting_walls_names_their_domains() {
    // The kernel's refusal of two walls that meet (mitcad#1409) names them
    // by domain; a flange on several edges paints them (mitcad#1877).
    let walls = crate::sheet::walls_named(
        "sheet walls panel F6 slot 1 and bend F4 slot 0 pass through each other",
    );
    assert_eq!(
        walls,
        vec![
            SheetDomainRef::Panel(PanelId {
                feature: uid("F6"),
                slot: 1
            }),
            SheetDomainRef::Bend(BendId {
                feature: uid("F4"),
                slot: 0
            }),
        ]
    );
    // Their names as the timeline shows them, unchanged.
    let named = crate::sheet::name_walls(
        "sheet walls panel F6 slot 1 and bend F4 slot 0 pass through each other",
        &|feature| format!("Flange{}", feature.0),
    );
    assert_eq!(
        named,
        "sheet walls Flange6 (wall 2) and Flange4 (bend) pass through each other"
    );
    assert!(crate::sheet::walls_named("sheet walls meet").is_empty());
    // The wall a corner refusal paints: the side face of the edge.
    assert_eq!(
        wall_name(beside_panel(), &beside_curve(2)),
        "F3:sheet_side0(F3:sheet_curve(2))"
    );
}

/// Edges and faces named after an ordinary feature on a sheet (mitcad#2117:
/// material a Join added to a panel keeps the Join's own face names) are
/// named by where they lie: a straight edge on a panel's surface along a
/// boundary is that boundary, with the surface it lies on; a point on a
/// panel's surface is that panel. Edges through the thickness, inside the
/// material or off both surfaces, and points off the material, are none.
#[test]
fn ordinary_edges_and_faces_are_named_by_where_they_lie() {
    let state = panel_beside_bend();
    let panel = SheetDomainRef::Panel(beside_panel());
    let domain = |answer: &Value| {
        serde_json::from_value::<SheetDomainRef>(answer["domain"].clone()).unwrap()
    };
    // Part of the bottom side on the back surface.
    let answer = boundary_at(&state, 1.0, [2.0, 0.0, 1.0], [7.0, 0.0, 1.0]).unwrap();
    assert_eq!(
        answer["boundary"]["curve"],
        json!(beside_curve(1)),
        "{answer}"
    );
    assert_eq!(answer["surface"], "back", "{answer}");
    assert_eq!(answer["straight"], json!(true), "{answer}");
    assert_eq!(domain(&answer), panel);
    // The whole left side on the front surface, either way round.
    let answer = boundary_at(&state, 1.0, [0.0, 10.0, 0.0], [0.0, 0.0, 0.0]).unwrap();
    assert_eq!(
        answer["boundary"]["curve"],
        json!(beside_curve(4)),
        "{answer}"
    );
    assert_eq!(answer["surface"], "front", "{answer}");
    assert!(boundary_at(&state, 1.0, [2.0, 5.0, 0.0], [7.0, 5.0, 0.0]).is_err());
    assert!(boundary_at(&state, 1.0, [10.0, 0.0, 0.0], [10.0, 0.0, 1.0]).is_err());
    assert!(boundary_at(&state, 1.0, [2.0, 0.0, 0.5], [7.0, 0.0, 0.5]).is_err());
    assert!(boundary_at(&state, 1.0, [8.0, 0.0, 0.0], [12.0, 0.0, 0.0]).is_err());
    let answer = panel_at(&state, 1.0, [5.0, 5.0, 1.0]).unwrap();
    assert_eq!(domain(&answer), panel);
    assert!(panel_at(&state, 1.0, [15.0, 5.0, 0.0]).is_err());
    assert!(panel_at(&state, 1.0, [5.0, 5.0, 0.5]).is_err());
}

/// A straight chart edge as a trim returns it: its own line, range 0 to 1.
fn trimmed(piece: CurvePieceRef, start: [f64; 2], end: [f64; 2]) -> MaterialEdge {
    MaterialEdge {
        piece,
        curve: BoundedCurve2 {
            geometry: crate::profile::SegmentGeometry::Line { start, end },
            range: ParamSpan {
                first: 0.0,
                last: 1.0,
            },
        },
    }
}

/// A 100 x 50 panel of F3 (its bottom side curve 1 at y = `y`) whose
/// bottom a partial flange of F5 interrupts between x = `from` and `to`
/// (mitcad#3726): the stretches of the bottom left on either side of it
/// both keep piece 0 of curve 1 with the range 0 to 1, as a trim leaves
/// them. `from` 0 leaves no stretch on the left, `to` 100 none on the
/// right.
fn beside_partial_flange(y: f64, from: f64, to: f64) -> SheetState {
    let bottom = CurvePieceRef {
        curve: beside_curve(1),
        piece: 0,
    };
    let notch = |slot| CurvePieceRef {
        curve: SheetCurveId::Generated {
            feature: uid("F5"),
            slot,
        },
        piece: 0,
    };
    let side = |slot| CurvePieceRef {
        curve: beside_curve(slot),
        piece: 0,
    };
    let mut edges = Vec::new();
    if from > 0.0 {
        edges.push(trimmed(bottom.clone(), [0.0, y], [from, y]));
        edges.push(trimmed(notch(51), [from, y], [from, y + 3.0]));
    } else {
        edges.push(trimmed(side(4), [0.0, 50.0], [0.0, y + 3.0]));
    }
    edges.push(trimmed(notch(52), [from, y + 3.0], [to, y + 3.0]));
    if to < 100.0 {
        edges.push(trimmed(notch(53), [to, y + 3.0], [to, y]));
        edges.push(trimmed(bottom, [to, y], [100.0, y]));
    }
    edges.push(trimmed(
        side(2),
        [100.0, if to < 100.0 { y } else { y + 3.0 }],
        [100.0, 50.0],
    ));
    edges.push(trimmed(side(3), [100.0, 50.0], [0.0, 50.0]));
    if from > 0.0 {
        edges.push(trimmed(side(4), [0.0, 50.0], [0.0, y]));
    }
    let mut state = panel_beside_bend();
    state.joins.clear();
    state.charts[0].regions = vec![MaterialRegion {
        loops: vec![MaterialLoop { edges }],
    }];
    state
}

/// The reference a picked answer names.
fn named(answer: &Value) -> BoundaryRef {
    serde_json::from_value(answer["boundary"].clone()).expect("a boundary reference")
}

/// The ends of the chart edge a reference resolves to.
fn resolved(state: &SheetState, reference: &BoundaryRef) -> Result<([f64; 2], [f64; 2]), String> {
    let edge = crate::sheet::folded::boundary(state, reference)?;
    edge.curve.ends()
}

const BOTTOM_WALL: &str = "F3:sheet_side0(F3:sheet_curve(1))";

/// The stretches of an edge on both sides of a partial flange share one
/// piece number and one range (mitcad#3726, cloud report #1363): a pick
/// on either names its piece and a point in its middle, which resolves to
/// that stretch and not the other.
#[test]
fn a_pick_beside_a_partial_flange_names_its_stretch_by_a_point() {
    let state = beside_partial_flange(0.0, 35.0, 75.0);
    for (at, middle, ends) in [
        ([10.0, 0.0, 0.5], [17.5, 0.0], ([0.0, 0.0], [35.0, 0.0])),
        ([90.0, 0.0, 0.5], [87.5, 0.0], ([75.0, 0.0], [100.0, 0.0])),
    ] {
        let answer = reference(&state, 1.0, Some(BOTTOM_WALL), None, Some(at)).unwrap();
        assert_eq!(answer["pieces"], json!(2), "{answer}");
        assert_eq!(answer["straight"], json!(true), "{answer}");
        let picked = named(&answer);
        assert_eq!(picked.piece, Some(0), "{answer}");
        assert_eq!(picked.at, Some(middle), "{answer}");
        assert_eq!(resolved(&state, &picked).unwrap(), ends, "{answer}");
        // The edge between the wall and the front surface says the same.
        let edge = format!("E{{F3:sheet_front(0)|{BOTTOM_WALL}}}");
        let answer = reference(&state, 1.0, None, Some(&edge), Some(at)).unwrap();
        assert_eq!(named(&answer), picked, "{answer}");
    }
    // An edge of one piece keeps its reference as it was: no point.
    let answer = reference(
        &state,
        1.0,
        Some("F3:sheet_side0(F3:sheet_curve(3))"),
        None,
        Some([50.0, 50.0, 0.5]),
    )
    .unwrap();
    assert_eq!(
        answer["boundary"],
        json!({"panel": beside_panel(), "curve": beside_curve(3)}),
        "{answer}"
    );
}

/// Without a point picked the wall answers with neither piece nor point
/// (still straight), and the feature refuses the choice in words; so does
/// a reference by the piece number alone.
#[test]
fn a_stretch_named_by_its_number_alone_is_refused_in_words() {
    let state = beside_partial_flange(0.0, 35.0, 75.0);
    let answer = reference(&state, 1.0, Some(BOTTOM_WALL), None, None).unwrap();
    assert_eq!(answer["straight"], json!(true), "{answer}");
    let unpicked = named(&answer);
    assert_eq!((unpicked.piece, unpicked.at), (None, None), "{answer}");
    for reference in [
        unpicked.clone(),
        BoundaryRef {
            piece: Some(0),
            ..unpicked
        },
    ] {
        let error = resolved(&state, &reference).unwrap_err();
        assert!(error.contains("several separate pieces"), "{error}");
    }
}

/// The stored point follows the stretch through edits (mitcad#3726): the
/// contour flange's offsets moving its end, a relief shortening it, the
/// panel's edge moved square to itself. Where no stretch lies across from
/// it any more it is refused, also when one stretch of the edge is left
/// (the other side's), rather than taken.
#[test]
fn a_stored_stretch_follows_edits_and_is_refused_when_gone() {
    let stored = named(
        &reference(
            &beside_partial_flange(0.0, 35.0, 75.0),
            1.0,
            Some(BOTTOM_WALL),
            None,
            Some([10.0, 0.0, 0.5]),
        )
        .unwrap(),
    );
    for (state, ends) in [
        (
            beside_partial_flange(0.0, 40.0, 75.0),
            ([0.0, 0.0], [40.0, 0.0]),
        ),
        (
            beside_partial_flange(0.0, 30.0, 75.0),
            ([0.0, 0.0], [30.0, 0.0]),
        ),
        (
            beside_partial_flange(-2.0, 35.0, 75.0),
            ([0.0, -2.0], [35.0, -2.0]),
        ),
        (
            beside_partial_flange(0.0, 35.0, 100.0),
            ([0.0, 0.0], [35.0, 0.0]),
        ),
    ] {
        assert_eq!(resolved(&state, &stored), Ok(ends));
    }
    for state in [
        beside_partial_flange(0.0, 10.0, 75.0),
        beside_partial_flange(0.0, 0.0, 75.0),
    ] {
        let error = resolved(&state, &stored).unwrap_err();
        assert!(error.contains("no longer there"), "{error}");
    }
    // The whole edge again (the contour flange removed): it holds the
    // point.
    let whole = panel_beside_bend();
    let on_whole = BoundaryRef {
        at: Some([5.0, 0.0]),
        ..stored
    };
    assert_eq!(resolved(&whole, &on_whole), Ok(([0.0, 0.0], [10.0, 0.0])));
}

/// An edit asks for the wall again with no point picked (mitcad#3726): the
/// stored boundary chooses its stretch and comes back as it was; a stored
/// stretch that is gone is refused in words; a point picked decides over
/// it.
#[test]
fn an_edit_keeps_its_stored_stretch() {
    let state = beside_partial_flange(0.0, 35.0, 75.0);
    let stored =
        named(&reference(&state, 1.0, Some(BOTTOM_WALL), None, Some([90.0, 0.0, 0.5])).unwrap());
    let answer = reference_kept(&state, 1.0, Some(BOTTOM_WALL), None, None, Some(&stored)).unwrap();
    assert_eq!(named(&answer), stored, "{answer}");
    assert_eq!(answer["straight"], json!(true), "{answer}");
    assert_eq!(answer["line"]["start"], json!([75.0, 0.0, 0.0]), "{answer}");
    assert_eq!(answer["line"]["end"], json!([100.0, 0.0, 0.0]), "{answer}");
    let gone = beside_partial_flange(0.0, 35.0, 95.0);
    let error =
        reference_kept(&gone, 1.0, Some(BOTTOM_WALL), None, None, Some(&stored)).unwrap_err();
    assert!(error.contains("no longer there"), "{error}");
    let answer = reference_kept(
        &state,
        1.0,
        Some(BOTTOM_WALL),
        None,
        Some([10.0, 0.0, 0.5]),
        Some(&stored),
    )
    .unwrap();
    assert_eq!(named(&answer).at, Some([17.5, 0.0]), "{answer}");
}

/// The point is saved with the reference and read back; a reference
/// without one is written as before.
#[test]
fn a_boundary_point_is_saved_only_when_given() {
    let plain = BoundaryRef {
        panel: beside_panel(),
        curve: beside_curve(1),
        piece: Some(0),
        range: None,
        at: None,
    };
    let text = serde_json::to_value(&plain).unwrap();
    assert!(text.get("at").is_none(), "{text}");
    let placed = BoundaryRef {
        at: Some([17.5, 0.0]),
        ..plain
    };
    let text = serde_json::to_value(&placed).unwrap();
    assert_eq!(text["at"], json!([17.5, 0.0]), "{text}");
    assert_eq!(serde_json::from_value::<BoundaryRef>(text).unwrap(), placed);
}

/// [`beside_partial_flange`] with the partial flange's bend reliefs as
/// Tears (mitcad#4415, the slots of mitcad#4052): at each end of the flange
/// a slot [`crate::features::sheet::TEAR_CLEARANCE`] wide reaches that much
/// behind the flange's port line, beside the bend's end, so each stretch
/// of the bottom ends the clearance short of the flange.
fn beside_tear_slots(from: f64, to: f64) -> SheetState {
    let c = crate::features::sheet::TEAR_CLEARANCE;
    let bottom = CurvePieceRef {
        curve: beside_curve(1),
        piece: 0,
    };
    let cut = |slot| CurvePieceRef {
        curve: SheetCurveId::Generated {
            feature: uid("F5"),
            slot,
        },
        piece: 0,
    };
    let side = |slot| CurvePieceRef {
        curve: beside_curve(slot),
        piece: 0,
    };
    let (port, back) = (3.0, 3.0 + c);
    let edges = vec![
        trimmed(bottom.clone(), [0.0, 0.0], [from - c, 0.0]),
        trimmed(cut(20), [from - c, 0.0], [from - c, back]),
        trimmed(cut(23), [from - c, back], [from, back]),
        trimmed(cut(22), [from, back], [from, port]),
        trimmed(cut(13), [from, port], [to, port]),
        trimmed(cut(30), [to, port], [to, back]),
        trimmed(cut(33), [to, back], [to + c, back]),
        trimmed(cut(32), [to + c, back], [to + c, 0.0]),
        trimmed(bottom, [to + c, 0.0], [100.0, 0.0]),
        trimmed(side(2), [100.0, 0.0], [100.0, 50.0]),
        trimmed(side(3), [100.0, 50.0], [0.0, 50.0]),
        trimmed(side(4), [0.0, 50.0], [0.0, 0.0]),
    ];
    let mut state = panel_beside_bend();
    state.joins.clear();
    state.charts[0].regions = vec![MaterialRegion {
        loops: vec![MaterialLoop { edges }],
    }];
    state
}

/// A pick on either stretch beside a flange whose bend reliefs are Tears
/// (mitcad#4415) names that stretch, and the reference resolves to it,
/// not to the slot's sides the clearance apart beside it; a stretch picked
/// while the reliefs were Round keeps resolving after the switch to Tear;
/// the piece number alone is still refused in words.
#[test]
fn a_pick_beside_tear_reliefs_names_its_stretch() {
    let c = crate::features::sheet::TEAR_CLEARANCE;
    let state = beside_tear_slots(35.0, 75.0);
    for (at, ends) in [
        ([10.0, 0.0, 0.5], ([0.0, 0.0], [35.0 - c, 0.0])),
        ([90.0, 0.0, 0.5], ([75.0 + c, 0.0], [100.0, 0.0])),
    ] {
        let answer = reference(&state, 1.0, Some(BOTTOM_WALL), None, Some(at)).unwrap();
        assert_eq!(answer["pieces"], json!(2), "{answer}");
        assert_eq!(answer["straight"], json!(true), "{answer}");
        let picked = named(&answer);
        assert_eq!(picked.piece, Some(0), "{answer}");
        assert!(picked.at.is_some(), "{answer}");
        assert_eq!(resolved(&state, &picked), Ok(ends), "{answer}");
        // An edit that loads it without a point picked keeps it.
        let kept =
            reference_kept(&state, 1.0, Some(BOTTOM_WALL), None, None, Some(&picked)).unwrap();
        assert_eq!(named(&kept), picked, "{kept}");
    }
    // Picked beside the Round reliefs (the stretches 1 mm shorter), then
    // the reliefs made Tears.
    for (at, ends) in [
        ([10.0, 0.0, 0.5], ([0.0, 0.0], [35.0 - c, 0.0])),
        ([90.0, 0.0, 0.5], ([75.0 + c, 0.0], [100.0, 0.0])),
    ] {
        let round = beside_partial_flange(0.0, 34.0, 76.0);
        let stored = named(&reference(&round, 1.0, Some(BOTTOM_WALL), None, Some(at)).unwrap());
        assert_eq!(resolved(&state, &stored), Ok(ends));
    }
    let bare = BoundaryRef {
        panel: beside_panel(),
        curve: beside_curve(1),
        piece: Some(0),
        range: None,
        at: None,
    };
    let error = resolved(&state, &bare).unwrap_err();
    assert!(error.contains("several separate pieces"), "{error}");
}

/// A panel of F3 beside [`panel_beside_bend`]'s, `slot`, its chart the
/// square `x0..x0 + 10` by `0..10` on `frame`; its sides `10 slot + 1`
/// (bottom) to `10 slot + 4` (left) run counter-clockwise.
fn square_panel(slot: u32, frame: SketchFrame, x0: f64) -> SheetPatch {
    let corners = [[x0, 0.0], [x0 + 10.0, 0.0], [x0 + 10.0, 10.0], [x0, 10.0]];
    let region = MaterialRegion::from_legacy(&SheetRegion {
        loops: vec![SheetLoop {
            segments: (0..4)
                .map(|i| SheetSegment {
                    id: beside_curve(10 * slot + i as u32 + 1),
                    geometry: crate::profile::SegmentGeometry::Line {
                        start: corners[i],
                        end: corners[(i + 1) % 4],
                    },
                })
                .collect(),
        }],
    })
    .unwrap();
    SheetPatch {
        domain: SheetDomainRef::Panel(PanelId {
            feature: uid("F3"),
            slot,
        }),
        regions: vec![region],
        embedding: SheetEmbedding::Plane {
            front_frame: frame,
            front_to_back_sign: MaterialParity::Positive,
        },
    }
}

/// The kernel joins the coplanar caps of panels that meet at a seam into
/// one face named after one of them (mitcad#4051: a flat sheet of several
/// panels, its whole front one face): the edge between a panel's wall and
/// that face is the wall's boundary, straight, whichever panel names the
/// face. A wall on a panel in another plane is not.
#[test]
fn a_wall_on_a_joined_cap_of_coplanar_panels_is_its_panels_boundary() {
    let mut state = panel_beside_bend();
    let flat = SketchFrame {
        origin: [0.0, 0.0, 0.0],
        x_axis: [1.0, 0.0, 0.0],
        y_axis: [0.0, 1.0, 0.0],
    };
    // Panel 1 beside panel 0 in its plane; panel 2 standing up at x = 30.
    state.charts.push(square_panel(1, flat, 10.0));
    state.charts.push(square_panel(
        2,
        SketchFrame {
            origin: [30.0, 0.0, 0.0],
            x_axis: [0.0, 1.0, 0.0],
            y_axis: [0.0, 0.0, 1.0],
        },
        0.0,
    ));
    let panel = |slot| {
        SheetDomainRef::Panel(PanelId {
            feature: uid("F3"),
            slot,
        })
    };
    // Panel 1's bottom (curve 11), under the cap named after panel 0, on
    // the front and on the back, either way round, with the point picked.
    for edge in [
        "E{F3:sheet_front(0)|F3:sheet_side1(F3:sheet_curve(11))}",
        "E{F3:sheet_side1(F3:sheet_curve(11))|F3:sheet_back(0)}",
    ] {
        for at in [None, Some([15.0, 0.0, 0.0])] {
            let answer = reference(&state, 1.0, None, Some(edge), at).unwrap();
            assert_eq!(
                serde_json::from_value::<SheetDomainRef>(answer["domain"].clone()).unwrap(),
                panel(1),
                "{answer}"
            );
            assert_eq!(
                answer["boundary"]["curve"],
                json!(beside_curve(11)),
                "{answer}"
            );
            assert_eq!(answer["boundary"]["panel"]["slot"], json!(1), "{answer}");
            assert_eq!(answer["straight"], json!(true), "{answer}");
        }
    }
    // Panel 2 stands in another plane: its wall's edge with panel 0's cap
    // names no boundary.
    let answer = reference(
        &state,
        1.0,
        None,
        Some("E{F3:sheet_front(0)|F3:sheet_side2(F3:sheet_curve(21))}"),
        None,
    )
    .unwrap();
    assert!(answer.get("boundary").is_none(), "{answer}");
}

/// A Lofted Flange's front and back faces (mitcad#5356), one for each
/// region of the transition, are its one panel's surface (Sheet Cut's Face,
/// the Flat Pattern's Fixed Face); its walls name no domain.
#[test]
fn a_lofted_flanges_faces_are_its_panels_surface() {
    let panel = SheetDomainRef::Panel(PanelId {
        feature: uid("F5"),
        slot: 0,
    });
    for name in [
        "F5:lofted_front(0)",
        "F5:lofted_back(7)",
        "F5:lofted_front(3)#1",
        "F9:inst1(F5:lofted_back(2))",
    ] {
        assert_eq!(parse_face(name), Some(PickedFace::Surface(panel)), "{name}");
    }
    for name in [
        "F5:lofted_start(0)",
        "F5:lofted_first(1)",
        "F5:lofted_front(x)",
    ] {
        assert_eq!(parse_face(name), None, "{name}");
    }
}

/// [`panel_beside_bend`]'s panel as a Contour Roll's of F3 (mitcad#5356):
/// a line along the axis at 50 from it, then a quarter arc, rolled a
/// quarter turn about the z axis. Its section's curves are c1 and c2 (the
/// front), c3 (across the profile's end), c4 and c5 (the back) and c6
/// (across its start).
fn rolled_state() -> SheetState {
    let mut state = panel_beside_bend();
    state.joins.clear();
    let arc = std::f64::consts::FRAC_PI_2 * 9.0;
    state.charts[0].embedding = SheetEmbedding::Rolled(RolledEmbedding {
        centre: [0.0, 0.0, 0.0],
        axis: [0.0, 0.0, 1.0],
        radial_start: [1.0, 0.0, 0.0],
        angular_direction: [0.0, 1.0, 0.0],
        angle_extent: std::f64::consts::FRAC_PI_2,
        neutral_radius: 51.0,
        pieces: vec![
            RolledPiece {
                start: [50.0, 0.0],
                end: [50.0, 40.0],
                centre: None,
                sweep: 0.0,
                from: 0.0,
                to: 40.0,
            },
            RolledPiece {
                start: [50.0, 40.0],
                end: [60.0, 50.0],
                centre: Some([60.0, 40.0]),
                sweep: -std::f64::consts::FRAC_PI_2,
                from: 40.0,
                to: 40.0 + arc,
            },
        ],
        material_left: false,
        k_factor: 0.5,
        path: Vec::new(),
        opened: Vec::new(),
    });
    state
}

/// The faces a Contour Roll's revolve names after the front's and the
/// back's curves of its section are its panel's surface (mitcad#5356);
/// the section's ends, the roll's start and end and another feature's
/// faces are not.
#[test]
fn a_contour_rolls_front_and_back_faces_are_its_panels_surface() {
    let state = rolled_state();
    let panel = json!(SheetDomainRef::Panel(beside_panel()));
    for face in [
        "F3:side(c1)",
        "F3:side(c2)",
        "F3:side(c4)#1",
        "F3:side(c5)",
        "F8:inst1(F3:side(c2))",
    ] {
        let answer = reference(&state, 2.0, Some(face), None, None).unwrap();
        assert_eq!(answer["domain"], panel, "{face}: {answer}");
        assert!(answer.get("boundary").is_none(), "{face}: {answer}");
    }
    for face in [
        "F3:side(c3)",
        "F3:side(c6)",
        "F3:side(c7)",
        "F3:start(r{c1,c2,c3,c4,c5,c6})",
        "F4:side(c1)",
    ] {
        assert!(
            reference(&state, 2.0, Some(face), None, None).is_err(),
            "{face}"
        );
    }
    // A flat sheet's faces named so are no sheet picks.
    assert!(reference(&panel_beside_bend(), 2.0, Some("F3:side(c1)"), None, None).is_err());
}

/// A roll about an axis whose section is one arc (mitcad#6290): its turn
/// lies on the wall at the section's start where the blank reaches it, and
/// on the one at its end where a cut took the start's away. The roll of
/// [`rolled_state`], with a line in its section, has no such walls.
#[test]
fn a_turn_lies_on_a_wall_the_blank_still_has() {
    let mut state = rolled_state();
    let SheetEmbedding::Rolled(rolled) = &mut state.charts[0].embedding else {
        panic!("a roll's chart");
    };
    let mut arc = rolled.pieces.remove(1);
    let width = arc.to - arc.from;
    (arc.from, arc.to) = (0.0, width);
    rolled.pieces = vec![arc];
    let rolled = rolled.clone();
    let length = rolled.length();
    let turn = json!(BendId {
        feature: uid("F3"),
        slot: 1,
    });
    // The blank from y `low` across.
    for (low, face, y) in [(0.0, "F3:side(c4)", 0.0), (1.0, "F3:side(c2)", width)] {
        let corners = [[0.0, low], [length, low], [length, width], [0.0, width]];
        let outline = SheetLoop {
            segments: (0..4)
                .map(|i| SheetSegment {
                    id: beside_curve(1 + i as u32),
                    geometry: crate::profile::SegmentGeometry::Line {
                        start: corners[i],
                        end: corners[(i + 1) % 4],
                    },
                })
                .collect(),
        };
        state.charts[0].regions = vec![
            MaterialRegion::from_legacy(&SheetRegion {
                loops: vec![outline],
            })
            .unwrap(),
        ];
        let answer = reference(&state, 2.0, Some("F3:sheet_bend_front(1)"), None, None).unwrap();
        assert_eq!(answer["bend"], turn, "{answer}");
        assert_eq!(answer["face"], json!(face), "{answer}");
        let at: [f64; 3] = serde_json::from_value(answer["at"].clone()).unwrap();
        for (got, want) in at.iter().zip(rolled.point([length / 2.0, y], 1.0)) {
            assert!((got - want).abs() < 1e-9, "{answer}");
        }
        let again = reference(&state, 2.0, Some(face), None, Some(at)).unwrap();
        assert_eq!(again["bend"], turn, "{again}");
        assert!(again.get("domain").is_none(), "{again}");
    }
}

/// A Sheet Cut's Across Bends keeps a contour roll's arc or a lofted
/// flange's fold as its Flat Pattern numbers its bends (mitcad#5792); the
/// answer for that bend's name says where it lies on the body
/// (mitcad#5915, an edit loads it so): the roll's front face of the arc,
/// a point of the lofted flange's front on its fold where the blank has
/// material. Picked so, each gives the same fold again.
#[test]
fn a_developed_folds_name_says_where_it_lies_on_the_body() {
    let fold = json!(BendId {
        feature: uid("F3"),
        slot: 0,
    });
    // The roll of [`rolled_state`]: a line, then the arc, the section's c2.
    let state = rolled_state();
    let answer = reference(&state, 2.0, Some("F3:sheet_bend_front(0)"), None, None).unwrap();
    assert_eq!(answer["fold"], fold, "{answer}");
    assert_eq!(answer["face"], json!("F3:side(c2)"), "{answer}");
    assert!(answer.get("at").is_none(), "{answer}");
    let again = reference(&state, 2.0, Some("F3:side(c2)"), None, None).unwrap();
    assert_eq!(again["fold"], fold, "{again}");
    // The arc is also the arc an Unfold opens (mitcad#5722).
    assert_eq!(answer["bend"], fold, "{answer}");
    // The Flat Pattern has one bend of the roll: no second fold. An Unfold
    // numbers the roll's turn about its axis after its Flat Pattern's
    // bends (mitcad#5722): the name of slot 1 is that turn, as `bend`
    // without a fold, on the front face of the section's line with a point
    // of it (mitcad#6200), which answer the turn again; slot 2 is nothing
    // of the roll.
    let turn = reference(&state, 2.0, Some("F3:sheet_bend_front(1)"), None, None).unwrap();
    assert!(turn.get("fold").is_none(), "{turn}");
    assert_eq!(
        turn["bend"],
        json!(BendId {
            feature: uid("F3"),
            slot: 1,
        }),
        "{turn}"
    );
    assert_eq!(turn["face"], json!("F3:side(c1)"), "{turn}");
    let at: [f64; 3] = serde_json::from_value(turn["at"].clone()).unwrap();
    let again = reference(&state, 2.0, Some("F3:side(c1)"), None, Some(at)).unwrap();
    assert_eq!(again["bend"], turn["bend"], "{again}");
    assert!(reference(&state, 2.0, Some("F3:sheet_bend_front(2)"), None, None).is_err());

    // A lofted flange's flat 10 x 10 blank of F3, its front at z 0 and its
    // neutral surface 1 behind it, folding sharply along x 5; a hole from
    // 4 to 6 each way takes the fold line's middle away.
    let mut state = panel_beside_bend();
    state.joins.clear();
    let corners = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
    let hole = [[4.0, 4.0], [4.0, 6.0], [6.0, 6.0], [6.0, 4.0]];
    let square = |points: [[f64; 2]; 4], first: u32| SheetLoop {
        segments: (0..4)
            .map(|i| SheetSegment {
                id: beside_curve(first + i as u32),
                geometry: crate::profile::SegmentGeometry::Line {
                    start: points[i],
                    end: points[(i + 1) % 4],
                },
            })
            .collect(),
    };
    state.charts[0].regions = vec![
        MaterialRegion::from_legacy(&SheetRegion {
            loops: vec![square(corners, 1), square(hole, 5)],
        })
        .unwrap(),
    ];
    let ruling = |x: f64| crate::sheet::LoftedRuling {
        model: [[x, 0.0, 1.0], [x, 10.0, 1.0]],
        chart: [[x, 0.0], [x, 10.0]],
        front_to_back: [0.0, 0.0, 1.0],
        depth: None,
    };
    state.charts[0].embedding = SheetEmbedding::Lofted(crate::sheet::LoftedEmbedding {
        rulings: vec![ruling(0.0), ruling(5.0), ruling(10.0)],
        lines: vec![crate::sheet::LoftedLine {
            start: [5.0, 0.0],
            end: [5.0, 10.0],
            fold: true,
            angle: 0.3,
            inside_front: true,
            radius: 0.0,
            tangents: Vec::new(),
        }],
        neutral_depth: 1.0,
        k_factor: 0.5,
        die_formed: false,
    });
    let answer = reference(&state, 2.0, Some("F3:sheet_bend_front(0)"), None, None).unwrap();
    assert_eq!(answer["fold"], fold, "{answer}");
    assert!(answer.get("face").is_none(), "{answer}");
    let at: [f64; 3] = serde_json::from_value(answer["at"].clone()).unwrap();
    // A quarter along the line: its middle lies in the hole.
    for (got, want) in at.iter().zip([5.0, 2.5, 0.0]) {
        assert!((got - want).abs() < 1e-9, "{answer}");
    }
    let again = reference(&state, 2.0, Some("F3:lofted_front(1)"), None, Some(at)).unwrap();
    assert_eq!(again["fold"], fold, "{again}");
}
