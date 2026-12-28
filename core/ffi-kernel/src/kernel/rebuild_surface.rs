// SPDX-License-Identifier: MIT
//! Rebuild Surface (mitcad#6976;
//! `geometry/include/mitcad/geometry/rebuild_surface.hpp`): B-spline faces of
//! a surface body fitted again with fewer control points, or a chosen degree
//! and spans, within a tolerance.

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    /// What became of a face: `outcome` 0 rebuilt, 1 another surface type,
    /// 2 the fewest control points already, 3 none within the tolerance;
    /// its control points along U and V, and the largest deviation with
    /// where it is.
    struct RebuiltFaceData {
        face: String,
        outcome: u8,
        before: [i32; 2],
        after: [i32; 2],
        deviation: f64,
        at: [f64; 3],
    }

    struct RebuiltBody {
        body: SharedPtr<Shape>,
        faces: Vec<RebuiltFaceData>,
    }

    unsafe extern "C++" {
        include!("bridge/rebuild_surface.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;

        /// `geometry::rebuild_surface`: every face where `faces` is empty;
        /// `degree` 0 for the automatic way; `continuity` 0 G0, 1 G1, 2 G2.
        fn rebuild_surface(
            body: &Shape,
            faces: &[String],
            tolerance: f64,
            degree: i32,
            spans_u: i32,
            spans_v: i32,
            continuity: u8,
        ) -> Result<RebuiltBody>;
    }
}

use cxx::SharedPtr;
use mitcad_model::FaceName;
use mitcad_model::kernel::{
    FaceRebuild, KernelError, RebuildOutcome, RebuildSpans, RebuildSpec, RebuiltSurface,
};

use super::{Shape, failed, occt, surface_fills};

/// [`mitcad_model::kernel::Kernel::rebuild_surface`] with OCCT.
pub fn rebuild_surface(
    body: &SharedPtr<Shape>,
    faces: &[FaceName],
    spec: &RebuildSpec,
) -> Result<RebuiltSurface<SharedPtr<Shape>>, KernelError> {
    let names: Vec<String> = faces.iter().map(ToString::to_string).collect();
    let whole = |value: u32| i32::try_from(value).unwrap_or(i32::MAX);
    let chosen = spec.chosen.unwrap_or(RebuildSpans {
        degree: 0,
        u: 0,
        v: 0,
    });
    let rebuilt = ffi::rebuild_surface(
        occt(body)?,
        &names,
        spec.tolerance,
        whole(chosen.degree),
        whole(chosen.u),
        whole(chosen.v),
        surface_fills::continuity(spec.continuity),
    )
    .map_err(failed)?;
    if rebuilt.body.is_null() {
        return Err(KernelError::failed("the rebuilt surface has no body"));
    }
    let counts = |c: [i32; 2]| c.map(|n| u32::try_from(n).unwrap_or(0));
    let faces = rebuilt
        .faces
        .iter()
        .map(|row| FaceRebuild {
            face: row.face.clone(),
            outcome: match row.outcome {
                0 => RebuildOutcome::Rebuilt,
                2 => RebuildOutcome::Fewest,
                3 => RebuildOutcome::NoneWithin,
                _ => RebuildOutcome::OtherSurface,
            },
            before: counts(row.before),
            after: counts(row.after),
            deviation: row.deviation,
            at: row.at,
        })
        .collect();
    Ok(RebuiltSurface {
        shape: rebuilt.body,
        faces,
    })
}
