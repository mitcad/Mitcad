// SPDX-License-Identifier: MIT
//! Hertz's contact of a cylinder on a plane (mitcad#1335 section 16,
//! phase 4; Johnson, "Contact Mechanics", section 4.2): a cylinder of
//! radius R pressed by P per unit length onto a plane touches over the
//! half-width `b = √(4 P R / (π E*))` with the largest pressure
//! `p₀ = 2 P / (π b)`, `1/E* = (1 − ν₁²)/E₁ + (1 − ν₂²)/E₂` (plane strain).
//!
//! A quarter of the cylinder's section (symmetry plane x = 0, the load on
//! its radius y = 0) lies on a block a thousand times stiffer, one layer
//! thick with both z faces held (plane strain), the contact frictionless.
//! R = 10 and b = 0.5: the half-width a twentieth of the radius, where the
//! half-space theory holds. On the fine mesh the pressure at the touching
//! point, and the mean over the inner half of the strip, within 3 % of
//! Hertz's (criterion 5); the strip's width closer to Hertz's b than on a
//! coarse mesh (the convergence test). Single nodal values near the strip's
//! edge swing by some percent between the one layer's two faces; the
//! largest of them is not Hertz's p₀.

use mitcad_fea::contact_analysis::ContactSolution;
use mitcad_fea::{
    ContactKind, ContactSettings, Control, Load, LoadKind, StaticProblem, SupportKind, Target,
    precheck, solve_contact_static,
};

use crate::blocks::{block, join};
use crate::disc::quarter_disc;
use crate::setup::{contact, direct, material, problem, relative, support};

const RADIUS: f64 = 10.0;
const THICKNESS: f64 = 0.1;
const HALF_WIDTH: f64 = 0.5;
const E: f64 = 200_000.0;
const NU: f64 = 0.3;
const STIFFER: f64 = 1000.0;

/// The plane-strain contact modulus E*.
fn contact_modulus() -> f64 {
    1.0 / ((1.0 - NU * NU) / E + (1.0 - NU * NU) / (E * STIFFER))
}

/// The load per unit length that gives the half-width.
fn line_load() -> f64 {
    std::f64::consts::PI * contact_modulus() * HALF_WIDTH * HALF_WIDTH / (4.0 * RADIUS)
}

fn hertz_pressure() -> f64 {
    2.0 * line_load() / (std::f64::consts::PI * HALF_WIDTH)
}

/// The quarter cylinder (tags 0 to 4, see `disc`) on the block
/// x ∈ [0, 6], y ∈ [−R − 4, −R] (tags 6 to 11), elements of `size` at the
/// touching point.
fn cylinder_on_plane(size: f64) -> StaticProblem {
    let mesh = join(vec![
        quarter_disc(RADIUS, THICKNESS, size, 1.25),
        block([0.0, -RADIUS - 4.0, 0.0], [6.0, 4.0, THICKNESS], [3, 2, 1]),
    ]);
    let mut setup = problem(
        mesh,
        &[("Cylinder", 0), ("Plane", 1)],
        vec![material("Steel", E, NU), material("Stiff", E * STIFFER, NU)],
    );
    setup.supports = vec![
        support("Symmetry", &[0, 6], SupportKind::Frictionless),
        support("Plane strain", &[3, 4, 10, 11], SupportKind::Frictionless),
        support("Base", &[8], SupportKind::Fixed),
    ];
    // Half the cylinder's load on the quarter model's slice.
    setup.loads = vec![Load {
        name: "Press".to_string(),
        kind: LoadKind::Force {
            target: Target::Faces(vec![1]),
            force: [0.0, -0.5 * line_load() * THICKNESS, 0.0],
        },
    }];
    setup.contacts = vec![contact("Touch", ContactKind::Frictionless, &[2], &[9], 0.3)];
    setup
}

fn solve(size: f64) -> ContactSolution {
    let setup = cylinder_on_plane(size);
    // The cylinder is held only through its contact: the pre-check takes
    // the contact as holding it.
    precheck(&setup).expect("the contact holds the cylinder");
    solve_contact_static(
        &setup,
        &[],
        None,
        &ContactSettings::default(),
        &direct(),
        &Control::none(),
    )
    .expect("solves")
}

#[test]
fn hertz_cylinder_on_a_plane_within_three_percent() {
    let target = hertz_pressure();
    let fine = solve(0.0625);
    let coarse = solve(0.25);
    let summary = |solved: &ContactSolution| solved.contact.cases[0].contacts[0].clone();
    let (fine_touch, coarse_touch) = (summary(&fine), summary(&coarse));
    // The cylinder's pressures (its contact nodes): at the touching point
    // (on the symmetry plane, both faces of the slab and between), and
    // their mean over the inner half of the strip against Hertz's mean
    // there. Single values near the strip's edge swing by some percent
    // between the slab's faces (the one layer's diagonals); the means do
    // not.
    let cylinder_pressures = |solved: &ContactSolution| {
        let bodies = solved.mesh.node_bodies();
        solved.contact.cases[0]
            .nodes
            .iter()
            .filter(|n| bodies[n.node] == 0)
            .map(|n| (solved.mesh.nodes[n.node], n.pressure))
            .collect::<Vec<_>>()
    };
    let centre = |solved: &ContactSolution| {
        let at: Vec<f64> = cylinder_pressures(solved)
            .into_iter()
            .filter(|(p, _)| p[0].abs() < 1e-9 && (p[1] + RADIUS).abs() < 1e-6)
            .map(|(_, pressure)| pressure)
            .collect();
        at.iter().sum::<f64>() / at.len().max(1) as f64
    };
    let inner = |solved: &ContactSolution| {
        let (mut computed, mut hertz, mut count) = (0.0, 0.0, 0usize);
        for (p, pressure) in cylinder_pressures(solved) {
            if p[0] <= 0.5 * HALF_WIDTH && (p[1] + RADIUS).abs() < 0.1 {
                computed += pressure;
                hertz += target * (1.0 - (p[0] / HALF_WIDTH).powi(2)).sqrt();
                count += 1;
            }
        }
        assert!(count > 0, "no contact nodes in the inner half");
        relative(computed, hertz)
    };
    let width = |solved: &ContactSolution| summary(solved).touching_area / THICKNESS;
    let (fine_centre, coarse_centre) = (centre(&fine), centre(&coarse));
    let fine_error = relative(fine_centre, target);
    let fine_inner = inner(&fine);
    let (fine_width, coarse_width) = (width(&fine), width(&coarse));
    eprintln!(
        "Hertz p0 {target:.1} MPa: at the touching point fine {fine_centre:.1} ({:.2} %), coarse {coarse_centre:.1} ({:.2} %); the inner half's mean fine {:.2} %, coarse {:.2} %; largest single value fine {:.1}, coarse {:.1}",
        100.0 * fine_error,
        100.0 * relative(coarse_centre, target),
        100.0 * fine_inner,
        100.0 * inner(&coarse),
        fine_touch.max_pressure,
        coarse_touch.max_pressure,
    );
    // The pressures along the touching strip, against Hertz's ellipse: what
    // a failure shows.
    eprintln!(
        "Hertz b {HALF_WIDTH}, load {:.2}: touching over fine {fine_width:.4} (normal force {:.2}), coarse {coarse_width:.4}",
        0.5 * line_load() * THICKNESS,
        fine_touch.normal_force,
    );
    let mut along: Vec<(f64, f64, f64, f64)> =
        fine.contact.cases[0]
            .nodes
            .iter()
            .filter_map(|n| {
                let p = fine.mesh.nodes[n.node];
                (p[0] < 1.5 * HALF_WIDTH && p[1] > -RADIUS - 0.2 && p[1] < -RADIUS + 0.2)
                    .then_some((p[0], p[2], p[1] + RADIUS, n.pressure))
            })
            .collect();
    along.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    for (x, z, dy, pressure) in along {
        let ellipse = target * (1.0 - (x / HALF_WIDTH).powi(2)).max(0.0).sqrt();
        eprintln!("  x {x:.4} z {z:.3} y+R {dy:+.2e}: {pressure:.1} (Hertz {ellipse:.1})");
    }
    // Criterion 5: the contact pressure within 3 % on the fine mesh, at the
    // touching point and on the inner half's mean.
    assert!(fine_error < 0.03, "at the touching point {fine_error}");
    assert!(fine_inner < 0.03, "the inner half's mean {fine_inner}");
    // The convergence test: the touching strip's width (Hertz's b) closer
    // on the fine mesh, there within two elements.
    let (fine_width_error, coarse_width_error) = (
        relative(fine_width, HALF_WIDTH),
        relative(coarse_width, HALF_WIDTH),
    );
    assert!(
        fine_width_error < coarse_width_error,
        "the width's error falls with the mesh: {coarse_width_error} to {fine_width_error}"
    );
    assert!(
        (fine_width - HALF_WIDTH).abs() < 2.0 * 0.0625,
        "touching over {fine_width}, Hertz {HALF_WIDTH}"
    );
    // The normal force carries the load.
    let load = 0.5 * line_load() * THICKNESS;
    assert!(relative(fine_touch.normal_force, load) < 1e-6);
    // Frictionless: nothing sticks.
    assert!(fine_touch.friction_force.abs() < 1e-9 * load);
    assert!(relative(fine_touch.sliding_area, fine_touch.touching_area) < 1e-12);
}
