// SPDX-License-Identifier: MIT
//! The flips round a weak element with a curved edge beside it (mitcad#5949).
//!
//! [`super::flip_and_split`] flips straight elements alone: a new element
//! may take over a curved edge of an old one, and is then valid or not by
//! that edge, which it does not look at. So wherever the body's edges are
//! curves the connectivity stayed as the volume mesher left it. A nut of the
//! mesher's comparison had its worst elements (radius ratios of 0.162 and
//! 0.166 against the reference's 0.193) at its corners, where a flat face
//! and a chamfer meet in curves: one element across the whole of a face's
//! angle at the corner, its largest dihedral angle 150°. A move of its nodes
//! trades it for its neighbours there, and an edge from the corner into the
//! face, which parts the angle, comes from a flip.
//!
//! The flips are the same: an edge inside the body removed with the three to
//! [`MAX_RING`] elements round it, one inside a plane face with its two or
//! more, a face between two elements replaced by the line through it. They
//! are tried only where an element concerned has a curved edge and at the
//! weak elements only, judged as the others ([`Judge`]). The old elements'
//! edges keep their mid nodes, and every new element must be valid by
//! FieldCraft's certified test.
//!
//! An edge inside a curved face is taken out too, as many of the body's
//! corners lie between curved faces alone. The new edge is another chord of
//! the face, so it may cut no further across it than the old one or than
//! [`CUT`] of its length, and its mid node goes onto the face.

use fieldcraft_mesh::quality::{Validity, element_validity};
use fieldcraft_model::ElementKind;
use mitcad_fea::mesh::TET10_EDGES;
use mitcad_vec3::{self as v3, Vec3};

use super::boundary::{Aim, round_corners, side, weak_elements};
use super::collapse::CUT;
use super::goal::{Form, Judge, Place};
use super::{
    MAX_RING, Run, SNAPPED, Shape, best_removal, corners4, curved, form, form_of, forms, key3,
    ring_open, ring_round, signed,
};
use crate::hash::IdMap;
use crate::onto::Onto;
use crate::volume::{BoundaryTriangle, VolumeMesh};

/// A flip found: what replaces the elements `old`.
struct Flip {
    /// The worst radius ratio of the new elements.
    worst: f64,
    old: Vec<usize>,
    new: Vec<[usize; 10]>,
    /// The new edges' mid nodes, past the mesh's nodes.
    nodes: Vec<Vec3>,
    /// The boundary triangles that go, and those in their place with their
    /// face.
    old_sides: Vec<[usize; 3]>,
    new_sides: Vec<([usize; 3], u32)>,
    /// The boundary edges short of their surface that go and come.
    straight: (usize, usize),
}

/// The boundary's part in a flip: its triangles that go and come, the edge
/// that goes, the one that comes and the face both are inside.
struct Diagonals {
    old_sides: Vec<[usize; 3]>,
    new_sides: Vec<([usize; 3], u32)>,
    gone: (usize, usize),
    new: (usize, usize),
    face: u32,
}

/// The mesh as the flips made so far left it.
struct Ways<'a> {
    mesh: &'a VolumeMesh,
    shape: &'a Shape<'a>,
    onto: &'a Onto<'a>,
    /// The boundary triangles' faces by their corners.
    tags: &'a IdMap<[usize; 3], u32>,
    /// The elements round the weak elements' corners, and which are left.
    round: &'a IdMap<usize, Vec<usize>>,
    alive: &'a [bool],
    /// The elements the flips made.
    added: &'a [[usize; 10]],
    judge: &'a Judge,
}

impl Ways<'_> {
    /// The flip at element `e` whose worst new element is best, if any is an
    /// improvement.
    fn best(&self, e: usize) -> Option<Flip> {
        let element = &self.mesh.elements[e];
        let edges = TET10_EDGES
            .iter()
            .filter_map(|&[i, j]| self.without_edge(element[i], element[j]));
        let faces = (0..4).filter_map(|local| self.through_face(side(element, local)));
        edges
            .chain(faces)
            .max_by(|x, y| x.worst.total_cmp(&y.worst))
    }

    /// The elements that have all of `corners`, the first of which is a weak
    /// element's; none when one of them has gone, and where no element is
    /// curved: those flips are [`super::flip_and_split`]'s.
    fn around(&self, corners: &[usize]) -> Option<Vec<usize>> {
        let list: Vec<usize> = self
            .round
            .get(corners.first()?)?
            .iter()
            .copied()
            .filter(|&e| {
                let own = corners4(&self.mesh.elements[e]);
                corners.iter().all(|n| own.contains(n))
            })
            .collect();
        let whole = list.iter().all(|&e| self.alive[e]);
        (whole && list.iter().any(|&e| curved(self.mesh, e))).then_some(list)
    }

    /// The six-fold volume of the elements with these corners.
    fn volume(&self, elements: &[[usize; 4]]) -> f64 {
        elements
            .iter()
            .map(|c| signed(&c.map(|n| self.mesh.nodes[n])))
            .sum()
    }

    /// Whether `new` fill what `old` did, but for `between`, and are better.
    fn improves(&self, old: &[[usize; 4]], new: &[[usize; 4]], between: f64) -> bool {
        let shapes = |list: &[[usize; 4]]| -> Vec<Form> {
            list.iter()
                .map(|c| form(&c.map(|n| self.mesh.nodes[n])))
                .collect()
        };
        let filled = self.volume(old);
        ((self.volume(new) - filled).abs() - between).abs() <= 1e-9 * filled.abs()
            && self.judge.better(&shapes(old), &shapes(new))
    }

    /// Whether two nodes are the ends of an edge already.
    fn joined(&self, a: usize, b: usize) -> bool {
        let old = self.mesh.elements.iter().zip(self.alive);
        old.filter(|(_, alive)| **alive)
            .map(|(element, _)| element)
            .chain(self.added)
            .any(|element| element[..4].contains(&a) && element[..4].contains(&b))
    }

    /// The edge from `u` to `v` removed: inside the body, or inside one face,
    /// whose two triangles there become the other two of their quadrilateral.
    fn without_edge(&self, u: usize, v: usize) -> Option<Flip> {
        let list = self.around(&[u, v])?;
        if !(2..=MAX_RING).contains(&list.len()) {
            return None;
        }
        // The boundary triangles along the edge: their corners, their face
        // and their far corner.
        let sides: Vec<([usize; 3], u32, usize)> = list
            .iter()
            .flat_map(|&e| (0..4).map(move |local| side(&self.mesh.elements[e], local)))
            .filter(|t| t.contains(&u) && t.contains(&v))
            .filter_map(|t| {
                let far = t.into_iter().find(|&n| n != u && n != v)?;
                Some((t, *self.tags.get(&t)?, far))
            })
            .collect();
        let point = |n: usize| self.mesh.nodes[n];
        // On a curved face the two pairs of triangles have a tetrahedron
        // between them.
        let mut between = 0.0;
        let (ring, diagonals) = match sides[..] {
            [] => (ring_round(self.mesh, &list, u, v)?, None),
            [(s, f, a), (t, g, b)] if f == g => {
                let (a, b) = (a.min(b), a.max(b));
                if !self.onto.flat([f, f]) {
                    let own = self.onto.cut([f, f], point(u), point(v))?;
                    let allowed = own.max(CUT * v3::distance(point(a), point(b)));
                    if self.onto.cut([f, f], point(a), point(b))? > allowed {
                        return None;
                    }
                    between = signed(&[u, v, a, b].map(point)).abs();
                }
                let diagonals = Diagonals {
                    old_sides: vec![s, t],
                    new_sides: vec![(key3([a, b, u]), f), (key3([a, b, v]), f)],
                    gone: (u, v),
                    new: (a, b),
                    face: f,
                };
                (ring_open(self.mesh, &list, u, v, a, b)?, Some(diagonals))
            }
            _ => return None,
        };
        let old: Vec<[usize; 4]> = list
            .iter()
            .map(|&e| corners4(&self.mesh.elements[e]))
            .collect();
        let low = Place::of(list.iter().map(|&e| form_of(self.mesh, e)))
            .low
            .ratio;
        let new = self.judge.goals(low).into_iter().find_map(|goal| {
            let (_, new) = best_removal(&self.mesh.nodes, &ring, u, v, goal)?;
            self.improves(&old, &new, between).then_some(new)
        })?;
        // On a plane the line between the far corners runs inside the old
        // elements; beside a curved face it may be another element's edge.
        if between > 0.0
            && diagonals
                .as_ref()
                .is_some_and(|d| self.joined(d.new.0, d.new.1))
        {
            return None;
        }
        self.flip(list, &new, diagonals)
    }

    /// The two elements on the inner face `face` replaced by the three round
    /// the line between their far corners.
    fn through_face(&self, face: [usize; 3]) -> Option<Flip> {
        if self.tags.contains_key(&face) {
            return None;
        }
        let list = self.around(&face)?;
        let [e, f] = list[..] else {
            return None;
        };
        let old = [e, f].map(|e| corners4(&self.mesh.elements[e]));
        let far = |c: &[usize; 4]| c.iter().copied().find(|n| !face.contains(n));
        let (a, b) = (far(&old[0])?, far(&old[1])?);
        let new = [[0, 1], [1, 2], [2, 0]].map(|[i, j]| {
            let c = [a, b, face[i], face[j]];
            if signed(&c.map(|n| self.mesh.nodes[n])) < 0.0 {
                [b, a, face[i], face[j]]
            } else {
                c
            }
        });
        if !self.improves(&old, &new, 0.0) {
            return None;
        }
        self.flip(list, &new, None)
    }

    /// How many of the elements with these corners have two sides on one curved
    /// face, `sides` the boundary triangles that come: with the edges curved
    /// such an element is flat at the ends of the two sides' common edge.
    fn on_a_face_twice(&self, elements: &[[usize; 4]], sides: &[([usize; 3], u32)]) -> usize {
        let twice = |c: &&[usize; 4]| {
            let faces: Vec<u32> = [[1, 2, 3], [0, 2, 3], [0, 1, 3], [0, 1, 2]]
                .iter()
                .filter_map(|t| {
                    let key = key3(t.map(|k| c[k]));
                    let new = sides.iter().find(|s| s.0 == key).map(|s| s.1);
                    new.or_else(|| self.tags.get(&key).copied())
                })
                .filter(|&f| !self.onto.flat([f, f]))
                .collect();
            (1..faces.len()).any(|i| faces[..i].contains(&faces[i]))
        };
        elements.iter().filter(twice).count()
    }

    /// The flip of `old` into elements of the corners `new`, their edges'
    /// mid nodes where they were and the new edges' at the middles, but for
    /// one on a curved face ([`Shape::mid_on`]): on it, or, where an element
    /// is not valid then, at the middle too, as the volume mesher keeps such
    /// edges. None where one is not valid or more of them have two sides on one
    /// curved face.
    fn flip(
        &self,
        old: Vec<usize>,
        new: &[[usize; 4]],
        diagonals: Option<Diagonals>,
    ) -> Option<Flip> {
        let mesh = self.mesh;
        let corners: Vec<[usize; 4]> = old.iter().map(|&e| corners4(&mesh.elements[e])).collect();
        let coming = diagonals
            .as_ref()
            .map_or(&[][..], |d| d.new_sides.as_slice());
        if self.on_a_face_twice(new, coming) > self.on_a_face_twice(&corners, &[]) {
            return None;
        }
        let ordered = |a: usize, b: usize| (a.min(b), a.max(b));
        let mut mids: IdMap<(usize, usize), usize> = IdMap::default();
        for &e in &old {
            let element = &mesh.elements[e];
            for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
                mids.insert(ordered(element[*i], element[*j]), element[4 + k]);
            }
        }
        // Where the mid node of an edge on the face belongs, and whether one
        // is off that.
        let belongs = |(a, b): (usize, usize), face: u32| {
            self.shape
                .mid_on(Some((face, face)), mesh.nodes[a], mesh.nodes[b])
        };
        let short = |(a, b): (usize, usize), at: Vec3, place: Vec3| {
            v3::distance(at, place) > SNAPPED * v3::distance(mesh.nodes[a], mesh.nodes[b])
        };
        // The new edge on the face with its mid node's place, and whether the
        // one that goes was short of its own.
        let (on_face, was_short) = match &diagonals {
            Some(d) => {
                let at = mesh.nodes[*mids.get(&ordered(d.gone.0, d.gone.1))?];
                let was = belongs(d.gone, d.face).is_some_and(|q| short(d.gone, at, q));
                (Some((d.new, belongs(d.new, d.face)?)), was)
            }
            None => (None, false),
        };
        let count = mesh.nodes.len();
        let mut nodes: Vec<Vec3> = Vec::new();
        // The place among `nodes` of the edge's on the face.
        let mut bent: Option<usize> = None;
        let new: Vec<[usize; 10]> = new
            .iter()
            .map(|c| {
                let mut element = [0usize; 10];
                element[..4].copy_from_slice(c);
                for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
                    let edge = ordered(c[*i], c[*j]);
                    element[4 + k] = *mids.entry(edge).or_insert_with(|| {
                        if on_face.is_some_and(|(own, _)| own == edge) {
                            bent = Some(nodes.len());
                        }
                        let (a, b) = (mesh.nodes[edge.0], mesh.nodes[edge.1]);
                        nodes.push(v3::scale(v3::add(a, b), 0.5));
                        count + nodes.len() - 1
                    });
                }
                element
            })
            .collect();
        let valid = |nodes: &[Vec3]| {
            new.iter().all(|element| {
                let points = element.map(|n| {
                    if n < count {
                        mesh.nodes[n]
                    } else {
                        nodes[n - count]
                    }
                });
                element_validity(ElementKind::Tet10, &points)
                    .is_ok_and(|check| check.validity == Validity::Valid)
            })
        };
        let mut is_short = false;
        if let (Some(k), Some((edge, place))) = (bent, on_face) {
            let middle = nodes[k];
            nodes[k] = place;
            if !valid(&nodes) {
                nodes[k] = middle;
                is_short = short(edge, middle, place);
            }
        }
        if !valid(&nodes) {
            return None;
        }
        let worst = new
            .iter()
            .map(|element| form(&corners4(element).map(|n| mesh.nodes[n])).ratio)
            .fold(f64::INFINITY, f64::min);
        let (old_sides, new_sides) = diagonals
            .map(|d| (d.old_sides, d.new_sides))
            .unwrap_or_default();
        Some(Flip {
            worst,
            old,
            new,
            nodes,
            old_sides,
            new_sides,
            straight: (usize::from(was_short), usize::from(is_short)),
        })
    }
}

/// Flips round the weak elements ([`weak_elements`]), the worst first, where
/// one with a curved edge is concerned and it makes them better; returns how
/// many. An element next to one flipped before it in the pass is left for
/// the next round.
pub(super) fn flip(mesh: &mut VolumeMesh, run: &Run) -> usize {
    let shapes = forms(mesh);
    let judge = Judge::new(&shapes, run.care);
    let weak = weak_elements(&shapes, Aim::Ratio, &judge.floors);
    if weak.is_empty() {
        return 0;
    }
    let round = round_corners(mesh, &weak);
    let shape = Shape::new(mesh, run.surfaces, run.reference);
    let onto = Onto::new(run.surfaces, run.reference);
    let mut tags: IdMap<[usize; 3], u32> = mesh
        .boundary
        .iter()
        .map(|b| (side(&mesh.elements[b.element], b.local), b.face))
        .collect();
    let mut alive = vec![true; mesh.elements.len()];
    let mut added: Vec<[usize; 10]> = Vec::new();
    let mut flips = 0;
    for e in weak {
        if !alive[e] {
            continue;
        }
        let ways = Ways {
            mesh,
            shape: &shape,
            onto: &onto,
            tags: &tags,
            round: &round,
            alive: &alive,
            added: &added,
            judge: &judge,
        };
        let Some(flip) = ways.best(e) else {
            continue;
        };
        for key in &flip.old_sides {
            tags.remove(key);
        }
        tags.extend(flip.new_sides);
        mesh.nodes.extend(flip.nodes);
        let (before, after) = flip.straight;
        mesh.straightened = (mesh.straightened + after).saturating_sub(before);
        for f in flip.old {
            alive[f] = false;
        }
        added.extend(flip.new);
        flips += 1;
    }
    if flips == 0 {
        return 0;
    }
    let mut alive = alive.into_iter();
    mesh.elements.retain(|_| alive.next().unwrap_or(true));
    mesh.elements.extend(added);
    mesh.boundary = mesh
        .elements
        .iter()
        .enumerate()
        .flat_map(|(element, nodes)| {
            let tags = &tags;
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
    flips
}

#[cfg(test)]
mod tests {
    use super::super::{Care, measures, valid};
    use super::*;
    use crate::chords::tests::tet10;
    use crate::surface::FaceSurface;
    use crate::volume::MeshControl;

    /// The nut's circle (mm).
    const RADIUS: f64 = 8.527;

    /// The corner of a plane face between two arcs of the nut's radius that
    /// leave it at 150°, node 0, their next nodes 1 and 2, one inside the
    /// face, 3, and one inside the body, 4: one element across the whole
    /// angle (0.217, its largest angle 148.6°) and one behind it. `place`
    /// puts the plane's points where the face has them.
    fn corner(place: &dyn Fn(Vec3) -> Vec3) -> VolumeMesh {
        let arc = |s: f64, side: f64| -> Vec3 {
            let (sin, cos) = (s / RADIUS).sin_cos();
            let (tilt, along) = 15f64.to_radians().sin_cos();
            let (forth, aside) = (RADIUS * sin, RADIUS * (1.0 - cos));
            place([
                -forth * tilt - aside * along,
                side * (forth * along - aside * tilt),
                0.0,
            ])
        };
        let corners = [
            place([0.0; 3]),
            arc(1.0, 1.0),
            arc(1.0, -1.0),
            place([-1.2, 0.0, 0.0]),
            [-0.5, 0.0, -0.8],
        ];
        let mut mesh = tet10(&corners, &[[0, 1, 2, 4], [1, 2, 3, 4]], &|c| {
            (!c.contains(&4)).then_some(0)
        });
        for (end, side) in [(1, 1.0), (2, -1.0)] {
            let mid = mid_of(&mesh, 0, end);
            mesh.nodes[mid] = arc(0.5, side);
        }
        mesh
    }

    fn mid_of(mesh: &VolumeMesh, a: usize, b: usize) -> usize {
        mesh.elements
            .iter()
            .find_map(|element| {
                let k = TET10_EDGES.iter().position(|&[i, j]| {
                    let ends = [element[i], element[j]];
                    ends.contains(&a) && ends.contains(&b)
                })?;
                Some(element[4 + k])
            })
            .expect("an edge")
    }

    fn flipped(mesh: &mut VolumeMesh, surface: FaceSurface) -> usize {
        let control = MeshControl::new();
        let run = Run {
            surfaces: &[surface],
            reference: None,
            control: &control,
            care: Care::Usual,
        };
        flip(mesh, &run)
    }

    fn plane() -> FaceSurface {
        FaceSurface::Plane {
            point: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
        }
    }

    /// The face's angle at the corner is parted by an edge from it: two
    /// elements of 0.907 with the arcs' mid nodes where they were.
    #[test]
    fn an_edge_from_a_corner_between_two_arcs_parts_the_faces_angle() {
        let mut mesh = corner(&|p| p);
        let before = measures(&mesh);
        assert!((before.low.ratio - 0.217).abs() < 1e-3, "{before:?}");
        let arcs = [mid_of(&mesh, 0, 1), mid_of(&mesh, 0, 2)];
        let at = arcs.map(|n| mesh.nodes[n]);
        assert_eq!(flipped(&mut mesh, plane()), 1);
        let after = measures(&mesh);
        assert_eq!(after.count, 2);
        assert!((after.low.ratio - 0.9069).abs() < 1e-3, "{after:?}");
        assert!((0..2).all(|e| valid(&mesh, e)));
        assert_eq!([mid_of(&mesh, 0, 1), mid_of(&mesh, 0, 2)], arcs);
        assert_eq!(arcs.map(|n| mesh.nodes[n]), at);
        let mut sides: Vec<[usize; 3]> = mesh
            .boundary
            .iter()
            .map(|b| side(&mesh.elements[b.element], b.local))
            .collect();
        sides.sort_unstable();
        assert_eq!(sides, [[0, 1, 3], [0, 2, 3]]);
        assert_eq!(flipped(&mut mesh, plane()), 0);
    }

    /// The plane rolled onto a cylinder of `radius` about a line along Y,
    /// which touches it at the corner.
    fn rolled(radius: f64) -> (VolumeMesh, FaceSurface) {
        let mesh = corner(&|p| {
            let (sin, cos) = (p[0] / radius).sin_cos();
            [radius * sin, p[1], radius * (cos - 1.0)]
        });
        let cylinder = FaceSurface::Cylinder {
            origin: [0.0, 0.0, -radius],
            axis: [0.0, 1.0, 0.0],
            radius,
        };
        (mesh, cylinder)
    }

    /// The same corner on a cylinder of 5 mm: the new edge's mid node lies on
    /// it. On one of 1 mm the edge would cut across it by 0.155 of its
    /// length, twice what it may, and the line through the two elements'
    /// inner face would leave one with two sides on the cylinder.
    #[test]
    fn on_a_curved_face_the_new_edge_follows_it() {
        let (mut mesh, cylinder) = rolled(5.0);
        assert_eq!(flipped(&mut mesh, cylinder), 1);
        let after = measures(&mesh);
        assert!((after.low.ratio - 0.8848).abs() < 1e-3, "{after:?}");
        assert!((0..2).all(|e| valid(&mesh, e)));
        let p = mesh.nodes[mid_of(&mesh, 0, 3)];
        assert!((p[0].hypot(p[2] + 5.0) - 5.0).abs() < 1e-9, "{p:?}");
        assert_eq!(mesh.straightened, 0);

        let (mut mesh, cylinder) = rolled(1.0);
        let before = mesh.clone();
        assert_eq!(flipped(&mut mesh, cylinder), 0);
        assert_eq!(mesh, before);
    }

    /// With straight edges the flip is the other pass's.
    #[test]
    fn straight_elements_are_left_to_the_other_flips() {
        let mut mesh = corner(&|p| p);
        for end in [1, 2] {
            let mid = mid_of(&mesh, 0, end);
            mesh.nodes[mid] = v3::scale(mesh.nodes[end], 0.5);
        }
        assert_eq!(flipped(&mut mesh, plane()), 0);
    }
}
