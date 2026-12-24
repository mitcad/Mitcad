// SPDX-License-Identifier: MIT
//! A measured wing with its own measured section: Ostowari and Naik,
//! "Post-Stall Wind Tunnel Data for NACA 44XX Series Airfoil Sections",
//! SERI/STR-217-2559 (1985), NACA 4415 at a Reynolds number of 250,000,
//! figure A.36: read off the chart, about 0.02 in lift and 0.5°.

use mitcad_aero::{Aircraft, Control, Division, Model, Role, Surface};
use mitcad_airfoil::table::{Row, polar};

use crate::common::{sea_level, station};

/// The section: degrees and lift. Its drag and moment were not read; the
/// ones here only fill the table.
const SECTION: [(f64, f64); 15] = [
    (-10.0, -0.43),
    (-8.0, -0.41),
    (-6.0, -0.34),
    (-4.0, -0.16),
    (-2.0, 0.05),
    (0.0, 0.22),
    (2.5, 0.43),
    (5.0, 0.67),
    (7.0, 0.85),
    (9.0, 1.03),
    (11.5, 1.18),
    (13.5, 1.32),
    (15.5, 1.40),
    (17.5, 1.43),
    (19.5, 1.43),
];

fn wing(aspect: f64, strips: usize) -> Model {
    let rows: Vec<Row> = SECTION
        .iter()
        .map(|&(degrees, cl)| Row {
            degrees,
            cl,
            cd: 0.012 + 0.012 * cl * cl,
            cm: -0.09,
        })
        .collect();
    let section = polar(&[(250_000.0, rows)], aspect).expect("section data");
    let aircraft = Aircraft {
        surfaces: vec![Surface {
            name: "Wing".to_owned(),
            role: Role::Wing,
            stations: vec![
                station(0.0, 0.0, 0.0, 0.3),
                station(0.0, 0.15 * aspect, 0.0, 0.3),
            ],
            mirrored: true,
        }],
        controls: Vec::new(),
        sections: vec![Box::new(section)],
        fuselage: None,
        mass: None,
        extra_drag_area: 0.0,
        air: sea_level(),
    };
    Model::divided(
        aircraft,
        &|_| Division { strips, panels: 4 },
        &Control::none(),
    )
    .expect("a model")
}

/// Aspect ratio 12: highest lift 1.39 measured, slope 0.081 per degree.
/// The same at 20, 40 and 80 strips, without a saw-tooth, in few steps.
#[test]
fn the_wing_of_aspect_ratio_12_stalls_as_measured() {
    let speed = 250_000.0 * sea_level().viscosity / (sea_level().density * 0.3);
    let mut found = Vec::new();
    for strips in [20, 40, 80] {
        let rows = wing(12.0, strips)
            .angles(speed, &Control::none())
            .expect("curves");
        let highest = rows.iter().map(|r| r.lift).fold(0.0, f64::max);
        let at = |degrees: f64| {
            rows.iter()
                .find(|r| (r.angle - degrees).abs() < 0.01)
                .expect("a row")
                .lift
        };
        let slope = (at(8.0) - at(0.0)) / 8.0;
        println!("{strips} strips: highest lift {highest:.3}/1.39, slope {slope:.4}/0.081");
        // Two rows after the highest lift: the curve went past it.
        let last = rows.last().expect("a row");
        assert!(
            last.lift < highest,
            "the curve ends before the highest lift"
        );
        assert!((highest / 1.39 - 1.0).abs() < 0.05, "{highest}");
        assert!((slope / 0.081 - 1.0).abs() < 0.10, "{slope}");
        found.push(highest);
    }
    assert!((found[0] - found[2]).abs() < 0.01 && (found[1] - found[2]).abs() < 0.01);
}

/// Aspect ratio 6 stalls earlier in the measurements (1.18) than the method
/// says: a comparison, not a target. The deviation that is written down.
#[test]
fn the_wing_of_aspect_ratio_6_keeps_its_deviation() {
    let speed = 250_000.0 * sea_level().viscosity / (sea_level().density * 0.3);
    let rows = wing(6.0, 40)
        .angles(speed, &Control::none())
        .expect("curves");
    let highest = rows.iter().map(|r| r.lift).fold(0.0, f64::max);
    println!("highest lift {highest:.3}/1.18");
    assert!((1.25..1.36).contains(&highest), "{highest}");
}

/// Past the highest lift the loads along the span stay smooth and Newton's
/// method short.
#[test]
fn past_stall_the_loads_have_no_saw_tooth() {
    let speed = 250_000.0 * sea_level().viscosity / (sea_level().density * 0.3);
    for strips in [20, 40, 80] {
        let model = wing(12.0, strips);
        let mut turn: Option<Vec<f64>> = None;
        for degrees in 0..=24 {
            let state = model
                .straight(
                    speed,
                    f64::from(degrees).to_radians(),
                    &[],
                    turn.as_deref(),
                    &Control::none(),
                )
                .expect("a settled wing");
            let lifts: Vec<f64> = state.strips.iter().map(|s| s.lift).collect();
            let inner = &lifts[3..lifts.len() - 3];
            let turns = inner
                .windows(3)
                .filter(|w| (w[1] - w[0]) * (w[2] - w[1]) < 0.0 && (w[1] - w[0]).abs() > 1e-3)
                .count();
            assert!(turns <= 5, "{strips} strips at {degrees}°: {turns} turns");
            turn = Some(state.turn);
        }
    }
}
