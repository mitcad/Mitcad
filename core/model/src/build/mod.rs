// SPDX-License-Identifier: MIT
//! The BUILD tab's assemblies of slot profiles (mitcad#375; `reference/build.md`,
//! "BUILD: profile assemblies"): what the design file keeps of them. The
//! library parts a design keeps once as its **sources**, what a library's
//! `build` block says about a part ([`BuildMeta`], `docs/libraries.md`,
//! "BUILD parts"), what BUILD records on the components it makes
//! ([`BuildRecord`]), what BUILD reads of a placed part (`part_info.rs`:
//! the parts list and the properties use it), and the vector helpers the
//! features share. The commands' planning (placing, editing, connecting,
//! panels, removing, the junctions and the cut list) is the crate
//! `mitcad-model-build` above the model (mitcad#777).
//!
//! Everything BUILD makes is ordinary design content: components,
//! occurrences, `derived_part` and `bound_length` features
//! (`features/derived_part.rs`, `features/bound_length.rs`), joints and
//! parameters on the one timeline. The records only say what BUILD made,
//! so that it can edit, connect and remove it again.

// A part's automatic name follows its designation (mitcad#2030).
mod auto_name;
// A part centred in a free stretch whose neighbour goes (mitcad#1401).
mod gap;
pub(crate) mod geometry;
// Drags leave BUILD's parts where they were placed (mitcad#2088).
mod held;
// A library part's material (mitcad#1817).
mod library_material;
pub(crate) mod meta;
// What BUILD reads of a placed part; the parts list and the properties
// use it (mitcad#777).
pub(crate) mod part_info;
// The middle of a profile's side between its slots (mitcad#2002).
mod side_middle;
pub(crate) mod sources;
// Carriages joined by a Rigid joint or a Rigid Group move together
// (mitcad#2274).
pub(crate) mod follow;
// A sketch's region as a profile's section (mitcad#5762).
pub(crate) mod sketch_section;
pub use sketch_section::{SECTION_LENGTH, SketchSection};
// The joints of its members follow the sketch too (mitcad#6248).
mod section_joints;

pub use auto_name::is_automatic_name;
pub(crate) use geometry::*;
pub use library_material::{library_material, library_material_density, library_material_name};
pub use meta::*;
pub use side_middle::{
    frame_or_side_middle, frame_side, same_lane, side_middle_frame, side_middle_name,
    side_middle_side, side_middles, slot_frame_side,
};
pub use sources::{LibrarySourceDef, LibrarySources, SourceDesign};

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::document::{Document, ModelError};
use crate::expr::Unit;
use crate::features::ValueInput;
use crate::ids::{ComponentUid, FeatureUid, IdError};
use crate::kernel::Kernel;
use crate::standards_region::{ChosenStandard, StandardsRegion};
use mitcad_model_base::internal::ids::{parse_number, string_serde};

/// A library source of the design, written `S<n>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SourceId(pub u32);

impl fmt::Display for SourceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "S{}", self.0)
    }
}

impl FromStr for SourceId {
    type Err = IdError;

    fn from_str(text: &str) -> Result<Self, IdError> {
        parse_number(text, "S")
            .map(SourceId)
            .ok_or_else(|| IdError::new("library source", text, "S<number>"))
    }
}

string_serde!(SourceId, "a library source like \"S1\"");

/// Something a connector added: a component (its nuts and screws) or a
/// feature (a hole it machined into a profile), `"C5"` or `"F12"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BuildItem {
    Component(ComponentUid),
    Feature(FeatureUid),
}

impl fmt::Display for BuildItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Component(uid) => uid.fmt(f),
            Self::Feature(uid) => uid.fmt(f),
        }
    }
}

impl FromStr for BuildItem {
    type Err = IdError;

    fn from_str(text: &str) -> Result<Self, IdError> {
        if let Ok(uid) = text.parse::<ComponentUid>() {
            return Ok(Self::Component(uid));
        }
        text.parse::<FeatureUid>()
            .map(Self::Feature)
            .map_err(|_| IdError::new("BUILD item", text, "C<number> or F<number>"))
    }
}

string_serde!(BuildItem, "a component or a feature like \"C5\" or \"F12\"");

/// What BUILD made a component of (the component's `build` in the design
/// file): its role, the source and the derived part its body is made from,
/// the joint that places it, the bound lengths that size it, the connector
/// that added it (a nut, a screw) and what a connector added. A component
/// without one is no BUILD part; other commands treat it as any other.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildRecord {
    pub role: BuildRole,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceId>,
    /// The `derived_part` feature (a fastener from a library without
    /// `build` has a linked base feature instead, and none here).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<FeatureUid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub joint: Option<FeatureUid>,
    #[serde(default)]
    pub bound: Vec<FeatureUid>,
    #[serde(default)]
    pub added_by: Option<ComponentUid>,
    #[serde(default)]
    pub adds: Vec<BuildItem>,
    /// A connector's junction (`build_junctions`' id).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub junction: Option<String>,
    /// What a part on a side or a rail is placed from (mitcad#417): its
    /// joint's slide is bound to that end or the middle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<SideFrom>,
    /// A profile on a side tilted along its host (mitcad#444), radians,
    /// positive towards the host's end B.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tilt: Option<f64>,
    // Timber construction (mitcad#478).
    /// The part's own grade (a timber member's), else its row's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grade: Option<String>,
    /// A member of a spacing set: the set's lead (its first member).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set: Option<ComponentUid>,
    /// The lead's: the set's definition (`spacing.rs`). A mounted
    /// component's: the series of mounts it is in, `{"series": "C5"}`
    /// (mitcad#7328, `mount_sets.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing: Option<serde_json::Value>,
    /// A member by two points: the placement it was made with (`build_place`'s
    /// fields), to place it anew.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub points: Option<serde_json::Value>,
    // Timber frames (mitcad#479) and frames along sketch lines (mitcad#5579).
    /// A member of a timber frame or of a frame along sketch lines: the
    /// frame's lead (its first member).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<ComponentUid>,
    /// The lead's: the frame's definition (a timber frame's `frame`,
    /// `frames.rs`; a frame along sketch lines' `lines`, `line_frame.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub framing: Option<serde_json::Value>,
    /// The member's place in its frame (`stud.3`, `plate.top.0`; `line.2`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member: Option<String>,
    // Corner connectors (mitcad#1115).
    /// The rule a slot connector or its fastener was placed by: 2 since
    /// mitcad#1115 (inside the frame at every corner, a nut into the slot,
    /// a screw's head on the connector's wall); without it, the first rule,
    /// which `build_upgrade` replaces.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<u32>,
    // The middle of a free stretch (mitcad#1401).
    /// A part on a side placed from the middle of the free stretch it
    /// stands in (`from` `gap`): the profiles on the same side it is
    /// centred between, towards end A and towards end B; None for the
    /// side's end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<[Option<ComponentUid>; 2]>,
    // A part's automatic name (mitcad#2030).
    /// The designation the component's name came from (set at placement
    /// and at each automatic rename, `auto_name.rs`): while the name is it,
    /// or it with the ` (k)` suffix a free name adds, the name follows the
    /// part's designation. None in a design saved before it: a name equal
    /// to the designation (or with the suffix) counts as automatic then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub named_after: Option<String>,
    // Profiles in parallel (mitcad#2201).
    /// A profile placed in parallel: along its target, a long face against
    /// the target's side; its joint's slide is bound to `from`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub parallel: bool,
    // Wood grain (mitcad#2604).
    /// Which way a panel's grain runs: `width` (along its design's x) or
    /// `height` (y); None: along its longer side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grain: Option<String>,
    // A slot connector's side and slot (mitcad#3654).
    /// Its Flip: its legs swapped between the two profiles from where the
    /// default rule puts them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub connector_flip: bool,
    /// The slot of its side it was put on, counted from 1 by number; None:
    /// the default rule's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connector_slot: Option<u32>,
    // Edge banding (mitcad#2604, step 5).
    /// A panel's banded edges and the band's thickness; None: no banding.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_banding: Option<EdgeBanding>,
    // Mount Component (mitcad#4345).
    /// A mounted component's: how it is mounted (`build_mount`'s fields
    /// without the component: the profile, the side, the offsets, the
    /// holes' kind and the hardware), to mount it again (a Replace, a
    /// repeat).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mount: Option<serde_json::Value>,
    // A mount's timeline cell (mitcad#4578).
    /// A mounted component the mount made: a copy it pasted as a new
    /// component (`build_mount`'s `copy`, a repeat's or a pattern's
    /// copies), whose own features the timeline's mount cell holds too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub copied: bool,
    // Ways of joining profiles (mitcad#7472).
    /// The leading part of a connection: which one it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection: Option<Box<ConnectionRecord>>,
    // Standards by region (mitcad#7938).
    /// The standard its row is named by, chosen when it was placed; None:
    /// the row's first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standard: Option<ChosenStandard>,
    // Frame plates (mitcad#7286).
    /// The first plate's of its place: what `build_frame_plate` was given
    /// that no feature holds (`bolts`, the hardware; `fit`, the holes'
    /// clearance; `offset` and `spacing`, two gussets' places), to change
    /// it again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plate: Option<serde_json::Value>,
    // Threads on a core bore (mitcad#8176).
    /// The threads among `adds` that stand for a drilled hole: on a core
    /// bore as wide as their drill already.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub threads: Vec<BoreThread>,
}

impl BuildRecord {
    /// The region whose standards it was placed for (mitcad#7938).
    pub fn standards_region(&self) -> Option<StandardsRegion> {
        self.standard.as_ref()?.region
    }
}

/// The connection a part leads (mitcad#7472): the library it came from and
/// its definition, kept so that it is planned anew without the library.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectionRecord {
    pub library: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
    pub rev: String,
    pub id: String,
    /// The library's entry as it was read.
    pub definition: serde_json::Value,
    /// Ordered mounted in the profile.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mounted: bool,
    /// Which of the end's core bores it is on, counted from 0.
    #[serde(default)]
    pub bore: usize,
    /// The holes it stands on, each with what stands it on this connection,
    /// so that one shared with another stays when either goes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<ConnectionHole>,
    /// The region whose standards its parts are named by (mitcad#7938).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standards_region: Option<StandardsRegion>,
}

/// A hole of a connection: its feature, and the definitions (in command
/// form) of its point, its plane and itself as this connection makes them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectionHole {
    pub hole: FeatureUid,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stands_on: Vec<FeatureUid>,
    pub definitions: Vec<serde_json::Value>,
}

/// A thread on the wall of a profile's core bore, which is as wide as the
/// thread's drill already (mitcad#8176): its Thread feature, and the drilled
/// hole it stands for, as the cut list and the supplier's codes know it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoreThread {
    pub feature: FeatureUid,
    /// The mount frame of the end it goes into.
    pub end: String,
    /// Where its axis is, in the profile's coordinates.
    pub point: [f64; 3],
    /// The drill's diameter, not the bore's.
    pub diameter: f64,
}

/// A panel's edge banding (mitcad#2604, step 5; `build_edit`'s
/// `edge_banding`): which of its four edges are banded and how thick the
/// band is. The panel as placed is its finished size, the bands included;
/// the cut list gives the size to cut before banding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeBanding {
    /// The banded edges, each once, in the order of [`EDGE_BANDING_EDGES`]:
    /// `width_1` and `width_2` run along its width (its design's x) at its
    /// lower and upper y, `height_1` and `height_2` along its height (y) at
    /// its lower and upper x.
    pub edges: Vec<String>,
    /// The band's thickness, mm.
    pub thickness: f64,
}

/// A panel's edges as [`EdgeBanding`] names them.
pub const EDGE_BANDING_EDGES: [&str; 4] = ["width_1", "width_2", "height_1", "height_2"];

impl EdgeBanding {
    /// How many of its edges run along the panel's width and how many
    /// along its height.
    pub fn counts(&self) -> (usize, usize) {
        let along = |prefix: &str| self.edges.iter().filter(|e| e.starts_with(prefix)).count();
        (along("width_"), along("height_"))
    }

    /// The size to cut before banding (mm) of a panel `width` by `height`
    /// as placed: each band's thickness off across the edges it is on.
    pub fn cut_size(&self, width: f64, height: f64) -> (f64, f64) {
        let (along_width, along_height) = self.counts();
        (
            width - self.thickness * along_height as f64,
            height - self.thickness * along_width as f64,
        )
    }

    /// The band's length on one panel (mm): its width for each edge along
    /// its width, its height for each along its height.
    pub fn length(&self, width: f64, height: f64) -> f64 {
        let (along_width, along_height) = self.counts();
        width * along_width as f64 + height * along_height as f64
    }
}

/// What a placement's offset along a profile is measured from
/// (mitcad#417): end A, end B or the middle; on a side also the middle of
/// the free stretch between the profiles standing on it (mitcad#1401).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SideFrom {
    #[default]
    #[serde(rename = "a")]
    A,
    #[serde(rename = "b")]
    B,
    #[serde(rename = "middle")]
    Middle,
    #[serde(rename = "gap")]
    Gap,
}

impl SideFrom {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::A => "a",
            Self::B => "b",
            Self::Middle => "middle",
            Self::Gap => "gap",
        }
    }
}

/// The value of a command's value in the document: a number as it is
/// (millimetres, radians), a text evaluated with the parameters.
#[doc(hidden)]
pub fn value_in<K: Kernel>(
    doc: &Document<K>,
    value: &ValueInput,
    unit: Unit,
) -> Result<f64, ModelError> {
    match value {
        ValueInput::Number(n) if n.is_finite() => Ok(*n),
        ValueInput::Number(n) => Err(ModelError::Invalid(format!("{n} is not a finite number"))),
        ValueInput::Name(text) => {
            let expression = crate::document::split_named(text).map_or(text.as_str(), |(_, e)| e);
            let params = doc.parameters();
            crate::expr::evaluate(expression, params.table(), &params.context(), unit)
                .map(|q| q.value)
                .map_err(|e| ModelError::Invalid(format!("“{text}”: {e}")))
        }
    }
}

/// What a BUILD part is (`docs/libraries.md`, "BUILD parts").
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildRole {
    #[default]
    Profile,
    Connector,
    Fastener,
    Panel,
    Linear,
    Cap,
    /// A plate closing a profile's end, made of its section (mitcad#2243):
    /// no library part.
    EndCap,
    /// Any component put on a profile by its mount face and holes, the
    /// holes cut into the profile (mitcad#4345): no library part.
    Mounted,
    /// A plate of a steel frame: a base, end or splice plate or a gusset
    /// (mitcad#7286): no library part.
    FramePlate,
}

impl BuildRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Profile => "profile",
            Self::Connector => "connector",
            Self::Fastener => "fastener",
            Self::Panel => "panel",
            Self::Linear => "linear",
            Self::Cap => "cap",
            Self::EndCap => "end_cap",
            Self::Mounted => "mounted",
            Self::FramePlate => "frame_plate",
        }
    }
}

impl fmt::Display for BuildRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl crate::document::DocState {
    /// The library sources the derived parts use, those of designs linked
    /// with their components and options (mitcad#2695), and those of parts
    /// kept as they last built (mitcad#7978).
    fn used_library_sources(&self) -> std::collections::BTreeSet<SourceId> {
        self.features
            .iter()
            .filter_map(|f| match &f.def {
                crate::features::FeatureDef::DerivedPart(part) => Some(part.source),
                _ => None,
            })
            .chain(
                self.assembly
                    .components
                    .iter()
                    .filter_map(|c| Some(c.link.as_ref()?.tree.as_ref()?.options.as_ref()?.source)),
            )
            .chain(self.built_parts.values().map(|built| built.source))
            .collect()
    }

    /// The source of each Build part made by a derived part is the derived
    /// part's (mitcad#7465): the record of one that names another takes it,
    /// in the step that changed the derived part, whoever did, and in a
    /// design saved with the two apart when it is opened. A part without a
    /// derived part (a fastener linked whole) keeps its own.
    pub(crate) fn settle_build_sources(&mut self) {
        let apart: Vec<(usize, SourceId)> = self
            .assembly
            .components
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let record = c.build.as_ref()?;
                match &self.entry(record.part?)?.def {
                    crate::features::FeatureDef::DerivedPart(def)
                        if record.source != Some(def.source) =>
                    {
                        Some((i, def.source))
                    }
                    _ => None,
                }
            })
            .collect();
        for (i, source) in apart {
            if let Some(record) = self.assembly.components[i].build.as_mut() {
                record.source = Some(source);
            }
        }
    }

    /// Removes the library sources whose last derived part this edit removed:
    /// a source goes with its last use, and one no part has used yet (added by
    /// `update_library_parts` or a file) stays.
    pub(crate) fn prune_library_sources(&mut self, before: &Self) {
        if self.library_sources.is_empty() {
            return;
        }
        let used_before = before.used_library_sources();
        let used_now = self.used_library_sources();
        let lost: std::collections::BTreeSet<SourceId> =
            used_before.difference(&used_now).copied().collect();
        if lost.is_empty() {
            return;
        }
        self.library_sources.remove_all(&lost);
    }
}
