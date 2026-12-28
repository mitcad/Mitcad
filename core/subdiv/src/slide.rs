// SPDX-License-Identifier: MIT
//! Edge slides (mitcad#7440): an edge, or a chain or loop of edges, moved
//! over the faces beside it without a change of the cage's connectivity.
//!
//! Each vertex of the picked edges goes a part of the way along its *rail*,
//! the edge that leads away from the picked ones on the chosen side, so that
//! a loop on a curved cage follows the cage instead of one direction. All
//! rails are read from the cage as it was before the slide.

use std::collections::{BTreeMap, BTreeSet};

use mitcad_vec3::{Vec3, add, distance, scale, sub};

use crate::cage::{Cage, ON_PLANE, edge_key};
use crate::edit::{Expanded, edge_ref};

/// How far of the way to the next edge a slide goes at most: short of it,
/// so that no face collapses.
pub const SLIDE_MOST: f64 = 0.99;

/// The shortest rail a vertex slides along, mm.
const SHORTEST_RAIL: f64 = 1e-6;

/// Slides the picked edges (one edge, or a chain or loop of edges that meet)
/// by the part `by` of the way to the next edge: positive over the faces on
/// the left of the first edge seen from outside, going from its first vertex
/// to its second, negative over those on its right. Returns the stored
/// vertices that moved.
///
/// Refused in words, with the cage as it was: edges apart or that branch, a
/// side without a face, a vertex with no edge or more than one leading away
/// there, and a slide that would close a face or leave the symmetry plane.
pub fn slide_edges(cage: &mut Cage, edges: &[[i64; 2]], by: f64) -> Result<Vec<u32>, String> {
    cage.check()?;
    if !by.is_finite() || by.abs() > SLIDE_MOST {
        return Err(
            "an edge slides at most 0.99 of the way to the next edge, so that no face collapses"
                .to_owned(),
        );
    }
    let moved = slid_positions(cage, edges, by)?;
    for (v, at) in &moved {
        cage.vertex_mut(*v).expect("a vertex of the cage").at = *at;
    }
    cage.check()?;
    Ok(moved.into_keys().collect())
}

/// Where the stored vertices of the picked edges slide to.
fn slid_positions(cage: &Cage, edges: &[[i64; 2]], by: f64) -> Result<BTreeMap<u32, Vec3>, String> {
    let expanded = Expanded::of(cage);
    let whole = expanded.as_ref().map_or(cage, |e| &e.cage);
    let there = whole.edges();
    let mut picked = Vec::new();
    for edge in edges {
        let ([a, b], _) = edge_ref(cage, *edge)?;
        let (a, b) = match &expanded {
            Some(e) => (e.vertex(cage, edge[0])?, e.vertex(cage, edge[1])?),
            None => (a, b),
        };
        if !there.contains_key(&edge_key(a, b)) {
            return Err("a selected edge is not an edge of the cage".to_owned());
        }
        picked.push((a, b));
    }
    let mirrored = |[a, b]: [u32; 2]| {
        expanded
            .as_ref()
            .map(|e| edge_key(e.mirror_vertex[&a], e.mirror_vertex[&b]))
    };
    let steps = chain_of(&picked, mirrored)?;
    let rails = rails_of(whole, &steps, by >= 0.0)?;

    let position = |v: u32| whole.position(v).expect("a vertex of the cage");
    let part = by.abs();
    let mut moved: BTreeMap<u32, Vec3> = BTreeMap::new();
    for (v, end) in &rails {
        let (from, to) = (position(*v), position(*end));
        if distance(from, to) < SHORTEST_RAIL {
            return Err(
                "an edge beside the picked ones has no length, so there is no way to slide along"
                    .to_owned(),
            );
        }
        // Two picked edges that slide over the same face towards each other
        // meet half way.
        if rails.get(end) == Some(v) && 2.0 * part > SLIDE_MOST {
            return Err(
                "the picked edges would slide into each other: slide them less than half way"
                    .to_owned(),
            );
        }
        let at = add(from, scale(sub(to, from), part));
        let (stored, at) = match &expanded {
            Some(e) if cage.vertex(*v).is_none() => (e.mirror_vertex[v], e.plane.mirror(at)),
            _ => (*v, at),
        };
        let at = match &expanded {
            None => at,
            Some(e) => {
                let before = cage.position(stored).expect("a vertex of the cage");
                match (e.plane.holds(before), e.plane.holds(at)) {
                    (true, true) => e.plane.project(at),
                    (true, false) => {
                        return Err("the picked edges lie on the symmetry plane and cannot \
                                    slide off it"
                            .to_owned());
                    }
                    (false, true) => {
                        return Err("the picked edges would slide onto the symmetry plane: \
                                    slide them less far"
                            .to_owned());
                    }
                    (false, false) => at,
                }
            }
        };
        // An edge picked with its mirror image: both must ask for the same.
        if let Some(other) = moved.insert(stored, at)
            && distance(other, at) > ON_PLANE
        {
            return Err(
                "the picked edges and their mirror images would slide different ways: \
                 pick edges of one half"
                    .to_owned(),
            );
        }
    }
    Ok(moved)
}

/// The picked edges as one chain or loop of directed edges that meet, in the
/// first one's direction. The mirror images of its edges (`mirrored`) slide
/// with it and may be picked too.
fn chain_of(
    picked: &[(u32, u32)],
    mirrored: impl Fn([u32; 2]) -> Option<[u32; 2]>,
) -> Result<Vec<(u32, u32)>, String> {
    let &(first, second) = picked.first().ok_or("no edges are selected")?;
    let keys: BTreeSet<[u32; 2]> = picked.iter().map(|(a, b)| edge_key(*a, *b)).collect();
    let mut beside: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for [a, b] in &keys {
        beside.entry(*a).or_default().push(*b);
        beside.entry(*b).or_default().push(*a);
    }
    if beside.values().any(|others| others.len() > 2) {
        return Err(
            "the picked edges branch, so the way to slide is not clear: \
             pick one edge, or one chain or loop of edges"
                .to_owned(),
        );
    }
    let onward = |prev: u32, v: u32| beside[&v].iter().copied().find(|w| *w != prev);
    let mut chain = vec![first, second];
    let mut closed = false;
    while let Some(next) = onward(chain[chain.len() - 2], chain[chain.len() - 1]) {
        if next == first {
            closed = true;
            break;
        }
        chain.push(next);
    }
    if closed {
        chain.push(first);
    } else {
        let mut back = vec![second, first];
        while let Some(next) = onward(back[back.len() - 2], back[back.len() - 1]) {
            back.push(next);
        }
        let mut all: Vec<u32> = back[2..].iter().rev().copied().collect();
        all.extend(chain);
        chain = all;
    }
    let steps: Vec<(u32, u32)> = chain.windows(2).map(|w| (w[0], w[1])).collect();
    let covered: BTreeSet<[u32; 2]> = steps.iter().map(|(a, b)| edge_key(*a, *b)).collect();
    let apart = keys
        .iter()
        .any(|key| !covered.contains(key) && mirrored(*key).is_none_or(|m| !covered.contains(&m)));
    if apart {
        return Err("the picked edges do not meet: \
                    pick one edge, or one chain or loop of edges"
            .to_owned());
    }
    Ok(steps)
}

/// For each vertex of the chain the other end of its rail: the edge beside
/// the chain in the faces on its left (`left`) or right.
fn rails_of(whole: &Cage, steps: &[(u32, u32)], left: bool) -> Result<BTreeMap<u32, u32>, String> {
    let mut runs: BTreeMap<(u32, u32), (usize, usize)> = BTreeMap::new();
    for (f, face) in whole.faces.iter().enumerate() {
        let n = face.vertices.len();
        for k in 0..n {
            runs.insert((face.vertices[k], face.vertices[(k + 1) % n]), (f, k));
        }
    }
    let chain: BTreeSet<[u32; 2]> = steps.iter().map(|(a, b)| edge_key(*a, *b)).collect();
    let mut rails: BTreeMap<u32, u32> = BTreeMap::new();
    for (a, b) in steps {
        // The face on the left runs along the edge as the chain does, the
        // one on the right the other way.
        let (x, y) = if left { (*a, *b) } else { (*b, *a) };
        let Some(&(f, k)) = runs.get(&(x, y)) else {
            return Err(
                "there is no face on that side of the picked edges to slide over".to_owned(),
            );
        };
        let corners = &whole.faces[f].vertices;
        let n = corners.len();
        for (v, end) in [(x, corners[(k + n - 1) % n]), (y, corners[(k + 2) % n])] {
            if chain.contains(&edge_key(v, end)) {
                return Err("no edge leads away from the picked edges on that side, \
                            so there is no way to slide along"
                    .to_owned());
            }
            if rails.insert(v, end).is_some_and(|other| other != end) {
                return Err(
                    "more than one edge leads away from a corner of the picked edges \
                            on that side, so the way to slide is not clear"
                        .to_owned(),
                );
            }
        }
    }
    Ok(rails)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cage::SymmetryPlane;
    use crate::edit::set_symmetry;
    use crate::primitive::{cylinder_cage, plane_cage};

    /// The ring `ring` of a cylinder cage of `around` faces round, its edges
    /// as the cage's faces above it run.
    fn ring(ring: i64, around: i64) -> Vec<[i64; 2]> {
        (0..around)
            .map(|k| [ring * around + k + 1, ring * around + (k + 1) % around + 1])
            .collect()
    }

    /// A cylinder cage of three rows whose rings bulge: no one translation
    /// follows its uprights.
    fn bulged() -> Cage {
        let mut cage = cylinder_cage([0.0; 3], 40.0, 60.0, 8, 3).unwrap();
        for v in &mut cage.vertices {
            let ring = (v.id - 1) / 8;
            let grow = [1.0, 1.5, 1.2, 0.8][ring as usize];
            v.at[0] *= grow;
            v.at[1] *= grow;
        }
        cage.set_crease(9, 10, Some(1.5));
        cage
    }

    #[test]
    fn a_loop_slides_along_the_uprights_both_ways() {
        let before = bulged();
        for (by, towards) in [(0.25, 8_i64), (-0.5, -8)] {
            let mut cage = before.clone();
            let moved = slide_edges(&mut cage, &ring(1, 8), by).unwrap();
            assert_eq!(moved, (9..=16).collect::<Vec<u32>>());
            for v in &before.vertices {
                let at = cage.position(v.id).unwrap();
                let expected = if (9..=16).contains(&v.id) {
                    let end = (i64::from(v.id) + towards) as u32;
                    let to = before.position(end).unwrap();
                    add(v.at, scale(sub(to, v.at), by.abs()))
                } else {
                    v.at
                };
                assert!(distance(at, expected) < 1e-12, "vertex {} by {by}", v.id);
            }
            // The connectivity, the ids and the creases stay.
            assert_eq!(cage.faces, before.faces);
            assert_eq!(cage.creases, before.creases);
        }
        // One edge alone slides its two vertices.
        let mut cage = before.clone();
        assert_eq!(slide_edges(&mut cage, &[[9, 10]], 0.5).unwrap(), [9, 10]);
        // Named the other way round, its left is the row below.
        let mut other = before.clone();
        slide_edges(&mut other, &[[10, 9]], -0.5).unwrap();
        assert_eq!(cage, other);
    }

    #[test]
    fn a_slide_without_one_clear_way_is_refused_unchanged() {
        let cage = bulged();
        let refused =
            |edges: &[[i64; 2]], by: f64| slide_edges(&mut cage.clone(), edges, by).unwrap_err();
        assert!(refused(&[], 0.5).contains("no edges"));
        assert!(refused(&ring(1, 8), 1.0).contains("at most 0.99"));
        assert!(refused(&ring(1, 8), f64::NAN).contains("at most 0.99"));
        assert!(refused(&[[9, 10], [13, 14]], 0.5).contains("do not meet"));
        assert!(refused(&[[9, 10], [10, 11], [10, 18]], 0.5).contains("branch"));
        // Over the cap of the cylinder: one face, no edges on it.
        assert!(refused(&ring(0, 8), -0.5).contains("no edge leads away"));
        // Round a corner: on the outside two edges lead away from it.
        assert!(refused(&[[9, 10], [10, 18]], -0.5).contains("more than one edge"));
        // The end of a sheet has a face on one side only.
        let mut sheet = plane_cage([0.0; 3], [20.0, 20.0], [2, 2]).unwrap();
        let end = [[1, 2], [2, 3]];
        let sides = [0.5, -0.5].map(|by| slide_edges(&mut sheet.clone(), &end, by));
        assert_eq!(sides.iter().filter(|side| side.is_ok()).count(), 1);
        assert!(
            sides
                .into_iter()
                .find_map(Result::err)
                .unwrap()
                .contains("no face on that side")
        );
        // Two edges that slide over one face towards each other: each less
        // than half way (a face of five corners closed by a triangle).
        sheet.vertices.truncate(5);
        for (v, at) in sheet.vertices.iter_mut().zip([
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [8.0, 5.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
        ]) {
            v.at = at;
        }
        sheet.faces.truncate(2);
        sheet.faces[0].vertices = vec![1, 2, 3, 4, 5];
        sheet.faces[1].vertices = vec![2, 4, 3];
        let sides = [[1, 2], [2, 4], [4, 5]];
        let error = slide_edges(&mut sheet.clone(), &sides, 0.6).unwrap_err();
        assert!(error.contains("into each other"), "{error}");
        slide_edges(&mut sheet, &sides, 0.25).unwrap();
        assert_eq!(sheet.position(1), Some([0.0, 2.5, 0.0]));
        assert_eq!(sheet.position(5), Some([0.0, 7.5, 0.0]));
    }

    #[test]
    fn a_symmetric_cage_slides_its_halves_alike() {
        // An open tube cut at x = 0: three of its eight uprights on each
        // side and two on the plane.
        let mut cage = cylinder_cage([0.0; 3], 40.0, 60.0, 8, 3).unwrap();
        cage.faces.drain(..2);
        let plane = SymmetryPlane::new([0.0; 3], [1.0, 0.0, 0.0]).unwrap();
        set_symmetry(&mut cage, Some(plane)).unwrap();
        let full = cage.full();
        let level = |z: f64| -> Vec<[i64; 2]> {
            let mut found = Vec::new();
            for face in &full.mesh.faces {
                let n = face.len();
                for k in 0..n {
                    let (a, b) = (face[k], face[(k + 1) % n]);
                    let at = |i: usize| full.mesh.points[i][2];
                    let above = face.iter().any(|v| at(*v) > z + 1.0);
                    if (at(a) - z).abs() < 1e-9 && (at(b) - z).abs() < 1e-9 && above {
                        found.push([full.vertex_ids[a], full.vertex_ids[b]]);
                    }
                }
            }
            found
        };
        let whole_ring = level(-10.0);
        assert_eq!(whole_ring.len(), 8);
        let raised = |cage: &Cage| {
            cage.vertices
                .iter()
                .filter(|v| (v.at[2] + 5.0).abs() < 1e-9)
                .count()
        };
        // The ring through both halves, and one mirrored edge alone.
        let mut slid = cage.clone();
        assert_eq!(slide_edges(&mut slid, &whole_ring, 0.25).unwrap().len(), 5);
        assert_eq!(raised(&slid), 5);
        let mirrored = *whole_ring
            .iter()
            .find(|e| e[0] < 0 && e[1] < 0)
            .expect("an edge of the mirrored half");
        let mut one = cage.clone();
        let moved = slide_edges(&mut one, &[mirrored], 0.25).unwrap();
        assert_eq!(
            moved
                .iter()
                .map(|v| -i64::from(*v))
                .collect::<BTreeSet<_>>(),
            mirrored.into_iter().collect::<BTreeSet<_>>()
        );
        assert_eq!(raised(&one), 2);
        // An upright on the plane cannot leave it.
        let on_plane: Vec<i64> = cage
            .vertices
            .iter()
            .filter(|v| plane.holds(v.at) && v.at[1] > 0.0 && v.at[2].abs() < 15.0)
            .map(|v| i64::from(v.id))
            .collect();
        let [low, high] = on_plane[..] else {
            panic!("{on_plane:?}");
        };
        let error = slide_edges(&mut cage, &[[low, high]], 0.5).unwrap_err();
        assert!(error.contains("on the symmetry plane"), "{error}");
    }
}
