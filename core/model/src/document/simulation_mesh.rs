// SPDX-License-Identifier: MIT
//! A study's mesh before its solve (mitcad#6149): made on its own (Generate
//! Mesh), so that it can be looked at first and is used by the solve when
//! nothing it depends on has changed, and estimated for sizes that are only
//! typed (Mesh Settings).
//!
//! A mesh depends on a body's shape, where it is placed and the study's
//! sizes, and on nothing else of the study but the areas its loads act on,
//! which it is finer on (mitcad#6151): another load, a support or a
//! material changed keeps it. The meshes are the session's, the last of each study,
//! as its results are.
//!
//! The estimate reads the sizes the mesher would use on each body's
//! surface (`mitcad_tetmesh::diagnosis::size_report`) and counts their
//! elements without meshing. It holds copies of the bodies that share
//! nothing with the document's, so it runs on any thread while the design
//! is worked on.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use mitcad_fea::{Mesh, SystemEstimate};
use mitcad_tetmesh::diagnosis::{elements_of_size, elements_of_volume_and_area, size_report_until};
use mitcad_tetmesh::{MeshControl, MeshInfo};

use super::simulation_conditions::finer_on_areas;
use super::{Document, JobBody, ModelError, SimulationResults, SimulationSolveJob, invalid};
use crate::datum::DatumPlane;
use crate::fingerprint::Fingerprint;
use crate::kernel::Kernel;
use crate::monitor::RecomputeMonitor;
use crate::notice::FeatureError;
use crate::simulation::mesher::{self, AnalysisBody};
use crate::simulation::meshing::MeshingProgress;
use crate::simulation::problem::{
    BodyInput, BodyMesh, join_bodies, solver_material, solver_settings,
};
use crate::simulation::structural::{self, SheetMidSurface};
use crate::simulation::study_identity::StudyId;
use crate::simulation::{MeshSettings, SimulationStudy, StudyBody, StudyKind, drop, eigen};

/// The elements above which the count is no longer read from the surface:
/// such a mesh is far past what a solve takes, and a surface divided that
/// finely would itself take long to make.
const MOST_COUNTED: f64 = 5.0e6;

/// A body meshed by Generate Mesh.
#[derive(Debug, Clone)]
struct GeneratedBody {
    /// Its name in the study as it was meshed.
    name: String,
    /// What its mesh depends on.
    key: u128,
    mesh: Arc<(BodyMesh, MeshInfo)>,
}

/// A study's mesh made without solving it.
#[derive(Debug, Clone, Default)]
pub struct GeneratedMesh {
    bodies: Vec<GeneratedBody>,
    /// The bodies the study has as beams and shells, which are divided in
    /// the solve: not in the mesh.
    pub idealised: Vec<String>,
}

impl GeneratedMesh {
    /// The meshed bodies' names, by the mesh's body index.
    pub fn names(&self) -> Vec<String> {
        self.bodies.iter().map(|b| b.name.clone()).collect()
    }

    /// Every body's mesh as one, as the solve joins them.
    pub fn joined(&self) -> Result<Mesh, String> {
        let inputs = self
            .bodies
            .iter()
            .map(|b| BodyInput {
                name: b.name.clone(),
                material: mitcad_fea::Material::default(),
                mesh: b.mesh.0.clone(),
            })
            .collect();
        Ok(join_bodies(inputs)?.mesh)
    }

    /// The checks after meshing, as the results keep them
    /// (`simulation::mesh_info_json`).
    pub fn info(&self) -> serde_json::Value {
        let infos: Vec<(String, MeshInfo)> = self
            .bodies
            .iter()
            .map(|b| (b.name.clone(), b.mesh.1.clone()))
            .collect();
        crate::simulation::mesh_info_json(&infos)
    }

    pub fn nodes(&self) -> usize {
        self.bodies.iter().map(|b| b.mesh.0.mesh.nodes.len()).sum()
    }

    pub fn elements(&self) -> usize {
        self.bodies
            .iter()
            .map(|b| b.mesh.0.mesh.elements.len())
            .sum()
    }
}

/// The session's meshes made without a solve, by the study's identity
/// (mitcad#7414).
#[derive(Default)]
struct GeneratedMeshes {
    by_study: Mutex<HashMap<StudyId, Arc<GeneratedMesh>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A study's mesh asked for: the one it has when it is current, else the
/// job that makes it.
pub enum PreparedMesh {
    Current(Arc<GeneratedMesh>),
    Job(Box<SimulationMeshJob>),
}

/// A body of a mesh job in the study's order.
struct MeshJobBody {
    key: u128,
    body: JobBody,
    /// How the study models it when not as a solid, with its sheet metal
    /// mid-surface.
    idealisation: Option<structural::Idealisation>,
    sheet: Option<SheetMidSurface>,
}

/// A study's meshing with everything it needs from the document: run once,
/// on any thread; its progress and cancel are a solve's.
pub struct SimulationMeshJob {
    bodies: Mutex<Option<Vec<MeshJobBody>>>,
    /// Meshes the bodies as the solve does.
    mesher: SimulationSolveJob,
    /// About how many elements the bodies take at their largest size.
    about: f64,
    /// The study its mesh is kept for (mitcad#7414).
    id: StudyId,
    store: Arc<GeneratedMeshes>,
}

impl SimulationMeshJob {
    /// The study's name.
    pub fn study(&self) -> &str {
        self.mesher.study()
    }

    /// Asks the job to stop soon after.
    pub fn cancel(&self) {
        self.mesher.cancel();
    }

    /// The bodies done, and what the mesher is doing to the one under way
    /// (mitcad#6747).
    pub fn progress(&self) -> MeshingProgress {
        self.mesher.meshing()
    }

    /// About how many elements the mesh will have, known before it runs: the
    /// bodies' volume in elements of the largest size, or their area where
    /// the walls are thinner than those (mitcad#7099). The mesh may have
    /// fewer (mitcad#7085) or more. The estimate ([`MeshEstimateJob`]) reads
    /// the smaller sizes and each wall on the surfaces too.
    pub fn about_elements(&self) -> f64 {
        self.about
    }

    /// Meshes the bodies and keeps the mesh for the study's solve.
    pub fn run(&self) -> Result<Arc<GeneratedMesh>, String> {
        let name = self.study().to_owned();
        let bodies = lock(&self.bodies)
            .take()
            .ok_or_else(|| format!("{name}: this mesh has been made already"))?;
        let mut keys = Vec::with_capacity(bodies.len());
        let mut solids = Vec::with_capacity(bodies.len());
        let mut idealised = Vec::new();
        for MeshJobBody {
            key,
            body,
            idealisation,
            sheet,
        } in bodies
        {
            let body = self
                .mesher
                .read_body(body)
                .map_err(|e| format!("{name}: {e}"))?;
            // A beam, or a shell whose middle surface is found, is divided
            // by the solve.
            if let (Some(kind), JobBody::ToMesh { name, body, .. }) = (idealisation, &body)
                && structural::stays_solid(body, kind, sheet.as_ref()).is_none()
            {
                idealised.push(name.clone());
                continue;
            }
            keys.push(key);
            solids.push(body);
        }
        if solids.is_empty() {
            return Err(format!(
                "{name}: its bodies are beams and shells, which the solve divides; there is no mesh to make first"
            ));
        }
        let (inputs, infos) = self
            .mesher
            .mesh_only(solids)
            .map_err(|e| format!("{name}: {e}"))?;
        let bodies = keys
            .into_iter()
            .zip(inputs)
            .zip(infos)
            .map(|((key, input), (_, info))| GeneratedBody {
                name: input.name,
                key,
                mesh: Arc::new((input.mesh, info)),
            })
            .collect();
        let mesh = Arc::new(GeneratedMesh { bodies, idealised });
        lock(&self.store.by_study).insert(self.id, Arc::clone(&mesh));
        Ok(mesh)
    }
}

/// A body's element count before it is meshed.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshEstimateBody {
    pub name: String,
    /// About how many: the mesh may have fewer or more.
    pub elements: f64,
    /// Counting stopped there: the sizes ask for that many or more.
    pub at_least: bool,
    /// Why there is none, in words; the count is 0 then.
    pub refused: Option<String>,
}

/// What a study's mesh would be with the sizes asked about.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshEstimate {
    /// The bodies meshed, in the study's order.
    pub bodies: Vec<MeshEstimateBody>,
    /// The study's beams and shells, which are not in the count.
    pub idealised: Vec<String>,
    pub elements: f64,
    pub at_least: bool,
    /// The nodes of so many elements, about.
    pub nodes: f64,
    /// The bytes the solve needs, about; none for an analysis that does not
    /// solve on this mesh (a topology study).
    pub needed: Option<f64>,
    /// The bytes the solver may use.
    pub limit: u64,
    /// The time a drop study solves and how long that takes on this
    /// computer (mitcad#6432).
    pub impact: Option<mitcad_fea::impact::Estimate>,
}

impl MeshEstimate {
    /// Whether the solve fits in the memory it may use.
    pub fn fits(&self) -> bool {
        self.needed.is_none_or(|needed| needed <= self.limit as f64)
    }
}

/// A body of an estimate: its name with its shape, or why it cannot be read.
type EstimateShape<K> = (String, Result<<K as Kernel>::Shape, String>, MeshSettings);

/// An estimate with everything it needs from the document: run on any
/// thread.
pub struct MeshEstimateJob<K: Kernel> {
    study: SimulationStudy,
    /// The study with its loads' areas in the design, when it has any
    /// (mitcad#6151); the bodies are then where the design has them.
    areas: Option<SimulationStudy>,
    bodies: Vec<EstimateShape<K>>,
    idealised: Vec<String>,
    /// Each body's material, for how long a drop study takes to solve
    /// (mitcad#6432).
    materials: Vec<mitcad_fea::Material>,
    /// Cancels the count (mitcad#6426).
    control: MeshControl,
    /// Stops the kernel's reading of a body.
    monitor: Arc<RecomputeMonitor>,
}

/// A body's elements before it is meshed.
struct Counted {
    elements: f64,
    /// Counting stopped there: the sizes ask for that many or more.
    at_least: bool,
    /// The smallest size something asks for; none when all are of about the
    /// same size, or the surface was not read.
    smallest: Option<f64>,
}

/// A body's refusal once the estimate was cancelled.
const ESTIMATE_CANCELLED: &str = "the estimate was canceled";

impl<K: Kernel> MeshEstimateJob<K> {
    /// Asks a running [`run`](Self::run) to stop: it looks between bodies
    /// and between the stages of each body's count, and the bodies it did
    /// not count are refused with "the estimate was canceled".
    pub fn cancel(&self) {
        self.control.cancel();
        self.monitor.cancel();
    }

    /// Whether [`cancel`](Self::cancel) was called.
    pub fn is_cancelled(&self) -> bool {
        self.control.is_cancelled()
    }

    /// Counts the elements of every body.
    pub fn run(&self, kernel: &K) -> MeshEstimate {
        let read: Vec<(&String, Result<AnalysisBody, String>)> = self
            .bodies
            .iter()
            .map(|(name, shape, settings)| {
                if self.control.is_cancelled() {
                    return (name, Err(ESTIMATE_CANCELLED.to_owned()));
                }
                let body = shape
                    .clone()
                    .and_then(|shape| {
                        kernel.interruptible(&self.monitor, || {
                            mesher::analysis_body(kernel, &shape, settings)
                        })
                    })
                    .map_err(|why| {
                        if self.control.is_cancelled() {
                            ESTIMATE_CANCELLED.to_owned()
                        } else {
                            why
                        }
                    })
                    .map(|mut body| {
                        if let Some(areas) = &self.areas {
                            finer_on_areas(areas, &mut body);
                        }
                        body
                    });
                (name, body)
            })
            .collect();
        let counted: Vec<Result<Counted, String>> = std::thread::scope(|scope| {
            let counts: Vec<_> = read
                .iter()
                .map(|(_, body)| {
                    let control = &self.control;
                    scope.spawn(move || count_elements(body.as_ref(), control))
                })
                .collect();
            counts
                .into_iter()
                .map(|count| {
                    count.join().unwrap_or_else(|_| {
                        Err("the sizes on its surface could not be read".to_owned())
                    })
                })
                .collect()
        });
        let impact = self.impact(&read, &counted);
        let bodies = read
            .iter()
            .zip(counted)
            .map(|((name, _), count)| {
                let (elements, at_least, refused) = match count {
                    Ok(count) => (count.elements, count.at_least, None),
                    Err(why) => (0.0, false, Some(why)),
                };
                MeshEstimateBody {
                    name: (*name).clone(),
                    elements,
                    at_least,
                    refused,
                }
            })
            .collect();
        MeshEstimate {
            impact,
            ..self.total(bodies)
        }
    }

    /// The time a drop study solves and the time that takes (mitcad#6432);
    /// none for another study, and while a body cannot be read.
    fn impact(
        &self,
        read: &[(&String, Result<AnalysisBody, String>)],
        counted: &[Result<Counted, String>],
    ) -> Option<mitcad_fea::impact::Estimate> {
        if self.study.kind != StudyKind::Drop {
            return None;
        }
        let outlines = read
            .iter()
            .zip(counted)
            .zip(&self.materials)
            .map(|(((_, body), count), material)| {
                let (body, count) = (body.as_ref().ok()?, count.as_ref().ok()?);
                Some(drop::Outline::of(
                    body,
                    count.elements,
                    count.smallest,
                    material.clone(),
                ))
            })
            .collect::<Option<Vec<_>>>()?;
        drop::estimate(&self.study, &outlines)
    }

    /// The bodies' counts with what the study's solve needs for them.
    fn total(&self, bodies: Vec<MeshEstimateBody>) -> MeshEstimate {
        let elements: f64 = bodies.iter().map(|b| b.elements).sum();
        let settings = solver_settings(&self.study);
        let components = if self.study.kind == StudyKind::Thermal {
            1
        } else {
            3
        };
        let system = SystemEstimate::of(elements, components);
        let modes = |default: usize| self.study.eigen.modes.unwrap_or(default);
        let modal = |count: usize| system.eigen(count).max(system.shapes(count));
        let needed = match self.study.kind {
            // The modes of a frequency range are not known before it is
            // solved, which checks them again.
            StudyKind::Modal => Some(modal(modes(eigen::DEFAULT_MODES))),
            StudyKind::Buckling => Some(modal(modes(eigen::DEFAULT_BUCKLING_MODES))),
            // Every mode up to twice its highest frequency (mitcad#6433).
            StudyKind::Vibration => {
                Some(system.eigen(crate::simulation::vibration::ESTIMATED_MODES))
            }
            // Solved on a grid of its own.
            StudyKind::Topology => None,
            // No system of equations is solved, but the moments are kept
            // (mitcad#6432).
            StudyKind::Drop => Some(drop::memory(&self.study, elements, system.nodes)),
            _ => Some(system.solve(settings.choice)),
        };
        MeshEstimate {
            at_least: bodies.iter().any(|b| b.at_least),
            bodies,
            idealised: self.idealised.clone(),
            elements,
            nodes: system.nodes,
            needed,
            limit: settings.memory_limit,
            impact: None,
        }
    }
}

/// About how many elements a body gets when its largest size alone makes its
/// mesh, known at once. Smaller sizes on its surface make more, which only
/// [`count_elements`] tells.
fn elements_at_largest(body: &AnalysisBody) -> f64 {
    let size = body
        .sizes
        .max_size
        .unwrap_or_else(|| body.surface.triangulation.diagonal() / 20.0);
    elements_of_size(&body.surface, size)
}

/// About how many elements a body's sizes give, and whether counting stopped
/// there.
fn count_elements(
    body: Result<&AnalysisBody, &String>,
    control: &MeshControl,
) -> Result<Counted, String> {
    let body = body.map_err(|e| FeatureError::from_text(e).message)?;
    // The sizes on its surface ask for more than its largest size does.
    let at_largest = elements_at_largest(body);
    if at_largest > MOST_COUNTED {
        return Ok(Counted {
            elements: at_largest,
            at_least: true,
            smallest: None,
        });
    }
    let report = size_report_until(&body.surface, &body.sizes, control).map_err(|e| {
        if control.is_cancelled() {
            ESTIMATE_CANCELLED.to_owned()
        } else {
            e.to_string()
        }
    })?;
    // When the count is not of the whole mesh, its mean size is not the
    // mesh's either: then the least size the mesher may use.
    let partly = report.expected.capped || report.refused.is_some();
    Ok(Counted {
        elements: report.expected.elements,
        at_least: report.expected.capped,
        smallest: report
            .smallest
            .or(partly.then_some(report.floor))
            .filter(|size| size.is_finite() && *size > 0.0),
    })
}

impl<K: Kernel> Document<K> {
    /// What a study body's mesh depends on: its shape, its place, the
    /// study's sizes on it and the areas its loads act on.
    fn simulation_mesh_key(&self, study: &SimulationStudy, body: &StudyBody) -> u128 {
        let mut key = Fingerprint::new("simulation mesh");
        key.str(&body.body.to_string());
        key.u128(self.body_version(body.body).unwrap_or(0));
        let placement = self.simulation_body_placement(body);
        for value in placement
            .linear
            .iter()
            .flatten()
            .chain(&placement.translation)
        {
            key.f64(*value);
        }
        let sizes = study.mesh_for_body(body.body);
        key.str(&serde_json::to_string(&sizes).expect("mesh settings always serialize"));
        // Finer on the loads' areas (mitcad#6151).
        if study.loads.iter().any(|load| load.area.is_some()) {
            let mut placed = study.clone();
            self.apply_simulation_conditions(&mut placed);
            for load in &placed.loads {
                if let Some(area) = &load.area {
                    key.str(&format!("{:?} {:?}", load.at.faces, area.applied));
                }
            }
        }
        // Finer where a drop study's ball hits it (mitcad#6432).
        if study.kind == StudyKind::Drop
            && let Some(ball) = &study.drop.ball
        {
            key.str(&format!("{:?} {:?} {}", ball.at, ball.point, ball.radius()));
        }
        // Finer under the heads of bolt connectors (mitcad#6634).
        key.str(&crate::simulation::bolt_mesh::heads_text(study));
        key.finish()
    }

    /// Gives a copy of the design ([`Document::fork`]) the mesh a study has.
    pub(super) fn hand_over_mesh(&self, to: &Document<K>, study: StudyId) {
        let store = self.side_cache::<GeneratedMeshes>();
        let mesh = lock(&store.by_study).get(&study).cloned();
        if let Some(mesh) = mesh {
            lock(&to.side_cache::<GeneratedMeshes>().by_study).insert(study, mesh);
        }
    }

    /// The mesh Generate Mesh made of a study's body, when it is still the
    /// body's.
    pub(super) fn kept_simulation_mesh(
        &self,
        study: &SimulationStudy,
        body: &StudyBody,
    ) -> Option<Arc<(BodyMesh, MeshInfo)>> {
        let store = self.side_cache::<GeneratedMeshes>();
        let mesh = lock(&store.by_study).get(&study.identity.id()).cloned()?;
        let key = self.simulation_mesh_key(study, body);
        mesh.bodies
            .iter()
            .find(|b| b.key == key)
            .map(|b| Arc::clone(&b.mesh))
    }

    /// The mesh made for a study without solving it, while it is current:
    /// every body of the study is in it as it is now, and no other.
    pub fn generated_simulation_mesh(&self, name: &str) -> Option<Arc<GeneratedMesh>> {
        let study = self.simulation_study(name).ok()?;
        let store = self.side_cache::<GeneratedMeshes>();
        let mesh = lock(&store.by_study).get(&study.identity.id()).cloned()?;
        let mut at = mesh.bodies.iter();
        let mut left_out = 0;
        for body in &study.bodies {
            self.body_shape(body.body)?;
            let key = self.simulation_mesh_key(study, body);
            // A beam or a shell is not in it.
            let mut rest = at.clone();
            if rest.next().is_some_and(|b| b.key == key) {
                at = rest;
            } else if structural::idealisation_of(study, body.body).is_some() {
                left_out += 1;
            } else {
                return None;
            }
        }
        (at.next().is_none() && left_out == mesh.idealised.len()).then_some(mesh)
    }

    /// Generate Mesh: a study's bodies meshed without solving it. Nothing
    /// but its bodies is needed, so a study without a support or a load has
    /// its mesh too.
    pub fn prepare_simulation_mesh(&self, name: &str) -> Result<PreparedMesh, ModelError> {
        let study = self.simulation_study(name)?;
        if !study.kind.is_meshed() {
            return Err(invalid(format!(
                "{name} is calculated without a mesh, so there is none to make"
            )));
        }
        let gone = self.gone_simulation_bodies(study);
        if !gone.is_empty() {
            return Err(invalid(format!(
                "{name} cannot be meshed: {}",
                gone.join("; ")
            )));
        }
        if let Some(mesh) = self.generated_simulation_mesh(name) {
            return Ok(PreparedMesh::Current(mesh));
        }
        let sheets = if study.idealisations.is_empty() {
            Vec::new()
        } else {
            self.simulation_sheet_mid_surfaces(study)
        };
        let areas = self.study_on_areas(study).map(Arc::new);
        let bodies: Vec<MeshJobBody> = study
            .bodies
            .iter()
            .enumerate()
            .map(|(index, body)| MeshJobBody {
                key: self.simulation_mesh_key(study, body),
                // As the solve's own mesh (mitcad#6151); a body that did not
                // change keeps its mesh.
                body: self.job_body(study, body, mitcad_fea::Material::default(), areas.as_ref()),
                idealisation: structural::idealisation_of(study, body.body),
                sheet: sheets.get(index).cloned().flatten(),
            })
            .collect();
        // As the estimate counts: a beam or a shell is not in it.
        let about: f64 = study
            .bodies
            .iter()
            .filter(|body| structural::idealisation_of(study, body.body).is_none())
            .map(|body| self.about_elements_of(study, body))
            .sum();
        Ok(PreparedMesh::Job(Box::new(SimulationMeshJob {
            about,
            bodies: Mutex::new(Some(bodies)),
            mesher: SimulationSolveJob::with_bodies(
                study.clone(),
                String::new(),
                Vec::new(),
                None,
                Arc::new(SimulationResults::default()),
            ),
            id: study.identity.id(),
            store: self.side_cache::<GeneratedMeshes>(),
        })))
    }

    /// A body of a solve's or a meshing's job: a copy of its shape where the
    /// design has it, whose surface the job reads (mitcad#6426), finer on
    /// the areas in `areas` (mitcad#6151), with the study's sizes for it
    /// (mitcad#3881) and the mesh Generate Mesh made of it (mitcad#6149).
    pub(super) fn job_body(
        &self,
        study: &SimulationStudy,
        body: &StudyBody,
        material: mitcad_fea::Material,
        areas: Option<&Arc<SimulationStudy>>,
    ) -> JobBody {
        let name = self.simulation_body_label(study, body);
        let shape = self
            .simulation_body_shape(body)
            .unwrap_or_else(|| Err("it is gone".to_owned()))
            .map_err(|e| format!("it cannot be placed where its component is: {e}"))
            .and_then(|shape| self.copied_for_estimate(&shape));
        let shape = match shape {
            Ok(shape) => shape,
            Err(why) => return JobBody::Refused { name, why },
        };
        let sizes = study.mesh_for_body(body.body);
        let areas = areas.cloned();
        JobBody::ToRead {
            name,
            material,
            read: self.job_reading(vec![shape], move |kernel, shapes, _| {
                let mut analysis = mesher::analysis_body(kernel, &shapes[0], &sizes)?;
                if let Some(areas) = &areas {
                    finer_on_areas(areas, &mut analysis);
                }
                Ok(analysis)
            }),
            kept: self.kept_simulation_mesh(study, body),
        }
    }

    /// About how many elements a body takes at its largest size, as
    /// [`elements_at_largest`] counts them, without its surface; 0 when the
    /// kernel cannot measure it.
    fn about_elements_of(&self, study: &SimulationStudy, body: &StudyBody) -> f64 {
        let Some(shape) = self.body_shape(body.body) else {
            return 0.0;
        };
        let kernel = self.kernel();
        let size = study.mesh_for_body(body.body).max_size.or_else(|| {
            let bounds = kernel.bounding_box(shape).ok()??;
            Some(mitcad_vec3::distance(bounds.min, bounds.max) / 20.0)
        });
        let (volume, area) = kernel
            .mass_properties(shape)
            .map_or((0.0, 0.0), |m| (m.volume.abs(), m.area.abs()));
        size.filter(|size| *size > 0.0)
            .map_or(0.0, |size| elements_of_volume_and_area(volume, area, size))
    }

    /// What a study's mesh would be, with `mesh` instead of its own sizes
    /// when given: the job that counts it. The bodies are copied here, so
    /// that nothing the document does to them meanwhile is read there
    /// ([`Kernel::detach_all`]).
    pub fn prepare_simulation_mesh_estimate(
        &self,
        name: &str,
        mesh: Option<MeshSettings>,
    ) -> Result<MeshEstimateJob<K>, ModelError> {
        let mut study = self.simulation_study(name)?.clone();
        if !study.kind.is_meshed() {
            return Err(invalid(format!("{name} is calculated without a mesh")));
        }
        if let Some(mesh) = mesh {
            study.mesh = mesh;
            self.check_study_itself(&study).map_err(invalid)?;
        }
        let areas = self.study_on_areas(&study);
        let mut bodies = Vec::new();
        let mut idealised = Vec::new();
        let mut materials = Vec::new();
        for body in &study.bodies {
            let body_name = self.simulation_body_label(&study, body);
            if structural::idealisation_of(&study, body.body).is_some() {
                idealised.push(body_name);
                continue;
            }
            // A body's place changes no count, but an area is where the
            // design has it.
            let shape = if areas.is_some() {
                self.simulation_body_shape(body)
                    .unwrap_or_else(|| Err("it is gone".to_owned()))
                    .and_then(|shape| self.copied_for_estimate(&shape))
            } else {
                self.body_shape(body.body)
                    .ok_or_else(|| "it is gone".to_owned())
                    .and_then(|shape| self.copied_for_estimate(shape))
            };
            bodies.push((body_name, shape, study.mesh_for_body(body.body)));
            materials.push(solver_material(self.simulation_material(&study, body)));
        }
        Ok(MeshEstimateJob {
            study,
            areas,
            bodies,
            idealised,
            materials,
            control: MeshControl::new(),
            monitor: Arc::new(RecomputeMonitor::new()),
        })
    }

    /// A copy of a shape another thread may read: cut by a plane through
    /// its middle, it is always one the kernel copies.
    pub(super) fn copied_for_estimate(&self, shape: &K::Shape) -> Result<K::Shape, String> {
        let bounds = self
            .kernel()
            .bounding_box(shape)
            .map_err(|e| format!("its size could not be measured: {e}"))?
            .ok_or_else(|| "it is empty".to_owned())?;
        let middle = [0, 1, 2].map(|k| (bounds.min[k] + bounds.max[k]) / 2.0);
        let plane = DatumPlane::on_plane(middle, [0.0, 0.0, 1.0]);
        let copy = self
            .kernel()
            .detach_all(&[(shape, plane)])
            .pop()
            .unwrap_or(Ok(None))
            .map_err(|e| e.to_string())?;
        Ok(copy.unwrap_or_else(|| shape.clone()))
    }
}
