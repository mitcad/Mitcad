// SPDX-License-Identifier: MIT
//! A study and its bodies' meshes as the solver's problem (no kernel): the
//! bodies' meshes joined into one (each body its own nodes), the
//! topological names of their faces, edges and vertices turned into the
//! mesh's tags, supports and loads into the solver's, the materials and
//! the load cases.

use std::collections::HashMap;

use mitcad_fea::{
    Axis, BodySetup, FeaError, GpuFailure, Load, LoadCase, LoadKind, Material, Mesh, Selection,
    SolverChoice, SolverSettings, StaticProblem, Support, SupportKind, Target,
};

use super::conditions::{self, ElasticDirection};
use super::{AxisSpec, Entities, LoadSpec, SimulationStudy, SolverMethod, SupportSpec};
use crate::ids::BodyUid;
use crate::topo::{EdgeName, FaceName, VertexName};

/// A body's mesh with the names of what its tags stand for: boundary face
/// tag `i` lies on face `faces[i]`, and so on.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BodyMesh {
    /// The mesh of the body alone (every element's body 0).
    pub mesh: Mesh,
    pub faces: Vec<FaceName>,
    /// Other names of tagged faces (a face with several names): the tag and
    /// the name.
    pub face_aliases: Vec<(u32, FaceName)>,
    pub edges: Vec<EdgeName>,
    pub vertices: Vec<VertexName>,
}

/// A body ready for the solver: its name, material and mesh.
#[derive(Debug, Clone, PartialEq)]
pub struct BodyInput {
    pub name: String,
    pub material: Material,
    pub mesh: BodyMesh,
}

/// A design material as the solver reads it: the density from g/cm³ to
/// t/mm³ (the solver's units with mm, N and MPa). A rubber
/// (mitcad#6434) that gives no Young's modulus or no Poisson's ratio below
/// 0.5 has its law's at a small stretch.
pub fn solver_material(material: &crate::material::Material) -> Material {
    let properties = &material.properties;
    let small = properties
        .rubber
        .as_ref()
        .and_then(|rubber| rubber.resolved(properties.poissons_ratio).ok())
        .map(|resolved| resolved.rubber.small_strain());
    Material {
        name: material.name.clone(),
        youngs_modulus: properties
            .youngs_modulus
            .or(small.map(|(youngs, _)| youngs)),
        poisson_ratio: match small {
            Some((_, nu)) => properties
                .poissons_ratio
                .filter(|given| *given < 0.5)
                .or(Some(nu)),
            None => properties.poissons_ratio,
        },
        density: Some(material.density * 1e-9),
        yield_strength: material.properties.yield_strength,
    }
}

/// The memory a study's solver may use with `free` bytes of the computer's
/// memory free (none: the computer does not say, and the airflow solver's
/// assumption stands): half of it, as the design, its mesh and other
/// programs need room beside the solver, and never less than the solver's
/// default.
pub fn solver_memory(free: Option<u64>) -> u64 {
    let free = free.unwrap_or(mitcad_flow::solve::MEMORY);
    (free / 2).max(SolverSettings::default().memory_limit)
}

/// The solver's settings of a study.
pub fn solver_settings(study: &SimulationStudy) -> SolverSettings {
    let defaults = SolverSettings::default();
    SolverSettings {
        choice: match study.solver.method {
            SolverMethod::Auto => SolverChoice::Auto,
            SolverMethod::Direct => SolverChoice::Direct,
            SolverMethod::Iterative => SolverChoice::Iterative,
        },
        tolerance: study.solver.tolerance.unwrap_or(defaults.tolerance),
        memory_limit: solver_memory(mitcad_flow::solve::free_memory()),
        ..defaults
    }
}

/// The size that decides how large a solve's system is, and so which one
/// needs less memory when it is larger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SizedBy {
    /// The mesh of the study's bodies.
    Elements,
    /// A topology study's voxels, which its optimised shape's mesh follows.
    TopologyVoxels,
    /// An infill optimisation's voxels.
    InfillVoxels,
}

/// Why a solve failed, in words. One refused as too large for the memory
/// also says what to change (mitcad#6762): the solver itself knows of no
/// Mesh Settings. So does one the computer had no memory left for
/// (mitcad#7364).
pub(super) fn solve_error(error: FeaError, sized_by: SizedBy) -> String {
    if error == FeaError::NoMemory {
        return match sized_by {
            SizedBy::Elements => {
                "the computer has too little free memory for this analysis: close other programs, or set a larger Element Size in Mesh Settings"
            }
            SizedBy::TopologyVoxels => {
                "the computer has too little free memory for this analysis: close other programs, or set a larger Voxel Size in Topology Settings"
            }
            SizedBy::InfillVoxels => {
                "the computer has too little free memory for this analysis: close other programs, or set a larger Voxel Size in Optimize Infill"
            }
        }
        .to_owned();
    }
    if error == FeaError::Gpu(GpuFailure::NeitherFits) {
        // The GPU was full and the computer had no room either
        // (mitcad#7295).
        return match sized_by {
            SizedBy::Elements => {
                "the model fits neither in the GPU's memory nor in the computer's free memory; a larger Element Size in Mesh Settings needs less"
            }
            SizedBy::TopologyVoxels => {
                "the model fits neither in the GPU's memory nor in the computer's free memory; a larger Voxel Size in Topology Settings needs less"
            }
            SizedBy::InfillVoxels => {
                "the model fits neither in the GPU's memory nor in the computer's free memory; a larger Voxel Size in Optimize Infill needs less"
            }
        }
        .to_owned();
    }
    let FeaError::TooLarge {
        dofs,
        needed,
        limit,
    } = error
    else {
        return error.to_string();
    };
    let needed = needed.div_ceil(1 << 20);
    let limit = limit / (1 << 20);
    match sized_by {
        SizedBy::Elements => format!(
            "the model is too large: {dofs} degrees of freedom need {needed} MiB, {limit} MiB allowed; a larger Element Size in Mesh Settings needs less"
        ),
        SizedBy::TopologyVoxels => format!(
            "the model is too large: {dofs} degrees of freedom need {needed} MiB, {limit} MiB allowed; a larger Voxel Size in Topology Settings needs less"
        ),
        SizedBy::InfillVoxels => format!(
            "the model is too large: {dofs} degrees of freedom need {needed} MiB, {limit} MiB allowed; a larger Voxel Size in Optimize Infill needs less"
        ),
    }
}

/// The tags of names over every body: one tag per name text.
#[derive(Default)]
struct Tags {
    by_name: HashMap<String, u32>,
}

impl Tags {
    fn tag(&mut self, name: String) -> u32 {
        let next = self.by_name.len() as u32;
        *self.by_name.entry(name).or_insert(next)
    }

    fn find(&self, name: &str) -> Option<u32> {
        self.by_name.get(name).copied()
    }

    /// `alias` names the same tag as `name`.
    fn alias(&mut self, name: String, alias: String) {
        let tag = self.tag(name);
        self.by_name.entry(alias).or_insert(tag);
    }
}

/// The joined problem of a study's bodies, in the study's order.
pub fn build_problem(
    study: &SimulationStudy,
    bodies: Vec<BodyInput>,
) -> Result<StaticProblem, String> {
    static_problem(study, join_bodies(bodies)?)
}

/// A study's bodies' meshes joined into one (each body its own nodes),
/// with the tags of their faces', edges' and vertices' names, the bodies
/// and their materials, in the study's order.
pub struct JoinedMeshes {
    pub mesh: Mesh,
    pub bodies: Vec<BodySetup>,
    pub materials: Vec<Material>,
    face_tags: Tags,
    edge_tags: Tags,
    vertex_tags: Tags,
}

impl JoinedMeshes {
    /// The tags of the faces, edges and vertices `at` names; a name none
    /// of the bodies has is refused, `owner` (a support, a load, a
    /// condition) named.
    pub fn selection(&self, owner: &str, at: &Entities) -> Result<Selection, String> {
        let look = |tags: &Tags, names: Vec<String>, missing: &dyn Fn(&str) -> String| {
            names
                .into_iter()
                .map(|n| tags.find(&n).ok_or_else(|| missing(&n)))
                .collect::<Result<Vec<u32>, String>>()
        };
        Ok(Selection {
            faces: look(
                &self.face_tags,
                at.faces.iter().map(ToString::to_string).collect(),
                &|n| format!("{owner}: face {n} is on none of the study's bodies"),
            )?,
            edges: look(
                &self.edge_tags,
                at.edges.iter().map(ToString::to_string).collect(),
                &|n| format!("{owner}: edge {n} is on none of the study's bodies"),
            )?,
            vertices: look(
                &self.vertex_tags,
                at.vertices.iter().map(ToString::to_string).collect(),
                &|n| format!("{owner}: vertex {n} is on none of the study's bodies"),
            )?,
        })
    }

    /// The tags of the outer faces of the bodies at `indices` (in the
    /// study's order): every face of their meshes' boundaries, each tag
    /// once, in ascending order (a whole body's convection or radiation,
    /// mitcad#5947).
    pub fn body_faces(&self, indices: &[usize]) -> Vec<u32> {
        let mut faces = std::collections::BTreeSet::new();
        for face in &self.mesh.faces {
            if let Some(element) = self.mesh.elements.get(face.element)
                && indices.contains(&element.body)
            {
                faces.insert(face.face);
            }
        }
        faces.into_iter().collect()
    }

    /// [`Self::body_faces`] of a study body in every placement the study has
    /// it in.
    pub(super) fn faces_of_body(&self, study: &SimulationStudy, body: BodyUid) -> Vec<u32> {
        let placed = study.bodies.iter().enumerate();
        let indices: Vec<usize> = placed
            .filter(|(_, studied)| studied.body == body)
            .map(|(index, _)| index)
            .collect();
        self.body_faces(&indices)
    }
}

/// The bodies' meshes joined, in the study's order.
pub fn join_bodies(bodies: Vec<BodyInput>) -> Result<JoinedMeshes, String> {
    let mut mesh = Mesh::default();
    let mut setups = Vec::with_capacity(bodies.len());
    let mut materials = Vec::with_capacity(bodies.len());
    let (mut face_tags, mut edge_tags, mut vertex_tags) =
        (Tags::default(), Tags::default(), Tags::default());
    for (index, body) in bodies.into_iter().enumerate() {
        let BodyInput {
            name,
            material,
            mesh: part,
        } = body;
        let offset = mesh.nodes.len();
        let first_element = mesh.elements.len();
        mesh.nodes.extend_from_slice(&part.mesh.nodes);
        for element in &part.mesh.elements {
            mesh.elements.push(mitcad_fea::Tet10 {
                nodes: element.nodes.map(|node| node + offset),
                body: index,
            });
        }
        for face in &part.mesh.faces {
            let named = part.faces.get(face.face as usize).ok_or_else(|| {
                format!(
                    "the mesh of body {name} has a face tag {} without a name",
                    face.face
                )
            })?;
            mesh.faces.push(mitcad_fea::BoundaryFace {
                element: face.element + first_element,
                local: face.local,
                face: face_tags.tag(named.to_string()),
            });
        }
        for (tag, alias) in &part.face_aliases {
            if let Some(named) = part.faces.get(*tag as usize) {
                face_tags.alias(named.to_string(), alias.to_string());
            }
        }
        for edge in &part.mesh.edges {
            let named = part.edges.get(edge.edge as usize).ok_or_else(|| {
                format!(
                    "the mesh of body {name} has an edge tag {} without a name",
                    edge.edge
                )
            })?;
            mesh.edges.push(mitcad_fea::BoundaryEdge {
                nodes: edge.nodes.map(|node| node + offset),
                edge: edge_tags.tag(named.to_string()),
            });
        }
        for vertex in &part.mesh.vertices {
            let named = part.vertices.get(vertex.vertex as usize).ok_or_else(|| {
                format!(
                    "the mesh of body {name} has a vertex tag {} without a name",
                    vertex.vertex
                )
            })?;
            mesh.vertices.push(mitcad_fea::TaggedVertex {
                node: vertex.node + offset,
                vertex: vertex_tags.tag(named.to_string()),
            });
        }
        setups.push(BodySetup {
            name,
            material: index,
        });
        materials.push(material);
    }
    Ok(JoinedMeshes {
        mesh,
        bodies: setups,
        materials,
        face_tags,
        edge_tags,
        vertex_tags,
    })
}

/// The static problem of a study on its joined meshes: its supports,
/// loads and load cases.
pub fn static_problem(
    study: &SimulationStudy,
    joined: JoinedMeshes,
) -> Result<StaticProblem, String> {
    problem_parts(study, joined, false).map(|(problem, _)| problem)
}

/// [`static_problem`] with the study's bolts (mitcad#3278), resolved
/// before (`StudyBolt::resolved`), their faces picked on the joined meshes.
pub fn static_problem_with_bolts(
    study: &SimulationStudy,
    joined: JoinedMeshes,
) -> Result<(StaticProblem, Vec<mitcad_fea::Bolt>), String> {
    problem_parts(study, joined, true)
}

/// Refuses a connector whose faces are on a body the study has in more than
/// one placement.
fn connectors_placed_once(
    study: &SimulationStudy,
    joined: &JoinedMeshes,
    bolts: &[mitcad_fea::Bolt],
) -> Result<(), String> {
    for bolt in bolts {
        let mitcad_fea::BoltKind::Connector { ends, .. } = &bolt.kind else {
            continue;
        };
        let twice = joined.mesh.faces.iter().find_map(|face| {
            let body = joined.mesh.elements[face.element].body;
            let named = ends.iter().any(|end| end.contains(&face.face));
            (named && study.placements_of(study.bodies.get(body)?.body) > 1).then_some(body)
        });
        if let Some(body) = twice {
            return Err(super::bolts::placed_more_than_once(
                &bolt.name,
                &joined.bodies[body].name,
            ));
        }
    }
    Ok(())
}

fn problem_parts(
    study: &SimulationStudy,
    joined: JoinedMeshes,
    with_bolts: bool,
) -> Result<(StaticProblem, Vec<mitcad_fea::Bolt>), String> {
    let selection = |owner: &str, at: &Entities| joined.selection(owner, at);
    let axis = |spec: &AxisSpec| Axis {
        origin: spec.origin,
        direction: spec.direction,
    };
    let mut supports = Vec::with_capacity(study.supports.len());
    for support in &study.supports {
        let owner = format!("support {}", support.name);
        let kind = match &support.kind {
            SupportSpec::Fixed => SupportKind::Fixed,
            SupportSpec::Displacement { axes, x, y, z } => SupportKind::Displacement {
                axes: *axes,
                values: [*x, *y, *z],
            },
            SupportSpec::Frictionless => SupportKind::Frictionless,
            SupportSpec::Pin {
                axis: spec,
                radial,
                tangential,
                axial,
            } => SupportKind::Pin {
                axis: axis(spec),
                radial: *radial,
                tangential: *tangential,
                axial: *axial,
            },
            SupportSpec::Elastic {
                stiffness,
                per_area,
                along,
            } => SupportKind::Elastic {
                stiffness: *stiffness,
                per_area: *per_area,
                every_direction: *along == ElasticDirection::All,
            },
        };
        supports.push(Support {
            name: support.name.clone(),
            selection: selection(&owner, &support.at)?,
            kind,
        });
    }
    let mut loads = Vec::with_capacity(study.loads.len());
    for load in &study.loads {
        let owner = format!("load {}", load.name);
        let picked = selection(&owner, &load.at)?;
        // On an area, or a liquid's (mitcad#6151).
        if let Some(kind) = conditions::part_load(load, &picked.faces)? {
            loads.push(Load {
                name: load.name.clone(),
                kind,
            });
            continue;
        }
        let kind = match &load.kind {
            LoadSpec::Force { force } => {
                let target = if !picked.faces.is_empty() {
                    Target::Faces(picked.faces)
                } else if !picked.edges.is_empty() {
                    Target::Edges(picked.edges)
                } else {
                    Target::Vertices(picked.vertices)
                };
                LoadKind::Force {
                    target,
                    force: *force,
                }
            }
            LoadSpec::Pressure { pressure, .. } => LoadKind::Pressure {
                faces: picked.faces,
                pressure: *pressure,
            },
            LoadSpec::Moment { axis: spec, moment } => LoadKind::Moment {
                faces: picked.faces,
                axis: axis(spec),
                moment: *moment,
            },
            LoadSpec::Gravity { acceleration } => LoadKind::Gravity {
                acceleration: *acceleration,
            },
            LoadSpec::Remote {
                point,
                force,
                moment,
            } => LoadKind::Remote {
                faces: picked.faces,
                point: *point,
                force: *force,
                moment: *moment,
            },
            LoadSpec::Bearing { axis: spec, force } => LoadKind::Bearing {
                faces: picked.faces,
                axis: axis(spec),
                force: *force,
            },
            // mitcad#6074.
            LoadSpec::Rotation { axis: spec, speed } => LoadKind::Rotation {
                axis: axis(spec),
                speed: speed * std::f64::consts::PI / 30.0,
            },
            LoadSpec::Propeller { study, applied } => {
                let applied = applied
                    .as_ref()
                    .ok_or_else(|| format!("{owner}: {study} is not solved"))?;
                LoadKind::Along {
                    parts: vec![mitcad_fea::AlongPart {
                        faces: joined.body_faces(&applied.bodies),
                        lines: applied.lines.clone(),
                    }],
                }
            }
            LoadSpec::Aircraft { study, applied, .. } => {
                let applied = applied
                    .as_ref()
                    .ok_or_else(|| format!("{owner}: {study} is not solved"))?;
                LoadKind::Along {
                    parts: applied
                        .surfaces
                        .iter()
                        .map(|surface| mitcad_fea::AlongPart {
                            faces: joined.body_faces(&surface.bodies),
                            lines: surface.lines.clone(),
                        })
                        .collect(),
                }
            }
            LoadSpec::PointMass {
                point,
                mass,
                inertia,
                axes,
            } => LoadKind::PointMass {
                faces: picked.faces,
                point: *point,
                // kg to t.
                mass: mass * 1e-3,
                inertia: conditions::inertia_matrix(inertia, axes),
            },
        };
        loads.push(Load {
            name: load.name.clone(),
            kind,
        });
    }
    let mut load_cases = Vec::with_capacity(study.load_cases.len());
    for case in &study.load_cases {
        let mut factors = Vec::with_capacity(case.loads.len());
        for (load, factor) in &case.loads {
            let index = study
                .loads
                .iter()
                .position(|l| l.name == *load)
                .ok_or_else(|| format!("load case {}: there is no load {load}", case.name))?;
            factors.push((index, *factor));
        }
        load_cases.push(LoadCase {
            name: case.name.clone(),
            loads: factors,
        });
    }
    // Contacts between the bodies (mitcad#3283) and of a body with itself
    // (mitcad#8099), picked before the joined meshes are taken apart.
    let contacts = super::contacts::solver_contacts(
        study,
        |owner, at| selection(owner, at).map(|picked| picked.faces),
        |body| joined.faces_of_body(study, body),
    )?;
    // Bolts (mitcad#3278): a connector's faces picked likewise.
    let bolts = if with_bolts {
        let bolts = super::bolts::solver_bolts(study, |owner, at| {
            selection(owner, at).map(|picked| picked.faces)
        })?;
        connectors_placed_once(study, &joined, &bolts)?;
        bolts
    } else {
        Vec::new()
    };
    let JoinedMeshes {
        mesh,
        bodies,
        materials,
        ..
    } = joined;
    Ok((
        StaticProblem {
            mesh,
            bodies,
            materials,
            supports,
            loads,
            load_cases,
            contacts,
        },
        bolts,
    ))
}
