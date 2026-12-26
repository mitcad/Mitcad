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
            ramp_feed: None,
        },
        dwell,
        peck_reduction: reduction,
        min_peck: 1.0,
        order: Default::default(),
        tap: None,
        bore: None,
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
        notes: String::new(),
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
        haas.contains("\nG98 G82 X10. Y0. Z-9. R2. P2. F150.\nX30. Y0.\nG80\n"),
        "{haas}"
    );
    assert!(!haas.contains("G4 P"), "{haas}");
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

// B1: hops between holes along the retract height where the way is clear.

use crate::ops::drill::{HopCheck, drill_with};
use crate::spindle::SpindleModel;
use crate::toolpath::P3;

/// A flat top over `min`..`max` in X and Y at `z` (what the hop check
/// reads of a box: its highest points).
fn top(min: [f64; 2], max: [f64; 2], z: f64) -> Vec<[P3; 3]> {
    let (a, b) = (min, max);
    vec![
        [[a[0], a[1], z], [b[0], a[1], z], [b[0], b[1], z]],
        [[a[0], a[1], z], [b[0], b[1], z], [a[0], b[1], z]],
    ]
}

fn hopping(points: Vec<[f64; 2]>, obstacles: Vec<[P3; 3]>, peck: bool) -> Program {
    let tool = Tool::flat_end_mill(4, 5.0);
    let mut o = op(peck, 0.0, 0.0);
    o.points = points;
    let check = HopCheck::new(obstacles, &SpindleModel::default(), &tool);
    let mut p = Program::new("Holes", 15.0);
    p.operations.push(ProgramOp {
        copy: None,
        name: "Drill".into(),
        tool: tool.clone(),
        spindle_rpm: 3000.0,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Off,
        toolpath: drill_with(&o, &tool, Some(&check)).unwrap(),
        notes: String::new(),
    });
    p
}

fn post_of(id: &str, p: &Program, cycles: bool) -> String {
    let settings = PostSettings {
        canned_cycles: cycles,
        comments: false,
        ..PostSettings::default()
    };
    post(p, dialect(id).unwrap().as_ref(), &settings, None).unwrap()
}

fn row() -> Vec<[f64; 2]> {
    vec![[10.0, 0.0], [30.0, 0.0], [50.0, 0.0]]
}

fn stock() -> Vec<[P3; 3]> {
    top([-20.0, -20.0], [80.0, 20.0], 0.0)
}

#[test]
fn hops_at_the_retract_height_are_g99_and_the_tool_goes_up_after_g80() {
    let g = post_of("linuxcnc", &hopping(row(), stock(), false), true);
    assert!(
        g.contains("\nG99 G81 X10 Y0 Z-9 R2 F150\nX30 Y0\nX50 Y0\nG80\nG0 Z10\n"),
        "{g}"
    );
    let g = post_of("linuxcnc", &hopping(row(), stock(), true), true);
    assert!(
        g.contains("\nG99 G83 X10 Y0 Z-9 R2 Q3 F150\nX30 Y0\nX50 Y0\nG80\nG0 Z10\n"),
        "{g}"
    );
}

#[test]
fn up_and_over_a_clamp_then_along_is_g98_until_the_hole_before_the_hops() {
    // LinuxCNC goes across at the higher of where the tool is and the next
    // hole's return height, Fanuc-like controllers where the tool is: G98
    // until the hole before the hops, G99 from there on means the same on
    // both.
    let mut obstacles = stock();
    obstacles.extend(top([18.0, -5.0], [22.0, 5.0], 15.0));
    let g = post_of("linuxcnc", &hopping(row(), obstacles, false), true);
    assert!(
        g.contains("\nG98 G81 X10 Y0 Z-9 R2 F150\nG99 X30 Y0\nX50 Y0\nG80\nG0 Z10\n"),
        "{g}"
    );
}

#[test]
fn along_then_up_and_over_is_written_as_moves() {
    // A G98 at the hole after the hops would lift the way to it on
    // LinuxCNC, a G99 there leaves the tool low on Fanuc: the moves.
    let mut obstacles = stock();
    obstacles.extend(top([38.0, -5.0], [42.0, 5.0], 15.0));
    let p = hopping(row(), obstacles, false);
    for id in ["linuxcnc", "haas_pre_ngc", "mach3", "grblhal"] {
        let g = post_of(id, &p, true);
        assert!(!g.contains("G81"), "{id}\n{g}");
    }
}

#[test]
fn written_out_the_hops_are_rapids_along_the_retract_height() {
    let g = post_of("linuxcnc", &hopping(row(), stock(), false), false);
    for code in ["G81", "G98", "G99"] {
        assert!(!g.contains(code), "{code}\n{g}");
    }
    // Up to the clearance height (Z10) only before the first hole and
    // after the last.
    assert_eq!(g.matches("Z10").count(), 2, "{g}");
    assert!(g.contains("Z2\nX30\n") || g.contains("Z2\nG0 X30\n"), "{g}");
}

#[test]
fn where_haas_feeds_across_the_cycles_start_again_from_the_height_it_feeds_at() {
    // Haas's rapids dog-leg, so a hole across in X and Y together is
    // reached by a G1 that starts the cycles again from where it is; from
    // the retract height every later hole is G99 and the tool goes up by
    // its own line.
    let holes = vec![[10.0, 10.0], [30.0, 25.0], [30.0, 40.0]];
    let g = post_of(
        "haas_pre_ngc",
        &hopping(holes.clone(), stock(), false),
        true,
    );
    assert!(
        g.contains("\nG99 G81 X10. Y10. Z-9. R2. F150.\nG1 X30. Y25. F"),
        "{g}"
    );
    assert!(
        g.contains("\nG99 G81 X30. Y25. Z-9. R2. F150.\nX30. Y40.\nG80\nG0 Z10.\n"),
        "{g}"
    );
    // A clamp on the diagonal: up and over it by G1 at the clearance
    // height, the cycles again from there.
    let mut obstacles = stock();
    obstacles.extend(top([18.0, 15.0], [22.0, 20.0], 15.0));
    let g = post_of("haas_pre_ngc", &hopping(holes, obstacles, false), true);
    assert!(
        g.contains("\nG98 G81 X10. Y10. Z-9. R2. F150.\nG1 X30. Y25. F"),
        "{g}"
    );
    assert!(
        g.contains("\nG99 G81 X30. Y25. Z-9. R2. F150.\nX30. Y40.\nG80\nG0 Z10.\n"),
        "{g}"
    );
}
