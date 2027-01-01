// SPDX-License-Identifier: MIT
//! Cooling studies in the document (mitcad#6431; the study's data in
//! `crate::simulation::cooling`): the bodies with their faces and materials for
//! the solver, the fans' and vents' faces, what a solve will take, the results'
//! key, the solve as a job, and the heat transfer coefficients found given to a
//! thermal study.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use mitcad_flow::cooling_solve::estimate_cooling;
use mitcad_flow::{
    Control, CooledBody, CoolingNumbers, CoolingProblem, CoolingResults, Ended, Estimate, Opening,
    Progress, Room,
};

use super::{Document, ModelError, invalid};
use crate::exchange::MeshTolerance;
use crate::features::OccurrencePath;
use crate::kernel::Kernel;
use crate::material::material_class;
use crate::simulation::cache::ResultsFolder;
use crate::simulation::cooling::{CoolingBody, StudyCooling, cooling_key};
use crate::simulation::study_identity::StudyId;
use crate::simulation::thermal::{StudyThermal, ThermalSpec, thermal_material};
use crate::simulation::{Entities, SimulationStudy, StudyBody, StudyKind};
use crate::topo::FaceName;

/// The first triangles' deviation, and the finest asked of the kernel (mm).
const ROUGH: f64 = 0.5;
const FINEST: f64 = 0.002;
/// The largest angle between neighbouring triangles (radians).
const ANGLE: f64 = 0.3;

/// A study's cooling results with the key of their inputs.
#[derive(Debug, Clone)]
pub struct StudyCoolingResults {
    pub key: String,
    pub results: Arc<CoolingResults>,
}

/// The cooling results solved or read in this session, by the study's
/// identity (mitcad#7414).
#[derive(Default)]
pub struct CoolingSession {
    by_study: Mutex<HashMap<StudyId, StudyCoolingResults>>,
}

impl CoolingSession {
    fn get(&self, study: StudyId) -> Option<StudyCoolingResults> {
        lock(&self.by_study).get(&study).cloned()
    }

    fn put(&self, study: StudyId, results: StudyCoolingResults) {
        lock(&self.by_study).insert(study, results);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What solving a cooling study did.
#[derive(Debug, Clone)]
pub struct CoolingReport {
    pub results: Arc<CoolingResults>,
    pub key: String,
    /// Taken from the results folder or the session without solving.
    pub from_cache: bool,
    /// The results file written, if a folder was given.
    pub file: Option<PathBuf>,
}

/// A cooling study prepared for solving.
pub enum PreparedCooling {
    Current(CoolingReport),
    Job(Box<CoolingSolveJob>),
}

/// A cooling study's solve with everything it needs from the document: run on
/// any thread, stopped by [`CoolingSolveJob::cancel`].
pub struct CoolingSolveJob {
    name: String,
    /// The study its results are kept for (mitcad#7414).
    id: StudyId,
    key: String,
    problem: CoolingProblem,
    folder: Option<ResultsFolder>,
    session: Arc<CoolingSession>,
    cancel: AtomicBool,
    progress: Mutex<Option<Progress>>,
    gpu: bool,
}

/// What [`Document::use_cooling_coefficients`] did.
#[derive(Debug, Clone, PartialEq)]
pub struct UsedCoefficients {
    /// The convections put in, and those of an earlier use replaced.
    pub conditions: usize,
    pub replaced: usize,
    /// The faces with a convection, and the ones without: they take heat from
    /// the air, are as warm as it, or are not on the thermal study's bodies.
    pub faces: usize,
    pub left_out: usize,
}

impl<K: Kernel> Document<K> {
    fn cooling_study(&self, name: &str) -> Result<&SimulationStudy, ModelError> {
        let study = self.simulation_study(name)?;
        if study.kind == StudyKind::Cooling {
            Ok(study)
        } else {
            Err(invalid(format!("{name} is not a cooling study")))
        }
    }

    /// The names of each face of a study's bodies, in the solver's order; none
    /// for a body that is gone.
    pub fn cooling_face_names(&self, study: &SimulationStudy) -> Vec<Vec<Vec<String>>> {
        study
            .bodies
            .iter()
            .map(|body| {
                self.body_shape(body.body)
                    .and_then(|shape| self.kernel().faces(shape).ok())
                    .map(|faces| faces.into_iter().map(|face| face.names).collect())
                    .unwrap_or_default()
            })
            .collect()
    }

    /// The study's body with a fan's or a vent's face, and its faces of that
    /// name.
    fn opening_faces(
        study: &SimulationStudy,
        names: &[Vec<Vec<String>>],
        face: &FaceName,
        occurrence: &OccurrencePath,
    ) -> Option<(usize, Vec<u32>)> {
        let wanted = face.to_string();
        study
            .bodies
            .iter()
            .zip(names)
            .enumerate()
            .filter(|(_, (body, _))| occurrence.is_empty() || body.occurrence == *occurrence)
            .find_map(|(index, (_, faces))| {
                let own: Vec<u32> = faces
                    .iter()
                    .enumerate()
                    .filter(|(_, names)| names.contains(&wanted))
                    .map(|(face, _)| face as u32)
                    .collect();
                (!own.is_empty()).then_some((index, own))
            })
    }

    /// What keeps a cooling study from being solved, in words.
    pub(super) fn cooling_check(&self, study: &SimulationStudy) -> Vec<String> {
        let mut problems = self.gone_simulation_bodies(study);
        for body in &study.bodies {
            let material = thermal_material(self.simulation_material(study, body));
            if let Err(why) = material.required_conductivity() {
                let why = format!("body {}: {why}", self.simulation_body_label(study, body));
                if !problems.contains(&why) {
                    problems.push(why);
                }
            }
        }
        let openings = study.cooling.openings();
        if !openings.is_empty() {
            let names = self.cooling_face_names(study);
            for opening in openings {
                if Self::opening_faces(study, &names, opening.face, opening.occurrence).is_none() {
                    problems.push(format!(
                        "{}: its face is on none of the study's bodies",
                        opening.name
                    ));
                }
            }
        }
        problems.extend(self.fan_curve_problems(study));
        problems.extend(study.cooling.problems());
        problems
    }

    /// What the bodies conduct and radiate; a missing conductivity is 0 (the
    /// check says so).
    fn cooling_bodies(&self, study: &SimulationStudy) -> Vec<CoolingBody> {
        study
            .bodies
            .iter()
            .map(|body| {
                let material = self.simulation_material(study, body);
                let class = material_class(material);
                CoolingBody {
                    body: body.body,
                    version: self.body_version(body.body).unwrap_or(0),
                    conductivity: material.properties.thermal_conductivity.unwrap_or(0.0),
                    emissivity: study.cooling.emissivity_of(body.body, class),
                }
            })
            .collect()
    }

    /// The key of a cooling study's results with the design as it is now.
    pub(super) fn cooling_results_key(&self, study: &SimulationStudy) -> String {
        let own = cooling_key(
            study,
            &self.cooling_bodies(study),
            &self.simulation_body_placements(&study.bodies),
        );
        self.fan_curves_key(own, study)
    }

    /// The solver's problem with the bodies' triangles this near their shapes.
    fn cooling_problem_at(
        &self,
        study: &SimulationStudy,
        deviation: f64,
    ) -> Result<CoolingProblem, ModelError> {
        let tolerance = MeshTolerance {
            deviation,
            angle: ANGLE,
            face_triangles: 0,
            max_edge: 0.0,
        };
        let values = self.cooling_bodies(study);
        let mut bodies = Vec::with_capacity(study.bodies.len());
        for (body, own) in study.bodies.iter().zip(&values) {
            let name = self.simulation_body_label(study, body);
            let shape = self
                .simulation_body_shape(body)
                .ok_or_else(|| invalid(format!("body {name} is gone")))?
                .map_err(|e| {
                    invalid(format!(
                        "body {name} cannot be placed where its component is: {e}"
                    ))
                })?;
            let faced = self
                .kernel()
                .triangle_mesh_faces(&shape, &tolerance)
                .map_err(|e| invalid(format!("body {name} cannot be triangulated: {e}")))?;
            bodies.push(CooledBody {
                surface: faced
                    .mesh
                    .triangles
                    .iter()
                    .map(|t| t.map(|v| faced.mesh.vertices[v as usize]))
                    .collect(),
                faces: faced.faces,
                conductivity: own.conductivity,
                emissivity: own.emissivity,
                heat: study.cooling.heat_of(body),
            });
        }
        let names = self.cooling_face_names(study);
        let mut openings = Vec::new();
        for opening in study.cooling.openings() {
            let (body, faces) =
                Self::opening_faces(study, &names, opening.face, opening.occurrence).ok_or_else(
                    || {
                        invalid(format!(
                            "{}: its face is on none of the study's bodies",
                            opening.name
                        ))
                    },
                )?;
            let own = &bodies[body];
            openings.push(Opening {
                face: own
                    .surface
                    .iter()
                    .zip(&own.faces)
                    .filter(|(_, face)| faces.contains(face))
                    .map(|(t, _)| *t)
                    .collect(),
                kind: opening.kind,
            });
        }
        Ok(study.cooling.problem(bodies, openings))
    }

    /// The solver's problem and its room, refused in words while the study's
    /// check finds problems or the solver cannot take it. A fan that names a fan
    /// study has that study's curve, from the results in `folder` or solved here.
    fn cooling_problem(
        &self,
        study: &SimulationStudy,
        folder: Option<&ResultsFolder>,
        exact: bool,
    ) -> Result<(CoolingProblem, Room), ModelError> {
        let name = &study.name;
        let problems = self.cooling_check(study);
        if !problems.is_empty() {
            return Err(invalid(format!(
                "{name} cannot be solved: {}",
                problems.join("; ")
            )));
        }
        let study = &self.with_fan_curves(study, folder)?;
        let of = |deviation: f64| -> Result<(CoolingProblem, Room), ModelError> {
            let problem = self.cooling_problem_at(study, deviation)?;
            let room = Room::new(&problem, 1.0)
                .map_err(|e| invalid(format!("{name} cannot be solved: {e}")))?;
            Ok((problem, room))
        };
        let (problem, room) = of(ROUGH)?;
        let wanted = 0.25 * room.numbers.cell_size;
        if exact && wanted < ROUGH {
            of(wanted.max(FINEST))
        } else {
            Ok((problem, room))
        }
    }

    /// What solving a cooling study will take, with `cooling` in place of the
    /// study's when given (refused as the study would refuse it); `gpu`:
    /// whether the GPU may be used.
    pub fn cooling_estimate(
        &self,
        name: &str,
        cooling: Option<&StudyCooling>,
        gpu: bool,
    ) -> Result<(CoolingNumbers, Estimate), ModelError> {
        let mut study = self.cooling_study(name)?.clone();
        if let Some(cooling) = cooling {
            study.cooling = cooling.clone();
            study.check().map_err(invalid)?;
        }
        let (_, room) = self.cooling_problem(&study, None, false)?;
        Ok((room.numbers, estimate_cooling(&room, gpu)))
    }

    /// The last cooling results of a study in this session, current or not.
    pub fn cooling_results(&self, name: &str) -> Option<StudyCoolingResults> {
        let study = self.simulation_study(name).ok()?;
        self.side_cache::<CoolingSession>().get(study.identity.id())
    }

    /// A study's current cooling results: from this session, else from `folder`
    /// (then kept in the session); of a study added in this session from its
    /// first solve on (mitcad#7414).
    pub fn current_cooling_results(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<Option<StudyCoolingResults>, ModelError> {
        let study = self.cooling_study(name)?;
        let had = self.cooling_results(name).is_some();
        self.solved_cooling_results(name, Self::readable_results(study, had, folder))
    }

    /// The same for the study's solve, which reads `folder` for any study.
    fn solved_cooling_results(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<Option<StudyCoolingResults>, ModelError> {
        let study = self.cooling_study(name)?;
        let key = self.cooling_results_key(study);
        if let Some(found) = self.cooling_results(name).filter(|r| r.key == key) {
            return Ok(Some(found));
        }
        let Some(folder) = folder else {
            return Ok(None);
        };
        let read = folder
            .read_cooling(&key)
            .map_err(|e| invalid(format!("{name}: the results cache cannot be read: {e}")))?;
        Ok(read.map(|results| {
            let found = StudyCoolingResults {
                key,
                results: Arc::new(results),
            };
            self.side_cache::<CoolingSession>()
                .put(study.identity.id(), found.clone());
            found
        }))
    }

    /// Solves a cooling study on this thread
    /// ([`Document::prepare_cooling_solve`]).
    pub fn solve_cooling_study(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
        gpu: bool,
    ) -> Result<CoolingReport, ModelError> {
        match self.prepare_cooling_solve(name, folder)? {
            PreparedCooling::Current(report) => Ok(report),
            PreparedCooling::Job(mut job) => {
                job.set_gpu(gpu);
                job.run().map_err(invalid)
            }
        }
    }

    /// What solving a cooling study needs from the document, taken on its
    /// thread: its current results when the session or `folder` has them (a
    /// solve that was stopped is solved again), else a job.
    pub fn prepare_cooling_solve(
        &self,
        name: &str,
        folder: Option<&ResultsFolder>,
    ) -> Result<PreparedCooling, ModelError> {
        let study = self.cooling_study(name)?;
        let problems = self.cooling_check(study);
        if !problems.is_empty() {
            return Err(invalid(format!(
                "{name} cannot be solved: {}",
                problems.join("; ")
            )));
        }
        if let Some(found) = self
            .solved_cooling_results(name, folder)?
            .filter(|r| r.results.flow.ended != Ended::Stopped)
        {
            return Ok(PreparedCooling::Current(CoolingReport {
                results: found.results,
                key: found.key,
                from_cache: true,
                file: None,
            }));
        }
        let (problem, _) = self.cooling_problem(study, folder, true)?;
        Ok(PreparedCooling::Job(Box::new(CoolingSolveJob {
            name: name.to_owned(),
            id: study.identity.id(),
            key: self.cooling_results_key(study),
            problem,
            folder: folder.cloned(),
            session: self.side_cache::<CoolingSession>(),
            cancel: AtomicBool::new(false),
            progress: Mutex::new(None),
            gpu: true,
        })))
    }

    /// Gives a thermal study the heat transfer coefficients a cooling study
    /// found, as one convection a face, with what the face radiates counted in
    /// them when `radiation`. What an earlier use of the same cooling study put
    /// in is replaced. One undo step.
    ///
    /// A face the design names once stands on its body in every placement: there
    /// the coefficient is the mean by area.
    pub fn use_cooling_coefficients(
        &mut self,
        cooling: &str,
        thermal: &str,
        radiation: bool,
    ) -> Result<UsedCoefficients, ModelError> {
        let source = self.cooling_study(cooling)?;
        let found = self
            .cooling_results(cooling)
            .ok_or_else(|| invalid(format!("{cooling} has no results: solve it first")))?;
        if found.key != self.cooling_results_key(source) {
            return Err(invalid(format!(
                "{cooling}'s results are out of date: solve it again first"
            )));
        }
        let target = self.simulation_study(thermal)?;
        if target.kind != StudyKind::Thermal {
            return Err(invalid(format!("{thermal} is not a thermal study")));
        }
        let results = &found.results;
        let names = self.cooling_face_names(source);
        let in_target =
            |body: &StudyBody| target.bodies.iter().any(|other| other.body == body.body);
        // By the face's name, in the faces' order: the area and the heat, and
        // the warmth by area.
        let mut rows: Vec<(FaceName, [f64; 3])> = Vec::new();
        let mut left_out = 0;
        for face in &results.faces {
            let name = names
                .get(face.body as usize)
                .and_then(|faces| faces.get(face.face as usize))
                .and_then(|names| names.first())
                .and_then(|name| name.parse::<FaceName>().ok())
                .filter(|_| in_target(&source.bodies[face.body as usize]));
            let Some(name) = name else {
                left_out += 1;
                continue;
            };
            let heat = face.air + if radiation { face.radiated } else { 0.0 };
            let own = [
                face.area * 1e-6,
                heat,
                face.area * 1e-6 * (face.mean - results.ambient),
            ];
            match rows.iter_mut().find(|(known, _)| *known == name) {
                Some((_, sum)) => sum.iter_mut().zip(own).for_each(|(s, v)| *s += v),
                None => rows.push((name, own)),
            }
        }
        let prefix = format!("{cooling} air ");
        let mut study = target.clone();
        let before = study.thermal.len();
        study.thermal.retain(|condition| {
            let number = condition.name.strip_prefix(&prefix);
            !number.is_some_and(|n| n.parse::<usize>().is_ok())
        });
        let replaced = before - study.thermal.len();
        let mut conditions = 0;
        for (face, [area, heat, warmth]) in rows {
            let coefficient = heat / warmth;
            // As warm as the air on the whole, or warmed by it.
            if (warmth / area).abs() < 1e-3 || !(coefficient.is_finite() && coefficient > 0.0) {
                left_out += 1;
                continue;
            }
            conditions += 1;
            study.thermal.push(StudyThermal {
                name: format!("{prefix}{conditions}"),
                at: Entities {
                    faces: vec![face],
                    ..Entities::default()
                },
                bodies: Vec::new(),
                time_table: Vec::new(),
                kind: ThermalSpec::Convection {
                    coefficient,
                    ambient: results.ambient,
                },
            });
        }
        if conditions == 0 {
            return Err(invalid(format!(
                "{cooling} has no heat transfer coefficient for {thermal}: none of its faces with one is on the thermal study's bodies"
            )));
        }
        self.edit_simulation_study(thermal, study)?;
        Ok(UsedCoefficients {
            conditions,
            replaced,
            faces: conditions,
            left_out,
        })
    }
}

impl CoolingSolveJob {
    /// The study's name.
    pub fn study(&self) -> &str {
        &self.name
    }

    /// Whether the solver may use the GPU (the user's preference).
    pub fn set_gpu(&mut self, allowed: bool) {
        self.gpu = allowed;
    }

    /// Asks the job to stop: soon after it ends with what there is, or with
    /// "the analysis was canceled" when the air has not yet passed the
    /// bodies.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// How far it is; none before it steps.
    pub fn progress(&self) -> Option<Progress> {
        *lock(&self.progress)
    }

    /// Solves on this thread.
    pub fn run(&self) -> Result<CoolingReport, String> {
        let name = &self.name;
        let report = |progress: Progress| *lock(&self.progress) = Some(progress);
        let control = Control::none()
            .with_cancel(&self.cancel)
            .with_progress(&report)
            .with_gpu(self.gpu);
        let results = mitcad_flow::solve_cooling(&self.problem, &control)
            .map(Arc::new)
            .map_err(|e| format!("{name}: {}", e.of_air()))?;
        let file = match &self.folder {
            Some(folder) => Some(
                folder
                    .write_cooling(&self.key, &results)
                    .map_err(|e| format!("{name}: the results cannot be cached: {e}"))?,
            ),
            None => None,
        };
        self.session.put(
            self.id,
            StudyCoolingResults {
                key: self.key.clone(),
                results: Arc::clone(&results),
            },
        );
        Ok(CoolingReport {
            results,
            key: self.key.clone(),
            from_cache: false,
            file,
        })
    }
}
