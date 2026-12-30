// SPDX-License-Identifier: MIT
//! Patterns (Rectangular, Circular and Path Pattern), and the
//! instance logic mirrors share. A pattern places its objects at elements:
//! element 0 is the original (the identity), every other element a copy.
//!
//! - Bodies: each copy is a new body, `<pattern>.b<k>` with
//!   k = (element − 1) · (number of bodies) + (body's position), so the ids
//!   of the other copies stay when an element is suppressed.
//! - Features: the features' tool bodies ([`super::FeatureInfo::tool_use`])
//!   are combined with the bodies again at each element, with the feature's
//!   operation. Adjust (the default) applies the elements one after
//!   another, rebuilding a feature's tool in the element's place when the
//!   feature can ([`super::Evaluate::placed_tool`]) and skipping elements
//!   that reach no body; for a cut or a join it combines them all at once
//!   when that gives the same bodies (no body split apart), which is much
//!   faster on large bodies. Identical and
//!   Optimized move the tool the feature left to every element and combine
//!   them all at once; consecutive features that cut the same bodies (a
//!   hole and the copies of a pattern of it) are cut in one operation with
//!   all their copies. Groups of copies whose boxes stay away from the
//!   bodies' boxes change nothing and are left out of a cut (and of
//!   Adjust's join), before the copies are united ([`reaching`]). A run
//!   of features that all join, or all cut, one body, whose copies stay
//!   apart from the other features' copies, goes in one operation where
//!   that gives the same body and face names (mitcad#855,
//!   [`Copying::together`]).
//! - Optimized patterns of cuts and joins (mitcad#5012) move each separate
//!   piece of a feature's tool (one slot of a two-slot extrusion) on its
//!   own and leave out a piece's copy that does not fit: one that leaves a
//!   face of the tool in the body where the original piece left none (a
//!   slot's floor on a wall below the plate the original slot goes
//!   through), or whose faces are bounded by another kind of body face
//!   than the original piece's (a copy over the plate's edge, bounded by
//!   the plate's side). The step is then applied again without those
//!   copies ([`Copying::leave_out_misfits`]).
//! - Patterns and mirrors of features among the features (patterns of
//!   patterns, mitcad#4): their originals are repeated at every place the
//!   pattern put them (its elements, the original's too), so a pattern of
//!   a pattern places the originals at every product of their elements,
//!   the inner element first. Each copy's faces carry the inner instance's
//!   name inside the outer one's.
//! - Fillets and chamfers among the features (mitcad#105) are applied
//!   again on the copies of the edges they round, found by the copies'
//!   names ([`super::dressup_copies`]); the features then go in timeline
//!   order. With Optimized the faces the features made are copied
//!   instead: the material they added and removed, moved to every
//!   element and joined and cut in one operation each
//!   (`face_copy.rs`), with no fillet or chamfer worked out again.
//! - Faces: the faces of a body bound a boss or a pocket together with
//!   planar caps ([`crate::kernel::Kernel::face_tool`]); its copies are
//!   joined to or cut from the body like a feature's tool.
//!
//! Copied faces are named `<pattern>:inst<element>(<original name>)`; a
//! grid pattern with `cell_names` names the copies off its first row by
//! their cells, `<pattern>:copy<i>.<j>(…)` ([`Cell`], mitcad#2694), and
//! a path pattern with it the copies before its original by their steps,
//! `<pattern>:copyn<steps>.0(…)` (mitcad#2815).
//!
//! Element numbering: along a direction the positions are 0, 1, …, q − 1;
//! when symmetric the q elements lie on both sides of the original: 0, 1,
//! …, q − 1 − ⌊q / 2⌋, then −1, …, −⌊q / 2⌋ (three elements: 0, 1, −1; four:
//! 0, 1, −1, −2). A rectangular pattern numbers the elements direction 1
//! first: element = k1 + n1 · k2. The ids in .f3d designs (experiment K43)
//! may differ; the import matches elements by transform.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::base::{Joined, body_lumps, join_pieces};
use super::bodies::{BodySet, apply_tool, apply_tool_strays, boolean_op, is_sheet};
use super::dressup_copies::{copied_features, is_dressup, repeat_dressup, warn_left_out};
use super::extrude_scope::ReplayRefusal;
use super::face_refs::UNSUPPORTED;
use super::geom_ref::{GeomRef, PathChain, PathCurve, PathRef, Want, path_curve};
use super::mapping::map_params;
use super::pattern_steps::{
    CopyOverride, ParamStep, PatternBoundary, Stepping, Steps, map_overrides, map_own_param_steps,
    map_param_steps,
};
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureDef, FeatureEntry,
    FeatureInfo, FeatureOutput, Operation, References, ToolUse, is_false,
};
use mitcad_vec3::{add, cross, dot, scale as scaled, sub};

use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{
    BooleanOp, BooleanOutput, BooleanPiece, BoundingBox, FaceInfo, Kernel, KernelError, ToolContact,
};
use crate::parameters::ParamId;
use crate::recompute::Read;
use crate::topo::{EdgeName, FaceName, RoleKey};
use crate::transform::{Cell, Instance, Transform, is_copy_role};

/// A line of the pattern trace ([`pattern_trace_on`], mitcad#4911) for the
/// copies of a place (a feature among the pattern's): `trace!(ctx, place,
/// "format", args…)`, after the pattern's and the feature's names and the
/// thread (an import evaluates definitions on several). (A log, as
/// `eprintln!`: the translations' message scan passes its text by.)
macro_rules! trace {
    ($ctx:expr, $place:expr, $($arg:tt)*) => {
        eprintln!(
            "pattern-trace: {} place {} [{:?}]: {}",
            $ctx.feature_name($ctx.uid),
            $ctx.feature_name($place),
            std::thread::current().id(),
            format_args!($($arg)*)
        )
    };
}

/// What a pattern or a mirror repeats (`patternEntityType` in .f3d designs).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum PatternObjects {
    Bodies {
        bodies: Vec<BodyUid>,
    },
    Features {
        features: Vec<FeatureUid>,
    },
    Faces {
        body: BodyUid,
        faces: Vec<FaceName>,
    },
    /// Repeated occurrences of shared component definitions (Pattern at Points).
    Components {
        occurrences: Vec<super::OccurrencePath>,
    },
}

/// The compute option for patterns and mirrors of features.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComputeOption {
    /// Each element separately, its tool rebuilt in place where possible.
    #[default]
    Adjust,
    /// The original tool moved to every element.
    Identical,
    /// As Identical, but the fillets and chamfers among the features are
    /// copied as the faces the features made (`face_copy.rs`) instead
    /// of being worked out again on each copy; a pattern's copy of a
    /// piece of a cut's or join's tool that would leave a face of the tool
    /// the original piece did not leave, or be bounded by another kind of
    /// body face than the original piece, is left out (mitcad#5012).
    Optimized,
}

pub(super) fn is_adjust(option: &ComputeOption) -> bool {
    *option == ComputeOption::Adjust
}

/// What a pattern's, mirror's or scale pattern's `scale` scales copies of
/// features about (`scale_about`, mitcad#5630).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScaleAbout {
    /// The first original's centre of mass (its tool's for a feature),
    /// carried to each copy: what definitions without `scale_about` mean,
    /// the imported designs' Scaled transformations and the designs saved
    /// before it among them.
    #[default]
    CenterOfMass,
    /// Where the first original's tool meets the face or sketch plane it
    /// starts on ([`super::Evaluate::scale_anchor`]), carried to each
    /// copy, as a Size per Step without a scale scales (mitcad#5626): a
    /// smaller copy of a hole or an extruded cut still opens its face, a
    /// smaller boss still stands on it, a hole's copy is built again with
    /// only its diameters scaled, and a copy of a cut that opens no face
    /// is left out with a warning. Features without such a point (and
    /// patterns among the features) keep their centre of mass.
    Contact,
}

pub(super) fn is_center_of_mass(about: &ScaleAbout) -> bool {
    *about == ScaleAbout::CenterOfMass
}

/// How a rectangular pattern's Size per Step scales its copies
/// (`size_step_mode`, mitcad#5710).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SizeStepMode {
    /// In every direction, about the copy's anchor: what definitions
    /// without `size_step_mode` mean.
    #[default]
    Uniform,
    /// Only across the pattern: in the plane of its first two directions
    /// (as resolved), about the same anchor, each copy keeping its extent
    /// along the plane's normal, so a fixed-depth cut stays as deep and a
    /// boss as tall. The scales (`scale`, `scales`) stay uniform.
    InPlane,
}

fn is_uniform(mode: &SizeStepMode) -> bool {
    *mode == SizeStepMode::Uniform
}

/// Whether a pattern's Size per Step scales across the pattern only
/// (mitcad#5710).
fn scales_across_only(def: &FeatureDef) -> bool {
    matches!(def, FeatureDef::RectangularPattern(d) if d.size_step_mode == SizeStepMode::InPlane)
}

/// Why scaling across the pattern only has no plane (mitcad#5710).
const IN_PLANE_NEEDS_TWO: &str =
    "scaling across the pattern only needs a second direction, the plane of the two is scaled in";
const IN_PLANE_PARALLEL: &str =
    "scaling across the pattern only needs two directions that are not parallel";

/// How spacing is given (`PatternDistanceType` in .f3d designs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpacingType {
    /// The distance between neighbouring elements.
    Spacing,
    /// The distance from the first element to the last.
    Extent,
    /// Up to an object (mitcad#3316, rectangular patterns only): along each
    /// direction the extent is measured from the direction's `from` to its
    /// `to` ([`PatternDirection::from`]), less its `offset`, on every
    /// recompute; the copies are spread evenly over it, so that the last
    /// copy's `from` lands on `to`.
    ToObject,
}

/// How a rectangular pattern places its copies along its directions
/// (mitcad#3209).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RectangularLayout {
    /// Rows, columns and layers: a copy at every combination of the
    /// directions' steps.
    #[default]
    Grid,
    /// Two runs from the original, each with its own quantity and spacing:
    /// `direction1`'s copies, then `direction2`'s, sharing the original
    /// (no combinations of the two, no third direction, neither direction
    /// symmetric). Two runs along one axis in opposite directions with
    /// different spacings, or along two axes as an L.
    TwoSided,
}

fn is_grid(layout: &RectangularLayout) -> bool {
    *layout == RectangularLayout::Grid
}

/// One direction of a rectangular pattern.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatternDirection<P = ParamId> {
    pub axis: GeomRef,
    /// Elements along the direction, the original included.
    pub quantity: P,
    /// Spacing or extent (see [`SpacingType`]); negative goes against the
    /// axis. None with [`SpacingType::ToObject`], which measures it.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub distance: Option<P>,
    /// The `quantity` elements on both sides of the original, ⌊quantity /
    /// 2⌋ of them before it (the extent and the spacing as without).
    /// With [`SpacingType::ToObject`] the outermost copies on both sides
    /// lie at the measured extent: the copies before the original reach it,
    /// and with an odd quantity those after it too.
    #[serde(default, skip_serializing_if = "is_false")]
    pub symmetric: bool,
    /// With [`SpacingType::ToObject`] (mitcad#3316): what the extent is
    /// measured from, usually a face, an edge or a vertex of the objects
    /// the pattern repeats: a planar face or a plane at right angles to the
    /// direction, or a point (a vertex, an edge's middle or a circle's
    /// centre, a sketch point, a construction point).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub from: Option<GeomRef>,
    /// With [`SpacingType::ToObject`]: what the extent is measured to (the
    /// object to pattern to), of the same kinds as `from`.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub to: Option<GeomRef>,
    /// With [`SpacingType::ToObject`]: how far before `to` the last copy's
    /// `from` stops (negative: past it); 0 when left out.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub offset: Option<P>,
    /// A pattern of components' axis picked on another occurrence
    /// (mitcad#3111): the absolute path of the occurrence whose component
    /// the axis is geometry of. Omitted: the pattern's own component.
    /// (This path and the two below are boxed: a rectangular pattern has
    /// three directions, and its size is every feature definition's.)
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<Box<super::OccurrencePath>>,
    /// A pattern of components' `from` and `to` picked on an occurrence
    /// (mitcad#6559), usually `from` on the occurrence the pattern repeats
    /// and `to` anywhere in the assembly: the absolute path of the
    /// occurrence whose component each is geometry of, as `occurrence` is
    /// the axis'. Omitted: the pattern's own component.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub from_occurrence: Option<Box<super::OccurrencePath>>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub to_occurrence: Option<Box<super::OccurrencePath>>,
    /// Distance Step (mitcad#5440, [`super::pattern_steps`]): with
    /// [`SpacingType::Spacing`], the gap from copy k to copy k + 1 is the
    /// spacing plus k times this (either sign), so copy k lies at
    /// k · spacing + step · k (k − 1) / 2. None: 0, even spacing.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub distance_step: Option<P>,
    /// Size per Step (mitcad#5440), percent: copy k along the direction is
    /// (size_step / 100)^k of the original's size, scaled about its centre.
    /// None: 100, the same size.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub size_step: Option<P>,
    /// Parameter steps (mitcad#5440): copy k along the direction is built
    /// with each parameter at its value plus k times its step.
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub param_steps: Vec<ParamStep<P>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RectangularPatternDef<P = ParamId> {
    pub objects: PatternObjects,
    pub direction1: PatternDirection<P>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub direction2: Option<PatternDirection<P>>,
    /// A third direction, for a 3D grid of copies (mitcad#1446): the
    /// elements are the product of the three quantities, numbered along
    /// `direction1` first, then `direction2`, then this one.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub direction3: Option<PatternDirection<P>>,
    pub distance_type: SpacingType,
    #[serde(default, skip_serializing_if = "is_adjust")]
    pub compute: ComputeOption,
    /// Copies of features act only on the bodies each feature changed
    /// where the feature has no participants of its own (the `.f3d`
    /// import's patterns, mitcad#74); by default on the feature's
    /// participants, every body without them.
    #[serde(default, skip_serializing_if = "is_false")]
    pub original_bodies: bool,
    /// Scales the copies (FreeCAD's Scaled transformation, mitcad#59): the
    /// last element's factor; element e of n is scaled by
    /// 1 + (factor − 1) · e / (n − 1) about the centre of mass of the first
    /// object (a feature's tool, a body) carried to the copy (through the
    /// elements of patterns among the features too, mitcad#539).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub scale: Option<P>,
    /// The runs the copies are scaled in ([`Scaling`], mitcad#539): the
    /// copies of the originals, numbered the inner patterns' copies first,
    /// fall into this many runs of equal length, run g scaled by
    /// 1 + (scale − 1) · g / (groups − 1). Default: the elements (each
    /// element its own run).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub scale_groups: Option<P>,
    /// Joins each copy of a body to its original when they touch, as a
    /// mirror's `combine` (mitcad#539); bodies only.
    #[serde(default, skip_serializing_if = "is_false")]
    pub combine: bool,
    /// With `combine`: a copy joins every body of the pattern it touches,
    /// not only its original ([`Combine::Any`], mitcad#1006).
    #[serde(default, skip_serializing_if = "is_false")]
    pub combine_any: bool,
    /// The copies the scale's runs are counted over (mitcad#542; default
    /// the pattern's own: the inner patterns' copies times its elements):
    /// more for a pattern inside a pattern of patterns whose runs a later
    /// pattern's scale continues ([`Scaling`]).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub scale_copies: Option<P>,
    /// More scales, each as `scale` with its own runs; the factors
    /// multiply (mitcad#542).
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub scales: Vec<ScaleRule<P>>,
    /// The point the copies are scaled about, carried to each copy,
    /// instead of the first object's centre of mass (mitcad#542).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub scale_center: Option<GeomRef>,
    /// What the scales scale copies of features about (mitcad#5630):
    /// the first original's centre of mass (default), or where its tool
    /// meets its face ([`ScaleAbout::Contact`]).
    #[serde(default, skip_serializing_if = "is_center_of_mass")]
    pub scale_about: ScaleAbout,
    /// Copies of features the pattern does not make, by their numbers
    /// p + P · e (p the inner copy, P the inner copies, e the element;
    /// mitcad#542): patterns of the pattern still place the originals
    /// there, unlike `suppressed_elements`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped_copies: Vec<u32>,
    /// Elements left out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suppressed_elements: Vec<u32>,
    /// Names the copies of a grid by their cells (mitcad#2694,
    /// [`crate::transform::Cell`]): copy (2, 1)'s faces are
    /// `<pattern>:copy2.1(…)` whatever the counts, so that what refers to
    /// them stays when the counts change (a library design's grid of
    /// sockets). Off by default: copies are named by their element numbers,
    /// which designs and scripts made before refer to. An edit that leaves
    /// it out keeps it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub cell_names: bool,
    /// Of each pattern or mirror of features among `objects`, the elements
    /// whose copies it repeats, by their numbers (0 the inner pattern's
    /// original), as a path pattern's (mitcad#2710, mitcad#2722): a
    /// rectangular pattern of one element of an earlier pattern. Every
    /// element when empty (the default).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inner_elements: Vec<u32>,
    /// How the directions combine (mitcad#3209): a grid (the default, left
    /// out when saved, as every pattern made before reads), or two runs
    /// from the original ([`RectangularLayout::TwoSided`]), numbered
    /// element 0 the original, 1 … q1 − 1 along `direction1`, then
    /// q1 … q1 + q2 − 2 along `direction2`.
    #[serde(default, skip_serializing_if = "is_grid")]
    pub layout: RectangularLayout,
    /// Of a pattern of components (mitcad#3111): the absolute path of the
    /// occurrence that places the pattern's component, the frame the
    /// references picked on other occurrences are carried into. Omitted:
    /// its first placement.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub context: Option<super::OccurrencePath>,
    /// Of a pattern of components (mitcad#3111): the copies are placed at
    /// the instances of this pattern instead of along the directions
    /// ([`super::component_pattern::FollowPattern`]); the directions stay
    /// unused.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub follow: Option<super::component_pattern::FollowPattern>,
    /// Of a pattern of components (mitcad#3657): the copies released from
    /// it, ordinary occurrences now, which it no longer makes
    /// ([`super::component_pattern::ReleasedCopy`], by their sources and
    /// steps). An edit that leaves it out keeps it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub released: Vec<super::component_pattern::ReleasedCopy>,
    /// Boundary (mitcad#5440): a copy is made only where its place (the
    /// middle of the originals' box carried to the element) lies inside
    /// this planar face or sketch profile, seen along its normal; copies
    /// are never trimmed. None: every copy.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub boundary: Option<Box<PatternBoundary>>,
    /// Copies placed by hand (mitcad#5440): each its own offsets along the
    /// directions and turn, and none of the increments.
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub overrides: Vec<CopyOverride<P>>,
    /// How the Size per Step scales the copies (mitcad#5710): in every
    /// direction (the default, left out when saved), or only in the plane
    /// of `direction1` and `direction2` ([`SizeStepMode::InPlane`], which
    /// needs both, not parallel), with a third direction too.
    #[serde(default, skip_serializing_if = "is_uniform")]
    pub size_step_mode: SizeStepMode,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CircularPatternDef<P = ParamId> {
    pub objects: PatternObjects,
    pub axis: GeomRef,
    /// Elements, the original included.
    pub quantity: P,
    /// The total angle (radians): a full turn spaces the elements by
    /// angle / quantity, a partial one by angle / (quantity − 1); negative
    /// turns the other way.
    pub angle: P,
    /// The `quantity` elements on both sides of the original, ⌊quantity /
    /// 2⌋ of them turned back from it, at the same spacing as without
    /// (not for a full turn).
    #[serde(default, skip_serializing_if = "is_false")]
    pub symmetric: bool,
    /// A second axis (mitcad#1588): the copies about `axis` turned again
    /// about this one, the elements every product of the two turns,
    /// numbered along `axis` first, then this one (element = k1 + n1 ·
    /// k2), as a rectangular pattern numbers two directions.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub axis2: Option<CircularAxis<P>>,
    #[serde(default, skip_serializing_if = "is_adjust")]
    pub compute: ComputeOption,
    /// Copies of features act only on the bodies each feature changed
    /// where the feature has no participants of its own (the `.f3d`
    /// import's patterns, mitcad#74); by default on the feature's
    /// participants, every body without them.
    #[serde(default, skip_serializing_if = "is_false")]
    pub original_bodies: bool,
    /// Scales the copies, as [`RectangularPatternDef::scale`].
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub scale: Option<P>,
    /// As [`RectangularPatternDef::scale_groups`].
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub scale_groups: Option<P>,
    /// As [`RectangularPatternDef::combine`]; for features too, as a
    /// path pattern's (mitcad#673, mitcad#2929).
    #[serde(default, skip_serializing_if = "is_false")]
    pub combine: bool,
    /// As [`RectangularPatternDef::combine_any`].
    #[serde(default, skip_serializing_if = "is_false")]
    pub combine_any: bool,
    /// As [`RectangularPatternDef::scale_copies`].
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub scale_copies: Option<P>,
    /// As [`RectangularPatternDef::scales`].
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub scales: Vec<ScaleRule<P>>,
    /// As [`RectangularPatternDef::scale_center`].
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub scale_center: Option<GeomRef>,
    /// As [`RectangularPatternDef::scale_about`].
    #[serde(default, skip_serializing_if = "is_center_of_mass")]
    pub scale_about: ScaleAbout,
    /// As [`RectangularPatternDef::skipped_copies`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped_copies: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suppressed_elements: Vec<u32>,
    /// As [`RectangularPatternDef::cell_names`]: the steps about `axis`,
    /// then about `axis2`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub cell_names: bool,
    /// A pattern of components' `axis` picked on another occurrence
    /// (mitcad#3111), as [`PatternDirection::occurrence`].
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub axis_occurrence: Option<super::OccurrencePath>,
    /// As [`RectangularPatternDef::context`].
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub context: Option<super::OccurrencePath>,
    /// As [`RectangularPatternDef::follow`]: the axes stay unused.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub follow: Option<super::component_pattern::FollowPattern>,
    /// As [`RectangularPatternDef::released`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub released: Vec<super::component_pattern::ReleasedCopy>,
    /// Angle Step (mitcad#5440): the turn from copy k to copy k + 1 about
    /// the axis is the spacing angle plus k times this (radians, either
    /// sign), as [`PatternDirection::distance_step`]. None: 0.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub angle_step: Option<P>,
    /// As [`PatternDirection::size_step`], about the axis.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub size_step: Option<P>,
    /// As [`PatternDirection::param_steps`], about the axis.
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub param_steps: Vec<ParamStep<P>>,
    /// As [`RectangularPatternDef::overrides`]: each copy's `angles` about
    /// the axes and its own turn about its place.
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub overrides: Vec<CopyOverride<P>>,
    /// Edges of the patterned fillets and chamfers that single copies leave
    /// as they are (mitcad#3375, the `.f3d` import's: a copy whose edge the
    /// file kept). An edit that leaves the list out keeps it, an empty one
    /// takes it away.
    #[serde(default, skip_serializing_if = "none_unrounded")]
    pub unrounded_edges: Option<Vec<UnroundedEdges>>,
}

/// The edges one copy of a pattern of features leaves as they are, though
/// a fillet or chamfer among the features rounds their originals
/// (mitcad#3375).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnroundedEdges {
    /// The copy's element number (never 0, the original).
    pub element: u32,
    /// The edges as the fillet or chamfer names them, on the original.
    pub edges: Vec<EdgeName>,
}

/// Whether a pattern rounds every copy whole (None, or the empty list of an
/// edit that takes the edges away).
fn none_unrounded(edges: &Option<Vec<UnroundedEdges>>) -> bool {
    edges.as_ref().is_none_or(Vec::is_empty)
}

/// Checks a circular pattern's [`CircularPatternDef::unrounded_edges`].
fn check_unrounded(
    ctx: &CheckContext<'_>,
    objects: &PatternObjects,
    compute: ComputeOption,
    unrounded: &[UnroundedEdges],
) -> Result<(), String> {
    if unrounded.is_empty() {
        return Ok(());
    }
    if !matches!(objects, PatternObjects::Features { .. }) {
        return Err("edges left unrounded apply to a pattern of features only".to_owned());
    }
    // (Optimized copies the original's faces, rounded as they are.)
    if compute == ComputeOption::Optimized {
        return Err("edges left unrounded need the Adjust or Identical compute option".to_owned());
    }
    for (i, copy) in unrounded.iter().enumerate() {
        if copy.element == 0 {
            return Err("element 0 is the original: its fillet names its edges".to_owned());
        }
        if unrounded[..i].iter().any(|c| c.element == copy.element) {
            return Err(format!("element {} is listed more than once", copy.element));
        }
        ctx.edges(&copy.edges)?;
    }
    Ok(())
}

/// The second axis of a circular pattern (mitcad#1588): its own quantity,
/// total angle and symmetric, as the first axis has them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CircularAxis<P = ParamId> {
    pub axis: GeomRef,
    /// Elements about the axis, the original included.
    pub quantity: P,
    /// The total angle (radians), as [`CircularPatternDef::angle`].
    pub angle: P,
    #[serde(default, skip_serializing_if = "is_false")]
    pub symmetric: bool,
    /// As [`CircularPatternDef::axis_occurrence`] (mitcad#3111).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<super::OccurrencePath>,
    /// As [`CircularPatternDef::angle_step`] (mitcad#5440).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub angle_step: Option<P>,
    /// As [`CircularPatternDef::size_step`].
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub size_step: Option<P>,
    /// As [`CircularPatternDef::param_steps`].
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub param_steps: Vec<ParamStep<P>>,
}

/// Maps a circular pattern's second axis with its prefix
/// (`axis2.quantity`, `axis2.angle`).
fn map_axis2<P, Q, E>(
    axis2: &Option<CircularAxis<P>>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Option<CircularAxis<Q>>, E> {
    match axis2 {
        Some(second) => Ok(Some(CircularAxis {
            axis: second.axis.clone(),
            quantity: f("axis2.quantity", &second.quantity)?,
            angle: f("axis2.angle", &second.angle)?,
            symmetric: second.symmetric,
            occurrence: second.occurrence.clone(),
            angle_step: second
                .angle_step
                .as_ref()
                .map(|p| f("axis2.angle_step", p))
                .transpose()?,
            size_step: second
                .size_step
                .as_ref()
                .map(|p| f("axis2.size_step", p))
                .transpose()?,
            param_steps: map_param_steps("axis2", &second.param_steps, f)?,
        })),
        None => Ok(None),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PathPatternDef<P = ParamId> {
    pub objects: PatternObjects,
    /// A sketch line, arc or circle, lines and arcs of a sketch joined end
    /// to end, an Intersection Curve, curves of a 3D sketch (mitcad#1550),
    /// edges of a body joined end to end (mitcad#2105), or a fixed line.
    pub path: PathRef,
    pub quantity: P,
    /// Along the path (arc length); negative goes backwards.
    pub distance: P,
    pub distance_type: SpacingType,
    /// Where the original sits on the path, 0 at its start and 1 at its end.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub start: f64,
    /// Where the original sits on the path given by a point instead of
    /// `start` (mitcad#673): the path's point nearest to it (mm). The `.f3d`
    /// import's patterns keep their objects' centre.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub start_point: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip: bool,
    /// Turns the copies with the path's direction (`isOrientationAlongPath`
    /// in .f3d designs); they keep the original's orientation by default.
    #[serde(default, skip_serializing_if = "is_false")]
    pub along_path: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub symmetric: bool,
    #[serde(default, skip_serializing_if = "is_adjust")]
    pub compute: ComputeOption,
    /// Copies of features act only on the bodies each feature changed
    /// where the feature has no participants of its own (the `.f3d`
    /// import's patterns, mitcad#74); by default on the feature's
    /// participants, every body without them.
    #[serde(default, skip_serializing_if = "is_false")]
    pub original_bodies: bool,
    /// Scales the copies, as [`RectangularPatternDef::scale`].
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub scale: Option<P>,
    /// As [`RectangularPatternDef::scale_groups`].
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub scale_groups: Option<P>,
    /// As [`RectangularPatternDef::combine`]; for features too (mitcad#673):
    /// the bodies the copies make (copies of a feature that made a new
    /// body) join the body of the features, where they touch it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub combine: bool,
    /// As [`RectangularPatternDef::combine_any`]; bodies and patterns of
    /// bodies only.
    #[serde(default, skip_serializing_if = "is_false")]
    pub combine_any: bool,
    /// As [`RectangularPatternDef::scale_copies`].
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub scale_copies: Option<P>,
    /// As [`RectangularPatternDef::scales`].
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub scales: Vec<ScaleRule<P>>,
    /// As [`RectangularPatternDef::scale_center`].
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub scale_center: Option<GeomRef>,
    /// As [`RectangularPatternDef::scale_about`].
    #[serde(default, skip_serializing_if = "is_center_of_mass")]
    pub scale_about: ScaleAbout,
    /// As [`RectangularPatternDef::skipped_copies`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped_copies: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suppressed_elements: Vec<u32>,
    /// A path of a body's edges (mitcad#2105) also takes the edges joined
    /// to each listed one through smooth (tangent) joints, as a fillet's
    /// tangent chain does: one edge of a rounded outline brings the whole
    /// outline. On by default; other paths ignore it.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub tangent_chain: bool,
    /// Of each pattern or mirror of features among `objects`, the elements
    /// whose copies it repeats, by their numbers (0 the inner pattern's
    /// original; mitcad#2710): a path pattern of one element of an earlier
    /// pattern, as the `.f3d` import's patterns that copy the features of
    /// the inner pattern's element at the path's start. Every element when
    /// empty (the default); other objects are repeated as they are.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inner_elements: Vec<u32>,
    /// As [`RectangularPatternDef::cell_names`] (mitcad#2815): the copies
    /// named by their steps along the path. The copies after the original
    /// keep `inst<step>`, whose number is their step; those before it (a
    /// symmetric pattern's, whose element numbers a change of the quantity
    /// moves) are `copyn<steps>.0`. An edit that leaves it out keeps it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub cell_names: bool,
    /// A pattern of components' path picked on another occurrence
    /// (mitcad#3111), as [`PatternDirection::occurrence`]: lines and arcs
    /// of a sketch of that component.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub path_occurrence: Option<super::OccurrencePath>,
    /// As [`RectangularPatternDef::context`].
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub context: Option<super::OccurrencePath>,
    /// As [`RectangularPatternDef::follow`]: the path stays unused.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub follow: Option<super::component_pattern::FollowPattern>,
    /// As [`RectangularPatternDef::released`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub released: Vec<super::component_pattern::ReleasedCopy>,
    /// As [`PatternDirection::distance_step`], along the path (mitcad#5440).
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub distance_step: Option<P>,
    /// As [`PatternDirection::size_step`], along the path.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub size_step: Option<P>,
    /// As [`PatternDirection::param_steps`], along the path.
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub param_steps: Vec<ParamStep<P>>,
}

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

/// Serde default of optional values, without the `Default` bound that
/// `#[serde(default)]` puts on the value type.
pub(crate) fn none<T>() -> Option<T> {
    None
}

pub(super) fn map_scale<P, Q, E>(
    scale: &Option<P>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Option<Q>, E> {
    scale.as_ref().map(|p| f("scale", p)).transpose()
}

pub(super) fn map_scale_groups<P, Q, E>(
    groups: &Option<P>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Option<Q>, E> {
    groups.as_ref().map(|p| f("scale_groups", p)).transpose()
}

/// One more scale of a pattern's copies (`scales`, mitcad#542): its
/// factor, runs and the copies they are counted over, as a pattern's
/// `scale`, `scale_groups` and `scale_copies`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScaleRule<P = ParamId> {
    pub scale: P,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub groups: Option<P>,
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub copies: Option<P>,
}

pub(super) fn map_scale_copies<P, Q, E>(
    copies: &Option<P>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Option<Q>, E> {
    copies.as_ref().map(|p| f("scale_copies", p)).transpose()
}

pub(super) fn map_scales<P, Q, E>(
    scales: &[ScaleRule<P>],
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Vec<ScaleRule<Q>>, E> {
    let mut out = Vec::with_capacity(scales.len());
    for (i, rule) in scales.iter().enumerate() {
        out.push(ScaleRule {
            scale: f(&format!("scales[{i}].scale"), &rule.scale)?,
            groups: rule
                .groups
                .as_ref()
                .map(|p| f(&format!("scales[{i}].groups"), p))
                .transpose()?,
            copies: rule
                .copies
                .as_ref()
                .map(|p| f(&format!("scales[{i}].copies"), p))
                .transpose()?,
        });
    }
    Ok(out)
}

/// A pattern's or mirror's scale options together ([`Scaling`]).
#[derive(Clone, Copy)]
pub(super) struct ScaleSpec<'a> {
    pub scale: Option<ParamId>,
    pub groups: Option<ParamId>,
    pub copies: Option<ParamId>,
    pub more: &'a [ScaleRule],
    pub center: Option<&'a GeomRef>,
    /// What copies of features are scaled about without a `center`
    /// (mitcad#5630).
    pub about: ScaleAbout,
}

impl ScaleSpec<'_> {
    /// Whether it scales at all.
    fn scales(&self) -> bool {
        self.scale.is_some() || !self.more.is_empty()
    }
}

fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

impl<P> PatternDirection<P> {
    // Written by hand: the slots take the direction (`direction1.quantity`).
    fn map_params<Q, E>(
        &self,
        prefix: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<PatternDirection<Q>, E> {
        Ok(PatternDirection {
            axis: self.axis.clone(),
            quantity: f(&format!("{prefix}.quantity"), &self.quantity)?,
            distance: self
                .distance
                .as_ref()
                .map(|p| f(&format!("{prefix}.distance"), p))
                .transpose()?,
            symmetric: self.symmetric,
            from: self.from.clone(),
            to: self.to.clone(),
            offset: self
                .offset
                .as_ref()
                .map(|p| f(&format!("{prefix}.offset"), p))
                .transpose()?,
            occurrence: self.occurrence.clone(),
            from_occurrence: self.from_occurrence.clone(),
            to_occurrence: self.to_occurrence.clone(),
            distance_step: self
                .distance_step
                .as_ref()
                .map(|p| f(&format!("{prefix}.distance_step"), p))
                .transpose()?,
            size_step: self
                .size_step
                .as_ref()
                .map(|p| f(&format!("{prefix}.size_step"), p))
                .transpose()?,
            param_steps: map_param_steps(prefix, &self.param_steps, f)?,
        })
    }

    /// Whether the direction has what its distance type needs
    /// (mitcad#3316): a distance for a spacing or an extent; the object to
    /// measure from and the one to pattern to, and no distance, for a
    /// pattern to an object.
    fn check_distance_type(&self, number: usize, distance_type: SpacingType) -> Result<(), String> {
        // A Distance Step changes the spacing (mitcad#5440): an extent or a
        // measured distance would no longer be what it says.
        if self.distance_step.is_some() && distance_type != SpacingType::Spacing {
            return Err(format!(
                "direction {number} has a distance step, which needs Distance Type Spacing"
            ));
        }
        if distance_type == SpacingType::ToObject {
            if self.from.is_none() {
                return Err(format!(
                    "direction {number} has no face, edge or point to measure from"
                ));
            }
            if self.to.is_none() {
                return Err(format!("direction {number} has no object to pattern to"));
            }
            if self.distance.is_some() {
                return Err(format!(
                    "direction {number} patterns to an object and has no distance of its own"
                ));
            }
            return Ok(());
        }
        if self.distance.is_none() {
            return Err(format!("direction {number} has no distance"));
        }
        if self.from.is_some()
            || self.to.is_some()
            || self.offset.is_some()
            || self.from_occurrence.is_some()
            || self.to_occurrence.is_some()
        {
            return Err(format!(
                "direction {number} has an object to measure from, to or an offset, \
                 which only a pattern to an object uses"
            ));
        }
        Ok(())
    }
}

impl<P> RectangularPatternDef<P> {
    pub const TYPE: &'static str = "rectangular_pattern";
    pub const BASE_NAME: &'static str = "RectangularPattern";

    // Written by hand: the directions map with their prefixes.
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<RectangularPatternDef<Q>, E> {
        Ok(RectangularPatternDef {
            objects: self.objects.clone(),
            direction1: self.direction1.map_params("direction1", f)?,
            direction2: match &self.direction2 {
                Some(direction) => Some(direction.map_params("direction2", f)?),
                None => None,
            },
            direction3: match &self.direction3 {
                Some(direction) => Some(direction.map_params("direction3", f)?),
                None => None,
            },
            distance_type: self.distance_type,
            compute: self.compute,
            original_bodies: self.original_bodies,
            scale: map_scale(&self.scale, f)?,
            scale_groups: map_scale_groups(&self.scale_groups, f)?,
            combine: self.combine,
            combine_any: self.combine_any,
            scale_copies: map_scale_copies(&self.scale_copies, f)?,
            scales: map_scales(&self.scales, f)?,
            scale_center: self.scale_center.clone(),
            scale_about: self.scale_about,
            skipped_copies: self.skipped_copies.clone(),
            suppressed_elements: self.suppressed_elements.clone(),
            cell_names: self.cell_names,
            inner_elements: self.inner_elements.clone(),
            layout: self.layout,
            context: self.context.clone(),
            follow: self.follow.clone(),
            released: self.released.clone(),
            boundary: self.boundary.clone(),
            overrides: map_overrides(&self.overrides, f)?,
            size_step_mode: self.size_step_mode,
        })
    }

    /// Of a pattern of components, the references of its directions picked
    /// on an occurrence (the axes, mitcad#3111, and the objects measured
    /// from and patterned to, mitcad#6559), each with that occurrence's
    /// path.
    pub(crate) fn placed_references_mut(
        &mut self,
    ) -> Vec<(&mut GeomRef, &mut super::OccurrencePath)> {
        let mut picks = Vec::new();
        for direction in std::iter::once(&mut self.direction1)
            .chain(self.direction2.iter_mut())
            .chain(self.direction3.iter_mut())
        {
            let placed = [
                (
                    Some(&mut direction.axis),
                    direction.occurrence.as_deref_mut(),
                ),
                (
                    direction.from.as_mut(),
                    direction.from_occurrence.as_deref_mut(),
                ),
                (
                    direction.to.as_mut(),
                    direction.to_occurrence.as_deref_mut(),
                ),
            ];
            for (reference, path) in placed {
                if let (Some(reference), Some(path)) = (reference, path) {
                    picks.push((reference, path));
                }
            }
        }
        picks
    }

    /// Scaling across the pattern only (mitcad#5710) needs a second
    /// direction, whose plane with the first it scales in.
    fn check_size_step_mode(&self) -> Result<(), String> {
        if self.size_step_mode == SizeStepMode::InPlane && self.direction2.is_none() {
            return Err(IN_PLANE_NEEDS_TWO.to_owned());
        }
        Ok(())
    }

    /// A two-sided pattern's two runs (mitcad#3209): a second direction, no
    /// third, and neither symmetric.
    fn check_layout(&self) -> Result<(), String> {
        if self.layout != RectangularLayout::TwoSided {
            return Ok(());
        }
        let Some(second) = &self.direction2 else {
            return Err("a two-sided pattern needs a second direction".to_owned());
        };
        if self.direction3.is_some() {
            return Err("a two-sided pattern has no third direction".to_owned());
        }
        if self.direction1.symmetric || second.symmetric {
            return Err("the directions of a two-sided pattern cannot be symmetric".to_owned());
        }
        Ok(())
    }

    /// Each direction has what the distance type needs (mitcad#3316).
    fn check_distance_types(&self) -> Result<(), String> {
        for (i, direction) in [
            Some(&self.direction1),
            self.direction2.as_ref(),
            self.direction3.as_ref(),
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(direction) = direction {
                direction.check_distance_type(i + 1, self.distance_type)?;
            }
        }
        Ok(())
    }
}

impl<P> CircularPatternDef<P> {
    pub const TYPE: &'static str = "circular_pattern";
    pub const BASE_NAME: &'static str = "CircularPattern";

    map_params! {
        CircularPatternDef {
            objects: clone,
            axis: clone,
            quantity: param,
            angle: param,
            symmetric: copy,
            axis2: with(map_axis2),
            compute: copy,
            original_bodies: copy,
            scale: with(map_scale),
            scale_groups: with(map_scale_groups),
            combine: copy,
            combine_any: copy,
            scale_copies: with(map_scale_copies),
            scales: with(map_scales),
            scale_center: clone,
            scale_about: copy,
            skipped_copies: clone,
            suppressed_elements: clone,
            cell_names: copy,
            axis_occurrence: clone,
            context: clone,
            follow: clone,
            released: clone,
            angle_step: option,
            size_step: option,
            param_steps: with(map_own_param_steps),
            overrides: with(map_overrides),
            unrounded_edges: clone,
        }
    }

    /// The edges its copies leave as they are (mitcad#3375).
    pub fn unrounded(&self) -> &[UnroundedEdges] {
        self.unrounded_edges.as_deref().unwrap_or_default()
    }

    /// Gives a pattern edited by a command without `unrounded_edges` those
    /// of the pattern it replaces (`before`; mitcad#3375: the panel does
    /// not show them); an empty list takes them away.
    pub(crate) fn settle_unrounded_edges<Q>(&mut self, before: &CircularPatternDef<Q>) {
        if self.unrounded_edges.is_none() {
            self.unrounded_edges.clone_from(&before.unrounded_edges);
        }
        if self.unrounded().is_empty() {
            self.unrounded_edges = None;
        }
    }
}

impl<P> PathPatternDef<P> {
    pub const TYPE: &'static str = "path_pattern";
    pub const BASE_NAME: &'static str = "PathPattern";

    map_params! {
        PathPatternDef {
            objects: clone,
            path: clone,
            quantity: param,
            distance: param,
            distance_type: copy,
            start: copy,
            start_point: copy,
            flip: copy,
            along_path: copy,
            symmetric: copy,
            compute: copy,
            original_bodies: copy,
            scale: with(map_scale),
            scale_groups: with(map_scale_groups),
            combine: copy,
            combine_any: copy,
            scale_copies: with(map_scale_copies),
            scales: with(map_scales),
            scale_center: clone,
            scale_about: copy,
            skipped_copies: clone,
            suppressed_elements: clone,
            tangent_chain: copy,
            inner_elements: clone,
            cell_names: copy,
            path_occurrence: clone,
            context: clone,
            follow: clone,
            released: clone,
            distance_step: option,
            size_step: option,
            param_steps: with(map_own_param_steps),
        }
    }
}

// Checks shared with mirrors.

impl PatternObjects {
    pub(crate) fn add_references(&self, references: &mut References) {
        match self {
            Self::Bodies { bodies } => {
                for body in bodies {
                    references.body(*body);
                }
            }
            Self::Features { features } => references.features.extend(features),
            Self::Components { .. } => {}
            Self::Faces { body, faces } => {
                references.body(*body);
                for face in faces {
                    references.features.extend(face.features());
                }
            }
        }
    }

    pub(crate) fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        fn unique<T: PartialEq + std::fmt::Display>(items: &[T], what: &str) -> Result<(), String> {
            if items.is_empty() {
                return Err(format!("no {what}s selected"));
            }
            for (i, item) in items.iter().enumerate() {
                if items[..i].contains(item) {
                    return Err(format!("{what} {item} is listed more than once"));
                }
            }
            Ok(())
        }
        match self {
            Self::Components { .. } => Err("components require Pattern at Points".to_owned()),
            Self::Bodies { bodies } => {
                unique(bodies, "body")?;
                bodies.iter().try_for_each(|body| ctx.body(*body))
            }
            Self::Features { features } => {
                unique(features, "feature")?;
                for uid in features {
                    let entry = ctx.feature(*uid)?;
                    // A pattern or mirror of features repeats its originals.
                    match repeated(&entry.def) {
                        // A pattern of bodies stands for its bodies at its
                        // elements (mitcad#547).
                        Some((Self::Features { .. } | Self::Bodies { .. }, _)) => continue,
                        Some(_) => {
                            return Err(format!(
                                "{} ({}) cannot be patterned or mirrored: it repeats faces, not \
                                 features or bodies",
                                entry.name, entry.uid
                            ));
                        }
                        None => {}
                    }
                    if replay_tool_definition(entry)?.is_none()
                        && !is_dressup(&entry.def)
                        && !changes_sheet(&entry.def)
                        && !makes_sheets(&entry.def)
                        && !makes_surfaces(&entry.def)
                    {
                        return Err(not_repeatable(entry));
                    }
                }
                Ok(())
            }
            Self::Faces { body, faces } => {
                unique(faces, "face")?;
                ctx.body(*body)?;
                for face in faces {
                    for feature in face.features() {
                        ctx.feature(feature).map_err(|e| format!("{face}: {e}"))?;
                    }
                }
                Ok(())
            }
        }
    }

    /// Copies of components are occurrences, not bodies (mitcad#3111).
    pub(crate) fn creates_bodies(&self) -> bool {
        !matches!(self, Self::Components { .. })
    }
}

/// Why a feature picked as Features cannot be repeated (mitcad#4557), in
/// terms of the feature, and where its copies can be had through Bodies
/// instead: a Patch sewn onto the body it fills, and other features that
/// make bodies without a tool to repeat, point there; a feature that makes
/// no body keeps the words it had.
fn not_repeatable(entry: &FeatureEntry) -> String {
    let name = &entry.name;
    match &entry.def {
        FeatureDef::Patch(patch) if patch.boundary.as_ref().is_some_and(|b| b.stitch) => format!(
            "{name} sews its patch onto the body it fills, which a copy of the feature cannot \
             repeat: to copy that body with its patch, choose Bodies as the type and select the \
             body"
        ),
        // Its arm joins one body and its window cuts another (mitcad#6982).
        FeatureDef::SnapFit(_) => format!(
            "{name} cannot be patterned or mirrored as a feature: it also cuts the window in its \
             mating body; add a snap fit at each place instead"
        ),
        def if def.info().creates_bodies() => format!(
            "{name} cannot be patterned or mirrored as a feature: a {} has no tool body to \
             repeat; to copy what it made, choose Bodies as the type and select its bodies",
            def.type_name()
        ),
        def => format!(
            "{} ({}) cannot be patterned or mirrored: a {} has no tool body",
            name,
            entry.uid,
            def.type_name()
        ),
    }
}

/// Scoped cuts need document-aware target resolution, which the ordinary
/// FeatureInfo::tool_use contract deliberately cannot provide (mitcad#569):
/// a scoped cut has a tool here, and [`replay_tool`] tells at the replay
/// point whether its copies may repeat it, in words that name the other
/// component (mitcad#2126).
fn replay_tool_definition(entry: &FeatureEntry) -> Result<Option<ToolUse>, String> {
    if entry.def.active_cut_scope().is_some() {
        return Ok(Some(ToolUse {
            operation: Operation::Cut,
            participants: Vec::new(),
        }));
    }
    Ok(entry.def.info().tool_use())
}

pub(super) fn replay_tool<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    uid: FeatureUid,
    set: Option<&BodySet<K::Shape>>,
) -> Result<Option<ToolUse>, String> {
    let entry = ctx.feature_entry(uid)?;
    // What the scoped cut changed as it was evaluated: its Affected
    // components (mitcad#2126).
    let mut report = None;
    if entry.def.active_cut_scope().is_some() {
        // Read the source before classification can fail. An edit of its
        // selection must invalidate a failed replay even when the local
        // body's geometry is unchanged by that edit.
        let output = ctx
            .env
            .history
            .iter()
            .find(|result| result.uid == uid)
            .and_then(|result| result.output.as_ref());
        report = output
            .filter(|output| output.result.is_ok())
            .and_then(|output| output.cut_targets.clone());
        ctx.reads
            .push(Read::Output(uid, output.map(|output| output.version)));
    }
    let mut tool = replay_tool_definition(&entry)?;
    if let Some(scope) = entry.def.active_cut_scope()
        && let Some(tool) = &mut tool
    {
        tool.participants = scope.local_replay_bodies(ctx, uid, report.as_ref())?;
        if let Some(set) = set {
            // Each copy may split a selected body. Its new pieces remain
            // targets of the component selection for subsequent copies.
            tool.participants = set
                .uids()
                .into_iter()
                .filter(|body| {
                    !set.get(*body).is_some_and(|shape| ctx.is_mesh(shape))
                        && !scope.excluded_bodies().iter().any(|excluded| {
                            excluded.body == *body
                                && excluded.component == scope.context.component
                                && excluded.occurrence == scope.context.occurrence
                        })
                })
                .collect();
            if tool.participants.is_empty() {
                return Err(ReplayRefusal::NoOwnBodies.text(ctx, uid));
            }
        }
    }
    Ok(tool)
}

/// Whether feature `uid` is a cut with a target scope.
pub(super) fn is_scoped_cut<K: Kernel>(ctx: &EvalContext<'_, K>, uid: FeatureUid) -> bool {
    ctx.feature_entry(uid)
        .is_ok_and(|entry| entry.def.active_cut_scope().is_some())
}

/// A scoped cut's copies that would also cut a body of another component
/// refuse the mirror or the pattern (mitcad#2126): the copies cut only the
/// bodies of the cut's own component, and a copy is never left uncut in
/// another component silently (mitcad#569). `copies` are all of the
/// place's copies, before those that reach no own body are left out.
/// Nothing for other features.
fn refuse_foreign_copies<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    uid: FeatureUid,
    copies: &[K::Shape],
) -> Result<(), String> {
    let entry = ctx.feature_entry(uid)?;
    let Some(scope) = entry.def.active_cut_scope() else {
        return Ok(());
    };
    match scope.copy_reach(ctx, copies)? {
        Some(target) => Err(ReplayRefusal::CopyCuts(target).text(ctx, uid)),
        None => Ok(()),
    }
}

pub(super) fn check_suppressed(suppressed: &[u32]) -> Result<(), String> {
    for (i, element) in suppressed.iter().enumerate() {
        if *element == 0 {
            return Err("element 0 is the original and cannot be suppressed".to_owned());
        }
        if suppressed[..i].contains(element) {
            return Err(format!("element {element} is listed more than once"));
        }
    }
    Ok(())
}

/// A path pattern's `inner_elements` (mitcad#2710): each number once, and
/// a pattern or mirror of features or bodies among the objects to choose
/// them from.
fn check_inner_elements(
    ctx: &CheckContext<'_>,
    objects: &PatternObjects,
    inner: &[u32],
) -> Result<(), String> {
    if inner.is_empty() {
        return Ok(());
    }
    for (i, element) in inner.iter().enumerate() {
        if inner[..i].contains(element) {
            return Err(format!("inner element {element} is listed more than once"));
        }
    }
    let repeats = match objects {
        PatternObjects::Features { features } => features.iter().any(|uid| {
            ctx.feature(*uid)
                .is_ok_and(|entry| repeated(&entry.def).is_some())
        }),
        _ => false,
    };
    if repeats {
        Ok(())
    } else {
        Err("inner elements need a pattern or mirror among the features it copies".to_owned())
    }
}

/// The element of the pattern or mirror `uid` (one of a pattern's objects)
/// that put a place's original where it is: the outermost step's, 0 where
/// that pattern did not move it (mitcad#2710).
fn element_of(place: &Placed, uid: FeatureUid) -> u32 {
    place
        .steps
        .last()
        .filter(|(_, instance)| instance.feature == uid)
        .map_or(0, |(_, instance)| instance.index)
}

/// The number of elements a quantity parameter gives.
pub(super) fn quantity(what: &str, value: f64) -> Result<u32, String> {
    let rounded = value.round();
    if !value.is_finite() || (value - rounded).abs() > 1e-9 || rounded < 1.0 {
        return Err(mitcad_model_base::internal::parameters::count_error(
            format!("{what} must be a whole number of at least 1, got {value}"),
            value,
        ));
    }
    if rounded > f64::from(MAX_ELEMENTS) {
        return Err(format!(
            "{what} must be at most {MAX_ELEMENTS}, got {value}"
        ));
    }
    Ok(rounded as u32)
}

/// Elements of one pattern at most.
const MAX_ELEMENTS: u32 = 10_000;

/// Positions along a direction: 0, 1, …, q − 1; when symmetric the `q`
/// elements spread over both sides of the original, ⌊q / 2⌋ before it and
/// the rest after it (0, 1, …, q − 1 − ⌊q / 2⌋, then −1, …, −⌊q / 2⌋), as
/// the `.f3d` designs do (the one-option variants of a rectangular and a
/// circular pattern, mitcad#186).
pub(super) fn positions(quantity: u32, symmetric: bool) -> Vec<f64> {
    if symmetric && quantity > 1 {
        let before = quantity / 2;
        let after = quantity - 1 - before;
        (0..=after)
            .map(f64::from)
            .chain((1..=before).map(|i| -f64::from(i)))
            .collect()
    } else {
        (0..quantity).map(f64::from).collect()
    }
}

/// Whether a direction's copies are placed by their parameter steps alone
/// where its spacing (a circular pattern's angle) is 0 (mitcad#5891): a
/// pattern of features whose direction steps a parameter by more or less
/// than 0 and has no Distance Step (Angle Step). Each copy is then where
/// its stepped values build it: a slot whose distance from the plate's
/// edge is stepped, its other end held on a curve of the sketch, lies at
/// each stepped distance once, not at it plus a spacing. A spacing other
/// than 0 still adds to it.
pub(super) fn placed_by_steps<P>(
    objects: &PatternObjects,
    distance_step: f64,
    params: &[(P, f64)],
) -> bool {
    matches!(objects, PatternObjects::Features { .. })
        && distance_step == 0.0
        && params.iter().any(|(_, by)| by.is_finite() && *by != 0.0)
}

/// The step between elements.
fn step(distance_type: SpacingType, distance: f64, quantity: u32) -> f64 {
    match distance_type {
        SpacingType::Spacing => distance,
        SpacingType::Extent | SpacingType::ToObject if quantity > 1 => {
            distance / f64::from(quantity - 1)
        }
        SpacingType::Extent | SpacingType::ToObject => 0.0,
    }
}

/// How far a plane measured to may lean from right angles to a pattern's
/// direction (mitcad#3316): the cosine of the angle between its normal and
/// the direction must be at least 1 − this.
const TO_OBJECT_ANGLE: f64 = 1e-6;

/// The step of a pattern to an object along one direction (mitcad#3316):
/// `measured` is the distance along the direction from the object measured
/// from to the object patterned to (negative: against the direction). The
/// last copy lands `offset` before the object (past it when negative), the
/// copies evenly between; symmetric, the copies before the original reach
/// as far the other way ([`positions`]: ⌊q / 2⌋ of them).
fn to_object_step(
    measured: f64,
    offset: f64,
    quantity: u32,
    symmetric: bool,
) -> Result<f64, String> {
    if quantity < 2 {
        return Ok(0.0);
    }
    if !measured.is_finite() || !offset.is_finite() {
        return Err("the distance to the object to pattern to is not finite".to_owned());
    }
    let length = measured.abs() - offset;
    if measured.abs() <= 1e-9 {
        return Err(
            "the object to measure from already lies level with the object to pattern to"
                .to_owned(),
        );
    }
    if length <= 1e-9 {
        return Err(
            "the offset is as long as the distance to the object to pattern to, or longer"
                .to_owned(),
        );
    }
    let steps = if symmetric {
        quantity / 2
    } else {
        quantity - 1
    };
    Ok(measured.signum() * length / f64::from(steps))
}

/// Where `reference` lies along the unit direction `along` (mitcad#3316):
/// a plane's or a planar face's distance from the origin along it (the
/// plane at right angles to it), a point's projection on it, a joint
/// origin's origin as a mount frame's (mitcad#6942). One picked on
/// an `occurrence` (a pattern of components, mitcad#6559) lies where that
/// occurrence places it, seen from the pattern's component through
/// `context`.
fn position_along<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    reference: &GeomRef,
    occurrence: Option<&super::OccurrencePath>,
    context: Option<&super::OccurrencePath>,
    along: [f64; 3],
) -> Result<f64, String> {
    let plane = match reference {
        GeomRef::Face { .. } | GeomRef::FixedPlane { .. } => true,
        GeomRef::Origin(origin) => origin.kind() == crate::datum::DatumKind::Plane,
        GeomRef::Datum(uid) => {
            matches!(ctx.datum(*uid)?, crate::datum::Datum::Plane(_)) && !ctx.is_joint_origin(*uid)
        }
        _ => false,
    };
    if !plane {
        let point = super::component_pattern::point_at(ctx, reference, occurrence, context)?;
        return Ok(dot(point, along));
    }
    let plane = super::component_pattern::plane_at(ctx, reference, occurrence, context)?;
    if dot(plane.normal(), along).abs() < 1.0 - TO_OBJECT_ANGLE {
        return Err(reference.error(|what| {
            format!("{what} is not at right angles to the direction of the pattern")
        }));
    }
    Ok(dot(plane.origin, along))
}

/// [`position_along`] of a direction's object to measure from or to
/// pattern to, a failure saying which (mitcad#3316), the object's place
/// painted with the places the failure names. `occurrence` and `context`
/// as [`position_along`] takes them.
fn direction_position<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    reference: &GeomRef,
    occurrence: Option<&super::OccurrencePath>,
    context: Option<&super::OccurrencePath>,
    along: [f64; 3],
    what: &str,
) -> Result<f64, String> {
    let gone = |e: String| {
        crate::notice::FeatureError::new(format!("{what} is no longer in the design"))
            .with_detail(format!("{what}: {e}"))
            .with_places(reference.place())
            .text()
    };
    // The occurrence it is picked on gone, or not placed at this point of
    // the timeline (a copy of a pattern that failed or is suppressed).
    let component = match occurrence {
        Some(path) => {
            super::point_pattern::placement(ctx, path).map_err(gone)?;
            Some(
                crate::joints::path_component(
                    ctx.env.assembly,
                    crate::ids::ComponentUid::ROOT,
                    &path.0,
                )
                .map_err(gone)?,
            )
        }
        None => None,
    };
    // The body of a face, an edge or a vertex no longer there (its feature
    // deleted or suppressed): said in words, its place painted.
    if let GeomRef::Face { body, .. } | GeomRef::Edge { body, .. } | GeomRef::Vertex { body, .. } =
        reference
    {
        let found = match component {
            Some(component) => ctx.body_in(component, *body),
            None => super::geom_ref::Resolver::shape(&mut *ctx, *body),
        };
        found.map_err(gone)?;
    }
    position_along(ctx, reference, occurrence, context, along).map_err(|e| {
        crate::notice::FeatureError::from_text(&e)
            .prefixed(&format!("{what}: "))
            .with_places(reference.place())
            .text()
    })
}

/// A copy: its element number (`inst<index>`) and transform, and its cell
/// where the pattern names the copies of a grid by their cells
/// ([`RectangularPatternDef::cell_names`], mitcad#2694).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Element {
    pub index: u32,
    pub transform: Transform,
    pub cell: Option<Cell>,
}

impl Element {
    /// The instance that names the copy `feature` makes at this element.
    pub(crate) fn instance(&self, feature: FeatureUid) -> Instance {
        Instance {
            feature,
            index: self.index,
            cell: self.cell,
        }
    }
}

/// The cells of a grid's copies by element number (mitcad#2694): None for
/// each where the pattern names its copies by their element numbers (no
/// `cell_names`, or no grid: a pattern of one direction on the original's
/// side), and for the copies of the first row on the original's side,
/// whose number is their step ([`Cell::of`]).
fn grid_cells<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    def: &FeatureDef,
) -> Result<Vec<Option<Cell>>, String> {
    match def {
        FeatureDef::RectangularPattern(rect) => rect.cells(ctx),
        FeatureDef::CircularPattern(circular) => circular.cells(ctx),
        FeatureDef::PathPattern(path) => path.cells(ctx),
        _ => Ok(Vec::new()),
    }
}

impl PathPatternDef {
    /// [`grid_cells`] of this pattern (mitcad#2815): each copy by its step
    /// along the path, so that only the copies before the original (of a
    /// symmetric pattern, whose element numbers a change of the quantity
    /// moves) get a cell, `copyn1.0` the first before it.
    fn cells<K: Kernel>(&self, ctx: &mut EvalContext<'_, K>) -> Result<Vec<Option<Cell>>, String> {
        if !self.cell_names {
            return Ok(Vec::new());
        }
        let q = quantity(&ctx.param_name(self.quantity), ctx.param(self.quantity)?)?;
        Ok(cells_of(&positions(q, self.symmetric), &[0.0], &[0.0]))
    }
}

impl RectangularPatternDef {
    /// [`grid_cells`] of this pattern.
    fn cells<K: Kernel>(&self, ctx: &mut EvalContext<'_, K>) -> Result<Vec<Option<Cell>>, String> {
        if !self.cell_names {
            return Ok(Vec::new());
        }
        let mut axes = Vec::with_capacity(3);
        for direction in [
            Some(&self.direction1),
            self.direction2.as_ref(),
            self.direction3.as_ref(),
        ] {
            axes.push(match direction {
                Some(direction) => {
                    let q = quantity(
                        &ctx.param_name(direction.quantity),
                        ctx.param(direction.quantity)?,
                    )?;
                    positions(q, direction.symmetric)
                }
                None => vec![0.0],
            });
        }
        if self.layout == RectangularLayout::TwoSided {
            // Direction 1's run keeps its element numbers (they are its
            // steps); direction 2's copies, whose numbers a change of
            // direction 1's quantity moves, are its cells (0, j).
            let mut cells = cells_of(&axes[0], &[0.0], &[0.0]);
            cells.extend(axes[1].iter().skip(1).map(|j| Cell::of([0, *j as i32, 0])));
            return Ok(cells);
        }
        Ok(cells_of(&axes[0], &axes[1], &axes[2]))
    }
}

impl CircularPatternDef {
    /// [`grid_cells`] of this pattern: the turns about the first axis,
    /// then about the second.
    fn cells<K: Kernel>(&self, ctx: &mut EvalContext<'_, K>) -> Result<Vec<Option<Cell>>, String> {
        if !self.cell_names {
            return Ok(Vec::new());
        }
        let mut turns = |quantity_param: ParamId, angle_param: ParamId, symmetric: bool| {
            let q = quantity(&ctx.param_name(quantity_param), ctx.param(quantity_param)?)?;
            let angle = ctx.param(angle_param)?;
            let full = (angle.abs() - std::f64::consts::TAU).abs() <= 1e-9;
            Ok::<_, String>(positions(q, symmetric && !full))
        };
        let first = turns(self.quantity, self.angle, self.symmetric)?;
        let second = match &self.axis2 {
            Some(second) => turns(second.quantity, second.angle, second.symmetric)?,
            None => vec![0.0],
        };
        Ok(cells_of(&first, &second, &[0.0]))
    }
}

/// The cells of the elements of a grid with these steps along its
/// directions, the first turning fastest.
fn cells_of(first: &[f64], second: &[f64], third: &[f64]) -> Vec<Option<Cell>> {
    let mut cells = Vec::with_capacity(first.len() * second.len() * third.len());
    for k in third {
        for j in second {
            for i in first {
                // (Whole steps: `positions` gives integers.)
                cells.push(Cell::of([*i as i32, *j as i32, *k as i32]));
            }
        }
    }
    cells
}

/// The elements with the cells of [`grid_cells`].
fn with_cells(mut elements: Vec<Element>, cells: &[Option<Cell>]) -> Vec<Element> {
    for element in &mut elements {
        element.cell = cells.get(element.index as usize).copied().flatten();
    }
    elements
}

/// What a pattern or a mirror repeats and the elements it leaves out; None
/// for other features. (The threads query reads which copies carry a
/// thread feature, mitcad#2537.)
pub fn repeated(def: &FeatureDef) -> Option<(&PatternObjects, &[u32])> {
    match def {
        FeatureDef::RectangularPattern(d) => Some((&d.objects, &d.suppressed_elements)),
        FeatureDef::CircularPattern(d) => Some((&d.objects, &d.suppressed_elements)),
        FeatureDef::PathPattern(d) => Some((&d.objects, &d.suppressed_elements)),
        FeatureDef::PatternAtPoints(d) => Some((&d.objects, &[])),
        FeatureDef::Mirror(d) => Some((&d.objects, &[])),
        FeatureDef::ScalePattern(d) => Some((&d.objects, &d.suppressed_elements)),
        _ => None,
    }
}

macro_rules! scale_options {
    ($($def:ident),*) => {$(
        impl $def {
            /// Its scale options together.
            pub(super) fn scale_spec(&self) -> ScaleSpec<'_> {
                ScaleSpec {
                    scale: self.scale,
                    groups: self.scale_groups,
                    copies: self.scale_copies,
                    more: &self.scales,
                    center: self.scale_center.as_ref(),
                    about: self.scale_about,
                }
            }
        }
    )*};
}

scale_options!(RectangularPatternDef, CircularPatternDef, PathPatternDef);

/// A pattern's or mirror's scale options; None when it does not scale.
fn scale_params(def: &FeatureDef) -> Option<ScaleSpec<'_>> {
    let spec = match def {
        FeatureDef::RectangularPattern(d) => d.scale_spec(),
        FeatureDef::CircularPattern(d) => d.scale_spec(),
        FeatureDef::PathPattern(d) => d.scale_spec(),
        FeatureDef::Mirror(d) => d.scale_spec(),
        FeatureDef::ScalePattern(d) => d.scale_spec(),
        _ => return None,
    };
    spec.scales().then_some(spec)
}

/// A sheet feature that changes the material of an existing sheet body
/// (mitcad#242): a pattern or mirror repeats the material it added and
/// removed ([`repeat_sheet_change`]), and the sheet-domain adapter takes
/// the result back into the sheet's domains.
pub(crate) fn changes_sheet(def: &FeatureDef) -> bool {
    match def {
        FeatureDef::SheetFace(d) => d.body.is_some(),
        FeatureDef::SheetFlange(_)
        | FeatureDef::SheetCut(_)
        | FeatureDef::SheetCornerRound(_)
        | FeatureDef::SheetCornerChamfer(_)
        | FeatureDef::SheetCornerRelief(_)
        | FeatureDef::SheetPerforate(_)
        | FeatureDef::SheetExtend(_)
        | FeatureDef::SheetCornerSeam(_)
        | FeatureDef::SheetRip(_) => true,
        _ => false,
    }
}

/// A face that makes new sheet bodies, whose copies are new sheet bodies
/// ([`crate::sheet::replay::copy_faces`], mitcad#280).
pub(crate) fn makes_sheets(def: &FeatureDef) -> bool {
    matches!(def, FeatureDef::SheetFace(d) if d.body.is_none())
}

/// A feature whose results are surface bodies of its own, with no tool
/// for its copies to repeat (mitcad#4557): a Patch that sews nothing onto
/// a body (one body per sketch region, and one for its loop) and a
/// Boundary Surface. A pattern's or a mirror's copy of it is a copy of
/// each body it made ([`repeat_surface_bodies`]). A Patch sewn onto the
/// body it fills changes that body and is not one of these.
pub(crate) fn makes_surfaces(def: &FeatureDef) -> bool {
    match def {
        FeatureDef::Patch(patch) => patch.boundary.as_ref().is_none_or(|b| !b.stitch),
        FeatureDef::BoundarySurface(_) => true,
        _ => false,
    }
}

/// The straight cosmetic Thread features among those at `places` that go on
/// faces by their places: at one of a thread's places no feature is that
/// made the thread's face there (a pattern of the thread alone, mitcad#6742,
/// among other features too, mitcad#6745). Such a thread changes nothing of
/// a face, or only its ends, so copied faces do not tell of it.
fn threads_put_by_place<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    places: &[Placed],
) -> Result<BTreeSet<FeatureUid>, String> {
    // The name of a face's copy at a place.
    let named = |place: &Placed, face: &FaceName| {
        place
            .steps
            .iter()
            .fold(face.clone(), |name, (_, instance)| instance.face(name))
    };
    let mut put = BTreeSet::new();
    for place in places {
        let entry = ctx.feature_entry(place.feature)?;
        let FeatureDef::Thread(thread) = &entry.def else {
            continue;
        };
        if thread.modeled || thread.tapers() {
            continue;
        }
        for super::reference::FaceRef { face, .. } in &thread.faces {
            // The face as its feature made it, where the thread is on a copy.
            let mut made = face;
            while let Some(inner) = crate::copied_faces::copied(made) {
                made = inner;
            }
            let there = named(place, face);
            if !places
                .iter()
                .any(|p| p.feature == made.feature && named(p, made) == there)
            {
                put.insert(place.feature);
            }
        }
    }
    Ok(put)
}

/// The surface bodies a feature of [`makes_surfaces`] made, as it made
/// them (not as later features changed them), in the order it made them:
/// what its copies repeat, as another feature's tool.
pub(crate) fn made_surfaces<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    uid: FeatureUid,
) -> Result<Vec<(BodyUid, K::Shape)>, String> {
    let made: Vec<(BodyUid, K::Shape)> = ctx
        .feature_body_changes(uid)?
        .into_iter()
        .filter(|(body, _)| body.feature == uid)
        .filter_map(|(body, shape)| shape.map(|shape| (body, shape)))
        .collect();
    if made.is_empty() {
        return Err(format!(
            "{} made no surface body to copy",
            ctx.feature_name(uid)
        ));
    }
    Ok(made)
}

/// The copies of a feature that makes surface bodies of its own
/// ([`makes_surfaces`], mitcad#4557): each body the feature made, as it
/// made it, moved through the place's steps and then to each element, a
/// surface body of its own, so a Patch of several regions gives as many
/// bodies at each copy, in the order it made them. Adjust and Identical
/// give the same copies: the feature takes nothing from the bodies at a
/// copy's place that would rebuild it otherwise. Each copy takes the
/// material and appearance of the body it copies (mitcad#3103).
fn repeat_surface_bodies<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    set: &mut BodySet<K::Shape>,
    place: &Placed,
    elements: &[Element],
) -> Result<bool, String> {
    let made = made_surfaces(ctx, place.feature)?;
    let entry = ctx.feature_entry(place.feature)?;
    // A table pattern's row whose values the feature takes: its copy keeps
    // the feature's sizes, and says so (mitcad#2691).
    let rows = ctx.table_rows.clone();
    for element in elements {
        if let Some(row) = rows.as_ref().and_then(|rows| rows.get(element.index)) {
            super::table_pattern::warn_kept_sizes(ctx, row, &entry);
        }
        let instance = element.instance(ctx.uid);
        for (source, shape) in &made {
            let copy = placed_copy(
                ctx,
                shape,
                &place.steps,
                &element.transform,
                instance,
                false,
            )?;
            let body = ctx.new_body();
            set.set(body, copy);
            ctx.pieces.made_from.insert(body, *source);
        }
    }
    Ok(true)
}

/// The copies of a sheet feature's change at the elements (mitcad#242):
/// the material it added to a body (its result less the body before it)
/// joined and the material it removed (the body before it less its result)
/// cut, each moved by the place's steps and the element's transform. The
/// feature's own operation is not repeated: its inputs (boundaries,
/// panels, corners) name domains of the original, not of the copies.
fn repeat_sheet_change<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    set: &mut BodySet<K::Shape>,
    place: &Placed,
    elements: &[Element],
) -> Result<bool, String> {
    let uid = place.feature;
    let at = place
        .steps
        .iter()
        .fold(Transform::IDENTITY, |done, (t, _)| t.after(&done));
    let mut reached = false;
    for body in ctx.feature_changed_bodies(uid)? {
        let Some(before) = ctx.body_before(uid, body) else {
            continue;
        };
        let Some(after) = ctx
            .env
            .history
            .iter()
            .find(|r| r.uid == uid)
            .and_then(|r| r.shape_set(body))
            .cloned()
        else {
            continue;
        };
        let volume = |shape: &K::Shape| -> Result<f64, String> {
            Ok(ctx
                .kernel
                .mass_properties(shape)
                .map_err(|e| e.to_string())?
                .volume)
        };
        let least = 1e-9 * volume(&before)?.abs().max(1.0);
        let mut changes = Vec::new();
        for (operation, from, less) in [
            (Operation::Join, &after, &before),
            (Operation::Cut, &before, &after),
        ] {
            let difference = ctx
                .kernel
                .boolean(BooleanOp::Cut, &[from], less)
                .map_err(|e| e.to_string())?;
            for piece in difference.pieces {
                if volume(&piece.shape)? > least {
                    changes.push((operation, piece.shape));
                }
            }
        }
        for element in elements {
            let transform = element.transform.after(&at);
            for (operation, piece) in &changes {
                let copy = ctx
                    .kernel
                    .transform_shape(piece, &transform, Some(element.instance(ctx.uid)))
                    .map_err(|e| e.to_string())?;
                reached |= apply_tool(ctx, set, *operation, &[body], &copy)?;
            }
        }
    }
    Ok(reached)
}

/// A place of a feature with a tool among a pattern's objects: the steps
/// of the patterns of features (patterns of patterns) that took it there,
/// innermost first: each element's transform and the instance that names
/// its copies.
pub(super) struct Placed {
    pub feature: FeatureUid,
    pub steps: Vec<(Transform, Instance)>,
    /// The copy's number among the copies the patterns of patterns make of
    /// the original (the innermost pattern's element turning fastest, 0
    /// the original itself), and how many those are: a scaled pattern's
    /// runs count them ([`Scaling`]).
    pub index: u32,
    pub count: u32,
    /// The parameters the copies of the patterns that took it there step
    /// (mitcad#5454: a pattern of a pattern with parameter steps), each by
    /// the steps of those copies added; empty where none does. Its copies
    /// are built with them ([`adjust_copies_among`]).
    pub values: BTreeMap<ParamId, f64>,
}

/// The same feature at the same place: its copy number does not count (a
/// mirror of a feature and of a mirror whose original it is reaches the
/// feature's place by two numberings).
impl PartialEq for Placed {
    fn eq(&self, other: &Self) -> bool {
        self.feature == other.feature && self.steps == other.steps
    }
}

/// The features a place's copy is of: its feature and the patterns whose
/// copies put it there.
fn place_features(place: &Placed) -> impl Iterator<Item = FeatureUid> + '_ {
    std::iter::once(place.feature).chain(place.steps.iter().map(|(_, i)| i.feature))
}

impl Placed {
    /// The place's steps composed: where the original goes.
    pub(super) fn at(&self) -> Transform {
        self.steps
            .iter()
            .fold(Transform::IDENTITY, |done, (t, _)| t.after(&done))
    }
}

/// Places at most that patterns of patterns give.
const MAX_PLACES: usize = 10_000;

/// The features with a tool a pattern's object stands for, at their places:
/// a feature with a tool where it is; a pattern or mirror of features its
/// originals at each of its elements (the original's too), recursively.
fn originals<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    uid: FeatureUid,
    depth: usize,
) -> Result<Vec<Placed>, String> {
    let entry = ctx.feature_entry(uid)?;
    if replay_tool(ctx, uid, None)?.is_some()
        || is_dressup(&entry.def)
        || changes_sheet(&entry.def)
        || makes_sheets(&entry.def)
        || makes_surfaces(&entry.def)
    {
        return Ok(vec![Placed {
            feature: uid,
            steps: Vec::new(),
            index: 0,
            count: 1,
            values: BTreeMap::new(),
        }]);
    }
    let Some((objects, suppressed)) = repeated(&entry.def) else {
        return Err(format!("{} cannot be patterned or mirrored", entry.name));
    };
    // A pattern of bodies stands for its bodies as they were before it at
    // each of its elements (patterns of patterns of bodies, mitcad#547):
    // the place's feature is the body pattern itself.
    let (features, of_bodies): (&[FeatureUid], bool) = match objects {
        PatternObjects::Features { features } => (features, false),
        PatternObjects::Bodies { .. } => (&[], true),
        _ => return Err(format!("{} cannot be patterned or mirrored", entry.name)),
    };
    if depth > 32 {
        return Err(format!("{} nests patterns too deeply", entry.name));
    }
    let elements = match ctx.feature_elements(uid)? {
        // A mirror stored before it kept its elements: its reflection.
        elements if elements.is_empty() => match &entry.def {
            FeatureDef::Mirror(mirror) => {
                let frame = ctx.plane(&mirror.plane)?;
                let reflection = Transform::mirror(frame.origin, frame.normal())
                    .ok_or("the mirror plane has no normal")?;
                vec![Transform::IDENTITY, reflection]
            }
            _ => return Err(format!("{} has no elements", entry.name)),
        },
        elements => elements,
    };
    // A pattern whose Boundary or increments leave copies out or build
    // them with values of their own (mitcad#5440): the copies it made and
    // their values, from what its result kept (mitcad#5454).
    let record = ctx.feature_copy_steps(uid);
    if record.is_none() && super::pattern_steps::leaves_out(&entry.def) {
        return Err(format!(
            "{} must be computed again before it can be patterned or mirrored",
            entry.name
        ));
    }
    let stepping = match &record {
        Some(record) => super::pattern_steps::stored_stepping(ctx, &entry.def, record)?,
        None => None,
    };
    let left_out: &[u32] = record.as_ref().map_or(&[], |r| &r.left_out[..]);
    // A Size per Step's factors: none where it makes no copy (the pattern
    // then has its original only).
    let sizes = stepping
        .as_ref()
        .and_then(|s| s.sizes().ok().flatten())
        .filter(|sizes| sizes.len() == elements.len());
    // Scaled across the pattern only (mitcad#5710): in the plane it kept.
    let plane = record.as_ref().and_then(|r| r.plane);
    if sizes.is_some() && plane.is_none() && scales_across_only(&entry.def) {
        return Err(format!(
            "{} must be computed again before it can be patterned or mirrored",
            entry.name
        ));
    }
    // A scaled pattern scales each copy about its own centre (mitcad#539):
    // the copies of an inner pattern's copies about theirs; a Size per
    // Step's copies too.
    let scaling = match scale_params(&entry.def) {
        spec if elements.len() > 1 && (spec.is_some() || sizes.is_some()) => Some(Scaling::stored(
            ctx,
            objects,
            spec.as_ref(),
            sizes,
            plane,
            &elements,
            depth + 1,
        )?),
        _ => None,
    };
    let count = elements.len() as u32;
    // A grid's copies named by their cells (mitcad#2694).
    let cells = grid_cells(ctx, &entry.def)?;
    let mut out = Vec::new();
    for (index, transform) in elements.iter().enumerate() {
        let index = index as u32;
        if index > 0 && (suppressed.contains(&index) || left_out.contains(&index)) {
            continue;
        }
        // The parameters this copy steps (mitcad#5440), which the copies
        // of the originals at it are built with.
        let stepped = match &stepping {
            Some(stepping) if index > 0 => stepping.stepped(index as usize),
            _ => BTreeMap::new(),
        };
        let mut inner_places = Vec::new();
        if of_bodies {
            inner_places.push(Placed {
                feature: uid,
                steps: Vec::new(),
                index: 0,
                count: 1,
                values: BTreeMap::new(),
            });
        }
        for inner in features {
            inner_places.extend(originals(ctx, *inner, depth + 1)?);
        }
        for mut placed in inner_places {
            if index > 0 {
                let step = match &scaling {
                    Some(s) => s.copy(index, &placed)?,
                    None => *transform,
                };
                placed.steps.push((
                    step,
                    Instance {
                        feature: uid,
                        index,
                        cell: cells.get(index as usize).copied().flatten(),
                    },
                ));
                for (id, by) in &stepped {
                    *placed.values.entry(*id).or_insert(0.0) += by;
                }
                placed.values.retain(|_, by| *by != 0.0);
            }
            placed.index = placed
                .index
                .saturating_add(placed.count.saturating_mul(index));
            placed.count = placed.count.saturating_mul(count);
            out.push(placed);
            if out.len() > MAX_PLACES {
                return Err(format!(
                    "{} repeats its originals at more than {MAX_PLACES} places",
                    entry.name
                ));
            }
        }
    }
    Ok(out)
}

/// A tool moved through a place's steps (each copy named by its instance),
/// then by `transform` named by `instance`. `moved`: the tool is in its
/// place already (rebuilt there), only the names change.
pub(super) fn placed_copy<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    tool: &K::Shape,
    steps: &[(Transform, Instance)],
    transform: &Transform,
    instance: Instance,
    moved: bool,
) -> Result<K::Shape, String> {
    let identity = Transform::IDENTITY;
    let pick = |t: &Transform| if moved { identity } else { *t };
    let mut copy: Option<K::Shape> = None;
    for (t, inner) in steps {
        let from = copy.as_ref().unwrap_or(tool);
        copy = Some(
            ctx.kernel
                .transform_shape(from, &pick(t), Some(*inner))
                .map_err(|e| e.to_string())?,
        );
    }
    ctx.kernel
        .transform_shape(
            copy.as_ref().unwrap_or(tool),
            &pick(transform),
            Some(instance),
        )
        .map_err(|e| e.to_string())
}

/// A body's copy moved by `transform` for a pattern of bodies
/// (mitcad#1275): a rotation and a translation move it as a location on
/// the same shape ([`Kernel::move_shape`], as a Move's copy, mitcad#838),
/// so the copy's faces are the body's and the view draws every copy from
/// the meshes the body has, none meshed again; a scale or a mirror makes a
/// copy of its own ([`Kernel::transform_shape`]), and so does a copy that
/// `joins` the bodies it touches (a boolean's input beside the body it
/// was copied from, which then shares none of its sub-shapes). The same
/// geometry and names either way.
fn body_copy<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: &K::Shape,
    transform: &Transform,
    instance: Instance,
    joins: bool,
) -> Result<K::Shape, String> {
    if transform.is_rigid() && !joins {
        ctx.kernel.move_shape(shape, transform, Some(instance))
    } else {
        ctx.kernel.transform_shape(shape, transform, Some(instance))
    }
    .map_err(|e| e.to_string())
}

/// [`placed_copy`] of a body: each step and `transform` by [`body_copy`].
fn placed_body_copy<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    body: &K::Shape,
    steps: &[(Transform, Instance)],
    transform: &Transform,
    instance: Instance,
    joins: bool,
) -> Result<K::Shape, String> {
    let mut copy: Option<K::Shape> = None;
    for (t, inner) in steps {
        let from = copy.as_ref().unwrap_or(body);
        copy = Some(body_copy(ctx, from, t, *inner, joins)?);
    }
    body_copy(
        ctx,
        copy.as_ref().unwrap_or(body),
        transform,
        instance,
        joins,
    )
}

/// The bodies a pattern of bodies repeats; None for other features (a
/// place's feature is such a pattern where a pattern of patterns of bodies
/// places them, mitcad#547).
fn body_leaf<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    uid: FeatureUid,
) -> Result<Option<Vec<BodyUid>>, String> {
    let entry = ctx.feature_entry(uid)?;
    Ok(match repeated(&entry.def) {
        Some((PatternObjects::Bodies { bodies }, _)) => Some(bodies.clone()),
        _ => None,
    })
}

/// A body as it was before the pattern of bodies that repeats it.
fn source_body<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    pattern: FeatureUid,
    body: BodyUid,
) -> Result<K::Shape, String> {
    ctx.body_before(pattern, body).ok_or_else(|| {
        format!(
            "body {body} does not exist before {}",
            ctx.feature_name(pattern)
        )
    })
}

/// A pattern of patterns of bodies (mitcad#547): at each place (a pattern
/// of bodies at the elements of the patterns between), its bodies as they
/// were before that pattern, moved through the place's steps and each of
/// the place's own elements (`own`, scaled and skipped as the pattern
/// says). With `combine` a copy that touches its body joins it (the body
/// as the patterns before made it), else it is a new body
/// `<pattern>.b<k>`, k counting the copies in order. With `combine_any`
/// a copy joins every body it touches of those the patterns' bodies are
/// now (the ones still there) and of the copies before it that stayed
/// bodies of their own ([`join_any`], mitcad#1006).
fn repeat_body_places<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    places: &[Placed],
    own: &[Vec<Element>],
    combine: Combine,
) -> Result<FeatureOutput<K::Shape>, String> {
    if combine == Combine::Any {
        return repeat_body_places_joining_any(ctx, places, own);
    }
    let combine = combine.joins();
    let mut changes = Vec::new();
    let mut sheets = std::collections::BTreeMap::new();
    let mut merged: Vec<(BodyUid, K::Shape)> = Vec::new();
    // The sheets of the bodies copies are joined to, as the joins leave
    // them; None once one is an ordinary solid (mitcad#1462).
    let mut joined_sheets: Vec<(BodyUid, Option<crate::sheet::SheetState>)> = Vec::new();
    let mut pending = Vec::new();
    let mut next = 0u32;
    // Each copy's body (mitcad#3103): its material and appearance.
    let mut made_from = std::collections::BTreeMap::new();
    let leaves_out = combine && leaves_out_coincident(ctx);
    for (place, elements) in places.iter().zip(own) {
        let bodies = body_leaf(ctx, place.feature)?.unwrap_or_default();
        for body in bodies {
            let source = source_body(ctx, place.feature, body)?;
            if combine {
                // Copies of a mesh body are not joined (mitcad#399).
                ctx.require_surfaces(body, &source)?;
            }
            // Copies joined to the body that add nothing to it are left
            // out (mitcad#1588).
            let left_out = if leaves_out {
                coincident_placed_copies(ctx, &source, &place.steps, elements)
            } else {
                Vec::new()
            };
            let elements: Vec<&Element> = elements
                .iter()
                .filter(|e| !left_out.contains(&e.index))
                .collect();
            // Copies of a sheet metal body as it was before its pattern
            // are sheets (mitcad#1462).
            let sheet = crate::sheet::body_copy::source_before(ctx, place.feature, body);
            let at = place.at();
            let steps: Vec<(FeatureUid, u32)> = place
                .steps
                .iter()
                .map(|(_, inner)| (inner.feature, inner.index))
                .collect();
            for element in elements {
                let instance = element.instance(ctx.uid);
                let copy = placed_body_copy(
                    ctx,
                    &source,
                    &place.steps,
                    &element.transform,
                    instance,
                    combine,
                )?;
                let uid = BodyUid::new(ctx.uid, next);
                let transform = element.transform.after(&at);
                let inner = place.steps.iter().map(|(_, inner)| *inner);
                let copies: Vec<Instance> = inner.chain([instance]).collect();
                let image = sheet
                    .as_ref()
                    .filter(|_| transform.is_orthogonal())
                    .map(|s| crate::sheet::body_copy::image(s, &transform, uid, &copies));
                if combine {
                    let target = match merged.iter().find(|(b, _)| *b == body) {
                        Some((_, shape)) => shape.clone(),
                        None => ctx.body(body)?,
                    };
                    let result = combined(ctx, &target, &copy)?;
                    // A copy that touches the body joins it; one that does
                    // not stays a body of its own.
                    let joined = result.pieces.into_iter().find(|p| !p.sources.is_empty());
                    if let Some(piece) = joined.filter(|_| result.touched[0]) {
                        // The body's sheet as the joins before left it.
                        let entry = match joined_sheets.iter().position(|(b, _)| *b == body) {
                            Some(entry) => entry,
                            None => {
                                let current = crate::sheet::body_copy::source(ctx, body);
                                joined_sheets.push((body, current));
                                joined_sheets.len() - 1
                            }
                        };
                        let shape = match (joined_sheets[entry].1.clone(), &image) {
                            // The two sheets merged into one.
                            (Some(current), Some(image)) => {
                                let key =
                                    crate::sheet::body_copy::copy_key(body, &steps, element.index);
                                let (state, rebuilt) = crate::sheet::body_copy::joined(
                                    ctx,
                                    &current,
                                    image,
                                    &key,
                                    &piece.shape,
                                )
                                .map_err(|e| {
                                    format!("sheet {body} cannot be joined to its copy: {e}")
                                })?;
                                joined_sheets[entry].1 = Some(state);
                                rebuilt
                            }
                            (Some(_), None) => {
                                joined_sheets[entry].1 = None;
                                let why = if sheet.is_some() {
                                    "it is joined to a scaled copy of it (scaling changes the \
                                     sheet's thickness)"
                                        .to_owned()
                                } else {
                                    format!(
                                        "it is joined to a copy of it as it was before {}, \
                                         which is not a sheet the copy can carry (ordinary \
                                         modeling had made it an invalid sheet)",
                                        ctx.feature_name(place.feature)
                                    )
                                };
                                pending.push((vec![body], why));
                                piece.shape
                            }
                            (None, _) => piece.shape,
                        };
                        match merged.iter_mut().find(|(b, _)| *b == body) {
                            Some(entry) => entry.1 = shape,
                            None => merged.push((body, shape)),
                        }
                        continue;
                    }
                }
                match image {
                    Some(image) => {
                        sheets.insert(uid, crate::sheet::SheetChange::Set(image));
                    }
                    // A scaled copy of a sheet.
                    None if sheet.is_some() => crate::sheet::body_copy::scaled(ctx, body),
                    None => {}
                }
                made_from.insert(uid, body);
                changes.push(BodyChange::Set(uid, copy));
                next += 1;
            }
        }
    }
    // Sheets the joins took that the sheet-domain adapter re-derives are
    // sheets again (mitcad#1462).
    let derived = {
        let results: Vec<(BodyUid, &K::Shape)> = merged.iter().map(|(b, s)| (*b, s)).collect();
        crate::sheet::body_copy::settle(ctx, pending, &results)
    };
    for (body, shape) in merged {
        let state = match joined_sheets.iter().find(|(b, _)| *b == body) {
            Some((_, Some(state))) => Some(state),
            _ => derived.get(&body),
        };
        if let Some(state) = state {
            sheets.insert(body, crate::sheet::SheetChange::Set(state.clone()));
        }
        changes.push(BodyChange::Set(body, shape));
    }
    Ok(FeatureOutput {
        changes,
        sheets,
        made_from,
        ..FeatureOutput::default()
    })
}

/// [`repeat_body_places`] with `combine_any` (mitcad#1006): the bodies of
/// the patterns that are still there are the bodies the copies join to
/// begin with; a copy that touches none is the new body
/// `<pattern>.b<k>`, k counting such bodies in order.
fn repeat_body_places_joining_any<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    places: &[Placed],
    own: &[Vec<Element>],
) -> Result<FeatureOutput<K::Shape>, String> {
    let mut listed: Vec<BodyUid> = Vec::new();
    for place in places {
        for body in body_leaf(ctx, place.feature)?.unwrap_or_default() {
            if !listed.contains(&body) {
                listed.push(body);
            }
        }
    }
    // A body an earlier pattern merged into another is no longer there.
    let mut start = Vec::new();
    for body in listed {
        if ctx.env.bodies.contains_key(&body) {
            let shape = ctx.body(body)?;
            // Copies of a mesh body are not joined (mitcad#399).
            ctx.require_surfaces(body, &shape)?;
            start.push((body, shape));
        }
    }
    // The sheets of the bodies the copies may join, as the joins leave
    // them (mitcad#1462).
    let mut sheets = std::collections::BTreeMap::new();
    let mut pending = Vec::new();
    for (body, _) in &start {
        if let Some(state) = crate::sheet::body_copy::source(ctx, *body) {
            sheets.insert(*body, state);
        }
    }
    let mut joining = Joining::new(ctx.kernel, start);
    let mut next = 0u32;
    // Each copy's body (mitcad#3103): its material and appearance.
    let mut made_from = std::collections::BTreeMap::new();
    let leaves_out = leaves_out_coincident(ctx);
    for (place, elements) in places.iter().zip(own) {
        let bodies = body_leaf(ctx, place.feature)?.unwrap_or_default();
        for body in bodies {
            let source = source_body(ctx, place.feature, body)?;
            ctx.require_surfaces(body, &source)?;
            // Copies that add nothing to the body are left out
            // (mitcad#1588).
            let left_out = if leaves_out {
                coincident_placed_copies(ctx, &source, &place.steps, elements)
            } else {
                Vec::new()
            };
            let elements: Vec<&Element> = elements
                .iter()
                .filter(|e| !left_out.contains(&e.index))
                .collect();
            // Copies of a sheet as it was before its pattern are sheets.
            let sheet = crate::sheet::body_copy::source_before(ctx, place.feature, body);
            let at = place.at();
            let steps: Vec<(FeatureUid, u32)> = place
                .steps
                .iter()
                .map(|(_, inner)| (inner.feature, inner.index))
                .collect();
            for element in elements {
                let instance = element.instance(ctx.uid);
                let copy = placed_body_copy(
                    ctx,
                    &source,
                    &place.steps,
                    &element.transform,
                    instance,
                    true,
                )?;
                let uid = BodyUid::new(ctx.uid, next);
                let transform = element.transform.after(&at);
                let inner = place.steps.iter().map(|(_, inner)| *inner);
                let copies: Vec<Instance> = inner.chain([instance]).collect();
                let image = sheet
                    .as_ref()
                    .filter(|_| transform.is_orthogonal())
                    .map(|s| crate::sheet::body_copy::image(s, &transform, uid, &copies));
                let key = crate::sheet::body_copy::copy_key(body, &steps, element.index);
                let joined = join_any_sheets(
                    ctx,
                    &mut joining,
                    &mut sheets,
                    &mut pending,
                    body,
                    sheet.is_some(),
                    image.as_ref(),
                    &key,
                    &copy,
                )?;
                match joined {
                    None => {
                        made_from.insert(uid, body);
                        joining.add(ctx.kernel, uid, copy);
                        next += 1;
                        match image {
                            Some(image) => {
                                sheets.insert(uid, image);
                            }
                            None if sheet.is_some() => {
                                crate::sheet::body_copy::scaled(ctx, body);
                            }
                            None => {}
                        }
                    }
                    Some(strays) => {
                        for stray in strays {
                            made_from.insert(BodyUid::new(ctx.uid, next), body);
                            joining.add(ctx.kernel, BodyUid::new(ctx.uid, next), stray);
                            next += 1;
                        }
                    }
                }
            }
        }
    }
    let mut output = any_output(ctx, joining, &sheets, pending);
    output.made_from = made_from;
    Ok(output)
}

/// The elements other than the original that are not suppressed.
pub(super) fn active(all: Vec<Transform>, suppressed: &[u32]) -> Result<Vec<Element>, String> {
    if all.len() > MAX_ELEMENTS as usize {
        return Err(format!(
            "the pattern has {} elements, at most {MAX_ELEMENTS} are allowed",
            all.len()
        ));
    }
    let suppressed: BTreeSet<u32> = suppressed.iter().copied().collect();
    Ok(all
        .into_iter()
        .enumerate()
        .skip(1)
        .map(|(i, transform)| Element {
            index: i as u32,
            transform,
            cell: None,
        })
        .filter(|e| !suppressed.contains(&e.index))
        .collect())
}

/// How a pattern scales its copies (its `scale`, mitcad#59 and mitcad#539).
/// Every copy of the originals is scaled about its own centre: the first
/// original's centre of mass carried to the copy, through the elements of
/// the patterns among the features (patterns of patterns) as well. The
/// copies of the originals, numbered j = p + P · e (p the copy's number
/// among the P copies the inner patterns make, e the element), fall into
/// `groups` runs of equal length: run g = ⌊j · groups / (P · n)⌋ is scaled
/// by 1 + (factor − 1) · g / (groups − 1), as FreeCAD's Scaled
/// transformation scales slices of the transformations before it. With as
/// many groups as elements each element is a run.
///
/// Several scales (`scales`, mitcad#542) multiply. A scale's runs may be
/// counted over more copies than the pattern's own (`scale_copies` N, the
/// runs then ⌊j · groups / N⌋): the copies of a pattern inside a pattern
/// of patterns whose runs a later pattern's scale continues. A copy of an
/// inner copy is scaled relative to that copy, so that each copy ends up
/// at the factor of its own runs whatever the inner patterns scaled the
/// copy it is made of by (the factor of copy j over that of copy p; with
/// the pattern's own copies as N and no more runs than elements the inner
/// copies' runs are the first, factor 1). `scale_center`: the point the
/// copies are scaled about, carried to each copy.
///
/// A Size per Step without a scale (mitcad#5626) scales copies of features
/// about where the first original's tool meets the face or sketch plane it
/// starts on ([`first_center`] `at_contact`): a smaller copy of a hole or
/// an extruded cut still opens that face, a smaller boss still stands on
/// it, and a hole's copy is built again with only its diameters scaled
/// ([`adjust_copies_among`]). Copies of bodies keep their centres of mass.
///
/// Scaling across the pattern only (`size_step_mode` `in_plane`,
/// mitcad#5710): the Size per Step's factors ([`Rule::Each`]) scale about
/// the same point within the plane of the pattern's first two directions
/// ([`Transform::scale_in_plane`]), each copy keeping its extent along the
/// plane's normal (a fixed-depth cut its depth); the scales' runs stay
/// uniform, applied besides.
#[derive(Debug, Clone)]
pub(crate) struct Scaling {
    rules: Vec<Rule>,
    /// The first original's centre of mass where it is (or the chosen
    /// centre, or where its tool meets its face).
    center: [f64; 3],
    /// The elements' motions without the scaling (element 0 the identity).
    rigid: Vec<Transform>,
    /// The unit normal of the plane the Size per Step's factors scale in
    /// (mitcad#5710); None: they scale uniformly.
    plane: Option<[f64; 3]>,
}

/// One scale of a pattern's copies.
#[derive(Debug, Clone)]
enum Rule {
    /// A linear scale over runs (`scale`, `scales`).
    Runs(Runs),
    /// Each element's own factor (a Size per Step, mitcad#5440: copy k of
    /// a direction (p / 100)^k, the directions' factors multiplied): the
    /// copies of an inner pattern's copies take their element's factor,
    /// relative to the inner copy as a run's is.
    Each(Vec<f64>),
}

/// A linear scale: its factor, runs and the copies they are counted over
/// (None: the pattern's own).
#[derive(Debug, Clone)]
struct Runs {
    factor: f64,
    groups: u32,
    copies: Option<u32>,
}

impl Runs {
    /// The factor of copy `j` of `total` copies.
    fn at(&self, j: u64, total: u64) -> f64 {
        if self.groups < 2 || total == 0 {
            return 1.0;
        }
        let run = j * u64::from(self.groups) / total;
        1.0 + (self.factor - 1.0) * run as f64 / f64::from(self.groups - 1)
    }

    fn total(&self, own: u64) -> u64 {
        self.copies.map_or(own, u64::from)
    }
}

impl Scaling {
    /// The scaling of a pattern whose elements are `rigid`: its factors
    /// and runs read, the centre found ([`first_center`]).
    pub(super) fn new<K: Kernel>(
        ctx: &mut EvalContext<'_, K>,
        objects: &PatternObjects,
        spec: &ScaleSpec<'_>,
        rigid: Vec<Transform>,
        depth: usize,
    ) -> Result<Self, String> {
        let n = rigid.len() as u32;
        let mut read = Vec::new();
        if let Some(scale) = spec.scale {
            read.push((scale, spec.groups, spec.copies));
        }
        for rule in spec.more {
            read.push((rule.scale, rule.groups, rule.copies));
        }
        let mut rules = Vec::with_capacity(read.len());
        for (factor, groups, copies) in read {
            let name = ctx.param_name(factor);
            let factor = ctx.param(factor)?;
            check_scale(&name, factor)?;
            let copies = match copies {
                Some(copies) => {
                    let name = ctx.param_name(copies);
                    Some(quantity(&name, ctx.param(copies)?)?)
                }
                None => None,
            };
            let groups = match groups {
                Some(groups) => {
                    let name = ctx.param_name(groups);
                    let m = quantity(&name, ctx.param(groups)?)?;
                    // Over the pattern's own copies, runs beyond its
                    // elements would split the inner patterns' copies.
                    let most = copies.unwrap_or(n);
                    if m < 2 || m > most {
                        return Err(format!(
                            "{name} must be from 2 to {most} (the pattern's {}), got {m}",
                            if copies.is_some() {
                                "scale copies"
                            } else {
                                "elements"
                            }
                        ));
                    }
                    m
                }
                None => n,
            };
            rules.push(Rule::Runs(Runs {
                factor,
                groups,
                copies,
            }));
        }
        let center = match spec.center {
            Some(point) => ctx.point(point)?,
            // `scale_about` contact (mitcad#5630): where the first
            // feature's tool meets its face, as a Size per Step scales.
            None => first_center(ctx, objects, depth, spec.about == ScaleAbout::Contact)?,
        };
        Ok(Self {
            rules,
            center,
            rigid,
            plane: None,
        })
    }

    /// The scaling of an earlier pattern from the elements it stored
    /// (scaled for the original's own copies): its motions without the
    /// scaling found again, for the copies of the inner copies of a pattern
    /// of it ([`originals`]). `sizes`: each element's Size per Step factor
    /// besides the scales (mitcad#5454), as the pattern multiplied them in
    /// ([`scale_elements_with`]), within the plane at right angles to
    /// `plane` where it scaled across the pattern only (mitcad#5710);
    /// `spec` None: it has no scale.
    fn stored<K: Kernel>(
        ctx: &mut EvalContext<'_, K>,
        objects: &PatternObjects,
        spec: Option<&ScaleSpec<'_>>,
        sizes: Option<Vec<f64>>,
        plane: Option<[f64; 3]>,
        stored: &[Transform],
        depth: usize,
    ) -> Result<Self, String> {
        let mut scaling = match spec {
            Some(spec) => Self::new(ctx, objects, spec, stored.to_vec(), depth)?,
            None => Self {
                rules: Vec::new(),
                center: first_center(ctx, objects, depth, true)?,
                rigid: stored.to_vec(),
                plane: None,
            },
        };
        if let Some(sizes) = sizes {
            scaling.rules.push(Rule::Each(sizes));
            scaling.plane = plane;
        }
        // A stored element scales about its rigid motion's image of the
        // centre, which the scaling keeps where it is.
        for (e, element) in stored.iter().enumerate() {
            let (uniform, across) = scaling.factors_at(e as u32, 0, 1);
            let undo = scaling.scale_about(
                element.apply_point(scaling.center),
                1.0 / uniform,
                1.0 / across,
            );
            scaling.rigid[e] = undo.after(element);
        }
        Ok(scaling)
    }

    /// The factors of the copy at element `index` of inner copy `inner` of
    /// `count`, relative to that inner copy: the uniform one, and the one
    /// within the plane where the Size per Step scales across the pattern
    /// only (mitcad#5710; else 1, its factors in the uniform one).
    fn factors_at(&self, index: u32, inner: u32, count: u32) -> (f64, f64) {
        let count = u64::from(count.max(1));
        let own = count * self.rigid.len() as u64;
        let j = u64::from(inner) + count * u64::from(index);
        let mut uniform = 1.0;
        let mut across = 1.0;
        for rule in &self.rules {
            match rule {
                Rule::Runs(rule) => {
                    let total = rule.total(own);
                    uniform *= rule.at(j, total) / rule.at(u64::from(inner), total);
                }
                Rule::Each(factors) => {
                    let factor = factors.get(index as usize).copied().unwrap_or(1.0);
                    if self.plane.is_some() {
                        across *= factor;
                    } else {
                        uniform *= factor;
                    }
                }
            }
        }
        (uniform, across)
    }

    /// The scale about `center`: `uniform` in every direction, and
    /// `across` within the plane where the Size per Step scales across the
    /// pattern only (mitcad#5710); the two commute.
    fn scale_about(&self, center: [f64; 3], uniform: f64, across: f64) -> Transform {
        let all = Transform::scale(center, [uniform; 3]);
        match self.plane {
            Some(normal) if across != 1.0 => Transform::scale_in_plane(center, normal, across)
                .map_or(all, |flat| flat.after(&all)),
            _ => all,
        }
    }

    /// The runs must divide the copies they are counted over, which hold
    /// the pattern's own.
    fn check_count(&self, count: u32) -> Result<(), String> {
        let own = u64::from(count.max(1)) * self.rigid.len() as u64;
        for rule in &self.rules {
            let Rule::Runs(rule) = rule else {
                continue;
            };
            let total = rule.total(own);
            if !total.is_multiple_of(u64::from(rule.groups)) {
                return Err(format!(
                    "the {} scale groups do not divide the {total} copies they are counted over",
                    rule.groups
                ));
            }
            if own > total {
                return Err(format!(
                    "the pattern makes {own} copies, more than the {total} its scale counts"
                ));
            }
        }
        Ok(())
    }

    /// The transform of element `index` for the copies at `place`: its
    /// motion, then the scaling about the copy's centre.
    fn copy(&self, index: u32, place: &Placed) -> Result<Transform, String> {
        self.check_count(place.count)?;
        let t = self.rigid[index as usize];
        let (uniform, across) = self.factors_at(index, place.index, place.count);
        let center = t.apply_point(place.at().apply_point(self.center));
        Ok(self.scale_about(center, uniform, across).after(&t))
    }

    /// The elements as stored: scaled for the original's own copies.
    fn stored_elements(&self) -> Vec<Transform> {
        (0..self.rigid.len() as u32)
            .map(|e| {
                let t = self.rigid[e as usize];
                let (uniform, across) = self.factors_at(e, 0, 1);
                self.scale_about(t.apply_point(self.center), uniform, across)
                    .after(&t)
            })
            .collect()
    }

    /// Each place's own elements where a place's copies are not the
    /// original's (patterns among the features); None when every place
    /// takes the elements as they are.
    fn per_place(
        &self,
        places: &[Placed],
        elements: &[Element],
    ) -> Result<Option<Vec<Vec<Element>>>, String> {
        for place in places {
            self.check_count(place.count)?;
        }
        if places.iter().all(|p| p.steps.is_empty() && p.index == 0) {
            return Ok(None);
        }
        let mut out = Vec::with_capacity(places.len());
        for place in places {
            let mut own = Vec::with_capacity(elements.len());
            for element in elements {
                own.push(Element {
                    transform: self.copy(element.index, place)?,
                    ..*element
                });
            }
            out.push(own);
        }
        Ok(Some(out))
    }
}

/// The centre of mass of a pattern's first object where it is: a body's,
/// or the tool of the first feature at its first place. `at_contact` (a
/// Size per Step without a scale, mitcad#5626): a feature's point where
/// its tool meets the face or sketch plane it starts on instead, where it
/// has one ([`super::Evaluate::scale_anchor`]), so that a smaller copy of
/// a cut still opens that face and a smaller boss still stands on it.
fn first_center<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    objects: &PatternObjects,
    depth: usize,
    at_contact: bool,
) -> Result<[f64; 3], String> {
    let shape = match objects {
        PatternObjects::Bodies { bodies } => ctx.body(bodies[0])?,
        PatternObjects::Features { features } => {
            let mut places = Vec::new();
            for uid in features {
                places.extend(originals(ctx, *uid, depth)?);
            }
            // A thread is cut again on the scaled copies of its faces, at
            // their size (mitcad#6741); it has no place of its own to scale
            // about.
            let threads = |p: &Placed| {
                ctx.feature_entry(p.feature)
                    .is_ok_and(|e| matches!(e.def, FeatureDef::Thread(_)))
            };
            let all = places.len();
            places.retain(|p| !threads(p));
            if places.is_empty() && all > 0 {
                return Err(
                    "a thread is scaled only together with the feature it is on: add that \
                     feature to the pattern"
                        .to_owned(),
                );
            }
            if places.iter().any(|p| {
                ctx.feature_entry(p.feature)
                    .is_ok_and(|e| is_dressup(&e.def))
            }) {
                return Err(format!(
                    "{UNSUPPORTED}scaled copies of fillets and chamfers"
                ));
            }
            let place = places
                .into_iter()
                .next()
                .ok_or("the pattern has no original to scale about")?;
            if at_contact {
                let entry = ctx.feature_entry(place.feature)?;
                if let Some(anchor) = entry.def.evaluator::<K>().scale_anchor(ctx, place.feature) {
                    return Ok(place.at().apply_point(anchor?));
                }
            }
            // A pattern of bodies' original: its first body before it.
            let tool = match body_leaf(ctx, place.feature)? {
                Some(bodies) => source_body(ctx, place.feature, bodies[0])?,
                // A Patch's or Boundary Surface's first body (mitcad#4557).
                None if ctx
                    .feature_entry(place.feature)
                    .is_ok_and(|e| makes_surfaces(&e.def)) =>
                {
                    made_surfaces(ctx, place.feature)?.swap_remove(0).1
                }
                None => ctx.feature_tool(place.feature)?,
            };
            ctx.kernel
                .transform_shape(&tool, &place.at(), None)
                .map_err(|e| e.to_string())?
        }
        PatternObjects::Faces { .. } => {
            return Err(format!("{UNSUPPORTED}scaled copies of faces"));
        }
        PatternObjects::Components { .. } => return Err("components cannot be scaled".to_owned()),
    };
    Ok(ctx
        .kernel
        .mass_properties(&shape)
        .map_err(|e| e.to_string())?
        .center)
}

/// A pattern's elements with its `scale` ([`Scaling`]): as stored (each
/// element scaled for the original's own copies), and the scaling the
/// copies of patterns among the features take theirs from. Elements of
/// bodies must fall into whole runs.
pub(super) fn scale_elements<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    objects: &PatternObjects,
    spec: &ScaleSpec<'_>,
    all: Vec<Transform>,
) -> Result<(Vec<Transform>, Option<Scaling>), String> {
    if !spec.scales() {
        if spec.groups.is_some() || spec.copies.is_some() || spec.center.is_some() {
            return Err("scale groups, copies and center need a scale".to_owned());
        }
        return Ok((all, None));
    }
    if all.len() < 2 {
        for factor in spec.scale.iter().chain(spec.more.iter().map(|r| &r.scale)) {
            let name = ctx.param_name(*factor);
            check_scale(&name, ctx.param(*factor)?)?;
        }
        return Ok((all, None));
    }
    let scaling = Scaling::new(ctx, objects, spec, all, 0)?;
    // Copies of features are checked at their places ([`Scaling::per_place`]).
    if matches!(objects, PatternObjects::Bodies { .. }) {
        scaling.check_count(1)?;
    }
    Ok((scaling.stored_elements(), Some(scaling)))
}

/// [`scale_elements`] with each element's own factor besides (a Size per
/// Step's, mitcad#5440; None: none), multiplied with the pattern's scales;
/// within the plane at right angles to `plane` only where the pattern
/// scales across itself only (mitcad#5710).
fn scale_elements_with<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    objects: &PatternObjects,
    spec: &ScaleSpec<'_>,
    all: Vec<Transform>,
    sizes: Option<Vec<f64>>,
    plane: Option<[f64; 3]>,
) -> Result<(Vec<Transform>, Option<Scaling>), String> {
    let Some(sizes) = sizes.filter(|_| all.len() > 1) else {
        return scale_elements(ctx, objects, spec, all);
    };
    let mut scaling = if spec.scales() {
        Scaling::new(ctx, objects, spec, all, 0)?
    } else {
        if spec.groups.is_some() || spec.copies.is_some() || spec.center.is_some() {
            return Err("scale groups, copies and center need a scale".to_owned());
        }
        Scaling {
            rules: Vec::new(),
            center: first_center(ctx, objects, 0, true)?,
            rigid: all,
            plane: None,
        }
    };
    scaling.rules.push(Rule::Each(sizes));
    scaling.plane = plane;
    if matches!(objects, PatternObjects::Bodies { .. }) {
        scaling.check_count(1)?;
    }
    Ok((scaling.stored_elements(), Some(scaling)))
}

/// The middle of the box of a pattern's originals where they are (the
/// place its dots start from): what a boundary keeps inside and an
/// override turns about (mitcad#5440). None where they have no box.
pub(super) fn originals_middle<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    objects: &PatternObjects,
) -> Option<[f64; 3]> {
    originals_box(ctx, objects).map(|b| box_middle(&b))
}

/// A scale factor must be finite and positive.
fn check_scale(what: &str, value: f64) -> Result<(), String> {
    if value.is_finite() && value > 0.0 {
        Ok(())
    } else {
        Err(format!("{what} must be a positive factor, got {value}"))
    }
}

/// A pattern's active elements, its scaling, and the values its copies
/// are built with where it steps parameters (mitcad#5440).
type Elements = (
    Vec<Element>,
    Option<Scaling>,
    Option<super::table_pattern::Rows>,
);

/// One direction of a rectangular pattern as read: its unit direction,
/// spacing, positions ([`positions`]) and increments.
struct Run {
    direction: [f64; 3],
    spacing: f64,
    along: Vec<f64>,
    steps: Steps,
}

impl Run {
    fn none() -> Self {
        Self {
            direction: [0.0; 3],
            spacing: 0.0,
            along: vec![0.0],
            steps: Steps::default(),
        }
    }
}

/// A pattern's elements from their motions (element order) and what its
/// increments give them (mitcad#5440): those outside its boundary and
/// those suppressed left out, the Size per Step's factors with its scales,
/// and the stepped parameters' values. A Size per Step that makes no
/// valid copy leaves the original only, with a warning. `outside`: the
/// elements a Boundary leaves out (None: the pattern has none).
///
/// A pattern with a Boundary, a Size per Step or parameter steps keeps
/// what it made in its result ([`EvalContext::copy_steps`],
/// mitcad#5454): the copies it left out besides the suppressed ones, and
/// each element's cell, from which a pattern or mirror of it builds the
/// copies it made with their values ([`originals`]). `plane`: the normal
/// of the plane a Size per Step scales across where it scales only there
/// (mitcad#5710), kept with the record.
#[allow(clippy::too_many_arguments)]
fn stepped_elements<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    objects: &PatternObjects,
    spec: &ScaleSpec<'_>,
    all: Vec<Transform>,
    stepping: &Stepping,
    plane: Option<[f64; 3]>,
    suppressed: BTreeSet<u32>,
    outside: Option<BTreeSet<u32>>,
    cells: &[Option<Cell>],
) -> Result<Elements, String> {
    let sizes = match stepping.sizes() {
        Ok(sizes) => sizes,
        Err(why) => {
            ctx.warn(why);
            ctx.elements = vec![Transform::IDENTITY];
            ctx.copy_steps = Some(super::pattern_steps::CopySteps::default());
            return Ok((Vec::new(), None, None));
        }
    };
    let records = outside.is_some() || sizes.is_some() || stepping.steps_params();
    let outside = outside.unwrap_or_default();
    let plane = plane.filter(|_| sizes.is_some());
    let (all, scaling) = scale_elements_with(ctx, objects, spec, all, sizes, plane)?;
    ctx.elements.clone_from(&all);
    let left_out: Vec<u32> = suppressed.union(&outside).copied().collect();
    let mut elements = active(all, &left_out)?;
    let before: Vec<u32> = elements.iter().map(|e| e.index).collect();
    let rows = super::pattern_steps::stepped_rows(ctx, objects, stepping, &mut elements)?;
    // The suppressed copies' values, for their dots (mitcad#5891).
    let rows = rows.map(|rows| {
        let shown: BTreeSet<u32> = suppressed.difference(&outside).copied().collect();
        let values = super::pattern_steps::suppressed_values(ctx, objects, stepping, &shown);
        rows.with_suppressed(values)
    });
    if records {
        // Those the Boundary leaves out, and those whose stepped values
        // make no copy (`stepped_rows` warned of them).
        let mut not_made: BTreeSet<u32> = outside.difference(&suppressed).copied().collect();
        not_made.extend(
            before
                .into_iter()
                .filter(|index| !elements.iter().any(|e| e.index == *index)),
        );
        let mut record = stepping.record(not_made.into_iter().collect());
        record.plane = plane;
        ctx.copy_steps = Some(record);
    }
    Ok((with_cells(elements, cells), scaling, rows))
}

impl RectangularPatternDef {
    fn elements<K: Kernel>(&self, ctx: &mut EvalContext<'_, K>) -> Result<Elements, String> {
        self.check_layout()?;
        self.check_distance_types()?;
        self.check_size_step_mode()?;
        let mut directions: Vec<Run> = Vec::new();
        for (number, (name, direction)) in [
            ("direction1", Some(&self.direction1)),
            ("direction2", self.direction2.as_ref()),
            ("direction3", self.direction3.as_ref()),
        ]
        .into_iter()
        .enumerate()
        {
            let Some(direction) = direction else {
                directions.push(Run::none());
                continue;
            };
            let q = quantity(
                &ctx.param_name(direction.quantity),
                ctx.param(direction.quantity)?,
            )?;
            // An axis picked on another occurrence (a pattern of
            // components, mitcad#3111) is carried into this component.
            let axis = super::component_pattern::axis_at(
                ctx,
                &direction.axis,
                direction.occurrence.as_deref(),
                self.context.as_ref(),
            )
            .map_err(|e| format!("{name}: {e}"))?;
            // Its increments (mitcad#5440).
            let steps = super::pattern_steps::read_steps(
                ctx,
                direction.distance_step,
                direction.size_step,
                &direction.param_steps,
            )
            .map_err(|e| format!("direction {}: {e}", number + 1))?;
            let step = match (direction.distance, &direction.from, &direction.to) {
                (Some(id), ..) => {
                    let distance = ctx.param(id)?;
                    // A Spacing of 0 where the parameter steps alone place
                    // the copies (mitcad#5891).
                    let by_steps = self.distance_type == SpacingType::Spacing
                        && placed_by_steps(&self.objects, steps.distance, &steps.params);
                    if !distance.is_finite() || (q > 1 && distance == 0.0 && !by_steps) {
                        return Err(format!("{} must not be zero", ctx.param_name(id)));
                    }
                    step(self.distance_type, distance, q)
                }
                // Up to an object (mitcad#3316): measured on every
                // recompute, so the copies follow the objects.
                (None, Some(from), Some(to)) => {
                    let number = number + 1;
                    // Those of a pattern of components where the
                    // occurrences they are picked on are (mitcad#6559).
                    let context = self.context.as_ref();
                    let start = direction_position(
                        ctx,
                        from,
                        direction.from_occurrence.as_deref(),
                        context,
                        axis.direction,
                        &format!("direction {number}, the object to measure from"),
                    )?;
                    let end = direction_position(
                        ctx,
                        to,
                        direction.to_occurrence.as_deref(),
                        context,
                        axis.direction,
                        &format!("direction {number}, the object to pattern to"),
                    )?;
                    let offset = direction
                        .offset
                        .map(|id| ctx.param(id))
                        .transpose()?
                        .unwrap_or(0.0);
                    to_object_step(end - start, offset, q, direction.symmetric)
                        .map_err(|e| format!("direction {number}: {e}"))?
                }
                // Not reached: check_distance_types refuses it.
                _ => return Err(format!("direction {} has no distance", number + 1)),
            };
            directions.push(Run {
                direction: axis.direction,
                spacing: step,
                along: positions(q, direction.symmetric),
                steps,
            });
        }
        let two_sided = self.layout == RectangularLayout::TwoSided;
        let (along1, along2, along3) = (
            &directions[0].along,
            &directions[1].along,
            &directions[2].along,
        );
        let count = if two_sided {
            along1.len() + along2.len() - 1
        } else {
            along1.len() * along2.len() * along3.len()
        };
        if count > MAX_ELEMENTS as usize {
            return Err(format!(
                "the pattern has {count} elements, at most {MAX_ELEMENTS} are allowed"
            ));
        }
        // Each element's steps along the directions (whole steps:
        // `positions` gives integers).
        let mut steps: Vec<[i32; 3]> = Vec::with_capacity(count);
        if two_sided {
            // Two runs from the original (mitcad#3209): direction 1's
            // elements, then direction 2's after its original, which the
            // runs share; no copy at a combination of the two.
            steps.extend(along1.iter().map(|i| [*i as i32, 0, 0]));
            steps.extend(along2.iter().skip(1).map(|j| [0, *j as i32, 0]));
        } else {
            for k in along3 {
                for j in along2 {
                    for i in along1 {
                        steps.push([*i as i32, *j as i32, *k as i32]);
                    }
                }
            }
        }
        // Where each element goes: along each direction by its spacing and
        // Distance Step, or a copy placed by hand at its even place, its
        // offsets added and turned by its angle (mitcad#5440).
        let overrides = super::pattern_steps::overrides_by_cell(&self.overrides);
        let normal = super::pattern_steps::turn_normal(
            directions[0].direction,
            self.direction2.as_ref().map(|_| directions[1].direction),
        );
        let mut anchor = super::pattern_steps::Anchor::new();
        let mut all = Vec::with_capacity(count);
        let mut overridden = Vec::with_capacity(count);
        for cell in &steps {
            let over = overrides.get(cell).copied();
            let mut at = [0.0; 3];
            for (run, k) in directions.iter().zip(cell) {
                let k = f64::from(*k);
                at = match over {
                    // Even spacing, worked out as before increments were.
                    None if run.steps.distance == 0.0 => {
                        add(at, scaled(scaled(run.direction, run.spacing), k))
                    }
                    None => add(
                        at,
                        scaled(
                            run.direction,
                            super::pattern_steps::stepped_position(
                                k,
                                run.spacing,
                                run.steps.distance,
                            ),
                        ),
                    ),
                    Some(_) => add(at, scaled(run.direction, k * run.spacing)),
                };
            }
            let mut transform = Transform::translation(at);
            if let Some(over) = over {
                for (run, offset) in directions.iter().zip(&over.offsets) {
                    at = super::pattern_steps::offset_along(at, run.direction, ctx.param(*offset)?);
                }
                transform = Transform::translation(at);
                if let Some(angle) = over.angle {
                    let angle = ctx.param(angle)?;
                    let place = anchor.get(ctx, &self.objects)?;
                    transform = super::pattern_steps::turned(transform, place, normal, angle)?;
                }
            }
            all.push(transform);
            overridden.push(over.is_some());
        }
        // The Boundary leaves out the copies whose place lies outside it.
        let suppressed: BTreeSet<u32> = self.suppressed_elements.iter().copied().collect();
        let outside = match &self.boundary {
            Some(boundary) => Some(super::pattern_steps::outside(
                ctx,
                boundary,
                &self.objects,
                &mut anchor,
                &all,
            )?),
            None => None,
        };
        // Scaling across the pattern only (mitcad#5710): in the plane of
        // the first two directions as resolved, a third one's layers too.
        let plane = match self.size_step_mode {
            SizeStepMode::Uniform => None,
            SizeStepMode::InPlane => Some(in_plane_normal(
                directions[0].direction,
                directions[1].direction,
            )?),
        };
        let stepping = Stepping {
            steps: directions.into_iter().map(|run| run.steps).collect(),
            cells: steps,
            overridden,
        };
        let cells = self.cells(ctx)?;
        stepped_elements(
            ctx,
            &self.objects,
            &self.scale_spec(),
            all,
            &stepping,
            plane,
            suppressed,
            outside,
            &cells,
        )
    }
}

/// The unit normal of the plane of two pattern directions a Size per Step
/// scales across (mitcad#5710); refused where they are parallel (or one
/// has no length).
fn in_plane_normal(first: [f64; 3], second: [f64; 3]) -> Result<[f64; 3], String> {
    use mitcad_vec3::norm;
    let n = cross(first, second);
    let length = norm(n);
    // Sine of the angle between them: below about 0.06° they are parallel.
    let least = 1e-3 * norm(first) * norm(second);
    if length.is_finite() && length > least && least > 0.0 {
        Ok(scaled(n, 1.0 / length))
    } else {
        Err(IN_PLANE_PARALLEL.to_owned())
    }
}

/// The turns about one axis of a circular pattern, element 0 the identity.
/// A pattern of components' axis may be picked on another occurrence
/// (`occurrence`, carried through `context`, mitcad#3111). `steps`: its
/// increments (mitcad#5440); an angle of 0 is taken where the parameter
/// steps alone place the copies of `objects` (mitcad#5891,
/// [`placed_by_steps`]).
#[allow(clippy::too_many_arguments)]
fn turns<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    axis: &GeomRef,
    occurrence: Option<&super::OccurrencePath>,
    context: Option<&super::OccurrencePath>,
    quantity_param: ParamId,
    angle_param: ParamId,
    symmetric: bool,
    (objects, steps): (&PatternObjects, Steps),
) -> Result<Turns, String> {
    let q = quantity(&ctx.param_name(quantity_param), ctx.param(quantity_param)?)?;
    let angle = ctx.param(angle_param)?;
    let by_steps = placed_by_steps(objects, steps.distance, &steps.params);
    if !angle.is_finite() || (q > 1 && angle == 0.0 && !by_steps) {
        return Err(format!("{} must not be zero", ctx.param_name(angle_param)));
    }
    let full = (angle.abs() - std::f64::consts::TAU).abs() <= 1e-9;
    let step = if full {
        angle / f64::from(q)
    } else if q > 1 {
        angle / f64::from(q - 1)
    } else {
        0.0
    };
    let axis = super::component_pattern::axis_at(ctx, axis, occurrence, context)?;
    Ok(Turns {
        origin: axis.origin,
        direction: axis.direction,
        step,
        along: positions(q, symmetric && !full),
        steps,
    })
}

/// The turns about one axis of a circular pattern: the axis, the angle
/// from copy to copy, the positions ([`positions`]) and the increments
/// (mitcad#5440).
struct Turns {
    origin: [f64; 3],
    direction: [f64; 3],
    step: f64,
    along: Vec<f64>,
    steps: Steps,
}

impl Turns {
    /// The turn of copy `i` (its position), by its Angle Step, or at its
    /// even angle plus `extra` for a copy placed by hand.
    fn at(&self, i: f64, extra: Option<f64>) -> Transform {
        let angle = match extra {
            // Even spacing, worked out as before increments were.
            None if self.steps.distance == 0.0 => i * self.step,
            None => super::pattern_steps::stepped_position(i, self.step, self.steps.distance),
            Some(extra) => i * self.step + extra,
        };
        Transform::rotation(self.origin, self.direction, angle).expect("a unit axis direction")
    }
}

impl CircularPatternDef {
    fn elements<K: Kernel>(&self, ctx: &mut EvalContext<'_, K>) -> Result<Elements, String> {
        let steps = super::pattern_steps::read_steps(
            ctx,
            self.angle_step,
            self.size_step,
            &self.param_steps,
        )?;
        let first = turns(
            ctx,
            &self.axis,
            self.axis_occurrence.as_ref(),
            self.context.as_ref(),
            self.quantity,
            self.angle,
            self.symmetric,
            (&self.objects, steps),
        )?;
        let second = match &self.axis2 {
            None => None,
            Some(axis2) => {
                let steps = super::pattern_steps::read_steps(
                    ctx,
                    axis2.angle_step,
                    axis2.size_step,
                    &axis2.param_steps,
                )
                .map_err(|e| format!("axis 2: {e}"))?;
                let second = turns(
                    ctx,
                    &axis2.axis,
                    axis2.occurrence.as_ref(),
                    self.context.as_ref(),
                    axis2.quantity,
                    axis2.angle,
                    axis2.symmetric,
                    (&self.objects, steps),
                )
                .map_err(|e| format!("axis 2: {e}"))?;
                let count = first.along.len() * second.along.len();
                if count > MAX_ELEMENTS as usize {
                    return Err(format!(
                        "the pattern has {count} elements, at most {MAX_ELEMENTS} are allowed"
                    ));
                }
                Some(second)
            }
        };
        // A second axis (mitcad#1588): every turn about the first axis turned
        // again about the second, the first axis's elements first. A copy
        // placed by hand (mitcad#5440) turns by its even angles plus its
        // own, then about its place by its angle.
        let overrides = super::pattern_steps::overrides_by_cell(&self.overrides);
        let mut anchor = super::pattern_steps::Anchor::new();
        let outer_along = second.as_ref().map_or(vec![0.0], |s| s.along.clone());
        let mut all = Vec::with_capacity(first.along.len() * outer_along.len());
        let mut cells = Vec::with_capacity(all.capacity());
        let mut overridden = Vec::with_capacity(all.capacity());
        for j in &outer_along {
            for i in &first.along {
                // (Whole steps: `positions` gives integers.)
                let cell = [*i as i32, *j as i32, 0];
                let over = overrides.get(&cell).copied();
                let mut extra = |n: usize| -> Result<Option<f64>, String> {
                    match over {
                        None => Ok(None),
                        Some(over) => Ok(Some(match over.angles.get(n) {
                            Some(id) => ctx.param(*id)?,
                            None => 0.0,
                        })),
                    }
                };
                let inner = first.at(*i, extra(0)?);
                let mut transform = match &second {
                    None => inner,
                    Some(second) => second.at(*j, extra(1)?).after(&inner),
                };
                if let Some(angle) = over.and_then(|o| o.angle) {
                    let angle = ctx.param(angle)?;
                    let place = anchor.get(ctx, &self.objects)?;
                    transform =
                        super::pattern_steps::turned(transform, place, first.direction, angle)?;
                }
                all.push(transform);
                cells.push(cell);
                overridden.push(over.is_some());
            }
        }
        let mut steps = vec![first.steps];
        if let Some(second) = second {
            steps.push(second.steps);
        }
        let stepping = Stepping {
            steps,
            cells,
            overridden,
        };
        let left_out: BTreeSet<u32> = self.suppressed_elements.iter().copied().collect();
        let named = self.cells(ctx)?;
        stepped_elements(
            ctx,
            &self.objects,
            &self.scale_spec(),
            all,
            &stepping,
            None,
            left_out,
            None,
            &named,
        )
    }
}

/// The transform taking the element at arc length `from` of a path to the
/// one at `to`: before the start and past the end the path goes on
/// straight or around the circle.
fn path_transform(curve: &PathCurve, from: f64, to: f64, along_path: bool) -> Transform {
    match curve {
        PathCurve::Arc {
            center,
            x,
            y,
            radius,
            ..
        } if along_path => Transform::rotation(*center, cross(*x, *y), (to - from) / radius)
            .expect("a unit normal"),
        _ => Transform::translation(sub(curve.point(to), curve.point(from))),
    }
}

/// The transform taking the element at arc length `from` of a chain of
/// curves to the one at `to` (mitcad#464): moved along, and with
/// `along_path` turned about the sketch's normal as the path's tangent
/// turns.
fn chain_transform(chain: &PathChain, from: f64, to: f64, along_path: bool) -> Transform {
    let (p0, t0) = chain.at(from);
    let (p1, t1) = chain.at(to);
    let shift = Transform::translation(sub(p1, p0));
    if !along_path {
        return shift;
    }
    let angle = dot(cross(t0, t1), chain.normal).atan2(dot(t0, t1));
    shift.after(&Transform::rotation(p0, chain.normal, angle).expect("a unit normal"))
}

/// The rotation about `pivot` that turns a chain's tangent `t0` at arc
/// length `s0` onto `t1` at `s1` (the arc lengths and tangents given as
/// pairs): the shortest turn between them, and where they are opposite
/// (within a micro-radian: copies coming back along the other straight
/// run of a rounded outline, mitcad#3419) the half turn about the axis
/// the chain turns about between the two (the normal of an outline lying
/// in a plane), not about an axis taken from the design's axes, which
/// turned the copies out of the outline's plane where it is not parallel
/// to XY.
fn path_turn(
    chain: &super::intersection_curve::CurveChain,
    pivot: [f64; 3],
    (s0, t0): (f64, [f64; 3]),
    (s1, t1): (f64, [f64; 3]),
) -> Transform {
    let axis = cross(t0, t1);
    if dot(t0, t1) < 0.0 && mitcad_vec3::norm(axis) <= 1e-6 {
        let turn = turn_axis(chain, s0, s1, t0);
        let angle = dot(axis, turn).atan2(dot(t0, t1));
        return Transform::rotation(pivot, turn, angle).expect("a unit axis");
    }
    super::intersection_curve::turned(pivot, t0, t1)
}

/// The unit axis a chain turns about from its tangent `t0` at arc length
/// `s0` on to arc length `s1`: from its tangents at 15 points between,
/// the one turned farthest from `t0` (crossed with it), so at right angles
/// to `t0`; any such axis where the chain does not turn in between.
fn turn_axis(
    chain: &super::intersection_curve::CurveChain,
    s0: f64,
    s1: f64,
    t0: [f64; 3],
) -> [f64; 3] {
    const SAMPLES: u32 = 16;
    let mut best = ([0.0; 3], 0.0);
    for k in 1..SAMPLES {
        let (_, t) = chain.at(s0 + (s1 - s0) * f64::from(k) / f64::from(SAMPLES));
        let axis = cross(t0, t);
        let size = mitcad_vec3::norm(axis);
        if size > best.1 {
            best = (axis, size);
        }
    }
    if best.1 > 1e-9 {
        scaled(best.0, 1.0 / best.1)
    } else {
        mitcad_model_base::internal::transform::perpendicular(t0)
    }
}

/// Where a path pattern's copies run along its path (mitcad#3419), as its
/// preview reports it (`path_run`) for the panel: the path's point at
/// Start Point, from which every element is measured (the original keeps
/// its place; each copy is the original moved, and with Path Direction
/// turned, as that point moves along the path), the way the copies go
/// from there, each element's point on the path and where the path first
/// bends. A run that ends before the bend moves its copies in a straight
/// row, beside the path where the original is beside it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PathRun {
    /// The path's point at Start Point.
    pub start: [f64; 3],
    /// The unit tangent there the way the copies go: along the path, against
    /// it with Flip.
    pub direction: [f64; 3],
    /// Start Point as the length along the path from its start (mm).
    pub start_length: f64,
    /// The path's length (mm).
    pub length: f64,
    /// Whether the path closes on itself: the run goes round it again.
    pub closed: bool,
    /// The path's point of each element, by number as the preview's
    /// `elements` (element 0 at `start`): where the element's transform
    /// takes `start`.
    pub points: Vec<[f64; 3]>,
    /// The point of the element farthest the run's way (`start` where
    /// there is no copy).
    pub end: [f64; 3],
    /// A symmetric run's other end: the point of the element farthest
    /// against `direction`; none where no element goes back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back: Option<[f64; 3]>,
    /// Where the path first turns from `direction`, going the run's way
    /// from `start`; none where it goes on straight to its end (or round a
    /// closed path).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bend: Option<PathBend>,
}

/// Where a path first bends after a run's start ([`PathRun::bend`]).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PathBend {
    /// The length along the path from the run's start (mm).
    pub distance: f64,
    pub point: [f64; 3],
}

/// The turn of a path's tangent (radians) from which it counts as bent:
/// a tenth of a degree, so that a fillet's start is found within a few
/// micrometres and a straight edge stored as a spline stays straight.
const BEND_ANGLE: f64 = 0.1 * std::f64::consts::PI / 180.0;

/// A path pattern's [`PathRun`] on a path given by its point and unit
/// tangent at an arc length (`at`, going on past its ends as the pattern
/// does), from arc length `s0` with the elements `offsets` along it (signed
/// arc lengths), which go the way of `sign` (1 along the path, -1 against
/// it) where they are not 0.
fn path_run(
    at: &dyn Fn(f64) -> ([f64; 3], [f64; 3]),
    length: f64,
    closed: bool,
    s0: f64,
    sign: f64,
    offsets: &[f64],
) -> PathRun {
    // The way the copies go: a negative distance goes back as Flip does.
    let way = offsets
        .iter()
        .find(|d| **d != 0.0)
        .map_or(sign, |d| d.signum());
    let (start, tangent) = at(s0);
    let ahead = offsets
        .iter()
        .copied()
        .fold(0.0, |far, d| if d * way > far * way { d } else { far });
    let behind = offsets
        .iter()
        .copied()
        .fold(0.0, |far, d| if d * way < far * way { d } else { far });
    PathRun {
        start,
        direction: scaled(tangent, way),
        start_length: s0,
        length,
        closed,
        points: offsets.iter().map(|d| at(s0 + d).0).collect(),
        end: at(s0 + ahead).0,
        back: (behind != 0.0).then(|| at(s0 + behind).0),
        bend: first_bend(at, length, closed, s0, way),
    }
}

/// Where the path first turns more than [`BEND_ANGLE`] from its tangent
/// at arc length `s0`, going forwards (`sign` 1) or backwards from there:
/// within one round of a closed path, up to the end of an open one.
/// Sampled 512 times over that reach, the turn's start then halved down.
fn first_bend(
    at: &dyn Fn(f64) -> ([f64; 3], [f64; 3]),
    length: f64,
    closed: bool,
    s0: f64,
    sign: f64,
) -> Option<PathBend> {
    const SAMPLES: u32 = 512;
    let reach = if closed {
        length
    } else if sign > 0.0 {
        length - s0
    } else {
        s0
    };
    if !reach.is_finite() || reach <= 0.0 {
        return None;
    }
    let (_, t0) = at(s0);
    let turned = |d: f64| {
        let (_, t) = at(s0 + sign * d);
        mitcad_vec3::norm(cross(t0, t)).atan2(dot(t0, t)) > BEND_ANGLE
    };
    let h = reach / f64::from(SAMPLES);
    let mut before = 0.0;
    for k in 1..=SAMPLES {
        let d = h * f64::from(k);
        if turned(d) {
            let (mut a, mut b) = (before, d);
            for _ in 0..60 {
                let m = 0.5 * (a + b);
                if turned(m) {
                    b = m;
                } else {
                    a = m;
                }
            }
            return Some(PathBend {
                distance: b,
                point: at(s0 + sign * b).0,
            });
        }
        before = d;
    }
    None
}

/// The error of a path on a sketch a replaced component had and its
/// replacement does not (`PathRef::is_replaced`, mitcad#6580), in words.
const MISSING_PATH: &str = "its path is on a sketch of a replaced component that the replacement does not have; give it another path";

impl PathPatternDef {
    fn elements<K: Kernel>(&self, ctx: &mut EvalContext<'_, K>) -> Result<Elements, String> {
        if self.path_occurrence.is_some() && self.path.is_replaced() {
            return Err(MISSING_PATH.to_owned());
        }
        let q = quantity(&ctx.param_name(self.quantity), ctx.param(self.quantity)?)?;
        let distance = ctx.param(self.distance)?;
        if !distance.is_finite() || (q > 1 && distance == 0.0) {
            return Err(format!(
                "{} must not be zero",
                ctx.param_name(self.distance)
            ));
        }
        let sign = if self.flip { -1.0 } else { 1.0 };
        check_path_distance_type(self.distance_type)?;
        let step = sign * step(self.distance_type, distance, q);
        // Its increments (mitcad#5440): a Distance Step lengthens or
        // shortens each gap after the first along the path.
        let steps = super::pattern_steps::read_steps(
            ctx,
            self.distance_step,
            self.size_step,
            &self.param_steps,
        )?;
        let along = positions(q, self.symmetric);
        let offsets: Vec<f64> = along
            .iter()
            .map(|i| {
                if steps.distance == 0.0 {
                    i * step
                } else {
                    super::pattern_steps::stepped_position(*i, step, steps.distance)
                }
            })
            .collect();
        let all: Vec<Transform> = if let PathRef::SketchCurves {
            sketch,
            curves,
            reversed,
        } = &self.path
        {
            // Along a chain of lines and arcs (mitcad#464), the other way
            // when reversed (mitcad#1550).
            let chain = PathChain::of_sketch(ctx, *sketch, curves, *reversed)?;
            let s0 = match self.start_point {
                Some(p) => chain.nearest(p),
                None => self.start * chain.length(),
            };
            ctx.path_run = Some(path_run(
                &|s| chain.at(s),
                chain.length(),
                chain.closed(),
                s0,
                sign,
                &offsets,
            ));
            offsets
                .iter()
                .map(|d| chain_transform(&chain, s0, s0 + d, self.along_path))
                .collect()
        } else if let Some(curve) = match &self.path {
            // Along an Intersection Curve (mitcad#1405), a 3D sketch's
            // curves (mitcad#1550) or a body's edges (mitcad#2105): moved
            // along it, and along the path turned as its tangent turns.
            // (In several runs apart it is no path, mitcad#6788.)
            PathRef::FeatureCurve(feature) => {
                let curve = ctx.feature_curve(*feature)?;
                super::intersection_curve::check_continuous(&curve, &ctx.feature_name(*feature))?;
                Some(curve)
            }
            PathRef::Spatial(path) => Some(std::sync::Arc::new(path.resolve(ctx)?)),
            PathRef::Edges {
                body,
                edges,
                openings,
            } => Some(std::sync::Arc::new(edge_path(
                ctx,
                *body,
                edges,
                openings,
                self.tangent_chain,
            )?)),
            _ => None,
        } {
            let chain = super::intersection_curve::CurveChain::new(&curve)?;
            let s0 = match self.start_point {
                Some(p) => chain.nearest(p),
                None => self.start * chain.length(),
            };
            ctx.path_run = Some(path_run(
                &|s| chain.at(s),
                chain.length(),
                chain.closed(),
                s0,
                sign,
                &offsets,
            ));
            let (p0, t0) = chain.at(s0);
            offsets
                .iter()
                .map(|d| {
                    let (p1, t1) = chain.at(s0 + d);
                    let shift = Transform::translation(sub(p1, p0));
                    if self.along_path {
                        shift.after(&path_turn(&chain, p0, (s0, t0), (s0 + d, t1)))
                    } else {
                        shift
                    }
                })
                .collect()
        } else {
            let curve = path_curve(ctx, &self.path)?;
            let s0 = match self.start_point {
                Some(p) => curve.nearest(p),
                None => self.start * curve.length(),
            };
            // A whole circle goes round again.
            let closed = matches!(curve, PathCurve::Arc { sweep, .. }
                if sweep >= std::f64::consts::TAU - 1e-9);
            ctx.path_run = Some(path_run(
                &|s| (curve.point(s), curve.tangent(s)),
                curve.length(),
                closed,
                s0,
                sign,
                &offsets,
            ));
            offsets
                .iter()
                .map(|d| path_transform(&curve, s0, s0 + d, self.along_path))
                .collect()
        };
        // A sketch path picked on another occurrence (a pattern of
        // components, mitcad#3111): its sketch's curves are in that
        // component's coordinates; the elements are carried into this one.
        let all = super::component_pattern::carried(
            ctx,
            all,
            self.path_occurrence.as_ref(),
            self.context.as_ref(),
        )?;
        let stepping = Stepping {
            overridden: vec![false; along.len()],
            cells: along.iter().map(|i| [*i as i32, 0, 0]).collect(),
            steps: vec![steps],
        };
        let left_out: BTreeSet<u32> = self.suppressed_elements.iter().copied().collect();
        let cells = self.cells(ctx)?;
        stepped_elements(
            ctx,
            &self.objects,
            &self.scale_spec(),
            all,
            &stepping,
            None,
            left_out,
            None,
            &cells,
        )
    }
}

/// The curves of a path of a body's edges in order along it (mitcad#2105):
/// the listed edges, with `tangent_chain` also every edge joined to one of
/// them through smooth joints ([`tangent_chained`]), joined end to end as
/// a sweep's path of edges is, free edges of `openings` too (mitcad#2820).
fn edge_path<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
    edges: &[EdgeName],
    openings: &[super::sheet_edges::OpeningEdgesRef],
    tangent_chain: bool,
) -> Result<Vec<crate::sweeps::PathCurve>, String> {
    let shape = ctx.body(body)?;
    let edges = if tangent_chain && !edges.is_empty() {
        tangent_chained(ctx, (body, &shape), edges)?
    } else {
        edges.to_vec()
    };
    super::path::resolve_edges_on(ctx, body, &shape, &edges, openings)
}

/// The listed edges and, after them, the other edges of each one's tangent
/// chain (the edges a fillet with a tangent chain rounds together:
/// [`Kernel::tangent_chains`]), each once. A listed edge that a change
/// renamed is found by its new name; it stays listed by its stored name,
/// which the path then finds again.
fn tangent_chained<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    (body, shape): (BodyUid, &K::Shape),
    edges: &[EdgeName],
) -> Result<Vec<EdgeName>, String> {
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let mut found = Vec::with_capacity(edges.len());
    for edge in edges {
        let now =
            super::renamed::edge_for(ctx, (body, shape), edge).map_err(|e| format!("path: {e}"))?;
        taken.insert(edge.to_string());
        taken.insert(now.to_string());
        found.push(now.to_string());
    }
    let chains = ctx
        .kernel
        .tangent_chains(shape, false)
        .map_err(|e| format!("path: {e}"))?;
    let mut out = edges.to_vec();
    for name in &found {
        let Some(chain) = chains.iter().find(|chain| chain.contains(name)) else {
            continue;
        };
        for other in chain {
            if taken.insert(other.clone()) {
                out.push(
                    other
                        .parse::<EdgeName>()
                        .map_err(|e| format!("path: {other}: {e}"))?,
                );
            }
        }
    }
    Ok(out)
}

/// How a pattern's or mirror's copies of bodies join bodies (`combine`,
/// `combine_any`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Combine {
    /// Each copy is a new body.
    No,
    /// A copy joins the body it is a copy of where they touch (`combine`).
    Own,
    /// A copy joins every body of the pattern it touches (`combine_any`,
    /// mitcad#1006): the patterned bodies and the copies before it that
    /// stayed bodies of their own ([`join_any`]), as FreeCAD fuses the
    /// copies of a Body's whole shape with whatever they reach.
    Any,
}

impl Combine {
    /// From a definition's `combine` and `combine_any`.
    pub(crate) fn of(combine: bool, any: bool) -> Self {
        match (combine, any) {
            (false, _) => Self::No,
            (true, false) => Self::Own,
            (true, true) => Self::Any,
        }
    }

    /// Whether copies join bodies at all.
    fn joins(self) -> bool {
        self != Self::No
    }
}

/// Places copies of the objects at the elements: the evaluation shared by
/// patterns and mirrors. `combine` joins copies of bodies to their
/// originals when they touch (a mirror's `combine`), or to every body of
/// the pattern they touch ([`Combine::Any`]). `scaling`: the
/// pattern's scale, for the copies of the copies patterns among the
/// features make ([`Scaling`]; the elements are scaled for the originals'
/// own copies). `skipped`: the copies of features not made, by their
/// numbers (`skipped_copies`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn repeat<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    objects: &PatternObjects,
    compute: ComputeOption,
    original_bodies: bool,
    elements: &[Element],
    combine: Combine,
    scaling: Option<&Scaling>,
    skipped: &[u32],
) -> Result<FeatureOutput<K::Shape>, String> {
    repeat_inner_elements(
        ctx,
        objects,
        compute,
        original_bodies,
        elements,
        combine,
        scaling,
        skipped,
        &[],
    )
}

/// [`repeat`] with `inner`: of each pattern or mirror among the features,
/// only the copies its elements of these numbers placed (a path pattern's
/// `inner_elements`, mitcad#2710); all where empty.
#[allow(clippy::too_many_arguments)]
fn repeat_inner_elements<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    objects: &PatternObjects,
    compute: ComputeOption,
    original_bodies: bool,
    elements: &[Element],
    combine: Combine,
    scaling: Option<&Scaling>,
    skipped: &[u32],
    inner: &[u32],
) -> Result<FeatureOutput<K::Shape>, String> {
    let instance = |uid: FeatureUid, element: &Element| element.instance(uid);
    match objects {
        PatternObjects::Components { .. } => Err("components require Pattern at Points".to_owned()),
        PatternObjects::Bodies { bodies } if combine == Combine::Any => {
            repeat_bodies_joining_any(ctx, bodies, elements, skipped)
        }
        PatternObjects::Bodies { bodies } => {
            let combine = combine.joins();
            let mut changes = Vec::new();
            let mut sheets = std::collections::BTreeMap::new();
            // Each copy's body (mitcad#3103): its material and appearance.
            let mut made_from = std::collections::BTreeMap::new();
            let count = bodies.len() as u32;
            // Skipped copies (mitcad#547): their numbers are the elements'.
            // Taken out first, so that a later copy on a skipped copy's
            // place is made (mitcad#1832).
            let made: Vec<Element> = elements
                .iter()
                .filter(|e| !skipped.contains(&e.index))
                .copied()
                .collect();
            for (j, body) in bodies.iter().enumerate() {
                let shape = ctx.body(*body)?;
                if combine {
                    // Copies of a mesh body are not joined (mitcad#399).
                    ctx.require_surfaces(*body, &shape)?;
                }
                // Copies of a sheet metal body are sheets (mitcad#1450).
                let sheet = crate::sheet::body_copy::source(ctx, *body);
                let mut merged = None;
                let mut merged_sheet = None;
                // Whether the body joined to its copies so far is a sheet:
                // a scaled copy joined to it makes it an ordinary solid
                // (mitcad#1462).
                let mut joinable = sheet.is_some();
                let mut pending = Vec::new();
                // Copies joined to the body that add nothing to it are left
                // out (mitcad#1588).
                let left_out = if combine && leaves_out_coincident(ctx) {
                    coincident_copies(ctx, &shape, &made)
                } else {
                    Vec::new()
                };
                for element in made.iter().filter(|e| !left_out.contains(&e.index)) {
                    let copy = body_copy(
                        ctx,
                        &shape,
                        &element.transform,
                        instance(ctx.uid, element),
                        combine,
                    )?;
                    let uid = BodyUid::new(ctx.uid, (element.index - 1) * count + j as u32);
                    let image = sheet
                        .as_ref()
                        .filter(|_| element.transform.is_orthogonal())
                        .map(|s| {
                            let copies = [instance(ctx.uid, element)];
                            crate::sheet::body_copy::image(s, &element.transform, uid, &copies)
                        });
                    if combine {
                        let target = merged.as_ref().unwrap_or(&shape);
                        let result = combined(ctx, target, &copy)?;
                        // A copy that touches the original joins it; one
                        // that does not stays a body of its own.
                        let joined = result.pieces.into_iter().find(|p| !p.sources.is_empty());
                        match (
                            joined.filter(|_| result.touched[0]),
                            image.as_ref().filter(|_| joinable),
                        ) {
                            // The two sheets merged into one (mitcad#1450).
                            (Some(piece), Some(image)) => {
                                let current = merged_sheet
                                    .as_ref()
                                    .or(sheet.as_ref())
                                    .expect("a sheet with its image");
                                let key =
                                    crate::sheet::body_copy::copy_key(*body, &[], element.index);
                                let (state, rebuilt) = crate::sheet::body_copy::joined(
                                    ctx,
                                    current,
                                    image,
                                    &key,
                                    &piece.shape,
                                )
                                .map_err(|e| {
                                    format!("sheet {body} cannot be joined to its copy: {e}")
                                })?;
                                merged = Some(rebuilt);
                                merged_sheet = Some(state);
                                continue;
                            }
                            (Some(piece), None) => {
                                if joinable {
                                    joinable = false;
                                    merged_sheet = None;
                                    pending.push((
                                        vec![*body],
                                        "it is joined to a scaled copy of it (scaling changes \
                                         the sheet's thickness)"
                                            .to_owned(),
                                    ));
                                }
                                merged = Some(piece.shape);
                                continue;
                            }
                            (None, Some(_)) => {
                                return Err(format!(
                                    "the copy of sheet {body} does not touch it: a sheet is \
                                     joined to its copy where coplanar panels or coaxial bends \
                                     meet at a seam"
                                ));
                            }
                            (None, None) => {}
                        }
                    }
                    match image {
                        Some(image) => {
                            sheets.insert(uid, crate::sheet::SheetChange::Set(image));
                        }
                        // A scaled copy of a sheet (mitcad#1462).
                        None if sheet.is_some() => crate::sheet::body_copy::scaled(ctx, *body),
                        None => {}
                    }
                    made_from.insert(uid, *body);
                    changes.push(BodyChange::Set(uid, copy));
                }
                if let Some(merged) = merged {
                    // A sheet a scaled copy joined is one again where the
                    // sheet-domain adapter re-derives it (mitcad#1462).
                    let mut derived =
                        crate::sheet::body_copy::settle(ctx, pending, &[(*body, &merged)]);
                    if let Some(state) = derived.remove(body) {
                        merged_sheet = Some(state);
                    }
                    changes.push(BodyChange::Set(*body, merged));
                }
                if let Some(state) = merged_sheet {
                    sheets.insert(*body, crate::sheet::SheetChange::Set(state));
                }
            }
            Ok(FeatureOutput {
                changes,
                sheets,
                made_from,
                ..FeatureOutput::default()
            })
        }
        PatternObjects::Features { features } => {
            let mut set = BodySet::new(ctx.bodies());
            let mut places: Vec<Placed> = Vec::new();
            // A table pattern's rows leave out features whose suppression
            // conditions hold with their values (mitcad#2691).
            let rows = ctx.table_rows.clone();
            for uid in features {
                // One the design suppresses and no row builds: no copies
                // (a suppressed pattern has no elements to place by).
                if let Some(rows) = &rows
                    && rows.builds_nowhere(*uid)
                    && ctx.feature_entry(*uid).is_ok_and(|e| e.suppressed)
                {
                    continue;
                }
                // One element of a pattern or mirror among them
                // (mitcad#2710): the copies its other elements placed are
                // left out; an element it does not have is refused.
                let chosen = !inner.is_empty() && repeated(&ctx.feature_entry(*uid)?.def).is_some();
                if chosen {
                    // A mirror stored before its elements were kept has two.
                    let count = match ctx.feature_elements(*uid)?.len() {
                        0 => 2,
                        n => n,
                    };
                    if let Some(missing) = inner.iter().find(|n| **n as usize >= count) {
                        return Err(format!(
                            "the pattern it copies has {count} elements: there is no element \
                             {missing}"
                        ));
                    }
                }
                for place in originals(ctx, *uid, 0)? {
                    if chosen && !inner.contains(&element_of(&place, *uid)) {
                        continue;
                    }
                    // A feature at the same place twice (a mirror of a
                    // feature and of a pattern whose original it is) is
                    // copied once: the second copy would reach nothing.
                    if !places.contains(&place) {
                        places.push(place);
                    }
                }
            }
            // The copies go in timeline order, whatever the order of
            // `features` (mitcad#4910): a copy where the timeline made it,
            // at the latest of its feature and the patterns that put it
            // there. A cut picked before the join it cuts into cuts the
            // join's copy, as the two features did, instead of reaching
            // nothing before that copy is there.
            {
                let timeline = &ctx.env.features;
                let position = |uid: FeatureUid| timeline.iter().position(|f| f.uid == uid);
                places.sort_by_key(|p| place_features(p).filter_map(position).max());
            }
            // Copies of a pattern's copies that step parameters
            // (mitcad#5454) are built with their values, as that pattern
            // built them: Adjust rebuilds each tool in its place, whatever
            // the Compute Option. So are the holes a Size per Step builds
            // again with their diameters scaled (mitcad#5626).
            // And threads on copies of another size, cut again at the size
            // each takes: Optimized would copy the thread's faces scaled
            // (mitcad#6741).
            let compute = if places.iter().any(|p| !p.values.is_empty())
                || rebuilds_scaled(ctx, &places)
                || (compute == ComputeOption::Optimized && rethreads_scaled(ctx, &places, elements))
            {
                ComputeOption::Adjust
            } else {
                compute
            };
            if let Some(rows) = &rows {
                places.retain(|p| !place_features(p).any(|f| rows.builds_nowhere(f)));
                if places.is_empty() {
                    return Ok(FeatureOutput::default());
                }
                // Sheet features are repeated at every element at once.
                let partly = |p: &Placed| {
                    elements
                        .iter()
                        .any(|e| place_features(p).any(|f| rows.leaves_out(e.index, f)))
                };
                let sheet = |p: &Placed| {
                    ctx.feature_entry(p.feature)
                        .is_ok_and(|e| changes_sheet(&e.def) || makes_sheets(&e.def))
                        || crate::sheet::replay::kept_as_change(ctx, p.feature, None)
                };
                if places.iter().any(|p| partly(p) && sheet(p)) {
                    return Err(format!(
                        "{UNSUPPORTED}rows that leave out copies of sheet metal features"
                    ));
                }
            }
            // Sheet features are repeated by the pattern's elements: not
            // the copies of an inner pattern's copies scaled about their
            // own centres (mitcad#539).
            if scaling.is_some()
                && places.iter().any(|p| !p.steps.is_empty())
                && places.iter().any(|p| {
                    ctx.feature_entry(p.feature)
                        .is_ok_and(|e| changes_sheet(&e.def) || makes_sheets(&e.def))
                })
            {
                return Err(format!(
                    "{UNSUPPORTED}scaled copies of patterns of sheet features"
                ));
            }
            // Copies of faces that made new sheet bodies are new sheet
            // bodies (mitcad#280).
            if places.iter().all(|p| {
                ctx.feature_entry(p.feature)
                    .is_ok_and(|e| makes_sheets(&e.def))
            }) {
                let mut copies = Vec::new();
                for place in &places {
                    let at = place
                        .steps
                        .iter()
                        .fold(Transform::IDENTITY, |done, (t, _)| t.after(&done));
                    for element in elements {
                        copies.push(crate::sheet::replay::Copy {
                            feature: place.feature,
                            transform: element.transform.after(&at),
                            instance: element.instance(ctx.uid),
                        });
                    }
                }
                if let Some(output) = crate::sheet::replay::copy_faces(ctx, &copies)? {
                    return Ok(output);
                }
            }
            // Copies of sheet features on one sheet body are repeated on the
            // sheet, in timeline order (mitcad#242).
            if places.iter().any(|p| {
                ctx.feature_entry(p.feature)
                    .is_ok_and(|e| changes_sheet(&e.def))
                    || crate::sheet::replay::kept_as_change(ctx, p.feature, None)
            }) {
                let timeline = &ctx.env.features;
                let position = |uid: FeatureUid| timeline.iter().position(|f| f.uid == uid);
                let mut ordered: Vec<&Placed> = places.iter().collect();
                ordered.sort_by_key(|p| position(p.feature));
                let mut copies = Vec::new();
                for place in ordered {
                    let at = place
                        .steps
                        .iter()
                        .fold(Transform::IDENTITY, |done, (t, _)| t.after(&done));
                    for element in elements {
                        copies.push(crate::sheet::replay::Copy {
                            feature: place.feature,
                            transform: element.transform.after(&at),
                            instance: element.instance(ctx.uid),
                        });
                    }
                }
                if let Some(output) = crate::sheet::replay::repeat(ctx, &copies)? {
                    return Ok(output);
                }
            }
            // Fillets and chamfers (mitcad#105) go on the copies' edges,
            // after the copies of the features before them.
            let mut dressups = BTreeSet::new();
            for place in &places {
                if is_dressup(&ctx.feature_entry(place.feature)?.def) {
                    dressups.insert(place.feature);
                }
            }
            let mut copied = BTreeSet::new();
            if !dressups.is_empty() {
                let mut nested = |uid: FeatureUid| match ctx.feature_entry(uid) {
                    Ok(entry) => match repeated(&entry.def) {
                        Some((PatternObjects::Features { features }, _)) => features.clone(),
                        _ => Vec::new(),
                    },
                    Err(_) => Vec::new(),
                };
                copied = copied_features(features, &mut nested);
                let timeline = &ctx.env.features;
                let position = |uid: FeatureUid| timeline.iter().position(|f| f.uid == uid);
                places.sort_by_key(|p| position(p.feature));
            }
            // A scaled pattern's copies of an inner pattern's copies scale
            // about their own centres (mitcad#539).
            let mut per_place = match scaling {
                Some(scaling) => scaling.per_place(&places, elements)?,
                None => None,
            };
            // Skipped copies (mitcad#542): by their numbers p + P · e.
            if !skipped.is_empty() {
                let mut own =
                    per_place.unwrap_or_else(|| places.iter().map(|_| elements.to_vec()).collect());
                for (list, place) in own.iter_mut().zip(&places) {
                    list.retain(|e| {
                        let copy = place
                            .index
                            .saturating_add(place.count.saturating_mul(e.index));
                        !skipped.contains(&copy)
                    });
                }
                per_place = Some(own);
            }
            // A table pattern's rows that leave a feature out (mitcad#2691):
            // their copies of it, and of what a pattern among the features
            // left out placed, are not made.
            if let Some(rows) = rows.as_ref().filter(|r| r.leaves_out_some()) {
                let mut own =
                    per_place.unwrap_or_else(|| places.iter().map(|_| elements.to_vec()).collect());
                for (list, place) in own.iter_mut().zip(&places) {
                    list.retain(|e| !place_features(place).any(|f| rows.leaves_out(e.index, f)));
                }
                per_place = Some(own);
            }
            // Copies that add nothing (mitcad#1588): a tool turned onto
            // itself, or two products of a two-axis pattern on one place.
            if leaves_out_coincident(ctx) {
                per_place = without_coincident(ctx, &places, elements, per_place);
            }
            // Patterns of bodies among the features (mitcad#547): their
            // bodies copied at every place.
            let mut leaves = 0;
            for place in &places {
                if body_leaf(ctx, place.feature)?.is_some() {
                    leaves += 1;
                }
            }
            if leaves > 0 {
                if leaves < places.len() {
                    return Err(
                        "patterns of bodies cannot be patterned together with features".to_owned(),
                    );
                }
                let own =
                    per_place.unwrap_or_else(|| places.iter().map(|_| elements.to_vec()).collect());
                return repeat_body_places(ctx, &places, &own, combine);
            }
            let copying = Copying {
                places: &places,
                compute,
                original_bodies,
                copied: &copied,
                dressups: &dressups,
                per_place: per_place.as_deref(),
                left_out: RefCell::new(BTreeSet::new()),
                fits: RefCell::new(BTreeMap::new()),
                checks_voids: checks_voids(ctx, &places),
            };
            // A requested point is an explicit placement, never an optional
            // lattice element: report which target could not replay the group.
            if matches!(
                ctx.feature_entry(ctx.uid)?.def,
                FeatureDef::PatternAtPoints(_)
            ) {
                for element in elements {
                    for place in &places {
                        if !copying.place(ctx, &mut set, place, std::slice::from_ref(element))? {
                            return Err(format!(
                                "target {}: {}",
                                element.index,
                                copying.unreached(ctx, place)
                            ));
                        }
                    }
                }
                return Ok(FeatureOutput {
                    changes: set.changes(),
                    ..FeatureOutput::default()
                });
            }
            // Optimized copies the faces of fillets and chamfers (and the
            // features they round) instead of rounding at each copy. A
            // failure there is the pattern's: the roundings are not worked
            // out copy by copy as the other options do.
            // (Straight cosmetic threads repeated without the features of
            // their faces make no faces to copy but for their ends': put on
            // the faces at their places after it, mitcad#6742, mitcad#6745.)
            let by_place = if compute == ComputeOption::Optimized {
                threads_put_by_place(ctx, &places)?
            } else {
                BTreeSet::new()
            };
            let with_faces: Vec<&Placed> = places
                .iter()
                .filter(|p| !by_place.contains(&p.feature))
                .collect();
            if compute == ComputeOption::Optimized
                && with_faces.iter().any(|p| dressups.contains(&p.feature))
            {
                // The face copy acts only on the bodies the features
                // changed: a scoped cut's copy that would reach another
                // component's body refuses the pattern first, as the other
                // options do, instead of leaving that body uncut
                // (mitcad#2171).
                for place in &places {
                    if is_scoped_cut(ctx, place.feature) {
                        let stored = ctx.feature_tool(place.feature)?;
                        let all = moved_list(ctx, &stored, &place.steps, elements)?;
                        refuse_foreign_copies(ctx, place.feature, &all)?;
                    }
                }
                if super::face_copy::copy_faces(ctx, &mut set, &with_faces, elements)? {
                    for (i, place) in places.iter().enumerate() {
                        if !by_place.contains(&place.feature) {
                            continue;
                        }
                        let own = copying.elements_of(i, elements);
                        if !copying.place(ctx, &mut set, place, own)? && !own.is_empty() {
                            let name = ctx.feature_name(place.feature);
                            let left: Vec<u32> = own.iter().map(|e| e.index).collect();
                            warn_left_out(ctx, &name, false, &left);
                        }
                    }
                    return Ok(FeatureOutput {
                        changes: set.changes(),
                        ..FeatureOutput::default()
                    });
                }
            }
            // A pattern of identical copies of features with fillets or
            // chamfers among them: built once and combined with the body at
            // once where that gives the body the copies one by one give
            // (mitcad#2694, `copy_once.rs`). Copies with values of their own
            // (stepped parameters, a table pattern's rows) are not identical,
            // so they are built one by one (mitcad#6473): one whose tool
            // cannot be built is left out as its warning says, and one of a
            // feature that keeps its own sizes says that.
            if compute != ComputeOption::Optimized
                && ctx.table_rows.is_none()
                && !dressups.is_empty()
                && scaling.is_none()
                && per_place.is_none()
                // (Copies that differ from the original, mitcad#3375.)
                && !matches!(
                    &ctx.feature_entry(ctx.uid)?.def,
                    FeatureDef::CircularPattern(p) if !p.unrounded().is_empty()
                )
                && leaves_out_coincident(ctx)
                && super::copy_once::copy_once(
                    ctx, &mut set, &places, elements, compute, &copied, &dressups,
                )
            {
                if combine.joins() {
                    join_copies(ctx, &mut set, &places)?;
                }
                return Ok(FeatureOutput {
                    changes: set.changes(),
                    ..FeatureOutput::default()
                });
            }
            let saved = (set.clone(), ctx.next_body, ctx.warnings.len());
            match copying.by_places(ctx, &mut set, elements) {
                Ok(()) => {}
                // A fillet's copies that fail on the copies of all the
                // features: the features of one element after another (the
                // copies of the next element's features then cut into or join
                // the rounded ones, as they would be built one by one).
                Err(e) if !dressups.is_empty() && elements.len() > 1 => {
                    if pattern_trace_on() {
                        let first = e.chars().take(300).collect::<String>();
                        trace!(ctx, ctx.uid, "by places failed ({first}); by elements");
                    }
                    (set, ctx.next_body) = (saved.0, saved.1);
                    ctx.warnings.truncate(saved.2);
                    copying.by_elements(ctx, &mut set, elements)?;
                }
                Err(e) => return Err(e),
            }
            if combine.joins() {
                join_copies(ctx, &mut set, &places)?;
            }
            Ok(FeatureOutput {
                changes: set.changes(),
                ..FeatureOutput::default()
            })
        }
        PatternObjects::Faces { body, faces } => {
            let shape = ctx.surface_body(*body)?;
            // A face a sketch change renamed is found again (mitcad#272).
            let mut found = Vec::with_capacity(faces.len());
            for face in faces {
                found.push(super::renamed::face_for(ctx, (*body, &shape), face)?);
            }
            let (tool, op) = ctx
                .kernel
                .face_tool(&shape, &found)
                .map_err(|e| e.to_string())?;
            // The faces' place, for the elements' dots (mitcad#3050).
            ctx.faces_box = ctx.kernel.bounding_box(&tool).ok().flatten();
            let operation = if op == BooleanOp::Cut {
                Operation::Cut
            } else {
                Operation::Join
            };
            let mut set = BodySet::new(ctx.bodies());
            let mut reached = false;
            if compute == ComputeOption::Adjust {
                let mut copies = Vec::with_capacity(elements.len());
                for element in elements {
                    let copy = ctx
                        .kernel
                        .transform_shape(
                            &tool,
                            &element.transform,
                            Some(instance(ctx.uid, element)),
                        )
                        .map_err(|e| e.to_string())?;
                    copies.push(copy);
                }
                let copies = reaching(ctx, &set, &[*body], copies);
                match all_at_once(ctx, &mut set, operation, &[*body], &copies) {
                    Some(r) => reached = r,
                    None => {
                        for copy in &copies {
                            reached |= apply_tool(ctx, &mut set, operation, &[*body], copy)?;
                        }
                    }
                }
            } else if !elements.is_empty() {
                let reach =
                    (operation == Operation::Cut).then_some((&set, std::slice::from_ref(body)));
                if let Some(tool) = moved_copies(ctx, &tool, &[], elements, reach)? {
                    reached = apply_tool(ctx, &mut set, operation, &[*body], &tool)?;
                }
            }
            if !reached && !elements.is_empty() {
                // Copies that are the faces' own solid at their own place (a
                // mirror across the plane a pocket or a boss is symmetric
                // about, mitcad#4476) touch the body only where the faces
                // are and change nothing: said, not refused.
                if coincident_copies(ctx, &tool, elements).len() == elements.len() {
                    ctx.warn(
                        "every copy of the faces lands where the faces are, so the body does not change",
                    );
                } else {
                    return Err("no copy of the faces reaches the body".to_owned());
                }
            }
            Ok(FeatureOutput {
                changes: set.changes(),
                ..FeatureOutput::default()
            })
        }
    }
}

/// A pattern's copies of features at their places, in the order to apply
/// them.
struct Copying<'a> {
    places: &'a [Placed],
    compute: ComputeOption,
    original_bodies: bool,
    /// The features whose faces the pattern copies, and the fillets and
    /// chamfers among them (mitcad#105, [`super::dressup_copies`]).
    copied: &'a BTreeSet<FeatureUid>,
    dressups: &'a BTreeSet<FeatureUid>,
    /// Each place's own elements (a scaled pattern of patterns,
    /// [`Scaling::per_place`]); None: every place at the pattern's.
    per_place: Option<&'a [Vec<Element>]>,
    /// The copies of pieces of tools an optimized pattern leaves out
    /// because they do not fit (mitcad#5012, [`Copying::leave_out_misfits`]),
    /// by [`PieceCopy`].
    left_out: RefCell<BTreeSet<PieceCopy>>,
    /// Each feature's original pieces as [`original_fits`] judges them.
    fits: RefCell<BTreeMap<FeatureUid, PieceFits>>,
    /// Whether copies of cuts are scaled by a Size per Step
    /// ([`scales_at_contact`]): a copy that lies wholly inside a body and
    /// opens none of its faces is left out with a warning instead of
    /// leaving a hidden void (mitcad#5626, [`without_voids`]).
    checks_voids: bool,
}

/// A copy of a piece of a feature's tool (mitcad#5012): the feature, the
/// place's copy number ([`Placed::index`]), the element's number and the
/// piece's position among the tool's solids.
type PieceCopy = (FeatureUid, u32, u32, usize);

/// For each piece of a feature's tool (its solids, in their order), how the
/// original piece fits the bodies the feature changed; None for a piece
/// that cannot be judged (none of its faces found there).
type PieceFits = Vec<Option<PieceFit>>;

/// How an original piece of a feature's tool fits the bodies the feature
/// changed (mitcad#5012, [`original_fits`]).
#[derive(Debug, Clone)]
struct PieceFit {
    /// For each face of the piece (in the kernel's face order), whether
    /// the feature left that face in the bodies.
    left: Vec<bool>,
    /// The kinds ([`face_kind`]) of the body faces the piece's faces are
    /// bounded by there (a slot through a plate: the plate's top and
    /// bottom faces); None where the kernel names no edges.
    bounds: Option<BTreeSet<String>>,
}

/// The faces of the bodies after a pattern's step (mitcad#5012,
/// [`Copying::leave_out_misfits`]).
struct StepFaces {
    /// Their names, whole ([`whole_name`]).
    names: BTreeSet<String>,
    /// For each face name, whole, the kinds of the body faces beside it
    /// ([`add_neighbours`]); None where the kernel names no edges.
    neighbours: Option<BTreeMap<String, BTreeSet<String>>>,
}

impl Copying<'_> {
    /// The elements of the place at `i`.
    fn elements_of<'e>(&'e self, i: usize, elements: &'e [Element]) -> &'e [Element] {
        match self.per_place {
            Some(all) => &all[i],
            None => elements,
        }
    }

    /// Each place at all elements, one place after another.
    fn by_places<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        set: &mut BodySet<K::Shape>,
        elements: &[Element],
    ) -> Result<(), String> {
        let mut i = 0;
        // Runs of places in one operation, until one is not kept
        // (Copying::together).
        let mut runs = runs_enabled();
        // An optimized pattern's copies of pieces that do not fit
        // (mitcad#5012): the bodies before each step, to apply it again
        // without them.
        let fitting = self.leaves_out_misfits(ctx);
        while i < self.places.len() {
            let saved = fitting.then(|| {
                (
                    set.clone(),
                    ctx.next_body,
                    ctx.pieces.clone(),
                    ctx.warnings.len(),
                )
            });
            let n = self.step(ctx, set, i, elements, &mut runs)?;
            if let Some((bodies, next_body, pieces, warnings)) = saved
                && self.leave_out_misfits(ctx, set, &bodies, i..i + n, elements)?
            {
                (*set, ctx.next_body, ctx.pieces) = (bodies, next_body, pieces);
                ctx.warnings.truncate(warnings);
                continue;
            }
            i += n;
        }
        Ok(())
    }

    /// The places from `i` on that [`Copying::by_places`] applies in one
    /// step: a run of cuts, a run of [`Copying::together`], or the place
    /// alone. How many they are.
    fn step<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        set: &mut BodySet<K::Shape>,
        i: usize,
        elements: &[Element],
        runs: &mut bool,
    ) -> Result<usize, String> {
        let run = self.cut_run(ctx, set, i)?;
        if run > 1 {
            self.cut_together(ctx, set, &self.places[i..i + run], elements)?;
            return Ok(run);
        }
        if *runs && let Together::Applied(n) = self.together(ctx, set, i, elements, runs)? {
            return Ok(n);
        }
        let place = &self.places[i];
        let own = self.elements_of(i, elements);
        if !self.place(ctx, set, place, own)? && !own.is_empty() {
            return Err(self.unreached(ctx, place));
        }
        Ok(1)
    }

    /// Whether the pattern leaves out the copies of pieces of its features'
    /// tools that do not fit (mitcad#5012): an optimized Rectangular,
    /// Circular or Path Pattern does; mirrors, scale patterns and Pattern
    /// at Points keep every copy.
    fn leaves_out_misfits<K: Kernel>(&self, ctx: &EvalContext<'_, K>) -> bool {
        self.compute == ComputeOption::Optimized && leaves_out_coincident(ctx)
    }

    /// Whether the copies of the feature at `place`, which `operation`s,
    /// are copies of the pieces of its tool that [`Copying::leave_out_misfits`]
    /// judges: an optimized pattern's cut or join that is no fillet or
    /// chamfer.
    fn judges_pieces<K: Kernel>(
        &self,
        ctx: &EvalContext<'_, K>,
        place: &Placed,
        operation: Operation,
    ) -> bool {
        matches!(operation, Operation::Cut | Operation::Join)
            && !self.dressups.contains(&place.feature)
            && self.leaves_out_misfits(ctx)
    }

    /// The copies of the feature at `place` at the elements, its tool
    /// `stored`, for the options that move the tool: [`moved_list`]; where
    /// [`Copying::judges_pieces`], each piece of the tool moved on its own,
    /// element after element, less the copies left out
    /// ([`Copying::leave_out_misfits`]). Empty where every copy is left
    /// out.
    fn moved_pieces<K: Kernel>(
        &self,
        ctx: &EvalContext<'_, K>,
        stored: &K::Shape,
        place: &Placed,
        elements: &[Element],
        operation: Operation,
    ) -> Result<Vec<K::Shape>, String> {
        if !self.judges_pieces(ctx, place, operation) {
            return moved_list(ctx, stored, &place.steps, elements);
        }
        let pieces = tool_pieces(ctx, stored);
        let left_out = self.left_out.borrow();
        let mut copies = Vec::with_capacity(elements.len() * pieces.len());
        for element in elements {
            for (k, piece) in pieces.iter().enumerate() {
                if left_out.contains(&(place.feature, place.index, element.index, k)) {
                    continue;
                }
                copies.push(placed_copy(
                    ctx,
                    piece,
                    &place.steps,
                    &element.transform,
                    element.instance(ctx.uid),
                    false,
                )?);
            }
        }
        Ok(copies)
    }

    /// After the places `range` were applied to `set` (from `before`):
    /// leaves out the copies of pieces of their features' tools that do not
    /// fit (mitcad#5012). A copy does not fit where it leaves in the bodies
    /// a face of the piece that the original piece did not leave in the
    /// bodies its feature changed ([`original_fits`]): a slot whose
    /// original goes through a plate and leaves no floor, its copy over a
    /// wall below the plate leaving a floor on the wall. Nor does a copy
    /// fit where its faces are bounded by a kind of body face
    /// ([`face_kind`]) that bounds none of the original piece's faces: a
    /// slot through a plate is bounded by the plate's top and bottom, its
    /// copy over the plate's edge or a wall also by the plate's side or
    /// the wall. The faces of the pattern's copies and of the features it
    /// copies are no body faces here. The decision is each piece's: the
    /// other slot's copy at the same element stays. A face the original
    /// left that the copy does not leave (a copy that a neighbouring copy
    /// overlaps) does not count, nor do the faces of a join's copy that
    /// made a body of its own. True when it left out copies it had not
    /// left out before: the caller applies the step again from `before`.
    fn leave_out_misfits<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        set: &BodySet<K::Shape>,
        before: &BodySet<K::Shape>,
        range: std::ops::Range<usize>,
        elements: &[Element],
    ) -> Result<bool, String> {
        // The faces of the bodies the pattern set: with and without those
        // this step made (a join's copy apart from the bodies).
        let mut steps: [Option<StepFaces>; 2] = [None, None];
        let excluded = self.pattern_features(ctx);
        let mut found = Vec::new();
        for i in range {
            let place = &self.places[i];
            let entry = ctx.feature_entry(place.feature)?;
            if changes_sheet(&entry.def) || makes_surfaces(&entry.def) {
                continue;
            }
            let Some(tool_use) = replay_tool(ctx, place.feature, Some(before))? else {
                continue;
            };
            if !self.judges_pieces(ctx, place, tool_use.operation) {
                continue;
            }
            let Ok(stored) = ctx.feature_tool(place.feature) else {
                continue;
            };
            let pieces = tool_pieces(ctx, &stored);
            let fits = self.original_fits(ctx, place.feature, &pieces, &excluded);
            if fits.iter().all(Option::is_none) {
                continue;
            }
            let made = usize::from(tool_use.operation == Operation::Cut);
            let result = steps[made].get_or_insert_with(|| {
                let mut names = BTreeSet::new();
                let mut neighbours = Some(BTreeMap::new());
                for uid in set.changed() {
                    if made == 1 || before.get(uid).is_some() {
                        add_face_names(ctx, set.get(uid), &mut names);
                        if let Some(map) = &mut neighbours
                            && !add_neighbours(ctx, set.get(uid), &excluded, map)
                        {
                            neighbours = None;
                        }
                    }
                }
                StepFaces { names, neighbours }
            });
            let left_out = self.left_out.borrow();
            for element in self.elements_of(i, elements) {
                for (k, (piece, fit)) in pieces.iter().zip(&fits).enumerate() {
                    let key = (place.feature, place.index, element.index, k);
                    let Some(fit) = fit else {
                        continue;
                    };
                    if left_out.contains(&key) {
                        continue;
                    }
                    let copy = placed_copy(
                        ctx,
                        piece,
                        &place.steps,
                        &element.transform,
                        element.instance(ctx.uid),
                        false,
                    )?;
                    let Ok(faces) = ctx.kernel.faces(&copy) else {
                        continue;
                    };
                    if faces.len() != fit.left.len() {
                        continue;
                    }
                    let extra = faces.iter().zip(&fit.left).any(|(face, left)| {
                        !left
                            && face
                                .names
                                .iter()
                                .any(|n| result.names.contains(&whole_name(n)))
                    });
                    let bounded_otherwise = match (&fit.bounds, &result.neighbours) {
                        (Some(original), Some(neighbours)) => {
                            !bounds_of(neighbours, &faces).is_subset(original)
                        }
                        _ => false,
                    };
                    if extra || bounded_otherwise {
                        found.push(key);
                    }
                }
            }
        }
        if found.is_empty() {
            return Ok(false);
        }
        trace_run(ctx, || {
            format!("{} copies of pieces left out: they do not fit", found.len())
        });
        self.left_out.borrow_mut().extend(found);
        Ok(true)
    }

    /// [`original_fits`] of `feature`, worked out once.
    fn original_fits<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        feature: FeatureUid,
        pieces: &[K::Shape],
        excluded: &BTreeSet<FeatureUid>,
    ) -> PieceFits {
        if let Some(fits) = self.fits.borrow().get(&feature) {
            return fits.clone();
        }
        let fits = original_fits(ctx, feature, pieces, excluded);
        self.fits.borrow_mut().insert(feature, fits.clone());
        fits
    }

    /// The pattern and the features it copies: their faces bound no copy
    /// as a body's would ([`Copying::leave_out_misfits`]).
    fn pattern_features<K: Kernel>(&self, ctx: &EvalContext<'_, K>) -> BTreeSet<FeatureUid> {
        self.places
            .iter()
            .map(|place| place.feature)
            .chain([ctx.uid])
            .collect()
    }

    /// A run of places from `from` on whose copies all join, or all cut,
    /// the same one body, applied in one operation (mitcad#855: a pattern
    /// of a dozen features joined to a body of 3 000 faces took a join per
    /// feature, 2 s each, though every join changed only a few faces).
    ///
    /// The run gives the body, its face names included, that the places
    /// give one after another, because the places act on parts of the body
    /// apart from each other: the boxes of the copies of different places
    /// stay more than [`REACH`] apart (each place's copies made as
    /// [`Copying::place`] makes them, all of them, before [`reaching`]
    /// leaves any out), so no copy meets another place's copies, nor the
    /// faces they made or removed, and what one place does is the same
    /// before and after another's. Each place's copies are united as
    /// [`Copying::place`] unites them, and the places' tools go to the
    /// operation as one compound. Then the run is kept only when
    /// - the operation made no new body (no body split apart, no copy of
    ///   a join left on its own);
    /// - some face of each place's copies is in the result: each place
    ///   reaches the body as it does alone (copies that touch nothing are
    ///   left out alike, apart from all others);
    /// - a face of the body that became several (whose pieces are numbered
    ///   `#k` in their geometric order, which holes in a piece change) has
    ///   the copies of one place only near its box: that place splits it
    ///   as it does alone, and no other place changes the pieces.
    ///
    /// The last is foreseen from the boxes before the operation, so that a
    /// run that would not be kept is not tried ([`SharedFaces`]): a run
    /// ends before a place whose copies come near a face of the body that
    /// another place's copies come near too, unless every such copy stands
    /// inside the face (a flat face whose box holds the copy's across it:
    /// bosses or holes on one face, which split it only in rare shapes,
    /// such as a ring). When a run is not kept even so, the bodies are as
    /// before, its places go one by one and so does the rest of the
    /// pattern (`runs`), so a pattern wastes at most one operation.
    /// With `MITCAD_BOOLEAN_TRACE` set, each run, and why it was not taken
    /// or kept, is a line on standard error. Off with the environment
    /// variable `MITCAD_NO_PATTERN_RUNS=1`, for comparisons.
    fn together<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        set: &mut BodySet<K::Shape>,
        from: usize,
        elements: &[Element],
        runs: &mut bool,
    ) -> Result<Together, String> {
        if from + 1 >= self.places.len() {
            return Ok(Together::No);
        }
        // The copies are made only when the next place acts on the same
        // body in the same way.
        let first = self.run_target(ctx, set, from, elements);
        let next = self.run_target(ctx, set, from + 1, elements);
        let why_not = match (&first, &next) {
            (Ok(a), Ok(b)) if a.0 == b.0 && a.1 == b.1 => None,
            (Ok(a), Ok(b)) => Some(format!(
                "{} {} {} and {} {} {}",
                self.place_name(from),
                verb_of(a.0),
                a.1,
                self.place_name(from + 1),
                verb_of(b.0),
                b.1
            )),
            (Err(e), _) => Some(format!("{}: {e}", self.place_name(from))),
            (_, Err(e)) => Some(format!("{}: {e}", self.place_name(from + 1))),
        };
        if let Some(why) = why_not {
            trace_run(ctx, || {
                format!("no run at {}: {why}", self.place_name(from))
            });
            return Ok(Together::No);
        }
        let warnings = ctx.warnings.len();
        let mut run: Vec<RunPlace<K::Shape>> = Vec::new();
        let mut shared: Option<SharedFaces> = None;
        for i in from..self.places.len() {
            let before = ctx.warnings.len();
            let ends = match self.run_place(ctx, set, i, elements) {
                Err(e) => Some(e),
                Ok(member) => {
                    let why = if run
                        .first()
                        .is_some_and(|f| f.operation != member.operation || f.body != member.body)
                    {
                        Some("another body or operation".to_owned())
                    } else if let Some(other) = run.iter().find(|o| !apart(&o.boxes, &member.boxes))
                    {
                        Some(format!(
                            "its copies come near those of {}",
                            self.place_name(other.index)
                        ))
                    } else {
                        // The body's faces near the copies, once a second
                        // place is to join the run.
                        if shared.is_none() && run.len() == 1 {
                            shared = Some(SharedFaces::of(ctx, set, &run[0]));
                        }
                        match shared.as_mut().map(|s| s.add(&member)) {
                            Some(Err((face, other))) => Some(format!(
                                "face {face} of {}, near its copies and those of {}, may split",
                                member.body,
                                self.place_name(other)
                            )),
                            _ => None,
                        }
                    };
                    if why.is_none() {
                        run.push(member);
                    }
                    why
                }
            };
            if let Some(why) = ends {
                ctx.warnings.truncate(before);
                trace_run(ctx, || {
                    format!(
                        "run from {} ends before {}: {why}",
                        self.place_name(from),
                        self.place_name(i)
                    )
                });
                break;
            }
        }
        if run.len() < 2 {
            ctx.warnings.truncate(warnings);
            return Ok(Together::No);
        }
        let names = || {
            run.iter()
                .map(|m| self.place_name(m.index))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let saved = (set.clone(), ctx.next_body, ctx.pieces.clone());
        let declined = match self.apply_run(ctx, set, &run) {
            Ok(Ok(())) => {
                // As many passes over the body as the places one by one make
                // (each cuts it once), so a later split numbers its pieces
                // as before (mitcad#408).
                if run[0].operation == Operation::Cut {
                    ctx.pieces.skip_passes(run[0].body, run.len() as u32 - 1);
                }
                trace_run(ctx, || format!("run kept: {}", names()));
                return Ok(Together::Applied(run.len()));
            }
            Ok(Err(declined)) => declined,
            Err(e) => format!("the operation failed: {e}"),
        };
        (*set, ctx.next_body, ctx.pieces) = saved;
        ctx.warnings.truncate(warnings);
        trace_run(ctx, || {
            format!(
                "run not kept: {}: {declined}; the pattern goes on one place by one",
                names()
            )
        });
        *runs = false;
        Ok(Together::No)
    }

    /// The place at `i` for traces: its feature, and the place's number
    /// among the pattern's.
    fn place_name(&self, i: usize) -> String {
        format!("{}/{i}", self.places[i].feature)
    }

    /// What the place at `i` does as a member of a run
    /// ([`Copying::together`]): a feature that joins or cuts one body (not
    /// a fillet, chamfer or thread, not a sheet's or a scoped cut), with
    /// the operation, the body and the participants [`Copying::place`]
    /// gives it. Otherwise why it cannot be one (an error is left to
    /// [`Copying::place`] to report).
    fn run_target<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        set: &BodySet<K::Shape>,
        i: usize,
        elements: &[Element],
    ) -> Result<(Operation, BodyUid, Vec<BodyUid>), String> {
        let uid = self.places[i].feature;
        if self.elements_of(i, elements).is_empty() {
            return Err("all its copies skipped".to_owned());
        }
        if self.dressups.contains(&uid) {
            return Err("a fillet, chamfer, thread or draft".to_owned());
        }
        let entry = ctx.feature_entry(uid)?;
        if changes_sheet(&entry.def) {
            return Err("a sheet feature".to_owned());
        }
        if entry.def.active_cut_scope().is_some() {
            return Err("a scoped cut".to_owned());
        }
        let Some(tool_use) = replay_tool(ctx, uid, Some(set))? else {
            return Err("no tool".to_owned());
        };
        let operation = tool_use.operation;
        if !matches!(operation, Operation::Cut | Operation::Join) {
            return Err("neither a join nor a cut".to_owned());
        }
        let participants = if self.original_bodies && tool_use.participants.is_empty() {
            kept_bodies(ctx, uid, set)?
        } else {
            present_participants(ctx, uid, operation, &tool_use.participants, set)?
        };
        // The one body the operation works on (all bodies: the only one
        // that is not a mesh).
        let body = match participants[..] {
            [body] => body,
            [] => {
                let mut solids = set
                    .uids()
                    .into_iter()
                    .filter(|b| set.get(*b).is_some_and(|s| !ctx.is_mesh(s)));
                match (solids.next(), solids.next()) {
                    (Some(body), None) => body,
                    _ => return Err("all bodies, several of them".to_owned()),
                }
            }
            _ => return Err(format!("{} bodies", participants.len())),
        };
        Ok((operation, body, participants))
    }

    /// The place at `i` as a member of a run ([`Copying::together`]):
    /// [`Copying::run_target`], with its copies as [`Copying::place`] makes
    /// them and their boxes. Otherwise why it cannot be one.
    fn run_place<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        set: &BodySet<K::Shape>,
        i: usize,
        elements: &[Element],
    ) -> Result<RunPlace<K::Shape>, String> {
        let (operation, body, participants) = self.run_target(ctx, set, i, elements)?;
        let place = &self.places[i];
        let uid = place.feature;
        let own = self.elements_of(i, elements);
        let entry = ctx.feature_entry(uid)?;
        let stored = ctx.feature_tool(uid)?;
        let all = if self.compute == ComputeOption::Adjust {
            adjust_copies(ctx, set, &entry, place, Some(&stored), own)?
        } else {
            self.moved_pieces(ctx, &stored, place, own, operation)?
        };
        if all.is_empty() {
            return Err("all its copies left out as not fitting".to_owned());
        }
        let mut boxes = Vec::with_capacity(all.len());
        for copy in &all {
            match ctx.kernel.enclosing_box(copy) {
                Ok(Some(b)) => boxes.push(b),
                _ => return Err("a copy without a box".to_owned()),
            }
        }
        // The copies the operation gets, as Copying::place leaves them.
        let copies = if self.compute == ComputeOption::Adjust || operation == Operation::Cut {
            reaching(ctx, set, &participants, all)
        } else {
            all
        };
        if copies.is_empty() {
            return Err("no copy near the body".to_owned());
        }
        // Copies that Copying::place cuts one by one (mitcad#2849).
        if operation == Operation::Cut
            && crosses_free_form(ctx, set, &participants, &[copies.as_slice()])
        {
            return Err("its copies come near free-form faces".to_owned());
        }
        // As Copying::place unites them (all_at_once, moved_copies).
        let tool = if copies.len() == 1 {
            copies[0].clone()
        } else {
            let refs: Vec<&K::Shape> = copies.iter().collect();
            ctx.kernel
                .unite(&refs)
                .map_err(|e| format!("its copies' union failed: {e}"))?
        };
        Ok(RunPlace {
            index: i,
            operation,
            body,
            copies,
            tool,
            boxes,
        })
    }

    /// The run's places applied in one operation, kept when it gives the
    /// bodies they give one by one (the conditions of
    /// [`Copying::together`]); otherwise why not (the bodies then changed).
    fn apply_run<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        set: &mut BodySet<K::Shape>,
        run: &[RunPlace<K::Shape>],
    ) -> Result<Result<(), String>, String> {
        let (operation, body) = (run[0].operation, run[0].body);
        let Some(target) = set.get(body).cloned() else {
            return Ok(Err(format!("no body {body}")));
        };
        let tools: Vec<K::Shape> = run.iter().map(|m| m.tool.clone()).collect();
        let tool = match ctx.kernel.compound(&tools) {
            Ok(tool) => tool,
            Err(KernelError::Unsupported(_)) => {
                let refs: Vec<&K::Shape> = tools.iter().collect();
                ctx.kernel.unite(&refs).map_err(|e| e.to_string())?
            }
            Err(e) => return Err(e.to_string()),
        };
        // Adjust leaves out a join's copies that touch nothing; Identical
        // makes bodies of them (and the run is not kept).
        let adjust_join = self.compute == ComputeOption::Adjust && operation == Operation::Join;
        let next_body = ctx.next_body;
        if !apply_tool_strays(ctx, set, operation, &[body], &tool, !adjust_join)? {
            return Ok(Err("it reached no body".to_owned()));
        }
        if ctx.next_body != next_body {
            return Ok(Err("it made a new body".to_owned()));
        }
        let Some(result) = set.get(body).cloned() else {
            return Ok(Err(format!("it took away {body}")));
        };
        for member in run {
            if !member.copies.iter().any(|c| has_faces_of(ctx, &result, c)) {
                return Ok(Err(format!(
                    "no face of the copies of {} in the result",
                    self.place_name(member.index)
                )));
            }
        }
        Ok(splits_of_one_place(ctx, &target, &result, run, |i| {
            self.place_name(run[i].index)
        }))
    }

    /// How many places from `from` on cut the same bodies with their copies
    /// all at once (Identical and Optimized; no fillet or chamfer among
    /// them): those are cut together ([`Copying::cut_together`]). 1 (or 0)
    /// when the place at `from` is not such a cut.
    fn cut_run<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        set: &BodySet<K::Shape>,
        from: usize,
    ) -> Result<usize, String> {
        // Places with elements of their own are cut one by one.
        if self.compute == ComputeOption::Adjust || self.per_place.is_some() {
            return Ok(1);
        }
        let mut first = None;
        let mut run = 0;
        for place in &self.places[from..] {
            if self.dressups.contains(&place.feature) {
                break;
            }
            let Some(participants) = self.cut_participants(ctx, set, place)? else {
                break;
            };
            match &first {
                None => first = Some(participants),
                Some(p) if *p == participants => {}
                Some(_) => break,
            }
            run += 1;
        }
        Ok(run.max(1))
    }

    /// The bodies the copies of the feature at `place` cut; None when it
    /// does not cut.
    fn cut_participants<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        set: &BodySet<K::Shape>,
        place: &Placed,
    ) -> Result<Option<Vec<BodyUid>>, String> {
        let Some(tool_use) = replay_tool(ctx, place.feature, Some(set))? else {
            return Ok(None);
        };
        if tool_use.operation != Operation::Cut {
            return Ok(None);
        }
        let participants = if self.original_bodies && tool_use.participants.is_empty() {
            kept_bodies(ctx, place.feature, set)?
        } else {
            present_participants(
                ctx,
                place.feature,
                tool_use.operation,
                &tool_use.participants,
                set,
            )?
        };
        Ok(Some(participants))
    }

    /// The places of a run of cuts ([`Copying::cut_run`]) in one operation:
    /// the copies of all of them united and cut out of their bodies at once,
    /// which gives the bodies the cuts one after another give (mitcad#181: a
    /// pattern of a hole and of its circular pattern of 21 was 44 cuts of 28
    /// copies each from a body of 4 000 faces, more than a minute). A place
    /// none of whose copies reaches a body fails the pattern as it does
    /// alone. Where the kernel cannot unite the places' tools (copies of
    /// different places crossing, mitcad#2756), the places are cut one
    /// after another ([`Copying::cut_one_by_one`]). Where copies with
    /// free-form faces come near free-form faces of the bodies or of each
    /// other ([`crosses_free_form`], mitcad#2849: the two crossing coil
    /// cuts of a knurl), every copy is cut on its own, place after place,
    /// without uniting any: the union of the crossing coils, which the
    /// kernel refused after a long try, and a cut of several copies at
    /// once, which could lose a section, are not tried.
    fn cut_together<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        set: &mut BodySet<K::Shape>,
        places: &[Placed],
        elements: &[Element],
    ) -> Result<(), String> {
        if elements.is_empty() {
            return Ok(());
        }
        let participants = self
            .cut_participants(ctx, set, &places[0])?
            .unwrap_or_default();
        // Each place's copies that reach the bodies. A place all of whose
        // copies an optimized pattern leaves out as not fitting
        // (mitcad#5012) has none to cut.
        let mut lists = Vec::with_capacity(places.len());
        let mut kept: Vec<&Placed> = Vec::with_capacity(places.len());
        for place in places {
            let stored = ctx.feature_tool(place.feature)?;
            if is_scoped_cut(ctx, place.feature) {
                let all = moved_list(ctx, &stored, &place.steps, elements)?;
                refuse_foreign_copies(ctx, place.feature, &all)?;
            }
            let moved = self.moved_pieces(ctx, &stored, place, elements, Operation::Cut)?;
            if moved.is_empty() {
                continue;
            }
            if pattern_trace_on() {
                for (k, copy) in moved.iter().enumerate() {
                    let shape = shape_trace(ctx, copy);
                    trace!(ctx, place.feature, "cut run: copy {k}: {shape}");
                }
            }
            let made = moved.len();
            let copies = reaching(ctx, set, &participants, moved);
            trace_participants(ctx, set, place.feature, TraceStep::CutRun, &participants);
            trace_kept(
                ctx,
                place.feature,
                TraceStep::CutRun,
                Operation::Cut,
                made,
                &copies,
            );
            if copies.is_empty() {
                return Err(self.unreached(ctx, place));
            }
            lists.push(copies);
            kept.push(place);
        }
        let places = kept;
        if places.is_empty() {
            return Ok(());
        }
        let each: Vec<&[K::Shape]> = lists.iter().map(Vec::as_slice).collect();
        if crosses_free_form(ctx, set, &participants, &each) {
            for (place, copies) in places.iter().zip(&lists) {
                if !cut_each(ctx, set, &participants, copies)? {
                    return Err(self.unreached(ctx, place));
                }
            }
            return Ok(());
        }
        // Each place's copies united.
        let mut tools = Vec::with_capacity(places.len());
        for (place, copies) in places.iter().zip(&lists) {
            match united(ctx, copies)? {
                Some(tool) => tools.push(tool),
                None => return Err(self.unreached(ctx, place)),
            }
        }
        let tool = if tools.len() == 1 {
            tools.pop().expect("one tool")
        } else {
            let refs: Vec<&K::Shape> = tools.iter().collect();
            match ctx.kernel.unite(&refs) {
                Ok(tool) => tool,
                // The places' copies cross each other where the kernel
                // cannot unite them (mitcad#2756: two crossing coil cuts of
                // a knurl, their union refused for the material it lost):
                // the places are cut one after another, as the run stands
                // for, each with its own copies united as alone. A kernel
                // out of memory stops the pattern as before.
                Err(e) => {
                    let message = e.to_string();
                    if KernelError::is_out_of_memory(&message) {
                        return Err(message);
                    }
                    return self.cut_one_by_one(ctx, set, &places, &participants, &tools);
                }
            }
        };
        if !apply_tool(ctx, set, Operation::Cut, &participants, &tool)? {
            return Err(self.unreached(ctx, places[0]));
        }
        Ok(())
    }

    /// A run of cuts ([`Copying::cut_together`]) whose tools could not be
    /// united: each place's tool (its copies united) cut out of the bodies
    /// in turn, the bodies the places one by one give. A place whose tool
    /// reaches no body fails the pattern as it does alone.
    fn cut_one_by_one<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        set: &mut BodySet<K::Shape>,
        places: &[&Placed],
        participants: &[BodyUid],
        tools: &[K::Shape],
    ) -> Result<(), String> {
        for (place, tool) in places.iter().zip(tools) {
            if !apply_tool(ctx, set, Operation::Cut, participants, tool)? {
                return Err(self.unreached(ctx, place));
            }
        }
        Ok(())
    }

    /// Every place at each element, one element after another.
    fn by_elements<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        set: &mut BodySet<K::Shape>,
        elements: &[Element],
    ) -> Result<(), String> {
        let mut reached = vec![false; self.places.len()];
        // Places all of whose copies are skipped have none to reach.
        for (i, done) in reached.iter_mut().enumerate() {
            *done = self.elements_of(i, elements).is_empty();
        }
        for element in elements {
            for (i, place) in self.places.iter().enumerate() {
                // The place's own element of that number (none: skipped).
                let Some(own) = self
                    .elements_of(i, elements)
                    .iter()
                    .find(|e| e.index == element.index)
                else {
                    continue;
                };
                reached[i] |= self.place(ctx, set, place, std::slice::from_ref(own))?;
            }
        }
        match reached.iter().position(|r| !r) {
            Some(i) if !elements.is_empty() => Err(self.unreached(ctx, &self.places[i])),
            _ => Ok(()),
        }
    }

    fn unreached<K: Kernel>(&self, ctx: &EvalContext<'_, K>, place: &Placed) -> String {
        if pattern_trace_on() {
            trace!(ctx, place.feature, "no copy reached a body");
        }
        let name = ctx.feature_name(place.feature);
        let draft = ctx
            .feature_entry(place.feature)
            .is_ok_and(|e| matches!(e.def, FeatureDef::Draft(_)));
        // A vertex chamfer (mitcad#4022) cuts corners off, not edges.
        let corners = ctx
            .feature_entry(place.feature)
            .is_ok_and(|e| matches!(&e.def, FeatureDef::Chamfer(c) if !c.vertices.is_empty()));
        if self.dressups.contains(&place.feature) && draft {
            format!("no copy of the faces {name} drafts is on a body")
        } else if self.dressups.contains(&place.feature) && corners {
            format!("no copy of the corners {name} cuts off is on a body")
        } else if self.dressups.contains(&place.feature) {
            format!("no copy of the edges of {name} is on a body")
        } else {
            format!("no copy of {name} reaches a body")
        }
    }

    /// The copies of the feature at `place` at the elements; false when none
    /// reaches a body (a fillet's: none finds an edge).
    fn place<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        set: &mut BodySet<K::Shape>,
        place: &Placed,
        elements: &[Element],
    ) -> Result<bool, String> {
        if self.dressups.contains(&place.feature) {
            let places = (self.places, place);
            let done = repeat_dressup(ctx, set, places, elements, self.copied, self.dressups);
            if pattern_trace_on() {
                let indices: Vec<String> = elements.iter().map(|e| e.index.to_string()).collect();
                let indices = indices.join(",");
                match &done {
                    Ok(found) => trace!(
                        ctx,
                        place.feature, "dressup at elements [{indices}]: found an edge: {found}"
                    ),
                    Err(e) => trace!(
                        ctx,
                        place.feature,
                        "dressup at elements [{indices}]: failed: {}",
                        e.chars().take(600).collect::<String>()
                    ),
                }
            }
            return done;
        }
        let uid = &place.feature;
        let entry = ctx.feature_entry(*uid)?;
        if changes_sheet(&entry.def) {
            return repeat_sheet_change(ctx, set, place, elements);
        }
        // Patches and boundary surfaces: copies of their bodies
        // (mitcad#4557).
        if makes_surfaces(&entry.def) {
            return repeat_surface_bodies(ctx, set, place, elements);
        }
        // The time of each step, for the booleans' trace (mitcad#3628: a
        // pattern of holes on a body of thousands of faces).
        let mut clock = StepClock::new(ctx, place);
        let tool_use = replay_tool(ctx, *uid, Some(set))?
            .ok_or_else(|| format!("{} cannot be patterned or mirrored", entry.name))?;
        let stored = match ctx.feature_tool(*uid) {
            Ok(tool) => Some(tool),
            // A feature the design suppresses that a table pattern's rows
            // build (mitcad#2691): each copy's tool is built at its row's
            // place, with no original to move.
            Err(_)
                if self.compute == ComputeOption::Adjust
                    && entry.suppressed
                    && ctx.table_rows.is_some() =>
            {
                None
            }
            Err(e) => return Err(e),
        };
        let participants = if self.original_bodies && tool_use.participants.is_empty() {
            kept_bodies(ctx, *uid, set)?
        } else {
            present_participants(ctx, *uid, tool_use.operation, &tool_use.participants, set)?
        };
        let mut reached = false;
        // The bodies the copies make from here on (mitcad#3158).
        let first_new = ctx.next_body;
        // Whether there were copies to make (mitcad#4049).
        let mut any_copy = false;
        // Whether copies of a cut were left out as hidden voids: they lie in
        // a body, so the place reached one (mitcad#5626).
        let mut voided = false;
        clock.step("tool");
        if pattern_trace_on() {
            // An extrusion's start, extents and participants; another
            // definition cut short.
            let (compute, operation, n) = (self.compute, tool_use.operation, elements.len());
            match &entry.def {
                FeatureDef::Extrude(e) => trace!(
                    ctx,
                    *uid,
                    "{compute:?} {operation:?} at {n} elements: start {:?}, extent {:?}, participants {:?}",
                    e.start,
                    e.extent,
                    e.participants
                ),
                other => trace!(
                    ctx,
                    *uid,
                    "{compute:?} {operation:?} at {n} elements: {}",
                    format!("{other:?}").chars().take(900).collect::<String>()
                ),
            }
        }
        if self.compute == ComputeOption::Adjust {
            let mut copies = adjust_copies(ctx, set, &entry, place, stored.as_ref(), elements)?;
            // Every copy left out with its own warning (mitcad#6473): the
            // place leaves the bodies as they are; that no copy reached a
            // body would be the wrong reason.
            if copies.is_empty() {
                return Ok(true);
            }
            refuse_foreign_copies(ctx, *uid, &copies)?;
            let made = copies.len();
            if matches!(tool_use.operation, Operation::Cut | Operation::Join) {
                copies = reaching(ctx, set, &participants, copies);
            }
            if self.checks_voids && tool_use.operation == Operation::Cut {
                let kept;
                (kept, voided) = without_voids(ctx, set, &participants, &entry.name, copies);
                copies = kept;
            }
            trace_participants(ctx, set, *uid, TraceStep::Adjust, &participants);
            trace_kept(
                ctx,
                *uid,
                TraceStep::Adjust,
                tool_use.operation,
                made,
                &copies,
            );
            any_copy = !copies.is_empty();
            clock.step("copies");
            match all_at_once(ctx, set, tool_use.operation, &participants, &copies) {
                Some(r) => reached = r,
                None => {
                    for copy in &copies {
                        reached |= apply_tool(ctx, set, tool_use.operation, &participants, copy)?;
                    }
                }
            }
            if pattern_trace_on() {
                trace!(ctx, *uid, "adjust: reached a body: {reached}");
            }
            clock.step("operation");
        } else if !elements.is_empty() {
            let Some(stored) = &stored else {
                return Err(format!("{} is suppressed", entry.name));
            };
            if is_scoped_cut(ctx, *uid) {
                let all = moved_list(ctx, stored, &place.steps, elements)?;
                refuse_foreign_copies(ctx, *uid, &all)?;
            }
            // A join's copies that touch nothing become bodies here, so only
            // a cut's are left out.
            let cut = tool_use.operation == Operation::Cut;
            let copies = self.moved_pieces(ctx, stored, place, elements, tool_use.operation)?;
            // Every copy left out as not fitting (mitcad#5012): the place
            // leaves the bodies as they are, as the copies are meant to.
            if copies.is_empty() {
                return Ok(true);
            }
            if pattern_trace_on() {
                for (k, copy) in copies.iter().enumerate() {
                    let shape = shape_trace(ctx, copy);
                    trace!(ctx, *uid, "moved: copy {k}: {shape}");
                }
            }
            let made = copies.len();
            let copies = if cut {
                reaching(ctx, set, &participants, copies)
            } else {
                copies
            };
            let copies = if cut && self.checks_voids {
                let kept;
                (kept, voided) = without_voids(ctx, set, &participants, &entry.name, copies);
                kept
            } else {
                copies
            };
            trace_participants(ctx, set, *uid, TraceStep::Moved, &participants);
            trace_kept(
                ctx,
                *uid,
                TraceStep::Moved,
                tool_use.operation,
                made,
                &copies,
            );
            any_copy = !copies.is_empty();
            clock.step("copies");
            // Free-form copies that may cross free-form faces are cut one
            // after another, without their union (mitcad#2849).
            let one_by_one =
                cut && crosses_free_form(ctx, set, &participants, &[copies.as_slice()]);
            clock.step("crossings");
            if one_by_one {
                reached = cut_each(ctx, set, &participants, &copies)?;
            } else if tool_use.operation.per_area()
                || boolean_op(tool_use.operation).is_none() && is_sheet(ctx.kernel, stored)
            {
                // Copies of New Bodies and New Components (mitcad#7513) are
                // a body of each area again, where they touch too.
                // Copies of a surface feature (a surface loft, mitcad#4049)
                // are surface bodies of their own, one per copy, as Adjust
                // makes them: their union would join sheets that cross into
                // one body, or leave no solid to make bodies of.
                for copy in &copies {
                    reached |= apply_tool(ctx, set, tool_use.operation, &participants, copy)?;
                }
            } else if let Some(tool) = united(ctx, &copies)? {
                clock.step("union");
                reached = apply_tool(ctx, set, tool_use.operation, &participants, &tool)?;
            }
            if pattern_trace_on() {
                trace!(ctx, *uid, "moved: reached a body: {reached}");
            }
            clock.step("operation");
        }
        // Copies of a new body that made no body end the pattern with
        // words, never silently without them (mitcad#4049).
        if any_copy && boolean_op(tool_use.operation).is_none() && ctx.next_body == first_new {
            return Err(
                "the copies of a feature that makes a new body hold no material to make bodies of"
                    .to_owned(),
            );
        }
        record_copies_source(ctx, place.feature, tool_use.operation, first_new);
        clock.step("sources");
        Ok(reached || voided)
    }
}

/// The separate pieces of a feature's tool (mitcad#5012): its solids where
/// it has several (the two slots of an extrusion of two profiles), else the
/// tool itself.
fn tool_pieces<K: Kernel>(ctx: &EvalContext<'_, K>, tool: &K::Shape) -> Vec<K::Shape> {
    match ctx.kernel.solids(tool) {
        Ok(solids) if solids.len() > 1 => solids,
        _ => vec![tool.clone()],
    }
}

/// How the original pieces of `feature`'s tool fit the bodies it changed
/// (mitcad#5012, [`PieceFits`]): which faces of each piece the feature left
/// in the bodies as it left them. The pieces of a tool lie apart, so the
/// faces a piece left, and the body faces they are bounded by, are those
/// of the piece alone in the body before the feature. `excluded`: the
/// features whose faces are no body faces ([`add_neighbours`]). Nothing can
/// be judged where the feature's bodies are not known.
fn original_fits<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    feature: FeatureUid,
    pieces: &[K::Shape],
    excluded: &BTreeSet<FeatureUid>,
) -> PieceFits {
    let Ok(changes) = ctx.feature_body_changes(feature) else {
        return vec![None; pieces.len()];
    };
    let mut names = BTreeSet::new();
    let mut neighbours = Some(BTreeMap::new());
    for (_, shape) in &changes {
        add_face_names(ctx, shape.as_ref(), &mut names);
        if let Some(map) = &mut neighbours
            && !add_neighbours(ctx, shape.as_ref(), excluded, map)
        {
            neighbours = None;
        }
    }
    pieces
        .iter()
        .map(|piece| {
            let faces = ctx.kernel.faces(piece).ok()?;
            let left: Vec<bool> = faces
                .iter()
                .map(|face| face.names.iter().any(|n| names.contains(&whole_name(n))))
                .collect();
            let bounds = neighbours.as_ref().map(|map| bounds_of(map, &faces));
            left.contains(&true).then_some(PieceFit { left, bounds })
        })
        .collect()
}

/// Adds to `neighbours`, for each face of `shape` (none for None), the
/// kinds ([`face_kind`]) of the faces beside it across its named edges that
/// are body faces: faces of no feature of `excluded` (the pattern and the
/// features it copies: a copy beside another copy or the original is
/// bounded by no body face there). The faces are keyed by their whole
/// names ([`whole_name`]). False where the kernel lists no edges.
fn add_neighbours<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: Option<&K::Shape>,
    excluded: &BTreeSet<FeatureUid>,
    neighbours: &mut BTreeMap<String, BTreeSet<String>>,
) -> bool {
    let Some(shape) = shape else {
        return true;
    };
    let Ok(edges) = ctx.kernel.edges(shape) else {
        return false;
    };
    for info in edges {
        let Some(edge) = info.name.and_then(|name| name.parse::<EdgeName>().ok()) else {
            continue;
        };
        let [a, b] = edge.faces();
        for (face, beside) in [(a, b), (b, a)] {
            if beside.features().is_disjoint(excluded) {
                neighbours
                    .entry(whole_name(&face.to_string()))
                    .or_default()
                    .insert(face_kind(beside));
            }
        }
    }
    true
}

/// The kinds of the body faces the faces `faces` (of a piece of a tool or
/// of its copy) are bounded by, from [`add_neighbours`]'s `neighbours`.
fn bounds_of(
    neighbours: &BTreeMap<String, BTreeSet<String>>,
    faces: &[FaceInfo],
) -> BTreeSet<String> {
    faces
        .iter()
        .flat_map(|face| &face.names)
        .filter_map(|name| neighbours.get(&whole_name(name)))
        .flatten()
        .cloned()
        .collect()
}

/// The kind of a body face for [`Copying::leave_out_misfits`]: the feature
/// that made it and its role (`F2:end`, `F7:side`), a copy's face as the
/// face it copies. A plate's top made of several faces of one extrusion is
/// one kind; its side, or a wall another feature made, is another.
fn face_kind(face: &FaceName) -> String {
    let mut face = face;
    loop {
        match &face.key {
            Some(RoleKey::Face(original)) if is_copy_role(&face.role) => face = original,
            _ => return format!("{}:{}", face.feature, face.role),
        }
    }
}

/// Adds the names of the faces of `shape` (none for None) to `names`, each
/// whole ([`whole_name`]).
fn add_face_names<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: Option<&K::Shape>,
    names: &mut BTreeSet<String>,
) {
    let Some(faces) = shape.and_then(|s| ctx.kernel.faces(s).ok()) else {
        return;
    };
    for face in faces {
        names.extend(face.names.iter().map(|n| whole_name(n)));
    }
}

/// A face name without the piece numbers a split gave it (`#k`): a piece
/// of a face counts as the face.
fn whole_name(name: &str) -> String {
    match name.parse::<FaceName>() {
        Ok(mut face) => {
            face.split.clear();
            face.to_string()
        }
        Err(_) => name.to_owned(),
    }
}

/// The time of each step of a pattern's place, for the booleans' trace
/// (`MITCAD_BOOLEAN_TRACE`, as [`trace_run`]): a line on standard error as
/// each step ends, its seconds since the step before it ("boolean-trace:
/// pattern F8 place F7: copies 0.002 s"), so that a step that does not end
/// shows where the time goes. Nothing without the trace.
struct StepClock {
    /// The lines' start; None without the trace.
    prefix: Option<String>,
    last: std::time::Instant,
}

impl StepClock {
    fn new<K: Kernel>(ctx: &EvalContext<'_, K>, place: &Placed) -> Self {
        Self {
            prefix: std::env::var_os("MITCAD_BOOLEAN_TRACE")
                .is_some()
                .then(|| format!("boolean-trace: pattern {} place {}", ctx.uid, place.feature)),
            last: std::time::Instant::now(),
        }
    }

    /// The step `name` ends now.
    fn step(&mut self, name: &str) {
        let Some(prefix) = &self.prefix else {
            return;
        };
        let now = std::time::Instant::now();
        let seconds = now.duration_since(self.last).as_secs_f64();
        eprintln!("{prefix}: {name} {seconds:.3} s");
        self.last = now;
    }
}

/// Whether the pattern trace is on (mitcad#4911): with the environment
/// variable `MITCAD_PATTERN_TRACE` set, a pattern's or mirror's copies of
/// features print `pattern-trace:` lines on standard error: each copy
/// Adjust built again at its place or moved there, the participant bodies
/// and the copies whose boxes come near them ([`reaching`]), whether the
/// operation reached a body, and each copy of a fillet's or chamfer's
/// outcome, so that a "no copy of … reaches a body" can be told apart on
/// the replay's state and on the file's (an `.f3d` import tries both).
/// Shapes are given by their boxes, volumes and face counts. Nothing is
/// measured without it.
fn pattern_trace_on() -> bool {
    std::env::var_os("MITCAD_PATTERN_TRACE").is_some()
}

/// The step of a place's copies the pattern trace's participant and kept
/// lines are about (printed as named here): a run of cuts, the copies
/// Adjust built again, the copies moved.
#[derive(Debug, Clone, Copy)]
enum TraceStep {
    CutRun,
    Adjust,
    Moved,
}

/// A shape for the pattern trace: its box, volume and face count.
fn shape_trace<K: Kernel>(ctx: &EvalContext<'_, K>, shape: &K::Shape) -> String {
    let corner = |p: [f64; 3]| format!("({:.4}, {:.4}, {:.4})", p[0], p[1], p[2]);
    let bounds = match ctx.kernel.bounding_box(shape) {
        Ok(Some(b)) => format!("{}..{}", corner(b.min), corner(b.max)),
        Ok(None) => "empty".to_owned(),
        Err(e) => format!("unmeasured ({e})"),
    };
    let volume = ctx.kernel.mass_properties(shape).map_or_else(
        |e| format!("unmeasured ({e})"),
        |m| format!("{:.6}", m.volume),
    );
    let faces = ctx
        .kernel
        .faces(shape)
        .map_or_else(|_| "?".to_owned(), |f| f.len().to_string());
    format!("box {bounds}, volume {volume}, {faces} faces")
}

/// The pattern trace's line for each participant of a place's copies (all
/// bodies when none is listed).
fn trace_participants<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    set: &BodySet<K::Shape>,
    place: FeatureUid,
    step: TraceStep,
    participants: &[BodyUid],
) {
    if !pattern_trace_on() {
        return;
    }
    let all = if participants.is_empty() {
        set.uids()
    } else {
        participants.to_vec()
    };
    for uid in all {
        match set.get(uid) {
            Some(shape) => {
                let shape = shape_trace(ctx, shape);
                trace!(ctx, place, "{step:?}: participant {uid}: {shape}");
            }
            None => trace!(ctx, place, "{step:?}: participant {uid}: not there"),
        }
    }
}

/// The pattern trace's line for the copies of a place kept as reaching a
/// participant: `kept` of the `made` copies.
fn trace_kept<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    place: FeatureUid,
    step: TraceStep,
    operation: Operation,
    made: usize,
    kept: &[K::Shape],
) {
    if !pattern_trace_on() {
        return;
    }
    let kept = kept.len();
    trace!(
        ctx,
        place, "{step:?}: {operation:?}: {kept} of {made} copies kept as near a participant"
    );
}

/// The bodies a pattern's or mirror's copies of feature `feature` made
/// (mitcad#3158): a New Body's (or New Component's) copies and a Join's
/// copies that touch nothing, numbered from `first_new` on, are made from
/// the body the feature made or joined (the first of its own new bodies, else the first
/// body it set), so they take its material and appearance as the copies
/// of a pattern of bodies do (mitcad#3103,
/// [`super::FeatureOutput::made_from`]). A cut's and an intersect's pieces
/// are recorded as pieces of the body they came from (`piece_ids`).
fn record_copies_source<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    feature: FeatureUid,
    operation: Operation,
    first_new: u32,
) {
    if matches!(operation, Operation::Cut | Operation::Intersect) || ctx.next_body == first_new {
        return;
    }
    // (None for a feature a table pattern's rows build that the design
    // suppresses: its copies follow no body.)
    let Ok(changes) = ctx.feature_body_changes(feature) else {
        return;
    };
    let set: Vec<BodyUid> = changes
        .into_iter()
        .filter_map(|(body, shape)| shape.map(|_| body))
        .collect();
    let Some(first) = set
        .iter()
        .find(|b| b.feature == feature)
        .or_else(|| set.first())
        .copied()
    else {
        return;
    };
    let ids = (first_new..ctx.next_body).filter(|i| !ctx.pieces.reserved.contains(i));
    let ids: Vec<u32> = ids.collect();
    // Each copy of New Bodies and New Components made a body of each area,
    // in the order the feature made them (mitcad#7513).
    let by_area = operation.per_area() && ids.len().is_multiple_of(set.len());
    for (i, index) in ids.into_iter().enumerate() {
        let source = if by_area { set[i % set.len()] } else { first };
        let copy = BodyUid::new(ctx.uid, index);
        // (Ids of remembered pieces the new bodies passed by, mitcad#408.)
        if copy != source {
            ctx.pieces.made_from.insert(copy, source);
        }
    }
}

/// A pattern of features with `combine` (mitcad#673): the bodies its
/// copies made (copies of a feature that made a new body, with their
/// fillets and chamfers) joined to the one body the features made or
/// changed, as it is at the pattern, in one operation; a copy that touches
/// nothing stays a body of its own. The `.f3d` designs whose pattern of
/// such a feature makes no body keep the copies in the original's body.
fn join_copies<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    set: &mut BodySet<K::Shape>,
    places: &[Placed],
) -> Result<(), String> {
    let made = set.made();
    if made.is_empty() {
        return Ok(());
    }
    let mut targets: Vec<BodyUid> = Vec::new();
    for place in places {
        for body in changed_bodies(ctx, place.feature, set)? {
            if set.was_there(body) && !targets.contains(&body) {
                targets.push(body);
            }
        }
    }
    let [target] = targets[..] else {
        return Err(format!(
            "the copies are joined to the body of the patterned features, but they changed {} \
             bodies that are there",
            targets.len()
        ));
    };
    let shapes: Vec<K::Shape> = made.iter().filter_map(|b| set.get(*b).cloned()).collect();
    // The bodies are apart (each a solid of the copies' union, or of a body
    // the copies did not reach), so one compound of them is the tool; a
    // union of them again took 4 s for 372 copies.
    let tool = match ctx.kernel.compound(&shapes) {
        Ok(tool) => tool,
        Err(KernelError::Unsupported(_)) => {
            let refs: Vec<&K::Shape> = shapes.iter().collect();
            ctx.kernel.unite(&refs).map_err(|e| e.to_string())?
        }
        Err(e) => return Err(e.to_string()),
    };
    for body in made {
        set.remove(body);
    }
    apply_tool(ctx, set, Operation::Join, &[target], &tool)?;
    Ok(())
}

/// The bodies feature `uid` changed (set or removed) that are still there,
/// for copies that act on them only ([`RectangularPatternDef::original_bodies`]);
/// none (every body) when none is left.
fn changed_bodies<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    uid: FeatureUid,
    set: &BodySet<K::Shape>,
) -> Result<Vec<BodyUid>, String> {
    Ok(ctx
        .feature_changed_bodies(uid)?
        .into_iter()
        .filter(|b| set.get(*b).is_some())
        .collect())
}

/// The bodies the copies of feature `uid` act on where they are kept to the
/// bodies it changed: those ([`changed_bodies`]) and the copies of them this
/// pattern made (copies of a feature before it in the pattern that made the
/// body), so that each element's cut reaches that element's body
/// (mitcad#2930: a split bearing's half and its slot patterned together, the
/// slot's copy reached no body). So too the copies of a body the feature
/// itself merged into another, which is no longer there: a ball and the rod
/// that joined it to a plate, patterned together, whose rod's copy joins the
/// ball's copy as the rod did the ball.
fn kept_bodies<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    uid: FeatureUid,
    set: &BodySet<K::Shape>,
) -> Result<Vec<BodyUid>, String> {
    let changed = ctx.feature_changed_bodies(uid)?;
    let mut bodies: Vec<BodyUid> = changed
        .iter()
        .copied()
        .filter(|b| set.get(*b).is_some())
        .collect();
    // (None left: every body, as without the option.)
    if bodies.is_empty() {
        return Ok(bodies);
    }
    for made in set.made() {
        let source = ctx.pieces.made_from.get(&made);
        if !bodies.contains(&made) && source.is_some_and(|s| changed.contains(s)) {
            bodies.push(made);
        }
    }
    Ok(bodies)
}

/// The participants of feature `uid` for its copies, as the bodies are at
/// the pattern's point (mitcad#406): a participant the feature itself
/// merged into another (a join that touched both) is the body it went
/// into ([`merged_into`]), each body listed once. A participant that is not
/// there otherwise fails the pattern, saying so when the feature consumed
/// it itself (a cut that left nothing of it).
fn present_participants<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    uid: FeatureUid,
    operation: Operation,
    participants: &[BodyUid],
    set: &BodySet<K::Shape>,
) -> Result<Vec<BodyUid>, String> {
    let mut present: Vec<BodyUid> = Vec::with_capacity(participants.len());
    for (i, body) in participants.iter().enumerate() {
        let body = if set.get(*body).is_some() {
            *body
        } else {
            merged_into(ctx, uid, operation, &participants[..i], *body)?
        };
        if !present.contains(&body) {
            present.push(body);
        }
    }
    Ok(present)
}

/// The body that participant `body`, which is not there at the pattern's
/// point, went into when feature `uid` merged it. A join keeps a merged
/// body under the first of its participants among it (the others are
/// removed), so it is one of `earlier`, the participants before `body`,
/// that the feature set; of several, the one whose shape after the feature
/// holds the box of `body` before it (the smallest such box), else the
/// first. (Those are there: [`present_participants`] has checked them.)
fn merged_into<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    uid: FeatureUid,
    operation: Operation,
    earlier: &[BodyUid],
    body: BodyUid,
) -> Result<BodyUid, String> {
    let changes = ctx.feature_body_changes(uid)?;
    if !changes.iter().any(|(b, s)| *b == body && s.is_none()) {
        return Err(format!(
            "body {body} does not exist at this point of the timeline"
        ));
    }
    let name = ctx.feature_name(uid);
    let candidates: Vec<(BodyUid, &K::Shape)> = earlier
        .iter()
        .filter_map(|e| {
            changes
                .iter()
                .find_map(|(b, s)| (b == e).then_some(s.as_ref()).flatten())
                .map(|s| (*e, s))
        })
        .collect();
    if operation != Operation::Join || candidates.is_empty() {
        return Err(format!(
            "participant {body} of {name} was consumed by {name} itself"
        ));
    }
    let mut target = candidates[0].0;
    if candidates.len() > 1 {
        let before = ctx.body_before(uid, body);
        let measure = |shape: &K::Shape| ctx.kernel.enclosing_box(shape).ok().flatten();
        let holds = |outer: &BoundingBox, inner: &BoundingBox| {
            (0..3).all(|i| {
                outer.min[i] <= inner.min[i] + REACH && inner.max[i] <= outer.max[i] + REACH
            })
        };
        let volume = |b: &BoundingBox| {
            (0..3)
                .map(|i| (b.max[i] - b.min[i]).max(0.0))
                .product::<f64>()
        };
        if let Some(inner) = before.as_ref().and_then(measure) {
            let holding = candidates
                .iter()
                .filter_map(|(c, shape)| measure(shape).map(|b| (*c, b)))
                .filter(|(_, b)| holds(b, &inner))
                .min_by(|a, b| volume(&a.1).total_cmp(&volume(&b.1)));
            if let Some((c, _)) = holding {
                target = c;
            }
        }
    }
    Ok(target)
}

/// How far (mm) a mirror image may lie from the body and still count as
/// the body's own faces when the two are joined ([`combined`]).
const NEAR_COPY_SLACK: f64 = 0.1;

/// A body joined with its copy (a mirror's `combine`). The mirror image of
/// a nearly symmetric body lies on the body almost everywhere, nearly but
/// not exactly, and a boolean of the whole shapes intersects every such
/// pair of faces (minutes for free-form faces, mitcad#88): such a copy is
/// joined only where it differs from the body by more than
/// [`NEAR_COPY_SLACK`] ([`Kernel::join_near_copy`]); any other copy, and
/// with a kernel without it, the whole shapes. A body of several solids is
/// joined lump by lump and keeps the lumps the copy does not reach; the
/// result has at most one piece of the body (its solids in one compound),
/// so no solid of it is dropped (mitcad#1003).
fn combined<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    body: &K::Shape,
    copy: &K::Shape,
) -> Result<BooleanOutput<K::Shape>, String> {
    let lumps = body_lumps(ctx.kernel, body);
    let result = if lumps.len() > 1 {
        let refs: Vec<&K::Shape> = lumps.iter().collect();
        ctx.kernel.boolean(BooleanOp::Join, &refs, copy)
    } else {
        match ctx.kernel.join_near_copy(body, copy, NEAR_COPY_SLACK) {
            Ok(Some(result)) => Ok(result),
            Ok(None) | Err(KernelError::Unsupported(_)) => {
                ctx.kernel.boolean(BooleanOp::Join, &[body], copy)
            }
            Err(e) => Err(e),
        }
    }
    .map_err(|e| e.to_string())?;
    let touched = result.touched.iter().any(|t| *t);
    let mut pieces = Vec::new();
    for joined in join_pieces(ctx.kernel, result.pieces, &[lumps], &result.touched) {
        match joined {
            Joined::Body(_, shape) => pieces.push(BooleanPiece {
                shape,
                sources: vec![0],
            }),
            Joined::Stray(shape) => pieces.push(BooleanPiece {
                shape,
                sources: Vec::new(),
            }),
            // (Not with one body.)
            Joined::Merged(_) => {}
            Joined::Apart(_) => {
                return Err(
                    "the join leaves the body in several solids the kernel cannot hold in one body"
                        .to_owned(),
                );
            }
        }
    }
    Ok(BooleanOutput {
        pieces,
        touched: vec![touched],
    })
}

/// Boxes this far apart still meet (mm) when the bodies a copy reaches
/// are found ([`Joining::reached`]), as for the automatic operation.
const CONTACT_BOX_SLACK: f64 = 1.0e-5;

/// The bodies a pattern's copies join with `combine_any` (mitcad#1006), as
/// the pattern changes them.
struct Joining<S> {
    /// The bodies a copy may join, each with its shape so far and its box:
    /// those there before the pattern first, in their order, then the
    /// bodies the pattern made.
    bodies: Vec<(BodyUid, S, Option<BoundingBox>)>,
    /// The bodies there before the pattern.
    before: Vec<BodyUid>,
    /// The bodies the pattern set, in the order it first set them.
    set: Vec<BodyUid>,
}

impl<S: Clone> Joining<S> {
    fn new<K: Kernel<Shape = S>>(kernel: &K, bodies: Vec<(BodyUid, S)>) -> Self {
        Self {
            before: bodies.iter().map(|(uid, _)| *uid).collect(),
            bodies: bodies
                .into_iter()
                .map(|(uid, shape)| {
                    let around = kernel.bounding_box(&shape).ok().flatten();
                    (uid, shape, around)
                })
                .collect(),
            set: Vec::new(),
        }
    }

    /// A body the pattern makes.
    fn add<K: Kernel<Shape = S>>(&mut self, kernel: &K, uid: BodyUid, shape: S) {
        let around = kernel.bounding_box(&shape).ok().flatten();
        self.bodies.push((uid, shape, around));
        self.set.push(uid);
    }

    /// Body i's new shape.
    fn reshape<K: Kernel<Shape = S>>(&mut self, kernel: &K, i: usize, shape: S) {
        let around = kernel.bounding_box(&shape).ok().flatten();
        let uid = self.bodies[i].0;
        self.bodies[i].1 = shape;
        self.bodies[i].2 = around;
        if !self.set.contains(&uid) {
            self.set.push(uid);
        }
    }

    /// Takes out the bodies merged into others, by their positions.
    fn remove(&mut self, mut merged: Vec<usize>) {
        merged.sort_unstable();
        merged.dedup();
        for i in merged.into_iter().rev() {
            self.bodies.remove(i);
        }
    }

    /// Of the bodies, those a copy (with its box) touches or reaches into:
    /// boxes apart are apart; where the boxes of several meet, the kernel's
    /// contact test tells, and without one they all count (the join then
    /// tells).
    fn reached<K: Kernel<Shape = S>>(
        &self,
        kernel: &K,
        copy: &S,
        around: Option<BoundingBox>,
    ) -> Vec<usize> {
        let near: Vec<usize> = self
            .bodies
            .iter()
            .enumerate()
            .filter(|(_, (_, _, body))| match (&around, body) {
                (Some(a), Some(b)) => a.overlaps(b, CONTACT_BOX_SLACK),
                _ => true,
            })
            .map(|(i, _)| i)
            .collect();
        if near.len() < 2 {
            return near;
        }
        let shapes: Vec<&S> = near.iter().map(|i| &self.bodies[*i].1).collect();
        match kernel.tool_contacts(copy, &shapes) {
            Ok(contacts) if contacts.len() == near.len() => near
                .into_iter()
                .zip(contacts)
                .filter(|(_, contact)| *contact != ToolContact::Apart)
                .map(|(i, _)| i)
                .collect(),
            _ => near,
        }
    }

    /// Sets of the bodies the pattern changed or made that are still there,
    /// in the order it first set them, then removals of the bodies there
    /// before it that it merged into others.
    fn changes(self) -> Vec<BodyChange<S>> {
        let mut changes: Vec<BodyChange<S>> = self
            .set
            .iter()
            .filter_map(|uid| {
                self.bodies
                    .iter()
                    .find(|(b, _, _)| b == uid)
                    .map(|(b, shape, _)| BodyChange::Set(*b, shape.clone()))
            })
            .collect();
        changes.extend(
            self.before
                .iter()
                .filter(|uid| !self.bodies.iter().any(|(b, _, _)| b == *uid))
                .map(|uid| BodyChange::Remove(*uid)),
        );
        changes
    }
}

/// The bodies a `combine_any` copy reached (as they were named before the
/// join) and the solids of it that touch none (mitcad#1462).
type Reached<S> = (Vec<BodyUid>, Vec<S>);

/// Joins a copy with every body of `joining` it touches (`combine_any`,
/// mitcad#1006): with one of them as `combine` joins a copy with its
/// original ([`combined`]: a mirror image's near-copy join too); with
/// several in one join of their lumps, the bodies it joins together going
/// into the first of them (the bodies there before the pattern first).
/// None when it touches none; else the bodies it reached (as they were
/// named before the join) and the solids of the copy that touch none, to
/// be bodies of their own.
fn join_any<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    joining: &mut Joining<K::Shape>,
    copy: &K::Shape,
) -> Result<Option<Reached<K::Shape>>, String> {
    let around = ctx.kernel.bounding_box(copy).ok().flatten();
    let reached = joining.reached(ctx.kernel, copy, around);
    let names: Vec<BodyUid> = reached.iter().map(|i| joining.bodies[*i].0).collect();
    let mut strays = Vec::new();
    match reached[..] {
        [] => return Ok(None),
        [i] => {
            let result = combined(ctx, &joining.bodies[i].1, copy)?;
            if !result.touched[0] {
                return Ok(None);
            }
            let mut joined = None;
            for piece in result.pieces {
                if piece.sources.is_empty() {
                    strays.push(piece.shape);
                } else {
                    joined = Some(piece.shape);
                }
            }
            if let Some(shape) = joined {
                joining.reshape(ctx.kernel, i, shape);
            }
        }
        _ => {
            let mut lumps = Vec::with_capacity(reached.len());
            for i in &reached {
                lumps.push(body_lumps(ctx.kernel, &joining.bodies[*i].1));
            }
            let refs: Vec<&K::Shape> = lumps.iter().flatten().collect();
            let result = ctx
                .kernel
                .boolean(BooleanOp::Join, &refs, copy)
                .map_err(|e| e.to_string())?;
            if !result.touched.iter().any(|t| *t) {
                return Ok(None);
            }
            let mut merged = Vec::new();
            for joined in join_pieces(ctx.kernel, result.pieces, &lumps, &result.touched) {
                match joined {
                    Joined::Body(k, shape) => joining.reshape(ctx.kernel, reached[k], shape),
                    Joined::Merged(k) => merged.push(reached[k]),
                    Joined::Stray(shape) | Joined::Apart(shape) => strays.push(shape),
                }
            }
            joining.remove(merged);
        }
    }
    Ok(Some((names, strays)))
}

/// A copy of a `combine_any` pattern joined to the bodies it touches, with
/// their sheets (mitcad#1462): a copy of a sheet (`image`, its sheet) that
/// touches one sheet whole merges into it as [`crate::sheet::body_copy::joined`]
/// does; a join that makes a sheet an ordinary solid (several bodies at
/// once, a copy that is not a sheet, a copy partly apart) goes to
/// `pending`, to be settled when the bodies are final
/// ([`crate::sheet::body_copy::settle`]). `sheets` holds the sheets of the
/// bodies the copies may join, as the joins leave them. As [`join_any`]:
/// None when the copy touches none, else the solids of it that touch none.
#[allow(clippy::too_many_arguments)]
fn join_any_sheets<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    joining: &mut Joining<K::Shape>,
    sheets: &mut std::collections::BTreeMap<BodyUid, crate::sheet::SheetState>,
    pending: &mut crate::sheet::body_copy::Lost,
    source: BodyUid,
    sheet: bool,
    image: Option<&crate::sheet::SheetState>,
    key: &str,
    copy: &K::Shape,
) -> Result<Option<Vec<K::Shape>>, String> {
    let Some((reached, strays)) = join_any(ctx, joining, copy)? else {
        return Ok(None);
    };
    let target = match (reached.as_slice(), image) {
        ([target], Some(image)) if strays.is_empty() => sheets
            .get(target)
            .cloned()
            .map(|current| (*target, current, image)),
        _ => None,
    };
    if let Some((target, current, image)) = target {
        let at = joining
            .bodies
            .iter()
            .position(|(b, _, _)| *b == target)
            .ok_or("a joined body is unavailable")?;
        let (state, rebuilt) =
            crate::sheet::body_copy::joined(ctx, &current, image, key, &joining.bodies[at].1)
                .map_err(|e| {
                    format!("sheet {target} cannot be joined to the copy of {source}: {e}")
                })?;
        joining.reshape(ctx.kernel, at, rebuilt);
        sheets.insert(target, state);
        return Ok(Some(strays));
    }
    let lost: Vec<BodyUid> = reached
        .iter()
        .filter(|b| sheets.remove(*b).is_some())
        .copied()
        .collect();
    let why = if reached.len() > 1 {
        format!(
            "a copy of {source} joins several bodies at once (a copy of a sheet is joined to one \
             sheet at a time)"
        )
    } else if !strays.is_empty() && image.is_some() {
        format!("only part of a copy of {source} touches it")
    } else if sheet {
        format!("it is joined to a scaled copy of {source} (scaling changes the sheet's thickness)")
    } else {
        format!("it is joined to a copy of {source}, which is not a sheet metal body")
    };
    if !lost.is_empty() {
        pending.push((lost, why));
    }
    Ok(Some(strays))
}

/// A pattern or mirror of bodies with `combine_any` (mitcad#1006): the
/// copies of each body as it was before the pattern at the elements (the
/// bodies in their order, each at every element), each joined with every
/// body of the pattern it touches ([`join_any`]). A copy that touches none
/// is the body `<pattern>.b<k>` it is without `combine`; solids of a copy
/// that touch none while the rest of it does are bodies after those.
fn repeat_bodies_joining_any<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    bodies: &[BodyUid],
    elements: &[Element],
    skipped: &[u32],
) -> Result<FeatureOutput<K::Shape>, String> {
    let count = bodies.len() as u32;
    let mut originals = Vec::with_capacity(bodies.len());
    for body in bodies {
        let shape = ctx.body(*body)?;
        // Copies of a mesh body are not joined (mitcad#399).
        ctx.require_surfaces(*body, &shape)?;
        originals.push((*body, shape));
    }
    let mut joining = Joining::new(ctx.kernel, originals.clone());
    // The sheets of the bodies the copies may join, as the joins leave
    // them (mitcad#1462).
    let mut sheets = std::collections::BTreeMap::new();
    let mut pending = Vec::new();
    let mut sources = Vec::with_capacity(originals.len());
    for (body, _) in &originals {
        let sheet = crate::sheet::body_copy::source(ctx, *body);
        if let Some(state) = &sheet {
            sheets.insert(*body, state.clone());
        }
        sources.push(sheet);
    }
    let mut next = elements.iter().map(|e| e.index).max().unwrap_or(0) * count;
    // Each copy's body, and that of a copy's solids that stay apart
    // (mitcad#3103): their material and appearance.
    let mut made_from = std::collections::BTreeMap::new();
    let leaves_out = leaves_out_coincident(ctx);
    // Skipped copies (mitcad#547): their numbers are the elements'. Taken
    // out first, so that a later copy on a skipped copy's place is made
    // (mitcad#1832).
    let made: Vec<Element> = elements
        .iter()
        .filter(|e| !skipped.contains(&e.index))
        .copied()
        .collect();
    for (j, (body, shape)) in originals.iter().enumerate() {
        // Copies that add nothing to their body are left out (mitcad#1588).
        let left_out = if leaves_out {
            coincident_copies(ctx, shape, &made)
        } else {
            Vec::new()
        };
        for element in made.iter().filter(|e| !left_out.contains(&e.index)) {
            let instance = element.instance(ctx.uid);
            let copy = body_copy(ctx, shape, &element.transform, instance, true)?;
            let uid = BodyUid::new(ctx.uid, (element.index - 1) * count + j as u32);
            let image = sources[j]
                .as_ref()
                .filter(|_| element.transform.is_orthogonal())
                .map(|s| crate::sheet::body_copy::image(s, &element.transform, uid, &[instance]));
            let key = crate::sheet::body_copy::copy_key(*body, &[], element.index);
            let joined = join_any_sheets(
                ctx,
                &mut joining,
                &mut sheets,
                &mut pending,
                *body,
                sources[j].is_some(),
                image.as_ref(),
                &key,
                &copy,
            )?;
            match joined {
                None => {
                    made_from.insert(uid, *body);
                    joining.add(ctx.kernel, uid, copy);
                    match image {
                        Some(image) => {
                            sheets.insert(uid, image);
                        }
                        None if sources[j].is_some() => {
                            crate::sheet::body_copy::scaled(ctx, *body);
                        }
                        None => {}
                    }
                }
                Some(strays) => {
                    for stray in strays {
                        made_from.insert(BodyUid::new(ctx.uid, next), *body);
                        joining.add(ctx.kernel, BodyUid::new(ctx.uid, next), stray);
                        next += 1;
                    }
                }
            }
        }
    }
    let mut output = any_output(ctx, joining, &sheets, pending);
    output.made_from = made_from;
    Ok(output)
}

/// The output of a `combine_any` pattern: the bodies it changed or made,
/// with the sheets of those that are sheets, the sheets joins took
/// (`pending`) settled on the final bodies (mitcad#1462).
fn any_output<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    joining: Joining<K::Shape>,
    sheets: &std::collections::BTreeMap<BodyUid, crate::sheet::SheetState>,
    pending: crate::sheet::body_copy::Lost,
) -> FeatureOutput<K::Shape> {
    let changes = joining.changes();
    let sheets = {
        let results: Vec<(BodyUid, &K::Shape)> = changes
            .iter()
            .filter_map(|change| match change {
                BodyChange::Set(uid, shape) => Some((*uid, shape)),
                BodyChange::Remove(_) => None,
            })
            .collect();
        let derived = crate::sheet::body_copy::settle(ctx, pending, &results);
        results
            .iter()
            .filter_map(|(uid, _)| {
                sheets
                    .get(uid)
                    .or_else(|| derived.get(uid))
                    .map(|state| (*uid, crate::sheet::SheetChange::Set(state.clone())))
            })
            .collect()
    };
    FeatureOutput {
        changes,
        sheets,
        ..FeatureOutput::default()
    }
}

/// Adjust's copies of a feature's tool applied in one boolean operation
/// instead of one after another: the same result for a cut or a join
/// (removing and adding are associative; copies of a join that touch no
/// body are left out, as Adjust skips them) and much faster on large
/// bodies with many copies. Only taken when it makes no new body (no body
/// split apart, and no copy of a join that touches a body without merging
/// with it, mitcad#6209), so the bodies keep the ids one copy after another
/// gives them, and, for a cut, when no copy with free-form faces comes near a
/// free-form face of the bodies or of another copy ([`crosses_free_form`],
/// mitcad#2756, mitcad#2849). None when the copies are to be applied one
/// by one (the bodies unchanged).
fn all_at_once<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    set: &mut BodySet<K::Shape>,
    operation: Operation,
    participants: &[BodyUid],
    copies: &[K::Shape],
) -> Option<bool> {
    if copies.len() < 2 || !matches!(operation, Operation::Cut | Operation::Join) {
        return None;
    }
    if operation == Operation::Cut && crosses_free_form(ctx, set, participants, &[copies]) {
        return None;
    }
    let refs: Vec<&K::Shape> = copies.iter().collect();
    let tool = ctx.kernel.unite(&refs).ok()?;
    let (saved, next_body, warnings) = (set.clone(), ctx.next_body, ctx.warnings.len());
    match apply_tool_strays(ctx, set, operation, participants, &tool, false) {
        Ok(reached) if ctx.next_body == next_body => Some(reached),
        _ => {
            *set = saved;
            ctx.next_body = next_body;
            // (Those of the bodies it made; the copies one by one warn of
            // theirs.)
            ctx.warnings.truncate(warnings);
            None
        }
    }
}

/// Whether a kind of surface (as [`Kernel::faces`] names it) is free-form:
/// not a plane, cylinder, cone, sphere or torus (a sweep's, a coil's, a
/// thread's).
fn is_free_form(surface: &str) -> bool {
    !matches!(surface, "plane" | "cylinder" | "cone" | "sphere" | "torus")
}

/// Whether a shape has a face on a free-form surface ([`is_free_form`]).
/// False where the kernel cannot tell.
fn has_free_form_faces<K: Kernel>(ctx: &EvalContext<'_, K>, shape: &K::Shape) -> bool {
    ctx.kernel
        .faces(shape)
        .is_ok_and(|faces| faces.iter().any(|face| is_free_form(&face.surface)))
}

/// Whether copies to be cut out of the bodies in one operation (each
/// place's copies a list: the place's tool moved, so its first copy tells
/// its faces' kinds) are to be cut one after another instead (mitcad#2756,
/// mitcad#2849): a copy with free-form faces comes near (its box within
/// [`REACH`]) a free-form face of a participant, or another copy with
/// free-form faces. Where free-form faces of the tool and the body cross,
/// one operation can lose a section without a word: the copies of a
/// knurl's coil cut at once, crossing the other coil's grooves where the
/// groove bottoms touch tangentially, kept a groove segment (1.5 mm³) in
/// the body that the copies cut one by one take out, as the same cutters
/// one by one do. Deciding before the operation, from boxes, costs next to
/// nothing; checking points spread over the copies' faces against the
/// result after it (as mitcad#2756 did) took most of the knurl's minutes.
/// Copies of planes, cylinders, cones, spheres and tori, and free-form
/// copies apart from every other free-form face (threaded holes over a
/// plate), are cut at once as before. False for fewer than two copies, and
/// where the kernel cannot measure the boxes or the faces' kinds.
fn crosses_free_form<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    set: &BodySet<K::Shape>,
    participants: &[BodyUid],
    places: &[&[K::Shape]],
) -> bool {
    if places.iter().map(|copies| copies.len()).sum::<usize>() < 2 {
        return false;
    }
    // The boxes of the copies with free-form faces.
    let mut boxes: Vec<BoundingBox> = Vec::new();
    for copies in places {
        let Some(first) = copies.first() else {
            continue;
        };
        if !has_free_form_faces(ctx, first) {
            continue;
        }
        for copy in copies.iter() {
            match ctx.kernel.enclosing_box(copy) {
                Ok(Some(b)) => boxes.push(b),
                Ok(None) => {}
                Err(_) => return false,
            }
        }
    }
    if boxes.is_empty() {
        return false;
    }
    let near_each_other = boxes
        .iter()
        .enumerate()
        .any(|(i, a)| boxes[i + 1..].iter().any(|b| meet(a, b)));
    let crosses = near_each_other
        || set.participants(participants).into_iter().any(|body| {
            let (Ok(faces), Ok(face_boxes)) = (ctx.kernel.faces(body), ctx.kernel.face_boxes(body))
            else {
                return false;
            };
            faces.len() == face_boxes.len()
                && faces.iter().zip(&face_boxes).any(|(face, [min, max])| {
                    let face_box = BoundingBox {
                        min: *min,
                        max: *max,
                    };
                    is_free_form(&face.surface) && boxes.iter().any(|b| meet(b, &face_box))
                })
        });
    if crosses {
        trace_run(ctx, || {
            format!(
                "{} copies with free-form faces cut one by one: they come near free-form \
                 faces of {}",
                boxes.len(),
                if near_each_other {
                    "each other"
                } else {
                    "the bodies"
                }
            )
        });
    }
    crosses
}

/// Copies cut out of the bodies one after another, each on its own (as the
/// same cutters one by one cut); whether one reached a body.
fn cut_each<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    set: &mut BodySet<K::Shape>,
    participants: &[BodyUid],
    copies: &[K::Shape],
) -> Result<bool, String> {
    let mut reached = false;
    for copy in copies {
        reached |= apply_tool(ctx, set, Operation::Cut, participants, copy)?;
    }
    Ok(reached)
}

/// Adjust's copies of the feature at `place` at the elements, in their
/// order: its tool rebuilt at each copy's place where the feature can
/// ([`super::Evaluate::placed_tool`]; for rigid motions, and for
/// reflections where every step that reflects it is a mirror's that
/// rebuilds, [`rebuilds_step`]: an extrusion, mitcad#2430, a rib or a web,
/// mitcad#2431), else `stored`, the tool it left, moved there (None: the
/// design suppresses the feature, which a table pattern's rows build,
/// mitcad#2691). The rebuilt
/// tool sees the bodies of `set`, as the pattern has made them so far
/// (mitcad#2380: a hole through all of a flange the pattern copied before
/// it goes through that copy of the flange).
pub(super) fn adjust_copies<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    set: &BodySet<K::Shape>,
    entry: &FeatureEntry,
    place: &Placed,
    stored: Option<&K::Shape>,
    elements: &[Element],
) -> Result<Vec<K::Shape>, String> {
    let now: Vec<(BodyUid, K::Shape)> = set
        .uids()
        .into_iter()
        .filter_map(|uid| set.get(uid).map(|shape| (uid, shape.clone())))
        .collect();
    let outer = ctx.pattern_bodies.replace(now);
    let copies = adjust_copies_among(ctx, entry, place, stored, elements);
    ctx.pattern_bodies = outer;
    copies.map(|all| all.into_iter().flatten().collect())
}

/// Of [`adjust_copies`], only the tools rebuilt at their places, in the
/// elements' order: None for an element where the copy is `stored` moved
/// there, which is not made (mitcad#2815: the build-once of
/// `copy_once.rs` compares the rebuilt tools alone with the moved ones; a
/// moved copy is the moved tool by construction).
pub(super) fn adjust_rebuilt<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    set: &BodySet<K::Shape>,
    entry: &FeatureEntry,
    place: &Placed,
    elements: &[Element],
) -> Result<Vec<Option<K::Shape>>, String> {
    let now: Vec<(BodyUid, K::Shape)> = set
        .uids()
        .into_iter()
        .filter_map(|uid| set.get(uid).map(|shape| (uid, shape.clone())))
        .collect();
    let outer = ctx.pattern_bodies.replace(now);
    let copies = adjust_copies_among(ctx, entry, place, None, elements);
    ctx.pattern_bodies = outer;
    copies
}

/// [`adjust_copies`] with the pattern's bodies in `ctx`; an element whose
/// tool is not rebuilt gets `stored` moved there, or None without it.
fn adjust_copies_among<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    entry: &FeatureEntry,
    place: &Placed,
    stored: Option<&K::Shape>,
    elements: &[Element],
) -> Result<Vec<Option<K::Shape>>, String> {
    // The place's steps, composed: where the copy at an element goes is
    // the element's transform after them.
    let at = place.at();
    // A mirror rebuilds the tools it reflects too (mitcad#2430), and so
    // does a pattern at the places a mirror among its features reflects
    // them to (mitcad#2432).
    let steps_rebuild = place
        .steps
        .iter()
        .all(|(step, instance)| rebuilds_step(ctx, step, instance.feature));
    // A table pattern's rows (mitcad#2691): each copy's tool is built with
    // its row's values; a row whose tool fails makes no copy and says so.
    let rows = ctx.table_rows.clone();
    // A copy of a pattern's copy that steps parameters (mitcad#5454): built
    // with its values, on those of this pattern's copy (its row) where it
    // has its own.
    let sketches = if place.values.is_empty() {
        Vec::new()
    } else {
        super::table_pattern::sketches_of(
            ctx,
            &PatternObjects::Features {
                features: vec![place.feature],
            },
        )
    };
    let mut copies = Vec::with_capacity(elements.len());
    for element in elements {
        let instance = element.instance(ctx.uid);
        let transform = element.transform.after(&at);
        let rebuilds = transform.is_rigid()
            || (transform.is_orthogonal()
                && steps_rebuild
                && rebuilds_step(ctx, &element.transform, ctx.uid));
        // A Size per Step's smaller or larger copy (mitcad#5626), scaled
        // about where the tool meets its face: built again at its place
        // with its own sizes scaled where the feature can (a hole keeps its
        // start on the face, its depth and its extent; its diameters
        // scale). Scaled across a pattern only (mitcad#5710), alike with
        // that plane's factor.
        let factor = if rebuilds {
            None
        } else {
            rebuilt_factor(&transform).filter(|_| scaled_at_contact(ctx, place, &element.transform))
        };
        let row = rows.as_ref().and_then(|rows| rows.get(element.index));
        let own;
        let row = if place.values.is_empty() {
            row
        } else {
            let label = element.index.to_string();
            match super::pattern_steps::values_on(ctx, row, &label, &place.values, &sketches) {
                Ok(values) => {
                    own = values;
                    Some(&own)
                }
                Err(why) => {
                    ctx.warn(format!("copy {label} is left out: {why}"));
                    continue;
                }
            }
        };
        let placed = match row {
            Some(row) => super::table_pattern::row_tool(ctx, row, entry, place.feature, &transform),
            None if rebuilds => {
                entry
                    .def
                    .evaluator::<K>()
                    .placed_tool(ctx, place.feature, &transform)
            }
            None => match factor {
                Some(factor) => {
                    entry
                        .def
                        .evaluator::<K>()
                        .scaled_tool(ctx, place.feature, &transform, factor)
                }
                None => None,
            },
        };
        let placed = match (placed, row) {
            (Some(Err(e)), Some(row))
                if !KernelError::is_out_of_memory(&e) && !e.contains("canceled") =>
            {
                ctx.warn(row.failed(&e));
                continue;
            }
            // A scaled copy that cannot be built at its size (mitcad#5645:
            // a tapped hole's thread with no standard size that small) is
            // left out and says why; the other copies build.
            (Some(Err(e)), None)
                if factor.is_some()
                    && !KernelError::is_out_of_memory(&e)
                    && !e.contains("canceled") =>
            {
                ctx.warn(format!("copy {} is left out: {e}", element.index));
                continue;
            }
            (placed, _) => placed,
        };
        // (Whether the tool is built again at the place, for the trace.)
        let rebuilt = placed.is_some();
        let copy = match (placed, stored) {
            (Some(tool), _) => Some(placed_copy(
                ctx,
                &tool.map_err(|e| format!("element {}: {e}", element.index))?,
                &place.steps,
                &element.transform,
                instance,
                true,
            )?),
            (None, Some(stored)) => Some(placed_copy(
                ctx,
                stored,
                &place.steps,
                &element.transform,
                instance,
                false,
            )?),
            // A feature the design suppresses that cannot build its tool
            // again: no original to move to the row's place (mitcad#2691).
            (None, None) if row.is_some() || entry.suppressed => {
                let why = format!(
                    "{} is suppressed in the design and cannot be built again with the row's \
                     values",
                    entry.name
                );
                match row {
                    Some(row) => {
                        ctx.warn(row.without(&why));
                        continue;
                    }
                    None => return Err(format!("{} is suppressed", entry.name)),
                }
            }
            // Only the rebuilt tools asked for (adjust_rebuilt): none here.
            (None, None) => None,
        };
        // Where the copy is, for the element's dot (mitcad#3050): a tool
        // rebuilt at its place may end elsewhere than the original moved.
        if let Some(copy) = &copy {
            record_copy_box(ctx, element.index, copy);
            if pattern_trace_on() {
                let (index, shape) = (element.index, shape_trace(ctx, copy));
                if rebuilt {
                    trace!(
                        ctx,
                        place.feature, "adjust: element {index}: rebuilt: {shape}"
                    );
                } else {
                    trace!(
                        ctx,
                        place.feature, "adjust: element {index}: moved: {shape}"
                    );
                }
            }
        }
        copies.push(copy);
    }
    Ok(copies)
}

/// Whether a step of a copy's place, `step` made by feature `by` (the
/// feature being evaluated, or a pattern or mirror among its features that
/// put the original there), lets Adjust rebuild the tool at the place
/// rather than move the finished one: a rigid motion does; a reflection
/// does where `by` is a mirror with `compute` `adjust` stored, as a mirror
/// made or edited since mitcad#2430 has it
/// ([`super::MirrorDef::rebuilds_reflected_tools`]), so that a pattern of
/// such a mirror rebuilds the mirrored tool at each copy too
/// (mitcad#2432). A reflection by a mirror saved before or with
/// `identical`, and a scaled step, move the finished tool as before. The
/// copy's whole placement is rigid or orthogonal besides
/// ([`adjust_copies`]): two reflections are a rigid motion, which every
/// pattern rebuilds at.
fn rebuilds_step<K: Kernel>(ctx: &EvalContext<'_, K>, step: &Transform, by: FeatureUid) -> bool {
    step.is_rigid()
        || (step.is_orthogonal()
            && ctx.feature_entry(by).is_ok_and(|entry| {
                matches!(&entry.def, FeatureDef::Mirror(mirror) if mirror.rebuilds_reflected_tools())
            }))
}

/// Whether a pattern scales its copies of features about where their
/// tools meet their faces (mitcad#5626): a Size per Step without a scale
/// ([`first_center`] `at_contact`). A pattern's, mirror's or scale
/// pattern's `scale` keeps the centre of mass, as the Scaled
/// transformation of the designs imported with it has it, unless its
/// `scale_about` is contact (mitcad#5630).
pub(crate) fn scales_at_contact(def: &FeatureDef) -> bool {
    match scale_params(def) {
        Some(spec) => spec.about == ScaleAbout::Contact && spec.center.is_none(),
        None => super::pattern_steps::steps_sizes(def),
    }
}

/// Whether the copy at `place` by `element` of the pattern being evaluated
/// is scaled only where a Size per Step scales about where the tools meet
/// their faces ([`scales_at_contact`]): each step that is not a rigid
/// motion made by such a pattern.
fn scaled_at_contact<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    place: &Placed,
    element: &Transform,
) -> bool {
    let by = |step: &Transform, uid: FeatureUid| {
        step.is_rigid()
            || ctx
                .feature_entry(uid)
                .is_ok_and(|entry| scales_at_contact(&entry.def))
    };
    place
        .steps
        .iter()
        .all(|(step, instance)| by(step, instance.feature))
        && by(element, ctx.uid)
}

/// The factor a hole's diameters take where its copy at `place` by `element`
/// is of another size and built again, its depth its own, as
/// [`adjust_copies_among`] builds it: scaled about where its tool meets its
/// face, with no values of its own. None where the finished hole is moved or
/// scaled whole. For the thread on the copy's wall (mitcad#6741).
pub(super) fn built_again_factor<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    place: &Placed,
    element: &Element,
) -> Option<f64> {
    let transform = element.transform.after(&place.at());
    let own_values = !place.values.is_empty()
        || ctx
            .table_rows
            .as_ref()
            .is_some_and(|rows| rows.get(element.index).is_some());
    if transform.is_orthogonal() || own_values || !scaled_at_contact(ctx, place, &element.transform)
    {
        return None;
    }
    rebuilt_factor(&transform)
}

/// The factor a hole's diameters take where its copy at `transform`, scaled
/// about where the tool meets its face, is built again: a uniform scale's
/// ([`similarity_factor`]) or that within a plane ([`in_plane_factor`]).
/// (`document/copied_holes.rs` reads it back for a hole's callout,
/// mitcad#6723.)
pub(crate) fn rebuilt_factor(transform: &Transform) -> Option<f64> {
    similarity_factor(transform).or_else(|| in_plane_factor(transform))
}

/// The uniform factor of a rigid motion with a uniform scale (a scaled
/// copy's placement, mitcad#5626); None for another transform.
fn similarity_factor(transform: &Transform) -> Option<f64> {
    let determinant = transform.determinant();
    if !determinant.is_finite() || determinant <= 0.0 {
        return None;
    }
    let factor = determinant.cbrt();
    Transform::scale([0.0; 3], [1.0 / factor; 3])
        .after(transform)
        .is_rigid()
        .then_some(factor)
}

/// The factor of a rigid motion after a scale within a plane, lengths
/// along its normal kept (a copy of a pattern that scales across itself
/// only, mitcad#5710, [`Transform::scale_in_plane`]); None for another
/// transform (a similarity included). Its linear part L = R S has
/// Lᵀ L = S² = s² I + (1 − s²) n nᵀ: n is found from that.
fn in_plane_factor(transform: &Transform) -> Option<f64> {
    let determinant = transform.determinant();
    if !determinant.is_finite() || determinant <= 0.0 {
        return None;
    }
    let s = determinant.sqrt();
    if (s - 1.0).abs() < 1e-9 {
        return None;
    }
    let m = &transform.linear;
    // (Lᵀ L − s² I) / (1 − s²): n nᵀ.
    let outer: [[f64; 3]; 3] = std::array::from_fn(|r| {
        std::array::from_fn(|c| {
            let product: f64 = (0..3).map(|k| m[k][r] * m[k][c]).sum();
            (product - s * s * f64::from(u8::from(r == c))) / (1.0 - s * s)
        })
    });
    let column = (0..3).max_by(|a, b| outer[*a][*a].total_cmp(&outer[*b][*b]))?;
    let normal = mitcad_vec3::unit(outer[column])?;
    let undo = Transform::scale_in_plane([0.0; 3], normal, 1.0 / s)?;
    transform.after(&undo).is_rigid().then_some(s)
}

/// Whether a pattern's copies of `places` include holes it builds again
/// with their diameters scaled (mitcad#5626, [`adjust_copies_among`]):
/// the pattern, or one whose copies put a place there, scales about where
/// the tools meet their faces. Such copies are built in their places
/// whatever the Compute Option, as Adjust builds them.
fn rebuilds_scaled<K: Kernel>(ctx: &EvalContext<'_, K>, places: &[Placed]) -> bool {
    let scales = |uid: FeatureUid| {
        ctx.feature_entry(uid)
            .is_ok_and(|entry| scales_at_contact(&entry.def))
    };
    places.iter().any(|place| {
        ctx.feature_entry(place.feature)
            .is_ok_and(|entry| matches!(&entry.def, FeatureDef::Hole(_)))
            && (scales(ctx.uid) || place.steps.iter().any(|(_, i)| scales(i.feature)))
    })
}

/// Whether a thread is among `places` and a copy at `elements` is of another
/// size than its original (mitcad#6741).
fn rethreads_scaled<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    places: &[Placed],
    elements: &[Element],
) -> bool {
    places.iter().any(|place| {
        ctx.feature_entry(place.feature)
            .is_ok_and(|entry| matches!(&entry.def, FeatureDef::Thread(_)))
            && elements
                .iter()
                .any(|e| !e.transform.after(&place.at()).is_orthogonal())
    })
}

/// The tool moved through a place's steps (none for the pattern's own
/// objects), then to every element, one copy each.
pub(super) fn moved_list<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    tool: &K::Shape,
    steps: &[(Transform, Instance)],
    elements: &[Element],
) -> Result<Vec<K::Shape>, String> {
    elements
        .iter()
        .map(|element| {
            let instance = element.instance(ctx.uid);
            placed_copy(ctx, tool, steps, &element.transform, instance, false)
        })
        .collect()
}

/// The tool moved through a place's steps (none for the pattern's own
/// objects), then to every element, as one shape. With `reach` (a cut)
/// only the copies [`reaching`] keeps; None when it keeps none.
fn moved_copies<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    tool: &K::Shape,
    steps: &[(Transform, Instance)],
    elements: &[Element],
    reach: Option<(&BodySet<K::Shape>, &[BodyUid])>,
) -> Result<Option<K::Shape>, String> {
    let copies = reached_copies(ctx, tool, steps, elements, reach)?;
    united(ctx, &copies)
}

/// The copies [`moved_copies`] unites: the tool moved through a place's
/// steps, then to every element, one copy each; with `reach` (a cut) only
/// those [`reaching`] keeps.
fn reached_copies<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    tool: &K::Shape,
    steps: &[(Transform, Instance)],
    elements: &[Element],
    reach: Option<(&BodySet<K::Shape>, &[BodyUid])>,
) -> Result<Vec<K::Shape>, String> {
    let copies = moved_list(ctx, tool, steps, elements)?;
    Ok(match reach {
        Some((set, participants)) => reaching(ctx, set, participants, copies),
        None => copies,
    })
}

/// The copies as one shape: none for none, the copy itself for one, else
/// their union.
fn united<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    copies: &[K::Shape],
) -> Result<Option<K::Shape>, String> {
    match copies {
        [] => Ok(None),
        [copy] => Ok(Some(copy.clone())),
        _ => {
            let refs: Vec<&K::Shape> = copies.iter().collect();
            ctx.kernel.unite(&refs).map(Some).map_err(|e| e.to_string())
        }
    }
}

/// How near (mm) the faces of two copies lie to each other, and their
/// centres of mass, where they are the same solid at the same place
/// ([`coincident_copies`]).
const SAME_PLACE: f64 = 1e-5;

/// How far apart, relative to their size (at least 1 mm), the tight boxes
/// of two copies may be where they are the same solid ([`same_solid`]):
/// only a first test, the faces decide.
const SAME_BOX: f64 = 1e-4;

/// Whether the feature being evaluated leaves out the copies that add
/// nothing ([`coincident_copies`], mitcad#1588): the patterns do; mirrors,
/// scale patterns and Pattern at Points keep every copy.
fn leaves_out_coincident<K: Kernel>(ctx: &EvalContext<'_, K>) -> bool {
    ctx.feature_entry(ctx.uid).is_ok_and(|entry| {
        matches!(
            entry.def,
            FeatureDef::RectangularPattern(_)
                | FeatureDef::CircularPattern(_)
                | FeatureDef::PathPattern(_)
        )
    })
}

/// The elements of `elements` whose copy of `shape` adds nothing
/// (mitcad#1588): the same solid at the same place as `shape` itself (a
/// body of revolution turned about its own axis) or as the copy at an
/// earlier element of the list that is kept (two products of a two-axis
/// pattern that land on one place). Their element numbers, in order.
///
/// Only copies that turn or mirror `shape` (orthogonal transforms other
/// than a translation) can land where another one is. A copy is compared
/// with another only when its centre of mass lands within [`SAME_PLACE`]
/// of the other's; it is then the same solid when every point the kernel
/// spreads over the faces of either lies within [`SAME_PLACE`] of the
/// faces of the other ([`Kernel::face_points`],
/// [`Kernel::boundary_distances`]), whatever their surfaces'
/// parametrizations (two spheres with different poles are one sphere).
/// None where the kernel cannot measure: the copies are then made as
/// before.
fn coincident_copies<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: &K::Shape,
    elements: &[Element],
) -> Vec<u32> {
    let turned = |t: &Transform| t.is_orthogonal() && t.linear != Transform::IDENTITY.linear;
    if !elements.iter().any(|e| turned(&e.transform)) {
        return Vec::new();
    }
    let Ok(properties) = ctx.kernel.mass_properties(shape) else {
        return Vec::new();
    };
    let center = properties.center;
    let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() <= SAME_PLACE);
    // The places kept so far: the original's (None) and the kept copies'
    // (their position in `elements`), each with its centre.
    let mut kept: Vec<(Option<usize>, [f64; 3])> = vec![(None, center)];
    let mut copies: Vec<Option<K::Shape>> = vec![None; elements.len()];
    let mut out = Vec::new();
    for (i, element) in elements.iter().enumerate() {
        let at = element.transform.apply_point(center);
        let candidates: Vec<Option<usize>> = if turned(&element.transform) {
            kept.iter()
                .filter(|(_, c)| near(at, *c))
                .map(|(k, _)| *k)
                .collect()
        } else {
            Vec::new()
        };
        let mut same = false;
        if !candidates.is_empty() {
            let Ok(copy) = ctx.kernel.transform_shape(shape, &element.transform, None) else {
                kept.push((Some(i), at));
                continue;
            };
            for candidate in candidates {
                let other = match candidate {
                    None => Some(shape.clone()),
                    Some(j) => {
                        if copies[j].is_none() {
                            copies[j] = ctx
                                .kernel
                                .transform_shape(shape, &elements[j].transform, None)
                                .ok();
                        }
                        copies[j].clone()
                    }
                };
                if other.is_some_and(|other| same_solid(ctx, &copy, &other)) {
                    same = true;
                    break;
                }
            }
            copies[i] = Some(copy);
        }
        if same {
            out.push(element.index);
        } else {
            kept.push((Some(i), at));
        }
    }
    out
}

/// Whether two shapes are the same solid at the same place: their tight
/// boxes agree (within [`SAME_BOX`] of their size), and the points the
/// kernel spreads over the faces of each lie on the faces of the other
/// (within [`SAME_PLACE`]). False where the kernel cannot tell (no box: a
/// kernel that answers the face points by the faces' names alone, as the
/// importers' test kernels do, cannot tell solids apart by them).
fn same_solid<K: Kernel>(ctx: &EvalContext<'_, K>, a: &K::Shape, b: &K::Shape) -> bool {
    let (Ok(Some(box_a)), Ok(Some(box_b))) =
        (ctx.kernel.bounding_box(a), ctx.kernel.bounding_box(b))
    else {
        return false;
    };
    let size = (0..3)
        .map(|i| box_a.max[i] - box_a.min[i])
        .fold(0.0, f64::max);
    let slack = SAME_BOX * size.max(1.0);
    if !(0..3).all(|i| {
        (box_a.min[i] - box_b.min[i]).abs() <= slack && (box_a.max[i] - box_b.max[i]).abs() <= slack
    }) {
        return false;
    }
    let on = |from: &K::Shape, to: &K::Shape| {
        let Ok(faces) = ctx.kernel.face_points(from) else {
            return false;
        };
        let points: Vec<[f64; 3]> = faces.into_iter().flat_map(|f| f.points).collect();
        !points.is_empty()
            && ctx
                .kernel
                .boundary_distances(to, &points)
                .is_ok_and(|d| d.len() == points.len() && d.iter().all(|d| *d <= SAME_PLACE))
    };
    on(a, b) && on(b, a)
}

/// [`coincident_copies`] of a shape that a place's steps (patterns among
/// the features) move first.
fn coincident_placed_copies<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: &K::Shape,
    steps: &[(Transform, Instance)],
    elements: &[Element],
) -> Vec<u32> {
    let mut placed = shape.clone();
    for (t, _) in steps {
        match ctx.kernel.transform_shape(&placed, t, None) {
            Ok(moved) => placed = moved,
            Err(_) => return Vec::new(),
        }
    }
    coincident_copies(ctx, &placed, elements)
}

/// The copies of the features at `places` that add nothing (mitcad#1588,
/// [`coincident_copies`]) taken out of each place's elements: the copies
/// of the tools of features that join, cut, intersect or make bodies, at
/// each place (fillets, chamfers, sheet features and scoped cuts keep
/// theirs). `per_place` as [`Copying::per_place`]; it stays None when no
/// copy is left out. A place whose tool cannot be read keeps its copies
/// (the copying then says what is wrong).
fn without_coincident<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    places: &[Placed],
    elements: &[Element],
    per_place: Option<Vec<Vec<Element>>>,
) -> Option<Vec<Vec<Element>>> {
    let mut own = per_place
        .clone()
        .unwrap_or_else(|| places.iter().map(|_| elements.to_vec()).collect());
    let mut changed = false;
    for (list, place) in own.iter_mut().zip(places) {
        let Ok(entry) = ctx.feature_entry(place.feature) else {
            continue;
        };
        if is_dressup(&entry.def)
            || changes_sheet(&entry.def)
            || makes_sheets(&entry.def)
            || entry.def.active_cut_scope().is_some()
            || !matches!(replay_tool_definition(&entry), Ok(Some(_)))
        {
            continue;
        }
        let Ok(tool) = ctx.feature_tool(place.feature) else {
            continue;
        };
        let left_out = coincident_placed_copies(ctx, &tool, &place.steps, list);
        if !left_out.is_empty() {
            list.retain(|e| !left_out.contains(&e.index));
            changed = true;
        }
    }
    if changed { Some(own) } else { per_place }
}

/// How far (mm) the boxes of copies may be from a body's box and still be
/// kept by [`reaching`]: wider than the tolerances a boolean operation
/// works with.
pub(super) const REACH: f64 = 0.1;

/// Whether a pattern's copies of cuts at `places` are scaled by a Size per
/// Step ([`scales_at_contact`]): its own, or one whose copies put a place
/// there ([`Copying::checks_voids`], mitcad#5626).
fn checks_voids<K: Kernel>(ctx: &EvalContext<'_, K>, places: &[Placed]) -> bool {
    let scales = |uid: FeatureUid| {
        ctx.feature_entry(uid)
            .is_ok_and(|entry| scales_at_contact(&entry.def))
    };
    scales(ctx.uid)
        || places.iter().any(|place| {
            place
                .steps
                .iter()
                .any(|(step, i)| !step.is_rigid() && scales(i.feature))
        })
}

/// A scaled copy of a cut (mitcad#5626) without the copies that lie wholly
/// inside a body and open none of its faces ([`closed_void`]): such a copy
/// would leave a hidden void, so it is left out and the pattern says so.
/// The copies kept, and whether any was left out.
fn without_voids<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    set: &BodySet<K::Shape>,
    participants: &[BodyUid],
    name: &str,
    copies: Vec<K::Shape>,
) -> (Vec<K::Shape>, bool) {
    let made = copies.len();
    let kept: Vec<K::Shape> = copies
        .into_iter()
        .filter(|copy| !closed_void(ctx, set, participants, copy))
        .collect();
    let left = made - kept.len();
    match left {
        0 => {}
        1 => ctx.warn(format!(
            "a scaled copy of {name} lies wholly inside the body and opens none of its faces: \
             it is left out"
        )),
        n => ctx.warn(format!(
            "{n} scaled copies of {name} lie wholly inside the body and open none of its \
             faces: they are left out"
        )),
    }
    (kept, left > 0)
}

/// Whether a cut's copy would only make a closed void (mitcad#5626): it
/// takes material from a participant whose box it meets, and from each
/// such body it takes its whole volume while the body's area grows by its
/// whole area (all its faces become the void's: none opens a face of the
/// body). False where something cannot be measured.
fn closed_void<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    set: &BodySet<K::Shape>,
    participants: &[BodyUid],
    copy: &K::Shape,
) -> bool {
    // Shares of the copy's volume and area within which measures agree.
    const SHARE: f64 = 1e-5;
    let kernel = ctx.kernel;
    let (Ok(tool), Ok(Some(reach))) = (kernel.mass_properties(copy), kernel.enclosing_box(copy))
    else {
        return false;
    };
    let measured = |value: f64| value.is_finite() && value > 0.0;
    if !measured(tool.volume) || !measured(tool.area) {
        return false;
    }
    let mut inside = false;
    for body in set.participants(participants) {
        let Ok(Some(found)) = kernel.enclosing_box(body) else {
            return false;
        };
        if !found.overlaps(&reach, 0.0) {
            continue;
        }
        let (Ok(before), Ok(cut)) = (
            kernel.mass_properties(body),
            kernel.boolean(BooleanOp::Cut, &[body], copy),
        ) else {
            return false;
        };
        if !cut.touched.first().copied().unwrap_or(false) {
            continue;
        }
        let (mut volume, mut area) = (0.0, 0.0);
        for piece in cut.pieces.iter().filter(|p| p.sources.contains(&0)) {
            let Ok(after) = kernel.mass_properties(&piece.shape) else {
                return false;
            };
            volume += after.volume;
            area += after.area;
        }
        let taken = before.volume - volume;
        if taken.abs() <= SHARE * tool.volume {
            // It takes nothing from this body.
            continue;
        }
        let grown = area - before.area;
        if (taken - tool.volume).abs() > SHARE * tool.volume
            || (grown - tool.area).abs() > SHARE * tool.area
        {
            // It opens a face of this body, or lies partly outside it.
            return false;
        }
        inside = true;
    }
    inside
}

/// The copies a cut (or Adjust's join, which skips copies that reach no
/// body) needs, in their order: the others change no body. Copies whose
/// boxes come within [`REACH`] of each other form a group (their union can
/// merge their faces, so a group is kept or left out whole), and a group is
/// kept when one of its copies' boxes comes within [`REACH`] of the box of
/// a participant ([`BodySet::participants`]). A large pattern of holes over
/// a round plate has most copies off the plate, and uniting and cutting
/// with them took most of its time. All copies when a box cannot be
/// measured.
pub(super) fn reaching<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    set: &BodySet<K::Shape>,
    participants: &[BodyUid],
    copies: Vec<K::Shape>,
) -> Vec<K::Shape> {
    // (Boxes that hold the shapes: the tight ones of a body of thousands of
    // spline faces took half of a pattern's time.)
    let measure = |shape: &K::Shape| ctx.kernel.enclosing_box(shape).map_err(|_| ());
    let Ok(boxes) = copies.iter().map(measure).collect::<Result<Vec<_>, ()>>() else {
        return copies;
    };
    let Ok(bodies) = set
        .participants(participants)
        .into_iter()
        .map(measure)
        .collect::<Result<Vec<_>, ()>>()
    else {
        return copies;
    };
    let bodies: Vec<BoundingBox> = bodies.into_iter().flatten().collect();
    let near = |a: &BoundingBox, b: &BoundingBox| {
        (0..3).all(|i| a.min[i] <= b.max[i] + REACH && b.min[i] <= a.max[i] + REACH)
    };
    // Groups of copies with touching boxes (a copy without a box is kept),
    // found by sweeping the boxes along x.
    let mut group: Vec<usize> = (0..copies.len()).collect();
    fn root(group: &mut [usize], mut i: usize) -> usize {
        while group[i] != i {
            group[i] = group[group[i]];
            i = group[i];
        }
        i
    }
    let mut order: Vec<usize> = (0..copies.len()).filter(|&i| boxes[i].is_some()).collect();
    let low = |i: usize| boxes[i].as_ref().map_or(f64::NEG_INFINITY, |b| b.min[0]);
    order.sort_by(|&a, &b| low(a).total_cmp(&low(b)));
    for (k, &i) in order.iter().enumerate() {
        let a = boxes[i].as_ref().expect("measured");
        for &j in &order[k + 1..] {
            let b = boxes[j].as_ref().expect("measured");
            if b.min[0] > a.max[0] + REACH {
                break;
            }
            if near(a, b) {
                let (ri, rj) = (root(&mut group, i), root(&mut group, j));
                group[ri] = rj;
            }
        }
    }
    let mut kept = vec![false; copies.len()];
    for (i, copy_box) in boxes.iter().enumerate() {
        let reaches = match copy_box {
            Some(b) => bodies.iter().any(|body| near(b, body)),
            None => true,
        };
        if reaches {
            let r = root(&mut group, i);
            kept[r] = true;
        }
    }
    let keep: Vec<bool> = (0..copies.len())
        .map(|i| kept[root(&mut group, i)])
        .collect();
    copies
        .into_iter()
        .zip(keep)
        .filter_map(|(copy, keep)| keep.then_some(copy))
        .collect()
}

/// How [`Copying::by_places`] goes on at a place ([`Copying::together`]).
enum Together {
    /// So many places were applied in one operation.
    Applied(usize),
    /// No run here: the place goes on its own.
    No,
}

/// A place of a run applied in one operation ([`Copying::together`]).
struct RunPlace<S> {
    /// Its number among the pattern's places.
    index: usize,
    operation: Operation,
    /// The body it joins or cuts.
    body: BodyUid,
    /// The copies the operation gets ([`reaching`] has left out those that
    /// stay away from the body where [`Copying::place`] leaves them out),
    /// and the tool they make (united, as [`Copying::place`] unites them).
    copies: Vec<S>,
    tool: S,
    /// The boxes of all the place's copies.
    boxes: Vec<BoundingBox>,
}

/// Whether patterns apply runs of their features in one operation
/// ([`Copying::together`]); `MITCAD_NO_PATTERN_RUNS=1` turns it off, for
/// comparisons.
fn runs_enabled() -> bool {
    std::env::var_os("MITCAD_NO_PATTERN_RUNS").is_none_or(|v| v.is_empty() || v == "0")
}

/// Whether two boxes come within [`REACH`] of each other.
pub(super) fn meet(a: &BoundingBox, b: &BoundingBox) -> bool {
    (0..3).all(|i| a.min[i] <= b.max[i] + REACH && b.min[i] <= a.max[i] + REACH)
}

/// Whether no box of `a` comes within [`REACH`] of a box of `b`.
fn apart(a: &[BoundingBox], b: &[BoundingBox]) -> bool {
    !a.iter().any(|x| b.iter().any(|y| meet(x, y)))
}

/// Whether some face of `copy` is a face of `result` (or pieces of one), by
/// their names; false when the kernel cannot tell.
fn has_faces_of<K: Kernel>(ctx: &EvalContext<'_, K>, result: &K::Shape, copy: &K::Shape) -> bool {
    let Ok(faces) = ctx.kernel.faces(copy) else {
        return false;
    };
    faces
        .iter()
        .flat_map(|f| f.names.iter())
        .filter_map(|name| name.parse::<FaceName>().ok())
        .any(|name| ctx.kernel.count_faces(result, &name).is_ok_and(|n| n > 0))
}

/// Whether each face of `target` that became several faces of `result`
/// has the copies of one place of the run only near its box
/// ([`Copying::together`]); otherwise why not. `name` names the run's
/// places for the reason.
fn splits_of_one_place<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    target: &K::Shape,
    result: &K::Shape,
    run: &[RunPlace<K::Shape>],
    name: impl Fn(usize) -> String,
) -> Result<(), String> {
    let Ok(faces) = ctx.kernel.faces(target) else {
        return Err("the body's faces unknown".to_owned());
    };
    let mut split = Vec::new();
    for (i, face) in faces.iter().enumerate() {
        // The pieces of a face number each of its names alike; a face
        // without a name gives pieces without one.
        let Some(text) = face.names.first() else {
            continue;
        };
        let Ok(name) = text.parse::<FaceName>() else {
            return Err(format!("face name {text} unread"));
        };
        match (
            ctx.kernel.count_faces(target, &name),
            ctx.kernel.count_faces(result, &name),
        ) {
            (Ok(before), Ok(after)) if after <= before => {}
            (Ok(_), Ok(_)) => split.push(i),
            _ => {
                return Err(crate::notice::placed(
                    "a face is not found",
                    crate::notice::NoticePlace::face(text.to_string()),
                    format!("face {text} not found"),
                ));
            }
        }
    }
    if split.is_empty() {
        return Ok(());
    }
    let boxes = match ctx.kernel.face_boxes(target) {
        Ok(boxes) if boxes.len() == faces.len() => boxes,
        _ => return Err("the body's face boxes unknown".to_owned()),
    };
    for i in split {
        let [min, max] = boxes[i];
        let face = BoundingBox { min, max };
        let near: Vec<String> = (0..run.len())
            .filter(|m| run[*m].boxes.iter().any(|b| meet(b, &face)))
            .map(&name)
            .collect();
        if near.len() > 1 {
            return Err(format!(
                "face {} split near the copies of {}",
                faces[i].names.first().map_or("", String::as_str),
                near.join(", ")
            ));
        }
    }
    Ok(())
}

/// The faces of a run's body near the copies of its places, foreseeing
/// before the operation whether the run splits a face near the copies of
/// two places ([`Copying::together`]): the body's face boxes (none known:
/// nothing foreseen, the check after the operation decides), and for each
/// face the first place near it and whether a place near it may split it.
/// A copy may split a face unless it stands inside it: the face is flat
/// (its box no thicker than [`REACH`] along an axis) and the copy's box
/// lies inside the face's box across it, more than [`REACH`] from its
/// sides. (Inside, a copy makes a hole or a boss in the face, and splits
/// it only in rare shapes, such as a ring; the check after the operation
/// finds those.)
struct SharedFaces {
    boxes: Vec<BoundingBox>,
    near: Vec<Option<(usize, bool)>>,
}

impl SharedFaces {
    fn of<K: Kernel, S>(
        ctx: &EvalContext<'_, K>,
        set: &BodySet<K::Shape>,
        first: &RunPlace<S>,
    ) -> Self {
        let boxes: Vec<BoundingBox> = set
            .get(first.body)
            .and_then(|body| ctx.kernel.face_boxes(body).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|[min, max]| BoundingBox { min, max })
            .collect();
        let mut shared = Self {
            near: vec![None; boxes.len()],
            boxes,
        };
        // The first place cannot conflict with itself.
        let _ = shared.add(first);
        shared
    }

    /// Adds the place's copies; the first face near them and an earlier
    /// place's copies that one of them may split, with that place's index.
    fn add<S>(&mut self, place: &RunPlace<S>) -> Result<(), (usize, usize)> {
        for (f, face) in self.boxes.iter().enumerate() {
            let near: Vec<&BoundingBox> = place.boxes.iter().filter(|b| meet(b, face)).collect();
            if near.is_empty() {
                continue;
            }
            let splits = near.iter().any(|b| !stands_inside(b, face));
            match self.near[f] {
                None => self.near[f] = Some((place.index, splits)),
                Some((other, _)) if other == place.index => {}
                Some((other, others_split)) => {
                    if splits || others_split {
                        return Err((f, other));
                    }
                }
            }
        }
        Ok(())
    }
}

/// Whether a copy's box stands inside a flat face's box: within [`REACH`]
/// of the face's plane and more than [`REACH`] from its sides across it.
fn stands_inside(copy: &BoundingBox, face: &BoundingBox) -> bool {
    let thin = (0..3).find(|i| face.max[*i] - face.min[*i] <= REACH);
    let Some(across) = thin else {
        return false;
    };
    (0..3)
        .filter(|i| *i != across)
        .all(|i| copy.min[i] > face.min[i] + REACH && copy.max[i] < face.max[i] - REACH)
}

/// A line of the booleans' trace (`MITCAD_BOOLEAN_TRACE`, the kernel's
/// lines on standard error) about the pattern's runs.
fn trace_run<K: Kernel>(ctx: &EvalContext<'_, K>, text: impl FnOnce() -> String) {
    if std::env::var_os("MITCAD_BOOLEAN_TRACE").is_some() {
        eprintln!("boolean-trace: pattern {} {}", ctx.uid, text());
    }
}

/// What an operation does to a body, for the trace.
fn verb_of(operation: Operation) -> &'static str {
    match operation {
        Operation::Join => "joins",
        Operation::Cut => "cuts",
        _ => "changes",
    }
}

/// A path pattern's copies are spaced or spread over an extent; patterning
/// to an object is a rectangular pattern's (mitcad#3316).
fn check_path_distance_type(distance_type: SpacingType) -> Result<(), String> {
    if distance_type == SpacingType::ToObject {
        return Err("a pattern on a path is spaced or spread over an extent, \
                    not patterned to an object"
            .to_owned());
    }
    Ok(())
}

/// An object a rectangular pattern's direction measures from or patterns to
/// (mitcad#3316): a face, a plane, an edge or a point, still in the design.
fn check_to_object_ref(
    ctx: &CheckContext<'_>,
    reference: &GeomRef,
    number: usize,
    what: &str,
) -> Result<(), String> {
    use crate::datum::DatumKind;
    let wrong_kind = || {
        crate::notice::FeatureError::new(format!(
            "direction {number}: {what} must be a face, a plane, an edge or a point"
        ))
        .with_detail(format!(
            "direction {number}: {what}, {reference}, is not a face, a plane, an edge or a point"
        ))
        .text()
    };
    let found = match reference {
        GeomRef::Face { .. } | GeomRef::FixedPlane { .. } => reference.check(ctx, Want::Plane),
        GeomRef::Origin(origin) => {
            return match origin.kind() {
                DatumKind::Plane | DatumKind::Point => Ok(()),
                DatumKind::Axis => Err(wrong_kind()),
            };
        }
        GeomRef::Datum(uid) => match ctx.feature(*uid) {
            Ok(_) => {
                return if reference.check(ctx, Want::Plane).is_ok()
                    || reference.check(ctx, Want::Point).is_ok()
                {
                    Ok(())
                } else {
                    Err(wrong_kind())
                };
            }
            Err(e) => Err(e),
        },
        GeomRef::Edge { .. }
        | GeomRef::Vertex { .. }
        | GeomRef::SketchPoint { .. }
        | GeomRef::FixedPoint(_)
        | GeomRef::Mount { .. } => reference.check(ctx, Want::Point),
        GeomRef::Body(_)
        | GeomRef::SketchCurves { .. }
        | GeomRef::FixedAxis { .. }
        | GeomRef::FeatureCurve(_) => {
            return Err(wrong_kind());
        }
    };
    found.map_err(|e| {
        crate::notice::FeatureError::new(format!(
            "direction {number}: {what} is no longer in the design"
        ))
        .with_detail(format!("direction {number}, {what}: {e}"))
        .with_places(reference.place())
        .text()
    })
}

/// The values of a direction's parameter steps (mitcad#5891,
/// [`placed_by_steps`]), each with its parameter.
fn step_values(
    steps: &[super::pattern_steps::ParamStep],
    value: &dyn Fn(ParamId) -> f64,
) -> Vec<(ParamId, f64)> {
    steps.iter().map(|s| (s.parameter, value(s.step))).collect()
}

fn check_distance(what: &str, q: u32, value: f64) -> Result<(), String> {
    if !value.is_finite() || (q > 1 && value == 0.0) {
        Err(format!("the {what} must not be zero"))
    } else {
        Ok(())
    }
}

/// `combine` joins bodies only; scale groups come with a scale
/// (mitcad#539).
pub(super) fn check_options(
    ctx: &CheckContext<'_>,
    objects: &PatternObjects,
    combine: bool,
    spec: &ScaleSpec<'_>,
    skipped: &[u32],
) -> Result<(), String> {
    // Bodies, or patterns of bodies among the features (mitcad#547).
    let of_bodies = match objects {
        PatternObjects::Bodies { .. } => true,
        PatternObjects::Features { features } => {
            let mut all = !features.is_empty();
            for uid in features {
                let entry = ctx.feature(*uid)?;
                all &= matches!(
                    repeated(&entry.def),
                    Some((PatternObjects::Bodies { .. }, _))
                );
            }
            all
        }
        _ => false,
    };
    if combine && !of_bodies {
        return Err("combine applies to bodies and patterns of bodies only".to_owned());
    }
    if spec.scale.is_none() && (spec.groups.is_some() || spec.copies.is_some()) {
        return Err("scale groups and scale copies need a scale".to_owned());
    }
    if let Some(center) = spec.center {
        if !spec.scales() {
            return Err("a scale center needs a scale".to_owned());
        }
        center.check(ctx, Want::Point)?;
    }
    // Scaling about where the features' tools meet their faces
    // (mitcad#5630): copies of features, by a scale, about no other point.
    if spec.about == ScaleAbout::Contact {
        if !spec.scales() {
            return Err("scaling about where the features start needs a scale".to_owned());
        }
        if spec.center.is_some() {
            return Err(
                "a scale center cannot be used with scaling about where the features start"
                    .to_owned(),
            );
        }
        if !matches!(objects, PatternObjects::Features { .. }) {
            return Err(
                "scaling about where the features start applies to features only".to_owned(),
            );
        }
    }
    if !skipped.is_empty() {
        if !matches!(
            objects,
            PatternObjects::Features { .. } | PatternObjects::Bodies { .. }
        ) {
            return Err("skipped copies apply to features and bodies only".to_owned());
        }
        for (i, copy) in skipped.iter().enumerate() {
            if *copy == 0 {
                return Err("copy 0 is the original and cannot be skipped".to_owned());
            }
            if skipped[..i].contains(copy) {
                return Err(format!("copy {copy} is listed more than once"));
            }
        }
    }
    Ok(())
}

/// `combine_any` comes with `combine` (mitcad#1006); what it joins is
/// checked as `combine`'s ([`check_options`]).
pub(super) fn check_combine_any(combine: bool, any: bool) -> Result<(), String> {
    if any && !combine {
        return Err("combine_any needs combine".to_owned());
    }
    Ok(())
}

/// `combine` and `combine_any` of a pattern without scale options or
/// skipped copies (Pattern at Points and Table Pattern, mitcad#5483),
/// checked as a rectangular pattern's: bodies and patterns of bodies.
pub(super) fn check_join(
    ctx: &CheckContext<'_>,
    objects: &PatternObjects,
    combine: bool,
    any: bool,
) -> Result<(), String> {
    check_combine_any(combine, any)?;
    let unscaled = ScaleSpec {
        scale: None,
        groups: None,
        copies: None,
        more: &[],
        center: None,
        about: ScaleAbout::CenterOfMass,
    };
    check_options(ctx, objects, combine, &unscaled, &[])
}

/// The references of the scale options (its centre).
pub(super) fn add_scale_references(spec: &ScaleSpec<'_>, references: &mut References) {
    if let Some(center) = spec.center {
        center.add_to(references);
    }
}

/// The scales' factors, groups (at least two runs) and copies.
pub(super) fn check_scale_values(
    value: &dyn Fn(ParamId) -> f64,
    spec: &ScaleSpec<'_>,
) -> Result<(), String> {
    let main = spec.scale.map(|scale| (scale, spec.groups, spec.copies));
    let more = spec.more.iter().map(|r| (r.scale, r.groups, r.copies));
    for (scale, groups, copies) in main.into_iter().chain(more) {
        check_scale("pattern scale", value(scale))?;
        if let Some(g) = groups
            && quantity("pattern scale groups", value(g))? < 2
        {
            return Err("the pattern scale groups must be at least 2".to_owned());
        }
        if let Some(c) = copies {
            quantity("pattern scale copies", value(c))?;
        }
    }
    Ok(())
}

// Where a pattern's elements are, for its panel's dots (mitcad#3050).

/// Adds the box of a copy made at element `index` to the element's
/// ([`EvalContext::copy_boxes`]). A copy the kernel measures no box of adds
/// nothing: the element's dot is then the originals' place moved there.
fn record_copy_box<K: Kernel>(ctx: &mut EvalContext<'_, K>, index: u32, copy: &K::Shape) {
    let Ok(Some(found)) = ctx.kernel.bounding_box(copy) else {
        return;
    };
    ctx.copy_boxes
        .entry(index)
        .and_modify(|b| *b = b.union(&found))
        .or_insert(found);
}

/// The middle of a box.
fn box_middle(found: &BoundingBox) -> [f64; 3] {
    std::array::from_fn(|i| (found.min[i] + found.max[i]) / 2.0)
}

/// Where each of a pattern's elements is, by number as
/// [`EvalContext::elements`] (element 0 the original's), into
/// [`EvalContext::element_points`]: the middle of the box of the copies
/// Adjust made at the element ([`adjust_copies_among`]: a tool rebuilt at
/// its place, such as an extrusion up to an object or a table pattern's
/// row, is where it was built, not where the original moved there would
/// be), else the middle of the originals' box moved by the element's
/// transform (a suppressed element, copies moved as the original is, a
/// copy that failed before it was made). The pattern's panel puts each
/// element's dot, which suppresses and restores its copy, there. An
/// element the pattern makes no copy at although it is not suppressed
/// (outside its Boundary, a stepped value at 0 or less: mitcad#5454) has
/// none: no dot shows a place where no copy can be.
pub(super) fn report_element_points<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    objects: &PatternObjects,
) {
    let boxes = std::mem::take(&mut ctx.copy_boxes);
    if ctx.elements.is_empty() {
        return;
    }
    let original = originals_box(ctx, objects).map(|b| box_middle(&b));
    let not_made: BTreeSet<u32> = ctx
        .copy_steps
        .as_ref()
        .map(|record| record.left_out.iter().copied().collect())
        .unwrap_or_default();
    ctx.element_points = ctx
        .elements
        .iter()
        .enumerate()
        .map(|(i, transform)| {
            let index = u32::try_from(i).ok();
            if index.is_some_and(|index| not_made.contains(&index)) {
                return None;
            }
            match index.and_then(|index| boxes.get(&index)) {
                Some(found) => Some(box_middle(found)),
                None => original.map(|p| transform.apply_point(p)),
            }
        })
        .collect();
}

/// The box of a pattern's originals where they are: its bodies, the tools
/// of its features at their places (the bodies a pattern of bodies among
/// them repeats as they were before it; the faces a feature without a tool
/// made, [`own_faces_box`]), or its faces. None where none has a box
/// (components).
fn originals_box<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    objects: &PatternObjects,
) -> Option<BoundingBox> {
    let mut boxes = Vec::new();
    match objects {
        PatternObjects::Bodies { bodies } => {
            for body in bodies {
                if let Ok(shape) = ctx.body(*body) {
                    boxes.push(ctx.kernel.bounding_box(&shape).ok().flatten());
                }
            }
        }
        PatternObjects::Features { features } => {
            for uid in features {
                let Ok(places) = originals(ctx, *uid, 0) else {
                    continue;
                };
                for place in places {
                    let tools: Vec<K::Shape> = match body_leaf(ctx, place.feature) {
                        Ok(Some(bodies)) => bodies
                            .iter()
                            .filter_map(|b| source_body(ctx, place.feature, *b).ok())
                            .collect(),
                        // A Patch's or Boundary Surface's bodies (mitcad#4557).
                        Ok(None)
                            if ctx
                                .feature_entry(place.feature)
                                .is_ok_and(|e| makes_surfaces(&e.def)) =>
                        {
                            made_surfaces(ctx, place.feature)
                                .map(|made| made.into_iter().map(|(_, shape)| shape).collect())
                                .unwrap_or_default()
                        }
                        Ok(None) => ctx.feature_tool(place.feature).ok().into_iter().collect(),
                        Err(_) => Vec::new(),
                    };
                    let at = place.at();
                    if tools.is_empty() {
                        // A fillet's or a chamfer's faces: moved to the
                        // place as a box's corners are.
                        if let Some(own) = own_faces_box(ctx, place.feature) {
                            boxes.push(Some(moved_box(&own, &at)));
                        }
                        continue;
                    }
                    for tool in tools {
                        let moved = if at.is_identity() {
                            Some(tool)
                        } else {
                            ctx.kernel.transform_shape(&tool, &at, None).ok()
                        };
                        if let Some(moved) = moved {
                            boxes.push(ctx.kernel.bounding_box(&moved).ok().flatten());
                        }
                    }
                }
            }
        }
        PatternObjects::Faces { .. } => return ctx.faces_box,
        PatternObjects::Components { .. } => return None,
    }
    boxes.into_iter().flatten().reduce(|a, b| a.union(&b))
}

/// The box of the faces `feature` made on the bodies before the pattern,
/// for a feature without a tool body (a fillet, a chamfer): the faces all
/// of whose names are the feature's own. A face that carries another
/// feature's name too is left out: a joined extrusion's side that lies on
/// the body's side is one face with both names, and the body's whole side
/// is not the extrusion's place.
fn own_faces_box<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    feature: FeatureUid,
) -> Option<BoundingBox> {
    let prefix = format!("{feature}:");
    let mut boxes = Vec::new();
    for (_, shape) in ctx.bodies() {
        let Ok(faces) = ctx.kernel.faces(&shape) else {
            continue;
        };
        let own: Vec<usize> = faces
            .iter()
            .enumerate()
            .filter(|(_, f)| !f.names.is_empty() && f.names.iter().all(|n| n.starts_with(&prefix)))
            .map(|(i, _)| i)
            .collect();
        if own.is_empty() {
            continue;
        }
        if let Ok(found) = ctx.kernel.face_bounding_boxes(&shape, &own) {
            boxes.extend(found.into_iter().flatten());
        }
    }
    boxes.into_iter().reduce(|a, b| a.union(&b))
}

/// The box around a box's corners moved by `transform`.
fn moved_box(found: &BoundingBox, transform: &Transform) -> BoundingBox {
    let mut corners = found.corners().map(|c| transform.apply_point(c));
    let first = corners.next().expect("a box has corners");
    corners.fold(
        BoundingBox {
            min: first,
            max: first,
        },
        |b, c| BoundingBox {
            min: std::array::from_fn(|i| b.min[i].min(c[i])),
            max: std::array::from_fn(|i| b.max[i].max(c[i])),
        },
    )
}

impl FeatureInfo for RectangularPatternDef {
    fn references(&self) -> References {
        let mut references = References::default();
        self.objects.add_references(&mut references);
        self.direction1.axis.add_to(&mut references);
        for direction in self.direction2.iter().chain(&self.direction3) {
            direction.axis.add_to(&mut references);
        }
        // The objects measured from and patterned to (mitcad#3316).
        for direction in std::iter::once(&self.direction1)
            .chain(&self.direction2)
            .chain(&self.direction3)
        {
            for reference in direction.from.iter().chain(&direction.to) {
                reference.add_to(&mut references);
            }
        }
        add_scale_references(&self.scale_spec(), &mut references);
        // The face or sketch profile of the Boundary (mitcad#5440).
        if let Some(boundary) = &self.boundary {
            super::pattern_steps::add_boundary_references(boundary, &mut references);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        let directions = || {
            std::iter::once(&self.direction1)
                .chain(&self.direction2)
                .chain(&self.direction3)
        };
        // Components (mitcad#3111): placed occurrences, moved along the
        // directions or to the instances of a pattern they follow.
        if let PatternObjects::Components { occurrences } = &self.objects {
            super::component_pattern::check_sources(occurrences)?;
            super::component_pattern::check_options(
                self.scale_spec().scales()
                    || self.scale_center.is_some()
                    || self.scale_about == ScaleAbout::Contact,
                self.combine || self.combine_any,
                !self.skipped_copies.is_empty() || !self.inner_elements.is_empty(),
            )?;
        } else {
            self.objects.check(ctx)?;
            super::component_pattern::check_only_components(
                &self.objects,
                self.context.is_some()
                    || self.follow.is_some()
                    || directions().any(|d| {
                        d.occurrence.is_some()
                            || d.from_occurrence.is_some()
                            || d.to_occurrence.is_some()
                    }),
            )?;
        }
        self.direction1.axis.check(ctx, Want::Axis)?;
        for direction in self.direction2.iter().chain(&self.direction3) {
            direction.axis.check(ctx, Want::Axis)?;
        }
        self.check_layout()?;
        self.check_distance_types()?;
        self.check_size_step_mode()?;
        for (i, direction) in std::iter::once(&self.direction1)
            .chain(&self.direction2)
            .chain(&self.direction3)
            .enumerate()
        {
            if let Some(from) = &direction.from {
                check_to_object_ref(ctx, from, i + 1, "the object to measure from")?;
            }
            if let Some(to) = &direction.to {
                check_to_object_ref(ctx, to, i + 1, "the object to pattern to")?;
            }
        }
        check_combine_any(self.combine, self.combine_any)?;
        check_options(
            ctx,
            &self.objects,
            self.combine,
            &self.scale_spec(),
            &self.skipped_copies,
        )?;
        // Increments, Boundary and copies placed by hand (mitcad#5440).
        super::pattern_steps::check_options(&super::pattern_steps::Options {
            objects: &self.objects,
            distance: directions().any(|d| d.distance_step.is_some()),
            size: directions().any(|d| d.size_step.is_some()),
            params: directions().any(|d| !d.param_steps.is_empty()),
            boundary: self.boundary.is_some(),
            overrides: &self.overrides,
            dimensions: directions().count(),
            turns: false,
        })?;
        if let Some(boundary) = &self.boundary {
            super::pattern_steps::check_boundary(ctx, boundary)?;
        }
        check_inner_elements(ctx, &self.objects, &self.inner_elements)?;
        check_suppressed(&self.suppressed_elements)
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        for direction in std::iter::once(&self.direction1)
            .chain(&self.direction2)
            .chain(&self.direction3)
        {
            let q = quantity("pattern quantity", value(direction.quantity))?;
            // A Spacing of 0 where the parameter steps alone place the
            // copies (mitcad#5891).
            let by_steps = self.distance_type == SpacingType::Spacing
                && placed_by_steps(
                    &self.objects,
                    direction.distance_step.map_or(0.0, value),
                    &step_values(&direction.param_steps, value),
                );
            if let Some(distance) = direction.distance
                && !(by_steps && value(distance) == 0.0)
            {
                check_distance("pattern distance", q, value(distance))?;
            }
            if let Some(offset) = direction.offset
                && !value(offset).is_finite()
            {
                return Err("the pattern offset must be finite".to_owned());
            }
        }
        check_scale_values(value, &self.scale_spec())
    }

    fn creates_bodies(&self) -> bool {
        self.objects.creates_bodies()
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::repeating(&self.objects, self.combine)
    }

    fn stored(&self) -> bool {
        // Copies of components are placed again: they depend on the assembly.
        self.objects.creates_bodies()
    }
}

impl FeatureInfo for CircularPatternDef {
    fn references(&self) -> References {
        let mut references = References::default();
        self.objects.add_references(&mut references);
        self.axis.add_to(&mut references);
        if let Some(second) = &self.axis2 {
            second.axis.add_to(&mut references);
        }
        add_scale_references(&self.scale_spec(), &mut references);
        for copy in self.unrounded() {
            references.edges(&copy.edges);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        // Components (mitcad#3111), as a rectangular pattern's.
        if let PatternObjects::Components { occurrences } = &self.objects {
            super::component_pattern::check_sources(occurrences)?;
            super::component_pattern::check_options(
                self.scale_spec().scales()
                    || self.scale_center.is_some()
                    || self.scale_about == ScaleAbout::Contact,
                self.combine || self.combine_any,
                !self.skipped_copies.is_empty(),
            )?;
        } else {
            self.objects.check(ctx)?;
            super::component_pattern::check_only_components(
                &self.objects,
                self.context.is_some()
                    || self.follow.is_some()
                    || self.axis_occurrence.is_some()
                    || self.axis2.as_ref().is_some_and(|a| a.occurrence.is_some()),
            )?;
        }
        self.axis.check(ctx, Want::Axis)?;
        if let Some(second) = &self.axis2 {
            second
                .axis
                .check(ctx, Want::Axis)
                .map_err(|e| format!("axis 2: {e}"))?;
        }
        // Its copies of features join the body of the features with
        // `combine` too, as a path pattern's (mitcad#673, mitcad#2929).
        let features = matches!(self.objects, PatternObjects::Features { .. });
        if self.combine && matches!(self.objects, PatternObjects::Faces { .. }) {
            return Err("combine applies to bodies and features only".to_owned());
        }
        check_combine_any(self.combine, self.combine_any)?;
        check_options(
            ctx,
            &self.objects,
            (self.combine && !features) || self.combine_any,
            &self.scale_spec(),
            &self.skipped_copies,
        )?;
        // Increments and copies placed by hand (mitcad#5440).
        let second = self.axis2.as_ref();
        super::pattern_steps::check_options(&super::pattern_steps::Options {
            objects: &self.objects,
            distance: self.angle_step.is_some() || second.is_some_and(|a| a.angle_step.is_some()),
            size: self.size_step.is_some() || second.is_some_and(|a| a.size_step.is_some()),
            params: !self.param_steps.is_empty()
                || second.is_some_and(|a| !a.param_steps.is_empty()),
            boundary: false,
            overrides: &self.overrides,
            dimensions: 1 + usize::from(second.is_some()),
            turns: true,
        })?;
        check_unrounded(ctx, &self.objects, self.compute, self.unrounded())?;
        check_suppressed(&self.suppressed_elements)
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        let q = quantity("pattern quantity", value(self.quantity))?;
        // A Total Angle of 0 where the parameter steps alone place the
        // copies (mitcad#5891).
        let by_steps = placed_by_steps(
            &self.objects,
            self.angle_step.map_or(0.0, value),
            &step_values(&self.param_steps, value),
        );
        if !(by_steps && value(self.angle) == 0.0) {
            check_distance("pattern angle", q, value(self.angle))?;
        }
        if let Some(second) = &self.axis2 {
            let q = quantity("pattern quantity of axis 2", value(second.quantity))?;
            let by_steps = placed_by_steps(
                &self.objects,
                second.angle_step.map_or(0.0, value),
                &step_values(&second.param_steps, value),
            );
            if !(by_steps && value(second.angle) == 0.0) {
                check_distance("pattern angle of axis 2", q, value(second.angle))?;
            }
        }
        check_scale_values(value, &self.scale_spec())
    }

    fn creates_bodies(&self) -> bool {
        self.objects.creates_bodies()
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::repeating(&self.objects, self.combine)
    }

    fn stored(&self) -> bool {
        // Copies of components are placed again: they depend on the assembly.
        self.objects.creates_bodies()
    }
}

impl FeatureInfo for PathPatternDef {
    fn references(&self) -> References {
        let mut references = References::default();
        self.objects.add_references(&mut references);
        self.path.add_to(&mut references);
        add_scale_references(&self.scale_spec(), &mut references);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        // Components (mitcad#3111), as a rectangular pattern's; a path on
        // another occurrence is lines and arcs of a sketch there (its
        // curves are in that component's coordinates).
        if let PatternObjects::Components { occurrences } = &self.objects {
            super::component_pattern::check_sources(occurrences)?;
            super::component_pattern::check_options(
                self.scale_spec().scales()
                    || self.scale_center.is_some()
                    || self.scale_about == ScaleAbout::Contact,
                self.combine || self.combine_any,
                !self.skipped_copies.is_empty() || !self.inner_elements.is_empty(),
            )?;
            // (One Replace Component marked stays until it is picked again,
            // mitcad#6580.)
            if self.path_occurrence.is_some()
                && !matches!(
                    self.path,
                    PathRef::SketchCurve { .. } | PathRef::SketchCurves { .. }
                )
                && !self.path.is_replaced()
            {
                return Err(
                    "a path on another component must be lines and arcs of a sketch".to_owned(),
                );
            }
        } else {
            self.objects.check(ctx)?;
            super::component_pattern::check_only_components(
                &self.objects,
                self.context.is_some() || self.follow.is_some() || self.path_occurrence.is_some(),
            )?;
        }
        self.path.check(ctx)?;
        check_path_distance_type(self.distance_type)?;
        if !self.start.is_finite()
            || self
                .start_point
                .is_some_and(|p| p.iter().any(|v| !v.is_finite()))
        {
            return Err("the start of the path pattern must be finite".to_owned());
        }
        // A path pattern's copies of features join the body of the features
        // with `combine` too (mitcad#673).
        let features = matches!(self.objects, PatternObjects::Features { .. });
        if self.combine && matches!(self.objects, PatternObjects::Faces { .. }) {
            return Err("combine applies to bodies and features only".to_owned());
        }
        check_combine_any(self.combine, self.combine_any)?;
        check_options(
            ctx,
            &self.objects,
            (self.combine && !features) || self.combine_any,
            &self.scale_spec(),
            &self.skipped_copies,
        )?;
        // Increments (mitcad#5440); a Distance Step changes the spacing.
        if self.distance_step.is_some() && self.distance_type != SpacingType::Spacing {
            return Err("a distance step needs Distance Type Spacing".to_owned());
        }
        super::pattern_steps::check_options(&super::pattern_steps::Options {
            objects: &self.objects,
            distance: self.distance_step.is_some(),
            size: self.size_step.is_some(),
            params: !self.param_steps.is_empty(),
            boundary: false,
            overrides: &[],
            dimensions: 1,
            turns: false,
        })?;
        check_inner_elements(ctx, &self.objects, &self.inner_elements)?;
        check_suppressed(&self.suppressed_elements)
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        let q = quantity("pattern quantity", value(self.quantity))?;
        check_distance("pattern distance", q, value(self.distance))?;
        check_scale_values(value, &self.scale_spec())
    }

    fn creates_bodies(&self) -> bool {
        self.objects.creates_bodies()
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::repeating(&self.objects, self.combine)
    }

    fn stored(&self) -> bool {
        // Copies of components are placed again: they depend on the assembly.
        self.objects.creates_bodies()
    }
}

/// The copies of a pattern of components (mitcad#3111): at its own active
/// elements, numbered by their steps, or at the instances of the pattern it
/// follows.
fn component_copies<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    def: &FeatureDef,
    elements: impl FnOnce(&mut EvalContext<'_, K>) -> Result<Elements, String>,
) -> Result<Vec<(super::component_pattern::Step, Transform)>, String> {
    let (follow, context, suppressed) = match def {
        FeatureDef::RectangularPattern(d) => (&d.follow, &d.context, &d.suppressed_elements),
        FeatureDef::CircularPattern(d) => (&d.follow, &d.context, &d.suppressed_elements),
        FeatureDef::PathPattern(d) => (&d.follow, &d.context, &d.suppressed_elements),
        _ => return Err("only a pattern places components at its elements".to_owned()),
    };
    if let Some(follow) = follow {
        return super::component_pattern::followed_copies(
            ctx,
            follow,
            context.as_ref(),
            suppressed,
        );
    }
    let (elements, _, _) = elements(ctx)?;
    let steps = super::component_pattern::element_steps(def, &mut |id| ctx.param(id))?;
    super::component_pattern::own_copies(&elements, &steps)
}

/// Runs a pattern's copying with the values its stepped copies are built
/// with (mitcad#5440), as Table Pattern runs its rows' (`ctx.table_rows`):
/// each copy's tools built again in its place with its values, which
/// Adjust does whatever the pattern's Compute Option. Without such values
/// as the pattern says. The suppressed copies' tools are measured for
/// their dots after (mitcad#5891, [`suppressed_copy_boxes`]).
fn with_rows<K: Kernel, T>(
    ctx: &mut EvalContext<'_, K>,
    objects: &PatternObjects,
    rows: Option<super::table_pattern::Rows>,
    compute: ComputeOption,
    run: impl FnOnce(&mut EvalContext<'_, K>, ComputeOption) -> T,
) -> T {
    let Some(rows) = rows else {
        return run(ctx, compute);
    };
    let outer = ctx.table_rows.replace(std::sync::Arc::new(rows));
    let out = run(ctx, ComputeOption::Adjust);
    suppressed_copy_boxes(ctx, objects);
    ctx.table_rows = outer;
    out
}

/// The boxes of the copies a pattern that steps parameters would make at
/// its suppressed elements (mitcad#5891), into [`EvalContext::copy_boxes`]
/// for their dots ([`report_element_points`]): each patterned feature's
/// tool built with the copy's values at the element's place, measured and
/// not used. With a spacing of 0 the stepped values alone place the copies,
/// and a dot moved as the original would lie on the original's. Quiet: the
/// tools' warnings are not the pattern's. A tool that cannot be built
/// leaves the dot moved as the original.
fn suppressed_copy_boxes<K: Kernel>(ctx: &mut EvalContext<'_, K>, objects: &PatternObjects) {
    let Some(rows) = ctx.table_rows.clone() else {
        return;
    };
    let PatternObjects::Features { features } = objects else {
        return;
    };
    if rows.suppressed().is_empty() {
        return;
    }
    let said = (
        ctx.warnings.len(),
        ctx.warning_places.len(),
        ctx.infos.len(),
    );
    for (index, row) in rows.suppressed() {
        let Some(transform) = ctx.elements.get(*index as usize).copied() else {
            continue;
        };
        for uid in features {
            let Ok(entry) = ctx.feature_entry(*uid) else {
                continue;
            };
            if let Some(Ok(tool)) =
                super::table_pattern::row_tool(ctx, row, &entry, *uid, &transform)
            {
                record_copy_box(ctx, *index, &tool);
            }
        }
    }
    ctx.warnings.truncate(said.0);
    ctx.warning_places.truncate(said.1);
    ctx.infos.truncate(said.2);
}

impl<K: Kernel> Evaluate<K> for RectangularPatternDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        if let PatternObjects::Components { occurrences } = &self.objects {
            let def = FeatureDef::RectangularPattern(self.clone());
            let copies = component_copies(ctx, &def, |ctx| self.elements(ctx))?;
            return super::component_pattern::place_copies(
                ctx,
                occurrences,
                self.context.as_ref(),
                &copies,
                None,
                &self.released,
            );
        }
        let (elements, scaling, rows) = self.elements(ctx)?;
        let output = with_rows(ctx, &self.objects, rows, self.compute, |ctx, compute| {
            repeat_inner_elements(
                ctx,
                &self.objects,
                compute,
                self.original_bodies,
                &elements,
                Combine::of(self.combine, self.combine_any),
                scaling.as_ref(),
                &self.skipped_copies,
                &self.inner_elements,
            )
        });
        if output.is_ok() {
            report_element_points(ctx, &self.objects);
        }
        output
    }
}

impl<K: Kernel> Evaluate<K> for CircularPatternDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        if let PatternObjects::Components { occurrences } = &self.objects {
            let def = FeatureDef::CircularPattern(self.clone());
            let copies = component_copies(ctx, &def, |ctx| self.elements(ctx))?;
            return super::component_pattern::place_copies(
                ctx,
                occurrences,
                self.context.as_ref(),
                &copies,
                None,
                &self.released,
            );
        }
        let (elements, scaling, rows) = self.elements(ctx)?;
        let output = with_rows(ctx, &self.objects, rows, self.compute, |ctx, compute| {
            repeat(
                ctx,
                &self.objects,
                compute,
                self.original_bodies,
                &elements,
                Combine::of(self.combine, self.combine_any),
                scaling.as_ref(),
                &self.skipped_copies,
            )
        });
        if output.is_ok() {
            report_element_points(ctx, &self.objects);
        }
        output
    }
}

impl<K: Kernel> Evaluate<K> for PathPatternDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        if let PatternObjects::Components { occurrences } = &self.objects {
            let def = FeatureDef::PathPattern(self.clone());
            let copies = component_copies(ctx, &def, |ctx| self.elements(ctx))?;
            return super::component_pattern::place_copies(
                ctx,
                occurrences,
                self.context.as_ref(),
                &copies,
                None,
                &self.released,
            );
        }
        let (elements, scaling, rows) = self.elements(ctx)?;
        let output = with_rows(ctx, &self.objects, rows, self.compute, |ctx, compute| {
            repeat_inner_elements(
                ctx,
                &self.objects,
                compute,
                self.original_bodies,
                &elements,
                Combine::of(self.combine, self.combine_any),
                scaling.as_ref(),
                &self.skipped_copies,
                &self.inner_elements,
            )
        });
        if output.is_ok() {
            report_element_points(ctx, &self.objects);
        }
        output
    }
}
