// SPDX-License-Identifier: MIT
//! Reference Faces and Reference Edges (mitcad#3200, GitHub
//! mitcad/Mitcad#716): faces or an edge chain of bodies of the design,
//! also of bodies of other components, reused as 3D geometry of the
//! feature's component, linked to their sources.
//!
//! - **Reference Faces** (`reference_faces`): faces of one or more bodies,
//!   of one or more components, copied in place as one new surface body
//!   (`<F>.b0`), the user names in the Browser. Each source's faces are
//!   copied as Offset Surface copies them at 0 ([`Kernel::offset_surface`])
//!   and moved into the feature's coordinates by the source's link, as a
//!   Derive's copies are ([`OccurrenceLink`]); source j's faces are named
//!   `<F>:inst<j+1>(<F>:offset(<face>))`. The copies of several sources
//!   stay separate faces of one body ([`Kernel::compound`]): faces of two
//!   bodies that touch are never sewn into a solid.
//!
//!   Since mitcad#3360 (the UI's Reference Geometry) a source may instead
//!   be a body taken whole (`whole`: its solids or surfaces, copied as
//!   they are, faces `<F>:inst<j+1>(<face>)`) or hold edges beside or
//!   instead of faces: each edge copied as a free curve of the body
//!   ([`Kernel::edge_copies`]), apart from the others. All of them, of
//!   every source, are one body, a compound that is never sewn or fused:
//!   whole solids, surfaces, faces and curves side by side, also a body of
//!   curves only. The body is named in the Browser and exported with that
//!   name to STEP, IGES and BRep, its curves included.
//!
//!   Since mitcad#3441 each curve has a name of its own, so later features
//!   pick it (a sweep path, Project, a selection set): a free curve bounds
//!   no face, so its edge name is the pair of its own name
//!   ([`curve_edge`]), `E{<F>:inst<j+1>(<F>:curve(<edge>))|…}` for the
//!   copy of source j's `<edge>`, named after the edge as the source lists
//!   it, so the name stays while the source is edited and the design is
//!   saved and reopened.
//! - **Reference Edges** (`reference_edges`): edges of one or more bodies
//!   joined end to end into one chain, the feature's 3D curve
//!   ([`Extras::curve`]), as an Intersection Curve's: paths, loft
//!   rails, Project and Intersect take it, `{"feature": "F5"}`; its pieces
//!   are named `<F>:curve1`, `<F>:curve2`, ... in order along it.
//!
//! Linked (the default), the reference reads its sources at its point of
//! the timeline, so it follows their edits and their occurrences' moves.
//! Detached (`detached`, written by the `detach_reference` command), it
//! keeps the shape it had then: the surface body's B-rep data with its
//! faces' names and, since mitcad#3475, its curves' own names (so the
//! features that use its faces or curves keep them), or the
//! chain's curves; its sources are kept for `link_reference`, which links
//! it again, but not read, and a detached reference refers to nothing (its
//! sources may be deleted). A source that cannot be read (its body, face,
//! edge or occurrence gone) fails the feature with what to select again.

use std::marker::PhantomData;

use serde::{Deserialize, Serialize};

use super::base::Brep;
use super::face_refs::{add_faces, kernel_error};
use super::geom_ref::FixedCurve;
use super::mapping::map_params;
use super::path::{chain, edge_curves_of};
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, Extras, FeatureInfo,
    FeatureOutput, References,
};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::links::OccurrenceLink;
use crate::notice::FeatureError;
use crate::parameters::ParamId;
use crate::sweeps::PathCurve;
use crate::topo::{EdgeName, FaceName, REPLACED_ROLE, RoleKey};
use crate::transform::{Instance, Transform};

/// Faces or edges of one body, which the reference reads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReferenceSource {
    pub body: BodyUid,
    /// Where a body of another component and the feature's component are
    /// seen (a Derive's link); none for a body of the feature's own
    /// component.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<OccurrenceLink>,
    /// The body taken whole, its solids or surfaces as they are (a
    /// Reference Faces only, mitcad#3360); then without faces and edges.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub whole: bool,
    /// The faces (Reference Faces).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<FaceName>,
    /// The edges (Reference Edges; of a Reference Faces since mitcad#3360,
    /// each a free curve of its body).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<EdgeName>,
}

impl ReferenceSource {
    /// Whether Replace Component marked some of its faces or edges
    /// (mitcad#7250): marked ones go to one body of the replacement, also
    /// those of two bodies.
    fn is_marked(&self) -> bool {
        let marked = |face: &FaceName| face.role == REPLACED_ROLE;
        self.faces.iter().any(marked) || self.edges.iter().any(|e| e.faces().iter().any(marked))
    }
}

/// A detached Reference Faces' body as it was when detached.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DetachedFaces {
    /// Its B-rep data, in the feature's component's coordinates: its
    /// solids, faces and free curves (mitcad#3360).
    pub brep: Brep,
    /// Its faces' names in the kernel's face order: the body keeps them.
    /// Empty for a body of curves only.
    pub faces: Vec<FaceName>,
    /// Its free curves' own names ([`curve_copy`] in its source's
    /// instance) in the kernel's order of them
    /// ([`Kernel::free_curve_names`], mitcad#3475): the body keeps them,
    /// so a sweep path or a projection on a curve still finds it after
    /// Detach from Source. `None` for a curve without one. Empty for a
    /// body without curves and in files written before mitcad#3475 (the
    /// curves then come back without names).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub curves: Vec<Option<FaceName>>,
}

/// A detached Reference Edges' chain as it was when detached.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DetachedEdges {
    /// Its pieces in order along it, in the feature's component's
    /// coordinates.
    pub curves: Vec<FixedCurve>,
}

/// Has no values; `P` only matches the other feature types.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReferenceFacesDef<P = ParamId> {
    /// The bodies and their faces, in order.
    pub sources: Vec<ReferenceSource>,
    /// The kept shape of a detached reference; none while it is linked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detached: Option<DetachedFaces>,
    #[serde(skip)]
    pub values: PhantomData<P>,
}

impl<P> ReferenceFacesDef<P> {
    pub const TYPE: &'static str = "reference_faces";
    pub const BASE_NAME: &'static str = "ReferenceFaces";

    pub fn new(sources: Vec<ReferenceSource>) -> Self {
        Self {
            sources,
            detached: None,
            values: PhantomData,
        }
    }

    map_params! {
        ReferenceFacesDef {
            sources: clone,
            detached: clone,
            values: phantom,
        }
    }
}

/// Has no values; `P` only matches the other feature types.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReferenceEdgesDef<P = ParamId> {
    /// The bodies and their edges, joined into one chain.
    pub sources: Vec<ReferenceSource>,
    /// The kept curve of a detached reference; none while it is linked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detached: Option<DetachedEdges>,
    #[serde(skip)]
    pub values: PhantomData<P>,
}

impl<P> ReferenceEdgesDef<P> {
    pub const TYPE: &'static str = "reference_edges";
    pub const BASE_NAME: &'static str = "ReferenceEdges";

    pub fn new(sources: Vec<ReferenceSource>) -> Self {
        Self {
            sources,
            detached: None,
            values: PhantomData,
        }
    }

    map_params! {
        ReferenceEdgesDef {
            sources: clone,
            detached: clone,
            values: phantom,
        }
    }
}

/// What a source holds: its faces or its edges.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Faces,
    Edges,
}

/// The features a linked reference refers to: its bodies' and the
/// features its faces and edges name. A detached one refers to none.
fn source_references(sources: &[ReferenceSource], linked: bool) -> References {
    let mut references = References::default();
    if !linked {
        return references;
    }
    for source in sources {
        references.body(source.body);
        add_faces(&mut references, &source.faces);
        references.edges(&source.edges);
    }
    references
}

/// The sources of a linked reference: at least one, each with what its kind
/// takes and nothing else (a Reference Faces' source the whole body, or
/// faces, edges or both of it, mitcad#3360), a body listed with the same
/// link once, every face or edge once.
fn check_sources(
    ctx: &CheckContext<'_>,
    sources: &[ReferenceSource],
    kind: Kind,
) -> Result<(), String> {
    if sources.is_empty() {
        return Err(match kind {
            Kind::Faces => {
                FeatureError::new("nothing is selected: select bodies, faces or edges").text()
            }
            Kind::Edges => FeatureError::new("no edges selected").text(),
        });
    }
    for (i, source) in sources.iter().enumerate() {
        let detail = |what: &str| format!("source {i} (body {}): {what}", source.body);
        ctx.body(source.body).map_err(|e| {
            match kind {
                Kind::Faces => FeatureError::new(
                    "the source body of this reference is no longer in the design: edit the \
                     reference and select its geometry again",
                ),
                Kind::Edges => FeatureError::new(
                    "the source body of this reference is no longer in the design: edit the \
                     reference and select the edges again",
                ),
            }
            .with_detail(detail(&e))
            .text()
        })?;
        match kind {
            Kind::Faces
                if source.whole && !(source.faces.is_empty() && source.edges.is_empty()) =>
            {
                return Err(FeatureError::new(
                    "a body this reference takes whole needs no faces or edges of it selected \
                     as well",
                )
                .with_detail(detail("the whole body, or faces and edges of it"))
                .text());
            }
            Kind::Faces if !source.whole && source.faces.is_empty() && source.edges.is_empty() => {
                return Err(FeatureError::new(
                    "each body this reference lists needs the whole body, or faces or edges of \
                     it, selected",
                )
                .with_detail(detail("the whole body, faces or edges"))
                .text());
            }
            Kind::Edges if source.whole || source.edges.is_empty() || !source.faces.is_empty() => {
                return Err(FeatureError::new(
                    "a reference of edges takes edges of each body it lists, and no faces",
                )
                .with_detail(detail("edges of the body and no faces"))
                .text());
            }
            _ => {}
        }
        if !source.is_marked()
            && sources[..i]
                .iter()
                .any(|s| s.body == source.body && s.link == source.link && !s.is_marked())
        {
            return Err(FeatureError::new("a body is listed more than once")
                .with_detail(detail("listed more than once"))
                .text());
        }
        for (k, face) in source.faces.iter().enumerate() {
            if source.faces[..k].contains(face) {
                return Err(FeatureError::new("a face is listed more than once")
                    .with_detail(detail(&format!("face {face} listed more than once")))
                    .text());
            }
        }
        for (k, edge) in source.edges.iter().enumerate() {
            if source.edges[..k].contains(edge) {
                return Err(FeatureError::new("an edge is listed more than once")
                    .with_detail(detail(&format!("edge {edge} listed more than once")))
                    .text());
            }
        }
    }
    Ok(())
}

/// A failure of a linked source, saying what to select again; `inner` is
/// what the evaluation said (its agents' text goes into the detail).
fn lost(error: FeatureError, source: &ReferenceSource, inner: &str) -> String {
    let inner = FeatureError::from_text(inner);
    let link = match &source.link {
        Some(link) if !link.source.is_empty() => format!(" in {}", link.source),
        _ => String::new(),
    };
    error
        .with_detail(format!(
            "source body {}{link}: {}",
            source.body,
            inner.agent_text()
        ))
        .text()
}

/// A source's body as the reference reads it, and the transform from its
/// component into the feature's (the identity for its own component).
fn source_body<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    source: &ReferenceSource,
    kind: Kind,
) -> Result<(K::Shape, Transform), String> {
    let (component, transform) = match &source.link {
        Some(link) => ctx.linked(link).map_err(|e| {
            lost(
                FeatureError::new(
                    "the occurrence that placed the source of this reference is gone: edit the \
                     reference and select its geometry again where it is placed now",
                ),
                source,
                &e,
            )
        })?,
        None => (ctx.component(), Transform::IDENTITY),
    };
    let shape = ctx.body_in(component, source.body).map_err(|e| {
        let error = match kind {
            Kind::Faces => FeatureError::new(
                "the source body of this reference is not in the design at its point of the \
                 timeline: edit the reference and select its geometry again",
            ),
            Kind::Edges => FeatureError::new(
                "the source body of this reference is not in the design at its point of the \
                 timeline: edit the reference and select the edges again",
            ),
        };
        lost(error, source, &e)
    })?;
    Ok((shape, transform))
}

/// What an edge of a source that cannot be copied says.
fn edge_lost() -> FeatureError {
    FeatureError::new(
        "an edge this reference copies can no longer be found on its source body: edit the \
         reference and select its edges again",
    )
}

/// The own name of the free curve a Reference Faces `feature` copies from
/// a source's `edge` (mitcad#3441): `<F>:curve(<edge>)`, wrapped as the
/// source's faces are by its instance, `<F>:inst<j+1>(<F>:curve(<edge>))`.
/// The curve's edge name is the pair of it ([`curve_edge`]).
pub fn curve_copy(feature: FeatureUid, edge: &EdgeName) -> FaceName {
    FaceName::new(
        feature,
        CURVE_ROLE,
        Some(RoleKey::Edge(Box::new(edge.clone()))),
    )
}

/// The role of [`curve_copy`].
pub const CURVE_ROLE: &str = "curve";

/// The edge name of the free curve of source `source` (0-based) of the
/// Reference Faces `feature` copied from `edge` (mitcad#3441):
/// `E{<curve>|<curve>}`, the curve being [`curve_copy`] in the source's
/// instance. A free curve bounds no face, so the pair is of its own name.
pub fn curve_edge(feature: FeatureUid, source: usize, edge: &EdgeName) -> EdgeName {
    let curve = Instance::new(feature, source as u32 + 1).face(curve_copy(feature, edge));
    EdgeName::new(curve.clone(), curve)
}

/// The shapes `shapes` as one: the shape itself when there is one, else
/// their compound (never sewn or fused).
fn one_of<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    mut shapes: Vec<K::Shape>,
) -> Result<K::Shape, String> {
    match shapes.len() {
        1 => Ok(shapes.pop().expect("one shape")),
        _ => ctx.kernel.compound(&shapes).map_err(kernel_error),
    }
}

/// The linked collection: of each source the body whole, or its faces
/// copied in place and its edges copied as free curves (mitcad#3360),
/// moved into the feature's coordinates, all of them one body without
/// sewing.
fn linked_faces<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    sources: &[ReferenceSource],
) -> Result<K::Shape, String> {
    let mut copies = Vec::with_capacity(sources.len());
    for (j, source) in sources.iter().enumerate() {
        let (shape, transform) = source_body(ctx, source, Kind::Faces)?;
        ctx.require_surfaces(source.body, &shape)?;
        let mut picked = Vec::with_capacity(2);
        if source.whole {
            // Its solids or surfaces as they are; the move below copies it.
            picked.push(shape.clone());
        }
        if !source.faces.is_empty() {
            let faces = ctx
                .faces_on(source.body, &shape, &source.faces)
                .map_err(|e| {
                    lost(
                        FeatureError::new(
                            "a face this reference copies can no longer be found on its source \
                             body: edit the reference and select its faces again",
                        ),
                        source,
                        &e,
                    )
                })?;
            picked.push(
                ctx.kernel
                    .offset_surface(ctx.uid, &shape, &faces, 0.0, false)
                    .map_err(kernel_error)?,
            );
        }
        if !source.edges.is_empty() {
            let edges = ctx
                .edges_on(source.body, &shape, &source.edges)
                .map_err(|e| lost(edge_lost(), source, &e))?;
            // Each copy named after the edge as the source lists it, also
            // where the source renamed it (mitcad#3441).
            let curves: Vec<FaceName> = source
                .edges
                .iter()
                .map(|edge| curve_copy(ctx.uid, edge))
                .collect();
            picked.push(
                ctx.kernel
                    .edge_copies(&shape, &edges, &curves)
                    .map_err(|e| lost(edge_lost(), source, &kernel_error(e)))?,
            );
        }
        let copy = one_of(ctx, picked)?;
        let instance = Instance::new(ctx.uid, j as u32 + 1);
        copies.push(
            ctx.kernel
                .transform_shape(&copy, &transform, Some(instance))
                .map_err(kernel_error)?,
        );
    }
    one_of(ctx, copies)
}

/// The linked edges joined into one chain, in the feature's coordinates.
fn linked_edges<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    sources: &[ReferenceSource],
) -> Result<Vec<PathCurve>, String> {
    let mut pieces = Vec::new();
    for source in sources {
        let (shape, transform) = source_body(ctx, source, Kind::Edges)?;
        let curves = edge_curves_of(ctx, source.body, &shape, &source.edges)
            .map_err(|e| lost(edge_lost(), source, &e))?;
        let moved = source.link.is_some();
        pieces.extend(curves.into_iter().map(|piece| PathCurve {
            curve: if moved {
                crate::sketch::project::transform_curve(&transform, &piece.curve)
            } else {
                piece.curve
            },
            name: piece.name,
        }));
    }
    chain(pieces).map_err(|e| {
        FeatureError::new(
            "the edges do not join end to end into one chain: edit the reference and select \
             edges that follow one another",
        )
        .with_detail(e)
        .text()
    })
}

/// The pieces named `<F>:curve<k>` in order along the chain.
fn named(uid: FeatureUid, pieces: Vec<crate::kernel::Curve3>) -> Vec<PathCurve> {
    pieces
        .into_iter()
        .enumerate()
        .map(|(i, curve)| PathCurve {
            name: format!("{uid}:curve{}", i + 1),
            curve,
        })
        .collect()
}

impl DetachedFaces {
    /// The kept form of a Reference Faces' surface body.
    pub fn of<K: Kernel>(kernel: &K, shape: &K::Shape) -> Result<Self, String> {
        let data = kernel.brep_data(shape).map_err(kernel_error)?;
        let mut faces = Vec::new();
        for info in kernel.faces(shape).map_err(kernel_error)? {
            let name = info
                .names
                .first()
                .and_then(|name| name.parse::<FaceName>().ok())
                .ok_or_else(|| {
                    FeatureError::new("a face of the reference has no name to keep").text()
                })?;
            faces.push(name);
        }
        // The curves' own names too (mitcad#3475); none kept when no curve
        // has one.
        let mut curves = kernel.free_curve_names(shape).map_err(kernel_error)?;
        if curves.iter().all(Option::is_none) {
            curves.clear();
        }
        Ok(Self {
            brep: Brep::new(data),
            faces,
            curves,
        })
    }

    /// The kept body, its faces named as they were.
    fn shape<K: Kernel>(&self, ctx: &mut EvalContext<'_, K>) -> Result<K::Shape, String> {
        let data = self.brep.data().ok_or_else(|| {
            FeatureError::new("the kept shape of this detached reference is missing from the file")
                .with_detail(format!("B-rep data {} is not loaded", self.brep.sha256()))
                .text()
        })?;
        let (shape, count) = ctx
            .kernel
            .import_brep(ctx.uid, data, 0)
            .map_err(kernel_error)?;
        if count as usize != self.faces.len() {
            return Err(FeatureError::new(
                "the kept shape of this detached reference does not match its face names",
            )
            .with_detail(format!(
                "{count} faces in the data, {} names",
                self.faces.len()
            ))
            .text());
        }
        // A body of curves only (mitcad#3360) has no faces to name.
        let shape = if self.faces.is_empty() {
            shape
        } else {
            let renames: Vec<(FaceName, FaceName)> = self
                .faces
                .iter()
                .zip(0u32..)
                .map(|(name, j)| {
                    (
                        FaceName::new(ctx.uid, "import", Some(RoleKey::Index(j))),
                        name.clone(),
                    )
                })
                .collect();
            ctx.kernel
                .rename_faces(&shape, "", &renames)
                .map_err(kernel_error)?
        };
        // Its curves named as they were (mitcad#3475), so the features that
        // picked one keep it.
        if self.curves.is_empty() {
            return Ok(shape);
        }
        ctx.kernel
            .with_free_curve_names(&shape, &self.curves)
            .map_err(|e| {
                FeatureError::new(
                    "the kept shape of this detached reference does not match its curve names",
                )
                .with_detail(kernel_error(e))
                .text()
            })
    }
}

impl DetachedEdges {
    /// The kept form of a Reference Edges' chain.
    pub fn of(curve: &[PathCurve]) -> Result<Self, String> {
        let curves = curve
            .iter()
            .map(|piece| FixedCurve::of(&piece.curve))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| {
                FeatureError::new("a piece of the reference's curve cannot be kept as it is")
                    .with_detail("a helix or a point among the pieces")
                    .text()
            })?;
        Ok(Self { curves })
    }
}

impl FeatureInfo for ReferenceFacesDef {
    fn references(&self) -> References {
        source_references(&self.sources, self.detached.is_none())
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        match &self.detached {
            // Its sources are only kept for linking it again; a kept body
            // of curves only has no faces (mitcad#3360).
            Some(_) => Ok(()),
            None => check_sources(ctx, &self.sources, Kind::Faces),
        }
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for ReferenceFacesDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let shape = match &self.detached {
            Some(detached) => detached.shape(ctx)?,
            None => linked_faces(ctx, &self.sources)?,
        };
        let mut output = FeatureOutput::default();
        output.changes.push(BodyChange::Set(ctx.new_body(), shape));
        Ok(output)
    }
}

impl FeatureInfo for ReferenceEdgesDef {
    fn references(&self) -> References {
        source_references(&self.sources, self.detached.is_none())
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        match &self.detached {
            Some(detached) if detached.curves.is_empty() => {
                Err(FeatureError::new("the kept curve of this detached reference is empty").text())
            }
            Some(_) => Ok(()),
            None => check_sources(ctx, &self.sources, Kind::Edges),
        }
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        // Not stored: its curve is made again.
        false
    }
}

impl<K: Kernel> Evaluate<K> for ReferenceEdgesDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let curves = match &self.detached {
            Some(detached) => detached.curves.iter().map(FixedCurve::curve).collect(),
            None => linked_edges(ctx, &self.sources)?
                .into_iter()
                .map(|piece| piece.curve)
                .collect(),
        };
        Ok(FeatureOutput {
            extras: Extras::of_curve(named(ctx.uid, curves)),
            ..FeatureOutput::default()
        })
    }
}

/// The definition with its kept shape: `shape` the reference's surface
/// body or `curve` its chain as its result has them (see
/// `Document::detach_reference`).
#[doc(hidden)]
pub fn detached_def<K: Kernel, P: Clone>(
    def: &super::FeatureDef<P>,
    kernel: &K,
    shape: Option<&K::Shape>,
    curve: Option<&[PathCurve]>,
) -> Result<super::FeatureDef<P>, String> {
    use super::FeatureDef as D;
    match def {
        D::ReferenceFaces(faces) => {
            let shape = shape.ok_or_else(|| {
                FeatureError::new("the reference has no surface body to keep: it did not build")
                    .text()
            })?;
            Ok(D::ReferenceFaces(ReferenceFacesDef {
                detached: Some(DetachedFaces::of(kernel, shape)?),
                ..faces.clone()
            }))
        }
        D::ReferenceEdges(edges) => {
            let curve = curve.ok_or_else(|| {
                FeatureError::new("the reference has no curve to keep: it did not build").text()
            })?;
            Ok(D::ReferenceEdges(ReferenceEdgesDef {
                detached: Some(DetachedEdges::of(curve)?),
                ..edges.clone()
            }))
        }
        _ => Err(FeatureError::new("only a reference of faces or edges is detached").text()),
    }
}

/// Whether a definition is a reference and whether it is detached: None
/// for another feature.
pub fn reference_detached<P>(def: &super::FeatureDef<P>) -> Option<bool> {
    match def {
        super::FeatureDef::ReferenceFaces(faces) => Some(faces.detached.is_some()),
        super::FeatureDef::ReferenceEdges(edges) => Some(edges.detached.is_some()),
        _ => None,
    }
}

/// The definition linked again: its kept shape dropped, its sources read.
#[doc(hidden)]
pub fn linked_def<P: Clone>(def: &super::FeatureDef<P>) -> Option<super::FeatureDef<P>> {
    use super::FeatureDef as D;
    match def {
        D::ReferenceFaces(faces) => Some(D::ReferenceFaces(ReferenceFacesDef {
            detached: None,
            ..faces.clone()
        })),
        D::ReferenceEdges(edges) => Some(D::ReferenceEdges(ReferenceEdgesDef {
            detached: None,
            ..edges.clone()
        })),
        _ => None,
    }
}
