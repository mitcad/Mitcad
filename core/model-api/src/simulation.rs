// SPDX-License-Identifier: MIT
//! Commands and queries of simulation studies (mitcad#1335,
//! `mitcad_model::simulation`, `document/simulation.rs`): adding, changing
//! and deleting studies, their check, solving them with the results cache
//! and the VTK file, and their results. See `reference/simulation.md`, "Simulation
//! studies".

use std::path::Path;
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use super::simulation_bodies_off as bodies_off;
use super::simulation_element::ElementNodes;
use super::simulation_experimental::marked;
use mitcad_fea::probe::{
    Location, NodeAverages, between_nodes, displacement_at, locate, locate_each, node_value_at,
    read_at, values_at,
};
use mitcad_fea::store::StoredResults;
use mitcad_fea::surface::{Averaging, NodeValues, Values, values_of};
use mitcad_fea::{IncrementEnd, LoopProgress, Stage};
use mitcad_model::features::OccurrencePath;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::simulation::aircraft_load::AirLoad;
use mitcad_model::simulation::bodies_off::{BodySetting, SettingOff};
use mitcad_model::simulation::bolts::StudyBolt;
use mitcad_model::simulation::cache::ResultsFolder;
use mitcad_model::simulation::contacts::StudyContact;
use mitcad_model::simulation::convergence::StudyConvergence;
use mitcad_model::simulation::eigen::EigenSettings;
use mitcad_model::simulation::structural::StudyIdealisation;
use mitcad_model::simulation::thermal::{
    SOLVER_FLUX_TO_W_M2, SOLVER_HEAT_TO_W, StudyTemperatures, StudyThermal,
};
use mitcad_model::simulation::{
    MaterialOverride, MeshSettings, SimulationStudy, SolverSetting, StudyBody, StudyKind,
    StudyLoad, StudyLoadCase, StudySupport,
};
// Probes and glyphs in the view (mitcad#3881).
use mitcad_model::simulation::StudyProbe;
use mitcad_model::simulation::glyphs::{Glyph, GlyphKind};
use mitcad_model::{Document, PreparedSimulation, SimulationSolveJob};
// Nonlinear studies (mitcad#3279).
use mitcad_model::simulation::nonlinear::StudyNonlinear;
// Show Mesh and the report (mitcad#3352).
use super::simulation_printed::PrintedBodies;
use super::simulation_report::{ReportSetup, ReportUnits, keep_units, report_html};
// Topology studies (mitcad#3281).
use mitcad_model::simulation::infill::StudyInfill;
use mitcad_model::simulation::printed::StudyPrint;
// Test flights (mitcad#6077).
use mitcad_model::simulation::flight::{StudyFlight, flies};
use mitcad_model::simulation::topology::{StudyTopology, shape_of};
// Propeller studies (mitcad#6074).
use super::simulation_propeller::{self as propeller, PropellerSolve};
// Wind turbine studies (mitcad#8139).
use super::simulation_fan as fan_study;
use super::simulation_wind_turbine as wind_turbine_study;
use mitcad_model::simulation::fan::StudyFan;
use mitcad_model::simulation::propeller::StudyPropeller;
use mitcad_model::simulation::wind_turbine::StudyWindTurbine;
// Airflow studies (mitcad#6076).
use super::simulation_airflow::{self, FlowMoment, PreparedFlow};
use mitcad_model::simulation::airflow::StudyAirflow;
// Cooling studies (mitcad#6431).
use super::simulation_cooling::{self, CoolingSolve, is_cooling};
use mitcad_model::simulation::cooling::StudyCooling;
// Pump studies (mitcad#6075).
use super::simulation_pump::{self as pump_study, PumpSolve};
use mitcad_model::simulation::pump::StudyPump;
// Loudspeaker studies (mitcad#7998).
use super::simulation_loudspeaker::{self as loudspeaker_study, LoudspeakerSolve};
use mitcad_model::simulation::loudspeaker::StudyLoudspeaker;
// Aerodynamics studies (mitcad#6073).
use super::simulation_aerodynamics::{self as aerodynamics, AerodynamicsSolve};
use mitcad_model::simulation::aerodynamics::StudyAerodynamics;
// The loads' and the reactions' sums, meshes made before the solve
// (mitcad#6149).
use super::{simulation_mesh, simulation_reactions};
// The lightest shape or print (mitcad#6645).
use super::simulation_lightest::{lightest_json, round_of, shape_progress};
// What the stresses are measured against.
use super::simulation_rubber;
use super::simulation_safety::{self, Placed, Strengths, largest_on_idealised, lowest_factor};
// Thermal studies over time (mitcad#6152).
use super::simulation_transient::{self as transient, TIME_TO_REACH};
use super::simulation_warnings;
// What is drawn over the results (mitcad#6728).
use super::simulation_overlays as overlays;
use mitcad_model::simulation::transient::StudyOverTime;
// Fatigue studies (mitcad#6150).
use super::simulation_fatigue::{self as fatigue_study, FatigueSolve};
use mitcad_model::simulation::fatigue::StudyFatigue;
// Vibration studies (mitcad#6433).
use super::simulation_vibration as vibration_study;
use mitcad_model::simulation::vibration::StudyVibration;
// Drop studies (mitcad#6432).
use super::simulation_drop as drop_study;
use mitcad_model::simulation::drop::StudyDrop;

/// A material override in a command: the body by uid or name.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MaterialInput {
    body: String,
    material: String,
}

/// A study body in a command (mitcad#3896): a body by uid or name, or
/// `{"body", "occurrence"}`, the body in the placement an occurrence path
/// gives (`"O1/O4"` or `"Arm:1/Screw:2"`; empty: none).
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(super) enum StudyBodyInput {
    Text(String),
    Placed(PlacedBody),
}

/// A body in a placement, as `set_isolation` takes it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PlacedBody {
    body: String,
    #[serde(default)]
    occurrence: String,
}

/// A study's parts in a command, each in its file form; bodies by uid or
/// name, each with the occurrence it is in when given.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct StudyParts {
    bodies: Option<Vec<StudyBodyInput>>,
    materials: Option<Vec<MaterialInput>>,
    supports: Option<Vec<StudySupport>>,
    loads: Option<Vec<StudyLoad>>,
    load_cases: Option<Vec<StudyLoadCase>>,
    mesh: Option<MeshSettings>,
    solver: Option<SolverSetting>,
    contact_tolerance: Option<f64>,
    eigen: Option<EigenSettings>,
    thermal: Option<Vec<StudyThermal>>,
    temperatures: Option<StudyTemperatures>,
    contacts: Option<Vec<StudyContact>>,
    auto_contacts: Option<bool>,
    convergence: Option<ConvergenceInput>,
    nonlinear: Option<StudyNonlinear>,
    bolts: Option<Vec<StudyBolt>>,
    idealisations: Option<Vec<StudyIdealisation>>,
    probes: Option<Vec<StudyProbe>>,
    topology: Option<StudyTopology>,
    print: Option<StudyPrint>,
    infill: Option<InfillInput>,
    propeller: Option<StudyPropeller>,
    wind_turbine: Option<StudyWindTurbine>,
    fan: Option<StudyFan>,
    airflow: Option<StudyAirflow>,
    pump: Option<StudyPump>,
    aerodynamics: Option<Value>,
    flight: Option<StudyFlight>,
    fatigue: Option<StudyFatigue>,
    over_time: Option<OverTimeInput>,
    vibration: Option<StudyVibration>,
    drop: Option<StudyDrop>,
    cooling: Option<Value>,
    loudspeaker: Option<Value>,
}

impl StudyParts {
    /// Whether the command gives the part of the study that `setting` is in:
    /// it is then as the command has it, and nothing of it was taken off
    /// with its body (mitcad#7014).
    fn gives(&self, setting: BodySetting) -> bool {
        match setting {
            BodySetting::Material => self.materials.is_some(),
            BodySetting::MeshSize => self.mesh.is_some(),
            BodySetting::Plastic => self.nonlinear.is_some(),
            BodySetting::DropLaw => self.drop.is_some(),
            BodySetting::Beam | BodySetting::Shell => self.idealisations.is_some(),
            BodySetting::ThermalCondition => self.thermal.is_some(),
            BodySetting::KeptBody => self.topology.is_some(),
            BodySetting::Contact => self.contacts.is_some(),
            BodySetting::Bolt => self.bolts.is_some(),
            BodySetting::AircraftPart => self.aerodynamics.is_some(),
            BodySetting::Heat | BodySetting::Emissivity => self.cooling.is_some(),
            BodySetting::Damping => self.loudspeaker.is_some(),
        }
    }
}

/// A thermal study's settings over time in a command (mitcad#6152): in
/// their file form, or `false`: steady.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(super) enum OverTimeInput {
    Switch(bool),
    Settings(StudyOverTime),
}

/// A static or thermal stress study's mesh convergence in a command
/// (mitcad#3330): its settings in their file form, `true` for the defaults
/// (or the settings it has), `false` to turn it off.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(super) enum ConvergenceInput {
    Switch(bool),
    Settings(StudyConvergence),
}

/// A print strength study's infill optimisation in a command
/// (mitcad#6068): its settings in their file form, `true` for the defaults
/// (or the settings it has), `false` to turn it off.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(super) enum InfillInput {
    Switch(bool),
    Settings(StudyInfill),
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(super) enum SimulationCommand {
        "add_simulation_study" => AddSimulationStudy {
            #[serde(default)]
            name: Option<String>,
            /// `static` (the default), `modal` or `buckling` (mitcad#3276),
            /// `thermal` or `thermal_stress` (mitcad#3277), `nonlinear`
            /// (mitcad#3279).
            #[serde(default)]
            kind: Option<mitcad_model::simulation::StudyKind>,
            /// Bodies by uid or name, or `{body, occurrence}` (mitcad#3896).
            #[serde(default)]
            bodies: Option<Vec<StudyBodyInput>>,
            #[serde(default)]
            materials: Option<Vec<MaterialInput>>,
            #[serde(default)]
            supports: Option<Vec<StudySupport>>,
            #[serde(default)]
            loads: Option<Vec<StudyLoad>>,
            #[serde(default)]
            load_cases: Option<Vec<StudyLoadCase>>,
            #[serde(default)]
            mesh: Option<MeshSettings>,
            #[serde(default)]
            solver: Option<SolverSetting>,
            #[serde(default)]
            contact_tolerance: Option<f64>,
            /// A modal or buckling study's modes, frequency range and load
            /// case (mitcad#3276).
            #[serde(default)]
            eigen: Option<EigenSettings>,
            /// A thermal study's conditions (mitcad#3277).
            #[serde(default)]
            thermal: Option<Vec<StudyThermal>>,
            /// A thermal stress study's temperatures (mitcad#3277).
            #[serde(default)]
            temperatures: Option<StudyTemperatures>,
            /// Contacts between the bodies, each in its file form.
            #[serde(default)]
            contacts: Option<Vec<StudyContact>>,
            /// Whether touching faces are found automatically.
            #[serde(default)]
            auto_contacts: Option<bool>,
            /// A static study's mesh convergence (mitcad#3330).
            #[serde(default)]
            convergence: Option<ConvergenceInput>,
            /// A nonlinear study's load steps, displacements and plastic
            /// bodies (mitcad#3279).
            #[serde(default)]
            nonlinear: Option<StudyNonlinear>,
            /// Bolts preloaded before the loads (mitcad#3278), each in its file
            /// form.
            #[serde(default)]
            bolts: Option<Vec<StudyBolt>>,
            /// Bodies modelled as beams or shells (mitcad#3280), each in its
            /// file form.
            #[serde(default)]
            idealisations: Option<Vec<StudyIdealisation>>,
            /// Probes, `{name, at}` (mitcad#3881).
            #[serde(default)]
            probes: Option<Vec<StudyProbe>>,
            /// A topology study's settings (mitcad#3281), in their file form.
            #[serde(default)]
            topology: Option<StudyTopology>,
            /// A print strength study's own print values (mitcad#5986), in
            /// their file form.
            #[serde(default)]
            print: Option<StudyPrint>,
            /// A print strength study's infill optimisation (mitcad#6068);
            /// `false` turns it off.
            #[serde(default)]
            infill: Option<InfillInput>,
            /// A propeller study's operating point (mitcad#6074), in its file
            /// form.
            #[serde(default)]
            propeller: Option<StudyPropeller>,
            /// A wind turbine study's operating point (mitcad#8139), in its
            /// file form.
            #[serde(default)]
            wind_turbine: Option<StudyWindTurbine>,
            /// A fan study's operating point (mitcad#8138), in its file form.
            #[serde(default)]
            fan: Option<StudyFan>,
            /// An airflow study's wind (mitcad#6076), in its file form.
            #[serde(default)]
            airflow: Option<StudyAirflow>,
            /// A pump study's operating point (mitcad#6075), in its file form.
            #[serde(default)]
            pump: Option<StudyPump>,
            /// An aerodynamics study's aircraft and flight (mitcad#6073), in
            /// their file form, bodies also by uid or name alone.
            #[serde(default)]
            aerodynamics: Option<Value>,
            /// How an aerodynamics study's test flight starts (mitcad#6077),
            /// in its file form.
            #[serde(default)]
            flight: Option<StudyFlight>,
            /// A thermal study's end time, time step and starting
            /// temperature (mitcad#6152), in their file form.
            #[serde(default)]
            over_time: Option<OverTimeInput>,
            /// A fatigue study's static study, load cycles and part
            /// (mitcad#6150), in their file form.
            #[serde(default)]
            fatigue: Option<StudyFatigue>,
            /// What shakes a vibration study's bodies, its frequencies and
            /// damping (mitcad#6433), in their file form.
            #[serde(default)]
            vibration: Option<StudyVibration>,
            /// A drop study's fall or knock (mitcad#6432), in its file form.
            #[serde(default)]
            drop: Option<StudyDrop>,
            /// A cooling study's heat, air, fans and vents (mitcad#6431), in
            /// their file form, bodies also by name.
            #[serde(default)]
            cooling: Option<Value>,
            /// A loudspeaker study's ports, damping material, crossover and
            /// what it solves (mitcad#7998), in their file form, bodies and
            /// drivers also by name.
            #[serde(default)]
            loudspeaker: Option<Value>,
        },
        "edit_simulation_study" => EditSimulationStudy {
            name: String,
            #[serde(default)]
            new_name: Option<String>,
            /// Another kind of analysis (mitcad#3276, mitcad#3277); its parts
            /// must suit it.
            #[serde(default)]
            kind: Option<mitcad_model::simulation::StudyKind>,
            /// Bodies by uid or name, or `{body, occurrence}` (mitcad#3896).
            #[serde(default)]
            bodies: Option<Vec<StudyBodyInput>>,
            #[serde(default)]
            materials: Option<Vec<MaterialInput>>,
            #[serde(default)]
            supports: Option<Vec<StudySupport>>,
            #[serde(default)]
            loads: Option<Vec<StudyLoad>>,
            #[serde(default)]
            load_cases: Option<Vec<StudyLoadCase>>,
            #[serde(default)]
            mesh: Option<MeshSettings>,
            #[serde(default)]
            solver: Option<SolverSetting>,
            #[serde(default)]
            contact_tolerance: Option<f64>,
            /// A modal or buckling study's modes, frequency range and load
            /// case (mitcad#3276).
            #[serde(default)]
            eigen: Option<EigenSettings>,
            /// A thermal study's conditions (mitcad#3277).
            #[serde(default)]
            thermal: Option<Vec<StudyThermal>>,
            /// A thermal stress study's temperatures (mitcad#3277).
            #[serde(default)]
            temperatures: Option<StudyTemperatures>,
            /// Contacts between the bodies, each in its file form.
            #[serde(default)]
            contacts: Option<Vec<StudyContact>>,
            /// Whether touching faces are found automatically.
            #[serde(default)]
            auto_contacts: Option<bool>,
            /// A static study's mesh convergence (mitcad#3330); `false`
            /// turns it off.
            #[serde(default)]
            convergence: Option<ConvergenceInput>,
            /// A nonlinear study's load steps, displacements and plastic
            /// bodies (mitcad#3279).
            #[serde(default)]
            nonlinear: Option<StudyNonlinear>,
            /// Bolts preloaded before the loads (mitcad#3278), each in its file
            /// form.
            #[serde(default)]
            bolts: Option<Vec<StudyBolt>>,
            /// Bodies modelled as beams or shells (mitcad#3280), each in its
            /// file form; an empty list makes every body solid again.
            #[serde(default)]
            idealisations: Option<Vec<StudyIdealisation>>,
            /// Probes, `{name, at}` (mitcad#3881); an empty list clears
            /// them. Changing them keeps the results current.
            #[serde(default)]
            probes: Option<Vec<StudyProbe>>,
            /// A topology study's settings (mitcad#3281), in their file form;
            /// the whole object replaces the study's.
            #[serde(default)]
            topology: Option<StudyTopology>,
            /// A print strength study's own print values (mitcad#5986), in
            /// their file form; the whole object replaces the study's, `{}`
            /// takes every value from the body's print settings again.
            #[serde(default)]
            print: Option<StudyPrint>,
            /// A print strength study's infill optimisation (mitcad#6068);
            /// `false` turns it off.
            #[serde(default)]
            infill: Option<InfillInput>,
            /// A propeller study's operating point (mitcad#6074), in its file
            /// form; the whole object replaces the study's.
            #[serde(default)]
            propeller: Option<StudyPropeller>,
            /// A wind turbine study's operating point (mitcad#8139), in its
            /// file form; the whole object replaces the study's.
            #[serde(default)]
            wind_turbine: Option<StudyWindTurbine>,
            /// A fan study's operating point (mitcad#8138), in its file form;
            /// the whole object replaces the study's.
            #[serde(default)]
            fan: Option<StudyFan>,
            /// An airflow study's wind (mitcad#6076), in its file form; the
            /// whole object replaces the study's.
            #[serde(default)]
            airflow: Option<StudyAirflow>,
            /// A pump study's operating point (mitcad#6075), in its file form;
            /// the whole object replaces the study's.
            #[serde(default)]
            pump: Option<StudyPump>,
            /// An aerodynamics study's aircraft and flight (mitcad#6073), in
            /// their file form, bodies also by uid or name alone; the whole
            /// object replaces the study's.
            #[serde(default)]
            aerodynamics: Option<Value>,
            /// How an aerodynamics study's test flight starts (mitcad#6077),
            /// in its file form; the whole object replaces the study's.
            /// Changing it keeps the results current.
            #[serde(default)]
            flight: Option<StudyFlight>,
            /// A thermal study's end time, time step and starting
            /// temperature (mitcad#6152), in their file form; `false` makes
            /// it steady.
            #[serde(default)]
            over_time: Option<OverTimeInput>,
            /// A fatigue study's static study, load cycles and part
            /// (mitcad#6150), in their file form; the whole object replaces
            /// the study's.
            #[serde(default)]
            fatigue: Option<StudyFatigue>,
            /// What shakes a vibration study's bodies, its frequencies and
            /// damping (mitcad#6433), in their file form; the whole object
            /// replaces the study's.
            #[serde(default)]
            vibration: Option<StudyVibration>,
            /// A drop study's fall or knock (mitcad#6432), in its file form.
            #[serde(default)]
            drop: Option<StudyDrop>,
            /// A cooling study's heat, air, fans and vents (mitcad#6431), in
            /// their file form, bodies also by name; the whole object replaces
            /// the study's.
            #[serde(default)]
            cooling: Option<Value>,
            /// A loudspeaker study's values (mitcad#7998), in their file form;
            /// the whole object replaces the study's.
            #[serde(default)]
            loudspeaker: Option<Value>,
        },
        "delete_simulation_study" => DeleteSimulationStudy {
            name: String,
        },
        // Copy Study (mitcad#5178): the study without its results.
        "copy_simulation_study" => CopySimulationStudy {
            name: String,
            /// The copy's name; "<name> Copy" (numbered when taken) when
            /// left out.
            #[serde(default)]
            new_name: Option<String>,
        },
        "solve_simulation_study" => SolveSimulationStudy {
            name: String,
            /// The results folder (a project's `.mitcad/cache/simulation`).
            #[serde(default)]
            cache: Option<String>,
            /// A `.vtu` file to write a load case's results to.
            #[serde(default)]
            vtk: Option<String>,
            /// The load case of the VTK file; the first when left out.
            #[serde(default)]
            load_case: Option<String>,
            /// The time (s) of the VTK file of a thermal study over time
            /// (mitcad#6152); the last one solved when left out.
            #[serde(default)]
            time: Option<f64>,
            /// An HTML file to write the study's report to after the solve
            /// (mitcad#3352, `simulation_report.rs`), in millimetres,
            /// newtons and megapascals.
            #[serde(default)]
            report: Option<String>,
            /// Whether the solver may use the GPU (mitcad#3282: the user's
            /// preference; true when left out).
            #[serde(default)]
            gpu: Option<bool>,
            /// Seconds after which a loudspeaker study's radiation ends at
            /// its next solved frequency (mitcad#7998); the next solve goes
            /// on from there.
            #[serde(default)]
            stop_after: Option<f64>,
        },
        "clear_simulation_cache" => ClearSimulationCache {
            cache: String,
        },
        "find_simulation_contacts" => FindSimulationContacts {
            name: String,
        },
        // Library fasteners and modelled threads found as bolts (mitcad#3355).
        "find_simulation_bolts" => FindSimulationBolts {
            name: String,
        },
        // A topology study's optimised shape made a solid body of the
        // design (mitcad#3281).
        "make_simulation_topology_body" => MakeSimulationTopologyBody {
            name: String,
            /// The density of the shape's surface; the study's when left
            /// out.
            #[serde(default)]
            threshold: Option<f64>,
            /// Smoothing steps; the study's when left out.
            #[serde(default)]
            smoothing: Option<usize>,
        },
        // A print strength study's optimised infill into its body's print
        // settings and Infill Zones (mitcad#6068).
        "use_simulation_infill" => UseSimulationInfill {
            name: String,
        },
        // A cooling study's heat transfer coefficients as a thermal study's
        // convections (mitcad#6431).
        "use_simulation_cooling" => UseSimulationCooling {
            /// The cooling study.
            name: String,
            /// The thermal study that takes them.
            thermal: String,
            /// Whether what the faces radiate is counted in; true when left
            /// out.
            #[serde(default)]
            radiation: Option<bool>,
        },
    }
}

/// The `simulation_topology_shape` query (mitcad#3281).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TopologyShapeQuery {
    study: String,
    /// The density of the surface; the study's when left out.
    #[serde(default)]
    threshold: Option<f64>,
    /// Smoothing steps; the study's when left out.
    #[serde(default)]
    smoothing: Option<usize>,
}

/// The `simulation_check` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CheckQuery {
    pub(super) study: String,
}

/// The `simulation_results` query: the session's results of a study.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ResultsQuery {
    study: String,
    /// One load case; every case when left out.
    #[serde(default)]
    load_case: Option<String>,
    /// A point to probe (mm).
    #[serde(default)]
    at: Option<[f64; 3]>,
    /// A results folder (mitcad#5924): current results the session does
    /// not have are read from it and kept in the session, as Solve takes
    /// them, without solving.
    #[serde(default)]
    cache: Option<String>,
    /// The time (s) a thermal study over time answers for (mitcad#6152):
    /// its temperatures, heat flux and heats; the last one solved when left
    /// out.
    #[serde(default)]
    time: Option<f64>,
    /// Whether a nonlinear study that is being solved answers with the load
    /// steps kept so far (mitcad#6969); its last results before the first
    /// one.
    #[serde(default)]
    so_far: bool,
}

impl ResultsQuery {
    /// Every load case of a study, probed at `at` when given (the report,
    /// mitcad#3352).
    pub(super) fn of(study: &str, at: Option<[f64; 3]>) -> Self {
        ResultsQuery {
            study: study.to_owned(),
            load_case: None,
            at,
            cache: None,
            time: None,
            so_far: false,
        }
    }

    pub(super) fn study(&self) -> &str {
        &self.study
    }

    pub(super) fn load_case(&self) -> Option<&str> {
        self.load_case.as_deref()
    }

    pub(super) fn at(&self) -> Option<[f64; 3]> {
        self.at
    }

    pub(super) fn cache(&self) -> Option<&str> {
        self.cache.as_deref()
    }
}

/// The `simulation_mesh` query (Show Mesh, mitcad#3352): the outside of a
/// solved study's mesh valued by its elements' quality.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MeshQuery {
    study: String,
    /// How many of the worst elements to list (10 when left out, at most
    /// 100).
    #[serde(default = "default_worst")]
    worst: usize,
    /// Only what the mesh is, without its surface and elements: whether
    /// there is one is asked often (mitcad#6149).
    #[serde(default)]
    brief: bool,
}

fn default_worst() -> usize {
    10
}

/// The most worst elements `simulation_mesh` lists.
const MAX_WORST: usize = 100;

/// The `simulation_mesh` query: as `simulation_field` answers (`points`,
/// `values`, `triangles`, `min`, `max`; the quantity `element_quality`,
/// each element's radius ratio, undeformed), with `edges` (the element
/// edges on the outside, two point indices each), `worst` (the elements of
/// the lowest radius ratio: `body`, `radius_ratio`, `min_dihedral`,
/// `max_dihedral` in degrees and `at`, the element's middle), `mesh` (the
/// mesh in brief with each body's checks, as `simulation_results` gives it)
/// and `solver` (as `simulation_results` gives it, with the solving
/// device, mitcad#3882). A mesh Generate Mesh made is answered when the
/// study has no current results (mitcad#6149, `simulation_mesh.rs`).
pub(super) fn mesh_json<K: Kernel>(
    doc: &Document<K>,
    query: &MeshQuery,
) -> Result<Value, ApiError> {
    if fatigue_study::is_fatigue(doc, &query.study)? {
        return Err(ApiError(format!(
            "{} has no mesh of its own: show its static study's",
            query.study
        )));
    }
    let key = doc.simulation_key(&query.study)?;
    let worst = query.worst.min(MAX_WORST);
    let results = doc.simulation_results(&query.study);
    if results.as_ref().is_none_or(|r| r.key != key)
        && let Some(made) = doc.generated_simulation_mesh(&query.study)
    {
        return simulation_mesh::generated_json(&query.study, &made, worst, query.brief);
    }
    let Some(results) = results else {
        return Ok(json!({"study": query.study, "solved": false, "meshed": false}));
    };
    let mut answer = if query.brief {
        json!({})
    } else {
        simulation_mesh::surface_json(&results.mesh, &results.bodies, worst)
    };
    answer["study"] = json!(query.study);
    answer["solved"] = json!(true);
    answer["meshed"] = json!(true);
    answer["current"] = json!(results.key == key);
    answer["mesh"] = mesh_summary(&results);
    answer["solver"] = solver_json(&results);
    Ok(answer)
}

/// The places of a field's lowest and highest values (mitcad#3352: the
/// results view's markers): `min_at` and `max_at`, the vertices as drawn
/// (deformed by the field's scale); null when the field has no points.
pub(super) fn extremes(points: &[[f64; 3]], values: &[f64]) -> (Value, Value) {
    let mut low: Option<usize> = None;
    let mut high: Option<usize> = None;
    for (index, value) in values.iter().enumerate() {
        if !value.is_finite() {
            continue;
        }
        if low.is_none_or(|k| *value < values[k]) {
            low = Some(index);
        }
        if high.is_none_or(|k| *value > values[k]) {
            high = Some(index);
        }
    }
    let at = |index: Option<usize>| {
        index
            .and_then(|k| points.get(k))
            .map_or(Value::Null, |p| json!(p))
    };
    (at(low), at(high))
}

/// Which of a quantity's extremes, lowest and highest, say something of the
/// bodies: a low safety factor, a high stress, both of a temperature or a
/// signed component. An infill's density is set and not found, and a time to
/// reach a temperature is asked of the places shown.
fn telling_extremes(quantity: &str) -> [bool; 2] {
    match quantity {
        "safety_factor" | "print_safety" | "material_safety" | "layer_safety" => [true, false],
        "von_mises"
        | "tresca"
        | "equivalent_strain"
        | "stretch"
        | "plastic_strain"
        | "displacement"
        | drop_study::PERMANENT
        | "heat_flux" => [false, true],
        "infill_density" | "infill_zones" | transient::TIME_TO_REACH => [false, false],
        // A vibration's sizes (mitcad#6433).
        "largest_stress"
        | "stress"
        | "largest_displacement"
        | "largest_acceleration"
        | "acceleration"
        | "rms_stress"
        | "three_sigma_stress"
        | "rms_displacement"
        | "three_sigma_displacement"
        | "rms_acceleration"
        | "three_sigma_acceleration" => [false, true],
        "stress_frequency" => [false, false],
        _ => [true, true],
    }
}

/// The extremes a shown field leaves out: `min` and `max`, each the `value`,
/// its place `at` as drawn and its `body`, where a node inside the bodies
/// (or on what a section took away) lies beyond the field's own `range`,
/// lowest and highest, by more than a hundredth of all the values (of the
/// lowest shown for a factor, whose values run up to a cap); null where the
/// field shows it. Of values by element (mitcad#8205) also one that only an
/// element inside has at a node of the outside.
pub(super) fn hidden_extremes<'a>(
    mesh: &mitcad_fea::Mesh,
    bodies: &[String],
    quantity: &str,
    values: impl Into<Values<'a>>,
    places: &[[f64; 3]],
    range: [f64; 2],
) -> Value {
    let values = values.into();
    let (low, high) = values
        .each(mesh)
        .map(|(_, value)| value)
        .filter(|value| value.is_finite())
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), value| {
            (low.min(value), high.max(value))
        });
    let margin = (0.01 * (high - low)).max(1e-3 * high.abs().max(low.abs()));
    let [tell_low, tell_high] = telling_extremes(quantity);
    // Where only the lowest value tells something (a safety factor), the
    // highest are cut at a cap far above it: a hundredth of the lowest shown.
    let low_margin = if tell_high {
        margin
    } else {
        0.01 * range[0].abs()
    };
    let node_bodies = mesh.node_bodies();
    let entry = |hidden: bool, value: f64| {
        let node = hidden
            .then(|| values.each(mesh).find(|(_, v)| *v == value))
            .flatten();
        node.map_or(Value::Null, |(node, _)| {
            json!({
                "value": value,
                "at": places.get(node),
                "body": node_bodies.get(node).and_then(|body| bodies.get(*body)),
            })
        })
    };
    json!({
        "min": entry(tell_low && low < range[0] - low_margin, low),
        "max": entry(tell_high && high > range[1] + margin, high),
    })
}

/// The hidden extremes of two fields shown beside each other, the second's
/// `dx` along X, over their joint `range`.
fn joined_hidden(first: &Value, second: &Value, dx: f64, range: [f64; 2]) -> Value {
    let pick = |key: &str, beyond: fn(f64, f64) -> bool, shown: f64| {
        let mut moved = second[key].clone();
        if let Some(x) = moved["at"][0].as_f64() {
            moved["at"][0] = json!(x + dx);
        }
        let mut found = (shown, Value::Null);
        for candidate in [first[key].clone(), moved] {
            if let Some(value) = candidate["value"].as_f64()
                && beyond(value, found.0)
            {
                found = (value, candidate);
            }
        }
        found.1
    };
    json!({
        "min": pick("min", |a, b| a < b, range[0]),
        "max": pick("max", |a, b| a > b, range[1]),
    })
}

/// The `simulation_glyphs` query (mitcad#3881): where a study's supports,
/// loads and contacts are drawn in the view.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct GlyphsQuery {
    study: String,
    /// A support in its file form, drawn as if the study had it
    /// (mitcad#6728: a panel's before its OK).
    #[serde(default)]
    support: Option<StudySupport>,
    /// A load likewise.
    #[serde(default)]
    load: Option<StudyLoad>,
    /// The support or load it stands in for; beside the study's own when
    /// left out.
    #[serde(default)]
    replaces: Option<String>,
}

fn flat3<const N: usize>(items: &[[[f64; 3]; N]]) -> Vec<f64> {
    items.iter().flatten().flatten().copied().collect()
}

pub(super) fn glyph_json(glyph: &Glyph) -> Value {
    let mut out = json!({
        "kind": glyph.kind.name(),
        "name": glyph.name,
        "type": glyph.type_name,
        "triangles": flat3(&glyph.triangles),
        "segments": flat3(&glyph.segments),
        "points": glyph.points.iter().flatten().copied().collect::<Vec<f64>>(),
        "anchors": glyph.anchors.iter().map(|a| json!({"at": a.at, "normal": a.normal})).collect::<Vec<_>>(),
        "arrows": glyph.arrows.iter().map(|a| json!({
            "at": a.at,
            "direction": a.direction,
            "length": a.length,
            "double": a.double,
        })).collect::<Vec<_>>(),
    });
    if let GlyphKind::Contact(side) = glyph.kind {
        out["side"] = json!(side);
    }
    // mitcad#6151.
    if glyph.hatched {
        out["hatched"] = json!(true);
    }
    out
}

/// `item` put in `items` in place of the one named `replaces`, else after
/// them; whether there was one to replace.
fn put_item<T>(
    items: &mut Vec<T>,
    item: T,
    name: impl Fn(&T) -> &str,
    replaces: Option<&str>,
) -> bool {
    let Some(replaced) = replaces else {
        items.push(item);
        return true;
    };
    match items.iter_mut().find(|i| name(i) == replaced) {
        Some(place) => {
            *place = item;
            true
        }
        None => false,
    }
}

/// The glyphs a `simulation_glyphs` query asks for.
fn study_glyphs<K: Kernel>(doc: &Document<K>, query: &GlyphsQuery) -> Result<Vec<Glyph>, ApiError> {
    if query.support.is_none() && query.load.is_none() {
        return Ok(doc.simulation_glyphs(&query.study)?);
    }
    let mut study = doc.simulation_study(&query.study)?.clone();
    let replaces = query.replaces.as_deref();
    let (what, found) = match (&query.support, &query.load) {
        (Some(_), Some(_)) => {
            return Err(ApiError(
                "the glyphs are drawn with either a support or a load, not both".to_owned(),
            ));
        }
        (Some(support), None) => (
            "support",
            put_item(
                &mut study.supports,
                support.clone(),
                |s| s.name.as_str(),
                replaces,
            ),
        ),
        (None, Some(load)) => (
            "load",
            put_item(
                &mut study.loads,
                load.clone(),
                |l| l.name.as_str(),
                replaces,
            ),
        ),
        (None, None) => ("", true),
    };
    if !found {
        return Err(ApiError(format!(
            "{} has no {what} {}",
            query.study,
            replaces.unwrap_or_default()
        )));
    }
    Ok(doc.simulation_glyphs_of(&study)?)
}

/// The `simulation_glyphs` query: `study` and `glyphs`, the supports, then
/// the loads, then each contact's two sides (a suppressed contact none),
/// each with `kind` (`support`, `load`, `contact`), `name`, `type` (as the
/// file names it), `side` (a contact's, 0 or 1), its faces' `triangles`
/// (nine numbers each), its edges' `segments` (six each), its vertices'
/// `points` (three each), a support's `anchors` (`at`, outward `normal`)
/// and a load's `arrows` (`at`, the tip on the body; unit `direction`;
/// `length` in mm, scaled to the load's value among the study's loads of
/// its kind; `double` for a moment), `hatched` when the view hatches its
/// triangles (a pressure's faces, a load's area), all in the design's
/// coordinates. With a `support` or a `load` (mitcad#6728) the study's as
/// if it had that one, in place of the one it `replaces`; nothing changes.
pub(super) fn glyphs_json<K: Kernel>(
    doc: &Document<K>,
    query: &GlyphsQuery,
) -> Result<Value, ApiError> {
    let glyphs = study_glyphs(doc, query)?;
    Ok(json!({
        "study": query.study,
        "glyphs": glyphs.iter().map(glyph_json).collect::<Vec<_>>(),
    }))
}

/// The `simulation_mesh_body` query (mitcad#3881): one body meshed by the
/// analysis mesher for its checks alone, as the mesher's comparison with
/// the stored reference meshes reads them.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MeshBodyQuery {
    /// A body's uid or name; the design's only body when left out.
    #[serde(default)]
    body: Option<String>,
    /// The mesh's sizes in their file form; the defaults when left out.
    #[serde(default)]
    mesh: Option<MeshSettings>,
    /// A reference mesher's statistics of the same body at the same size
    /// (mitcad#1335 section 16, `tools/mesher-reference/`): the answer's
    /// `reference` says where this mesh is worse.
    #[serde(default)]
    reference: Option<Value>,
    /// The reference mesher's mesh of the body (a `<name>.mesh.json` file
    /// of `tools/mesher-reference/`, mitcad#5180): the agreed study solved
    /// on it, answered as `reference_results` for the tool to store.
    #[serde(default)]
    reference_mesh: Option<String>,
    /// The most elements the `reference_mesh` may be split into for its
    /// results (mitcad#7358); none: 250 000.
    #[serde(default)]
    split_elements: Option<usize>,
    /// The stored results of the agreed study on the reference mesh
    /// (mitcad#5180): the same study solved on this mesh and held to them,
    /// answered as `reference_results` with its `failures`.
    #[serde(default)]
    reference_results: Option<Value>,
    /// The mesher's diagnosis instead of the checks (mitcad#5585): what the
    /// size field asks of the body, and what a meshing run stopped after
    /// `seconds` did, stage by stage.
    #[serde(default)]
    diagnose: Option<DiagnoseQuery>,
    /// Also `estimated_elements` (mitcad#7092): what a study's estimate says
    /// before meshing, beside the finished mesh's `elements`.
    #[serde(default)]
    estimate: bool,
}

/// The `diagnose` part of `simulation_mesh_body` (mitcad#5585).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DiagnoseQuery {
    /// The meshing run's time limit (s): 0 reads the size field alone,
    /// none lets the run finish.
    #[serde(default)]
    seconds: Option<f64>,
    /// Also the body's `surface` as the volume mesher takes it
    /// (mitcad#5558), to run the mesher on it again without the kernel.
    #[serde(default)]
    surface: bool,
}

/// The `simulation_mesh_body` query: the body's mesh checks (`body`,
/// `nodes`, `elements`, `size`, `volume`, `body_volume`,
/// `volume_difference`, `node_distance`, `faces`, `missing_faces`,
/// `straightened`, `unsnapped`, `notes` (the mesher's, in words,
/// mitcad#5951), `worst_elements` (the three with the lowest radius ratio
/// and the one with the worst dihedral angle, and where they lie,
/// mitcad#5949), `poor_elements` (those with a radius ratio under 0.3 by the
/// places they lie at) and `quality` with `min_dihedral`, `max_dihedral`,
/// `min_radius_ratio`, `mean_radius_ratio`, `min_scaled_jacobian`,
/// `min_jacobian_ratio` (mitcad#6764), `slivers` and `radius_ratios`), the
/// body in its own coordinates; with a `reference`, also `reference`: its `tool` and
/// `failures`, each place this mesh is worse in words (none: no worse,
/// `mitcad_model::simulation::reference`); with a `reference_mesh` (a
/// file), only `body` and `reference_results`: the agreed study solved on it,
/// the body itself not meshed; with
/// `reference_results`, also `reference_results`: the same study on this
/// mesh with its `failures` against them
/// (`mitcad_model::simulation::reference_results`, mitcad#5180); with
/// `estimate`, also `estimated_elements`. Nothing changes and nothing is
/// kept.
pub(super) fn mesh_body_json<K: Kernel>(
    doc: &Document<K>,
    query: &MeshBodyQuery,
) -> Result<Value, ApiError> {
    let uid = match &query.body {
        Some(text) => body_ref(doc, text)?,
        None => {
            // A wing that is only a reference is no body of its own to
            // mesh (mitcad#7196).
            let bodies = doc.physical_bodies();
            match bodies.as_slice() {
                [only] => only.uid,
                _ => {
                    return Err(ApiError(format!(
                        "name the body to mesh: the design has {} bodies",
                        bodies.len()
                    )));
                }
            }
        }
    };
    let shape = doc
        .body_shape(uid)
        .ok_or_else(|| ApiError(format!("there is no body {uid}")))?;
    let settings = query.mesh.clone().unwrap_or_default();
    let name = doc.body_name(uid);
    if let Some(diagnose) = &query.diagnose {
        return mitcad_model::simulation::mesher::body_mesh_diagnosis(
            doc.kernel(),
            shape,
            &name,
            &settings,
            diagnose.seconds,
            diagnose.surface,
        )
        .map_err(|why| ApiError(format!("{name} cannot be diagnosed: {why}")));
    }
    // The agreed study on the reference mesh (mitcad#5180), for the tool to
    // store. The body is not meshed: many a reference body takes minutes or is
    // refused, and nothing of its own mesh is stored (mitcad#7318).
    use mitcad_model::simulation::reference_results;
    if let Some(path) = &query.reference_mesh {
        let text = std::fs::read_to_string(path)
            .map_err(|e| ApiError(format!("the reference mesh {path} cannot be read: {e}")))?;
        let stored: Value = serde_json::from_str(&text)
            .map_err(|e| ApiError(format!("the reference mesh {path} is not JSON: {e}")))?;
        let size = settings
            .max_size
            .ok_or_else(|| ApiError("the reference mesh needs the mesh's max_size".to_owned()))?;
        let most = query
            .split_elements
            .unwrap_or(reference_results::SPLIT_ELEMENTS);
        let results =
            reference_results::reference_results(&stored, size, most).map_err(ApiError)?;
        return Ok(json!({"body": name, "reference_results": results}));
    }
    let (mut checks, mesh) =
        mitcad_model::simulation::mesher::body_mesh(doc.kernel(), shape, &name, &settings)
            .map_err(|why| ApiError(format!("{name} cannot be meshed: {why}")))?;
    if query.estimate {
        let expected = mitcad_model::simulation::mesher::body_expected_elements(
            doc.kernel(),
            shape,
            &settings,
        )
        .map_err(|why| ApiError(format!("{name} cannot be meshed: {why}")))?;
        checks["estimated_elements"] = json!(expected.round());
    }
    if let Some(reference) = &query.reference {
        let failures =
            mitcad_model::simulation::reference::compare_with_reference(&checks, reference);
        checks["reference"] = json!({"tool": reference.get("tool"), "failures": failures});
    }
    // The same study on this mesh, held to the stored results.
    if let Some(stored) = &query.reference_results {
        checks["reference_results"] =
            reference_results::compare_results(mesh, stored).map_err(ApiError)?;
    }
    Ok(checks)
}

/// The `simulation_cache` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CacheQuery {
    cache: String,
}

pub(super) fn body_ref<K: Kernel>(doc: &Document<K>, text: &str) -> Result<BodyUid, ApiError> {
    if let Ok(uid) = text.parse::<BodyUid>() {
        return Ok(uid);
    }
    doc.bodies()
        .into_iter()
        .find(|b| b.name == text)
        .map(|b| b.uid)
        .ok_or_else(|| ApiError(format!("no body at the timeline marker is named {text}")))
}

/// A study body of a command (mitcad#3896): the body by uid or name, in
/// the placement its occurrence path gives (uids or names from the root);
/// none: as the file form has it, its component's first placement. An
/// occurrence that is not there is refused in words; one that does not
/// place the body's component is refused by the study's check.
pub(super) fn study_body<K: Kernel>(
    doc: &Document<K>,
    input: &StudyBodyInput,
) -> Result<StudyBody, ApiError> {
    let (text, occurrence) = match input {
        StudyBodyInput::Text(text) => (text.as_str(), ""),
        StudyBodyInput::Placed(placed) => (placed.body.as_str(), placed.occurrence.as_str()),
    };
    let body = body_ref(doc, text)?;
    let path = doc
        .assembly()
        .find_path(occurrence)
        .ok_or_else(|| ApiError(format!("there is no occurrence {}", occurrence.trim())))?;
    Ok(StudyBody {
        body,
        occurrence: OccurrencePath(path),
    })
}

/// `parts` put into `study`: each one given replaces the study's. Says which
/// settings went with bodies the study has no more (mitcad#7014).
fn apply_parts<K: Kernel>(
    doc: &Document<K>,
    study: &mut SimulationStudy,
    parts: StudyParts,
) -> Result<Vec<SettingOff>, ApiError> {
    let mut off = Vec::new();
    if let Some(bodies) = &parts.bodies {
        off = bodies_off::set_bodies(doc, study, bodies)?;
        off.retain(|row| !parts.gives(row.setting));
    }
    if let Some(materials) = parts.materials {
        study.materials = materials
            .into_iter()
            .map(|m| {
                Ok(MaterialOverride {
                    body: body_ref(doc, &m.body)?,
                    material: m.material,
                })
            })
            .collect::<Result<_, ApiError>>()?;
    }
    if let Some(supports) = parts.supports {
        study.supports = supports;
    }
    if let Some(loads) = parts.loads {
        study.loads = loads;
    }
    if let Some(load_cases) = parts.load_cases {
        study.load_cases = load_cases;
    }
    if let Some(mesh) = parts.mesh {
        study.mesh = mesh;
    }
    if let Some(solver) = parts.solver {
        study.solver = solver;
    }
    if let Some(tolerance) = parts.contact_tolerance {
        study.contact_tolerance = tolerance;
    }
    if let Some(eigen) = parts.eigen {
        study.eigen = eigen;
    }
    if let Some(thermal) = parts.thermal {
        study.thermal = thermal;
    }
    if let Some(temperatures) = parts.temperatures {
        study.temperatures = Some(temperatures);
    }
    if let Some(contacts) = parts.contacts {
        study.contacts = contacts;
    }
    if let Some(auto) = parts.auto_contacts {
        study.auto_contacts = auto;
    }
    match parts.convergence {
        None => {}
        Some(ConvergenceInput::Switch(false)) => study.convergence = None,
        Some(ConvergenceInput::Switch(true)) => {
            study.convergence = Some(study.convergence.unwrap_or_default());
        }
        Some(ConvergenceInput::Settings(settings)) => study.convergence = Some(settings),
    }
    if let Some(nonlinear) = parts.nonlinear {
        study.nonlinear = nonlinear;
    }
    if let Some(bolts) = parts.bolts {
        study.bolts = bolts;
    }
    if let Some(idealisations) = parts.idealisations {
        study.idealisations = idealisations;
    }
    if let Some(probes) = parts.probes {
        study.probes = probes;
    }
    if let Some(topology) = parts.topology {
        study.topology = topology;
    }
    if let Some(print) = parts.print {
        study.print = print;
    }
    match parts.infill {
        None => {}
        Some(InfillInput::Switch(false)) => study.infill = None,
        Some(InfillInput::Switch(true)) => {
            study.infill = Some(study.infill.take().unwrap_or_default());
        }
        Some(InfillInput::Settings(settings)) => study.infill = Some(settings),
    }
    if let Some(propeller) = parts.propeller {
        study.propeller = propeller;
    }
    if let Some(wind_turbine) = parts.wind_turbine {
        study.wind_turbine = wind_turbine;
    }
    if let Some(fan) = parts.fan {
        study.fan = fan;
    }
    if let Some(airflow) = parts.airflow {
        study.airflow = airflow;
    }
    if let Some(pump) = parts.pump {
        study.pump = pump;
    }
    if let Some(values) = parts.aerodynamics {
        aerodynamics::apply(doc, study, values)?;
    }
    if let Some(flight) = parts.flight {
        study.flight = flight;
    }
    match parts.over_time {
        None => {}
        Some(OverTimeInput::Switch(false)) => study.over_time = None,
        Some(OverTimeInput::Switch(true)) => {
            if study.over_time.is_none() {
                return Err(ApiError("a study over time needs its end time".to_owned()));
            }
        }
        Some(OverTimeInput::Settings(settings)) => study.over_time = Some(settings),
    }
    if let Some(fatigue) = parts.fatigue {
        study.fatigue = fatigue;
    }
    if let Some(vibration) = parts.vibration {
        study.vibration = vibration;
    }
    if let Some(drop) = parts.drop {
        study.drop = drop;
    }
    if let Some(cooling) = parts.cooling {
        study.cooling = simulation_cooling::parsed(doc, cooling)?;
    }
    if let Some(loudspeaker) = parts.loudspeaker {
        study.loudspeaker = loudspeaker_study::parsed(doc, study, loudspeaker)?;
    }
    Ok(off)
}

/// The `add_simulation_study` command that makes `study` again in a script of
/// the design (mitcad#7197), or in words why none does. The command is read
/// back as a script gives it and its study compared with the design's, so
/// that no script has a study that would come out otherwise or be refused.
pub(super) fn script_step<K: Kernel>(
    doc: &Document<K>,
    study: &SimulationStudy,
) -> Result<Value, String> {
    if !study.kept_results.is_empty() || !study.parameters.is_empty() {
        return Err("it compares results or parameters, which no command gives".to_owned());
    }
    // The design's own materials are not in the script.
    let own = |id: &str| doc.state().materials.iter().any(|m| m.id == id);
    if study.materials.iter().any(|m| own(&m.material)) {
        return Err("it uses a material of the design, which the script does not make".to_owned());
    }
    let mut step = serde_json::to_value(study).map_err(|e| e.to_string())?;
    let read_back = |step: &Value| -> Result<SimulationStudy, ApiError> {
        let mut parts = super::read_json(&step.to_string())?;
        if let Some(fields) = parts.as_object_mut() {
            fields.remove("name");
            fields.remove("kind");
        }
        let parts: StudyParts =
            serde_json::from_value(parts).map_err(|e| ApiError(e.to_string()))?;
        let mut again = SimulationStudy::new(study.name.clone(), Vec::new());
        again.kind = study.kind;
        apply_parts(doc, &mut again, parts)?;
        Ok(doc.simulation_study_as_added(again)?)
    };
    match read_back(&step) {
        Ok(again) if again == *study => {
            step["cmd"] = json!("add_simulation_study");
            Ok(step)
        }
        Ok(_) => Err("a new study would come out otherwise".to_owned()),
        Err(why) => Err(why.to_string()),
    }
}

pub(super) fn run_simulation_command<K: Kernel>(
    doc: &mut Document<K>,
    command: SimulationCommand,
) -> Result<Value, ApiError> {
    Ok(match command {
        SimulationCommand::AddSimulationStudy {
            name,
            kind,
            bodies,
            materials,
            supports,
            loads,
            load_cases,
            mesh,
            solver,
            contact_tolerance,
            eigen,
            thermal,
            temperatures,
            contacts,
            auto_contacts,
            convergence,
            nonlinear,
            bolts,
            idealisations,
            probes,
            topology,
            print,
            infill,
            propeller,
            wind_turbine,
            fan,
            airflow,
            pump,
            aerodynamics,
            flight,
            over_time,
            fatigue,
            vibration,
            drop,
            cooling,
            loudspeaker,
        } => {
            let parts = StudyParts {
                bodies,
                materials,
                supports,
                loads,
                load_cases,
                mesh,
                solver,
                contact_tolerance,
                eigen,
                thermal,
                temperatures,
                contacts,
                auto_contacts,
                convergence,
                nonlinear,
                bolts,
                idealisations,
                probes,
                topology,
                print,
                infill,
                propeller,
                wind_turbine,
                fan,
                airflow,
                pump,
                aerodynamics,
                flight,
                over_time,
                fatigue,
                vibration,
                drop,
                cooling,
                loudspeaker,
            };
            let mut study = SimulationStudy::new(name.unwrap_or_default(), Vec::new());
            study.kind = kind.unwrap_or_default();
            apply_parts(doc, &mut study, parts)?;
            json!({"name": doc.add_simulation_study(study)?})
        }
        SimulationCommand::EditSimulationStudy {
            name,
            new_name,
            kind,
            bodies,
            materials,
            supports,
            loads,
            load_cases,
            mesh,
            solver,
            contact_tolerance,
            eigen,
            thermal,
            temperatures,
            contacts,
            auto_contacts,
            convergence,
            nonlinear,
            bolts,
            idealisations,
            probes,
            topology,
            print,
            infill,
            propeller,
            wind_turbine,
            fan,
            airflow,
            pump,
            aerodynamics,
            flight,
            over_time,
            fatigue,
            vibration,
            drop,
            cooling,
            loudspeaker,
        } => {
            let parts = StudyParts {
                bodies,
                materials,
                supports,
                loads,
                load_cases,
                mesh,
                solver,
                contact_tolerance,
                eigen,
                thermal,
                temperatures,
                contacts,
                auto_contacts,
                convergence,
                nonlinear,
                bolts,
                idealisations,
                probes,
                topology,
                print,
                infill,
                propeller,
                wind_turbine,
                fan,
                airflow,
                pump,
                aerodynamics,
                flight,
                over_time,
                fatigue,
                vibration,
                drop,
                cooling,
                loudspeaker,
            };
            let mut study = doc.simulation_study(&name)?.clone();
            if let Some(new_name) = new_name {
                study.name = new_name;
            }
            if let Some(kind) = kind {
                // A fatigue study has its static study's bodies, supports
                // and loads, none of its own (mitcad#6150).
                if kind == StudyKind::Fatigue && study.kind != kind {
                    study = SimulationStudy::new(study.name, Vec::new());
                }
                study.kind = kind;
                // The temperatures belong to a thermal stress study only.
                if kind != StudyKind::ThermalStress && study.temperatures.is_some() {
                    study.temperatures = None;
                }
                // The print values belong to a print strength study only
                // (mitcad#5986).
                if kind != StudyKind::PrintStrength {
                    study.print = StudyPrint::default();
                    study.infill = None;
                }
                // The wind belongs to an airflow study only (mitcad#6076).
                if kind != StudyKind::Airflow {
                    study.airflow = StudyAirflow::default();
                }
                // The operating point to a propeller study (mitcad#6074).
                if kind != StudyKind::Propeller {
                    study.propeller = StudyPropeller::default();
                }
                // And to a wind turbine study (mitcad#8139).
                if kind != StudyKind::WindTurbine {
                    study.wind_turbine = StudyWindTurbine::default();
                }
                // And to a fan study (mitcad#8138).
                if kind != StudyKind::Fan {
                    study.fan = StudyFan::default();
                }
                // And to a pump study (mitcad#6075).
                if kind != StudyKind::Pump {
                    study.pump = StudyPump::default();
                }
                // The aircraft to an aerodynamics study (mitcad#6073).
                if kind != StudyKind::Aerodynamics {
                    study.aerodynamics = StudyAerodynamics::default();
                }
                // The flight settings belong to a study that flies
                // (mitcad#6077).
                if !flies(kind) {
                    study.flight = StudyFlight::default();
                }
                // The end time belongs to a thermal study (mitcad#6152).
                if kind != StudyKind::Thermal {
                    study.over_time = None;
                }
                // The load cycles to a fatigue study (mitcad#6150).
                if kind != StudyKind::Fatigue {
                    study.fatigue = StudyFatigue::default();
                }
                // The crossover to a loudspeaker study (mitcad#7998).
                if kind != StudyKind::Loudspeaker {
                    study.loudspeaker = StudyLoudspeaker::default();
                }
                // The shaking to a vibration study (mitcad#6433).
                if kind != StudyKind::Vibration {
                    study.vibration = StudyVibration::default();
                }
                // The fall to a drop study (mitcad#6432).
                if kind != StudyKind::Drop {
                    study.drop = StudyDrop::default();
                }
                // The heat in moving air to a cooling study (mitcad#6431).
                if kind != StudyKind::Cooling {
                    study.cooling = StudyCooling::default();
                }
            }
            let off = apply_parts(doc, &mut study, parts)?;
            let renamed = study.name.trim().to_owned();
            // The bodies' names as they are before the edit.
            let settings_off = bodies_off::settings_json(doc, &off);
            doc.edit_simulation_study(&name, study)?;
            let mut answer = json!({"name": renamed});
            if !off.is_empty() {
                answer["settings_off"] = settings_off;
            }
            answer
        }
        SimulationCommand::DeleteSimulationStudy { name } => {
            doc.delete_simulation_study(&name)?;
            json!({})
        }
        SimulationCommand::CopySimulationStudy { name, new_name } => {
            let copy = doc.copy_simulation_study(&name, new_name.as_deref())?;
            json!({"name": copy})
        }
        SimulationCommand::SolveSimulationStudy {
            name,
            cache,
            vtk,
            load_case,
            time,
            report,
            gpu,
            stop_after,
        } => {
            transient::check_time(doc, &name, time)?;
            prepare_solve(doc, name, cache, vtk, load_case, report, gpu)?
                .at_time(time)
                .stopping_after(stop_after)?
                .run()?
        }
        SimulationCommand::ClearSimulationCache { cache } => {
            let removed = ResultsFolder::new(&cache)
                .clear()
                .map_err(|e| ApiError(format!("{cache}: {e}")))?;
            json!({"removed": removed})
        }
        SimulationCommand::FindSimulationContacts { name } => {
            let contacts = doc.find_simulation_contacts(&name)?;
            json!({"contacts": contacts})
        }
        SimulationCommand::FindSimulationBolts { name } => {
            let bolts = doc.find_simulation_bolts(&name)?;
            json!({"bolts": bolts})
        }
        // A topology study's optimised shape as a body (mitcad#3281).
        SimulationCommand::MakeSimulationTopologyBody {
            name,
            threshold,
            smoothing,
        } => {
            let made = doc.make_topology_body(&name, threshold, smoothing)?;
            json!({
                "mesh_feature": made.mesh_feature,
                "feature": made.feature,
                "body": made.body.to_string(),
                "body_name": made.body_name,
                "triangles": made.triangles,
                "volume": made.volume,
                "dropped": made.dropped,
            })
        }
        // mitcad#6431.
        SimulationCommand::UseSimulationCooling {
            name,
            thermal,
            radiation,
        } => simulation_cooling::use_json(doc, &name, &thermal, radiation.unwrap_or(true))?,
        // A study's optimised infill used in the design (mitcad#6068).
        SimulationCommand::UseSimulationInfill { name } => {
            let used = doc.use_simulation_infill(&name)?;
            json!({
                "feature": used.feature,
                "feature_name": used.feature_name,
                "replaced": used.replaced,
                "body": used.body.to_string(),
                "wall_loops": used.wall_loops,
                "zones": used
                    .zones
                    .iter()
                    .map(|z| json!({
                        "density": z.density,
                        "share": z.share,
                        "triangles": z.triangles,
                    }))
                    .collect::<Vec<_>>(),
            })
        }
    })
}

/// The `simulation_studies` query: every study in its file form, each
/// body with its name.
pub(super) fn studies_json<K: Kernel>(doc: &Document<K>) -> Value {
    Value::Array(
        doc.simulation_studies()
            .iter()
            .map(|study| {
                // One this program cannot open (mitcad#7998): its name and why.
                if super::unfinished::closed_study(study) {
                    return super::unfinished::closed_row(study);
                }
                let mut value = serde_json::to_value(study).expect("a study always serializes");
                // A body placed more than once with its placement
                // (mitcad#3896).
                let names: Vec<String> = study
                    .bodies
                    .iter()
                    .map(|b| doc.simulation_body_label(study, b))
                    .collect();
                // Its beams and shells (mitcad#4809): the Browser's rows,
                // each with its name, a shell with whether it is sheet
                // metal, a beam with the joints of BUILD at it.
                if !study.idealisations.is_empty() {
                    let joints = doc.simulation_build_joints(study);
                    let sheets = doc.simulation_sheet_mid_surfaces(study);
                    let rows: Vec<Value> = study
                        .idealisations
                        .iter()
                        .map(|idealisation| {
                            let mut row = json!(idealisation);
                            let index = study
                                .bodies
                                .iter()
                                .position(|b| b.body == idealisation.body);
                            row["name"] = json!(
                                index
                                    .and_then(|i| names.get(i).cloned())
                                    .unwrap_or_else(|| doc.body_name(idealisation.body))
                            );
                            row["sheet_metal"] = json!(
                                index.is_some_and(|i| sheets.get(i).is_some_and(Option::is_some))
                            );
                            let at: Vec<Value> = joints
                                .iter()
                                .filter(|j| index.is_some_and(|i| j.bodies.contains(&i)))
                                .map(|j| {
                                    let other = if Some(j.bodies[0]) == index {
                                        j.bodies[1]
                                    } else {
                                        j.bodies[0]
                                    };
                                    json!({"joint": j.joint, "other": names.get(other),
                                           "connection": j.connection.as_str()})
                                })
                                .collect();
                            row["joints"] = json!(at);
                            row
                        })
                        .collect();
                    value["idealised_bodies"] = json!(rows);
                }
                value["body_names"] = json!(names);
                // Which study it is, also when its name was another one's
                // (mitcad#7414).
                value["identity"] = json!(study.identity.id().number());
                // Its kept results by name (mitcad#6123); their numbers and
                // curves are simulation_comparison's.
                if !study.kept_results.is_empty() {
                    let kept: Vec<&str> =
                        study.kept_results.iter().map(|k| k.name.as_str()).collect();
                    value["kept_results"] = json!(kept);
                }
                // The material the study uses for each body (mitcad#5925):
                // its override, else the body's own; the own one beside it,
                // `own_set` false when nothing sets one (the built-in
                // default).
                let materials: Vec<Value> = study
                    .bodies
                    .iter()
                    .zip(&names)
                    .map(|(body, name)| {
                        let used = doc.simulation_material(study, body);
                        let path =
                            (!body.occurrence.is_empty()).then_some(body.occurrence.0.as_slice());
                        let (own, source) = doc.body_material(body.body, path);
                        let overridden = study
                            .material_of(body.body)
                            .is_some_and(|id| doc.material(id).is_some());
                        let mut row = json!(body);
                        row["name"] = json!(name);
                        row["material"] = json!(used.id);
                        row["material_name"] = json!(used.name);
                        row["override"] = json!(overridden);
                        row["own"] = json!(own.id);
                        row["own_name"] = json!(own.name);
                        row["own_set"] = json!(source != mitcad_model::MaterialSource::Default);
                        // What the material damps by itself (mitcad#7998), a
                        // help where the damping is given.
                        if matches!(study.kind, StudyKind::Vibration | StudyKind::Loudspeaker) {
                            row["loss_factor"] = json!(used.properties.loss_factor);
                        }
                        row
                    })
                    .collect();
                value["body_materials"] = json!(materials);
                // A print strength study's safety factors' minima from its
                // results in this session (mitcad#5986): the Browser's
                // tooltip; `current` false when the design changed since.
                if study.kind == StudyKind::PrintStrength
                    && let Some(results) = doc.simulation_results(&study.name)
                    && let Some(printed) = &results.printed
                {
                    let mut minima = super::simulation_printed::printed_summary(&results, printed);
                    minima["current"] = json!(
                        doc.simulation_key(&study.name)
                            .is_ok_and(|key| key == results.key)
                    );
                    value["printed_results"] = minima;
                }
                // A solved propeller study's thrust, torque and shaft power
                // (mitcad#6074).
                if study.kind == StudyKind::Propeller
                    && let Some(row) = propeller::studies_row(doc, study)
                {
                    value["propeller_results"] = row;
                }
                // A solved wind turbine study's power, torque and thrust
                // (mitcad#8139).
                if study.kind == StudyKind::WindTurbine
                    && let Some(row) = wind_turbine_study::studies_row(doc, study)
                {
                    value["wind_turbine_results"] = row;
                }
                // A solved fan study's best point and thrust (mitcad#8138).
                if study.kind == StudyKind::Fan
                    && let Some(row) = fan_study::studies_row(doc, study)
                {
                    value["fan_results"] = row;
                }
                // A solved pump study's best point (mitcad#6075).
                if study.kind == StudyKind::Pump
                    && let Some(row) = pump_study::studies_row(doc, study)
                {
                    value["pump_results"] = row;
                }
                // An airflow study's wind with its defaults, and its drag in
                // this session (mitcad#6076).
                if study.kind == StudyKind::Airflow {
                    value["airflow"] = json!(study.airflow);
                    if let Some(found) = doc.airflow_results(&study.name)
                        && let Ok(key) = doc.simulation_key(&study.name)
                    {
                        value["airflow_results"] = simulation_airflow::browser_json(&found, &key);
                    }
                }
                // A cooling study's values with their defaults, and its
                // highest temperature in this session (mitcad#6431).
                if study.kind == StudyKind::Cooling {
                    value["cooling"] = json!(study.cooling);
                    if let Some(row) = simulation_cooling::studies_row(doc, &study.name) {
                        value["cooling_results"] = row;
                    }
                }
                // A loudspeaker study's values with their defaults, and what
                // its box is (mitcad#7998).
                if study.kind == StudyKind::Loudspeaker {
                    value["loudspeaker"] = json!(study.loudspeaker);
                    if let Some(row) = loudspeaker_study::studies_row(doc, study) {
                        value["loudspeaker_results"] = row;
                    }
                }
                // A solved aerodynamics study's stall speed, glide and
                // stability (mitcad#6073).
                if study.kind == StudyKind::Aerodynamics
                    && let Some(row) = aerodynamics::studies_row(doc, study)
                {
                    value["aerodynamics_results"] = row;
                }
                // A fatigue study's values with their defaults, and its
                // verdict in this session (mitcad#6150).
                if study.kind == StudyKind::Fatigue {
                    value["fatigue"] = json!(study.fatigue);
                    if let Some(row) = fatigue_study::studies_row(doc, study) {
                        value["fatigue_results"] = row;
                    }
                }
                // A vibration study's values with their defaults, and its
                // verdict in this session (mitcad#6433).
                if study.kind == StudyKind::Vibration {
                    value["vibration"] = json!(study.vibration);
                    if let Some(found) = doc.simulation_results(&study.name)
                        && let Ok(key) = doc.simulation_key(&study.name)
                        && let Ok(strengths) = Strengths::of(doc, &study.name)
                        && let Some(row) = vibration_study::studies_row(
                            &found,
                            &strengths.placed(&found),
                            found.key == key,
                        )
                    {
                        value["vibration_results"] = row;
                    }
                }
                // A nonlinear study's plastic bodies with their laws
                // (mitcad#3354): the Browser's rows under the study.
                if !study.nonlinear.plastic.is_empty() {
                    let laws: Vec<Value> = doc
                        .simulation_plastic_laws(study)
                        .into_iter()
                        .map(|law| {
                            let mut row = json!(law);
                            row["name"] = json!(doc.body_name(law.body));
                            row
                        })
                        .collect();
                    value["plastic_bodies"] = json!(laws);
                }
                // A drop study's settings with their defaults, and how each
                // body yields and breaks (mitcad#6432).
                if study.kind == StudyKind::Drop {
                    value["drop"] = json!(study.drop);
                    value["drop_bodies"] = drop_study::laws_json(doc, study);
                }
                value
            })
            .collect(),
    )
}

/// The `simulation_check` query.
pub(super) fn check_json<K: Kernel>(
    doc: &Document<K>,
    query: &CheckQuery,
) -> Result<Value, ApiError> {
    let problems = doc.simulation_check(&query.study)?;
    // What it does with a body placed more than once (mitcad#3896): not a
    // problem.
    let notes = doc.simulation_notes(&query.study)?;
    Ok(json!({
        "study": query.study,
        "ready": problems.is_empty(),
        "problems": problems,
        "notes": notes,
    }))
}

/// The `simulation_results` query.
pub(super) fn results_json<K: Kernel>(
    doc: &Document<K>,
    query: &ResultsQuery,
) -> Result<Value, ApiError> {
    if propeller::is_propeller(doc, &query.study)? {
        return propeller::results_json(
            doc,
            &query.study,
            query.load_case.as_deref(),
            query.at,
            query.cache.as_deref(),
        );
    }
    if wind_turbine_study::is_wind_turbine(doc, &query.study)? {
        return wind_turbine_study::results_json(
            doc,
            &query.study,
            query.load_case.as_deref(),
            query.at,
            query.cache.as_deref(),
        );
    }
    if fan_study::is_fan(doc, &query.study)? {
        return fan_study::results_json(
            doc,
            &query.study,
            query.load_case.as_deref(),
            query.at,
            query.cache.as_deref(),
        );
    }
    if is_airflow(doc, &query.study) {
        return simulation_airflow::results_json(doc, query);
    }
    if is_cooling(doc, &query.study) {
        return simulation_cooling::results_json(doc, query);
    }
    if pump_study::is_pump(doc, &query.study)? {
        return pump_study::results_json(
            doc,
            &query.study,
            query.load_case.as_deref(),
            query.at,
            query.cache.as_deref(),
        );
    }
    if aerodynamics::is_aerodynamics(doc, &query.study)? {
        return aerodynamics::results_json(
            doc,
            &query.study,
            query.load_case.as_deref(),
            query.at,
            query.cache.as_deref(),
        );
    }
    if fatigue_study::is_fatigue(doc, &query.study)? {
        return fatigue_study::results_json(doc, query);
    }
    if loudspeaker_study::is_loudspeaker(doc, &query.study) {
        return loudspeaker_study::results_json(
            doc,
            &query.study,
            query.load_case.as_deref(),
            query.at,
            query.cache.as_deref(),
        );
    }
    let key = doc.simulation_key(&query.study)?;
    // Current results from the results folder when the session has none
    // (mitcad#5924: a study's eye after the design is opened again).
    if let Some(cache) = &query.cache {
        doc.current_simulation_results(&query.study, Some(&ResultsFolder::new(cache)))?;
    }
    if query.load_case.is_some() && vibration_study::is_vibration(doc, &query.study) {
        return Err(ApiError(format!(
            "{} has no load cases: its results are over its frequencies",
            query.study
        )));
    }
    let (results, so_far) = shown_results(doc, &query.study, query.so_far);
    let Some(results) = results else {
        return Ok(json!({"study": query.study, "solved": false}));
    };
    let mut answer = summary(
        &results,
        query.load_case.as_deref(),
        &Strengths::of(doc, &query.study)?,
    )?;
    // A chosen moment of a drop study (mitcad#6432).
    if let (Some(_), Some(time)) = (&results.impact, query.time) {
        answer["drop"]["moment"] = drop_study::moment_json(&results, &query.study, time)?;
    } else if query.time.is_some() {
        // A chosen time of a study over time (mitcad#6152).
        let (shown, time) = transient::heat_at(&results, &query.study, query.time, true)?;
        let over_time = answer["thermal"]["over_time"].take();
        answer["thermal"] = thermal_summary(&results.mesh, &shown);
        answer["thermal"]["over_time"] = over_time;
        answer["thermal"]["time"] = json!(time);
    }
    answer["study"] = json!(query.study);
    answer["solved"] = json!(true);
    answer["current"] = json!(results.key == key);
    // A solve that runs has not carried its load yet (mitcad#6969).
    if so_far.is_object() {
        answer["nonlinear"]["completed"] = json!(false);
        answer["so_far"] = so_far;
    }
    // An optimised infill's mass and filament from the print's estimate,
    // beside the uniform infill's (mitcad#6068).
    if answer["printed"]["optimised"].is_object() {
        answer["printed"]["optimised"]["estimate"] =
            super::simulation_printed::optimised_estimate(doc, doc.simulation_study(&query.study)?);
    }
    if let Some(point) = query.at {
        answer["probe"] = probe_json(
            &results,
            &query.study,
            query.load_case.as_deref(),
            query.time,
            point,
        )?;
    }
    Ok(answer)
}

/// The study's results at a point of its bodies, the load case named (none:
/// every one): what `simulation_results` answers as `probe` and the report
/// lists.
fn probe_json(
    results: &StoredResults,
    study: &str,
    load_case: Option<&str>,
    time: Option<f64>,
    point: [f64; 3],
) -> Result<Value, ApiError> {
    let location = locate(&results.mesh, point);
    let probes: Vec<Value> = selected_cases(results, load_case)?
        .map(|case| match location {
            Some(location) => {
                let values = values_at(&results.mesh, case, location);
                let [s1, s2, s3] = values.stress.principal();
                json!({
                    "load_case": case.load_case,
                    "displacement": values.displacement,
                    "von_mises": values.stress.von_mises(),
                    "principal": [s1, s2, s3],
                    "stress": values.stress.0,
                    "strain": values.strain.0,
                })
            }
            None => json!({"load_case": case.load_case, "outside": true}),
        })
        .collect();
    let mut probe = json!({"at": point, "body": location.map(|l| results.bodies[results.mesh.elements[l.element].body].clone()), "cases": probes});
    // The temperature and heat flux there (mitcad#3277).
    if let (true, Some(location)) = (results.thermal.is_some(), location) {
        let (thermal, _) = transient::heat_at(results, study, time, true)?;
        let (temperature, flux) =
            mitcad_fea::thermal::thermal_values_at(&results.mesh, &thermal, location);
        probe["temperature"] = json!(temperature);
        probe["heat_flux"] = json!(flux.map(|q| q * SOLVER_FLUX_TO_W_M2));
        // Its temperature over time (mitcad#6152).
        if let Some(times) = transient::times_of(results) {
            probe["over_time"] = transient::curve_json(results, times, location);
        }
    }
    // A vibration study's curve there over the frequencies
    // (mitcad#6433).
    if let (Some(vibration), Some(location)) = (&results.vibration, location) {
        probe["vibration"] = vibration_study::probe_json(results, vibration, location);
    }
    // What a drop does to the place over time (mitcad#6432).
    if let (Some(impact), Some(location)) = (&results.impact, location) {
        probe["over_time"] = drop_study::curve_json(results, impact, location);
    }
    // A nonlinear study's load–displacement curve there: every step's
    // load factor, displacement and equivalent plastic strain
    // (mitcad#3279).
    if let (Some(nonlinear), Some(location)) = (&results.nonlinear, location) {
        let curve: Vec<Value> = results
            .solution
            .cases
            .iter()
            .zip(&nonlinear.summary.factors)
            .enumerate()
            .map(|(index, (case, factor))| {
                let u = displacement_at(&results.mesh, &case.displacement, location);
                json!({
                    "step": case.load_case,
                    "factor": factor,
                    "displacement": u,
                    "magnitude": (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt(),
                    "plastic_strain": nonlinear.plastic_strain_at(&results.mesh, index, location),
                })
            })
            .collect();
        probe["curve"] = json!(curve);
    }
    Ok(probe)
}

/// A heat conduction's results in brief (mitcad#3277): the coldest and
/// hottest places, the largest heat flux (W/m²) and the heat through each
/// condition (W, into the bodies).
fn thermal_summary(mesh: &mitcad_fea::Mesh, thermal: &mitcad_fea::ThermalSolution) -> Value {
    let node = |index: usize| mesh.nodes.get(index).copied().unwrap_or_default();
    let ((cold, low), (hot, high)) = thermal.temperature_range();
    let (fluxed, flux) = thermal.max_flux(mesh);
    let heat: Vec<Value> = thermal
        .heat
        .iter()
        .map(|h| json!({"condition": h.condition, "heat": h.heat * SOLVER_HEAT_TO_W}))
        .collect();
    json!({
        "min_temperature": {"value": low, "at": node(cold)},
        "max_temperature": {"value": high, "at": node(hot)},
        "max_heat_flux": {"value": flux * SOLVER_FLUX_TO_W_M2, "at": node(fluxed)},
        "heat": heat,
        "iterations": thermal.iterations,
    })
}

/// The `simulation_cache` query: the results files and their size.
pub(super) fn cache_json(query: &CacheQuery) -> Result<Value, ApiError> {
    let folder = ResultsFolder::new(&query.cache);
    let files = folder
        .files()
        .map_err(|e| ApiError(format!("{}: {e}", query.cache)))?;
    let bytes: u64 = files.iter().map(|(_, size)| size).sum();
    Ok(json!({"files": files.len(), "bytes": bytes}))
}

fn selected_cases<'a>(
    results: &'a StoredResults,
    wanted: Option<&'a str>,
) -> Result<impl Iterator<Item = &'a mitcad_fea::StaticResult> + 'a, ApiError> {
    if let Some(wanted) = wanted
        && !results.solution.cases.iter().any(|c| c.load_case == wanted)
    {
        return Err(ApiError(format!("there is no load case {wanted}")));
    }
    Ok(results
        .solution
        .cases
        .iter()
        .filter(move |c| wanted.is_none_or(|w| c.load_case == w)))
}

/// The mesh in brief: its nodes and elements, and per body the checks
/// after meshing when the mesher made it (mitcad#2630), with what they mean
/// for the results in words (`warnings`) and the places of nearly flat
/// elements at the largest stress (`flat_at_peak`, mitcad#6764; left out
/// when there are none).
pub(super) fn mesh_summary(results: &StoredResults) -> Value {
    let mut out = json!({
        "nodes": results.mesh.nodes.len(),
        "elements": results.mesh.elements.len(),
    });
    let info = serde_json::from_str::<Value>(&results.mesh_info).ok();
    if let Some(bodies) = info.as_ref().and_then(|info| info.get("bodies")) {
        out["bodies"] = bodies.clone();
    }
    let mut warnings = info
        .as_ref()
        .map(simulation_warnings::mesh_warnings)
        .unwrap_or_default();
    let flat = simulation_warnings::flat_at_peaks(results, info.as_ref());
    warnings.extend(simulation_warnings::flat_warnings(&flat));
    warnings.extend(simulation_warnings::wall_warnings(results));
    if info.is_some() || !warnings.is_empty() {
        out["warnings"] = json!(warnings);
    }
    if !flat.is_empty() {
        out["flat_at_peak"] = json!(flat);
    }
    out
}

/// The solver of the results: the method, the unknowns, the memory it held
/// and the device its solves ran on (mitcad#3882: `CPU`, or the GPU's
/// adapter with its graphics interface; empty in a file that does not
/// record it). `fallback` is there only when the CPU solved it because the
/// GPU `device` could not: `reason` `memory`, it did not fit in the GPU's
/// memory (mitcad#7295).
fn solver_json(results: &StoredResults) -> Value {
    let mut solver = json!({
        "method": match results.solution.method {
            mitcad_fea::Method::Direct => "direct",
            mitcad_fea::Method::Iterative => "iterative",
        },
        "dofs": results.solution.dofs,
        "memory": results.solution.memory,
        "device": results.solution.device,
    });
    if let Some(gpu) = &results.solution.gpu_full {
        solver["fallback"] = json!({"device": gpu, "reason": "memory"});
    }
    solver
}

/// The Aircraft Loads of a study's results (mitcad#8144): each with the flight
/// it is of, the aircraft's lift (N) and drag, the surfaces whose strips act on
/// the study's bodies, and their whole force (N) and moment about the design's
/// origin (N·mm).
fn put_air_loads(answer: &mut Value, results: &StoredResults) {
    let loads = AirLoad::all_of(results);
    if loads.is_empty() {
        return;
    }
    if let Some(all) = answer["warnings"].as_array_mut() {
        all.extend(loads.iter().flat_map(AirLoad::told).map(Value::String));
    }
    answer["air_loads"] = json!(loads);
}

/// The results in brief: the mesh, the solver and per load case the
/// largest displacement and von Mises stress (with their nodes' places and,
/// at the stress's, its body's tensile strength), the lowest safety factor,
/// the lowest factor against the tensile strength (mitcad#3354) and the
/// reactions.
fn summary(
    results: &StoredResults,
    load_case: Option<&str>,
    strengths: &Strengths,
) -> Result<Value, ApiError> {
    let mesh = &results.mesh;
    let node = |index: usize| mesh.nodes.get(index).copied().unwrap_or_default();
    let node_bodies = mesh.node_bodies();
    // Each body's strengths, found by the body and not by its number: the
    // mesh does not number a study's beams and shells.
    let placed = strengths.placed(results);
    // The rubber's largest stretches step by step (mitcad#6434).
    let stretches = simulation_rubber::stretches(results, &placed);
    let mut warnings = simulation_safety::warnings(results, &placed);
    warnings.extend(simulation_rubber::past_the_data(
        results, &placed, &stretches,
    ));
    let cases: Vec<Value> = selected_cases(results, load_case)?
        .map(|case| {
            let (moved, displacement) = case.max_displacement();
            let (stressed, von_mises) = case.max_von_mises(mesh);
            // Yield strength over the averaged von Mises stress, over the
            // bodies whose material gives a yield strength; the tensile
            // strength over it likewise (mitcad#3354).
            // A mode shape's stresses are relative: no safety factor. A
            // printed part's strength is not its solid plastic's: it has its
            // own factors.
            let modes = results.eigen.is_some();
            let printed = results.printed.is_some();
            let stresses: Vec<f64> = if modes || printed {
                Vec::new()
            } else {
                let nodal = case.nodal_stress(mesh);
                nodal.iter().map(|tensor| tensor.von_mises()).collect()
            };
            let stressed_body = node_bodies.get(stressed).copied();
            let reactions: Vec<Value> = case
                .reactions
                .iter()
                .map(|r| json!({"support": r.support, "force": r.force, "moment": r.moment}))
                .collect();
            let mut out = json!({
                "name": case.load_case,
                "max_displacement": {"value": displacement, "at": node(moved)},
                "max_von_mises": {
                    "value": von_mises,
                    "at": node(stressed),
                    "body": stressed_body.and_then(|body| results.bodies.get(body)),
                },
                "min_safety_factor":
                    lowest_factor(results, &placed, &stresses, &case.load_case, |s| s.yields),
                "reactions": reactions,
                "iterations": case.iterations,
            });
            // The supports' sum and the loads' (mitcad#6149); a mode's shape
            // has neither.
            if !modes {
                simulation_reactions::add_sums(&mut out, case);
            }
            // The tensile strength against the largest stress (mitcad#3354):
            // the strength of the body the stress is in, and the lowest
            // tensile strength over the stress; null for a printed part.
            if !modes {
                out["max_von_mises"]["tensile_strength"] = json!(
                    stressed_body
                        .filter(|_| !printed)
                        .and_then(|body| placed.solids.get(body))
                        .and_then(|strength| strength.tensile)
                );
                out["min_tensile_factor"] =
                    lowest_factor(results, &placed, &stresses, &case.load_case, |s| s.tensile);
            }
            // Contacts that open and slide, bolts (mitcad#3278).
            if let Some(contact) = results
                .contact
                .as_ref()
                .and_then(|c| c.cases.iter().find(|c| c.load_case == case.load_case))
            {
                out["contacts"] = contact_cases_json(contact);
                out["bolts"] = json!(
                    contact
                        .bolts
                        .iter()
                        .map(
                            |b| json!({"bolt": b.bolt, "force": b.force, "shortening": b.shortening,
                            "length": b.length, "material": strengths.bolt_materials.get(&b.bolt)})
                        )
                        .collect::<Vec<Value>>()
                );
                out["load_steps"] = json!(contact.steps);
                out["contact_iterations"] = json!(contact.iterations);
            }
            out
        })
        .collect();
    let mut answer = json!({
        "key": results.key,
        "bodies": results.bodies,
        "mesh": mesh_summary(results),
        "solver": solver_json(results),
        "units": {"length": "mm", "force": "N", "stress": "MPa", "temperature": "°C",
                  "heat_flux": "W/m²", "heat": "W"},
        "cases": cases,
        "thermal": results.thermal.as_ref().map(|thermal| thermal_summary(mesh, thermal)),
        "material_notes": strengths.material_notes,
        "method_notes": strengths.method_notes,
        "warnings": warnings,
    });
    put_air_loads(&mut answer, results);
    // A thermal study over time (mitcad#6152): the summary above is of the
    // last time solved.
    if let Some(times) = transient::times_of(results) {
        answer["thermal"]["time"] = json!(times.times.last());
        answer["thermal"]["over_time"] =
            transient::over_time_json(results, times, &strengths.probes);
    }
    // Beams and shells (mitcad#3280).
    if let Some(structural) = &results.structural {
        beams_and_shells_json(&mut answer, results, structural, &placed, load_case);
    }
    // A study solved with mesh convergence (mitcad#3330): its history.
    if let Ok(info) = serde_json::from_str::<Value>(&results.mesh_info)
        && let Some(history) = info.get("convergence")
    {
        answer["convergence"] = history.clone();
    }
    match &results.eigen {
        Some(eigen) => {
            answer["analysis"] = json!(match eigen.kind {
                mitcad_fea::EigenKind::Modal => "modal",
                mitcad_fea::EigenKind::Buckling => "buckling",
            });
            answer["modes"] = modes_json(eigen);
            answer["load_case"] = json!(eigen.load_case);
            if eigen.only_reversed() {
                answer["no_multiplier_up_to"] = json!(mitcad_fea::modal::BUCKLING_SEARCH);
            }
            if let Some(first) = simulation_safety::yields_before(eigen, &results.bodies, &placed) {
                answer["yields_first"] = first;
            }
            if eigen.kind == mitcad_fea::EigenKind::Modal {
                answer["total_mass"] = json!(eigen.total_mass);
                answer["centre_of_mass"] = json!(eigen.centre);
                answer["units"]["frequency"] = json!("Hz");
                answer["units"]["mass"] = json!("t");
            }
        }
        None => match &results.nonlinear {
            // A nonlinear study's steps (mitcad#3279).
            Some(nonlinear) => {
                answer["analysis"] = json!("nonlinear");
                answer["nonlinear"] = nonlinear_json(results, nonlinear);
                simulation_rubber::add_to_steps(
                    &mut answer["nonlinear"],
                    results,
                    &stretches,
                    strengths.motions_of(results),
                );
            }
            None => answer["analysis"] = json!("static"),
        },
    }
    // A topology study's optimisation; its cases are the check of its
    // shape (mitcad#3281).
    if let Some(topology) = &results.topology {
        answer["analysis"] = json!("topology");
        answer["topology"] = topology_json(results, topology, &placed);
    }
    // A part as printed (mitcad#5986): its safety factors' minima and its
    // mass.
    if let Some(printed) = &results.printed {
        answer["analysis"] = json!("print_strength");
        answer["printed"] = super::simulation_printed::printed_summary(results, printed);
    }
    // How strongly the bodies shake (mitcad#6433).
    if let Some(vibration) = &results.vibration {
        let (summary, warnings) = vibration_study::summary_json(results, vibration, &placed);
        answer["analysis"] = json!("vibration");
        answer["vibration"] = summary;
        answer["units"]["frequency"] = json!("Hz");
        answer["units"]["acceleration"] = json!("g");
        if let Some(all) = answer["warnings"].as_array_mut() {
            all.extend(warnings.into_iter().map(Value::String));
        }
    }
    // A fall or a knock over time (mitcad#6432).
    if let Some(impact) = &results.impact {
        drop_study::add_summary(&mut answer, results, impact, &placed);
    }
    Ok(answer)
}

/// A topology study's optimisation (mitcad#3281): how it ended, the update
/// method, the last design's compliance and share of the design space,
/// the voxel grid, the history per iteration, the check of its shape and
/// the shape's lowest safety factor.
fn topology_json(
    results: &StoredResults,
    topology: &mitcad_fea::TopologyResult,
    placed: &Placed,
) -> Value {
    use mitcad_fea::topology::Role;
    let count = |role: Role| topology.roles.iter().filter(|r| **r == role).count();
    let history: Vec<Value> = topology
        .history
        .iter()
        .enumerate()
        .map(|(index, step)| {
            json!({
                "compliance": step.compliance,
                "volume_fraction": step.volume_fraction,
                "change": step.change,
                "beta": step.beta,
                "solver_iterations": step.solver_iterations,
                "stress": step.stress,
                "round": topology.lightest.as_ref().map(|l| round_of(l, index)),
            })
        })
        .collect();
    let check = topology
        .verification
        .as_ref()
        .map(|check| match &check.compliance {
            Ok(compliance) => json!({
                "compliance": compliance,
                "voxel_compliance": check.voxel_compliance,
                "difference": check.difference(),
                "volume": check.volume,
            }),
            Err(why) => json!({
                "error": why,
                "voxel_compliance": check.voxel_compliance,
                "volume": check.volume,
            }),
        });
    // The checked shape's lowest safety factor: the lowest yield strength of
    // the bodies it is made of over the largest von Mises stress.
    let strength = placed.solids.first().and_then(|strength| strength.yields);
    let safety = strength.and_then(|strength| {
        results
            .solution
            .cases
            .iter()
            .map(|case| case.max_von_mises(&results.mesh).1)
            .fold(None, |most: Option<f64>, s| {
                Some(most.map_or(s, |m| m.max(s)))
            })
            .filter(|s| *s > 0.0)
            .map(|stress| strength / stress)
    });
    // mm³ · g/cm³ = 1e-6 kg.
    let mass = |volume: f64| placed.density.map(|density| volume * density * 1e-6);
    // The iterations ended before the design settled (mitcad#6645).
    let notes: Vec<&str> = (topology.status == mitcad_fea::TopologyStatus::IterationLimit)
        .then_some(mitcad_fea::topology::lightest::NOT_SETTLED)
        .into_iter()
        .collect();
    let grid = &topology.grid;
    let info = serde_json::from_str::<Value>(&results.mesh_info).ok();
    let fact = |key: &str| info.as_ref().and_then(|info| info.get(key).cloned());
    let design_space = fact("design_space");
    json!({
        "status": match topology.status {
            mitcad_fea::TopologyStatus::Converged => "converged",
            mitcad_fea::TopologyStatus::IterationLimit => "iteration_limit",
            mitcad_fea::TopologyStatus::Stopped => "stopped",
        },
        "update": match topology.update {
            mitcad_fea::UpdateMethod::OptimalityCriteria => "optimality_criteria",
            mitcad_fea::UpdateMethod::Mma => "mma",
        },
        "penalty": topology.penalty,
        "iterations": topology.history.len(),
        "compliance": topology.compliance(),
        "volume_fraction": topology.volume_fraction(),
        "target": topology.target,
        "design_volume": topology.design_volume,
        "design_space": design_space,
        "overhang": fact("overhang"),
        "grid": {"origin": grid.origin, "size": grid.size, "cells": grid.cells},
        "voxels": {"design": count(Role::Design), "kept": count(Role::Solid), "empty": count(Role::Void)},
        "history": history,
        "check": check,
        "min_safety_factor": safety,
        "stress_limit": topology.stress_limit,
        "notes": notes,
        "lightest": topology
            .lightest
            .as_ref()
            .map(|found| lightest_json(found, false, &mass)),
    })
}

/// The `simulation_topology_shape` query (mitcad#3281): the optimised
/// shape of a topology study's results (the session's, current or not) as
/// triangles.
pub(super) fn topology_shape_json<K: Kernel>(
    doc: &Document<K>,
    query: &TopologyShapeQuery,
) -> Result<Value, ApiError> {
    let study = doc.simulation_study(&query.study)?;
    let key = doc.simulation_key(&query.study)?;
    let Some(results) = doc.simulation_results(&query.study) else {
        return Ok(json!({"study": query.study, "solved": false}));
    };
    let topology = results
        .topology
        .as_ref()
        .ok_or_else(|| ApiError(format!("{} has no optimized shape", query.study)))?;
    let threshold = query.threshold.unwrap_or(study.topology.threshold);
    if !(threshold.is_finite() && threshold > 0.0 && threshold < 1.0) {
        return Err(ApiError("the threshold must be between 0 and 1".to_owned()));
    }
    let smoothing = query.smoothing.unwrap_or(study.topology.smoothing);
    if smoothing > mitcad_model::simulation::topology::MAX_SMOOTHING {
        return Err(ApiError(format!(
            "the shape takes at most {} smoothing steps",
            mitcad_model::simulation::topology::MAX_SMOOTHING
        )));
    }
    let shape = shape_of(topology, threshold, smoothing);
    let mut answer = shape_json(&shape);
    answer["study"] = json!(query.study);
    answer["solved"] = json!(true);
    answer["current"] = json!(results.key == key);
    answer["threshold"] = json!(threshold);
    Ok(answer)
}

/// A shape's triangles as flat lists, its volume and the pieces dropped.
fn shape_json(shape: &mitcad_fea::topology::iso::IsoSurface) -> Value {
    let points: Vec<f64> = shape.points.iter().flatten().copied().collect();
    let triangles: Vec<u32> = shape.triangles.iter().flatten().copied().collect();
    json!({
        "points": points,
        "triangles": triangles,
        "volume": shape.volume(),
        "dropped": shape.dropped,
    })
}

/// The beams' and shells' results (mitcad#3280): each member's stations
/// (its diagrams: the internal forces, the section's stresses and the
/// displacement along it) and each shell body's largest stresses on both
/// faces, per selected case; each case's largest displacement and stress
/// of the beam and shell bodies; the model's beams, shells, couplings and
/// the bodies that stayed solid.
fn beams_and_shells_json(
    answer: &mut Value,
    results: &StoredResults,
    structural: &mitcad_fea::StructuralResults,
    placed: &Placed,
    load_case: Option<&str>,
) {
    let wanted: Vec<(usize, &str)> = results
        .solution
        .cases
        .iter()
        .enumerate()
        .filter(|(_, c)| load_case.is_none_or(|name| c.load_case == name))
        .map(|(i, c)| (i, c.load_case.as_str()))
        .collect();
    let members: Vec<Value> = structural
        .members
        .iter()
        .map(|member| {
            let cases: Vec<Value> = wanted
                .iter()
                .filter_map(|&(i, name)| {
                    let stations = member.cases.get(i)?;
                    let list: Vec<Value> = stations
                        .iter()
                        .map(|s| {
                            let f = &s.forces;
                            json!({
                                "at": s.at,
                                "axial": f.axial,
                                "shear": f.shear,
                                "torsion": f.torsion,
                                "bending": f.bending,
                                "normal_max": s.stress.normal_max,
                                "normal_min": s.stress.normal_min,
                                "shear_stress": s.stress.shear,
                                "equivalent": s.stress.equivalent,
                                "displacement": &s.displacement[..3],
                                "rotation": &s.displacement[3..],
                            })
                        })
                        .collect();
                    let equivalent = stations
                        .iter()
                        .map(|s| s.stress.equivalent)
                        .fold(0.0, f64::max);
                    let deflection = stations
                        .iter()
                        .map(|s| {
                            let d = s.displacement;
                            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
                        })
                        .fold(0.0, f64::max);
                    Some(json!({
                        "load_case": name,
                        "max_equivalent": equivalent,
                        "max_displacement": deflection,
                        "stations": list,
                    }))
                })
                .collect();
            // Its line and its section's principal axes (mitcad#4809).
            json!({"name": member.name, "length": member.length, "cases": cases,
                   "start": member.start, "end": member.end, "axes": member.axes})
        })
        .collect();
    let shells: Vec<Value> = structural
        .shells
        .iter()
        .map(|shell| {
            let cases: Vec<Value> = wanted
                .iter()
                .filter_map(|&(i, name)| {
                    let c = shell.cases.get(i)?;
                    Some(json!({
                        "load_case": name,
                        "max_von_mises_bottom": c.max_von_mises[0],
                        "max_von_mises_top": c.max_von_mises[1],
                        "max_displacement": c.max_displacement,
                    }))
                })
                .collect();
            json!({"name": shell.name, "thickness": shell.thickness, "cases": cases})
        })
        .collect();
    answer["members"] = json!(members);
    answer["shells"] = json!(shells);
    if let Some(cases) = answer["cases"].as_array_mut() {
        for (case, &(i, _)) in cases.iter_mut().zip(&wanted) {
            let displaced = structural.max_displacement(i);
            let own = json!({
                "max_displacement": displaced.map(|(at, value)| json!({"value": value, "at": at})),
                "max_von_mises": largest_on_idealised(structural, placed, i),
            });
            // The case's largest are those of every body, not the solids'.
            for key in ["max_displacement", "max_von_mises"] {
                let value = |of: &Value| of[key]["value"].as_f64();
                if value(&own) > value(case) {
                    case[key] = own[key].clone();
                }
            }
            case["beams_and_shells"] = own;
        }
    }
    if let Ok(info) = serde_json::from_str::<Value>(&results.mesh_info)
        && let Some(model) = info.get("beams_and_shells")
    {
        answer["beams_and_shells"] = model.clone();
    }
}

/// A nonlinear study's steps (mitcad#3279): per kept step (its case) its
/// name, load factor, Newton iterations and largest equivalent plastic
/// strain; every load increment tried with its relative residual per
/// iteration (the convergence history); and why the study stopped short
/// of the full load, in words.
fn nonlinear_json(results: &StoredResults, nonlinear: &mitcad_fea::NonlinearResults) -> Value {
    let summary = &nonlinear.summary;
    let steps: Vec<Value> = results
        .solution
        .cases
        .iter()
        .zip(&summary.factors)
        .enumerate()
        .map(|(index, (case, factor))| {
            let plastic = nonlinear
                .nodal_plastic_strain(&results.mesh, index)
                .map(|values| values.iter().copied().fold(0.0, f64::max));
            json!({
                "name": case.load_case,
                "factor": factor,
                "iterations": case.iterations,
                "max_plastic_strain": plastic,
            })
        })
        .collect();
    let history: Vec<Value> = summary
        .increments
        .iter()
        .map(|increment| {
            json!({
                "from": increment.from,
                "to": increment.to,
                "converged": increment.converged,
                "residuals": increment.residuals,
            })
        })
        .collect();
    json!({
        "large_displacements": summary.large_displacements,
        "load_case": summary.load_case,
        "plastic": !nonlinear.plastic_strain.is_empty(),
        "completed": summary.stopped.is_none(),
        "stopped": summary.stopped,
        "steps": steps,
        "history": history,
    })
}

/// A case's contacts that open and slide (mitcad#3278): per contact its
/// normal and friction forces (N), its largest pressure (MPa) and
/// penetration (mm) and the areas touching and sliding (mm²).
fn contact_cases_json(case: &mitcad_fea::ContactCase) -> Value {
    Value::Array(
        case.contacts
            .iter()
            .map(|c| {
                json!({
                    "contact": c.contact,
                    "normal_force": c.normal_force,
                    "friction_force": c.friction_force,
                    "max_pressure": c.max_pressure,
                    "max_penetration": c.max_penetration,
                    "touching_area": c.touching_area,
                    "sliding_area": c.sliding_area,
                })
            })
            .collect(),
    )
}

/// A modal or buckling study's modes (mitcad#3276): per mode its name (its
/// case's: "Mode 1", ...), modal: the frequency, ω², whether it is a
/// rigid-body mode, the participation factors, the effective masses and
/// their shares of the total (X, Y, Z, then about X, Y, Z through the
/// centre of mass); buckling: the load multiplier and whether it is
/// negative (buckling under the load reversed).
fn modes_json(eigen: &mitcad_fea::EigenSummary) -> Value {
    let modes: Vec<Value> = eigen
        .modes
        .iter()
        .enumerate()
        .map(|(index, mode)| {
            let name = mitcad_fea::modal::mode_name(index);
            match eigen.kind {
                mitcad_fea::EigenKind::Modal => {
                    let share: Vec<f64> = mode
                        .effective_mass
                        .iter()
                        .zip(&eigen.total_mass)
                        .map(|(m, total)| if *total > 0.0 { m / total } else { 0.0 })
                        .collect();
                    json!({
                        "name": name,
                        "frequency": mode.frequency(),
                        "eigenvalue": mode.eigenvalue,
                        "rigid": mode.rigid,
                        "participation": mode.participation,
                        "effective_mass": mode.effective_mass,
                        "mass_fraction": share,
                    })
                }
                mitcad_fea::EigenKind::Buckling => json!({
                    "name": name,
                    "multiplier": mode.eigenvalue,
                    "reversed": mode.reversed(),
                }),
            }
        })
        .collect();
    Value::Array(modes)
}

/// Which stresses and strains a field shows at a node that several elements
/// share (mitcad#8205).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum FieldAveraging {
    /// The average over the elements of the body.
    #[default]
    Averaged,
    /// Each element's own.
    Unaveraged,
}

/// Whether a study's results have each element's own stresses and strains
/// (mitcad#8205). A drop study's picture leaves out what broke, node by node.
pub(super) fn keeps_elements(kind: StudyKind) -> bool {
    matches!(
        kind,
        StudyKind::Static
            | StudyKind::Modal
            | StudyKind::Buckling
            | StudyKind::ThermalStress
            | StudyKind::Nonlinear
            | StudyKind::Topology
            | StudyKind::PrintStrength
    )
}

/// That a quantity is asked for unaveraged that has one value at each node.
pub(super) fn not_by_element(study: &str) -> ApiError {
    ApiError(format!(
        "{study} has nothing unaveraged of this quantity: only the stresses and strains of its solid bodies are kept for each element"
    ))
}

/// The `simulation_field` query: the outside of a study's results mesh
/// coloured by a quantity, for the results view.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FieldQuery {
    pub(super) study: String,
    /// The load case (a nonlinear study's step); the first when left out
    /// (a nonlinear study's last step).
    #[serde(default)]
    pub(super) load_case: Option<String>,
    /// `displacement` (default), `displacement_x` (`_y`, `_z`),
    /// `von_mises`, `max_principal`, `min_principal`, `tresca`,
    /// `plastic_strain` (a nonlinear study's), `stretch` (one with large
    /// displacements, mitcad#6434); with contacts that open and
    /// slide or bolts (mitcad#3278) `contact_pressure`, `contact_gap`,
    /// `contact_sliding`, `contact_status` (0 open, 1 sticking, 2 sliding).
    #[serde(default)]
    pub(super) quantity: Option<String>,
    /// The displacement's scale for the deformed shape (0: undeformed;
    /// none: the automatic scale, the largest displacement a twentieth of
    /// the mesh's size).
    #[serde(default)]
    pub(super) scale: Option<f64>,
    /// A section through the results (mitcad#3881): the side its normal
    /// points to taken away, the cut face valued.
    #[serde(default)]
    pub(super) section: Option<SectionInput>,
    /// Points labelled with the shown quantity (mitcad#3881), each
    /// `{name, at}`; the study's probes when left out.
    #[serde(default)]
    probes: Option<Vec<StudyProbe>>,
    /// A member diagram's size (mitcad#4809): how far its largest value
    /// stands off its member, mm.
    #[serde(default)]
    size: Option<f64>,
    /// Values whose iso-surfaces inside the bodies are drawn (mitcad#5178),
    /// at most [`MAX_ISO`].
    #[serde(default)]
    pub(super) iso: Vec<f64>,
    /// Whether the undeformed outline is given (mitcad#5178).
    #[serde(default)]
    pub(super) outline: bool,
    /// Another load case or study shown beside this one (mitcad#5178).
    #[serde(default)]
    beside: Option<BesideInput>,
    /// An airflow study's flow (mitcad#6076): `mean` (the default) or
    /// `last`.
    #[serde(default)]
    pub(super) moment: Option<FlowMoment>,
    /// The time (s) a thermal study over time is shown at (mitcad#6152);
    /// the last one solved when left out.
    #[serde(default)]
    time: Option<f64>,
    /// The temperature (°C) `time_to_reach` shows the time to
    /// (mitcad#6152).
    #[serde(default)]
    reach: Option<f64>,
    /// The frequency (Hz) a vibration study is shown at (mitcad#6433); that
    /// of its largest stress when left out.
    #[serde(default)]
    pub(super) frequency: Option<f64>,
    /// The phase (degrees) of the period its shape is shown at; that of the
    /// largest movement when left out.
    #[serde(default)]
    pub(super) phase: Option<f64>,
    /// Whether both parts of its swinging shape are given, to be played.
    #[serde(default)]
    pub(super) motion: bool,
    /// Whether the elements' edges are drawn over the results
    /// (mitcad#6728).
    #[serde(default)]
    mesh_edges: bool,
    /// The size (mm) of a grid of lines drawn over the results
    /// (mitcad#6728); none without it.
    #[serde(default)]
    grid: Option<f64>,
    /// Whether the study's supports and loads are given where the shape
    /// drawn has them (mitcad#6728).
    #[serde(default)]
    glyphs: bool,
    /// Whether a nonlinear study that is being solved shows the load steps
    /// kept so far (mitcad#6969), as `simulation_results`' `so_far`.
    #[serde(default)]
    so_far: bool,
    /// The places of a path, each with the body it is read in where it is of
    /// one (mitcad#8145): the answer is then what the probes would read there
    /// (`along`) and no picture.
    #[serde(skip)]
    pub(super) along: Option<Vec<AlongPlace>>,
    /// Whether stresses and strains are averaged at the nodes or each
    /// element's own (mitcad#8205).
    #[serde(default)]
    pub(super) averaging: FieldAveraging,
    /// Whether the answer names the element of each triangle (`elements`) and
    /// the results it is of (`results`), for `simulation_element`
    /// (mitcad#8205).
    #[serde(default)]
    elements: bool,
    /// The element whose nodes `simulation_element` reads in place of the
    /// picture.
    #[serde(skip)]
    pub(super) element: Option<i64>,
}

/// A place of a path and the number of the mesh's body it is read in; without
/// one, of whichever it lies in.
pub(super) type AlongPlace = ([f64; 3], Option<usize>);

impl FieldQuery {
    /// What is drawn over the results.
    pub(super) fn overlays(&self) -> overlays::Wanted<'_> {
        overlays::Wanted {
            study: &self.study,
            mesh_edges: self.mesh_edges,
            grid: self.grid,
            glyphs: self.glyphs,
        }
    }
}

/// A study's results to answer with: the load steps kept so far of a
/// nonlinear study that is being solved, when asked for (`so_far`) and there
/// are any, else its last results; and `so_far`'s answer, null for the
/// latter (mitcad#6969).
pub(super) fn shown_results<K: Kernel>(
    doc: &Document<K>,
    study: &str,
    so_far: bool,
) -> (Option<Arc<StoredResults>>, Value) {
    if so_far && let Some(live) = doc.live_simulation_results(study) {
        let factors = live.nonlinear.as_ref().map_or(&[] as &[f64], |nonlinear| {
            nonlinear.summary.factors.as_slice()
        });
        let reached = json!({"steps": factors.len(), "load": factors.last()});
        return (Some(live), reached);
    }
    (doc.simulation_results(study), Value::Null)
}

/// The most iso-surfaces one `simulation_field` draws.
const MAX_ISO: usize = 8;

/// The largest safety factor a field shows (mitcad#5178): where the
/// stress is nearly zero the factor is unbounded.
const SAFETY_FACTOR_CAP: f64 = 100.0;

/// The results shown beside a field's (mitcad#5178): another load case of
/// the same study, or another study (its `load_case`, else its first).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BesideInput {
    #[serde(default)]
    study: Option<String>,
    #[serde(default)]
    load_case: Option<String>,
}

/// A section plane of `simulation_field` (mitcad#3881): its `normal` and
/// either its `origin` (mm) or its `share` (0 to 1: where it lies across
/// the drawn bodies along the normal; 0.5 when neither is given).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SectionInput {
    pub(super) normal: [f64; 3],
    #[serde(default)]
    pub(super) origin: Option<[f64; 3]>,
    #[serde(default)]
    pub(super) share: Option<f64>,
}

/// A field, its answer's `section` and the plane it is cut by, if any.
type Sectioned = (
    mitcad_fea::surface::SurfaceField,
    Value,
    Option<mitcad_fea::cut::CutPlane>,
);

/// `field` cut by the section `input` asks for (mitcad#3881), with
/// `places` (each mesh node as drawn) and `nodal` (each node's value, or each
/// element's own at its nodes, mitcad#8205):
/// the field, the answer's `section` (`origin`, unit `normal`,
/// `cut_triangles`) and the plane.
pub(super) fn section_of<'a>(
    field: &mitcad_fea::surface::SurfaceField,
    mesh: &mitcad_fea::Mesh,
    places: &[[f64; 3]],
    nodal: impl Into<Values<'a>>,
    input: &SectionInput,
) -> Result<Sectioned, ApiError> {
    use mitcad_fea::cut::{CutPlane, section_field};
    let length = input.normal.iter().map(|v| v * v).sum::<f64>().sqrt();
    if !(length.is_finite() && length > 1e-12) {
        return Err(ApiError(
            "the section needs a direction across it (its normal)".to_owned(),
        ));
    }
    let normal = input.normal.map(|v| v / length);
    let origin = match (input.origin, input.share) {
        (Some(_), Some(_)) => {
            return Err(ApiError(
                "the section takes either its origin or its share, not both".to_owned(),
            ));
        }
        (Some(origin), None) => origin,
        (None, share) => {
            let share = share.unwrap_or(0.5);
            if !(0.0..=1.0).contains(&share) {
                return Err(ApiError(
                    "the section's share must be from 0 to 1".to_owned(),
                ));
            }
            let along = |p: &[f64; 3]| p[0] * normal[0] + p[1] * normal[1] + p[2] * normal[2];
            let (low, high) = field
                .points
                .iter()
                .chain(places)
                .map(along)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), d| {
                    (l.min(d), h.max(d))
                });
            let at = if low.is_finite() && high.is_finite() {
                low + share * (high - low)
            } else {
                0.0
            };
            normal.map(|v| v * at)
        }
    };
    let plane = CutPlane::new(origin, normal)
        .ok_or_else(|| ApiError("the section's origin must be finite".to_owned()))?;
    let section = section_field(field, mesh, places, nodal, &plane);
    Ok((
        section.field,
        json!({
            "origin": plane.origin(),
            "normal": plane.normal(),
            "cut_triangles": section.cut_triangles,
        }),
        Some(plane),
    ))
}

/// Probes labelled in the results view (mitcad#3881): each one's `name`,
/// `at`, the `body` it lies in, its `value` of the shown quantity (null
/// outside the bodies or for a quantity with no value inside them) and
/// `drawn`, where the view shows it (moved by `drawn`'s displacement).
pub(super) fn probe_labels(
    results: &StoredResults,
    probes: &[StudyProbe],
    value: impl Fn(mitcad_fea::probe::Location) -> Option<f64>,
    drawn: impl Fn([f64; 3], mitcad_fea::probe::Location) -> [f64; 3],
) -> Value {
    let labels: Vec<Value> = probes
        .iter()
        .map(|probe| match locate(&results.mesh, probe.at) {
            Some(location) => json!({
                "name": probe.name,
                "at": probe.at,
                "body": results.bodies.get(results.mesh.elements[location.element].body),
                "value": value(location),
                "drawn": drawn(probe.at, location),
            }),
            None => json!({
                "name": probe.name,
                "at": probe.at,
                "body": Value::Null,
                "value": Value::Null,
                "drawn": probe.at,
            }),
        })
        .collect();
    json!(labels)
}

/// What the probes would read at the places of a path (mitcad#8145): `values`,
/// null outside the bodies, and `drawn`, where the view shows each place, flat
/// x, y, z; one outside them stays where it is.
fn along_json(
    mesh: &mitcad_fea::Mesh,
    places: &[AlongPlace],
    value: impl Fn(Location) -> Option<f64>,
    drawn: impl Fn([f64; 3], Location) -> [f64; 3],
) -> Value {
    let found = locate_each(mesh, places);
    let values: Vec<Option<f64>> = found
        .iter()
        .map(|at| at.and_then(&value).filter(|v| v.is_finite()))
        .collect();
    let points: Vec<f64> = places
        .iter()
        .zip(&found)
        .flat_map(|((point, _), at)| at.map_or(*point, |at| drawn(*point, at)))
        .collect();
    json!({"values": values, "drawn": points})
}

/// The probes `simulation_field` labels: the query's, else the study's.
pub(super) fn field_probes<K: Kernel>(doc: &Document<K>, query: &FieldQuery) -> Vec<StudyProbe> {
    query.probes.clone().unwrap_or_else(|| {
        doc.simulation_study(&query.study)
            .map(|study| study.probes.clone())
            .unwrap_or_default()
    })
}

/// The `simulation_field` query, with another load case or study beside
/// it when asked (mitcad#5178): both fields in one, the other's points
/// moved along X past the first's with a gap of a fifth of its width, the
/// same deformation scale and one range of values (`min` and `max` over
/// both), and `beside` (`study`, `load_case`, `current`, `offset`,
/// `from_triangle`: the other's first triangle). A section is not drawn with it.
pub(super) fn field_json<K: Kernel>(
    doc: &Document<K>,
    query: &FieldQuery,
) -> Result<Value, ApiError> {
    let Some(beside) = &query.beside else {
        return field_one(doc, query);
    };
    if beside.study.is_none() && beside.load_case.is_none() {
        return Err(ApiError(
            "beside needs a study or a load case to show".to_owned(),
        ));
    }
    if query.section.is_some() {
        return Err(ApiError(
            "a section is not shown with results beside".to_owned(),
        ));
    }
    if query.motion {
        return Err(ApiError(
            "the motion is not given with results beside: ask for the phases one by one".to_owned(),
        ));
    }
    let mut first = field_one(doc, query)?;
    if first["solved"] != json!(true) {
        return Ok(first);
    }
    let mut other = query.clone();
    other.beside = None;
    other.probes = Some(Vec::new());
    if let Some(study) = &beside.study {
        other.study = study.clone();
        // A study without times is shown as it is (mitcad#6152).
        if transient::check_time(doc, study, Some(0.0)).is_err() {
            other.time = None;
        }
        // Nor one that does not vibrate at a frequency (mitcad#6433).
        if !vibration_study::is_vibration(doc, study) {
            other.frequency = None;
            other.phase = None;
        }
    }
    other.load_case = beside.load_case.clone();
    other.scale = first["scale"].as_f64();
    let second = field_one(doc, &other)?;
    if second["solved"] != json!(true) {
        return Err(ApiError(format!(
            "{} has no results to show beside {}",
            other.study, query.study
        )));
    }
    // A null is a place without a value, which keeps its place in the list.
    let floats = |v: &Value| -> Vec<f64> {
        v.as_array()
            .map(|a| a.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect())
            .unwrap_or_default()
    };
    let first_points = floats(&first["points"]);
    let second_points = floats(&second["points"]);
    let x_range = |points: &[f64]| {
        points
            .iter()
            .step_by(3)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
                (lo.min(*x), hi.max(*x))
            })
    };
    let (low, high) = x_range(&first_points);
    let (other_low, _) = x_range(&second_points);
    let gap = (0.2 * (high - low)).max(1.0);
    let dx = if high.is_finite() && other_low.is_finite() {
        high + gap - other_low
    } else {
        0.0
    };
    let shifted = |points: Vec<f64>| -> Vec<f64> {
        points
            .iter()
            .enumerate()
            .map(|(i, v)| if i % 3 == 0 { v + dx } else { *v })
            .collect()
    };
    let vertices = first_points.len() / 3;
    let triangles_before = first["triangles"].as_array().map_or(0, Vec::len) / 3;
    let mut points = first_points;
    points.extend(shifted(second_points));
    let mut values = floats(&first["values"]);
    values.extend(floats(&second["values"]));
    let mut triangles: Vec<u64> = first["triangles"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_u64).collect())
        .unwrap_or_default();
    if let Some(more) = second["triangles"].as_array() {
        triangles.extend(
            more.iter()
                .filter_map(Value::as_u64)
                .map(|v| v + vertices as u64),
        );
    }
    let min = values.iter().copied().fold(f64::INFINITY, f64::min);
    let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let places: Vec<[f64; 3]> = points.chunks(3).map(|c| [c[0], c[1], c[2]]).collect();
    let (min_at, max_at) = extremes(&places, &values);
    // The iso-surfaces and outlines of both.
    let mut iso = first["iso"].as_array().cloned().unwrap_or_default();
    for (k, surface) in second["iso"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .enumerate()
    {
        let moved = shifted(floats(&surface["points"]));
        if let Some(own) = iso.get_mut(k) {
            let mut joined = floats(&own["points"]);
            joined.extend(moved);
            own["points"] = json!(joined);
        }
    }
    let mut outline = floats(&first["outline"]);
    outline.extend(shifted(floats(&second["outline"])));
    overlays::join(&mut first, &second, vertices, dx);
    first["points"] = json!(points);
    first["values"] = json!(values);
    first["triangles"] = json!(triangles);
    if min.is_finite() && max.is_finite() {
        first["min"] = json!(min);
        first["max"] = json!(max);
    }
    first["min_at"] = min_at;
    first["max_at"] = max_at;
    first["hidden"] = joined_hidden(&first["hidden"], &second["hidden"], dx, [min, max]);
    first["iso"] = json!(iso);
    if query.outline {
        first["outline"] = json!(outline);
    }
    first["beside"] = json!({
        "study": other.study,
        "load_case": second["load_case"],
        "current": second["current"],
        "offset": [dx, 0.0, 0.0],
        "from_triangle": triangles_before,
        "results": second["results"],
    });
    if query.elements {
        let both = [&first, &second].map(|field| field["elements"].as_array().cloned());
        first["elements"] = match both {
            [Some(mut elements), Some(more)] => {
                elements.extend(more);
                json!(elements)
            }
            _ => Value::Null,
        };
    }
    Ok(first)
}

/// Whether a study of the design is an airflow study (mitcad#6076).
fn is_airflow<K: Kernel>(doc: &Document<K>, study: &str) -> bool {
    doc.simulation_study(study)
        .is_ok_and(|study| study.kind == StudyKind::Airflow)
}

/// One study's `simulation_field` (see [`field_json`]); with `along` what the
/// probes would read at those places in place of the picture.
pub(super) fn field_one<K: Kernel>(
    doc: &Document<K>,
    query: &FieldQuery,
) -> Result<Value, ApiError> {
    use mitcad_fea::surface::Quantity;
    let unaveraged = query.averaging == FieldAveraging::Unaveraged;
    if unaveraged && !keeps_elements(doc.simulation_study(&query.study)?.kind) {
        return Err(not_by_element(&query.study));
    }
    // A propeller study colors its bodies along the blades (mitcad#6074).
    if propeller::is_propeller(doc, &query.study)? {
        if query.load_case.is_some() || query.section.is_some() || !query.iso.is_empty() {
            return Err(ApiError(format!(
                "{} has no load cases, sections or iso-surfaces: a propeller study does not solve its bodies' inside",
                query.study
            )));
        }
        return propeller::field_json(doc, &query.study, query.quantity.as_deref());
    }
    // So does a wind turbine study (mitcad#8139).
    if wind_turbine_study::is_wind_turbine(doc, &query.study)? {
        if query.load_case.is_some() || query.section.is_some() || !query.iso.is_empty() {
            return Err(ApiError(format!(
                "{} has no load cases, sections or iso-surfaces: a wind turbine study does not solve its bodies' inside",
                query.study
            )));
        }
        return wind_turbine_study::field_json(doc, &query.study, query.quantity.as_deref());
    }
    if is_airflow(doc, &query.study) {
        return simulation_airflow::field_json(doc, query);
    }
    if is_cooling(doc, &query.study) {
        return simulation_cooling::field_json(doc, query);
    }
    if pump_study::is_pump(doc, &query.study)? {
        return Err(pump_study::no_field(&query.study));
    }
    if fan_study::is_fan(doc, &query.study)? {
        return Err(fan_study::no_field(&query.study));
    }
    if loudspeaker_study::is_loudspeaker(doc, &query.study) {
        return Err(loudspeaker_study::no_field(&query.study));
    }
    if query.moment.is_some() {
        return Err(ApiError(
            "only an external flow study has a moment to show".to_owned(),
        ));
    }
    // An aerodynamics study colors its wing and tail (mitcad#6073).
    if aerodynamics::is_aerodynamics(doc, &query.study)? {
        if query.section.is_some() || !query.iso.is_empty() {
            return Err(ApiError(format!(
                "{} has no sections or iso-surfaces: an aircraft study does not solve its bodies' inside",
                query.study
            )));
        }
        return aerodynamics::field_json(
            doc,
            &query.study,
            query.quantity.as_deref(),
            query.load_case.as_deref(),
        );
    }
    // A fatigue study colors its static study's bodies (mitcad#6150).
    if fatigue_study::is_fatigue(doc, &query.study)? {
        return fatigue_study::field_json(doc, query);
    }
    // A vibration study's amplitudes on its swinging shape (mitcad#6433).
    if vibration_study::is_vibration(doc, &query.study) {
        if query.time.is_some() {
            return Err(ApiError(
                "a vibration study has a frequency and a phase to show, not a time".to_owned(),
            ));
        }
        return vibration_study::field_json(doc, query);
    }
    if query.frequency.is_some() || query.phase.is_some() || query.motion {
        return Err(ApiError(
            "only a vibration study has a frequency, a phase or a motion to show".to_owned(),
        ));
    }
    let key = doc.simulation_key(&query.study)?;
    let (results, so_far) = shown_results(doc, &query.study, query.so_far);
    let Some(results) = results else {
        return Ok(json!({"study": query.study, "solved": false}));
    };
    // A thermal study shows its temperatures unless asked for another
    // quantity (mitcad#3277).
    let heat_only = results.solution.cases.is_empty() && results.thermal.is_some();
    let name = query.quantity.as_deref().unwrap_or(if heat_only {
        "temperature"
    } else {
        "displacement"
    });
    let probes = field_probes(doc, query);
    if unaveraged
        && (name == TIME_TO_REACH
            || mitcad_fea::thermal::ThermalQuantity::named(name).is_some()
            || mitcad_fea::MemberQuantity::named(name).is_some())
    {
        return Err(not_by_element(&query.study));
    }
    if name == TIME_TO_REACH {
        return thermal_field_json(
            doc,
            &results,
            query,
            name,
            None,
            results.key == key,
            &probes,
        );
    }
    if let Some(quantity) = mitcad_fea::thermal::ThermalQuantity::named(name) {
        return thermal_field_json(
            doc,
            &results,
            query,
            name,
            Some(quantity),
            results.key == key,
            &probes,
        );
    }
    // Only temperatures and heat fluxes go over time (mitcad#6152), and a
    // drop study (mitcad#6432).
    if query.time.is_some() && results.impact.is_none() {
        return Err(ApiError(
            "only a drop test and a thermal study's temperatures and heat flux have times to show"
                .to_owned(),
        ));
    }
    // A member's internal force along it (mitcad#4809): the members' bodies
    // and their diagrams.
    if let Some(quantity) = mitcad_fea::MemberQuantity::named(name) {
        return member_field_json(doc, &results, query, name, quantity, results.key == key);
    }
    // A nonlinear study's equivalent plastic strain (mitcad#3279).
    let plastic = name == "plastic_strain";
    // The safety factor (mitcad#5178): each node's body's yield strength
    // over its averaged von Mises stress, at most SAFETY_FACTOR_CAP.
    let safety = name == "safety_factor";
    // A printed part's safety factors (mitcad#5986): the material's, the
    // layer adhesion's and the lower of the two.
    let printed_safety = mitcad_fea::printed::PrintedSafety::named(name);
    if printed_safety.is_some() && results.printed.is_none() {
        return Err(ApiError(format!(
            "{} has no printed part: only a print strength study has {name}",
            query.study
        )));
    }
    // A printed part's infill density by place (mitcad#6068).
    let infill = super::simulation_printed::InfillQuantity::named(name);
    let infill_nodes = match infill {
        Some(which) => Some(
            results
                .printed
                .as_ref()
                .and_then(|printed| which.node_values(&results.mesh, printed))
                .ok_or_else(|| {
                    ApiError(format!(
                        "{} has no {name}: its infill is the same everywhere",
                        query.study
                    ))
                })?,
        ),
        None => None,
    };
    let contact_quantity = mitcad_fea::ContactQuantity::named(name);
    let quantity = if plastic {
        None
    } else if contact_quantity.is_some() {
        // Contact results (mitcad#3278) on the displacement's deformed shape.
        Some(Quantity::Displacement)
    } else if safety || printed_safety.is_some() || infill.is_some() {
        Some(Quantity::VonMises)
    } else if name == drop_study::PERMANENT {
        // The shape a drop leaves the bodies with (mitcad#6432).
        Some(Quantity::Displacement)
    } else {
        Some(Quantity::named(name).ok_or_else(|| {
            ApiError(format!(
                "unknown quantity “{name}” (displacement, displacement_x, displacement_y, displacement_z, von_mises, max_principal, mid_principal, min_principal, tresca, stress_xx, stress_yy, stress_zz, stress_xy, stress_yz, stress_zx, strain_xx, strain_yy, strain_zz, strain_xy, strain_yz, strain_zx, equivalent_strain, stretch, safety_factor, material_safety, layer_safety, print_safety, infill_density, infill_zones, plastic_strain, permanent_displacement, temperature, heat_flux, heat_flux_x, heat_flux_y, heat_flux_z, time_to_reach, contact_pressure, contact_gap, contact_sliding, contact_status, axial_force, shear_force_1, shear_force_2, torque, bending_moment_1 or bending_moment_2)"
            ))
        })?)
    };
    // The stretch is read from the strain of large displacements
    // (mitcad#6434).
    if quantity == Some(Quantity::Stretch)
        && !results
            .nonlinear
            .as_ref()
            .is_some_and(|n| n.summary.large_displacements)
    {
        return Err(ApiError(format!(
            "{} has no stretch: only a nonlinear study with large displacements has one",
            query.study
        )));
    }
    // A mode shape's stresses are relative: no safety factor (as the
    // results' summary has none).
    if safety && results.eigen.is_some() {
        return Err(ApiError(format!(
            "{} has mode shapes, whose stresses are relative: no safety factor",
            query.study
        )));
    }
    if safety && results.printed.is_some() {
        return Err(ApiError(format!(
            "{} is of a printed part, whose infill is weaker than its solid plastic: ask for print_safety, material_safety or layer_safety",
            query.study
        )));
    }
    let yields = if safety {
        let placed = Strengths::of(doc, &query.study)?.placed(&results);
        let yields: Vec<Option<f64>> = placed.solids.iter().map(|s| s.yields).collect();
        if yields.iter().all(Option::is_none) {
            return Err(ApiError(format!(
                "{}: no body's material gives a yield strength for the safety factor",
                query.study
            )));
        }
        yields
    } else {
        Vec::new()
    };
    // None where the material gives no yield strength: not known, which must
    // not look like the safest place.
    let factor = |yield_strength: Option<f64>, stress: f64| -> Option<f64> {
        let strength = yield_strength?;
        Some(if stress > strength / SAFETY_FACTOR_CAP {
            strength / stress
        } else {
            SAFETY_FACTOR_CAP
        })
    };
    if (safety || quantity.is_some_and(Quantity::is_strain)) && results.structural.is_some() {
        return Err(ApiError(format!(
            "{}: strains and the safety factor are shown on solid bodies only; its beams and shells keep stresses",
            query.study
        )));
    }
    // A nonlinear study shows its last step unless asked for another.
    let mut cases = selected_cases(&results, query.load_case.as_deref())?;
    let case = if query.load_case.is_none() && results.nonlinear.is_some() {
        cases.last()
    } else {
        cases.next()
    }
    .ok_or_else(|| ApiError(format!("{} has no results", query.study)))?;
    // A drop study at a moment, or as it is left (mitcad#6432).
    let (moment, time) = if name == drop_study::PERMANENT {
        (
            Some(drop_study::permanent_case(&results, &query.study)?),
            None,
        )
    } else if let Some(time) = query.time {
        drop_study::moment(&results, &query.study, time)?.unzip()
    } else {
        (None, None)
    };
    let case = moment.as_ref().unwrap_or(case);
    let mesh = &results.mesh;
    // What the elements have of their own (mitcad#8205); a displacement is
    // the node's alone, and a factor is worked out at the node.
    let by_element = !mesh.elements.is_empty()
        && results.impact.is_none()
        && if plastic {
            results.nonlinear.is_some()
        } else {
            !safety
                && contact_quantity.is_none()
                && printed_safety.is_none()
                && infill.is_none()
                && quantity.is_some_and(|quantity| !quantity.is_length())
        };
    let length = contact_quantity.is_none() && quantity.is_some_and(Quantity::is_length);
    if unaveraged && !by_element && !length {
        return Err(not_by_element(&query.study));
    }
    let (averaging, answered_averaging) = match (by_element, unaveraged) {
        (true, true) => (Averaging::Unaveraged, Some("unaveraged")),
        (true, false) => (Averaging::Averaged, Some("averaged")),
        (false, _) => (Averaging::Averaged, None),
    };
    let (_, mut largest) = case.max_displacement();
    // Beams and shells (mitcad#3280): their bodies' surfaces beside the
    // solids'.
    let case_index = results
        .solution
        .cases
        .iter()
        .position(|c| c.load_case == case.load_case)
        .unwrap_or(0);
    let structural = results.structural.as_ref();
    if let Some((_, moved)) = structural.and_then(|s| s.max_displacement(case_index)) {
        largest = largest.max(moved);
    }
    let structural_points: &[[f64; 3]] = structural.map_or(&[], |s| s.points.as_slice());
    let large = results.impact.is_some()
        || results
            .nonlinear
            .as_ref()
            .is_some_and(|n| n.summary.large_displacements);
    let scale = match query.scale {
        Some(scale) if scale.is_finite() && scale >= 0.0 => scale,
        Some(_) => return Err(ApiError("the scale must not be negative".to_owned())),
        // Large displacements are shown as they are, and so is a fall.
        None if large => 1.0,
        None => {
            let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
            for node in mesh.nodes.iter().chain(structural_points) {
                for k in 0..3 {
                    low[k] = low[k].min(node[k]);
                    high[k] = high[k].max(node[k]);
                }
            }
            let size = (0..3)
                .map(|k| (high[k] - low[k]).powi(2))
                .sum::<f64>()
                .sqrt();
            if largest > 0.0 && size.is_finite() {
                0.05 * size / largest
            } else {
                0.0
            }
        }
    };
    // The shown quantity's values, and their unit: one per node, or each
    // element's own (mitcad#8205).
    let colored = || -> Result<(NodeValues, &'static str), ApiError> {
        Ok(match (contact_quantity, quantity) {
            (Some(contact_quantity), _) => {
                let contact = results
                    .contact
                    .as_ref()
                    .and_then(|c| c.cases.iter().find(|c| c.load_case == case.load_case))
                    .ok_or_else(|| {
                        ApiError(format!(
                            "{} has no contact results: it has no contact that opens and slides, nor a bolt",
                            query.study
                        ))
                    })?;
                let unit = match contact_quantity {
                    mitcad_fea::ContactQuantity::Pressure => "MPa",
                    mitcad_fea::ContactQuantity::Status => "",
                    _ => "mm",
                };
                let values = contact.node_values(mesh.nodes.len(), contact_quantity);
                (NodeValues::Nodes(values), unit)
            }
            (None, Some(quantity)) if structural.is_some() => {
                (values_of(mesh, case, quantity, averaging), quantity.unit())
            }
            (None, Some(_)) if printed_safety.is_some() => {
                let (Some(which), Some(printed)) = (printed_safety, results.printed.as_ref())
                else {
                    return Err(ApiError(format!("{} has no printed part", query.study)));
                };
                (
                    NodeValues::Nodes(printed.node_safety(mesh, case, which)),
                    "",
                )
            }
            (None, Some(_)) if infill_nodes.is_some() => (
                NodeValues::Nodes(infill_nodes.clone().unwrap_or_default()),
                "%",
            ),
            (None, Some(_)) if safety => {
                let mut nodal = mitcad_fea::surface::node_values(mesh, case, Quantity::VonMises);
                let node_bodies = mesh.node_bodies();
                for (node, value) in nodal.iter_mut().enumerate() {
                    let strength = node_bodies
                        .get(node)
                        .and_then(|body| yields.get(*body))
                        .copied()
                        .flatten();
                    // Null in the answer.
                    *value = factor(strength, *value).unwrap_or(f64::NAN);
                }
                (NodeValues::Nodes(nodal), "")
            }
            (None, Some(quantity)) => (values_of(mesh, case, quantity, averaging), quantity.unit()),
            (None, None) => {
                let not_plastic = || {
                    ApiError(format!(
                        "{} has no plastic strain: it is not a nonlinear study or a drop test with a plastic body",
                        query.study
                    ))
                };
                let values = if let Some(impact) = &results.impact {
                    NodeValues::Nodes(impact.plastic_at(time).ok_or_else(not_plastic)?)
                } else {
                    let nonlinear = results.nonlinear.as_ref().ok_or_else(not_plastic)?;
                    if averaging == Averaging::Unaveraged {
                        let own = nonlinear.plastic_strain.get(case_index);
                        NodeValues::Elements(own.ok_or_else(not_plastic)?.clone())
                    } else {
                        NodeValues::Nodes(
                            nonlinear
                                .nodal_plastic_strain(mesh, case_index)
                                .ok_or_else(not_plastic)?,
                        )
                    }
                };
                (values, "")
            }
        })
    };
    // One element's nodes, for the reading under the pointer (mitcad#8205).
    if let Some(element) = query.element {
        let nodes = ElementNodes::of(&results, case, case_index, element, averaging)?;
        let whole_field = contact_quantity.is_some()
            || printed_safety.is_some()
            || infill.is_some()
            || quantity.is_none();
        let (shown, unit): (Vec<Option<f64>>, &str) = match (nodes.solid, quantity) {
            // What a node has only as a part of the whole mesh's.
            (Some(solid), _) if whole_field => {
                let (values, unit) = colored()?;
                let values = Values::from(&values);
                let at_nodes = (0..10).map(|k| Some(values.at(mesh, solid, k)));
                (at_nodes.collect(), unit)
            }
            (_, Some(quantity)) if !whole_field => {
                let read = nodes.read(quantity);
                let body = nodes.solid.map(|solid| mesh.elements[solid].body);
                let strength = body.and_then(|b| yields.get(b)).copied().flatten();
                let shown = |value: f64| {
                    if safety {
                        factor(strength, value)
                    } else {
                        Some(value)
                    }
                };
                let unit = if safety { "" } else { quantity.unit() };
                (read.into_iter().map(shown).collect(), unit)
            }
            _ => (vec![None; nodes.values.len()], ""),
        };
        let shown: Vec<Option<f64>> = shown
            .into_iter()
            .map(|value| value.filter(|v| v.is_finite()))
            .collect();
        let mut answer = json!({
            "study": query.study,
            "solved": true,
            "current": results.key == key,
            "load_case": case.load_case,
            "quantity": name,
            "unit": unit,
            "averaging": answered_averaging,
            "element": element,
        });
        nodes.write(&mut answer, &shown, scale);
        return Ok(answer);
    }
    let (values, unit) = colored()?;
    let mut field = mitcad_fea::surface::node_field(mesh, &values, Some(&case.displacement), scale);
    if let (Some(structural), None, Some(quantity)) = (structural, contact_quantity, quantity) {
        mitcad_fea::structural_results::join_fields(
            &mut field,
            structural.field(case_index, quantity, scale),
        );
    }
    // Each node's value too, for a section's cut face (mitcad#3881); none
    // for contact results, which have no values inside the bodies.
    let nodal = contact_quantity.is_none().then_some(values);
    // What of it is one per node, and what a probe reads at a place.
    let by_node = match &nodal {
        Some(NodeValues::Nodes(values)) => Some(values.as_slice()),
        _ => None,
    };
    let averages = (query.along.is_some() && averaging == Averaging::Averaged)
        .then(|| NodeAverages::of(mesh, case));
    let value_at = |location: Location| -> Option<f64> {
        if contact_quantity.is_some() {
            return None;
        }
        // A printed part's factors and infill are the nodes' own, not
        // the stress `quantity` stands for.
        if printed_safety.is_some() || infill.is_some() {
            return node_value_at(mesh, by_node?, location);
        }
        let Some(quantity) = quantity else {
            // A drop study's is the nodes' own (mitcad#6432).
            if results.impact.is_some() {
                return node_value_at(mesh, by_node?, location);
            }
            if let Some(NodeValues::Elements(own)) = &nodal {
                let weights = mitcad_fea::element::shape(location.natural);
                let own = own.get(location.element)?.iter().zip(weights);
                return Some(
                    own.map(|(value, weight)| value * weight)
                        .sum::<f64>()
                        .max(0.0),
                );
            }
            if averages.is_some() {
                let nodal = by_node?;
                let [strain] = between_nodes(mesh, location, |node| [nodal[node]]);
                return Some(strain.max(0.0));
            }
            return results
                .nonlinear
                .as_ref()
                .and_then(|n| n.plastic_strain_at(mesh, case_index, location));
        };
        let values = match &averages {
            Some(averages) => averages.values_at(location),
            None => read_at(mesh, case, location, averaging),
        };
        let value = quantity.value(values.displacement, &values.stress, &values.strain);
        if safety {
            let body = mesh.elements.get(location.element).map(|e| e.body);
            let strength = body.and_then(|b| yields.get(b)).copied().flatten();
            return factor(strength, value);
        }
        Some(value)
    };
    let drawn_at = |at: [f64; 3], location: Location| {
        let u = displacement_at(mesh, &case.displacement, location);
        [0, 1, 2].map(|k| at[k] + scale * u[k])
    };
    if let Some(places) = &query.along {
        return Ok(json!({
            "solved": true,
            "current": results.key == key,
            "load_case": case.load_case,
            "quantity": name,
            "unit": unit,
            "averaging": answered_averaging,
            "along": along_json(mesh, places, value_at, drawn_at),
        }));
    }
    // Without what broke by then (mitcad#6432), and the same surface at rest,
    // valued with its nodes, for what is drawn over it (mitcad#6728).
    let mut left_at_rest = None;
    let field = match (&results.impact, by_node) {
        (Some(impact), Some(nodal)) if !impact.broken.is_empty() => {
            let highest = case.load_case == mitcad_fea::impact::results::HIGHEST;
            let by = time.unwrap_or(if highest {
                impact.highest.time
            } else {
                impact.end
            });
            if query.overlays().any() {
                let numbers: Vec<f64> = (0..mesh.nodes.len()).map(|n| n as f64).collect();
                left_at_rest = impact
                    .broken_surface(mesh, &numbers, &[], 0.0, by)
                    .map_err(|e| ApiError(e.to_string()))?;
            }
            impact
                .broken_surface(mesh, nodal, &case.displacement, scale, by)
                .map_err(|e| ApiError(e.to_string()))?
                .unwrap_or(field)
        }
        _ => field,
    };
    // Iso-surfaces of the shown quantity inside the bodies, as drawn, and
    // the undeformed outline (mitcad#5178).
    let iso = iso_surfaces_json(
        query,
        mesh,
        nodal.as_ref().map(Values::from),
        &mitcad_fea::surface::drawn_places(mesh, Some(&case.displacement), scale),
    )?;
    let outline = if query.outline {
        let zero = vec![0.0; mesh.nodes.len()];
        let undeformed = mitcad_fea::surface::node_field(mesh, &zero, None, 0.0);
        outline_json(&undeformed)
    } else {
        Value::Null
    };
    // The whole surface, for what is drawn over it (mitcad#6728).
    let whole = query.overlays().any().then(|| field.clone());
    // A section (mitcad#3881) of the shape as drawn.
    let (mut field, section, plane) = match &query.section {
        None => (field, Value::Null, None),
        Some(input) => {
            let nodal = nodal.as_ref().ok_or_else(|| {
                ApiError(
                    "a section shows displacements, stresses, plastic strain and temperatures, not contact results"
                        .to_owned(),
                )
            })?;
            let places = mitcad_fea::surface::drawn_places(mesh, Some(&case.displacement), scale);
            section_of(&field, mesh, &places, nodal, input)?
        }
    };
    // What the outside and the cut do not show.
    let hidden = nodal.as_ref().map(|nodal| {
        let places = mitcad_fea::surface::drawn_places(mesh, Some(&case.displacement), scale);
        let range = [field.min, field.max];
        hidden_extremes(mesh, &results.bodies, name, nodal, &places, range)
    });
    // The probes labelled with the shown quantity at their places as drawn
    // (mitcad#3881).
    let probes = probe_labels(&results, &probes, value_at, drawn_at);
    let (min_at, max_at) = extremes(&field.points, &field.values);
    // What is drawn over the results (mitcad#6728), after the extremes: its
    // vertices lie between the others.
    let over = match &whole {
        None => overlays::Overlays::default(),
        Some(drawn) => {
            let edges = left_at_rest
                .as_ref()
                .map(|left| mitcad_fea::surface_lines::element_edges_left(left, mesh));
            let mut rest = left_at_rest.unwrap_or_else(|| {
                // With the drawn surface's vertices.
                let zero = match &nodal {
                    Some(NodeValues::Elements(own)) => {
                        NodeValues::Elements(vec![[0.0; 10]; own.len()])
                    }
                    _ => NodeValues::Nodes(vec![0.0; mesh.nodes.len()]),
                };
                mitcad_fea::surface::node_field(mesh, &zero, None, 0.0)
            });
            let solid_triangles = rest.triangles.len();
            // As the field above joins them.
            if let (Some(structural), None, Some(_)) = (structural, contact_quantity, quantity) {
                mitcad_fea::structural_results::join_fields(
                    &mut rest,
                    structural.field(case_index, Quantity::Displacement, 0.0),
                );
            }
            let surface = overlays::Surface {
                rest: &rest,
                drawn,
                solid_triangles,
                edges: edges.as_deref(),
                plane,
                load_case: Some(&case.load_case),
            };
            overlays::put(doc, query.overlays(), surface, &mut field)?
        }
    };
    let points: Vec<f64> = field.points.iter().flatten().copied().collect();
    let triangles: Vec<u32> = field.triangles.iter().flatten().copied().collect();
    // The zones of an infill's quantity, for the legend (mitcad#6068).
    let zones = infill.map_or(Value::Null, |_| {
        super::simulation_printed::field_zones(
            doc,
            &query.study,
            results.printed.as_ref(),
            results.key == key,
        )
    });
    let mut answer = json!({
        "study": query.study,
        "solved": true,
        "current": results.key == key,
        "load_case": case.load_case,
        "time": time,
        "end": results.impact.as_ref().map(|impact| impact.end),
        "quantity": name,
        "unit": unit,
        "averaging": answered_averaging,
        "scale": scale,
        "min": field.min,
        "max": field.max,
        "min_at": min_at,
        "max_at": max_at,
        "hidden": hidden,
        "points": points,
        "values": field.values,
        "triangles": triangles,
        "section": section,
        "probes": probes,
        "iso": iso,
        "outline": outline,
        "zones": zones,
        // A capped quantity's largest value stands for every one over it.
        "or_more": if safety {
            Some(SAFETY_FACTOR_CAP)
        } else {
            printed_safety.map(|_| mitcad_fea::printed::SAFETY_CAP)
        },
    });
    // For the reading under the pointer (mitcad#8205); what a drop broke has
    // left a surface of no whole elements.
    if query.elements && field.owners.len() == field.triangles.len() {
        answer["elements"] = json!(field.owners);
        answer["results"] = json!(results.key);
    }
    // The share of the load the step shown carries, beside how far the solve
    // is (mitcad#6969).
    if so_far.is_object() {
        answer["so_far"] = so_far;
        answer["so_far"]["shown"] = json!(
            results
                .nonlinear
                .as_ref()
                .and_then(|nonlinear| nonlinear.summary.factors.get(case_index))
        );
    }
    over.write(&mut answer);
    Ok(answer)
}

/// The iso-surfaces `query` asks for (mitcad#5178) of `nodal` (one value
/// per node, or each element's own at its nodes, mitcad#8205) with the nodes at
/// `places`: each `{value, points}`, the
/// points flat x, y, z, three a triangle. An empty list when none is
/// asked for; refused for more than [`MAX_ISO`] values, a value that is not
/// a number, and results with no values inside the bodies (contacts).
pub(super) fn iso_surfaces_json(
    query: &FieldQuery,
    mesh: &mitcad_fea::Mesh,
    nodal: Option<Values<'_>>,
    places: &[[f64; 3]],
) -> Result<Value, ApiError> {
    if query.iso.is_empty() {
        return Ok(json!([]));
    }
    if query.iso.len() > MAX_ISO {
        return Err(ApiError(format!(
            "at most {MAX_ISO} iso-surfaces are drawn at once"
        )));
    }
    if query.iso.iter().any(|v| !v.is_finite()) {
        return Err(ApiError(
            "an iso-surface's value must be a number".to_owned(),
        ));
    }
    let nodal = nodal.ok_or_else(|| {
        ApiError("contact results have no values inside the bodies for an iso-surface".to_owned())
    })?;
    Ok(Value::Array(
        query
            .iso
            .iter()
            .map(|level| {
                let triangles = mitcad_fea::iso::iso_surface(mesh, nodal, places, *level);
                let points: Vec<f64> = triangles.iter().flatten().flatten().copied().collect();
                json!({"value": level, "points": points})
            })
            .collect(),
    ))
}

/// The outline of an undeformed field's surface (mitcad#5178): its
/// segments' end points flat, x, y, z, two points a segment; edges where
/// the surface turns by more than 30°.
pub(super) fn outline_json(field: &mitcad_fea::surface::SurfaceField) -> Value {
    let points: Vec<f64> = mitcad_fea::surface::outline(field, 30.0)
        .iter()
        .flatten()
        .flatten()
        .copied()
        .collect();
    json!(points)
}

/// `simulation_field` of a member's internal force (mitcad#4809): the
/// member bodies undeformed, each point valued as its member is there, and
/// each member's diagram as a band standing on its line (`diagrams`: each
/// member's `name`, its stations' points on the line `base`, the
/// outline's points `outline`, flat x, y, z, and the stations' `values`),
/// in N or N·mm. `size` is how far the largest value stands off its
/// member (mm; a tenth of the members' box when left out). No section.
fn member_field_json<K: Kernel>(
    doc: &Document<K>,
    results: &StoredResults,
    query: &FieldQuery,
    name: &str,
    quantity: mitcad_fea::MemberQuantity,
    current: bool,
) -> Result<Value, ApiError> {
    let structural = results
        .structural
        .as_ref()
        .filter(|s| !s.members.is_empty())
        .ok_or_else(|| {
            ApiError(format!(
                "{} has no beams, so it has no member diagrams",
                query.study
            ))
        })?;
    if query.section.is_some() {
        return Err(ApiError(
            "a member's diagram has no section: show a displacement or a stress to cut the results"
                .to_owned(),
        ));
    }
    let case = selected_cases(results, query.load_case.as_deref())?
        .next()
        .ok_or_else(|| ApiError(format!("{} has no results", query.study)))?;
    let case_index = results
        .solution
        .cases
        .iter()
        .position(|c| c.load_case == case.load_case)
        .unwrap_or(0);
    let (mut field, diagrams) = structural.member_field(case_index, quantity, query.size);
    let (min_at, max_at) = extremes(&field.points, &field.values);
    // What is drawn over the results (mitcad#6728) lies on the members'
    // bodies, not on the diagrams, whose bands are the last triangles.
    let over = if query.overlays().any() {
        let mut bodies = field.clone();
        let bands: usize = diagrams.iter().map(|d| 2 * (d.values.len() - 1)).sum();
        bodies.triangles.truncate(bodies.triangles.len() - bands);
        let surface = overlays::Surface {
            rest: &bodies,
            drawn: &bodies,
            solid_triangles: 0,
            edges: None,
            plane: None,
            load_case: Some(&case.load_case),
        };
        overlays::put(doc, query.overlays(), surface, &mut field)?
    } else {
        overlays::Overlays::default()
    };
    let flat = |points: &[[f64; 3]]| -> Vec<f64> { points.iter().flatten().copied().collect() };
    let diagrams: Vec<Value> = diagrams
        .iter()
        .map(|d| {
            json!({
                "name": d.name,
                "base": flat(&d.base),
                "outline": flat(&d.outline),
                "values": d.values,
            })
        })
        .collect();
    let points: Vec<f64> = flat(&field.points);
    let triangles: Vec<u32> = field.triangles.iter().flatten().copied().collect();
    let mut answer = json!({
        "study": query.study,
        "solved": true,
        "current": current,
        "load_case": case.load_case,
        "quantity": name,
        "unit": quantity.unit(),
        "scale": 0.0,
        "min": field.min,
        "max": field.max,
        "min_at": min_at,
        "max_at": max_at,
        "points": points,
        "values": field.values,
        "triangles": triangles,
        "section": Value::Null,
        "probes": [],
        "diagrams": diagrams,
    });
    over.write(&mut answer);
    Ok(answer)
}

/// `simulation_field` of a temperature or heat flux (mitcad#3277): the
/// bodies undeformed, the heat flux in W/m²; of a study over time at the
/// query's `time`, or without a `quantity` the time (s) each place first
/// passes the query's temperature (mitcad#6152: `reach`, and `not_reached`,
/// how many nodes never do, valued with the last time solved).
fn thermal_field_json<K: Kernel>(
    doc: &Document<K>,
    results: &StoredResults,
    query: &FieldQuery,
    name: &str,
    quantity: Option<mitcad_fea::thermal::ThermalQuantity>,
    current: bool,
    probes: &[StudyProbe],
) -> Result<Value, ApiError> {
    use mitcad_fea::thermal::{ThermalQuantity, thermal_node_values, thermal_values_at};
    let temperature = quantity == Some(ThermalQuantity::Temperature);
    let fluxes = quantity.is_some() && !temperature;
    let (thermal, time) = transient::heat_at(results, &query.study, query.time, fluxes)?;
    let reached = match quantity {
        Some(_) => None,
        None => Some(transient::reached(results, &query.study, query.reach)?),
    };
    let mut nodal = match (quantity, &reached) {
        (Some(quantity), _) => thermal_node_values(&results.mesh, &thermal, quantity),
        (None, Some(reached)) => reached.times.clone(),
        (None, None) => Vec::new(),
    };
    if fluxes {
        for value in &mut nodal {
            *value *= SOLVER_FLUX_TO_W_M2;
        }
    }
    if let Some(places) = &query.along {
        // Between the nodes as `thermal_values_at` reads them for a probe.
        let mesh = &results.mesh;
        let flux = if fluxes {
            thermal.nodal_flux(mesh)
        } else {
            Vec::new()
        };
        let value = |location: Location| {
            if let Some(reached) = &reached {
                return transient::reached_at(results, location, reached.temperature);
            }
            Some(match quantity? {
                ThermalQuantity::Temperature => {
                    let [t] = between_nodes(mesh, location, |node| [thermal.temperature[node]]);
                    t
                }
                ThermalQuantity::HeatFlux => {
                    let [x, y, z] = between_nodes(mesh, location, |node| flux[node]);
                    (x * x + y * y + z * z).sqrt() * SOLVER_FLUX_TO_W_M2
                }
                ThermalQuantity::HeatFluxComponent(k) => {
                    between_nodes(mesh, location, |node| flux[node])[k.min(2)] * SOLVER_FLUX_TO_W_M2
                }
            })
        };
        return Ok(json!({
            "solved": true,
            "current": current,
            "load_case": Value::Null,
            "quantity": name,
            "unit": match quantity {
                None => "s",
                Some(ThermalQuantity::Temperature) => "°C",
                Some(_) => "W/m²",
            },
            "time": time,
            "end": transient::times_of(results).map(|times| times.end),
            "along": along_json(mesh, places, value, |at, _| at),
        }));
    }
    let field = mitcad_fea::surface::node_field(&results.mesh, &nodal, None, 0.0);
    // Iso-surfaces (isotherms) and the outline (mitcad#5178).
    let iso = iso_surfaces_json(
        query,
        &results.mesh,
        Some((&nodal).into()),
        &results.mesh.nodes,
    )?;
    let outline = if query.outline {
        outline_json(&field)
    } else {
        Value::Null
    };
    let whole = query.overlays().any().then(|| field.clone());
    // A section (mitcad#3881) of the bodies as they are.
    let (mut field, section, plane) = match &query.section {
        None => (field, Value::Null, None),
        Some(input) => section_of(&field, &results.mesh, &results.mesh.nodes, &nodal, input)?,
    };
    // The heat made inside a body that conducts badly is hottest inside.
    let range = [field.min, field.max];
    let (mesh, bodies) = (&results.mesh, &results.bodies);
    let hidden = hidden_extremes(mesh, bodies, name, &nodal, &mesh.nodes, range);
    // The probes labelled (mitcad#3881).
    let probes = probe_labels(
        results,
        probes,
        |location| {
            if let Some(reached) = &reached {
                return transient::reached_at(results, location, reached.temperature);
            }
            let (t, q) = thermal_values_at(&results.mesh, &thermal, location);
            Some(match quantity? {
                ThermalQuantity::Temperature => t,
                ThermalQuantity::HeatFlux => {
                    (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt() * SOLVER_FLUX_TO_W_M2
                }
                ThermalQuantity::HeatFluxComponent(k) => q[k.min(2)] * SOLVER_FLUX_TO_W_M2,
            })
        },
        |at, _| at,
    );
    let (min_at, max_at) = extremes(&field.points, &field.values);
    // What is drawn over the results (mitcad#6728).
    let over = match &whole {
        None => overlays::Overlays::default(),
        Some(drawn) => {
            let surface = overlays::Surface {
                rest: drawn,
                drawn,
                solid_triangles: drawn.triangles.len(),
                edges: None,
                plane,
                load_case: None,
            };
            overlays::put(doc, query.overlays(), surface, &mut field)?
        }
    };
    let points: Vec<f64> = field.points.iter().flatten().copied().collect();
    let triangles: Vec<u32> = field.triangles.iter().flatten().copied().collect();
    let mut answer = json!({
        "study": query.study,
        "solved": true,
        "current": current,
        "load_case": Value::Null,
        "quantity": name,
        "unit": match quantity {
            Some(ThermalQuantity::Temperature) => "°C",
            Some(_) => "W/m²",
            None => "s",
        },
        "time": time,
        "end": transient::times_of(results).map(|times| times.end),
        "reach": reached.as_ref().map(|r| r.temperature),
        "not_reached": reached.as_ref().map(|r| r.never),
        "scale": 0.0,
        "min": field.min,
        "max": field.max,
        "min_at": min_at,
        "max_at": max_at,
        "hidden": hidden,
        "points": points,
        "values": field.values,
        "triangles": triangles,
        "section": section,
        "probes": probes,
        "iso": iso,
        "outline": outline,
    });
    over.write(&mut answer);
    Ok(answer)
}

/// The report a solve writes: its file, and what it takes from the
/// document.
struct ReportFile {
    path: String,
    setup: ReportSetup,
    /// What the estimate of an optimised infill needs (mitcad#6068).
    print: Option<PrintedBodies>,
}

impl ReportFile {
    /// The study's kept probes, valued by `value` at each place, by their
    /// names.
    fn probes(
        &self,
        value: impl Fn([f64; 3]) -> Result<Value, ApiError>,
    ) -> Result<Vec<Value>, ApiError> {
        self.setup
            .study
            .probes
            .iter()
            .map(|kept| {
                let mut probe = value(kept.at)?;
                probe["name"] = json!(kept.name);
                Ok(probe)
            })
            .collect()
    }
}

/// `solve_simulation_study` prepared on the document's thread (mitcad#1335:
/// solving never blocks modelling): the check, the current results or the
/// bodies meshed into a job; `run` solves on any thread and answers what
/// the command answers, `progress` and `cancel` work while it runs.
pub struct PreparedSolve {
    name: String,
    job: Option<Box<SimulationSolveJob>>,
    current: Option<mitcad_model::SolveReport>,
    /// A propeller study's calculation in their place (mitcad#6074), or a
    /// wind turbine study's (mitcad#8139).
    propeller: Option<PropellerSolve>,
    /// An aerodynamics study's (mitcad#6073).
    aerodynamics: Option<AerodynamicsSolve>,
    strengths: Strengths,
    vtk: Option<String>,
    load_case: Option<String>,
    /// A topology study's threshold and smoothing for its live shape
    /// (mitcad#3281).
    shape: (f64, usize),
    /// The report's file and set-up (mitcad#3352).
    report: Option<ReportFile>,
    /// An airflow study's solve, in place of the job (mitcad#6076).
    airflow: Option<PreparedFlow>,
    /// A pump study's calculation (mitcad#6075).
    pump: Option<PumpSolve>,
    /// A fatigue study's, with its static study's solve (mitcad#6150).
    fatigue: Option<FatigueSolve>,
    /// A cooling study's (mitcad#6431).
    cooling: Option<CoolingSolve>,
    /// A loudspeaker study's (mitcad#7998).
    loudspeaker: Option<LoudspeakerSolve>,
    /// Where the solve's time is noted for a range's estimate
    /// (mitcad#6123).
    times: std::sync::Arc<mitcad_model::SolveTimes>,
    /// The study it is noted for (mitcad#7414).
    id: mitcad_model::simulation::study_identity::StudyId,
    /// The time of the VTK file of a study over time (mitcad#6152).
    time: Option<f64>,
}

/// Why a GPU stopped last while solving, or that its memory was full, in
/// the device's own words, taken (`mitcad_fea::compute::take_gpu_fault`):
/// for the log beside a solve's refusal, which says what to do instead, and
/// beside one the CPU solved in the GPU's place.
pub fn take_gpu_fault() -> Option<String> {
    mitcad_fea::compute::take_gpu_fault()
}

/// Prepares `{"cmd": "solve_simulation_study", ...}` (its fields).
pub fn prepare_simulation_solve<K: Kernel>(
    doc: &Document<K>,
    request: &str,
) -> Result<PreparedSolve, ApiError> {
    let request = super::read_json(request)?;
    super::unfinished::refuse_command(doc, &request)?;
    let command: SimulationCommand = super::parse(request, "command")?;
    match command {
        SimulationCommand::SolveSimulationStudy {
            name,
            cache,
            vtk,
            load_case,
            time,
            report,
            gpu,
            stop_after,
        } => {
            transient::check_time(doc, &name, time)?;
            let mut prepared = prepare_solve(doc, name, cache, vtk, load_case, report, gpu)?
                .at_time(time)
                .stopping_after(stop_after)?;
            // In the background the view shows an airflow as it develops
            // (mitcad#6076).
            if let Some(airflow) = &mut prepared.airflow {
                airflow.show_live();
            }
            Ok(prepared)
        }
        _ => Err(ApiError(
            "only solve_simulation_study is prepared".to_owned(),
        )),
    }
}

fn prepare_solve<K: Kernel>(
    doc: &Document<K>,
    name: String,
    cache: Option<String>,
    vtk: Option<String>,
    load_case: Option<String>,
    report: Option<String>,
    gpu: Option<bool>,
) -> Result<PreparedSolve, ApiError> {
    let folder = cache.map(ResultsFolder::new);
    let strengths = Strengths::of(doc, &name)?;
    let study = doc.simulation_study(&name)?;
    let id = study.identity.id();
    let topology = &study.topology;
    let shape = (topology.threshold, topology.smoothing);
    // The report's set-up taken now: the solve may run on another thread
    // (mitcad#3352).
    let report = match report {
        Some(path) => {
            let setup = ReportSetup::of(doc, &name, ReportUnits::Metric)?;
            Some(ReportFile {
                print: PrintedBodies::of(doc, &setup.study),
                path,
                setup,
            })
        }
        None => None,
    };
    // A propeller study is calculated without a mesh (mitcad#6074), a wind
    // turbine study by the same job (mitcad#8139).
    if PropellerSolve::solves(doc, &name)? {
        let propeller = PropellerSolve::prepare(doc, &name, folder.as_ref(), vtk.is_some())?;
        return Ok(PreparedSolve {
            name,
            job: None,
            current: None,
            propeller: Some(propeller),
            aerodynamics: None,
            strengths,
            vtk: None,
            load_case: None,
            shape,
            report,
            airflow: None,
            pump: None,
            fatigue: None,
            cooling: None,
            loudspeaker: None,
            times: doc.solve_times(),
            id,
            time: None,
        });
    }
    // Nor has an aerodynamics study one (mitcad#6073).
    if aerodynamics::is_aerodynamics(doc, &name)? {
        let solve = AerodynamicsSolve::prepare(doc, &name, folder.as_ref(), vtk.is_some())?;
        return Ok(PreparedSolve {
            name,
            job: None,
            current: None,
            propeller: None,
            aerodynamics: Some(solve),
            strengths,
            vtk: None,
            load_case: None,
            shape,
            report,
            airflow: None,
            pump: None,
            fatigue: None,
            cooling: None,
            loudspeaker: None,
            times: doc.solve_times(),
            id,
            time: None,
        });
    }
    if is_airflow(doc, &name) {
        let airflow = PreparedFlow::of(
            doc,
            &name,
            folder.as_ref(),
            load_case.as_deref(),
            gpu.unwrap_or(true),
        )?;
        return Ok(PreparedSolve {
            name,
            job: None,
            current: None,
            propeller: None,
            aerodynamics: None,
            strengths,
            vtk,
            load_case,
            shape,
            report,
            airflow: Some(airflow),
            pump: None,
            fatigue: None,
            cooling: None,
            loudspeaker: None,
            times: doc.solve_times(),
            id,
            time: None,
        });
    }
    // A cooling study has its own solver too (mitcad#6431).
    if is_cooling(doc, &name) {
        let cooling = CoolingSolve::of(
            doc,
            &name,
            folder.as_ref(),
            load_case.as_deref(),
            gpu.unwrap_or(true),
        )?;
        return Ok(PreparedSolve {
            name,
            job: None,
            current: None,
            propeller: None,
            aerodynamics: None,
            strengths,
            vtk,
            load_case,
            shape,
            report,
            airflow: None,
            pump: None,
            fatigue: None,
            cooling: Some(cooling),
            loudspeaker: None,
            times: doc.solve_times(),
            id,
            time: None,
        });
    }
    // A pump study is calculated without a mesh too (mitcad#6075).
    if pump_study::is_pump(doc, &name)? {
        let pump = PumpSolve::prepare(doc, &name, folder.as_ref(), vtk.is_some())?;
        return Ok(PreparedSolve {
            name,
            job: None,
            current: None,
            propeller: None,
            aerodynamics: None,
            strengths,
            vtk: None,
            load_case: None,
            shape,
            report,
            airflow: None,
            pump: Some(pump),
            fatigue: None,
            cooling: None,
            loudspeaker: None,
            times: doc.solve_times(),
            id,
            time: None,
        });
    }
    // A loudspeaker study solves its air, its walls and the sound around it
    // (mitcad#7998).
    if loudspeaker_study::is_loudspeaker(doc, &name) {
        let gpu = gpu.unwrap_or(true);
        let solve = LoudspeakerSolve::prepare(doc, &name, folder.as_ref(), vtk.is_some(), gpu)?;
        return Ok(PreparedSolve {
            name,
            job: None,
            current: None,
            propeller: None,
            aerodynamics: None,
            strengths,
            vtk: None,
            load_case: None,
            shape,
            report,
            airflow: None,
            pump: None,
            fatigue: None,
            cooling: None,
            loudspeaker: Some(solve),
            times: doc.solve_times(),
            id,
            time: None,
        });
    }
    // A fatigue study counts on its static study's results (mitcad#6150).
    if fatigue_study::is_fatigue(doc, &name)? {
        let gpu = gpu.unwrap_or(true);
        let fatigue = FatigueSolve::prepare(doc, &name, folder.as_ref(), vtk.is_some(), gpu)?;
        return Ok(PreparedSolve {
            name,
            job: None,
            current: None,
            propeller: None,
            aerodynamics: None,
            strengths,
            vtk: None,
            load_case: None,
            shape,
            report,
            airflow: None,
            pump: None,
            fatigue: Some(fatigue),
            cooling: None,
            loudspeaker: None,
            times: doc.solve_times(),
            id,
            time: None,
        });
    }
    // A vibration study's response is of every frequency (mitcad#6433).
    if vtk.is_some() && vibration_study::is_vibration(doc, &name) {
        return Err(ApiError(format!(
            "{name} writes no VTK file: its results are over its frequencies"
        )));
    }
    let (job, current) = match doc.prepare_simulation_solve(&name, folder.as_ref())? {
        PreparedSimulation::Current(report) => (None, Some(report)),
        PreparedSimulation::Job(mut job) => {
            // The GPU only when the user's preference allows it (mitcad#3282).
            job.set_gpu(gpu.unwrap_or(true));
            (Some(job), None)
        }
    };
    Ok(PreparedSolve {
        name,
        job,
        current,
        propeller: None,
        aerodynamics: None,
        strengths,
        vtk,
        load_case,
        shape,
        report,
        airflow: None,
        pump: None,
        fatigue: None,
        cooling: None,
        loudspeaker: None,
        times: doc.solve_times(),
        id,
        time: None,
    })
}

/// A stage's name in a solve's progress.
pub(super) fn stage_name(stage: Stage) -> &'static str {
    match stage {
        Stage::Mesh => "mesh",
        Stage::Check => "check",
        Stage::Assembly => "assembly",
        Stage::Factorisation => "factorisation",
        Stage::Solve => "solve",
        Stage::Recovery => "recovery",
        // A topology optimisation's iterations (mitcad#3281).
        Stage::Optimise => "optimise",
    }
}

/// Where a solve's own loop is, as a part of its progress (mitcad#6789):
/// the part's name and what it says. `increments` have ended and `kept` load
/// steps can be seen, the last one at that load (mitcad#6969).
fn loop_value(
    progress: &LoopProgress,
    increments: usize,
    kept: Option<(usize, f64)>,
) -> Option<(&'static str, Value)> {
    match progress {
        LoopProgress::Load(at) => Some((
            "nonlinear",
            json!({
                "step": at.step,
                "steps": at.steps,
                "reached": at.reached,
                "from": at.from,
                "to": at.to,
                "iteration": at.iteration,
                "max_iterations": at.max_iterations,
                "halvings": at.halvings,
                "max_halvings": at.max_halvings,
                "increments": increments,
                "kept": kept.map_or(0, |(steps, _)| steps),
                "kept_load": kept.map(|(_, load)| load),
            }),
        )),
        LoopProgress::Contact(at) => Some((
            "contact",
            json!({
                "load_case": at.load_case,
                "step": at.step,
                "steps": at.steps,
                "iteration": at.iteration,
            }),
        )),
        LoopProgress::Radiation {
            iteration,
            max_iterations,
        } => Some((
            "radiation",
            json!({"iteration": iteration, "max_iterations": max_iterations}),
        )),
        LoopProgress::Increment(_) | LoopProgress::Done => None,
    }
}

/// An ended increment of a nonlinear solve (mitcad#6789).
fn increment_value(ended: &IncrementEnd) -> Value {
    json!({
        "step": ended.step,
        "from": ended.from,
        "to": ended.to,
        "iterations": ended.iterations,
        "residuals": ended.residuals,
        "converged": ended.failed.is_none(),
        "reason": ended.failed,
        "halved": ended.halved,
    })
}

/// The progress of a study's own solve (without a topology's or an
/// infill's part).
fn job_progress(job: &SimulationSolveJob) -> Value {
    let (stage, fraction) = job.progress();
    let mut answer = json!({"stage": stage.map(stage_name), "fraction": fraction});
    // The body being meshed and what is done to it (mitcad#6747).
    if let Some(Stage::Mesh) = stage {
        answer["meshing"] = simulation_mesh::meshing_json(&job.meshing());
    }
    // The systems solved so far, for the application's log (mitcad#7364).
    let systems = job.systems();
    if !systems.is_empty() {
        answer["systems"] = systems.iter().map(ToString::to_string).collect();
    }
    if let Some((part, value)) = job
        .loop_progress()
        .and_then(|progress| loop_value(&progress, job.increment_count(), job.steps_kept()))
    {
        answer[part] = value;
    }
    answer
}

impl PreparedSolve {
    /// The solve with the time of its VTK file (mitcad#6152).
    fn at_time(mut self, time: Option<f64>) -> Self {
        self.time = time;
        self
    }

    /// The radiation of a loudspeaker study solved in parts (mitcad#7998).
    fn stopping_after(mut self, seconds: Option<f64>) -> Result<Self, ApiError> {
        let Some(seconds) = seconds else {
            return Ok(self);
        };
        let time = std::time::Duration::try_from_secs_f64(seconds)
            .map_err(|_| ApiError("the solve stops after 0 seconds or more".to_owned()))?;
        let Some(solve) = &mut self.loudspeaker else {
            return Err(ApiError(format!(
                "{} is solved in one go: it cannot stop after a time and go on later",
                self.name
            )));
        };
        solve.stop_after(time);
        Ok(self)
    }

    /// The study's name.
    pub fn study(&self) -> &str {
        &self.name
    }

    /// Solves (or takes the current results) and answers as
    /// `solve_simulation_study` does.
    pub fn run(&self) -> Result<Value, ApiError> {
        let started = std::time::Instant::now();
        let answer = marked(self.run_study()?);
        if answer["from_cache"] == json!(false) {
            self.times.solved(self.id, started.elapsed().as_secs_f64());
        }
        Ok(answer)
    }

    fn run_study(&self) -> Result<Value, ApiError> {
        let name = &self.name;
        if let Some(propeller) = &self.propeller {
            let mut answer = propeller.run()?;
            answer["study"] = json!(name);
            self.write_report(&mut answer, &[])?;
            return Ok(answer);
        }
        if let Some(airflow) = &self.airflow {
            let (mut answer, results) = airflow.run(self.vtk.as_deref())?;
            answer["study"] = json!(name);
            let probes = match &self.report {
                Some(report) => {
                    report.probes(|point| Ok(simulation_airflow::probe_json(&results, point)))?
                }
                None => Vec::new(),
            };
            self.write_report(&mut answer, &probes)?;
            return Ok(answer);
        }
        if let Some(cooling) = &self.cooling {
            let (mut answer, results) = cooling.run(self.vtk.as_deref())?;
            answer["study"] = json!(name);
            let probes = match &self.report {
                Some(report) => {
                    report.probes(|point| Ok(simulation_cooling::probe_json(&results, point)))?
                }
                None => Vec::new(),
            };
            self.write_report(&mut answer, &probes)?;
            return Ok(answer);
        }
        if let Some(aerodynamics) = &self.aerodynamics {
            let mut answer = aerodynamics.run()?;
            answer["study"] = json!(name);
            self.write_report(&mut answer, &[])?;
            return Ok(answer);
        }
        if let Some(pump) = &self.pump {
            let mut answer = pump.run()?;
            answer["study"] = json!(name);
            self.write_report(&mut answer, &[])?;
            return Ok(answer);
        }
        if let Some(loudspeaker) = &self.loudspeaker {
            let mut answer = loudspeaker.run()?;
            answer["study"] = json!(name);
            self.write_report(&mut answer, &[])?;
            return Ok(answer);
        }
        if let Some(fatigue) = &self.fatigue {
            let mut answer = fatigue.run()?;
            fatigue_study::add_warnings(&mut answer, &self.strengths.material_notes);
            fatigue_study::add_warnings(&mut answer, &self.strengths.method_notes);
            answer["study"] = json!(name);
            self.write_report(&mut answer, &[])?;
            return Ok(answer);
        }
        let report = match (&self.job, &self.current) {
            (Some(job), _) => job.run().map_err(ApiError)?,
            (None, Some(report)) => report.clone(),
            (None, None) => return Err(ApiError(format!("{name} has nothing to solve"))),
        };
        let mut answer = summary(&report.results, None, &self.strengths)?;
        answer["study"] = json!(name);
        answer["from_cache"] = json!(report.from_cache);
        if let Some(file) = &report.file {
            answer["file"] = json!(file.to_string_lossy());
        }
        if let Some(path) = &self.vtk
            && report.results.solution.cases.is_empty()
            && report.results.thermal.is_some()
        {
            // A thermal study's temperatures and heat flux (mitcad#3277),
            // the flux in W/m².
            // Of a study over time at the time asked for (mitcad#6152).
            let time = self.time.or_else(|| {
                transient::times_of(&report.results).and_then(|t| t.times.last().copied())
            });
            let (thermal, time) = transient::heat_at(&report.results, name, time, true)?;
            let mut shown = thermal.into_owned();
            for values in &mut shown.flux {
                for value in values.iter_mut() {
                    *value = value.map(|q| q * SOLVER_FLUX_TO_W_M2);
                }
            }
            let text =
                mitcad_fea::vtk::thermal_vtu_at(&report.results.mesh, &shown, "mm, °C, W/m²", time);
            std::fs::write(Path::new(path), text).map_err(|e| ApiError(format!("{path}: {e}")))?;
            answer["vtk"] = json!(path);
        } else if let Some(path) = &self.vtk {
            let results = &report.results;
            // A drop study's moment (mitcad#6432).
            let moment = match self.time {
                Some(time) => drop_study::moment(results, name, time)?,
                None => None,
            };
            let case = match &self.load_case {
                _ if moment.is_some() => moment
                    .as_ref()
                    .map(|(case, _)| case)
                    .ok_or_else(|| ApiError(format!("{name} has no results")))?,
                Some(wanted) => results
                    .solution
                    .cases
                    .iter()
                    .find(|c| c.load_case == *wanted)
                    .ok_or_else(|| ApiError(format!("{name} has no load case {wanted}")))?,
                // A nonlinear study's last step (mitcad#3279).
                None if results.nonlinear.is_some() => results
                    .solution
                    .cases
                    .last()
                    .ok_or_else(|| ApiError(format!("{name} has no results")))?,
                None => results
                    .solution
                    .cases
                    .first()
                    .ok_or_else(|| ApiError(format!("{name} has no results")))?,
            };
            let text = mitcad_fea::vtk::vtu(&results.mesh, case, "mm, N, MPa");
            std::fs::write(Path::new(path), text).map_err(|e| ApiError(format!("{path}: {e}")))?;
            answer["vtk"] = json!(path);
        }
        let mut probes = Vec::new();
        if let Some(file) = &self.report {
            let results = &report.results;
            probes = file.probes(|point| probe_json(results, name, None, None, point))?;
            if let (Some(print), Some(found)) = (
                &file.print,
                results
                    .printed
                    .as_ref()
                    .and_then(|p| p.optimised.as_deref()),
            ) {
                answer["printed"]["optimised"]["estimate"] = print.optimised(found);
            }
        }
        self.write_report(&mut answer, &probes)?;
        Ok(answer)
    }

    /// The study's report of these results (mitcad#3352), when asked for.
    fn write_report(&self, answer: &mut Value, probes: &[Value]) -> Result<(), ApiError> {
        if let Some(ReportFile { path, setup, .. }) = &self.report {
            let html = keep_units(&report_html(setup, Some(answer), true, probes, &[]));
            std::fs::write(Path::new(path), html).map_err(|e| ApiError(format!("{path}: {e}")))?;
            answer["report"] = json!(path);
        }
        Ok(())
    }

    /// Asks a running solve to stop.
    pub fn cancel(&self) {
        if let Some(job) = &self.job {
            job.cancel();
        }
        if let Some(propeller) = &self.propeller {
            propeller.cancel();
        }
        if let Some(airflow) = &self.airflow {
            airflow.cancel();
        }
        if let Some(cooling) = &self.cooling {
            cooling.cancel();
        }
        if let Some(pump) = &self.pump {
            pump.cancel();
        }
        if let Some(aerodynamics) = &self.aerodynamics {
            aerodynamics.cancel();
        }
        if let Some(fatigue) = &self.fatigue {
            fatigue.cancel();
        }
        if let Some(loudspeaker) = &self.loudspeaker {
            loudspeaker.cancel();
        }
    }

    /// `{"stage": "assembly", "fraction": 0.4}`: the stage (`mesh`, `check`,
    /// `assembly`, `factorisation`, `solve`, `recovery`; null before the
    /// solve starts or with the current results) and its fraction done.
    ///
    /// In the stage `mesh` it has `meshing` too: the bodies done and what the
    /// mesher is doing to the one under way (`meshing_json`, mitcad#6747).
    ///
    /// A fatigue study's has its static study's stages when that is solved
    /// first, then `fatigue` (mitcad#6150).
    ///
    /// An airflow study's has only `solve`, with `airflow`: the lengths of
    /// the bodies the wind has travelled, the seconds left at most and the
    /// drag so far (mitcad#6076). A cooling study's too, with `cooling`: the
    /// lengths, the seconds and the highest temperature so far (mitcad#6431).
    ///
    /// A loudspeaker study's has `loudspeaker`: the part solved now, and of
    /// the radiation the frequency, how many are solved and the seconds left
    /// (mitcad#7998).
    ///
    /// A nonlinear study's has `nonlinear`, one whose contacts are solved in
    /// steps `contact`, a thermal one with radiation `radiation`: the step
    /// and the iteration (mitcad#6789, the API reference's "The progress of
    /// a nonlinear solve").
    pub fn progress(&self) -> Value {
        if let Some(propeller) = &self.propeller {
            return propeller.progress();
        }
        if let Some(airflow) = &self.airflow {
            return airflow.progress();
        }
        if let Some(cooling) = &self.cooling {
            return cooling.progress();
        }
        if let Some(pump) = &self.pump {
            return pump.progress();
        }
        if let Some(aerodynamics) = &self.aerodynamics {
            return aerodynamics.progress();
        }
        if let Some(fatigue) = &self.fatigue {
            return fatigue.progress();
        }
        if let Some(loudspeaker) = &self.loudspeaker {
            return loudspeaker.progress();
        }
        let mut answer = match &self.job {
            Some(job) => job_progress(job),
            None => json!({"stage": null, "fraction": 1.0}),
        };
        // A topology optimisation's iterations so far (mitcad#3281).
        if let Some(live) = self.job.as_ref().and_then(|job| job.topology_live()) {
            let compliance: Vec<f64> = live.history.iter().map(|h| h.compliance).collect();
            let last = live.history.last();
            answer["topology"] = json!({
                "iteration": live.history.len(),
                "compliance": compliance,
                "volume_fraction": last.map(|h| h.volume_fraction),
                "change": last.map(|h| h.change),
                "beta": last.map(|h| h.beta),
                // The lightest shape's rounds (mitcad#6645).
                "lightest": shape_progress(
                    &live,
                    self.strengths.density(),
                    self.strengths.lowest_yield(),
                ),
            });
        }
        // An infill optimisation's wall count and iterations so far
        // (mitcad#6068).
        if let Some(live) = self.job.as_ref().and_then(|job| job.infill_live()) {
            answer["infill"] = json!({
                "wall_loops": live.wall_loops,
                "done": live.done,
                "counts": live.counts,
                "iteration": live.history.len(),
                "compliance": live.history,
                // The lightest print's rounds, 0 while prints of one density
                // are analysed; its history is of masses (mitcad#6645).
                "lightest": live.lightest.map(|at| json!({
                    "round": at.round,
                    "rounds": mitcad_fea::topology::lightest::MAX_ROUNDS,
                    "mass": at.mass,
                    "safety_factor": at.factor,
                })),
            });
        }
        answer
    }

    /// A nonlinear solve's increments that have ended, without the first
    /// `from`: `[{"step", "from", "to", "iterations", "residuals",
    /// "converged", "reason", "halved"}]`, the residuals as the results'
    /// `nonlinear.history` has them (mitcad#7002); none for another kind of
    /// study (mitcad#6789).
    pub fn nonlinear_increments(&self, from: usize) -> Value {
        let ended = self.job.as_ref().map(|job| job.increments(from));
        ended.iter().flatten().map(increment_value).collect()
    }

    /// A running topology optimisation's design so far as its shape (the
    /// study's threshold and smoothing): `{"iteration", "points",
    /// "triangles", "volume", "dropped"}`, or `{}` before its first
    /// iteration and for another kind of study (mitcad#3281).
    pub fn topology_shape(&self) -> Value {
        let Some(live) = self.job.as_ref().and_then(|job| job.topology_live()) else {
            return json!({});
        };
        let (threshold, smoothing) = self.shape;
        let shape =
            mitcad_fea::topology::iso::iso_surface(&live.grid, &live.density, threshold, smoothing);
        let mut answer = shape_json(&shape);
        answer["iteration"] = json!(live.history.len());
        answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_extremes_are_the_lowest_and_highest_vertices() {
        let points = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 2.0, 0.0]];
        let (low, high) = extremes(&points, &[5.0, f64::NAN, 9.0]);
        assert_eq!(low, json!([0.0, 0.0, 0.0]));
        assert_eq!(high, json!([0.0, 2.0, 0.0]));
        // Equal values: the first one.
        let (low, high) = extremes(&points, &[1.0, 1.0, 1.0]);
        assert_eq!(low, json!([0.0, 0.0, 0.0]));
        assert_eq!(high, json!([0.0, 0.0, 0.0]));
        assert_eq!(extremes(&[], &[]), (Value::Null, Value::Null));
    }

    /// A tetrahedron held on one face and pushed on another by more than two
    /// iterations can follow (mitcad#6789): its first load step is halved
    /// as often as it may be, and the progress says where that is.
    #[test]
    fn a_halved_load_step_shows_in_the_progress() {
        use mitcad_fea::{BoundaryFace, Material, Mesh, Tet10};
        use mitcad_model::simulation::problem::{BodyInput, BodyMesh};
        let corners = [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 10.0],
        ];
        let mut nodes = corners.to_vec();
        for [a, b] in mitcad_fea::mesh::TET10_EDGES {
            nodes.push([0, 1, 2].map(|k| 0.5 * (corners[a][k] + corners[b][k])));
        }
        let mesh = Mesh {
            nodes,
            elements: vec![Tet10 {
                nodes: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
                body: 0,
            }],
            faces: (0u32..4)
                .zip(0..)
                .map(|(face, local)| BoundaryFace {
                    element: 0,
                    local,
                    face,
                })
                .collect(),
            ..Mesh::default()
        };
        let body = BodyInput {
            name: "Tip".to_owned(),
            material: Material {
                name: "Steel".to_owned(),
                youngs_modulus: Some(210_000.0),
                poisson_ratio: Some(0.3),
                density: Some(7.85e-9),
                yield_strength: Some(250.0),
            },
            mesh: BodyMesh {
                mesh,
                // Opposite each corner.
                faces: ["top", "left", "front", "bottom"]
                    .map(|side| format!("F1:{side}").parse().expect("a face name"))
                    .to_vec(),
                face_aliases: Vec::new(),
                edges: Vec::new(),
                vertices: Vec::new(),
            },
        };
        let study = serde_json::from_value(json!({
            "name": "Push", "kind": "nonlinear", "bodies": [{"body": "F1.b0"}],
            "supports": [{"name": "Base", "faces": ["F1:bottom"], "type": "fixed"}],
            "loads": [{"name": "Side", "type": "force", "faces": ["F1:top"],
                       "force": [200_000.0, 0.0, 0.0]}],
            "nonlinear": {"steps": 2, "max_iterations": 2, "max_bisections": 3,
                          "tolerance": 1e-12}
        }))
        .expect("a study");
        let job = SimulationSolveJob::new(study, "k".to_owned(), vec![body], None, Arc::default());
        assert!(job_progress(&job).get("nonlinear").is_none());
        let why = job.run().expect_err("no step converges in two iterations");
        assert!(why.contains("only to 0 % of its full value"), "{why}");
        // The last try: an eighth of the first of two steps.
        let progress = job_progress(&job);
        assert_eq!(progress["stage"], json!("solve"));
        assert_eq!(progress["fraction"], json!(0.0));
        assert_eq!(
            progress["nonlinear"],
            json!({"step": 1, "steps": 2, "reached": 0.0, "from": 0.0, "to": 0.0625,
                   "iteration": 2, "max_iterations": 2, "halvings": 3, "max_halvings": 3,
                   "increments": 4, "kept": 0, "kept_load": null})
        );
        let ended: Vec<Value> = job.increments(0).iter().map(increment_value).collect();
        let to: Vec<&Value> = ended.iter().map(|e| &e["to"]).collect();
        assert_eq!(json!(to), json!([0.5, 0.25, 0.125, 0.0625]));
        assert!(ended.iter().all(|e| e["converged"] == json!(false)));
        assert!(ended.iter().all(|e| e["reason"].is_string()));
        let halved: Vec<&Value> = ended.iter().map(|e| &e["halved"]).collect();
        assert_eq!(json!(halved), json!([true, true, true, false]));
        assert_eq!(ended[3]["iterations"], json!(2));
        // The first residual is the one before any correction (mitcad#7002).
        assert_eq!(ended[3]["residuals"].as_array().map(Vec::len), Some(3));
        // Only the new ones.
        assert_eq!(job.increments(3).len(), 1);
        assert!(job.increments(9).is_empty());
    }

    /// A round spot of 100 MPa on a thick block: 70 MPa 6 mm inside, 46.5 at
    /// most on the outside.
    #[test]
    fn a_value_inside_the_bodies_is_told_of() {
        let mesh = mitcad_fea::Mesh {
            nodes: vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 0.0, -6.0]],
            ..mitcad_fea::Mesh::default()
        };
        let bodies = ["Block".to_owned()];
        let hidden = |quantity: &str, nodal: &[f64], range: [f64; 2]| {
            hidden_extremes(&mesh, &bodies, quantity, nodal, &mesh.nodes, range)
        };
        let stress = [46.5, 5.0, 70.0];
        let inside = json!({"value": 70.0, "at": [0.0, 0.0, -6.0], "body": "Block"});
        let found = hidden("von_mises", &stress, [5.0, 46.5]);
        assert_eq!(found, json!({"min": null, "max": inside}));
        // Shown, or as good as shown.
        let none = json!({"min": null, "max": null});
        assert_eq!(hidden("von_mises", &stress, [5.0, 70.0]), none);
        assert_eq!(hidden("von_mises", &stress, [5.0, 69.5]), none);
        // A low stress inside says nothing, a low safety factor does.
        let low = [9.0, 8.0, 2.0];
        assert_eq!(hidden("von_mises", &low, [8.0, 9.0]), none);
        let factor = hidden("safety_factor", &low, [8.0, 9.0]);
        assert_eq!(factor["min"]["value"], json!(2.0));
        // A place without a value is no extreme.
        let unknown = [f64::NAN, 5.0, 5.0];
        assert_eq!(hidden("temperature", &unknown, [5.0, 5.0]), none);
        // Beside another study's, moved along X: the larger one, and only
        // beyond what both show.
        let other =
            json!({"min": null, "max": {"value": 80.0, "at": [1.0, 0.0, 0.0], "body": "Lid"}});
        let joined = joined_hidden(&found, &other, 100.0, [0.0, 60.0]);
        assert_eq!(
            joined["max"],
            json!({"value": 80.0, "at": [101.0, 0.0, 0.0], "body": "Lid"})
        );
        assert_eq!(
            joined_hidden(&found, &none, 100.0, [0.0, 60.0])["max"],
            inside
        );
        assert_eq!(joined_hidden(&found, &none, 100.0, [0.0, 75.0]), none);
    }
}
