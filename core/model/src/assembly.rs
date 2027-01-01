// SPDX-License-Identifier: MIT
//! Components and occurrences (F6): the design is a root
//! component; other components are placed in it, or in each other, by
//! occurrences. A component owns bodies, sketches, construction geometry
//! and features, all in its own coordinates; an occurrence places the
//! component in its parent component with a rigid transform. Several
//! occurrences of one component share its definition, so a change shows in
//! all of them, and a component placed in another one is placed again with
//! every occurrence of that one (subassemblies).
//!
//! The design has one timeline. Every feature belongs to a component
//! ([`crate::FeatureEntry::component`]), which new features take from the
//! active component, and recompute builds each component's bodies in its
//! own coordinates (`recompute.rs`). Where the bodies are in the design
//! follows from the occurrences: their placements (moved by timeline
//! features, [`crate::features::occurrence`]) composed along each path
//! from the root ([`Assembly::instances`]).
//!
//! The structure (components, occurrences, flags, the active component)
//! is part of the definition state, so undo and the design file cover it.

use std::collections::{BTreeMap, BTreeSet, HashMap};
#[cfg(feature = "testing")]
use std::sync::Arc;
#[cfg(feature = "testing")]
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{PoisonError, RwLock};

use serde::{Deserialize, Serialize};

use crate::ids::{BodyUid, ComponentUid, FeatureUid, LARGEST_U32_ID, OccurrenceUid};
use crate::policy::Policy;
use crate::transform::Transform;

/// The root component's name unless renamed.
pub const ROOT_NAME: &str = "Root";

/// A component other than the root.
#[derive(Debug, Clone, PartialEq)]
pub struct ComponentDef {
    pub uid: ComponentUid,
    pub name: String,
    /// The feature that made it: a new-component operation (its bodies go
    /// into this component) or a component from bodies. None for an empty
    /// component, an inserted one and a copy.
    pub created_by: Option<FeatureUid>,
    /// Which of the areas of that feature it holds the body of, by the
    /// area's number (`ProfileRef::area`): the feature is an Extrude or a Revolve with
    /// New Components, which makes a component of each (mitcad#7513). None
    /// for the one component of any other.
    pub created_for: Option<u32>,
    /// Another design file this component shows (read only), when linked.
    pub link: Option<ExternalLink>,
    /// The library it came from, linked or copied (mitcad#64, mitcad#63):
    /// the version, configuration, licence and designation.
    pub library: Option<crate::library::LibraryRef>,
    /// What may be created in and linked to and from it (mitcad#220).
    pub policy: Policy,
    /// What the BUILD tab made it of (mitcad#375); None for other
    /// components.
    pub build: Option<crate::build::BuildRecord>,
    /// What a part converted to features (mitcad#1815) was listed as: its
    /// cut list row and stock, kept by BUILD's cut list (opaque here; the
    /// cut list writes and reads it). None for other components.
    pub listed: Option<serde_json::Value>,
    /// The referenced file an importer did not find, when this is the
    /// empty component standing for it (mitcad#2658, the `.iam` import):
    /// the file's path as the importing file saved it. Locate Missing File
    /// fills the component from a file chosen later and clears it.
    pub missing_file: Option<String>,
    /// The assembly around a design edited in place (mitcad#2321,
    /// `document/edit_in_place.rs`): shown for picks and measures only,
    /// never changed, saved or undone. Runtime only: a design file never
    /// has it.
    pub in_place: bool,
    /// The purchased items of the design it was inserted from without
    /// options, linked or copied, or of the component of that design it
    /// stands for (mitcad#2941, `document/purchased_items.rs`): per
    /// placement, as the design's parameters gave them when it was
    /// inserted or its file last read. Empty for other components.
    pub purchased: Vec<crate::document::PurchasedRow>,
    /// The color chosen for it in the Browser (mitcad#3134): a slot of the
    /// application's component palette, 0 to [`COMPONENT_COLORS`] - 1, so
    /// that it follows the palette the user has chosen; None for the
    /// automatic one (by its place among the components).
    pub color: Option<u8>,
    /// The join tolerance (mm) its features are made with where it is not
    /// the design's own: a component copied from a design with another one
    /// (mitcad#7119, `DocState::join_tolerance_in`). Zero for exact joins in
    /// a design that has a tolerance; None follows the design.
    pub join_tolerance: Option<f64>,
    /// Its flow data (mitcad#7193, `document/flow_data.rs`): the block
    /// written for it, or the one its design gave it.
    pub flow: Option<crate::flow_data::FlowBlock>,
    /// Its loudspeaker driver's data (mitcad#7998,
    /// `document/driver_data.rs`): the block written for it, or the one its
    /// design gave it. None for a component that is no driver.
    pub driver: Option<crate::driver_data::DriverBlock>,
    /// A copied library part's parameters that its row set beside the
    /// options, with the values it gave them (mitcad#8163,
    /// `document/modified_parts.rs`). Empty for other components and for a
    /// copy inserted before they were kept.
    pub row_dimensions: Vec<crate::document::RowDimension>,
}

/// How many colors the application's component palette has (mitcad#3134):
/// a component's chosen color is one of them.
pub const COMPONENT_COLORS: u8 = 8;

/// A component linked from another design file: its bodies are the
/// file's, read again when the source has changed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExternalLink {
    /// The file as given; a relative path is relative to the directory of
    /// the design file that links it.
    pub path: String,
    /// A digest of the source text when it was last read, to tell whether
    /// it changed.
    pub digest: String,
    /// The base feature that holds the linked bodies.
    pub feature: FeatureUid,
    /// Shown by its envelope (mitcad#1271, `document/envelope.rs`): the
    /// detail size (mm) of the one body the base feature then holds
    /// instead of the file's bodies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub envelope: Option<f64>,
    /// While shown by its envelope (mitcad#1276): the frames that joints
    /// to faces, edges and vertices of the design's bodies had when it was
    /// last shown in full, which they keep using.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frames: Vec<EnvelopeFrame>,
    /// Its bodies took the materials and appearances the design gives them
    /// (mitcad#1921, mitcad#1923). False in a design saved before: its next
    /// `update_links` gives them once, even when the file is unchanged.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub looks: bool,
    /// Its bodies took the grain directions the design gives them
    /// (mitcad#7659). False in a design saved before: its next
    /// `update_links` gives them once, even when the file is unchanged.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub grain: bool,
    /// Linked with options (a derived part, mitcad#1923): what the design
    /// gave each body of the part, by the body's number, so that a body
    /// follows the design unless its material, appearance, grain direction
    /// or name (mitcad#6286) was set on it by hand. A linked base feature's bodies
    /// record it themselves (`BaseBody::material`, `BaseBody::appearance`,
    /// `BaseBody::name`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub given: Vec<LinkLook>,
    /// Linked parts of the design only (mitcad#2130,
    /// `document/link_parts.rs`): the occurrences and root bodies chosen,
    /// in the order they were chosen. None: the whole design.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parts: Option<Vec<LinkPart>>,
    /// Joint origins on parts no longer chosen (mitcad#2130): the frames
    /// they had when their part was last linked, which they keep, with a
    /// warning.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unlinked: Vec<EnvelopeFrame>,
    /// The design with its components, read only (mitcad#2209,
    /// `document/link_tree.rs`): the components, occurrences, joints and
    /// assembly relationships made for those of the design. None: the
    /// design's bodies as one base feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tree: Option<LinkTree>,
    /// A printed circuit board linked from its `.kicad_pcb` file
    /// (mitcad#2648, `document/board_link.rs`): the options it is read
    /// with, kept when the file is read again. None: a design file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<BoardLink>,
    /// A design without bodies linked for its sketches and construction
    /// geometry (mitcad#3537, `document/link_references.rs`): which
    /// features of the linked component stand for which of the design's.
    /// None: a design linked for its bodies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub references: Option<LinkReferences>,
    /// The linked component took the design policy of its design, as the
    /// file with this `digest` has it (mitcad#6600,
    /// `document/linked_policy.rs`). False in a design saved before: its
    /// next update takes it once, even when the file is unchanged. Never
    /// set for a board, whose file has no policy.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub policy: bool,
    /// The overlaps the design accepts among its bodies (mitcad#7242,
    /// `document/accepted_overlaps.rs`), in its names, taken with its
    /// policy: they hold here too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overlaps: Vec<crate::document::AcceptedOverlap>,
    /// The mass overrides in effect in the design (mitcad#8185,
    /// `document/linked_masses.rs`), in its names, taken with its policy:
    /// they count here where this design has none of its own. Empty: it has
    /// none, or the link was saved before it kept them. A design file has
    /// them at its top level, so that a MitCad without them opens the design.
    #[serde(skip)]
    pub masses: Vec<crate::document::LinkedMass>,
    /// The features of the design that failed when it was last read while
    /// others of its bodies came in (mitcad#7658, `source_failures.rs`): the
    /// base feature warns of them at every recompute, the design not read
    /// again. Empty for a part linked with options, whose derived part finds
    /// them itself. A design file has them at its top level, so that a
    /// MitCad without them opens the design.
    #[serde(skip)]
    pub failures: Vec<crate::source_failures::SourceFailure>,
    /// How the linked component was named (mitcad#7917,
    /// `document/linked_component_names.rs`). None where nothing says (a
    /// design saved before, a library part, a circuit board): its name
    /// stays. A design file has it at its top level, so that a MitCad
    /// without it opens the design.
    #[serde(skip)]
    pub naming: Option<LinkNaming>,
}

/// How a component linked from a design file was named (mitcad#7917).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkNaming {
    /// Its name was given in this design: it stays whatever the linked
    /// design is called.
    Own,
    /// Its name follows the linked design's.
    Source(SourceName),
}

/// The name a linked component has from its design (mitcad#7917).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceName {
    /// The Component name the design had when it was last taken; None: it
    /// had none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// What the component is named by: that name, or without one the name
    /// its file had when the component was named.
    pub base: String,
    /// The name given: the base with what tells the component from others
    /// of the design (its configuration row, its values), without the
    /// number that made it unique.
    pub given: String,
}

/// The sketches and construction planes, axes and points of a linked
/// design without bodies (mitcad#3537): each of the design's, by the
/// occurrences it is seen through and its uid there, with the feature of
/// the linked component that holds its geometry, fixed, in the linked
/// component's coordinates. Reading the file again updates those features
/// in place, so that what picks them keeps its picks.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkReferences {
    /// Read in the coordinates of the design's one component
    /// (mitcad#2429), not its root's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub top: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<LinkedReference>,
    /// The link took the design's user parameters (mitcad#6566,
    /// `document/linked_parameters.rs`), all of them. False in a design
    /// saved before, or while one of them is refused here: the design is
    /// read for them when its links are next updated, also when its file
    /// is unchanged.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub parameters: bool,
}

/// One sketch, construction plane, axis or point of a linked design without
/// bodies (mitcad#3537).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkedReference {
    /// The design's occurrences from its root to the component the feature
    /// is in; empty for the root's (or the one component's) own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub occurrences: Vec<OccurrenceUid>,
    /// The feature in the design.
    pub source: FeatureUid,
    /// The feature of the linked component that stands for it.
    pub feature: FeatureUid,
    /// The design no longer has it, or no longer has curves or points of
    /// it, that features of this design use: it keeps its last geometry
    /// until they are given other geometry or the design has it again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gone: bool,
    /// The driving dimensions of the design's sketch that measure one of
    /// its circles or arcs, with their parameters' names (mitcad#5756):
    /// what Edit Parameters names beside a driven dimension of a linked
    /// projection of that curve. Read with the design (inserting it, Update
    /// Link, Update All Links, opening this design), never saved; empty for
    /// anything but a sketch.
    #[serde(skip)]
    pub dimensions: Vec<SourceDimension>,
}

/// What a driving dimension of a linked design's sketch measures, on which
/// of its curves, and the name of the parameter that drives it
/// (mitcad#5756, `document/link_parameter_names.rs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceDimension {
    pub measure: SourceMeasure,
    pub curve: crate::ids::EntityUid,
    pub parameter: String,
}

/// The measures of one circle or arc that a linked projection keeps
/// (mitcad#5756): a projection of a curve that comes out as a circle or an
/// arc lies in a plane parallel to the source's, so these are the same on
/// both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceMeasure {
    Radius,
    Diameter,
    ArcLength,
    ArcAngle,
}

/// How a linked printed circuit board is read (mitcad#2648): which holes
/// are drilled, whether the outer copper and the silkscreen come in as
/// thin bodies, whether stand-ins come in for footprints without a model
/// that can be read, and whether parts left out of the bill of materials
/// come in with their models (mitcad#3193). A board stored before the last
/// two were asked for reads with stand-ins and without those parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoardLink {
    #[serde(default, skip_serializing_if = "BoardHoles::is_all")]
    pub holes: BoardHoles,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub copper: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub silkscreen: bool,
    /// A footprint of the bill of materials without a 3D model that can
    /// be read has a stand-in 1 mm high of its outline; off: it does not
    /// come in.
    #[serde(default = "stand_ins_default", skip_serializing_if = "is_on")]
    pub stand_ins: bool,
    /// The footprints left out of the bill of materials (not those only of
    /// the board) come in with their 3D models, not counted in its
    /// quantities; those without a model that can be read stay out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bom_excluded: bool,
}

impl Default for BoardLink {
    fn default() -> Self {
        Self {
            holes: BoardHoles::All,
            copper: false,
            silkscreen: false,
            stand_ins: true,
            bom_excluded: false,
        }
    }
}

fn stand_ins_default() -> bool {
    true
}

fn is_on(value: &bool) -> bool {
    *value
}

/// Which holes of a board are drilled through it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoardHoles {
    /// Every hole: the pads' and the vias'.
    #[default]
    All,
    /// The holes without copper and those of mounting hole footprints.
    Mounting,
    None,
}

impl BoardHoles {
    fn is_all(&self) -> bool {
        *self == Self::All
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Mounting => "mounting",
            Self::None => "none",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "all" => Some(Self::All),
            "mounting" => Some(Self::Mounting),
            "none" => Some(Self::None),
            _ => None,
        }
    }
}

/// A linked design kept with its components (mitcad#2209): what this
/// document made for each component, occurrence and joint of the design,
/// by the design's uids, so that reading the file again updates them in
/// place. The base feature of the design's root's own bodies is
/// [`ExternalLink::feature`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkTree {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub components: Vec<LinkedComponent>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub occurrences: Vec<LinkedOccurrence>,
    /// The design's joints, as-built joints, rigid groups, constraint sets
    /// and motion links.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<LinkedFeature>,
    /// Display envelopes of its occurrences, sharing a body at a given size.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub envelopes: Vec<TreeEnvelope>,
    /// The design's root holds nothing of its own and one component
    /// (mitcad#2429): the linked component stands for that component, not
    /// for the root. None: it stands for the design's root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<LinkTop>,
    /// Linked with options (mitcad#2695, `document/link_tree_options.rs`):
    /// the design read in a row with values of its options. None: read as
    /// the file has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<TreeOptions>,
}

/// The options of a design linked with its components (mitcad#2695): the
/// design kept as a source, the row and the values it is read with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TreeOptions {
    /// The file's design as the design keeps it (`library_sources`), so
    /// that a change of options or of a parameter needs no file read.
    pub source: crate::build::SourceId,
    /// The row it starts from; None: the design's default row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<String>,
    /// Values of the design's user parameters, by name: expressions of
    /// this design's parameters or constants (`450 mm`, `'Black'`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parameters: BTreeMap<String, String>,
    /// The values the expressions had when the design was last read in
    /// them (numbers in mm or rad, texts as they are), to tell a change.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, String>,
    /// Why the design is not read in the values now (the rule a bound
    /// value breaks, or why it cannot be configured); it keeps what it was
    /// last read as.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// A library part's threads modeled (mitcad#6716, Modeled Threads,
    /// `crate::modeled_threads`). A design file has it at its top level, so
    /// that a MitCad without the choice opens the design.
    #[serde(skip)]
    pub modeled_threads: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TreeEnvelope {
    /// Detail size in millimetres, finite and positive.
    pub detail: f64,
    pub feature: FeatureUid,
    pub occurrences: BTreeSet<OccurrenceUid>,
}

impl Eq for TreeEnvelope {}

impl TreeEnvelope {
    pub fn body(&self) -> BodyUid {
        BodyUid::new(self.feature, 0)
    }
}

/// The one component of a design whose root holds nothing of its own (no
/// bodies, sketches, features or construction) and that component placed
/// once (a new design's shape: the root and Component1, mitcad#2429). An
/// insert of the design, copied or linked, places that component directly.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkTop {
    /// The component, by its uid in the design.
    pub component: ComponentUid,
    /// Its occurrence in the design's root.
    pub occurrence: OccurrenceUid,
    /// Where the design's root places it: the inserted occurrence's
    /// placement is the insert's composed with it.
    pub placement: Transform,
}

/// A component of a linked design (mitcad#2209) and the read-only
/// component made for it here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkedComponent {
    /// Its uid in the design.
    pub source: ComponentUid,
    /// Its name in the design when it was last read.
    #[serde(default)]
    pub name: String,
    /// The component here.
    pub component: ComponentUid,
    /// The base feature here that holds its bodies.
    pub feature: FeatureUid,
    /// The design no longer has it: it keeps the bodies saved with the
    /// project, because a feature of this design uses it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gone: bool,
    /// The design has it from a library (mitcad#7679,
    /// `document/library_origins.rs`): its origins are hidden until the
    /// user shows them. None: linked before this was recorded. A design
    /// file has it at its top level, so that a MitCad without it opens the
    /// design.
    #[serde(skip)]
    pub library: Option<bool>,
    /// The file the design links it from in turn (mitcad#8096,
    /// `document/nested_links.rs`); `Some(None)`: the design's own, or a
    /// library's. None: linked before this was recorded. A design file has
    /// it at its top level, so that a MitCad without it opens the design.
    #[serde(skip)]
    pub nested: Option<Option<NestedLink>>,
}

/// The file that a component of a linked design is linked from there
/// (mitcad#8096).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NestedLink {
    /// Relative to the folder of the linked design, or absolute.
    pub path: String,
    /// The digest of the design its bodies here are from.
    pub digest: String,
    /// A circuit board's options, which its digest takes in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<BoardLink>,
}

/// An occurrence of a linked design (mitcad#2209) and the one made for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkedOccurrence {
    pub source: OccurrenceUid,
    pub occurrence: OccurrenceUid,
    /// The design no longer has it; kept where it was because a feature of
    /// this design uses it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gone: bool,
}

/// A joint, as-built joint, rigid group, constraint set or motion link of
/// a linked design (mitcad#2209) and the read-only feature made for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkedFeature {
    pub source: FeatureUid,
    pub feature: FeatureUid,
    /// The name the design gave it when it was last read (mitcad#7367,
    /// `document/linked_feature_names.rs`); a feature called otherwise was
    /// renamed in this design. None: linked before this was recorded. A
    /// design file has the names at its top level, so that a MitCad without
    /// them opens the design.
    #[serde(skip)]
    pub name: Option<String>,
}

impl LinkTree {
    pub fn envelope(&self, occurrence: OccurrenceUid) -> Option<&TreeEnvelope> {
        self.envelopes
            .iter()
            .find(|envelope| envelope.occurrences.contains(&occurrence))
    }

    pub fn is_envelope_body(&self, body: BodyUid) -> bool {
        self.envelopes
            .iter()
            .any(|envelope| envelope.body() == body)
    }

    /// Whether a component is one made for a component of the design.
    pub fn holds(&self, component: ComponentUid) -> bool {
        self.components.iter().any(|c| c.component == component)
    }

    /// The occurrence made for one of the design's (one the design still
    /// has before one kept after it was gone).
    pub fn occurrence(&self, source: OccurrenceUid) -> Option<OccurrenceUid> {
        self.occurrences
            .iter()
            .filter(|o| o.source == source)
            .min_by_key(|o| o.gone)
            .map(|o| o.occurrence)
    }

    /// The feature made for one of the design's.
    pub fn feature(&self, source: FeatureUid) -> Option<FeatureUid> {
        self.features
            .iter()
            .find(|f| f.source == source)
            .map(|f| f.feature)
    }

    /// Whether a feature is one made for a joint, as-built joint or rigid
    /// group of the design.
    pub fn made(&self, feature: FeatureUid) -> bool {
        self.features.iter().any(|f| f.feature == feature)
    }
}

/// One chosen part of a linked design (mitcad#2130): an occurrence, by its
/// path from the design's root, with the components in it, or a body of
/// the design's root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkPart {
    /// The occurrence's path from the linked design's root (uids); empty
    /// for a body of the root.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub occurrence: Vec<OccurrenceUid>,
    /// A body of the linked design's root (with no `occurrence`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<BodyUid>,
    /// Its name in the linked design when it was last read: the words of
    /// the message when it is gone from there.
    #[serde(default)]
    pub name: String,
    /// The numbers of the base feature's bodies it gave when it was last
    /// read (`<feature>.b<number>`): kept when it is gone, and given to its
    /// bodies again when it is read again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<u32>,
    /// Which body of the design each number of its bodies is, by the
    /// numbers (mitcad#7203, `document/linked_numbers.rs`): also those the
    /// design did not give when it was last read, whose numbers no other
    /// body takes and which have them again when they are back. Empty: a
    /// link saved before it, recorded when its design is next read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<LinkPartSource>,
    /// While the design is read again: it is gone from the design and its
    /// bodies are the saved ones. Not saved.
    #[serde(skip)]
    pub gone: bool,
}

/// A body a chosen part has given (mitcad#7203, [`LinkPart::sources`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkPartSource {
    /// Its number in the base feature (`<feature>.b<number>`).
    pub number: u32,
    /// The body in the design, as `BaseBody::source` names it (`O1/F3.b0`,
    /// [`Instance::source_key`]).
    pub body: String,
}

impl LinkPart {
    /// Whether it names the same occurrence or body as `other`.
    pub fn same_part(&self, other: &LinkPart) -> bool {
        self.occurrence == other.occurrence && self.body == other.body
    }
}

/// Whether two links choose the same parts of their design (None: the
/// whole design).
pub fn same_parts(a: Option<&[LinkPart]>, b: Option<&[LinkPart]>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.len() == b.len() && a.iter().all(|p| b.iter().any(|q| p.same_part(q)))
        }
        _ => false,
    }
}

// The detail size is checked finite and positive before it is stored, and
// the frames are rigid transforms of finite numbers.
impl Eq for ExternalLink {}

/// What a linked design gave one body of a component linked with options
/// (mitcad#1923): ids of the design's material and appearance, and of the
/// appearances of the faces painted in the design (mitcad#2940), by the
/// part's face name (`<part>:part(<the design's name>)`), and the body's
/// name (mitcad#6286).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkLook {
    /// The body of the design this is of (mitcad#6301): the occurrences it
    /// is placed through and its id there (`O1/F3.b0`,
    /// [`Instance::source_key`]). The body keeps the number of this record
    /// while the link lasts, also while the design does not show it
    /// ([`Assembly::part_numbers`], mitcad#6305). None: recorded before
    /// mitcad#6301.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    /// Read from a design file and not written any more: a mark of a body
    /// the design did not show, which its number says now (mitcad#6305).
    #[serde(default, skip_serializing)]
    pub away: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub faces: BTreeMap<String, String>,
    /// The body's grain direction there (mitcad#7659), a unit vector in the
    /// part's body's coordinates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grain: Option<[f64; 3]>,
    /// The filament materials the design gives some of those faces
    /// (mitcad#7687), by the same names.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub face_materials: BTreeMap<String, String>,
    /// The name the design last gave the body of this number (None: none
    /// but a generated one), kept while the design's row or values show no
    /// such body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// A body with an accepted overlap in its source design (mitcad#7242):
    /// from the coordinates it was made in there to this body's
    /// (`document/accepted_overlaps.rs`). None: a body without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made_at: Option<Transform>,
}

// Its numbers are a design's, all finite.
impl Eq for LinkLook {}

/// A joint origin's frame on a linked design's geometry, kept while the
/// design is shown by its envelope (mitcad#1276): the geometry as the
/// joint names it and its frame in the component's coordinates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvelopeFrame {
    pub geometry: crate::features::GeomRef,
    pub frame: Transform,
    /// A flat face's middle, for a joint placed on it (mitcad#6892).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub middle: Option<[f64; 3]>,
}

/// One placement of a component in a parent component.
#[derive(Debug, Clone, PartialEq)]
pub struct Occurrence {
    pub uid: OccurrenceUid,
    pub component: ComponentUid,
    /// The component it is placed in; the root component for top-level
    /// occurrences.
    pub parent: ComponentUid,
    /// The placement in the parent's coordinates before timeline features
    /// move it (a rigid transform).
    pub transform: Transform,
    /// Fixed in place (Ground): it cannot be moved.
    pub grounded: bool,
    /// The browser's light bulb.
    pub visible: bool,
    /// Drawn see-through with what it contains (mitcad#1093), independent
    /// of `visible`.
    pub transparent: bool,
    /// The number in its name, `Component1:2`.
    pub number: u32,
    /// Owned by a timeline Pattern at Points. Its placement only exists
    /// after that feature succeeds; the source component stays shared.
    pub pattern: Option<crate::features::point_pattern::PatternInstance>,
    /// Flexible (mitcad#1793): its component's own joints move it in its
    /// parent's solve, for this occurrence alone, with its own values of
    /// them; None: rigid there (the default).
    pub flexible: Option<Flex>,
    /// The folder of its parent's occurrences the browser lists it in
    /// (mitcad#2103), by name; None: among them, in no folder.
    /// Organization only, like its name.
    pub folder: Option<String>,
}

/// A flexible occurrence's own values of its component's joints
/// (mitcad#1793), which the component's design does not have: per joint,
/// the motions driven for this occurrence (`position`) and where its free
/// motions are (`start`, kept by a drag), mm and radians.
///
/// With `free_parts` (mitcad#2016) the occurrences placed in its component
/// that the component's own joints, rigid groups and grounding do not
/// place are free in the parent: the parent's joints place each one alone
/// (with those a rigid group of the component ties to it), and
/// `placements` keeps where drags left them, for this occurrence alone.
/// Without it (a flexible occurrence saved before, by 0.63.0 and earlier)
/// a joint of the parent on such a part moves the whole occurrence, as it
/// did then, so that older designs open with the same positions.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flex {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub position: BTreeMap<FeatureUid, BTreeMap<crate::joints::Motion, f64>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub start: BTreeMap<FeatureUid, BTreeMap<crate::joints::Motion, f64>>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub free_parts: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub placements: Vec<FlexPlacement>,
}

/// Where a drag left a free part of a flexible occurrence (mitcad#2016):
/// `path` leads from the flexible occurrence through the flexible
/// occurrences nested in it (none, or more) to the part, and `transform`
/// places the part in the component of the one before it in the path
/// (the flexible occurrence's own component for a path of one), for this
/// flexible occurrence alone. It is where the part is before the Move
/// features of that component that move it (mitcad#2025): they move it
/// from there, as they move the component's own placement of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlexPlacement {
    pub path: Vec<OccurrenceUid>,
    pub transform: Transform,
}

impl Flex {
    /// A new flexible occurrence's values (mitcad#2016): its free parts
    /// free in its parent, nothing else yet.
    pub fn new() -> Flex {
        Flex {
            free_parts: true,
            ..Flex::default()
        }
    }

    /// The values with their joints renamed by `map` and the occurrences
    /// of the kept placements by `occurrences` (a copy of the component
    /// with new feature and occurrence uids, mitcad#1805, mitcad#2016);
    /// those `map` or `occurrences` has no copy of are left out.
    pub fn remapped(
        &self,
        map: &dyn Fn(FeatureUid) -> Option<FeatureUid>,
        occurrences: &dyn Fn(OccurrenceUid) -> Option<OccurrenceUid>,
    ) -> Flex {
        type Values = BTreeMap<FeatureUid, BTreeMap<crate::joints::Motion, f64>>;
        let keyed = |values: &Values| -> Values {
            values
                .iter()
                .filter_map(|(uid, motions)| Some((map(*uid)?, motions.clone())))
                .collect()
        };
        Flex {
            position: keyed(&self.position),
            start: keyed(&self.start),
            free_parts: self.free_parts,
            placements: self
                .placements
                .iter()
                .filter_map(|p| {
                    Some(FlexPlacement {
                        path: p
                            .path
                            .iter()
                            .map(|o| occurrences(*o))
                            .collect::<Option<Vec<_>>>()?,
                        transform: p.transform,
                    })
                })
                .collect(),
        }
    }

    /// The kept placement of a part `path` leads to, when there is one.
    pub fn placement(&self, path: &[OccurrenceUid]) -> Option<Transform> {
        self.placements
            .iter()
            .find(|p| p.path == path)
            .map(|p| p.transform)
    }

    /// Keeps `transform` as where the part `path` leads to is, in place of
    /// one kept before.
    pub fn keep_placement(&mut self, path: Vec<OccurrenceUid>, transform: Transform) {
        match self.placements.iter_mut().find(|p| p.path == path) {
            Some(kept) => kept.transform = transform,
            None => self.placements.push(FlexPlacement { path, transform }),
        }
    }
}

/// The components and occurrences of a design.
#[derive(Debug, Clone, PartialEq)]
pub struct Assembly {
    /// The root component's name.
    pub root_name: String,
    /// Components other than the root, in the order they were made.
    pub components: Vec<ComponentDef>,
    /// Every occurrence, in the order they were made.
    pub occurrences: Vec<Occurrence>,
    /// Where new features, components and occurrences go.
    pub active: ComponentUid,
    pub next_component: u32,
    pub next_occurrence: u32,
    /// The root component's policy (mitcad#220).
    pub root_policy: Policy,
    /// Where occurrences are posed for this session (mitcad#3494,
    /// `assembly_pose.rs`): never saved, and equal in every state.
    pub poses: crate::assembly_pose::AssemblyPoses,
    /// Where each occurrence is in `occurrences`, by its uid (mitcad#3721):
    /// never saved, and no part of the state's value.
    index: OccurrenceIndex,
    /// Where each component is in `components`, the same way (mitcad#7018).
    component_index: ComponentIndex,
    /// The placements Remove Component steps have ended (mitcad#8216),
    /// which the walks through the design leave out: only in an assembly
    /// as it is at a point of the timeline (`DocState::placed_assembly`,
    /// `DocState::live_assembly`). Always empty in a design's state, whose
    /// features tell them, and never saved.
    pub(crate) ended: crate::ended_placements::EndedPlacements,
}

impl Default for Assembly {
    fn default() -> Self {
        Self {
            root_policy: Policy::GENERAL,
            root_name: ROOT_NAME.to_owned(),
            components: Vec::new(),
            occurrences: Vec::new(),
            active: ComponentUid::ROOT,
            next_component: 1,
            next_occurrence: 1,
            poses: crate::assembly_pose::AssemblyPoses::default(),
            index: OccurrenceIndex::default(),
            component_index: ComponentIndex::default(),
            ended: crate::ended_placements::EndedPlacements::default(),
        }
    }
}

impl Assembly {
    /// Whether the timeline goes through this assembly as through `other`
    /// (mitcad#7018): they are the same but for the active component, which
    /// evaluation does not read, for the numbers the next component and
    /// occurrence take ([`Self::same_but_counters`]), and for which
    /// occurrences were joined at the last recompute, which counts only
    /// where one is posed.
    pub(crate) fn walks_as(&self, other: &Self) -> bool {
        let Self {
            root_name,
            components,
            occurrences,
            active: _,
            next_component: _,
            next_occurrence: _,
            root_policy,
            poses,
            index: _,
            component_index: _,
            ended: _,
        } = self;
        *root_policy == other.root_policy
            && *root_name == other.root_name
            && poses.start_as(&other.poses)
            && *components == other.components
            && *occurrences == other.occurrences
    }
}

/// How many components are looked up by going through them, without an
/// index.
const FEW_COMPONENTS: usize = 16;

/// The components' places in [`Assembly::components`] by their uids
/// (mitcad#7018), which trusts nothing it holds either
/// ([`OccurrenceIndex`]): what is not where it says is looked for in the
/// list, and the index made again from it.
#[derive(Default)]
struct ComponentIndex(RwLock<HashMap<ComponentUid, usize>>);

impl ComponentIndex {
    /// Where `uid` is in `list`, if anywhere.
    fn position(&self, list: &[ComponentDef], uid: ComponentUid) -> Option<usize> {
        let search = || list.iter().position(|c| c.uid == uid);
        if list.len() <= FEW_COMPONENTS {
            return search();
        }
        let kept = self
            .0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&uid)
            .copied();
        if let Some(at) = kept.filter(|at| list.get(*at).is_some_and(|c| c.uid == uid)) {
            return Some(at);
        }
        let at = search()?;
        let mut index = self.0.write().unwrap_or_else(PoisonError::into_inner);
        index.clear();
        for (i, c) in list.iter().enumerate() {
            index.entry(c.uid).or_insert(i);
        }
        Some(at)
    }
}

impl Clone for ComponentIndex {
    fn clone(&self) -> Self {
        let index = self.0.read().unwrap_or_else(PoisonError::into_inner);
        Self(RwLock::new(index.clone()))
    }
}

/// No part of the assembly's value, as [`OccurrenceIndex`].
impl PartialEq for ComponentIndex {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for ComponentIndex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ComponentIndex")
    }
}

/// The occurrences' places in [`Assembly::occurrences`] by their uids
/// (mitcad#3721: a component pattern with thousands of copies looked each
/// one up by going through all of them). `occurrences` is a public list
/// that commands change in place, so the index trusts nothing it holds:
/// a place is used only when the occurrence there has the uid looked up,
/// and an occurrence it does not find where it says (moved, added or
/// removed since) is looked for in the whole list and the index made
/// again from it. A lookup is then as right as a search of the list, and
/// reads one place while the list stays as it was.
#[derive(Default)]
struct OccurrenceIndex {
    at: RwLock<HashMap<OccurrenceUid, usize>>,
    /// How many occurrences the lookups read: shared by an assembly's
    /// copies (the tests' operation counter, [`Assembly::lookups`]).
    #[cfg(feature = "testing")]
    lookups: Arc<AtomicU64>,
}

impl OccurrenceIndex {
    /// Counts `n` occurrences read by a lookup (tests only).
    #[cfg_attr(not(feature = "testing"), allow(unused_variables))]
    fn count(&self, n: usize) {
        #[cfg(feature = "testing")]
        self.lookups.fetch_add(n as u64, Ordering::Relaxed);
    }

    /// Where `uid` is in `list`, if anywhere.
    fn position(&self, list: &[Occurrence], uid: OccurrenceUid) -> Option<usize> {
        let kept = self
            .at
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&uid)
            .copied();
        if let Some(at) = kept.filter(|at| list.get(*at).is_some_and(|o| o.uid == uid)) {
            self.count(1);
            return Some(at);
        }
        self.count(list.len());
        let at = list.iter().position(|o| o.uid == uid)?;
        // The list changed since the index was made: made again from it.
        self.count(list.len());
        let mut index = self.at.write().unwrap_or_else(PoisonError::into_inner);
        index.clear();
        for (i, o) in list.iter().enumerate() {
            index.entry(o.uid).or_insert(i);
        }
        Some(at)
    }

    /// Notes that `uid` was put at `at` (by [`Assembly::place`]).
    fn placed(&mut self, uid: OccurrenceUid, at: usize) {
        self.at
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(uid, at);
    }
}

impl Clone for OccurrenceIndex {
    fn clone(&self) -> Self {
        Self {
            at: RwLock::new(
                self.at
                    .read()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone(),
            ),
            #[cfg(feature = "testing")]
            lookups: Arc::clone(&self.lookups),
        }
    }
}

/// An index is no part of the assembly's value: two assemblies with the
/// same occurrences are equal whatever their indexes hold.
impl PartialEq for OccurrenceIndex {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for OccurrenceIndex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("OccurrenceIndex")
    }
}

/// A body as placed in the design: the occurrences from the root down to
/// its component (empty for the root's bodies) and the transform from the
/// component's coordinates to the design's.
#[derive(Debug, Clone, PartialEq)]
pub struct Instance {
    pub path: Vec<OccurrenceUid>,
    pub component: ComponentUid,
    pub body: BodyUid,
    pub transform: Transform,
    /// Every occurrence on the path is shown.
    pub visible: bool,
}

impl Instance {
    /// The body as a design that links this one records where its body
    /// comes from: the occurrences it is placed through and its id
    /// (`O1/F3.b0`), which tell two placements of one body apart.
    pub(crate) fn source_key(&self) -> String {
        source_key(&self.path, self.body)
    }
}

/// [`Instance::source_key`] of the body `body` placed through the
/// occurrence path `path`.
pub(crate) fn source_key(path: &[OccurrenceUid], body: BodyUid) -> String {
    let mut key: Vec<String> = path.iter().map(ToString::to_string).collect();
    key.push(body.to_string());
    key.join("/")
}

/// How deep occurrences may nest (a guard against cycles in loaded data).
const MAX_DEPTH: usize = 64;

impl Assembly {
    pub fn is_empty(&self) -> bool {
        self.components.is_empty() && self.occurrences.is_empty()
    }

    pub fn exists(&self, uid: ComponentUid) -> bool {
        uid.is_root() || self.component(uid).is_some()
    }

    pub fn component(&self, uid: ComponentUid) -> Option<&ComponentDef> {
        let at = self.component_index.position(&self.components, uid)?;
        self.components.get(at)
    }

    pub fn component_mut(&mut self, uid: ComponentUid) -> Option<&mut ComponentDef> {
        let at = self.component_index.position(&self.components, uid)?;
        self.components.get_mut(at)
    }

    /// The numbers of the bodies of the derived part `part` that makes
    /// `component`, which are the bodies `sources` of its design
    /// ([`Instance::source_key`]) in the design's order (mitcad#6305). A
    /// body the component's link records ([`ExternalLink::given`]) has the
    /// number of its record, whichever others the design shows, so that
    /// what names it by its number keeps meaning it; one the link does not
    /// record yet takes the next number after every record, never that of a
    /// body that went. While the link records none (saved before
    /// mitcad#6301, a BUILD part, which has no link) they are numbered by
    /// their places.
    #[doc(hidden)]
    pub fn part_numbers(
        &self,
        component: ComponentUid,
        part: FeatureUid,
        sources: &[String],
    ) -> Vec<u32> {
        let given = self
            .component(component)
            .and_then(|c| c.link.as_ref())
            .filter(|link| link.feature == part)
            .map(|link| link.given.as_slice())
            .unwrap_or_default();
        if given.iter().all(|look| look.body.is_none()) {
            return (0u32..).zip(sources).map(|(i, _)| i).collect();
        }
        let mut next = u32::try_from(given.len()).unwrap_or(u32::MAX);
        sources
            .iter()
            .map(|source| {
                let recorded = (0u32..)
                    .zip(given)
                    .find(|(_, look)| look.body.as_ref() == Some(source));
                match recorded {
                    Some((number, _)) => number,
                    None => {
                        let number = next;
                        next = next.saturating_add(1);
                        number
                    }
                }
            })
            .collect()
    }

    /// A component's display name.
    pub fn name(&self, uid: ComponentUid) -> String {
        if uid.is_root() {
            return self.root_name.clone();
        }
        self.component(uid)
            .map_or_else(|| uid.to_string(), |c| c.name.clone())
    }

    /// An occurrence by its uid, through the index (mitcad#3721).
    pub fn occurrence(&self, uid: OccurrenceUid) -> Option<&Occurrence> {
        let at = self.index.position(&self.occurrences, uid)?;
        self.occurrences.get(at)
    }

    pub fn occurrence_mut(&mut self, uid: OccurrenceUid) -> Option<&mut Occurrence> {
        let at = self.index.position(&self.occurrences, uid)?;
        self.occurrences.get_mut(at)
    }

    /// How many occurrences the lookups of this assembly and of its copies
    /// have read so far (mitcad#3721): one for a lookup by uid the index
    /// answers, every occurrence for a search of the whole list or an
    /// index made. The tests' operation counter: a design's lookups grow
    /// with its occurrences, not with their square.
    #[cfg(feature = "testing")]
    pub fn lookups(&self) -> u64 {
        self.index.lookups.load(Ordering::Relaxed)
    }

    /// The occurrences placed directly in each component, in the order of
    /// `occurrences` (mitcad#3721): [`Assembly::children`] of every
    /// component at once, for a walk through the whole tree.
    pub fn children_by_parent(&self) -> BTreeMap<ComponentUid, Vec<&Occurrence>> {
        self.index.count(self.occurrences.len());
        let mut out: BTreeMap<ComponentUid, Vec<&Occurrence>> = BTreeMap::new();
        for o in &self.occurrences {
            out.entry(o.parent).or_default().push(o);
        }
        out
    }

    /// The components that can be seen: the root, and those with a placement
    /// whose path from the root has every occurrence shown. All in one walk
    /// down the tree (mitcad#8130), where [`Assembly::paths_to`] searches
    /// every occurrence for each step up from one component.
    pub(crate) fn components_in_sight(&self) -> BTreeSet<ComponentUid> {
        let children = self.children_by_parent();
        let mut seen = BTreeSet::from([ComponentUid::ROOT]);
        let mut level = vec![ComponentUid::ROOT];
        for _ in 0..MAX_DEPTH {
            let mut below = Vec::new();
            for o in level.iter().filter_map(|c| children.get(c)).flatten() {
                if o.visible && seen.insert(o.component) {
                    below.push(o.component);
                }
            }
            if below.is_empty() {
                break;
            }
            level = below;
        }
        seen
    }

    /// The copies a Rectangular, Circular or Path Pattern or a Mirror of
    /// components `feature` placed (mitcad#3111), by their sources and
    /// steps (mitcad#3721: a lookup per copy went through every
    /// occurrence). The first one of a key, as a search of the list finds.
    pub(crate) fn pattern_copies(
        &self,
        feature: FeatureUid,
    ) -> HashMap<(&[OccurrenceUid], crate::features::component_pattern::Step), OccurrenceUid> {
        self.index.count(self.occurrences.len());
        let mut out = HashMap::new();
        for o in &self.occurrences {
            if let Some(p) = &o.pattern
                && p.feature == feature
                && p.target.is_none()
                && let Some(step) = p.step
            {
                out.entry((p.source.0.as_slice(), step)).or_insert(o.uid);
            }
        }
        out
    }

    /// The copies a Pattern at Points `feature` placed, by their sources
    /// and targets (mitcad#3760: a lookup per copy went through every
    /// occurrence). The first one of a key, as a search of the list finds.
    pub(crate) fn point_copies(
        &self,
        feature: FeatureUid,
    ) -> crate::features::point_pattern::PointMap<'_, OccurrenceUid> {
        self.index.count(self.occurrences.len());
        let mut out = crate::features::point_pattern::PointMap::default();
        for o in &self.occurrences {
            if let Some(p) = &o.pattern
                && p.feature == feature
                && let Some(target) = &p.target
            {
                out.insert(p.source.0.as_slice(), target, o.uid);
            }
        }
        out
    }

    /// The linked component whose design `component` is a component of,
    /// kept with its components (mitcad#2209): read only like it. None for
    /// any other component (also the linked component itself).
    pub fn linked_in(&self, component: ComponentUid) -> Option<ComponentUid> {
        self.components
            .iter()
            .find(|c| {
                c.link
                    .as_ref()
                    .and_then(|l| l.tree.as_ref())
                    .is_some_and(|t| t.holds(component))
            })
            .map(|c| c.uid)
    }

    /// Whether `component` is a linked design, or a component of one kept
    /// with its components: made from a file and read again from it.
    pub fn is_linked(&self, component: ComponentUid) -> bool {
        self.component(component).is_some_and(|c| c.link.is_some())
            || self.linked_in(component).is_some()
    }

    /// [`Assembly::linked_in`] of every component that is kept with a
    /// linked one, for a walk through all of them (mitcad#7018).
    pub fn linked_in_all(&self) -> BTreeMap<ComponentUid, ComponentUid> {
        let mut out = BTreeMap::new();
        for c in &self.components {
            if let Some(tree) = c.link.as_ref().and_then(|l| l.tree.as_ref()) {
                for held in &tree.components {
                    out.entry(held.component).or_insert(c.uid);
                }
            }
        }
        out
    }

    /// An occurrence's display name, `Component1:2`.
    pub fn occurrence_name(&self, uid: OccurrenceUid) -> String {
        self.occurrence(uid).map_or_else(
            || uid.to_string(),
            |o| format!("{}:{}", self.name(o.component), o.number),
        )
    }

    /// Whether a kept placement of a free part of the flexible occurrence
    /// `flexible` still applies (mitcad#2016): `path` leads through
    /// flexible occurrences, each placed in the component of the one
    /// before, to an occurrence placed in the last one's component that
    /// is not grounded there. One whose part was deleted (or a linked
    /// design's part that is gone) no longer does, and is left out
    /// without an error.
    pub fn flex_path_holds(&self, flexible: OccurrenceUid, path: &[OccurrenceUid]) -> bool {
        let Some((part, through)) = path.split_last() else {
            return false;
        };
        let mut at = match self.occurrence(flexible) {
            Some(o) if o.flexible.is_some() => o.component,
            _ => return false,
        };
        for o in through {
            match self.occurrence(*o) {
                Some(o) if o.parent == at && o.flexible.is_some() => at = o.component,
                _ => return false,
            }
        }
        self.occurrence(*part)
            .is_some_and(|p| p.parent == at && !p.grounded)
    }

    /// A flexible occurrence's values as a design file keeps them: the
    /// kept placements that no longer apply left out (mitcad#2016).
    pub fn saved_flex(&self, uid: OccurrenceUid) -> Option<Flex> {
        let mut flex = self.occurrence(uid)?.flexible.clone()?;
        flex.placements
            .retain(|p| self.flex_path_holds(uid, &p.path));
        Some(flex)
    }

    /// The occurrences placed directly in a component.
    /// A search of every occurrence: [`Assembly::children_by_parent`] for
    /// many components.
    pub fn children(&self, parent: ComponentUid) -> impl Iterator<Item = &Occurrence> {
        self.index.count(self.occurrences.len());
        self.occurrences.iter().filter(move |o| o.parent == parent)
    }

    /// The occurrences of a component.
    pub fn occurrences_of(&self, component: ComponentUid) -> impl Iterator<Item = &Occurrence> {
        self.index.count(self.occurrences.len());
        self.occurrences
            .iter()
            .filter(move |o| o.component == component)
    }

    /// The component a feature made, if any; of the several of New
    /// Components (mitcad#7513) the first ([`Assembly::all_created_by`]).
    pub fn created_by(&self, feature: FeatureUid) -> Option<ComponentUid> {
        self.all_created_by(feature).next()
    }

    /// The components a feature made, in the order it made them.
    pub fn all_created_by(&self, feature: FeatureUid) -> impl Iterator<Item = ComponentUid> {
        self.components
            .iter()
            .filter(move |c| c.created_by == Some(feature))
            .map(|c| c.uid)
    }

    /// The component a feature made for its body `body`: the one of the
    /// body's area (New Components, mitcad#7513), else the one it made for
    /// all; None when it made none for it.
    pub fn created_for_body(&self, feature: FeatureUid, body: BodyUid) -> Option<ComponentUid> {
        let mut made = self
            .components
            .iter()
            .filter(|c| c.created_by == Some(feature));
        let area = (body.feature == feature).then(|| crate::features::areas::area_of(body));
        made.find(|c| c.created_for.is_none() || c.created_for == area)
            .map(|c| c.uid)
    }

    /// The feature that made a component together with others, and which of
    /// its areas the component is of (New Components, mitcad#7513); None
    /// for a component made alone.
    pub fn made_with_others(&self, component: ComponentUid) -> Option<(FeatureUid, u32)> {
        let def = self.component(component)?;
        let (maker, area) = def.created_by.zip(def.created_for)?;
        (self.all_created_by(maker).count() > 1).then_some((maker, area))
    }

    /// Whether `inner` is `outer` or placed in it, directly or through
    /// other components.
    pub fn contains(&self, outer: ComponentUid, inner: ComponentUid) -> bool {
        let mut seen = BTreeSet::new();
        let mut todo = vec![outer];
        while let Some(c) = todo.pop() {
            if c == inner {
                return true;
            }
            if seen.insert(c) {
                todo.extend(self.children(c).map(|o| o.component));
            }
        }
        false
    }

    /// The next free `<base><n>` component name.
    #[doc(hidden)]
    pub fn unused_name(&self, base: &str) -> String {
        (1..)
            .map(|n| format!("{base}{n}"))
            .find(|name| *name != self.root_name && self.components.iter().all(|c| &c.name != name))
            .expect("an unused name exists")
    }

    /// Makes a component (not yet placed anywhere).
    pub fn create(&mut self, name: Option<&str>, created_by: Option<FeatureUid>) -> ComponentUid {
        let uid = ComponentUid(self.next_component);
        self.next_component += 1;
        let name = match name {
            Some(name) => name.to_owned(),
            None => self.unused_name("Component"),
        };
        self.components.push(ComponentDef {
            uid,
            name,
            created_by,
            created_for: None,
            link: None,
            library: None,
            policy: Policy::GENERAL,
            build: None,
            listed: None,
            missing_file: None,
            in_place: false,
            purchased: Vec::new(),
            color: None,
            join_tolerance: None,
            flow: None,
            driver: None,
            row_dimensions: Vec::new(),
        });
        uid
    }

    /// Whether both hold the same but for the numbers the next component
    /// and occurrence take, which no evaluation reads: after an undo they
    /// can be larger than they were (mitcad#6877,
    /// `document/parameter_numbers.rs`).
    pub(crate) fn same_but_counters(&self, other: &Self) -> bool {
        let Self {
            root_name,
            components,
            occurrences,
            active,
            next_component: _,
            next_occurrence: _,
            root_policy,
            poses,
            index: _,
            component_index: _,
            ended: _,
        } = self;
        *active == other.active
            && *root_name == other.root_name
            && *root_policy == other.root_policy
            && *poses == other.poses
            && *occurrences == other.occurrences
            && *components == other.components
    }

    /// A component's policy (the general defaults for one that does not
    /// exist).
    pub fn policy(&self, uid: ComponentUid) -> Policy {
        if uid.is_root() {
            return self.root_policy;
        }
        self.component(uid).map_or(Policy::GENERAL, |c| c.policy)
    }

    /// Sets a component's policy; false when it does not exist.
    #[doc(hidden)]
    pub fn set_policy(&mut self, uid: ComponentUid, policy: Policy) -> bool {
        if uid.is_root() {
            self.root_policy = policy;
            return true;
        }
        match self.component_mut(uid) {
            Some(c) => {
                c.policy = policy;
                true
            }
            None => false,
        }
    }

    /// Places a component in `parent`; the caller checks that this makes
    /// no cycle ([`Assembly::contains`]).
    pub fn place(
        &mut self,
        component: ComponentUid,
        parent: ComponentUid,
        transform: Transform,
    ) -> OccurrenceUid {
        let number = self.next_number(component);
        self.place_numbered(component, parent, transform, number)
    }

    /// The number in the name of a component's next occurrence.
    pub(crate) fn next_number(&self, component: ComponentUid) -> u32 {
        self.occurrences_of(component)
            .map(|o| o.number)
            .max()
            .unwrap_or(0)
            + 1
    }

    /// [`Assembly::place`] with the number in the new occurrence's name
    /// ([`Assembly::next_number`], counted on by the caller for many
    /// occurrences at once: mitcad#3721).
    pub(crate) fn place_numbered(
        &mut self,
        component: ComponentUid,
        parent: ComponentUid,
        transform: Transform,
        number: u32,
    ) -> OccurrenceUid {
        let uid = OccurrenceUid(self.next_occurrence);
        self.next_occurrence += 1;
        self.index.placed(uid, self.occurrences.len());
        self.occurrences.push(Occurrence {
            uid,
            component,
            parent,
            transform,
            grounded: false,
            visible: true,
            transparent: false,
            number,
            pattern: None,
            flexible: None,
            folder: None,
        });
        uid
    }

    /// Removes a component with its occurrences and the occurrences placed
    /// in it (its features are the caller's).
    pub fn remove(&mut self, uid: ComponentUid) {
        self.components.retain(|c| c.uid != uid);
        self.occurrences
            .retain(|o| o.component != uid && o.parent != uid);
        if !self.exists(self.active) {
            self.active = ComponentUid::ROOT;
        }
    }

    /// Occurrences available at a recomputed timeline position. Definition
    /// state retains inactive pattern IDs for edits, undo and file round trips.
    #[doc(hidden)]
    pub fn at_placements(&self, placements: &BTreeMap<OccurrenceUid, Transform>) -> Self {
        let mut assembly = self.clone();
        assembly
            .occurrences
            .retain(|o| o.pattern.is_none() || placements.contains_key(&o.uid));
        assembly
    }

    /// This assembly without the placements `ended` names (mitcad#8216):
    /// the occurrences ended wherever they are go, and the walks leave out
    /// those ended at one path.
    pub(crate) fn without(mut self, ended: crate::ended_placements::EndedPlacements) -> Self {
        let whole = ended.whole();
        if !whole.is_empty() {
            self.occurrences.retain(|o| !whole.contains(&o.uid));
        }
        self.ended = ended;
        self
    }

    /// The placements ended in this assembly.
    pub fn ended(&self) -> &crate::ended_placements::EndedPlacements {
        &self.ended
    }

    /// Every body as placed in the design: the root's bodies, then each
    /// occurrence's in a depth-first walk of the occurrence tree.
    /// `placement` gives an occurrence's transform at the timeline marker
    /// and `bodies` a component's bodies.
    pub fn instances(
        &self,
        placement: &dyn Fn(OccurrenceUid) -> Transform,
        bodies: &dyn Fn(ComponentUid) -> Vec<BodyUid>,
    ) -> Vec<Instance> {
        self.instances_flexed(placement, &BTreeMap::new(), bodies)
    }

    /// [`Assembly::instances`] with the occurrences inside flexible ones
    /// where `flexed` places them for those (mitcad#1793).
    pub fn instances_flexed(
        &self,
        placement: &dyn Fn(OccurrenceUid) -> Transform,
        flexed: &crate::joints::Flexed,
        bodies: &dyn Fn(ComponentUid) -> Vec<BodyUid>,
    ) -> Vec<Instance> {
        self.instances_at(placement, flexed, &|_, component| bodies(component))
    }

    /// [`Assembly::instances_flexed`] with `bodies` giving the bodies of
    /// each occurrence by its path from the root and its component: a
    /// machined occurrence shows its own (mitcad#2131).
    pub fn instances_at(
        &self,
        placement: &dyn Fn(OccurrenceUid) -> Transform,
        flexed: &crate::joints::Flexed,
        bodies: &dyn Fn(&[OccurrenceUid], ComponentUid) -> Vec<BodyUid>,
    ) -> Vec<Instance> {
        let mut out = Vec::new();
        let mut path = Vec::new();
        let envelopes = self
            .components
            .iter()
            .filter_map(|c| {
                let tree = c.link.as_ref()?.tree.as_ref()?;
                (!tree.envelopes.is_empty()).then_some((c.uid, tree))
            })
            .collect();
        // Every component's occurrences at once: a search of the whole
        // list for each component placed grew with the square of the
        // occurrences (mitcad#3721).
        let children = self.children_by_parent();
        Self::walk(
            ComponentUid::ROOT,
            Transform::IDENTITY,
            true,
            &mut path,
            &|path: &[OccurrenceUid], o: OccurrenceUid| {
                crate::joints::flexed_step(flexed, path, o).unwrap_or_else(|| placement(o))
            },
            bodies,
            &envelopes,
            &children,
            &self.ended,
            &mut out,
        );
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn walk(
        component: ComponentUid,
        transform: Transform,
        visible: bool,
        path: &mut Vec<OccurrenceUid>,
        placement: &dyn Fn(&[OccurrenceUid], OccurrenceUid) -> Transform,
        bodies: &dyn Fn(&[OccurrenceUid], ComponentUid) -> Vec<BodyUid>,
        envelopes: &BTreeMap<ComponentUid, &LinkTree>,
        children: &BTreeMap<ComponentUid, Vec<&Occurrence>>,
        ended: &crate::ended_placements::EndedPlacements,
        out: &mut Vec<Instance>,
    ) {
        let tree = envelopes.get(&component).copied();
        let owned = bodies(path, component);
        let envelope = path
            .last()
            .and_then(|uid| tree.and_then(|tree| tree.envelope(*uid)))
            .filter(|envelope| owned.contains(&envelope.body()));
        for body in owned {
            if !match envelope {
                Some(envelope) => envelope.body() == body,
                None => tree.is_none_or(|tree| !tree.is_envelope_body(body)),
            } {
                continue;
            }
            out.push(Instance {
                path: path.clone(),
                component,
                body,
                transform,
                visible,
            });
        }
        if envelope.is_some() || path.len() >= MAX_DEPTH {
            return;
        }
        for o in children.get(&component).into_iter().flatten() {
            if path.contains(&o.uid) {
                continue;
            }
            let placed = transform.after(&placement(path, o.uid));
            path.push(o.uid);
            // Not a placement a Remove Component step ended (mitcad#8216).
            if !ended.ends_at(path) {
                Self::walk(
                    o.component,
                    placed,
                    visible && o.visible,
                    path,
                    placement,
                    bodies,
                    envelopes,
                    children,
                    ended,
                    out,
                );
            }
            path.pop();
        }
    }

    /// The paths from the root to every placement of a component (one
    /// empty path for the root itself), without those ended in this
    /// assembly ([`Self::ended`]).
    pub fn paths_to(&self, component: ComponentUid) -> Vec<Vec<OccurrenceUid>> {
        if component.is_root() {
            return vec![Vec::new()];
        }
        let mut paths = Vec::new();
        for o in self.occurrences_of(component) {
            if o.parent == component {
                continue;
            }
            for mut path in self.paths_to(o.parent) {
                if path.len() < MAX_DEPTH {
                    path.push(o.uid);
                    if !self.ended.ends_at(&path) {
                        paths.push(path);
                    }
                }
            }
        }
        paths
    }

    /// The paths through which a flexible occurrence of `outer` moves the
    /// joints of `inner` (mitcad#1805, mitcad#6507): from `outer` down
    /// through flexible occurrences only, to one that places `inner`; an
    /// empty one when the two are the same.
    pub(crate) fn flexible_paths(
        &self,
        outer: ComponentUid,
        inner: ComponentUid,
    ) -> Vec<Vec<OccurrenceUid>> {
        self.index.count(self.occurrences.len());
        let flexible: Vec<&Occurrence> = self
            .occurrences
            .iter()
            .filter(|o| o.flexible.is_some())
            .collect();
        let mut found = Vec::new();
        let mut todo = vec![(outer, Vec::new())];
        while let Some((component, path)) = todo.pop() {
            if component == inner {
                found.push(path);
                continue;
            }
            if path.len() == MAX_DEPTH {
                continue;
            }
            for o in flexible.iter().filter(|o| o.parent == component) {
                let mut below = path.clone();
                below.push(o.uid);
                todo.push((o.component, below));
            }
        }
        found
    }

    /// Text of a path: occurrence names joined by `/` (`Arm:1/Pin:2`).
    pub fn path_name(&self, path: &[OccurrenceUid]) -> String {
        path.iter()
            .map(|o| self.occurrence_name(*o))
            .collect::<Vec<_>>()
            .join("/")
    }

    /// Finds a path by its uids (`O1/O4`) or names (`Arm:1/Pin:2`); the
    /// empty text is the root.
    pub fn find_path(&self, text: &str) -> Option<Vec<OccurrenceUid>> {
        let text = text.trim();
        if text.is_empty() {
            return Some(Vec::new());
        }
        let mut parent = ComponentUid::ROOT;
        let mut path = Vec::new();
        for part in text.split('/') {
            let o = self
                .children(parent)
                .find(|o| o.uid.to_string() == part || self.occurrence_name(o.uid) == part)?;
            path.push(o.uid);
            parent = o.component;
        }
        Some(path)
    }

    /// Gives each occurrence whose number an earlier one of its component
    /// has the next free number, and tells how many there were
    /// (mitcad#6555): an older Replace Component could keep a replaced
    /// occurrence's number beside an equal one of the replacement. The
    /// next free number is one past the component's largest, as for a new
    /// occurrence; where a design file may not have that one, the smallest
    /// that is free.
    pub(crate) fn renumber_repeated(&mut self) -> usize {
        let mut taken = BTreeSet::new();
        let repeated: Vec<usize> = self
            .occurrences
            .iter()
            .enumerate()
            .filter(|(_, o)| !taken.insert((o.component, o.number)))
            .map(|(i, _)| i)
            .collect();
        for i in &repeated {
            let o = &mut self.occurrences[*i];
            let largest = taken
                .range((o.component, 0)..=(o.component, u32::MAX))
                .next_back()
                .map_or(0, |(_, number)| *number);
            o.number = if largest < LARGEST_U32_ID {
                largest + 1
            } else {
                (1..=LARGEST_U32_ID)
                    .find(|number| !taken.contains(&(o.component, *number)))
                    .expect("fewer occurrences than numbers")
            };
            taken.insert((o.component, o.number));
        }
        repeated.len()
    }

    /// Checks the structure read from a file: known components, parents
    /// and features, no cycles, unique component names. Occurrences'
    /// numbers are unique after [`Assembly::renumber_repeated`].
    pub(crate) fn check(&self, features: &BTreeSet<FeatureUid>) -> Result<(), String> {
        let mut names = BTreeSet::from([self.root_name.as_str()]);
        for c in &self.components {
            if c.uid.is_root() {
                return Err("components: C0 is the root component".to_owned());
            }
            if c.name.trim().is_empty() {
                return Err(format!("component {}: the name is empty", c.uid));
            }
            if !names.insert(c.name.as_str()) {
                return Err(format!("component name {} is used more than once", c.name));
            }
            if let Some(f) = c.created_by.filter(|f| !features.contains(f)) {
                return Err(format!("{}: feature {f} does not exist", c.name));
            }
            if let Some(link) = c.link.as_ref().filter(|l| !features.contains(&l.feature)) {
                return Err(format!(
                    "{}: feature {} does not exist",
                    c.name, link.feature
                ));
            }
            // The features made for a design kept with its components
            // (mitcad#2209).
            let tree = c.link.as_ref().and_then(|l| l.tree.as_ref());
            if let Some(f) = tree.and_then(|t| {
                t.components
                    .iter()
                    .map(|c| c.feature)
                    .chain(t.features.iter().map(|f| f.feature))
                    .chain(t.envelopes.iter().map(|envelope| envelope.feature))
                    .find(|f| !features.contains(f))
            }) {
                return Err(format!("{}: feature {} does not exist", c.name, f));
            }
            if tree.is_some_and(|tree| {
                tree.envelopes
                    .iter()
                    .any(|envelope| !(envelope.detail.is_finite() && envelope.detail > 0.0))
            }) {
                return Err(format!(
                    "{}: the envelope detail size must be above zero",
                    c.name
                ));
            }
        }
        for o in &self.occurrences {
            if let Some(pattern) = &o.pattern
                && !features.contains(&pattern.feature)
            {
                return Err(format!(
                    "occurrence {}: pattern {} does not exist",
                    o.uid, pattern.feature
                ));
            }
            for c in [o.component, o.parent] {
                if !self.exists(c) {
                    return Err(format!(
                        "occurrence {}: component {c} does not exist",
                        o.uid
                    ));
                }
            }
            if o.component.is_root() {
                return Err(format!(
                    "occurrence {}: the root component cannot be placed",
                    o.uid
                ));
            }
            if !(o.transform.is_finite() && is_rigid(&o.transform)) {
                return Err(format!(
                    "occurrence {}: the transform must be a rotation and a translation",
                    o.uid
                ));
            }
        }
        for o in &self.occurrences {
            if self.contains(o.component, o.parent) {
                return Err(format!(
                    "occurrence {}: {} would contain itself",
                    o.uid,
                    self.name(o.component)
                ));
            }
        }
        if !self.exists(self.active) {
            return Err(format!(
                "the active component {} does not exist",
                self.active
            ));
        }
        Ok(())
    }
}

/// Whether a transform is a rotation and a translation, within the
/// rounding of imported matrices.
pub fn is_rigid(t: &Transform) -> bool {
    orthonormality_error(&t.linear) <= 1e-6 && t.determinant() > 0.0
}

// Occurrence placements kept rigid (mitcad#1664): what a drag, the joint
// solver or any command stores is made a rotation and a translation before
// it is kept, so that rounding cannot pile up over many drags; opening a
// design straightens one that drifted (also far: older builds compounded
// the drift, mitcad#1666), and saving never writes one that opening would
// refuse.

/// The largest deviation of the orthonormality products (`Mᵀ·M` from the
/// identity) that the commands which store placements straighten to the
/// nearest rotation instead of refusing. A scale or a mirror is far beyond
/// it; opening a design takes the wider [`DRIFT_BAND`].
pub const STRAIGHTENED: f64 = 1e-3;

/// The singular values (the stretches along the principal axes) a
/// placement read from a design file may have and still be straightened to
/// its nearest rotation: the drift older builds piled up over many drags
/// shrank placements by up to about 8 % (mitcad#1664, mitcad#1666). A
/// deliberate scale (2), a mirror and a degenerate transform are outside
/// it.
pub const DRIFT_BAND: (f64, f64) = (0.5, 1.5);

/// The deviation within which a placement is kept as it is, bit for bit:
/// the rounding of composing exact rotations.
const STRAIGHT: f64 = 1e-9;

/// The largest deviation of `Mᵀ·M` from the identity: 0 for an exact
/// rotation or mirror. Infinite for a matrix with a non-finite entry.
pub fn orthonormality_error(m: &[[f64; 3]; 3]) -> f64 {
    let deviations = (0..3).flat_map(|r| {
        (0..3).map(move |c| {
            let product: f64 = (0..3).map(|k| m[k][r] * m[k][c]).sum();
            (product - f64::from(u8::from(r == c))).abs()
        })
    });
    let mut worst = 0.0_f64;
    for deviation in deviations {
        if !deviation.is_finite() {
            return f64::INFINITY;
        }
        worst = worst.max(deviation);
    }
    worst
}

/// The rigid placement nearest to `t`, its translation kept: `t` itself
/// when it is a rotation within rounding, the nearest rotation (the
/// orthogonal factor of its polar decomposition) when its orthonormality
/// products are off by at most [`STRAIGHTENED`]. None for a non-finite
/// transform, a scale, a mirror or a degenerate one.
pub fn rigid_placement(t: &Transform) -> Option<Transform> {
    nearest_rigid(t, STRAIGHT)
}

/// A placement the joint solver gives, made a rotation and a translation
/// to rounding (mitcad#1666): [`rigid_placement`], but `t` is kept as it
/// is only when it is off by no more than rounding. Each solve that places
/// an occurrence from a frame that is a little off doubles how far off the
/// result is (the solver inverts the frame's rotation by transposing it),
/// so placements kept anywhere within [`rigid_placement`]'s band crept
/// toward it drag after drag; the products of two such (a body seen from
/// another occurrence) then fell outside the geometry's rigid test, and
/// circular edges came out as B-splines that joints could not use.
pub fn solved_placement(t: &Transform) -> Option<Transform> {
    nearest_rigid(t, ROUNDING)
}

/// What [`solved_placement`] keeps as it is: the rounding of a few products
/// of rotations.
const ROUNDING: f64 = 1e-15;

/// The rigid placement nearest to `t`: `t` itself when it is off by at most
/// `keep`, else the nearest rotation when off by at most [`STRAIGHTENED`].
fn nearest_rigid(t: &Transform, keep: f64) -> Option<Transform> {
    if !t.is_finite() || t.determinant() <= 0.0 {
        return None;
    }
    let error = orthonormality_error(&t.linear);
    if error <= keep {
        return Some(*t);
    }
    if error > STRAIGHTENED {
        return None;
    }
    nearest_rotation(t)
}

/// The singular values of a linear part, smallest first: the square roots
/// of the eigenvalues of `Mᵀ·M` (the closed form for a symmetric 3x3).
pub fn singular_values(m: &[[f64; 3]; 3]) -> [f64; 3] {
    let g: [[f64; 3]; 3] =
        std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| m[k][r] * m[k][c]).sum()));
    let off = g[0][1] * g[0][1] + g[0][2] * g[0][2] + g[1][2] * g[1][2];
    let mut eigen = if off <= 0.0 {
        [g[0][0], g[1][1], g[2][2]]
    } else {
        let q = (g[0][0] + g[1][1] + g[2][2]) / 3.0;
        let p =
            (((g[0][0] - q).powi(2) + (g[1][1] - q).powi(2) + (g[2][2] - q).powi(2) + 2.0 * off)
                / 6.0)
                .sqrt();
        let b: [[f64; 3]; 3] = std::array::from_fn(|r| {
            std::array::from_fn(|c| (g[r][c] - if r == c { q } else { 0.0 }) / p)
        });
        let det_b = b[0][0] * (b[1][1] * b[2][2] - b[1][2] * b[2][1])
            - b[0][1] * (b[1][0] * b[2][2] - b[1][2] * b[2][0])
            + b[0][2] * (b[1][0] * b[2][1] - b[1][1] * b[2][0]);
        let phi = (det_b / 2.0).clamp(-1.0, 1.0).acos() / 3.0;
        let largest = q + 2.0 * p * phi.cos();
        let smallest = q + 2.0 * p * (phi + 2.0 * std::f64::consts::PI / 3.0).cos();
        [largest, 3.0 * q - largest - smallest, smallest]
    };
    eigen.sort_by(f64::total_cmp);
    eigen.map(|e| e.max(0.0).sqrt())
}

/// The nearest rotation to a placement read from a design file, its
/// translation kept: for a finite one with a positive determinant whose
/// singular values all lie in [`DRIFT_BAND`] (drift, not a deliberate
/// scale); None for a scale, a mirror, a degenerate or a non-finite one.
pub fn drifted_placement(t: &Transform) -> Option<Transform> {
    if !t.is_finite() || t.determinant() <= 0.0 {
        return None;
    }
    if orthonormality_error(&t.linear) <= STRAIGHT {
        return Some(*t);
    }
    let (low, high) = DRIFT_BAND;
    if !singular_values(&t.linear)
        .iter()
        .all(|s| (low..=high).contains(s))
    {
        return None;
    }
    nearest_rotation(t)
}

/// The orthogonal factor of the polar decomposition of `t`'s linear part
/// (its nearest rotation), the translation kept. X ← X·(3I − XᵀX)/2
/// converges to it for singular values below √3, quadratically near 1:
/// from 1e-3 off four steps reach rounding, from the edges of
/// [`DRIFT_BAND`] about ten. Iterated to convergence, with a cap; None when
/// it does not converge. The determinant stays positive, so it is a
/// rotation.
fn nearest_rotation(t: &Transform) -> Option<Transform> {
    let mut x = t.linear;
    for _ in 0..64 {
        // To rounding: solved placements (mitcad#1666) must not keep even
        // 1e-14 of drift, which later solves would double.
        if orthonormality_error(&x) <= ROUNDING {
            break;
        }
        let xtx: [[f64; 3]; 3] = std::array::from_fn(|r| {
            std::array::from_fn(|c| (0..3).map(|k| x[k][r] * x[k][c]).sum())
        });
        let half: [[f64; 3]; 3] = std::array::from_fn(|r| {
            std::array::from_fn(|c| (3.0 * f64::from(u8::from(r == c)) - xtx[r][c]) / 2.0)
        });
        x = std::array::from_fn(|r| {
            std::array::from_fn(|c| (0..3).map(|k| x[r][k] * half[k][c]).sum())
        });
    }
    let straightened = Transform {
        linear: x,
        translation: t.translation,
    };
    (straightened.is_finite()
        && orthonormality_error(&straightened.linear) <= STRAIGHT
        && straightened.determinant() > 0.0)
        .then_some(straightened)
}

/// The placement a design file keeps for `t`: `t` itself when opening
/// takes it as it is, else its nearest rotation. One with no rotation
/// near it, which no command stores, keeps only its translation (the
/// identity when that is not finite either), so that the file still
/// opens.
pub fn saved_placement(t: &Transform) -> Transform {
    if t.is_finite() && is_rigid(t) {
        return *t;
    }
    drifted_placement(t).unwrap_or_else(|| {
        if t.translation.iter().all(|v| v.is_finite()) {
            Transform::translation(t.translation)
        } else {
            Transform::IDENTITY
        }
    })
}

/// The placement a design has for `t` once it is saved and opened again:
/// [`saved_placement`], and exactly the identity, which a file leaves out,
/// for one that is the identity but for rounding.
pub fn reopened_placement(t: &Transform) -> Transform {
    let saved = saved_placement(t);
    if saved.is_identity() {
        Transform::IDENTITY
    } else {
        saved
    }
}

impl Assembly {
    /// Makes the placements that differ from `before`'s rigid (see
    /// [`rigid_placement`]); those kept from `before` stay as they are.
    /// Fails, naming the occurrence, for one with no rotation near it.
    pub(crate) fn straighten_placements(&mut self, before: &Assembly) -> Result<(), String> {
        let mut straightened = Vec::new();
        for o in &self.occurrences {
            let t = o.transform;
            if t.is_finite() && orthonormality_error(&t.linear) <= STRAIGHT && t.determinant() > 0.0
            {
                continue;
            }
            if before.occurrence(o.uid).is_some_and(|b| b.transform == t) {
                continue;
            }
            let Some(rigid) = rigid_placement(&t) else {
                return Err(format!(
                    "{} would be placed by a transform that is not a rotation and a translation",
                    self.occurrence_name(o.uid)
                ));
            };
            straightened.push((o.uid, rigid));
        }
        for (uid, rigid) in straightened {
            self.occurrence_mut(uid).expect("listed").transform = rigid;
        }
        Ok(())
    }
}

/// A transform as rows of the rotation and the translation, `[[r00, r01,
/// r02, tx], …]` (the file and command form).
pub fn matrix_rows(t: &Transform) -> [[f64; 4]; 3] {
    std::array::from_fn(|r| {
        [
            t.linear[r][0],
            t.linear[r][1],
            t.linear[r][2],
            t.translation[r],
        ]
    })
}

/// The transform of rows of a rotation and a translation; four rows (a
/// 4x4 matrix) need `[0, 0, 0, 1]` last.
pub fn from_rows(rows: &[Vec<f64>]) -> Result<Transform, String> {
    let t = rows_transform(rows)?;
    if t.is_finite() && is_rigid(&t) {
        Ok(t)
    } else {
        Err(NOT_RIGID.to_owned())
    }
}

const NOT_RIGID: &str = "an occurrence transform must be a rotation and a translation";

/// Like [`from_rows`], for an occurrence placement read from a design file
/// (mitcad#1664): one that drifted off a rotation (its singular values in
/// [`DRIFT_BAND`], drift an older MitCad piled up over many drags) is
/// straightened to the nearest rotation, and true tells that it was. A
/// scale, a mirror, a degenerate or a non-finite one is still refused.
pub fn from_rows_straightened(rows: &[Vec<f64>]) -> Result<(Transform, bool), String> {
    let t = rows_transform(rows)?;
    if t.is_finite() && is_rigid(&t) {
        return Ok((t, false));
    }
    drifted_placement(&t)
        .map(|straightened| (straightened, true))
        .ok_or_else(|| NOT_RIGID.to_owned())
}

/// The transform of three or four rows of four numbers, not yet checked.
fn rows_transform(rows: &[Vec<f64>]) -> Result<Transform, String> {
    let shape_error = || "a transform is three or four rows of four numbers".to_owned();
    if !(rows.len() == 3 || rows.len() == 4) || rows.iter().any(|r| r.len() != 4) {
        return Err(shape_error());
    }
    if rows.len() == 4 {
        let last = &rows[3];
        if last[0].abs() + last[1].abs() + last[2].abs() > 1e-9 || (last[3] - 1.0).abs() > 1e-9 {
            return Err("the last row of a 4x4 transform must be [0, 0, 0, 1]".to_owned());
        }
    }
    Ok(Transform {
        linear: std::array::from_fn(|r| std::array::from_fn(|c| rows[r][c])),
        translation: std::array::from_fn(|r| rows[r][3]),
    })
}

/// The inverse of a rigid transform.
pub fn inverse(t: &Transform) -> Transform {
    let linear: [[f64; 3]; 3] = std::array::from_fn(|r| std::array::from_fn(|c| t.linear[c][r]));
    let moved = Transform {
        linear,
        translation: [0.0; 3],
    }
    .apply_vector(t.translation);
    Transform {
        linear,
        translation: moved.map(|v| -v),
    }
}

/// A 4x4 row-major matrix of a transform, for display.
pub fn matrix4(t: &Transform) -> [[f64; 4]; 4] {
    let rows = matrix_rows(t);
    [rows[0], rows[1], rows[2], [0.0, 0.0, 0.0, 1.0]]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shift(x: f64) -> Transform {
        Transform::translation([x, 0.0, 0.0])
    }

    #[test]
    fn instances_compose_the_placements_along_each_path() {
        let mut a = Assembly::default();
        let arm = a.create(None, None);
        let pin = a.create(Some("Pin"), None);
        let o1 = a.place(arm, ComponentUid::ROOT, shift(100.0));
        let o2 = a.place(arm, ComponentUid::ROOT, shift(200.0));
        let o3 = a.place(pin, arm, shift(10.0));
        assert_eq!(a.occurrence_name(o2), "Component1:2");
        assert_eq!(a.occurrence_name(o3), "Pin:1");
        let body = |c: ComponentUid| vec![BodyUid::new(FeatureUid(u64::from(c.0) + 1), 0)];
        let placement = |o: OccurrenceUid| a.occurrence(o).unwrap().transform;
        let instances = a.instances(&placement, &body);
        let found: Vec<(Vec<OccurrenceUid>, f64)> = instances
            .iter()
            .map(|i| (i.path.clone(), i.transform.translation[0]))
            .collect();
        assert_eq!(
            found,
            vec![
                (vec![], 0.0),
                (vec![o1], 100.0),
                (vec![o1, o3], 110.0),
                (vec![o2], 200.0),
                (vec![o2, o3], 210.0),
            ]
        );
        assert_eq!(a.paths_to(pin), vec![vec![o1, o3], vec![o2, o3]]);
        assert_eq!(a.find_path("Component1:2/Pin:1"), Some(vec![o2, o3]));
        assert_eq!(a.find_path("O1/O3"), Some(vec![o1, o3]));
        assert_eq!(a.find_path("Pin:1"), None);
        assert_eq!(a.path_name(&[o1, o3]), "Component1:1/Pin:1");
        assert!(a.contains(arm, pin) && !a.contains(pin, arm));
    }

    #[test]
    fn hidden_occurrences_hide_what_they_contain() {
        let mut a = Assembly::default();
        let arm = a.create(None, None);
        let pin = a.create(None, None);
        let o1 = a.place(arm, ComponentUid::ROOT, Transform::IDENTITY);
        a.place(pin, arm, Transform::IDENTITY);
        a.occurrence_mut(o1).unwrap().visible = false;
        let body = |c: ComponentUid| {
            if c.is_root() {
                vec![]
            } else {
                vec![BodyUid::new(FeatureUid(1), c.0)]
            }
        };
        let placement = |o: OccurrenceUid| a.occurrence(o).unwrap().transform;
        let visible: Vec<bool> = a
            .instances(&placement, &body)
            .iter()
            .map(|i| i.visible)
            .collect();
        assert_eq!(visible, vec![false, false]);
    }

    #[test]
    fn transforms_read_and_invert() {
        let t = from_rows(&[
            vec![0.0, -1.0, 0.0, 5.0],
            vec![1.0, 0.0, 0.0, 6.0],
            vec![0.0, 0.0, 1.0, 7.0],
        ])
        .unwrap();
        let back = inverse(&t).after(&t);
        assert!(back.is_identity());
        assert_eq!(matrix_rows(&t)[0], [0.0, -1.0, 0.0, 5.0]);
        let scaled = vec![vec![2.0, 0.0, 0.0, 0.0]; 3];
        assert!(from_rows(&scaled).is_err());
        assert!(
            from_rows(&[
                vec![1.0, 0.0, 0.0, 0.0],
                vec![0.0, 1.0, 0.0, 0.0],
                vec![0.0, 0.0, 1.0, 0.0],
                vec![0.0, 0.0, 1.0, 1.0],
            ])
            .is_err()
        );
    }

    /// A turn about a skew axis with a translation, its matrix pushed off a
    /// rotation by `off` in two entries.
    fn skewed(off: f64) -> Transform {
        let mut t = Transform::rotation([3.0, -2.0, 7.0], [1.0, 2.0, 2.0], 0.7).unwrap();
        t.linear[0][1] += off;
        t.linear[2][0] -= off;
        t
    }

    #[test]
    fn placements_a_little_off_a_rotation_are_straightened() {
        // An exact rotation stays as it is, bit for bit.
        let exact = skewed(0.0);
        assert_eq!(rigid_placement(&exact), Some(exact));
        assert_eq!(saved_placement(&exact), exact);
        // Off by 1e-5: the nearest rotation, the translation kept.
        let off = skewed(1e-5);
        assert!(!is_rigid(&off));
        let straightened = rigid_placement(&off).unwrap();
        assert!(orthonormality_error(&straightened.linear) <= 1e-12);
        assert!(straightened.determinant() > 0.0);
        assert_eq!(straightened.translation, off.translation);
        assert!(
            straightened
                .linear
                .iter()
                .flatten()
                .zip(exact.linear.iter().flatten())
                .all(|(a, b)| (a - b).abs() < 1e-4),
            "{straightened:?}"
        );
        assert_eq!(saved_placement(&off), straightened);
        // Rounding kept within 1e-9 stays as it is.
        let rounded = skewed(1e-11);
        assert_eq!(rigid_placement(&rounded), Some(rounded));
        // A scale, a mirror, a degenerate or a non-finite one is no
        // rotation.
        let scaled = Transform::scale([0.0; 3], [2.0, 2.0, 2.0]);
        let mirror = Transform::mirror([0.0; 3], [0.0, 0.0, 1.0]).unwrap();
        let flat = Transform::scale([0.0; 3], [1.0, 1.0, 0.0]);
        let mut nan = exact;
        nan.linear[1][1] = f64::NAN;
        for t in [scaled, mirror, flat, nan, skewed(0.01)] {
            assert_eq!(rigid_placement(&t), None, "{t:?}");
            assert!(is_rigid(&saved_placement(&t)));
        }
        assert_eq!(saved_placement(&scaled), Transform::IDENTITY);
    }

    /// A turn with a translation whose linear part is shrunk by `s` across
    /// the turn's axis (the drift older builds piled up, mitcad#1666): its
    /// singular values are `s`, `s` and 1.
    fn shrunk(s: f64) -> (Transform, Transform) {
        let turn = Transform::rotation([3.0, -2.0, 7.0], [0.0, 0.0, 1.0], 0.7).unwrap();
        let shrunk = turn.after(&Transform::scale([0.0; 3], [s, s, 1.0]));
        (
            turn,
            Transform {
                linear: shrunk.linear,
                translation: turn.translation,
            },
        )
    }

    #[test]
    fn a_file_placement_that_drifted_far_is_read_straightened() {
        let rows = |t: &Transform| matrix_rows(t).map(Vec::from).to_vec();
        // 0.147 off (determinant 0.853), as in a reported design: beyond
        // what commands straighten, straightened when read.
        let (turn, drifted) = shrunk(0.9236);
        assert!((orthonormality_error(&drifted.linear) - 0.147).abs() < 1e-3);
        assert!((drifted.determinant() - 0.853).abs() < 1e-3);
        let values = singular_values(&drifted.linear);
        assert!((values[0] - 0.9236).abs() < 1e-6 && (values[2] - 1.0).abs() < 1e-6);
        assert_eq!(rigid_placement(&drifted), None);
        let (read, repaired) = from_rows_straightened(&rows(&drifted)).unwrap();
        assert!(repaired);
        assert!(orthonormality_error(&read.linear) <= 1e-12);
        // The polar factor of a turn times a stretch along its axes is the
        // turn.
        assert!(
            read.linear
                .iter()
                .flatten()
                .zip(turn.linear.iter().flatten())
                .all(|(a, b)| (a - b).abs() < 1e-12),
            "{read:?}"
        );
        assert_eq!(read.translation, drifted.translation);
        assert_eq!(saved_placement(&drifted), read);
        // Near the edges of the band too.
        for s in [0.51, 1.49] {
            let (_, edge) = shrunk(s);
            assert!(from_rows_straightened(&rows(&edge)).unwrap().1, "{s}");
        }
        // A deliberate scale, a stretch outside the band, a mirror or a
        // degenerate one is still refused.
        let mirror = Transform::mirror([0.0; 3], [0.0, 0.0, 1.0]).unwrap();
        for t in [
            Transform::scale([0.0; 3], [2.0, 2.0, 2.0]),
            shrunk(0.4).1,
            shrunk(1.6).1,
            mirror,
            shrunk(0.9236).1.after(&mirror),
            Transform::scale([0.0; 3], [1.0, 1.0, 0.0]),
        ] {
            assert_eq!(drifted_placement(&t), None, "{t:?}");
            assert!(from_rows_straightened(&rows(&t)).is_err(), "{t:?}");
        }
    }

    #[test]
    fn changed_placements_are_straightened_and_kept_ones_left() {
        let mut before = Assembly::default();
        let c = before.create(Some("Arm"), None);
        let kept = before.place(c, ComponentUid::ROOT, skewed(1e-8));
        let moved = before.place(c, ComponentUid::ROOT, Transform::IDENTITY);
        let mut after = before.clone();
        after.occurrence_mut(moved).unwrap().transform = skewed(1e-5);
        after.straighten_placements(&before).unwrap();
        assert_eq!(after.occurrence(kept).unwrap().transform, skewed(1e-8));
        let straightened = after.occurrence(moved).unwrap().transform;
        assert!(orthonormality_error(&straightened.linear) <= 1e-12);
        after.occurrence_mut(moved).unwrap().transform =
            Transform::scale([0.0; 3], [2.0, 2.0, 2.0]);
        let error = after.straighten_placements(&before).unwrap_err();
        assert_eq!(
            error,
            "Arm:2 would be placed by a transform that is not a rotation and a translation"
        );
    }

    /// The occurrence index (mitcad#3721) answers as a search of the list
    /// does after the public list was changed in place: occurrences
    /// removed, reordered and added without [`Assembly::place`], in the
    /// assembly and in a copy of it.
    #[test]
    fn the_occurrence_index_follows_the_list_changed_in_place() {
        let mut a = Assembly::default();
        let part = a.create(None, None);
        let placed: Vec<OccurrenceUid> = (0..6)
            .map(|k| a.place(part, ComponentUid::ROOT, shift(f64::from(k))))
            .collect();
        let numbers: Vec<u32> = placed
            .iter()
            .map(|o| a.occurrence(*o).unwrap().number)
            .collect();
        assert_eq!(numbers, vec![1, 2, 3, 4, 5, 6]);
        let agree = |a: &Assembly| {
            for uid in (0..10).map(OccurrenceUid) {
                assert_eq!(
                    a.occurrence(uid),
                    a.occurrences.iter().find(|o| o.uid == uid),
                    "{uid}"
                );
            }
        };
        agree(&a);
        a.occurrences.retain(|o| o.uid != placed[1]);
        agree(&a);
        a.occurrences.reverse();
        agree(&a);
        let mut moved = a.occurrences.remove(0);
        moved.uid = OccurrenceUid(9);
        a.occurrences.insert(2, moved);
        agree(&a);
        a.occurrence_mut(OccurrenceUid(9)).unwrap().transform = shift(90.0);
        assert_eq!(
            a.occurrences[2].transform,
            shift(90.0),
            "the occurrence the index found is the one in the list"
        );
        let mut copy = a.clone();
        copy.occurrences.swap(0, 3);
        copy.occurrences.truncate(4);
        agree(&copy);
        agree(&a);
        assert_eq!(copy.next_number(part), 7);
    }
}
