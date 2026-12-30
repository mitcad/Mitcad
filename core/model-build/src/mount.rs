// SPDX-License-Identifier: MIT
//! Mount Component (mitcad#4345; `reference/linked-designs.md`, "Mount Component"): any
//! component of the design (a bracket, a motor, a plate, one fetched from
//! the web) put on a profile's side by its mount setup (its `face` frame
//! and `hole` frames with their diameters, `mitcad_model`'s
//! `mount_setup.rs`), its holes cut into the profile and, optionally,
//! library screws put in them.
//!
//! The result is an ordinary assembly:
//!
//! - the component's occurrence, placed by a slider joint between its face
//!   frame and the profile's side, its slide bound to where it is measured
//!   from (end A, end B or the middle and an offset) as Build's side
//!   placements are, so that `build_edit` and the assembly tools both edit
//!   it; an offset across the side, Rotate in quarter turns and Flip (end
//!   for end along the profile);
//! - per hole, in the profile's component, a construction point linked to
//!   the centre of the component's hole frame (its `datum_links`) and a
//!   Hole placed `At` that point on the profile's side frame, so that it
//!   starts on the profile's face, square to it, and follows the component
//!   when it moves (K2). Timeline order: the joint, the linked points, the
//!   holes;
//! - optionally the screws (ISO 4762, 4017 or 10642), a washer under each
//!   head and a nut behind a hole drilled through, or a slot nut in the
//!   slot, as library parts on the hole frames.
//!
//! On a profile without a slot under its holes (a tube), the hole kind
//! Rivet nut (mitcad#4373) puts a blind rivet nut in each hole: the hole is
//! the rivet nut's mounting hole through the profile's first wall (its
//! Hole names `rivet_nut`), the wall measured under the hole chooses the
//! grip (refused in words when no grip holds it), the rivet nut of
//! MitCad's component library sits in the hole by its `seat` frame, and the
//! component lies on the rivet nuts' heads, so that a screw goes through
//! the component and the head into the nut.
//!
//! The component's Build record (role `mounted`) keeps what the mount made
//! in `adds` (the linked points, the holes, the hardware), as connectors
//! keep theirs, and how it was mounted in `mount`, so that Remove takes
//! them with it, the Cut List reads the holes, Replace and a repeat mount
//! again (`build_mount_again`).
//!
//! On any flat face of a solid body (mitcad#6892) the component is placed by
//! `mount_face.rs` instead, with a rigid joint; its holes are made as on a
//! profile, in the component clicked or as cuts of the assembly.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{FRAC_PI_2, PI};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::connect::{
    Hardware, Held, HostSlot, Piece, bears_along_z, holds, host_slots, make_piece, over_slot,
    own_hold,
};
use crate::geometry::{add, dot, inverse, norm, parts, scale, sub};
use crate::mount_face::{
    ExistingHole, FaceMount, HoleHome, HolesIn, MeasureFrom, MountCenter, MountTarget, Mounting,
    copies_run, copy_on_face, face_mount_json, hole_home, hole_under, holes_middle, landing_face,
    plan_on_face, record_on_face,
};
use crate::parallel::negated;
use crate::place::{
    PartInput, PlaceAt, Placed, SourceUse, Target, add_feature, from_ends_of, offset_of,
    reach_along_x, refuse, slide_of, slide_value_of, value_in,
};
use crate::prelude::*;
use crate::{BuildItem, BuildRecord, BuildRole, SideFrom};
use mitcad_model::expr::Unit;
use mitcad_model::features::hole_sizes;
use mitcad_model::features::hole_sizes::{RivetNut, RivetNutGrip, RivetNutHead, RivetNutMaterial};
use mitcad_model::features::joint::MountKind;
use mitcad_model::features::thread_table::ThreadStandard;
use mitcad_model::features::{
    FeatureDef, FrameOverride, GeomRef, JointDef, JointOrigin, OccurrencePath, ValueInput,
};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::joints::{JointKind, Motion, SlideAxis};
use mitcad_model::kernel::{BoundingBox, Kernel};
use mitcad_model::notice::{FeatureError, NoticePlace};
use mitcad_model::standards_region::StandardsRegion;
use mitcad_model::transform::Transform;
use mitcad_model::{DocState, Document, FaceFit, FaceHole, ModelError};

/// The fasteners' library when `hardware` names none: MitCad's component
/// library (`docs/libraries.md`, "MitCad's component library").
pub const PARTS_LIBRARY: &str = "mitcad-parts";
pub const PARTS_URL: &str = "https://github.com/mitcad/parts.git";

/// How deep a hole's thread engages at least, in the screw's diameters.
const ENGAGEMENT: f64 = 1.5;

/// The refusal of a mount with a hole past an end of its profile
/// (mitcad#7311); [`copy_refusal`] words it for a repeat's copy.
const PAST_END: &str =
    "a hole of the component lies past an end of the profile: choose another Offset";

/// The lengths screws are made in (ISO 4762's preferred lengths, which
/// ISO 4017 and ISO 10642 share), mm: the screw's length is the next one
/// up from what it needs.
pub const SCREW_LENGTHS: [f64; 36] = [
    2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 16.0, 20.0, 25.0, 30.0, 35.0, 40.0, 45.0, 50.0, 55.0,
    60.0, 65.0, 70.0, 80.0, 90.0, 100.0, 110.0, 120.0, 130.0, 140.0, 150.0, 160.0, 180.0, 200.0,
    220.0, 240.0, 260.0, 280.0, 300.0,
];

/// ISO 7089's washer thickness by thread size, mm.
const WASHERS: [(&str, f64); 12] = [
    ("M2", 0.3),
    ("M2.5", 0.5),
    ("M3", 0.5),
    ("M4", 0.8),
    ("M5", 1.0),
    ("M6", 1.6),
    ("M8", 1.6),
    ("M10", 2.0),
    ("M12", 2.5),
    ("M16", 3.0),
    ("M20", 3.0),
    ("M24", 4.0),
];

// Inputs.

/// What the profile gets at each of the component's holes (an extensible
/// list, K5): nothing, a drilled hole, a tapped hole, a slot nut in the
/// slot under the hole (no hole), or a blind rivet nut in a hole through
/// the first wall of a profile without a slot there (a tube, mitcad#4373).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileHole {
    None,
    Drill,
    Tapped,
    SlotNut,
    RivetNut,
}

impl ProfileHole {
    pub const ALL: [Self; 5] = [
        Self::None,
        Self::Drill,
        Self::Tapped,
        Self::SlotNut,
        Self::RivetNut,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Drill => "drill",
            Self::Tapped => "tapped",
            Self::SlotNut => "slot_nut",
            Self::RivetNut => "rivet_nut",
        }
    }
}

/// The rivet nuts of Rivet nut holes (mitcad#4373): their size (the screw
/// size the component's hole is a clearance of when left out), head and
/// material (the library rows).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RivetNutInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
    #[serde(default)]
    pub head: RivetNutHead,
    #[serde(default)]
    pub material: RivetNutMaterial,
}

/// How deep a drilled or tapped hole goes into the profile: through its
/// first wall (to where the hole's axis first leaves the profile's
/// material), through the whole profile, or a distance.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HoleDepth {
    #[default]
    FirstWall,
    Through,
    Distance,
}

/// The profile's holes: their kind (Slot nut over a slot, else Drill when
/// left out), a drilled hole's diameter (the ISO 273 clearance of the
/// component's hole's screw size when left out), a tapped hole's thread
/// (that size when left out), the depth (a Rivet nut hole always goes
/// through the first wall) and the rivet nuts of Rivet nut holes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileHoleInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<ProfileHole>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diameter: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<String>,
    #[serde(default)]
    pub depth: HoleDepth,
    /// With `depth` `distance`, mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distance: Option<f64>,
    /// With `kind` `rivet_nut` (mitcad#4373).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rivet_nut: Option<RivetNutInput>,
}

/// The screw a mount puts in each hole.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Screw {
    /// Hexagon socket head cap screw.
    #[default]
    #[serde(rename = "iso4762")]
    Iso4762,
    /// Hexagon head screw.
    #[serde(rename = "iso4017")]
    Iso4017,
    /// Hexagon socket countersunk head screw (no washer).
    #[serde(rename = "iso10642")]
    Iso10642,
}

impl Screw {
    /// Its component id in MitCad's component library.
    pub fn component(self) -> &'static str {
        match self {
            Self::Iso4762 => "iso4762",
            Self::Iso4017 => "iso4017",
            Self::Iso10642 => "iso10642",
        }
    }
}

/// The mount hardware (optional): the screw, a washer under its head, a
/// nut behind a hole drilled through (for Slot nut holes the slot nut),
/// and the screw's length (chosen when left out); the library, MitCad's
/// component library when left out.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HardwareInput {
    #[serde(default)]
    pub screw: Screw,
    #[serde(default)]
    pub washer: bool,
    #[serde(default)]
    pub nut: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rev: Option<String>,
    /// The slot nut for Slot nut holes: a library part held by its `slot`
    /// frame (the profile system's nut).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_nut: Option<PartInput>,
    /// Another library's screw or washer instead of `screw`'s and ISO
    /// 7089's: taken in the row given (the length chosen is still
    /// reported).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screw_part: Option<PartInput>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub washer_part: Option<PartInput>,
    /// The screws' size (`M10`, mitcad#4533) instead of the one the
    /// component's hole is a clearance of; a `screw_part` is taken in its
    /// row of that size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
}

/// More copies along the profile (K6): `count` in all (the first
/// included), each `distance` further from what `from` names than the one
/// before: towards end B from end A and from the middle, towards end A from
/// end B (a negative distance the other way); each its own component,
/// joint, holes and screws.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepeatInput {
    pub count: u32,
    pub distance: ValueInput,
}

/// The fields of `build_mount` (and of `build_mount_preview`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildMountInput {
    /// The component to mount: a component of the design with its mount
    /// setup (`mount_setup`), by uid or name.
    pub component: String,
    /// The profile's side: `occurrence` the profile's path from the BUILD
    /// host, `geometry` the side's face, `point` the click; `offset` from
    /// `from` along the profile (the component's near face from end A, its
    /// far face from end B, its middle from the profile's middle). Or any
    /// flat face of a solid body (mitcad#6892): `occurrence` its component's
    /// path (empty for the BUILD host's own bodies), `geometry` the face,
    /// `point` the click and `snap` how near it must be to snap, mm.
    pub at: PlaceAt,
    /// The profile's side frame (as `build_mount_preview` names it); found
    /// from `at`'s face and point when left out. A mount keeps it, so that
    /// mounting again does not read the pick again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<String>,
    /// Across the side from its middle, mm, along the side's y.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub across: Option<ValueInput>,
    /// About the side's normal: 0, 90, 180 or 270 degrees (as an angle).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotate: Option<ValueInput>,
    /// End for end along the profile.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip: bool,
    /// The component's face frame; when left out the first one that has
    /// mount holes, else its first one (`Document::mount_frames_used`,
    /// mitcad#6095).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<String>,
    /// Its hole frames used; when left out those of the face used, all of
    /// them when no face frame has any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holes: Option<Vec<String>>,
    #[serde(default)]
    pub hole: ProfileHoleInput,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hardware: Option<HardwareInput>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat: Option<RepeatInput>,
    /// The preview's only (`build_mount_preview`, mitcad#4533): the mount
    /// setup's picks of a component that has none yet, as
    /// `build_mount_setup` takes them; the preview places the component by
    /// the frames they would make. `build_mount` refuses it (the setup is
    /// made first); a component with its setup ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<MountSetupPicks>,
    /// A component mounted already gets a new copy mounted instead
    /// (mitcad#4533: Mount Component's Shift+Mount, its next side): its
    /// occurrence pasted as a new component, which carries its mount setup,
    /// mounted with these fields in the same undo step. A component not
    /// mounted yet is mounted itself.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub copy: bool,
    /// On a flat face (mitcad#6892): `edge1` with `offset1` and `edge2` with
    /// `offset2`, the distances of the middle of the mount holes from two
    /// straight edges, and `angle`, the turn from the face's longest
    /// straight edge; with `center` the offsets are from there, square to
    /// each other. Without edges and `center` the click (`at.point`) is
    /// measured from the two nearest edges; with edges and neither offset
    /// from those (mitcad#7709).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<mitcad_model::features::PlaceAt<ValueInput>>,
    /// Measured from the face's middle, or a round face's centre.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center: Option<MountCenter>,
    /// On holes that are in the face (or a profile's side) already: the
    /// first two fix the component, which follows them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub existing: Option<Vec<ExistingHole>>,
    /// On a flat face: the component stays where the other fields put it and
    /// is measured from another edge (mitcad#7709). Not kept in the record,
    /// which has the edges and the distances that come of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measure_from: Option<MeasureFrom>,
    /// Where the holes go on a component placed more than once that is not
    /// linked; the clicked occurrence only when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holes_in: Option<HolesIn>,
    /// Joins the mount to the operation of this mounted component
    /// (mitcad#7328: what one Mount Component panel mounts one after the
    /// other with Shift+click is one series, `mount_sets.rs`), in the same
    /// undo step. Each mount keeps its own settings. The preview ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub series: Option<String>,
    /// The region whose standards the hardware is named by (mitcad#7938), as
    /// a part's own `standards_region`; the hardware a mount made again had
    /// already keeps its names ([`keep_names`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standards_region: Option<StandardsRegion>,
}

/// The mount setup's picks of `build_mount_preview`'s `setup`
/// (mitcad#4533): the component's flat face and its holes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MountSetupPicks {
    pub face: GeomRef,
    #[serde(default)]
    pub holes: Vec<GeomRef>,
}

// Plans.

/// A hole of the mount planned: the component's hole frame (its joint
/// origin, the occurrences from the component to the frame's component,
/// its name and diameter, where it is in the BUILD host), what the profile
/// gets there and the hardware.
#[derive(Debug, Clone)]
pub struct BuildMountHole {
    pub frame: String,
    pub feature: FeatureUid,
    pub path: Vec<OccurrenceUid>,
    pub diameter: f64,
    pub at: Transform,
    pub kind: ProfileHole,
    /// The screw size the hole's diameter is a clearance of (`M5`).
    pub size: Option<String>,
    /// The profile's hole: its diameter, thread and depth (None: through
    /// the profile); None for no hole (Slot nut, None).
    pub drill: Option<f64>,
    pub thread: Option<String>,
    pub depth: Option<f64>,
    /// The turn about the hole's z that lays a nut along the slot it is
    /// over, None when it is over no slot.
    pub over_slot: Option<f64>,
    pub hardware: Vec<Piece>,
    /// The screw's length, mm.
    pub screw_length: Option<f64>,
    /// A Rivet nut hole's rivet nut (mitcad#4373).
    pub rivet_nut: Option<MountRivetNut>,
    /// Where the hole's axis crosses the profile's faces, mm from the side,
    /// as First wall read them (mitcad#4533; empty for another depth).
    pub crossings: Vec<f64>,
    /// The hole that is there already, when the mount uses it instead of
    /// making its own (mitcad#6892).
    pub existing: Option<FaceHole>,
    /// How it fits the flat face.
    pub fit: FaceFit,
}

/// The rivet nut of a Rivet nut hole planned (mitcad#4373): its size, head
/// and material, the profile's wall measured under the hole and the grip
/// that holds it, the library component and row, and how far a screw
/// reaches from the head's top to the nut's open end.
#[derive(Debug, Clone, PartialEq)]
pub struct MountRivetNut {
    pub size: String,
    pub head: RivetNutHead,
    pub material: RivetNutMaterial,
    pub wall: f64,
    pub grip: RivetNutGrip,
    pub component: &'static str,
    pub row: String,
    pub reach: f64,
}

/// A mount planned against the document as it is.
#[derive(Debug, Clone)]
pub struct BuildMountPlan {
    pub component: ComponentUid,
    pub name: String,
    /// The component's occurrence in the BUILD host the mount places (None:
    /// a new one).
    pub occurrence: Option<OccurrenceUid>,
    pub target: MountTarget,
    pub on: MountOn,
    /// Whose the holes are (mitcad#6892).
    pub home: HoleHome,
    /// On a face of a component with several bodies, the body clicked: the
    /// holes go into it only.
    pub body: Option<mitcad_model::ids::BodyUid>,
    pub face: String,
    pub face_feature: FeatureUid,
    pub face_path: Vec<OccurrenceUid>,
    pub joint: JointDef<ValueInput>,
    pub from: SideFrom,
    pub offset: f64,
    /// Where the component's occurrence goes, in the BUILD host.
    pub placement: Transform,
    pub holes: Vec<BuildMountHole>,
    /// How far the component lies off the profile's side, mm: on the
    /// rivet nuts' heads with Rivet nut holes (mitcad#4373), else 0.
    pub lift: f64,
    pub warnings: Vec<String>,
    /// Why it cannot be mounted there (mitcad#6892), the holes it is about
    /// by their place in `holes`: a preview shows it, a mount is refused.
    pub blocked: Option<(&'static str, Vec<usize>)>,
    /// What the record keeps (`mount`).
    pub record: Value,
    /// The BUILD host's placement in the design.
    pub host: Transform,
}

/// What a component is mounted on (mitcad#6892).
#[derive(Debug, Clone)]
pub enum MountOn {
    /// A profile's side: the profile and its side frame the component lies
    /// on.
    Side(Box<Target>, String),
    /// A flat face.
    Face(Box<FaceMount>),
}

impl BuildMountPlan {
    /// The profile's side frame, on a profile's side.
    pub fn side(&self) -> Option<&str> {
        match &self.on {
            MountOn::Side(_, side) => Some(side),
            MountOn::Face(_) => None,
        }
    }

    pub fn on_face(&self) -> Option<&FaceMount> {
        match &self.on {
            MountOn::Side(..) => None,
            MountOn::Face(face) => Some(face),
        }
    }

    /// The plan, or the refusal of one that cannot be mounted: in words for
    /// a person, with the holes' places and names for agents.
    fn ready(self) -> Result<Self, ModelError> {
        self.refusal().map_or(Ok(self), Err)
    }

    fn refusal(&self) -> Option<ModelError> {
        let (message, holes) = self.blocked.as_ref()?;
        let detail: Vec<String> = holes
            .iter()
            .filter_map(|k| self.holes.get(*k))
            .map(|h| {
                let [x, y, z] = self.host.apply_point(h.at.translation).map(round_mm);
                format!("{} at ({x}, {y}, {z})", h.frame)
            })
            .collect();
        let places = holes
            .iter()
            .filter_map(|k| self.holes.get(*k))
            .map(|h| NoticePlace::Point {
                at: self.host.apply_point(h.at.translation),
            });
        Some(refuse(
            FeatureError::new(*message)
                .with_places(places)
                .with_detail(format!("{message}: {}", detail.join(", ")))
                .text(),
        ))
    }
}

/// The refusal of a mount hole that meets no material of the face.
const OFF_THE_FACE: &str = "a mount hole is past the edge of the face or over an opening in it: \
                            move the component, or set Hole to None";

/// The warning of the same with Hole None.
const OFF_THE_FACE_NONE: &str = "a mount hole is past the edge of the face or over an opening in \
                                 it: no hole is made there";

/// The warning of a hole that breaks through the face's edge.
const BREAKS_EDGE: &str = "a hole breaks through the edge of the face";

/// Why a copy of a set is not mounted: which one, and the reason `inner`
/// (with its places) as the mount alone gives it.
fn copy_refused(copy: u32, inner: &ModelError) -> ModelError {
    let ModelError::Invalid(text) = inner else {
        return refuse(format!("copy {copy} does not fit: {inner}"));
    };
    let inner = FeatureError::from_text(text);
    refuse(
        FeatureError::new(format!("copy {copy} does not fit: {}", inner.message))
            .with_places(inner.places.clone())
            .with_detail(format!("copy {copy}: {}", inner.agent_text()))
            .text(),
    )
}

/// What a mount made.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mounted {
    pub component: ComponentUid,
    pub occurrence: Option<OccurrenceUid>,
    pub joint: Option<FeatureUid>,
    /// The assembly's plane the holes start on, when they are its own
    /// (mitcad#6892).
    pub plane: Option<FeatureUid>,
    pub points: Vec<FeatureUid>,
    pub holes: Vec<FeatureUid>,
    pub hardware: Vec<ComponentUid>,
    pub warnings: Vec<String>,
    /// A repeat's copies (mitcad#4345, K6), the first the answer's own.
    pub copies: Vec<ComponentUid>,
}

impl From<&Mounted> for Placed {
    fn from(m: &Mounted) -> Self {
        let mut adds: Vec<BuildItem> = m
            .plane
            .iter()
            .chain(&m.points)
            .chain(&m.holes)
            .map(|f| BuildItem::Feature(*f))
            .collect();
        adds.extend(m.hardware.iter().map(|c| BuildItem::Component(*c)));
        Placed {
            component: Some(m.component),
            occurrence: m.occurrence,
            joint: m.joint,
            adds,
            warnings: m.warnings.clone(),
            place: "side",
            set: m.copies.clone(),
            ..Placed::default()
        }
    }
}

/// A mount whose holes do not follow its component (a later timeline step
/// moved it): its component and how far its holes are off, mm.
#[derive(Debug, Clone, PartialEq)]
pub struct OutOfDate {
    pub component: ComponentUid,
    pub off: f64,
}

/// The screw size whose ISO 273 clearance hole is `diameter` (within its
/// fine to coarse fits), the nearest to its normal fit; else the largest
/// size thinner than the hole.
pub fn screw_size_for(diameter: f64) -> Option<&'static hole_sizes::ScrewSize> {
    const SLACK: f64 = 0.05;
    let fits = hole_sizes::sizes()
        .iter()
        .filter(|s| diameter >= s.clearance[0] - SLACK && diameter <= s.clearance[2] + SLACK)
        .min_by(|a, b| {
            (a.clearance[1] - diameter)
                .abs()
                .total_cmp(&(b.clearance[1] - diameter).abs())
        });
    fits.or_else(|| {
        hole_sizes::sizes()
            .iter()
            .filter(|s| s.diameter < diameter)
            .max_by(|a, b| a.diameter.total_cmp(&b.diameter))
    })
}

/// The next screw length at or above `needed`, mm.
pub fn screw_length(needed: f64) -> Option<f64> {
    SCREW_LENGTHS.iter().copied().find(|l| *l >= needed - 1e-6)
}

/// The next screw length at or above `needed`, but no longer than `most`
/// (a screw that must stop short of a tube's far wall, mitcad#4533): then
/// the longest one up to `most`, else the next one up.
pub fn screw_length_within(needed: f64, most: Option<f64>) -> Option<f64> {
    let up = screw_length(needed);
    match (up, most) {
        (Some(l), Some(m)) if l > m + 1e-6 => SCREW_LENGTHS
            .iter()
            .copied()
            .rev()
            .find(|l| *l <= m + 1e-6)
            .or(up),
        _ => up,
    }
}

/// A screw row's size and length (`M5x16`, `M5 x 16`, `M5×16`; `M5` has no
/// length), the size in upper case.
pub(crate) fn row_size_length(row: &str) -> Option<(String, Option<f64>)> {
    let flat: String = row
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| {
            if c == '×' {
                'X'
            } else {
                c.to_ascii_uppercase()
            }
        })
        .collect();
    // The size is the thread's (`M5`, `M1.6`, `M10X1.25` is no length).
    let (size, rest) = match flat.get(1..).and_then(|r| r.find('X')) {
        Some(k) => (&flat[..=k], Some(&flat[k + 2..])),
        None => (flat.as_str(), None),
    };
    if !size.starts_with('M') || size.len() < 2 {
        return None;
    }
    let length = match rest {
        Some(r) => Some(r.parse::<f64>().ok()?),
        None => None,
    };
    Some((size.to_owned(), length))
}

/// A library's screw in its row of `size` (mitcad#4533): the row of that
/// size and `length`, else of that size the shortest of at least `needed`
/// and at most `most`, else the longest up to `most`, else the shortest
/// one; a row of the size without a length as it is. The part and the
/// length it has (None: its own); a warning when it has no row of the size.
pub(crate) fn library_screw_row<K: Kernel>(
    doc: &Document<K>,
    part: &PartInput,
    size: &str,
    (length, needed, most): (f64, f64, Option<f64>),
    label: &str,
    warnings: &mut Vec<String>,
) -> (PartInput, Option<f64>) {
    let rows: Vec<String> = doc
        .fastener_source(part)
        .ok()
        .and_then(|used| used.def.design.state().ok())
        .map(|state| {
            state
                .configurations
                .rows
                .iter()
                .map(|r| r.name.clone())
                .collect()
        })
        .unwrap_or_default();
    if rows.is_empty() {
        return (part.clone(), Some(length));
    }
    let size = size.trim().to_ascii_uppercase();
    let sized: Vec<(&String, Option<f64>)> = rows
        .iter()
        .filter_map(|r| {
            row_size_length(r)
                .filter(|(s, _)| *s == size)
                .map(|(_, l)| (r, l))
        })
        .collect();
    let in_row = |row: &str| PartInput {
        config: Some(row.to_owned()),
        ..part.clone()
    };
    let by_length = |a: &&(&String, Option<f64>), b: &&(&String, Option<f64>)| {
        a.1.unwrap_or(0.0).total_cmp(&b.1.unwrap_or(0.0))
    };
    if let Some((row, _)) = sized.iter().find(|(_, l)| l.is_none()) {
        return (in_row(row.as_str()), None);
    }
    let fits = |l: f64| most.is_none_or(|m| l <= m + 1e-6);
    let exact = sized
        .iter()
        .find(|(_, l)| l.is_some_and(|l| (l - length).abs() < 1e-6));
    let up = sized
        .iter()
        .filter(|(_, l)| l.is_some_and(|l| l >= needed - 1e-6 && fits(l)))
        .min_by(by_length);
    let within = sized
        .iter()
        .filter(|(_, l)| l.is_some_and(fits))
        .max_by(by_length);
    let shortest = sized.iter().min_by(by_length);
    match exact.or(up).or(within).or(shortest) {
        Some((row, l)) => (in_row(row.as_str()), *l),
        None => {
            warnings.push(format!(
                "the chosen screw comes in no row of {size}: the hole {label} gets it as it is"
            ));
            (part.clone(), None)
        }
    }
}

/// `build_mount`'s `copy` (mitcad#4533): a component mounted already has
/// its occurrence pasted as a new component, and the copy is mounted with
/// the fields, in one undo step. None for a component not mounted yet
/// (mounted itself as usual).
fn mount_copy<K: Kernel>(
    doc: &mut Document<K>,
    input: &BuildMountInput,
) -> Result<Option<Mounted>, ModelError> {
    let component = component_of(doc, &input.component)?;
    let mounted = doc
        .assembly()
        .component(component)
        .and_then(|c| c.build.as_ref())
        .is_some_and(|r| r.role == BuildRole::Mounted);
    if !mounted {
        return Ok(None);
    }
    let occurrence = doc
        .placed_in_host(component)
        .and_then(|p| p.first().copied())
        .ok_or_else(|| refuse("the mounted component has no occurrence to copy"))?;
    let active = doc.build_host();
    doc.state().editable(active)?;
    doc.as_one_step(|doc| {
        let (copy, copy_occurrence) = doc.paste_new_within(occurrence, None)?;
        let mut fields = input.clone();
        fields.component = copy.to_string();
        fields.copy = false;
        let plan = plan_mount(doc, &fields, Some(copy_occurrence))?.ready()?;
        let label = format!("Mount {}", plan.name);
        doc.apply(|state| {
            let made = make_mount(state, &plan, active, None)?;
            // A copy the mount made (mitcad#4578: the timeline's cell
            // holds its features).
            if let Some(record) = state
                .assembly
                .component_mut(made.component)
                .and_then(|c| c.build.as_mut())
            {
                record.copied = true;
            }
            Ok((label, made))
        })
    })
    .map(Some)
}

/// The mounted component a `series` names (`build_mount`'s and
/// `build_mount_shaft`'s); another component is refused in words.
pub(crate) fn series_with<K: Kernel>(
    doc: &Document<K>,
    with: &str,
) -> Result<ComponentUid, ModelError> {
    let with = component_of(doc, with)?;
    if !doc
        .part_info(with)
        .is_some_and(|i| i.record.role == BuildRole::Mounted)
    {
        return Err(refuse(format!(
            "{} is no mounted component: a mount joins the series of a mounted one",
            doc.assembly().name(with)
        )));
    }
    Ok(with)
}

/// `build_mount`'s `series` (mitcad#7328): the mount (a Count set whole)
/// made and joined to the operation of the mounted component `with`, in one
/// undo step.
fn mount_in_series<K: Kernel>(
    doc: &mut Document<K>,
    input: &BuildMountInput,
    with: &str,
) -> Result<Mounted, ModelError> {
    let with = series_with(doc, with)?;
    let mut alone = input.clone();
    alone.series = None;
    doc.as_one_step(|doc| {
        let made = doc.build_mount(&alone)?;
        let label = doc
            .undo_label()
            .map_or_else(|| "Mount".to_owned(), str::to_owned);
        let component = made.component;
        doc.apply(|state| {
            crate::mount_sets::join(&mut state.assembly, component, with);
            Ok((label, ()))
        })?;
        Ok(made)
    })
}

/// A library screw a mount can put in its holes (mitcad#4533): held by a
/// `shaft` frame, and in rows of sizes and lengths (`M5x20`), or of the one
/// size and length its frame gives (a screw of one size: the frame's
/// `diameter` and `height`, its length under the head), which it
/// keeps whatever the hole.
#[derive(Debug, Clone, Copy, PartialEq)]
enum LibraryScrew {
    Rows,
    Fixed { diameter: f64, length: f64 },
}

/// What a library screw is ([`LibraryScrew`]); refused in words when it has
/// no `shaft` frame, or neither rows of sizes and lengths nor a frame that
/// gives them: a screw would otherwise lie where its design's origin is,
/// or go into any hole at its own size.
fn library_screw<K: Kernel>(
    doc: &Document<K>,
    part: &PartInput,
) -> Result<LibraryScrew, ModelError> {
    let unusable = || {
        refuse(
            "the chosen screw has no mounting frame or no sizes and lengths: choose another \
             screw",
        )
    };
    let used = doc.fastener_source(part)?;
    let state = used.def.design.state().map_err(|_| unusable())?;
    let shaft = state
        .features
        .iter()
        .find_map(|f| match &f.def {
            FeatureDef::JointOrigin(origin) => origin
                .mount
                .as_ref()
                .filter(|m| m.kind == MountKind::Shaft)
                .cloned(),
            _ => None,
        })
        .ok_or_else(unusable)?;
    let rows = state
        .configurations
        .rows
        .iter()
        .any(|r| row_size_length(&r.name).is_some_and(|(_, l)| l.is_some()));
    if rows {
        return Ok(LibraryScrew::Rows);
    }
    match (shaft.diameter_mm(), shaft.height_mm()) {
        (Some(diameter), Some(length)) if diameter > 0.0 && length > 0.0 => {
            Ok(LibraryScrew::Fixed { diameter, length })
        }
        _ => Err(unusable()),
    }
}

/// The rivet nut of a component's hole of `diameter` mm with Rivet nut
/// holes (mitcad#4373): the size given, else the screw size the hole is a
/// clearance of; refused in words when there is none.
fn rivet_nut_for(
    input: &ProfileHoleInput,
    label: &str,
    diameter: f64,
) -> Result<&'static RivetNut, ModelError> {
    let given = input.rivet_nut.as_ref().and_then(|r| r.size.as_deref());
    let size = match given {
        Some(size) => size.trim().to_owned(),
        None => screw_size_for(diameter)
            .map(|s| s.size.clone())
            .ok_or_else(|| {
                refuse(format!(
                    "no screw size fits the hole {label} of {diameter} mm: give the rivet nut's \
                     size"
                ))
            })?,
    };
    hole_sizes::rivet_nut(&size).map_err(refuse)
}

fn washer_thickness(size: &str) -> f64 {
    WASHERS
        .iter()
        .find(|(s, _)| *s == size)
        .map_or(0.0, |(_, t)| *t)
}

/// A library fastener as a part input: `component` in the row `config`,
/// named by the standards of `region`.
pub(crate) fn fastener_part(
    hardware: &HardwareInput,
    component: &str,
    config: &str,
    region: Option<StandardsRegion>,
) -> PartInput {
    PartInput {
        library: Some(
            hardware
                .library
                .clone()
                .unwrap_or_else(|| PARTS_LIBRARY.to_owned()),
        ),
        url: hardware.url.clone().unwrap_or_else(|| PARTS_URL.to_owned()),
        rev: hardware.rev.clone(),
        component: Some(component.to_owned()),
        config: Some(config.to_owned()),
        source: None,
        parameters: BTreeMap::new(),
        section: None,
        standards_region: region,
    }
}

/// The hardware a mount made again had already keeps the standard it was
/// named by, whatever region is given now (mitcad#7938): each planned piece
/// that is made of the same library component as one of `component`'s old
/// ones. Returns the region of the old ones when one was kept, which the
/// mount's record then goes on with.
fn keep_names<K: Kernel>(
    doc: &Document<K>,
    component: ComponentUid,
    planned: &mut [BuildMountHole],
) -> Option<Option<StandardsRegion>> {
    let before = doc
        .assembly()
        .component(component)?
        .build
        .as_ref()
        .filter(|r| r.role == BuildRole::Mounted)?;
    let mut had = BTreeMap::new();
    for item in &before.adds {
        if let BuildItem::Component(c) = item
            && let Some(info) = doc.part_info(*c)
            && let Some(source) = info.source
        {
            let library = source.library;
            had.entry((library.library, library.component))
                .or_insert(info.record.standard);
        }
    }
    let mut kept = None;
    for piece in planned.iter_mut().flat_map(|hole| &mut hole.hardware) {
        let library = &piece.source.def.library;
        let key = (library.library.clone(), library.component.clone());
        let Some(standard) = had.get(&key) else {
            continue;
        };
        kept.get_or_insert(standard.as_ref().and_then(|s| s.region));
        let designation = crate::parts::designation(
            &piece.source.def,
            piece.source.config.as_deref(),
            &BTreeMap::new(),
            standard.as_ref(),
        );
        if !designation.is_empty() {
            piece.name = designation;
        }
        piece.record.standard = standard.clone();
    }
    kept
}

/// The slot nut of a profile's slot `system` for screws of `size` (`M5`)
/// from the component libraries on this computer (mitcad#4374), as a
/// connector's library names its nut: a fastener made for the system and
/// held by a `slot` frame, in its row named by the size, else one without
/// rows that its name gives that size (`T-nut B8 M5`); the pickers' best
/// first. None without a system, a resolver or such a nut.
fn slot_nut_for<K: Kernel>(
    doc: &Document<K>,
    system: Option<&crate::System>,
    size: &str,
) -> Option<PartInput> {
    let system = system?;
    let parts = doc
        .link_resolver()?
        .build_parts("fastener", Some(system))
        .ok()?;
    let held_in_slot = |build: &Value| {
        build
            .get("frames")
            .and_then(Value::as_array)
            .is_some_and(|frames| {
                frames
                    .iter()
                    .any(|f| f.get("kind").and_then(Value::as_str) == Some("slot"))
            })
            && build.get("wood").is_none()
    };
    let size = size.trim();
    let mut named: Option<(mitcad_model::library::LibraryBuildPart, Option<String>)> = None;
    for part in parts {
        if !part.build.as_ref().is_some_and(held_in_slot) {
            continue;
        }
        if let Some(row) = part
            .rows
            .iter()
            .find(|r| r.trim().eq_ignore_ascii_case(size))
        {
            let row = Some(row.clone());
            named = Some((part, row));
            break;
        }
        if named.is_none()
            && part.rows.is_empty()
            && part
                .name
                .split_whitespace()
                .any(|w| w.eq_ignore_ascii_case(size))
        {
            named = Some((part, None));
        }
    }
    let (part, row) = named?;
    Some(PartInput {
        library: Some(part.library),
        url: part.url,
        rev: Some(part.rev),
        component: Some(part.component),
        config: row,
        source: None,
        parameters: BTreeMap::new(),
        section: None,
        standards_region: None,
    })
}

/// A turn as a quarter turn (0 to 3) when it is one.
fn quarter_turns(angle: f64) -> Option<u32> {
    let turns = angle / FRAC_PI_2;
    let k = turns.round();
    ((turns - k).abs() < 1e-6).then(|| (k.rem_euclid(4.0)) as u32)
}

/// The document's Mount Component methods (mitcad#4345), as an extension
/// trait (mitcad#777).
pub trait MountBuild<K: Kernel> {
    /// Plans a mount (see the module documentation); refused in words when
    /// the component has no mount setup or no solid, the pick is no side
    /// of a profile, or the holes cannot be made.
    fn plan_mount_component(&self, input: &BuildMountInput) -> Result<BuildMountPlan, ModelError>;

    /// Mounts a component (and its copies, with `repeat`) as one undo step
    /// `Mount <name>`.
    fn build_mount(&mut self, input: &BuildMountInput) -> Result<Mounted, ModelError>;

    /// Mounts a mounted component again with its record's fields and
    /// `change` over them (an edit, a Replace): its joint, its linked
    /// points and its holes edited in place where there are as many (the
    /// same uids, new diameters), new ones added, the hardware chosen
    /// again; a hole no longer needed is deleted only when nothing else
    /// uses it, else left and reported.
    fn build_mount_again(
        &mut self,
        component: ComponentUid,
        change: &Value,
    ) -> Result<Mounted, ModelError>;

    /// The mounts whose holes do not follow their component: a timeline
    /// step after them moved it (a new joint, a Move feature).
    fn mounts_out_of_date(&self) -> Vec<OutOfDate>;

    /// Moves a mount's linked points and holes to the end of the timeline
    /// (before the marker), so that they read where its component is now.
    fn build_mount_refresh(&mut self, component: ComponentUid) -> Result<(), ModelError>;

    /// [`MountBuild::build_mount_refresh`] for every mount of the
    /// component's operation whose holes are out of date (mitcad#7328), in
    /// one undo step; the components of those mounts, none when all are up
    /// to date (nothing is changed then).
    fn build_mount_refresh_all(
        &mut self,
        component: ComponentUid,
    ) -> Result<Vec<ComponentUid>, ModelError>;

    /// The mounted components, each with its record's `mount`.
    fn mounted_components(&self) -> Vec<(ComponentUid, Value)>;

    /// Replace's Build step (mitcad#4345), after Replace re-pointed what
    /// held the old component: a Build part's record (`record`, the old
    /// component's) moves to its replacement `new`, with what it added (a
    /// connector's holes and fasteners, a mount's points, holes and
    /// screws) still its own; the parts a connector added name it. A
    /// mounted component is mounted again by the replacement's mount setup
    /// ([`MountBuild::build_mount_again`]): the same holes edited in place,
    /// new ones added, the screws chosen again; refused in words when the
    /// replacement has no mount setup. Returns the warnings.
    fn build_follow_replace(
        &mut self,
        old: ComponentUid,
        record: Option<BuildRecord>,
        new: ComponentUid,
    ) -> Result<Vec<String>, ModelError>;

    /// [`MountBuild::build_follow_replace`] for a replacement whose mount
    /// is set up afterwards (mitcad#4374, `replace_component`'s
    /// `mount_setup: "later"`): a mounted component's replacement without
    /// a mount setup takes the record and keeps the joint, points and
    /// holes as Replace left them, with a warning in words instead of the
    /// refusal; one with a setup is mounted again as by
    /// `build_follow_replace`.
    fn build_follow_replace_later(
        &mut self,
        old: ComponentUid,
        record: Option<BuildRecord>,
        new: ComponentUid,
    ) -> Result<Vec<String>, ModelError>;

    /// A repeated set edited as one set (mitcad#4374): `component` any of
    /// its mounts, `change` `build_mount`'s fields with `repeat` (`count`,
    /// `distance`, either kept when left out). The set's first mount is
    /// mounted again with the change, then each copy at its place (the
    /// first's offset and k times the distance), with the first's fields:
    /// copies edited in place, more made (Paste New, as `build_mount`
    /// does), those no longer counted removed with what they added
    /// (`build_remove`); one undo step `Edit <name>`.
    fn build_mount_set_edit(
        &mut self,
        component: ComponentUid,
        change: &Value,
    ) -> Result<Mounted, ModelError>;

    /// Replace's first Build step (mitcad#4345), before Replace re-points
    /// a mounted component's joint and points to its replacement `new`, a
    /// component of the design: when `new` is made later on the timeline,
    /// the mount's joint, points and holes move (in their order) after its
    /// last feature, so that they can read its frames. Nothing moves when
    /// another feature before that place uses them (Replace then says what
    /// to move), or when `old` is not mounted.
    fn build_mount_before_replace(
        &mut self,
        old: ComponentUid,
        new: ComponentUid,
    ) -> Result<(), ModelError>;

    /// [`MountBuild::build_mount_before_replace`] for a replacement whose
    /// mount setup comes later (mitcad#4374, `replace_component`'s
    /// `mount_setup`): one without a setup is not refused, what the mount
    /// made still moves after it.
    fn build_mount_before_replace_later(
        &mut self,
        old: ComponentUid,
        new: ComponentUid,
    ) -> Result<(), ModelError>;

    /// Plans a mount for `build_mount_preview` (mitcad#4533): as
    /// [`MountBuild::plan_mount_component`], but a mounted component is
    /// planned on its own occurrence with the fields given, as
    /// `build_mount_edit` would mount it again (Mount Component's panel
    /// editing a mount previews it so), not refused as mounted already.
    fn plan_mount_preview(&self, input: &BuildMountInput) -> Result<BuildMountPlan, ModelError>;

    /// A pattern of a mounted component (mitcad#4374): `pattern` a
    /// Rectangular, Circular or Path Pattern or a Mirror of components
    /// (`add_feature`'s definition) of the component's occurrence. The
    /// pattern is worked out as the feature would place its copies and not
    /// kept; each copy is mounted where the pattern puts it instead, its
    /// own component (Paste New) with its own joint, holes and screws, on
    /// the side of a profile its face frame lands on (another side of the
    /// same profile, or another profile). Copies that all land on the
    /// component's own side, evenly spaced from it, make Build's repeat
    /// ([`MountBuild::build_mount_set_edit`] with `repeat`), editable as
    /// one set; any other copies are the component's set (each copy's
    /// `set`). Refused in words, nothing changed, when a copy lands on no
    /// side of a profile or turns off the quarter turns. One undo step.
    fn build_mount_pattern(
        &mut self,
        component: ComponentUid,
        pattern: &FeatureDef<ValueInput>,
    ) -> Result<Mounted, ModelError>;
}

impl<K: Kernel> MountBuild<K> for Document<K> {
    fn plan_mount_component(&self, input: &BuildMountInput) -> Result<BuildMountPlan, ModelError> {
        plan_mount(self, input, None)
    }

    fn plan_mount_preview(&self, input: &BuildMountInput) -> Result<BuildMountPlan, ModelError> {
        let component = component_of(self, &input.component)?;
        let mounted = self
            .part_info(component)
            .is_some_and(|i| i.record.role == BuildRole::Mounted);
        let occurrence = if mounted {
            self.placed_in_host(component)
                .and_then(|p| p.first().copied())
        } else {
            None
        };
        plan_mount(self, input, occurrence)
    }

    fn build_mount(&mut self, input: &BuildMountInput) -> Result<Mounted, ModelError> {
        if input.setup.is_some() {
            return Err(refuse(
                "setup is for the preview only: give the component its mount setup first \
                 (build_mount_setup)",
            ));
        }
        if let Some(with) = &input.series {
            return mount_in_series(self, input, with);
        }
        if input.copy
            && let Some(made) = mount_copy(self, input)?
        {
            return Ok(made);
        }
        let plan = self.plan_mount_component(input)?.ready()?;
        let active = self.build_host();
        self.state().editable(active)?;
        let label = format!("Mount {}", plan.name);
        let repeat = input.repeat.clone();
        let Some(repeat) = repeat.filter(|r| r.count > 1) else {
            return self.apply(|state| {
                let made = make_mount(state, &plan, active, None)?;
                Ok((label, made))
            });
        };
        // A repeat (K6): each copy its own component, mounted further
        // along, in one undo step.
        let step = value_in(self, &repeat.distance, Unit::MM)?;
        if repeat.count > 1000 {
            return Err(refuse("a repeat makes at most 1000 copies"));
        }
        self.as_one_step(|doc| {
            let mut first = doc.apply(|state| {
                let made = make_mount(state, &plan, active, None)?;
                Ok((label.clone(), made))
            })?;
            let occurrence = first
                .occurrence
                .ok_or_else(|| refuse("the mounted component has no occurrence to copy"))?;
            let mut copies = vec![first.component];
            for k in 1..repeat.count {
                let (copy, copy_occurrence) = doc.paste_new_within(occurrence, None)?;
                let mut fields = copy_fields(input, &plan, step, k);
                fields.component = copy.to_string();
                let copy_plan = plan_copy(doc, &fields, Some(copy_occurrence))
                    .and_then(BuildMountPlan::ready)
                    .map_err(|e| match plan.on_face() {
                        Some(_) => copy_refused(k + 1, &e),
                        None => copy_refusal(e, k, repeat.count),
                    })?;
                let made = doc.apply(|state| {
                    let made = make_mount(state, &copy_plan, active, Some(first.component))?;
                    Ok((label.clone(), made))
                })?;
                first.warnings.extend(made.warnings);
                copies.push(made.component);
            }
            first.copies = copies;
            Ok(first)
        })
    }

    fn build_mount_again(
        &mut self,
        component: ComponentUid,
        change: &Value,
    ) -> Result<Mounted, ModelError> {
        mount_again(self, component, change, None)
    }

    fn mounts_out_of_date(&self) -> Vec<OutOfDate> {
        mounts_out_of_date(self)
    }

    fn build_mount_refresh(&mut self, component: ComponentUid) -> Result<(), ModelError> {
        mount_refresh(self, component)
    }

    fn build_mount_refresh_all(
        &mut self,
        component: ComponentUid,
    ) -> Result<Vec<ComponentUid>, ModelError> {
        mount_refresh_all(self, component)
    }

    fn mounted_components(&self) -> Vec<(ComponentUid, Value)> {
        self.assembly()
            .components
            .iter()
            .filter_map(|c| {
                let record = c.build.as_ref()?;
                (record.role == BuildRole::Mounted).then(|| {
                    let mut mount = match &record.mount {
                        Some(_) => mount_fields(self, record),
                        None => Value::Null,
                    };
                    // The distance as the set lies (mitcad#7306).
                    if let Some(repeat) = stored_repeat(self, c.uid) {
                        mount["repeat"] = json!(repeat);
                    }
                    (c.uid, mount)
                })
            })
            .collect()
    }

    fn build_follow_replace(
        &mut self,
        old: ComponentUid,
        record: Option<BuildRecord>,
        new: ComponentUid,
    ) -> Result<Vec<String>, ModelError> {
        follow_replace(self, old, record, new, false)
    }

    fn build_follow_replace_later(
        &mut self,
        old: ComponentUid,
        record: Option<BuildRecord>,
        new: ComponentUid,
    ) -> Result<Vec<String>, ModelError> {
        follow_replace(self, old, record, new, true)
    }

    fn build_mount_set_edit(
        &mut self,
        component: ComponentUid,
        change: &Value,
    ) -> Result<Mounted, ModelError> {
        mount_set_edit(self, component, change)
    }

    fn build_mount_before_replace(
        &mut self,
        old: ComponentUid,
        new: ComponentUid,
    ) -> Result<(), ModelError> {
        mount_before_replace(self, old, new, false, &BTreeSet::new())
    }

    fn build_mount_before_replace_later(
        &mut self,
        old: ComponentUid,
        new: ComponentUid,
    ) -> Result<(), ModelError> {
        mount_before_replace(self, old, new, true, &BTreeSet::new())
    }

    fn build_mount_pattern(
        &mut self,
        component: ComponentUid,
        pattern: &FeatureDef<ValueInput>,
    ) -> Result<Mounted, ModelError> {
        mount_pattern(self, component, pattern)
    }
}

/// The fields of copy `k` of a repeated mount planned as `plan`: `step` mm
/// further along the profile (towards end A from end B) or along the face's
/// first reference (mitcad#6892) for each copy.
fn copy_fields(
    input: &BuildMountInput,
    plan: &BuildMountPlan,
    step: f64,
    k: u32,
) -> BuildMountInput {
    if let Some(face) = plan.on_face() {
        return copy_on_face(input, face, (step, k));
    }
    let mut fields = input.clone();
    fields.repeat = None;
    fields.copy = false;
    fields.at.point = None;
    let along = copy_offset(plan.offset, step, k);
    fields.at.from = Some(plan.from);
    fields.at.offset = Some(ValueInput::Number(along));
    fields
}

/// Plans a copy of a set: one on a face whose mount holes all come over
/// holes that are there is placed on them (mitcad#6892), as the first is.
fn plan_copy<K: Kernel>(
    doc: &Document<K>,
    fields: &BuildMountInput,
    occurrence: Option<OccurrenceUid>,
) -> Result<BuildMountPlan, ModelError> {
    let plan = plan_mount(doc, fields, occurrence)?;
    let there = plan
        .on_face()
        .filter(|f| f.existing.is_empty())
        .and_then(|f| {
            f.matches.iter().find(|m| {
                norm(sub(m.at, f.at)) <= mitcad_model::MOUNT_TOLERANCE
                    && (m.angle - f.angle).sin().abs() <= 1e-4
                    && (m.angle - f.angle).cos() > 0.0
            })
        });
    let Some(there) = there else {
        return Ok(plan);
    };
    let mut fields = fields.clone();
    fields.existing = Some(there.existing.clone());
    fields.place = Some(mitcad_model::features::PlaceAt {
        angle: fields.place.and_then(|p| p.angle),
        ..Default::default()
    });
    fields.center = None;
    plan_mount(doc, &fields, occurrence)
}

/// The offset of a repeat's copy `k` (the first mount is 0, at `base`),
/// `step` from one to the next, from whichever of end A, end B and the
/// middle `base` is measured from. An offset from end B grows towards end A
/// ([`slide_of`]), so adding the step leads the copies away from the end
/// they are measured from, along the profile, at both ends (mitcad#7306:
/// taken off it from end B, they ran off that end).
fn copy_offset(base: f64, step: f64, k: u32) -> f64 {
    base + step * f64::from(k)
}

/// The `repeat` a set's first mount keeps, its distance the way the copies
/// lie. A set measured from end B that was made before mitcad#7306 has its
/// copies towards end B for a positive distance: read here with the
/// distance's sign turned, so that listing and editing it leaves it where it
/// is. None for a mount that keeps no repeat.
fn stored_repeat<K: Kernel>(doc: &Document<K>, lead: ComponentUid) -> Option<RepeatInput> {
    use crate::connect::SetMembersBuild;
    let record = |c: ComponentUid| doc.assembly().component(c)?.build.as_ref();
    let first = record(lead)?;
    let mut repeat: RepeatInput =
        serde_json::from_value(first.mount.as_ref()?.get("repeat")?.clone()).ok()?;
    if first.from != Some(SideFrom::B) {
        return Some(repeat);
    }
    let Ok(step) = value_in(doc, &repeat.distance, Unit::MM) else {
        return Some(repeat);
    };
    // Where the first and its copies were put from end B, in their order.
    let offsets: Vec<f64> = std::iter::once(lead)
        .chain(doc.set_members(lead).into_iter().filter(|c| *c != lead))
        .filter_map(|c| {
            let record = record(c).filter(|r| r.from == Some(SideFrom::B))?;
            let offset = record.mount.as_ref()?.get("at")?.get("offset")?;
            let offset: ValueInput = serde_json::from_value(offset.clone()).ok()?;
            value_in(doc, &offset, Unit::MM).ok()
        })
        .collect();
    // By most of them: one may have been moved on its own since.
    let ways = |towards: f64| {
        offsets
            .windows(2)
            .filter(|w| (w[1] - w[0]) * step * towards > 1e-9)
            .count()
    };
    if ways(-1.0) > ways(1.0) {
        repeat.distance = negated(&repeat.distance);
    }
    Some(repeat)
}

/// [`MountBuild::build_mount_set_edit`].
fn mount_set_edit<K: Kernel>(
    doc: &mut Document<K>,
    component: ComponentUid,
    change: &Value,
) -> Result<Mounted, ModelError> {
    use crate::connect::{ConnectBuild, SetMembersBuild};
    let mounted = |doc: &Document<K>, c: ComponentUid| {
        doc.part_info(c)
            .filter(|i| i.record.role == BuildRole::Mounted)
            .ok_or_else(|| {
                refuse(format!(
                    "{} is no mounted component",
                    doc.assembly().name(c)
                ))
            })
    };
    let info = mounted(doc, component)?;
    // A shaft in a hole is mounted once (mitcad#4605).
    if crate::mount_shaft::is_shaft_mount(&info.record) {
        return Err(refuse(format!(
            "{} is mounted as a shaft into a hole: a shaft mount is not repeated",
            info.name
        )));
    }
    let lead = info.record.set.unwrap_or(component);
    let lead_info = mounted(doc, lead)?;
    let members: Vec<ComponentUid> = doc
        .set_members(lead)
        .into_iter()
        .filter(|c| *c != lead)
        .collect();
    // The count and distance asked for, over those the set has.
    let stored = stored_repeat(doc, lead);
    // A set a Circular Pattern, a Mirror or another pattern made on other
    // sides or profiles (mitcad#4374, `build_mount_pattern`): no count or
    // distance along the profile to change.
    if stored.is_none() && !members.is_empty() {
        return Err(refuse(format!(
            "the copies of {} were mounted by a pattern, not repeated along its profile: edit \
             each mount, or remove the copies and pattern it again",
            lead_info.name
        )));
    }
    let given = change.get("repeat").filter(|r| r.is_object());
    let count = match given.and_then(|r| r.get("count")) {
        Some(c) => c
            .as_u64()
            .and_then(|c| u32::try_from(c).ok())
            .ok_or_else(|| refuse("a repeat's count is a whole number of 1 or more"))?,
        None => stored
            .as_ref()
            .map_or(members.len() as u32 + 1, |s| s.count),
    };
    if count == 0 {
        return Err(refuse("a repeat's count is a whole number of 1 or more"));
    }
    if count > 1000 {
        return Err(refuse("a repeat makes at most 1000 copies"));
    }
    let distance: Option<ValueInput> = match given.and_then(|r| r.get("distance")) {
        Some(d) => Some(
            serde_json::from_value(d.clone())
                .map_err(|e| refuse(format!("the repeat's distance: {e}")))?,
        ),
        None => stored.map(|s| s.distance),
    };
    let distance = match distance {
        Some(d) => d,
        None if count == 1 => ValueInput::Number(0.0),
        None => return Err(refuse("give the distance from one mount to the next")),
    };
    let step = value_in(doc, &distance, Unit::MM)?;
    // The first mount's change: its own fields and the repeat it keeps.
    let mut first_change = change.as_object().cloned().unwrap_or_default();
    first_change.insert(
        "repeat".to_owned(),
        if count > 1 {
            json!({"count": count, "distance": distance})
        } else {
            Value::Null
        },
    );
    let label = format!("Edit {}", lead_info.name);
    doc.as_one_step(|doc| {
        let mut first = mount_again(doc, lead, &Value::Object(first_change), Some(label.clone()))?;
        let record = doc
            .part_info(lead)
            .map(|i| i.record)
            .ok_or_else(|| refuse("the set's first mount is gone"))?;
        let base_fields = record.mount.clone().unwrap_or_else(|| json!({}));
        let from = record.from.unwrap_or_default();
        // On a face (mitcad#6892) its copies go along its first reference.
        let on_face = if record.from.is_none() {
            let mut fields = base_fields.clone();
            fields["component"] = json!(lead.to_string());
            let input: BuildMountInput = serde_json::from_value(fields)
                .map_err(|e| refuse(format!("the mount's fields: {e}")))?;
            let plan = plan_mount(doc, &input, first.occurrence)?;
            Some((input, plan))
        } else {
            None
        };
        let base = match &on_face {
            Some(_) => 0.0,
            None => {
                let base: ValueInput = base_fields
                    .get("at")
                    .and_then(|a| a.get("offset"))
                    .and_then(|o| serde_json::from_value(o.clone()).ok())
                    .ok_or_else(|| refuse("the set's first mount has no offset"))?;
                value_in(doc, &base, Unit::MM)?
            }
        };
        // Each copy's fields: the first's, at its own place.
        let fields_at = |k: u32| -> Result<Value, ModelError> {
            if let Some((input, plan)) = &on_face {
                // Every field, so that a copy keeps none of its old place.
                let mut fields = serde_json::to_value(copy_fields(input, plan, step, k))
                    .map_err(|e| refuse(e.to_string()))?;
                if let Some(o) = fields.as_object_mut() {
                    for key in [
                        "place",
                        "center",
                        "existing",
                        "holes_in",
                        "standards_region",
                    ] {
                        o.entry(key).or_insert(Value::Null);
                    }
                }
                return Ok(fields);
            }
            let along = copy_offset(base, step, k);
            let mut fields = base_fields.clone();
            if let Some(o) = fields.as_object_mut() {
                o.remove("repeat");
                // New hardware is named as the first's (mitcad#7938).
                o.entry("standards_region").or_insert(Value::Null);
                if let Some(at) = o.get_mut("at").and_then(Value::as_object_mut) {
                    at.insert("from".to_owned(), json!(from.as_str()));
                    at.insert("offset".to_owned(), json!(round_mm(along)));
                }
            }
            Ok(fields)
        };
        let named = |k: u32, e: ModelError| match on_face {
            Some(_) => copy_refused(k + 1, &e),
            None => copy_refusal(e, k, count),
        };
        let mut copies = vec![lead];
        for k in 1..count {
            let fields = fields_at(k)?;
            let made = match members.get(k as usize - 1) {
                Some(copy) => mount_again(doc, *copy, &fields, Some(label.clone()))
                    .map_err(|e| named(k, e))?,
                None => {
                    let occurrence = first
                        .occurrence
                        .ok_or_else(|| refuse("the mounted component has no occurrence to copy"))?;
                    let (copy, copy_occurrence) = doc.paste_new_within(occurrence, None)?;
                    let mut fields = fields;
                    fields["component"] = json!(copy.to_string());
                    let input: BuildMountInput = serde_json::from_value(fields)
                        .map_err(|e| refuse(format!("the mount's fields: {e}")))?;
                    let plan = plan_copy(doc, &input, Some(copy_occurrence))
                        .and_then(BuildMountPlan::ready)
                        .map_err(|e| named(k, e))?;
                    let active = doc.build_host();
                    doc.apply(|state| {
                        let made = make_mount(state, &plan, active, Some(lead))?;
                        Ok((label.clone(), made))
                    })?
                }
            };
            first.warnings.extend(made.warnings);
            copies.push(made.component);
        }
        // The copies no longer counted go with what they added.
        for surplus in members.iter().skip(count as usize - 1) {
            let removed = doc.build_remove_with(&surplus.to_string(), false)?;
            first
                .warnings
                .extend(removed.notices.into_iter().map(|n| n.message));
        }
        first.copies = if count > 1 { copies } else { Vec::new() };
        Ok(first)
    })
}

/// How far a pattern's copy may land off a profile's side and still lie on
/// it, mm (the geometric tolerance of mitcad#224).
const LANDING: f64 = 0.01;

/// Where a pattern puts a mounted component's copy (mitcad#4374): the
/// profile and its side frame its face frame lands on, how far along the
/// side from the side frame (`tx`) and across it, and the turn about the
/// side's normal.
struct Landing {
    target: Target,
    side: String,
    tx: f64,
    across: f64,
    turn: f64,
}

/// The side of a profile in the BUILD host that a face frame `frame` (in
/// the host's coordinates, its z into the profile) lies on, `lift` off it:
/// a side frame facing it, on whose plane it is, within the profile's body
/// along it; of several (a side's slots and its middle), the one across
/// which it is nearest `across` (the original mount's).
fn landing<K: Kernel>(
    doc: &Document<K>,
    frame: &Transform,
    lift: f64,
    across: f64,
) -> Option<Landing> {
    let [o, ax, _, az] = parts(frame);
    let mut best: Option<(f64, Landing)> = None;
    for info in doc.build_parts_info() {
        if info.meta.role != BuildRole::Profile {
            continue;
        }
        let Some(target) = doc
            .placed_in_host(info.component)
            .and_then(|path| doc.target(&path))
        else {
            continue;
        };
        // Along the profile's body (its own z).
        let local = inverse(&target.placement).apply_point(o);
        if doc
            .part_bounds(info.component)
            .is_some_and(|b| local[2] < b.min[2] - LANDING || local[2] > b.max[2] + LANDING)
        {
            continue;
        }
        let mut frames: Vec<(&String, &Transform)> = target.info.sides();
        frames.extend(target.info.middles.iter());
        for (name, side_local) in frames {
            let [so, sx, sy, sz] = parts(&target.placement.after(side_local));
            let d = sub(o, so);
            if dot(az, sz) > -1.0 + 1e-6 || (dot(d, sz) - lift).abs() > LANDING {
                continue;
            }
            let off = dot(d, sy);
            let score = (off - across).abs();
            if best.as_ref().is_some_and(|(s, _)| *s <= score) {
                continue;
            }
            best = Some((
                score,
                Landing {
                    target: target.clone(),
                    side: name.clone(),
                    tx: dot(d, sx),
                    across: off,
                    turn: dot(ax, sy).atan2(dot(ax, sx)),
                },
            ));
        }
    }
    best.map(|(_, l)| l)
}

/// A component's placement in the design, by its first path from the root.
fn world_of<K: Kernel>(doc: &Document<K>, component: ComponentUid) -> Transform {
    if component.is_root() {
        return Transform::IDENTITY;
    }
    doc.assembly()
        .paths_to(component)
        .first()
        .map_or(Transform::IDENTITY, |path| doc.path_transform(path))
}

/// [`MountBuild::build_mount_pattern`].
fn mount_pattern<K: Kernel>(
    doc: &mut Document<K>,
    component: ComponentUid,
    pattern: &FeatureDef<ValueInput>,
) -> Result<Mounted, ModelError> {
    use crate::connect::SetMembersBuild;
    let kind = pattern.type_name();
    if !matches!(
        kind,
        "rectangular_pattern" | "circular_pattern" | "path_pattern" | "mirror"
    ) {
        return Err(refuse(format!(
            "a mounted component is patterned by a Rectangular, Circular or Path Pattern or a \
             Mirror, not by {kind}"
        )));
    }
    let info = doc
        .part_info(component)
        .filter(|i| i.record.role == BuildRole::Mounted)
        .ok_or_else(|| {
            refuse(format!(
                "{} is no mounted component",
                doc.assembly().name(component)
            ))
        })?;
    let name = info.name.clone();
    // A shaft in a hole is mounted once (mitcad#4605).
    if crate::mount_shaft::is_shaft_mount(&info.record) {
        return Err(refuse(format!(
            "{name} is mounted as a shaft into a hole: a shaft mount is not patterned"
        )));
    }
    if info.record.set.is_some() {
        return Err(refuse(format!(
            "{name} is a copy of a set of mounts: pattern the set's first mount"
        )));
    }
    let has_set = doc.set_members(component).iter().any(|c| *c != component);
    let path = doc.placed_in_host(component).ok_or_else(|| {
        refuse(format!(
            "{name} is not placed in the component the Build parts go in"
        ))
    })?;
    let occurrence = *path.last().expect("a path from the host is not empty");
    // The mount as it is: its fields, its plan and its face frame.
    let mut fields = mount_fields(doc, &info.record);
    if let Some(o) = fields.as_object_mut() {
        o.insert("component".to_owned(), json!(component.to_string()));
        o.remove("repeat");
    }
    let input: BuildMountInput =
        serde_json::from_value(fields).map_err(|e| refuse(format!("the mount's fields: {e}")))?;
    let plan = plan_mount(doc, &input, Some(occurrence))?;
    let face_at = doc
        .frames_in(&[occurrence], component)
        .into_iter()
        .find(|f| f.frame.feature == plan.face_feature)
        .map(|f| f.at)
        .ok_or_else(|| refuse(format!("{name} has no mount face {}", plan.face)))?;
    let frame = plan.placement.after(&face_at);
    // Where its holes come (its face frame without any), for the face a
    // copy lands on (mitcad#6892).
    let mut spots: Vec<[f64; 3]> = plan.holes.iter().map(|h| h.at.translation).collect();
    let middle = holes_middle(&frame, &spots);
    if spots.is_empty() {
        spots.push(middle);
    }
    let across = match &input.across {
        Some(v) => value_in(doc, v, Unit::MM)?,
        None => 0.0,
    };
    let rotate = match &input.rotate {
        Some(v) => value_in(doc, v, Unit::DEG)?,
        None => 0.0,
    };
    let own_turn = quarter_turns(rotate);
    let host = doc.host_placement();
    let source = host.after(&doc.path_transform(&path));
    let bounds = component_bounds(doc, component);
    let active = doc.build_host();
    doc.state().editable(active)?;
    let label = format!("Pattern {name}");
    doc.as_one_step(|doc| {
        // The copies' places as the pattern's feature makes them; the
        // feature itself is not kept.
        let added = doc.add_feature(pattern, None)?;
        if let Some(error) = doc.status(added.uid).and_then(|s| s.error()) {
            return Err(refuse(format!("the pattern of {name} fails: {error}")));
        }
        let mut motions: Vec<([i32; 3], Transform)> = Vec::new();
        for o in &doc.assembly().occurrences {
            let Some(instance) = o.pattern.as_ref().filter(|p| p.feature == added.uid) else {
                continue;
            };
            if o.component != component {
                return Err(refuse(format!(
                    "a pattern of a mounted component patterns it alone: leave the other \
                     components out of the pattern of {name}"
                )));
            }
            let Some(placed) = doc.placement(o.uid) else {
                continue;
            };
            // The copy's motion in the BUILD host's coordinates.
            let world = world_of(doc, o.parent).after(&placed);
            let motion = inverse(&host)
                .after(&world)
                .after(&inverse(&source))
                .after(&host);
            motions.push((instance.step.unwrap_or([0, 0, 0]), motion));
        }
        doc.delete_feature(added.uid, false)?;
        if motions.is_empty() {
            return Err(refuse(format!(
                "the pattern makes no copies of {name}: pattern its occurrence, with the \
                 Pattern Type Components"
            )));
        }
        motions.sort_by_key(|(step, _)| *step);
        // Where each copy lands, and its offset measured as the mount's;
        // else on a flat face of the component it is mounted on
        // (mitcad#6892).
        let mut landed = Vec::new();
        for (k, (_, motion)) in motions.iter().enumerate() {
            let at = motion.after(&frame);
            let copy = k + 1;
            let Some(l) = landing(doc, &at, plan.lift, across) else {
                let spots: Vec<[f64; 3]> = spots.iter().map(|p| motion.apply_point(*p)).collect();
                let pick = landing_face(doc, &plan.target, &at, &spots, (plan.lift, LANDING))
                    .ok_or_else(|| {
                        refuse(if plan.on_face().is_some() {
                            format!(
                                "copy {copy} of {name} lands on no flat face of the component it \
                                 is mounted on, nor on a side of a profile"
                            )
                        } else {
                            format!(
                                "copy {copy} of {name} lands on no side of a profile: a mounted \
                                 component's pattern puts each copy on a profile's side (turned \
                                 about a profile's axis, mirrored across a plane of the frame or \
                                 repeated along a profile)"
                            )
                        })
                    })?;
                landed.push((Lands::Face(Box::new(pick), motion.apply_point(middle)), at));
                continue;
            };
            let turn = (l.turn - if input.flip { PI } else { 0.0 }).rem_euclid(2.0 * PI);
            let quarter = quarter_turns(turn).ok_or_else(|| {
                refuse(format!(
                    "copy {copy} of {name} is turned by {:.1}° on its side: a mounted component \
                     turns in quarter turns",
                    turn.to_degrees()
                ))
            })?;
            let (near, far) = reach_along_x(bounds.as_ref(), &face_at, l.turn, true);
            let length = l.target.info.length.map(|(_, len)| len);
            let offset = offset_of(plan.from, l.tx, near, far, length);
            landed.push((Lands::Side(Box::new(l), quarter, offset), at));
        }
        // All on its own side, evenly spaced from it: Build's repeat,
        // edited as one set.
        let own_side = plan.side().and_then(|own| {
            landed
                .iter()
                .map(|(lands, _)| match lands {
                    Lands::Side(l, quarter, offset)
                        if l.target.path == plan.target.path
                            && l.side == own
                            && (l.across - across).abs() <= LANDING
                            && Some(*quarter) == own_turn =>
                    {
                        // The way `copy_offset` goes.
                        Some(offset - plan.offset)
                    }
                    _ => None,
                })
                .collect::<Option<Vec<f64>>>()
        });
        // Or along the first reference of its own face.
        let own_face = plan.on_face().and_then(|face| {
            let (run, _) = copies_run(face);
            landed
                .iter()
                .map(|(lands, at)| match lands {
                    Lands::Face(_, to) => {
                        let by = sub(*to, middle);
                        let along = dot(by, run);
                        let same = norm(sub(by, scale(run, along))) <= LANDING
                            && dot(parts(at)[1], parts(&frame)[1]) > 1.0 - 1e-6;
                        same.then_some(along)
                    }
                    Lands::Side(..) => None,
                })
                .collect::<Option<Vec<f64>>>()
        });
        if let Some(steps) = own_side.or(own_face) {
            let step = steps[0];
            let even = step.abs() > LANDING
                && steps
                    .iter()
                    .enumerate()
                    .all(|(k, by)| (by - step * (k + 1) as f64).abs() <= LANDING);
            if even {
                return mount_set_edit(
                    doc,
                    component,
                    &json!({"repeat": {"count": landed.len() + 1, "distance": round_mm(step)}}),
                );
            }
        }
        if has_set {
            return Err(refuse(format!(
                "{name} is the first of a repeated set: this pattern puts its copies elsewhere \
                 than along its profile; change the set's count and distance, or pattern a \
                 mount of its own"
            )));
        }
        let mut first = Mounted {
            component,
            occurrence: Some(occurrence),
            joint: info.record.joint,
            copies: vec![component],
            ..Mounted::default()
        };
        for (k, (lands, at)) in landed.into_iter().enumerate() {
            let (copy, copy_occurrence) = doc.paste_new_within(occurrence, None)?;
            let mut fields = input.clone();
            fields.component = copy.to_string();
            fields.repeat = None;
            fields.place = None;
            fields.center = None;
            fields.existing = None;
            let (l, quarter, offset) = match lands {
                Lands::Side(l, quarter, offset) => (l, quarter, offset),
                Lands::Face(pick, to) => {
                    let made = mount_copy_on_face(
                        doc,
                        fields,
                        (*pick, to, &at),
                        &face_at,
                        (copy_occurrence, component, active),
                        &label,
                    )
                    .map_err(|e| copy_refused(k as u32 + 1, &e))?;
                    first.warnings.extend(made.warnings);
                    first.copies.push(made.component);
                    continue;
                }
            };
            fields.side = Some(l.side.clone());
            fields.at.occurrence = l
                .target
                .path
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("/");
            fields.at.geometry = None;
            fields.at.point = None;
            fields.at.snap = None;
            fields.at.from = Some(plan.from);
            fields.at.offset = Some(ValueInput::Number(round_mm(offset)));
            fields.across = (l.across.abs() > 1e-9).then(|| ValueInput::Number(round_mm(l.across)));
            fields.rotate =
                (quarter > 0).then(|| ValueInput::Name(format!("{} deg", 90 * quarter)));
            let copy_plan = plan_mount(doc, &fields, Some(copy_occurrence))?.ready()?;
            // Mounted where the pattern put it.
            let [go, gx, _, gz] = parts(&copy_plan.placement.after(&face_at));
            let [wo, wx, _, wz] = parts(&at);
            let off = norm(sub(go, wo));
            if off > LANDING || dot(gx, wx) < 1.0 - 1e-6 || dot(gz, wz) < 1.0 - 1e-6 {
                return Err(refuse(format!(
                    "copy {} of {name} cannot be mounted where the pattern puts it: {off:.3} mm \
                     or a turn off",
                    k + 1
                )));
            }
            let made = doc.apply(|state| {
                let made = make_mount(state, &copy_plan, active, Some(component))?;
                Ok((label.clone(), made))
            })?;
            first.warnings.extend(made.warnings);
            first.copies.push(made.component);
        }
        Ok(first)
    })
}

/// Where a pattern's copy lands.
enum Lands {
    /// On a profile's side, turned by so many quarters, at an offset
    /// measured as the mount's.
    Side(Box<Landing>, u32, f64),
    /// On a flat face of the component mounted on, the middle of its mount
    /// holes there (in the BUILD host).
    Face(Box<GeomRef>, [f64; 3]),
}

/// Mounts a pattern's copy on the flat face it lands on (mitcad#6892): the
/// face, where the middle of its holes comes and its mount face's frame in
/// the BUILD host.
fn mount_copy_on_face<K: Kernel>(
    doc: &mut Document<K>,
    mut fields: BuildMountInput,
    (pick, to, at): (GeomRef, [f64; 3], &Transform),
    face_at: &Transform,
    (occurrence, lead, active): (OccurrenceUid, ComponentUid, ComponentUid),
    label: &str,
) -> Result<Mounted, ModelError> {
    fields.side = None;
    fields.across = None;
    fields.rotate = None;
    fields.flip = false;
    fields.at.geometry = Some(pick);
    fields.at.point = Some(to);
    fields.at.snap = None;
    fields.at.from = None;
    fields.at.offset = None;
    // Turned as the pattern turned it, from the direction the angle starts
    // from on that face.
    fields.place = Some(Default::default());
    let flat = plan_mount(doc, &fields, Some(occurrence))?;
    let start = flat
        .on_face()
        .map(|f| f.frame)
        .ok_or_else(|| refuse("the copy lands on no flat face"))?;
    let [_, x, y, _] = parts(&start);
    let [origin, ax, _, az] = parts(at);
    let turn = dot(ax, y).atan2(dot(ax, x));
    fields.place = Some(mitcad_model::features::PlaceAt {
        angle: (turn.abs() > 1e-9).then_some(ValueInput::Number(turn)),
        ..Default::default()
    });
    let plan = plan_copy(doc, &fields, Some(occurrence))?.ready()?;
    let [go, gx, _, gz] = parts(&plan.placement.after(face_at));
    if norm(sub(go, origin)) > LANDING || dot(gx, ax) < 1.0 - 1e-6 || dot(gz, az) < 1.0 - 1e-6 {
        return Err(refuse(
            "it cannot be mounted where the pattern puts it: it lies off the face or is tilted",
        ));
    }
    doc.apply(|state| {
        let made = make_mount(state, &plan, active, Some(lead))?;
        Ok((label.to_owned(), made))
    })
}

/// [`MountBuild::build_mount_before_replace`]; with `set_up_later`
/// (mitcad#4374: Replace's `mount_setup`, and a mount done again on its own
/// component) a replacement without a mount setup is not refused. `reads`
/// are other features the mount reads from then on (a face's makers,
/// mitcad#6892).
fn mount_before_replace<K: Kernel>(
    doc: &mut Document<K>,
    old: ComponentUid,
    new: ComponentUid,
    set_up_later: bool,
    reads: &BTreeSet<FeatureUid>,
) -> Result<(), ModelError> {
    let Some(record) = doc
        .assembly()
        .component(old)
        .and_then(|c| c.build.clone())
        .filter(|r| r.role == BuildRole::Mounted)
    else {
        return Ok(());
    };
    // Refused before Replace changes anything, as Replace's Build step
    // refuses it; a shaft in a hole needs no setup (mitcad#4605).
    let shaft = crate::mount_shaft::is_shaft_mount(&record);
    if !shaft && !set_up_later && !doc.has_mount_setup(new) {
        let name = doc.assembly().name(new);
        return Err(refuse(format!(
            "{name} has no mount setup: pick the face it lies on and its mount holes, then \
             replace again"
        )));
    }
    let below: BTreeSet<ComponentUid> = doc.components_below(new).into_iter().collect();
    let state = doc.state();
    // The replacement's last feature on the timeline.
    let Some(anchor) = state
        .features
        .iter()
        .rev()
        .find(|e| below.contains(&e.component) || reads.contains(&e.uid))
        .map(|e| e.uid)
    else {
        return Ok(());
    };
    let Some(last_new) = state.position(anchor) else {
        return Ok(());
    };
    // The mount's joint, points and holes, in their timeline order.
    let mut ours: Vec<(usize, FeatureUid)> = record
        .joint
        .into_iter()
        .chain(record.adds.iter().filter_map(|item| match item {
            BuildItem::Feature(f) => Some(*f),
            BuildItem::Component(_) => None,
        }))
        .filter_map(|f| state.position(f).map(|p| (p, f)))
        .collect();
    ours.sort_unstable();
    ours.dedup();
    if ours.iter().all(|(p, _)| *p > last_new) {
        return Ok(());
    }
    // Something else between them and the replacement uses them: left as
    // it is (Replace says what to move).
    let set: BTreeSet<FeatureUid> = ours.iter().map(|(_, f)| *f).collect();
    let blocked = state
        .dependents(&set)
        .into_iter()
        .any(|d| !set.contains(&d) && state.position(d).is_some_and(|p| p <= last_new));
    if blocked {
        return Ok(());
    }
    let label = format!("Move the mount of {}", doc.assembly().name(old));
    doc.apply(|state| {
        let mut after = anchor;
        for (_, uid) in &ours {
            let Some(from) = state.position(*uid) else {
                continue;
            };
            let entry = state.features.remove(from);
            if from < state.marker {
                state.marker -= 1;
            }
            let at = state
                .position(after)
                .map_or(state.features.len(), |p| p + 1);
            state.features.insert(at, entry);
            if at <= state.marker {
                state.marker = (state.marker + 1).min(state.features.len());
            }
            after = *uid;
        }
        Ok((label, ()))
    })
}

/// [`MountBuild::build_mount_again`], its undo step labelled `label` (a
/// Replace's own), else `Edit <name>`.
fn mount_again<K: Kernel>(
    doc: &mut Document<K>,
    component: ComponentUid,
    change: &Value,
    label: Option<String>,
) -> Result<Mounted, ModelError> {
    let info = doc
        .part_info(component)
        .filter(|i| i.record.role == BuildRole::Mounted)
        .ok_or_else(|| {
            refuse(format!(
                "{} is no mounted component",
                doc.assembly().name(component)
            ))
        })?;
    // A shaft in a hole (mitcad#4605): mounted again by its own fields.
    if crate::mount_shaft::is_shaft_mount(&info.record) {
        return doc.build_mount_shaft_again(component, change, label);
    }
    let mut fields = mount_fields(doc, &info.record);
    if let (Some(into), Some(over)) = (fields.as_object_mut(), change.as_object()) {
        // Another face or side clicked (mitcad#6892): what the place was
        // measured from is on the old one.
        let clicked = over
            .get("at")
            .and_then(|at| at.get("geometry"))
            .is_some_and(|g| into.get("at").and_then(|at| at.get("geometry")) != Some(g));
        if clicked {
            into.remove("side");
            into.remove("center");
            into.remove("existing");
            if let Some(place) = into.get_mut("place").and_then(Value::as_object_mut) {
                place.retain(|key, _| key == "angle");
            }
            if into.get("place").is_some_and(|p| *p == json!({})) {
                into.remove("place");
            }
        }
        for (key, value) in over {
            if key == "at"
                && let (Some(at), Some(given)) = (
                    into.get_mut("at").and_then(Value::as_object_mut),
                    value.as_object(),
                )
            {
                for (k, v) in given {
                    at.insert(k.clone(), v.clone());
                }
                continue;
            }
            into.insert(key.clone(), value.clone());
        }
    }
    fields["component"] = json!(component.to_string());
    let input: BuildMountInput =
        serde_json::from_value(fields).map_err(|e| refuse(format!("the mount's fields: {e}")))?;
    let occurrence = doc
        .placed_in_host(component)
        .and_then(|p| p.first().copied());
    let plan = plan_mount(doc, &input, occurrence)?.ready()?;
    let active = doc.build_host();
    let label = label.unwrap_or_else(|| format!("Edit {}", plan.name));
    let reads = plan.on_face().map(|f| f.reads.clone()).unwrap_or_default();
    doc.as_one_step(|doc| {
        // What the mount made reads the component's frames: after them, also
        // when its setup was given after a Replace (mitcad#4374); and after
        // the face it goes on now (mitcad#6892).
        mount_before_replace(doc, component, component, true, &reads)?;
        doc.apply(|state| {
            let made = make_mount(state, &plan, active, None)?;
            Ok((label, made))
        })
    })
}

/// A mount's fields as they are now: the record's, with where it lies on a
/// face (mitcad#6892) as its joint names it, which Replace Component, Copy
/// and Update Link keep on the geometry there is.
fn mount_fields<K: Kernel>(doc: &Document<K>, record: &BuildRecord) -> Value {
    let mut fields = record.mount.clone().unwrap_or_else(|| json!({}));
    let Some(FeatureDef::Joint(joint)) = record.joint.and_then(|j| doc.feature(j)).map(|e| &e.def)
    else {
        return fields;
    };
    let (Some(place), GeomRef::Face { .. }) = (&joint.place, &joint.b.geometry) else {
        return fields;
    };
    if let Some(at) = fields.get_mut("at").and_then(Value::as_object_mut) {
        at.insert("geometry".to_owned(), json!(joint.b.geometry));
        at.insert("occurrence".to_owned(), json!(joint.b.occurrence));
    }
    if let Some(into) = fields.get_mut("place").and_then(Value::as_object_mut) {
        for (key, origin) in [("edge1", &place.edge1), ("edge2", &place.edge2)] {
            if let Some(origin) = origin
                && into.contains_key(key)
            {
                into.insert(key.to_owned(), json!(origin.geometry));
            }
        }
    }
    if let Some(existing) = fields.get_mut("existing").and_then(Value::as_array_mut) {
        for (hole, origin) in existing.iter_mut().zip([&place.center, &place.toward]) {
            if let Some(origin) = origin {
                hole["edge"] = json!(origin.geometry);
            }
        }
    }
    fields
}

/// [`MountBuild::mounts_out_of_date`]: each mounted component whose linked
/// points read its hole frames elsewhere than they are at the marker.
fn mounts_out_of_date<K: Kernel>(doc: &Document<K>) -> Vec<OutOfDate> {
    let mut out = Vec::new();
    for info in doc.build_parts_info() {
        if info.record.role != BuildRole::Mounted {
            continue;
        }
        let frames = doc.frames_under(info.component);
        let mut off: f64 = 0.0;
        for item in &info.record.adds {
            let BuildItem::Feature(point) = item else {
                continue;
            };
            let Some(entry) = doc.feature(*point) else {
                continue;
            };
            let FeatureDef::ConstructionPoint(def) = &entry.def else {
                continue;
            };
            let mitcad_model::features::construction::PointDefinition::Coordinates {
                frame: GeomRef::Datum(frame),
                x,
                y,
                z,
            } = &def.definition
            else {
                continue;
            };
            let Some(now) = frames.iter().find(|f| f.frame.feature == *frame) else {
                continue;
            };
            let Some(mitcad_model::datum::Datum::Point(read)) = doc.datum(*point) else {
                continue;
            };
            // By the occurrences the point is linked through: the ones it
            // was made between, of components placed several times, or the
            // assembly's own (mitcad#6892).
            let Some(link) = def.datum_links.get(frame) else {
                continue;
            };
            let seen = doc.path_transform(&link.target.0).apply_point(read.point);
            // The point's coordinates in the hole frame: on the profile's
            // face under a component lifted on rivet nuts (mitcad#4373).
            let local = [x, y, z].map(|id| doc.parameters().value(*id).unwrap_or(0.0));
            let there = doc
                .path_transform(&link.source.0)
                .after(&now.local)
                .apply_point(local);
            off = off.max(norm(sub(seen, there)));
        }
        if off > mitcad_model::MOUNT_TOLERANCE {
            out.push(OutOfDate {
                component: info.component,
                off,
            });
        }
    }
    out
}

/// [`MountBuild::build_mount_refresh`].
fn mount_refresh<K: Kernel>(
    doc: &mut Document<K>,
    component: ComponentUid,
) -> Result<(), ModelError> {
    let info = doc
        .part_info(component)
        .filter(|i| i.record.role == BuildRole::Mounted)
        .ok_or_else(|| {
            refuse(format!(
                "{} is no mounted component",
                doc.assembly().name(component)
            ))
        })?;
    let label = format!("Bring the holes of {} along", info.name);
    move_to_marker(doc, &added_features(&info.record), label)
}

/// The points and holes a mount added, in their order.
fn added_features(record: &BuildRecord) -> Vec<FeatureUid> {
    record
        .adds
        .iter()
        .filter_map(|item| match item {
            BuildItem::Feature(f) => Some(*f),
            BuildItem::Component(_) => None,
        })
        .collect()
}

/// [`MountBuild::build_mount_refresh_all`].
fn mount_refresh_all<K: Kernel>(
    doc: &mut Document<K>,
    component: ComponentUid,
) -> Result<Vec<ComponentUid>, ModelError> {
    let Some(operation) = crate::mount_sets::mount_operation(doc.assembly(), component) else {
        // A mount alone: refreshed as it is asked.
        mount_refresh(doc, component)?;
        return Ok(vec![component]);
    };
    let stale: BTreeSet<ComponentUid> = mounts_out_of_date(doc)
        .into_iter()
        .map(|o| o.component)
        .collect();
    let mounts: Vec<ComponentUid> = operation
        .mounts
        .iter()
        .copied()
        .filter(|c| stale.contains(c))
        .collect();
    let Some(first) = mounts.first() else {
        return Ok(Vec::new());
    };
    let features: Vec<FeatureUid> = mounts
        .iter()
        .filter_map(|c| doc.part_info(*c))
        .flat_map(|i| added_features(&i.record))
        .collect();
    let name = doc.assembly().name(*first);
    let label = match mounts.len() {
        1 => format!("Bring the holes of {name} along"),
        n => format!("Bring the holes of {n} mounts of {name} along"),
    };
    move_to_marker(doc, &features, label)?;
    Ok(mounts)
}

/// Moves features to the marker in the order given, as one undo step.
fn move_to_marker<K: Kernel>(
    doc: &mut Document<K>,
    features: &[FeatureUid],
    label: String,
) -> Result<(), ModelError> {
    doc.apply(|state| {
        // The assembly's plane and the points first, then the holes, in
        // their order, at the marker.
        for uid in features {
            let Some(from) = state.position(*uid) else {
                continue;
            };
            let entry = state.features.remove(from);
            let marker = if from < state.marker {
                state.marker - 1
            } else {
                state.marker
            };
            let to = marker.min(state.features.len());
            state.features.insert(to, entry);
            state.marker = (to + 1).min(state.features.len());
        }
        Ok((label, ()))
    })
}

/// [`MountBuild::build_follow_replace`].
/// With `later` (mitcad#4374) a mounted component's replacement without a
/// mount setup takes the record and keeps what the mount made, mounted
/// again once it has its setup, with a warning in words.
fn follow_replace<K: Kernel>(
    doc: &mut Document<K>,
    old: ComponentUid,
    record: Option<BuildRecord>,
    new: ComponentUid,
    later: bool,
) -> Result<Vec<String>, ModelError> {
    let Some(mut record) = record else {
        return Ok(Vec::new());
    };
    if old == new
        || doc
            .assembly()
            .component(new)
            .is_some_and(|c| c.build.is_some())
    {
        return Ok(Vec::new());
    }
    // A shaft in a hole (mitcad#4605) needs no setup: its record goes to the
    // replacement with the joint as Replace kept it, without the round face
    // picked on the old component (the replacement's shaft frame, or a
    // face picked in its edit, holds it from then on).
    if crate::mount_shaft::is_shaft_mount(&record) {
        let label = doc.undo_label().map_or_else(
            || format!("Replace with {}", doc.assembly().name(new)),
            str::to_owned,
        );
        if let Some(fields) = record.mount.as_mut().and_then(Value::as_object_mut) {
            fields.remove("shaft");
        }
        record.copied = false;
        doc.apply(|state| {
            if record.joint.is_some_and(|j| state.position(j).is_none()) {
                record.joint = None;
            }
            if let Some(c) = state.assembly.component_mut(new) {
                c.build = Some(record);
            }
            // The series it gave its name to goes by the replacement's
            // (mitcad#7457).
            for c in state.assembly.components.iter_mut() {
                if let Some(r) = c.build.as_mut() {
                    crate::mount_sets::rename_series(r, old, new);
                }
            }
            Ok((label, ()))
        })?;
        return Ok(Vec::new());
    }
    // A profile replaced by what is none (mitcad#7465): no Build part. The
    // set it led goes on with its next member, and the lengths measured for
    // it go when nothing else uses them.
    if record.role == BuildRole::Profile {
        let name = doc.assembly().name(new);
        let label = doc
            .undo_label()
            .map_or_else(|| format!("Replace with {name}"), str::to_owned);
        doc.apply(|state| {
            let bounds: BTreeSet<FeatureUid> = record
                .bound
                .iter()
                .copied()
                .filter(|b| state.position(*b).is_some())
                .collect();
            if !bounds.is_empty() && state.dependents(&bounds).is_empty() {
                state.remove_features(&bounds);
            }
            if let Some(c) = state.assembly.component_mut(new) {
                c.build = Some(record);
            }
            for c in &mut state.assembly.components {
                if let Some(r) = c.build.as_mut() {
                    if r.added_by == Some(old) {
                        r.added_by = None;
                    }
                    if r.set == Some(old) {
                        r.set = Some(new);
                    }
                }
            }
            crate::spacing::hand_over_set(state, &BTreeSet::from([new]));
            if let Some(c) = state.assembly.component_mut(new) {
                c.build = None;
            }
            Ok((label, ()))
        })?;
        return Ok(vec![format!(
            "{name} is no Build part: it is not in the cut list any more"
        )]);
    }
    let mounted = record.role == BuildRole::Mounted;
    let name = doc.assembly().name(new);
    let set_up_later = mounted && later && !doc.has_mount_setup(new);
    if mounted && !later && !doc.has_mount_setup(new) {
        return Err(refuse(format!(
            "{name} has no mount setup: pick the face it lies on and its mount holes, then \
             replace again"
        )));
    }
    // The Replace's own label stays the step's.
    let label = doc
        .undo_label()
        .map_or_else(|| format!("Replace with {name}"), str::to_owned);
    doc.apply(|state| {
        // What went with the old component: its derived part and its
        // joint when Replace could not keep it.
        if record.part.is_some_and(|p| state.position(p).is_none()) {
            record.part = None;
        }
        if record.joint.is_some_and(|j| state.position(j).is_none()) {
            record.joint = None;
        }
        record.adds.retain(|item| match item {
            BuildItem::Feature(f) => state.position(*f).is_some(),
            BuildItem::Component(c) => state.assembly.exists(*c),
        });
        // The replacement is no copy the mount made (mitcad#4578).
        record.copied = false;
        if let Some(c) = state.assembly.component_mut(new) {
            c.build = Some(record);
        }
        // The parts it added (a connector's fasteners) and a set's
        // members name the replacement.
        for c in state.assembly.components.iter_mut() {
            if let Some(r) = c.build.as_mut() {
                if r.added_by == Some(old) {
                    r.added_by = Some(new);
                }
                if r.set == Some(old) {
                    r.set = Some(new);
                }
                // And the series its first mount gave its name to
                // (mitcad#7328).
                crate::mount_sets::rename_series(r, old, new);
            }
        }
        Ok((label.clone(), ()))
    })?;
    if !mounted {
        return Ok(Vec::new());
    }
    if set_up_later {
        return Ok(vec![format!(
            "{name} has no mount setup yet: pick the face it lies on and its mount holes, so \
             that its holes are cut again"
        )]);
    }
    Ok(mount_again(doc, new, &json!({}), Some(label))?.warnings)
}

/// The component of a mount's `component` field: a uid or a name.
pub(crate) fn component_of<K: Kernel>(
    doc: &Document<K>,
    text: &str,
) -> Result<ComponentUid, ModelError> {
    doc.component_by_ref(text).or_else(|_| {
        doc.assembly()
            .components
            .iter()
            .find(|c| c.name == text)
            .map(|c| c.uid)
            .ok_or_else(|| refuse(format!("no component {text}")))
    })
}

/// Plans a mount; `occurrence` the component's occurrence in the BUILD host
/// to place (a copy's, a mounted one's), else the one it has there that no
/// joint places, else a new one.
fn plan_mount<K: Kernel>(
    doc: &Document<K>,
    input: &BuildMountInput,
    occurrence: Option<OccurrenceUid>,
) -> Result<BuildMountPlan, ModelError> {
    let component = component_of(doc, &input.component)?;
    let a = doc.assembly();
    let name = a.name(component);
    doc.mount_solid_check(component)?;
    // A library screw it can hold and size (mitcad#4533).
    if let Some(part) = input.hardware.as_ref().and_then(|h| h.screw_part.as_ref()) {
        library_screw(doc, part)?;
    }
    let host = doc.build_host();
    if component == host || a.contains(component, host) {
        return Err(refuse(format!(
            "{name} holds the component the Build parts go in: mount another component"
        )));
    }
    // Its mount setup: the face frame and the hole frames; a preview's
    // setup still to be made, as it would make them (mitcad#4533), after
    // the frames it has, as the mount will read them (mitcad#6095).
    let mut frames = doc.frames_under(component);
    if let Some(picks) = &input.setup
        && !doc.has_mount_setup(component)
    {
        frames.extend(doc.mount_setup_frames(&mitcad_model::MountSetupInput {
            component,
            face: picks.face.clone(),
            holes: picks.holes.clone(),
            name: None,
        })?);
    }
    // Where the joints of the occurrence it places have them, when that one
    // is flexible (mitcad#7891). (One it may not place is refused below.)
    let placed = occurrence.or_else(|| free_occurrence(doc, component, host).ok().flatten());
    if let Some(placed) = placed {
        for f in &mut frames {
            f.at = doc
                .path_transform_in(&[placed], &f.frame.path)
                .after(&f.local);
        }
    }
    let (face, holes) = doc.mount_frames_used(
        component,
        &frames,
        input.face.as_deref(),
        input.holes.as_deref(),
    );
    let face = match (face, &input.face) {
        (Some(face), _) => face,
        (None, Some(wanted)) => {
            return Err(refuse(format!("{name} has no mount face {wanted}")));
        }
        (None, None) => {
            return Err(refuse(format!(
                "{name} has no mount setup: pick the face it lies on and its mount holes first"
            )));
        }
    };
    // What it goes on: a profile's side, else a flat face (mitcad#6892).
    let at = &input.at;
    let path = doc.path_from_host(&at.occurrence)?;
    let mut on_side = profile_side(doc, input, &path)?;
    let no_holes_used = on_side.is_none()
        && match &input.holes {
            Some(names) => names.is_empty(),
            None => !doc.has_mount_setup(component),
        };
    if holes.is_empty() && !no_holes_used {
        // The face named has none, another has them (mitcad#6095).
        if input.holes.is_none() && doc.has_mount_setup(component) {
            return Err(refuse(
                "the chosen mount face has no mount holes: choose the face the holes are on",
            ));
        }
        return Err(refuse(format!(
            "{name} has no mount holes: pick its mount holes in its mount setup"
        )));
    }
    if let Some(names) = &input.holes {
        for wanted in names {
            if !holes.iter().any(|h| &h.frame.spec.name == wanted) {
                return Err(refuse(format!("{name} has no mount hole {wanted}")));
            }
        }
    }
    let target = MountTarget::at(doc, &path)?;
    target.check(doc, component)?;
    // The policies: a component that may not read others gets its holes in
    // the assembly (`hole_home`); the mounted one must let itself be read.
    let from_policy = doc.assembly().policy(component);
    if !from_policy.references_from_others {
        return Err(refuse(format!(
            "{name}'s design policy keeps other components from referencing it: the holes cannot \
             follow it; allow references from others"
        )));
    }
    let home = hole_home(doc, &target, component, input.holes_in);
    // With Rivet nut holes the component lies on the rivet nuts' heads
    // (mitcad#4373): off the side by the highest head.
    let mut lift: f64 = 0.0;
    if input.hole.kind == Some(ProfileHole::RivetNut) {
        let head = input.hole.rivet_nut.clone().unwrap_or_default().head;
        for hole in &holes {
            let diameter = hole.frame.spec.diameter_mm().unwrap_or(0.0);
            let nut = rivet_nut_for(&input.hole, &hole.frame.spec.name, diameter)?;
            lift = lift.max(nut.head(head).1);
        }
    }
    let before = own_first_feature(doc, component);
    let mounting = Mounting {
        face,
        holes: &holes,
        lift,
        before,
    };
    // A click on a profile's side near a position over holes that are there
    // goes on them, as on a face.
    let mut input = std::borrow::Cow::Borrowed(input);
    if on_side.is_some()
        && input.side.is_none()
        && input.hole.kind != Some(ProfileHole::SlotNut)
        && let (Some(pick @ GeomRef::Face { .. }), Some(point), Some(snap)) =
            (&at.geometry, at.point, at.snap)
        && let Ok(there) = plan_on_face(doc, &input, &target, pick, &mounting)
        && let Some(best) = there
            .mount
            .matches
            .first()
            .filter(|m| norm(sub(m.at, on_plane(point, m.at, &there.mount.frame))) <= snap)
    {
        let mut fields = input.clone().into_owned();
        fields.existing = Some(best.existing.clone());
        input = std::borrow::Cow::Owned(fields);
        on_side = None;
    }
    let input: &BuildMountInput = &input;
    let at = &input.at;
    let mut warnings = Vec::new();
    let mut read_face = None;
    let mut body = None;
    let from;
    let mut offset = ValueInput::Number(0.0);
    let (on, joint, placement, mut site) = match on_side {
        Some((profile, side)) => {
            let placed = plan_on_side(doc, input, &profile, &side, face, lift, &mut warnings)?;
            from = placed.from;
            offset = placed.offset;
            let [origin, _, _, normal] = parts(&placed.side_local);
            let shapes: Vec<K::Shape> = doc
                .occurrence_bodies(target.component, &target.root_path, before)
                .into_iter()
                .map(|(_, _, shape)| shape)
                .collect();
            let mut site = HoleSite {
                name: target.name.clone(),
                shapes,
                origin,
                normal,
                placement: target.placement,
                holes: Vec::new(),
                profile: true,
                ends: profile_ends(doc, &profile, &placed.side_local),
                system: profile.info.meta.system.clone(),
                slots: host_slots(doc),
            };
            // Only the holes that the mount's own come over.
            let spots: Vec<[f64; 3]> = holes
                .iter()
                .map(|hole| site.on_plane(&hole_in_host(&placed.placement, hole, lift)))
                .collect();
            site.holes = doc.holes_on_plane(
                target.component,
                &target.root_path,
                (origin, normal),
                &spots,
                before,
            );
            (
                MountOn::Side(Box::new(profile), side),
                placed.joint,
                placed.placement,
                site,
            )
        }
        None => {
            let pick = at
                .geometry
                .as_ref()
                .or_else(|| input.place.as_ref().and_then(|p| p.face.as_ref()))
                .filter(|g| matches!(g, GeomRef::Face { .. }))
                .ok_or_else(|| {
                    refuse("click a flat face, or a side of a profile, to mount the component on")
                })?;
            let placed = plan_on_face(doc, input, &target, pick, &mounting)?;
            from = SideFrom::default();
            let joint = JointDef {
                kind: JointKind::Rigid,
                slide_axis: SlideAxis::default(),
                a: placed.a,
                b: placed.b,
                x_offset: None,
                y_offset: None,
                offset: (lift.abs() > 1e-9).then(|| ValueInput::Number(round_mm(lift))),
                angle: placed.angle,
                flip: true,
                limits: BTreeMap::new(),
                position: BTreeMap::new(),
                start: BTreeMap::new(),
                offset_from: Default::default(),
                gap: None,
                place: Some(Box::new(placed.joint_place)),
                aim: None,
            };
            let site = HoleSite {
                name: target.name.clone(),
                shapes: placed.face.shapes.clone(),
                origin: placed.face.middle,
                normal: placed.face.normal,
                placement: target.placement,
                holes: placed.face.holes.clone(),
                profile: false,
                ends: None,
                system: None,
                slots: Vec::new(),
            };
            // A face an assembly cut made is only on this occurrence.
            let made_here = matches!(&placed.face.geometry,
                GeomRef::Face { body, .. } if *body != placed.face.body);
            if made_here && !home.assembly {
                return Err(refuse(
                    "the face was made by an assembly cut and is only on this occurrence: set \
                     Holes In to This Occurrence Only",
                ));
            }
            if doc.component_bodies(target.component).len() > 1 {
                body = Some(placed.face.body);
            }
            read_face = Some(placed.face);
            (
                MountOn::Face(Box::new(placed.mount)),
                joint,
                placed.placement,
                site,
            )
        }
    };
    // Holes there are none under a slot nut or a rivet nut's wall read as
    // the wall itself is.
    if input.hole.kind == Some(ProfileHole::SlotNut) {
        site.holes.clear();
    }
    // The occurrence it places.
    let occurrence = match occurrence {
        Some(o) => Some(o),
        None => free_occurrence(doc, component, host)?,
    };
    // The holes.
    let mut planned = Vec::new();
    let mut off_the_face = Vec::new();
    for (k, hole) in holes.into_iter().enumerate() {
        let at_host = hole_in_host(&placement, hole, lift);
        let over = hole_under(&site.holes, site.on_plane(&at_host)).cloned();
        // Whether the face has material there (mitcad#6892).
        let fit = |diameter: Option<f64>| match (&read_face, &over) {
            (Some(face), None) => doc.face_fit(face, site.on_plane(&at_host), diameter),
            _ => FaceFit::Fits,
        };
        if fit(None) == FaceFit::NoMaterial {
            off_the_face.push(k);
            planned.push(BuildMountHole {
                frame: hole.frame.spec.name.clone(),
                feature: hole.frame.feature,
                path: hole.frame.path.clone(),
                diameter: hole.frame.spec.diameter_mm().unwrap_or(0.0),
                at: at_host,
                kind: input.hole.kind.unwrap_or(ProfileHole::Drill),
                size: None,
                drill: None,
                thread: None,
                depth: None,
                over_slot: None,
                hardware: Vec::new(),
                screw_length: None,
                rivet_nut: None,
                crossings: Vec::new(),
                existing: None,
                fit: FaceFit::NoMaterial,
            });
            continue;
        }
        let mut plan = plan_hole(
            doc,
            input,
            component,
            &site,
            (k + 1, hole),
            at_host,
            lift,
            over.as_ref(),
            &mut warnings,
        )?;
        if plan.drill.is_some() {
            plan.fit = fit(plan.drill);
        }
        planned.push(plan);
    }
    if planned.iter().any(|h| h.fit == FaceFit::BreaksEdge) {
        warnings.push(BREAKS_EDGE.to_owned());
    }
    // A hole past the face blocks the mount; without holes it is said.
    let blocked = if off_the_face.is_empty() {
        None
    } else if input.hole.kind == Some(ProfileHole::None) {
        warnings.push(OFF_THE_FACE_NONE.to_owned());
        None
    } else {
        Some((OFF_THE_FACE, off_the_face))
    };
    let kept = keep_names(doc, component, &mut planned);
    let mut record = serde_json::to_value(input).map_err(|e| refuse(e.to_string()))?;
    if let Some(o) = record.as_object_mut() {
        match kept {
            Some(Some(region)) => {
                o.insert("standards_region".to_owned(), json!(region));
            }
            Some(None) => {
                o.remove("standards_region");
            }
            None => {}
        }
        o.remove("component");
        o.remove("setup");
        o.remove("copy");
        o.remove("series");
        o.remove("measure_from");
        // A repeat's first mount keeps its count and distance, so that
        // the set is edited as one (mitcad#4374).
        if input.repeat.as_ref().is_none_or(|r| r.count <= 1) {
            o.remove("repeat");
        }
        // Whose the holes are, where it can be chosen (mitcad#6892).
        o.remove("holes_in");
        if let Some(choice) = home.choice {
            o.insert("holes_in".to_owned(), json!(choice));
        }
        match &on {
            MountOn::Side(_, side) => {
                for key in ["place", "center", "existing"] {
                    o.remove(key);
                }
                o.insert("side".to_owned(), json!(side));
                if let Some(at) = o.get_mut("at").and_then(Value::as_object_mut) {
                    at.remove("point");
                    at.remove("snap");
                    at.insert("from".to_owned(), json!(from.as_str()));
                    at.insert(
                        "offset".to_owned(),
                        serde_json::to_value(&offset).unwrap_or(Value::Null),
                    );
                }
            }
            MountOn::Face(mount) => record_on_face(o, mount)?,
        }
    }
    Ok(BuildMountPlan {
        component,
        name,
        occurrence,
        target,
        on,
        home,
        body,
        face: face.frame.spec.name.clone(),
        face_feature: face.frame.feature,
        face_path: face.frame.path.clone(),
        joint,
        from,
        offset: value_in(doc, &offset, Unit::MM)?,
        placement,
        holes: planned,
        lift,
        warnings,
        blocked,
        record,
        host: doc.host_placement(),
    })
}

/// A hole frame of the component at `placement` on the face it lies on, in
/// the BUILD host: its z points into the material, past the `lift`.
fn hole_in_host(placement: &Transform, hole: &mitcad_model::FrameAt, lift: f64) -> Transform {
    placement
        .after(&hole.at)
        .after(&Transform::translation([0.0, 0.0, lift]))
}

/// A point of the BUILD host put on the plane of `frame` through `on`.
fn on_plane(point: [f64; 3], on: [f64; 3], frame: &Transform) -> [f64; 3] {
    let normal = parts(frame)[3];
    sub(point, scale(normal, dot(sub(point, on), normal)))
}

/// The profile's side a mount is on: the one it names, or the one picked.
/// None for a mount on a flat face (mitcad#6892): one that says where on the
/// face it goes, one on another component than a Build profile, and a click
/// on a flat face of a profile that is no side to place on (its end, a
/// closed side).
fn profile_side<K: Kernel>(
    doc: &Document<K>,
    input: &BuildMountInput,
    path: &[OccurrenceUid],
) -> Result<Option<(Target, String)>, ModelError> {
    if input.place.is_some()
        || input.center.is_some()
        || input.existing.is_some()
        || input.measure_from.is_some()
    {
        return Ok(None);
    }
    let at = &input.at;
    let on_a_face = matches!(at.geometry, Some(GeomRef::Face { .. }));
    let Some(target) = doc
        .target(path)
        .filter(|t| t.info.meta.role == BuildRole::Profile && t.info.part.is_some())
    else {
        return if on_a_face && input.side.is_none() {
            Ok(None)
        } else {
            Err(refuse("pick a side of a profile placed with the Build tab"))
        };
    };
    if let Some(side) = &input.side {
        return Ok(Some((target, side.clone())));
    }
    let face_pick = match &at.geometry {
        Some(GeomRef::Face { body, face }) => Some((*body, face.clone())),
        _ => None,
    };
    let local = at.point.map(|p| inverse(&target.placement).apply_point(p));
    let picked = match doc.pick_slot(&target, face_pick.as_ref(), local, true) {
        Ok(picked) => picked,
        Err(_) if on_a_face => return Ok(None),
        Err(e) => return Err(e),
    };
    // Centred across a side with two or more slots.
    let side = crate::frame_side(&picked)
        .map(crate::side_middle_name)
        .filter(|m| target.info.middles.contains_key(m))
        .unwrap_or(picked);
    Ok(Some((target, side)))
}

/// Where a component goes on a profile's side ([`plan_on_side`]).
struct PlacedOnSide {
    from: SideFrom,
    offset: ValueInput,
    side_local: Transform,
    joint: JointDef<ValueInput>,
    placement: Transform,
}

/// Plans a component on the side frame `side` of the profile `target`: the
/// slider joint along it, the component `lift` off it.
fn plan_on_side<K: Kernel>(
    doc: &Document<K>,
    input: &BuildMountInput,
    target: &Target,
    side: &str,
    face: &mitcad_model::FrameAt,
    lift: f64,
    warnings: &mut Vec<String>,
) -> Result<PlacedOnSide, ModelError> {
    let at = &input.at;
    let side_local = *target
        .info
        .mount(side)
        .ok_or_else(|| refuse(format!("{} has no frame {side}", target.info.name)))?;
    // How the component lies: face to face, turned and flipped.
    let rotate = match &input.rotate {
        Some(v) => value_in(doc, v, Unit::DEG)?,
        None => 0.0,
    };
    if quarter_turns(rotate).is_none() {
        return Err(refuse(
            "a mounted component turns in quarter turns: 0, 90, 180 or 270 degrees",
        ));
    }
    let turn = rotate + if input.flip { PI } else { 0.0 };
    let across = match &input.across {
        Some(v) => value_in(doc, v, Unit::MM)?,
        None => 0.0,
    };
    // Its reach along the side from its face frame (Build's side
    // placements measure from its near and far faces).
    let component = component_of(doc, &input.component)?;
    let bounds = component_bounds(doc, component);
    let (near, far) = reach_along_x(bounds.as_ref(), &face.at, turn, true);
    let length = target.info.length.map(|(_, l)| l);
    let length_name = target.info.length.map(|(id, _)| doc.parameters().name(id));
    let (from, offset, tx) = match &at.offset {
        Some(given) => {
            let from = at.from.unwrap_or_default();
            if from == SideFrom::Gap {
                return Err(refuse(
                    "a mounted component is measured from End A, End B or the middle",
                ));
            }
            let distance = value_in(doc, given, Unit::MM)?;
            let tx = slide_of(from, distance, near, far, length)?;
            (from, given.clone(), tx)
        }
        None => {
            let point = at
                .point
                .map(|p| inverse(&target.placement).apply_point(p))
                .ok_or_else(|| refuse("give the offset along the profile, or a point on it"))?;
            let along = dot(sub(point, side_local.translation), parts(&side_local)[1]);
            let tx = along - (near + far) / 2.0;
            let from = at.from.unwrap_or_default();
            let offset = offset_of(from, tx, near, far, length);
            (from, ValueInput::Number(round_mm(offset)), tx)
        }
    };
    if let Some(l) = length
        && (tx + near < -1e-6 || tx + far > l + 1e-6)
    {
        warnings.push(format!(
            "{} reaches past an end of {}",
            doc.assembly().name(component),
            target.info.name
        ));
    }
    let slide = slide_value_of(from, &offset, near, far, length_name.as_deref())?;
    // frame_a = frame_b · T(tx) · Rz(turn) · T(s) · flip, with s the across
    // offset along the side's y turned back by the turn and the lift off
    // the side along its z.
    let shift = [across * turn.sin(), across * turn.cos(), lift];
    let frame_b = target.placement.after(&side_local);
    let frame_a = frame_b
        .after(&Transform::translation([tx, 0.0, 0.0]))
        .after(&mitcad_model::internal::joints::shifted_alignment(
            turn, shift, true,
        ));
    let placement = frame_a.after(&inverse(&face.at));
    let small = |v: f64| (v.abs() > 1e-9).then_some(ValueInput::Number(round_mm(v)));
    let joint = JointDef {
        kind: JointKind::Slider,
        slide_axis: SlideAxis::X,
        a: JointOrigin {
            occurrence: OccurrencePath(face.frame.path.clone()),
            geometry: GeomRef::Datum(face.frame.feature),
            direction: None,
            frame_override: None,
        },
        b: target.origin(side)?,
        x_offset: small(shift[0]),
        y_offset: small(shift[1]),
        offset: small(shift[2]),
        angle: (turn.rem_euclid(2.0 * PI) > 1e-9).then_some(ValueInput::Number(turn)),
        flip: true,
        limits: BTreeMap::new(),
        position: BTreeMap::from([(Motion::Tx, slide)]),
        start: BTreeMap::new(),
        offset_from: Default::default(),
        gap: None,
        place: None,
        aim: None,
    };
    Ok(PlacedOnSide {
        from,
        offset,
        side_local,
        joint,
        placement,
    })
}

/// What the mount's holes are made in: the bodies as they were before the
/// mount's own points and holes, and the plane they start on.
struct HoleSite<S> {
    name: String,
    shapes: Vec<S>,
    /// A point of the plane and its normal out of the material, in the
    /// component's coordinates.
    origin: [f64; 3],
    normal: [f64; 3],
    /// From the component's coordinates into the BUILD host's.
    placement: Transform,
    /// The holes that open on it already.
    holes: Vec<FaceHole>,
    /// A profile's side: its slot system and the slots in the BUILD host.
    profile: bool,
    /// A profile's: the direction along the side and where the profile
    /// starts and ends along it, from `origin` (mitcad#7311).
    ends: Option<([f64; 3], f64, f64)>,
    system: Option<crate::System>,
    slots: Vec<HostSlot>,
}

impl<S> HoleSite<S> {
    /// Where a frame of the BUILD host is on the plane, in the component's
    /// coordinates.
    fn on_plane(&self, at_host: &Transform) -> [f64; 3] {
        let point = inverse(&self.placement).apply_point(at_host.translation);
        sub(
            point,
            scale(self.normal, dot(sub(point, self.origin), self.normal)),
        )
    }

    /// Whether a hole of `radius` mm (0: its axis alone) lies past an end of
    /// the profile (mitcad#7311; `at_host` the hole's frame in the BUILD
    /// host). An axis at the very end is past it; a flat face has no ends.
    fn past_end(&self, at_host: &Transform, radius: f64) -> bool {
        self.ends.is_some_and(|(x, start, end)| {
            let at = dot(sub(self.on_plane(at_host), self.origin), x);
            at + radius <= start + 1e-6 || at - radius >= end - 1e-6
        })
    }
}

/// A length rounded to a micrometre (a click's offset).
pub(crate) fn round_mm(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// The bounds of a component's bodies and those of the components it
/// holds, in its coordinates.
fn component_bounds<K: Kernel>(doc: &Document<K>, component: ComponentUid) -> Option<BoundingBox> {
    let mut all: Option<BoundingBox> = None;
    // The component's own bodies and those below it, each moved by the
    // occurrences between.
    let mut todo: Vec<(ComponentUid, Transform)> = vec![(component, Transform::IDENTITY)];
    while let Some((c, t)) = todo.pop() {
        for body in doc.component_bodies(c) {
            let Some(shape) = doc.body_shape(body) else {
                continue;
            };
            let Ok(Some(b)) = doc.kernel().bounding_box(shape) else {
                continue;
            };
            let corners = [
                [b.min[0], b.min[1], b.min[2]],
                [b.max[0], b.max[1], b.max[2]],
                [b.min[0], b.max[1], b.min[2]],
                [b.max[0], b.min[1], b.max[2]],
                [b.min[0], b.min[1], b.max[2]],
                [b.max[0], b.max[1], b.min[2]],
                [b.min[0], b.max[1], b.max[2]],
                [b.max[0], b.min[1], b.min[2]],
            ];
            for p in corners {
                let q = t.apply_point(p);
                let point = BoundingBox { min: q, max: q };
                all = Some(match all {
                    Some(a) => a.union(&point),
                    None => point,
                });
            }
        }
        for o in doc.assembly().children(c) {
            todo.push((o.component, t.after(&o.transform)));
        }
        if todo.len() > 10_000 {
            break;
        }
    }
    all
}

/// The component's occurrence in the BUILD host that no joint places yet
/// (one inserted at the origin, Component from Web's), None for a new
/// one; refused when every one of them is placed by Build already.
pub(crate) fn free_occurrence<K: Kernel>(
    doc: &Document<K>,
    component: ComponentUid,
    host: ComponentUid,
) -> Result<Option<OccurrenceUid>, ModelError> {
    let a = doc.assembly();
    let mounted = a
        .component(component)
        .and_then(|c| c.build.as_ref())
        .is_some();
    if mounted {
        return Err(refuse(format!(
            "{} is mounted already: repeat it, or mount a copy",
            a.name(component)
        )));
    }
    let placed: BTreeSet<OccurrenceUid> = doc
        .features()
        .filter_map(|f| match &f.def {
            FeatureDef::Joint(j) => j.a.occurrence.0.first().copied(),
            _ => None,
        })
        .collect();
    Ok(a.children(host)
        .find(|o| o.component == component && !placed.contains(&o.uid))
        .map(|o| o.uid))
}

/// Plans one hole, the `number`th: what the component mounted on gets there
/// and the hardware. `at_host` is the hole's frame on the side or face,
/// `lift` how far the component's hole frame lies off it (on rivet nuts'
/// heads), `there` the hole that is there already.
#[allow(clippy::too_many_arguments)]
fn plan_hole<K: Kernel>(
    doc: &Document<K>,
    input: &BuildMountInput,
    component: ComponentUid,
    site: &HoleSite<K::Shape>,
    (number, hole): (usize, &mitcad_model::FrameAt),
    at_host: Transform,
    lift: f64,
    there: Option<&FaceHole>,
    warnings: &mut Vec<String>,
) -> Result<BuildMountHole, ModelError> {
    let label = &hole.frame.spec.name;
    let diameter = hole.frame.spec.diameter_mm().unwrap_or(0.0);
    let over = over_slot(&at_host, &site.slots);
    let kind = input.hole.kind.unwrap_or(match (over, there) {
        (Some(_), _) => ProfileHole::SlotNut,
        // A hole that is there is used as it is (mitcad#6892).
        (None, Some(_)) => ProfileHole::None,
        (None, None) => ProfileHole::Drill,
    });
    if kind == ProfileHole::SlotNut && !site.profile {
        return Err(refuse(
            "a slot nut goes into a slot of a Build profile: choose Drill or Tapped here",
        ));
    }
    // A hole past an end of the profile meets nothing there: said so
    // (mitcad#7311), not that a wall or a slot is missing.
    let past = |radius: f64| site.past_end(&at_host, radius);
    if kind == ProfileHole::SlotNut && over.is_none() {
        if past(0.0) {
            return Err(refuse(PAST_END));
        }
        return Err(refuse(format!(
            "the hole {label} lies over no slot of the profile: choose Drill or Tapped there"
        )));
    }
    if kind == ProfileHole::None
        && let Some(there) = there
    {
        return use_hole(
            doc,
            input,
            component,
            (number, hole),
            at_host,
            there,
            warnings,
        );
    }
    // A rivet nut (mitcad#4373): in a wall of a profile without a slot
    // there, its grip chosen by the wall measured under the hole.
    let rivet = if kind == ProfileHole::RivetNut {
        if over.is_some() {
            return Err(refuse(format!(
                "the hole {label} lies over a slot of the profile, and a rivet nut needs a wall \
                 to grip: choose Slot nut there"
            )));
        }
        let nut = rivet_nut_for(&input.hole, label, diameter)?;
        let wall =
            match there {
                Some(there) => there.wall,
                None => first_wall(doc, site, &at_host)
                    .map_err(|_| {
                        if past(0.0) {
                            return refuse(PAST_END);
                        }
                        refuse(format!(
                            "the hole {label} meets no wall of {} there, and a rivet nut needs a \
                             wall to grip",
                            site.name
                        ))
                    })?
                    .depth,
            };
        let grip = nut.grip_for(wall).map_err(refuse)?;
        let given = input.hole.rivet_nut.clone().unwrap_or_default();
        // A head lower than the lift (another size's) leaves a gap the
        // screw goes through too.
        let gap = (lift - nut.head(given.head).1).max(0.0);
        Some((
            nut,
            MountRivetNut {
                size: nut.size.clone(),
                head: given.head,
                material: given.material,
                wall,
                grip,
                component: given.head.component(),
                row: nut.row(&grip, given.material),
                reach: nut.screw_reach(given.head, &grip) + gap,
            },
        ))
    } else {
        None
    };
    // The screw size: the rivet nut's thread, else the one the component's
    // hole is a clearance of.
    // A size chosen (mitcad#4533): the screws', else the profile hole's
    // thread (`M12x1.25` read as M12; its size for a drilled hole's
    // clearance too).
    let screws = input
        .hardware
        .as_ref()
        .and_then(|h| h.size.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let threaded = input.hole.thread.as_deref().and_then(|t| {
        let t = t.trim();
        hole_sizes::lookup(t)
            .ok()
            .or_else(|| hole_sizes::lookup(t.split(['x', 'X']).next().unwrap_or(t)).ok())
    });
    let size = match (&rivet, screws) {
        (Some((nut, _)), _) => Some(hole_sizes::lookup(&nut.size).map_err(refuse)?),
        (None, Some(chosen)) => Some(hole_sizes::lookup(chosen).map_err(refuse)?),
        (None, None) => threaded.or_else(|| screw_size_for(diameter)),
    };
    // The profile's hole.
    let (drill, thread) = match kind {
        ProfileHole::None | ProfileHole::SlotNut => (None, None),
        ProfileHole::RivetNut => (rivet.as_ref().map(|(nut, _)| nut.hole), None),
        ProfileHole::Drill => {
            let d = match input.hole.diameter {
                Some(d) => d,
                None => size
                    .map(|s| s.clearance_hole(hole_sizes::ClearanceFit::Normal))
                    .unwrap_or(diameter),
            };
            (Some(d), None)
        }
        ProfileHole::Tapped => {
            let thread = match &input.hole.thread {
                Some(t) => t.trim().to_owned(),
                None => size.map(|s| s.size.clone()).ok_or_else(|| {
                    refuse(format!(
                        "no thread size fits the hole {label} of {diameter} mm: give the thread"
                    ))
                })?,
            };
            let bore = hole_sizes::thread_bore(ThreadStandard::IsoMetric, &thread)
                .ok_or_else(|| refuse(format!("{thread} is no ISO metric thread")))?;
            (Some(bore), Some(thread))
        }
    };
    if let Some(d) = drill
        && !(d.is_finite() && d > 0.0)
    {
        return Err(refuse("the profile's hole's diameter is a length above 0"));
    }
    // A hole chosen by hand where there is one that is as wide or wider
    // (mitcad#6892): nothing is left to drill, and a thread or a rivet nut
    // finds no wall.
    if let (Some(there), Some(d)) = (there, drill)
        && d <= there.diameter + mitcad_model::MOUNT_TOLERANCE
    {
        let same = (d - there.diameter).abs() <= mitcad_model::MOUNT_TOLERANCE;
        if kind == ProfileHole::Drill
            || (same && there.thread.as_ref().is_some_and(|t| t.size == thread))
        {
            return use_hole(
                doc,
                input,
                component,
                (number, hole),
                at_host,
                there,
                warnings,
            );
        }
        if !same {
            return Err(refuse(
                "a hole that is there is too wide for the hole chosen: set Hole to Auto to use it \
                 as it is, or choose a larger size",
            ));
        }
    }
    // Its depth: through the first wall, the profile, or a distance; with
    // the first wall, how far its far side is (a tube's other wall).
    let mut room = None;
    let mut crossings = Vec::new();
    let depth = match (kind, input.hole.depth) {
        (ProfileHole::None | ProfileHole::SlotNut, _) => None,
        // Through the wall the rivet nut grips, whatever the depth.
        (ProfileHole::RivetNut, _) => rivet.as_ref().map(|(_, r)| r.wall),
        (_, HoleDepth::Through) => None,
        (_, HoleDepth::Distance) => Some(
            input
                .hole
                .distance
                .filter(|d| d.is_finite() && *d > 0.0)
                .ok_or_else(|| refuse("give the holes' depth: a distance above 0"))?,
        ),
        // Where a hole is there already, as deep as its wall.
        (_, HoleDepth::FirstWall) if there.is_some() => {
            room = there.and_then(|t| t.floor);
            there.map(|t| t.wall)
        }
        (_, HoleDepth::FirstWall) => {
            let wall = first_wall(doc, site, &at_host)
                .map_err(|e| if past(0.0) { refuse(PAST_END) } else { e })?;
            room = wall.far;
            crossings = wall.crossings;
            Some(wall.depth)
        }
    };
    // Through the profile or a distance deep: wholly past an end the hole
    // would cut nothing.
    if drill.is_some_and(|d| past(d / 2.0)) {
        return Err(refuse(PAST_END));
    }
    // The hardware: a Rivet nut hole's rivet nut whether screws are asked
    // for or not, then the screws.
    let mut hardware = Vec::new();
    let mut screw_length = None;
    if let Some((_, planned)) = &rivet {
        let library = input.hardware.clone().unwrap_or_default();
        let region = input.standards_region;
        match rivet_nut_piece(doc, &library, planned, region, hole, lift) {
            Ok(piece) => hardware.push(piece),
            Err(e) => warnings.push(format!(
                "the rivet nut of the hole {label} is left out: {e}"
            )),
        }
    }
    if let Some(given) = &input.hardware {
        if kind == ProfileHole::None {
            warnings.push(format!(
                "the hole {label} has no hole in the profile: it gets no screw"
            ));
        } else if let Some(size) = size {
            // The slot nut: the one named, else the profile system's of
            // the libraries here (mitcad#4374).
            let slot_nut = match (&given.slot_nut, kind) {
                (Some(part), _) => Some(part.clone()),
                (None, ProfileHole::SlotNut) => {
                    let found = slot_nut_for(doc, site.system.as_ref(), &size.size);
                    if found.is_none() {
                        warnings.push(format!(
                            "no slot nut of the profile's system in {} is in the component \
                             libraries on this computer: the hole {label} gets no slot nut; \
                             name the profile's slot nut",
                            size.size
                        ));
                    }
                    found
                }
                _ => None,
            };
            let (pieces, length) = plan_hardware(
                doc,
                component,
                (given, input.standards_region),
                (kind, slot_nut.as_ref()),
                size,
                hole,
                over.unwrap_or(0.0),
                (depth, room),
                Reach {
                    nut: rivet.as_ref().map(|(_, r)| r.reach),
                    most: None,
                },
                warnings,
            )?;
            hardware.extend(pieces);
            screw_length = length;
        } else {
            warnings.push(format!(
                "no screw size fits the hole {label} of {diameter} mm: it gets no screw"
            ));
        }
    }
    Ok(BuildMountHole {
        frame: label.clone(),
        feature: hole.frame.feature,
        path: hole.frame.path.clone(),
        diameter,
        at: at_host,
        kind,
        size: size.map(|s| s.size.clone()),
        drill,
        thread,
        depth,
        over_slot: over,
        hardware,
        screw_length,
        rivet_nut: rivet.map(|(_, r)| r),
        crossings,
        existing: None,
        fit: FaceFit::Fits,
    })
}

/// Plans a mount hole over a hole that is there already (mitcad#6892):
/// nothing is cut, and the screw is chosen by what the hole is. A threaded
/// hole takes its thread's screw, no longer than a blind one is deep; a hole
/// without a thread the screw the component's hole is for, through it, with
/// its nut when asked for. A hole that screw does not fit is said in words
/// and gets none.
fn use_hole<K: Kernel>(
    doc: &Document<K>,
    input: &BuildMountInput,
    component: ComponentUid,
    (number, hole): (usize, &mitcad_model::FrameAt),
    at_host: Transform,
    there: &FaceHole,
    warnings: &mut Vec<String>,
) -> Result<BuildMountHole, ModelError> {
    let diameter = hole.frame.spec.diameter_mm().unwrap_or(0.0);
    let mut planned = BuildMountHole {
        frame: hole.frame.spec.name.clone(),
        feature: hole.frame.feature,
        path: hole.frame.path.clone(),
        diameter,
        at: at_host,
        kind: ProfileHole::None,
        size: None,
        drill: None,
        thread: None,
        depth: None,
        over_slot: None,
        hardware: Vec::new(),
        screw_length: None,
        rivet_nut: None,
        crossings: Vec::new(),
        existing: Some(there.clone()),
        fit: FaceFit::Fits,
    };
    let chosen = match input.hardware.as_ref().and_then(|h| h.size.as_deref()) {
        Some(s) if !s.trim().is_empty() => Some(hole_sizes::lookup(s).map_err(refuse)?),
        _ => None,
    };
    let of_thread = there
        .thread
        .as_ref()
        .and_then(|t| t.size.as_deref())
        .and_then(|s| hole_sizes::lookup(s).ok());
    let size = match &there.thread {
        Some(_) => of_thread,
        None => chosen.or_else(|| screw_size_for(diameter)),
    };
    planned.size = size.map(|s| s.size.clone());
    let Some(given) = &input.hardware else {
        return Ok(planned);
    };
    // Why the hole gets no screw.
    let no_screw = if there.thread.is_some() {
        match size {
            None => Some(format!(
                "Hole {number}: no screw of the list fits the thread of the hole that is there; \
                 it gets no screw"
            )),
            Some(size) if chosen.is_some_and(|c| c.size != size.size) => Some(format!(
                "Hole {number}: the hole that is there has an {} thread, which the chosen screw \
                 size does not fit; it gets no screw",
                size.size
            )),
            Some(size) if size.diameter > diameter + mitcad_model::MOUNT_TOLERANCE => {
                Some(format!(
                    "Hole {number}: the component's hole is too narrow for the {} screw of the \
                     hole that is there; it gets no screw",
                    size.size
                ))
            }
            Some(_) => None,
        }
    } else {
        match size {
            None => Some(format!(
                "Hole {number}: no screw size fits the component's hole; it gets no screw"
            )),
            Some(size) if there.diameter < size.diameter - 1e-6 => Some(format!(
                "Hole {number}: the hole that is there is too narrow for an {} screw; it gets no \
                 screw",
                size.size
            )),
            Some(_) if there.blind() => Some(format!(
                "Hole {number}: the hole that is there has no thread and does not go through; it \
                 gets no screw"
            )),
            Some(size) if given.nut && there.diameter >= size.nut.0 => Some(format!(
                "Hole {number}: the hole that is there is wider than the {} nut; it gets no screw",
                size.size
            )),
            Some(_) => None,
        }
    };
    if let Some(why) = no_screw {
        warnings.push(why);
        return Ok(planned);
    }
    let Some(size) = size else {
        return Ok(planned);
    };
    // A screw of one size keeps it: it is put in no hole of another.
    if let Some(part) = &given.screw_part
        && let LibraryScrew::Fixed { diameter, .. } = library_screw(doc, part)?
        && (diameter - size.diameter).abs() > 0.05
    {
        warnings.push(format!(
            "Hole {number}: the chosen screw does not fit the hole that is there; it gets no screw"
        ));
        return Ok(planned);
    }
    let blind = there.blind();
    let thread_end = there.thread.as_ref().and_then(|t| t.reach);
    let (kind, room, most) = if there.thread.is_some() {
        // How deep the screw may go: to the thread's end of a blind hole.
        let deep = thread_end.unwrap_or(there.wall).min(there.wall);
        (
            ProfileHole::Tapped,
            (None, there.floor.filter(|_| !blind)),
            blind.then_some(deep),
        )
    } else {
        (ProfileHole::Drill, (Some(there.wall), there.floor), None)
    };
    let mut said = Vec::new();
    let (pieces, length) = plan_hardware(
        doc,
        component,
        (given, input.standards_region),
        (kind, None),
        size,
        hole,
        0.0,
        room,
        Reach { nut: None, most },
        &mut said,
    )?;
    // Said by the hole's number, as the panel lists them.
    warnings.extend(said);
    planned.hardware = pieces;
    planned.screw_length = length;
    Ok(planned)
}

/// How far a hole's screw goes: `nut` from a rivet nut's head's top to its
/// open end, `most` how deep it may go into a blind hole that is there.
#[derive(Debug, Clone, Copy, Default)]
struct Reach {
    nut: Option<f64>,
    most: Option<f64>,
}

/// A Rivet nut hole's rivet nut (mitcad#4373): the library component of its
/// head in its row, held by its `seat` frame (under the head, z along the
/// body) on the component's hole frame moved by `lift` onto the profile's
/// face, so that its body goes into the hole and its head lies on the wall
/// under the component.
fn rivet_nut_piece<K: Kernel>(
    doc: &Document<K>,
    library: &HardwareInput,
    planned: &MountRivetNut,
    region: Option<StandardsRegion>,
    hole: &mitcad_model::FrameAt,
    lift: f64,
) -> Result<Piece, ModelError> {
    let part = fastener_part(library, planned.component, &planned.row, region);
    let used = doc.fastener_source(&part)?;
    let (mounts, _) = crate::connect::evaluated(doc, &used, &[])?;
    let own = if mounts.contains_key("seat") {
        Some("seat".to_owned())
    } else {
        own_hold(&used, &mounts).0
    };
    // Held by a mount frame whose z goes into the hole, as the hole frame's
    // does: not flipped (as `holds` holds a screw by its `shaft` frame).
    let along = bears_along_z(&used, own.as_deref());
    let (designation, standard) = used.named(&BTreeMap::new());
    Ok(Piece {
        name: if designation.is_empty() {
            used.def.label()
        } else {
            designation
        },
        source: used,
        values: BTreeMap::new(),
        kind: JointKind::Rigid,
        slide: SlideAxis::Z,
        own,
        own_override: None,
        b: JointOrigin {
            occurrence: OccurrencePath(hole.frame.path.clone()),
            geometry: GeomRef::Datum(hole.frame.feature),
            direction: None,
            frame_override: (lift > 1e-9).then(|| FrameOverride {
                shift: Some([0.0, 0.0, lift]),
                ..FrameOverride::default()
            }),
        },
        flip: !along,
        angle: 0.0,
        slide_value: None,
        record: BuildRecord {
            role: BuildRole::Fastener,
            standard,
            ..BuildRecord::default()
        },
    })
}

/// How deep the profile's first wall is at a hole (`at_host` the hole's
/// frame in the BUILD host, z into the profile): from the side's face to
/// where the hole's axis first leaves the profile's material; and how far
/// it enters the material again beyond it (a tube's far wall), if it does.
///
/// The axis starts outside, so its crossings alternate, entering first:
/// they are read in their order, not by the faces' orientation (mitcad#4533:
/// a tube whose inner faces were oriented into its material had its first
/// leaving at its far wall, and First wall drilled through both walls).
///
/// A mounted component mounted again (an edit, mitcad#4533) has its walls
/// measured on the profile as it was before the mount's own points and
/// holes: its axis would otherwise start in the hole it made, meet no wall
/// there, and an edit would not give the same holes again.
fn first_wall<K: Kernel>(
    doc: &Document<K>,
    site: &HoleSite<K::Shape>,
    at_host: &Transform,
) -> Result<Wall, ModelError> {
    const LEAD: f64 = 0.5;
    let inward = scale(site.normal, -1.0);
    // On the side's or the face's plane.
    let point = site.on_plane(at_host);
    let bounds = crate::place::bounds_of(doc.kernel(), &site.shapes);
    // Past the far side, so that a solid block's is met too.
    let reach = bounds.map_or(1000.0, |b| norm(sub(b.max, b.min)) + 1.0);
    let from = sub(point, scale(inward, LEAD));
    let to = add(point, scale(inward, reach));
    let span = LEAD + reach;
    let mut wall: Option<Wall> = None;
    for shape in &site.shapes {
        let Ok(hits) = doc.kernel().segment_crossings(shape, from, to) else {
            continue;
        };
        if let Some(found) = wall_of_crossings(&hits, span, LEAD)
            && wall.as_ref().is_none_or(|w| found.depth < w.depth)
        {
            wall = Some(found);
        }
    }
    wall.ok_or_else(|| {
        refuse(format!(
            "the hole meets no wall of {} there: choose Through or a distance",
            site.name
        ))
    })
}

/// Where a profile starts and ends along its side `side_local`, from the
/// side frame's origin (mitcad#7311): its length and its bodies, which end
/// cuts can take further than the length. None for one without either.
fn profile_ends<K: Kernel>(
    doc: &Document<K>,
    target: &Target,
    side_local: &Transform,
) -> Option<([f64; 3], f64, f64)> {
    let [origin, x, _, _] = parts(side_local);
    let length = target
        .info
        .length
        .map_or((f64::INFINITY, f64::NEG_INFINITY), |(_, l)| (0.0, l));
    let (start, end) = doc
        .part_bounds(target.info.component)
        .iter()
        .flat_map(BoundingBox::corners)
        .map(|c| dot(sub(c, origin), x))
        .fold(length, |(lo, hi), c| (lo.min(c), hi.max(c)));
    (start <= end).then_some((x, start, end))
}

/// A refusal of a repeat's copy `k` (1 the first after the mount itself) of
/// `count` mounts in all: a hole past the profile's end names the copy, as
/// Count counts them, and what helps a set (mitcad#7311); any other as it is.
fn copy_refusal(error: ModelError, k: u32, count: u32) -> ModelError {
    match error {
        ModelError::Invalid(message) if message == PAST_END => refuse(format!(
            "a hole of copy {} of {count} lies past an end of the profile: choose a lower Count, \
             a smaller Spacing or another Offset",
            k + 1
        )),
        other => other,
    }
}

/// The first of the features a mounted component's mount made (its points
/// and holes), in the timeline's order; none for a component not mounted.
fn own_first_feature<K: Kernel>(doc: &Document<K>, component: ComponentUid) -> Option<FeatureUid> {
    let record = doc
        .assembly()
        .component(component)?
        .build
        .as_ref()
        .filter(|r| r.role == BuildRole::Mounted)?;
    record
        .adds
        .iter()
        .filter_map(|item| match item {
            BuildItem::Feature(f) => Some(*f),
            BuildItem::Component(_) => None,
        })
        .filter_map(|f| doc.state().position(f).map(|p| (p, f)))
        .min()
        .map(|(_, f)| f)
}

/// A profile's first wall at a hole ([`first_wall`]): how deep it is, how
/// far beyond the side the material starts again (a tube's far wall), and
/// every crossing of the hole's axis read, mm from the side.
#[derive(Debug, Clone, PartialEq)]
struct Wall {
    depth: f64,
    far: Option<f64>,
    crossings: Vec<f64>,
}

/// The first wall of a segment's crossings (fractions along it, `span`
/// long, starting `lead` outside the side): where it leaves the material
/// first and where it enters it again, from the side, mm; by their order
/// (see [`first_wall`]). A crossing found twice (on an edge) counts once.
fn wall_of_crossings(hits: &[(f64, bool)], span: f64, lead: f64) -> Option<Wall> {
    let mut at: Vec<f64> = hits.iter().map(|(t, _)| t * span - lead).collect();
    at.sort_by(f64::total_cmp);
    at.dedup_by(|b, a| (*b - *a).abs() < 1e-6);
    let leave = *at.get(1)?;
    (leave > 1e-6).then(|| Wall {
        depth: leave,
        far: at.get(2).copied(),
        crossings: at,
    })
}

/// The hardware of one hole: the screw (its length the next standard one
/// up from what it needs: the component's wall at the hole, the washer,
/// then a tapped hole's engagement, a slot nut's height or a through
/// hole's depth and nut, or a rivet nut's reach from its head's top to its
/// open end, `reach`), the washer, a nut behind a hole drilled through, a
/// slot nut in the slot; each a library part on the hole's frame. A screw
/// too long for a blind hole that is there (`reach.most`) is left out. All
/// of it is named by the standards of `region`.
#[allow(clippy::too_many_arguments)]
fn plan_hardware<K: Kernel>(
    doc: &Document<K>,
    component: ComponentUid,
    (given, region): (&HardwareInput, Option<StandardsRegion>),
    (kind, slot_nut): (ProfileHole, Option<&PartInput>),
    size: &hole_sizes::ScrewSize,
    hole: &mitcad_model::FrameAt,
    turn: f64,
    (depth, room): (Option<f64>, Option<f64>),
    reach: Reach,
    warnings: &mut Vec<String>,
) -> Result<(Vec<Piece>, Option<f64>), ModelError> {
    let label = hole.frame.spec.name.clone();
    let countersunk = given.screw == Screw::Iso10642;
    let washer_on = given.washer && !countersunk;
    let washer = if washer_on {
        washer_thickness(&size.size)
    } else {
        0.0
    };
    // The component's wall at the hole: its own bodies, in the frame's
    // component's coordinates. A frame of a setup still to be made (the
    // preview's `setup`, mitcad#4533) is no feature yet: its component is
    // the one its path ends in (the mounted component for an empty path).
    let owner = doc
        .feature(hole.frame.feature)
        .map(|f| f.component)
        .or_else(|| {
            hole.frame
                .path
                .last()
                .and_then(|o| doc.assembly().occurrence(*o))
                .map(|o| o.component)
        })
        .unwrap_or(component);
    // (The structure's walls, not the wing it is made in, mitcad#7196.)
    let bodies: Vec<K::Shape> = doc
        .physical_component_bodies(owner)
        .into_iter()
        .filter_map(|b| doc.body_shape(b).cloned())
        .collect();
    let far =
        crate::place::bounds_of(doc.kernel(), &bodies).map_or(0.0, |b| norm(sub(b.max, b.min)));
    let head = size.diameter * 0.9;
    let wall = crate::connect::wall_behind(doc, &bodies, &hole.local, head, far)
        .or_else(|| crate::connect::wall_behind(doc, &bodies, &hole.local, size.diameter, far));
    let nut_height = size.nut.1;
    let mut slot_nut_used: Option<SourceUse> = None;
    if kind == ProfileHole::SlotNut
        && let Some(part) = slot_nut
    {
        slot_nut_used = Some(doc.fastener_source(part)?);
    }
    let slot_nut_height = slot_nut_used
        .as_ref()
        .and_then(|used| {
            crate::connect::evaluated(doc, used, &[])
                .ok()
                .and_then(|(_, b)| b)
        })
        .map_or(nut_height, |b| b.max[2] - b.min[2]);
    // A screw in a tube stops short of its far wall (mitcad#4533): its end
    // at most `room` less a millimetre beyond the side.
    const SHORT_OF: f64 = 1.0;
    let most = |wall: f64| match reach.most {
        Some(deep) => Some(wall + washer + deep),
        None => room.map(|r| wall + washer + (r - SHORT_OF).max(depth.unwrap_or(0.0))),
    };
    let mut needed = 0.0;
    let mut longest = None;
    let length = match (given.length, wall) {
        (Some(l), _) => Some(l),
        (None, Some(wall)) => {
            let engaged = match kind {
                // Engaged 1.5 times its diameter, the thread no longer than
                // the wall it is cut in; the screw ends inside a tube.
                ProfileHole::Tapped => match (reach.most, room) {
                    (Some(deep), _) => (ENGAGEMENT * size.diameter).min(deep),
                    (None, Some(r)) => (ENGAGEMENT * size.diameter)
                        .min(r - SHORT_OF)
                        .max(depth.unwrap_or(0.0)),
                    (None, None) => ENGAGEMENT * size.diameter,
                },
                ProfileHole::SlotNut => slot_nut_height,
                // The component lies on the rivet nut's head: the screw
                // goes through the head and the body to the open end.
                ProfileHole::RivetNut => reach.nut.unwrap_or(0.0),
                ProfileHole::Drill => {
                    depth.unwrap_or(0.0)
                        + if given.nut {
                            washer + nut_height + 2.0
                        } else {
                            0.0
                        }
                }
                ProfileHole::None => 0.0,
            };
            needed = wall + washer + engaged;
            longest = if kind == ProfileHole::Tapped {
                most(wall)
            } else {
                None
            };
            screw_length_within(needed, longest)
        }
        (None, None) => {
            warnings.push(format!(
                "the component's wall at the hole {label} is not found: give the screw's length"
            ));
            None
        }
    };
    let Some(length) = length else {
        return Ok((Vec::new(), None));
    };
    let config = format!("{}x{}", size.size, crate::geometry::round(length));
    // A library's screw in its row of the size and length (mitcad#4533).
    let fixed = match &given.screw_part {
        Some(part) => match library_screw(doc, part)? {
            LibraryScrew::Fixed { diameter, length } => Some((diameter, length)),
            LibraryScrew::Rows => None,
        },
        None => None,
    };
    let (screw, length) = match (&given.screw_part, fixed) {
        // A screw of one size keeps its size and length; a hole of
        // another size is said in words.
        (Some(part), Some((diameter, own))) => {
            if (diameter - size.diameter).abs() > 0.05 {
                warnings.push(format!(
                    "the chosen screw is {} mm thick and the hole {label} is for {}: it is \
                     not resized",
                    crate::geometry::round(diameter),
                    size.size
                ));
            }
            (part.clone(), own)
        }
        (Some(part), None) => {
            let (part, own) = library_screw_row(
                doc,
                part,
                &size.size,
                (length, needed, longest),
                &label,
                warnings,
            );
            (part, own.unwrap_or(length))
        }
        // The ISO kind in the parts library's row of the size: the length
        // planned when it has that row, else its next one as for a chosen
        // screw (ISO 4762 M10 starts at 16, M24 at 40); a length given
        // takes its row or the next one up. A size it has no row of keeps
        // the planned row, left out below in words.
        (None, _) => {
            let part = fastener_part(given, given.screw.component(), &config, region);
            let mut unsaid = Vec::new();
            let (part, own) = library_screw_row(
                doc,
                &part,
                &size.size,
                (length, needed.max(length), longest),
                &label,
                &mut unsaid,
            );
            (part, own.unwrap_or(length))
        }
    };
    // A blind hole that is there is not deepened: a screw longer than it is
    // left out (mitcad#6892).
    if let (Some(deep), Some(wall)) = (reach.most, wall)
        && length > wall + washer + deep + 1e-6
    {
        warnings.push(
            "a hole that is there is not deep enough for the screw: it gets no screw".to_owned(),
        );
        return Ok((Vec::new(), None));
    }
    let mut read: Vec<(Hardware, PartInput)> = Vec::new();
    if slot_nut_used.is_some()
        && let Some(part) = slot_nut
    {
        read.push((Hardware::Nut, part.clone()));
    }
    read.push((Hardware::Screw, screw));
    if washer_on {
        let washer = match &given.washer_part {
            Some(part) => part.clone(),
            None => fastener_part(given, "iso7089", &size.size, region),
        };
        read.push((Hardware::Washer, washer));
    }
    for (_, part) in &mut read {
        part.standards_region = part.standards_region.or(region);
    }
    // Read once each: their frames and boxes, as connectors read theirs.
    let mut sources = Vec::new();
    for (kind_of, part) in &read {
        let used = match doc.fastener_source(part) {
            Ok(used) => used,
            Err(e) => {
                warnings.push(format!("the hardware of the hole {label} is left out: {e}"));
                return Ok((Vec::new(), Some(length)));
            }
        };
        // A row the part lacks (`M20x35`) leaves the screws out, said in
        // words, as a part not found does (mitcad#4533).
        let (mounts, bounds) = match crate::connect::evaluated(doc, &used, &[]) {
            Ok(read) => read,
            Err(e) => {
                warnings.push(format!("the hardware of the hole {label} is left out: {e}"));
                return Ok((Vec::new(), Some(length)));
            }
        };
        let (own, in_slot) = own_hold(&used, &mounts);
        let along = bears_along_z(&used, own.as_deref());
        sources.push((
            Held {
                kind: *kind_of,
                in_slot,
                along,
                bounds,
            },
            used,
            own,
        ));
    }
    let held: Vec<Held> = sources
        .iter()
        .map(|(h, _, _)| Held {
            kind: h.kind,
            in_slot: h.in_slot,
            along: h.along,
            bounds: h.bounds,
        })
        .collect();
    let (ways, _) = holds(doc, &bodies, &hole.local, &held);
    let mut pieces = Vec::new();
    for ((h, used, own), (flip, own_override)) in sources.iter().zip(ways) {
        let (designation, standard) = used.named(&BTreeMap::new());
        pieces.push(Piece {
            name: if designation.is_empty() {
                used.def.label()
            } else {
                designation
            },
            source: used.clone(),
            values: BTreeMap::new(),
            kind: JointKind::Rigid,
            slide: SlideAxis::Z,
            own: own.clone(),
            own_override,
            // On the component's hole frame, once its occurrence is known.
            b: JointOrigin {
                occurrence: OccurrencePath(hole.frame.path.clone()),
                geometry: GeomRef::Datum(hole.frame.feature),
                direction: None,
                frame_override: None,
            },
            flip,
            angle: if h.in_slot { turn } else { 0.0 },
            slide_value: None,
            record: BuildRecord {
                role: BuildRole::Fastener,
                standard,
                ..BuildRecord::default()
            },
        });
    }
    // A nut behind a hole drilled through the first wall or a distance:
    // its bearing face against the wall's inside, turned towards it.
    if kind == ProfileHole::Drill && given.nut {
        let nut = fastener_part(given, "iso4032", &size.size, region);
        match doc.fastener_source(&nut) {
            Ok(used) => {
                let (mounts, _) = crate::connect::evaluated(doc, &used, &[])?;
                let (own, _) = own_hold(&used, &mounts);
                let along = bears_along_z(&used, own.as_deref());
                let back = depth.unwrap_or(0.0);
                let (designation, standard) = used.named(&BTreeMap::new());
                pieces.push(Piece {
                    name: if designation.is_empty() {
                        used.def.label()
                    } else {
                        designation
                    },
                    source: used.clone(),
                    values: BTreeMap::new(),
                    kind: JointKind::Rigid,
                    slide: SlideAxis::Z,
                    own,
                    own_override: None,
                    b: JointOrigin {
                        occurrence: OccurrencePath(hole.frame.path.clone()),
                        geometry: GeomRef::Datum(hole.frame.feature),
                        direction: None,
                        frame_override: Some(FrameOverride {
                            shift: Some([0.0, 0.0, back]),
                            ..FrameOverride::default()
                        }),
                    },
                    flip: along,
                    angle: 0.0,
                    slide_value: None,
                    record: BuildRecord {
                        role: BuildRole::Fastener,
                        standard,
                        ..BuildRecord::default()
                    },
                });
            }
            Err(e) => warnings.push(format!("the nut of the hole {label} is left out: {e}")),
        }
    }
    Ok((pieces, Some(length)))
}

/// A Hole feature's definition at a linked point on `plane` (the profile's
/// side frame, the face, or the assembly's plane there), into the material.
fn hole_json(plane: &Value, point: FeatureUid, hole: &BuildMountHole) -> Option<Value> {
    let diameter = hole.drill?;
    let mut def = json!({
        "type": "hole",
        "placement": {"type": "at",
                      "at": {"point": point.to_string(), "plane": plane}},
        "diameter": diameter,
        "extent": match hole.depth {
            Some(depth) => json!({"type": "distance", "depth": depth}),
            None => json!({"type": "through_all"}),
        },
    });
    if let Some(thread) = &hole.thread {
        def["thread"] = json!({"designation": thread});
    }
    // A rivet nut's mounting hole names its size (mitcad#4373).
    if let Some(nut) = &hole.rivet_nut {
        def["rivet_nut"] = json!({"size": nut.size});
    }
    Some(def)
}

/// A linked point an earlier mount made: the hole frame it reads, the
/// hole placed at it, whether it is in the profile mounted on now, and
/// whether this mount took it again.
struct OldHole {
    frame: Option<FeatureUid>,
    point: FeatureUid,
    hole: Option<FeatureUid>,
    here: bool,
    used: bool,
}

/// Makes a planned mount in `state` (see the module documentation): the
/// occurrence placed, the joint, the linked points, the holes and the
/// hardware, and the record. A mounted component mounted again keeps its
/// joint, points and holes (edited in place, matched by their hole frame)
/// and has its hardware made anew. `set` the lead of a repeat.
fn make_mount(
    state: &mut DocState,
    plan: &BuildMountPlan,
    active: ComponentUid,
    set: Option<ComponentUid>,
) -> Result<Mounted, ModelError> {
    let component = plan.component;
    let old = state
        .assembly
        .component(component)
        .and_then(|c| c.build.clone())
        .filter(|r| r.role == BuildRole::Mounted);
    // The occurrence.
    let occurrence = match plan.occurrence {
        Some(o) => o,
        None => state.assembly.place(component, active, plan.placement),
    };
    if let Some(o) = state.assembly.occurrence_mut(occurrence) {
        o.transform = plan.placement;
        o.grounded = false;
    }
    let host_path =
        mitcad_model::internal::links::first_path(&state.assembly, active, None).map_err(refuse)?;
    // The joint.
    let mut joint_def = plan.joint.clone();
    let mut a_path = vec![occurrence];
    a_path.extend(joint_def.a.occurrence.0.iter().copied());
    joint_def.a.occurrence = OccurrencePath(a_path);
    let joint = match old.as_ref().and_then(|r| r.joint) {
        Some(j) if state.position(j).is_some() => {
            state.edit_feature(j, &FeatureDef::Joint(joint_def))?;
            j
        }
        _ => add_feature(state, FeatureDef::Joint(joint_def), active)?,
    };
    // What the old mount made: its points (each with the hole frame it
    // reads and the hole placed at it), its hardware to make anew.
    // Whose the points and holes are (mitcad#6892): the component mounted
    // on, or the assembly's, on a plane of its own.
    let owner = if plan.home.assembly {
        active
    } else {
        plan.target.component
    };
    let old_plane = old
        .iter()
        .flat_map(|r| &r.adds)
        .find_map(|item| match item {
            BuildItem::Feature(f) => state
                .entry(*f)
                .filter(|e| {
                    matches!(e.def, FeatureDef::ConstructionPlane(_)) && e.component == active
                })
                .map(|_| *f),
            BuildItem::Component(_) => None,
        });
    let mut old_pairs: Vec<OldHole> = Vec::new();
    let mut old_hardware: BTreeSet<ComponentUid> = BTreeSet::new();
    let mut old_other: Vec<FeatureUid> = Vec::new();
    if let Some(record) = &old {
        for item in &record.adds {
            match item {
                BuildItem::Component(c) => {
                    old_hardware.insert(*c);
                }
                BuildItem::Feature(f) => match state.entry(*f).map(|e| (e.component, &e.def)) {
                    Some((held_by, FeatureDef::ConstructionPoint(p))) => {
                        let frame = match &p.definition {
                            mitcad_model::features::construction::PointDefinition::Coordinates {
                                frame: GeomRef::Datum(frame),
                                ..
                            } => Some(*frame),
                            _ => None,
                        };
                        old_pairs.push(OldHole {
                            frame,
                            point: *f,
                            hole: None,
                            here: held_by == owner && old_plane.is_some() == plan.home.assembly,
                            used: false,
                        });
                    }
                    Some(_) => old_other.push(*f),
                    None => {}
                },
            }
        }
        // A hole belongs to the point it is placed at.
        for f in old_other.clone() {
            if let Some(FeatureDef::Hole(h)) = state.entry(f).map(|e| &e.def)
                && let mitcad_model::features::HolePlacement::At { at } = &h.placement
                && let Some(GeomRef::Datum(point)) = &at.point
                && let Some(pair) = old_pairs.iter_mut().find(|p| p.point == *point)
            {
                pair.hole = Some(f);
                old_other.retain(|o| *o != f);
            }
        }
    }
    // The points, then the holes, in the component mounted on or in the
    // assembly.
    let owner_path = {
        let mut p = host_path.clone();
        if !plan.home.assembly {
            p.extend(plan.target.path.iter().copied());
        }
        p
    };
    // How the owner reads a frame of the component, `below` it.
    let link_to = |below: &[OccurrenceUid]| {
        let mut source = host_path.clone();
        source.push(occurrence);
        source.extend(below.iter().copied());
        json!({"source": OccurrencePath(source),
               "target": OccurrencePath(owner_path.clone())})
    };
    // The assembly's plane on the face, where the holes start: read from
    // the component's face frame, so that the holes stay under it wherever
    // it and the component mounted on go; its normal out of the material.
    let mut plane = None;
    if plan.home.assembly {
        let frame = plan.face_feature.to_string();
        let def: FeatureDef<ValueInput> = serde_json::from_value(json!({
            "type": "construction_plane",
            "definition": {"type": "offset", "plane": frame, "distance": round_mm(plan.lift)},
            "flip": true,
            "datum_links": {frame: link_to(&plan.face_path)},
        }))
        .map_err(|e| refuse(format!("the mount's plane: {e}")))?;
        let made = match old_plane {
            Some(p) => {
                state.edit_feature(p, &def)?;
                p
            }
            None => {
                let p = add_feature(state, def, active)?;
                state.feature_visibility.insert(p, false);
                p
            }
        };
        plane = Some(made);
    }
    let start: Value = match (&plane, &plan.on) {
        (Some(plane), _) => json!(plane.to_string()),
        (None, MountOn::Side(profile, side)) => {
            json!({"mount": format!("{}:mount({side})", profile.part()?)})
        }
        (None, MountOn::Face(face)) => {
            serde_json::to_value(&face.geometry).map_err(|e| refuse(e.to_string()))?
        }
    };
    let mut points = Vec::new();
    let mut holes = Vec::new();
    let mut used_points = BTreeSet::new();
    let mut used_holes = BTreeSet::new();
    // Each hole's point and the old hole placed at it.
    let mut placed: Vec<(FeatureUid, Option<FeatureUid>)> = Vec::new();
    for hole in &plan.holes {
        let link = link_to(&hole.path);
        // On the hole frame's axis where it meets the profile's side: the
        // lift further along its z (into the profile) under a component on
        // rivet nuts (mitcad#4373).
        let point_def: FeatureDef<ValueInput> = serde_json::from_value(json!({
            "type": "construction_point",
            "definition": {"type": "coordinates", "frame": hole.feature.to_string(),
                           "x": 0, "y": 0, "z": round_mm(plan.lift)},
            "datum_links": {hole.feature.to_string(): link},
        }))
        .map_err(|e| refuse(format!("the mount's linked point: {e}")))?;
        // The old point on the same hole frame, else the next one not used
        // (a Replace's frames are other features: in their order), in the
        // same profile.
        let found = old_pairs
            .iter()
            .position(|p| p.here && !p.used && p.frame == Some(hole.feature))
            .or_else(|| old_pairs.iter().position(|p| p.here && !p.used));
        let reused = found.map(|i| {
            old_pairs[i].used = true;
            (old_pairs[i].point, old_pairs[i].hole)
        });
        let point = match reused {
            Some((p, _)) if state.position(p).is_some() => {
                state.edit_feature(p, &point_def)?;
                p
            }
            // After the joint, which places what it reads; hidden: the
            // hole stands on it, nothing to look at (mitcad#4533).
            _ => {
                let p = add_feature(state, point_def, owner)?;
                state.feature_visibility.insert(p, false);
                p
            }
        };
        used_points.insert(point);
        points.push(point);
        placed.push((point, reused.and_then(|(_, h)| h)));
    }
    // The holes after all the points (the timeline reads joint, points,
    // holes).
    for (hole, (point, old_hole)) in plan.holes.iter().zip(placed) {
        let Some(mut def) = hole_json(&start, point, hole) else {
            continue;
        };
        if plan.home.assembly {
            def["cut_scope"] = cut_scope_json(plan, active, &host_path);
        } else if let Some(body) = plan.body {
            // Only the body clicked, of a component with several.
            def["participants"] = json!([body.to_string()]);
        }
        let def: FeatureDef<ValueInput> =
            serde_json::from_value(def).map_err(|e| refuse(format!("the mount's hole: {e}")))?;
        let uid = match old_hole {
            Some(h) if state.position(h).is_some() => {
                state.edit_feature(h, &def)?;
                h
            }
            _ => add_feature(state, def, owner)?,
        };
        used_holes.insert(uid);
        holes.push(uid);
    }
    // What the old mount made and this one does not: deleted when nothing
    // else uses it, else left (it fails, marked) and reported.
    let mut warnings = plan.warnings.clone();
    let surplus: BTreeSet<FeatureUid> = old_pairs
        .iter()
        .flat_map(|p| std::iter::once(p.point).chain(p.hole))
        .chain(old_other.iter().copied())
        .filter(|f| !used_points.contains(f) && !used_holes.contains(f) && plane != Some(*f))
        .filter(|f| state.position(*f).is_some())
        .collect();
    let mut kept = Vec::new();
    if !surplus.is_empty() {
        let foreign: BTreeSet<FeatureUid> = state
            .dependents(&surplus)
            .into_iter()
            .filter(|d| !surplus.contains(d))
            .collect();
        // What other features use stays (Replace's never-delete rule), the
        // point a kept hole stands on with it.
        let mut free = surplus.clone();
        for f in &surplus {
            if state
                .dependents(&BTreeSet::from([*f]))
                .iter()
                .any(|d| foreign.contains(d))
            {
                free.remove(f);
                kept.push(*f);
            }
        }
        if !free.is_empty() {
            state.remove_features(&free);
        }
        if !kept.is_empty() {
            warnings.push(format!(
                "Holes of {} that its mount no longer needs stay: other features use them.",
                plan.name
            ));
        }
    }
    // The hardware: the old taken away, the new made.
    if !old_hardware.is_empty() {
        let alive: BTreeSet<ComponentUid> = old_hardware
            .into_iter()
            .filter(|c| state.assembly.exists(*c))
            .collect();
        state.delete_components(alive);
    }
    let mut hardware = Vec::new();
    for hole in &plan.holes {
        for piece in &hole.hardware {
            let mut piece = piece.clone();
            let mut path = vec![occurrence];
            path.extend(piece.b.occurrence.0.iter().copied());
            piece.b.occurrence = OccurrencePath(path);
            piece.record.added_by = Some(component);
            let (c, _, _) = make_piece(state, &piece, active)?;
            hardware.push(c);
        }
    }
    // The record.
    let mut adds: Vec<BuildItem> = plane
        .iter()
        .chain(&points)
        .chain(&holes)
        .chain(&kept)
        .map(|f| BuildItem::Feature(*f))
        .collect();
    adds.extend(hardware.iter().map(|c| BuildItem::Component(*c)));
    let record = BuildRecord {
        role: BuildRole::Mounted,
        joint: Some(joint),
        adds,
        from: plan.side().map(|_| plan.from),
        set: set.or_else(|| old.as_ref().and_then(|r| r.set)),
        mount: Some(plan.record.clone()),
        // A repeat's or a pattern's copy is one the mount made (mitcad#4578:
        // the timeline's cell holds its features); a mount made again keeps
        // it.
        copied: set.is_some() || old.as_ref().is_some_and(|r| r.copied),
        // The series it is in (mitcad#7328, `mount_sets.rs`).
        spacing: old.as_ref().and_then(|r| r.spacing.clone()),
        ..BuildRecord::default()
    };
    if let Some(c) = state.assembly.component_mut(component) {
        c.build = Some(record);
    }
    Ok(Mounted {
        component,
        occurrence: Some(occurrence),
        joint: Some(joint),
        plane,
        points,
        holes,
        hardware,
        warnings,
        copies: Vec::new(),
    })
}

/// The scope of a mount's hole made in the assembly `active` (mitcad#6892):
/// it machines the occurrence clicked only (the body clicked only, of a
/// component with several) and goes with the mounted component.
fn cut_scope_json(
    plan: &BuildMountPlan,
    active: ComponentUid,
    host_path: &[OccurrenceUid],
) -> Value {
    let target = json!({"component": plan.target.component,
                        "occurrence": OccurrencePath(plan.target.root_path.clone())});
    let mut targets = json!({"type": "explicit", "included": [target]});
    if let Some(body) = plan.body {
        let mut picked = target;
        picked["body"] = json!(body);
        targets["bodies"] = json!([picked]);
    }
    json!({
        "context": {"component": active, "occurrence": OccurrencePath(host_path.to_vec())},
        "targets": targets,
        "follows": true,
    })
}

/// The plans of a repeat's copies (mitcad#4606: Mount Component's preview
/// draws each where it goes): copy k at the first's offset plus k times the
/// distance ([`copy_offset`]: towards end A from end B), with the first's fields, as
/// `build_mount`'s repeat mounts them; none without a repeat of two or
/// more. `plan` is the first's.
pub fn repeat_plans<K: Kernel>(
    doc: &Document<K>,
    input: &BuildMountInput,
    plan: &BuildMountPlan,
) -> Result<Vec<BuildMountPlan>, ModelError> {
    let Some(repeat) = input.repeat.as_ref().filter(|r| r.count > 1) else {
        return Ok(Vec::new());
    };
    if repeat.count > 1000 {
        return Err(refuse("a repeat makes at most 1000 copies"));
    }
    let step = value_in(doc, &repeat.distance, Unit::MM)?;
    (1..repeat.count)
        .map(|k| {
            plan_copy(doc, &copy_fields(input, plan, step, k), plan.occurrence)
                .map_err(|e| copy_refusal(e, k, repeat.count))
        })
        .collect()
}

/// Where a mount plan moves its component from where the design has it
/// now (mitcad#4533: the preview draws the component there): the rigid move
/// in the design's coordinates and the occurrence's path from the root;
/// None when the mount makes a new occurrence.
pub fn plan_move<K: Kernel>(
    doc: &Document<K>,
    plan: &BuildMountPlan,
) -> Option<(Transform, OccurrencePath)> {
    let occurrence = plan.occurrence?;
    let a = doc.assembly();
    // Only an occurrence of the BUILD host, which `placement` is in.
    if a.occurrence(occurrence)?.parent != doc.build_host() {
        return None;
    }
    let mut path = mitcad_model::internal::links::first_path(a, doc.build_host(), None).ok()?;
    path.push(occurrence);
    // Where its bodies are drawn now: as its joints, moves and turns place
    // it, not its own transform (mitcad#4533: a mounted copy's ghost
    // floated off the profile).
    let now = doc.path_transform(&path);
    let moved = doc
        .host_placement()
        .after(&plan.placement)
        .after(&inverse(&now));
    Some((moved, OccurrencePath(path)))
}

/// The JSON of a mount plan (`build_mount_preview`): where the component
/// goes, the profile's ends its `from` names (mitcad#6293), its holes and
/// the hardware, in the design's coordinates.
pub fn plan_json(plan: &BuildMountPlan, host: &Transform) -> Value {
    let world = |t: &Transform| host.after(t);
    let frame_json = |t: &Transform| {
        let [o, x, y, z] = parts(&world(t));
        json!({"origin": o, "x": x, "y": y, "z": z})
    };
    let from_ends = match &plan.on {
        MountOn::Side(profile, side) => profile.info.mount(side).map(|side| {
            let (a, b) = from_ends_of(&profile.info, side, parts(side)[1]);
            let place = world(&plan.target.placement);
            json!({"a": place.apply_point(a), "b": b.map(|b| place.apply_point(b))})
        }),
        MountOn::Face(_) => None,
    };
    json!({
        "component": plan.component,
        "name": plan.name,
        // The component mounted on, and whether on a profile's side or on
        // a flat face (mitcad#6892).
        "target": plan.target.component,
        "target_name": plan.target.name,
        "profile": plan.side().map(|_| plan.target.component),
        "side": plan.side(),
        "on_face": plan.on_face().map(|f| face_mount_json(f, host)),
        "holes_in": plan.home.choice,
        "holes_in_assembly": plan.home.assembly,
        "holes_note": plan.home.note,
        "blocked": plan.blocked.as_ref().map(|(message, holes)| json!({
            "message": message,
            "holes": holes.iter().map(|k| json!({
                "index": k,
                "frame": plan.holes[*k].frame,
                "at": frame_json(&plan.holes[*k].at),
            })).collect::<Vec<_>>(),
        })),
        "face": plan.face,
        "from": plan.side().map(|_| plan.from.as_str()),
        "offset": plan.side().map(|_| plan.offset),
        "from_ends": from_ends,
        "lift": plan.lift,
        "placement": frame_json(&plan.placement),
        "holes": plan.holes.iter().map(|h| json!({
            "frame": h.frame,
            "diameter": h.diameter,
            "kind": h.kind.as_str(),
            "size": h.size,
            "drill": h.drill,
            "thread": h.thread,
            "depth": h.depth,
            "over_slot": h.over_slot.is_some(),
            "at": frame_json(&h.at),
            "screw_length": h.screw_length,
            // The hole that is there already, used as it is (mitcad#6892),
            // and how the hole fits the face.
            "existing": h.existing.as_ref().map(|e| json!({
                "diameter": e.diameter,
                "thread": e.thread.as_ref().map(|t| t.designation.clone()),
                "size": e.thread.as_ref().and_then(|t| t.size.clone()),
                "imported": e.thread.as_ref().is_some_and(|t| t.imported),
                "depth": e.blind().then_some(e.wall),
            })),
            "fit": match h.fit {
                FaceFit::Fits => "fits",
                FaceFit::BreaksEdge => "breaks_edge",
                FaceFit::NoMaterial => "no_material",
            },
            "crossings": h.crossings,
            "hardware": h.hardware.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
            "rivet_nut": h.rivet_nut.as_ref().map(|r| json!({
                "size": r.size,
                "head": r.head,
                "material": r.material,
                "wall": r.wall,
                "grip": r.grip.name(),
                "component": r.component,
                "row": r.row,
                "reach": r.reach,
            })),
        })).collect::<Vec<_>>(),
        "warnings": plan.warnings,
    })
}
