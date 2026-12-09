// SPDX-License-Identifier: MIT
//! Symmetry Check (mitcad#3867): a body's faces by how their mirror images
//! in a plane lie on the body's own faces, and the centroid of a face's
//! area for a plane between two faces
//! (`geometry/include/mitcad/geometry/symmetry_check.hpp`).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    /// [`mitcad_model::kernel::FaceSymmetry`]: `symmetry` 0 symmetric, 1
    /// asymmetric, 2 unique.
    struct SymmetryFace {
        face: usize,
        symmetry: u8,
    }

    unsafe extern "C++" {
        include!("bridge/symmetry_check.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;

        /// Every face's class about the plane through `origin` with
        /// `normal`, by its index in the shape's face order
        /// (`geometry::symmetry_check`); a tolerance it cannot take or a
        /// face it cannot class is an error in words.
        fn symmetry_faces(
            shape: &Shape,
            origin: [f64; 3],
            normal: [f64; 3],
            tolerance: f64,
        ) -> Result<Vec<SymmetryFace>>;

        /// The centroid of the area of the faces of a name (every piece of
        /// it together) as x, y, z; a name that finds no face is an error.
        fn faces_centroid(shape: &Shape, face: &str) -> Result<Vec<f64>>;
    }
}
