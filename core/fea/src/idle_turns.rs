// SPDX-License-Identifier: MIT
//! The turns of a truss's joints that nothing resists (mitcad#6634): where
//! every member at a joint is pinned there, the joint's own turn meets the
//! members' torsion alone, about their axes. In a plane truss nothing holds
//! the joints about the plane's normal, so the stiffness has a zero pivot
//! although no force of the truss depends on that turn. Such a turn is held,
//! which changes nothing, unless a moment acts about it.
//!
//! What resists is a network: a member's torsion joins the turns of its two
//! joints about its axis, `(a · (θ₁ − θ₂))²`, a joint with an end that is not
//! pinned (or a support, a coupling, a shell) standing as the ground. Its
//! null space is found by elimination: a turn whose pivot comes out zero is
//! held.

use mitcad_vec3::{self as v3, Vec3};

use crate::structure::BeamElement;

/// Trusses with more unknown turns keep the solve's refusal: the network is
/// eliminated as a full matrix.
const LARGEST: usize = 1500;

/// A pivot below this of the unit springs is zero: a truss 0.002° out of its
/// plane counts as plane.
const NOTHING: f64 = 1e-9;

/// The idle turns of a model's joints.
#[derive(Clone, Debug, Default)]
pub(crate) struct IdleTurns {
    /// The degrees of freedom to hold (`6 node + c`).
    pub held: Vec<usize>,
    /// The motion each stands for: its degrees of freedom and their values.
    /// A load that works on one meets no resistance.
    pub motions: Vec<Vec<(usize, f64)>>,
}

impl IdleTurns {
    /// The turns of `nodes` joined by `beams` that nothing resists.
    /// `joint` gives each node the one it is tied to in the same point
    /// (itself for most), which stands for them all.
    /// `attached`: whether something besides beams holds or ties a node's
    /// turns; `held`: whether a support holds a degree of freedom.
    pub fn find(
        nodes: &[Vec3],
        beams: &[BeamElement],
        joint: &[usize],
        attached: &[bool],
        held: &dyn Fn(usize) -> bool,
    ) -> Self {
        let mut ends: Vec<Vec<(usize, usize)>> = vec![Vec::new(); nodes.len()];
        for (index, beam) in beams.iter().enumerate() {
            for (end, &node) in beam.nodes.iter().enumerate() {
                ends[joint[node]].push((index, end));
            }
        }
        let pinned = |&(beam, end): &(usize, usize)| beams[beam].pinned[end];
        let free = |node: usize| !attached[node] && ends[node].iter().all(pinned);
        let mut unknown = vec![[None; 3]; nodes.len()];
        let mut turns = Vec::new();
        for node in (0..nodes.len()).filter(|&n| !ends[n].is_empty() && free(n)) {
            for (c, own) in unknown[node].iter_mut().enumerate() {
                let dof = 6 * node + 3 + c;
                if !held(dof) {
                    *own = Some(turns.len());
                    turns.push(dof);
                }
            }
        }
        let size = turns.len();
        if size == 0 || size > LARGEST {
            return Self::default();
        }
        // A member of no length, which the solve refuses, has no axis to
        // twist about.
        let axis = |beam: usize| -> Vec3 {
            let [a, b] = beams[beam].nodes;
            v3::unit(v3::sub(nodes[b], nodes[a])).unwrap_or([0.0; 3])
        };
        // The members' torsion springs, and the nodes inside a member
        // that turn with its joint.
        let mut k = vec![0.0; size * size];
        let mut inside: Vec<(usize, usize, Vec3)> = Vec::new();
        for start in (0..nodes.len()).filter(|&n| unknown[n].iter().any(Option::is_some)) {
            for &(first, from) in &ends[start] {
                let a = axis(first);
                // Along the member's elements to its other end.
                let (mut beam, mut end) = (first, 1 - from);
                let mut passed = Vec::new();
                let far = loop {
                    let node = joint[beams[beam].nodes[end]];
                    let straight_on = match ends[node].as_slice() {
                        &[one, two] if !attached[node] => {
                            let next = if one == (beam, end) { two } else { one };
                            let along = v3::dot(axis(next.0), a).abs();
                            let unheld = (0..3).all(|c| !held(6 * node + 3 + c));
                            (unheld && !pinned(&one) && !pinned(&two) && along > 1.0 - 1e-12)
                                .then_some(next)
                        }
                        _ => None,
                    };
                    match straight_on {
                        Some((next, at)) if passed.len() < beams.len() => {
                            passed.push(node);
                            (beam, end) = (next, 1 - at);
                        }
                        _ => break node,
                    }
                };
                inside.extend(passed.into_iter().map(|node| (node, start, a)));
                // Between two joints once, from the first of them.
                let joined = unknown[far].iter().any(Option::is_some);
                if joined && far <= start {
                    continue;
                }
                let row: Vec<(usize, f64)> = (0..3)
                    .flat_map(|c| {
                        [
                            unknown[start][c].map(|i| (i, a[c])),
                            unknown[far][c].map(|i| (i, -a[c])),
                        ]
                    })
                    .flatten()
                    .collect();
                for &(i, x) in &row {
                    for &(j, y) in &row {
                        k[size * i + j] += x * y;
                    }
                }
            }
        }
        // Gauss and Jordan with the largest pivot first: what is left has
        // no stiffness.
        let mut left: Vec<usize> = (0..size).collect();
        let mut pivots = Vec::new();
        while let Some(place) = (0..left.len())
            .max_by(|&a, &b| diagonal(&k, size, left[a]).total_cmp(&diagonal(&k, size, left[b])))
        {
            let p = left[place];
            if diagonal(&k, size, p) <= NOTHING {
                break;
            }
            left.swap_remove(place);
            pivots.push(p);
            let row: Vec<(usize, f64)> = (0..size)
                .map(|j| (j, k[size * p + j]))
                .filter(|(_, value)| *value != 0.0)
                .collect();
            let pivot = k[size * p + p];
            for i in (0..size).filter(|&i| i != p) {
                let factor = k[size * i + p] / pivot;
                if factor != 0.0 {
                    for &(j, value) in &row {
                        k[size * i + j] -= factor * value;
                    }
                }
            }
        }
        left.sort_unstable();
        let motions = left
            .iter()
            .map(|&free| {
                let mut turn = vec![0.0; size];
                turn[free] = 1.0;
                for &p in &pivots {
                    turn[p] = -k[size * p + free] / k[size * p + p];
                }
                let mut motion: Vec<(usize, f64)> = turns
                    .iter()
                    .copied()
                    .zip(turn.iter().copied())
                    .filter(|(_, value)| *value != 0.0)
                    .collect();
                let mut seen = std::collections::BTreeSet::new();
                for &(node, start, a) in &inside {
                    let spin: f64 = (0..3)
                        .filter_map(|c| unknown[start][c].map(|i| a[c] * turn[i]))
                        .sum();
                    if spin.abs() > NOTHING && seen.insert(node) {
                        motion.extend((0..3).map(|c| (6 * node + 3 + c, spin * a[c])));
                    }
                }
                // The ends tied to a joint turn with it.
                for (node, &to) in joint.iter().enumerate().filter(|(n, to)| n != *to) {
                    let with: Vec<(usize, f64)> = motion
                        .iter()
                        .filter(|(dof, _)| dof / 6 == to)
                        .map(|(dof, value)| (6 * node + dof % 6, *value))
                        .collect();
                    motion.extend(with);
                }
                motion
            })
            .collect();
        Self {
            held: left.into_iter().map(|i| turns[i]).collect(),
            motions,
        }
    }

    /// The node of an idle turn that the loads `f` (by degree of freedom)
    /// work on, if any: a moment nothing takes.
    pub fn turned_by(&self, f: &[f64]) -> Option<usize> {
        let moments: f64 = f
            .chunks(6)
            .map(|node| node.iter().skip(3).map(|m| m.abs()).sum::<f64>())
            .sum();
        self.held
            .iter()
            .zip(&self.motions)
            .find_map(|(dof, motion)| {
                let work: f64 = motion.iter().map(|(dof, value)| f[*dof] * value).sum();
                (work.abs() > 1e-9 * moments).then_some(dof / 6)
            })
    }
}

fn diagonal(k: &[f64], size: usize, i: usize) -> f64 {
    k[size * i + i]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(a: usize, b: usize) -> BeamElement {
        BeamElement {
            nodes: [a, b],
            member: 0,
            pinned: [true; 2],
        }
    }

    /// By hand: two fixed feet and a joint, three bars in the XY plane. The
    /// joint is held about X and Y by the two bars' torsion, about Z by none.
    #[test]
    fn a_plane_joint_is_idle_about_the_normal() {
        let nodes = [[0.0; 3], [2.0, 0.0, 0.0], [0.7, 1.0, 0.0]];
        let beams = [bar(0, 1), bar(1, 2), bar(2, 0)];
        let idle = IdleTurns::find(&nodes, &beams, &[0, 1, 2], &[false; 3], &|dof| dof < 12);
        assert_eq!(idle.held, [6 * 2 + 5]);
        assert_eq!(idle.motions, [vec![(17, 1.0)]]);
        // An end that is not pinned holds it.
        let mut stiff = beams;
        stiff[1].pinned[1] = false;
        let idle = IdleTurns::find(&nodes, &stiff, &[0, 1, 2], &[false; 3], &|dof| dof < 12);
        assert!(idle.held.is_empty());
    }

    /// Feet that turn too: nine turns against three torsion springs leave
    /// six idle ones. A tripod on fixed feet has none.
    #[test]
    fn the_torsion_joins_the_joints() {
        let nodes = [[0.0; 3], [2.0, 0.0, 0.0], [0.7, 1.0, 0.0]];
        let beams = [bar(0, 1), bar(1, 2), bar(2, 0)];
        let idle = IdleTurns::find(&nodes, &beams, &[0, 1, 2], &[false; 3], &|_| false);
        assert_eq!(idle.held.len(), 6);
        // None of them twists a bar.
        for motion in &idle.motions {
            let turn = |node: usize| -> Vec3 {
                std::array::from_fn(|c| {
                    motion
                        .iter()
                        .find(|(dof, _)| *dof == 6 * node + 3 + c)
                        .map_or(0.0, |(_, value)| *value)
                })
            };
            for beam in &beams {
                let [a, b] = beam.nodes;
                let axis = v3::unit(v3::sub(nodes[b], nodes[a])).expect("a bar");
                assert!(v3::dot(axis, v3::sub(turn(a), turn(b))).abs() < 1e-12);
            }
        }
        let nodes = [[0.0; 3], [2.0, 0.0, 0.0], [0.7, 1.0, 0.0], [0.8, 0.4, 1.5]];
        let beams = [bar(0, 3), bar(1, 3), bar(2, 3)];
        let idle = IdleTurns::find(&nodes, &beams, &[0, 1, 2, 3], &[false; 4], &|dof| dof < 18);
        assert!(idle.held.is_empty());
    }

    /// The plane joint again, its second bar's end a node of its own tied to
    /// it: a moment on either turns it.
    #[test]
    fn ends_tied_in_a_point_are_one_joint() {
        let top = [0.7, 1.0, 0.0];
        let nodes = [[0.0; 3], [2.0, 0.0, 0.0], top, top];
        let beams = [bar(0, 1), bar(1, 3), bar(2, 0)];
        let idle = IdleTurns::find(&nodes, &beams, &[0, 1, 2, 2], &[false; 4], &|dof| dof < 12);
        assert_eq!(idle.held, [17]);
        for dof in [17, 23] {
            let mut f = vec![0.0; 24];
            f[dof] = 10.0;
            assert_eq!(idle.turned_by(&f), Some(2));
        }
    }

    /// A bar in two elements between two joints: its middle spins with them.
    #[test]
    fn a_split_bar_spins_as_one() {
        let nodes = [[0.0; 3], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]];
        let mut beams = [bar(0, 1), bar(1, 2)];
        beams[0].pinned[1] = false;
        beams[1].pinned[0] = false;
        // About Y and Z the ends turn alone, about X all together.
        let idle = IdleTurns::find(&nodes, &beams, &[0, 1, 2], &[false; 3], &|_| false);
        assert_eq!(idle.held.len(), 5);
        let spin = idle.motions.iter().find(|motion| motion.len() > 1);
        let mut dofs: Vec<usize> = spin
            .expect("the spin")
            .iter()
            .filter(|(_, value)| *value != 0.0)
            .map(|(dof, _)| *dof)
            .collect();
        dofs.sort_unstable();
        assert_eq!(dofs, [3, 9, 15]);
        // A moment about the middle's axis turns it all.
        let mut f = vec![0.0; 18];
        f[9] = 10.0;
        assert!(idle.turned_by(&f).is_some());
        f[9] = 0.0;
        f[6] = 10.0;
        assert_eq!(idle.turned_by(&f), None);
    }
}
