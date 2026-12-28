// SPDX-License-Identifier: MIT
//! A body that moves as a whole: a block that friction stops after
//! v² / (2 μ g).

use mitcad_fea::impact::Floor;

use crate::common::{close, drift, last_speed, material, problem, solve};
use crate::support::block;

#[test]
fn friction_stops_a_block_where_it_should() {
    const FRICTION: f64 = 0.3;
    const GRAVITY: f64 = 9806.65;
    const SPEED: f64 = 100.0;
    let stop = SPEED / (FRICTION * GRAVITY);
    let mesh = block([20.0, 20.0, 10.0], [2, 2, 1]);
    // Soft, so that the steps are long.
    let mut sliding = problem(mesh, 1, material(200.0, 0.3, 7.85e-9), Some(1.2 * stop));
    sliding.velocities = vec![[SPEED, 0.0, 0.0]];
    sliding.gravity = [0.0, 0.0, -GRAVITY];
    sliding.floor = Some(Floor {
        normal: [0.0, 0.0, 1.0],
        friction: FRICTION,
    });
    let solved = solve(&sliding);
    let impact = &solved.impact;
    let way = drift(&solved, 0, impact.frames.len() - 1)[0];
    close("the way it slides", way, 0.5 * SPEED * stop, 0.03);
    assert!(last_speed(&solved, 0, 3)[0].abs() < 0.03 * SPEED);
    // Friction took all its motion.
    let start = impact.history.energies[0].kinetic;
    close("friction's share", impact.energies().friction, start, 0.04);
    assert!(impact.energy_error() < 0.02, "{}", impact.energy_error());
}
