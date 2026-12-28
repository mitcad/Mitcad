// SPDX-License-Identifier: MIT
//! How much two bodies overlap, how deep and where (mitcad#7242): what an
//! accepted overlap keeps of the moment it was accepted, and when a later
//! overlap of the same bodies is more than what was accepted.
//!
//! The place is kept twice, in the coordinates of each body: a component
//! that moves takes its bodies' coordinates along, so two parts moved
//! together overlap where they did, and a pin moved to another hole does
//! not. It is the box of each separate piece of the overlap. An overlap that
//! has become smaller lies inside the pieces it had, so it stays where it
//! was; one whose piece has its middle outside every piece accepted is at
//! another place. Only a deeper one that still covers the middle of the
//! piece accepted may have its own as far outside as it may be deeper: a
//! wide limit of the depth is no leave to be somewhere else.

use serde::{Deserialize, Serialize};

use crate::datum::Vec3;

/// How much larger than accepted an overlap may be, percent of its volume.
pub const DEFAULT_VOLUME_GROWTH: f64 = 10.0;
/// How much deeper than accepted an overlap may be, mm.
pub const DEFAULT_DEPTH_GROWTH: f64 = 0.01;
/// Two overlaps this close are the same: mm, and as a part of a volume.
const SAME: f64 = 1e-6;
/// The most pieces kept one by one; an overlap of more is kept as one box.
const MOST_PIECES: usize = 64;

/// How far an accepted overlap may grow before it is told again.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OverlapLimits {
    /// Percent of the accepted volume.
    pub volume: f64,
    /// Millimetres past the accepted depth.
    pub depth: f64,
}

impl Default for OverlapLimits {
    fn default() -> Self {
        Self {
            volume: DEFAULT_VOLUME_GROWTH,
            depth: DEFAULT_DEPTH_GROWTH,
        }
    }
}

impl OverlapLimits {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Why the limits cannot be kept, if they cannot.
    pub fn check(&self) -> Result<(), String> {
        let holds = |value: f64| value.is_finite() && value >= 0.0;
        if !holds(self.volume) {
            return Err("the limit of the volume must be zero or more percent".to_owned());
        }
        if !holds(self.depth) {
            return Err("the limit of the depth must be zero or more mm".to_owned());
        }
        Ok(())
    }
}

/// The box of one separate piece of an overlap.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OverlapPiece {
    pub min: Vec3,
    pub max: Vec3,
}

impl OverlapPiece {
    fn middle(&self) -> Vec3 {
        std::array::from_fn(|i| (self.min[i] + self.max[i]) / 2.0)
    }

    fn holds(&self, point: Vec3, room: f64) -> bool {
        (0..3).all(|i| point[i] >= self.min[i] - room && point[i] <= self.max[i] + room)
    }

    fn is_box(&self) -> bool {
        (0..3).all(|i| {
            self.min[i].is_finite() && self.max[i].is_finite() && self.min[i] <= self.max[i]
        })
    }
}

/// An overlap of two bodies as it was measured.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OverlapExtent {
    /// mm³, what matching threads share by design left out.
    pub volume: f64,
    /// The greatest distance one body goes into the other, mm.
    pub depth: f64,
    /// Its pieces in the first body's coordinates and in the second's.
    pub places: [Vec<OverlapPiece>; 2],
}

/// In what an overlap is more than the one accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Growth {
    Volume,
    Depth,
    Place,
}

/// Whether every piece of `now` lies where one of `accepted` does, of an
/// overlap that may be `deeper` mm deeper.
fn same_place(accepted: &[OverlapPiece], now: &[OverlapPiece], deeper: f64) -> bool {
    let near = deeper.min(DEFAULT_DEPTH_GROWTH) + SAME;
    now.iter().all(|piece| {
        let middle = piece.middle();
        accepted.iter().any(|known| {
            known.holds(middle, near)
                || (known.holds(middle, deeper + SAME) && piece.holds(known.middle(), near))
        })
    })
}

impl OverlapExtent {
    /// The same overlap with its bodies the other way round.
    pub fn swapped(&self) -> Self {
        let [first, second] = &self.places;
        Self {
            volume: self.volume,
            depth: self.depth,
            places: [second.clone(), first.clone()],
        }
    }

    /// Both at once, of the same bodies in the same order: the larger
    /// volume and depth, and the places of both.
    pub fn joined(&self, other: &Self) -> Self {
        let place = |side: usize| {
            let mut pieces = self.places[side].clone();
            for piece in &other.places[side] {
                if !pieces.contains(piece) {
                    pieces.push(*piece);
                }
            }
            pieces
        };
        Self {
            volume: self.volume.max(other.volume),
            depth: self.depth.max(other.depth),
            places: [place(0), place(1)],
        }
    }

    /// Its place on the body `side` (0 or 1) after what `to` does to that
    /// body's coordinates: the box of each piece's box.
    pub fn move_place(&mut self, side: usize, to: impl Fn(Vec3) -> Vec3) {
        for piece in &mut self.places[side] {
            let corners = (0..8usize).map(|corner| {
                to(std::array::from_fn(|i| {
                    if (corner >> i) & 1 == 1 {
                        piece.max[i]
                    } else {
                        piece.min[i]
                    }
                }))
            });
            let mut moved = OverlapPiece {
                min: [f64::INFINITY; 3],
                max: [f64::NEG_INFINITY; 3],
            };
            for corner in corners {
                moved.min = std::array::from_fn(|i| moved.min[i].min(corner[i]));
                moved.max = std::array::from_fn(|i| moved.max[i].max(corner[i]));
            }
            *piece = moved;
        }
    }

    /// As a design keeps it: values to a millionth, and one box for an
    /// overlap of very many pieces.
    pub fn kept(&self) -> Self {
        let round = |value: f64| (value * 1e6).round() / 1e6;
        let place = |pieces: &[OverlapPiece]| -> Vec<OverlapPiece> {
            let rounded = pieces.iter().map(|piece| OverlapPiece {
                min: piece.min.map(round),
                max: piece.max.map(round),
            });
            if pieces.len() <= MOST_PIECES {
                return rounded.collect();
            }
            rounded
                .reduce(|a, b| OverlapPiece {
                    min: std::array::from_fn(|i| a.min[i].min(b.min[i])),
                    max: std::array::from_fn(|i| a.max[i].max(b.max[i])),
                })
                .into_iter()
                .collect()
        };
        Self {
            volume: round(self.volume),
            depth: round(self.depth),
            places: [place(&self.places[0]), place(&self.places[1])],
        }
    }

    /// Why it cannot be an accepted overlap, if it cannot.
    pub fn check(&self) -> Result<(), String> {
        if !(self.volume.is_finite() && self.volume > 0.0) {
            return Err("an accepted overlap needs a volume".to_owned());
        }
        if !(self.depth.is_finite() && self.depth >= 0.0) {
            return Err("an accepted overlap needs a depth of zero or more".to_owned());
        }
        if self
            .places
            .iter()
            .any(|pieces| pieces.is_empty() || !pieces.iter().all(OverlapPiece::is_box))
        {
            return Err("an accepted overlap needs its place on both bodies".to_owned());
        }
        Ok(())
    }

    /// In what `now` is more than this accepted overlap by `limits`; empty
    /// when it is accepted still. `on_both`: it must be where it was on both
    /// bodies (one placement of each); else on either of them is enough, as
    /// pins that go into different holes of one plate all have their overlap
    /// at one place of the pin.
    pub fn growth(&self, now: &Self, limits: &OverlapLimits, on_both: bool) -> Vec<Growth> {
        let mut growth = Vec::new();
        let most = self.volume * (1.0 + limits.volume / 100.0);
        if now.volume > most + SAME * self.volume.max(1.0) {
            growth.push(Growth::Volume);
        }
        if now.depth > self.depth + limits.depth + SAME {
            growth.push(Growth::Depth);
        }
        let mut same = (0..2).map(|i| same_place(&self.places[i], &now.places[i], limits.depth));
        let there = if on_both {
            same.all(|same| same)
        } else {
            same.any(|same| same)
        };
        if !there {
            growth.push(Growth::Place);
        }
        growth
    }
}

/// A part of the boundary of an overlap still to be looked at: a triangle
/// and how far its corners are from its middle.
struct Patch {
    corners: [Vec3; 3],
    most: f64,
}

fn middle(points: &[Vec3; 3]) -> Vec3 {
    std::array::from_fn(|i| (points[0][i] + points[1][i] + points[2][i]) / 3.0)
}

fn reach(points: &[Vec3; 3]) -> f64 {
    let at = middle(points);
    points
        .iter()
        .map(|p| mitcad_vec3::distance(*p, at))
        .fold(0.0, f64::max)
}

fn quarters([a, b, c]: &[Vec3; 3]) -> [[Vec3; 3]; 4] {
    let half = |p: &Vec3, q: &Vec3| -> Vec3 { std::array::from_fn(|i| (p[i] + q[i]) / 2.0) };
    let (ab, bc, ca) = (half(a, b), half(b, c), half(c, a));
    [[*a, ab, ca], [ab, *b, bc], [ca, bc, *c], [ab, bc, ca]]
}

/// The greatest depth is looked for until no part of the boundary can be
/// deeper by more than this, mm...
const DEPTH_FOUND: f64 = 1e-3;
/// ... or this many points have been measured.
const MOST_POINTS: usize = 1500;

/// At most [`MOST_POINTS`] of `items`, as many from each part of the list.
fn spread<T>(items: Vec<T>) -> Vec<T> {
    let step = items.len().div_ceil(MOST_POINTS).max(1);
    items.into_iter().step_by(step).collect()
}

/// The greatest depth over the boundary `triangles` of an overlap, `off` mm
/// at most from its faces: at each point the distance from the boundary of
/// the body whose face it is not on, the larger of the two `distances` gives
/// for it, less the smaller, how far the triangle is from the face itself.
/// A point on neither body's boundary (where threads were cut off the
/// overlap) does not count. The distances change by no more than the way
/// between two points, so a triangle whose middle is less deep than the
/// deepest point found by more than its size is done with; the others are
/// quartered, the most promising first. Also gives where that is, from which
/// the caller finds the point of the face itself; none without a point.
pub fn deepest<E>(
    triangles: impl IntoIterator<Item = [Vec3; 3]>,
    off: f64,
    mut distances: impl FnMut(&[Vec3]) -> Result<Vec<[f64; 2]>, E>,
) -> Result<(f64, Option<Vec3>), E> {
    let mut patches: Vec<Patch> = triangles
        .into_iter()
        .map(|corners| Patch {
            corners,
            most: f64::INFINITY,
        })
        .collect();
    // The triangles' corners and the middles of their sides first: the
    // deepest places of flat faces, and points of the face itself on
    // cylinders and cones, whose straight lines are sides.
    let mut corners: Vec<Vec3> = patches
        .iter()
        .flat_map(|patch| {
            let [a, b, c] = patch.corners;
            let [_, [ab, _, bc], [ca, ..], _] = quarters(&patch.corners);
            [a, b, c, ab, bc, ca]
        })
        .collect();
    corners.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    corners.dedup();
    let corners = spread(corners);
    patches = spread(patches);
    let mut best = 0.0;
    let mut place = None;
    let mut look = |points: &[Vec3], found: &[[f64; 2]], best: &mut f64| {
        for (point, [a, b]) in points.iter().zip(found) {
            if a.min(*b) <= off + DEPTH_FOUND && (a - b).abs() > *best {
                *best = (a - b).abs();
                place = Some(*point);
            }
        }
    };
    look(&corners, &distances(&corners)?, &mut best);
    let mut left = MOST_POINTS;
    while !patches.is_empty() && left > 0 {
        patches.sort_by(|a, b| b.most.total_cmp(&a.most));
        patches.truncate(left);
        left -= patches.len();
        let middles: Vec<Vec3> = patches.iter().map(|p| middle(&p.corners)).collect();
        let found = distances(&middles)?;
        look(&middles, &found, &mut best);
        patches = patches
            .into_iter()
            .zip(found)
            .filter_map(|(patch, [a, b])| {
                let size = reach(&patch.corners);
                let most = a.max(b) + size;
                // Nothing on it lies on a body's boundary, or is deeper.
                let done = a.min(b) > off + DEPTH_FOUND + size || most <= best + DEPTH_FOUND;
                (!done).then_some((patch.corners, most))
            })
            .flat_map(|(corners, most)| quarters(&corners).map(|corners| Patch { corners, most }))
            .collect();
    }
    Ok((best, place))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(min: Vec3, max: Vec3) -> OverlapPiece {
        OverlapPiece { min, max }
    }

    fn extent(volume: f64, depth: f64, at: f64) -> OverlapExtent {
        let place = vec![piece([at, 0.0, 0.0], [at + 2.0, 2.0, 2.0])];
        OverlapExtent {
            volume,
            depth,
            places: [place.clone(), place],
        }
    }

    const NOTHING: [Growth; 0] = [];

    const LIMITS: OverlapLimits = OverlapLimits {
        volume: DEFAULT_VOLUME_GROWTH,
        depth: DEFAULT_DEPTH_GROWTH,
    };

    #[test]
    fn an_overlap_up_to_its_limits_is_accepted_and_one_past_them_has_grown() {
        let accepted = extent(100.0, 0.05, 0.0);
        let growth = |now: OverlapExtent| accepted.growth(&now, &LIMITS, true);
        assert_eq!(growth(accepted.clone()), NOTHING);
        // Smaller, less deep.
        assert_eq!(growth(extent(1.0, 0.001, 0.0)), NOTHING);
        // At the limits.
        assert_eq!(growth(extent(110.0, 0.06, 0.0)), NOTHING);
        assert_eq!(growth(extent(110.01, 0.06, 0.0)), [Growth::Volume]);
        assert_eq!(growth(extent(110.0, 0.0601, 0.0)), [Growth::Depth]);
        assert_eq!(
            growth(extent(200.0, 0.2, 0.0)),
            [Growth::Volume, Growth::Depth]
        );
        // A limit of its own.
        let wide = OverlapLimits {
            volume: 120.0,
            depth: 0.5,
        };
        assert_eq!(
            accepted.growth(&extent(200.0, 0.2, 0.0), &wide, true),
            NOTHING
        );
    }

    #[test]
    fn an_overlap_at_another_place_has_grown() {
        let accepted = extent(100.0, 0.05, 0.0);
        // Its middle inside the piece accepted, and past it.
        assert_eq!(
            accepted.growth(&extent(50.0, 0.05, 0.9), &LIMITS, true),
            NOTHING
        );
        let past = extent(50.0, 0.05, 1.1);
        assert_eq!(accepted.growth(&past, &LIMITS, true), [Growth::Place]);
        // Elsewhere on one of the bodies only.
        let one = OverlapExtent {
            places: [accepted.places[0].clone(), past.places[1].clone()],
            ..past.clone()
        };
        assert_eq!(accepted.growth(&one, &LIMITS, true), [Growth::Place]);
        assert_eq!(accepted.growth(&one, &LIMITS, false), NOTHING);
        assert_eq!(accepted.growth(&past, &LIMITS, false), [Growth::Place]);
        // A second piece somewhere else beside the one accepted.
        let mut two = accepted.clone();
        for place in &mut two.places {
            place.push(piece([9.0, 0.0, 0.0], [10.0, 1.0, 1.0]));
        }
        assert_eq!(accepted.growth(&two, &LIMITS, true), [Growth::Place]);
        // And one of the two gone again.
        assert_eq!(two.growth(&accepted, &LIMITS, true), NOTHING);
    }

    #[test]
    fn a_wide_limit_of_the_depth_is_no_leave_to_be_elsewhere() {
        let wide = OverlapLimits {
            volume: 100_000.0,
            depth: 10.0,
        };
        let accepted = extent(100.0, 0.05, 0.0);
        for at in [1.1, 5.0, 10.0] {
            let now = extent(100.0, 4.0, at);
            assert_eq!(accepted.growth(&now, &wide, true), [Growth::Place], "{at}");
            assert_eq!(accepted.growth(&now, &wide, false), [Growth::Place], "{at}");
        }
        // A thin overlap that has become deeper has its middle outside what
        // was accepted, but covers it still.
        let thin = |deep: f64| {
            let place = vec![piece([0.0; 3], [2.0, 2.0, deep])];
            OverlapExtent {
                volume: 4.0 * deep,
                depth: deep,
                places: [place.clone(), place],
            }
        };
        assert_eq!(thin(0.05).growth(&thin(1.0), &wide, true), NOTHING);
    }

    #[test]
    fn what_is_kept_is_rounded_and_many_pieces_are_one_box() {
        let mut many = extent(1.0 / 3.0, 0.1, 0.0);
        many.places[0] = (0..100)
            .map(|i| {
                let x = f64::from(i);
                piece([x, 0.0, 0.0], [x + 0.5, 1.0, 1.0])
            })
            .collect();
        let kept = many.kept();
        assert_eq!(kept.volume, 0.333333);
        assert_eq!(kept.places[0], [piece([0.0; 3], [99.5, 1.0, 1.0])]);
        assert_eq!(kept.places[1].len(), 1);
        assert_eq!(kept.growth(&many, &LIMITS, true), NOTHING);
        assert_eq!(kept.check(), Ok(()));
        assert!(extent(0.0, 0.1, 0.0).check().is_err());
        assert!(extent(1.0, f64::NAN, 0.0).check().is_err());
        let limits = OverlapLimits {
            volume: -1.0,
            depth: 0.0,
        };
        assert!(limits.check().is_err());
    }

    /// The distance of a point inside or outside a box from its faces.
    fn from_box(p: Vec3, min: Vec3, max: Vec3) -> f64 {
        let outside: f64 = (0..3)
            .map(|i| (min[i] - p[i]).max(p[i] - max[i]).max(0.0).powi(2))
            .sum::<f64>()
            .sqrt();
        if outside > 0.0 {
            return outside;
        }
        (0..3)
            .map(|i| (p[i] - min[i]).min(max[i] - p[i]))
            .fold(f64::INFINITY, f64::min)
    }

    #[test]
    fn the_deepest_point_of_a_flat_face_is_found_between_its_corners() {
        // A post 4 wide goes 3 into a plate 10 thick: its end face's corners
        // and its middle are 3 deep, and the plate's top is 2 from the
        // post's sides at the post's middle.
        let post = ([-2.0, -2.0, 7.0], [2.0, 2.0, 20.0]);
        let plate = ([-50.0, -50.0, 0.0], [50.0, 50.0, 10.0]);
        let end = [
            [[-2.0, -2.0, 7.0], [2.0, -2.0, 7.0], [2.0, 2.0, 7.0]],
            [[-2.0, -2.0, 7.0], [2.0, 2.0, 7.0], [-2.0, 2.0, 7.0]],
        ];
        let top = end.map(|t| t.map(|p| [p[0], p[1], 10.0]));
        let measured = |triangles: Vec<[Vec3; 3]>| {
            deepest(triangles, 0.0, |points: &[Vec3]| {
                Ok::<_, ()>(
                    points
                        .iter()
                        .map(|p| [from_box(*p, post.0, post.1), from_box(*p, plate.0, plate.1)])
                        .collect(),
                )
            })
            .unwrap()
        };
        let (depth, place) = measured([end, top].concat());
        assert!((depth - 3.0).abs() < 2e-3, "{depth}");
        assert!((place.unwrap()[2] - 7.0).abs() < 1e-9);
        // The plate's top alone: its corners are on the post's sides.
        let (depth, place) = measured(top.to_vec());
        assert!((depth - 2.0).abs() < 2e-3, "{depth}");
        assert!(place.unwrap()[0].abs() < 1e-2);
        // A cut through the overlap that is on neither body.
        let cut = end.map(|t| t.map(|p| [p[0] * 0.5, p[1] * 0.5, 8.5]));
        assert_eq!(measured(cut.to_vec()), (0.0, None));
    }
}
