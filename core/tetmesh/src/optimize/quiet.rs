// SPDX-License-Identifier: MIT
//! What the improvement tried without result, so that it is not tried again
//! while nothing round it has changed (mitcad#5949, mitcad#5585).
//!
//! The rounds of [`super::improve`] go over the whole mesh again and again:
//! five smoothings of up to four sweeps each, and for each weak element a
//! descent for each of its edges in every round. Where a node found no
//! better place, or an element no edge worth splitting, the next round finds
//! the same as long as the elements there are the same, their nodes are
//! where they were and the floors ([`Floors`]) are the same. Leaving those
//! out changes nothing in the mesh, only the time. For the smoothing the
//! floors of the angles may also be higher ([`Floors::covers`]): a node no
//! step of which was allowed has none allowed then either.
//!
//! The elements round a corner are known again by a sum of their
//! signatures: a hash of each element's nodes and their coordinates.

use std::hash::Hasher;

use super::boundary::Aim;
use super::goal::Floors;
use crate::hash::{IdHasher, IdMap};
use crate::volume::VolumeMesh;

/// What was round a node or an element when it was tried, and the floors.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rest {
    round: u64,
    floors: Floors,
}

/// Results of tries, by what was tried.
#[derive(Clone, Debug)]
pub(super) struct Tried<K>(IdMap<K, Rest>);

impl<K> Default for Tried<K> {
    fn default() -> Self {
        Self(IdMap::default())
    }
}

impl<K: std::hash::Hash + Eq> Tried<K> {
    /// Whether `key` was tried without result with the same round it.
    pub(super) fn in_vain(&self, key: &K, round: u64, floors: Floors) -> bool {
        self.0.get(key) == Some(&Rest { round, floors })
    }

    pub(super) fn remember(&mut self, key: K, round: u64, floors: Floors) {
        self.0.insert(key, Rest { round, floors });
    }
}

/// The tries of one mesh's improvement, whose nodes keep their numbers
/// through it.
#[derive(Clone, Debug, Default)]
pub(super) struct Quiet {
    /// The floors each node was last tried with by the smoothing, and what
    /// was round it, for the nodes that did not move then.
    smoothed: Vec<Option<Rest>>,
    /// The nodes the worst elements' own moves left where they were, by
    /// what the moves were for.
    pub(super) lifted: Tried<(usize, Aim)>,
    /// The nodes beside a narrow tip's corner that found no better place level
    /// with the other one, by the corner and the node.
    pub(super) levelled: Tried<(usize, usize)>,
    /// The elements (by their corners, [`corners_key`]) no edge of which
    /// was worth splitting: inside the body or on plane faces, and on any
    /// face, by what the split was for.
    pub(super) split: Tried<[usize; 4]>,
    pub(super) split_on_faces: Tried<([usize; 4], Aim)>,
    /// The poor elements (by their corners) no short edge of which could be
    /// collapsed.
    pub(super) collapsed: Tried<[usize; 4]>,
}

impl Quiet {
    /// For each node of `mesh`, the floors it was last smoothed with in vain,
    /// where nothing round it has changed since.
    pub(super) fn asleep(&self, mesh: &VolumeMesh) -> Vec<Option<Floors>> {
        if self.smoothed.is_empty() {
            return vec![None; mesh.nodes.len()];
        }
        signatures(mesh)
            .into_iter()
            .enumerate()
            .map(|(n, round)| {
                let rest = self.smoothed.get(n).copied().flatten()?;
                (rest.round == round).then_some(rest.floors)
            })
            .collect()
    }

    /// Keeps `asleep` (as [`Quiet::asleep`] gives it) for the next smoothing.
    pub(super) fn keep(&mut self, mesh: &VolumeMesh, asleep: &[Option<Floors>]) {
        self.smoothed = signatures(mesh)
            .into_iter()
            .zip(asleep)
            .map(|(round, floors)| floors.map(|floors| Rest { round, floors }))
            .collect();
    }
}

/// An element's corners in ascending order.
pub(super) fn corners_key(element: &[usize; 10]) -> [usize; 4] {
    let mut key = [element[0], element[1], element[2], element[3]];
    key.sort_unstable();
    key
}

/// A hash of element `e`'s nodes and where they are.
pub(super) fn signature(mesh: &VolumeMesh, e: usize) -> u64 {
    let mut hasher = IdHasher::default();
    for &n in &mesh.elements[e] {
        hasher.write_usize(n);
        for c in mesh.nodes[n] {
            hasher.write_u64(c.to_bits());
        }
    }
    hasher.finish()
}

/// The signatures of `elements` together, whatever their order.
pub(super) fn together(mesh: &VolumeMesh, elements: &[usize]) -> u64 {
    elements
        .iter()
        .fold(0, |sum: u64, &e| sum.wrapping_add(signature(mesh, e)))
}

/// Each node's elements' signatures together (by corner; 0 without any).
fn signatures(mesh: &VolumeMesh) -> Vec<u64> {
    let mut round = vec![0u64; mesh.nodes.len()];
    let all = fieldcraft_parallel::map_grained(mesh.elements.len(), super::FORMS_GRAIN, |e| {
        signature(mesh, e)
    });
    for (element, own) in mesh.elements.iter().zip(all) {
        for &n in &element[..4] {
            round[n] = round[n].wrapping_add(own);
        }
    }
    round
}

#[cfg(test)]
mod tests {
    use super::super::goal::{Care, Floors, Form, Place};
    use super::super::tests::straight_mesh;
    use super::*;

    /// Two elements apart: a node at rest wakes when a node of its element
    /// moves or when its element is another, and the other element's nodes
    /// sleep on.
    #[test]
    fn a_node_wakes_when_something_round_it_changes() {
        let corner = |x: f64| {
            [
                [x, 0.0, 0.0],
                [x + 1.0, 0.0, 0.0],
                [x, 1.0, 0.0],
                [x, 0.0, 1.0],
            ]
        };
        let nodes = [corner(0.0), corner(5.0)].concat();
        let mut mesh = straight_mesh(nodes, &[[0, 1, 2, 3], [4, 5, 6, 7]]);
        let floors = |sharp: f64| {
            let low = Form {
                ratio: 0.2,
                sharp,
                blunt: 1.0,
            };
            Floors::of(&Place::of([low]), Care::Usual)
        };
        let mut quiet = Quiet::default();
        assert!(quiet.asleep(&mesh).iter().all(Option::is_none));

        let mut asleep = vec![None; mesh.nodes.len()];
        asleep[0] = Some(floors(0.2));
        asleep[4] = Some(floors(0.2));
        quiet.keep(&mesh, &asleep);
        let now = quiet.asleep(&mesh);
        assert_eq!((now[0], now[4]), (Some(floors(0.2)), Some(floors(0.2))));

        mesh.nodes[1][0] += 1e-9;
        let now = quiet.asleep(&mesh);
        assert_eq!((now[0], now[4]), (None, Some(floors(0.2))));

        let round = together(&mesh, &[0]);
        let key = corners_key(&mesh.elements[0]);
        quiet.split.remember(key, round, floors(0.2));
        assert!(quiet.split.in_vain(&key, round, floors(0.2)));
        assert!(!quiet.split.in_vain(&key, round, floors(0.4)));
        mesh.nodes[2][1] += 1e-9;
        assert!(
            !quiet
                .split
                .in_vain(&key, together(&mesh, &[0]), floors(0.2))
        );
    }
}
