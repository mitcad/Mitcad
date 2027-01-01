// SPDX-License-Identifier: MIT
//! Slot Feedrate (mitcad#8014): the reporter's slot, pocket and light cut,
//! the cuts in air, and what keeps its own feed.

use serde_json::{Value, json};

use super::*;
use crate::geom::{Contour, Region, Vertex};
use crate::ops::pocket_outside::far_box;
use crate::ops::{ContourOp, PocketOp, contour, pocket};
use crate::stock::Grid;
use crate::toolpath::{dist3, move_length};

const FEED: f64 = 1000.0;
const SLOT: f64 = 400.0;
const MODES: [&str; 2] = ["slots_only", "by_engagement"];

fn tool() -> Tool {
    Tool::flat_end_mill(1, 6.0)
}

/// What both operations have: down to -4 in two depths.
fn job(more: Value) -> Value {
    let mut job = json!({
        "depths": {"top": 0.0, "bottom": -4.0, "step_down": 2.0},
        "heights": {"clearance": 10.0, "retract": 2.0},
        "cutting": {"spindle_rpm": 18000.0, "feed": FEED, "plunge_feed": 300.0},
    });
    for (key, value) in more.as_object().unwrap() {
        job[key] = value.clone();
    }
    job
}

fn slot_in(mode: &str, lo: [f64; 2], hi: [f64; 2]) -> Value {
    json!({"feed": SLOT, "mode": mode, "stock": [[lo[0], lo[1], -10.0], [hi[0], hi[1], 0.0]]})
}

fn contoured(more: Value) -> Toolpath {
    let op: ContourOp = serde_json::from_value(job(more)).unwrap();
    contour(&op, &tool()).unwrap()
}

fn pocketed(more: Value) -> Toolpath {
    let op: PocketOp = serde_json::from_value(job(more)).unwrap();
    pocket(&op, &tool()).unwrap()
}

/// The cuts that go across: from, to and the feed.
fn across(p: &Toolpath) -> Vec<(P3, P3, f64)> {
    let mut at: Option<P3> = None;
    let mut out = Vec::new();
    for m in &p.moves {
        let from = at.replace(m.to());
        if let (Some(from), Move::Line { to, feed } | Move::Arc { to, feed, .. }) = (from, *m)
            && move_length(from, m) > (to[2] - from[2]).abs() + 1e-9
        {
            out.push((from, to, feed));
        }
    }
    out
}

/// The feed at which a straight cut goes through `p`, the first that does.
fn feed_at(p: &Toolpath, q: P3) -> f64 {
    across(p)
        .into_iter()
        .find(|(a, b, _)| dist3(*a, q) + dist3(q, *b) < dist3(*a, *b) + 1e-9)
        .unwrap_or_else(|| panic!("no cut through {q:?}"))
        .2
}

/// `slow` goes the way of `whole`, its moves only split, each feed no higher.
fn same_way(whole: &Toolpath, slow: &Toolpath) {
    assert!((whole.cut_length() - slow.cut_length()).abs() < 1e-6);
    let mut parts = slow.moves.iter();
    for m in &whole.moves {
        loop {
            let part = parts.next().expect("a move is missing");
            match (m, part) {
                (Move::Rapid { .. }, Move::Rapid { .. }) => {}
                (Move::Line { feed, .. }, Move::Line { feed: f, .. }) => assert!(f <= feed),
                (
                    Move::Arc {
                        center, ccw, feed, ..
                    },
                    Move::Arc {
                        center: c,
                        ccw: w,
                        feed: f,
                        ..
                    },
                ) => assert!(center == c && ccw == w && f <= feed),
                _ => panic!("{m:?} became {part:?}"),
            }
            if part.to() == m.to() {
                break;
            }
        }
    }
    assert!(parts.next().is_none());
}

#[test]
fn a_slot_as_wide_as_the_tool_is_cut_at_the_slot_feed_at_every_depth() {
    let line = Contour::open(vec![Vertex::line(10.0, 20.0), Vertex::line(90.0, 20.0)]);
    // An arc keeps its circle.
    let ring = Contour::circle([50.0, 60.0], 15.0);
    let op = json!({"contours": [line, ring], "side": "on"});
    let whole = contoured(op.clone());
    for mode in MODES {
        let mut op = op.clone();
        op["slot_feed"] = slot_in(mode, [0.0, 0.0], [100.0, 100.0]);
        let slow = contoured(op.clone());
        same_way(&whole, &slow);
        let line: Vec<_> = across(&slow)
            .into_iter()
            .filter(|(a, ..)| a[1] == 20.0)
            .collect();
        assert_eq!(line.len(), 2, "{mode}: {line:?}");
        assert!(line.iter().all(|c| c.2 == SLOT), "{mode}: {line:?}");
        // The ring too, until it comes round to where it began.
        for z in [-2.0, -4.0] {
            let mut round = 0.0;
            let mut at = [0.0; 3];
            for m in &slow.moves {
                if let Move::Arc { to, feed, .. } = m
                    && to[2] == z
                    && *feed == SLOT
                {
                    round += move_length(at, m);
                }
                at = m.to();
            }
            let all = TAU * 15.0;
            assert!(round > all - 7.0 && round < all - 1.0, "{mode}: {round}");
        }
        assert!(slow.duration(5000.0) > whole.duration(5000.0) * 1.5);
        // Never above the cutting feed.
        op["slot_feed"]["feed"] = json!(2.0 * FEED);
        assert_eq!(contoured(op.clone()), whole);
        for bad in [0.0, -1.0] {
            op["slot_feed"]["feed"] = json!(bad);
            let op: ContourOp = serde_json::from_value(job(op.clone())).unwrap();
            assert!(contour(&op, &tool()).is_err());
        }
    }
}

#[test]
fn a_rectangular_pocket_is_slowed_in_its_first_cut_and_its_corners() {
    let region = Region::new(Contour::rectangle([0.0, 0.0], [60.0, 40.0]), vec![]);
    let op = json!({"region": region, "stepover": 2.4});
    let whole = pocketed(op.clone());
    let slow = MODES.map(|mode| {
        let mut op = op.clone();
        op["slot_feed"] = slot_in(mode, [-20.0, -20.0], [80.0, 60.0]);
        pocketed(op)
    });
    for (mode, slow) in MODES.iter().zip(&slow) {
        same_way(&whole, slow);
        for z in [-2.0, -4.0] {
            // Buried from its first move on.
            let first = across(slow).into_iter().find(|c| c.0[2] == z).unwrap();
            assert_eq!(first.2, SLOT, "{mode}");
            // Later loops' straights, 3 to 15 off the wall.
            for k in 0..6 {
                let d = 3.0 + 2.4 * f64::from(k);
                for q in [
                    [30.0, d, z],
                    [30.0, 40.0 - d, z],
                    [d, 20.0, z],
                    [60.0 - d, 20.0, z],
                ] {
                    assert_eq!(feed_at(slow, q), FEED, "{mode}: {q:?}");
                }
            }
        }
    }
    // Between the two feeds only by engagement: into the corners of the
    // loop at the wall, seen on its last stretch before each.
    let between = |p: &Toolpath| {
        across(p)
            .iter()
            .filter(|(a, b, f)| {
                let wall = |p: &P3| (p[1] - 3.0).abs() < 1e-6 || (p[1] - 37.0).abs() < 1e-6;
                *f > SLOT && *f < FEED && wall(a) && wall(b)
            })
            .count()
    };
    assert_eq!(between(&slow[0]), 0);
    assert!(between(&slow[1]) >= 8, "{}", between(&slow[1]));
}

#[test]
fn a_light_cut_and_air_keep_the_cutting_feed() {
    for mode in MODES {
        // A block 2 mm over its part on every side.
        let slow = contoured(json!({
            "contours": [Contour::rectangle([0.0, 0.0], [60.0, 30.0])], "side": "outside",
            "slot_feed": slot_in(mode, [-2.0, -2.0], [62.0, 32.0]),
        }));
        assert!(across(&slow).iter().all(|c| c.2 == FEED), "{mode}");
        // A line from the air into the stock, and one across the slot it
        // cut: slow from its first cut, whole again over the slot (looked
        // at beside the first line, where only the second one goes, upwards:
        // the whole leading half is in the slot from y 17 to 20).
        let line = Contour::open(vec![Vertex::line(-20.0, 20.0), Vertex::line(50.0, 20.0)]);
        let over = Contour::open(vec![Vertex::line(30.0, 90.0), Vertex::line(30.0, 5.0)]);
        let slow = contoured(json!({
            "contours": [line, over], "side": "on",
            "slot_feed": slot_in(mode, [0.0, 0.0], [100.0, 100.0]),
        }));
        assert_eq!(feed_at(&slow, [-10.0, 20.0, -2.0]), FEED, "{mode}");
        assert_eq!(feed_at(&slow, [20.0, 20.0, -2.0]), SLOT, "{mode}");
        assert_eq!(feed_at(&slow, [30.0, 80.0, -2.0]), SLOT, "{mode}");
        assert_eq!(feed_at(&slow, [30.0, 18.0, -2.0]), FEED, "{mode}");
        assert_eq!(feed_at(&slow, [30.0, 10.0, -2.0]), SLOT, "{mode}");
        // Round a boss from outside the stock in (Stock Contours): nothing
        // out in the air is slowed.
        let [lo, hi] = far_box([[0.0, 0.0], [60.0, 40.0]], 3.0);
        let region = Region::new(
            Contour::rectangle(lo, hi),
            vec![Contour::rectangle([20.0, 15.0], [40.0, 25.0])],
        );
        let slow = pocketed(json!({
            "region": region, "stepover": 2.4, "stock_contours": [[0.0, 0.0], [60.0, 40.0]],
            "slot_feed": slot_in(mode, [0.0, 0.0], [60.0, 40.0]),
        }));
        let out = |p: &P3| p[0] <= -3.0 || p[0] >= 63.0 || p[1] <= -3.0 || p[1] >= 43.0;
        let cuts = across(&slow);
        assert!(cuts.iter().any(|(a, b, _)| out(a) && out(b)));
        for (a, b, f) in cuts {
            if out(&a) && out(&b) && (a[0] == b[0] || a[1] == b[1]) {
                assert_eq!(f, FEED, "{mode}: {a:?} {b:?}");
            }
        }
    }
}

#[test]
fn a_stock_with_a_hole_has_nothing_to_cut_in_it() {
    // A hole of 40 mm through a plate: a line across it.
    let grid = Grid::covering([0.0, 0.0], [100.0, 100.0], 0.5);
    let mut plate = HeightMap::flat(grid, -10.0, 0.0);
    for j in 0..grid.ny {
        for i in 0..grid.nx {
            if (grid.x(i) - 50.0).hypot(grid.y(j) - 50.0) < 20.0 {
                plate.z[grid.index(i, j)] = -10.0;
            }
        }
    }
    let line = Contour::open(vec![Vertex::line(10.0, 50.0), Vertex::line(90.0, 50.0)]);
    let mut op: ContourOp = serde_json::from_value(job(json!({
        "contours": [line], "side": "on",
        "slot_feed": slot_in("slots_only", [0.0, 0.0], [100.0, 100.0]),
    })))
    .unwrap();
    op.slot_feed.as_mut().unwrap().shape = Some(Arc::new(plate));
    let slow = contour(&op, &tool()).unwrap();
    assert_eq!(feed_at(&slow, [20.0, 50.0, -4.0]), SLOT);
    assert_eq!(feed_at(&slow, [50.0, 50.0, -4.0]), FEED);
    assert_eq!(feed_at(&slow, [80.0, 50.0, -4.0]), SLOT);
}

#[test]
fn entries_ramps_and_an_explicit_finish_keep_their_feeds() {
    // A slot pocket hardly wider than the tool, its wall the only loop: an
    // ordinary cut, but with a Finish Feedrate a finish, though it is the
    // cutting feed.
    let region = Region::new(Contour::rectangle([0.0, 0.0], [50.0, 6.5]), vec![]);
    let mut op = json!({
        "region": region, "entry": {"kind": "ramp", "angle": 5.0},
        "cutting": {"spindle_rpm": 18000.0, "feed": FEED, "plunge_feed": 300.0, "ramp_feed": FEED},
        "slot_feed": slot_in("by_engagement", [-20.0, -20.0], [80.0, 60.0]),
    });
    let slow = pocketed(op.clone());
    let level = |c: &(P3, P3, f64)| c.0[2] == c.1[2];
    let cuts = across(&slow);
    assert!(cuts.iter().any(|c| level(c) && c.2 == SLOT));
    assert!(cuts.iter().filter(|c| !level(c)).count() > 1);
    assert!(cuts.iter().filter(|c| !level(c)).all(|c| c.2 == FEED));
    op["finish_feed"] = json!(FEED);
    assert!(across(&pocketed(op)).iter().all(|c| c.2 == FEED));
    // A ramp down the contour: its laps at their feed, the lap at the
    // bottom an ordinary cut.
    let slow = contoured(json!({
        "contours": [Contour::rectangle([0.0, 0.0], [60.0, 30.0])], "side": "on",
        "ramp": {"angle": 2.0, "feed": 700.0},
        "slot_feed": slot_in("slots_only", [-20.0, -20.0], [80.0, 60.0]),
    }));
    let cuts = across(&slow);
    assert!(cuts.iter().filter(|c| !level(c)).all(|c| c.2 == 700.0));
    assert!(
        cuts.iter()
            .any(|c| level(c) && c.0[2] == -4.0 && c.2 == SLOT)
    );
}
