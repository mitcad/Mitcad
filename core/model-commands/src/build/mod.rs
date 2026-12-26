// SPDX-License-Identifier: MIT
//! The part of `mitcad_model::build` that lives in this crate.

// A slot connector's hole frames on its holes (mitcad#3653).
pub mod hole_frames;
pub use crate::build::hole_frames::{HoleFit, ON_HOLE, hole_fit, hole_frame_problems};

// What this crate's files read of the model and of the crates below it, at the paths they had there.
#[allow(unused_imports)]
pub(crate) use mitcad_model::internal::for_model_commands::build::meta::BuildMeta;
#[allow(unused_imports)]
pub(crate) use mitcad_vec3::cross;
pub(crate) mod geometry {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::build::geometry::parts;
    #[allow(unused_imports)]
    pub(crate) use mitcad_vec3::{Vec3 as V3, add, scale, sub};
}
pub(crate) mod meta {
    #[allow(unused_imports)]
    pub(crate) use mitcad_model::internal::for_model_commands::build::meta::BuildMeta;
}
