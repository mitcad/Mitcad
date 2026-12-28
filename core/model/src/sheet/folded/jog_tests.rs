// SPDX-License-Identifier: MIT
//! A Jog's sizes and the blank it lengthens (mitcad#7240), with no kernel:
//! a sheet 2 mm thick with bends of inside radius 3 and K-factor 0.4, so a
//! quarter turn's allowance is `PI / 2 * 3.8` and the two bends alone rise
//! `3 + 3 + 2 = 8`.

use super::*;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI, SQRT_2, TAU};

const FEATURE: FeatureUid = FeatureUid(9);

fn rules(k: f64) -> SheetRulesDef<f64> {
    serde_json::from_value(serde_json::json!({
        "thickness": 2, "bend_radius": 3,
        "allowance": {"type": "k_factor", "k": k}, "reference_side": "front",
        "bend_relief": {"type": "round", "width": 2, "depth": 3},
        "corner_relief": {"type": "round", "width": 2, "depth": 3}
    }))
    .expect("rules")
}

fn bends(angle: f64, k: f64) -> [BendMetrics; 2] {
    [angle, -angle].map(|a| BendMetrics::new(a, None, &rules(k)).expect("bend"))
}

fn stepped(angle: f64, offset: f64, measure: JogMeasure) -> Result<Step, f64> {
    let [first, second] = bends(angle, 0.4);
    step(&first, &second, offset, measure)
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn the_wall_is_what_the_bends_leave_of_the_offset() {
    let allowance = PI / 2.0 * 3.8;
    for angle in [FRAC_PI_2, -FRAC_PI_2] {
        // Outside 10, Inside 8 and Overall 12 are one step: 2 of wall.
        for (offset, measure) in [
            (10.0, JogMeasure::Outside),
            (8.0, JogMeasure::Inside),
            (12.0, JogMeasure::Overall),
        ] {
            let made = stepped(angle, offset, measure).expect("a step");
            assert!(close(made.wall, 2.0), "{made:?}");
            assert!(close(made.run, 8.0), "{made:?}");
            assert!(close(made.added, 2.0 * allowance + 2.0 - 8.0), "{made:?}");
        }
    }
    // At 45 degrees the bends rise 8 (1 - 1/√2); the wall goes on for the
    // rest: 10 √2 - 8 (√2 - 1) = 2 √2 + 8.
    for angle in [FRAC_PI_4, -FRAC_PI_4] {
        let made = stepped(angle, 10.0, JogMeasure::Outside).expect("a step");
        let wall = 2.0 * SQRT_2 + 8.0;
        assert!(close(made.wall, wall), "{made:?}");
        assert!(close(made.run, (8.0 + wall) / SQRT_2), "{made:?}");
        assert!(
            close(made.added, allowance + wall - (8.0 + wall) / SQRT_2),
            "{made:?}"
        );
    }
}

#[test]
fn the_least_offset_has_no_wall_and_one_below_it_is_refused_with_it() {
    for (measure, least) in [
        (JogMeasure::Outside, 8.0),
        (JogMeasure::Inside, 6.0),
        (JogMeasure::Overall, 10.0),
    ] {
        let made = stepped(FRAC_PI_2, least, measure).expect("the least step");
        assert_eq!(made.wall, 0.0);
        assert_eq!(stepped(FRAC_PI_2, least - 0.001, measure), Err(least));
    }
    // 8 (1 - 1/√2) = 2.34314..., told rounded up, and it fits.
    assert_eq!(stepped(FRAC_PI_4, 2.0, JogMeasure::Outside), Err(2.344));
    assert!(stepped(FRAC_PI_4, 2.344, JogMeasure::Outside).is_ok());
    assert_eq!(short(2.344), "2.344");
    assert_eq!(short(8.0), "8");
}

/// The line of the tests: across the chart's x axis at 0, the moving side
/// towards +x.
fn cut(stays: f64, moves: f64, by: f64) -> Cut {
    Cut {
        map: Isometry2::IDENTITY,
        stays,
        moves,
        shift: [by, 0.0],
    }
}

fn area(regions: &[MaterialRegion]) -> f64 {
    regions
        .iter()
        .flat_map(|r| &r.loops)
        .map(|l| crate::sheet::folded::develop::loop_area(l).expect("area"))
        .sum()
}

/// Every loop closes: each edge ends where the next starts.
fn assert_closed(regions: &[MaterialRegion]) {
    for l in regions.iter().flat_map(|r| &r.loops) {
        for (i, edge) in l.edges.iter().enumerate() {
            let next = &l.edges[(i + 1) % l.edges.len()];
            let (_, end) = edge.curve.ends().expect("ends");
            let (start, _) = next.curve.ends().expect("ends");
            assert!(g2::dist(end, start) < 1e-7, "{end:?} {start:?}");
        }
    }
}

fn opened(regions: &[MaterialRegion], cut: &Cut) -> Lengthened {
    let made = cut_open(regions, cut, FEATURE, ACROSS)
        .expect("cut")
        .expect("a place");
    assert_closed(&made.regions);
    made
}

/// The plate from (0, 0) to (40, 20) with `holes`, its curves numbered from
/// 1: bottom, right, top, left.
fn plate(holes: Vec<MaterialRegion>) -> Vec<MaterialRegion> {
    let mut region = rectangle(FeatureUid(2), 1, [0.0, 0.0], [40.0, 20.0]).expect("plate");
    for hole in holes {
        // A hole runs clockwise.
        for mut l in hole.loops {
            l.edges.reverse();
            for e in &mut l.edges {
                e.curve.range = e.curve.range.reversed();
            }
            region.loops.push(l);
        }
    }
    vec![region]
}

fn circle(center: [f64; 2], radius: f64) -> MaterialRegion {
    region(
        FeatureUid(2),
        11,
        vec![SegmentGeometry::Circle {
            center,
            radius,
            start: 0.0,
        }],
    )
    .expect("circle")
}

#[test]
fn a_plate_gets_longer_with_the_edges_it_had() {
    let plate = plate(Vec::new());
    let made = opened(&plate, &cut(10.0, 10.0, 3.0));
    assert!(close(area(&made.regions), 860.0));
    // The same four edges: those square to the line are longer.
    let pieces = |regions: &[MaterialRegion]| -> Vec<CurvePieceRef> {
        regions[0].loops[0]
            .edges
            .iter()
            .map(|e| e.piece.clone())
            .collect()
    };
    assert_eq!(pieces(&made.regions), pieces(&plate));
    let whole: Vec<_> = made.outcomes.iter().map(|o| o.whole).collect();
    assert_eq!(
        whole,
        [None, Some(Part::Moves), None, Some(Part::Stays)],
        "{:?}",
        made.outcomes
    );
}

#[test]
fn a_panel_cut_where_it_starts_gets_longer_with_the_edges_it_had() {
    // The wall's panel starts where the first bend ends, and at 90 degrees
    // the cut lies there: its sides are longer, as with a cut further on,
    // and no curve is new. The same where the blank gets shorter.
    let plate = plate(Vec::new());
    for (cut, expected) in [(cut(0.0, 0.0, 3.0), 860.0), (cut(0.0, 4.0, -2.0), 760.0)] {
        let made = opened(&plate, &cut);
        assert!(close(area(&made.regions), expected));
        let pieces = |regions: &[MaterialRegion]| -> Vec<CurvePieceRef> {
            regions[0].loops[0]
                .edges
                .iter()
                .map(|e| e.piece.clone())
                .collect()
        };
        assert_eq!(pieces(&made.regions), pieces(&plate));
        let whole: Vec<_> = made.outcomes.iter().map(|o| o.whole).collect();
        assert_eq!(whole, [None, Some(Part::Moves), None, Some(Part::Stays)]);
    }
}

#[test]
fn a_corner_on_the_cut_whose_sides_both_move_goes_along() {
    // A notch from the right whose tip lies on the cut at (10, 10): its lower
    // side is square to the line, its upper one oblique, both past the cut.
    let notched = vec![
        polygon(
            FeatureUid(2),
            1,
            &[
                [0.0, 0.0],
                [40.0, 0.0],
                [40.0, 10.0],
                [10.0, 10.0],
                [40.0, 15.0],
                [40.0, 20.0],
                [0.0, 20.0],
            ],
        )
        .expect("notched"),
    ];
    let before = area(&notched);
    let made = opened(&notched, &cut(10.0, 10.0, 3.0));
    assert!(close(area(&made.regions), before + 3.0 * 20.0));
    assert_eq!(made.regions[0].loops[0].edges.len(), 7);
}

#[test]
fn a_hole_across_the_cut_becomes_a_slot() {
    let made = opened(
        &plate(vec![circle([12.0, 10.0], 4.0)]),
        &cut(10.0, 10.0, 3.0),
    );
    // 3 longer all the way: the chord of the hole at the cut stays open.
    let chord = 2.0 * (16.0_f64 - 4.0).sqrt();
    let expected = 40.0 * 20.0 - PI * 16.0 + 3.0 * (20.0 - chord);
    assert!((area(&made.regions) - expected).abs() < 1e-6);
    let hole = &made.regions[0].loops[1];
    assert_eq!(hole.edges.len(), 4, "{hole:?}");
    // The arc on the moved part keeps the hole's piece, the one on the
    // fixed side gets the next; the straight stretches are numbered along
    // the line.
    let of = |piece: u32| {
        hole.edges
            .iter()
            .find(|e| e.piece.piece == piece && matches!(e.piece.curve, SheetCurveId::Generated { feature, .. } if feature == FeatureUid(2)))
            .expect("an arc")
    };
    let middle = |e: &MaterialEdge| {
        let r = e.curve.range;
        e.curve.point((r.first + r.last) / 2.0).expect("a point")
    };
    assert!(middle(of(0))[0] > 13.0 && middle(of(1))[0] < 10.0);
    for (slot, at) in [
        (ACROSS, 10.0 - chord / 2.0),
        (ACROSS + 1, 10.0 + chord / 2.0),
    ] {
        let straight = hole
            .edges
            .iter()
            .find(|e| e.piece == generated(FEATURE, slot))
            .expect("a straight stretch");
        let (a, b) = line(straight).expect("a line");
        assert!((a[1] - at).abs() < 1e-6 && (b[1] - at).abs() < 1e-6);
        assert!(close((a[0] - b[0]).abs(), 3.0));
    }
}

#[test]
fn an_oblique_edge_goes_straight_across_the_gap() {
    // The top runs from (40, 10) to (0, 20): at x = 20 it is 15 high.
    let wedge = vec![
        polygon(
            FeatureUid(2),
            1,
            &[[0.0, 0.0], [40.0, 0.0], [40.0, 10.0], [0.0, 20.0]],
        )
        .expect("wedge"),
    ];
    let made = opened(&wedge, &cut(20.0, 20.0, 4.0));
    assert!(close(area(&made.regions), 600.0 + 4.0 * 15.0));
    let edges = &made.regions[0].loops[0].edges;
    assert_eq!(edges.len(), 6);
    let (a, b) = line(
        edges
            .iter()
            .find(|e| e.piece == generated(FEATURE, ACROSS))
            .expect("the gap"),
    )
    .expect("a line");
    assert!(close(a[1], 15.0) && close(b[1], 15.0), "{a:?} {b:?}");
}

#[test]
fn a_blank_gets_shorter_where_nothing_ends_in_what_goes() {
    // 2 of the 4 between x = 10 and 14 are closed again.
    let made = opened(&plate(Vec::new()), &cut(10.0, 14.0, -2.0));
    assert!(close(area(&made.regions), 760.0));
    assert_eq!(made.regions[0].loops[0].edges.len(), 4);
    // A hole that lies in it, or ends in it, does not go.
    for hole in [circle([12.0, 10.0], 1.0), circle([15.0, 10.0], 2.0)] {
        let found = cut_open(&plate(vec![hole]), &cut(10.0, 14.0, -2.0), FEATURE, ACROSS);
        assert!(matches!(found, Ok(None)), "{found:?}");
    }
    // One right across it does.
    let made = opened(
        &plate(vec![circle([12.0, 10.0], 5.0)]),
        &cut(10.0, 14.0, -2.0),
    );
    assert_eq!(made.regions[0].loops[1].edges.len(), 4);
}

#[test]
fn the_cut_lies_in_the_step_past_its_first_bend() {
    let longer = Step {
        wall: 2.0,
        run: 8.0,
        added: 6.0,
    };
    // The middle of the step is at 3; the first bend ends at 5.
    let made = cuts(Isometry2::IDENTITY, -1.0, 5.0, &longer);
    assert_eq!(made.len(), 1);
    assert_eq!((made[0].stays, made[0].moves), (5.0, 5.0));
    assert_eq!(made[0].shift, [6.0, 0.0]);
    let shorter = Step {
        added: -1.0,
        ..longer
    };
    for cut in cuts(Isometry2::IDENTITY, 0.0, 3.0, &shorter) {
        assert!(cut.stays >= 3.0 && cut.moves <= 8.0 + 1e-9, "{cut:?}");
        assert!(close(cut.moves - cut.stays, 2.0));
    }
}

#[test]
fn an_edges_records_follow_it_and_its_pieces() {
    let domain = SheetDomainRef::Panel(PanelId {
        feature: FEATURE,
        slot: 0,
    });
    let plate = plate(vec![circle([12.0, 10.0], 4.0)]);
    let alias = generated(FeatureUid(5), 13);
    let record = |edge: &MaterialEdge| CurveLineage {
        boundary: BoundaryPieceRef {
            domain,
            piece: edge.piece.clone(),
        },
        curve_generation: CurveLineage::generation(&edge.curve),
        aliases: vec![alias.clone()],
        sources: Vec::new(),
    };
    // The right side goes along whole, the hole is divided.
    let (side, hole) = (&plate[0].loops[0].edges[1], &plate[0].loops[1].edges[0]);
    let mut lineage = vec![record(side), record(hole)];
    let made = opened(&plate, &cut(10.0, 10.0, 3.0));
    follow_lineage(&mut lineage, domain, &made.outcomes);
    let edges = || made.regions[0].loops.iter().flat_map(|l| &l.edges);
    let known = |edge: &MaterialEdge| {
        lineage
            .iter()
            .any(|r| r.applies_to(domain, edge) && r.aliases.contains(&alias))
    };
    assert_eq!(edges().filter(|e| known(e)).count(), 3);
    // None is left of the edges as they were.
    assert!(!lineage.iter().any(|r| r.applies_to(domain, hole)));
}

#[test]
fn a_circle_cut_open_is_two_arcs_of_one_turn() {
    let hole = plate(vec![circle([12.0, 10.0], 4.0)])[0].loops[1].edges[0].clone();
    let (found, gone) = pieces(&hole, &cut(10.0, 10.0, 3.0)).expect("pieces");
    assert!(!gone);
    let turned: f64 = found
        .iter()
        .map(|p| (p.edge.curve.range.last - p.edge.curve.range.first).abs())
        .sum();
    assert_eq!(found.len(), 2);
    assert!(close(turned, TAU), "{turned}");
}

#[test]
fn the_offset_is_drawn_from_the_side_it_is_measured_from() {
    // Front at z = 0, back at z = 2; the line along y, the moving side +x.
    let frame = PortFrame {
        origin: [0.0, 0.0, 0.0],
        m: [1.0, 0.0, 0.0],
        e: [0.0, 1.0, 0.0],
        n: [0.0, 0.0, 1.0],
        to_operation: Isometry2::IDENTITY,
        width: 20.0,
    };
    let sizes = |angle: f64, measure: JogMeasure| {
        let [first, second] = bends(angle, 0.4);
        let found = step(&first, &second, 12.0, measure);
        jog_sizes(&frame, &first, -5.0, &found, measure)
    };
    // Towards the back: from the back surface, over all from the front one.
    let arrow = sizes(FRAC_PI_2, JogMeasure::Outside)
        .offset
        .expect("offset");
    assert_eq!(
        (arrow.origin, arrow.direction),
        ([3.0, 0.0, 2.0], [0.0, 0.0, 1.0])
    );
    let arrow = sizes(FRAC_PI_2, JogMeasure::Overall)
        .offset
        .expect("offset");
    assert_eq!(arrow.origin, [3.0, 0.0, 0.0]);
    // Towards the front.
    let up = sizes(-FRAC_PI_2, JogMeasure::Inside);
    let arrow = up.offset.expect("offset");
    assert_eq!((arrow.origin[2], arrow.direction[2]), (0.0, -1.0));
    let arrow = sizes(-FRAC_PI_2, JogMeasure::Overall)
        .offset
        .expect("offset");
    assert_eq!(arrow.origin[2], 2.0);
    // The angle turns from the fixed face, about the line as a flange's.
    let ring = up.angle.expect("angle");
    assert_eq!(ring.origin, [-5.0, 10.0, -3.0]);
    assert_eq!(
        (ring.axis, ring.reference),
        ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0])
    );
    // Too small: the least one, and no arrow.
    let [first, second] = bends(FRAC_PI_2, 0.4);
    let found = step(&first, &second, 5.0, JogMeasure::Outside);
    let small = jog_sizes(&frame, &first, -5.0, &found, JogMeasure::Outside);
    assert_eq!((small.offset, small.least_offset), (None, Some(8.0)));
}
