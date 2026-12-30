// SPDX-License-Identifier: MIT
//! A study's mesh before its solve in the API (mitcad#6149,
//! `mitcad_model::document::simulation_mesh`): the command
//! `mesh_simulation_study` (Generate Mesh), the query
//! `simulation_mesh_estimate` (Mesh Settings' element count), and
//! `simulation_mesh` of a mesh made without a solve. See
//! `reference/simulation.md`, "Simulation: load cases, forces and
//! reactions".

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_fea::Mesh;
use mitcad_fea::quality::{quality_surface, worst_elements};
use mitcad_model::kernel::Kernel;
use mitcad_model::simulation::MeshSettings;
use mitcad_model::simulation::meshing::{MeshStep, MeshingProgress};
use mitcad_model::{
    Document, GeneratedMesh, MeshEstimate, MeshEstimateJob, PreparedMesh, SimulationMeshJob,
};

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum SimulationMeshCommand {
        // Generate Mesh: the study's bodies meshed and not solved.
        "mesh_simulation_study" => MeshSimulationStudy {
            name: String,
        },
    }
}

pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: SimulationMeshCommand,
) -> Result<Value, ApiError> {
    match command {
        SimulationMeshCommand::MeshSimulationStudy { name } => prepare(doc, name)?.run(),
    }
}

/// `mesh_simulation_study` prepared on the document's thread: `run` meshes
/// on any thread and answers as the command does, `progress` and `cancel`
/// work while it runs.
pub struct PreparedMeshing {
    name: String,
    mesh: PreparedMesh,
}

fn prepare<K: Kernel>(doc: &Document<K>, name: String) -> Result<PreparedMeshing, ApiError> {
    let mesh = doc.prepare_simulation_mesh(&name)?;
    Ok(PreparedMeshing { name, mesh })
}

/// Prepares `{"cmd": "mesh_simulation_study", ...}` (its fields).
pub fn prepare_simulation_mesh<K: Kernel>(
    doc: &Document<K>,
    request: &str,
) -> Result<PreparedMeshing, ApiError> {
    let request = super::read_json(request)?;
    super::unfinished::refuse_command(doc, &request)?;
    let command: SimulationMeshCommand = super::parse(request, "command")?;
    match command {
        SimulationMeshCommand::MeshSimulationStudy { name } => prepare(doc, name),
    }
}

impl PreparedMeshing {
    fn job(&self) -> Option<&SimulationMeshJob> {
        match &self.mesh {
            PreparedMesh::Job(job) => Some(job),
            PreparedMesh::Current(_) => None,
        }
    }

    /// Meshes, or takes the study's mesh when nothing it depends on has
    /// changed.
    pub fn run(&self) -> Result<Value, ApiError> {
        let (mesh, from_cache) = match &self.mesh {
            PreparedMesh::Job(job) => (job.run().map_err(ApiError)?, false),
            PreparedMesh::Current(mesh) => (mesh.clone(), true),
        };
        let mut answer = brief(&mesh);
        answer["study"] = json!(self.name);
        answer["from_cache"] = json!(from_cache);
        answer["idealised"] = json!(mesh.idealised);
        Ok(answer)
    }

    /// Asks a running meshing to stop.
    pub fn cancel(&self) {
        if let Some(job) = self.job() {
            job.cancel();
        }
    }

    /// How far the meshing is ([`meshing_json`]), with `about_elements`,
    /// about how many elements the mesh will have by the bodies' volume and
    /// area; `null` when the study's mesh is taken as it is.
    pub fn progress(&self) -> Value {
        let Some(job) = self.job() else {
            return Value::Null;
        };
        let mut answer = meshing_json(&job.progress());
        answer["about_elements"] = json!(job.about_elements().round());
        answer
    }
}

/// How far a meshing is, for Generate Mesh and a solve's stage `mesh`
/// (mitcad#6747): `{"bodies": 2, "done": 1, "body": "Lid", "step": "refine",
/// "round": 3}`, the body under way with what is done to it. `body` is null
/// when none is, `step` in a stage without a name, and `round` is 0 where
/// the step does not count.
pub(crate) fn meshing_json(progress: &MeshingProgress) -> Value {
    let body = progress.body.as_ref();
    json!({
        "bodies": progress.bodies,
        "done": progress.done,
        "body": body.map(|b| b.name.as_str()),
        "step": body.and_then(|b| b.step).map(step_name),
        "round": body.map_or(0, |b| b.round),
    })
}

fn step_name(step: MeshStep) -> &'static str {
    match step {
        MeshStep::Surface => "surface",
        MeshStep::SurfaceSizing => "surface_sizing",
        MeshStep::Fill => "fill",
        MeshStep::Sizing => "sizing",
        MeshStep::Refine => "refine",
        MeshStep::Improve => "improve",
        MeshStep::Fit => "fit",
        MeshStep::Smooth => "smooth",
    }
}

/// A generated mesh in brief, as `simulation_results` gives a solved one's.
fn brief(mesh: &GeneratedMesh) -> Value {
    json!({
        "nodes": mesh.nodes(),
        "elements": mesh.elements(),
        "bodies": mesh.info()["bodies"],
    })
}

/// What `simulation_mesh` gives of a mesh: its outside valued by the
/// elements' quality, the element edges and the worst elements.
pub(crate) fn surface_json(mesh: &Mesh, bodies: &[String], worst: usize) -> Value {
    let surface = quality_surface(mesh);
    let worst: Vec<Value> = worst_elements(mesh, worst)
        .iter()
        .map(|quality| {
            json!({
                "body": bodies.get(quality.body),
                "radius_ratio": quality.radius_ratio,
                "min_dihedral": quality.min_dihedral,
                "max_dihedral": quality.max_dihedral,
                "at": quality.centre,
            })
        })
        .collect();
    let field = &surface.field;
    let points: Vec<f64> = field.points.iter().flatten().copied().collect();
    let triangles: Vec<u32> = field.triangles.iter().flatten().copied().collect();
    let edges: Vec<u32> = surface.edges.iter().flatten().copied().collect();
    json!({
        "load_case": Value::Null,
        "quantity": "element_quality",
        "unit": "",
        "scale": 0.0,
        "min": field.min,
        "max": field.max,
        "points": points,
        "values": field.values,
        "triangles": triangles,
        "edges": edges,
        "worst": worst,
    })
}

/// `simulation_mesh` of a mesh made without a solve: `meshed` true and
/// `solved` false, no `solver`; without its surface when `only_brief`.
pub(crate) fn generated_json(
    study: &str,
    mesh: &GeneratedMesh,
    worst: usize,
    only_brief: bool,
) -> Result<Value, ApiError> {
    let mut answer = if only_brief {
        json!({})
    } else {
        surface_json(&mesh.joined().map_err(ApiError)?, &mesh.names(), worst)
    };
    answer["study"] = json!(study);
    answer["solved"] = json!(false);
    answer["meshed"] = json!(true);
    answer["current"] = json!(true);
    answer["mesh"] = brief(mesh);
    Ok(answer)
}

/// The `simulation_mesh_estimate` query: how many elements a study's sizes
/// give, before any mesh.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct EstimateQuery {
    study: String,
    /// Mesh settings in their file form instead of the study's.
    #[serde(default)]
    mesh: Option<MeshSettings>,
}

fn estimate_answer(study: &str, estimate: &MeshEstimate) -> Value {
    let whole = |value: f64| value.round() as u64;
    let bodies: Vec<Value> = estimate
        .bodies
        .iter()
        .map(|body| {
            json!({
                "name": body.name,
                "elements": whole(body.elements),
                "at_least": body.at_least,
                "refused": body.refused,
            })
        })
        .collect();
    json!({
        "study": study,
        "elements": whole(estimate.elements),
        "at_least": estimate.at_least,
        "nodes": whole(estimate.nodes),
        "bodies": bodies,
        "idealised": estimate.idealised,
        "memory": {
            "needed": estimate.needed.map(whole),
            "limit": estimate.limit,
        },
        "fits": estimate.fits(),
        // The time a drop study's solve takes (mitcad#6432).
        "solve": super::simulation_drop::estimate_json(estimate.impact.as_ref()),
    })
}

pub(crate) fn estimate_json<K: Kernel>(
    doc: &Document<K>,
    query: EstimateQuery,
) -> Result<Value, ApiError> {
    let job = doc.prepare_simulation_mesh_estimate(&query.study, query.mesh)?;
    Ok(estimate_answer(&query.study, &job.run(doc.kernel())))
}

/// `simulation_mesh_estimate` prepared on the document's thread: it holds
/// copies of the bodies, so `run` counts on any thread while the design is
/// worked on.
pub struct PreparedMeshEstimate<K: Kernel> {
    study: String,
    job: MeshEstimateJob<K>,
}

impl<K: Kernel> PreparedMeshEstimate<K> {
    /// Answers as the query does.
    pub fn run(&self, kernel: &K) -> Value {
        estimate_answer(&self.study, &self.job.run(kernel))
    }

    /// Asks a running [`run`](Self::run) to stop soon (mitcad#6426): the
    /// bodies it did not count are refused with "the estimate was
    /// canceled".
    pub fn cancel(&self) {
        self.job.cancel();
    }
}

/// Prepares `{"study": ..., "mesh": ...}`, the query's fields.
pub fn prepare_simulation_mesh_estimate<K: Kernel>(
    doc: &Document<K>,
    request: &str,
) -> Result<PreparedMeshEstimate<K>, ApiError> {
    let request = super::read_json(request)?;
    super::unfinished::refuse_query(doc, &request)?;
    let query: EstimateQuery = super::parse(request, "query")?;
    let job = doc.prepare_simulation_mesh_estimate(&query.study, query.mesh)?;
    Ok(PreparedMeshEstimate {
        study: query.study,
        job,
    })
}
