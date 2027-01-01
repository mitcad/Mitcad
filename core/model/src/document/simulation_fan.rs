// SPDX-License-Identifier: MIT
//! Fan studies of the document (mitcad#8138; the data in
//! `crate::simulation::fan`): the fan read off the study's bodies, its results,
//! and its curve for the fans of cooling studies that name it. Its reading, its
//! calculation and its results in the session and the folder go as a propeller
//! study's (`simulation_propeller.rs`, by `RotorStudy`).

use std::sync::Arc;

use super::simulation_propeller::{PreparedRotor, RotorReport, RotorSolveJob};
use super::{Document, ModelError, invalid};
use crate::fingerprint::Fingerprint;
use crate::kernel::Kernel;
use crate::simulation::cache::ResultsFolder;
use crate::simulation::fan::{FanReading, FanResults, StudyFan};
use crate::simulation::rotor_study::RotorStudy;
use crate::simulation::{SimulationStudy, StudyKind};

/// What solving a fan study did.
pub type FanReport = RotorReport<FanResults>;

/// A fan study prepared for solving.
pub type PreparedFan = PreparedRotor<StudyFan>;

/// A fan study's calculation with everything it needs from the document.
pub type FanSolveJob = RotorSolveJob<StudyFan>;

impl<K: Kernel> Document<K> {
    /// The fan of a fan study as MitCad finds it on its bodies: read once and
    /// kept in the session until the bodies or what the user set about them
    /// change. Refused in words when none is found. With `set` in place of
    /// what the study has set, as a panel shows it before the study takes it.
    pub fn simulation_fan(
        &self,
        name: &str,
        set: Option<&StudyFan>,
    ) -> Result<Arc<FanReading>, ModelError> {
        let (study, own) = self.rotor_study::<StudyFan>(name)?;
        let values = set.unwrap_or(own);
        values.check(study).map_err(invalid)?;
        self.rotor_blades_with(study, values)
    }

    /// The key of a fan study's results.
    pub(super) fn fan_study_key(&self, study: &SimulationStudy) -> String {
        study.fan.key(&self.propeller_bodies(study))
    }

    /// The last results of a fan study in this session, current or not.
    pub fn fan_results(&self, name: &str) -> Option<Arc<FanResults>> {
        self.rotor_results::<StudyFan>(name)
    }

    /// A fan study's current results
    /// ([`Document::current_propeller_results`]).
    pub fn current_fan_results(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<Option<Arc<FanResults>>, ModelError> {
        self.current_rotor_results::<StudyFan>(name, folder)
    }

    /// What solving a fan study needs from the document
    /// ([`Document::prepare_propeller_solve`]).
    pub fn prepare_fan_solve(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<PreparedFan, ModelError> {
        self.prepare_rotor_solve(name, folder)
    }

    /// A fan study by name that a cooling study's fan takes its curve from.
    fn curve_study(&self, name: &str) -> Option<&SimulationStudy> {
        self.simulation_study(name)
            .ok()
            .filter(|study| study.kind == StudyKind::Fan)
    }

    /// What keeps the fans of a cooling study that name fan studies from having
    /// their curves, in words.
    pub(super) fn fan_curve_problems(&self, study: &SimulationStudy) -> Vec<String> {
        let mut problems = Vec::new();
        for (fan, source) in study.cooling.fan_studies() {
            match self.curve_study(source) {
                None => problems.push(format!("{}: there is no fan study {source}", fan.name)),
                Some(found) => problems.extend(
                    self.rotor_problems(found, &found.fan)
                        .into_iter()
                        .map(|why| format!("{}: {source} cannot be solved: {why}", fan.name)),
                ),
            }
        }
        problems
    }

    /// The key of a cooling study with those of the fan studies its fans name.
    pub(super) fn fan_curves_key(&self, base: String, study: &SimulationStudy) -> String {
        let mut fingerprint = Fingerprint::new("simulation-cooling-fan-studies-v1");
        fingerprint.str(&base);
        let mut any = false;
        for (_, source) in study.cooling.fan_studies() {
            any = true;
            let key = self
                .curve_study(source)
                .map(|found| self.fan_study_key(found));
            fingerprint.str(&key.unwrap_or_default());
        }
        if any {
            format!("{:032x}", fingerprint.finish())
        } else {
            base
        }
    }

    /// The study with the curves of the fan studies its fans name in the fans'
    /// place, each fan study solved here when it has no current results: that
    /// takes about as long as reading its bodies.
    pub(super) fn with_fan_curves(
        &self,
        study: &SimulationStudy,
        folder: Option<&ResultsFolder>,
    ) -> Result<SimulationStudy, ModelError> {
        let mut study = study.clone();
        for fan in &mut study.cooling.fans {
            let Some(source) = fan.study.take() else {
                continue;
            };
            let results = match self.prepare_fan_solve(&source, folder)? {
                PreparedFan::Current(report) => report.results,
                PreparedFan::Job(job) => {
                    job.run()
                        .map_err(|e| invalid(format!("{}: {e}", fan.name)))?
                        .results
                }
            };
            fan.curve = results.cooling_curve();
        }
        Ok(study)
    }
}
