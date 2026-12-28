// SPDX-License-Identifier: MIT
//! The pass against FieldCraft's own, on the same mesh.

use fieldcraft_mesh::tet::improve::SIN_40;

use super::*;
use crate::smoothing::Measured;
use crate::smoothing::tests::{Body, assert_same};

/// Tries left out beforehand are tries that change nothing (mitcad#7201):
/// the elements, their slots and the changes are those of FieldCraft's pass,
/// in a first pass, which changes much, and in a second.
#[test]
fn a_pass_without_the_vain_tries_makes_the_same_changes() {
    let body = Body::rod(1.2, None);
    for threads in [1, 5] {
        let (mut all, mut few_tried) = (body.mesh.clone(), body.mesh.clone());
        for first in [true, false] {
            let list = Measured::new(&all).expect("the elements").below(SIN_40);
            let changes = improve::topological_pass(&mut all, &list).expect("a pass");
            assert!(changes > 0 || !first, "nothing changes");
            let made = fieldcraft_parallel::with_threads(threads, || pass(&mut few_tried, &list));
            assert_eq!(made.expect("a pass"), changes);
            assert_same(&few_tried, &all);
        }
        assert!(few_tried.journal.steps.is_empty() && !few_tried.journal.recording);
    }
}
