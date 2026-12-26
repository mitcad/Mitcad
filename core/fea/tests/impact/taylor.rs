// SPDX-License-Identifier: MIT
//! Taylor's test: a copper bar that flies end on into a hard wall and is
//! left short and mushroomed. The case every impact code is compared on:
//! 32.4 mm long and 3.2 mm in radius at 227 m/s, E = 117 GPa, ν = 0.35,
//! ρ = 8930 kg/m³, yield stress 400 MPa rising by 100 MPa for each unit of
//! plastic strain, 80 µs, no friction. Published: a length of 21.47 mm and a
//! foot of 7.13 mm in radius (Hallquist, DYNA; collected by Zhu and
//! Cescotto, IJNME 38, 1995), 21.4 mm and 7.2 mm (Camacho and Ortiz, CMAME
//! 142, 1997), 6.95 mm with bricks and 6.99 mm with this element (Bonet and
//! Burton, 1998).

use mitcad_fea::impact::Floor;
use mitcad_fea::{BodyLaw, Hardening};

use crate::common::{close, material, plane, problem, solve};
use crate::support::{MidNodes, face_nodes, mapped};

#[test]
fn a_copper_bar_is_left_as_long_and_wide_as_published() {
    const LENGTH: f64 = 32.4;
    const RADIUS: f64 = 3.2;
    const YOUNGS: f64 = 117_000.0;
    const HARDENING: f64 = 100.0;
    // A quarter of the bar, finer at the foot.
    let mesh = mapped([3, 3, 18], MidNodes::Mapped, |[u, v, w]| {
        [
            RADIUS * u * (1.0 - 0.5 * v * v).sqrt(),
            RADIUS * v * (1.0 - 0.5 * u * u).sqrt(),
            LENGTH * w.powf(1.2),
        ]
    });
    let (foot, top) = (face_nodes(&mesh, 4), face_nodes(&mesh, 5));
    let mut bar = problem(mesh, 1, material(YOUNGS, 0.35, 8.93e-9), Some(8e-5));
    bar.laws = vec![BodyLaw {
        hardening: Some(Hardening::Bilinear {
            yield_strength: 400.0,
            tangent_modulus: YOUNGS * HARDENING / (YOUNGS + HARDENING),
        }),
        ..BodyLaw::default()
    }];
    bar.velocities = vec![[0.0, 0.0, -227_000.0]];
    bar.floor = Some(Floor {
        normal: [0.0, 0.0, 1.0],
        friction: 0.0,
    });
    bar.supports = vec![plane("X", 0), plane("Y", 2)];
    // The number of threads changes no digit, only how long the test takes.
    bar.settings.threads = Some(4);
    let solved = solve(&bar);
    let impact = &solved.impact;
    let last = impact.frames.last().expect("moments are kept");
    let place = |node: usize| {
        let u = last.displacement[node];
        [0, 1, 2].map(|k| solved.mesh.nodes[node][k] + f64::from(u[k]))
    };
    let ends =
        |nodes: &[usize]| nodes.iter().map(|n| place(*n)[2]).sum::<f64>() / nodes.len() as f64;
    let length = ends(&top) - ends(&foot);
    let radius = foot
        .iter()
        .map(|n| place(*n)[0].hypot(place(*n)[1]))
        .fold(0.0, f64::max);
    println!("length {length:.3} mm, foot {radius:.3} mm");
    close("the length", length, 21.47, 0.02);
    close("the foot's radius", radius, 7.13, 0.06);
    // Nearly all the motion went into yielding, and nothing is lost.
    let (start, end) = (impact.history.energies[0], impact.energies());
    assert!(end.plastic > 0.9 * start.kinetic, "{end:?}");
    assert!(impact.energy_error() < 0.02, "{}", impact.energy_error());
    assert!(impact.bodies[0].plastic > 1.0);
}
