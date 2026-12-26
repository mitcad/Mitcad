// SPDX-License-Identifier: MIT
//! The part of `mitcad_model::exchange` that lives in this crate.

pub mod edges;
pub mod orient;
pub mod stl;

#[allow(unused_imports)]
pub(crate) use mitcad_model_base::exchange::FaceMeshes;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::exchange::MeshTolerance;
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::exchange::TriangleMesh;
