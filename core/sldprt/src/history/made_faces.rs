// SPDX-License-Identifier: MIT
//! The faces an extrusion made, from its sketch (mitcad#6526): where a later
//! feature took a face away whole, the stored bodies no longer show the face
//! another extrusion goes up to, but its name tells what made it.
//!
//! A face's name gives its place among the faces of its feature
//! ([`super::faces`]). An extrusion's places are:
//!
//! - `1, 0` its end face and `0, 0` the face it starts at *(the first 1,360
//!   parts of the private corpus and NIST's models: of the sketches on such
//!   a face, 147 lie at the extrusion's depth on `1, 0` and 32 in its
//!   sketch's plane on `0, 0`; none lies the other way round)*;
//! - a side's, the segment id of the sketch's line it was made from *(of the
//!   sketches on such a side, 56 lie on the line of that id and three on
//!   another; the rest carry more than one number, most of them `1, 100000`,
//!   a piece of a split wall, which is not read)*.
//!
//! The file's own stored faces of the same extrusion are asked first: where
//! they lie off their places' lines, the places say nothing.
//!
//! Lengths are in metres.

use super::faces::{self, FaceKey, StoredFace, V, dot};
use super::sketch::{Curve, Frame, Point, Sketch};

/// How far a stored face may lie from its sketch's line: the import's
/// geometric tolerance (mitcad#224).
const TOLERANCE: f64 = 1e-5;

/// An extrusion one way, by a depth.
#[derive(Debug, Clone, PartialEq)]
pub struct Extruded {
    pub feature: u32,
    pub sketch: Sketch,
    pub frame: Frame,
    /// The unit direction it goes in.
    pub direction: V,
    /// How far along it from the sketch's plane it starts.
    pub start: f64,
    pub depth: f64,
    /// Its draft (radians; positive widens it away from its start).
    pub draft: f64,
    /// The outlines of what it fills of its sketch.
    pub outlines: Vec<Vec<Point>>,
}

/// A flat face: a point inside it, its outward normal on an addition.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MadeFace {
    pub point: V,
    pub normal: V,
}

impl Extruded {
    fn at(&self, p: Point, along: f64) -> V {
        let (x, y) = (self.frame.axis(0), self.frame.axis(1));
        [0, 1, 2]
            .map(|i| self.frame.origin[i] + p.x * x[i] + p.y * y[i] + along * self.direction[i])
    }

    /// The ends of the one line of the sketch with the segment id `place`.
    fn line(&self, place: i64) -> Option<(Point, Point)> {
        let id = u32::try_from(place).ok().filter(|&id| id != 0)?;
        let mut found = None;
        for (k, ids) in self.sketch.segment_ids.iter().enumerate() {
            if !ids.contains(&id) || self.sketch.construction.get(k) == Some(&true) {
                continue;
            }
            let &Curve::Line { start, end } = self.sketch.curves.get(k)? else {
                return None;
            };
            let ends = (
                *self.sketch.points.get(start)?,
                *self.sketch.points.get(end)?,
            );
            if found.replace(ends).is_some() {
                return None;
            }
        }
        found
    }

    /// Whether the stored faces that this extrusion's name alone names lie on
    /// the lines their places give: false where some do not and none does.
    fn places_hold(&self, stored: &[StoredFace]) -> bool {
        let (mut on, mut off) = (0, 0);
        for face in stored {
            let Some((p, n)) = face.plane else {
                continue;
            };
            for id in &face.ids {
                if id.len() != 5 || id[1] != i64::from(self.feature) || id[3] != 0 {
                    continue;
                }
                let Some((a, b)) = self.line(id[4]) else {
                    continue;
                };
                let far = |q: Point| {
                    let q = self.at(q, self.start);
                    dot([0, 1, 2].map(|i| q[i] - p[i]), n).abs()
                };
                if far(a) < TOLERANCE && far(b) < TOLERANCE {
                    on += 1;
                } else {
                    off += 1;
                }
            }
        }
        off == 0 || on > 0
    }

    fn inside(&self, p: Point) -> bool {
        let mut odd = false;
        for o in &self.outlines {
            for k in 0..o.len() {
                let (a, b) = (o[k], o[(k + 1) % o.len()]);
                if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)
                {
                    odd = !odd;
                }
            }
        }
        odd
    }

    /// The flat face its place `tail` names.
    fn face(&self, tail: &[i64], stored: &[StoredFace]) -> Option<MadeFace> {
        if let [end @ (0 | 1), 0] = *tail {
            let along = self.start + if end == 1 { self.depth } else { 0.0 };
            let normal = if end == 1 {
                self.direction
            } else {
                self.direction.map(|v| -v)
            };
            let flat = StoredFace {
                plane: Some((self.at(Point { x: 0.0, y: 0.0 }, along), normal)),
                loops: self
                    .outlines
                    .iter()
                    .map(|o| o.iter().map(|p| self.at(*p, along)).collect())
                    .collect(),
                ..StoredFace::default()
            };
            return faces::inner_point(&flat).map(|point| MadeFace { point, normal });
        }
        let &[place] = tail else {
            return None;
        };
        let (a, b) = self.line(place)?;
        if !self.places_hold(stored) {
            return None;
        }
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let length = dx.hypot(dy);
        if length < TOLERANCE {
            return None;
        }
        // The line's side away from what it fills.
        let middle = Point {
            x: (a.x + b.x) / 2.0,
            y: (a.y + b.y) / 2.0,
        };
        let out = [dy / length, -dx / length];
        let step = 1e-3 * length;
        let beside = |s: f64| {
            self.inside(Point {
                x: middle.x + s * step * out[0],
                y: middle.y + s * step * out[1],
            })
        };
        let out = match (beside(1.0), beside(-1.0)) {
            (false, true) => out,
            (true, false) => out.map(|v| -v),
            _ => return None,
        };
        // Half way up, moved by the draft there.
        let up = self.depth / 2.0;
        let shift = up * self.draft.tan();
        let point = self.at(
            Point {
                x: middle.x + shift * out[0],
                y: middle.y + shift * out[1],
            },
            self.start + up,
        );
        let (x, y) = (self.frame.axis(0), self.frame.axis(1));
        let (s, c) = self.draft.sin_cos();
        let normal = [0, 1, 2].map(|i| c * (out[0] * x[i] + out[1] * y[i]) - s * self.direction[i]);
        Some(MadeFace { point, normal })
    }
}

/// The flat face `key` names where one of the extrusions `made` made it
/// (named by its own feature only).
pub fn made_face(key: &FaceKey, made: &[Extruded], stored: &[StoredFace]) -> Option<MadeFace> {
    if !key.from.is_empty() || !key.delimited {
        return None;
    }
    made.iter()
        .rev()
        .find(|e| e.feature == key.feature)?
        .face(&key.tail, stored)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::contours;

    /// A 40 x 20 mm rectangle (segment ids 1 to 4, from (0, 0) on) extruded
    /// 10 mm up, widening by `draft`.
    fn block(draft: f64) -> Extruded {
        let points: Vec<Point> = [(0.0, 0.0), (0.04, 0.0), (0.04, 0.02), (0.0, 0.02)]
            .iter()
            .map(|&(x, y)| Point { x, y })
            .collect();
        let sketch = Sketch {
            curves: (0..4)
                .map(|k| Curve::Line {
                    start: k,
                    end: (k + 1) % 4,
                })
                .collect(),
            construction: vec![false; 4],
            segment_ids: (1..=4).map(|id| vec![id]).collect(),
            points,
            ..Sketch::default()
        };
        Extruded {
            feature: 35,
            frame: Frame {
                rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                origin: [0.0, 0.0, 0.005],
            },
            direction: [0.0, 0.0, 1.0],
            start: 0.0,
            depth: 0.01,
            draft,
            outlines: contours::outlines(&sketch, None),
            sketch,
        }
    }

    fn key(tail: &[i64]) -> FaceKey {
        FaceKey {
            feature: 35,
            stamp: 7,
            from: Vec::new(),
            tail: tail.to_vec(),
            delimited: true,
        }
    }

    fn close(a: V, b: V) {
        for i in 0..3 {
            assert!((a[i] - b[i]).abs() < 1e-12, "{a:?} is not {b:?}");
        }
    }

    #[test]
    fn an_extrusion_s_ends_by_their_places() {
        let made = [block(0.0)];
        let end = made_face(&key(&[1, 0]), &made, &[]).expect("the end");
        assert!((end.point[2] - 0.015).abs() < 1e-12);
        assert!(end.point[0] > 0.0 && end.point[0] < 0.04);
        close(end.normal, [0.0, 0.0, 1.0]);
        let start = made_face(&key(&[0, 0]), &made, &[]).expect("the start");
        assert!((start.point[2] - 0.005).abs() < 1e-12);
        close(start.normal, [0.0, 0.0, -1.0]);
        // Another feature's, a face made of another feature's, no place.
        let mut other = key(&[1, 0]);
        other.feature = 36;
        assert!(made_face(&other, &made, &[]).is_none());
        let mut copied = key(&[1, 0]);
        copied.from = vec![(20, 7)];
        assert!(made_face(&copied, &made, &[]).is_none());
        assert!(made_face(&key(&[2, 0]), &made, &[]).is_none());
    }

    #[test]
    fn a_side_by_its_line_s_id_with_its_draft() {
        // The side at x = 40 mm (the second line), 5 mm up.
        let straight = made_face(&key(&[2]), &[block(0.0)], &[]).expect("a side");
        close(straight.point, [0.04, 0.01, 0.01]);
        close(straight.normal, [1.0, 0.0, 0.0]);
        let draft = 1f64.to_radians();
        let wide = made_face(&key(&[2]), &[block(draft)], &[]).expect("a side");
        close(wide.point, [0.04 + 0.005 * draft.tan(), 0.01, 0.01]);
        close(wide.normal, [draft.cos(), 0.0, -draft.sin()]);
        assert!(made_face(&key(&[5]), &[block(0.0)], &[]).is_none());
    }

    /// The stored faces of the same extrusion lie on their places' lines, or
    /// the places are not the sketch's ids.
    #[test]
    fn the_stored_faces_tell_whether_places_are_ids() {
        let side = |place: i64, x: f64| StoredFace {
            ids: vec![vec![74, 35, 7, 0, place]],
            plane: Some(([x, 0.0, 0.0], [1.0, 0.0, 0.0])),
            ..StoredFace::default()
        };
        let made = [block(0.0)];
        assert!(made_face(&key(&[2]), &made, &[side(4, 0.0)]).is_some());
        assert!(made_face(&key(&[2]), &made, &[side(4, 0.04)]).is_none());
        // One moved by a later feature beside one in place.
        let stored = [side(4, 0.0), side(2, 0.05)];
        assert!(made_face(&key(&[2]), &made, &stored).is_some());
    }
}
