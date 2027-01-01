// SPDX-License-Identifier: MIT
//! Radial wheels in air (mitcad#8138): two measured fans, the spiral read
//! off a housing's walls, and the wheels a pump does not have.
//!
//! If you change the method: the ranges here are wider than the deviations
//! that are written down, so these tests can pass while those figures have
//! become untrue. Compare the lines that the tests print (the output of
//! `core.fan`) with these places, and change the figures that differ:
//! - core/pump/README.md, "A fan's wheel in air";
//! - core/propeller/README.md, "In a duct", for the axial and ducted fans,
//!   whose tests are core/propeller/tests/propeller/ducts.rs;
//! - `LIMITS` in core/model/src/simulation/fan.rs, and with it its messages in
//!   app/framework/ModelMessageTemplates.cpp, which is generated;
//! - docs/user-guide/simulation.md, "Fan studies: pressure, flow and thrust".

use std::f64::consts::{PI, TAU};

use mitcad_pump::{
    Blower, Body, Control, Impeller, Liquid, PumpError, SpinFrame, Spiral, read_impeller,
    read_spiral, read_wheel,
};

use crate::support::{Built, edge, rpm};

const AIR: Liquid = Liquid {
    density: 1.18,
    viscosity: 1.55e-5,
};

fn wheel(blades: u32, inlet: [f64; 4], outlet: [f64; 4]) -> Impeller {
    let [d1, b1, a1, s1] = inlet;
    let [d2, b2, a2, s2] = outlet;
    Impeller {
        blades,
        inlet: edge(d1, b1, a1, s1),
        outlet: edge(d2, b2, a2, s2),
        eye_diameter: d1 * 1e-3,
        hub_diameter: 0.0,
        blade_length: None,
        blade_start: None,
    }
}

/// Pritz, Walter and Gabi, "A centrifugal fan test bench for validation data
/// at off-design conditions", FAN 2018 (KITopen 1000124453), figure 4: a
/// shrouded wheel of 306 mm with 9 blades at 600 rpm. The flow over
/// π/4 D₂² u₂, the total pressure over ρ/2 u₂² and the efficiency. The
/// throat of its logarithmic spiral is not given: one that suits the wheel at
/// the measured best flow.
#[test]
fn a_backward_wheel_of_306_mm_is_met_as_the_readme_says() {
    const MEASURED: [[f64; 3]; 9] = [
        [0.020, 1.08, 0.53],
        [0.035, 1.08, 0.64],
        [0.046, 1.05, 0.70],
        [0.061, 0.96, 0.727],
        [0.070, 0.88, 0.705],
        [0.085, 0.70, 0.615],
        [0.099, 0.50, 0.535],
        [0.108, 0.35, 0.42],
        [0.117, 0.19, 0.24],
    ];
    let impeller = wheel(9, [138.0, 58.5, 30.2, 2.0], [306.0, 38.2, 40.7, 2.0]);
    let omega = rpm(600.0);
    let tip = omega * 0.153;
    let whole = PI / 4.0 * 0.306 * 0.306 * tip;
    let spiral = Spiral::suiting(impeller, omega, AIR, 0.061 * whole).expect("a spiral");
    let blower = Blower::new(impeller, omega, AIR, 1e-3, Some(spiral)).expect("a blower");
    let mut errors = Vec::new();
    for [flow, pressure, efficiency] in MEASURED {
        let point = blower.at_flow(flow * whole).expect("a point");
        let got = point.total_pressure / (0.5 * AIR.density * tip * tip);
        let share = point.total_pressure * point.flow / point.power;
        println!("{flow}: pressure {got:.3} ({pressure}), efficiency {share:.3} ({efficiency})");
        errors.push([got - pressure, share - efficiency]);
    }
    for (error, [flow, ..]) in errors.iter().zip(MEASURED) {
        assert!((-0.14..=0.13).contains(&error[0]), "{flow}: {error:?}");
        assert!((-0.05..=0.17).contains(&error[1]), "{flow}: {error:?}");
    }
}

/// War War Min Swe, dissertation, Nagasaki University (2017), figure 4.21: a
/// wheel of 230 mm with 7 blades of 1 mm at 1100 rpm in a spiral whose outlet
/// is 131.32 by 158.3 mm. The flow over π D₂ b₂ u₂ and the static pressure
/// over ρ/2 u₂². The blades' width at the inlet is read off figure 2.4.
#[test]
fn a_backward_wheel_of_230_mm_is_met_as_the_readme_says() {
    const MEASURED: [[f64; 2]; 5] = [
        [0.014, 1.02],
        [0.121, 0.90],
        [0.187, 0.55],
        [0.237, -0.05],
        [0.260, -0.25],
    ];
    let impeller = wheel(7, [142.0, 78.0, 15.0, 1.0], [230.0, 60.5, 35.0, 1.0]);
    let omega = rpm(1100.0);
    let tip = omega * 0.115;
    let whole = PI * 0.230 * 0.0605 * tip;
    let area = 0.13132 * 0.1583;
    let spiral = Spiral {
        throat: area,
        base_diameter: 0.250,
        width: 0.1583,
        outlet: area,
        length: 0.1,
    };
    let blower = Blower::new(impeller, omega, AIR, 2e-3, Some(spiral)).expect("a blower");
    let scale = 0.5 * AIR.density * tip * tip;
    let mut got = Vec::new();
    for [flow, pressure] in MEASURED {
        let share = match blower.at_flow(flow * whole) {
            Ok(point) => Some(point.pressure / scale),
            // The losses eat the whole pressure.
            Err(PumpError::NoHead { .. }) => None,
            Err(other) => panic!("{flow}: {other}"),
        };
        println!("{flow}: {share:.3?} ({pressure})");
        got.push(share);
    }
    // Near its best flow; toward a closed outlet far too low.
    let near = |i: usize, low: f64, high: f64| {
        let error = got[i].expect("a pressure") - MEASURED[i][1];
        assert!((low..=high).contains(&error), "{i}: {error}");
    };
    near(0, -0.50, 0.0);
    near(1, -0.20, 0.0);
    near(2, -0.25, 0.0);
    // The pressure ends between the flows at which it was measured to.
    let end = blower.curve(&Control::none()).expect("a curve");
    let last = end.points.last().expect("points").flow / whole;
    println!("ends at {last:.3}, measured near 0.233");
    assert!((0.20..=0.24).contains(&last), "{last}");
}

#[test]
fn a_curve_ends_without_pressure_and_a_housing_wins_some_back() {
    let backward = wheel(9, [60.0, 20.0, 30.0, 1.0], [120.0, 14.0, 40.0, 1.0]);
    let forward = wheel(9, [60.0, 20.0, 30.0, 1.0], [120.0, 14.0, 140.0, 1.0]);
    let omega = rpm(6000.0);
    let flow = 0.25 * PI * 0.120 * 0.014 * omega * 0.060;
    let curve = |impeller: Impeller, housed: bool| {
        let spiral = housed
            .then(|| Spiral::suiting(impeller, omega, AIR, flow))
            .transpose()
            .expect("a spiral");
        let blower = Blower::new(impeller, omega, AIR, 0.5e-3, spiral).expect("a blower");
        let curve = blower.curve(&Control::none()).expect("a curve");
        for pair in curve.points.windows(2) {
            assert!(pair[1].flow > pair[0].flow);
        }
        let (first, last) = (curve.points[0], curve.points[curve.points.len() - 1]);
        assert!(last.pressure.abs() < 1e-3 * first.pressure, "{last:?}");
        assert!((first.flow / last.flow - 0.1).abs() < 1e-9);
        assert!(curve.best.efficiency > 0.2 && curve.best.efficiency < 0.95);
        blower.at_flow(flow).expect("a point")
    };
    let [free, housed, bent] = [
        curve(backward, false),
        curve(backward, true),
        curve(forward, true),
    ];
    println!("{free:?}\n{housed:?}\n{bent:?}");
    // The free wheel loses the whole speed behind it.
    assert!(housed.pressure > free.pressure);
    // Blades bent forward throw the air faster: more pressure, more power.
    assert!(bent.total_pressure > 1.2 * housed.total_pressure);
    assert!(bent.power > 1.2 * housed.power);
}

/// Both sides of a wall that runs along a line in the plane, from the height
/// `from` to `to`.
fn wall(line: &[[f64; 2]], [from, to]: [f64; 2]) -> Body {
    let mut body = Body::default();
    for p in line {
        body.points.push([p[0], p[1], from]);
        body.points.push([p[0], p[1], to]);
    }
    for i in 0..line.len() as u32 - 1 {
        let a = 2 * i;
        body.triangles.push([a, a + 2, a + 3]);
        body.triangles.push([a, a + 3, a + 1]);
    }
    body
}

fn plate(height: f64) -> Body {
    let corner = |x: f64, y: f64| [x, y, height];
    Body {
        points: vec![
            corner(-90.0, -90.0),
            corner(90.0, -90.0),
            corner(90.0, 90.0),
            corner(-90.0, 90.0),
        ],
        triangles: vec![[0, 1, 2], [0, 2, 3]],
    }
}

/// The inside of a spiral that begins 45 mm from the axis and grows by 25 mm
/// in a turn, with a tongue 3 mm thick and an outlet 90 mm long, 30 mm high
/// at its end and 20 mm wide. The outlet blows along x; with `hand` 1 the
/// spiral grows clockwise from the tongue at +y.
fn housing(hand: f64) -> Vec<Body> {
    let at = |u: f64, v: f64| [u, hand * v];
    let mut line = vec![at(90.0, 48.0), at(0.0, 48.0), at(0.0, 45.0)];
    for i in 1..=720 {
        let turn = TAU * f64::from(i) / 720.0;
        let r = 45.0 + 25.0 * f64::from(i) / 720.0;
        line.push(at(r * turn.sin(), r * turn.cos()));
    }
    line.push(at(90.0, 78.0));
    // An ear on the outside, below the outlet's end.
    let ear = [at(80.0, 20.0), at(100.0, 20.0)];
    vec![
        wall(&line, [-5.0, 15.0]),
        wall(&ear, [-5.0, 15.0]),
        plate(-5.0),
        plate(15.0),
    ]
}

#[test]
fn a_spiral_is_read_off_its_housing() {
    for hand in [1.0, -1.0] {
        for up in [1.0, -1.0] {
            let frame = SpinFrame::new([0.0; 3], [0.0, 0.0, up]).expect("an axis");
            let read = read_spiral(&housing(hand), &frame, 40.0, up * 6.0, &Control::none())
                .expect("a spiral")
                .expect("a wall");
            let spiral = read.spiral;
            println!("{read:?}");
            assert!((spiral.base_diameter - 90.0).abs() < 0.3, "{spiral:?}");
            assert!((spiral.width - 20.0).abs() < 1e-6, "{spiral:?}");
            // 22 mm high beside the tongue, 30 mm at the end.
            assert!((spiral.throat - 440.0).abs() < 25.0, "{spiral:?}");
            assert!((spiral.outlet - 600.0).abs() < 25.0, "{spiral:?}");
            assert!((spiral.length - 90.0).abs() < 8.0, "{spiral:?}");
            // Midway between the outlet's walls, of which one runs along x and
            // the other opens by 8 mm on 90.
            let [along, across, _] = read.outlet_direction;
            assert!(along > 0.99, "{read:?}");
            assert!((hand * across - 0.044).abs() < 0.01, "{read:?}");
            // The wheel turns the way the spiral grows.
            assert!((read.rotation_axis[2] + hand).abs() < 1e-9, "{read:?}");
        }
    }
    let frame = SpinFrame::new([0.0; 3], [0.0, 0.0, 1.0]).expect("an axis");
    // Plates without a wall round the wheel, and a round box.
    let open = [plate(-5.0), plate(15.0)];
    assert!(matches!(
        read_spiral(&open, &frame, 40.0, 6.0, &Control::none()),
        Ok(None)
    ));
    let round: Vec<[f64; 2]> = (0..=360)
        .map(|i| TAU * f64::from(i) / 360.0)
        .map(|a| [60.0 * a.cos(), 60.0 * a.sin()])
        .collect();
    let refused = read_spiral(
        &[wall(&round, [-5.0, 15.0]), plate(-5.0), plate(15.0)],
        &frame,
        40.0,
        6.0,
        &Control::none(),
    );
    assert!(
        refused
            .expect_err("no spiral")
            .to_string()
            .contains("is no spiral")
    );
}

#[test]
fn wheels_with_splitters_and_with_blades_bent_forward_are_read_back() {
    let frame = SpinFrame::new([0.0; 3], [0.0, 0.0, 1.0]).expect("an axis");
    let read = |built: &Built| {
        let reading = read_wheel(&built.bodies(), &frame, &Control::none()).expect("a wheel");
        println!("{reading:?}");
        reading
    };
    let near = |what: &str, got: f64, want: f64, tolerance: f64| {
        assert!((got - want).abs() <= tolerance, "{what}: {got} for {want}");
    };
    // Every second blade begins halfway: 12 blades of which 6 count half.
    let mut split = Built::new(12, [80.0, 20.0, 24.0], [172.0, 14.0, 30.0], 2.0);
    split.splitters = true;
    let reading = read(&split);
    assert_eq!(reading.impeller.blades, 12);
    near(
        "splitters",
        reading.splitters.expect("splitters"),
        126.0,
        2.0,
    );
    assert_eq!(reading.turning(reading.spin).blades, 9);
    near(
        "back",
        reading.leaning_back().expect("they lean")[2],
        -1.0,
        1e-9,
    );
    // The same wheel without splitters is read as the pump's reader does.
    split.splitters = false;
    let plain = read(&split);
    assert_eq!(plain.splitters, None);
    let pump = read_impeller(&split.bodies(), &frame, &Control::none()).expect("an impeller");
    assert_eq!(plain, pump);
    // Bent forward: against the way in which they would lean back.
    let forward = Built::new(30, [80.0, 30.0, 110.0], [100.0, 30.0, 150.0], 0.8);
    let reading = read(&forward);
    assert_eq!(reading.impeller.blades, 30);
    let turning = reading.turning([0.0, 0.0, -1.0]);
    near("inlet", turning.inlet.angle.to_degrees(), 110.0, 6.0);
    near("outlet", turning.outlet.angle.to_degrees(), 150.0, 6.0);
    near(
        "back",
        reading.leaning_back().expect("they lean")[2],
        1.0,
        1e-9,
    );
    near("wide", turning.outlet.width, 30.0, 0.5);
}
