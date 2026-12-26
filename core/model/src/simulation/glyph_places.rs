// SPDX-License-Identifier: MIT
//! Where a support's symbols and a load's arrows stand on the faces they
//! name (mitcad#6728): spread over each face by its area, whatever triangles
//! the face is drawn with.
//!
//! - How many: by the faces' area together, from [`FEWEST`] to [`SAMPLES`],
//!   shared by each face's own area, none without one.
//! - A load's ([`Placing::Even`]): on a flat face the middles of a regular
//!   grid's cells along its longest side, those off the face left out; on a
//!   curved face the middles of as many equal parts of it.
//! - A support's ([`Placing::Whole`]): the face's corners and its centre, so
//!   that a face held whole reads as one, then the places farthest from those
//!   already taken up to the count.
//!
//! Plain data and the same answer for the same triangles; no kernel.

use std::collections::HashMap;

use mitcad_fea::contacts::closest_on_triangle;
use mitcad_vec3::{self as v3, Vec3};

use super::glyphs::{GlyphAnchor, GlyphBody, SAMPLES};

/// How the places lie on a face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Placing {
    /// Spread evenly: a load's arrows.
    Even,
    /// The corners and the centre first: a support's symbols.
    Whole,
}

/// The fewest places on what one support or load names on a body.
const FEWEST: usize = 4;

/// The distance between places that decides how many there are, as a share
/// of the body's box diagonal.
const SPACING_SHARE: f64 = 0.1;

/// The most faces of one support or load and body with places of their own:
/// the largest ones.
const MOST_FACES: usize = 48;

/// From this many faces on, a support's have their centre alone.
const MANY_FACES: usize = 16;

/// How many points stand for a face's whole area.
const DENSE: usize = 480;

/// Where a face's border turns by more than this many degrees it has a
/// corner: more than a drawn circle turns from side to side.
const CORNER_DEGREES: f64 = 30.0;

/// The rounds that even out a curved face's places.
const ROUNDS: usize = 12;

/// One face's triangles.
#[derive(Default)]
struct Patch {
    triangles: Vec<[Vec3; 3]>,
    normals: Vec<Vec3>,
    areas: Vec<f64>,
    area: f64,
    /// The sides only one of its triangles has.
    border: Vec<Side>,
}

/// A triangle's side: its points by their index and where they are, as the
/// triangle runs it, and the triangle's normal.
#[derive(Clone, Copy)]
struct Side {
    points: [u32; 2],
    ends: [Vec3; 2],
    normal: Vec3,
}

impl Side {
    /// Its points whichever way it runs.
    fn key(&self) -> [u32; 2] {
        let [p, q] = self.points;
        [p.min(q), p.max(q)]
    }

    fn way(&self) -> Vec3 {
        v3::sub(self.ends[1], self.ends[0])
    }
}

/// The place on a side nearest `p`.
fn closest_on_side(p: Vec3, [a, b]: [Vec3; 2]) -> Vec3 {
    let way = v3::sub(b, a);
    let length = v3::dot(way, way);
    if length <= 0.0 {
        return a;
    }
    let t = (v3::dot(v3::sub(p, a), way) / length).clamp(0.0, 1.0);
    v3::add_scaled(a, way, t)
}

/// The places on `triangles` (indices into the body's) of `body`.
pub(super) fn places(
    body: &GlyphBody,
    triangles: &[usize],
    diagonal: f64,
    placing: Placing,
) -> Vec<GlyphAnchor> {
    let mut patches = patches(body, triangles);
    if patches.len() > MOST_FACES {
        // The largest, in the body's order.
        let mut order: Vec<usize> = (0..patches.len()).collect();
        order.sort_by(|&a, &b| patches[b].area.total_cmp(&patches[a].area).then(a.cmp(&b)));
        let mut kept = order[..MOST_FACES].to_vec();
        kept.sort_unstable();
        let mut all: Vec<Option<Patch>> = patches.into_iter().map(Some).collect();
        patches = kept.into_iter().filter_map(|k| all[k].take()).collect();
    }
    let total: f64 = patches.iter().map(|p| p.area).sum();
    if !(total > 0.0 && total.is_finite()) {
        return Vec::new();
    }
    let spacing = SPACING_SHARE * diagonal;
    let budget = ((total / (spacing * spacing)).round() as usize).clamp(FEWEST, SAMPLES);
    let many = patches.len() > MANY_FACES;
    patches
        .iter()
        .flat_map(|patch| {
            let count = (budget as f64 * patch.area / total).round() as usize;
            let count = count.clamp(1, SAMPLES);
            match placing {
                Placing::Whole if many => vec![patch.centre()],
                Placing::Whole => patch.whole(count),
                Placing::Even => patch.even(count),
            }
        })
        .collect()
}

/// The named triangles face by face, in the order the faces come; a triangle
/// without an area is left out.
fn patches(body: &GlyphBody, triangles: &[usize]) -> Vec<Patch> {
    let mut index: HashMap<u32, usize> = HashMap::new();
    let mut patches: Vec<Patch> = Vec::new();
    let mut sides: Vec<Vec<Side>> = Vec::new();
    for &t in triangles {
        let ids = body.triangles[t];
        let corners = ids.map(|v| body.points[v as usize]);
        let [a, b, c] = corners;
        let across = v3::cross(v3::sub(b, a), v3::sub(c, a));
        let Some(normal) = v3::unit(across) else {
            continue;
        };
        let k = *index.entry(body.faces[t]).or_insert_with(|| {
            patches.push(Patch::default());
            sides.push(Vec::new());
            patches.len() - 1
        });
        let area = 0.5 * v3::norm(across);
        let patch = &mut patches[k];
        patch.triangles.push(corners);
        patch.normals.push(normal);
        patch.areas.push(area);
        patch.area += area;
        for (from, to) in [(0, 1), (1, 2), (2, 0)] {
            sides[k].push(Side {
                points: [ids[from], ids[to]],
                ends: [corners[from], corners[to]],
                normal,
            });
        }
    }
    for (patch, sides) in patches.iter_mut().zip(sides) {
        let mut count: HashMap<[u32; 2], usize> = HashMap::new();
        for side in &sides {
            *count.entry(side.key()).or_insert(0) += 1;
        }
        patch.border = sides
            .into_iter()
            .filter(|side| count[&side.key()] == 1)
            .collect();
    }
    patches
}

/// Adds to `chosen` the candidate farthest from all of it, one after another,
/// until there are `count` or none lies apart.
fn add_farthest(chosen: &mut Vec<GlyphAnchor>, candidates: &[GlyphAnchor], count: usize) {
    if chosen.is_empty() {
        chosen.extend(candidates.first());
    }
    let mut away: Vec<f64> = candidates
        .iter()
        .map(|c| {
            chosen
                .iter()
                .map(|p| v3::distance(p.at, c.at))
                .fold(f64::INFINITY, f64::min)
        })
        .collect();
    while chosen.len() < count {
        let mut best = 0;
        for (k, d) in away.iter().enumerate() {
            if *d > away[best] {
                best = k;
            }
        }
        if away.get(best).is_none_or(|d| *d <= 1e-9) {
            return;
        }
        let taken = candidates[best];
        for (d, c) in away.iter_mut().zip(candidates) {
            *d = d.min(v3::distance(taken.at, c.at));
        }
        chosen.push(taken);
    }
}

impl Patch {
    /// The patch's place nearest `p`.
    fn nearest(&self, p: Vec3) -> GlyphAnchor {
        let mut best = GlyphAnchor {
            at: p,
            normal: [0.0, 0.0, 1.0],
        };
        let mut least = f64::INFINITY;
        for (triangle, normal) in self.triangles.iter().zip(&self.normals) {
            let at = closest_on_triangle(p, triangle);
            let away = v3::distance(p, at);
            if away < least {
                least = away;
                best = GlyphAnchor {
                    at,
                    normal: *normal,
                };
            }
        }
        best
    }

    /// Its centre: the place nearest its centre of area, or where that lies
    /// at its border (an L, a ring) the place farthest inside it.
    fn centre(&self) -> GlyphAnchor {
        let mut sum = [0.0; 3];
        for ([a, b, c], area) in self.triangles.iter().zip(&self.areas) {
            sum = v3::add_scaled(sum, v3::add(v3::add(*a, *b), *c), area / 3.0);
        }
        let middle = self.nearest(v3::scale(sum, 1.0 / self.area));
        let mut deepest = middle;
        let mut depth = self.depth(middle.at);
        let own = depth;
        for place in self.dense() {
            let inside = self.depth(place.at);
            if inside > depth {
                (deepest, depth) = (place, inside);
            }
        }
        if own < 0.5 * depth { deepest } else { middle }
    }

    /// How far `p` lies from the border.
    fn depth(&self, p: Vec3) -> f64 {
        self.border
            .iter()
            .map(|side| v3::distance(p, closest_on_side(p, side.ends)))
            .fold(f64::INFINITY, f64::min)
    }

    /// Points over its whole area, each standing for as much of it.
    fn dense(&self) -> Vec<GlyphAnchor> {
        let mut t = 0;
        let mut before = 0.0;
        (0..DENSE)
            .map(|j| {
                let target = (j as f64 + 0.5) / DENSE as f64 * self.area;
                while t + 1 < self.triangles.len() && before + self.areas[t] < target {
                    before += self.areas[t];
                    t += 1;
                }
                // A sequence that fills the unit square evenly, folded onto
                // the triangle.
                let mut u = (j as f64 * 0.754_877_666_246_692_7).fract();
                let mut v = (j as f64 * 0.569_840_290_998_053_3).fract();
                if u + v > 1.0 {
                    (u, v) = (1.0 - u, 1.0 - v);
                }
                let [a, b, c] = self.triangles[t];
                let at = v3::add_scaled(v3::add_scaled(a, v3::sub(b, a), u), v3::sub(c, a), v);
                GlyphAnchor {
                    at,
                    normal: self.normals[t],
                }
            })
            .collect()
    }

    /// Where its border turns, in the border's order.
    fn corners(&self) -> Vec<GlyphAnchor> {
        let mut arriving: HashMap<u32, Vec<&Side>> = HashMap::new();
        for side in &self.border {
            arriving.entry(side.points[1]).or_default().push(side);
        }
        let straight = CORNER_DEGREES.to_radians().cos();
        let mut corners: Vec<GlyphAnchor> = Vec::new();
        for side in &self.border {
            let before = arriving.get(&side.points[0]).map_or(&[][..], Vec::as_slice);
            // One side in and this one out: a corner where they turn. Loops
            // that touch in a point have one there.
            let turns = match before {
                [one] => match (v3::unit(one.way()), v3::unit(side.way())) {
                    (Some(a), Some(b)) => v3::dot(a, b) < straight,
                    _ => false,
                },
                _ => true,
            };
            let at = side.ends[0];
            if turns && corners.iter().all(|c| v3::distance(c.at, at) > 1e-9) {
                corners.push(GlyphAnchor {
                    at,
                    normal: side.normal,
                });
            }
        }
        corners
    }

    /// A support's places: the corners, the centre and more up to `count`.
    fn whole(&self, count: usize) -> Vec<GlyphAnchor> {
        let corners = self.corners();
        let mut chosen = Vec::new();
        if corners.len() < SAMPLES {
            chosen = corners;
        } else {
            add_farthest(&mut chosen, &corners, SAMPLES - 1);
        }
        chosen.push(self.centre());
        if chosen.len() < count {
            let mut candidates = self.dense();
            candidates.extend(self.border.iter().map(|side| GlyphAnchor {
                at: v3::scale(v3::add(side.ends[0], side.ends[1]), 0.5),
                normal: side.normal,
            }));
            add_farthest(&mut chosen, &candidates, count);
        }
        chosen
    }

    /// A load's places: `count` at most, evenly over the face.
    fn even(&self, count: usize) -> Vec<GlyphAnchor> {
        if count == 1 {
            return vec![self.centre()];
        }
        self.grid(count).unwrap_or_else(|| self.parts(count))
    }

    /// On a flat face the middles of a grid's cells that lie on it: the grid
    /// that has the most of them and no more than `count`. None on a curved
    /// face, or one too slender for a grid to find half as many.
    fn grid(&self, count: usize) -> Option<Vec<GlyphAnchor>> {
        let normal = *self.normals.first()?;
        if self.normals.iter().any(|n| v3::dot(*n, normal) < 0.9998) {
            return None;
        }
        // Along its longest straight side.
        let mut along = None;
        let mut longest = 0.0;
        for side in &self.border {
            let length = v3::norm(side.way());
            // Longer by more than rounding, so that equal sides keep the first.
            if length > longest * (1.0 + 1e-9) {
                longest = length;
                along = Some(side.way());
            }
        }
        let u = v3::unit(along?)?;
        let w = v3::unit(v3::cross(normal, u))?;
        let origin = self.triangles[0][0];
        let flat: Vec<[[f64; 2]; 3]> = self
            .triangles
            .iter()
            .map(|t| {
                t.map(|p| {
                    let d = v3::sub(p, origin);
                    [v3::dot(d, u), v3::dot(d, w)]
                })
            })
            .collect();
        let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in flat.iter().flatten() {
            for k in 0..2 {
                low[k] = low[k].min(p[k]);
                high[k] = high[k].max(p[k]);
            }
        }
        let size = [high[0] - low[0], high[1] - low[1]];
        if !(size[0] > 0.0 && size[1] > 0.0) {
            return None;
        }
        let on_face = |p: &[f64; 2]| {
            flat.iter().any(|t| {
                (0..3).all(|k| {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) >= -1e-9
                })
            })
        };
        let mut best: Vec<[f64; 2]> = Vec::new();
        let mut tried = Vec::new();
        for cells in count..=4 * count {
            let rows = ((cells as f64 * size[1] / size[0]).sqrt().round() as usize).clamp(1, cells);
            let columns = (cells / rows).max(1);
            if tried.contains(&(rows, columns)) {
                continue;
            }
            tried.push((rows, columns));
            let found: Vec<[f64; 2]> = (0..rows)
                .flat_map(|r| (0..columns).map(move |c| (r, c)))
                .map(|(r, c)| {
                    [
                        low[0] + size[0] * (c as f64 + 0.5) / columns as f64,
                        low[1] + size[1] * (r as f64 + 0.5) / rows as f64,
                    ]
                })
                .filter(on_face)
                .collect();
            if found.len() <= count && found.len() > best.len() {
                best = found;
            }
            if best.len() == count {
                break;
            }
        }
        (2 * best.len() >= count).then(|| {
            best.iter()
                .map(|p| GlyphAnchor {
                    at: v3::add_scaled(v3::add_scaled(origin, u, p[0]), w, p[1]),
                    normal,
                })
                .collect()
        })
    }

    /// The middles of `count` parts of the face, each of about the same area.
    fn parts(&self, count: usize) -> Vec<GlyphAnchor> {
        let dense = self.dense();
        let mut middles = vec![self.centre()];
        add_farthest(&mut middles, &dense, count);
        for _ in 0..ROUNDS {
            let mut sums = vec![([0.0; 3], 0usize); middles.len()];
            for place in &dense {
                let mut nearest = 0;
                for (k, middle) in middles.iter().enumerate() {
                    if v3::distance(middle.at, place.at)
                        < v3::distance(middles[nearest].at, place.at)
                    {
                        nearest = k;
                    }
                }
                sums[nearest].0 = v3::add(sums[nearest].0, place.at);
                sums[nearest].1 += 1;
            }
            for (middle, (sum, places)) in middles.iter_mut().zip(sums) {
                if places == 0 {
                    continue;
                }
                let mean = v3::scale(sum, 1.0 / places as f64);
                let mut least = f64::INFINITY;
                for place in &dense {
                    let away = v3::distance(mean, place.at);
                    if away < least {
                        least = away;
                        *middle = *place;
                    }
                }
            }
        }
        middles
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One flat face at z = 0 of these triangles, seen from above.
    fn flat(points: &[[f64; 2]], triangles: &[[u32; 3]]) -> GlyphBody {
        GlyphBody {
            points: points.iter().map(|p| [p[0], p[1], 0.0]).collect(),
            triangles: triangles.to_vec(),
            faces: vec![0; triangles.len()],
            face_names: vec![vec!["F1:top".parse().expect("a face name")]],
            vertices: Vec::new(),
        }
    }

    /// 100 x 20: two triangles, as the kernel draws a flat rectangle.
    fn rectangle() -> GlyphBody {
        flat(
            &[[0.0, 0.0], [100.0, 0.0], [100.0, 20.0], [0.0, 20.0]],
            &[[0, 1, 2], [0, 2, 3]],
        )
    }

    /// An L of two 60 x 20 legs: the square from (20, 20) to (60, 60) is not
    /// on it.
    fn ell() -> GlyphBody {
        flat(
            &[
                [0.0, 0.0],
                [60.0, 0.0],
                [60.0, 20.0],
                [20.0, 20.0],
                [20.0, 60.0],
                [0.0, 60.0],
            ],
            &[[0, 1, 2], [0, 2, 3], [0, 3, 4], [0, 4, 5]],
        )
    }

    fn all(body: &GlyphBody, diagonal: f64, placing: Placing) -> Vec<GlyphAnchor> {
        let triangles: Vec<usize> = (0..body.triangles.len()).collect();
        places(body, &triangles, diagonal, placing)
    }

    fn has(places: &[GlyphAnchor], x: f64, y: f64) -> bool {
        places
            .iter()
            .any(|p| v3::distance(p.at, [x, y, 0.0]) < 1e-6)
    }

    /// The smallest distance between two of the places.
    fn closest_pair(places: &[GlyphAnchor]) -> f64 {
        let mut least = f64::INFINITY;
        for (k, a) in places.iter().enumerate() {
            for b in &places[k + 1..] {
                least = least.min(v3::distance(a.at, b.at));
            }
        }
        least
    }

    #[test]
    fn arrows_are_spread_over_a_rectangle() {
        let places = all(&rectangle(), 102.0, Placing::Even);
        // Two rows of six, each in the middle of its cell.
        assert_eq!(places.len(), SAMPLES);
        for column in 0..6 {
            for y in [5.0, 15.0] {
                let x = 100.0 / 6.0 * (f64::from(column) + 0.5);
                assert!(has(&places, x, y), "none at {x}, {y}: {places:?}");
            }
        }
        assert!(places.iter().all(|p| p.normal == [0.0, 0.0, 1.0]));
        // On a body this face is a small part of there are fewer, still
        // apart.
        let few = all(&rectangle(), 2000.0, Placing::Even);
        assert_eq!(few.len(), FEWEST);
        assert!(closest_pair(&few) > 9.0);
    }

    #[test]
    fn a_held_rectangle_has_its_corners_and_its_centre() {
        for diagonal in [102.0, 2000.0] {
            let places = all(&rectangle(), diagonal, Placing::Whole);
            for (x, y) in [(0.0, 0.0), (100.0, 0.0), (100.0, 20.0), (0.0, 20.0)] {
                assert!(has(&places, x, y), "no corner {x}, {y}: {places:?}");
            }
            assert!(has(&places, 50.0, 10.0), "no centre: {places:?}");
            assert!(places.len() <= SAMPLES);
            assert!(closest_pair(&places) > 5.0);
        }
    }

    #[test]
    fn an_l_shaped_face_has_places_on_both_legs_and_none_beside_it() {
        let on_it = |p: &GlyphAnchor| p.at[0] < 20.0 + 1e-6 || p.at[1] < 20.0 + 1e-6;
        let even = all(&ell(), 85.0, Placing::Even);
        assert!(2 * even.len() >= SAMPLES && even.len() <= SAMPLES);
        assert!(even.iter().all(on_it), "{even:?}");
        assert!(even.iter().any(|p| p.at[0] > 40.0), "{even:?}");
        assert!(even.iter().any(|p| p.at[1] > 40.0), "{even:?}");
        assert!(closest_pair(&even) > 8.0, "{even:?}");
        let held = all(&ell(), 85.0, Placing::Whole);
        for (x, y) in [
            (0.0, 0.0),
            (60.0, 0.0),
            (60.0, 20.0),
            (20.0, 20.0),
            (20.0, 60.0),
            (0.0, 60.0),
        ] {
            assert!(has(&held, x, y), "no corner {x}, {y}: {held:?}");
        }
        assert!(held.iter().all(on_it), "{held:?}");
        assert!(held.len() > 6 && held.len() <= SAMPLES);
    }

    #[test]
    fn a_larger_face_has_more_and_a_small_one_still_one() {
        // 100 x 20 beside 2 x 2.
        let mut body = rectangle();
        body.points
            .extend([[200.0, 0.0, 0.0], [202.0, 0.0, 0.0], [202.0, 2.0, 0.0]]);
        body.points.push([200.0, 2.0, 0.0]);
        body.triangles.extend([[4, 5, 6], [4, 6, 7]]);
        body.faces.extend([1, 1]);
        let places = all(&body, 202.0, Placing::Even);
        let small = places.iter().filter(|p| p.at[0] > 150.0).count();
        assert_eq!(small, 1);
        assert!(places.len() - small >= FEWEST, "{places:?}");
    }

    #[test]
    fn a_round_face_has_its_arrows_all_round() {
        // A cylinder's side, radius 10 and 30 high, in 24 steps.
        const STEPS: u32 = 24;
        let mut body = GlyphBody {
            face_names: vec![vec!["F1:side0".parse().expect("a face name")]],
            ..GlyphBody::default()
        };
        for k in 0..STEPS {
            let angle = f64::from(k) / f64::from(STEPS) * std::f64::consts::TAU;
            for z in [0.0, 30.0] {
                body.points
                    .push([10.0 * angle.cos(), 10.0 * angle.sin(), z]);
            }
            let next = (k + 1) % STEPS;
            body.triangles.push([2 * k, 2 * next, 2 * next + 1]);
            body.triangles.push([2 * k, 2 * next + 1, 2 * k + 1]);
            body.faces.extend([0, 0]);
        }
        for placing in [Placing::Even, Placing::Whole] {
            let places = all(&body, 41.0, placing);
            assert_eq!(places.len(), SAMPLES);
            for (sx, sy) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                assert!(
                    places
                        .iter()
                        .any(|p| p.at[0] * sx > 0.0 && p.at[1] * sy > 0.0),
                    "{placing:?}: {places:?}"
                );
            }
            // Outward.
            assert!(
                places
                    .iter()
                    .all(|p| p.normal[0] * p.at[0] + p.normal[1] * p.at[1] > 0.0)
            );
            assert!(closest_pair(&places) > 4.0, "{placing:?}: {places:?}");
        }
    }
}
