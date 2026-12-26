// SPDX-License-Identifier: MIT
//! Bodies that move as a whole: an elastic ball that bounces with its energy
//! kept and touches as long as Hertz's theory says, and a block that
//! friction stops after v² / (2 μ g).

use mitcad_fea::impact::Floor;
use mitcad_fea::{BoundaryFace, Mesh, Tet10};

use crate::common::{close, drift, last_speed, material, plane, problem, solve};
use crate::support::{MidNodes, block, mapped};

/// A quarter of a ball about Z, `n` cells along each radius: an eighth and
/// its mirror image under it. Faces 0 and 2 are the planes it is cut by.
fn quarter_ball(radius: f64, n: usize) -> Mesh {
    let mut mesh = mapped([n; 3], MidNodes::Straight, |[u, v, w]| {
        let (a, b, c) = (u * u, v * v, w * w);
        [
            radius * u * (1.0 - 0.5 * b - 0.5 * c + b * c / 3.0).sqrt(),
            radius * v * (1.0 - 0.5 * c - 0.5 * a + c * a / 3.0).sqrt(),
            radius * w * (1.0 - 0.5 * a - 0.5 * b + a * b / 3.0).sqrt(),
        ]
    });
    mesh.faces.retain(|f| f.face == 0 || f.face == 2);
    mesh.edges.clear();
    mesh.vertices.clear();
    let mirror: Vec<usize> = (0..mesh.nodes.len())
        .map(|node| {
            let [x, y, z] = mesh.nodes[node];
            if z.abs() < 1e-9 {
                node
            } else {
                mesh.nodes.push([x, y, -z]);
                mesh.nodes.len() - 1
            }
        })
        .collect();
    let half = mesh.elements.len();
    for index in 0..half {
        // Corners 1 and 2 change places, and the edges with them.
        let e = mesh.elements[index].nodes.map(|n| mirror[n]);
        mesh.elements.push(Tet10 {
            nodes: [e[0], e[2], e[1], e[3], e[6], e[5], e[4], e[7], e[9], e[8]],
            body: 0,
        });
    }
    for index in 0..mesh.faces.len() {
        let face = mesh.faces[index];
        mesh.faces.push(BoundaryFace {
            element: face.element + half,
            local: [0, 2, 1, 3][face.local],
            face: face.face,
        });
    }
    mesh
}

#[test]
fn an_elastic_ball_bounces_with_its_energy_kept() {
    const RADIUS: f64 = 10.0;
    const YOUNGS: f64 = 2000.0;
    const POISSON: f64 = 0.35;
    const DENSITY: f64 = 1.2e-9;
    const SPEED: f64 = 4429.0;
    // How long Hertz's ball touches a hard floor (Johnson, "Contact
    // Mechanics", 1985, section 11.4).
    let mass = DENSITY * 4.0 / 3.0 * std::f64::consts::PI * RADIUS.powi(3);
    let stiff = YOUNGS / (1.0 - POISSON * POISSON);
    let hertz = 2.87 * (mass * mass / (RADIUS * stiff * stiff * SPEED)).powf(0.2);
    let mesh = quarter_ball(RADIUS, 4);
    let mut ball = problem(
        mesh,
        1,
        material(YOUNGS, POISSON, DENSITY),
        Some(2.0 * hertz),
    );
    ball.velocities = vec![[0.0, 0.0, -SPEED]];
    ball.floor = Some(Floor {
        normal: [0.0, 0.0, 1.0],
        friction: 0.0,
    });
    ball.supports = vec![plane("X", 0), plane("Y", 2)];
    let solved = solve(&ball);
    let impact = &solved.impact;
    let [_, let_go] = impact.touched.expect("it touches");
    println!("touches {let_go:.3e} s, Hertz {hertz:.3e} s");
    close("the time it touches", let_go, hertz, 0.15);
    close(
        "its speed upwards",
        last_speed(&solved, 0, 8)[2],
        SPEED,
        0.05,
    );
    assert!(impact.energy_error() < 0.01, "{}", impact.energy_error());
    // What is not motion any more still rings in the ball.
    let (start, end) = (impact.history.energies[0], impact.energies());
    close(
        "motion and ringing",
        end.kinetic + end.elastic,
        start.kinetic,
        0.05,
    );
    assert_eq!(impact.bodies[0].plastic, 0.0);
    assert!(impact.permanent.is_empty());
}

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
