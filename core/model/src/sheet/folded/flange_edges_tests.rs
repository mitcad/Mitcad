// SPDX-License-Identifier: MIT
//! A flange on several edges across a recorded corner gap (mitcad#2098):
//! the corner of a converted tray's rim, two walls apart across a rip, on
//! a synthetic sheet with no kernel.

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

/// Panel `slot`, its chart the rectangle `x0..x1` by `0..20` on `frame`;
/// its sides 1 (bottom), 2, 3 (top) and 4 run counter-clockwise.
fn rectangle(slot: u32, frame: SketchFrame, (x0, x1): (f64, f64)) -> SheetPatch {
    let corners = [[x0, 0.0], [x1, 0.0], [x1, 20.0], [x0, 20.0]];
    let region = MaterialRegion::from_legacy(&SheetRegion {
        loops: vec![SheetLoop {
            segments: (0..4)
                .map(|i| SheetSegment {
                    id: curve(slot, i as u32 + 1),
                    geometry: SegmentGeometry::Line {
                        start: corners[i],
                        end: corners[(i + 1) % 4],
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

/// A converted tray's corner: wall 0 in the plane y = 0 (x from 0 to
/// 39), wall 1 in the plane x = 40 (y from 1 to 30), 20 high, cut apart
/// at the rip on the line x = 40, y = 0 with a gap of 2 (as Convert to
/// Sheet Metal records it); wall 2 in the plane y = 50, beside neither.
/// `gap`: whether the rip is recorded (a sheet from before mitcad#2098
/// has none).
fn tray_corner(gap: bool) -> SheetState {
    let frame = |origin: V3, x_axis: V3| SketchFrame {
        origin,
        x_axis,
        y_axis: [0.0, 0.0, 1.0],
    };
    SheetState {
        schema: 2,
        algorithm: ALGORITHM_VERSION,
        body: BodyUid::new(uid("F3"), 0),
        owner: crate::ids::ComponentUid::ROOT,
        shape_generation: String::new(),
        rules: uid("F1"),
        rules_version: String::new(),
        panels: Vec::new(),
        charts: vec![
            rectangle(0, frame([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]), (0.0, 39.0)),
            rectangle(1, frame([40.0, 0.0, 0.0], [0.0, 1.0, 0.0]), (1.0, 30.0)),
            rectangle(2, frame([0.0, 50.0, 0.0], [-1.0, 0.0, 0.0]), (-39.0, 0.0)),
        ],
        bends: Vec::new(),
        joins: Vec::new(),
        opened: Vec::new(),
        opened_panels: Vec::new(),
        lineage: Vec::new(),
        overlays: Vec::new(),
        gaps: if gap {
            vec![crate::sheet::SheetGap {
                panels: [panel(0), panel(1)],
                line: [[40.0, 0.0, 0.0], [40.0, 0.0, 20.0]],
                width: 2.0,
            }]
        } else {
            Vec::new()
        },
        invalidated: None,
        blockers: Vec::new(),
        approximation: None,
    }
}

/// The top edge (the rim) of panel `slot`.
fn rim(slot: u32) -> BoundaryRef {
    BoundaryRef {
        panel: panel(slot),
        curve: curve(slot, 3),
        piece: None,
        range: None,
        at: None,
    }
}

fn close(a: V3, b: V3) -> bool {
    norm(sub(a, b)) < 1e-9
}

#[test]
fn rim_edges_across_a_rip_are_one_corner_at_the_rips_corner() {
    let state = tray_corner(true);
    let found = edge_corners(&state, 1.0, &[rim(0), rim(1)]).unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, [0, 1]);
    // Where the two edges' lines come closest: the rip's top corner.
    assert!(close(found[0].1, [40.0, 0.0, 20.0]), "{found:?}");
    // In the other order too.
    let found = edge_corners(&state, 1.0, &[rim(1), rim(0)]).unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(close(found[0].1, [40.0, 0.0, 20.0]), "{found:?}");
}

/// Whether the edges `edges` of `state` make several groups apart.
fn edges_apart(state: &SheetState, edges: &[BoundaryRef]) -> bool {
    let ends: Vec<EdgeEnds> = edges
        .iter()
        .map(|edge| EdgeEnds::of(state, edge).unwrap())
        .collect();
    let refs: Vec<&BoundaryRef> = edges.iter().collect();
    apart(edges.len(), &corners(state, 1.0, &ends, &refs).unwrap())
}

#[test]
fn without_a_recorded_gap_or_across_panels_that_are_no_neighbours_edges_are_apart() {
    // A sheet from before the gaps were recorded: the ends are 1.4 mm
    // apart, which is never read as a gap. Edges that meet none of the
    // others are no corner, and not refused (mitcad#4051): each gets its
    // own wall.
    let old = tray_corner(false);
    assert!(
        edge_corners(&old, 1.0, &[rim(0), rim(1)])
            .unwrap()
            .is_empty()
    );
    assert!(edges_apart(&old, &[rim(0), rim(1)]));
    // Panels 0 and 2 have no gap between them; 1 and 2 neither.
    let state = tray_corner(true);
    for edges in [[rim(0), rim(2)], [rim(1), rim(2)]] {
        assert!(edge_corners(&state, 1.0, &edges).unwrap().is_empty());
        assert!(edges_apart(&state, &edges));
    }
    // The gap's panels, but ends at different places along it: the bottom
    // of one wall and the rim of the other do not meet.
    let bottom = BoundaryRef {
        curve: curve(0, 1),
        ..rim(0)
    };
    assert!(
        edge_corners(&state, 1.0, &[bottom.clone(), rim(1)])
            .unwrap()
            .is_empty()
    );
    assert!(edges_apart(&state, &[bottom, rim(1)]));
    // Rims across the rip are one corner; with the rim of wall 2 beside
    // neither, two groups: the corner and the lone edge.
    assert!(!edges_apart(&state, &[rim(0), rim(1)]));
    assert!(edges_apart(&state, &[rim(0), rim(1), rim(2)]));
    assert_eq!(
        edge_corners(&state, 1.0, &[rim(0), rim(1), rim(2)])
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn three_edges_at_one_corner_are_refused_with_their_walls_and_the_corner() {
    // Wall 3 in the plane x = 39 from y = 0 to -10: its bottom starts where
    // wall 0's bottom ends and its right side starts.
    let mut state = tray_corner(false);
    state.charts.push(rectangle(
        3,
        SketchFrame {
            origin: [39.0, 0.0, 0.0],
            x_axis: [0.0, -1.0, 0.0],
            y_axis: [0.0, 0.0, 1.0],
        },
        (0.0, 10.0),
    ));
    let side = |slot: u32, s: u32| BoundaryRef {
        panel: panel(slot),
        curve: curve(slot, s),
        piece: None,
        range: None,
        at: None,
    };
    let edges = [side(0, 1), side(0, 2), side(3, 1)];
    let refusal = edge_corners(&state, 1.0, &edges).unwrap_err();
    let error = FeatureError::from_text(&refusal);
    assert!(
        error
            .message
            .contains("More than two of the flange's edges meet at one corner"),
        "{refusal}"
    );
    assert!(!error.message.contains("F3"), "{refusal}");
    // The three walls and the corner are painted.
    for edge in &edges {
        assert!(error.places.contains(&edge_place(edge)), "{refusal}");
    }
    assert!(
        error.places.iter().any(
            |place| matches!(place, NoticePlace::Point { at } if close(*at, [39.0, 0.0, 0.0]))
        ),
        "{refusal}"
    );
}

#[test]
fn walls_across_a_rip_are_mitred_on_the_rips_bisecting_plane() {
    let state = tray_corner(true);
    let rules = rules();
    for position in [
        SheetPosition::BendLine,
        SheetPosition::Inside,
        SheetPosition::Outside,
    ] {
        for angle in [FRAC_PI_2, -FRAC_PI_2] {
            let metrics = BendMetrics::past_half_turn(angle, None, &rules).unwrap();
            let tangent = metrics.offset(position).unwrap();
            let geometry = [rim(0), rim(1)]
                .map(|edge| EdgeGeometry::new(&state, &edge, tangent, &metrics).unwrap());
            let ends = [rim(0), rim(1)].map(|edge| EdgeEnds::of(&state, &edge).unwrap());
            let found = corners(&state, 1.0, &ends, &[&rim(0), &rim(1)]).unwrap();
            assert_eq!(found.len(), 1);
            let c = &found[0];
            assert!(c.gap);
            let n = {
                let d = sub(geometry[0].away(c.ends[0]), geometry[1].away(c.ends[1]));
                scale(d, 1.0 / norm(d))
            };
            // The bisecting plane holds the rip's line: the walls are
            // mitred as at a touching corner, symmetric about the rip.
            assert!(dot(n, [0.0, 0.0, 1.0]).abs() < 1e-12);
            let point = mitre_point(&geometry[0], &geometry[1], corner_point(&ends, c));
            assert!(
                dot(n, sub(point, [40.0, 0.0, 7.0])).abs() < 1e-9,
                "{position:?} {angle}: {point:?}"
            );
            // The gap a flange records there: in the same plane, along the
            // walls (here lips in one plane: level, along the diagonal).
            let gap = corner_gap(uid("F5"), &geometry, &ends, c, (0.5, 20.0)).unwrap();
            assert_eq!(
                gap.panels,
                [0, 1].map(|slot| PanelId {
                    feature: uid("F5"),
                    slot
                })
            );
            let along = sub(gap.line[1], gap.line[0]);
            assert!((norm(along) - 20.0).abs() < 1e-9);
            assert!(dot(n, along).abs() < 1e-9);
            assert!(dot(n, sub(gap.line[0], [40.0, 0.0, 7.0])).abs() < 1e-9);
            assert!(dot(along, geometry[0].wall_x) > 0.0);
            assert_eq!(gap.width, 0.5);
        }
    }
}

#[test]
fn a_sheet_saved_without_gaps_still_loads_and_gaps_are_kept() {
    let without = tray_corner(false);
    let text = serde_json::to_value(&without).unwrap();
    assert!(text.get("gaps").is_none(), "{text}");
    let read: SheetState = serde_json::from_value(text).unwrap();
    assert!(read.gaps.is_empty());
    let with = tray_corner(true);
    let read: SheetState = serde_json::from_value(serde_json::to_value(&with).unwrap()).unwrap();
    assert_eq!(read.gaps, with.gaps);
    // Moved with the sheet.
    let moved = with.transformed(&crate::transform::Transform::translation([0.0, 0.0, 5.0]));
    assert!(close(moved.gaps[0].line[1], [40.0, 0.0, 25.0]));
}

/// Where the bend of a flange's edge ends at a corner the rules' corner
/// relief opens (mitcad#2411): the edge y = 0 of a face reaching to
/// x = 40 at the corner, Inside, t = 1, r = 1 (its tangent line at y = 2,
/// its wall at y = 0..1 from z = 2 up), the next edge's tangent line at
/// x = 38 (J0 = (38, 2)), the corner's bisecting plane x + y = 40.
#[test]
fn a_bend_at_an_opened_corner_runs_to_the_other_tangent_line_as_its_wall_covers_it() {
    let bend = |angle: f64| CylinderEmbedding {
        centre: [0.0, 2.0, 2.0],
        axis: [1.0, 0.0, 0.0],
        radial_start: [0.0, 0.0, -1.0],
        angular_direction: [0.0, -1.0, 0.0],
        inside_radius: 1.0,
        neutral_radius: 1.44,
        angle_extent: angle,
        inner_is_front: false,
    };
    let upper = |limit: Limit| match limit {
        Limit::Upper(v) => v,
        _ => panic!("not an upper limit"),
    };
    let half = std::f64::consts::FRAC_1_SQRT_2;
    let n = [-half, -half, 0.0];
    let mitre = |gap: f64| Keep {
        normal: n,
        offset: dot(n, [39.5, 0.5, 0.0]) + gap / 2.0,
    };
    let tangent = Keep {
        normal: [-1.0, 0.0, 0.0],
        offset: -38.0,
    };
    let c = bend(FRAC_PI_2);
    // Gap 1: the bisecting plane ends the bend g/sqrt2 short of J0, its
    // wall's root reaches x = 39 - g/sqrt2; opened, the bend runs to J0.
    let open = Opened {
        mitre: mitre(1.0),
        tangent,
    };
    assert!((upper(bend_limit(&c, 1.0, &open.mitre)) - (38.0 - half)).abs() < 1e-12);
    assert!((upper(root_limit(&c, 1.0, &open.mitre)) - (39.0 - half)).abs() < 1e-12);
    let reached = upper(opened_limit(&c, 1.0, &open, &[open.mitre]));
    assert!((reached - 38.0).abs() < 1e-12, "{reached}");
    // Gap 3: the wall's root ends short of J0, and so does the bend.
    let open = Opened {
        mitre: mitre(3.0),
        tangent,
    };
    let reached = upper(opened_limit(&c, 1.0, &open, &[open.mitre]));
    assert!((reached - (39.0 - 3.0 * half)).abs() < 1e-12, "{reached}");
    // Past a half turn the bend keeps the bisecting plane's limit.
    let past = bend(1.2 * std::f64::consts::PI);
    let kept = upper(opened_limit(&past, 1.0, &open, &[open.mitre]));
    assert!((kept - upper(bend_limit(&past, 1.0, &open.mitre))).abs() < 1e-12);
}

/// A tray's long wall and an end wall beside the end of its top edge
/// (mitcad#2445): wall 0 of [`tray_corner`] (in y = -1..0, x from 0 to
/// 39, 20 high) and wall 1 in the slab x = `at`..`at + 1`, from y = 2 to
/// 30, as high.
fn lip_tray(at: f64) -> SheetState {
    let mut state = tray_corner(false);
    state.charts.truncate(1);
    state.charts.push(rectangle(
        1,
        SketchFrame {
            origin: [at, 0.0, 0.0],
            x_axis: [0.0, 1.0, 0.0],
            y_axis: [0.0, 0.0, 1.0],
        },
        (2.0, 30.0),
    ));
    state
}

#[test]
fn a_lip_keeps_the_gap_short_of_a_wall_beside_its_end() {
    let rules = rules();
    // A lip of 9 on the long wall's top edge, Bend Line, folded either
    // way: its wall level at the top, 1 to 10 off the long wall on its
    // side.
    let keeps = |state: &SheetState| -> Vec<Vec<Keep>> {
        [FRAC_PI_2, -FRAC_PI_2]
            .map(|angle| {
                let metrics = BendMetrics::past_half_turn(angle, None, &rules).unwrap();
                let tangent = metrics.offset(SheetPosition::BendLine).unwrap();
                let edge = EdgeGeometry::new(state, &rim(0), tangent, &metrics).unwrap();
                [End::Start, End::End]
                    .into_iter()
                    .flat_map(|end| {
                        walls_beside(
                            state,
                            uid("F9"),
                            panel(0),
                            1.0,
                            &edge,
                            end,
                            1.0,
                            &[(&edge, 9.0)],
                        )
                    })
                    .map(|(keep, _, _)| keep)
                    .collect()
            })
            .into_iter()
            .collect()
    };
    // The end wall stands 0.5 to 1.5 past the edge's end at x = 0: folded
    // over it the lip would pass into its top; it keeps the gap short of
    // its surface x = 1.5 (x >= 2.5). Folded the other way, it is clear.
    let found = keeps(&lip_tray(0.5));
    assert_eq!(
        found.iter().filter(|k| !k.is_empty()).count(),
        1,
        "{found:?}"
    );
    let all: Vec<&Keep> = found.iter().flatten().collect();
    assert_eq!(all.len(), 1, "{found:?}");
    assert!(norm(sub(all[0].normal, [1.0, 0.0, 0.0])) < 1e-9, "{all:?}");
    assert!((all[0].offset - 2.5).abs() < 1e-9, "{all:?}");
    // An end wall already clear of the edge's end (x = -1.5..-0.5, 0.5
    // short of it), or across from neither end: no keep, the lip as it is.
    assert!(keeps(&lip_tray(-1.5)).iter().all(Vec::is_empty));
    assert!(keeps(&lip_tray(60.0)).iter().all(Vec::is_empty));
}

/// The lines of a wall's outline by their generated slot, each with its
/// ends in order along it (lower first).
fn outline(region: &MaterialRegion) -> Vec<(u32, [f64; 2], [f64; 2])> {
    let mut out: Vec<(u32, [f64; 2], [f64; 2])> = region
        .loops
        .iter()
        .flat_map(|l| &l.edges)
        .map(|e| {
            let SheetCurveId::Generated { slot, .. } = e.piece.curve else {
                panic!("a generated curve: {:?}", e.piece.curve);
            };
            let (a, b) = line(e).expect("a line");
            let (a, b) = if (a[0], a[1]) <= (b[0], b[1]) {
                (a, b)
            } else {
                (b, a)
            };
            (slot, a, b)
        })
        .collect();
    out.sort_by_key(|(slot, _, _)| *slot);
    out
}

/// A cross-section's wall before a further bend (mitcad#3380): its far end
/// carries that bend where the bend covers it (`51`), the rest of the end
/// free on either side (`54`, `57`), as its root carries its own bend
/// (`53`) with the free root beside it (`55`, `56`); a corner cut that
/// leaves part of the next bend uncovered is refused in words.
#[test]
fn a_walls_far_end_carries_the_next_bend_and_is_free_beside_it() {
    let (region, _) = wall_polygon(
        uid("F9"),
        300,
        6.0,
        10.0,
        (-2.0, 12.0),
        &[],
        Some((1.0, 9.0)),
        (false, false),
        &[],
    )
    .expect("a wall");
    let lines = outline(&region);
    let expected: [(u32, [f64; 2], [f64; 2]); 8] = [
        (350, [0.0, -2.0], [6.0, -2.0]),
        (351, [6.0, 1.0], [6.0, 9.0]),
        (352, [0.0, 12.0], [6.0, 12.0]),
        (353, [0.0, 0.0], [0.0, 10.0]),
        (354, [6.0, -2.0], [6.0, 1.0]),
        (355, [0.0, -2.0], [0.0, 0.0]),
        (356, [0.0, 10.0], [0.0, 12.0]),
        (357, [6.0, 9.0], [6.0, 12.0]),
    ];
    assert_eq!(lines.len(), expected.len(), "{lines:?}");
    for ((slot, a, b), (want, p, q)) in lines.iter().zip(expected) {
        assert_eq!(*slot, want, "{lines:?}");
        let near = |u: [f64; 2], v: [f64; 2]| (u[0] - v[0]).hypot(u[1] - v[1]) < 1e-9;
        assert!(near(*a, p) && near(*b, q), "{slot}: {lines:?}");
    }
    // The last wall of a section keeps its far end whole, `51`.
    let whole = (0.0, 10.0);
    let free = (false, false);
    let (last, _) = wall_polygon(uid("F9"), 300, 6.0, 10.0, whole, &[], None, free, &[]).unwrap();
    let slots: Vec<u32> = outline(&last).iter().map(|(slot, _, _)| *slot).collect();
    assert_eq!(slots, [350, 351, 352, 353]);
    // A corner's line y >= x / 2 - 1 covers the whole root but leaves the
    // far end from y = 2 only, short of the next bend's 1.
    let size = 1.25_f64.sqrt();
    let cut = [-0.5 / size, 1.0 / size, -1.0 / size];
    let e = wall_polygon(
        uid("F9"),
        300,
        6.0,
        10.0,
        (-2.0, 12.0),
        &[(cut, 58)],
        Some((1.0, 9.0)),
        (false, false),
        &[],
    )
    .expect_err("the next bend uncovered");
    assert!(
        e.contains("would not cover the whole of the bend after it"),
        "{e}"
    );
}

/// A cross-section's steps along an edge (mitcad#3380): each later bend
/// starts at the far end of the wall before it, its axis along the edge,
/// as a flange's later bends do.
#[test]
fn a_sections_later_bend_starts_at_the_far_end_of_the_wall_before_it() {
    let rules = rules();
    // Along -x from the origin (e x m the front-to-back normal), the
    // panel's outward direction -y, its back +z: up 7 at the inner setback
    // (Outside), then a quarter bend outwards.
    let frame = PortFrame {
        origin: [0.0, 0.0, 0.0],
        m: [0.0, -1.0, 0.0],
        e: [-1.0, 0.0, 0.0],
        n: [0.0, 0.0, 1.0],
        to_operation: Isometry2::IDENTITY,
        width: 40.0,
    };
    let metrics = [
        BendMetrics::past_half_turn(FRAC_PI_2, None, &rules).unwrap(),
        BendMetrics::past_half_turn(-FRAC_PI_2, None, &rules).unwrap(),
    ];
    let tangent = metrics[0].offset(SheetPosition::Outside).unwrap();
    let chain = section_chain(&frame, tangent, &metrics, &[7.0, 6.0]).unwrap();
    assert_eq!(chain.len(), 2);
    let near = |u: V3, v: V3| norm(sub(u, v)) < 1e-9;
    // The first bend's centre 2 above the plate's front, 1 inside the
    // edge; the second's 2 out from the edge's line at the first wall's
    // top (z = 9).
    assert!(
        near(chain[0].cylinder.centre, [0.0, 1.0, 2.0]),
        "{:?}",
        chain[0].cylinder.centre
    );
    assert!(
        near(chain[1].cylinder.centre, [0.0, -2.0, 9.0]),
        "{:?}",
        chain[1].cylinder.centre
    );
    assert!(near(chain[1].cylinder.axis, [-1.0, 0.0, 0.0]));
    // The lip's front surface at z = 10, running outwards from y = -2.
    let SheetEmbedding::Plane { front_frame, .. } = &chain[1].moving else {
        panic!("a planar wall");
    };
    assert!(
        near(front_frame.origin, [0.0, -2.0, 10.0]),
        "{front_frame:?}"
    );
    assert!(
        near(front_frame.x_axis, [0.0, -1.0, 0.0]),
        "{front_frame:?}"
    );
}

/// The value of an upper limit, else a failure naming the case.
fn upper(limit: Limit, what: &str) -> f64 {
    match limit {
        Limit::Upper(v) => v,
        _ => panic!("{what}: not an upper limit"),
    }
}

/// A Diagonal corner (mitcad#3520) of the reported tray, t 2.5, a 100 x 100
/// face with its corner at x = y = 50, the flange Inside (setback 5), Corner
/// Gap 0.2: the wall on the edge y = 50 (outer surface y = 50, inner 47.5,
/// rising along z from its root) ends square where its inner surface is
/// half the gap off the bisecting plane x = y, at x = 47.5 - 0.2 / sqrt 2,
/// whatever its length; the bend's tangent line on the face (y = 45) ends at
/// the other bend's tangent line, x = 45.
#[test]
fn a_diagonal_corners_wall_ends_square_half_the_gap_off_and_its_bend_at_the_tangent_lines() {
    let s = std::f64::consts::FRAC_1_SQRT_2;
    // The bisecting plane's keep of this wall: the side y - x >= 0.2 / sqrt 2.
    let mitre = Keep {
        normal: [-s, s, 0.0],
        offset: 0.1,
    };
    // The wall's front frame where it starts at the edge's start (x = 0 is
    // axial 0): its front the outer surface, its back along -(x × y).
    let front = SketchFrame {
        origin: [0.0, 50.0, 5.0],
        x_axis: [0.0, 0.0, 1.0],
        y_axis: [1.0, 0.0, 0.0],
    };
    let e = [1.0, 0.0, 0.0];
    let expected = 47.5 - 0.2 * s;
    for length in [20.0, 5.0] {
        let v = upper(square_limit(&front, e, length, 2.5, &mitre), "the wall");
        assert!((v - expected).abs() < 1e-9, "{v} for a wall {length} long");
    }
    // The other bend's tangent line, x = 45 on the face, its panel's side
    // x <= 45.
    let tangent = Keep {
        normal: [-1.0, 0.0, 0.0],
        offset: -45.0,
    };
    let frame = PortFrame {
        origin: [-50.0, 50.0, 2.5],
        m: [0.0, -1.0, 0.0],
        e,
        n: [0.0, 0.0, 1.0],
        to_operation: Isometry2::IDENTITY,
        width: 100.0,
    };
    let v = upper(tangent_line_limit(&frame, 5.0, &tangent), "the bend");
    assert!((v - 95.0).abs() < 1e-9, "{v}");
    // A keep along the line itself limits nothing.
    let along = Keep {
        normal: [0.0, 0.0, -1.0],
        offset: -2.5,
    };
    assert!(matches!(
        tangent_line_limit(&frame, 5.0, &along),
        Limit::Free
    ));
}

/// A lip's bend (t 2.5, r 2.5, K 0.47) on the top edge of the reported
/// tray's wall y = 50, its tangent line on the wall at z = 20 and its axis
/// at y = 52.5, z = 20; turned outward (`inward` false: the bend's outer
/// surface, r + t = 5, faces the tray at the start) or inward (its axis at y
/// = 45, the inner surface on the wall's inside, y = 47.5).
fn lip_bend(inward: bool) -> CylinderEmbedding {
    CylinderEmbedding {
        centre: [0.0, if inward { 45.0 } else { 52.5 }, 20.0],
        axis: [1.0, 0.0, 0.0],
        radial_start: [0.0, if inward { 1.0 } else { -1.0 }, 0.0],
        angular_direction: [0.0, 0.0, 1.0],
        inside_radius: 2.5,
        neutral_radius: 2.5 + 0.47 * 2.5,
        angle_extent: FRAC_PI_2,
        inner_is_front: false,
    }
}

/// A Diagonal corner across a corner gap (mitcad#3560), the reported tray's
/// lips at its corner x = y = 50, Corner Gap 0.2 (h = 0.2 / sqrt 2 off the
/// bisecting plane x = y): an outward lip's bend starts where the wall's top
/// edge ends (its cross-section there, y 47.5 to 50, keeps to the plane up
/// to x = 47.5 - h), ends on its wall's root at x = 52.5 - h, and between
/// them ends, at each angle, where its whole cross-section clears the plane:
/// x = 52.5 - 5 cos(angle) - h, short of the straight developed line (which
/// would pass into the other lip's bend). An inward lip's straight line
/// keeps clear of the plane: its end stays the line.
#[test]
fn a_lips_bend_across_a_gap_ends_where_each_angle_clears_the_bisecting_plane() {
    use crate::sheet::BoundedCurve2Ext;
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let h = 0.2 * s;
    let mitre = Keep {
        normal: [-s, s, 0.0],
        offset: 0.1,
    };
    let outward = lip_bend(false);
    let neutral = outward.neutral_radius;
    let allowance = neutral * FRAC_PI_2;
    let start = upper(angle_limit(&outward, 2.5, &mitre, 0.0), "the start");
    assert!((start - (47.5 - h)).abs() < 1e-9, "{start}");
    let root = upper(root_limit(&outward, 2.5, &mitre), "the root");
    assert!((root - (52.5 - h)).abs() < 1e-9, "{root}");
    let end = diagonal_end(&outward, 2.5, &mitre, allowance, [start, root], false, 0.0);
    assert!(matches!(end, SegmentGeometry::BSpline { .. }), "{end:?}");
    let curve = crate::sheet::BoundedCurve2::from_geometry(end).unwrap();
    let (a, b) = curve.ends().unwrap();
    assert!(a[0].abs() < 1e-12 && (a[1] - start).abs() < 1e-12, "{a:?}");
    assert!(
        (b[0] - allowance).abs() < 1e-12 && (b[1] - root).abs() < 1e-12,
        "{b:?}"
    );
    let (t0, t1) = (curve.range.first, curve.range.last);
    for i in 0..=200 {
        let [u, v] = curve.point(t0 + (t1 - t0) * f64::from(i) / 200.0).unwrap();
        assert!((-1e-12..=allowance + 1e-12).contains(&u), "{u}");
        let expected = 52.5 - 5.0 * (u / neutral).cos() - h;
        assert!((v - expected).abs() < 1e-5, "{v} against {expected} at {u}");
        assert!(
            v <= start + 5.0 * u / allowance + 1e-9,
            "{v} past the line at {u}"
        );
    }
    // Shifted, the same curve less the shift.
    let shifted = diagonal_end(&outward, 2.5, &mitre, allowance, [start, root], false, 40.0);
    let shifted = crate::sheet::BoundedCurve2::from_geometry(shifted).unwrap();
    let (a, _) = shifted.ends().unwrap();
    assert!((a[1] - (start - 40.0)).abs() < 1e-12, "{a:?}");
    // The inward lip: from x = 47.5 - h on the wall to 45 - h on the root,
    // the plane's limit 45 + 2.5 cos(angle) - h never short of the line.
    let inward = lip_bend(true);
    let start = upper(angle_limit(&inward, 2.5, &mitre, 0.0), "the inward start");
    let root = upper(root_limit(&inward, 2.5, &mitre), "the inward root");
    assert!((start - (47.5 - h)).abs() < 1e-9 && (root - (45.0 - h)).abs() < 1e-9);
    let end = diagonal_end(&inward, 2.5, &mitre, allowance, [start, root], false, 0.0);
    assert_eq!(
        end,
        SegmentGeometry::Line {
            start: [0.0, start],
            end: [allowance, root],
        }
    );
    // The keep limits the bend from above only: as the end below, the
    // straight line.
    let end = diagonal_end(&outward, 2.5, &mitre, allowance, [10.0, 12.0], true, 0.0);
    assert!(matches!(end, SegmentGeometry::Line { .. }), "{end:?}");
}

/// A flange on one edge whose wall passes through another feature's wall
/// (mitcad#5004): the advice names the slot route and the other wall, the
/// one that is no wall or bend of the flange itself; a face contact and a
/// pair of the flange's own walls keep the advice of mitcad#2445.
#[test]
fn wall_clears_names_the_slot_route() {
    let refused = "sheet walls SheetFlange1 and SheetFlange3 pass through each other";
    let text = wall_clears(refused.to_owned(), "SheetFlange3");
    assert_eq!(
        FeatureError::from_text(&text).message,
        "sheet walls SheetFlange1 and SheetFlange3 pass through each other. Flip the flange, \
         or make it shorter or narrower (its Length or Width), so that its wall clears the \
         sheet's other walls. Where a tab goes through a slot, cut the slot in SheetFlange1 \
         before this flange, or draw the slot as a hole in this flange's profile (Edit \
         Profile)."
    );
    // The other wall as the refusal names it, also a further wall or after
    // the flange's own; a name that only begins as the flange's is another
    // feature's, and a name may hold " and ".
    let pair = |a: &str, b: &str| format!("sheet walls {a} and {b} pass through each other");
    let other = |a: &str, b: &str, own: &str| other_wall(&pair(a, b), own).map(str::to_owned);
    assert_eq!(
        other("SheetFlange2 (wall 2)", "SheetFlange3", "SheetFlange3").as_deref(),
        Some("SheetFlange2 (wall 2)")
    );
    assert_eq!(
        other("SheetFlange3 (bend)", "SheetFlange1", "SheetFlange3").as_deref(),
        Some("SheetFlange1")
    );
    assert_eq!(
        other("SheetFlange30", "SheetFlange3", "SheetFlange3").as_deref(),
        Some("SheetFlange30")
    );
    assert_eq!(
        other("Tab and slot", "Lip and tab", "Lip and tab").as_deref(),
        Some("Tab and slot")
    );
    assert_eq!(other("Lip (wall 2)", "Lip", "Lip"), None);
    assert_eq!(other("Wall1", "Wall2", "Lip"), None);
    // Without another feature's wall, and for a face contact, as before.
    let own_walls = wall_clears(pair("Lip (wall 2)", "Lip"), "Lip");
    assert!(own_walls.ends_with(WALL_CLEARS), "{own_walls}");
    let touch = "sheet walls SheetFlange1 and SheetFlange3 touch over a face, which a sheet \
                 body cannot hold: leave a seam gap between them";
    let touched = wall_clears(touch.to_owned(), "SheetFlange3");
    assert!(
        touched.ends_with(WALL_CLEARS) && !touched.contains("slot"),
        "{touched}"
    );
    // Other refusals unchanged.
    assert_eq!(
        wall_clears("the wall is too short".to_owned(), "Lip"),
        "the wall is too short"
    );
}
