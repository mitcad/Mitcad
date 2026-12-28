// SPDX-License-Identifier: MIT
//! The load steps a nonlinear analysis keeps, seen while it runs
//! (mitcad#6969): the analysis hands each one over as it is kept
//! ([`crate::Control::with_steps`]) and takes them all back at its end, so
//! that what shows them meanwhile needs no second copy of the results.

use std::cell::RefCell;

use crate::analysis::StaticResult;
use crate::contact_analysis::ContactCase;
use crate::mesh::Mesh;
use crate::nonlinear::Increment;
use crate::solver::Method;

/// A kept load step's results.
#[derive(Clone, Debug, PartialEq)]
pub struct KeptStep {
    /// The load factor there (1: the full load).
    pub factor: f64,
    /// Its displacements, strains, stresses and reactions, named
    /// [`crate::nonlinear::step_name`].
    pub result: StaticResult,
    /// The equivalent plastic strain at every element's ten nodes; none when
    /// no body is plastic.
    pub plastic_strain: Option<Vec<[f64; 10]>>,
    /// Its contacts that open and slide; none without such contacts.
    pub contact: Option<ContactCase>,
}

/// What else is known of a nonlinear analysis when it keeps a step.
#[derive(Clone, Copy, Debug)]
pub struct SolvedSoFar<'a> {
    pub mesh: &'a Mesh,
    /// Whether displacements are large.
    pub large_displacements: bool,
    /// The load case applied.
    pub load_case: &'a str,
    /// Every increment tried so far, in order.
    pub increments: &'a [Increment],
    /// The solver used, its equations, the bytes it holds, its device and
    /// the GPU that was too small for it (mitcad#7295).
    pub method: Method,
    pub dofs: usize,
    pub memory: u64,
    pub device: &'a str,
    pub gpu_full: Option<&'a str>,
}

/// Where a nonlinear analysis keeps its load steps while it runs.
pub trait StepKeeper {
    /// Another step is kept.
    fn keep(&self, step: KeptStep, so_far: &SolvedSoFar);
    /// Gives every step back, in the order kept: the analysis is done.
    fn take(&self) -> Vec<KeptStep>;
}

/// The analysis' own keeper, when nobody looks at the steps.
#[derive(Default)]
pub(crate) struct OwnSteps(RefCell<Vec<KeptStep>>);

impl StepKeeper for OwnSteps {
    fn keep(&self, step: KeptStep, _so_far: &SolvedSoFar) {
        self.0.borrow_mut().push(step);
    }

    fn take(&self) -> Vec<KeptStep> {
        self.0.take()
    }
}
