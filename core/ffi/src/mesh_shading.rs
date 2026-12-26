// SPDX-License-Identifier: MIT
//! The view's display normals of mesh bodies (mitcad#2795): a mesh's nodes
//! copied once per smooth group of the triangles around them, so that its
//! hard edges are drawn sharp and its flat faces flat
//! (`mitcad_preview::shading`; the C++ side is `app/view/MeshShading`). And
//! the lines that outline a mesh (mitcad#6849, `mitcad_preview::mesh_outline`).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    /// The mesh as it is to be drawn.
    #[derive(Debug, Clone)]
    struct MeshShading {
        /// For each vertex drawn, the mesh's node it is a copy of (from 0).
        sources: Vec<u32>,
        /// Each vertex's unit normal, x, y and z.
        normals: Vec<f32>,
        /// The triangles with area, three vertices each, in the mesh's
        /// order and winding.
        triangles: Vec<u32>,
    }

    /// The lines that outline a mesh, one after another.
    #[derive(Debug, Clone)]
    struct MeshOutline {
        /// The lines' nodes (indices into the mesh's, from 0); a closed
        /// line ends with the node it starts with.
        nodes: Vec<u32>,
        /// How many of them each line has, two or more.
        lengths: Vec<u32>,
    }

    extern "Rust" {
        /// The display vertices of a mesh with the nodes `nodes` (x, y and z
        /// of each) and the triangles `triangles` (three node indices each,
        /// from 0), smooth across the edges whose triangles part by less
        /// than the crease angle (`mitcad_preview::CREASE_DEGREES`).
        fn mesh_crease_shading(nodes: &[f64], triangles: &[u32]) -> MeshShading;

        /// The outline of such a mesh: its border and its edges sharp by the
        /// same crease angle; of a smooth closed mesh, which has neither,
        /// where it turns away from each axis.
        fn mesh_outline(nodes: &[f64], triangles: &[u32]) -> MeshOutline;
    }
}

fn mesh_crease_shading(nodes: &[f64], triangles: &[u32]) -> ffi::MeshShading {
    // Whole points and triangles only; an incomplete one at the end is left out.
    let (nodes, _) = nodes.as_chunks::<3>();
    let (triangles, _) = triangles.as_chunks::<3>();
    let shading = mitcad_preview::crease_shading(nodes, triangles, mitcad_preview::CREASE_DEGREES);
    ffi::MeshShading {
        sources: shading.sources,
        normals: shading
            .normals
            .iter()
            .flat_map(|n| n.map(|c| c as f32))
            .collect(),
        triangles: shading.triangles.into_iter().flatten().collect(),
    }
}

fn mesh_outline(nodes: &[f64], triangles: &[u32]) -> ffi::MeshOutline {
    let (nodes, _) = nodes.as_chunks::<3>();
    let (triangles, _) = triangles.as_chunks::<3>();
    let lines = mitcad_preview::mesh_outline(nodes, triangles, mitcad_preview::CREASE_DEGREES);
    ffi::MeshOutline {
        lengths: lines.iter().map(|line| line.len() as u32).collect(),
        nodes: lines.into_iter().flatten().collect(),
    }
}
