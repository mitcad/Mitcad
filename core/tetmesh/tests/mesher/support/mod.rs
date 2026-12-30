// SPDX-License-Identifier: MIT
//! Surfaces of the tests' bodies, built here as the kernel would give them:
//! the six sides of a mapped block, closed, facing out, a face index per
//! side and the sides' exact surfaces.

#![allow(dead_code)]

use std::collections::{BTreeSet, HashMap};
use std::f64::consts::FRAC_PI_2;

use mitcad_fea::{
    BodySetup, Material, Mesh, SolverChoice, SolverSettings, StaticProblem, mesh::TET10_FACES,
};
use mitcad_tetmesh::{FaceSurface, SurfaceMesh, Triangulation};
use mitcad_vec3::{self as v3, Vec3};

pub const E: f64 = 210_000.0;
pub const NU: f64 = 0.3;

/// The boundary of the block `map` sends the unit cube to, `n` cells
/// along u, v and w: faces 0 (u = 0), 1 (u = 1), 2 (v = 0), 3 (v = 1),
/// 4 (w = 0) and 5 (w = 1) with their surfaces.
pub fn block_surface(
    map: &dyn Fn([f64; 3]) -> Vec3,
    n: [usize; 3],
    surfaces: Vec<FaceSurface>,
    volume: Option<f64>,
) -> SurfaceMesh {
    let mut index: HashMap<[usize; 3], u32> = HashMap::new();
    let mut t = Triangulation::default();
    let param = |g: [usize; 3]| [0, 1, 2].map(|k| g[k] as f64 / n[k] as f64);
    for side in 0..6 {
        let axis = side / 2;
        let at = if side % 2 == 0 { 0 } else { n[axis] };
        let (a, b) = match axis {
            0 => (1, 2),
            1 => (0, 2),
            _ => (0, 1),
        };
        for i in 0..n[a] {
            for j in 0..n[b] {
                let corner = |di: usize, dj: usize| {
                    let mut g = [0; 3];
                    g[axis] = at;
                    g[a] = i + di;
                    g[b] = j + dj;
                    g
                };
                let quad = [corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1)];
                let ids = quad.map(|g| {
                    *index.entry(g).or_insert_with(|| {
                        t.points.push(map(param(g)));
                        (t.points.len() - 1) as u32
                    })
                });
                // Outward: from a point half a cell inside to the quad.
                let mut centre = [0.0; 3];
                centre[axis] = at as f64 / n[axis] as f64;
                centre[a] = (i as f64 + 0.5) / n[a] as f64;
                centre[b] = (j as f64 + 0.5) / n[b] as f64;
                let mut inner = centre;
                inner[axis] += if side % 2 == 0 { 0.5 } else { -0.5 } / n[axis] as f64;
                let out = v3::sub(map(centre), map(inner));
                for tri in [[ids[0], ids[1], ids[2]], [ids[0], ids[2], ids[3]]] {
                    let [p, q, r] = tri.map(|v| t.points[v as usize]);
                    let normal = v3::cross(v3::sub(q, p), v3::sub(r, p));
                    let tri = if v3::dot(normal, out) < 0.0 {
                        [tri[0], tri[2], tri[1]]
                    } else {
                        tri
                    };
                    t.triangles.push(tri);
                    t.faces.push(side as u32);
                }
            }
        }
    }
    SurfaceMesh {
        triangulation: t,
        surfaces,
        reference: None,
        volume,
    }
}

fn plane(point: Vec3, normal: Vec3) -> FaceSurface {
    FaceSurface::Plane { point, normal }
}

/// A box from the origin, two triangles a side.
pub fn box_surface(size: [f64; 3]) -> SurfaceMesh {
    let [l, w, h] = size;
    block_surface(
        &|p| [p[0] * l, p[1] * w, p[2] * h],
        [1, 1, 1],
        vec![
            plane([0.0; 3], [-1.0, 0.0, 0.0]),
            plane([l, 0.0, 0.0], [1.0, 0.0, 0.0]),
            plane([0.0; 3], [0.0, -1.0, 0.0]),
            plane([0.0, w, 0.0], [0.0, 1.0, 0.0]),
            plane([0.0; 3], [0.0, 0.0, -1.0]),
            plane([0.0, 0.0, h], [0.0, 0.0, 1.0]),
        ],
        Some(l * w * h),
    )
}

/// A quarter of a tube about Z (x, y ≥ 0) from z = 0 to `length`: faces 0
/// the bore, 1 the outside, 2 the cut at y = 0, 3 the cut at x = 0, 4 the
/// end at z = 0, 5 the end at z = length. `n`: pieces radially, round
/// and along.
pub fn quarter_tube(inner: f64, outer: f64, length: f64, n: [usize; 3]) -> SurfaceMesh {
    let map = move |p: [f64; 3]| {
        let r = inner + p[0] * (outer - inner);
        let (s, c) = (p[1] * FRAC_PI_2).sin_cos();
        [r * c, r * s, p[2] * length]
    };
    let axis = [0.0, 0.0, 1.0];
    block_surface(
        &map,
        n,
        vec![
            FaceSurface::Cylinder {
                origin: [0.0; 3],
                axis,
                radius: inner,
            },
            FaceSurface::Cylinder {
                origin: [0.0; 3],
                axis,
                radius: outer,
            },
            plane([0.0; 3], [0.0, -1.0, 0.0]),
            plane([0.0; 3], [-1.0, 0.0, 0.0]),
            plane([0.0; 3], [0.0, 0.0, -1.0]),
            plane([0.0, 0.0, length], [0.0, 0.0, 1.0]),
        ],
        Some(FRAC_PI_2 / 2.0 * (outer * outer - inner * inner) * length),
    )
}

/// A rectangular tube along Z from z = 0, `length` long at y = 0 and longer by
/// `slope` for each mm of y, 26 x 51 mm outside with walls of 1.5 mm, its
/// roundings 4.5 mm outside and 1.5 mm inside in `round` pieces each: faces
/// 0 to 7 the roundings and sides outside, in turn, 8 to 15 those inside,
/// 16 and 17 the ends.
pub fn rounded_tube(length: f64, slope: f64, round: usize) -> SurfaceMesh {
    let quarters = [[1.0, 1.0], [-1.0, 1.0], [-1.0, -1.0], [1.0, -1.0]];
    let mut t = Triangulation::default();
    let mut surfaces = Vec::new();
    // Each loop: its roundings' centres and radius, and the way out of the
    // material at its sides.
    let loops = [([8.5, 21.0], 4.5, 1.0), ([10.0, 22.5], 1.5, -1.0)];
    for (centre, radius, out) in loops {
        for (q, sign) in quarters.iter().enumerate() {
            let at = [centre[0] * sign[0], centre[1] * sign[1], 0.0];
            surfaces.push(FaceSurface::Cylinder {
                origin: at,
                axis: [0.0, 0.0, 1.0],
                radius,
            });
            let side = [[0.0, 1.0], [-1.0, 0.0], [0.0, -1.0], [1.0, 0.0]][q];
            let point = [at[0] + radius * side[0], at[1] + radius * side[1], 0.0];
            surfaces.push(plane(point, [out * side[0], out * side[1], 0.0]));
        }
    }
    surfaces.push(plane([0.0; 3], [0.0, 0.0, -1.0]));
    let up = v3::unit([0.0, -slope, 1.0]).expect("a direction");
    surfaces.push(plane([0.0, 0.0, length], up));
    // The points: both loops at z = 0, then both at the other end.
    let n = 4 * (round + 1);
    for top in [false, true] {
        for (centre, radius, _) in loops {
            for (q, sign) in quarters.iter().enumerate() {
                for i in 0..=round {
                    let angle = FRAC_PI_2 * (q as f64 + i as f64 / round as f64);
                    let x = centre[0] * sign[0] + radius * angle.cos();
                    let y = centre[1] * sign[1] + radius * angle.sin();
                    let z = if top { length + slope * y } else { 0.0 };
                    t.points.push([x, y, z]);
                }
            }
        }
    }
    let mut add = |face: usize, quad: [usize; 4]| {
        let [a, b, c, d] = quad.map(|v| v as u32);
        t.triangles.extend([[a, b, c], [a, c, d]]);
        t.faces.extend([face as u32; 2]);
    };
    for i in 0..n {
        let j = (i + 1) % n;
        let face = 2 * (i / (round + 1)) + usize::from(i % (round + 1) == round);
        let (inside, top) = (n, 2 * n);
        add(face, [i, j, top + j, top + i]);
        add(
            8 + face,
            [inside + j, inside + i, top + inside + i, top + inside + j],
        );
        add(16, [i, inside + i, inside + j, j]);
        add(17, [top + i, top + j, top + inside + j, top + inside + i]);
    }
    SurfaceMesh {
        triangulation: t,
        surfaces,
        reference: None,
        volume: None,
    }
}

/// A solid cylinder about Z of `radius` from z = 0 to `length`, as the
/// kernel gives one: its side in two halves (faces 0, y ≥ 0, and 1,
/// y ≤ 0, so that the side's seams and the ends' circles are edges between
/// faces with vertices where three faces meet), face 2 the end at z = 0,
/// face 3 the end at z = length. `round` pieces around (even), `along`
/// along; the ends fanned from their centres.
pub fn solid_cylinder(radius: f64, length: f64, round: usize, along: usize) -> SurfaceMesh {
    let mut t = Triangulation::default();
    let ring = |i: usize, j: usize| {
        let angle = 2.0 * std::f64::consts::PI * (i % round) as f64 / round as f64;
        [
            radius * angle.cos(),
            radius * angle.sin(),
            length * j as f64 / along as f64,
        ]
    };
    for j in 0..=along {
        for i in 0..round {
            t.points.push(ring(i, j));
        }
    }
    let index = |i: usize, j: usize| (j * round + i % round) as u32;
    let bottom = t.points.len() as u32;
    t.points.push([0.0, 0.0, 0.0]);
    let top = t.points.len() as u32;
    t.points.push([0.0, 0.0, length]);
    for j in 0..along {
        for i in 0..round {
            // Outward: along the angle, then up.
            let face = u32::from(i >= round / 2);
            let (a, b, c, d) = (
                index(i, j),
                index(i + 1, j),
                index(i + 1, j + 1),
                index(i, j + 1),
            );
            for triangle in [[a, b, c], [a, c, d]] {
                t.triangles.push(triangle);
                t.faces.push(face);
            }
        }
    }
    for i in 0..round {
        t.triangles.push([bottom, index(i + 1, 0), index(i, 0)]);
        t.faces.push(2);
        t.triangles
            .push([top, index(i, along), index(i + 1, along)]);
        t.faces.push(3);
    }
    let side = FaceSurface::Cylinder {
        origin: [0.0; 3],
        axis: [0.0, 0.0, 1.0],
        radius,
    };
    SurfaceMesh {
        triangulation: t,
        surfaces: vec![
            side.clone(),
            side,
            plane([0.0; 3], [0.0, 0.0, -1.0]),
            plane([0.0, 0.0, length], [0.0, 0.0, 1.0]),
        ],
        reference: None,
        volume: Some(std::f64::consts::PI * radius * radius * length),
    }
}

/// A steel-like material.
pub fn steel() -> Material {
    Material {
        name: "Steel".to_owned(),
        youngs_modulus: Some(E),
        poisson_ratio: Some(NU),
        density: Some(7.85e-9),
        yield_strength: Some(250.0),
    }
}

/// One body of `mesh` in steel, without supports or loads.
pub fn problem(mesh: Mesh) -> StaticProblem {
    StaticProblem {
        mesh,
        bodies: vec![BodySetup {
            name: "Body".to_owned(),
            material: 0,
        }],
        materials: vec![steel()],
        supports: Vec::new(),
        loads: Vec::new(),
        load_cases: Vec::new(),
        contacts: Vec::new(),
    }
}

pub fn direct() -> SolverSettings {
    SolverSettings {
        choice: SolverChoice::Direct,
        ..SolverSettings::default()
    }
}

/// The nodes of the boundary triangles tagged `tag`.
pub fn face_nodes(mesh: &Mesh, tag: u32) -> Vec<usize> {
    let mut nodes = BTreeSet::new();
    for face in mesh.faces.iter().filter(|f| f.face == tag) {
        let element = &mesh.elements[face.element];
        for local in TET10_FACES[face.local] {
            nodes.insert(element.nodes[local]);
        }
    }
    nodes.into_iter().collect()
}

pub fn close(a: f64, b: f64, relative: f64) -> bool {
    (a - b).abs() <= relative * b.abs().max(1e-300)
}

/// A sheet `thick` bent by 90° round an inner radius `inner`, `width` wide
/// along Z, with a flange `flange` long on either side of the bend, as the
/// kernel gives a sheet metal body: the first flange along -Y from the
/// bend's start, the second along -X from its end, the bend's axis Z.
/// Faces 0 to 2 the inner side (flange, bend, flange), 3 to 5 the outer
/// one, 6 and 7 the cuts at z = 0 and z = `width` (one plane each across
/// both flanges and the bend, two arcs among its edges), 8 and 9 the
/// flanges' ends. `arc` facets round the bend, one along everything else.
pub fn bent_sheet(thick: f64, inner: f64, flange: f64, width: f64, arc: usize) -> SurfaceMesh {
    let outer = inner + thick;
    // The profile's stations: a point on either side.
    let mut stations: Vec<[[f64; 2]; 2]> = vec![[[inner, -flange], [outer, -flange]]];
    for i in 0..=arc {
        let (s, c) = (FRAC_PI_2 * i as f64 / arc as f64).sin_cos();
        stations.push([[inner * c, inner * s], [outer * c, outer * s]]);
    }
    stations.push([[-flange, inner], [-flange, outer]]);
    let last = stations.len() - 1;
    let mut t = Triangulation::default();
    for z in [0.0, width] {
        for [a, b] in &stations {
            t.points.push([a[0], a[1], z]);
            t.points.push([b[0], b[1], z]);
        }
    }
    let n = 2 * stations.len();
    let at = |station: usize, side: usize, end: usize| (end * n + 2 * station + side) as u32;
    let mut quad = |[a, b, c, d]: [u32; 4], face: u32| {
        t.triangles.extend([[a, b, c], [a, c, d]]);
        t.faces.extend([face, face]);
    };
    for i in 0..last {
        let span = if i == 0 {
            0
        } else if i == last - 1 {
            2
        } else {
            1
        };
        quad(
            [at(i, 0, 0), at(i, 0, 1), at(i + 1, 0, 1), at(i + 1, 0, 0)],
            span,
        );
        quad(
            [at(i, 1, 0), at(i + 1, 1, 0), at(i + 1, 1, 1), at(i, 1, 1)],
            3 + span,
        );
        quad(
            [at(i, 0, 0), at(i + 1, 0, 0), at(i + 1, 1, 0), at(i, 1, 0)],
            6,
        );
        quad(
            [at(i, 0, 1), at(i, 1, 1), at(i + 1, 1, 1), at(i + 1, 0, 1)],
            7,
        );
    }
    quad([at(0, 0, 0), at(0, 1, 0), at(0, 1, 1), at(0, 0, 1)], 8);
    quad(
        [
            at(last, 0, 0),
            at(last, 0, 1),
            at(last, 1, 1),
            at(last, 1, 0),
        ],
        9,
    );
    let bend = |radius| FaceSurface::Cylinder {
        origin: [0.0; 3],
        axis: [0.0, 0.0, 1.0],
        radius,
    };
    SurfaceMesh {
        triangulation: t,
        surfaces: vec![
            plane([inner, 0.0, 0.0], [-1.0, 0.0, 0.0]),
            bend(inner),
            plane([0.0, inner, 0.0], [0.0, -1.0, 0.0]),
            plane([outer, 0.0, 0.0], [1.0, 0.0, 0.0]),
            bend(outer),
            plane([0.0, outer, 0.0], [0.0, 1.0, 0.0]),
            plane([0.0; 3], [0.0, 0.0, -1.0]),
            plane([0.0, 0.0, width], [0.0, 0.0, 1.0]),
            plane([0.0, -flange, 0.0], [0.0, -1.0, 0.0]),
            plane([-flange, 0.0, 0.0], [-1.0, 0.0, 0.0]),
        ],
        reference: None,
        volume: Some(
            width * (2.0 * flange * thick + FRAC_PI_2 / 2.0 * (outer * outer - inner * inner)),
        ),
    }
}

/// The boundary of the cells of a grid that `solid` keeps: the grid's lines
/// along X, Y and Z, two triangles a cell side. One plane face for each side
/// of a grid plane, so the sides kept on one must be one piece.
pub fn cells_surface(lines: [&[f64]; 3], solid: &dyn Fn([usize; 3]) -> bool) -> SurfaceMesh {
    let count = lines.map(|l| l.len() - 1);
    let mut t = Triangulation::default();
    let mut surfaces = Vec::new();
    let mut index: HashMap<[usize; 3], u32> = HashMap::new();
    let mut faces: HashMap<(usize, bool, usize), u32> = HashMap::new();
    let mut volume = 0.0;
    for i in 0..count[0] {
        for j in 0..count[1] {
            for k in 0..count[2] {
                let cell = [i, j, k];
                if !solid(cell) {
                    continue;
                }
                volume += (0..3)
                    .map(|n| lines[n][cell[n] + 1] - lines[n][cell[n]])
                    .product::<f64>();
                for axis in 0..3 {
                    for up in [false, true] {
                        let mut beside = cell;
                        let outside = if up {
                            beside[axis] += 1;
                            beside[axis] == count[axis]
                        } else if beside[axis] == 0 {
                            true
                        } else {
                            beside[axis] -= 1;
                            false
                        };
                        if !outside && solid(beside) {
                            continue;
                        }
                        // Counterclockwise seen from the side's outside.
                        let (a, b) = if up {
                            ((axis + 1) % 3, (axis + 2) % 3)
                        } else {
                            ((axis + 2) % 3, (axis + 1) % 3)
                        };
                        let at = cell[axis] + usize::from(up);
                        let ids = [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(da, db)| {
                            let mut g = cell;
                            g[axis] = at;
                            g[a] += da;
                            g[b] += db;
                            *index.entry(g).or_insert_with(|| {
                                t.points.push([0, 1, 2].map(|n| lines[n][g[n]]));
                                (t.points.len() - 1) as u32
                            })
                        });
                        let face = *faces.entry((axis, up, at)).or_insert_with(|| {
                            let (mut point, mut normal) = ([0.0; 3], [0.0; 3]);
                            point[axis] = lines[axis][at];
                            normal[axis] = if up { 1.0 } else { -1.0 };
                            surfaces.push(plane(point, normal));
                            (surfaces.len() - 1) as u32
                        });
                        t.triangles
                            .extend([[ids[0], ids[1], ids[2]], [ids[0], ids[2], ids[3]]]);
                        t.faces.extend([face, face]);
                    }
                }
            }
        }
    }
    SurfaceMesh {
        triangulation: t,
        surfaces,
        reference: None,
        volume: Some(volume),
    }
}

/// A frame `length` by `width` mm with walls 2 mm thick and 15 mm high, and a
/// rim below them 2 mm wide and 5 mm deep that stands 1 mm out: a ledge 1 mm
/// wide goes round it outside and another inside. 20 plane faces.
pub fn stepped_frame(length: f64, width: f64) -> SurfaceMesh {
    let across = |l: f64| [-1.0, 0.0, 1.0, 2.0, l - 2.0, l - 1.0, l, l + 1.0];
    let (x, y) = (across(length), across(width));
    // The rim is the first two of the grid's strips from outside, the wall
    // the second and the third.
    let inwards = |i: usize| i.min(6 - i);
    cells_surface([&x, &y, &[-5.0, 0.0, 15.0]], &|[i, j, k]| {
        let ring = inwards(i).min(inwards(j));
        if k == 0 {
            ring < 2
        } else {
            ring == 1 || ring == 2
        }
    })
}
