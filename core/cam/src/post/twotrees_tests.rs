// SPDX-License-Identifier: MIT
//! The TwoTrees TTC6050's post (mitcad#8002) on the three programs its
//! operator ran one after the other: a facing, two bores with one tool and a
//! contour, each standing alone; and what would stop the machine or leave
//! its place in doubt refused in words. The golden files:
//! `golden/twotrees_ttc6050-inch.nc` and `-peck.nc`, compared by `tests.rs`.

use std::collections::BTreeMap;

use super::*;
use crate::gcode::{GcodeReader, Motion};
use crate::machine::{Bounds, Spindle};
use crate::my_post::{MyPost, post_milling};
use crate::program::ProgramOp;
use crate::toolpath::{Dwell, Toolpath};

/// The machine, with a spin-up a copy of it may have.
fn ttc(spin_up_seconds: f64) -> Machine {
    Machine {
        name: "TwoTrees TTC6050".into(),
        controller: "twotrees_ttc6050".into(),
        travel: Bounds {
            min: [0.0, 0.0, -100.0],
            max: [600.0, 500.0, 0.0],
        },
        spindle: Spindle {
            min_rpm: 3000.0,
            max_rpm: 12000.0,
            spin_up_seconds,
            nose_diameter: 52.0,
            nose_length: 50.0,
            power_kw: Some(0.5),
        },
        max_feed: 5000.0,
        rapid_feed: 3000.0,
        rigidity: None,
        zones: vec![],
        tool_changer: ToolChanger::Manual,
        park: None,
        table: None,
        lathe: None,
        tool_change_z: None,
        acceleration: None,
        corner_tolerance: None,
        max_feed_z: None,
        acceleration_z: None,
    }
}

fn operation(name: &str, tool: Tool, spindle_rpm: f64, moves: Vec<Move>) -> ProgramOp {
    ProgramOp {
        copy: None,
        name: name.into(),
        tool,
        spindle_rpm,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Off,
        toolpath: Toolpath {
            moves,
            ..Toolpath::default()
        },
        notes: String::new(),
    }
}

fn rapid(to: P3) -> Move {
    Move::Rapid { to }
}

fn line(to: P3) -> Move {
    Move::Line { to, feed: 1500.0 }
}

/// Facing with T10.
fn faceamento(safe_z: f64) -> Program {
    let mut p = Program::new("Faceamento", safe_z);
    p.operations.push(operation(
        "Facing 1",
        Tool::flat_end_mill(10, 22.0),
        5090.0,
        vec![
            rapid([-15.0, 5.0, 5.0]),
            line([-15.0, 5.0, -0.5]),
            line([95.0, 5.0, -0.5]),
            line([95.0, 20.0, -0.5]),
            line([-15.0, 20.0, -0.5]),
            rapid([-15.0, 20.0, 5.0]),
        ],
    ));
    p
}

/// Two bores with T15, the second at `rpm`, under flood coolant.
fn rebaixos(safe_z: f64, rpm: f64) -> Program {
    let mut p = Program::new("Rebaixos", safe_z);
    for (name, x, rpm) in [
        ("Helical Bore 1", 20.0, 12000.0),
        ("Helical Bore 2", 60.0, rpm),
    ] {
        let turn = |z: f64| Move::Arc {
            to: [x + 4.0, 15.0, z],
            center: [x, 15.0],
            ccw: true,
            feed: 600.0,
        };
        let mut op = operation(
            name,
            Tool::flat_end_mill(15, 6.0),
            rpm,
            vec![
                rapid([x + 4.0, 15.0, 5.0]),
                line([x + 4.0, 15.0, 0.0]),
                turn(-1.5),
                turn(-3.0),
                turn(-3.0),
                rapid([x + 4.0, 15.0, 5.0]),
            ],
        );
        op.coolant = Coolant::Flood;
        p.operations.push(op);
    }
    p
}

/// A contour with T1.
fn contorno(safe_z: f64) -> Program {
    let mut p = Program::new("Contorno", safe_z);
    p.operations.push(operation(
        "Contour 1",
        Tool::flat_end_mill(1, 3.0),
        12000.0,
        vec![
            rapid([-1.5, 0.0, 5.0]),
            line([-1.5, 0.0, -3.0]),
            line([-1.5, 30.0, -3.0]),
            line([81.5, 30.0, -3.0]),
            line([81.5, 0.0, -3.0]),
            line([-1.5, 0.0, -3.0]),
            // Up above the work zero itself.
            rapid([0.0, 0.0, 5.0]),
        ],
    ));
    p
}

fn builtin() -> Box<dyn PostProcessor> {
    dialect("twotrees_ttc6050").expect("the TTC6050's dialect")
}

/// The program as the dialect writes it, and its copy the same.
fn write_both(p: &Program, s: &PostSettings, m: &Machine) -> Result<String, String> {
    let copy = MyPost::from_builtin("twotrees_ttc6050", "")
        .unwrap()
        .milling
        .unwrap();
    let written = post(p, builtin().as_ref(), s, Some(m)).map_err(|e| e.message);
    let copied = post_milling(p, &copy, s, Some(m)).map_err(|e| e.message);
    match (&written, &copied) {
        (Ok(a), Ok(b)) => assert_eq!(a, b),
        (Err(_), Err(_)) => {}
        _ => panic!("the copy differs: {written:?} {copied:?}"),
    }
    written
}

#[test]
fn each_tool_s_program_stands_alone_and_ends_above_the_work_zero() {
    for safe_z in [12.0, 25.0, 40.5] {
        for units in [Units::Millimetres, Units::Inches] {
            // A speed changed between two operations waits for nothing.
            for (p, tool, first_rpm) in [
                (faceamento(safe_z), 10, 5090),
                (rebaixos(safe_z, 12000.0), 15, 12000),
                (rebaixos(safe_z, 9000.0), 15, 12000),
                (contorno(safe_z), 1, 12000),
            ] {
                let settings = PostSettings {
                    units,
                    ..PostSettings::default()
                };
                let g = write_both(&p, &settings, &ttc(3.0)).unwrap();
                let g21 = if units == Units::Inches { "G20" } else { "G21" };
                assert!(g.contains(&format!("\nG17 G90\n{g21}\nG54\nG0 Z")), "{g}");
                assert_eq!(g.matches(&format!("\n(Tool {tool}: ")).count(), 1, "{g}");
                assert!(g.contains(&format!("\nM3 S{first_rpm}\n")), "{g}");
                let code: Vec<&str> = g.lines().filter(|l| !l.starts_with('(')).collect();
                for word in code.iter().flat_map(|l| l.split(' ')) {
                    assert!(!["G4", "M0", "M6", "G53"].contains(&word), "{word}: {g}");
                }
                // The end: the spindle off, up, across once, M30.
                assert!(g.ends_with("\nG0 X0 Y0\nM30\n"), "{g}");
                assert_eq!(g.matches("\nG0 X0 Y0\n").count(), 1, "{g}");
                assert!(
                    code.iter().rposition(|l| *l == "M5")
                        > code.iter().rposition(|l| {
                            l.starts_with("G1 ") || l.starts_with("G2 ") || l.starts_with("G3 ")
                        })
                );
                // The cuts are those every grbl gets.
                let cuts = |text: &str| -> Vec<String> {
                    text.lines()
                        .filter(|l| ["G1 ", "G2 ", "G3 "].iter().any(|c| l.starts_with(c)))
                        .map(str::to_owned)
                        .collect()
                };
                let grbl = post(&p, &Grbl, &settings, None).unwrap();
                assert!(!cuts(&g).is_empty());
                assert_eq!(cuts(&g), cuts(&grbl));
                // Read back: the last move is the rapid across at the safe
                // height, whatever height that is.
                let mut reader = GcodeReader::new(
                    [Some([0.0; 3]), None, None, None, None, None],
                    BTreeMap::new(),
                );
                let read = reader.read(&g).unwrap();
                let last = read.last().unwrap();
                assert_eq!(last.motion, Motion::Rapid);
                let (_, to) = last.ends().unwrap();
                for (v, wanted) in to.iter().zip([0.0, 0.0, safe_z]) {
                    assert!((v - wanted).abs() < 0.002, "{to:?}: {g}");
                }
            }
        }
    }
}

#[test]
fn what_would_stop_the_machine_or_leave_its_place_in_doubt_is_refused() {
    let label = "TwoTrees TTC6050 GRBL_ESP32";
    let refused = |p: &Program, m: &Machine| {
        write_both(p, &PostSettings::default(), m)
            .expect_err("written")
            .replace(label, "@")
    };
    let one = faceamento(25.0);
    let m = ttc(0.0);
    assert!(write_both(&one, &PostSettings::default(), &m).is_ok());
    // A second tool by hand.
    let mut two = one.clone();
    two.operations.extend(contorno(25.0).operations);
    assert_eq!(
        refused(&two, &m),
        "@ cannot stop a program for a tool change by hand: post the operations of each tool as \
         a program of their own."
    );
    // A tool changer, also for one tool.
    let mut changer = m.clone();
    changer.tool_changer = ToolChanger::Controller;
    assert!(refused(&one, &changer).starts_with("@ works without a tool changer: "));
    // An operation that waits.
    let mut waits = one.clone();
    waits.operations[0].toolpath.dwells.push(Dwell {
        after: 1,
        seconds: 0.5,
    });
    assert_eq!(
        refused(&waits, &m),
        "Facing 1: @ cannot write the wait at the bottom of the hole. Set the operation's \
         Dwelling Period to 0 or choose another cycle."
    );
    // Another work offset is never written as G54.
    let mut offset = one.clone();
    offset.work_offset = 2;
    assert!(refused(&offset, &m).ends_with("choose G54 as the setup's work offset."));
    // Two places to end at, and an end nobody knows.
    let mut park = m.clone();
    park.park = Some([5.0, 490.0, -2.0]);
    assert!(refused(&one, &park).contains("take the park position out of the machine."));
    let mut manual = one.clone();
    manual.manual.push(crate::turning::ManualBlock {
        name: "Vacuum off".into(),
        at: 1,
        lines: vec!["M9".into()],
    });
    assert!(refused(&manual, &m).ends_with("take out the manual G-code after the last operation."));
    // M4 was never run on the machine.
    let mut ccw = one.clone();
    ccw.operations[0].spindle = SpindleDirection::Ccw;
    assert!(refused(&ccw, &m).starts_with("@ has no command for a counter-clockwise spindle"));
}
