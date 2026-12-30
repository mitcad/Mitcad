// SPDX-License-Identifier: MIT
//! The parameters behind driven dimensions of linked projections
//! (mitcad#5756, cloud report #2206): a design links a design of common
//! parameters for its sketches (mitcad#3537), projects a circle of one of
//! them with Projection Link on into a sketch of its own and measures it
//! with a driven dimension. Edit Parameters shows, beside that dimension's
//! own name, the name of the parameter that drives the circle in the linked
//! design (`Tube_Diameter`), so that nothing has to be named again here to
//! know which common value it is.
//!
//! The name is found by the geometry, never by the value: the driven
//! dimension's curve, the one active projection that made it (a curve of a
//! linked sketch seen through an occurrence of the linked component, which
//! still follows its source), the linked sketch's feature in the design
//! (the link's record, [`crate::assembly::LinkedReference`]) and the
//! driving dimension of the same measure on that curve there. A curve with
//! no such dimension, or with more than one naming different parameters, a
//! projection whose source is gone or that no longer follows it, Projection
//! Link turned off and a sketch the design no longer has name nothing. The
//! source's dimensions and constraints are not brought in: the linked
//! sketch stays fixed geometry.
//!
//! The design's dimensions are read with it ([`source_dimensions`]: on
//! insert, Update Link, Update All Links, Edit in Place) and kept in the
//! link's record in memory, not in the file: opening this design reads
//! them from the linked file when that file is the revision the link holds
//! ([`Document::read_link_source_dimensions`]), so that a project saved
//! before mitcad#5756 names them too, and a renamed parameter shows its new
//! name once the link takes the file again.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use super::{DocState, Document};
use crate::ParamId;
use crate::assembly::{LinkedReference, SourceDimension, SourceMeasure};
use crate::features::{FeatureDef, SketchDef};
use crate::ids::{ComponentUid, EntityUid, FeatureUid};
use crate::kernel::Kernel;
use crate::sketch::{DimensionKind, Ref};

/// The parameter a driven dimension of a linked projection measures
/// (mitcad#5756): its name in the linked design, and the linked component's
/// name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceParameter {
    pub name: String,
    pub component: String,
}

/// What a dimension measures of one circle or arc, and which; None for
/// any other dimension.
fn measure_of(kind: &DimensionKind) -> Option<(SourceMeasure, EntityUid)> {
    match kind {
        DimensionKind::Radius { curve } => Some((SourceMeasure::Radius, *curve)),
        DimensionKind::Diameter { curve } => Some((SourceMeasure::Diameter, *curve)),
        DimensionKind::ArcLength { arc } => Some((SourceMeasure::ArcLength, *arc)),
        DimensionKind::ArcAngle { arc } => Some((SourceMeasure::ArcAngle, *arc)),
        _ => None,
    }
}

/// The active driving dimensions of `sketch`, a sketch of the linked design
/// `source`, that measure one of its circles or arcs, each with the name of
/// the parameter that drives it (part of reading a linked design,
/// mitcad#5756).
pub(super) fn source_dimensions(source: &DocState, sketch: &SketchDef) -> Vec<SourceDimension> {
    sketch
        .dimensions
        .iter()
        .filter(|d| d.active)
        .filter_map(|d| {
            let id = d.value?;
            let (measure, curve) = measure_of(&d.kind)?;
            let parameter = source.parameters.get(id)?.name().to_owned();
            Some(SourceDimension {
                measure,
                curve,
                parameter,
            })
        })
        .collect()
}

/// The dimensions of each feature the link records of the design `source`
/// as read from its file, in the record's order.
fn record_dimensions(source: &DocState, items: &[LinkedReference]) -> Vec<Vec<SourceDimension>> {
    let sketches: HashMap<FeatureUid, &SketchDef> = source
        .features
        .iter()
        .filter_map(|f| match &f.def {
            FeatureDef::Sketch(def) => Some((f.uid, def)),
            _ => None,
        })
        .collect();
    items
        .iter()
        .map(|item| match sketches.get(&item.source) {
            Some(def) => source_dimensions(source, def),
            None => Vec::new(),
        })
        .collect()
}

impl<K: Kernel> Document<K> {
    /// The parameters of linked designs that the driven dimensions of this
    /// design's linked projections measure (mitcad#5756), by the driven
    /// dimension's reference parameter: what the `parameters` query gives
    /// as `source_parameter` and `source_component`. Only those found
    /// without doubt (see the module's text).
    pub fn linked_source_parameters(&self) -> HashMap<ParamId, SourceParameter> {
        let state = &self.state;
        // Each feature of a linked design's component, with its record.
        let mut linked: HashMap<FeatureUid, (ComponentUid, &LinkedReference)> = HashMap::new();
        for c in &state.assembly.components {
            let Some(references) = c.link.as_ref().and_then(|l| l.references.as_ref()) else {
                continue;
            };
            for item in references.items.iter().filter(|i| !i.dimensions.is_empty()) {
                linked.insert(item.feature, (c.uid, item));
            }
        }
        let mut found = HashMap::new();
        if linked.is_empty() {
            return found;
        }
        for f in &state.features {
            let FeatureDef::Sketch(def) = &f.def else {
                continue;
            };
            if !def.projections.iter().any(|p| p.link.is_some()) {
                continue;
            }
            for d in def.dimensions.iter().filter(|d| d.is_driven() && d.active) {
                let Some(id) = d.reference else {
                    continue;
                };
                let Some((measure, curve)) = measure_of(&d.kind) else {
                    continue;
                };
                if let Some(source) = self.projected_source(f.uid, def, measure, curve, &linked) {
                    found.insert(id, source);
                }
            }
        }
        found
    }

    /// The parameter behind `measure` of the curve `curve` of the sketch
    /// `sketch` (`def`), when the curve is a linked projection of a curve of
    /// a linked design's sketch that one driving dimension of that measure
    /// drives there.
    fn projected_source(
        &self,
        sketch: FeatureUid,
        def: &SketchDef,
        measure: SourceMeasure,
        curve: EntityUid,
        linked: &HashMap<FeatureUid, (ComponentUid, &LinkedReference)>,
    ) -> Option<SourceParameter> {
        // The one active projection that made the curve; Projection Link
        // off moves it to `unlinked_projections`.
        let mut making = def
            .projections
            .iter()
            .enumerate()
            .filter(|(_, p)| p.entities.contains(&Ref::Curve(curve)));
        let (index, projection) = making.next()?;
        if making.next().is_some() || projection.section {
            return None;
        }
        // Its one curve, made from one curve of a sketch.
        let curves = projection
            .entities
            .iter()
            .filter(|r| matches!(r, Ref::Curve(_)))
            .count();
        let source = projection.source.sketch()?;
        let Ref::Curve(source_curve) = source.entity else {
            return None;
        };
        if curves != 1 {
            return None;
        }
        // Following its source at the last evaluation: not one whose source
        // is gone or that keeps its last geometry.
        let output = self.sketch_output(sketch)?;
        let stale = output.follow.iter().any(|r| {
            r.projection == index
                && (r.lost || r.kept || r.unfollowed.contains(&curve) || r.stale.contains(&curve))
        });
        if stale {
            return None;
        }
        // Seen through an occurrence of the linked component that holds the
        // sketch.
        let (component, record) = linked.get(&source.sketch)?;
        let occurrence = projection.link.as_ref()?.source.0.last().copied()?;
        let seen = self.state.assembly.occurrence(occurrence)?.component;
        if seen != *component || self.state.entry(source.sketch)?.component != *component {
            return None;
        }
        // One parameter drives that measure of the curve there.
        let names: BTreeSet<&str> = record
            .dimensions
            .iter()
            .filter(|s| s.measure == measure && s.curve == source_curve)
            .map(|s| s.parameter.as_str())
            .collect();
        let mut names = names.into_iter();
        let name = names.next()?;
        if names.next().is_some() {
            return None;
        }
        Some(SourceParameter {
            name: name.to_owned(),
            component: self.state.assembly.name(*component),
        })
    }

    /// The dimensions of the linked designs' sketches read from their
    /// unchanged files (part of opening the design, mitcad#5756): the links
    /// in `taken` took their files already. A file that cannot be read, or
    /// that is no longer the revision the link holds, leaves its record as
    /// it is.
    pub(super) fn read_link_source_dimensions(
        &mut self,
        base: Option<&Path>,
        taken: &[ComponentUid],
    ) {
        let links: Vec<(ComponentUid, String, String, usize)> = self
            .state
            .assembly
            .components
            .iter()
            .filter(|c| !taken.contains(&c.uid) && c.library.is_none())
            .filter_map(|c| {
                let link = c.link.as_ref()?;
                let references = link.references.as_ref()?;
                (link.board.is_none() && !references.items.is_empty()).then(|| {
                    (
                        c.uid,
                        link.path.clone(),
                        link.digest.clone(),
                        references.items.len(),
                    )
                })
            })
            .collect();
        for (component, path, digest, count) in links {
            let Ok(resolved) = super::components::followed_link(&path, base) else {
                continue;
            };
            let Ok(text) = std::fs::read_to_string(&resolved) else {
                continue;
            };
            if super::design_digest::digest_now(&digest, &text) != digest {
                continue;
            }
            let Ok((source, _)) = crate::file::load_state_at(&text, &resolved) else {
                continue;
            };
            let Some(references) = self
                .state
                .assembly
                .component_mut(component)
                .and_then(|c| c.link.as_mut())
                .and_then(|l| l.references.as_mut())
            else {
                continue;
            };
            if references.items.len() != count {
                continue;
            }
            // A feature the design no longer has names nothing.
            let read = record_dimensions(&source, &references.items);
            for (item, dimensions) in references.items.iter_mut().zip(read) {
                item.dimensions = dimensions;
            }
        }
    }
}
