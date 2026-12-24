// SPDX-License-Identifier: MIT
//! Free edges of surface bodies in the definitions of surface features
//! (mitcad#455). A surface body's open boundary is made of free edges
//! (edges of one face only), which have no names of their own: a
//! definition picks them as an opening (a loop of free edges, found by the
//! faces it runs along, `features::patch::Opening`; every opening when it
//! names none) and, when it wants only some of them, the faces those edges
//! bound.

use serde::{Deserialize, Serialize};

use super::face_refs::{add_faces, check_faces, kernel_error};
use super::patch::{Opening, find_opening};
use super::{CheckContext, EvalContext, References};
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::surface_modelling::OpeningEdges;
use crate::topo::{EdgeName, FaceName};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpeningEdgesRef {
    /// The opening; none: every opening of the body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening: Option<Opening>,
    /// Only the free edges that bound these faces; none: all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<FaceName>,
    /// Of those, only the edge nearest each point (mm, the component's
    /// coordinates); none: all. One point may be written bare, `[x, y,
    /// z]`, as the application names a picked free edge (mitcad#4138); it
    /// is written back as a list.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "points"
    )]
    pub at: Vec<[f64; 3]>,
}

/// `[[x, y, z], ...]`, or one point `[x, y, z]` (mitcad#4138).
fn points<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<[f64; 3]>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Points {
        List(Vec<[f64; 3]>),
        One([f64; 3]),
    }
    Ok(match Points::deserialize(d)? {
        Points::List(list) => list,
        Points::One(point) => vec![point],
    })
}

/// An opening resolved: its index among the body's open boundaries, the
/// faces and the points that narrow its edges down.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ResolvedOpening {
    pub index: usize,
    pub faces: Vec<FaceName>,
    pub at: Vec<[f64; 3]>,
}

/// Resolved openings as the kernel takes them.
pub(crate) fn kernel_openings(resolved: &[ResolvedOpening]) -> Vec<OpeningEdges<'_>> {
    resolved
        .iter()
        .map(|o| OpeningEdges {
            index: o.index,
            faces: &o.faces,
            at: &o.at,
        })
        .collect()
}

pub(crate) fn add_references(references: &mut References, openings: &[OpeningEdgesRef]) {
    for o in openings {
        if let Some(opening) = &o.opening {
            add_faces(references, &opening.faces);
        }
        add_faces(references, &o.faces);
    }
}

pub(crate) fn check(ctx: &CheckContext<'_>, openings: &[OpeningEdgesRef]) -> Result<(), String> {
    for o in openings {
        if let Some(opening) = &o.opening {
            check_faces(ctx, &opening.faces, "faces of the opening")?;
        }
        if !o.faces.is_empty() {
            check_faces(ctx, &o.faces, "faces of the free edges")?;
        }
        if !o.at.is_empty() && o.opening.is_none() {
            return Err("points pick free edges of one opening; name the opening".to_owned());
        }
        if o.at.iter().flatten().any(|v| !v.is_finite()) {
            return Err("a point picking a free edge is not finite".to_owned());
        }
    }
    Ok(())
}

/// A chain of a body's edges as Blend, Boundary and Match Surface take it
/// (their definitions' `body`, `edges`, `openings` and `face`), resolved
/// against the body's shape.
pub(crate) struct ResolvedChain<S> {
    pub shape: S,
    pub edges: Vec<EdgeName>,
    pub openings: Vec<ResolvedOpening>,
    pub face: Option<FaceName>,
}

impl<S> ResolvedChain<S> {
    /// The openings as the kernel takes them.
    pub fn opening_edges(&self) -> Vec<OpeningEdges<'_>> {
        kernel_openings(&self.openings)
    }
}

/// The references of a chain of edges.
pub(crate) fn add_chain_references(
    references: &mut References,
    body: BodyUid,
    edges: &[EdgeName],
    openings: &[OpeningEdgesRef],
    face: &Option<FaceName>,
) {
    references.body(body);
    references.edges(edges);
    add_references(references, openings);
    add_faces(references, face);
}

/// Checks a chain of edges: some edges, named or of openings.
pub(crate) fn check_chain(
    ctx: &CheckContext<'_>,
    body: BodyUid,
    edges: &[EdgeName],
    openings: &[OpeningEdgesRef],
    face: &Option<FaceName>,
) -> Result<(), String> {
    ctx.body(body)?;
    if edges.is_empty() && openings.is_empty() {
        return Err("no edges selected".to_owned());
    }
    if !edges.is_empty() {
        ctx.edges(edges)?;
    }
    check(ctx, openings)?;
    if let Some(face) = face {
        check_faces(ctx, std::slice::from_ref(face), "face")?;
    }
    Ok(())
}

/// A chain of edges resolved against its body (a surface body or a solid).
pub(crate) fn resolve_chain<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
    edges: &[EdgeName],
    openings: &[OpeningEdgesRef],
    face: &Option<FaceName>,
) -> Result<ResolvedChain<K::Shape>, String> {
    let shape = ctx.surface_body(body)?;
    let edges = if edges.is_empty() {
        Vec::new()
    } else {
        ctx.require_edges(body, &shape, edges)?
    };
    let openings = resolve(ctx, body, &shape, openings)?;
    let face = match face {
        Some(face) => Some(ctx.face_on(body, &shape, face)?),
        None => None,
    };
    Ok(ResolvedChain {
        shape,
        edges,
        openings,
        face,
    })
}

/// Each opening's index among the body's open boundaries, with its faces
/// and points.
pub(crate) fn resolve<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    body: BodyUid,
    shape: &K::Shape,
    openings: &[OpeningEdgesRef],
) -> Result<Vec<ResolvedOpening>, String> {
    let mut resolved = Vec::new();
    for o in openings {
        match &o.opening {
            Some(opening) => resolved.push(ResolvedOpening {
                index: find_opening(ctx, body, shape, opening)?,
                faces: o.faces.clone(),
                at: o.at.clone(),
            }),
            None => {
                let count = ctx
                    .kernel
                    .open_boundaries(shape)
                    .map_err(kernel_error)?
                    .len();
                if count == 0 {
                    return Err(format!(
                        "body {body} (from {}) has no open edges",
                        ctx.feature_name(body.feature)
                    ));
                }
                resolved.extend((0..count).map(|index| ResolvedOpening {
                    index,
                    faces: o.faces.clone(),
                    at: Vec::new(),
                }));
            }
        }
    }
    Ok(resolved)
}

/// One open edge of a body to be measured (mitcad#6374): the free edge of
/// `opening` nearest `at` (in the body's coordinates), as a shape of its
/// own that holds a copy of that edge alone ([`Kernel::free_edge_copy`]),
/// and the copy's name in it. So it is measured by a name as any edge: its
/// length, its line or circle, and what lies between it and another pick.
/// `maker` is the name of the body's feature. An opening the body does not
/// have, or one without such an edge, is refused in words.
pub fn single_free_edge<K: Kernel>(
    kernel: &K,
    body: BodyUid,
    maker: &str,
    shape: &K::Shape,
    opening: &Opening,
    at: [f64; 3],
) -> Result<(K::Shape, EdgeName), String> {
    let gone = |detail: String| {
        crate::notice::said(
            "the surface has no open edge where it was picked: pick the edge again",
            format!("open edge of {body}: {detail}"),
        )
    };
    if opening.faces.is_empty() {
        return Err(gone("its opening names no faces".to_owned()));
    }
    let index = super::patch::opening_index(kernel, body, maker, shape, opening).map_err(gone)?;
    let curve = FaceName::new(body.feature, "open_edge", None);
    let copy = kernel
        .free_edge_copy(
            shape,
            &OpeningEdges {
                index,
                faces: &[],
                at: &[at],
            },
            &curve,
        )
        .map_err(|e| gone(e.to_string()))?;
    Ok((copy, EdgeName::new(curve.clone(), curve)))
}

/// Why [`free_edge_pieces`] found no pieces; each caller says it in its
/// own words.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum FreeEdgePieces {
    /// The openings pick no free edges of the body.
    NoEdges,
    /// A free edge bounds a face without a name.
    Unnamed,
    /// The openings could not be resolved, or the kernel failed.
    Failed(String),
}

/// The free edges of some openings (mitcad#2395) as path pieces: each
/// opening's edges as the kernel gives them, each once, named after the
/// face it bounds (free edges have no names of their own), so that the
/// faces made from them are `side(<face>)`, `#k` where several. A loft's
/// section of edges and a path of edges (mitcad#2820) take them so.
pub(crate) fn free_edge_pieces<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
    shape: &K::Shape,
    openings: &[OpeningEdgesRef],
) -> Result<Vec<crate::sweeps::PathCurve>, FreeEdgePieces> {
    if openings.is_empty() {
        return Ok(Vec::new());
    }
    let resolved = resolve(ctx, body, shape, openings).map_err(FreeEdgePieces::Failed)?;
    let mut pieces: Vec<crate::sweeps::PathCurve> = Vec::new();
    for opening in kernel_openings(&resolved) {
        let found = ctx
            .kernel
            .opening_curves(shape, &opening)
            .map_err(|e| FreeEdgePieces::Failed(e.to_string()))?;
        if found.is_empty() {
            return Err(FreeEdgePieces::NoEdges);
        }
        for edge in found {
            let Some(face) = edge.face else {
                return Err(FreeEdgePieces::Unnamed);
            };
            let piece = crate::sweeps::PathCurve {
                name: face.to_string(),
                curve: edge.curve,
            };
            if !pieces.contains(&piece) {
                pieces.push(piece);
            }
        }
    }
    Ok(pieces)
}
