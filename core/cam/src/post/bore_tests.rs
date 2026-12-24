// SPDX-License-Identifier: MIT
//! H2c reaming and boring through the posts: G85 and G89 with its dwell
//! where the controller's boring cycles are known (LinuxCNC, Haas), the
//! same motion as moves elsewhere: out at the feed, the dwell as `G4`.
//! Stop Boring is never G86 (user 2026-12-15).

use super::*;
use crate::ops::drill::{BoreOut, DrillOp, drill};
use crate::ops::{Depths, Heights};
use crate::program::ProgramOp;
use crate::tool::Cutting;
use crate::toolpath::Move;

/// Two holes 12 deep at 150 mm/min.
fn boring(out: BoreOut, dwell: f64) -> DrillOp {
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
            spindle_rpm: 400.0,
            feed: 200.0,
            plunge_feed: 150.0,
            ramp_feed: None,
        },
        dwell,
        peck_reduction: 0.0,
        min_peck: 0.0,
        order: Default::default(),
        tap: None,
        bore: Some(out),
    }
}

fn posted(id: &str, o: &DrillOp) -> String {
    let tool = Tool::flat_end_mill(9, 10.0);
    let mut p = Program::new("Bores", 15.0);
    p.operations.push(ProgramOp {
        copy: None,
        name: "Ream".into(),
        tool: tool.clone(),
        spindle_rpm: 400.0,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Off,
        toolpath: drill(o, &tool).unwrap(),
        notes: String::new(),
    });
    let d = dialect(id).unwrap();
    let settings = PostSettings {
        canned_cycles: true,
        ..PostSettings::default()
    };
    post(&p, d.as_ref(), &settings, None).unwrap()
}

#[test]
fn a_reaming_comes_out_at_the_feed() {
    let tool = Tool::flat_end_mill(9, 10.0);
    let path = drill(&boring(BoreOut::Feed, 0.0), &tool).unwrap();
    let lines: Vec<f64> = path
        .moves
        .iter()
        .filter_map(|m| match m {
            Move::Line { to, feed } if *feed == 150.0 => Some(to[2]),
            _ => None,
        })
        .collect();
    assert_eq!(lines, vec![-12.0, 2.0, -12.0, 2.0]);
    assert_eq!(path.cycles[0].kind, CycleKind::Ream);
    // Stop Boring: out fast.
    let stop = drill(&boring(BoreOut::StopSpindle, 0.0), &tool).unwrap();
    assert_eq!(stop.cycles[0].kind, CycleKind::BoreStop);
    assert!(
        stop.moves
            .iter()
            .any(|m| matches!(m, Move::Rapid { to } if *to == [10.0, 0.0, 2.0]))
    );
    let mut pecking = boring(BoreOut::Feed, 0.0);
    pecking.peck = true;
    assert!(drill(&pecking, &tool).is_err());
}

#[test]
fn linuxcnc_writes_g85_and_g89_never_g86() {
    let ream = posted("linuxcnc", &boring(BoreOut::Feed, 0.0));
    assert!(
        ream.contains("G98 G85 X10 Y0 Z-12 R2 F150\nX30 Y0\nG80"),
        "{ream}"
    );
    let bore = posted("linuxcnc", &boring(BoreOut::Feed, 0.5));
    assert!(
        bore.contains("G98 G89 X10 Y0 Z-12 R2 P0.5 F150\nX30 Y0\nG80"),
        "{bore}"
    );
    assert!(!bore.contains("G4 P"), "{bore}");
    // Stop Boring is never G86 (user 2026-12-15): its moves, on every
    // controller.
    for dialect in ["linuxcnc", "haas_pre_ngc"] {
        for dwell in [0.0, 0.2] {
            let stop = posted(dialect, &boring(BoreOut::StopSpindle, dwell));
            assert!(!stop.contains("G86"), "{stop}");
            assert!(stop.contains("G1 Z-12"), "{stop}");
        }
    }
}

#[test]
fn haas_writes_the_boring_cycles() {
    let ream = posted("haas_pre_ngc", &boring(BoreOut::Feed, 0.0));
    assert!(ream.contains("G85 X10. Y0. Z-12. R2. F150."), "{ream}");
    let bore = posted("haas_pre_ngc", &boring(BoreOut::Feed, 1.0));
    assert!(bore.contains("G89 X10. Y0. Z-12. R2. P1. F150."), "{bore}");
}

#[test]
fn elsewhere_the_same_motion_as_moves() {
    for id in ["grbl", "mach4", "mach3", "grblhal"] {
        let text = posted(id, &boring(BoreOut::Feed, 0.5));
        assert!(
            !text.contains("G85") && !text.contains("G89"),
            "{id}: {text}"
        );
        // Down, the dwell, out at the feed, at both holes.
        assert_eq!(text.matches("G4 P0.5").count(), 2, "{id}: {text}");
        let downs = text
            .lines()
            .filter(|l| l.starts_with("G1") && l.contains("Z-12"))
            .count();
        let outs = text
            .lines()
            .filter(|l| l.starts_with("G1") && l.contains("Z2"))
            .count();
        assert_eq!((downs, outs), (2, 2), "{id}: {text}");
    }
}
