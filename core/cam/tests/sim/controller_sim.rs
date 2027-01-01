// SPDX-License-Identifier: MIT
//! The posts' G-code run through the controllers' own code before it ships
//! (docs/cam.md, "Simulation and checks"): every program is posted, run
//! through a simulator built from the controller's source, and checked
//! line by line (every line accepted, no alarm, no realtime command
//! character in the stream) and for its path (the final position and the
//! extents of the tool's path against the program's).
//!
//! - `grbl_sim`: grbl 1.1's protocol loop, G-code parser, arcs and planner
//!   on the host (`MITCAD_GRBL_SIM`, a trace program built beside
//!   grbl-sim's validator from the same objects): what grbl answers to
//!   each line and each motion block its planner is given, in machine and
//!   work coordinates. It takes the program's file and prints a record per
//!   line: `R <line> <answer>`, `B <line> <rapid 0|1> <mx> <my> <mz> <wx>
//!   <wy> <wz>` (mm), `P <line>` (a pause, resumed at once) and
//!   `T <line> <hex>` (a realtime character taken out of the stream).
//!   grbl-sim's own simulator steps in real time and has no flow control
//!   from a file, so it is not used.
//! - `grblhal_sim`: grblHAL's simulator (`MITCAD_GRBLHAL_SIM`), streamed
//!   over its telnet port as a sender would, the operator's cycle start
//!   sent when a tool change or a pause holds the program; the path is its
//!   planner's blocks in steps, the final position its own status report
//!   once the machine is idle, its planner empty and its stepper at the
//!   planner's last target (a stepper that ran dry on a loaded host and
//!   left the last segments in its buffer is started with a jog of one
//!   step and back, mitcad#2931; see `Sim::finish`).
//!   A run fails when the simulator makes no progress for a minute (no
//!   answer, no message, no new state, position or planner in its status
//!   reports), however long the whole run takes on a loaded machine, and
//!   says what it saw: the last status reports, what the stream waited
//!   for, the planner's free blocks and the stepper's restarts.
//!   `MITCAD_SIM_DEBUG` set prints the exchange.
//!
//! Both simulators are GPL programs run as separate processes, never
//! linked; the tests are ignored in `core.cam` and run by the ctests
//! `core.cam_grbl_sim`, `core.cam_grblhal_sim` and
//! `core.cam_grblhal_long_sim`, which print "simulator: skipped" (and are
//! reported as skipped) without the variable.
//!
//! grblHAL's simulator takes its time by the length of the cuts, so its
//! programs are split (mitcad#6058): `core.cam_grblhal_sim`, in every
//! check, runs each way of posting once in grblHAL's own output, the plate
//! of many ways with smaller areas (the same operations and the same codes:
//! `the_short_plate_of_many_ways_has_the_long_one_s_codes`) and the dwell,
//! the rack and the length offset from the bracket, with grbl's output of
//! the bracket for the lines only that post writes (a change by `M0`);
//! `core.cam_grblhal_long_sim`, twice a day, the plate of many ways at its
//! full size.
//!
//! Resolution: the G-code has three decimals in millimetres and four in
//! inches; grbl computes in 32-bit floats; grblHAL's path is in steps
//! (1000 per mm here) and its status reports have three decimals; grbl
//! and grblHAL split arcs into chords within their arc tolerance ($12,
//! 0.002 mm). The comparisons allow these, nothing more.

use std::collections::VecDeque;
use std::f64::consts::{FRAC_PI_2, TAU};
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use mitcad_cam::machine::{Bounds, MacroChanger, RackSlot, Spindle};
use mitcad_cam::ops::{
    self, Adaptive, ContourOp, ContourRamp, Depths, Direction, DrillOp, Entry, FaceOp, Heights,
    Lead, LeadKind, PocketOp, RestOp, Side, TabLayout, Tabs,
};
use mitcad_cam::pattern::{Pattern, PatternKind, PatternOrder, expand};
use mitcad_cam::toolpath::arc_sweep;
use mitcad_cam::{
    Contour, Coolant, Cutting, Machine, Move, PostSettings, Program, ProgramOp, Region,
    SpindleDirection, Tool, ToolChanger, Toolpath, Units, dialect, post,
};

type P3 = [f64; 3];

/// The arc tolerance grbl and grblHAL split arcs with by default ($12).
const CONTROLLER_ARC_TOLERANCE: f64 = 0.002;

/// The simulator's path from its variable, or `None` (with the skip
/// message ctest looks for) when it is not set.
pub(crate) fn simulator(var: &str) -> Option<PathBuf> {
    match std::env::var_os(var) {
        Some(p) if !p.is_empty() => {
            let p = PathBuf::from(p);
            assert!(p.is_file(), "{var} names no file: {}", p.display());
            Some(p)
        }
        _ => {
            println!("{var} is not set: the controller simulator: skipped");
            None
        }
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("controller-sim");
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

// ---------------------------------------------------------------------------
// The programs.

fn cutting(rpm: f64, feed: f64, plunge: f64) -> Cutting {
    Cutting {
        spindle_rpm: rpm,
        feed,
        plunge_feed: plunge,
        ramp_feed: None,
    }
}

fn op(name: &str, tool: &Tool, rpm: f64, coolant: Coolant, toolpath: Toolpath) -> ProgramOp {
    ProgramOp {
        copy: None,
        name: name.into(),
        tool: tool.clone(),
        spindle_rpm: rpm,
        spindle: SpindleDirection::Cw,
        coolant,
        toolpath,
        notes: String::new(),
    }
}

fn moves(moves: Vec<Move>) -> Toolpath {
    Toolpath {
        dwells: Vec::new(),
        moves,
        cycles: vec![],
    }
}

/// The post tests' two operations: a circle cut with tool 1 and a hole
/// with tool 2 under flood coolant.
fn bracket() -> Program {
    let mut p = Program::new("Bracket", 15.0);
    p.operations.push(op(
        "Contour 1",
        &Tool::flat_end_mill(1, 6.0),
        18000.0,
        Coolant::Off,
        moves(vec![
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
        ]),
    ));
    p.operations.push(op(
        "Drill",
        &Tool::flat_end_mill(2, 3.0),
        10000.0,
        Coolant::Flood,
        moves(vec![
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
        ]),
    ));
    p
}

/// A plate from outlines to G-code: facing, the outline cut out, a pocket
/// round an island and two holes, with three tools.
fn plate() -> Program {
    let t1 = Tool::flat_end_mill(1, 6.0);
    let t2 = Tool::flat_end_mill(2, 3.0);
    let t3 = Tool::flat_end_mill(3, 2.5);
    let heights = Heights {
        clearance: 10.0,
        retract: 2.0,
        feed: None,
    };
    let face = ops::face(
        &FaceOp {
            min: [0.0, 0.0],
            max: [60.0, 40.0],
            depths: Depths {
                top: 0.5,
                bottom: 0.0,
                step_down: 0.5,
            },
            heights,
            stepover: None,
            cutting: cutting(18000.0, 1500.0, 300.0),
            direction: Direction::Climb,
            adaptive: None,
            along_y: false,
            one_way: false,
        },
        &t1,
    )
    .unwrap();
    let outline = ops::contour(
        &ContourOp {
            contours: vec![Contour::rectangle([0.0, 0.0], [60.0, 40.0])],
            side: Side::Outside,
            direction: Direction::Climb,
            depths: Depths {
                top: 0.0,
                bottom: -8.0,
                step_down: 4.0,
            },
            heights,
            stock_to_leave: 0.0,
            cutting: cutting(18000.0, 1200.0, 300.0),
            entry: Entry::Plunge,
            tabs: None,
            ramp: None,
            lead: None,
            extension: 0.0,
            finishing: None,
            finish_feed: None,
            slot_feed: None,
            repeat_finishing: false,
            finishing_overlap: 0.0,
            sides: Vec::new(),
            finishing_stepdowns: None,
            finish_at_final_depth: false,
            order_by_depth: false,
            lead_out: None,
            entry_points: Vec::new(),
        },
        &t1,
    )
    .unwrap();
    let pocket = ops::pocket(
        &PocketOp {
            region: Region::new(
                Contour::rectangle([8.0, 8.0], [38.0, 32.0]),
                vec![Contour::circle([23.0, 20.0], 3.0)],
            ),
            stepover: None,
            direction: Direction::Climb,
            depths: Depths {
                top: 0.0,
                bottom: -3.0,
                step_down: 1.5,
            },
            heights,
            stock_to_leave: 0.0,
            cutting: cutting(20000.0, 900.0, 250.0),
            entry: Entry::Plunge,
            adaptive: None,
            finish: Default::default(),
        },
        &t2,
    )
    .unwrap();
    let holes = ops::drill(
        &DrillOp {
            dwell: 0.0,
            min_peck: 0.0,
            peck_reduction: 0.0,
            points: vec![[48.0, 10.0], [48.0, 30.0]],
            depths: Depths {
                top: 0.0,
                bottom: -6.0,
                step_down: 2.0,
            },
            heights,
            peck: true,
            chip_break: false,
            canned_cycle: true,
            cutting: cutting(12000.0, 400.0, 150.0),
            order: Default::default(),
            tap: None,
            bore: None,
        },
        &t3,
    )
    .unwrap();
    let mut p = Program::new("Plate", 15.0);
    p.operations
        .push(op("Face 1", &t1, 18000.0, Coolant::Off, face));
    p.operations
        .push(op("Pocket 1", &t2, 20000.0, Coolant::Flood, pocket));
    p.operations
        .push(op("Holes", &t3, 12000.0, Coolant::Flood, holes));
    p.operations
        .push(op("Contour 1", &t1, 18000.0, Coolant::Off, outline));
    p
}

/// How large the areas of the plate of many ways are, which is where the
/// length of its cuts comes from.
struct Areas {
    /// The faced rectangle, from the plate's corner.
    face: [f64; 2],
    /// The side of the square pocket entered by a helix.
    square: f64,
    /// The adaptive pocket's sides.
    adaptive: [f64; 2],
}

/// The whole plate faced, its pockets as large as it holds.
const FULL: Areas = Areas {
    face: [70.0, 40.0],
    square: 24.0,
    adaptive: [28.0, 18.0],
};

/// The same operations over about a third of the cuts' length.
const SHORT: Areas = Areas {
    face: [36.0, 18.0],
    square: 12.0,
    adaptive: [16.0, 12.0],
};

/// A plate with the other ways of cutting: adaptive facing, a pocket
/// entered by a helix and its corners cleaned up after by a smaller tool
/// (rest), an adaptive pocket, plain and chip-breaking holes (both canned
/// cycles where asked), and the outline entered by a ramp with leads and
/// holding tabs; five tools.
fn plate_of_many_ways(areas: &Areas) -> Program {
    let t1 = Tool::flat_end_mill(1, 6.0);
    let t2 = Tool::flat_end_mill(2, 4.0);
    let t3 = Tool::flat_end_mill(3, 2.5);
    let t4 = Tool::flat_end_mill(4, 1.5);
    let heights = Heights {
        clearance: 10.0,
        retract: 2.0,
        feed: None,
    };
    let face = ops::face(
        &FaceOp {
            min: [0.0, 0.0],
            max: areas.face,
            depths: Depths {
                top: 0.5,
                bottom: 0.0,
                step_down: 0.5,
            },
            heights,
            stepover: None,
            cutting: cutting(18000.0, 1500.0, 300.0),
            direction: Direction::Climb,
            adaptive: Some(Adaptive::default()),
            along_y: false,
            one_way: false,
        },
        &t1,
    )
    .unwrap_or_else(|e| panic!("adaptive facing: {}", e.message));
    let corner = 6.0 + areas.square;
    let square = Region::new(Contour::rectangle([6.0, 6.0], [corner, corner]), vec![]);
    let depths = Depths {
        top: 0.0,
        bottom: -3.0,
        step_down: 1.5,
    };
    let pocket = ops::pocket(
        &PocketOp {
            region: square.clone(),
            stepover: None,
            direction: Direction::Climb,
            depths,
            heights,
            stock_to_leave: 0.0,
            cutting: cutting(20000.0, 900.0, 250.0),
            entry: Entry::Helix {
                radius: 1.5,
                angle: 3.0,
            },
            adaptive: None,
            finish: Default::default(),
        },
        &t2,
    )
    .unwrap_or_else(|e| panic!("helix pocket: {}", e.message));
    let rest = ops::rest(
        &RestOp {
            region: square,
            previous_diameter: t2.diameter,
            previous_stock_to_leave: 0.0,
            direction: Direction::Climb,
            depths,
            heights,
            stock_to_leave: 0.0,
            cutting: cutting(24000.0, 500.0, 150.0),
            entry: Entry::Plunge,
        },
        &t4,
    )
    .unwrap_or_else(|e| panic!("rest: {}", e.message));
    let adaptive = ops::pocket(
        &PocketOp {
            region: Region::new(
                Contour::rectangle(
                    [36.0, 6.0],
                    [36.0 + areas.adaptive[0], 6.0 + areas.adaptive[1]],
                ),
                vec![],
            ),
            stepover: None,
            direction: Direction::Climb,
            depths,
            heights,
            stock_to_leave: 0.0,
            cutting: cutting(20000.0, 1200.0, 250.0),
            entry: Entry::Helix {
                radius: 1.5,
                angle: 3.0,
            },
            adaptive: Some(Adaptive::default()),
            finish: Default::default(),
        },
        &t2,
    )
    .unwrap_or_else(|e| panic!("adaptive pocket: {}", e.message));
    let drill = |points: Vec<[f64; 2]>, peck: bool| {
        ops::drill(
            &DrillOp {
                dwell: 0.0,
                min_peck: 0.0,
                peck_reduction: 0.0,
                points,
                depths: Depths {
                    top: 0.0,
                    bottom: -6.0,
                    step_down: 2.0,
                },
                heights,
                peck,
                chip_break: peck,
                canned_cycle: true,
                cutting: cutting(12000.0, 400.0, 150.0),
                order: Default::default(),
                tap: None,
                bore: None,
            },
            &t3,
        )
        .unwrap_or_else(|e| panic!("drilling: {}", e.message))
    };
    let holes = drill(vec![[40.0, 32.0], [50.0, 32.0]], false);
    let pecks = drill(vec![[60.0, 32.0]], true);
    let outline = ops::contour(
        &ContourOp {
            contours: vec![Contour::rectangle([0.0, 0.0], [70.0, 40.0])],
            side: Side::Outside,
            direction: Direction::Climb,
            depths: Depths {
                top: 0.0,
                bottom: -8.0,
                step_down: 4.0,
            },
            heights,
            stock_to_leave: 0.0,
            cutting: cutting(18000.0, 1200.0, 300.0),
            entry: Entry::Ramp { angle: 5.0 },
            tabs: Some(Tabs {
                layout: TabLayout::Count { count: 4 },
                width: 6.0,
                height: 2.0,
                shape: Default::default(),
            }),
            ramp: None,
            lead: Some(Lead {
                radius: 4.0,
                length: 2.0,
                kind: LeadKind::Arc,
            }),
            extension: 0.0,
            finishing: None,
            finish_feed: None,
            slot_feed: None,
            repeat_finishing: false,
            finishing_overlap: 0.0,
            sides: Vec::new(),
            finishing_stepdowns: None,
            finish_at_final_depth: false,
            order_by_depth: false,
            lead_out: None,
            entry_points: Vec::new(),
        },
        &t1,
    )
    .unwrap_or_else(|e| panic!("outline: {}", e.message));
    let mut p = Program::new("Plate of many ways", 15.0);
    for (name, tool, path) in [
        ("Adaptive face", &t1, face),
        ("Helix pocket", &t2, pocket),
        ("Adaptive pocket", &t2, adaptive),
        ("Rest", &t4, rest),
        ("Holes", &t3, holes),
        ("Pecked hole", &t3, pecks),
        ("Outline with tabs", &t1, outline),
    ] {
        p.operations
            .push(op(name, tool, 18000.0, Coolant::Flood, path));
    }
    p
}

/// A round hole and a slot cut by ramping down the contour (mitcad#3017):
/// helices (G2/G3 with Z) round the hole, lines going down along the
/// slot, each then once round at the bottom; the slot with leads.
fn ramped_down_the_contour() -> Program {
    let t1 = Tool::flat_end_mill(1, 6.0);
    let ramped = |contour: Contour, lead: Option<Lead>| {
        ops::contour(
            &ContourOp {
                contours: vec![contour],
                side: Side::Inside,
                direction: Direction::Climb,
                depths: Depths {
                    top: 0.0,
                    bottom: -10.0,
                    step_down: 5.0,
                },
                heights: Heights {
                    clearance: 10.0,
                    retract: 2.0,
                    feed: None,
                },
                stock_to_leave: 0.0,
                cutting: cutting(18000.0, 1000.0, 300.0),
                entry: Entry::Plunge,
                tabs: None,
                ramp: Some(ContourRamp {
                    angle: 2.0,
                    max_stepdown: None,
                    feed: Some(250.0),
                }),
                lead,
                extension: 0.0,
                sides: Vec::new(),
                finishing: None,
                finish_feed: None,
                slot_feed: None,
                repeat_finishing: false,
                finishing_overlap: 0.0,
                finishing_stepdowns: None,
                finish_at_final_depth: false,
                order_by_depth: false,
                lead_out: None,
                entry_points: Vec::new(),
            },
            &t1,
        )
        .unwrap_or_else(|e| panic!("ramp down the contour: {}", e.message))
    };
    let hole = ramped(Contour::circle([15.0, 15.0], 8.0), None);
    let slot = ramped(
        Contour::rectangle([30.0, 5.0], [70.0, 25.0]),
        Some(Lead {
            radius: 2.0,
            length: 0.0,
            kind: LeadKind::Arc,
        }),
    );
    let mut p = Program::new("Ramped down the contour", 15.0);
    for (name, path) in [("Hole", hole), ("Slot", slot)] {
        p.operations
            .push(op(name, &t1, 18000.0, Coolant::Flood, path));
    }
    p
}

fn machine(changer: ToolChanger, park: Option<P3>) -> Machine {
    Machine {
        name: "Router".into(),
        controller: "grbl".into(),
        travel: Bounds {
            min: [0.0, 0.0, -150.0],
            max: [800.0, 800.0, 0.0],
        },
        spindle: Spindle {
            min_rpm: 8000.0,
            max_rpm: 24000.0,
            spin_up_seconds: 1.5,
            nose_diameter: 40.0,
            nose_length: 60.0,
            power_kw: None,
        },
        max_feed: 5000.0,
        rapid_feed: 8000.0,
        rigidity: None,
        zones: vec![],
        tool_changer: changer,
        park,
        table: None,
        lathe: None,
        tool_change_z: None,
        acceleration: None,
        corner_tolerance: None,
        max_feed_z: None,
        acceleration_z: None,
    }
}

/// A rack of three slots driven by the program, every line one grbl has.
fn rack() -> MacroChanger {
    MacroChanger {
        slots: (1..=3)
            .map(|n| RackSlot {
                tool: n,
                position: [20.0 * n as f64, 780.0, -60.0],
            })
            .collect(),
        safe_z: -5.0,
        unload: vec![
            "G53 G0 Z{safe_z}".into(),
            "G53 G0 X{x} Y{y}".into(),
            "G53 G1 Z{z} F500".into(),
            "G4 P0.5".into(),
            "G53 G0 Z{safe_z}".into(),
        ],
        load: vec![
            "G53 G0 X{x} Y{y}".into(),
            "G53 G1 Z{z} F500".into(),
            "G4 P0.5".into(),
            "G53 G0 Z{safe_z}".into(),
        ],
    }
}

const ROUND: &str = "pockets round an axis";

/// A pocket entered by a helix round an island, and two holes, cut at five
/// places round an axis (mitcad#7227), 72 degrees apart: every copy turned.
fn round_an_axis() -> Program {
    let t1 = Tool::flat_end_mill(1, 4.0);
    let t2 = Tool::flat_end_mill(2, 2.5);
    let heights = Heights {
        clearance: 10.0,
        retract: 2.0,
        feed: None,
    };
    let depths = Depths {
        top: 0.0,
        bottom: -1.0,
        step_down: 1.0,
    };
    let pocket = ops::pocket(
        &PocketOp {
            region: Region::new(
                Contour::rectangle([20.0, -8.0], [38.0, 8.0]),
                vec![Contour::circle([29.0, 0.0], 2.0)],
            ),
            stepover: None,
            direction: Direction::Climb,
            depths,
            heights,
            stock_to_leave: 0.0,
            cutting: cutting(20000.0, 1500.0, 400.0),
            entry: Entry::Helix {
                radius: 1.2,
                angle: 5.0,
            },
            adaptive: None,
            finish: Default::default(),
        },
        &t1,
    )
    .unwrap();
    let holes = ops::drill(
        &DrillOp {
            dwell: 0.0,
            min_peck: 0.0,
            peck_reduction: 0.0,
            points: vec![[42.0, -5.0], [42.0, 5.0]],
            depths: Depths {
                top: 0.0,
                bottom: -3.0,
                step_down: 3.0,
            },
            heights,
            peck: false,
            chip_break: false,
            canned_cycle: false,
            cutting: cutting(12000.0, 400.0, 300.0),
            order: Default::default(),
            tap: None,
            bore: None,
        },
        &t2,
    )
    .unwrap();
    let mut p = Program::new("Round", 15.0);
    let members = [
        op("Pocket 1", &t1, 20000.0, Coolant::Off, pocket),
        op("Holes", &t2, 12000.0, Coolant::Off, holes),
    ];
    let pattern = Pattern {
        kind: PatternKind::Circular {
            center: [0.0, 0.0],
            count: 5,
            angle: 360.0,
            rotate: true,
            about: [29.0, 0.0],
        },
        order: PatternOrder::ByOperation,
        skipped: vec![],
        work_offsets: false,
    };
    p.operations = expand(&members, &pattern, p.safe_z, 1)
        .unwrap()
        .into_iter()
        .map(|o| o.op)
        .collect();
    p
}

/// Whether the machine goes to the end of every move of the program in turn,
/// between them wherever its chords and the post's own moves take it; the
/// first place it does not come to.
fn check_places(run: &Run, c: &Case, what: &str) -> Result<(), String> {
    let near = rounding(&c.settings) + run.resolution;
    let mut path = run.path.iter();
    for o in &c.program.operations {
        for (i, m) in o.toolpath.moves.iter().enumerate() {
            let to = m.to();
            let there = |q: &&P3| (0..3).all(|k| (q[k] - to[k]).abs() <= near);
            // (It may stand there already: a move that rounds to nothing is
            // no block of the planner's.)
            let mut ahead = path.clone();
            if ahead.any(|q| there(&q)) {
                path = ahead;
                continue;
            }
            let before = o.toolpath.moves[..i].last().map(|m| m.to());
            if before.is_none_or(|b| (0..3).any(|k| (b[k] - to[k]).abs() > 2.0 * near)) {
                return Err(format!(
                    "{what}: the machine does not go to {to:?} (move {i} of {})",
                    o.name
                ));
            }
        }
    }
    Ok(())
}

/// One program posted one way.
struct Case {
    name: &'static str,
    program: Program,
    settings: PostSettings,
    machine: Option<Machine>,
    /// Places the program goes in machine coordinates besides its moves
    /// (the rack, the park), with zero work offsets.
    extra: Vec<P3>,
    /// The final position in machine coordinates, when it is not the safe
    /// height above the last move.
    end: Option<P3>,
    /// The dialect goes up in machine coordinates (`G53 G0 Z0`) at the
    /// start, before a tool change and at the end instead of to the safe
    /// height: with zero work offsets that is Z 0, and the program goes to
    /// the safe height only where its moves do.
    rises: bool,
}

fn case(name: &'static str, program: Program) -> Case {
    Case {
        name,
        program,
        settings: PostSettings::default(),
        machine: None,
        extra: vec![],
        end: None,
        rises: false,
    }
}

/// A program posted for a machine with a spin-up time and manual changes.
fn with_a_dwell(name: &'static str, program: Program) -> Case {
    let mut c = case(name, program);
    c.machine = Some(machine(ToolChanger::Manual, None));
    c
}

/// A program whose tools come from the rack, parked at its end.
fn from_a_rack(name: &'static str, program: Program) -> Case {
    let mut c = case(name, program);
    let rack = rack();
    let park = [5.0, 790.0, -2.0];
    // The slots of the program's tools: it goes to no other.
    c.extra = rack
        .slots
        .iter()
        .filter(|s| {
            let mut tools = c.program.operations.iter().map(|o| o.tool.number);
            tools.any(|t| t == s.tool)
        })
        .map(|s| s.position)
        .collect();
    c.extra.push([20.0, 780.0, rack.safe_z]);
    c.extra.push(park);
    c.end = Some(park);
    c.machine = Some(machine(ToolChanger::Macro(rack), Some(park)));
    c
}

/// The ways of posting the tests run through both simulators, the plate of
/// many ways with these areas.
fn cases(areas: &Areas) -> Vec<Case> {
    let mut v = vec![
        case("bracket", bracket()),
        case("plate", plate()),
        case(MANY_WAYS, plate_of_many_ways(areas)),
        case("ramped down the contour", ramped_down_the_contour()),
    ];
    let mut c = case(MANY_WAYS_INCHES, plate_of_many_ways(areas));
    c.settings.units = Units::Inches;
    v.push(c);
    let mut c = case("bracket without arcs", bracket());
    c.settings.arcs = false;
    v.push(c);
    let mut c = case("bracket with line numbers and no comments", bracket());
    c.settings.line_numbers = true;
    c.settings.comments = false;
    v.push(c);
    // Names with characters grbl acts on at once wherever they are in the
    // stream (a status report, a feed hold, a cycle start) and ones
    // outside ASCII.
    let mut p = bracket();
    p.name = "Bracket! rev ~2?".into();
    p.operations[0].name = "Contour ø6 (outside)!".into();
    for o in &mut p.operations {
        o.tool.name = format!("{} ~ Ø{}? «new»!", o.tool.name, o.tool.diameter);
    }
    v.push(case("bracket with names a controller acts on", p));
    v
}

/// The ways grbl runs from the whole plate besides `cases`. grblHAL's
/// simulator, whose time follows the length of the cuts, runs the dwell and
/// the rack from the bracket, and inches in the plate of many ways.
fn plate_cases() -> [Case; 3] {
    let mut inches = case("plate in inches", plate());
    inches.settings.units = Units::Inches;
    [
        inches,
        with_a_dwell("plate with a spin-up dwell", plate()),
        from_a_rack("plate from a rack, parked", plate()),
    ]
}

const MANY_WAYS: &str = "plate of many ways";
const MANY_WAYS_INCHES: &str = "plate of many ways in inches";

/// The plate of many ways with the canned drilling cycles, which grblHAL
/// runs itself.
fn canned_many_ways(areas: &Areas) -> Case {
    let mut c = case(
        "plate of many ways with canned cycles",
        plate_of_many_ways(areas),
    );
    c.settings.canned_cycles = true;
    c
}

/// The G and M codes a program uses, comments left out.
fn codes(gcode: &str) -> std::collections::BTreeSet<String> {
    gcode
        .lines()
        .flat_map(|l| l.split(['(', ';']).next().unwrap_or("").split_whitespace())
        .filter(|w| {
            w.strip_prefix(['G', 'M'])
                .is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()))
        })
        .map(str::to_string)
        .collect()
}

/// The short plate of many ways stands in for the full one in every check:
/// posted for grblHAL in each of its ways it has the same codes and changes
/// tools as often (mitcad#6058).
#[test]
fn the_short_plate_of_many_ways_has_the_long_one_s_codes() {
    let ways = |areas: &Areas| {
        cases(areas)
            .into_iter()
            .filter(|c| [MANY_WAYS, MANY_WAYS_INCHES].contains(&c.name))
            .chain([canned_many_ways(areas)])
            .collect::<Vec<_>>()
    };
    let (full, short) = (ways(&FULL), ways(&SHORT));
    assert_eq!(full.len(), 3);
    for (f, s) in full.iter().zip(&short) {
        let (long_text, short_text) = (post_case(f, "grblhal"), post_case(s, "grblhal"));
        let used = codes(&long_text);
        for code in ["G0", "G1", "G2", "G3"] {
            assert!(used.contains(code), "{}: no {code} in {used:?}", f.name);
        }
        assert_eq!(codes(&short_text), used, "{}", f.name);
        assert_eq!(later_changes(&s.program), later_changes(&f.program));
        assert!(
            short_text.lines().count() < long_text.lines().count(),
            "{}: not shorter",
            f.name
        );
    }
}

// ---------------------------------------------------------------------------
// The program's own path.

/// The axis extremes an arc passes between its ends.
fn arc_extremes(from: [f64; 2], to: [f64; 2], c: [f64; 2], ccw: bool) -> Vec<[f64; 2]> {
    let r = (from[0] - c[0]).hypot(from[1] - c[1]);
    let a0 = (from[1] - c[1]).atan2(from[0] - c[0]);
    let sweep = arc_sweep(from, to, c, ccw);
    (0..4)
        .filter_map(|k| {
            let th = k as f64 * FRAC_PI_2;
            let inside = if sweep > 0.0 {
                (th - a0).rem_euclid(TAU) <= sweep
            } else {
                (a0 - th).rem_euclid(TAU) <= -sweep
            };
            inside.then(|| [c[0] + r * th.cos(), c[1] + r * th.sin()])
        })
        .collect()
}

/// The extents and the end of a program's path in work coordinates: from
/// the work zero up to the safe height (Z 0 where the case rises in
/// machine coordinates), every move (arcs with their extremes), and the
/// extra places.
struct Expected {
    min: P3,
    max: P3,
    end: P3,
}

fn expected(c: &Case) -> Expected {
    let p = &c.program;
    // Where it starts and ends: the safe height, or machine Z 0.
    let top = if c.rises { 0.0 } else { p.safe_z };
    let mut min = [0.0, 0.0, 0.0f64.min(top)];
    let mut max = [0.0, 0.0, 0.0f64.max(top)];
    let mut grow = |q: P3| {
        for k in 0..3 {
            min[k] = min[k].min(q[k]);
            max[k] = max[k].max(q[k]);
        }
    };
    let mut at: P3 = [0.0, 0.0, top];
    for o in &p.operations {
        for m in &o.toolpath.moves {
            if let Move::Arc {
                to, center, ccw, ..
            } = *m
            {
                for e in arc_extremes([at[0], at[1]], [to[0], to[1]], center, ccw) {
                    grow([e[0], e[1], to[2]]);
                }
            }
            grow(m.to());
            at = m.to();
        }
    }
    for &q in &c.extra {
        grow(q);
    }
    Expected {
        min,
        max,
        end: c.end.unwrap_or([at[0], at[1], top]),
    }
}

// ---------------------------------------------------------------------------
// What a simulator made of a program.

#[derive(Default)]
pub(crate) struct Run {
    /// The program's lines.
    lines: Vec<String>,
    /// The controller's answer to each line (`ok`, `error:N`), `None`
    /// when it gave none.
    answers: Vec<Option<String>>,
    /// Alarms and messages other than the program end.
    alarms: Vec<String>,
    /// Realtime command characters found in the stream, by line.
    realtime: Vec<(usize, u8)>,
    /// How many times the program held for the operator.
    pub(crate) holds: usize,
    /// The tool's path (mm): the planner's targets in order.
    pub(crate) path: Vec<P3>,
    /// Where the tool ends (mm).
    pub(crate) end: Option<P3>,
    /// How far the path's numbers may be off the program's, beyond the
    /// G-code's own rounding (mm).
    pub(crate) resolution: f64,
}

impl Run {
    /// The lines the controller refused, with its error.
    fn refused(&self) -> Vec<String> {
        self.lines
            .iter()
            .zip(&self.answers)
            .filter(|(_, a)| a.as_deref() != Some("ok"))
            .map(|(l, a)| format!("{l} -> {}", a.as_deref().unwrap_or("no answer")))
            .collect()
    }

    /// The constructs of the refused lines: their words without line
    /// numbers, G and M codes as they are and other words by their letter
    /// (`T1 M6` is `T M6`, `G43 H2` is `G43 H`), sorted, each once.
    fn refused_constructs(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .lines
            .iter()
            .zip(&self.answers)
            .filter(|(_, a)| a.as_deref() != Some("ok"))
            .map(|(l, _)| {
                // Quoted messages are not words.
                let unquoted: String = l.split('"').step_by(2).collect::<Vec<_>>().join("");
                unquoted
                    .split_whitespace()
                    .filter(|w| !w.starts_with('N'))
                    .map(|w| {
                        if w.starts_with(['G', 'M']) || !w.starts_with(char::is_alphabetic) {
                            w.to_string()
                        } else {
                            w[..1].to_string()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect();
        out.sort();
        out.dedup();
        out
    }
}

/// The G-code's own rounding: half its last digit (mm).
fn rounding(settings: &PostSettings) -> f64 {
    match settings.units {
        Units::Millimetres => 0.0005,
        Units::Inches => 0.00005 * 25.4,
    }
}

/// Checks the path against the program: the end within the resolution,
/// the extents within it and the arcs' chords.
fn check_path(run: &Run, c: &Case, what: &str) -> Result<(), String> {
    let e = expected(c);
    let tol = rounding(&c.settings) + run.resolution;
    let chord = if c.settings.arcs {
        CONTROLLER_ARC_TOLERANCE
    } else {
        c.settings.arc_tolerance + CONTROLLER_ARC_TOLERANCE
    };
    let Some(end) = run.end else {
        return Err(format!("{what}: no position"));
    };
    let mut problems = Vec::new();
    for k in 0..3 {
        if (end[k] - e.end[k]).abs() > tol {
            problems.push(format!(
                "ends at {end:?}, the program at {:?} (axis {k})",
                e.end
            ));
        }
    }
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    // The path starts at the work zero.
    for q in std::iter::once([0.0; 3]).chain(run.path.iter().copied()) {
        for k in 0..3 {
            min[k] = min[k].min(q[k]);
            max[k] = max[k].max(q[k]);
        }
    }
    for k in 0..3 {
        if !(min[k] >= e.min[k] - tol && min[k] <= e.min[k] + tol + chord) {
            problems.push(format!(
                "axis {k} goes down to {}, the program to {}",
                min[k], e.min[k]
            ));
        }
        if !(max[k] <= e.max[k] + tol && max[k] >= e.max[k] - tol - chord) {
            problems.push(format!(
                "axis {k} goes up to {}, the program to {}",
                max[k], e.max[k]
            ));
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(format!("{what}: {}", problems.join("; ")))
    }
}

/// Checks that the controller took every line and reports what it did not.
pub(crate) fn check_lines(run: &Run, what: &str) -> Result<(), String> {
    let mut problems = run.refused();
    problems.extend(run.alarms.iter().cloned());
    problems.extend(
        run.realtime
            .iter()
            .map(|(n, c)| format!("realtime command 0x{c:02x} in line {n}")),
    );
    if problems.is_empty() {
        Ok(())
    } else {
        Err(format!("{what}:\n  {}", problems.join("\n  ")))
    }
}

fn post_case(c: &Case, id: &str) -> String {
    let d = dialect(id).expect("a dialect");
    post(&c.program, d.as_ref(), &c.settings, c.machine.as_ref())
        .unwrap_or_else(|e| panic!("{id}, {}: {}", c.name, e.message))
}

/// The number of tool changes after the first.
fn later_changes(p: &Program) -> usize {
    p.operations
        .windows(2)
        .filter(|w| w[0].tool.number != w[1].tool.number)
        .count()
}

/// Every check failure of all cases at once, so that one run shows them.
fn report(failures: Vec<String>) {
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

// ---------------------------------------------------------------------------
// grbl 1.1 through its own code on the host.

pub(crate) mod grbl_sim {
    use super::*;

    /// Runs the G-code through the grbl trace program.
    pub(crate) fn run(sim: &PathBuf, name: &str, gcode: &str) -> Run {
        let file = scratch(&format!("grbl-{}.nc", name.replace(' ', "-")));
        std::fs::write(&file, gcode).unwrap();
        let out = Command::new(sim)
            .arg(&file)
            .stdin(Stdio::null())
            .output()
            .expect("the grbl simulator runs");
        assert!(
            out.status.success(),
            "the grbl simulator failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let lines: Vec<String> = gcode.lines().map(str::to_string).collect();
        let mut run = Run {
            answers: vec![None; lines.len()],
            lines,
            // grbl computes in 32-bit floats: a few units in the last
            // place of numbers up to a metre.
            resolution: 1e-4,
            ..Run::default()
        };
        for l in String::from_utf8_lossy(&out.stdout).lines() {
            let mut w = l.splitn(3, ' ');
            let kind = w.next().unwrap_or("");
            let n: usize = w.next().and_then(|n| n.parse().ok()).unwrap_or(0);
            let rest = w.next().unwrap_or("");
            match kind {
                "R" if rest == "ok" || rest.starts_with("error:") => {
                    if let Some(a) = n.checked_sub(1).and_then(|i| run.answers.get_mut(i)) {
                        if a.is_none() {
                            *a = Some(rest.to_string());
                        } else {
                            run.alarms.push(format!("line {n} answered twice: {rest}"));
                        }
                    }
                }
                "R" if rest == "[MSG:Pgm End]" => {}
                "R" => run.alarms.push(format!("line {n}: {rest}")),
                "B" => {
                    let v: Vec<f64> = rest
                        .split_whitespace()
                        .skip(1)
                        .map(|x| x.parse().unwrap())
                        .collect();
                    let work = [v[3], v[4], v[5]];
                    run.path.push(work);
                    run.end = Some(work);
                }
                "P" => run.holds += 1,
                "T" => run
                    .realtime
                    .push((n, u8::from_str_radix(rest.trim(), 16).unwrap_or(0))),
                _ => run.alarms.push(format!("unknown record: {l}")),
            }
        }
        run
    }

    fn sim() -> Option<PathBuf> {
        simulator("MITCAD_GRBL_SIM")
    }

    #[test]
    #[ignore = "needs the grbl simulator: ctest core.cam_grbl_sim"]
    fn grbl_takes_every_line_and_follows_the_path() {
        let Some(sim) = sim() else { return };
        let mut failures = Vec::new();
        for c in cases(&FULL).into_iter().chain(plate_cases()) {
            let what = format!("grbl, {}", c.name);
            let run = run(&sim, &what, &post_case(&c, "grbl"));
            failures.extend(check_lines(&run, &what).err());
            failures.extend(check_path(&run, &c, &what).err());
            // A manual change stops the program for the operator.
            let manual = c
                .machine
                .as_ref()
                .is_none_or(|m| matches!(m.tool_changer, ToolChanger::Manual));
            if manual && run.holds != later_changes(&c.program) {
                failures.push(format!(
                    "{what}: {} holds for {} tool changes",
                    run.holds,
                    later_changes(&c.program)
                ));
            }
        }
        report(failures);
    }

    /// Copies turned about an axis (mitcad#7227): grbl goes to the end of
    /// each move the simulation plays, in its order, in both units.
    #[test]
    #[ignore = "needs the grbl simulator: ctest core.cam_grbl_sim"]
    fn grbl_cuts_the_copies_round_an_axis_where_the_simulation_does() {
        let Some(sim) = sim() else { return };
        let mut failures = Vec::new();
        for units in [Units::Millimetres, Units::Inches] {
            let mut c = case(ROUND, round_an_axis());
            c.settings.units = units;
            let what = format!("grbl, {}, {units:?}", c.name);
            let text = post_case(&c, "grbl");
            assert!(codes(&text).contains("G2") || codes(&text).contains("G3"));
            let run = run(&sim, &what, &text);
            failures.extend(check_lines(&run, &what).err());
            failures.extend(check_path(&run, &c, &what).err());
            failures.extend(check_places(&run, &c, &what).err());
        }
        report(failures);
    }

    #[test]
    #[ignore = "needs the grbl simulator: ctest core.cam_grbl_sim"]
    fn grbl_follows_the_dynamic_tool_length_offset() {
        let Some(sim) = sim() else { return };
        let mut c = case("plate with the length offset", plate());
        c.settings.tool_length_offset = Some(true);
        let what = "grbl, plate with the length offset";
        let run = run(&sim, what, &post_case(&c, "grbl"));
        let mut failures = Vec::new();
        failures.extend(check_lines(&run, what).err());
        // The work path is the program's although the machine's Z moves
        // by each tool's length.
        failures.extend(check_path(&run, &c, what).err());
        report(failures);
    }

    /// The other dialects' output through grbl: their common subset runs,
    /// and what grbl refuses is each dialect's own commands, which are
    /// listed here.
    #[test]
    #[ignore = "needs the grbl simulator: ctest core.cam_grbl_sim"]
    fn the_other_dialects_run_on_grbl_but_for_their_own_commands() {
        let Some(sim) = sim() else { return };
        // grbl has no M6 (grblHAL, Mach3, Mach4 and LinuxCNC change tools
        // with it), no tool table (G43 H), no path blending (G64) and no
        // tape marks; RepRapFirmware's message box, MillenniumOS's tool
        // table, its waiting spindle commands and its park are their own.
        let refused: [(&str, &[&str]); 6] = [
            ("grblhal", &["T M6"]),
            ("reprapfirmware", &["M291 P R S"]),
            ("millenniumos", &["G27", "M3.9 S", "M4000 P R S", "M5.9"]),
            ("mach3", &["G43 H", "T M6"]),
            ("mach4", &["G43 H", "T M6"]),
            ("linuxcnc", &["%", "G43 H", "G64 P", "T M6"]),
        ];
        let mut failures = Vec::new();
        for mut c in [
            case("bracket", bracket()),
            case("plate", plate()),
            case(MANY_WAYS, plate_of_many_ways(&FULL)),
        ] {
            for (id, words) in refused {
                // Mach3, Mach4 and LinuxCNC go up in machine coordinates.
                c.rises = dialect(id)
                    .expect("a dialect")
                    .rises_in_machine_coordinates();
                let what = format!("{id}, {}", c.name);
                let run = run(&sim, &what, &post_case(&c, id));
                let got = run.refused_constructs();
                if got != words {
                    failures.push(format!(
                        "{what}: grbl refused {got:?}, expected {words:?}:\n  {}",
                        run.refused().join("\n  ")
                    ));
                }
                if !run.alarms.is_empty() || !run.realtime.is_empty() {
                    failures.push(format!("{what}: {:?} {:?}", run.alarms, run.realtime));
                }
                if let Err(e) = check_path(&run, &c, &what) {
                    failures.push(e);
                }
            }
        }
        report(failures);
    }

    /// Canned drilling cycles asked for: grbl has none and writes the
    /// moves (taken and followed); the dialects that write cycles are
    /// refused them by grbl, which the test lists, and their path is not
    /// followed then.
    #[test]
    #[ignore = "needs the grbl simulator: ctest core.cam_grbl_sim"]
    fn canned_cycles_are_written_out_for_grbl_and_refused_by_it_elsewhere() {
        let Some(sim) = sim() else { return };
        let c = canned_many_ways(&FULL);
        let mut failures = Vec::new();
        let what = format!("grbl, {}", c.name);
        let own = run(&sim, &what, &post_case(&c, "grbl"));
        failures.extend(check_lines(&own, &what).err());
        failures.extend(check_path(&own, &c, &what).err());
        let refused: [(&str, &[&str]); 6] = [
            (
                "grblhal",
                &["G98 G73 X Y Z R Q F", "G98 G81 X Y Z R F", "T M6"],
            ),
            ("reprapfirmware", &["M291 P R S"]),
            (
                "millenniumos",
                &[
                    "G27",
                    "G73 X Y Z R Q F",
                    "G81 X Y Z R F",
                    "M3.9 S",
                    "M4000 P R S",
                    "M5.9",
                ],
            ),
            (
                "mach3",
                &["G43 H", "G98 G73 X Y Z R Q F", "G98 G81 X Y Z R F", "T M6"],
            ),
            (
                "mach4",
                &["G43 H", "G98 G73 X Y Z R Q F", "G98 G81 X Y Z R F", "T M6"],
            ),
            (
                "linuxcnc",
                &[
                    "%",
                    "G43 H",
                    "G64 P",
                    "G98 G73 X Y Z R Q F",
                    "G98 G81 X Y Z R F",
                    "T M6",
                ],
            ),
        ];
        // MillenniumOS's probing of the work zero is its own too.
        let mut probe = case("plate probed", plate());
        probe.settings.probe_work_zero = true;
        let what = format!("millenniumos, {}", probe.name);
        let got = run(&sim, &what, &post_case(&probe, "millenniumos")).refused_constructs();
        let words = ["G27", "G6600 W", "M3.9 S", "M4000 P R S", "M5.9"];
        if got != words {
            failures.push(format!("{what}: grbl refused {got:?}, expected {words:?}"));
        }
        for (id, words) in refused {
            let what = format!("{id}, {}", c.name);
            let run = run(&sim, &what, &post_case(&c, id));
            let got = run.refused_constructs();
            if got != words {
                failures.push(format!(
                    "{what}: grbl refused {got:?}, expected {words:?}:\n  {}",
                    run.refused().join("\n  ")
                ));
            }
        }
        report(failures);
    }
}

// ---------------------------------------------------------------------------
// grblHAL's simulator, streamed over its telnet port.

mod grblhal_sim {
    use super::*;

    /// Steps per millimetre the simulator is set to: its path's resolution.
    const STEPS_PER_MM: f64 = 1000.0;
    /// How long a line may take before the stream asks for the status.
    const QUIET: Duration = Duration::from_millis(150);
    /// How long the controller may go without progress (see `Progress`)
    /// before the run fails as a simulator that stopped answering. The
    /// whole run has no limit of its own: on a loaded machine a long
    /// program takes minutes and keeps progressing (mitcad#2773).
    const STALL: Duration = Duration::from_secs(60);
    /// The jog there and back that starts the stepper's last segments when
    /// it stopped short of the planner's last target (see `Sim::finish`):
    /// one step (1 / `STEPS_PER_MM` mm) along X and back.
    const NUDGE: [&str; 2] = ["$J=G91 G21 X0.001 F100", "$J=G91 G21 X-0.001 F100"];
    /// How many times the end may need it before its position is checked
    /// as it stands.
    const NUDGES: usize = 3;

    /// When the controller last made progress: an answer or a message,
    /// or a status report whose state, machine position or free planner
    /// blocks differ from the last one. A controller that answers status
    /// requests with the same report over and over makes none.
    struct Progress {
        at: Instant,
        /// The last status report's state, position and planner.
        status: String,
    }

    impl Progress {
        fn new(now: Instant) -> Progress {
            Progress {
                at: now,
                status: String::new(),
            }
        }

        /// Notes a line from the controller, taken at `now`, and returns
        /// whether it is progress.
        fn saw(&mut self, line: &str, now: Instant) -> bool {
            if line.starts_with('<') {
                let key = progress_key(line);
                if key == self.status {
                    return false;
                }
                self.status = key;
            }
            self.at = now;
            true
        }

        /// Whether the controller made no progress for `STALL` up to `now`.
        fn stalled(&self, now: Instant) -> bool {
            now.saturating_duration_since(self.at) >= STALL
        }
    }

    /// The fields of a status report that show progress: the state, the
    /// machine position and the free planner blocks. The others (feed and
    /// speed, the work offset and overrides sent every few reports) may
    /// change while nothing moves.
    fn progress_key(status: &str) -> String {
        let s = status.trim_start_matches('<').trim_end_matches('>');
        let mut fields = s.split('|');
        let mut key = fields.next().unwrap_or("").to_string();
        for f in fields.filter(|f| f.starts_with("MPos:") || f.starts_with("Bf:")) {
            key.push('|');
            key.push_str(f);
        }
        key
    }

    /// What was sent and received last, for the message of a run that
    /// stands still: how it came there, and what was said since.
    #[derive(Default)]
    struct Exchange {
        /// The last `LEAD` lines up to the last progress.
        before: VecDeque<String>,
        /// The first and the last `EDGE` lines since then.
        since: VecDeque<String>,
        /// The lines left out between those.
        left_out: usize,
        /// The status reports since the last progress.
        reports: usize,
    }

    impl Exchange {
        const LEAD: usize = 40;
        const EDGE: usize = 12;

        fn note(&mut self, line: String) {
            self.since.push_back(line);
            if self.since.len() > 2 * Self::EDGE {
                self.since.remove(Self::EDGE);
                self.left_out += 1;
            }
        }

        /// The last line noted was progress.
        fn progressed(&mut self) {
            self.mark_left_out();
            self.before.append(&mut self.since);
            while self.before.len() > Self::LEAD {
                self.before.pop_front();
            }
            self.reports = 0;
        }

        /// Puts the number of the lines left out in their place.
        fn mark_left_out(&mut self) {
            if self.left_out > 0 {
                let text = format!("... {} more", self.left_out);
                self.since.insert(Self::EDGE, text);
                self.left_out = 0;
            }
        }
    }

    struct Sim {
        child: Child,
        stream: TcpStream,
        pending: String,
        started: Instant,
        progress: Progress,
        /// The planner's blocks; 0 until known.
        capacity: u32,
        /// How often the stepper was started again (see `restart`).
        restarts: usize,
        exchange: Exchange,
        /// The last status report.
        report: String,
        /// What the stream waits for.
        waiting: String,
        /// The program's line sent last, from 1; 0 before the first.
        at_line: usize,
    }

    impl Sim {
        /// `test`: a short name of the test's own for its files.
        fn start(sim: &PathBuf, test: &str) -> (Sim, PathBuf) {
            let port = TcpListener::bind("127.0.0.1:0")
                .unwrap()
                .local_addr()
                .unwrap()
                .port();
            // The simulator takes a settings file name of at most 127
            // characters: short names in the scratch folder, which the
            // simulator runs in. `core.cam_grblhal_sim` and
            // `core.cam_grblhal_long_sim` run beside each other as two
            // processes, each counting its runs from 0: without the
            // test's name in them, one read the blocks of the other's
            // program (mitcad#6197).
            static RUNS: AtomicUsize = AtomicUsize::new(0);
            let n = RUNS.fetch_add(1, Ordering::Relaxed);
            let files = format!("grblhal-{test}-{n}");
            let eeprom = format!("{files}.eeprom");
            let dir = scratch("");
            // Default settings every run.
            std::fs::write(dir.join(&eeprom), b"").unwrap();
            let blocks = dir.join(format!("{files}.blocks"));
            let child = Command::new(sim)
                .current_dir(&dir)
                .args(["-t", "0", "-n", "-p", &port.to_string(), "-e", &eeprom])
                .arg("-b")
                .arg(format!("{files}.blocks"))
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("the grblHAL simulator starts");
            let started = Instant::now();
            let mut child = child;
            let stream = loop {
                match TcpStream::connect(("127.0.0.1", port)) {
                    Ok(s) => break s,
                    Err(e) => {
                        if let Ok(Some(status)) = child.try_wait() {
                            panic!("the grblHAL simulator ended at its start: {status}");
                        }
                        assert!(
                            started.elapsed() < Duration::from_secs(20),
                            "the grblHAL simulator does not listen: {e}"
                        );
                        std::thread::sleep(Duration::from_millis(20));
                    }
                }
            };
            stream.set_read_timeout(Some(QUIET)).unwrap();
            stream.set_nodelay(true).unwrap();
            let mut s = Sim {
                child,
                stream,
                pending: String::new(),
                started,
                progress: Progress::new(started),
                capacity: 0,
                restarts: 0,
                exchange: Exchange::default(),
                report: String::new(),
                waiting: "the first status report".into(),
                at_line: 0,
            };
            s.skip_startup();
            (s, blocks)
        }

        /// Drops what the controller says while it starts, up to its first
        /// status report. The empty settings file makes it restore the
        /// defaults and report `error:7` (a settings read failed); then
        /// come its banner and an unlock message. The simulator takes the
        /// connection at the controller's first main loop pass and sends
        /// what its simulated serial port has not yet sent by then, so how
        /// much of this reaches the test depends on how the two threads
        /// are scheduled: on a loaded machine the `error:7` came after the
        /// connection and was taken for the answer to `$X`. A status
        /// report comes only from the main loop, through the same port,
        /// after every start-up line.
        fn skip_startup(&mut self) {
            self.status(&mut Vec::new());
        }

        /// The next line from the controller, `None` after a quiet spell.
        fn line(&mut self) -> Option<String> {
            loop {
                if let Some(i) = self.pending.find('\n') {
                    let l = self.pending[..i].trim().to_string();
                    self.pending.drain(..=i);
                    if l.is_empty() {
                        continue;
                    }
                    self.note('<', &l);
                    if l.starts_with('<') {
                        self.report.clone_from(&l);
                    }
                    if self.progress.saw(&l, Instant::now()) {
                        self.exchange.progressed();
                    } else {
                        self.exchange.reports += 1;
                    }
                    return Some(l);
                }
                if self.progress.stalled(Instant::now()) {
                    panic!("{}", self.standstill());
                }
                let mut buf = [0u8; 4096];
                match self.stream.read(&mut buf) {
                    Ok(0) => panic!("the grblHAL simulator closed the connection"),
                    Ok(n) => self.pending.push_str(&String::from_utf8_lossy(&buf[..n])),
                    Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                        return None;
                    }
                    Err(e) => panic!("reading from the grblHAL simulator: {e}"),
                }
            }
        }

        /// Notes a line sent (`>`) or received (`<`), and prints it with
        /// `MITCAD_SIM_DEBUG` set.
        fn note(&mut self, way: char, text: &str) {
            let line = format!("{:.3} {way} {text}", self.started.elapsed().as_secs_f64());
            if std::env::var_os("MITCAD_SIM_DEBUG").is_some() {
                eprintln!("{line}");
            }
            self.exchange.note(line);
        }

        /// What was seen of a run without progress: whether the controller
        /// still answers, what the stream waits for, the planner, the
        /// stepper's restarts and the exchange around the last progress.
        fn standstill(&mut self) -> String {
            let answers = match self.exchange.reports {
                0 => "it says nothing any more".to_string(),
                n => format!(
                    "it still answers, {n} status reports with the same state, position and planner"
                ),
            };
            let free = planner_free(&self.report).map_or("unknown".into(), |f| f.to_string());
            self.exchange.mark_left_out();
            let list = |lines: &VecDeque<String>| -> String {
                lines.iter().map(|l| format!("\n    {l}")).collect()
            };
            format!(
                "the grblHAL simulator made no progress for {} s: {answers}\n  \
                 waiting for {}, at line {} of the program\n  \
                 last status report: {}\n  \
                 free planner blocks: {free} of {}\n  \
                 stepper started again: {} times\n  \
                 up to the last progress:{}\n  \
                 since then:{}",
                STALL.as_secs(),
                self.waiting,
                self.at_line,
                self.report,
                self.capacity,
                self.restarts,
                list(&self.exchange.before),
                list(&self.exchange.since),
            )
        }

        fn send(&mut self, bytes: &[u8]) {
            self.note('>', &format!("{:?}", String::from_utf8_lossy(bytes)));
            self.stream.write_all(bytes).unwrap();
        }

        /// A status report: `<State|MPos:x,y,z|...>`.
        fn status(&mut self, others: &mut Vec<String>) -> String {
            self.send(b"?");
            loop {
                match self.line() {
                    Some(l) if l.starts_with('<') => return l,
                    Some(l) => others.push(l),
                    None => self.send(b"?"),
                }
            }
        }

        /// Sends a line and waits for its answer, resuming a hold (a tool
        /// change, a pause) as the operator would; other lines go to
        /// `others`.
        fn command(&mut self, text: &str, others: &mut Vec<String>, holds: &mut usize) -> String {
            self.waiting = format!("the answer to {text:?}");
            self.send(format!("{text}\n").as_bytes());
            loop {
                match self.line() {
                    Some(l) if is_answer(&l) => return l,
                    Some(l) => others.push(l),
                    None => {
                        let s = self.status(others);
                        // The answer may have come before the status.
                        if let Some(i) = others.iter().position(|l| is_answer(l)) {
                            return others.remove(i);
                        }
                        if s.starts_with("<Hold") || s.starts_with("<Tool") {
                            *holds += 1;
                            self.send(b"~");
                        } else if s.starts_with("<Alarm") {
                            others.push(s);
                            return "no answer (alarm)".into();
                        } else {
                            self.restart(&s);
                        }
                    }
                }
            }
        }
    }

    impl Drop for Sim {
        /// A failed check leaves no simulator running.
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    impl Sim {
        /// Waits until the machine is idle with nothing left in the
        /// planner (or in an alarm) and returns that status.
        fn settle(&mut self, others: &mut Vec<String>) -> String {
            self.waiting = "the end of the motion".into();
            loop {
                let st = self.status(others);
                if st.starts_with("<Alarm")
                    || (st.starts_with("<Idle") && planner_free(&st) == Some(self.capacity))
                {
                    return st;
                }
                self.restart(&st);
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        /// Starts the stepper again when the machine is idle with blocks
        /// left in the planner. As fast as it can (`-t 0`), the simulated
        /// processor's clock can run ahead of the thread that prepares the
        /// stepper's segments, which then runs dry and stops, a thing of
        /// the simulation that real hardware with one clock does not do;
        /// the blocks' targets are unchanged.
        fn restart(&mut self, status: &str) {
            if status.starts_with("<Idle")
                && planner_free(status).is_some_and(|f| f < self.capacity)
            {
                self.restarts += 1;
                self.send(b"~");
            }
        }

        /// Lets the stepper run the program's last segments when the
        /// machine is idle with an empty planner but short of the planner's
        /// last target (mitcad#2931), and returns how many times it did.
        ///
        /// The thread that prepares the stepper's segments takes a planner
        /// block's last segments and drops the block from the planner when
        /// it has prepared them. On a loaded host, with the simulated clock
        /// running as fast as it can, the stepper can empty its segment
        /// buffer while that thread is still preparing the last block: the
        /// stepper stops and reports the cycle complete, the last segments
        /// (the end of the deceleration, a few hundredths of a millimetre)
        /// go into the buffer after it and the block leaves the planner. The
        /// machine then reports `Idle` with an empty planner and its
        /// position short of the program's end, and grblHAL's cycle start
        /// (`~`) starts the stepper only when the planner holds a block, so
        /// nothing would run them. Waiting longer changes nothing.
        ///
        /// A new block runs the buffer's segments first: a jog of one step
        /// and back gives the planner one, the stepper runs the program's
        /// last segments and then the jog, and the machine ends where the
        /// program does. Its position is still the controller's own report
        /// after its own motion, checked exactly; the jog's blocks are not
        /// part of the path (the path is read before it). A position the
        /// stepper really lost stays short and fails the check.
        fn finish(&mut self, last: &mut String, planned: &[P3], others: &mut Vec<String>) -> usize {
            let mut n = 0;
            while n < NUDGES && last.starts_with("<Idle") && short_of_plan(last, planned) {
                n += 1;
                for jog in NUDGE {
                    let a = self.command(jog, others, &mut 0);
                    if a != "ok" {
                        others.push(format!("{jog}: {a}"));
                        return n;
                    }
                    *last = self.settle(others);
                }
            }
            n
        }
    }

    /// The planner's targets in steps from the simulator's block file: a
    /// line per block, `x, y, z, entry speed²`, the axes' steps from where
    /// the simulator started.
    fn block_steps(text: &str) -> Vec<P3> {
        text.lines()
            .filter_map(|l| {
                let v: Vec<f64> = l
                    .split(',')
                    .take(3)
                    .filter_map(|x| x.trim().parse().ok())
                    .collect();
                (v.len() == 3).then(|| [v[0], v[1], v[2]])
            })
            .collect()
    }

    /// Whether a status report's machine position is not the planner's
    /// last target (`planned`, steps); false without either.
    fn short_of_plan(status: &str, planned: &[P3]) -> bool {
        let (Some(at), Some(end)) = (mpos(status), planned.last()) else {
            return false;
        };
        (0..3).any(|k| (at[k] * STEPS_PER_MM - end[k]).abs() >= 0.5)
    }

    /// The free planner blocks of a status report (`Bf:blocks,bytes`).
    fn planner_free(status: &str) -> Option<u32> {
        let bf = status.split('|').find_map(|f| f.strip_prefix("Bf:"))?;
        bf.split([',', '>']).next()?.parse().ok()
    }

    fn is_answer(line: &str) -> bool {
        line == "ok" || line.starts_with("error:")
    }

    fn mpos(status: &str) -> Option<P3> {
        let m = status.split('|').find_map(|f| f.strip_prefix("MPos:"))?;
        let v: Vec<f64> = m
            .trim_end_matches('>')
            .split(',')
            .filter_map(|x| x.parse().ok())
            .collect();
        (v.len() >= 3).then(|| [v[0], v[1], v[2]])
    }

    /// Streams the G-code to grblHAL's simulator, its files named after
    /// `test`.
    pub(crate) fn run(sim: &PathBuf, test: &str, name: &str, gcode: &str) -> Run {
        let (mut s, blocks) = Sim::start(sim, test);
        // The program beside the simulator's files, to look at.
        std::fs::write(
            blocks.with_extension("nc"),
            format!("({})\n{gcode}", name.replace(['(', ')'], "")),
        )
        .unwrap();
        let mut others = Vec::new();
        let mut holds = 0;
        let setup = [
            "$X".to_string(),
            format!("$100={STEPS_PER_MM}"),
            format!("$101={STEPS_PER_MM}"),
            format!("$102={STEPS_PER_MM}"),
        ];
        for l in &setup {
            let a = s.command(l, &mut others, &mut holds);
            assert!(a == "ok", "grblHAL setting {l}: {a}");
        }
        others.clear();
        // The planner's size: its free blocks when nothing moves.
        s.waiting = "a status report".into();
        let first = s.status(&mut others);
        s.capacity = planner_free(&first).expect("the status reports the planner");
        let lines: Vec<String> = gcode.lines().map(str::to_string).collect();
        let mut run = Run {
            resolution: 0.5 / STEPS_PER_MM,
            ..Run::default()
        };
        for (i, l) in lines.iter().enumerate() {
            if let Some(c) = l
                .bytes()
                .find(|&c| matches!(c, b'?' | b'!' | b'~' | 0x18) || c > 0x7f)
            {
                // A realtime command would act at once; the line goes
                // without it.
                run.realtime.push((i + 1, c));
            }
            let clean: String = l
                .chars()
                .filter(|&c| !matches!(c, '?' | '!' | '~' | '\u{18}') && c.is_ascii())
                .collect();
            // A sender lets the motion end before a tool change or a
            // pause; the simulator can lose a block that is still running
            // when an M6 holds it.
            let code = clean.split('(').next().unwrap_or("");
            if code
                .split_whitespace()
                .any(|w| matches!(w, "M6" | "M0" | "M1" | "M06" | "M00" | "M01"))
            {
                s.settle(&mut others);
            }
            s.at_line = i + 1;
            let a = s.command(&clean, &mut others, &mut holds);
            run.answers.push(Some(a));
        }
        // Wait for the motion to end: the machine idle, the planner empty
        // and the stepper at the planner's last target; the final position
        // is the controller's own report.
        let mut last = s.settle(&mut others);
        // The program's blocks, before the jog of `finish`.
        let planned = block_steps(&std::fs::read_to_string(&blocks).unwrap_or_default());
        let nudges = s.finish(&mut last, &planned, &mut others);
        if s.restarts > 0 {
            println!(
                "{name}: the simulator's stepper was started again {} times",
                s.restarts
            );
        }
        if nudges > 0 {
            println!(
                "{name}: the simulator's stepper stopped short of the planner's end; \
                 its last segments were started with a jog of one step and back {nudges} times"
            );
        }
        let end = if last.starts_with("<Idle") {
            mpos(&last)
        } else {
            others.push(last);
            None
        };
        s.waiting = "the simulator's own end".into();
        s.send(&[0x06]);
        // Its end is bounded too: within `STALL` of its last progress.
        let ok = loop {
            if let Some(status) = s.child.try_wait().expect("the grblHAL simulator ends") {
                break status;
            }
            if s.progress.stalled(Instant::now()) {
                panic!("{}", s.standstill());
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        assert!(ok.success(), "the grblHAL simulator failed: {ok}");
        run.lines = lines;
        run.alarms = others
            .into_iter()
            .filter(|l| !l.starts_with("[MSG:Pgm End") && l != "[MSG:]" && !l.starts_with('<'))
            .collect();
        run.holds = holds;
        run.end = end;
        // The path: the program's planner blocks in millimetres.
        run.path = planned
            .iter()
            .map(|q| {
                [
                    q[0] / STEPS_PER_MM,
                    q[1] / STEPS_PER_MM,
                    q[2] / STEPS_PER_MM,
                ]
            })
            .collect();
        run
    }

    pub(super) fn sim() -> Option<PathBuf> {
        simulator("MITCAD_GRBLHAL_SIM")
    }

    /// Runs each case in each of its dialects' output, printing how long
    /// it took, and checks every line and the path. `test` names the
    /// simulator's files, another in each test.
    pub(super) fn check_all(sim: &PathBuf, test: &str, cases: Vec<(Case, &[&str])>) {
        let mut failures = Vec::new();
        for (c, ids) in cases {
            for id in ids {
                let what = format!("{id}, {}", c.name);
                let gcode = post_case(&c, id);
                let started = Instant::now();
                let run = run(sim, test, &what, &gcode);
                println!(
                    "{what}: {} lines in {:.1} s",
                    gcode.lines().count(),
                    started.elapsed().as_secs_f64()
                );
                failures.extend(check_lines(&run, &what).err());
                failures.extend(check_path(&run, &c, &what).err());
            }
        }
        report(failures);
    }

    /// Every way of posting in grblHAL's own output, the plate of many ways
    /// with its short areas; and grbl's output of the bracket, whose change
    /// by `M0` grblHAL's own post does not write (grbl's other lines are
    /// those of grblHAL's output, and all of them run on grbl).
    #[test]
    #[ignore = "needs the grblHAL simulator: ctest core.cam_grblhal_sim"]
    fn grblhal_takes_every_line_and_follows_the_path() {
        let Some(sim) = sim() else { return };
        // grblHAL has mist coolant (M7), which grbl's standard build lacks.
        let mut p = bracket();
        p.operations[1].coolant = Coolant::Mist;
        let mist = with_a_dwell("bracket with mist coolant and a spin-up dwell", p);
        let all = cases(&SHORT)
            .into_iter()
            // Lines alone: every other program has them too.
            .filter(|c| c.settings.arcs)
            .map(|c| {
                let ids = if c.name == "bracket" {
                    &["grblhal", "grbl"][..]
                } else {
                    &["grblhal"][..]
                };
                (c, ids)
            })
            .chain([
                (
                    from_a_rack("bracket from a rack, parked", bracket()),
                    &["grblhal"][..],
                ),
                (mist, &["grblhal"][..]),
                (canned_many_ways(&SHORT), &["grblhal"][..]),
            ])
            .collect();
        check_all(&sim, "short", all);
    }

    #[test]
    #[ignore = "needs the grblHAL simulator: ctest core.cam_grblhal_sim"]
    fn grblhal_ends_above_the_part_by_the_last_tool_s_length() {
        let Some(sim) = sim() else { return };
        let mut c = case("bracket with the length offset", bracket());
        c.settings.tool_length_offset = Some(true);
        let what = "grblhal, bracket with the length offset";
        let run = run(&sim, "length", what, &post_case(&c, "grblhal"));
        check_lines(&run, what).unwrap();
        // grblHAL reports the machine position: the work position plus the
        // last tool's length (G43.1 Z).
        let last = &c.program.operations.last().unwrap().tool;
        let mut e = expected(&c).end;
        e[2] += last.length;
        let end = run.end.expect("a position");
        let tol = rounding(&c.settings) + run.resolution;
        assert!(
            (0..3).all(|k| (end[k] - e[k]).abs() <= tol),
            "ends at {end:?}, expected {e:?}"
        );
    }

    // The end of the motion, without the simulator (mitcad#2931).

    // The time limit, without the simulator (mitcad#2773).

    #[test]
    fn a_simulator_that_stops_answering_fails_in_bounded_time() {
        let t0 = Instant::now();
        let secs = |s: u64| t0 + Duration::from_secs(s);
        // Nothing at all from it.
        assert!(Progress::new(t0).stalled(t0 + STALL));
        // It answers status requests, always with the same state, position
        // and planner; the fields that come and go are no progress.
        let mut p = Progress::new(t0);
        p.saw("ok", secs(1));
        p.saw("<Idle|MPos:1.000,2.000,3.000|Bf:34,1024|FS:0,0>", secs(2));
        for s in 3..200u64 {
            let report = if s % 2 == 0 {
                "<Idle|MPos:1.000,2.000,3.000|Bf:34,1024|FS:0,0>"
            } else {
                "<Idle|MPos:1.000,2.000,3.000|Bf:34,1024|FS:0,0|WCO:0.000,0.000,0.000|Ov:100,100,100>"
            };
            p.saw(report, secs(s));
        }
        assert!(!p.stalled(secs(2) + STALL - Duration::from_millis(1)));
        assert!(p.stalled(secs(2) + STALL));
        // A changed state, position or planner is progress again.
        for report in [
            "<Hold:0|MPos:1.000,2.000,3.000|Bf:34,1024|FS:0,0>",
            "<Hold:0|MPos:1.000,2.000,3.001|Bf:34,1024|FS:0,0>",
            "<Hold:0|MPos:1.000,2.000,3.001|Bf:33,1024|FS:0,0>",
        ] {
            let mut q = Progress::new(t0);
            q.saw("<Idle|MPos:1.000,2.000,3.000|Bf:34,1024|FS:0,0>", t0);
            q.saw(report, secs(10));
            assert!(!q.stalled(t0 + STALL), "{report} is no progress");
        }
    }
}

// ---------------------------------------------------------------------------
// grblHAL's long programs (mitcad#6058).

mod grblhal_long_sim {
    use super::grblhal_sim::{check_all, sim};
    use super::*;

    /// What `core.cam_grblhal_sim` leaves out for its length: the plate of
    /// many ways at its full size in grblHAL's output, in millimetres, in
    /// inches and with the canned cycles.
    #[test]
    #[ignore = "needs the grblHAL simulator: ctest core.cam_grblhal_long_sim"]
    fn grblhal_takes_every_line_of_the_long_programs() {
        let Some(sim) = sim() else { return };
        let all: Vec<(Case, &[&str])> = cases(&FULL)
            .into_iter()
            .filter(|c| c.name.starts_with(MANY_WAYS))
            .chain([canned_many_ways(&FULL)])
            .map(|c| (c, &["grblhal"][..]))
            .collect();
        assert_eq!(all.len(), 3);
        check_all(&sim, "long", all);
    }
}
