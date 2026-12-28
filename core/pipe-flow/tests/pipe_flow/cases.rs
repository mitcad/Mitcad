// SPDX-License-Identifier: MIT
//! The ten cases.

use mitcad_pipe_flow::{Answer, Fluid, Medium, Network, PartId, State};
use serde_json::{Value, json};

use crate::parts::{
    check_valve, controlled, kv_for, pipe, straight, tee, three_speeds, three_way, valve, water,
};

#[track_caller]
fn near(found: f64, expected: f64, within: f64) {
    assert!(
        (found - expected).abs() <= within,
        "{found} instead of {expected}"
    );
}

/// What one part lets through between two pressures.
fn between(block: &Value, state: State, from: f64, to: f64) -> (Answer, PartId) {
    let mut net = Network::new(water());
    let part = net.add("part", block, state);
    net.hold((part, "a"), from);
    net.hold((part, "b"), to);
    (net.solve().unwrap(), part)
}

/// Case 1. 10 m of 27.3 mm pipe, roughness 0.05 mm, water at 20 °C.
/// Laminar at 0.1 m³/h (Re 1291): Hagen and Poiseuille, 128 mu L Q / (pi
/// d^4) = 0.020408 kPa. Turbulent at 1.5 m³/h (Re 19367): Colebrook and
/// White gives the friction factor 0.029647, Darcy and Weisbach 2.7464 kPa.
#[test]
fn case_1_a_straight_pipe_laminar_and_turbulent() {
    for (flow, drop) in [(0.1, 0.020408), (1.5, 2.746352)] {
        let mut net = Network::new(water());
        let part = net.add("pipe", &pipe(27.3, 10_000.0, 0.05), State::default());
        net.feed((part, "a"), flow);
        net.hold((part, "b"), 0.0);
        let answer = net.solve().unwrap();
        near(answer.flow(part, "main").unwrap(), flow, 1e-9);
        near(answer.pressure((part, "a")).unwrap(), drop, 1e-4 * drop);
        assert!(answer.outside.is_empty());
    }
}

/// The closed circuit of cases 2 and 7: a pump, 10 m of pipe, four bends of
/// zeta 0.6 and a valve of Kv 8.
fn circuit(medium: Medium, setting: &str) -> (Answer, PartId) {
    let mut net = Network::new(medium);
    let bend = json!({"kind": "local", "of": "bend", "angle": 90, "radius": 38,
                      "diameter": 27.3, "zeta": 0.6});
    let bends = straight(27.3, json!([bend, bend, bend, bend]));
    let parts = [
        net.add("pump", &three_speeds(), State::at_setting(setting)),
        net.add("pipe", &pipe(27.3, 10_000.0, 0.05), State::default()),
        net.add("bends", &bends, State::default()),
        net.add("valve", &valve(8.0), State::default()),
    ];
    net.line(&parts, "a", "b");
    net.join((parts[3], "b"), (parts[0], "a"));
    (net.solve().unwrap(), parts[0])
}

/// Case 2. The circuit loses (Colebrook and White, 2.4 velocity pressures,
/// (Q / 8)² bar) 4.4613 kPa at 1.2 m³/h, 9.7690 at 1.8 and 17.0911 at 2.4:
/// 0.455740, 0.997943 and 1.745930 m, which the three curves have there.
#[test]
fn case_2_bends_a_valve_and_a_pump_at_three_speeds() {
    for (speed, flow, head) in [
        ("1", 1.2, 0.455740),
        ("2", 1.8, 0.997943),
        ("3", 2.4, 1.745930),
    ] {
        let (answer, pump) = circuit(water(), speed);
        near(answer.flow(pump, "main").unwrap(), flow, 1e-5);
        near(answer.duty(pump, "main").unwrap().head, head, 1e-5);
        // A closed circuit without a vessel has no pressure of its own.
        assert!(!answer.has_reference);
        assert!(answer.outside.is_empty());
    }
}

/// Case 3. 3 m³/h divides in a tee into 2 through a valve of Kv 10 and 1
/// through another, and combines in a second tee. The velocity pressure of 3
/// m³/h in 20 mm is 3.51180 kPa. Along `b`: 0.1 + 0.3 of it and (2 / 10)² bar
/// × 0.99821 = 3.99284 kPa, 5.39756 kPa in all. Along `c`: 0.9 - 0.4 of it,
/// so the second valve has to lose 3.64166 kPa at 1 m³/h: Kv 5.235537.
#[test]
fn case_3_two_branches_with_a_tee_at_each_end() {
    let mut net = Network::new(water());
    let dividing = net.add("first tee", &tee(None), State::default());
    let combining = net.add("second tee", &tee(None), State::default());
    let wide = net.add("wide", &valve(10.0), State::default());
    let narrow = net.add("narrow", &valve(5.235537), State::default());
    net.join((dividing, "b"), (wide, "a"));
    net.join((wide, "b"), (combining, "b"));
    net.join((dividing, "c"), (narrow, "a"));
    net.join((narrow, "b"), (combining, "c"));
    net.feed((dividing, "a"), 3.0);
    net.hold((combining, "a"), 0.0);
    let answer = net.solve().unwrap();
    near(answer.flow(wide, "main").unwrap(), 2.0, 1e-5);
    near(answer.flow(narrow, "main").unwrap(), 1.0, 1e-5);
    near(answer.pressure((dividing, "a")).unwrap(), 5.39756, 1e-4);
    // The branch is drawn in: its leg of the second tee gains pressure. The
    // leg's path goes out of the node, against the flow.
    near(answer.drop(combining, "c").unwrap(), 0.4 * 3.5118, 1e-3);
    assert!(answer.notes.is_empty());
}

/// Case 3 without the combining coefficients: a square tee by Crane TP 410.
/// With a third of the flow from the branch: zeta of the branch 0.9 (1 -
/// 1/3) (1 + 1/9 - 2 (2/3)²) = 0.133333, of the run 1.55 / 3 - 1/9 =
/// 0.405556; the answer says so.
#[test]
fn case_3_a_missing_pattern_is_worked_out_by_formula_and_told() {
    let mut net = Network::new(water());
    let part = net.add("tee", &tee(Some(json!([]))), State::default());
    net.feed((part, "b"), 2.0);
    net.feed((part, "c"), 1.0);
    net.hold((part, "a"), 0.0);
    let answer = net.solve().unwrap();
    near(
        answer.pressure((part, "c")).unwrap(),
        0.133333 * 3.5118,
        1e-4,
    );
    near(
        answer.pressure((part, "b")).unwrap(),
        0.405556 * 3.5118,
        1e-4,
    );
    assert_eq!(answer.notes.len(), 1, "{:?}", answer.notes);
    assert!(answer.notes[0].1.contains("formula"));
}

/// A pump in a circuit that is one valve.
fn around(state: State, kv: f64) -> (Answer, PartId) {
    let mut net = Network::new(water());
    let pump = net.add("pump", &controlled(), state);
    let valve = net.add("valve", &valve(kv), State::default());
    net.join((pump, "b"), (valve, "a"));
    net.join((valve, "b"), (pump, "a"));
    (net.solve().unwrap(), pump)
}

/// Case 4. Constant 3 m: a circuit that loses 3 m at 1.5 m³/h gets 1.5. Set
/// to 5.5 m, a circuit that loses 4 m at 2 m³/h is on the maximum curve
/// there: 2. Proportional 4 m meets that curve at 2 m³/h; at 1 it gives 4
/// (0.5 + 0.5 / 2) = 3 m. A circuit that loses 1.5 m at 3 m³/h is past that:
/// 3 on the maximum curve.
#[test]
fn case_4_constant_and_proportional_pressure_on_and_beyond_the_maximum() {
    for (setting, set, flow, head) in [
        ("cp", 3.0, 1.5, 3.0),
        ("cp", 5.5, 2.0, 4.0),
        ("pp", 4.0, 1.0, 3.0),
        ("pp", 4.0, 3.0, 1.5),
    ] {
        let (answer, pump) = around(State::with_set(setting, set), kv_for(flow, head));
        near(answer.flow(pump, "main").unwrap(), flow, 1e-4);
        near(answer.duty(pump, "main").unwrap().head, head, 1e-4);
        assert!(answer.outside.is_empty(), "{setting} {set}");
    }
}

/// Case 4, the set speed: at 2400 of 4800 rpm the affinity laws give half
/// the flow, a quarter of the head and an eighth of the power of the maximum
/// curve's 2 m³/h, 4 m and 40 W.
#[test]
fn case_4_a_set_speed_follows_the_affinity_laws() {
    let (answer, pump) = around(State::with_set("n", 2400.0), kv_for(1.0, 1.0));
    near(answer.flow(pump, "main").unwrap(), 1.0, 1e-5);
    let duty = answer.duty(pump, "main").unwrap();
    near(duty.head, 1.0, 1e-5);
    near(duty.power.unwrap(), 5.0, 1e-3);
    assert!(duty.power_worked_out);
    near(duty.npsh.unwrap(), 0.25, 1e-3);
    // On its own curve the power is the published one.
    let (answer, pump) = around(State::at_setting("3"), kv_for(2.0, 4.0));
    let duty = answer.duty(pump, "main").unwrap();
    near(duty.power.unwrap(), 40.0, 1e-3);
    assert!(!duty.power_worked_out);
}

/// A duty point beyond the curve's last point (3 m³/h) is told.
#[test]
fn case_4_a_duty_point_beyond_the_curve_is_told() {
    let (answer, pump) = around(State::at_setting("3"), 50.0);
    assert!(answer.flow(pump, "main").unwrap() > 3.0);
    assert_eq!(answer.outside, [("pump".to_owned(), "main".to_owned())]);
}

/// Case 5. 10 kPa at both legs: Q = Kv (0.1 / 0.99821)^0.5 = 0.316511 Kv.
/// At 0 % only `b` (Kv 10) flows, at 50 % both with Kv 5, at 100 % only `a`.
#[test]
fn case_5_a_three_way_valve_at_three_positions() {
    for (opening, a, b) in [
        (0.0, 0.0, 3.16511),
        (0.5, 1.582556, 1.582556),
        (1.0, 3.16511, 0.0),
    ] {
        let mut net = Network::new(water());
        let part = net.add(
            "valve",
            &three_way(),
            State::at_position("opening", opening),
        );
        net.hold((part, "a"), 10.0);
        net.hold((part, "b"), 10.0);
        net.hold((part, "ab"), 0.0);
        let answer = net.solve().unwrap();
        near(answer.flow(part, "a").unwrap(), a, 1e-5);
        near(answer.flow(part, "b").unwrap(), b, 1e-5);
    }
}

/// Case 6. 10 kPa with the flow, 2 of them to open it: Q = 9 (0.08 /
/// 0.99821)^0.5 = 2.547866. Against it, and below the 2 kPa, nothing.
#[test]
fn case_6_a_check_valve_against_the_flow() {
    for (from, to, flow) in [(10.0, 0.0, 2.547866), (0.0, 10.0, 0.0), (1.0, 0.0, 0.0)] {
        let (answer, part) = between(&check_valve(), State::default(), from, to);
        near(answer.flow(part, "main").unwrap(), flow, 1e-5);
    }
}

/// Case 7. The circuit of case 2 with propylene glycol 30 % by mass at 20 °C
/// (Melinder 2010: 1024.26 kg/m³, 3.0098 mPa s): at 1.75 m³/h, Re 7715, it
/// loses 1.029717 m of the mixture, which the curve of speed 2 has there.
#[test]
fn case_7_the_same_line_with_glycol() {
    let glycol = Fluid::PropyleneGlycol(0.3).at(20.0).unwrap();
    let (answer, pump) = circuit(glycol, "2");
    near(answer.flow(pump, "main").unwrap(), 1.75, 1e-4);
}

/// Case 8. The heat of case 2's 1.8 m³/h: 998.21 kg/m³ × 4.184 kJ/(kg K) ×
/// 1.8 / 3600 m³/s = 2.08826 kW for each kelvin.
#[test]
fn case_8_the_heat_moved_at_10_and_20_kelvin() {
    let (answer, pump) = circuit(water(), "2");
    let flow = answer.flow(pump, "main").unwrap();
    near(water().heat(flow, 10.0), 20.8826, 1e-3);
    near(water().heat(flow, 20.0), 41.7651, 2e-3);
}

/// Case 9. Each pump gives 4 m at 2 m³/h: in line 8 m at 2 m³/h, side by
/// side 4 m at 4 m³/h.
#[test]
fn case_9_two_pumps_in_line_and_side_by_side() {
    let two = |net: &mut Network| {
        [
            net.add("first pump", &controlled(), State::default()),
            net.add("second pump", &controlled(), State::default()),
        ]
    };
    let mut net = Network::new(water());
    let [first, second] = two(&mut net);
    let load = net.add("load", &valve(kv_for(2.0, 8.0)), State::default());
    net.line(&[first, second, load], "a", "b");
    net.join((load, "b"), (first, "a"));
    near(net.solve().unwrap().flow(load, "main").unwrap(), 2.0, 1e-5);

    let mut net = Network::new(water());
    let [first, second] = two(&mut net);
    let load = net.add("load", &valve(kv_for(4.0, 4.0)), State::default());
    for pump in [first, second] {
        net.join((pump, "b"), (load, "a"));
        net.join((load, "b"), (pump, "a"));
    }
    let answer = net.solve().unwrap();
    near(answer.flow(load, "main").unwrap(), 4.0, 1e-5);
    near(answer.flow(first, "main").unwrap(), 2.0, 1e-5);
}

/// Case 9 with the second pump standing: water goes back through it (Kv 6),
/// and what flows adds up. With a check valve in the pump nothing does, and
/// the first pump alone feeds the load: 2 m³/h at 4 m.
#[test]
fn case_9_a_pump_that_stands_beside_one_that_runs() {
    let side_by_side = |block: &Value, load_kv: f64| {
        let mut net = Network::new(water());
        let runs = net.add("runs", block, State::at_setting("3"));
        let stands = net.add("stands", block, State::at_setting("off"));
        let load = net.add("load", &valve(load_kv), State::default());
        for pump in [runs, stands] {
            net.join((pump, "b"), (load, "a"));
            net.join((load, "b"), (pump, "a"));
        }
        let answer = net.solve().unwrap();
        [runs, stands, load].map(|part| answer.flow(part, "main").unwrap())
    };
    let [runs, back, load] = side_by_side(&controlled(), kv_for(4.0, 4.0));
    assert!(back < -1.0, "{back}");
    near(runs + back, load, 1e-6);
    // Both valves see the same pressure: their flows are as their Kv.
    near(-back / load, 6.0 / kv_for(4.0, 4.0), 1e-5);

    let mut with_check = controlled();
    with_check["paths"][0]["one_way"] = json!({});
    let [runs, back, load] = side_by_side(&with_check, kv_for(2.0, 4.0));
    near(back, 0.0, 0.0);
    near(runs, 2.0, 1e-5);
    near(load, 2.0, 1e-5);
}

/// Case 10. 10 m of 100 mm duct, roughness 0.15 mm, air at 20 °C (1.204
/// kg/m³, 15.16 mm²/s): 150 m³/h is 5.305 m/s, 16.943 Pa of velocity
/// pressure and, by Colebrook and White, 44.868 Pa of friction. The open end
/// loses the velocity pressure, which a static rise leaves out: a fan that
/// raises the static pressure by 44.868 Pa at 150 m³/h gives 150. Taken as a
/// total rise the same numbers give less, so the basis has to be said.
#[test]
fn case_10_a_duct_with_a_fan_and_air() {
    let flow_of = |basis: &str| {
        let mut net = Network::new(Fluid::Air.at(20.0).unwrap());
        let fan = straight(
            100.0,
            json!([{"kind": "mover", "rise": "pressure", "basis": basis, "default": "1",
                    "fluid": {"name": "air", "density": 1.204},
                    "settings": [{"id": "1", "type": "fixed", "last_point": "zero_rise",
                      "points": {"flow": [0, 150, 250], "pressure": [0.09, 0.0448681, 0]}}]}]),
        );
        let fan = net.add("fan", &fan, State::default());
        let duct = net.add("duct", &pipe(100.0, 10_000.0, 0.15), State::default());
        let open = json!([{"kind": "local", "of": "outlet", "diameter": 100, "zeta": 1}]);
        let open = net.add("open end", &straight(100.0, open), State::default());
        net.line(&[fan, duct, open], "a", "b");
        net.hold((fan, "a"), 0.0);
        net.hold((open, "b"), 0.0);
        net.solve().unwrap().flow(fan, "main").unwrap()
    };
    near(flow_of("static"), 150.0, 1e-3);
    near(flow_of("total"), 134.691, 1e-2);
}

/// Two open tanks, the first's surface 1 m above the second's: Q = Kv (g
/// 1 m / 100 kPa × density)^0.5 (1000 / density)^0.5 = 0.313156 Kv. An
/// expansion vessel gives a closed circuit its pressure.
#[test]
fn tanks_and_a_vessel_give_the_pressure() {
    let tank = json!({
        "ends": {"outlet": {"bore": 25}},
        "stores": [{"id": "water", "at": "outlet", "kind": "open", "datum": "outlet",
                    "level": [100, 1400]}],
    });
    let filled = |level: f64| State {
        stores: std::collections::BTreeMap::from([("water".to_owned(), level)]),
        ..State::default()
    };
    let mut net = Network::new(water());
    let high = net.add("high", &tank, filled(1200.0));
    let low = net.add("low", &tank, filled(700.0));
    let between = net.add("valve", &valve(4.0), State::default());
    net.join((high, "outlet"), (between, "a"));
    net.join((between, "b"), (low, "outlet"));
    net.height((high, "outlet"), 0.5);
    net.height((low, "outlet"), 0.0);
    let answer = net.solve().unwrap();
    near(answer.flow(between, "main").unwrap(), 4.0 * 0.313156, 1e-5);
    // 1.2 m of water above the outlet: 11.7470 kPa there.
    near(answer.pressure((high, "outlet")).unwrap(), 11.7470, 1e-3);

    let vessel = json!({
        "ends": {"a": {"bore": 20}},
        "stores": [{"id": "gas", "at": "a", "kind": "gas", "volume": 18,
                    "precharge": [50, 300], "default": 150}],
    });
    let mut net = Network::new(water());
    let pump = net.add("pump", &controlled(), State::default());
    let load = net.add("load", &valve(kv_for(2.0, 4.0)), State::default());
    let vessel = net.add("vessel", &vessel, State::default());
    net.line(&[pump, load], "a", "b");
    net.join((load, "b"), (pump, "a"));
    net.join((vessel, "a"), (pump, "a"));
    let answer = net.solve().unwrap();
    assert!(answer.has_reference);
    near(answer.pressure((pump, "a")).unwrap(), 150.0, 1e-9);
    // 4 m of water above that behind the pump: 39.1568 kPa.
    near(answer.pressure((pump, "b")).unwrap(), 189.1568, 1e-3);
}

/// A hose published per metre: 5 m of it lose five times its points.
#[test]
fn a_curve_published_per_metre_is_taken_its_length_times() {
    let hose = straight(
        12.0,
        json!([{"kind": "curve", "times": 5, "fluid": {"name": "water", "temperature": 20},
                "points": {"flow": [0, 1, 2], "pressure": [0, 4, 15]}}]),
    );
    let (answer, part) = between(&hose, State::default(), 20.0, 0.0);
    near(answer.flow(part, "main").unwrap(), 1.0, 1e-6);
    let (answer, part) = between(&hose, State::default(), 0.0, 75.0);
    near(answer.flow(part, "main").unwrap(), -2.0, 1e-6);
}
