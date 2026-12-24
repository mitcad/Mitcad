// SPDX-License-Identifier: MIT
//! Test flights of the design (mitcad#6077): the aircraft of a study and
//! the flight prepared from it. A flight holds copies, so the document
//! stays free while it runs; it changes nothing in the design and is no
//! undo step.

use mitcad_flight::{Aircraft, FlightSession, from_aerodynamics};
use mitcad_vec3 as v3;

use super::{Document, ModelError, invalid};
use crate::kernel::Kernel;
use crate::simulation::SimulationStudy;
use crate::simulation::flight::{StudyFlight, flies, propeller_engine};
use crate::simulation::propeller::PropellerShape;

impl<K: Kernel> Document<K> {
    /// The aircraft of an aerodynamics study, ready to fly, with the
    /// propeller `settings` names: from the model the study's own results
    /// are calculated with, so it needs no solve. Refused in words when the
    /// study is of another kind, its bodies are no aircraft, its mass is not
    /// known, or the propeller study is not solved.
    pub fn simulation_aircraft(
        &self,
        name: &str,
        settings: &StudyFlight,
    ) -> Result<Aircraft, ModelError> {
        if !flies(self.simulation_study(name)?.kind) {
            return Err(invalid(format!(
                "{name} cannot fly: only an aerodynamics study gives the air forces of a flight"
            )));
        }
        let words = |e: String| invalid(format!("{name}: {e}"));
        // First what costs nothing to refuse.
        let propeller = match &settings.propeller {
            None => None,
            Some(from) => {
                let results = self.current_propeller_results(from, None)?.ok_or_else(|| {
                    words(format!(
                        "solve the propeller study {from} first: its propeller pulls the aircraft"
                    ))
                })?;
                Some((self.simulation_study(from)?, results))
            }
        };
        let model = self.simulation_aircraft_model(name)?;
        let center = model.aircraft.mass.map(|mass| mass.center);
        let mut aircraft = from_aerodynamics(model).map_err(|e| words(e.to_string()))?;
        if let (Some((study, results)), Some(center)) = (propeller, center) {
            let frame = self.simulation_surfaces(name)?.read.frame;
            let inertia = self.rotor_inertia(study, &results.shape);
            let speed = study.propeller.rotation_speed;
            let engine = propeller_engine(&results, speed, &frame, center, inertia)
                .map_err(|e| words(format!("{}: {e}", study.name)))?;
            aircraft.engines.push(engine);
        }
        Ok(aircraft)
    }

    /// The inertia of a propeller study's bodies about its axis (kg·m²); a
    /// body without a volume weighs nothing here.
    fn rotor_inertia(&self, study: &SimulationStudy, shape: &PropellerShape) -> f64 {
        let axis = shape.thrust_direction;
        study
            .bodies
            .iter()
            .filter_map(|body| {
                let placed = self.simulation_body_shape(body)?.ok()?;
                let density = self.simulation_material(study, body).density;
                let own = self.kernel().physical_properties(&placed, density).ok()?;
                let about = v3::dot(axis, own.inertia.map(|row| v3::dot(row, axis)));
                let away = v3::cross(v3::sub(own.center_of_mass, shape.axis.origin), axis);
                Some(1e-6 * (about + own.mass * v3::dot(away, away)))
            })
            .sum()
    }

    /// A flight of a study's aircraft from the study's flight settings, or
    /// from `start` in their place.
    pub fn prepare_flight(
        &self,
        name: &str,
        start: Option<&StudyFlight>,
    ) -> Result<FlightSession, ModelError> {
        let settings = start.unwrap_or(&self.simulation_study(name)?.flight);
        settings
            .check_values()
            .map_err(|e| invalid(format!("{name}: {e}")))?;
        let aircraft = self.simulation_aircraft(name, settings)?;
        settings
            .session(aircraft)
            .map_err(|e| invalid(format!("{name}: {e}")))
    }
}
