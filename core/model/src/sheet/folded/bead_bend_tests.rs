// SPDX-License-Identifier: MIT
//! A bead across a bend (mitcad#2748) on a hand-built bracket: a base
//! panel, a 90-degree bend and a flange, as the sheet keeps them. The
//! tests lay a round bead's line across the bend, check where each part is
//! pressed (the panels' prisms and the bend's turn about its axis) by
//! placing the section's curves in 3D and measuring them against the
//! sheet's own charts, and check the refusals and the Flat Pattern's
//! drawing. The solids themselves are made and measured with OCCT by the
//! CLI test `cli.sheet_bead`.

use super::*;
use crate::ids::ComponentUid;
use crate::sheet::bead::{BeadDirection, BeadProfile, Piece};
use crate::sheet::folded::develop::chart_coordinates;
use std::f64::consts::FRAC_PI_2;

const T: f64 = 2.0;
const K: f64 = 0.3;
/// The bracket's width along the bend.
const W: f64 = 30.0;
/// Where the bead's line runs along the bend.
const V: f64 = 15.0;

fn panel(feature: u64) -> PanelId {
    PanelId {
        feature: FeatureUid(feature),
        slot: 0,
    }
}

fn bend_id(feature: u64) -> BendId {
    BendId {
        feature: FeatureUid(feature),
        slot: 0,
    }
}

fn patch(domain: SheetDomainRef, u0: f64, u1: f64, embedding: SheetEmbedding) -> SheetPatch {
    SheetPatch {
        domain,
        regions: vec![rectangle(domain.feature(), 10 * domain.slot(), [u0, 0.0], [u1, W]).unwrap()],
        embedding,
    }
}

/// Edge 1 of a chart's rectangle is its side `u = max`, edge 3 `u = min`.
fn port_side(patch: &SheetPatch, index: usize) -> ShapePortSide {
    let edge = &patch.regions[0].loops[0].edges[index];
    let (a, b) = edge.curve.ends().unwrap();
    ShapePortSide {
        boundary: BoundaryPieceRef {
            domain: patch.domain,
            piece: edge.piece.clone(),
        },
        span: edge.curve.range,
        axial: AxialMap {
            offset: a[1],
            scale: b[1] - a[1],
        },
    }
}

fn plane(origin: [f64; 3], x_axis: [f64; 3]) -> SheetEmbedding {
    SheetEmbedding::Plane {
        front_frame: SketchFrame {
            origin,
            x_axis,
            y_axis: [0.0, -1.0, 0.0],
        },
        front_to_back_sign: MaterialParity::Negative,
    }
}

/// The bend's allowance at inside radius `r`.
fn allowance(r: f64) -> f64 {
    (r + K * T) * FRAC_PI_2
}

/// A bracket of thickness 2: the base panel (x from -40 to 0, its front
/// at z = -2 and its back at z = 0), a bend of inside radius `r` about
/// the line x = 0, z = r whose inside is the back, and a flange 25 long
/// standing up at x = r + 2 (its front, the bend's outside).
fn bracket(r: f64) -> SheetState {
    let c = CylinderEmbedding {
        centre: [0.0, W, r],
        axis: [0.0, -1.0, 0.0],
        radial_start: [0.0, 0.0, -1.0],
        angular_direction: [1.0, 0.0, 0.0],
        inside_radius: r,
        neutral_radius: r + K * T,
        angle_extent: FRAC_PI_2,
        inner_is_front: false,
    };
    let charts = vec![
        patch(
            SheetDomainRef::Panel(panel(3)),
            -40.0,
            0.0,
            plane([0.0, W, -T], [1.0, 0.0, 0.0]),
        ),
        patch(
            SheetDomainRef::Bend(bend_id(4)),
            0.0,
            allowance(r),
            SheetEmbedding::Cylinder(c.clone()),
        ),
        patch(
            SheetDomainRef::Panel(panel(4)),
            0.0,
            25.0,
            plane([r + T, W, r], [0.0, 0.0, 1.0]),
        ),
    ];
    let joins = charts
        .windows(2)
        .enumerate()
        .map(|(i, pair)| ShapePort {
            token: i as u32,
            axial_interval: ParamSpan {
                first: 0.0,
                last: W,
            },
            first: port_side(&pair[0], 1),
            second: port_side(&pair[1], 3),
        })
        .collect();
    let side = BoundaryPieceRef {
        domain: SheetDomainRef::Panel(panel(4)),
        piece: generated(FeatureUid(4), 0),
    };
    let bend = BendDomain {
        id: bend_id(4),
        stationary: side.clone(),
        moving: side,
        folded_embedding: c.clone(),
        signed_angle: FRAC_PI_2,
        k_factor: K,
        radius: r,
        allowance: allowance(r),
        axial_interval: ParamSpan {
            first: 0.0,
            last: W,
        },
        rules: FeatureUid(1),
        rules_version: String::new(),
        lattice: None,
    };
    SheetState {
        schema: 2,
        algorithm: ALGORITHM_VERSION,
        body: BodyUid::new(FeatureUid(3), 0),
        owner: ComponentUid::ROOT,
        shape_generation: String::new(),
        rules: FeatureUid(1),
        rules_version: String::new(),
        panels: Vec::new(),
        charts,
        bends: vec![bend],
        joins,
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

/// A round bead 10 wide on the base panel's front along the line from
/// `start` to `end` (the base panel's chart).
fn bead_on(start: [f64; 2], end: [f64; 2], direction: BeadDirection, depth: f64) -> SheetBead {
    SheetBead {
        panel: panel(3),
        side: SheetReferenceSide::Front,
        chains: vec![BeadChain {
            elements: vec![BeadElement::Line { start, end }],
            closed: false,
        }],
        section: BeadSection {
            profile: BeadProfile::Round,
            width: 10.0,
            depth,
            radius: 2.0,
            angle: DEFAULT_ANGLE,
            direction,
            ends: BeadEnd::Round,
            run_out: 10.0,
            thickness: T,
        },
    }
}

/// The bead standing out of the base's front from 25 mm before the bend
/// to 12 mm up the flange.
fn standing_out(r: f64) -> SheetBead {
    bead_on(
        [-25.0, V],
        [allowance(r) + 12.0, V],
        BeadDirection::Out,
        3.0,
    )
}

fn embedding(state: &SheetState, domain: SheetDomainRef) -> &SheetEmbedding {
    &state
        .charts
        .iter()
        .find(|p| p.domain == domain)
        .unwrap()
        .embedding
}

fn near(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

fn near3(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| near(a[i], b[i], 1e-9))
}

/// Points along section curve pieces, `per_piece` steps each, in order.
fn samples(pieces: &[Piece], per_piece: usize) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    for piece in pieces {
        for k in 0..=per_piece {
            let f = k as f64 / per_piece as f64;
            out.push(match *piece {
                Piece::Line { a, b } => [a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])],
                Piece::Arc { c, r, start, sweep } => {
                    let at = start + f * sweep;
                    [c[0] + r * at.cos(), c[1] + r * at.sin()]
                }
            });
        }
    }
    out
}

/// `p` turned by `angle` about `axis`.
fn turned(p: [f64; 3], axis: &Axis, angle: f64) -> [f64; 3] {
    let k = mitcad_vec3::unit(axis.direction).unwrap();
    let v = sub(p, axis.origin);
    let (s, c) = angle.sin_cos();
    let along = scale(k, dot(k, v) * (1.0 - c));
    add(
        axis.origin,
        add(add(scale(v, c), scale(cross(k, v), s)), along),
    )
}

/// The distance from `p` to a polyline.
fn to_polyline(p: [f64; 3], polyline: &[[f64; 3]]) -> f64 {
    polyline
        .windows(2)
        .map(|w| {
            let d = sub(w[1], w[0]);
            let l = dot(d, d);
            let k = if l > 0.0 {
                (dot(sub(p, w[0]), d) / l).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let q = add(w[0], scale(d, k));
            let e = sub(p, q);
            dot(e, e).sqrt()
        })
        .fold(f64::INFINITY, f64::min)
}

/// The section placed by `place` (its point for a section point): each
/// point of the face's curve lies at its depth from the bead's face and
/// its place across the bead (`chart`: a face's chart coordinates and
/// depth of a model point), and the face's curve stays the sheet's
/// thickness from the other surface's within 0.000001 mm.
fn keeps_thickness(
    section: &Section,
    place: &dyn Fn([f64; 2]) -> [f64; 3],
    chart: &dyn Fn([f64; 3]) -> ([f64; 2], f64),
) {
    let face = samples(&section.face, 40);
    let other: Vec<[f64; 3]> = samples(&section.other, 8000)
        .into_iter()
        .map(place)
        .collect();
    for p in &face {
        let q = place(*p);
        let (at, depth) = chart(q);
        // Standing out of the front: above the front by its height.
        assert!(near(depth, -p[1], 1e-9), "{p:?}: depth {depth}");
        assert!(near((at[1] - V).abs(), p[0].abs(), 1e-9), "{p:?}: {at:?}");
        let gap = to_polyline(q, &other);
        assert!(near(gap, T, 1e-6), "{p:?}: {gap} apart");
    }
}

#[test]
fn a_line_across_the_bend_is_cut_into_its_faces_parts() {
    let r = 3.0;
    let state = bracket(r);
    let bead = standing_out(r);
    let section = bead.section.section().unwrap();
    assert!(reaches_bend(&state, &bead, &section).unwrap());
    let laid = across(&state, &bead, &section, None).unwrap();
    // The bend's developed strip and the flange lie on beyond the base.
    let ba = allowance(r);
    let bend = SheetDomainRef::Bend(bend_id(4));
    let flange = SheetDomainRef::Panel(panel(4));
    let on_base = |domain: SheetDomainRef, p: [f64; 2]| laid.maps[&domain].point(p);
    let p = on_base(bend, [1.0, 2.0]);
    assert!(near(p[0], 1.0, 1e-9) && near(p[1], 2.0, 1e-9), "{p:?}");
    let p = on_base(flange, [1.0, 2.0]);
    assert!(near(p[0], ba + 1.0, 1e-9) && near(p[1], 2.0, 1e-9), "{p:?}");
    // 25 mm on the base, the bend's allowance, 12 mm on the flange.
    let length = 37.0 + ba;
    let parts = &laid.parts[0][0];
    assert_eq!(parts.len(), 3, "{parts:?}");
    let base = SheetDomainRef::Panel(panel(3));
    assert_eq!(
        parts.iter().map(|p| p.domain).collect::<Vec<_>>(),
        vec![base, bend, flange]
    );
    assert_eq!(parts[0].from, 0.0);
    assert!(near(parts[0].to, 25.0 / length, 1e-12));
    assert!(near(parts[1].from, 25.0 / length, 1e-12));
    assert!(near(parts[1].to, (25.0 + ba) / length, 1e-12));
    assert!(near(parts[2].from, (25.0 + ba) / length, 1e-12));
    assert_eq!(parts[2].to, 1.0);
    assert_eq!(laid.domains, vec![base, bend, flange]);
    // Standing out of the base's front is pressed away from the bend's
    // inside: the tools reach half a thickness past the surfaces.
    assert_eq!(laid.margin, 1.0);
    // A bead that keeps clear of the bend does not reach it.
    let clear = bead_on([-35.0, V], [-15.0, V], BeadDirection::Out, 3.0);
    assert!(!reaches_bend(&state, &clear, &section).unwrap());
}

#[test]
fn the_bead_keeps_the_thickness_in_the_panels_and_the_bend() {
    let r = 3.0;
    let state = bracket(r);
    let bead = standing_out(r);
    let section = bead.section.section().unwrap();
    let laid = across(&state, &bead, &section, None).unwrap();
    let line = bead.chains[0].elements[0];
    let parts = &laid.parts[0][0];
    let piece = |k: usize| line.part(parts[k].from, parts[k].to);
    let base = SheetDomainRef::Panel(panel(3));
    let bend = SheetDomainRef::Bend(bend_id(4));
    let flange = SheetDomainRef::Panel(panel(4));
    let chart = |domain: SheetDomainRef| {
        let embedding = embedding(&state, domain).clone();
        move |q: [f64; 3]| chart_coordinates(&embedding, q, T).expect("on the face's chart")
    };

    // The base: the section swept along the line.
    let on_base = Placed::new(
        state.charts.iter().find(|p| p.domain == base).unwrap(),
        &bead,
    )
    .unwrap();
    let (frame, _) = on_base
        .line_frame(piece(0).start(), piece(0).end(), 0.0)
        .unwrap();
    keeps_thickness(&section, &|p| frame.point(p), &chart(base));

    // The bend: the section turned a quarter turn about its axis.
    let Place::Bend(turn_place) = laid.place(&state, &bead, bend).unwrap() else {
        panic!("the bend is folded");
    };
    let (frame, axis, angle) = turn_place.turn(&piece(1)).unwrap();
    assert!(near(angle, FRAC_PI_2, 1e-12), "{angle}");
    for at in [0.0, angle / 3.0, angle] {
        keeps_thickness(
            &section,
            &|p| turned(frame.point(p), &axis, at),
            &chart(bend),
        );
    }
    // It meets the base's part where the base ends.
    assert!(near3(frame.origin, on_base.point(piece(0).end())));
    assert!(near3(frame.y_axis, on_base.press));

    // The flange: swept along the line again, where the bend ends.
    let Place::Flat(on_flange) = laid.place(&state, &bead, flange).unwrap() else {
        panic!("the flange is flat");
    };
    let (flange_frame, _) = on_flange
        .line_frame(piece(2).start(), piece(2).end(), 0.0)
        .unwrap();
    keeps_thickness(&section, &|p| flange_frame.point(p), &chart(flange));
    assert!(near3(
        flange_frame.origin,
        turned(frame.origin, &axis, angle)
    ));
    let pressed = sub(
        turned(add(frame.origin, frame.y_axis), &axis, angle),
        turned(frame.origin, &axis, angle),
    );
    assert!(near3(flange_frame.y_axis, pressed));
}

#[test]
fn a_bend_whose_radius_cannot_take_the_depth_is_refused_in_words() {
    let r = 3.0;
    let state = bracket(r);
    let ba = allowance(r);
    let line = |direction, depth| bead_on([-25.0, V], [ba + 12.0, V], direction, depth);
    // Pressed into the front, towards the back: the bend's inside.
    let deep = line(BeadDirection::In, 3.5);
    let section = deep.section.section().unwrap();
    let refused = across(&state, &deep, &section, None).unwrap_err();
    assert!(
        refused.contains("the bend's inside radius of 3 mm cannot take the bead's depth of 3.5 mm"),
        "{refused}"
    );
    // Less deep than the radius: carried through the bend.
    let shallow = line(BeadDirection::In, 2.5);
    let section = shallow.section.section().unwrap();
    let laid = across(&state, &shallow, &section, None).unwrap();
    assert_eq!(laid.parts[0][0].len(), 3);
    assert_eq!(laid.margin, 1.0);
    // Standing out, away from the bend's inside: any depth.
    let out = line(BeadDirection::Out, 3.5);
    let section = out.section.section().unwrap();
    assert!(across(&state, &out, &section, None).is_ok());
    // A tight bend pressed on its outside: the tools reach past the
    // inside by half the radius only.
    let tight = bracket(1.0);
    let out = bead_on(
        [-25.0, V],
        [allowance(1.0) + 12.0, V],
        BeadDirection::Out,
        3.0,
    );
    let section = out.section.section().unwrap();
    assert_eq!(across(&tight, &out, &section, None).unwrap().margin, 0.5);
}

#[test]
fn lines_that_do_not_cross_the_bend_squarely_are_refused_in_words() {
    let r = 3.0;
    let state = bracket(r);
    let ba = allowance(r);
    let refused = |bead: SheetBead, words: &str| {
        let section = bead.section.section().unwrap();
        let message = across(&state, &bead, &section, None).unwrap_err();
        assert!(message.contains(words), "{message}");
    };
    // At an angle to the bend.
    refused(
        bead_on([-25.0, 13.0], [ba + 12.0, 17.0], BeadDirection::Out, 3.0),
        "at right angles to the bend",
    );
    // Ending in the bend.
    refused(
        bead_on([-25.0, V], [ba / 2.0, V], BeadDirection::Out, 3.0),
        "reaches a bend of its face",
    );
    // Ending on the flange too near the bend for its round end.
    refused(
        bead_on([-25.0, V], [ba + 3.0, V], BeadDirection::Out, 3.0),
        "reaches a bend of its face",
    );
    // Too near the flange's side edge.
    refused(
        bead_on([-25.0, 3.0], [ba + 12.0, 3.0], BeadDirection::Out, 3.0),
        "keeps clear of the sheet's edges",
    );
}

#[test]
fn the_flat_pattern_draws_the_bead_across_the_bend_at_its_developed_length() {
    let r = 3.0;
    let state = bracket(r);
    let bead = standing_out(r);
    let section = bead.section.section().unwrap();
    let laid = across(&state, &bead, &section, None).unwrap();
    // The center line whole: the seams do not cut it; across the bend it
    // has the bend's developed length.
    let ba = allowance(r);
    let centre = on_sheet(&bead.centre_lines(), &state, &laid.maps).unwrap();
    assert_eq!(
        centre,
        vec![SegmentGeometry::Line {
            start: [-25.0, V],
            end: [ba + 12.0, V]
        }]
    );
    // The outline: its two sides through the bend and its two round ends.
    let outline = on_sheet(&bead.outline(&section).unwrap(), &state, &laid.maps).unwrap();
    assert_eq!(outline.len(), 4, "{outline:?}");
    let sides = outline
        .iter()
        .filter(|g| {
            matches!(g, SegmentGeometry::Line { start, end }
            if near((end[0] - start[0]).abs(), 37.0 + ba, 1e-9))
        })
        .count();
    assert_eq!(sides, 2, "{outline:?}");
}
