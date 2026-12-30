// SPDX-License-Identifier: MIT
//! The analysis' errors: each one says plainly what is wrong and names the
//! entity (body, element, node, support, load) it concerns.

use std::fmt;

/// Why an analysis refused or stopped.
#[derive(Clone, Debug, PartialEq)]
pub enum FeaError {
    /// The mesh is not usable: an index out of range, a node no element
    /// uses, an element inverted or flat.
    InvalidMesh(String),
    /// A body's material lacks a value the analysis needs, or has one out
    /// of range (`"Young's modulus not given for Aluminum 6061"`).
    Material(String),
    /// A support or load is not usable: it selects nothing in the mesh,
    /// or its values contradict another one.
    Setup(String),
    /// A body is not held against rigid-body motion: the motions it can
    /// still make (`"move along X"`, `"rotate about Z"`).
    Unconstrained {
        /// The body's name.
        body: String,
        /// The free motions, in words.
        motions: Vec<String>,
    },
    /// The stiffness matrix is singular although every body is held: a
    /// mechanism inside the mesh (a free node, a loose part of a body).
    Singular {
        /// The node of the degree of freedom where the factorisation met
        /// a zero pivot.
        node: usize,
        /// Its component in the node's basis (0, 1, 2).
        component: usize,
    },
    /// The iterative solver did not reach its tolerance.
    NotConverged {
        /// Iterations run.
        iterations: usize,
        /// The relative residual reached.
        residual: f64,
    },
    /// The model needs more memory than the analysis may use.
    TooLarge {
        /// Degrees of freedom of the system.
        dofs: usize,
        /// Bytes the chosen solver would need.
        needed: u64,
        /// Bytes allowed (`SolverSettings::memory_limit`).
        limit: u64,
    },
    /// The computer had no memory left for the next part of the analysis,
    /// although the model's size was allowed (mitcad#7364).
    NoMemory,
    /// The caller cancelled the analysis.
    Cancelled,
    /// A stored results file cannot be read: what is wrong with it.
    Damaged(String),
    /// The eigenvalue solver of a modal or buckling analysis (mitcad#1335,
    /// section 8) did not reach its tolerance for every mode asked for.
    EigenNotConverged {
        /// Modes that converged.
        found: usize,
        /// Modes asked for.
        wanted: usize,
    },
    /// The GPU backend (mitcad#3282) failed: no GPU when one was asked
    /// for, or the device stopped while solving.
    Gpu(GpuFailure),
}

/// Why the GPU backend failed (mitcad#3282).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GpuFailure {
    /// The GPU was asked for and the machine has none that computes.
    Unavailable,
    /// The model does not fit in the GPU's memory or buffers.
    TooLarge,
    /// Nor does the computer have the memory to solve it on the CPU in the
    /// GPU's place (mitcad#7295).
    NeitherFits,
    /// The device reported an error or was lost while solving: its own
    /// words, for the log (the message says what to do instead).
    Stopped(String),
}

impl fmt::Display for FeaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FeaError::InvalidMesh(text) => write!(f, "invalid mesh: {text}"),
            FeaError::Material(text) | FeaError::Setup(text) => f.write_str(text),
            FeaError::Unconstrained { body, motions } => {
                write!(f, "body {body} can {}", join_words(motions))
            }
            FeaError::Singular { node, component } => write!(
                f,
                "the stiffness is singular at node {node} (component {component}): a part of the mesh is not held"
            ),
            FeaError::NotConverged {
                iterations,
                residual,
            } => write!(
                f,
                "the iterative solver did not converge in {iterations} iterations (relative residual {residual:.3e})"
            ),
            FeaError::TooLarge {
                dofs,
                needed,
                limit,
            } => write!(
                f,
                "the model is too large: {dofs} degrees of freedom need {} MiB, {} MiB allowed",
                needed.div_ceil(1 << 20),
                limit / (1 << 20)
            ),
            FeaError::NoMemory => {
                f.write_str("the computer has too little free memory for this analysis")
            }
            FeaError::Cancelled => f.write_str("the analysis was canceled"),
            FeaError::Damaged(text) => write!(f, "the stored results are damaged: {text}"),
            FeaError::EigenNotConverged { found, wanted } => write!(
                f,
                "the eigenvalue solver found only {found} of the {wanted} modes asked for: ask for fewer modes"
            ),
            FeaError::Gpu(GpuFailure::Unavailable) => {
                f.write_str("no GPU that can solve is available on this computer")
            }
            FeaError::Gpu(GpuFailure::TooLarge) => f.write_str(
                "the model does not fit in the GPU's memory: turn off the GPU for simulation in Preferences to solve on the CPU",
            ),
            FeaError::Gpu(GpuFailure::NeitherFits) => f.write_str(
                "the model fits neither in the GPU's memory nor in the computer's free memory",
            ),
            FeaError::Gpu(GpuFailure::Stopped(_)) => f.write_str(
                "the GPU stopped while solving: turn off the GPU for simulation in Preferences to solve on the CPU",
            ),
        }
    }
}

impl std::error::Error for FeaError {}

/// `a`, `a and b`, `a, b and c`.
pub(crate) fn join_words(words: &[String]) -> String {
    match words {
        [] => String::new(),
        [one] => one.clone(),
        [head @ .., last] => format!("{} and {last}", head.join(", ")),
    }
}
