// SPDX-License-Identifier: MIT
//! The MASSO G3 post (mitcad#5414) in exact G-code: a manual change and
//! the controller's changer, millimetres and inches, the spin-up dwell in
//! milliseconds, canned cycles on and off (G81, G82 with its dwell in
//! milliseconds, G83, G73), the coolant kinds, another work offset, the
//! park, and what the controller has no command for refused in words.

use super::*;
use crate::machine::{Bounds, Spindle};
use crate::ops::drill::{DrillOp, drill};
use crate::ops::{Depths, Heights};
use crate::program::ProgramOp;
use crate::tool::Cutting;

/// The notice every program starts with, in parentheses.
fn notice() -> String {
    EXPERIMENTAL_NOTICE
        .iter()
        .map(|l| format!("({l})"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A router on the MASSO G3 with `changer`, a 2 s spin-up and a park
/// position.
fn router(changer: ToolChanger) -> Machine {
    Machine {
        name: "Router".into(),
        controller: "masso".into(),
        travel: Bounds {
            min: [0.0, 0.0, -150.0],
            max: [800.0, 800.0, 0.0],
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

fn masso() -> Box<dyn PostProcessor> {
    dialect("masso").expect("the MASSO G3 dialect")
}

#[test]
fn masso_is_listed_with_its_label_and_file_type() {
    let d = masso();
    assert_eq!(d.label(), "MASSO G3");
    assert_eq!(d.extension(), "nc");
    assert_eq!(d.comment_style(), CommentStyle::Parentheses);
    assert_eq!(d.canned_cycles(), CycleStyle::Modal);
    assert!(!d.tool_length_offset());
    assert!(!d.preloads_next_tool());
    assert!(!d.rises_in_machine_coordinates());
    assert_eq!(d.straight_reposition_feed(None), None);
}

#[test]
fn a_manual_change_in_millimetres_is_written_whole() {
    let g = post(
        &super::tests::program(),
        masso().as_ref(),
        &PostSettings::default(),
        None,
    )
    .unwrap();
    let expected = format!(
        "\
{}
(Bracket)
(T1 6 mm flat end mill, D6 mm)
(T2 3 mm flat end mill, D3 mm)
G90 G94 G17
G21
G54
G0 Z15
(Contour 1)
T1 M6
G0 Z15
S18000 M3
G0 X10 Y0
G0 Z5
G1 Z-2 F300
G3 X-10 Y0 I-10 J0 F1000
G3 X10 Y0 I10 J0
G1 X20
G0 Z15
(Drill)
M5
T2 M6
G0 Z15
S10000 M3
M8
G0 X5 Y5
G0 Z2
G1 Z-5 F200
G0 Z15
M5
M9
M30
",
        notice()
    );
    assert_eq!(g, expected);
}

#[test]
fn the_controllers_changer_with_a_spin_up_and_a_park_in_inches() {
    let settings = PostSettings {
        units: Units::Inches,
        ..PostSettings::default()
    };
    let m = router(ToolChanger::Controller);
    let g = post(
        &super::tests::program(),
        masso().as_ref(),
        &settings,
        Some(&m),
    )
    .unwrap();
    let expected = format!(
        "\
{}
(Bracket)
(T1 6 mm flat end mill, D6 mm)
(T2 3 mm flat end mill, D3 mm)
G90 G94 G17
G20
G54
G0 Z0.5906
(Contour 1)
T1 M6
G0 Z0.5906
S18000 M3
G4 P2000
G0 X0.3937 Y0
G0 Z0.1969
G1 Z-0.0787 F11.81
G3 X-0.3937 Y0 I-0.3937 J0 F39.37
G3 X0.3937 Y0 I0.3937 J0
G1 X0.7874
G0 Z0.5906
(Drill)
M5
T2 M6
G0 Z0.5906
S10000 M3
G4 P2000
M8
G0 X0.1969 Y0.1969
G0 Z0.0787
G1 Z-0.1969 F7.87
G0 Z0.5906
M5
M9
G53 G0 Z-0.0787
G53 G0 X0.1969 Y31.1024
M30
",
        notice()
    );
    assert_eq!(g, expected);
    // A manual change writes the same lines: MASSO's M6 stops for the
    // operator by itself.
    let manual = post(
        &super::tests::program(),
        masso().as_ref(),
        &settings,
        Some(&router(ToolChanger::Manual)),
    )
    .unwrap();
    assert_eq!(manual, expected);
}

#[test]
fn no_length_offset_is_written_even_when_asked() {
    // The length comes with M6; G43 and G49 are not MASSO codes.
    let plain = post(
        &super::tests::program(),
        masso().as_ref(),
        &PostSettings::default(),
        None,
    )
    .unwrap();
    let asked = post(
        &super::tests::program(),
        masso().as_ref(),
        &PostSettings {
            tool_length_offset: Some(true),
            ..PostSettings::default()
        },
        None,
    )
    .unwrap();
    assert_eq!(asked, plain);
    assert!(!plain.contains("G43") && !plain.contains("G49"), "{plain}");
}

fn drill_op(peck: bool, chip_break: bool, dwell: f64) -> DrillOp {
    DrillOp {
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
        peck,
        chip_break,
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
    }
}

fn holes(o: &DrillOp, cycles: bool) -> String {
    let tool = Tool::flat_end_mill(4, 5.0);
    let mut p = Program::new("Holes", 15.0);
    p.operations.push(ProgramOp {
        copy: None,
        name: "Drill".into(),
        tool: tool.clone(),
        spindle_rpm: 3000.0,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Off,
        toolpath: drill(o, &tool).unwrap(),
        notes: String::new(),
    });
    let settings = PostSettings {
        canned_cycles: cycles,
        ..PostSettings::default()
    };
    post(&p, masso().as_ref(), &settings, None).unwrap()
}

#[test]
fn canned_cycles_are_written_modally_with_the_dwell_in_milliseconds() {
    let plain = holes(&drill_op(false, false, 0.0), true);
    assert!(
        plain.contains("\nG98 G81 X10 Y0 Z-9 R2 F150\nX30 Y0\nG80\n"),
        "{plain}"
    );
    let dwell = holes(&drill_op(false, false, 0.5), true);
    assert!(
        dwell.contains("\nG98 G82 X10 Y0 Z-9 R2 P500 F150\nX30 Y0\nG80\n"),
        "{dwell}"
    );
    assert!(!dwell.contains("G4 "), "{dwell}");
    let peck = holes(&drill_op(true, false, 0.0), true);
    assert!(
        peck.contains("\nG98 G83 X10 Y0 Z-9 R2 Q3 F150\nX30 Y0\nG80\n"),
        "{peck}"
    );
    let chip_break = holes(&drill_op(true, true, 0.0), true);
    assert!(
        chip_break.contains("\nG98 G73 X10 Y0 Z-9 R2 Q3 F150\nX30 Y0\nG80\n"),
        "{chip_break}"
    );
}

#[test]
fn without_canned_cycles_the_moves_and_a_dwell_in_milliseconds() {
    let text = holes(&drill_op(false, false, 0.5), false);
    assert!(
        !text.contains("G8") && !text.contains("G98") && !text.contains("G73"),
        "{text}"
    );
    let lines: Vec<&str> = text.lines().collect();
    let bottoms: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.starts_with("G1 Z-9"))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(bottoms.len(), 2, "{text}");
    for i in bottoms {
        assert_eq!(lines[i + 1], "G4 P500", "{text}");
    }
}

#[test]
fn mist_and_flood_coolant_and_air_blast_refused_in_words() {
    for (coolant, code) in [(Coolant::Flood, "M8"), (Coolant::Mist, "M7")] {
        let mut p = super::tests::program();
        p.operations[1].coolant = coolant;
        let g = post(&p, masso().as_ref(), &PostSettings::default(), None).unwrap();
        assert!(
            g.contains(&format!("\nS10000 M3\n{code}\nG0 X5 Y5\n")),
            "{coolant:?}: {g}"
        );
        assert!(g.contains("\nM5\nM9\nM30\n"), "{coolant:?}: {g}");
    }
    let mut p = super::tests::program();
    p.operations[1].coolant = Coolant::Air;
    let e = post(&p, masso().as_ref(), &PostSettings::default(), None).unwrap_err();
    assert_eq!(e.message, "MASSO G3 has no command for air blast.");
}

#[test]
fn another_work_offset_and_a_counter_clockwise_spindle() {
    let mut p = super::tests::program();
    p.work_offset = 3;
    p.operations[0].spindle = SpindleDirection::Ccw;
    let g = post(&p, masso().as_ref(), &PostSettings::default(), None).unwrap();
    assert!(g.contains("\nG90 G94 G17\nG21\nG56\nG0 Z15\n"), "{g}");
    assert!(g.contains("\nT1 M6\nG0 Z15\nS18000 M4\n"), "{g}");
    assert!(!g.contains("G54"), "{g}");
    // A pattern's copy in a work offset of its own (PT1).
    assert_eq!(masso().work_offset_change(4).as_deref(), Some("G57"));
}

#[test]
fn a_tool_number_outside_1_to_100_is_refused_in_words() {
    for number in [0, 101] {
        let mut p = super::tests::program();
        p.operations[1].tool = Tool::flat_end_mill(number, 3.0);
        for changer in [ToolChanger::Manual, ToolChanger::Controller] {
            let e = post(
                &p,
                masso().as_ref(),
                &PostSettings::default(),
                Some(&router(changer)),
            )
            .unwrap_err();
            assert_eq!(
                e.message,
                "MASSO G3 takes tools 1 to 100 in its spindle; give 3 mm flat end mill a number \
                 from 1 to 100."
            );
        }
    }
    let mut p = super::tests::program();
    p.operations[1].tool = Tool::flat_end_mill(100, 3.0);
    let g = post(&p, masso().as_ref(), &PostSettings::default(), None).unwrap();
    assert!(g.contains("\nT100 M6\n"), "{g}");
}
