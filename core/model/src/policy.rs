// SPDX-License-Identifier: MIT
//! Design policy (mitcad#220): what may be created in, and linked to and
//! from, the root and each component. Every owner (the root counts as
//! one) has nine settings of its own; nothing is inherited through the
//! hierarchy.
//!
//! - Containment: sketches, modelling features and components placed
//!   directly in the owner. Sketches are governed by `sketches` only;
//!   components (child occurrences, also those a feature makes) by
//!   `components`. Assembly features that arrange the owner's occurrences
//!   (joints, rigid groups, assembly constraints, occurrence moves and
//!   captured positions, patterns of occurrences, BUILD's bound lengths
//!   measured between them) and Component from
//!   Bodies (whose component counts under `components`) are not
//!   modelling features. Nor are patterns and mirrors of components
//!   (Rectangular, Circular and Path Pattern and Mirror of occurrences,
//!   mitcad#3657: the one way to repeat identical copies, in any owner)
//!   and construction planes, axes and points (an assembly's datums,
//!   mitcad#3657). The base feature that holds a linked design's bodies
//!   (a linked component's, or a component of a design linked with its
//!   components) is the link's, not a modelling feature of the owner: a
//!   linked design whose root or sub-assembly has the Assembly policy
//!   keeps that policy here.
//! - Sketch attachment: a sketch whose plane is another owner's face or
//!   plane (its `plane_link`) needs both its own owner's
//!   `attach_to_others` and the other owner's `attachments_from_others`.
//!   An owner's first sketch (no sketch or modelling feature of the owner
//!   precedes it in the timeline) may also attach with its owner's
//!   `first_sketch_attaches` and the other owner's
//!   `first_sketch_attachments_from_others` (mitcad#293): either setting of
//!   a side allows that side.
//! - References: every other link to another owner's geometry (linked
//!   projections, extrude objects, combine and split tools, sweep bodies,
//!   construction planes on faces, sketch profiles of another owner's
//!   sketch, mitcad#3553) needs the consumer owner's
//!   `reference_others` and the source owner's `references_from_others`.
//!   An unlinked projection keeps no link and is not a reference. Joints
//!   and assembly constraints connect occurrences and are not governed by
//!   the reference settings.
//!
//! - Movement (mitcad#5279, [`Movement`]): how the components placed
//!   directly in the owner may be moved and kept moved: `free` (the
//!   default), `joints` (only along their joints, assembly constraints and
//!   rigid groups) or `play` (no kept moves: they are only posed for the
//!   session). A field of its own with three values, outside the nine
//!   bools ([`Setting::ALL`]). The model commands that move components
//!   refuse what it does not allow (`document/movement.rs`); a Move or
//!   Captured Position the owner holds already is listed, never removed.
//!
//! - Drawing only (mitcad#5815, [`Policy::drawing_only`]): the owner holds
//!   drawings, 2D drafting and purchased items, and no model geometry at
//!   all: every sketch and feature placed in it (construction geometry and
//!   assembly features too, which the containment settings above leave
//!   alone) breaks `sketches` or `features`, and every component placed in
//!   it breaks `components`, whatever those settings say. The base feature
//!   of a linked design comes with its link, as above. The Drawing Only
//!   preset ([`Policy::DRAWING_ONLY`], id `drawing`) is the Component
//!   preset's start with it on: the root alone, holding no geometry.
//!
//! A policy governs new actions only. Content that breaks it is a
//! violation, listed and counted, never removed or detached; the model
//! keeps evaluating it. Commands refuse a change that adds a violation
//! ([`new_violations`]); one that keeps or removes violations is allowed,
//! so existing objects stay editable.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::assembly::Assembly;
use crate::features::{FeatureDef, FeatureEntry, PatternObjects};
use crate::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use crate::links::{OccurrenceLink, OccurrenceLinkExt};

/// The initial layout and design policies of an empty design.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DesignPreset {
    #[default]
    Hybrid,
    Assembly,
    Component,
    /// The root alone with the Drawing Only policy (mitcad#5815): drawings,
    /// 2D drafting and purchased items, no model geometry.
    DrawingOnly,
}

impl DesignPreset {
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "hybrid" => Some(Self::Hybrid),
            "assembly" => Some(Self::Assembly),
            "part" => Some(Self::Component),
            "drawing" => Some(Self::DrawingOnly),
            _ => None,
        }
    }

    /// Its id, as [`DesignPreset::from_id`] reads it (`part` for
    /// Component, `drawing` for Drawing Only).
    pub fn id(self) -> &'static str {
        match self {
            Self::Hybrid => "hybrid",
            Self::Assembly => "assembly",
            Self::Component => "part",
            Self::DrawingOnly => "drawing",
        }
    }

    /// The preset a design is, read from its root's policy and its
    /// structure (mitcad#3547: the design lists' and the Browser Root's
    /// icons), or None for a custom layout:
    ///
    /// - the root an Assembly: Assembly;
    /// - the root a Component with no occurrence placed in it: Component
    ///   (the Component preset's start since mitcad#3547);
    /// - the root Hybrid with one component definition, a Component placed
    ///   once directly in the root, and no feature of the root's own:
    ///   Component (the layout new Component designs had before);
    /// - the root Drawing Only: Drawing Only (mitcad#5815);
    /// - else the root Hybrid: Hybrid.
    ///
    /// `components` are the definitions with their policies, `occurrences`
    /// each occurrence's component and parent, `root_features` whether the
    /// root owns a sketch or feature.
    pub fn of_layout(
        root: &Policy,
        components: &[(ComponentUid, Policy)],
        occurrences: &[(ComponentUid, ComponentUid)],
        root_features: bool,
    ) -> Option<Self> {
        match root.preset_name()? {
            "assembly" => Some(Self::Assembly),
            "drawing" => Some(Self::DrawingOnly),
            "part" => occurrences
                .iter()
                .all(|(_, parent)| !parent.is_root())
                .then_some(Self::Component),
            _ => {
                let legacy = !root_features
                    && matches!((components, occurrences),
                        ([(uid, policy)], [(component, parent)])
                            if component == uid && parent.is_root() && *policy == Policy::PART);
                Some(if legacy {
                    Self::Component
                } else {
                    Self::Hybrid
                })
            }
        }
    }

    /// [`DesignPreset::of_layout`] of a design's assembly and timeline.
    pub fn of_design<'a>(
        assembly: &Assembly,
        features: impl IntoIterator<Item = &'a FeatureEntry>,
    ) -> Option<Self> {
        let components: Vec<(ComponentUid, Policy)> = assembly
            .components
            .iter()
            .map(|c| (c.uid, c.policy))
            .collect();
        let occurrences: Vec<(ComponentUid, ComponentUid)> = assembly
            .occurrences
            .iter()
            .map(|o| (o.component, o.parent))
            .collect();
        let root_features = features.into_iter().any(|f| f.component.is_root());
        Self::of_layout(
            &assembly.root_policy,
            &components,
            &occurrences,
            root_features,
        )
    }
}

/// The nine settings of one owner, and how its components move
/// (`movement`, mitcad#5279).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Policy {
    /// Sketches may be created in or moved into the owner.
    pub sketches: bool,
    /// Modelling features may be created in or moved into the owner.
    pub features: bool,
    /// Components may be created, inserted or moved directly under it.
    pub components: bool,
    /// Its sketches may attach to another owner's face or plane.
    pub attach_to_others: bool,
    /// Other owners' sketches may attach to its faces and planes.
    pub attachments_from_others: bool,
    /// Its first sketch may attach to another owner's face or plane, also
    /// when `attach_to_others` is off (mitcad#293). A stored policy without
    /// it reads it as on.
    #[serde(default = "on")]
    pub first_sketch_attaches: bool,
    /// Other owners' first sketches may attach to its faces and planes,
    /// also when `attachments_from_others` is off (mitcad#293). A stored
    /// policy without it reads it as on.
    #[serde(default = "on")]
    pub first_sketch_attachments_from_others: bool,
    /// Its sketches and features may reference other owners' geometry.
    pub reference_others: bool,
    /// Other owners may reference its geometry.
    pub references_from_others: bool,
    /// How the components placed directly in it may be moved and kept
    /// moved (mitcad#5279). Left out of the JSON while `free`, so that a
    /// design, an own preset or a project's marker without it reads in
    /// older versions.
    #[serde(default, skip_serializing_if = "Movement::is_free")]
    pub movement: Movement,
    /// The owner holds drawings, 2D drafting and purchased items only, no
    /// model geometry (mitcad#5815): no sketch, feature (construction
    /// geometry and assembly features included) or component of its own,
    /// whatever `sketches`, `features` and `components` say. Left out of
    /// the JSON while off, as `movement` is while free.
    #[serde(default, skip_serializing_if = "is_off")]
    pub drawing_only: bool,
}

/// The serde test of [`Policy::drawing_only`]: written only when on.
fn is_off(value: &bool) -> bool {
    !*value
}

/// How an owner's components may be moved and kept moved (mitcad#5279),
/// from the loosest to the strictest: `free`, `joints`, `play`.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Movement {
    /// Kept moves of any kind (Move/Copy, a placement set, a drag along
    /// joints).
    #[default]
    Free,
    /// Kept moves only along joints, assembly constraints and rigid
    /// groups: a joint drag, Drive Joint.
    Joints,
    /// No kept moves: components are posed for the session only.
    Play,
}

impl Movement {
    /// The three, from the loosest to the strictest.
    pub const ALL: [Self; 3] = [Self::Free, Self::Joints, Self::Play];

    pub fn is_free(&self) -> bool {
        *self == Self::Free
    }

    /// Its name in files, commands and answers.
    pub fn key(self) -> &'static str {
        match self {
            Self::Free => "free",
            Self::Joints => "joints",
            Self::Play => "play",
        }
    }

    /// The movement named `key` (`full` is the window's name of `free`).
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "free" | "full" => Some(Self::Free),
            "joints" => Some(Self::Joints),
            "play" => Some(Self::Play),
            _ => None,
        }
    }

    /// Whether it allows more than `other`.
    pub fn looser_than(self, other: Self) -> bool {
        self < other
    }

    /// The stricter of the two.
    pub fn stricter(self, other: Self) -> Self {
        self.max(other)
    }

    /// Whether it allows a kept move that needs `needed` (`Free` a free
    /// move, `Joints` one along joints).
    pub fn allows(self, needed: Self) -> bool {
        self <= needed
    }
}

impl Policy {
    /// The general defaults, the Hybrid preset: everything allowed
    /// (mitcad#421). What an owner without a stored policy has, a new
    /// design's root and Component1, and a new component.
    pub const GENERAL: Self = Self {
        sketches: true,
        features: true,
        components: true,
        attach_to_others: true,
        attachments_from_others: true,
        first_sketch_attaches: true,
        first_sketch_attachments_from_others: true,
        reference_others: true,
        references_from_others: true,
        movement: Movement::Free,
        drawing_only: false,
    };
    /// Holds sketches and features, with incoming references and first-sketch
    /// attachments allowed. Cross-component references out are opt-in.
    pub const PART: Self = Self {
        sketches: true,
        features: true,
        components: false,
        attach_to_others: false,
        attachments_from_others: false,
        first_sketch_attaches: false,
        first_sketch_attachments_from_others: true,
        reference_others: false,
        references_from_others: true,
        movement: Movement::Free,
        drawing_only: false,
    };
    /// Holds components, no sketches or modelling features of its own;
    /// takes other components' first sketches.
    pub const ASSEMBLY: Self = Self {
        sketches: false,
        features: false,
        components: true,
        reference_others: true,
        ..Self::PART
    };
    /// Holds drawings, 2D drafting and purchased items only (mitcad#5815):
    /// no sketch, feature or component of its own, and so no geometry to
    /// attach to or reference either way.
    pub const DRAWING_ONLY: Self = Self {
        sketches: false,
        features: false,
        components: false,
        attach_to_others: false,
        attachments_from_others: false,
        first_sketch_attaches: false,
        first_sketch_attachments_from_others: false,
        reference_others: false,
        references_from_others: false,
        movement: Movement::Free,
        drawing_only: true,
    };

    /// The policy of a new component that features move into from an
    /// owner with this policy: containment allowed (the general defaults),
    /// the link settings of the owner they came from, so that their links
    /// and the links to their geometry stay as allowed as they were.
    pub fn for_moved_content(&self) -> Self {
        Self {
            attach_to_others: self.attach_to_others,
            attachments_from_others: self.attachments_from_others,
            first_sketch_attaches: self.first_sketch_attaches,
            first_sketch_attachments_from_others: self.first_sketch_attachments_from_others,
            reference_others: self.reference_others,
            references_from_others: self.references_from_others,
            ..Self::GENERAL
        }
    }

    pub fn is_default(&self) -> bool {
        *self == Self::GENERAL
    }

    /// A preset by name: `hybrid` (the general defaults; `defaults`, its
    /// name before mitcad#421, is an alias), `part`, `assembly` or
    /// `drawing` (Drawing Only, mitcad#5815).
    pub fn preset(name: &str) -> Option<Self> {
        match name {
            "hybrid" | "defaults" => Some(Self::GENERAL),
            "part" => Some(Self::PART),
            "assembly" => Some(Self::ASSEMBLY),
            "drawing" => Some(Self::DRAWING_ONLY),
            _ => None,
        }
    }

    /// The preset this policy is, if any. Without sketches,
    /// `first_sketch_attaches` governs nothing and is not compared: an
    /// Assembly stored before the setting existed reads it as on and is
    /// still one (mitcad#293). `movement` is not compared either
    /// (mitcad#5279): an Assembly root whose components move only along
    /// their joints is still an Assembly, with its icons and layout.
    pub fn preset_name(&self) -> Option<&'static str> {
        let this = &Self {
            movement: Movement::Free,
            ..*self
        };
        this.preset_name_of_settings()
    }

    /// [`Policy::preset_name`] of a policy whose movement is free.
    fn preset_name_of_settings(&self) -> Option<&'static str> {
        [
            ("assembly", Self::ASSEMBLY),
            ("part", Self::PART),
            ("hybrid", Self::GENERAL),
            ("drawing", Self::DRAWING_ONLY),
        ]
        .into_iter()
        .find(|(_, p)| {
            p == self
                || (!self.sketches
                    && *p
                        == Self {
                            first_sketch_attaches: p.first_sketch_attaches,
                            ..*self
                        })
        })
        .map(|(name, _)| name)
    }

    /// Whether it allows `setting`: a Drawing Only owner (mitcad#5815)
    /// takes no sketch, feature or component, whatever those say.
    pub fn allows(&self, setting: Setting) -> bool {
        match setting {
            Setting::Sketches => self.sketches && !self.drawing_only,
            Setting::Features => self.features && !self.drawing_only,
            Setting::Components => self.components && !self.drawing_only,
            Setting::AttachToOthers => self.attach_to_others,
            Setting::AttachmentsFromOthers => self.attachments_from_others,
            Setting::FirstSketchAttaches => self.first_sketch_attaches,
            Setting::FirstSketchAttachmentsFromOthers => self.first_sketch_attachments_from_others,
            Setting::ReferenceOthers => self.reference_others,
            Setting::ReferencesFromOthers => self.references_from_others,
        }
    }
}

/// The serde default of the first-sketch settings (mitcad#293).
fn on() -> bool {
    true
}

impl Default for Policy {
    fn default() -> Self {
        Self::GENERAL
    }
}

/// One of the nine settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Setting {
    Sketches,
    Features,
    Components,
    AttachToOthers,
    AttachmentsFromOthers,
    FirstSketchAttaches,
    FirstSketchAttachmentsFromOthers,
    ReferenceOthers,
    ReferencesFromOthers,
}

impl Setting {
    pub const ALL: [Self; 9] = [
        Self::Sketches,
        Self::Features,
        Self::Components,
        Self::AttachToOthers,
        Self::AttachmentsFromOthers,
        Self::FirstSketchAttaches,
        Self::FirstSketchAttachmentsFromOthers,
        Self::ReferenceOthers,
        Self::ReferencesFromOthers,
    ];

    /// The field name of [`Policy`] in files and commands.
    pub fn key(self) -> &'static str {
        match self {
            Self::Sketches => "sketches",
            Self::Features => "features",
            Self::Components => "components",
            Self::AttachToOthers => "attach_to_others",
            Self::AttachmentsFromOthers => "attachments_from_others",
            Self::FirstSketchAttaches => "first_sketch_attaches",
            Self::FirstSketchAttachmentsFromOthers => "first_sketch_attachments_from_others",
            Self::ReferenceOthers => "reference_others",
            Self::ReferencesFromOthers => "references_from_others",
        }
    }
}

/// What breaks a setting: a feature or an occurrence placed in the owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PolicyObject {
    Feature(FeatureUid),
    Occurrence(OccurrenceUid),
}

/// One offending item: for containment the object directly in `owner`;
/// for attachments and references the consumer (a sketch or feature) and
/// `other`, the owner on the other side of the link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Violation {
    pub owner: ComponentUid,
    pub setting: Setting,
    pub object: PolicyObject,
    pub other: Option<ComponentUid>,
}

/// The containment setting a feature is created under, if any.
pub fn containment<P>(def: &FeatureDef<P>) -> Option<Setting> {
    match def {
        FeatureDef::Sketch(_) => Some(Setting::Sketches),
        FeatureDef::ComponentFromBodies(_)
        | FeatureDef::MoveOccurrence(_)
        | FeatureDef::CapturePosition(_)
        | FeatureDef::Joint(_)
        | FeatureDef::AsBuiltJoint(_)
        | FeatureDef::JointOrigin(_)
        | FeatureDef::RigidGroup(_)
        | FeatureDef::ConstraintSet(_)
        | FeatureDef::PatternAtPoints(_)
        | FeatureDef::BoundLength(_)
        | FeatureDef::EdgeFrame(_)
        // A Measured Parameter measures, also in an assembly (mitcad#4708).
        | FeatureDef::MeasuredParameter(_) => None,
        // An assembly's datums and its patterns of components (mitcad#3657),
        // the base feature of a design linked with its components.
        def if is_datum(def) || repeats_occurrences(def) => None,
        FeatureDef::Base(base) if base.linked_tree => None,
        _ => Some(Setting::Features),
    }
}

/// Whether a feature is a construction plane, axis or point: an assembly
/// may hold them (mitcad#3657).
pub(crate) fn is_datum<P>(def: &FeatureDef<P>) -> bool {
    matches!(
        def,
        FeatureDef::ConstructionPlane(_)
            | FeatureDef::ConstructionAxis(_)
            | FeatureDef::ConstructionPoint(_)
    )
}

/// Whether a feature is a Rectangular, Circular or Path Pattern or a
/// Mirror of occurrences (mitcad#3111): it arranges components, as
/// Pattern at Points does (mitcad#3657).
fn repeats_occurrences<P>(def: &FeatureDef<P>) -> bool {
    let objects = match def {
        FeatureDef::RectangularPattern(d) => &d.objects,
        FeatureDef::CircularPattern(d) => &d.objects,
        FeatureDef::PathPattern(d) => &d.objects,
        FeatureDef::Mirror(d) => &d.objects,
        _ => return false,
    };
    matches!(objects, PatternObjects::Components { .. })
}

/// Whether a feature holds the bodies of a linked design in its owner: a
/// linked component's base feature (its link's `feature`) or a base
/// feature of a design linked with its components (mitcad#3657). It comes
/// with the link, so the owner's containment does not govern it.
fn holds_linked_bodies(assembly: &Assembly, entry: &FeatureEntry) -> bool {
    match &entry.def {
        FeatureDef::Base(base) if base.linked_tree => true,
        FeatureDef::Base(_) => assembly
            .component(entry.component)
            .and_then(|c| c.link.as_ref())
            .is_some_and(|link| link.feature == entry.uid),
        _ => false,
    }
}

/// Whether a feature came with its component's link: its base feature, or
/// a sketch or construction feature of the linked design read with it
/// (mitcad#3537). A Drawing Only linked component (mitcad#5815) keeps what
/// its design brings, as the design holds it.
fn comes_with_link(assembly: &Assembly, entry: &FeatureEntry) -> bool {
    holds_linked_bodies(assembly, entry)
        || assembly
            .component(entry.component)
            .and_then(|c| c.link.as_ref())
            .and_then(|link| link.references.as_ref())
            .is_some_and(|r| r.items.iter().any(|item| item.feature == entry.uid))
}

/// Whether a link attaches a sketch (its plane) or references geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LinkKind {
    Attachment,
    Reference,
}

/// Whether a feature links to other components' geometry (the recompute's
/// workers leave it to the recompute, mitcad#842).
pub(crate) fn links_other_components(def: &FeatureDef) -> bool {
    !links(def).is_empty()
}

/// Every link of a feature to other components' geometry, attachments and
/// references alike (mitcad#3288: the Browser's geometry link markers).
pub(crate) fn feature_links(def: &FeatureDef) -> Vec<&OccurrenceLink> {
    links(def).into_iter().map(|(_, link)| link).collect()
}

/// The links of a feature to other components' geometry.
fn links(def: &FeatureDef) -> Vec<(LinkKind, &OccurrenceLink)> {
    let references: Vec<&OccurrenceLink> = match def {
        FeatureDef::Sketch(s) => s
            .projections
            .iter()
            .filter_map(|p| p.link.as_ref())
            .collect(),
        // A 3D sketch's linked reference records (mitcad#1543), its points'
        // faces too (mitcad#1549).
        FeatureDef::SpatialSketch(s) => s
            .attachments()
            .map(|(_, _, source)| source)
            .chain(s.reference_curves().map(|(_, source)| source))
            .chain(s.face_records().map(|(_, _, source)| source))
            .filter_map(|source| source.link())
            .collect(),
        FeatureDef::Combine(c) => c.links().map(|(_, link)| link).collect(),
        FeatureDef::Sweep(s) => s.body_links.values().collect(),
        FeatureDef::SplitBody(s) => s.tool_links.values().collect(),
        FeatureDef::Extrude(x) => x.object_links.values().collect(),
        FeatureDef::Revolve(r) => r.object_links.values().collect(),
        FeatureDef::ConstructionPlane(p) => p
            .links
            .values()
            .chain(p.datum_links.values())
            .chain(p.origin_links.values())
            .collect(),
        FeatureDef::ConstructionAxis(a) => a.links.values().chain(a.datum_links.values()).collect(),
        FeatureDef::ConstructionPoint(p) => {
            p.links.values().chain(p.datum_links.values()).collect()
        }
        FeatureDef::Derive(d) => d.links.values().collect(),
        FeatureDef::BodyTransfer(t) => vec![&t.link],
        // A pulley's or gear's seat on another component's shaft (mitcad#578).
        FeatureDef::Pulley(_) | FeatureDef::Gear(_) | FeatureDef::PrintableBearing(_) => {
            def.seat_link().map(|(_, link)| link).into_iter().collect()
        }
        // A Flex item's nodes on other components' geometry (mitcad#1713).
        FeatureDef::Flex(f) => f.links.values().chain(f.datum_links.values()).collect(),
        // An Isoparametric Curve on another component's face (mitcad#2554).
        FeatureDef::IsoparametricCurve(i) => i.links.values().collect(),
        // A Blend Curve from another component's edge (mitcad#3118).
        FeatureDef::BlendCurve(b) => b.links.values().collect(),
        // A Curve on Face on another component's face, and its ends at what
        // other components hold (mitcad#3532, mitcad#4183).
        FeatureDef::CurveOnFace(c) => c.links.values().chain(c.datum_links.values()).collect(),
        // A Shaft Spline mating another component's spline (mitcad#2708).
        FeatureDef::ShaftSpline(s) => s.mate_link.iter().collect(),
        // A primitive on another component's face (mitcad#4306).
        def => def
            .primitive_links()
            .map(|links| links.values().collect())
            .unwrap_or_default(),
    };
    let mut out: Vec<(LinkKind, &OccurrenceLink)> = references
        .into_iter()
        // Sketch profiles of other components (mitcad#3553).
        .chain(def.profile_links().into_iter().map(|(_, link)| link))
        // Curves of other components a path runs along (mitcad#5438).
        .chain(
            def.path_links()
                .into_iter()
                .flat_map(|links| links.values()),
        )
        .map(|link| (LinkKind::Reference, link))
        .collect();
    if let FeatureDef::Sketch(s) = def
        && let Some(link) = &s.plane_link
    {
        out.push((LinkKind::Attachment, link));
    }
    out
}

/// Whether a feature counts for an owner's first sketch: a sketch or a
/// modelling feature before it makes a sketch not its first (mitcad#293).
pub(crate) fn starts_owner<P>(def: &FeatureDef<P>) -> bool {
    // Construction geometry counts as before mitcad#3657, which only lets
    // an assembly hold it.
    is_datum(def)
        || matches!(
            containment(def),
            Some(Setting::Sketches | Setting::Features)
        )
}

/// The setting of `policy` that refuses one side of a link governed by
/// `setting` (an outgoing or incoming attachment or reference), if any. A
/// first sketch's attachment is also allowed by the side's first-sketch
/// setting (mitcad#293); when both are off, that one is named.
pub(crate) fn refused(policy: &Policy, setting: Setting, first: bool) -> Option<Setting> {
    if policy.allows(setting) {
        return None;
    }
    let first_sketch = match setting {
        Setting::AttachToOthers => Some(Setting::FirstSketchAttaches),
        Setting::AttachmentsFromOthers => Some(Setting::FirstSketchAttachmentsFromOthers),
        _ => None,
    };
    match first_sketch.filter(|_| first) {
        Some(s) if policy.allows(s) => None,
        Some(s) => Some(s),
        None => Some(setting),
    }
}

/// Every violation of a design's content under the policies `policy_of`
/// gives, one entry per offending link (a consumer with two links to the
/// same owner is listed twice; [`unique`] lists it once).
pub(crate) fn violations(
    assembly: &Assembly,
    features: &[std::sync::Arc<FeatureEntry>],
    policy_of: &dyn Fn(ComponentUid) -> Policy,
) -> Vec<Violation> {
    let mut out = Vec::new();
    // Owners with a sketch or modelling feature so far: a sketch of an
    // owner not among them is its first (mitcad#293).
    let mut started = BTreeSet::new();
    for f in features {
        let owner = f.component;
        let own = policy_of(owner);
        let first = !started.contains(&owner);
        if starts_owner(&f.def) {
            started.insert(owner);
        }
        // A Drawing Only owner (mitcad#5815) holds no feature at all: one
        // the containment settings leave alone (construction geometry, an
        // assembly feature) breaks `features` there.
        if let Some(setting) =
            containment(&f.def).or_else(|| own.drawing_only.then_some(Setting::Features))
            && !own.allows(setting)
            && !holds_linked_bodies(assembly, f)
            && !(own.drawing_only && comes_with_link(assembly, f))
        {
            out.push(Violation {
                owner,
                setting,
                object: PolicyObject::Feature(f.uid),
                other: None,
            });
        }
        for (kind, link) in links(&f.def) {
            let Ok(source) = link.source_component(assembly) else {
                continue;
            };
            if source == owner {
                continue;
            }
            let (outgoing, incoming) = match kind {
                LinkKind::Attachment => (Setting::AttachToOthers, Setting::AttachmentsFromOthers),
                LinkKind::Reference => (Setting::ReferenceOthers, Setting::ReferencesFromOthers),
            };
            let object = PolicyObject::Feature(f.uid);
            if let Some(setting) = refused(&own, outgoing, first) {
                out.push(Violation {
                    owner,
                    setting,
                    object,
                    other: Some(source),
                });
            }
            if let Some(setting) = refused(&policy_of(source), incoming, first) {
                out.push(Violation {
                    owner: source,
                    setting,
                    object,
                    other: Some(owner),
                });
            }
        }
    }
    for o in &assembly.occurrences {
        if !policy_of(o.parent).allows(Setting::Components) {
            out.push(Violation {
                owner: o.parent,
                setting: Setting::Components,
                object: PolicyObject::Occurrence(o.uid),
                other: None,
            });
        }
    }
    out
}

/// The occurrences a Move of components or a Captured Position moves
/// (mitcad#5279); none for another feature.
pub(crate) fn moved_occurrences<P>(def: &FeatureDef<P>) -> Vec<OccurrenceUid> {
    match def {
        FeatureDef::MoveOccurrence(m) => m.occurrences.clone(),
        FeatureDef::CapturePosition(c) => c.positions.iter().map(|p| p.occurrence).collect(),
        _ => Vec::new(),
    }
}

/// The Moves of components and Captured Positions that move a component
/// placed directly in `owner`, while `movement` (the owner's) is not free
/// (mitcad#5279): listed and counted as violations are, never removed.
pub(crate) fn movement_violations(
    assembly: &Assembly,
    features: &[std::sync::Arc<FeatureEntry>],
    owner: ComponentUid,
    movement: Movement,
) -> Vec<FeatureUid> {
    if movement.is_free() {
        return Vec::new();
    }
    features
        .iter()
        .filter(|f| {
            moved_occurrences(&f.def)
                .iter()
                .any(|o| assembly.occurrence(*o).is_some_and(|o| o.parent == owner))
        })
        .map(|f| f.uid)
        .collect()
}

/// Each offending object once per owner and setting, in order.
pub fn unique(violations: &[Violation]) -> Vec<(ComponentUid, Setting, PolicyObject)> {
    let set: BTreeSet<_> = violations
        .iter()
        .map(|v| (v.owner, v.setting, v.object))
        .collect();
    set.into_iter().collect()
}

/// The violations `after` has more of than `before` (counted per owner,
/// setting, object and other owner, so that a new link of a consumer that
/// already broke a setting counts too).
pub(crate) fn new_violations(before: &[Violation], after: &[Violation]) -> Vec<Violation> {
    let mut counts: BTreeMap<Violation, i64> = BTreeMap::new();
    for v in before {
        *counts.entry(*v).or_default() -= 1;
    }
    let mut out = Vec::new();
    for v in after {
        let n = counts.entry(*v).or_default();
        *n += 1;
        if *n > 0 && !out.contains(v) {
            out.push(*v);
        }
    }
    out
}
