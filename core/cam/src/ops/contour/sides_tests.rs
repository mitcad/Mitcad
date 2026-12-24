// SPDX-License-Identifier: MIT
//! A side for each outline (mitcad#3018, GitHub mitcad/Mitcad#1030): one
//! Contour cuts some closed outlines outside and others inside, each
//! offset to its own side, its leads and entries kept in its own waste;
//! without per-outline sides it cuts as before. Two open edges cut each
//! on its own side (mitcad#3045).

use super::*;
use crate::toolpath::Move;

fn op(contours: Vec<Contour>, side: Side) -> ContourOp {
    ContourOp {
        contours,
        side,
        direction: Direction::Climb,
        depths: Depths {
            top: 0.0,
            bottom: -6.0,
            step_down: 3.0,
        },
        heights: Heights {
            clearance: 10.0,
            retract: 2.0,
            feed: None,
        },
        stock_to_leave: 0.0,
        cutting: Cutting {
            spindle_rpm: 18000.0,
            feed: 1000.0,
            plunge_feed: 300.0,
            ramp_feed: None,
        },
        entry: Entry::Plunge,
        tabs: None,
        ramp: None,
        lead: None,
        extension: 0.0,
        sides: Vec::new(),
        finishing: None,
        finish_feed: None,
        repeat_finishing: false,
        finishing_overlap: 0.0,
        finishing_stepdowns: None,
        finish_at_final_depth: false,
        order_by_depth: false,
        lead_out: None,
        entry_points: Vec::new(),
    }
}

/// A block's exterior with a bore in it.
fn block_with_bore() -> Vec<Contour> {
    vec![
        Contour::rectangle([0.0, 0.0], [60.0, 40.0]),
        Contour::circle([30.0, 20.0], 8.0),
    ]
}

/// Points along every move below the top, lines and arcs sampled finely.
fn cut_points(p: &Toolpath) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    let mut at = [0.0, 0.0, 100.0];
    for m in &p.moves {
        match m {
            Move::Rapid { .. } => {}
            Move::Arc { .. } => out.extend(
                crate::toolpath::move_points(at, m, 1e-7)
                    .into_iter()
                    .filter(|q| q[2] < 0.0)
                    .map(|q| [q[0], q[1]]),
            ),
            Move::Line { to, .. } => {
                let n = ((to[0] - at[0]).hypot(to[1] - at[1]) / 0.05)
                    .ceil()
                    .max(1.0) as usize;
                for k in 0..=n {
                    let t = k as f64 / n as f64;
                    let z = at[2] + (to[2] - at[2]) * t;
                    if z < 0.0 {
                        out.push([at[0] + (to[0] - at[0]) * t, at[1] + (to[1] - at[1]) * t]);
                    }
                }
            }
        }
        at = m.to();
    }
    out
}

/// The x and y extent of a loop.
fn extent(c: &Contour) -> ([f64; 2], [f64; 2]) {
    c.bounds().expect("a loop with points")
}

#[test]
fn a_flipped_bore_is_cut_inside_beside_an_exterior_cut_outside() {
    let tool = Tool::flat_end_mill(1, 6.0);
    let mut o = op(block_with_bore(), Side::Outside);
    o.sides = vec![Side::Outside, Side::Inside];
    let loops = contour_loops(&o, &tool).unwrap();
    assert_eq!(loops.len(), 2, "{loops:?}");
    let mut by_size: Vec<&Contour> = loops.iter().collect();
    by_size.sort_by(|a, b| a.area().abs().total_cmp(&b.area().abs()));
    // The bore shrunk by the radius, counter-clockwise (climb inside).
    let (lo, hi) = extent(by_size[0]);
    assert!(
        (lo[0] - 25.0).abs() < 1e-6 && (hi[0] - 35.0).abs() < 1e-6,
        "{lo:?} {hi:?}"
    );
    assert!(by_size[0].is_ccw());
    // The exterior grown by it, clockwise (climb outside).
    let (lo, hi) = extent(by_size[1]);
    assert!(
        (lo[0] + 3.0).abs() < 1e-6 && (hi[0] - 63.0).abs() < 1e-6,
        "{lo:?} {hi:?}"
    );
    assert!(!by_size[1].is_ccw());

    // The whole toolpath with leads and a helix: every point of the cut
    // keeps the radius from the outlines and stays in the waste (outside
    // the block or in the bore).
    o.lead = Some(Lead {
        radius: 2.0,
        length: 1.0,
        kind: LeadKind::Arc,
    });
    o.entry = Entry::Helix {
        radius: 1.0,
        angle: 3.0,
    };
    let p = contour(&o, &tool).unwrap();
    let pts = cut_points(&p);
    assert!(!pts.is_empty());
    let (block, bore) = (&o.contours[0], &o.contours[1]);
    for q in pts {
        let d = path::distance_to(&o.contours, q);
        assert!(
            d >= 3.0 - 1e-6,
            "the tool comes {d} from an outline at {q:?}"
        );
        assert!(
            !block.contains(q) || bore.contains(q),
            "the tool cuts into the part at {q:?}"
        );
    }
    // Cut in the bore and round the block.
    let (min, max) = p.bounds().unwrap();
    assert!(min[0] < -2.9 && max[0] > 62.9);
}

#[test]
fn a_flipped_outline_of_an_inside_contour_is_cut_outside() {
    let tool = Tool::flat_end_mill(1, 6.0);
    let a = Contour::rectangle([0.0, 0.0], [20.0, 20.0]);
    let b = Contour::rectangle([40.0, 0.0], [60.0, 20.0]);
    let mut o = op(vec![a, b], Side::Inside);
    o.sides = vec![Side::Inside, Side::Outside];
    let mut extents: Vec<_> = contour_loops(&o, &tool)
        .unwrap()
        .iter()
        .map(extent)
        .collect();
    extents.sort_by(|p, q| p.0[0].total_cmp(&q.0[0]));
    assert_eq!(extents.len(), 2);
    // The first shrunk by the radius, the second grown by it.
    assert!((extents[0].0[0] - 3.0).abs() < 1e-6 && (extents[0].1[0] - 17.0).abs() < 1e-6);
    assert!((extents[1].0[0] - 37.0).abs() < 1e-6 && (extents[1].1[0] - 63.0).abs() < 1e-6);
    assert_eq!(o.side_of(0), Side::Inside);
    assert_eq!(o.side_of(1), Side::Outside);
}

#[test]
fn outlines_cut_outside_still_grow_together_beside_a_flipped_one() {
    // Two blocks 4 mm apart (less than the 6 mm tool) and a bore in the
    // first: the blocks' loops merge into one, as without the bore.
    let tool = Tool::flat_end_mill(1, 6.0);
    let a = Contour::rectangle([0.0, 0.0], [20.0, 20.0]);
    let b = Contour::rectangle([24.0, 0.0], [44.0, 20.0]);
    let bore = Contour::circle([10.0, 10.0], 6.0);
    let alone = contour_loops(&op(vec![a.clone(), b.clone()], Side::Outside), &tool).unwrap();
    assert_eq!(alone.len(), 1);
    let mut o = op(vec![a, b, bore], Side::Outside);
    o.sides = vec![Side::Outside, Side::Outside, Side::Inside];
    let loops = contour_loops(&o, &tool).unwrap();
    assert_eq!(loops.len(), 2, "{loops:?}");
    assert!(
        loops
            .iter()
            .any(|l| (l.area().abs() - alone[0].area().abs()).abs() < 1e-6),
        "{loops:?}"
    );
}

#[test]
fn sides_all_as_the_operations_cut_as_without_them() {
    let tool = Tool::flat_end_mill(1, 6.0);
    for side in [Side::Outside, Side::Inside] {
        let plain = op(block_with_bore()[..1].to_vec(), side);
        let mut same = plain.clone();
        same.sides = vec![side];
        assert_eq!(
            contour(&plain, &tool).unwrap(),
            contour(&same, &tool).unwrap()
        );
    }
    // Without sides nothing is written for them.
    let text = serde_json::to_string(&op(block_with_bore(), Side::Outside)).unwrap();
    assert!(!text.contains("sides"), "{text}");
}

#[test]
fn sides_that_do_not_match_the_outlines_are_refused() {
    let tool = Tool::flat_end_mill(1, 6.0);
    let mut o = op(block_with_bore(), Side::Outside);
    o.sides = vec![Side::Inside];
    let e = contour_loops(&o, &tool).unwrap_err();
    assert!(e.message.contains("a side for each"), "{}", e.message);
    o.sides = vec![Side::Outside, Side::On];
    let e = contour_loops(&o, &tool).unwrap_err();
    assert!(e.message.contains("outside or inside"), "{}", e.message);
    // On the line the sides do not count: every outline on its line.
    o.side = Side::On;
    o.sides = vec![Side::Inside, Side::Inside];
    assert_eq!(o.side_of(1), Side::On);
    assert_eq!(contour_loops(&o, &tool).unwrap(), o.contours);
}

/// Two open edges of a 40 x 30 block, each with the part on its left: its
/// lower side (0, 0) to (40, 0) and its upper side (40, 30) to (0, 30).
fn two_edges() -> Vec<Contour> {
    use crate::geom::Vertex;
    vec![
        Contour::open(vec![Vertex::line(0.0, 0.0), Vertex::line(40.0, 0.0)]),
        Contour::open(vec![Vertex::line(40.0, 30.0), Vertex::line(0.0, 30.0)]),
    ]
}

/// The level cuts below the top longer than 1 mm: (from, to).
fn level_cuts(p: &Toolpath) -> Vec<([f64; 3], [f64; 3])> {
    let mut out = Vec::new();
    let mut at = [0.0, 0.0, 100.0];
    for m in &p.moves {
        if let Move::Line { to, .. } = m
            && (to[2] - at[2]).abs() < 1e-9
            && to[2] < 0.0
            && (to[0] - at[0]).hypot(to[1] - at[1]) > 1.0
        {
            out.push((at, *to));
        }
        at = m.to();
    }
    out
}

#[test]
fn two_open_edges_are_cut_each_on_its_own_side() {
    // mitcad#3045: an Outside Contour of both edges with the upper one
    // flipped, with leads: the lower edge cut 3 mm away from the block,
    // the upper one 3 mm into it, each as it is cut alone on its side.
    let tool = Tool::flat_end_mill(1, 6.0);
    let lead = Some(Lead {
        radius: 2.0,
        length: 0.0,
        kind: LeadKind::Arc,
    });
    let alone = |k: usize, side: Side| {
        let mut one = op(vec![two_edges()[k].clone()], side);
        one.lead = lead;
        contour_loops(&one, &tool).unwrap()
    };
    for (sides, lower, upper) in [
        ([Side::Outside, Side::Inside], -3.0, 27.0),
        ([Side::Inside, Side::Outside], 3.0, 33.0),
    ] {
        let mut o = op(two_edges(), Side::Outside);
        o.sides = sides.to_vec();
        o.lead = lead;
        let mut wanted = alone(0, sides[0]);
        wanted.extend(alone(1, sides[1]));
        assert_eq!(contour_loops(&o, &tool).unwrap(), wanted, "{sides:?}");
        let p = contour(&o, &tool).unwrap();
        // At each depth one level cut along each edge, at its own offset,
        // right to left along the lower edge outside (the block on the
        // tool's right) and inside the upper one, left to right inside the
        // lower one and outside the upper one: climb on both sides.
        let cuts = level_cuts(&p);
        for z in [-3.0, -6.0] {
            for (y, leftward) in [
                (lower, sides[0] == Side::Outside),
                (upper, sides[1] == Side::Inside),
            ] {
                let found: Vec<_> = cuts
                    .iter()
                    .filter(|(a, b)| (a[1] - y).abs() < 1e-6 && (b[1] - y).abs() < 1e-6)
                    .filter(|(_, b)| (b[2] - z).abs() < 1e-9)
                    .collect();
                assert_eq!(found.len(), 1, "{sides:?} y {y} z {z}: {cuts:?}");
                let (a, b) = found[0];
                assert_eq!(b[0] < a[0], leftward, "{sides:?} {a:?} -> {b:?}");
                assert!((a[0] - b[0]).abs() > 40.0 - 1e-6, "{a:?} -> {b:?}");
            }
        }
        assert!(
            cuts.iter()
                .all(|(a, _)| (a[1] - lower).abs() < 1e-6 || (a[1] - upper).abs() < 1e-6),
            "{sides:?}: {cuts:?}"
        );
        // The leads stay in each edge's own cut side: below the lower edge
        // when it is cut outside, above it inside; below the upper edge
        // inside, above it outside.
        for q in cut_points(&p) {
            let near_lower = q[1] < 15.0;
            let ok = match (near_lower, sides[0], sides[1]) {
                (true, Side::Outside, _) => q[1] <= -3.0 + 1e-6,
                (true, _, _) => q[1] >= 3.0 - 1e-6,
                (false, _, Side::Inside) => q[1] <= 27.0 + 1e-6,
                (false, _, _) => q[1] >= 33.0 - 1e-6,
            };
            assert!(ok, "{sides:?}: {q:?}");
        }
    }
}
