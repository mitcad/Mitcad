// SPDX-License-Identifier: MIT
//! The BUILD tab's planning (mitcad#375; `reference/build.md`, "BUILD: profile
//! assemblies"), a crate of its own above `mitcad-model` (mitcad#777):
//! placing, editing, connecting, panels and removing (`place.rs`,
//! `connect.rs`), timber members, joinery, spacing sets, frames and
//! fasteners, the junctions where profiles meet (`junctions.rs`) and the
//! cut list (`cut_list.rs`).
//!
//! What the design file keeps of BUILD (the sources, the records on
//! components, the libraries' `build` blocks) stays in the model
//! (`mitcad_model::build`) and is re-exported here, so that this crate is
//! the whole of BUILD for its users. The document's BUILD methods are
//! extension traits of [`Document`](mitcad_model::Document): import the
//! [`prelude`] to call them.

// The mount plan's answer is one `json!` object of many fields.
#![recursion_limit = "256"]

mod connect;
mod cut_list;
mod junctions;
pub(crate) mod parts;
pub(crate) mod place;
pub(crate) mod tilt;
// Timber construction (mitcad#478).
pub(crate) mod joinery;
pub(crate) mod spacing;
pub(crate) mod timber;
pub(crate) mod wood;
// Profiled boards (mitcad#477).
pub(crate) mod profiled;
// Timber frames (mitcad#479).
pub(crate) mod frames;
// Fasteners chosen and swapped (mitcad#497).
pub(crate) mod swap;
// The middle of a free stretch of a side (mitcad#1401).
pub(crate) mod gap;
// Members along an edge (mitcad#1814).
pub(crate) mod edge;
// Side snaps in line with the frame's other profiles (mitcad#1886).
pub(crate) mod lineup;
// Ends that meet and their shared miter (mitcad#1940).
pub(crate) mod end_meets;
// Profiles along sketch lines (mitcad#1965).
pub(crate) mod lines;
// A carriage's travel limits (mitcad#2088).
pub(crate) mod travel;
// Joint conditions of profiles along sketch lines (mitcad#2200).
pub(crate) mod conditions;
// Profiles in parallel (mitcad#2201).
pub(crate) mod parallel;
// End caps of profiles (mitcad#2243).
pub(crate) mod end_cap;
// Panel joints: a panel's edge in a dado, rabbet or groove (mitcad#2604).
pub(crate) mod panel_joint;
// Sheets in the cut list, wood grain (mitcad#2604).
pub(crate) mod wood_list;
// Mount Component: any component on a profile, its holes cut into the
// profile (mitcad#4345).
pub(crate) mod mount;
// A mount dissolved into separate features (mitcad#4578).
pub(crate) mod mount_dissolve;
// What a mount's timeline cell holds: its component's setup, a copy's
// features (mitcad#4578).
pub(crate) mod mount_cell;
// The mounts of one operation: a Count set, a pattern's copies, one panel's
// series (mitcad#7328).
pub(crate) mod mount_sets;
// A shaft mounted into a hole (mitcad#4605).
pub(crate) mod mount_shaft;
// Mount Component on any flat face (mitcad#6892).
pub(crate) mod mount_face;
// A frame along sketch lines (mitcad#5579).
pub(crate) mod line_frame;
// The room between a connector's fasteners (mitcad#3655).
pub(crate) mod clearance;
// The profiles that touch a side without standing on its slot (mitcad#7303).
pub(crate) mod touching;
// Ways of joining profiles as real library parts (mitcad#7472).
pub(crate) mod connection;
// Threads on a core bore that is as wide as their drill (mitcad#8176).
pub(crate) mod bore_thread;
// Where a profile's holes are, for the cut list (mitcad#7472).
pub(crate) mod holes;
// Placed profiles made from another part in their places (mitcad#7465).
pub(crate) mod part_swap;
pub use part_swap::{EditedPart, PartsEdited, Unmatched, replace_build_part};
// Where a placed part's axis is (mitcad#7465).
pub use place::{PlacedAxis, placed_axis};

// Piping: the choices, placing and editing, and what goes with a flange or
// a weld (mitcad#7161).
pub(crate) mod piping;
pub(crate) mod piping_cell;
pub mod piping_choice;
pub(crate) mod piping_set;
// Profiles along sketch lines joined to ones placed earlier (mitcad#7751).
pub(crate) mod line_join;

// The Build operations of a design, and deleting a set of components,
// bodies, features and operations at once (mitcad#7845).
pub(crate) mod deletion;
pub(crate) mod operations;
// Base plates, end plates, splice plates and gussets (mitcad#7286).
pub(crate) mod frame_plate;
// Ends coped to the members they meet (mitcad#7286).
pub(crate) mod cope;
// All the welds of a frame at once (mitcad#7286).
pub(crate) mod frame_welds;
// Ends trimmed to a face (mitcad#8196).
pub(crate) mod trim;

// What the design file keeps of BUILD: the sources, the records and the
// libraries' `build` blocks (mitcad#777).
pub use mitcad_model::build::*;
// The vector helpers, part facts and value reading BUILD planning shares
// with the model, under the module name the planning code uses (mitcad#811).
use mitcad_model::internal::build as geometry;

pub use connect::{CONNECT_RULE, ConnectInput, ConnectRule, PanelInput, RemoveResult, SlotChoice};
pub use cut_list::{
    BoardColumns, CutList, CutListOptions, CutRow, MachiningItem, PlateRow, StockEntry,
    TimberColumns, TimberTotals,
};
pub use frames::{FrameInput, FrameKind, Opening, OpeningOffset, RoofKind};
pub use joinery::JointInput;
pub use junctions::{Junction, JunctionSide};
pub use place::{
    BindInput, EditAt, EditInput, EndCutInput, EndFrom, EndsInput, LengthInput, MitreCut,
    MitreInput, OwnMachining, PartInput, PlaceAt, PlaceInput, PlaceKind, Placed,
};
pub use spacing::{SpacingInput, SpacingMode};
pub use swap::{SwapInput, Swapped};
pub use timber::{Lie, PointTo};
pub use wood::EndInput;
// Members along an edge (mitcad#1814).
pub use edge::{AlongEdge, AlongEdit, AlongPart, along_of};
// A side placement's offset from its reference (mitcad#1885).
pub use place::side_offset;
// The ends that offset's `from` names (mitcad#6293).
pub use place::side_from_ends;
// A part's offset off the plane or face it is on (mitcad#2046).
pub use place::ground_offset;
// Ends that meet and their shared miter (mitcad#1940).
pub use end_meets::{EndMeet, EndMeetsBuild, NEAR, PartEnd};
// Profiles along sketch lines (mitcad#1965).
pub use edge::{Align, AlongLine};
pub use lines::{AlongLines, LineMember, LinePlan, LinesBuild};
// A carriage's travel limits (mitcad#2088).
pub use travel::{TravelInput, TravelNow, travel_of};
// Joint conditions of profiles along sketch lines (mitcad#2200).
pub use conditions::{
    Condition, Corners, JointEdit, JointKind, JointNow, LineEnd, LineJoint, LineMemberEnds,
};
// Profiles in parallel (mitcad#2201).
pub use parallel::{Across, MatchLength, ParallelPart, parallel_of};
// End caps of profiles (mitcad#2243).
pub use end_cap::{CapAt, CapInfo, CapMade, EndCapBuild, EndCapInput};
// Panel joints (mitcad#2604).
pub use panel_joint::{Growth, PanelJointBuild, PanelJointInput, PanelJointKind, PanelJointPlan};
// Sheets in the cut list, wood grain (mitcad#2604).
pub use wood_list::{BOARD_FEET_PER_CUBIC_METRE, Grain, SheetRow, grain_of};
// Mount Component (mitcad#4345).
pub use mount::{
    BuildMountHole, BuildMountInput, BuildMountPlan, HardwareInput, HoleDepth, MountBuild, Mounted,
    OutOfDate, PARTS_LIBRARY, PARTS_URL, ProfileHole, ProfileHoleInput, RepeatInput, SCREW_LENGTHS,
    Screw, plan_json as mount_plan_json, screw_length, screw_size_for,
};
// Mount Component's Rivet nut holes (mitcad#4373).
pub use mount::{MountRivetNut, RivetNutInput};
pub use mount::{MountSetupPicks, plan_move as mount_plan_move};
// A mount dissolved (mitcad#4578).
pub use mount_dissolve::{MountDissolveBuild, MountDissolved};
// The mounts of one operation, and one taken out of it (mitcad#7328).
pub use mount_dissolve::{MountTakenOut, MountsAsked};
pub use mount_sets::{MountOperation, MountOperationKind, mount_operation, mount_operations};
// What a mount's timeline cell holds (mitcad#4578).
pub use mount_cell::{MountFold, mount_folds};
// Mount Component on any flat face (mitcad#6892).
pub use mount::MountOn;
pub use mount_face::{
    ExistingHole, FaceMount, HoleHome, HoleMatch, HolesIn, MACHINED_BY_POLICY, MeasureFrom,
    MountCenter, MountTarget, PlacedEdge,
};
// The places of a repeat's copies, for Mount Component's preview (mitcad#4606).
pub use mount::repeat_plans as mount_repeat_plans;
// A shaft mounted into a hole (mitcad#4605).
pub use mount_shaft::{
    BuildMountShaftInput, MountShaftBuild, SHAFT_CLEARANCE, SHAFT_KIND, ShaftHoleInput, ShaftJoint,
    ShaftPlan, is_shaft_mount, shaft_plan_json, shaft_plan_move,
};
// A frame along sketch lines (mitcad#5579).
pub use line_frame::{LINE_MEMBER, LineFrameBuild, LinesFrame, LinesFrameDef};
// Members placed earlier that new ones along sketch lines join (mitcad#7751).
pub use line_join::ExistingMember;
// The room between a connector's fasteners (mitcad#3655).
pub use clearance::{Aside, CLEARANCE, ClashWith, ClearanceBuild, FastenerClash};
// Frame plates, copes and a frame's welds (mitcad#7286).
pub use cope::{CopeBuild, CopeNote};
pub use frame_plate::{
    FramePlateBuild, FramePlateInput, FramePlateMade, FramePlatePlan, FramePlatesMade, PlateSpot,
};
pub use frame_welds::{
    FrameWeld, FrameWeldInput, FrameWeldPlan, FrameWeldsBuild, FrameWeldsMade, NoFrameWeld,
};

// Ends trimmed to a face (mitcad#8196).
pub use trim::{TrimAt, TrimBuild, TrimInput, TrimNow, TrimPlan, TrimRefusal, Trimmed};

// Ways of joining profiles (mitcad#7472).
pub use connection::{ConnectionBuild, ConnectionInput, ConnectionPlan, PlannedHole};
pub use holes::{AtEnd, EndCode, HolePlace, PartHole, code_of, hole_place, part_holes};

// The document's BUILD methods (mitcad#777).
pub use connect::{ConnectBuild, SetMembersBuild};
pub use cut_list::CutListBuild;
pub use frames::FramesBuild;
pub use joinery::JoineryBuild;
pub use junctions::{JunctionCutsBuild, JunctionsBuild};
pub use parts::{LibraryPartsBuild, PartsBuild};
pub use place::{EditBuild, PlaceBuild};
pub use spacing::SpacingBuild;
pub use swap::SwapBuild;
pub use wood::{Members, WoodBuild};

/// The document's BUILD methods are extension traits (mitcad#777), so that
/// BUILD planning can live in a crate above the model: import the public
/// ones (`use mitcad_model_build::prelude::*`) to call `build_place`,
/// `part_info`, `build_junctions` and the others on a
/// [`Document`](mitcad_model::Document).
pub mod prelude {
    pub use super::connect::ConnectBuild;
    pub(crate) use super::connect::ConnectCrateOps;
    pub use super::connect::SetMembersBuild;
    pub use super::cut_list::CutListBuild;
    pub use super::frames::FramesBuild;
    pub(crate) use super::frames::FramesCrateOps;
    pub use super::joinery::JoineryBuild;
    pub(crate) use super::joinery::JoineryCrateOps;
    pub use super::junctions::JunctionCutsBuild;
    pub(crate) use super::junctions::JunctionCutsCrateOps;
    pub use super::junctions::JunctionsBuild;
    pub use super::parts::LibraryPartsBuild;
    pub use super::parts::PartsBuild;
    pub use super::place::EditBuild;
    pub use super::place::PlaceBuild;
    pub(crate) use super::place::PlaceCrateOps;
    pub use super::spacing::SpacingBuild;
    pub(crate) use super::spacing::SpacingCrateOps;
    pub use super::swap::SwapBuild;
    pub(crate) use super::swap::SwapCrateOps;
    pub(crate) use super::tilt::{BoundNormalCrateOps, RetiltCrateOps};
    pub(crate) use super::timber::{
        BetweenCrateOps, EditPointsCrateOps, FaceSheetCrateOps, PointsCrateOps,
    };
    pub use super::wood::WoodBuild;
    pub(crate) use super::wood::WoodCrateOps;
    // Members along an edge (mitcad#1814).
    pub(crate) use super::edge::{AlongCrateOps, AlongEditCrateOps};
    // Ends that meet (mitcad#1940).
    pub use super::end_meets::EndMeetsBuild;
    // Profiles along sketch lines (mitcad#1965).
    pub use super::lines::LinesBuild;
    // End caps (mitcad#2243).
    pub use super::end_cap::EndCapBuild;
    // Panel joints (mitcad#2604).
    pub use super::panel_joint::PanelJointBuild;
    // Mount Component (mitcad#4345).
    pub use super::mount::MountBuild;
    // A mount dissolved (mitcad#4578).
    pub use super::mount_dissolve::MountDissolveBuild;
    // A shaft mounted into a hole (mitcad#4605).
    pub use super::mount_shaft::MountShaftBuild;
    // A frame along sketch lines (mitcad#5579).
    pub use super::line_frame::LineFrameBuild;
    pub(crate) use super::line_frame::LineFrameCrateOps;
    // The room between a connector's fasteners (mitcad#3655).
    pub use super::clearance::ClearanceBuild;
    // Piping (mitcad#7161).
    pub use super::piping::PipingBuild;
    pub(crate) use super::piping_set::PipingSetOps;
    // Ways of joining profiles (mitcad#7472).
    pub use super::connection::ConnectionBuild;
    // The Build operations and deleting several things at once (mitcad#7845).
    pub use super::deletion::DeletionBuild;
    pub use super::operations::OperationsBuild;
    // Frame plates, copes and a frame's welds (mitcad#7286).
    pub use super::cope::CopeBuild;
    pub use super::frame_plate::FramePlateBuild;
    pub use super::frame_welds::FrameWeldsBuild;
    // Ends trimmed to a face (mitcad#8196).
    pub use super::trim::TrimBuild;
}

// The Build operations and deleting several things at once (mitcad#7845).
pub use deletion::{
    Along, AlongItem, DeleteItem, DeleteSetPlan, DeletionBuild, GoingItem, KeptItem, KeptWhy,
    StaysItem,
};
pub use operations::{BuildOperation, OperationAt, OperationKind, OperationsBuild};

// Piping (mitcad#7161).
pub use piping::{
    NextEnd, PipingEdit, PipingEdited, PipingInput, PipingInsert, PipingNow, PipingPlaced,
    PipingPlan, Run, SetItem, allowed_angle, base_angle,
};
pub use piping_cell::{PipingCell, PipingFastener, piping_cells, piping_remove};

/// Items other Mitcad crates use; not part of this crate's API.
///
/// The JSON api (`mitcad-model-api`) and the BUILD test crates read the
/// plans BUILD works out before it changes the design, and a few of its
/// helpers (mitcad#811). BUILD's vector helpers and part facts are the
/// model's: `mitcad_model::internal::build`.
pub mod internal {
    pub use crate::connect::{ConnectPlan, Hole, PanelBound, PanelPlan, Piece};
    pub use crate::frames::Framed;
    pub use crate::joinery::CutPlan;
    pub use crate::parts::{
        SourceOptionValues, source_option_values, source_state, source_state_with_options,
    };
    pub use crate::place::{
        Closing, EndPlan, JointPlan, LengthPlan, Plan, SidePlan, SourceUse, Spot, Target,
        bounds_of, corner_shift,
    };
    pub use crate::spacing::SetPlan;
    pub use crate::timber::Between;
    pub use crate::wood::{
        Fastening, Member, WoodPlan, WoodSize, shaft_axis_is_aligned, wood_json,
    };
    // The middle of a free stretch of a side (mitcad#1401).
    pub use crate::gap::{Boundary, SideGap, Standing};
    // Side snaps in line with other profiles (mitcad#1886).
    pub use crate::lineup::LineUp;
    // End caps (mitcad#2243).
    pub use crate::end_cap::{CapPlan, CapRefusal, plate_outline};
    // Named by the tests of the planning alone, which are in another crate
    // (`core/model-tests/build-timber/src/planning_tests/`): this one has no
    // test binary (mitcad#831).
    pub use crate::frame_plate::spaced;
    pub use crate::mount_face::{Pose, Spots, poses};
    pub use crate::part_swap::numeric_tail;
    pub use crate::piping::turned;
    pub use crate::piping_set::{screw_for, thread_for};
    pub use crate::touching::{along_side, footprint};
}
