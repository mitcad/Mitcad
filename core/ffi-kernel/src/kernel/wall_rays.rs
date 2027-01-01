// SPDX-License-Identifier: MIT
//! Walls measured on a body's exact faces (mitcad#8036;
//! `core/cpp/bridge/wall_rays.cpp`): what Print Analysis asks for the places
//! its mesh finds near a limit and for the thinnest one.

use mitcad_model::kernel::{ExactWall, WallFace, WallFound, WallMeasure, WallProbe};

use super::{KernelError, Shape, failed};

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    /// [`mitcad_model::kernel::WallProbe`].
    struct WallRayProbe {
        from: [f64; 3],
        to: [f64; 3],
        face: usize,
        exit: usize,
        within: f64,
    }

    /// [`mitcad_model::kernel::WallFound`]: `state` 0 a wall, 1 none there,
    /// 2 no way out of a solid found.
    #[derive(Clone, Copy)]
    struct WallRayFound {
        state: u8,
        distance: f64,
        from: [f64; 3],
        to: [f64; 3],
    }

    unsafe extern "C++" {
        include!("bridge/wall_rays.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;

        type WallRays;

        /// The faces of `shape` for rays through its material, or through
        /// what is round it.
        fn wall_rays(shape: &Shape, outside: bool) -> Result<UniquePtr<WallRays>>;
        /// Per face: 0 a plane, 1 another surface, 2 a mesh.
        fn faces(self: &WallRays) -> Vec<u8>;
        fn walls(self: &WallRays, probes: &[WallRayProbe]) -> Result<Vec<WallRayFound>>;
        fn narrowest(self: &WallRays, probes: &[WallRayProbe]) -> Result<Vec<WallRayFound>>;
    }
}

struct Walls(cxx::UniquePtr<ffi::WallRays>);

/// [`mitcad_model::Kernel::wall_measure`].
pub(super) fn measure(shape: &Shape, outside: bool) -> Result<Box<dyn WallMeasure>, KernelError> {
    let rays = ffi::wall_rays(shape, outside).map_err(failed)?;
    if rays.is_null() {
        return Err(KernelError::failed("no faces to measure walls on"));
    }
    Ok(Box::new(Walls(rays)))
}

fn probes(probes: &[WallProbe]) -> Vec<ffi::WallRayProbe> {
    probes
        .iter()
        .map(|p| ffi::WallRayProbe {
            from: p.from,
            to: p.to,
            face: p.face,
            exit: p.exit,
            within: p.within,
        })
        .collect()
}

fn wall(found: &ffi::WallRayFound) -> ExactWall {
    ExactWall {
        distance: found.distance,
        from: found.from,
        to: found.to,
    }
}

impl WallMeasure for Walls {
    fn faces(&self) -> Vec<WallFace> {
        self.0
            .faces()
            .into_iter()
            .map(|kind| match kind {
                0 => WallFace::Plane,
                1 => WallFace::Curved,
                _ => WallFace::Mesh,
            })
            .collect()
    }

    fn walls(&self, at: &[WallProbe]) -> Result<Vec<WallFound>, KernelError> {
        let found = self.0.walls(&probes(at)).map_err(failed)?;
        Ok(found
            .iter()
            .map(|found| match found.state {
                0 => WallFound::Wall(wall(found)),
                1 => WallFound::NoWall,
                _ => WallFound::Missed,
            })
            .collect())
    }

    fn narrowest(&self, at: &[WallProbe]) -> Result<Vec<Option<ExactWall>>, KernelError> {
        let found = self.0.narrowest(&probes(at)).map_err(failed)?;
        Ok(found
            .iter()
            .map(|found| (found.state == 0).then(|| wall(found)))
            .collect())
    }
}
