// SPDX-License-Identifier: MIT
//! H2a drilling cycles through the posts: G82 with its dwell where the
//! controller writes modal cycles, the dwell as `G4` after the moves
//! where it doesn't (or where the cycle can't be written), and pecks of
//! differing depths always as moves.

use super::*;
use crate::ops::drill::{DrillOp, drill, reduced_levels};
use crate::ops::{Depths, Heights};
use crate::program::ProgramOp;
use crate::tool::Cutting;

fn op(peck: bool, dwell: f64, reduction: f64) -> DrillOp {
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
        chip_break: false,
        canned_cycle: true,
        cutting: Cutting {
            spindle_rpm: 3000.0,
            feed: 200.0,
            plunge_feed: 150.0,
        },
        dwell,
        peck_reduction: reduction,
        min_peck: 1.0,
    }
}

fn program_of(o: &DrillOp) -> Program {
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
    });
    p
}

fn posted(id: &str, o: &DrillOp, cycles: bool) -> String {
    let d = dialect(id).unwrap();
    let settings = PostSettings {
        canned_cycles: cycles,
        ..PostSettings::default()
    };
    post(&program_of(o), d.as_ref(), &settings, None).unwrap()
}

#[test]
fn a_dwell_is_g82_with_its_seconds_where_the_controller_has_cycles() {
    let text = posted("linuxcnc", &op(false, 0.5, 0.0), true);
    assert!(
        text.contains("G98 G82 X10 Y0 Z-9 R2 P0.5 F150\nX30 Y0\nG80"),
        "{text}"
    );
    assert!(!text.contains("G4 P"), "{text}");
    // Haas: seconds with a point, as its G4.
    let haas = posted("haas_pre_ngc", &op(false, 2.0, 0.0), true);
    assert!(
        haas.contains("G82 X10. Y0. Z-9. R2. P2. F150.") || haas.contains(" P2."),
        "{haas}"
    );
}

#[test]
fn without_cycles_the_dwell_follows_each_hole_bottom() {
    let text = posted("linuxcnc", &op(false, 0.5, 0.0), false);
    let lines: Vec<&str> = text.lines().collect();
    let bottoms: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.starts_with("G1 Z-9"))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(bottoms.len(), 2, "{text}");
    for i in bottoms {
        assert_eq!(lines[i + 1], "G4 P0.5", "{text}");
    }
    // grbl has no G82 here: the moves and G4.
    let grbl = posted("grbl", &op(false, 0.5, 0.0), true);
    assert!(
        grbl.matches("G4 P0.5").count() == 2 && !grbl.contains("G82"),
        "{grbl}"
    );
}

#[test]
fn a_dwell_with_pecks_is_refused() {
    let tool = Tool::flat_end_mill(4, 5.0);
    let e = drill(&op(true, 0.5, 0.0), &tool).unwrap_err();
    assert!(e.message.contains("not with pecks"), "{}", e.message);
}

#[test]
fn reduced_pecks_get_shorter_down_to_the_minimum_and_are_written_as_moves() {
    let depths = Depths {
        top: 0.0,
        bottom: -10.0,
        step_down: 4.0,
    };
    let levels = reduced_levels(&depths, 1.0, 1.5).unwrap();
    // 4, 3, 2, 1.5 (minimum) ... to the bottom.
    let want = [-4.0, -7.0, -9.0, -10.0];
    assert_eq!(levels.len(), want.len(), "{levels:?}");
    for (a, b) in levels.iter().zip(want) {
        assert!((a - b).abs() < 1e-9, "{levels:?}");
    }
    let text = posted("linuxcnc", &op(true, 0.0, 1.0), true);
    assert!(!text.contains("G83") && !text.contains("G98"), "{text}");
    assert!(
        text.contains("G1 Z-3 F150") && text.contains("G1 Z-5\n") && text.contains("G1 Z-6\n"),
        "{text}"
    );
    // Without a reduction: G83 as before.
    let even = posted("linuxcnc", &op(true, 0.0, 0.0), true);
    assert!(even.contains("G83"), "{even}");
}

#[test]
fn a_toolpath_without_dwells_serialises_as_before() {
    let tool = Tool::flat_end_mill(4, 5.0);
    let path = drill(&op(false, 0.0, 0.0), &tool).unwrap();
    let json = serde_json::to_value(&path).unwrap();
    assert!(json.get("dwells").is_none());
    assert!(json["cycles"][0].get("dwell").is_none());
}
