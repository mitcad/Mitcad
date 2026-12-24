// SPDX-License-Identifier: MIT
//! Multi-face removal on the radius ratio (mitcad#5950).
//!
//! The inverse of edge removal, after B. M. Klingner and J. R. Shewchuk,
//! *Aggressive tetrahedral mesh improvement*, IMR 2007 (and J. R.
//! Shewchuk, *Two discrete optimization algorithms for the topological
//! improvement of tetrahedral meshes*, 2002). A face `x y z` is sandwiched
//! between two corners `a` and `b` when the elements on its two sides are
//! `a x y z` and `b x y z`. Two sandwiched faces of the same corners that
//! share an edge do so across an edge with exactly those four elements round
//! it. A set of such faces that forms a disc, every corner on its rim, is
//! taken out with the elements on its two sides: `2 k` elements become the
//! `k + 2` elements round the new edge `a`–`b`, one per edge of the rim.
//! With one face it is the 2-3 flip, which [`super::flip_and_split`] makes itself;
//! with two the 4-4 flip; with more, a removal no single flip reaches,
//! and one that lowers the element count where the mesh has more elements
//! than the reference mesher's.
//!
//! The faces sandwiched between the two apexes of a starting face are found
//! across its edges, breadth first, up to [`MAX_FACES`]; the subset taken out
//! is chosen on that tree by a dynamic programme for the goal
//! ([`super::goal`]): the largest smallest radius ratio of the new elements,
//! or the largest rise of the mesh's mean with no new element below the
//! floor. Across each edge of a face taken out, the neighbour is taken out
//! too where the best of its own subtree is better than the one new element
//! on that edge. The removal is made where [`Judge::better`] finds its new
//! elements better than the old ones.

use mitcad_fea::mesh::{TET10_EDGES, TET10_FACES};
use mitcad_vec3::Vec3;

use super::goal::{FLIP_GAIN, Form, Goal, Judge};
use super::{MAX_RING, corners4, form, key3, radius_ratio, signed};
use crate::hash::{IdMap, IdSet};
use crate::volume::VolumeMesh;

/// The most faces one removal takes out: ten elements become seven, the
/// inverse of the largest edge removal ([`MAX_RING`]).
pub const MAX_FACES: usize = MAX_RING - 2;

fn ordered(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

/// The element with corners `c`, positively oriented.
fn orient(nodes: &[Vec3], c: [usize; 4]) -> [usize; 4] {
    if signed(&c.map(|n| nodes[n])) < 0.0 {
        [c[1], c[0], c[2], c[3]]
    } else {
        c
    }
}

/// A face sandwiched between the two corners of a removal.
#[derive(Debug)]
struct Sandwiched {
    /// Its corners, in ascending order.
    corners: [usize; 3],
    /// The elements on its two sides: with the first corner, with the
    /// second.
    sides: [usize; 2],
    /// The edge it shares with the face it was reached from.
    parent: Option<(usize, usize)>,
    /// The faces reached across its other edges, with the edge.
    children: Vec<((usize, usize), usize)>,
}

/// The mesh's adjacency among the straight elements still in it.
struct Adjacency<'a> {
    mesh: &'a VolumeMesh,
    /// Each interior face's straight elements.
    by_face: IdMap<[usize; 3], Vec<usize>>,
    /// Each edge's straight elements.
    by_edge: IdMap<(usize, usize), Vec<usize>>,
    /// The number of elements round each edge, curved ones too.
    round: IdMap<(usize, usize), usize>,
    /// The edges on the boundary.
    boundary_edges: IdSet<(usize, usize)>,
}

impl<'a> Adjacency<'a> {
    fn new(
        mesh: &'a VolumeMesh,
        boundary: &IdMap<[usize; 3], u32>,
        straight: &[bool],
        alive: &[bool],
    ) -> Self {
        let mut by_face: IdMap<[usize; 3], Vec<usize>> = IdMap::default();
        let mut by_edge: IdMap<(usize, usize), Vec<usize>> = IdMap::default();
        let mut round: IdMap<(usize, usize), usize> = IdMap::default();
        for (e, element) in mesh.elements.iter().enumerate() {
            let usable = straight[e] && alive[e];
            for [i, j] in TET10_EDGES {
                let edge = ordered(element[i], element[j]);
                *round.entry(edge).or_default() += 1;
                if usable {
                    by_edge.entry(edge).or_default().push(e);
                }
            }
            if usable {
                for face in TET10_FACES {
                    let key = key3([0, 1, 2].map(|k| element[face[k]]));
                    if !boundary.contains_key(&key) {
                        by_face.entry(key).or_default().push(e);
                    }
                }
            }
        }
        let boundary_edges = boundary
            .keys()
            .flat_map(|key| (0..3).map(move |k| ordered(key[k], key[(k + 1) % 3])))
            .collect();
        Self {
            mesh,
            by_face,
            by_edge,
            round,
            boundary_edges,
        }
    }

    fn has(&self, e: usize, n: usize) -> bool {
        self.mesh.elements[e][..4].contains(&n)
    }

    /// The face sandwiched between `a` and `b` across `edge` from the face
    /// whose elements are `sides`: its corners and its elements (with `a`,
    /// with `b`); none when the edge does not have exactly those four
    /// straight elements round it, all still in the mesh.
    fn across(
        &self,
        alive: &[bool],
        (a, b): (usize, usize),
        edge: (usize, usize),
        sides: [usize; 2],
    ) -> Option<([usize; 3], [usize; 2])> {
        if self.boundary_edges.contains(&edge) || self.round.get(&edge) != Some(&4) {
            return None;
        }
        let list = self.by_edge.get(&edge)?;
        if list.len() != 4 || list.iter().any(|&t| !alive[t]) {
            return None;
        }
        let others: Vec<usize> = list
            .iter()
            .copied()
            .filter(|t| !sides.contains(t))
            .collect();
        let [t1, t2] = others[..] else {
            return None;
        };
        let (ta, tb) = if self.has(t1, a) && self.has(t2, b) {
            (t1, t2)
        } else if self.has(t1, b) && self.has(t2, a) {
            (t2, t1)
        } else {
            return None;
        };
        let far = |t: usize| {
            self.mesh.elements[t][..4]
                .iter()
                .copied()
                .find(|&n| n != edge.0 && n != edge.1 && n != a && n != b)
        };
        let w = far(ta)?;
        if far(tb)? != w {
            return None;
        }
        let corners = key3([edge.0, edge.1, w]);
        match self.by_face.get(&corners).map(|l| &l[..]) {
            Some(&[p, q]) if (p == ta && q == tb) || (p == tb && q == ta) => {
                Some((corners, [ta, tb]))
            }
            _ => None,
        }
    }
}

/// The faces sandwiched between the apexes of the interior face `start`
/// (elements `e` and `f`), found across the edges of those found before,
/// the start first and every face after the one it was reached from; with
/// the apexes. None when there are fewer than two.
fn sandwiched(
    adjacency: &Adjacency,
    alive: &[bool],
    start: [usize; 3],
    e: usize,
    f: usize,
) -> Option<((usize, usize), Vec<Sandwiched>)> {
    let mesh = adjacency.mesh;
    let apex = |x: usize| {
        mesh.elements[x][..4]
            .iter()
            .copied()
            .find(|n| !start.contains(n))
    };
    let (a, b) = (apex(e)?, apex(f)?);
    let mut faces = vec![Sandwiched {
        corners: start,
        sides: [e, f],
        parent: None,
        children: Vec::new(),
    }];
    let mut seen: IdSet<[usize; 3]> = IdSet::default();
    seen.insert(start);
    let mut next = 0;
    while next < faces.len() && faces.len() < MAX_FACES {
        let (corners, sides, parent) = (faces[next].corners, faces[next].sides, faces[next].parent);
        for k in 0..3 {
            if faces.len() >= MAX_FACES {
                break;
            }
            let edge = ordered(corners[k], corners[(k + 1) % 3]);
            if parent == Some(edge) {
                continue;
            }
            let Some((found, found_sides)) = adjacency.across(alive, (a, b), edge, sides) else {
                continue;
            };
            if !seen.insert(found) {
                continue;
            }
            let child = faces.len();
            faces.push(Sandwiched {
                corners: found,
                sides: found_sides,
                parent: Some(edge),
                children: Vec::new(),
            });
            faces[next].children.push((edge, child));
        }
        next += 1;
    }
    (faces.len() >= 2).then_some(((a, b), faces))
}

/// The best removal by `goal` of the start of `faces` with others of them
/// ([`sandwiched`]): the elements it takes out and the new ones, positively
/// oriented; none when it would take out fewer than two faces or its faces
/// do not form a disc with every corner on its rim, or the new elements do
/// not fill what the old ones did. `forms` holds the mesh's elements'
/// shapes.
fn best(
    mesh: &VolumeMesh,
    forms: &[Form],
    (a, b): (usize, usize),
    faces: &[Sandwiched],
    judge: &Judge,
    goal: Goal,
) -> Option<(Vec<usize>, Vec<[usize; 4]>)> {
    let new_element = |(x, y): (usize, usize)| orient(&mesh.nodes, [a, b, x, y]);
    // The value of the one new element on an edge that stays.
    let left = |edge: (usize, usize)| {
        let value = goal.value(&[radius_ratio(&new_element(edge).map(|n| mesh.nodes[n]))]);
        match goal {
            Goal::Worst => value,
            Goal::Mean { .. } => value - judge.mean,
        }
    };
    // The value of taking a face's own two elements out: they count against
    // the mean's rise.
    let taken = |face: &Sandwiched| match goal {
        Goal::Worst => goal.nothing(),
        Goal::Mean { .. } => -judge.gain(&face.sides.map(|t| forms[t])),
    };
    // value[i]: the best value of the new elements on the edges of face i's
    // subtree, face i taken out; take[i]: whether face i is taken out with
    // its parent.
    let mut value = vec![f64::NEG_INFINITY; faces.len()];
    let mut take = vec![false; faces.len()];
    for i in (0..faces.len()).rev() {
        let mut total = taken(&faces[i]);
        for k in 0..3 {
            let corners = faces[i].corners;
            let edge = ordered(corners[k], corners[(k + 1) % 3]);
            if faces[i].parent == Some(edge) {
                continue;
            }
            let leave = left(edge);
            let here = match faces[i].children.iter().find(|(e, _)| *e == edge) {
                Some(&(_, c)) if value[c] > leave => {
                    take[c] = true;
                    value[c]
                }
                _ => leave,
            };
            total = goal.join(total, here);
        }
        value[i] = total;
    }
    if value[0] == f64::NEG_INFINITY {
        return None;
    }
    let mut chosen = Vec::new();
    let mut pending = vec![0];
    while let Some(i) = pending.pop() {
        chosen.push(i);
        pending.extend(
            faces[i]
                .children
                .iter()
                .filter(|(_, c)| take[*c])
                .map(|(_, c)| *c),
        );
    }
    if chosen.len() < 2 {
        return None;
    }
    // The rim: the edges of one chosen face only.
    let mut count: IdMap<(usize, usize), usize> = IdMap::default();
    for &i in &chosen {
        let c = faces[i].corners;
        for k in 0..3 {
            *count.entry(ordered(c[k], c[(k + 1) % 3])).or_default() += 1;
        }
    }
    let mut rim: Vec<(usize, usize)> = count
        .iter()
        .filter(|&(_, &n)| n == 1)
        .map(|(edge, _)| *edge)
        .collect();
    rim.sort_unstable();
    // A disc of k triangles with every corner on its rim has k + 2 rim
    // edges; a corner inside would lose all its elements.
    let on_rim: IdSet<usize> = rim.iter().flat_map(|&(x, y)| [x, y]).collect();
    if rim.len() != chosen.len() + 2
        || chosen
            .iter()
            .any(|&i| faces[i].corners.iter().any(|n| !on_rim.contains(n)))
    {
        return None;
    }
    let old: Vec<usize> = chosen.iter().flat_map(|&i| faces[i].sides).collect();
    let new: Vec<[usize; 4]> = rim.into_iter().map(new_element).collect();
    // The new elements fill what the old ones did, every one turned the
    // right way (with one turned over, their volumes' sum is larger).
    let volume = |c: [usize; 4]| signed(&c.map(|n| mesh.nodes[n]));
    let old_volume: f64 = old
        .iter()
        .map(|&t| volume(corners4(&mesh.elements[t])))
        .sum();
    let new_volume: f64 = new.iter().map(|&c| volume(c)).sum();
    if old_volume.is_nan()
        || old_volume <= 0.0
        || (new_volume - old_volume).abs() > 1e-9 * old_volume
    {
        return None;
    }
    Some((old, new))
}

/// One pass of multi-face removals over the straight elements still in the
/// mesh (`alive`), the boundary's faces (`boundary`, by their corners)
/// never taken out; each removal's elements marked gone and the new ones
/// added, judged by `judge` on the elements' shapes `forms`. A face is
/// a start when the worse of its two elements is no better than the mesh's
/// mean. Returns the removals made.
pub(super) fn removals(
    mesh: &VolumeMesh,
    boundary: &IdMap<[usize; 3], u32>,
    straight: &[bool],
    forms: &[Form],
    judge: &Judge,
    alive: &mut [bool],
    added: &mut Vec<[usize; 4]>,
) -> usize {
    let adjacency = Adjacency::new(mesh, boundary, straight, alive);
    let mut starts: Vec<([usize; 3], usize, usize)> = adjacency
        .by_face
        .iter()
        .filter_map(|(key, list)| match list[..] {
            [e, f] if forms[e].ratio.min(forms[f].ratio) <= judge.mean + FLIP_GAIN => {
                Some((*key, e, f))
            }
            _ => None,
        })
        .collect();
    starts.sort_unstable();
    let mut made = 0;
    for (start, e, f) in starts {
        if !alive[e] || !alive[f] {
            continue;
        }
        let Some((apexes, faces)) = sandwiched(&adjacency, alive, start, e, f) else {
            continue;
        };
        let better = judge
            .goals(forms[e].ratio.min(forms[f].ratio))
            .into_iter()
            .find_map(|goal| {
                let (old, new) = best(mesh, forms, apexes, &faces, judge, goal)?;
                let old_forms: Vec<Form> = old.iter().map(|&t| forms[t]).collect();
                let new_forms: Vec<Form> = new
                    .iter()
                    .map(|c| form(&c.map(|n| mesh.nodes[n])))
                    .collect();
                judge.better(&old_forms, &new_forms).then_some((old, new))
            });
        if let Some((old, new)) = better {
            for &t in &old {
                alive[t] = false;
            }
            added.extend(new);
            made += 1;
        }
    }
    made
}

#[cfg(test)]
mod tests {
    use super::super::tests::straight_mesh;
    use super::super::{Care, Form, Judge, flip, form, radius_ratio, signed};
    use super::removals;
    use crate::hash::IdMap;
    use crate::volume::VolumeMesh;

    /// A regular pentagon of radius 1 in the plane z = 0 triangulated as a
    /// fan from its first corner, each triangle with the apexes (0, 0, ±h):
    /// six elements, the corners 0 to 4 round the pentagon, the apexes 5
    /// and 6.
    fn pentagon(h: f64) -> VolumeMesh {
        let mut nodes: Vec<[f64; 3]> = (0..5)
            .map(|i| {
                let t = 2.0 * std::f64::consts::PI * i as f64 / 5.0;
                [t.cos(), t.sin(), 0.0]
            })
            .collect();
        nodes.push([0.0, 0.0, h]);
        nodes.push([0.0, 0.0, -h]);
        let mut tets = Vec::new();
        for [x, y, z] in [[0, 1, 2], [0, 2, 3], [0, 3, 4]] {
            tets.push([x, y, z, 5]);
            tets.push([x, y, z, 6]);
        }
        straight_mesh(nodes, &tets)
    }

    fn ratio(mesh: &VolumeMesh, c: [usize; 4]) -> f64 {
        radius_ratio(&c.map(|n| mesh.nodes[n]))
    }

    /// The removals of a mesh without a boundary: how many, the elements
    /// still in it and the new ones.
    fn removed(mesh: &VolumeMesh) -> (usize, Vec<bool>, Vec<[usize; 4]>) {
        let forms: Vec<Form> = mesh
            .elements
            .iter()
            .map(|e| form(&[e[0], e[1], e[2], e[3]].map(|n| mesh.nodes[n])))
            .collect();
        let straight = vec![true; forms.len()];
        let (mut alive, mut added) = (straight.clone(), Vec::new());
        let made = removals(
            mesh,
            &IdMap::default(),
            &straight,
            &forms,
            &Judge::new(&forms, Care::Usual),
            &mut alive,
            &mut added,
        );
        (made, alive, added)
    }

    fn volume(mesh: &VolumeMesh, c: [usize; 4]) -> f64 {
        signed(&c.map(|n| mesh.nodes[n]))
    }

    /// The pentagon's three faces between apexes at ±1 (worst radius ratio
    /// 0.62) are taken out together: the six elements become the five round
    /// the line between the apexes (each 0.81), which neither a 2-3 flip
    /// (one face) nor a 4-4 flip (two faces) makes, filling the same volume.
    #[test]
    fn three_faces_between_two_corners_become_five_elements_round_them() {
        let mesh = pentagon(1.0);
        let old_volume: f64 = mesh
            .elements
            .iter()
            .map(|e| volume(&mesh, [e[0], e[1], e[2], e[3]]))
            .sum();
        let before = mesh
            .elements
            .iter()
            .map(|e| ratio(&mesh, [e[0], e[1], e[2], e[3]]))
            .fold(f64::INFINITY, f64::min);
        assert!((before - 0.623).abs() < 1e-3, "{before}");
        let (made, alive, added) = removed(&mesh);
        assert_eq!(made, 1);
        assert!(alive.iter().all(|a| !a));
        assert_eq!(added.len(), 5);
        for &c in &added {
            assert!(c.contains(&5) && c.contains(&6), "{c:?}");
            assert!(ratio(&mesh, c) > 0.81, "{c:?}");
        }
        let new_volume: f64 = added.iter().map(|&c| volume(&mesh, c)).sum();
        assert!((new_volume - old_volume).abs() < 1e-12 * old_volume);
    }

    /// The same six elements in a body whose worst element (0.396) is
    /// elsewhere are above the floor: the three faces go for the mean, the
    /// five elements' 0.81 above the six's 0.69, though none was poor.
    #[test]
    fn faces_above_the_floor_are_taken_out_for_the_mean() {
        let mut nodes = pentagon(1.0).nodes[..7].to_vec();
        nodes.extend([
            [10.0, 0.0, 0.0],
            [11.0, 0.0, 0.0],
            [10.5, 0.9, 0.0],
            [10.5, 0.3, 0.25],
        ]);
        let mut tets = vec![[7, 8, 9, 10]];
        for [x, y, z] in [[0, 1, 2], [0, 2, 3], [0, 3, 4]] {
            tets.push([x, y, z, 5]);
            tets.push([x, y, z, 6]);
        }
        let mesh = straight_mesh(nodes, &tets);
        let (made, alive, added) = removed(&mesh);
        assert_eq!(made, 1);
        assert_eq!(added.len(), 5);
        assert!(alive[0] && alive[1..].iter().all(|a| !a), "{alive:?}");
    }

    /// With the apexes at ±2 the five elements round their long line would
    /// be worse (0.32) than the six (0.62): nothing is taken out.
    #[test]
    fn faces_between_far_corners_stay() {
        let mesh = pentagon(2.0);
        let (made, alive, added) = removed(&mesh);
        assert_eq!(made, 0);
        assert!(alive.iter().all(|a| *a));
        assert!(added.is_empty());
    }

    /// The same three faces through the improvement's flips: one removal,
    /// five tet10 elements round the line between the apexes, their mid
    /// nodes at their edges' middles.
    #[test]
    fn the_flips_take_the_faces_out() {
        let mut mesh = pentagon(1.0);
        assert_eq!(flip(&mut mesh, &[], false), 1);
        assert_eq!(mesh.elements.len(), 5);
        for element in &mesh.elements {
            assert!(element[..4].contains(&5) && element[..4].contains(&6));
        }
    }

    /// Four elements round the long axis of an octahedron (from (0, 0, 2)
    /// to (0, 0, -2), radius ratio 0.29) become four round a diagonal of
    /// its square (0.80): the 4-4 flip, the removal of the two faces between
    /// the square's opposite corners.
    #[test]
    fn four_elements_round_a_long_edge_are_turned_round_a_diagonal() {
        let mut nodes: Vec<[f64; 3]> = (0..4)
            .map(|i| {
                let t = std::f64::consts::FRAC_PI_2 * i as f64;
                [t.cos(), t.sin(), 0.0]
            })
            .collect();
        nodes.push([0.0, 0.0, 2.0]);
        nodes.push([0.0, 0.0, -2.0]);
        let tets: Vec<[usize; 4]> = (0..4).map(|i| [i, (i + 1) % 4, 4, 5]).collect();
        let mut mesh = straight_mesh(nodes, &tets);
        let worst = |mesh: &VolumeMesh| {
            mesh.elements
                .iter()
                .map(|e| ratio(mesh, [e[0], e[1], e[2], e[3]]))
                .fold(f64::INFINITY, f64::min)
        };
        assert!((worst(&mesh) - 0.294).abs() < 1e-3);
        assert_eq!(flip(&mut mesh, &[], false), 1);
        assert_eq!(mesh.elements.len(), 4);
        assert!(worst(&mesh) > 0.79, "{}", worst(&mesh));
        for element in &mesh.elements {
            assert!(!(element[..4].contains(&4) && element[..4].contains(&5)));
        }
    }
}
