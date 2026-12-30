// SPDX-License-Identifier: MIT
//! Whether the points of a pass meet the mesh's skin where they go, all
//! asked at once (mitcad#7201).
//!
//! FieldCraft asks each point in its turn (`TetComplex::skin_allows`): the
//! boundary's faces round it, with it at its new place, may meet the others
//! in the corners they share alone. When its turn comes, the points of a
//! lower number have moved and the others not. So the answer needs no other
//! point's, as long as every point goes where it was found to go: here the
//! faces are listed by the box round all their places of the pass, and each
//! point is asked with every corner where it is in that point's turn. What
//! follows from a point that does not go is the caller's.
//!
//! [`Skin::meets`] is `skin_crossed` of
//! `third_party/fieldcraft/crates/mesh/src/tet/complex.rs` of the vendored
//! FieldCraft (MIT OR Apache-2.0, used under MIT, Copyright (c) 2026
//! FieldCraft contributors), written again on places beside the mesh; the
//! tests of [`super`] hold the two to the same mesh.

use fieldcraft_mesh::Result;
use fieldcraft_mesh::predicates::Point3;
use fieldcraft_mesh::surface::intersect::{
    is_degenerate, projections_apart, surface_pair_intersects,
};
use fieldcraft_mesh::tet::complex::{NONE, TetComplex, face_toward};

use crate::boxes::{Area, Boxes, overlap, round};

/// The faces one task finds the box of.
const FACES: usize = 2048;

/// The boundary's faces of a mesh whose points go from `before` to `after`.
pub(super) struct Skin<'a> {
    cx: &'a TetComplex,
    before: &'a [Point3],
    after: &'a [Point3],
    faces: Vec<[u32; 3]>,
    boxes: Boxes,
}

impl<'a> Skin<'a> {
    pub fn new(cx: &'a TetComplex, before: &'a [Point3], after: &'a [Point3]) -> Result<Self> {
        let mut faces = Vec::new();
        for (tet, corners) in cx.live_tets() {
            let beside = cx.adj(tet)?;
            let open = (0..4).filter(|&k| beside[k] == NONE);
            faces.extend(open.map(|k| face_toward(corners, k)));
        }
        let boxes = fieldcraft_parallel::map_grained(faces.len(), FACES, |i| {
            let places = faces[i].map(|v| [before[v as usize], after[v as usize]]);
            round(places.into_iter().flatten().map(|p| p.coords()))
        });
        Ok(Self {
            cx,
            before,
            after,
            faces,
            boxes: Boxes::new(boxes),
        })
    }

    /// Whether a face round point `v`, whose elements are `star`, meets
    /// another when `v` goes.
    pub fn meets(&self, v: u32, star: &[u32]) -> Result<bool> {
        let place = |u: u32| {
            let places = if u <= v { self.after } else { self.before };
            places[u as usize]
        };
        let area = |points: &[Point3; 3]| -> Area { round(points.map(|p| p.coords())) };
        for &tet in star {
            let (corners, beside) = (self.cx.tet(tet)?, self.cx.adj(tet)?);
            for k in (0..4).filter(|&k| beside[k] == NONE && corners[k] != v) {
                let face = face_toward(corners, k);
                let points = face.map(place);
                let own = area(&points);
                let met = self.boxes.any(&own, |i| {
                    let other = self.faces[i];
                    if other.contains(&v) {
                        return false;
                    }
                    let others = other.map(place);
                    let (s, t) = (points.each_ref(), others.each_ref());
                    overlap(&own, &area(&others))
                        && !projections_apart([face, other], s, t)
                        && !is_degenerate(t)
                        && surface_pair_intersects([face, other], s, t)
                });
                if met {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}
