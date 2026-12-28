// SPDX-License-Identifier: MIT
//! The sections of a wing of three panels, against points that
//! tools/wing-sections-reference.py computes from the definition.

use mitcad_vec3::{distance, sub};
use mitcad_wing::{Side, TipSpec, Wing, measure};

use super::support::{away, prism, reference, wing};

/// The script's rows for a place along z: x and y of the upper and of the
/// lower surface at 5, 30 and 70 % of the mean line.
const SECTIONS: [(f64, [[f64; 4]; 3]); 7] = [
    (
        0.0,
        [
            [-60.612164, 16.811158, -59.216580, -9.812432],
            [15.410248, 27.603450, 14.964096, -17.407288],
            [136.011505, 13.493510, 134.138113, -13.921857],
        ],
    ),
    (
        200.0,
        [
            [-56.510878, 21.520879, -55.329284, -1.020427],
            [14.363565, 30.796909, 13.985823, -7.312183],
            [126.862891, 18.390098, 125.276753, -4.821580],
        ],
    ),
    (
        400.0,
        [
            [-52.409592, 26.230600, -51.441987, 7.771578],
            [13.316882, 33.990367, 13.007550, 2.782922],
            [117.714277, 23.286685, 116.415392, 4.278697],
        ],
    ),
    (
        575.0,
        [
            [-15.646028, 38.724446, -14.587885, 23.594745],
            [42.334176, 46.193284, 42.527292, 20.586645],
            [134.798367, 38.728236, 134.004971, 23.115713],
        ],
    ),
    (
        750.0,
        [
            [21.198025, 51.428766, 22.230862, 39.624914],
            [71.464449, 58.339093, 71.964437, 38.339587],
            [151.917881, 53.692462, 151.511006, 41.486219],
        ],
    ),
    (
        900.0,
        [
            [97.348400, 81.157056, 97.971990, 71.114344],
            [139.849303, 86.647744, 140.405325, 69.653268],
            [208.091367, 84.464401, 208.146000, 74.084911],
        ],
    ),
    (
        1000.0,
        [
            [148.154562, 101.122146, 148.464704, 92.240845],
            [185.524967, 105.487815, 186.048611, 90.492638],
            [245.590403, 104.661290, 245.910074, 95.507103],
        ],
    ),
];

#[test]
fn a_wing_of_three_panels_has_the_computed_sections() {
    let wing = wing(reference(), TipSpec::Flat);
    assert!((wing.half_span() - 1000.0).abs() < 1e-9);
    assert_eq!(wing.half_span(), wing.overall_half_span());
    for (z, rows) in SECTIONS {
        let section = wing.section(z).unwrap();
        for [ux, uy, lx, ly] in rows {
            for (curve, p) in [(&section.upper, [ux, uy]), (&section.lower, [lx, ly])] {
                let far = away(curve, p);
                assert!(far < 0.001, "{z}: {p:?} is {far} mm away");
            }
        }
    }
    // Trapezoids of 280, 230 and 175 mm in the middle.
    let area = 280.0 * 400.0 + 230.0 * 350.0 + 175.0 * 250.0;
    assert!((wing.planform_area() - area).abs() < 1e-6);
    // 10 % of 150 mm: NACA 0010's greatest thickness is 0.100 029 of it.
    let thickness = wing.thickness(1000.0).unwrap();
    assert!((thickness - 2.0 * 7.502_159).abs() < 0.001, "{thickness}");
}

#[test]
fn panels_meet_in_one_section() {
    let wing = wing(reference(), TipSpec::Flat);
    let names: Vec<(u32, &str, f64, f64)> = wing
        .panels()
        .iter()
        .map(|p| (p.number, p.name.as_str(), p.start, p.end))
        .collect();
    assert_eq!(
        names,
        [
            (1, "Inner", 0.0, 400.0),
            (2, "Middle", 400.0, 750.0),
            (3, "Outer", 750.0, 1000.0)
        ]
    );
    let at = [-5.0, 0.0, 400.0, 400.001, 750.0, 999.0, 1100.0].map(|z| wing.panel_at(z));
    assert_eq!(at, [0, 0, 0, 1, 1, 2, 2]);
    for (inner, z) in [(0, 400.0), (1, 750.0)] {
        for side in [Side::Upper, Side::Lower] {
            for u in [0.0, 0.1, 0.55, 1.0] {
                let [a, b] = [inner, inner + 1].map(|p| wing.surface(p, side, u, z).at);
                assert!(distance(a, b) < 1e-9, "{z} {u}: {a:?} {b:?}");
            }
        }
    }
}

/// The derivatives against differences, on a twisted panel and past both of
/// its ends, where the surface goes on along straight lines.
#[test]
fn a_surface_has_its_derivatives_and_goes_on_straight() {
    let wing = wing(reference(), TipSpec::Flat);
    let step = 1e-4;
    for z in [380.0, 420.0, 600.0, 749.0, 800.0] {
        for (side, u) in [(Side::Upper, 0.3), (Side::Lower, 0.8)] {
            let point = |u: f64, z: f64| wing.surface(1, side, u, z).at;
            let made = wing.surface(1, side, u, z);
            assert!((made.at[2] - z).abs() < 1e-9);
            let dz = sub(point(u, z + step), point(u, z - step)).map(|v| v / (2.0 * step));
            let du = sub(point(u + step, z), point(u - step, z)).map(|v| v / (2.0 * step));
            assert!(distance(made.dz, dz) < 1e-6, "{z}: {:?} {dz:?}", made.dz);
            assert!(distance(made.du, du) < 1e-3, "{z}: {:?} {du:?}", made.du);
        }
    }
    for (from, to) in [(400.0, 340.0), (750.0, 830.0)] {
        let edge = wing.surface(1, Side::Upper, 0.4, from);
        let past = wing.surface(1, Side::Upper, 0.4, to);
        let straight = [0, 1, 2].map(|k| edge.at[k] + (to - from) * edge.dz[k]);
        assert!(distance(past.at, straight) < 1e-9);
        assert!(distance(past.dz, edge.dz) < 1e-12);
    }
    // Inside it is the section.
    let section = wing.section(600.0).unwrap();
    let on = wing.surface(1, Side::Lower, 0.8, 600.0).at;
    assert!(
        distance(on, {
            let [x, y] = section.lower.point(0.8);
            [x, y, 600.0]
        }) < 1e-9
    );
}

/// Sweep given for another line than the quarter chord: that line has it.
#[test]
fn the_sweep_is_that_of_its_own_line() {
    for ratio in [0.0, 0.4, 1.0] {
        let mut spec = reference();
        for panel in &mut spec.panels {
            panel.sweep_reference_ratio = ratio;
        }
        // Without incidence the chords lie along x.
        spec.root.incidence = 0.0;
        for panel in &mut spec.panels {
            panel.outer.incidence = 0.0;
        }
        let wing = Wing::new(&spec).unwrap();
        for (panel, span) in spec.panels.iter().zip(wing.panels()) {
            let [a, b] = [span.start, span.end].map(|z| wing.at(z, ratio).chord_line);
            let slope = (b[0] - a[0]) / (b[2] - a[2]);
            assert!(
                (slope - panel.sweep.tan()).abs() < 1e-12,
                "{ratio}: {slope}"
            );
        }
    }
}

/// The points at a share of the chord, on the root: 2415 on 300 mm at 2
/// degrees. Its mean line at 30 % is `0.02 / 0.16 (0.8 0.3 - 0.09)` high.
#[test]
fn a_share_of_the_chord_has_its_points() {
    let wing = wing(reference(), TipSpec::Flat);
    let (sin, cos) = 2f64.to_radians().sin_cos();
    // Back into the chord's own directions, from the leading edge.
    let local = |p: [f64; 3]| {
        let d = [p[0] + 75.0 * cos, p[1] - 75.0 * sin];
        [cos * d[0] - sin * d[1], sin * d[0] + cos * d[1]]
    };
    let points = wing.at(0.0, 0.3);
    let [x, y] = local(points.chord_line);
    assert!((x - 90.0).abs() < 1e-9 && y.abs() < 1e-9, "{x} {y}");
    let [x, y] = local(points.camber);
    let camber = 300.0 * 0.02 / 0.16 * 0.15;
    assert!((x - 90.0).abs() < 1e-6, "{x}");
    assert!((y - camber).abs() < 0.001, "{y}");
    let (up, low) = (local(points.upper), local(points.lower));
    assert!((up[0] - 90.0).abs() < 1e-6 && (low[0] - 90.0).abs() < 1e-6);
    assert!(up[1] > camber + 22.0 && low[1] < camber - 22.0);
    // The ends of the chord.
    let section = wing.section(500.0).unwrap();
    let (nose, tail) = (wing.at(500.0, 0.0), wing.at(500.0, 1.0));
    for (point, wanted) in [
        (nose.upper, section.leading_edge),
        (nose.camber, section.leading_edge),
        (nose.chord_line, section.leading_edge),
        (tail.chord_line, section.chord_end),
        (tail.camber, section.chord_end),
    ] {
        assert!(distance(point, [wanted[0], wanted[1], 500.0]) < 1e-6);
    }
}

#[test]
fn a_prism_has_its_section_everywhere() {
    let wing = wing(prism(), TipSpec::Flat);
    let area = measure::area(&wing.section(50.0).unwrap());
    let exact = 1e4 * super::support::four_digit_area(0.12);
    assert!((area - exact).abs() < 0.04, "{area} {exact}");
    assert_eq!(wing.section(0.0), wing.section(100.0));
}
