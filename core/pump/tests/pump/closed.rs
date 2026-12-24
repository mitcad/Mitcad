// SPDX-License-Identifier: MIT
//! Closed solutions, laws that hold exactly, and balances.

use std::sync::atomic::AtomicBool;

use mitcad_pump::losses::{at_flow, velocities};
use mitcad_pump::ring_cut::{Ring, RingCut};
use mitcad_pump::{
    Body, CURVE_FROM, CURVE_POINTS, CURVE_TO, Casing, Control, GRAVITY, Liquid, Pump, PumpError,
    SpinFrame, design_flow, friction, slip, solve, specific_speed,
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
fn endless_blades_without_flow_give_the_square_of_the_speed() {
    // Euler: H = u₂² / g without slip and flow.
    let pump = plain();
    let v = velocities(&pump, 0.0, 1.0);
    let u = pump.outlet_speed();
    near(
        v.blade_outlet * v.circumferential_outlet / GRAVITY,
        u * u / GRAVITY,
        1e-12,
    );
    // With flow, less u₂ c₂ₘ / (g tan β₂).
    let v = velocities(&pump, 0.01, 1.0);
    let c = 0.01 / pump.impeller.outlet.area(5);
    near(
        v.circumferential_outlet,
        u - c / 30f64.to_radians().tan(),
        1e-12,
    );
}

#[test]
fn wiesners_slip_factor_and_its_limit() {
    // 1 − √(sin 30°) / 5^0.7, by hand.
    let mut impeller = plain().impeller;
    near(slip::wiesner(&impeller), 0.770_805, 2e-5);
    near(slip::limiting_ratio(&impeller), 0.442_2, 2e-4);
    // Blades that begin at the limit: no change there, less beyond it, none
    // of the slip factor left when they have no length.
    let limit = slip::limiting_ratio(&impeller);
    let at = |ratio: f64, impeller: &mut mitcad_pump::Impeller| {
        impeller.inlet.diameter = ratio * impeller.outlet.diameter;
        slip::wiesner(impeller)
    };
    near(at(limit, &mut impeller), 0.770_805, 2e-5);
    near(
        at((1.0 + limit) / 2.0, &mut impeller),
        0.770_805 * 0.875,
        2e-5,
    );
    assert!(at(1.0, &mut impeller).abs() < 1e-12);
}

#[test]
fn a_blade_of_constant_angle_is_a_spiral_of_known_length() {
    let mut impeller = plain().impeller;
    impeller.inlet.angle = impeller.outlet.angle;
    near(impeller.length(), 0.151, 1e-9);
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
fn head_and_power_balance() {
    let pump = pump_a(1.0, 1000.0);
    let casing = pump.casing.expect("given");
    let b = at_flow(&pump, &casing, 32.8 / 3600.0).expect("a balance");
    // The slip factor gives the blades' head less what is kept back.
    let u = pump.outlet_speed();
    let whole = velocities(&pump, b.flow + b.leakage, slip::wiesner(&pump.impeller));
    near(
        u * whole.circumferential_outlet / GRAVITY - b.kept_back,
        b.blade_head,
        1e-12,
    );
    near(
        b.head + b.impeller_loss() + b.casing_loss(),
        b.blade_head,
        1e-12,
    );
    let weight = 1000.0 * GRAVITY;
    let to_liquid = weight * (b.flow + b.leakage) * b.blade_head;
    near(to_liquid + b.disk_power, b.shaft_power, 1e-12);
    near(
        weight * b.flow * b.head / b.shaft_power,
        b.efficiency,
        1e-12,
    );
    for loss in [
        b.kept_back,
        b.friction,
        b.mixing,
        b.volute,
        b.nozzle,
        b.disk_power,
    ] {
        assert!(loss > 0.0);
    }
    assert!(b.incidence >= 0.0 && b.front_leakage > 0.0 && b.front_leakage < b.leakage);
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

#[test]
fn a_given_throat_replaces_the_assumed_one() {
    let mut pump = plain();
    let assumed = solve(&pump, &Control::none()).expect("a pump");
    // Twice the throat: a larger best flow, its range with it.
    let throat = 2.0 * assumed.casing.throat_area;
    pump.casing = Some(Casing::around(&pump.impeller, throat));
    let p = solve(&pump, &Control::none()).expect("a pump");
    assert!(!p.casing_assumed);
    assert_eq!(p.casing.throat_area, throat);
    near(p.flow.suiting_throat, assumed.casing.throat_area, 1e-9);
    let grown = p.flow.flow / assumed.flow.flow;
    assert!((1.1..2.0).contains(&grown), "{grown}");
    near(p.flow.high, grown * assumed.flow.high, 1e-6);
    near(p.flow.low, grown * assumed.flow.low, 1e-6);
}

#[test]
fn a_wider_ring_gap_and_a_rougher_wall_cost_head() {
    let pump = plain();
    let base = solve(&pump, &Control::none()).expect("a pump").best;
    let mut wide = pump;
    wide.front_ring.gap *= 2.0;
    let wide = solve(&wide, &Control::none()).expect("a pump").best;
    assert!(wide.leakage > 1.5 * base.leakage && wide.efficiency < base.efficiency);
    let mut rough = pump;
    rough.roughness *= 4.0;
    let rough = solve(&rough, &Control::none()).expect("a pump").best;
    assert!(rough.head < base.head);
}

#[test]
fn the_calculation_stops_when_cancelled() {
    let flag = AtomicBool::new(true);
    let control = Control::none().with_cancel(&flag);
    assert_eq!(solve(&plain(), &control), Err(PumpError::Cancelled));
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
fn a_circle_is_full_inside_empty_outside_and_shows_what_it_crosses() {
    let frame = SpinFrame::new([0.0; 3], [0.0, 0.0, 2.0]).expect("an axis");
    let cut = RingCut::new(&[block([-5.0; 3], [5.0; 3])], &frame);
    assert_eq!(cut.ring(3.0, 1.0), Ring::Full);
    assert_eq!(cut.ring(8.0, 1.0), Ring::Empty);
    assert_eq!(cut.ring(3.0, 6.0), Ring::Empty);
    // Between the side and the corner: four corners of 2 (45° − acos 5/6).
    let Ring::Arcs(arcs) = cut.ring(6.0, 1.0) else {
        panic!("four corners");
    };
    assert_eq!(arcs.len(), 4);
    let corner = 2.0 * (std::f64::consts::FRAC_PI_4 - (5.0f64 / 6.0).acos());
    for arc in arcs {
        near(arc[1] - arc[0], corner, 1e-9);
    }
    assert_eq!(cut.heights(), [-5.0, 5.0]);
}

#[test]
fn bodies_that_touch_or_overlap_count_as_one() {
    // Two halves that touch, one listed inside out, and one in both.
    let mut left = block([-5.0, -5.0, 0.0], [0.0, 5.0, 4.0]);
    for t in &mut left.triangles {
        t.swap(1, 2);
    }
    let right = block([0.0, -5.0, 0.0], [5.0, 5.0, 4.0]);
    let over = block([-2.0, -2.0, 1.0], [2.0, 2.0, 3.0]);
    let frame = SpinFrame::new([0.0; 3], [0.0, 0.0, 1.0]).expect("an axis");
    let cut = RingCut::new(&[left, right, over], &frame);
    assert_eq!(cut.ring(3.0, 2.0), Ring::Full);
    assert_eq!(cut.ring(1.5, 2.0), Ring::Full);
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
