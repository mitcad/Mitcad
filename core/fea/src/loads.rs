// SPDX-License-Identifier: MIT
//! Loads as consistent nodal forces: tractions integrated over the
//! boundary triangles with the tri6 shape functions, line forces over the
//! edge segments, body forces over the elements. A load on faces can also
//! be given as forces at points spread over its faces
//! ([`face_point_forces`], for the voxel model of a topology optimisation).

use mitcad_vec3::{self as v3, Vec3};

use crate::element::{self, SurfacePoint};
use crate::error::FeaError;
use crate::loads_along;
use crate::mesh::{BoundaryFace, Mesh};
use crate::setup::{Load, LoadKind, Target};
use crate::{face_part, point_mass};

/// The nodal forces of load `index` of `loads`, as [`nodal_forces`] gives
/// them, with what gravity or a rotation does to the point masses among the
/// loads (mitcad#6151).
pub fn forces_of(
    mesh: &Mesh,
    loads: &[Load],
    index: usize,
    density: &dyn Fn(usize) -> Result<f64, FeaError>,
) -> Result<Vec<Vec3>, FeaError> {
    let load = &loads[index];
    let mut forces = nodal_forces(mesh, load, density)?;
    point_mass::add_pull(mesh, loads, load, &mut forces)?;
    Ok(forces)
}

/// The nodal forces (one per node, global) of `load` alone. `density(body)`
/// gives a body's density (gravity and rotation ask for it).
pub fn nodal_forces(
    mesh: &Mesh,
    load: &Load,
    density: &dyn Fn(usize) -> Result<f64, FeaError>,
) -> Result<Vec<Vec3>, FeaError> {
    let name = &load.name;
    let mut forces = vec![[0.0; 3]; mesh.nodes.len()];
    if face_load(mesh, load, &mut Out::Nodes(&mut forces))? {
        return Ok(forces);
    }
    let nothing = || FeaError::Setup(format!("load {name} selects nothing in the mesh"));
    match &load.kind {
        LoadKind::Force { target, force } => match target {
            // On faces: integrated above.
            Target::Faces(_) => {}
            Target::Edges(tags) => {
                let length: f64 = mesh
                    .edges_tagged(tags)
                    .map(|edge| {
                        let x = edge.nodes.map(|node| mesh.nodes[node]);
                        element::line_points(&x)
                            .map(|point| point.length)
                            .sum::<f64>()
                    })
                    .sum();
                if length <= 0.0 {
                    return Err(nothing());
                }
                let per_length = v3::scale(*force, 1.0 / length);
                for edge in mesh.edges_tagged(tags) {
                    let x = edge.nodes.map(|node| mesh.nodes[node]);
                    for point in element::line_points(&x) {
                        for (node, n) in edge.nodes.iter().zip(point.shape) {
                            forces[*node] =
                                v3::add_scaled(forces[*node], per_length, n * point.length);
                        }
                    }
                }
            }
            Target::Vertices(tags) => {
                let mut nodes: Vec<usize> = mesh.vertices_tagged(tags).collect();
                nodes.sort_unstable();
                nodes.dedup();
                if nodes.is_empty() {
                    return Err(nothing());
                }
                let share = v3::scale(*force, 1.0 / nodes.len() as f64);
                for node in nodes {
                    forces[node] = v3::add(forces[node], share);
                }
            }
        },
        LoadKind::Gravity { acceleration } => {
            for (index, tet) in mesh.elements.iter().enumerate() {
                let rho = density(tet.body)?;
                let points = mesh.element_points(index);
                let element_forces = element::body_force(&points, v3::scale(*acceleration, rho))
                    .ok_or_else(|| FeaError::InvalidMesh(format!("element {index} is flat")))?;
                for (node, force) in tet.nodes.iter().zip(element_forces) {
                    forces[*node] = v3::add(forces[*node], force);
                }
            }
        }
        LoadKind::Rotation { axis, speed } => {
            loads_along::rotation(mesh, name, axis, *speed, density, &mut forces)?;
        }
        LoadKind::Along { parts } => {
            if parts.is_empty() {
                return Err(nothing());
            }
            for part in parts {
                loads_along::along(mesh, name, &part.faces, &part.lines, &mut forces)?;
            }
        }
        // The loads on faces: integrated above.
        LoadKind::Pressure { .. }
        | LoadKind::Moment { .. }
        | LoadKind::Remote { .. }
        | LoadKind::Bearing { .. }
        | LoadKind::OnPart { .. }
        | LoadKind::PointMass { .. } => {}
    }
    Ok(forces)
}

/// A load on faces as forces at points spread over its faces
/// (mitcad#3281): the tractions [`nodal_forces`] integrates, over the
/// faces cut into triangles whose sides are at most `size`, each
/// integration point's share at its place (they add up to the same force
/// and moment). `None` for a load that is not on faces (on edges or
/// vertices, gravity). The voxel model of a topology optimisation spreads
/// them over its voxels, so that the few loaded nodes of a mesh coarser
/// than the voxels do not become point loads.
pub fn face_point_forces(
    mesh: &Mesh,
    load: &Load,
    size: f64,
) -> Result<Option<Vec<(Vec3, Vec3)>>, FeaError> {
    let mut forces = Vec::new();
    let on_faces = face_load(
        mesh,
        load,
        &mut Out::Points {
            size,
            forces: &mut forces,
        },
    )?;
    Ok(on_faces.then_some(forces))
}

/// Where the integrated tractions of a load on faces go.
pub(crate) enum Out<'a> {
    /// The consistent nodal forces of the mesh's nodes.
    Nodes(&'a mut [Vec3]),
    /// Forces at the integration points (place, force) of the faces cut
    /// into triangles whose sides are at most `size`.
    Points {
        size: f64,
        forces: &'a mut Vec<(Vec3, Vec3)>,
    },
    /// Every integration point with its boundary triangle and traction.
    Each(&'a mut dyn FnMut(&BoundaryFace, &SurfacePoint, Vec3)),
}

/// Integrates `load` into `out` when it is a load on faces; false (and
/// nothing added) for the others.
pub(crate) fn face_load(mesh: &Mesh, load: &Load, out: &mut Out<'_>) -> Result<bool, FeaError> {
    let name = &load.name;
    let nothing = || FeaError::Setup(format!("load {name} selects nothing in the mesh"));
    match &load.kind {
        LoadKind::Force {
            target: Target::Faces(tags),
            force,
        } => {
            let area = integrate(mesh, tags, None, |_| [0.0; 3]);
            if area <= 0.0 {
                return Err(nothing());
            }
            let traction = v3::scale(*force, 1.0 / area);
            integrate(mesh, tags, Some(out), |_| traction);
        }
        LoadKind::Pressure { faces, pressure } => {
            let area = integrate(mesh, faces, Some(out), |point| {
                v3::scale(point.normal, -pressure)
            });
            if area <= 0.0 {
                return Err(nothing());
            }
        }
        LoadKind::Moment {
            faces,
            axis,
            moment,
        } => {
            let direction = v3::unit(axis.direction).ok_or_else(|| {
                FeaError::Setup(format!("the axis of load {name} has no direction"))
            })?;
            remote(
                mesh,
                name,
                faces,
                axis.origin,
                [0.0; 3],
                v3::scale(direction, *moment),
                out,
            )?;
        }
        LoadKind::Remote {
            faces,
            point,
            force,
            moment,
        } => remote(mesh, name, faces, *point, *force, *moment, out)?,
        LoadKind::Bearing { faces, axis, force } => {
            let direction = v3::unit(axis.direction).ok_or_else(|| {
                FeaError::Setup(format!("the axis of load {name} has no direction"))
            })?;
            let size = v3::norm(*force);
            if v3::dot(*force, direction).abs() > 1e-6 * size {
                return Err(FeaError::Setup(format!(
                    "bearing load {name}: the force must be perpendicular to the axis"
                )));
            }
            let Some(along) = v3::unit(*force) else {
                return Ok(true);
            };
            // Inward radial direction: the pressure pushes into the body,
            // against the face's outward normal.
            let inward = |point: &SurfacePoint| {
                let normal = point.normal;
                v3::unit(v3::add_scaled(
                    normal,
                    direction,
                    -v3::dot(normal, direction),
                ))
                .map(|n| v3::scale(n, -1.0))
            };
            let mut normals = Vec::new();
            let area = integrate(mesh, faces, None, |point| {
                normals.extend(inward(point).map(|n| (n, point.area)));
                [0.0; 3]
            });
            if area <= 0.0 {
                return Err(nothing());
            }
            if normals.iter().all(|(n, _)| v3::dot(*n, along) <= 0.0) {
                return Err(FeaError::Setup(format!(
                    "bearing load {name}: no part of the faces faces the force"
                )));
            }
            let pushed = bearing_push(&normals, *force, direction).ok_or_else(|| {
                FeaError::Setup(format!(
                    "bearing load {name}: its faces do not reach far enough around the shaft to carry the force; pick the whole hole, or push straight into the faces"
                ))
            })?;
            integrate(mesh, faces, Some(out), |point| match inward(point) {
                Some(n) => v3::scale(n, v3::dot(n, pushed).max(0.0)),
                None => [0.0; 3],
            });
        }
        LoadKind::OnPart { faces, area, load } => {
            face_part::load(mesh, name, faces, area.as_ref(), load, out)?;
        }
        // Gravity and rotation pull it (`forces_of`).
        LoadKind::PointMass { faces, .. } => {
            if integrate(mesh, faces, None, |_| [0.0; 3]) <= 0.0 {
                return Err(nothing());
            }
        }
        LoadKind::Force { .. }
        | LoadKind::Gravity { .. }
        | LoadKind::Rotation { .. }
        | LoadKind::Along { .. } => return Ok(false),
    }
    Ok(true)
}

/// The way a shaft moves into the faces of a bearing load, `a`, so that the
/// pressure `max(0, n · a)` on their inward normals `n` (with the area each
/// stands for) adds up to `force` across `axis`: the pressure of a stiff
/// shaft that slides freely, pushed against an even bedding. On a whole bore
/// it is along the force; on a part of one the shaft gives way to the side
/// until nothing pushes across the force. None when the faces cannot carry
/// it.
///
/// The force is the gradient of `½ Σ max(0, n · a)² A`, which is convex:
/// Newton's method with a step that does not climb.
fn bearing_push(normals: &[(Vec3, f64)], force: Vec3, axis: Vec3) -> Option<Vec3> {
    let size = v3::norm(force);
    let along = v3::unit(force)?;
    let across = v3::cross(axis, along);
    let energy = |a: Vec3| -> f64 {
        let stored: f64 = normals
            .iter()
            .map(|(n, area)| 0.5 * v3::dot(*n, a).max(0.0).powi(2) * area)
            .sum();
        stored - v3::dot(force, a)
    };
    let facing: f64 = normals
        .iter()
        .map(|(n, area)| v3::dot(*n, along).max(0.0).powi(2) * area)
        .sum();
    if facing <= 0.0 {
        return None;
    }
    let mut a = v3::scale(along, size / facing);
    for _ in 0..60 {
        let mut missing = force;
        let (mut kuu, mut kuv, mut kvv) = (0.0, 0.0, 0.0);
        for (n, area) in normals {
            let pressure = v3::dot(*n, a);
            if pressure <= 0.0 {
                continue;
            }
            missing = v3::add_scaled(missing, *n, -pressure * area);
            let (u, v) = (v3::dot(*n, along), v3::dot(*n, across));
            kuu += u * u * area;
            kuv += u * v * area;
            kvv += v * v * area;
        }
        if v3::norm(missing) <= 1e-10 * size {
            return Some(a);
        }
        let det = kuu * kvv - kuv * kuv;
        if det <= 1e-12 * (kuu + kvv).powi(2) {
            return None;
        }
        let (mu, mv) = (v3::dot(missing, along), v3::dot(missing, across));
        let step = v3::combine(
            along,
            (kvv * mu - kuv * mv) / det,
            across,
            (kuu * mv - kuv * mu) / det,
        );
        let before = energy(a);
        let mut share = 1.0;
        while energy(v3::add_scaled(a, step, share)) > before + 1e-12 * before.abs() {
            share *= 0.5;
            if share < 1e-9 {
                return None;
            }
        }
        a = v3::add_scaled(a, step, share);
    }
    None
}

/// Integrates `traction(point)` over the faces tagged `tags` into `out`
/// (when given: times the shape functions into the nodes, or at the
/// points of the faces cut finer); returns the area.
fn integrate(
    mesh: &Mesh,
    tags: &[u32],
    mut out: Option<&mut Out<'_>>,
    mut traction: impl FnMut(&SurfacePoint) -> Vec3,
) -> f64 {
    let mut area = 0.0;
    for face in mesh.faces_tagged(tags) {
        let nodes = mesh.face_nodes(face);
        let x = nodes.map(|node| mesh.nodes[node]);
        let cut = match out.as_deref() {
            Some(Out::Points { size, .. }) => pieces(&x, *size),
            _ => Vec::new(),
        };
        let triangles: &[[Vec3; 6]] = if cut.is_empty() {
            std::slice::from_ref(&x)
        } else {
            &cut
        };
        for triangle in triangles {
            for point in element::surface_points(triangle) {
                area += point.area;
                let t = traction(&point);
                match out.as_deref_mut() {
                    Some(Out::Nodes(forces)) => {
                        for (node, n) in nodes.iter().zip(point.shape) {
                            forces[*node] = v3::add_scaled(forces[*node], t, n * point.area);
                        }
                    }
                    Some(Out::Points { forces, .. }) => {
                        forces.push((point.point, v3::scale(t, point.area)));
                    }
                    Some(Out::Each(each)) => each(face, &point, t),
                    None => {}
                }
            }
        }
    }
    area
}

/// The boundary triangle with nodes `x` cut into `m²` triangles of the
/// same (curved) surface whose straight sides are at most `size`, `m` at
/// most 64; each as the nodes of a tri6 (its corners and mid-side points
/// placed by the triangle's own shape functions, so the pieces cover it
/// exactly), oriented as it is.
fn pieces(x: &[Vec3; 6], size: f64) -> Vec<[Vec3; 6]> {
    let longest = [(0, 1), (1, 2), (2, 0)]
        .iter()
        .map(|&(a, b)| v3::distance(x[a], x[b]))
        .fold(0.0, f64::max);
    let m = if size > 0.0 && longest.is_finite() {
        (longest / size).ceil().clamp(1.0, 64.0) as usize
    } else {
        1
    };
    if m == 1 {
        return vec![*x];
    }
    let at = |[s, t]: [f64; 2]| -> Vec3 {
        let (n, _) = element::tri6_shape(s, t);
        (0..6).fold([0.0; 3], |p, k| v3::add_scaled(p, x[k], n[k]))
    };
    let mid = |p: [f64; 2], q: [f64; 2]| [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
    let piece = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| -> [Vec3; 6] {
        [a, b, c, mid(a, b), mid(b, c), mid(c, a)].map(at)
    };
    let step = 1.0 / m as f64;
    let mut cut = Vec::with_capacity(m * m);
    for i in 0..m {
        for j in 0..m - i {
            let p = |di: usize, dj: usize| [(i + di) as f64 * step, (j + dj) as f64 * step];
            cut.push(piece(p(0, 0), p(1, 0), p(0, 1)));
            if i + j + 1 < m {
                cut.push(piece(p(1, 0), p(1, 1), p(0, 1)));
            }
        }
    }
    cut
}

/// A distributing coupling: the traction `force / A + θ × (x − c)` with
/// the faces' area `A`, centroid `c` and `θ = I⁻¹ M_c`, where `I` is the
/// faces' polar area tensor about `c` and `M_c` the moment about `c`.
pub(crate) fn remote(
    mesh: &Mesh,
    name: &str,
    tags: &[u32],
    point: Vec3,
    force: Vec3,
    moment: Vec3,
    out: &mut Out<'_>,
) -> Result<(), FeaError> {
    let (area, centroid, inertia) = coupling(mesh, tags);
    if area <= 0.0 {
        return Err(FeaError::Setup(format!(
            "load {name} selects nothing in the mesh"
        )));
    }
    let moment_about_centroid = v3::add(moment, v3::cross(v3::sub(point, centroid), force));
    let theta = if v3::norm(moment_about_centroid) == 0.0 {
        [0.0; 3]
    } else {
        let trace = inertia[0][0] + inertia[1][1] + inertia[2][2];
        let (inverse, det) = element::inverse3(inertia).ok_or_else(|| {
            FeaError::Setup(format!("load {name}: its faces cannot carry a moment"))
        })?;
        if det <= 1e-12 * (trace / 3.0).powi(3) {
            return Err(FeaError::Setup(format!(
                "load {name}: its faces cannot carry a moment"
            )));
        }
        inverse.map(|row| v3::dot(row, moment_about_centroid))
    };
    let uniform = v3::scale(force, 1.0 / area);
    integrate(mesh, tags, Some(out), |p| {
        v3::add(uniform, v3::cross(theta, v3::sub(p.point, centroid)))
    });
    Ok(())
}

/// The faces a coupling spreads its load over: their area, their centroid
/// and their polar area tensor about it (no area: zeros).
pub(crate) fn coupling(mesh: &Mesh, tags: &[u32]) -> (f64, Vec3, [Vec3; 3]) {
    let mut first = [0.0; 3];
    let area = integrate(mesh, tags, None, |p| {
        first = v3::add_scaled(first, p.point, p.area);
        [0.0; 3]
    });
    let mut inertia = [[0.0; 3]; 3];
    if area <= 0.0 {
        return (0.0, [0.0; 3], inertia);
    }
    let centroid = v3::scale(first, 1.0 / area);
    integrate(mesh, tags, None, |p| {
        let r = v3::sub(p.point, centroid);
        let rr = v3::dot(r, r);
        for i in 0..3 {
            for j in 0..3 {
                let delta = if i == j { rr } else { 0.0 };
                inertia[i][j] += (delta - r[i] * r[j]) * p.area;
            }
        }
        [0.0; 3]
    });
    (area, centroid, inertia)
}
