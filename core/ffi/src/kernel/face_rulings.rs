// SPDX-License-Identifier: MIT
//! Sketches on general cones and cylinders (mitcad#4290;
//! `geometry/include/mitcad/geometry/face_rulings.hpp`): how a face is made
//! of straight lines, regions raised on such a face and bands along curves
//! on it.

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    /// `geometry::FaceRulings`: `kind` 0 plane, 1 cone, 2 cylinder, 3
    /// tangent, 4 twisted, 5 bent; the curve across the lines a B-spline
    /// (flat knots, no weights when not rational).
    struct FaceRulingsOutput {
        kind: u8,
        apex: [f64; 3],
        direction: [f64; 3],
        degree: u32,
        /// x0, y0, z0, x1, ...
        poles: Vec<f64>,
        weights: Vec<f64>,
        knots: Vec<f64>,
        point: [f64; 3],
        normal: [f64; 3],
    }

    unsafe extern "C++" {
        include!("bridge/face_rulings.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;
        type SweepCurve = crate::kernel::sweeps::ffi::SweepCurve;

        /// How the face (its first piece) is made of straight lines.
        fn face_rulings(shape: &Shape, face: &str) -> Result<FaceRulingsOutput>;

        /// The regions raised on the face by `offset` along its normals:
        /// region i is named `keys[i]` and has `loops[i]` loops, loop j
        /// `sizes[j]` of the curves in order (`geometry::face_emboss`);
        /// `tops` empty, or a tapered region's top curves (mitcad#4312), one
        /// for each of `curves`.
        #[allow(clippy::too_many_arguments)]
        fn face_emboss(
            feature: &str,
            body: &Shape,
            face: &str,
            keys: &[String],
            loops: &[u32],
            sizes: &[u32],
            curves: &[SweepCurve],
            tops: &[SweepCurve],
            offset: f64,
        ) -> Result<SharedPtr<Shape>>;

        /// A band named `names[i]` between `from[i]` and `to[i]` each
        /// (`geometry::ruled_bands`).
        fn ruled_bands(
            feature: &str,
            names: &[String],
            from: &[SweepCurve],
            to: &[SweepCurve],
        ) -> Result<SharedPtr<Shape>>;
    }
}

use cxx::SharedPtr;
use mitcad_model::kernel::{
    Curve3, FaceEmbossSpec, FaceRulingKind, FaceRulings, KernelError, RuledBand,
};
use mitcad_model::{FeatureUid, PathCurve};

use super::{Shape, failed, occt, sweeps};

/// [`mitcad_model::kernel::Kernel::face_rulings`] with OCCT.
pub fn face_rulings(
    shape: &SharedPtr<Shape>,
    face: &mitcad_model::topo::FaceName,
) -> Result<FaceRulings, KernelError> {
    let out = ffi::face_rulings(occt(shape)?, &face.to_string()).map_err(failed)?;
    let kind = match out.kind {
        0 => FaceRulingKind::Plane,
        1 => FaceRulingKind::Cone { apex: out.apex },
        2 => FaceRulingKind::Cylinder {
            direction: out.direction,
        },
        3 => FaceRulingKind::Tangent,
        4 => FaceRulingKind::Twisted,
        _ => FaceRulingKind::Bent,
    };
    let across = if out.poles.is_empty() {
        Curve3::Point(out.point)
    } else {
        Curve3::BSpline {
            degree: out.degree,
            poles: out.poles.chunks(3).map(|p| [p[0], p[1], p[2]]).collect(),
            weights: out.weights.clone(),
            knots: out.knots.clone(),
        }
    };
    Ok(FaceRulings {
        kind,
        across,
        point: out.point,
        normal: out.normal,
    })
}

fn sweep_curve(name: &str, curve: &Curve3) -> sweeps::ffi::SweepCurve {
    sweeps::curve(&PathCurve {
        name: name.to_owned(),
        curve: curve.clone(),
    })
}

/// [`mitcad_model::kernel::Kernel::face_emboss`] with OCCT.
pub fn face_emboss(
    spec: &FaceEmbossSpec<'_, SharedPtr<Shape>>,
) -> Result<SharedPtr<Shape>, KernelError> {
    let mut keys = Vec::new();
    let mut loops = Vec::new();
    let mut sizes = Vec::new();
    let mut curves = Vec::new();
    let mut tops = Vec::new();
    // A tapered region's tops (mitcad#4312): every region has them, or none.
    let tapered = spec.regions.iter().any(|region| !region.tops.is_empty());
    for region in spec.regions {
        keys.push(region.key.clone());
        loops.push(region.loops.len() as u32);
        if tapered && region.tops.len() != region.loops.len() {
            return Err(KernelError::Failed(
                "a tapered region on the face has a top for each of its loops".to_owned(),
            ));
        }
        for (index, curves_of_loop) in region.loops.iter().enumerate() {
            sizes.push(curves_of_loop.len() as u32);
            curves.extend(
                curves_of_loop
                    .iter()
                    .map(|c| sweep_curve(&c.name, &c.curve)),
            );
            if tapered {
                let top = &region.tops[index];
                if top.len() != curves_of_loop.len() {
                    return Err(KernelError::Failed(
                        "a tapered loop on the face has a top curve for each of its curves"
                            .to_owned(),
                    ));
                }
                tops.extend(top.iter().map(|c| sweep_curve(&c.name, &c.curve)));
            }
        }
    }
    ffi::face_emboss(
        &spec.feature.to_string(),
        occt(spec.body)?,
        &spec.face.to_string(),
        &keys,
        &loops,
        &sizes,
        &curves,
        &tops,
        spec.offset,
    )
    .map_err(failed)
}

/// [`mitcad_model::kernel::Kernel::ruled_bands`] with OCCT.
pub fn ruled_bands(
    feature: FeatureUid,
    bands: &[RuledBand],
) -> Result<SharedPtr<Shape>, KernelError> {
    let names: Vec<String> = bands.iter().map(|b| b.name.clone()).collect();
    let from: Vec<sweeps::ffi::SweepCurve> = bands
        .iter()
        .map(|b| sweep_curve(&b.name, &b.from))
        .collect();
    let to: Vec<sweeps::ffi::SweepCurve> =
        bands.iter().map(|b| sweep_curve(&b.name, &b.to)).collect();
    ffi::ruled_bands(&feature.to_string(), &names, &from, &to).map_err(failed)
}
