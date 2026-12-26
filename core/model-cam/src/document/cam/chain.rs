// SPDX-License-Identifier: MIT
//! Select Chain (mitcad#3013): the `cam_edge_chain` query. One picked edge
//! stands for the whole outline it is part of: the face beside the edge
//! that is level with the setup's work plane (in the placement of the
//! occurrence it was picked in), and the boundary loop of that face that
//! holds the edge, in order round the loop from the edge, counterclockwise
//! seen from above the work plane. The other loops of the face (its holes
//! or its outside) stay out. A boundary that does not say which loop is
//! meant (the edge between two level faces, a loop that meets another at a
//! corner, a loop that does not close or has an edge without a lasting
//! name) is refused in words, so that nothing is added that the user did
//! not mean.

#[allow(unused_imports)]
use crate::ops::*;

use mitcad_vec3::{cross, norm, sub};
use serde_json::{Value, json};

use super::{Document, ModelError, invalid};
use crate::cam::outline::{self, Seg};
use crate::cam::{CamInput, SetupRef};
use crate::features::OccurrencePath;
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::topo::{EdgeName, FaceBoundaryRef, FaceName};

/// The refusal of an edge beside no level face (the ticket's words).
const NO_LEVEL_FACE: &str =
    "The edge borders no face level with the work plane: pick its edges one by one.";
const TWO_LEVEL_FACES: &str =
    "The edge lies between two faces level with the work plane: pick its edges one by one.";
const NOT_IN_BOUNDARY: &str =
    "The edge is not found round the level face beside it: pick its edges one by one.";
const LOOPS_MEET: &str =
    "The outline round the edge meets another outline at a corner: pick its edges one by one.";
const OPEN_LOOP: &str = "The outline round the edge does not close: pick its edges one by one.";
const UNNAMED_EDGE: &str =
    "The outline round the edge has an edge that cannot be picked: pick its edges one by one.";

/// A boundary edge of the level face in the work plane: its name (none for
/// an open edge without a lasting name), its segments in the work frame
/// and their two ends.
struct BoundaryEdge {
    name: Option<EdgeName>,
    segs: Vec<Seg>,
    start: [f64; 3],
    end: [f64; 3],
}

/// Commands and queries of this file, on a document.
pub trait CamChainCommands<K: Kernel> {
    /// The `cam_edge_chain` query: `{"face", "edges"}`, the face beside
    /// `edge` that is level with `setup`'s work plane and the edges of its
    /// boundary loop that holds `edge`, starting at `edge` and going round
    /// the loop counterclockwise seen from above the work plane.
    fn cam_edge_chain_json(
        &self,
        setup: &SetupRef,
        body: BodyUid,
        edge: &EdgeName,
        occurrence: &OccurrencePath,
    ) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamChainCommands<K> for Document<K> {
    fn cam_edge_chain_json(
        &self,
        setup: &SetupRef,
        body: BodyUid,
        edge: &EdgeName,
        occurrence: &OccurrencePath,
    ) -> Result<Value, ModelError> {
        let (face, edges) = self.cam_edge_chain(setup, body, edge, occurrence)?;
        let edges: Vec<String> = edges.iter().map(ToString::to_string).collect();
        Ok(json!({"face": face.to_string(), "edges": edges}))
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamChainOps<K: Kernel> {
    /// The level face beside `edge` and its loop that holds `edge`, in
    /// order (see [`Self::cam_edge_chain_json`]).
    fn cam_edge_chain(
        &self,
        setup: &SetupRef,
        body: BodyUid,
        edge: &EdgeName,
        occurrence: &OccurrencePath,
    ) -> Result<(FaceName, Vec<EdgeName>), ModelError>;
}

impl<K: Kernel> CamChainOps<K> for Document<K> {
    fn cam_edge_chain(
        &self,
        setup: &SetupRef,
        body: BodyUid,
        edge: &EdgeName,
        occurrence: &OccurrencePath,
    ) -> Result<(FaceName, Vec<EdgeName>), ModelError> {
        let index = self.cam_setup_index(setup)?;
        let sf = self
            .cam_setup_frame(&self.state().cam.setups[index])
            .map_err(invalid)?;
        let shape = self
            .body_shape(body)
            .ok_or_else(|| invalid("The body is not in the design at the timeline marker."))?;
        // Where the occurrence the edge was picked in places it, as an
        // operation's input of that edge would be placed.
        let input = CamInput::Edges {
            body,
            edges: vec![edge.clone()],
            occurrence: occurrence.clone(),
        };
        // On a nest's sheet where its copies lie (mitcad#3362).
        let placement = self.cam_nest_placement(&sf, &input).map_err(invalid)?;
        // The faces beside the edge whose planes, placed, are across the
        // work Z (a seam's face once).
        let [a, b] = edge.faces();
        let sides: Vec<&FaceName> = if a == b { vec![a] } else { vec![a, b] };
        let level: Vec<&FaceName> = sides
            .into_iter()
            .filter(|face| {
                self.kernel().face_plane(shape, face).is_ok_and(|plane| {
                    let normal = placement.apply_vector(plane.normal);
                    let length = norm(normal);
                    length > 1e-12 && norm(cross(normal, sf.frame.z)) <= 1e-6 * length
                })
            })
            .collect();
        let face = match level.as_slice() {
            [face] => (*face).clone(),
            [] => return Err(invalid(NO_LEVEL_FACE)),
            _ => return Err(invalid(TWO_LEVEL_FACES)),
        };
        let boundary = self
            .kernel()
            .face_boundary(shape, &face)
            .map_err(|_| invalid(NO_LEVEL_FACE))?;
        let edges: Vec<BoundaryEdge> = boundary
            .iter()
            .filter_map(|(name, curve)| {
                let segs =
                    Self::cam_curve_segments(std::slice::from_ref(curve), &placement, &sf.frame);
                let (start, end) = (segs.first()?.a, segs.last()?.b);
                let name = match name {
                    FaceBoundaryRef::Named(e) => Some(e.clone()),
                    FaceBoundaryRef::Profile { .. } => None,
                };
                Some(BoundaryEdge {
                    name,
                    segs,
                    start,
                    end,
                })
            })
            .collect();
        let first = edges
            .iter()
            .position(|e| e.name.as_ref() == Some(edge))
            .ok_or_else(|| invalid(NOT_IN_BOUNDARY))?;
        let order = loop_from(&edges, first)?;
        if order.iter().any(|&i| edges[i].name.is_none()) {
            return Err(invalid(UNNAMED_EDGE));
        }
        // Counterclockwise seen from above the work plane, from the edge.
        let order = counterclockwise(&edges, order);
        let names = order
            .iter()
            .filter_map(|&i| edges[i].name.clone())
            .collect();
        Ok((face, names))
    }
}

/// The boundary edges round the loop that holds `first`, starting with it
/// and going on from its end: at each corner exactly one edge not taken
/// yet must meet the way so far, until the way is back at `first`'s start.
fn loop_from(edges: &[BoundaryEdge], first: usize) -> Result<Vec<usize>, ModelError> {
    let meets = |p: [f64; 3], q: [f64; 3]| norm(sub(p, q)) <= outline::JOIN;
    let home = edges[first].start;
    let mut order = vec![first];
    let mut at = edges[first].end;
    while !meets(at, home) {
        let next: Vec<(usize, [f64; 3])> = edges
            .iter()
            .enumerate()
            .filter(|(i, _)| !order.contains(i))
            .filter_map(|(i, e)| {
                if meets(e.start, at) {
                    Some((i, e.end))
                } else if meets(e.end, at) {
                    Some((i, e.start))
                } else {
                    None
                }
            })
            .collect();
        match next.as_slice() {
            [(i, far)] => {
                order.push(*i);
                at = *far;
            }
            [] => return Err(invalid(OPEN_LOOP)),
            _ => return Err(invalid(LOOPS_MEET)),
        }
    }
    Ok(order)
}

/// `order` (a closed loop from its first edge) turned so that it goes
/// round counterclockwise in the work plane, still starting at its first
/// edge.
fn counterclockwise(edges: &[BoundaryEdge], order: Vec<usize>) -> Vec<usize> {
    if order.len() < 2 {
        return order;
    }
    // The loop's segments in the way the order goes: an edge met at its
    // end is gone along backwards.
    let mut segs: Vec<Seg> = Vec::new();
    let mut at = edges[order[0]].start;
    for &i in &order {
        let e = &edges[i];
        if norm(sub(e.start, at)) <= norm(sub(e.end, at)) {
            segs.extend(e.segs.iter().copied());
            at = e.end;
        } else {
            segs.extend(e.segs.iter().rev().map(|s| Seg {
                a: s.b,
                b: s.a,
                bulge: -s.bulge,
            }));
            at = e.start;
        }
    }
    if signed_area(&segs) >= 0.0 {
        return order;
    }
    let mut turned = vec![order[0]];
    turned.extend(order[1..].iter().rev());
    turned
}

/// The signed area a closed run of segments encloses in the work plane,
/// positive counterclockwise: the polygon of their ends and, for each arc,
/// the circular segment between it and its chord (a bulge is the tangent of
/// a quarter of the arc's angle, positive counterclockwise).
fn signed_area(segs: &[Seg]) -> f64 {
    segs.iter()
        .map(|s| {
            let polygon = (s.a[0] * s.b[1] - s.b[0] * s.a[1]) / 2.0;
            let theta = 4.0 * s.bulge.atan();
            let half = (theta / 2.0).sin();
            let chord2 = (s.b[0] - s.a[0]).powi(2) + (s.b[1] - s.a[1]).powi(2);
            let arc = if half.abs() < 1e-12 {
                0.0
            } else {
                chord2 * (theta - theta.sin()) / (8.0 * half * half)
            };
            polygon + arc
        })
        .sum()
}
