// SPDX-License-Identifier: MIT
//! Where the smoothing puts one node, and which nodes may be placed at the
//! same time (mitcad#5949).
//!
//! The smoothing took up to 45 s of the 120 s a body has in the comparison:
//! three bodies of 240 000 to 330 000 elements ran out of them in it. Two
//! nodes without a common element do not see each other's move, so the nodes
//! are divided into classes of such ones ([`classes`]), and the places of a
//! class's nodes are found at the same time ([`settle`], which changes
//! nothing). Whether the elements round a node are valid with it there, by
//! FieldCraft's certified test, reads only nodes of those elements, so it is
//! found with them ([`moved`]): left to the one thread that then makes the
//! moves, it kept the first smoothing of a body of the comparison at 27 s,
//! 31 s before any of it was parallel. The classes depend on the mesh alone and are taken one after
//! another, so the mesh is the same whatever the number of threads.

use fieldcraft_mesh::quality::{Validity, element_validity};
use fieldcraft_model::ElementKind;
use mitcad_fea::mesh::TET10_EDGES;
use mitcad_vec3::{self as v3, Vec3};

use super::boundary::{Star, bulge, directions, mean_edge, places, put_back};
use super::goal::{Floors, Goal, Place, StarQuality};
use super::{DIFFERENCE, Freedom, GOOD, HALVINGS, STEPS, Shape, Stars, corners4, form};
use crate::volume::VolumeMesh;

/// The nodes one task places: a node takes some tens of microseconds.
pub(super) const GRAIN: usize = 64;

/// The nodes `nodes` (in ascending order) divided so that no two of a class
/// have a common element: each in the first class none of its neighbours is
/// in, in their order.
pub(super) fn classes(mesh: &VolumeMesh, stars: &Stars, nodes: &[usize]) -> Vec<Vec<usize>> {
    let mut class_of = vec![usize::MAX; mesh.nodes.len()];
    let mut classes: Vec<Vec<usize>> = Vec::new();
    // The last node a neighbour of which was seen in each class.
    let mut seen_by: Vec<usize> = Vec::new();
    for &n in nodes {
        for &e in &stars.of[&n] {
            for other in corners4(&mesh.elements[e]) {
                if let Some(seen) = seen_by.get_mut(class_of[other]) {
                    *seen = n;
                }
            }
        }
        let class = seen_by
            .iter()
            .position(|&seen| seen != n)
            .unwrap_or(classes.len());
        if class == classes.len() {
            classes.push(Vec::new());
            seen_by.push(usize::MAX);
        }
        class_of[n] = class;
        classes[class].push(n);
    }
    classes
}

/// The shapes of `star` with its node at `p`; none when an element would be
/// flat or turned over.
fn quality(star: &Star, p: Vec3) -> Option<StarQuality> {
    let mut quality = StarQuality {
        inverse: 0.0,
        place: Place::of([]),
    };
    for &(mut x, k) in star {
        x[k] = p;
        let shape = form(&x);
        if shape.ratio.is_nan() || shape.ratio <= 1e-9 {
            return None;
        }
        quality.inverse += 1.0 / shape.ratio;
        quality.place.add(shape);
    }
    Some(quality)
}

/// Where node `n`, `star` the elements round it, goes: up to [`STEPS`]
/// steps of steepest descent of its goal's measure ([`Goal`]) within its
/// freedom, with a backtracking line search, each kept only when the goal
/// and `floors` allow what it does to the elements round it. None where it
/// stays.
pub(super) fn settle(
    mesh: &VolumeMesh,
    shape: &Shape,
    star: &[usize],
    n: usize,
    freedom: Freedom,
    floors: &Floors,
) -> Option<Vec3> {
    let at = mesh.nodes[n];
    let star = places(mesh, star, n);
    let start = quality(&star, at)?;
    let mut now = start.place;
    if now.low.ratio >= GOOD {
        return None;
    }
    let goal = Goal::of(now.low.ratio, floors.ratio);
    let mut e0 = goal.objective(&start);
    let mean_edge = mean_edge(&star, at);
    let h = DIFFERENCE * mean_edge;
    let onto = |q: Vec3| put_back(shape, freedom, at, mean_edge, q);
    let mut p = at;
    for _ in 0..STEPS {
        // The measure's gradient in the node's directions.
        let Some(dirs) = directions(shape, freedom, p) else {
            break;
        };
        let measure = |t: f64, d: Vec3| {
            onto(v3::add_scaled(p, d, t))
                .and_then(|q| quality(&star, q))
                .map(|s| goal.objective(&s))
        };
        let mut g = [0.0; 3];
        let mut known = true;
        for &d in &dirs {
            let (Some(ep), Some(em)) = (measure(h, d), measure(-h, d)) else {
                known = false;
                break;
            };
            g = v3::add_scaled(g, d, (ep - em) / (2.0 * h));
        }
        let length = v3::norm(g);
        if !known || length.is_nan() || length <= 0.0 {
            break;
        }
        // A first step of a fifth of the mean edge.
        let mut step = 0.2 * mean_edge / length;
        let mut taken = false;
        for _ in 0..HALVINGS {
            if let Some(q) = onto(v3::add_scaled(p, g, -step))
                && let Some(s1) = quality(&star, q)
                && goal.objective(&s1) < e0
                && goal.allows(s1.place.low.ratio, now.low.ratio, GOOD)
                && floors.keeps(&s1.place, &now)
            {
                (p, e0, now) = (q, goal.objective(&s1), s1.place);
                taken = true;
                break;
            }
            step *= 0.5;
        }
        if !taken {
            break;
        }
    }
    (p != at).then_some(p)
}

/// What a node's try came to.
pub(super) enum Moved {
    /// No better place.
    Stays,
    /// A better place, but not with its edges' mid nodes where they belong
    /// and every element round it valid.
    Held,
    /// The node and its edges' mid nodes with their new places.
    To(Vec<(usize, Vec3)>),
}

/// Where node `n` and its edges' mid nodes go ([`settle`]), `star` the
/// elements round it. The mid nodes go where they belong
/// ([`Shape::mid`]). Kept when its edges on a free-form face cut no further
/// across it ([`bulge`]) and the elements with a curved edge, `curved` of all
/// or every one for a node on a curved face, are valid. Nothing is read but
/// `star`'s nodes, so nodes without a common element do not see each other.
pub(super) fn moved(
    mesh: &VolumeMesh,
    shape: &Shape,
    star: &[usize],
    (n, freedom): (usize, Freedom),
    floors: &Floors,
    curved: &[bool],
) -> Moved {
    let Some(p) = settle(mesh, shape, star, n, freedom, floors) else {
        return Moved::Stays;
    };
    let mut nodes: Vec<(usize, Vec3)> = vec![(n, p)];
    for &e in star {
        let element = &mesh.elements[e];
        for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
            let (a, b, mid) = (element[*i], element[*j], element[4 + k]);
            let other = match (a == n, b == n) {
                (true, _) => b,
                (_, true) => a,
                _ => continue,
            };
            if nodes.iter().any(|&(m, _)| m == mid) {
                continue;
            }
            match shape.mid(n, other, p, mesh.nodes[other]) {
                Some(q) => nodes.push((mid, q)),
                None => return Moved::Held,
            }
        }
    }
    let before = bulge(mesh, shape, star, (n, mesh.nodes[n]), freedom);
    if !before.allows(bulge(mesh, shape, star, (n, p), freedom)) {
        return Moved::Held;
    }
    let on_curved = !matches!(
        freedom,
        Freedom::Free | Freedom::Plane(_) | Freedom::Line(..)
    );
    let place = |m: usize| {
        nodes
            .iter()
            .find(|x| x.0 == m)
            .map_or(mesh.nodes[m], |x| x.1)
    };
    let valid = star.iter().filter(|&&e| on_curved || curved[e]).all(|&e| {
        element_validity(ElementKind::Tet10, &mesh.elements[e].map(place))
            .is_ok_and(|check| check.validity == Validity::Valid)
    });
    if valid { Moved::To(nodes) } else { Moved::Held }
}

#[cfg(test)]
mod tests {
    use super::super::quiet::Quiet;
    use super::super::tests::straight_mesh;
    use super::super::{Care, Run, measures, smooth};
    use super::*;
    use crate::volume::MeshControl;

    /// Cubes in a row of eight by two by two, each of six elements round its
    /// diagonal, their corners moved by up to `off` along each axis and the
    /// edges straight between them, and the number of the corners.
    fn cubes(off: f64) -> (VolumeMesh, usize) {
        let at = |i: usize, j: usize, k: usize| (i * 3 + j) * 3 + k;
        let mut nodes = Vec::new();
        for i in 0..9 {
            for j in 0..3 {
                for k in 0..3 {
                    nodes.push([i as f64, j as f64, k as f64]);
                }
            }
        }
        for (n, node) in nodes.iter_mut().enumerate() {
            for (k, x) in node.iter_mut().enumerate() {
                *x += off * ((7 * n + 3 * k) as f64).sin();
            }
        }
        let mut tets = Vec::new();
        for i in 0..8 {
            for j in 0..2 {
                for k in 0..2 {
                    for [a, b] in [[0, 1], [0, 2], [1, 0], [1, 2], [2, 0], [2, 1]] {
                        let mut c = [i, j, k];
                        let mut tet = [at(i, j, k); 4];
                        c[a] += 1;
                        tet[1] = at(c[0], c[1], c[2]);
                        c[b] += 1;
                        tet[2] = at(c[0], c[1], c[2]);
                        tet[3] = at(i + 1, j + 1, k + 1);
                        tets.push(tet);
                    }
                }
            }
        }
        let corners = nodes.len();
        (straight_mesh(nodes, &tets), corners)
    }

    /// Every node is in one class, and no two nodes of a class have a common
    /// element, so there are at least four, an element's corners.
    #[test]
    fn no_two_nodes_of_a_class_have_a_common_element() {
        let (mesh, corners) = cubes(0.0);
        let all: Vec<usize> = (0..corners).collect();
        let classes = classes(&mesh, &Stars::new(&mesh), &all);
        assert!((4..=16).contains(&classes.len()), "{}", classes.len());
        let mut found: Vec<usize> = classes.concat();
        found.sort_unstable();
        assert_eq!(found, all);
        for class in &classes {
            for element in &mesh.elements {
                let held = element[..4].iter().filter(|n| class.contains(n)).count();
                assert!(held <= 1, "{element:?} {class:?}");
            }
        }
    }

    /// The smoothing puts the nodes at the same places, to the bit, on one
    /// thread and on four, and leaves the mesh no worse by any measure.
    #[test]
    fn the_smoothing_is_the_same_on_any_number_of_threads() {
        // The corners are moved before the edges' mid nodes are made: a node
        // with a mid node off its edge's middle stays ([`freedoms`]).
        let (start, _) = cubes(0.1);
        let smoothed = |threads: usize| {
            let mut mesh = start.clone();
            let control = MeshControl::new();
            let moves = fieldcraft_parallel::with_threads(threads, || {
                let run = Run {
                    surfaces: &[],
                    reference: None,
                    control: &control,
                    care: Care::Usual,
                };
                smooth(&mut mesh, &run, &mut Quiet::default())
            });
            (moves, mesh)
        };
        let (moves, one) = smoothed(1);
        assert!(moves.is_ok_and(|n| n > 0));
        assert!(one == smoothed(4).1);
        let (before, after) = (measures(&start), measures(&one));
        assert!(after.no_worse_than(&before), "{before:?} {after:?}");
        assert!(after.mean() > before.mean() + 0.01, "{before:?} {after:?}");
    }
}
