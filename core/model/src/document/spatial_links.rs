// SPDX-License-Identifier: MIT
//! A 3D sketch's links to geometry of other components (mitcad#6459) when
//! its component is saved as a design of its own or its design is edited in
//! place (`save_component.rs`), and those of a reference of faces or edges.
//! What is outside goes, and the sketch stays where it is now:
//!
//! - its plane becomes a fixed frame, and the projections one converted
//!   from a planar sketch keeps become fixed curves, as a planar sketch's;
//! - a point attached to a source outside is fixed where it is
//!   ([`SpatialConstraintKind::Fix`]);
//! - a reference curve of a source outside follows a kept curve: a detached
//!   Reference Edges of the component, right before the sketch, that holds
//!   the curve where the sketch had it;
//! - the faces its points lie on and its Symmetric and On Plane relations
//!   take are read from a frozen copy of their body
//!   ([`take_outside_faces`]), as other features' bodies are.
//!
//! The other operations carry the links as they carry every feature's
//! ([`FeatureDef::links_mut`]); a copy renames the sources' names
//! (`copy.rs`).

use std::sync::Arc;

use super::save_component::{CutKind, CutReference, note, note_left_out};
use super::{DocState, Document, ModelError, invalid};
use crate::features::reference_geometry::{
    DetachedEdges, ReferenceEdgesDef, ReferenceSource, detached_def,
};
use crate::features::spatial_sketch::{
    SpatialConstraintKind, SpatialCurveKind, SpatialPlaneRef, SpatialSketchDef, SpatialSource,
    component_reference_curve,
};
use crate::features::{FeatureDef, FeatureEntry, FrameDef, SketchPlane};
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::links::OccurrenceLink;
use crate::sweeps::PathCurve;

/// Why something outside could not be frozen, for the person saving.
const NO_RESULT: &str = "the 3D sketch has no result to freeze";
const NOT_KEPT: &str = "a kept curve cannot hold it";
const TWO_PLACES: &str = "the sketch takes faces of that body in two places";

/// Takes the links of the faces outside out of a 3D sketch, and adds their
/// bodies to `bodies`: the sketch reads them from the bodies' frozen copies.
/// A body has one copy, so faces of one seen in a second place stay linked
/// ([`Document::freeze_spatial_sketch`] lets them go).
pub(super) fn take_outside_faces(
    sketch: &mut SpatialSketchDef,
    outside: &dyn Fn(&OccurrenceLink) -> bool,
    bodies: &mut Vec<(BodyUid, OccurrenceLink)>,
) {
    for source in sketch.sources_mut() {
        let SpatialSource::Face { body, link, .. } = source else {
            continue;
        };
        let Some(seen) = link.clone().filter(|l| outside(l)) else {
            continue;
        };
        match bodies.iter().find(|(b, _)| b == body) {
            Some((_, taken)) if *taken != seen => continue,
            Some(_) => {}
            None => bodies.push((*body, seen)),
        }
        *link = None;
    }
}

/// The source of a relation: an attachment's, an On Face relation's or the
/// face it takes as a plane.
fn relation_source(kind: &SpatialConstraintKind) -> Option<&SpatialSource> {
    match kind {
        SpatialConstraintKind::Attach { source, .. }
        | SpatialConstraintKind::OnFace { source, .. } => Some(source),
        kind => match kind.plane() {
            Some(SpatialPlaneRef::Face(source)) => Some(source),
            _ => None,
        },
    }
}

impl<K: Kernel> Document<K> {
    /// Freezes what is left outside of the 3D sketch `entry` in `sketch`,
    /// its definition after [`take_outside_faces`] (see the module), each
    /// noted in `references`. The kept curves are added to `state`.
    pub(super) fn freeze_spatial_sketch(
        &self,
        state: &mut DocState,
        entry: &FeatureEntry,
        sketch: &mut SpatialSketchDef,
        outside: &dyn Fn(&OccurrenceLink) -> bool,
        references: &mut Vec<CutReference>,
    ) -> Result<(), ModelError> {
        let FeatureDef::SpatialSketch(stored) = &entry.def else {
            return Ok(());
        };
        let of_projection = |link: &Option<OccurrenceLink>| link.as_ref().is_some_and(outside);
        if !entry.def.links().iter().any(|link| outside(link.link)) {
            return Ok(());
        }
        let assembly = &self.state.assembly;
        let target = |link: &OccurrenceLink| assembly.path_name(&link.source.0);
        let output = self
            .spatial_sketch(entry.uid)
            .filter(|output| output.is_solved());
        // Where it solved: what is fixed below stays there.
        if let Some(solved) = output.and_then(|o| o.solved.as_ref()) {
            sketch.store_solved(solved);
        }
        if let Some(link) = stored.planar.plane_link.as_ref().filter(|l| outside(l)) {
            // Before its placement on the plane, which it keeps.
            let base = match self.sketch_output(entry.uid) {
                Some(planar) => Some(planar.base),
                None if stored.planar.placement.is_none() => output.and_then(|o| o.frame),
                None => None,
            };
            if let Some(base) = &base {
                sketch.support = SketchPlane::Xy;
                sketch.planar.plane_link = None;
                // The fixed frame lies at the origin chosen on the plane
                // (mitcad#6467): kept, it would move the sketch again.
                sketch.planar.origin = None;
                sketch.frame = Some(Box::new(FrameDef {
                    origin: base.origin,
                    x_axis: base.x_axis,
                    y_axis: base.y_axis,
                }));
            }
            note(
                references,
                entry,
                CutKind::SketchPlane,
                target(link),
                base.is_some(),
            );
        }
        // Their entities are held in the plane where they are.
        for projection in &stored.planar.projections {
            if let Some(link) = projection.link.as_ref().filter(|l| outside(l)) {
                note(references, entry, CutKind::Projection, target(link), true);
            }
        }
        sketch
            .planar
            .projections
            .retain(|projection| !of_projection(&projection.link));
        for mut constraint in std::mem::take(&mut sketch.constraints) {
            let link = relation_source(&constraint.kind)
                .and_then(SpatialSource::link)
                .filter(|l| outside(l))
                .cloned();
            let Some(link) = link else {
                sketch.constraints.push(constraint);
                continue;
            };
            let (left, place) = match &constraint.kind {
                SpatialConstraintKind::Attach { point, .. } => (
                    NO_RESULT,
                    output
                        .and_then(|o| o.local_point(*point))
                        .map(|at| (*point, at)),
                ),
                // Of a body whose frozen copy is another place's.
                _ => (TWO_PLACES, None),
            };
            if let Some((point, at)) = place {
                constraint.kind = SpatialConstraintKind::Fix { point, at };
                sketch.constraints.push(constraint);
                note(references, entry, CutKind::Point, target(&link), true);
            } else {
                note_left_out(references, entry, CutKind::Point, target(&link), Some(left));
            }
        }
        for curve in &mut sketch.curves {
            let SpatialCurveKind::Reference { source, projected } = &mut curve.kind else {
                continue;
            };
            let Some(link) = source.link().filter(|l| outside(l)).cloned() else {
                continue;
            };
            let kept = output
                .and_then(|o| {
                    component_reference_curve(o.frame.as_ref()?, o.references.get(&curve.id)?)
                })
                .ok_or(NO_RESULT)
                .and_then(|curve| {
                    let name = String::new();
                    DetachedEdges::of(&[PathCurve { name, curve }]).map_err(|_| NOT_KEPT)
                });
            let left = match kept {
                Ok(kept) => {
                    let feature = state.new_uid();
                    let def = FeatureDef::ReferenceEdges(ReferenceEdgesDef {
                        detached: Some(kept),
                        ..ReferenceEdgesDef::new(Vec::new())
                    });
                    let position = state
                        .position(entry.uid)
                        .ok_or_else(|| invalid(format!("{} is gone", entry.name)))?;
                    let made = FeatureEntry {
                        uid: feature,
                        name: state.default_name(def.base_name()),
                        suppressed: false,
                        component: entry.component,
                        def,
                    };
                    state.features.insert(position, Arc::new(made));
                    if position <= state.marker {
                        state.marker += 1;
                    }
                    // The kept curve is the one it had, projected already.
                    *source = SpatialSource::Curve {
                        feature,
                        at: None,
                        link: None,
                    };
                    *projected = false;
                    None
                }
                Err(why) => Some(why),
            };
            note_left_out(references, entry, CutKind::Projection, target(&link), left);
        }
        Ok(())
    }

    /// Freezes a reference of faces or edges outside (`def`, the definition
    /// of `entry`): it keeps the shape it has, as Detach from Source does,
    /// and forgets the sources outside, which it could not be linked to
    /// again there. One without a result is listed as left out.
    pub(super) fn freeze_reference(
        &self,
        entry: &FeatureEntry,
        def: &mut FeatureDef,
        outside: &dyn Fn(&OccurrenceLink) -> bool,
        references: &mut Vec<CutReference>,
    ) {
        let read: Vec<OccurrenceLink> = def
            .links()
            .into_iter()
            .filter(|link| link.is_read() && outside(link.link))
            .map(|link| link.link.clone())
            .collect();
        if !read.is_empty() {
            let result = self
                .feature_result(entry.uid)
                .filter(|result| result.status.is_ok());
            let shape = result.and_then(|result| result.shape_set(BodyUid::new(entry.uid, 0)));
            let curve = result
                .and_then(|result| result.output.as_ref())
                .and_then(|output| output.extras.curve.as_deref())
                .map(Vec::as_slice);
            let kept = detached_def(def, self.kernel(), shape, curve);
            for link in &read {
                let target = self.state.assembly.path_name(&link.source.0);
                note(references, entry, CutKind::Body, target, kept.is_ok());
            }
            match kept {
                Ok(kept) => *def = kept,
                Err(_) => return,
            }
        }
        let inside = |source: &ReferenceSource| !source.link.as_ref().is_some_and(outside);
        match def {
            FeatureDef::ReferenceFaces(faces) => faces.sources.retain(inside),
            FeatureDef::ReferenceEdges(edges) => edges.sources.retain(inside),
            _ => {}
        }
    }
}
