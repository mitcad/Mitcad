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
//!
//! For the Boundary of a 3-axis operation (`any_height`) an edge beside no
//! level face stands for the closed way round it, whatever its heights:
//! the edges that go on from it without a corner, or else the outline of
//! the face beside it that encloses by far the larger area seen from above
//! (the ground a pocket's rim is cut out of, not the piece of its wall).

#[allow(unused_imports)]
use crate::ops::*;

use std::collections::HashMap;

use mitcad_vec3::{cross, norm, sub};
use serde_json::{Value, json};

use super::{Document, ModelError, SetupFrame, invalid};
use crate::cam::outline::{self, Seg};
use crate::cam::{CamInput, SetupRef, engine};
use crate::features::OccurrencePath;
use crate::ids::BodyUid;
use crate::kernel::{Curve3, Kernel};
use crate::topo::{EdgeName, FaceBoundaryRef, FaceName, TopoName};
use crate::transform::Transform;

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
const TWO_WAYS: &str =
    "The edge lies between two faces with an outline each: pick the edges of the area one by one.";
const UNNAMED_EDGE: &str =
    "The outline round the edge has an edge that cannot be picked: pick its edges one by one.";

/// As many edges are read one by one by their names.
const ONE_BY_ONE: usize = 8;

/// How many times larger seen from above the outline of the face on one
/// side of an edge must be than the other's to be the one meant.
const FAR_LARGER: f64 = 4.0;

/// A boundary edge of a face in the work plane: its name (none for
/// an open edge without a lasting name), its segments in the work frame
/// and their two ends.
pub(crate) struct BoundaryEdge {
    pub(super) name: Option<EdgeName>,
    pub(super) segs: Vec<Seg>,
    pub(super) start: [f64; 3],
    pub(super) end: [f64; 3],
}

/// Commands and queries of this file, on a document.
pub trait CamChainCommands<K: Kernel> {
    /// The `cam_edge_chain` query: `{"face", "edges"}`, the face beside
    /// `edge` that is level with `setup`'s work plane and the edges of its
    /// boundary loop that holds `edge`, starting at `edge` and going round
    /// the loop counterclockwise seen from above the work plane.
    ///
    /// With `any_height`, an edge beside no level face gives the closed way
    /// round it at any height (the module's documentation), `face` the face
    /// whose outline it is, null for edges that go on without a corner.
    fn cam_edge_chain_json(
        &self,
        setup: &SetupRef,
        body: BodyUid,
        edge: &EdgeName,
        occurrence: &OccurrencePath,
        any_height: bool,
    ) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamChainCommands<K> for Document<K> {
    fn cam_edge_chain_json(
        &self,
        setup: &SetupRef,
        body: BodyUid,
        edge: &EdgeName,
        occurrence: &OccurrencePath,
        any_height: bool,
    ) -> Result<Value, ModelError> {
        let (face, edges) = match self.cam_edge_chain(setup, body, edge, occurrence) {
            Ok((face, edges)) => (Some(face), edges),
            Err(level) if any_height => {
                let sf = self.cam_setup_index(setup).and_then(|i| {
                    self.cam_setup_frame(&self.state().cam.setups[i])
                        .map_err(invalid)
                });
                // What is wrong with the setup or the body, not the edge.
                let (Ok(sf), true) = (sf, self.body_shape(body).is_some()) else {
                    return Err(level);
                };
                self.cam_edge_round(&sf, body, edge, occurrence)?
            }
            Err(e) => return Err(e),
        };
        let edges: Vec<String> = edges.iter().map(ToString::to_string).collect();
        Ok(json!({"face": face.map(|f| f.to_string()), "edges": edges}))
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamChainOps<K: Kernel> {
    /// The edges `names` of `shape` where `placement` puts them, in the
    /// work frame; not all of them once Cancel was pressed.
    fn cam_boundary_edges(
        &self,
        shape: &K::Shape,
        names: Vec<EdgeName>,
        placement: &Transform,
        sf: &SetupFrame,
    ) -> Vec<BoundaryEdge>;

    /// The level face beside `edge` and its loop that holds `edge`, in
    /// order (see [`Self::cam_edge_chain_json`]).
    fn cam_edge_chain(
        &self,
        setup: &SetupRef,
        body: BodyUid,
        edge: &EdgeName,
        occurrence: &OccurrencePath,
    ) -> Result<(FaceName, Vec<EdgeName>), ModelError>;

    /// The closed way round `edge` at any height: see
    /// [`CamChainCommands::cam_edge_chain_json`].
    fn cam_edge_round(
        &self,
        sf: &SetupFrame,
        body: BodyUid,
        edge: &EdgeName,
        occurrence: &OccurrencePath,
    ) -> Result<(Option<FaceName>, Vec<EdgeName>), ModelError>;
}

impl<K: Kernel> CamChainOps<K> for Document<K> {
    fn cam_boundary_edges(
        &self,
        shape: &K::Shape,
        names: Vec<EdgeName>,
        placement: &Transform,
        sf: &SetupFrame,
    ) -> Vec<BoundaryEdge> {
        // Many at once where the kernel can: one name is a look at every edge
        // of the body. A name with several curves is asked for alone.
        let mut known: HashMap<EdgeName, Curve3> = HashMap::new();
        if names.len() > ONE_BY_ONE {
            let all = self.kernel().named_edge_curves(shape).unwrap_or_default();
            known.extend(all.into_iter().filter_map(|(name, curve)| match name {
                TopoName::Edge(name) => Some((name, curve)),
                _ => None,
            }));
        }
        let mut out = Vec::new();
        for name in names {
            if engine::stop::asked() {
                break;
            }
            let curves = match known.get(&name) {
                Some(curve) => vec![curve.clone()],
                None => self
                    .kernel()
                    .curves_of(shape, &TopoName::Edge(name.clone()))
                    .unwrap_or_default(),
            };
            out.extend(curves.into_iter().filter_map(|curve| {
                let segs = Self::cam_curve_segments(&[curve], placement, &sf.frame);
                let (start, end) = (segs.first()?.a, segs.last()?.b);
                Some(BoundaryEdge {
                    name: Some(name.clone()),
                    segs,
                    start,
                    end,
                })
            }));
        }
        out
    }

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

    fn cam_edge_round(
        &self,
        sf: &SetupFrame,
        body: BodyUid,
        edge: &EdgeName,
        occurrence: &OccurrencePath,
    ) -> Result<(Option<FaceName>, Vec<EdgeName>), ModelError> {
        let shape = self
            .body_shape(body)
            .ok_or_else(|| invalid("The body is not in the design at the timeline marker."))?;
        let input = CamInput::Edges {
            body,
            edges: vec![edge.clone()],
            occurrence: occurrence.clone(),
        };
        let placement = self.cam_nest_placement(sf, &input).map_err(invalid)?;
        let listed: Vec<EdgeName> = self
            .kernel()
            .edges(shape)
            .map_err(|_| invalid(NOT_IN_BOUNDARY))?
            .into_iter()
            .filter_map(|e| e.name?.parse().ok())
            .collect();
        let read = |names| self.cam_boundary_edges(shape, names, &placement, sf);
        // The loop that holds the edge, and the area it closes.
        let closed = |edges: &[BoundaryEdge]| -> Result<(Vec<EdgeName>, f64), ModelError> {
            let first = edges
                .iter()
                .position(|e| e.name.as_ref() == Some(edge))
                .ok_or_else(|| invalid(NOT_IN_BOUNDARY))?;
            let order = counterclockwise(edges, loop_from(edges, first)?);
            let area = signed_area(&run_of(edges, &order)).abs();
            let names = order
                .iter()
                .filter_map(|&i| edges[i].name.clone())
                .collect();
            Ok((names, area))
        };
        // The edges that go on from it without a corner.
        let smooth = self
            .kernel()
            .tangent_chains(shape, false)
            .unwrap_or_default()
            .into_iter()
            .map(|group| {
                group
                    .iter()
                    .filter_map(|name| name.parse().ok())
                    .collect::<Vec<EdgeName>>()
            })
            .find(|group| group.contains(edge))
            .unwrap_or_else(|| vec![edge.clone()]);
        if let Ok((names, area)) = closed(&read(smooth))
            && area > 0.0
        {
            return Ok((None, names));
        }
        let [a, b] = edge.faces();
        let sides: Vec<&FaceName> = if a == b { vec![a] } else { vec![a, b] };
        let mut found: Vec<(FaceName, Vec<EdgeName>, f64)> = Vec::new();
        let mut why = invalid(NOT_IN_BOUNDARY);
        for face in sides {
            let round = listed
                .iter()
                .filter(|e| e.faces().contains(face))
                .cloned()
                .collect();
            match closed(&read(round)) {
                Ok((names, area)) => found.push((face.clone(), names, area)),
                Err(e) => why = e,
            }
        }
        found.sort_by(|p, q| q.2.total_cmp(&p.2));
        match found.as_slice() {
            [] => Err(why),
            [(_, one, large), (_, other, small), ..]
                if *large < small * FAR_LARGER && !same_edges(one, other) =>
            {
                Err(invalid(TWO_WAYS))
            }
            [(face, names, _), ..] => Ok((Some(face.clone()), names.clone())),
        }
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

/// Whether two loops are of the same edges.
fn same_edges(a: &[EdgeName], b: &[EdgeName]) -> bool {
    a.len() == b.len() && a.iter().all(|e| b.contains(e))
}

/// `order` (a closed loop from its first edge) turned so that it goes
/// round counterclockwise in the work plane, still starting at its first
/// edge.
fn counterclockwise(edges: &[BoundaryEdge], order: Vec<usize>) -> Vec<usize> {
    if order.len() < 2 || signed_area(&run_of(edges, &order)) >= 0.0 {
        return order;
    }
    let mut turned = vec![order[0]];
    turned.extend(order[1..].iter().rev());
    turned
}

/// The segments of the loop `order` in the way it goes: an edge met at its
/// end is gone along backwards.
fn run_of(edges: &[BoundaryEdge], order: &[usize]) -> Vec<Seg> {
    let mut segs: Vec<Seg> = Vec::new();
    let Some(&first) = order.first() else {
        return segs;
    };
    let mut at = edges[first].start;
    for &i in order {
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
    segs
}

/// The signed area a closed run of segments encloses in the work plane,
/// positive counterclockwise: the polygon of their ends and, for each arc,
/// the circular segment between it and its chord (a bulge is the tangent of
/// a quarter of the arc's angle, positive counterclockwise).
pub(super) fn signed_area(segs: &[Seg]) -> f64 {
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
