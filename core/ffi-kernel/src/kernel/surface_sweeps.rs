// SPDX-License-Identifier: MIT
//! Surface modelling, surface sweeps: surface bodies swept from chains of
//! sketch curves and a sweep's walls without its caps
//! (`geometry/include/mitcad/geometry/surface_sweeps.hpp`, mitcad#455).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    unsafe extern "C++" {
        include!("bridge/surface_sweeps.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;
        type SweepCurve = crate::kernel::sweeps::ffi::SweepCurve;
        type SweepInput = crate::kernel::sweeps::ffi::SweepInput;
        type ShapeList = crate::kernel::shape::ffi::ShapeList;
        type Frame = crate::kernel::profile::ffi::Frame;

        /// The shape's faces but the feature's faces in the roles.
        fn open_faces(shape: &Shape, feature: &str, roles: &[String]) -> Result<SharedPtr<Shape>>;
        /// The chains (`chains[i]` curves each, one after another) moved by
        /// `shift` (x, y, z) and swept from `-two` to `one` along
        /// `direction`.
        fn extrude_sheet(
            feature: &str,
            curves: &[SweepCurve],
            chains: &[usize],
            shift: &[f64],
            direction: &[f64],
            one: f64,
            two: f64,
        ) -> Result<SharedPtr<Shape>>;
        /// The chains extruded with leaning walls (mitcad#6980):
        /// `distances` along `direction` and against it, their `tapers`,
        /// left and right seen against `view`, `left` per chain.
        #[allow(clippy::too_many_arguments)]
        fn extrude_leaning_sheet(
            feature: &str,
            curves: &[SweepCurve],
            chains: &[usize],
            shift: &[f64],
            direction: &[f64],
            distances: &[f64],
            tapers: &[f64],
            view: &[f64],
            left: &[bool],
        ) -> Result<SharedPtr<Shape>>;
        /// The chains turned about the axis through `origin` along
        /// `direction` by `angle1` and `angle2` the other way.
        fn revolve_sheet(
            feature: &str,
            curves: &[SweepCurve],
            chains: &[usize],
            origin: &[f64],
            direction: &[f64],
            angle1: f64,
            angle2: f64,
        ) -> Result<SharedPtr<Shape>>;
        /// The chains swept along the input's path from where it crosses
        /// the frame's plane, with the input's extents, orientation, fixed
        /// binormal (mitcad#6994), guide rails, guide surfaces (their bodies
        /// in `bodies`), twist, taper and end scale (mitcad#6975).
        fn sweep_sheet(
            feature: &str,
            frame: &Frame,
            curves: &[SweepCurve],
            chains: &[usize],
            input: &SweepInput,
            bodies: &ShapeList,
        ) -> Result<SharedPtr<Shape>>;
        /// A surface through the sections (one chain each); `merge_tangent`:
        /// each chain's tangent curves joined first (mitcad#2162).
        fn loft_sheet(
            feature: &str,
            curves: &[SweepCurve],
            chains: &[usize],
            ruled: bool,
            closed: bool,
            merge_tangent: bool,
        ) -> Result<SharedPtr<Shape>>;
        /// The chains moved by the screw motion about the axis (x, y, z,
        /// dx, dy, dz) that rises `pitch` per turn for `revolutions` turns
        /// (mitcad#1777), moving out `growth` per turn, with the ends
        /// (start flat, start transition, end transition, end flat;
        /// radians; mitcad#1797).
        #[allow(clippy::too_many_arguments)]
        fn helix_sheet(
            feature: &str,
            curves: &[SweepCurve],
            chains: &[usize],
            axis: &[f64],
            pitch: f64,
            revolutions: f64,
            left_handed: bool,
            growth: f64,
            ends: &[f64],
        ) -> Result<SharedPtr<Shape>>;
    }
}

use cxx::SharedPtr;
use mitcad_model::{GuideSurface, KernelError, PathCurve, SweepSpec};

use super::abandon::abandonable;
use super::{Shape, failed, profile, sweeps};

/// The chains swept with the spec's options (mitcad#6975), along guide
/// surfaces when there are some.
pub fn sweep_sheet(
    spec: &SweepSpec<'_>,
    chain_curves: &[Vec<PathCurve>],
    surfaces: &[GuideSurface<'_, SharedPtr<Shape>>],
) -> Result<SharedPtr<Shape>, KernelError> {
    let (curves, counts) = chains(chain_curves);
    let (input, bodies) = sweeps::sweep_input(spec, surfaces, None)?;
    // OCCT's pipe shell does not look at its progress range (mitcad#1922).
    let feature = spec.feature.to_string();
    let frame = profile::frame(&spec.frame);
    abandonable(move || {
        ffi::sweep_sheet(
            &feature,
            &frame,
            &curves,
            &counts,
            &input,
            &sweeps::shape_list(&bodies),
        )
        .map_err(failed)
    })
}

/// The chains' curves one after another and how many each has.
pub(crate) fn chains(chains: &[Vec<PathCurve>]) -> (Vec<sweeps::ffi::SweepCurve>, Vec<usize>) {
    (
        chains.iter().flatten().map(sweeps::curve).collect(),
        chains.iter().map(Vec::len).collect(),
    )
}
