// SPDX-License-Identifier: MIT
//! Cuts along an open profile (mitcad#6526): the file takes away everything
//! on one side of the profile's lines, however far it reaches, and its
//! sketch keeps those lines alone. MitCad's sketch on a face closes such
//! lines with the face's outline, which is the same area while the walls of
//! the body cut stand on that outline. A body that is cut alone need not:
//! the outline is another body's *(NIST's FTC 7: a pad that widens by
//! 2 degrees on its way up, cut along two lines in the plane of the plate it
//! stands on. The face there ends where the pad's foot does, so the cut left
//! a sliver up to 0.6 mm wide beside each new wall)*.
//!
//! Such a profile is written closed: its two ends run on along their lines
//! to a square round everything the part has, and along that square on the
//! side the cut emptied. Nothing of the cut's result depends on the square.
//!
//! The side is read, not chosen: a wall's name on the stored bodies ends in
//! the segment id of the line it was made from ([`super::made_faces`]), and
//! a cut's wall faces the space the cut emptied. A later draft turns the
//! wall about its line and leaves both as they are.
//!
//! Lengths are in metres.

use super::faces::{StoredFace, V, dot};
use super::sketch::{Curve, Frame, Point, Sketch};

type P2 = (f64, f64);

/// How near points and curves of a sketch are the same.
const TOLERANCE: f64 = 1e-6;
/// How far from square to its line (the cosine) a wall may stand.
const SQUARE: f64 = 1e-4;
/// How much farther than anything of the part the square lies.
const BEYOND: f64 = 2.0;

/// An open profile closed on the side its cut emptied.
#[derive(Debug, Clone, PartialEq)]
pub struct Closed {
    /// The sketch with the closing lines after its own curves. Drawn lines
    /// along the profile that are no segment of it are construction
    /// geometry.
    pub sketch: Sketch,
    /// The curves of the closed profile, the file's and the closing ones.
    pub profile: Vec<usize>,
}

fn minus(a: P2, b: P2) -> P2 {
    (a.0 - b.0, a.1 - b.1)
}

fn cross(a: P2, b: P2) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

fn near(a: P2, b: P2) -> bool {
    (a.0 - b.0).hypot(a.1 - b.1) < TOLERANCE
}

/// The unit vector from `a` to `b`; None for one point.
fn way(a: P2, b: P2) -> Option<P2> {
    let d = minus(b, a);
    let size = d.0.hypot(d.1);
    (size > TOLERANCE).then(|| (d.0 / size, d.1 / size))
}

/// Whether `q` lies on the segment `ab`.
fn on_segment(q: P2, (a, b): (P2, P2)) -> bool {
    let d = minus(b, a);
    let len2 = d.0 * d.0 + d.1 * d.1;
    let w = minus(q, a);
    let t = if len2 > 0.0 {
        ((w.0 * d.0 + w.1 * d.1) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    near(q, (a.0 + t * d.0, a.1 + t * d.1))
}

/// Whether two segments cross or touch.
fn meet(u: (P2, P2), v: (P2, P2)) -> bool {
    if on_segment(u.0, v) || on_segment(u.1, v) || on_segment(v.0, u) || on_segment(v.1, u) {
        return true;
    }
    let side = |s: (P2, P2), q: P2| cross(minus(s.1, s.0), minus(q, s.0)) > 0.0;
    side(u, v.0) != side(u, v.1) && side(v, u.0) != side(v, u.1)
}

/// The profile's lines as one open chain: its corners in order (point
/// numbers of the sketch) and the curve between each two. None where they
/// are no such chain.
fn chain(s: &Sketch, lines: &[usize]) -> Option<(Vec<usize>, Vec<usize>)> {
    let at = |p: usize| s.points.get(p).map(|q| (q.x, q.y));
    let mut left: Vec<(usize, usize, usize)> = Vec::new();
    for &k in lines {
        let &Curve::Line { start, end } = s.curves.get(k)? else {
            return None;
        };
        way(at(start)?, at(end)?)?;
        left.push((k, start, end));
    }
    let same = |p: usize, q: usize| at(p).zip(at(q)).is_some_and(|(a, b)| near(a, b));
    let uses = |p: usize| {
        left.iter()
            .flat_map(|&(_, a, b)| [a, b])
            .filter(|&q| same(p, q))
            .count()
    };
    let ends: Vec<usize> = left
        .iter()
        .flat_map(|&(_, a, b)| [a, b])
        .filter(|&p| uses(p) == 1)
        .collect();
    let &[first, _] = ends.as_slice() else {
        return None;
    };
    let (mut corners, mut curves) = (vec![first], Vec::new());
    while !left.is_empty() {
        let last = *corners.last()?;
        let mut next = left
            .iter()
            .enumerate()
            .filter(|(_, (_, a, b))| same(*a, last) || same(*b, last))
            .map(|(i, _)| i);
        let (i, None) = (next.next()?, next.next()) else {
            return None;
        };
        let (k, a, b) = left.remove(i);
        corners.push(if same(a, last) { b } else { a });
        curves.push(k);
    }
    Some((corners, curves))
}

/// Whether the cut `feature` emptied the left of the chain, as its walls on
/// the stored bodies face. None where none is stored, or they disagree.
fn emptied_left(
    s: &Sketch,
    frame: &Frame,
    points: &[P2],
    curves: &[usize],
    faces: &[StoredFace],
    feature: u32,
) -> Option<bool> {
    let mut found = None;
    for (k, ends) in curves.iter().zip(points.windows(2)) {
        let along = way(ends[0], ends[1])?;
        let ids = s.segment_ids.get(*k)?;
        for face in faces {
            let Some((_, normal)) = face.plane else {
                continue;
            };
            let named = face.ids.iter().any(|n| {
                n.len() == 5
                    && n[1] == i64::from(feature)
                    && n[3] == 0
                    && u32::try_from(n[4]).is_ok_and(|id| id != 0 && ids.contains(&id))
            });
            if !named {
                continue;
            }
            // The wall's normal in the sketch, square to its line.
            let normal = (dot(normal, frame.axis(0)), dot(normal, frame.axis(1)));
            let normal = way((0.0, 0.0), normal)?;
            if (normal.0 * along.0 + normal.1 * along.1).abs() > SQUARE {
                return None;
            }
            let left = cross(along, normal) > 0.0;
            if found.is_some_and(|f| f != left) {
                return None;
            }
            found = Some(left);
        }
    }
    found
}

/// A square's outline by its middle and half its side, a point of it by a
/// number from 0 to 8: twice a corner's, counter-clockwise from the lower
/// left one.
struct Square {
    middle: P2,
    half: f64,
}

impl Square {
    /// Where the ray from `p` inside it along the unit vector `d` leaves it.
    fn leaves(&self, p: P2, d: P2) -> P2 {
        let one = |p: f64, m: f64, d: f64| {
            if d == 0.0 {
                f64::INFINITY
            } else {
                (m + self.half * d.signum() - p) / d
            }
        };
        let t = one(p.0, self.middle.0, d.0).min(one(p.1, self.middle.1, d.1));
        (p.0 + t * d.0, p.1 + t * d.1)
    }

    fn place(&self, p: P2) -> f64 {
        let x = (p.0 - self.middle.0) / self.half;
        let y = (p.1 - self.middle.1) / self.half;
        if y.abs() >= x.abs() {
            if y < 0.0 { 1.0 + x } else { 5.0 - x }
        } else if x > 0.0 {
            3.0 + y
        } else {
            7.0 - y
        }
    }

    /// Its corners counter-clockwise on the way from `from` to `to`.
    fn corners(&self, from: P2, to: P2) -> Vec<P2> {
        let (from, mut to) = (self.place(from), self.place(to));
        if to <= from {
            to += 8.0;
        }
        (0..8u32)
            .filter(|&k| {
                let c = 2.0 * f64::from(k);
                c > from + 1e-9 && c < to - 1e-9
            })
            .map(|k| {
                let (x, y) = match k % 4 {
                    0 => (-1.0, -1.0),
                    1 => (1.0, -1.0),
                    2 => (1.0, 1.0),
                    _ => (-1.0, 1.0),
                };
                (self.middle.0 + self.half * x, self.middle.1 + self.half * y)
            })
            .collect()
    }
}

/// The profile of the cut `feature` closed on the side it emptied (see the
/// module's description), where its sketch's segments are one open chain of
/// lines; `extent` are points round everything the part has. None where it
/// is no such profile, or the stored bodies do not tell the side.
pub fn closed(
    s: &Sketch,
    frame: &Frame,
    faces: &[StoredFace],
    feature: u32,
    extent: impl IntoIterator<Item = V>,
) -> Option<Closed> {
    let drawn = |k: usize| s.construction.get(k) != Some(&true);
    let segment = |k: usize| {
        s.segment_ids
            .get(k)
            .is_some_and(|ids| ids.iter().any(|&id| id != 0))
    };
    let (own, aids): (Vec<usize>, Vec<usize>) = (0..s.curves.len())
        .filter(|&k| drawn(k))
        .partition(|&k| segment(k));
    let (corners, curves) = chain(s, &own)?;
    let at = |p: usize| s.points.get(p).map(|q| (q.x, q.y));
    let points: Vec<P2> = corners.iter().map(|&p| at(p)).collect::<Option<_>>()?;
    let sides: Vec<(P2, P2)> = points.windows(2).map(|w| (w[0], w[1])).collect();
    // Lines that are no segment of the profile only where they lie along it.
    for &k in &aids {
        let Curve::Line { start, end } = s.curves[k] else {
            return None;
        };
        let (a, b) = (at(start)?, at(end)?);
        let middle = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        if ![a, middle, b]
            .iter()
            .all(|&q| sides.iter().any(|&side| on_segment(q, side)))
        {
            return None;
        }
    }
    let left = emptied_left(s, frame, &points, &curves, faces, feature)?;

    // The square round everything, about the profile's first point.
    let middle = points[0];
    let reach = extent
        .into_iter()
        .map(|p| {
            let w: V = std::array::from_fn(|i| p[i] - frame.origin[i]);
            (dot(w, frame.axis(0)), dot(w, frame.axis(1)))
        })
        .chain(points.iter().copied())
        .map(|p| minus(p, middle))
        .map(|d| d.0.abs().max(d.1.abs()))
        .filter(|d| d.is_finite())
        .fold(0.0, f64::max);
    let square = Square {
        middle,
        half: BEYOND * reach,
    };
    let n = points.len();
    let first = square.leaves(points[0], way(points[1], points[0])?);
    let last = square.leaves(points[n - 1], way(points[n - 2], points[n - 1])?);
    // The ends run on without meeting the profile or each other.
    let (before, after) = ((points[0], first), (points[n - 1], last));
    if meet(before, after)
        || sides[1..].iter().any(|&side| meet(before, side))
        || sides[..n - 2].iter().any(|&side| meet(after, side))
    {
        return None;
    }
    // Round the square from the last end to the first, the emptied side
    // inside: counter-clockwise where it is the chain's left.
    let round = if left {
        square.corners(last, first)
    } else {
        let mut back = square.corners(first, last);
        back.reverse();
        back
    };

    let mut sketch = s.clone();
    let count = sketch.curves.len();
    sketch.construction.resize(count, false);
    for k in aids {
        sketch.construction[k] = true;
    }
    let mut from = corners[n - 1];
    for p in std::iter::once(last).chain(round).chain([first]) {
        sketch.points.push(Point { x: p.0, y: p.1 });
        let to = sketch.points.len() - 1;
        sketch.curves.push(Curve::Line {
            start: from,
            end: to,
        });
        from = to;
    }
    sketch.curves.push(Curve::Line {
        start: from,
        end: corners[0],
    });
    let all = sketch.curves.len();
    sketch.construction.resize(all, false);
    let mut profile = curves;
    profile.extend(count..all);
    profile.sort_unstable();
    Some(Closed { sketch, profile })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRONT: Frame = Frame {
        rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        origin: [0.0, 0.0, 0.0],
    };

    /// Two lines from (-0.03, 0) to the origin and up to (0, 0.02), of the
    /// segment ids 12 and 1, and a line of no id along the second.
    fn corner() -> Sketch {
        let at = |x: f64, y: f64| Point { x, y };
        Sketch {
            points: vec![
                at(-0.03, 0.0),
                at(0.0, 0.0),
                at(0.0, 0.02),
                at(0.0, 0.01),
                at(0.0, 0.0),
            ],
            curves: vec![
                Curve::Line { start: 3, end: 4 },
                Curve::Line { start: 0, end: 1 },
                Curve::Line { start: 1, end: 2 },
            ],
            construction: vec![false; 3],
            segment_ids: vec![vec![0], vec![12], vec![1]],
            ..Sketch::default()
        }
    }

    /// A wall of feature 7 made from segment `id`, a later draft's one
    /// degree on it.
    fn wall(id: i64, normal: P2) -> StoredFace {
        let (sin, cos) = 1f64.to_radians().sin_cos();
        StoredFace {
            ids: vec![vec![74, 7, 3, 0, id]],
            plane: Some(([0.0; 3], [cos * normal.0, cos * normal.1, sin])),
            ..StoredFace::default()
        }
    }

    const FAR: [V; 2] = [[-0.05, -0.01, 0.0], [-0.001, 0.03, 0.2]];

    /// Twice the area the profile encloses, counter-clockwise positive, and
    /// its corners from the first of its curves on.
    fn area(c: &Closed) -> (f64, usize) {
        let at = |p: usize| (c.sketch.points[p].x, c.sketch.points[p].y);
        let mut sum = 0.0;
        let mut end = None;
        // The file's lines come first, in their order along the chain here.
        for &k in &c.profile {
            let Curve::Line { start, end: e } = c.sketch.curves[k] else {
                panic!("a line");
            };
            assert!(end.is_none_or(|p: usize| near(at(p), at(start))));
            sum += cross(at(start), at(e));
            end = Some(e);
        }
        (sum, c.profile.len())
    }

    #[test]
    fn an_open_profile_closes_on_the_side_its_walls_face() {
        let s = corner();
        // The space below and right of the corner: three quarters and more.
        let faces = [wall(12, (0.0, -1.0)), wall(1, (1.0, 0.0))];
        let c = closed(&s, &FRONT, &faces, 7, FAR).expect("closed");
        // The square: 2 x 30 mm (the farthest point from (-30, 0)) each way.
        // The line of no id bounds nothing.
        assert_eq!(c.sketch.construction[..3], [true, false, false]);
        assert_eq!(c.profile[..2], [1, 2]);
        let (twice, lines) = area(&c);
        // From (0, 60) round by (30, 60), (30, -60) and (-90, -60) to
        // (-90, 0): clockwise, the lines' right.
        assert_eq!(lines, 2 + 6);
        let whole = 0.12 * 0.12;
        let kept = 0.09 * 0.06;
        assert!((twice / 2.0 + (whole - kept)).abs() < 1e-12, "{twice}");
        // One wall tells it as well; the other side, the rest.
        assert_eq!(closed(&s, &FRONT, &faces[1..], 7, FAR), Some(c));
        let inside = [wall(12, (0.0, 1.0)), wall(1, (-1.0, 0.0))];
        let c = closed(&s, &FRONT, &inside, 7, FAR).expect("closed");
        let (twice, lines) = area(&c);
        assert_eq!(lines, 2 + 4);
        assert!((twice / 2.0 - kept).abs() < 1e-12, "{twice}");
    }

    #[test]
    fn what_does_not_tell_the_side_closes_nothing() {
        let s = corner();
        let faces = [wall(12, (0.0, -1.0)), wall(1, (1.0, 0.0))];
        // No wall, another feature's, walls that disagree, a wall across
        // its line.
        assert_eq!(closed(&s, &FRONT, &[], 7, FAR), None);
        assert_eq!(closed(&s, &FRONT, &faces, 8, FAR), None);
        let apart = [wall(12, (0.0, -1.0)), wall(1, (-1.0, 0.0))];
        assert_eq!(closed(&s, &FRONT, &apart, 7, FAR), None);
        assert_eq!(closed(&s, &FRONT, &[wall(1, (0.6, 0.8))], 7, FAR), None);
        // A drawn line off the profile, and a closed one.
        let mut off = corner();
        off.points[3].x = 0.005;
        assert_eq!(closed(&off, &FRONT, &faces, 7, FAR), None);
        let mut shut = corner();
        shut.curves.push(Curve::Line { start: 2, end: 0 });
        shut.construction.push(false);
        shut.segment_ids.push(vec![5]);
        assert_eq!(closed(&shut, &FRONT, &faces, 7, FAR), None);
    }

    /// Ends that would meet on their way out bound an area of their own.
    #[test]
    fn ends_that_meet_on_their_way_close_nothing() {
        let at = |x: f64, y: f64| Point { x, y };
        let s = Sketch {
            points: vec![
                at(-0.01, 0.01),
                at(-0.02, 0.0),
                at(0.02, 0.0),
                at(0.01, 0.01),
            ],
            curves: (0..3)
                .map(|k| Curve::Line {
                    start: k,
                    end: k + 1,
                })
                .collect(),
            construction: vec![false; 3],
            segment_ids: vec![vec![1], vec![2], vec![3]],
            ..Sketch::default()
        };
        assert_eq!(closed(&s, &FRONT, &[wall(2, (0.0, -1.0))], 7, FAR), None);
    }
}
