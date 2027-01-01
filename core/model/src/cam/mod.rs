// SPDX-License-Identifier: MIT
//! CAM kept with the design (mitcad#1013, `docs/cam.md`, "Data model"):
//! setups of the stock, each with its work coordinates, its machine, its
//! post settings and its ordered operations, and the machines the setups
//! use, copied into the design with their tool libraries. None of it is on
//! the timeline: editing CAM never recomputes the model, and the model's
//! recompute never computes toolpaths. Each operation records the
//! fingerprint of its inputs when its toolpath is generated, so that a
//! change of the model (or of the operation) marks it out of date.
//!
//! The toolpaths themselves are computed by the crate `mitcad-cam`
//! ([`engine`]) from the planar outlines the crate `mitcad-model-cam`
//! above this one makes (its `document/cam.rs` and `cam/outline.rs`, with
//! the document's CAM commands, mitcad#6409); they are not saved.
//!
//! Values the user types (depths, feeds, margins) are [`CamValue`]s: a
//! JSON number (millimetres, mm/min, rpm or degrees) or an expression
//! with units that the design's parameters evaluate (`"0.25 in"`,
//! `"thickness + 1"`), so that inch users enter inches and the operation
//! follows the parameters.
//!
//! The machine library (a machine with its tools per file, in the user's
//! folder and in the project's) is in [`library`].

pub mod library;
pub(crate) mod part_table;
// Turn Finishing into undercuts: the Plunge choice (mitcad#2503).
pub mod plunge;
pub use plunge::{PLUNGE_CLEARANCE, Plunge};
// Parts nested on stock sheets, a setup per sheet (mitcad#3362).
pub mod nest;
pub use nest::{CamNest, NestSheetRef};
// The values typed in setups and operations, each listed once (mitcad#6617).
mod values;
// Toolpath patterns: several parts from one program (PT1).
pub mod pattern;
pub use pattern::{
    CamPattern, CamPatternAxis, CamPatternDirection, CamPatternKind, CopyCount, PickedAxis,
    PickedDirection,
};
pub mod tool_library;
mod tool_profile;
// A setup's post settings with whether its units were chosen (mitcad#5152).
mod setup_post;
pub use setup_post::SetupPost;
// The bodies, faces and sketches the CAM names, listed for what rewrites
// them (mitcad#6507).
mod references;
// The design's tables that setups' and operations' values look values up in
// (mitcad#6682).
mod tables;
// Copies of operations and setups: their new ids, and what stays behind in
// another design.
pub mod copied;
// What a setup, an operation and a nest use of the design, and the other
// operations an operation goes by (mitcad#7223).
pub mod earlier;
mod uses;
pub use uses::{CamSource, CamUse};
// Where library items are read: the project's library, then the user's
// (mitcad#7226).
pub mod places;

// A setup's Stock Material: a design material, from the body or picked
// (mitcad#7215).
mod stock_material;
pub use stock_material::{DesignCutting, StockCut, StockMaterial, material_of_word};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub use mitcad_cam as engine;
pub use mitcad_cam::containment::Containment;
pub use mitcad_cam::cutting_data::WorkMaterial;
pub use mitcad_cam::ops::FeedReduction;
use mitcad_cam::ops::{Direction, Side};
use mitcad_cam::{Coolant, Cutting, Machine, SpindleDirection};

use crate::features::OccurrencePath;
use crate::features::geom_ref::GeomRef;
use crate::features::thread_table::straight_tap_drill;
use crate::ids::{BodyUid, FeatureUid};
use crate::parameters::Parameters;
use crate::topo::{EdgeName, FaceName, RegionKey};

/// The version of the design file's `cam` section this build writes.
pub const CAM_VERSION: u32 = 1;
/// The most setups a design has: a nest's job of many sheets has one per
/// sheet (mitcad#3362).
pub const MAX_SETUPS: usize = 500;
/// The most operations a setup has.
pub const MAX_OPERATIONS: usize = 256;
/// The most machines a design keeps.
pub const MAX_MACHINES: usize = 32;
/// The most tools a machine's library has.
pub const MAX_TOOLS: usize = 1000;
/// The longest name of a setup, an operation, a machine or a tool.
pub const MAX_NAME: usize = 120;

/// What a [`CamValue`] measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueKind {
    /// Millimetres (and millimetres per minute for feeds: an expression
    /// `"40 in"` for a feed is 40 inches per minute).
    Length,
    /// Degrees.
    Angle,
    /// A plain number (spindle speeds in rpm, counts).
    Number,
}

/// A value as the user gave it: a JSON number (millimetres, mm/min, rpm or
/// degrees, whatever the design's units) or an expression the design's
/// parameters evaluate, with units (`"0.25 in"`; a bare number in it is in
/// the design's length or angle unit).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CamValue {
    Number(f64),
    Expression(String),
}

impl From<f64> for CamValue {
    fn from(value: f64) -> Self {
        CamValue::Number(value)
    }
}

impl CamValue {
    /// The value in millimetres (mm/min), degrees or as a number.
    pub fn evaluate(&self, params: &Parameters, kind: ValueKind) -> Result<f64, String> {
        let value = match self {
            CamValue::Number(number) => *number,
            CamValue::Expression(text) => {
                let context = params.context();
                let unit = match kind {
                    ValueKind::Length => crate::expr::Unit::of_length(context.default_length_unit),
                    ValueKind::Angle => crate::expr::Unit::of_angle(context.default_angle_unit),
                    ValueKind::Number => crate::expr::Unit::NONE,
                };
                let quantity = params
                    .table()
                    .evaluate(text, unit)
                    .map_err(|e| format!("“{text}” is not a value here: {e}"))?;
                match kind {
                    ValueKind::Angle => quantity.value.to_degrees(),
                    _ => quantity.value,
                }
            }
        };
        if value.is_finite() {
            Ok(value)
        } else {
            Err("A value is not a finite number.".to_owned())
        }
    }
}

fn zero() -> CamValue {
    CamValue::Number(0.0)
}

fn two() -> u32 {
    2
}

// Tools.

/// The kind of a tool's cutting end; angles in degrees.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ToolKind {
    /// A flat (square) end mill.
    Flat,
    /// A ball end mill.
    Ball,
    /// A bull nose end mill: a flat end with rounded corners.
    Bull { corner_radius: f64 },
    /// A twist drill with its point's included angle.
    Drill {
        #[serde(default = "drill_point")]
        point_angle: f64,
    },
    /// A chamfer mill: its included angle and the diameter of its tip.
    Chamfer {
        #[serde(default = "ninety")]
        angle: f64,
        #[serde(default)]
        tip_diameter: f64,
    },
    /// An engraving cutter (V-bit): its included angle and tip.
    Engraver {
        #[serde(default = "thirty")]
        angle: f64,
        #[serde(default)]
        tip_diameter: f64,
    },
    // Lathe tools (mitcad#1869): the number is the turret station (1 to
    // 99), the diameter the holder's size (a boring bar's diameter), the
    // flute length the deepest cut and the length the overhang.
    /// An outside turning tool with its insert's nose radius.
    Turning {
        #[serde(default)]
        nose_radius: f64,
    },
    /// A boring bar with its insert's nose radius.
    Boring {
        #[serde(default)]
        nose_radius: f64,
    },
    /// A grooving insert, outside or in a bore.
    Grooving {
        width: f64,
        #[serde(default)]
        nose_radius: f64,
        #[serde(default)]
        inside: bool,
    },
    /// A parting blade.
    Parting { width: f64 },
    /// A threading insert with its included angle, outside or in a bore;
    /// a partial-profile insert has its tip radius (`tip_radius`), which
    /// sets how deep a standard thread is cut; none: a full-profile insert,
    /// ground to the thread's own root.
    Threading {
        #[serde(default = "sixty")]
        angle: f64,
        #[serde(default)]
        inside: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tip_radius: Option<f64>,
    },
    // More milling kinds (the tool types of tool library files). Saved, checked and drawn;
    // only the spot drill, the countersink and the tapered mill
    // are cut with yet ([`ToolKind::engine_shape`]), the others wait for
    // the operations that use them.
    /// A spot drill with its point's included angle.
    SpotDrill {
        #[serde(default = "ninety")]
        point_angle: f64,
    },
    /// A countersink: its included angle and the diameter of its tip.
    Countersink {
        #[serde(default = "ninety")]
        angle: f64,
        #[serde(default)]
        tip_diameter: f64,
    },
    /// A tapered mill: its taper per side, a flat or a ball tip and the
    /// tip's diameter; the tool's diameter is at the top of the flutes.
    Tapered {
        #[serde(default = "three")]
        taper_angle: f64,
        #[serde(default)]
        tip: TaperTip,
        #[serde(default)]
        tip_diameter: f64,
    },
    /// A face mill (inserts): it does not cut at its centre.
    FaceMill {
        #[serde(default)]
        corner_radius: f64,
    },
    /// A slot mill (T-slot or Woodruff keyseat cutter): the flute length
    /// is the head's height; a neck above it.
    SlotMill {
        #[serde(default)]
        corner_radius: f64,
    },
    /// A dovetail mill: the angle between its end and its side; the
    /// diameter its largest (at the end), the flute length the head's
    /// height.
    DovetailMill {
        #[serde(default = "sixty")]
        angle: f64,
    },
    /// A lollipop mill: a ball of the tool's diameter on a neck.
    Lollipop,
    /// A tap: its pitch, a left-hand or a forming tap, and the drill its
    /// hole wants (a hint).
    Tap {
        pitch: f64,
        #[serde(default, skip_serializing_if = "is_false")]
        left_hand: bool,
        #[serde(default, skip_serializing_if = "is_false")]
        forming: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tap_drill: Option<f64>,
    },
    /// A thread mill: its thread angle, and its pitch when it has several
    /// rows of teeth of one pitch (none: a single-form thread mill, any
    /// pitch).
    /// Its flute length is the height of its teeth. A left-hand cutter
    /// cuts with the spindle turning counter-clockwise. With a tip radius
    /// it is a partial-profile cutter, one for many pitches, which goes in
    /// as deep as its tip needs; none: a full-profile one.
    ThreadMill {
        #[serde(default = "sixty")]
        angle: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pitch: Option<f64>,
        #[serde(default, skip_serializing_if = "is_false")]
        left_hand: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tip_radius: Option<f64>,
    },
    /// A reamer: the tool's diameter is the finished bore.
    Reamer,
    /// A counterbore with its pilot.
    Counterbore {
        pilot_diameter: f64,
        pilot_length: f64,
    },
    /// A boring head: the bores it can be set to; the tool's diameter is
    /// its setting.
    BoringHead {
        min_diameter: f64,
        max_diameter: f64,
    },
    /// A touch probe: the ball's diameter is the tool's, the stylus the
    /// flute length. It never cuts.
    Probe,
    /// A woodworking router bit (mitcad#2604): its profile and sizes
    /// (`mitcad_cam::RouterBit`, angles in degrees). The tool's diameter
    /// is the bit's cutting diameter and its flute length the bit's
    /// cutting length.
    Router { bit: engine::RouterBit },
}

fn sixty() -> f64 {
    60.0
}

fn drill_point() -> f64 {
    118.0
}

fn ninety() -> f64 {
    90.0
}

fn thirty() -> f64 {
    30.0
}

fn three() -> f64 {
    3.0
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// The tip of a tapered mill.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaperTip {
    #[default]
    Flat,
    Ball,
}

/// A narrower neck above a tool's cutting end (lengths in millimetres).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Neck {
    pub diameter: f64,
    pub length: f64,
}

/// What a milling tool is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolMaterial {
    Hss,
    Cobalt,
    Carbide,
    Insert,
}

/// A tool's speeds and feeds for one work material.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MaterialCutting {
    pub material: WorkMaterial,
    #[serde(flatten)]
    pub cutting: Cutting,
}

/// Where a tool comes from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolCatalog {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub vendor: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub part_number: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
}

/// Where a tool crib's entry comes from: a standard library's tool, and
/// the version of it that was taken.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolSource {
    /// `user` or `project`.
    pub library: String,
    /// The library file's id.
    pub file: String,
    /// The tool's id in it.
    pub tool: String,
    #[serde(default)]
    pub version: u32,
}

impl ToolCatalog {
    pub fn is_empty(&self) -> bool {
        self.vendor.is_empty() && self.part_number.is_empty() && self.notes.is_empty()
    }
}

impl ToolKind {
    /// The kind in words, for a tool's default name.
    pub fn words(&self) -> &'static str {
        match self {
            ToolKind::Flat => "flat end mill",
            ToolKind::Ball => "ball end mill",
            ToolKind::Bull { .. } => "bull nose end mill",
            ToolKind::Drill { .. } => "drill",
            ToolKind::Chamfer { .. } => "chamfer mill",
            ToolKind::Engraver { .. } => "engraving cutter",
            ToolKind::SpotDrill { .. } => "spot drill",
            ToolKind::Countersink { .. } => "countersink",
            ToolKind::Tapered { .. } => "tapered mill",
            ToolKind::FaceMill { .. } => "face mill",
            ToolKind::SlotMill { .. } => "slot mill",
            ToolKind::DovetailMill { .. } => "dovetail mill",
            ToolKind::Lollipop => "lollipop mill",
            ToolKind::Tap { .. } => "tap",
            ToolKind::ThreadMill { .. } => "thread mill",
            ToolKind::Reamer => "reamer",
            ToolKind::Counterbore { .. } => "counterbore",
            ToolKind::BoringHead { .. } => "boring head",
            ToolKind::Probe => "probe",
            ToolKind::Turning { .. } => "turning tool",
            ToolKind::Boring { .. } => "boring bar",
            ToolKind::Grooving { .. } => "grooving tool",
            ToolKind::Parting { .. } => "parting tool",
            ToolKind::Threading { .. } => "threading tool",
            ToolKind::Router { bit } => bit.profile.words(),
        }
    }

    /// Whether it cuts in a bore on a lathe: a boring bar, an inside
    /// grooving or threading tool.
    pub fn cuts_in_bore(&self) -> bool {
        matches!(
            self,
            ToolKind::Boring { .. }
                | ToolKind::Grooving { inside: true, .. }
                | ToolKind::Threading { inside: true, .. }
        )
    }

    /// Whether it is a lathe tool.
    pub fn is_turning(&self) -> bool {
        matches!(
            self,
            ToolKind::Turning { .. }
                | ToolKind::Boring { .. }
                | ToolKind::Grooving { .. }
                | ToolKind::Parting { .. }
                | ToolKind::Threading { .. }
        )
    }

    /// Whether the tool cuts on the spindle's axis in a static holder, the
    /// part turning: a drill, a spot or centre drill, a countersink, a
    /// reamer or a tap. Any lathe's turret holds one;
    /// other milling tools need live tools.
    pub fn cuts_on_centre(&self) -> bool {
        matches!(
            self,
            ToolKind::Drill { .. }
                | ToolKind::SpotDrill { .. }
                | ToolKind::Countersink { .. }
                | ToolKind::Reamer
                | ToolKind::Tap { .. }
        )
    }

    /// The shape as the engine's tools have it (`mitcad_cam::ToolShape`'s
    /// JSON).
    fn engine_shape(&self) -> Value {
        match self {
            ToolKind::Flat => json!({"kind": "flat_end_mill"}),
            ToolKind::Ball => json!({"kind": "ball_end_mill"}),
            ToolKind::Bull { corner_radius } => {
                json!({"kind": "bull_nose", "corner_radius": corner_radius})
            }
            ToolKind::Drill { point_angle } => json!({"kind": "drill", "point_angle": point_angle}),
            ToolKind::Chamfer {
                angle,
                tip_diameter,
            }
            | ToolKind::Engraver {
                angle,
                tip_diameter,
            }
            | ToolKind::Countersink {
                angle,
                tip_diameter,
            } => json!({"kind": "v_bit", "angle": angle, "tip_diameter": tip_diameter}),
            ToolKind::SpotDrill { point_angle } => {
                json!({"kind": "drill", "point_angle": point_angle})
            }
            // A flat-tipped tapered mill is a cone with a flat tip (its
            // diameter is checked to hold the whole taper, [`CamTool::check`]).
            ToolKind::Tapered {
                taper_angle,
                tip: TaperTip::Flat,
                tip_diameter,
            } => json!({"kind": "v_bit", "angle": 2.0 * taper_angle, "tip_diameter": tip_diameter}),
            ToolKind::Tapered {
                taper_angle,
                tip: TaperTip::Ball,
                tip_diameter,
            } => {
                json!({"kind": "tapered_ball_end_mill", "tip_diameter": tip_diameter, "taper_angle": taper_angle})
            }
            // No operation cuts with these as they are ([`CamTool::engine`]);
            // a Facing with a face mill: [`CamTool::engine_for`].
            ToolKind::FaceMill { .. }
            | ToolKind::SlotMill { .. }
            | ToolKind::DovetailMill { .. }
            | ToolKind::Lollipop
            | ToolKind::Tap { .. }
            | ToolKind::ThreadMill { .. }
            | ToolKind::Reamer
            | ToolKind::Counterbore { .. }
            | ToolKind::BoringHead { .. }
            | ToolKind::Probe => Value::Null,
            // A straight router bit cuts as a flat end mill; the other
            // profiles only in Router Edge milling ([`CamTool::engine`],
            // [`CamTool::engine_router`]), seen from below (mitcad#2604,
            // step 7).
            ToolKind::Router { bit } if bit.profile == engine::RouterProfile::Straight => {
                json!({"kind": "flat_end_mill"})
            }
            ToolKind::Router { bit } => json!({"kind": "router", "below": bit.heights_below()}),
            // Lathe tools are not milling tools ([`CamTool::engine`]).
            ToolKind::Turning { .. }
            | ToolKind::Boring { .. }
            | ToolKind::Grooving { .. }
            | ToolKind::Parting { .. }
            | ToolKind::Threading { .. } => Value::Null,
        }
    }
}

/// A tool of a machine's tool library (lengths in millimetres).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CamTool {
    /// The tool number (`T`), also its slot in a tool changer; 1 to 999.
    pub number: u32,
    #[serde(default)]
    pub name: String,
    pub shape: ToolKind,
    /// The cutting diameter.
    pub diameter: f64,
    /// The shank's diameter, when it differs from the cutting diameter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shank_diameter: Option<f64>,
    /// The flutes' length: the deepest cut in one pass.
    pub flute_length: f64,
    /// The stick-out from the holder to the tip.
    pub length: f64,
    #[serde(default = "two")]
    pub flutes: u32,
    /// The holder the tool sits in, by its name: a holder of the holder
    /// library (`BT40-ER32-70`, [`CamTool::library_holder`]) or any other
    /// holder named in words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holder: Option<String>,
    /// Default speeds and feeds of the operations that use it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cutting: Option<Cutting>,
    /// Its speeds and feeds for each work material (the speeds and feeds
    /// calculator's, or typed): an operation of a setup of that stock
    /// material takes them in place of `cutting`. Values safe in a
    /// full-width cut: no stepdown or stepover, which are the operation's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cutting_data: Vec<MaterialCutting>,
    /// A narrower neck above the cutting end (milling tools).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub neck: Option<Neck>,
    /// What the tool is made of (milling tools).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_material: Option<ToolMaterial>,
    /// Vendor, part number and notes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog: Option<ToolCatalog>,
    /// The standard library's tool this one was taken from (a tool crib's
    /// entry, [`tool_library`]); none: a tool of this machine only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<ToolSource>,
    /// The fields this tool keeps as its own: an update from the library
    /// leaves them ([`tool_library::OWN_FIELDS`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub own: Vec<String>,
    /// A milling tool on a lathe's turret is a live tool (mitcad#2067):
    /// its holder along the spindle (axial, cutting the face) or across it
    /// (radial, cutting the diameter); axial when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mount: Option<LiveMount>,
    /// A turning tool's or boring bar's insert and holder (mitcad#2502):
    /// the ISO codes, the tip and approach angles and the hand worked out
    /// from them, and what was typed over them; none when only the nose
    /// radius is known (tools kept before it have none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insert: Option<engine::turning::InsertGeometry>,
    /// A lathe tool's offset number on the controller (mitcad#2828), 1 to
    /// 99: the geometry and wear offsets it is written with (`T0313` for
    /// station 3 with offset 13); none: its station's number (`T0303`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<u32>,
    /// The smallest bore a tool that cuts in one goes into (diameter, mm),
    /// its insert and its bar together: a boring bar's, an inside grooving
    /// or threading tool's. None: not known. Only looked at
    /// (`Document::turn_bore_warnings`): nothing is cut by it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_bore: Option<f64>,
    /// Its speeds and feeds for materials of this design with numbers of
    /// their own (mitcad#7215, [`CamTool::speeds_in`]). The design's only:
    /// never written into a tool library or a machine file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub design_cutting_data: Vec<DesignCutting>,
}

/// How a live tool sits on a lathe's turret (mitcad#2067).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveMount {
    /// Along the spindle axis: it mills and drills the part's face.
    #[default]
    Axial,
    /// Across the spindle axis: it mills and drills the diameter.
    Radial,
    /// In a milling head that tilts about Y (a B axis, mitcad#2319): it
    /// cuts the face, the diameter, planes and tilted planes.
    Head,
}

/// Where a milling operation in a lathe setup cuts with its live tool
/// (mitcad#2067).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LivePlace {
    /// On the part's face, with the C axis interpolating (polar) or
    /// indexed (drilling).
    #[default]
    Face,
    /// On the diameter, with the C axis interpolating (cylindrical) or
    /// indexed (drilling). Faces round the spindle axis, or sketch
    /// geometry wrapped onto the diameter (mitcad#2319).
    Diameter,
    /// On a plane with the Y axis, the C axis clamped (mitcad#2319): the
    /// face off the spindle axis, a flat across it, or a plane tilted by a
    /// B head, as the operation's plane angles or its inputs give it.
    Plane,
}

/// Whether a tool goes into a machine's library: lathe tools on a lathe,
/// milling tools on a mill (mitcad#1869), and on a lathe with a C axis and
/// live tools milling tools too, as its live tools on stations 1 to 99
/// (mitcad#2067); a live holder only on such a lathe. A drill (or another
/// tool that cuts on the spindle's axis) goes onto any lathe, in a static
/// holder where there are no live tools.
pub fn tool_fits(tool: &CamTool, m: &Machine) -> Result<(), String> {
    let n = tool.number;
    match &m.lathe {
        None if tool.shape.is_turning() => {
            Err(format!("The machine {} takes milling tools only.", m.name))
        }
        None if tool.mount.is_some() => Err(format!(
            "Tool {n} sits in a live tool's holder, which only a lathe's turret has."
        )),
        None => Ok(()),
        Some(_) if tool.shape.is_turning() => Ok(()),
        Some(lathe) if !lathe.mills() && !(tool.shape.cuts_on_centre() && tool.mount.is_none()) => {
            Err(format!("The lathe {} takes lathe tools only.", m.name))
        }
        Some(_) if n > 99 => Err(format!(
            "Tool {n} is a live tool: its number is its turret station, 1 to 99."
        )),
        Some(_) => Ok(()),
    }
}

/// A number without trailing zeros, for names.
fn short(value: f64) -> String {
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

impl CamTool {
    /// `6 mm flat end mill`.
    pub fn default_name(&self) -> String {
        // A router bit by its profile's size: `6 mm roundover bit`.
        if let ToolKind::Router { bit } = &self.shape {
            return bit.default_name();
        }
        format!("{} mm {}", short(self.diameter), self.shape.words())
    }

    /// What is wrong with the tool, in words.
    pub fn check(&self) -> Result<(), String> {
        let n = self.number;
        if !(1..=999).contains(&n) {
            return Err("A tool number must be from 1 to 999.".to_owned());
        }
        if self.name.chars().count() > MAX_NAME {
            return Err(format!("Tool {n}'s name is too long."));
        }
        let positive = |v: f64| v.is_finite() && v > 0.0;
        if !positive(self.diameter) {
            return Err(format!("Tool {n} needs a diameter above zero."));
        }
        if !positive(self.flute_length) {
            return Err(format!("Tool {n} needs a flute length above zero."));
        }
        if !(self.length.is_finite() && self.length >= self.flute_length) {
            return Err(format!(
                "Tool {n} sticks out less than its flutes are long."
            ));
        }
        if self.shank_diameter.is_some_and(|d| !positive(d)) {
            return Err(format!("Tool {n}'s shank diameter must be above zero."));
        }
        if !(1..=16).contains(&self.flutes) {
            return Err(format!("Tool {n} must have 1 to 16 flutes."));
        }
        if self.shape.is_turning() && (self.neck.is_some() || self.tool_material.is_some()) {
            return Err(format!(
                "Tool {n} is a lathe tool: a neck and a tool material are for milling tools."
            ));
        }
        if let Some(neck) = self.neck {
            if !(positive(neck.diameter) && neck.diameter <= self.diameter) {
                return Err(format!(
                    "Tool {n}'s neck must be above zero and not wider than its cutting diameter."
                ));
            }
            if !(positive(neck.length) && self.flute_length + neck.length <= self.length + 1e-9) {
                return Err(format!(
                    "Tool {n}'s neck must have a length above zero and end within its stick-out."
                ));
            }
        }
        if let Some(bad) = self
            .own
            .iter()
            .find(|f| !tool_library::OWN_FIELDS.contains(&f.as_str()))
        {
            return Err(format!(
                "Tool {n} keeps “{bad}” as its own, which is no tool field."
            ));
        }
        if let Some(catalog) = &self.catalog
            && [&catalog.vendor, &catalog.part_number, &catalog.notes]
                .iter()
                .any(|t| t.chars().count() > MAX_NAME * 4)
        {
            return Err(format!("Tool {n}'s catalog text is too long."));
        }
        match self.shape {
            ToolKind::Bull { corner_radius } => {
                if !(positive(corner_radius) && corner_radius <= self.diameter / 2.0) {
                    return Err(format!(
                        "Tool {n}'s corner radius must be above zero and within its radius."
                    ));
                }
            }
            ToolKind::Drill { point_angle } => {
                if !(point_angle > 0.0 && point_angle < 180.0) {
                    return Err(format!(
                        "Tool {n}'s point angle must be between 0 and 180 degrees."
                    ));
                }
            }
            ToolKind::Chamfer {
                angle,
                tip_diameter,
            }
            | ToolKind::Engraver {
                angle,
                tip_diameter,
            } => {
                if !(angle > 0.0 && angle < 180.0) {
                    return Err(format!(
                        "Tool {n}'s angle must be between 0 and 180 degrees."
                    ));
                }
                if !(tip_diameter.is_finite()
                    && tip_diameter >= 0.0
                    && tip_diameter < self.diameter)
                {
                    return Err(format!(
                        "Tool {n}'s tip must be narrower than its diameter."
                    ));
                }
            }
            ToolKind::Flat | ToolKind::Ball | ToolKind::Reamer | ToolKind::Lollipop => {}
            ToolKind::SpotDrill { point_angle } => {
                if !(point_angle > 0.0 && point_angle < 180.0) {
                    return Err(format!(
                        "Tool {n}'s point angle must be between 0 and 180 degrees."
                    ));
                }
            }
            ToolKind::Countersink {
                angle,
                tip_diameter,
            } => {
                if !(angle > 0.0 && angle < 180.0) {
                    return Err(format!(
                        "Tool {n}'s angle must be between 0 and 180 degrees."
                    ));
                }
                if !(tip_diameter.is_finite()
                    && tip_diameter >= 0.0
                    && tip_diameter < self.diameter)
                {
                    return Err(format!(
                        "Tool {n}'s tip must be narrower than its diameter."
                    ));
                }
            }
            ToolKind::Tapered {
                taper_angle,
                tip_diameter,
                ..
            } => {
                if !(taper_angle > 0.0 && taper_angle < 45.0) {
                    return Err(format!(
                        "Tool {n}'s taper angle must be between 0 and 45 degrees a side."
                    ));
                }
                if !(tip_diameter.is_finite()
                    && tip_diameter >= 0.0
                    && tip_diameter < self.diameter)
                {
                    return Err(format!(
                        "Tool {n}'s tip must be narrower than its diameter."
                    ));
                }
                // The taper must not be wider than the tool at the top of
                // its flutes: the tool would be drawn and cut narrower than
                // it is.
                let top = match self.ball_taper_top() {
                    // The shank ends a taper that would pass it.
                    Some(top) => top.min(self.shank_diameter.unwrap_or(f64::INFINITY)),
                    None => tip_diameter + 2.0 * self.flute_length * taper_angle.to_radians().tan(),
                };
                if self.diameter + 1e-3 < top {
                    return Err(format!(
                        "Tool {n}'s taper is {} mm across at the top of its flutes: its diameter must be at least that.",
                        short(top)
                    ));
                }
            }
            ToolKind::FaceMill { corner_radius } | ToolKind::SlotMill { corner_radius } => {
                if !(corner_radius.is_finite()
                    && corner_radius >= 0.0
                    && corner_radius <= self.diameter / 2.0)
                {
                    return Err(format!(
                        "Tool {n}'s corner radius must be zero or more and within its radius."
                    ));
                }
            }
            ToolKind::DovetailMill { angle } => {
                if !(angle > 0.0 && angle < 90.0) {
                    return Err(format!(
                        "Tool {n}'s dovetail angle must be between 0 and 90 degrees."
                    ));
                }
                let top = self.diameter - 2.0 * self.flute_length / angle.to_radians().tan();
                if top <= 0.0 {
                    return Err(format!(
                        "Tool {n}'s dovetail head is too high for its angle: it would come to a point."
                    ));
                }
            }
            ToolKind::Tap {
                pitch, tap_drill, ..
            } => {
                if !(positive(pitch) && pitch < self.diameter / 2.0) {
                    return Err(format!(
                        "Tool {n}'s tap needs a pitch above zero and less than its radius."
                    ));
                }
                if tap_drill.is_some_and(|d| !(positive(d) && d < self.diameter)) {
                    return Err(format!(
                        "Tool {n}'s tap drill must be above zero and narrower than the tap."
                    ));
                }
            }
            ToolKind::ThreadMill {
                angle,
                pitch,
                tip_radius,
                ..
            } => {
                if !(angle > 0.0 && angle < 120.0) {
                    return Err(format!(
                        "Tool {n}'s thread angle must be between 0 and 120 degrees."
                    ));
                }
                if tip_radius
                    .is_some_and(|r| !(r.is_finite() && r >= 0.0 && r < self.diameter / 2.0))
                {
                    return Err(format!(
                        "Tool {n}'s tip radius must be zero or more and less than its radius."
                    ));
                }
                if pitch.is_some_and(|p| !(positive(p) && p <= self.flute_length)) {
                    return Err(format!(
                        "Tool {n}'s pitch must be above zero and within its flute length."
                    ));
                }
            }
            ToolKind::Counterbore {
                pilot_diameter,
                pilot_length,
            } => {
                if !(positive(pilot_diameter) && pilot_diameter < self.diameter) {
                    return Err(format!(
                        "Tool {n}'s pilot must be above zero and narrower than the counterbore."
                    ));
                }
                if !positive(pilot_length) {
                    return Err(format!("Tool {n}'s pilot needs a length above zero."));
                }
            }
            ToolKind::BoringHead {
                min_diameter,
                max_diameter,
            } => {
                if !(positive(min_diameter) && min_diameter <= max_diameter) {
                    return Err(format!(
                        "Tool {n}'s smallest bore must be above zero and not above its largest."
                    ));
                }
                if self.diameter < min_diameter - 1e-9 || self.diameter > max_diameter + 1e-9 {
                    return Err(format!(
                        "Tool {n} is set to {} mm, outside the bores it takes ({} to {} mm).",
                        short(self.diameter),
                        short(min_diameter),
                        short(max_diameter)
                    ));
                }
            }
            ToolKind::Probe => {}
            ToolKind::Turning { nose_radius } | ToolKind::Boring { nose_radius } => {
                if !(nose_radius.is_finite() && nose_radius >= 0.0) {
                    return Err(format!("Tool {n}'s nose radius must be zero or more."));
                }
            }
            ToolKind::Grooving {
                width, nose_radius, ..
            } => {
                if !(positive(width)
                    && nose_radius.is_finite()
                    && nose_radius >= 0.0
                    && 2.0 * nose_radius <= width)
                {
                    return Err(format!(
                        "Tool {n}'s insert needs a width above zero and at least twice its corner radius."
                    ));
                }
            }
            ToolKind::Parting { width } => {
                if !positive(width) {
                    return Err(format!("Tool {n}'s blade needs a width above zero."));
                }
            }
            ToolKind::Threading {
                angle, tip_radius, ..
            } => {
                if !(angle > 0.0 && angle < 120.0) {
                    return Err(format!(
                        "Tool {n}'s thread angle must be between 0 and 120 degrees."
                    ));
                }
                if tip_radius.is_some_and(|r| !(r.is_finite() && r >= 0.0)) {
                    return Err(format!("Tool {n}'s tip radius must be zero or more."));
                }
            }
            // A router bit (mitcad#2604): its profile, and the tool's
            // diameter its cutting diameter.
            ToolKind::Router { ref bit } => {
                bit.check().map_err(|e| format!("Tool {n}: {e}"))?;
                let cutting = bit.cutting_diameter();
                if (self.diameter - cutting).abs() > 1e-6 {
                    return Err(format!(
                        "Tool {n}'s diameter must be its router bit's cutting diameter, {} mm.",
                        short(cutting)
                    ));
                }
            }
        }
        if self.shape.is_turning() && n > 99 {
            return Err(format!(
                "Tool {n} is a lathe tool: its number is its turret station, 1 to 99."
            ));
        }
        if self.shape.is_turning() && self.mount.is_some() {
            return Err(format!(
                "Tool {n} is a lathe tool: only milling tools and drills sit in a live tool's holder."
            ));
        }
        self.check_offset()?;
        self.check_min_bore()?;
        for (i, row) in self.cutting_data.iter().enumerate() {
            if self.cutting_data[..i]
                .iter()
                .any(|r| r.material == row.material)
            {
                return Err(format!(
                    "Tool {n} has speeds for {} twice.",
                    row.material.label()
                ));
            }
            row.cutting
                .validate()
                .map_err(|e| format!("Tool {n} in {}: {e}", row.material.label()))?;
        }
        for (i, row) in self.design_cutting_data.iter().enumerate() {
            if self.design_cutting_data[..i]
                .iter()
                .any(|r| r.material == row.material)
            {
                return Err(format!(
                    "Tool {n} has speeds for the same material of the design twice."
                ));
            }
            row.cutting
                .validate()
                .map_err(|e| format!("Tool {n}'s speeds for a material of the design: {e}"))?;
        }
        if let Some(cutting) = &self.cutting {
            cutting.validate().map_err(|e| format!("Tool {n}: {e}"))?;
        }
        // The insert and holder of a turning tool or boring bar (mitcad#2502).
        if let Some(insert) = &self.insert {
            if !matches!(
                self.shape,
                ToolKind::Turning { .. } | ToolKind::Boring { .. }
            ) {
                return Err(format!(
                    "Tool {n}: only turning tools and boring bars take an insert and a holder."
                ));
            }
            insert.validate().map_err(|e| format!("Tool {n}: {e}"))?;
        }
        Ok(())
    }

    /// The tool as the engine computes with it.
    pub fn engine(&self) -> Result<engine::Tool, String> {
        if self.shape.is_turning() {
            return Err(format!(
                "Tool {} is a lathe tool, not a milling tool.",
                self.number
            ));
        }
        // Router bits other than straight ones (mitcad#2604): Router Edge
        // milling's only ([`CamTool::engine_router`]).
        if let ToolKind::Router { bit } = &self.shape
            && bit.profile != engine::RouterProfile::Straight
        {
            return Err(format!(
                "Tool {} is a shaped router bit, which only Router Edge milling cuts with.",
                self.number
            ));
        }
        self.engine_tool()
    }

    /// The tool as an operation of `kind` cuts with it: [`CamTool::engine`],
    /// and for a Facing also a face mill, whose end is a flat or a bull nose
    /// end mill's. As that does not cut at its center, the Facing's ways down
    /// are checked against the stock (`mitcad_cam::ops::check_ways_down`).
    pub fn engine_for(&self, kind: &OperationKind) -> Result<engine::Tool, String> {
        match (kind, &self.shape) {
            (OperationKind::Facing { .. }, ToolKind::FaceMill { corner_radius }) => self
                .engine_tool_as(if *corner_radius > 0.0 {
                    json!({"kind": "bull_nose", "corner_radius": corner_radius})
                } else {
                    json!({"kind": "flat_end_mill"})
                }),
            _ => self.engine(),
        }
    }

    /// The router bit as Router Edge milling cuts with it (mitcad#2604,
    /// step 7): a shaped bit seen from below, a straight one as a flat end
    /// mill. Refused for any other tool.
    pub fn engine_router(&self) -> Result<engine::Tool, String> {
        if !matches!(self.shape, ToolKind::Router { .. }) {
            return Err(format!(
                "Tool {} is not a router bit: Router Edge milling cuts with the router bit of its Router Edge.",
                self.number
            ));
        }
        self.engine_tool()
    }

    /// A tap, a reamer or a boring head as a drilling's engine tool (H2b,
    /// H2c): a flat cylinder; a tap's of its tap drill, what the hole is
    /// drilled to (the thread itself is not simulated), so the simulation
    /// and the checks see it fill the drilled hole; the others' of their
    /// diameter. Refused for any other tool.
    pub fn engine_hole_tool(&self) -> Result<engine::Tool, String> {
        if !matches!(
            self.shape,
            ToolKind::Tap { .. } | ToolKind::Reamer | ToolKind::BoringHead { .. }
        ) {
            return Err(format!(
                "Tool {} is no tap, reamer or boring head.",
                self.number
            ));
        }
        let value = json!({
            "number": self.number,
            "name": if self.name.trim().is_empty() { self.default_name() } else { self.name.clone() },
            "shape": {"kind": "flat_end_mill"},
            "diameter": self.tap_drill_diameter().unwrap_or(self.diameter),
            "flute_length": self.flute_length,
            "length": self.length,
            "flutes": self.flutes,
            "cutting": self.cutting,
        });
        serde_json::from_value(value).map_err(|_| format!("Tool {} cannot be used.", self.number))
    }

    /// Whether its head is wider than what is above it, so that it cuts
    /// from below: a lollipop or a dovetail mill.
    pub fn cuts_from_below(&self) -> bool {
        matches!(
            self.shape,
            ToolKind::Lollipop | ToolKind::DovetailMill { .. }
        )
    }

    /// A lollipop or a dovetail mill as a Deburr's engine tool, with its
    /// neck: a shank narrower than the head is one. Refused without either
    /// (how far it reaches under a part is not known) and for any other
    /// tool.
    pub fn engine_undercut(&self) -> Result<engine::Tool, String> {
        let n = self.number;
        if !self.cuts_from_below() {
            return Err(format!("Tool {n} has no head to cut from below with."));
        }
        let shank = self.shank_diameter.unwrap_or(self.diameter);
        let neck = match self.neck {
            Some(neck) => neck,
            None if shank < self.diameter - 1e-6 => Neck {
                diameter: shank,
                length: self.length,
            },
            None => {
                return Err(format!(
                    "Tool {n} has no neck: give its Neck Diameter and Neck Length in the tool's editor. They say how far it reaches under the part."
                ));
            }
        };
        if neck.diameter >= self.diameter - 1e-6 {
            return Err(format!(
                "Tool {n}'s neck is as wide as its head: it cannot reach under an edge."
            ));
        }
        let stem = json!({
            "neck_diameter": neck.diameter,
            "neck_length": neck.length,
            "shank_diameter": shank,
        });
        let shape = match self.shape {
            ToolKind::DovetailMill { angle } => {
                json!({"kind": "dovetail", "angle": angle, "stem": stem})
            }
            _ => json!({"kind": "lollipop", "stem": stem}),
        };
        let value = json!({
            "number": n,
            "name": if self.name.trim().is_empty() { self.default_name() } else { self.name.clone() },
            "shape": shape,
            "diameter": self.diameter,
            "flute_length": self.flute_length,
            "length": self.length,
            "flutes": self.flutes,
            "cutting": self.cutting,
        });
        serde_json::from_value(value).map_err(|_| format!("Tool {n} cannot be used."))
    }

    /// The hole a tap needs drilled first (H3): its tap drill
    /// ([`Self::tap_drill_diameter`]). None for every other tool: a reamer
    /// or a boring head is not checked.
    pub fn pre_hole_diameter(&self) -> Option<f64> {
        match self.shape {
            ToolKind::Tap { .. } => self.tap_drill_diameter(),
            _ => None,
        }
    }

    /// A tap, a reamer or a boring head: a tool that only finishes a hole
    /// (H2b, H2c), with its own Cycle Type.
    pub fn finishes_holes(&self) -> bool {
        matches!(
            self.shape,
            ToolKind::Tap { .. } | ToolKind::Reamer | ToolKind::BoringHead { .. }
        )
    }

    /// The drill a tap's hole is drilled with first (H2b, H3): its Tap
    /// Drill when given, else a straight thread's of its size (a cutting
    /// tap; the thread table's rule, mitcad#7220) or its diameter less half
    /// the pitch (a forming tap). None for a tool that is no tap.
    pub fn tap_drill_diameter(&self) -> Option<f64> {
        match self.shape {
            ToolKind::Tap {
                pitch,
                forming,
                tap_drill,
                ..
            } => Some(tap_drill.unwrap_or(if forming {
                self.diameter - 0.5 * pitch
            } else {
                straight_tap_drill(self.diameter, pitch)
            })),
            _ => None,
        }
    }

    /// A thread mill as Thread Milling's engine tool, cutting a thread
    /// `depth` deep: a flat cylinder without its teeth, what goes round in
    /// the drilled hole or beside the boss. The thread itself is not
    /// simulated, as a tap's is not, so that the simulation finds no gouge
    /// in a part whose thread is not modelled. Refused for any other tool.
    pub fn engine_thread_mill(&self, depth: f64) -> Result<engine::Tool, String> {
        if !matches!(self.shape, ToolKind::ThreadMill { .. }) {
            return Err(format!(
                "Tool {} is no thread mill: Thread Milling cuts with one, choose one as the tool.",
                self.number
            ));
        }
        let core = self.diameter - 2.0 * depth;
        if !(core.is_finite() && core > 0.0) {
            return Err(format!(
                "Tool {}'s teeth cannot be as long as the thread is deep: choose a wider thread mill.",
                self.number
            ));
        }
        let value = json!({
            "number": self.number,
            "name": if self.name.trim().is_empty() { self.default_name() } else { self.name.clone() },
            "shape": {"kind": "flat_end_mill"},
            "diameter": core,
            "flute_length": self.flute_length.min(self.length),
            "length": self.length,
            "flutes": self.flutes,
            "cutting": self.cutting,
            "shank": self.engine_shank(),
        });
        serde_json::from_value(value).map_err(|_| format!("Tool {} cannot be used.", self.number))
    }

    /// The neck and the shank as the engine reads them; null for one as wide
    /// as the cutter.
    fn engine_shank(&self) -> Value {
        if self.shank_diameter.is_none() && self.neck.is_none() {
            return Value::Null;
        }
        json!({
            "diameter": self.shank_diameter.unwrap_or(self.diameter),
            "neck": self.neck.map(|n| [n.diameter, n.length]),
        })
    }

    /// How wide the taper of a tapered mill with a ball tip is at the top of
    /// its flutes, the cone tangent to the ball (mm); none for other tools.
    fn ball_taper_top(&self) -> Option<f64> {
        let ToolKind::Tapered {
            taper_angle,
            tip: TaperTip::Ball,
            tip_diameter,
        } = self.shape
        else {
            return None;
        };
        let (sin, cos) = taper_angle.to_radians().sin_cos();
        let top = 2.0 * self.flute_length * sin / cos + tip_diameter * (1.0 - sin) / cos;
        // Flutes that end on the ball: the ball.
        Some(top.max(tip_diameter))
    }

    /// The width the default passes, helixes and loads go by, and what it is
    /// of: a tapered mill's ball tip, else the tool's diameter.
    pub fn end_size(&self) -> (f64, &'static str) {
        match self.shape {
            ToolKind::Tapered {
                tip: TaperTip::Ball,
                tip_diameter,
                ..
            } => (tip_diameter, "tip"),
            _ => (self.diameter, "diameter"),
        }
    }

    /// The tool as the engine's JSON reads it.
    fn engine_tool(&self) -> Result<engine::Tool, String> {
        // The kinds no operation cuts with yet.
        if self.shape.engine_shape().is_null() && !matches!(self.shape, ToolKind::Router { .. }) {
            let n = self.number;
            return Err(match self.shape {
                ToolKind::Probe => format!("Tool {n} is a probe, which never cuts."),
                // H2b, H2c: a drilling uses them ([`CamTool::engine_hole_tool`]).
                ToolKind::Tap { .. } => {
                    format!("Tool {n} is a tap: only a drilling taps with it (Cycle Type Tapping).")
                }
                ToolKind::Reamer => format!(
                    "Tool {n} is a reamer: only a drilling reams with it (Cycle Type Reaming)."
                ),
                ToolKind::BoringHead { .. } => format!(
                    "Tool {n} is a boring head: only a drilling bores with it (Cycle Type Boring)."
                ),
                ToolKind::ThreadMill { .. } => {
                    format!("Tool {n} is a thread mill: only Thread Milling cuts with it.")
                }
                ToolKind::FaceMill { .. } => format!(
                    "Tool {n} is a face mill: only a Facing cuts with it (it does not cut at its center)."
                ),
                ToolKind::Lollipop | ToolKind::DovetailMill { .. } => format!(
                    "Tool {n} is a {}: only a Deburr cuts with it, from below.",
                    self.shape.words()
                ),
                _ => format!(
                    "Tool {n} is a {}: no milling operation uses {}s yet.",
                    self.shape.words(),
                    self.shape.words()
                ),
            });
        }
        self.engine_tool_as(self.shape.engine_shape())
    }

    /// The engine's tool of this size with the end `shape` (its JSON).
    fn engine_tool_as(&self, shape: Value) -> Result<engine::Tool, String> {
        let name = if self.name.trim().is_empty() {
            self.default_name()
        } else {
            self.name.clone()
        };
        let (mut diameter, mut shank) = (self.diameter, self.engine_shank());
        if let Some(top) = self.ball_taper_top() {
            // As wide as its taper gets, which its shank ends; above the
            // flutes the tool is as wide as it is said to be.
            let above = self.shank_diameter.unwrap_or(self.diameter);
            diameter = diameter.min(top).min(above);
            shank = json!({
                "diameter": above,
                "neck": self.neck.map(|n| [n.diameter, n.length]),
            });
        }
        let value = json!({
            "number": self.number,
            "name": name,
            "shape": shape,
            "diameter": diameter,
            "flute_length": self.flute_length,
            "length": self.length,
            "flutes": self.flutes,
            "cutting": self.cutting,
            "shank": shank,
        });
        serde_json::from_value(value).map_err(|_| format!("Tool {} cannot be used.", self.number))
    }
}

impl CamTool {
    /// Its speeds and feeds row for `material`, if it has one.
    pub fn material_row(&self, material: Option<WorkMaterial>) -> Option<&MaterialCutting> {
        let material = material?;
        self.cutting_data.iter().find(|r| r.material == material)
    }

    /// The speeds and feeds an operation of a setup of stock `material`
    /// takes when its own are empty: the tool's row for the material, else
    /// its plain speeds.
    pub fn speeds_for(&self, material: Option<WorkMaterial>) -> Option<Cutting> {
        self.material_row(material)
            .map(|r| r.cutting)
            .or(self.cutting)
    }
}

impl CamTool {
    /// A lathe tool's own offset number (mitcad#2828): on lathe tools only,
    /// 1 to 99 (what a remapped T word's two digits and Fanuc's `T0313`
    /// hold).
    fn check_offset(&self) -> Result<(), String> {
        let Some(offset) = self.offset else {
            return Ok(());
        };
        let n = self.number;
        if !self.shape.is_turning() {
            return Err(format!(
                "Tool {n} is not a lathe tool: only lathe tools take an offset number."
            ));
        }
        if !(1..=99).contains(&offset) {
            return Err(format!("Tool {n}'s offset number must be from 1 to 99."));
        }
        Ok(())
    }

    /// A smallest bore: on tools that cut in one only, above zero.
    fn check_min_bore(&self) -> Result<(), String> {
        let Some(bore) = self.min_bore else {
            return Ok(());
        };
        let n = self.number;
        if !self.shape.cuts_in_bore() {
            return Err(format!(
                "Tool {n} does not cut in a bore: only boring bars and inside grooving and threading tools take a smallest bore."
            ));
        }
        if !(bore.is_finite() && bore > 0.0) {
            return Err(format!("Tool {n}'s smallest bore must be above zero."));
        }
        Ok(())
    }

    /// A lathe tool as the engine's turning computes with it.
    pub fn turning_engine(&self) -> Result<engine::TurningTool, String> {
        use engine::turning::TurningToolKind as K;
        let kind = match self.shape {
            ToolKind::Turning { .. } => K::Turning,
            ToolKind::Boring { .. } => K::Boring {
                bar_diameter: self.diameter,
            },
            ToolKind::Grooving { width, inside, .. } => K::Grooving { width, inside },
            ToolKind::Parting { width } => K::Parting { width },
            ToolKind::Threading { angle, inside, .. } => K::Threading { angle, inside },
            _ => {
                return Err(format!(
                    "Tool {} is a milling tool, not a lathe tool.",
                    self.number
                ));
            }
        };
        let nose_radius = match self.shape {
            ToolKind::Turning { nose_radius }
            | ToolKind::Boring { nose_radius }
            | ToolKind::Grooving { nose_radius, .. } => nose_radius,
            _ => 0.0,
        };
        let name = if self.name.trim().is_empty() {
            self.default_name()
        } else {
            self.name.clone()
        };
        // Checked when the tool is put and when the design opens; again here
        // so that no tool reaches the post with an offset it cannot write.
        self.check_offset()?;
        let tool = engine::TurningTool {
            number: self.number,
            // Its own offset number, or its station's (mitcad#2828).
            offset: self.offset.unwrap_or(0),
            name,
            kind,
            nose_radius,
            max_depth: self.flute_length,
            // The trailing edge the simulation draws (mitcad#2503).
            back_angle: matches!(
                self.shape,
                ToolKind::Turning { .. } | ToolKind::Boring { .. }
            )
            .then(|| self.back_angle())
            .flatten(),
        };
        tool.validate()?;
        Ok(tool)
    }

    /// The tool as Turn Drill takes it: in a static holder on the
    /// spindle's axis, the part turning ([`ToolKind::cuts_on_centre`]).
    pub fn on_centre_engine(&self) -> Result<engine::TurningTool, String> {
        use engine::turning::TurningToolKind;
        let drill = |point_angle, tip_diameter| TurningToolKind::Drill {
            diameter: self.diameter,
            point_angle,
            tip_diameter,
        };
        let kind = match self.shape {
            ToolKind::Drill { point_angle } | ToolKind::SpotDrill { point_angle } => {
                drill(point_angle, 0.0)
            }
            ToolKind::Countersink {
                angle,
                tip_diameter,
            } => drill(angle, tip_diameter),
            ToolKind::Reamer => drill(180.0, 0.0),
            ToolKind::Tap {
                pitch, left_hand, ..
            } => TurningToolKind::Tap {
                diameter: self.diameter,
                pitch,
                left_hand,
                drill: self.tap_drill_diameter().unwrap_or(self.diameter),
            },
            _ => {
                return Err(
                    "Turn Drill needs a drill, a spot drill, a countersink, a reamer or a tap."
                        .to_owned(),
                );
            }
        };
        self.check_offset()?;
        let tool = engine::TurningTool {
            number: self.number,
            offset: self.offset.unwrap_or(0),
            name: if self.name.trim().is_empty() {
                self.default_name()
            } else {
                self.name.clone()
            },
            kind,
            nose_radius: 0.0,
            max_depth: self.flute_length,
            back_angle: None,
        };
        tool.validate()?;
        Ok(tool)
    }
}

/// A machine's tools by number (the tool library of one machine).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CamToolLibrary {
    #[serde(default)]
    pub tools: Vec<CamTool>,
}

impl CamToolLibrary {
    pub fn get(&self, number: u32) -> Option<&CamTool> {
        self.tools.iter().find(|t| t.number == number)
    }

    /// Adds a tool or replaces the one with its number; sorted by number.
    pub fn put(&mut self, tool: CamTool) {
        match self.tools.iter_mut().find(|t| t.number == tool.number) {
            Some(t) => *t = tool,
            None => {
                self.tools.push(tool);
                self.tools.sort_by_key(|t| t.number);
            }
        }
    }

    /// Takes a tool away; whether it was there.
    pub fn remove(&mut self, number: u32) -> bool {
        let before = self.tools.len();
        self.tools.retain(|t| t.number != number);
        self.tools.len() != before
    }

    pub fn check(&self) -> Result<(), String> {
        if self.tools.len() > MAX_TOOLS {
            return Err(format!("A tool library has at most {MAX_TOOLS} tools."));
        }
        for (i, tool) in self.tools.iter().enumerate() {
            tool.check()?;
            if self.tools[..i].iter().any(|t| t.number == tool.number) {
                return Err(format!("Two tools have the number {}.", tool.number));
            }
        }
        Ok(())
    }
}

// Machines.

/// Where a design's machine was copied from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineOrigin {
    /// `user` or `project`, or `examples` for one of MitCad's example
    /// machines (mitcad#2901).
    pub library: String,
    pub id: String,
    /// The library file's version that was copied.
    #[serde(default)]
    pub version: u32,
}

/// A machine the design's setups use, with its tool library: a copy, so
/// that a design machines the same after the library changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CamMachine {
    /// Its id in the design (and the library's file name): letters,
    /// digits, `_` and `-`.
    pub id: String,
    pub machine: Machine,
    #[serde(default)]
    pub tools: CamToolLibrary,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<MachineOrigin>,
}

/// Whether a text is a machine id: 1 to 64 ASCII letters, digits, `_` or
/// `-`.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

impl CamMachine {
    /// What is wrong with a machine put in: [`Self::check_stored`] and a
    /// controller MitCad writes for, of the machine's kind.
    pub fn check(&self) -> Result<(), String> {
        self.check_with(true)
    }

    /// What is wrong with a machine a design file keeps,
    /// whatever its controller: a controller MitCad does not write for (a
    /// design made in another build, mitcad#2531) still opens with its
    /// toolpaths, and the post refuses when asked to write G-code.
    pub fn check_stored(&self) -> Result<(), String> {
        self.check_with(false)
    }

    fn check_with(&self, controller: bool) -> Result<(), String> {
        if !valid_id(&self.id) {
            return Err(
                "A machine's id is 1 to 64 letters, digits, underscores or hyphens.".to_owned(),
            );
        }
        let m = &self.machine;
        if m.name.trim().is_empty() || m.name.chars().count() > MAX_NAME {
            return Err("A machine needs a name of at most 120 characters.".to_owned());
        }
        let lathe = m.lathe.is_some();
        // A post of the user's own (mitcad#2838): whether the design keeps
        // it and of which kind is told when posting, in words.
        let known = !controller
            || engine::my_post::post_id(&m.controller).is_some_and(engine::my_post::valid_id)
            || if lathe {
                engine::turning_dialect(&m.controller).is_some()
            } else {
                engine::dialect(&m.controller).is_some()
            };
        if !known {
            // A dialect of the other kind of machine says which kind it is
            // for (mitcad#2119); an unknown one is only refused.
            return Err(if lathe {
                match engine::dialect(&m.controller) {
                    Some(d) => format!(
                        "The lathe {} needs a lathe controller; {} writes for milling machines.",
                        m.name,
                        d.label()
                    ),
                    None => format!(
                        "The machine {} has a controller MitCad does not write for.",
                        m.name
                    ),
                }
            } else {
                match engine::turning_dialect(&m.controller) {
                    Some(d) => format!(
                        "The machine {} is a milling machine; {} writes for lathes.",
                        m.name,
                        d.label()
                    ),
                    None => format!(
                        "The machine {} has a controller MitCad does not write for.",
                        m.name
                    ),
                }
            });
        }
        if let Some(l) = &m.lathe {
            l.validate()
                .map_err(|e| format!("The machine {}: {e}", m.name))?;
        }
        if let Some(table) = &m.table {
            if lathe {
                return Err(format!("The lathe {} has no table.", m.name));
            }
            table
                .validate()
                .map_err(|e| e.to_string())
                .and_then(|()| part_table::check(table))
                .map_err(|e| format!("The machine {}: {e}", m.name))?;
        }
        for tool in &self.tools.tools {
            tool_fits(tool, m)?;
        }
        if !(m.spindle.min_rpm >= 0.0 && m.spindle.max_rpm >= m.spindle.min_rpm) {
            return Err(format!(
                "The machine {}'s spindle speeds must run from a minimum up to a maximum.",
                m.name
            ));
        }
        if !(m.max_feed > 0.0 && m.rapid_feed > 0.0) {
            return Err(format!(
                "The machine {}'s feeds must be above zero.",
                m.name
            ));
        }
        if lathe && (m.max_feed_z.is_some() || m.acceleration_z.is_some()) {
            return Err(format!(
                "The lathe {} takes no maximum Z feed or Z acceleration.",
                m.name
            ));
        }
        let above_zero = |v: Option<f64>| v.is_none_or(|v| v.is_finite() && v > 0.0);
        if !above_zero(m.max_feed_z) {
            return Err(format!(
                "The machine {}'s maximum Z feed must be above zero.",
                m.name
            ));
        }
        if !above_zero(m.acceleration_z) {
            return Err(format!(
                "The machine {}'s Z acceleration must be above zero.",
                m.name
            ));
        }
        self.tools
            .check()
            .map_err(|e| format!("The machine {}: {e}", m.name))
    }
}

// Setups.

/// The stock a setup cuts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Stock {
    /// A box round the setup's bodies (their bounding box in the work
    /// axes) grown by margins: on the four sides, above and below.
    AroundBodies {
        #[serde(default = "zero")]
        side: CamValue,
        #[serde(default = "zero")]
        top: CamValue,
        #[serde(default = "zero")]
        bottom: CamValue,
    },
    /// A body of the design: its bounding box in the work axes, as the
    /// occurrence places it (see [`CamBody`]).
    Body {
        body: BodyUid,
        #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
        occurrence: OccurrencePath,
    },
    /// A box of a bought size (idea I6a): `x`, `y`, `z` along the work
    /// axes, the bodies' box centred in it across and its top `top`
    /// under the stock's top (0: flush). A mill's only; refused when the
    /// bodies do not fit in it. In a setup without bodies (mitcad#8005) the
    /// box of the sketch regions, sketches, sketch curves and texts its
    /// operations pick stands for theirs, with no check that it fits;
    /// before the first pick the stock is centred on the work zero, its top
    /// there.
    Fixed {
        x: CamValue,
        y: CamValue,
        z: CamValue,
        #[serde(default = "zero")]
        top: CamValue,
        /// X Offset and Y Offset: the stock's centre
        /// moved this far from the bodies' centre along X and Y.
        #[serde(default = "zero")]
        x_offset: CamValue,
        #[serde(default = "zero")]
        y_offset: CamValue,
    },
    /// A round bar (GitHub #2061), upright or lying along a work axis: the
    /// bodies' box centred on the bar's axis across and along it, its top
    /// `top` under the bar's highest point (0: flush). A mill's only;
    /// refused when the bodies do not fit in it. Without bodies the picked
    /// outlines stand for them, as for `Fixed`.
    Round {
        diameter: CamValue,
        length: CamValue,
        #[serde(default)]
        axis: BarAxis,
        #[serde(default = "zero")]
        top: CamValue,
    },
}

/// The work axis a round bar's own axis is along.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BarAxis {
    /// Lying along the work X.
    #[default]
    X,
    /// Lying along the work Y.
    Y,
    /// Upright.
    Z,
}

impl BarAxis {
    /// The axis's number: 0 X, 1 Y, 2 Z.
    pub fn index(self) -> usize {
        match self {
            BarAxis::X => 0,
            BarAxis::Y => 1,
            BarAxis::Z => 2,
        }
    }

    pub fn from_index(index: usize) -> BarAxis {
        match index {
            0 => BarAxis::X,
            1 => BarAxis::Y,
            _ => BarAxis::Z,
        }
    }
}

impl Stock {
    /// The stock body, when the stock is one.
    pub fn body(&self) -> Option<CamBody> {
        match self {
            Stock::Body { body, occurrence } => Some(CamBody {
                body: *body,
                occurrence: occurrence.clone(),
            }),
            Stock::AroundBodies { .. } | Stock::Fixed { .. } | Stock::Round { .. } => None,
        }
    }
}

/// A body a setup machines, with the occurrence that places it: the
/// occurrences from the design's root down to the body's component
/// (`"O1/O4"`). Empty for a body of the root, or of a component placed
/// once (its only placement). A component placed twice has a body in
/// each placement. Written as the body's id alone when the occurrence is
/// empty (`"F2.b0"`), else as `{"body", "occurrence"}`.
#[derive(Debug, Clone, PartialEq)]
pub struct CamBody {
    pub body: BodyUid,
    pub occurrence: OccurrencePath,
}

impl From<BodyUid> for CamBody {
    fn from(body: BodyUid) -> Self {
        CamBody {
            body,
            occurrence: OccurrencePath::default(),
        }
    }
}

/// [`CamBody`] as written: the body's id alone, or with its occurrence.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum CamBodyText {
    Plain(BodyUid),
    Placed {
        body: BodyUid,
        #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
        occurrence: OccurrencePath,
    },
}

impl Serialize for CamBody {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if self.occurrence.is_empty() {
            CamBodyText::Plain(self.body).serialize(s)
        } else {
            CamBodyText::Placed {
                body: self.body,
                occurrence: self.occurrence.clone(),
            }
            .serialize(s)
        }
    }
}

impl<'de> Deserialize<'de> for CamBody {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match CamBodyText::deserialize(d)? {
            CamBodyText::Plain(body) => body.into(),
            CamBodyText::Placed { body, occurrence } => CamBody { body, occurrence },
        })
    }
}

impl Default for Stock {
    fn default() -> Self {
        Stock::AroundBodies {
            side: zero(),
            top: zero(),
            bottom: zero(),
        }
    }
}

/// A point of the stock's box in the work axes: a corner, the middle of
/// an edge or of a face (the Setup panel's points on the stock). Each
/// axis -1 (its lowest: left, front, bottom), 0 (the middle) or 1;
/// written `<top|middle|bottom>[_<front|back>][_<left|right>]`, `center`
/// for the middle of a face's both axes (`top_center`), as before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StockPoint {
    pub x: i8,
    pub y: i8,
    pub z: i8,
}

impl Default for StockPoint {
    /// The top's corner at the lowest X and Y (the usual router zero).
    fn default() -> Self {
        StockPoint::TOP_FRONT_LEFT
    }
}

impl StockPoint {
    pub const TOP_FRONT_LEFT: StockPoint = StockPoint { x: -1, y: -1, z: 1 };
    pub const TOP_CENTER: StockPoint = StockPoint { x: 0, y: 0, z: 1 };

    /// The point of a box `[min, max]`.
    pub fn of(self, min: [f64; 3], max: [f64; 3]) -> [f64; 3] {
        let at = |k: usize, s: i8| match s {
            -1 => min[k],
            1 => max[k],
            _ => (min[k] + max[k]) / 2.0,
        };
        [at(0, self.x), at(1, self.y), at(2, self.z)]
    }

    /// Every point on the box's faces: 9 on the top, 8 round the middle,
    /// 9 on the bottom.
    pub fn all() -> Vec<StockPoint> {
        let mut out = Vec::new();
        for z in [1, 0, -1] {
            for y in [-1, 0, 1] {
                for x in [-1, 0, 1] {
                    if (x, y, z) != (0, 0, 0) {
                        out.push(StockPoint { x, y, z });
                    }
                }
            }
        }
        out
    }

    pub fn name(self) -> String {
        let z = match self.z {
            1 => "top",
            -1 => "bottom",
            _ => "middle",
        };
        let y = match self.y {
            -1 => Some("front"),
            1 => Some("back"),
            _ => None,
        };
        let x = match self.x {
            -1 => Some("left"),
            1 => Some("right"),
            _ => None,
        };
        match (y, x) {
            (None, None) => format!("{z}_center"),
            (y, x) => [Some(z), y, x]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join("_"),
        }
    }

    pub fn parse(name: &str) -> Option<StockPoint> {
        StockPoint::all()
            .into_iter()
            .chain([StockPoint { x: 0, y: 0, z: 0 }])
            .find(|p| p.name() == name)
    }
}

impl Serialize for StockPoint {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.name())
    }
}

impl<'de> Deserialize<'de> for StockPoint {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let name = String::deserialize(d)?;
        StockPoint::parse(&name).ok_or_else(|| {
            serde::de::Error::custom(format!(
                "unknown stock point `{name}`: a corner, edge middle or face middle of the stock's box such as `top_front_left`, `top_front`, `middle_front_left` or `top_center`"
            ))
        })
    }
}

/// Where the work zero is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WcsOrigin {
    /// A point of the stock's box.
    Stock {
        #[serde(default)]
        corner: StockPoint,
    },
    /// The same point of the machined bodies' own box (the model box, no
    /// margins): the zero stays on the part when the stock has more round
    /// it.
    Model {
        #[serde(default)]
        corner: StockPoint,
    },
    /// A point of the model: a vertex, a sketch point, a circular edge's
    /// centre, a straight edge's middle (any point reference), in the
    /// occurrence it was picked in (see [`CamInput`]). Boxed: a reference
    /// is much larger than a corner (the JSON is the same).
    Point {
        at: Box<GeomRef>,
        #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
        occurrence: OccurrencePath,
    },
    /// On a lathe: the part's front, the end away from the chuck (the
    /// work zero a stock point gives there too).
    PartFront,
    /// On a lathe: the stock's front, the part's front and the stock left
    /// in front of it.
    StockFront,
    /// On a lathe: the part's back, the end towards the chuck.
    PartBack,
}

impl WcsOrigin {
    /// Whether it is a lathe's own (the part's or the stock's front, the
    /// part's back), refused on a mill.
    pub fn lathe_only(&self) -> bool {
        matches!(
            self,
            WcsOrigin::PartFront | WcsOrigin::StockFront | WcsOrigin::PartBack
        )
    }
}

impl Default for WcsOrigin {
    fn default() -> Self {
        WcsOrigin::Stock {
            corner: StockPoint::default(),
        }
    }
}

/// Which two of a mill's work axes are given (picked, or the design's
/// own); the third follows from them, right-handed (mitcad#3012).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WcsOrientation {
    /// Z and X given, Y follows (as before the orientation existed).
    #[default]
    ZAndX,
    /// Z and Y given, X follows.
    ZAndY,
    /// X and Y given, Z follows.
    XAndY,
}

impl WcsOrientation {
    pub fn is_default(&self) -> bool {
        *self == WcsOrientation::ZAndX
    }

    /// The axis that follows from the other two (0 X, 1 Y, 2 Z).
    pub fn follows(self) -> usize {
        match self {
            WcsOrientation::ZAndX => 1,
            WcsOrientation::ZAndY => 0,
            WcsOrientation::XAndY => 2,
        }
    }

    /// Why a pick of the axis that follows is refused.
    pub fn pick_follows(self) -> &'static str {
        match self {
            WcsOrientation::ZAndX => {
                "Y follows from Z and X: clear the Y pick, or choose Z and Y or X and Y."
            }
            WcsOrientation::ZAndY => {
                "X follows from Z and Y: clear the X pick, or choose Z and X or X and Y."
            }
            WcsOrientation::XAndY => {
                "Z follows from X and Y: clear the Z pick, or choose Z and X or Z and Y."
            }
        }
    }

    /// Why a flip of the axis that follows is refused.
    pub fn flip_follows(self) -> &'static str {
        match self {
            WcsOrientation::ZAndX => "Y follows from Z and X: flip Z or X instead.",
            WcsOrientation::ZAndY => "X follows from Z and Y: flip Z or Y instead.",
            WcsOrientation::XAndY => "Z follows from X and Y: flip X or Y instead.",
        }
    }
}

/// The orientation, a Y pick or a flip asked of a lathe's setup
/// (mitcad#3012).
pub const LATHE_AXES: &str = "A lathe's axes are its own: the orientation, a Y pick and the \
                              flips are a mill's; Reverse Z turns a lathe's part round.";

/// The work coordinate system: its origin and axes. Z is the tool axis,
/// pointing up out of the material.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Wcs {
    #[serde(default)]
    pub origin: WcsOrigin,
    /// Z along a planar face's outward normal, a plane's normal or an axis
    /// (a straight edge, a cylindrical face); the design's Z when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z: Option<GeomRef>,
    /// The occurrence `z` was picked in (see [`CamInput`]).
    #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
    pub z_occurrence: OccurrencePath,
    /// X along an axis (a straight edge), turned into the plane across Z;
    /// the plane's own X (a face's), else the design's X, when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<GeomRef>,
    /// The occurrence `x` was picked in.
    #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
    pub x_occurrence: OccurrencePath,
    /// Which two axes are given; the third follows (a mill's only,
    /// mitcad#3012). Z and X when left out.
    #[serde(default, skip_serializing_if = "WcsOrientation::is_default")]
    pub orientation: WcsOrientation,
    /// Y along an axis (a straight edge), with the orientation `z_and_y`
    /// (turned square to Z) or `x_and_y` (turned square to X); the
    /// design's own Y when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<GeomRef>,
    /// The occurrence `y` was picked in.
    #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
    pub y_occurrence: OccurrencePath,
    /// A given axis turned the other way (a mill's only). The axis that
    /// follows turns with it, so the axes stay right-handed: a half turn
    /// about the other given axis.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip_x: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip_y: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip_z: bool,
}

impl Wcs {
    /// Whether anything but the Z and X picks is set: the orientation,
    /// the Y pick or a flip (a mill's only).
    pub fn mill_axes_set(&self) -> bool {
        !self.orientation.is_default() || self.y.is_some() || self.flips().contains(&true)
    }

    /// The picks of X, Y and Z: whether each is given.
    pub fn picked(&self) -> [bool; 3] {
        [self.x.is_some(), self.y.is_some(), self.z.is_some()]
    }

    /// The flips of X, Y and Z.
    pub fn flips(&self) -> [bool; 3] {
        [self.flip_x, self.flip_y, self.flip_z]
    }

    /// What is refused of the axes alone: a pick or a flip of the axis
    /// that follows.
    pub fn check_axes(&self) -> Result<(), &'static str> {
        let follows = self.orientation.follows();
        if self.picked()[follows] {
            return Err(self.orientation.pick_follows());
        }
        if self.flips()[follows] {
            return Err(self.orientation.flip_follows());
        }
        Ok(())
    }
}

fn one_u8() -> u8 {
    1
}

fn default_safe_height() -> CamValue {
    CamValue::Number(15.0)
}

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

/// A setup: one clamping of the stock and what is cut in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CamSetup {
    /// Unique among the design's setups and operations.
    pub id: u32,
    pub name: String,
    /// The bodies it machines, each as its occurrence places it; every
    /// body at the marker, as placed, when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<CamBody>,
    /// The bodies that hold the stock (FX2: a vise, clamps, a plate), each
    /// as its occurrence places it: never machined, and the tools are
    /// checked against them. Written only when there are some.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fixtures: Vec<CamBody>,
    #[serde(default)]
    pub stock: Stock,
    /// What the stock is made of (mitcad#7215): the body's material or one
    /// picked by hand. The operations take their tool's speeds for what it
    /// cuts like; none (Not Given): the tool's plain speeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stock_material: Option<StockMaterial>,
    /// The cutting group its toolpaths were made by before the stock had a
    /// design material (the `stock_material` of the design's file then).
    /// Never shown: an operation is out of date when its speeds are no
    /// longer the ones this gives, so that opening an older design leaves
    /// its toolpaths up to date (docs/cam.md, "What puts a toolpath out of
    /// date").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut_as: Option<WorkMaterial>,
    #[serde(default)]
    pub wcs: Wcs,
    /// 1 to 6 for G54 to G59.
    #[serde(default = "one_u8")]
    pub work_offset: u8,
    /// How far above the stock's top the tool changes and travels.
    #[serde(default = "default_safe_height")]
    pub safe_height: CamValue,
    /// The Clamp Height (mill setups): a work Z that
    /// every move across that is not a cut goes at or above, for clamps
    /// and screws on the table that are not modelled; none (the default):
    /// the moves as the operations make them. Written only when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clamp_height: Option<CamValue>,
    /// The design's machine (its id).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    /// The post-processor's dialect; the machine's controller when left
    /// out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dialect: Option<String>,
    /// Units (millimetres or inches), arcs, line numbers, comments, tool
    /// length offsets of the written program; the units are stored only
    /// when they were chosen (mitcad#5152, [`SetupPost`]).
    #[serde(default)]
    pub post: SetupPost,
    /// The program probes the work zero first (MillenniumOS' G6600).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub probe_work_zero: bool,
    /// The user's notes on the setup for the operator (setup sheets SS2):
    /// on the setup sheet, and a comment line each at the start of a
    /// milling program. Written only when some.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    /// The machine position of the work zero, for the machine check.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placement: Option<[f64; 3]>,
    /// Its toolpaths drawn in the view: the Browser's eye, kept in the
    /// design (written only when off). Display state: it changes no
    /// fingerprint.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub visible: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub operations: Vec<CamOperation>,
    /// What a setup on a lathe adds (mitcad#1869).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lathe: Option<LatheSetup>,
    /// A mill setup's blocks of manual G-code (PT4), as a lathe setup's
    /// (`LatheSetup::manual_code`, which a lathe setup keeps them in), in
    /// their order. Written only when there are some.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub manual_code: Vec<ManualCode>,
    /// Its toolpath patterns (PT1, [`pattern`]): runs of its operations cut
    /// again at more places. Written only when there are some.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub patterns: Vec<CamPattern>,
    /// The sheet of a nest it machines (mitcad#3362): its bodies are the
    /// copies on the sheet and its stock the sheet's box (see
    /// [`nest`]); `bodies` and `stock` are not used then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nest: Option<NestSheetRef>,
}

/// A lathe setup's own values (mitcad#1869, `docs/cam.md`, "Turning"):
/// the stock's bore (a tube, a drilled hole), where the turret indexes,
/// the program's number and where the chuck's jaws are.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LatheSetup {
    /// The stock's bore diameter; a solid bar when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stock_bore: Option<CamValue>,
    /// A bar of a given size (mitcad#2550), with stock `around_bodies`
    /// only: its diameter in place of the side margin, and its length
    /// from its face (the top margin in front of the part's face) towards
    /// the chuck in place of the bottom margin; each margin when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stock_diameter: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stock_length: Option<CamValue>,
    /// The tool change position: a diameter and a work Z; 50 mm clear of
    /// the stock's diameter and its face when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_diameter: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_z: Option<CamValue>,
    /// The Z the work zero's place has (the setup's `wcs.origin`): 0, the
    /// work zero there, when left out; -50 puts the work zero 50 mm in
    /// front of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin_z: Option<CamValue>,
    /// The program's number (`O1000`), 1 to 9999.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program_number: Option<u32>,
    /// How far the chuck's jaws are behind the stock's back (the end
    /// towards the chuck), for the lathe check; unchecked when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chuck_gap: Option<CamValue>,
    /// The sub-spindle takes the part over before the operations on its
    /// back (mitcad#2319); none: the program stays on the main spindle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hand_over: Option<HandOverSetup>,
    /// Blocks of G-code the programmer writes into the program between
    /// the operations (mitcad#2506), in their order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub manual_code: Vec<ManualCode>,
    /// The turned profile is the bodies spun about the spindle axis
    /// (mitcad#2629): every feature at whatever spindle angle, not only
    /// what the section through the axis cuts, so that turning leaves the
    /// material live tools mill. The live tools read the bodies as they
    /// are.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spun_target: bool,
    /// Z points the other way along the spindle axis (mitcad#2763): the
    /// part is turned from its other end, as in a second operation with
    /// the part turned round in the chuck. The part's front (the work
    /// zero's default place, the stock's top margin) is then the end that
    /// was its back. Written only when set.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reverse_z: bool,
    /// Points profiles (mitcad#2766): rows of points, as a table, which
    /// Turn Roughing and Turn Finishing may follow in place of the
    /// model's section (`TurningInput::profile`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub profiles: Vec<PointsProfile>,
}

/// A points profile of a lathe setup (mitcad#2766): rows of points
/// through which a turning operation's contour runs in order, with
/// straight lines and a radius or chamfer at a row's corner (`mitcad_cam`
/// `turning::points`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PointsProfile {
    /// Unique in the setup; operations name it (`turning.profile`).
    pub id: u32,
    pub name: String,
    #[serde(default)]
    pub points: Vec<PointsRow>,
    /// Drawn in the view while its setup is shown (the Browser's eye,
    /// mitcad#2767), kept in the design, written only when off (older
    /// designs: shown). Display state: it changes no fingerprint.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub visible: bool,
}

/// A row of a points profile: X a diameter, Z from the work zero; either
/// left out with the angle of the line from the row before (degrees from
/// +Z, counterclockwise with X up: 180 along the axis towards the chuck,
/// 90 straight out); a radius at the corner, or a chamfer.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PointsRow {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner: Option<CamValue>,
    /// The corner is a chamfer, not a radius.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chamfer: bool,
}

/// The most points profiles a lathe setup has (mitcad#2766).
pub const MAX_POINTS_PROFILES: usize = 64;
/// The most rows a points profile has.
pub const MAX_POINTS_ROWS: usize = 500;

/// A block of G-code the programmer writes into a lathe setup's program
/// (mitcad#2506): the stock's handling the operations do not compute, as
/// pulling the bar after parting off. It is written as it is after the
/// operation `after` (its id; before the first operation when left out),
/// and after the blocks before it that follow the same operation; when
/// that operation is suppressed, where it would be. Neither the simulation
/// nor the read-back of the program sees what it does: the post leaves the
/// machine in a defined state before it (the coolant and the spindle off,
/// the tool at the tool change position) and states everything again after
/// it (`docs/cam.md`, "Manual G-code").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ManualCode {
    #[serde(default = "manual_code_name")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<u32>,
    /// Its lines, as they are written.
    #[serde(default)]
    pub text: String,
}

fn manual_code_name() -> String {
    "Manual G-code".to_owned()
}

/// The most lines a manual block has (mitcad#2506).
pub const MAX_MANUAL_LINES: usize = 500;
/// The most manual blocks a setup has.
pub const MAX_MANUAL_BLOCKS: usize = 64;

impl ManualCode {
    /// Its lines that are written: each trimmed, blank ones left out.
    pub fn lines(&self) -> Vec<String> {
        self.text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect()
    }
}

impl CamSetup {
    /// Its manual G-code blocks (mitcad#2506, PT4): a lathe setup's, then
    /// a mill setup's own.
    pub fn manual_blocks(&self) -> impl Iterator<Item = &ManualCode> {
        self.lathe
            .iter()
            .flat_map(|l| &l.manual_code)
            .chain(&self.manual_code)
    }

    /// Keeps the manual blocks in their place when an operation leaves the
    /// setup (mitcad#2506): those after it follow the operation before it,
    /// or come first.
    pub fn operation_leaves(&mut self, index: usize) {
        let Some(gone) = self.operations.get(index).map(|o| o.id) else {
            return;
        };
        let before = index
            .checked_sub(1)
            .and_then(|i| self.operations.get(i))
            .map(|o| o.id);
        let lathe = self.lathe.iter_mut().flat_map(|l| &mut l.manual_code);
        for block in lathe.chain(&mut self.manual_code) {
            if block.after == Some(gone) {
                block.after = before;
            }
        }
        // Nor in a pattern (PT1).
        self.operation_leaves_patterns(gone);
    }
}

/// The sub-spindle's hand-over of a lathe setup (mitcad#2319), each value
/// its default when left out: the sub-spindle grips the part 10 mm from
/// its back (the work Z where its jaws' face comes to), pulls it 50 mm
/// back, the spindles synchronised at 500 rpm, the sub-spindle coming up at
/// 1000 mm/min, its work offset G55.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HandOverSetup {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grip_z: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub withdraw: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rpm: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feed: Option<CamValue>,
    /// 1 to 6 for G54 to G59.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work_offset: Option<u8>,
}

impl LatheSetup {
    /// The points profile with the id, when the setup has it.
    pub fn profile(&self, id: u32) -> Option<&PointsProfile> {
        self.profiles.iter().find(|p| p.id == id)
    }
}

/// The depths an operation cuts between (work Z); each from the stock and
/// the inputs when left out.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DepthsInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottom: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_down: Option<CamValue>,
}

/// The heights the tool moves at between cuts (work Z).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HeightsInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clearance: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retract: Option<CamValue>,
    /// Feed Height (LK4a): the rapid down before a plunge or an entry
    /// ends here and the feed starts here; empty: at the retract height
    /// (files without it unchanged). Not used by Drill.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feed: Option<CamValue>,
}

/// Speeds and feeds of an operation; the tool's where left out.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CuttingInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spindle_rpm: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feed: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plunge_feed: Option<CamValue>,
    /// Ramp Feedrate (RF1): the feed of helixes and ramps going down into
    /// the material; empty: [`RAMP_SHARE`] of the feed, or in an operation
    /// from before it (`ramp_from_feed` unset) the plunge feed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ramp_feed: Option<CamValue>,
    /// Set on every operation made since the Ramp Feedrate: an empty one is
    /// a share of the feed. Operations in older files go down at the plunge
    /// feed as they did (their programs unchanged).
    #[serde(default, skip_serializing_if = "is_false")]
    pub ramp_from_feed: bool,
}

/// An empty Ramp Feedrate's share of the feed (the usual rule: ramps and
/// helixes at about 70 % of the cutting feed).
pub const RAMP_SHARE: f64 = 0.7;

/// How the tool goes into the material.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Entry {
    /// Straight down (a centre-cutting tool).
    Plunge,
    /// Down along the cut at an angle (degrees from the horizontal).
    Ramp { angle: CamValue },
    /// Down a helix of a radius at an angle.
    Helix {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        radius: Option<CamValue>,
        angle: CamValue,
        /// Helical Ramp Diameter (the tool center's circle, GitHub
        /// #1254), taken in place of `radius` when given: the Pocket,
        /// Adaptive Clearing and 3D Roughing panels write it, a saved
        /// `radius` shown there doubled; the engine still takes a radius.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        diameter: Option<CamValue>,
    },
}

/// Holding tabs left on an outside contour, laid out along each outline
/// by their `count` (Tab Count) or by their `spacing` (Tab Spacing, a tab
/// about every so many mm, at least one; GitHub #1770), or placed at
/// `positions` (Tab Positions, mitcad#6197: picked points, `point` inputs,
/// each a tab on the outline it is nearest): one of the three. A file of
/// before the spacing, `{count, width, height}`, and one of before the
/// positions and the shape read and write as they were.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tabs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub positions: Option<Vec<CamInput>>,
    pub width: CamValue,
    pub height: CamValue,
    /// Tab Shape (mitcad#6197); left out when flat.
    #[serde(default, skip_serializing_if = "engine::ops::TabShape::is_flat")]
    pub shape: engine::ops::TabShape,
}

/// A lead into or out of a wall (LK5a): by default an arc of `radius`
/// (Lead Radius) after a straight line of `linear` (Linear Lead-In /
/// Lead-Out Distance, none: 0) square to the wall; Perpendicular and
/// Straight leads are one line of `linear`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lead {
    pub radius: CamValue,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linear: Option<CamValue>,
    #[serde(default, skip_serializing_if = "engine::ops::LeadKind::is_arc")]
    pub kind: engine::ops::LeadKind,
}

/// Multiple Finishing Passes on a Contour: `count` passes in all
/// (Number of Finishing Passes), `stepover` apart (Stepover), the last at
/// the wall.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FinishingPasses {
    pub count: u32,
    pub stepover: CamValue,
}

/// A Contour's ramp down the contour (mitcad#3017), in place of the passes
/// at set depths and of the entry: along each outline going down steadily
/// at `angle` from the top to the bottom, at most `max_stepdown` a lap
/// (the step down when left out), then once along it at the bottom. The
/// laps going down run at `feed` (the cutting feed when left out).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContourRamp {
    pub angle: CamValue,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_stepdown: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feed: Option<CamValue>,
}

/// Finishing Stepdowns on a Contour: the last `count` depths
/// (Finishing Stepdowns) `stepdown` apart (Finishing Stepdown), the
/// depths above them even at the step down.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FinishingStepdowns {
    pub count: u32,
    pub stepdown: CamValue,
}

/// Which way a facing's rows run (idea I2).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FacingRows {
    /// Along the work X, as facing always did.
    #[default]
    AlongX,
    AlongY,
    /// Along the longer side of the area faced: fewer turns.
    LongSide,
}

impl FacingRows {
    pub fn is_along_x(&self) -> bool {
        *self == FacingRows::AlongX
    }
}

/// The settings of adaptive clearing, for a 3D Roughing's levels: what each
/// is, [`OperationKind::Adaptive`] says at the field of its name.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AdaptiveSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_engagement: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub optimal_load: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition_type: Option<TransitionType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_cutting_radius: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_engagement_feed: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lift_height: Option<CamValue>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub both_ways: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_ramp_diameter: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_ramp_stepdown: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ramp_clearance: Option<CamValue>,
}

/// What an operation does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum OperationKind {
    /// Rows across the stock's top (or the inputs' extent).
    Facing {
        /// Which way the rows run (idea I2); along X when left out.
        #[serde(default, skip_serializing_if = "FacingRows::is_along_x")]
        rows: FacingRows,
        /// Every row cut the same way, back above the retract height.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        one_way: bool,
    },
    /// Along outlines: outside, inside or on the line.
    Contour {
        #[serde(default = "outside")]
        side: Side,
        /// Width of Cut: how wide the Contour is expected
        /// to cut, for the speeds and feeds calculator only (the toolpath
        /// doesn't read it); left out, a full slot (the stock may meet the
        /// whole tool).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        width_of_cut: Option<CutSize>,
        /// Height of Cut: how tall the cut on the tool
        /// is, for the calculator only; left out, the step down.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        height_of_cut: Option<CutSize>,
    },
    /// Offset loops clearing a region with its islands.
    Pocket,
    /// 2D Chamfer: a chamfer mill (a V-bit) breaks the top edge of the
    /// picked walls in one pass, its cone lying on the chamfer face, each
    /// edge at its own height and on its `side` (outside a boss, inside a
    /// hole; flipped outlines as a Contour's). Chamfer Width `width` (a
    /// length, more than 0; 0.5 mm when left out), Chamfer Tip Offset
    /// `tip_offset` (how far the tip goes below the chamfer, 0 or more;
    /// left out, 0.5 mm for a sharp tip and 0 for a flat one) and Chamfer
    /// Clearance `clearance` (how far the cone keeps from the part beside
    /// the chamfer, 0 or more; 0 when left out).
    #[serde(rename = "chamfer_2d")]
    Chamfer2d {
        #[serde(default = "outside")]
        side: Side,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        width: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tip_offset: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        clearance: Option<CamValue>,
    },
    /// Holes at points, in one go or in pecks (`chip_break`: pecks that
    /// back off a little instead of leaving the hole). `canned_cycle`
    /// allows the post to write the holes as the controller's drilling
    /// cycle (on by default); the setup's post settings
    /// (`post.canned_cycles`) decide whether cycles are written at all.
    Drill {
        #[serde(default)]
        peck: bool,
        #[serde(default)]
        chip_break: bool,
        #[serde(default = "allowed")]
        canned_cycle: bool,
        /// Cycle Type (H2a); left out: `peck` and `chip_break` decide, as
        /// before.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cycle: Option<DrillCycleType>,
        /// Dwelling Period at the bottom (seconds; Spot Drilling and
        /// Counterboring).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dwell: Option<CamValue>,
        /// Pecking Depth Reduction and Minimum Pecking Depth (pecking
        /// cycles).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        peck_reduction: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_peck: Option<CamValue>,
        /// Drill Tip Through Bottom: the bottom lowered by the drill's
        /// point length plus `break_through` (Break-Through Depth).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        tip_through: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        break_through: Option<CamValue>,
        /// Hole Selection (H1b): more holes found in the setup's bodies
        /// by a rule, drilled after the picked ones; left out: the picks
        /// alone.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        holes: Option<HoleSelection>,
        /// Hole Order (idea I14): nearest first when left out.
        #[serde(
            default,
            skip_serializing_if = "mitcad_cam::ops::drill::HoleOrder::is_nearest"
        )]
        order: mitcad_cam::ops::drill::HoleOrder,
        /// Accept Oversize (hole recognition HR1): a drill larger than the
        /// holes is meant (clearance holes); Post Process no longer warns
        /// of it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        oversize_ok: bool,
        /// Rigid Tapping (H2b): the feed locked to the spindle; off, a
        /// floating holder (with the Dwelling Period at the bottom). Left
        /// out: rigid.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rigid_tapping: Option<bool>,
        /// Already Drilled (H3): the holes are drilled for the tap elsewhere
        /// (an earlier setup, by hand), so Generate doesn't check that the
        /// earlier operations drilled them. The user takes the risk.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        already_drilled: bool,
    },
    /// Constant-engagement clearing of a region: the tool's arc in the
    /// material at most `max_engagement` (degrees, more than 0 and less
    /// than 180; 45 when left out, mitcad#2824), or set as
    /// Optimal Load, `optimal_load` (mm): the width of a straight cut
    /// with that arc, `D/2 (1 - cos angle)` for a tool of diameter `D`
    /// (more than 0 and less than `D`; not with `max_engagement`). It has
    /// no stepover: a `stepover` an older design saved with it is kept
    /// and not used.
    Adaptive {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_engagement: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        optimal_load: Option<CamValue>,
        /// Transition Type: how the tool goes from cut to cut
        /// where it stays down; left out, the straight line older designs
        /// cut.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        transition_type: Option<TransitionType>,
        /// Minimum Cutting Radius (mm, 0 or more): the smallest
        /// radius the tool's center turns in an inside corner, leaving the
        /// corners' material for another operation; left out, the tool
        /// goes fully into the corners as older designs cut.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_cutting_radius: Option<CamValue>,
        /// No-Engagement Feedrate (a length per minute, more
        /// than 0): the feed of the ways from cut to cut where the tool
        /// stays down and cuts nothing; left out, the cutting feed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        no_engagement_feed: Option<CamValue>,
        /// Lift Height (a length, 0 or more): how far the tool
        /// lifts off the floor on the ways from cut to cut that cut
        /// nothing; left out, it stays at the floor.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lift_height: Option<CamValue>,
        /// Direction "Both Ways" (GitHub #1254): a front from wall to
        /// wall may be cut from its end back where that saves the way back
        /// across cleared ground and the tool stays down; left out, every
        /// front runs in the operation's direction as older designs cut.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        both_ways: bool,
        /// Minimum Ramp Diameter (a length, more than 0): where
        /// the helix down into a closed area would have to be made smaller
        /// than this to fit, generating is refused in words, the area's
        /// place shown; left out, the helix shrinks (or the tool plunges)
        /// as older designs cut.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_ramp_diameter: Option<CamValue>,
        /// Maximum Ramp Stepdown (a length, more than 0): the
        /// most the helix goes down in one turn; left out, the ramping
        /// angle alone.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_ramp_stepdown: Option<CamValue>,
        /// Ramp Clearance Height (a length, 0 or more): how far
        /// above each level's top the helix or ramp starts; left out, at
        /// the top.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ramp_clearance: Option<CamValue>,
        /// Rest Machining: only what the earlier
        /// operations of the setup left is cleared, the stock as
        /// [`RestSource::PreviousOperations`] or a chosen
        /// [`RestSource::Operation`] cut it (a bigger tool is Rest
        /// Machining's own, refused here); left out, the whole area.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rest: Option<RestSource>,
    },
    /// What earlier cutting left in a region: by `source`, what the bigger
    /// tool `from_tool` (its number) could not reach (the default, what
    /// older files have), or the stock as earlier operations of the setup
    /// cut it (mitcad#2821).
    Rest {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from_tool: Option<u32>,
        #[serde(default, skip_serializing_if = "RestSource::is_bigger_tool")]
        source: RestSource,
    },
    // 3-axis machining of the bodies' surfaces (phase 3): their inputs
    // are bodies (the setup's when none) and, as a boundary, faces or
    // sketch profiles (the stock's outline when none).
    /// Levels from the top down, each a pocket of where the tool may go
    /// at that height; `adaptive` clears them with adaptive clearing.
    #[serde(rename = "roughing_3d")]
    Roughing3d {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        adaptive: bool,
        /// With `adaptive`: its settings, named as [`OperationKind::Adaptive`]
        /// names them.
        #[serde(flatten)]
        settings: Box<AdaptiveSettings>,
        /// With `adaptive`, Fine Stepdown: the levels deepest first, and up
        /// again from each deep one at most `fine_step_down` at a time (a
        /// quarter of the step down when left out) and at each floor, only
        /// where the deeper cuts left material; left out, every level whole,
        /// from the top, as older designs cut.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        fine_steps: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fine_step_down: Option<CamValue>,
        /// With `adaptive`, a 3D Adaptive Clearing: the levels deepest first
        /// also without `fine_steps`, up again then only at the floors
        ///; left out, as `fine_steps` says.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        deep_first: bool,
        /// With `adaptive`: a level less than a tenth of the tool deep is
        /// cut half the tool wide; left out, with the
        /// Optimal Load like the others.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        wide_where_shallow: bool,
        /// With `adaptive`, Rest Machining, as [`OperationKind::Adaptive`]'s:
        /// only what earlier operations left is cleared; left out, all.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rest: Option<RestSource>,
    },
    /// Parallel passes over the surfaces at `angle` (degrees from the work
    /// X; 0 when left out), where the surface is at most `slope` steep
    /// (degrees from the horizontal; every slope when left out).
    RasterFinish {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        angle: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slope: Option<CamValue>,
    },
    /// Constant-height contours round the surfaces at each level, where
    /// the surface is at least `slope` steep (every slope when left out).
    /// With `ramp` (mitcad#6016) down round each wall all the way in place
    /// of level by level (Constant Z), its values as a Contour's.
    WaterlineFinish {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slope: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ramp: Option<ContourRamp>,
    },
    /// The level areas of the surfaces, found by themselves (those of the
    /// picked faces when there are any), each finished at its own height by
    /// offset passes (mitcad#6015); sketch profiles bound where the tool's
    /// center goes.
    HorizontalFinish,
    // Turning on a lathe (mitcad#1869): from the profile of the setup's
    // bodies about the spindle axis. Z values are work Z along the
    // spindle (0 on the part's face, negative towards the chuck); a
    // diameter is a diameter.
    /// Facing the part's front from the stock's face.
    TurnFace,
    /// Roughing the outside or the bore in passes along Z; `plunge` how
    /// far the passes go into undercuts (mitcad#2549; not written when
    /// they do not, so older files keep their roughing).
    TurnRough {
        #[serde(default)]
        side: TurnSide,
        #[serde(default, skip_serializing_if = "Plunge::is_none")]
        plunge: Plunge,
    },
    /// Finishing the outside or the bore along its contour; `plunge` how
    /// it goes into undercuts (mitcad#2503; not written when it does
    /// not).
    TurnFinish {
        #[serde(default)]
        side: TurnSide,
        #[serde(default, skip_serializing_if = "Plunge::is_none")]
        plunge: Plunge,
    },
    /// A groove between two Z (from the groove's face input when left
    /// out), down to the profile there.
    TurnGroove {
        #[serde(default)]
        side: TurnSide,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        z_from: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        z_to: Option<CamValue>,
    },
    /// Parting the part off at its back (or at `z`).
    TurnPartOff {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        z: Option<CamValue>,
    },
    /// Drilling on the spindle's axis, the part turning, with a drill, spot
    /// drill, countersink or reamer in a static holder: `depth` from the
    /// part's face to where the drill's full diameter gets (`tip`: its
    /// tip); left out, for the part's own bore: 2 mm past the part's back
    /// through it, the tip at the bottom of a blind one. `peck` left out: by the tool and the depth
    /// ([`TurnPeck::auto`]), the peck depth `turning.peck`. With a tap
    /// (`cycle` tapping) it taps the drilled hole: `depth` is where the
    /// tap's end gets, its pitch and hand the tap's own, `tip` and `peck`
    /// not read.
    TurnDrill {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cycle: Option<TurnDrillCycle>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        depth: Option<CamValue>,
        #[serde(default, skip_serializing_if = "is_false")]
        tip: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        peck: Option<TurnPeck>,
    },
    /// A thread of `pitch` from `z_start` to `z_end` on `diameter` (the
    /// major diameter outside, the minor in a bore), `depth` deep
    /// (radius); the diameter and the Z from the threaded face input, the
    /// depth from the pitch, when left out. Filled from a standard thread
    /// (`thread`, mitcad#2782) the depth left out is its form's, an X2
    /// left out a taper pipe thread's 1:16 from the X1 in use over the Z
    /// span in use; a Z End left out with no face its standard length.
    /// `tip_radius` and `tip_corrected` (mitcad#3641): the insert's tip for
    /// the depth left out, and whether it counts without a standard.
    TurnThread {
        #[serde(default)]
        side: TurnSide,
        pitch: CamValue,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        diameter: Option<CamValue>,
        /// The crest diameter at `z_end` (X2): a tapered thread when it is
        /// not `diameter` (X1, at `z_start`); straight when left out.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        diameter_end: Option<CamValue>,
        /// The standard thread its values were filled from (the thread
        /// table's): its form sets the depth when none is given.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thread: Option<StandardThread>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        z_start: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        z_end: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        depth: Option<CamValue>,
        /// Insert Tip Radius (a length, 0 or more; mitcad#3641): the
        /// threading insert's tip radius for this operation in place of the
        /// tool's, which sets how deep the depth left out is cut; 0 a sharp
        /// tip. Left out, the tool's (a full-profile insert when it has
        /// none).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tip_radius: Option<CamValue>,
        /// Whether the depth left out without a standard is corrected for a
        /// partial-profile insert's tip (mitcad#3641): true on an operation
        /// made since or given an Insert Tip Radius
        /// ([`OperationKind::settle_tip_correction`]). Left out (an
        /// operation saved before) or false, a thread without a standard
        /// is cut from the pitch alone whatever the tool's tip, as it was,
        /// so that its program does not change.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tip_corrected: Option<bool>,
    },
    /// Router Edge milling (mitcad#2604, step 7): the cut of the Router
    /// Edge `feature` with the same router bit, its centre run along the
    /// edges (past the bearing) or the path, down to the Router Edge's
    /// depth below its face, in passes of the step down (one pass for a
    /// bit that narrows going up). `occurrence` is the one its body was
    /// picked in, as an input's. The tool must be that router bit: the
    /// same profile and sizes.
    RouterEdge {
        feature: FeatureUid,
        #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
        occurrence: OccurrencePath,
    },
    /// V-Carve (mitcad#5828): an engraving cutter or a chamfer mill (a
    /// V-bit) along the centre line of the picked closed outlines (faces,
    /// sketch profiles, a whole text), as deep at each point as they are
    /// wide there. Start Depth `start_depth` (below each area's top, 0
    /// when left out), Flat Depth `flat_depth` (the deepest it goes below
    /// Start Depth, the floor wider than the cone there cleared flat by
    /// rings of the V-bit; off when left out), Sharp Corner Angle
    /// `sharp_corner_angle` (corners at least this open are not followed
    /// into; 160° when left out), Tolerance `tolerance` (XY and Z of the
    /// fitted path, 0.01 mm when left out), Flat Stepover `flat_stepover`
    /// (40 % of the width at the Flat Depth when left out) and Preserve
    /// Order `preserve_order` (the areas in the order picked; else nearest
    /// first). Its Maximum Stepdown is the depths' `step_down` (one pass
    /// when left out). With V-Carve Clearances before it (mitcad#5834)
    /// its rings cut only the floor they left; Corner Sharpen
    /// `corner_sharpen` then also runs the V-bit into each corner of the
    /// floor they left round, rising on into the outlines' corner.
    VCarve {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start_depth: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        flat_depth: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sharp_corner_angle: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tolerance: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        flat_stepover: Option<CamValue>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        preserve_order: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        corner_sharpen: bool,
    },
    /// V-Carve Clearance (VC4, mitcad#5834): a flat end mill that clears
    /// the flat floors of the V-Carve `v_carve` (an operation id of the
    /// same setup, after it) before its V-bit, from its Start Depth down
    /// to its Flat Depth, the walls the V-bit's width there inside the
    /// outlines plus the Stock to Leave (the radial Allowance). One per
    /// tool, largest first: the first pockets, each later one cuts only
    /// what the ones before it left (on their simulated stock).
    VCarveClearance {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        v_carve: Option<u32>,
    },
    /// Inlay (mitcad#8015): the pocket or the piece of an inlay, by `half`,
    /// from the same picked closed outlines as a V-Carve's. Pocket Depth
    /// `pocket_depth` (needed), Bottom Gap `bottom_gap` (0.5 mm when left
    /// out), Surface Gap `surface_gap` (2 mm) and Border Width
    /// `border_width` (10 mm) are the same for both halves, each in a setup
    /// of its own. The piece is cut from the outlines mirrored left to
    /// right, everything round them within the border cleared down to the
    /// Pocket Depth less the Bottom Gap plus the Surface Gap. With
    /// `walls` sloping the tool is a V-bit, and Sharp Corner Angle (170°
    /// when left out), Tolerance, Flat Stepover and Preserve Order are a
    /// V-Carve's; straight, a flat end mill to whose radius the corners of
    /// both halves are rounded, the piece smaller by Side Clearance
    /// `side_clearance` (0.1 mm when left out) all round. V-Carve
    /// Clearances clear before it as before a V-Carve.
    Inlay {
        #[serde(default, skip_serializing_if = "is_inlay_pocket")]
        half: InlayHalf,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pocket_depth: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bottom_gap: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        surface_gap: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        border_width: Option<CamValue>,
        #[serde(default, skip_serializing_if = "is_sloping")]
        walls: InlayWallKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        side_clearance: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sharp_corner_angle: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tolerance: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        flat_stepover: Option<CamValue>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        preserve_order: bool,
    },
    /// Helical Bore (mitcad#6014): round holes and round pockets milled to
    /// size down one helix, a level turn at the bottom, a wide hole's core
    /// cleared by helices from the middle out. Each hole is as wide as its
    /// pick (a hole's wall, a circular edge, a sketch circle) and goes to
    /// its own bottom when Bottom is empty.
    HelicalBore {
        /// Pitch: the most a turn goes down (a length, more than 0, at
        /// most the flutes); left out, the ramping angle alone, at most
        /// the default step down a turn.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pitch: Option<CamValue>,
        /// Ramping Angle: the steepest the tool's center goes down (more
        /// than 0 and less than 90 degrees); left out, the pitch alone,
        /// 3 degrees without one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        angle: Option<CamValue>,
        /// Finishing Pass: one more helix at the wall after the roughing;
        /// left out, none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        finish: Option<BoreFinish>,
        /// Hole Selection, as a Drill's: more holes found in the setup's
        /// bodies by a rule; left out, the picks alone.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        holes: Option<HoleSelection>,
    },
    /// Deburr: a chamfer mill (a V-bit) or a ball end mill breaks every
    /// sharp edge of the setup's bodies (or of the picked ones) that it reaches from above,
    /// level or running up and down: `edges` picked, only those, or all but
    /// those. The Break Width `width` is seen from above (0.5 mm when left
    /// out), the tip `tip_offset` below the break (0.5 mm for a sharp tip, 0
    /// for a flat one; a ball has none). An edge is sharp when its faces turn by at least the
    /// Minimum Edge Angle `min_angle` (40 degrees). `passes` more than 1
    /// widen the break step by step. `only` the outside edges, no rim the
    /// tool would run inside of, or only the rims of round holes; left out,
    /// both and the pockets' too. `exclude_holes` leaves the rims of round
    /// holes from one diameter to another. The tool and its holder keep
    /// `clearance` (1 mm) from the setup's fixtures.
    Deburr {
        #[serde(default, skip_serializing_if = "DeburrEdges::is_picked")]
        edges: DeburrEdges,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        width: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tip_offset: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_angle: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        passes: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        exclude_holes: Option<HoleSizes>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        only: Option<DeburrOnly>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        clearance: Option<CamValue>,
    },
    /// Thread Milling: a thread mill round holes or bosses on the thread's
    /// own helix. The thread is the picked holes' own (a Hole or a Thread
    /// feature's); or `thread` of the thread table; or of the major
    /// `diameter` and the `pitch` typed, with `starts`. On the inside or outside of the picks
    /// (`side`; left out, as a picked wall is, else inside). Right-hand
    /// unless `left_hand`, left out as the hole's thread is. The depth
    /// (radius) left out is Turn Threading's for the thread's form and the
    /// cutter's tip radius, `tip_radius` in place of the tool's. `passes`
    /// left out: by the stock's material and the tool's diameter; each
    /// goes in by the same, with `constant_area` each cuts the same area.
    /// `spring_passes` more at the full depth. A through hole's thread
    /// goes on by `break_through` (a pitch when left out).
    /// `already_drilled`: the holes, or the room round the bosses, are
    /// there though no earlier operation of the setup cuts them.
    ThreadMill {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        side: Option<TurnSide>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thread: Option<StandardThread>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        diameter: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pitch: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        starts: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        left_hand: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        depth: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tip_radius: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        passes: Option<u32>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        constant_area: bool,
        #[serde(default, skip_serializing_if = "no_repeats")]
        spring_passes: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        break_through: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        holes: Option<HoleSelection>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        already_drilled: bool,
    },
    /// Texture (GitHub #2036): short strokes of a ball end mill or a V-bit
    /// that scoop down from Top and out again, in rows at `angle` (degrees
    /// from the work X; 0 when left out) over the picked areas, or over the
    /// stock with none; with `picked_curves` one along each picked curve
    /// instead. Each stroke's depth is drawn between Min and Max Cut Depth
    /// (0.5 and 1.5 mm when left out) and its length between Min and Max Cut
    /// Length (10 and 30 mm), from `seed`; how far it runs over the one
    /// before it between Max Overlap `max_overlap` (percent; 50) and
    /// `variation` percent (50) less of it. `boundary_offset` (0) keeps the
    /// edge of the cut inside the areas. With `follow_surface` the strokes
    /// go down from the bodies' surfaces and not from Top; with `skip_air`
    /// those are left out under which earlier operations left no material.
    /// Its Stepover is `stepover`, its greatest depth in one pass Step Down.
    Texture {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_depth: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_depth: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_length: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_length: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_overlap: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        variation: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        angle: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        boundary_offset: Option<CamValue>,
        #[serde(default = "first_seed")]
        seed: u32,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        picked_curves: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        follow_surface: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        skip_air: bool,
    },
    /// Trace: any mill along lines (sketch curves, edges, outlines, whole
    /// sketches and texts), open or closed, its center on them or with
    /// Sideways Compensation `sideways` beside them. The tip goes on each
    /// line's own height moved by the Axial Offset `axial_offset` (up when
    /// more than 0), a V-bit's as deep below it as cuts a line
    /// `line_width` wide there; else down to Bottom; with none of the
    /// three an Auto depth for a line on the top. Its Pass Extension is
    /// `tangential_extension`, its Order by Depth `order_by_depth`. An open
    /// line may slope down from Top at its start and up to it at its end,
    /// Fade In `fade_in` and Fade Out `fade_out` long.
    Trace {
        #[serde(default, skip_serializing_if = "sideways_off")]
        sideways: Sideways,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        axial_offset: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        line_width: Option<CamValue>,
        /// Every pass along an open line the way it is drawn; left out,
        /// back and forth.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        one_way: bool,
        /// Repeat Passes: how many times more each line is cut at its
        /// bottom (0 to 20).
        #[serde(default, skip_serializing_if = "no_repeats")]
        repeat: u32,
        /// The lines in the order picked, a text's as it reads; else the
        /// nearest next.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        preserve_order: bool,
        /// Fade In: how long an open line slopes down from Top at the start
        /// it is drawn from; none left out or 0.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fade_in: Option<CamValue>,
        /// Fade Out: how long it slopes up to Top at its end.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fade_out: Option<CamValue>,
        /// Fade Shape: both at one slope, or along an arc.
        #[serde(default, skip_serializing_if = "fades_linear")]
        fade_shape: FadeShape,
    },
    /// Round Finishing (mitcad#6017), a 3-axis operation: a spiral or
    /// passes along radii (`pattern`) over the bodies' surfaces round
    /// `center` (a `point` input; the middle of the boundary's box when
    /// left out), from the center out or with `outside_in` from the edge
    /// in, where the surface is at most `slope` steep (every slope when
    /// left out). Radii are the stepover apart `stepover_radius` from the
    /// center (a length, more than 0; at the boundary's farthest point
    /// when left out).
    RoundFinish {
        #[serde(default)]
        pattern: RoundPattern,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        center: Option<CamInput>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        outside_in: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stepover_radius: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slope: Option<CamValue>,
    },
    /// Slope Finishing, a 3-axis operation: loops evenly apart along the
    /// surface, or parallel passes at `angle` (degrees from the work X; 0
    /// when left out), as `shallow` says, on the ground up to `slope` steep
    /// (degrees from the horizontal; 30 when left out) and constant-height
    /// passes round what is steeper, both spaced by one `cusp` height (0.005
    /// mm when left out) unless the stepover or the step down is set, both
    /// running on over the border by `overlap` (three stepovers when left
    /// out), the latter not over the top of a wall.
    /// `areas` cuts one of the two only, `slope_from` and `slope_to` only
    /// the ground of these slopes; `exclude_flats` leaves out the level floors;
    /// `contact_only` ends the passes at a sharp edge with nothing to cut
    /// behind it;
    /// `order` says what goes first, `by_depth` takes all walls down one
    /// level at a time; `spiral_steep` (true when left out) and
    /// `spiral_shallow` go from pass to pass all the way round; `both_ways` cuts the walls' open passes to
    /// and fro; `no_engagement_feed` is the feed back over a pass just cut
    /// (the cutting feed when left out). What the roughing left does not
    /// matter to it: it cuts everywhere.
    /// It stays `avoid_clearance` (0 when left out) away from the faces to
    /// avoid ([`CamInput::Avoid`]).
    SlopeFinish {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        avoid_clearance: Option<CamValue>,
        #[serde(default, skip_serializing_if = "is_default")]
        shallow: ShallowPasses,
        #[serde(default, skip_serializing_if = "is_default")]
        areas: SlopeAreas,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slope_from: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slope_to: Option<CamValue>,
        #[serde(default, skip_serializing_if = "is_default")]
        order: SlopeOrder,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        by_depth: bool,
        #[serde(default = "yes", skip_serializing_if = "is_true")]
        spiral_steep: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        spiral_shallow: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        angle: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slope: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cusp: Option<CamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        overlap: Option<CamValue>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        exclude_flats: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        contact_only: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        both_ways: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        no_engagement_feed: Option<CamValue>,
    },
}

/// A Helical Bore's finishing pass (mitcad#6014): the stock the roughing
/// leaves on the wall for it (0.1 mm when left out, less in a hole hardly
/// wider than the tool) and its feed (the cutting feed when left out).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoreFinish {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stock: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feed: Option<CamValue>,
}

pub use engine::ops::{
    DeburrOnly, FadeShape, InlayHalf, InlayWallKind, RoundPattern, ShallowPasses, Sideways,
    SlopeAreas, SlopeOrder,
};

/// What the edges a Deburr picked are: the ones to break, or the ones to
/// leave.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeburrEdges {
    /// Only the picked ones; every sharp edge when none is picked.
    #[default]
    Picked,
    /// Every sharp edge but the picked ones.
    AllBut,
}

impl DeburrEdges {
    fn is_picked(&self) -> bool {
        *self == DeburrEdges::Picked
    }
}

/// Round holes from one diameter to another (0 to 10 mm when left out).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HoleSizes {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<CamValue>,
}

fn is_inlay_pocket(half: &InlayHalf) -> bool {
    *half == InlayHalf::Pocket
}

fn is_sloping(walls: &InlayWallKind) -> bool {
    *walls == InlayWallKind::Sloping
}

/// A Texture's Seed when none is given.
fn first_seed() -> u32 {
    engine::ops::texture::DEFAULT_SEED
}

fn sideways_off(s: &Sideways) -> bool {
    *s == Sideways::Off
}

fn fades_linear(s: &FadeShape) -> bool {
    *s == FadeShape::Linear
}

fn no_repeats(n: &u32) -> bool {
    *n == 0
}

/// A Round Finishing's center that is not a point (mitcad#6017).
#[doc(hidden)]
pub const ROUND_CENTER_POINT: &str =
    "The Center of a Round Finishing is a point: pick a vertex, a round edge or a sketch point.";

/// A thread of the thread table a Turn Threading was filled from: its
/// standard and designation (`M20x1.5`, `1/2-14 NPT`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StandardThread {
    pub standard: crate::features::thread_table::ThreadStandard,
    pub designation: String,
}

pub use engine::turning::TurnSide;

/// What a rest machining works from (mitcad#2821; docs/cam.md, "Rest
/// clean-up"). Not written for a bigger tool, so that older files read
/// and write as they were.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RestSource {
    /// The bigger tool `from_tool` cleared the areas wherever it could
    /// reach, leaving the stock to leave of the last operation before
    /// that cut with it.
    #[default]
    BiggerTool,
    /// The stock as every earlier operation of the setup that is not
    /// suppressed cut it, in their order.
    PreviousOperations,
    /// The stock as one earlier operation of the setup (its id) cut it.
    Operation {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        operation: Option<u32>,
    },
}

impl RestSource {
    pub fn is_bigger_tool(&self) -> bool {
        *self == RestSource::BiggerTool
    }
}

fn outside() -> Side {
    Side::Outside
}

/// A drilling's or a Helical Bore's Hole Selection (H1b): the holes of the
/// setup's bodies it adds to the picked ones, found again whenever the model
/// changes. Only holes open from the setup's side are added; partial ones
/// with `partial`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HoleSelection {
    pub mode: HoleSelectMode,
    /// Diameter Range: the smallest and largest diameter (a hole's
    /// smallest step).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<CamValue>,
    /// Only Same Hole Depth and Only Same Z Top Height: only holes as deep
    /// as, or with their top level with, a picked hole.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub same_depth: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub same_top: bool,
    /// Include Partial Holes (a wall that is not a whole turn).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub partial: bool,
}

/// How a [`HoleSelection`] finds holes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HoleSelectMode {
    /// Every hole with the diameter of a picked hole.
    SameDiameter,
    /// Every hole from `min` to `max`.
    DiameterRange,
    /// Every hole with the thread of a picked tapped hole (idea C6): all
    /// the M6 holes, whatever their drawn diameter.
    SameThread,
}

impl HoleSelection {
    /// Whether its mode has the diameters it needs, and no others.
    pub fn check(&self) -> Result<(), String> {
        match self.mode {
            HoleSelectMode::SameDiameter if self.min.is_some() || self.max.is_some() => Err(
                "Same Diameter takes the picked holes' diameter: leave the diameters out."
                    .to_owned(),
            ),
            HoleSelectMode::SameThread if self.min.is_some() || self.max.is_some() => Err(
                "Same Thread takes the picked holes' thread: leave the diameters out.".to_owned(),
            ),
            HoleSelectMode::DiameterRange if self.min.is_none() && self.max.is_none() => {
                Err("Diameter Range needs a smallest or a largest diameter.".to_owned())
            }
            _ => Ok(()),
        }
    }
}

/// A Contour's Width or Height of Cut (calculator): a share of the tool's
/// diameter in percent (`{"percent": 30}`) or a length
/// (`{"length": "3 mm"}`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CutSize {
    Percent(f64),
    Length(CamValue),
}

/// What a Turn Drill does on the axis. Left out, by its tool: a tap taps,
/// every other tool drills.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnDrillCycle {
    Drilling,
    /// In and out in step with the spindle, with a tap.
    Tapping,
}

/// How a Turn Drill comes back on its way down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnPeck {
    /// Down in one go.
    None,
    /// A little back after every peck, to break the chip.
    ChipBreak,
    /// Out of the hole after every peck, to clear the chips.
    FullRetract,
}

impl TurnPeck {
    /// Left out: a twist drill deeper than 3 times its diameter comes out
    /// after every peck; an indexable drill (a nearly flat point), a spot
    /// drill, a countersink and a reamer go down in one go.
    pub fn auto(tool: &CamTool, deep: f64) -> TurnPeck {
        match tool.shape {
            ToolKind::Drill { point_angle } if point_angle < FLAT_POINT => {
                if deep > 3.0 * tool.diameter + 1e-9 {
                    TurnPeck::FullRetract
                } else {
                    TurnPeck::None
                }
            }
            _ => TurnPeck::None,
        }
    }
}

/// A drill with a point this flat (degrees) is an indexable one.
const FLAT_POINT: f64 = 170.0;

/// A drilling operation's Cycle Type (H2a).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DrillCycleType {
    /// By the tool and the hole: a spot drill spots; else by depth over
    /// diameter, to 1 in one go, to 4 chip breaking, deeper full retract.
    Auto,
    /// Drilling: in one go (G81).
    Drill,
    /// Spot Drilling: in one go, with the dwell when one is given (G81 /
    /// G82).
    Spot,
    /// Counterboring: in one go with a dwell at the bottom (G82).
    Dwell,
    /// Deep Drilling, full retract after each peck (G83).
    Peck,
    /// Chip Breaking, partial retract (G73).
    ChipBreak,
    /// Tapping with a tap (H2b): in and out at the spindle speed times the
    /// pitch, the hand the tap's (G84 / G74; rigid on LinuxCNC G33.1).
    Tapping,
    /// Reaming (H2c): in and out at the feed (G85).
    Reaming,
    /// Boring (H2c): in, the dwell, out at the feed (G89; G85 without a
    /// dwell).
    Boring,
    /// Stop Boring (H2c): in, the dwell, out fast with the spindle turning
    /// on (its moves, never G86).
    StopBoring,
}

impl DrillCycleType {
    /// Auto's choice for a tool (a spot drill when `spot`) and a hole
    /// `depth` deep of `diameter`.
    pub fn auto(spot: bool, depth: f64, diameter: f64) -> DrillCycleType {
        if spot {
            return DrillCycleType::Spot;
        }
        let ratio = if diameter > 0.0 {
            depth / diameter
        } else {
            0.0
        };
        if ratio <= 1.0 + 1e-9 {
            DrillCycleType::Drill
        } else if ratio <= 4.0 + 1e-9 {
            DrillCycleType::ChipBreak
        } else {
            DrillCycleType::Peck
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            DrillCycleType::Auto => "auto",
            DrillCycleType::Drill => "drill",
            DrillCycleType::Spot => "spot",
            DrillCycleType::Dwell => "dwell",
            DrillCycleType::Peck => "peck",
            DrillCycleType::ChipBreak => "chip_break",
            DrillCycleType::Tapping => "tapping",
            DrillCycleType::Reaming => "reaming",
            DrillCycleType::Boring => "boring",
            DrillCycleType::StopBoring => "stop_boring",
        }
    }

    /// Auto's choice for `tool` and a hole `depth` deep (H2b: a tap taps).
    pub fn auto_for(tool: &ToolKind, depth: f64, diameter: f64) -> DrillCycleType {
        match tool {
            ToolKind::Tap { .. } => return DrillCycleType::Tapping,
            // H2c.
            ToolKind::Reamer => return DrillCycleType::Reaming,
            ToolKind::BoringHead { .. } => return DrillCycleType::Boring,
            _ => {}
        }
        DrillCycleType::auto(matches!(tool, ToolKind::SpotDrill { .. }), depth, diameter)
    }
}

fn allowed() -> bool {
    true
}

impl OperationKind {
    /// Whether the kind computes slowly enough that Finish leaves it to
    /// compute later by default (idea C3): Adaptive, Rest and the 3D
    /// operations.
    pub fn heavy(&self) -> bool {
        matches!(
            self,
            OperationKind::Adaptive { .. }
                | OperationKind::Rest { .. }
                | OperationKind::Roughing3d { .. }
                | OperationKind::RasterFinish { .. }
                | OperationKind::WaterlineFinish { .. }
                | OperationKind::HorizontalFinish
                | OperationKind::RoundFinish { .. }
                | OperationKind::SlopeFinish { .. }
        )
    }
}

impl OperationKind {
    /// The settings of an operation that clears adaptively: Adaptive
    /// Clearing's, or a 3D Roughing's with Adaptive on.
    pub fn adaptive_settings(&self) -> Option<AdaptiveSettings> {
        match self {
            OperationKind::Adaptive {
                max_engagement,
                optimal_load,
                transition_type,
                min_cutting_radius,
                no_engagement_feed,
                lift_height,
                both_ways,
                min_ramp_diameter,
                max_ramp_stepdown,
                ramp_clearance,
                rest: _,
            } => Some(AdaptiveSettings {
                max_engagement: max_engagement.clone(),
                optimal_load: optimal_load.clone(),
                transition_type: *transition_type,
                min_cutting_radius: min_cutting_radius.clone(),
                no_engagement_feed: no_engagement_feed.clone(),
                lift_height: lift_height.clone(),
                both_ways: *both_ways,
                min_ramp_diameter: min_ramp_diameter.clone(),
                max_ramp_stepdown: max_ramp_stepdown.clone(),
                ramp_clearance: ramp_clearance.clone(),
            }),
            OperationKind::Roughing3d {
                adaptive: true,
                settings,
                ..
            } => Some(AdaptiveSettings::clone(settings)),
            _ => None,
        }
    }

    /// What the operation cuts the rest of: Rest Machining's source, or
    /// an adaptive clearing's, 2D or 3D, when it is ticked there; the earlier
    /// operations' for a Texture that skips the strokes in air; none for the
    /// others.
    pub fn rest_source(&self) -> Option<RestSource> {
        match self {
            OperationKind::Rest { source, .. } => Some(*source),
            OperationKind::Adaptive { rest, .. }
            | OperationKind::Roughing3d {
                adaptive: true,
                rest,
                ..
            } => *rest,
            OperationKind::Texture { skip_air: true, .. } => Some(RestSource::PreviousOperations),
            _ => None,
        }
    }

    /// The chosen operation it follows (its id): a rest machining's, or
    /// the V-Carve a V-Carve Clearance clears for. For giving a copy the id
    /// of that operation's copy ([`copied::NewIds::follow`]).
    pub fn followed_operation_mut(&mut self) -> Option<&mut Option<u32>> {
        let source = match self {
            OperationKind::VCarveClearance { v_carve } => return Some(v_carve),
            OperationKind::Rest { source, .. } => source,
            OperationKind::Adaptive {
                rest: Some(source), ..
            }
            | OperationKind::Roughing3d {
                rest: Some(source), ..
            } => source,
            _ => return None,
        };
        match source {
            RestSource::Operation { operation } => Some(operation),
            _ => None,
        }
    }

    /// Whether it works from the stock its setup's earlier operations
    /// left: a rest machining that follows them.
    pub fn follows_stock(&self) -> bool {
        self.rest_source().is_some_and(|s| !s.is_bigger_tool())
    }

    /// The kind's id as the operation's JSON names it.
    pub fn id(&self) -> &'static str {
        match self {
            OperationKind::Facing { .. } => "facing",
            OperationKind::Contour { .. } => "contour",
            OperationKind::Pocket => "pocket",
            OperationKind::Chamfer2d { .. } => "chamfer_2d",
            OperationKind::Drill { .. } => "drill",
            OperationKind::Adaptive { .. } => "adaptive",
            OperationKind::Rest { .. } => "rest",
            OperationKind::Roughing3d { .. } => "roughing_3d",
            OperationKind::RasterFinish { .. } => "raster_finish",
            OperationKind::WaterlineFinish { .. } => "waterline_finish",
            OperationKind::HorizontalFinish => "horizontal_finish",
            OperationKind::TurnFace => "turn_face",
            OperationKind::TurnRough { .. } => "turn_rough",
            OperationKind::TurnFinish { .. } => "turn_finish",
            OperationKind::TurnGroove { .. } => "turn_groove",
            OperationKind::TurnPartOff { .. } => "turn_part_off",
            OperationKind::TurnDrill { .. } => "turn_drill",
            OperationKind::TurnThread { .. } => "turn_thread",
            OperationKind::RouterEdge { .. } => "router_edge",
            OperationKind::VCarve { .. } => "v_carve",
            OperationKind::VCarveClearance { .. } => "v_carve_clearance",
            OperationKind::Inlay { .. } => "inlay",
            OperationKind::HelicalBore { .. } => "helical_bore",
            OperationKind::RoundFinish { .. } => "round_finish",
            OperationKind::SlopeFinish { .. } => "slope_finish",
            OperationKind::Trace { .. } => "trace",
            OperationKind::Texture { .. } => "texture",
            OperationKind::Deburr { .. } => "deburr",
            OperationKind::ThreadMill { .. } => "thread_mill",
        }
    }

    /// Whether it is a turning operation (a lathe's).
    pub fn is_turning(&self) -> bool {
        matches!(
            self,
            OperationKind::TurnFace
                | OperationKind::TurnRough { .. }
                | OperationKind::TurnFinish { .. }
                | OperationKind::TurnGroove { .. }
                | OperationKind::TurnPartOff { .. }
                | OperationKind::TurnDrill { .. }
                | OperationKind::TurnThread { .. }
        )
    }

    /// Whether its Hole Selection takes the holes by their thread.
    pub fn selects_by_thread(&self) -> bool {
        self.hole_selection()
            .is_some_and(|rule| rule.mode == HoleSelectMode::SameThread)
    }

    /// A Turn Threading's `tip_corrected` as it is set or edited
    /// (mitcad#3641), `before` the kind it replaces (none for a new
    /// operation): left out, a new thread takes up the partial-profile
    /// correction without a standard and an edited one keeps what it had,
    /// so that an operation saved before keeps its program through an
    /// edit of its other values; an Insert Tip Radius given takes it up,
    /// and keeps it once cleared. Loading a file does not come here: an
    /// operation saved before reads as it was.
    pub fn settle_tip_correction(&mut self, before: Option<&OperationKind>) {
        let OperationKind::TurnThread {
            tip_radius,
            tip_corrected,
            ..
        } = self
        else {
            return;
        };
        if tip_corrected.is_none() {
            *tip_corrected = match before {
                Some(OperationKind::TurnThread {
                    tip_corrected: had, ..
                }) => *had,
                _ => Some(true),
            };
        }
        if tip_radius.is_some() {
            *tip_corrected = Some(true);
        }
    }

    /// A Turn Drill's cycle left out as it is set or edited, with `tool`:
    /// a tap's is Tapping, so that the operation is named for it.
    pub fn settle_turn_cycle(&mut self, tool: Option<&CamTool>) {
        if let OperationKind::TurnDrill { cycle, .. } = self
            && cycle.is_none()
            && tool.is_some_and(|t| matches!(t.shape, ToolKind::Tap { .. }))
        {
            *cycle = Some(TurnDrillCycle::Tapping);
        }
    }

    /// Whether it machines the bodies' surfaces (3-axis), from their
    /// meshes.
    pub fn machines_surfaces(&self) -> bool {
        matches!(
            self,
            OperationKind::Roughing3d { .. }
                | OperationKind::RasterFinish { .. }
                | OperationKind::WaterlineFinish { .. }
                | OperationKind::HorizontalFinish
                | OperationKind::RoundFinish { .. }
                | OperationKind::SlopeFinish { .. }
        )
    }

    /// Whether a live tool on a lathe cuts it (mitcad#2067): facing,
    /// contours, pockets, adaptive clearing and drilling.
    ///
    /// (Not a 2D Chamfer: its cone is checked against the part's sections
    /// on a mill's work plane.)
    pub fn cuts_live(&self) -> bool {
        matches!(
            self,
            OperationKind::Facing { .. }
                | OperationKind::Contour { .. }
                | OperationKind::Pocket
                | OperationKind::Adaptive { .. }
                | OperationKind::Drill { .. }
        )
    }

    /// The side a Contour or a 2D Chamfer cuts its outlines on (the
    /// operations whose outlines are flipped one by one, mitcad#3018).
    pub fn contour_side(&self) -> Option<Side> {
        match self {
            OperationKind::Contour { side, .. } | OperationKind::Chamfer2d { side, .. } => {
                Some(*side)
            }
            _ => None,
        }
    }

    /// The default name, before its number: `Pocket 2`.
    pub fn words(&self) -> &'static str {
        match self {
            OperationKind::Facing { .. } => "Facing",
            OperationKind::Contour { .. } => "Contour",
            OperationKind::Pocket => "Pocket",
            OperationKind::Chamfer2d { .. } => "2D Chamfer",
            OperationKind::Drill { .. } => "Drill",
            OperationKind::Adaptive { .. } => "Adaptive",
            OperationKind::Rest { .. } => "Rest",
            // (An older design's Adaptive tick has none of these.)
            OperationKind::Roughing3d {
                adaptive: true,
                settings,
                fine_steps,
                deep_first,
                rest,
                ..
            } if *fine_steps
                || *deep_first
                || rest.is_some()
                || **settings != AdaptiveSettings::default() =>
            {
                "3D Adaptive Clearing"
            }
            OperationKind::Roughing3d { .. } => "3D Roughing",
            OperationKind::RasterFinish { .. } => "Raster Finishing",
            OperationKind::WaterlineFinish { .. } => "Waterline Finishing",
            OperationKind::HorizontalFinish => "Horizontal Finishing",
            OperationKind::TurnFace => "Turn Facing",
            OperationKind::TurnRough { .. } => "Turn Roughing",
            OperationKind::TurnFinish { .. } => "Turn Finishing",
            OperationKind::TurnGroove { .. } => "Grooving",
            OperationKind::TurnPartOff { .. } => "Parting Off",
            OperationKind::TurnDrill {
                cycle: Some(TurnDrillCycle::Tapping),
                ..
            } => "Tapping",
            OperationKind::TurnDrill { .. } => "Turn Drill",
            OperationKind::TurnThread { .. } => "Threading",
            OperationKind::RouterEdge { .. } => "Router Edge",
            OperationKind::VCarve { .. } => "V-Carve",
            OperationKind::VCarveClearance { .. } => "V-Carve Clearance",
            OperationKind::Inlay { .. } => "Inlay",
            OperationKind::HelicalBore { .. } => "Helical Bore",
            OperationKind::RoundFinish { .. } => "Round Finishing",
            OperationKind::SlopeFinish { .. } => "Slope Finishing",
            OperationKind::Trace { .. } => "Trace",
            OperationKind::Texture { .. } => "Texture",
            OperationKind::Deburr { .. } => "Deburr",
            OperationKind::ThreadMill { .. } => "Thread Milling",
        }
    }

    /// Its Hole Selection (H1b): a Drill's, a Helical Bore's or a Thread
    /// Milling's.
    pub fn hole_selection(&self) -> Option<&HoleSelection> {
        match self {
            OperationKind::Drill { holes, .. }
            | OperationKind::HelicalBore { holes, .. }
            | OperationKind::ThreadMill { holes, .. } => holes.as_ref(),
            _ => None,
        }
    }
}

/// A geometric input of an operation, by the references the rest of the
/// model uses, each with the occurrence it was picked in (`occurrence`,
/// `"O1/O4"`: the occurrences from the design's root down to the
/// component of the body or sketch, as joints and sections keep theirs).
/// The outline is computed where that occurrence places it, so that the
/// same face picked in each placement of a component placed twice gives
/// two outlines. Left out (empty) for the root's own geometry, or for a
/// component placed once (its only placement is taken).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CamInput {
    /// The stock's outline at its top.
    Stock,
    /// A planar face level with the work plane: its loops (a pocket's
    /// floor and walls, a contour's outline) at its height. In a 3-axis
    /// operation's boundary any face: one that is not planar and level
    /// gives the area it covers seen down the tool axis (mitcad#5415).
    Face {
        body: BodyUid,
        face: FaceName,
        #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
        occurrence: OccurrencePath,
    },
    /// A face Slope Finishing keeps away from, by its Avoid Clearance.
    Avoid {
        body: BodyUid,
        face: FaceName,
        #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
        occurrence: OccurrencePath,
    },
    /// A sketch's profile region: its loops at the sketch plane.
    Region {
        sketch: FeatureUid,
        region: RegionKey,
        #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
        occurrence: OccurrencePath,
    },
    /// Edges of a body, chained into outlines.
    Edges {
        body: BodyUid,
        edges: Vec<EdgeName>,
        #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
        occurrence: OccurrencePath,
    },
    /// Curves of a sketch (`c3`), chained into outlines.
    Curves {
        sketch: FeatureUid,
        curves: Vec<String>,
        #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
        occurrence: OccurrencePath,
    },
    /// A point: a hole's centre for drilling (a point reference, or a
    /// cylindrical face's axis).
    Point {
        at: GeomRef,
        #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
        occurrence: OccurrencePath,
        /// Of a fixed point that was a part's sketch or construction point
        /// until the part's component was taken in (mitcad#6681): the
        /// part's bodies, whose copies on a nest's sheet it goes with, as
        /// the point itself no longer tells its component.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        copies_of: Vec<BodyUid>,
    },
    /// A body whose surfaces a 3-axis operation machines (phase 3).
    Body {
        body: BodyUid,
        #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
        occurrence: OccurrencePath,
    },
    /// Every closed area of a sketch in one pick (mitcad#5836): its
    /// outline set, the regions at an even nesting depth (holes and
    /// islands even-odd), as the sketch is at each evaluation, so that an
    /// edit of its curves or texts carries over.
    Sketch {
        sketch: FeatureUid,
        #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
        occurrence: OccurrencePath,
    },
    /// A text typed in a V-Carve (mitcad#5836), kept with the operation:
    /// laid out as a sketch text is, anchored `at` a point, a straight or
    /// round edge or sketch curve (along it), or a planar face (at its
    /// middle), level with the work plane. Edit as Sketch
    /// (`cam_operation_text_to_sketch`) makes it a sketch of its own.
    Text {
        text: Box<CamText>,
        at: GeomRef,
        #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
        occurrence: OccurrencePath,
        /// As a point's.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        copies_of: Vec<BodyUid>,
    },
}

/// The words and look of a V-Carve's typed text (mitcad#5836), as a
/// sketch text has them: `height` its em (mm), `angle` its turn from the
/// work X (degrees; a text along an edge follows the edge), `align` and
/// `valign` about its anchor or along the edge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CamText {
    pub words: String,
    /// The font family; empty for the bundled default font.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub font: String,
    pub height: CamValue,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<CamValue>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub align: crate::sketch::TextAlign,
    #[serde(default, skip_serializing_if = "is_default")]
    pub valign: crate::sketch::TextVAlign,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
    /// The font file its font comes from instead of an installed one
    /// (mitcad#6177), as a sketch text's (`SketchText::font_file`): `font`
    /// is the file's family and the letters are stored in `glyphs`, so the
    /// design carves the same without the file. A command gives the file
    /// by its path ([`CamOperationInput::inputs`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_file: Option<crate::sketch::FontFile>,
    /// The outlines of its letters in `font_file`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glyphs: Option<crate::sketch::StoredGlyphs>,
}

impl CamText {
    /// Whether the letters stored with it are those of its words, font and
    /// style as they are now.
    pub fn letters_stored(&self) -> bool {
        self.glyphs.as_ref().is_some_and(|g| {
            g.text == self.words
                && g.font == self.font
                && g.bold == self.bold
                && g.italic == self.italic
                && g.glyphs.len() == self.words.chars().count()
        })
    }

    /// Takes over the letters `saved` has stored, when it is the same words
    /// and style in the same font file (mitcad#6177): the file is not read
    /// again, so that a height or a place changes also where the file is
    /// not, and the letters stay the design's own.
    fn keep_letters_of(&mut self, saved: &CamText) {
        let same_file = match (&self.font_file, &saved.font_file) {
            (Some(a), Some(b)) => a.path == b.path,
            _ => false,
        };
        if same_file
            && self.glyphs.is_none()
            && saved.letters_stored()
            && self.words == saved.words
            && self.bold == saved.bold
            && self.italic == saved.italic
        {
            self.font.clone_from(&saved.font);
            self.font_file.clone_from(&saved.font_file);
            self.glyphs.clone_from(&saved.glyphs);
        }
    }
}

/// An operation's typed texts.
#[doc(hidden)]
pub fn typed_texts(inputs: &mut [CamInput]) -> impl Iterator<Item = &mut CamText> {
    inputs.iter_mut().filter_map(|input| match input {
        CamInput::Text { text, .. } => Some(&mut **text),
        _ => None,
    })
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

impl CamInput {
    /// The body or sketch it reads.
    pub fn source(&self) -> (Option<BodyUid>, Option<FeatureUid>) {
        match self {
            CamInput::Stock | CamInput::Point { .. } => (None, None),
            CamInput::Face { body, .. }
            | CamInput::Avoid { body, .. }
            | CamInput::Edges { body, .. }
            | CamInput::Body { body, .. } => (Some(*body), None),
            CamInput::Region { sketch, .. }
            | CamInput::Curves { sketch, .. }
            | CamInput::Sketch { sketch, .. } => (None, Some(*sketch)),
            // A typed text reads what it is anchored at.
            CamInput::Text { at, .. } => match at {
                GeomRef::Face { body, .. }
                | GeomRef::Edge { body, .. }
                | GeomRef::Vertex { body, .. } => (Some(*body), None),
                GeomRef::SketchCurves { sketch, .. } | GeomRef::SketchPoint { sketch, .. } => {
                    (None, Some(*sketch))
                }
                _ => (None, None),
            },
        }
    }

    /// The occurrence it was picked in; none for the stock.
    pub fn occurrence(&self) -> Option<&OccurrencePath> {
        match self {
            CamInput::Stock => None,
            CamInput::Face { occurrence, .. }
            | CamInput::Avoid { occurrence, .. }
            | CamInput::Region { occurrence, .. }
            | CamInput::Edges { occurrence, .. }
            | CamInput::Curves { occurrence, .. }
            | CamInput::Point { occurrence, .. }
            | CamInput::Body { occurrence, .. }
            | CamInput::Sketch { occurrence, .. }
            | CamInput::Text { occurrence, .. } => Some(occurrence),
        }
    }

    /// The bodies whose copies on a nest's sheet a fixed point goes with
    /// (mitcad#6681); empty for what its own reference tells.
    pub fn copies_of(&self) -> &[BodyUid] {
        match self {
            CamInput::Point { copies_of, .. } | CamInput::Text { copies_of, .. } => copies_of,
            _ => &[],
        }
    }

    /// Takes over the bodies a point of `saved` goes with, when it is the
    /// same point given without them, as a panel gives its picks.
    fn keep_copies_of(&mut self, saved: &[CamInput]) {
        let (CamInput::Point {
            at,
            occurrence,
            copies_of,
        }
        | CamInput::Text {
            at,
            occurrence,
            copies_of,
            ..
        }) = self
        else {
            return;
        };
        if !copies_of.is_empty() {
            return;
        }
        let same = saved.iter().find(|input| match input {
            CamInput::Point {
                at: known,
                occurrence: path,
                ..
            }
            | CamInput::Text {
                at: known,
                occurrence: path,
                ..
            } => known == at && path == occurrence,
            _ => false,
        });
        if let Some(same) = same {
            *copies_of = same.copies_of().to_vec();
        }
    }
}

/// Extension Method for an open pocket (Stock Contours): its
/// open side's ends run out past the stock along the walls' ends
/// (`tangent`), straight to the nearest side of the stock
/// (`closest_boundary`), or square to the open side (`parallel`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtensionMethod {
    #[default]
    Tangent,
    ClosestBoundary,
    Parallel,
}

/// Transition Type for adaptive clearing: from cut to cut where
/// the tool stays down in a straight line (`straight_line`, what older
/// designs cut) or in arcs tangent to both cuts (`smooth`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionType {
    #[default]
    StraightLine,
    Smooth,
}

/// An operation of a setup.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CamOperation {
    /// Unique among the design's setups and operations.
    pub id: u32,
    pub name: String,
    pub kind: OperationKind,
    /// The tool's number in the setup's machine's library.
    pub tool: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<CamInput>,
    #[serde(default)]
    pub depths: DepthsInput,
    /// Resolve an empty Bottom from the selection on a mill. Saved operations
    /// without the flag keep their original stock-bottom depth.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto_bottom_from_selection: bool,
    #[serde(default)]
    pub heights: HeightsInput,
    #[serde(default)]
    pub cutting: CuttingInput,
    /// The distance between rows or loops; the operation's default share
    /// of the diameter when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stepover: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stock_to_leave: Option<CamValue>,
    /// Axial (floor) Stock to Leave: a Contour, Pocket,
    /// Adaptive or Rest stops this far above its bottom, a Horizontal
    /// Finishing this far above each floor; 0 when left out. A 3D
    /// Roughing leaves it on the floors; left out, its `stock_to_leave`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axial_stock_to_leave: Option<CamValue>,
    #[serde(default)]
    pub direction: Direction,
    #[serde(default)]
    pub spindle: SpindleDirection,
    #[serde(default)]
    pub coolant: Coolant,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<Entry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tabs: Option<Tabs>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead: Option<Lead>,
    /// A Contour's or 2D Chamfer's Lead-Out when not the same as its
    /// lead in (LK5a); none: Same as Lead-In.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead_out: Option<Lead>,
    /// A Contour's or 2D Chamfer's Entry Positions (LK5a): picked points
    /// (`point` inputs), each where the cut of the closed outline nearest
    /// it starts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entry_positions: Vec<CamInput>,
    /// Adaptive Clearing's Predrill Positions: picked points (`point`
    /// inputs) where a hole is drilled for the tool, trusted; a closed area
    /// with one is gone down into there, straight, with no helix.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub predrill_positions: Vec<CamInput>,
    /// A Contour's run on past each end of an open outline cut beside it
    /// (the tangential extension), straight along it; none: 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tangential_extension: Option<CamValue>,
    /// The user's notes on the operation (B4): shown in its dialog and
    /// written into the program as comment lines after its name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    /// Generate in Background (idea C3): Finish leaves
    /// the operation to compute later instead of computing it at once;
    /// none: its kind's default (on for Adaptive, Rest and the 3D
    /// operations, off for the others, [`OperationKind::heavy`]). No part
    /// of the toolpath: left out of the fingerprint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<bool>,
    /// A Contour's Multiple Finishing Passes; none: one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finishing_passes: Option<FinishingPasses>,
    /// A Contour's Finish Feedrate: the final pass's feed
    /// at the wall; none: the cutting feed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish_feedrate: Option<CamValue>,
    /// A Contour's or a Pocket's Slot Feedrate (mitcad#8014): the feed where
    /// the whole width of the cutter is in material; none: the cutting feed
    /// everywhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_feedrate: Option<CamValue>,
    /// Its Feed Reduction; none: Slots only. Kept only with a slot feedrate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feed_reduction: Option<FeedReduction>,
    /// A Contour's Repeat Finishing Pass: the final pass
    /// round a closed outline twice (a spring pass).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub repeat_finishing_pass: bool,
    /// A Contour's Finishing Overlap: how far the final
    /// pass runs on past its start round a closed outline; none: 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finishing_overlap: Option<CamValue>,
    /// A Contour's ramp down the contour (mitcad#3017).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contour_ramp: Option<ContourRamp>,
    /// A Contour's Finishing Stepdowns; none: every depth
    /// at the step down.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finishing_stepdowns: Option<FinishingStepdowns>,
    /// A Contour's Finish Only at Final Depth: the last
    /// finishing pass once, at the bottom.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub finish_only_at_final_depth: bool,
    /// A Contour's Order by Depth: every pass at one depth
    /// before the next depth.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub order_by_depth: bool,
    /// A Pocket's Order by Step: the roughing at every
    /// depth, then each finishing pass down through every depth.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub order_by_step: bool,
    /// A Pocket's Stock Contours: the picked areas' outer
    /// outlines open, the ground round their islands cleared out to the
    /// setup's stock from outside it in.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stock_contours: bool,
    /// Stock Contours' Extension Method: how an open
    /// pocket's open side runs out past the stock; Tangent when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extension_method: Option<ExtensionMethod>,
    /// Stock Contours' Stock Offset: how much farther
    /// outside the stock the tool comes down and the outermost cuts
    /// start; 0 when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stock_offset: Option<CamValue>,
    /// A 3D operation's Tool Containment: the tool inside its Boundary,
    /// its center on it (left out) or outside it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_containment: Option<Containment>,
    /// A 3D operation's Additional Offset of its Boundary: outward, but
    /// inward with the tool inside it; 0 when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boundary_offset: Option<CamValue>,
    /// A Contour's outlines cut on the other side of their line from its
    /// Side (mitcad#3018), by number from 1 in the order
    /// `cam_contour_outlines` gives them; ascending, each once. Not used on
    /// the line.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flipped_outlines: Vec<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub suppressed: bool,
    /// Its toolpath drawn in the view: the Browser's eye (S4b), kept in
    /// the design (written only when off). Display state: it changes no
    /// fingerprint, and a hidden operation still posts and simulates
    /// (Suppress leaves one out).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub visible: bool,
    /// The fingerprint of the inputs its toolpath was last generated from
    /// (32 hex digits); none before the first generate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated: Option<String>,
    /// A Hole Selection by Same Thread made or generated since CAM reads the
    /// design's threads (mitcad#7221): one without it tells what it finds
    /// now that it did not then. No part of the toolpath.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub threads_told: bool,
    /// A turning operation's speeds, feeds and depths (mitcad#1869).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turning: Option<TurningInput>,
    /// Where a milling operation in a lathe setup cuts with its live tool
    /// (mitcad#2067): on the face when left out. On the diameter its top,
    /// bottom, clearance and retract are diameters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live: Option<LivePlace>,
    /// On a plane (mitcad#2319): the C axis's angle and the tool's tilt
    /// (degrees), each from the inputs when left out (a planar face's
    /// normal, a hole's axis).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<LivePlaneAngles>,
    /// An operation on the sub-spindle, after the setup's hand-over: a
    /// turning one turns the part's back (mitcad#2319), a live tool's cuts
    /// it with the sub-spindle's C axis holding it (mitcad#2375), each in
    /// the sub-spindle's work coordinates.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sub_spindle: bool,
}

/// The angles of a live tool's plane (mitcad#2319): `c` the C axis's
/// (from the work X towards the work Y), `b` the tool's tilt from the
/// spindle axis (0 the face, 90 a flat across it).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LivePlaneAngles {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub c: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub b: Option<CamValue>,
}

/// A turning operation's values (mitcad#1869), each the operation's
/// default when left out: the spindle at a constant surface speed
/// (m/min) under a limit (rpm), or at a constant speed (the cutting
/// values' rpm) when `constant_rpm`, as threading always is; the feed per
/// revolution; the depth of cut (radius) of roughing, the peck of grooving
/// and parting; the stock to leave along Z (the operation's stock to leave,
/// a radius, when left out).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TurningInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface_speed: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_rpm: Option<CamValue>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub constant_rpm: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feed_per_rev: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth_of_cut: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peck: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stock_to_leave_z: Option<CamValue>,
    /// Turn Roughing and Turn Finishing within limits along the work Z
    /// (mitcad#2629): from (towards the face) and to (towards the chuck);
    /// the face and the part's end when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_from: Option<CamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_to: Option<CamValue>,
    /// A diameter (GitHub mitcad/Mitcad#834): Turn Roughing and Turn
    /// Finishing do not cut past it into the part (outside not below it,
    /// in a bore not above it) and run along it where the part goes past
    /// it; Turn Facing stops at it, short of the centre. No limit when
    /// left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_x: Option<CamValue>,
    /// A points profile of the setup (its id, mitcad#2766) the roughing
    /// or finishing follows in place of the model's section; none: the
    /// model's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<u32>,
}

impl CamValue {
    /// Whether it is an expression that names a parameter.
    pub fn uses_parameter(&self, name: &str) -> bool {
        match self {
            CamValue::Number(_) => false,
            CamValue::Expression(text) => {
                crate::expr::Expr::parse(text).is_ok_and(|expr| expr.references().contains(&name))
            }
        }
    }

    /// The names of the parameters its expression uses; none for a number,
    /// and for a text that does not parse.
    pub fn parameter_names(&self) -> Vec<String> {
        let CamValue::Expression(text) = self else {
            return Vec::new();
        };
        crate::expr::Expr::parse(text).map_or_else(
            |_| Vec::new(),
            |expr| expr.references().into_iter().map(str::to_owned).collect(),
        )
    }

    /// Rewrites an expression's references to a renamed parameter
    /// (mitcad#1830); a number, and a text that does not parse, stay.
    pub fn rename_parameter(&mut self, old: &str, new: &str) {
        if let CamValue::Expression(text) = self
            && let Ok(expr) = crate::expr::Expr::parse(text)
            && expr.references().contains(&old)
        {
            *text = crate::expr::replace_references(text, &expr, old, new);
        }
    }
}

impl CamSetup {
    pub fn operation(&self, id: u32) -> Option<&CamOperation> {
        self.operations.iter().find(|o| o.id == id)
    }
}

fn cam_version() -> u32 {
    CAM_VERSION
}

fn one_u32() -> u32 {
    1
}

/// The design's CAM: its machines and setups (the file's `cam` section).
/// Read tolerantly: fields a newer MitCad adds inside it are ignored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CamState {
    #[serde(default = "cam_version")]
    pub version: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub machines: Vec<CamMachine>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub setups: Vec<CamSetup>,
    /// The id the next setup or operation takes.
    #[serde(default = "one_u32")]
    pub next_id: u32,
    /// The posts of the user's own the design keeps (mitcad#2838), as
    /// their files hold them: a machine's controller `my:<id>` names one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub posts: Vec<DesignPost>,
    /// The holders of the user's own the design's tools name (TL6b), as
    /// their files hold them, so that the design simulates the same
    /// elsewhere.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holders: Vec<DesignHolder>,
    /// The program Post Process last wrote to a file for each setup, to
    /// compare a repeat post with (mitcad#2838); kept apart from the
    /// setups, so that it is no part of their fingerprints or of
    /// `cam_setups`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub posted: Vec<PostBaseline>,
    /// Parts nested on stock sheets (mitcad#3362), each sheet machined by
    /// a setup of its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nests: Vec<CamNest>,
}

impl Default for CamState {
    fn default() -> Self {
        CamState {
            version: CAM_VERSION,
            machines: Vec::new(),
            setups: Vec::new(),
            next_id: 1,
            posts: Vec::new(),
            holders: Vec::new(),
            posted: Vec::new(),
            nests: Vec::new(),
        }
    }
}

impl CamState {
    /// Nothing to save: the file leaves the section out.
    pub fn is_empty(&self) -> bool {
        self.machines.is_empty()
            && self.setups.is_empty()
            && self.posts.is_empty()
            && self.nests.is_empty()
    }

    /// A nest by its id (mitcad#3362).
    pub fn nest(&self, id: u32) -> Option<&CamNest> {
        self.nests.iter().find(|n| n.id == id)
    }

    /// A post of the user's own the design keeps, by its id.
    pub fn post(&self, id: &str) -> Option<&DesignPost> {
        self.posts.iter().find(|p| p.id == id)
    }

    pub fn machine(&self, id: &str) -> Option<&CamMachine> {
        self.machines.iter().find(|m| m.id == id)
    }

    /// Whether a setup turns its bodies: it is on a lathe.
    pub fn is_turned(&self, setup: &CamSetup) -> bool {
        setup.lathe.is_some()
            || setup
                .machine
                .as_deref()
                .and_then(|id| self.machine(id))
                .is_some_and(|m| m.machine.lathe.is_some())
    }

    /// The setup and the index of an operation.
    pub fn find_operation(&self, id: u32) -> Option<(usize, usize)> {
        self.setups.iter().enumerate().find_map(|(s, setup)| {
            setup
                .operations
                .iter()
                .position(|o| o.id == id)
                .map(|o| (s, o))
        })
    }

    /// The largest id used.
    fn largest_id(&self) -> u32 {
        self.setups
            .iter()
            .flat_map(|s| std::iter::once(s.id).chain(s.operations.iter().map(|o| o.id)))
            .max()
            .unwrap_or(0)
    }

    /// Takes the next id.
    pub fn take_id(&mut self) -> u32 {
        let id = self.next_id.max(self.largest_id() + 1);
        self.next_id = id + 1;
        id
    }

    /// Rewrites every setup's and operation's expressions that name a
    /// renamed parameter (mitcad#1830), the spacings, quantities and angles
    /// of toolpath patterns too (mitcad#6686), as the bindings follow a
    /// rename.
    pub fn rename_parameter(&mut self, old: &str, new: &str) {
        for setup in &mut self.setups {
            for (value, _) in setup.values_mut() {
                value.rename_parameter(old, new);
            }
            for op in &mut setup.operations {
                for (value, _) in op.values_mut() {
                    value.rename_parameter(old, new);
                }
            }
        }
        // The nests' lengths (mitcad#7222).
        for (value, _) in self.nests.iter_mut().flat_map(CamNest::values_mut) {
            value.rename_parameter(old, new);
        }
    }

    /// The names of the parameters its setups' and operations' values, its
    /// toolpath patterns' spacings, quantities and angles and its nests'
    /// lengths use.
    pub fn parameter_names(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        let values = self
            .setups
            .iter()
            .flat_map(|setup| {
                setup
                    .values()
                    .into_iter()
                    .chain(setup.operations.iter().flat_map(CamOperation::values))
            })
            .chain(self.nests.iter().flat_map(CamNest::values));
        for (value, _) in values {
            for name in value.parameter_names() {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        names
    }

    /// The setups and operations whose values name a parameter, in words,
    /// for refusing its delete (mitcad#1830): `the CAM setup Setup 1` (also
    /// for a value of its toolpath patterns, mitcad#6686), `the CAM
    /// operation Pocket 1 of Setup 1`.
    pub fn parameter_users(&self, name: &str) -> Vec<String> {
        let mut users = Vec::new();
        for setup in &self.setups {
            if setup.values().iter().any(|(v, _)| v.uses_parameter(name)) {
                users.push(format!("the CAM setup {}", setup.name));
            }
            for op in &setup.operations {
                if op.values().iter().any(|(v, _)| v.uses_parameter(name)) {
                    users.push(format!("the CAM operation {} of {}", op.name, setup.name));
                }
            }
        }
        for nest in &self.nests {
            if nest.values().iter().any(|(v, _)| v.uses_parameter(name)) {
                users.push(format!("the nest {}", nest.name));
            }
        }
        users
    }

    /// What is wrong with the section as a whole: ids, names and machines
    /// (an input whose body or sketch is gone is kept: the toolpath says
    /// so). The next id is set past the largest.
    pub fn check(&mut self) -> Result<(), String> {
        if self.machines.len() > MAX_MACHINES {
            return Err(format!("a design keeps at most {MAX_MACHINES} machines"));
        }
        if self.setups.len() > MAX_SETUPS {
            return Err(format!("a design has at most {MAX_SETUPS} setups"));
        }
        for (i, machine) in self.machines.iter().enumerate() {
            machine.check_stored()?;
            if self.machines[..i].iter().any(|m| m.id == machine.id) {
                return Err("two machines have the same id".to_owned());
            }
        }
        let mut ids = std::collections::BTreeSet::new();
        for setup in &self.setups {
            check_setup(setup)?;
            if let Some(machine) = &setup.machine
                && self.machine(machine).is_none()
            {
                return Err(format!(
                    "the setup {} uses a machine the design does not keep",
                    setup.name
                ));
            }
            if !ids.insert(setup.id) {
                return Err("two setups or operations have the same id".to_owned());
            }
            for op in &setup.operations {
                check_operation(op)?;
                if !ids.insert(op.id) {
                    return Err("two setups or operations have the same id".to_owned());
                }
            }
        }
        // Nests (mitcad#3362): their own ids and names, their setups' sheets
        // theirs.
        for (i, nest) in self.nests.iter().enumerate() {
            nest.check()?;
            if self.nests[..i].iter().any(|n| n.id == nest.id) {
                return Err("two nests have the same id".to_owned());
            }
        }
        for setup in &self.setups {
            if let Some(sheet) = &setup.nest
                && self.nest(sheet.nest).is_none()
            {
                return Err(format!(
                    "the setup {} machines a nest the design does not keep",
                    setup.name
                ));
            }
        }
        self.next_id = self.next_id.max(self.largest_id() + 1);
        Ok(())
    }
}

/// A name of 1 to [`MAX_NAME`] characters.
pub fn check_name(name: &str, what: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err(format!("A {what} needs a name."));
    }
    if name.chars().count() > MAX_NAME {
        return Err(format!(
            "A {what}'s name has at most {MAX_NAME} characters."
        ));
    }
    Ok(())
}

/// Whether MitCad writes for a setup's dialect, when one is set: checked
/// where a setup is added or its dialect set, not when a design is read
/// (a dialect of another build opens, and the post refuses it in words,
/// mitcad#2531).
pub fn check_dialect(dialect: Option<&str>) -> Result<(), String> {
    if let Some(dialect) = dialect
        && engine::dialect(dialect).is_none()
        && engine::turning_dialect(dialect).is_none()
        && !engine::my_post::post_id(dialect).is_some_and(engine::my_post::valid_id)
    {
        return Err("MitCad does not write G-code for that controller.".to_owned());
    }
    Ok(())
}

/// What is wrong with a setup by itself (its dialect: [`check_dialect`]).
pub fn check_setup(setup: &CamSetup) -> Result<(), String> {
    check_name(&setup.name, "setup")?;
    if !(1..=6).contains(&setup.work_offset) {
        return Err("The work offset must be one of G54 to G59.".to_owned());
    }
    if !(setup.post.arc_tolerance.is_finite() && setup.post.arc_tolerance > 0.0) {
        return Err("The arc tolerance must be more than zero.".to_owned());
    }
    if setup
        .placement
        .is_some_and(|p| p.iter().any(|v| !v.is_finite()))
    {
        return Err("The work zero's machine position must be numbers.".to_owned());
    }
    if setup.operations.len() > MAX_OPERATIONS {
        return Err(format!("A setup has at most {MAX_OPERATIONS} operations."));
    }
    if let Some(number) = setup.lathe.as_ref().and_then(|l| l.program_number)
        && !(1..=9999).contains(&number)
    {
        return Err("The program number must be from 1 to 9999.".to_owned());
    }
    // Manual G-code (mitcad#2506); what the controller takes is checked
    // when the program is written.
    let manual: Vec<&ManualCode> = setup.manual_blocks().collect();
    if manual.len() > MAX_MANUAL_BLOCKS {
        return Err(format!(
            "A setup has at most {MAX_MANUAL_BLOCKS} blocks of manual G-code."
        ));
    }
    for block in manual {
        check_name(&block.name, "manual G-code block")?;
        let lines = block.lines();
        if lines.is_empty() {
            return Err(format!("The manual G-code {} has no code.", block.name));
        }
        if lines.len() > MAX_MANUAL_LINES {
            return Err(format!(
                "The manual G-code {} has more than {MAX_MANUAL_LINES} lines.",
                block.name
            ));
        }
    }
    // Points profiles (mitcad#2766): a name each, their ids apart. A
    // profile whose rows cannot be made is kept: the operations that
    // follow it say why.
    let profiles = setup.lathe.as_ref().map_or(&[][..], |l| &l.profiles[..]);
    if profiles.len() > MAX_POINTS_PROFILES {
        return Err(format!(
            "A setup has at most {MAX_POINTS_PROFILES} points profiles."
        ));
    }
    let mut ids = std::collections::BTreeSet::new();
    for profile in profiles {
        check_name(&profile.name, "points profile")?;
        if !ids.insert(profile.id) {
            return Err("Two points profiles of a setup have one id.".to_owned());
        }
        if profile.points.len() > MAX_POINTS_ROWS {
            return Err(format!(
                "The points profile {} has more than {MAX_POINTS_ROWS} points.",
                profile.name
            ));
        }
    }
    Ok(())
}

/// An operation following a points profile its setup does not keep
/// (mitcad#2766), refused when a command would leave one so: an operation
/// names one of its setup's profiles, a profile in use is not removed. A
/// file that has one is opened: the operation's toolpath says so.
pub fn check_profile_reference(setup: &CamSetup, op: &CamOperation) -> Result<(), String> {
    let Some(id) = op.turning.as_ref().and_then(|t| t.profile) else {
        return Ok(());
    };
    if !matches!(
        op.kind,
        OperationKind::TurnRough { .. } | OperationKind::TurnFinish { .. }
    ) {
        return Err(format!(
            "{}: only Turn Roughing and Turn Finishing follow a points profile.",
            op.name
        ));
    }
    if setup.lathe.as_ref().and_then(|l| l.profile(id)).is_none() {
        return Err(format!(
            "{} follows a points profile the setup does not have: choose another geometry for it first.",
            op.name
        ));
    }
    Ok(())
}

/// A points profile taken out of a lathe setup while operations of the
/// setup follow it (mitcad#2817: the Browser's Delete, or any edit of
/// the setup's lathe values), refused before the edit: the message names
/// the profile and every operation of the setup that follows it, so that
/// their Geometry is changed first. `before` is the setup as it is,
/// `after` as the edit would leave it; a profile kept (under its id) or
/// followed by none passes.
pub fn check_profiles_kept(before: &CamSetup, after: &CamSetup) -> Result<(), String> {
    let kept = |id: u32| after.lathe.as_ref().and_then(|l| l.profile(id)).is_some();
    for profile in before.lathe.iter().flat_map(|l| &l.profiles) {
        if kept(profile.id) {
            continue;
        }
        let users: Vec<&str> = after
            .operations
            .iter()
            .filter(|op| op.turning.as_ref().and_then(|t| t.profile) == Some(profile.id))
            .map(|op| op.name.as_str())
            .collect();
        let name = &profile.name;
        return Err(match users.as_slice() {
            [] => continue,
            [one] => format!("{one} follows the points profile {name}: change its Geometry first."),
            [rest @ .., last] => format!(
                "{} and {last} follow the points profile {name}: change their Geometry first.",
                rest.join(", ")
            ),
        });
    }
    Ok(())
}

/// The refusal of a sketch text named in an input of sketch curves
/// (mitcad#2588, GitHub mitcad/Mitcad#745): the text is one outline of
/// glyphs, not curves the outline building reads. Written without an id,
/// so that the notice cleaner leaves it whole.
pub const SKETCH_TEXT_AS_CURVES: &str = "A CAM operation cannot follow a sketch text: Explode Text turns it into sketch curves to pick instead.";

/// The refusal of any other name in an input of sketch curves that is no
/// curve's id (mitcad#2588), without an example id for the same reason.
pub const NOT_A_SKETCH_CURVE: &str = "An input of sketch curves names the sketch's curves by their ids, as the sketch query lists them.";

/// A curve of an input of sketch curves by its name (`c3`): a sketch
/// text's id (`t3`) is refused with what to do instead, any other name
/// that is no curve's id with how curves are named (mitcad#2588). The
/// operation check and both outline builders (planar and wrapped) read
/// the names through it.
pub fn curve_input_uid(name: &str) -> Result<crate::ids::EntityUid, String> {
    crate::ids::EntityUid::parse_curve(name).map_err(|_| {
        if crate::ids::parse_number::<u32>(name, "t").is_some() {
            SKETCH_TEXT_AS_CURVES.to_owned()
        } else {
            NOT_A_SKETCH_CURVE.to_owned()
        }
    })
}

/// A tab position that is no point (mitcad#6197).
#[doc(hidden)]
pub const NOT_A_TAB_POSITION: &str =
    "A tab position is a point: pick a place on an outline, a vertex or a sketch point.";

/// What is wrong with an operation by itself.
pub fn check_operation(op: &CamOperation) -> Result<(), String> {
    check_name(&op.name, "operation")?;
    if let Some(holes) = op.kind.hole_selection() {
        holes.check()?;
    }
    // A Contour's Width of Cut in percent of the tool (calculator).
    if let OperationKind::Contour {
        width_of_cut: Some(CutSize::Percent(p)),
        ..
    } = &op.kind
        && !(p.is_finite() && *p > 0.0 && *p <= 100.0)
    {
        return Err(
            "A Contour's Width of Cut is more than 0 and at most 100 % of the tool.".to_owned(),
        );
    }
    if let OperationKind::Contour {
        height_of_cut: Some(CutSize::Percent(p)),
        ..
    } = &op.kind
        && !(p.is_finite() && *p > 0.0)
    {
        return Err("A Contour's Height of Cut is more than 0 % of the tool.".to_owned());
    }
    if !(1..=999).contains(&op.tool) {
        return Err("An operation's tool number must be from 1 to 999.".to_owned());
    }
    if let Some(tabs) = &op.tabs {
        // Placed at positions (mitcad#6197): picked points, nothing else.
        if let Some(positions) = &tabs.positions {
            if tabs.count.is_some() || tabs.spacing.is_some() {
                return Err(
                    "Holding tabs placed at positions have no count and no spacing.".to_owned(),
                );
            }
            if positions.is_empty() {
                return Err(
                    "Holding tabs placed at positions need at least one position.".to_owned(),
                );
            }
            if !positions
                .iter()
                .all(|p| matches!(p, CamInput::Point { .. }))
            {
                return Err(NOT_A_TAB_POSITION.to_owned());
            }
        }
        // By their count or by their spacing (GitHub #1770), not both.
        match (tabs.count, &tabs.spacing) {
            (None, None) if tabs.positions.is_some() => {}
            (Some(count), None) if !(1..=64).contains(&count) => {
                return Err("An outline has 1 to 64 holding tabs.".to_owned());
            }
            (Some(_), None) => {}
            // A spacing that is an expression is checked when it is
            // evaluated, by the engine with the same words.
            (None, Some(CamValue::Number(spacing))) if *spacing <= 0.0 || !spacing.is_finite() => {
                return Err("The spacing of the tabs must be more than zero.".to_owned());
            }
            (None, Some(_)) => {}
            (Some(_), Some(_)) => {
                return Err(
                    "Holding tabs are laid out by their count or by their spacing, not both."
                        .to_owned(),
                );
            }
            (None, None) => {
                return Err(
                    "Holding tabs need their count, their spacing or their positions.".to_owned(),
                );
            }
        }
    }
    if op.tangential_extension.is_some()
        && !matches!(
            op.kind,
            OperationKind::Contour { .. }
                | OperationKind::Chamfer2d { .. }
                | OperationKind::Trace { .. }
        )
    {
        return Err(
            "Only a Contour, a 2D Chamfer or a Trace runs on past the ends of an open outline."
                .to_owned(),
        );
    }
    if op.contour_ramp.is_some() && !matches!(op.kind, OperationKind::Contour { .. }) {
        return Err("Only a Contour ramps down its outlines.".to_owned());
    }
    // Outlines cut on their other side (mitcad#3018).
    if !op.flipped_outlines.is_empty()
        && !matches!(
            op.kind,
            OperationKind::Contour { .. } | OperationKind::Chamfer2d { .. }
        )
    {
        return Err(
            "Only a Contour's or a 2D Chamfer's outlines are flipped to their other side."
                .to_owned(),
        );
    }
    if op.flipped_outlines.contains(&0) {
        return Err("Flipped outlines are numbered from 1.".to_owned());
    }
    // A turning operation reads the setup's bodies; grooving and
    // threading may read the face they cut (mitcad#1869).
    if op.kind.is_turning() {
        let faces = matches!(
            op.kind,
            OperationKind::TurnGroove { .. } | OperationKind::TurnThread { .. }
        );
        if op
            .inputs
            .iter()
            .any(|i| !(faces && matches!(i, CamInput::Face { .. })))
        {
            return Err(
                "A turning operation turns the setup's bodies; grooving and threading also take the face they cut."
                    .to_owned(),
            );
        }
        if op.live.is_some() || op.plane.is_some() {
            return Err("A turning operation turns: it has no live tool's place.".to_owned());
        }
        return Ok(());
    }
    // The sub-spindle turns the part's back (mitcad#2319) and holds it for
    // the live tools (mitcad#2375): a milling operation on it cuts with a
    // live tool.
    if op.sub_spindle && !op.kind.cuts_live() {
        return Err(
            "On the sub-spindle an operation turns the part's back or cuts it with a live tool."
                .to_owned(),
        );
    }
    if op.plane.is_some() && op.live != Some(LivePlace::Plane) {
        return Err("Plane angles are for a live tool on a plane.".to_owned());
    }
    // A live tool's place on a lathe (mitcad#2067).
    if let Some(place) = op.live {
        if !op.kind.cuts_live() {
            return Err(
                "Live tools face, contour, pocket, clear adaptively and drill; the other operations do not cut with them."
                    .to_owned(),
            );
        }
        if place == LivePlace::Diameter {
            let drill = matches!(op.kind, OperationKind::Drill { .. });
            if matches!(op.kind, OperationKind::Facing { .. }) {
                return Err(
                    "A live tool faces the part's face: on the diameter, contour or pocket the faces round the spindle axis."
                        .to_owned(),
                );
            }
            // Faces round the axis, or a sketch's profiles and curves
            // wrapped onto the diameter (mitcad#2319).
            let fits = |i: &CamInput| {
                if drill {
                    matches!(i, CamInput::Point { .. })
                } else {
                    matches!(
                        i,
                        CamInput::Face { .. } | CamInput::Region { .. } | CamInput::Curves { .. }
                    )
                }
            };
            if !op.inputs.iter().all(fits) {
                return Err(
                    "On the diameter a live tool mills the faces round the spindle axis or the sketch geometry wrapped onto it, and drills holes at points."
                        .to_owned(),
                );
            }
        }
    }
    // The 3-axis operations read bodies and a boundary of faces or
    // profiles; only they read bodies.
    let surfaces = op.kind.machines_surfaces();
    let deburr = matches!(op.kind, OperationKind::Deburr { .. });
    for input in &op.inputs {
        let fits = match input {
            CamInput::Body { .. } | CamInput::Edges { .. } if deburr => true,
            _ if deburr => false,
            CamInput::Avoid { .. } => matches!(op.kind, OperationKind::SlopeFinish { .. }),
            CamInput::Body { .. } => surfaces,
            // Edges round a 3D operation's Boundary; Horizontal
            // Finishing's picks are its floors.
            CamInput::Edges { .. } => !matches!(op.kind, OperationKind::HorizontalFinish),
            CamInput::Curves { .. } | CamInput::Point { .. } | CamInput::Sketch { .. } => !surfaces,
            CamInput::Stock | CamInput::Face { .. } | CamInput::Region { .. } => true,
            // A typed text is a V-Carve's (mitcad#5836) or a Trace's: told
            // below.
            CamInput::Text { .. } => true,
        };
        if !fits {
            return Err(if deburr {
                "A Deburr takes edges and bodies.".to_owned()
            } else if matches!(input, CamInput::Avoid { .. }) {
                "Only Slope Finishing keeps away from faces.".to_owned()
            } else if surfaces {
                "A 3D operation takes bodies, and faces, edges or sketch profiles as its boundary."
                    .to_owned()
            } else {
                "Only the 3D operations and Deburr take bodies as inputs.".to_owned()
            });
        }
    }
    for input in &op.inputs {
        match input {
            CamInput::Edges { edges, .. } if edges.is_empty() => {
                return Err("An input of edges needs at least one edge.".to_owned());
            }
            CamInput::Curves { curves, .. } => {
                if curves.is_empty() {
                    return Err("An input of sketch curves needs at least one curve.".to_owned());
                }
                for curve in curves {
                    curve_input_uid(curve)?;
                }
            }
            // A typed text (mitcad#5836): a V-Carve's or a Trace's, with
            // words.
            CamInput::Text { text, .. } => {
                if !matches!(
                    op.kind,
                    OperationKind::VCarve { .. }
                        | OperationKind::Inlay { .. }
                        | OperationKind::Trace { .. }
                ) {
                    return Err(
                        "Only a V-Carve carves a typed text and a Trace runs along one: pick a sketch text for this operation."
                            .to_owned(),
                    );
                }
                if text.words.trim().is_empty() {
                    return Err("The typed text has no words.".to_owned());
                }
            }
            _ => {}
        }
    }
    // A Round Finishing's center (mitcad#6017).
    if let OperationKind::RoundFinish {
        center: Some(center),
        ..
    } = &op.kind
        && !matches!(center, CamInput::Point { .. })
    {
        return Err(ROUND_CENTER_POINT.to_owned());
    }
    Ok(())
}

// Command inputs.

/// Reads a field that may be given as null to clear it: absent is None,
/// null is Some(None).
fn double<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

/// The inputs a command gives. A typed text's `font_file` is the path of a
/// file chosen now (mitcad#6177), which only a command can give: the design
/// file has the file's record there, whose path is never read
/// (mitcad#929). Nothing is read here.
fn given_inputs<'de, D>(deserializer: D) -> Result<Option<Vec<CamInput>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let Some(values) = Option::<Vec<Value>>::deserialize(deserializer)? else {
        return Ok(None);
    };
    values
        .into_iter()
        .map(given_input)
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
        .map_err(serde::de::Error::custom)
}

fn given_input(mut value: Value) -> Result<CamInput, serde_json::Error> {
    let path = match value.pointer_mut("/text/font_file") {
        Some(file) if file.is_string() => file.take().as_str().map(str::to_owned),
        _ => None,
    };
    let mut input: CamInput = serde_json::from_value(value)?;
    if let Some(path) = path.filter(|p| !p.is_empty())
        && let CamInput::Text { text, .. } = &mut input
    {
        text.glyphs = None;
        text.font_file = Some(crate::sketch::FontFile {
            path,
            index: 0,
            licence: String::new(),
            chosen: true,
        });
    }
    Ok(input)
}

/// What `cam_edge_path` looks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeWay {
    /// The small edges a click on one more edge brings: each shorter than
    /// the longest pick beside the gap, and those of a last small gap, each
    /// shorter than every edge clicked.
    Between,
    /// The way to the edge, whatever its length.
    To,
    /// Every gap left.
    Close,
}

/// A setup by its id or its name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SetupRef {
    Id(u32),
    Name(String),
}

/// The fields of `cam_setup_add` and `cam_setup_edit`: those given are
/// set; `machine`, `dialect` and `placement` are cleared by null.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CamSetupInput {
    #[serde(default)]
    pub name: Option<String>,
    /// The setup's notes (SS2); "" clears them.
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub bodies: Option<Vec<CamBody>>,
    /// The bodies that hold the stock (FX2), all of them; [] clears them.
    #[serde(default)]
    pub fixtures: Option<Vec<CamBody>>,
    #[serde(default)]
    pub stock: Option<Stock>,
    #[serde(default)]
    pub wcs: Option<Wcs>,
    #[serde(default)]
    pub work_offset: Option<u8>,
    #[serde(default)]
    pub safe_height: Option<CamValue>,
    /// The Clamp Height (a work Z); null clears it.
    #[serde(default, deserialize_with = "double")]
    pub clamp_height: Option<Option<CamValue>>,
    #[serde(default, deserialize_with = "double")]
    pub machine: Option<Option<String>>,
    #[serde(default, deserialize_with = "double")]
    pub dialect: Option<Option<String>>,
    /// All the post settings; its units count as chosen only when given
    /// (mitcad#5152).
    #[serde(default)]
    pub post: Option<SetupPost>,
    #[serde(default)]
    pub probe_work_zero: Option<bool>,
    #[serde(default, deserialize_with = "double")]
    pub placement: Option<Option<[f64; 3]>>,
    /// Its toolpaths shown (the Browser's eye).
    #[serde(default)]
    pub visible: Option<bool>,
    /// A lathe setup's values (mitcad#1869); null clears them.
    #[serde(default, deserialize_with = "double")]
    pub lathe: Option<Option<LatheSetup>>,
    /// The stock's material: `{"from": "body"}`, `{"material": "<id>"}`, or
    /// a cutting group's word of before (mitcad#7215); null: not given.
    #[serde(default, deserialize_with = "double")]
    pub stock_material: Option<Option<StockMaterial>>,
    /// A mill setup's manual G-code blocks (PT4), all of them; [] clears
    /// them.
    #[serde(default)]
    pub manual_code: Option<Vec<ManualCode>>,
    /// A mill setup's toolpath patterns (PT1), all of them; [] clears
    /// them.
    #[serde(default)]
    pub patterns: Option<Vec<CamPattern>>,
}

impl CamSetupInput {
    /// Only the eye: `{"visible": …}` and nothing else.
    pub fn only_visibility(&self) -> Option<bool> {
        let visible = self.visible?;
        let rest = CamSetupInput {
            visible: None,
            ..self.clone()
        };
        (rest == CamSetupInput::default()).then_some(visible)
    }

    /// Sets what is given on a setup.
    pub fn apply(self, setup: &mut CamSetup) {
        if let Some(name) = self.name {
            setup.name = name.trim().to_owned();
        }
        if let Some(bodies) = self.bodies {
            setup.bodies = bodies;
        }
        if let Some(fixtures) = self.fixtures {
            setup.fixtures = fixtures;
        }
        if let Some(stock) = self.stock {
            setup.stock = stock;
        }
        if let Some(wcs) = self.wcs {
            setup.wcs = wcs;
        }
        if let Some(offset) = self.work_offset {
            setup.work_offset = offset;
        }
        if let Some(height) = self.safe_height {
            setup.safe_height = height;
        }
        if let Some(clamp) = self.clamp_height {
            setup.clamp_height = clamp;
        }
        if let Some(machine) = self.machine {
            setup.machine = machine;
        }
        if let Some(dialect) = self.dialect {
            setup.dialect = dialect;
        }
        if let Some(post) = self.post {
            setup.post = post;
        }
        if let Some(probe) = self.probe_work_zero {
            setup.probe_work_zero = probe;
        }
        if let Some(notes) = self.notes {
            setup.notes = notes.trim_end().to_owned();
        }
        if let Some(placement) = self.placement {
            setup.placement = placement;
        }
        if let Some(visible) = self.visible {
            setup.visible = visible;
        }
        if let Some(lathe) = self.lathe {
            setup.lathe = lathe;
        }
        if let Some(material) = self.stock_material {
            setup.stock_material = material;
        }
        if let Some(manual) = self.manual_code {
            setup.manual_code = manual;
        }
        if let Some(patterns) = self.patterns {
            setup.patterns = patterns;
        }
    }
}

/// The fields of `cam_operation_add` (`kind` and `tool` needed) and
/// `cam_operation_edit`: those given are set; the optional values are
/// cleared by null (back to their defaults).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CamOperationInput {
    #[serde(default)]
    pub name: Option<String>,
    /// The operation's notes (B4); "" clears them.
    #[serde(default)]
    pub notes: Option<String>,
    /// Generate in Background (idea C3); null: the kind's default.
    #[serde(default, deserialize_with = "double")]
    pub background: Option<Option<bool>>,
    #[serde(default)]
    pub kind: Option<OperationKind>,
    #[serde(default)]
    pub tool: Option<u32>,
    #[serde(default, deserialize_with = "given_inputs")]
    pub inputs: Option<Vec<CamInput>>,
    #[serde(default)]
    pub depths: Option<DepthsInput>,
    #[serde(default)]
    pub auto_bottom_from_selection: Option<bool>,
    #[serde(default)]
    pub heights: Option<HeightsInput>,
    #[serde(default)]
    pub cutting: Option<CuttingInput>,
    #[serde(default, deserialize_with = "double")]
    pub stepover: Option<Option<CamValue>>,
    #[serde(default, deserialize_with = "double")]
    pub stock_to_leave: Option<Option<CamValue>>,
    #[serde(default, deserialize_with = "double")]
    pub axial_stock_to_leave: Option<Option<CamValue>>,
    #[serde(default)]
    pub direction: Option<Direction>,
    #[serde(default)]
    pub spindle: Option<SpindleDirection>,
    #[serde(default)]
    pub coolant: Option<Coolant>,
    #[serde(default, deserialize_with = "double")]
    pub entry: Option<Option<Entry>>,
    #[serde(default, deserialize_with = "double")]
    pub tabs: Option<Option<Tabs>>,
    #[serde(default, deserialize_with = "double")]
    pub lead: Option<Option<Lead>>,
    #[serde(default, deserialize_with = "double")]
    pub lead_out: Option<Option<Lead>>,
    #[serde(default)]
    pub entry_positions: Option<Vec<CamInput>>,
    #[serde(default)]
    pub predrill_positions: Option<Vec<CamInput>>,
    #[serde(default, deserialize_with = "double")]
    pub tangential_extension: Option<Option<CamValue>>,
    #[serde(default, deserialize_with = "double")]
    pub finishing_passes: Option<Option<FinishingPasses>>,
    #[serde(default, deserialize_with = "double")]
    pub finish_feedrate: Option<Option<CamValue>>,
    /// Slot Feedrate (mitcad#8014); null: none.
    #[serde(default, deserialize_with = "double")]
    pub slot_feedrate: Option<Option<CamValue>>,
    /// Its Feed Reduction; null: Slots only.
    #[serde(default, deserialize_with = "double")]
    pub feed_reduction: Option<Option<FeedReduction>>,
    #[serde(default)]
    pub repeat_finishing_pass: Option<bool>,
    #[serde(default, deserialize_with = "double")]
    pub finishing_overlap: Option<Option<CamValue>>,
    /// A Contour's ramp down the contour (mitcad#3017); null: none.
    #[serde(default, deserialize_with = "double")]
    pub contour_ramp: Option<Option<ContourRamp>>,
    #[serde(default, deserialize_with = "double")]
    pub finishing_stepdowns: Option<Option<FinishingStepdowns>>,
    #[serde(default)]
    pub finish_only_at_final_depth: Option<bool>,
    #[serde(default)]
    pub order_by_depth: Option<bool>,
    #[serde(default)]
    pub order_by_step: Option<bool>,
    #[serde(default)]
    pub stock_contours: Option<bool>,
    #[serde(default, deserialize_with = "double")]
    pub extension_method: Option<Option<ExtensionMethod>>,
    #[serde(default, deserialize_with = "double")]
    pub stock_offset: Option<Option<CamValue>>,
    #[serde(default, deserialize_with = "double")]
    pub tool_containment: Option<Option<Containment>>,
    #[serde(default, deserialize_with = "double")]
    pub boundary_offset: Option<Option<CamValue>>,
    /// A Contour's flipped outlines (mitcad#3018), numbered in the order
    /// of the operation's outlines after the edit; empty: none.
    #[serde(default)]
    pub flipped_outlines: Option<Vec<u32>>,
    #[serde(default)]
    pub suppressed: Option<bool>,
    /// Its toolpath shown (the Browser's eye, S4b).
    #[serde(default)]
    pub visible: Option<bool>,
    /// A turning operation's values (mitcad#1869); null clears them.
    #[serde(default, deserialize_with = "double")]
    pub turning: Option<Option<TurningInput>>,
    /// Where a live tool cuts on a lathe (mitcad#2067); null: the face.
    #[serde(default, deserialize_with = "double")]
    pub live: Option<Option<LivePlace>>,
    /// A live tool's plane angles (mitcad#2319); null: from the inputs.
    #[serde(default, deserialize_with = "double")]
    pub plane: Option<Option<LivePlaneAngles>>,
    /// An operation on the sub-spindle: turning (mitcad#2319) or a live
    /// tool's (mitcad#2375).
    #[serde(default)]
    pub sub_spindle: Option<bool>,
}

impl CamOperationInput {
    /// The eye alone (S4b): `visible` given and nothing else.
    pub fn only_visibility(&self) -> Option<bool> {
        let visible = self.visible?;
        let rest = CamOperationInput {
            visible: None,
            ..self.clone()
        };
        (rest == CamOperationInput::default()).then_some(visible)
    }

    /// Sets what is given on an operation.
    pub fn apply(self, op: &mut CamOperation) {
        let fixed: Vec<CamInput> = op
            .inputs_mut()
            .filter(|input| !input.copies_of().is_empty())
            .map(|input| input.clone())
            .collect();
        if let Some(name) = self.name {
            op.name = name.trim().to_owned();
        }
        if let Some(notes) = self.notes {
            op.notes = notes.trim_end().to_owned();
        }
        if let Some(background) = self.background {
            op.background = background;
        }
        if let Some(mut kind) = self.kind {
            kind.settle_tip_correction(Some(&op.kind));
            op.kind = kind;
        }
        if let Some(tool) = self.tool {
            op.tool = tool;
        }
        if let Some(mut inputs) = self.inputs {
            for text in typed_texts(&mut inputs) {
                for saved in &op.inputs {
                    if let CamInput::Text { text: saved, .. } = saved {
                        text.keep_letters_of(saved);
                    }
                }
            }
            op.inputs = inputs;
        }
        if let Some(depths) = self.depths {
            op.depths = depths;
        }
        if let Some(from_selection) = self.auto_bottom_from_selection {
            op.auto_bottom_from_selection = from_selection;
        }
        if let Some(heights) = self.heights {
            op.heights = heights;
        }
        if let Some(cutting) = self.cutting {
            // An operation made since the Ramp Feedrate stays one.
            let from_feed = op.cutting.ramp_from_feed;
            op.cutting = cutting;
            op.cutting.ramp_from_feed |= from_feed;
        }
        if let Some(stepover) = self.stepover {
            op.stepover = stepover;
        }
        if let Some(stock) = self.stock_to_leave {
            op.stock_to_leave = stock;
        }
        if let Some(stock) = self.axial_stock_to_leave {
            op.axial_stock_to_leave = stock;
        }
        if let Some(direction) = self.direction {
            op.direction = direction;
        }
        if let Some(spindle) = self.spindle {
            op.spindle = spindle;
        }
        if let Some(coolant) = self.coolant {
            op.coolant = coolant;
        }
        if let Some(entry) = self.entry {
            op.entry = entry;
        }
        if let Some(tabs) = self.tabs {
            op.tabs = tabs;
        }
        if let Some(lead) = self.lead {
            op.lead = lead;
        }
        if let Some(lead) = self.lead_out {
            op.lead_out = lead;
        }
        if let Some(points) = self.entry_positions {
            op.entry_positions = points;
        }
        if let Some(points) = self.predrill_positions {
            op.predrill_positions = points;
        }
        if let Some(extension) = self.tangential_extension {
            op.tangential_extension = extension;
        }
        if let Some(passes) = self.finishing_passes {
            op.finishing_passes = passes;
        }
        if let Some(feed) = self.finish_feedrate {
            op.finish_feedrate = feed;
        }
        if let Some(feed) = self.slot_feedrate {
            op.slot_feedrate = feed;
        }
        if let Some(reduction) = self.feed_reduction {
            op.feed_reduction = reduction;
        }
        // Without a slot feedrate it does nothing; the usual one is not
        // written.
        if op.slot_feedrate.is_none() || op.feed_reduction == Some(FeedReduction::default()) {
            op.feed_reduction = None;
        }
        if let Some(repeat) = self.repeat_finishing_pass {
            op.repeat_finishing_pass = repeat;
        }
        if let Some(overlap) = self.finishing_overlap {
            op.finishing_overlap = overlap;
        }
        if let Some(ramp) = self.contour_ramp {
            op.contour_ramp = ramp;
        }
        if let Some(mut flipped) = self.flipped_outlines {
            flipped.sort_unstable();
            flipped.dedup();
            op.flipped_outlines = flipped;
        }
        if let Some(stepdowns) = self.finishing_stepdowns {
            op.finishing_stepdowns = stepdowns;
        }
        if let Some(final_depth) = self.finish_only_at_final_depth {
            op.finish_only_at_final_depth = final_depth;
        }
        if let Some(by_depth) = self.order_by_depth {
            op.order_by_depth = by_depth;
        }
        if let Some(by_step) = self.order_by_step {
            op.order_by_step = by_step;
        }
        if let Some(stock_contours) = self.stock_contours {
            op.stock_contours = stock_contours;
        }
        if let Some(method) = self.extension_method {
            op.extension_method = method;
        }
        if let Some(offset) = self.stock_offset {
            op.stock_offset = offset;
        }
        if let Some(containment) = self.tool_containment {
            op.tool_containment = containment;
        }
        if let Some(offset) = self.boundary_offset {
            op.boundary_offset = offset;
        }
        if let Some(suppressed) = self.suppressed {
            op.suppressed = suppressed;
        }
        if let Some(visible) = self.visible {
            op.visible = visible;
        }
        if let Some(turning) = self.turning {
            op.turning = turning;
        }
        if let Some(live) = self.live {
            op.live = live;
        }
        if let Some(plane) = self.plane {
            op.plane = plane;
        }
        if let Some(sub) = self.sub_spindle {
            op.sub_spindle = sub;
        }
        if !fixed.is_empty() {
            for input in op.inputs_mut() {
                input.keep_copies_of(&fixed);
            }
        }
    }
}

/// A tool as `cam_tool_put` takes it: lengths as [`CamValue`]s (inches
/// with their unit), angles in degrees.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CamToolInput {
    pub number: u32,
    #[serde(default)]
    pub name: Option<String>,
    pub shape: ToolShapeInput,
    pub diameter: CamValue,
    #[serde(default)]
    pub shank_diameter: Option<CamValue>,
    /// Three diameters when left out.
    #[serde(default)]
    pub flute_length: Option<CamValue>,
    /// The flute length and 5 mm when left out.
    #[serde(default)]
    pub length: Option<CamValue>,
    #[serde(default)]
    pub flutes: Option<u32>,
    #[serde(default)]
    pub holder: Option<String>,
    #[serde(default)]
    pub cutting: Option<CuttingValues>,
    /// A live tool's holder on a lathe (mitcad#2067).
    #[serde(default)]
    pub mount: Option<LiveMount>,
    /// A turning tool's or boring bar's insert and holder (mitcad#2502).
    #[serde(default)]
    pub insert: Option<InsertInput>,
    /// The smallest bore a tool that cuts in one goes into.
    #[serde(default)]
    pub min_bore: Option<CamValue>,
    /// A lathe tool's offset number, 1 to 99; its station's when left out
    /// (mitcad#2828).
    #[serde(default)]
    pub offset: Option<u32>,
    /// A narrower neck above the cutting end.
    #[serde(default)]
    pub neck: Option<NeckInput>,
    #[serde(default)]
    pub tool_material: Option<ToolMaterial>,
    #[serde(default)]
    pub catalog: Option<ToolCatalog>,
    /// Its speeds and feeds per work material; left out, a tool it
    /// replaces keeps its own (an editor that does not show them never
    /// drops them). A row whose `material` is no cutting group is one of the
    /// design's materials' (mitcad#7215).
    #[serde(default)]
    pub cutting_data: Option<Vec<DesignCutting>>,
    /// Its speeds and feeds for the design's materials with numbers of their
    /// own; left out, a tool it replaces keeps its own.
    #[serde(default)]
    pub design_cutting_data: Option<Vec<DesignCutting>>,
}

impl CamToolInput {
    /// The cutting groups' rows and the design's materials' rows given, each
    /// where its `material` names one.
    fn cutting_rows(&self) -> (Vec<MaterialCutting>, Vec<DesignCutting>) {
        let mut groups = Vec::new();
        let mut design = self.design_cutting_data.clone().unwrap_or_default();
        for row in self.cutting_data.iter().flatten() {
            match WorkMaterial::from_word(&row.material) {
                Some(material) => groups.push(MaterialCutting {
                    material,
                    cutting: row.cutting,
                }),
                None => design.push(row.clone()),
            }
        }
        (groups, design)
    }

    /// Whether it has speeds for the design's materials, which no library
    /// takes.
    pub fn has_design_rows(&self) -> bool {
        !self.cutting_rows().1.is_empty()
    }

    /// Whether it says what its rows for the design's materials are, be it
    /// none.
    pub fn gives_design_rows(&self) -> bool {
        self.design_cutting_data.is_some()
            || self
                .cutting_data
                .iter()
                .flatten()
                .any(|row| WorkMaterial::from_word(&row.material).is_none())
    }
}

/// A tool's neck as `cam_tool_put` takes it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NeckInput {
    pub diameter: CamValue,
    pub length: CamValue,
}

/// A turning tool's insert and holder as `cam_tool_put` takes them
/// (mitcad#2502): ISO codes (`CNMG 120408`, `PCLNR 2525 M12`, a boring
/// bar's `S25S-PCLNR 12`), angles in degrees, a hand, or codes and values
/// together: a typed value wins over the code's and is kept as typed, so
/// that leaving it out later goes back to the code's.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InsertInput {
    #[serde(default)]
    pub insert: Option<String>,
    #[serde(default)]
    pub holder: Option<String>,
    #[serde(default)]
    pub tip_angle: Option<CamValue>,
    #[serde(default)]
    pub approach_angle: Option<CamValue>,
    #[serde(default)]
    pub hand: Option<engine::turning::Hand>,
}

impl InsertInput {
    /// Whether nothing is given: the tool then has no insert.
    pub fn is_empty(&self) -> bool {
        let blank = |s: &Option<String>| s.as_deref().is_none_or(|s| s.trim().is_empty());
        blank(&self.insert)
            && blank(&self.holder)
            && self.tip_angle.is_none()
            && self.approach_angle.is_none()
            && self.hand.is_none()
    }
}

/// A tool's kind with its values as [`CamValue`]s.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ToolShapeInput {
    Flat,
    Ball,
    Bull {
        corner_radius: CamValue,
    },
    Drill {
        #[serde(default)]
        point_angle: Option<CamValue>,
    },
    Chamfer {
        #[serde(default)]
        angle: Option<CamValue>,
        #[serde(default)]
        tip_diameter: Option<CamValue>,
    },
    Engraver {
        #[serde(default)]
        angle: Option<CamValue>,
        #[serde(default)]
        tip_diameter: Option<CamValue>,
    },
    SpotDrill {
        #[serde(default)]
        point_angle: Option<CamValue>,
    },
    Countersink {
        #[serde(default)]
        angle: Option<CamValue>,
        #[serde(default)]
        tip_diameter: Option<CamValue>,
    },
    Tapered {
        #[serde(default)]
        taper_angle: Option<CamValue>,
        #[serde(default)]
        tip: TaperTip,
        #[serde(default)]
        tip_diameter: Option<CamValue>,
    },
    FaceMill {
        #[serde(default)]
        corner_radius: Option<CamValue>,
    },
    SlotMill {
        #[serde(default)]
        corner_radius: Option<CamValue>,
    },
    DovetailMill {
        #[serde(default)]
        angle: Option<CamValue>,
    },
    Lollipop,
    Tap {
        pitch: CamValue,
        #[serde(default)]
        left_hand: bool,
        #[serde(default)]
        forming: bool,
        #[serde(default)]
        tap_drill: Option<CamValue>,
    },
    ThreadMill {
        #[serde(default)]
        angle: Option<CamValue>,
        #[serde(default)]
        pitch: Option<CamValue>,
        #[serde(default)]
        left_hand: bool,
        #[serde(default)]
        tip_radius: Option<CamValue>,
    },
    Reamer,
    Counterbore {
        pilot_diameter: CamValue,
        pilot_length: CamValue,
    },
    BoringHead {
        min_diameter: CamValue,
        max_diameter: CamValue,
    },
    Probe,
    // Lathe tools (mitcad#1869).
    Turning {
        #[serde(default)]
        nose_radius: Option<CamValue>,
    },
    Boring {
        #[serde(default)]
        nose_radius: Option<CamValue>,
    },
    Grooving {
        width: CamValue,
        #[serde(default)]
        nose_radius: Option<CamValue>,
        #[serde(default)]
        inside: bool,
    },
    Parting {
        width: CamValue,
    },
    Threading {
        #[serde(default)]
        angle: Option<CamValue>,
        #[serde(default)]
        inside: bool,
        #[serde(default)]
        tip_radius: Option<CamValue>,
    },
    /// A router bit (mitcad#2604): a straight, dovetail or chamfer bit's
    /// diameter is the tool's, its cutting length the tool's flute length;
    /// a roundover's, cove's, ogee's or bead's diameter follows from its
    /// radius and bearing.
    Router {
        profile: engine::RouterProfile,
        #[serde(default)]
        radius: Option<CamValue>,
        #[serde(default)]
        angle: Option<CamValue>,
        #[serde(default)]
        quirk: Option<CamValue>,
        #[serde(default)]
        bearing: Option<CamValue>,
        #[serde(default)]
        tip_diameter: Option<CamValue>,
        #[serde(default)]
        points: Vec<[f64; 2]>,
    },
}

/// A tool's default speeds and feeds as values (feeds a length per
/// minute: `"40 in"` is 40 inches per minute).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CuttingValues {
    pub spindle_rpm: CamValue,
    pub feed: CamValue,
    pub plunge_feed: CamValue,
}

impl CamToolInput {
    /// The tool in millimetres and degrees, checked.
    pub fn resolve(&self, params: &Parameters) -> Result<CamTool, String> {
        let length = |v: &CamValue| v.evaluate(params, ValueKind::Length);
        let angle = |v: &Option<CamValue>, default: f64| match v {
            Some(v) => v.evaluate(params, ValueKind::Angle),
            None => Ok(default),
        };
        let opt_length = |v: &Option<CamValue>| v.as_ref().map(length).transpose();
        let shape = match &self.shape {
            ToolShapeInput::Flat => ToolKind::Flat,
            ToolShapeInput::Ball => ToolKind::Ball,
            ToolShapeInput::Bull { corner_radius } => ToolKind::Bull {
                corner_radius: length(corner_radius)?,
            },
            ToolShapeInput::Drill { point_angle } => ToolKind::Drill {
                point_angle: angle(point_angle, drill_point())?,
            },
            ToolShapeInput::Chamfer {
                angle: a,
                tip_diameter,
            } => ToolKind::Chamfer {
                angle: angle(a, ninety())?,
                tip_diameter: opt_length(tip_diameter)?.unwrap_or(0.0),
            },
            ToolShapeInput::Engraver {
                angle: a,
                tip_diameter,
            } => ToolKind::Engraver {
                angle: angle(a, thirty())?,
                tip_diameter: opt_length(tip_diameter)?.unwrap_or(0.0),
            },
            ToolShapeInput::SpotDrill { point_angle } => ToolKind::SpotDrill {
                point_angle: angle(point_angle, ninety())?,
            },
            ToolShapeInput::Countersink {
                angle: a,
                tip_diameter,
            } => ToolKind::Countersink {
                angle: angle(a, ninety())?,
                tip_diameter: opt_length(tip_diameter)?.unwrap_or(0.0),
            },
            ToolShapeInput::Tapered {
                taper_angle,
                tip,
                tip_diameter,
            } => ToolKind::Tapered {
                taper_angle: angle(taper_angle, three())?,
                tip: *tip,
                tip_diameter: opt_length(tip_diameter)?.unwrap_or(0.0),
            },
            ToolShapeInput::FaceMill { corner_radius } => ToolKind::FaceMill {
                corner_radius: opt_length(corner_radius)?.unwrap_or(0.0),
            },
            ToolShapeInput::SlotMill { corner_radius } => ToolKind::SlotMill {
                corner_radius: opt_length(corner_radius)?.unwrap_or(0.0),
            },
            ToolShapeInput::DovetailMill { angle: a } => ToolKind::DovetailMill {
                angle: angle(a, sixty())?,
            },
            ToolShapeInput::Lollipop => ToolKind::Lollipop,
            ToolShapeInput::Tap {
                pitch,
                left_hand,
                forming,
                tap_drill,
            } => ToolKind::Tap {
                pitch: length(pitch)?,
                left_hand: *left_hand,
                forming: *forming,
                tap_drill: opt_length(tap_drill)?,
            },
            ToolShapeInput::ThreadMill {
                angle: a,
                pitch,
                left_hand,
                tip_radius,
            } => ToolKind::ThreadMill {
                angle: angle(a, sixty())?,
                pitch: opt_length(pitch)?,
                left_hand: *left_hand,
                tip_radius: opt_length(tip_radius)?,
            },
            ToolShapeInput::Reamer => ToolKind::Reamer,
            ToolShapeInput::Counterbore {
                pilot_diameter,
                pilot_length,
            } => ToolKind::Counterbore {
                pilot_diameter: length(pilot_diameter)?,
                pilot_length: length(pilot_length)?,
            },
            ToolShapeInput::BoringHead {
                min_diameter,
                max_diameter,
            } => ToolKind::BoringHead {
                min_diameter: length(min_diameter)?,
                max_diameter: length(max_diameter)?,
            },
            ToolShapeInput::Probe => ToolKind::Probe,
            ToolShapeInput::Turning { nose_radius } => ToolKind::Turning {
                nose_radius: opt_length(nose_radius)?.unwrap_or(0.0),
            },
            ToolShapeInput::Boring { nose_radius } => ToolKind::Boring {
                nose_radius: opt_length(nose_radius)?.unwrap_or(0.0),
            },
            ToolShapeInput::Grooving {
                width,
                nose_radius,
                inside,
            } => ToolKind::Grooving {
                width: length(width)?,
                nose_radius: opt_length(nose_radius)?.unwrap_or(0.0),
                inside: *inside,
            },
            ToolShapeInput::Parting { width } => ToolKind::Parting {
                width: length(width)?,
            },
            ToolShapeInput::Threading {
                angle: a,
                inside,
                tip_radius,
            } => ToolKind::Threading {
                angle: angle(a, sixty())?,
                inside: *inside,
                tip_radius: opt_length(tip_radius)?,
            },
            ToolShapeInput::Router {
                profile,
                radius,
                angle: a,
                quirk,
                bearing,
                tip_diameter,
                points,
            } => {
                // A dovetail's usual side angle, a chamfer's 45 degrees.
                let default_angle = match profile {
                    engine::RouterProfile::Dovetail => 14.0,
                    _ => 45.0,
                };
                let uses_angle = matches!(
                    profile,
                    engine::RouterProfile::Dovetail | engine::RouterProfile::Chamfer
                );
                ToolKind::Router {
                    bit: engine::RouterBit {
                        profile: *profile,
                        radius: opt_length(radius)?.unwrap_or(0.0),
                        angle: if uses_angle {
                            angle(a, default_angle)?
                        } else {
                            0.0
                        },
                        quirk: opt_length(quirk)?.unwrap_or(0.0),
                        bearing: opt_length(bearing)?.unwrap_or(0.0),
                        tip_diameter: opt_length(tip_diameter)?,
                        points: points.clone(),
                        ..engine::RouterBit::default()
                    },
                }
            }
        };
        let (mut shape, insert) = self.resolve_insert(params, shape)?;
        let mut diameter = length(&self.diameter)?;
        // A straight, dovetail or chamfer router bit is as wide as the tool
        // (mitcad#2604).
        if let ToolKind::Router { bit } = &mut shape
            && matches!(
                bit.profile,
                engine::RouterProfile::Straight
                    | engine::RouterProfile::Dovetail
                    | engine::RouterProfile::Chamfer
            )
        {
            bit.diameter = diameter;
        }
        // A lathe tool's flute length is the deepest it cuts; a router
        // bit's the height of its profile (a straight bit's three
        // diameters, a dovetail's one).
        let flute_default = match &shape {
            ToolKind::Turning { .. } | ToolKind::Boring { .. } | ToolKind::Threading { .. } => 4.0,
            ToolKind::Grooving { .. } => 5.0,
            ToolKind::Parting { .. } => 25.0,
            // A slot or dovetail mill's head, a lollipop's ball.
            ToolKind::SlotMill { .. } | ToolKind::DovetailMill { .. } => diameter / 4.0,
            ToolKind::Lollipop => diameter,
            ToolKind::Router { bit } => match bit.profile {
                engine::RouterProfile::Straight => diameter * 3.0,
                engine::RouterProfile::Dovetail => diameter,
                _ => bit.profile_height(),
            },
            _ => diameter * 3.0,
        };
        let flute_length = opt_length(&self.flute_length)?.unwrap_or(flute_default);
        if let ToolKind::Router { bit } = &mut shape {
            bit.length = flute_length;
            // A profile sized by its radius or points: a diameter of zero
            // is the bit's cutting diameter.
            if diameter == 0.0
                && (bit.profile.sized_by_radius() || bit.profile == engine::RouterProfile::Custom)
            {
                diameter = bit.cutting_diameter();
            }
        }
        let tool_length = opt_length(&self.length)?.unwrap_or(flute_length + 5.0);
        let cutting = match &self.cutting {
            Some(c) => Some(Cutting {
                spindle_rpm: c.spindle_rpm.evaluate(params, ValueKind::Number)?,
                feed: length(&c.feed)?,
                plunge_feed: length(&c.plunge_feed)?,
                ramp_feed: None,
            }),
            None => None,
        };
        let (cutting_data, design_cutting_data) = self.cutting_rows();
        let mut tool = CamTool {
            number: self.number,
            name: self
                .name
                .as_deref()
                .map(str::trim)
                .unwrap_or_default()
                .to_owned(),
            shape,
            diameter,
            shank_diameter: opt_length(&self.shank_diameter)?,
            flute_length,
            length: tool_length,
            flutes: self.flutes.unwrap_or(2),
            holder: self
                .holder
                .as_deref()
                .map(str::trim)
                .filter(|h| !h.is_empty())
                .map(str::to_owned),
            cutting,
            cutting_data,
            design_cutting_data,
            mount: self.mount,
            insert,
            offset: self.offset,
            min_bore: opt_length(&self.min_bore)?,
            neck: match &self.neck {
                Some(neck) => Some(Neck {
                    diameter: length(&neck.diameter)?,
                    length: length(&neck.length)?,
                }),
                None => None,
            },
            tool_material: self.tool_material,
            catalog: self.catalog.clone().filter(|c| !c.is_empty()),
            source: None,
            own: Vec::new(),
        };
        if tool.name.is_empty() {
            tool.name = tool.default_name();
        }
        // A holder of the holder library (TL6a) kept by its name as the
        // library writes it; refused when its name makes no holder.
        match tool.library_holder() {
            Some(Ok(holder)) => tool.holder = Some(holder.name),
            Some(Err(why)) => return Err(format!("Tool {}: {why}", tool.number)),
            None => {}
        }
        tool.check()?;
        Ok(tool)
    }

    /// A turning tool's or boring bar's insert and holder (mitcad#2502),
    /// with the shape whose nose radius is the insert code's corner radius
    /// when none is typed. A typed nose radius stays whatever the code.
    fn resolve_insert(
        &self,
        params: &Parameters,
        shape: ToolKind,
    ) -> Result<(ToolKind, Option<engine::turning::InsertGeometry>), String> {
        use engine::turning::{InsertGeometry, TypedInsert};
        let Some(input) = self.insert.as_ref().filter(|i| !i.is_empty()) else {
            return Ok((shape, None));
        };
        let (typed_radius, boring) = match &self.shape {
            ToolShapeInput::Turning { nose_radius } => (nose_radius, false),
            ToolShapeInput::Boring { nose_radius } => (nose_radius, true),
            _ => {
                return Err(
                    "Only turning tools and boring bars take an insert and a holder.".to_owned(),
                );
            }
        };
        let angle = |v: &Option<CamValue>| {
            v.as_ref()
                .map(|v| v.evaluate(params, ValueKind::Angle))
                .transpose()
        };
        let nose_radius = typed_radius
            .as_ref()
            .map(|v| v.evaluate(params, ValueKind::Length))
            .transpose()?;
        let typed = TypedInsert {
            tip_angle: angle(&input.tip_angle)?,
            approach_angle: angle(&input.approach_angle)?,
            hand: input.hand,
            nose_radius,
        };
        let read = InsertGeometry::read(
            input.insert.as_deref().unwrap_or_default(),
            input.holder.as_deref().unwrap_or_default(),
            typed,
        )?;
        if let Some(holder) = &read.holder
            && holder.bar
            && !boring
        {
            return Err(format!(
                "{} is a boring bar's code: a turning tool needs a holder's code, like PCLNR 2525 M12.",
                holder.text
            ));
        }
        // The insert code's corner radius when none is typed.
        let shape = match (nose_radius, read.code_nose_radius()) {
            (None, Some(r)) if boring => ToolKind::Boring { nose_radius: r },
            (None, Some(r)) => ToolKind::Turning { nose_radius: r },
            _ => shape,
        };
        Ok((shape, Some(read.geometry)))
    }
}

// Posts of the user's own and the program last posted (mitcad#2838).

/// A post of the user's own the design keeps: its id and the post as its
/// file holds it ([`engine::my_post::MyPost`]). Kept as it was read, so
/// that a design with a post a newer MitCad wrote still opens; the post is
/// read when it writes, and refused in words when it cannot be.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DesignPost {
    pub id: String,
    pub post: serde_json::Value,
}

impl DesignPost {
    /// The post, read and checked.
    pub fn read(&self) -> Result<engine::MyPost, String> {
        engine::MyPost::parse(&self.post)
    }
}

/// A holder of the user's own the design keeps (TL6b): its id and the
/// holder as its file holds it, kept as it was read (a newer MitCad's
/// still opens); read when a tool's holder names it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DesignHolder {
    pub id: String,
    pub holder: serde_json::Value,
}

impl DesignHolder {
    /// The holder, read and checked.
    pub fn read(&self) -> Result<library::HolderFile, String> {
        library::HolderFile::parse(&self.holder)
    }
}

/// The program a setup was last posted to a file as, and what it was
/// posted from: Post Process compares a repeat post with it before
/// writing (mitcad#2838).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PostBaseline {
    /// The setup's id.
    pub setup: u32,
    /// The day it was written (`2026-12-01`), as the application gives it.
    #[serde(default)]
    pub date: String,
    /// The MitCad that wrote it.
    #[serde(default)]
    pub mitcad: String,
    /// The dialect or the post of the user's own (`my:<id>`) it was written
    /// in, and the units.
    pub dialect: String,
    pub units: engine::Units,
    /// The fingerprint of the computed program it was written from: the
    /// toolpaths with their tools, speeds and the setup's program data.
    pub program: String,
    /// The fingerprint of the posting choices: the dialect, the units, the
    /// setup's post settings and a post of the user's own with its
    /// version.
    pub choices: String,
    /// Its text; none when it was too long to keep ([`MAX_BASELINE`]),
    /// `text_hash` then tells a change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    pub text_hash: String,
    pub lines: usize,
    /// The program's code (SS1d) as it was written; none on a lathe and
    /// in a record from before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// The name of the file it was written to (no folder), when the
    /// application gave it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

/// The longest program text a design keeps to compare with (bytes); a
/// longer one is kept by its fingerprint only.
pub const MAX_BASELINE: usize = 2 << 20;

/// What `cam_post` gives to record when its program is written to a file
/// (`cam_post_record`), with the text written and the day.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PostRecord {
    pub dialect: String,
    pub units: engine::Units,
    pub program: String,
    pub choices: String,
    #[serde(default)]
    pub mitcad: String,
    pub text: String,
    /// The day it was written (`2026-12-01`).
    #[serde(default)]
    pub date: String,
    /// The program's code, as `cam_post`'s `record` gives it (SS1d).
    #[serde(default)]
    pub code: Option<String>,
    /// The name of the file written (no folder), for the setup sheet.
    #[serde(default)]
    pub file: Option<String>,
}

#[cfg(test)]
#[path = "tool_kinds_tests.rs"]
mod tool_kinds_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// An operation with the values of each of its parts, each `gap + 1`
    /// (every kind's: `core/model-tests/cam`, `out_of_date_6617_tests`).
    fn every_value() -> CamOperation {
        let v = "gap + 1";
        serde_json::from_value(json!({
            "id": 2, "name": "Raster", "tool": 1,
            "kind": {"type": "raster_finish", "angle": v, "slope": v},
            "depths": {"top": v, "bottom": v, "step_down": v},
            "heights": {"clearance": v, "retract": v, "feed": v},
            "cutting": {"spindle_rpm": v, "feed": v, "plunge_feed": v, "ramp_feed": v},
            "stepover": v, "stock_to_leave": v,
            "entry": {"kind": "helix", "radius": v, "angle": v},
            "tabs": {"spacing": v, "width": v, "height": v},
            "lead": {"radius": v, "linear": v},
            "lead_out": {"radius": v, "linear": v},
            "finishing_passes": {"count": 2, "stepover": v},
            "finish_feedrate": v, "finishing_overlap": v, "slot_feedrate": v,
            "contour_ramp": {"angle": v, "max_stepdown": v, "feed": v},
            "inputs": [{"kind": "text", "text": {"words": "A", "height": v, "angle": v},
                        "at": {"point": [0, 0, 0]}}]
        }))
        .unwrap()
    }

    #[test]
    fn values_mut_lists_what_values_lists() {
        let mut op = every_value();
        let kinds: Vec<ValueKind> = op.values().into_iter().map(|(_, k)| k).collect();
        let kinds_mut: Vec<ValueKind> = op.values_mut().into_iter().map(|(_, k)| k).collect();
        assert_eq!(kinds.len(), 32);
        assert_eq!(kinds, kinds_mut);
        // Waterline Finishing's Ramp (mitcad#6016), in place of the
        // raster's two angles.
        let v = "gap + 1";
        op.kind = serde_json::from_value(json!({
            "type": "waterline_finish", "slope": v,
            "ramp": {"angle": v, "max_stepdown": v, "feed": v}
        }))
        .unwrap();
        let kinds: Vec<ValueKind> = op.values().into_iter().map(|(_, k)| k).collect();
        let kinds_mut: Vec<ValueKind> = op.values_mut().into_iter().map(|(_, k)| k).collect();
        assert_eq!(kinds.len(), 34);
        assert_eq!(kinds, kinds_mut);
        // A Helical Bore's (mitcad#6014).
        op.kind = serde_json::from_value(json!({
            "type": "helical_bore", "pitch": 1, "angle": 2,
            "finish": {"stock": 3, "feed": 4},
            "holes": {"mode": "diameter_range", "min": 5, "max": 6}
        }))
        .unwrap();
        let kinds: Vec<ValueKind> = op.values().into_iter().map(|(_, k)| k).collect();
        let kinds_mut: Vec<ValueKind> = op.values_mut().into_iter().map(|(_, k)| k).collect();
        assert_eq!(kinds.len(), 36);
        assert_eq!(kinds, kinds_mut);
        // Round Finishing's own values (mitcad#6017).
        op.kind = serde_json::from_value(json!({
            "type": "round_finish", "stepover_radius": "gap + 1", "slope": "gap + 1"
        }))
        .unwrap();
        let kinds: Vec<ValueKind> = op.values().into_iter().map(|(_, k)| k).collect();
        let kinds_mut: Vec<ValueKind> = op.values_mut().into_iter().map(|(_, k)| k).collect();
        assert_eq!(kinds.len(), 32);
        assert_eq!(kinds, kinds_mut);
        let mut setup: CamSetup = serde_json::from_value(json!({
            "id": 1, "name": "Setup 1", "safe_height": "gap + 1",
            "stock": {"kind": "around_bodies", "side": "gap", "top": "gap", "bottom": "gap"},
            "patterns": [{"operations": [2],
                          "kind": {"type": "grid", "spacing": "gap", "spacing2": "gap"}}]
        }))
        .unwrap();
        let kinds: Vec<ValueKind> = setup.values().into_iter().map(|(_, k)| k).collect();
        let kinds_mut: Vec<ValueKind> = setup.values_mut().into_iter().map(|(_, k)| k).collect();
        assert_eq!(kinds.len(), 6);
        assert_eq!(kinds, kinds_mut);
    }

    #[test]
    fn a_rename_rewrites_every_value_and_the_users_are_named() {
        let mut setup: CamSetup = serde_json::from_value(json!({
            "id": 1, "name": "Setup 1", "safe_height": 15,
            "stock": {"kind": "around_bodies", "top": "gaps * 2"}
        }))
        .unwrap();
        setup.operations.push(every_value());
        let mut cam = CamState {
            setups: vec![setup],
            ..CamState::default()
        };
        assert_eq!(cam.parameter_names(), ["gaps", "gap"]);
        assert_eq!(
            cam.parameter_users("gap"),
            ["the CAM operation Raster of Setup 1"]
        );
        assert_eq!(cam.parameter_users("gaps"), ["the CAM setup Setup 1"]);
        assert!(cam.parameter_users("gip").is_empty());

        cam.rename_parameter("gap", "gip");
        let op = &cam.setups[0].operations[0];
        for (value, _) in op.values() {
            assert_eq!(value, &CamValue::Expression("gip + 1".to_owned()));
        }
        // Another parameter whose name starts the same stays.
        assert_eq!(
            cam.setups[0].values()[2].0,
            &CamValue::Expression("gaps * 2".to_owned())
        );
        assert_eq!(cam.setups[0].safe_height, CamValue::Number(15.0));
        assert!(cam.parameter_users("gap").is_empty());
    }
}

#[cfg(any(test, feature = "testing"))]
thread_local! {
    static OPERATIONS_COMPUTED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Counts an operation's toolpath computed on this thread (tests: what
/// Generate computes again, S4b).
#[cfg(any(test, feature = "testing"))]
#[doc(hidden)]
pub fn count_operation_computed() {
    OPERATIONS_COMPUTED.with(|n| n.set(n.get() + 1));
}

/// The operations' toolpaths computed on this thread so far (tests only).
#[cfg(any(test, feature = "testing"))]
#[doc(hidden)]
pub fn operations_computed_on_this_thread() -> u64 {
    OPERATIONS_COMPUTED.with(std::cell::Cell::get)
}

#[cfg(any(test, feature = "testing"))]
thread_local! {
    static PLANNED_INSIDE: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Counts an Adaptive Clearing's area planned from a way down inside it on
/// this thread (tests: none where it is cleared from outside the stock).
#[cfg(any(test, feature = "testing"))]
#[doc(hidden)]
pub fn count_planned_inside() {
    PLANNED_INSIDE.with(|n| n.set(n.get() + 1));
}

/// The areas planned so on this thread so far (tests only).
#[cfg(any(test, feature = "testing"))]
#[doc(hidden)]
pub fn planned_inside_on_this_thread() -> u64 {
    PLANNED_INSIDE.with(std::cell::Cell::get)
}
