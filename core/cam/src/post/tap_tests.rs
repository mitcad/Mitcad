// SPDX-License-Identifier: MIT
//! H2b tapping through the posts: LinuxCNC's rigid `G33.1` and floating
//! `G84` / `G74`, Haas's and Mach4's cycles, the refusals where a
//! controller can't tap or the spindle turns the wrong way, and a tap
//! never written as plain moves.

use super::*;
use crate::ops::drill::{DrillOp, Tapping as Tap, drill};
use crate::ops::{Depths, Heights};
use crate::program::ProgramOp;
use crate::tool::Cutting;
use crate::toolpath::Move;

/// Two M8 x 1.25 holes, 12 deep, at 300 rpm.
fn tapping(left_hand: bool, rigid: bool, dwell: f64) -> DrillOp {
    DrillOp {
        points: vec![[10.0, 0.0], [30.0, 0.0]],
        depths: Depths {
            top: 0.0,
            bottom: -12.0,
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
            spindle_rpm: 300.0,
            feed: 200.0,
            plunge_feed: 150.0,
            ramp_feed: None,
        },
        dwell,
        peck_reduction: 0.0,
        min_peck: 0.0,
        order: Default::default(),
        tap: Some(Tap {
            pitch: 1.25,
            left_hand,
            rigid,
        }),
        bore: None,
    }
}

fn program_of(o: &DrillOp, spindle: SpindleDirection) -> Program {
    let tool = Tool::flat_end_mill(7, 6.8);
    let mut p = Program::new("Taps", 15.0);
    p.operations.push(ProgramOp {
        copy: None,
        name: "Tap M8".into(),
        tool: tool.clone(),
        spindle_rpm: 300.0,
        spindle,
        coolant: Coolant::Off,
        toolpath: drill(o, &tool).unwrap(),
        notes: String::new(),
    });
    p
}

fn posting(
    id: &str,
    o: &DrillOp,
    spindle: SpindleDirection,
    cycles: bool,
) -> Result<String, CamError> {
    let d = dialect(id).unwrap();
    let settings = PostSettings {
        canned_cycles: cycles,
        ..PostSettings::default()
    };
    post(&program_of(o, spindle), d.as_ref(), &settings, None)
}

fn posted(id: &str, o: &DrillOp, spindle: SpindleDirection) -> String {
    posting(id, o, spindle, true).unwrap()
}

#[test]
fn a_tapping_goes_in_and_out_at_the_speed_times_the_pitch() {
    let tool = Tool::flat_end_mill(7, 6.8);
    let path = drill(&tapping(false, true, 0.0), &tool).unwrap();
    let feeds: Vec<(f64, f64)> = path
        .moves
        .iter()
        .filter_map(|m| match m {
            Move::Line { to, feed } => Some((to[2], *feed)),
            _ => None,
        })
        .collect();
    // Down to the bottom and back to the retract height, at each hole, at
    // 300 rpm x 1.25 mm.
    assert_eq!(
        feeds,
        vec![(-12.0, 375.0), (2.0, 375.0), (-12.0, 375.0), (2.0, 375.0)]
    );
    let c = &path.cycles[0];
    assert_eq!(
        (c.kind, c.pitch, c.rigid, c.feed),
        (CycleKind::Tap, 1.25, true, 375.0)
    );
    // Left hand: G74's kind; never pecks.
    let left = drill(&tapping(true, true, 0.0), &tool).unwrap();
    assert_eq!(left.cycles[0].kind, CycleKind::TapLeft);
    let mut pecking = tapping(false, true, 0.0);
    pecking.peck = true;
    assert!(drill(&pecking, &tool).is_err());
}

#[test]
fn linuxcnc_taps_rigid_with_g33_1_at_each_hole() {
    let text = posted("linuxcnc", &tapping(false, true, 0.0), SpindleDirection::Cw);
    assert!(text.contains("M3"), "{text}");
    assert!(
        text.contains("G0 X10 Y0 Z2\nG33.1 Z-12 K1.25\nG0 X10 Y0 Z10\nG0 X30 Y0 Z10\nG0 X30 Y0 Z2\nG33.1 Z-12 K1.25\n"),
        "{text}"
    );
    // The tap's own moves are never written as feeds.
    assert!(
        !text.contains("G1 X10 Y0 Z-12") && !text.contains("G1 Z-12"),
        "{text}"
    );
    assert!(!text.contains("G84"), "{text}");
}

#[test]
fn linuxcnc_taps_a_floating_holder_with_g84_and_its_dwell() {
    let text = posted(
        "linuxcnc",
        &tapping(false, false, 0.3),
        SpindleDirection::Cw,
    );
    assert!(
        text.contains("G98 G84 X10 Y0 Z-12 R2 P0.3 F375\nX30 Y0\nG80"),
        "{text}"
    );
    let left = posted(
        "linuxcnc",
        &tapping(true, false, 0.3),
        SpindleDirection::Ccw,
    );
    assert!(
        left.contains("M4") && left.contains("G98 G74 X10 Y0 Z-12 R2 P0.3 F375"),
        "{left}"
    );
}

#[test]
fn a_left_hand_rigid_tap_goes_in_counter_clockwise() {
    let text = posted("linuxcnc", &tapping(true, true, 0.0), SpindleDirection::Ccw);
    assert!(
        text.contains("M4") && text.contains("G33.1 Z-12 K1.25"),
        "{text}"
    );
    assert!(!text.contains("M3"), "{text}");
}

#[test]
fn haas_and_mach4_write_g84() {
    let haas = posted(
        "haas_pre_ngc",
        &tapping(false, true, 0.0),
        SpindleDirection::Cw,
    );
    assert!(haas.contains("G84 X10. Y0. Z-12. R2. F375."), "{haas}");
    let mach4 = posted("mach4", &tapping(false, false, 0.0), SpindleDirection::Cw);
    assert!(
        mach4.contains("G84 X10. Y0. Z-12. R2. F375.") || mach4.contains("G84 X10 Y0 Z-12 R2 F375"),
        "{mach4}"
    );
}

#[test]
fn controllers_that_cant_tap_refuse_in_words() {
    for id in [
        "mach3",
        "grbl",
        "grblhal",
        "estlcam",
        "carvera",
        "carvera_air",
        "reprapfirmware",
        "millenniumos",
    ] {
        let d = dialect(id).unwrap();
        let e = post(
            &program_of(&tapping(false, false, 0.0), SpindleDirection::Cw),
            d.as_ref(),
            &PostSettings::default(),
            None,
        )
        .unwrap_err();
        assert!(
            e.to_string().contains("never written as plain"),
            "{id}: {e}"
        );
    }
    // Mach4 floating only: rigid refused, with the way out.
    let e = posting(
        "mach4",
        &tapping(false, true, 0.0),
        SpindleDirection::Cw,
        true,
    )
    .unwrap_err();
    assert!(e.to_string().contains("untick Rigid Tapping"), "{e}");
}

#[test]
fn the_spindle_must_turn_the_taps_way() {
    let e = posting(
        "linuxcnc",
        &tapping(false, true, 0.0),
        SpindleDirection::Ccw,
        true,
    )
    .unwrap_err();
    assert!(
        e.to_string()
            .contains("right-hand tap goes in with the spindle turning clockwise"),
        "{e}"
    );
    let e = posting(
        "haas_pre_ngc",
        &tapping(true, true, 0.0),
        SpindleDirection::Cw,
        true,
    )
    .unwrap_err();
    assert!(e.to_string().contains("counter-clockwise"), "{e}");
}

#[test]
fn a_tap_is_its_cycle_even_with_canned_cycles_off() {
    let text = posting(
        "linuxcnc",
        &tapping(false, false, 0.2),
        SpindleDirection::Cw,
        false,
    )
    .unwrap();
    assert!(text.contains("G84 X10 Y0 Z-12 R2 P0.2 F375"), "{text}");
    let rigid = posting(
        "linuxcnc",
        &tapping(false, true, 0.0),
        SpindleDirection::Cw,
        false,
    )
    .unwrap();
    assert!(rigid.contains("G33.1 Z-12 K1.25"), "{rigid}");
}

/// The feed is the written speed's: 300.4 rpm is written S300, so the feed
/// is 300 turns of the pitch, or the tap is pulled out of its thread.
#[test]
fn the_feed_is_that_of_the_speed_written() {
    let tool = Tool::flat_end_mill(7, 6.8);
    let mut o = tapping(false, false, 0.0);
    o.cutting.spindle_rpm = 300.4;
    assert_eq!(drill(&o, &tool).unwrap().cycles[0].feed, 375.0);
    o.cutting.spindle_rpm = 0.4;
    assert!(drill(&o, &tool).is_err());
}

/// In inches a pitch has six decimals, as four make 0.015 mm in 20 mm of an
/// M6 thread.
#[test]
fn a_pitch_keeps_its_decimals_in_inches() {
    let mut o = tapping(false, true, 0.0);
    o.tap = Some(Tap {
        pitch: 1.0,
        left_hand: false,
        rigid: true,
    });
    let settings = PostSettings {
        units: Units::Inches,
        ..PostSettings::default()
    };
    let program = program_of(&o, SpindleDirection::Cw);
    let text = post(
        &program,
        dialect("linuxcnc").unwrap().as_ref(),
        &settings,
        None,
    )
    .unwrap();
    assert!(text.contains(" K0.03937\n"), "{text}");
    o.tap = Some(Tap {
        pitch: 1.25,
        left_hand: false,
        rigid: true,
    });
    let program = program_of(&o, SpindleDirection::Cw);
    let text = post(
        &program,
        dialect("linuxcnc").unwrap().as_ref(),
        &settings,
        None,
    )
    .unwrap();
    assert!(text.contains(" K0.049213\n"), "{text}");
}

/// G33.1 gives no feed: the next cut at the tapping's own feed writes it.
#[test]
fn the_feed_after_a_rigid_tapping_is_written() {
    let o = tapping(false, true, 0.0);
    let mut p = program_of(&o, SpindleDirection::Cw);
    let mut path = crate::toolpath::PathBuilder::new();
    path.rapid([50.0, 0.0, 10.0]);
    path.line([50.0, 0.0, -1.0], 375.0);
    path.rapid([50.0, 0.0, 10.0]);
    p.operations.push(ProgramOp {
        name: "Next".into(),
        toolpath: path.finish(),
        ..p.operations[0].clone()
    });
    let text = post(
        &p,
        dialect("linuxcnc").unwrap().as_ref(),
        &PostSettings::default(),
        None,
    )
    .unwrap();
    assert!(text.contains("Z-1 F375"), "{text}");
}

/// A block in one way between three holes: every way goes over the
/// Clearance Height, as one cycle has one height; they were mixed, which no
/// cycle can say, and the tapping was refused.
#[test]
fn a_block_in_one_way_takes_every_way_over_it() {
    use crate::ops::drill::{HopCheck, drill_with};
    use crate::spindle::SpindleModel;
    let tool = Tool::flat_end_mill(7, 6.8);
    let mut o = tapping(false, false, 0.0);
    o.points = vec![[10.0, 0.0], [30.0, 0.0], [50.0, 0.0], [70.0, 0.0]];
    let wall = |x: f64| vec![[[x, -5.0, 5.0], [x, 5.0, 5.0], [x + 1.0, 0.0, 5.0]]];
    let model = SpindleModel::default();
    let check = HopCheck::new(wall(40.0), &model, &tool);
    let mut p = program_of(&o, SpindleDirection::Cw);
    p.operations[0].toolpath = drill_with(&o, &tool, Some(&check)).unwrap();
    let settings = PostSettings::default();
    let text = post(
        &p,
        dialect("haas_pre_ngc").unwrap().as_ref(),
        &settings,
        None,
    )
    .unwrap();
    assert!(text.contains("G98 G84") && !text.contains("G99"), "{text}");
    // Out of the way: along the Retract Height.
    let check = HopCheck::new(wall(400.0), &model, &tool);
    p.operations[0].toolpath = drill_with(&o, &tool, Some(&check)).unwrap();
    let text = post(
        &p,
        dialect("haas_pre_ngc").unwrap().as_ref(),
        &settings,
        None,
    )
    .unwrap();
    assert!(text.contains("G99 G84"), "{text}");
}
