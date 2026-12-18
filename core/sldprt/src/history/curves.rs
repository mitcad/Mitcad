// SPDX-License-Identifier: MIT
//! Helices and composite curves, and the paths sweeps run along
//! (mitcad#2930).
//!
//! A helix (`moHelix_c`) and a composite curve (`moCompositeCurve_c`)
//! keep their curves in their own spans as XT transmits of wire bodies (the
//! partition's block id, then zlib pieces): a helix as one B-spline, a
//! composite curve as its pieces (lines, arcs, the helix's B-spline), in
//! one transmit or several *(the private corpus' three helices and one
//! composite curve)*.
//!
//! - A helix becomes MitCad's fixed helix path (`{"helix": …}`,
//!   `reference/core.md` "Paths"): its axis is found from the stored curve (the
//!   tips of its unit tangents lie on a circle square to the axis, its
//!   points seen along the axis on a circle about it; the sketch before it
//!   need not lie square to the axis), its turns and their sense the angle
//!   the curve goes round that axis, its rise the curve's from end to end.
//!   The stored curve has to lie on that helix within the import's
//!   tolerance (one of constant pitch and radius).
//! - A composite curve becomes fixed curves joined end to end
//!   (`{"fixed_curves": …}`): each stored piece as a line, an arc or a
//!   B-spline, in the order they join.
//!
//! A sweep (`moSweep_c`, `moSweepCut_c`) names its profile's sketch and
//! then its path (a sketch, a helix or a composite curve) by the features'
//! ids: `00×12`, the u32 id and the u32 stamp of the feature *(the corpus'
//! four sweeps along helices, composite curves and sketches)*.
//!
//! Lengths of the paths are in millimetres, the model's.

use mitcad_asm::brep::{Body, Curve};
use serde_json::{Value, json};

use super::archive;

type V = [f64; 3];

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn unit(a: V) -> Option<V> {
    let n = dot(a, a).sqrt();
    (n > 1e-12).then(|| a.map(|x| x / n))
}
fn distance(a: V, b: V) -> f64 {
    let d = sub(a, b);
    dot(d, d).sqrt()
}

/// How far (mm) the stored curve may lie from the helix it is taken for,
/// and how near two pieces' ends must be to join: the import's geometric
/// tolerance.
const TOLERANCE: f64 = 0.01;

/// The wire bodies' edges kept in `stream[from..to]` (mm).
pub fn wires(stream: &[u8], from: usize, to: usize) -> Vec<Body> {
    let to = to.min(stream.len());
    if from >= to {
        return Vec::new();
    }
    crate::container::xt_transmits(&stream[from..to])
        .into_iter()
        .filter_map(Result::ok)
        .filter_map(|data| mitcad_xt::XtFile::parse(&data).ok())
        .map(|file| mitcad_xt::convert::edges(&file, &mitcad_xt::Options::default()).0)
        .filter(|b| !b.edges.is_empty())
        .collect()
}

/// An edge's ends in the order it runs (mm).
fn ends(body: &Body, edge: usize) -> Option<(V, V)> {
    let e = body.edges.get(edge)?;
    let c = body.curves.get(e.curve)?;
    Some((c.eval(e.t[0]), c.eval(e.t[1])))
}

/// The solution of the 3 × 3 system `a x = b` (None when it is singular).
fn solve3(a: [[f64; 3]; 3], b: V) -> Option<V> {
    let det = |m: [[f64; 3]; 3]| dot(m[0], cross(m[1], m[2]));
    let d = det(a);
    if d.abs() < 1e-300 {
        return None;
    }
    Some(std::array::from_fn(|k| {
        let mut m = a;
        for (row, &bv) in m.iter_mut().zip(&b) {
            row[k] = bv;
        }
        det(m) / d
    }))
}

/// The axis of a helix through its points (a point on it and its unit
/// direction), by least squares: the tips of its unit tangents lie on a
/// circle in a plane square to the axis (the plane's normal: the
/// direction they vary least along), and its points seen along the axis
/// on a circle about it (an algebraic circle fit). Least squares, not
/// three samples: a stored spline's tangents wobble about the helix's
/// *(a rational spline of nine turns: three samples tilted the axis by
/// 3 mrad, the fit is within 1e-6)*.
fn helix_axis(points: &[V]) -> Option<(V, V)> {
    let n = points.len();
    if n < 8 {
        return None;
    }
    let tangents: Vec<V> = (1..n - 1)
        .filter_map(|k| unit(sub(points[k + 1], points[k - 1])))
        .collect();
    let count = tangents.len() as f64;
    let mean: V = std::array::from_fn(|i| tangents.iter().map(|t| t[i]).sum::<f64>() / count);
    let mut cov = [[0.0; 3]; 3];
    for t in &tangents {
        let d = sub(*t, mean);
        for (i, row) in cov.iter_mut().enumerate() {
            for (j, c) in row.iter_mut().enumerate() {
                *c += d[i] * d[j];
            }
        }
    }
    // The direction of least spread: inverse power iteration.
    for (i, row) in cov.iter_mut().enumerate() {
        row[i] += 1e-12;
    }
    let mut axis = unit([1.0, 1.0, 1.0])?;
    for _ in 0..60 {
        axis = unit(solve3(cov, axis)?)?;
    }
    // The points seen along the axis: x² + y² = 2 cx x + 2 cy y + k.
    let e1 = unit(if axis[2].abs() < 0.9 {
        [axis[1], -axis[0], 0.0]
    } else {
        [0.0, axis[2], -axis[1]]
    })?;
    let e2 = cross(axis, e1);
    let flat: Vec<(f64, f64)> = points.iter().map(|p| (dot(*p, e1), dot(*p, e2))).collect();
    let mut s = [[0.0; 3]; 3];
    let mut b = [0.0; 3];
    for &(x, y) in &flat {
        let row = [x, y, 1.0];
        let rhs = x * x + y * y;
        for ((srow, bv), ri) in s.iter_mut().zip(b.iter_mut()).zip(row) {
            for (c, rj) in srow.iter_mut().zip(row) {
                *c += ri * rj;
            }
            *bv += ri * rhs;
        }
    }
    let [cx2, cy2, _] = solve3(s, b)?;
    let (cx, cy) = (cx2 / 2.0, cy2 / 2.0);
    Some(([0, 1, 2].map(|i| cx * e1[i] + cy * e2[i]), axis))
}

/// A helix's stored curve as MitCad's fixed helix (mm), its axis found
/// from the curve itself.
pub fn helix_path(wires: &[Body]) -> Result<Value, String> {
    let [body] = wires else {
        return Err("its curve was not read".into());
    };
    let [edge] = &body.edges[..] else {
        return Err("its curve is not one piece".into());
    };
    let curve = &body.curves[edge.curve];
    let (start, end) = ends(body, 0).ok_or("its curve was not read")?;
    let samples = 4096;
    let points: Vec<V> = (0..=samples)
        .map(|k| curve.eval(edge.t[0] + (edge.t[1] - edge.t[0]) * k as f64 / samples as f64))
        .collect();
    let (centre, normal) = helix_axis(&points).ok_or("its curve has no axis it turns about")?;
    let rise = dot(sub(end, start), normal);
    if rise.abs() < TOLERANCE {
        return Err("a flat spiral is not translated yet".into());
    }
    // The axis along the way the helix rises.
    let axis = if rise > 0.0 {
        normal
    } else {
        normal.map(|x| -x)
    };
    let foot = |p: V| {
        let h = dot(sub(p, centre), axis);
        [0, 1, 2].map(|i| centre[i] + h * axis[i])
    };
    let centre = foot(start);
    let radial = sub(start, centre);
    let radius = dot(radial, radial).sqrt();
    let x = unit(radial).ok_or("its curve starts on its axis")?;
    let y = cross(axis, x);
    // The angle it goes round the axis, counter-clockwise positive.
    let samples = 4096;
    let angle_of = |p: V| {
        let r = sub(p, foot(p));
        dot(r, y).atan2(dot(r, x))
    };
    // Each sample's angle so far (unwrapped), its distance from the axis
    // and its height above the start.
    let mut turned = 0.0;
    let mut last = 0.0;
    let mut path = Vec::with_capacity(samples + 1);
    for k in 0..=samples {
        let t = edge.t[0] + (edge.t[1] - edge.t[0]) * k as f64 / samples as f64;
        let p = curve.eval(t);
        let a = angle_of(p);
        if k > 0 {
            let mut d = a - last;
            while d > std::f64::consts::PI {
                d -= std::f64::consts::TAU;
            }
            while d < -std::f64::consts::PI {
                d += std::f64::consts::TAU;
            }
            turned += d;
        }
        last = a;
        path.push((turned, distance(p, foot(p)), dot(sub(p, start), axis)));
    }
    if turned.abs() < 1e-6 {
        return Err("its curve does not go round its axis".into());
    }
    let height = rise.abs();
    let pitch = std::f64::consts::TAU * height / turned;
    // The stored curve on that helix, within the tolerance: at its radius,
    // risen by the pitch for the angle it has turned (the curve's own
    // parameter need not follow the angle).
    if path.iter().any(|&(angle, r, h)| {
        (r - radius).abs() > TOLERANCE
            || (h - pitch * angle / std::f64::consts::TAU).abs() > TOLERANCE
    }) {
        return Err("its curve is not a helix of one pitch and radius: not translated yet".into());
    }
    Ok(
        json!({"helix": {"center": centre, "axis": axis, "x_axis": x, "radius": radius,
        "pitch": pitch, "start_angle": 0.0, "end_angle": turned}}),
    )
}

/// A piece of a composite curve as MitCad's fixed curve, run from its
/// start (`forward`) or its end.
fn fixed_curve(body: &Body, edge: usize, forward: bool) -> Result<Value, String> {
    let e = &body.edges[edge];
    let (a, b) = ends(body, edge).ok_or("a piece of it was not read")?;
    let (from, to) = if forward { (a, b) } else { (b, a) };
    Ok(match &body.curves[e.curve] {
        Curve::Line { .. } => json!({"type": "line", "start": from, "end": to}),
        Curve::Ellipse {
            center,
            normal,
            major_dir,
            major,
            minor,
        } => {
            let (t0, t1) = if forward {
                (e.t[0], e.t[1])
            } else {
                (e.t[1], e.t[0])
            };
            json!({"type": "conic", "center": center, "normal": normal, "x_axis": major_dir,
                   "major": major, "minor": minor, "start": t0, "end": t1, "closed": false})
        }
        Curve::BSpline(s) => {
            let mut knots = Vec::new();
            for (k, m) in s.knots.iter().zip(&s.mults) {
                knots.extend(std::iter::repeat_n(*k, *m));
            }
            let (lo, hi) = (
                knots.get(s.degree).copied().unwrap_or(0.0),
                knots
                    .get(knots.len().saturating_sub(s.degree + 1))
                    .copied()
                    .unwrap_or(0.0),
            );
            if s.periodic || (e.t[0] - lo).abs() > 1e-9 || (e.t[1] - hi).abs() > 1e-9 {
                return Err("a piece of it is part of a longer spline: not translated yet".into());
            }
            let mut poles = s.poles.clone();
            let mut weights = s.weights.clone();
            if !forward {
                poles.reverse();
                if let Some(w) = weights.as_mut() {
                    w.reverse();
                }
                knots = knots.iter().rev().map(|k| lo + hi - k).collect();
            }
            let mut v = json!({"type": "spline", "degree": s.degree, "poles": poles,
                               "knots": knots});
            if let Some(w) = weights {
                v["weights"] = json!(w);
            }
            v
        }
        _ => return Err("a piece of it is neither a line, an arc nor a spline".into()),
    })
}

/// A composite curve's stored pieces as MitCad's fixed curves joined end
/// to end, from the end only one piece reaches.
pub fn composite_path(wires: &[Body]) -> Result<Value, String> {
    let pieces: Vec<(usize, usize)> = wires
        .iter()
        .enumerate()
        .flat_map(|(w, b)| (0..b.edges.len()).map(move |e| (w, e)))
        .collect();
    if pieces.is_empty() {
        return Err("its curves were not read".into());
    }
    let ends_of = |(w, e): (usize, usize)| ends(&wires[w], e);
    let mut all = Vec::new();
    for &p in &pieces {
        all.push(ends_of(p).ok_or("a piece of it was not read")?);
    }
    // The start: an end no other piece reaches (a closed chain: any).
    let touches = |p: V, skip: usize| {
        all.iter().enumerate().any(|(k, (a, b))| {
            k != skip && (distance(*a, p) < TOLERANCE || distance(*b, p) < TOLERANCE)
        })
    };
    let (first, forward) = (0..pieces.len())
        .flat_map(|k| [(k, true), (k, false)])
        .find(|&(k, fwd)| {
            let start = if fwd { all[k].0 } else { all[k].1 };
            !touches(start, k)
        })
        .unwrap_or((0, true));
    let mut used = vec![false; pieces.len()];
    let mut order = vec![(first, forward)];
    used[first] = true;
    let mut at = if forward { all[first].1 } else { all[first].0 };
    while order.len() < pieces.len() {
        let next = (0..pieces.len()).filter(|&k| !used[k]).find_map(|k| {
            if distance(all[k].0, at) < TOLERANCE {
                Some((k, true))
            } else if distance(all[k].1, at) < TOLERANCE {
                Some((k, false))
            } else {
                None
            }
        });
        let Some((k, fwd)) = next else {
            return Err("its pieces do not join end to end".into());
        };
        used[k] = true;
        at = if fwd { all[k].1 } else { all[k].0 };
        order.push((k, fwd));
    }
    let mut curves = Vec::new();
    for (k, fwd) in order {
        let (w, e) = pieces[k];
        curves.push(fixed_curve(&wires[w], e, fwd)?);
    }
    Ok(json!({"fixed_curves": curves}))
}

/// The features a sweep's span names, in order: each `00×12 <u32 id>
/// <u32 stamp>` whose id is one of `ids` (the earlier features').
pub fn named_features(stream: &[u8], from: usize, to: usize, ids: &[u32]) -> Vec<u32> {
    let to = to.min(stream.len());
    let mut out = Vec::new();
    let mut at = from;
    while let Some(q) = archive::find(&stream[..to], &[0; 12], at) {
        // The id ends the run of zeros: it starts at the first byte that is
        // not zero, or up to three before (an id whose low bytes are zero).
        let Some(first) = (q + 12..to).find(|&k| stream[k] != 0) else {
            break;
        };
        let found = (0..4)
            .filter_map(|back| first.checked_sub(back))
            .find_map(|k| {
                let id = archive::u32_at(stream, k)?;
                let stamp = archive::u32_at(stream, k + 4)?;
                (ids.contains(&id) && id != u32::MAX && stamp > 0x4000_0000 && stamp != u32::MAX)
                    .then_some(id)
            });
        if let Some(id) = found {
            out.push(id);
        }
        at = first + 4;
    }
    out
}
