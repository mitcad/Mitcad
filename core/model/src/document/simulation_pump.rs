// SPDX-License-Identifier: MIT
//! Pump studies of the document (mitcad#6075; the data in
//! `crate::simulation::pump`): the impeller read off the study's bodies
//! where the design places them, the study's calculation as a job of its
//! own, and its results in the session and in the results folder.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use mitcad_pump::Control;

use super::{Document, ModelError, invalid};
use crate::kernel::Kernel;
use crate::simulation::blades::{BladeSurface, DEVIATION_SHARE};
use crate::simulation::cache::ResultsFolder;
use crate::simulation::light_results::SessionResults;
use crate::simulation::pump::{
    PumpResults, StudyImpeller, StudyPump, impeller_key, pump_key, read_study_impeller, solve_pump,
};
use crate::simulation::{SimulationStudy, StudyKind};

/// The pump results of this session.
pub type PumpSession = SessionResults<PumpResults>;

/// An impeller read in this session, with the key of what it was read from.
#[derive(Debug)]
pub struct KeyedImpeller {
    key: String,
    impeller: Arc<StudyImpeller>,
}

/// See [`KeyedImpeller`]: the last of each study.
type ImpellerSession = SessionResults<KeyedImpeller>;

/// What solving a pump study did.
#[derive(Debug, Clone)]
pub struct PumpReport {
    pub results: Arc<PumpResults>,
    /// Taken from the results folder or the session without solving.
    pub from_cache: bool,
    /// The results file written, if a folder was given.
    pub file: Option<PathBuf>,
}

/// A pump study prepared for solving: its current results, or the job that
/// solves it.
pub enum PreparedPump {
    Current(PumpReport),
    Job(Box<PumpSolveJob>),
}

/// A pump study's calculation with everything it needs from the document:
/// run on any thread, it reports its progress, stops soon after `cancel`,
/// and puts its results into the document's session results and the results
/// folder.
pub struct PumpSolveJob {
    study: String,
    values: StudyPump,
    key: String,
    impeller_key: String,
    surface: BladeSurface,
    folder: Option<ResultsFolder>,
    results: Arc<PumpSession>,
    readings: Arc<ImpellerSession>,
    cancel: AtomicBool,
    progress: Mutex<Option<f64>>,
}

impl PumpSolveJob {
    /// The study's name.
    pub fn study(&self) -> &str {
        &self.study
    }

    /// Asks the job to stop: it ends with "the analysis was cancelled"
    /// soon after.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// The fraction done; none before it starts.
    pub fn progress(&self) -> Option<f64> {
        *self.lock_progress()
    }

    fn lock_progress(&self) -> MutexGuard<'_, Option<f64>> {
        self.progress.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Reads the impeller (unless this session has) and calculates.
    pub fn run(&self) -> Result<PumpReport, String> {
        let name = &self.study;
        let in_words = |e: String| format!("{name}: {e}");
        let report = |fraction: f64| *self.lock_progress() = Some(fraction);
        report(0.0);
        let first_half = |fraction: f64| report(0.5 * fraction);
        let second_half = |fraction: f64| report(0.5 + 0.5 * fraction);
        let control = Control::none().with_cancel(&self.cancel);
        let known = self.readings.get(name);
        let impeller = match known.filter(|r| r.key == self.impeller_key) {
            Some(known) => Arc::clone(&known.impeller),
            None => {
                let read = read_study_impeller(
                    &self.values,
                    &self.surface,
                    &control.with_progress(&first_half),
                )
                .map_err(in_words)?;
                keep_impeller(&self.readings, name, &self.impeller_key, read)
            }
        };
        let results = solve_pump(
            &self.values,
            self.key.clone(),
            &impeller,
            &control.with_progress(&second_half),
        )
        .map_err(in_words)?;
        let file = match &self.folder {
            Some(folder) => Some(
                folder
                    .write_light(&results)
                    .map_err(|e| in_words(format!("the results cannot be cached: {e}")))?,
            ),
            None => None,
        };
        let results = Arc::new(results);
        self.results.put(name, Arc::clone(&results));
        report(1.0);
        Ok(PumpReport {
            results,
            from_cache: false,
            file,
        })
    }
}

fn keep_impeller(
    session: &ImpellerSession,
    study: &str,
    key: &str,
    read: StudyImpeller,
) -> Arc<StudyImpeller> {
    let impeller = Arc::new(read);
    let keyed = KeyedImpeller {
        key: key.to_owned(),
        impeller: Arc::clone(&impeller),
    };
    session.put(study, Arc::new(keyed));
    impeller
}

impl<K: Kernel> Document<K> {
    /// A pump study by name; one of another kind is refused.
    fn pump_study(&self, name: &str) -> Result<&SimulationStudy, ModelError> {
        let study = self.simulation_study(name)?;
        if study.kind != StudyKind::Pump {
            return Err(invalid(format!("{name} is not a pump study")));
        }
        Ok(study)
    }

    /// The key of a pump study's results.
    pub(super) fn pump_study_key(&self, study: &SimulationStudy) -> String {
        pump_key(&study.pump, &self.propeller_bodies(study))
    }

    /// The impeller of a pump study as MitCad reads it off its bodies: read
    /// once and kept in the session until the bodies or the axis change.
    /// Refused in words when no impeller is found.
    pub fn simulation_impeller(&self, name: &str) -> Result<Arc<StudyImpeller>, ModelError> {
        let study = self.pump_study(name)?;
        let key = impeller_key(&study.pump, &self.propeller_bodies(study));
        let session = self.side_cache::<ImpellerSession>();
        if let Some(known) = session.get(name).filter(|r| r.key == key) {
            return Ok(Arc::clone(&known.impeller));
        }
        let surface = self.blade_surface(study, DEVIATION_SHARE)?;
        let read = read_study_impeller(&study.pump, &surface, &Control::none())
            .map_err(|e| invalid(format!("{name}: {e}")))?;
        Ok(keep_impeller(&session, name, &key, read))
    }

    /// What keeps a pump study from being solved, in words. What is wrong
    /// with the impeller itself is told when it is read
    /// ([`Document::simulation_impeller`], the solve).
    pub(super) fn pump_problems(&self, study: &SimulationStudy) -> Vec<String> {
        let mut problems = self.gone_simulation_bodies(study);
        problems.extend(study.pump.problems());
        problems
    }

    /// The last results of a pump study in this session, current or not.
    pub fn pump_results(&self, name: &str) -> Option<Arc<PumpResults>> {
        self.side_cache::<PumpSession>().get(name)
    }

    /// A pump study's current results: from this session, else from
    /// `folder` (then kept in the session); None when neither has them.
    pub fn current_pump_results(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<Option<Arc<PumpResults>>, ModelError> {
        let key = self.pump_study_key(self.pump_study(name)?);
        if let Some(results) = self.pump_results(name).filter(|r| r.key == key) {
            return Ok(Some(results));
        }
        let Some(folder) = folder else {
            return Ok(None);
        };
        let read = folder
            .read_light::<PumpResults>(&key)
            .map_err(|e| invalid(format!("{name}: the results cache cannot be read: {e}")))?;
        Ok(read.map(|results| {
            let results = Arc::new(results);
            self.side_cache::<PumpSession>()
                .put(name, Arc::clone(&results));
            results
        }))
    }

    /// What solving a pump study needs from the document, taken on its
    /// thread: its problems (refused in words), its current results when
    /// the session or `folder` has them, else its bodies' surfaces in a job
    /// that reads the impeller and calculates on any thread.
    pub fn prepare_pump_solve(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<PreparedPump, ModelError> {
        let study = self.pump_study(name)?;
        let problems = self.pump_problems(study);
        if !problems.is_empty() {
            return Err(invalid(format!(
                "{name} cannot be solved: {}",
                problems.join("; ")
            )));
        }
        if let Some(results) = self.current_pump_results(name, folder)? {
            return Ok(PreparedPump::Current(PumpReport {
                results,
                from_cache: true,
                file: None,
            }));
        }
        Ok(PreparedPump::Job(Box::new(PumpSolveJob {
            study: name.to_owned(),
            values: study.pump.clone(),
            key: self.pump_study_key(study),
            impeller_key: impeller_key(&study.pump, &self.propeller_bodies(study)),
            surface: self
                .blade_surface(study, DEVIATION_SHARE)
                .map_err(|e| invalid(format!("{name}: {e}")))?,
            folder: folder.cloned(),
            results: self.side_cache::<PumpSession>(),
            readings: self.side_cache::<ImpellerSession>(),
            cancel: AtomicBool::new(false),
            progress: Mutex::new(None),
        })))
    }
}
