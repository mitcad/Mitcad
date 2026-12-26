// SPDX-License-Identifier: MIT
//! Tapered threads (mitcad#2782, GitHub mitcad/Mitcad#852): every pass
//! follows the cone from X1 at the start to X2 at the end, the run-in on
//! it too, written as moves (no threading cycle); after each pass the tool
//! comes away along X at the thread's end, clear of the larger end
//! outside (the smaller in a bore), and only then goes back along Z. A
//! straight thread keeps its cycle; a cone too steep for a lead along Z
//! is refused in words.

use super::*;

fn threading(inside: bool) -> TurningTool {
    TurningTool {
        number: 5,
        offset: 0,
        name: "Thread".into(),
        kind: TurningToolKind::Threading {
            angle: 60.0,
            inside,
        },
        nose_radius: 0.0,
        max_depth: 2.0,
        back_angle: None,
    }
}

fn op(side: TurnSide, crest: f64, crest_end: Option<f64>) -> ThreadOp {
    ThreadOp {
        side,
        crest,
        z_start: 0.0,
        z_end: -16.0,
        lead: 1.0,
        height: 0.6,
        first_depth: 0.2,
        min_depth: 0.05,
        finish_allowance: 0.05,
        spring_passes: 1,
        run_in: 2.0,
        clearance: 1.0,
        crest_end,
    }
}

/// A pass: where its thread move starts and ends, and where the two rapids
/// after it go.
type Pass = ([f64; 2], [f64; 2], [f64; 2], [f64; 2]);

/// The passes of a path.
fn passes(path: &TurnPath) -> Vec<Pass> {
    let mut out = Vec::new();
    for (i, m) in path.moves.iter().enumerate() {
        if let TurnMove::Thread { to, lead } = *m {
            assert_eq!(lead, 1.0);
            let from = path.moves[i - 1].to();
            let (TurnMove::Rapid { to: away }, TurnMove::Rapid { to: back }) =
                (path.moves[i + 1], path.moves[i + 2])
            else {
                panic!("{:?}", &path.moves[i..]);
            };
            out.push((from, to, away, back));
        }
    }
    out
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn an_outside_taper_follows_its_cone_and_comes_away_along_x() {
    // X1 20 at Z 0, X2 21 at Z -16: 1:16 on the diameter.
    let path = thread(&op(TurnSide::Outside, 10.0, Some(10.5)), &threading(false)).unwrap();
    assert!(path.cycle.is_none(), "{path:?}");
    // Clear of the larger end, at the run-in two leads before the start.
    assert_eq!(path.moves[0], TurnMove::Rapid { to: [11.5, 2.0] });
    let passes = passes(&path);
    assert!(passes.len() > 3, "{passes:?}");
    let mut deepest: f64 = 0.0;
    for (from, to, away, back) in &passes {
        // From the run-in on the cone (its crest there 9.9375) to the end.
        assert!(near(from[1], 2.0) && near(to[1], -16.0), "{from:?} {to:?}");
        let depth = 9.9375 - from[0];
        assert!(near(10.5 - to[0], depth), "{from:?} {to:?}");
        // 1:32 on the radius, 1:16 on the diameter.
        assert!(near((to[0] - from[0]) / (from[1] - to[1]), 1.0 / 32.0));
        deepest = deepest.max(depth);
        // Away along X at the end, clear of the larger end, then back
        // along Z to the run-in.
        assert_eq!(*away, [11.5, -16.0]);
        assert_eq!(*back, [11.5, 2.0]);
    }
    assert!(near(deepest, 0.6), "{deepest}");
}

#[test]
fn a_bore_taper_narrows_into_the_part_and_comes_away_inwards() {
    // The bore 20 at its opening, 19 at Z -16.
    let path = thread(&op(TurnSide::Inside, 10.0, Some(9.5)), &threading(true)).unwrap();
    assert!(path.cycle.is_none(), "{path:?}");
    // Inside the smaller end less the clearance.
    assert_eq!(path.moves[0], TurnMove::Rapid { to: [8.5, 2.0] });
    let passes = passes(&path);
    assert!(passes.len() > 3, "{passes:?}");
    let mut deepest: f64 = 0.0;
    for (from, to, away, back) in passes {
        // The bore's crest at the run-in is 10.0625; the passes go out.
        let depth = from[0] - 10.0625;
        assert!(depth > 0.0 && near(to[0] - 9.5, depth), "{from:?} {to:?}");
        deepest = deepest.max(depth);
        assert_eq!(away, [8.5, -16.0]);
        assert_eq!(back, [8.5, 2.0]);
    }
    assert!(near(deepest, 0.6), "{deepest}");
}

#[test]
fn a_straight_thread_keeps_its_cycle_and_a_steep_cone_is_refused() {
    let tool = threading(false);
    let straight = thread(&op(TurnSide::Outside, 10.0, None), &tool).unwrap();
    assert!(straight.cycle.is_some());
    // X2 the same as X1 is straight.
    let same = thread(&op(TurnSide::Outside, 10.0, Some(10.0)), &tool).unwrap();
    assert_eq!(same, straight);
    assert_eq!(
        thread(&op(TurnSide::Outside, 10.0, Some(27.0)), &tool)
            .unwrap_err()
            .message,
        "A tapered thread must change its diameter less than twice its length."
    );
    assert_eq!(
        thread(&op(TurnSide::Inside, 10.0, Some(-1.0)), &threading(true))
            .unwrap_err()
            .message,
        "The thread's end diameter must be above zero."
    );
}
