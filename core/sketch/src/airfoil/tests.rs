// SPDX-License-Identifier: MIT
//! The shared airfoil model (mitcad#6183): the four-digit surfaces against
//! computed and published references, the curves, the trailing edges, the
//! presets, the inputs as parameters and what is refused.

use mitcad_model_base::notice::user_text_leaks;
use mitcad_model_base::segments::sample;

use super::*;
use crate::expr::Unit;
use crate::geometry::{Curve2, Nurbs, P2, dist};
use crate::ids::FeatureUid;
use crate::parameters::{ParamId, Parameters};
use crate::values::ValueInput;

const OWNER: FeatureUid = FeatureUid(1);

/// Reference points on a chord of 1: the station x, then the upper and the
/// lower surface's x and y.
type Row = (f64, [f64; 4]);

// Computed from the definition's formulas with 50-digit arithmetic by
// `tools/airfoil-reference.py --rust 0012 2412 4415`, which shares no code
// with this module; rounded to 12 decimals. Not a published table.
const NACA_0012: [Row; 8] = [
    (0.0, [0.0, 0.0, 0.0, 0.0]),
    (0.0025, [0.0025, 0.008716684163, 0.0025, -0.008716684163]),
    (0.05, [0.05, 0.035546856826, 0.05, -0.035546856826]),
    (0.3, [0.3, 0.060017266394, 0.3, -0.060017266394]),
    (0.4, [0.4, 0.058030108476, 0.4, -0.058030108476]),
    (0.7, [0.7, 0.036639067127, 0.7, -0.036639067127]),
    (0.95, [0.95, 0.008065591333, 0.95, -0.008065591333]),
    (1.0, [1.0, 0.00126, 1.0, -0.00126]),
];
const NACA_0012_SHARP: [Row; 4] = [
    (0.05, [0.05, 0.035546848951, 0.05, -0.035546848951]),
    (0.3, [0.3, 0.060007060394, 0.3, -0.060007060394]),
    (0.95, [0.95, 0.007039313458, 0.95, -0.007039313458]),
    (1.0, [1.0, 0.0, 1.0, 0.0]),
];
const NACA_2412: [Row; 8] = [
    (0.0, [0.0, 0.0, 0.0, 0.0]),
    (
        0.0025,
        [
            0.001638025224,
            0.008923178762,
            0.003361974776,
            -0.008424741262,
        ],
    ),
    (
        0.05,
        [
            0.046901488898,
            0.040099055447,
            0.053098511102,
            -0.030724055447,
        ],
    ),
    (
        0.3,
        [
            0.298500037005,
            0.078748519785,
            0.301499962995,
            -0.041248519785,
        ],
    ),
    (0.4, [0.4, 0.078030108476, 0.4, -0.038030108476]),
    (
        0.7,
        [
            0.701220624301,
            0.051618729036,
            0.698779375699,
            -0.021618729036,
        ],
    ),
    (
        0.95,
        [
            0.950491979439,
            0.011245017082,
            0.949508020561,
            -0.004856128193,
        ],
    ),
    (
        1.0,
        [
            1.000083813953,
            0.001257209299,
            0.999916186047,
            -0.001257209299,
        ],
    ),
];
const NACA_2412_SHARP: [Row; 4] = [
    (
        0.0025,
        [
            0.001638025224,
            0.008923178761,
            0.003361974776,
            -0.008424741261,
        ],
    ),
    (
        0.3,
        [
            0.298500292076,
            0.078738316973,
            0.301499707924,
            -0.041238316973,
        ],
    ),
    (
        0.95,
        [
            0.950429379241,
            0.010220650208,
            0.949570620759,
            -0.003831761319,
        ],
    ),
    (1.0, [1.0, 0.0, 1.0, 0.0]),
];
const NACA_4415: [Row; 8] = [
    (0.0, [0.0, 0.0, 0.0, 0.0]),
    (
        0.0025,
        [
            0.000375993276,
            0.011185263785,
            0.004624006724,
            -0.010188388785,
        ],
    ),
    (
        0.05,
        [
            0.042340526284,
            0.053143421232,
            0.057659473716,
            -0.034393421232,
        ],
    ),
    (
        0.3,
        [
            0.296253600926,
            0.112427981480,
            0.303746399074,
            -0.037427981480,
        ],
    ),
    (0.4, [0.4, 0.112537635596, 0.4, -0.032537635596]),
    (
        0.7,
        [
            0.703046493115,
            0.075697396721,
            0.696953506885,
            -0.015697396721,
        ],
    ),
    (
        0.95,
        [
            0.951223141179,
            0.016396407623,
            0.948776858821,
            -0.003618629845,
        ],
    ),
    (
        1.0,
        [
            1.000208157859,
            0.001561183944,
            0.999791842141,
            -0.001561183944,
        ],
    ),
];
const NACA_4415_SHARP: [Row; 2] = [
    (
        0.95,
        [
            0.951067506870,
            0.015123036008,
            0.948932493130,
            -0.002345258231,
        ],
    ),
    (1.0, [1.0, 0.0, 1.0, 0.0]),
];

// Published output of another program: PDAS naca456 1.0, read on 2026-12-22
// at https://www.pdas.com/output/naca0012.txt and naca6412.txt ("COMBINED
// THICKNESS AND CAMBER"), six decimals.
const PDAS_0012: [Row; 5] = [
    (0.005, [0.005, 0.012213, 0.005, -0.012213]),
    (0.05, [0.05, 0.035547, 0.05, -0.035547]),
    (0.3, [0.3, 0.060017, 0.3, -0.060017]),
    (0.9, [0.9, 0.014477, 0.9, -0.014477]),
    (1.0, [1.0, 0.001260, 1.0, -0.001260]),
];
const PDAS_6412: [Row; 8] = [
    (0.0002, [-0.000519, 0.002459, 0.000919, -0.002339]),
    (0.005, [0.001531, 0.013201, 0.008469, -0.010219]),
    (0.05, [0.040975, 0.048445, 0.059025, -0.020320]),
    (0.2, [0.191489, 0.101741, 0.208511, -0.011741]),
    (0.4, [0.400000, 0.118030, 0.400000, 0.001970]),
    (0.6, [0.603036, 0.098866, 0.596965, 0.007801]),
    (0.9, [0.902380, 0.032614, 0.897620, 0.004053]),
    (1.0, [1.000247, 0.001236, 0.999753, -0.001236]),
];

fn naca(code: &str) -> AirfoilProfile<f64> {
    AirfoilProfile::from_designation(code).unwrap()
}

fn four_digit(camber: f64, position: f64, thickness: f64) -> AirfoilProfile<f64> {
    AirfoilProfile::NacaFourDigit(NacaFourDigit {
        camber_ratio: camber,
        camber_position_ratio: position,
        thickness_ratio: thickness,
    })
}

fn placement(chord: f64) -> Placement<f64> {
    Placement {
        chord,
        incidence_angle: 0.0,
        pivot_ratio: 0.0,
        x: 0.0,
        y: 0.0,
    }
}

fn section(profile: AirfoilProfile<f64>, edge: TrailingEdge<f64>, chord: f64) -> AirfoilSection {
    AirfoilSection::new(&AirfoilDef {
        profile,
        trailing_edge: edge,
        placement: placement(chord),
    })
    .unwrap()
}

/// The exact surfaces are at the rows within `within`, and the curves
/// within the documented tolerance more.
fn check_rows(code: &str, edge: UnitTrailingEdge, rows: &[Row], within: f64) {
    let profile = naca(code);
    let surfaces = profile.surfaces(edge).unwrap();
    let unit = UnitSection::new(&profile, edge).unwrap();
    for (x, [xu, yu, xl, yl]) in rows {
        for (side, curve, at) in [
            (Side::Upper, &unit.upper, [*xu, *yu]),
            (Side::Lower, &unit.lower, [*xl, *yl]),
        ] {
            let exact = surfaces.at(side, x.sqrt()).at;
            assert!(
                dist(exact, at) <= within,
                "NACA {code} {side:?} at {x}: {exact:?}, not {at:?}"
            );
            let away = Curve2::Nurbs(curve.clone()).closest(at).1;
            assert!(
                away <= FIT_TOLERANCE + within,
                "NACA {code} {side:?} at {x}: the curve is {away} away"
            );
        }
    }
}

#[test]
fn the_surfaces_are_the_definitions() {
    let sharp = UnitTrailingEdge::Thick(0.0);
    for (code, edge, rows) in [
        ("0012", UnitTrailingEdge::AsDefined, &NACA_0012[..]),
        ("0012", sharp, &NACA_0012_SHARP[..]),
        ("2412", UnitTrailingEdge::AsDefined, &NACA_2412[..]),
        ("2412", sharp, &NACA_2412_SHARP[..]),
        ("4415", UnitTrailingEdge::AsDefined, &NACA_4415[..]),
        ("4415", sharp, &NACA_4415_SHARP[..]),
    ] {
        // The rows are rounded to 12 decimals.
        check_rows(code, edge, rows, 2e-12);
    }
}

#[test]
fn the_surfaces_are_those_of_a_published_program() {
    // Six decimals on both coordinates.
    check_rows("0012", UnitTrailingEdge::AsDefined, &PDAS_0012, 1e-6);
    check_rows("6412", UnitTrailingEdge::AsDefined, &PDAS_6412, 1e-6);
}

#[test]
fn the_curves_stay_within_the_tolerance_everywhere() {
    for profile in [
        naca("0012"),
        naca("2412"),
        naca("4415"),
        four_digit(0.0235, 0.37, 0.133),
    ] {
        for edge in [
            UnitTrailingEdge::AsDefined,
            UnitTrailingEdge::Thick(0.0),
            UnitTrailingEdge::Thick(0.01),
        ] {
            let surfaces = profile.surfaces(edge).unwrap();
            let unit = UnitSection::new(&profile, edge).unwrap();
            assert!(unit.deviation <= FIT_TOLERANCE);
            for (side, curve) in [(Side::Upper, &unit.upper), (Side::Lower, &unit.lower)] {
                let curve = Curve2::Nurbs(curve.clone());
                for i in 0..=150 {
                    let s = f64::from(i) / 150.0;
                    let away = curve.closest(surfaces.at(side, s).at).1;
                    // Between the points the fit looks at.
                    assert!(
                        away <= 1.05 * FIT_TOLERANCE,
                        "{profile:?} {side:?} {s}: {away}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_curves_match_and_share_the_nose_with_its_tangent() {
    for edge in [
        TrailingEdge::Standard,
        TrailingEdge::Sharp,
        TrailingEdge::Custom { thickness: 1.5 },
    ] {
        for code in ["0012", "2412", "4415"] {
            let made = section(naca(code), edge.clone(), 300.0);
            assert_eq!(made.upper.knots, made.lower.knots);
            assert_eq!(made.upper.control[0], made.lower.control[0]);
            assert_eq!(made.upper.point(0.0), made.leading_edge);
            let [_, up, _] = made.upper.eval(0.0);
            let [_, low, _] = made.lower.eval(0.0);
            assert!(up[1] > 0.0 && dist(up, [-low[0], -low[1]]) < 1e-9 * up[1]);
            // Whole: every inner knot is single, so the curvature runs on.
            let (_, counts) = made.upper.distinct_knots();
            assert!(counts[1..counts.len() - 1].iter().all(|c| *c == 1));
        }
    }
}

/// The outline's pieces end to end, and the area they enclose.
fn closed_area(made: &AirfoilSection) -> f64 {
    let segments = made.segments();
    let mut points: Vec<P2> = Vec::new();
    for segment in &segments {
        let piece = sample(&segment.geometry, 400);
        if let Some(last) = points.last() {
            assert!(dist(*last, piece[0]) < 1e-9, "{} is apart", segment.name);
        }
        points.extend(piece);
    }
    assert!(dist(points[0], points[points.len() - 1]) < 1e-9);
    0.5 * points
        .windows(2)
        .map(|w| w[0][0] * w[1][1] - w[1][0] * w[0][1])
        .sum::<f64>()
}

#[test]
fn the_three_trailing_edges_close_the_outline() {
    let names = |made: &AirfoilSection| {
        made.segments()
            .into_iter()
            .map(|s| s.name)
            .collect::<Vec<_>>()
    };
    let gap = |made: &AirfoilSection| made.trailing_edge.map(|[a, b]| dist(a, b));

    // 0012's standard edge is 0.252 % of the chord.
    let standard = section(naca("0012"), TrailingEdge::Standard, 300.0);
    assert!((gap(&standard).unwrap() - 0.756).abs() < 1e-9);
    assert_eq!(names(&standard), ["lower", "trailing_edge", "upper"]);

    let sharp = section(naca("2412"), TrailingEdge::Sharp, 300.0);
    assert_eq!(gap(&sharp), None);
    assert_eq!(names(&sharp), ["lower", "upper"]);
    let last = sharp.upper.control.len() - 1;
    assert_eq!(sharp.upper.control[last], sharp.lower.control[last]);
    assert!(dist(sharp.chord_end, sharp.upper.control[last]) < 1e-9);

    // A custom one is as thick on any chord, camber or not.
    for chord in [300.0, 400.0] {
        let custom = section(naca("2412"), TrailingEdge::Custom { thickness: 1.5 }, chord);
        assert!((gap(&custom).unwrap() - 1.5).abs() < 1e-9);
        let [a, b] = custom.trailing_edge.unwrap();
        let middle = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
        assert!(dist(middle, custom.chord_end) < 1e-9);
        assert_eq!(names(&custom), ["lower", "trailing_edge", "upper"]);
        assert!(closed_area(&custom) > 0.0);
    }

    // The thickness's integral over the chord: 0.0822 of its square.
    let area = closed_area(&standard) / (300.0 * 300.0);
    let exact = 10.0
        * 0.12
        * (0.2969 * 2.0 / 3.0 - 0.1260 / 2.0 - 0.3516 / 3.0 + 0.2843 / 4.0 - 0.1015 / 5.0);
    assert!((area - exact).abs() < 1e-5, "{area}, not {exact}");
    assert!(closed_area(&sharp) > 0.0);
}

#[test]
fn the_placement_turns_about_the_pivot() {
    let at = |placement: &Placement<f64>, p: P2, x: f64, y: f64| {
        assert!(dist(placement.point(p), [x, y]) < 1e-9, "{p:?}");
    };
    // The pivot, the quarter chord, stays at (10, 20); a positive incidence
    // raises the leading edge.
    let turned = Placement {
        chord: 200.0,
        incidence_angle: 30f64.to_radians(),
        pivot_ratio: 0.25,
        x: 10.0,
        y: 20.0,
    };
    let (sin, cos) = (0.5, 0.75f64.sqrt());
    at(&turned, [0.25, 0.0], 10.0, 20.0);
    at(&turned, [0.0, 0.0], 10.0 - 50.0 * cos, 20.0 + 50.0 * sin);
    at(&turned, [1.0, 0.0], 10.0 + 150.0 * cos, 20.0 - 150.0 * sin);
    let made = AirfoilSection::new(&AirfoilDef {
        profile: naca("2412"),
        trailing_edge: TrailingEdge::Standard,
        placement: turned,
    })
    .unwrap();
    assert_eq!(made.pivot, [10.0, 20.0]);
    assert!(dist(made.quarter_chord, made.pivot) < 1e-9);
    // Another chord, incidence and place: the same knots.
    let plain = section(naca("2412"), TrailingEdge::Standard, 300.0);
    assert_eq!(made.upper.knots, plain.upper.knots);
}

#[test]
fn sections_are_matched_for_a_loft() {
    let (root, tip) = (naca("2412"), four_digit(0.04, 0.3, 0.15));
    let edge = UnitTrailingEdge::AsDefined;
    let units = UnitSection::matched(&[(&root, edge), (&tip, edge)]).unwrap();
    assert_eq!(units[0].upper.knots, units[1].lower.knots);
    assert!(units.iter().all(|u| u.deviation <= FIT_TOLERANCE));
    let middle = units[0].between(&units[1], 0.5).unwrap();
    for i in 0..=20 {
        let t = f64::from(i) / 20.0;
        let (a, b) = (units[0].upper.point(t), units[1].upper.point(t));
        let half = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
        assert!(dist(middle.upper.point(t), half) < 1e-12);
    }
    // Fitted apart they are not.
    let apart = UnitSection::new(&naca("0012"), edge).unwrap();
    assert!(units[0].between(&apart, 0.5).is_err());
}

#[test]
fn a_code_is_a_preset_of_the_ratios() {
    assert_eq!(naca("2412"), four_digit(0.02, 0.40, 0.12));
    assert_eq!(naca("NACA 0012"), four_digit(0.0, 0.0, 0.12));
    assert_eq!(naca(" naca4415 "), four_digit(0.04, 0.40, 0.15));
    assert_eq!(naca("0006"), four_digit(0.0, 0.0, 0.06));
    // Entered by hand the same profile is the same section.
    let made = |profile| section(profile, TrailingEdge::Standard, 300.0);
    assert_eq!(made(naca("2412")), made(four_digit(0.02, 0.4, 0.12)));

    let name = |camber, position, thickness| four_digit(camber, position, thickness).designation();
    for code in ["2412", "0012", "0006", "4415", "9999", "1101"] {
        assert_eq!(naca(code).designation(), Some(format!("NACA {code}")));
    }
    // Without camber its place says nothing.
    assert_eq!(name(0.0, 0.4, 0.12), Some("NACA 0012".to_owned()));
    // No code gives these: custom.
    assert_eq!(name(0.0235, 0.4, 0.12), None);
    assert_eq!(name(0.02, 0.45, 0.12), None);
    assert_eq!(name(0.02, 0.4, 0.125), None);
    assert_eq!(name(0.12, 0.4, 0.12), None);
}

/// What is refused says why in plain words.
fn refused<T: std::fmt::Debug>(result: Result<T, String>, part: &str) {
    let error = result.unwrap_err();
    assert!(error.contains(part), "{error}");
    assert_eq!(user_text_leaks(&error), None, "{error}");
}

#[test]
fn invalid_codes_are_refused() {
    for code in ["", "NACA", "241", "24a2", "24.2", "-412"] {
        refused(AirfoilProfile::from_designation(code), "four digits");
    }
    refused(AirfoilProfile::from_designation("2400"), "cannot be 00");
    refused(
        AirfoilProfile::from_designation("0412"),
        "symmetric airfoil",
    );
    refused(
        AirfoilProfile::from_designation("2012"),
        "symmetric airfoil",
    );
}

#[test]
fn invalid_sections_are_refused() {
    let new = |profile, trailing_edge, chord| {
        AirfoilSection::new(&AirfoilDef {
            profile,
            trailing_edge,
            placement: placement(chord),
        })
    };
    let shape = |camber, position, thickness| {
        new(
            four_digit(camber, position, thickness),
            TrailingEdge::Standard,
            300.0,
        )
    };
    // A bare 12 is no twelve percent, and says how to write it.
    refused(shape(0.0, 0.0, 12.0), "12 % or 0.12");
    refused(shape(0.0, 0.0, 0.0), "the thickness");
    refused(shape(0.0, 0.0, f64::NAN), "the thickness");
    refused(shape(-0.02, 0.4, 0.12), "the camber");
    refused(shape(2.0, 0.4, 0.12), "2 % or 0.02");
    refused(shape(0.02, 0.0, 0.12), "the camber position");
    refused(shape(0.02, 40.0, 0.12), "40 % or 0.4");
    refused(shape(0.0, f64::NAN, 0.12), "the camber position");
    // The mean line turns tighter than the section is thick.
    refused(shape(0.09, 0.1, 0.24), "crosses itself");
    refused(shape(0.02, 0.01, 0.12), "crosses itself");

    let naca_0012 = || naca("0012");
    refused(new(naca_0012(), TrailingEdge::Sharp, 0.0), "the chord");
    refused(new(naca_0012(), TrailingEdge::Sharp, -5.0), "the chord");
    for thickness in [0.0, -1.0, f64::NAN] {
        refused(
            new(naca_0012(), TrailingEdge::Custom { thickness }, 300.0),
            "greater than zero",
        );
    }
    // 36 mm is the section itself.
    refused(
        new(naca_0012(), TrailingEdge::Custom { thickness: 36.1 }, 300.0),
        "thinner than",
    );
    // 0.252 % of 0.02 mm is no edge; sharp is possible.
    refused(new(naca_0012(), TrailingEdge::Standard, 0.02), "too thin");
    assert!(new(naca_0012(), TrailingEdge::Sharp, 0.02).is_ok());
}

/// Two surfaces that cross at 28 % of the chord, as a stored section might.
struct Crossed;

impl Surfaces for Crossed {
    fn at(&self, side: Side, s: f64) -> SurfacePoint {
        let sign = if side == Side::Upper { 1.0 } else { -1.0 };
        SurfacePoint {
            at: [s * s, sign * s * (0.53 - s)],
            derivative: [2.0 * s, sign * (0.53 - 2.0 * s)],
        }
    }
}

#[test]
fn surfaces_that_cross_are_refused() {
    refused(UnitSection::fit(&[&Crossed]), "crosses itself");
}

// ---- Inputs, parameters and files ----

fn text(value: &str) -> ValueInput {
    ValueInput::Name(value.to_owned())
}

fn inputs(profile: AirfoilProfile<ValueInput>, chord: ValueInput) -> AirfoilDef<ValueInput> {
    AirfoilDef {
        profile,
        trailing_edge: TrailingEdge::Standard,
        placement: Placement {
            chord,
            incidence_angle: ValueInput::Number(0.0),
            pivot_ratio: text("25 %"),
            x: ValueInput::Number(0.0),
            y: ValueInput::Number(0.0),
        },
    }
}

fn profile_inputs(
    camber: ValueInput,
    position: ValueInput,
    thickness: ValueInput,
) -> AirfoilProfile<ValueInput> {
    AirfoilProfile::NacaFourDigit(NacaFourDigit {
        camber_ratio: camber,
        camber_position_ratio: position,
        thickness_ratio: thickness,
    })
}

/// The stored definition as the inputs of an edit that changes nothing.
fn same_inputs(def: &AirfoilDef<ParamId>, params: &Parameters) -> AirfoilDef<ValueInput> {
    def.map_params("", &mut |_, id| {
        Ok::<ValueInput, String>(ValueInput::Name(params.name(*id)))
    })
    .unwrap()
}

fn thickness_of(def: &AirfoilDef<ParamId>) -> ParamId {
    let AirfoilProfile::NacaFourDigit(naca) = &def.profile else {
        panic!("not a four-digit profile");
    };
    naca.thickness_ratio
}

#[test]
fn literals_become_parameters_with_their_units() {
    let mut params = Parameters::default();
    let made = inputs(naca("2412").inputs(), ValueInput::Number(300.0))
        .resolve(&mut params, OWNER, "Sketch1", "airfoils[a1]", None)
        .unwrap();
    // Three of the profile, five of the placement.
    let names: Vec<String> = (1..=8).map(|i| format!("d{i}")).collect();
    assert_eq!(made.created, names);
    let mut units = Vec::new();
    made.def
        .map_params("airfoils[a1]", &mut |slot, id| {
            let p = params.get(*id).unwrap();
            assert_eq!(params.owner(*id), Some(OWNER));
            units.push((slot.to_owned(), p.unit()));
            Ok::<(), String>(())
        })
        .unwrap();
    let expected = [
        ("airfoils[a1].profile.camber_ratio", Unit::NONE),
        ("airfoils[a1].profile.camber_position_ratio", Unit::NONE),
        ("airfoils[a1].profile.thickness_ratio", Unit::NONE),
        ("airfoils[a1].placement.chord", Unit::MM),
        ("airfoils[a1].placement.incidence_angle", Unit::DEG),
        ("airfoils[a1].placement.pivot_ratio", Unit::NONE),
        ("airfoils[a1].placement.x", Unit::MM),
        ("airfoils[a1].placement.y", Unit::MM),
    ]
    .map(|(slot, unit)| (slot.to_owned(), unit));
    assert_eq!(units, expected);
    let thickness = params.get(thickness_of(&made.def)).unwrap();
    assert_eq!(thickness.expression(), "0.12");
    assert_eq!(thickness.comment(), "Sketch1 thickness_ratio");
    assert_eq!(made.def.values(&params).unwrap().profile, naca("2412"));
}

#[test]
fn a_dimension_elsewhere_follows_the_chord_and_the_thickness() {
    // The ticket's case at the level of the parameters: 300 mm at 12 % is
    // 36 mm, 400 mm is 48 mm.
    let mut params = Parameters::default();
    let made = inputs(
        profile_inputs(text("2 %"), text("40 %"), text("Thick = 12 %")),
        text("RootChord = 300 mm"),
    )
    .resolve(&mut params, OWNER, "Wing1", "", None)
    .unwrap();
    let other = FeatureUid(9);
    let depth = params
        .add_dimension("RootChord * Thick", Unit::MM, "", Some(other))
        .unwrap();
    let is = |params: &Parameters, value: f64| {
        let now = params.value(depth).unwrap();
        assert!((now - value).abs() < 1e-9, "{now}, not {value}");
    };
    is(&params, 36.0);

    // An edit of the airfoil keeps its parameters and their names.
    let mut edit = same_inputs(&made.def, &params);
    edit.placement.chord = text("400 mm");
    let edited = edit
        .resolve(&mut params, OWNER, "Wing1", "", Some(&made.def))
        .unwrap();
    assert_eq!(edited.def, made.def);
    assert!(edited.created.is_empty());
    is(&params, 48.0);
    assert!((edited.section.chord_end[0] - 300.0).abs() < 1e-9);

    // A rename rewrites what refers to it; the other way round, the
    // airfoil follows a parameter of the design.
    params.rename(made.def.placement.chord, "Chord").unwrap();
    assert_eq!(params.get(depth).unwrap().expression(), "Chord * Thick");
    is(&params, 48.0);
    let span = params
        .add_dimension("1000 mm", Unit::MM, "", Some(other))
        .unwrap();
    params.rename(span, "Span").unwrap();
    let mut edit = same_inputs(&made.def, &params);
    edit.placement.chord = text("Span / 4");
    let edited = edit
        .resolve(&mut params, OWNER, "Wing1", "", Some(&made.def))
        .unwrap();
    assert_eq!(edited.def, made.def);
    assert_eq!(params.name(made.def.placement.chord), "Chord");
    is(&params, 30.0);
}

#[test]
fn a_refused_edit_leaves_the_parameters_as_they_were() {
    let mut params = Parameters::default();
    let made = inputs(
        profile_inputs(text("2 %"), text("40 %"), text("Thick = 12 %")),
        text("Chord = 300 mm"),
    )
    .resolve(&mut params, OWNER, "Sketch1", "", None)
    .unwrap();
    // The thickness by the chord: from then on the chord cannot follow it.
    let mut edit = same_inputs(&made.def, &params);
    edit.profile = profile_inputs(text("2 %"), text("40 %"), text("Chord / 2500 mm"));
    let made = edit
        .resolve(&mut params, OWNER, "Sketch1", "", Some(&made.def))
        .unwrap();
    let before = params.clone();
    for (field, value, part) in [
        ("chord", "Thick * 2500 mm", "circular reference"),
        ("chord", "Nothing * 2", "Nothing"),
        ("chord", "30 deg", "length"),
        ("chord", "-10 mm", "greater than zero"),
        ("thickness", "12 mm", "the result is a length"),
        ("thickness", "12", "12 % or 0.12"),
        (
            "thickness",
            "Thick %",
            "a percent sign follows a plain number",
        ),
        ("thickness", "0", "the thickness"),
        ("pivot", "5 mm", "the result is a length"),
    ] {
        let mut edit = same_inputs(&made.def, &params);
        match field {
            "chord" => edit.placement.chord = text(value),
            "pivot" => edit.placement.pivot_ratio = text(value),
            _ => {
                let AirfoilProfile::NacaFourDigit(naca) = &mut edit.profile else {
                    panic!("not a four-digit profile");
                };
                naca.thickness_ratio = text(value);
            }
        }
        let error = edit
            .resolve(&mut params, OWNER, "Sketch1", "", Some(&made.def))
            .unwrap_err()
            .to_string();
        assert!(error.contains(part), "{field} = {value}: {error}");
        assert_eq!(params, before, "{field} = {value}");
        assert!(made.def.values(&params).is_ok());
    }
}

/// A stored airfoil whose thickness is `thickness`, and its parameters.
fn stored(thickness: &str) -> (AirfoilDef<ParamId>, Parameters) {
    let mut params = Parameters::default();
    let shared = params
        .add_dimension("0.15", Unit::NONE, "", Some(FeatureUid(9)))
        .unwrap();
    params.rename(shared, "Shared").unwrap();
    let made = inputs(
        profile_inputs(text("Camber = 1 %"), text("0.3"), text(thickness)),
        ValueInput::Number(100.0),
    )
    .resolve(&mut params, OWNER, "Sketch1", "", None)
    .unwrap();
    (made.def, params)
}

#[test]
fn a_preset_keeps_formulas_and_says_which() {
    let preset = naca("2412");
    for (thickness, now, kept) in [
        ("0.10", 0.10, false),
        ("Shared", 0.15, true),
        ("Shared * 2 / 3", 0.10, true),
        // It gives the preset's value: nothing to say.
        ("Shared * 0.8", 0.12, false),
    ] {
        let (def, mut params) = stored(thickness);
        let current = def.profile.inputs_of(&params);
        let applied = apply_preset(
            &params,
            Some(OWNER),
            Some(&current),
            &preset,
            Formulas::Keep,
        );
        assert_eq!(applied.kept.len(), usize::from(kept), "{thickness}");
        if let Some(k) = applied.kept.first() {
            assert_eq!((k.field.as_str(), k.preset), ("thickness_ratio", 0.12));
            assert!((k.value.unwrap() - now).abs() < 1e-12);
        }
        let expression = params
            .get(thickness_of(&def))
            .unwrap()
            .expression()
            .to_owned();
        let mut edit = same_inputs(&def, &params);
        edit.profile = applied.profile;
        let made = edit
            .resolve(&mut params, OWNER, "Sketch1", "", Some(&def))
            .unwrap();
        // The same parameters, the literal ones with the preset's values
        // and their names, the formulas as they were.
        assert_eq!(made.def, def);
        assert_eq!(params.value(params.find("Camber").unwrap()), Some(0.02));
        if thickness.starts_with("Shared") {
            let p = params.get(thickness_of(&def)).unwrap();
            assert_eq!(p.expression(), expression);
        }
        // With a formula in the way it is no 2412, and never says so: it is
        // the profile with the formula's thickness.
        let values = made.def.values(&params).unwrap();
        let expected = match thickness {
            "Shared" => "NACA 2415",
            "Shared * 2 / 3" => "NACA 2410",
            _ => "NACA 2412",
        };
        assert_eq!(
            values.profile.designation().as_deref(),
            Some(expected),
            "{thickness}"
        );
    }
}

#[test]
fn a_preset_replaces_formulas_when_asked() {
    for thickness in ["Shared", "Shared * 2 / 3"] {
        let (def, mut params) = stored(thickness);
        let current = def.profile.inputs_of(&params);
        let applied = apply_preset(
            &params,
            Some(OWNER),
            Some(&current),
            &naca("2412"),
            Formulas::Replace,
        );
        assert!(applied.kept.is_empty());
        let mut edit = same_inputs(&def, &params);
        edit.profile = applied.profile;
        let made = edit
            .resolve(&mut params, OWNER, "Sketch1", "", Some(&def))
            .unwrap();
        assert_eq!(made.def.values(&params).unwrap().profile, naca("2412"));
        // The other feature's parameter stays what it was.
        assert_eq!(params.value(params.find("Shared").unwrap()), Some(0.15));
    }
}

#[test]
fn a_preset_goes_into_the_inputs_of_a_new_airfoil() {
    let params = Parameters::default();
    let apply = |current: Option<&AirfoilProfile<ValueInput>>| {
        apply_preset(&params, None, current, &naca("2412"), Formulas::Keep)
    };
    assert_eq!(apply(None).profile, naca("2412").inputs());
    // Typed but not stored yet: a name typed with a number stays, and so
    // does a formula, also one that does not evaluate yet.
    let typed = profile_inputs(text("1 %"), text("Place = 30 %"), text("Later / 2"));
    let applied = apply(Some(&typed));
    assert_eq!(
        applied.profile,
        profile_inputs(
            ValueInput::Number(0.02),
            text("Place = 0.4"),
            text("Later / 2")
        )
    );
    assert_eq!(applied.kept.len(), 1);
    assert_eq!(applied.kept[0].value, None);
}

#[test]
fn the_definition_is_saved_by_names_and_read_back() {
    let (def, params) = stored("Thick = 10 %");
    let named: AirfoilDef<String> = def
        .map_params("", &mut |_, id| Ok::<String, String>(params.name(*id)))
        .unwrap();
    let json = serde_json::to_value(&named).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "profile": {
                "type": "naca_four_digit",
                "camber_ratio": "Camber",
                "camber_position_ratio": "d1",
                "thickness_ratio": "Thick",
            },
            "placement": {
                "chord": "d2",
                "incidence_angle": "d3",
                "pivot_ratio": "d4",
                "x": "d5",
                "y": "d6",
            },
        })
    );
    let read: AirfoilDef<String> = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(read, named);

    // A command's form: numbers and texts.
    let command = |edge: serde_json::Value, field: &str| {
        serde_json::from_value::<AirfoilDef<ValueInput>>(serde_json::json!({
            "profile": {
                "type": "naca_four_digit",
                "camber_ratio": 0.02,
                "camber_position_ratio": "40 %",
                field: "Thick = 12 %",
            },
            "trailing_edge": edge,
            "placement": {
                "chord": 300, "incidence_angle": 0, "pivot_ratio": 0.25, "x": 0, "y": 0,
            },
        }))
    };
    let custom = serde_json::json!({ "type": "custom", "thickness": "1 mm" });
    let read = command(custom, "thickness_ratio").unwrap();
    assert_eq!(
        read.trailing_edge,
        TrailingEdge::Custom {
            thickness: text("1 mm")
        }
    );
    let sharp = serde_json::json!({ "type": "sharp" });
    assert!(command(sharp.clone(), "thickness_ratio").is_ok());
    assert!(command(sharp, "thickness").is_err());
}

#[test]
fn a_curve_keeps_its_control_points_when_only_the_size_changes() {
    let count = |n: &Nurbs| n.control.len();
    let small = section(naca("0012"), TrailingEdge::Standard, 30.0);
    let large = section(naca("0012"), TrailingEdge::Standard, 3000.0);
    assert_eq!(count(&small.upper), count(&large.upper));
    assert_eq!(count(&small.upper), BASE_SPANS + 3);
    assert!(large.deviation <= 3000.0 * FIT_TOLERANCE);
}
