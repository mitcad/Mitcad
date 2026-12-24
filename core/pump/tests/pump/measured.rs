// SPDX-License-Identifier: MIT
//! Measured pumps with known geometry. Each source is named at its pump;
//! the README has the table of deviations and how the held-out pumps were
//! judged.
//!
//! `computed` values are those of a second, independent calculation of the
//! same equations, so a slip in either shows; `measured` ones are the
//! papers' (several read off figures, to about 1 % of the head and one
//! point of efficiency).

use mitcad_pump::losses::at_flow;
use mitcad_pump::{
    Balance, Casing, Control, Impeller, Liquid, Pump, curve, design_flow, solve, suction,
};

use crate::support::{edge, pump_a, rpm};

#[track_caller]
fn within(name: &str, what: &str, got: f64, want: f64, tolerance: f64) {
    assert!(
        (got - want).abs() <= tolerance,
        "{name}: {what} {got} instead of {want}"
    );
}

/// Pump A at its measured best flow in water and seven oils: viscosity
/// (mm²/s), density, flow (m³/h), head (m) and efficiency (%) of Zhang and
/// Li, Physics of Fluids 35 (2023) 077104, table 2 and figure 5.
const OILS: [[f64; 5]; 8] = [
    [1.0, 1000.0, 32.8, 51.96, 47.8],
    [29.0, 870.8, 32.5, 52.75, 46.96],
    [45.0, 877.2, 32.4, 52.0, 43.6],
    [75.0, 883.0, 32.4, 51.4, 39.0],
    [99.0, 885.6, 32.5, 50.35, 35.7],
    [134.0, 888.2, 32.5, 49.2, 32.5],
    [188.0, 890.9, 32.0, 50.5, 30.2],
    [255.0, 892.9, 29.0, 47.5, 24.6],
];

#[test]
fn a_pump_known_completely_in_water_and_seven_oils() {
    let mut head_error = 0.0;
    for [viscosity, density, flow, head, efficiency] in OILS {
        let pump = pump_a(viscosity, density);
        let casing = pump.casing.expect("given");
        let b = at_flow(&pump, &casing, flow / 3600.0).expect("a balance");
        let name = format!("{viscosity} mm²/s");
        within(&name, "head", b.head, head, 0.025 * head);
        within(&name, "efficiency", 100.0 * b.efficiency, efficiency, 4.5);
        head_error += (b.head / head - 1.0).abs() / OILS.len() as f64;
    }
    assert!(head_error < 0.012, "mean head error {head_error}");
}

/// A pump of which the impeller is known.
struct Known {
    name: &'static str,
    pump: Pump,
    /// The best point measured: flow (m³/h), head (m), efficiency (%).
    measured: [f64; 3],
    /// At that flow in a casing that suits it: head and efficiency.
    at_best: [f64; 2],
    /// The design flow (m³/h) with its head and efficiency.
    design: [f64; 3],
}

/// Blades, inlet, outlet, speed (rpm), suction opening and hub (mm),
/// roughness (mm). The ring runs at the opening plus a tenth of the outlet
/// diameter with a gap of 0.25 mm; none of these sources gives it.
fn known(
    blades: u32,
    inlet: [f64; 4],
    outlet: [f64; 4],
    speed: f64,
    [eye, hub]: [f64; 2],
    roughness: f64,
) -> Pump {
    let [d1, b1, a1, s1] = inlet;
    let [d2, b2, a2, s2] = outlet;
    let impeller = Impeller {
        blades,
        inlet: edge(d1, b1, a1, s1),
        outlet: edge(d2, b2, a2, s2),
        eye_diameter: eye * 1e-3,
        hub_diameter: hub * 1e-3,
        blade_length: None,
        blade_start: None,
    };
    Pump::of_impeller(
        impeller,
        rpm(speed),
        Liquid::water(20.0).expect("water"),
        (eye + 0.1 * d2) * 1e-3,
        0.25e-3,
        roughness * 1e-3,
    )
}

/// The Kaiserslautern pump with `blades` blades: Yang, dissertation, RPTU
/// Kaiserslautern-Landau (2026), table 3.1 and figures 3.2, 6.2 and 6.3
/// (printed resin and acrylic glass: smooth). Inlet edge read off a figure.
fn kaiserslautern(blades: u32) -> Pump {
    known(
        blades,
        [67.0, 22.0, 15.0, 3.0],
        [163.0, 10.5, 24.0, 4.5],
        2000.0,
        [76.0, 23.0],
        0.01,
    )
}

fn pumps() -> Vec<Known> {
    vec![
        // Fernández and others, University of Strathclyde repository 5044,
        // figure 3. The printed inlet diameter cannot pass the flow; 90 mm
        // assumed.
        Known {
            name: "B",
            pump: {
                let mut p = known(
                    7,
                    [90.0, 25.0, 25.0, 4.0],
                    [200.0, 17.0, 29.0, 4.0],
                    1500.0,
                    [90.0, 0.0],
                    0.05,
                );
                p.front_ring.diameter = 0.108;
                p
            },
            measured: [48.0, 11.2, 70.7],
            at_best: [12.328, 72.24],
            design: [56.267, 11.803, 74.65],
        },
        // Baloni, Shah and Channiwala, Fluid Power 2025, tables 1 and 2,
        // doi 10.18690/um.fs.7.2025.22. The head coefficient is not defined
        // there, 2 g H / u₂² assumed; the inlet width assumed.
        Known {
            name: "C",
            pump: {
                let mut p = known(
                    6,
                    [80.0, 20.0, 24.0, 4.0],
                    [172.0, 19.0, 36.0, 4.0],
                    2980.0,
                    [80.0, 0.0],
                    0.05,
                );
                p.front_ring.diameter = 0.096;
                p
            },
            measured: [59.0, 30.5, 65.7],
            at_best: [36.813, 72.31],
            design: [66.132, 36.232, 74.24],
        },
        Known {
            name: "D, 6 blades",
            pump: kaiserslautern(6),
            measured: [29.5, 14.0, 75.5],
            at_best: [12.698, 70.23],
            design: [15.750, 15.959, 64.13],
        },
        Known {
            name: "D, 3 blades",
            pump: kaiserslautern(3),
            measured: [28.0, 11.0, 70.3],
            at_best: [10.149, 70.99],
            design: [20.597, 11.627, 67.26],
        },
        Known {
            name: "D, 7 blades",
            pump: kaiserslautern(7),
            measured: [30.0, 14.0, 75.0],
            at_best: [12.649, 68.15],
            design: [14.208, 16.772, 62.28],
        },
        // Hassan, Hashish and Saleh, Scientific Reports 14 (2024) 13014,
        // figures 8 and 9: no shroud, 1 mm between blades and casing. That
        // gap is not in the calculation, so its efficiency (43 %) is not
        // met; the head is.
        Known {
            name: "E, no shroud",
            pump: known(
                6,
                [50.0, 15.0, 35.0, 2.5],
                [130.0, 15.0, 20.0, 2.5],
                1500.0,
                [50.0, 0.0],
                0.05,
            ),
            measured: [13.7, 5.2, f64::NAN],
            at_best: [5.080, 69.12],
            design: [17.171, 4.637, 72.54],
        },
        // Jia and others, Frontiers in Energy Research 10 (2022) 866037,
        // table 1 and figure 4: a casing with a throat far too small for
        // the impeller, so the best flow is far below the design flow.
        Known {
            name: "F",
            pump: known(
                6,
                [50.0, 20.0, 25.0, 3.0],
                [160.0, 10.0, 25.0, 3.0],
                3000.0,
                [50.0, 0.0],
                0.05,
            ),
            measured: [11.5, 34.2, 36.8],
            at_best: [35.102, 45.65],
            design: [25.065, 33.815, 62.33],
        },
        // Aliuly and others, Applied Sciences 14 (2024) 10161, tables 1 to
        // 3: the maker's test table. Blades counted in a picture, their
        // thickness assumed.
        Known {
            name: "G",
            pump: known(
                7,
                [132.0, 80.0, 20.0, 6.5],
                [324.0, 40.0, 34.0, 6.5],
                1500.0,
                [190.0, 60.0],
                0.05,
            ),
            measured: [340.1, 30.3, 75.3],
            at_best: [34.688, 82.71],
            design: [265.950, 36.637, 80.59],
        },
        // Si and others, Energies 13 (2020) 65, table 1 and figures 1, 8
        // and 9: two pumps. Blade thickness assumed, inlet width scaled off
        // the section.
        Known {
            name: "H",
            pump: known(
                6,
                [63.1, 32.0, 22.0, 2.8],
                [140.0, 15.5, 32.0, 2.8],
                2900.0,
                [79.0, 0.0],
                0.05,
            ),
            measured: [45.7, 20.7, 72.0],
            at_best: [21.560, 73.99],
            design: [58.832, 20.077, 77.98],
        },
        Known {
            name: "I",
            pump: known(
                6,
                [57.6, 24.0, 28.0, 3.5],
                [174.0, 12.0, 30.0, 3.5],
                2900.0,
                [74.0, 0.0],
                0.05,
            ),
            measured: [55.5, 33.4, 75.8],
            at_best: [34.253, 71.28],
            design: [46.747, 35.925, 68.93],
        },
    ]
}

/// The balance at a flow in a casing that suits it, as when the casing is
/// not known.
fn in_a_suiting_casing(pump: &Pump, flow: f64) -> (Casing, Balance) {
    let mut leakage = 0.0;
    loop {
        let throat = design_flow::suiting_throat(pump, flow, flow + leakage).expect("a throat");
        let casing = Casing::around(&pump.impeller, throat);
        let balance = at_flow(pump, &casing, flow).expect("a balance");
        if (balance.leakage - leakage).abs() < 1e-9 * flow {
            return (casing, balance);
        }
        leakage = balance.leakage;
    }
}

#[test]
fn head_and_efficiency_at_the_measured_best_flow_of_nine_more_pumps() {
    for known in pumps() {
        let [flow, head, efficiency] = known.measured;
        let (_, b) = in_a_suiting_casing(&known.pump, flow / 3600.0);
        let name = known.name;
        within(name, "computed head", b.head, known.at_best[0], 2e-3 * head);
        within(
            name,
            "computed efficiency",
            100.0 * b.efficiency,
            known.at_best[1],
            0.1,
        );
        // Between 10 % too low and 21 % too high; half of them within 8 %.
        let deviation = b.head / head - 1.0;
        assert!(
            (-0.11..=0.22).contains(&deviation),
            "{name}: head {deviation}"
        );
        if efficiency.is_finite() {
            within(name, "efficiency", 100.0 * b.efficiency, efficiency, 9.0);
        }
    }
}

#[test]
fn the_design_point_from_the_impeller_alone() {
    for known in pumps() {
        let name = known.name;
        let p = solve(&known.pump, &Control::none()).expect("a pump");
        let [flow, head, efficiency] = known.design;
        within(
            name,
            "computed flow",
            3600.0 * p.flow.flow,
            flow,
            2e-3 * flow,
        );
        within(name, "computed head", p.best.head, head, 2e-3 * head);
        within(
            name,
            "computed efficiency",
            100.0 * p.best.efficiency,
            efficiency,
            0.1,
        );
        let [flow_measured, _, efficiency_measured] = known.measured;
        // The head there against the measured best point's.
        let deviation = p.best.head / known.measured[1] - 1.0;
        assert!(
            (-0.12..=0.22).contains(&deviation),
            "{name}: head {deviation}"
        );
        // Its efficiency and shaft power too, as the user is told them: what
        // is shown is this flow's, not the measured one's. An impeller
        // without a shroud is told apart.
        if !efficiency_measured.is_finite() {
            continue;
        }
        let points = 100.0 * p.best.efficiency - efficiency_measured;
        // Pump F's throat is a third of a suiting one, and not given here.
        let most = if name == "F" { 26.0 } else { 9.0 };
        assert!(
            (-13.0..=most).contains(&points),
            "{name}: efficiency {points}"
        );
        let useful = known.pump.liquid.density * mitcad_pump::GRAVITY * flow_measured / 3600.0;
        let measured_power = useful * known.measured[1] / (efficiency_measured / 100.0);
        let power = p.best.shaft_power / measured_power - 1.0;
        assert!((-0.34..=0.28).contains(&power), "{name}: power {power}");
    }
}

#[test]
fn the_curves_shape_around_the_measured_best_flow() {
    // Pumps H, I and B by share of the best flow: head and efficiency over
    // the best point's, as measured.
    let shapes: [(&str, &[[f64; 3]]); 3] = [
        (
            "B",
            &[[0.5, 1.27, 0.82], [0.72, 1.18, 0.94], [1.25, 0.86, 0.96]],
        ),
        (
            "H",
            &[
                [0.543, 1.203, 0.861],
                [0.678, 1.179, 0.938],
                [1.228, 0.845, 0.958],
            ],
        ),
        (
            "I",
            &[
                [0.584, 1.171, 0.884],
                [0.742, 1.129, 0.95],
                [0.899, 1.06, 0.989],
            ],
        ),
    ];
    for known in pumps() {
        let Some((name, points)) = shapes.iter().find(|(n, _)| *n == known.name) else {
            continue;
        };
        let (casing, best) = in_a_suiting_casing(&known.pump, known.measured[0] / 3600.0);
        for [share, head, efficiency] in points.iter().copied() {
            let p = curve::at_share(&known.pump, &casing, &best, share).expect("a point");
            within(name, "head's shape", p.head / best.head, head, 0.07);
            within(
                name,
                "efficiency's shape",
                p.efficiency / best.efficiency,
                efficiency,
                0.07,
            );
        }
    }
}

#[test]
fn the_suction_head_range_holds_the_measured_values() {
    // Pump C's 3 % head drop at three flows (its figure 3).
    let known = pumps().into_iter().find(|p| p.name == "C").expect("pump C");
    let leakage = solve(&known.pump, &Control::none())
        .expect("a pump")
        .best
        .leakage;
    for (flow, measured) in [(45.0, 2.25), (59.0, 2.70), (92.0, 3.50)] {
        let range = suction::needed(&known.pump, flow / 3600.0 + leakage);
        assert!(
            range.low < measured && measured < range.high,
            "{flow} m³/h: {range:?}"
        );
    }
}

/// Blades that begin outside the suction opening meet the liquid with their
/// own speed there, not the opening's edge's: λc c₁²/2g + λw w₁²/2g with c₁
/// and w₁ at the blades' inlet (Gülich, Centrifugal Pumps), by hand for blades
/// from 66 mm, 11 mm wide, behind an opening of 60 mm at 2900 rpm: 10.02 m/s
/// and 2.43 m/s at 19.95 m³/h, 0.87 to 1.96 m.
#[test]
fn the_suction_head_counts_where_the_blades_begin() {
    let pump = known(
        6,
        [66.0, 11.0, 20.0, 3.0],
        [170.0, 6.0, 28.0, 3.0],
        2900.0,
        [60.0, 0.0],
        0.05,
    );
    let range = suction::needed(&pump, 19.95 / 3600.0);
    within("narrow", "lowest", range.low, 0.873, 2e-3);
    within("narrow", "highest", range.high, 1.958, 2e-3);
    // An edge that leans outward to 70 mm at the shroud meets it faster yet:
    // 10.63 m/s.
    let mut leaning = pump;
    leaning.impeller.blade_start = Some(0.07);
    let range = suction::needed(&leaning, 19.95 / 3600.0);
    within("leaning", "highest", range.high, 2.149, 2e-3);
}

/// The three pumps whose throat is known, solved with it as a user gives it:
/// flow, head and efficiency of the best point against the measured one.
/// Pump F's throat, a third of a suiting one, is a circle of 15 mm.
#[test]
fn the_best_point_with_the_real_throat_is_near_the_measured_one() {
    let with = |mut pump: Pump, throat: f64| {
        pump.casing = Some(Casing::around(&pump.impeller, throat));
        pump
    };
    let f = pumps().into_iter().find(|p| p.name == "F").expect("pump F");
    // The computed values are a second calculation's.
    let cases = [
        (
            "A",
            with(pump_a(1.0, 1000.0), 6.42e-4),
            [32.8, 51.96, 47.8],
            [36.47, 48.72, 51.95],
        ),
        (
            "D, 6 blades",
            with(kaiserslautern(6), 11.65e-4),
            [29.5, 14.0, 75.5],
            [27.33, 13.37, 70.62],
        ),
        (
            "F",
            with(f.pump, 1.77e-4),
            f.measured,
            [10.43, 32.88, 41.09],
        ),
    ];
    for (name, pump, [flow, head, efficiency], computed) in cases {
        let p = solve(&pump, &Control::none()).expect("a pump");
        let shown = [3600.0 * p.best.flow, p.best.head, 100.0 * p.best.efficiency];
        within(name, "flow", shown[0], flow, 0.2 * flow);
        within(name, "head", shown[1], head, 0.1 * head);
        within(name, "efficiency", shown[2], efficiency, 6.0);
        for (what, (got, want)) in ["flow", "head", "efficiency"]
            .into_iter()
            .zip(shown.into_iter().zip(computed))
        {
            within(name, what, got, want, 5e-3 * want);
        }
    }
}

/// "The best flow is where the efficiency is highest": with a throat from a
/// tenth to three times a suiting one no other flow does better.
#[test]
fn no_other_flow_is_more_efficient_than_the_best_one() {
    for known in pumps() {
        let (own, _) = design_flow::find(&known.pump).expect("a flow");
        for share in [0.1, 0.35, 0.7, 1.5, 3.0] {
            let casing = Casing::around(&known.pump.impeller, share * own.suiting_throat);
            let given = Pump {
                casing: Some(casing),
                ..known.pump
            };
            let (best, _) = design_flow::find(&given).expect("a flow");
            let efficiency =
                |flow: f64| at_flow(&given, &casing, flow).map_or(0.0, |b| b.efficiency);
            let top = efficiency(best.flow);
            for other in [0.5, 0.8, 0.95, 1.05, 1.2, 1.5] {
                assert!(
                    efficiency(other * best.flow) < top,
                    "{}, throat {share}: {other}",
                    known.name
                );
            }
        }
    }
}

#[test]
fn a_known_throat_moves_the_best_flow_the_right_way() {
    // Pump A's and D's volutes are larger than a suiting one, F's is a third
    // of it: each best flow comes closer to the measured one.
    let around = |pump: &Pump, throat: f64| Some(Casing::around(&pump.impeller, throat));
    let mut a = pump_a(1.0, 1000.0);
    a.casing = None;
    let mut cases = vec![(a, 6.42e-4, 32.8), (kaiserslautern(6), 11.65e-4, 29.5)];
    let f = pumps().into_iter().find(|p| p.name == "F").expect("pump F");
    cases.push((f.pump, 1.77e-4, 11.5));
    for (pump, throat, measured) in cases {
        let (without, _) = design_flow::find(&pump).expect("a flow");
        let given = Pump {
            casing: around(&pump, throat),
            ..pump
        };
        let (with, _) = design_flow::find(&given).expect("a flow");
        let off = |flow: f64| (3600.0 * flow / measured).ln().abs();
        assert!(
            off(with.flow) < 0.75 * off(without.flow) + 0.05,
            "{measured}"
        );
    }
}
