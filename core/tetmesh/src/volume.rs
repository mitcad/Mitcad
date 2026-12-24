// SPDX-License-Identifier: MIT
//! The volume mesher behind one interface: a checked surface and the sizes
//! in, quadratic tetrahedra with their boundary triangles' faces out. The
//! one implementation today is FieldCraft's ([`crate::fieldcraft`]).

use std::fmt;
use std::sync::Arc;

use fieldcraft_model::progress::Progress;
use mitcad_vec3::Vec3;

use crate::sizes::MeshSizes;
use crate::surface::SurfaceMesh;

/// A boundary triangle: an element's face on a face of the body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundaryTriangle {
    pub element: usize,
    /// The element's face opposite this corner (`mitcad_fea::mesh::TET10_FACES`).
    pub local: usize,
    /// The body's face (an index of the surface's faces).
    pub face: u32,
}

/// A body's tet10 mesh as the volume mesher makes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VolumeMesh {
    pub nodes: Vec<Vec3>,
    /// Corners positively oriented, then the mid-edge nodes in the order
    /// of `mitcad_fea::mesh::TET10_EDGES`.
    pub elements: Vec<[usize; 10]>,
    pub boundary: Vec<BoundaryTriangle>,
    /// The largest element size used (mm).
    pub size: f64,
    /// Curved edges kept straight (or curved part of the way) so that their
    /// elements stay valid.
    pub straightened: usize,
    /// Boundary nodes left between the triangulation and their face's
    /// exact surface, or a free-form face's reference triangulation, where
    /// moving them would have spoilt an element.
    pub unsnapped: usize,
    /// Stages that stopped early, in words.
    pub notes: Vec<String>,
}

/// Why a body was not meshed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MeshError {
    /// Its surface cannot be meshed, in words.
    Surface(String),
    /// The mesher failed or reached a limit, in words.
    Failed(String),
    Cancelled,
}

impl fmt::Display for MeshError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Surface(words) | Self::Failed(words) => f.write_str(words),
            Self::Cancelled => f.write_str("the meshing was canceled"),
        }
    }
}

impl std::error::Error for MeshError {}

/// The cancel flag of a meshing run, shared by the bodies meshed at the
/// same time; the volume mesher's loops check it.
#[derive(Clone, Debug)]
pub struct MeshControl {
    progress: Arc<Progress>,
}

impl Default for MeshControl {
    fn default() -> Self {
        Self::new()
    }
}

impl MeshControl {
    pub fn new() -> Self {
        Self {
            progress: Progress::new(),
        }
    }

    /// Asks every mesher using this control to stop: they end with
    /// [`MeshError::Cancelled`] soon after.
    pub fn cancel(&self) {
        self.progress.cancel();
    }

    pub fn is_cancelled(&self) -> bool {
        self.progress.is_cancelled()
    }

    pub(crate) fn check(&self) -> Result<(), MeshError> {
        if self.is_cancelled() {
            Err(MeshError::Cancelled)
        } else {
            Ok(())
        }
    }

    /// The stage the mesher using this control is in, in FieldCraft's
    /// words, and how far into it (a round or pass number; 0 when the stage
    /// does not count): what the diagnosis times
    /// ([`crate::diagnosis::run_report`]).
    pub(crate) fn stage(&self) -> (String, f64) {
        let state = self.progress.snapshot();
        (state.stage, state.done)
    }

    /// Runs `f` with this control's cancel flag installed for FieldCraft's
    /// loops on this thread.
    pub(crate) fn scoped<R>(&self, f: impl FnOnce() -> R) -> R {
        fieldcraft_model::progress::scoped(Some(Arc::clone(&self.progress)), f)
    }
}

/// A volume mesher.
pub trait VolumeMesher: Sync {
    /// The tet10 mesh of a checked surface ([`SurfaceMesh::check`]):
    /// boundary nodes on their faces' exact surfaces where those are
    /// analytic, on the triangulation otherwise.
    fn mesh(
        &self,
        surface: &SurfaceMesh,
        sizes: &MeshSizes,
        control: &MeshControl,
    ) -> Result<VolumeMesh, MeshError>;
}
