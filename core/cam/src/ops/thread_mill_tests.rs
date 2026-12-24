// SPDX-License-Identifier: MIT
//! Thread Milling: the way it winds for both hands, both cutters and both
//! directions, the tip on the thread's helix all along, one row and
//! several, the passes, several starts, and what it refuses.

use std::f64::consts::TAU;

use super::*;
use crate::toolpath::{Move, move_points};

type P3 = [f64; 3];

fn mill(diameter: f64) -> Tool {
    Tool {
        flute_length: 12.0,
        length: 40.0,
        ..Tool::flat_end_mill(7, diameter)
    }
}

/// M10x1.5 in a hole, 15 deep, the depth a full-profile mill cuts.
fn m10() -> ThreadMillOp {
    ThreadMillOp {
        places: vec![ThreadPlace {
            center: [20.0, 30.0],
            top: 0.0,
            bottom: -15.0,
        }],
        inside: true,
        crest: 8.376,
        depth: 0.812,
        pitch: 1.5,
        starts: 1,
        left_hand: false,
        passes: 1,
        schedule: ThreadSchedule::ConstantArea,
        spring_passes: 0,
        allowance: 0.0,
        heights: Heights {
            clearance: 10.0,
            retract: 2.0,
            feed: None,
        },
        cutting: Cutting {
            spindle_rpm: 5000.0,
            feed: 600.0,
            plunge_feed: 200.0,
            ramp_feed: None,
        },
        direction: Direction::Climb,
        teeth: None,
        left_cut: false,
    }
}

/// The cutting points of the path, each arc in steps, with where each move
/// began.
fn points(path: &Toolpath) -> Vec<P3> {
    let mut at: Option<P3> = None;
    let mut out = Vec::new();
    for m in &path.moves {
        if let (Some(from), Move::Arc { .. }) = (at, m) {
            out.push(from);
            out.extend(move_points(from, m, 0.001));
        }
        at = Some(m.to());
    }
    out
}

/// The whole turns: direction, z before and after.
fn turns(path: &Toolpath) -> Vec<(bool, f64, f64)> {
    let mut at = [0.0; 3];
    let mut out = Vec::new();
    for m in &path.moves {
        if let Move::Arc { to, ccw, .. } = m
            && (to[0] - at[0]).hypot(to[1] - at[1]) < 1e-9
        {
            out.push((*ccw, at[2], to[2]));
        }
        at = m.to();
    }
    out
}

#[test]
fn it_winds_right_for_both_hands_both_cutters_and_both_directions() {
    use Direction::{Climb, Conventional};
    // (inside, left-hand thread, left-hand cutter, direction) -> (counter-
    // clockwise, up)
    let cases = [
        (true, false, false, Climb, true, true),
        (true, false, false, Conventional, false, false),
        (true, true, false, Climb, true, false),
        (true, true, false, Conventional, false, true),
        (true, false, true, Climb, false, false),
        (true, false, true, Conventional, true, true),
        (true, true, true, Climb, false, true),
        (true, true, true, Conventional, true, false),
        (false, false, false, Climb, false, false),
        (false, false, false, Conventional, true, true),
        (false, true, false, Climb, false, true),
        (false, true, false, Conventional, true, false),
        (false, false, true, Climb, true, true),
        (false, false, true, Conventional, false, false),
        (false, true, true, Climb, true, false),
        (false, true, true, Conventional, false, true),
    ];
    for (inside, left_hand, left_cut, direction, ccw, up) in cases {
        let op = ThreadMillOp {
            inside,
            left_hand,
            left_cut,
            direction,
            ..m10()
        };
        let path = thread_mill(&op, &mill(6.0)).unwrap();
        let turns = turns(&path);
        assert!(!turns.is_empty());
        for (got_ccw, from, to) in turns {
            assert_eq!(
                (got_ccw, to > from),
                (ccw, up),
                "{inside} {left_hand} {left_cut} {direction:?}"
            );
            // The thread's own hand: up and counter-clockwise is right.
            assert_eq!(got_ccw == (to > from), !left_hand);
            assert!(((to - from).abs() - 1.5).abs() < 1e-9);
        }
    }
}

/// How far each cutting point is off the helix of the thread: its height
/// against its angle round the axis, both as parts of a turn.
fn off_helix(op: &ThreadMillOp, path: &Toolpath, near: f64) -> f64 {
    let c = op.places[0].center;
    let hand = if op.left_hand { -1.0 } else { 1.0 };
    let mut phase: Option<f64> = None;
    let mut worst: f64 = 0.0;
    for p in points(path) {
        let (x, y) = (p[0] - c[0], p[1] - c[1]);
        if (x.hypot(y) - near).abs() > 0.8 {
            continue;
        }
        let turn = hand * y.atan2(x) / TAU;
        let off = p[2] / op.lead() - turn;
        let first = *phase.get_or_insert(off);
        // (Each start is its part of a turn on from the first.)
        let d = (off - first) * f64::from(op.starts);
        worst = worst.max((d - d.round()).abs());
    }
    worst
}

#[test]
fn every_pass_and_lead_runs_on_the_same_helix() {
    for (inside, left_hand, teeth, starts) in [
        (true, false, None, 1),
        (true, true, None, 1),
        (true, false, Some(6.0), 1),
        (true, false, None, 2),
        (false, false, None, 1),
        (false, true, Some(6.0), 1),
    ] {
        let op = ThreadMillOp {
            inside,
            left_hand,
            teeth,
            starts,
            crest: if inside { 8.376 } else { 10.0 },
            passes: 3,
            spring_passes: 1,
            ..m10()
        };
        let tool = mill(6.0);
        let path = thread_mill(&op, &tool).unwrap();
        let near = op.radius(&tool, op.depth);
        let off = off_helix(&op, &path, near);
        // Inside exactly; outside the half circle strays by a hair where
        // the teeth first touch.
        assert!(off < if inside { 1e-6 } else { 0.02 }, "{inside} {off}");
    }
}

#[test]
fn an_m10_in_a_blind_hole_with_one_row_of_teeth() {
    let tool = mill(6.0);
    let op = m10();
    let path = thread_mill(&op, &tool).unwrap();
    let at = points(&path);
    // The tip at the major diameter, 10 mm: the middle 2 mm off the axis.
    let radius = op.radius(&tool, op.depth);
    assert!((radius - 2.0).abs() < 1e-3);
    let widest = at
        .iter()
        .map(|p| (p[0] - 20.0).hypot(p[1] - 30.0))
        .fold(0.0, f64::max);
    assert!((widest - radius).abs() < 1e-6);
    // Never below the bottom; past the top by at least half a tooth.
    let low = at.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
    let turns = turns(&path);
    assert!((low + 15.0).abs() < 1e-9);
    assert!(turns.last().unwrap().2 + 1.5 / 4.0 >= 0.75 - 1e-9);
    assert_eq!(turns.len(), 10);
    // It goes down in the middle of the hole at the plunge feed, rapids
    // only above the retract height.
    let mut from: Option<P3> = None;
    for m in &path.moves {
        match m {
            Move::Rapid { to } => assert!(
                to[2] >= 2.0 - 1e-9
                    && from.is_none_or(|f| [f[0], f[1]] == [20.0, 30.0] || f[2] >= 2.0),
                "{to:?}"
            ),
            Move::Line { to, feed } => {
                assert_eq!([to[0], to[1]], [20.0, 30.0]);
                assert_eq!(*feed, 200.0);
            }
            // The edge at 600: the middle at 600 x 2 / 5.
            Move::Arc { feed, .. } => assert!((feed - 600.0 * radius / 5.0).abs() < 0.1),
        }
        from = Some(m.to());
    }
}

#[test]
fn several_rows_cut_as_many_threads_a_turn() {
    // Rows of 1.5 mm over 6 mm: four threads a turn, 15 deep in three.
    let op = ThreadMillOp {
        teeth: Some(6.0),
        ..m10()
    };
    let path = thread_mill(&op, &mill(6.0)).unwrap();
    let round = turns(&path);
    assert_eq!(round.len(), 3, "{round:?}");
    for (k, (_, from, _)) in round.iter().enumerate() {
        assert!((from - (-15.0 + 6.0 * k as f64 + 0.375)).abs() < 1e-9);
    }
    // Every thread from the bottom up is cut: the last turn's teeth reach
    // over the top.
    assert!(round[2].1 + 6.0 > 0.75);
    // A left-hand thread the same, from the top down.
    let left = thread_mill(
        &ThreadMillOp {
            left_hand: true,
            ..op.clone()
        },
        &mill(6.0),
    )
    .unwrap();
    let down = turns(&left);
    assert_eq!(down.len(), 3);
    assert!(down[0].1 > down[2].1 && down.iter().all(|t| t.2 < t.1));
    let low = points(&left)
        .iter()
        .map(|p| p[2])
        .fold(f64::INFINITY, f64::min);
    assert!((low + 15.0).abs() < 1e-9);
    // Two starts: a turn goes two pitches along, its four rows cut two
    // threads of each start.
    let two = ThreadMillOp { starts: 2, ..op };
    let path = thread_mill(&two, &mill(6.0)).unwrap();
    assert_eq!(turns(&path).len(), 3);
    assert!((turns(&path)[0].2 - turns(&path)[0].1 - 3.0).abs() < 1e-9);
}

#[test]
fn two_starts_with_one_row_of_teeth_are_both_cut() {
    let op = ThreadMillOp { starts: 2, ..m10() };
    let path = thread_mill(&op, &mill(6.0)).unwrap();
    let round = turns(&path);
    // Each start once along the thread, 3 mm a turn, half a turn apart.
    let begins: Vec<f64> = round
        .windows(2)
        .filter(|w| (w[1].1 - w[0].2).abs() > 1e-6)
        .map(|w| w[1].1)
        .collect();
    assert_eq!(begins.len(), 1, "{round:?}");
    assert!((begins[0] - round[0].1 - 1.5).abs() < 1e-9);
}

#[test]
fn the_passes_share_the_depth() {
    let op = ThreadMillOp {
        passes: 4,
        spring_passes: 1,
        ..m10()
    };
    let depths = op.pass_depths();
    assert_eq!(depths.len(), 5);
    assert!((depths[0] - 0.406).abs() < 1e-9 && (depths[3] - 0.812).abs() < 1e-9);
    assert_eq!(depths[3], depths[4]);
    // Each cuts the same area of the groove.
    let area = |i: usize| depths[i] * depths[i] - if i == 0 { 0.0 } else { depths[i - 1].powi(2) };
    assert!((1..4).all(|i| (area(i) - area(0)).abs() < 1e-9));
    let equal = ThreadMillOp {
        schedule: ThreadSchedule::Equal,
        allowance: 0.012,
        ..op
    };
    assert!((equal.pass_depths()[0] - 0.2).abs() < 1e-9);
    assert!((equal.pass_depths()[4] - 0.8).abs() < 1e-9);
}

#[test]
fn outside_it_comes_down_clear_of_the_boss() {
    let op = ThreadMillOp {
        inside: false,
        crest: 20.0,
        depth: 1.534,
        pitch: 2.5,
        passes: 2,
        ..m10()
    };
    let tool = mill(8.0);
    let path = thread_mill(&op, &tool).unwrap();
    // The tip at the root: 10 - 1.534 + 4 from the axis.
    let closest = points(&path)
        .iter()
        .map(|p| (p[0] - 20.0).hypot(p[1] - 30.0))
        .fold(f64::INFINITY, f64::min);
    assert!((closest - 12.466).abs() < 1e-6);
    for m in &path.moves {
        if let Move::Line { to, .. } | Move::Rapid { to } = m {
            let clear = (to[0] - 20.0).hypot(to[1] - 30.0) - 4.0 - 10.0;
            assert!(clear >= 1.0 - 1e-9, "{to:?} {clear}");
        }
    }
}

#[test]
fn what_it_refuses_in_words() {
    let refused = |op: ThreadMillOp, d: f64| thread_mill(&op, &mill(d)).unwrap_err().message;
    assert!(refused(m10(), 8.4).starts_with("The thread mill is as wide as the thread's hole"));
    assert!(
        refused(
            ThreadMillOp {
                pitch: 0.0,
                ..m10()
            },
            6.0
        )
        .contains("pitch")
    );
    assert!(refused(ThreadMillOp { passes: 0, ..m10() }, 6.0).contains("from 1 to 50"));
    assert!(
        refused(
            ThreadMillOp {
                allowance: 0.9,
                ..m10()
            },
            6.0
        )
        .contains("allowance")
    );
    assert!(
        refused(
            ThreadMillOp {
                places: vec![],
                ..m10()
            },
            6.0
        )
        .contains("no holes")
    );
    let mut upside = m10();
    upside.places[0].bottom = 1.0;
    assert!(refused(upside, 6.0).contains("bottom must be below"));
    let thin = ThreadMillOp {
        inside: false,
        crest: 1.5,
        ..m10()
    };
    assert!(refused(thin, 6.0).contains("as deep as the boss is thick"));
}
