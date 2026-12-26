// SPDX-License-Identifier: MIT
//! Flatten (mitcad#6260; `geometry/include/mitcad/geometry/flatten.hpp`):
//! faces of a body laid flat as one net, a surface body in one plane.

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    /// The flat body and its folds: each one's edge by its name in the body
    /// and its angle (radians, above 0 towards the side the net is seen
    /// from).
    struct FlattenedNet {
        body: SharedPtr<Shape>,
        fold_edges: Vec<String>,
        fold_angles: Vec<f64>,
    }

    unsafe extern "C++" {
        include!("bridge/flatten.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;

        /// `geometry::flatten_faces`: every face where `faces` is empty;
        /// `seam` three numbers, or none.
        fn flatten_faces(
            feature: &str,
            body: &Shape,
            faces: &[String],
            cut_edges: &[String],
            seam: &[f64],
            on_xy: bool,
        ) -> Result<FlattenedNet>;
    }
}

use cxx::SharedPtr;
use mitcad_model::kernel::{FlattenFold, FlattenSpec, Flattened, KernelError};
use mitcad_model::{EdgeName, FeatureUid};

use super::{Shape, failed, occt};

/// [`mitcad_model::kernel::Kernel::flatten_faces`] with OCCT.
pub fn flatten_faces(
    feature: FeatureUid,
    body: &SharedPtr<Shape>,
    spec: &FlattenSpec<'_>,
) -> Result<Flattened<SharedPtr<Shape>>, KernelError> {
    let faces: Vec<String> = spec.faces.iter().map(ToString::to_string).collect();
    let cut_edges: Vec<String> = spec.cut_edges.iter().map(ToString::to_string).collect();
    let seam = spec.seam.map_or_else(Vec::new, |p| p.to_vec());
    let net = ffi::flatten_faces(
        &feature.to_string(),
        occt(body)?,
        &faces,
        &cut_edges,
        &seam,
        spec.on_xy,
    )
    .map_err(failed)?;
    if net.body.is_null() {
        return Err(KernelError::failed("flatten gave no body"));
    }
    // (An edge between faces without names has none: its fold is not told.)
    let folds = net
        .fold_edges
        .iter()
        .zip(&net.fold_angles)
        .filter_map(|(edge, angle)| {
            edge.parse::<EdgeName>().ok().map(|edge| FlattenFold {
                edge,
                angle: *angle,
            })
        })
        .collect();
    Ok(Flattened {
        shape: net.body,
        folds,
    })
}
