// SPDX-License-Identifier: MIT
//! A nonlinear study's kept load steps while it is solved (mitcad#6969):
//! the solver keeps its steps here ([`StepKeeper`]), and whoever asks sees
//! them as results that reach only so far
//! (`Document::live_simulation_results`). At the end the solver takes them
//! back, so the steps are in memory once.

use std::sync::{Arc, Mutex, MutexGuard};

use mitcad_fea::store::StoredResults;
use mitcad_fea::{
    ContactResults, Increment, KeptStep, Method, NonlinearResults, NonlinearSummary, SolvedSoFar,
    StaticSolution, StepKeeper,
};

use super::study_bodies::StudyBodies;

/// The load steps kept so far of a solve that runs.
pub struct LiveSteps {
    key: String,
    /// The bodies' names, by the mesh's body numbers, and which of the
    /// study's each is.
    bodies: Vec<String>,
    study_bodies: StudyBodies,
    mesh_info: String,
    kept: Mutex<Kept>,
}

#[derive(Default)]
struct Kept {
    results: Option<Arc<StoredResults>>,
    /// Steps kept while somebody read the results: they join them later, so
    /// that neither waits for the other and nothing is copied.
    waiting: Vec<KeptStep>,
    increments: Vec<Increment>,
    solver: Option<(Method, u64, String, Option<String>)>,
    /// How many steps are kept, and the load factor of the last one.
    count: usize,
    load: f64,
}

impl LiveSteps {
    /// None kept yet, of the inputs `key` names.
    pub fn new(
        key: String,
        bodies: Vec<String>,
        study_bodies: StudyBodies,
        mesh_info: String,
    ) -> Self {
        Self {
            key,
            bodies,
            study_bodies,
            mesh_info,
            kept: Mutex::default(),
        }
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        match self.kept.lock() {
            Ok(kept) => kept,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// The results so far: the kept steps as their cases. None before the
    /// first step, and once the solver has taken the steps back.
    pub fn results(&self) -> Option<Arc<StoredResults>> {
        let mut kept = self.kept();
        kept.join();
        kept.results.clone()
    }

    /// How many steps are kept and the load factor of the last one; none
    /// while [`LiveSteps::results`] has none.
    pub fn reached(&self) -> Option<(usize, f64)> {
        let kept = self.kept();
        kept.results.is_some().then_some((kept.count, kept.load))
    }

    /// The results of the first step.
    fn first(&self, step: KeptStep, so_far: &SolvedSoFar) -> StoredResults {
        let mut results = StoredResults {
            key: self.key.clone(),
            mesh: so_far.mesh.clone(),
            bodies: self.bodies.clone(),
            mesh_info: self.mesh_info.clone(),
            solution: StaticSolution {
                cases: Vec::new(),
                method: so_far.method,
                dofs: so_far.dofs,
                memory: so_far.memory,
                device: so_far.device.to_owned(),
                gpu_full: so_far.gpu_full.map(str::to_owned),
            },
            eigen: None,
            thermal: None,
            nonlinear: Some(NonlinearResults {
                summary: NonlinearSummary {
                    large_displacements: so_far.large_displacements,
                    load_case: so_far.load_case.to_owned(),
                    factors: Vec::new(),
                    increments: so_far.increments.to_vec(),
                    stopped: None,
                },
                plastic_strain: Vec::new(),
            }),
            contact: None,
            structural: None,
            topology: None,
            printed: None,
            impact: None,
            vibration: None,
        };
        self.study_bodies.write(&mut results);
        add(&mut results, step);
        results
    }
}

impl Kept {
    /// The waiting steps put into the results, unless somebody reads them.
    fn join(&mut self) {
        if self.waiting.is_empty() {
            return;
        }
        let Some(results) = self.results.as_mut().and_then(Arc::get_mut) else {
            return;
        };
        for step in self.waiting.drain(..) {
            add(results, step);
        }
        if let Some(nonlinear) = &mut results.nonlinear {
            nonlinear.summary.increments = std::mem::take(&mut self.increments);
        }
        if let Some((method, memory, device, gpu_full)) = self.solver.take() {
            results.solution.method = method;
            results.solution.memory = memory;
            results.solution.device = device;
            results.solution.gpu_full = gpu_full;
        }
    }
}

/// Another step as the results' last case.
fn add(results: &mut StoredResults, step: KeptStep) {
    results.solution.cases.push(step.result);
    if let Some(nonlinear) = &mut results.nonlinear {
        nonlinear.summary.factors.push(step.factor);
        nonlinear.plastic_strain.extend(step.plastic_strain);
    }
    if let Some(contact) = step.contact {
        results
            .contact
            .get_or_insert_with(ContactResults::default)
            .cases
            .push(contact);
    }
}

impl StepKeeper for LiveSteps {
    fn keep(&self, step: KeptStep, so_far: &SolvedSoFar) {
        let mut kept = self.kept();
        kept.count += 1;
        kept.load = step.factor;
        if kept.results.is_none() {
            kept.results = Some(Arc::new(self.first(step, so_far)));
            return;
        }
        kept.waiting.push(step);
        kept.increments = so_far.increments.to_vec();
        kept.solver = Some((
            so_far.method,
            so_far.memory,
            so_far.device.to_owned(),
            so_far.gpu_full.map(str::to_owned),
        ));
        kept.join();
    }

    fn take(&self) -> Vec<KeptStep> {
        let kept = std::mem::take(&mut *self.kept());
        // Moved out; copied only while somebody reads them this moment.
        let Some(results) = kept.results.map(Arc::unwrap_or_clone) else {
            return kept.waiting;
        };
        let (factors, plastic) = results
            .nonlinear
            .map_or_else(Default::default, |nonlinear| {
                (nonlinear.summary.factors, nonlinear.plastic_strain)
            });
        let mut plastic = plastic.into_iter();
        let mut contacts = results
            .contact
            .map(|contact| contact.cases)
            .unwrap_or_default()
            .into_iter();
        let mut steps: Vec<KeptStep> = results
            .solution
            .cases
            .into_iter()
            .zip(factors)
            .map(|(result, factor)| KeptStep {
                factor,
                result,
                plastic_strain: plastic.next(),
                contact: contacts.next(),
            })
            .collect();
        steps.extend(kept.waiting);
        steps
    }
}
