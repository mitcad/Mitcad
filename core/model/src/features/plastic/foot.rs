// SPDX-License-Identifier: MIT
//! The wall a snap fit's arm stands on (mitcad#6982): how far a curved or
//! leaning wall falls away under the arm's foot, and where its material
//! ends below it.
//!
//! Lines along the arm, a grid of them over the foot, are crossed with the
//! body. From the arm's point outwards each line takes the surface nearest
//! to its neighbour's, so that the wall the arm stands on is followed and
//! neither its far side nor another face below it is. Where the wall ends
//! inside the foot (an edge, or a round wall seen edge-on) its last place
//! is found by halving. The arm's tool then starts below the lowest place,
//! inside the material: how deep it starts does not show in the body, only
//! that it starts deep enough and does not come out below.

use mitcad_vec3::{add, dot, scale, sub};

use crate::kernel::{Kernel, KernelError};

type Vec3 = [f64; 3];

/// Lines across the foot's longer side.
const CELLS: f64 = 12.0;
/// The steepest wall followed from one line to the next: this many times
/// the distance between them. A step deeper than that is a ledge.
const STEEPEST: f64 = 4.0;
/// Halvings where the wall ends between two lines.
const HALVINGS: usize = 10;
/// A place this near the arm's point is on its face, mm.
const NEAR: f64 = 1e-3;

/// A rectangle over a wall: `origin` on the wall, `z` out of its material,
/// `x` and `y` across it (unit vectors at right angles).
#[derive(Debug, Clone, Copy)]
pub(super) struct Patch {
    pub origin: Vec3,
    pub x: Vec3,
    pub y: Vec3,
    pub z: Vec3,
    pub x_range: [f64; 2],
    pub y_range: [f64; 2],
}

/// The wall under a [`Patch`]: distances below its origin against z, mm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Wall {
    /// Where the surface lies lowest; 0 where none of it is below.
    pub sag: f64,
    /// Where the material below the surface ends first, and last.
    pub first_end: f64,
    pub last_end: f64,
}

impl Wall {
    fn add(&mut self, at: Place) {
        self.sag = self.sag.max(0.0 - at.level);
        self.first_end = self.first_end.min(0.0 - at.end);
        self.last_end = self.last_end.max(0.0 - at.end);
    }
}

/// The surface on one line: its height above the patch's origin, and where
/// the material below it ends.
#[derive(Debug, Clone, Copy)]
struct Place {
    level: f64,
    end: f64,
}

/// How far lines run above and below a patch's origin.
#[derive(Debug, Clone, Copy)]
pub(super) struct Reach {
    pub up: f64,
    pub down: f64,
}

/// Each line's crossings ([`Kernel::segments_crossings`]).
type Crossed = Vec<Vec<(f64, bool)>>;

/// The entering crossing of a line nearest to the height `near`, within
/// `limit` of it.
fn surface(crossings: &[(f64, bool)], reach: Reach, near: f64, limit: f64) -> Option<Place> {
    let level = |t: f64| reach.up - t * (reach.up + reach.down);
    let (index, height) = crossings
        .iter()
        .enumerate()
        .filter(|(_, (_, enters))| *enters)
        .map(|(i, (t, _))| (i, level(*t)))
        .min_by(|a, b| (a.1 - near).abs().total_cmp(&(b.1 - near).abs()))?;
    if (height - near).abs() > limit {
        return None;
    }
    let end = crossings[index + 1..]
        .iter()
        .find(|(_, enters)| !enters)
        .map_or(0.0 - reach.down, |(t, _)| level(*t));
    Some(Place { level: height, end })
}

/// Crosses lines, each from its first point to its second, with the body.
type Cross<'a, E> = &'a mut dyn FnMut(&[(Vec3, Vec3)]) -> Result<Crossed, E>;

/// The wall under the patch; None when the patch's origin lies on none.
/// `cross` crosses lines with the body.
pub(super) fn under<E>(
    patch: &Patch,
    reach: Reach,
    cross: Cross<'_, E>,
) -> Result<Option<Wall>, E> {
    let sides = [
        patch.x_range[1] - patch.x_range[0],
        patch.y_range[1] - patch.y_range[0],
    ];
    let step = sides[0].max(sides[1]) / CELLS;
    let count = sides.map(|side| ((side / step - 1e-6).ceil() as usize).max(1));
    let limit = STEEPEST * step;
    let line = |[u, v]: [f64; 2]| {
        let at = add(patch.origin, add(scale(patch.x, u), scale(patch.y, v)));
        (
            add(at, scale(patch.z, reach.up)),
            sub(at, scale(patch.z, reach.down)),
        )
    };
    let node = |k: usize| {
        let i = [k % (count[0] + 1), k / (count[0] + 1)];
        [
            patch.x_range[0] + sides[0] * i[0] as f64 / count[0] as f64,
            patch.y_range[0] + sides[1] * i[1] as f64 / count[1] as f64,
        ]
    };
    let total = (count[0] + 1) * (count[1] + 1);
    let lines: Vec<_> = (0..total).map(|k| line(node(k))).collect();
    let crossed = cross(&lines)?;
    let crossings = |k: usize| crossed.get(k).map_or(&[][..], Vec::as_slice);

    // The first line on the wall, from the arm's point outwards.
    let mut nearest: Vec<usize> = (0..total).collect();
    let away = |k: usize| node(k)[0].hypot(node(k)[1]);
    nearest.sort_by(|a, b| away(*a).total_cmp(&away(*b)));
    let Some((first, place)) = nearest.iter().find_map(|&k| {
        let limit = limit.min(NEAR + STEEPEST * away(k));
        surface(crossings(k), reach, 0.0, limit).map(|at| (k, at))
    }) else {
        return Ok(None);
    };
    let mut places: Vec<Option<Place>> = vec![None; total];
    places[first] = Some(place);
    let mut wall = Wall {
        sag: 0.0,
        first_end: f64::INFINITY,
        last_end: 0.0,
    };
    wall.add(place);
    let beside = |k: usize| {
        let (i, j) = (k % (count[0] + 1), k / (count[0] + 1));
        [
            (i > 0).then(|| k - 1),
            (i < count[0]).then(|| k + 1),
            (j > 0).then(|| k - count[0] - 1),
            (j < count[1]).then(|| k + count[0] + 1),
        ]
    };
    let mut open = std::collections::VecDeque::from([(first, place)]);
    while let Some((k, at)) = open.pop_front() {
        for next in beside(k).into_iter().flatten() {
            if places[next].is_some() {
                continue;
            }
            if let Some(found) = surface(crossings(next), reach, at.level, limit) {
                places[next] = Some(found);
                wall.add(found);
                open.push_back((next, found));
            }
        }
    }

    // Where the wall ends between two lines.
    struct End {
        on: [f64; 2],
        off: [f64; 2],
        at: Place,
    }
    let mut ends: Vec<End> = Vec::new();
    for (k, place) in places.iter().enumerate() {
        let Some(at) = *place else {
            continue;
        };
        for next in beside(k).into_iter().flatten() {
            if places[next].is_none() {
                ends.push(End {
                    on: node(k),
                    off: node(next),
                    at,
                });
            }
        }
    }
    if ends.is_empty() {
        return Ok(Some(wall));
    }
    for _ in 0..HALVINGS {
        let middles: Vec<[f64; 2]> = ends
            .iter()
            .map(|e| [(e.on[0] + e.off[0]) / 2.0, (e.on[1] + e.off[1]) / 2.0])
            .collect();
        let lines: Vec<_> = middles.iter().map(|m| line(*m)).collect();
        let crossed = cross(&lines)?;
        for ((end, middle), crossings) in ends.iter_mut().zip(middles).zip(&crossed) {
            match surface(crossings, reach, end.at.level, limit) {
                Some(found) => {
                    end.on = middle;
                    end.at = found;
                    wall.add(found);
                }
                None => end.off = middle,
            }
        }
    }
    Ok(Some(wall))
}

/// How far lines from `origin` along and against `z` run to pass the body;
/// None for a body without a box.
fn reach_of<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    origin: Vec3,
    z: Vec3,
) -> Result<Option<Reach>, KernelError> {
    let Some(bounds) = kernel.bounding_box(shape)? else {
        return Ok(None);
    };
    let (mut up, mut down) = (0.0_f64, 0.0_f64);
    for corner in bounds.corners() {
        let height = dot(sub(corner, origin), z);
        up = up.max(height);
        down = down.max(0.0 - height);
    }
    Ok(Some(Reach {
        up: up + 1.0,
        down: down + 1.0,
    }))
}

/// The wall of the body under the patch ([`under`]).
pub(super) fn wall_under<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    patch: &Patch,
) -> Result<Option<Wall>, KernelError> {
    let Some(reach) = reach_of(kernel, shape, patch.origin, patch.z)? else {
        return Ok(None);
    };
    under(patch, reach, &mut |lines| {
        kernel.segments_crossings(shape, lines)
    })
}

/// How thick the wall is at `origin` on its face, against `z` (out of the
/// face): where the material below it ends first; None when it does not.
pub(super) fn thickness<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    origin: Vec3,
    z: Vec3,
) -> Result<Option<f64>, KernelError> {
    let Some(reach) = reach_of(kernel, shape, origin, z)? else {
        return Ok(None);
    };
    let crossings = kernel.segment_crossings(
        shape,
        add(origin, scale(z, reach.up)),
        sub(origin, scale(z, reach.down)),
    )?;
    Ok(crossings
        .iter()
        .filter(|(_, enters)| !enters)
        .map(|(t, _)| t * (reach.up + reach.down) - reach.up)
        .find(|depth| *depth > NEAR))
}

#[cfg(test)]
mod tests {
    use super::*;

    const REACH: Reach = Reach {
        up: 50.0,
        down: 50.0,
    };

    /// A foot `t` thick and `w` wide on the top of what `solid` says: the
    /// spans of material (from, to; heights) of the line at (x, y).
    fn measured(t: f64, w: f64, solid: &dyn Fn(f64, f64) -> Vec<(f64, f64)>) -> Option<Wall> {
        let patch = Patch {
            origin: [0.0; 3],
            x: [1.0, 0.0, 0.0],
            y: [0.0, 1.0, 0.0],
            z: [0.0, 0.0, 1.0],
            x_range: [-t, 0.0],
            y_range: [-w / 2.0, w / 2.0],
        };
        under::<()>(&patch, REACH, &mut |lines| {
            Ok(lines
                .iter()
                .map(|(from, to)| {
                    assert!((from[2] - 50.0).abs() < 1e-9 && (to[2] + 50.0).abs() < 1e-9);
                    let mut spans = solid(from[0], from[1]);
                    spans.sort_by(|a, b| b.1.total_cmp(&a.1));
                    spans
                        .iter()
                        .flat_map(|(low, high)| {
                            [((50.0 - high) / 100.0, true), ((50.0 - low) / 100.0, false)]
                        })
                        .collect()
                })
                .collect())
        })
        .unwrap()
    }

    /// A tube along x, its top at height 0.
    fn tube(outer: f64, inner: f64) -> impl Fn(f64, f64) -> Vec<(f64, f64)> {
        move |_, y| {
            if y.abs() >= outer {
                return Vec::new();
            }
            let o = (outer * outer - y * y).sqrt();
            if y.abs() >= inner {
                return vec![(-outer - o, -outer + o)];
            }
            let i = (inner * inner - y * y).sqrt();
            vec![(-outer + i, -outer + o), (-outer - o, -outer - i)]
        }
    }

    #[test]
    fn a_round_wall_falls_away_to_the_foots_edges() {
        let wall = measured(1.5, 6.0, &tube(20.0, 18.0)).unwrap();
        assert!(
            (wall.sag - (20.0 - 391.0_f64.sqrt())).abs() < 1e-9,
            "{wall:?}"
        );
        // The tube's inner wall is highest under the arm's middle.
        assert!((wall.first_end - 2.0).abs() < 1e-9, "{wall:?}");
        assert!((wall.last_end - (20.0 - 315.0_f64.sqrt())).abs() < 1e-9);
    }

    #[test]
    fn a_flat_wall_does_not_fall_away_and_a_ledge_below_is_not_the_wall() {
        // A 2 mm plate whose edge lies inside the foot, a floor 30 below it.
        let wall = measured(1.5, 6.0, &|_, y| {
            let mut spans = vec![(-40.0, -30.0)];
            if y <= 1.3 {
                spans.push((-2.0, 0.0));
            }
            spans
        })
        .unwrap();
        assert!(wall.sag.abs() < 1e-9 && (wall.first_end - 2.0).abs() < 1e-9);
        assert!((wall.last_end - 2.0).abs() < 1e-9, "{wall:?}");
    }

    #[test]
    fn a_foot_wider_than_a_round_pin_is_followed_to_the_pins_sides() {
        // Seen edge-on the pin has no material left below its surface.
        let wall = measured(1.5, 10.0, &tube(3.0, 0.0)).unwrap();
        assert!((wall.sag - 3.0).abs() < 0.2, "{wall:?}");
        assert!(wall.first_end - wall.sag < 0.4, "{wall:?}");
    }

    #[test]
    fn a_hollow_wall_rises_and_a_point_off_the_wall_has_none() {
        // The inside of a tube of radius 20: the wall rises to both sides.
        let hollow = |_: f64, y: f64| {
            let inner = (400.0 - y * y).sqrt();
            let outer = (484.0 - y * y).sqrt();
            vec![(20.0 - outer, 20.0 - inner)]
        };
        let wall = measured(1.5, 6.0, &hollow).unwrap();
        assert!(wall.sag.abs() < 1e-9, "{wall:?}");
        assert_eq!(measured(1.5, 6.0, &|_, _| vec![(-40.0, -30.0)]), None);
    }
}
