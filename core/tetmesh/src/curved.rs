// SPDX-License-Identifier: MIT
//! The mid-edge nodes of boundary edges on free-form faces placed on the
//! true surface (mitcad#2630): the volume mesher puts the nodes of faces
//! with an analytic surface on it and leaves the others on the
//! triangulation the mesh started from; here they go onto the body's finer
//! reference triangulation (the face's, or the edge's between two faces).
//! An element that would not be valid then (its Jacobian not positive
//! everywhere, by FieldCraft's certified test, or below a tenth of its
//! straight-sided shape's somewhere, [`NEARLY_FLAT`], mitcad#6764) has its
//! moved nodes backed off towards where they were, half, then a quarter of
//! the way, then not at all; each such edge counts as straightened. The
//! volume mesher and the improvement take any positive Jacobian: the
//! elements they left nearly flat have their curved edges backed off
//! towards their middles last, the same way. The edges the volume
//! mesher kept straight on a curved analytic surface, or on the curve
//! between two analytic surfaces, for their elements' validity get the
//! same: onto the surface, backed off where an element would not be valid
//! (mitcad#5951).

use std::collections::{HashMap, HashSet};

use fieldcraft_mesh::quality::{Validity, element_validity};
use fieldcraft_mesh::tet::geometry::AnalyticSurface;
use fieldcraft_model::ElementKind;
use mitcad_fea::element::{NEARLY_FLAT, smallest_jacobian_ratio};
use mitcad_fea::mesh::{TET10_EDGES, TET10_FACES};
use mitcad_vec3::{self as v3, Vec3};

use crate::hash::IdMap;
use crate::onto::Onto;
use crate::optimize::SPLIT_BELOW;
use crate::reference::Reference;
use crate::surface::FaceSurface;
use crate::volume::{MeshControl, MeshError, VolumeMesh};

/// The edges placed, or elements checked, between two looks at the cancel
/// (mitcad#6426).
const EDGES_PER_LOOK: usize = 4096;

/// The fractions of the way to the surface a moved node backs off to, one
/// after the other.
const BACK_OFF: [f64; 3] = [0.5, 0.25, 0.0];

/// A boundary edge's mid node and the faces of the boundary triangles
/// along it.
pub(crate) struct BoundaryEdge {
    pub mid: usize,
    pub faces: Vec<u32>,
}

/// The boundary edges by their corner nodes (lower first).
pub(crate) fn boundary_edges(mesh: &VolumeMesh) -> IdMap<(usize, usize), BoundaryEdge> {
    let mut edges: IdMap<(usize, usize), BoundaryEdge> = IdMap::default();
    for b in &mesh.boundary {
        let element = &mesh.elements[b.element];
        let nodes = TET10_FACES[b.local].map(|local| element[local]);
        for k in 0..3 {
            let (a, c) = (nodes[k], nodes[(k + 1) % 3]);
            let entry = edges.entry((a.min(c), a.max(c))).or_insert(BoundaryEdge {
                mid: nodes[3 + k],
                faces: Vec::new(),
            });
            entry.faces.push(b.face);
        }
    }
    edges
}

/// Whether an element's Jacobian is positive everywhere, by FieldCraft's
/// certified test.
fn positive(mesh: &VolumeMesh, element: usize) -> Result<bool, MeshError> {
    let points = mesh.elements[element].map(|n| mesh.nodes[n]);
    let check = element_validity(ElementKind::Tet10, &points)
        .map_err(|_| MeshError::Failed("an element's shape could not be checked".to_owned()))?;
    Ok(check.validity == Validity::Valid)
}

/// Whether an element's Jacobian falls below [`NEARLY_FLAT`] of its
/// straight-sided shape's somewhere.
fn nearly_flat(mesh: &VolumeMesh, element: usize) -> bool {
    let points = mesh.elements[element].map(|n| mesh.nodes[n]);
    smallest_jacobian_ratio(&points, NEARLY_FLAT) < NEARLY_FLAT
}

/// Whether an element is valid: its Jacobian positive everywhere and nowhere
/// nearly flat (mitcad#6764).
pub(crate) fn element_valid(mesh: &VolumeMesh, element: usize) -> Result<bool, MeshError> {
    Ok(positive(mesh, element)? && !nearly_flat(mesh, element))
}

/// The mid nodes backing off: where each comes from, where it goes, how
/// often it backed off.
type Moved = HashMap<usize, (Vec3, Vec3, usize)>;

/// The elements round each of the `moved` mid nodes.
fn elements_around(mesh: &VolumeMesh, moved: &Moved) -> HashMap<usize, Vec<usize>> {
    let mut around: HashMap<usize, Vec<usize>> = HashMap::new();
    for (e, element) in mesh.elements.iter().enumerate() {
        for node in &element[4..] {
            if moved.contains_key(node) {
                around.entry(*node).or_default().push(e);
            }
        }
    }
    around
}

/// Backs the `moved` nodes of the elements of `check` that are not valid off
/// ([`BACK_OFF`]) until they are, checking again the elements round each
/// node that moved.
fn back_off(
    mesh: &mut VolumeMesh,
    moved: &mut Moved,
    around: &HashMap<usize, Vec<usize>>,
    mut check: Vec<usize>,
    control: &MeshControl,
) -> Result<(), MeshError> {
    // Each node backs off at most BACK_OFF.len() times, so this ends.
    for _ in 0..=BACK_OFF.len() * moved.len() {
        if check.is_empty() {
            break;
        }
        let mut next = Vec::new();
        for (n, &e) in check.iter().enumerate() {
            if n % EDGES_PER_LOOK == 0 {
                control.check()?;
            }
            if element_valid(mesh, e)? {
                continue;
            }
            for local in 4..10 {
                let node = mesh.elements[e][local];
                let Some((from, to, backed)) = moved.get_mut(&node) else {
                    continue;
                };
                let Some(&fraction) = BACK_OFF.get(*backed) else {
                    continue;
                };
                *backed += 1;
                mesh.nodes[node] = v3::add_scaled(*from, v3::sub(*to, *from), fraction);
                next.extend(around.get(&node).into_iter().flatten().copied());
            }
        }
        next.sort_unstable();
        next.dedup();
        check = next;
    }
    Ok(())
}

/// Backs the curved edges of the elements that are nearly flat off towards
/// their middles, whatever curved them (mitcad#6764); returns the mid nodes
/// that backed off. An element with all its edges straight is as good as its
/// corners, so none is left.
fn straighten_flat(
    mesh: &mut VolumeMesh,
    control: &MeshControl,
) -> Result<HashSet<usize>, MeshError> {
    let flat: Vec<usize> = (0..mesh.elements.len())
        .filter(|&e| crate::optimize::curved(mesh, e) && nearly_flat(mesh, e))
        .collect();
    if flat.is_empty() {
        return Ok(HashSet::new());
    }
    let mut moved = Moved::new();
    for element in &mesh.elements {
        for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
            let (at, a, b) = (
                mesh.nodes[element[4 + k]],
                mesh.nodes[element[*i]],
                mesh.nodes[element[*j]],
            );
            let middle = v3::scale(v3::add(a, b), 0.5);
            if v3::distance(at, middle) > ON_SURFACE * v3::distance(a, b) {
                moved.insert(element[4 + k], (middle, at, 0));
            }
        }
    }
    let around = elements_around(mesh, &moved);
    back_off(mesh, &mut moved, &around, flat, control)?;
    Ok(moved
        .into_iter()
        .filter_map(|(node, (_, _, backed))| (backed > 0).then_some(node))
        .collect())
}

/// Moves the mid nodes of boundary edges on faces of another surface than
/// the analytic ones onto `reference`, and those the volume mesher kept
/// straight on a curved analytic surface (or on the curve between two
/// analytic surfaces) onto it (mitcad#5951): the volume mesher keeps such an
/// edge all straight when its element is not valid curved, and the
/// straight edges of a thin wall's concave faces (a bore, an inner fillet)
/// lay outside the body, the mesh's volume up to 8 % above the body's;
/// backed off half or a quarter of the way, most of them stay valid.
/// Last the elements still nearly flat, by the volume mesher's own curved
/// edges, have those backed off too ([`straighten_flat`], mitcad#6764).
/// Returns how many edges stayed or came short of their place that the
/// volume mesher did not count (on free-form faces, and the ones backed off
/// last), and how many edges on analytic surfaces reached theirs (no longer
/// straightened).
pub fn place(
    mesh: &mut VolumeMesh,
    surfaces: &[FaceSurface],
    reference: Option<&Reference>,
    control: &MeshControl,
) -> Result<(usize, usize), MeshError> {
    let other = |f: u32| surfaces.get(f as usize).is_some_and(|s| !s.is_analytic());
    let exact: Vec<Option<AnalyticSurface>> =
        surfaces.iter().map(crate::fieldcraft::analytic).collect();
    let surface = |f: u32| exact.get(f as usize).copied().flatten();
    let plane = |s: &AnalyticSurface| matches!(s, AnalyticSurface::Plane { .. });
    let mut moved = Moved::new();
    // The moved nodes on analytic surfaces.
    let mut on_analytic: HashSet<usize> = HashSet::new();
    let mut edges: Vec<((usize, usize), BoundaryEdge)> = boundary_edges(mesh).into_iter().collect();
    edges.sort_by_key(|(key, _)| *key);
    for (n, ((a, b), edge)) in edges.into_iter().enumerate() {
        if n % EDGES_PER_LOOK == 0 {
            control.check()?;
        }
        let at = mesh.nodes[edge.mid];
        let length = v3::distance(mesh.nodes[a], mesh.nodes[b]);
        let (target, analytic) = match edge.faces[..] {
            [f, g] if f == g && other(f) => (reference.and_then(|r| r.on_face(f, at)), false),
            [f, g] if f != g && (other(f) || other(g)) => {
                (reference.and_then(|r| r.on_edge(f, g, at)), false)
            }
            [f, g] if f == g => (
                surface(f)
                    .filter(|s| !plane(s))
                    .and_then(|s| crate::fieldcraft::project(&s, at)),
                true,
            ),
            [f, g] => match (surface(f), surface(g)) {
                (Some(sf), Some(sg)) if !(plane(&sf) && plane(&sg)) => {
                    (crate::optimize::on_curve(&sf, &sg, at, length), true)
                }
                _ => (None, false),
            },
            _ => (None, false),
        };
        let Some(target) = target.filter(|q| q.iter().all(|c| c.is_finite())) else {
            continue;
        };
        let distance = v3::distance(target, at);
        if analytic {
            // Already there (the volume mesher curved it), or a projection
            // onto another part of the surface (further than the edge is
            // long from its middle): left as it is.
            if distance <= ON_SURFACE * length || distance > 0.5 * length {
                continue;
            }
            on_analytic.insert(edge.mid);
        } else if distance <= 0.0 {
            continue;
        }
        moved.insert(edge.mid, (at, target, 0));
    }
    let around = elements_around(mesh, &moved);
    for (&node, &(_, target, _)) in &moved {
        mesh.nodes[node] = target;
    }
    let mut check: Vec<usize> = around.values().flatten().copied().collect();
    check.sort_unstable();
    check.dedup();
    back_off(mesh, &mut moved, &around, check, control)?;
    control.check()?;
    let flat = straighten_flat(mesh, control)?;
    let short = |node: &usize, backed: usize| backed > 0 || flat.contains(node);
    let free_form_short = moved
        .iter()
        .filter(|(node, (_, _, backed))| short(node, *backed) && !on_analytic.contains(node))
        .count();
    let analytic_reached = moved
        .iter()
        .filter(|(node, (_, _, backed))| !short(node, *backed) && on_analytic.contains(node))
        .count();
    let straightened = flat.iter().filter(|node| !moved.contains_key(node)).count();
    Ok((free_form_short + straightened, analytic_reached))
}

/// A mid node within this of its analytic surface, relative to its edge's
/// length, is on it.
pub(crate) const ON_SURFACE: f64 = 1e-7;

/// Most sweeps of [`snap_vertices`] over the nodes still off.
const SNAP_SWEEPS: usize = 16;
/// The fractions of its way a node tries, one after the other.
const SNAP_STEPS: [f64; 4] = [1.0, 0.5, 0.25, 0.125];
/// A move is kept while every element round the node keeps at least this
/// radius ratio and smallest sine of its dihedral angles
/// ([`crate::optimize::form`]), or the smallest it had before when that was
/// lower: no element made flat, the rest for the improvement after.
pub(crate) const SNAP_RATIO_FLOOR: f64 = 0.05;
/// The boundary nodes one task looks up the place of.
const SNAP_GRAIN: usize = 256;

/// Puts the boundary corner nodes the volume mesher left off their face's
/// analytic surface, or off the curve where two analytic surfaces meet,
/// onto it (mitcad#5951), those of free-form faces onto the reference
/// triangulation (mitcad#5949, [`Onto::node`]); returns how many stay off.
///
/// The volume mesher inserts the nodes its refinement adds to the boundary
/// on the triangles between the surface's points and moves them onto the
/// exact surface last, keeping each element round a node at least as good
/// as it was or as a smallest dihedral angle of 17.5°. Across a wall one
/// element thick, the move out onto a concave face (a bore, an inner
/// fillet) thins the elements below that, so it is refused: the nodes stay
/// on the chords inside the hole and their edges straight, and the mesh's
/// volume came out 7 to 8 % above the body's where the reference's is
/// within 0.1 to 2.2 % (two bodies of the comparison). Here a node goes
/// all the way, or half, a quarter, an eighth of it, where every element
/// round it stays valid curved ([`element_valid`]; one that was nearly flat
/// before only by FieldCraft's certified test, mitcad#6764) and keeps a
/// radius ratio of `floor` ([`SNAP_RATIO_FLOOR`] before the improvement; or
/// its own when lower); its edges' mid nodes follow (onto the surface or
/// curve for a boundary edge on a curved one, or, where an element is not
/// valid then, to its middle, as the volume mesher keeps such edges
/// straight: a node was left off its surface for its edges' curves alone,
/// mitcad#5949; else by half the move); the sweeps repeat while anything
/// moves, so that a layer of nodes moves out together. The radius ratio's
/// improvement ([`crate::optimize::improve`]) runs after, and tries the
/// nodes still off again. `mesh.straightened` is kept up.
///
/// A free-form face's node takes no element under a radius ratio of 0.3,
/// whatever `floor`: the volume mesher knows nothing of such a face, so
/// there are many of these nodes, and most lie off it by little.
pub(crate) fn snap_vertices(
    mesh: &mut VolumeMesh,
    onto: &Onto,
    floor: f64,
) -> Result<usize, MeshError> {
    let edges = boundary_edges(mesh);
    // The faces of each boundary corner node's triangles.
    let mut node_faces: IdMap<usize, Vec<u32>> = IdMap::default();
    for b in &mesh.boundary {
        let element = &mesh.elements[b.element];
        for local in &TET10_FACES[b.local][..3] {
            let list = node_faces.entry(element[*local]).or_default();
            if !list.contains(&b.face) {
                list.push(b.face);
            }
        }
    }
    let mut star: IdMap<usize, Vec<usize>> = IdMap::default();
    for (e, element) in mesh.elements.iter().enumerate() {
        for node in &element[..4] {
            if node_faces.contains_key(node) {
                star.entry(*node).or_default().push(e);
            }
        }
    }
    let size = if mesh.size > 0.0 { mesh.size } else { 1.0 };
    // Where a node belongs; none when it is there.
    let target = |mesh: &VolumeMesh, node: usize| -> Option<Vec3> {
        onto.node(node_faces.get(&node)?, mesh.nodes[node], size)
    };
    let mut nodes: Vec<usize> = star.keys().copied().collect();
    nodes.sort_unstable();
    let still: &VolumeMesh = mesh;
    let is_off = fieldcraft_parallel::map_grained(nodes.len(), SNAP_GRAIN, |i| {
        target(still, nodes[i]).is_some()
    });
    let mut off: Vec<usize> = nodes
        .into_iter()
        .zip(is_off)
        .filter_map(|(n, off)| off.then_some(n))
        .collect();
    for _ in 0..SNAP_SWEEPS {
        let mut moved = 0;
        let mut still = Vec::new();
        for &node in &off {
            let Some(q) = target(mesh, node) else {
                continue;
            };
            let p = mesh.nodes[node];
            let around = star.get(&node).map(Vec::as_slice).unwrap_or_default();
            let floor = match node_faces.get(&node) {
                Some(faces) if onto.free_form(faces) => floor.max(SPLIT_BELOW),
                _ => floor,
            };
            let mut reached = false;
            for fraction in SNAP_STEPS {
                let to = v3::add_scaled(p, v3::sub(q, p), fraction);
                if try_vertex_move(mesh, node, to, around, &edges, onto.exact(), floor)? {
                    moved += 1;
                    reached = fraction == 1.0;
                    break;
                }
            }
            if !reached {
                still.push(node);
            }
        }
        off = still;
        if moved == 0 {
            break;
        }
    }
    Ok(off.iter().filter(|&&n| target(mesh, n).is_some()).count())
}

/// Moves corner node `node` to `to` with its edges' mid nodes, and keeps
/// the move when every element round it (`around`) stays valid and keeps
/// its shape (`floor`, [`snap_vertices`]), its boundary edges curved or else
/// straight; otherwise puts everything back.
fn try_vertex_move(
    mesh: &mut VolumeMesh,
    node: usize,
    to: Vec3,
    around: &[usize],
    edges: &IdMap<(usize, usize), BoundaryEdge>,
    exact: &[Option<AnalyticSurface>],
    floor: f64,
) -> Result<bool, MeshError> {
    let shape = |mesh: &VolumeMesh, e: usize| {
        let element = &mesh.elements[e];
        crate::optimize::form(&[0, 1, 2, 3].map(|k| mesh.nodes[element[k]])).least()
    };
    let floor = around.iter().map(|&e| shape(mesh, e)).fold(floor, f64::min);
    let from = mesh.nodes[node];
    mesh.nodes[node] = to;
    if around.iter().any(|&e| shape(mesh, e) < floor) {
        mesh.nodes[node] = from;
        return Ok(false);
    }
    // The elements nearly flat before the move do not hold it up: the finish
    // straightens them ([`place`]).
    mesh.nodes[node] = from;
    let flat_before: Vec<usize> = around
        .iter()
        .copied()
        .filter(|&e| nearly_flat(mesh, e))
        .collect();
    mesh.nodes[node] = to;
    let surface = |f: u32| exact.get(f as usize).copied().flatten();
    let plane = |s: &AnalyticSurface| matches!(s, AnalyticSurface::Plane { .. });
    // The place next to `p` on the curved surface or curve of the boundary
    // edge between two corners; none for another edge.
    let on = |(a, b): (usize, usize), p: Vec3, length: f64| -> Option<Vec3> {
        match edges.get(&(a.min(b), a.max(b)))?.faces[..] {
            [f, g] if f == g => surface(f)
                .filter(|s| !plane(s))
                .and_then(|s| crate::fieldcraft::project(&s, p)),
            [f, g] => match (surface(f), surface(g)) {
                (Some(sf), Some(sg)) if !(plane(&sf) && plane(&sg)) => {
                    crate::optimize::on_curve(&sf, &sg, p, length)
                }
                _ => None,
            },
            _ => None,
        }
        .filter(|q| q.iter().all(|c| c.is_finite()))
    };
    let mut saved: Vec<(usize, Vec3)> = vec![(node, from)];
    // The mid nodes put onto a curved surface, with their edges' middles.
    let mut curved: Vec<(usize, Vec3)> = Vec::new();
    // The boundary edges short of their surfaces, before and after.
    let (mut short_before, mut short_after) = (0, 0);
    for &e in around {
        let element = mesh.elements[e];
        for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
            let (a, b) = (element[*i], element[*j]);
            if a != node && b != node {
                continue;
            }
            let mid = element[4 + k];
            if saved.iter().any(|(n, _)| *n == mid) {
                continue;
            }
            let other = mesh.nodes[if a == node { b } else { a }];
            let old_middle = v3::scale(v3::add(from, other), 0.5);
            let new_middle = v3::scale(v3::add(to, other), 0.5);
            let at = mesh.nodes[mid];
            let length = v3::distance(to, other);
            saved.push((mid, at));
            mesh.nodes[mid] = match on((a, b), new_middle, length) {
                Some(q) => {
                    let off = |p: Vec3, q: Vec3| v3::distance(p, q) > ON_SURFACE * length;
                    if on((a, b), at, length).is_some_and(|q| off(at, q)) {
                        short_before += 1;
                    }
                    if off(new_middle, q) {
                        curved.push((mid, new_middle));
                    }
                    q
                }
                // By half the move, any curving it had kept.
                None => v3::add(at, v3::sub(new_middle, old_middle)),
            };
        }
    }
    let valid = |mesh: &VolumeMesh| -> Result<bool, MeshError> {
        for &e in around {
            if !positive(mesh, e)? || (!flat_before.contains(&e) && nearly_flat(mesh, e)) {
                return Ok(false);
            }
        }
        Ok(true)
    };
    let mut kept = valid(mesh)?;
    if !kept && !curved.is_empty() {
        for &(mid, middle) in &curved {
            mesh.nodes[mid] = middle;
        }
        short_after = curved.len();
        kept = valid(mesh)?;
    }
    if kept {
        mesh.straightened = (mesh.straightened + short_after).saturating_sub(short_before);
    } else {
        for (n, p) in saved.iter().rev() {
            mesh.nodes[*n] = *p;
        }
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chords::tests::{INNER, on, tet10};

    /// Four elements behind the comparison's bend (6.35 mm inside) round
    /// node 5, left on the chord of its inside: it goes onto the bend,
    /// 0.75 mm into the wall, though with its edges curved the elements to
    /// node 4, 0.6 mm behind the bend, turn over (Jacobian to -0.37 of the
    /// straight one's); the edges are kept straight instead, the elements'
    /// shapes 0.27. With node 4 at 0.02 mm behind it, 0.01 would be left of
    /// them: it goes only part of the way.
    #[test]
    fn a_node_goes_onto_a_bend_with_its_edges_straight() {
        let middle = v3::scale(v3::add(on(INNER, 10.0, 0.0), on(INNER, 66.2, 0.0)), 0.5);
        let build = |behind: f64| {
            let corners = [
                on(INNER, 10.0, 0.0),
                on(INNER, 38.1, 3.0),
                on(INNER, 66.2, 0.0),
                on(INNER, 38.1, -3.0),
                on(behind, 38.1, 0.0),
                middle,
            ];
            let ring = [[5, 0, 1, 4], [5, 1, 2, 4], [5, 2, 3, 4], [5, 3, 0, 4]];
            tet10(&corners, &ring, &|c| (!c.contains(&4)).then_some(0))
        };
        let surfaces = [FaceSurface::Cylinder {
            origin: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            radius: INNER,
        }];
        let mut mesh = build(INNER + 0.6);
        assert!((INNER - middle[0].hypot(middle[1]) - 0.749).abs() < 1e-3);
        let onto = Onto::new(&surfaces, None);
        assert_eq!(snap_vertices(&mut mesh, &onto, SNAP_RATIO_FLOOR), Ok(0));
        let p = mesh.nodes[5];
        assert!((p[0].hypot(p[1]) - INNER).abs() < 1e-9, "{p:?}");
        assert!((0..4).all(|e| element_valid(&mesh, e) == Ok(true)));
        // As straight as before.
        for k in 0..4 {
            let q = v3::scale(v3::add(p, mesh.nodes[k]), 0.5);
            assert!(mesh.nodes.iter().any(|n| v3::distance(*n, q) < 1e-12));
        }

        let mut thin = build(INNER + 0.02);
        assert_eq!(snap_vertices(&mut thin, &onto, SNAP_RATIO_FLOOR), Ok(1));
        assert!((0..4).all(|e| element_valid(&thin, e) == Ok(true)));
    }

    /// One element with straight edges but for the first, whose mid node lies
    /// `reach` of the edge from corner 0.
    fn one_moved(reach: f64) -> VolumeMesh {
        let corners = [
            [0.0, 0.0, 0.0],
            [4.0, 0.0, 0.0],
            [0.0, 4.0, 0.0],
            [0.0, 0.0, 4.0],
        ];
        let mut mesh = tet10(&corners, &[[0, 1, 2, 3]], &|_| Some(0));
        let mid = mesh.elements[0][4];
        mesh.nodes[mid] = [4.0 * reach, 0.0, 0.0];
        mesh
    }

    /// The reported element (mitcad#6764): its Jacobian positive everywhere
    /// but 0.0002 of the straight one's at a corner, which the volume mesher
    /// kept. Its curved edge backs off half way, where the ratio is half way
    /// to 1, and counts as straightened. One of 0.12 stays as it is.
    #[test]
    fn a_nearly_flat_element_has_its_edge_backed_off() {
        let surfaces = [FaceSurface::Other];
        let control = MeshControl::new();
        // The ratio at the corner is 4 reach - 1.
        let reach = |ratio: f64| (1.0 + ratio) / 4.0;
        let mut mesh = one_moved(reach(2e-4));
        assert_eq!(positive(&mesh, 0), Ok(true));
        assert_eq!(element_valid(&mesh, 0), Ok(false));
        let mid = mesh.elements[0][4];
        assert_eq!(place(&mut mesh, &surfaces, None, &control), Ok((1, 0)));
        assert_eq!(element_valid(&mesh, 0), Ok(true));
        let points = mesh.elements[0].map(|n| mesh.nodes[n]);
        let ratio = smallest_jacobian_ratio(&points, f64::INFINITY);
        assert!((ratio - 0.5001).abs() < 1e-9, "{ratio}");
        assert!((mesh.nodes[mid][0] - 1.5001).abs() < 1e-3);

        let sound = one_moved(reach(0.12));
        let mut same = sound.clone();
        assert_eq!(place(&mut same, &surfaces, None, &control), Ok((0, 0)));
        assert_eq!(same, sound);
    }
}
