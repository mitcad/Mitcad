// SPDX-License-Identifier: MIT
//! The stiffness of pressures that turn with the wall they press.
//!
//! A pressure `p` stays square to its face, so a movement `u` of the face
//! changes its nodal forces. With the face's surface vectors `x_s` and
//! `x_t` (`n dA = x_s × x_t ds dt`):
//!
//! `δF_a = −∫ p N_a (u_s × x_t + x_s × u_t) ds dt`
//!
//! and its stiffness `−∂F/∂u` belongs beside the geometric stiffness in
//! linear buckling and in a prestressed modal analysis. A long tube under
//! outside pressure then buckles at `3 E'I/R³`; at `4 E'I/R³` when the
//! pressure keeps its first directions (H. E. Williams, "The Stability of
//! Circular Rings Under a Uniformly Distributed Radial Load", JPL Technical
//! Report 32-1421, 1970).
//!
//! The matrix is made symmetric. On a closed wall, and on one whose edges
//! are held or end at a symmetry plane, that leaves nothing out; at a free
//! edge of a pressed area it leaves out the edge's part, which has no
//! potential. A liquid's pressure turns with the wall too, at the depth its
//! places had.
//!
//! **A flat area pressed on its own**, a column's end, would keep half of a
//! push across the column that its free edge has no potential for, and the
//! column no load it buckles at. Such an area takes the potential it has:
//! `p` times the volume it sweeps along its normal `n`, `V = ∫ w dA'` with
//! `w = u · n` and `dA'` the moved area's part along `n`. Its second
//! variation, `p ∫ (δw div u + w div δu) dA`, is the matrix above where the
//! edges are held, and at a free end it leaves the whole force its direction,
//! as Euler's column has it.
//!
//! **A nonlinear analysis** with rubber or with contacts that open has the
//! matrix of the first formula in its tangent, on the faces as they have moved
//! ([`Turning`], mitcad#7034).

use std::collections::{BTreeMap, BTreeSet};

use mitcad_vec3::{self as v3, Vec3};

use crate::element::{self, SurfacePoint};
use crate::error::FeaError;
use crate::face_part::PartLoad;
use crate::loads::{self, Out};
use crate::mesh::{BoundaryFace, Mesh, TET10_FACES};
use crate::setup::{Load, LoadKind};

/// An element's matrix in its nodes' global components.
pub(crate) type Matrix = Box<[[f64; 30]; 30]>;

/// A boundary triangle by its element and which of its faces it is.
type FaceKey = (usize, usize);

/// An area is flat when no node lies farther off its plane than this times
/// its size.
const FLAT: f64 = 1e-6;

/// Two triangles beside each other are one pressed area when the smaller
/// pressure is at least this times the larger.
const ALIKE: f64 = 0.5;

/// Whether a load is a pressure, of a liquid too.
fn presses(load: &Load) -> bool {
    matches!(
        load.kind,
        LoadKind::Pressure { .. }
            | LoadKind::OnPart {
                load: PartLoad::Pressure { .. },
                ..
            }
    )
}

/// A pressed boundary triangle.
struct Pressed {
    key: FaceKey,
    nodes: [usize; 6],
    /// Its mean pressure.
    pressure: f64,
}

/// The pressed triangles of the areas that are flat and end at their edges:
/// no triangle in another plane beside them is pressed about as hard.
fn flat_faces(
    mesh: &Mesh,
    loads: &[Load],
    chosen: &[(usize, f64)],
) -> Result<BTreeSet<FaceKey>, FeaError> {
    let mut forces: BTreeMap<FaceKey, ([usize; 6], f64)> = BTreeMap::new();
    for &(index, factor) in chosen {
        let load = &loads[index];
        if !presses(load) {
            continue;
        }
        let mut each = |face: &BoundaryFace, point: &SurfacePoint, traction: Vec3| {
            let sum = forces
                .entry((face.element, face.local))
                .or_insert_with(|| (mesh.face_nodes(face), 0.0));
            sum.1 -= factor * v3::dot(traction, point.normal) * point.area;
        };
        loads::face_load(mesh, load, &mut Out::Each(&mut each))?;
    }
    let faces: Vec<Pressed> = forces
        .into_iter()
        .filter_map(|(key, (nodes, force))| {
            let [a, b, c] = [nodes[0], nodes[1], nodes[2]].map(|node| mesh.nodes[node]);
            let area = 0.5 * v3::norm(v3::cross(v3::sub(b, a), v3::sub(c, a)));
            (area > 0.0 && force != 0.0).then(|| Pressed {
                key,
                nodes,
                pressure: force / area,
            })
        })
        .collect();
    let mut beside: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for (index, face) in faces.iter().enumerate() {
        for edge in edges(&face.nodes) {
            beside.entry(edge).or_default().push(index);
        }
    }
    let alike =
        |a: f64, b: f64| a * b > 0.0 && a.abs().min(b.abs()) >= ALIKE * a.abs().max(b.abs());
    let mut flat = BTreeSet::new();
    let mut seen = vec![false; faces.len()];
    for first in 0..faces.len() {
        if seen[first] {
            continue;
        }
        seen[first] = true;
        let mut area = vec![first];
        let mut next = 0;
        while next < area.len() {
            let face = &faces[area[next]];
            next += 1;
            for other in edges(&face.nodes)
                .iter()
                .filter_map(|e| beside.get(e))
                .flatten()
            {
                if !seen[*other] && alike(face.pressure, faces[*other].pressure) {
                    seen[*other] = true;
                    area.push(*other);
                }
            }
        }
        if is_flat(mesh, &faces, &area) {
            flat.extend(area.iter().map(|&index| faces[index].key));
        }
    }
    Ok(flat)
}

/// A triangle's edges by their corners, the smaller node first.
fn edges(nodes: &[usize; 6]) -> [(usize, usize); 3] {
    [(0, 1), (1, 2), (2, 0)].map(|(a, b)| {
        let (a, b) = (nodes[a], nodes[b]);
        (a.min(b), a.max(b))
    })
}

/// Whether all nodes of the triangles `area` lie in one plane.
fn is_flat(mesh: &Mesh, faces: &[Pressed], area: &[usize]) -> bool {
    // The plane of the largest triangle, whose normal is the surest.
    let mut normal = [0.0; 3];
    for &index in area {
        let [a, b, c] = [0, 1, 2].map(|k| mesh.nodes[faces[index].nodes[k]]);
        let own = v3::cross(v3::sub(b, a), v3::sub(c, a));
        if v3::norm(own) > v3::norm(normal) {
            normal = own;
        }
    }
    let Some(normal) = v3::unit(normal) else {
        return false;
    };
    let from = mesh.nodes[faces[area[0]].nodes[0]];
    let (mut size, mut off) = (0.0_f64, 0.0_f64);
    for node in area.iter().flat_map(|&index| faces[index].nodes) {
        let d = v3::sub(mesh.nodes[node], from);
        size = size.max(v3::norm(d));
        off = off.max(v3::dot(d, normal).abs());
    }
    off <= FLAT * size
}

/// The stiffness of the pressures among `chosen` (indices into `loads`
/// with their factors), per element that has a pressed face.
pub(crate) fn of_loads(
    mesh: &Mesh,
    loads: &[Load],
    chosen: &[(usize, f64)],
) -> Result<BTreeMap<usize, Matrix>, FeaError> {
    let flat = flat_faces(mesh, loads, chosen)?;
    let mut matrices = BTreeMap::new();
    for &(index, factor) in chosen {
        let load = &loads[index];
        if !presses(load) {
            continue;
        }
        let mut each = |face: &BoundaryFace, point: &SurfacePoint, traction: Vec3| {
            let matrix = matrices
                .entry(face.element)
                .or_insert_with(|| Box::new([[0.0; 30]; 30]));
            let on_flat = flat.contains(&(face.element, face.local));
            let x = mesh.face_nodes(face).map(|node| mesh.nodes[node]);
            add_point(&x, face.local, point, (factor, on_flat), traction, matrix);
        };
        loads::face_load(mesh, load, &mut Out::Each(&mut each))?;
    }
    make_symmetric(&mut matrices);
    Ok(matrices)
}

/// The stiffness of pressures on the faces as they have moved, taken up point
/// by point as their forces are integrated.
pub(crate) struct Turning<'a> {
    mesh: &'a Mesh,
    /// The nodes' places now.
    moved: &'a [Vec3],
    matrices: BTreeMap<usize, Matrix>,
}

impl<'a> Turning<'a> {
    pub(crate) fn new(mesh: &'a Mesh, moved: &'a [Vec3]) -> Self {
        Self {
            mesh,
            moved,
            matrices: BTreeMap::new(),
        }
    }

    /// Takes up an integration point of a moved face with its traction.
    pub(crate) fn add(&mut self, face: &BoundaryFace, point: &SurfacePoint, traction: Vec3) {
        let x = self.mesh.face_nodes(face).map(|node| self.moved[node]);
        let matrix = self
            .matrices
            .entry(face.element)
            .or_insert_with(|| Box::new([[0.0; 30]; 30]));
        add_point(&x, face.local, point, (1.0, false), traction, matrix);
    }

    /// Per element that has a pressed face its matrix, made symmetric.
    pub(crate) fn matrices(mut self) -> BTreeMap<usize, Matrix> {
        make_symmetric(&mut self.matrices);
        self.matrices
    }
}

fn make_symmetric(matrices: &mut BTreeMap<usize, Matrix>) {
    for matrix in matrices.values_mut() {
        for a in 0..30 {
            for b in 0..a {
                let mean = 0.5 * (matrix[a][b] + matrix[b][a]);
                matrix[a][b] = mean;
                matrix[b][a] = mean;
            }
        }
    }
}

/// Adds the part of one integration point of the face `local` of its element.
/// The face's nodes are at `x`, the pressure is `factor` times the one that
/// gives `traction`; on a flat area (`on_flat`) twice its part along the
/// normal, which made symmetric is that area's own (see the module).
fn add_point(
    x: &[Vec3; 6],
    local: usize,
    point: &SurfacePoint,
    (factor, on_flat): (f64, bool),
    traction: Vec3,
    matrix: &mut [[f64; 30]; 30],
) {
    // The point's place in the triangle, from its shape functions.
    let n = &point.shape;
    let (s, t) = (n[1] + 0.5 * (n[3] + n[4]), n[2] + 0.5 * (n[4] + n[5]));
    let (_, d) = element::tri6_shape(s, t);
    let mut along = [[0.0; 3]; 2];
    for k in 0..6 {
        for (sum, share) in along.iter_mut().zip(d[k]) {
            *sum = v3::add_scaled(*sum, x[k], share);
        }
    }
    let size = v3::norm(v3::cross(along[0], along[1]));
    if size <= 0.0 {
        return;
    }
    let pressure = -factor * v3::dot(traction, point.normal);
    let weight = pressure * point.area / size;
    let [turn_s, turn_t] = along.map(cross_matrix);
    let local = TET10_FACES[local];
    let normal = point.normal;
    for b in 0..6 {
        // How a movement of node b changes `n dA`, by component.
        let mut change: [Vec3; 3] = std::array::from_fn(|i| {
            std::array::from_fn(|j| d[b][1] * turn_s[i][j] - d[b][0] * turn_t[i][j])
        });
        if on_flat {
            let along: Vec3 =
                std::array::from_fn(|j| (0..3).map(|k| normal[k] * change[k][j]).sum());
            change = normal.map(|part| v3::scale(along, 2.0 * part));
        }
        for a in 0..6 {
            for i in 0..3 {
                for j in 0..3 {
                    matrix[3 * local[a] + i][3 * local[b] + j] += weight * n[a] * change[i][j];
                }
            }
        }
    }
}

/// The matrix of `u ↦ v × u`.
fn cross_matrix(v: Vec3) -> [Vec3; 3] {
    [[0.0, -v[2], v[1]], [v[2], 0.0, -v[0]], [-v[1], v[0], 0.0]]
}
