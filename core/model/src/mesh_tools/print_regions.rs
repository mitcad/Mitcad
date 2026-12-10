// SPDX-License-Identifier: MIT
//! Print Regions (mitcad#3837): areas of a body's triangles picked for
//! multicolour 3D printing, or for splitting it into pieces printed on
//! their own.
//!
//! Each region is a list of picks applied in order, each adding its
//! triangles to the region or taking them out of it:
//!
//! - a height band: the triangles whose middles lie between two heights
//!   along Z, the mesh's triangles first cut at both heights so that the
//!   band's borders are flat and its triangles lie wholly inside it;
//! - an angle growth: the triangles reached from the one nearest a point
//!   across edges whose triangles' normals differ by at most an angle (a
//!   flat or smoothly curved area up to its sharp edges);
//! - a lasso or a brush stroke, as Remove Region picks
//!   ([`super::region::picked`]).
//!
//! A later region paints over an earlier one where they overlap; the
//! triangles no region takes are the rest. Two regions merge by joining
//! their picks into one list.
//!
//! The split ([`split`]): the mesh must be closed. Each region, and the
//! rest, is cut along its borders into its connected pieces; each piece's
//! borders must each lie in one plane (within [`FLAT`]), and each is closed
//! by a flat cap, the borders in one plane capped together as a section is
//! (an outline with holes). The neighbouring piece gets the same cap the
//! other way round, so that the pieces fit together. A piece must come out
//! closed, enclose a volume and not cross itself, else the split is
//! refused in words saying what is wrong.

use std::collections::HashMap;

use mitcad_vec3::{add, cross, dot, norm, scale, sub};

use super::check::{crossings, openings};
use super::plane_cut::cap_loops;
use super::region::{Brush, Lasso, Pick, picked, triangle_at};
use super::repair::boundary_loops;
use super::{
    Point, TriangleMesh, centroid, corners, edge_key, edge_triangles, perpendicular, size, submesh,
    unit_normal, volume,
};

/// How far a border may lie from its plane and still be closed by a flat
/// cap (mm): the import's geometric tolerance.
pub const FLAT: f64 = 0.01;

/// How far an angle growth's point may lie from the mesh, as a share of
/// the mesh's size (plus 0.05 mm): a click on the body as the view draws
/// it, which may be meshed more coarsely than the regions are.
const SEED_REACH: f64 = 0.01;

/// What a pick takes.
#[derive(Debug, Clone, PartialEq)]
pub enum PickBy {
    /// The triangles whose middles lie between the heights (mm along Z,
    /// either way round).
    Height {
        from: f64,
        to: f64,
    },
    /// The triangles reached from the one nearest `seed` across edges whose
    /// triangles' normals differ by at most `angle` (radians).
    Angle {
        seed: Point,
        angle: f64,
    },
    Lasso(Lasso),
    Brush(Brush),
}

/// One pick of a region: its triangles added to the region, or taken out
/// of it (`remove`).
#[derive(Debug, Clone, PartialEq)]
pub struct RegionPick {
    pub by: PickBy,
    pub remove: bool,
}

/// The mesh the regions were painted on (the body's, cut at the heights of
/// the bands) and each triangle's region (None: the rest).
#[derive(Debug, Clone, PartialEq)]
pub struct Painted {
    pub mesh: TriangleMesh,
    pub owner: Vec<Option<usize>>,
}

impl Painted {
    /// How many triangles the region has (None: the rest).
    pub fn count(&self, region: Option<usize>) -> usize {
        self.owner.iter().filter(|o| **o == region).count()
    }

    /// The region's triangles as a mesh of their own.
    pub fn part(&self, region: Option<usize>) -> TriangleMesh {
        submesh(&self.mesh, |t| self.owner[t] == region)
    }
}

/// The regions' triangles (see the module docs); `mesh` with its shared
/// corners joined ([`super::joined`]).
pub fn paint(mesh: &TriangleMesh, regions: &[Vec<RegionPick>]) -> Result<Painted, String> {
    let mut heights: Vec<f64> = regions
        .iter()
        .flatten()
        .filter_map(|p| match p.by {
            PickBy::Height { from, to } => Some([from, to]),
            _ => None,
        })
        .flatten()
        .collect();
    heights.sort_by(f64::total_cmp);
    heights.dedup();
    let mut mesh = mesh.clone();
    for height in heights {
        mesh = cut_at_height(&mesh, height);
    }
    let n = mesh.triangles.len();
    let normals: Vec<Point> = (0..n).map(|t| unit_normal(&corners(&mesh, t))).collect();
    let neighbours = neighbours(&mesh);
    let extent = size(&mesh.vertices);
    let mut owner = vec![None; n];
    for (k, picks) in regions.iter().enumerate() {
        let mut taken = vec![false; n];
        for pick in picks {
            let chosen = select(&mesh, &normals, &neighbours, extent, &pick.by)?;
            for (slot, chosen) in taken.iter_mut().zip(chosen) {
                if chosen {
                    *slot = !pick.remove;
                }
            }
        }
        for (slot, taken) in owner.iter_mut().zip(taken) {
            if taken {
                *slot = Some(k);
            }
        }
    }
    Ok(Painted { mesh, owner })
}

/// The mesh with the triangles that cross the height `z` (mm along Z) cut
/// there: each into a triangle on one side and two on the other, the
/// point where an edge crosses shared by both triangles of the edge. The
/// other triangles stay as they are, a triangle lying at the height too.
pub(crate) fn cut_at_height(mesh: &TriangleMesh, z: f64) -> TriangleMesh {
    let eps = (1e-9 * size(&mesh.vertices)).max(1e-12);
    let side: Vec<f64> = mesh
        .vertices
        .iter()
        .map(|p| {
            let d = p[2] - z;
            if d.abs() <= eps { 0.0 } else { d }
        })
        .collect();
    let mut vertices = mesh.vertices.clone();
    let mut crossing: HashMap<(u32, u32), u32> = HashMap::new();
    let mut triangles = Vec::with_capacity(mesh.triangles.len());
    for tri in &mesh.triangles {
        let sides = tri.map(|v| side[v as usize]);
        if !(sides.iter().any(|d| *d > 0.0) && sides.iter().any(|d| *d < 0.0)) {
            triangles.push(*tri);
            continue;
        }
        let mut up: Vec<u32> = Vec::with_capacity(4);
        let mut down: Vec<u32> = Vec::with_capacity(4);
        for k in 0..3 {
            let (a, b) = (tri[k], tri[(k + 1) % 3]);
            let (da, db) = (side[a as usize], side[b as usize]);
            if da >= 0.0 {
                up.push(a);
            }
            if da <= 0.0 {
                down.push(a);
            }
            if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
                let x = *crossing.entry(edge_key(a, b)).or_insert_with(|| {
                    let (pa, pb) = (mesh.vertices[a as usize], mesh.vertices[b as usize]);
                    let mut p = add(pa, scale(sub(pb, pa), da / (da - db)));
                    p[2] = z;
                    vertices.push(p);
                    (vertices.len() - 1) as u32
                });
                up.push(x);
                down.push(x);
            }
        }
        for polygon in [&up, &down] {
            for i in 1..polygon.len().saturating_sub(1) {
                triangles.push([polygon[0], polygon[i], polygon[i + 1]]);
            }
        }
    }
    TriangleMesh {
        vertices,
        triangles,
    }
}

/// Each triangle's neighbours across its edges of two triangles.
fn neighbours(mesh: &TriangleMesh) -> Vec<Vec<usize>> {
    let mut out = vec![Vec::new(); mesh.triangles.len()];
    for on in edge_triangles(&mesh.triangles).values() {
        if let [a, b] = on.as_slice() {
            out[*a].push(*b);
            out[*b].push(*a);
        }
    }
    out
}

/// Whether each triangle is taken by the pick.
fn select(
    mesh: &TriangleMesh,
    normals: &[Point],
    neighbours: &[Vec<usize>],
    extent: f64,
    by: &PickBy,
) -> Result<Vec<bool>, String> {
    let n = mesh.triangles.len();
    Ok(match by {
        PickBy::Height { from, to } => {
            let (low, high) = (from.min(*to), from.max(*to));
            (0..n)
                .map(|t| {
                    let z = centroid(&corners(mesh, t))[2];
                    z >= low && z <= high
                })
                .collect()
        }
        PickBy::Angle { seed, angle } => {
            let (start, distance) = triangle_at(mesh, *seed).ok_or("the mesh has no triangles")?;
            if distance > SEED_REACH * extent + 0.05 {
                return Err(
                    "A point a region grows from does not lie on the body; click on the body \
                     to start the region there"
                        .to_owned(),
                );
            }
            grow(normals, neighbours, start as usize, angle.cos())
        }
        PickBy::Lasso(lasso) => picked(
            mesh,
            &Pick {
                lassos: vec![lasso.clone()],
                ..Pick::default()
            },
        ),
        PickBy::Brush(brush) => picked(
            mesh,
            &Pick {
                brush: Some(brush.clone()),
                ..Pick::default()
            },
        ),
    })
}

/// The triangles reached from `start` across edges whose triangles'
/// normals have at least the cosine `cos` between them.
fn grow(normals: &[Point], neighbours: &[Vec<usize>], start: usize, cos: f64) -> Vec<bool> {
    let mut taken = vec![false; normals.len()];
    taken[start] = true;
    let mut stack = vec![start];
    while let Some(t) = stack.pop() {
        for &u in &neighbours[t] {
            if !taken[u] && dot(normals[t], normals[u]) >= cos - 1e-12 {
                taken[u] = true;
                stack.push(u);
            }
        }
    }
    taken
}

/// A piece of a split: its region (None: of the rest) and its closed mesh.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub region: Option<usize>,
    pub mesh: TriangleMesh,
}

/// The refusal of a mesh that is not closed.
const OPEN: &str = "The body's mesh is open (it has holes, or edges of more than two \
                    triangles), so pieces split from it cannot be closed for printing; Repair \
                    Mesh can close it first";

/// The refusal of a border that leaves its plane.
const NOT_FLAT: &str = "A region's border does not lie in one plane, so its piece cannot be \
                        closed with a flat cut; pick that region by height, or grow it up to \
                        edges that lie in one plane";

/// The refusal of a piece without an inside.
const NO_VOLUME: &str = "A region is a flat area with nothing inside it, so it makes no piece \
                         to print; color it instead, or take in the walls around it";

/// The refusal of a piece whose borders do not close it.
const NOT_CLOSED: &str = "A region's border touches itself, so its piece cannot be closed; pick \
                          the region so that each of its borders runs round it once";

/// The refusal of a piece that crosses itself once capped.
const CROSSES: &str = "Closing a region's border would make a piece that crosses itself, which \
                       cannot be printed; pick the region so that each of its borders closes \
                       with a flat cut through the body";

/// The regions' pieces, and the rest's (see the module docs): the pieces of
/// region 0 first, then region 1's and so on, the rest's last, each
/// region's in the order of their first triangles. `regions` is how many
/// regions were painted.
pub fn split(painted: &Painted, regions: usize) -> Result<Vec<Piece>, String> {
    let mesh = &painted.mesh;
    if !openings(mesh).closed() {
        return Err(OPEN.to_owned());
    }
    let n = mesh.triangles.len();
    let edges = edge_triangles(&mesh.triangles);
    let extent = size(&mesh.vertices);
    let mut pieces = Vec::new();
    for slot in (0..regions).map(Some).chain(std::iter::once(None)) {
        let mut seen = vec![false; n];
        for start in 0..n {
            if seen[start] || painted.owner[start] != slot {
                continue;
            }
            // The triangles of the slot joined to `start` across edges.
            seen[start] = true;
            let mut stack = vec![start];
            let mut keep = vec![false; n];
            while let Some(t) = stack.pop() {
                keep[t] = true;
                let tri = mesh.triangles[t];
                for k in 0..3 {
                    let Some(on) = edges.get(&edge_key(tri[k], tri[(k + 1) % 3])) else {
                        continue;
                    };
                    for &u in on {
                        if !seen[u] && painted.owner[u] == slot {
                            seen[u] = true;
                            stack.push(u);
                        }
                    }
                }
            }
            let part = submesh(mesh, |t| keep[t]);
            pieces.push(Piece {
                region: slot,
                mesh: closed_piece(part, extent)?,
            });
        }
    }
    Ok(pieces)
}

/// The piece with each of its borders closed by a flat cap (see the module
/// docs); `extent` the whole mesh's size.
fn closed_piece(mut part: TriangleMesh, extent: f64) -> Result<TriangleMesh, String> {
    // The borders by their planes: an origin, a unit normal, the loops.
    let mut planes: Vec<(Point, Point, Vec<Vec<u32>>)> = Vec::new();
    for lp in boundary_loops(&part.triangles) {
        let points: Vec<Point> = lp.iter().map(|v| part.vertices[*v as usize]).collect();
        let (origin, normal) = loop_plane(&points).ok_or_else(|| NOT_FLAT.to_owned())?;
        if points
            .iter()
            .any(|p| dot(sub(*p, origin), normal).abs() > FLAT)
        {
            return Err(NOT_FLAT.to_owned());
        }
        let same = planes.iter_mut().find(|(o, m, _)| {
            dot(*m, normal).abs() > 1.0 - 1e-6 && dot(sub(origin, *o), *m).abs() <= FLAT
        });
        match same {
            Some((_, _, loops)) => loops.push(lp),
            None => planes.push((origin, normal, vec![lp])),
        }
    }
    for (_, normal, loops) in &planes {
        let u = perpendicular(*normal);
        let v = cross(*normal, u);
        let cap = {
            let vertices = &part.vertices;
            cap_loops(loops, &|x: u32| {
                let p = vertices[x as usize];
                [dot(p, u), dot(p, v)]
            })
        };
        part.triangles.extend(cap);
    }
    if volume(&part).abs() <= 1e-9 * extent.powi(3) {
        return Err(NO_VOLUME.to_owned());
    }
    if !openings(&part).closed() {
        return Err(NOT_CLOSED.to_owned());
    }
    if crossings(&part).pairs > 0 {
        return Err(CROSSES.to_owned());
    }
    Ok(part)
}

/// A loop's plane: the middle of its points and its normal by Newell's
/// sum; none for a loop without area.
fn loop_plane(points: &[Point]) -> Option<(Point, Point)> {
    if points.len() < 3 {
        return None;
    }
    let count = points.len() as f64;
    let middle = points
        .iter()
        .fold([0.0; 3], |sum, p| add(sum, scale(*p, 1.0 / count)));
    let mut sum = [0.0; 3];
    for (i, p) in points.iter().enumerate() {
        let q = points[(i + 1) % points.len()];
        sum = add(sum, cross(sub(*p, middle), sub(q, middle)));
    }
    if norm(sum) <= 1e-12 * size(points).powi(2) {
        return None;
    }
    mitcad_vec3::unit(sum).map(|normal| (middle, normal))
}

#[cfg(test)]
#[path = "print_regions_tests.rs"]
mod tests;
