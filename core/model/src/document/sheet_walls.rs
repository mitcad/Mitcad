// SPDX-License-Identifier: MIT
//! The `sheet_reference` query on walls that carry an ordinary feature's
//! names (mitcad#7820): what an Extrude cut into a sheet, or the side of the
//! material it joined, answers as a wall with the sheet's own name does, by
//! where the body has it (`crate::sheet::pick::walls`).

use serde_json::{Value, json};

use super::Document;
use crate::features::curve_loop::closest;
use crate::ids::BodyUid;
use crate::kernel::{Curve3, Kernel};
use crate::sheet::pick::walls;
use crate::sheet::{BoundaryRef, SheetState};
use crate::topo::{EdgeName, FaceName, TopoName};

/// A face or an edge of a body picked in the view.
#[derive(Clone, Copy)]
pub(super) struct Picked<'a> {
    pub(super) body: BodyUid,
    pub(super) face: Option<&'a str>,
    pub(super) edge: Option<&'a str>,
    /// Where it was picked, in the body's coordinates.
    pub(super) at: Option<[f64; 3]>,
}

impl<K: Kernel> Document<K> {
    /// The answer for a pick on a wall of a flat panel by where the body has
    /// it; None for any other pick, on a body that is no sheet any more and
    /// where the kernel gives no curves.
    pub(super) fn placed_wall(
        &self,
        state: &SheetState,
        thickness: f64,
        picked: Picked<'_>,
        stored: Option<&BoundaryRef>,
    ) -> Option<Result<Value, String>> {
        if state.invalidated.is_some() {
            return None;
        }
        let shape = self.body_shape(picked.body)?;
        match (picked.face, picked.edge) {
            (Some(face), None) => {
                let face = face.parse::<FaceName>().ok()?;
                let curves = self.boundary_curves(shape, &face);
                walls::wall(state, thickness, &face, &curves, picked.at, stored)
            }
            (None, Some(edge)) => {
                let edge = edge.parse::<EdgeName>().ok()?;
                let curves = self.kernel().curves_of(shape, &TopoName::Edge(edge)).ok()?;
                let curve = match (curves.as_slice(), picked.at) {
                    ([one], _) => one,
                    (several, Some(at)) => {
                        several
                            .iter()
                            .filter_map(|curve| Some((closest(curve, at)?.1, curve)))
                            .min_by(|a, b| a.0.total_cmp(&b.0))?
                            .1
                    }
                    _ => return None,
                };
                walls::edge(state, thickness, curve, picked.at)
            }
            _ => None,
        }
    }

    /// Adds to the answer for a wall with the sheet's own name every piece
    /// of the panel's boundary the wall, or the edge on it, runs along where
    /// the body has several as one (`boundaries`).
    pub(super) fn add_whole_wall(
        &self,
        state: &SheetState,
        thickness: f64,
        picked: Picked<'_>,
        answer: &mut Value,
    ) {
        let Some(boundary) = answer.get("boundary") else {
            return;
        };
        // (Without a point, which of several pieces is meant is left open.)
        if picked.at.is_none() && answer["pieces"] != json!(1) {
            return;
        }
        let Some(Ok(placed)) = self.placed_wall(state, thickness, picked, None) else {
            return;
        };
        if let Some(all) = placed.get("boundaries")
            && all.as_array().is_some_and(|all| all.contains(boundary))
        {
            answer["boundaries"] = all.clone();
        }
    }

    /// The name the body has for its wall along `stored` where it has none
    /// by the sheet's name `face`; None where it has, or has no such wall.
    pub(super) fn wall_on_body(
        &self,
        state: &SheetState,
        thickness: f64,
        body: BodyUid,
        face: &str,
        stored: &BoundaryRef,
    ) -> Option<String> {
        let wanted = face.parse::<FaceName>().ok()?;
        let named = |name: &String| {
            name == face
                || name
                    .parse::<FaceName>()
                    .is_ok_and(|name| name.matches(&wanted))
        };
        if self.body_face_names(body).iter().flatten().any(named) {
            return None;
        }
        let shape = self.body_shape(body)?;
        let edges = self.kernel().named_edge_curves(shape).ok()?;
        walls::name_on_body(state, thickness, stored, &edges, &|face| {
            self.boundary_curves(shape, face)
        })
        .map(|name| name.to_string())
    }

    /// The curves around a face of a body; none where the kernel gives none.
    fn boundary_curves(&self, shape: &K::Shape, face: &FaceName) -> Vec<Curve3> {
        self.kernel()
            .curves_of(shape, &TopoName::Face(face.clone()))
            .unwrap_or_default()
    }
}
