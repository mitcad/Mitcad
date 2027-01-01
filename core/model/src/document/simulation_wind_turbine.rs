// SPDX-License-Identifier: MIT
//! Wind turbine studies of the document (mitcad#8139; the data in
//! `crate::simulation::wind_turbine`): the side the wind comes from, found
//! once for the blades read, and the study's results. Its blades, its
//! calculation and its results in the session and the folder are a propeller
//! study's (`simulation_propeller.rs`, by `RotorStudy`).

use std::sync::Arc;

use mitcad_propeller::{BladeReading, Control};

use super::simulation_propeller::{PreparedRotor, RotorReport, RotorSolveJob};
use super::{Document, ModelError, invalid};
use crate::kernel::Kernel;
use crate::simulation::SimulationStudy;
use crate::simulation::cache::ResultsFolder;
use crate::simulation::light_results::SessionResults;
use crate::simulation::rotor_study::RotorStudy;
use crate::simulation::wind_turbine::{StudyWindTurbine, WindFacing, WindTurbineResults};

/// What solving a wind turbine study did.
pub type WindTurbineReport = RotorReport<WindTurbineResults>;

/// A wind turbine study prepared for solving.
pub type PreparedWindTurbine = PreparedRotor<StudyWindTurbine>;

/// A wind turbine study's calculation with everything it needs from the
/// document.
pub type WindTurbineSolveJob = RotorSolveJob<StudyWindTurbine>;

/// Where the wind comes from in this session's studies, with the key of what
/// it was found for.
struct KeyedFacing {
    key: String,
    facing: WindFacing,
}

type FacingSession = SessionResults<KeyedFacing>;

impl<K: Kernel> Document<K> {
    /// The blades of a wind turbine study as MitCad finds them on its bodies,
    /// and where the wind comes from: found once until the bodies or what the
    /// user set about them change. Refused in words when no rotor is found.
    pub fn simulation_wind(
        &self,
        name: &str,
    ) -> Result<(Arc<BladeReading>, WindFacing), ModelError> {
        self.simulation_wind_with(name, None)
    }

    /// The same with `set` in place of what the study has set, as a panel
    /// shows it before the study takes it.
    pub fn simulation_wind_with(
        &self,
        name: &str,
        set: Option<&StudyWindTurbine>,
    ) -> Result<(Arc<BladeReading>, WindFacing), ModelError> {
        let (study, own) = self.rotor_study::<StudyWindTurbine>(name)?;
        let values = set.unwrap_or(own);
        values.check(study).map_err(invalid)?;
        let blades = self.rotor_blades_with(study, values)?;
        let key = format!(
            "{} {}",
            values.blade_key(&self.propeller_bodies(study)),
            values.wind_from_other_side
        );
        let session = self.side_cache::<FacingSession>();
        let id = study.identity.id();
        if let Some(known) = session.get(id).filter(|known| known.key == key) {
            return Ok((blades, known.facing));
        }
        let facing = WindFacing::find(values, &blades, &Control::none())
            .map_err(|e| invalid(format!("{name}: {e}")))?;
        session.put(id, Arc::new(KeyedFacing { key, facing }));
        Ok((blades, facing))
    }

    /// The key of a wind turbine study's results.
    pub(super) fn wind_turbine_study_key(&self, study: &SimulationStudy) -> String {
        study.wind_turbine.key(&self.propeller_bodies(study))
    }

    /// The last results of a wind turbine study in this session, current or
    /// not.
    pub fn wind_turbine_results(&self, name: &str) -> Option<Arc<WindTurbineResults>> {
        self.rotor_results::<StudyWindTurbine>(name)
    }

    /// A wind turbine study's current results
    /// ([`Document::current_propeller_results`]).
    pub fn current_wind_turbine_results(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<Option<Arc<WindTurbineResults>>, ModelError> {
        self.current_rotor_results::<StudyWindTurbine>(name, folder)
    }

    /// What solving a wind turbine study needs from the document
    /// ([`Document::prepare_propeller_solve`]).
    pub fn prepare_wind_turbine_solve(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<PreparedWindTurbine, ModelError> {
        self.prepare_rotor_solve(name, folder)
    }
}
