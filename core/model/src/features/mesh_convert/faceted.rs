// SPDX-License-Identifier: MIT
//! Convert Mesh's Faceted solid (mitcad#1082): a mesh body's triangles made
//! a solid of planar faces, for any closed mesh (a printed part's STL file),
//! not only a straight-extruded profile.
//!
//! 1. Vertices within the tolerance of each other are welded into one (the
//!    first of them stays where it is); vertices at the same point always
//!    weld alike. Where that would open a mesh that is closed as it is
//!    (every edge on two triangles before welding) or make it non-manifold,
//!    as close corners that no edge joins do in a fine tessellation, the
//!    mesh keeps its topology instead (mitcad#3339): only edges no longer
//!    than the tolerance collapse, shortest first, each while it leaves
//!    every edge on two triangles (its two corners have no neighbour in
//!    common but the third corners of the triangles on it), turns no
//!    triangle over and leaves every vertex within the tolerance of the
//!    one it welded into. The tolerance is then the most a vertex moves.
//! 2. Triangles that welding made degenerate (two corners the same) are
//!    left out. Of triangles on the same three vertices one stays, either
//!    way round (a triangle written twice, mitcad#3085); where such a
//!    triangle that was written both ways round makes an edge of more than
//!    two triangles, it is a wall of no thickness (two parts of the surface
//!    pressed together, or a thin fin welded flat) and leaves, with every
//!    such triangle joined to it across an edge it left open. Every edge
//!    left must be on exactly two triangles: edges of one triangle (an open
//!    mesh, with holes) and of more (non-manifold) are counted and refused.
//! 3. The triangles are turned to agree with their neighbours across every
//!    edge, each connected shell outwards (a positive volume); a mesh that
//!    cannot be oriented (with the number of edges across which it turns
//!    over onto its other side, mitcad#4291) and a shell that encloses
//!    nothing are refused. A
//!    shell inside another is a cavity of it, turned to face into the
//!    cavity, and a shell inside a cavity a solid again (mitcad#3085);
//!    shells that cross each other are refused.
//! 4. Slivers out: a triangle whose corner lies within the tolerance of
//!    its longest edge (degenerate within the tolerance, as a coarse weld
//!    leaves them) is left out and its neighbour across that edge split at
//!    the corner, where that keeps every edge on two triangles, turns no
//!    triangle over and makes no new sliver (mitcad#3085, mitcad#3476).
//! 5. Neighbouring triangles merge into one planar face while their normals
//!    lie within the angle of the first one's (the largest triangle first)
//!    and their corners within the tolerance of its plane. The face's plane
//!    lies midway between its corners along that normal or the triangles'
//!    mean normal, whichever they spread less along, so that every corner
//!    lies within the tolerance of it (mitcad#3476). A face whose loops of
//!    mesh edges cross or touch each other in that plane other than at a
//!    corner they share, or nest the wrong way (a loop other than the
//!    largest going round counter-clockwise seen from outside, or the
//!    largest clockwise), is folded over a triangle turned against it: a
//!    sliver that rounded coordinates (a file's six decimals or single
//!    precision) or the weld turned over is a face of its own, and the
//!    face around it covers it twice in its plane, so that the geometry
//!    kernel finds its boundary crossing itself (mitcad#3845). The
//!    triangles on those loops' edges then become faces of their own, and
//!    what is left of the face one face per part joined across edges,
//!    until no face is folded (a face of one triangle never is).
//! 6. Each face's boundary loops follow its triangles' edges (the outer
//!    loop first, counter-clockwise seen from outside); a run of edges
//!    between the same two faces whose inner corners lie within the
//!    tolerance of a straight line between its ends is one edge, unless
//!    that edge would cross or touch another edge of either face in the
//!    face's plane, join the same two corners as another, leave a loop
//!    of fewer than three edges (mitcad#3476) or turn its loop the other
//!    way round in the face's plane (mitcad#3845: a narrow face whose
//!    straight edges went round the other way): it is then the run's mesh
//!    edges again.
//!
//! The result is a neutral boundary ([`BoundaryBody`]) of planes and lines
//! that the kernel builds as a solid of each shell that is no cavity,
//! bounded by its cavities too.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

use crate::boundary::{BoundaryBody, BoundaryCurve, BoundaryEdge, BoundaryFace, BoundarySurface};
use crate::exchange::TriangleMesh;

/// The most triangles Faceted solid takes: a printed part's mesh of a few
/// hundred thousand triangles converts, a larger one is refused with its
/// count.
pub const MAX_TRIANGLES: usize = 500_000;

/// The angle within which neighbouring triangles merge must be more than
/// zero and at most this (radians, 30 degrees).
pub const MAX_ANGLE: f64 = std::f64::consts::PI / 6.0;

/// The longest run of mesh edges one straight edge takes.
const MAX_RUN: usize = 256;

/// A mesh made a boundary of planar faces.
#[derive(Debug, Clone, PartialEq)]
pub struct Faceted {
    pub boundary: BoundaryBody,
    /// The enclosed volume of the welded, oriented triangles (mm³), less
    /// that of the cavities.
    pub volume: f64,
    /// Their area (mm²).
    pub area: f64,
    /// Connected closed shells: each becomes a solid or a cavity of one.
    pub shells: usize,
    /// Of them cavities (shells inside another).
    pub cavities: usize,
    /// Vertices welded away (the mesh's vertices less those left).
    pub welded: usize,
    /// Triangles left out as degenerate after welding.
    pub degenerate: usize,
    /// Copies of triangles on the same three vertices left out.
    pub duplicates: usize,
    /// Triangles of walls of no thickness left out.
    pub walls: usize,
    /// Slivers left out, their neighbours split.
    pub slivers: usize,
    /// Triangles made faces of their own because the face they were in
    /// folded over a triangle turned against it in its plane (step 5,
    /// mitcad#3845).
    pub unfolded: usize,
}

type Point = [f64; 3];

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length(a: Point) -> f64 {
    dot(a, a).sqrt()
}

fn scaled(a: Point, s: f64) -> Point {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn plus(a: Point, b: Point) -> Point {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// An undirected edge's key (the smaller vertex first).
fn edge_key(a: u32, b: u32) -> u64 {
    let (lo, hi) = if a < b { (a, b) } else { (b, a) };
    (u64::from(lo) << 32) | u64::from(hi)
}

/// A directed edge's key.
pub(super) fn half_key(a: u32, b: u32) -> u64 {
    (u64::from(a) << 32) | u64::from(b)
}

/// Each vertex's welded vertex and the welded vertices' points: a vertex
/// within `tolerance` of one kept before it (the nearest) is that one.
fn weld(points: &[Point], tolerance: f64) -> (Vec<Point>, Vec<u32>) {
    let cell =
        |p: Point| -> [i64; 3] { std::array::from_fn(|i| (p[i] / tolerance).floor() as i64) };
    let mut grid: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
    let mut kept: Vec<Point> = Vec::new();
    let mut map = Vec::with_capacity(points.len());
    let limit = tolerance * tolerance;
    for p in points {
        let c = cell(*p);
        let mut best: Option<(f64, u32)> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(near) = grid.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) else {
                        continue;
                    };
                    for &k in near {
                        let d = sub(*p, kept[k as usize]);
                        let d2 = dot(d, d);
                        if d2 <= limit && best.is_none_or(|(b, _)| d2 < b) {
                            best = Some((d2, k));
                        }
                    }
                }
            }
        }
        let index = match best {
            Some((_, k)) => k,
            None => {
                let k = kept.len() as u32;
                kept.push(*p);
                grid.entry(c).or_default().push(k);
                k
            }
        };
        map.push(index);
    }
    (kept, map)
}

/// Each vertex's first vertex at the same point, and those points in the
/// order the mesh has them: welding them instead of the mesh's vertices
/// welds every vertex at one point alike (mitcad#3339).
fn same_points(points: &[Point]) -> (Vec<Point>, Vec<u32>) {
    let mut index: HashMap<[u64; 3], u32> = HashMap::with_capacity(points.len());
    let mut kept: Vec<Point> = Vec::new();
    let mut map = Vec::with_capacity(points.len());
    for p in points {
        // -0.0 and 0.0 are one point.
        let key = p.map(|c| (c + 0.0).to_bits());
        let next = kept.len() as u32;
        let k = *index.entry(key).or_insert(next);
        if k == next {
            kept.push(*p);
        }
        map.push(k);
    }
    (kept, map)
}

/// The triangles on the welded vertices (`map`), those that welding made
/// degenerate (two corners the same) left out.
fn welded_triangles(triangles: &[[u32; 3]], map: &[u32]) -> Vec<[u32; 3]> {
    triangles
        .iter()
        .map(|tri| tri.map(|v| map[v as usize]))
        .filter(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0])
        .collect()
}

/// Whether every edge is on exactly two of at least four triangles.
fn is_closed(triangles: &[[u32; 3]]) -> bool {
    triangles.len() >= 4 && edge_uses(triangles).values().all(|u| u.len() == 2)
}

/// A mesh welded (steps 1 and 2 of the module docs): its points, the
/// triangles left and how many were left out.
struct Welded {
    points: Vec<Point>,
    triangles: Vec<[u32; 3]>,
    /// Triangles left out as degenerate after welding.
    degenerate: usize,
    duplicates: usize,
    walls: usize,
}

/// The mesh welded within `tolerance`, degenerate triangles, duplicates and
/// walls of no thickness out (steps 1 and 2 of the module docs): vertices
/// within the tolerance of one kept before them are that one, unless that
/// leaves an edge on other than two triangles in a mesh whose every edge
/// is on two as it is; such a mesh keeps its topology, only its short
/// edges collapsed ([`collapse_short_edges`], mitcad#3339).
fn weld_mesh(mesh: &TriangleMesh, tolerance: f64) -> Welded {
    let count = mesh.triangles.len();
    let (same, same_map) = same_points(&mesh.vertices);
    let (points, map) = weld(&same, tolerance);
    let map: Vec<u32> = same_map.iter().map(|&s| map[s as usize]).collect();
    let welded = welded_triangles(&mesh.triangles, &map);
    let degenerate = count - welded.len();
    let (triangles, duplicates, walls) = remove_duplicates(&welded);
    let nearest = Welded {
        points,
        triangles,
        degenerate,
        duplicates,
        walls,
    };
    if is_closed(&nearest.triangles) {
        return nearest;
    }
    // The weld opened the mesh or made it non-manifold: one closed as it
    // is keeps its topology; any other is refused with the weld's counts.
    let exact = welded_triangles(&mesh.triangles, &same_map);
    let (exact_unique, duplicates, walls) = remove_duplicates(&exact);
    if !is_closed(&exact_unique) {
        return nearest;
    }
    let (points, triangles, collapsed) = collapse_short_edges(&same, &exact_unique, tolerance);
    Welded {
        points,
        triangles,
        degenerate: count - exact.len() + 2 * collapsed,
        duplicates,
        walls,
    }
}

/// Short edges collapsed (step 1 of the module docs, mitcad#3339) in a mesh
/// whose every edge is on two triangles, shortest first: an edge no longer
/// than `tolerance` becomes one vertex, the first of its two staying where
/// it is (the other if the first may not), while
/// - its two corners have no neighbour in common but the third corners of
///   the two triangles on it, and those two corners do not make a triangle
///   with each of them (the link condition: otherwise the collapse would
///   make an edge of more than two triangles, or pinch the surface);
/// - no triangle that moves turns over or loses its area;
/// - every vertex welded into the staying one lies within `tolerance` of
///   it.
///
/// The two triangles on the edge leave; every other edge stays on two
/// triangles. The points left (in the order of `points`), the triangles on
/// them and how many edges collapsed.
fn collapse_short_edges(
    points: &[Point],
    triangles: &[[u32; 3]],
    tolerance: f64,
) -> (Vec<Point>, Vec<[u32; 3]>, usize) {
    let mut tris = triangles.to_vec();
    let mut alive = vec![true; tris.len()];
    let mut around: Vec<Vec<u32>> = vec![Vec::new(); points.len()];
    for (t, tri) in tris.iter().enumerate() {
        for &v in tri {
            around[v as usize].push(t as u32);
        }
    }
    let mut merged = vec![false; points.len()];
    // How far the vertices welded into each vertex lie from it, at most.
    let mut reach = vec![0.0_f64; points.len()];
    let normal = |tri: [u32; 3]| {
        let [a, b, c] = tri.map(|v| points[v as usize]);
        cross(sub(b, a), sub(c, a))
    };
    // An edge to collapse, keyed by its length (whose bits order as the
    // length does) and its corners, the lower first.
    let short = |a: u32, b: u32| -> Option<Reverse<(u64, u32, u32)>> {
        let d = length(sub(points[a as usize], points[b as usize]));
        let (lo, hi) = if a < b { (a, b) } else { (b, a) };
        (d <= tolerance).then_some(Reverse((d.to_bits(), lo, hi)))
    };
    let mut queue: BinaryHeap<Reverse<(u64, u32, u32)>> = tris
        .iter()
        .flat_map(|tri| (0..3).filter_map(move |k| short(tri[k], tri[(k + 1) % 3])))
        .collect();
    let mut collapsed = 0;
    while let Some(Reverse((bits, a, b))) = queue.pop() {
        if merged[a as usize] || merged[b as usize] {
            continue;
        }
        for v in [a, b] {
            around[v as usize].retain(|&t| alive[t as usize]);
        }
        let on: Vec<u32> = around[a as usize]
            .iter()
            .copied()
            .filter(|&t| tris[t as usize].contains(&b))
            .collect();
        let [first, second] = on[..] else {
            continue;
        };
        let third = |t: u32| tris[t as usize].into_iter().find(|&v| v != a && v != b);
        let (Some(c), Some(e)) = (third(first), third(second)) else {
            continue;
        };
        if c == e {
            continue;
        }
        let ring = |v: u32| -> HashSet<u32> {
            around[v as usize]
                .iter()
                .flat_map(|&t| tris[t as usize])
                .filter(|&w| w != v)
                .collect()
        };
        let ring_b = ring(b);
        if ring(a)
            .iter()
            .any(|w| *w != c && *w != e && ring_b.contains(w))
        {
            continue;
        }
        let with_c_and_e = |v: u32| {
            around[v as usize].iter().any(|&t| {
                let tri = tris[t as usize];
                tri.contains(&c) && tri.contains(&e)
            })
        };
        if with_c_and_e(a) && with_c_and_e(b) {
            continue;
        }
        let d = f64::from_bits(bits);
        let Some((stay, gone, moved)) = [(a, b), (b, a)].into_iter().find_map(|(stay, gone)| {
            if d + reach[gone as usize] > tolerance {
                return None;
            }
            let moved: Vec<u32> = around[gone as usize]
                .iter()
                .copied()
                .filter(|&t| !tris[t as usize].contains(&stay))
                .collect();
            let turns = moved.iter().any(|&t| {
                let old = tris[t as usize];
                let new = old.map(|v| if v == gone { stay } else { v });
                dot(normal(old), normal(new)) <= 0.0
            });
            (!turns).then_some((stay, gone, moved))
        }) else {
            continue;
        };
        alive[first as usize] = false;
        alive[second as usize] = false;
        for &t in &moved {
            for v in &mut tris[t as usize] {
                if *v == gone {
                    *v = stay;
                }
            }
        }
        around[gone as usize].clear();
        around[stay as usize].extend(moved);
        around[stay as usize].retain(|&t| alive[t as usize]);
        merged[gone as usize] = true;
        reach[stay as usize] = reach[stay as usize].max(d + reach[gone as usize]);
        collapsed += 1;
        // The staying vertex's edges again: its neighbours changed.
        for &t in &around[stay as usize] {
            for v in tris[t as usize] {
                if v != stay {
                    queue.extend(short(stay, v));
                }
            }
        }
    }
    let mut index = vec![u32::MAX; points.len()];
    let mut kept = Vec::with_capacity(points.len() - collapsed);
    for (v, p) in points.iter().enumerate() {
        if !merged[v] {
            index[v] = kept.len() as u32;
            kept.push(*p);
        }
    }
    let triangles = tris
        .iter()
        .zip(&alive)
        .filter(|(_, alive)| **alive)
        .map(|(tri, _)| tri.map(|v| index[v as usize]))
        .collect();
    (kept, triangles, collapsed)
}

/// The triangles on each undirected edge (one, two, or more).
fn edge_uses(triangles: &[[u32; 3]]) -> HashMap<u64, Vec<u32>> {
    let mut uses: HashMap<u64, Vec<u32>> = HashMap::with_capacity(triangles.len() * 3 / 2);
    for (t, tri) in triangles.iter().enumerate() {
        for k in 0..3 {
            uses.entry(edge_key(tri[k], tri[(k + 1) % 3]))
                .or_default()
                .push(t as u32);
        }
    }
    uses
}

/// Whether triangle `tri` runs along `a` -> `b`.
fn runs_along(tri: &[u32; 3], a: u32, b: u32) -> bool {
    (0..3).any(|k| tri[k] == a && tri[(k + 1) % 3] == b)
}

/// The signed volume the triangles enclose.
fn signed_volume(points: &[Point], triangles: &[[u32; 3]], of: &[u32]) -> f64 {
    of.iter()
        .map(|&t| {
            let [a, b, c] = triangles[t as usize].map(|v| points[v as usize]);
            dot(a, cross(b, c)) / 6.0
        })
        .sum()
}

/// Whether the ray from `origin` along `dir` crosses the triangle.
fn ray_crosses(origin: Point, dir: Point, [a, b, c]: [Point; 3]) -> bool {
    let e1 = sub(b, a);
    let e2 = sub(c, a);
    let p = cross(dir, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-300 {
        return false;
    }
    let s = sub(origin, a);
    let u = dot(s, p) / det;
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    let q = cross(s, e1);
    let v = dot(dir, q) / det;
    if v < 0.0 || u + v > 1.0 {
        return false;
    }
    dot(e2, q) / det > 0.0
}

/// The box of a shell's vertices.
fn shell_box(points: &[Point], triangles: &[[u32; 3]], of: &[u32]) -> [Point; 2] {
    let mut b = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
    for &t in of {
        for v in triangles[t as usize] {
            for (i, c) in points[v as usize].iter().enumerate() {
                b[0][i] = b[0][i].min(*c);
                b[1][i] = b[1][i].max(*c);
            }
        }
    }
    b
}

/// A triangle's three edges' keys.
fn edges_of(tri: [u32; 3]) -> [u64; 3] {
    [
        edge_key(tri[0], tri[1]),
        edge_key(tri[1], tri[2]),
        edge_key(tri[2], tri[0]),
    ]
}

/// Duplicates out (step 2 of the module docs): of triangles on the same
/// three vertices the first stays, either way round; one written both
/// ways round that makes an edge of more than two triangles is a wall of
/// no thickness and leaves, with every such triangle joined to it across
/// an edge it left open. The triangles left, the copies left out and the
/// wall triangles left out.
fn remove_duplicates(triangles: &[[u32; 3]]) -> (Vec<[u32; 3]>, usize, usize) {
    let mut index: HashMap<[u32; 3], usize> = HashMap::with_capacity(triangles.len());
    let mut unique: Vec<[u32; 3]> = Vec::with_capacity(triangles.len());
    // Whether each was seen one way round and the other.
    let mut ways: Vec<[bool; 2]> = Vec::with_capacity(triangles.len());
    for tri in triangles {
        let mut key = *tri;
        key.sort_unstable();
        // The way round: the corners from the smallest on rising or not.
        let first = (0..3).min_by_key(|&k| tri[k]).unwrap_or(0);
        let way = usize::from(tri[(first + 1) % 3] > tri[(first + 2) % 3]);
        match index.entry(key) {
            std::collections::hash_map::Entry::Occupied(e) => ways[*e.get()][way] = true,
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(unique.len());
                unique.push(*tri);
                let mut seen = [false; 2];
                seen[way] = true;
                ways.push(seen);
            }
        }
    }
    let duplicates = triangles.len() - unique.len();
    let both: Vec<bool> = ways.iter().map(|w| w[0] && w[1]).collect();
    if !both.contains(&true) {
        return (unique, duplicates, 0);
    }
    let uses = edge_uses(&unique);
    let mut live: HashMap<u64, usize> = uses.iter().map(|(k, u)| (*k, u.len())).collect();
    let mut gone = vec![false; unique.len()];
    let mut stack: Vec<usize> = (0..unique.len())
        .filter(|&t| both[t] && edges_of(unique[t]).iter().any(|e| uses[e].len() > 2))
        .collect();
    let mut walls = 0;
    while let Some(t) = stack.pop() {
        if gone[t] {
            continue;
        }
        let edges = edges_of(unique[t]);
        if !edges.iter().any(|e| live[e] > 2 || live[e] == 1) {
            continue;
        }
        gone[t] = true;
        walls += 1;
        for e in &edges {
            if let Some(n) = live.get_mut(e) {
                *n -= 1;
            }
        }
        for e in &edges {
            for &u in &uses[e] {
                let u = u as usize;
                if !gone[u] && both[u] {
                    stack.push(u);
                }
            }
        }
    }
    let kept = unique
        .into_iter()
        .zip(gone)
        .filter_map(|(tri, gone)| (!gone).then_some(tri))
        .collect();
    (kept, duplicates, walls)
}

/// A triangle's width: how far its corner lies from its longest edge (0
/// for a triangle without length).
fn width_of(points: &[Point], tri: [u32; 3]) -> f64 {
    let [a, b, c] = tri.map(|v| points[v as usize]);
    let longest = length(sub(b, a))
        .max(length(sub(c, b)))
        .max(length(sub(a, c)));
    if longest <= 0.0 {
        return 0.0;
    }
    length(cross(sub(b, a), sub(c, a))) / longest
}

/// Slivers out (step 4 of the module docs) of oriented triangles, each
/// edge on two of them: a triangle whose corner lies within `tolerance` of
/// its longest edge is left out and its neighbour across that edge split
/// at the corner (the two triangles become two others on the corner and
/// the neighbour's far corner), unless the two new ones would share an
/// edge with another triangle, either would face against the neighbour,
/// or either would be a sliver itself: four corners near one line make a
/// sliver either way round, and splitting them back and forth once took
/// the whole budget below on one pair, so that no other sliver left
/// (mitcad#3476). Each split so leaves one sliver fewer. Every triangle
/// keeps its index (and so its shell); the surface moves by at most the
/// sliver's width. How many were left out.
pub(super) fn remove_slivers(
    points: &[Point],
    triangles: &mut [[u32; 3]],
    tolerance: f64,
) -> usize {
    let mut half: HashMap<u64, u32> = HashMap::with_capacity(triangles.len() * 3);
    for (t, tri) in triangles.iter().enumerate() {
        for k in 0..3 {
            half.insert(half_key(tri[k], tri[(k + 1) % 3]), t as u32);
        }
    }
    let at = |v: u32| points[v as usize];
    let mut stack: Vec<usize> = (0..triangles.len()).rev().collect();
    // A split can make another sliver; this bounds the work.
    let mut budget = 3 * triangles.len();
    let mut removed = 0;
    while let Some(t) = stack.pop() {
        if budget == 0 {
            break;
        }
        let tri = triangles[t];
        let lengths: [f64; 3] =
            std::array::from_fn(|k| length(sub(at(tri[(k + 1) % 3]), at(tri[k]))));
        let k = (0..3)
            .max_by(|&i, &j| lengths[i].total_cmp(&lengths[j]))
            .unwrap_or(0);
        let (a, b, c) = (tri[k], tri[(k + 1) % 3], tri[(k + 2) % 3]);
        if lengths[k] <= 0.0 {
            continue;
        }
        // The corner's distance from the longest edge, inside it (the
        // angles at a longest edge's ends are acute).
        let width = length(cross(sub(at(b), at(a)), sub(at(c), at(a)))) / lengths[k];
        if width > tolerance {
            continue;
        }
        let Some(&u) = half.get(&half_key(b, a)) else {
            continue;
        };
        let u = u as usize;
        let other = triangles[u];
        let Some(j) = (0..3).find(|&j| other[j] == b && other[(j + 1) % 3] == a) else {
            continue;
        };
        let x = other[(j + 2) % 3];
        if u == t
            || x == c
            || half.contains_key(&half_key(c, x))
            || half.contains_key(&half_key(x, c))
        {
            continue;
        }
        let facing = cross(sub(at(a), at(b)), sub(at(x), at(b)));
        let first = [c, a, x];
        let second = [b, c, x];
        let normal =
            |tri: [u32; 3]| cross(sub(at(tri[1]), at(tri[0])), sub(at(tri[2]), at(tri[0])));
        if dot(normal(first), facing) <= 0.0 || dot(normal(second), facing) <= 0.0 {
            continue;
        }
        if width_of(points, first) <= tolerance || width_of(points, second) <= tolerance {
            continue;
        }
        for (old, index) in [(tri, t), (other, u)] {
            for k in 0..3 {
                let key = half_key(old[k], old[(k + 1) % 3]);
                if half.get(&key) == Some(&(index as u32)) {
                    half.remove(&key);
                }
            }
        }
        triangles[t] = first;
        triangles[u] = second;
        for (new, index) in [(first, t), (second, u)] {
            for k in 0..3 {
                half.insert(half_key(new[k], new[(k + 1) % 3]), index as u32);
            }
        }
        removed += 1;
        budget -= 1;
        stack.push(u);
        stack.push(t);
    }
    removed
}

/// A face's plane (step 5 of the module docs): its unit normal and a point
/// on it. Of the first triangle's normal, within whose plane's tolerance
/// every corner of the face was merged, and the triangles' `mean` normal,
/// the one along which the corners spread the least, the plane midway
/// between the corners along it: every corner then lies within the
/// tolerance of the plane, and within half the corners' spread. (The
/// mean normal through the first triangle's corner, before mitcad#3476,
/// left corners of a large face several times the tolerance off it, and
/// the geometry kernel's tolerances of its edges and corners as large.)
fn face_plane(
    points: &[Point],
    triangles: &[[u32; 3]],
    members: &[u32],
    mean: Point,
) -> (Point, Point) {
    let spread = |n: Point| -> (f64, f64) {
        members
            .iter()
            .flat_map(|&t| triangles[t as usize])
            .map(|v| dot(points[v as usize], n))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), d| {
                (lo.min(d), hi.max(d))
            })
    };
    let seed = members
        .first()
        .map(|&t| {
            let [a, b, c] = triangles[t as usize].map(|v| points[v as usize]);
            cross(sub(b, a), sub(c, a))
        })
        .unwrap_or(mean);
    let seed_length = length(seed);
    let mut best = (mean, spread(mean));
    if seed_length > 0.0 {
        let unit = scaled(seed, 1.0 / seed_length);
        let along = spread(unit);
        if along.1 - along.0 < best.1.1 - best.1.0 {
            best = (unit, along);
        }
    }
    let (normal, (lo, hi)) = best;
    let first = points[triangles[members[0] as usize][0] as usize];
    let origin = plus(first, scaled(normal, 0.5 * (lo + hi) - dot(first, normal)));
    (normal, origin)
}

/// A face's plane as the boundary gives it: its unit normal, a point on it
/// ([`face_plane`]) and a u direction across the normal. `normals` are the
/// triangles' (not unit) normals; a face whose normals add up to no more
/// than `flat` has no area and is refused.
fn plane_of(
    points: &[Point],
    triangles: &[[u32; 3]],
    normals: &[Point],
    members: &[u32],
    flat: f64,
) -> Result<[Point; 3], String> {
    let sum = members
        .iter()
        .fold([0.0; 3], |s, &t| plus(s, normals[t as usize]));
    let m = length(sum);
    if m <= flat {
        return Err("a face of the mesh has no area (its triangles are degenerate)".to_owned());
    }
    let (normal, origin) = face_plane(points, triangles, members, scaled(sum, 1.0 / m));
    let axis = if normal[0].abs() <= normal[1].abs() && normal[0].abs() <= normal[2].abs() {
        [1.0, 0.0, 0.0]
    } else if normal[1].abs() <= normal[2].abs() {
        [0.0, 1.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    let u = cross(axis, normal);
    Ok([normal, origin, scaled(u, 1.0 / length(u))])
}

/// A face's loops of half-edges (step 6 of the module docs): each
/// half-edge `3 t + k` of a triangle `t` of the face (`members`) whose
/// twin (`across`) is in another face (`face_of`), followed around its end
/// across the face's own edges to the next such half-edge. `count` is the
/// number of triangles.
fn face_rings(
    count: usize,
    face_of: &[u32],
    members: &[u32],
    across: &impl Fn(usize) -> usize,
) -> Result<Vec<Vec<usize>>, String> {
    let boundary = |h: usize| face_of[h / 3] != face_of[across(h) / 3];
    // The boundary half-edge after `h` in its face's loop: around h's end,
    // across the face's own edges until one is on the boundary.
    let next_boundary = |h: usize| -> Result<usize, String> {
        let mut c = (h / 3) * 3 + (h % 3 + 1) % 3;
        for _ in 0..count.max(3) {
            if boundary(c) {
                return Ok(c);
            }
            let twin = across(c);
            c = (twin / 3) * 3 + (twin % 3 + 1) % 3;
        }
        Err("a face's boundary does not close".to_owned())
    };
    let mut visited: HashSet<usize> = HashSet::new();
    let mut rings = Vec::new();
    for &t in members {
        for k in 0..3 {
            let h = t as usize * 3 + k;
            if visited.contains(&h) || !boundary(h) {
                continue;
            }
            let mut ring = Vec::new();
            let mut c = h;
            loop {
                if !visited.insert(c) {
                    return Err("a face's boundary runs into another loop".to_owned());
                }
                ring.push(c);
                c = next_boundary(c)?;
                if c == h {
                    break;
                }
            }
            rings.push(ring);
        }
    }
    Ok(rings)
}

/// The triangles of a folded face (step 5 of the module docs,
/// mitcad#3845): those on the edges of its loops of mesh edges (`rings`,
/// half-edges `3 t + k`) that cross or touch another such edge in its
/// plane (normal, origin, u direction) other than at a corner they share,
/// and those on every edge of a loop that goes round the wrong way (the
/// largest loop clockwise seen from outside, another counter-clockwise).
/// None for a face whose triangles all face its way: their edges then
/// bound one region of the plane once.
pub(super) fn folded_triangles(
    points: &[Point],
    triangles: &[[u32; 3]],
    rings: &[Vec<usize>],
    [normal, origin, u_dir]: [Point; 3],
) -> Vec<u32> {
    let v_dir = cross(normal, u_dir);
    let ends = |h: usize| {
        let tri = triangles[h / 3];
        (tri[h % 3], tri[(h % 3 + 1) % 3])
    };
    let flat = |v: u32| {
        let d = sub(points[v as usize], origin);
        [dot(d, u_dir), dot(d, v_dir)]
    };
    let mut folded: Vec<u32> = Vec::new();
    // Twice each loop's area, counter-clockwise seen from outside positive.
    let areas: Vec<f64> = rings
        .iter()
        .map(|ring| {
            ring.iter()
                .map(|&h| {
                    let (a, b) = ends(h);
                    let (p, q) = (flat(a), flat(b));
                    p[0] * q[1] - q[0] * p[1]
                })
                .sum()
        })
        .collect();
    let outer = (0..rings.len()).max_by(|&i, &j| areas[i].total_cmp(&areas[j]));
    for (r, ring) in rings.iter().enumerate() {
        let wrong = if Some(r) == outer {
            areas[r] <= 0.0
        } else {
            areas[r] >= 0.0
        };
        if wrong {
            folded.extend(ring.iter().map(|&h| (h / 3) as u32));
        }
    }
    // The edges by their least u, each against those that start before it
    // ends along u.
    let mut segments: Vec<(usize, [u32; 2], [[f64; 2]; 2])> = rings
        .iter()
        .flatten()
        .map(|&h| {
            let (a, b) = ends(h);
            (h, [a, b], [flat(a), flat(b)])
        })
        .collect();
    let least = |s: &[[f64; 2]; 2]| s[0][0].min(s[1][0]);
    segments.sort_by(|s, t| least(&s.2).total_cmp(&least(&t.2)));
    for (i, &(h, [a, b], s)) in segments.iter().enumerate() {
        let most = s[0][0].max(s[1][0]);
        for &(g, [c, d], t) in &segments[i + 1..] {
            if least(&t) > most {
                break;
            }
            if a == c || a == d || b == c || b == d {
                continue;
            }
            if segments_cross(s, t) {
                folded.push((h / 3) as u32);
                folded.push((g / 3) as u32);
            }
        }
    }
    folded.sort_unstable();
    folded.dedup();
    folded
}

/// Whether two segments in a plane cross or touch.
pub(super) fn segments_cross(s: [[f64; 2]; 2], t: [[f64; 2]; 2]) -> bool {
    let apart = (0..2).any(|i| {
        s[0][i].max(s[1][i]) < t[0][i].min(t[1][i]) || t[0][i].max(t[1][i]) < s[0][i].min(s[1][i])
    });
    if apart {
        return false;
    }
    let side = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    side(s[0], s[1], t[0]) * side(s[0], s[1], t[1]) <= 0.0
        && side(t[0], t[1], s[0]) * side(t[0], t[1], s[1]) <= 0.0
}

/// The straight edges (step 6 of the module docs) that cross or touch
/// another edge of a face they bound, in its plane, other than at a corner
/// they share, join the same two corners as another, are in a loop of
/// fewer than three edges, or are in a loop that they turn the other way
/// round in the face's plane than its mesh edges go (mitcad#3845): (run,
/// piece) of each. `runs` are the runs of boundary edges,
/// `pieces` each run's edges (their first and last index along it),
/// `along` each boundary half-edge's run and index, `face_loops` the faces'
/// loops of half-edges whose ends `ends` gives, `planes` the faces' planes
/// (normal, origin, u direction). An edge of one mesh edge is never
/// returned: the mesh's own edges cross none.
pub(super) fn crossing_pieces(
    points: &[Point],
    runs: &[(Vec<u32>, bool)],
    pieces: &[Vec<(usize, usize)>],
    along: &HashMap<u64, (usize, usize)>,
    face_loops: &[Vec<Vec<usize>>],
    planes: &[[Point; 3]],
    ends: impl Fn(usize) -> (u32, u32),
) -> HashSet<(usize, usize)> {
    // Each run's piece at each of its mesh edges.
    let piece_at: Vec<Vec<usize>> = pieces
        .iter()
        .map(|run_pieces| {
            run_pieces
                .iter()
                .enumerate()
                .flat_map(|(p, &(i, j))| (i..j).map(move |_| p))
                .collect()
        })
        .collect();
    let long = |(r, p): (usize, usize)| {
        let (i, j) = pieces[r][p];
        j - i > 1
    };
    let mut crossing = HashSet::new();
    for (rings, &[normal, origin, u_dir]) in face_loops.iter().zip(planes) {
        let v_dir = cross(normal, u_dir);
        let flat = |v: u32| {
            let d = sub(points[v as usize], origin);
            [dot(d, u_dir), dot(d, v_dir)]
        };
        // Twice the area an edge from a to b sweeps about the origin.
        let swept = |a: u32, b: u32| {
            let (p, q) = (flat(a), flat(b));
            p[0] * q[1] - q[0] * p[1]
        };
        // The face's edges: their piece and their ends.
        let mut edges: Vec<((usize, usize), [u32; 2])> = Vec::new();
        for ring in rings {
            let first = edges.len();
            for &h in ring {
                let (a, b) = ends(h);
                let Some(&(r, k)) = along.get(&half_key(a, b)) else {
                    continue;
                };
                let p = piece_at[r][k];
                if edges.len() > first && edges[edges.len() - 1].0 == (r, p) {
                    continue;
                }
                // Its ends in the loop's direction, which is the run's on
                // one of its two faces only.
                let (i, j) = pieces[r][p];
                let run = &runs[r].0;
                edges.push((
                    (r, p),
                    if run[k] == a {
                        [run[i], run[j]]
                    } else {
                        [run[j], run[i]]
                    },
                ));
            }
            if edges.len() > first + 1 && edges[first].0 == edges[edges.len() - 1].0 {
                edges.pop();
            }
            // A loop of fewer than three edges has no area (mitcad#3476: a
            // sliver's two sides made two straight edges on one line).
            if edges.len() - first < 3 {
                crossing.extend(edges[first..].iter().map(|e| e.0).filter(|&e| long(e)));
                continue;
            }
            // Straight edges must leave the loop going round the way its
            // mesh edges do (mitcad#3845: a narrow face, within the
            // tolerance of the lines between its corners, whose straight
            // edges went round the other way, so that it faced inwards).
            let meshed: f64 = ring
                .iter()
                .map(|&h| {
                    let (a, b) = ends(h);
                    swept(a, b)
                })
                .sum();
            let straight: f64 = edges[first..].iter().map(|(_, [a, b])| swept(*a, *b)).sum();
            if meshed != 0.0 && meshed * straight <= 0.0 {
                crossing.extend(edges[first..].iter().map(|e| e.0).filter(|&e| long(e)));
            }
        }
        if !edges.iter().any(|e| long(e.0)) {
            continue;
        }
        let flat_edges: Vec<[[f64; 2]; 2]> = edges
            .iter()
            .map(|(_, [a, b])| [flat(*a), flat(*b)])
            .collect();
        for (s, &(piece, [a, b])) in edges.iter().enumerate() {
            if !long(piece) || crossing.contains(&piece) {
                continue;
            }
            // Another edge between the same two corners is the same line;
            // one sharing a corner meets it there only.
            let crosses = edges.iter().enumerate().any(|(t, &(_, [c, d]))| {
                t != s
                    && ((a == c && b == d)
                        || (a == d && b == c)
                        || (a != c
                            && a != d
                            && b != c
                            && b != d
                            && segments_cross(flat_edges[s], flat_edges[t])))
            });
            if crosses {
                crossing.insert(piece);
            }
        }
    }
    crossing
}

/// The mesh as a boundary of planar faces (see the module docs), welded
/// within `tolerance` (mm) and merged within `angle` (radians).
pub fn faceted_solid(mesh: &TriangleMesh, tolerance: f64, angle: f64) -> Result<Faceted, String> {
    let count = mesh.triangles.len();
    if count > MAX_TRIANGLES {
        return Err(format!(
            "the mesh has {count} triangles; Faceted solid takes at most {MAX_TRIANGLES}"
        ));
    }
    if count < 4 {
        return Err(format!(
            "the mesh has {count} triangles; a closed mesh has at least 4"
        ));
    }
    if mesh
        .triangles
        .iter()
        .flatten()
        .any(|&v| v as usize >= mesh.vertices.len())
    {
        return Err("a triangle refers to a vertex the mesh does not have".to_owned());
    }
    if mesh.vertices.iter().flatten().any(|c| !c.is_finite()) {
        return Err("a vertex of the mesh is not a finite point".to_owned());
    }

    // 1. Weld; 2. degenerate triangles and duplicates out, every edge on
    // two triangles.
    let Welded {
        points,
        mut triangles,
        degenerate,
        duplicates,
        walls,
    } = weld_mesh(mesh, tolerance);
    let welded = mesh.vertices.len() - points.len();
    if triangles.len() < 4 {
        return Err(
            "the mesh encloses no volume: after welding fewer than 4 of its triangles are \
             neither degenerate nor copies of others"
                .to_owned(),
        );
    }
    let uses = edge_uses(&triangles);
    let open = uses.values().filter(|u| u.len() == 1).count();
    let non_manifold = uses.values().filter(|u| u.len() > 2).count();
    if open > 0 && non_manifold > 0 {
        return Err(format!(
            "the mesh is open (it has holes) and not manifold after welding within {tolerance} \
             mm: edges of one triangle only: {open}, edges of more than two triangles: \
             {non_manifold}; Faceted solid needs a closed mesh in which every edge is on two \
             triangles"
        ));
    }
    if open > 0 {
        return Err(format!(
            "the mesh is open (it has holes) after welding within {tolerance} mm: edges of one \
             triangle only: {open}; Faceted solid needs a closed mesh in which every edge is on \
             two triangles"
        ));
    }
    if non_manifold > 0 {
        return Err(format!(
            "the mesh is not manifold after welding within {tolerance} mm: edges of more than \
             two triangles: {non_manifold} (parts of the surface meet at an edge, or lie closer \
             than the weld distance; a smaller weld distance keeps such parts apart); Faceted \
             solid needs a closed mesh in which every edge is on two triangles"
        ));
    }
    let n = triangles.len();

    // 3. Orientation: each triangle's neighbour across each edge.
    let neighbour = |t: usize, k: usize| -> usize {
        let tri = triangles[t];
        let on = &uses[&edge_key(tri[k], tri[(k + 1) % 3])];
        if on[0] as usize == t {
            on[1] as usize
        } else {
            on[0] as usize
        }
    };
    let mut flipped = vec![false; n];
    let mut shell_of = vec![u32::MAX; n];
    let mut shells: Vec<Vec<u32>> = Vec::new();
    // The edges across which the triangles, oriented from the first one
    // of their shell, disagree (mitcad#4291: the refusal counts them).
    let mut disagree: HashSet<u64> = HashSet::new();
    for seed in 0..n {
        if shell_of[seed] != u32::MAX {
            continue;
        }
        let id = shells.len() as u32;
        let mut members = vec![seed as u32];
        shell_of[seed] = id;
        let mut stack = vec![seed];
        while let Some(t) = stack.pop() {
            let tri = triangles[t];
            for k in 0..3 {
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                let u = neighbour(t, k);
                // The neighbour must run along b -> a once both are turned.
                let needs = runs_along(&triangles[u], a, b) != flipped[t];
                if shell_of[u] == u32::MAX {
                    flipped[u] = needs;
                    shell_of[u] = id;
                    members.push(u as u32);
                    stack.push(u);
                } else if flipped[u] != needs {
                    disagree.insert(edge_key(a, b));
                }
            }
        }
        shells.push(members);
    }
    let plural_count = disagree.len();
    if plural_count == 1 {
        return Err(
            "the mesh cannot be oriented: across 1 edge its triangles do not agree on a side \
             (a surface with one side only); Repair Mesh removes the triangles where the \
             surface turns over onto its other side"
                .to_owned(),
        );
    }
    if plural_count > 1 {
        return Err(format!(
            "the mesh cannot be oriented: across {plural_count} edges its triangles do not \
             agree on a side (a surface with one side only); Repair Mesh removes the \
             triangles where the surface turns over onto its other side"
        ));
    }
    for (t, tri) in triangles.iter_mut().enumerate() {
        if flipped[t] {
            tri.swap(1, 2);
        }
    }
    // Each shell outwards.
    let diagonal = {
        let b = shell_box(&points, &triangles, &(0..n as u32).collect::<Vec<_>>());
        length(sub(b[1], b[0])).max(f64::MIN_POSITIVE)
    };
    for members in &shells {
        let v = signed_volume(&points, &triangles, members);
        if v.abs() <= 1e-12 * diagonal.powi(3) {
            return Err("a shell of the mesh encloses no volume".to_owned());
        }
        if v < 0.0 {
            for &t in members {
                triangles[t as usize].swap(1, 2);
            }
        }
    }
    // Shells inside others: a shell inside an odd number of others is a
    // cavity of the innermost of them, turned to face into the cavity.
    let mut cavities: Vec<[usize; 2]> = Vec::new();
    if shells.len() > 1 {
        let boxes: Vec<[Point; 2]> = shells
            .iter()
            .map(|members| shell_box(&points, &triangles, members))
            .collect();
        // A direction no mesh is likely to be aligned with.
        let dir = [0.573_462_7, 0.577_140_3, 0.581_588_9];
        let mut around: Vec<Vec<usize>> = vec![Vec::new(); shells.len()];
        for (s, members) in shells.iter().enumerate() {
            let p = points[triangles[members[0] as usize][0] as usize];
            let within = |o: usize| {
                let b = boxes[o];
                (0..3).all(|i| b[0][i] <= p[i] && p[i] <= b[1][i])
            };
            for o in (0..shells.len()).filter(|&o| o != s && within(o)) {
                let crossings = shells[o]
                    .iter()
                    .filter(|&&t| {
                        ray_crosses(p, dir, triangles[t as usize].map(|v| points[v as usize]))
                    })
                    .count();
                if crossings.is_multiple_of(2) {
                    continue;
                }
                // A corner inside: all of it inside, as far as the boxes
                // tell; otherwise the shells cross.
                let (inner, outer) = (boxes[s], boxes[o]);
                if (0..3).any(|i| {
                    inner[0][i] < outer[0][i] - tolerance || inner[1][i] > outer[1][i] + tolerance
                }) {
                    return Err(
                        "shells of the mesh cross each other (parts of the surface pass \
                         through one another); Faceted solid needs shells that lie apart or \
                         wholly inside one another"
                            .to_owned(),
                    );
                }
                around[s].push(o);
            }
        }
        for (s, members) in shells.iter().enumerate() {
            let depth = around[s].len();
            if depth.is_multiple_of(2) {
                continue;
            }
            // The innermost shell around it is inside all the others.
            let outer = around[s]
                .iter()
                .copied()
                .max_by_key(|&o| around[o].len())
                .unwrap_or(s);
            if around[outer].len() + 1 != depth {
                return Err(
                    "the mesh's shells do not nest inside one another consistently; Faceted \
                     solid needs shells that lie apart or wholly inside one another"
                        .to_owned(),
                );
            }
            for &t in members {
                triangles[t as usize].swap(1, 2);
            }
            cavities.push([s, outer]);
        }
    }

    // 4. Slivers out.
    let slivers = remove_slivers(&points, &mut triangles, tolerance);
    // Solids less their cavities.
    let volume = signed_volume(&points, &triangles, &(0..n as u32).collect::<Vec<_>>());

    // The oriented half-edges: (triangle, edge) by their vertices.
    let mut half: HashMap<u64, u32> = HashMap::with_capacity(n * 3);
    for (t, tri) in triangles.iter().enumerate() {
        for k in 0..3 {
            half.insert(half_key(tri[k], tri[(k + 1) % 3]), (t * 3 + k) as u32);
        }
    }
    let across = |h: usize| -> usize {
        let tri = triangles[h / 3];
        let k = h % 3;
        half[&half_key(tri[(k + 1) % 3], tri[k])] as usize
    };

    // 5. Planar faces.
    let normals: Vec<Point> = triangles
        .iter()
        .map(|tri| {
            let [a, b, c] = tri.map(|v| points[v as usize]);
            cross(sub(b, a), sub(c, a))
        })
        .collect();
    let area: f64 = normals.iter().map(|m| length(*m) / 2.0).sum();
    let flat = 1e-12 * diagonal * diagonal;
    let cos_angle = angle.cos();
    // (A sliver left by step 4 may be a face of its own: letting slivers
    // join a neighbouring face whatever their normal folded faces where a
    // sliver turned against its neighbours, and their loops crossed in their
    // plane, mitcad#3476; step 6 keeps such a face three edges.)
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| length(normals[b]).total_cmp(&length(normals[a])));
    let mut face_of = vec![u32::MAX; n];
    let mut faces: Vec<Vec<u32>> = Vec::new();
    for &seed in &order {
        if face_of[seed] != u32::MAX {
            continue;
        }
        let id = faces.len() as u32;
        let m = length(normals[seed]);
        let unit = if m > flat {
            scaled(normals[seed], 1.0 / m)
        } else {
            [0.0; 3]
        };
        let origin = points[triangles[seed][0] as usize];
        let fits = |u: usize| {
            if m <= flat {
                return false; // a degenerate seed stays alone
            }
            let mu = length(normals[u]);
            (mu <= flat || dot(normals[u], unit) >= cos_angle * mu)
                && triangles[u]
                    .iter()
                    .all(|&v| dot(sub(points[v as usize], origin), unit).abs() <= tolerance)
        };
        face_of[seed] = id;
        let mut members = vec![seed as u32];
        let mut stack = vec![seed];
        while let Some(t) = stack.pop() {
            for k in 0..3 {
                let u = across(t * 3 + k) / 3;
                if face_of[u] == u32::MAX && fits(u) {
                    face_of[u] = id;
                    members.push(u as u32);
                    stack.push(u);
                }
            }
        }
        faces.push(members);
    }

    // Folded faces (mitcad#3845): the triangles on their crossing or wrongly
    // nested loops become faces of their own, and what is left of each such
    // face one face per part joined across edges, until no face is folded.
    // A triangle without area stays in its face (alone it would be a face
    // without area), and no face gives up its last triangle.
    let mut unfolded = 0;
    let mut check: Vec<usize> = (0..faces.len()).collect();
    while !check.is_empty() {
        let mut out: Vec<u32> = Vec::new();
        for &f in &check {
            if faces[f].len() < 2 {
                continue;
            }
            let rings = face_rings(n, &face_of, &faces[f], &across)?;
            let plane = plane_of(&points, &triangles, &normals, &faces[f], flat)?;
            out.extend(
                folded_triangles(&points, &triangles, &rings, plane)
                    .into_iter()
                    .filter(|&t| length(normals[t as usize]) > flat),
            );
        }
        out.sort_unstable();
        out.dedup();
        let mut left: HashMap<usize, usize> = HashMap::new();
        let mut changed: Vec<usize> = Vec::new();
        for t in out {
            let f = face_of[t as usize] as usize;
            let count = left.entry(f).or_insert_with(|| faces[f].len());
            if *count < 2 {
                continue;
            }
            *count -= 1;
            changed.push(f);
            face_of[t as usize] = faces.len() as u32;
            faces.push(vec![t]);
            unfolded += 1;
        }
        changed.sort_unstable();
        changed.dedup();
        check.clear();
        for f in changed {
            let members: Vec<u32> = faces[f]
                .iter()
                .copied()
                .filter(|&t| face_of[t as usize] as usize == f)
                .collect();
            // Its parts joined across edges, the first (with the face's
            // first triangle left) keeping the face.
            let mut seen: HashSet<u32> = HashSet::new();
            let mut parts: Vec<Vec<u32>> = Vec::new();
            for &t in &members {
                if !seen.insert(t) {
                    continue;
                }
                let mut part = vec![t];
                let mut stack = vec![t];
                while let Some(u) = stack.pop() {
                    for k in 0..3 {
                        let w = (across(u as usize * 3 + k) / 3) as u32;
                        if face_of[w as usize] as usize == f && seen.insert(w) {
                            part.push(w);
                            stack.push(w);
                        }
                    }
                }
                parts.push(part);
            }
            let mut parts = parts.into_iter();
            faces[f] = parts.next().unwrap_or_default();
            check.push(f);
            for part in parts {
                let id = faces.len();
                for &t in &part {
                    face_of[t as usize] = id as u32;
                }
                faces.push(part);
                check.push(id);
            }
        }
    }
    let boundary_he = |h: usize| face_of[h / 3] != face_of[across(h) / 3];

    // 6. Each face's loops of half-edges.
    let start_of = |h: usize| triangles[h / 3][h % 3];
    let end_of = |h: usize| triangles[h / 3][(h % 3 + 1) % 3];
    let mut face_loops: Vec<Vec<Vec<usize>>> = Vec::with_capacity(faces.len());
    for members in &faces {
        face_loops.push(face_rings(n, &face_of, members, &across)?);
    }

    // Runs of edges between corners: a vertex on other than two boundary
    // edges is a corner; so is the first vertex of a closed run.
    let mut links: HashMap<u32, Vec<u32>> = HashMap::new();
    for h in 0..n * 3 {
        let (a, b) = (start_of(h), end_of(h));
        if a < b && boundary_he(h) {
            links.entry(a).or_default().push(b);
            links.entry(b).or_default().push(a);
        }
    }
    let corner = |v: u32| links.get(&v).is_none_or(|l| l.len() != 2);
    let mut used: HashSet<u64> = HashSet::new();
    let mut runs: Vec<(Vec<u32>, bool)> = Vec::new();
    let walk = |start: u32, first: u32, used: &mut HashSet<u64>| -> Vec<u32> {
        let mut run = vec![start, first];
        used.insert(edge_key(start, first));
        let (mut prev, mut cur) = (start, first);
        while !corner(cur) && cur != start {
            let l = &links[&cur];
            let next = if l[0] == prev { l[1] } else { l[0] };
            if !used.insert(edge_key(cur, next)) {
                break;
            }
            run.push(next);
            prev = cur;
            cur = next;
        }
        run
    };
    let mut starts: Vec<u32> = links.keys().copied().collect();
    starts.sort_unstable();
    for &v in &starts {
        if !corner(v) {
            continue;
        }
        let mut ends = links[&v].clone();
        ends.sort_unstable();
        for w in ends {
            if !used.contains(&edge_key(v, w)) {
                runs.push((walk(v, w, &mut used), false));
            }
        }
    }
    for &v in &starts {
        let w = links[&v][0];
        if !corner(v) && !used.contains(&edge_key(v, w)) {
            runs.push((walk(v, w, &mut used), true));
        }
    }

    // The faces' planes: midway between their corners (normal, origin and
    // u direction).
    let mut planes: Vec<[Point; 3]> = Vec::with_capacity(faces.len());
    for members in &faces {
        planes.push(plane_of(&points, &triangles, &normals, members, flat)?);
    }

    // Straight edges along the runs: each run's pieces (their first and
    // last index along it).
    let straight = |run: &[u32], i: usize, e: usize| -> bool {
        let a = points[run[i] as usize];
        let b = points[run[e] as usize];
        let d = sub(b, a);
        let l2 = dot(d, d);
        if l2 <= 0.0 {
            return false;
        }
        run[i + 1..e].iter().all(|&v| {
            let p = sub(points[v as usize], a);
            let s = dot(p, d) / l2;
            s > 0.0 && s < 1.0 && length(sub(p, scaled(d, s))) <= tolerance
        })
    };
    let mut pieces: Vec<Vec<(usize, usize)>> = runs
        .iter()
        .map(|(run, closed)| {
            let last = run.len() - 1;
            let mut pieces = Vec::new();
            let mut i = 0;
            while i < last {
                let mut j = i + 1;
                while j < last && j - i < MAX_RUN && straight(run, i, j + 1) {
                    j += 1;
                }
                pieces.push((i, j));
                i = j;
            }
            // A closed run keeps at least three edges.
            if *closed && pieces.len() < 3 {
                pieces = (0..last).map(|k| (k, k + 1)).collect();
            }
            pieces
        })
        .collect();
    // A straight edge that would cross another edge of either of its faces
    // in the face's plane goes back to its mesh edges, which cross none
    // (mitcad#3476: a run beside another part of a face's boundary, within
    // the tolerance of it, made the face's boundary cross itself), and so
    // does one that would join the same two corners as another edge of a
    // face or leave a loop of fewer than three edges (a sliver's two
    // sides); until none does.
    let mut along: HashMap<u64, (usize, usize)> = HashMap::new();
    for (r, (run, _)) in runs.iter().enumerate() {
        for k in 0..run.len() - 1 {
            along.insert(half_key(run[k], run[k + 1]), (r, k));
            along.insert(half_key(run[k + 1], run[k]), (r, k));
        }
    }
    loop {
        let crossing =
            crossing_pieces(&points, &runs, &pieces, &along, &face_loops, &planes, |h| {
                (start_of(h), end_of(h))
            });
        if crossing.is_empty() {
            break;
        }
        for (r, run_pieces) in pieces.iter_mut().enumerate() {
            if !crossing.iter().any(|&(c, _)| c == r) {
                continue;
            }
            *run_pieces = run_pieces
                .iter()
                .enumerate()
                .flat_map(|(p, &(i, j))| {
                    if crossing.contains(&(r, p)) {
                        (i..j).map(|k| (k, k + 1)).collect()
                    } else {
                        vec![(i, j)]
                    }
                })
                .collect();
        }
    }

    // The edges, and each half-edge's edge.
    let mut vertex_index: HashMap<u32, usize> = HashMap::new();
    let mut boundary = BoundaryBody::default();
    let mut edge_of: HashMap<u64, (usize, bool)> = HashMap::new();
    let mut vertex = |v: u32, body: &mut BoundaryBody| -> usize {
        *vertex_index.entry(v).or_insert_with(|| {
            body.vertices.push(points[v as usize]);
            body.vertices.len() - 1
        })
    };
    for ((run, _), run_pieces) in runs.iter().zip(&pieces) {
        for &(i, j) in run_pieces {
            let (a, b) = (run[i], run[j]);
            let start = vertex(a, &mut boundary);
            let end = vertex(b, &mut boundary);
            let d = sub(points[b as usize], points[a as usize]);
            let l = length(d);
            let index = boundary.edges.len();
            boundary.curves.push(BoundaryCurve::Line {
                origin: points[a as usize],
                dir: scaled(d, 1.0 / l),
            });
            boundary.edges.push(BoundaryEdge {
                curve: index,
                range: [0.0, l],
                vertices: [start, end],
            });
            for k in i..j {
                edge_of.insert(half_key(run[k], run[k + 1]), (index, true));
                edge_of.insert(half_key(run[k + 1], run[k]), (index, false));
            }
        }
    }

    // The faces: their planes, loops of edges, the outer one first.
    let mut face_shell = Vec::with_capacity(faces.len());
    for (f, members) in faces.iter().enumerate() {
        let [normal, origin, u_dir] = planes[f];
        boundary.surfaces.push(BoundarySurface::Plane {
            origin,
            normal,
            u_dir,
        });
        // The loops by their area seen from outside: the largest outer.
        let mut loops: Vec<(f64, Vec<(usize, bool)>)> = Vec::new();
        for ring in &face_loops[f] {
            let p0 = points[start_of(ring[0]) as usize];
            let mut twice = 0.0;
            for &h in ring {
                let a = sub(points[start_of(h) as usize], p0);
                let b = sub(points[end_of(h) as usize], p0);
                twice += dot(cross(a, b), normal);
            }
            let mut coedges: Vec<(usize, bool)> = Vec::new();
            for &h in ring {
                let Some(&e) = edge_of.get(&half_key(start_of(h), end_of(h))) else {
                    return Err("an edge of a face's boundary has no curve".to_owned());
                };
                if coedges.last() != Some(&e) {
                    coedges.push(e);
                }
            }
            if coedges.len() > 1 && coedges.first() == coedges.last() {
                coedges.pop();
            }
            loops.push((twice, coedges));
        }
        loops.sort_by(|a, b| b.0.total_cmp(&a.0));
        boundary.faces.push(BoundaryFace {
            surface: f,
            reversed: false,
            loops: loops.into_iter().map(|(_, l)| l).collect(),
        });
        face_shell.push(shell_of[members[0] as usize] as usize);
    }
    boundary.shells = vec![Vec::new(); shells.len()];
    for (f, s) in face_shell.into_iter().enumerate() {
        boundary.shells[s].push(f);
    }
    let cavity_count = cavities.len();
    boundary.cavities = cavities;
    Ok(Faceted {
        boundary,
        volume,
        area,
        shells: shells.len(),
        cavities: cavity_count,
        welded,
        degenerate,
        duplicates,
        walls,
        slivers,
        unfolded,
    })
}
