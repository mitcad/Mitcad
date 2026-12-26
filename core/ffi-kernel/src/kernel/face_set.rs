// SPDX-License-Identifier: MIT
//! Face sets (mitcad#5629): the edges of a set of a body's faces, which
//! the model joins into the set's boundary (a Measured Parameter's
//! Boundary length, Outer and Inner of several faces;
//! `core/model-leaves/src/features/measured_parameter/boundary.rs`).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    /// One edge on a face of the set (`mitcad_model::kernel::FaceSetEdge`):
    /// the faces it lies between and its end vertices by their index in
    /// the body (-1 for none), its length and whether it lies on the outer
    /// wire of a face of the set.
    struct FaceSetEdgeInfo {
        face0: i32,
        face1: i32,
        vertex0: i32,
        vertex1: i32,
        length: f64,
        outer_wire: bool,
    }

    /// The set's faces by their index in the body, each once, and the
    /// edges on them.
    struct FaceSetInfo {
        faces: Vec<i32>,
        edges: Vec<FaceSetEdgeInfo>,
    }

    unsafe extern "C++" {
        include!("bridge/face_set.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;

        /// The faces the names find (every piece of each) and every edge
        /// of the body on one of them at least. A name that finds no face
        /// is an error.
        fn face_set_edges(shape: &Shape, faces: &[String]) -> Result<FaceSetInfo>;
    }
}

use mitcad_model::kernel::{FaceSetEdge, FaceSetEdges, KernelError};

/// An index the C++ half gives, -1 for none.
fn index(i: i32) -> Option<usize> {
    usize::try_from(i).ok()
}

/// The bridge's answer in the model's terms.
pub(super) fn face_set_edges(found: ffi::FaceSetInfo) -> Result<FaceSetEdges, KernelError> {
    let faces = found
        .faces
        .iter()
        .map(|&i| index(i).ok_or_else(|| KernelError::failed("a face of the set has no index")))
        .collect::<Result<Vec<_>, _>>()?;
    let edges = found
        .edges
        .iter()
        .map(|e| FaceSetEdge {
            faces: [index(e.face0), index(e.face1)],
            vertices: [index(e.vertex0), index(e.vertex1)],
            length: e.length,
            outer_wire: e.outer_wire,
        })
        .collect();
    Ok(FaceSetEdges { faces, edges })
}
