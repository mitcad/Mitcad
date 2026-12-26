// SPDX-License-Identifier: MIT
//! The volume mesher behind one interface: a checked surface and the sizes
//! in, quadratic tetrahedra with their boundary triangles' faces out. The
//! one implementation today is FieldCraft's ([`crate::fieldcraft`]).

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError, Weak};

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

/// What the mesher does to a body, in the order it does it: a step for
/// each of its stages ([`MeshControl::step`], mitcad#6747).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MeshStep {
    /// The body's surface read in the mesher's form.
    Surface,
    /// The surface divided to the elements' sizes.
    SurfaceSizing,
    /// The volume filled with tetrahedra between the surface's points.
    Fill,
    /// The size field, and the edges shorter than it taken out.
    Sizing,
    /// Points added where the elements are too large, in rounds.
    Refine,
    /// The worst elements improved, in passes.
    Improve,
    /// The boundary's points onto the exact surfaces, and the edges curved.
    Fit,
    /// The finished elements' shapes improved, in rounds, and checked.
    Smooth,
}

/// The cancel flag and the progress of a meshing run; the volume mesher's
/// loops check the flag. Bodies meshed at the same time each have a control
/// of their own ([`Self::for_body`]), so that each tells its own step, and
/// the control they come from cancels them all.
#[derive(Clone, Debug)]
pub struct MeshControl {
    progress: Arc<Progress>,
    /// The controls made by [`Self::for_body`] that are still in use.
    bodies: Arc<Mutex<Vec<Weak<Progress>>>>,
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
            bodies: Arc::default(),
        }
    }

    /// The control of one body meshed under this one: its step is its own,
    /// and cancelling this one, before or after, cancels it too.
    pub fn for_body(&self) -> Self {
        let body = Self::new();
        let mut bodies = self.bodies.lock().unwrap_or_else(PoisonError::into_inner);
        bodies.retain(|b| b.strong_count() > 0);
        bodies.push(Arc::downgrade(&body.progress));
        // A cancel sets its flag before it takes the list: it either finds
        // this body there or is seen here.
        if self.is_cancelled() {
            body.progress.cancel();
        }
        body
    }

    /// Asks every mesher using this control, or a body's control of it, to
    /// stop: they end with [`MeshError::Cancelled`] soon after.
    pub fn cancel(&self) {
        self.progress.cancel();
        let bodies = self.bodies.lock().unwrap_or_else(PoisonError::into_inner);
        for body in bodies.iter().filter_map(Weak::upgrade) {
            body.cancel();
        }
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

    /// The step the mesher using this control is at, and its round or pass
    /// from 1, 0 where it does not count: for the user, who sees that a
    /// long meshing goes on (mitcad#6747). None in a stage that is not one
    /// of the mesher's own.
    pub fn step(&self) -> Option<(MeshStep, u32)> {
        let (stage, done) = self.stage();
        let step = crate::fieldcraft::step_of(&stage)?;
        Some((step, done.max(0.0) as u32))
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
