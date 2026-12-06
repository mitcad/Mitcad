// SPDX-License-Identifier: MIT
//! Designs without bodies linked for their sketches and construction
//! geometry (mitcad#3537): "skeleton" designs that drive the designs that
//! link them.
//!
//! Insert Component, Linked › Whole design, of a design whose features
//! make no bodies (only sketches, construction planes, axes and points)
//! makes a read-only linked component as for any linked design, its base
//! feature holding no bodies. Each sketch and construction feature of the
//! design, of its root and of every occurrence of its components, comes in
//! as a feature of the linked component with its geometry fixed where the
//! design places it, in the linked component's coordinates (or those of
//! the design's one component, mitcad#2429): a sketch on the component's
//! XY plane with its own frame, its curves and points where the design
//! solved them, fixed, without constraints or dimensions; a construction
//! plane, axis or point as a fixed one. They keep the design's names and
//! light bulbs, and each sketch keeps the design's curve and point ids.
//!
//! What picks them goes through the existing rules for geometry of other
//! components (a sketch on a linked plane, Project with Projection Link of
//! a linked curve, an intersection, the Design Policy of both owners), so
//! it follows where the linked component is placed.
//!
//! The link records which feature stands for which of the design's
//! ([`LinkReferences`]). Reading the file again (on open, Update Link,
//! Update All Links, the design edited in place) gives each of those
//! features its new geometry and name in place, keeping its uid, so that
//! the picks of it stay. A feature the design gained comes in after the
//! others; one it lost goes, unless a feature of this design uses it: then
//! it keeps its last geometry, marked `gone`, with a line saying what
//! needs repair. A sketch that a feature of this design uses keeps the
//! curves and points the design no longer has in the same way. A file that
//! cannot be read leaves everything as it was, with a line. No body is
//! made for any of it.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use super::mounts::SourceMount;
use super::{DocState, Document, ModelError, invalid};
use crate::assembly::{ExternalLink, LinkReferences, LinkTop, LinkedReference};
use crate::datum::Datum;
use crate::features::construction::{AxisDefinition, PlaneDefinition, PointDefinition};
use crate::features::{
    ConstructionAxisDef, ConstructionPlaneDef, ConstructionPointDef, FeatureDef, FeatureEntry,
    FrameDef, SketchDef, SketchOutput, SketchPlane,
};
use crate::ids::{BodyUid, ComponentUid, EntityUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::recompute::{Cache, recompute};
use crate::transform::Transform;

/// One sketch or construction feature of a linked design as read
/// (mitcad#3537): where it is in the design, its name, its geometry fixed
/// as a definition of the linked component, and the light bulb the design
/// gives it when it sets one.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ReadReference {
    pub occurrences: Vec<OccurrenceUid>,
    pub source: FeatureUid,
    pub name: String,
    pub def: FeatureDef,
    pub visible: Option<bool>,
}

/// A linked design without bodies read (mitcad#3537): its sketches and
/// construction geometry, in timeline order, and its mount frames
/// (mitcad#525), in the linked component's coordinates.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct ReferenceRead {
    pub top: bool,
    pub items: Vec<ReadReference>,
    pub mounts: Vec<SourceMount>,
}

/// What reading a linked design without bodies again does to its linked
/// component (mitcad#3537), worked out against the design as it is.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct ReferenceUpdate {
    pub top: bool,
    /// The features kept, in their order, each with its new name,
    /// definition and light bulb (None: it keeps its last geometry).
    pub kept: Vec<(LinkedReference, Option<ReadReference>)>,
    /// Those the design no longer has and nothing uses.
    pub removed: BTreeSet<FeatureUid>,
    /// Those the design gained.
    pub added: Vec<ReadReference>,
}

/// Whether a feature is one a linked design without bodies brings.
fn is_reference(def: &FeatureDef) -> bool {
    matches!(
        def,
        FeatureDef::Sketch(_)
            | FeatureDef::ConstructionPlane(_)
            | FeatureDef::ConstructionAxis(_)
            | FeatureDef::ConstructionPoint(_)
    )
}

/// Whether a design can have no bodies, by its features alone: none
/// before the marker that is on can make one (a linked design without
/// bodies in it neither), and it has a sketch or construction feature.
/// The evaluation says the rest ([`Document::reference_read`]).
fn bodyless(source: &DocState) -> bool {
    let active = &source.features[..source.marker.min(source.features.len())];
    let makes_bodies = active
        .iter()
        .filter(|f| !f.suppressed)
        .any(|f| match &f.def {
            FeatureDef::Base(base) => !base.bodies.is_empty(),
            def => def.info().creates_bodies(),
        });
    !makes_bodies && active.iter().any(|f| !f.suppressed && is_reference(&f.def))
}

/// The transform of the design's root into the coordinates its sketches
/// and construction geometry are read in: those of its one component
/// (mitcad#2429) when `top` is given.
fn read_frame(top: Option<&LinkTop>) -> Transform {
    top.map_or(Transform::IDENTITY, |top| {
        crate::assembly::inverse(&top.placement)
    })
}

/// A sketch of the design as a sketch of the linked component: its curves
/// and points where the design solved them, fixed, on the XY plane with
/// its own frame moved by `place`. Its constraints, dimensions,
/// projections, patterns, offsets and other driving records stay behind:
/// the design drives it.
fn linked_sketch<P>(def: &SketchDef, output: &SketchOutput, place: &Transform) -> SketchDef<P> {
    // The definition as this evaluation made its offsets (mitcad#1234).
    let from = output.retrimmed.as_ref().map_or(def, |r| &r.def);
    let mut entities = from.entities.clone();
    output.solved.store(&mut entities);
    for entity in &mut entities {
        entity.fixed = true;
    }
    let frame = place.apply_frame(&output.frame);
    SketchDef {
        plane: SketchPlane::Xy,
        frame: Some(Box::new(FrameDef {
            origin: frame.origin,
            x_axis: frame.x_axis,
            y_axis: frame.y_axis,
        })),
        entities,
        texts: from.texts.clone(),
        ..SketchDef::default()
    }
}

/// A construction feature's datum as a fixed one moved by `place`.
fn linked_datum<P>(datum: &Datum, place: &Transform) -> FeatureDef<P> {
    match datum {
        Datum::Plane(p) => {
            FeatureDef::ConstructionPlane(ConstructionPlaneDef::new(PlaneDefinition::Fixed {
                origin: place.apply_point(p.origin),
                x_axis: place.apply_vector(p.x_axis),
                y_axis: place.apply_vector(p.y_axis),
            }))
        }
        Datum::Axis(a) => {
            FeatureDef::ConstructionAxis(ConstructionAxisDef::new(AxisDefinition::Fixed {
                origin: place.apply_point(a.origin),
                direction: place.apply_vector(a.direction),
            }))
        }
        Datum::Point(p) => {
            FeatureDef::ConstructionPoint(ConstructionPointDef::new(PointDefinition::Fixed {
                point: place.apply_point(p.point),
            }))
        }
    }
}

impl<K: Kernel> Document<K> {
    /// The design `source` (read from `path`) as a design without bodies
    /// to link whole (mitcad#3537), read as its one component `top` when
    /// given: None when it has bodies (or features that make them) or
    /// nothing to link, which the usual readers then say.
    pub(super) fn bodyless_read(
        &self,
        source: &DocState,
        path: &str,
        top: Option<&LinkTop>,
    ) -> Result<Option<ReferenceRead>, ModelError> {
        if !bodyless(source) {
            return Ok(None);
        }
        self.reference_read(source, path, top, true)
    }

    /// The sketches and construction geometry of the design `source`, one
    /// evaluation (a cancel stops it). With `only_bodyless`, None when the
    /// evaluation leaves a body shown.
    pub(super) fn reference_read(
        &self,
        source: &DocState,
        path: &str,
        top: Option<&LinkTop>,
        only_bodyless: bool,
    ) -> Result<Option<ReferenceRead>, ModelError> {
        let kernel = &self.kernel;
        let monitor = self.monitor.as_ref();
        let result = recompute(kernel, source, &mut Cache::default(), monitor)?;
        let shown = |body: &BodyUid| source.body_attributes.get(body).is_none_or(|b| b.visible);
        if only_bodyless && result.owners.keys().any(shown) {
            return Ok(None);
        }
        let frame = read_frame(top);
        let a = &source.assembly;
        let placement = |o: OccurrenceUid| {
            result
                .placements
                .get(&o)
                .copied()
                .or_else(|| a.occurrence(o).map(|o| o.transform))
                .unwrap_or(Transform::IDENTITY)
        };
        // Each component's shown places: the occurrences from the root and
        // the transform into the root's coordinates.
        let mut places: HashMap<ComponentUid, Vec<(Vec<OccurrenceUid>, Transform)>> =
            HashMap::new();
        let mut items = Vec::new();
        let active = &source.features[..source.marker.min(source.features.len())];
        for f in active
            .iter()
            .filter(|f| !f.suppressed && is_reference(&f.def))
        {
            let at = places.entry(f.component).or_insert_with(|| {
                a.paths_to(f.component)
                    .into_iter()
                    .filter(|path| {
                        path.iter()
                            .all(|o| a.occurrence(*o).is_some_and(|o| o.visible))
                    })
                    .map(|path| {
                        let mut t = Transform::IDENTITY;
                        for o in &path {
                            t = t.after(&placement(*o));
                        }
                        (path, t)
                    })
                    .collect()
            });
            for (path, t) in at.iter() {
                let place = frame.after(t);
                // Read as the one component: its own path is the empty one.
                let occurrences = match top {
                    Some(top) if path.first() == Some(&top.occurrence) => path[1..].to_vec(),
                    _ => path.clone(),
                };
                let def = match &f.def {
                    FeatureDef::Sketch(sketch) => match result.sketches.get(&f.uid) {
                        Some(output) => {
                            FeatureDef::Sketch(linked_sketch(sketch, &output.value, &place))
                        }
                        None => continue,
                    },
                    _ => match result.datums.get(&f.uid) {
                        Some(datum) => linked_datum(&datum.value, &place),
                        None => continue,
                    },
                };
                items.push(ReadReference {
                    occurrences,
                    source: f.uid,
                    name: f.name.clone(),
                    def,
                    visible: source.feature_visibility.get(&f.uid).copied(),
                });
            }
        }
        if items.is_empty() && only_bodyless {
            return Err(invalid(format!(
                "{path} has no bodies, sketches or construction geometry to link"
            )));
        }
        let mut mounts = super::mounts::evaluated_mounts(source, &result);
        super::mounts::measure_feet(kernel, source, &result, &mut mounts);
        if let Some(top) = top {
            mounts = super::link_tree::mounts_in_top(top, mounts);
        }
        Ok(Some(ReferenceRead {
            top: top.is_some(),
            items,
            mounts,
        }))
    }

    /// A linked design without bodies read again (part of
    /// `read_linked_design`): its bodies if it has gained some, its mount
    /// frames, its sketches and construction geometry, and its purchased
    /// items.
    pub(super) fn reference_reread(
        &self,
        source: &DocState,
        link: &ExternalLink,
        references: &LinkReferences,
        origin: &super::copy::CopySource<'_>,
    ) -> Result<RereadLink, ModelError> {
        // Read as its one component again while the design keeps that
        // shape (mitcad#2429).
        let top = if references.top {
            super::link_tree::single_component(source)
        } else {
            None
        };
        let read = self
            .reference_read(source, &link.path, top.as_ref(), false)?
            .unwrap_or_default();
        let shapes = self.design_shapes_chosen(source, &link.path, Some(origin), None)?;
        let mut bodies = shapes.bodies;
        // In the one component's coordinates, as the rest.
        if let Some(top) = &top {
            let inverse = read_frame(Some(top));
            for body in &mut bodies {
                body.shape = self
                    .kernel
                    .transform_shape(&body.shape, &inverse, None)
                    .map_err(|e| invalid(format!("{}: {e}", link.path)))?;
            }
        }
        Ok(RereadLink {
            bodies: self.base_bodies(&bodies)?,
            looks: shapes.looks,
            read,
            purchased: source.all_purchased_rows(),
        })
    }
}

/// [`Document::reference_reread`]'s answer.
pub(super) struct RereadLink {
    pub bodies: Vec<crate::features::BaseBody>,
    pub looks: Vec<super::linked_looks::SourceLook>,
    pub read: ReferenceRead,
    pub purchased: Vec<super::PurchasedRow>,
}

impl DocState {
    /// Puts the sketches and construction geometry of a linked design
    /// without bodies into its new linked component `component`, after its
    /// base feature (part of Insert Component, mitcad#3537).
    pub(super) fn add_link_references(
        &mut self,
        component: ComponentUid,
        read: ReferenceRead,
    ) -> Result<LinkReferences, ModelError> {
        let mut items = Vec::with_capacity(read.items.len());
        for (at, item) in (self.marker..).zip(read.items) {
            items.push(self.insert_reference(component, at, item)?);
        }
        Ok(LinkReferences {
            top: read.top,
            items,
        })
    }

    /// One feature of a linked design without bodies placed at `at`.
    fn insert_reference(
        &mut self,
        component: ComponentUid,
        at: usize,
        item: ReadReference,
    ) -> Result<LinkedReference, ModelError> {
        let uid = self.new_uid();
        let entry = FeatureEntry {
            uid,
            name: item.name,
            suppressed: false,
            component,
            def: item.def,
        };
        let at = at.min(self.features.len());
        self.check_feature(at, &entry)
            .map_err(ModelError::Invalid)?;
        self.features.insert(at, Arc::new(entry));
        if at <= self.marker {
            self.marker += 1;
        }
        match item.visible {
            Some(shown) => self.feature_visibility.insert(uid, shown),
            None => self.feature_visibility.remove(&uid),
        };
        Ok(LinkedReference {
            occurrences: item.occurrences,
            source: item.source,
            feature: uid,
            gone: false,
        })
    }

    /// The features of this design outside `component` refer to.
    fn used_from_outside(&self, component: ComponentUid) -> BTreeSet<FeatureUid> {
        self.features
            .iter()
            .filter(|f| f.component != component)
            .flat_map(|f| f.def.info().references().features)
            .collect()
    }

    /// What reading the linked design without bodies of `component` again
    /// does (mitcad#3537), with a line for each feature of it that keeps
    /// geometry the design no longer has because a feature of this design
    /// uses it. `name` is the component's, `path` the link's.
    pub(super) fn plan_reference_update(
        &self,
        component: ComponentUid,
        references: &LinkReferences,
        read: ReferenceRead,
        path: &str,
    ) -> (ReferenceUpdate, Vec<String>) {
        let name = self.assembly.name(component);
        let used = self.used_from_outside(component);
        let mut fresh: Vec<Option<ReadReference>> = read.items.into_iter().map(Some).collect();
        let index: BTreeMap<(Vec<OccurrenceUid>, FeatureUid), usize> = fresh
            .iter()
            .enumerate()
            .filter_map(|(i, item)| {
                let item = item.as_ref()?;
                Some(((item.occurrences.clone(), item.source), i))
            })
            .collect();
        let mut update = ReferenceUpdate {
            top: read.top,
            ..ReferenceUpdate::default()
        };
        let mut lines = Vec::new();
        for reference in &references.items {
            // A feature this design no longer has comes in again as new.
            let Some(entry) = self.entry(reference.feature) else {
                continue;
            };
            let key = (reference.occurrences.clone(), reference.source);
            let found = index.get(&key).and_then(|i| fresh[*i].take());
            let uses = used.contains(&reference.feature);
            match found {
                Some(mut item) => {
                    // A sketch keeps the curves and points it lost while a
                    // feature of this design uses it.
                    let lost = match (&mut item.def, &entry.def) {
                        (FeatureDef::Sketch(new), FeatureDef::Sketch(old)) if uses => {
                            keep_lost_entities(old, new)
                        }
                        _ => false,
                    };
                    if lost {
                        lines.push(gone_line(&name, &item.name, path));
                    }
                    update.kept.push((
                        LinkedReference {
                            gone: lost,
                            ..reference.clone()
                        },
                        Some(item),
                    ));
                }
                None if uses => {
                    lines.push(gone_line(&name, &entry.name, path));
                    update.kept.push((
                        LinkedReference {
                            gone: true,
                            ..reference.clone()
                        },
                        None,
                    ));
                }
                None => {
                    update.removed.insert(reference.feature);
                }
            }
        }
        update.added = fresh.into_iter().flatten().collect();
        (update, lines)
    }

    /// Puts a planned update into the linked component `component`
    /// (part of `apply_link_updates`).
    pub(super) fn apply_reference_update(
        &mut self,
        component: ComponentUid,
        update: ReferenceUpdate,
    ) -> Result<(), ModelError> {
        let mut items = Vec::with_capacity(update.kept.len() + update.added.len());
        for (reference, item) in update.kept {
            if let Some(item) = item {
                let position = self.require(reference.feature)?;
                let mut entry = (*self.features[position]).clone();
                entry.name = item.name;
                entry.def = item.def;
                self.features[position] = Arc::new(entry);
                match item.visible {
                    Some(shown) => self.feature_visibility.insert(reference.feature, shown),
                    None => self.feature_visibility.remove(&reference.feature),
                };
            }
            items.push(reference);
        }
        if !update.removed.is_empty() {
            self.remove_features(&update.removed);
        }
        // After the component's last feature, before what came after it.
        let first = self
            .features
            .iter()
            .rposition(|f| f.component == component)
            .map_or(self.marker, |p| p + 1);
        for (at, item) in (first..).zip(update.added) {
            items.push(self.insert_reference(component, at, item)?);
        }
        if let Some(link) = self
            .assembly
            .component_mut(component)
            .and_then(|c| c.link.as_mut())
        {
            link.references = Some(LinkReferences {
                top: update.top,
                items,
            });
        }
        Ok(())
    }

    /// The lines for the features of the linked design without bodies of
    /// `component` that keep geometry the design no longer has (an
    /// unchanged file read when the design opens or links are updated).
    pub(super) fn gone_reference_lines(
        &self,
        component: ComponentUid,
        link: &ExternalLink,
    ) -> Vec<String> {
        let Some(references) = &link.references else {
            return Vec::new();
        };
        let name = self.assembly.name(component);
        references
            .items
            .iter()
            .filter(|r| r.gone)
            .filter_map(|r| self.entry(r.feature))
            .map(|entry| gone_line(&name, &entry.name, &link.path))
            .collect()
    }
}

/// The line for a feature `feature` of the linked component `name` that
/// keeps geometry the design at `path` no longer has.
fn gone_line(name: &str, feature: &str, path: &str) -> String {
    format!(
        "{name}: {feature} is not in {path} as this design uses it; it keeps its last geometry \
         until the features that use it are given other geometry"
    )
}

/// Adds to the sketch `new` the curves and points of `old` that it no
/// longer has, each curve only with the points it is on; true when any
/// was lost.
fn keep_lost_entities(old: &SketchDef, new: &mut SketchDef) -> bool {
    let ids: BTreeSet<EntityUid> = new.entities.iter().map(|e| e.id).collect();
    let lost: Vec<_> = old
        .entities
        .iter()
        .filter(|e| !ids.contains(&e.id))
        .cloned()
        .collect();
    if lost.is_empty() {
        return false;
    }
    let point = |id: EntityUid, entities: &[crate::sketch::Entity]| {
        entities
            .iter()
            .any(|e| e.id == id && matches!(e.kind, crate::sketch::EntityKind::Point { .. }))
    };
    let (points, curves): (Vec<_>, Vec<_>) = lost
        .into_iter()
        .partition(|e| matches!(e.kind, crate::sketch::EntityKind::Point { .. }));
    new.entities.extend(points);
    for curve in curves {
        if curve.kind.points().iter().all(|p| point(*p, &new.entities)) {
            new.entities.push(curve);
        }
    }
    true
}

/// The record of a linked design without bodies in a copy of its design
/// (Save as a design file, `save_component.rs`): its features as copied.
pub(super) fn copied(
    references: &LinkReferences,
    features: &HashMap<FeatureUid, FeatureUid>,
) -> LinkReferences {
    LinkReferences {
        top: references.top,
        items: references
            .items
            .iter()
            .map(|r| LinkedReference {
                feature: features.get(&r.feature).copied().unwrap_or(r.feature),
                ..r.clone()
            })
            .collect(),
    }
}
