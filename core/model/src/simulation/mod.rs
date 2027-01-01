// SPDX-License-Identifier: MIT
//! Simulation studies (mitcad#1335, section 5): what a structural analysis
//! of the design is set up with — its bodies, material overrides,
//! supports, loads, load cases, mesh and solver settings — kept with the
//! design and off the timeline, like motion studies (mitcad#454).
//!
//! Supports and loads name faces, edges and vertices by their topological
//! names, so they follow the model; a name no study body has any more is
//! reported by the study's check, not dropped. Values are in the model's
//! units: millimetres, newtons, megapascals, mm/s².
//!
//! Solving goes through the crate `mitcad-fea`: the bodies are meshed
//! ([`mesher`]), the study and the meshes become the solver's problem
//! ([`problem`]), and the results are kept in a cache folder keyed by a
//! fingerprint of their inputs ([`cache`]), never in the design file.

use serde::{Deserialize, Serialize};

use crate::features::OccurrencePath;
use crate::ids::BodyUid;
use crate::topo::{EdgeName, FaceName, VertexName};

pub mod cache;
#[cfg(test)]
mod contact_tests;
pub mod contacts;
pub mod eigen;
pub mod mesher;
pub mod problem;
#[cfg(test)]
mod tests;
// Phase 3: thermal and thermal stress studies (mitcad#3277).
pub mod thermal;
// Phase 1, the rest: mesh convergence in a study's solve (mitcad#3330).
pub mod convergence;
#[cfg(test)]
mod convergence_tests;
#[cfg(test)]
mod speed_tests;
// Phase 5: nonlinear studies, large displacements and plasticity
// (mitcad#3279).
pub mod nonlinear;
// Its kept load steps while it is solved (mitcad#6969).
pub mod live_steps;
#[cfg(test)]
mod nonlinear_tests;
// Phase 4: contacts that open and slide, bolt preload (mitcad#3278).
pub mod bolts;
// Phase 6: beams, shells and mixed models (mitcad#3280).
pub mod structural;
#[cfg(test)]
mod structural_tests;
// Phase 6, the rest: BUILD joints, held supports and other loads on beams
// and shells, bonded solids beside them, sheet metal shells (mitcad#4809).
#[cfg(test)]
mod structural_joint_tests;
// Phase 4, the rest: library fasteners and modelled threads found as bolts
// (mitcad#3355).
pub mod bolt_finder;
// Phase 1, the rest (3): the supports', loads' and contacts' glyphs in the
// view (mitcad#3881).
pub mod glyphs;
// Where on their faces they stand (mitcad#6728).
mod glyph_places;
// The analysis mesher against the stored reference meshes (mitcad#3881).
pub mod reference;
// Phase 7: topology optimisation (mitcad#3281).
pub mod topology;
#[cfg(test)]
mod topology_tests;
// The finite element results on the reference meshes (mitcad#5180).
pub mod reference_results;
// The reference mesh split, for its results (mitcad#7358).
mod reference_split;
// Print Strength studies: a part as printed (mitcad#5986).
pub mod printed;
// A print strength study's infill optimisation (mitcad#6068).
pub mod infill;
// Results without a finite element mesh; propeller studies (mitcad#6074).
pub mod blades;
pub mod light_results;
pub mod propeller;
#[cfg(test)]
mod propeller_tests;
// What the studies that read a rotor's blades share, and the wind turbine
// studies (mitcad#8139).
pub mod rotor_study;
pub mod wind_turbine;
#[cfg(test)]
mod wind_turbine_tests;
// Fan studies: axial rotors in their duct and blowers (mitcad#8138).
pub mod fan;
// Airflow studies: the bodies in a steady wind (mitcad#6076).
pub mod airflow;
#[cfg(test)]
mod airflow_tests;
// Cooling studies: temperatures in still or moving air (mitcad#6431).
pub mod cooling;
#[cfg(test)]
mod cooling_tests;
// Pump studies (mitcad#6075).
pub mod pump;
#[cfg(test)]
mod pump_tests;
// Aerodynamics studies: a modelled aircraft in flight (mitcad#6073).
pub mod aerodynamics;
#[cfg(test)]
mod aerodynamics_tests;
// Their air loads in a strength study (mitcad#8144).
pub mod aircraft_load;
// A surface of one linked to an evaluated Wing (mitcad#7785).
pub mod linked_wing;
// Test flights: their settings and what they tell (mitcad#6077).
pub mod flight;
#[cfg(test)]
mod flight_tests;
// What a flow study keeps of its results to compare them (mitcad#6123).
pub mod kept;
#[cfg(test)]
mod kept_tests;
// A static study's numbers for them (mitcad#8144).
pub mod static_numbers;
// Load cases that follow the loads, and forces that point by the design's
// geometry (mitcad#6149).
pub mod load_cases;
pub mod load_direction;
// Elastic supports, masses at points, liquid pressure and loads on a part
// of a face (mitcad#6151).
pub mod conditions;
#[cfg(test)]
mod conditions_tests;
// Thermal studies over time (mitcad#6152).
pub mod transient;
// Fatigue studies: a static study's loads repeated (mitcad#6150).
pub mod fatigue;
#[cfg(test)]
mod fatigue_tests;
pub mod load_history;
// Wood calculated as stiff across its grain as along it, said in words.
pub mod wood;
// Materials that nearly keep their volume, said in words.
pub mod incompressible;
// What a study's supports and conditions leave out of its numbers, in words.
pub mod left_out;
// Which of its study's bodies each body of the results is.
pub mod study_bodies;
// Axes that follow the face, axis or edge they were picked by.
pub mod axis_reference;
// How far a job is with meshing its bodies (mitcad#6747).
pub mod meshing;
// Vibration studies: how strongly the bodies shake (mitcad#6433).
pub mod vibration;
#[cfg(test)]
mod vibration_tests;
// Rubber and TPU bodies (mitcad#6434).
pub mod rubber;
#[cfg(test)]
mod rubber_tests;
// How long each stage of a solve took (mitcad#6544).
pub(crate) mod stage_times;
// The target Lightest of a topology study and an infill optimisation
// (mitcad#6645).
pub mod lightest;
#[cfg(test)]
mod lightest_tests;

// Drop studies: a fall on a floor, a ball's knock (mitcad#6432).
pub mod drop;
#[cfg(test)]
mod drop_tests;
// The mesh under the heads of bolt connectors (mitcad#6634).
pub mod bolt_mesh;
// Thin sheet on the mesher's own mesh (mitcad#6634).
#[cfg(test)]
mod thin_sheet_tests;

// The settings of a body taken off its study (mitcad#7014).
pub mod bodies_off;
#[cfg(test)]
mod bodies_off_tests;

// Which study a session's results belong to (mitcad#7414).
pub mod study_identity;

// Loudspeaker studies (mitcad#7998).
pub mod crossover;
pub mod loudspeaker;
pub mod loudspeaker_air;
pub mod loudspeaker_box;
pub mod loudspeaker_inside;
pub mod loudspeaker_mesh;
pub mod loudspeaker_outside;
pub mod loudspeaker_response;
pub mod loudspeaker_results;
pub mod loudspeaker_views;
pub mod loudspeaker_walls;

/// Solves a study whose bodies are meshed: the results under `key`.
pub fn solve_meshed(
    study: &SimulationStudy,
    key: String,
    bodies: Vec<problem::BodyInput>,
    mesh_info: String,
    control: &mitcad_fea::Control,
) -> Result<mitcad_fea::store::StoredResults, String> {
    // A drop study solves in time, its loads unused (mitcad#6432).
    if study.kind == StudyKind::Drop {
        return drop::solve_drop(study, key, bodies, mesh_info, control);
    }
    let names = bodies.iter().map(|body| body.name.clone()).collect();
    if study.kind == StudyKind::Static && bolts::needs_contact_analysis(study) {
        // Contacts that open and slide, bolts (mitcad#3278).
        let (problem, study_bolts) =
            problem::static_problem_with_bolts(study, problem::join_bodies(bodies)?)?;
        let solved = mitcad_fea::solve_contact_static(
            &problem,
            &study_bolts,
            None,
            &bolts::contact_settings(study),
            &problem::solver_settings(study),
            control,
        )
        .map_err(|e| problem::solve_error(e, problem::SizedBy::Elements))?;
        return Ok(mitcad_fea::store::StoredResults {
            key,
            mesh: solved.mesh,
            bodies: names,
            mesh_info,
            solution: solved.solution,
            eigen: None,
            thermal: None,
            nonlinear: None,
            contact: Some(solved.contact),
            structural: None,
            topology: None,
            printed: None,
            vibration: None,
            impact: None,
        });
    }
    let problem = problem::build_problem(study, bodies)?;
    let settings = problem::solver_settings(study);
    // A nonlinear study's contacts that open and slide (mitcad#6434).
    let mut contact = None;
    let (solution, eigen, nonlinear) = match study.kind {
        StudyKind::Static => (
            mitcad_fea::solve_static(&problem, &settings, control)
                .map_err(|e| problem::solve_error(e, problem::SizedBy::Elements))?,
            None,
            None,
        ),
        StudyKind::Modal | StudyKind::Buckling => {
            let solved = eigen::solve(study, &problem, &settings, control)?;
            (solved.shapes, Some(solved.summary), None)
        }
        // Heat is solved with the bodies' conductivities and expansions
        // (`thermal::solve_thermal_meshed`, mitcad#3277).
        StudyKind::Thermal | StudyKind::ThermalStress => {
            return Err(
                "only a static, modal, buckling or nonlinear study solves without heat".to_owned(),
            );
        }
        // A nonlinear study's kept load steps are its results' cases
        // (mitcad#3279).
        StudyKind::Nonlinear => {
            let solved = nonlinear::solve(study, &problem, &settings, control)?;
            let kept = mitcad_fea::NonlinearResults {
                summary: solved.summary,
                plastic_strain: solved.plastic_strain,
            };
            contact = solved.contact;
            (solved.steps, None, Some(kept))
        }
        // A topology study solves in its job with its obstacles and its
        // progress (mitcad#3281, `topology::solve_topology`).
        StudyKind::Topology => {
            return Err(
                "a topology optimization solves with its obstacles and its progress".to_owned(),
            );
        }
        // A print strength study solves with its print settings and its
        // bodies' printed materials (mitcad#5986, `printed::solve_printed`).
        StudyKind::PrintStrength => {
            return Err("a print strength study solves with its print settings".to_owned());
        }
        // A propeller study has no mesh to solve on (mitcad#6074,
        // `propeller::solve_propeller`).
        StudyKind::Propeller => {
            return Err("a propeller study is calculated without a mesh".to_owned());
        }
        // Nor has a wind turbine study (mitcad#8139,
        // `wind_turbine::solve_wind_turbine`).
        StudyKind::WindTurbine => {
            return Err("a wind turbine study is calculated without a mesh".to_owned());
        }
        // Nor has a fan study (mitcad#8138, `fan::solve_fan`).
        StudyKind::Fan => {
            return Err("a fan study is calculated without a mesh".to_owned());
        }
        // An airflow study has no mesh: its own job solves it (mitcad#6076,
        // `document/simulation_airflow.rs`).
        StudyKind::Airflow => {
            return Err("an external flow study solves without a mesh".to_owned());
        }
        // Nor has a cooling study (mitcad#6431,
        // `document/simulation_cooling.rs`).
        StudyKind::Cooling => {
            return Err("a cooling study solves without a mesh".to_owned());
        }
        // Nor has a loudspeaker study (mitcad#7998): its own job meshes the
        // air and solves the walls' modes
        // (`document/simulation_loudspeaker_solve.rs`).
        StudyKind::Loudspeaker => {
            return Err("a loudspeaker study has a solve of its own".to_owned());
        }
        // Nor has a pump study (mitcad#6075, `pump::solve_pump`).
        StudyKind::Pump => {
            return Err("a pump study is calculated without a mesh".to_owned());
        }
        // Nor has an aerodynamics study (mitcad#6073,
        // `aerodynamics::solve_aerodynamics`).
        StudyKind::Aerodynamics => {
            return Err("an aircraft study is calculated without a mesh".to_owned());
        }
        // A fatigue study counts on its static study's results
        // (mitcad#6150, `fatigue::solve_fatigue`).
        StudyKind::Fatigue => {
            return Err("a fatigue study is calculated from its static study's results".to_owned());
        }
        // Solved above.
        StudyKind::Drop => {
            return Err("a drop test solves in time".to_owned());
        }
        // A vibration study's response is beside its solution, which has no
        // cases (mitcad#6433).
        StudyKind::Vibration => {
            let solved = vibration::solve(study, &problem, &settings, control)?;
            return Ok(mitcad_fea::store::StoredResults {
                key,
                mesh: problem.mesh,
                bodies: names,
                mesh_info,
                solution: solved.solution,
                eigen: None,
                thermal: None,
                nonlinear: None,
                contact: None,
                structural: None,
                topology: None,
                printed: None,
                vibration: Some(solved.results),
                impact: None,
            });
        }
    };
    Ok(mitcad_fea::store::StoredResults {
        key,
        mesh: problem.mesh,
        bodies: names,
        mesh_info,
        solution,
        eigen,
        thermal: None,
        nonlinear,
        contact,
        structural: None,
        topology: None,
        printed: None,
        vibration: None,
        impact: None,
    })
}

/// The mesh's information of each body as the results keep it: the checks
/// after meshing (mitcad#1335 section 7.1, mitcad#2630) as JSON.
pub fn mesh_info_json(bodies: &[(String, mitcad_tetmesh::MeshInfo)]) -> serde_json::Value {
    let list: Vec<serde_json::Value> = bodies
        .iter()
        .map(|(name, info)| {
            let q = &info.quality;
            serde_json::json!({
                "body": name,
                "nodes": info.nodes,
                "elements": info.elements,
                "size": info.size,
                "volume": info.volume,
                "body_volume": info.body_volume,
                "volume_difference": info.volume_difference(),
                "node_distance": info.node_distance,
                "missing_faces": info.missing_faces.len(),
                "straightened": info.straightened,
                "unsnapped": info.unsnapped,
                "coarse_curves": info.coarse_curves,
                // The mesher's stages that stopped early, in words.
                "notes": info.notes,
                // The body's meshing time (mitcad#5178).
                "seconds": info.seconds,
                "quality": {
                    "min_dihedral": q.min_dihedral,
                    "max_dihedral": q.max_dihedral,
                    "min_radius_ratio": q.min_radius_ratio,
                    "mean_radius_ratio": q.mean_radius_ratio,
                    "min_scaled_jacobian": q.min_scaled_jacobian,
                    // The curved elements' (mitcad#6764).
                    "min_jacobian_ratio": q.min_jacobian_ratio,
                    "slivers": q.slivers,
                    "radius_ratios": q.radius_ratios,
                },
            })
        })
        .collect();
    serde_json::json!({ "bodies": list })
}

/// The most studies a design may hold.
pub const MAX_STUDIES: usize = 100;
/// The distance within which faces of different bodies are bonded (mm).
pub const DEFAULT_CONTACT_TOLERANCE: f64 = 0.1;
/// The standard gravity, mm/s².
pub const STANDARD_GRAVITY: f64 = 9806.65;

/// The design's simulation studies.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SimulationState {
    /// In the order they were added.
    #[serde(default)]
    pub studies: Vec<SimulationStudy>,
}

impl SimulationState {
    pub fn is_empty(&self) -> bool {
        self.studies.is_empty()
    }

    /// Why the studies cannot be kept, if they cannot (each study's own
    /// checks; names once each).
    pub fn check(&self) -> Result<(), String> {
        if self.studies.len() > MAX_STUDIES {
            return Err(format!("more than {MAX_STUDIES} simulation studies"));
        }
        for (i, study) in self.studies.iter().enumerate() {
            if self.studies[..i].iter().any(|s| s.name == study.name) {
                return Err(format!(
                    "simulation study {} is listed more than once",
                    study.name
                ));
            }
            study.check()?;
        }
        Ok(())
    }
}

/// The analysis a study runs: linear static, modal, linear buckling,
/// thermal, thermal stress, nonlinear, topology optimisation, print
/// strength, a propeller's performance, the airflow around the bodies, a pump
/// impeller's performance, an aircraft's aerodynamics, fatigue, vibration, a
/// drop, cooling, a loudspeaker's sound and a wind turbine's performance.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudyKind {
    #[default]
    Static,
    /// Natural frequencies and mode shapes (mitcad#3276, [`eigen`]).
    Modal,
    /// Buckling load multipliers and shapes (mitcad#3276, [`eigen`]).
    Buckling,
    /// Heat conduction under its thermal conditions (mitcad#3277), steady
    /// or over time (mitcad#6152, [`transient`]).
    Thermal,
    /// A static analysis with the bodies expanded by their temperatures:
    /// a thermal study's or one temperature (mitcad#3277).
    ThermalStress,
    /// Large displacements and plasticity in load steps (mitcad#3279,
    /// [`nonlinear`]).
    Nonlinear,
    /// The material of the bodies that carries the loads most stiffly with
    /// a target volume (mitcad#3281, [`topology`]).
    Topology,
    /// A static analysis of a part as printed by fused filament from its
    /// print settings, with a material and a layer adhesion safety factor
    /// (mitcad#5986, [`printed`]).
    PrintStrength,
    /// Thrust, torque and shaft power of a propeller (mitcad#6074,
    /// [`propeller`]).
    Propeller,
    /// The drag, the lift and the flow around the bodies in a steady wind
    /// (mitcad#6076, [`airflow`]).
    Airflow,
    /// Flow, head, shaft power and efficiency of a centrifugal pump
    /// impeller (mitcad#6075, [`pump`]).
    Pump,
    /// How a modelled fixed-wing aircraft flies: stall, speeds, balance and
    /// stability (mitcad#6073, [`aerodynamics`]).
    Aerodynamics,
    /// How many times a static study's loads may repeat before its bodies
    /// crack (mitcad#6150, [`fatigue`]).
    Fatigue,
    /// How strongly the bodies shake over a range of frequencies, or at
    /// random, and how large their stress gets (mitcad#6433, [`vibration`]).
    Vibration,
    /// The bodies fall on a hard floor or are struck by a hard ball, solved
    /// in time (mitcad#6432, [`drop`]).
    Drop,
    /// The temperatures of bodies that give their heat to still or moving air
    /// (mitcad#6431, [`cooling`]).
    Cooling,
    /// How a loudspeaker's box, drivers and crossover sound (mitcad#7998,
    /// [`loudspeaker`]).
    Loudspeaker,
    /// What a rotor takes from the wind: shaft power, torque and thrust, and
    /// its best rotation speed (mitcad#8139, [`wind_turbine`]).
    WindTurbine,
    /// The pressure a fan or a blower gives over its flow, its shaft power and
    /// efficiency, and a ducted fan's thrust (mitcad#8138, [`fan`]).
    Fan,
}

/// A simulation study.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimulationStudy {
    pub name: String,
    #[serde(default)]
    pub kind: StudyKind,
    /// The bodies analysed; none for a fatigue study, which has its static
    /// study's.
    #[serde(default)]
    pub bodies: Vec<StudyBody>,
    /// Materials the study uses instead of the bodies' own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub materials: Vec<MaterialOverride>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supports: Vec<StudySupport>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub loads: Vec<StudyLoad>,
    /// Load cases; none: one case of every load with factor 1.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub load_cases: Vec<StudyLoadCase>,
    #[serde(default, skip_serializing_if = "MeshSettings::is_default")]
    pub mesh: MeshSettings,
    #[serde(default, skip_serializing_if = "SolverSetting::is_default")]
    pub solver: SolverSetting,
    /// Faces of different bodies within this distance are bonded (mm).
    #[serde(default = "default_contact_tolerance")]
    pub contact_tolerance: f64,
    /// A modal or buckling study's modes, frequency range and load case
    /// (mitcad#3276).
    #[serde(default, skip_serializing_if = "eigen::EigenSettings::is_default")]
    pub eigen: eigen::EigenSettings,
    /// A thermal study's conditions (mitcad#3277).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub thermal: Vec<thermal::StudyThermal>,
    /// A thermal stress study's temperatures (mitcad#3277).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperatures: Option<thermal::StudyTemperatures>,
    /// Contacts between the bodies: found automatically or added by hand
    /// (mitcad#1335 section 7.4, [`contacts`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contacts: Vec<contacts::StudyContact>,
    /// Whether touching faces are found again when the study's bodies or
    /// contact tolerance change.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub auto_contacts: bool,
    /// A static or thermal stress study's mesh convergence; none: one solve
    /// (mitcad#3330).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub convergence: Option<convergence::StudyConvergence>,
    /// A nonlinear study's load steps, displacements and plastic bodies
    /// (mitcad#3279).
    #[serde(default, skip_serializing_if = "nonlinear::StudyNonlinear::is_default")]
    pub nonlinear: nonlinear::StudyNonlinear,
    /// Bolts preloaded before the loads (mitcad#3278, [`bolts`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bolts: Vec<bolts::StudyBolt>,
    /// Bodies modelled as beams or shells instead of solids (mitcad#3280,
    /// [`structural`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub idealisations: Vec<structural::StudyIdealisation>,
    /// Points whose values the results view labels and the report lists
    /// (mitcad#3881): picked on the bodies in the Results panel. Not part
    /// of what is solved: changing them keeps the results current.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub probes: Vec<StudyProbe>,
    /// A topology study's settings (mitcad#3281).
    #[serde(default, skip_serializing_if = "topology::StudyTopology::is_default")]
    pub topology: topology::StudyTopology,
    /// A print strength study's own print values (mitcad#5986): the
    /// others come from the body's print settings.
    #[serde(default, skip_serializing_if = "printed::StudyPrint::is_default")]
    pub print: printed::StudyPrint,
    /// A print strength study's infill optimisation (mitcad#6068,
    /// [`infill`]); none: the part is analysed as its print settings have
    /// it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub infill: Option<infill::StudyInfill>,
    /// A propeller study's operating point (mitcad#6074).
    #[serde(default, skip_serializing_if = "propeller::StudyPropeller::is_default")]
    pub propeller: propeller::StudyPropeller,
    /// A wind turbine study's operating point (mitcad#8139).
    #[serde(
        default,
        skip_serializing_if = "wind_turbine::StudyWindTurbine::is_default"
    )]
    pub wind_turbine: wind_turbine::StudyWindTurbine,
    /// A fan study's operating point (mitcad#8138).
    #[serde(default, skip_serializing_if = "fan::StudyFan::is_default")]
    pub fan: fan::StudyFan,
    /// An airflow study's wind (mitcad#6076).
    #[serde(default, skip_serializing_if = "airflow::StudyAirflow::is_default")]
    pub airflow: airflow::StudyAirflow,
    /// A pump study's operating point (mitcad#6075).
    #[serde(default, skip_serializing_if = "pump::StudyPump::is_default")]
    pub pump: pump::StudyPump,
    /// An aerodynamics study's aircraft and flight (mitcad#6073).
    #[serde(
        default,
        skip_serializing_if = "aerodynamics::StudyAerodynamics::is_default"
    )]
    pub aerodynamics: aerodynamics::StudyAerodynamics,
    /// How an aerodynamics study's test flight starts (mitcad#6077). Not
    /// part of what is solved: a flight changes no result.
    #[serde(default, skip_serializing_if = "flight::StudyFlight::is_default")]
    pub flight: flight::StudyFlight,
    /// The design's parameters the user chose for a flow study, by name
    /// (mitcad#6123, [`kept`]). Not part of what is solved: a parameter's
    /// value counts by what it does to the bodies.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<String>,
    /// Results of a flow study kept under names to compare (mitcad#6123).
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        serialize_with = "kept::write",
        deserialize_with = "kept::read"
    )]
    pub kept_results: Vec<std::sync::Arc<kept::KeptResult>>,
    /// A thermal study's end time, time step and starting temperature
    /// (mitcad#6152, [`transient`]); none: it is steady.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub over_time: Option<transient::StudyOverTime>,
    /// A fatigue study's static study, load cycles and part (mitcad#6150).
    #[serde(default, skip_serializing_if = "fatigue::StudyFatigue::is_default")]
    pub fatigue: fatigue::StudyFatigue,
    /// What shakes a vibration study's bodies, its frequencies and its
    /// damping (mitcad#6433).
    #[serde(default, skip_serializing_if = "vibration::StudyVibration::is_default")]
    pub vibration: vibration::StudyVibration,
    /// A drop study's fall or knock (mitcad#6432).
    #[serde(default, skip_serializing_if = "drop::StudyDrop::is_default")]
    pub drop: drop::StudyDrop,
    /// A cooling study's heat, air, fans and vents (mitcad#6431).
    #[serde(default, skip_serializing_if = "cooling::StudyCooling::is_default")]
    pub cooling: cooling::StudyCooling,
    /// A loudspeaker study's ports, crossover and what it solves
    /// (mitcad#7998).
    #[serde(
        default,
        skip_serializing_if = "loudspeaker::StudyLoudspeaker::is_default"
    )]
    pub loudspeaker: loudspeaker::StudyLoudspeaker,
    /// Which study of the session it is, whatever its name (mitcad#7414,
    /// [`study_identity`]): never in a file.
    #[serde(skip)]
    pub identity: study_identity::StudyIdentity,
}

/// A probe of a study (mitcad#3881): a point in the design's coordinates
/// (mm) with its name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudyProbe {
    pub name: String,
    pub at: [f64; 3],
}

/// The most probes a study keeps.
pub const MAX_PROBES: usize = 100;

fn is_yes(value: &bool) -> bool {
    *value
}

fn default_contact_tolerance() -> f64 {
    DEFAULT_CONTACT_TOLERANCE
}

/// A body of a study: its id and, for a body of a component, the
/// occurrence path that places it (empty: the root's, or the component's
/// first placement). A component placed more than once is studied in each
/// placement listed: the same body with two paths is two study bodies
/// (mitcad#3896).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudyBody {
    pub body: BodyUid,
    #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
    pub occurrence: OccurrencePath,
}

/// What a refusal calls a study's bodies: their names in the design, or
/// their ids where only the study is known (mitcad#7014).
pub struct BodyNames<'a>(pub &'a dyn Fn(&StudyBody) -> String);

impl BodyNames<'_> {
    /// A body in whichever placement.
    pub fn body(&self, body: BodyUid) -> String {
        self.placed(&StudyBody {
            body,
            occurrence: OccurrencePath::default(),
        })
    }

    /// A body in the placement it names, if it names one.
    pub fn placed(&self, body: &StudyBody) -> String {
        (self.0)(body)
    }
}

/// A material a study uses for a body instead of its own: a material id
/// of the design or the built-in ones. It applies to the body in every
/// placement the study has it in (mitcad#3896), as the body's own material
/// does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaterialOverride {
    pub body: BodyUid,
    pub material: String,
}

/// Faces, edges and vertices by their topological names.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Entities {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<FaceName>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<EdgeName>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vertices: Vec<VertexName>,
}

impl Entities {
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty() && self.edges.is_empty() && self.vertices.is_empty()
    }

    fn faces_only(&self) -> bool {
        self.edges.is_empty() && self.vertices.is_empty()
    }

    /// How many kinds of entities it names.
    fn kinds(&self) -> usize {
        usize::from(!self.faces.is_empty())
            + usize::from(!self.edges.is_empty())
            + usize::from(!self.vertices.is_empty())
    }
}

/// A line: a point and a direction.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AxisSpec {
    pub origin: [f64; 3],
    pub direction: [f64; 3],
}

impl AxisSpec {
    fn check(&self) -> Result<(), String> {
        let finite = self
            .origin
            .iter()
            .chain(&self.direction)
            .all(|v| v.is_finite());
        let length = self.direction.iter().map(|v| v * v).sum::<f64>().sqrt();
        if !finite || length < 1e-12 {
            return Err("its axis needs a finite point and a direction".to_owned());
        }
        Ok(())
    }
}

/// The coordinate system a support's or a load's directions and points are
/// given in (mitcad#5178; mitcad#1335 section 14): a Coordinate System
/// feature of the design (`coordinate_system`, where its component's first
/// placement puts it) or a component's own axes where an occurrence places
/// it (`occurrence`, a path from the root). The typed vectors (a force's,
/// a remote load's force and moment, a bearing load's force, gravity's
/// acceleration, a displacement support's axes) turn with its axes and a
/// remote load's point moves with it; axes picked on the geometry (a pin's,
/// a moment's, a bearing's) are the design's already and stay. A pressure,
/// a moment about an axis and a fixed, frictionless or pin support have no
/// typed direction and refuse one. Resolved into the design's axes when the
/// study is keyed, solved and drawn, so moving the system makes the
/// results out of date.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudyFrame {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coordinate_system: Option<crate::ids::FeatureUid>,
    #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
    pub occurrence: OccurrencePath,
}

impl StudyFrame {
    /// Exactly one of the two must be given.
    pub fn check(&self) -> Result<(), String> {
        match (
            self.coordinate_system.is_some(),
            !self.occurrence.is_empty(),
        ) {
            (true, false) | (false, true) => Ok(()),
            (true, true) => Err(
                "its coordinate system is either a feature or an occurrence, not both".to_owned(),
            ),
            (false, false) => {
                Err("its coordinate system names neither a feature nor an occurrence".to_owned())
            }
        }
    }
}

/// `spec` with its typed vectors turned and a remote load's point moved by
/// `placement` (the frame's axes and origin in the design, mitcad#5178);
/// axes picked on the geometry stay.
pub fn load_in_design(spec: &LoadSpec, placement: &crate::transform::Transform) -> LoadSpec {
    let v = |v: [f64; 3]| placement.apply_vector(v);
    match spec {
        LoadSpec::Force { force } => LoadSpec::Force { force: v(*force) },
        LoadSpec::Gravity { acceleration } => LoadSpec::Gravity {
            acceleration: v(*acceleration),
        },
        LoadSpec::Remote {
            point,
            force,
            moment,
        } => LoadSpec::Remote {
            point: placement.apply_point(*point),
            force: v(*force),
            moment: v(*moment),
        },
        LoadSpec::Bearing { axis, force } => LoadSpec::Bearing {
            axis: *axis,
            force: v(*force),
        },
        // mitcad#6151: its point, and the axes its moments of inertia are
        // about.
        LoadSpec::PointMass {
            point,
            mass,
            inertia,
            axes,
        } => LoadSpec::PointMass {
            point: placement.apply_point(*point),
            mass: *mass,
            inertia: *inertia,
            axes: axes.map(v),
        },
        other => other.clone(),
    }
}

/// `spec` with a displacement support's axes turned by `placement`
/// (mitcad#5178); the others as they are.
pub fn support_in_design(
    spec: &SupportSpec,
    placement: &crate::transform::Transform,
) -> SupportSpec {
    match spec {
        SupportSpec::Displacement { axes, x, y, z } => SupportSpec::Displacement {
            axes: axes.map(|a| placement.apply_vector(a)),
            x: *x,
            y: *y,
            z: *z,
        },
        other => other.clone(),
    }
}

/// The global axes.
pub const GLOBAL_AXES: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

fn global_axes() -> [[f64; 3]; 3] {
    GLOBAL_AXES
}

fn is_global(axes: &[[f64; 3]; 3]) -> bool {
    *axes == GLOBAL_AXES
}

fn yes() -> bool {
    true
}

/// A support of a study.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudySupport {
    pub name: String,
    #[serde(flatten)]
    pub at: Entities,
    #[serde(flatten)]
    pub kind: SupportSpec,
    /// The coordinate system its axes are given in (mitcad#5178); the
    /// design's when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<StudyFrame>,
    /// The geometry a pin's axis is taken from, so that it follows the
    /// design; none: the axis' own numbers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis_reference: Option<axis_reference::AxisReference>,
}

/// How a support holds what it names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SupportSpec {
    /// Every displacement component zero.
    Fixed,
    /// The given components prescribed along the axes (the global ones
    /// when left out).
    Displacement {
        #[serde(default = "global_axes", skip_serializing_if = "is_global")]
        axes: [[f64; 3]; 3],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        x: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        y: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        z: Option<f64>,
    },
    /// The faces' normal displacement zero (symmetry planes).
    Frictionless,
    /// A pin in cylindrical faces about the axis.
    Pin {
        axis: AxisSpec,
        #[serde(default = "yes")]
        radial: bool,
        #[serde(default = "yes")]
        tangential: bool,
        #[serde(default)]
        axial: bool,
    },
    /// Faces resting on something that gives (mitcad#6151).
    Elastic {
        /// N/mm over all the faces together, or N/mm³ with `per_area`.
        stiffness: f64,
        #[serde(default, skip_serializing_if = "conditions::is_false")]
        per_area: bool,
        #[serde(
            default,
            skip_serializing_if = "conditions::ElasticDirection::is_default"
        )]
        along: conditions::ElasticDirection,
    },
}

/// A load of a study.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudyLoad {
    pub name: String,
    #[serde(flatten)]
    pub at: Entities,
    #[serde(flatten)]
    pub kind: LoadSpec,
    /// The coordinate system its directions and points are given in
    /// (mitcad#5178); the design's when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<StudyFrame>,
    /// Where its force points by the design's geometry (mitcad#6149), its
    /// size the force's length; none: the force's own components.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<load_direction::LoadDirection>,
    /// The geometry the axis of a moment, a bearing load or a rotation is
    /// taken from, so that it follows the design; none: the axis' own
    /// numbers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis_reference: Option<axis_reference::AxisReference>,
    /// The part of the faces a force or a pressure acts on (mitcad#6151);
    /// the whole faces when left out. The faces may be left out with it:
    /// they are then those it lies on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<conditions::StudyArea>,
}

fn standard_gravity() -> [f64; 3] {
    [0.0, 0.0, -STANDARD_GRAVITY]
}

/// What a load applies (N, MPa, N·mm, mm/s²).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LoadSpec {
    /// A total force over faces (by area), edges (by length) or vertices
    /// (equally): one kind of entity.
    Force { force: [f64; 3] },
    /// A pressure normal to faces, positive pushing in.
    Pressure {
        /// With a liquid the pressure of the gas on it, on all the faces.
        #[serde(default)]
        pressure: f64,
        /// The liquid whose pressure grows with the depth (mitcad#6151).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        liquid: Option<conditions::LiquidSpec>,
    },
    /// A moment about an axis spread over faces.
    Moment { axis: AxisSpec, moment: f64 },
    /// Gravity on every body (no entities).
    Gravity {
        #[serde(default = "standard_gravity")]
        acceleration: [f64; 3],
    },
    /// A force and a moment at a point carried onto faces.
    Remote {
        point: [f64; 3],
        force: [f64; 3],
        #[serde(default)]
        moment: [f64; 3],
    },
    /// A bearing load on cylindrical faces, perpendicular to the axis.
    Bearing { axis: AxisSpec, force: [f64; 3] },
    /// Every body turning steadily about an axis, in revolutions per
    /// minute: its centrifugal force (no entities; mitcad#6074).
    Rotation { axis: AxisSpec, speed: f64 },
    /// What the air does to the blades at a propeller study's operating
    /// point, on the bodies the two studies share (no entities;
    /// mitcad#6074).
    Propeller {
        /// The propeller study.
        study: String,
        /// Its load, worked out for the solve and the view, never saved.
        #[serde(skip)]
        applied: Option<std::sync::Arc<propeller::AppliedPropeller>>,
    },
    /// What the air does to an aircraft study's wings, tailplanes and fins,
    /// on the bodies the two studies share (no entities; mitcad#8144).
    Aircraft {
        /// The aircraft study.
        study: String,
        /// The load's own flight: m/s and degrees. What is left out is as in
        /// the flight the study was solved in.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        speed: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        angle: Option<f64>,
        /// Its load, worked out for the solve and the view, never saved.
        #[serde(skip)]
        applied: Option<std::sync::Arc<aircraft_load::AppliedAircraft>>,
    },
    /// A mass at a point carried by faces (mitcad#6151): it weighs under
    /// gravity, pulls under rotation and vibrates with the bodies.
    PointMass {
        point: [f64; 3],
        /// kg.
        mass: f64,
        /// Its own moments of inertia about its center, kg·mm², about X, Y
        /// and Z (of its coordinate system when it has one).
        #[serde(default, skip_serializing_if = "conditions::no_inertia")]
        inertia: [f64; 3],
        /// Those axes in the design, for the solve.
        #[serde(skip, default = "conditions::no_axes")]
        axes: [[f64; 3]; 3],
    },
}

/// A load case: loads by name with their factors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudyLoadCase {
    pub name: String,
    pub loads: Vec<(String, f64)>,
}

/// A local element size on faces, edges or vertices, or on whole bodies
/// (mitcad#3881), in mm.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocalSize {
    #[serde(flatten)]
    pub at: Entities,
    /// Whole bodies: the size is their largest element.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<BodyUid>,
    pub size: f64,
}

fn default_curvature() -> f64 {
    4.0
}

fn default_growth() -> f64 {
    1.3
}

/// The mesh's sizes (mitcad#1335, section 7.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshSettings {
    /// The largest element (mm); none: a twentieth of each body's box
    /// diagonal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_size: Option<f64>,
    /// The smallest element (mm); none: the mesher's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_size: Option<f64>,
    /// Elements per 90° of a curved face's arc.
    #[serde(default = "default_curvature")]
    pub curvature: f64,
    /// The largest size ratio of neighbouring elements.
    #[serde(default = "default_growth")]
    pub growth: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub local: Vec<LocalSize>,
}

impl Default for MeshSettings {
    fn default() -> Self {
        Self {
            max_size: None,
            min_size: None,
            curvature: default_curvature(),
            growth: default_growth(),
            local: Vec::new(),
        }
    }
}

impl MeshSettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    fn check(&self) -> Result<(), String> {
        let positive = |value: Option<f64>| value.is_none_or(|v| v.is_finite() && v > 0.0);
        if !positive(self.max_size) || !positive(self.min_size) {
            return Err("the mesh sizes must be positive".to_owned());
        }
        if let (Some(min), Some(max)) = (self.min_size, self.max_size)
            && min > max
        {
            return Err("the smallest mesh size is larger than the largest".to_owned());
        }
        if !(self.curvature.is_finite() && self.curvature >= 1.0) {
            return Err("the mesh needs at least one element per 90° of arc".to_owned());
        }
        if !(self.growth.is_finite() && self.growth > 1.0) {
            return Err("the mesh's growth rate must be above 1".to_owned());
        }
        for local in &self.local {
            if (local.at.is_empty() && local.bodies.is_empty())
                || !(local.size.is_finite() && local.size > 0.0)
            {
                return Err(
                    "a local mesh size needs faces, edges, vertices or bodies and a positive size"
                        .to_owned(),
                );
            }
        }
        Ok(())
    }

    /// The settings one body is meshed with (mitcad#3881): the smallest
    /// size of the local sizes that name the whole body is its element
    /// size in place of the study's (finer or coarser; its smallest
    /// element no larger than that); the local sizes on faces, edges and
    /// vertices stay, those on bodies go.
    pub fn for_body(&self, body: BodyUid) -> MeshSettings {
        let whole = self
            .local
            .iter()
            .filter(|l| l.bodies.contains(&body))
            .map(|l| l.size)
            .fold(None, |least: Option<f64>, size| {
                Some(least.map_or(size, |l| l.min(size)))
            });
        let mut settings = self.clone();
        settings.local = self
            .local
            .iter()
            .filter(|l| !l.at.is_empty())
            .map(|l| LocalSize {
                at: l.at.clone(),
                bodies: Vec::new(),
                size: l.size,
            })
            .collect();
        if let Some(size) = whole {
            settings.max_size = Some(size);
            settings.min_size = settings.min_size.map(|m| m.min(size));
        }
        settings
    }
}

/// Which linear solver a study uses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SolverMethod {
    /// Direct when it fits in memory, iterative otherwise.
    #[default]
    Auto,
    Direct,
    Iterative,
}

/// The study's solver settings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct SolverSetting {
    #[serde(default)]
    pub method: SolverMethod,
    /// The iterative solver's relative tolerance; none: 1e-10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<f64>,
    /// The load steps of a study with contacts that open and slide or with
    /// bolts (mitcad#3278); none: 1 without friction, 4 with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load_steps: Option<usize>,
}

impl SolverSetting {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

impl SimulationStudy {
    /// A new static study of the bodies, with nothing set up yet.
    pub fn new(name: impl Into<String>, bodies: Vec<StudyBody>) -> Self {
        Self {
            name: name.into(),
            kind: StudyKind::Static,
            bodies,
            materials: Vec::new(),
            supports: Vec::new(),
            loads: Vec::new(),
            load_cases: Vec::new(),
            mesh: MeshSettings::default(),
            solver: SolverSetting::default(),
            contact_tolerance: DEFAULT_CONTACT_TOLERANCE,
            eigen: eigen::EigenSettings::default(),
            thermal: Vec::new(),
            temperatures: None,
            contacts: Vec::new(),
            auto_contacts: true,
            convergence: None,
            nonlinear: nonlinear::StudyNonlinear::default(),
            bolts: Vec::new(),
            idealisations: Vec::new(),
            probes: Vec::new(),
            topology: topology::StudyTopology::default(),
            print: printed::StudyPrint::default(),
            infill: None,
            propeller: propeller::StudyPropeller::default(),
            wind_turbine: wind_turbine::StudyWindTurbine::default(),
            fan: fan::StudyFan::default(),
            airflow: airflow::StudyAirflow::default(),
            pump: pump::StudyPump::default(),
            aerodynamics: aerodynamics::StudyAerodynamics::default(),
            flight: flight::StudyFlight::default(),
            parameters: Vec::new(),
            kept_results: Vec::new(),
            over_time: None,
            fatigue: fatigue::StudyFatigue::default(),
            vibration: vibration::StudyVibration::default(),
            drop: drop::StudyDrop::default(),
            cooling: cooling::StudyCooling::default(),
            loudspeaker: loudspeaker::StudyLoudspeaker::default(),
            identity: study_identity::StudyIdentity::default(),
        }
    }

    /// Why the study cannot be kept, if it cannot: its own values and
    /// names (not whether its bodies and entities exist, which the
    /// document's check reports). Bodies go by their ids, as in the file;
    /// the document gives their names ([`SimulationStudy::check_named`]).
    pub fn check(&self) -> Result<(), String> {
        self.check_named(&BodyNames(&topology::placed_label))
    }

    /// [`SimulationStudy::check`] with its bodies called as `names` has them
    /// (mitcad#7014).
    pub fn check_named(&self, names: &BodyNames<'_>) -> Result<(), String> {
        let name = &self.name;
        if name.trim().is_empty() {
            return Err("the simulation study needs a name".to_owned());
        }
        // A fatigue study has its static study's bodies (mitcad#6150).
        // An aircraft linked to a wing has the wing's (mitcad#7785).
        if self.bodies.is_empty()
            && self.kind != StudyKind::Fatigue
            && !self.aerodynamics.is_linked()
        {
            return Err(format!("{name}: the study needs a body"));
        }
        for (i, body) in self.bodies.iter().enumerate() {
            if self.bodies[..i]
                .iter()
                .any(|b| b.body == body.body && b.occurrence == body.occurrence)
            {
                return Err(format!(
                    "{name}: body {} is listed more than once in the same placement",
                    names.body(body.body)
                ));
            }
        }
        for (i, material) in self.materials.iter().enumerate() {
            if self.materials[..i].iter().any(|m| m.body == material.body) {
                return Err(format!(
                    "{name}: body {} has two materials",
                    names.body(material.body)
                ));
            }
            if material.material.trim().is_empty() {
                return Err(format!(
                    "{name}: the material of body {} has no id",
                    names.body(material.body)
                ));
            }
        }
        for (i, support) in self.supports.iter().enumerate() {
            let label = &support.name;
            if label.trim().is_empty() {
                return Err(format!("{name}: a support needs a name"));
            }
            if self.supports[..i].iter().any(|s| s.name == *label) {
                return Err(format!("{name}: support {label} is listed more than once"));
            }
            if support.at.is_empty() {
                return Err(format!(
                    "{name}: support {label} names no face, edge or vertex"
                ));
            }
            let in_words = |e: String| format!("{name}: support {label}: {e}");
            axis_reference::check_support(support).map_err(in_words)?;
            if let Some(frame) = &support.frame {
                frame.check().map_err(in_words)?;
                if matches!(
                    support.kind,
                    SupportSpec::Fixed
                        | SupportSpec::Frictionless
                        | SupportSpec::Pin { .. }
                        | SupportSpec::Elastic { .. }
                ) {
                    return Err(in_words(
                        "only a displacement support has directions to give in a coordinate system"
                            .to_owned(),
                    ));
                }
            }
            match &support.kind {
                SupportSpec::Fixed => {}
                SupportSpec::Displacement { axes, x, y, z } => {
                    if x.is_none() && y.is_none() && z.is_none() {
                        return Err(in_words("no component is prescribed".to_owned()));
                    }
                    let values_finite = [x, y, z].iter().all(|v| v.is_none_or(f64::is_finite));
                    if !values_finite || !orthonormal(axes) {
                        return Err(in_words(
                            "its values must be finite and its axes orthonormal and right-handed"
                                .to_owned(),
                        ));
                    }
                }
                SupportSpec::Frictionless => {
                    if !support.at.faces_only() {
                        return Err(in_words(
                            "a frictionless support takes faces only".to_owned(),
                        ));
                    }
                }
                SupportSpec::Pin {
                    axis,
                    radial,
                    tangential,
                    axial,
                } => {
                    if !support.at.faces_only() {
                        return Err(in_words("a pin takes faces only".to_owned()));
                    }
                    axis.check().map_err(in_words)?;
                    if !(*radial || *tangential || *axial) {
                        return Err(in_words("the pin holds nothing".to_owned()));
                    }
                }
                SupportSpec::Elastic { stiffness, .. } => {
                    conditions::check_elastic(&support.at, *stiffness).map_err(in_words)?;
                }
            }
        }
        for (i, load) in self.loads.iter().enumerate() {
            let label = &load.name;
            if label.trim().is_empty() {
                return Err(format!("{name}: a load needs a name"));
            }
            if self.loads[..i].iter().any(|l| l.name == *label) {
                return Err(format!("{name}: load {label} is listed more than once"));
            }
            let in_words = |e: &str| format!("{name}: load {label}: {e}");
            conditions::check_area(load).map_err(|e| in_words(&e))?;
            // The faces an area lies on are found when it names none.
            let on_area = load.area.is_some() && load.at.is_empty();
            let faces_needed = || {
                if on_area {
                    Ok(())
                } else if load.at.faces.is_empty() || !load.at.faces_only() {
                    Err(in_words("it takes faces only"))
                } else {
                    Ok(())
                }
            };
            let finite = |values: &[f64]| values.iter().all(|v| v.is_finite());
            if let Some(frame) = &load.frame {
                frame.check().map_err(|e| in_words(&e))?;
                if matches!(
                    load.kind,
                    LoadSpec::Pressure { .. } | LoadSpec::Moment { .. }
                ) {
                    return Err(in_words(
                        "a pressure or a moment about an axis has no direction to give in a coordinate system",
                    ));
                }
                // mitcad#6074.
                if matches!(
                    load.kind,
                    LoadSpec::Rotation { .. } | LoadSpec::Propeller { .. }
                ) {
                    return Err(in_words(
                        "a rotation or a propeller's load has no direction to give in a coordinate system",
                    ));
                }
            }
            // mitcad#6149.
            load_direction::check_direction(load).map_err(|e| in_words(&e))?;
            axis_reference::check_load(load).map_err(|e| in_words(&e))?;
            match &load.kind {
                LoadSpec::Force { force } => {
                    if load.at.kinds() != 1 && !on_area {
                        return Err(in_words("a force takes faces, edges or vertices, one kind"));
                    }
                    if !finite(force) {
                        return Err(in_words("its force is not finite"));
                    }
                }
                LoadSpec::Pressure { pressure, liquid } => {
                    faces_needed()?;
                    if !pressure.is_finite() {
                        return Err(in_words("its pressure is not finite"));
                    }
                    if let Some(liquid) = liquid {
                        conditions::check_liquid(liquid).map_err(|e| in_words(&e))?;
                    }
                }
                LoadSpec::Moment { axis, moment } => {
                    faces_needed()?;
                    axis.check().map_err(|e| in_words(&e))?;
                    if !moment.is_finite() {
                        return Err(in_words("its moment is not finite"));
                    }
                }
                LoadSpec::Gravity { acceleration } => {
                    if !load.at.is_empty() {
                        return Err(in_words("gravity acts on every body and names no entity"));
                    }
                    if !finite(acceleration) {
                        return Err(in_words("its acceleration is not finite"));
                    }
                }
                LoadSpec::Remote {
                    point,
                    force,
                    moment,
                } => {
                    faces_needed()?;
                    if !finite(point) || !finite(force) || !finite(moment) {
                        return Err(in_words("its values are not finite"));
                    }
                }
                LoadSpec::Bearing { axis, force } => {
                    faces_needed()?;
                    axis.check().map_err(|e| in_words(&e))?;
                    if !finite(force) {
                        return Err(in_words("its force is not finite"));
                    }
                }
                // mitcad#6074.
                LoadSpec::Rotation { axis, speed } => {
                    if !load.at.is_empty() {
                        return Err(in_words("rotation acts on every body and names no entity"));
                    }
                    axis.check().map_err(|e| in_words(&e))?;
                    if !speed.is_finite() {
                        return Err(in_words("its rotation speed is not finite"));
                    }
                }
                LoadSpec::Propeller { study, .. } => {
                    if !load.at.is_empty() {
                        return Err(in_words(
                            "a propeller's load acts on its blades and names no entity",
                        ));
                    }
                    if study.trim().is_empty() {
                        return Err(in_words("it names no propeller study"));
                    }
                }
                LoadSpec::Aircraft { .. } => {
                    aircraft_load::check(load).map_err(in_words)?;
                }
                LoadSpec::PointMass {
                    point,
                    mass,
                    inertia,
                    ..
                } => {
                    faces_needed()?;
                    conditions::check_point_mass(point, *mass, inertia)
                        .map_err(|e| in_words(&e))?;
                }
            }
        }
        for (i, case) in self.load_cases.iter().enumerate() {
            let label = &case.name;
            if label.trim().is_empty() {
                return Err(format!("{name}: a load case needs a name"));
            }
            if self.load_cases[..i].iter().any(|c| c.name == *label) {
                return Err(format!(
                    "{name}: load case {label} is listed more than once"
                ));
            }
            for (load, factor) in &case.loads {
                if !self.loads.iter().any(|l| l.name == *load) {
                    return Err(format!("{name}: load case {label} names no load {load}"));
                }
                if !factor.is_finite() {
                    return Err(format!("{name}: load case {label}: a factor is not finite"));
                }
            }
        }
        conditions::check_cases(self).map_err(|e| format!("{name}: {e}"))?;
        self.mesh.check().map_err(|e| format!("{name}: {e}"))?;
        if let Some(tolerance) = self.solver.tolerance
            && !(tolerance.is_finite() && tolerance > 0.0 && tolerance < 1.0)
        {
            return Err(format!(
                "{name}: the solver's tolerance must be between 0 and 1"
            ));
        }
        if let Some(steps) = self.solver.load_steps
            && !(1..=1000).contains(&steps)
        {
            return Err(format!("{name}: the load steps must be from 1 to 1000"));
        }
        if !(self.contact_tolerance.is_finite() && self.contact_tolerance >= 0.0) {
            return Err(format!(
                "{name}: the contact tolerance must not be negative"
            ));
        }
        self.eigen.check(self)?;
        thermal::check_thermal_parts(self)?;
        contacts::check_contacts(self, names)?;
        if let Some(convergence) = &self.convergence {
            convergence
                .check(self.kind)
                .map_err(|e| format!("{name}: {e}"))?;
            if bolts::needs_contact_analysis(self) {
                return Err(format!(
                    "{name}: mesh convergence is for a study without contacts that open and slide or bolts"
                ));
            }
        }
        self.nonlinear.check(self, names)?;
        bolts::check_bolts(self)?;
        structural::check_idealisations(self)?;
        self.check_probes()?;
        self.topology.check(self, names)?;
        // A print strength study's own print values (mitcad#5986).
        if self.kind != StudyKind::PrintStrength && !self.print.is_default() {
            return Err(format!(
                "{name}: only a print strength study takes print values"
            ));
        }
        self.print.check(name)?;
        // Its infill optimisation (mitcad#6068).
        if let Some(infill) = &self.infill {
            if self.kind != StudyKind::PrintStrength {
                return Err(format!(
                    "{name}: only a print strength study optimizes its infill"
                ));
            }
            infill.check(name)?;
        }
        self.propeller.check(self)?;
        self.wind_turbine.check(self)?;
        self.fan.check(self)?;
        self.airflow.check(self)?;
        self.cooling.check(self)?;
        self.pump.check(self)?;
        self.aerodynamics.check(self, names)?;
        self.flight.check(self)?;
        self.fatigue.check(self)?;
        self.vibration.check(self)?;
        self.check_kept()?;
        transient::check(self)?;
        self.drop.check(self, names)?;
        self.loudspeaker.check(self)?;
        Ok(())
    }

    /// The probes' names and points (mitcad#3881).
    fn check_probes(&self) -> Result<(), String> {
        let name = &self.name;
        if self.probes.len() > MAX_PROBES {
            return Err(format!("{name}: a study keeps at most {MAX_PROBES} probes"));
        }
        for (i, probe) in self.probes.iter().enumerate() {
            if probe.name.trim().is_empty() {
                return Err(format!("{name}: a probe needs a name"));
            }
            if self.probes[..i].iter().any(|p| p.name == probe.name) {
                return Err(format!(
                    "{name}: probe {} is listed more than once",
                    probe.name
                ));
            }
            if !probe.at.iter().all(|v| v.is_finite()) {
                return Err(format!("{name}: probe {} has no finite point", probe.name));
            }
        }
        Ok(())
    }

    /// The study as its results depend on it, for their key
    /// ([`cache::results_key`]). What is not solved is left out, so that a
    /// change of it keeps the results current:
    ///
    /// - its name (mitcad#7419);
    /// - its probes (mitcad#3881) and its flight settings (mitcad#6077),
    ///   which only read the results;
    /// - its own print values: the key follows the print the study solves
    ///   with ([`printed::printed_key`]), whether the study or the body's
    ///   print settings give a value (mitcad#6068);
    /// - the parameters it lists and the results it keeps under names
    ///   (mitcad#6123);
    /// - the contacts and bolts that are suppressed, and of the others what
    ///   only finding them again reads ([`contacts::solved_rows`]);
    /// - the names of the studies it takes temperatures or loads from: the
    ///   keys of those studies' results are added to its key.
    pub fn solved_part(&self) -> SimulationStudy {
        let mut solved = self.clone();
        solved.name.clear();
        solved.probes.clear();
        solved.flight = flight::StudyFlight::default();
        solved.print = printed::StudyPrint::default();
        solved.parameters.clear();
        solved.kept_results.clear();
        solved.auto_contacts = true;
        solved.contacts = contacts::solved_rows(&self.contacts);
        solved.bolts.retain(|bolt| !bolt.suppressed);
        for bolt in &mut solved.bolts {
            bolt.automatic = false;
            bolt.nominal = None;
        }
        // Emptied, not taken away: that there is one counts.
        if let Some(source) = solved.temperatures.as_mut().and_then(|t| t.study.as_mut()) {
            source.clear();
        }
        if let Some(source) = solved
            .over_time
            .as_mut()
            .and_then(|t| t.start_study.as_mut())
        {
            source.clear();
        }
        for load in &mut solved.loads {
            if let LoadSpec::Propeller { study, .. } | LoadSpec::Aircraft { study, .. } =
                &mut load.kind
            {
                study.clear();
            }
        }
        solved
    }

    /// The mesh settings of one of its bodies (mitcad#3881): see
    /// [`MeshSettings::for_body`].
    pub fn mesh_for_body(&self, body: BodyUid) -> MeshSettings {
        self.mesh.for_body(body)
    }

    /// The material override of a body, if the study has one.
    pub fn material_of(&self, body: BodyUid) -> Option<&str> {
        self.materials
            .iter()
            .find(|m| m.body == body)
            .map(|m| m.material.as_str())
    }

    /// How many placements of a body the study has (mitcad#3896): 0 when
    /// it is not one of its bodies.
    pub fn placements_of(&self, body: BodyUid) -> usize {
        self.bodies.iter().filter(|b| b.body == body).count()
    }

    /// The study body (its index in the study's order) that a body and an
    /// occurrence path name (mitcad#3896: a bolt's body): the one listed so;
    /// else the body's only placement in the study when either path is left
    /// out. Refused in words when the body is not in the study, not in that
    /// placement, or in several placements and none is given.
    pub fn body_index(&self, body: BodyUid, occurrence: &OccurrencePath) -> Result<usize, String> {
        if let Some(index) = self
            .bodies
            .iter()
            .position(|b| b.body == body && b.occurrence == *occurrence)
        {
            return Ok(index);
        }
        let mut placed = self
            .bodies
            .iter()
            .enumerate()
            .filter(|(_, b)| b.body == body);
        match (placed.next(), placed.next()) {
            (None, _) => Err("its body is not one of the study's bodies".to_owned()),
            (Some((index, only)), None) if occurrence.is_empty() || only.occurrence.is_empty() => {
                Ok(index)
            }
            _ if occurrence.is_empty() => Err(
                "its body is in the study in more than one placement; pick it in the placement meant"
                    .to_owned(),
            ),
            _ => Err("its body is not in the study in that placement".to_owned()),
        }
    }

    /// Whether a load of the study acts on the bodies' mass, which needs
    /// their materials' density: gravity or rotation.
    pub fn loads_the_mass(&self) -> bool {
        self.loads.iter().any(|load| {
            matches!(
                load.kind,
                LoadSpec::Gravity { .. } | LoadSpec::Rotation { .. }
            )
        })
    }

    /// The propeller studies its loads name, in the loads' order
    /// (mitcad#6074).
    pub fn propeller_studies(&self) -> impl Iterator<Item = (&StudyLoad, &str)> {
        self.loads.iter().filter_map(|load| match &load.kind {
            LoadSpec::Propeller { study, .. } => Some((load, study.as_str())),
            _ => None,
        })
    }
}

impl StudyKind {
    /// Whether the analysis meshes its bodies: a propeller's, a wind
    /// turbine's, a fan's, a pump's, an aircraft's, the wind's, the cooling's and the fatigue's calculation do
    /// not, and need no support, load or contact.
    pub fn is_meshed(self) -> bool {
        !matches!(
            self,
            Self::Propeller
                | Self::WindTurbine
                | Self::Fan
                | Self::Airflow
                | Self::Pump
                | Self::Aerodynamics
                | Self::Fatigue
                | Self::Cooling
                | Self::Loudspeaker
        )
    }
}

fn orthonormal(axes: &[[f64; 3]; 3]) -> bool {
    let dot = |a: &[f64; 3], b: &[f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let all_finite = axes.iter().flatten().all(|v| v.is_finite());
    let unit = axes.iter().all(|a| (dot(a, a) - 1.0).abs() < 1e-6);
    let square = dot(&axes[0], &axes[1]).abs() < 1e-6
        && dot(&axes[1], &axes[2]).abs() < 1e-6
        && dot(&axes[0], &axes[2]).abs() < 1e-6;
    let [a, b, c] = axes;
    let cross = [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ];
    let right_handed = dot(&cross, c) > 0.999;
    all_finite && unit && square && right_handed
}
