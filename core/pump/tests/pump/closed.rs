// SPDX-License-Identifier: MIT
//! Closed solutions and laws that hold exactly.

use mitcad_pump::ring_cut::RingCut;
use mitcad_pump::{
    Body, CURVE_FROM, CURVE_POINTS, CURVE_TO, Control, GRAVITY, Liquid, Pump, SpinFrame,
    design_flow, friction, solve, specific_speed,
};

use crate::support::pump_a;

#[track_caller]
fn near(got: f64, want: f64, share: f64) {
    assert!(
        (got - want).abs() <= share * want.abs(),
        "{got} instead of {want}"
    );
}

/// Pump A of the measured ones with a casing that suits it.
fn plain() -> Pump {
    Pump {
        casing: None,
        ..pump_a(1.0, 1000.0)
    }
}

#[test]
fn friction_factors_at_known_points_and_without_steps() {
    near(friction::pipe(1000.0, 0.0), 0.064, 1e-12);
    // Smooth pipe at Re 10⁵ (Prandtl): 0.0180. Rough pipe, k/D 0.01, at a
    // high Reynolds number (Nikuradse): 0.0379.
    near(friction::pipe(1e5, 0.0), 0.0180, 0.005);
    near(friction::pipe(1e9, 0.01), 0.0379, 0.005);
    // No step anywhere: a thousandth more changes it by less than 1 %.
    for k in [0.0, 1e-3, 1e-2] {
        let mut re = 100.0;
        let mut before = friction::pipe(re, k);
        while re < 1e7 {
            re *= 1.001;
            let next = friction::pipe(re, k);
            assert!((next / before - 1.0).abs() < 0.01, "Re {re}, k/D {k}");
            before = next;
        }
    }
}

#[test]
fn water_by_its_temperature() {
    // Densities and viscosities of the steam tables at 20, 50 and 90 °C.
    for (celsius, density, dynamic) in [
        (20.0, 998.21, 1.002e-3),
        (50.0, 988.04, 0.547e-3),
        (90.0, 965.31, 0.3145e-3),
    ] {
        let water = Liquid::water(celsius).expect("liquid");
        near(water.density, density, 1e-4);
        near(water.viscosity * water.density, dynamic, 0.005);
    }
    assert_eq!(
        Liquid::water(120.0).expect_err("steam").to_string(),
        "water is liquid from 0 to 100 °C, not at 120 °C"
    );
}

/// `pump` made `size` times as large in every length.
fn grown(pump: &Pump, size: f64) -> Pump {
    let mut out = *pump;
    out.impeller = pump.impeller.scaled(size);
    for ring in std::iter::once(&mut out.front_ring).chain(out.rear_ring.as_mut()) {
        ring.diameter *= size;
        ring.gap *= size;
        ring.length *= size;
    }
    out.roughness *= size;
    out.outer_roughness *= size;
    out.side_gap *= size;
    out
}

#[test]
fn similar_pumps_at_the_same_reynolds_number_follow_the_affinity_laws() {
    let small = plain();
    let base = solve(&small, &Control::none()).expect("a pump");
    // Twice the speed in a liquid twice as thick: Q × 2, H × 4, P × 8.
    let fast = Pump {
        omega: 2.0 * small.omega,
        liquid: Liquid {
            viscosity: 2.0 * small.liquid.viscosity,
            ..small.liquid
        },
        ..small
    };
    // Twice the size in a liquid four times as thick: Q × 8, H × 4, P × 32.
    let large = Pump {
        liquid: Liquid {
            viscosity: 4.0 * small.liquid.viscosity,
            ..small.liquid
        },
        ..grown(&small, 2.0)
    };
    for (pump, flow, head, power) in [(fast, 2.0, 4.0, 8.0), (large, 8.0, 4.0, 32.0)] {
        let other = solve(&pump, &Control::none()).expect("a pump");
        near(other.flow.flow, flow * base.flow.flow, 1e-7);
        near(other.best.head, head * base.best.head, 1e-7);
        near(other.best.shaft_power, power * base.best.shaft_power, 1e-7);
        near(other.best.efficiency, base.best.efficiency, 1e-7);
        near(other.specific_speed, base.specific_speed, 1e-7);
        near(other.suction.high, head * base.suction.high, 1e-7);
        for (a, b) in other.curve.iter().zip(&base.curve) {
            near(a.head, head * b.head, 1e-7);
            near(a.efficiency, b.efficiency, 1e-7);
        }
    }
}

#[test]
fn the_design_flow_meets_the_blades_two_degrees_flatter_and_lies_on_the_curve() {
    let pump = plain();
    let p = solve(&pump, &Control::none()).expect("a pump");
    let v = &p.best.velocities;
    near(v.flow_angle_inlet.to_degrees(), 23.0, 1e-6);
    // The assumed casing's throat runs at 0.8 of the speed behind the
    // impeller.
    assert!(p.casing_assumed);
    near(
        p.flow.flow / p.casing.throat_area,
        0.8 * v.circumferential_outlet,
        1e-6,
    );
    near(
        p.casing.throat_area,
        design_flow::suiting_throat(&pump, p.flow.flow, p.flow.flow + p.best.leakage)
            .expect("a throat"),
        1e-6,
    );
    assert!(p.flow.low < p.flow.flow && p.flow.flow < p.flow.high);
    assert_eq!(p.curve.len(), CURVE_POINTS);
    near(p.curve[0].flow, CURVE_FROM * p.flow.flow, 1e-9);
    near(p.curve[CURVE_POINTS - 1].flow, CURVE_TO * p.flow.flow, 1e-9);
    let there = &p.curve[20];
    near(there.flow, p.flow.flow, 1e-9);
    near(there.head, p.best.head, 1e-6);
    near(there.shaft_power, p.best.shaft_power, 1e-6);
    near(there.suction.low, p.suction.low, 1e-6);
    near(
        p.specific_speed,
        specific_speed(2950.0, p.flow.flow, p.best.head),
        1e-12,
    );
    // The head falls past the design flow, the power grows.
    assert!(p.curve[30].head < there.head && p.curve[30].shaft_power > there.shaft_power);
}

/// A box from `lo` to `hi`.
fn block(lo: [f64; 3], hi: [f64; 3]) -> Body {
    let points = (0..8)
        .map(|i| [0, 1, 2].map(|k: usize| if i >> k & 1 == 0 { lo[k] } else { hi[k] }))
        .collect();
    let quads: [[u32; 4]; 6] = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    Body {
        points,
        triangles: quads
            .iter()
            .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
            .collect(),
    }
}

#[test]
fn the_axis_may_lie_anywhere() {
    let origin = [10.0, 20.0, 30.0];
    let frame = SpinFrame::new(origin, [0.0, -1.0, 0.0]).expect("an axis");
    let cut = RingCut::new(&[block([5.0, 18.0, 25.0], [15.0, 21.0, 35.0])], &frame);
    assert_eq!(cut.ring(6.0, 0.0).teeth(), 4);
    assert_eq!(cut.heights(), [-1.0, 2.0]);
    let p = frame.point(2.0, 0.3, 1.0);
    assert!((p[1] - 19.0).abs() < 1e-12);
    assert!(((p[0] - 10.0).hypot(p[2] - 30.0) - 2.0).abs() < 1e-12);
}

/// A thick oil through a narrow gap flows as between plates: per width
/// `b³ Δp / (12 μ L)`, so `π D b³ g h / (12 ν L)` round the ring. (The
/// entrance and the exit take 1.5 v²/2g: here two millionths.)
#[test]
fn a_thick_oil_leaks_as_between_two_plates() {
    use mitcad_pump::{leakage, pump};
    let ring = pump::Ring {
        diameter: 0.1,
        gap: 2e-4,
        length: 0.02,
    };
    let (head, viscosity) = (10.0, 1e-3);
    let plates =
        std::f64::consts::PI * 0.1 * 2e-4f64.powi(3) * GRAVITY * head / (12.0 * viscosity * 0.02);
    near(leakage::through(&ring, head, 0.0, viscosity), plates, 1e-3);
    assert_eq!(leakage::through(&ring, 0.0, 100.0, viscosity), 0.0);
}

/// A smooth disk in a housing (Schlichting, "Boundary-Layer Theory",
/// chapter XXI): both faces' coefficient is 0.0622 / Re^0.2 when the flow is
/// turbulent, 0.00392 at a million; 2.67 / √Re, 0.0267 at ten thousand; and
/// `2 π R / (s Re)` when the layers meet in a narrow gap, 0.0628 at ten
/// thousand and a hundredth of the radius. One face has half of it.
#[test]
fn a_smooth_disk_turns_as_in_a_housing() {
    use mitcad_pump::disk::{Side, torque_coefficient};
    let side = |gap: f64| Side {
        outer: 0.1,
        inner: 0.02,
        gap,
        volute_width: 0.02,
        roughness: 0.0,
        leakage: 0.0,
    };
    for (gap, reynolds, both) in [
        (0.005, 1e6, 0.003_92),
        (0.02, 1e4, 0.0267),
        (0.001, 1e4, 0.0628),
    ] {
        near(torque_coefficient(&side(gap), reynolds), 0.5 * both, 2e-3);
    }
}
