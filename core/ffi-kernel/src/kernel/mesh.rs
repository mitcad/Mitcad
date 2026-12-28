// SPDX-License-Identifier: MIT
//! Triangle meshes of bodies for 3D printing (3MF export, mitcad#13;
//! `geometry/io/include/mitcad/io/mesh.hpp`, `indexed_mesh`).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    /// A body's closed triangle mesh: `vertices` x, y, z after each other
    /// (millimetres), `triangles` three vertex indices each, counter-clockwise
    /// seen from outside; `faces` each triangle's face, its index in the
    /// shape's face order (mitcad#2385).
    struct TriangleMesh {
        vertices: Vec<f64>,
        triangles: Vec<u32>,
        faces: Vec<u32>,
    }

    unsafe extern "C++" {
        include!("bridge/mesh.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;

        /// The body triangulated within the surface deviation (mm) and the
        /// angle between neighbouring facets (radians), on a copy; a mesh
        /// body's own triangles. At most about `face_triangles`
        /// triangles a doubly curved face (0: no limit; mitcad#398). With
        /// `measured`, each face's triangles are measured against its
        /// surface and split where they are more than twice the deviation
        /// off it.
        fn triangle_mesh(
            shape: &Shape,
            deviation: f64,
            angle: f64,
            face_triangles: u64,
            measured: bool,
        ) -> Result<TriangleMesh>;

        /// A mesh body (as an STL file gives) of triangles: `vertices` x,
        /// y, z after each other (millimetres), `triangles` three vertex
        /// indices each. Errors without triangles or with an index out of
        /// range.
        fn mesh_from_triangles(vertices: &[f64], triangles: &[u32]) -> Result<SharedPtr<Shape>>;

        /// A mesh body as `mesh_from_triangles` makes one, each vertex with
        /// its texture coordinates (`uvs` u, v after each other, one pair
        /// per vertex; mitcad#1862), kept as its triangulation's UV nodes.
        /// Errors as `mesh_from_triangles`, and when `uvs` is not one pair
        /// per vertex or holds a number that is not finite.
        fn mesh_from_textured_triangles(
            vertices: &[f64],
            triangles: &[u32],
            uvs: &[f64],
        ) -> Result<SharedPtr<Shape>>;
    }
}

/// The body's triangles within `tolerance`, each with its face; `measured`
/// against its faces' surfaces, or as the mesher leaves them.
pub(super) fn triangle_mesh(
    shape: &cxx::SharedPtr<super::shape::ffi::Shape>,
    tolerance: &mitcad_model::exchange::MeshTolerance,
    measured: bool,
) -> Result<mitcad_model::exchange::FacedTriangleMesh, super::KernelError> {
    let mesh = ffi::triangle_mesh(
        super::occt(shape)?,
        tolerance.deviation,
        tolerance.angle,
        tolerance.face_triangles,
        measured,
    )
    .map_err(super::failed)?;
    Ok(mitcad_model::exchange::FacedTriangleMesh {
        mesh: mitcad_model::exchange::TriangleMesh {
            vertices: mesh.vertices.as_chunks::<3>().0.to_vec(),
            triangles: mesh.triangles.as_chunks::<3>().0.to_vec(),
        },
        faces: mesh.faces,
    })
}
