// SPDX-License-Identifier: MIT
//! A feature's direct references to geometry of another component
//! (mitcad#3288, GitHub mitcad/Mitcad#969): a sketch on another
//! component's face, its linked projections, a construction feature's or a
//! modelling feature's linked inputs. Each names the feature whose geometry
//! is used, the occurrence it is used at and the occurrence the using
//! feature's component is seen at, so that the Browser marks both ends on
//! the right occurrences' rows. Only direct references: what uses the
//! referencing feature in turn is not listed, and references within one
//! component are not either.

use crate::assembly::Assembly;
use crate::features::sketch::LinkedReferences;
use crate::features::{FeatureDef, FeatureEntry, SketchPlane};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::links::{OccurrenceLink, OccurrenceLinkExt};
use crate::sketch::ProjectionSource;
use crate::topo::{FaceName, TopoName};

/// One direct reference of a feature to another component's geometry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeometryLink {
    /// The feature whose geometry is used (the feature that made the face,
    /// edge or vertex; the sketch, curve or construction feature).
    pub feature: FeatureUid,
    /// The body the geometry is on, when the reference names it.
    pub body: Option<BodyUid>,
    /// The occurrence path from the root to the used geometry's component
    /// (empty: the root).
    pub source: Vec<OccurrenceUid>,
    /// The occurrence path from the root at which the using feature's
    /// component is seen (empty: the root).
    pub target: Vec<OccurrenceUid>,
}

/// The features a face's name stands for as geometry: the one that made
/// it. Those in its key only tell it apart.
fn face_feature(face: &FaceName) -> FeatureUid {
    face.feature
}

/// The features whose geometry a projection's source is: the features that
/// made the face, the edge's two faces or the vertex's faces; the sketch,
/// the curve feature or the construction feature.
pub(crate) fn source_features(source: &ProjectionSource) -> Vec<FeatureUid> {
    match source {
        ProjectionSource::Topo(TopoName::Face(face)) => vec![face_feature(face)],
        ProjectionSource::Topo(TopoName::Edge(edge)) => {
            edge.faces().iter().map(face_feature).collect()
        }
        ProjectionSource::Topo(TopoName::Vertex(vertex)) => {
            vertex.faces().iter().map(face_feature).collect()
        }
        ProjectionSource::Sketch(entity) => vec![entity.sketch],
        ProjectionSource::Curve(feature) => vec![*feature],
        ProjectionSource::Datum(datum) => datum.feature().into_iter().collect(),
        // An open edge of a surface (mitcad#4138): the faces of its opening.
        ProjectionSource::FreeEdge(free) => free.opening.faces.iter().map(face_feature).collect(),
    }
}

/// The references whose used features the definition names with their
/// links one by one: a planar sketch's plane and projections, a 3D sketch's
/// records, construction and Flex datum links, sketch profiles of other
/// components.
fn exact(def: &FeatureDef) -> Vec<(FeatureUid, Option<BodyUid>, &OccurrenceLink)> {
    let mut out: Vec<(FeatureUid, Option<BodyUid>, &OccurrenceLink)> = Vec::new();
    match def {
        FeatureDef::Sketch(sketch) => {
            if let Some(link) = &sketch.plane_link {
                match &sketch.plane {
                    SketchPlane::Face { face, body, .. }
                    | SketchPlane::Developed { face, body, .. } => {
                        out.push((face_feature(face), *body, link));
                    }
                    SketchPlane::Construction(uid) => out.push((*uid, None, link)),
                    SketchPlane::Xy | SketchPlane::Xz | SketchPlane::Yz => {}
                }
            }
            for projection in &sketch.projections {
                if let Some(link) = &projection.link {
                    out.extend(
                        source_features(&projection.source)
                            .into_iter()
                            .map(|uid| (uid, projection.body, link)),
                    );
                }
            }
        }
        FeatureDef::SpatialSketch(sketch) => {
            out.extend(
                sketch
                    .linked_references()
                    .into_iter()
                    .map(|(uid, link)| (uid, None, link)),
            );
        }
        FeatureDef::ConstructionPlane(p) => {
            out.extend(p.datum_links.iter().map(|(u, l)| (*u, None, l)));
        }
        FeatureDef::ConstructionAxis(a) => {
            out.extend(a.datum_links.iter().map(|(u, l)| (*u, None, l)));
        }
        FeatureDef::ConstructionPoint(p) => {
            out.extend(p.datum_links.iter().map(|(u, l)| (*u, None, l)));
        }
        FeatureDef::Flex(f) => out.extend(f.datum_links.iter().map(|(u, l)| (*u, None, l))),
        // A Curve on Face's ends at what other components hold (mitcad#4183).
        FeatureDef::CurveOnFace(c) => out.extend(c.datum_links.iter().map(|(u, l)| (*u, None, l))),
        _ => {}
    }
    out.extend(
        def.profile_links()
            .into_iter()
            .map(|(uid, link)| (uid, None, link)),
    );
    // Curves of other components a path runs along (mitcad#5438).
    if let Some(links) = def.path_links() {
        out.extend(links.iter().map(|(u, l)| (*u, None, l)));
    }
    out
}

/// The direct references of `entry` to geometry of other components, each
/// once, in the definition's order. `component_of` gives a feature's
/// component (None: no such feature).
pub fn geometry_links(
    entry: &FeatureEntry,
    assembly: &Assembly,
    component_of: &dyn Fn(FeatureUid) -> Option<ComponentUid>,
) -> Vec<GeometryLink> {
    let mut candidates = exact(&entry.def);
    // The other links (a modelling feature's inputs on other components'
    // bodies, keyed by body): the features its references name in the
    // component each leads to.
    let others: Vec<&OccurrenceLink> = crate::policy::feature_links(&entry.def)
        .into_iter()
        .filter(|link| !candidates.iter().any(|(_, _, l)| *l == *link))
        .collect();
    if !others.is_empty() {
        let references = entry.def.info().references().features;
        for link in others {
            candidates.extend(references.iter().map(|feature| (*feature, None, link)));
        }
    }
    let mut out: Vec<GeometryLink> = Vec::new();
    for (feature, body, link) in candidates {
        let Ok(source) = link.source_component(assembly) else {
            continue;
        };
        // Within its own component: no link between components; and the
        // feature must be in the component the link leads to.
        if feature == entry.uid
            || source == entry.component
            || component_of(feature) != Some(source)
        {
            continue;
        }
        let Ok(target) = link.target_path(assembly, entry.component) else {
            continue;
        };
        let found = GeometryLink {
            feature,
            body,
            source: link.source.0.clone(),
            target,
        };
        if !out.contains(&found) {
            out.push(found);
        }
    }
    out
}

impl<K: Kernel> crate::Document<K> {
    /// The direct references of feature `uid` to geometry of other
    /// components (mitcad#3288); empty for none or no such feature.
    pub fn geometry_links(&self, uid: FeatureUid) -> Vec<GeometryLink> {
        let Some(entry) = self.feature(uid) else {
            return Vec::new();
        };
        geometry_links(entry, self.assembly(), &|feature| {
            self.feature(feature).map(|f| f.component)
        })
    }
}
