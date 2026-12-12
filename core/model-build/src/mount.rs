// SPDX-License-Identifier: MIT
//! Mount Component (mitcad#4345; `commands.md`, "Mount Component"): any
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

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{FRAC_PI_2, PI};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::connect::{
    Hardware, Held, HostSlot, Piece, bears_along_z, holds, host_slots, make_piece, over_slot,
    own_hold,
};
use crate::geometry::{add, dot, inverse, norm, parts, scale, sub};
use crate::place::{
    PartInput, PlaceAt, Placed, SourceUse, Target, add_feature, offset_of, reach_along_x, refuse,
    slide_of, slide_value_of, value_in,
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
use mitcad_model::transform::Transform;
use mitcad_model::{DocState, Document, ModelError};

/// The fasteners' library when `hardware` names none: MitCad's component
/// library (`docs/libraries.md`, "MitCad's component library").
pub const PARTS_LIBRARY: &str = "mitcad-parts";
pub const PARTS_URL: &str = "https://github.com/mitcad/parts.git";

/// How deep a hole's thread engages at least, in the screw's diameters.
const ENGAGEMENT: f64 = 1.5;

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
}

/// More copies along the profile (K6): `count` in all (the first
/// included), each `distance` further along from the one before, towards
/// end B (a negative distance towards end A); each its own component,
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
    /// far face from end B, its middle from the profile's middle).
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
    /// The component's face frame; its first one when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<String>,
    /// Its hole frames used; all of them when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holes: Option<Vec<String>>,
    #[serde(default)]
    pub hole: ProfileHoleInput,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hardware: Option<HardwareInput>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat: Option<RepeatInput>,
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
    pub target: Target,
    /// The profile's side frame the component lies on.
    pub side: String,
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
    /// What the record keeps (`mount`).
    pub record: Value,
}

/// What a mount made.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mounted {
    pub component: ComponentUid,
    pub occurrence: Option<OccurrenceUid>,
    pub joint: Option<FeatureUid>,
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
            .points
            .iter()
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

/// A library fastener as a part input: `component` in the row `config`.
fn fastener_part(hardware: &HardwareInput, component: &str, config: &str) -> PartInput {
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
    }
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
}

impl<K: Kernel> MountBuild<K> for Document<K> {
    fn plan_mount_component(&self, input: &BuildMountInput) -> Result<BuildMountPlan, ModelError> {
        plan_mount(self, input, None)
    }

    fn build_mount(&mut self, input: &BuildMountInput) -> Result<Mounted, ModelError> {
        let plan = self.plan_mount_component(input)?;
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
                let (copy, copy_occurrence) = doc.paste_new(occurrence, None)?;
                let mut fields = input.clone();
                fields.component = copy.to_string();
                fields.repeat = None;
                fields.at.point = None;
                let base = plan.offset;
                let along = match plan.from {
                    SideFrom::B => base - step * f64::from(k),
                    _ => base + step * f64::from(k),
                };
                fields.at.from = Some(plan.from);
                fields.at.offset = Some(ValueInput::Number(along));
                let copy_plan = plan_mount(doc, &fields, Some(copy_occurrence))?;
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

    fn mounted_components(&self) -> Vec<(ComponentUid, Value)> {
        self.assembly()
            .components
            .iter()
            .filter_map(|c| {
                let record = c.build.as_ref()?;
                (record.role == BuildRole::Mounted)
                    .then(|| (c.uid, record.mount.clone().unwrap_or(Value::Null)))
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
        mount_before_replace(self, old, new, false)
    }

    fn build_mount_before_replace_later(
        &mut self,
        old: ComponentUid,
        new: ComponentUid,
    ) -> Result<(), ModelError> {
        mount_before_replace(self, old, new, true)
    }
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
    let lead = info.record.set.unwrap_or(component);
    let lead_info = mounted(doc, lead)?;
    let members: Vec<ComponentUid> = doc
        .set_members(lead)
        .into_iter()
        .filter(|c| *c != lead)
        .collect();
    // The count and distance asked for, over those the set has.
    let stored: Option<RepeatInput> = lead_info
        .record
        .mount
        .as_ref()
        .and_then(|m| m.get("repeat"))
        .and_then(|r| serde_json::from_value(r.clone()).ok());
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
        let base: ValueInput = base_fields
            .get("at")
            .and_then(|a| a.get("offset"))
            .and_then(|o| serde_json::from_value(o.clone()).ok())
            .ok_or_else(|| refuse("the set's first mount has no offset"))?;
        let base = value_in(doc, &base, Unit::MM)?;
        // Each copy's fields: the first's, at its own place.
        let fields_at = |k: u32| {
            let along = match from {
                SideFrom::B => base - step * f64::from(k),
                _ => base + step * f64::from(k),
            };
            let mut fields = base_fields.clone();
            if let Some(o) = fields.as_object_mut() {
                o.remove("repeat");
                if let Some(at) = o.get_mut("at").and_then(Value::as_object_mut) {
                    at.insert("from".to_owned(), json!(from.as_str()));
                    at.insert("offset".to_owned(), json!(round_mm(along)));
                }
            }
            fields
        };
        let mut copies = vec![lead];
        for k in 1..count {
            let fields = fields_at(k);
            let made = match members.get(k as usize - 1) {
                Some(copy) => mount_again(doc, *copy, &fields, Some(label.clone()))?,
                None => {
                    let occurrence = first
                        .occurrence
                        .ok_or_else(|| refuse("the mounted component has no occurrence to copy"))?;
                    let (copy, copy_occurrence) = doc.paste_new(occurrence, None)?;
                    let mut fields = fields;
                    fields["component"] = json!(copy.to_string());
                    let input: BuildMountInput = serde_json::from_value(fields)
                        .map_err(|e| refuse(format!("the mount's fields: {e}")))?;
                    let plan = plan_mount(doc, &input, Some(copy_occurrence))?;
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

/// [`MountBuild::build_mount_before_replace`]; with `set_up_later`
/// (mitcad#4374: Replace's `mount_setup`, and a mount done again on its own
/// component) a replacement without a mount setup is not refused.
fn mount_before_replace<K: Kernel>(
    doc: &mut Document<K>,
    old: ComponentUid,
    new: ComponentUid,
    set_up_later: bool,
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
    // refuses it.
    if !set_up_later && !doc.has_mount_setup(new) {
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
        .find(|e| below.contains(&e.component))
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
    let mut fields = info.record.mount.clone().unwrap_or_else(|| json!({}));
    if let (Some(into), Some(over)) = (fields.as_object_mut(), change.as_object()) {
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
    let plan = plan_mount(doc, &input, occurrence)?;
    let active = doc.build_host();
    let label = label.unwrap_or_else(|| format!("Edit {}", plan.name));
    doc.as_one_step(|doc| {
        // What the mount made reads the component's frames: after them, also
        // when its setup was given after a Replace (mitcad#4374).
        mount_before_replace(doc, component, component, true)?;
        doc.apply(|state| {
            let made = make_mount(state, &plan, active, None)?;
            Ok((label, made))
        })
    })
}

/// [`MountBuild::mounts_out_of_date`]: each mounted component whose linked
/// points read its hole frames elsewhere than they are at the marker.
fn mounts_out_of_date<K: Kernel>(doc: &Document<K>) -> Vec<OutOfDate> {
    let mut out = Vec::new();
    for info in doc.build_parts_info() {
        if info.record.role != BuildRole::Mounted {
            continue;
        }
        let Some(path) = doc.placed_in_host(info.component) else {
            continue;
        };
        let frames = doc.frames_under(info.component);
        let placement = doc.path_transform(&path);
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
            let Some(profile) = doc.placed_in_host(entry.component) else {
                continue;
            };
            let seen = doc.path_transform(&profile).apply_point(read.point);
            // The point's coordinates in the hole frame: on the profile's
            // face under a component lifted on rivet nuts (mitcad#4373).
            let local = [x, y, z].map(|id| doc.parameters().value(*id).unwrap_or(0.0));
            let there = placement.after(&now.at).apply_point(local);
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
    let features: Vec<FeatureUid> = info
        .record
        .adds
        .iter()
        .filter_map(|item| match item {
            BuildItem::Feature(f) => Some(*f),
            BuildItem::Component(_) => None,
        })
        .collect();
    let label = format!("Bring the holes of {} along", info.name);
    doc.apply(|state| {
        // Points first, then holes, in their order, at the marker.
        for uid in &features {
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
fn component_of<K: Kernel>(doc: &Document<K>, text: &str) -> Result<ComponentUid, ModelError> {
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
    let host = doc.build_host();
    if component == host || a.contains(component, host) {
        return Err(refuse(format!(
            "{name} holds the component the Build parts go in: mount another component"
        )));
    }
    // Its mount setup: the face frame and the hole frames.
    let frames = doc.frames_under(component);
    let faces: Vec<_> = frames
        .iter()
        .filter(|f| f.frame.spec.kind == MountKind::Face)
        .collect();
    let face = match &input.face {
        Some(wanted) => faces
            .iter()
            .find(|f| &f.frame.spec.name == wanted)
            .ok_or_else(|| refuse(format!("{name} has no mount face {wanted}")))?,
        None => faces.first().ok_or_else(|| {
            refuse(format!(
                "{name} has no mount setup: pick the face it lies on and its mount holes first"
            ))
        })?,
    };
    let holes: Vec<_> = frames
        .iter()
        .filter(|f| f.frame.spec.kind == MountKind::Hole && f.frame.spec.diameter_mm().is_some())
        .filter(|f| {
            input
                .holes
                .as_ref()
                .is_none_or(|names| names.contains(&f.frame.spec.name))
        })
        .collect();
    if holes.is_empty() {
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
    // The profile and its side.
    let at = &input.at;
    let path = doc.path_from_host(&at.occurrence)?;
    let target = doc
        .target(&path)
        .filter(|t| t.info.meta.role == BuildRole::Profile && t.info.part.is_some())
        .ok_or_else(|| refuse("pick a side of a profile placed with the Build tab"))?;
    let side = match &input.side {
        Some(side) => side.clone(),
        None => {
            let face_pick = match &at.geometry {
                Some(GeomRef::Face { body, face }) => Some((*body, face.clone())),
                _ => None,
            };
            let local = at.point.map(|p| inverse(&target.placement).apply_point(p));
            let picked = doc.pick_slot(&target, face_pick.as_ref(), local, true)?;
            // Centred across a side with two or more slots.
            crate::frame_side(&picked)
                .map(crate::side_middle_name)
                .filter(|m| target.info.middles.contains_key(m))
                .unwrap_or(picked)
        }
    };
    let side_local = *target
        .info
        .mount(&side)
        .ok_or_else(|| refuse(format!("{} has no frame {side}", target.info.name)))?;
    // The policy: the profile's component links to the component's frames.
    let policy = doc.assembly().policy(target.info.component);
    if !policy.reference_others {
        return Err(refuse(format!(
            "{}'s design policy keeps it from referencing other components: its holes cannot \
             follow {name}; allow it to reference others",
            target.info.name
        )));
    }
    let from_policy = doc.assembly().policy(component);
    if !from_policy.references_from_others {
        return Err(refuse(format!(
            "{name}'s design policy keeps other components from referencing it: the profile's \
             holes cannot follow it; allow references from others"
        )));
    }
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
    // Its reach along the side from its face frame (Build's side
    // placements measure from its near and far faces).
    let bounds = component_bounds(doc, component);
    let (near, far) = reach_along_x(bounds.as_ref(), &face.at, turn, true);
    let length = target.info.length.map(|(_, l)| l);
    let length_name = target.info.length.map(|(id, _)| doc.parameters().name(id));
    let mut warnings = Vec::new();
    let (from, offset, tx) = match &at.offset {
        Some(given) => {
            let from = at.from.unwrap_or_default();
            if from == SideFrom::Gap {
                return Err(refuse(
                    "a mounted component is measured from end A, end B or the middle",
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
            "{name} reaches past an end of {}",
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
            occurrence: OccurrencePath(Vec::new()),
            geometry: GeomRef::Datum(face.frame.feature),
            direction: None,
            frame_override: None,
        },
        b: target.origin(&side)?,
        x_offset: small(shift[0]),
        y_offset: small(shift[1]),
        offset: small(shift[2]),
        angle: (turn.rem_euclid(2.0 * PI) > 1e-9).then_some(ValueInput::Number(turn)),
        flip: true,
        limits: BTreeMap::new(),
        position: BTreeMap::from([(Motion::Tx, slide)]),
        start: BTreeMap::new(),
    };
    // The occurrence it places.
    let occurrence = match occurrence {
        Some(o) => Some(o),
        None => free_occurrence(doc, component, host)?,
    };
    // The holes.
    let slots = host_slots(doc);
    let mut planned = Vec::new();
    for hole in holes {
        // The hole frame on the side's face: its z points into the
        // profile, past the lift.
        let at_host = placement
            .after(&hole.at)
            .after(&Transform::translation([0.0, 0.0, lift]));
        planned.push(plan_hole(
            doc,
            input,
            &target,
            &side_local,
            hole,
            at_host,
            lift,
            &slots,
            &mut warnings,
        )?);
    }
    let mut record = serde_json::to_value(input).map_err(|e| refuse(e.to_string()))?;
    if let Some(o) = record.as_object_mut() {
        o.remove("component");
        // A repeat's first mount keeps its count and distance, so that
        // the set is edited as one (mitcad#4374).
        if input.repeat.as_ref().is_none_or(|r| r.count <= 1) {
            o.remove("repeat");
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
    Ok(BuildMountPlan {
        component,
        name,
        occurrence,
        target,
        side,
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
        record,
    })
}

/// A length rounded to a micrometre (a click's offset).
fn round_mm(v: f64) -> f64 {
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
fn free_occurrence<K: Kernel>(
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

/// Plans one hole: what the profile gets there and the hardware.
/// `at_host` is the hole's frame on the profile's side, `lift` how far the
/// component's hole frame lies off it (on rivet nuts' heads).
#[allow(clippy::too_many_arguments)]
fn plan_hole<K: Kernel>(
    doc: &Document<K>,
    input: &BuildMountInput,
    target: &Target,
    side_local: &Transform,
    hole: &mitcad_model::FrameAt,
    at_host: Transform,
    lift: f64,
    slots: &[HostSlot],
    warnings: &mut Vec<String>,
) -> Result<BuildMountHole, ModelError> {
    let label = &hole.frame.spec.name;
    let diameter = hole.frame.spec.diameter_mm().unwrap_or(0.0);
    let over = over_slot(&at_host, slots);
    let kind = input.hole.kind.unwrap_or(if over.is_some() {
        ProfileHole::SlotNut
    } else {
        ProfileHole::Drill
    });
    if kind == ProfileHole::SlotNut && over.is_none() {
        return Err(refuse(format!(
            "the hole {label} lies over no slot of the profile: choose Drill or Tapped there"
        )));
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
        let wall = first_wall(doc, target, side_local, &at_host).map_err(|_| {
            refuse(format!(
                "the hole {label} meets no wall of {} there, and a rivet nut needs a wall to grip",
                target.info.name
            ))
        })?;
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
    let size = match &rivet {
        Some((nut, _)) => Some(hole_sizes::lookup(&nut.size).map_err(refuse)?),
        None => screw_size_for(diameter),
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
    // Its depth: through the first wall, the profile, or a distance.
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
        (_, HoleDepth::FirstWall) => Some(first_wall(doc, target, side_local, &at_host)?),
    };
    // The hardware: a Rivet nut hole's rivet nut whether screws are asked
    // for or not, then the screws.
    let mut hardware = Vec::new();
    let mut screw_length = None;
    if let Some((_, planned)) = &rivet {
        let library = input.hardware.clone().unwrap_or_default();
        match rivet_nut_piece(doc, &library, planned, hole, lift) {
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
                    let found = slot_nut_for(doc, target.info.meta.system.as_ref(), &size.size);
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
                given,
                (kind, slot_nut.as_ref()),
                size,
                hole,
                over.unwrap_or(0.0),
                depth,
                rivet.as_ref().map(|(_, r)| r.reach),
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
    })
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
    hole: &mitcad_model::FrameAt,
    lift: f64,
) -> Result<Piece, ModelError> {
    let part = fastener_part(library, planned.component, &planned.row);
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
    let designation =
        crate::parts::designation(&used.def, used.config.as_deref(), &BTreeMap::new());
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
            ..BuildRecord::default()
        },
    })
}

/// How deep the profile's first wall is at a hole (`at_host` the hole's
/// frame in the BUILD host, z into the profile): from the side's face to
/// where the hole's axis first leaves the profile's material.
fn first_wall<K: Kernel>(
    doc: &Document<K>,
    target: &Target,
    side_local: &Transform,
    at_host: &Transform,
) -> Result<f64, ModelError> {
    const LEAD: f64 = 0.5;
    let to_profile = inverse(&target.placement);
    let [_, _, _, z] = parts(side_local);
    let inward = scale(z, -1.0);
    let point = to_profile.apply_point(at_host.translation);
    // On the side's plane.
    let point = sub(point, scale(z, dot(sub(point, side_local.translation), z)));
    let bounds = doc.part_bounds(target.info.component);
    let reach = bounds.map_or(1000.0, |b| norm(sub(b.max, b.min)));
    let from = sub(point, scale(inward, LEAD));
    let to = add(point, scale(inward, reach));
    let span = LEAD + reach;
    let mut wall: Option<f64> = None;
    for body in doc.component_bodies(target.info.component) {
        let Some(shape) = doc.body_shape(body) else {
            continue;
        };
        let Ok(hits) = doc.kernel().segment_crossings(shape, from, to) else {
            continue;
        };
        if let Some((t, _)) = hits.iter().find(|(_, enters)| !*enters) {
            let leave = t * span - LEAD;
            if leave > 1e-6 {
                wall = Some(wall.map_or(leave, |w| w.min(leave)));
            }
        }
    }
    wall.ok_or_else(|| {
        refuse(format!(
            "the hole meets no wall of {} there: choose Through Profile or a distance",
            target.info.name
        ))
    })
}

/// The hardware of one hole: the screw (its length the next standard one
/// up from what it needs: the component's wall at the hole, the washer,
/// then a tapped hole's engagement, a slot nut's height or a through
/// hole's depth and nut, or a rivet nut's `nut_reach` from its head's top to
/// its open end), the washer, a nut behind a hole drilled through, a slot
/// nut in the slot; each a library part on the hole's frame.
#[allow(clippy::too_many_arguments)]
fn plan_hardware<K: Kernel>(
    doc: &Document<K>,
    given: &HardwareInput,
    (kind, slot_nut): (ProfileHole, Option<&PartInput>),
    size: &hole_sizes::ScrewSize,
    hole: &mitcad_model::FrameAt,
    turn: f64,
    depth: Option<f64>,
    nut_reach: Option<f64>,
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
    // component's coordinates.
    let owner = doc
        .feature(hole.frame.feature)
        .map(|f| f.component)
        .ok_or_else(|| refuse(format!("the hole frame {label} is gone")))?;
    let bodies: Vec<K::Shape> = doc
        .component_bodies(owner)
        .into_iter()
        .filter_map(|b| doc.body_shape(b).cloned())
        .collect();
    let reach =
        crate::place::bounds_of(doc.kernel(), &bodies).map_or(0.0, |b| norm(sub(b.max, b.min)));
    let head = size.diameter * 0.9;
    let wall = crate::connect::wall_behind(doc, &bodies, &hole.local, head, reach)
        .or_else(|| crate::connect::wall_behind(doc, &bodies, &hole.local, size.diameter, reach));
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
    let length = match (given.length, wall) {
        (Some(l), _) => Some(l),
        (None, Some(wall)) => {
            let engaged = match kind {
                ProfileHole::Tapped => ENGAGEMENT * size.diameter,
                ProfileHole::SlotNut => slot_nut_height,
                // The component lies on the rivet nut's head: the screw
                // goes through the head and the body to the open end.
                ProfileHole::RivetNut => nut_reach.unwrap_or(0.0),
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
            screw_length(wall + washer + engaged)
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
    let screw = match &given.screw_part {
        Some(part) => part.clone(),
        None => fastener_part(given, given.screw.component(), &config),
    };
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
            None => fastener_part(given, "iso7089", &size.size),
        };
        read.push((Hardware::Washer, washer));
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
        let (mounts, bounds) = crate::connect::evaluated(doc, &used, &[])?;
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
        let designation =
            crate::parts::designation(&used.def, used.config.as_deref(), &BTreeMap::new());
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
                ..BuildRecord::default()
            },
        });
    }
    // A nut behind a hole drilled through the first wall or a distance:
    // its bearing face against the wall's inside, turned towards it.
    if kind == ProfileHole::Drill && given.nut {
        let nut = fastener_part(given, "iso4032", &size.size);
        match doc.fastener_source(&nut) {
            Ok(used) => {
                let (mounts, _) = crate::connect::evaluated(doc, &used, &[])?;
                let (own, _) = own_hold(&used, &mounts);
                let along = bears_along_z(&used, own.as_deref());
                let back = depth.unwrap_or(0.0);
                let designation =
                    crate::parts::designation(&used.def, used.config.as_deref(), &BTreeMap::new());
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
                        ..BuildRecord::default()
                    },
                });
            }
            Err(e) => warnings.push(format!("the nut of the hole {label} is left out: {e}")),
        }
    }
    Ok((pieces, Some(length)))
}

/// A Hole feature's definition at a linked point on the profile's side
/// frame, into the profile.
fn hole_json(
    part: FeatureUid,
    side: &str,
    point: FeatureUid,
    hole: &BuildMountHole,
) -> Option<Value> {
    let diameter = hole.drill?;
    let mut def = json!({
        "type": "hole",
        "placement": {"type": "at",
                      "at": {"point": point.to_string(),
                             "plane": {"mount": format!("{part}:mount({side})")}}},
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
    a_path.extend(plan.face_path.iter().copied());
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
    let profile = plan.target.info.component;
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
                    Some((owner, FeatureDef::ConstructionPoint(p))) => {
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
                            here: owner == profile,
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
    // The points, then the holes, in the profile's component.
    let part = plan.target.part()?;
    let profile_path = {
        let mut p = host_path.clone();
        p.extend(plan.target.path.iter().copied());
        p
    };
    let mut points = Vec::new();
    let mut holes = Vec::new();
    let mut used_points = BTreeSet::new();
    let mut used_holes = BTreeSet::new();
    // Each hole's point and the old hole placed at it.
    let mut placed: Vec<(FeatureUid, Option<FeatureUid>)> = Vec::new();
    for hole in &plan.holes {
        let mut source = host_path.clone();
        source.push(occurrence);
        source.extend(hole.path.iter().copied());
        let link = json!({"source": OccurrencePath(source),
                          "target": OccurrencePath(profile_path.clone())});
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
            // After the joint, which places what it reads.
            _ => add_feature(state, point_def, profile)?,
        };
        used_points.insert(point);
        points.push(point);
        placed.push((point, reused.and_then(|(_, h)| h)));
    }
    // The holes after all the points (the timeline reads joint, points,
    // holes).
    for (hole, (point, old_hole)) in plan.holes.iter().zip(placed) {
        let Some(def) = hole_json(part, &plan.side, point, hole) else {
            continue;
        };
        let def: FeatureDef<ValueInput> =
            serde_json::from_value(def).map_err(|e| refuse(format!("the mount's hole: {e}")))?;
        let uid = match old_hole {
            Some(h) if state.position(h).is_some() => {
                state.edit_feature(h, &def)?;
                h
            }
            _ => add_feature(state, def, profile)?,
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
        .filter(|f| !used_points.contains(f) && !used_holes.contains(f))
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
    let mut adds: Vec<BuildItem> = points
        .iter()
        .chain(&holes)
        .chain(&kept)
        .map(|f| BuildItem::Feature(*f))
        .collect();
    adds.extend(hardware.iter().map(|c| BuildItem::Component(*c)));
    let record = BuildRecord {
        role: BuildRole::Mounted,
        joint: Some(joint),
        adds,
        from: Some(plan.from),
        set: set.or_else(|| old.as_ref().and_then(|r| r.set)),
        mount: Some(plan.record.clone()),
        ..BuildRecord::default()
    };
    if let Some(c) = state.assembly.component_mut(component) {
        c.build = Some(record);
    }
    Ok(Mounted {
        component,
        occurrence: Some(occurrence),
        joint: Some(joint),
        points,
        holes,
        hardware,
        warnings,
        copies: Vec::new(),
    })
}

/// The JSON of a mount plan (`build_mount_preview`): where the component
/// goes, its holes and the hardware, in the design's coordinates.
pub fn plan_json(plan: &BuildMountPlan, host: &Transform) -> Value {
    let world = |t: &Transform| host.after(t);
    let frame_json = |t: &Transform| {
        let [o, x, y, z] = parts(&world(t));
        json!({"origin": o, "x": x, "y": y, "z": z})
    };
    json!({
        "component": plan.component,
        "name": plan.name,
        "profile": plan.target.info.component,
        "side": plan.side,
        "face": plan.face,
        "from": plan.from.as_str(),
        "offset": plan.offset,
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
