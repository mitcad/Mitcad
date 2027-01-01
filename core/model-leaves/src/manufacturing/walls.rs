// SPDX-License-Identifier: MIT
//! The Manufacturing Check's thin walls and narrow slots (mitcad#7292), each
//! as a place of its own: what Print Analysis' rays find thin
//! ([`print_analysis::thickness_map`]) as pieces of the surface, the two
//! sides of a wall together. A narrow slot is a thin wall of what is round
//! the body: the same rays on the mesh turned inside out. With the body's
//! exact faces ([`ExactFaces`], for slots those of its outside) every
//! thickness and width is measured on them (mitcad#8036).

use mitcad_vec3::Vec3;

use super::{Patch, Surface};
use crate::exchange::TriangleMesh;
use crate::print_analysis::{self, ExactFaces, THIN_TOLERANCE, WallError};

/// A wall under the minimum, or a slot.
#[derive(Debug, Clone, PartialEq)]
pub struct Thin {
    /// Its least thickness or width, mm, and between where.
    pub thickness: f64,
    pub at: Vec3,
    pub to: Vec3,
    /// Its faces and the box round the thin pieces.
    pub patch: Patch,
}

/// The walls of a body under `minimum` (mm), the thinnest first; `exact`:
/// the faces they are measured on, none for a body that is its mesh.
pub fn thin_walls(
    surface: &Surface<'_>,
    minimum: f64,
    exact: Option<&ExactFaces<'_>>,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<Thin>, WallError> {
    found(surface, surface.mesh, minimum, &|_| false, exact, cancelled)
}

/// The slots and gaps of a body narrower than `minimum` (mm), the narrowest
/// first; `skip`: faces whose width is measured otherwise (round holes);
/// `exact`: as for [`thin_walls`], of what is round the body.
pub fn narrow_slots(
    surface: &Surface<'_>,
    minimum: f64,
    skip: &dyn Fn(usize) -> bool,
    exact: Option<&ExactFaces<'_>>,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<Thin>, WallError> {
    let mut outside: TriangleMesh = surface.mesh.clone();
    for triangle in &mut outside.triangles {
        triangle.swap(1, 2);
    }
    found(surface, &outside, minimum, skip, exact, cancelled)
}

fn found(
    surface: &Surface<'_>,
    mesh: &TriangleMesh,
    minimum: f64,
    skip: &dyn Fn(usize) -> bool,
    exact: Option<&ExactFaces<'_>>,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<Thin>, WallError> {
    // Each place says its own thickness, so each is measured.
    let map = print_analysis::thickness_map_on(mesh, minimum, exact, true, cancelled)?;
    let thin: Vec<usize> = map
        .thickness
        .thin
        .iter()
        .copied()
        .filter(|t| !skip(surface.face(*t)))
        .collect();
    if thin.is_empty() {
        return Ok(Vec::new());
    }
    let patches = surface.groups(&thin);
    let mut group: Vec<Option<usize>> = vec![None; surface.len()];
    for (i, patch) in patches.iter().enumerate() {
        for &t in &patch.triangles {
            group[t] = Some(i);
        }
    }
    // The two sides of a wall are one place.
    let mut parent: Vec<usize> = (0..patches.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let thin_pieces: Vec<_> = map
        .pieces
        .iter()
        .filter_map(|piece| {
            let ray = piece
                .ray
                .filter(|ray| ray.distance < minimum - THIN_TOLERANCE)?;
            Some((piece, ray, group[piece.triangle]?))
        })
        .collect();
    for (_, ray, one) in &thin_pieces {
        if let Some(other) = group.get(ray.exit).copied().flatten() {
            let (a, b) = (root(&mut parent, *one), root(&mut parent, other));
            parent[a.max(b)] = a.min(b);
        }
    }
    let mut out: Vec<Option<Thin>> = vec![None; patches.len()];
    for (piece, ray, one) in &thin_pieces {
        let place = out[root(&mut parent, *one)].get_or_insert_with(|| Thin {
            thickness: f64::INFINITY,
            at: ray.from,
            to: ray.to,
            patch: Patch::default(),
        });
        if ray.distance < place.thickness {
            place.thickness = ray.distance;
            (place.at, place.to) = (ray.from, ray.to);
        }
        let patch = &mut place.patch;
        patch.area += print_analysis::triangle_area(&piece.corners);
        for p in piece.corners {
            patch.min = std::array::from_fn(|a| patch.min[a].min(p[a]));
            patch.max = std::array::from_fn(|a| patch.max[a].max(p[a]));
        }
        let face = surface.face(piece.triangle);
        if let Err(at) = patch.faces.binary_search(&face) {
            patch.faces.insert(at, face);
        }
        if patch.triangles.last() != Some(&piece.triangle) {
            patch.triangles.push(piece.triangle);
        }
    }
    let mut out: Vec<Thin> = out.into_iter().flatten().collect();
    out.sort_by(|a, b| a.thickness.total_cmp(&b.thickness));
    Ok(out)
}
