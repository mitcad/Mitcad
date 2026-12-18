// SPDX-License-Identifier: MIT
//! A planar face's own outline as Export Face as DXF writes it with
//! `outline: "face"` (mitcad#5281, This face only): the face's boundary
//! edges as the kernel gives them (`Kernel::face_boundary`, every piece of
//! a split face without the edges between them), moved where the
//! occurrence places the body and seen along the face's normal from
//! outside, in the frame the body's outline along the face has
//! ([`MarkFrame`]), joined end to end into closed loops. A loop inside an
//! even number of the others is an exterior (`CUT_OUTER`), the others are
//! holes (`CUT_INNER`); each exterior runs counter-clockwise and each hole
//! clockwise, the exteriors first and each kind the largest first, as a
//! Flat Pattern part's ([`super::cut_sheet::flat_part_view`]). Lines stay
//! lines and circles and their arcs stay arcs; an ellipse and a B-spline
//! are written as the B-splines they are (an ellipse exactly, as a
//! rational one).

use std::f64::consts::{FRAC_PI_2, TAU};
use std::sync::Arc;

use mitcad_model::kernel::Curve3;

use super::P2;
use super::ViewSpline;
use super::bspline::Spline2;
use super::cut_sheet::{MarkFrame, Outline, OutlineLoop, PartView, Piece, SplineCurve};

/// How far apart two edge ends may lie and still be one corner, mm, on a
/// face up to a metre across; more on a larger one.
const JOIN: f64 = 1e-3;

/// The face `face` (its name) of the boundary `curves` (in the body's
/// coordinates) as a part's outline seen through `frame`, which the view
/// keeps. The error says in words, for the person, why the face cannot be
/// written alone.
pub fn face_part_view(face: &str, curves: &[Curve3], frame: MarkFrame) -> Result<PartView, String> {
    let mut pieces = Vec::new();
    for curve in curves {
        if let Some(piece) = piece_of(curve, &frame)? {
            pieces.push(piece);
        }
    }
    if pieces.is_empty() {
        return Err("it has no edges".into());
    }
    let loops = loops_of(pieces)?;
    Ok(PartView {
        face: face.to_owned(),
        faces: Vec::new(),
        outline: Outline { loops },
        bends: Vec::new(),
        frame: Some(frame),
        own_marks: Vec::new(),
        tears: 0,
    })
}

fn sub2(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn cross2(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn dist(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// An edge of the face seen through the frame; None for a point.
fn piece_of(curve: &Curve3, frame: &MarkFrame) -> Result<Option<Piece>, String> {
    let at = |q: [f64; 3]| frame.point(q);
    Ok(Some(match curve {
        Curve3::Point(_) => return Ok(None),
        Curve3::Line { start, end } => Piece::Line(at(*start), at(*end)),
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            closed,
        } => {
            let y_axis = cross3(*normal, *x_axis);
            let sweep = if *closed { TAU } else { end - start };
            // A point of the conic from its parameters on the unit circle.
            let on = |u: f64, v: f64| -> [f64; 3] {
                std::array::from_fn(|k| center[k] + major * u * x_axis[k] + minor * v * y_axis[k])
            };
            if (major - minor).abs() <= 1e-9 * major.abs().max(1.0) {
                // A circle seen square on stays a circle of its radius; the
                // way it turns is the frame's (a mirrored occurrence turns
                // it the other way).
                let c = at(*center);
                let s = at(on(start.cos(), start.sin()));
                let quarter = start + sweep / 4.0;
                let q = at(on(quarter.cos(), quarter.sin()));
                let turn = cross2(sub2(s, c), sub2(q, c));
                Piece::Arc {
                    center: c,
                    radius: *major,
                    start: (s[1] - c[1]).atan2(s[0] - c[0]),
                    sweep: if turn < 0.0 {
                        -sweep.abs()
                    } else {
                        sweep.abs()
                    },
                }
            } else {
                ellipse(*start, sweep, |u, v| at(on(u, v)))?
            }
        }
        Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => {
            // The frame moves and projects affinely: the poles seen
            // through it are the curve's, with the same weights.
            let spline = Spline2::of(&ViewSpline {
                degree: *degree,
                knots: knots.clone(),
                poles: poles.iter().map(|q| at(*q)).collect(),
                weights: weights.clone(),
                points: Vec::new(),
            })
            .ok_or("one of its edges is a curve the export cannot write")?;
            let (from, to) = spline.domain();
            Piece::Spline {
                curve: Arc::new(SplineCurve::new(spline)),
                from,
                to,
            }
        }
        Curve3::Helix { .. } => {
            return Err("one of its edges is a helix, which does not lie in a plane".into());
        }
    }))
}

/// An ellipse's arc from the parameter `start` by `sweep` as the rational
/// quadratic B-spline it is: a quarter at most a span, each the unit
/// circle's arc (its middle pole on the arc's tangents, weighted by the
/// cosine of half its angle) taken through `place`, an affine map of the
/// unit circle's plane onto the ellipse seen through the frame.
fn ellipse(start: f64, sweep: f64, place: impl Fn(f64, f64) -> P2) -> Result<Piece, String> {
    let spans = ((sweep.abs() / FRAC_PI_2).ceil() as usize).max(1);
    let h = sweep / spans as f64;
    let w = (h / 2.0).cos();
    let mut poles = Vec::with_capacity(2 * spans + 1);
    let mut weights = Vec::with_capacity(2 * spans + 1);
    let mut knots = vec![0.0; 3];
    poles.push(place(start.cos(), start.sin()));
    weights.push(1.0);
    for i in 0..spans {
        let a = start + h * i as f64;
        let middle = a + h / 2.0;
        poles.push(place(middle.cos() / w, middle.sin() / w));
        weights.push(w);
        let b = a + h;
        poles.push(place(b.cos(), b.sin()));
        weights.push(1.0);
        if i + 1 < spans {
            let k = (i + 1) as f64;
            knots.extend([k, k]);
        }
    }
    knots.extend([spans as f64; 3]);
    let spline = Spline2::of(&ViewSpline {
        degree: 2,
        knots,
        poles,
        weights,
        points: Vec::new(),
    })
    .ok_or("one of its edges is an ellipse the export cannot write")?;
    let (from, to) = spline.domain();
    Ok(Piece::Spline {
        curve: Arc::new(SplineCurve::new(spline)),
        from,
        to,
    })
}

/// The corners of the boundary: edge ends within the tolerance are one.
struct Corners {
    points: Vec<P2>,
    tol: f64,
}

impl Corners {
    fn corner(&mut self, p: P2) -> usize {
        if let Some(i) = self.points.iter().position(|q| dist(*q, p) <= self.tol) {
            return i;
        }
        self.points.push(p);
        self.points.len() - 1
    }
}

/// A piece with its ends put on the corners `a` and `b` where it can be (a
/// line's, a polyline's); a curve keeps its own, within the tolerance.
fn snapped(piece: Piece, a: P2, b: P2) -> Piece {
    match piece {
        Piece::Line(..) => Piece::Line(a, b),
        Piece::Polyline(mut points) => {
            let last = points.len() - 1;
            points[0] = a;
            points[last] = b;
            Piece::Polyline(points)
        }
        other => other,
    }
}

/// Whether the point lies inside the polygon (even-odd).
fn inside(polygon: &[P2], p: P2) -> bool {
    let n = polygon.len();
    if n < 3 {
        return false;
    }
    let mut found = false;
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[j]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            found = !found;
        }
        j = i;
    }
    found
}

/// The pieces joined end to end into closed loops, each an exterior or a
/// hole by how many of the others it lies in, turned to have the material
/// on its left and sorted.
fn loops_of(pieces: Vec<Piece>) -> Result<Vec<OutlineLoop>, String> {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for piece in &pieces {
        for p in piece.flattened() {
            lo = [lo[0].min(p[0]), lo[1].min(p[1])];
            hi = [hi[0].max(p[0]), hi[1].max(p[1])];
        }
    }
    let extent = (hi[0] - lo[0]).max(hi[1] - lo[1]);
    let extent = if extent.is_finite() { extent } else { 0.0 };
    let tol = JOIN * (extent / 1000.0).max(1.0);

    let mut found: Vec<Vec<Piece>> = Vec::new();
    let mut corners = Corners {
        points: Vec::new(),
        tol,
    };
    let mut edges: Vec<(usize, usize, Piece)> = Vec::new();
    for piece in pieces {
        let (start, end) = (piece.start(), piece.end());
        if dist(start, end) <= tol {
            // A whole circle (or another closed edge) is a loop of its own;
            // an edge shorter than the tolerance joins its neighbours'
            // ends, which are one corner.
            if piece.length() > 4.0 * tol {
                found.push(vec![piece]);
            }
            continue;
        }
        let u = corners.corner(start);
        let v = corners.corner(end);
        if u != v {
            edges.push((u, v, piece));
        }
    }
    let mut at: Vec<Vec<usize>> = vec![Vec::new(); corners.points.len()];
    for (i, (u, v, _)) in edges.iter().enumerate() {
        at[*u].push(i);
        at[*v].push(i);
    }
    const OPEN: &str = "its edges do not close into loops";
    if at.iter().any(|edges| edges.len() % 2 != 0) {
        return Err(OPEN.into());
    }
    let mut used = vec![false; edges.len()];
    while let Some(first) = used.iter().position(|taken| !taken) {
        used[first] = true;
        let (u, v, piece) = &edges[first];
        let home = *u;
        let mut here = *v;
        let mut run = vec![snapped(
            piece.clone(),
            corners.points[*u],
            corners.points[*v],
        )];
        while here != home {
            let Some(&next) = at[here].iter().find(|&&i| !used[i]) else {
                return Err(OPEN.into());
            };
            used[next] = true;
            let (a, b, piece) = &edges[next];
            if *a == here {
                run.push(snapped(
                    piece.clone(),
                    corners.points[*a],
                    corners.points[*b],
                ));
                here = *b;
            } else {
                run.push(snapped(
                    piece.reversed(),
                    corners.points[*b],
                    corners.points[*a],
                ));
                here = *a;
            }
        }
        found.push(run);
    }

    // Exteriors and holes: a point of each loop (the middle of its first
    // piece) inside how many of the others.
    let polygons: Vec<Vec<P2>> = found
        .iter()
        .map(|pieces| {
            OutlineLoop {
                outer: true,
                pieces: pieces.clone(),
            }
            .polygon()
        })
        .collect();
    let mut out: Vec<OutlineLoop> = Vec::with_capacity(found.len());
    for (i, pieces) in found.into_iter().enumerate() {
        let probe = pieces[0].point(pieces[0].domain() / 2.0);
        let depth = polygons
            .iter()
            .enumerate()
            .filter(|(j, polygon)| *j != i && inside(polygon, probe))
            .count();
        let mut l = OutlineLoop {
            outer: depth % 2 == 0,
            pieces,
        };
        // The material on the pieces' left.
        if (l.signed_area() > 0.0) != l.outer {
            l.pieces = l.pieces.iter().rev().map(Piece::reversed).collect();
        }
        out.push(l);
    }
    out.sort_by(|a, b| {
        b.outer.cmp(&a.outer).then(
            b.signed_area()
                .abs()
                .partial_cmp(&a.signed_area().abs())
                .unwrap_or(std::cmp::Ordering::Equal),
        )
    });
    Ok(out)
}

#[cfg(test)]
#[path = "face_outline_tests.rs"]
mod tests;
