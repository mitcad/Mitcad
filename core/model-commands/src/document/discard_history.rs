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
//!   as per-face appearances, so they look the same (mitcad#5800). A body
//!   that Flatten takes from a component inside gets that component's
//!   default material and the appearance chosen with it as its own, and
//!   keeps its import's colour (mitcad#7696). A body that already is a
//!   base feature's and that no later feature changed (an imported mesh)
//!   keeps its base feature as it is, so it is not copied.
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
//!   an edge frame, a frame plate) and sheet metal bodies (their flat
//!   patterns are built from their features): those keep the features they
//!   need, the sketches that members have their sections from among them
//!   (mitcad#7286).
//! - **Flatten**: the bodies of every visible occurrence inside the
//!   component, placed as they are now in the component's coordinates
//!   (rigid moves by location, `Kernel::move_shape`), become bodies of the
//!   component itself; the occurrences placed in it, the components only it
//!   holds and its joints, rigid groups and patterns of components go.
//!   Of a hidden occurrence it takes the bodies that a feature that stays
//!   names, hidden (mitcad#7773, `discard_history/outside.rs`).
//!   Linked and library components, BUILD parts and components with sheet
//!   metal bodies stay placed where they are, directly in the component:
//!   one occurrence for each placement of the sub-assembly they were in
//!   (mitcad#6654, `kept_placements.rs`), which keeps its own when it is
//!   placed outside the component too.
//!   With **one body per component**, each placed component's bodies are
//!   one compound body (of each kind: solids, surfaces, meshes).
//!
//! A cut across components that stays names afterwards what it named and
//! leaves alone what it left alone (mitcad#7767, `cut_scopes.rs`). Flatten is
//! refused where such a cut machines a placement that would be its
//! component's only one afterwards (mitcad#7774). A body
//! that a feature outside uses up (a Combine's tool) is kept for it as it was
//! before that feature (`outside.rs`). One that only reads a body reads the new
//! one: refused where the body was changed or moved after it (mitcad#7776,
//! `readers.rs`), and so where a joint or another assembly feature that the
//! component keeps is on a face that was changed after it (mitcad#7786), or
//! where a feature of a sheet metal body or a BUILD part that the component
//! keeps uses a body inside that was changed or moved after it (mitcad#7792).
//! What Flatten leaves placed is where it is now from the start: refused where
//! a feature that stays, wherever it is, used a body of it before it was moved
//! there (mitcad#7795, `places.rs`).
//!
//! A reference to a flattened body names the placement it sees it in by
//! its occurrence path: the path and the body's references are read
//! together, in the JSON form of what holds them ([`Pointing`]), so a
//! reference to one copy of a component placed three times follows that
//! copy's new body. A feature outside that changed such a body (a Mortise
//! and Tenon of the design) changes the new one again, which is therefore
//! taken as it was before it; what cannot follow so is refused
//! (mitcad#7759, `discard_history/outside.rs`). A face, an edge or a vertex
//! is read beside its body too: both halves of a split have a cut face of
//! the same name, and each has its own number on the new bodies
//! (mitcad#7689). On a body that a feature outside made from one of the
//! bodies (a derived copy, a combine's result) it follows to the name that
//! its face has there afterwards (mitcad#7702, `made_names.rs`), and so do
//! that body's own face settings: appearances, filament materials, the print
//! bed face and the relief of its appearances (mitcad#7708).
//!
//! A body that came in from outside (Create Components from Bodies, a body
//! transfer) had the same id there. Up to the Remove Body that now takes it
//! out where it came from, the timeline goes on naming the old body
//! ([`CameIn`], mitcad#7787). After it every face of the body is the new
//! one's, also those that a feature outside made and that stays. What a
//! feature names without a body is of the body it was found on, which may be
//! a sheet metal body that stays, also one that came in (mitcad#7869,
//! mitcad#7873, `discard_history/bodiless.rs`). A transfer
//! that did not run (suppressed, failed, after the timeline marker) brought
//! nothing in, so what it names stays where it is (mitcad#7791). With Flatten
//! this is so for the components that go too: what a component inside took in
//! leaves the design where it came from (mitcad#7796).

#[allow(unused_imports)]
use crate::ops::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde_json::{Map, Value};

use super::copy::Standing;
use super::kept_placements::{KeptPlacement, StandIns};
use super::made_names::MadeNames;
use super::save_component::{CameIn, Renames, edit_def, occurrence_path, relink, subtree};
use super::taken_in::TakenBody;
use super::{Annotation, BodyAttributes, DocState, Document, ModelError, invalid};
use crate::assembly::{Assembly, inverse};
use crate::def_json::{PARAM, Place, body_beside, path_field};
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
use mitcad_model::PrintDown;

/// Whose the faces are that features name without a body (mitcad#7873).
mod bodiless;
/// What the scopes of cuts that stay name afterwards (mitcad#7767).
mod cut_scopes;
/// Features outside that change the bodies Flatten takes (mitcad#7759), use
/// up bodies (mitcad#7767) or name those of hidden parts (mitcad#7773).
mod outside;
/// Where the features that stay found the parts that Flatten leaves placed
/// (mitcad#7795).
mod places;
/// Whether features outside (mitcad#7776), the component's own assembly
/// features (mitcad#7786) and those of its sheet metal bodies and BUILD parts
/// (mitcad#7792) read the same afterwards.
mod readers;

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
        | FeatureDef::RemoveComponent(_)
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
        // A frame plate too (mitcad#7286): its members' holes and level ends
        // are cut by it.
        FeatureDef::DerivedPart(_)
        | FeatureDef::BoundLength(_)
        | FeatureDef::EdgeFrame(_)
        | FeatureDef::FramePlate(_) => true,
        FeatureDef::Base(base) => base.linked_tree,
        _ => false,
    }
}

/// Whether every occurrence of a path is visible.
fn shown_in(a: &Assembly, path: &[OccurrenceUid]) -> bool {
    path.iter()
        .all(|o| a.occurrence(*o).is_some_and(|o| o.visible))
}

fn is_sketch<P>(def: &FeatureDef<P>) -> bool {
    matches!(def, FeatureDef::Sketch(_) | FeatureDef::SpatialSketch(_))
}

/// The sketches that the design's members have their sections from
/// (mitcad#5762). A member's derived part names only its source, and reads
/// that source's sketch at every change: without it the member fails.
fn section_sketches(state: &DocState) -> BTreeSet<FeatureUid> {
    state
        .features
        .iter()
        .filter_map(|f| {
            let FeatureDef::DerivedPart(part) = &f.def else {
                return None;
            };
            let source = state.library_sources.get(part.source)?;
            source.section.as_ref().map(|section| section.sketch)
        })
        .collect()
}

/// A body of the component's timeline, or of a placement Flatten takes:
/// its faces' names in order and its attributes.
pub(crate) struct Source {
    body: BodyUid,
    faces: Vec<Vec<String>>,
    attributes: BodyAttributes,
    /// The colour its import gave it, shown where it has no appearance.
    color: Option<[f64; 3]>,
    /// Where on the timeline the last feature is that gave it the shape it
    /// is taken with.
    set_at: Option<usize>,
    /// Its print bed face as a direction down in the component's
    /// coordinates, for when the new body has no name for it (mitcad#7680).
    bed_down: Option<PrintDown>,
}

impl Source {
    /// Whether each of its faces can be given a look of its own.
    fn faces_named(&self) -> bool {
        !self.faces.is_empty() && self.faces.iter().all(|names| !names.is_empty())
    }
}

/// A body of the new base feature.
pub(crate) struct NewBody<S> {
    /// The occurrences below the component that place its sources (empty:
    /// the component's own bodies).
    key: Vec<OccurrenceUid>,
    /// Where they place them in the component's coordinates.
    to: Transform,
    sources: Vec<Source>,
    name: String,
    /// The shapes of the sources, in the component's coordinates; one
    /// compound of them when there are several.
    shapes: Vec<S>,
}

impl<S> NewBody<S> {
    /// The import's colour of the body: the one its sources without an
    /// appearance share (None when theirs differ), else the first
    /// source's, which its appearance covers.
    fn color(&self) -> Option<[f64; 3]> {
        let mut bare = self
            .sources
            .iter()
            .filter(|s| s.attributes.appearance.is_none())
            .map(|s| s.color);
        match bare.next() {
            Some(color) => color.filter(|_| bare.all(|other| other == color)),
            None => self.sources.first().and_then(|s| s.color),
        }
    }
}

/// Everything Discard History does, worked out before anything changes.
pub(crate) struct Prepared<S> {
    plan: DiscardHistoryPlan,
    removed: BTreeSet<FeatureUid>,
    /// Create Components from Bodies outside that made the component, or
    /// one that goes with it (Flatten): each takes its bodies out of the
    /// design instead (as Replace with a Link does). One that did not run
    /// took none in and is removed.
    makers: Vec<(FeatureUid, Vec<BodyUid>)>,
    /// The New Components features that made them with others, and their
    /// areas: such a feature goes on without those (mitcad#7513).
    parted: Vec<(FeatureUid, u32)>,
    /// Bodies moved in from outside by removed body transfers, of the
    /// components that go too: they leave the design where they came from.
    taken: Vec<(FeatureUid, ComponentUid, Vec<BodyUid>)>,
    bodies: Vec<NewBody<S>>,
    /// Flatten: the placements that stay, directly in the component.
    kept_placements: Vec<KeptPlacement>,
    gone_occurrences: BTreeSet<OccurrenceUid>,
    gone_components: BTreeSet<ComponentUid>,
    /// What the scopes of the cuts that stay name afterwards
    /// (`cut_scopes.rs`).
    cut_scopes: Vec<cut_scopes::Planned>,
    /// What features name without a body on bodies that stay.
    found: bodiless::Found,
    /// The feature that made the component stays, as it made a sheet metal
    /// body of it: the new base feature comes after it.
    maker_stays: bool,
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
            makers,
            parted,
            taken,
            bodies,
            kept_placements,
            gone_occurrences,
            gone_components,
            cut_scopes,
            found,
            maker_stays,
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
                color: body.color(),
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
        let made_by: BTreeSet<FeatureUid> = a
            .component(component)
            .and_then(|c| c.created_by)
            .filter(|_| !maker_stays)
            .into_iter()
            .chain(makers.iter().map(|(maker, _)| *maker))
            .chain(parted.iter().map(|(maker, _)| *maker))
            .collect();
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
            // (Not one of a hidden part, whose own light bulb is off.)
            let shows = |body: BodyUid, below: &[OccurrenceUid]| {
                below.is_empty()
                    || below.iter().any(|o| kept.contains(o))
                    || (shown_in(&a, below)
                        && bodies
                            .iter()
                            .any(|b| b.key == below && b.sources.iter().any(|s| s.body == body)))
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
        // (Made more than once where the names of other bodies' faces follow
        // from what it makes, `made_names.rs`.)
        let mut edit = |state: &mut DocState,
                        made: &MadeNames|
         -> Result<(String, ()), ModelError> {
            for (maker, area) in &parted {
                state.take_area_out(*maker, *area);
            }
            let mut came_in = CameIn::default();
            // The features that made it and the components that go, as
            // Replace with a Link treats them.
            for (maker, moved) in &makers {
                let Some(position) = state.position(*maker) else {
                    continue;
                };
                let entry = (*state.features[position]).clone();
                let def = FeatureDef::RemoveBody(RemoveBodyDef::new(moved.clone()));
                state.features[position] = Arc::new(FeatureEntry { def, ..entry });
                came_in.add(*maker, moved.clone());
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
                came_in.add(entry.uid, moved.clone());
                state.features.insert(position, Arc::new(entry));
                if position < state.marker {
                    state.marker += 1;
                }
            }
            // The new base feature where the first feature that made
            // its bodies was (a removed one, or a feature that made the
            // component or one that goes), before the marker: what refers
            // to the bodies comes after it. It refers to nothing itself.
            let uid = if base_bodies.is_empty() {
                None
            } else {
                let uid = state.new_uid();
                let position = state
                    .features
                    .iter()
                    .position(|f| removed.contains(&f.uid) || made_by.contains(&f.uid))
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
                && c.created_by.is_some_and(|m| {
                    removed.contains(&m) || makers.iter().any(|(maker, _)| *maker == m)
                })
            {
                c.created_by = None;
                c.created_for = None;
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
            // Every face of the bodies, for what other bodies have of them, and
            // of its own ones, for what names one without its body.
            let mut every = Renames::default();
            let mut bodiless = found.names();
            if let Some(uid) = uid {
                let mut taken_names: BTreeSet<String> =
                    state.body_names.values().cloned().collect();
                let mut first = 0u32;
                let mut ranges = Vec::with_capacity(bodies.len());
                for (index, body) in (0u32..).zip(&bodies) {
                    let new = BodyUid::new(uid, index);
                    let names = renames.entry(body.key.clone()).or_default();
                    let own = body.key.is_empty();
                    let goes = |f: FeatureUid| !own || removed.contains(&f);
                    let mut by_source = Vec::with_capacity(body.sources.len());
                    for source in &body.sources {
                        names
                            .bodies
                            .entry(source.body.to_string())
                            .or_insert_with(|| new.to_string());
                        // By its own faces for its attributes: another body
                        // may have a face of the same name, as both halves
                        // of a split have the cut face (mitcad#7680). All of
                        // them, also those that a feature outside gave it
                        // before it came in (mitcad#7791).
                        let mut its = Renames::default();
                        its.add_faces(uid, first, &source.faces, &|_| true)?;
                        by_source.push(its);
                        first = names.add_faces(uid, first, &source.faces, &goes)?;
                    }
                    ranges.push((new, by_source));
                    let name = unique_name(&body.name, &mut taken_names);
                    state.body_names.insert(new, name);
                }
                // The faces of each body, for what names one beside it: that
                // is the component's body, so all of them are, also those that
                // a feature that stays made. A body joined with a sheet metal
                // body has the sheet's faces, and without the body such a name
                // may be the sheet's (mitcad#7837, `bodiless.rs`).
                let all = |_: FeatureUid| true;
                let mut next = 0u32;
                for body in &bodies {
                    let names = renames.entry(body.key.clone()).or_default();
                    for source in &body.sources {
                        every.add_faces(uid, next, &source.faces, &all)?;
                        if body.key.is_empty() {
                            bodiless.add_faces(uid, next, &source.faces)?;
                        }
                        next = names.add_own_faces(source.body, uid, next, &source.faces, &all)?;
                    }
                }
                let mut carried: BTreeSet<BodyUid> = BTreeSet::new();
                for (body, (new, by_source)) in bodies.iter().zip(ranges) {
                    let attributes = new_attributes(body, &by_source);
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
            let bodiless = |reader: FeatureUid, text: &str| bodiless.text(reader, text);
            let pointing = Pointing {
                a: &a,
                component,
                flatten: options.flatten,
                stand_ins: &stand_ins,
                renames: &renames,
                every: &every,
                bodiless: Some(&bodiless),
                made,
            };
            pointing.repoint(state, uid, &standing, &came_in)?;
            let path = |path: &[OccurrenceUid]| {
                let place = pointing.place(path);
                place.map_or_else(|| path.to_vec(), |(path, _)| path)
            };
            for planned in &cut_scopes {
                let scope = planned.settled(uid, &path, &state.features, &state.assembly);
                if let Some(at) = state.position(planned.cut)
                    && let Some(slot) = Arc::make_mut(&mut state.features[at]).def.cut_scope_mut()
                {
                    *slot = Some(scope);
                }
            }
            Ok((label.clone(), ()))
        };
        self.with_written_from(written, |doc| {
            let made = doc.made_names(&mut |state, made| edit(state, made).map(|_| ()))?;
            doc.apply(|state| edit(state, &made))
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
        // A member of any component may have its section from a sketch here.
        let sections = section_sketches(state);
        whole.extend(own_set.intersection(&sections).copied());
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
        // A sheet metal body that the feature which made the component brought
        // in or made (mitcad#7873): that feature stays with it, as one of the
        // component does.
        whole.extend(
            a.component(component)
                .and_then(|c| c.created_by)
                .filter(|m| {
                    now.iter().any(|b| {
                        setters.get(b).is_some_and(|s| s.contains(m))
                            && self.is_sheet_metal_body(*b)
                    })
                }),
        );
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

        // What did not run (suppressed, failed, after the marker) brought no
        // body in (mitcad#7791).
        let ran = |f: FeatureUid| self.status(f).is_some_and(|s| s.is_ok());
        let changed_outside = || {
            invalid(format!(
                "features of other components change bodies of {what}: its history \
                 cannot be discarded while they do"
            ))
        };
        // The feature of another component that made it.
        let mut makers = Vec::new();
        let mut parted = Vec::new();
        let maker = a.component(component).and_then(|c| c.created_by);
        let maker_stays = maker.is_some_and(|m| alone.iter().any(|b| setters[b].contains(&m)));
        if let Some(m) = maker
            && let Some(entry) = state.entry(m)
            && !maker_stays
        {
            match &entry.def {
                FeatureDef::Combine(_) => {
                    return Err(invalid(
                        "the component was made by combining bodies outside it, which needs \
                         its history: Discard History cannot run on it",
                    ));
                }
                FeatureDef::ComponentFromBodies(from) if ran(m) => {
                    makers.push((m, from.bodies.clone()));
                }
                FeatureDef::ComponentFromBodies(_) => {
                    removed.insert(m);
                }
                _ => {
                    if let Some(uids) = unchanged(entry) {
                        as_is.extend(uids);
                    } else if let Some(one) = a.made_with_others(component) {
                        parted.push(one);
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
        let mut flattened: Vec<outside::Placed> = Vec::new();
        // The bodies of the parts inside that stay placed, each with the
        // feature that used it up.
        let mut in_place: Vec<(outside::Placed, Option<FeatureUid>)> = Vec::new();
        let mut path = Vec::new();
        let inside = subtree(a, component);
        let placed = a.at_placements(&self.result.placements);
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
                    || state.features.iter().any(|f| {
                        f.component == c && (is_left_alone(&f.def) || sections.contains(&f.uid))
                    })
                    || self
                        .component_bodies(c)
                        .into_iter()
                        .any(|b| self.is_sheet_metal_body(b))
            };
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
            // The features outside that made those components (mitcad#7796),
            // as the one that made the component itself.
            for c in &gone_components {
                let Some(m) = a.component(*c).and_then(|c| c.created_by) else {
                    continue;
                };
                let Some(entry) = state.entry(m) else {
                    continue;
                };
                if removed.contains(&m) || own_set.contains(&m) {
                    continue;
                }
                let goes = |c: ComponentUid| c == component || gone_components.contains(&c);
                match &entry.def {
                    FeatureDef::Combine(_) => return Err(changed_outside()),
                    FeatureDef::ComponentFromBodies(from) if ran(m) => {
                        makers.push((m, from.bodies.clone()));
                    }
                    _ => match a.made_with_others(*c) {
                        // New Components goes on while another of its
                        // components stays.
                        Some(one) if !a.all_created_by(m).all(goes) => parted.push(one),
                        _ => {
                            parted.retain(|(maker, _)| *maker != m);
                            removed.insert(m);
                        }
                    },
                }
            }
            let mut hidden = Vec::new();
            for instance in self.instances() {
                if instance.path.len() <= path.len() || !instance.path.starts_with(&path) {
                    continue;
                }
                let suffix = instance.path[path.len()..].to_vec();
                if staying.iter().any(|s| suffix.starts_with(s)) {
                    in_place.push(((suffix, instance), None));
                    continue;
                }
                // Visible occurrences, and of the others what is needed.
                if shown_in(a, &suffix) {
                    flattened.push((suffix, instance));
                } else {
                    hidden.push((suffix, instance));
                }
            }
            let hidden = outside::hidden_in_use(self, component, hidden, &setters, &removed)?;
            flattened.extend(hidden);
            // The image of a mirrored component copies its bodies by the
            // component they are in, which no new body stands for.
            let copies_gone = state.features.iter().any(|f| {
                let FeatureDef::Derive(derive) = &f.def else {
                    return false;
                };
                let from = derive.from_component;
                !removed.contains(&f.uid) && from.is_some_and(|c| gone_components.contains(&c))
            });
            if copies_gone {
                return Err(invalid(format!(
                    "other components are mirror images of components in {what}: its history \
                     cannot be discarded with Flatten while they are"
                )));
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
        // off with it, and so is what made or changed a body outside before a
        // body transfer first brought it in (mitcad#7787).
        let made_of = |c: ComponentUid| {
            a.component(c).and_then(|c| c.created_by).filter(|m| {
                removed.contains(m)
                    || makers.iter().any(|(maker, _)| maker == m)
                    || parted.iter().any(|(maker, _)| maker == m)
            })
        };
        let made_at = made_of(component).and_then(|m| position.get(&m).copied());
        // Where a body first came into the component, or into one that goes
        // with it, by a body transfer or the feature that made that one. A cut
        // outside may have made it there, and a body of the component may have
        // been out and come back: a transfer after that cuts off nothing.
        let made: BTreeSet<FeatureUid> = std::iter::once(component)
            .chain(gone_components.iter().copied())
            .filter_map(made_of)
            .collect();
        let came_at = |b: BodyUid| -> Option<usize> {
            let first = setters.get(&b)?.iter().find(|f| {
                let output = self.feature_result(**f).and_then(|r| r.output.as_ref());
                own_set.contains(*f)
                    || removed.contains(*f)
                    || made.contains(*f)
                    || output
                        .and_then(|o| o.owners.get(&b))
                        .is_some_and(|c| *c == component || gone_components.contains(c))
            })?;
            let transfer = || {
                (own_set.contains(first) || removed.contains(first))
                    && state
                        .entry(*first)
                        .is_some_and(|e| matches!(e.def, FeatureDef::BodyTransfer(_)))
            };
            (made.contains(first) || transfer())
                .then(|| position.get(first).copied())
                .flatten()
        };
        let used_outside = || {
            invalid(format!(
                "features of other components use up bodies of {what}: its history \
                 cannot be discarded while they do"
            ))
        };
        for b in &now {
            if alone.contains(b) || as_is.contains(b) {
                continue;
            }
            let had_at = came_at(*b).or(made_at);
            let outer = setters.get(b).into_iter().flatten().any(|f| {
                !own_set.contains(f)
                    && !removed.contains(f)
                    && had_at.is_none_or(|at| position.get(f).is_none_or(|p| *p > at))
            });
            if outer {
                return Err(changed_outside());
            }
        }
        // The bodies that features outside used up: they need them still.
        let mut used_up: BTreeMap<BodyUid, FeatureUid> = BTreeMap::new();
        // The places of a component inside, below the component.
        let places = |holder: ComponentUid| -> Vec<Vec<OccurrenceUid>> {
            let paths = placed.paths_to(holder);
            let below = paths
                .iter()
                .filter_map(|full| full.strip_prefix(path.as_slice()));
            below
                .filter(|below| !below.is_empty())
                .map(<[OccurrenceUid]>::to_vec)
                .collect()
        };
        let stays_placed = |below: &[OccurrenceUid]| {
            let mut kept = kept_placements.iter();
            kept.any(|one| below.starts_with(&one.below))
        };
        let used_up_at = |below: Vec<OccurrenceUid>, holder, body| -> outside::Placed {
            let full = [path.as_slice(), &below].concat();
            let instance = super::InstanceView {
                path_name: a.path_name(&full),
                component: holder,
                body,
                name: String::new(),
                transform: self.path_transform(&full),
                visible: true,
                transparent: false,
                path: full,
            };
            (below, instance)
        };
        for (body, (user, holder)) in outside::bodies_at(self, marker).1 {
            // Of a part that stays placed, for what used it there: the
            // component's own Combine, for one (mitcad#7792).
            if options.flatten && inside.contains(&holder) && holder != component {
                let mut below = places(holder);
                below.retain(|below| stays_placed(below));
                let gone = below
                    .into_iter()
                    .map(|below| used_up_at(below, holder, body));
                in_place.extend(gone.map(|placed| (placed, Some(user))));
            }
            let stays_outside = state.entry(user).is_some_and(|f| {
                f.component != component
                    && !removed.contains(&user)
                    && !gone_components.contains(&f.component)
            });
            let below: Vec<Vec<OccurrenceUid>> = if !stays_outside {
                Vec::new()
            } else if holder == component {
                let own_maker = a.component(component).and_then(|c| c.created_by);
                let goes = own_maker.is_some_and(|m| {
                    makers.iter().any(|(maker, _)| *maker == m)
                        || parted.iter().any(|(maker, _)| *maker == m)
                }) || setters
                    .get(&body)
                    .is_some_and(|s| s.iter().any(|f| removed.contains(f)));
                if goes && !alone.contains(&body) {
                    vec![Vec::new()]
                } else {
                    Vec::new()
                }
            } else if options.flatten && inside.contains(&holder) {
                // (A hidden one too: its body is used up, so nothing that was
                // hidden shows afterwards.)
                let mut below = places(holder);
                below.retain(|below| !stays_placed(below));
                below
            } else {
                Vec::new()
            };
            for below in below {
                used_up.insert(body, user);
                flattened.push(used_up_at(below, holder, body));
            }
        }
        // Body transfers it loses that moved bodies in from outside, those of
        // the components that go too.
        let mut taken = Vec::new();
        for f in &state.features {
            if let FeatureDef::BodyTransfer(moved) = &f.def
                && removed.contains(&f.uid)
                && ran(f.uid)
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
                // (The walls of cuts in a sheet by the names the new faces
                // are told from, mitcad#7450.)
                let attributes = self.with_walls_as_named(body, attributes);
                self.with_linked_face_appearances(body, attributes)
            } else {
                attributes
            }
        };
        // The last feature that set a body, before the feature `end`.
        let set_at = |body: BodyUid, end: Option<FeatureUid>| {
            let end = end.and_then(|f| position.get(&f)).copied();
            let set = setters.get(&body).into_iter().flatten();
            set.filter_map(|f| position.get(f).copied())
                .filter(|at| end.is_none_or(|end| *at < end))
                .max()
        };
        // (The plan does not read these either.)
        let bed_down = |body: BodyUid, to: &Transform| {
            shapes.then(|| self.print_bed_face_down(body, to)).flatten()
        };
        let mut bodies: Vec<NewBody<K::Shape>> = Vec::new();
        // The bodies they are made of, as they are taken.
        let mut taken_as: Vec<readers::Taken<'_, K::Shape>> = Vec::new();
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
            taken_as.push(readers::Taken {
                body: *b,
                placed: None,
                shape,
                until: None,
                stays: None,
            });
            let color = state.entry(b.feature).and_then(|e| match &e.def {
                FeatureDef::Base(base) => base.body_numbered(b.index).and_then(|x| x.color),
                _ => None,
            });
            bodies.push(NewBody {
                key: Vec::new(),
                to: Transform::IDENTITY,
                sources: vec![Source {
                    body: *b,
                    faces: if shapes { faces_of(shape)? } else { Vec::new() },
                    attributes: linked_looks(self.body_attributes_made_own(*b), *b),
                    color,
                    set_at: set_at(*b, None),
                    bed_down: bed_down(*b, &Transform::IDENTITY),
                }],
                name: names.get(b).cloned().unwrap_or_else(|| b.to_string()),
                shapes: if shapes {
                    vec![shape.clone()]
                } else {
                    Vec::new()
                },
            });
        }
        let into = inverse(&self.path_transform(&path));
        let mut groups: BTreeMap<(Vec<OccurrenceUid>, u8, bool), usize> = BTreeMap::new();
        let cut_off: BTreeSet<FeatureUid> = made_at
            .into_iter()
            .flat_map(|at| state.features.iter().take(at + 1))
            .map(|f| f.uid)
            .collect();
        // The bodies that stay, with their features.
        let stays: BTreeSet<BodyUid> = alone.union(&as_is).copied().collect();
        let outside = outside::Outside {
            doc: self,
            component,
            flatten: options.flatten,
            setters: &setters,
            removed: &removed,
            gone_components: &gone_components,
            own: &now,
            stays: &stays,
            flattened: &flattened,
            used_up: &used_up,
            cut_off: &cut_off,
            into,
            inside: &inside,
            staying: &kept_placements,
            came_at: &came_at,
        };
        // A body used up inside has no new one for what named it before.
        if outside.loses_a_body()? {
            return Err(invalid(format!(
                "features that stay use bodies of {what} that later features used up or \
                 replaced: its history cannot be discarded while they do"
            )));
        }
        // The new bodies that features outside change again.
        let mut changed_again: BTreeSet<usize> = BTreeSet::new();
        for placed in &flattened {
            let (suffix, instance) = placed;
            let to = into.after(&instance.transform);
            let refused = || {
                if used_up.contains_key(&instance.body) {
                    used_outside()
                } else {
                    changed_outside()
                }
            };
            let change = outside.first_change(placed).map_err(|()| refused())?;
            let shape = match change {
                Some(f) => Some(self.body_before(f, instance.body).ok_or_else(refused)?),
                None => self.body_shape(instance.body),
            };
            let Some(shape) = shape else {
                continue;
            };
            let kind = kind_of(shape)?;
            let kind_key = match kind {
                BodyKind::Empty => continue,
                BodyKind::Solid => 0u8,
                BodyKind::Sheet => 1,
                BodyKind::Mesh => 2,
            };
            taken_as.push(readers::Taken {
                body: instance.body,
                placed: Some(placed),
                shape,
                until: change,
                stays: None,
            });
            // (None: a body of the component itself that was used up.)
            let occurrence = suffix.last().map(|o| a.occurrence_name(*o));
            let placed = if shapes {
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
            // Its grain direction and direction down turn with its shape
            // (mitcad#7678).
            attributes.turn_directions(&to);
            // The material its component gave it, written as its own, and
            // the appearance chosen with it (mitcad#7696): the component
            // goes, and its choice with it.
            if attributes.material.is_none()
                && let (material, super::MaterialSource::Component(from)) =
                    self.body_material(instance.body, Some(&instance.path))
                && from != component
                && inside.contains(&from)
            {
                attributes.material = Some(material.id.clone());
                if attributes.appearance.is_none() {
                    attributes.appearance = self.component_appearance(from).map(str::to_owned);
                }
            }
            // A body in a hidden occurrence stays hidden: a tool that is used
            // up too, should the feature that does so go one day.
            if !shown_in(a, suffix) {
                attributes.visible = false;
                attributes.visible_when = None;
            }
            let source = Source {
                body: instance.body,
                faces: match &placed {
                    Some(placed) => faces_of(placed)?,
                    None => Vec::new(),
                },
                attributes,
                color: self.imported_color(instance.body),
                set_at: set_at(instance.body, change),
                bed_down: bed_down(instance.body, &to),
            };
            // A reference is no part of the body its structure is in
            // (mitcad#7196).
            let like = (
                suffix.clone(),
                kind_key,
                self.is_reference_body(instance.body),
            );
            let group = (options.one_body_per_component && occurrence.is_some())
                .then(|| groups.get(&like).copied())
                .flatten();
            let at = group.unwrap_or(bodies.len());
            if change.is_some() {
                changed_again.insert(at);
            }
            // (Such a feature changes one of the bodies, not all of them
            // together.)
            if group.is_some() && changed_again.contains(&at) {
                return Err(invalid(format!(
                    "features of other components change bodies of the components in {what}: \
                     they cannot become one body per component while they do"
                )));
            }
            match group {
                Some(at) => {
                    let body = &mut bodies[at];
                    body.sources.push(source);
                    body.shapes.extend(placed);
                }
                None => {
                    let own = match names.get(&instance.body) {
                        Some(name) if instance.name.is_empty() => name,
                        _ => &instance.name,
                    };
                    let name = match occurrence {
                        Some(occurrence) if options.one_body_per_component => occurrence,
                        Some(occurrence) => format!("{occurrence} {own}"),
                        None => own.clone(),
                    };
                    groups.insert(like, bodies.len());
                    bodies.push(NewBody {
                        key: suffix.clone(),
                        to,
                        sources: vec![source],
                        name,
                        shapes: placed.into_iter().collect(),
                    });
                }
            }
        }

        taken_as.extend(in_place.iter().filter_map(|(placed, user)| {
            let body = placed.1.body;
            Some(readers::Taken {
                body,
                placed: Some(placed),
                shape: match user {
                    Some(user) => self.body_before(*user, body)?,
                    None => self.body_shape(body)?,
                },
                until: None,
                stays: Some(outside.staying_at(&placed.0)?),
            })
        }));

        // What only reads a body reads the new one as it read the old.
        if let Some((below, reader)) = outside.read_otherwise(&taken_as)? {
            return Err(if reader.component == component && !below.is_empty() {
                invalid(format!(
                    "features that sheet metal bodies or BUILD parts of {what} are built from use \
                     bodies of the components in it that were changed or moved after them: its \
                     history cannot be discarded with Flatten while they do"
                ))
            } else if reader.component == component && !is_assembly_item(&reader.def) {
                invalid(format!(
                    "features of {what} that stay use bodies of it that were changed after them: \
                     its history cannot be discarded while they do"
                ))
            } else if reader.component == component {
                invalid(format!(
                    "joints or other assembly features of {what} use bodies of it that were \
                     changed after them: its history cannot be discarded without Flatten while \
                     they do"
                ))
            } else if below.is_empty() {
                invalid(format!(
                    "features of other components use bodies of {what} that were changed after \
                     them: its history cannot be discarded while they do"
                ))
            } else if shown_in(a, below) {
                invalid(format!(
                    "features of other components use bodies of the components in {what} that \
                     were changed or moved after them: its history cannot be discarded with \
                     Flatten while they do"
                ))
            } else {
                invalid(format!(
                    "features of other components use bodies of hidden components in {what} that \
                     were changed or moved after them: its history cannot be discarded while \
                     they do"
                ))
            });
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
        if removed.is_empty()
            && makers.is_empty()
            && parted.is_empty()
            && bodies.is_empty()
            && gone_occurrences.is_empty()
        {
            return Err(invalid(format!(
                "{what} has no history to discard: no feature of it made its bodies"
            )));
        }
        let base_at = state
            .features
            .iter()
            .position(|f| removed.contains(&f.uid) || (!maker_stays && maker == Some(f.uid)))
            .unwrap_or(marker)
            .min(marker);
        let cut_scopes = cut_scopes::CutScopes {
            doc: self,
            component,
            flatten: options.flatten,
            inside: &inside,
            removed: &removed,
            outside: &outside,
            base_at,
            bodies: &bodies,
        }
        .planned()
        .map_err(|refusal| match refusal {
            cut_scopes::Refusal::Names => invalid(format!(
                "a cut across components names bodies of {what} that it could not name \
                 afterwards: its history cannot be discarded while it does"
            )),
            cut_scopes::Refusal::PlacedOnce => invalid(
                "a cut across components machines one placement of a component that Flatten \
                 would leave placed only once: the cut would then change the component itself, \
                 so Flatten cannot run while it does",
            ),
        })?;
        // (The plan does not read the faces.)
        let found = if shapes {
            let mut own_faces = Renames::default();
            let sources = bodies
                .iter()
                .filter(|body| body.key.is_empty())
                .flat_map(|body| &body.sources);
            for source in sources {
                own_faces.add_faces(outside::NEW, 0, &source.faces, &|_| true)?;
            }
            outside.found_bodiless(&own_faces)?
        } else {
            bodiless::Found::default()
        };
        Ok(Prepared {
            plan,
            removed,
            makers,
            parted,
            taken,
            bodies,
            kept_placements,
            gone_occurrences,
            gone_components,
            cut_scopes,
            found,
            maker_stays,
        })
    }
}

/// The attributes of a new body: its first source's, shown when one of its
/// sources was (mitcad#6520), with every source's face appearances renamed
/// to the new faces, and the faces of a source whose look differs from the
/// first's given that look. When a source shows no appearance, the body has
/// none either and the faces of the others get theirs (mitcad#7696): the
/// first's would cover it. `renames`: those of each source's own faces, all
/// of them (mitcad#7791).
fn new_attributes<S>(body: &NewBody<S>, renames: &[Renames]) -> BodyAttributes {
    let mut attributes = body.sources[0].attributes.clone();
    if !attributes.visible && body.sources.iter().any(|s| s.attributes.visible) {
        attributes.visible = true;
        attributes.visible_when = None;
    }
    attributes.face_appearances.clear();
    attributes.face_appearance_exprs.clear();
    attributes.face_materials.clear();
    attributes.print_bed_face = None;
    let (shown, bare): (Vec<&Source>, Vec<&Source>) = body
        .sources
        .iter()
        .partition(|s| s.attributes.appearance.is_some());
    if !shown.is_empty() && !bare.is_empty() && shown.iter().all(|s| s.faces_named()) {
        attributes.appearance = None;
        attributes.appearance_expr = None;
    }
    let renamed = |names: &Renames, face: &str| names.text(face).unwrap_or_else(|| face.to_owned());
    for (source, names) in body.sources.iter().zip(renames) {
        let rename = |face: &str| renamed(names, face);
        if source.attributes.appearance != attributes.appearance
            && let Some(look) = &source.attributes.appearance
        {
            for names in &source.faces {
                if let Some(first) = names.first() {
                    attributes
                        .face_appearances
                        .insert(rename(first), look.clone());
                    // A look an expression gives follows it here too.
                    if let Some(expr) = &source.attributes.appearance_expr {
                        attributes
                            .face_appearance_exprs
                            .insert(rename(first), expr.clone());
                    }
                }
            }
        }
        for (face, look) in &source.attributes.face_appearances {
            let face = rename(face);
            attributes.face_appearance_exprs.remove(&face);
            attributes.face_appearances.insert(face, look.clone());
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
    // The first source's print bed face by its new name; one that the new
    // body has no name for (its pieces have, or it was renamed since) as
    // the direction down it gave (mitcad#7680).
    if let Some(face) = body.sources[0].attributes.print_bed_face.as_deref() {
        match (renames[0].same_face(face), body.sources[0].bed_down) {
            (None, Some(down)) => attributes.print_down = Some(down),
            (named, _) => {
                attributes.print_bed_face =
                    Some(named.unwrap_or_else(|| renamed(&renames[0], face)));
            }
        }
    }
    // The first source's print appearance (mitcad#6169).
    attributes.print_appearance = body.sources[0]
        .attributes
        .print_appearance
        .as_ref()
        .map(|print| print.renamed(|face| Some(renamed(&renames[0], face))));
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

/// What a reference is read by: what stands beside it in the JSON form, or
/// beside what holds it.
#[derive(Clone, Default)]
struct Beside<'a> {
    /// The renames its occurrence path gives.
    renames: Option<&'a Renames>,
    /// The body it is on, by its name before the change.
    body: Option<String>,
    /// The renames of the bodies that links place, by body (`"links":
    /// {"F5.b0": {"source": "O1/O2"}}`).
    linked: BTreeMap<String, &'a Renames>,
    /// The feature that holds it; None beside the timeline.
    reader: Option<FeatureUid>,
}

impl<'a> Beside<'a> {
    /// The renames of the body that a reference is on, or is.
    fn renames_of(&self, text: &str) -> Option<&'a Renames> {
        let body = if text.parse::<BodyUid>().is_ok() {
            Some(text)
        } else {
            self.body.as_deref()
        };
        let linked = body.and_then(|body| self.linked.get(body).copied());
        linked.or(self.renames)
    }
}

/// The field of a feature, or of a Combine's tool, with the path that the
/// feature's own component is seen at.
const CONTEXT: &str = "context";

/// The new text of what a feature names of a component's own bodies, by the
/// feature and the text it has; None: it keeps the text.
type BodilessText<'a> = dyn Fn(FeatureUid, &str) -> Option<String> + 'a;

/// Re-points what refers to the component's bodies and occurrences after
/// Discard History: a reference's occurrence path and its body, face, edge
/// and vertex names are read together where they are held together (a
/// JSON object or list with a path among its texts, or a link whose
/// `source` is one), so that a reference to a flattened placement follows
/// that placement's new body. A pick with a path of its own beside it
/// (`to` and `to_occurrence`) is read by that one, not by another pick's
/// (mitcad#7756).
#[derive(Clone, Copy)]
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
    /// Every face of the bodies that became new ones.
    every: &'a Renames,
    /// The new text of what a feature names of the component's own bodies
    /// without the body (`bodiless.rs`); None: as [`Self::renames`] has it.
    bodiless: Option<&'a BodilessText<'a>>,
    /// The faces of bodies made from them.
    made: &'a MadeNames,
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

    /// The renames of the bodies that the links of an object place, each
    /// link kept by its body: the component's own, or those of a flattened
    /// placement.
    fn linked_in(&self, fields: &Map<String, Value>) -> BTreeMap<String, &Renames> {
        let mut linked = BTreeMap::new();
        for (body, link) in fields.values().filter_map(Value::as_object).flatten() {
            if body.parse::<BodyUid>().is_ok()
                && let Some((_, Some(renames))) = self.path_of(link)
            {
                linked.insert(body.clone(), renames);
            }
        }
        linked
    }

    /// Renames the references in a JSON value; `renames` those its
    /// container's path gives (the component's own where none says),
    /// `reader` the feature that holds it (None beside the timeline). True
    /// when anything changed.
    fn value(
        &self,
        value: &mut Value,
        renames: Option<&Renames>,
        reader: Option<FeatureUid>,
    ) -> bool {
        let beside = Beside {
            renames,
            reader,
            ..Beside::default()
        };
        self.walk(value, &beside, Place::default())
    }

    /// The new text of a reference; None when it stays.
    fn text(&self, text: &str, beside: &Beside<'_>) -> Option<String> {
        let renames = beside.renames_of(text);
        let body = beside.body.as_deref();
        let own = self.own().zip(renames);
        if let Some(bodiless) = self.bodiless
            && let Some(reader) = beside.reader
            && body.is_none()
            && own.is_some_and(|(own, renames)| std::ptr::eq(own, renames))
            && text.parse::<BodyUid>().is_err()
        {
            return bodiless(reader, text);
        }
        // A body that stays itself may be made from one that does not.
        let itself = body.is_some_and(|b| renames.is_none_or(|r| !r.bodies.contains_key(b)));
        if itself && let Some(new) = self.made.text(text, body, beside.reader, self.every) {
            return new;
        }
        renames?.text_beside(text, body)
    }

    /// [`Self::value`] of what stands at `at` in it, beside `beside`.
    fn walk<'s>(&'s self, value: &mut Value, beside: &Beside<'s>, at: Place) -> bool {
        match value {
            Value::String(text) => {
                if text.starts_with(PARAM) {
                    return false;
                }
                match self.text(text, beside) {
                    Some(new) if new != *text => {
                        *text = new;
                        true
                    }
                    _ => false,
                }
            }
            Value::Array(items) => {
                let mut here = beside.clone();
                let mut found = false;
                let mut changed = false;
                let mut paths = vec![false; items.len()];
                for (i, item) in items.iter_mut().enumerate() {
                    let Some((new, seen)) = self.path_of(item) else {
                        continue;
                    };
                    paths[i] = matches!(item, Value::String(_));
                    if !found {
                        here.renames = seen;
                        here.linked.clear();
                        found = true;
                    }
                    if let Some(new) = new {
                        *item = Value::String(new);
                        changed = true;
                    }
                }
                for (i, item) in items.iter_mut().enumerate() {
                    if !paths[i] {
                        changed |= self.walk(item, &here, at);
                    }
                }
                changed
            }
            Value::Object(fields) => {
                let at = at.within(fields);
                let mut linked = self.linked_in(fields);
                let mut here = beside.clone();
                here.body = body_beside(fields).or(here.body);
                // The picks with a path of their own beside them, by the
                // field it is in, and the renames that each path gives (an
                // empty one is the design's root: the component's own).
                let own_paths: BTreeMap<String, String> = fields
                    .keys()
                    .filter_map(|key| Some((key.clone(), path_field(fields, key)?)))
                    .collect();
                let mut picked: BTreeMap<String, Option<&Renames>> = own_paths
                    .values()
                    .map(|field| (field.clone(), self.own()))
                    .collect();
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
                    // A path of one pick is not the others'. The context is
                    // where the feature itself is seen, not what is named
                    // beside it (a Combine's tool has its own path too, or
                    // none in the root).
                    if let Some(renames) = picked.get_mut(key) {
                        *renames = seen;
                    } else if !found && key != CONTEXT {
                        here.renames = seen;
                        here.linked.clear();
                        found = true;
                    }
                    if let Some(new) = new {
                        *item = Value::String(new);
                        changed = true;
                    }
                }
                here.linked.append(&mut linked);
                for (key, item) in fields.iter_mut() {
                    let Some(at) = at.field(key, item) else {
                        continue;
                    };
                    if paths.contains(key) {
                        continue;
                    }
                    let own_path = own_paths.get(key).and_then(|field| picked.get(field));
                    changed |= if let Some(renames) = own_path {
                        let there = Beside {
                            renames: *renames,
                            linked: BTreeMap::new(),
                            ..here.clone()
                        };
                        self.walk(item, &there, at)
                    } else {
                        self.walk(item, &here, at)
                    };
                }
                changed
            }
            _ => false,
        }
    }

    /// Every feature but the new base feature `made` (and base features
    /// that refer to nothing), the annotations and the stores beside the
    /// timeline. What stands before a body of `came_in` was the component's
    /// goes on naming the old one.
    fn repoint(
        &self,
        state: &mut DocState,
        made: Option<FeatureUid>,
        standing: &Standing,
        came_in: &CameIn,
    ) -> Result<(), ModelError> {
        let early: Vec<(usize, BTreeMap<Vec<OccurrenceUid>, Renames>)> = came_in
            .spans(state)
            .into_iter()
            .map(|(last, bodies)| {
                let mut renames = self.renames.clone();
                if let Some(own) = renames.get_mut(&Vec::new()) {
                    *own = own.without(&bodies);
                }
                (last, renames)
            })
            .collect();
        for position in 0..state.features.len() {
            let before = early.iter().find(|(last, _)| position <= *last);
            let there = Pointing {
                renames: before.map_or(self.renames, |(_, renames)| renames),
                ..*self
            };
            there.repoint_feature(state, position, made, before.is_none())?;
        }
        for annotation in &mut state.annotations {
            self.annotation(annotation)?;
        }
        // What a body that stays keeps by its faces' names (mitcad#7708).
        let own = self.own();
        state.follow_made_settings(self.made, self.every, made, &|face, body| {
            own?.text_beside(face, Some(&body.to_string()))
        });
        let rename = |value: &mut Value| self.value(value, own, None);
        state.follow_renamed(&rename, &|_| true, standing);
        Ok(())
    }

    /// Whether a feature works in the component or on what is there.
    fn sees_it(&self, entry: &FeatureEntry) -> bool {
        let at_it = |path: &[OccurrenceUid]| match path {
            [] => self.component == ComponentUid::ROOT,
            _ => self.locate(path) == Some(path.len()),
        };
        entry.component == self.component
            || entry.def.links().iter().any(|l| at_it(&l.link.source.0))
    }

    /// The feature at `position` of the timeline; `all_in`: every body that
    /// came in had come in there.
    fn repoint_feature(
        &self,
        state: &mut DocState,
        position: usize,
        made: Option<FeatureUid>,
        all_in: bool,
    ) -> Result<(), ModelError> {
        let own = self.own();
        // A feature may name a face without its body, once it can see the
        // component's bodies.
        let sees_it = all_in && self.sees_it(&state.features[position]);
        let there = Pointing {
            bodiless: self.bodiless.filter(|_| sees_it),
            ..*self
        };
        let body = |b: BodyUid, link: &OccurrenceLink| -> Option<BodyUid> {
            let (_, renames) = self.place(&link.source.0)?;
            renames?.bodies.get(&b.to_string())?.parse().ok()
        };
        let cut = |path: &[OccurrenceUid]| -> Option<Vec<OccurrenceUid>> {
            let (new, _) = self.place(path)?;
            (new != path).then_some(new)
        };
        let entry = &state.features[position];
        if Some(entry.uid) == made {
            return Ok(());
        }
        if let FeatureDef::Base(base) = &entry.def
            && base.participants.is_empty()
            && base.replaces.is_empty()
        {
            return Ok(());
        }
        let reader = Some(entry.uid);
        let mapped = edit_def(&entry.def, &mut |value| there.value(value, own, reader))?;
        let changed = mapped.is_some();
        let mut def = mapped.unwrap_or_else(|| entry.def.clone());
        if !relink(&mut def, &body, &cut) && !changed {
            return Ok(());
        }
        let renamed = FeatureEntry {
            def,
            ..(**entry).clone()
        };
        state.features[position] = Arc::new(renamed);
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
            if self.value(&mut value, self.own(), None) {
                *pick = serde_json::from_value(value)
                    .map_err(|e| invalid(format!("an annotation's pick: {e}")))?;
            }
        }
        Ok(())
    }
}
