// SPDX-License-Identifier: MIT
//! Haas mills on the classic control (mitcad#2901): the whole program in
//! millimetres and in inches with tool changes and length offsets, arcs,
//! canned drilling with holes across in X and Y together, the feed mode
//! at the start and after drilling, and the program read back as the
//! moves the control makes: no rapid changes X and Y together.

use std::collections::BTreeMap;

use super::*;
use crate::gcode::{GcodeReader, Motion};
use crate::machine::{Bounds, Spindle};
use crate::program::ProgramOp;
use crate::toolpath::Toolpath;

/// The example machine's numbers: the Mini Mill's travel, 6000 rpm, its
/// fastest cutting feed (12.7 m/min) below its rapid rate, the carousel.
fn mini_mill() -> Machine {
    Machine {
        name: "Mini Mill".into(),
        controller: "haas_pre_ngc".into(),
        travel: Bounds {
            min: [-406.4, -304.8, -254.0],
            max: [0.0, 0.0, 0.0],
        },
        spindle: Spindle {
            min_rpm: 100.0,
            max_rpm: 6000.0,
            spin_up_seconds: 2.0,
            nose_diameter: 100.0,
            nose_length: 100.0,
            power_kw: None,
        },
        max_feed: 12700.0,
        rapid_feed: 15240.0,
        rigidity: None,
        zones: vec![],
        tool_changer: ToolChanger::Controller,
        park: Some([-200.0, 0.0, 0.0]),
        table: None,
        lathe: None,
        tool_change_z: None,
        acceleration: None,
        corner_tolerance: None,
    }
}

/// A circle cut with tool 1 (a rapid across in X and Y to its start, a
/// plunge, two half-turn arcs, a line) and a plunge with tool 2 under
/// flood coolant.
fn bracket() -> Program {
    let mut p = Program::new("Bracket", 15.0);
    p.operations.push(ProgramOp {
        copy: None,
        name: "Contour 1".into(),
        tool: Tool::flat_end_mill(1, 10.0),
        spindle_rpm: 5000.0,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Off,
        toolpath: Toolpath {
            moves: vec![
                Move::Rapid {
                    to: [10.0, 0.0, 5.0],
                },
                Move::Line {
                    to: [10.0, 0.0, -2.0],
                    feed: 300.0,
                },
                Move::Arc {
                    to: [-10.0, 0.0, -2.0],
                    center: [0.0, 0.0],
                    ccw: true,
                    feed: 1000.0,
                },
                Move::Arc {
                    to: [10.0, 0.0, -2.0],
                    center: [0.0, 0.0],
                    ccw: true,
                    feed: 1000.0,
                },
                Move::Line {
                    to: [20.0, 0.0, -2.0],
                    feed: 1000.0,
                },
                Move::Rapid {
                    to: [20.0, 0.0, 15.0],
                },
            ],
            ..Toolpath::default()
        },
        notes: String::new(),
    });
    p.operations.push(ProgramOp {
        copy: None,
        name: "Drill".into(),
        tool: Tool::flat_end_mill(2, 6.0),
        spindle_rpm: 4000.0,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Flood,
        toolpath: Toolpath {
            moves: vec![
                Move::Rapid {
                    to: [5.0, 5.0, 15.0],
                },
                Move::Rapid {
                    to: [5.0, 5.0, 2.0],
                },
                Move::Line {
                    to: [5.0, 5.0, -5.0],
                    feed: 200.0,
                },
                Move::Rapid {
                    to: [5.0, 5.0, 15.0],
                },
            ],
            ..Toolpath::default()
        },
        notes: String::new(),
    });
    p
}

fn drill_tool() -> Tool {
    Tool {
        number: 3,
        name: "6.8 mm drill".into(),
        shape: crate::tool::ToolShape::Drill { point_angle: 118.0 },
        diameter: 6.8,
        flute_length: 40.0,
        length: 60.0,
        flutes: 2,
        cutting: None,
    }
}

/// Three holes as one canned cycle: from the first to the second across
/// in X and Y together, from the second to the third along Y only; then a
/// cut with the same tool at another feed than the cycle's.
fn holes() -> Program {
    let op = crate::ops::DrillOp {
        dwell: 0.0,
        min_peck: 0.0,
        peck_reduction: 0.0,
        points: vec![[10.0, 10.0], [30.0, 25.0], [30.0, 40.0]],
        depths: crate::ops::Depths {
            top: 0.0,
            bottom: -9.0,
            step_down: 3.0,
        },
        heights: crate::ops::Heights {
            clearance: 10.0,
            retract: 2.0,
            feed: None,
        },
        peck: false,
        chip_break: false,
        canned_cycle: true,
        cutting: crate::tool::Cutting {
            spindle_rpm: 2000.0,
            feed: 200.0,
            plunge_feed: 150.0,
            ramp_feed: None,
        },
        order: Default::default(),
        tap: None,
        bore: None,
    };
    let mut p = Program::new("Holes", 15.0);
    p.operations.push(ProgramOp {
        copy: None,
        name: "Drill".into(),
        tool: drill_tool(),
        spindle_rpm: 2000.0,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Flood,
        toolpath: crate::ops::drill(&op, &drill_tool()).unwrap(),
        notes: String::new(),
    });
    p.operations.push(ProgramOp {
        copy: None,
        name: "Spot".into(),
        tool: drill_tool(),
        spindle_rpm: 2000.0,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Flood,
        toolpath: Toolpath {
            moves: vec![
                Move::Rapid {
                    to: [30.0, 40.0, 5.0],
                },
                Move::Line {
                    to: [30.0, 40.0, -1.0],
                    feed: 120.0,
                },
                Move::Rapid {
                    to: [30.0, 40.0, 15.0],
                },
            ],
            ..Toolpath::default()
        },
        notes: String::new(),
    });
    p
}

fn cycles(units: Units) -> PostSettings {
    PostSettings {
        units,
        canned_cycles: true,
        ..PostSettings::default()
    }
}

#[test]
fn the_classic_haas_control_is_a_milling_dialect_of_its_own() {
    let d = dialect("haas_pre_ngc").expect("the dialect");
    assert_eq!(d.label(), "Haas pre-NGC");
    assert_eq!(d.extension(), "nc");
    assert_eq!(d.canned_cycles(), CycleStyle::Modal);
    assert!(d.tool_length_offset());
    // The machine's fastest feed, below its rapid rate; without a machine
    // one below every mill of the classic control.
    assert_eq!(
        d.straight_reposition_feed(Some(&mini_mill())),
        Some(12700.0)
    );
    assert_eq!(
        d.straight_reposition_feed(None),
        Some(super::haas::DEFAULT_REPOSITION_FEED)
    );
    // The other dialects' rapids go straight.
    for other in dialects().iter().filter(|o| o.id() != "haas_pre_ngc") {
        assert_eq!(other.straight_reposition_feed(None), None, "{}", other.id());
    }
}

#[test]
fn a_program_in_millimetres_is_written_whole_as_the_control_reads_it() {
    let g = post(
        &bracket(),
        &HaasClassic,
        &PostSettings::default(),
        Some(&mini_mill()),
    )
    .unwrap();
    let expected = "\
%
O1000
(WARNING: MitCad CAM is highly experimental.)
(Treat this machine code with caution. Check every toolpath)
(in a simulator, then run it first without stock, at a low)
(feed, with a hand on the emergency stop, before cutting.)
(Bracket)
(T1 10 mm flat end mill, D10 mm)
(T2 6 mm flat end mill, D6 mm)
G0 G17 G40 G49 G80 G90
G21
G54
(Contour 1)
T1 M6
G43 H1
G0 Z15.
S5000 M3
G4 P2.
G1 X10. Y0. F12700.
G0 Z5.
G1 Z-2. F300.
G3 X-10. Y0. I-10. J0. F1000.
G3 X10. Y0. I10. J0.
G1 X20.
G0 Z15.
(Drill)
M5
T2 M6
G43 H2
G0 Z15.
S4000 M3
G4 P2.
M8
G1 X5. Y5. F12700.
G0 Z2.
G1 Z-5. F200.
G0 Z15.
M5
M9
G53 G0 Z0.
G53 G0 X-200.
G53 G0 Y0.
M30
%
";
    assert_eq!(g, expected);
}

#[test]
fn a_program_in_inches_converts_every_length_and_feed_with_its_decimal_point() {
    let settings = PostSettings {
        units: Units::Inches,
        ..PostSettings::default()
    };
    let g = post(&bracket(), &HaasClassic, &settings, Some(&mini_mill())).unwrap();
    for line in [
        "\nG20\n",
        "\nT1 M6\nG43 H1\nG0 Z0.5906\nS5000 M3\nG4 P2.\nG1 X0.3937 Y0. F500.\nG0 Z0.1969\nG1 Z-0.0787 F11.81\n",
        "\nG3 X-0.3937 Y0. I-0.3937 J0. F39.37\nG3 X0.3937 Y0. I0.3937 J0.\nG1 X0.7874\n",
        "\nM5\nT2 M6\nG43 H2\nG0 Z0.5906\n",
        "\nG1 X0.1969 Y0.1969 F500.\nG0 Z0.0787\nG1 Z-0.1969 F7.87\n",
        "\nG53 G0 Z0.\nG53 G0 X-7.874\nG53 G0 Y0.\nM30\n%\n",
    ] {
        assert!(g.contains(line), "{line}\n{g}");
    }
    assert!(!g.contains("G21"), "{g}");
}

/// The words of every line that is not a comment.
fn words(g: &str) -> Vec<Vec<&str>> {
    g.lines()
        .filter(|l| !l.starts_with('('))
        .map(|l| l.split_whitespace().collect())
        .collect()
}

#[test]
fn every_number_has_its_decimal_point_and_every_line_one_m_code() {
    for units in [Units::Millimetres, Units::Inches] {
        for program in [bracket(), holes()] {
            let g = post(&program, &HaasClassic, &cycles(units), Some(&mini_mill())).unwrap();
            for l in words(&g) {
                for w in &l {
                    // Lengths, feeds and the dwell: a decimal point, else
                    // the control reads them in its least increments (a
                    // dwell in milliseconds).
                    if w.starts_with(['X', 'Y', 'Z', 'I', 'J', 'R', 'Q', 'F', 'P']) {
                        assert!(w.contains('.'), "{w} in {l:?}\n{g}");
                    }
                }
                assert!(
                    l.iter().filter(|w| w.starts_with('M')).count() <= 1,
                    "{l:?}"
                );
            }
        }
    }
    // A dwell of a fraction of a second keeps its digits.
    let mut m = mini_mill();
    m.spindle.spin_up_seconds = 2.5;
    let g = post(&bracket(), &HaasClassic, &PostSettings::default(), Some(&m)).unwrap();
    assert!(g.contains("\nG4 P2.5\n"), "{g}");
}

#[test]
fn feeds_stay_per_minute_from_the_start_and_after_drilling() {
    for units in [Units::Millimetres, Units::Inches] {
        let g = post(&holes(), &HaasClassic, &cycles(units), Some(&mini_mill())).unwrap();
        // No feed mode code anywhere: the control is in feed per minute
        // after a reset, its cycles take F per minute, and G94 is an
        // option on the classic control that can stop the program.
        for l in words(&g) {
            for code in ["G93", "G94", "G95"] {
                assert!(!l.contains(&code), "{code}: {l:?}\n{g}");
            }
        }
        // The first feed of the program has its F.
        let first = words(&g)
            .into_iter()
            .find(|l| {
                l.first()
                    .is_some_and(|w| *w == "G1" || w.starts_with("G98"))
            })
            .unwrap();
        assert!(first.iter().any(|w| w.starts_with('F')), "{first:?}");
    }
    let g = post(
        &holes(),
        &HaasClassic,
        &cycles(Units::Millimetres),
        Some(&mini_mill()),
    )
    .unwrap();
    // The cycle, the first hole's way there and the second's across in X
    // and Y together as G1s, the cycle given again at the second hole; the
    // third along Y only by the cycle's own move; then G80, and the next
    // cut with its own feed (F stays the cycle's until another is given).
    let expected = "\
S2000 M3
G4 P2.
M8
G1 X10. Y10. F12700.
G0 Z10.
G98 G81 X10. Y10. Z-9. R2. F150.
G1 X30. Y25. F12700.
G98 G81 X30. Y25. Z-9. R2. F150.
X30. Y40.
G80
(Spot)
G0 Z5.
G1 Z-1. F120.
G0 Z15.
M5
M9
";
    assert!(g.contains(expected), "{g}");
}

#[test]
fn read_back_no_rapid_moves_x_and_y_together() {
    // The control's rapid moves each axis at its own rate: only a rapid of
    // one axis goes where the toolpath goes. Every move across in X and Y
    // together is a G1, which goes straight.
    for units in [Units::Millimetres, Units::Inches] {
        for program in [bracket(), holes()] {
            let g = post(&program, &HaasClassic, &cycles(units), Some(&mini_mill())).unwrap();
            let mut reader = GcodeReader::new(
                [Some([0.0; 3]), None, None, None, None, None],
                BTreeMap::new(),
            );
            let read = reader
                .read(&g)
                .unwrap_or_else(|e| panic!("line {}: {}\n{g}", e.line, e.message));
            let mut across = 0;
            for m in &read {
                let changed = (0..3)
                    .filter(|&k| m.to[k].is_some() && m.to[k] != m.from[k])
                    .count();
                let xy = (0..2).all(|k| m.to[k].is_some() && m.to[k] != m.from[k]);
                if m.motion == Motion::Rapid {
                    assert!(changed <= 1, "{units:?} line {}: {m:?}\n{g}", m.line);
                } else if xy
                    && m.motion == Motion::Feed
                    && m.feed.is_some_and(|f| (f - 12700.0).abs() < 0.5)
                {
                    across += 1;
                }
            }
            assert!(across >= 2, "{units:?}: {across}\n{g}");
        }
    }
}

#[test]
fn line_numbers_leave_the_tape_marks_and_the_program_number_alone() {
    let settings = PostSettings {
        line_numbers: true,
        comments: false,
        ..PostSettings::default()
    };
    let g = post(&bracket(), &HaasClassic, &settings, Some(&mini_mill())).unwrap();
    let lines: Vec<&str> = g.lines().collect();
    assert_eq!(lines[..2], ["%", "O1000"]);
    assert_eq!(
        lines[2 + EXPERIMENTAL_NOTICE.len()],
        "N10 G0 G17 G40 G49 G80 G90"
    );
    assert_eq!(*lines.last().unwrap(), "%");
    assert!(lines[lines.len() - 2].ends_with(" M30"), "{g}");
}

#[test]
fn mist_coolant_and_air_blast_are_refused_in_words() {
    for (coolant, message) in [
        (
            Coolant::Mist,
            "Haas pre-NGC has no command for mist coolant; use flood coolant.",
        ),
        (Coolant::Air, "Haas pre-NGC has no command for air blast."),
    ] {
        let mut p = bracket();
        p.operations[1].coolant = coolant;
        assert_eq!(
            post(
                &p,
                &HaasClassic,
                &PostSettings::default(),
                Some(&mini_mill())
            )
            .unwrap_err()
            .message,
            message
        );
    }
}
