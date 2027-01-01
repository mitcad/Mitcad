// SPDX-License-Identifier: MIT
//! CAM for MitCad (docs/cam.md): tools and the tool library, the machine
//! model with its collision zones and tool changer, the toolpaths of the
//! 2.5-axis milling operations, and the post-processors that write them
//! as the G-code of a controller; turning on a 2-axis lathe in
//! [`turning`].
//!
//! The crate knows no document: the model and the api give it planar
//! outlines (from faces, sketches and the stock) in the work coordinates
//! and keep its operations; it gives back toolpaths, findings and G-code.
//! Lengths are millimetres and feeds millimetres per minute throughout;
//! a post-processor writes inches when asked.

pub mod clamp;
pub mod containment;
pub mod geom;
pub mod machine;
pub mod ops;
pub mod pattern;
#[cfg(test)]
mod pattern_tests;
#[cfg(test)]
mod pattern_turn_tests;
pub mod post;
pub mod program;
// Sort by tool (PT3).
pub mod sort;
#[cfg(test)]
mod sort_tests;
// The machine's table (FX1).
pub mod table;
pub mod tool;
pub mod toolpath;
// The spindle assembly and its collisions along a program (mitcad#1013,
// phase 2).
pub mod collision;
pub mod spindle;
// A Cancel while toolpaths are planned.
pub mod stop;

pub use geom::{Contour, Region, Vertex};
pub use machine::{FindingKind, Machine, PlacedFinding, Placement, ToolChanger, check};
pub use post::{PostProcessor, PostSettings, Units, dialect, dialects, post};
pub use program::{Coolant, Program, ProgramOp, SpindleDirection};
pub use tool::{Cutting, EntryFeeds, Tool, ToolLibrary, ToolShape};
pub use toolpath::{CycleKind, DrillCycle, Move, Toolpath};
// The spindle assembly and its collisions (mitcad#1013, phase 2).
pub use collision::{
    Collision, CollisionOptions, CollisionReport, Obstacle, ObstacleKind, TriMesh,
    check_collisions, check_collisions_per_operation,
};
pub use post::{MoveLines, Posted, post_with_lines};
pub use spindle::{PartKind, SpindleAssembly, SpindleModel, SpindlePart};
// The stock as it is cut: a height-map simulation (mitcad#1013, phase 3).
pub mod stock;
pub use collision::StockModel;
pub use stock::{
    Cutter, Grid, HeightMap, Place, RapidCut, Remaining, rapid_cuts_alone, remaining, simulate,
};
// The G-code reader and the check of the tool changes' moves (mitcad#1013,
// phase 3).
pub mod gcode;
pub use collision::{
    ChangeMove, UncheckedMove, UnknownPosition, check_tool_changes,
    check_tool_changes_per_operation, check_with_tool_changes,
};
pub use gcode::{GMove, GcodeError, GcodeReader, ToolWord};
pub use post::ChangeLines;
// The way back to the work zero of a post that ends there (mitcad#8002).
pub use post::work_zero_return;
// Turning on a 2-axis lathe (mitcad#1869).
pub mod turning;
pub use turning::{Lathe, TurnPath, TurningProgram, TurningTool, turning_dialect, turning_post};
// Cutting a nested cut sheet with a plasma torch on grbl 1.1 (mitcad#2553).
pub mod sheet_cut;
// Posts of the user's own and the changed lines of a repeat post
// (mitcad#2838).
pub mod my_post;
pub use my_post::MyPost;
// The speeds and feeds calculator; a program's timeline for the playback.
pub mod cutting_data;
// Tool holders: the holder library's revolved outlines (TL6a).
pub mod holder;
pub mod playback;
pub mod timeline;
// Router bits: the profiles of the tool library's router bits, which Router
// Edge cuts in the model (mitcad#2604).
pub mod router;
pub use router::{BitSegment, RouterBit, RouterProfile};
// The area faces cover seen down the tool axis: a 3-axis operation's
// Boundary of curved or sloped faces (mitcad#5415).
pub mod covered;
#[cfg(test)]
mod covered_tests;

/// Why an operation or a post run could not be made: `message` says it
/// in words for the person using the app; `at`, when the refusal is about
/// a place (a lead or an extension that runs into the part, mitcad#3079),
/// that place in work coordinates, for the caller to show (the message
/// never gives coordinates); `detail` the same sentence for agents and the
/// log, where theirs is worded otherwise (a height without its unit,
/// mitcad#6648).
#[derive(Clone, Debug, PartialEq)]
pub struct CamError {
    pub message: String,
    pub at: Option<[f64; 3]>,
    pub detail: Option<String>,
    /// There is only nothing to cut where the operation was asked to: of
    /// several areas the others can still be cut.
    pub nothing: bool,
}

/// What an operation that was made tells about a place in it (mitcad#6644):
/// `message` for the person, without coordinates; `at` the place in work
/// coordinates, for the caller to show; `detail` the same sentence with the
/// coordinates, for agents and the log.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedNote {
    pub message: String,
    pub detail: String,
    pub at: [f64; 3],
}

// (A place's coordinates are finite numbers: an error equals itself.)
impl Eq for CamError {}

impl CamError {
    pub fn new(message: impl Into<String>) -> Self {
        CamError {
            message: message.into(),
            at: None,
            detail: None,
            nothing: false,
        }
    }

    /// The refusal of an area with nothing to cut in it.
    pub fn nothing(message: impl Into<String>) -> Self {
        CamError {
            nothing: true,
            ..CamError::new(message)
        }
    }

    /// The refusal about the place `at` (work coordinates).
    pub fn placed_at(mut self, at: [f64; 3]) -> Self {
        self.at = Some(at);
        self
    }

    /// The refusal with `detail` for agents and the log (mitcad#6648).
    pub fn detailed(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

impl std::fmt::Display for CamError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CamError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::{Bounds, Spindle, Zone};
    use crate::ops::{ContourOp, Depths, Direction, Heights, PocketOp, Side};

    /// A plate 80 x 50 with a pocket and a hole, cut out: the operations,
    /// the program, the machine check and every dialect's G-code.
    #[test]
    fn a_plate_goes_from_outlines_to_gcode_for_every_controller() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let cutting = Cutting {
            spindle_rpm: 18000.0,
            feed: 1200.0,
            plunge_feed: 300.0,
            ramp_feed: None,
        };
        let heights = Heights {
            clearance: 10.0,
            retract: 2.0,
            feed: None,
        };
        let pocket = PocketOp {
            region: Region::new(
                Contour::rectangle([10.0, 10.0], [50.0, 40.0]),
                vec![Contour::circle([30.0, 25.0], 4.0)],
            ),
            stepover: None,
            direction: Direction::Climb,
            depths: Depths {
                top: 0.0,
                bottom: -5.0,
                step_down: 2.5,
            },
            heights,
            stock_to_leave: 0.0,
            cutting,
            entry: ops::Entry::Plunge,
            adaptive: None,
            finish: Default::default(),
        };
        let outline = ContourOp {
            contours: vec![Contour::rectangle([0.0, 0.0], [80.0, 50.0])],
            side: Side::Outside,
            direction: Direction::Climb,
            depths: Depths {
                top: 0.0,
                bottom: -12.0,
                step_down: 4.0,
            },
            heights,
            stock_to_leave: 0.0,
            cutting,
            entry: ops::Entry::Plunge,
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
        };
        let mut program = Program::new("Plate", 15.0);
        for (name, path) in [
            ("Pocket 1", ops::pocket(&pocket, &tool).unwrap()),
            ("Contour 1", ops::contour(&outline, &tool).unwrap()),
        ] {
            program.operations.push(ProgramOp {
                copy: None,
                name: name.into(),
                tool: tool.clone(),
                spindle_rpm: 18000.0,
                spindle: SpindleDirection::Cw,
                coolant: Coolant::Off,
                toolpath: path,
                notes: String::new(),
            });
        }
        let machine = Machine {
            name: "Router".into(),
            controller: "grblhal".into(),
            travel: Bounds {
                min: [0.0, 0.0, -150.0],
                max: [800.0, 800.0, 0.0],
            },
            spindle: Spindle {
                min_rpm: 8000.0,
                max_rpm: 24000.0,
                spin_up_seconds: 3.0,
                nose_diameter: 50.0,
                nose_length: 80.0,
                power_kw: None,
            },
            max_feed: 5000.0,
            rapid_feed: 8000.0,
            rigidity: None,
            zones: vec![Zone {
                name: "the left clamp".into(),
                bounds: Bounds {
                    min: [40.0, 120.0, -150.0],
                    max: [80.0, 160.0, -80.0],
                },
            }],
            tool_changer: ToolChanger::Manual,
            park: None,
            table: None,
            lathe: None,
            tool_change_z: None,
            acceleration: None,
            corner_tolerance: None,
            max_feed_z: None,
            acceleration_z: None,
        };
        // The stock's corner at (100, 100), its top 100 mm down: the clamp
        // is 20 mm off the stock's left side and 20 mm above its top,
        // clear of the cutter running outside the outline (and of the
        // pocket's nose) but not of the 25 mm radius nose above the
        // outline's cut.
        let placement = Placement {
            work_origin: [100.0, 100.0, -100.0],
        };
        let findings = check(&machine, &program, &placement);
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(
            findings[0].message,
            "Contour 1: the spindle runs into the left clamp."
        );
        assert_eq!(findings[0].operation, 1);
        for d in dialects() {
            let g = post(
                &program,
                d.as_ref(),
                &PostSettings::default(),
                Some(&machine),
            )
            .unwrap();
            assert!(g.lines().count() > 50, "{}", d.id());
            assert!(
                g.lines()
                    .any(|l| l.starts_with("G3 ") || l.starts_with("G2 ")),
                "{}",
                d.id()
            );
        }
        let total = program
            .operations
            .iter()
            .map(|o| o.toolpath.duration(machine.rapid_feed))
            .sum::<f64>();
        assert!(total > 1.0 && total < 10.0, "{total} minutes");
    }
}
