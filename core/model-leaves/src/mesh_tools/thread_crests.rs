// SPDX-License-Identifier: MIT
//! The crests of modelled threads on a mesh (mitcad#6749, Print Appearance).
//!
//! A modelled thread whose crest lies on the face it is cut into leaves the
//! crests as they are: pieces of that cylinder under its own name. A thread
//! along part of the face leaves even one face for its crests and the plain
//! rest, as the last crest runs on into it. So a crest is found by where it
//! is:
//!
//! - **The grooves' edges.** Where a groove's flank cuts through a cylinder
//!   its edge is a helix about the cylinder's axis: a straight, slanting line
//!   on the unrolled face. Nothing else a thread makes has such an edge there:
//!   the flat end of a groove, a chamfer's cone and an undercut meet the
//!   cylinder along a circle, and where a threaded hole comes out through the
//!   side of a shaft the edges are curved.
//! - **The thread's length.** From the lowest to the highest point of those
//!   edges the face is crests, all the way round ([`thread_crests`]).
//! - **The cut.** Of a face with a plain rest the triangles are divided where
//!   the thread ends, and the crests get a number of their own
//!   ([`cut_crests`]). No point moves.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::f64::consts::{PI, TAU};

use mitcad_vec3::{dot, sub};

use super::relief::round_axes;
use super::{Point, TriangleMesh, centroid, edge_key, edge_triangles, repair, size};

/// An edge that rises less than this (mm) in all runs round the cylinder.
const LEVEL: f64 = 1e-4;
/// How far (radians, the mean along it) an edge may turn from its own
/// direction and still be straight.
const STRAIGHT: f64 = 0.03;
/// An edge steeper than this (radians) runs along the axis: no thread's.
const STEEP: f64 = 80.0 * PI / 180.0;
/// Of a thread's lead: threads nearer to each other are one.
const APART: f64 = 0.5;
/// Of a thread's lead: a plain rest shorter than this belongs to the crests.
const REST: f64 = 0.25;
/// How near (mm) to the thread's end a point lies on it.
const ON_END: f64 = 1e-6;

/// A cylindrical face: a point of its axis, the axis' unit direction, its
/// radius.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoundFace {
    pub origin: Point,
    pub axis: Point,
    pub radius: f64,
}

/// From where to where along the axis (a point's product with the axis'
/// direction) a face is crests.
pub type Threaded = (f64, f64);

/// The faces of a mesh with a thread's crests ([`thread_crests`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ThreadCrests {
    /// Those that are crests and nothing else.
    pub whole: BTreeSet<u32>,
    /// Those with a plain rest, and where along them the threads are.
    pub parts: BTreeMap<u32, Vec<Threaded>>,
}

/// A mesh whose crests have numbers of their own ([`cut_crests`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CutCrests {
    pub mesh: TriangleMesh,
    /// Each triangle's face; the crests of a part from `count` on.
    pub faces: Vec<u32>,
    /// The face each of those numbers is a part of.
    pub of: Vec<u32>,
    /// The area of those crests, and how many triangles they have.
    pub area: f64,
    pub triangles: usize,
}

/// A groove's edge on a cylinder: its steps round it and along it.
struct Edge {
    steps: Vec<(f64, f64)>,
    low: f64,
    high: f64,
}

impl Edge {
    /// How far the thread rises in a turn (mm) round a cylinder of this
    /// radius where the edge is a helix; None for other edges.
    fn lead(&self, radius: f64) -> Option<f64> {
        let (round, along) = self
            .steps
            .iter()
            .fold((0.0, 0.0), |sum, s| (sum.0 + s.0, sum.1 + s.1));
        let slope = along.atan2(round);
        if along.abs() < LEVEL || slope.abs() > STEEP {
            return None;
        }
        let (mut length, mut turned) = (0.0, 0.0);
        for (round, along) in &self.steps {
            let step = round.hypot(*along);
            length += step;
            turned += step * (along.atan2(*round) - slope).abs();
        }
        (turned <= STRAIGHT * length).then(|| TAU * radius * slope.tan().abs())
    }
}

/// The mesh's points with the shared ones joined, its triangles by them
/// (none without an area by that) and their faces.
fn welded(mesh: &TriangleMesh, of: &[u32]) -> (Vec<Point>, Vec<[u32; 3]>, Vec<u32>) {
    let tolerance = (1e-9 * size(&mesh.vertices)).max(1e-9);
    let (points, map) = repair::weld(&mesh.vertices, tolerance);
    let (triangles, faces) = mesh
        .triangles
        .iter()
        .zip(of)
        .map(|(t, f)| (t.map(|v| map[v as usize]), *f))
        .filter(|(t, _)| t[0] != t[1] && t[1] != t[2] && t[2] != t[0])
        .unzip();
    (points, triangles, faces)
}

/// Where the faces of a mesh are crests of modelled threads. `of`: each
/// triangle's face; `round`: the cylinders that may have crests, by their
/// faces; `grooves`: whether each face is one that a thread made, neither a
/// plane nor a cylinder (a groove's flank).
pub fn thread_crests(
    mesh: &TriangleMesh,
    of: &[u32],
    round: &[Option<RoundFace>],
    grooves: &[bool],
) -> ThreadCrests {
    let mut out = ThreadCrests::default();
    if !grooves.contains(&true) || round.iter().all(Option::is_none) {
        return out;
    }
    let (points, triangles, faces) = welded(mesh, of);
    let cylinder = |f: u32| round.get(f as usize).copied().flatten();
    let groove = |f: u32| grooves.get(f as usize).copied().unwrap_or(false);
    let sides = edge_triangles(&triangles);
    // Each groove face's edges on each cylinder, and how far that reaches.
    let mut edges: BTreeMap<(u32, u32), Edge> = BTreeMap::new();
    let mut reach: BTreeMap<u32, Threaded> = BTreeMap::new();
    for (t, corners) in triangles.iter().enumerate() {
        let Some(at) = cylinder(faces[t]) else {
            continue;
        };
        let (x, y) = round_axes(at.axis);
        let place = |v: u32| {
            let d = sub(points[v as usize], at.origin);
            (dot(d, y).atan2(dot(d, x)), dot(points[v as usize], at.axis))
        };
        let along = reach
            .entry(faces[t])
            .or_insert((f64::INFINITY, f64::NEG_INFINITY));
        for v in corners {
            let z = place(*v).1;
            *along = (along.0.min(z), along.1.max(z));
        }
        for k in 0..3 {
            let (a, b) = (corners[k], corners[(k + 1) % 3]);
            let other = match sides.get(&edge_key(a, b)).map(Vec::as_slice) {
                Some(&[s, u]) => faces[if s == t { u } else { s }],
                _ => continue,
            };
            if !groove(other) {
                continue;
            }
            let (from, to) = (place(a), place(b));
            let turn = to.0 - from.0;
            let turn = (turn - TAU * (turn / TAU).round()) * at.radius;
            let rise = to.1 - from.1;
            let edge = edges.entry((faces[t], other)).or_insert(Edge {
                steps: Vec::new(),
                low: f64::INFINITY,
                high: f64::NEG_INFINITY,
            });
            // All the same way round.
            edge.steps.push(if turn < 0.0 {
                (-turn, -rise)
            } else {
                (turn, rise)
            });
            edge.low = edge.low.min(from.1).min(to.1);
            edge.high = edge.high.max(from.1).max(to.1);
        }
    }
    let mut found: BTreeMap<u32, Vec<(Threaded, f64)>> = BTreeMap::new();
    for ((face, _), edge) in &edges {
        if let Some(lead) = cylinder(*face).and_then(|at| edge.lead(at.radius)) {
            let spans = found.entry(*face).or_default();
            spans.push(((edge.low, edge.high), lead));
        }
    }
    for (face, mut spans) in found {
        // A thread's turns together; one at the other end by itself.
        spans.sort_by(|a, b| a.0.0.total_cmp(&b.0.0));
        let mut threads: Vec<(Threaded, f64)> = Vec::new();
        for (span, lead) in spans {
            match threads.last_mut() {
                Some((last, widest)) if span.0 <= last.1 + APART * lead.max(*widest) => {
                    last.1 = last.1.max(span.1);
                    *widest = widest.max(lead);
                }
                _ => threads.push((span, lead)),
            }
        }
        let (low, high) = reach[&face];
        let threads: Vec<Threaded> = threads
            .into_iter()
            .map(|((from, to), lead)| {
                (
                    if from - low < REST * lead { low } else { from },
                    if high - to < REST * lead { high } else { to },
                )
            })
            .collect();
        if threads.iter().any(|(from, to)| *from <= low && *to >= high) {
            out.whole.insert(face);
        } else {
            out.parts.insert(face, threads);
        }
    }
    out
}

/// The mesh with the crests of `parts` ([`ThreadCrests::parts`], those
/// wanted) under numbers of their own, from `count` on: triangles across a
/// thread's end divided there, and with them those that share the edges. The
/// mesh keeps its shape, and is as closed as it was.
pub fn cut_crests(
    mesh: &TriangleMesh,
    of: &[u32],
    round: &[Option<RoundFace>],
    parts: &BTreeMap<u32, Vec<Threaded>>,
    count: u32,
) -> CutCrests {
    let (mut points, mut triangles, mut faces) = welded(mesh, of);
    let near = ON_END.max(1e-8 * size(&points));
    let parts: BTreeMap<u32, (Point, &Vec<Threaded>)> = parts
        .iter()
        .filter_map(|(f, threads)| {
            let at = round.get(*f as usize).copied().flatten()?;
            Some((*f, (at.axis, threads)))
        })
        .collect();
    // A triangle across several ends is divided at one after the other.
    let most = 1 + 2 * parts.values().map(|p| p.1.len()).sum::<usize>();
    for _ in 0..most {
        let mut cuts: HashMap<(u32, u32), u32> = HashMap::new();
        for (t, f) in triangles.iter().zip(&faces) {
            let Some((axis, threads)) = parts.get(f) else {
                continue;
            };
            for k in 0..3 {
                let key = edge_key(t[k], t[(k + 1) % 3]);
                if cuts.contains_key(&key) {
                    continue;
                }
                let (p, q) = (points[key.0 as usize], points[key.1 as usize]);
                let (from, to) = (dot(p, *axis), dot(q, *axis));
                let (low, high) = (from.min(to) + near, from.max(to) - near);
                let end = threads
                    .iter()
                    .flat_map(|(a, b)| [*a, *b])
                    .find(|end| (low..high).contains(end));
                if let Some(end) = end {
                    let s = (end - from) / (to - from);
                    cuts.insert(key, points.len() as u32);
                    points.push(std::array::from_fn(|i| p[i] + (q[i] - p[i]) * s));
                }
            }
        }
        if cuts.is_empty() {
            break;
        }
        let mut divided = Vec::with_capacity(triangles.len() + 2 * cuts.len());
        let mut kept = Vec::with_capacity(divided.capacity());
        for (t, f) in triangles.iter().zip(&faces) {
            divide(*t, &cuts, &mut divided);
            kept.resize(divided.len(), *f);
        }
        (triangles, faces) = (divided, kept);
    }
    let mut out = CutCrests {
        of: parts.keys().copied().collect(),
        ..CutCrests::default()
    };
    for (t, f) in triangles.iter().zip(&mut faces) {
        let face = *f;
        let Some((axis, threads)) = parts.get(&face) else {
            continue;
        };
        let corners = t.map(|v| points[v as usize]);
        let z = dot(centroid(&corners), *axis);
        if threads.iter().any(|(from, to)| (*from..=*to).contains(&z)) {
            let part = out.of.iter().position(|of| *of == face).unwrap_or(0);
            *f = count + part as u32;
            out.area += super::area(&corners);
            out.triangles += 1;
        }
    }
    out.mesh = TriangleMesh {
        vertices: points,
        triangles,
    };
    out.faces = faces;
    out
}

/// The triangle by the points on its edges (`cuts`), the same way round.
fn divide(t: [u32; 3], cuts: &HashMap<(u32, u32), u32>, out: &mut Vec<[u32; 3]>) {
    let on: [Option<u32>; 3] =
        std::array::from_fn(|k| cuts.get(&edge_key(t[k], t[(k + 1) % 3])).copied());
    // Turned so that the edges with a point come first: the first alone, or
    // the first and the last.
    let turned = |first: usize| -> [u32; 3] { std::array::from_fn(|k| t[(first + k) % 3]) };
    match on {
        [None, None, None] => out.push(t),
        [Some(m), Some(n), Some(o)] => {
            out.extend([[t[0], m, o], [m, t[1], n], [o, n, t[2]], [m, n, o]]);
        }
        _ => {
            let (first, m, last) = match on {
                [Some(m), None, last] => (0, m, last),
                [last, Some(m), None] => (1, m, last),
                [None, last, Some(m)] => (2, m, last),
                _ => return,
            };
            let [a, b, c] = turned(first);
            match last {
                None => out.extend([[a, m, c], [m, b, c]]),
                Some(n) => out.extend([[a, m, n], [m, b, c], [m, c, n]]),
            }
        }
    }
}

#[cfg(test)]
#[path = "thread_crests_tests.rs"]
mod thread_crests_tests;
