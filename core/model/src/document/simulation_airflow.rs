// SPDX-License-Identifier: MIT
//! Airflow studies in the document (mitcad#6076; the study's data in
//! `crate::simulation::airflow`): the bodies' surfaces for the solver, what
//! a solve will take, the results' key and the solve itself, as a job that
//! runs on any thread. Its results are the session's by study name, as the
//! finite element results are, beside them.
//!
//! The kernel's triangles come first at a deviation of half a millimetre,
//! which gives the bodies' size and so the cells', then again at a quarter
//! of a cell when that is finer.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use mitcad_flow::{Control, Ended, Estimate, Numbers, Problem, Progress, Results, Tunnel};

use super::{Document, ModelError, invalid};
use crate::exchange::MeshTolerance;
use crate::kernel::Kernel;
use crate::simulation::airflow::{StudyAirflow, airflow_key};
use crate::simulation::cache::ResultsFolder;
use crate::simulation::{SimulationStudy, StudyKind};

/// The first triangles' deviation (mm).
const ROUGH: f64 = 0.5;
/// The finest deviation asked of the kernel (mm).
const FINEST: f64 = 0.002;
/// The largest angle between neighbouring triangles (radians).
const ANGLE: f64 = 0.3;

/// A study's airflow results with the key of their inputs.
#[derive(Debug, Clone)]
pub struct AirflowResults {
    pub key: String,
    pub results: Arc<Results>,
}

/// The airflow results solved or read in this session, by study name.
#[derive(Default)]
pub struct AirflowSession {
    by_study: Mutex<HashMap<String, AirflowResults>>,
}

impl AirflowSession {
    fn get(&self, study: &str) -> Option<AirflowResults> {
        lock(&self.by_study).get(study).cloned()
    }

    fn put(&self, study: &str, results: AirflowResults) {
        lock(&self.by_study).insert(study.to_owned(), results);
    }

    /// Puts back what a study had, or nothing.
    fn restore(&self, study: &str, before: Option<AirflowResults>) {
        let mut map = lock(&self.by_study);
        match before {
            Some(results) => map.insert(study.to_owned(), results),
            None => map.remove(study),
        };
    }
}

/// What solving an airflow study did.
#[derive(Debug, Clone)]
pub struct AirflowReport {
    pub results: Arc<Results>,
    pub key: String,
    /// Taken from the results folder or the session without solving.
    pub from_cache: bool,
    /// The results file written, if a folder was given.
    pub file: Option<PathBuf>,
}

/// An airflow study prepared for solving.
pub enum PreparedAirflow {
    Current(AirflowReport),
    Job(Box<AirflowSolveJob>),
}

/// An airflow study's solve with everything it needs from the document:
/// run on any thread, stopped by [`AirflowSolveJob::cancel`], which keeps
/// what there is once the air has passed the bodies.
pub struct AirflowSolveJob {
    name: String,
    key: String,
    problem: Problem,
    folder: Option<ResultsFolder>,
    session: Arc<AirflowSession>,
    cancel: AtomicBool,
    progress: Mutex<Option<Progress>>,
    gpu: bool,
    live: bool,
}

impl<K: Kernel> Document<K> {
    fn airflow_study(&self, name: &str) -> Result<&SimulationStudy, ModelError> {
        let study = self.simulation_study(name)?;
        if study.kind == StudyKind::Airflow {
            Ok(study)
        } else {
            Err(invalid(format!("{name} is not an airflow study")))
        }
    }

    /// What keeps an airflow study from being solved, in words.
    pub(super) fn airflow_check(&self, study: &SimulationStudy) -> Vec<String> {
        let mut problems = self.gone_simulation_bodies(study);
        problems.extend(study.airflow.problems());
        problems
    }

    /// The key of an airflow study's results with the design as it is now.
    pub(super) fn airflow_results_key(&self, study: &SimulationStudy) -> String {
        let bodies: Vec<_> = study
            .bodies
            .iter()
            .map(|b| (b.body, self.body_version(b.body).unwrap_or(0)))
            .collect();
        airflow_key(
            study,
            &bodies,
            &self.simulation_body_placements(&study.bodies),
        )
    }

    /// The study's bodies as triangles in the design.
    fn airflow_bodies(
        &self,
        study: &SimulationStudy,
        deviation: f64,
    ) -> Result<Vec<Vec<[[f64; 3]; 3]>>, ModelError> {
        let tolerance = MeshTolerance {
            deviation,
            angle: ANGLE,
            face_triangles: 0,
            max_edge: 0.0,
        };
        study
            .bodies
            .iter()
            .map(|body| {
                let name = self.simulation_body_label(study, body);
                let shape = self
                    .simulation_body_shape(body)
                    .ok_or_else(|| invalid(format!("body {name} is gone")))?
                    .map_err(|e| {
                        invalid(format!(
                            "body {name} cannot be placed where its component is: {e}"
                        ))
                    })?;
                let mesh = self
                    .kernel()
                    .triangle_mesh(&shape, &tolerance)
                    .map_err(|e| invalid(format!("body {name} cannot be triangulated: {e}")))?;
                Ok(mesh
                    .triangles
                    .iter()
                    .map(|t| t.map(|v| mesh.vertices[v as usize]))
                    .collect())
            })
            .collect()
    }

    /// The solver's problem and its tunnel, refused in words while the
    /// study's check finds problems or the solver cannot take it.
    fn airflow_problem(
        &self,
        study: &SimulationStudy,
        exact: bool,
    ) -> Result<(Problem, Tunnel), ModelError> {
        let name = &study.name;
        let problems = self.airflow_check(study);
        if !problems.is_empty() {
            return Err(invalid(format!(
                "{name} cannot be solved: {}",
                problems.join("; ")
            )));
        }
        let of = |deviation: f64| -> Result<(Problem, Tunnel), ModelError> {
            let problem = study
                .airflow
                .problem(self.airflow_bodies(study, deviation)?)
                .map_err(|e| invalid(format!("{name} cannot be solved: {e}")))?;
            let tunnel = Tunnel::new(&problem)
                .map_err(|e| invalid(format!("{name} cannot be solved: {e}")))?;
            Ok((problem, tunnel))
        };
        let (problem, tunnel) = of(ROUGH)?;
        let wanted = 0.25 * tunnel.numbers.cell_size;
        if exact && wanted < ROUGH {
            of(wanted.max(FINEST))
        } else {
            Ok((problem, tunnel))
        }
    }

    /// What solving an airflow study will take, and the numbers of its
    /// flow; `gpu`: whether the GPU may be used.
    pub fn airflow_estimate(
        &self,
        name: &str,
        gpu: bool,
    ) -> Result<(Numbers, Estimate), ModelError> {
        self.airflow_estimate_with(name, None, gpu)
    }

    /// The same with `wind` in place of the study's, before the study takes
    /// it: refused as the study would refuse it.
    pub fn airflow_estimate_with(
        &self,
        name: &str,
        wind: Option<&StudyAirflow>,
        gpu: bool,
    ) -> Result<(Numbers, Estimate), ModelError> {
        let mut study = self.airflow_study(name)?.clone();
        if let Some(wind) = wind {
            study.airflow = wind.clone();
            study.check().map_err(invalid)?;
        }
        let (_, tunnel) = self.airflow_problem(&study, false)?;
        Ok((tunnel.numbers, mitcad_flow::estimate(&tunnel, gpu)))
    }

    /// The last airflow results of a study in this session, current or not;
    /// while it is solved in the background, the flow so far.
    pub fn airflow_results(&self, name: &str) -> Option<AirflowResults> {
        self.side_cache::<AirflowSession>().get(name)
    }

    /// Gives a copy of the design ([`Document::fork`]) the results the study
    /// has in the design it was made of: they are current there as long as
    /// the study's key is theirs.
    pub(super) fn take_airflow_results(&self, name: &str, results: AirflowResults) {
        self.side_cache::<AirflowSession>().put(name, results);
    }

    /// A study's current airflow results: from this session, else from
    /// `folder` (then kept in the session).
    pub fn current_airflow_results(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<Option<AirflowResults>, ModelError> {
        let key = self.airflow_results_key(self.airflow_study(name)?);
        if let Some(found) = self.airflow_results(name).filter(|r| r.key == key) {
            return Ok(Some(found));
        }
        let Some(folder) = folder else {
            return Ok(None);
        };
        let read = folder
            .read_airflow(&key)
            .map_err(|e| invalid(format!("{name}: the results cache cannot be read: {e}")))?;
        Ok(read.map(|results| {
            let found = AirflowResults {
                key,
                results: Arc::new(results),
            };
            self.side_cache::<AirflowSession>().put(name, found.clone());
            found
        }))
    }

    /// Solves an airflow study on this thread ([`Document::prepare_airflow_solve`]).
    pub fn solve_airflow_study(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
        gpu: bool,
    ) -> Result<AirflowReport, ModelError> {
        match self.prepare_airflow_solve(name, folder)? {
            PreparedAirflow::Current(report) => Ok(report),
            PreparedAirflow::Job(mut job) => {
                job.set_gpu(gpu);
                job.run().map_err(invalid)
            }
        }
    }

    /// What solving an airflow study needs from the document, taken on its
    /// thread: its current results when the session or `folder` has them (a
    /// solve that was stopped is solved again), else a job.
    pub fn prepare_airflow_solve(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<PreparedAirflow, ModelError> {
        let study = self.airflow_study(name)?;
        let problems = self.airflow_check(study);
        if !problems.is_empty() {
            return Err(invalid(format!(
                "{name} cannot be solved: {}",
                problems.join("; ")
            )));
        }
        if let Some(found) = self
            .current_airflow_results(name, folder)?
            .filter(|r| matches!(r.results.ended, Ended::Settled | Ended::Longest))
        {
            return Ok(PreparedAirflow::Current(AirflowReport {
                results: found.results,
                key: found.key,
                from_cache: true,
                file: None,
            }));
        }
        let (problem, _) = self.airflow_problem(study, true)?;
        Ok(PreparedAirflow::Job(Box::new(AirflowSolveJob {
            name: name.to_owned(),
            key: self.airflow_results_key(study),
            problem,
            folder: folder.cloned(),
            session: self.side_cache::<AirflowSession>(),
            cancel: AtomicBool::new(false),
            progress: Mutex::new(None),
            gpu: true,
            live: false,
        })))
    }
}

impl AirflowSolveJob {
    /// The study's name.
    pub fn study(&self) -> &str {
        &self.name
    }

    /// Whether the solver may use the GPU (the user's preference).
    pub fn set_gpu(&mut self, allowed: bool) {
        self.gpu = allowed;
    }

    /// Whether the flow so far is put into the session's results every few
    /// seconds, for the view to show as it develops.
    pub fn set_live(&mut self, live: bool) {
        self.live = live;
    }

    /// Asks the job to stop: soon after it ends with what there is, or with
    /// "the analysis was cancelled" when the air has not yet passed the
    /// bodies.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// How far it is; none before it steps.
    pub fn progress(&self) -> Option<Progress> {
        *lock(&self.progress)
    }

    /// Solves on this thread.
    pub fn run(&self) -> Result<AirflowReport, String> {
        let name = &self.name;
        let before = self.session.get(name);
        let report = |progress: Progress| *lock(&self.progress) = Some(progress);
        let show = |results: Results| {
            self.session.put(
                name,
                AirflowResults {
                    key: self.key.clone(),
                    results: Arc::new(results),
                },
            );
        };
        let mut control = Control::none()
            .with_cancel(&self.cancel)
            .with_progress(&report)
            .with_gpu(self.gpu);
        if self.live {
            control = control.with_live(&show);
        }
        let results = match mitcad_flow::solve(&self.problem, &control) {
            Ok(results) => Arc::new(results),
            Err(e) => {
                // What the view showed while it ran goes.
                self.session.restore(name, before);
                return Err(format!("{name}: {e}"));
            }
        };
        let file = match &self.folder {
            Some(folder) => Some(
                folder
                    .write_airflow(&self.key, &results)
                    .map_err(|e| format!("{name}: the results cannot be cached: {e}"))?,
            ),
            None => None,
        };
        self.session.put(
            name,
            AirflowResults {
                key: self.key.clone(),
                results: Arc::clone(&results),
            },
        );
        Ok(AirflowReport {
            results,
            key: self.key.clone(),
            from_cache: false,
            file,
        })
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}
