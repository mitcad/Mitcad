// SPDX-License-Identifier: MIT
//! The coarsening and the improvement against FieldCraft's own, on the same
//! meshes.

use fieldcraft_mesh::tet::{improve as fieldcraft, refine};

use super::*;
use crate::smoothing::index_skin;
use crate::smoothing::tests::{Body, assert_same};

/// The schedule, its counts and the mesh are FieldCraft's (mitcad#7201), on
/// one thread and on five.
#[test]
fn the_improvement_is_fieldcrafts() {
    let body = Body::rod(1.2, None);
    let ground = body.ground();
    let options = ImproveOptions {
        max_passes: 4,
        ..ImproveOptions::default()
    };
    // A size far larger than the body, as a study may give: FieldCraft's index
    // of the skin has cells that hold all of it, ours cells of a face's size
    // (mitcad#8150).
    let largest = 100.0 * ground.cell;
    let mut theirs = body.mesh.clone();
    theirs.index_skin(largest).expect("an index of the skin");
    let stats = fieldcraft::improve(&mut theirs, &ground.context(), &options).expect("improved");
    assert!(stats.smoothed > 0 && stats.topological > 0, "{stats:?}");
    assert!(stats.inserted > 0, "{stats:?}");
    for threads in [1, 5] {
        let mut mesh = body.mesh.clone();
        index_skin(&mut mesh, largest).expect("an index of the skin");
        let made =
            fieldcraft_parallel::with_threads(threads, || improve(&mut mesh, &ground, &options));
        assert_eq!(made.expect("improved"), stats);
        assert_same(&mesh, &theirs);
    }
}

/// The edges taken out for a size twice as large are FieldCraft's.
#[test]
fn the_coarsening_is_fieldcrafts() {
    let fine = Body::rod(1.0, None).mesh;
    let body = Body::rod(1.9, None);
    let ground = body.ground();
    let limits = Coarsening {
        short: 0.6,
        long: 1.4,
        floor: 0.05,
        passes: 6,
    };
    let mut theirs = fine.clone();
    let taken = refine::coarsen(&mut theirs, &ground.context(), 0.6, 1.4, 0.05, 6);
    let taken = taken.expect("coarser");
    assert!(taken > 0);
    let mut mesh = fine.clone();
    assert_eq!(coarsen(&mut mesh, &ground, limits).expect("coarser"), taken);
    assert_same(&mesh, &theirs);
}
