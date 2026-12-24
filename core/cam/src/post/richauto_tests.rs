// SPDX-License-Identifier: MIT
//! The RichAuto DSP post (mitcad#6457) in exact G-code: one tool put in by
//! hand with G54, a safe height of 15 mm and millimeters, the controller's
//! changer and a rack, whole turns and helices, drilling as moves with its
//! dwell in milliseconds, another work offset, and what the controller has
//! no command for refused in words before anything is written. The golden
//! files: `golden/richauto_dsp-mm.cnc` (the controller's changer) and
//! `-peck.cnc`, compared by `tests.rs`.

use std::collections::BTreeMap;

use super::*;
use crate::gcode::{GcodeReader, Motion};
use crate::machine::{Bounds, Spindle};
use crate::ops::drill::{DrillOp, drill};
use crate::ops::{Depths, Heights};
use crate::program::ProgramOp;
use crate::tool::Cutting;
use crate::toolpath::Toolpath;

/// A router on the RichAuto DSP with `changer`, a 2 s spin-up and a park
/// position.
fn router(changer: ToolChanger) -> Machine {
    Machine {
        name: "Router".into(),
        controller: "richauto_dsp".into(),
        travel: Bounds {
            min: [0.0, 0.0, -150.0],
            max: [1300.0, 2500.0, 0.0],
        },
        spindle: Spindle {
            min_rpm: 8000.0,
            max_rpm: 24000.0,
            spin_up_seconds: 2.0,
            nose_diameter: 40.0,
            nose_length: 60.0,
            power_kw: None,
        },
        max_feed: 5000.0,
        rapid_feed: 8000.0,
        rigidity: None,
        zones: vec![],
        tool_changer: changer,
        park: Some([5.0, 790.0, -2.0]),
        table: None,
        lathe: None,
        tool_change_z: None,
        acceleration: None,
        corner_tolerance: None,
    }
}

/// A rack with a slot for tool 1 only.
fn rack() -> ToolChanger {
    ToolChanger::Macro(MacroChanger {
        slots: vec![RackSlot {
            tool: 1,
            position: [20.0, 780.0, -90.0],
        }],
        safe_z: -5.0,
        unload: vec!["M210 (put T{tool} away)".into()],
        load: vec!["M211 (take T{tool})".into()],
    })
}

fn richauto() -> Box<dyn PostProcessor> {
    dialect("richauto_dsp").expect("the RichAuto DSP dialect")
}

fn write_mm(p: &Program, m: Option<&Machine>) -> Result<String, String> {
    post(p, richauto().as_ref(), &PostSettings::default(), m).map_err(|e| e.message)
}

/// The shared program's first operation alone.
fn one_tool() -> Program {
    let mut p = super::tests::program();
    p.operations.truncate(1);
    p
}

/// One operation with `moves`.
fn moves(moves: Vec<Move>) -> Program {
    let mut p = one_tool();
    p.operations[0].toolpath = Toolpath {
        moves,
        ..Toolpath::default()
    };
    p
}

#[test]
fn richauto_dsp_is_listed_with_its_label_and_file_type() {
    let d = richauto();
    assert_eq!(d.label(), "RichAuto DSP");
    assert_eq!(d.extension(), "cnc");
    assert_eq!(d.comment_style(), CommentStyle::Parentheses);
    assert_eq!(d.canned_cycles(), CycleStyle::None);
    assert!(d.supports_arcs() && !d.full_circles() && !d.helical_arcs());
    assert!(!d.takes_inches() && !d.stops_for_operator());
    assert!(!d.tool_length_offset() && !d.preloads_next_tool());
    assert!(!d.rises_in_machine_coordinates());
    assert_eq!(d.straight_reposition_feed(None), None);
    // The other milling dialects take what they took.
    for other in dialects().iter().filter(|o| o.id() != "richauto_dsp") {
        assert!(
            other.takes_inches() && other.stops_for_operator() && other.helical_arcs(),
            "{}",
            other.id()
        );
    }
}

/// G54, a safe height of 15 mm and millimeters: one tool put in by hand,
/// the spin-up in milliseconds, the park named but not written.
#[test]
fn one_tool_by_hand_is_written_whole() {
    let g = write_mm(&one_tool(), Some(&router(ToolChanger::Manual))).unwrap();
    let expected = "\
(WARNING: MitCad CAM is highly experimental.)
(Treat this machine code with caution. Check every toolpath)
(in a simulator, then run it first without stock, at a low)
(feed, with a hand on the emergency stop, before cutting.)
(Bracket)
(T1 6 mm flat end mill, D6 mm)
(Set the controller's G Code Setup to read F, S, T and)
(G54, with AbsCntr Off, before running this program.)
G90 G17
G21
G54
G0 Z15
(Contour 1)
(Tool 1: 6 mm flat end mill)
G0 Z15
M03 S18000
G04 P2000
G0 X10 Y0
G0 Z5
G1 Z-2 F300
G3 X-10 Y0 I-10 J0 F1000
G3 X10 Y0 I10 J0
G1 X20
G0 Z15
M05
(The machine's park position is not written: RichAuto DSP has no move in machine coordinates.)
M30
";
    assert_eq!(g, expected);
    // How to set the controller is written with comments off too.
    let quiet = PostSettings {
        comments: false,
        ..PostSettings::default()
    };
    let g = post(&one_tool(), richauto().as_ref(), &quiet, None).unwrap();
    assert!(
        g.contains(
            "\n(Set the controller's G Code Setup to read F, S, T and)\n(G54, with AbsCntr Off, \
             before running this program.)\nG90 G17\nG21\nG54\nG0 Z15\nG0 Z15\nM03 S18000\n"
        ),
        "{g}"
    );
    assert!(!g.contains("Tool 1"), "{g}");
}

/// Only codes of the manufacturer's list, whatever the setup asks for.
#[test]
fn only_listed_codes_are_written() {
    let listed = [
        "G0", "G1", "G2", "G3", "G04", "G17", "G21", "G54", "G90", "M03", "M04", "M05", "M08",
        "M09", "M30",
    ];
    for canned_cycles in [false, true] {
        for tool_length_offset in [None, Some(true)] {
            let settings = PostSettings {
                canned_cycles,
                tool_length_offset,
                ..PostSettings::default()
            };
            let mut p = super::tests::program();
            p.operations.push(drill_program(0.5).operations.remove(0));
            let m = router(ToolChanger::Controller);
            let g = post(&p, richauto().as_ref(), &settings, Some(&m)).unwrap();
            for line in g.lines().filter(|l| !l.starts_with('(')) {
                for word in line.split(' ').filter(|w| w.starts_with(['G', 'M'])) {
                    assert!(listed.contains(&word), "{word}: {g}");
                }
            }
        }
    }
}

#[test]
fn a_second_tool_needs_a_changer_and_is_refused_by_hand() {
    let p = super::tests::program();
    let refusal = "RichAuto DSP cannot stop a program for a tool change by hand: post the \
                   operations of each tool as a program of their own.";
    assert_eq!(write_mm(&p, None).unwrap_err(), refusal);
    assert_eq!(
        write_mm(&p, Some(&router(ToolChanger::Manual))).unwrap_err(),
        refusal
    );
    // The controller's changer: the T word alone, the spindle stopped.
    let g = write_mm(&p, Some(&router(ToolChanger::Controller))).unwrap();
    assert!(g.contains("\n(Contour 1)\nT1\nG0 Z15\nM03 S18000\n"), "{g}");
    assert!(
        g.contains("\nG0 Z15\n(Drill)\nM05\nT2\nG0 Z15\nM03 S10000\nG04 P2000\nM08\n"),
        "{g}"
    );
    // A rack: its own lines for a tool with a slot, refused for one
    // without.
    let g = write_mm(&one_tool(), Some(&router(rack()))).unwrap();
    assert!(g.contains("\nM211 (take T1)\n"), "{g}");
    assert_eq!(write_mm(&p, Some(&router(rack()))).unwrap_err(), refusal);
    // Two operations with one tool: no change between them.
    let mut same = super::tests::program();
    same.operations[1].tool = same.operations[0].tool.clone();
    let g = write_mm(&same, None).unwrap();
    assert_eq!(g.matches("(Tool 1: ").count(), 1, "{g}");
    // Tools are numbered from 1.
    let mut zero = one_tool();
    zero.operations[0].tool.number = 0;
    assert_eq!(
        write_mm(&zero, None).unwrap_err(),
        "RichAuto DSP numbers its tools from 1; give 6 mm flat end mill another number."
    );
}

#[test]
fn inches_mist_and_air_and_offsets_within_a_program_are_refused_in_words() {
    let inches = PostSettings {
        units: Units::Inches,
        ..PostSettings::default()
    };
    assert_eq!(
        post(&one_tool(), richauto().as_ref(), &inches, None)
            .unwrap_err()
            .message,
        "RichAuto DSP takes programs in millimeters only: choose Millimeters as the program's \
         units."
    );
    for (coolant, refusal) in [
        (
            Coolant::Mist,
            "RichAuto DSP has no command for mist coolant; use flood coolant.",
        ),
        (Coolant::Air, "RichAuto DSP has no command for air blast."),
    ] {
        let mut p = one_tool();
        p.operations[0].coolant = coolant;
        assert_eq!(write_mm(&p, None).unwrap_err(), refusal);
    }
    let mut p = one_tool();
    p.operations[0].coolant = Coolant::Flood;
    let g = write_mm(&p, None).unwrap();
    assert!(g.contains("\nM03 S18000\nM08\n"), "{g}");
    assert!(g.ends_with("\nM05\nM09\nM30\n"), "{g}");
    assert_eq!(richauto().work_offset_change(2), None);
    assert!(richauto().manual_control().is_none());
}

#[test]
fn another_work_offset_and_a_counter_clockwise_spindle() {
    let mut p = one_tool();
    p.work_offset = 3;
    p.operations[0].spindle = SpindleDirection::Ccw;
    let g = write_mm(&p, None).unwrap();
    assert!(g.contains("\nG90 G17\nG21\nG56\nG0 Z15\n"), "{g}");
    assert!(g.contains("\nM04 S18000\n"), "{g}");
}

/// A whole turn is two half turns; a turn that goes down is short lines on
/// the same helix, each within the arc tolerance.
#[test]
fn a_whole_turn_is_two_arcs_and_a_helix_is_short_lines() {
    let turn = |z: f64| Move::Arc {
        to: [10.0, 0.0, z],
        center: [0.0, 0.0],
        ccw: true,
        feed: 1000.0,
    };
    let down = |z: f64| Move::Line {
        to: [10.0, 0.0, z],
        feed: 300.0,
    };
    let above = Move::Rapid {
        to: [10.0, 0.0, 5.0],
    };
    let up = Move::Rapid {
        to: [10.0, 0.0, 15.0],
    };
    let flat = write_mm(&moves(vec![above, down(-1.0), turn(-1.0), up]), None).unwrap();
    assert!(
        flat.contains("\nG1 Z-1 F300\nG3 X-10 Y0 I-10 J0 F1000\nG3 X10 Y0 I10 J0\nG0 Z15\n"),
        "{flat}"
    );
    let helix = write_mm(&moves(vec![above, down(0.0), turn(-1.0), up]), None).unwrap();
    assert!(
        !helix.contains("\nG2 ") && !helix.contains("\nG3 "),
        "{helix}"
    );
    let mut reader = GcodeReader::new(
        [Some([0.0; 3]), None, None, None, None, None],
        BTreeMap::new(),
    );
    let read = reader.read(&helix).unwrap();
    let cuts: Vec<(P3, P3)> = read
        .iter()
        .filter(|m| m.motion == Motion::Feed && m.feed == Some(1000.0))
        .map(|m| m.ends().unwrap())
        .collect();
    assert!(cuts.len() > 20, "{helix}");
    let tolerance = PostSettings::default().arc_tolerance;
    for (from, to) in &cuts {
        assert!(to[2] < from[2] + 1e-9, "goes up: {helix}");
        assert!((to[0].hypot(to[1]) - 10.0).abs() < 0.001, "{to:?}");
        let middle = [(from[0] + to[0]) / 2.0, (from[1] + to[1]) / 2.0];
        assert!(
            middle[0].hypot(middle[1]) > 10.0 - tolerance - 0.001,
            "{from:?} {to:?}"
        );
    }
    let last = cuts.last().unwrap().1;
    assert!((0..3).all(|k| (last[k] - [10.0, 0.0, -1.0][k]).abs() < 1e-9));
}

/// Two holes with `dwell` seconds at the bottom, drilled with tool 4.
fn drill_program(dwell: f64) -> Program {
    let tool = Tool::flat_end_mill(4, 5.0);
    let op = DrillOp {
        points: vec![[10.0, 0.0], [30.0, 0.0]],
        depths: Depths {
            top: 0.0,
            bottom: -9.0,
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
            spindle_rpm: 3000.0,
            feed: 200.0,
            plunge_feed: 150.0,
            ramp_feed: None,
        },
        dwell,
        peck_reduction: 0.0,
        min_peck: 1.0,
        order: Default::default(),
        tap: None,
        bore: None,
    };
    let mut p = Program::new("Holes", 15.0);
    p.operations.push(ProgramOp {
        copy: None,
        name: "Drill".into(),
        tool: tool.clone(),
        spindle_rpm: 3000.0,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Off,
        toolpath: drill(&op, &tool).unwrap(),
        notes: String::new(),
    });
    p
}

#[test]
fn drilling_is_moves_and_its_dwell_milliseconds_also_with_canned_cycles_on() {
    let p = drill_program(0.5);
    let plain = write_mm(&p, None).unwrap();
    let cycles = PostSettings {
        canned_cycles: true,
        ..PostSettings::default()
    };
    assert_eq!(post(&p, richauto().as_ref(), &cycles, None).unwrap(), plain);
    let lines: Vec<&str> = plain.lines().collect();
    let bottoms: Vec<usize> = (0..lines.len())
        .filter(|&i| lines[i].starts_with("G1 Z-9"))
        .collect();
    assert_eq!(bottoms.len(), 2, "{plain}");
    for i in bottoms {
        assert_eq!(lines[i + 1], "G04 P500", "{plain}");
        assert!(lines[i + 2].starts_with("G0 Z"), "{plain}");
    }
}
