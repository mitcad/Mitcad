// SPDX-License-Identifier: MIT
//! Discard History (mitcad#3720): the bodies a component's timeline leaves
//! become bodies of a base feature (`features/base.rs`) and the features
//! that made them are removed, in one undo step.
//!
//! - Every body the component has at the timeline marker (solid, surface,
//!   mesh, hidden ones too) becomes a body of one new base feature, its id
//!   new (`<base>.b<n>`), with its name, colour, appearance, material,
//!   visibility, per-face appearances (renamed to the base feature's
//!   faces) and stored properties (mitcad#3764). The faces an appearance
//!   linked to a removed feature paints (`feature_appearances.rs`) get it
//!   as per-face appearances, so they look the same (mitcad#5800). A body that already is a base feature's and that no later
//!   feature changed (an imported mesh) keeps its base feature as it is,
//!   so it is not copied.
//! - The component's sketches, construction geometry and modelling
//!   features go; its parameters stay as user parameters (drawings' texts
//!   may use them). Features after the timeline marker and suppressed ones
//!   go too: the plan counts them, as that work is lost.
//! - What stays is re-pointed to the new bodies' faces and edges, as
//!   Replace with a Link re-points (`save_component.rs`): the component's
//!   joints, rigid groups, motion links, patterns of components, Move and
//!   Capture Position of occurrences; other components' features (joints,
//!   sketches and construction geometry on its faces, links to its
//!   bodies), annotations, comments, selection sets, decals, print plate
//!   items, image references, gravity, the CAM, mass overrides, View › Show
//!   per occurrence (mitcad#6508), Isolate, Display States, analyses,
//!   explode views, simulation studies (mitcad#6512), contact sets and
//!   drawing picks, hatch
//!   choices and links between views. Construction geometry and
//!   sketches that a kept joint or other assembly feature uses stay with
//!   it.
//! - Left alone: linked and library components (refused: their bodies'
//!   history is their file's), BUILD parts (a derived part, a bound length,
//!   an edge frame) and sheet metal bodies (their flat patterns are built
//!   from their features): those keep the features they need.
//! - **Flatten**: the bodies of every visible occurrence inside the
//!   component, placed as they are now in the component's coordinates
//!   (rigid moves by location, `Kernel::move_shape`), become bodies of the
//!   component itself; the occurrences placed in it, the components only it
//!   holds and its joints, rigid groups and patterns of components go.
//!   Linked and library components, BUILD parts and components with sheet
//!   metal bodies stay placed where they are, directly in the component:
//!   one occurrence for each placement of the sub-assembly they were in
//!   (mitcad#6654, `kept_placements.rs`), which keeps its own when it is
//!   placed outside the component too.
//!   With **one body per component**, each placed component's bodies are
//!   one compound body (of each kind: solids, surfaces, meshes).
//!
//! A reference to a flattened body names the placement it sees it in by
//! its occurrence path: the path and the body's references are read
//! together, in the JSON form of what holds them ([`Pointing`]), so a
//! reference to one copy of a component placed three times follows that
//! copy's new body.

#[allow(unused_imports)]
use crate::ops::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde_json::Value;

use super::copy::Standing;
use super::kept_placements::{KeptPlacement, StandIns};
use super::save_component::{Renames, edit_def, occurrence_path, relink, subtree};
use super::taken_in::TakenBody;
use super::{Annotation, BodyAttributes, DocState, Document, ModelError, invalid};
use crate::assembly::{Assembly, inverse};
use crate::def_json::{PARAM, Place};
use crate::exchange::{BodyKind, ImportBody, unique_name};
use crate::features::{
    BaseDef, FeatureDef, FeatureEntry, OccurrencePath, Operation, PatternObjects, RemoveBodyDef,
};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::links::OccurrenceLink;
use crate::parameters::ParamId;
use crate::properties::{PropertyOwner, PropertyStore};
use crate::recompute::ChangeHead;
use crate::transform::Transform;

/// The choices of Discard History.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiscardHistoryOptions {
    /// The bodies of the occurrences inside the component become its own.
    pub flatten: bool,
    /// With `flatten`: each placed component's bodies as one compound body.
    pub one_body_per_component: bool,
}

/// What Discard History removes, keeps and leaves alone
/// ([`Document::discard_history_plan`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiscardHistoryPlan {
    /// The component's name (the design's for the root).
    pub name: String,
    /// Modelling features removed (sketches, construction geometry and
    /// assembly features counted apart).
    pub features: usize,
    pub sketches: usize,
    /// Construction planes, axes and points removed.
    pub construction: usize,
    /// Joints, rigid groups, patterns of components and the other assembly
    /// features removed (Flatten).
    pub assembly_items: usize,
    /// Of all removed, those suppressed and those after the timeline
    /// marker: their work is lost.
    pub suppressed: usize,
    pub after_marker: usize,
    /// Bodies that become bodies of the new base feature.
    pub new_bodies: usize,
    /// Bodies of base features kept as they are.
    pub kept_bodies: usize,
    /// Flatten: the components that go and the occurrences removed.
    pub components: usize,
    pub occurrences: usize,
    /// Left alone: sheet metal bodies, BUILD parts, and (Flatten) linked,
    /// library and other components that stay placed.
    pub sheet_bodies: usize,
    pub build_parts: usize,
    pub kept_components: usize,
}

/// `a`, `a and b`, `a, b and c`.
fn listed(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

impl DiscardHistoryPlan {
    /// What is lost and what becomes of the bodies, in words, for the
    /// confirmation and for scripts (the application words it with its own
    /// plural forms from the counts).
    pub fn lost_message(&self) -> String {
        let mut removed = Vec::new();
        if self.features > 0 {
            removed.push(format!("features ({})", self.features));
        }
        if self.sketches > 0 {
            removed.push(format!("sketches ({})", self.sketches));
        }
        if self.construction > 0 {
            removed.push(format!(
                "construction planes, axes and points ({})",
                self.construction
            ));
        }
        if self.assembly_items > 0 {
            removed.push(format!(
                "joints and other assembly features ({})",
                self.assembly_items
            ));
        }
        let mut sentences = vec![if removed.is_empty() {
            "No feature is removed.".to_owned()
        } else {
            format!("Removed: {}.", listed(&removed))
        }];
        if self.occurrences > 0 || self.components > 0 {
            sentences.push(format!(
                "Placed components removed ({}), with the components only they placed ({}); \
                 their bodies stay where they are.",
                self.occurrences, self.components
            ));
        }
        match (self.suppressed, self.after_marker) {
            (0, 0) => {}
            (suppressed, 0) => sentences.push(format!(
                "Suppressed among them ({suppressed}): that work will be lost."
            )),
            (0, after) => sentences.push(format!(
                "After the timeline marker among them ({after}): that work will be lost."
            )),
            (suppressed, after) => sentences.push(format!(
                "Suppressed among them ({suppressed}) and after the timeline marker ({after}): \
                 that work will be lost."
            )),
        }
        sentences.push(format!(
            "Bodies without history: made now ({}), kept as they are ({}).",
            self.new_bodies, self.kept_bodies
        ));
        sentences.join(" ")
    }

    /// What it leaves alone, in words, or None when nothing.
    pub fn left_alone_message(&self) -> Option<String> {
        let mut parts = Vec::new();
        if self.sheet_bodies > 0 {
            parts.push(format!(
                "sheet metal bodies ({}) with the features their flat patterns are built from",
                self.sheet_bodies
            ));
        }
        if self.build_parts > 0 {
            parts.push(format!(
                "BUILD parts ({}) with the features that make them",
                self.build_parts
            ));
        }
        if self.kept_components > 0 {
            parts.push(format!(
                "linked, library, BUILD and sheet metal components ({}), placed where they are",
                self.kept_components
            ));
        }
        (!parts.is_empty()).then(|| format!("Left alone: {}.", listed(&parts)))
    }
}

/// A feature that places or joins occurrences rather than modelling: it
/// stays (re-pointed), unless Flatten takes the occurrences.
fn is_assembly_item<P>(def: &FeatureDef<P>) -> bool {
    let objects = match def {
        FeatureDef::MoveOccurrence(_)
        | FeatureDef::CapturePosition(_)
        | FeatureDef::Joint(_)
        | FeatureDef::AsBuiltJoint(_)
        | FeatureDef::JointOrigin(_)
        | FeatureDef::RigidGroup(_)
        | FeatureDef::ConstraintSet(_)
        | FeatureDef::MotionLink(_)
        | FeatureDef::PatternAtPoints(_) => return true,
        FeatureDef::RectangularPattern(d) => &d.objects,
        FeatureDef::CircularPattern(d) => &d.objects,
        FeatureDef::PathPattern(d) => &d.objects,
        FeatureDef::Mirror(d) => &d.objects,
        _ => return false,
    };
    matches!(objects, PatternObjects::Components { .. })
}

/// A BUILD part's feature, or the bodies of a design linked with its
/// components: left alone with what it needs.
fn is_left_alone<P>(def: &FeatureDef<P>) -> bool {
    match def {
        FeatureDef::DerivedPart(_) | FeatureDef::BoundLength(_) | FeatureDef::EdgeFrame(_) => true,
        FeatureDef::Base(base) => base.linked_tree,
        _ => false,
    }
}

fn is_sketch<P>(def: &FeatureDef<P>) -> bool {
    matches!(def, FeatureDef::Sketch(_) | FeatureDef::SpatialSketch(_))
}

/// A body of the component's timeline, or of a placement Flatten takes:
/// its faces' names in order and its attributes.
pub(crate) struct Source {
    body: BodyUid,
    faces: Vec<Vec<String>>,
    attributes: BodyAttributes,
}

/// A body of the new base feature.
pub(crate) struct NewBody<S> {
    /// The occurrences below the component that place its sources (empty:
    /// the component's own bodies).
    key: Vec<OccurrenceUid>,
    sources: Vec<Source>,
    name: String,
    color: Option<[f64; 3]>,
    /// The shapes of the sources, in the component's coordinates; one
    /// compound of them when there are several.
    shapes: Vec<S>,
}

/// Everything Discard History does, worked out before anything changes.
pub(crate) struct Prepared<S> {
    plan: DiscardHistoryPlan,
    removed: BTreeSet<FeatureUid>,
    /// Create Components from Bodies that made the component: it takes its
    /// bodies out of the design instead (as Replace with a Link does).
    maker: Option<(FeatureUid, Vec<BodyUid>)>,
    /// Bodies moved in from outside by removed body transfers: they leave
    /// the design where they came from.
    taken: Vec<(FeatureUid, ComponentUid, Vec<BodyUid>)>,
    bodies: Vec<NewBody<S>>,
    /// Flatten: the placements that stay, directly in the component.
    kept_placements: Vec<KeptPlacement>,
    gone_occurrences: BTreeSet<OccurrenceUid>,
    gone_components: BTreeSet<ComponentUid>,
}

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait DiscardHistoryCommands<K: Kernel> {
    /// What Discard History of `component` (the root: the design) would
    /// remove, keep and leave alone (see the module documentation).
    /// Nothing changes. Refused, with why in words, where it cannot run.
    fn discard_history_plan(
        &self,
        component: ComponentUid,
        options: DiscardHistoryOptions,
    ) -> Result<DiscardHistoryPlan, ModelError>;

    /// Discard History (mitcad#3720): the component's bodies as its
    /// timeline leaves them become bodies of a base feature and the
    /// features that made them are removed; with Flatten, the bodies of the
    /// occurrences inside it too. One undo step, `Discard History of
    /// <name>`. Answers the plan it carried out.
    fn discard_history(
        &mut self,
        component: ComponentUid,
        options: DiscardHistoryOptions,
    ) -> Result<DiscardHistoryPlan, ModelError>;
}

impl<K: Kernel> DiscardHistoryCommands<K> for Document<K> {
    fn discard_history_plan(
        &self,
        component: ComponentUid,
        options: DiscardHistoryOptions,
    ) -> Result<DiscardHistoryPlan, ModelError> {
        Ok(self.prepare_discard(component, options, false)?.plan)
    }

    fn discard_history(
        &mut self,
        component: ComponentUid,
        options: DiscardHistoryOptions,
    ) -> Result<DiscardHistoryPlan, ModelError> {
        let Prepared {
            plan,
            removed,
            maker,
            taken,
            bodies,
            kept_placements,
            gone_occurrences,
            gone_components,
        } = self.prepare_discard(component, options, true)?;
        // The shapes as base feature bodies: a compound of several.
        let mut imports = Vec::with_capacity(bodies.len());
        for body in &bodies {
            let shape = match body.shapes.as_slice() {
                [one] => one.clone(),
                many => self
                    .kernel()
                    .compound(many)
                    .map_err(|e| invalid(format!("bodies could not be put together: {e}")))?,
            };
            imports.push(ImportBody {
                name: Some(body.name.clone()),
                color: body.color,
                shape,
                face_colors: Vec::new(),
            });
        }
        let mut base_bodies = if imports.is_empty() {
            Vec::new()
        } else {
            self.base_bodies(&imports)?
        };
        // The wing that a structure stands in the place of stays only a
        // reference (mitcad#7196): the sources of a body are alike.
        self.keep_references(
            &mut base_bodies,
            bodies
                .iter()
                .filter_map(|body| Some(body.sources.first()?.body)),
        );
        // The base feature adopts the shapes rather than reading its data
        // back (mitcad#244).
        let written: Vec<_> = base_bodies
            .iter()
            .zip(&imports)
            .map(|(base, import)| (base.brep.clone(), import.shape.clone()))
            .collect();
        let a = self.state.assembly.clone();
        let made_by = a.component(component).and_then(|c| c.created_by);
        let label = format!("Discard History of {}", plan.name);
        let kept: BTreeSet<OccurrenceUid> = kept_placements
            .iter()
            .filter_map(|one| one.below.last().copied())
            .collect();
        let kept_joints = self.state.kept_joints(&kept_placements);
        // Flatten: images on the bodies it takes in keep where they lie,
        // and what is about an occurrence that goes is about the component
        // from now on (mitcad#6508).
        // Without it the occurrences placed in the component all stay, and
        // only what named its sketches, datums and bodies is about something
        // else (mitcad#6512).
        let mut taken_in = if options.flatten {
            let shows = |body: BodyUid, below: &[OccurrenceUid]| {
                below.is_empty()
                    || below.iter().any(|o| kept.contains(o))
                    || bodies
                        .iter()
                        .any(|b| b.key == below && b.sources.iter().any(|s| s.body == body))
            };
            Some(self.taken_in(component, &kept, &shows)?)
        } else {
            let all = a.children(component).map(|o| o.uid).collect();
            self.taken_in(component, &all, &|_, _| true).ok()
        };
        let overlap_bases = self.overlap_bases();
        let turning = taken_in
            .as_ref()
            .map_or_else(Vec::new, |taken| self.turning_taken(taken));
        let standing = self.standing();
        let images = if options.flatten {
            let flattened: Vec<BodyUid> = bodies
                .iter()
                .filter(|b| !b.key.is_empty())
                .flat_map(|b| b.sources.iter().map(|s| s.body))
                .collect();
            self.images_on(&BTreeSet::new(), &flattened)
        } else {
            Vec::new()
        };
        self.with_written_from(written, |doc| {
            doc.apply(|state| {
                // The feature that made it as Replace with a Link treats it.
                if let Some((maker, moved)) = &maker
                    && let Some(position) = state.position(*maker)
                {
                    let entry = (*state.features[position]).clone();
                    let def = FeatureDef::RemoveBody(RemoveBodyDef::new(moved.clone()));
                    state.features[position] = Arc::new(FeatureEntry { def, ..entry });
                }
                for (before, from, moved) in &taken {
                    let position = state.require(*before)?;
                    let def = FeatureDef::RemoveBody(RemoveBodyDef::new(moved.clone()));
                    let entry = FeatureEntry {
                        uid: state.new_uid(),
                        name: state.default_name(RemoveBodyDef::<ParamId>::BASE_NAME),
                        suppressed: false,
                        component: *from,
                        def,
                    };
                    state.features.insert(position, Arc::new(entry));
                    if position < state.marker {
                        state.marker += 1;
                    }
                }
                // The new base feature where the first feature that made
                // its bodies was (a removed one, or the feature that made
                // the component), before the marker: what refers to the
                // bodies comes after it. It refers to nothing itself.
                let uid = if base_bodies.is_empty() {
                    None
                } else {
                    let uid = state.new_uid();
                    let position = state
                        .features
                        .iter()
                        .position(|f| removed.contains(&f.uid) || Some(f.uid) == made_by)
                        .unwrap_or(state.marker)
                        .min(state.marker);
                    let entry = FeatureEntry {
                        uid,
                        name: state.default_name(BaseDef::<ParamId>::BASE_NAME),
                        suppressed: false,
                        component,
                        def: FeatureDef::Base(BaseDef::new(base_bodies.clone())),
                    };
                    state.features.insert(position, Arc::new(entry));
                    state.marker += 1;
                    Some(uid)
                };
                if let Some(c) = state.assembly.component_mut(component)
                    && c.created_by
                        .is_some_and(|m| removed.contains(&m) || maker.is_some())
                {
                    c.created_by = None;
                }
                // Flatten: what stays placed directly in it, the other
                // occurrences and the components only they placed gone.
                let stand_ins = state.place_kept(component, &kept_placements);
                state
                    .assembly
                    .occurrences
                    .retain(|o| !gone_occurrences.contains(&o.uid));
                for c in &gone_components {
                    state.assembly.remove(*c);
                }
                state.follow_kept_joints(&kept_joints, &stand_ins);
                // The parameters stay, as user parameters (drawings' texts
                // may use them); driven references as removing does, those
                // of the bindings the new bodies take kept (mitcad#6713).
                for f in &removed {
                    for id in state.parameters.owned_by(*f) {
                        if !state.parameters.is_reference(id) {
                            state.parameters.set_owner(id, None);
                        }
                    }
                }
                let sources = bodies.iter().flat_map(|b| &b.sources);
                state.keep_carried_binding_params(&removed, sources.map(|s| &s.attributes));
                state.keep_thread_sizes(&removed);
                state.remove_features(&removed);
                // The new bodies' names, attributes and renames.
                let mut renames: BTreeMap<Vec<OccurrenceUid>, Renames> = BTreeMap::new();
                if let Some(uid) = uid {
                    let mut taken_names: BTreeSet<String> =
                        state.body_names.values().cloned().collect();
                    let mut first = 0u32;
                    let mut ranges = Vec::with_capacity(bodies.len());
                    for (index, body) in (0u32..).zip(&bodies) {
                        let new = BodyUid::new(uid, index);
                        let names = renames.entry(body.key.clone()).or_default();
                        let own = body.key.is_empty();
                        for source in &body.sources {
                            names
                                .bodies
                                .entry(source.body.to_string())
                                .or_insert_with(|| new.to_string());
                            first = names.add_faces(uid, first, &source.faces, &|f| {
                                !own || removed.contains(&f)
                            })?;
                        }
                        ranges.push(new);
                        let name = unique_name(&body.name, &mut taken_names);
                        state.body_names.insert(new, name);
                    }
                    let mut carried: BTreeSet<BodyUid> = BTreeSet::new();
                    for (body, new) in bodies.iter().zip(ranges) {
                        let names = &renames[&body.key];
                        let attributes = new_attributes(body, names);
                        if !attributes.is_default() {
                            state.body_attributes.insert(new, attributes);
                        }
                        carry_properties(&mut state.properties, body, new);
                        carried.extend(body.sources.iter().map(|s| s.body));
                    }
                    // The removed features' bodies are gone: so are their
                    // properties (a body placed several times was carried
                    // to each of its new bodies first; Undo brings them
                    // back with the rest of the state).
                    for old in carried {
                        if removed.contains(&old.feature) {
                            state.properties.owners.remove(&PropertyOwner::Body(old));
                        }
                    }
                }
                let sources = bodies
                    .iter()
                    .flat_map(|body| body.sources.iter().map(|s| s.body))
                    .collect();
                state.settle_overlap_places(&overlap_bases, &sources);
                if let Some(taken_in) = &mut taken_in {
                    taken_in.stand_ins = stand_ins.clone();
                    let new = uid.into_iter().flat_map(|uid| {
                        (0u32..).zip(&bodies).map(move |(index, body)| TakenBody {
                            below: body.key.clone(),
                            sources: body.sources.iter().map(|s| s.body).collect(),
                            body: BodyUid::new(uid, index),
                        })
                    });
                    state.take_in(taken_in, &new.collect::<Vec<_>>());
                }
                let pointing = Pointing {
                    a: &a,
                    component,
                    flatten: options.flatten,
                    stand_ins: &stand_ins,
                    renames: &renames,
                };
                pointing.repoint(state, uid, &standing)?;
                Ok((label, ()))
            })
        })?;
        self.hold_images(&images);
        self.hold_turns(&turning);
        Ok(plan)
    }
}

/// This crate's own part of the methods above.
pub(crate) trait DiscardHistoryOps<K: Kernel> {
    /// The work of Discard History, nothing changed: with `shapes` the new
    /// bodies' shapes and faces too.
    fn prepare_discard(
        &self,
        component: ComponentUid,
        options: DiscardHistoryOptions,
        shapes: bool,
    ) -> Result<Prepared<K::Shape>, ModelError>;
}

impl<K: Kernel> DiscardHistoryOps<K> for Document<K> {
    fn prepare_discard(
        &self,
        component: ComponentUid,
        options: DiscardHistoryOptions,
        shapes: bool,
    ) -> Result<Prepared<K::Shape>, ModelError> {
        let state = &self.state;
        let a = &state.assembly;
        let root = component == ComponentUid::ROOT;
        if !a.exists(component) {
            return Err(invalid("the component is not in the design any more"));
        }
        if let Some(c) = a.component(component) {
            if c.link.is_some() || a.linked_in(component).is_some() {
                return Err(invalid(
                    "a linked component is left alone: its bodies come from its file, which \
                     keeps their history; change them in that design",
                ));
            }
            if c.library.is_some() {
                return Err(invalid(
                    "a library component is left alone: its bodies come from its library, which \
                     keeps their history",
                ));
            }
        }
        state.editable(component)?;
        let what = if root { "the design" } else { "the component" };
        let name = if root {
            Some(a.root_name.trim())
                .filter(|n| !n.is_empty())
                .unwrap_or("the design")
                .to_owned()
        } else {
            a.name(component)
        };
        let marker = state.marker;
        let position: BTreeMap<FeatureUid, usize> = state
            .features
            .iter()
            .enumerate()
            .map(|(i, f)| (f.uid, i))
            .collect();
        // The features that set each body, in timeline order.
        let mut setters: BTreeMap<BodyUid, Vec<FeatureUid>> = BTreeMap::new();
        for result in &self.result.results {
            if !result.status.is_ok() {
                continue;
            }
            let Some(output) = result.output.as_ref() else {
                continue;
            };
            for head in output.changes.heads() {
                if let ChangeHead::Set(body, _) = head {
                    setters.entry(*body).or_default().push(result.uid);
                }
            }
        }
        let own: Vec<&FeatureEntry> = state
            .features
            .iter()
            .filter(|f| f.component == component)
            .map(|f| &**f)
            .collect();
        let own_set: BTreeSet<FeatureUid> = own.iter().map(|f| f.uid).collect();
        let now: Vec<BodyUid> = self.component_bodies(component);

        // What stays: assembly features (not with Flatten), and BUILD parts
        // and sheet metal bodies with everything they need (`whole`).
        let mut kept: BTreeSet<FeatureUid> = BTreeSet::new();
        let mut whole: BTreeSet<FeatureUid> = BTreeSet::new();
        let mut plan = DiscardHistoryPlan {
            name: name.clone(),
            ..DiscardHistoryPlan::default()
        };
        for f in &own {
            if is_left_alone(&f.def) {
                whole.insert(f.uid);
                if !matches!(f.def, FeatureDef::Base(_)) {
                    plan.build_parts += 1;
                }
            } else if !options.flatten && is_assembly_item(&f.def) {
                kept.insert(f.uid);
            }
        }
        for b in &now {
            if self.is_sheet_metal_body(*b) {
                plan.sheet_bodies += 1;
                whole.extend(
                    setters
                        .get(b)
                        .into_iter()
                        .flatten()
                        .filter(|f| own_set.contains(f)),
                );
            }
        }
        let mut alone: BTreeSet<BodyUid>;
        loop {
            let before = whole.len();
            let mut more = Vec::new();
            for f in &own {
                let sees_all = whole.contains(&f.uid);
                if !sees_all && !kept.contains(&f.uid) {
                    continue;
                }
                for r in f.def.info().references().features {
                    if !own_set.contains(&r) || whole.contains(&r) {
                        continue;
                    }
                    // A kept assembly feature takes the sketches and the
                    // construction geometry it stands on.
                    let used = sees_all
                        || state
                            .entry(r)
                            .is_some_and(|e| crate::policy::is_datum(&e.def) || is_sketch(&e.def));
                    if used {
                        more.push(r);
                    }
                }
            }
            whole.extend(more);
            // Every body such a feature sets keeps all its setters.
            alone = setters
                .iter()
                .filter(|(_, s)| s.iter().any(|f| whole.contains(f)))
                .map(|(b, _)| *b)
                .collect();
            for b in &alone {
                whole.extend(
                    setters[b]
                        .iter()
                        .filter(|f| own_set.contains(f))
                        .copied()
                        .collect::<Vec<_>>(),
                );
            }
            if whole.len() == before {
                break;
            }
        }
        kept.extend(&whole);

        // Base features whose bodies no later feature changed stay as they
        // are: a large mesh is not copied.
        let last = self.body_last_features();
        let unchanged = |entry: &FeatureEntry| -> Option<Vec<BodyUid>> {
            let FeatureDef::Base(base) = &entry.def else {
                return None;
            };
            let at = *position.get(&entry.uid)?;
            if entry.suppressed
                || at >= marker
                || base.linked_tree
                || !matches!(base.operation, Operation::NewBody | Operation::NewComponent)
                || !base.replaces.is_empty()
                || !base.participants.is_empty()
                || base.bodies.is_empty()
            {
                return None;
            }
            let uids: Vec<BodyUid> = (0..base.bodies.len())
                .map(|i| base.body_uid(entry.uid, u32::try_from(i).unwrap_or(u32::MAX)))
                .collect();
            uids.iter()
                .all(|b| {
                    last.get(b) == Some(&entry.uid)
                        && self.body_component(*b) == Some(component)
                        && !alone.contains(b)
                })
                .then_some(uids)
        };
        let mut as_is: BTreeSet<BodyUid> = BTreeSet::new();
        for f in &own {
            if kept.contains(&f.uid) {
                continue;
            }
            if let Some(uids) = unchanged(f) {
                kept.insert(f.uid);
                as_is.extend(uids);
            }
        }
        let mut removed: BTreeSet<FeatureUid> = own_set.difference(&kept).copied().collect();

        // The feature of another component that made it.
        let mut maker = None;
        if let Some(m) = a.component(component).and_then(|c| c.created_by)
            && let Some(entry) = state.entry(m)
            && !alone.iter().any(|b| setters[b].contains(&m))
        {
            match &entry.def {
                FeatureDef::Combine(_) => {
                    return Err(invalid(
                        "the component was made by combining bodies outside it, which needs \
                         its history: Discard History cannot run on it",
                    ));
                }
                FeatureDef::ComponentFromBodies(from) => {
                    maker = Some((m, from.bodies.clone()));
                }
                _ => {
                    if let Some(uids) = unchanged(entry) {
                        as_is.extend(uids);
                    } else {
                        removed.insert(m);
                    }
                }
            }
        }

        // Flatten: the occurrences inside it.
        let mut kept_placements = Vec::new();
        let mut gone_occurrences = BTreeSet::new();
        let mut gone_components = BTreeSet::new();
        let mut flattened: Vec<(Vec<OccurrenceUid>, crate::document::InstanceView)> = Vec::new();
        let mut path = Vec::new();
        let inside = subtree(a, component);
        if options.flatten {
            path = crate::links::first_path(a, component, None).map_err(|_| {
                invalid(
                    "the component is not placed in the design, so the components in it have \
                     no placement to flatten",
                )
            })?;
            let stays = |c: ComponentUid| -> bool {
                let Some(def) = a.component(c) else {
                    return false;
                };
                def.link.is_some()
                    || def.library.is_some()
                    || a.linked_in(c).is_some()
                    || state
                        .features
                        .iter()
                        .any(|f| f.component == c && is_left_alone(&f.def))
                    || self
                        .component_bodies(c)
                        .into_iter()
                        .any(|b| self.is_sheet_metal_body(b))
            };
            let placed = a.at_placements(&self.result.placements);
            // The first occurrence on each path down that stays.
            let mut staying: Vec<Vec<OccurrenceUid>> = Vec::new();
            let mut open: Vec<(ComponentUid, Vec<OccurrenceUid>)> = vec![(component, Vec::new())];
            while let Some((parent, above)) = open.pop() {
                if above.len() >= 64 {
                    continue;
                }
                for o in placed.children(parent) {
                    let mut here = above.clone();
                    here.push(o.uid);
                    if stays(o.component) {
                        staying.push(here);
                    } else {
                        open.push((o.component, here));
                    }
                }
            }
            let into = inverse(&self.path_transform(&path));
            let mut direct = BTreeSet::new();
            let mut stay_at = Vec::with_capacity(staying.len());
            for suffix in &staying {
                let transform = if let [uid] = suffix.as_slice() {
                    direct.insert(*uid);
                    self.placement(*uid).unwrap_or(Transform::IDENTITY)
                } else {
                    let mut full = path.clone();
                    full.extend_from_slice(suffix);
                    into.after(&self.path_transform(&full))
                };
                stay_at.push((suffix.clone(), transform));
            }
            for o in a.children(component) {
                if !direct.contains(&o.uid) {
                    gone_occurrences.insert(o.uid);
                }
            }
            // With the components only the occurrences that go placed.
            (kept_placements, gone_components) =
                state.kept_placements(component, &inside, &gone_occurrences, stay_at);
            plan.kept_components = kept_placements.len();
            plan.components = gone_components.len();
            let itself: BTreeSet<OccurrenceUid> = kept_placements
                .iter()
                .filter(|one| one.itself)
                .filter_map(|one| one.below.last().copied())
                .collect();
            plan.occurrences = a
                .occurrences
                .iter()
                .filter(|o| {
                    !itself.contains(&o.uid)
                        && (gone_occurrences.contains(&o.uid)
                            || gone_components.contains(&o.parent))
                })
                .count();
            removed.extend(
                state
                    .features
                    .iter()
                    .filter(|f| gone_components.contains(&f.component))
                    .map(|f| f.uid),
            );
            for instance in self.instances() {
                if instance.path.len() <= path.len() || !instance.path.starts_with(&path) {
                    continue;
                }
                let suffix = instance.path[path.len()..].to_vec();
                if staying.iter().any(|s| suffix.starts_with(s)) {
                    continue;
                }
                // Visible occurrences only.
                if !suffix
                    .iter()
                    .all(|o| a.occurrence(*o).is_some_and(|o| o.visible))
                {
                    continue;
                }
                flattened.push((suffix, instance));
            }
        }

        // Bodies other components hold that removed features made would be
        // lost; features of other components that change its bodies would
        // apply twice.
        for (body, owner) in &self.result.owners {
            if *owner == component
                || *owner == crate::assembly_cut::MACHINED_HOLDER
                || gone_components.contains(owner)
            {
                continue;
            }
            if setters
                .get(body)
                .is_some_and(|s| s.iter().any(|f| removed.contains(f)))
            {
                return Err(invalid(format!(
                    "features of {what} made bodies that other components hold now (by \
                     Create Components from Bodies, a new-component operation or a body \
                     transfer): their history cannot be discarded{}",
                    if options.flatten {
                        ""
                    } else {
                        "; Flatten takes in the components placed in it"
                    }
                )));
            }
        }
        // What made the bodies before the feature that made the component
        // (a new-component operation, Create Components from Bodies) is cut
        // off with it.
        let made_at = a
            .component(component)
            .and_then(|c| c.created_by)
            .filter(|m| removed.contains(m) || maker.is_some())
            .and_then(|m| position.get(&m).copied());
        for b in &now {
            if alone.contains(b) || as_is.contains(b) {
                continue;
            }
            let outer = setters.get(b).into_iter().flatten().any(|f| {
                !own_set.contains(f)
                    && !removed.contains(f)
                    && made_at.is_none_or(|at| position.get(f).is_none_or(|p| *p > at))
            });
            if outer {
                return Err(invalid(format!(
                    "features of other components change bodies of {what}: its history \
                     cannot be discarded while they do"
                )));
            }
        }
        // Body transfers it loses that moved bodies in from outside.
        let mut taken = Vec::new();
        for f in &own {
            if let FeatureDef::BodyTransfer(moved) = &f.def
                && removed.contains(&f.uid)
            {
                let from =
                    crate::joints::path_component(a, ComponentUid::ROOT, &moved.link.source.0)
                        .map_err(invalid)?;
                if from != component && !gone_components.contains(&from) {
                    taken.push((f.uid, from, moved.bodies.clone()));
                }
            }
        }

        // The bodies of the new base feature: its own, then the flattened.
        let names = super::display_names(&self.state, &self.result);
        let kind_of = |shape: &K::Shape| {
            self.kernel()
                .body_kind(shape)
                .map_err(|e| invalid(format!("a body could not be read: {e}")))
        };
        let faces_of = |shape: &K::Shape| -> Result<Vec<Vec<String>>, ModelError> {
            Ok(self
                .kernel()
                .faces(shape)
                .map_err(|e| invalid(format!("a body's faces could not be read: {e}")))?
                .into_iter()
                .map(|f| f.names)
                .collect())
        };
        // The faces appearances linked to features paint (mitcad#5800) as
        // the body's own face appearances: the features go, the faces
        // keep their look (renamed to the new faces with the rest). Only
        // when it runs: the plan does not read them.
        let linked_looks = |attributes: BodyAttributes, body: BodyUid| {
            if shapes {
                self.with_linked_face_appearances(body, attributes)
            } else {
                attributes
            }
        };
        let mut bodies: Vec<NewBody<K::Shape>> = Vec::new();
        for b in &now {
            if alone.contains(b) || as_is.contains(b) {
                continue;
            }
            let Some(shape) = self.body_shape(*b) else {
                continue;
            };
            let kind = kind_of(shape)?;
            if kind == BodyKind::Empty {
                continue;
            }
            let color = state.entry(b.feature).and_then(|e| match &e.def {
                FeatureDef::Base(base) => base.body_numbered(b.index).and_then(|x| x.color),
                _ => None,
            });
            bodies.push(NewBody {
                key: Vec::new(),
                sources: vec![Source {
                    body: *b,
                    faces: if shapes { faces_of(shape)? } else { Vec::new() },
                    attributes: linked_looks(self.body_attributes_made_own(*b), *b),
                }],
                name: names.get(b).cloned().unwrap_or_else(|| b.to_string()),
                color,
                shapes: if shapes {
                    vec![shape.clone()]
                } else {
                    Vec::new()
                },
            });
        }
        let into = inverse(&self.path_transform(&path));
        let mut groups: BTreeMap<(Vec<OccurrenceUid>, u8, bool), usize> = BTreeMap::new();
        for (suffix, instance) in &flattened {
            let Some(shape) = self.body_shape(instance.body) else {
                continue;
            };
            let kind = kind_of(shape)?;
            let kind_key = match kind {
                BodyKind::Empty => continue,
                BodyKind::Solid => 0u8,
                BodyKind::Sheet => 1,
                BodyKind::Mesh => 2,
            };
            let occurrence = a.occurrence_name(*suffix.last().expect("a placed occurrence"));
            let placed = if shapes {
                let to = into.after(&instance.transform);
                if to.is_identity() {
                    Some(shape.clone())
                } else {
                    Some(
                        self.kernel()
                            .move_shape(shape, &to, None)
                            .map_err(|e| invalid(format!("a body could not be placed: {e}")))?,
                    )
                }
            } else {
                None
            };
            let mut attributes =
                linked_looks(self.body_attributes_made_own(instance.body), instance.body);
            // The material its component gave it, written as its own.
            if attributes.material.is_none()
                && let (material, super::MaterialSource::Component(from)) =
                    self.body_material(instance.body, Some(&instance.path))
                && from != component
                && inside.contains(&from)
            {
                attributes.material = Some(material.id.clone());
            }
            let source = Source {
                body: instance.body,
                faces: match &placed {
                    Some(placed) => faces_of(placed)?,
                    None => Vec::new(),
                },
                attributes,
            };
            // A reference is no part of the body its structure is in
            // (mitcad#7196).
            let like = (
                suffix.clone(),
                kind_key,
                self.is_reference_body(instance.body),
            );
            let group = options
                .one_body_per_component
                .then(|| groups.get(&like).copied())
                .flatten();
            match group {
                Some(at) => {
                    let body = &mut bodies[at];
                    body.sources.push(source);
                    body.shapes.extend(placed);
                }
                None => {
                    let name = if options.one_body_per_component {
                        occurrence
                    } else {
                        format!("{occurrence} {}", instance.name)
                    };
                    groups.insert(like, bodies.len());
                    bodies.push(NewBody {
                        key: suffix.clone(),
                        sources: vec![source],
                        name,
                        color: None,
                        shapes: placed.into_iter().collect(),
                    });
                }
            }
        }

        // What it removes, in words.
        for uid in &removed {
            let Some(entry) = state.entry(*uid) else {
                continue;
            };
            if is_sketch(&entry.def) {
                plan.sketches += 1;
            } else if crate::policy::is_datum(&entry.def) {
                plan.construction += 1;
            } else if is_assembly_item(&entry.def) {
                plan.assembly_items += 1;
            } else {
                plan.features += 1;
            }
            if entry.suppressed {
                plan.suppressed += 1;
            }
            if position.get(uid).is_some_and(|at| *at >= marker) {
                plan.after_marker += 1;
            }
        }
        plan.new_bodies = bodies.len();
        plan.kept_bodies = as_is.len();
        if removed.is_empty() && maker.is_none() && bodies.is_empty() && gone_occurrences.is_empty()
        {
            return Err(invalid(format!(
                "{what} has no history to discard: no feature of it made its bodies"
            )));
        }
        Ok(Prepared {
            plan,
            removed,
            maker,
            taken,
            bodies,
            kept_placements,
            gone_occurrences,
            gone_components,
        })
    }
}

/// The attributes of a new body: its first source's, shown when one of its
/// sources was (mitcad#6520), with every source's face appearances renamed
/// to the new faces, and the faces of a source whose look differs from the
/// first's given that look.
fn new_attributes<S>(body: &NewBody<S>, renames: &Renames) -> BodyAttributes {
    let mut attributes = body.sources[0].attributes.clone();
    if !attributes.visible && body.sources.iter().any(|s| s.attributes.visible) {
        attributes.visible = true;
        attributes.visible_when = None;
    }
    attributes.face_appearances.clear();
    attributes.face_appearance_exprs.clear();
    attributes.face_materials.clear();
    attributes.print_bed_face = None;
    let rename = |face: &str| renames.text(face).unwrap_or_else(|| face.to_owned());
    for source in &body.sources {
        if source.attributes.appearance != attributes.appearance
            && let Some(look) = &source.attributes.appearance
        {
            for names in &source.faces {
                if let Some(first) = names.first() {
                    attributes
                        .face_appearances
                        .insert(rename(first), look.clone());
                }
            }
        }
        for (face, look) in &source.attributes.face_appearances {
            attributes
                .face_appearances
                .insert(rename(face), look.clone());
        }
        for (face, expr) in &source.attributes.face_appearance_exprs {
            attributes
                .face_appearance_exprs
                .insert(rename(face), expr.clone());
        }
        // The faces' filament materials (mitcad#5758).
        for (face, material) in &source.attributes.face_materials {
            attributes
                .face_materials
                .insert(rename(face), material.clone());
        }
    }
    attributes.print_bed_face = body.sources[0]
        .attributes
        .print_bed_face
        .as_deref()
        .map(rename);
    // The first source's print appearance (mitcad#6169).
    attributes.print_appearance = body.sources[0]
        .attributes
        .print_appearance
        .as_ref()
        .map(|print| print.renamed(|face| Some(rename(face))));
    attributes
}

/// The stored properties of a new body's sources (`PropertyOwner::Body`)
/// written as the new body's own (mitcad#3764): where several sources (one
/// compound body per component) hold the same set and key, the first
/// source's value, as its other attributes are the first source's.
fn carry_properties<S>(store: &mut PropertyStore, body: &NewBody<S>, new: BodyUid) {
    let owner = PropertyOwner::Body(new);
    for source in &body.sources {
        let sets = store.sets(PropertyOwner::Body(source.body)).to_vec();
        for group in sets {
            for property in group.properties {
                if store.get(owner, &group.name, &property.key).is_none() {
                    store.put(owner, &group.name, property);
                }
            }
        }
    }
}

/// Re-points what refers to the component's bodies and occurrences after
/// Discard History: a reference's occurrence path and its body, face, edge
/// and vertex names are read together where they are held together (a
/// JSON object or list with a path among its texts, or a link whose
/// `source` is one), so that a reference to a flattened placement follows
/// that placement's new body.
pub(crate) struct Pointing<'a> {
    /// The assembly before the change.
    a: &'a Assembly,
    component: ComponentUid,
    flatten: bool,
    /// Flatten: the occurrences that stand for the placements that stay,
    /// directly in it.
    stand_ins: &'a StandIns,
    /// The renames of its own bodies (`[]`) and of each flattened
    /// placement, by the occurrences below it.
    renames: &'a BTreeMap<Vec<OccurrenceUid>, Renames>,
}

impl Pointing<'_> {
    fn own(&self) -> Option<&Renames> {
        self.renames.get(&Vec::new())
    }

    /// Where a path reaches the component: the length of its part down to
    /// it (through its occurrence, or none for a path from the component
    /// itself).
    fn locate(&self, path: &[OccurrenceUid]) -> Option<usize> {
        if let Some(at) = path.iter().position(|o| {
            self.a
                .occurrence(*o)
                .is_some_and(|o| o.component == self.component)
        }) {
            return Some(at + 1);
        }
        let first = self.a.occurrence(*path.first()?)?;
        (first.parent == self.component).then_some(0)
    }

    /// The path a reference through the component takes now, and the
    /// renames of the bodies it sees there: the component's own, a
    /// flattened placement's, or none (a component that stays placed).
    /// None: not a path through the component.
    fn place(&self, path: &[OccurrenceUid]) -> Option<(Vec<OccurrenceUid>, Option<&Renames>)> {
        if path.is_empty() {
            return (self.component == ComponentUid::ROOT).then(|| (Vec::new(), self.own()));
        }
        let at = self.locate(path)?;
        let (above, below) = path.split_at(at);
        if below.is_empty() {
            return Some((path.to_vec(), self.own()));
        }
        // Without Flatten the components placed in it stay as they are.
        if !self.flatten {
            return Some((path.to_vec(), None));
        }
        // One that names an occurrence where it stands now is right already
        // (`taken_in.rs` writes such paths).
        let was_there = |o: &OccurrenceUid| {
            self.a
                .occurrence(*o)
                .is_some_and(|o| o.parent == self.component)
        };
        if !was_there(&below[0]) {
            return Some((path.to_vec(), None));
        }
        let kept = (1..=below.len())
            .find_map(|end| Some((*self.stand_ins.get(&below[..end])?, &below[end..])));
        if let Some((stand_in, inside)) = kept {
            let mut new = above.to_vec();
            new.push(stand_in);
            new.extend_from_slice(inside);
            return Some((new, None));
        }
        Some((above.to_vec(), self.renames.get(below)))
    }

    /// For an item of a JSON object or list: whether it is a path (its new
    /// text when it changes) or a link with a `source` path, with the
    /// renames its siblings take. None: neither.
    fn path_of(&self, item: &Value) -> Option<(Option<String>, Option<&Renames>)> {
        match item {
            Value::String(text) if !text.starts_with(PARAM) => {
                let path = occurrence_path(text)?;
                Some(match self.place(&path) {
                    Some((new, renames)) => {
                        let new = OccurrencePath(new).to_string();
                        ((new != *text).then_some(new), renames)
                    }
                    // Outside: a face taken from the component.
                    None => (None, self.own()),
                })
            }
            Value::Object(fields) => {
                let Some(Value::String(source)) = fields.get("source") else {
                    return None;
                };
                let path = if source.trim().is_empty() {
                    Vec::new()
                } else {
                    occurrence_path(source)?
                };
                Some((None, self.place(&path).and_then(|(_, renames)| renames)))
            }
            _ => None,
        }
    }

    /// Renames the references in a JSON value; `renames` those its
    /// container's path gives (the component's own where none says). True
    /// when anything changed.
    fn value(&self, value: &mut Value, renames: Option<&Renames>) -> bool {
        self.walk(value, renames, Place::default())
    }

    /// [`Self::value`] of what stands at `at` in it.
    fn walk<'s>(&'s self, value: &mut Value, renames: Option<&'s Renames>, at: Place) -> bool {
        match value {
            Value::String(text) => {
                if text.starts_with(PARAM) {
                    return false;
                }
                match renames.and_then(|r| r.text(text)) {
                    Some(new) if new != *text => {
                        *text = new;
                        true
                    }
                    _ => false,
                }
            }
            Value::Array(items) => {
                let mut context = renames;
                let mut found = false;
                let mut changed = false;
                let mut paths = vec![false; items.len()];
                for (i, item) in items.iter_mut().enumerate() {
                    let Some((new, seen)) = self.path_of(item) else {
                        continue;
                    };
                    paths[i] = matches!(item, Value::String(_));
                    if !found {
                        context = seen;
                        found = true;
                    }
                    if let Some(new) = new {
                        *item = Value::String(new);
                        changed = true;
                    }
                }
                for (i, item) in items.iter_mut().enumerate() {
                    if !paths[i] {
                        changed |= self.walk(item, context, at);
                    }
                }
                changed
            }
            Value::Object(fields) => {
                let at = at.within(fields);
                let mut context = renames;
                let mut found = false;
                let mut changed = false;
                let mut paths = BTreeSet::new();
                for (key, item) in fields.iter_mut() {
                    if at.field(key, item).is_none() {
                        continue;
                    }
                    let Some((new, seen)) = self.path_of(item) else {
                        continue;
                    };
                    if matches!(item, Value::String(_)) {
                        paths.insert(key.clone());
                    }
                    if !found {
                        context = seen;
                        found = true;
                    }
                    if let Some(new) = new {
                        *item = Value::String(new);
                        changed = true;
                    }
                }
                for (key, item) in fields.iter_mut() {
                    if let Some(at) = at.field(key, item)
                        && !paths.contains(key)
                    {
                        changed |= self.walk(item, context, at);
                    }
                }
                changed
            }
            _ => false,
        }
    }

    /// Every feature but the new base feature `made` (and base features
    /// that refer to nothing), the annotations and the stores beside the
    /// timeline.
    fn repoint(
        &self,
        state: &mut DocState,
        made: Option<FeatureUid>,
        standing: &Standing,
    ) -> Result<(), ModelError> {
        let own = self.own();
        let body = |b: BodyUid, link: &OccurrenceLink| -> Option<BodyUid> {
            let (_, renames) = self.place(&link.source.0)?;
            renames?.bodies.get(&b.to_string())?.parse().ok()
        };
        let cut = |path: &[OccurrenceUid]| -> Option<Vec<OccurrenceUid>> {
            let (new, _) = self.place(path)?;
            (new != path).then_some(new)
        };
        for position in 0..state.features.len() {
            let renamed = {
                let entry = &state.features[position];
                if Some(entry.uid) == made {
                    continue;
                }
                if let FeatureDef::Base(base) = &entry.def
                    && base.participants.is_empty()
                    && base.replaces.is_empty()
                {
                    continue;
                }
                let mapped = edit_def(&entry.def, &mut |value| self.value(value, own))?;
                let changed = mapped.is_some();
                let mut def = mapped.unwrap_or_else(|| entry.def.clone());
                if !relink(&mut def, &body, &cut) && !changed {
                    continue;
                }
                FeatureEntry {
                    def,
                    ..(**entry).clone()
                }
            };
            state.features[position] = Arc::new(renamed);
        }
        for annotation in &mut state.annotations {
            self.annotation(annotation)?;
        }
        let rename = |value: &mut Value| self.value(value, own);
        state.follow_renamed(&rename, &|_| true, standing);
        Ok(())
    }

    /// An annotation's picks (its two and its plane's).
    fn annotation(&self, annotation: &mut Annotation) -> Result<(), ModelError> {
        let picks = [
            Some(&mut annotation.a),
            annotation.b.as_mut(),
            annotation.plane.as_mut().and_then(|p| p.pick.as_mut()),
        ];
        for pick in picks.into_iter().flatten() {
            let mut value = serde_json::to_value(&*pick).map_err(|e| invalid(e.to_string()))?;
            if self.value(&mut value, self.own()) {
                *pick = serde_json::from_value(value)
                    .map_err(|e| invalid(format!("an annotation's pick: {e}")))?;
            }
        }
        Ok(())
    }
}
