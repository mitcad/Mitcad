// SPDX-License-Identifier: MIT
//! Waves in bars. A bar of length L that hits a wall end on with the speed v
//! carries the stress ρ c v behind a front that runs along it and back with
//! c = √(E/ρ): it lets go after 2 L / c and flies back as fast as it came
//! (Johnson, "Impact Strength of Materials", 1972). Two alike bars share the
//! speed, so the stress is half of that, and change speeds. Poisson's ratio
//! is 0 here: the formulas are of a bar whose sides do not move.

use mitcad_fea::contacts::{Contact, ContactKind};
use mitcad_fea::impact::{Floor, ImpactSolution};
use mitcad_fea::{ImpactProblem, Mesh};

use crate::common::{
    E, RHO, both, close, last_above, last_speed, material, mean_between, problem, shifted, solve,
};
use crate::support::block;

const LENGTH: f64 = 100.0;
const SIDE: f64 = 10.0;
const SPEED: f64 = 2000.0;

fn wave_speed() -> f64 {
    (E / RHO).sqrt()
}

/// Checks a bar (of one body or two) flown into a wall at its left end.
fn hits_a_wall(mesh: Mesh, bodies: usize, contacts: Vec<Contact>) -> ImpactSolution {
    let transit = LENGTH / wave_speed();
    let mut bar = problem(mesh, bodies, material(E, 0.0, RHO), Some(3.0 * transit));
    bar.velocities = vec![[-SPEED, 0.0, 0.0]; bodies];
    bar.floor = Some(Floor {
        normal: [1.0, 0.0, 0.0],
        friction: 0.0,
    });
    bar.contacts = contacts;
    let solved = solve(&bar);
    let impact = &solved.impact;
    let stress = RHO * wave_speed() * SPEED;
    let times = &impact.history.times;
    let force = &impact.history.floor;
    close(
        "the force on the wall",
        mean_between(times, force, 0.3 * transit, 1.7 * transit),
        stress * SIDE * SIDE,
        0.02,
    );
    close(
        "the time it touches",
        last_above(times, force, 0.5 * stress * SIDE * SIDE),
        2.0 * transit,
        0.03,
    );
    // Halfway along, with the front past it and not yet back.
    let frame = impact.nearest(transit).expect("moments are kept");
    let middle: Vec<f64> = (0..solved.mesh.nodes.len())
        .filter(|n| (solved.mesh.nodes[*n][0] - 0.5 * LENGTH).abs() < 6.0)
        .map(|n| f64::from(-frame.stress[n][0]))
        .collect();
    close(
        "the stress behind the front",
        middle.iter().sum::<f64>() / middle.len() as f64,
        stress,
        0.03,
    );
    // The bar's: its halves, which weigh the same, still swing against each
    // other with what is left of the waves.
    let speeds: Vec<f64> = (0..bodies)
        .map(|body| last_speed(&solved, body, 5)[0])
        .collect();
    close(
        &format!("the speed it flies back with, of {speeds:?}"),
        speeds.iter().sum::<f64>() / bodies as f64,
        SPEED,
        0.04,
    );
    assert!(impact.energy_error() < 0.01, "{}", impact.energy_error());
    let (start, end) = (impact.history.energies[0], impact.energies());
    close("the energy of motion", end.kinetic, start.kinetic, 0.05);
    assert!(!impact.touching);
    solved
}

#[test]
fn a_bar_hits_a_wall() {
    hits_a_wall(block([LENGTH, SIDE, SIDE], [25, 2, 2]), 1, Vec::new());
}

#[test]
fn a_bar_of_two_bonded_halves_hits_a_wall_as_a_whole_one() {
    // The halves' meshes do not fit each other.
    let half = 0.5 * LENGTH;
    let mesh = both(
        block([half, SIDE, SIDE], [12, 2, 2]),
        shifted(block([half, SIDE, SIDE], [12, 3, 3]), half),
    );
    let bonded = Contact {
        name: "Bond".to_owned(),
        kind: ContactKind::Bonded,
        sides: [vec![1], vec![100]],
        tolerance: 0.1,
        conductance: None,
    };
    let solved = hits_a_wall(mesh, 2, vec![bonded]);
    // The bond holds: its two faces are still together. Halves let go of
    // would be some hundredths of a millimeter apart by now.
    let last = solved.impact.frames.last().expect("moments are kept");
    let bodies = solved.mesh.node_bodies();
    let [first, second] = [0, 1].map(|body| {
        let moved: Vec<f64> = (0..solved.mesh.nodes.len())
            .filter(|n| bodies[*n] == body && (solved.mesh.nodes[*n][0] - half).abs() < 1e-6)
            .map(|n| f64::from(last.displacement[n][0]))
            .collect();
        moved.iter().sum::<f64>() / moved.len() as f64
    });
    assert!((first - second).abs() < 0.005, "{first} and {second}");
}

#[test]
fn two_alike_bars_change_their_speeds() {
    let transit = LENGTH / wave_speed();
    let bar = || block([LENGTH, SIDE, SIDE], [25, 2, 2]);
    let mesh = both(bar(), shifted(bar(), LENGTH));
    let bars = ImpactProblem {
        velocities: vec![[SPEED, 0.0, 0.0], [0.0; 3]],
        ..problem(mesh, 2, material(E, 0.0, RHO), Some(3.0 * transit))
    };
    let solved = solve(&bars);
    let impact = &solved.impact;
    // The force on the second bar from how its speed changes.
    let mass = RHO * LENGTH * SIDE * SIDE;
    close("the mass", impact.bodies[1].mass, mass, 1e-9);
    let forces: Vec<f64> = impact
        .history
        .accelerations
        .chunks(2)
        .map(|both| mass * both[1])
        .collect();
    let times = &impact.history.times;
    let wanted = 0.5 * RHO * wave_speed() * SPEED * SIDE * SIDE;
    close(
        "the force between them",
        mean_between(times, &forces, 0.3 * transit, 1.7 * transit),
        wanted,
        0.03,
    );
    close(
        "the time they touch",
        last_above(times, &forces, 0.5 * wanted),
        2.0 * transit,
        0.05,
    );
    let (first, second) = (last_speed(&solved, 0, 5)[0], last_speed(&solved, 1, 5)[0]);
    close("the second's speed", second, SPEED, 0.04);
    assert!(first.abs() < 0.04 * SPEED, "the first still moves: {first}");
    // What one loses the other has.
    close("their momentum", first + second, SPEED, 1e-3);
    assert!(impact.energy_error() < 0.01, "{}", impact.energy_error());
}
