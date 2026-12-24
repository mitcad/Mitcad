// SPDX-License-Identifier: MIT
//! What a load case applies in all (mitcad#6149): the sum of its loads'
//! nodal forces and their moment about the global origin, kept beside the
//! supports' reactions so that the two can be compared. In equilibrium the
//! reactions' sum is the applied sum with its sign turned.
//!
//! The nodal forces are the ones the equations are solved with, so a
//! gravity, a rotation, a pressure over a curved face and a bearing load
//! count with what the mesh carries of them. Contact and bolt forces are
//! forces inside the assembly and are left out.

use mitcad_vec3::{self as v3, Vec3};

/// The sum of a load case's loads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Applied {
    /// The total force.
    pub force: Vec3,
    /// Its moment about the origin.
    pub moment: Vec3,
}

impl Applied {
    /// The sum of the nodal forces `forces` acting at the points `nodes`.
    pub fn of(nodes: &[Vec3], forces: &[Vec3]) -> Self {
        let mut sum = Self::default();
        for (node, force) in nodes.iter().zip(forces) {
            sum.add(*node, *force);
        }
        sum
    }

    /// The same with the points moved by `displacement`: where the forces
    /// act on the deformed body (an analysis with large displacements).
    pub fn of_displaced(nodes: &[Vec3], displacement: &[Vec3], forces: &[Vec3]) -> Self {
        let mut sum = Self::default();
        for ((node, u), force) in nodes.iter().zip(displacement).zip(forces) {
            sum.add(v3::add(*node, *u), *force);
        }
        sum
    }

    /// Adds a force at a point.
    pub fn add(&mut self, at: Vec3, force: Vec3) {
        self.force = v3::add(self.force, force);
        self.moment = v3::add(self.moment, v3::cross(at, force));
    }

    /// Adds a couple.
    pub fn add_moment(&mut self, moment: Vec3) {
        self.moment = v3::add(self.moment, moment);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forces_and_their_moments_are_summed_about_the_origin() {
        let nodes = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 5.0, 0.0]];
        let forces = [[0.0, 0.0, 1.0], [0.0, 0.0, -3.0], [2.0, 0.0, 0.0]];
        let sum = Applied::of(&nodes, &forces);
        assert_eq!(sum.force, [2.0, 0.0, -2.0]);
        // (10, 0, 0) x (0, 0, -3) = (0, 30, 0); (0, 5, 0) x (2, 0, 0) =
        // (0, 0, -10).
        assert_eq!(sum.moment, [0.0, 30.0, -10.0]);
    }

    #[test]
    fn a_displaced_body_turns_the_moment_with_it() {
        let nodes = [[10.0, 0.0, 0.0]];
        let forces = [[0.0, 0.0, -1.0]];
        let sum = Applied::of_displaced(&nodes, &[[2.0, 0.0, 0.0]], &forces);
        assert_eq!(sum.moment, [0.0, 12.0, 0.0]);
    }

    #[test]
    fn a_couple_adds_no_force() {
        let mut sum = Applied::default();
        sum.add_moment([1.0, 2.0, 3.0]);
        assert_eq!(sum.force, [0.0; 3]);
        assert_eq!(sum.moment, [1.0, 2.0, 3.0]);
    }
}
