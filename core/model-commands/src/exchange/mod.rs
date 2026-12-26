// SPDX-License-Identifier: MIT
//! The part of `mitcad_model::exchange` that lives in this crate.

// URDF robot descriptions for ROS 2 in a package folder (mitcad#2100).
pub mod urdf;
pub use crate::exchange::urdf::{UrdfExported, UrdfOptions, UrdfPlan};

// What this crate's files read of the model and of the crates below it, at the paths they had there.
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::exchange::{
    BaseInput, body_failure, invalid, kernel_error, unique_name,
};
#[allow(unused_imports)]
pub(crate) use mitcad_model_base::exchange::{
    BodyKind, FaceMeshes, ImportBody, MeshTolerance, Refinement, TriangleMesh,
};
#[allow(unused_imports)]
pub(crate) use mitcad_model_leaves::exchange::stl;
