// SPDX-License-Identifier: MIT
//! Simulation studies of the document (mitcad#1335; the data in
//! `crate::simulation`): adding, changing and deleting them (undo steps
//! that recompute nothing), the check of a study against the design (its
//! bodies, their materials' values, the faces, edges and vertices its
//! supports and loads name), the key of its results, and solving it: the
//! bodies meshed, the problem solved by `mitcad-fea`, the results kept in
//! the document's side cache and in a results folder.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use mitcad_fea::store::StoredResults;
use mitcad_fea::topology::Surface;
use mitcad_fea::topology::infill::InfillProgress;
use mitcad_fea::{Control, IncrementEnd, LoopProgress, Stage, SystemNote};
use mitcad_tetmesh::{MeshError, MeshInfo};

use super::{Document, ModelError, invalid};
use crate::ids::ComponentUid;
use crate::joints::path_component;
use crate::kernel::Kernel;
use crate::material::Material;
use crate::monitor::RecomputeMonitor;
use crate::simulation::bodies_off::{SettingOff, take_settings_off};
use crate::simulation::bolts::bolts_key;
use crate::simulation::cache::{KeyBody, ResultsFolder, placements_key, results_key};
use crate::simulation::contacts::ContactType;
use crate::simulation::convergence::{ConvergingBody, solve_converging};
use crate::simulation::infill::infill_stopped;
use crate::simulation::live_steps::LiveSteps;
use crate::simulation::mesher::{AnalysisBody, mesh_analysis_body};
use crate::simulation::meshing::{Meshing, MeshingProgress};
use crate::simulation::printed::{PrintedInputs, solve_printed};
use crate::simulation::problem::{BodyInput, BodyMesh, solver_material};
use crate::simulation::structural::{self, IdealisedBody};
use crate::simulation::study_bodies::StudyBodies;
use crate::simulation::study_identity::{StudyId, StudyIdentity};
use crate::simulation::{
    BodyNames, Entities, MAX_STUDIES, SimulationStudy, StudyBody, mesh_info_json, solve_meshed,
};
use crate::simulation::{
    StudyKind, eigen,
    thermal::{
        ThermalInputs, determines_temperature, expansion_of, solve_thermal_meshed, thermal_key,
        thermal_material,
    },
};
// Nonlinear studies (mitcad#3279).
use crate::simulation::nonlinear;
// Rubber in them (mitcad#6434).
use crate::material_rubber::ResolvedRubber;
use crate::simulation::rubber::{self as study_rubber, SoftBody};
// Thermal studies over time (mitcad#6152).
use crate::simulation::transient::{
    TransientInputs, heat_capacity, over_time, over_time_key, over_time_stopped,
};
// Kept results of flow studies (mitcad#6123).
use crate::simulation::kept;
// Propeller studies and their loads (mitcad#6074).
use super::simulation_aircraft_load::AircraftLoadSources;
use super::simulation_job_reading::{JobReading, cancelled};
use super::simulation_propeller::PropellerLoadSource;
use crate::simulation::aircraft_load::{AirLoad, aircraft_loads_key};
use crate::simulation::propeller::propeller_loads_key;
use crate::simulation::stage_times::StageTimes;
// Drop studies (mitcad#6432).
use crate::simulation::drop as drop_study;
// Topology studies (mitcad#3281).
use crate::simulation::topology::{
    self as topology_study, TopologyInputs, TopologyLive, solve_topology, topology_key,
};

/// The results solved or read in this session, by the study's identity
/// (mitcad#7414): the last ones of each study, current or not (their key
/// tells).
#[derive(Default)]
pub struct SimulationResults {
    by_study: Mutex<HashMap<StudyId, Arc<StoredResults>>>,
    /// The kept load steps of the nonlinear studies being solved
    /// (mitcad#6969).
    live: Mutex<HashMap<StudyId, Arc<LiveSteps>>>,
}

impl SimulationResults {
    /// The last results of a study.
    pub fn get(&self, study: StudyId) -> Option<Arc<StoredResults>> {
        let map = match self.by_study.lock() {
            Ok(map) => map,
            Err(poisoned) => poisoned.into_inner(),
        };
        map.get(&study).cloned()
    }

    /// Keeps a study's results.
    pub fn put(&self, study: StudyId, results: Arc<StoredResults>) {
        let mut map = match self.by_study.lock() {
            Ok(map) => map,
            Err(poisoned) => poisoned.into_inner(),
        };
        map.insert(study, results);
    }

    /// The load steps kept so far of a study being solved as results that
    /// reach only so far (mitcad#6969); none before the first one and once
    /// the solve is done.
    pub fn live(&self, study: StudyId) -> Option<Arc<StoredResults>> {
        let steps = lock(&self.live).get(&study).cloned();
        steps.and_then(|steps| steps.results())
    }

    /// Shows `steps` as the study's while they are solved, until the answer
    /// is dropped.
    fn show_live(&self, study: StudyId, steps: &Arc<LiveSteps>) -> ShownLive<'_> {
        lock(&self.live).insert(study, Arc::clone(steps));
        ShownLive {
            results: self,
            study,
            steps: Arc::clone(steps),
        }
    }
}

/// The steps [`SimulationResults::show_live`] shows, however the solve ends.
struct ShownLive<'a> {
    results: &'a SimulationResults,
    study: StudyId,
    steps: Arc<LiveSteps>,
}

impl Drop for ShownLive<'_> {
    fn drop(&mut self) {
        let mut live = lock(&self.results.live);
        // Not those of a later solve of the study.
        if live
            .get(&self.study)
            .is_some_and(|steps| Arc::ptr_eq(steps, &self.steps))
        {
            live.remove(&self.study);
        }
    }
}

/// What solving a study did.
#[derive(Debug, Clone)]
pub struct SolveReport {
    pub results: Arc<StoredResults>,
    /// Taken from the results folder or the session without solving.
    pub from_cache: bool,
    /// The results file written, if a folder was given.
    pub file: Option<PathBuf>,
}

impl<K: Kernel> Document<K> {
    /// The simulation studies in the order they were added.
    pub fn simulation_studies(&self) -> &[SimulationStudy] {
        &self.state.simulation.studies
    }

    fn simulation_index(&self, name: &str) -> Result<usize, ModelError> {
        self.state
            .simulation
            .studies
            .iter()
            .position(|s| s.name == name)
            .ok_or_else(|| invalid(format!("there is no simulation study {name}")))
    }

    /// The next free name of a study of `kind` (mitcad#5947): its type's
    /// word and the first number no study has, `Static1`, `ThermalStress1`,
    /// `Thermal2` when `Thermal1` exists. New Study offers it, and a study
    /// added without a name gets it.
    pub fn next_simulation_name(&self, kind: StudyKind) -> String {
        let stem = match kind {
            StudyKind::Static => "Static",
            StudyKind::Modal => "Modal",
            StudyKind::Buckling => "Buckling",
            StudyKind::Thermal => "Thermal",
            StudyKind::ThermalStress => "ThermalStress",
            StudyKind::Nonlinear => "Nonlinear",
            StudyKind::Topology => "Topology",
            StudyKind::PrintStrength => "PrintStrength",
            StudyKind::Propeller => "Propeller",
            StudyKind::WindTurbine => "WindTurbine",
            StudyKind::Fan => "Fan",
            // Airflow1 before mitcad#7164.
            StudyKind::Airflow => "ExternalFlow",
            StudyKind::Pump => "Pump",
            StudyKind::Aerodynamics => "Aircraft",
            StudyKind::Fatigue => "Fatigue",
            StudyKind::Vibration => "Vibration",
            // The app's name of the kind (mitcad#7011).
            StudyKind::Drop => "DropTest",
            StudyKind::Cooling => "Cooling",
            StudyKind::Loudspeaker => "Loudspeaker",
        };
        (1..)
            .map(|n| format!("{stem}{n}"))
            .find(|n| self.simulation_index(n).is_err())
            .expect("a free name")
    }

    /// The study by name.
    pub fn simulation_study(&self, name: &str) -> Result<&SimulationStudy, ModelError> {
        Ok(&self.state.simulation.studies[self.simulation_index(name)?])
    }

    /// Why a study's own values cannot be kept ([`SimulationStudy::check`]),
    /// its bodies called by their names, with the placement where a setting
    /// names one (mitcad#7014).
    pub(super) fn check_study_itself(&self, study: &SimulationStudy) -> Result<(), String> {
        study.check_named(&BodyNames(&|body| self.placed_body_name(body)))
    }

    /// A body's name, with the placement `body` names, if it names one
    /// (`Body1 in Screw:2`).
    pub fn placed_body_name(&self, body: &StudyBody) -> String {
        let name = self.body_name(body.body);
        if body.occurrence.is_empty() {
            return name;
        }
        format!(
            "{name} in {}",
            self.assembly().path_name(&body.occurrence.0)
        )
    }

    /// Takes off `study`, whose bodies are new, the settings of the bodies
    /// it had among `before` and has no more (mitcad#7014,
    /// [`take_settings_off`]). Says which ones went.
    pub fn take_simulation_settings_off(
        &self,
        study: &mut SimulationStudy,
        before: &[StudyBody],
    ) -> Vec<SettingOff> {
        take_settings_off(study, before, &|body| self.simulation_body_path(body))
    }

    /// Why a study cannot be kept: its own checks; its bodies must exist
    /// at the marker, their occurrence paths lead from the root, and the
    /// materials it names exist.
    fn check_simulation_study(&self, study: &SimulationStudy) -> Result<(), ModelError> {
        self.check_study_itself(study).map_err(invalid)?;
        let name = &study.name;
        for body in &study.bodies {
            if self.body_shape(body.body).is_none() {
                return Err(invalid(format!(
                    "{name}: there is no body {}",
                    self.body_name(body.body)
                )));
            }
            if !body.occurrence.is_empty() {
                path_component(&self.state.assembly, ComponentUid::ROOT, &body.occurrence.0)
                    .map_err(|e| invalid(format!("{name}: {e}")))?;
            }
        }
        // Each path ends in its body's component, and no body is twice in
        // one placement (mitcad#3896).
        self.check_simulation_placements(study).map_err(invalid)?;
        // A thermal stress study's temperatures come from a thermal study
        // of the design (mitcad#3277); one deleted or renamed later is
        // reported by the study's check.
        if let Some(source) = study.temperatures.as_ref().and_then(|t| t.study.as_ref()) {
            match self.simulation_study(source) {
                Ok(found) if found.kind == StudyKind::Thermal => {}
                Ok(_) => {
                    return Err(invalid(format!("{name}: {source} is not a thermal study")));
                }
                Err(_) => {
                    return Err(invalid(format!(
                        "{name}: there is no thermal study {source}"
                    )));
                }
            }
        }
        // The steady thermal study a study over time starts from
        // (mitcad#6152); changed later it is reported by the study's check.
        if let Some(Err(why)) = self.starting_study(study) {
            return Err(invalid(format!("{name}: {why}")));
        }
        // A fatigue study's static study (mitcad#6150); one not named yet,
        // deleted or renamed later is reported by the study's check.
        if !study.fatigue.study.is_empty() {
            self.fatigue_source(&study.fatigue)
                .map_err(|e| invalid(format!("{name}: {e}")))?;
        }
        // The propeller studies its loads name (mitcad#6074); one deleted
        // later is reported by the study's check.
        for (load, source) in study.propeller_studies() {
            let kind = self.simulation_study(source).map(|found| found.kind);
            if !matches!(kind, Ok(StudyKind::Propeller)) {
                return Err(invalid(format!(
                    "{name}: load {}: there is no propeller study {source}",
                    load.name
                )));
            }
        }
        // The aircraft studies its loads name (mitcad#8144), the same.
        for (load, source) in study.aircraft_studies() {
            let kind = self.simulation_study(source).map(|found| found.kind);
            if !matches!(kind, Ok(StudyKind::Aerodynamics)) {
                return Err(invalid(format!(
                    "{name}: load {}: there is no aircraft study {source}",
                    load.name
                )));
            }
        }
        // The fan studies a cooling study's fans name (mitcad#8138), the same.
        for (fan, source) in study.cooling.fan_studies() {
            let kind = self.simulation_study(source).map(|found| found.kind);
            if !matches!(kind, Ok(StudyKind::Fan)) {
                return Err(invalid(format!(
                    "{name}: {}: there is no fan study {source}",
                    fan.name
                )));
            }
        }
        // A topology study's obstacles (mitcad#3281).
        for obstacle in &study.topology.obstacles {
            if self.body_shape(obstacle.body).is_none() {
                return Err(invalid(format!(
                    "{name}: there is no body {}",
                    self.body_name(obstacle.body)
                )));
            }
        }
        // Kept bodies and obstacles in their placements (mitcad#4810).
        self.check_topology_placements(study).map_err(invalid)?;
        // Supports' and loads' coordinate systems (mitcad#5178).
        if let Some(problem) = self.simulation_frame_problems(study).into_iter().next() {
            return Err(invalid(format!("{name}: {problem}")));
        }
        // Areas and liquids of loads that are new or changed (mitcad#6151);
        // one the design has left since is reported by the study's check.
        if let Some(problem) = self.simulation_condition_refusal(study) {
            return Err(invalid(format!("{name}: {problem}")));
        }
        for material in &study.materials {
            if !study.bodies.iter().any(|b| b.body == material.body) {
                return Err(invalid(format!(
                    "{name}: body {} has a material but is not in the study",
                    self.body_name(material.body)
                )));
            }
            if self.material(&material.material).is_none() {
                return Err(invalid(format!(
                    "{name}: there is no material {}",
                    material.material
                )));
            }
        }
        // A local mesh size on a whole body names one of the study's
        // bodies (mitcad#3881).
        for local in &study.mesh.local {
            for body in &local.bodies {
                if !study.bodies.iter().any(|b| b.body == *body) {
                    return Err(invalid(format!(
                        "{name}: body {} has a local mesh size but is not in the study",
                        self.body_name(*body)
                    )));
                }
            }
        }
        Ok(())
    }

    /// Adds a study; without a name it is the next free name of its type
    /// (mitcad#5947: `Static1`, `Modal1`, `Thermal2` when `Thermal1`
    /// exists; [`Document::next_simulation_name`]). Returns the name. One
    /// undo step that recomputes nothing.
    pub fn add_simulation_study(
        &mut self,
        mut study: SimulationStudy,
    ) -> Result<String, ModelError> {
        study.name = study.name.trim().to_owned();
        if study.name.is_empty() {
            study.name = self.next_simulation_name(study.kind);
        }
        if self.simulation_index(&study.name).is_ok() {
            return Err(invalid(format!("a simulation study {} exists", study.name)));
        }
        if self.state.simulation.studies.len() >= MAX_STUDIES {
            return Err(invalid(format!(
                "a design holds at most {MAX_STUDIES} simulation studies"
            )));
        }
        // Another study than any before it, also under a name one of them had
        // (mitcad#7414).
        study.identity = StudyIdentity::added();
        let study = self.simulation_study_as_added(study)?;
        let name = study.name.clone();
        let label = format!("Add {name}");
        self.apply_with(|state| {
            state.simulation.studies.push(study);
            Ok((label, (), false))
        })?;
        Ok(name)
    }

    /// `study` as [`Document::add_simulation_study`] keeps it, or why it
    /// refuses it; the names and the number of the design's studies apart.
    /// Changes nothing.
    pub fn simulation_study_as_added(
        &self,
        mut study: SimulationStudy,
    ) -> Result<SimulationStudy, ModelError> {
        self.refresh_simulation_contacts(&mut study, None);
        self.check_simulation_study(&study)?;
        self.check_simulation_directions(&study, None)?;
        self.check_simulation_axes(&study, None)?;
        Ok(study)
    }

    /// Replaces a study with `study` (which may have another name). A
    /// change that changes nothing is no undo step.
    pub fn edit_simulation_study(
        &mut self,
        name: &str,
        mut study: SimulationStudy,
    ) -> Result<(), ModelError> {
        let i = self.simulation_index(name)?;
        study.name = study.name.trim().to_owned();
        if study.name != name && self.simulation_index(&study.name).is_ok() {
            return Err(invalid(format!("a simulation study {} exists", study.name)));
        }
        let before = self.state.simulation.studies[i].clone();
        // The same study, whatever it is called now (mitcad#7414).
        study.identity = before.identity;
        // Another kind has other numbers: what the study kept of its results
        // goes, and the parameters it lists when it compares none
        // (mitcad#6123).
        if study.kind != before.kind {
            study.kept_results.clear();
            if !kept::compares(study.kind) {
                study.parameters.clear();
            }
        }
        self.refresh_simulation_contacts(&mut study, Some(&before));
        // The load cases follow the loads renamed or deleted (mitcad#6149).
        crate::simulation::load_cases::follow(&before, &mut study);
        if study == self.state.simulation.studies[i] {
            return Ok(());
        }
        self.check_simulation_study(&study)?;
        self.check_simulation_directions(&study, Some(&before))?;
        self.check_simulation_axes(&study, Some(&before))?;
        let label = format!("Edit {name}");
        self.apply_with(|state| {
            // The fatigue studies of a renamed study follow it, and their
            // load cycles its renamed load cases (mitcad#6150, mitcad#6149).
            for other in &mut state.simulation.studies {
                if other.fatigue.study != name {
                    continue;
                }
                other.fatigue.study.clone_from(&study.name);
                for event in &mut other.fatigue.events {
                    event.load.rename_load_cases(|case| {
                        crate::simulation::load_cases::renamed_case(&before, &study, case)
                    });
                }
            }
            // And the loads that name it.
            let new = study.name.clone();
            state.simulation.studies[i] = study;
            if new != name {
                for other in &mut state.simulation.studies {
                    other.follow_study_name(name, &new);
                }
            }
            Ok((label, (), false))
        })
    }

    /// Copy Study (mitcad#5178; mitcad#1335 section 14): a new study with
    /// the same type, bodies, settings, materials, supports, loads,
    /// contacts and probes as `name`'s, named `new_name` or "<name> Copy"
    /// ("<name> Copy 2" and on when that is taken). Its mesh and results
    /// are not copied: results are the session's by the study's identity, so
    /// the copy has none until it is solved (a results folder may still hold
    /// results of the same inputs, which its solve then reads). Nor are the
    /// results it keeps under names (mitcad#6123). One undo step; the new
    /// name is returned.
    pub fn copy_simulation_study(
        &mut self,
        name: &str,
        new_name: Option<&str>,
    ) -> Result<String, ModelError> {
        let mut copy = self.simulation_study(name)?.clone();
        copy.kept_results.clear();
        // The purchased items are the first study's: listing the copy's parts
        // does not take them away (mitcad#7998).
        copy.loudspeaker.listed_parts.clear();
        copy.name = match new_name.map(str::trim).filter(|n| !n.is_empty()) {
            Some(given) => given.to_owned(),
            None => (1..)
                .map(|n| {
                    if n == 1 {
                        format!("{name} Copy")
                    } else {
                        format!("{name} Copy {n}")
                    }
                })
                .find(|n| self.simulation_index(n).is_err())
                .expect("a free name"),
        };
        self.add_simulation_study(copy)
    }

    pub fn delete_simulation_study(&mut self, name: &str) -> Result<(), ModelError> {
        let i = self.simulation_index(name)?;
        let label = format!("Delete {name}");
        self.apply_with(|state| {
            state.simulation.studies.remove(i);
            Ok((label, (), false))
        })
    }

    /// The material a study uses for a body: its override, else the
    /// body's own (through its occurrence path).
    pub fn simulation_material(&self, study: &SimulationStudy, body: &StudyBody) -> &Material {
        if let Some(material) = study
            .material_of(body.body)
            .and_then(|id| self.material(id))
        {
            return material;
        }
        // A print strength study prints with the filament of the body's
        // print settings (mitcad#5986).
        if study.kind == StudyKind::PrintStrength
            && let Some(material) = self.simulation_print_material(body)
        {
            return material;
        }
        let path = (!body.occurrence.is_empty()).then_some(body.occurrence.0.as_slice());
        self.body_material(body.body, path).0
    }

    /// A study as its key and its solve read it (mitcad#3354): each plastic
    /// body of a nonlinear study that gives no law of its own with its
    /// material's stress–strain curve, and each body of rubber with its
    /// material's law (mitcad#6434), so that a change of them makes the
    /// results out of date. The study itself when none takes its material's
    /// law.
    ///
    /// Supports and loads given in a coordinate system are turned into the
    /// design's axes first (mitcad#5178), so a moved coordinate system
    /// makes the results out of date too.
    pub fn simulation_study_with_laws<'a>(
        &self,
        study: &'a SimulationStudy,
    ) -> Cow<'a, SimulationStudy> {
        match self.simulation_study_in_design(study) {
            Cow::Borrowed(study) => self.study_with_material_laws(study),
            Cow::Owned(placed) => Cow::Owned(self.study_with_material_laws(&placed).into_owned()),
        }
    }

    /// [`Document::simulation_study_with_laws`] without the coordinate
    /// systems.
    fn study_with_material_laws<'a>(&self, study: &'a SimulationStudy) -> Cow<'a, SimulationStudy> {
        // A drop study's bodies yield and break as their materials say
        // (mitcad#6432).
        if study.kind == StudyKind::Drop {
            return Cow::Owned(drop_study::with_laws(study, |body| {
                &self.simulation_material(study, body).properties
            }));
        }
        if study.kind != StudyKind::Nonlinear {
            return Cow::Borrowed(study);
        }
        // A law that cannot be used is the check's to say.
        let rubber: Vec<Option<mitcad_fea::Rubber>> = study
            .bodies
            .iter()
            .map(|body| Some(self.simulation_rubber(study, body)?.ok()?.rubber))
            .collect();
        let any_rubber = rubber.iter().any(Option::is_some);
        if !any_rubber
            && !study
                .nonlinear
                .plastic
                .iter()
                .any(nonlinear::PlasticBody::takes_material_law)
        {
            return Cow::Borrowed(study);
        }
        let mut resolved = study.clone();
        if any_rubber {
            resolved.nonlinear.rubber = rubber;
        }
        for plastic in &mut resolved.nonlinear.plastic {
            if let Some(body) = study.bodies.iter().find(|b| b.body == plastic.body) {
                let curve = &self
                    .simulation_material(study, body)
                    .properties
                    .stress_strain_curve;
                *plastic = plastic.with_material_curve(curve);
            }
        }
        Cow::Owned(resolved)
    }

    /// The rubber a study's body is made of (mitcad#6434): its material's
    /// law with its constants, or why they cannot be used; none when the
    /// material is no rubber.
    pub fn simulation_rubber(
        &self,
        study: &SimulationStudy,
        body: &StudyBody,
    ) -> Option<Result<ResolvedRubber, String>> {
        let properties = &self.simulation_material(study, body).properties;
        let rubber = properties.rubber.as_ref()?;
        Some(rubber.resolved(properties.poissons_ratio))
    }

    /// Each plastic body of a study with its law (mitcad#3354): bilinear,
    /// a curve or none, whether its material's, and what keeps it from
    /// being used; in the order of the study's plastic bodies, a body the
    /// study does not have left out (its check says so).
    pub fn simulation_plastic_laws(&self, study: &SimulationStudy) -> Vec<nonlinear::PlasticLaw> {
        study
            .nonlinear
            .plastic
            .iter()
            .filter_map(|plastic| {
                let body = study.bodies.iter().find(|b| b.body == plastic.body)?;
                let material = self.simulation_material(study, body);
                Some(nonlinear::law_of(plastic, &material.properties))
            })
            .collect()
    }

    /// Each of a drop study's bodies' laws with its material's values, in
    /// the study's order of bodies (mitcad#6432).
    pub fn simulation_drop_laws(&self, study: &SimulationStudy) -> Vec<drop_study::DropLaw> {
        study
            .bodies
            .iter()
            .map(|body| {
                let material = self.simulation_material(study, body);
                drop_study::law_of(&study.drop, body.body, &material.properties)
            })
            .collect()
    }

    /// What keeps a study from being solved, in words: a body that is
    /// gone, a material without a value the analysis needs, a face, edge
    /// or vertex none of its bodies has, a study without supports or
    /// loads. Empty when it can be meshed and solved.
    pub fn simulation_check(&self, name: &str) -> Result<Vec<String>, ModelError> {
        let study = self.simulation_study(name)?;
        // A propeller study needs no material, support or load
        // (mitcad#6074).
        if study.kind == StudyKind::Propeller {
            return Ok(self.propeller_problems(study));
        }
        // Nor does a wind turbine study (mitcad#8139).
        if study.kind == StudyKind::WindTurbine {
            return Ok(self.rotor_problems(study, &study.wind_turbine));
        }
        // Nor does a fan study (mitcad#8138).
        if study.kind == StudyKind::Fan {
            return Ok(self.rotor_problems(study, &study.fan));
        }
        // The wind asks nothing of the bodies' materials, and a study's
        // supports and loads wait for another kind (mitcad#6076).
        if study.kind == StudyKind::Airflow {
            return Ok(self.airflow_check(study));
        }
        // Nor does a pump study need any of them (mitcad#6075).
        if study.kind == StudyKind::Pump {
            return Ok(self.pump_problems(study));
        }
        // Nor does an aerodynamics study (mitcad#6073).
        if study.kind == StudyKind::Aerodynamics {
            return Ok(self.aerodynamics_problems(study));
        }
        // A fatigue study asks what its static study does (mitcad#6150).
        if study.kind == StudyKind::Fatigue {
            return Ok(self.fatigue_problems(study));
        }
        // A cooling study asks what its bodies conduct (mitcad#6431).
        if study.kind == StudyKind::Cooling {
            return Ok(self.cooling_check(study));
        }
        // A loudspeaker study asks for its drivers' data and a tight box
        // (mitcad#7998).
        if study.kind == StudyKind::Loudspeaker {
            return Ok(self.loudspeaker_problems(study));
        }
        let mut problems = Vec::new();
        // The bodies of rubber and whether each is plastic (mitcad#6434).
        let mut of_rubber: Vec<(String, bool)> = Vec::new();
        let mut faces = BTreeSet::new();
        let mut edges = BTreeSet::new();
        for body in &study.bodies {
            // With its placement when the study has it in several
            // (mitcad#3896).
            let body_name = self.simulation_body_label(study, body);
            let Some(shape) = self.body_shape(body.body) else {
                problems.push(format!("body {body_name} is gone"));
                continue;
            };
            let material = solver_material(self.simulation_material(study, body));
            if study.kind != StudyKind::Thermal
                && let Err(e) = material.elastic()
            {
                problems.push(format!("body {body_name}: {e}"));
            }
            for e in self.thermal_material_problems(study, body) {
                problems.push(format!("body {body_name}: {e}"));
            }
            // A rubber's law, which a nonlinear study calculates by
            // (mitcad#6434).
            if let Some(rubber) = self.simulation_rubber(study, body) {
                if let Err(e) = rubber {
                    problems.push(format!("body {body_name}: {e}"));
                }
                let plastic = study.nonlinear.plastic_of(body.body).is_some();
                of_rubber.push((body_name.clone(), plastic));
            }
            // A plastic body's hardening (mitcad#3279), its material's
            // stress–strain curve when the study gives no law of its own
            // (mitcad#3354).
            if study.kind == StudyKind::Nonlinear
                && let Some(plastic) = study.nonlinear.plastic_of(body.body)
            {
                let properties = &self.simulation_material(study, body).properties;
                let plastic = plastic.with_material_curve(&properties.stress_strain_curve);
                let hardening = nonlinear::hardening_of(&plastic, material.yield_strength);
                let checked = hardening.and_then(|h| match material.youngs_modulus {
                    Some(youngs) => h
                        .yield_curve(youngs, &material.name)
                        .map(|_| ())
                        .map_err(|e| e.to_string()),
                    None => Ok(()),
                });
                if let Err(e) = checked {
                    problems.push(format!("body {body_name}: {e}"));
                }
            }
            // How a drop study's body yields and breaks (mitcad#6432).
            if study.kind == StudyKind::Drop {
                let properties = &self.simulation_material(study, body).properties;
                let law = drop_study::law_of(&study.drop, body.body, properties);
                if let Some(why) = law.problem {
                    problems.push(format!("body {body_name}: {why}"));
                }
            }
            let moves = matches!(
                study.kind,
                StudyKind::Modal | StudyKind::Vibration | StudyKind::Drop
            );
            if (study.loads_the_mass() || moves)
                && let Err(e) = material.required_density()
            {
                problems.push(format!("body {body_name}: {e}"));
            }
            match self.kernel().faces(shape) {
                Ok(list) => faces.extend(list.into_iter().flat_map(|f| f.names)),
                Err(e) => {
                    problems.push(format!("body {body_name}: its faces cannot be listed: {e}"))
                }
            }
            match self.kernel().edges(shape) {
                Ok(list) => edges.extend(list.into_iter().filter_map(|e| e.name)),
                Err(e) => {
                    problems.push(format!("body {body_name}: its edges cannot be listed: {e}"))
                }
            }
        }
        let mut missing = |owner: &str, at: &Entities| {
            for face in &at.faces {
                let text = face.to_string();
                if !faces.contains(&text) {
                    problems.push(format!(
                        "{owner}: face {text} is on none of the study's bodies"
                    ));
                }
            }
            for edge in &at.edges {
                let text = edge.to_string();
                if !edges.contains(&text) {
                    problems.push(format!(
                        "{owner}: edge {text} is on none of the study's bodies"
                    ));
                }
            }
            for vertex in &at.vertices {
                if vertex
                    .faces()
                    .iter()
                    .any(|f| !faces.contains(&f.to_string()))
                {
                    problems.push(format!(
                        "{owner}: vertex {vertex} is on none of the study's bodies"
                    ));
                }
            }
        };
        for support in &study.supports {
            missing(&format!("support {}", support.name), &support.at);
        }
        for load in &study.loads {
            missing(&format!("load {}", load.name), &load.at);
        }
        for contact in study.contacts.iter().filter(|c| !c.suppressed) {
            missing(&format!("contact {}", contact.name), &contact.entities());
        }
        // Bolts (mitcad#3278): a connector's faces.
        for bolt in study.bolts.iter().filter(|b| !b.suppressed) {
            missing(&format!("bolt {}", bolt.name), &bolt.entities());
        }
        // What hits the floor first and where the ball hits (mitcad#6432).
        if study.kind == StudyKind::Drop {
            missing("what hits the floor first", &study.drop.first);
            if let Some(ball) = &study.drop.ball {
                missing("the ball", &ball.at);
            }
        }
        // A topology study's kept faces (mitcad#3281).
        missing("the kept faces", &study.topology.kept_entities());
        // Thermal conditions (mitcad#3277): the study's own, or those of
        // the thermal study a thermal stress study takes its temperatures
        // from, on this study's bodies.
        let source = self.temperatures_study(study);
        for condition in &study.thermal {
            missing(&condition.name, &condition.at);
        }
        let mut foreign = Vec::new();
        if let Some(Ok(source)) = &source {
            for condition in &source.thermal {
                missing(
                    &format!(
                        "the temperatures' study {}: {}",
                        source.name, condition.name
                    ),
                    &condition.at,
                );
                if !condition.bodies.is_empty()
                    && !condition
                        .bodies
                        .iter()
                        .all(|b| study.bodies.iter().any(|s| s.body == *b))
                {
                    foreign.push(format!(
                        "the temperatures' study {}: {} heats a body this study does not have",
                        source.name, condition.name
                    ));
                }
            }
            // Its contacts carry the heat between this study's bodies too
            // (mitcad#3332).
            for contact in source.contacts.iter().filter(|c| !c.suppressed) {
                missing(
                    &format!(
                        "the temperatures' study {}: contact {}",
                        source.name, contact.name
                    ),
                    &contact.entities(),
                );
            }
        }
        problems.extend(foreign);
        // Contacts that open and slide and bolts (mitcad#3278) belong to a
        // static or thermal stress study; their bolts resolved on the
        // design. The contacts belong to a nonlinear one too (mitcad#6434).
        if matches!(study.kind, StudyKind::Static | StudyKind::ThermalStress) {
            problems.extend(self.resolve_simulation_bolts(study).1);
        } else {
            // The bodies of a nonlinear study (mitcad#6434) and of a drop
            // study (mitcad#6432) open and slide too.
            let opens = matches!(study.kind, StudyKind::Nonlinear | StudyKind::Drop);
            for contact in study
                .contacts
                .iter()
                .filter(|c| !c.suppressed && c.kind != ContactType::Bonded && !opens)
                .filter(|c| c.itself.is_none())
            {
                problems.push(format!(
                    "contact {}: a contact that opens and slides belongs to a static, thermal stress or nonlinear study or to a drop test; make it bonded or suppress it",
                    contact.name
                ));
            }
            if study.bolts.iter().any(|b| !b.suppressed) {
                problems.push(
                    "bolts belong to a static or thermal stress study; suppress or delete them"
                        .to_owned(),
                );
            }
        }
        problems.extend(crate::simulation::contacts::itself_problems(study));
        match study.kind {
            StudyKind::Thermal => {
                if study.thermal.is_empty() {
                    problems.push("the study has no thermal conditions".to_owned());
                } else if study.over_time.is_none()
                    && !study.thermal.iter().any(determines_temperature)
                {
                    problems.push(
                        "the study has no fixed temperature, convection or radiation".to_owned(),
                    );
                }
                problems.extend(self.over_time_problems(study));
            }
            StudyKind::ThermalStress => {
                if let Some(Err(why)) = &source {
                    problems.push(why.clone());
                }
                if let Some(Ok(source)) = &source {
                    problems.extend(self.stress_time_problems(study, source));
                }
                if study.supports.is_empty() {
                    problems.push("the study has no supports".to_owned());
                }
            }
            StudyKind::Static => {
                if study.supports.is_empty() {
                    problems.push("the study has no supports".to_owned());
                }
                // A bolt's preload loads the study too (mitcad#3278).
                if study.loads.is_empty() && !study.bolts.iter().any(|b| !b.suppressed) {
                    problems.push("the study has no loads".to_owned());
                }
            }
            // Modal and buckling studies (mitcad#3276): a modal one needs
            // neither unless it is prestressed.
            StudyKind::Modal | StudyKind::Buckling => {
                problems.extend(eigen::problems(study));
            }
            // Vibration studies (mitcad#6433): supports, and loads that
            // swing unless the supports shake.
            StudyKind::Vibration => {
                problems.extend(crate::simulation::vibration::problems(study));
            }
            // Nonlinear studies (mitcad#3279): supports, and a load or a
            // prescribed displacement.
            StudyKind::Nonlinear => {
                problems.extend(nonlinear::problems(study));
                problems.extend(study_rubber::problems(study, &of_rubber));
            }
            // Drop studies (mitcad#6432): a height or a speed, nothing that
            // holds what falls, a place for the ball.
            StudyKind::Drop => problems.extend(drop_study::problems(study)),
            // Print strength studies (mitcad#5986): supports and loads,
            // every print value, and the material values of a printed part.
            StudyKind::PrintStrength => {
                if study.supports.is_empty() {
                    problems.push("the study has no supports".to_owned());
                }
                if study.loads.is_empty() {
                    problems.push("the study has no loads".to_owned());
                }
                problems.extend(self.print_strength_problems(study));
            }
            // An airflow study's check is its own (above, mitcad#6076).
            StudyKind::Airflow => {}
            // Topology studies (mitcad#3281): supports and loads, no
            // gravity, one material, obstacles that are there.
            StudyKind::Topology => {
                problems.extend(topology_study::problems(study));
                let mut first: Option<mitcad_fea::Material> = None;
                for body in &study.bodies {
                    let material = solver_material(self.simulation_material(study, body));
                    match &first {
                        None => first = Some(material),
                        Some(other)
                            if other.youngs_modulus != material.youngs_modulus
                                || other.poisson_ratio != material.poisson_ratio =>
                        {
                            problems.push(format!(
                                "the design space's bodies must share one material; {} and {} differ",
                                other.name, material.name
                            ));
                            break;
                        }
                        Some(_) => {}
                    }
                }
                if study.topology.mass.is_some() {
                    let materials: Vec<mitcad_fea::Material> = study
                        .bodies
                        .iter()
                        .map(|body| solver_material(self.simulation_material(study, body)))
                        .collect();
                    problems.extend(topology_study::one_density(materials.iter()).err());
                }
                // The stress constraint's yield strength (mitcad#4810).
                if (study.topology.min_safety_factor.is_some() || study.topology.target.is_some())
                    && study.bodies.iter().any(|body| {
                        solver_material(self.simulation_material(study, body))
                            .yield_strength
                            .is_none_or(|s| s <= 0.0)
                    })
                {
                    problems.push(
                        "a minimum safety factor needs the material's yield strength".to_owned(),
                    );
                }
                for obstacle in &study.topology.obstacles {
                    if self.body_shape(obstacle.body).is_none() {
                        problems.push(format!(
                            "obstacle {} is gone",
                            self.body_name(obstacle.body)
                        ));
                    }
                }
                // Kept bodies and obstacles in their placements
                // (mitcad#4810).
                if let Err(why) = self.check_topology_placements(study) {
                    let own = format!("{}: ", study.name);
                    problems.push(why.strip_prefix(&own).unwrap_or(&why).to_owned());
                }
            }
            // Told above (mitcad#6074, mitcad#6075, mitcad#6073, mitcad#6150,
            // mitcad#6431, mitcad#7998).
            StudyKind::Propeller
            | StudyKind::WindTurbine
            | StudyKind::Fan
            | StudyKind::Pump
            | StudyKind::Aerodynamics
            | StudyKind::Fatigue
            | StudyKind::Cooling
            | StudyKind::Loudspeaker => {}
        }
        // Loads of propeller studies (mitcad#6074).
        problems.extend(self.propeller_load_problems(study));
        // And of aircraft studies (mitcad#8144).
        problems.extend(self.aircraft_load_problems(study));
        // A support's or load's coordinate system gone (mitcad#5178).
        problems.extend(self.simulation_frame_problems(study));
        // A load's face, edge or axis to point by gone (mitcad#6149).
        problems.extend(self.simulation_direction_problems(study));
        // The same of an axis' geometry.
        problems.extend(self.simulation_axis_problems(study));
        // Areas off their faces, liquids without a level surface, masses
        // that nothing pulls (mitcad#6151).
        problems.extend(self.simulation_condition_problems(study));
        problems.extend(crate::simulation::conditions::problems(study));
        Ok(problems)
    }

    /// What the study's check says besides its problems, in words: what a
    /// support, load or thermal condition does on a body the study has in
    /// more than one placement (mitcad#3896), a load that is in no load case
    /// (mitcad#6149), what it assumes of its materials
    /// ([`Self::simulation_material_notes`]), the bodies its safety factor
    /// will not cover, a stress–strain curve whose strains look like percent
    /// (mitcad#6794), a bolt connector on a face larger than its head,
    /// modes a support hides, temperatures held at a point and axes that stay
    /// where they were typed.
    /// These do not keep it from being solved.
    pub fn simulation_notes(&self, name: &str) -> Result<Vec<String>, ModelError> {
        let study = self.simulation_study(name)?;
        let mut notes = self.simulation_placement_notes(study);
        // A drop study uses no loads (mitcad#6432).
        if study.kind == StudyKind::Drop {
            let names: Vec<String> = study
                .bodies
                .iter()
                .map(|body| self.simulation_body_label(study, body))
                .collect();
            notes.extend(drop_study::notes(
                study,
                &names,
                &self.simulation_drop_laws(study),
            ));
            notes.extend(self.simulation_material_notes(study));
            return Ok(notes);
        }
        if study.kind.is_meshed()
            && !matches!(study.kind, StudyKind::Thermal | StudyKind::Vibration)
        {
            notes.extend(crate::simulation::load_cases::notes(study));
        }
        notes.extend(crate::simulation::vibration::notes(study));
        notes.extend(crate::simulation::conditions::notes(study));
        notes.extend(self.simulation_material_notes(study));
        notes.extend(self.simulation_strength_note(study));
        notes.extend(self.simulation_curve_notes(study));
        notes.extend(self.simulation_bolt_notes(study));
        notes.extend(crate::simulation::eigen::notes(study));
        notes.extend(crate::simulation::left_out::held_at_a_point(&study.thermal));
        if study.kind.is_meshed() && study.kind != StudyKind::Thermal {
            notes.extend(self.simulation_axis_notes(study));
        }
        Ok(notes)
    }

    /// What a study's numbers assume of its bodies' materials, in words:
    /// wood calculated as equally stiff in every direction
    /// ([`crate::simulation::wood`]), rubber by its law or by its stiffness
    /// at a small stretch ([`study_rubber`]), stress components near a
    /// Poisson's ratio of 0.5 ([`crate::simulation::incompressible`]). A fatigue study's are its static
    /// study's; a study that reads no stiffness has none, and neither has a
    /// body calculated as a beam, which bends along its grain.
    pub fn simulation_material_notes(&self, study: &SimulationStudy) -> Vec<String> {
        let study = if study.kind == StudyKind::Fatigue {
            match self.fatigue_source(&study.fatigue) {
                Ok(source) => source,
                Err(_) => return Vec::new(),
            }
        } else {
            study
        };
        if !study.kind.is_meshed() || study.kind == StudyKind::Thermal {
            return Vec::new();
        }
        let mut wood: Vec<String> = Vec::new();
        let mut soft: Vec<SoftBody> = Vec::new();
        let mut ratios: Vec<(String, f64)> = Vec::new();
        for body in &study.bodies {
            let material = self.simulation_material(study, body);
            let class = crate::material::material_class(material);
            soft.push(SoftBody {
                name: self.body_name(body.body),
                rubber: self
                    .simulation_rubber(study, body)
                    .and_then(Result::ok)
                    .map(|found| (found.source, found.holds_to.is_some())),
                youngs_modulus: material.properties.youngs_modulus,
                printed: class == crate::material::MaterialClass::FdmPlastic,
            });
            let idealisation = structural::idealisation_of(study, body.body);
            // A beam and a shell are free to thin; a nonlinear study's rubber
            // has a pressure of its own in each element.
            let own_pressure =
                study.kind == StudyKind::Nonlinear && material.properties.rubber.is_some();
            if idealisation.is_none()
                && !own_pressure
                && let Some(ratio) = solver_material(material).poisson_ratio
            {
                ratios.push((self.body_name(body.body), ratio));
            }
            let beam = matches!(idealisation, Some(structural::Idealisation::Beam { .. }));
            if class != crate::material::MaterialClass::Wood || beam {
                continue;
            }
            let name = self.body_name(body.body);
            if !wood.contains(&name) {
                wood.push(name);
            }
        }
        let mut notes = crate::simulation::wood::notes(study.kind, &wood);
        notes.extend(study_rubber::notes(study.kind, &soft));
        notes.extend(crate::simulation::incompressible::notes(
            study.kind, &ratios,
        ));
        notes
    }

    /// What a study's supports, bolts and thermal conditions leave out of its
    /// numbers, in words, for the place where they are read (mitcad#6634):
    /// [`crate::simulation::left_out`], the bolts' and the modes a support
    /// hides. A fatigue study's are its static study's.
    pub fn simulation_method_notes(&self, study: &SimulationStudy) -> Vec<String> {
        let study = if study.kind == StudyKind::Fatigue {
            match self.fatigue_source(&study.fatigue) {
                Ok(source) => source,
                Err(_) => return Vec::new(),
            }
        } else {
            study
        };
        let thermal = match self.temperatures_study(study) {
            Some(Ok(source)) => &source.thermal,
            _ => &study.thermal,
        };
        let mut notes = self.simulation_bolt_notes(study);
        notes.extend(crate::simulation::eigen::notes(study));
        notes.extend(crate::simulation::left_out::notes(
            study.kind,
            &study.supports,
            thermal,
        ));
        notes.extend(crate::simulation::aircraft_load::notes(study));
        notes
    }

    /// The plastic bodies of a nonlinear study whose stress–strain curve,
    /// the study's or the material's, looks like one in percent
    /// ([`nonlinear::curve_looks_like_percent`], mitcad#6794), in words.
    fn simulation_curve_notes(&self, study: &SimulationStudy) -> Vec<String> {
        if study.kind != StudyKind::Nonlinear {
            return Vec::new();
        }
        study
            .nonlinear
            .plastic
            .iter()
            .filter_map(|plastic| {
                let body = study.bodies.iter().find(|b| b.body == plastic.body)?;
                let properties = &self.simulation_material(study, body).properties;
                let plastic = plastic.with_material_curve(&properties.stress_strain_curve);
                nonlinear::curve_looks_like_percent(&plastic, properties.youngs_modulus).then(|| {
                    format!(
                        "body {}: the strains of the stress–strain curve look like percent, as the first one is far beyond what its stress gives; give them as fractions (0.002 for 0.2 %)",
                        self.body_name(body.body)
                    )
                })
            })
            .collect()
    }

    /// The bodies the study's safety factor will not cover, their materials
    /// giving no yield strength, when it covers others.
    fn simulation_strength_note(&self, study: &SimulationStudy) -> Option<String> {
        if !matches!(
            study.kind,
            StudyKind::Static | StudyKind::ThermalStress | StudyKind::Nonlinear
        ) {
            return None;
        }
        let without: Vec<String> = study
            .bodies
            .iter()
            .filter(|body| {
                let material = self.simulation_material(study, body);
                material.properties.yield_strength.is_none()
            })
            .map(|body| self.simulation_body_label(study, body))
            .collect();
        (!without.is_empty() && without.len() < study.bodies.len()).then(|| {
            format!(
                "the safety factor will not cover {}: the material gives no yield strength",
                without.join(", ")
            )
        })
    }

    /// The thermal study a thermal stress study takes its temperatures
    /// from: none when it takes one temperature (or is of another kind),
    /// else the study or why it cannot be used.
    fn temperatures_study(
        &self,
        study: &SimulationStudy,
    ) -> Option<Result<&SimulationStudy, String>> {
        if study.kind != StudyKind::ThermalStress {
            return None;
        }
        let source = study.temperatures.as_ref()?.study.as_ref()?;
        Some(match self.simulation_study(source) {
            Ok(found) if found.kind == StudyKind::Thermal => Ok(found),
            Ok(_) => Err(format!("{source} is not a thermal study")),
            Err(_) => Err(format!(
                "there is no thermal study {source} to take the temperatures from"
            )),
        })
    }

    /// What a body's materials lack for the study's heat (mitcad#3277): a
    /// thermal study's conductivity, a thermal stress study's expansion
    /// and its temperatures' study's conductivity.
    fn thermal_material_problems(&self, study: &SimulationStudy, body: &StudyBody) -> Vec<String> {
        let mut problems = Vec::new();
        match study.kind {
            StudyKind::Thermal => {
                let material = thermal_material(self.simulation_material(study, body));
                if let Err(e) = material.required_conductivity() {
                    problems.push(e.to_string());
                }
                problems.extend(self.heat_capacity_problem(study, body));
            }
            StudyKind::ThermalStress => {
                if let Err(e) = expansion_of(self.simulation_material(study, body)) {
                    problems.push(e);
                }
                if let Some(Ok(source)) = self.temperatures_study(study) {
                    let material = thermal_material(self.simulation_material(source, body));
                    if let Err(e) = material.required_conductivity() {
                        problems.push(e.to_string());
                    }
                    problems.extend(self.heat_capacity_problem(source, body));
                }
            }
            _ => {}
        }
        problems
    }

    /// What a thermal or thermal stress study's solve takes besides its
    /// meshed bodies (mitcad#3277); none for the other kinds. A thermal
    /// stress study whose temperatures' study is gone takes no conditions
    /// (its check says so).
    pub fn simulation_thermal_inputs(&self, study: &SimulationStudy) -> Option<ThermalInputs> {
        if !matches!(study.kind, StudyKind::Thermal | StudyKind::ThermalStress) {
            return None;
        }
        let source = match self.temperatures_study(study) {
            Some(Ok(source)) => source,
            _ => study,
        };
        let uniform = study
            .temperatures
            .as_ref()
            .is_some_and(|t| t.uniform.is_some());
        Some(ThermalInputs {
            bodies: study.bodies.iter().map(|b| b.body).collect(),
            materials: study
                .bodies
                .iter()
                .map(|b| thermal_material(self.simulation_material(source, b)))
                .collect(),
            expansion: study
                .bodies
                .iter()
                .map(|b| expansion_of(self.simulation_material(study, b)).ok())
                .collect(),
            conditions: if uniform {
                Vec::new()
            } else {
                source.thermal.clone()
            },
            // The heat crosses the contacts of the study whose conditions
            // it solves (mitcad#3332).
            contacts: if uniform {
                Vec::new()
            } else {
                source.contacts.clone()
            },
            contact_tolerance: source.contact_tolerance,
            transient: if uniform {
                None
            } else {
                self.over_time_inputs(study, source)
            },
        })
    }

    /// The key of a study's results with the design as it is now.
    pub fn simulation_key(&self, name: &str) -> Result<String, ModelError> {
        let study = self.simulation_study(name)?;
        // A propeller study's results follow its own values and its bodies
        // only (mitcad#6074).
        if study.kind == StudyKind::Propeller {
            return Ok(self.propeller_study_key(study));
        }
        // mitcad#8139.
        if study.kind == StudyKind::WindTurbine {
            return Ok(self.wind_turbine_study_key(study));
        }
        // mitcad#8138.
        if study.kind == StudyKind::Fan {
            return Ok(self.fan_study_key(study));
        }
        if study.kind == StudyKind::Airflow {
            return Ok(self.airflow_results_key(study));
        }
        // mitcad#6075.
        if study.kind == StudyKind::Pump {
            return Ok(self.pump_study_key(study));
        }
        // An aerodynamics study's follow its bodies' densities too
        // (mitcad#6073).
        if study.kind == StudyKind::Aerodynamics {
            return Ok(self.aerodynamics_study_key(study));
        }
        // A fatigue study's follow its static study's (mitcad#6150).
        if study.kind == StudyKind::Fatigue {
            return self.fatigue_study_key(study);
        }
        // A cooling study's follow its bodies' conductivities too
        // (mitcad#6431).
        if study.kind == StudyKind::Cooling {
            return Ok(self.cooling_results_key(study));
        }
        // A loudspeaker study's follow its drivers' data too (mitcad#7998).
        if study.kind == StudyKind::Loudspeaker {
            return Ok(self.loudspeaker_study_key(study));
        }
        let bodies: Vec<KeyBody> = study
            .bodies
            .iter()
            .map(|body| KeyBody {
                body: body.body,
                version: self.body_version(body.body).unwrap_or(0),
                material: solver_material(self.simulation_material(study, body)),
            })
            .collect();
        // The plastic bodies' laws from their materials (mitcad#3354). The
        // key leaves out what is not solved, the name too (mitcad#7419).
        let with_laws = self.simulation_study_with_laws(study);
        let base = results_key(&with_laws, &bodies);
        // Its bodies' rubber laws (mitcad#6434).
        let base = study_rubber::rubber_key(&base, &with_laws.nonlinear.rubber);
        // Where its loads' areas and liquids are in the design
        // (mitcad#6151).
        let base = crate::simulation::conditions::conditions_key(&base, &with_laws);
        // Where the bodies are in the design (mitcad#3883): an occurrence
        // moved makes the results out of date.
        let base = placements_key(&base, &self.simulation_body_placements(&study.bodies));
        // Bolts (mitcad#3278): the sections found and the connectors'
        // moduli.
        let base = bolts_key(&base, &self.resolve_simulation_bolts(study).0);
        // A topology study's obstacles (mitcad#3281).
        let base = topology_key(&base, &self.topology_obstacle_versions(study));
        // Beams' joints from BUILD and shells' sheet metal mid-surfaces
        // (mitcad#4809).
        let base = if study.idealisations.is_empty() {
            base
        } else {
            crate::simulation::cache::structural_key(
                &base,
                &self.simulation_build_joints(study),
                &self.simulation_sheet_mid_surfaces(study),
            )
        };
        // The propeller studies whose loads it carries (mitcad#6074).
        let base = propeller_loads_key(&base, &self.propeller_load_keys(study));
        // The aircraft studies likewise (mitcad#8144).
        let base = aircraft_loads_key(&base, &self.aircraft_load_keys(study));
        // A print strength study's results also follow its print values and
        // its bodies' printed materials (mitcad#5986).
        if let Some(inputs) = self.simulation_printed_inputs(study) {
            return Ok(crate::simulation::printed::printed_key(&base, &inputs));
        }
        // A thermal or thermal stress study's results also follow the
        // conductivities, the expansions and its temperatures' study.
        let Some(inputs) = self.simulation_thermal_inputs(study) else {
            return Ok(base);
        };
        let source = match self.temperatures_study(study) {
            Some(Ok(source)) => Some(self.simulation_key(&source.name)?),
            _ => None,
        };
        let key = thermal_key(&base, &inputs, source.as_deref());
        // Over time (mitcad#6152): the heat capacities, and the study it
        // starts from. A thermal stress study's follow its temperatures'
        // study's key, which holds them.
        let Some(transient) = inputs
            .transient
            .as_ref()
            .filter(|_| study.kind == StudyKind::Thermal)
        else {
            return Ok(key);
        };
        let start = match self.starting_study(study) {
            Some(Ok(start)) => Some(self.simulation_key(&start.name)?),
            _ => None,
        };
        Ok(over_time_key(&key, transient, start.as_deref()))
    }

    /// The last results of a study in this session, current or not.
    pub fn simulation_results(&self, name: &str) -> Option<Arc<StoredResults>> {
        let study = self.simulation_study(name).ok()?;
        self.side_cache::<SimulationResults>()
            .get(study.identity.id())
    }

    /// The load steps kept so far of a nonlinear study that is being solved
    /// (mitcad#6969): results that reach only so far. None before the first
    /// step and once the solve is done.
    pub fn live_simulation_results(&self, name: &str) -> Option<Arc<StoredResults>> {
        let study = self.simulation_study(name).ok()?;
        self.side_cache::<SimulationResults>()
            .live(study.identity.id())
    }

    /// The results folder a study's results may be read from without a
    /// solve: none for a study added in this session that has had no results
    /// (`had` false) yet (mitcad#7414). It starts unsolved, also when the
    /// folder has results of the same inputs, of a study deleted since or of
    /// the one it was copied from; its solve takes those.
    pub(super) fn readable_results<'a>(
        study: &SimulationStudy,
        had: bool,
        folder: Option<&'a ResultsFolder>,
    ) -> Option<&'a ResultsFolder> {
        folder.filter(|_| had || !study.identity.is_added())
    }

    /// A study's current results: from this session, else from `folder`
    /// (then kept in the session); None when neither has them, and for a
    /// study added in this session before its first solve (mitcad#7414).
    pub fn current_simulation_results(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<Option<Arc<StoredResults>>, ModelError> {
        let study = self.simulation_study(name)?;
        let had = self.simulation_results(name).is_some();
        self.solved_simulation_results(name, Self::readable_results(study, had, folder))
    }

    /// The same for the study's solve, which reads `folder` for any study.
    fn solved_simulation_results(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<Option<Arc<StoredResults>>, ModelError> {
        let study = self.simulation_study(name)?;
        let key = self.simulation_key(name)?;
        if let Some(results) = self.simulation_results(name).filter(|r| r.key == key) {
            return Ok(Some(results));
        }
        let Some(folder) = folder else {
            return Ok(None);
        };
        let read = folder
            .read(&key)
            .map_err(|e| invalid(format!("{name}: the results cache cannot be read: {e}")))?;
        Ok(read.map(|results| {
            let results = Arc::new(results);
            self.side_cache::<SimulationResults>()
                .put(study.identity.id(), Arc::clone(&results));
            results
        }))
    }

    /// Solves a study: its current results when the session or `folder`
    /// has them, else the bodies meshed and the problem solved, the
    /// results kept in the session and written to `folder`. Refused in
    /// words while the study's check finds problems.
    pub fn solve_simulation_study(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
        control: &Control,
    ) -> Result<SolveReport, ModelError> {
        match self.prepare_simulation_solve(name, folder)? {
            PreparedSimulation::Current(report) => Ok(report),
            PreparedSimulation::Job(job) => job.run_with(control).map_err(invalid),
        }
    }

    /// What solving a study needs from the document, taken on its thread:
    /// the check (refused in words while it finds problems), the current
    /// results when the session or `folder` has them, else the bodies
    /// meshed into a job that solves on any thread ([`SimulationSolveJob`]).
    pub fn prepare_simulation_solve(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<PreparedSimulation, ModelError> {
        // mitcad#6074: `prepare_propeller_solve` prepares one.
        if self.simulation_study(name)?.kind == StudyKind::Propeller {
            return Err(invalid(format!(
                "{name} is a propeller study: it is calculated without a mesh"
            )));
        }
        // mitcad#8139: `prepare_wind_turbine_solve` prepares one.
        if self.simulation_study(name)?.kind == StudyKind::WindTurbine {
            return Err(invalid(format!(
                "{name} is a wind turbine study: it is calculated without a mesh"
            )));
        }
        // mitcad#8138: `prepare_fan_solve` prepares one.
        if self.simulation_study(name)?.kind == StudyKind::Fan {
            return Err(invalid(format!(
                "{name} is a fan study: it is calculated without a mesh"
            )));
        }
        // An airflow study has its own job and results (mitcad#6076,
        // `Document::prepare_airflow_solve`).
        if self.simulation_study(name)?.kind == StudyKind::Airflow {
            return Err(invalid(format!(
                "{name} is an external flow study, which has no finite element results"
            )));
        }
        // mitcad#6431: `prepare_cooling_solve` prepares one.
        if self.simulation_study(name)?.kind == StudyKind::Cooling {
            return Err(invalid(format!(
                "{name} is a cooling study, which has no finite element results"
            )));
        }
        // mitcad#7998: `prepare_loudspeaker_solve` prepares one.
        if self.simulation_study(name)?.kind == StudyKind::Loudspeaker {
            return Err(invalid(format!(
                "{name} is a loudspeaker study, which has a solve of its own"
            )));
        }
        // mitcad#6075: `prepare_pump_solve` prepares one.
        if self.simulation_study(name)?.kind == StudyKind::Pump {
            return Err(invalid(format!(
                "{name} is a pump study: it is calculated without a mesh"
            )));
        }
        // mitcad#6073: `prepare_aerodynamics_solve` prepares one.
        if self.simulation_study(name)?.kind == StudyKind::Aerodynamics {
            return Err(invalid(format!(
                "{name} is an aircraft study: it is calculated without a mesh"
            )));
        }
        // mitcad#6150: `prepare_fatigue_solve` prepares one.
        if self.simulation_study(name)?.kind == StudyKind::Fatigue {
            return Err(invalid(format!(
                "{name} is a fatigue study: it is calculated from its static study's results"
            )));
        }
        let problems = self.simulation_check(name)?;
        if !problems.is_empty() {
            return Err(invalid(format!(
                "{name} cannot be solved: {}",
                problems.join("; ")
            )));
        }
        // A topology optimisation that was stopped is current but solved
        // again on Solve (mitcad#3281), and so are an infill optimisation
        // (mitcad#6068) and a thermal study over time (mitcad#6152).
        if let Some(results) = self
            .solved_simulation_results(name, folder)?
            .filter(|r| !topology_stopped(r) && !infill_stopped(r) && !over_time_stopped(r))
        {
            return Ok(PreparedSimulation::Current(SolveReport {
                results,
                from_cache: true,
                file: None,
            }));
        }
        let study = self.simulation_study(name)?;
        let key = self.simulation_key(name)?;
        // The study as it is solved: coordinate systems, materials' laws,
        // areas and liquids in the design.
        let mut placed = self.simulation_study_with_laws(study).into_owned();
        self.fill_area_faces(&mut placed);
        // Each body's shape in the design, placed as its occurrence places
        // it (mitcad#3883); its surface is read (mitcad#6426) and meshed in
        // the job, every body on its own (mitcad#2630). A body whose surface
        // cannot be had is refused there, in words, after the others are
        // meshed. The results name each placement of a body placed more than
        // once (mitcad#3896).
        let gone = self.gone_simulation_bodies(study);
        if !gone.is_empty() {
            return Err(invalid(gone.join("; ")));
        }
        // Finer on the loads' areas (mitcad#6151).
        let areas = Arc::new(placed.clone());
        let bodies: Vec<JobBody> = study
            .bodies
            .iter()
            .map(|body| {
                let material = solver_material(self.simulation_material(study, body));
                self.job_body(study, body, material, Some(&areas))
            })
            .collect();
        let thermal = self.simulation_thermal_inputs(study);
        // A topology study's obstacles (mitcad#3281).
        let (topology, obstacles) = self.topology_inputs(study)?;
        // The bolts resolved on the design (mitcad#3278), the plastic bodies
        // with their materials' laws (mitcad#3354).
        let (resolved, _) = self.resolve_simulation_bolts(&placed);
        // Beams' joints from BUILD, shells' sheet metal mid-surfaces
        // (mitcad#4809).
        let (joints, sheets) = if study.idealisations.is_empty() {
            (Vec::new(), Vec::new())
        } else {
            (
                self.simulation_build_joints(study),
                self.simulation_sheet_mid_surfaces(study),
            )
        };
        Ok(PreparedSimulation::Job(Box::new(
            SimulationSolveJob::with_bodies(
                resolved,
                key,
                bodies,
                folder.cloned(),
                self.side_cache::<SimulationResults>(),
            )
            .with_thermal(thermal)
            .with_topology(topology)
            .with_obstacles(obstacles)
            .with_structural(joints, sheets)
            .with_printed(self.simulation_printed_inputs(study))
            .with_propellers(self.propeller_load_sources(study, folder)?)
            .with_aircraft(self.aircraft_load_sources(study, folder)?),
        )))
    }
}

/// Whether results are a topology optimisation stopped by the user
/// (mitcad#3281).
pub fn topology_stopped(results: &StoredResults) -> bool {
    results
        .topology
        .as_ref()
        .is_some_and(|t| t.status == mitcad_fea::TopologyStatus::Stopped)
}

/// A body of a solve job: meshed already, to be meshed in the job (its
/// surface read there too, or given), or refused before meshing (in words).
pub enum JobBody {
    Meshed(Box<BodyInput>),
    ToMesh {
        name: String,
        material: mitcad_fea::Material,
        body: Box<AnalysisBody>,
        /// Its mesh when it was made before with the same shape, place and
        /// sizes (mitcad#6149): used as it is instead of meshing it again.
        kept: Option<Arc<(BodyMesh, MeshInfo)>>,
    },
    /// Its surface comes from the kernel in the job, before anything is
    /// meshed (mitcad#6426); then it is one to mesh.
    ToRead {
        name: String,
        material: mitcad_fea::Material,
        read: JobReading<AnalysisBody>,
        kept: Option<Arc<(BodyMesh, MeshInfo)>>,
    },
    Refused {
        name: String,
        why: String,
    },
}

/// A study prepared for solving: its current results, or the job that
/// solves it.
pub enum PreparedSimulation {
    Current(SolveReport),
    Job(Box<SimulationSolveJob>),
}

/// How long the results of a study stopped by the user may take to be
/// written: a cancel ends within two seconds (mitcad#6426).
const STOPPED_WRITE: std::time::Duration = std::time::Duration::from_secs(1);

/// A study's solve with everything it needs from the document (mitcad#1335,
/// section 5: solving never blocks modelling): run on any thread, it
/// reports its stage and progress, stops soon after `cancel`, and puts its
/// results into the document's session results and the results folder.
/// An edit of the document meanwhile changes the study's key, so the
/// results it brings are out of date when they arrive.
pub struct SimulationSolveJob {
    study: SimulationStudy,
    key: String,
    bodies: Mutex<Option<Vec<JobBody>>>,
    folder: Option<ResultsFolder>,
    results: Arc<SimulationResults>,
    cancel: AtomicBool,
    /// Stops the kernel's reading of the bodies.
    monitor: Arc<RecomputeMonitor>,
    meshing: Meshing,
    progress: Mutex<(Option<Stage>, f64)>,
    /// A thermal or thermal stress study's thermal inputs (mitcad#3277).
    thermal: Option<ThermalInputs>,
    /// A topology study's obstacles (mitcad#3281), and what reads their
    /// surfaces when they are not among them.
    topology: Option<TopologyInputs>,
    obstacles: Option<JobReading<Vec<Surface>>>,
    /// A running topology optimisation's design so far.
    topology_live: Mutex<Option<TopologyLive>>,
    /// Whether the solver may use the GPU (the user's preference,
    /// mitcad#3282; allowed unless turned off).
    gpu: bool,
    /// A study with beams or shells: the joints of BUILD between its
    /// bodies and each body's sheet metal mid-surface (mitcad#4809).
    joints: Vec<structural::StudyJoint>,
    sheets: Vec<Option<structural::SheetMidSurface>>,
    /// A print strength study's layout and printed materials (mitcad#5986).
    printed: Option<PrintedInputs>,
    /// How far a running infill optimisation is (mitcad#6068).
    infill_live: Mutex<Option<InfillProgress>>,
    /// The propeller studies its loads name (mitcad#6074).
    propellers: Vec<PropellerLoadSource>,
    /// The aircraft studies its loads name, and those loads once they are
    /// worked out (mitcad#8144).
    aircraft: AircraftLoadSources,
    air: Mutex<Vec<AirLoad>>,
    /// Where the analysis' own loop is, and a nonlinear one's increments
    /// that have ended (mitcad#6789).
    loop_live: Mutex<Option<LoopProgress>>,
    increments: Mutex<Vec<IncrementEnd>>,
    /// A nonlinear one's kept load steps while it runs (mitcad#6969).
    live_steps: Mutex<Option<Arc<LiveSteps>>>,
    /// What is known of the systems solved so far (mitcad#7364).
    systems: Mutex<Vec<SystemNote>>,
}

impl SimulationSolveJob {
    /// A job of bodies meshed already.
    pub fn new(
        study: SimulationStudy,
        key: String,
        inputs: Vec<BodyInput>,
        folder: Option<ResultsFolder>,
        results: Arc<SimulationResults>,
    ) -> Self {
        let bodies = inputs
            .into_iter()
            .map(|input| JobBody::Meshed(Box::new(input)))
            .collect();
        Self::with_bodies(study, key, bodies, folder, results)
    }

    /// A job that meshes the bodies that are not meshed yet first.
    pub fn with_bodies(
        study: SimulationStudy,
        key: String,
        bodies: Vec<JobBody>,
        folder: Option<ResultsFolder>,
        results: Arc<SimulationResults>,
    ) -> Self {
        Self {
            study,
            key,
            bodies: Mutex::new(Some(bodies)),
            folder,
            results,
            cancel: AtomicBool::new(false),
            monitor: Arc::new(RecomputeMonitor::new()),
            meshing: Meshing::new(),
            progress: Mutex::new((None, 0.0)),
            thermal: None,
            topology: None,
            obstacles: None,
            topology_live: Mutex::new(None),
            gpu: true,
            joints: Vec::new(),
            sheets: Vec::new(),
            printed: None,
            infill_live: Mutex::new(None),
            propellers: Vec::new(),
            aircraft: AircraftLoadSources::default(),
            air: Mutex::new(Vec::new()),
            loop_live: Mutex::new(None),
            increments: Mutex::new(Vec::new()),
            live_steps: Mutex::new(None),
            systems: Mutex::new(Vec::new()),
        }
    }

    /// What is known so far of the systems solved, in order, each once
    /// (mitcad#7364): their mesh, method, memory and device, for the log.
    pub fn systems(&self) -> Vec<SystemNote> {
        lock(&self.systems).clone()
    }

    /// Where a nonlinear, contact or radiation solve is in its own loop:
    /// the step and the iteration (mitcad#6789). None before the loop,
    /// after a contact or radiation one, and for another solve.
    pub fn loop_progress(&self) -> Option<LoopProgress> {
        lock(&self.loop_live).clone()
    }

    /// How many load steps a nonlinear solve that runs has kept, and the
    /// load factor of the last one (mitcad#6969): what
    /// [`SimulationResults::live`] shows.
    pub fn steps_kept(&self) -> Option<(usize, f64)> {
        lock(&self.live_steps).as_ref()?.reached()
    }

    /// How many increments of a nonlinear solve have ended.
    pub fn increment_count(&self) -> usize {
        lock(&self.increments).len()
    }

    /// A nonlinear solve's increments that have ended, in order, without
    /// the first `from` (mitcad#6789).
    pub fn increments(&self, from: usize) -> Vec<IncrementEnd> {
        lock(&self.increments)
            .get(from..)
            .unwrap_or_default()
            .to_vec()
    }

    /// The job of a study whose loads name propeller studies: those not
    /// solved are solved first (mitcad#6074).
    pub fn with_propellers(mut self, propellers: Vec<PropellerLoadSource>) -> Self {
        self.propellers = propellers;
        self
    }

    /// The job of a study whose loads name aircraft studies, solved first
    /// likewise (mitcad#8144).
    pub fn with_aircraft(mut self, aircraft: AircraftLoadSources) -> Self {
        self.aircraft = aircraft;
        self
    }

    /// How far a running infill optimisation is after its last iteration
    /// (none before the first or for another study, mitcad#6068).
    pub fn infill_live(&self) -> Option<InfillProgress> {
        lock(&self.infill_live).clone()
    }

    /// The job of a print strength study: its layout and its bodies'
    /// printed materials (mitcad#5986).
    pub fn with_printed(mut self, printed: Option<PrintedInputs>) -> Self {
        self.printed = printed;
        self
    }

    /// The job of a study with beams or shells (mitcad#4809): the joints of
    /// BUILD between its bodies and its bodies' sheet metal mid-surfaces
    /// (in the study's order).
    pub fn with_structural(
        mut self,
        joints: Vec<structural::StudyJoint>,
        sheets: Vec<Option<structural::SheetMidSurface>>,
    ) -> Self {
        self.joints = joints;
        self.sheets = sheets;
        self
    }

    /// The job of a topology study: its obstacles (mitcad#3281).
    pub fn with_topology(mut self, topology: Option<TopologyInputs>) -> Self {
        self.topology = topology;
        self
    }

    /// The job of a topology study whose obstacles' surfaces it reads
    /// itself (mitcad#6426).
    pub(super) fn with_obstacles(mut self, read: Option<JobReading<Vec<Surface>>>) -> Self {
        self.obstacles = read;
        self
    }

    /// A running topology optimisation's design after its last iteration
    /// (none before the first or for another kind of study).
    pub fn topology_live(&self) -> Option<TopologyLive> {
        lock(&self.topology_live).clone()
    }

    /// Whether the solver may use the GPU (mitcad#3282): the user's
    /// preference; the solver still keeps small models and the direct
    /// solver on the CPU.
    pub fn set_gpu(&mut self, allowed: bool) {
        self.gpu = allowed;
    }

    /// The job of a thermal or thermal stress study: what it solves besides
    /// the meshed bodies (mitcad#3277).
    pub fn with_thermal(mut self, thermal: Option<ThermalInputs>) -> Self {
        self.thermal = thermal;
        self
    }

    /// The study's name.
    pub fn study(&self) -> &str {
        &self.study.name
    }

    /// Asks the job to stop: it ends with "the analysis was canceled"
    /// soon after (within a second, the solver's loops check it).
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.monitor.cancel();
        self.meshing.cancel();
        for source in &self.propellers {
            source.cancel();
        }
        self.aircraft.cancel();
    }

    /// The stage it is in (none before it starts) and the stage's fraction
    /// done.
    pub fn progress(&self) -> (Option<Stage>, f64) {
        *lock(&self.progress)
    }

    /// In the stage [`Stage::Mesh`]: the bodies done, and what the mesher is
    /// doing to the one under way (mitcad#6747).
    pub fn meshing(&self) -> MeshingProgress {
        self.meshing.progress()
    }

    /// Solves; once (a second run is refused).
    pub fn run(&self) -> Result<SolveReport, String> {
        self.run_with(&Control::none())
    }

    fn run_with(&self, outer: &Control) -> Result<SolveReport, String> {
        let name = self.study.name.clone();
        let bodies = lock(&self.bodies)
            .take()
            .ok_or_else(|| format!("{name}: this solve has run already"))?;
        let times = StageTimes::from_environment();
        let report = |stage: Stage, fraction: f64| {
            times.reached(stage, fraction);
            *lock(&self.progress) = (Some(stage), fraction);
            outer.report(stage, fraction);
        };
        let control = Control::none()
            .with_cancel(&self.cancel)
            .with_progress(&report)
            .with_gpu(self.gpu && outer.gpu_allowed());
        let control = match times.direct() {
            Some(direct) => control.with_direct_times(direct),
            None => control,
        };
        let noted = |note: SystemNote| {
            let mut systems = lock(&self.systems);
            if !systems.contains(&note) {
                systems.push(note);
            }
        };
        let control = control.with_notes(&noted);
        // The step and iteration of a solve with a loop of its own
        // (mitcad#6789); a topology or an infill study tells its own.
        let told = |progress: LoopProgress| {
            outer.report_loop(progress.clone());
            match progress {
                LoopProgress::Increment(ended) => {
                    times.increment(&ended);
                    lock(&self.increments).push(ended);
                }
                LoopProgress::Done => *lock(&self.loop_live) = None,
                live => *lock(&self.loop_live) = Some(live),
            }
        };
        let control = match self.study.kind {
            StudyKind::Nonlinear
            | StudyKind::Static
            | StudyKind::Thermal
            | StudyKind::ThermalStress => control.with_loops(&told),
            _ => control,
        };
        // The caller's own cancel flag too.
        outer.check().map_err(|e| format!("{name}: {e}"))?;
        // Beams and shells (mitcad#3280): their bodies read from their
        // surfaces, the solid ones meshed.
        if !self.study.idealisations.is_empty() && self.thermal.is_none() {
            let bodies = self
                .read_bodies(bodies, &report, outer)
                .map_err(|e| format!("{name}: {e}"))?;
            return self.run_structural(bodies, &report, outer, &control);
        }
        // The loads of propeller studies (mitcad#6074).
        let study = if self.propellers.is_empty() {
            Cow::Borrowed(&self.study)
        } else {
            Cow::Owned(
                PropellerLoadSource::apply(&self.study, &self.propellers, &self.cancel)
                    .map_err(|e| format!("{name}: {e}"))?,
            )
        };
        // And those of aircraft studies (mitcad#8144).
        let study = if self.aircraft.is_empty() {
            study
        } else {
            let (applied, air) = self
                .aircraft
                .apply(&study, &self.cancel)
                .map_err(|e| format!("{name}: {e}"))?;
            *lock(&self.air) = air;
            Cow::Owned(applied)
        };
        let study: &SimulationStudy = &study;
        let bodies = self
            .read_bodies(bodies, &report, outer)
            .map_err(|e| format!("{name}: {e}"))?;
        let mut topology = self.topology.clone().unwrap_or_default();
        if let Some(read) = &self.obstacles {
            topology.obstacles = read(&self.monitor).map_err(|e| format!("{name}: {e}"))?;
        }
        // A static or thermal stress study with mesh convergence
        // (mitcad#3330) meshes its bodies again from their surfaces: kept
        // before the first meshing.
        let convergence = match (&study.convergence, &self.thermal, study.kind) {
            (Some(convergence), None, StudyKind::Static)
            | (Some(convergence), Some(_), StudyKind::ThermalStress) => {
                let mut again = Vec::with_capacity(bodies.len());
                for body in &bodies {
                    match body {
                        JobBody::ToMesh {
                            name: body_name,
                            material,
                            body,
                            ..
                        } => again.push(ConvergingBody {
                            name: body_name.clone(),
                            material: material.clone(),
                            body: body.as_ref().clone(),
                        }),
                        JobBody::Meshed(input) => {
                            return Err(format!(
                                "{name}: mesh convergence needs the geometry of body {} to mesh it again",
                                input.name
                            ));
                        }
                        // Named with its reason by the meshing below; none
                        // is left to read here.
                        JobBody::Refused { .. } | JobBody::ToRead { .. } => {}
                    }
                }
                Some((*convergence, again))
            }
            _ => None,
        };
        let (inputs, infos) = self
            .mesh(bodies, &report, outer)
            .map_err(|e| format!("{name}: {e}"))?;
        if let Some((convergence, again)) = convergence {
            let results = solve_converging(
                study,
                &convergence,
                self.key.clone(),
                inputs,
                infos,
                again,
                self.thermal.as_ref(),
                &control,
                &self.meshing,
            )
            .map_err(|e| format!("{name}: {e}"))?;
            return self.keep(results, outer);
        }
        let mesh_info = if infos.is_empty() {
            String::new()
        } else {
            mesh_info_json(&infos).to_string()
        };
        // A topology study (mitcad#3281): its design shown as it goes; a
        // cancel keeps the design analysed last.
        if study.kind == StudyKind::Topology {
            let results = solve_topology(
                study,
                self.key.clone(),
                inputs,
                mesh_info,
                &topology,
                &control,
                self.meshing.control(),
                &self.topology_live,
            )
            .map_err(|e| format!("{name}: {e}"))?;
            return self.keep(results, outer);
        }
        // A print strength study (mitcad#5986): each element's material from
        // the print.
        if study.kind == StudyKind::PrintStrength {
            let printed = self.printed.as_ref().ok_or_else(|| {
                format!("{name}: the print values or a material value are missing")
            })?;
            let results = solve_printed(
                study,
                self.key.clone(),
                inputs,
                mesh_info,
                printed,
                &control,
                &self.infill_live,
            )
            .map_err(|e| format!("{name}: {e}"))?;
            return self.keep(results, outer);
        }
        let results = match &self.thermal {
            Some(thermal) => solve_thermal_meshed(
                study,
                self.key.clone(),
                inputs,
                mesh_info,
                thermal,
                &control,
            ),
            // Its kept steps shown while it runs (mitcad#6969).
            None if study.kind == StudyKind::Nonlinear => {
                self.solve_steps(study, inputs, mesh_info, &control)
            }
            None => solve_meshed(study, self.key.clone(), inputs, mesh_info, &control),
        }
        .map_err(|e| format!("{name}: {e}"))?;
        self.keep(results, outer)
    }

    /// [`solve_meshed`] of a nonlinear study, its load steps to be seen as
    /// they are kept (mitcad#6969).
    fn solve_steps(
        &self,
        study: &SimulationStudy,
        inputs: Vec<BodyInput>,
        mesh_info: String,
        control: &Control,
    ) -> Result<StoredResults, String> {
        let steps = Arc::new(LiveSteps::new(
            self.key.clone(),
            inputs.iter().map(|body| body.name.clone()).collect(),
            StudyBodies {
                solids: self.study.bodies.clone(),
                ..StudyBodies::default()
            },
            mesh_info.clone(),
        ));
        let _shown = self.results.show_live(self.study.identity.id(), &steps);
        *lock(&self.live_steps) = Some(Arc::clone(&steps));
        solve_meshed(
            study,
            self.key.clone(),
            inputs,
            mesh_info,
            &control.with_steps(&*steps),
        )
    }

    /// Keeps solved results: in the results folder, if any, and in the
    /// session. A cancel stops it too (mitcad#6426), with the earlier
    /// results kept. What a stopped study keeps (its cancel has come
    /// already) is written if that takes no longer than [`STOPPED_WRITE`],
    /// else it is in the session only.
    fn keep(&self, mut results: StoredResults, outer: &Control) -> Result<SolveReport, String> {
        let name = &self.study.name;
        let partial =
            topology_stopped(&results) || infill_stopped(&results) || over_time_stopped(&results);
        let start = std::time::Instant::now();
        let stop = || {
            if partial {
                start.elapsed() > STOPPED_WRITE
            } else {
                self.cancel.load(Ordering::Relaxed) || outer.check().is_err()
            }
        };
        let refusal = || format!("{name}: {}", cancelled());
        if stop() {
            return Err(refusal());
        }
        // A study of solids only has the study's bodies in its order; one
        // with beams or shells has named its own.
        if StudyBodies::of(&results).is_none() {
            StudyBodies {
                solids: self.study.bodies.clone(),
                ..StudyBodies::default()
            }
            .write(&mut results);
        }
        AirLoad::write(&lock(&self.air), &mut results);
        let file = match &self.folder {
            Some(folder) => {
                let file = folder
                    .write_until(&results, &stop)
                    .map_err(|e| format!("{name}: the results cannot be cached: {e}"))?;
                if file.is_none() && !partial {
                    return Err(refusal());
                }
                file
            }
            None => None,
        };
        let results = Arc::new(results);
        self.results
            .put(self.study.identity.id(), Arc::clone(&results));
        Ok(SolveReport {
            results,
            from_cache: false,
            file,
        })
    }
}

impl SimulationSolveJob {
    /// A study with beams or shells (mitcad#3280): the beam and shell
    /// bodies from their surfaces (a shell whose mid-surface cannot be
    /// found stays solid, and the results say why), the others meshed, all
    /// solved as one mixed model.
    fn run_structural(
        &self,
        bodies: Vec<JobBody>,
        report: &dyn Fn(Stage, f64),
        outer: &Control,
        control: &Control,
    ) -> Result<SolveReport, String> {
        let name = self.study.name.clone();
        let mut solids = Vec::new();
        let mut idealised = Vec::new();
        let mut notes = Vec::new();
        // Where each study body went (mitcad#4809): among the idealised
        // bodies or among the solid ones.
        let mut placed: Vec<structural::JointOther> = Vec::with_capacity(bodies.len());
        for (index, (body, study_body)) in bodies.into_iter().zip(&self.study.bodies).enumerate() {
            let sheet = self.sheets.get(index).cloned().flatten();
            match (
                body,
                structural::idealisation_of(&self.study, study_body.body),
            ) {
                (
                    JobBody::ToMesh {
                        name: body_name,
                        material,
                        body,
                        kept,
                    },
                    Some(kind),
                ) => match structural::stays_solid(&body, kind, sheet.as_ref()) {
                    Some(why) => {
                        notes.push(format!(
                            "body {body_name} stays solid: its mid-surface cannot be found: {why}"
                        ));
                        placed.push(structural::JointOther::Solid(solids.len()));
                        solids.push(JobBody::ToMesh {
                            name: body_name,
                            material,
                            body,
                            kept,
                        });
                    }
                    None => {
                        placed.push(structural::JointOther::Idealised(idealised.len()));
                        idealised.push(IdealisedBody {
                            name: body_name,
                            material,
                            analysis: *body,
                            kind,
                            sheet,
                            joints: Vec::new(),
                        });
                    }
                },
                (JobBody::Meshed(input), Some(_)) => {
                    return Err(format!(
                        "{name}: body {} is meshed already, so it cannot be a beam or a shell",
                        input.name
                    ));
                }
                (other, _) => {
                    placed.push(structural::JointOther::Solid(solids.len()));
                    solids.push(other);
                }
            }
        }
        // The joints of BUILD at a beam (mitcad#4809): at the part the joint
        // places when it is a beam, else at the part it places it on.
        let is_beam = |other: structural::JointOther, idealised: &[IdealisedBody]| match other {
            structural::JointOther::Idealised(k) => {
                matches!(idealised[k].kind, structural::Idealisation::Beam { .. })
            }
            structural::JointOther::Solid(_) => false,
        };
        // Which study body each of the results' is.
        let mut origins = StudyBodies::default();
        for (body, place) in self.study.bodies.iter().zip(&placed) {
            let list = match place {
                structural::JointOther::Solid(_) => &mut origins.solids,
                structural::JointOther::Idealised(_) if is_beam(*place, &idealised) => {
                    &mut origins.members
                }
                structural::JointOther::Idealised(_) => &mut origins.shells,
            };
            list.push(body.clone());
        }
        for joint in &self.joints {
            let (Some(&a), Some(&b)) = (placed.get(joint.bodies[0]), placed.get(joint.bodies[1]))
            else {
                continue;
            };
            let (at, other) = if is_beam(a, &idealised) {
                (a, b)
            } else if is_beam(b, &idealised) {
                (b, a)
            } else {
                continue;
            };
            if let structural::JointOther::Idealised(k) = at {
                idealised[k].joints.push(structural::BodyJoint {
                    name: joint.joint.clone(),
                    other,
                    connection: joint.connection,
                });
            }
        }
        let (inputs, infos) = self
            .mesh(solids, report, outer)
            .map_err(|e| format!("{name}: {e}"))?;
        let mesh_info = if infos.is_empty() {
            String::new()
        } else {
            mesh_info_json(&infos).to_string()
        };
        let mut results = structural::solve_structural(
            &self.study,
            self.key.clone(),
            inputs,
            idealised,
            mesh_info,
            notes,
            control,
        )
        .map_err(|e| format!("{name}: {e}"))?;
        origins.write(&mut results);
        self.keep(results, outer)
    }
}

/// What meshing a job's bodies gives: the bodies ready for the solver and
/// each meshed body's checks.
pub(super) type Meshed = (Vec<BodyInput>, Vec<(String, MeshInfo)>);

impl SimulationSolveJob {
    /// Meshes `bodies` and nothing else (Generate Mesh, mitcad#6149), with
    /// this job's progress and cancel.
    pub(super) fn mesh_only(&self, bodies: Vec<JobBody>) -> Result<Meshed, String> {
        let report = |stage: Stage, fraction: f64| {
            *lock(&self.progress) = (Some(stage), fraction);
        };
        self.mesh(bodies, &report, &Control::none())
    }

    /// The bodies with the surfaces the kernel has yet to give (mitcad#6426)
    /// read, one body after the other: the beginning of [`Stage::Mesh`].
    fn read_bodies(
        &self,
        bodies: Vec<JobBody>,
        report: &dyn Fn(Stage, f64),
        outer: &Control,
    ) -> Result<Vec<JobBody>, String> {
        if bodies.iter().any(|b| matches!(b, JobBody::ToRead { .. })) {
            report(Stage::Mesh, 0.0);
        }
        bodies
            .into_iter()
            .map(|body| {
                outer.check().map_err(|e| e.to_string())?;
                self.read_body(body)
            })
            .collect()
    }

    /// The body with its surface read, or refused in words; any other as it
    /// is. The cancel ends it.
    pub(super) fn read_body(&self, body: JobBody) -> Result<JobBody, String> {
        match body {
            JobBody::ToRead {
                name,
                material,
                read,
                kept,
            } => {
                let analysis = read(&self.monitor);
                if self.monitor.is_cancelled() {
                    return Err(cancelled());
                }
                Ok(match analysis {
                    Ok(analysis) => JobBody::ToMesh {
                        name,
                        material,
                        body: Box::new(analysis),
                        kept,
                    },
                    Err(why) => JobBody::Refused { name, why },
                })
            }
            other => Ok(other),
        }
    }

    /// Meshes the bodies that are not meshed yet, each on its own thread
    /// (as many at a time as the machine has cores), reporting the stage
    /// [`Stage::Mesh`] as they finish. A body that cannot be meshed is
    /// named with the reason in words, after the others are meshed;
    /// cancelling stops every one soon after.
    fn mesh(
        &self,
        bodies: Vec<JobBody>,
        report: &dyn Fn(Stage, f64),
        outer: &Control,
    ) -> Result<Meshed, String> {
        let total = bodies
            .iter()
            .filter(|b| matches!(b, JobBody::ToMesh { kept: None, .. }))
            .count();
        self.meshing.begin(total);
        if total > 0 {
            report(Stage::Mesh, 0.0);
        }
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let mut outcomes: Vec<Option<Result<(BodyMesh, MeshInfo), MeshError>>> =
            Vec::with_capacity(bodies.len());
        outcomes.resize_with(bodies.len(), || None);
        let to_mesh: Vec<(usize, &str, &AnalysisBody)> = bodies
            .iter()
            .enumerate()
            .filter_map(|(i, b)| match b {
                JobBody::ToMesh {
                    name,
                    body,
                    kept: None,
                    ..
                } => Some((i, name.as_str(), body.as_ref())),
                _ => None,
            })
            .collect();
        let mut done = 0;
        for batch in to_mesh.chunks(threads.max(1)) {
            std::thread::scope(|scope| {
                let handles: Vec<_> = batch
                    .iter()
                    .map(|&(i, name, body)| {
                        let meshing = &self.meshing;
                        let control = meshing.start(i, name);
                        // Each body's meshing time in its info (mitcad#5178).
                        (
                            i,
                            scope.spawn(move || {
                                let start = std::time::Instant::now();
                                let meshed = mesh_analysis_body(body, &control);
                                meshing.finish(i);
                                meshed.map(|(mesh, mut info)| {
                                    info.seconds = start.elapsed().as_secs_f64();
                                    (mesh, info)
                                })
                            }),
                        )
                    })
                    .collect();
                for (i, handle) in handles {
                    let outcome = handle.join().unwrap_or_else(|_| {
                        Err(MeshError::Failed(
                            "the mesher stopped unexpectedly".to_owned(),
                        ))
                    });
                    // One that stopped unexpectedly too.
                    self.meshing.finish(i);
                    outcomes[i] = Some(outcome);
                    done += 1;
                    report(Stage::Mesh, done as f64 / total as f64);
                    if outer.check().is_err() {
                        self.meshing.cancel();
                    }
                }
            });
        }
        if self.meshing.is_cancelled() || self.cancel.load(Ordering::Relaxed) {
            return Err(mitcad_fea::FeaError::Cancelled.to_string());
        }
        let mut inputs = Vec::with_capacity(bodies.len());
        let mut infos = Vec::new();
        let mut problems = Vec::new();
        for (body, outcome) in bodies.into_iter().zip(outcomes) {
            match (body, outcome) {
                (JobBody::Meshed(input), _) => inputs.push(*input),
                (JobBody::Refused { name, why }, _) => {
                    problems.push(format!("body {name} cannot be meshed: {why}"));
                }
                // Meshed before (mitcad#6149).
                (
                    JobBody::ToMesh {
                        name,
                        material,
                        kept: Some(kept),
                        ..
                    },
                    _,
                ) => {
                    let (mesh, info) = Arc::unwrap_or_clone(kept);
                    infos.push((name.clone(), info));
                    inputs.push(BodyInput {
                        name,
                        material,
                        mesh,
                    });
                }
                (JobBody::ToMesh { name, material, .. }, Some(Ok((mesh, info)))) => {
                    infos.push((name.clone(), info));
                    inputs.push(BodyInput {
                        name,
                        material,
                        mesh,
                    });
                }
                (JobBody::ToMesh { name, .. }, Some(Err(e))) => {
                    problems.push(format!("body {name} cannot be meshed: {e}"));
                }
                (JobBody::ToMesh { name, .. }, None) | (JobBody::ToRead { name, .. }, _) => {
                    problems.push(format!("body {name} was not meshed"));
                }
            }
        }
        if problems.is_empty() {
            Ok((inputs, infos))
        } else {
            Err(problems.join("; "))
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

// Thermal studies over time (mitcad#6152).
impl<K: Kernel> Document<K> {
    /// The steady thermal study a study over time starts from: none when it
    /// starts from one temperature (or is not over time), else the study or
    /// why it cannot be used.
    fn starting_study(&self, study: &SimulationStudy) -> Option<Result<&SimulationStudy, String>> {
        let source = over_time(study)?.start_study.as_ref()?;
        Some(match self.simulation_study(source) {
            Ok(found) if found.kind != StudyKind::Thermal => {
                Err(format!("{source} is not a thermal study"))
            }
            Ok(found) if found.over_time.is_some() => Err(format!(
                "{source} goes over time itself: the bodies start from a steady thermal study's temperatures"
            )),
            Ok(found) => Ok(found),
            Err(_) => Err(format!("there is no thermal study {source} to start from")),
        })
    }

    /// What keeps a study over time from starting: the study it starts from.
    fn over_time_problems(&self, study: &SimulationStudy) -> Vec<String> {
        match self.starting_study(study) {
            None => Vec::new(),
            Some(Err(why)) => vec![why],
            Some(Ok(source)) => {
                let mut problems = Vec::new();
                if !source.thermal.iter().any(determines_temperature) {
                    problems.push(format!(
                        "the starting study {} has no fixed temperature, convection or radiation",
                        source.name
                    ));
                }
                for body in &study.bodies {
                    let material = thermal_material(self.simulation_material(source, body));
                    if let Err(e) = material.required_conductivity() {
                        problems.push(format!("the starting study {}: {e}", source.name));
                    }
                }
                for condition in &source.thermal {
                    if condition
                        .bodies
                        .iter()
                        .any(|b| !study.bodies.iter().any(|s| s.body == *b))
                    {
                        problems.push(format!(
                            "the starting study {}: {} acts on a body this study does not have",
                            source.name, condition.name
                        ));
                    }
                }
                problems
            }
        }
    }

    /// What a thermal stress study's chosen time lacks.
    fn stress_time_problems(
        &self,
        study: &SimulationStudy,
        source: &SimulationStudy,
    ) -> Vec<String> {
        let mut problems: Vec<String> = self
            .over_time_problems(source)
            .into_iter()
            .map(|why| format!("the temperatures' study {}: {why}", source.name))
            .collect();
        let Some(time) = study.temperatures.as_ref().and_then(|t| t.time) else {
            return problems;
        };
        match over_time(source) {
            None => problems.push(format!(
                "the temperatures' study {} is steady and has no time to choose",
                source.name
            )),
            Some(settings) if time > settings.end => problems.push(format!(
                "the temperatures' time is after the end of {}",
                source.name
            )),
            Some(_) => {}
        }
        problems
    }

    /// What a body's material lacks for its heat capacity in a study over
    /// time.
    fn heat_capacity_problem(&self, study: &SimulationStudy, body: &StudyBody) -> Option<String> {
        over_time(study)?;
        heat_capacity(self.simulation_material(study, body)).err()
    }

    /// What the solve of `source` over time takes on the bodies of `study`
    /// (itself, or a thermal stress study taking its temperatures).
    fn over_time_inputs(
        &self,
        study: &SimulationStudy,
        source: &SimulationStudy,
    ) -> Option<TransientInputs> {
        let settings = over_time(source)?.clone();
        let start = match self.starting_study(source) {
            Some(Ok(start)) => Some(Box::new(ThermalInputs {
                bodies: study.bodies.iter().map(|b| b.body).collect(),
                materials: study
                    .bodies
                    .iter()
                    .map(|b| thermal_material(self.simulation_material(start, b)))
                    .collect(),
                expansion: vec![None; study.bodies.len()],
                conditions: start.thermal.clone(),
                contacts: start.contacts.clone(),
                contact_tolerance: start.contact_tolerance,
                transient: None,
            })),
            _ => None,
        };
        Some(TransientInputs {
            settings,
            capacity: study
                .bodies
                .iter()
                .map(|b| heat_capacity(self.simulation_material(source, b)).ok())
                .collect(),
            start,
            until: study.temperatures.as_ref().and_then(|t| t.time),
        })
    }
}
