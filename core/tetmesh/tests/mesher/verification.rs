// SPDX-License-Identifier: MIT
//! FieldCraft's verification cases as reference tests of our solver
//! (mitcad#2630, mitcad#3332): each case's recipe (`tests/fieldcraft-cases/
//! <case>/recipe.json`, FieldCraft's commands) is read by the small
//! interpreter below into `mitcad-fea`'s problems (linear static, modal,
//! buckling, steady heat conduction and thermal stress), its mesh made by
//! FieldCraft's block mesher in quadratic tetrahedra (our one element; a
//! case written for hexahedra keeps its divisions, each cell cut into six),
//! solved, and each quantity of `expected.json` compared with its reference
//! value and tolerance. `status.json` says which cases pass and why each
//! other does not; the test fails when a case does otherwise. The table of
//! every quantity is printed (`cargo test -p mitcad-tetmesh --test mesher
//! fieldcraft -- --nocapture`).

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use fieldcraft_mesh::block::{Block, Curve, block};
use fieldcraft_model::ElementKind;
use mitcad_fea::probe::{locate, values_at};
use mitcad_fea::thermal::{ABSOLUTE_ZERO_CELSIUS, thermal_values_at};
use mitcad_fea::{
    BodySetup, BoundaryEdge, BoundaryFace, BucklingSettings, Contact, ContactKind, Control, Load,
    LoadKind, Material, Mesh, ModalSettings, ModeRequest, Selection, SolverChoice, SolverSettings,
    StaticProblem, StaticResult, Support, SupportKind, TaggedVertex, Target, Tet10,
    ThermalCondition, ThermalKind, ThermalMaterial, ThermalProblem, ThermalSolution, ThermalStrain,
    solve_buckling, solve_modal, solve_static, solve_static_with_temperature, solve_thermal,
};
use mitcad_vec3::{self as v3, Vec3};
use serde_json::{Value, json};

/// Why a case or a quantity is not run.
#[derive(Debug)]
struct Unsupported(String);

type Run<T> = Result<T, Unsupported>;

fn unsupported<T>(why: impl Into<String>) -> Run<T> {
    Err(Unsupported(why.into()))
}

/// FieldCraft's tet10 faces (1-based) as our local faces (the corner
/// opposite).
const FACE_OPPOSITE: [usize; 4] = [3, 2, 0, 1];

/// A stress component of FieldCraft's order (xx, yy, zz, xy, xz, yz) in
/// ours (xx, yy, zz, xy, yz, zx).
const STRESS_INDEX: [usize; 6] = [0, 1, 2, 3, 5, 4];

/// The Stefan–Boltzmann constant in W/(m²·K⁴), and in mW/(mm²·K⁴) for a
/// model in millimetres.
const STEFAN_BOLTZMANN_SI: f64 = 5.670_374_419e-8;
const STEFAN_BOLTZMANN_MM: f64 = 5.670_374_419e-11;

/// A material's values as the recipe gives them.
#[derive(Clone, Copy, Debug, Default)]
struct MaterialValues {
    young: Option<f64>,
    poisson: Option<f64>,
    density: Option<f64>,
    conductivity: Option<f64>,
    expansion: Option<f64>,
    reference: Option<f64>,
}

/// What a step solves.
#[derive(Clone, Copy, Debug)]
enum StepKind {
    Static,
    Frequency(usize),
    Buckle(usize),
    Heat,
}

#[derive(Clone, Debug)]
struct Step {
    kind: StepKind,
    boundary_conditions: Vec<String>,
    loads: Vec<String>,
}

/// A solved step's results.
enum Solved {
    Static(Box<StaticResult>),
    Eigen,
    Heat(Box<ThermalSolution>),
}

#[derive(Default)]
struct Model {
    nodes: Vec<Vec3>,
    /// Coincident points of one body are one node (the blocks of a body
    /// share their nodes); a block apart (`merge: 0`) is a body of its own.
    weld: HashMap<(usize, [i64; 3]), usize>,
    node_labels: HashMap<u64, usize>,
    /// The elements' nodes and bodies.
    elements: Vec<([usize; 10], usize)>,
    element_labels: HashMap<u64, usize>,
    faces: Vec<BoundaryFace>,
    edges: Vec<BoundaryEdge>,
    vertices: Vec<TaggedVertex>,
    face_tags: HashMap<String, u32>,
    edge_tags: HashMap<String, u32>,
    vertex_tags: HashMap<String, u32>,
    /// The recipe's bodies as ours.
    body_of: HashMap<String, usize>,
    body_count: usize,
    sets: HashMap<String, Selection>,
    set_bodies: HashMap<String, Vec<usize>>,
    materials: HashMap<String, MaterialValues>,
    /// Each body's material by its sections; `all_bodies` for a section
    /// whose set names no body.
    body_material: HashMap<usize, String>,
    all_bodies: Option<String>,
    supports: HashMap<String, Support>,
    temperatures: HashMap<String, (Selection, f64)>,
    loads: HashMap<String, Value>,
    points: HashMap<String, Vec3>,
    couplings: HashMap<String, String>,
    contacts: Vec<Contact>,
    steps: BTreeMap<String, Step>,
    results: HashMap<String, Solved>,
    outputs: HashMap<String, Value>,
    /// A temperature field mapped as the initial state (the strain-free
    /// temperature of a later static step).
    initial_temperature: Option<Vec<f64>>,
    absolute_zero: Option<f64>,
    stefan_boltzmann: Option<f64>,
    notes: Vec<String>,
    mesh: Option<Mesh>,
    /// Each block's divisions times these (mesh convergence, mitcad#3330;
    /// 0 counts as 1).
    refine: [usize; 3],
    /// The static solves' settings instead of the case's own (the GPU
    /// against the CPU, mitcad#3282).
    solver: Option<SolverSettings>,
}

fn number(v: &Value) -> Run<f64> {
    v.as_f64()
        .map_or_else(|| unsupported(format!("not a number: {v}")), Ok)
}

fn point(v: &Value) -> Run<Vec3> {
    let a = v.as_array().filter(|a| a.len() == 3);
    let Some(a) = a else {
        return unsupported(format!("not a point: {v}"));
    };
    Ok([number(&a[0])?, number(&a[1])?, number(&a[2])?])
}

fn text<'a>(v: &'a Value, key: &str) -> Run<&'a str> {
    v.get(key)
        .and_then(Value::as_str)
        .map_or_else(|| unsupported(format!("no {key} in {v}")), Ok)
}

fn tag(tags: &mut HashMap<String, u32>, name: String) -> u32 {
    let next = tags.len() as u32;
    *tags.entry(name).or_insert(next)
}

fn names(p: &Value, key: &str) -> Vec<String> {
    p[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

fn direct() -> SolverSettings {
    SolverSettings {
        choice: SolverChoice::Direct,
        ..SolverSettings::default()
    }
}

impl Model {
    fn node(&mut self, body: usize, p: Vec3) -> usize {
        let key = (body, p.map(|c| (c * 1e8).round() as i64));
        if let Some(&n) = self.weld.get(&key) {
            return n;
        }
        self.nodes.push(p);
        self.weld.insert(key, self.nodes.len() - 1);
        self.nodes.len() - 1
    }

    /// Our body of a recipe body: the first block's body takes in every
    /// later block (their coincident nodes joined), except a block meshed
    /// apart (`merge: 0`), which starts a body of its own.
    fn body(&mut self, name: &str, apart: bool) -> usize {
        if let Some(&body) = self.body_of.get(name) {
            return body;
        }
        let body = if apart || self.body_count == 0 {
            self.body_count += 1;
            self.body_count - 1
        } else {
            0
        };
        self.body_of.insert(name.to_owned(), body);
        body
    }

    fn block(&mut self, p: &Value) -> Run<()> {
        let name = text(p, "body")?.to_owned();
        let apart = p.get("merge").and_then(Value::as_f64) == Some(0.0);
        let body = self.body(&name, apart);
        let kind = p.get("kind").and_then(Value::as_str).unwrap_or("tet10");
        if kind != "tet10" {
            self.notes.push(format!("{kind} block meshed in tet10"));
        }
        let corners: Vec<Vec3> = p["corners"]
            .as_array()
            .map(|a| a.iter().map(point).collect::<Run<Vec<_>>>())
            .unwrap_or_else(|| unsupported("a block without corners"))?;
        let corners: [Vec3; 8] = corners
            .try_into()
            .map_err(|_| Unsupported("a block needs eight corners".into()))?;
        let divisions: Vec<usize> = p["divisions"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_u64)
                    .map(|d| d as usize)
                    .collect()
            })
            .unwrap_or_default();
        let divisions: [usize; 3] = divisions
            .try_into()
            .map_err(|_| Unsupported("a block needs three divisions".into()))?;
        let divisions = [0, 1, 2].map(|k| divisions[k] * self.refine[k].max(1));
        let bias = match p.get("bias").and_then(Value::as_array) {
            Some(a) => [number(&a[0])?, number(&a[1])?, number(&a[2])?],
            None => [1.0; 3],
        };
        let mut curves = Vec::new();
        let mut named_edges = Vec::new();
        for edge in p
            .get("edges")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let c: Vec<usize> = edge["corners"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_u64)
                        .map(|c| c as usize - 1)
                        .collect()
                })
                .unwrap_or_default();
            let [a, b] = c[..] else {
                return unsupported("an edge needs two corners");
            };
            let curve = if let Some(arc) = edge.get("arc") {
                Curve::Arc {
                    center: point(&arc["center"])?,
                }
            } else if let Some(ellipse) = edge.get("ellipse") {
                let axes = ellipse["axes"]
                    .as_array()
                    .map(|a| a.iter().map(point).collect::<Run<Vec<_>>>());
                let axes: Vec<Vec3> =
                    axes.unwrap_or_else(|| unsupported("an ellipse needs axes"))?;
                Curve::Ellipse {
                    center: point(&ellipse["center"])?,
                    axes: [axes[0], axes[1]],
                }
            } else {
                Curve::Line
            };
            curves.push(([a, b], curve));
            if let Some(name) = edge.get("name").and_then(Value::as_str) {
                let index = Block::edge_index([a, b]).map_or_else(
                    || unsupported("an edge between corners that share none"),
                    Ok,
                )?;
                named_edges.push((index, name.to_owned()));
            }
        }
        let mesh = block(&Block {
            kind: ElementKind::Tet10,
            corners,
            divisions,
            bias,
            curves,
        })
        .map_err(|e| Unsupported(format!("the block mesher refused the block: {e}")))?;
        let ids: Vec<usize> = mesh.points.iter().map(|&q| self.node(body, q)).collect();
        let first = self.elements.len();
        for element in &mesh.elements {
            let nodes: Vec<usize> = element.iter().map(|&n| ids[n as usize]).collect();
            self.elements.push((
                nodes
                    .try_into()
                    .map_err(|_| Unsupported("a tet10 without ten nodes".into()))?,
                body,
            ));
        }
        let names = p.get("faces").cloned().unwrap_or(Value::Null);
        for &(element, face, block_face) in &mesh.faces {
            let key = (block_face + 1).to_string();
            if let Some(face_name) = names.get(&key).and_then(Value::as_str) {
                let face_tag = tag(&mut self.face_tags, format!("{name}/{face_name}"));
                self.faces.push(BoundaryFace {
                    element: first + element as usize,
                    local: FACE_OPPOSITE[usize::from(face) - 1],
                    face: face_tag,
                });
            }
        }
        let tet_edges = ElementKind::Tet10.edges();
        for &(element, edge, block_edge) in &mesh.edges {
            if let Some((_, edge_name)) = named_edges
                .iter()
                .find(|(i, _)| *i == usize::from(block_edge))
            {
                let edge_tag = tag(&mut self.edge_tags, format!("{name}/{edge_name}"));
                let local = tet_edges[usize::from(edge) - 1];
                let e = &self.elements[first + element as usize].0;
                self.edges.push(BoundaryEdge {
                    nodes: [e[local[0]], e[local[2]], e[local[1]]],
                    edge: edge_tag,
                });
            }
        }
        let vertex_names = p.get("vertices").cloned().unwrap_or(Value::Null);
        for (corner, &point) in mesh.corners.iter().enumerate() {
            let key = (corner + 1).to_string();
            if let Some(vertex_name) = vertex_names.get(&key).and_then(Value::as_str) {
                let vertex = tag(&mut self.vertex_tags, format!("{name}/{vertex_name}"));
                self.vertices.push(TaggedVertex {
                    node: ids[point as usize],
                    vertex,
                });
            }
        }
        Ok(())
    }

    fn set(&mut self, p: &Value) -> Run<()> {
        let name = text(p, "name")?.to_owned();
        let mut selection = Selection::default();
        let mut bodies = Vec::new();
        for item in p
            .get("geometry")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let body = text(item, "body")?;
            let look = |tags: &HashMap<String, u32>, what: &str, entity: &str| {
                let key = format!("{body}/{entity}");
                tags.get(&key)
                    .copied()
                    .map_or_else(|| unsupported(format!("no {what} {key}")), Ok)
            };
            if let Some(face) = item.get("face").and_then(Value::as_str) {
                selection.faces.push(look(&self.face_tags, "face", face)?);
            } else if let Some(edge) = item.get("edge").and_then(Value::as_str) {
                selection.edges.push(look(&self.edge_tags, "edge", edge)?);
            } else if let Some(vertex) = item.get("vertex").and_then(Value::as_str) {
                selection
                    .vertices
                    .push(look(&self.vertex_tags, "vertex", vertex)?);
            } else {
                let ours = self.body_of.get(body).copied();
                bodies.push(ours.map_or_else(|| unsupported(format!("no body {body}")), Ok)?);
            }
        }
        if let Some(faces) = p.get("faces").and_then(Value::as_array) {
            let face_tag = tag(&mut self.face_tags, format!("set/{name}"));
            for f in faces {
                let label = f["element"].as_u64().unwrap_or(0);
                let element = self.element_labels.get(&label).copied();
                let element =
                    element.map_or_else(|| unsupported(format!("no element {label}")), Ok)?;
                let face = f["face"].as_u64().unwrap_or(0) as usize;
                if !(1..=4).contains(&face) {
                    return unsupported(format!("no tet face {face}"));
                }
                self.faces.push(BoundaryFace {
                    element,
                    local: FACE_OPPOSITE[face - 1],
                    face: face_tag,
                });
            }
            selection.faces.push(face_tag);
        }
        if p.get("nodes").is_some() {
            return unsupported("sets of nodes");
        }
        self.sets.insert(name.clone(), selection);
        self.set_bodies.insert(name, bodies);
        Ok(())
    }

    fn selection(&self, target: &Value) -> Run<Selection> {
        let name = target
            .get("set")
            .and_then(Value::as_str)
            .or_else(|| target.as_str());
        let Some(name) = name else {
            return unsupported(format!("a target that is no set: {target}"));
        };
        self.sets
            .get(name)
            .cloned()
            .map_or_else(|| unsupported(format!("no set {name}")), Ok)
    }

    fn material(&mut self, p: &Value) -> Run<()> {
        if p.get("hyperelastic").is_some() || p.get("plastic").is_some() {
            return unsupported("a hyperelastic or plastic material (phase 5)");
        }
        let mut values = MaterialValues {
            density: p.get("density").and_then(Value::as_f64),
            ..MaterialValues::default()
        };
        if let Some(elastic) = p.get("elastic") {
            if elastic.get("type").and_then(Value::as_str) != Some("isotropic") {
                return unsupported("a material that is not isotropic elastic");
            }
            values.young = Some(number(&elastic["young"])?);
            values.poisson = Some(number(&elastic["poisson"])?);
        }
        if let Some(thermal) = p.get("thermal") {
            values.conductivity = thermal.get("conductivity").and_then(Value::as_f64);
            values.expansion = thermal.get("expansion").and_then(Value::as_f64);
            values.reference = thermal.get("reference_temperature").and_then(Value::as_f64);
        }
        self.materials.insert(text(p, "name")?.to_owned(), values);
        Ok(())
    }

    fn section(&mut self, p: &Value) -> Run<()> {
        if p["kind"].get("type").and_then(Value::as_str) != Some("solid") {
            return unsupported("a section that is not solid");
        }
        let material = text(p, "material")?.to_owned();
        if !self.materials.contains_key(&material) {
            return unsupported(format!("no material {material}"));
        }
        let bodies = self
            .set_bodies
            .get(text(p, "set")?)
            .cloned()
            .unwrap_or_default();
        if bodies.is_empty() {
            self.all_bodies = Some(material);
            return Ok(());
        }
        for body in bodies {
            if let Some(other) = self.body_material.insert(body, material.clone())
                && other != material
            {
                return unsupported("several materials in blocks sharing nodes");
            }
        }
        Ok(())
    }

    fn material_of(&self, body: usize) -> Run<MaterialValues> {
        let name = self.body_material.get(&body).or(self.all_bodies.as_ref());
        let Some(name) = name else {
            return unsupported("a body without a material");
        };
        Ok(self.materials[name])
    }

    fn boundary_condition(&mut self, p: &Value) -> Run<()> {
        let name = text(p, "name")?.to_owned();
        let selection = self.selection(&p["target"])?;
        let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let kind = match text(p, "type")? {
            "fixed" | "encastre" => SupportKind::Fixed,
            "symmetry" => {
                let axis = match text(p, "plane")? {
                    "x" => 0,
                    "y" => 1,
                    "z" => 2,
                    other => return unsupported(format!("a symmetry plane {other}")),
                };
                let mut values = [None; 3];
                values[axis] = Some(0.0);
                SupportKind::Displacement {
                    axes: identity,
                    values,
                }
            }
            "displacement" => {
                let v = p["values"].as_array().cloned().unwrap_or_default();
                if v.iter().skip(3).any(|r| !r.is_null()) {
                    return unsupported("prescribed rotations (solids have none)");
                }
                let values = [0, 1, 2].map(|k| v.get(k).and_then(Value::as_f64));
                SupportKind::Displacement {
                    axes: identity,
                    values,
                }
            }
            "temperature" => {
                self.temperatures
                    .insert(name, (selection, number(&p["value"])?));
                return Ok(());
            }
            other => return unsupported(format!("a boundary condition of type {other}")),
        };
        self.supports.insert(
            name.clone(),
            Support {
                name,
                selection,
                kind,
            },
        );
        Ok(())
    }

    fn mesh(&mut self) -> &Mesh {
        if self.mesh.is_none() {
            self.mesh = Some(Mesh {
                nodes: self.nodes.clone(),
                elements: self
                    .elements
                    .iter()
                    .map(|&(nodes, body)| Tet10 { nodes, body })
                    .collect(),
                faces: self.faces.clone(),
                edges: self.edges.clone(),
                vertices: self.vertices.clone(),
            });
        }
        self.mesh.as_ref().expect("made")
    }

    /// Our bodies: those of the blocks, at least one (elements given node
    /// by node are body 0).
    fn bodies(&self) -> usize {
        self.body_count.max(1)
    }

    /// The area of the boundary triangles of `faces` (their corners).
    fn area(&mut self, faces: &[u32]) -> f64 {
        let mesh = self.mesh().clone();
        mesh.faces_tagged(faces)
            .map(|f| {
                let n = mesh.face_nodes(f);
                let [a, b, c] = [n[0], n[1], n[2]].map(|i| mesh.nodes[i]);
                v3::norm(v3::cross(v3::sub(b, a), v3::sub(c, a))) / 2.0
            })
            .sum()
    }

    /// A structural load: its kind and whether it needs a density.
    fn load(&mut self, value: &Value) -> Run<(LoadKind, bool)> {
        let p = value;
        let vector = |key: &str| point(&p[key]);
        let to_point = p
            .get("target")
            .and_then(|t| t.get("reference_point"))
            .and_then(Value::as_str);
        let coupled = |model: &Model, rp: &str| -> Run<(Vec<u32>, Vec3)> {
            let set = model
                .couplings
                .get(rp)
                .map_or_else(|| unsupported(format!("no coupling of {rp}")), Ok)?;
            let faces = model.selection(&Value::String(set.clone()))?.faces;
            let at = model.points.get(rp).copied();
            Ok((
                faces,
                at.map_or_else(|| unsupported(format!("no point {rp}")), Ok)?,
            ))
        };
        let mut density = false;
        let kind = match text(p, "type")? {
            "force" => match to_point {
                Some(rp) => {
                    let (faces, at) = coupled(self, rp)?;
                    LoadKind::Remote {
                        faces,
                        point: at,
                        force: vector("vector")?,
                        moment: [0.0; 3],
                    }
                }
                None => {
                    let s = self.selection(&p["target"])?;
                    let target = if !s.faces.is_empty() {
                        Target::Faces(s.faces)
                    } else if !s.edges.is_empty() {
                        Target::Edges(s.edges)
                    } else {
                        return unsupported("a force on nodes");
                    };
                    LoadKind::Force {
                        target,
                        force: vector("vector")?,
                    }
                }
            },
            "moment" => match to_point {
                Some(rp) => {
                    let (faces, at) = coupled(self, rp)?;
                    LoadKind::Remote {
                        faces,
                        point: at,
                        force: [0.0; 3],
                        moment: vector("vector")?,
                    }
                }
                None => return unsupported("a moment on nodes"),
            },
            "pressure" => LoadKind::Pressure {
                faces: self.selection(&p["set"])?.faces,
                pressure: number(&p["magnitude"])?,
            },
            "traction" => {
                let faces = self.selection(&p["set"])?.faces;
                let area = self.area(&faces);
                LoadKind::Force {
                    target: Target::Faces(faces),
                    force: v3::scale(vector("vector")?, area),
                }
            }
            "body_force" => {
                density = true;
                LoadKind::Gravity {
                    acceleration: vector("vector")?,
                }
            }
            other => return unsupported(format!("a load of type {other}")),
        };
        Ok((kind, density))
    }

    fn step(&self, name: &str) -> Run<Step> {
        self.steps
            .get(name)
            .cloned()
            .map_or_else(|| unsupported(format!("no step {name}")), Ok)
    }

    /// A step's structural problem, and the thermal strain of a
    /// temperature load in it (against the initial temperature mapped
    /// before, or else the materials' reference temperature).
    fn static_problem(&mut self, step: &Step) -> Run<(StaticProblem, Option<ThermalStrain>)> {
        let mut loads = Vec::new();
        let mut needs_density = false;
        let mut temperature = None;
        for name in &step.loads {
            let value = self.loads.get(name).cloned().unwrap_or(Value::Null);
            if value.get("type").and_then(Value::as_str) == Some("temperature") {
                temperature = Some(number(&value["value"])?);
                continue;
            }
            let (kind, density) = self.load(&value)?;
            needs_density |= density;
            loads.push(Load {
                name: name.clone(),
                kind,
            });
        }
        let mut supports = Vec::new();
        for name in &step.boundary_conditions {
            match self.supports.get(name) {
                Some(support) => supports.push(support.clone()),
                None => return unsupported(format!("no boundary condition {name} to hold")),
            }
        }
        let mut bodies = Vec::new();
        let mut materials = Vec::new();
        let mut expansion = Vec::new();
        let mut reference = None;
        for body in 0..self.bodies() {
            let values = self.material_of(body)?;
            bodies.push(BodySetup {
                name: format!("Body{}", body + 1),
                material: body,
            });
            materials.push(Material {
                name: format!("Material{}", body + 1),
                youngs_modulus: values.young,
                poisson_ratio: values.poisson,
                // A body force is a force per volume.
                density: if needs_density {
                    Some(1.0)
                } else {
                    values.density
                },
                yield_strength: None,
            });
            expansion.push(values.expansion);
            reference = reference.or(values.reference);
        }
        let problem = StaticProblem {
            mesh: self.mesh().clone(),
            bodies,
            materials,
            supports,
            loads,
            load_cases: Vec::new(),
            contacts: self.contacts.clone(),
        };
        let strain = match temperature {
            None => None,
            Some(value) => {
                let expansion = expansion
                    .into_iter()
                    .collect::<Option<Vec<f64>>>()
                    .map_or_else(|| unsupported("a temperature load without expansion"), Ok)?;
                let nodes = problem.mesh.nodes.len();
                let (temperature, reference) = match &self.initial_temperature {
                    // The strain-free state is the mapped temperature.
                    Some(initial) => (initial.iter().map(|t| value - t).collect(), 0.0),
                    None => (vec![value; nodes], reference.unwrap_or(0.0)),
                };
                Some(ThermalStrain {
                    temperature,
                    reference,
                    expansion,
                })
            }
        };
        Ok((problem, strain))
    }

    /// The static solve's settings: the direct solver, but a refined mesh
    /// (mitcad#3330) may outgrow its memory: then the iterative one.
    fn static_settings(&self) -> SolverSettings {
        if let Some(settings) = self.solver {
            return settings;
        }
        let refined = self.refine.iter().any(|&f| f > 1);
        SolverSettings {
            choice: if refined {
                SolverChoice::Auto
            } else {
                SolverChoice::Direct
            },
            ..SolverSettings::default()
        }
    }

    fn solve_static_step(&mut self, name: &str) -> Run<Value> {
        let step = self.step(name)?;
        let (problem, strain) = self.static_problem(&step)?;
        let settings = self.static_settings();
        let solution = match &strain {
            Some(strain) => {
                solve_static_with_temperature(&problem, strain, &settings, &Control::none())
            }
            None => solve_static(&problem, &settings, &Control::none()),
        }
        .map_err(|e| Unsupported(format!("our solver refused it: {e}")))?;
        let result = solution.cases.into_iter().next().expect("one case");
        let total = result
            .reactions
            .iter()
            .fold([0.0; 3], |sum, r| v3::add(sum, r.force));
        self.results
            .insert(name.to_owned(), Solved::Static(Box::new(result)));
        Ok(json!({"reaction_total": total}))
    }

    fn solve_eigen_step(&mut self, name: &str) -> Run<Value> {
        let step = self.step(name)?;
        let (problem, strain) = self.static_problem(&step)?;
        if strain.is_some() {
            return unsupported("a temperature load in a modal or buckling step");
        }
        let refused = |e: mitcad_fea::FeaError| Unsupported(format!("our solver refused it: {e}"));
        let answer = match step.kind {
            StepKind::Frequency(modes) => {
                let settings = ModalSettings {
                    modes: ModeRequest::Lowest(modes),
                    prestress: None,
                };
                let solution = solve_modal(&problem, &settings, &direct(), &Control::none())
                    .map_err(refused)?;
                let modes: Vec<Value> = solution
                    .summary
                    .modes
                    .iter()
                    .map(|mode| {
                        json!({
                            "frequency": mode.frequency(),
                            "eigenvalue": mode.eigenvalue,
                            "rigid": mode.rigid,
                        })
                    })
                    .collect();
                json!({"modes": modes, "total_mass": solution.summary.total_mass[0]})
            }
            StepKind::Buckle(modes) => {
                let settings = BucklingSettings {
                    modes,
                    load_case: 0,
                };
                let solution = solve_buckling(&problem, &settings, &direct(), &Control::none())
                    .map_err(refused)?;
                let modes: Vec<Value> = solution
                    .summary
                    .modes
                    .iter()
                    .map(|mode| json!({"load_factor": mode.eigenvalue}))
                    .collect();
                json!({"modes": modes})
            }
            _ => return unsupported(format!("step {name} is not modal or buckling")),
        };
        self.results.insert(name.to_owned(), Solved::Eigen);
        Ok(answer)
    }

    /// A heat transfer step: its held temperatures and heat loads, the
    /// ties conducting between bodies. The heat each load carries into the
    /// bodies is reported by the loads' names in order (`heat_flows`).
    fn solve_heat_step(&mut self, name: &str) -> Run<Value> {
        let step = self.step(name)?;
        let mut conditions = Vec::new();
        for bc in &step.boundary_conditions {
            let Some((selection, temperature)) = self.temperatures.get(bc).cloned() else {
                return unsupported(format!("no temperature {bc} to hold"));
            };
            conditions.push(ThermalCondition {
                name: bc.clone(),
                kind: ThermalKind::Temperature {
                    selection,
                    temperature,
                },
            });
        }
        let mut load_names = step.loads.clone();
        load_names.sort();
        for load in &load_names {
            let p = self.loads.get(load).cloned().unwrap_or(Value::Null);
            let faces = || self.selection(&p["set"]).map(|s| s.faces);
            let kind = match text(&p, "type")? {
                "surface_flux" => ThermalKind::HeatFlux {
                    faces: faces()?,
                    flux: number(&p["flux"])?,
                },
                "convection" => ThermalKind::Convection {
                    faces: faces()?,
                    coefficient: number(&p["film"])?,
                    ambient: number(&p["sink"])?,
                },
                "radiation" => ThermalKind::Radiation {
                    faces: faces()?,
                    emissivity: number(&p["emissivity"])?,
                    ambient: number(&p["ambient"])?,
                },
                other => return unsupported(format!("a heat load of type {other}")),
            };
            conditions.push(ThermalCondition {
                name: load.clone(),
                kind,
            });
        }
        let mut bodies = Vec::new();
        let mut materials = Vec::new();
        for body in 0..self.bodies() {
            bodies.push(BodySetup {
                name: format!("Body{}", body + 1),
                material: body,
            });
            materials.push(ThermalMaterial {
                name: format!("Material{}", body + 1),
                conductivity: self.material_of(body)?.conductivity,
            });
        }
        let problem = ThermalProblem {
            mesh: self.mesh().clone(),
            bodies,
            materials,
            conditions,
            absolute_zero: self.absolute_zero.unwrap_or(ABSOLUTE_ZERO_CELSIUS),
            stefan_boltzmann: self.stefan_boltzmann.unwrap_or(STEFAN_BOLTZMANN_SI),
            contacts: self.contacts.clone(),
        };
        let solution = solve_thermal(&problem, &direct(), &Control::none())
            .map_err(|e| Unsupported(format!("our solver refused it: {e}")))?;
        let flows: Vec<Value> = solution
            .heat
            .iter()
            .filter(|h| load_names.contains(&h.condition))
            .map(|h| json!({"name": h.condition, "heat": h.heat}))
            .collect();
        self.results
            .insert(name.to_owned(), Solved::Heat(Box::new(solution)));
        Ok(json!({"heat_flows": {"loads": flows}}))
    }

    /// `solve.probe`: the values at points of a solved step, and the
    /// largest von Mises stress over the whole model.
    fn probe(&mut self, params: &Value) -> Run<Value> {
        let step = text(params, "step")?.to_owned();
        if params.get("elements").is_some() {
            return unsupported(
                "a probe of an element by FieldCraft's number (our tetrahedra are numbered otherwise)",
            );
        }
        let mesh = self.mesh().clone();
        let mut answer = json!({});
        let at: Vec<Vec3> = params
            .get("at")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(point)
            .collect::<Run<_>>()?;
        let Some(solved) = self.results.get(&step) else {
            return unsupported(format!("step {step} not solved"));
        };
        let mut nodes = Vec::new();
        for p in at {
            let location =
                locate(&mesh, p).map_or_else(|| unsupported("a probe outside the mesh"), Ok)?;
            nodes.push(match solved {
                Solved::Static(result) => {
                    let values = values_at(&mesh, result, location);
                    let stress = STRESS_INDEX.map(|k| values.stress.0[k]);
                    json!({"displacement": values.displacement, "stress": stress})
                }
                Solved::Heat(solution) => {
                    let (temperature, flux) = thermal_values_at(&mesh, solution, location);
                    json!({"temperature": temperature, "heat_flux": flux})
                }
                Solved::Eigen => return unsupported("a probe of a modal or buckling step"),
            });
        }
        answer["nodes"] = json!(nodes);
        if let Some(set) = params.get("set").and_then(Value::as_str) {
            if set != "all" {
                return unsupported("the largest stress over part of the body");
            }
            let Solved::Static(result) = solved else {
                return unsupported("the largest stress of a step that is not static");
            };
            answer["max_von_mises"] = json!({"value": result.max_von_mises(&mesh).1});
        }
        Ok(answer)
    }

    fn command(&mut self, command: &str, p: &Value, id: Option<&str>) -> Run<()> {
        let output = |model: &mut Model, value: Value| {
            if let Some(id) = id {
                model.outputs.insert(id.to_owned(), value);
            }
        };
        match command {
            "mesh.block" => self.block(p),
            "mesh.node.add" => {
                let label = p["label"].as_u64().unwrap_or(0);
                let n = self.node(0, point(&p["xyz"])?);
                self.node_labels.insert(label, n);
                Ok(())
            }
            "mesh.element.add" => {
                if text(p, "kind")? != "tet10" {
                    return unsupported(format!(
                        "{} elements given node by node",
                        text(p, "kind")?
                    ));
                }
                let nodes: Vec<usize> = p["nodes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_u64)
                    .filter_map(|l| self.node_labels.get(&l).copied())
                    .collect();
                let nodes: [usize; 10] = nodes
                    .try_into()
                    .map_err(|_| Unsupported("a tet10 with unknown nodes".into()))?;
                self.elements.push((nodes, 0));
                self.element_labels
                    .insert(p["label"].as_u64().unwrap_or(0), self.elements.len() - 1);
                Ok(())
            }
            "model.set.create" => self.set(p),
            "model.material.create" => self.material(p),
            "model.material.library.add" => unsupported(
                "a material of FieldCraft's library (its conductivity follows the temperature; ours is constant per body)",
            ),
            "model.section.create" => self.section(p),
            "model.boundary_condition.create" => self.boundary_condition(p),
            "model.load.create" => {
                self.loads.insert(text(p, "name")?.to_owned(), p.clone());
                Ok(())
            }
            "model.reference_point.create" => {
                self.points
                    .insert(text(p, "name")?.to_owned(), point(&p["xyz"])?);
                Ok(())
            }
            "model.coupling.create" => {
                if p.get("kind").and_then(Value::as_str) != Some("distributing") {
                    self.notes.push(format!(
                        "a {} coupling taken as distributing",
                        p.get("kind").and_then(Value::as_str).unwrap_or("kinematic")
                    ));
                }
                self.couplings.insert(
                    text(p, "reference_point")?.to_owned(),
                    text(p, "set")?.to_owned(),
                );
                Ok(())
            }
            "interaction.tie" => {
                let main = self.selection(&p["main"])?.faces;
                let secondary = self.selection(&p["secondary"])?.faces;
                self.contacts.push(Contact {
                    name: text(p, "name")?.to_owned(),
                    kind: ContactKind::Bonded,
                    sides: [main, secondary],
                    tolerance: 0.0,
                    conductance: None,
                });
                Ok(())
            }
            "model.step.create" => {
                let procedure = &p["procedure"];
                let modes = || {
                    procedure
                        .get("modes")
                        .and_then(Value::as_u64)
                        .map_or_else(|| unsupported("an eigen step without modes"), Ok)
                };
                let kind = match procedure.get("type").and_then(Value::as_str) {
                    Some("static") => StepKind::Static,
                    Some("frequency") => StepKind::Frequency(modes()? as usize),
                    Some("buckle") => StepKind::Buckle(modes()? as usize),
                    Some("heat_transfer") if procedure.get("transient").is_some() => {
                        return unsupported(
                            "a transient heat transfer (our heat conduction is steady)",
                        );
                    }
                    Some("heat_transfer") => StepKind::Heat,
                    other => {
                        return unsupported(format!(
                            "a {} step (not linear static, modal, buckling or steady heat)",
                            other.unwrap_or("untyped")
                        ));
                    }
                };
                self.steps.insert(
                    text(p, "name")?.to_owned(),
                    Step {
                        kind,
                        boundary_conditions: names(p, "boundary_conditions"),
                        loads: names(p, "loads"),
                    },
                );
                Ok(())
            }
            "model.units" => {
                if let Some(scale) = p.get("temperature").and_then(Value::as_str) {
                    self.absolute_zero = Some(match scale {
                        "K" => 0.0,
                        "°C" => ABSOLUTE_ZERO_CELSIUS,
                        other => return unsupported(format!("temperatures in {other}")),
                    });
                }
                if let Some(system) = p.get("system").and_then(Value::as_str) {
                    self.stefan_boltzmann = Some(if system.starts_with("mm") {
                        STEFAN_BOLTZMANN_MM
                    } else {
                        STEFAN_BOLTZMANN_SI
                    });
                }
                Ok(())
            }
            "model.fluid_domain.create" => {
                unsupported("a fluid domain on FieldCraft's lattice (no fluids in our solver)")
            }
            "model.initial_field.map" => {
                if text(p, "quantity")? != "temperature" {
                    return unsupported("an initial field other than a temperature");
                }
                let step = text(p, "step")?;
                let Some(Solved::Heat(solution)) = self.results.get(step) else {
                    return unsupported(format!("no heat transfer {step} to map"));
                };
                self.initial_temperature = Some(solution.temperature.clone());
                Ok(())
            }
            "solve.static" => {
                let steps: Vec<String> = match p.get("step").and_then(Value::as_str) {
                    Some(step) => vec![step.to_owned()],
                    None => self
                        .steps
                        .iter()
                        .filter(|(_, step)| matches!(step.kind, StepKind::Static))
                        .map(|(name, _)| name.clone())
                        .collect(),
                };
                let mut first = None;
                for step in &steps {
                    let answer = self.solve_static_step(step)?;
                    first.get_or_insert(answer);
                }
                output(self, first.unwrap_or(Value::Null));
                Ok(())
            }
            "solve.frequency" | "solve.buckle" => {
                let answer = self.solve_eigen_step(text(p, "step")?)?;
                output(self, answer);
                Ok(())
            }
            "solve.heat" => {
                let answer = self.solve_heat_step(text(p, "step")?)?;
                output(self, answer);
                Ok(())
            }
            "solve.probe" => {
                let answer = self.probe(p)?;
                output(self, answer);
                Ok(())
            }
            other => unsupported(format!("the command {other}")),
        }
    }

    /// A quantity's measure.
    fn measure(&mut self, m: &Value) -> Run<f64> {
        let pointer = text(m, "pointer")?;
        let answer = if let Some(from) = m.get("from").and_then(Value::as_str) {
            if pointer.starts_with("/reference_points") {
                return unsupported(
                    "a reference point's displacement (our distributing loads have no reference node)",
                );
            }
            self.outputs.get(from).cloned().unwrap_or(Value::Null)
        } else {
            if text(m, "command")? != "solve.probe" {
                return unsupported(format!("a measure by {}", text(m, "command")?));
            }
            self.probe(&m["params"])?
        };
        let mut value = match answer.pointer(pointer) {
            Some(found) => number(found)?,
            None => return unsupported(format!("the measure {pointer}")),
        };
        if let Some(scale) = m.get("scale") {
            value *= number(scale)?;
        }
        if let Some(plus) = m.get("plus") {
            value += self.measure(plus)?;
        }
        if let Some(over) = m.get("over") {
            value /= self.measure(over)?;
        }
        Ok(value)
    }
}

/// A quantity's outcome.
struct Outcome {
    id: String,
    value: Run<f64>,
    reference: f64,
    pass: bool,
}

fn within(value: f64, reference: f64, tolerance: &Value) -> bool {
    if tolerance.get("exact").and_then(Value::as_bool) == Some(true) {
        return value == reference;
    }
    let relative = tolerance.get("relative").and_then(Value::as_f64);
    let absolute = tolerance.get("absolute").and_then(Value::as_f64);
    let allowed = relative
        .map_or(0.0, |r| r * reference.abs())
        .max(absolute.unwrap_or(0.0));
    (value - reference).abs() <= allowed
}

/// Runs a case: its outcomes, or why it cannot run.
fn run_case(dir: &Path) -> Run<(Vec<Outcome>, Vec<String>)> {
    run_case_refined(dir, [1, 1, 1])
}

/// Runs a case with its blocks' divisions times `refine`.
fn run_case_refined(dir: &Path, refine: [usize; 3]) -> Run<(Vec<Outcome>, Vec<String>)> {
    let read = |name: &str| -> Value {
        let text = fs::read_to_string(dir.join(name)).expect("the case's file");
        serde_json::from_str(&text).expect("JSON")
    };
    let recipe = read("recipe.json");
    let expected = read("expected.json");
    let mut model = Model {
        refine,
        ..Model::default()
    };
    for step in recipe.as_array().into_iter().flatten() {
        let command = text(step, "command")?;
        model.command(
            command,
            &step["params"],
            step.get("id").and_then(Value::as_str),
        )?;
    }
    let mut outcomes = Vec::new();
    for q in expected["quantities"].as_array().into_iter().flatten() {
        let reference = q["value"].as_f64().unwrap_or(f64::NAN);
        let value = model.measure(&q["measure"]);
        let pass = value
            .as_ref()
            .is_ok_and(|v| within(*v, reference, &q["tolerance"]));
        outcomes.push(Outcome {
            id: q["id"].as_str().unwrap_or("?").to_owned(),
            value,
            reference,
            pass,
        });
    }
    Ok((outcomes, model.notes))
}

fn cases_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fieldcraft-cases")
}

#[test]
fn fieldcraft_verification_cases() {
    let status: Value = serde_json::from_str(
        &fs::read_to_string(cases_dir().join("status.json")).expect("status.json"),
    )
    .expect("JSON");
    let mut dirs: Vec<PathBuf> = fs::read_dir(cases_dir())
        .expect("the cases")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join("recipe.json").exists())
        .collect();
    dirs.sort();
    let mut table = vec!["| case | quantity | ours | reference | passes |".to_owned()];
    let mut wrong = Vec::new();
    for dir in &dirs {
        let case = dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("?")
            .to_owned();
        // Its recipe's own mesh is the coarsest of the refined ones.
        if !status[&case]["converged"].is_null() {
            table.push(format!(
                "| {case} | judged refined, by fieldcraft_cases_converge_as_the_mesh_is_refined | | | |"
            ));
            continue;
        }
        let expect = status[&case]["expect"].as_str().unwrap_or("missing");
        match run_case(dir) {
            Err(Unsupported(why)) => {
                table.push(format!("| {case} | | not run: {why} | | |"));
                if expect != "unsupported" {
                    wrong.push(format!("{case}: not run ({why}), status says {expect}"));
                }
            }
            Ok((outcomes, notes)) => {
                let mut all = true;
                for o in &outcomes {
                    let shown = match &o.value {
                        Ok(v) => format!("{v:.6}"),
                        Err(Unsupported(why)) => format!("not measured: {why}"),
                    };
                    table.push(format!(
                        "| {case} | {} | {shown} | {} | {} |",
                        o.id,
                        o.reference,
                        if o.pass { "yes" } else { "no" }
                    ));
                    // A quantity we cannot measure does not decide the case.
                    all &= o.pass || o.value.is_err();
                }
                if !notes.is_empty() {
                    table.push(format!("| {case} | notes: {} | | | |", notes.join("; ")));
                }
                let expected_pass = expect == "pass";
                if all != expected_pass {
                    wrong.push(format!(
                        "{case}: {}, status says {expect}",
                        if all { "passes" } else { "fails" }
                    ));
                }
            }
        }
    }
    println!("{}", table.join("\n"));
    assert!(
        wrong.is_empty(),
        "{}\n\n{}",
        wrong.join("\n"),
        table.join("\n")
    );
}

/// The cases a coarse mesh fails, refined (mitcad#1335 section 15,
/// criterion 1; mitcad#3330): each case's `converged.refine` of
/// `status.json` lists the factors of its blocks' divisions, coarsest
/// first. On the finest mesh every measured displacement lies within 1 %
/// of its reference and every stress within 3 %, and each quantity's error
/// is smaller there than on the coarsest mesh (the error falls as the mesh
/// is refined); at least one quantity of each case is measured on every
/// mesh. A case whose reference is a beam theory's value
/// (`converged.against` `own`) is measured against the solid's own
/// converged value instead ([`richardson`]). The table of every mesh is
/// printed.
#[test]
fn fieldcraft_cases_converge_as_the_mesh_is_refined() {
    let status: Value = serde_json::from_str(
        &fs::read_to_string(cases_dir().join("status.json")).expect("status.json"),
    )
    .expect("JSON");
    let mut table = vec!["| case | refine | quantity | ours | reference | error |".to_owned()];
    let mut wrong = Vec::new();
    let mut cases = 0;
    for (case, entry) in status.as_object().into_iter().flatten() {
        let Some(factors) = entry["converged"]["refine"].as_array() else {
            continue;
        };
        cases += 1;
        let factors: Vec<[usize; 3]> = factors
            .iter()
            .map(|f| {
                let list: Vec<usize> = f
                    .as_array()
                    .expect("three factors")
                    .iter()
                    .map(|v| v.as_u64().expect("a factor") as usize)
                    .collect();
                list.try_into().expect("three factors")
            })
            .collect();
        assert!(factors.len() >= 2, "{case}: at least two meshes");
        let dir = cases_dir().join(case);
        let expected: Value = serde_json::from_str(
            &fs::read_to_string(dir.join("expected.json")).expect("expected.json"),
        )
        .expect("JSON");
        // A stress or a displacement, by what the quantity reads.
        let is_stress = |id: &str| {
            expected["quantities"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|q| q["id"] == id)
                .and_then(|q| q["measure"]["pointer"].as_str())
                .is_some_and(|p| p.contains("stress"))
        };
        // A reference of beam theory, which the solid's own converged value
        // is not (`converged.against` `own`): the finest mesh is measured
        // against the solid's converged value, extrapolated from the last
        // three meshes.
        let own = entry["converged"]["against"].as_str() == Some("own");
        // Per quantity: its value and relative error on each mesh.
        let mut values: BTreeMap<String, Vec<f64>> = BTreeMap::new();
        let mut errors: BTreeMap<String, Vec<f64>> = BTreeMap::new();
        for refine in &factors {
            let (outcomes, _) = match run_case_refined(&dir, *refine) {
                Ok(run) => run,
                Err(Unsupported(why)) => {
                    wrong.push(format!("{case} {refine:?}: not run ({why})"));
                    break;
                }
            };
            for o in outcomes {
                let Ok(value) = o.value else {
                    continue;
                };
                let error = (value - o.reference).abs() / o.reference.abs();
                table.push(format!(
                    "| {case} | {refine:?} | {} | {value:.6} | {} | {:.2} % |",
                    o.id,
                    o.reference,
                    100.0 * error
                ));
                values.entry(o.id.clone()).or_default().push(value);
                errors.entry(o.id).or_default().push(error);
            }
        }
        // A quantity we cannot measure is not judged, but one of the case's is.
        if !errors.values().any(|list| list.len() == factors.len()) {
            wrong.push(format!("{case}: no quantity measured on every mesh"));
        }
        for (id, list) in &errors {
            if list.len() != factors.len() {
                continue;
            }
            let allowed = if is_stress(id) { 0.03 } else { 0.01 };
            if own {
                let v = &values[id];
                let n = v.len();
                let size = |f: &[usize; 3]| 1.0 / f[0] as f64;
                assert!(
                    n >= 3 && factors.iter().all(|f| f[0] == f[1] && f[1] == f[2]),
                    "{case}: measured against its own converged value: three meshes or more, each refined alike in every direction"
                );
                let h = [
                    size(&factors[n - 3]),
                    size(&factors[n - 2]),
                    size(&factors[n - 1]),
                ];
                match richardson(h, [v[n - 3], v[n - 2], v[n - 1]]) {
                    Some((limit, order)) => {
                        let off = (v[n - 1] - limit).abs() / limit.abs();
                        let reference = expected["quantities"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .find(|q| q["id"] == id.as_str())
                            .and_then(|q| q["value"].as_f64())
                            .unwrap_or(f64::NAN);
                        // Shown, not asserted: how far the beam theory's
                        // value lies from the solid's.
                        table.push(format!(
                            "| {case} | converged | {id} | {limit:.6} (order {order:.2}) | {reference} | finest {:.2} % off it, the reference {:+.2} % |",
                            100.0 * off,
                            100.0 * (reference - limit) / limit.abs()
                        ));
                        if off > allowed {
                            wrong.push(format!(
                                "{case}: {id} on the finest mesh is {:.2} % off its converged value ({:.0} % allowed)",
                                100.0 * off,
                                100.0 * allowed
                            ));
                        }
                    }
                    None => wrong.push(format!(
                        "{case}: {id} does not converge: its changes between the last meshes do not shrink"
                    )),
                }
                continue;
            }
            let (first, last) = (list[0], list[list.len() - 1]);
            if last > allowed {
                wrong.push(format!(
                    "{case}: {id} is {:.2} % off on the finest mesh ({:.0} % allowed)",
                    100.0 * last,
                    100.0 * allowed
                ));
            }
            // (A quantity exact on every mesh, as a uniform extension is,
            // has no error to fall.)
            if last >= first && first > 0.005 {
                wrong.push(format!(
                    "{case}: {id}'s error does not fall: {:.2} % on the coarsest mesh, {:.2} % on the finest",
                    100.0 * first,
                    100.0 * last
                ));
            }
        }
    }
    println!("{}", table.join("\n"));
    assert!(cases > 0, "status.json names no case to refine");
    assert!(
        wrong.is_empty(),
        "{}\n\n{}",
        wrong.join("\n"),
        table.join("\n")
    );
}

/// Richardson's extrapolation of three meshes' values `v` at element sizes
/// `h` (coarsest first): `v(h) = L + C h^p` through the three, `p` found
/// by bisection between 0.25 and 8 (held at the bound beyond it). The
/// converged value `L` and the order `p`; none when the changes between
/// the meshes do not shrink with the same sign (no convergence to read).
fn richardson(h: [f64; 3], v: [f64; 3]) -> Option<(f64, f64)> {
    let (d12, d23) = (v[1] - v[0], v[2] - v[1]);
    if d23 == 0.0 {
        return Some((v[2], f64::INFINITY));
    }
    let target = d12 / d23;
    if target <= 1.0 {
        return None;
    }
    // (h0^p − h1^p) / (h1^p − h2^p), rising with p.
    let ratio = |p: f64| (h[0].powf(p) - h[1].powf(p)) / (h[1].powf(p) - h[2].powf(p));
    let (mut low, mut high) = (0.25_f64, 8.0_f64);
    let order = if target <= ratio(low) {
        low
    } else if target >= ratio(high) {
        high
    } else {
        for _ in 0..100 {
            let middle = 0.5 * (low + high);
            if ratio(middle) < target {
                low = middle;
            } else {
                high = middle;
            }
        }
        0.5 * (low + high)
    };
    let c = d12 / (h[1].powf(order) - h[0].powf(order));
    Some((v[2] - c * h[2].powf(order), order))
}

/// The displacements of every static step of a case, solved with
/// `settings`, in the steps' order.
fn static_displacements(dir: &Path, settings: SolverSettings) -> Run<Vec<Vec<Vec3>>> {
    let source = fs::read_to_string(dir.join("recipe.json")).expect("the case's recipe");
    let recipe: Value = serde_json::from_str(&source).expect("JSON");
    let mut model = Model {
        refine: [1, 1, 1],
        solver: Some(settings),
        ..Model::default()
    };
    for step in recipe.as_array().into_iter().flatten() {
        let command = text(step, "command")?;
        model.command(
            command,
            &step["params"],
            step.get("id").and_then(Value::as_str),
        )?;
    }
    let mut steps: Vec<(&String, &Solved)> = model.results.iter().collect();
    steps.sort_by_key(|(name, _)| *name);
    Ok(steps
        .into_iter()
        .filter_map(|(_, solved)| match solved {
            Solved::Static(result) => Some(result.displacement.clone()),
            _ => None,
        })
        .collect())
}

/// The GPU backend against the CPU on phase 1's verification meshes
/// (mitcad#1335 section 15, criterion 4; mitcad#3282): each linear static
/// case of the set solved by the iterative solver on the CPU and on the
/// GPU at the same tolerance (1e-12); the displacements differ by at most
/// 1e-6 of the largest. The GPU is asked for explicitly (a software
/// adapter when the machine has no hardware one). Whether it runs follows
/// `mitcad_fea::test_gpu` (mitcad#5694): a machine with no adapter at all
/// skips the comparison and says so (unless `MITCAD_FEA_REQUIRE_GPU` is
/// set; set to `hardware`, an adapter emulated on the CPU fails it too), a
/// GPU the backend cannot use fails it, also beside a software adapter.
/// Each case's step appends its row to the record `MITCAD_FEA_GPU_RECORD`
/// names (the ctest `core.fea_gpu`).
#[test]
fn gpu_backend_matches_the_cpu_on_the_phase_1_cases() {
    use mitcad_fea::test_gpu::{self, Adapters, Comparison, Decision, GpuRequirement};
    let adapters = Adapters::found();
    let device = match test_gpu::decide(GpuRequirement::from_env(), &adapters) {
        Ok(Decision::Run(name)) => name,
        Ok(Decision::Skip(why)) => {
            println!("{why}");
            return;
        }
        Err(why) => panic!("{why}"),
    };
    println!("GPU backend on {device}");
    let adapter_type = test_gpu::adapter_type(&device, adapters.hardware.as_deref());
    let on = |compute| SolverSettings {
        choice: SolverChoice::Iterative,
        tolerance: 1e-12,
        compute,
        ..SolverSettings::default()
    };
    let mut table = vec!["| case | step | difference |".to_owned()];
    let mut wrong = Vec::new();
    for case in [
        "cantilever-tet10",
        "patch-tet10",
        "lame-cylinder",
        "kirsch-plate",
        "nafems-le1",
        "nafems-le10",
    ] {
        let dir = cases_dir().join(case);
        let cpu = static_displacements(&dir, on(mitcad_fea::ComputeChoice::Cpu));
        let gpu = static_displacements(&dir, on(mitcad_fea::ComputeChoice::Gpu));
        let (cpu, gpu) = match (cpu, gpu) {
            (Ok(cpu), Ok(gpu)) => (cpu, gpu),
            (Err(Unsupported(why)), _) | (_, Err(Unsupported(why))) => {
                wrong.push(format!("{case}: not solved: {why}"));
                continue;
            }
        };
        if cpu.is_empty() || cpu.len() != gpu.len() {
            wrong.push(format!("{case}: no static step to compare"));
            continue;
        }
        for (step, (a, b)) in cpu.iter().zip(&gpu).enumerate() {
            let difference = test_gpu::relative_difference(a, b);
            table.push(format!("| {case} | {step} | {difference:.2e} |"));
            let name = format!("{case} step {step}");
            test_gpu::record(&Comparison {
                name: &name,
                device: &device,
                adapter_type,
                size: format!("{} nodes", a.len()),
                difference,
            })
            .expect("the GPU comparison's record is written");
            if difference.is_nan() || difference > test_gpu::LIMIT {
                wrong.push(format!("{case} step {step}: {difference:e}"));
            }
        }
    }
    println!("{}", table.join("\n"));
    assert!(
        wrong.is_empty(),
        "{}\n\n{}",
        wrong.join("\n"),
        table.join("\n")
    );
}
