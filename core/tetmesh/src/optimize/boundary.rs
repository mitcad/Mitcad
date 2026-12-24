// SPDX-License-Identifier: MIT
//! The mesh's worst elements where the smoothing, the flips and the splits
//! of [`super`] do not reach them (mitcad#5949).
//!
//! What held them: their bad edges lay on curved or free-form faces, or had
//! an element with a curved edge round them, and [`super::flip_and_split`] splits a
//! boundary edge only on plane faces among straight elements; their corners
//! lay on free-form faces, whose nodes never moved; or an edge of a corner
//! had been kept straight for its elements' validity, which fixed both its
//! ends. Three operations reach them:
//!
//! - [`split`]: a boundary edge of a weak element is split on any face or
//!   on the curve between two, the new node on the face's exact surface,
//!   the curve or the reference triangulation, both boundary triangles
//!   split with it, the new boundary edges curved as the old one was.
//! - The nodes of free-form faces move on the reference triangulation
//!   ([`facet_freedom`], [`polyline_freedom`], [`put_back`]), in the
//!   smoothing too.
//! - [`lift`]: the corners of the worst elements move for the worst element
//!   round them (the sum of the radius ratios to the power -[`POWER`], which
//!   the worst dominates far more than the smoothing's inverse), those at
//!   an edge kept straight too: that edge's mid node goes along by half the
//!   move, so that it stays as straight as it was; and those on a curve
//!   between two faces that touch along it ([`arcs`]).
//!
//! The worst by the radius ratio are taken for it alone, then the worst by
//! the dihedral angles, where these are not clear of every reference mesh's,
//! for the angles ([`Aim`]). For both at once the two held each other: the
//! worst radius ratio rose less than for itself alone.
//!
//! Every element an operation leaves with a curved edge is valid by
//! FieldCraft's certified test, and no measure of the elements it changes
//! gets worse beyond the body's worst ([`Floors`]). A node on a
//! free-form face does not move to where its edges cut further across the
//! face ([`bulge`]).

use std::collections::HashMap;

use fieldcraft_mesh::quality::{Validity, element_validity};
use fieldcraft_mesh::tet::geometry::AnalyticSurface;
use fieldcraft_model::ElementKind;
use mitcad_fea::mesh::{TET10_EDGES, TET10_FACES};
use mitcad_vec3::{self as v3, Vec3};

use super::goal::{CLEAR_BLUNT, CLEAR_SHARP, FLIP_GAIN, Floors, Form, Place};
use super::quiet::{Quiet, corners_key, together};
use super::{
    DIFFERENCE, Freedom, MAX_SPLIT_RING, MIN_CURVE_SINE, Run, SNAPPED, SPLIT_BELOW, SPLIT_STEPS,
    Shape, WORST_SPLITS, arcs, basis, corners4, curved, form, forms, free_moves, key3, on_curve,
    valid,
};
use crate::fieldcraft::project;
use crate::hash::{IdMap, IdSet};
use crate::onto::FACETS;
use crate::volume::{BoundaryTriangle, MeshError, VolumeMesh};

/// The most passes of [`lift`] over the worst elements at the end.
pub(super) const LIFT_PASSES: usize = 4;

/// The power of the inverse radius ratio whose sum [`descend`] lowers: an
/// element at half another's radius ratio counts 64 times as much.
const POWER: i32 = 6;

/// Steps of steepest descent per node of [`lift`].
pub(super) const LIFT_STEPS: usize = 6;

/// The halvings of a step's line search: finer than the smoothing's, as a
/// node held by its worst element often has only a little room.
const HALVINGS: usize = 10;

/// An edge on a free-form face may cut across it by this much of its length
/// wherever its ends move: the sagitta of an arc of 22.5°, an element at the
/// default of four per quarter turn.
const FLAT: f64 = 0.05;

/// The parts of its way a lifted node tries where the whole leaves a curved
/// element invalid.
const LIFT_PARTS: [f64; 3] = [1.0, 0.5, 0.25];

/// What the worst elements' own moves and splits raise.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Aim {
    /// The worst radius ratio.
    Ratio,
    /// The smallest and largest dihedral angles that are not clear of every
    /// reference mesh's ([`CLEAR_SHARP`], [`CLEAR_BLUNT`]).
    Angles,
}

impl Aim {
    /// The measure it raises.
    fn level(self, form: Form) -> f64 {
        match self {
            Aim::Ratio => form.ratio,
            Aim::Angles => form.clearance(),
        }
    }

    /// What an element adds to the sum a node's descent lowers: the inverse
    /// radius ratio to the power [`POWER`], and for the angles those of
    /// both, each over the clear one.
    fn cost(self, form: Form) -> f64 {
        let ratio = form.ratio.powi(-POWER);
        match self {
            Aim::Ratio => ratio,
            Aim::Angles => {
                ratio
                    + (form.sharp / CLEAR_SHARP).powi(-POWER)
                    + (form.blunt / CLEAR_BLUNT).powi(-POWER)
            }
        }
    }

    /// The floors in a mesh of these measures: the pass for the angles makes
    /// none worse anywhere that is not clear.
    fn floors(self, body: &Place, care: super::Care) -> Floors {
        let floors = Floors::of(body, care);
        match self {
            Aim::Ratio => floors,
            Aim::Angles => floors.for_angles(),
        }
    }
}

/// The normal of the triangle `t`, twice its area long.
pub(super) fn twice_area(t: [Vec3; 3]) -> Vec3 {
    v3::cross(v3::sub(t[1], t[0]), v3::sub(t[2], t[0]))
}

/// The freedom of a node inside free-form face `f` whose triangles' normals
/// sum to `normal`.
pub(super) fn facet_freedom(f: u32, normal: Option<&Vec3>) -> Freedom {
    match normal.and_then(|n| v3::unit(*n)) {
        Some(n) => Freedom::Facets(f, n),
        None => Freedom::Fixed,
    }
}

/// The freedom of node `n` on the edge between faces `f` and `g`, one of
/// them free-form: from its one neighbour on that edge toward the other.
pub(super) fn polyline_freedom(
    mesh: &VolumeMesh,
    n: usize,
    (f, g): (u32, u32),
    boundary_neighbours: &IdMap<usize, Vec<usize>>,
    faces: &IdMap<usize, Vec<u32>>,
) -> Freedom {
    let mut on: Vec<usize> = boundary_neighbours
        .get(&n)
        .into_iter()
        .flatten()
        .copied()
        .filter(|w| {
            faces
                .get(w)
                .is_some_and(|l| l.contains(&f) && l.contains(&g))
        })
        .collect();
    on.sort_unstable();
    match on[..] {
        [a, b] => between(mesh.nodes[n], mesh.nodes[a], mesh.nodes[b])
            .map_or(Freedom::Fixed, |(d, lo, hi)| {
                Freedom::Polyline(f, g, d, lo, hi)
            }),
        _ => Freedom::Fixed,
    }
}

/// The unit direction from `a` to `b` and where they lie along it from `at`,
/// which must lie between them.
fn between(at: Vec3, a: Vec3, b: Vec3) -> Option<(Vec3, f64, f64)> {
    let d = v3::unit(v3::sub(b, a))?;
    let (lo, hi) = (v3::dot(v3::sub(a, at), d), v3::dot(v3::sub(b, at), d));
    (lo < 0.0 && hi > 0.0).then_some((d, lo, hi))
}

/// The unit directions a node with `freedom` moves in at `p`; none where
/// they are not defined (an analytic surface's normal, two surfaces meeting
/// at a small angle).
pub(super) fn directions(shape: &Shape, freedom: Freedom, p: Vec3) -> Option<Vec<Vec3>> {
    match freedom {
        Freedom::Surface(f) => {
            let normal = analytic_of(shape, f)?.normal_at(p)?;
            Some(basis(Freedom::Plane(normal)))
        }
        Freedom::Curve(f, g, ..) => Some(vec![tangent(shape, (f, g), p)?]),
        Freedom::Arc(_, _, arc) => Some(vec![arc.tangent(p)?]),
        other => Some(basis(other)),
    }
}

/// `q` put back where a node with `freedom` that started at `at` may be:
/// onto its surface, curve or reference triangulation, and between its
/// neighbours on a line or a curve; none where that fails. `length` is the
/// size of the edges there.
pub(super) fn put_back(
    shape: &Shape,
    freedom: Freedom,
    at: Vec3,
    length: f64,
    q: Vec3,
) -> Option<Vec3> {
    let within = |t: f64, lo: f64, hi: f64| t > 0.9 * lo && t < 0.9 * hi;
    match freedom {
        Freedom::Surface(f) => project(&analytic_of(shape, f)?, q),
        Freedom::Curve(f, g, lo, hi) => {
            let q = on_curve(&analytic_of(shape, f)?, &analytic_of(shape, g)?, q, length)?;
            // Measured along the curve's tangent where the node started.
            let t = v3::dot(v3::sub(q, at), tangent(shape, (f, g), at)?);
            within(t, lo, hi).then_some(q)
        }
        Freedom::Line(d, lo, hi) => {
            let t = v3::dot(v3::sub(q, at), d);
            Some(v3::add_scaled(at, d, t.clamp(0.9 * lo, 0.9 * hi)))
        }
        Freedom::Facets(f, _) => shape.reference?.on_face(f, q),
        Freedom::Polyline(f, g, d, lo, hi) => {
            let q = shape.reference?.on_edge(f, g, q)?;
            within(v3::dot(v3::sub(q, at), d), lo, hi).then_some(q)
        }
        Freedom::Arc(f, g, arc) => {
            let q = arc.put(shape, (f, g), length, q)?;
            let (lo, hi, t) = arc.spans(at, q)?;
            within(t, lo, hi).then_some(q)
        }
        Freedom::Free | Freedom::Plane(_) | Freedom::Fixed => Some(q),
    }
}

/// [`put_back`] for a node that started at `at` and stays `off` from its
/// surface or curve: `q` as far beside it as that.
fn put_beside(
    shape: &Shape,
    freedom: Freedom,
    (at, off): (Vec3, Vec3),
    length: f64,
    q: Vec3,
) -> Option<Vec3> {
    let place = put_back(shape, freedom, v3::sub(at, off), length, v3::sub(q, off))?;
    Some(v3::add(place, off))
}

/// From its place on its curved surface, curve or reference triangulation to
/// where a node of `mesh` with `freedom` lies, at `at`; none when it is there.
/// The volume mesher and the splits leave a node off its face where an
/// element would be bad with it there ([`crate::curved::snap_vertices`]).
fn off_place(
    mesh: &VolumeMesh,
    shape: &Shape,
    freedom: Freedom,
    at: Vec3,
    length: f64,
) -> Option<Vec3> {
    let near = match freedom {
        Freedom::Surface(_) | Freedom::Curve(..) | Freedom::Arc(..) => SNAPPED * length,
        Freedom::Facets(..) | Freedom::Polyline(..) => FACETS * mesh.size,
        Freedom::Free | Freedom::Plane(_) | Freedom::Line(..) | Freedom::Fixed => return None,
    };
    let off = v3::sub(at, put_back(shape, freedom, at, length, at)?);
    (v3::norm(off) > near).then_some(off)
}

fn analytic_of(shape: &Shape, f: u32) -> Option<AnalyticSurface> {
    shape.surfaces.get(f as usize).copied().flatten()
}

/// How far the edges of a node on a free-form face cut across it.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Bulge {
    /// The largest distance of their middles from the face or its edge.
    depth: f64,
    /// [`FLAT`] of the longest of them.
    flat: f64,
}

impl Bulge {
    /// Whether the node may move from where this is to where its edges are
    /// `after`.
    pub(super) fn allows(self, after: Self) -> bool {
        after.depth <= self.depth.max(after.flat)
    }
}

/// The [`Bulge`] of the boundary edges on free-form faces at node `n` were it
/// at `at`, `star` the elements round it; none for a node of another freedom than theirs. On
/// an exact surface the edges' curved mid nodes hold them to it; here they
/// are at the edges' middles until the mesh is finished, and by the
/// elements' straight shapes alone a node could slide round a bend until its
/// edges cut across it, too far for the finish to curve them back. The
/// farthest node of a body of 74 free-form faces was 0.76 mm off its face
/// before their nodes moved, 2.28 mm after (mitcad#5949).
pub(super) fn bulge(
    mesh: &VolumeMesh,
    shape: &Shape,
    star: &[usize],
    (n, at): (usize, Vec3),
    freedom: Freedom,
) -> Bulge {
    let mut out = Bulge::default();
    let Some(reference) = shape
        .reference
        .filter(|_| matches!(freedom, Freedom::Facets(..) | Freedom::Polyline(..)))
    else {
        return out;
    };
    let mut seen: Vec<usize> = Vec::new();
    for &e in star {
        for other in corners4(&mesh.elements[e]) {
            if other == n || seen.contains(&other) {
                continue;
            }
            seen.push(other);
            let Some(&(f, g)) = shape.edge_face.get(&(n.min(other), n.max(other))) else {
                continue;
            };
            if !(shape.loose(f) || shape.loose(g)) {
                continue;
            }
            let (a, b) = (at, mesh.nodes[other]);
            let middle = v3::scale(v3::add(a, b), 0.5);
            let on = if f == g {
                reference.on_face(f, middle)
            } else {
                reference.on_edge(f, g, middle)
            };
            if let Some(q) = on {
                out.depth = out.depth.max(v3::distance(middle, q));
                out.flat = out.flat.max(FLAT * v3::distance(a, b));
            }
        }
    }
    out
}

/// The unit tangent at `p` of the curve where two analytic faces meet.
fn tangent(shape: &Shape, (f, g): (u32, u32), p: Vec3) -> Option<Vec3> {
    let (sf, sg) = (analytic_of(shape, f)?, analytic_of(shape, g)?);
    v3::unit_above(
        v3::cross(sf.normal_at(p)?, sg.normal_at(p)?),
        MIN_CURVE_SINE,
    )
}

/// The elements round a moving node: each one's corners' places and which
/// of them is the node.
pub(super) type Star = [([Vec3; 4], usize)];

/// The elements `star` round node `n` of `mesh`.
pub(super) fn places(mesh: &VolumeMesh, star: &[usize], n: usize) -> Vec<([Vec3; 4], usize)> {
    star.iter()
        .filter_map(|&e| {
            let c = corners4(&mesh.elements[e]);
            Some((c.map(|x| mesh.nodes[x]), c.iter().position(|&x| x == n)?))
        })
        .collect()
}

/// The sum of [`Aim::cost`] over `star` with its node at `p`, and the
/// elements' measures; none when an element would be flat or turned over.
fn measure(star: &Star, p: Vec3, aim: Aim) -> Option<(f64, Place)> {
    let (mut sum, mut there) = (0.0, Place::of([]));
    for &(mut x, k) in star {
        x[k] = p;
        let shape = form(&x);
        if shape.least().is_nan() || shape.least() <= 1e-9 {
            return None;
        }
        sum += aim.cost(shape);
        there.add(shape);
    }
    Some((sum, there))
}

/// The mean edge of the elements of `star`, its node at `p`.
pub(super) fn mean_edge(star: &Star, p: Vec3) -> f64 {
    let (mut sum, mut count) = (0.0, 0usize);
    for &(mut x, k) in star {
        x[k] = p;
        for [i, j] in TET10_EDGES {
            sum += v3::distance(x[i], x[j]);
            count += 1;
        }
    }
    sum / count.max(1) as f64
}

/// Where the node of `star` at `at` goes: up to `steps` steps of steepest
/// descent of [`measure`]'s sum within its freedom with a backtracking line
/// search, each kept only when `floors` allow what it does to the elements;
/// with their measures there. It goes as far beside its surface or curve as
/// `off` says, onto it for zero ([`put_beside`]). None when an element is flat
/// or turned over at the start.
pub(super) fn descend(
    shape: &Shape,
    freedom: Freedom,
    star: &Star,
    (at, off): (Vec3, Vec3),
    steps: usize,
    (aim, floors): (Aim, &Floors),
) -> Option<(Vec3, Place)> {
    let (mut e0, mut now) = measure(star, at, aim)?;
    let length = mean_edge(star, at);
    if !(length > 0.0 && length.is_finite()) {
        return None;
    }
    let h = DIFFERENCE * length;
    let onto = |q: Vec3| put_beside(shape, freedom, (at, off), length, q);
    let mut p = at;
    for _ in 0..steps {
        let Some(dirs) = directions(shape, freedom, p) else {
            break;
        };
        let mut g = [0.0; 3];
        let mut known = true;
        for &d in &dirs {
            let sum_at = |t: f64| {
                onto(v3::add_scaled(p, d, t))
                    .and_then(|q| measure(star, q, aim))
                    .map(|(sum, _)| sum)
            };
            let (Some(ep), Some(em)) = (sum_at(h), sum_at(-h)) else {
                known = false;
                break;
            };
            g = v3::add_scaled(g, d, (ep - em) / (2.0 * h));
        }
        let Some(down) = v3::unit_above(g, 0.0).filter(|_| known) else {
            break;
        };
        // A first step of a fifth of the mean edge.
        let mut step = 0.2 * length;
        let mut taken = false;
        for _ in 0..HALVINGS {
            if let Some(q) = onto(v3::add_scaled(p, down, -step))
                && let Some((e1, new)) = measure(star, q, aim)
                && e1 < e0
                && floors.allows(&new, &now)
            {
                (p, e0, now) = (q, e1, new);
                taken = true;
                break;
            }
            step *= 0.5;
        }
        if !taken {
            break;
        }
    }
    Some((p, now))
}

/// The weak ones of a mesh's elements of these shapes by what `aim` raises,
/// the worst first: the [`WORST_SPLITS`] worst, and for the radius ratio
/// every one below [`SPLIT_BELOW`]; none above the floor of the radius
/// ratio, where raising an element's own only costs the mean, or with clear
/// angles.
pub(super) fn weak_elements(forms: &[Form], aim: Aim, floors: &Floors) -> Vec<usize> {
    let (limit, all_below) = match aim {
        Aim::Ratio => (floors.ratio, SPLIT_BELOW),
        Aim::Angles => (1.0, 0.0),
    };
    let mut ranked: Vec<(f64, usize)> = forms
        .iter()
        .enumerate()
        .map(|(e, shape)| (aim.level(*shape), e))
        .filter(|&(level, _)| level < limit)
        .collect();
    let order = |x: &(f64, usize), y: &(f64, usize)| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1));
    if ranked.len() > WORST_SPLITS {
        // The worst ones to the front, in no order, then the weak ones.
        ranked.select_nth_unstable_by(WORST_SPLITS - 1, order);
        let rest = ranked.split_off(WORST_SPLITS);
        ranked.extend(rest.into_iter().filter(|&(level, _)| level < all_below));
    }
    ranked.sort_unstable_by(order);
    ranked.into_iter().map(|(_, e)| e).collect()
}

/// The elements at each corner of the elements `weak`: a few of the mesh's,
/// so that the maps of the others are not built.
pub(super) fn round_corners(mesh: &VolumeMesh, weak: &[usize]) -> IdMap<usize, Vec<usize>> {
    let mut marked = vec![false; mesh.nodes.len()];
    for &e in weak {
        for n in corners4(&mesh.elements[e]) {
            marked[n] = true;
        }
    }
    let mut round: IdMap<usize, Vec<usize>> = IdMap::default();
    for (e, element) in mesh.elements.iter().enumerate() {
        for n in corners4(element) {
            if marked[n] {
                round.entry(n).or_default().push(e);
            }
        }
    }
    round
}

/// The signature of all elements at the corners of element `e`, one of those
/// [`round_corners`] was made for: every edge's elements are among them.
pub(super) fn round_element(mesh: &VolumeMesh, round: &IdMap<usize, Vec<usize>>, e: usize) -> u64 {
    corners4(&mesh.elements[e])
        .iter()
        .filter_map(|n| round.get(n))
        .fold(0, |sum: u64, list| sum.wrapping_add(together(mesh, list)))
}

/// Moves the corners of the weak elements ([`weak_elements`]) by what `aim`
/// raises for the worst element round each, up to `passes` times over;
/// returns the moves. A corner with an edge kept straight moves too, with
/// that edge ([`follow`]). One that `quiet` says did not move with the same
/// round it is left out.
pub(super) fn lift(
    mesh: &mut VolumeMesh,
    run: &Run,
    aim: Aim,
    passes: usize,
    quiet: &mut Quiet,
) -> Result<usize, MeshError> {
    let shape = Shape::new(mesh, run.surfaces, run.reference);
    let mut moves = 0;
    for _ in 0..passes {
        run.control.check()?;
        let shapes = forms(mesh);
        let floors = aim.floors(&Place::of(shapes.iter().copied()), run.care);
        let weak = weak_elements(&shapes, aim, &floors);
        if weak.is_empty() {
            break;
        }
        let round = round_corners(mesh, &weak);
        let mut freedom = free_moves(mesh, run.surfaces, &shape);
        arcs::free(mesh, &shape, &mut freedom);
        let mut seen: IdSet<usize> = IdSet::default();
        let mut moved = 0;
        for &e in &weak {
            for n in corners4(&mesh.elements[e]) {
                if !seen.insert(n) || matches!(freedom[n], Freedom::Fixed) {
                    continue;
                }
                let star = &round[&n];
                let signature = together(mesh, star);
                if quiet.lifted.in_vain(&(n, aim), signature, floors) {
                    continue;
                }
                if lift_node(mesh, &shape, star, n, freedom[n], (aim, &floors)) {
                    moved += 1;
                } else {
                    quiet.lifted.remember((n, aim), signature, floors);
                }
            }
        }
        moves += moved;
        if moved == 0 {
            break;
        }
    }
    Ok(moves)
}

/// Moves node `n`, `star` the elements round it, for the worst of them;
/// whether it moved. A node off its surface goes onto it with its move, or,
/// where that is no better, as far beside it as it is: it was left off
/// because an element would be bad with it there, so every step that also
/// put it there cost more than it gained, and the node stayed where it was
/// with the elements round it, though a better place was a slide away. All
/// five bodies of the comparison that were worse than the reference had such
/// nodes, and none of the 42 without one was (mitcad#5949). Once the elements
/// round it are better, it often goes onto its surface too
/// ([`super::snap_again`]).
fn lift_node(
    mesh: &mut VolumeMesh,
    shape: &Shape,
    star: &[usize],
    n: usize,
    freedom: Freedom,
    (aim, floors): (Aim, &Floors),
) -> bool {
    let at = mesh.nodes[n];
    let places = places(mesh, star, n);
    let Some((e0, now)) = measure(&places, at, aim) else {
        return false;
    };
    let length = mean_edge(&places, at);
    let beside = off_place(mesh, shape, freedom, at, length);
    for off in [Some([0.0; 3]), beside].into_iter().flatten() {
        let from = (at, off);
        let Some((to, _)) = descend(shape, freedom, &places, from, LIFT_STEPS, (aim, floors))
        else {
            continue;
        };
        if to == at {
            continue;
        }
        for part in LIFT_PARTS {
            let q = if part < 1.0 {
                let q = v3::add_scaled(at, v3::sub(to, at), part);
                put_beside(shape, freedom, from, length, q)
            } else {
                Some(to)
            };
            if let Some(q) = q
                && let Some((e1, new)) = measure(&places, q, aim)
                && e1 < e0
                && floors.allows(&new, &now)
                && follow(mesh, shape, star, n, q, freedom)
            {
                return true;
            }
        }
    }
    false
}

/// Node `n` at `to`, its edges' mid nodes with it: one that is where it
/// belongs goes where it belongs now, one that is not (its edge kept
/// straighter for its elements' validity) by half the move. Kept when
/// every element of `star`, those round the node, is valid and its edges on
/// a free-form face cut no further across it ([`bulge`]); otherwise all is
/// put back. Whether it was kept.
fn follow(
    mesh: &mut VolumeMesh,
    shape: &Shape,
    star: &[usize],
    n: usize,
    to: Vec3,
    freedom: Freedom,
) -> bool {
    let from = mesh.nodes[n];
    let before = bulge(mesh, shape, star, (n, from), freedom);
    let half = v3::scale(v3::sub(to, from), 0.5);
    let mut old: HashMap<usize, Vec3> = HashMap::from([(n, from)]);
    let mut placed = true;
    for &e in star {
        let element = mesh.elements[e];
        for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
            let other = match (element[*i], element[*j]) {
                (a, b) if a == n => b,
                (a, b) if b == n => a,
                _ => continue,
            };
            let mid = element[4 + k];
            if old.contains_key(&mid) {
                continue;
            }
            let (at, end) = (mesh.nodes[mid], mesh.nodes[other]);
            let belonged = shape
                .mid(n, other, from, end)
                .is_some_and(|q| v3::distance(at, q) <= SNAPPED * v3::distance(from, end));
            let place = if belonged {
                shape.mid(n, other, to, end)
            } else {
                Some(v3::add(at, half))
            };
            old.insert(mid, at);
            match place {
                Some(q) => mesh.nodes[mid] = q,
                None => placed = false,
            }
        }
    }
    mesh.nodes[n] = to;
    if placed
        && before.allows(bulge(mesh, shape, star, (n, to), freedom))
        && star.iter().all(|&e| valid(mesh, e))
    {
        return true;
    }
    for (m, p) in old {
        mesh.nodes[m] = p;
    }
    false
}

/// A boundary edge's split: what replaces the elements round it.
struct Split {
    /// The lowest of the new elements by what it is for ([`Aim::level`]).
    worst: f64,
    /// The nodes added past the mesh's: the edge's new node first, then the
    /// new edges' mid nodes.
    nodes: Vec<Vec3>,
    /// The elements round the edge and the ones in their place, two each.
    old: Vec<usize>,
    new: Vec<[usize; 10]>,
    /// The two boundary triangles along the edge and the four in their
    /// place, by their corners, with their faces.
    old_sides: Vec<[usize; 3]>,
    new_sides: Vec<([usize; 3], u32)>,
    /// New boundary edges left straight where they belong on a curved
    /// surface, for their elements' validity, less the edge itself when it
    /// was one.
    straightened: usize,
}

/// Splits a boundary edge of each weak element ([`weak_elements`]), by the
/// radius ratio and then by the angles, where that raises the lowest round
/// the edge of what it is weak by, the edge that raises it most, by a new
/// node on the edge's face or between its two ([`split_edge`]); returns how
/// many. The edges on plane faces among straight elements are
/// [`super::flip_and_split`]'s. An element `quiet` says had no such edge
/// with the same round it is left out.
pub(super) fn split(mesh: &mut VolumeMesh, run: &Run, quiet: &mut Quiet) -> usize {
    let shapes = forms(mesh);
    let body = Place::of(shapes.iter().copied());
    // Each with what it is weak by, its floors and what is round it as the
    // pass begins.
    let mut weak: Vec<(usize, Aim, Floors, u64)> = [Aim::Ratio, Aim::Angles]
        .into_iter()
        .flat_map(|aim| {
            let floors = aim.floors(&body, run.care);
            weak_elements(&shapes, aim, &floors)
                .into_iter()
                .map(move |e| (e, aim, floors, 0))
        })
        .collect();
    let round = round_corners(mesh, &weak.iter().map(|w| w.0).collect::<Vec<_>>());
    for (e, _, _, signature) in &mut weak {
        *signature = round_element(mesh, &round, *e);
    }
    weak.retain(|&(e, aim, floors, signature)| {
        let key = (corners_key(&mesh.elements[e]), aim);
        !quiet.split_on_faces.in_vain(&key, signature, floors)
    });
    if weak.is_empty() {
        return 0;
    }
    let shape = Shape::new(mesh, run.surfaces, run.reference);
    let mut tags: IdMap<[usize; 3], u32> = mesh
        .boundary
        .iter()
        .map(|b| (side(&mesh.elements[b.element], b.local), b.face))
        .collect();
    // The elements whose places hold new ones, with their corners before
    // (its own for one added): an edge one of them was round is left for the
    // next round, as `round` no longer lists all the elements round it.
    let mut changed: IdMap<usize, [usize; 4]> = IdMap::default();
    let mut splits = 0;
    for (e, aim, floors, signature) in weak {
        if changed.contains_key(&e) {
            continue;
        }
        let c = corners4(&mesh.elements[e]);
        let mut best: Option<Split> = None;
        // Whether every edge could be tried.
        let mut whole = true;
        for [i, j] in TET10_EDGES {
            let (u, v) = (c[i].min(c[j]), c[i].max(c[j]));
            let Some(&faces) = shape.edge_face.get(&(u, v)) else {
                continue;
            };
            let list: Vec<usize> = round[&u]
                .iter()
                .copied()
                .filter(|&f| {
                    let now = corners4(&mesh.elements[f]);
                    changed.get(&f).unwrap_or(&now).contains(&v)
                })
                .collect();
            if list.iter().any(|f| changed.contains_key(f)) {
                whole = false;
                continue;
            }
            if list.len() > MAX_SPLIT_RING {
                continue;
            }
            let plane = |f| matches!(analytic_of(&shape, f), Some(AnalyticSurface::Plane { .. }));
            if plane(faces.0) && plane(faces.1) && !list.iter().any(|&f| curved(mesh, f)) {
                continue;
            }
            let want = (aim, &floors);
            if let Some(split) = split_edge(mesh, &shape, &tags, &list, (u, v), faces, want)
                && best.as_ref().is_none_or(|b| split.worst > b.worst)
            {
                best = Some(split);
            }
        }
        let Some(split) = best else {
            if whole {
                let key = (corners_key(&mesh.elements[e]), aim);
                quiet.split_on_faces.remember(key, signature, floors);
            }
            continue;
        };
        for key in &split.old_sides {
            tags.remove(key);
        }
        tags.extend(split.new_sides.iter().copied());
        mesh.nodes.extend(split.nodes);
        mesh.straightened += split.straightened;
        let (first, second) = split.new.split_at(split.old.len());
        for (&f, element) in split.old.iter().zip(first) {
            changed.insert(f, corners4(&mesh.elements[f]));
            mesh.elements[f] = *element;
        }
        for element in second {
            changed.insert(mesh.elements.len(), corners4(element));
            mesh.elements.push(*element);
        }
        splits += 1;
    }
    if splits > 0 {
        // The boundary triangles of the elements changed, found again.
        mesh.boundary.retain(|b| !changed.contains_key(&b.element));
        let mut changed: Vec<usize> = changed.into_keys().collect();
        changed.sort_unstable();
        for element in changed {
            for local in 0..4 {
                if let Some(&face) = tags.get(&side(&mesh.elements[element], local)) {
                    mesh.boundary.push(BoundaryTriangle {
                        element,
                        local,
                        face,
                    });
                }
            }
        }
        mesh.boundary.sort_unstable_by_key(|b| (b.element, b.local));
    }
    splits
}

/// The corners of an element's side `local`, in order of their numbers.
pub(super) fn side(element: &[usize; 10], local: usize) -> [usize; 3] {
    key3([0, 1, 2].map(|k| element[TET10_FACES[local][k]]))
}

/// The freedom of the new node of the edge from `a` to `b` on `faces` at
/// `at`; `normal` is the normal of its two boundary triangles.
fn split_freedom(
    shape: &Shape,
    (f, g): (u32, u32),
    (a, b): (Vec3, Vec3),
    at: Vec3,
    normal: Vec3,
) -> Option<Freedom> {
    let freedom = if f == g {
        match analytic_of(shape, f) {
            _ if shape.loose(f) => facet_freedom(f, Some(&normal)),
            Some(AnalyticSurface::Plane { normal, .. }) => Freedom::Plane(normal),
            Some(_) => Freedom::Surface(f),
            None => Freedom::Fixed,
        }
    } else if shape.loose(f) || shape.loose(g) {
        let (d, lo, hi) = between(at, a, b)?;
        Freedom::Polyline(f, g, d, lo, hi)
    } else {
        match (analytic_of(shape, f)?, analytic_of(shape, g)?) {
            (AnalyticSurface::Plane { .. }, AnalyticSurface::Plane { .. }) => {
                let (d, lo, hi) = between(at, a, b)?;
                Freedom::Line(d, lo, hi)
            }
            _ => {
                let d = tangent(shape, (f, g), at)?;
                let (s, t) = (v3::dot(v3::sub(a, at), d), v3::dot(v3::sub(b, at), d));
                let (lo, hi) = (s.min(t), s.max(t));
                if !(lo < 0.0 && hi > 0.0) {
                    return None;
                }
                Freedom::Curve(f, g, lo, hi)
            }
        }
    };
    (!matches!(freedom, Freedom::Fixed)).then_some(freedom)
}

/// The split of the boundary edge `u`-`v` on `faces`, `list` the elements
/// round it: each in two at a new node, which starts where the edge's mid
/// node belongs and descends on its face or curve; none when it does not
/// raise the lowest of what `aim` is for by [`FLIP_GAIN`], `floors` do not
/// allow it, or one of the new ones is not valid.
fn split_edge(
    mesh: &VolumeMesh,
    shape: &Shape,
    tags: &IdMap<[usize; 3], u32>,
    list: &[usize],
    (u, v): (usize, usize),
    faces: (u32, u32),
    (aim, floors): (Aim, &Floors),
) -> Option<Split> {
    let (pu, pv) = (mesh.nodes[u], mesh.nodes[v]);
    // The edge's two boundary triangles (face, far corner), their normals'
    // sum, and the mid nodes of the edges there are.
    let mut sides: Vec<(u32, usize)> = Vec::new();
    let mut normal = [0.0; 3];
    let mut mids: HashMap<(usize, usize), usize> = HashMap::new();
    for &e in list {
        let element = &mesh.elements[e];
        for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
            let (a, b) = (element[*i], element[*j]);
            mids.insert((a.min(b), a.max(b)), element[4 + k]);
        }
        for face in TET10_FACES {
            let t = [0, 1, 2].map(|k| element[face[k]]);
            if t.contains(&u)
                && t.contains(&v)
                && let Some(&f) = tags.get(&key3(t))
            {
                let far = t.into_iter().find(|&n| n != u && n != v)?;
                sides.push((f, far));
                normal = v3::add(normal, twice_area(t.map(|n| mesh.nodes[n])));
            }
        }
    }
    let [(_, far_f), (_, far_g)] = sides[..] else {
        return None;
    };
    if far_f == far_g {
        return None;
    }
    let before = Place::of(list.iter().map(|&e| super::form_of(mesh, e)));
    let start = shape.mid_on(Some(faces), pu, pv)?;
    let freedom = split_freedom(shape, faces, (pu, pv), start, normal)?;
    let start = put_back(shape, freedom, start, v3::distance(pu, pv), start)?;
    let m = mesh.nodes.len();
    let new_corners: Vec<[usize; 4]> = [u, v]
        .iter()
        .flat_map(|&end| {
            list.iter()
                .map(move |&e| corners4(&mesh.elements[e]).map(|n| if n == end { m } else { n }))
        })
        .collect();
    let star: Vec<([Vec3; 4], usize)> = new_corners
        .iter()
        .filter_map(|c| {
            let k = c.iter().position(|&n| n == m)?;
            Some((c.map(|n| if n == m { start } else { mesh.nodes[n] }), k))
        })
        .collect();
    let (p, after) = descend(
        shape,
        freedom,
        &star,
        (start, [0.0; 3]),
        SPLIT_STEPS,
        (aim, floors),
    )?;
    let worst = aim.level(after.low);
    if worst <= aim.level(before.low) + FLIP_GAIN || !floors.allows(&after, &before) {
        return None;
    }
    // The faces of the new boundary edges, each from `m` to this corner.
    let faces_to = |n: usize| -> Option<(u32, u32)> {
        if n == u || n == v {
            Some(faces)
        } else {
            sides.iter().find(|s| s.1 == n).map(|&(f, _)| (f, f))
        }
    };
    // The new boundary edges curved, or, where an element is not valid
    // then, straight, as the volume mesher keeps such edges.
    for straight in [false, true] {
        let mut nodes = vec![p];
        let mut added: HashMap<usize, usize> = HashMap::new();
        let mut straightened = 0;
        let mut new = Vec::with_capacity(new_corners.len());
        for c in &new_corners {
            let mut element = [0usize; 10];
            element[..4].copy_from_slice(c);
            for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
                let (a, b) = (c[*i], c[*j]);
                let other = match (a == m, b == m) {
                    (true, _) => b,
                    (_, true) => a,
                    _ => {
                        element[4 + k] = *mids.get(&(a.min(b), a.max(b)))?;
                        continue;
                    }
                };
                element[4 + k] = match added.get(&other) {
                    Some(&mid) => mid,
                    None => {
                        let end = mesh.nodes[other];
                        let middle = v3::scale(v3::add(p, end), 0.5);
                        let belongs = shape.mid_on(faces_to(other), p, end)?;
                        let off = v3::distance(belongs, middle) > SNAPPED * v3::distance(p, end);
                        straightened += usize::from(straight && off);
                        nodes.push(if straight { middle } else { belongs });
                        added.insert(other, m + nodes.len() - 1);
                        m + nodes.len() - 1
                    }
                };
            }
            new.push(element);
        }
        let whole = |element: &[usize; 10]| {
            let points = element.map(|n| if n < m { mesh.nodes[n] } else { nodes[n - m] });
            element_validity(ElementKind::Tet10, &points)
                .is_ok_and(|check| check.validity == Validity::Valid)
        };
        if !new.iter().all(whole) {
            continue;
        }
        let was_straight = {
            let at = mesh.nodes[*mids.get(&(u, v))?];
            shape
                .mid_on(Some(faces), pu, pv)
                .is_some_and(|q| v3::distance(at, q) > SNAPPED * v3::distance(pu, pv))
        };
        return Some(Split {
            worst,
            nodes,
            old: list.to_vec(),
            new,
            old_sides: sides.iter().map(|&(_, far)| key3([u, v, far])).collect(),
            new_sides: sides
                .iter()
                .flat_map(|&(f, far)| [u, v].map(|end| (key3([end, m, far]), f)))
                .collect(),
            straightened: straightened.saturating_sub(usize::from(was_straight)),
        });
    }
    None
}

#[cfg(test)]
mod tests;
