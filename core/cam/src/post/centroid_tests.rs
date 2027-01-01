// SPDX-License-Identifier: MIT
//! The Centroid CNC12 post (GitHub mitcad/Mitcad#1976 and #2027) in exact
//! G-code, in millimeters and in inches: whole programs with both kinds of
//! tool change, a pocket and its copy in a work offset of its own, manual
//! G-code, the drilling and tapping cycles, and what is refused.

use super::tests::program;
use super::*;
use crate::machine::{Bounds, Spindle};
use crate::ops::drill::{DrillOp, Tapping as Tap, drill};
use crate::ops::{Depths, Heights};
use crate::pattern::{ProgramCopy, shifted};
use crate::program::ProgramOp;
use crate::tool::Cutting;
use crate::toolpath::Toolpath;
use crate::turning::ManualBlock;

const LABEL: &str = "Centroid CNC12 (Acorn)";

fn mill(changer: ToolChanger, spin_up_seconds: f64) -> Machine {
    Machine {
        name: "Mill".into(),
        controller: "centroid".into(),
        travel: Bounds {
            min: [0.0, 0.0, -150.0],
            max: [800.0, 800.0, 0.0],
        },
        spindle: Spindle {
            min_rpm: 100.0,
            max_rpm: 24000.0,
            spin_up_seconds,
            nose_diameter: 40.0,
            nose_length: 60.0,
            power_kw: None,
        },
        max_feed: 5000.0,
        rapid_feed: 8000.0,
        rigidity: None,
        zones: vec![],
        tool_changer: changer,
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

fn settings(units: Units) -> PostSettings {
    PostSettings {
        units,
        ..PostSettings::default()
    }
}

fn posted(p: &Program, s: &PostSettings, m: Option<&Machine>) -> Result<String, String> {
    post(p, dialect("centroid").unwrap().as_ref(), s, m).map_err(|e| e.message)
}

/// The lines from the one `from` to the next one `to`, both included.
fn between(text: &str, from: &str, to: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let a = lines.iter().position(|l| *l == from).expect(from);
    let b = a + lines[a..].iter().position(|l| *l == to).expect(to);
    lines[a..=b].join("\n")
}

/// The spin-up, the tool change height, the park, G55 and flood coolant, by
/// hand and by the changer; then the same without the length offset.
#[test]
fn whole_programs_rise_to_the_change_height_before_each_tool_and_park_z_first() {
    let mm = "\
G90 G94 G17 G40 G49 G80
G21
G55
G53 G0 Z-2
; Contour 1
T1 M6
G43 H1
S18000 M3
G4 P2.5
G0 X10 Y0
G0 Z5
G1 Z-2 F300
G3 X-10 Y0 I-10 J0 F1000
G3 X10 Y0 I10 J0
G1 X20
G0 Z15
; Drill
M5
G53 G0 Z-2
T2 M6
G43 H2
S10000 M3
G4 P2.5
M8
G0 X5 Y5
G0 Z15
G0 Z2
G1 Z-5 F200
G0 Z15
M5
M9
G53 G0 Z-3
G53 G0 X5 Y790
M30";
    let inches = "\
G90 G94 G17 G40 G49 G80
G20
G55
G53 G0 Z-0.0787
; Contour 1
T1 M6
G43 H1
S18000 M3
G4 P2.5
G0 X0.3937 Y0
G0 Z0.1969
G1 Z-0.0787 F11.81
G3 X-0.3937 Y0 I-0.3937 J0 F39.37
G3 X0.3937 Y0 I0.3937 J0
G1 X0.7874
G0 Z0.5906
; Drill
M5
G53 G0 Z-0.0787
T2 M6
G43 H2
S10000 M3
G4 P2.5
M8
G0 X0.1969 Y0.1969
G0 Z0.5906
G0 Z0.0787
G1 Z-0.1969 F7.87
G0 Z0.5906
M5
M9
G53 G0 Z-0.1181
G53 G0 X0.1969 Y31.1024
M30";
    let mut p = program();
    p.work_offset = 2;
    for (units, expected) in [(Units::Millimetres, mm), (Units::Inches, inches)] {
        for changer in [ToolChanger::Manual, ToolChanger::Controller] {
            let mut m = mill(changer, 2.5);
            m.tool_change_z = Some(-2.0);
            m.park = Some([5.0, 790.0, -3.0]);
            let text = posted(&p, &settings(units), Some(&m)).unwrap();
            assert_eq!(between(&text, "G90 G94 G17 G40 G49 G80", "M30"), expected);
            assert!(
                text.contains("\n; T1 6 mm flat end mill, D6 mm\n"),
                "{text}"
            );
            let off = PostSettings {
                tool_length_offset: Some(false),
                ..settings(units)
            };
            let without = expected.replace("G43 H1\n", "").replace("G43 H2\n", "");
            let text = posted(&p, &off, Some(&m)).unwrap();
            assert_eq!(between(&text, "G90 G94 G17 G40 G49 G80", "M30"), without);
        }
    }
}

/// A round pocket entered by a helix, the spindle counter-clockwise, mist on;
/// its copy 50 mm along X in G55.
#[test]
fn a_pocket_and_its_copy_in_a_work_offset_of_its_own() {
    let arc = |z: f64| Move::Arc {
        to: [5.0, 0.0, z],
        center: [0.0, 0.0],
        ccw: true,
        feed: 500.0,
    };
    let path = Toolpath {
        moves: vec![
            Move::Rapid {
                to: [5.0, 0.0, 15.0],
            },
            Move::Rapid {
                to: [5.0, 0.0, 2.0],
            },
            arc(-1.0),
            arc(-1.0),
            Move::Rapid {
                to: [5.0, 0.0, 15.0],
            },
        ],
        ..Toolpath::default()
    };
    let op = |name: &str, toolpath: Toolpath, copy: Option<ProgramCopy>| ProgramOp {
        copy,
        name: name.into(),
        tool: Tool::flat_end_mill(1, 6.0),
        spindle_rpm: 9000.0,
        spindle: SpindleDirection::Ccw,
        coolant: Coolant::Mist,
        toolpath,
        notes: String::new(),
    };
    let mut p = Program::new("Pockets", 15.0);
    p.operations.push(op("Pocket", path.clone(), None));
    p.operations.push(op(
        "Pocket copy",
        shifted(&path, [50.0, 0.0]),
        Some(ProgramCopy {
            work_offset: 2,
            shift: [50.0, 0.0],
        }),
    ));
    for (units, cut) in [
        (
            Units::Millimetres,
            "G3 X5 Y0 Z-1 I-5 J0 F500\nG3 X5 Y0 I-5 J0\nG0 Z15\n",
        ),
        (
            Units::Inches,
            "G3 X0.1969 Y0 Z-0.0394 I-0.1969 J0 F19.69\nG3 X0.1969 Y0 I-0.1969 J0\nG0 Z0.5906\n",
        ),
    ] {
        let text = posted(&p, &settings(units), None).unwrap();
        assert!(text.contains("\nS9000 M4\nM7\n"), "{text}");
        assert_eq!(text.matches(cut.lines().next().unwrap()).count(), 2);
        assert!(
            text.contains(&format!("{cut}; Pocket copy\nG55\n")),
            "{text}"
        );
        assert!(text.contains("\nG54\nM5\nM9\nG53 G0 Z0\nM30\n"), "{text}");
        assert!(!text.contains("G91"), "{text}");
    }
    p.operations[1].coolant = Coolant::Air;
    assert_eq!(
        posted(&p, &settings(Units::Millimetres), None).unwrap_err(),
        format!("{LABEL} has no command for air blast.")
    );
}

#[test]
fn a_manual_block_is_followed_by_the_modes_the_work_offset_and_the_length_offset() {
    let mut p = program();
    p.work_offset = 3;
    p.manual.push(ManualBlock {
        name: "Clamp".into(),
        at: 1,
        lines: vec!["G91 G55".into(), "M0".into()],
    });
    for (units, code, last, up, first) in [
        (Units::Millimetres, "G21", "G1 X20", "G0 Z15", "G0 X5 Y5"),
        (
            Units::Inches,
            "G20",
            "G1 X0.7874",
            "G0 Z0.5906",
            "G0 X0.1969 Y0.1969",
        ),
    ] {
        let text = posted(&p, &settings(units), None).unwrap();
        assert_eq!(
            between(&text, last, first),
            format!(
                "{last}\n{up}\nM5\nM9\n; MANUAL CODE BEGIN: Clamp, not simulated or read back\n\
                 G91 G55\nM0\n; MANUAL CODE END\nG90 G94 G17 G40 G49 G80\n{code}\nG56\n; Drill\n\
                 G53 G0 Z0\nT2 M6\nG43 H2\nS10000 M3\nM8\n{first}"
            )
        );
    }
}

/// Two holes, 9 deep, or 12 deep for a tap at 300 rpm.
fn holes(tap: Option<Tap>) -> DrillOp {
    let (bottom, rpm) = if tap.is_some() {
        (-12.0, 300.0)
    } else {
        (-9.0, 3000.0)
    };
    DrillOp {
        points: vec![[10.0, 0.0], [30.0, 0.0]],
        depths: Depths {
            top: 0.0,
            bottom,
            step_down: 3.0,
        },
        heights: Heights {
            clearance: 10.0,
            retract: 2.0,
            feed: None,
        },
        peck: false,
        chip_break: false,
        canned_cycle: true,
        cutting: Cutting {
            spindle_rpm: rpm,
            feed: 200.0,
            plunge_feed: 150.0,
            ramp_feed: None,
        },
        dwell: 0.0,
        peck_reduction: 0.0,
        min_peck: 0.0,
        order: Default::default(),
        tap,
        bore: None,
    }
}

fn add(p: &mut Program, name: &str, number: u32, o: &DrillOp, spindle: SpindleDirection) {
    let tool = Tool::flat_end_mill(number, 5.0);
    p.operations.push(ProgramOp {
        copy: None,
        name: name.into(),
        toolpath: drill(o, &tool).unwrap(),
        tool,
        spindle_rpm: o.cutting.spindle_rpm,
        spindle,
        coolant: Coolant::Off,
        notes: String::new(),
    });
}

fn drilled(o: &DrillOp) -> Program {
    let mut p = Program::new("Holes", 15.0);
    add(&mut p, "Drill", 4, o, SpindleDirection::Cw);
    p
}

#[test]
fn drilling_cycles_and_their_moves_wait_in_seconds() {
    for (peck, chip_break, dwell, code, mm, inch) in [
        (false, false, 0.0, "G81", "", ""),
        (false, false, 0.5, "G82", " P0.5", " P0.5"),
        (true, false, 0.0, "G83", " Q3", " Q0.1181"),
        (true, true, 0.0, "G73", " Q3", " Q0.1181"),
    ] {
        let p = drilled(&DrillOp {
            peck,
            chip_break,
            dwell,
            ..holes(None)
        });
        for (units, lines, bottom) in [
            (
                Units::Millimetres,
                format!("\nG98 {code} X10 Y0 Z-9 R2{mm} F150\nX30 Y0\nG80\n"),
                "G1 Z-9",
            ),
            (
                Units::Inches,
                format!("\nG98 {code} X0.3937 Y0 Z-0.3543 R0.0787{inch} F5.91\nX1.1811 Y0\nG80\n"),
                "G1 Z-0.3543",
            ),
        ] {
            let on = PostSettings {
                canned_cycles: true,
                ..settings(units)
            };
            let text = posted(&p, &on, None).unwrap();
            assert!(text.contains(&lines), "{text}");
            assert!(!text.contains("G4 "), "{text}");
            // Without the cycles: the moves, the dwell after each bottom.
            let text = posted(&p, &settings(units), None).unwrap();
            assert!(!text.contains("G98") && !text.contains(code), "{text}");
            assert!(text.contains(bottom), "{text}");
            let waits = if dwell > 0.0 { 2 } else { 0 };
            assert_eq!(text.matches("\nG4 P0.5\n").count(), waits, "{text}");
        }
    }
}

/// The case of GitHub mitcad/Mitcad#1976: a drill, then a right-hand or a
/// left-hand tap. A rigid tap has its pitch on every hole's line, as `Q` is
/// not modal there; a floating one has none, but its dwell.
#[test]
fn a_drill_and_a_tap_of_either_hand_rigid_and_floating() {
    for (left_hand, code, on) in [(false, "G84", "M3"), (true, "G74", "M4")] {
        for rigid in [true, false] {
            let tap = DrillOp {
                dwell: if rigid { 0.0 } else { 0.3 },
                ..holes(Some(Tap {
                    pitch: 1.25,
                    left_hand,
                    rigid,
                }))
            };
            let spindle = if left_hand {
                SpindleDirection::Ccw
            } else {
                SpindleDirection::Cw
            };
            let mut p = drilled(&holes(None));
            add(&mut p, "Tap", 7, &tap, spindle);
            for (units, first, second, pitch, feed) in [
                (
                    Units::Millimetres,
                    "X10 Y0 Z-12 R2",
                    "X30 Y0",
                    " Q1.25",
                    "F375",
                ),
                (
                    Units::Inches,
                    "X0.3937 Y0 Z-0.4724 R0.0787",
                    "X1.1811 Y0",
                    " Q0.049213",
                    "F14.76",
                ),
            ] {
                let (word, next) = if rigid { (pitch, pitch) } else { (" P0.3", "") };
                let text = posted(&p, &settings(units), None).unwrap();
                assert!(
                    text.contains(&format!("\nM5\nG53 G0 Z0\nT7 M6\nG43 H7\nS300 {on}\n")),
                    "{text}"
                );
                assert!(
                    text.contains(&format!(
                        "\nG98 {code} {first}{word} {feed}\n{second}{next}\nG80\n"
                    )),
                    "{text}"
                );
            }
            // The spindle the wrong way for the tap.
            p.operations[1].spindle = if left_hand {
                SpindleDirection::Cw
            } else {
                SpindleDirection::Ccw
            };
            let e = posted(&p, &settings(Units::Millimetres), None).unwrap_err();
            assert!(e.contains("tap goes in with the spindle turning"), "{e}");
        }
    }
}

#[test]
fn a_dwell_the_control_does_not_take_is_refused() {
    let waits = format!("{LABEL} waits 0.01 to 327.67 seconds at a time.");
    let s = PostSettings {
        canned_cycles: true,
        ..settings(Units::Millimetres)
    };
    for seconds in [0.004, 327.68] {
        assert_eq!(
            posted(&program(), &s, Some(&mill(ToolChanger::Manual, seconds))).unwrap_err(),
            format!("{waits} Change the machine's Spin-Up Time.")
        );
        let tap = Tap {
            pitch: 1.25,
            left_hand: false,
            rigid: false,
        };
        for tap in [None, Some(tap)] {
            let p = drilled(&DrillOp {
                dwell: seconds,
                ..holes(tap)
            });
            assert_eq!(
                posted(&p, &s, None).unwrap_err(),
                format!("Drill: {waits} Change the operation's Dwelling Period.")
            );
        }
    }
    for (seconds, line) in [(0.01, "\nG4 P0.01\n"), (327.67, "\nG4 P327.67\n")] {
        let text = posted(&program(), &s, Some(&mill(ToolChanger::Manual, seconds))).unwrap();
        assert!(text.contains(line), "{text}");
    }
}

#[test]
fn a_tool_number_outside_the_control_s_library_is_refused() {
    let rack = |tool: u32| {
        ToolChanger::Macro(MacroChanger {
            slots: vec![RackSlot {
                tool,
                position: [20.0, 780.0, -90.0],
            }],
            safe_z: -5.0,
            unload: vec![],
            load: vec!["G53 G0 X{x} Y{y}".into()],
        })
    };
    for number in [0, 1, 200, 201] {
        let mut p = program();
        p.operations.remove(0);
        p.operations[0].tool = Tool::flat_end_mill(number, 3.0);
        for changer in [ToolChanger::Manual, ToolChanger::Controller, rack(number)] {
            let by_rack = matches!(changer, ToolChanger::Macro(_));
            for units in [Units::Millimetres, Units::Inches] {
                let r = posted(&p, &settings(units), Some(&mill(changer.clone(), 0.0)));
                if (1..=200).contains(&number) {
                    let text = r.unwrap();
                    assert!(text.contains(&format!("\nG43 H{number}\n")), "{text}");
                    let changed = text.contains(&format!("\nT{number} M6\n"));
                    assert_eq!(changed, !by_rack, "{text}");
                } else {
                    assert_eq!(
                        r.unwrap_err(),
                        format!(
                            "{LABEL} takes tools 1 to 200 (its tool library); give 3 mm flat end \
                             mill a number from 1 to 200."
                        )
                    );
                }
            }
        }
    }
}
