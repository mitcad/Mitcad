// SPDX-License-Identifier: MIT
//! The finite element results on the reference meshes (mitcad#1335 section
//! 15, criterion 2, and section 16; mitcad#5180): MitCad's solver run on
//! the reference mesher's mesh of a body (`tools/mesher-reference/`, the
//! development tool of section 3, its mesh stored as nodes and tets) and on
//! MitCad's own mesh of the same body, the same study on both, so that the
//! meshers alone are compared.
//!
//! **The agreed study** names no faces, so both meshes get the same one: a
//! steel body (210 000 MPa, Poisson's ratio 0.3, 7.85 g/cm³) held where it
//! lies flat on its bounding box's lowest side along X, Y or Z (the first
//! of the six sides, lowest before highest, whose boundary triangles there
//! cover a hundredth of the side), under the standard gravity along the
//! next axis (Y after X, Z after Y, X after Z), downwards.
//!
//! The side is held by an elastic bed, alike in every direction, as stiff as
//! `BED_SIZES` element sizes of the steel, and every displacement is
//! measured from the held side's own motion (the rigid motion nearest to what
//! its surface does), so what the bed gives adds nothing to them
//! (mitcad#7358). Held fixed, the side's edge was a place where the stress
//! has no limit, as at a re-entrant corner: on the check's screw 90 % of the
//! reference mesh's error lay in the elements along it, and each split left
//! more than half of it.
//!
//! **The agreed points**, picked on the reference mesh: up to
//! [`POINTS`] element centroids inside the body, spread apart (each the
//! farthest from those picked before), none of their corners on the
//! surface, each at least an element size from every surface node and in
//! the far three quarters of the body from the held side, so neither the
//! held side's edge nor a re-entrant corner is among them.
//!
//! **The reference's values** are of the reference mesh split into eight
//! pieces an element, once or twice (`reference_split.rs`), as finely as
//! [`SPLIT_ELEMENTS`] allows (mitcad#7358). On the mesh as it came they carried
//! its own error, as large as the limits: up to 2.1 % in the largest
//! displacement and 3.8 % in the stresses at the points of the check's bodies.
//! A body whose largest displacement the splits do not settle within its limit
//! has no results.
//!
//! **Held to:** MitCad's mesh as it is, its stresses as a probe shows them:
//! the largest displacement and each point's displacement within 1 % of the
//! reference's largest; each point's von Mises stress
//! within 3 % of the reference's there, a point whose stress is under a
//! tenth of the points' largest compared against that tenth.

use std::collections::HashMap;

use mitcad_fea::element::{inverse3, surface_points};
use mitcad_fea::mesh::{TET10_EDGES, TET10_FACES};
use mitcad_fea::probe::{locate, values_at};
use mitcad_fea::{
    BodySetup, BoundaryFace, Control, Load, LoadKind, Material, Mesh, Selection, SolverSettings,
    StaticProblem, StaticResult, Support, SupportKind, Tet10, solve_static,
};
use mitcad_vec3::{self as v3, Vec3};
use serde_json::{Value, json};

use super::reference_split::{split, stress_at};

/// The most agreed points.
pub const POINTS: usize = 8;
/// The displacements' tolerance: a share of the reference's largest.
pub const DISPLACEMENT_TOLERANCE: f64 = 0.01;
/// The stresses' tolerance: a share of the reference's stress at the point.
pub const STRESS_TOLERANCE: f64 = 0.03;
/// The most elements the split reference mesh may have.
pub const SPLIT_ELEMENTS: usize = 250_000;
/// The elastic bed's stiffness: the steel's modulus over this many element
/// sizes. The body gives as much on it as on that much more steel.
const BED_SIZES: f64 = 4.0;
/// The memory the solve of the split reference mesh may take, in bytes: a
/// tool's run on request, not a check's.
const REFERENCE_MEMORY: u64 = 8 << 30;
/// The standard gravity, mm/s².
const GRAVITY: f64 = 9806.65;
/// The steel's modulus of elasticity, MPa.
const STEEL: f64 = 210_000.0;
/// How many candidates the points' pick tries at most.
const TRIES: usize = 400;

/// The axes' names.
const AXES: [&str; 3] = ["x", "y", "z"];

/// The face tag of the held side's triangles; every other boundary
/// triangle gets [`FREE`].
const HELD: u32 = 0;
const FREE: u32 = 1;

/// The agreed study's held side: a plane across `axis` (0 to 2) at `at`, on
/// an elastic bed of stiffness `bed` (N/mm³).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldSide {
    pub axis: usize,
    pub high: bool,
    pub at: f64,
    pub bed: f64,
}

impl HeldSide {
    /// The gravity: along the next axis, downwards.
    pub fn gravity(&self) -> Vec3 {
        let mut g = [0.0; 3];
        g[(self.axis + 1) % 3] = -GRAVITY;
        g
    }

    fn json(&self) -> Value {
        let axis = AXES[self.axis];
        json!({
            "axis": axis,
            "side": if self.high { "high" } else { "low" },
            "at": self.at,
            "bed": self.bed,
            "gravity": self.gravity(),
        })
    }

    fn of_json(value: &Value) -> Result<Self, String> {
        let axis = match value.get("axis").and_then(Value::as_str) {
            Some("x") => 0,
            Some("y") => 1,
            Some("z") => 2,
            _ => return Err("the study's held side has no axis x, y or z".to_owned()),
        };
        let high = match value.get("side").and_then(Value::as_str) {
            Some("low") => false,
            Some("high") => true,
            _ => return Err("the study's held side is neither low nor high".to_owned()),
        };
        let at = value
            .get("at")
            .and_then(Value::as_f64)
            .ok_or("the study's held side has no place")?;
        let bed = value.get("bed").and_then(Value::as_f64).ok_or(
            "the stored results are of the study before its elastic bed (mitcad#7358): write them again",
        )?;
        Ok(Self {
            axis,
            high,
            at,
            bed,
        })
    }
}

fn steel() -> Material {
    Material {
        name: "Reference steel".to_owned(),
        youngs_modulus: Some(STEEL),
        poisson_ratio: Some(0.3),
        density: Some(7.85e-9),
        yield_strength: None,
    }
}

fn point(value: &Value) -> Option<Vec3> {
    let a = value.as_array()?;
    match a.as_slice() {
        [x, y, z] => Some([x.as_f64()?, y.as_f64()?, z.as_f64()?]),
        _ => None,
    }
}

fn signed_volume(p: [Vec3; 4]) -> f64 {
    v3::dot(
        v3::sub(p[1], p[0]),
        v3::cross(v3::sub(p[2], p[0]), v3::sub(p[3], p[0])),
    ) / 6.0
}

/// The stored reference mesh (`{"nodes": [[x, y, z], …], "tets": [[a, b,
/// c, d] or ten indices, …]}`, 0-based, corners first) as a mesh of
/// quadratic tetrahedra: its own mid-edge nodes, each matched to the edge
/// it lies nearest the middle of, or new ones in the edges' middles; every
/// element positively oriented. The boundary is not tagged yet.
pub fn reference_mesh(value: &Value) -> Result<Mesh, String> {
    let mut nodes: Vec<Vec3> = value
        .get("nodes")
        .and_then(Value::as_array)
        .ok_or("the reference mesh has no nodes")?
        .iter()
        .enumerate()
        .map(|(i, p)| point(p).ok_or(format!("the reference mesh's node {i} is no point")))
        .collect::<Result<_, _>>()?;
    let tets = value
        .get("tets")
        .and_then(Value::as_array)
        .ok_or("the reference mesh has no tets")?;
    let count = nodes.len();
    let mut middles: HashMap<(usize, usize), usize> = HashMap::new();
    let mut elements = Vec::with_capacity(tets.len());
    for (t, tet) in tets.iter().enumerate() {
        let indices: Vec<usize> = tet
            .as_array()
            .ok_or(format!("the reference mesh's tet {t} is no list"))?
            .iter()
            .map(|i| {
                i.as_u64()
                    .map(|i| i as usize)
                    .filter(|i| *i < count)
                    .ok_or(format!("the reference mesh's tet {t} names no node"))
            })
            .collect::<Result<_, _>>()?;
        if indices.len() != 4 && indices.len() != 10 {
            return Err(format!(
                "the reference mesh's tet {t} has {} nodes, not 4 or 10",
                indices.len()
            ));
        }
        let mut corners = [indices[0], indices[1], indices[2], indices[3]];
        let volume = signed_volume(corners.map(|c| nodes[c]));
        if volume == 0.0 {
            return Err(format!("the reference mesh's tet {t} is flat"));
        }
        if volume < 0.0 {
            corners.swap(1, 2);
        }
        let mut element = [0usize; 10];
        element[..4].copy_from_slice(&corners);
        let mut own: Vec<usize> = indices[4..].to_vec();
        for (k, [a, b]) in TET10_EDGES.iter().enumerate() {
            let middle = v3::scale(v3::add(nodes[corners[*a]], nodes[corners[*b]]), 0.5);
            element[4 + k] = if own.is_empty() {
                let key = (corners[*a].min(corners[*b]), corners[*a].max(corners[*b]));
                *middles.entry(key).or_insert_with(|| {
                    nodes.push(middle);
                    nodes.len() - 1
                })
            } else {
                let nearest = (0..own.len())
                    .min_by(|i, j| {
                        v3::distance(nodes[own[*i]], middle)
                            .total_cmp(&v3::distance(nodes[own[*j]], middle))
                    })
                    .unwrap_or(0);
                own.swap_remove(nearest)
            };
        }
        elements.push(Tet10 {
            nodes: element,
            body: 0,
        });
    }
    if elements.is_empty() {
        return Err("the reference mesh has no tets".to_owned());
    }
    Ok(Mesh {
        nodes,
        elements,
        ..Mesh::default()
    })
}

/// The boundary triangles: the elements' faces no other element shares.
fn boundary(mesh: &Mesh) -> Vec<BoundaryFace> {
    let mut seen: HashMap<[usize; 3], (usize, usize, usize)> = HashMap::new();
    for (index, element) in mesh.elements.iter().enumerate() {
        for (local, face) in TET10_FACES.iter().enumerate() {
            let mut key = [
                element.nodes[face[0]],
                element.nodes[face[1]],
                element.nodes[face[2]],
            ];
            key.sort_unstable();
            seen.entry(key)
                .and_modify(|(count, _, _)| *count += 1)
                .or_insert((1, index, local));
        }
    }
    let mut faces: Vec<BoundaryFace> = seen
        .into_values()
        .filter(|(count, _, _)| *count == 1)
        .map(|(_, element, local)| BoundaryFace {
            element,
            local,
            face: FREE,
        })
        .collect();
    faces.sort_unstable_by_key(|f| (f.element, f.local));
    faces
}

fn bounds(mesh: &Mesh) -> (Vec3, Vec3) {
    let mut low = [f64::INFINITY; 3];
    let mut high = [f64::NEG_INFINITY; 3];
    for element in &mesh.elements {
        for node in &element.nodes[..4] {
            let p = mesh.nodes[*node];
            for k in 0..3 {
                low[k] = low[k].min(p[k]);
                high[k] = high[k].max(p[k]);
            }
        }
    }
    (low, high)
}

/// How near a node must be to the held side's plane to lie on it.
fn tolerance(low: Vec3, high: Vec3) -> f64 {
    1e-5 * v3::distance(low, high) + 1e-9
}

fn corners_of(mesh: &Mesh, face: &BoundaryFace) -> [Vec3; 3] {
    let nodes = mesh.face_nodes(face);
    [nodes[0], nodes[1], nodes[2]].map(|n| mesh.nodes[n])
}

fn on_side(corners: &[Vec3; 3], side: &HeldSide, tolerance: f64) -> bool {
    corners
        .iter()
        .all(|p| (p[side.axis] - side.at).abs() <= tolerance)
}

/// The held side of a mesh of elements of `size`: the first side of its
/// bounding box it lies flat on.
fn held_side(mesh: &Mesh, faces: &[BoundaryFace], size: f64) -> Result<HeldSide, String> {
    let (low, high) = bounds(mesh);
    let tolerance = tolerance(low, high);
    for axis in 0..3 {
        let (u, w) = ((axis + 1) % 3, (axis + 2) % 3);
        let side_area = (high[u] - low[u]) * (high[w] - low[w]);
        for high_side in [false, true] {
            let side = HeldSide {
                axis,
                high: high_side,
                at: if high_side { high[axis] } else { low[axis] },
                bed: STEEL / (BED_SIZES * size),
            };
            let area: f64 = faces
                .iter()
                .map(|f| corners_of(mesh, f))
                .filter(|c| on_side(c, &side, tolerance))
                .map(|c| 0.5 * v3::norm(v3::cross(v3::sub(c[1], c[0]), v3::sub(c[2], c[0]))))
                .sum();
            if area > 0.01 * side_area {
                return Ok(side);
            }
        }
    }
    Err("the body lies flat on no side of its bounding box: no agreed support".to_owned())
}

/// The mesh with its boundary tagged for the agreed study: the held
/// side's triangles [`HELD`], the others [`FREE`].
fn tagged(mut mesh: Mesh, faces: Vec<BoundaryFace>, side: &HeldSide) -> Result<Mesh, String> {
    let (low, high) = bounds(&mesh);
    let tolerance = tolerance(low, high);
    mesh.faces = faces;
    let mut held = 0;
    for index in 0..mesh.faces.len() {
        let corners = corners_of(&mesh, &mesh.faces[index]);
        if on_side(&corners, side, tolerance) {
            mesh.faces[index].face = HELD;
            held += 1;
        }
    }
    mesh.edges.clear();
    mesh.vertices.clear();
    if held == 0 {
        return Err(format!(
            "no surface lies on the held side ({} = {})",
            AXES[side.axis], side.at
        ));
    }
    Ok(mesh)
}

/// The displacements measured from the held side's own motion: the rigid
/// motion nearest to what its surface does, by its area, taken off every node.
fn from_held_side(mesh: &Mesh, displacement: &mut [Vec3]) {
    // Places of the held surface, their displacements and areas.
    let mut places: Vec<(Vec3, Vec3, f64)> = Vec::new();
    for face in mesh.faces_tagged(&[HELD]) {
        let nodes = mesh.face_nodes(face);
        for p in surface_points(&nodes.map(|n| mesh.nodes[n])) {
            let moved = nodes.iter().zip(p.shape).fold([0.0; 3], |sum, (n, share)| {
                v3::add_scaled(sum, displacement[*n], share)
            });
            places.push((p.point, moved, p.area));
        }
    }
    let area: f64 = places.iter().map(|(_, _, a)| a).sum();
    if area <= 0.0 {
        return;
    }
    let mean = |value: fn(&(Vec3, Vec3, f64)) -> Vec3| {
        places.iter().fold([0.0; 3], |sum, place| {
            v3::add_scaled(sum, value(place), place.2 / area)
        })
    };
    let centre = mean(|(p, _, _)| *p);
    let shift = mean(|(_, u, _)| *u);
    let mut inertia = [[0.0; 3]; 3];
    let mut moment = [0.0; 3];
    for (p, u, a) in &places {
        let d = v3::sub(*p, centre);
        for (i, row) in inertia.iter_mut().enumerate() {
            row[i] += a * v3::dot(d, d);
            for (entry, other) in row.iter_mut().zip(d) {
                *entry -= a * d[i] * other;
            }
        }
        moment = v3::add_scaled(moment, v3::cross(d, *u), *a);
    }
    let turn = inverse3(inertia).map_or([0.0; 3], |(m, _)| m.map(|row| v3::dot(row, moment)));
    for (node, u) in mesh.nodes.iter().zip(displacement) {
        let rigid = v3::add(shift, v3::cross(turn, v3::sub(*node, centre)));
        *u = v3::sub(*u, rigid);
    }
}

/// The agreed study solved on a tagged mesh, its displacements measured from
/// the held side's own motion.
fn solve(
    mesh: Mesh,
    side: &HeldSide,
    settings: &SolverSettings,
) -> Result<(Mesh, StaticResult), String> {
    let problem = StaticProblem {
        mesh,
        bodies: vec![BodySetup {
            name: "Body".to_owned(),
            material: 0,
        }],
        materials: vec![steel()],
        supports: vec![Support {
            name: "Held".to_owned(),
            selection: Selection::faces(&[HELD]),
            kind: SupportKind::Elastic {
                stiffness: side.bed,
                per_area: true,
                every_direction: true,
            },
        }],
        loads: vec![Load {
            name: "Weight".to_owned(),
            kind: LoadKind::Gravity {
                acceleration: side.gravity(),
            },
        }],
        load_cases: Vec::new(),
        contacts: Vec::new(),
    };
    let solution = solve_static(&problem, settings, &Control::none())
        .map_err(|e| format!("the agreed study could not be solved: {e}"))?;
    let mut case = solution
        .cases
        .into_iter()
        .next()
        .ok_or("the agreed study gave no results")?;
    from_held_side(&problem.mesh, &mut case.displacement);
    Ok((problem.mesh, case))
}

/// The agreed points on the reference mesh (see the module), each with the
/// element it is the middle of.
fn agreed_points(
    mesh: &Mesh,
    faces: &[BoundaryFace],
    side: &HeldSide,
    size: f64,
) -> Vec<(usize, Vec3)> {
    let mut on_surface = vec![false; mesh.nodes.len()];
    for face in faces {
        for node in mesh.face_nodes(face) {
            on_surface[node] = true;
        }
    }
    let surface: Vec<Vec3> = on_surface
        .iter()
        .enumerate()
        .filter(|(_, s)| **s)
        .map(|(n, _)| mesh.nodes[n])
        .collect();
    let (low, high) = bounds(mesh);
    let length = high[side.axis] - low[side.axis];
    let candidates: Vec<(usize, Vec3, f64)> = mesh
        .elements
        .iter()
        .enumerate()
        .filter(|(_, e)| e.nodes[..4].iter().all(|n| !on_surface[*n]))
        .map(|(index, e)| {
            let c = e.nodes[..4]
                .iter()
                .fold([0.0; 3], |sum, n| v3::add_scaled(sum, mesh.nodes[*n], 0.25));
            (index, c, (c[side.axis] - side.at).abs())
        })
        .filter(|(_, _, away)| *away >= 0.25 * length)
        .collect();
    // Farthest-point picking from the place farthest from the held side.
    let mut score: Vec<f64> = candidates.iter().map(|(_, _, away)| *away).collect();
    let mut picked: Vec<(usize, Vec3)> = Vec::new();
    for _ in 0..TRIES {
        if picked.len() == POINTS {
            break;
        }
        let Some((best, value)) = score
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(i, v)| (i, *v))
        else {
            break;
        };
        if value < 0.0 {
            break;
        }
        let (element, at, _) = candidates[best];
        let clear = surface.iter().all(|p| v3::distance(*p, at) >= size);
        if !clear {
            score[best] = -1.0;
            continue;
        }
        picked.push((element, at));
        for (i, (_, c, _)) in candidates.iter().enumerate() {
            if score[i] >= 0.0 {
                // After the first pick the score is the distance from the
                // points picked.
                let distance = picked
                    .iter()
                    .map(|(_, p)| v3::distance(*p, *c))
                    .fold(f64::INFINITY, f64::min);
                score[i] = distance;
            }
        }
        score[best] = -1.0;
    }
    picked
}

/// The displacement's size and the von Mises stress at a point, or None
/// outside the mesh.
fn values(mesh: &Mesh, result: &StaticResult, at: Vec3) -> Option<(f64, f64)> {
    let location = locate(mesh, at)?;
    let values = values_at(mesh, result, location);
    Some((v3::norm(values.displacement), values.stress.von_mises()))
}

/// The agreed study solved on the stored reference mesh split as finely as
/// `most` elements allow ([`SPLIT_ELEMENTS`] for the stored set; once or
/// twice), as `<name>.results.json` keeps it: `study` (the held side's `axis`,
/// `side`, `at`, the `bed`'s stiffness and the `gravity`), `max_size`,
/// `bounds`, `nodes` and `elements` (of the reference mesh), `splits`,
/// `moved` (how much the last split changed the largest displacement, a share
/// of it), `max_displacement` (mm) and `points` (each `at`, `displacement` in
/// mm and `von_mises` in MPa). Refused where the mesh is too large to split,
/// and where the splits have not settled the largest displacement.
pub fn reference_results(stored: &Value, size: f64, most: usize) -> Result<Value, String> {
    let whole = reference_mesh(stored)?;
    let (nodes, elements) = (whole.nodes.len(), whole.elements.len());
    let splits = (1..=2)
        .rev()
        .find(|k| elements.saturating_mul(8usize.pow(*k)) <= most)
        .ok_or(format!(
            "the reference mesh's {elements} elements are too many to split ({most} at most)"
        ))?;
    let faces = boundary(&whole);
    let side = held_side(&whole, &faces, size)?;
    let points = agreed_points(&whole, &faces, &side, size);
    let (low, high) = bounds(&whole);
    let settings = SolverSettings {
        memory_limit: REFERENCE_MEMORY,
        ..SolverSettings::default()
    };
    let solved = |mesh: Mesh| {
        let faces = boundary(&mesh);
        solve(tagged(mesh, faces, &side)?, &side, &settings)
    };
    // The mesh split one time fewer, for what the last split changes.
    let before = (1..splits).fold(whole, |mesh, _| split(&mesh));
    let mesh = split(&before);
    let (_, coarser) = solved(before)?.1.max_displacement();
    let (mesh, result) = solved(mesh)?;
    let (_, largest) = result.max_displacement();
    let moved = (largest - coarser).abs() / largest;
    // Where the error falls with the square of the size, a third of what the
    // last split changed is left.
    if moved.is_nan() || moved / 3.0 > DISPLACEMENT_TOLERANCE {
        return Err(format!(
            "the reference mesh is too coarse for the 1 %: its last split ({splits}) moved the largest displacement by {:.2} %",
            100.0 * moved
        ));
    }
    let points: Vec<Value> = points
        .into_iter()
        .filter_map(|(element, at)| {
            let (displacement, _) = values(&mesh, &result, at)?;
            let stress = stress_at(&mesh, &result, element, splits, at, size)?;
            Some(json!({
                "at": at,
                "displacement": displacement,
                "von_mises": stress.von_mises(),
            }))
        })
        .collect();
    Ok(json!({
        "study": side.json(),
        "max_size": size,
        "bounds": {"min": low, "max": high},
        "nodes": nodes,
        "elements": elements,
        "splits": splits,
        "moved": moved,
        "max_displacement": largest,
        "points": points,
    }))
}

fn number(value: &Value, key: &str) -> Result<f64, String> {
    value
        .get(key)
        .and_then(Value::as_f64)
        .ok_or(format!("the stored results have no {key}"))
}

/// MitCad's own mesh of the body (its faces' tags are replaced) solved in
/// the agreed study and held to the stored results of the reference mesh
/// ([`reference_results`]): `failures` (each place it is off by more than
/// the tolerance, in words; none: within them), with `max_displacement`
/// and `points` as solved on this mesh.
pub fn compare_results(mesh: Mesh, reference: &Value) -> Result<Value, String> {
    let side = HeldSide::of_json(
        reference
            .get("study")
            .ok_or("the stored results have no study")?,
    )?;
    let size = number(reference, "max_size")?;
    let mut failures = Vec::new();
    let bounds_of = |key: &str| {
        reference
            .get("bounds")
            .and_then(|b| b.get(key))
            .and_then(point)
    };
    let (low, high) = bounds(&mesh);
    match (bounds_of("min"), bounds_of("max")) {
        (Some(min), Some(max)) => {
            let off = (0..3)
                .map(|k| (min[k] - low[k]).abs().max((max[k] - high[k]).abs()))
                .fold(0.0, f64::max);
            if off > size {
                failures.push(format!(
                    "the body's box is {off:.3} mm from the reference mesh's: not the same body or not in the same place"
                ));
                return Ok(json!({"failures": failures}));
            }
        }
        _ => return Err("the stored results have no bounds".to_owned()),
    }
    let faces = boundary(&mesh);
    let mesh = tagged(mesh, faces, &side)?;
    let (mesh, result) = solve(mesh, &side, &SolverSettings::default())?;
    let (_, largest) = result.max_displacement();
    let reference_largest = number(reference, "max_displacement")?;
    let allowed = DISPLACEMENT_TOLERANCE * reference_largest;
    if (largest - reference_largest).abs() > allowed {
        failures.push(format!(
            "the largest displacement {largest:.6} mm is {:.2} % from the reference's {reference_largest:.6} mm (1 % allowed)",
            100.0 * (largest - reference_largest).abs() / reference_largest
        ));
    }
    let stored = reference
        .get("points")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let largest_stress = stored
        .iter()
        .filter_map(|p| p.get("von_mises").and_then(Value::as_f64))
        .fold(0.0, f64::max);
    let mut points = Vec::new();
    for (i, p) in stored.iter().enumerate() {
        let at = p
            .get("at")
            .and_then(point)
            .ok_or(format!("the stored point {i} has no place"))?;
        let displacement = number(p, "displacement")?;
        let von_mises = number(p, "von_mises")?;
        let Some((ours, our_stress)) = values(&mesh, &result, at) else {
            failures.push(format!(
                "point {} ({:.3}, {:.3}, {:.3}) is outside the mesh",
                i + 1,
                at[0],
                at[1],
                at[2]
            ));
            continue;
        };
        if (ours - displacement).abs() > allowed {
            failures.push(format!(
                "point {}: the displacement {ours:.6} mm against the reference's {displacement:.6} mm, {:.2} % of its largest (1 % allowed)",
                i + 1,
                100.0 * (ours - displacement).abs() / reference_largest
            ));
        }
        let base = von_mises.abs().max(0.1 * largest_stress);
        if (our_stress - von_mises).abs() > STRESS_TOLERANCE * base {
            failures.push(format!(
                "point {}: the von Mises stress {our_stress:.6} MPa against the reference's {von_mises:.6} MPa, {:.2} % off (3 % allowed)",
                i + 1,
                100.0 * (our_stress - von_mises).abs() / base
            ));
        }
        points.push(json!({"at": at, "displacement": ours, "von_mises": our_stress}));
    }
    Ok(json!({
        "failures": failures,
        "max_displacement": largest,
        "points": points,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bar `length` long along x, 10 × 10, as a stored mesh of `nx` ×
    /// `ny` × `ny` boxes of six tets each (linear: the corners only).
    fn stored_bar(length: f64, nx: usize, ny: usize) -> Value {
        let nz = ny;
        let step = [length / nx as f64, 10.0 / ny as f64, 10.0 / nz as f64];
        let index = |i: usize, j: usize, k: usize| (k * (ny + 1) + j) * (nx + 1) + i;
        let mut nodes = Vec::new();
        for k in 0..=nz {
            for j in 0..=ny {
                for i in 0..=nx {
                    nodes.push(json!([
                        i as f64 * step[0],
                        j as f64 * step[1],
                        k as f64 * step[2]
                    ]));
                }
            }
        }
        let mut tets = Vec::new();
        for k in 0..nz {
            for j in 0..ny {
                for i in 0..nx {
                    let c = [
                        index(i, j, k),
                        index(i + 1, j, k),
                        index(i + 1, j + 1, k),
                        index(i, j + 1, k),
                        index(i, j, k + 1),
                        index(i + 1, j, k + 1),
                        index(i + 1, j + 1, k + 1),
                        index(i, j + 1, k + 1),
                    ];
                    // The six tets around the diagonal 0–6 (some negatively
                    // ordered: the reading turns them).
                    for [a, b] in [[1, 2], [2, 3], [3, 7], [7, 4], [4, 5], [5, 1]] {
                        tets.push(json!([c[0], c[a], c[b], c[6]]));
                    }
                }
            }
        }
        json!({"nodes": nodes, "tets": tets})
    }

    #[test]
    fn a_stored_mesh_is_read_as_oriented_quadratic_tetrahedra() {
        let mesh = reference_mesh(&stored_bar(40.0, 4, 2)).unwrap();
        assert_eq!(mesh.elements.len(), 4 * 2 * 2 * 6);
        let volume: f64 = mesh
            .elements
            .iter()
            .map(|e| {
                let p = [e.nodes[0], e.nodes[1], e.nodes[2], e.nodes[3]].map(|n| mesh.nodes[n]);
                let v = signed_volume(p);
                assert!(v > 0.0);
                v
            })
            .sum();
        assert!((volume - 4000.0).abs() < 1e-9, "{volume}");
        // The mid-edge nodes in the edges' middles, shared by the elements
        // that share the edge.
        let e = &mesh.elements[0];
        for (k, [a, b]) in TET10_EDGES.iter().enumerate() {
            let middle = v3::scale(
                v3::add(mesh.nodes[e.nodes[*a]], mesh.nodes[e.nodes[*b]]),
                0.5,
            );
            assert!(v3::distance(mesh.nodes[e.nodes[4 + k]], middle) < 1e-12);
        }
        // Its boundary: the bar's six sides, two triangles a square.
        let faces = boundary(&mesh);
        assert_eq!(faces.len(), 2 * (2 * 4 * 2 + 2 * 4 * 2 + 2 * 2 * 2));
        // Refusals in words.
        assert!(reference_mesh(&json!({"nodes": [[0, 0, 0]], "tets": [[0, 0, 0, 5]]})).is_err());
        assert!(reference_mesh(&json!({"nodes": [], "tets": []})).is_err());
    }

    #[test]
    fn our_mesh_of_the_same_body_is_held_to_the_stored_results() {
        // The reference: a bar of 8 × 4 × 4 boxes; agreed points inside it,
        // an element size from its surface and away from the held end.
        let reference = reference_results(&stored_bar(40.0, 8, 4), 2.5, 7_000).unwrap();
        assert_eq!(reference["splits"], 1);
        assert!(reference["moved"].as_f64().unwrap() < 0.002, "{reference}");
        assert_eq!(reference["study"]["axis"], "x");
        assert_eq!(reference["study"]["side"], "low");
        let largest = reference["max_displacement"].as_f64().unwrap();
        assert!(largest > 0.0);
        let points = reference["points"].as_array().unwrap();
        assert!(!points.is_empty() && points.len() <= POINTS, "{reference}");
        for p in points {
            let at = point(&p["at"]).unwrap();
            assert!(at[0] >= 10.0 && at[0] <= 37.5, "{at:?}");
            assert!(
                (2.5..=7.5).contains(&at[1]) && (2.5..=7.5).contains(&at[2]),
                "{at:?}"
            );
            assert!(p["von_mises"].as_f64().unwrap() > 0.0);
        }
        // The reference mesh as it is: within the limits of itself split.
        let same =
            compare_results(reference_mesh(&stored_bar(40.0, 8, 4)).unwrap(), &reference).unwrap();
        assert_eq!(same["failures"], json!([]), "{same}");
        assert_eq!(same["points"].as_array().unwrap().len(), points.len());
        // Stored results made a tenth larger: each value off and said so.
        let mut off = reference.clone();
        off["max_displacement"] = json!(largest * 1.1);
        off["points"][0]["von_mises"] = json!(points[0]["von_mises"].as_f64().unwrap() * 1.1);
        let failures =
            compare_results(reference_mesh(&stored_bar(40.0, 8, 4)).unwrap(), &off).unwrap();
        let words = failures["failures"].as_array().unwrap();
        assert!(
            words[0]
                .as_str()
                .unwrap()
                .starts_with("the largest displacement"),
            "{failures}"
        );
        assert!(
            words.iter().any(|w| w
                .as_str()
                .unwrap()
                .starts_with("point 1: the von Mises stress")),
            "{failures}"
        );
        // Another body (a bar twice as long) is refused by its box.
        let other =
            compare_results(reference_mesh(&stored_bar(80.0, 8, 4)).unwrap(), &reference).unwrap();
        assert!(
            other["failures"][0]
                .as_str()
                .unwrap()
                .contains("not the same body"),
            "{other}"
        );
    }
}
