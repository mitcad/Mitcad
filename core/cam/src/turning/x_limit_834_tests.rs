// SPDX-License-Identifier: MIT
//! A limit in X on Turn Roughing, Turn Finishing and Turn Facing (GitHub
//! mitcad/Mitcad#834): a shaft of three diameters, 16, 22 and 28 mm, each
//! 15 mm long, from 32 mm stock (limits_tests.rs), a stepped bore and the
//! 30 mm neck of the roughing into undercuts (rough_plunge_tests.rs).
//! Outside the tool never goes below the limit, in a bore never above it;
//! where the part goes past it the contour runs along it, continuous, the
//! roughing staying a G71, with the nose compensated (also through an arc
//! that crosses the limit). Facing stops at it and goes out along the face
//! before it comes away. A finish after a limited roughing is checked
//! against what that roughing really leaves. Zero, negative and empty
//! limits; without a limit nothing changes.

use super::*;

const NOSE: f64 = 0.4;
const STOCK: f64 = 16.0;

fn shaft() -> TurnPart {
    TurnPart {
        outside: vec![
            PV::new(0.0, 0.0),
            PV::new(8.0, 0.0),
            PV::new(8.0, -15.0),
            PV::new(11.0, -15.0),
            PV::new(11.0, -30.0),
            PV::new(14.0, -30.0),
            PV::new(14.0, -45.0),
        ],
        inside: vec![],
        stock_radius: STOCK,
        stock_inner_radius: 0.0,
        stock_face: 1.0,
    }
}

fn tool() -> TurningTool {
    TurningTool {
        number: 1,
        offset: 0,
        name: "Turning".into(),
        kind: TurningToolKind::Turning,
        nose_radius: NOSE,
        max_depth: 4.0,
        back_angle: None,
    }
}

fn rough_op() -> RoughOp {
    RoughOp {
        side: TurnSide::Outside,
        depth: 2.0,
        retract: 0.5,
        allowance_x: 0.2,
        allowance_z: 0.1,
        clearance: 2.0,
        feed: 0.25,
        plunge: 0.0,
    }
}

fn finish_op() -> FinishOp {
    FinishOp {
        side: TurnSide::Outside,
        clearance: 2.0,
        feed: 0.1,
        plunge: 0.0,
        roughed: false,
    }
}

fn face_op() -> FaceOp {
    FaceOp {
        step: 0.5,
        clearance: 2.0,
        feed: 0.2,
    }
}

fn x_limit(x: f64) -> TurnLimits {
    TurnLimits {
        x: Some(x),
        ..TurnLimits::default()
    }
}

/// Every point the controlled point (the imaginary tip) passes, rapids
/// included, along straight moves and arcs.
fn points(path: &TurnPath) -> Vec<PXZ> {
    let mut out = Vec::new();
    let mut at = path.moves.first().map_or([0.0, 0.0], TurnMove::to);
    out.push(at);
    for m in &path.moves {
        let mut from = at;
        for p in move_points(at, m, 1e-3) {
            for k in 1..=20 {
                let u = k as f64 / 20.0;
                out.push([
                    from[0] + u * (p[0] - from[0]),
                    from[1] + u * (p[1] - from[1]),
                ]);
            }
            from = p;
        }
        at = m.to();
    }
    out
}

/// Whether a feed move ends at X `x` between the two Z.
fn cuts_to(path: &TurnPath, x: f64, z_lo: f64, z_hi: f64) -> bool {
    path.moves.iter().any(|m| {
        matches!(m, TurnMove::Line { .. })
            && (m.to()[0] - x).abs() < 1e-6
            && m.to()[1] > z_lo
            && m.to()[1] < z_hi
    })
}

/// Whether feed moves run along X `x` without a break (one after the
/// other, both ends of each on it, towards the chuck) over the whole
/// stretch from `z_hi` to `z_lo`.
fn runs_along(path: &TurnPath, x: f64, z_hi: f64, z_lo: f64) -> bool {
    let mut at = path.moves.first().map_or([0.0, 0.0], TurnMove::to);
    let mut run: Option<f64> = None;
    for m in &path.moves {
        let to = m.to();
        let along = matches!(m, TurnMove::Line { .. })
            && (at[0] - x).abs() < 1e-6
            && (to[0] - x).abs() < 1e-6
            && to[1] <= at[1] + 1e-9;
        if along {
            let from = *run.get_or_insert(at[1]);
            if from >= z_hi - 1e-6 && to[1] <= z_lo + 1e-6 {
                return true;
            }
        } else {
            run = None;
        }
        at = to;
    }
    false
}

/// The nose (its lowest point the tip's X) never below the limit: the
/// front diameter (16) is left at the limit's 20, the contour running
/// along it continuously from the face to the shoulder; the middle (22)
/// and back (28) diameters are cut to their sizes. The roughing stays a
/// G71, its profile and passes above the limit too.
#[test]
fn an_x_limit_is_not_cut_past_outside() {
    let part = shaft();
    let x = x_limit(10.0);
    let finish = finish_within(&part, &finish_op(), &tool(), &x).unwrap();
    let rough = rough_within(&part, &rough_op(), &tool(), &x).unwrap();
    for path in [&finish, &rough] {
        for p in points(path) {
            assert!(p[0] >= 10.0 - 1e-6, "below the X limit at {p:?}");
        }
    }
    // Along the limit from the face to the shoulder at Z -15, then the
    // middle and back diameters as before.
    assert!(runs_along(&finish, 10.0, 0.0, -15.0), "{:?}", finish.moves);
    assert!(cuts_to(&finish, 11.0, -31.0, -15.0), "{:?}", finish.moves);
    assert!(cuts_to(&finish, 14.0, -46.0, -30.0), "{:?}", finish.moves);
    assert!(!cuts_to(&finish, 8.0, -16.0, 0.0), "{:?}", finish.moves);
    // The roughing: still a G71, its profile along the limit, its stock
    // to leave over it.
    let Some(TurnCycle::Rough { profile, .. }) = &rough.cycle else {
        panic!("not a G71: {:?}", rough.cycle);
    };
    let cycle = TurnPath {
        moves: profile.clone(),
        cycle: None,
    };
    assert!(runs_along(&cycle, 10.0, 0.0, -15.0), "{profile:?}");
    assert!(cuts_to(&rough, 10.2, -16.0, 0.0), "{:?}", rough.moves);
    assert!(cuts_to(&rough, 11.2, -31.0, -15.0), "{:?}", rough.moves);
    // A plunging roughing (written as moves) keeps to it as well.
    let plunging = RoughOp {
        plunge: 90.0,
        ..rough_op()
    };
    let moves = rough_within(&part, &plunging, &tool(), &x).unwrap();
    for p in points(&moves) {
        assert!(p[0] >= 10.0 - 1e-6, "below the X limit at {p:?}");
    }
    assert!(cuts_to(&moves, 10.2, -16.0, 0.0), "{:?}", moves.moves);
}

/// With a small and a big nose and an arc of the part crossing the limit,
/// the nose's compensation keeps the whole nose above the limit (its
/// lowest point is the tip's X); the arc's stretch above the limit is
/// still followed, the contour running along the limit before it.
#[test]
fn the_nose_is_compensated_along_the_limit_and_through_an_arc() {
    // The front diameter (16) rising to the middle (22) round a shoulder
    // of radius 3 about X 8, Z -15, from Z -12 to -15: the limit (20)
    // crosses it at Z -12.76.
    let mut part = shaft();
    part.outside = vec![
        PV::new(0.0, 0.0),
        PV::new(8.0, 0.0),
        PV {
            x: 8.0,
            z: -12.0,
            bulge: std::f64::consts::FRAC_PI_8.tan(),
        },
        PV::new(11.0, -15.0),
        PV::new(11.0, -30.0),
        PV::new(14.0, -30.0),
        PV::new(14.0, -45.0),
    ];
    let x = x_limit(10.0);
    for nose in [NOSE, 1.0] {
        let tool = TurningTool {
            nose_radius: nose,
            ..tool()
        };
        let finish = finish_within(&part, &finish_op(), &tool, &x).unwrap();
        let pts = points(&finish);
        for p in &pts {
            assert!(
                p[0] >= 10.0 - 1e-6,
                "the nose ({nose}) goes below the limit at {p:?}"
            );
        }
        assert!(runs_along(&finish, 10.0, 0.0, -12.5), "{:?}", finish.moves);
        // Round the shoulder above the limit: between the limit and the
        // middle diameter.
        assert!(
            pts.iter()
                .any(|p| p[0] > 10.1 && p[0] < 10.9 && p[1] < -12.5 && p[1] > -16.0),
            "{:?}",
            finish.moves
        );
        assert!(cuts_to(&finish, 11.0, -31.0, -15.0), "{:?}", finish.moves);
    }
}

/// In a bore the limit is a radius not opened past: a bore of 12 then 8
/// (radius 6 then 4), limited to 10 (radius 5), is left at 10 where it is
/// 12 and opened to 8 where it is 8.
#[test]
fn an_x_limit_is_not_cut_past_in_a_bore() {
    let bored = TurnPart {
        inside: vec![
            PV::new(6.0, 0.0),
            PV::new(6.0, -15.0),
            PV::new(4.0, -15.0),
            PV::new(4.0, -30.0),
        ],
        stock_inner_radius: 3.0,
        ..shaft()
    };
    let bar = TurningTool {
        kind: TurningToolKind::Boring { bar_diameter: 5.0 },
        ..tool()
    };
    let inside = FinishOp {
        side: TurnSide::Inside,
        ..finish_op()
    };
    let x = x_limit(5.0);
    let path = finish_within(&bored, &inside, &bar, &x).unwrap();
    for p in points(&path) {
        assert!(p[0] <= 5.0 + 1e-6, "past the X limit at {p:?}");
    }
    assert!(runs_along(&path, 5.0, 0.0, -15.0), "{:?}", path.moves);
    assert!(cuts_to(&path, 4.0, -31.0, -15.0), "{:?}", path.moves);
    let roughing = RoughOp {
        side: TurnSide::Inside,
        depth: 0.5,
        ..rough_op()
    };
    let rough = rough_within(&bored, &roughing, &bar, &x).unwrap();
    assert!(matches!(rough.cycle, Some(TurnCycle::Rough { .. })));
    for p in points(&rough) {
        assert!(p[0] <= 5.0 + 1e-6, "past the X limit at {p:?}");
    }
    // A limit at or inside the stock's own bore leaves nothing to open.
    for at in [0.0, 3.0] {
        assert_eq!(
            finish_within(&bored, &inside, &bar, &x_limit(at))
                .unwrap_err()
                .message,
            "Nothing to finish within the X limit: it leaves no stock to cut there."
        );
        assert_eq!(
            rough_within(&bored, &roughing, &bar, &x_limit(at))
                .unwrap_err()
                .message,
            "Nothing to rough within the X limit: it leaves no stock to cut there."
        );
    }
}

/// Facing to an X limit (radius 5): the passes stop on it, each goes out
/// along the face, clear of the ridge the nose leaves at the limit, before
/// it comes away from the face; no rapid comes inside that.
#[test]
fn facing_stops_at_its_x_limit_and_backs_out_along_the_face() {
    let part = shaft();
    let path = face_within(&part, &face_op(), &tool(), &x_limit(5.0)).unwrap();
    let lowest = path
        .moves
        .iter()
        .map(|m| m.to()[0])
        .fold(f64::INFINITY, f64::min);
    assert!((lowest - 5.0).abs() < 1e-9, "{lowest}");
    let mut stops = 0;
    for w in path.moves.windows(2) {
        if (w[0].to()[0] - 5.0).abs() < 1e-9 {
            stops += 1;
            // Out along the face (the same Z), at least the nose's width.
            assert!(matches!(w[1], TurnMove::Line { .. }), "{w:?}");
            assert!((w[1].to()[1] - w[0].to()[1]).abs() < 1e-9, "{w:?}");
            assert!(w[1].to()[0] >= 5.0 + 2.0 * NOSE - 1e-9, "{w:?}");
        }
    }
    // From the stock's face (1) to the part's (0) in 0.5 mm passes.
    assert_eq!(stops, 2, "{:?}", path.moves);
    let mut at = path.moves[0].to();
    for m in &path.moves {
        if matches!(m, TurnMove::Rapid { .. }) {
            for p in [at, m.to()] {
                assert!(p[0] >= 5.0 + 2.0 * NOSE - 1e-9, "a rapid at {p:?}");
            }
        }
        at = m.to();
    }
    // With a bored stock (radius 3): a limit inside the bore changes
    // nothing, one outside it stops the passes there.
    let bored = TurnPart {
        stock_inner_radius: 3.0,
        ..shaft()
    };
    assert_eq!(
        face_within(&bored, &face_op(), &tool(), &x_limit(2.0)).unwrap(),
        face(&bored, &face_op(), &tool()).unwrap()
    );
    let stopped = face_within(&bored, &face_op(), &tool(), &x_limit(5.0)).unwrap();
    assert!(
        stopped.moves.iter().all(|m| m.to()[0] >= 5.0 - 1e-9),
        "{:?}",
        stopped.moves
    );
}

/// Zero is no limit outside and for facing (to the centre), the results
/// as without one; a negative or not-a-number limit, and limits that
/// leave nothing to cut, are refused in words.
#[test]
fn zero_invalid_and_empty_x_limits() {
    let part = shaft();
    let none = TurnLimits::default();
    let zero = x_limit(0.0);
    assert_eq!(
        rough_within(&part, &rough_op(), &tool(), &zero).unwrap(),
        rough_within(&part, &rough_op(), &tool(), &none).unwrap()
    );
    assert_eq!(
        finish_within(&part, &finish_op(), &tool(), &zero).unwrap(),
        finish(&part, &finish_op(), &tool()).unwrap()
    );
    assert_eq!(
        face_within(&part, &face_op(), &tool(), &zero).unwrap(),
        face(&part, &face_op(), &tool()).unwrap()
    );
    // A limit nowhere past the part changes nothing either.
    assert_eq!(
        finish_within(&part, &finish_op(), &tool(), &x_limit(7.0)).unwrap(),
        finish(&part, &finish_op(), &tool()).unwrap()
    );
    // A saved operation without an X limit reads as none, and one without
    // is written without it.
    let read: TurnLimits = serde_json::from_str("{}").unwrap();
    assert_eq!(read, none);
    assert!(
        !serde_json::to_string(&none).unwrap().contains("\"x\""),
        "{}",
        serde_json::to_string(&none).unwrap()
    );
    let saved = serde_json::to_string(&x_limit(10.0)).unwrap();
    assert_eq!(
        serde_json::from_str::<TurnLimits>(&saved).unwrap(),
        x_limit(10.0)
    );

    let negative = x_limit(-1.0);
    let message = "The X limit must not be negative.";
    assert_eq!(
        rough_within(&part, &rough_op(), &tool(), &negative)
            .unwrap_err()
            .message,
        message
    );
    assert_eq!(
        finish_within(&part, &finish_op(), &tool(), &negative)
            .unwrap_err()
            .message,
        message
    );
    assert_eq!(
        face_within(&part, &face_op(), &tool(), &negative)
            .unwrap_err()
            .message,
        message
    );
    assert_eq!(
        finish_within(&part, &finish_op(), &tool(), &x_limit(f64::NAN))
            .unwrap_err()
            .message,
        "The operation's limits must be numbers."
    );
    // At or outside the stock: nothing to cut.
    for at in [STOCK, STOCK + 5.0] {
        assert_eq!(
            rough_within(&part, &rough_op(), &tool(), &x_limit(at))
                .unwrap_err()
                .message,
            "Nothing to rough within the X limit: it leaves no stock to cut there."
        );
        assert_eq!(
            finish_within(&part, &finish_op(), &tool(), &x_limit(at))
                .unwrap_err()
                .message,
            "Nothing to finish within the X limit: it leaves no stock to cut there."
        );
        assert_eq!(
            face_within(&part, &face_op(), &tool(), &x_limit(at))
                .unwrap_err()
                .message,
            "The X limit is at or outside the stock's diameter: facing has nothing to cut."
        );
    }
    // Just inside the stock (30 of 32): the whole side skimmed to 30.
    let skim = rough_within(&part, &rough_op(), &tool(), &x_limit(15.0)).unwrap();
    assert!(cuts_to(&skim, 15.2, -46.0, 0.0), "{:?}", skim.moves);
}

/// The neck: a roughing that plunges as far as the finish leaves the
/// finishing insert (1 mm) little enough; limited to Ø28 it leaves the
/// neck (Ø26) a millimetre more, plus its stock, so the finish after it is
/// refused with what it really leaves.
#[test]
fn a_finish_after_a_limited_roughing_sees_what_it_leaves() {
    let part = TurnPart {
        outside: vec![
            PV::new(0.0, 0.0),
            PV::new(15.0, 0.0),
            PV::new(15.0, -10.0),
            PV::new(13.0, -12.0),
            PV::new(13.0, -25.0),
            PV::new(15.0, -25.0),
            PV::new(15.0, -40.0),
        ],
        inside: vec![],
        stock_radius: 16.0,
        stock_inner_radius: 0.0,
        stock_face: 0.0,
    };
    let finisher = TurningTool {
        max_depth: 1.0,
        back_angle: Some(52.0),
        ..tool()
    };
    let rougher = TurningTool {
        back_angle: Some(52.0),
        ..tool()
    };
    let fin = FinishOp {
        clearance: 1.0,
        plunge: 50.0,
        ..finish_op()
    };
    let roughing = RoughOp {
        depth: 1.0,
        clearance: 1.0,
        plunge: 50.0,
        ..rough_op()
    };
    let none = TurnLimits::default();
    let after = |limits: TurnLimits| {
        ops::too_deep_after_within(
            &part,
            &fin,
            &finisher,
            &none,
            &[(roughing.clone(), rougher.clone(), limits)],
        )
        .unwrap()
    };
    assert_eq!(after(none), None);
    let left = after(x_limit(14.0)).expect("the limited roughing leaves the neck");
    assert!(left.roughed, "{left:?}");
    assert!((left.depth - 1.2).abs() < 1e-3, "{left:?}");
    // The limited roughing itself stays above Ø28 in the neck.
    let rough = rough_within(&part, &roughing, &rougher, &x_limit(14.0)).unwrap();
    for p in points(&rough) {
        assert!(p[0] >= 14.0 - 1e-6, "below the X limit at {p:?}");
    }
    // And comes down to it, its stock to leave over it.
    assert!(cuts_to(&rough, 14.2, -26.0, -10.0), "{:?}", rough.moves);
}
