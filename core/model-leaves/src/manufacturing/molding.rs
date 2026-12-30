// SPDX-License-Identifier: MIT
//! The Manufacturing Check's injection molding (mitcad#7292): which faces
//! neither half of the mold leaves free, which have too little draft, and
//! where the walls are too thick or much thicker than the rest. On the
//! body's triangle mesh, in one set of coordinates.
//!
//! What a half frees is Accessibility Analysis'
//! ([`Analysed::reach_of_no_width`]) along the pull, with a ball far smaller
//! than the part: a wall along the pull slides out. The thickness of a place
//! is the diameter of the largest ball in the material that touches the
//! surface there: at the middle of a wall the wall's own, in a boss or where
//! walls meet more, whichever way its faces look.

use std::collections::BTreeMap;

use mitcad_vec3::{Vec3, dot, scale, sub};

use super::{Patch, Surface};
use crate::accessibility::{self, Analysed, Obstacles};
use crate::monitor::Cancelled;

const BALL: f64 = 0.05;
const BALL_CUT: f64 = 0.02;
/// A piece of the surface smaller than this (mm²) is the mesh's own noise.
const SPECK: f64 = 0.2;
/// The share of a curved face that may have too little draft: the narrow
/// band where it turns from one half of the mold to the other.
const PARTING: f64 = 0.05;
/// Steps the ball is shrunk in at most; each brings it nearer its size.
const SHRINKS: usize = 40;
/// How far a facet may stand into a ball beside where it touches, mm: twice
/// the mesh's own deviation ([`super::milling::DEVIATION`]).
const FACET: f64 = 0.02;

/// The triangles hidden from both sides of a pull.
pub fn undercut_triangles(
    surface: &Surface<'_>,
    pull: Vec3,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<usize>, Cancelled> {
    hidden_from_both(&Analysed::new(surface.mesh), pull, cancelled)
}

/// What neither side of the pull reaches of the body.
fn hidden_from_both(
    body: &Analysed,
    pull: Vec3,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<usize>, Cancelled> {
    let from = |direction: Vec3| body.reach_of_no_width(direction, BALL, BALL_CUT, cancelled);
    let (up, down) = (from(pull)?, from(scale(pull, -1.0))?);
    Ok(up
        .iter()
        .zip(&down)
        .enumerate()
        .filter(|(_, (up, down))| up.reached + down.reached < up.samples)
        .map(|(t, _)| t)
        .collect())
}

/// The undercuts as pieces of the surface, the largest first.
pub fn undercuts(surface: &Surface<'_>, triangles: &[usize]) -> Vec<Patch> {
    surface
        .groups(triangles)
        .into_iter()
        .filter(|patch| patch.area > SPECK)
        .collect()
}

/// Of the directions given, the one with the least hidden from both sides,
/// then with the least standing along the pull; its hidden triangles too.
pub fn best_pull(
    surface: &Surface<'_>,
    directions: &[Vec3],
    draft: f64,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Option<(Vec3, Vec<usize>)>, Cancelled> {
    let body = Analysed::new(surface.mesh);
    let mut best: Option<(f64, f64, Vec3, Vec<usize>)> = None;
    for &pull in directions {
        let triangles = hidden_from_both(&body, pull, cancelled)?;
        let hidden: f64 = undercuts(surface, &triangles).iter().map(|p| p.area).sum();
        let limit = draft.to_radians().sin() - 1e-9;
        let steep: f64 = (0..surface.len())
            .filter(|&t| surface.normals[t].is_some_and(|n| dot(n, pull).abs() < limit))
            .map(|t| surface.areas[t])
            .sum();
        let better = best
            .as_ref()
            .is_none_or(|(h, s, ..)| hidden < h - 1e-6 || (hidden < h + 1e-6 && steep < s - 1e-6));
        if better {
            best = Some((hidden, steep, pull, triangles));
        }
    }
    Ok(best.map(|(_, _, pull, triangles)| (pull, triangles)))
}

/// A face with too little draft.
#[derive(Debug, Clone, PartialEq)]
pub struct LowDraft {
    pub face: usize,
    /// The least draft on it, degrees.
    pub draft: f64,
    pub patch: Patch,
}

/// The faces with less draft than `least` (degrees) somewhere, but those
/// of `hidden` triangles (undercuts, said on their own) and a curved face's
/// narrow band where the mold parts.
pub fn low_drafts(
    surface: &Surface<'_>,
    pull: Vec3,
    least: f64,
    hidden: &[usize],
) -> Vec<LowDraft> {
    let mut skip = vec![false; surface.len()];
    for &t in hidden {
        skip[t] = true;
    }
    let limit = least.to_radians().sin() - 1e-6;
    let mut faces: BTreeMap<usize, (f64, f64, Vec<usize>)> = BTreeMap::new();
    for (t, &skipped) in skip.iter().enumerate() {
        let Some(n) = surface.normals[t] else {
            continue;
        };
        let entry = faces
            .entry(surface.face(t))
            .or_insert_with(|| (0.0, f64::INFINITY, Vec::new()));
        entry.0 += surface.areas[t];
        let sine = dot(n, pull).abs();
        if sine < limit && !skipped {
            entry.1 = entry.1.min(sine.min(1.0).asin().to_degrees());
            entry.2.push(t);
        }
    }
    faces
        .into_iter()
        .filter_map(|(face, (area, draft, triangles))| {
            let patch = Patch::of(surface, &triangles);
            (patch.area > area * PARTING && patch.area > SPECK).then_some(LowDraft {
                face,
                draft,
                patch,
            })
        })
        .collect()
}

/// The material's thickness over the surface.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bulk {
    /// Per triangle: the thickest place under it, and where.
    pub at: Vec<Option<(f64, Vec3)>>,
    /// The thickness half of the surface has no more than.
    pub usual: f64,
}

/// The diameter of the largest ball in the material that touches the
/// surface at `p`, whose outward normal is `n`; `start` a diameter it is
/// surely no larger than.
fn ball(solid: &Obstacles, p: Vec3, n: Vec3, start: f64) -> f64 {
    let mut radius = start / 2.0;
    for _ in 0..SHRINKS {
        let center = sub(p, scale(n, radius));
        let Some((near, q)) = solid.nearest(center, radius) else {
            break;
        };
        let to = sub(p, q);
        // It fits. Beside p, on a curved face, by what the facets are off
        // the surface: they bend away from the ball less than they stand in.
        let beside = dot(to, to) < radius * radius;
        if near >= radius - if beside { FACET } else { 1e-4 } {
            break;
        }
        // The ball through p and q, touching the surface at p.
        let across = 2.0 * dot(to, n);
        if across <= 1e-9 {
            break;
        }
        let smaller = dot(to, to) / across;
        if smaller >= radius - 1e-7 {
            break;
        }
        radius = smaller.max(0.0);
    }
    2.0 * radius
}

/// Measures the thickness everywhere, on all cores.
pub fn bulk(
    surface: &Surface<'_>,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Bulk, Cancelled> {
    let count = surface.len();
    let solid = Obstacles::new(std::slice::from_ref(surface.mesh));
    let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &surface.places {
        low = std::array::from_fn(|a| low[a].min(p[a]));
        high = std::array::from_fn(|a| high[a].max(p[a]));
    }
    // No ball in the part is larger than the part's narrowest side.
    let start = (0..3)
        .map(|a| high[a] - low[a])
        .fold(f64::INFINITY, f64::min)
        * 1.001;
    let mut at: Vec<Option<(f64, Vec3)>> = vec![None; count];
    if count == 0 || !start.is_finite() {
        return Ok(Bulk { at, usual: 0.0 });
    }
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(count / 256 + 1)
        .max(1);
    let chunk = count.div_ceil(threads).max(1);
    let stopped = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| {
        for (part, slots) in at.chunks_mut(chunk).enumerate() {
            let (solid, stopped) = (&solid, &stopped);
            scope.spawn(move || {
                for (i, slot) in slots.iter_mut().enumerate() {
                    // Asked before each triangle: one with many samples
                    // takes long, the question next to nothing.
                    if stopped.load(std::sync::atomic::Ordering::Relaxed) {
                        return;
                    }
                    if cancelled() {
                        stopped.store(true, std::sync::atomic::Ordering::Relaxed);
                        return;
                    }
                    let t = part * chunk + i;
                    let Some(n) = surface.normals[t] else {
                        continue;
                    };
                    let corners = surface.corners[t].map(|v| surface.places[v]);
                    for (p, _) in accessibility::samples(&corners) {
                        let found = ball(solid, p, n, start);
                        if slot.is_none_or(|(most, _)| found > most) {
                            *slot = Some((found, p));
                        }
                    }
                }
            });
        }
    });
    if stopped.into_inner() {
        return Err(Cancelled);
    }
    // The usual wall: half of the surface has it or less.
    let mut walls: Vec<(f64, f64)> = at
        .iter()
        .zip(&surface.areas)
        .filter_map(|(found, area)| found.map(|(d, _)| (d, *area)))
        .collect();
    walls.sort_by(|a, b| a.0.total_cmp(&b.0));
    let half: f64 = walls.iter().map(|w| w.1).sum::<f64>() / 2.0;
    let mut sum = 0.0;
    let mut usual = 0.0;
    for (d, area) in walls {
        sum += area;
        usual = d;
        if sum >= half {
            break;
        }
    }
    Ok(Bulk { at, usual })
}

/// A place thicker than it may be.
#[derive(Debug, Clone, PartialEq)]
pub struct Thick {
    /// Its thickest, mm, and where.
    pub thickness: f64,
    pub at: Vec3,
    pub patch: Patch,
}

/// The places thicker than `limit` (mm), the two sides of one place as one.
pub fn thicker_than(surface: &Surface<'_>, bulk: &Bulk, limit: f64) -> Vec<Thick> {
    let over: Vec<usize> = (0..surface.len())
        .filter(|&t| bulk.at[t].is_some_and(|(d, _)| d > limit + 1e-3))
        .collect();
    let mut out: Vec<Thick> = Vec::new();
    for patch in surface.groups(&over) {
        let thickest = patch
            .triangles
            .iter()
            .filter_map(|&t| bulk.at[t])
            .max_by(|a, b| a.0.total_cmp(&b.0));
        let Some((thickness, at)) = thickest else {
            continue;
        };
        if patch.area <= SPECK {
            continue;
        }
        // The other side of a place already found: where each is thickest is
        // within the thickness of the other. (A large flat face has pieces
        // under many bosses; it is the other side of its thickest alone.)
        let far = |p: Vec3, patch: &Patch| {
            (0..3)
                .map(|a| (patch.min[a] - p[a]).max(p[a] - patch.max[a]).max(0.0))
                .map(|d| d * d)
                .sum::<f64>()
                .sqrt()
        };
        let other = out.iter_mut().find(|found| {
            let within = found.thickness.max(thickness) * 1.05;
            far(at, &found.patch) <= within && far(found.at, &patch) <= within
        });
        match other {
            Some(found) => {
                let mut triangles = std::mem::take(&mut found.patch.triangles);
                triangles.extend(&patch.triangles);
                found.patch = Patch::of(surface, &triangles);
                if thickness > found.thickness {
                    found.thickness = thickness;
                    found.at = at;
                }
            }
            None => out.push(Thick {
                thickness,
                at,
                patch,
            }),
        }
    }
    out
}
