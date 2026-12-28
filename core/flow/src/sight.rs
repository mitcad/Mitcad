// SPDX-License-Identifier: MIT
//! What each piece of the bodies' surface sees (mitcad#6431): its area by the
//! exact triangles, not the cells' steps, and the share of the surroundings in
//! its view, which decides what it radiates. Deep between two fins that is
//! little.
//!
//! The share is counted by ways out over the hemisphere, more of them straight
//! out than aslant as Lambert's law asks, each followed through the cells until
//! it meets a body or leaves the box around them. A piece that sees other
//! warm bodies gets back what it sends them: with all at one temperature a
//! surface of emissivity `e` seeing the share `s` sends out
//! `e s / (1 - (1 - e) (1 - s))` of a black one's heat (its radiosity in a grey
//! enclosure; Incropera et al., "Fundamentals of Heat and Mass Transfer", 7th
//! ed. (2011), ch. 13.3). Two bodies at different temperatures that see each
//! other exchange no heat here.

use mitcad_vec3::{self as v3, Vec3};
use mitcad_voxel::VoxelGrid;

use crate::heat::{AIRY, HeatLevel, OWN, Shape, strides};
use crate::surface::Surface;
use crate::tank::Level;

/// The ways out of each piece.
const WAYS: usize = 64;
/// How far from its own cell a way begins to meet bodies, in cells: the steps
/// the cells make of a slope hide nothing.
const CLEAR: f64 = 1.5;
/// The triangles laid on the cells, and the pieces looked from, between two
/// looks at the stop.
const TRIANGLES_PER_LOOK: usize = 65_536;
const PIECES_PER_LOOK: usize = 256;

/// A piece of a face on one of the bodies' cells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Piece {
    /// The cell's record.
    pub record: u32,
    /// The face, counted over all bodies.
    pub face: u32,
    /// mm².
    pub area: f64,
}

/// The bodies' skin on their cells.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Skin {
    pub pieces: Vec<Piece>,
    /// Each face's area with cells behind it (mm²).
    pub faces: Vec<f64>,
}

/// The skin of the bodies' faces (in the tunnel, by face; `bodies`: each face's
/// body), and what each of the bodies' records sees: its area (mm²) and the
/// surroundings' share. None once `stop` says so.
pub(crate) fn skin(
    shape: &Shape,
    level: &Level,
    heat: &HeatLevel,
    faces: &[Vec<[Vec3; 3]>],
    bodies: &[u32],
    threads: usize,
    stop: &(dyn Fn() -> bool + Sync),
) -> Option<(Skin, Vec<[f64; 2]>)> {
    let grid = &shape.grid;
    let h = grid.size;
    let surface = Surface::of(faces, 0.5 * h);
    let strides = strides(level);
    let airy = |cell: usize, body: u32| -> Option<u32> {
        let record = heat.kinds[cell].checked_sub(OWN)?;
        let own = heat.cells.get(record as usize)?;
        ((record as usize) < heat.solids && own.body == body && own.bits >> AIRY & 63 != 0)
            .then_some(record)
    };
    let mut skin = Skin {
        pieces: Vec::new(),
        faces: vec![0.0; faces.len()],
    };
    // By record: the area, and the sums of the normals and the middles by it.
    let mut sums = vec![([0.0f64; 3], [0.0f64; 3], 0.0f64); heat.solids];
    for (number, (t, face)) in surface.triangles.iter().zip(&surface.bodies).enumerate() {
        if number.is_multiple_of(TRIANGLES_PER_LOOK) && stop() {
            return None;
        }
        let [a, b, c] = t.map(|i| surface.points[i as usize]);
        let twice = v3::cross(v3::sub(b, a), v3::sub(c, a));
        let area = 0.5 * v3::norm(twice);
        let Some(normal) = v3::unit(twice) else {
            continue;
        };
        let middle = v3::scale(v3::add(v3::add(a, b), c), 1.0 / 3.0);
        let body = bodies[*face as usize];
        let cell_at = |p: Vec3| -> Option<usize> {
            let at = [0, 1, 2].map(|d| (p[d] - grid.origin[d]) / h);
            (0..3)
                .all(|d| at[d] >= 1.0 && at[d] < grid.cells[d] as f64 - 1.0)
                .then(|| grid.cell_index(at.map(|v| v as usize)))
        };
        let found = [0.5, 0.25, 0.75, 1.0]
            .iter()
            .filter_map(|deep| cell_at(v3::add_scaled(middle, normal, -deep * h)))
            .find_map(|cell| airy(cell, body))
            .or_else(|| {
                // Beside the place, where the steps leave the surface.
                let cell = cell_at(middle)?;
                std::iter::once(0)
                    .chain(strides)
                    .find_map(|step| airy(cell.wrapping_add_signed(step), body))
            });
        let Some(record) = found else {
            continue;
        };
        let sum = &mut sums[record as usize];
        sum.0 = v3::add_scaled(sum.0, normal, area);
        sum.1 = v3::add_scaled(sum.1, middle, area);
        sum.2 += area;
        skin.faces[*face as usize] += area;
        match skin.pieces.last_mut() {
            Some(last) if (last.record, last.face) == (record, *face) => last.area += area,
            _ => skin.pieces.push(Piece {
                record,
                face: *face,
                area,
            }),
        }
    }
    let mut seen = vec![[0.0f64; 2]; heat.solids];
    let threads = threads.clamp(1, 64);
    let chunk = heat.solids.div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        for (out, sums) in seen.chunks_mut(chunk).zip(sums.chunks(chunk)) {
            scope.spawn(move || {
                let pieces = out.iter_mut().zip(sums).enumerate();
                for (number, (out, (normal, middle, area))) in pieces {
                    if number.is_multiple_of(PIECES_PER_LOOK) && stop() {
                        return;
                    }
                    if *area <= 0.0 {
                        continue;
                    }
                    let share = v3::unit(*normal).map_or(0.5, |normal| {
                        open_share(shape, v3::scale(*middle, 1.0 / area), normal)
                    });
                    *out = [*area, share];
                }
            });
        }
    });
    (!stop()).then_some((skin, seen))
}

/// The share of the surroundings a point of a surface sees.
fn open_share(shape: &Shape, from: Vec3, normal: Vec3) -> f64 {
    let least = (0..3)
        .min_by(|a, b| normal[*a].abs().total_cmp(&normal[*b].abs()))
        .unwrap_or(0);
    let mut axis = [0.0; 3];
    axis[least] = 1.0;
    let side = v3::unit(v3::cross(normal, axis)).unwrap_or([1.0, 0.0, 0.0]);
    let up = v3::cross(normal, side);
    let golden = std::f64::consts::PI * (3.0 - 5f64.sqrt());
    let out = (0..WAYS)
        .filter(|k| {
            // Even over the disc under the hemisphere is Lambert's law over it.
            let share = (*k as f64 + 0.5) / WAYS as f64;
            let (r, turn) = (share.sqrt(), golden * *k as f64);
            let along = v3::add(
                v3::scale(normal, (1.0 - share).sqrt()),
                v3::add(
                    v3::scale(side, r * turn.cos()),
                    v3::scale(up, r * turn.sin()),
                ),
            );
            leaves(&shape.grid, &shape.owners, from, along)
        })
        .count();
    out as f64 / WAYS as f64
}

/// Whether a way leaves the grid without meeting a body: from cell to cell over
/// the face it crosses next (Amanatides and Woo, "A fast voxel traversal
/// algorithm for ray tracing", Eurographics 1987).
fn leaves(grid: &VoxelGrid, owners: &[u32], from: Vec3, along: Vec3) -> bool {
    let start = [0, 1, 2].map(|d| (from[d] - grid.origin[d]) / grid.size);
    let mut cell = start.map(|v| v.floor() as i64);
    let step = along.map(|v| if v > 0.0 { 1i64 } else { -1 });
    let each = along.map(|v| {
        if v.abs() < 1e-12 {
            f64::INFINITY
        } else {
            1.0 / v.abs()
        }
    });
    let mut next = [0, 1, 2].map(|d| {
        let share = start[d] - start[d].floor();
        let way = if step[d] > 0 { 1.0 - share } else { share };
        if each[d].is_finite() {
            way * each[d]
        } else {
            f64::INFINITY
        }
    });
    loop {
        let d = (0..3)
            .min_by(|a, b| next[*a].total_cmp(&next[*b]))
            .unwrap_or(0);
        let gone = next[d];
        cell[d] += step[d];
        next[d] += each[d];
        if cell[d] < 0 || cell[d] >= grid.cells[d] as i64 {
            return true;
        }
        if gone > CLEAR && owners[grid.cell_index(cell.map(|v| v as usize))] > 0 {
            return false;
        }
    }
}

/// The part of a black body's heat to the surroundings that a surface sends
/// which sees the share `seen` of them.
pub(crate) fn sent(emissivity: f64, seen: f64) -> f64 {
    let back = 1.0 - (1.0 - emissivity) * (1.0 - seen);
    if back <= 0.0 {
        return 0.0;
    }
    emissivity * seen / back
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_free_surface_sends_by_its_emissivity_and_a_hidden_one_nothing() {
        assert!((sent(0.3, 1.0) - 0.3).abs() < 1e-12);
        assert_eq!(sent(0.3, 0.0), 0.0);
        assert_eq!(sent(0.0, 0.0), 0.0);
        // A deep hollow is blacker than its walls.
        assert!(sent(0.3, 0.2) > 0.3 * 0.2);
        assert!((sent(1.0, 0.2) - 0.2).abs() < 1e-12);
    }

    /// The middle of a long slot's floor, as deep as it is wide, sees
    /// `sin(atan(1/2))` of the surroundings.
    #[test]
    fn the_floor_of_a_slot_sees_out_of_its_mouth() {
        let grid = VoxelGrid {
            origin: [0.0; 3],
            size: 1.0,
            cells: [400, 60, 21],
        };
        let mut owners = vec![0u32; grid.cell_count()];
        for (cell, owner) in owners.iter_mut().enumerate() {
            let [_, y, z] = grid.cell_coords(cell);
            *owner = u32::from(z == 0 || (z <= 20 && !(20..40).contains(&y)));
        }
        let mut out = 0usize;
        for k in 0..4000 {
            let share = (k as f64 + 0.5) / 4000.0;
            let turn = std::f64::consts::PI * (3.0 - 5f64.sqrt()) * k as f64;
            let along = [
                share.sqrt() * turn.cos(),
                share.sqrt() * turn.sin(),
                (1.0 - share).sqrt(),
            ];
            out += usize::from(leaves(&grid, &owners, [200.0, 30.0, 1.0], along));
        }
        let expected = (0.5f64).atan().sin();
        let found = out as f64 / 4000.0;
        assert!((found - expected).abs() < 0.02, "{found} for {expected}");
    }
}
