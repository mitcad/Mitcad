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

use super::dressup::face_ref;
use super::faces::{StoredFace, V, dot, inner_point, unit};
use super::sketch::{Curve, Frame, Point, Sketch};

/// How far points of the stored bodies and of a sketch may lie apart and
/// be one.
const TOL: f64 = 1e-6;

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

    /// Whether a point lies on the line, arc or circle curve `k` belongs to.
    fn on(&self, k: usize, p: Point) -> bool {
        let at = |i: usize| self.sketch.points[i];
        let gap = |a: Point, b: Point| (a.x - b.x).hypot(a.y - b.y);
        match self.sketch.curves[k] {
            Curve::Line { start, end } => {
                let (a, b) = (at(start), at(end));
                let l = gap(a, b);
                l > TOL && ((b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)).abs() / l < TOL
            }
            Curve::Arc { start, center, .. } => {
                (gap(p, at(center)) - gap(at(start), at(center))).abs() < TOL
            }
            Curve::Circle { center, seam } => {
                (gap(p, at(center)) - gap(at(seam), at(center))).abs() < TOL
            }
            Curve::Spline { .. } => false,
        }
    }
}

/// A split line's detail (`SplitFaceFeature`): the faces feature `feature`
/// split by their pieces among the stored `faces`, and the latest of the
/// `sketches` (in the tree's order) along whose curves every piece meets
/// another one.
pub fn split_line(
    feature: u32,
    faces: &[StoredFace],
    sketches: &[Placed],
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
    if pieces.iter().any(|f| f.plane.is_none()) {
        return Err("a face it split is not flat: not translated yet".to_owned());
    }
    // The steps along each piece's edges that another piece has too.
    let holds = |f: &StoredFace, p: V| f.loops.iter().flatten().any(|&q| length(sub(p, q)) < TOL);
    let shared: Vec<Vec<[V; 2]>> = pieces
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
        .collect();
    let tool = sketches
        .iter()
        .rev()
        .find(|s| {
            shared.iter().all(|steps| {
                steps.iter().any(|&[p, q]| {
                    let (p, q) = (s.flat(p), s.flat(q));
                    s.drawn().any(|k| s.on(k, p) && s.on(k, q))
                })
            })
        })
        .ok_or("no sketch before it lies along the edges it made: not translated yet")?;
    let split = pieces
        .iter()
        .map(|f| Some(face_ref(inner_point(f)?, "Plane")))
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
    if (a + b).abs() > TOL {
        return Err("it lies on one side of its sketch: not translated yet".to_owned());
    }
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
        "thicknessLocation": "symmetric", "extent": {"type": "to_next"},
        "extendEnds": runs_on, "_ipt_flip": flip}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const X: V = [1.0, 0.0, 0.0];
    const Y: V = [0.0, 1.0, 0.0];
    const Z: V = [0.0, 0.0, 1.0];

    /// A frame with the given x and y axes at the origin.
    fn frame(x: V, y: V) -> Frame {
        let z = cross(x, y);
        Frame {
            rotation: std::array::from_fn(|i| [x[i], y[i], z[i]]),
            origin: [0.0; 3],
        }
    }

    /// A sketch of lines between points (metres), one curve per pair.
    fn lines(points: &[(f64, f64)], pairs: &[(usize, usize)]) -> Sketch {
        Sketch {
            points: points.iter().map(|&(x, y)| Point { x, y }).collect(),
            curves: pairs
                .iter()
                .map(|&(start, end)| Curve::Line { start, end })
                .collect(),
            construction: vec![false; pairs.len()],
            ..Sketch::default()
        }
    }

    fn face(ids: &[i64], origin: V, normal: V, points: Vec<V>) -> StoredFace {
        StoredFace {
            ids: ids.iter().map(|&f| vec![0, f, 1, 0, 0]).collect(),
            plane: Some((origin, normal)),
            loops: vec![points],
            ..StoredFace::default()
        }
    }

    /// A wall 40 by 20 mm at y = 5 mm, cut in three by lines at x = ±10 mm:
    /// the split takes the sketch whose lines run along the cuts, not a
    /// later one of the wall's outline, which the pieces border as well.
    #[test]
    fn a_split_line_takes_the_sketch_along_the_edges_it_made() {
        let piece = |ids: &[i64], a: f64, b: f64| {
            let p = |x: f64, z: f64| [x, 0.005, z];
            face(
                ids,
                [0.0, 0.005, 0.0],
                Y,
                vec![p(a, 0.0), p(b, 0.0), p(b, 0.02), p(a, 0.02)],
            )
        };
        let faces = [
            piece(&[9], -0.02, -0.01),
            piece(&[9, 9], -0.01, 0.01),
            piece(&[9], 0.01, 0.02),
            face(&[3], [0.0; 3], Y, Vec::new()),
        ];
        let place = frame(X, [0.0, 0.0, 1.0]);
        let cuts = lines(
            &[(-0.01, -0.005), (-0.01, 0.03), (0.01, -0.005), (0.01, 0.03)],
            &[(0, 1), (2, 3)],
        );
        let outline = lines(
            &[(-0.02, 0.0), (0.02, 0.0), (0.02, 0.02), (-0.02, 0.02)],
            &[(0, 1), (1, 2), (2, 3), (3, 0)],
        );
        let sketches =
            [(4, "Sketch3", &cuts), (6, "Sketch4", &outline)].map(|(index, name, sketch)| Placed {
                index,
                name,
                sketch,
                frame: &place,
            });
        let detail = split_line(9, &faces, &sketches).expect("the split");
        assert_eq!(detail["splittingTool"][0]["sketch_timeline_index"], 4);
        let split = detail["facesToSplit"].as_array().unwrap();
        assert_eq!(split.len(), 3, "{detail}");
        for f in split {
            assert!((f["point_on_face"][1].as_f64().unwrap() - 0.5).abs() < 1e-9);
        }
        // Without that sketch there is none to take.
        assert!(split_line(9, &faces, &sketches[1..]).is_err());
        // No pieces with its name: not told.
        assert!(split_line(8, &faces, &sketches).is_err());
    }

    /// A gusset 25.4 mm thick about the plane x = 0, under a line from
    /// (z 31.75, y 97.79) down to (133.35, 46.99) mm and on down to the
    /// plate (NIST's FTC 6): two curves in order, the thickness from its
    /// sides, grown below the slope; its slope drawn from the other end,
    /// the other way.
    #[test]
    fn a_rib_from_its_sketch_and_its_sides() {
        let (top, knee, foot) = ((0.03175, 0.09779), (0.13335, 0.04699), (0.13335, 0.03175));
        let slope = unit([0.0, 0.1016, 0.0508]).unwrap();
        let at = |x: f64, p: (f64, f64)| [x, p.1, p.0];
        let own = |reach: (f64, f64)| {
            vec![
                face(&[7], at(0.0, knee), Z, Vec::new()),
                face(&[7], [0.0127, 0.0, 0.0], X, Vec::new()),
                face(&[7], [-0.0127, 0.0, 0.0], [-1.0, 0.0, 0.0], Vec::new()),
                face(
                    &[7],
                    at(0.0, knee),
                    slope,
                    vec![at(-0.0127, reach), at(0.0127, reach), at(0.0127, knee)],
                ),
            ]
        };
        // Sketch x along z, y along y: its normal is -x.
        let place = frame(Z, Y);
        let s = lines(&[top, knee, foot], &[(1, 2), (0, 1)]);
        let placed = Placed {
            index: 2,
            name: "Sketch3",
            sketch: &s,
            frame: &place,
        };
        let detail = rib(7, &own(top), &placed).expect("the rib");
        let ids = |d: &Value| -> Vec<String> {
            d["ribCurves"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| c["entity"]["id"].as_str().unwrap().to_owned())
                .collect()
        };
        // From its knee's curve's free end, the plate, up the slope.
        assert_eq!(ids(&detail), ["c0", "c1"]);
        assert!((detail["thickness"]["value"].as_f64().unwrap() - 2.54).abs() < 1e-9);
        assert_eq!(detail["thicknessLocation"], "symmetric");
        assert_eq!(detail["extendEnds"], false);
        // Up the slope the material lies to the left (sketch coordinates:
        // the way (-, +), below it (-, -)).
        assert_eq!(detail["_ipt_flip"], false);
        let s = lines(&[top, knee, foot], &[(0, 1), (1, 2)]);
        let placed = Placed {
            sketch: &s,
            ..placed
        };
        let detail = rib(7, &own(top), &placed).expect("the rib");
        assert_eq!(ids(&detail), ["c0", "c1"]);
        assert_eq!(detail["_ipt_flip"], true);
        // Its slope runs on past the sketch's end to the body.
        let detail = rib(7, &own((0.029, 0.099165)), &placed).expect("the rib");
        assert_eq!(detail["extendEnds"], true);
        // Without one of its sides its thickness is not told.
        let mut one = own(top);
        one.remove(2);
        assert!(rib(7, &one, &placed).is_err());
    }
}
