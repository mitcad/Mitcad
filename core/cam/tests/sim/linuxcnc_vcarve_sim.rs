// SPDX-License-Identifier: MIT
//! A V-Carve with two clearance tools (mitcad#5834) posted by the LinuxCNC
//! milling post and run through LinuxCNC's own interpreter `rs274`
//! (`MITCAD_LINUXCNC_SIM`, the same run as `linuxcnc_lathe_sim.rs`'s): a
//! 6 mm end mill pockets a rectangle's floor at the Flat Depth, a 2 mm one
//! clears only what it left (its corners and a channel too narrow for it,
//! on the stock as the first cut it), and a V-bit finishes, also carving a
//! ring whose centre line it follows in arcs. Every block accepted to the
//! program's end; three tool changes; arcs in the XY plane; no feed
//! motion deeper than the Flat Depth or outside the outlines' box. The
//! interpreter is a GPL program run apart, never linked; the test is
//! ignored in `core.cam` and run by the ctest `core.cam_linuxcnc_sim`,
//! which prints "simulator: skipped" without the variable.

use mitcad_cam::machine::{Bounds, Spindle};
use mitcad_cam::ops::{
    ClearedBy, Direction, Entry, Heights, VCarveArea, VCarveClearOp, VCarveOp, vcarve,
    vcarve_clearance,
};
use mitcad_cam::stock::{Grid, HeightMap, simulate};
use mitcad_cam::{
    Contour, Coolant, Cutting, Machine, PostSettings, Program, ProgramOp, Region, SpindleDirection,
    Tool, ToolChanger, ToolShape, Toolpath, post,
};

use crate::controller_sim::simulator;
use crate::linuxcnc_lathe_sim::{Call, run_interpreter};

/// The Flat Depth (mm).
const FLAT: f64 = 1.5;

/// The tool table: the two end mills and the V-bit.
const TABLE: &str =
    "T1 P1 Z10 D6 ;6 mm end mill\nT2 P2 Z20 D2 ;2 mm end mill\nT3 P3 Z30 D12 ;V-bit\n";

/// A regular polygon of 96 corners `radius` from `center`.
fn polygon96(center: [f64; 2], radius: f64) -> Contour {
    let pts: Vec<[f64; 2]> = (0..96)
        .map(|k| {
            let a = std::f64::consts::TAU * f64::from(k) / 96.0;
            [center[0] + radius * a.cos(), center[1] + radius * a.sin()]
        })
        .collect();
    Contour::polygon(&pts)
}

/// The areas: a rectangle 30 × 16 mm with a channel 6 mm wide on its
/// right, and a ring 2 mm wide beside it.
fn areas() -> Vec<VCarveArea> {
    let block = Region::new(
        Contour::polygon(&[
            [0.0, 0.0],
            [30.0, 0.0],
            [30.0, 5.0],
            [45.0, 5.0],
            [45.0, 11.0],
            [30.0, 11.0],
            [30.0, 16.0],
            [0.0, 16.0],
        ]),
        Vec::new(),
    );
    let ring = Region::new(
        polygon96([60.0, 8.0], 5.0),
        vec![polygon96([60.0, 8.0], 3.0)],
    );
    [block, ring]
        .into_iter()
        .map(|region| VCarveArea {
            region,
            top: 0.0,
            letter: None,
        })
        .collect()
}

fn v_bit() -> Tool {
    Tool {
        number: 3,
        name: "V-bit".into(),
        shape: ToolShape::VBit {
            angle: 90.0,
            tip_diameter: 0.8,
        },
        diameter: 12.0,
        flute_length: 12.0,
        length: 30.0,
        flutes: 2,
        cutting: None,
        shank: None,
    }
}

fn heights() -> Heights {
    Heights {
        clearance: 10.0,
        retract: 2.0,
        feed: None,
    }
}

fn cutting() -> Cutting {
    Cutting {
        spindle_rpm: 18000.0,
        feed: 1000.0,
        plunge_feed: 300.0,
        ramp_feed: None,
    }
}

fn clearance(tool: &Tool, stock: Option<&HeightMap>) -> Toolpath {
    let op = VCarveClearOp {
        areas: areas(),
        v_bit: v_bit(),
        start_depth: 0.0,
        flat_depth: Some(FLAT),
        allowance: 0.0,
        stepover: None,
        step_down: FLAT,
        direction: Direction::Climb,
        heights: heights(),
        cutting: cutting(),
        entry: Entry::Plunge,
        inlay: None,
    };
    vcarve_clearance(&op, tool, stock).unwrap_or_else(|e| panic!("clearance: {}", e.message))
}

fn program_op(name: &str, tool: &Tool, toolpath: Toolpath) -> ProgramOp {
    ProgramOp {
        copy: None,
        name: name.into(),
        tool: tool.clone(),
        spindle_rpm: 18000.0,
        spindle: SpindleDirection::Cw,
        coolant: Coolant::Off,
        toolpath,
        notes: String::new(),
    }
}

/// The program: the 6 mm end mill, the 2 mm one after it, the V-bit.
fn program() -> Program {
    let mill6 = Tool::flat_end_mill(1, 6.0);
    let mill2 = Tool::flat_end_mill(2, 2.0);
    let first = clearance(&mill6, None);
    let mut done = Program::new("V-Carve", 10.0);
    done.operations
        .push(program_op("Clearance", &mill6, first.clone()));
    let grid = Grid::covering([-2.0, -2.0], [67.0, 18.0], 0.05);
    let left = simulate(&done, HeightMap::flat(grid, -10.0, 0.0), None, |_, _| {}).stock;
    let second = clearance(&mill2, Some(&left));
    let carve = vcarve(
        &VCarveOp {
            areas: areas(),
            direction: Direction::Climb,
            heights: heights(),
            cutting: cutting(),
            start_depth: 0.0,
            flat_depth: Some(FLAT),
            step_down: None,
            sharp_corner_angle: 160.0,
            tolerance: 0.01,
            flat_stepover: None,
            preserve_order: false,
            cleared_by: vec![
                ClearedBy {
                    radius: 3.0,
                    allowance: 0.0,
                },
                ClearedBy {
                    radius: 1.0,
                    allowance: 0.0,
                },
            ],
            corner_sharpen: true,
            inlay: None,
        },
        &v_bit(),
    )
    .unwrap_or_else(|e| panic!("V-Carve: {}", e.message));
    assert!(carve.stats.arcs > 0, "{:?}", carve.stats);
    let mut p = Program::new("V-Carve", 15.0);
    p.operations.push(program_op("Clearance", &mill6, first));
    p.operations.push(program_op("Clearance 2", &mill2, second));
    p.operations
        .push(program_op("V-Carve", &v_bit(), carve.toolpath));
    p
}

/// A mill whose controller changes the tools (`T M6`).
fn mill() -> Machine {
    Machine {
        name: "V-Carve mill".into(),
        controller: "linuxcnc".into(),
        travel: Bounds {
            min: [0.0, 0.0, -150.0],
            max: [800.0, 800.0, 0.0],
        },
        spindle: Spindle {
            min_rpm: 8000.0,
            max_rpm: 24000.0,
            spin_up_seconds: 0.0,
            nose_diameter: 40.0,
            nose_length: 60.0,
            power_kw: None,
        },
        max_feed: 5000.0,
        rapid_feed: 8000.0,
        acceleration: None,
        corner_tolerance: None,
        max_feed_z: None,
        acceleration_z: None,
        rigidity: None,
        zones: vec![],
        tool_changer: ToolChanger::Controller,
        park: None,
        table: None,
        lathe: None,
        tool_change_z: None,
    }
}

/// The ends (X, Y, Z) of the interpreter's feed motions, lines and arcs,
/// with whether each is an arc.
fn feed_ends(calls: &[Call]) -> Vec<([f64; 3], bool)> {
    calls
        .iter()
        .filter_map(|c| match c.name.as_str() {
            "STRAIGHT_FEED" => Some(([c.num(0), c.num(1), c.num(2)], false)),
            // In the XY plane: the end's X and Y, then the centre's, the
            // turn, and the end's Z.
            "ARC_FEED" => Some(([c.num(0), c.num(1), c.num(5)], true)),
            _ => None,
        })
        .collect()
}

mod linuxcnc_sim {
    use super::*;

    #[test]
    #[ignore = "needs LinuxCNC's interpreter: ctest core.cam_linuxcnc_sim"]
    fn a_v_carve_with_two_clearance_tools_runs_to_its_end() {
        let Some(sim) = simulator("MITCAD_LINUXCNC_SIM") else {
            return;
        };
        // No length offsets: the interpreter's Z is the program's.
        let settings = PostSettings {
            tool_length_offset: Some(false),
            ..PostSettings::default()
        };
        let text = post(
            &program(),
            &mitcad_cam::post::LinuxCnc,
            &settings,
            Some(&mill()),
        )
        .unwrap();
        // Every block accepted, no error, to the program's end.
        let calls =
            run_interpreter(&sim, "mill-v-carve", &text, TABLE).unwrap_or_else(|e| panic!("{e}"));
        assert!(calls.iter().any(|c| c.name == "PROGRAM_END"), "{text}");
        let changes = calls.iter().filter(|c| c.name == "CHANGE_TOOL").count();
        assert_eq!(changes, 3, "{text}");
        let ends = feed_ends(&calls);
        assert!(ends.iter().any(|(_, arc)| *arc), "no arc\n{text}");
        let lowest = ends.iter().map(|(p, _)| p[2]).fold(f64::INFINITY, f64::min);
        assert!((lowest + FLAT).abs() < 1e-3, "down to {lowest}\n{text}");
        for (p, _) in &ends {
            assert!(
                p[0] >= -1e-3 && p[0] <= 65.0 + 1e-3 && p[1] >= -1e-3 && p[1] <= 16.0 + 1e-3,
                "a feed motion out to {p:?}\n{text}"
            );
        }
    }
}
