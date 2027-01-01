// SPDX-License-Identifier: MIT
//! Patterns and mirrors of components (mitcad#3111): Rectangular, Circular
//! and Path Pattern and Mirror with [`PatternObjects::Components`] repeat
//! placed occurrences, as Pattern at Points does. Each copy is an
//! occurrence of the same component (a shared definition), placed in the
//! feature's component by the command's own directions, axes, path or
//! plane, or, for the three patterns, by the instances of an existing
//! pattern it follows ([`FollowPattern`]: a fastener set at every hole of a
//! hole pattern).
//!
//! - The copies are definition-state occurrences, owned by the feature
//!   through their [`PatternInstance`]: the source's path and the copy's
//!   step along the directions ([`Step`]), so that a copy keeps its
//!   identity when the quantities change, an element is suppressed, or the
//!   design is saved and opened again. They are allocated from the
//!   definition and the parameters' values ([`copy_steps`],
//!   `DocState::sync_component_pattern`) after every edit; the recompute
//!   only places them. A copy the recompute does not place (its feature
//!   failed or is suppressed) is not in the design.
//! - Directions, axes, paths, mirror planes and the objects a rectangular
//!   pattern measures from and patterns to (mitcad#6559) may be picked on
//!   other occurrences (`occurrence`, `axis_occurrence`, `path_occurrence`,
//!   `plane_occurrence`, `from_occurrence`, `to_occurrence`): resolved in
//!   their components and carried into the feature's component through the
//!   occurrences' placements, as Pattern at Points' points are; `context`
//!   is the occurrence that places the feature's component (omitted: its
//!   first).
//! - A mirrored copy is the same component, so it cannot be a mirror image:
//!   its placement is the mirror image of the original's made rigid again
//!   by reflecting it in one of the component's own planes through the
//!   centre of its contents (the bounding box of its bodies and of its
//!   occurrences' bodies, mitcad#5135; [`mirrored_placement`]): the copy
//!   fills the box the mirror image fills. The plane is the first that the
//!   contents are symmetric about (mitcad#5446, [`reflection_axis`]: the
//!   one most nearly at right angles to the mirror plane, then X, Y, Z),
//!   so that such a component comes out as its exact mirror image; one
//!   symmetric about none is reflected in the plane most nearly at right
//!   angles to the mirror plane and comes out turned, not mirrored. A
//!   mirror saved before mitcad#5135 reflects in the component's origin
//!   plane at right angles to the mirror plane instead until it is edited
//!   (`MirrorDef::about_centre`).
//! - A component symmetric about none of its own planes gets a mirrored
//!   component (mitcad#5521): a mirror added or edited since
//!   (`MirrorDef::mirror_images`) reports each such source
//!   ([`Unmirrored`]), and the document makes the new component
//!   `<source> Mirrored` (`document/mirrored_components.rs`), whose bodies
//!   are the source's copied in its own coordinates and reflected in one
//!   of its own origin planes; the copy is then an occurrence of it
//!   ([`MirroredComponent`]), placed `R ∘ P ∘ S₀` with `S₀` that origin
//!   plane's reflection, so that it is the exact mirror image. One deleted
//!   by hand stays deleted (mitcad#5590, `deleted`, [`declined_mirrored`]):
//!   its source is not reported again, and its copy stays turned.
//! - The symmetry test asks the kernel for a yes or no within a limit of
//!   work (mitcad#6117, [`Kernel::symmetric_plane`]); contents it cannot
//!   settle in it count as symmetric about none of the planes left, and
//!   Messages say so. Its answers are kept ([`SymmetryAnswers`]), so that
//!   OK does not ask again what the preview did.
//! - A copy can be released (mitcad#3657, `Document::release_pattern_copy`):
//!   it becomes an ordinary occurrence where it is, and the pattern lists it
//!   in its `released` copies ([`ReleasedCopy`], by its source and step, a
//!   Pattern at Points' by its source and target), so that it no longer
//!   makes it, whatever its quantities become. A joint may move a copy the
//!   pattern still owns (it comes after the pattern in the timeline and
//!   wins); release the copy to delete it, make it unique or give it a
//!   component or a parent of its own.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use super::pattern::{
    CircularPatternDef, PathPatternDef, PatternObjects, RectangularLayout, RectangularPatternDef,
    positions, quantity, repeated,
};
use super::point_pattern::{
    PatternInstance, PointReference, axis_in, placement, plane_in, point_in,
};
use super::{
    EvalContext, Extras, FeatureDef, FeatureEntry, FeatureOutput, OccurrencePath, PlacementChange,
    References,
};
use crate::assembly::{Assembly, inverse};
use crate::datum::{DatumAxis, DatumPlane};
use crate::fingerprint::Fingerprint;
use crate::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::{Kernel, KernelError, SymmetricPlane};
use crate::parameters::ParamId;
use crate::transform::Transform;
use mitcad_vec3::dot;

use super::geom_ref::GeomRef;

/// The steps of a copy along a pattern's directions (or turns about its
/// axes, or steps along its path): `[i, j, k]`, `[0, 0, 0]` the original.
/// A mirror's copy is `[1, 0, 0]`, the copy at a Pattern at Points' n-th
/// target `[n, 0, 0]`.
pub type Step = [i32; 3];

/// A copy of a pattern or mirror of components, or of a Pattern at
/// Points, that was released (mitcad#3657): an ordinary occurrence now,
/// which the pattern no longer makes. Keyed as the copy was
/// ([`PatternInstance`]): by its source and its step for a Rectangular,
/// Circular or Path Pattern or a Mirror, so that changing a grid's
/// quantities keeps the same copy out; by its source and target for a
/// Pattern at Points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleasedCopy {
    /// The source occurrence's absolute path, as the copy's key had it.
    pub source: OccurrencePath,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<Step>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<PointReference>,
}

impl ReleasedCopy {
    /// The released copy of a pattern-owned occurrence's key.
    #[doc(hidden)]
    pub fn of(key: &PatternInstance) -> Self {
        Self {
            source: key.source.clone(),
            step: key.step,
            target: key.target.clone(),
        }
    }

    /// Whether this is the copy `key` names (its feature aside).
    pub(crate) fn is(&self, key: &PatternInstance) -> bool {
        self.source == key.source && self.step == key.step && self.target == key.target
    }
}

/// The component a Mirror of components made for a source whose contents
/// are symmetric about none of their own planes (mitcad#5521): its copy is
/// an occurrence of this component, not of the source's, and so the exact
/// mirror image. The component holds the source's bodies copied in their
/// own coordinates (a `derive` with `from_component`), reflected in its origin
/// plane across `axis` (a `mirror` of bodies) and the copies taken out (a
/// `remove_body`), and for a source with occurrences of its own a mirrored
/// component of each of theirs, placed as their images.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MirroredComponent {
    /// The source occurrence's absolute path.
    pub source: OccurrencePath,
    /// The new component.
    pub component: ComponentUid,
    /// The source's own axis (0 X, 1 Y, 2 Z) across whose origin plane the
    /// new component reflects the source's contents.
    pub axis: u8,
    /// The occurrences placed in the mirrored components of an assembly,
    /// each with the source occurrence it is the image of (mitcad#5590):
    /// each recompute places them where their sources' images are now, so
    /// that a move inside the source is followed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inner: Vec<MirroredOccurrence>,
    /// Deleted by hand (mitcad#5590): the component is gone and stays so;
    /// the copy is an occurrence of the source again, turned as before
    /// mitcad#5521, and the mirror makes no new mirrored component for
    /// this source.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
    /// Made because the symmetry test ran out of its limit of work
    /// (mitcad#6117), not because the source was found symmetric about none
    /// of its own planes: what the mirror's Messages say.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub undecided: bool,
}

/// An occurrence placed in a mirrored component (mitcad#5590): the image
/// of `source`, placed in its parent's image by `S₀ ∘ p ∘ S₁` (`p` the
/// source's placement, `S₀` the reflection across the parent image's axis
/// `across`, `S₁` across the image component's axis `axis`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MirroredOccurrence {
    /// The occurrence in the source (or in a component placed in it).
    pub source: OccurrenceUid,
    /// Its image in the mirrored component.
    pub image: OccurrenceUid,
    /// The axis (0 X, 1 Y, 2 Z) of the parent's mirrored component.
    pub across: u8,
    /// The axis of the image's own mirrored component.
    pub axis: u8,
}

/// A source of a Mirror of components added or edited since mitcad#5521
/// whose contents its evaluation found symmetric about none of their own
/// planes, so that its copy came out turned, not mirrored: the document
/// makes it a [`MirroredComponent`], reflected across `axis` (its own axis
/// most nearly along the mirror plane's normal, [`along_axis`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Unmirrored {
    pub source: OccurrencePath,
    pub axis: u8,
    /// The symmetry test ran out ([`MirroredComponent::undecided`]).
    pub undecided: bool,
}

/// The copies a pattern, mirror or Pattern at Points of components no
/// longer makes (mitcad#3657); none for other features.
pub(crate) fn released(def: &FeatureDef) -> &[ReleasedCopy] {
    match def {
        FeatureDef::RectangularPattern(d) => &d.released,
        FeatureDef::CircularPattern(d) => &d.released,
        FeatureDef::PathPattern(d) => &d.released,
        FeatureDef::Mirror(d) => &d.released,
        FeatureDef::PatternAtPoints(d) => &d.released,
        _ => &[],
    }
}

/// [`released`], to add to: None for a feature that makes no copies of
/// components.
#[doc(hidden)]
pub fn released_mut(def: &mut FeatureDef) -> Option<&mut Vec<ReleasedCopy>> {
    let objects_and_list = match def {
        FeatureDef::RectangularPattern(d) => (&d.objects, &mut d.released),
        FeatureDef::CircularPattern(d) => (&d.objects, &mut d.released),
        FeatureDef::PathPattern(d) => (&d.objects, &mut d.released),
        FeatureDef::Mirror(d) => (&d.objects, &mut d.released),
        FeatureDef::PatternAtPoints(d) => (&d.objects, &mut d.released),
        _ => return None,
    };
    match objects_and_list {
        (PatternObjects::Components { .. }, list) => Some(list),
        _ => None,
    }
}

/// Whether a pattern of components still repeats the source of a released
/// copy (and, a Pattern at Points, has its target): what an edit keeps of
/// its `released` (mitcad#3657).
pub(crate) fn still_makes(def: &FeatureDef, copy: &ReleasedCopy) -> bool {
    let objects = match def {
        FeatureDef::PatternAtPoints(d) => {
            if copy.target.as_ref().is_some_and(|t| !d.targets.contains(t)) {
                return false;
            }
            &d.objects
        }
        _ => match repeated(def) {
            Some((objects, _)) => objects,
            None => return false,
        },
    };
    matches!(objects, PatternObjects::Components { occurrences } if occurrences.contains(&copy.source))
}

/// Whether the copy `key` names is among `released`.
#[doc(hidden)]
pub fn is_released(released: &[ReleasedCopy], key: &PatternInstance) -> bool {
    released.iter().any(|r| r.is(key))
}

/// The pattern a set of components follows (mitcad#3111): a Rectangular,
/// Circular or Path Pattern, or a Pattern at Points, usually of holes, in
/// the component an occurrence places. The set, grouped at the pattern's
/// original (a bolt, washers and a nut at the first hole), is placed at
/// every active instance of it, keeping its placement relative to the
/// original; the copies follow the pattern's spacing, quantities and
/// suppressed instances and the occurrence's placement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FollowPattern {
    /// The pattern feature followed.
    pub feature: FeatureUid,
    /// Absolute path of the occurrence that places the pattern's
    /// component. Omitted: the feature's own component.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<OccurrencePath>,
}

/// Whether a Rectangular, Circular or Path Pattern or a Mirror repeats
/// components (not Pattern at Points, which has its own allocation).
pub(crate) fn repeats_components(def: &FeatureDef) -> bool {
    match def {
        FeatureDef::RectangularPattern(_)
        | FeatureDef::CircularPattern(_)
        | FeatureDef::PathPattern(_)
        | FeatureDef::Mirror(_) => repeated(def)
            .is_some_and(|(objects, _)| matches!(objects, PatternObjects::Components { .. })),
        _ => false,
    }
}

/// Whether a feature places occurrences of components it repeats: a
/// pattern or a mirror of components, Pattern at Points' too. Their
/// evaluations bind definition-state occurrence IDs (not cached, not
/// stored, mitcad#3111).
pub(crate) fn places_components(def: &FeatureDef) -> bool {
    repeats_components(def)
        || matches!(def, FeatureDef::PatternAtPoints(p)
            if matches!(p.objects, PatternObjects::Components { .. }))
}

/// The four commands' sources, context, pattern followed and references
/// picked on other occurrences, by definition.
fn follow_of(def: &FeatureDef) -> Option<&FollowPattern> {
    match def {
        FeatureDef::RectangularPattern(d) => d.follow.as_ref(),
        FeatureDef::CircularPattern(d) => d.follow.as_ref(),
        FeatureDef::PathPattern(d) => d.follow.as_ref(),
        _ => None,
    }
}

/// The pattern feature a pattern of components follows (None for other
/// features). It is not among the references of the definition, so that
/// deleting it is allowed.
pub(crate) fn followed(def: &FeatureDef) -> Option<FeatureUid> {
    follow_of(def).map(|follow| follow.feature)
}

/// The occurrence paths a pattern or mirror of components names: its
/// sources, its context, the occurrences its references are picked on and
/// the one that places the pattern it follows (empty for other features).
pub(crate) fn paths(def: &FeatureDef) -> Vec<&OccurrencePath> {
    let mut out: Vec<&OccurrencePath> = Vec::new();
    match def {
        FeatureDef::RectangularPattern(d) => {
            out.extend(d.context.iter());
            for direction in std::iter::once(&d.direction1)
                .chain(&d.direction2)
                .chain(&d.direction3)
            {
                out.extend(direction.occurrence.as_deref());
                // The objects measured from and patterned to (mitcad#6559).
                out.extend(direction.from_occurrence.as_deref());
                out.extend(direction.to_occurrence.as_deref());
            }
            out.extend(d.follow.iter().filter_map(|f| f.occurrence.as_ref()));
        }
        FeatureDef::CircularPattern(d) => {
            out.extend(d.context.iter());
            out.extend(d.axis_occurrence.iter());
            out.extend(d.axis2.iter().filter_map(|a| a.occurrence.as_ref()));
            out.extend(d.follow.iter().filter_map(|f| f.occurrence.as_ref()));
        }
        FeatureDef::PathPattern(d) => {
            out.extend(d.context.iter());
            out.extend(d.path_occurrence.iter());
            out.extend(d.follow.iter().filter_map(|f| f.occurrence.as_ref()));
        }
        FeatureDef::Mirror(d) => {
            out.extend(d.context.iter());
            out.extend(d.plane_occurrence.iter());
        }
        _ => return out,
    }
    if let Some((PatternObjects::Components { occurrences }, _)) = repeated(def) {
        out.extend(occurrences);
    }
    out
}

/// [`paths`], to change (occurrences renamed or re-pointed), with the
/// sources of the copies it released (mitcad#3657), whose keys follow the
/// sources.
pub(crate) fn paths_mut(def: &mut FeatureDef) -> Vec<&mut OccurrencePath> {
    let mut out: Vec<&mut OccurrencePath> = Vec::new();
    // The sources of the copies it released go with the others
    // (mitcad#3657).
    let (objects, released) = match def {
        FeatureDef::RectangularPattern(d) => {
            out.extend(d.context.iter_mut());
            for direction in std::iter::once(&mut d.direction1)
                .chain(d.direction2.iter_mut())
                .chain(d.direction3.iter_mut())
            {
                out.extend(direction.occurrence.as_deref_mut());
                out.extend(direction.from_occurrence.as_deref_mut());
                out.extend(direction.to_occurrence.as_deref_mut());
            }
            out.extend(d.follow.iter_mut().filter_map(|f| f.occurrence.as_mut()));
            (&mut d.objects, &mut d.released)
        }
        FeatureDef::CircularPattern(d) => {
            out.extend(d.context.iter_mut());
            out.extend(d.axis_occurrence.iter_mut());
            out.extend(d.axis2.iter_mut().filter_map(|a| a.occurrence.as_mut()));
            out.extend(d.follow.iter_mut().filter_map(|f| f.occurrence.as_mut()));
            (&mut d.objects, &mut d.released)
        }
        FeatureDef::PathPattern(d) => {
            out.extend(d.context.iter_mut());
            out.extend(d.path_occurrence.iter_mut());
            out.extend(d.follow.iter_mut().filter_map(|f| f.occurrence.as_mut()));
            (&mut d.objects, &mut d.released)
        }
        FeatureDef::Mirror(d) => {
            out.extend(d.context.iter_mut());
            out.extend(d.plane_occurrence.iter_mut());
            // And the sources of the components it made (mitcad#5521).
            out.extend(d.mirrored.iter_mut().map(|m| &mut m.source));
            (&mut d.objects, &mut d.released)
        }
        _ => return out,
    };
    if let PatternObjects::Components { occurrences } = objects {
        out.extend(occurrences.iter_mut());
    }
    out.extend(released.iter_mut().map(|r| &mut r.source));
    out
}

// The steps of the elements, by element number, from the definition and
// the parameters' values (the same order as the patterns' elements).

fn grid_steps(first: &[f64], second: &[f64], third: &[f64]) -> Vec<Step> {
    let mut steps = Vec::with_capacity(first.len() * second.len() * third.len());
    for k in third {
        for j in second {
            for i in first {
                // (Whole steps: `positions` gives integers.)
                steps.push([*i as i32, *j as i32, *k as i32]);
            }
        }
    }
    steps
}

type Values<'v> = dyn FnMut(ParamId) -> Result<f64, String> + 'v;

fn rectangular_steps(
    def: &RectangularPatternDef,
    value: &mut Values<'_>,
) -> Result<Vec<Step>, String> {
    let mut axes = Vec::with_capacity(3);
    for direction in [
        Some(&def.direction1),
        def.direction2.as_ref(),
        def.direction3.as_ref(),
    ] {
        axes.push(match direction {
            Some(direction) => positions(
                quantity("pattern quantity", value(direction.quantity)?)?,
                direction.symmetric,
            ),
            None => vec![0.0],
        });
    }
    if def.layout == RectangularLayout::TwoSided {
        let mut steps: Vec<Step> = axes[0].iter().map(|i| [*i as i32, 0, 0]).collect();
        steps.extend(axes[1].iter().skip(1).map(|j| [0, *j as i32, 0]));
        return Ok(steps);
    }
    Ok(grid_steps(&axes[0], &axes[1], &axes[2]))
}

fn circular_steps(def: &CircularPatternDef, value: &mut Values<'_>) -> Result<Vec<Step>, String> {
    let mut turns = |quantity_param: ParamId, angle_param: ParamId, symmetric: bool| {
        let q = quantity("pattern quantity", value(quantity_param)?)?;
        let angle = value(angle_param)?;
        let full = (angle.abs() - std::f64::consts::TAU).abs() <= 1e-9;
        Ok::<_, String>(positions(q, symmetric && !full))
    };
    let first = turns(def.quantity, def.angle, def.symmetric)?;
    let second = match &def.axis2 {
        Some(second) => turns(second.quantity, second.angle, second.symmetric)?,
        None => vec![0.0],
    };
    Ok(grid_steps(&first, &second, &[0.0]))
}

fn path_steps(def: &PathPatternDef, value: &mut Values<'_>) -> Result<Vec<Step>, String> {
    let q = quantity("pattern quantity", value(def.quantity)?)?;
    Ok(grid_steps(&positions(q, def.symmetric), &[0.0], &[0.0]))
}

/// The steps of a pattern's or mirror's elements by element number
/// (element 0 the original), suppressed ones too.
pub(crate) fn element_steps(def: &FeatureDef, value: &mut Values<'_>) -> Result<Vec<Step>, String> {
    match def {
        FeatureDef::RectangularPattern(d) => rectangular_steps(d, value),
        FeatureDef::CircularPattern(d) => circular_steps(d, value),
        FeatureDef::PathPattern(d) => path_steps(d, value),
        FeatureDef::Mirror(_) => Ok(vec![[0, 0, 0], [1, 0, 0]]),
        FeatureDef::PatternAtPoints(d) => Ok((0..=d.targets.len())
            .map(|i| [i32::try_from(i).unwrap_or(i32::MAX), 0, 0])
            .collect()),
        _ => Err(NOT_A_PATTERN.to_owned()),
    }
}

const NOT_A_PATTERN: &str = "the feature the components follow is not a Rectangular, Circular or Path Pattern or a \
     Pattern at Points";

/// The steps of the copies a pattern or mirror of components places, from
/// its definition and the parameters' values: its active elements', or
/// those of the pattern it follows (`feature` finds that pattern). Empty
/// for other features.
pub(crate) fn copy_steps<'f>(
    def: &FeatureDef,
    feature: &dyn Fn(FeatureUid) -> Option<&'f FeatureDef>,
    value: &mut Values<'_>,
) -> Result<Vec<Step>, String> {
    if !repeats_components(def) {
        return Ok(Vec::new());
    }
    let own_suppressed = repeated(def).map_or(&[][..], |(_, s)| s);
    let (steps, suppressed) = match follow_of(def) {
        Some(follow) => {
            let followed = feature(follow.feature).ok_or_else(|| followed_gone(follow.feature))?;
            check_followable(followed)?;
            let its = repeated(followed).map_or(&[][..], |(_, s)| s);
            (element_steps(followed, value)?, its)
        }
        None => (element_steps(def, value)?, &[][..]),
    };
    Ok(steps
        .into_iter()
        .enumerate()
        .skip(1)
        .filter(|(i, _)| {
            let i = *i as u32;
            !suppressed.contains(&i) && !own_suppressed.contains(&i)
        })
        .map(|(_, step)| step)
        .collect())
}

const FOLLOWED_GONE: &str = "the pattern the components follow is no longer in the design";

/// The error of a pattern followed that a replaced component had and its
/// replacement does not ([`FeatureUid::MISSING`], mitcad#6583), in words.
const FOLLOWED_REPLACED: &str = "the components follow a pattern of a replaced component that the replacement does not have; give them another pattern to follow";

/// Why the pattern followed, `uid`, is not in the design.
fn followed_gone(uid: FeatureUid) -> String {
    if uid.is_missing() {
        FOLLOWED_REPLACED.to_owned()
    } else {
        FOLLOWED_GONE.to_owned()
    }
}

/// Components follow patterns that move and turn their copies: no mirror.
fn check_followable(def: &FeatureDef) -> Result<(), String> {
    match def {
        FeatureDef::RectangularPattern(_)
        | FeatureDef::CircularPattern(_)
        | FeatureDef::PathPattern(_)
        | FeatureDef::PatternAtPoints(_) => Ok(()),
        _ => Err(NOT_A_PATTERN.to_owned()),
    }
}

// Checks.

/// The sources of a pattern or mirror of components: some, each once.
pub(crate) fn check_sources(occurrences: &[OccurrencePath]) -> Result<(), String> {
    if occurrences.is_empty() {
        return Err("no components selected".to_owned());
    }
    for (i, path) in occurrences.iter().enumerate() {
        if path.is_empty() || occurrences[..i].contains(path) {
            return Err("each component occurrence must be selected once".to_owned());
        }
    }
    Ok(())
}

/// The options of patterns of bodies and features that components do not
/// take: scales, joins and skipped copies.
pub(crate) fn check_options(scaled: bool, combine: bool, skipped: bool) -> Result<(), String> {
    if scaled {
        return Err("copies of components cannot be scaled".to_owned());
    }
    if combine {
        return Err("copies of components cannot be joined".to_owned());
    }
    if skipped {
        return Err("copies of components cannot be skipped; suppress their instances".to_owned());
    }
    Ok(())
}

/// What only a pattern or mirror of components has (references picked on
/// other occurrences, a context, a pattern followed) is refused for other
/// objects.
pub(crate) fn check_only_components(objects: &PatternObjects, has_any: bool) -> Result<(), String> {
    if has_any && !matches!(objects, PatternObjects::Components { .. }) {
        return Err(
            "references on other components and followed patterns are for patterns of components"
                .to_owned(),
        );
    }
    Ok(())
}

/// The assembly checks of a pattern or mirror of components (as Pattern
/// at Points' [`super::point_pattern::PointPatternDef::check_components`]):
/// its context places its component, no path goes through a copy of its
/// own or of a later feature, each reference is geometry of the component
/// its occurrence places (its own without one), a source cannot contain
/// the feature's component, and the pattern followed comes earlier and is
/// in the component its occurrence places. Paths that lead nowhere now are
/// left to recompute, which says so.
pub(crate) fn check_components(
    assembly: &Assembly,
    features: &[std::sync::Arc<FeatureEntry>],
    entry: &FeatureEntry,
) -> Result<(), String> {
    let def = &entry.def;
    let component_of = |path: Option<&OccurrencePath>| match path {
        Some(path) => crate::joints::path_component(assembly, ComponentUid::ROOT, &path.0).ok(),
        None => Some(entry.component),
    };
    let context = match def {
        FeatureDef::RectangularPattern(d) => d.context.as_ref(),
        FeatureDef::CircularPattern(d) => d.context.as_ref(),
        FeatureDef::PathPattern(d) => d.context.as_ref(),
        FeatureDef::Mirror(d) => d.context.as_ref(),
        _ => None,
    };
    if let Some(path) = context
        && let Some(component) = component_of(Some(path))
        && component != entry.component
    {
        return Err("the pattern's context must place the pattern's component".to_owned());
    }
    for path in paths(def) {
        for uid in &path.0 {
            if let Some(instance) = assembly.occurrence(*uid).and_then(|o| o.pattern.as_ref()) {
                let before = features
                    .iter()
                    .take_while(|f| f.uid != entry.uid)
                    .any(|f| f.uid == instance.feature);
                if instance.feature == entry.uid || !before {
                    return Err("a pattern cannot depend on its own or a later copy".to_owned());
                }
            }
        }
    }
    // Each reference with the occurrence it is picked on.
    let mut picks: Vec<(Option<&OccurrencePath>, References)> = Vec::new();
    // Those a pattern to an object measures between (mitcad#6559).
    let mut measured: Vec<(Option<&OccurrencePath>, References)> = Vec::new();
    let refs_of = |reference: &GeomRef| {
        let mut refs = References::default();
        reference.add_to(&mut refs);
        refs
    };
    match def {
        FeatureDef::RectangularPattern(d) => {
            for direction in std::iter::once(&d.direction1)
                .chain(&d.direction2)
                .chain(&d.direction3)
            {
                picks.push((direction.occurrence.as_deref(), refs_of(&direction.axis)));
                for (reference, occurrence) in [
                    (&direction.from, &direction.from_occurrence),
                    (&direction.to, &direction.to_occurrence),
                ] {
                    if let Some(reference) = reference {
                        measured.push((occurrence.as_deref(), refs_of(reference)));
                    }
                }
            }
        }
        FeatureDef::CircularPattern(d) => {
            picks.push((d.axis_occurrence.as_ref(), refs_of(&d.axis)));
            if let Some(second) = &d.axis2 {
                picks.push((second.occurrence.as_ref(), refs_of(&second.axis)));
            }
        }
        FeatureDef::PathPattern(d) => {
            let mut refs = References::default();
            d.path.add_to(&mut refs);
            picks.push((d.path_occurrence.as_ref(), refs));
        }
        FeatureDef::Mirror(d) => picks.push((d.plane_occurrence.as_ref(), refs_of(&d.plane))),
        _ => {}
    }
    let axes = picks.len();
    for (i, (occurrence, refs)) in picks.iter().chain(&measured).enumerate() {
        let Some(component) = component_of(*occurrence) else {
            continue;
        };
        for uid in &refs.features {
            if let Some(other) = features.iter().find(|f| f.uid == *uid)
                && (crate::joints::placed_geometry(&other.def)
                    || other.def.makes_curve()
                    || matches!(other.def, FeatureDef::SpatialSketch(_)))
                && other.component != component
            {
                if i >= axes {
                    return Err(
                        "the object to measure from or to pattern to is not geometry of the \
                         component it is picked on"
                            .to_owned(),
                    );
                }
                return Err(
                    "an axis, path or plane is not geometry of the component it is picked on"
                        .to_owned(),
                );
            }
        }
    }
    if let Some((PatternObjects::Components { occurrences }, _)) = repeated(def) {
        for path in occurrences {
            let Ok(component) =
                crate::joints::path_component(assembly, ComponentUid::ROOT, &path.0)
            else {
                continue;
            };
            // The copies go into the active component (`entry.component`):
            // a copy of it, or of a component it is in, would sit inside
            // what it copies. The message says the cause and the way out
            // (mitcad#5528).
            if component.is_root() || assembly.contains(component, entry.component) {
                return Err(
                    "the picked component is the active component or contains it, so it \
                     cannot be copied into itself: choose Activate Component on its parent \
                     component (or the root), then run the command again"
                        .to_owned(),
                );
            }
        }
    }
    if let Some(follow) = follow_of(def)
        && let Some(position) = features.iter().position(|f| f.uid == follow.feature)
    {
        let followed = &features[position];
        check_followable(&followed.def)?;
        let earlier = features
            .iter()
            .take_while(|f| f.uid != entry.uid)
            .any(|f| f.uid == follow.feature);
        if !earlier {
            return Err(
                "the pattern the components follow must come before this one in the timeline"
                    .to_owned(),
            );
        }
        if let Some(component) = component_of(follow.occurrence.as_ref())
            && component != followed.component
        {
            return Err(
                "the pattern the components follow is not in the component it is picked on"
                    .to_owned(),
            );
        }
    }
    Ok(())
}

// Evaluation.

/// The occurrence that places the feature's component: `context`, or its
/// first placement.
fn context_path(
    assembly: &Assembly,
    component: ComponentUid,
    context: Option<&OccurrencePath>,
) -> Result<OccurrencePath, String> {
    let path = match context {
        Some(path) => path.clone(),
        None if component.is_root() => OccurrencePath::default(),
        None => OccurrencePath(crate::links::first_path(assembly, component, None)?),
    };
    if crate::joints::path_component(assembly, ComponentUid::ROOT, &path.0)
        .is_ok_and(|c| c != component)
    {
        return Err("the pattern's context must place the pattern's component".to_owned());
    }
    Ok(path)
}

/// The transform from the design's coordinates into the feature's
/// component's, through its context occurrence.
pub(crate) fn local_frame<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    context: Option<&OccurrencePath>,
) -> Result<Transform, String> {
    let path = context_path(ctx.env.assembly, ctx.component(), context)?;
    let world = placement(ctx, &path).map_err(|_| {
        "the occurrence that places the pattern's component is no longer in the design".to_owned()
    })?;
    Ok(inverse(&world))
}

/// The placement of the component an occurrence path (absolute) ends in,
/// in the feature's component's coordinates.
fn frame_of<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    path: &OccurrencePath,
    context: Option<&OccurrencePath>,
    what: &str,
) -> Result<Transform, String> {
    let local = local_frame(ctx, context)?;
    let placed = placement(ctx, path).map_err(|_| format!("{what} is no longer in the design"))?;
    Ok(local.after(&placed))
}

/// An axis picked on an occurrence (or in the feature's component without
/// one), in the feature's component's coordinates.
pub(crate) fn axis_at<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    axis: &GeomRef,
    occurrence: Option<&OccurrencePath>,
    context: Option<&OccurrencePath>,
) -> Result<DatumAxis, String> {
    let Some(path) = occurrence else {
        return ctx.axis(axis);
    };
    let local = local_frame(ctx, context)?;
    if crate::joints::path_component(ctx.env.assembly, ComponentUid::ROOT, &path.0).is_err() {
        return Err("the occurrence the axis is picked on is no longer in the design".to_owned());
    }
    axis_in(ctx, axis, path, &local)
}

/// A plane picked on an occurrence, as [`axis_at`] gives an axis.
pub(crate) fn plane_at<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    plane: &GeomRef,
    occurrence: Option<&OccurrencePath>,
    context: Option<&OccurrencePath>,
) -> Result<DatumPlane, String> {
    let Some(path) = occurrence else {
        return ctx.plane(plane);
    };
    let local = local_frame(ctx, context)?;
    if crate::joints::path_component(ctx.env.assembly, ComponentUid::ROOT, &path.0).is_err() {
        return Err("the occurrence the plane is picked on is no longer in the design".to_owned());
    }
    plane_in(ctx, plane, path, &local)
}

/// A point picked on an occurrence, as [`axis_at`] gives an axis (an object
/// a rectangular pattern measures from or patterns to, mitcad#6559).
pub(crate) fn point_at<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    point: &GeomRef,
    occurrence: Option<&OccurrencePath>,
    context: Option<&OccurrencePath>,
) -> Result<[f64; 3], String> {
    let Some(path) = occurrence else {
        return ctx.point(point);
    };
    let local = local_frame(ctx, context)?;
    if crate::joints::path_component(ctx.env.assembly, ComponentUid::ROOT, &path.0).is_err() {
        return Err("the occurrence the point is picked on is no longer in the design".to_owned());
    }
    point_in(ctx, point, path, &local)
}

/// A path's elements worked out in the component of the occurrence it is
/// picked on (a sketch's curves are in their component's coordinates),
/// carried into the feature's component.
pub(crate) fn carried<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    all: Vec<Transform>,
    occurrence: Option<&OccurrencePath>,
    context: Option<&OccurrencePath>,
) -> Result<Vec<Transform>, String> {
    let Some(path) = occurrence else {
        return Ok(all);
    };
    let frame = frame_of(ctx, path, context, "the occurrence the path is picked on")?;
    let back = inverse(&frame);
    Ok(all.iter().map(|t| frame.after(t).after(&back)).collect())
}

/// The copies of a pattern of components at its own active elements: the
/// step and the transform of each (`steps` by element number).
pub(crate) fn own_copies(
    elements: &[super::pattern::Element],
    steps: &[Step],
) -> Result<Vec<(Step, Transform)>, String> {
    elements
        .iter()
        .map(|e| {
            steps
                .get(e.index as usize)
                .map(|step| (*step, e.transform))
                .ok_or_else(|| "the pattern's copies could not be numbered".to_owned())
        })
        .collect()
}

/// The copies of a pattern of components that follows another pattern:
/// at each active instance of it (its element moved into the feature's
/// component through the occurrence that places it), less the feature's
/// own `suppressed` elements (by the followed pattern's numbers).
pub(crate) fn followed_copies<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    follow: &FollowPattern,
    context: Option<&OccurrencePath>,
    suppressed: &[u32],
) -> Result<Vec<(Step, Transform)>, String> {
    let Some(entry) = ctx.env.feature(follow.feature).cloned() else {
        return Err(followed_gone(follow.feature));
    };
    check_followable(&entry.def)?;
    if entry.suppressed {
        return Err("the pattern the components follow is suppressed".to_owned());
    }
    let all = ctx.feature_elements(follow.feature).map_err(|_| {
        "the pattern the components follow has no result here: it failed or is suppressed"
            .to_owned()
    })?;
    let steps = element_steps(&entry.def, &mut |id| ctx.param(id))?;
    if all.len() != steps.len() {
        return Err(
            "the instances of the pattern the components follow could not be numbered".to_owned(),
        );
    }
    let its = repeated(&entry.def).map_or(&[][..], |(_, s)| s);
    // The copies its Boundary or stepped values left out (mitcad#5454).
    let not_made = ctx
        .feature_copy_steps(follow.feature)
        .map(|record| record.left_out)
        .unwrap_or_default();
    let frame = match &follow.occurrence {
        Some(path) => frame_of(
            ctx,
            path,
            context,
            "the occurrence that places the pattern the components follow",
        )?,
        None => Transform::IDENTITY,
    };
    let back = inverse(&frame);
    let mut copies = Vec::new();
    for (i, (transform, step)) in all.iter().zip(&steps).enumerate().skip(1) {
        let number = i as u32;
        if its.contains(&number) || suppressed.contains(&number) || not_made.contains(&number) {
            continue;
        }
        if !transform.is_rigid() {
            return Err(
                "the pattern the components follow scales or mirrors its copies; components \
                 follow only copies that are moved and turned"
                    .to_owned(),
            );
        }
        copies.push((*step, frame.after(transform).after(&back)));
    }
    Ok(copies)
}

/// The mirror plane of a Mirror of components, for [`place_copies`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct MirrorPlane<'m> {
    /// The plane's unit normal, in the feature's component.
    pub normal: [f64; 3],
    /// Each copy is turned about a plane through the centre of its
    /// component's contents (mitcad#5135), the own plane they are
    /// symmetric about where there is one (mitcad#5446), not about the
    /// origin plane at right angles to the mirror plane (a mirror saved
    /// before mitcad#5135, until it is edited).
    pub about_centre: bool,
    /// A source symmetric about none of its own planes is reported
    /// ([`Unmirrored`]) for a mirrored component of its own (mitcad#5521):
    /// a mirror added or edited since.
    pub images: bool,
    /// The mirrored components it has (mitcad#5521).
    pub mirrored: &'m [MirroredComponent],
}

/// The mirrored component of `source` among `mirrored` (mitcad#5521),
/// while that component is in the design: its copy is an occurrence of it.
pub(crate) fn mirrored_of<'m>(
    assembly: &Assembly,
    mirrored: &'m [MirroredComponent],
    source: &OccurrencePath,
) -> Option<&'m MirroredComponent> {
    mirrored
        .iter()
        .find(|m| m.source == *source && !m.deleted && assembly.exists(m.component))
}

/// Whether the mirrored component of `source` among `mirrored` was deleted
/// by hand (mitcad#5590): its copy stays an occurrence of the source and no
/// new mirrored component is made for it.
pub(crate) fn declined_mirrored(mirrored: &[MirroredComponent], source: &OccurrencePath) -> bool {
    mirrored.iter().any(|m| m.source == *source && m.deleted)
}

/// The mirrored components of a Mirror of components (mitcad#5521); none
/// for other features.
pub(crate) fn mirrored(def: &FeatureDef) -> &[MirroredComponent] {
    match def {
        FeatureDef::Mirror(d) => &d.mirrored,
        _ => &[],
    }
}

/// The placement of a mirrored copy of a component (mitcad#3111): the
/// mirror image of `original` (its placement in the feature's component)
/// in the plane that `reflection` reflects in, made rigid by reflecting
/// the component in its own plane through `centre` (in its own
/// coordinates) across its own axis `own_axis` (0 X, 1 Y, 2 Z):
/// `R ∘ P ∘ S_c` with `S_c = T(c) ∘ S ∘ T(−c)`. With `centre` the centre
/// of the component's contents (mitcad#5135) the copy fills the box the
/// mirror image fills: `c` lands on its mirror image and the box is
/// symmetric about it. Two reflections, so the placement stays rigid. The
/// copy is the exact mirror image when the contents are symmetric about
/// that own plane (mitcad#5446, [`reflection_axis`] chooses it), and always
/// for a mirrored component (mitcad#5521), whose contents are the source's
/// reflected in its origin plane across `own_axis` (`centre` the origin).
pub(crate) fn mirrored_placement(
    reflection: &Transform,
    original: &Transform,
    centre: [f64; 3],
    own_axis: usize,
) -> Transform {
    let flip = Transform::mirror(centre, unit_axis(own_axis)).expect("a unit axis");
    reflection.after(&original.after(&flip))
}

/// The unit vector of a component's own axis `k` (0 X, 1 Y, 2 Z).
fn unit_axis(k: usize) -> [f64; 3] {
    std::array::from_fn(|r| f64::from(u8::from(r == k)))
}

/// The component's own axis most nearly parallel to the mirror plane of
/// unit `normal` as `original` places the component (its X, then Y, then
/// Z axis on a tie): its own plane across that axis is the one most nearly
/// at right angles to the mirror plane, the plane a mirrored copy is
/// reflected in when its contents are symmetric about none of its own
/// planes (mitcad#3111, mitcad#5135).
pub(crate) fn across_axis(original: &Transform, normal: [f64; 3]) -> usize {
    let mut best = (f64::INFINITY, 0usize);
    for k in 0..3 {
        // Where the component's own axis k points (a column of the
        // row-major linear part).
        let axis: [f64; 3] = std::array::from_fn(|r| original.linear[r][k]);
        let along = dot(axis, normal).abs();
        if along < best.0 - 1e-9 {
            best = (along, k);
        }
    }
    best.1
}

/// The component's own axis most nearly along unit `normal` as `original`
/// places it (its X, then Y, then Z axis on a tie): a mirrored component
/// (mitcad#5521) reflects its source's contents in its own plane across
/// that axis, the one most nearly parallel to the mirror plane, so that a
/// source placed square to the plane gets a mirrored component placed
/// without a turn.
pub(crate) fn along_axis(original: &Transform, normal: [f64; 3]) -> usize {
    let mut best = (f64::NEG_INFINITY, 0usize);
    for k in 0..3 {
        let axis: [f64; 3] = std::array::from_fn(|r| original.linear[r][k]);
        let along = dot(axis, normal).abs();
        if along > best.0 + 1e-9 {
            best = (along, k);
        }
    }
    best.1
}

/// The bodies of a component's contents at this point of the timeline, in
/// its own coordinates, and the centre of their bounding box
/// (mitcad#5135): its bodies and those of the occurrences placed in it,
/// as an envelope gathers them; the centre its origin when it has none.
/// Read through the context, so that a mirror of it is computed again when
/// they change.
struct Contents<S> {
    sources: super::envelope::Sources<S>,
    centre: [f64; 3],
    /// The fingerprint of the bodies (their versions) and of where they
    /// are, for [`SymmetryAnswers`].
    key: u128,
}

fn contents_of<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    component: ComponentUid,
) -> Result<Contents<K::Shape>, String> {
    let mut sources = Vec::new();
    let first = ctx.reads.len();
    // The definition's contents, also what a step took out of one placement
    // of it (mitcad#8216): the copies stay where they are.
    let none = crate::ended_placements::EndedPlacements::default();
    super::envelope::gather(
        ctx,
        component,
        Transform::IDENTITY,
        &mut sources,
        &none,
        &[],
    )?;
    let mut key = Fingerprint::new("mirrored-contents");
    for read in &ctx.reads[first..] {
        read.fingerprint(&mut key, ctx.env.params);
    }
    for (_, placement) in &sources {
        for value in placement
            .linear
            .iter()
            .flatten()
            .chain(&placement.translation)
        {
            key.f64(*value);
        }
    }
    let bounds = super::envelope::placed_bounds(ctx.kernel, &sources)?;
    let centre = bounds.map_or([0.0; 3], |b| {
        std::array::from_fn(|i| (b.min[i] + b.max[i]) / 2.0)
    });
    Ok(Contents {
        sources,
        centre,
        key: key.finish(),
    })
}

/// How many of the kernel's symmetry answers a document keeps besides
/// those the recompute going on and the one before it asked for.
const KEPT_ANSWERS: usize = 64;

/// What the kernel answered of the symmetry of mirrored components'
/// contents ([`Kernel::symmetric_plane`]), by the fingerprint of all it
/// depends on (mitcad#6117, `recompute::Cache::symmetry`). A mirror asks at
/// every recompute, for each source in the same order: an answer used by
/// the recompute going on or the one before it is never dropped, however
/// many sources there are (mitcad#7018: dropping the oldest of more than
/// [`KEPT_ANSWERS`] dropped each just before it was asked for again), and
/// of the others those used last stay.
#[derive(Debug, Default)]
#[doc(hidden)]
pub struct SymmetryAnswers(Mutex<KeptAnswers>);

#[derive(Debug, Default)]
struct KeptAnswers {
    /// Each answer with the round and the turn it was last used in.
    answers: BTreeMap<u128, (SymmetricPlane, u64, u64)>,
    /// The recompute going on, counted ([`SymmetryAnswers::next_round`]).
    round: u64,
    turn: u64,
    /// Recomputes inside the one going on count with it.
    held: bool,
}

impl SymmetryAnswers {
    fn known(&self, key: u128) -> Option<SymmetricPlane> {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.turn += 1;
        let (round, turn) = (kept.round, kept.turn);
        let (answer, used, at) = kept.answers.get_mut(&key)?;
        (*used, *at) = (round, turn);
        Some(*answer)
    }

    fn keep(&self, key: u128, answer: SymmetricPlane) {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.turn += 1;
        let (round, turn) = (kept.round, kept.turn);
        kept.answers.insert(key, (answer, round, turn));
    }

    /// A recompute begins: the answers neither of the last two used go but
    /// for the [`KEPT_ANSWERS`] used last.
    pub(crate) fn next_round(&self) {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if kept.held {
            return;
        }
        kept.round += 1;
        let recent = kept.round.saturating_sub(2);
        let mut older: Vec<(u64, u128)> = kept
            .answers
            .iter()
            .filter(|(_, (_, round, _))| *round < recent)
            .map(|(key, (_, _, turn))| (*turn, *key))
            .collect();
        older.sort_unstable();
        let gone = older.len().saturating_sub(KEPT_ANSWERS);
        for (_, key) in older.into_iter().take(gone) {
            kept.answers.remove(&key);
        }
    }

    /// Whether the recomputes that begin from here on are part of the one
    /// going on: the saved Positions' (`recompute/positions.rs`).
    pub(crate) fn hold_round(&self, held: bool) {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.held = held;
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        let kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.answers.len()
    }
}

/// What the symmetry test says of a source's contents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ContentSymmetry {
    /// Symmetric about the plane chosen.
    Symmetric,
    /// Tested, and symmetric about none of their own planes.
    None,
    /// None found, and the test ran out of its limit about a plane
    /// (mitcad#6117).
    RanOut,
    /// The kernel could test them about no plane, or there are no bodies.
    Untested,
}

/// The component's own axis across whose plane through the centre of its
/// contents a mirrored copy is reflected ([`mirrored_placement`],
/// mitcad#5446): the first own plane through the centre that the contents
/// are symmetric about, every face of every body of them within the
/// design's tolerance (its join tolerance, else
/// [`crate::DEFAULT_SYMMETRY_TOLERANCE`]; [`Kernel::symmetric_plane`] on
/// the bodies together), so that the copy is their exact mirror image.
/// The plane at right angles to the mirror plane ([`across_axis`], the
/// rule before) is tried first, so that a copy that was already the exact
/// mirror image keeps its placement, then the X, Y and Z planes. A plane
/// the kernel cannot test the contents about is not one they are
/// symmetric about, and the next one is tested (mitcad#5459: lettering
/// whose letters nearly match across one plane, symmetric about its Z
/// mid-plane). Contents symmetric about none of them, without bodies, or
/// that the kernel cannot test about any are reflected in the plane at
/// right angles to the mirror plane, as before: the test fails the feature
/// only where it ran out of memory, which says nothing of the contents
/// (W-1030).
///
/// With it whether the contents are symmetric about the plane found
/// (mitcad#5521, [`ContentSymmetry`]). The kernel's test gives a plane up at
/// the first face that is not symmetric and has a limit of work; contents
/// it leaves open past that count as symmetric about none (mitcad#6117).
/// Its answer is kept, a failed or cancelled test's is not.
fn reflection_axis<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    contents: &Contents<K::Shape>,
    original: &Transform,
    normal: [f64; 3],
) -> Result<(usize, ContentSymmetry), String> {
    let across = across_axis(original, normal);
    if contents.sources.is_empty() {
        return Ok((across, ContentSymmetry::Untested));
    }
    let tolerance = ctx
        .join_tolerance()
        .unwrap_or(crate::DEFAULT_SYMMETRY_TOLERANCE);
    let axes: Vec<usize> = std::iter::once(across)
        .chain((0..3).filter(|k| *k != across))
        .collect();
    let mut key = Fingerprint::new("symmetric-plane");
    key.u128(contents.key).f64(tolerance).u64(across as u64);
    for value in contents.centre {
        key.f64(value);
    }
    let key = key.finish();
    let answer = match ctx.env.symmetry.known(key) {
        Some(answer) => answer,
        None => {
            let normals: Vec<[f64; 3]> = axes.iter().map(|k| unit_axis(*k)).collect();
            let asked = placed_together(ctx.kernel, &contents.sources).and_then(|shape| {
                ctx.kernel
                    .symmetric_plane(&shape, contents.centre, &normals, tolerance)
            });
            let answer = match asked {
                Ok(answer) => answer,
                Err(error) => {
                    let error = error.to_string();
                    return if KernelError::is_out_of_memory(&error) {
                        Err(error)
                    } else {
                        Ok((across, ContentSymmetry::Untested))
                    };
                }
            };
            ctx.env.symmetry.keep(key, answer);
            answer
        }
    };
    Ok(match answer.plane.and_then(|i| axes.get(i)) {
        Some(axis) => (*axis, ContentSymmetry::Symmetric),
        None if answer.ran_out => (across, ContentSymmetry::RanOut),
        None if answer.tested => (across, ContentSymmetry::None),
        None => (across, ContentSymmetry::Untested),
    })
}

/// The sources placed in the component's coordinates as one shape: the
/// one body as it is, several in a compound. The inputs stay as they are.
fn placed_together<K: Kernel>(
    kernel: &K,
    sources: &super::envelope::Sources<K::Shape>,
) -> Result<K::Shape, crate::kernel::KernelError> {
    let mut shapes = Vec::with_capacity(sources.len());
    for (shape, placement) in sources {
        shapes.push(if *placement == Transform::IDENTITY {
            shape.clone()
        } else {
            kernel.transform_shape(shape, placement, None)?
        });
    }
    if shapes.len() == 1 {
        Ok(shapes.remove(0))
    } else {
        kernel.compound(&shapes)
    }
}

/// Places the copies of the sources: every source at every copy, each in
/// the occurrence the definition state keeps for it (`step`), but the
/// copies `released` (mitcad#3657), which are ordinary occurrences now.
/// `mirror`: the copies are mirror images in its plane
/// ([`mirrored_placement`]).
pub(crate) fn place_copies<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    occurrences: &[OccurrencePath],
    context: Option<&OccurrencePath>,
    copies: &[(Step, Transform)],
    mirror: Option<MirrorPlane<'_>>,
    released: &[ReleasedCopy],
) -> Result<FeatureOutput<K::Shape>, String> {
    // Read even missing paths, so that undo or a restored occurrence
    // evaluates the feature again; a missing one never resolves to the
    // origin.
    for path in occurrences {
        for uid in &path.0 {
            ctx.placement(*uid);
        }
    }
    let local = local_frame(ctx, context)?;
    // The copies by their sources and steps: a search of every occurrence
    // per copy grew with the square of the copies (mitcad#3721).
    let assembly = ctx.env.assembly;
    let placed_copies = assembly.pattern_copies(ctx.uid);
    let mut placements = Vec::new();
    let mut unmirrored = Vec::new();
    for source in occurrences {
        let Ok(component) =
            crate::joints::path_component(ctx.env.assembly, ComponentUid::ROOT, &source.0)
        else {
            return Err("a component the pattern repeats is no longer in the design".to_owned());
        };
        let original = local.after(&placement(ctx, source).map_err(|_| {
            "a component the pattern repeats is not in the design at this point of the timeline"
                .to_owned()
        })?);
        // A mirrored copy turns about the centre of its contents
        // (mitcad#5135), in the own plane through it that they are
        // symmetric about (mitcad#5446), once per source; the copy of a
        // source with a mirrored component of its own (mitcad#5521) is an
        // occurrence of that component, its contents the source's
        // reflected in its origin plane across the axis it keeps.
        let made = mirror.and_then(|plane| mirrored_of(assembly, plane.mirrored, source));
        let (centre, own_axis) = match (mirror, made) {
            (Some(_), Some(made)) => {
                let (name, image) = (assembly.name(component), assembly.name(made.component));
                ctx.inform(if made.undecided {
                    format!(
                        "{name} is too detailed for a quick symmetry check, so its mirror image is \
                         the component {image}, which mirrors its bodies"
                    )
                } else {
                    format!(
                        "{name} is symmetric about none of its own planes, so its mirror image is \
                         the component {image}, which mirrors its bodies"
                    )
                });
                ([0.0; 3], usize::from(made.axis.min(2)))
            }
            (Some(plane), None) if plane.about_centre => {
                let contents = contents_of(ctx, component)?;
                let (axis, symmetric) = reflection_axis(ctx, &contents, &original, plane.normal)?;
                // Symmetric about none of its own planes: the document
                // makes it a mirrored component (mitcad#5521), unless one
                // made for it was deleted by hand (mitcad#5590): then the
                // copy stays turned, as Messages say.
                // A test that ran out counts as that, and Messages say so
                // (mitcad#6117).
                let undecided = symmetric == ContentSymmetry::RanOut;
                if undecided || symmetric == ContentSymmetry::None {
                    let name = assembly.name(component);
                    if plane.images && !declined_mirrored(plane.mirrored, source) {
                        let along = along_axis(&original, plane.normal);
                        unmirrored.push(Unmirrored {
                            source: source.clone(),
                            axis: u8::try_from(along).unwrap_or(0),
                            undecided,
                        });
                    } else if undecided {
                        ctx.inform(format!(
                            "{name} is too detailed for a quick symmetry check, so its copy is \
                             turned, not mirrored"
                        ));
                    } else if plane.images {
                        ctx.inform(format!(
                            "{name} is symmetric about none of its own planes and its mirrored \
                             component was deleted, so its copy is turned, not mirrored"
                        ));
                    }
                }
                (contents.centre, axis)
            }
            (Some(plane), None) => ([0.0; 3], across_axis(&original, plane.normal)),
            (None, _) => ([0.0; 3], 0),
        };
        for (step, element) in copies {
            if is_released(released, &instance(ctx.uid, source, *step)) {
                continue;
            }
            let uid = placed_copies
                .get(&(source.0.as_slice(), *step))
                .copied()
                .ok_or_else(|| {
                    "a copy of a repeated component is not set up; edit the pattern to place it"
                        .to_owned()
                })?;
            let placed = match mirror {
                Some(_) => mirrored_placement(element, &original, centre, own_axis),
                None => element.after(&original),
            };
            if !placed.is_rigid() {
                return Err(
                    "a copy of a component would be scaled or mirrored; components are only moved \
                     and turned"
                        .to_owned(),
                );
            }
            placements.push(PlacementChange::Set(uid, placed));
        }
    }
    Ok(FeatureOutput {
        placements,
        extras: Extras {
            unmirrored,
            ..Extras::default()
        },
        ..FeatureOutput::default()
    })
}

/// The definition-state key of a copy of `source` at `step`.
pub(crate) fn instance(
    feature: FeatureUid,
    source: &OccurrencePath,
    step: Step,
) -> PatternInstance {
    PatternInstance {
        feature,
        source: source.clone(),
        target: None,
        step: Some(step),
    }
}

#[cfg(test)]
#[path = "component_pattern_tests.rs"]
mod tests;

#[cfg(test)]
mod symmetry_answers_tests {
    use super::*;

    fn answer() -> SymmetricPlane {
        SymmetricPlane::default()
    }

    /// Mirrors with many more sources than are kept otherwise ask for each
    /// at every recompute, in the same order: all are known from the
    /// second on (mitcad#7018).
    #[test]
    fn every_answer_a_recompute_asks_for_again_is_known() {
        let sources = 3 * KEPT_ANSWERS as u128;
        let kept = SymmetryAnswers::default();
        let recompute = || {
            kept.next_round();
            let mut asked = 0;
            for key in 0..sources {
                if kept.known(key).is_none() {
                    asked += 1;
                    kept.keep(key, answer());
                }
            }
            asked
        };
        assert_eq!(recompute(), sources);
        for _ in 0..4 {
            assert_eq!(recompute(), 0);
        }
    }

    /// Answers nothing asks for any more go, but for the last ones used.
    #[test]
    fn answers_no_longer_asked_for_go() {
        let kept = SymmetryAnswers::default();
        for round in 0..10_u128 {
            kept.next_round();
            for key in 0..100 {
                kept.keep(1000 * round + key, answer());
            }
        }
        assert!(kept.len() <= 300 + KEPT_ANSWERS, "{}", kept.len());
        assert!(kept.known(9099).is_some());
        assert!(kept.known(0).is_none());
    }
}
