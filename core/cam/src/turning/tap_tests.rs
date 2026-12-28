// SPDX-License-Identifier: MIT
//! Tapping on center: the moves, LinuxCNC's one synchronised block and
//! how it reads back, the refusals (never plain moves, never at a constant
//! surface speed, the hand's own way round) and the simulated hole.

use super::stock::simulate_turning;
use super::*;
use crate::post::{PostSettings, Units};

fn bar() -> TurnPart {
    TurnPart {
        outside: vec![PV::new(0.0, 0.0), PV::new(20.0, 0.0), PV::new(20.0, -50.0)],
        inside: vec![],
        stock_radius: 22.0,
        stock_inner_radius: 0.0,
        stock_face: 1.0,
    }
}

fn tap_of(diameter: f64, pitch: f64, left_hand: bool) -> TurningTool {
    TurningTool {
        number: 6,
        offset: 0,
        name: "Tap".into(),
        kind: TurningToolKind::Tap {
            diameter,
            pitch,
            left_hand,
            drill: diameter - pitch,
        },
        nose_radius: 0.0,
        max_depth: 100.0,
        back_angle: None,
    }
}

fn to(z: f64) -> TapOp {
    TapOp { z, clearance: 2.0 }
}

fn operation(t: &TurningTool, path: TurnPath) -> TurningProgramOp {
    let left = matches!(
        t.kind,
        TurningToolKind::Tap {
            left_hand: true,
            ..
        }
    );
    TurningProgramOp {
        name: "Tapping 1".into(),
        tool: t.clone(),
        spindle: TurnSpindle::Rpm { rpm: 200.0 },
        direction: if left {
            SpindleDirection::Ccw
        } else {
            SpindleDirection::Cw
        },
        coolant: Coolant::Flood,
        path,
        live: None,
        sub: false,
    }
}

fn program(ops: Vec<TurningProgramOp>) -> TurningProgram {
    let mut p = TurningProgram::new("Tapped", [80.0, 100.0]);
    p.operations = ops;
    p
}

fn post(p: &TurningProgram, id: &str, units: Units) -> Result<String, CamError> {
    let settings = PostSettings {
        units,
        ..PostSettings::default()
    };
    turning_post(p, turning_dialect(id).unwrap().as_ref(), &settings)
}

const LINUXCNC: [&str; 3] = [
    "linuxcnc_turning",
    "linuxcnc_turning_t_station_offset",
    "linuxcnc_turning_t_offset_station",
];

#[test]
fn it_goes_in_and_out_on_the_axis_and_moves_across_only_in_front() {
    let path = tap(&bar(), &to(-20.0), &tap_of(10.0, 1.5, false)).unwrap();
    // Three pitches in front of the stock's face, more than the clearance.
    let front = 1.0 + 4.5;
    assert_eq!(
        path.moves,
        vec![
            TurnMove::Rapid { to: [29.0, front] },
            TurnMove::Rapid { to: [0.0, front] },
            TurnMove::Tap {
                to: [0.0, -20.0],
                pitch: 1.5
            },
            TurnMove::Tap {
                to: [0.0, front],
                pitch: 1.5
            },
            TurnMove::Rapid { to: [29.0, front] },
        ]
    );
    // A longer clearance is kept.
    let far = TapOp {
        z: -20.0,
        clearance: 8.0,
    };
    let path = tap(&bar(), &far, &tap_of(10.0, 1.5, false)).unwrap();
    assert_eq!(path.moves[1].to(), [0.0, 9.0]);
}

/// In and out are both in its time: 51 mm at 1.5 mm x 200 rpm.
#[test]
fn its_time_is_the_way_in_and_the_way_out() {
    let path = tap(&bar(), &to(-20.0), &tap_of(10.0, 1.5, false)).unwrap();
    let rapid = path.duration(1e12, |_| 200.0);
    assert!((rapid - 51.0 / 300.0).abs() < 1e-6, "{rapid}");
}

#[test]
fn linuxcnc_taps_in_one_block_which_reads_back() {
    for (left, spindle) in [(false, "G97 S200 M3"), (true, "G97 S200 M4")] {
        let t = tap_of(10.0, 1.5, left);
        let path = tap(&bar(), &to(-20.0), &t).unwrap();
        let p = program(vec![operation(&t, path.clone())]);
        for id in LINUXCNC {
            let text = post(&p, id, Units::Millimetres).unwrap();
            assert!(text.contains(spindle), "{text}");
            let from = text.find("X0.\n").unwrap();
            let lines: Vec<&str> = text[from..].lines().take(3).collect();
            assert_eq!(lines, ["X0.", "G33.1 Z-20. K1.5", "G0 X58."], "{text}");
            assert_eq!(text.matches("G33.1").count(), 1, "{text}");
            assert!(!text.contains("G96") && !text.contains("G1 "), "{text}");
            let read = check_program_as(&text, &MillTurn::default(), Control::LinuxCnc).unwrap();
            let taps: Vec<TurnMove> = read
                .moves
                .iter()
                .map(|m| m.motion)
                .filter(|m| matches!(m, TurnMove::Tap { .. }))
                .collect();
            assert_eq!(taps, path.moves[2..4], "{text}");
        }
        let text = post(&p, "linuxcnc_turning", Units::Inches).unwrap();
        assert!(text.contains("G33.1 Z-0.7874 K0.059055"), "{text}");
    }
}

/// Two tappings with one tap: each its own block, the spindle as it was.
#[test]
fn a_second_tapping_says_its_own_block() {
    let t = tap_of(10.0, 1.5, false);
    let one = operation(&t, tap(&bar(), &to(-20.0), &t).unwrap());
    let two = operation(&t, tap(&bar(), &to(-25.0), &t).unwrap());
    let text = post(
        &program(vec![one, two]),
        "linuxcnc_turning",
        Units::Millimetres,
    )
    .unwrap();
    assert!(text.contains("G33.1 Z-20. K1.5"), "{text}");
    assert!(text.contains("G33.1 Z-25. K1.5"), "{text}");
    check_program_as(&text, &MillTurn::default(), Control::LinuxCnc).unwrap();
}

#[test]
fn it_is_refused_in_words() {
    let t = tap_of(10.0, 1.5, false);
    let path = tap(&bar(), &to(-20.0), &t).unwrap();
    let good = operation(&t, path.clone());
    let refused = |op: TurningProgramOp| program(vec![op]).validate().unwrap_err().message;

    // Never as plain moves where the control has no such block here.
    let e = post(
        &program(vec![good.clone()]),
        "fanuc_turning",
        Units::Millimetres,
    )
    .unwrap_err();
    assert!(
        e.message.starts_with("Tapping 1: ")
            && e.message
                .contains("A tap is never written as plain moves (they would break it)"),
        "{}",
        e.message
    );

    let css = TurnSpindle::Css {
        surface_speed: 10.0,
        max_rpm: 200.0,
    };
    assert_eq!(
        refused(TurningProgramOp {
            spindle: css,
            ..good.clone()
        }),
        "Tapping 1: tapping needs a constant spindle speed."
    );
    assert_eq!(
        refused(TurningProgramOp {
            direction: SpindleDirection::Ccw,
            ..good.clone()
        }),
        "Tapping 1: the spindle turns the wrong way for the tap's hand."
    );
    // A tap fed in as a drill, off the axis, at another pitch, without its
    // way out, or out to another place.
    let straight =
        "Tapping 1: a tap goes straight in along the axis at its pitch and straight out.";
    let feed = TurnMove::Line {
        to: [0.0, -20.0],
        feed: 1.5,
    };
    let at = |x: f64, z: f64, pitch: f64| TurnMove::Tap { to: [x, z], pitch };
    for middle in [
        vec![feed],
        vec![at(0.0, -20.0, 1.5)],
        vec![at(0.0, -20.0, 1.25), at(0.0, 5.5, 1.25)],
        vec![at(1.0, -20.0, 1.5), at(1.0, 5.5, 1.5)],
        vec![at(0.0, -20.0, 1.5), at(0.0, 3.0, 1.5)],
        vec![at(0.0, 9.0, 1.5), at(0.0, 5.5, 1.5)],
    ] {
        let mut op = good.clone();
        op.path.moves.splice(2..4, middle);
        assert_eq!(refused(op), straight);
    }
    // Another tool never taps.
    let drill = TurningTool {
        kind: TurningToolKind::Drill {
            diameter: 8.5,
            point_angle: 118.0,
            tip_diameter: 0.0,
        },
        ..t.clone()
    };
    assert_eq!(
        refused(TurningProgramOp {
            tool: drill,
            ..good
        }),
        "Tapping 1: only a tap taps."
    );

    let say = |part: &TurnPart, op: &TapOp, t: &TurningTool| tap(part, op, t).unwrap_err().message;
    assert_eq!(
        say(&bar(), &to(3.0), &t),
        "The thread's end is in front of the stock: give a Z behind its face."
    );
    assert_eq!(
        say(&bar(), &to(-20.0), &tap_of(44.0, 3.0, false)),
        "The tap is as wide as the stock."
    );
}

/// LinuxCNC itself takes G33.1 at a constant surface speed without a word.
#[test]
fn the_reader_refuses_a_tapping_that_would_break_the_tap() {
    let read = |spindle: &str, block: &str| {
        let text = format!(
            "%\nG21 G18 G7 G90 G91.1 G40 G80 G95\nT6 M6 G43\n{spindle}\nG0 X58. Z5.5\nG0 X0.\n{block}\nG0 X58.\nM2\n%\n"
        );
        check_program_as(&text, &MillTurn::default(), Control::LinuxCnc)
            .map_err(|e| e.message.split_once(": ").unwrap().1.to_owned())
    };
    let turning = "G97 S200 M3";
    let good = "G33.1 Z-20. K1.5";
    assert_eq!(read(turning, good).unwrap().moves.len(), 5);
    let say = |spindle: &str, block: &str| read(spindle, block).unwrap_err();
    assert_eq!(
        say("G96 D200 S10 M3", good),
        "tapping at a constant surface speed."
    );
    assert_eq!(say("G97", good), "tapping with the spindle stopped.");
    assert_eq!(
        say(turning, "G33.1 Z-20."),
        "G33.1 needs its Z and its pitch (K)."
    );
    for (word, block) in [
        ('X', "G33.1 X0. Z-20. K1.5"),
        ('F', "G33.1 Z-20. K1.5 F0.1"),
    ] {
        assert_eq!(
            say(turning, block),
            format!("{word} with G33.1, which taps along Z alone here (Z and K).")
        );
    }
}

/// In a drilled hole it takes nothing away and hits nothing; in solid stock
/// Simulate shows its tap drill's hole.
#[test]
fn the_simulated_hole_is_its_tap_drills() {
    let drilled = TurnPart {
        stock_inner_radius: 4.25,
        ..bar()
    };
    let t = tap_of(10.0, 1.5, false);
    for part in [&drilled, &bar()] {
        let path = tap(part, &to(-20.0), &t).unwrap();
        let sim = simulate_turning(part, &program(vec![operation(&t, path)]), -60.0, 0.25, 0.05);
        assert!(sim.rapid_cuts.is_empty(), "{:?}", sim.rapid_cuts);
        let inside = |z: f64| {
            let i = sim
                .stock
                .z
                .iter()
                .position(|v| (v - z).abs() < 0.13)
                .unwrap();
            sim.stock.inner[i]
        };
        assert!((inside(-10.0) - 4.25).abs() < 1e-9);
        assert!((inside(-30.0) - part.stock_inner_radius).abs() < 1e-9);
    }
}

/// One tap in two holes of its size, a taper pipe thread's and a straight
/// one's (mitcad#7230): the holes' tap drills differ, the tap is the same.
/// Another tap in its station is refused as before.
#[test]
fn one_tap_may_tap_holes_of_two_tap_drills() {
    let straight = tap_of(21.336, 1.814, false);
    let mut tapered = straight.clone();
    if let TurningToolKind::Tap { drill, .. } = &mut tapered.kind {
        *drill = 17.473;
    }
    let made = |t: &TurningTool| operation(t, tap(&bar(), &to(-15.0), t).unwrap());
    program(vec![made(&tapered), made(&straight)])
        .validate()
        .unwrap();
    let other = tap_of(21.336, 1.5, false);
    let refusal = program(vec![made(&tapered), made(&other)])
        .validate()
        .unwrap_err()
        .message;
    assert!(refusal.contains("holds a different tool"), "{refusal}");
}
