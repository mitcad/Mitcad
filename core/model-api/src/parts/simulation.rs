// SPDX-License-Identifier: MIT
//! Simulation studies, and the shapes and data they are made for: wings,
//! airfoils, propellers, fans, flow data: a part of the api (`parts.rs`).

use crate::dispatch::CommandFamily;
use crate::*;

/// The queries answered here.
macro_rules! simulation_queries {
    () => {
        Query::SimulationStudies { .. }
            | Query::SimulationCheck { .. }
            | Query::SimulationResults { .. }
            | Query::SimulationCache { .. }
            | Query::SimulationField { .. }
            | Query::SimulationTopologyShape { .. }
            | Query::SimulationMesh { .. }
            | Query::SimulationReport { .. }
            | Query::SimulationGlyphs { .. }
            | Query::SimulationMeshBody { .. }
            | Query::SimulationPrint { .. }
            | Query::SimulationBlade { .. }
            | Query::SimulationFan { .. }
            | Query::SimulationAirflowEstimate { .. }
            | Query::SimulationFlowLines { .. }
            | Query::SimulationVortices { .. }
            | Query::SimulationSectionCurve { .. }
            | Query::SimulationPathCurve { .. }
            | Query::SimulationElement { .. }
            | Query::SimulationCoolingEstimate { .. }
            | Query::SimulationImpeller { .. }
            | Query::SimulationSurfaces { .. }
            | Query::SimulationFlight { .. }
            | Query::SimulationFlightModes { .. }
            | Query::SimulationAirForces { .. }
            | Query::LoudspeakerBox { .. }
            | Query::LoudspeakerCrossover { .. }
            | Query::LoudspeakerEstimate { .. }
            | Query::LoudspeakerPicture { .. }
            | Query::SimulationParameters { .. }
            | Query::SimulationComparison { .. }
            | Query::SimulationRange { .. }
            | Query::SimulationRangeEstimate { .. }
            | Query::SimulationMeshEstimate { .. }
            | Query::SimulationFatigueCurve { .. }
            | Query::SimulationLoadHistory { .. }
            | Query::AirfoilProfile { .. }
            | Query::RubberFit { .. }
            | Query::SimulationBodiesOff { .. }
            | Query::WingSections { .. }
            | Query::WingInfo { .. }
            | Query::WingStructureInfo { .. }
            | Query::WingProduction { .. }
            | Query::WingStructureComparison { .. }
            | Query::FlowData { .. }
            | Query::PropellerBlade { .. }
            | Query::Fan { .. }
            | Query::FanStart { .. }
            | Query::DriverData { .. }
            | Query::DriverFile { .. }
    };
}
pub(crate) use simulation_queries;

pub(super) fn answer<K: Kernel>(doc: &Document<K>, query: Query) -> Result<Value, ApiError> {
    Ok(match query {
        // Simulation studies (mitcad#1335).
        Query::SimulationStudies => simulation::studies_json(doc),
        Query::SimulationCheck(query) => simulation::check_json(doc, &query)?,
        Query::SimulationResults(query) => {
            simulation_experimental::marked(simulation::results_json(doc, &query)?)
        }
        Query::SimulationCache(query) => simulation::cache_json(&query)?,
        Query::SimulationField(query) => simulation::field_json(doc, &query)?,
        // A topology study's optimised shape (mitcad#3281).
        Query::SimulationTopologyShape(query) => simulation::topology_shape_json(doc, &query)?,
        // Show Mesh and a simulation study's report (mitcad#3352).
        Query::SimulationMesh(query) => simulation::mesh_json(doc, &query)?,
        Query::SimulationReport(query) => {
            simulation_experimental::marked(simulation_report::report_json(doc, &query)?)
        }
        // A simulation study's glyphs (mitcad#3881).
        Query::SimulationGlyphs(query) => simulation::glyphs_json(doc, &query)?,
        // One body's analysis mesh checks (mitcad#3881).
        Query::SimulationMeshBody(query) => simulation::mesh_body_json(doc, &query)?,
        // A print strength study's print values (mitcad#5986).
        Query::SimulationPrint(query) => simulation_printed::print_json(doc, &query)?,
        // The blades found on a propeller study's bodies (mitcad#6074).
        Query::SimulationBlade(query) => simulation_propeller::blade_json(doc, &query)?,
        // The fan found on a fan study's bodies (mitcad#8138).
        Query::SimulationFan(query) => simulation_fan::fan_json(doc, &query)?,
        // Airflow studies (mitcad#6076).
        Query::SimulationAirflowEstimate(query) => simulation_airflow::estimate_json(doc, &query)?,
        Query::SimulationFlowLines(query) => simulation_airflow::lines_json(doc, &query)?,
        Query::SimulationVortices(query) => simulation_airflow::vortices_json(doc, &query)?,
        // The pressure around a section, and a result along a path
        // (mitcad#8145).
        Query::SimulationSectionCurve(query) => simulation_experimental::marked(
            simulation_airflow_curves::section_curve_json(doc, &query)?,
        ),
        Query::SimulationPathCurve(query) => {
            simulation_experimental::marked(simulation_path::curve_json(doc, &query)?)
        }
        // One element's nodes, read under the pointer (mitcad#8205).
        Query::SimulationElement(query) => simulation_element::element_json(doc, &query)?,
        Query::SimulationCoolingEstimate(query) => simulation_cooling::estimate_json(doc, &query)?,
        // The impeller read off a pump study's bodies (mitcad#6075).
        Query::SimulationImpeller(query) => simulation_pump::impeller_json(doc, &query)?,
        // The aircraft found on an aerodynamics study's bodies
        // (mitcad#6073).
        Query::SimulationSurfaces(query) => simulation_aerodynamics::surfaces_json(doc, &query)?,
        // Test flights (mitcad#6077).
        Query::SimulationFlight(query) => simulation_flight::flight_json(doc, query)?,
        Query::SimulationFlightModes(query) => {
            simulation_experimental::marked(simulation_flight::modes_json(doc, &query)?)
        }
        Query::SimulationAirForces(query) => {
            simulation_experimental::marked(simulation_aerodynamics::air_forces_json(doc, &query)?)
        }
        // Loudspeaker studies (mitcad#7998).
        Query::LoudspeakerBox(query) => {
            simulation_experimental::marked(simulation_loudspeaker::box_json(doc, &query)?)
        }
        Query::LoudspeakerCrossover(query) => {
            simulation_experimental::marked(simulation_loudspeaker::crossover_json(doc, &query)?)
        }
        Query::LoudspeakerEstimate(query) => simulation_loudspeaker::estimate_json(doc, &query)?,
        Query::LoudspeakerPicture(query) => {
            simulation_experimental::marked(simulation_loudspeaker::picture_json(doc, &query)?)
        }
        // Flow studies' parameters, kept results and ranges
        // (mitcad#6123).
        Query::SimulationParameters(query) => simulation_kept::parameters_json(doc, &query)?,
        Query::SimulationComparison(query) => {
            simulation_experimental::marked(simulation_kept::comparison_json(doc, &query)?)
        }
        Query::SimulationRange(query) => simulation_kept::range_json(doc, &query)?,
        Query::SimulationRangeEstimate(query) => simulation_kept::estimate_json(doc, &query)?,
        // The elements a study's sizes give (mitcad#6149).
        Query::SimulationMeshEstimate(query) => simulation_mesh::estimate_json(doc, query)?,
        // Fatigue studies (mitcad#6150).
        Query::SimulationFatigueCurve(query) => simulation_fatigue::curve_json(doc, &query)?,
        Query::SimulationLoadHistory(query) => simulation_fatigue::history_json(&query)?,
        Query::AirfoilProfile(query) => airfoil_profile::airfoil_profile_json(doc, &query)?,
        // A rubber's constants (mitcad#6434).
        Query::RubberFit(query) => simulation_rubber::fit_json(doc, &query)?,
        // The settings of bodies taken off a study (mitcad#7014).
        Query::SimulationBodiesOff(query) => simulation_bodies_off::bodies_off_json(doc, &query)?,
        // A wing's sections and numbers (mitcad#7196).
        Query::WingSections(query) => wings::sections_json(doc, *query)?,
        Query::WingInfo(query) => wings::info_json(doc, &query)?,
        // A Wing Structure's ribs and spars (mitcad#7196).
        Query::WingStructureInfo(query) => wing_structures::info_json(doc, &query)?,
        // Its parts for the workshop (mitcad#7785).
        Query::WingProduction(query) => wing_production::production_json(doc, &query)?,
        // Two structures side by side (mitcad#7785).
        Query::WingStructureComparison(query) => wing_comparison::comparison_json(doc, &query)?,
        // Flow data of components (mitcad#7193).
        Query::FlowData(query) => flow_data::flow_data_json(doc, &query)?,
        // A propeller's blade (mitcad#7254).
        Query::PropellerBlade(query) => propellers::blade_json(doc, &query)?,
        // Fans (mitcad#8138).
        Query::Fan(query) => fans::fan_json(doc, &query)?,
        Query::FanStart(query) => fans::start_json(doc, query)?,
        // Loudspeaker drivers' data of components (mitcad#7998).
        Query::DriverData(query) => driver_data::driver_data_json(doc, &query)?,
        Query::DriverFile(query) => driver_data::driver_file_json(&query)?,
        _ => return Err(super::no_arm("simulation")),
    })
}

/// The families of commands run here; a new one is one row.
pub(super) fn families<K: Kernel>() -> Vec<CommandFamily<K>> {
    vec![
        // Simulation studies (mitcad#1335, `simulation.rs`).
        CommandFamily {
            names: crate::simulation::SimulationCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::simulation::run_simulation_command(doc, parse(value, "command")?)
            },
        },
        // Flow studies' parameters, kept results and ranges (mitcad#6123,
        // `simulation_kept.rs`).
        CommandFamily {
            names: crate::simulation_kept::SimulationKeptCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::simulation_kept::run(doc, parse(value, "command")?)
            },
        },
        // Loudspeaker studies' box and crossover (mitcad#7998,
        // `simulation_loudspeaker.rs`).
        CommandFamily {
            names: crate::simulation_loudspeaker::LoudspeakerCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::simulation_loudspeaker::run(doc, parse(value, "command")?)
            },
        },
        // A study meshed without solving it (mitcad#6149,
        // `simulation_mesh.rs`).
        CommandFamily {
            names: crate::simulation_mesh::SimulationMeshCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::simulation_mesh::run(doc, parse(value, "command")?)
            },
        },
        // A wing's sections (mitcad#7196, `wings.rs`).
        CommandFamily {
            names: crate::wings::WingCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::wings::run(doc, parse(value, "command")?)
            },
        },
        // Flow data of components (mitcad#7193, `flow_data.rs`).
        CommandFamily {
            names: crate::flow_data::FlowDataCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::flow_data::run(doc, parse(value, "command")?)
            },
        },
        // Loudspeaker drivers' data of components (mitcad#7998,
        // `driver_data.rs`).
        CommandFamily {
            names: crate::driver_data::DriverDataCommand::NAMES,
            prefix: None,
            run: |doc: &mut Document<K>, value: Value| -> Result<Value, ApiError> {
                crate::driver_data::run(doc, parse(value, "command")?)
            },
        },
    ]
}
