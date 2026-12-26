// SPDX-License-Identifier: MIT
//! Boundary edges that cut across too much of a curved face, split at the
//! face (mitcad#5951).
//!
//! The surface the volume is meshed from has an edge of at most about the
//! study's arc on every curved face (22.5° at four elements per quarter
//! turn), but the volume mesher's improvement can take a face's inner
//! points away again. Where two faces are tangent along their edge (a
//! bend and its flange, a fillet and its walls) it removes a flat element
//! on both by collapsing the curved face's point onto the edge, each
//! collapse limited only by the turn of the triangles round it (30°), not
//! by the size field. On a bend of four rows of triangles, the rows at
//! 22.5° and 67.5° go to the bend's two edges (each turning its triangles
//! by 11.25°), then the row at 45° (by 22.5°), and one straight edge spans
//! the whole bend. A sheet metal body of the mesher's comparison (a wall of
//! 1.905 mm, bends of 6.35 mm inside at an element size of 30 mm) had its
//! farthest node 1.8599 mm off its face, the middle of just such an edge:
//! 6.35 · (1 - cos 45°). Its mesh's volume was 0.37 % above the body's,
//! the reference mesher's 0.04 %; the nodes round those edges could not be
//! put onto their surfaces either.
//!
//! Such an edge is split by a new node put on its face's exact surface, or
//! on the curve where two faces meet, each element round it in two. Where
//! that would turn an element over or make it too flat (the inner side of
//! a bend moves into the wall while the outer side still cuts across it)
//! the node goes part of the way, and the boundary's nodes are then put
//! onto their surfaces again ([`crate::curved::snap_vertices`]), pass after
//! pass until nothing is split. An element that fills the hollow under such
//! an edge is taken out first ([`crate::hollows`]).
//!
//! On a free-form face the surface is the body's reference triangulation
//! ([`crate::onto`]); until mitcad#5949 edges across such a bend stayed.
//!
//! What an edge spans is measured between its ends' own places on the
//! surface ([`span`]). Measured from the edge itself, an end off the surface
//! counted as sagitta: an edge of the bend above split where it was left two
//! halves that span 45° each but lie 0.30 of their length off it, more than
//! the whole edge's 0.21, so they were split again, and so was every edge at
//! a node the snap had left off. Each such split left another node off. On
//! the comparison's bodies with such nodes their number grew from 323 to
//! 2 616 or from 395 to 3 342, and flat elements at triangles with straight
//! edges, as those splits left them, were the worst of eleven bodies
//! (mitcad#5949).

use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;

use mitcad_fea::mesh::{TET10_EDGES, TET10_FACES};
use mitcad_vec3::{self as v3, Vec3};

use crate::curved::{ON_SURFACE, SNAP_RATIO_FLOOR, boundary_edges, element_valid, snap_vertices};
use crate::hollows::peel;
use crate::onto::Onto;
use crate::optimize::radius_ratio;
use crate::reference::Reference;
use crate::surface::FaceSurface;
use crate::volume::{BoundaryTriangle, MeshControl, MeshError, VolumeMesh};

/// An edge is split when it spans more than this many times the study's arc
/// of an element (56° at the default of 22.5°). The mesher's own edges, up
/// to about one and a half times the size, stay below it, and the halves of
/// an edge across a quarter turn (45°) stay clear of it, whatever the
/// rounding.
const ARCS: f64 = 2.5;

/// The most passes over the boundary: each halves the edges it splits, so
/// this many take an edge across half a turn below one degree.
const PASSES: usize = 8;

/// How much of the way from the chord to the surface the new node goes, the
/// first that keeps the elements round it tried first. At 0 the edge is
/// split where it is; the pass over the boundary's nodes moves it on.
const STEPS: [f64; 5] = [1.0, 0.5, 0.25, 0.125, 0.0];

/// A split is made while every new element has at least this radius ratio,
/// or half the smallest the elements it replaces had when that is lower
/// (two halves of a flat element are flatter than it): as the snap of the
/// boundary's nodes, the rest is for the radius ratio's improvement after.
const RATIO_FLOOR: f64 = 0.05;

/// The most elements round an edge that is split.
const MAX_RING: usize = 32;

/// How short the halves of a split edge may be.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shortest {
    /// Their length (mm: the smallest element's, so that a face smaller than
    /// it keeps its edges).
    pub half: f64,
    /// On a hollow face with an exact surface instead, where that is less.
    pub hollow: Option<HollowSplits>,
}

/// How short the halves may be on a hollow curved face, which keeps some
/// elements per 90° whatever the smallest element (mitcad#6764,
/// [`crate::sizes::HOLLOW_LEAST`]).
#[derive(Clone, Copy, Debug)]
pub(crate) struct HollowSplits {
    /// The angle each spans at least (radians).
    pub arc: f64,
    /// The length each has at least (mm).
    pub half: f64,
}

impl From<f64> for Shortest {
    fn from(half: f64) -> Self {
        Self { half, hollow: None }
    }
}

impl Shortest {
    /// The length of the shortest halves anywhere.
    fn least(&self) -> f64 {
        self.hollow.map_or(self.half, |h| h.half.min(self.half))
    }

    /// Whether an edge `length` long whose sagitta is `share` of it may be
    /// split, `hollow` on a hollow face with an exact surface.
    fn allows(&self, length: f64, share: f64, hollow: bool) -> bool {
        length >= 2.0 * self.half
            || self.hollow.is_some_and(|h| {
                hollow && length >= 2.0 * h.half && share >= sagitta_share(2.0 * h.arc)
            })
    }
}

/// The sagitta of a chord that spans the angle `turn` of a circle, over the
/// chord's length: `(1 - cos(turn / 2)) / (2 sin(turn / 2))`. It does not
/// depend on the radius, and on a cylinder an edge askew to the axis has
/// less of it, as it follows the face more closely.
fn sagitta_share(turn: f64) -> f64 {
    (turn.clamp(0.0, PI) / 4.0).tan() / 2.0
}

/// An edge to split.
struct Chord {
    /// Its corner nodes and its mid node.
    ends: (usize, usize),
    mid: usize,
    /// The faces of its two boundary triangles.
    faces: [u32; 2],
    middle: Vec3,
    /// The point of the surface (or curve) next to its middle.
    onto: Vec3,
    /// Its sagitta over its length ([`span`]).
    share: f64,
    /// The elements round it.
    ring: Vec<usize>,
    /// Whether the surface lies on the elements' side of it (a concave
    /// face), so that the new node moves into the wall.
    inwards: bool,
}

/// How far the arc between the places of an edge's ends `a` and `b` on the
/// surface (or curve) of `faces` rises over its chord, as a share of the
/// chord's length; none where a place is not known.
fn span(onto: &Onto, faces: [u32; 2], a: Vec3, b: Vec3) -> Option<f64> {
    let length = v3::distance(a, b);
    let (a, b) = (
        onto.curved(faces, a, length)?,
        onto.curved(faces, b, length)?,
    );
    let chord = v3::distance(a, b);
    if chord.is_nan() || chord <= 0.0 {
        return None;
    }
    let middle = v3::scale(v3::add(a, b), 0.5);
    Some(v3::distance(middle, onto.curved(faces, middle, chord)?) / chord)
}

/// The edges whose sagitta is more than `limit` of their length and whose
/// halves are no shorter than `shortest`, those that move out of the wall
/// first (they make room for the others), the deepest first.
fn chords(mesh: &VolumeMesh, faces: &Onto, limit: f64, shortest: &Shortest) -> Vec<Chord> {
    let mut found: HashMap<(usize, usize), Chord> = HashMap::new();
    for (ends, edge) in boundary_edges(mesh) {
        let [f, g] = edge.faces[..] else { continue };
        let (a, b) = (mesh.nodes[ends.0], mesh.nodes[ends.1]);
        let length = v3::distance(a, b);
        if !(length > 0.0 && length >= 2.0 * shortest.least()) {
            continue;
        }
        let middle = v3::scale(v3::add(a, b), 0.5);
        let Some(onto) = faces.curved([f, g], middle, length) else {
            continue;
        };
        // Each look-up in the triangulation of a free-form face takes its
        // time: the ends' places only for an edge whose own middle is off by
        // half the limit already.
        if faces.free_form(&[f, g]) && v3::distance(middle, onto) < 0.5 * limit * length {
            continue;
        }
        let Some(share) = span(faces, [f, g], a, b) else {
            continue;
        };
        if share > limit {
            found.insert(
                ends,
                Chord {
                    ends,
                    mid: edge.mid,
                    faces: [f, g],
                    middle,
                    onto,
                    share,
                    ring: Vec::new(),
                    inwards: false,
                },
            );
        }
    }
    if found.is_empty() {
        return Vec::new();
    }
    for (e, element) in mesh.elements.iter().enumerate() {
        for [i, j] in TET10_EDGES {
            let (a, b) = (element[i], element[j]);
            if let Some(chord) = found.get_mut(&(a.min(b), a.max(b))) {
                chord.ring.push(e);
            }
        }
    }
    let mut out: Vec<Chord> = found.into_values().collect();
    for chord in &mut out {
        let mut inside = [0.0; 3];
        for &e in &chord.ring {
            for &n in &mesh.elements[e][..4] {
                if n != chord.ends.0 && n != chord.ends.1 {
                    inside = v3::add(inside, v3::sub(mesh.nodes[n], chord.middle));
                }
            }
        }
        chord.inwards = v3::dot(inside, v3::sub(chord.onto, chord.middle)) > 0.0;
    }
    out.retain(|chord| {
        let length = v3::distance(mesh.nodes[chord.ends.0], mesh.nodes[chord.ends.1]);
        let hollow = chord.inwards && !faces.free_form(&chord.faces);
        shortest.allows(length, chord.share, hollow)
    });
    out.sort_unstable_by(|x, y| {
        x.inwards
            .cmp(&y.inwards)
            .then(y.share.total_cmp(&x.share))
            .then(x.ends.cmp(&y.ends))
    });
    out
}

/// A split tried: the elements that keep the edge's first end, those that
/// keep its second, both in the ring's order, and the new boundary edges
/// (their ends, mid node and faces).
struct Halves {
    first: Vec<[usize; 10]>,
    second: Vec<[usize; 10]>,
    edges: Vec<([usize; 2], usize, [u32; 2])>,
    /// The new edges' ends and mid nodes, inside the body and on it.
    mids: Vec<([usize; 2], usize)>,
}

/// The elements round `chord` in two each at its mid node, which becomes a
/// corner; the new mid nodes are numbered from the mesh's count of nodes.
fn halves(mesh: &VolumeMesh, chord: &Chord, far: &[(usize, u32)]) -> Halves {
    let (a, b, m) = (chord.ends.0, chord.ends.1, chord.mid);
    let mut next = mesh.nodes.len();
    let mut mids: Vec<([usize; 2], usize)> = Vec::new();
    let mut mid_to = |x: usize| {
        if let Some((_, id)) = mids.iter().find(|(ends, _)| ends[1] == x) {
            return *id;
        }
        mids.push(([m, x], next));
        next += 1;
        next - 1
    };
    // The elements with `gone` replaced by the new corner.
    let mut half = |gone: usize| -> Vec<[usize; 10]> {
        chord
            .ring
            .iter()
            .map(|&e| {
                let old = mesh.elements[e];
                let mut new = old;
                for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
                    if old[*i] == gone {
                        new[4 + k] = mid_to(old[*j]);
                    } else if old[*j] == gone {
                        new[4 + k] = mid_to(old[*i]);
                    }
                }
                for n in &mut new[..4] {
                    if *n == gone {
                        *n = m;
                    }
                }
                new
            })
            .collect()
    };
    let (first, second) = (half(b), half(a));
    let edges = mids
        .iter()
        .filter_map(|&(ends, id)| {
            let x = ends[1];
            if x == a || x == b {
                Some((ends, id, chord.faces))
            } else {
                far.iter()
                    .find(|(n, _)| *n == x)
                    .map(|&(_, f)| (ends, id, [f, f]))
            }
        })
        .collect();
    Halves {
        first,
        second,
        edges,
        mids,
    }
}

/// Splits `chord` where a step of [`STEPS`] keeps every new element valid
/// and its radius ratio above the floor, else leaves the mesh as it was;
/// returns whether it did. `sides` are the indices of the boundary
/// triangles of each element round it.
fn split(
    mesh: &mut VolumeMesh,
    onto: &Onto,
    chord: &Chord,
    sides: &HashMap<usize, Vec<usize>>,
) -> Result<bool, MeshError> {
    let (a, b, m) = (chord.ends.0, chord.ends.1, chord.mid);
    let corners = |mesh: &VolumeMesh, b: &BoundaryTriangle| {
        [0, 1, 2].map(|k| mesh.elements[b.element][TET10_FACES[b.local][k]])
    };
    // The edge's boundary triangles' far corners and faces.
    let mut far: Vec<(usize, u32)> = Vec::new();
    for &t in chord.ring.iter().filter_map(|e| sides.get(e)).flatten() {
        let triangle = mesh.boundary[t];
        let c = corners(mesh, &triangle);
        if c.contains(&a) && c.contains(&b) {
            far.extend(
                c.iter()
                    .filter(|&&n| n != a && n != b)
                    .map(|&n| (n, triangle.face)),
            );
        }
    }
    if far.len() != 2 {
        return Ok(false);
    }
    let ratio = |mesh: &VolumeMesh, element: &[usize; 10]| {
        radius_ratio(&[0, 1, 2, 3].map(|k| mesh.nodes[element[k]]))
    };
    let before = chord
        .ring
        .iter()
        .map(|&e| ratio(mesh, &mesh.elements[e]))
        .fold(f64::INFINITY, f64::min);
    let floor = RATIO_FLOOR.min(before / 2.0);
    let new = halves(mesh, chord, &far);
    let count = mesh.nodes.len();
    let old_mid = mesh.nodes[m];
    let old_elements: Vec<[usize; 10]> = chord.ring.iter().map(|&e| mesh.elements[e]).collect();
    let middle = |mesh: &VolumeMesh, [x, y]: [usize; 2]| {
        v3::scale(v3::add(mesh.nodes[x], mesh.nodes[y]), 0.5)
    };
    for step in STEPS {
        mesh.nodes.truncate(count);
        mesh.nodes[m] = v3::add_scaled(chord.middle, v3::sub(chord.onto, chord.middle), step);
        if new
            .first
            .iter()
            .chain(&new.second)
            .any(|element| ratio(mesh, element).is_nan() || ratio(mesh, element) <= floor)
        {
            continue;
        }
        for &(ends, _) in &new.mids {
            let p = middle(mesh, ends);
            mesh.nodes.push(p);
        }
        // The new boundary edges' mid nodes onto their surfaces when the
        // node is on its own, else (or where an element is not valid then)
        // at their middles: [`crate::curved::place`] puts them there
        // later, as far as the elements allow, and those of free-form faces
        // at all.
        let mut on: Vec<(usize, Vec3)> = Vec::new();
        for &(ends, id, faces) in &new.edges {
            let p = mesh.nodes[id];
            let length = v3::distance(mesh.nodes[ends[0]], mesh.nodes[ends[1]]);
            if !onto.free_form(&faces)
                && let Some(q) = onto.curved(faces, p, length)
                && v3::distance(p, q) > ON_SURFACE * length
            {
                on.push((id, q));
            }
        }
        for (&e, element) in chord.ring.iter().zip(&new.first) {
            mesh.elements[e] = *element;
        }
        let first_new = mesh.elements.len();
        mesh.elements.extend_from_slice(&new.second);
        let valid = |mesh: &VolumeMesh| -> Result<bool, MeshError> {
            for e in chord
                .ring
                .iter()
                .copied()
                .chain(first_new..mesh.elements.len())
            {
                if !element_valid(mesh, e)? {
                    return Ok(false);
                }
            }
            Ok(true)
        };
        let mut curved = step == 1.0;
        if curved {
            let straight: Vec<Vec3> = on.iter().map(|&(id, _)| mesh.nodes[id]).collect();
            for &(id, q) in &on {
                mesh.nodes[id] = q;
            }
            if !valid(mesh)? {
                curved = false;
                for (&(id, _), p) in on.iter().zip(straight) {
                    mesh.nodes[id] = p;
                }
            }
        }
        if curved || valid(mesh)? {
            // The count of edges short of their surfaces: this one gone,
            // the new ones that stay straight added; the finish counts
            // those of free-form faces.
            if !onto.free_form(&chord.faces)
                && v3::distance(old_mid, chord.onto)
                    > ON_SURFACE * v3::distance(mesh.nodes[a], mesh.nodes[b])
            {
                mesh.straightened = mesh.straightened.saturating_sub(1);
            }
            if !curved {
                mesh.straightened += on.len();
            }
            // Each element's boundary triangles: one with both ends in two,
            // one with the second end alone to the element that keeps it.
            for (k, (&e, old)) in chord.ring.iter().zip(&old_elements).enumerate() {
                for &t in sides.get(&e).into_iter().flatten() {
                    let triangle = mesh.boundary[t];
                    let c = [0, 1, 2].map(|k| old[TET10_FACES[triangle.local][k]]);
                    if !c.contains(&b) {
                        continue;
                    }
                    let other = BoundaryTriangle {
                        element: first_new + k,
                        ..triangle
                    };
                    if c.contains(&a) {
                        mesh.boundary.push(other);
                    } else {
                        mesh.boundary[t] = other;
                    }
                }
            }
            return Ok(true);
        }
        mesh.elements.truncate(first_new);
        for (&e, old) in chord.ring.iter().zip(&old_elements) {
            mesh.elements[e] = *old;
        }
    }
    mesh.nodes.truncate(count);
    mesh.nodes[m] = old_mid;
    Ok(false)
}

/// One pass over the boundary's chords, no element split twice in it;
/// returns the splits.
fn pass(
    mesh: &mut VolumeMesh,
    onto: &Onto,
    limit: f64,
    shortest: &Shortest,
) -> Result<usize, MeshError> {
    let list = chords(mesh, onto, limit, shortest);
    if list.is_empty() {
        return Ok(0);
    }
    let round: HashSet<usize> = list.iter().flat_map(|c| c.ring.iter().copied()).collect();
    let mut sides: HashMap<usize, Vec<usize>> = HashMap::new();
    for (t, b) in mesh.boundary.iter().enumerate() {
        if round.contains(&b.element) {
            sides.entry(b.element).or_default().push(t);
        }
    }
    let mut changed: HashSet<usize> = HashSet::new();
    let mut made = 0;
    for chord in &list {
        if chord.ring.len() > MAX_RING || chord.ring.iter().any(|e| changed.contains(e)) {
            continue;
        }
        if split(mesh, onto, chord, &sides)? {
            changed.extend(chord.ring.iter().copied());
            made += 1;
        }
    }
    Ok(made)
}

/// Splits the boundary edges that span more than [`ARCS`] times `arc` (the
/// study's angle of an element on a curved face, radians) of their surface
/// or curve and whose halves are at least as long as `shortest` says, and
/// puts the boundary's nodes onto their surfaces after each pass, the
/// elements in the hollows of concave faces taken out before it; returns
/// the splits. `mesh.unsnapped` and `mesh.straightened` are kept up. The
/// surface of a free-form face is `reference`; its edges stay without it.
pub(crate) fn split_long(
    mesh: &mut VolumeMesh,
    surfaces: &[FaceSurface],
    reference: Option<&Reference>,
    arc: f64,
    shortest: impl Into<Shortest>,
    control: &MeshControl,
) -> Result<usize, MeshError> {
    let shortest = shortest.into();
    let onto = Onto::new(surfaces, reference);
    let limit = sagitta_share(ARCS * arc);
    let mut splits = 0;
    for _ in 0..PASSES {
        control.check()?;
        let peeled = peel(mesh, onto.exact(), onto.reference());
        let made = pass(mesh, &onto, limit, &shortest)?;
        if peeled + made == 0 {
            break;
        }
        splits += made;
        mesh.unsnapped = snap_vertices(mesh, &onto, SNAP_RATIO_FLOOR)?;
    }
    Ok(splits)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_8;

    /// The comparison's sheet metal bend: inside and outside radius (mm).
    pub(crate) const INNER: f64 = 6.35;
    pub(crate) const OUTER: f64 = 8.255;

    pub(crate) fn on(radius: f64, degrees: f64, z: f64) -> Vec3 {
        let (s, c) = degrees.to_radians().sin_cos();
        [radius * c, radius * s, z]
    }

    fn six_volume(mesh: &VolumeMesh, e: usize) -> f64 {
        let [a, b, c, d] = [0, 1, 2, 3].map(|k| mesh.nodes[mesh.elements[e][k]]);
        v3::dot(v3::cross(v3::sub(b, a), v3::sub(c, a)), v3::sub(d, a))
    }

    pub(crate) fn volume(mesh: &VolumeMesh) -> f64 {
        (0..mesh.elements.len())
            .map(|e| six_volume(mesh, e))
            .sum::<f64>()
            / 6.0
    }

    /// Straight tet10 elements on `corners`, each turned the right way, their
    /// sides whose corners `face` gives a face on the boundary.
    pub(crate) fn tet10(
        corners: &[Vec3],
        elements: &[[usize; 4]],
        face: &dyn Fn([usize; 3]) -> Option<u32>,
    ) -> VolumeMesh {
        let mut mesh = VolumeMesh {
            nodes: corners.to_vec(),
            size: 30.0,
            ..VolumeMesh::default()
        };
        let mut mids: HashMap<(usize, usize), usize> = HashMap::new();
        for corners in elements {
            let mut element = [0; 10];
            element[..4].copy_from_slice(corners);
            mesh.elements.push(element);
            let e = mesh.elements.len() - 1;
            if six_volume(&mesh, e) < 0.0 {
                mesh.elements[e].swap(0, 1);
            }
            for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
                let (a, b) = (mesh.elements[e][*i], mesh.elements[e][*j]);
                let id = *mids.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    let p = v3::scale(v3::add(mesh.nodes[a], mesh.nodes[b]), 0.5);
                    mesh.nodes.push(p);
                    mesh.nodes.len() - 1
                });
                mesh.elements[e][4 + k] = id;
            }
            for (local, side) in TET10_FACES.iter().enumerate() {
                if let Some(face) = face([0, 1, 2].map(|k| mesh.elements[e][side[k]])) {
                    mesh.boundary.push(BoundaryTriangle {
                        element: e,
                        local,
                        face,
                    });
                }
            }
        }
        mesh
    }

    /// Two elements on a straight edge across a quarter turn of a cylinder
    /// of `radius`, their other corners on it at 45° and 4 mm either way
    /// along its axis, and `apex`: the two triangles on the cylinder are
    /// face 0, the four others face 1 of another surface.
    fn across_a_bend(radius: f64, apex: Vec3) -> (VolumeMesh, Vec<FaceSurface>) {
        let corners = [
            on(radius, 0.0, 0.0),
            on(radius, 90.0, 0.0),
            on(radius, 45.0, 4.0),
            on(radius, 45.0, -4.0),
            apex,
        ];
        // The side between the two elements holds the edge and the apex.
        let mut mesh = tet10(&corners, &[[0, 1, 2, 4], [0, 1, 3, 4]], &|c| {
            (![0, 1, 4].iter().all(|n| c.contains(n))).then(|| u32::from(c.contains(&4)))
        });
        mesh.straightened = 1;
        let surfaces = vec![
            FaceSurface::Cylinder {
                origin: [0.0; 3],
                axis: [0.0, 0.0, 1.0],
                radius,
            },
            FaceSurface::Other,
        ];
        (mesh, surfaces)
    }

    /// The four elements, valid, on eight boundary triangles (four of them
    /// on the cylinder), the new node on the cylinder half way round.
    fn check_split(mesh: &VolumeMesh, radius: f64, expected: f64) {
        assert_eq!(mesh.elements.len(), 4);
        for e in 0..4 {
            assert!(six_volume(mesh, e) > 0.0, "{:?}", mesh.elements[e]);
            assert!(element_valid(mesh, e).expect("checked"), "element {e}");
        }
        assert!((volume(mesh) - expected).abs() < 1e-3, "{}", volume(mesh));
        assert_eq!(mesh.boundary.len(), 8);
        let mut nodes: HashSet<usize> = HashSet::new();
        let mut on_cylinder = 0;
        // Each boundary edge in two triangles: the boundary still closed.
        let mut edges: HashMap<(usize, usize), usize> = HashMap::new();
        for b in &mesh.boundary {
            let c = [0, 1, 2].map(|k| mesh.elements[b.element][TET10_FACES[b.local][k]]);
            for k in 0..3 {
                let (x, y) = (c[k], c[(k + 1) % 3]);
                *edges.entry((x.min(y), x.max(y))).or_default() += 1;
            }
            if b.face == 0 {
                on_cylinder += 1;
                nodes.extend(c);
                assert!(!c.contains(&4), "the apex is not on the cylinder");
            } else {
                assert!(c.contains(&4), "{c:?}");
            }
        }
        assert!(edges.values().all(|n| *n == 2), "{edges:?}");
        assert_eq!(on_cylinder, 4);
        assert_eq!(nodes.len(), 5);
        for n in nodes {
            let p = mesh.nodes[n];
            assert!((p[0].hypot(p[1]) - radius).abs() < 1e-6, "{p:?}");
        }
        assert!(
            mesh.boundary
                .iter()
                .filter(|b| b.face == 0)
                .all(|b| (0..3).any(|k| {
                    let p = mesh.nodes[mesh.elements[b.element][TET10_FACES[b.local][k]]];
                    v3::distance(p, on(radius, 45.0, 0.0)) < 1e-6
                }))
        );
    }

    #[test]
    fn an_edge_across_the_outside_of_a_bend_is_split_on_its_surface() {
        let (mut mesh, surfaces) = across_a_bend(OUTER, [0.0; 3]);
        assert!((volume(&mesh) - 90.86).abs() < 1e-3, "{}", volume(&mesh));
        let splits = split_long(
            &mut mesh,
            &surfaces,
            None,
            FRAC_PI_8,
            0.48,
            &MeshControl::new(),
        )
        .expect("not canceled");
        assert_eq!(splits, 1);
        check_split(&mesh, OUTER, 128.4955);
        // Its two halves curve with the bend.
        assert_eq!((mesh.straightened, mesh.unsnapped), (0, 0));
    }

    #[test]
    fn an_edge_across_the_inside_of_a_bend_is_split_into_the_wall() {
        let (mut mesh, surfaces) = across_a_bend(INNER, on(OUTER, 45.0, 0.0));
        // The chord's middle is as far off the bend as the comparison's
        // farthest node.
        let far = INNER * (1.0 - 0.5_f64.sqrt());
        assert!((far - 1.859_87).abs() < 1e-5, "{far}");
        assert!((volume(&mesh) - 45.0794).abs() < 1e-3, "{}", volume(&mesh));
        let splits = split_long(
            &mut mesh,
            &surfaces,
            None,
            FRAC_PI_8,
            0.48,
            &MeshControl::new(),
        )
        .expect("not canceled");
        assert_eq!(splits, 1);
        // The hollow under the chord is out of the mesh.
        check_split(&mesh, INNER, 22.8099);
        // The halves' middles would turn their elements over on the bend:
        // straight, for the later step that puts them as near as it can.
        assert_eq!((mesh.straightened, mesh.unsnapped), (2, 0));
    }

    #[test]
    fn an_edge_within_the_arc_or_the_smallest_element_stays() {
        // Halves of 4.5 mm are shorter than a smallest element of 5 mm.
        let (mesh, surfaces) = across_a_bend(INNER, on(OUTER, 45.0, 0.0));
        let mut same = mesh.clone();
        let splits = split_long(
            &mut same,
            &surfaces,
            None,
            FRAC_PI_8,
            5.0,
            &MeshControl::new(),
        );
        assert_eq!(splits, Ok(0));
        assert_eq!(same, mesh);
        // An element's arc of 45° takes a quarter turn in one edge.
        let splits = split_long(
            &mut same,
            &surfaces,
            None,
            2.0 * FRAC_PI_8,
            0.48,
            &MeshControl::new(),
        );
        assert_eq!(splits, Ok(0));
        assert_eq!(same, mesh);
        assert!((sagitta_share(PI / 2.0) - 0.207_106_781).abs() < 1e-9);
    }

    /// With a smallest element longer than the halves (4.5 mm inside the
    /// bend), an edge across a quarter turn is split on the inside, where
    /// the halves span 45°, and not on the outside (mitcad#6764); not when a
    /// half has to span 50° or be 4.6 mm long.
    #[test]
    fn an_edge_across_a_hollow_is_split_below_the_smallest_element() {
        let splits = |radius: f64, apex: Vec3, degrees: f64, half: f64| {
            let (mut mesh, surfaces) = across_a_bend(radius, apex);
            let shortest = Shortest {
                half: 1.1 * radius,
                hollow: Some(HollowSplits {
                    arc: degrees.to_radians(),
                    half,
                }),
            };
            split_long(
                &mut mesh,
                &surfaces,
                None,
                FRAC_PI_8,
                shortest,
                &MeshControl::new(),
            )
        };
        let inside = on(OUTER, 45.0, 0.0);
        assert_eq!(splits(INNER, inside, 24.0, 0.1), Ok(1));
        assert_eq!(splits(INNER, inside, 50.0, 0.1), Ok(0));
        assert_eq!(splits(INNER, inside, 24.0, 4.6), Ok(0));
        assert_eq!(splits(OUTER, [0.0; 3], 24.0, 0.1), Ok(0));
    }

    /// Half an edge across a quarter turn, split where it was: it spans 45°,
    /// within the limit of 56°, though its middle is farther off the bend for
    /// its length (0.296) than the whole edge's (0.207). It was split again,
    /// its halves too, and each split left another node off the bend
    /// (mitcad#5949). An edge at a node a tenth of the radius off likewise.
    #[test]
    fn an_edge_with_an_end_off_the_surface_is_measured_on_it() {
        let limit = sagitta_share(ARCS * FRAC_PI_8);
        assert!((limit - 0.125_24).abs() < 1e-5, "{limit}");
        let surfaces = [FaceSurface::Cylinder {
            origin: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            radius: INNER,
        }];
        let onto = Onto::new(&surfaces, None);
        let (a, b) = (on(INNER, 0.0, 0.0), on(INNER, 90.0, 0.0));
        let whole = span(&onto, [0, 0], a, b).expect("a span");
        assert!((whole - 0.207_107).abs() < 1e-6 && whole > limit, "{whole}");
        let middle = v3::scale(v3::add(a, b), 0.5);
        for (end, expected) in [(middle, 0.099_456), (on(0.9 * INNER, 22.5, 0.0), 0.049_246)] {
            let half = span(&onto, [0, 0], a, end).expect("a span");
            assert!((half - expected).abs() < 1e-5 && half < limit, "{half}");
        }
    }
}
