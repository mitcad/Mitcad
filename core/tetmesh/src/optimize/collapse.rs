// SPDX-License-Identifier: MIT
//! The short edges and the flat triangles of poor elements collapsed
//! (mitcad#5949).
//!
//! A needle, an element with an edge much shorter than its others, has a low
//! radius ratio wherever its corners go: moves only trade it for another at
//! the same edge, a split makes the edge shorter still, and a flip needs an
//! edge or a face it may remove. Three bodies of the mesher's comparison had
//! 6.7 to 9.6 % of their elements under a radius ratio of 0.3 where the
//! reference mesh has 0.3 to 8.6 %, half to nine tenths of those needles.
//! Collapsing the edge takes every element round it out: one of its ends
//! goes onto the other, which then moves for the worst element round it.
//!
//! A flat triangle holds its element down the same way with no short edge.
//! One with an angle of 140° allows no element on it more than a radius
//! ratio of 0.29, one of 160° 0.084 and one of 170° 0.022, wherever the
//! fourth corner is. In four bodies of the comparison the worst elements had
//! such a triangle, of 146° to 176°, and most were at that bound to a few
//! per cent (0.0281 of 0.0289, 0.0023 of 0.0023): at a sharp corner of a
//! face, where the first nodes of its two curves lie at different distances,
//! or in a narrow tip of a face with a node of its own beside its edge. In
//! two of them the edges from the flat angle's node are 0.4 to 0.6 of the
//! longest, so none was tried as a short one; in the others the short one
//! joins two curves and has to stay. That node goes along any of its edges
//! ([`flat_nodes`]).
//!
//! A tooth goes the same way, whatever its edges' lengths: an element with
//! three sides on the boundary, the node between them in no other element
//! ([`tooth`]). Its shape is what the body's surface bends round that node:
//!
//! - All on one curved face, its six edges lie on it, so at each corner three
//!   of them touch it: curved onto it the element would be flat there, and it
//!   stays straight for good. Two of 0.11 and 0.14 mm were the worst of a
//!   body of the comparison, their smallest angle 12.9° where the reference
//!   mesh has 18.3°.
//! - On a curved edge between two faces, the node's neighbours along the edge
//!   and one on either face are its corners, and the turn of the edge there
//!   is its largest angle: 168.3° in the worst element of another body
//!   (0.0087 against the reference's 0.173).
//!
//! With the node gone, the triangle under it is the face's and can be curved.
//!
//! An end leaves only where the body keeps its shape:
//!
//! - a node inside the body goes to any node, one inside a face along an
//!   edge on that face, one on the edge between two faces along that edge;
//!   a corner of the body stays, and so does a node whose edge has a kink
//!   there ([`super::free_moves`]), and a face keeps its last triangle;
//! - no two parts of the mesh or of its boundary come to lie on each other:
//!   what is round both ends is round their edge too (the link condition of
//!   Dey, Edelsbrunner, Guha and Nekhayev, "Topology preserving edge
//!   contraction", 1999; [`joins`]);
//! - no new boundary edge cuts further across its face than the ones there
//!   did, or than [`CUT`] of its length.
//!
//! It is made where the elements left are fewer poor ones or have a better
//! worst one, by the same floors as every flip and move ([`Floors`]), each
//! of them valid by FieldCraft's certified test, and undone with its round
//! when the whole mesh is worse after it ([`super::kept`]).

use std::cmp::Ordering;

use fieldcraft_mesh::quality::{Validity, element_validity};
use fieldcraft_model::ElementKind;
use mitcad_fea::mesh::{TET10_EDGES, TET10_FACES};
use mitcad_vec3::{self as v3, Vec3};

use super::boundary::{
    Aim, LIFT_STEPS, descend, round_corners, round_element, side, weak_elements,
};
use super::goal::{FLIP_GAIN, Floors, Place};
use super::quiet::{Quiet, corners_key};
use super::{
    Freedom, Run, SNAPPED, SPLIT_BELOW, Shape, arcs, corners4, form_of, forms, free_moves, key3,
};
use crate::hash::{IdMap, IdSet};
use crate::onto::Onto;
use crate::volume::{BoundaryTriangle, VolumeMesh};

/// An edge shorter than this share of its element's longest may go: a
/// needle's (under a fifth) and those a little longer that make elements
/// poor too.
const SHORT: f64 = 1.0 / 3.0;

/// A triangle is flat when one of its angles is over 140° (its cosine): no
/// element on it reaches the radius ratio of 0.3 that is not poor.
const FLAT: f64 = -0.766_044_443_118_978;

/// A new boundary edge may cut across its curved face by this much of its
/// length: the sagitta of an arc of 34°, one and a half elements at the
/// default of four per quarter turn, as far as the volume mesher's own edges
/// go ([`crate::chords`] splits those over two and a half).
pub(super) const CUT: f64 = 0.075;

/// The edges one task tries: each takes some tenths of a millisecond.
const GRAIN: usize = 16;

/// What the boundary's triangles are joined to where the links are compared
/// ([`joins`]): no node.
const OUTSIDE: usize = usize::MAX;

/// No further node in a vertex or an edge of a link.
const NONE: usize = usize::MAX - 1;

/// The boundary triangles round an edge's ends, by their corners in
/// ascending order, with their faces.
type Sides = [([usize; 3], u32)];

/// A weak element, its edges that may go and what is round it (its key).
type Poor = (usize, Vec<(usize, usize)>, u64);

/// An edge's collapse, found on the mesh as it was.
struct Collapse {
    gone: usize,
    kept: usize,
    /// How many fewer poor elements there are, and the worst radius ratio of
    /// those left.
    removed: usize,
    worst: f64,
    /// The nodes that move: the one kept and mid nodes.
    moved: Vec<(usize, Vec3)>,
    /// The elements left round the node kept, and those that go.
    elements: Vec<(usize, [usize; 10])>,
    dead: Vec<usize>,
    old_sides: Vec<([usize; 3], u32)>,
    new_sides: Vec<([usize; 3], u32)>,
    /// The boundary edges short of their surfaces, before and after.
    straight: (usize, usize),
    /// Whether the node that goes lay off its surface.
    off: bool,
}

impl Collapse {
    /// The better one is greater.
    fn order(&self, other: &Self) -> Ordering {
        self.removed
            .cmp(&other.removed)
            .then(self.worst.total_cmp(&other.worst))
    }
}

/// The edges of element `e` shorter than [`SHORT`] of its longest, lower node
/// first.
fn short_edges(mesh: &VolumeMesh, e: usize) -> Vec<(usize, usize)> {
    let c = corners4(&mesh.elements[e]);
    let edges = TET10_EDGES.map(|[i, j]| {
        let length = v3::distance(mesh.nodes[c[i]], mesh.nodes[c[j]]);
        (length, (c[i].min(c[j]), c[i].max(c[j])))
    });
    let longest = edges.iter().map(|x| x.0).fold(0.0, f64::max);
    edges
        .into_iter()
        .filter(|x| x.0 < SHORT * longest)
        .map(|x| x.1)
        .collect()
}

/// The edges of element `e` from each node at the flat angle of one of its
/// triangles ([`FLAT`]), lower node first.
fn flat_nodes(mesh: &VolumeMesh, e: usize) -> Vec<(usize, usize)> {
    let c = corners4(&mesh.elements[e]);
    let mut out = Vec::new();
    for face in TET10_FACES {
        for k in 0..3 {
            let [n, a, b] = [0, 1, 2].map(|j| c[face[(k + j) % 3]]);
            let to = |x: usize| v3::unit(v3::sub(mesh.nodes[x], mesh.nodes[n]));
            if let (Some(to_a), Some(to_b)) = (to(a), to(b))
                && v3::dot(to_a, to_b) < FLAT
            {
                out.extend(c.iter().filter(|&&x| x != n).map(|&x| (n.min(x), n.max(x))));
            }
        }
    }
    out
}

/// The edges from the node of a tooth, lower node first: none for an element
/// that has not three sides on the body's boundary, `sides`.
fn tooth(sides: &Sides) -> Vec<(usize, usize)> {
    let [(a, _), (b, _), (c, _)] = *sides else {
        return Vec::new();
    };
    let Some(&node) = a.iter().find(|n| b.contains(n) && c.contains(n)) else {
        return Vec::new();
    };
    let mut others: Vec<usize> = [a, b, c].concat();
    others.sort_unstable();
    others.dedup();
    others
        .into_iter()
        .filter(|&n| n != node)
        .map(|n| (n.min(node), n.max(node)))
        .collect()
}

/// The vertices, the edges and the triangle of what is opposite an end of
/// the edge in an element round it.
fn pieces(rest: &[usize]) -> Vec<[usize; 3]> {
    let mut out = Vec::with_capacity(7);
    for (i, &a) in rest.iter().enumerate() {
        out.push([a, NONE, NONE]);
        for &b in &rest[i + 1..] {
            out.push(key3([a, b, NONE]));
        }
    }
    if let [a, b, c] = *rest {
        out.push(key3([a, b, c]));
    }
    out
}

/// Whether `gone` may be joined to `kept`: each vertex, edge and triangle
/// opposite both of them is opposite their edge too. `elements` are all
/// those round either, and for each boundary triangle there one more with
/// [`OUTSIDE`] as its fourth corner.
fn joins(elements: &[[usize; 4]], gone: usize, kept: usize) -> bool {
    let (mut at_gone, mut at_edge) = (IdSet::default(), IdSet::default());
    let mut at_kept = Vec::new();
    for element in elements {
        let rest: Vec<usize> = element
            .iter()
            .copied()
            .filter(|&n| n != gone && n != kept)
            .collect();
        if rest.len() == 2 {
            at_edge.extend(pieces(&rest));
        } else if element.contains(&gone) {
            at_gone.extend(pieces(&rest));
        } else {
            at_kept.extend(pieces(&rest));
        }
    }
    at_kept
        .iter()
        .all(|piece| !at_gone.contains(piece) || at_edge.contains(piece))
}

/// The boundary edges from node `n` by their other ends, each with the faces
/// of its two triangles among `sides` (the lower first); none when one has
/// not two.
fn edges_at(sides: &Sides, n: usize) -> Option<IdMap<usize, (u32, u32)>> {
    let mut faces: IdMap<usize, Vec<u32>> = IdMap::default();
    for (t, face) in sides.iter().filter(|(t, _)| t.contains(&n)) {
        for &x in t.iter().filter(|&&x| x != n) {
            faces.entry(x).or_default().push(*face);
        }
    }
    faces
        .into_iter()
        .map(|(x, list)| match list[..] {
            [f, g] => Some((x, (f.min(g), f.max(g)))),
            _ => None,
        })
        .collect()
}

fn middle(a: Vec3, b: Vec3) -> Vec3 {
    v3::scale(v3::add(a, b), 0.5)
}

/// The mesh as the pass begins, on which the collapses are found.
struct Ways<'a> {
    mesh: &'a VolumeMesh,
    shape: &'a Shape<'a>,
    onto: &'a Onto<'a>,
    freedom: &'a [Freedom],
    /// The boundary triangles' faces by their corners.
    tags: &'a IdMap<[usize; 3], u32>,
    /// The elements round the poor elements' corners.
    round: &'a IdMap<usize, Vec<usize>>,
    floors: &'a Floors,
}

impl Ways<'_> {
    /// The better collapse of the edge from `a` to `b`, if one is any good.
    fn best(&self, (a, b): (usize, usize)) -> Option<Collapse> {
        [(a, b), (b, a)]
            .into_iter()
            .filter_map(|(gone, kept)| self.collapse(gone, kept))
            .max_by(Collapse::order)
    }

    /// How far the boundary edge from `a` to `b` on `faces` cuts across them;
    /// none where that is not known.
    fn cut(&self, (f, g): (u32, u32), a: Vec3, b: Vec3) -> Option<f64> {
        self.onto.cut([f, g], a, b)
    }

    /// Whether the mid node at `mid` of the boundary edge from `a` to `b` on
    /// `faces` is off its place ([`Shape::mid_on`]).
    fn short_of(&self, faces: (u32, u32), a: Vec3, b: Vec3, mid: Vec3) -> bool {
        self.shape
            .mid_on(Some(faces), a, b)
            .is_some_and(|q| v3::distance(mid, q) > SNAPPED * v3::distance(a, b))
    }

    /// The boundary triangles of the elements `star` at `gone` or `kept`.
    fn sides(&self, star: &[usize], gone: usize, kept: usize) -> Vec<([usize; 3], u32)> {
        let mut out = Vec::new();
        for &e in star {
            for local in 0..4 {
                let key = side(&self.mesh.elements[e], local);
                if (key.contains(&gone) || key.contains(&kept))
                    && let Some(&face) = self.tags.get(&key)
                {
                    out.push((key, face));
                }
            }
        }
        out
    }

    /// Node `gone` onto its neighbour `kept`, and that one moved for the
    /// worst element round it; none where the body, the mesh or the floors
    /// do not allow it or it makes nothing better.
    fn collapse(&self, gone: usize, kept: usize) -> Option<Collapse> {
        if matches!(self.freedom[gone], Freedom::Fixed) {
            return None;
        }
        let mesh = self.mesh;
        let of_gone = &self.round[&gone];
        let star: Vec<usize> = of_gone
            .iter()
            .chain(self.round[&kept].iter().filter(|e| !of_gone.contains(e)))
            .copied()
            .collect();
        let sides = self.sides(&star, gone, kept);
        // The faces the node that goes lies on, and those of the triangles
        // along the edge: it stays on every one of them.
        let faces_where = |wanted: &dyn Fn(&[usize; 3]) -> bool| -> Vec<u32> {
            let mut faces: Vec<u32> = sides.iter().filter(|s| wanted(&s.0)).map(|s| s.1).collect();
            faces.sort_unstable();
            faces
        };
        let along = faces_where(&|t| t.contains(&gone) && t.contains(&kept));
        let mut own = faces_where(&|t| t.contains(&gone));
        own.dedup();
        let stays = match own[..] {
            [] => true,
            [f] => along == [f, f],
            [f, g] => along == [f, g],
            _ => false,
        };
        if !stays {
            return None;
        }
        let corners: Vec<[usize; 4]> = star.iter().map(|&e| corners4(&mesh.elements[e])).collect();
        let outside = sides.iter().map(|&([a, b, c], _)| [a, b, c, OUTSIDE]);
        let around: Vec<[usize; 4]> = corners.iter().copied().chain(outside).collect();
        if !joins(&around, gone, kept) {
            return None;
        }

        // The elements left, round the node kept, and where it goes.
        let onto_kept = |n: usize| if n == gone { kept } else { n };
        let is_dead = |c: &[usize; 4]| c.contains(&gone) && c.contains(&kept);
        let left: Vec<(usize, [usize; 4])> = star
            .iter()
            .zip(&corners)
            .filter(|(_, c)| !is_dead(c))
            .map(|(&e, c)| (e, c.map(onto_kept)))
            .collect();
        let places: Vec<([Vec3; 4], usize)> = left
            .iter()
            .filter_map(|(_, c)| {
                let k = c.iter().position(|&n| n == kept)?;
                Some((c.map(|n| mesh.nodes[n]), k))
            })
            .collect();
        let at = mesh.nodes[kept];
        let before = Place::of(star.iter().map(|&e| form_of(mesh, e)));
        let (to, after) = descend(
            self.shape,
            self.freedom[kept],
            &places,
            (at, [0.0; 3]),
            LIFT_STEPS,
            (Aim::Ratio, self.floors),
        )?;
        let better = after.poor < before.poor || after.low.ratio > before.low.ratio + FLIP_GAIN;
        if !better || !self.floors.allows(&after, &before) {
            return None;
        }

        // The boundary's edges at both ends, and at the node kept after.
        let new_sides: Vec<([usize; 3], u32)> = sides
            .iter()
            .filter(|(t, _)| !(t.contains(&gone) && t.contains(&kept)))
            .map(|&(t, face)| (key3(t.map(onto_kept)), face))
            .collect();
        let (at_gone, at_kept) = (edges_at(&sides, gone)?, edges_at(&sides, kept)?);
        let new_edges = edges_at(&new_sides, kept)?;
        let old_edges: Vec<(usize, usize, (u32, u32))> = at_kept
            .iter()
            .map(|(&x, &faces)| (kept, x, faces))
            .chain(
                at_gone
                    .iter()
                    .filter(|(x, _)| **x != kept)
                    .map(|(&x, &faces)| (gone, x, faces)),
            )
            .collect();
        let depth = old_edges
            .iter()
            .filter_map(|&(n, x, faces)| self.cut(faces, mesh.nodes[n], mesh.nodes[x]))
            .fold(0.0, f64::max);

        // The mid nodes of the edges from either end, by the end and the
        // other corner.
        let mut mids: IdMap<(usize, usize), usize> = IdMap::default();
        for &e in &star {
            let element = &mesh.elements[e];
            for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
                for (n, x) in [(element[*i], element[*j]), (element[*j], element[*i])] {
                    if n == gone || n == kept {
                        mids.insert((n, x), element[4 + k]);
                    }
                }
            }
        }
        let mut neighbours: Vec<usize> = left
            .iter()
            .flat_map(|(_, c)| c.iter().copied())
            .filter(|&x| x != kept)
            .collect();
        neighbours.sort_unstable();
        neighbours.dedup();
        // Each edge's mid node from the node kept on, and where the ones that
        // change belong and their edges' middles.
        let mut mid_to: IdMap<usize, usize> = IdMap::default();
        let mut changed: Vec<(usize, Vec3, Vec3)> = Vec::new();
        for &x in &neighbours {
            let end = mesh.nodes[x];
            let faces = new_edges.get(&x).copied();
            let there = mids.get(&(kept, x)).copied();
            let id = match there {
                Some(id) => id,
                None => *mids.get(&(gone, x))?,
            };
            mid_to.insert(x, id);
            if there.is_some() && to == at && faces == at_kept.get(&x).copied() {
                continue;
            }
            if let Some(faces) = faces {
                let allowed = depth.max(CUT * v3::distance(to, end));
                if self.cut(faces, to, end).is_none_or(|d| d > allowed) {
                    return None;
                }
            }
            let belongs = self.shape.mid_on(faces, to, end)?;
            changed.push((id, belongs, middle(to, end)));
        }
        let elements: Vec<(usize, [usize; 10])> = left
            .iter()
            .map(|(e, c)| {
                let mut element = mesh.elements[*e];
                element[..4].copy_from_slice(c);
                for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
                    if c[*i] == kept {
                        element[4 + k] = mid_to[&c[*j]];
                    } else if c[*j] == kept {
                        element[4 + k] = mid_to[&c[*i]];
                    }
                }
                (*e, element)
            })
            .collect();
        let short_before = old_edges
            .iter()
            .filter(|&&(n, x, faces)| {
                let mid = mesh.nodes[mids[&(n, x)]];
                self.short_of(faces, mesh.nodes[n], mesh.nodes[x], mid)
            })
            .count();

        // The edges that change curved, or, where an element is not valid
        // then, straight, as the volume mesher keeps such edges.
        for straight in [false, true] {
            let mut moved = vec![(kept, to)];
            moved.extend(
                changed
                    .iter()
                    .map(|&(id, belongs, middle)| (id, if straight { middle } else { belongs })),
            );
            let place = |n: usize| {
                moved
                    .iter()
                    .find(|m| m.0 == n)
                    .map_or(mesh.nodes[n], |m| m.1)
            };
            let valid = elements.iter().all(|(_, element)| {
                let points = element.map(place);
                element_validity(ElementKind::Tet10, &points)
                    .is_ok_and(|check| check.validity == Validity::Valid)
            });
            if !valid {
                continue;
            }
            let short_after = new_edges
                .iter()
                .filter(|&(x, &faces)| self.short_of(faces, to, mesh.nodes[*x], place(mid_to[x])))
                .count();
            let size = if mesh.size > 0.0 { mesh.size } else { 1.0 };
            return Some(Collapse {
                gone,
                kept,
                removed: before.poor.saturating_sub(after.poor),
                worst: after.low.ratio,
                moved,
                elements,
                dead: star
                    .iter()
                    .zip(&corners)
                    .filter(|(_, c)| is_dead(c))
                    .map(|(&e, _)| e)
                    .collect(),
                old_sides: sides,
                new_sides,
                straight: (short_before, short_after),
                off: self.onto.node(&own, mesh.nodes[gone], size).is_some(),
            });
        }
        None
    }
}

/// The boundary and what of it and of the mesh a pass has changed.
struct Changes {
    /// The boundary triangles' faces by their corners.
    tags: IdMap<[usize; 3], u32>,
    /// How many each face has.
    left: IdMap<u32, usize>,
    /// The nodes with another element round them than as the pass began.
    touched: Vec<bool>,
    dead: Vec<bool>,
}

impl Changes {
    fn new(mesh: &VolumeMesh) -> Self {
        let mut left: IdMap<u32, usize> = IdMap::default();
        for b in &mesh.boundary {
            *left.entry(b.face).or_default() += 1;
        }
        Self {
            tags: mesh
                .boundary
                .iter()
                .map(|b| (side(&mesh.elements[b.element], b.local), b.face))
                .collect(),
            left,
            touched: vec![false; mesh.nodes.len()],
            dead: vec![false; mesh.elements.len()],
        }
    }

    /// Makes `change` in the mesh; false, and nothing done, where something
    /// round it is another than when it was found or a face would lose its
    /// last triangle.
    fn make(&mut self, mesh: &mut VolumeMesh, change: Collapse) -> bool {
        if self.touched[change.gone] || self.touched[change.kept] {
            return false;
        }
        let mut left = self.left.clone();
        for (_, face) in &change.old_sides {
            if let Some(count) = left.get_mut(face) {
                *count = count.saturating_sub(1);
            }
        }
        for (_, face) in &change.new_sides {
            *left.entry(*face).or_default() += 1;
        }
        if change
            .old_sides
            .iter()
            .any(|(_, f)| left.get(f) == Some(&0))
        {
            return false;
        }
        self.left = left;
        for (key, _) in &change.old_sides {
            self.tags.remove(key);
        }
        self.tags.extend(change.new_sides);
        let old = change.elements.iter().map(|x| x.0);
        for e in old.chain(change.dead.iter().copied()) {
            for n in corners4(&mesh.elements[e]) {
                self.touched[n] = true;
            }
        }
        for (n, p) in change.moved {
            mesh.nodes[n] = p;
        }
        for (e, element) in change.elements {
            mesh.elements[e] = element;
        }
        for e in change.dead {
            self.dead[e] = true;
        }
        let (before, after) = change.straight;
        mesh.straightened = (mesh.straightened + after).saturating_sub(before);
        mesh.unsnapped = mesh.unsnapped.saturating_sub(usize::from(change.off));
        true
    }

    /// The elements that are left, and the boundary's triangles found again.
    fn finish(self, mesh: &mut VolumeMesh) {
        let mut dead = self.dead.into_iter();
        mesh.elements.retain(|_| !dead.next().unwrap_or(false));
        mesh.boundary = mesh
            .elements
            .iter()
            .enumerate()
            .flat_map(|(element, nodes)| {
                let tags = &self.tags;
                (0..4).filter_map(move |local| {
                    let &face = tags.get(&side(nodes, local))?;
                    Some(BoundaryTriangle {
                        element,
                        local,
                        face,
                    })
                })
            })
            .collect();
    }
}

/// Collapses the short edge of each poor element or an edge from the middle
/// node of its flat triangle ([`flat_nodes`]), and an edge from the node of
/// each tooth ([`tooth`]) that is weak by its shape or its angles, where that
/// leaves fewer poor ones or a better worst one; returns how many. The
/// collapses are found on the mesh as it is, in parallel, then made one after
/// another, the worst element's first; one next to another is left for the
/// next round. An element `quiet` says had none with the same round it is
/// left out.
pub(super) fn collapse(mesh: &mut VolumeMesh, run: &Run, quiet: &mut Quiet) -> usize {
    let shapes = forms(mesh);
    let floors = Floors::of(&Place::of(shapes.iter().copied()), run.care);
    let mut weak = weak_elements(&shapes, Aim::Ratio, &floors);
    let by_ratio: IdSet<usize> = weak.iter().copied().collect();
    weak.extend(
        weak_elements(&shapes, Aim::Angles, &floors)
            .into_iter()
            .filter(|e| !by_ratio.contains(e)),
    );
    if weak.is_empty() {
        return 0;
    }
    let mut changes = Changes::new(mesh);
    // Each with the edges that may go and what is round it.
    let mut poor: Vec<Poor> = weak
        .into_iter()
        .filter_map(|e| {
            let sides: Vec<([usize; 3], u32)> = (0..4)
                .filter_map(|local| {
                    let key = side(&mesh.elements[e], local);
                    Some((key, *changes.tags.get(&key)?))
                })
                .collect();
            let mut edges = tooth(&sides);
            if edges.is_empty() && shapes[e].ratio < SPLIT_BELOW {
                edges = short_edges(mesh, e);
                edges.extend(flat_nodes(mesh, e));
                edges.sort_unstable();
                edges.dedup();
            }
            (!edges.is_empty()).then_some((e, edges, 0))
        })
        .collect();
    let round = round_corners(mesh, &poor.iter().map(|p| p.0).collect::<Vec<_>>());
    for (e, _, signature) in &mut poor {
        *signature = round_element(mesh, &round, *e);
    }
    poor.retain(|(e, _, signature)| {
        let key = corners_key(&mesh.elements[*e]);
        !quiet.collapsed.in_vain(&key, *signature, floors)
    });
    if poor.is_empty() {
        return 0;
    }
    let mut edges: Vec<(usize, usize)> = poor.iter().flat_map(|p| p.1.iter().copied()).collect();
    edges.sort_unstable();
    edges.dedup();
    let mut found: Vec<Option<Collapse>> = {
        let shape = Shape::new(mesh, run.surfaces, run.reference);
        let mut freedom = free_moves(mesh, run.surfaces, &shape);
        arcs::free(mesh, &shape, &mut freedom);
        let ways = Ways {
            mesh,
            shape: &shape,
            onto: &Onto::new(run.surfaces, run.reference),
            freedom: &freedom,
            tags: &changes.tags,
            round: &round,
            floors: &floors,
        };
        fieldcraft_parallel::map_grained(edges.len(), GRAIN, |i| ways.best(edges[i]))
    };
    let any: Vec<bool> = found.iter().map(Option::is_some).collect();
    let mut made = 0;
    for (e, short, signature) in poor {
        let of_element: Vec<usize> = short
            .iter()
            .filter_map(|edge| edges.binary_search(edge).ok())
            .collect();
        if !of_element.iter().any(|&i| any[i]) {
            // One a collapse has changed since has another round now, and is
            // looked at again.
            let key = corners_key(&mesh.elements[e]);
            quiet.collapsed.remember(key, signature, floors);
            continue;
        }
        let best = of_element
            .into_iter()
            .filter_map(|i| Some((i, found[i].as_ref()?)))
            .max_by(|x, y| x.1.order(y.1))
            .map(|x| x.0);
        if let Some(change) = best.and_then(|i| found[i].take())
            && changes.make(mesh, change)
        {
            made += 1;
        }
    }
    if made > 0 {
        changes.finish(mesh);
    }
    made
}

#[cfg(test)]
mod tests;
