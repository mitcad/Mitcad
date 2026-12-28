// SPDX-License-Identifier: MIT
//! Split lines and ribs (mitcad#2930): features whose sketch the tree
//! keeps before them and whose effect the stored bodies' faces show, by the
//! feature ids in the faces' names.
//!
//! A split line (`moPLine_c`) of a projected sketch cuts faces along the
//! sketch's curves: every piece carries the split's name, and two pieces
//! meet along a curve of the sketch, seen along the sketch's normal. The
//! dump gets a `SplitFaceFeature` with a point inside each piece (each lies
//! in the face that was split) and the sketch as its tool *(NIST's CTC 2,
//! CTC 4 and FTC 8: a circle on a round face, a circle on a pocket's
//! floor, two lines across a pocket's wall)*.
//!
//! A rib (`moRib_c`) grows a wall from an open chain of its sketch's lines
//! and arcs down to the body: its two sides are planes parallel to the
//! sketch, their distance its thickness, and the face over a line of the
//! chain faces away from the side it grows to. The dump gets a `RibFeature`
//! *(NIST's FTC 6: two lines, 25.4 mm thick about the sketch's plane)*.
//!
//! Lengths are in metres.

use serde_json::{Value, json};

use super::faces::{StoredFace, V, dot, unit};
use super::sketch::{Curve, Frame, Point, Sketch};

/// How far points of the stored bodies and of a sketch may lie apart and
/// be one.
const TOL: f64 = 1e-6;

/// The same for the edges a sketch's curves make on a face that is not
/// flat, which the file keeps as splines near them: the import's geometric
/// tolerance (0.01 mm, mitcad#224).
const ROUND_TOL: f64 = 1e-5;

/// A sketch read before the feature: its timeline index, its name, its
/// curves and where it lies.
#[derive(Clone, Copy)]
pub struct Placed<'a> {
    pub index: i64,
    pub name: &'a str,
    pub sketch: &'a Sketch,
    pub frame: &'a Frame,
}

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn length(a: V) -> f64 {
    dot(a, a).sqrt()
}

fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The faces a feature's names are on.
fn made_by(feature: u32, faces: &[StoredFace]) -> Vec<usize> {
    let names = |f: &StoredFace| {
        f.ids
            .iter()
            .any(|id| id.get(1) == Some(&i64::from(feature)))
    };
    (0..faces.len()).filter(|&k| names(&faces[k])).collect()
}

impl Placed<'_> {
    /// A model point seen along the sketch's normal, in its coordinates.
    fn flat(&self, p: V) -> Point {
        let w = sub(p, self.frame.origin);
        Point {
            x: dot(w, self.frame.axis(0)),
            y: dot(w, self.frame.axis(1)),
        }
    }

    /// A sketch point in the model.
    fn at(&self, p: Point) -> V {
        let (x, y) = (self.frame.axis(0), self.frame.axis(1));
        [0, 1, 2].map(|i| self.frame.origin[i] + p.x * x[i] + p.y * y[i])
    }

    /// The curves the sketch draws (no construction geometry).
    fn drawn(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.sketch.curves.len())
            .filter(move |&k| self.sketch.construction.get(k) != Some(&true))
    }

    /// Whether a point lies within `tol` of the line `k` between its ends (a
    /// sketch half a turn off has its lines beyond the face: NIST's FTC 8,
    /// mitcad#6526), or of the circle the arc or circle `k` belongs to.
    fn on(&self, k: usize, p: Point, tol: f64) -> bool {
        let at = |i: usize| self.sketch.points[i];
        let gap = |a: Point, b: Point| (a.x - b.x).hypot(a.y - b.y);
        match self.sketch.curves[k] {
            Curve::Line { start, end } => {
                let (a, b) = (at(start), at(end));
                let l = gap(a, b);
                if l <= TOL {
                    return false;
                }
                let way = Point {
                    x: (b.x - a.x) / l,
                    y: (b.y - a.y) / l,
                };
                let along = way.x * (p.x - a.x) + way.y * (p.y - a.y);
                let off = way.x * (p.y - a.y) - way.y * (p.x - a.x);
                off.abs() < tol && along > -tol && along < l + tol
            }
            Curve::Arc { start, center, .. } => {
                (gap(p, at(center)) - gap(at(start), at(center))).abs() < tol
            }
            Curve::Circle { center, seam } => {
                (gap(p, at(center)) - gap(at(seam), at(center))).abs() < tol
            }
            Curve::Spline { .. } => false,
        }
    }
}

/// The first number of a split line's name for a piece
/// ([`super::edges`]'s split faces).
const PIECE: i64 = 62;

/// The steps along each piece's edges that another of the `pieces` has too.
fn shared_steps(pieces: &[&StoredFace]) -> Vec<Vec<[V; 2]>> {
    let holds = |f: &StoredFace, p: V| f.loops.iter().flatten().any(|&q| length(sub(p, q)) < TOL);
    pieces
        .iter()
        .enumerate()
        .map(|(k, piece)| {
            piece
                .loops
                .iter()
                .flat_map(|l| (0..l.len()).map(move |i| [l[i], l[(i + 1) % l.len()]]))
                .filter(|[p, q]| {
                    length(sub(*p, *q)) > TOL
                        && pieces
                            .iter()
                            .enumerate()
                            .any(|(j, other)| j != k && holds(other, *p) && holds(other, *q))
                })
                .collect()
        })
        .collect()
}

/// The steps along the edges split lines made on the stored bodies: between
/// two flat pieces of one split line (`faces` named as its pieces).
pub fn split_steps(faces: &[StoredFace]) -> Vec<[V; 2]> {
    let mut splits: Vec<(i64, Vec<&StoredFace>)> = Vec::new();
    for f in faces.iter().filter(|f| f.plane.is_some()) {
        let piece = f.ids.iter().find(|id| id.first() == Some(&PIECE));
        let Some(&split) = piece.and_then(|id| id.get(1)) else {
            continue;
        };
        match splits.iter_mut().find(|(s, _)| *s == split) {
            Some((_, pieces)) => pieces.push(f),
            None => splits.push((split, vec![f])),
        }
    }
    splits
        .iter()
        .flat_map(|(_, pieces)| shared_steps(pieces))
        .flatten()
        .collect()
}

/// Whether the step `p`..`q` lies over the sketch line `a`..`b`, between its
/// ends, seen along the sketch's `normal`.
pub fn step_over(a: V, b: V, normal: V, [p, q]: [V; 2]) -> bool {
    let flat = |v: V| {
        let k = dot(v, normal);
        [0, 1, 2].map(|i| v[i] - k * normal[i])
    };
    let way = flat(sub(b, a));
    let l = length(way);
    if l <= TOL {
        return false;
    }
    let way = way.map(|x| x / l);
    let over = |p: V| {
        let w = flat(sub(p, a));
        let along = dot(w, way);
        length([0, 1, 2].map(|i| w[i] - along * way[i])) < TOL && along > -TOL && along < l + TOL
    };
    over(p) && over(q)
}

/// A split line's detail (`SplitFaceFeature`): the faces feature `feature`
/// split by their pieces among the stored `faces`, and the latest of the
/// `sketches` (in the tree's order) along whose curves every piece meets
/// another one. Each piece is named by `reference`, whatever its surface
/// (mitcad#6526: the edges a sketch's curves make on a round face lie, seen
/// along the sketch's normal, on those curves as well).
pub fn split_line(
    feature: u32,
    faces: &[StoredFace],
    sketches: &[Placed],
    reference: &dyn Fn(&StoredFace) -> Option<Value>,
) -> Result<Value, String> {
    let pieces: Vec<&StoredFace> = made_by(feature, faces)
        .into_iter()
        .map(|k| &faces[k])
        .collect();
    if pieces.len() < 2 {
        return Err(
            "the pieces of the faces it split are not on the stored bodies: not translated yet"
                .to_owned(),
        );
    }
    let tol = if pieces.iter().all(|f| f.plane.is_some()) {
        TOL
    } else {
        ROUND_TOL
    };
    let shared = shared_steps(&pieces);
    let tool = sketches
        .iter()
        .rev()
        .find(|s| {
            shared.iter().all(|steps| {
                steps.iter().any(|&[p, q]| {
                    let (p, q) = (s.flat(p), s.flat(q));
                    s.drawn().any(|k| s.on(k, p, tol) && s.on(k, q, tol))
                })
            })
        })
        .ok_or("no sketch before it lies along the edges it made: not translated yet")?;
    let split = pieces
        .iter()
        .map(|f| reference(f))
        .collect::<Option<Vec<Value>>>()
        .ok_or("a face it split has no inside point")?;
    Ok(json!({"facesToSplit": split,
        "splittingTool": [{"kind": "profile", "sketch": tool.name,
                           "sketch_timeline_index": tool.index}]}))
}

/// The curves of a sketch as one open chain, in order along it: each with
/// its ends as the chain runs. None where they are no such chain of lines
/// and arcs.
fn chain(s: &Placed) -> Option<Vec<(usize, Point, Point)>> {
    let near = |a: Point, b: Point| (a.x - b.x).hypot(a.y - b.y) < TOL;
    let mut left: Vec<(usize, Point, Point)> = Vec::new();
    for k in s.drawn() {
        let (Curve::Line { start, end } | Curve::Arc { start, end, .. }) = s.sketch.curves[k]
        else {
            return None;
        };
        left.push((k, s.sketch.points[start], s.sketch.points[end]));
    }
    let touching = |p: Point| {
        left.iter()
            .map(|c| usize::from(near(c.1, p)) + usize::from(near(c.2, p)))
            .sum::<usize>()
    };
    // From the first free end on.
    let mut at = left
        .iter()
        .flat_map(|c| [c.1, c.2])
        .find(|&p| touching(p) == 1)?;
    let mut out = Vec::new();
    while let Some(i) = left.iter().position(|c| near(c.1, at) || near(c.2, at)) {
        let (k, a, b) = left.remove(i);
        let (from, to) = if near(a, at) { (a, b) } else { (b, a) };
        out.push((k, from, to));
        at = to;
    }
    left.is_empty().then_some(out)
}

/// A rib's detail (`RibFeature`) from its sketch and the faces feature
/// `feature` made among the stored `faces`.
pub fn rib(feature: u32, faces: &[StoredFace], sketch: &Placed) -> Result<Value, String> {
    let curves = chain(sketch).ok_or("its sketch's curves are not one open chain")?;
    let normal = sketch.frame.axis(2);
    let own: Vec<&StoredFace> = made_by(feature, faces)
        .into_iter()
        .map(|k| &faces[k])
        .collect();
    // Its sides: how far the planes parallel to the sketch lie from it.
    let mut sides: Vec<f64> = Vec::new();
    for (p, n) in own.iter().filter_map(|f| f.plane) {
        if dot(n, normal).abs() > 1.0 - 1e-9 {
            let d = dot(sub(p, sketch.frame.origin), normal);
            if !sides.iter().any(|x| (x - d).abs() < TOL) {
                sides.push(d);
            }
        }
    }
    let [a, b] = sides[..] else {
        return Err("its two sides are not on the stored bodies: not translated yet".to_owned());
    };
    // Both ways from the sketch, or on one side of it (side 1 along its
    // normal, mitcad#6526).
    let location = if (a + b).abs() < TOL {
        "symmetric"
    } else if a.abs().min(b.abs()) > TOL {
        return Err("neither the middle of it nor a side of it lies on its sketch".to_owned());
    } else if a + b > 0.0 {
        "side1"
    } else {
        "side2"
    };
    // The faces over its lines: which way it grew, and whether it runs on
    // past the sketch's ends to the body.
    let mut grows: Option<bool> = None;
    let mut runs_on = false;
    let last = curves.len() - 1;
    for (i, &(k, from, to)) in curves.iter().enumerate() {
        if !matches!(sketch.sketch.curves[k], Curve::Line { .. }) {
            continue;
        }
        let (from, to) = (sketch.at(from), sketch.at(to));
        let Some(way) = unit(sub(to, from)) else {
            continue;
        };
        for f in &own {
            let Some((p, n)) = f.plane else {
                continue;
            };
            let over = |q: V| dot(sub(q, p), n).abs() < TOL;
            if dot(n, normal).abs() > 1e-9 || !over(from) || !over(to) {
                continue;
            }
            // MitCad's rib grows to the left of its chain, the sketch's
            // normal up; the material lies against the face's normal.
            let flipped = dot(cross(normal, way), n) > 0.0;
            if grows.is_some_and(|g| g != flipped) {
                return Err("the side it grew to is not told by its faces".to_owned());
            }
            grows = Some(flipped);
            let l = length(sub(to, from));
            runs_on |= f.loops.iter().flatten().any(|&q| {
                let t = dot(sub(q, from), way);
                (i == 0 && t < -TOL) || (i == last && t > l + TOL)
            });
        }
    }
    let flip = grows.ok_or("the side it grew to is not told by its faces")?;
    let path: Vec<Value> = curves
        .iter()
        .map(|(k, ..)| {
            json!({"entity": {"kind": "sketch_entity", "objectType": "SketchCurve",
                              "sketch_timeline_index": sketch.index, "id": format!("c{k}")}})
        })
        .collect();
    Ok(
        json!({"operation": "JoinFeatureOperation", "ribCurves": path,
        "thickness": {"kind": "parameter", "value": (a - b).abs() * 100.0, "unit": "cm"},
        "thicknessLocation": location, "extent": {"type": "to_next"},
        "extendEnds": runs_on, "_ipt_flip": flip}),
    )
}
