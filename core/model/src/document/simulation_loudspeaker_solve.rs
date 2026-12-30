// SPDX-License-Identifier: MIT
//! The longer solves of a loudspeaker study (mitcad#7998): the air and the
//! walls inside, then the sound around the box, as one job of its own that
//! reads the design on copies of its bodies. Each part has a key and a
//! results file of its own, so that a change of what the one does not follow
//! leaves it as it is; the radiation keeps every frequency it has solved and
//! goes on from there after a stop. The crossover is no part of it: every
//! source is solved by itself and the filters are applied at once
//! (`crate::simulation::loudspeaker_results`).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use mitcad_acoustics::radiation::Estimate;
use mitcad_acoustics::{Control, Progress};
use mitcad_tetmesh::MeshControl;
use mitcad_vec3::{self as v3, Vec3};

use super::simulation_job_reading::JobReading;
use super::simulation_loudspeaker::{PlacedShapes, StudyBox, StudyParts, air_input};
use super::{Document, ModelError, PurchasedItem, invalid};
use crate::ids::ComponentUid;
use crate::kernel::Kernel;
use crate::monitor::RecomputeMonitor;
use crate::simulation::cache::ResultsFolder;
use crate::simulation::contacts::merge_found;
use crate::simulation::crossover::CrossoverPart;
use crate::simulation::light_results::SessionResults;
use crate::simulation::loudspeaker::{StudyLoudspeaker, Surroundings, inside_key, outside_key};
use crate::simulation::loudspeaker_box::AirPart;
use crate::simulation::loudspeaker_inside::{InsideInput, InsideResults, solve_inside};
use crate::simulation::loudspeaker_mesh::{
    Geometry, Wanted, air_mesh, outer_surfaces, outline_surfaces, read_geometry, stand_of,
};
use crate::simulation::loudspeaker_outside::{
    OutsideInput, OutsideResults, estimate_outside, listening, solve_outside,
};
use crate::simulation::loudspeaker_response::{StudyDriver, box_setup};
use crate::simulation::loudspeaker_results::{
    Basis, FitOutcome, InsideSound, OutsideSound, SavedCurves, SavedFile, Solves, Whole,
    crossover_parts, fitted_crossover, inside_sound, outside_sound, part_name, saved_files,
};
use crate::simulation::loudspeaker_walls::{DriverMass, SolvedWalls, WallInput, solve_walls};
use crate::simulation::mesher::mesh_analysis_body;
use crate::simulation::problem::{BodyInput, solver_material, solver_memory};
use crate::simulation::study_identity::StudyId;
use crate::simulation::{SimulationStudy, StudyKind};

/// The solves of this session.
pub type InsideSession = SessionResults<InsideResults>;
pub type OutsideSession = SessionResults<OutsideResults>;

/// The radiation is written to its file while it runs this often, so that a
/// long one is not lost with the program.
const WRITE_EVERY: Duration = Duration::from_secs(120);

/// Which response a page or a file is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResponsePage {
    Box,
    Inside,
    Outside,
}

/// What a solve does now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoudspeakerStage {
    /// The box's bodies are read.
    Reading,
    /// The air is divided into elements.
    MeshingAir,
    /// The walls are.
    MeshingWalls,
    /// The walls' modes.
    Walls,
    /// The air with the walls.
    Air,
    /// The outside is divided into elements.
    MeshingOutside,
    /// The sound around the box.
    Radiation,
}

/// How far a solve is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoudspeakerProgress {
    pub stage: LoudspeakerStage,
    /// Of the whole solve, 0 to 1.
    pub fraction: f64,
    /// Seconds to the end of the radiation, while that is solved.
    pub seconds_left: Option<f64>,
    /// The frequency being solved, Hz.
    pub frequency: Option<f64>,
    /// The radiation's frequencies that are solved, and all of them.
    pub solved: usize,
    pub wanted: usize,
}

/// What a solve did.
#[derive(Debug, Clone)]
pub struct LoudspeakerReport {
    pub solves: Solves,
    /// Nothing had to be solved.
    pub from_cache: bool,
    /// It was stopped with a part of the radiation solved.
    pub stopped: bool,
    /// The results files written.
    pub files: Vec<PathBuf>,
}

/// A loudspeaker study prepared for solving.
pub enum PreparedLoudspeaker {
    Current(LoudspeakerReport),
    Job(Box<LoudspeakerSolveJob>),
}

/// What the walls are solved of, taken from the document.
struct WallParts {
    /// The walls alone, with their contacts.
    study: SimulationStudy,
    /// By the study's body: its name, its material and its loss factor.
    bodies: Vec<(String, mitcad_fea::Material, f64)>,
    /// By driver, without the places its frame is held at.
    drivers: Vec<DriverMass>,
}

/// A loudspeaker study's solve with everything it needs from the document:
/// run on any thread.
pub struct LoudspeakerSolveJob {
    study: String,
    id: StudyId,
    values: StudyLoudspeaker,
    drivers: Vec<StudyDriver>,
    inside_key: String,
    outside_key: String,
    reading: JobReading<Geometry>,
    walls: Option<WallParts>,
    /// What is solved already, a part of the radiation too.
    known: Solves,
    folder: Option<ResultsFolder>,
    inside: Arc<InsideSession>,
    outside: Arc<OutsideSession>,
    gpu: bool,
    /// The radiation ends at the first frequency solved after so long.
    stop_after: Option<Duration>,
    cancel: AtomicBool,
    monitor: Arc<RecomputeMonitor>,
    meshing: MeshControl,
    progress: Mutex<Option<LoudspeakerProgress>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl LoudspeakerSolveJob {
    /// The study's name.
    pub fn study(&self) -> &str {
        &self.study
    }

    /// Asks the job to stop. While the sound around the box is solved it
    /// ends with what it has.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.monitor.cancel();
        self.meshing.cancel();
    }

    /// Whether the GPU may be used (the user's preference).
    pub fn set_gpu(&mut self, allowed: bool) {
        self.gpu = allowed;
    }

    /// Lets the radiation end, as `cancel` does, at the first frequency solved
    /// after so long: a long one is then solved in parts.
    pub fn set_stop_after(&mut self, time: Duration) {
        self.stop_after = Some(time);
    }

    /// None before it starts.
    pub fn progress(&self) -> Option<LoudspeakerProgress> {
        *lock(&self.progress)
    }

    fn report(&self, stage: LoudspeakerStage, fraction: f64) {
        let mut now = lock(&self.progress);
        let before = now.unwrap_or(LoudspeakerProgress {
            stage,
            fraction: 0.0,
            seconds_left: None,
            frequency: None,
            solved: 0,
            wanted: 0,
        });
        *now = Some(LoudspeakerProgress {
            stage,
            fraction: fraction.max(before.fraction),
            seconds_left: None,
            frequency: None,
            ..before
        });
    }

    /// Solves what is not solved.
    pub fn run(&self) -> Result<LoudspeakerReport, String> {
        self.solve().map_err(|e| format!("{}: {e}", self.study))
    }

    fn solve(&self) -> Result<LoudspeakerReport, String> {
        let started = Instant::now();
        self.report(LoudspeakerStage::Reading, 0.0);
        let radiation = self.values.radiation.solve;
        // What the inside takes of the whole, by experience.
        let inside_share = if radiation { 0.3 } else { 1.0 };
        let geometry = (self.reading)(&self.monitor)?;
        let setup = box_setup(&self.values, &self.drivers, &geometry.air)?;
        if radiation {
            // Refused before the inside is solved, not after it.
            listening(&self.values, &geometry)?;
        }
        let names: Vec<String> = self.drivers.iter().map(|d| d.name.clone()).collect();
        let memory = solver_memory(mitcad_flow::solve::free_memory());
        let control = Control::none()
            .with_cancel(&self.cancel)
            .with_gpu(self.gpu)
            .with_memory(memory);
        let mut files = Vec::new();
        let words = |e: std::io::Error| format!("the results cannot be cached: {e}");

        let mut inside = self.known.inside.clone();
        if self.values.air_and_walls.solve && inside.is_none() {
            let highest = self.values.air_and_walls.highest;
            self.report(LoudspeakerStage::MeshingAir, 0.05 * inside_share);
            let mesh = air_mesh(
                &geometry,
                1.5 * highest,
                self.values.air().sound_speed,
                &self.meshing,
            )?;
            let walls = match &self.walls {
                Some(parts) => Some(self.solve_walls(parts, &geometry, inside_share)?),
                None => None,
            };
            self.report(LoudspeakerStage::Air, 0.5 * inside_share);
            let told = |now: Progress| {
                self.report(
                    LoudspeakerStage::Air,
                    (0.5 + 0.5 * now.fraction) * inside_share,
                );
            };
            let results = solve_inside(
                InsideInput {
                    key: self.inside_key.clone(),
                    values: &self.values,
                    setup: &setup,
                    driver_names: &names,
                    geometry: &geometry,
                    mesh,
                    walls: walls.map(|own| (own.walls, own.rigid, own.elements)),
                },
                &control.with_progress(&told),
            )?;
            if let Some(folder) = &self.folder {
                files.push(results.write(folder).map_err(words)?);
            }
            let results = Arc::new(results);
            self.inside.put(self.id, Arc::clone(&results));
            inside = Some(results);
        }

        let mut outside = self.known.outside.clone();
        let mut stopped = false;
        if radiation && !outside.as_ref().is_some_and(|o| o.is_complete()) {
            self.report(LoudspeakerStage::MeshingOutside, inside_share);
            let surfaces = outer_surfaces(
                &geometry,
                self.values.radiation.highest,
                self.values.air().sound_speed,
                &self.meshing,
            )?;
            let input = OutsideInput {
                key: self.outside_key.clone(),
                values: &self.values,
                driver_names: &names,
                geometry: &geometry,
                surfaces,
                inside: inside.as_deref(),
            };
            let results =
                self.solve_radiation(&input, outside.as_deref(), inside_share, started, &control)?;
            stopped = !results.is_complete();
            if let Some(folder) = &self.folder {
                files.push(results.write(folder).map_err(words)?);
            }
            let results = Arc::new(results);
            self.outside.put(self.id, Arc::clone(&results));
            outside = Some(results);
        }
        if !stopped {
            self.report(LoudspeakerStage::Radiation, 1.0);
        }
        Ok(LoudspeakerReport {
            solves: Solves { inside, outside },
            from_cache: false,
            stopped,
            files,
        })
    }

    fn solve_radiation(
        &self,
        input: &OutsideInput<'_>,
        before: Option<&OutsideResults>,
        from: f64,
        started: Instant,
        control: &Control<'_>,
    ) -> Result<OutsideResults, String> {
        self.report(LoudspeakerStage::Radiation, from);
        let told = |now: Progress| {
            if let Some(progress) = lock(&self.progress).as_mut() {
                progress.stage = LoudspeakerStage::Radiation;
                progress.seconds_left = now.seconds_left;
                progress.frequency = now.frequency;
            }
        };
        let mut written = Instant::now();
        let mut keep = |now: &OutsideResults| {
            let (solved, wanted) = (now.done(), now.wanted.len());
            if let Some(progress) = lock(&self.progress).as_mut() {
                let share = solved as f64 / wanted.max(1) as f64;
                progress.fraction = from + (1.0 - from) * share;
                progress.solved = solved;
                progress.wanted = wanted;
            }
            self.outside.put(self.id, Arc::new(now.clone()));
            if self
                .stop_after
                .is_some_and(|time| started.elapsed() >= time)
            {
                self.cancel.store(true, Ordering::Relaxed);
            }
            if written.elapsed() > WRITE_EVERY
                && let Some(folder) = &self.folder
            {
                // The end writes it again and tells of a failure.
                let _ = now.write(folder);
                written = Instant::now();
            }
        };
        solve_outside(input, before, &control.with_progress(&told), &mut keep)
    }

    fn solve_walls(
        &self,
        parts: &WallParts,
        geometry: &Geometry,
        share: f64,
    ) -> Result<SolvedWalls, String> {
        self.report(LoudspeakerStage::MeshingWalls, 0.1 * share);
        let count = geometry.walls.len();
        let mut bodies = Vec::with_capacity(count);
        let mut losses = Vec::with_capacity(count);
        for (done, (index, body)) in geometry.walls.iter().enumerate() {
            let (name, material, loss) = &parts.bodies[*index];
            let (mesh, _) =
                mesh_analysis_body(body, &self.meshing).map_err(|e| format!("body {name}: {e}"))?;
            bodies.push(BodyInput {
                name: name.clone(),
                material: material.clone(),
                mesh,
            });
            losses.push(*loss);
            let share = share * (0.1 + 0.1 * (done + 1) as f64 / count as f64);
            self.report(LoudspeakerStage::MeshingWalls, share);
        }
        self.report(LoudspeakerStage::Walls, 0.2 * share);
        let told = |_: mitcad_fea::Stage, fraction: f64| {
            self.report(LoudspeakerStage::Walls, share * (0.2 + 0.3 * fraction));
        };
        let control = mitcad_fea::Control::none()
            .with_cancel(&self.cancel)
            .with_progress(&told)
            .with_gpu(self.gpu);
        let up = self.values.air_and_walls.up;
        let stand =
            stand_of(&geometry.air, &geometry.cones, up).ok_or("the study has no way up")?;
        let drivers = parts
            .drivers
            .iter()
            .zip(&geometry.frames)
            .map(|(own, frame)| DriverMass {
                frame: frame.clone(),
                ..own.clone()
            })
            .collect();
        solve_walls(
            WallInput {
                study: parts.study.clone(),
                bodies,
                losses,
                drivers,
                standing: self.values.air_and_walls.standing,
                stand,
                highest: self.values.air_and_walls.highest,
            },
            &control,
        )
    }
}

impl<K: Kernel> Document<K> {
    /// The keys of a study's two solves: the inside's, and the outside's,
    /// which follows the inside where the walls move.
    fn loudspeaker_solve_keys(
        &self,
        study: &SimulationStudy,
        parts: &StudyParts,
    ) -> (String, String) {
        let values = &study.loudspeaker;
        let bodies = self.propeller_bodies(study);
        let air = self.loudspeaker_air_key(study, parts);
        let settings = serde_json::json!([
            self.loudspeaker_inputs(study),
            study.mesh,
            study.contact_tolerance
        ]);
        let inside = inside_key(values, &air, &settings, &bodies);
        let moves = values.air_and_walls.solve && values.air_and_walls.walls_move;
        let outside = outside_key(values, &air, moves.then_some(inside.as_str()), &bodies);
        (inside, outside)
    }

    /// The key of everything a study solves and works out at once.
    pub(super) fn loudspeaker_study_key(&self, study: &SimulationStudy) -> String {
        let own = self.loudspeaker_box_key(study);
        let Ok(parts) = self.loudspeaker_parts(study) else {
            return own;
        };
        let (inside, outside) = self.loudspeaker_solve_keys(study, &parts);
        let values = &study.loudspeaker;
        let radiation = &values.radiation;
        let mut fingerprint = crate::fingerprint::Fingerprint::new("loudspeaker-whole-v1");
        fingerprint.str(&own);
        if values.air_and_walls.solve {
            fingerprint.str(&inside);
        }
        if radiation.solve {
            fingerprint.str(&outside);
            for value in [
                radiation.lowest,
                radiation.highest,
                f64::from(radiation.per_octave),
            ] {
                fingerprint.bytes(&value.to_bits().to_le_bytes());
            }
        }
        format!("{:032x}", fingerprint.finish())
    }

    /// The solves of a study that are current: from this session, else, when
    /// the study may read it, from `folder` (then kept in the session). A
    /// radiation solved in part is one of them.
    pub fn loudspeaker_solves(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<Solves, ModelError> {
        let study = self.loudspeaker_study(name)?;
        let id = study.identity.id();
        let had = self.side_cache::<InsideSession>().get(id).is_some()
            || self.side_cache::<OutsideSession>().get(id).is_some();
        self.solved_loudspeaker(study, Self::readable_results(study, had, folder))
    }

    /// The same for the study's solve, which reads `folder` for any study.
    fn solved_loudspeaker(
        &self,
        study: &SimulationStudy,
        folder: Option<&ResultsFolder>,
    ) -> Result<Solves, ModelError> {
        let name = &study.name;
        let Ok(parts) = self.loudspeaker_parts(study) else {
            return Ok(Solves::default());
        };
        let (inside_key, outside_key) = self.loudspeaker_solve_keys(study, &parts);
        let id = study.identity.id();
        let failed = |e| invalid(format!("{name}: the results cache cannot be read: {e}"));
        let mut out = Solves::default();
        if study.loudspeaker.air_and_walls.solve {
            let session = self.side_cache::<InsideSession>();
            out.inside = session.get(id).filter(|r| r.key == inside_key);
            if out.inside.is_none()
                && let Some(folder) = folder
                && let Some(read) = InsideResults::read(folder, &inside_key).map_err(failed)?
            {
                let read = Arc::new(read);
                session.put(id, Arc::clone(&read));
                out.inside = Some(read);
            }
        }
        if study.loudspeaker.radiation.solve {
            let wanted = crate::simulation::loudspeaker_outside::wanted(&study.loudspeaker);
            let session = self.side_cache::<OutsideSession>();
            let mut found = session.get(id).filter(|r| r.key == outside_key);
            if found.is_none()
                && let Some(folder) = folder
            {
                found = OutsideResults::read(folder, &outside_key)
                    .map_err(failed)?
                    .map(Arc::new);
            }
            // The range may have changed since: what is solved stays, and
            // the rest is told to be missing.
            if let Some(own) = found {
                let own = if own.wanted == wanted {
                    own
                } else {
                    let mut kept = (*own).clone();
                    kept.wanted = wanted;
                    Arc::new(kept)
                };
                session.put(id, Arc::clone(&own));
                out.outside = Some(own);
            }
        }
        Ok(out)
    }

    /// Whether a part of a study was solved in this session for the design as
    /// it was before a change.
    pub fn loudspeaker_is_out_of_date(
        &self,
        name: &str,
        solves: &Solves,
    ) -> Result<bool, ModelError> {
        let study = self.loudspeaker_study(name)?;
        let (values, id) = (&study.loudspeaker, study.identity.id());
        let inside = values.air_and_walls.solve
            && solves.inside.is_none()
            && self.side_cache::<InsideSession>().get(id).is_some();
        let outside = values.radiation.solve
            && solves.outside.is_none()
            && self.side_cache::<OutsideSession>().get(id).is_some();
        Ok(inside || outside)
    }

    /// Whether everything a study solves is solved and current.
    pub fn loudspeaker_is_solved(&self, name: &str, solves: &Solves) -> Result<bool, ModelError> {
        let values = &self.loudspeaker_study(name)?.loudspeaker;
        let inside = !values.air_and_walls.solve || solves.inside.is_some();
        let outside =
            !values.radiation.solve || solves.outside.as_ref().is_some_and(|own| own.is_complete());
        Ok(inside && outside)
    }

    /// What keeps the walls from being solved, in words: a material without
    /// a value that they need.
    pub(super) fn loudspeaker_wall_problems(&self, study: &SimulationStudy) -> Vec<String> {
        let settings = &study.loudspeaker.air_and_walls;
        let mut problems = Vec::new();
        if !(settings.solve && settings.walls_move) {
            return problems;
        }
        let Ok(parts) = self.loudspeaker_parts(study) else {
            return problems;
        };
        for (body, part) in study.bodies.iter().zip(&parts.parts) {
            if *part != AirPart::Wall {
                continue;
            }
            let name = self.simulation_body_label(study, body);
            let material = self.simulation_material(study, body);
            let solver = solver_material(material);
            let missing: Vec<&str> = [
                (solver.youngs_modulus.is_none(), "Young's modulus"),
                (solver.poisson_ratio.is_none(), "Poisson's ratio"),
                (material.density <= 0.0, "density"),
                (material.properties.loss_factor.is_none(), "loss factor"),
            ]
            .into_iter()
            .filter_map(|(none, name)| none.then_some(name))
            .collect();
            if !missing.is_empty() {
                problems.push(format!(
                    "the walls cannot move: the material of body {name} has no {}. Choose a material that has it, or turn off The Walls Move in the study's settings",
                    missing.join(" and no ")
                ));
            }
        }
        problems
    }

    /// The walls' part of a solve.
    fn loudspeaker_wall_parts(
        &self,
        study: &SimulationStudy,
        parts: &StudyParts,
        shapes: &PlacedShapes<K::Shape>,
    ) -> Result<WallParts, String> {
        let is_wall = |index: &usize| parts.parts[*index] == AirPart::Wall;
        let walls = (0..study.bodies.len())
            .filter(is_wall)
            .map(|index| study.bodies[index].clone())
            .collect();
        let mut own = SimulationStudy::new(study.name.clone(), walls);
        own.kind = StudyKind::Modal;
        own.materials.clone_from(&study.materials);
        own.contact_tolerance = study.contact_tolerance;
        let found = self
            .detect_simulation_contacts(&own)
            .map_err(|e| e.to_string())?;
        own.contacts = merge_found(&[], found);
        let bodies = study
            .bodies
            .iter()
            .zip(&shapes.names)
            .map(|(body, name)| {
                let material = self.simulation_material(study, body);
                (
                    name.clone(),
                    solver_material(material),
                    material.properties.loss_factor.unwrap_or(0.0),
                )
            })
            .collect();
        let mut drivers = Vec::with_capacity(parts.drivers.len());
        for (index, driver) in parts.drivers.iter().enumerate() {
            let (mut mass, mut moment): (f64, Vec3) = (0.0, [0.0; 3]);
            for ((body, part), shape) in study.bodies.iter().zip(&parts.parts).zip(&shapes.bodies) {
                if *part != AirPart::Driver(index) {
                    continue;
                }
                let whole = self
                    .kernel()
                    .mass_properties(shape)
                    .map_err(|e| format!("{}: its mass cannot be measured: {e}", driver.name))?;
                // g/cm³ to kg/mm³.
                let own = whole.volume * self.simulation_material(study, body).density * 1e-6;
                mass += own;
                moment = v3::add_scaled(moment, whole.center, own);
            }
            let moving = driver.given.values.get("mms").copied().unwrap_or(0.0) * 1e-3;
            drivers.push(DriverMass {
                name: driver.name.clone(),
                center: v3::scale(moment, 1.0 / mass.max(f64::MIN_POSITIVE)),
                mass: (mass - moving).max(0.0),
                frame: Vec::new(),
            });
        }
        Ok(WallParts {
            study: own,
            bodies,
            drivers,
        })
    }

    /// Reads a study's geometry on copies of its bodies, on any thread.
    fn loudspeaker_reading(
        &self,
        study: &SimulationStudy,
        parts: &StudyParts,
        shapes: PlacedShapes<K::Shape>,
        wanted: Wanted,
    ) -> Result<JobReading<Geometry>, String> {
        let copy = |shape: &K::Shape| self.copied_for_estimate(shape);
        let mut copies = Vec::new();
        for (name, shape) in shapes.names.iter().zip(&shapes.bodies) {
            copies.push(copy(shape).map_err(|e| format!("body {name}: {e}"))?);
        }
        let mut has_inner = Vec::with_capacity(shapes.rims.len());
        for (port, [mouth, inner]) in study.loudspeaker.ports.iter().zip(&shapes.rims) {
            for shape in [mouth, inner].into_iter().flatten() {
                copies.push(copy(shape).map_err(|e| format!("{}: {e}", port.name))?);
            }
            has_inner.push(inner.is_some());
        }
        let (study, parts, names) = (study.clone(), parts.clone(), shapes.names);
        Ok(self.job_reading(copies, move |kernel, copies, stopped| {
            let (bodies, rest) = copies.split_at(names.len());
            let mut rest = rest.iter().cloned();
            let placed = PlacedShapes {
                names: names.clone(),
                bodies: bodies.to_vec(),
                rims: has_inner
                    .iter()
                    .map(|inner| {
                        let mouth = rest.next();
                        [mouth, if *inner { rest.next() } else { None }]
                    })
                    .collect(),
            };
            let input = air_input(&study, &parts, &placed)?;
            read_geometry(kernel, &input, &wanted, stopped)
        }))
    }

    /// What the solves of a study need from the document, taken on its
    /// thread: its problems (refused in words), what is solved already, and
    /// a job that solves the rest on any thread.
    pub fn prepare_loudspeaker_solve(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<PreparedLoudspeaker, ModelError> {
        let study = self.loudspeaker_study(name)?;
        let refused = |why: String| invalid(format!("{name} cannot be solved: {why}"));
        let problems = self.loudspeaker_problems(study);
        if !problems.is_empty() {
            return Err(refused(problems.join("; ")));
        }
        let values = &study.loudspeaker;
        if !values.air_and_walls.solve && !values.radiation.solve {
            return Err(refused(
                "neither the air and the walls nor the radiation is chosen: Box Response needs no Solve"
                    .to_owned(),
            ));
        }
        let known = self.solved_loudspeaker(study, folder)?;
        if self.loudspeaker_is_solved(name, &known)? {
            return Ok(PreparedLoudspeaker::Current(LoudspeakerReport {
                solves: known,
                from_cache: true,
                stopped: false,
                files: Vec::new(),
            }));
        }
        let parts = self.loudspeaker_parts(study).map_err(refused)?;
        let shapes = self.loudspeaker_shapes(study).map_err(refused)?;
        let needs_inside = values.air_and_walls.solve && known.inside.is_none();
        let walls = if needs_inside && values.air_and_walls.walls_move {
            let own = self.loudspeaker_wall_parts(study, &parts, &shapes);
            Some(own.map_err(refused)?)
        } else {
            None
        };
        let wanted = Wanted {
            inside: needs_inside,
            outside: values.radiation.solve,
            outline: None,
            walls: walls.is_some().then(|| {
                study
                    .bodies
                    .iter()
                    .map(|body| study.mesh_for_body(body.body))
                    .collect()
            }),
            up: values.air_and_walls.up,
        };
        let (inside_key, outside_key) = self.loudspeaker_solve_keys(study, &parts);
        let reading = self
            .loudspeaker_reading(study, &parts, shapes, wanted)
            .map_err(refused)?;
        Ok(PreparedLoudspeaker::Job(Box::new(LoudspeakerSolveJob {
            study: name.to_owned(),
            id: study.identity.id(),
            values: values.clone(),
            drivers: parts.drivers,
            inside_key,
            outside_key,
            reading,
            walls,
            known,
            folder: folder.cloned(),
            inside: self.side_cache::<InsideSession>(),
            outside: self.side_cache::<OutsideSession>(),
            gpu: true,
            stop_after: None,
            cancel: AtomicBool::new(false),
            monitor: Arc::new(RecomputeMonitor::new()),
            meshing: MeshControl::new(),
            progress: Mutex::new(None),
        })))
    }

    /// About what the sound around the box will take to solve, before it is:
    /// by the elements its outside needs at each frequency and the
    /// computer's own speed.
    pub fn loudspeaker_estimate(&self, name: &str, gpu: bool) -> Result<Estimate, ModelError> {
        let study = self.loudspeaker_study(name)?;
        let refused = |why: String| invalid(format!("{name}: {why}"));
        let parts = self.loudspeaker_parts(study).map_err(refused)?;
        let shapes = self.loudspeaker_shapes(study).map_err(refused)?;
        let input = air_input(study, &parts, &shapes).map_err(refused)?;
        let values = &study.loudspeaker;
        let highest = values.radiation.highest;
        let wanted = Wanted {
            inside: false,
            outside: true,
            outline: Some(values.air().sound_speed / highest / 6.0 * 1e3),
            walls: None,
            up: values.air_and_walls.up,
        };
        let stopped = || self.monitor().is_some_and(|m| m.is_cancelled());
        let geometry = read_geometry(self.kernel(), &input, &wanted, &stopped).map_err(refused)?;
        let names: Vec<String> = parts.drivers.iter().map(|d| d.name.clone()).collect();
        let memory = solver_memory(mitcad_flow::solve::free_memory());
        let own = OutsideInput {
            key: String::new(),
            values,
            driver_names: &names,
            surfaces: outline_surfaces(&geometry, highest, values.air().sound_speed),
            geometry: &geometry,
            inside: None,
        };
        let control = Control::none().with_gpu(gpu).with_memory(memory);
        estimate_outside(&own, &control).map_err(refused)
    }

    /// The inside's response through the study's crossover.
    pub fn loudspeaker_inside_sound(
        &self,
        name: &str,
        now: &StudyBox,
        inside: &InsideResults,
    ) -> Result<InsideSound, ModelError> {
        let values = &self.loudspeaker_study(name)?.loudspeaker;
        box_setup(values, &now.drivers, &now.air)
            .and_then(|setup| inside_sound(values, &setup, &now.drivers, inside))
            .map_err(|why| invalid(format!("{name}: {why}")))
    }

    /// The sound around the box through the study's crossover; None before a
    /// frequency of it is solved.
    pub fn loudspeaker_outside_sound(
        &self,
        name: &str,
        now: &StudyBox,
        solves: &Solves,
    ) -> Result<Option<OutsideSound>, ModelError> {
        let values = &self.loudspeaker_study(name)?.loudspeaker;
        self.loudspeaker_outside_sound_with(name, values, now, solves)
    }

    /// The same through other filters, before the study keeps them. The
    /// drivers of each way must be the study's: the solves are by way.
    pub fn loudspeaker_outside_sound_with(
        &self,
        name: &str,
        values: &StudyLoudspeaker,
        now: &StudyBox,
        solves: &Solves,
    ) -> Result<Option<OutsideSound>, ModelError> {
        let Some(outside) = &solves.outside else {
            return Ok(None);
        };
        let grouped = |own: &StudyLoudspeaker| -> Vec<_> {
            own.ways
                .iter()
                .map(|way| (way.drivers.clone(), way.series))
                .collect()
        };
        if grouped(values) != grouped(&self.loudspeaker_study(name)?.loudspeaker) {
            return Err(invalid(format!(
                "{name}: the drivers are in other groups than when it was solved"
            )));
        }
        box_setup(values, &now.drivers, &now.air)
            .and_then(|setup| {
                outside_sound(
                    values,
                    &setup,
                    &now.drivers,
                    solves.inside.as_deref(),
                    outside,
                )
            })
            .map_err(|why| invalid(format!("{name}: {why}")))
    }

    /// Everything a study shows now, for a kept result.
    pub(super) fn loudspeaker_whole<'a>(
        &self,
        study: &SimulationStudy,
        now: &'a StudyBox,
    ) -> Whole<'a> {
        let name = &study.name;
        let solves = self.loudspeaker_solves(name, None).unwrap_or_default();
        let inside = solves.inside.as_ref();
        Whole {
            response: &now.response,
            inside: inside.and_then(|own| self.loudspeaker_inside_sound(name, now, own).ok()),
            outside: self
                .loudspeaker_outside_sound(name, now, &solves)
                .ok()
                .flatten()
                .map(|own| own.sound),
        }
    }

    /// The passive parts of a study's crossover.
    pub fn loudspeaker_parts_list(&self, name: &str) -> Result<Vec<CrossoverPart>, ModelError> {
        let refused = |why: String| invalid(format!("{name}: {why}"));
        let values = &self.loudspeaker_study(name)?.loudspeaker;
        let now = self
            .loudspeaker_box(name)
            .map_err(|why| refused(why.text))?;
        let setup = box_setup(values, &now.drivers, &now.air).map_err(refused)?;
        crossover_parts(values, &setup).map_err(refused)
    }

    /// Puts the passive parts of a study's crossover among the design's
    /// purchased items, which the bill of materials lists, in one undo step.
    /// Those it put there before are changed: one that is no longer in the
    /// crossover goes, and one that stays keeps its supplier. Gives the names
    /// and how many of each.
    pub fn list_loudspeaker_parts(
        &mut self,
        name: &str,
    ) -> Result<Vec<(String, usize)>, ModelError> {
        let parts = self.loudspeaker_parts_list(name)?;
        let mut wanted: Vec<(String, usize)> = Vec::new();
        for part in &parts {
            let own = part_name(part);
            match wanted.iter_mut().find(|(known, _)| *known == own) {
                Some((_, count)) => *count += 1,
                None => wanted.push((own, 1)),
            }
        }
        if wanted.is_empty() {
            return Err(invalid(format!(
                "{name} has no resistor, inductor or capacitor in its crossover"
            )));
        }
        let before = self
            .loudspeaker_study(name)?
            .loudspeaker
            .listed_parts
            .clone();
        let mut items = self.state.purchased_items.clone();
        items.retain(|item| {
            !before.contains(&item.designation)
                || wanted.iter().any(|(own, _)| *own == item.designation)
        });
        for (own, count) in &wanted {
            let quantity = count.to_string();
            match items.iter_mut().find(|item| item.designation == *own) {
                Some(item) => item.quantity = quantity,
                None => items.push(PurchasedItem {
                    designation: own.clone(),
                    quantity,
                    length: None,
                    supplier: String::new(),
                    part_number: String::new(),
                    supplier_url: String::new(),
                }),
            }
        }
        let names: Vec<String> = wanted.iter().map(|(own, _)| own.clone()).collect();
        if items == self.state.purchased_items && names == before {
            return Ok(wanted);
        }
        self.state.editable(ComponentUid::ROOT)?;
        self.apply_with(|state| {
            state.purchased_items = items;
            let studies = &mut state.simulation.studies;
            if let Some(study) = studies.iter_mut().find(|study| study.name == name) {
                study.loudspeaker.listed_parts = names;
            }
            Ok((format!("List the Parts of {name}"), (), false))
        })?;
        Ok(wanted)
    }

    /// Fit to Target: the study's filters fitted to its target, in one undo
    /// step.
    pub fn fit_loudspeaker(&mut self, name: &str, basis: Basis) -> Result<FitOutcome, ModelError> {
        let refused = |why: String| invalid(format!("{name}: {why}"));
        let now = self
            .loudspeaker_box(name)
            .map_err(|why| refused(why.text))?;
        let solves = self.loudspeaker_solves(name, None)?;
        let own = &self.loudspeaker_study(name)?.loudspeaker;
        let setup = box_setup(own, &now.drivers, &now.air).map_err(refused)?;
        let (values, outcome) =
            fitted_crossover(own, &setup, &now.drivers, &solves, basis).map_err(refused)?;
        self.change_flow_study(name, format!("Fit {name} to Target"), |study| {
            study.loudspeaker = values;
        })?;
        Ok(outcome)
    }

    /// The files of Save Response, of one of the results pages.
    /// `angles` are further directions of the radiation, each whether it is
    /// up or to the side and its degrees.
    pub fn loudspeaker_files(
        &self,
        name: &str,
        page: ResponsePage,
        angles: &[(bool, f64)],
    ) -> Result<Vec<SavedFile>, ModelError> {
        let refused = |why: String| invalid(format!("{name}: {why}"));
        if !angles.is_empty() && page != ResponsePage::Outside {
            return Err(refused(
                "only the radiation is known at other angles".to_owned(),
            ));
        }
        let values = &self.loudspeaker_study(name)?.loudspeaker;
        let now = self
            .loudspeaker_box(name)
            .map_err(|why| refused(why.text))?;
        let setup = box_setup(values, &now.drivers, &now.air).map_err(refused)?;
        let solves = self.loudspeaker_solves(name, None)?;
        let missing =
            |what: &str| refused(format!("{what} is not solved for the design as it is now"));
        let title = match self.file_name() {
            Some(file) => format!("{file}, {name}"),
            None => name.to_owned(),
        };
        // What the levels are of: a program that reads the file cannot tell.
        let wall = if values.in_wall {
            "in a large wall"
        } else {
            "in the open"
        };
        let (of, place) = match page {
            ResponsePage::Box => ("Box Response", wall),
            ResponsePage::Inside => ("Air and Walls", wall),
            ResponsePage::Outside => (
                "Radiation",
                match values.surroundings {
                    Surroundings::Open => "in the open",
                    Surroundings::Floor => "on a large floor",
                    Surroundings::Wall => "against a large wall",
                    Surroundings::FloorAndWall => "on a floor and against a wall",
                },
            ),
        };
        let title = format!(
            "{title}: {of} {place}, {} V at {} m",
            values.voltage,
            values.distance / 1e3
        );
        let files = match page {
            ResponsePage::Box => saved_files(
                values,
                &setup,
                &SavedCurves {
                    frequencies: &now.response.frequencies,
                    level: &now.response.level,
                    phase: &now.response.phase,
                    ways: &now.response.ways,
                    impedance: &now.response.impedance,
                    aside: Vec::new(),
                },
                &title,
            ),
            ResponsePage::Inside => {
                let inside = solves
                    .inside
                    .as_ref()
                    .ok_or_else(|| missing("the air inside the box"))?;
                let own = self.loudspeaker_inside_sound(name, &now, inside)?;
                saved_files(
                    values,
                    &setup,
                    &SavedCurves {
                        frequencies: &own.frequencies,
                        level: &own.level,
                        phase: &own.phase,
                        ways: &own.ways,
                        impedance: &own.impedance,
                        aside: Vec::new(),
                    },
                    &title,
                )
            }
            ResponsePage::Outside => {
                let outside = solves.outside.as_ref();
                let (own, outside) = self
                    .loudspeaker_outside_sound(name, &now, &solves)?
                    .zip(outside)
                    .ok_or_else(|| missing("the sound around the box"))?;
                let aside = angles
                    .iter()
                    .map(|(vertical, degrees)| own.aside(outside, *vertical, *degrees))
                    .collect::<Result<_, _>>()
                    .map_err(refused)?;
                saved_files(
                    values,
                    &setup,
                    &SavedCurves {
                        frequencies: &own.sound.frequencies,
                        level: &own.sound.level,
                        phase: &own.sound.phase,
                        ways: &own.ways,
                        impedance: &own.impedance,
                        aside,
                    },
                    &title,
                )
            }
        };
        files.map_err(refused)
    }
}
