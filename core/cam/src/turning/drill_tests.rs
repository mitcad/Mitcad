// SPDX-License-Identifier: MIT
//! Drilling on center: the moves and the pecks, the hole in the turned
//! stock, boring from it, and the refusals.

use super::drill::bore_bottom;
use super::stock::simulate_turning;
use super::*;
use crate::post::PostSettings;

fn bar() -> TurnPart {
    TurnPart {
        outside: vec![PV::new(0.0, 0.0), PV::new(20.0, 0.0), PV::new(20.0, -50.0)],
        inside: vec![],
        stock_radius: 22.0,
        stock_inner_radius: 0.0,
        stock_face: 1.0,
    }
}

/// The bar with a bore 24 mm wide and 30 deep.
fn bored() -> TurnPart {
    TurnPart {
        outside: vec![PV::new(12.0, 0.0), PV::new(20.0, 0.0), PV::new(20.0, -50.0)],
        inside: vec![
            PV::new(12.0, 0.0),
            PV::new(12.0, -30.0),
            PV::new(0.0, -30.0),
        ],
        ..bar()
    }
}

fn tool(number: u32, kind: TurningToolKind, max_depth: f64) -> TurningTool {
    TurningTool {
        number,
        offset: 0,
        name: "Tool".into(),
        kind,
        nose_radius: 0.0,
        max_depth,
        back_angle: None,
    }
}

fn drill_of(diameter: f64, point_angle: f64) -> TurningTool {
    tool(
        5,
        TurningToolKind::Drill {
            diameter,
            point_angle,
            tip_diameter: 0.0,
        },
        100.0,
    )
}

fn at(z: f64, peck: Pecking) -> DrillOp {
    DrillOp {
        z,
        tip: false,
        peck,
        clearance: 2.0,
        feed: 0.1,
    }
}

fn program(ops: Vec<(TurningTool, TurnSpindle, TurnPath)>) -> TurningProgram {
    let mut p = TurningProgram::new("Drilled", [80.0, 100.0]);
    p.operations = ops
        .into_iter()
        .enumerate()
        .map(|(i, (tool, spindle, path))| TurningProgramOp {
            name: format!("Op {}", i + 1),
            tool,
            spindle,
            direction: SpindleDirection::Cw,
            coolant: Coolant::Flood,
            path,
            live: None,
            sub: false,
        })
        .collect();
    p
}

const RPM: TurnSpindle = TurnSpindle::Rpm { rpm: 1000.0 };

fn text(path: &TurnPath) -> String {
    path.moves
        .iter()
        .map(|m| {
            let [x, z] = m.to();
            let kind = if m.feed().is_some() { "G1" } else { "G0" };
            format!("{kind} {x:.3} {z:.3}")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_full_diameter_gets_to_the_depth_and_x_moves_only_in_front() {
    // 90 degrees: a 10 mm drill's point is 5 mm long.
    let path = drill(&bar(), &at(-20.0, Pecking::None), &drill_of(10.0, 90.0)).unwrap();
    assert_eq!(
        text(&path),
        "G0 29.000 3.000\nG0 0.000 3.000\nG1 0.000 -25.000\nG0 0.000 3.000\nG0 29.000 3.000"
    );
    let to_tip = DrillOp {
        tip: true,
        ..at(-20.0, Pecking::None)
    };
    let path = drill(&bar(), &to_tip, &drill_of(10.0, 90.0)).unwrap();
    assert_eq!(path.moves[2].to(), [0.0, -20.0]);
}

/// A countersink's flat tip: its point is shorter by it.
#[test]
fn a_flat_tip_shortens_the_point() {
    let sink = tool(
        5,
        TurningToolKind::Drill {
            diameter: 16.0,
            point_angle: 90.0,
            tip_diameter: 4.0,
        },
        20.0,
    );
    let path = drill(&bar(), &at(-3.0, Pecking::None), &sink).unwrap();
    let [_, z] = path.moves[2].to();
    assert!((z + 9.0).abs() < 1e-9, "{z}");
}

#[test]
fn pecks_never_rapid_into_uncut_metal() {
    let flat = drill_of(10.0, 180.0);
    let full = drill(
        &bar(),
        &at(-20.0, Pecking::FullRetract { depth: 8.0 }),
        &flat,
    )
    .unwrap();
    assert_eq!(
        text(&full),
        "G0 29.000 3.000\nG0 0.000 3.000\n\
         G1 0.000 -7.000\nG0 0.000 3.000\nG0 0.000 -6.500\n\
         G1 0.000 -15.000\nG0 0.000 3.000\nG0 0.000 -14.500\n\
         G1 0.000 -20.000\nG0 0.000 3.000\nG0 29.000 3.000"
    );
    let chip = drill(&bar(), &at(-20.0, Pecking::ChipBreak { depth: 8.0 }), &flat).unwrap();
    assert_eq!(
        text(&chip),
        "G0 29.000 3.000\nG0 0.000 3.000\n\
         G1 0.000 -7.000\nG0 0.000 -6.500\n\
         G1 0.000 -15.000\nG0 0.000 -14.500\n\
         G1 0.000 -20.000\nG0 0.000 3.000\nG0 29.000 3.000"
    );
    for path in [full, chip] {
        let p = program(vec![(flat.clone(), RPM, path)]);
        let sim = simulate_turning(&bar(), &p, -60.0, 0.1, 0.05);
        assert!(sim.rapid_cuts.is_empty(), "{:?}", sim.rapid_cuts);
    }
}

#[test]
fn the_hole_is_in_the_stock_with_its_point() {
    let path = drill(&bar(), &at(-20.0, Pecking::None), &drill_of(10.0, 90.0)).unwrap();
    let p = program(vec![(drill_of(10.0, 90.0), RPM, path)]);
    let sim = simulate_turning(&bar(), &p, -60.0, 0.1, 0.05);
    let inner = |z: f64| {
        let i = sim.stock.z.iter().position(|v| (v - z).abs() < 0.051);
        sim.stock.inner[i.unwrap()]
    };
    assert!((inner(0.0) - 5.0).abs() < 1e-9);
    assert!((inner(-19.9) - 5.0).abs() < 1e-9);
    assert!((inner(-22.0) - 3.0).abs() < 0.11, "{}", inner(-22.0));
    assert_eq!(inner(-25.2), 0.0);
    assert!(sim.stock.outer.iter().all(|r| (r - 22.0).abs() < 1e-9));
    // A drill going across into the bar is seen.
    let across = TurnPath {
        moves: vec![
            TurnMove::Rapid { to: [40.0, -10.0] },
            TurnMove::Rapid { to: [0.0, -10.0] },
        ],
        cycle: None,
    };
    let p = program(vec![(drill_of(10.0, 90.0), RPM, across)]);
    let sim = simulate_turning(&bar(), &p, -60.0, 0.1, 0.05);
    assert_eq!(sim.rapid_cuts.len(), 1);
}

#[test]
fn boring_starts_in_the_drilled_hole_and_never_past_its_bottom() {
    let bar_tool = tool(3, TurningToolKind::Boring { bar_diameter: 12.0 }, 3.0);
    let cut = |part: &TurnPart| {
        ops::rough(
            part,
            &ops::RoughOp {
                side: ops::TurnSide::Inside,
                depth: 1.0,
                retract: 0.5,
                allowance_x: 0.0,
                allowance_z: 0.0,
                clearance: 1.0,
                feed: 0.2,
                plunge: 0.0,
            },
            &bar_tool,
        )
    };
    let hole = |diameter: f64, z: f64| {
        at(z, Pecking::None)
            .hole(&bored(), &drill_of(diameter, 118.0))
            .unwrap()
            .unwrap()
    };
    let from = |holes: &[DrilledHole]| in_drilled(&bored(), holes, cut).and_then(|p| cut(&p));
    // Nothing drilled: refused as before.
    let e = from(&[]).unwrap_err();
    assert!(e.message.contains("no hole"), "{e:?}");
    // Drilled 20 mm to the bore's depth: bored from there.
    let deep = hole(20.0, -30.0);
    assert_eq!(
        deep,
        DrilledHole {
            radius: 10.0,
            z: -30.0
        }
    );
    let path = from(&[deep]).unwrap();
    let (min, _) = path.bounds().unwrap();
    assert!((min[1] + 30.0).abs() < 1e-6, "{min:?}");
    assert!(min[0] <= 10.0 - 1.0 + 1e-9);
    // Simulated: no rapid into metal, the bore as the part's.
    let drilling = drill(&bored(), &at(-30.0, Pecking::None), &drill_of(20.0, 180.0)).unwrap();
    let p = program(vec![
        (drill_of(20.0, 180.0), RPM, drilling),
        (bar_tool.clone(), RPM, path),
    ]);
    let sim = simulate_turning(&bored(), &p, -60.0, 0.05, 0.1);
    assert!(sim.rapid_cuts.is_empty(), "{:?}", sim.rapid_cuts);
    assert!(sim.gouges.is_empty(), "{:?}", sim.gouges);
    // Too shallow: refused, never into the bottom.
    let e = from(&[hole(20.0, -25.0)]).unwrap_err();
    assert_eq!(
        e.message,
        "The drilled hole is not deep enough for the boring bar: its full diameter ends at Z -25 mm. Drill deeper, or stop the boring there."
    );
    // For agents and the log as before (mitcad#6648).
    assert_eq!(
        e.detail.as_deref(),
        Some(
            "The drilled hole is not deep enough for the boring bar: its full diameter ends at Z -25. Drill deeper, or stop the boring there."
        )
    );
    // Wide but shallow over narrower and deep: from the deep one.
    let narrow = hole(16.0, -32.0);
    let path = from(&[hole(20.0, -25.0), narrow]).unwrap();
    assert_eq!(path.moves, from(&[narrow]).unwrap().moves);
    // Too narrow for the bar.
    let e = from(&[hole(10.0, -30.0)]).unwrap_err();
    assert_eq!(
        e.message,
        "The boring bar is too thick for the stock's bore."
    );
}

/// Without a depth the drill goes for the part's bore: its point never
/// below a blind bore's floor, through a through bore far enough for the
/// boring after it.
#[test]
fn the_parts_bore_gives_the_depth() {
    assert_eq!(bore_bottom(&bar()), None);
    assert_eq!(bore_bottom(&bored()), Some((-30.0, true)));
    let mut through = bored();
    through.inside = vec![PV::new(12.0, 0.0), PV::new(12.0, -50.0)];
    let (z, tip) = bore_bottom(&through).unwrap();
    assert_eq!((z, tip), (-52.0, false));
    let mut boring = tool(3, TurningToolKind::Boring { bar_diameter: 8.0 }, 2.0);
    boring.nose_radius = 0.8;
    let hole = DrilledHole { radius: 10.0, z };
    let started = in_drilled(&through, &[hole], |part| {
        ops::finish(
            part,
            &ops::FinishOp {
                side: ops::TurnSide::Inside,
                clearance: 2.0,
                feed: 0.1,
                plunge: 0.0,
                roughed: true,
            },
            &boring,
        )
    })
    .unwrap();
    assert_eq!(started.stock_inner_radius, 10.0);
}

#[test]
fn drilling_is_refused_in_words() {
    let d = drill_of(10.0, 118.0);
    let say = |op: &DrillOp, t: &TurningTool| drill(&bar(), op, t).unwrap_err().message;
    assert_eq!(
        say(
            &at(-20.0, Pecking::None),
            &tool(1, TurningToolKind::Turning, 3.0)
        ),
        "Drilling on center needs a drill, a spot drill, a countersink or a reamer."
    );
    assert_eq!(
        say(&at(10.0, Pecking::None), &d),
        "The hole's bottom is in front of the stock: give a Z behind its face."
    );
    for depth in [0.0, -1.0, f64::NAN] {
        assert_eq!(
            say(&at(-20.0, Pecking::FullRetract { depth }), &d),
            "The peck depth must be above zero."
        );
    }
    assert!(say(&at(-20.0, Pecking::ChipBreak { depth: 0.001 }), &d).contains("1000 pecks"));
    assert_eq!(
        say(&at(-20.0, Pecking::None), &drill_of(50.0, 118.0)),
        "The drill is as wide as the stock."
    );
    let path = drill(&bar(), &at(-20.0, Pecking::None), &d).unwrap();
    let css = TurnSpindle::Css {
        surface_speed: 100.0,
        max_rpm: 3000.0,
    };
    let e = program(vec![(d, css, path)]).validate().unwrap_err();
    assert_eq!(
        e.message,
        "Op 1: drilling on center turns at a constant speed."
    );
}

#[test]
fn both_controls_write_the_moves_out() {
    let d = drill_of(10.0, 180.0);
    let path = drill(&bar(), &at(-20.0, Pecking::FullRetract { depth: 12.0 }), &d).unwrap();
    let p = program(vec![(d, RPM, path)]);
    for id in ["linuxcnc_turning", "fanuc_turning"] {
        let dialect = turning_dialect(id).unwrap();
        let text = turning_post(&p, dialect.as_ref(), &PostSettings::default()).unwrap();
        println!("{text}");
        assert!(text.contains("G97 S1000 M3"), "{text}");
        for never in ["G96", "G81", "G83", "G73", "G74"] {
            assert!(!text.contains(never), "{never} in {text}");
        }
        check_program_as(&text, &MillTurn::default(), dialect.control()).unwrap();
    }
}
