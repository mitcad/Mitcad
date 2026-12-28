// SPDX-License-Identifier: MIT
//! Sections from coordinate files (mitcad#6186): the two layouts, the fit,
//! the trailing edges, matching with a generated profile, what is refused,
//! what is stored, and the replacement of a profile. The files are made
//! here from the four-digit evaluator; no coordinate file of a database is
//! committed.

use std::f64::consts::FRAC_PI_2;
use std::fmt::Write as _;

use mitcad_model_base::notice::user_text_leaks;

use super::file_fit::TOLERANCES;
use super::*;
use crate::expr::Unit;
use crate::geometry::{Curve2, Nurbs, P2, dist};
use crate::ids::FeatureUid;
use crate::parameters::{ParamId, Parameters};
use crate::point_file::{self, AirfoilLayout, PointOptions};
use crate::values::{ModelError, ValueInput};

const OWNER: FeatureUid = FeatureUid(1);
const SHARP: UnitTrailingEdge = UnitTrailingEdge::Thick(0.0);
const DEFINED: UnitTrailingEdge = UnitTrailingEdge::AsDefined;

fn naca(code: &str) -> AirfoilProfile<f64> {
    AirfoilProfile::from_designation(code).unwrap()
}

/// `count` points of a surface of a four-digit profile from the leading
/// edge to the trailing edge, closer together at both.
fn surface(code: &str, edge: UnitTrailingEdge, side: Side, count: usize) -> Vec<P2> {
    let surfaces = naca(code).surfaces(edge).unwrap();
    (0..count)
        .map(|k| {
            let s = (FRAC_PI_2 * k as f64 / (count - 1) as f64).sin();
            surfaces.at(side, s).at
        })
        .collect()
}

fn lines(points: &[P2], decimals: usize) -> String {
    let mut text = String::new();
    for [x, y] in points {
        writeln!(text, " {x:.decimals$}  {y:.decimals$}").unwrap();
    }
    text
}

/// A Selig file of `count` points a surface.
fn selig(code: &str, edge: UnitTrailingEdge, count: usize, decimals: usize) -> String {
    let mut points = surface(code, edge, Side::Upper, count);
    points.reverse();
    points.extend_from_slice(&surface(code, edge, Side::Lower, count)[1..]);
    format!("SYNTHETIC SECTION\n{}", lines(&points, decimals))
}

/// A Lednicer file with its own number of points on each surface.
fn lednicer(code: &str, upper: usize, lower: usize, decimals: usize) -> String {
    format!(
        "SYNTHETIC SECTION\n {upper}.  {lower}.\n\n{}\n{}",
        lines(&surface(code, DEFINED, Side::Upper, upper), decimals),
        lines(&surface(code, DEFINED, Side::Lower, lower), decimals)
    )
}

fn read(text: &str) -> FileSection {
    FileSection::read(text).unwrap().section
}

fn unit(section: &FileSection, edge: UnitTrailingEdge) -> UnitSection {
    UnitSection::new(&AirfoilProfile::File(section.clone()), edge).unwrap()
}

/// The farthest of `points` from the outline of `section`.
fn farthest(section: &UnitSection, points: impl IntoIterator<Item = P2>) -> f64 {
    let curves = [&section.upper, &section.lower].map(|c| Curve2::Nurbs(c.clone()));
    points
        .into_iter()
        .map(|p| {
            curves
                .iter()
                .map(|c| c.closest(p).1)
                .fold(f64::INFINITY, f64::min)
        })
        .fold(0.0, f64::max)
}

fn along(curve: &Nurbs) -> impl Iterator<Item = P2> + '_ {
    (0..=60).map(|i| curve.point(f64::from(i) / 60.0))
}

#[test]
fn both_layouts_give_the_measured_shape() {
    let from_selig = FileSection::read(&selig("2412", DEFINED, 81, 6)).unwrap();
    let from_lednicer = FileSection::read(&lednicer("2412", 61, 45, 6)).unwrap();
    assert_eq!(from_selig.layout, AirfoilLayout::Selig);
    assert_eq!(from_lednicer.layout, AirfoilLayout::Lednicer);
    assert_eq!(from_selig.section.points(), 161);
    assert_eq!(from_lednicer.section.points(), 105);
    // Six decimals reach the closest tolerance, and two files of one shape
    // are apart by no more than both.
    let [a, b] = [&from_selig, &from_lednicer].map(|r| {
        assert!(r.section.deviation() <= TOLERANCES[0]);
        unit(&r.section, DEFINED)
    });
    let apart = farthest(&a, along(&b.upper).chain(along(&b.lower)));
    assert!(apart <= 2.0 * TOLERANCES[0], "{apart}");
    // And from the shape the points were taken from, whose upper surface
    // ends a little behind the chord's end.
    let exact = naca("2412").surfaces(DEFINED).unwrap();
    let scale = 1.0 / exact.at(Side::Upper, 1.0).at[0];
    let points = Side::BOTH.into_iter().flat_map(|side| {
        (0..=60).map({
            let exact = &exact;
            move |i| exact.at(side, f64::from(i) / 60.0).at.map(|v| v * scale)
        })
    });
    let away = farthest(&a, points);
    assert!(away <= 2.0 * TOLERANCES[0], "{away}");
}

#[test]
fn the_same_points_in_both_layouts_are_one_section() {
    let from_selig = read(&selig("2412", DEFINED, 41, 5));
    let from_lednicer = read(&lednicer("2412", 41, 41, 5));
    assert_eq!(from_selig, from_lednicer);
    // The lower surface first is the same shape too; commas are read.
    let mut points = surface("2412", DEFINED, Side::Lower, 41);
    points.reverse();
    points.extend_from_slice(&surface("2412", DEFINED, Side::Upper, 41)[1..]);
    let csv = lines(&points, 5).trim().replace("  ", ",");
    let turned = read(&format!("SYNTHETIC SECTION\n{csv}"));
    let (a, b) = (unit(&from_selig, DEFINED), unit(&turned, DEFINED));
    for (a, b) in [(&a.upper, &b.upper), (&a.lower, &b.lower)] {
        for (p, q) in along(a).zip(along(b)) {
            assert!(dist(p, q) < 1e-7, "{p:?} {q:?}");
        }
    }
}

#[test]
fn the_points_are_as_near_as_the_file_is_exact() {
    for (decimals, tolerance) in [(3, 1.1e-3), (4, 1.1e-4), (5, 1.1e-5), (6, 1e-5)] {
        let made = read(&selig("4415", SHARP, 31, decimals));
        assert!(
            made.deviation() <= tolerance,
            "{decimals}: {}",
            made.deviation()
        );
    }
    // Points that scatter by a ten-thousandth of the chord are smoothed.
    let mut points = surface("2412", DEFINED, Side::Upper, 101);
    points.reverse();
    points.extend_from_slice(&surface("2412", DEFINED, Side::Lower, 101)[1..]);
    let scattered = |by: f64| {
        let mut points = points.clone();
        for (i, p) in points.iter_mut().enumerate() {
            if ![0, 100, 200].contains(&i) {
                p[1] += if i % 2 == 0 { by } else { -by };
            }
        }
        FileSection::read(&lines(&points, 6))
    };
    let deviation = scattered(1e-4).unwrap().section.deviation();
    assert!(deviation > TOLERANCES[1] && deviation <= TOLERANCES[2]);
    refused(scattered(5e-4), "no smooth curve follows the points");
}

#[test]
fn the_curves_are_made_as_a_generated_profiles_are() {
    let made = read(&selig("2412", DEFINED, 61, 6));
    let curves = unit(&made, DEFINED);
    // The stored curves themselves, not an approximation of them.
    assert!(curves.deviation < 1e-12, "{}", curves.deviation);
    assert_eq!(curves.upper.knots, curves.lower.knots);
    assert_eq!(curves.upper.control[0], [0.0, 0.0]);
    assert_eq!(curves.lower.control[0], [0.0, 0.0]);
    // One tangent at the nose, the upper surface leaving it upwards.
    let ([_, up, bend_up], [_, low, bend_low]) = (curves.upper.eval(0.0), curves.lower.eval(0.0));
    assert!(up[1] > 0.0 && dist(up, [-low[0], -low[1]]) < 1e-9 * up[1]);
    // And one curvature.
    let size = dist(bend_up, [0.0; 2]);
    assert!(
        dist(bend_up, bend_low) < 1e-6 * size,
        "{bend_up:?} {bend_low:?}"
    );
    assert!(curves.upper.point(0.5)[1] > curves.lower.point(0.5)[1]);

    let placed = placed(&made, TrailingEdge::Standard, 300.0);
    let names: Vec<&str> = placed.outline().iter().map(|(e, _)| e.name()).collect();
    assert_eq!(names, ["lower", "trailing_edge", "upper"]);
    assert!(dist(placed.chord_end, [300.0, 0.0]) < 1e-9);
}

fn placed(section: &FileSection, edge: TrailingEdge<f64>, chord: f64) -> AirfoilSection {
    AirfoilSection::new(&AirfoilDef {
        profile: AirfoilProfile::File(section.clone()),
        trailing_edge: edge,
        placement: Placement {
            chord,
            incidence_angle: 0.0,
            pivot_ratio: 0.0,
            x: 0.0,
            y: 0.0,
        },
    })
    .unwrap()
}

#[test]
fn a_file_matches_a_generated_profile_on_one_knot_vector() {
    let file = AirfoilProfile::File(read(&selig("4415", DEFINED, 81, 6)));
    let generated = naca("0012");
    for edge in [DEFINED, SHARP, UnitTrailingEdge::Thick(0.004)] {
        let pair = UnitSection::matched(&[(&file, edge), (&generated, edge)]).unwrap();
        for section in &pair {
            assert_eq!(section.upper.knots, pair[0].upper.knots);
            assert_eq!(section.lower.knots, pair[0].upper.knots);
            assert!(section.deviation <= FIT_TOLERANCE);
        }
        assert_eq!(pair[0].is_sharp(), pair[1].is_sharp());
        // Equal parameters are about the same station on both.
        for i in 0..=20 {
            let s = f64::from(i) / 20.0;
            let [a, b] = [0, 1].map(|k: usize| pair[k].upper.point(s)[0]);
            assert!((a - b).abs() < 0.02, "{s}: {a} {b}");
        }
        assert!(pair[0].between(&pair[1], 0.5).is_ok());
    }
}

#[test]
fn every_trailing_edge_suits_a_file() {
    let finite = read(&selig("2412", DEFINED, 61, 6));
    let sharp = read(&selig("2412", SHARP, 61, 6));
    let gap = |made: &AirfoilSection| made.trailing_edge.map(|[a, b]| dist(a, b));

    // The file's own: 0.252 % of the chord, or none.
    let own = gap(&placed(&finite, TrailingEdge::Standard, 300.0)).unwrap();
    assert!((own - 0.756).abs() < 1e-3, "{own}");
    assert_eq!(gap(&placed(&sharp, TrailingEdge::Standard, 300.0)), None);
    for file in [&finite, &sharp] {
        assert_eq!(gap(&placed(file, TrailingEdge::Sharp, 300.0)), None);
        for chord in [300.0, 400.0] {
            let custom = TrailingEdge::Custom { thickness: 1.5 };
            let thick = gap(&placed(file, custom, chord)).unwrap();
            assert!((thick - 1.5).abs() < 1e-9, "{thick}");
        }
        // The front of the section stays: at the greatest thickness under
        // a hundredth of the change.
        let [own, changed] = [DEFINED, UnitTrailingEdge::Thick(0.01)].map(|e| unit(file, e));
        let front = (0..=10).map(|i| changed.upper.point(0.055 * f64::from(i)));
        assert!(farthest(&own, front) < 1e-4);
        let thick = UnitSection::new(
            &AirfoilProfile::File(file.clone()),
            UnitTrailingEdge::Thick(0.2),
        );
        refused(thick, "thinner than the airfoil section");
    }
}

/// Insert Points draws the same file at the same place (mitcad#2232).
#[test]
fn a_file_lies_as_insert_points_places_it() {
    let text = selig("2412", DEFINED, 61, 6);
    let options = PointOptions {
        at: [10.0, 20.0],
        chord: 200.0,
        angle: 0.1,
        pivot: 0.25,
        ..PointOptions::default()
    };
    let plan = point_file::plan(&point_file::read(&text).unwrap(), &options).unwrap();
    let made = read(&text);
    let section = AirfoilSection::new(&AirfoilDef {
        profile: AirfoilProfile::File(made.clone()),
        trailing_edge: TrailingEdge::Standard,
        placement: Placement {
            chord: 200.0,
            incidence_angle: 0.1,
            pivot_ratio: 0.25,
            x: 10.0,
            y: 20.0,
        },
    })
    .unwrap();
    assert!(dist(plan.leading_edge.unwrap(), section.leading_edge) < 1e-9);
    let curves = [&section.upper, &section.lower].map(|c| Curve2::Nurbs(c.clone()));
    for p in &plan.points {
        let away = curves
            .iter()
            .map(|c| c.closest(*p).1)
            .fold(f64::INFINITY, f64::min);
        assert!(away <= 200.0 * made.deviation() + 1e-9, "{away}");
    }
}

fn refused<T: std::fmt::Debug>(result: Result<T, String>, part: &str) {
    let error = result.unwrap_err();
    assert!(error.contains(part), "{error}");
    assert_eq!(user_text_leaks(&error), None, "{error}");
}

/// The Selig file of `points`, upper surface first.
fn file(upper: &[P2], lower: &[P2]) -> Result<FileReading, String> {
    let points: Vec<P2> = upper.iter().rev().chain(&lower[1..]).copied().collect();
    FileSection::read(&lines(&points, 5))
}

#[test]
fn files_without_a_section_are_refused_in_words() {
    let read = FileSection::read;
    refused(read(""), "the file has no points");
    refused(read("a header\nmore words\n"), "the file has no points");
    refused(
        read("0 0\n10 5\n20 0\n30 4\n40 0\n"),
        "the file is not an airfoil: its x values run from 0 to 40",
    );
    refused(
        read(&lednicer("2412", 21, 21, 5).replace(" 21.  21.", " 21.  25.")),
        "point counts do not match its lines",
    );
    let upper = surface("2412", DEFINED, Side::Upper, 21);
    let lower = surface("2412", DEFINED, Side::Lower, 21);
    refused(
        FileSection::read(&lines(&upper, 5)),
        "the file is not an airfoil: it does not run from the trailing edge",
    );
    refused(
        read(&selig("2412", DEFINED, 21, 2)),
        "fewer than 3 decimals",
    );
    refused(file(&upper, &[lower[0], lower[10], lower[20]]), "too few");

    // A surface of a Lednicer file that turns back: the reader looks at its
    // two ends only.
    let mut back = upper.clone();
    back.swap(8, 12);
    refused(
        read(&format!("21 21\n{}{}", lines(&back, 5), lines(&lower, 5))),
        "turns back",
    );
    // Surfaces that cross, a flat line, and a wedge for a nose.
    let mut crossing = lower.clone();
    crossing[14][1] = 0.3;
    refused(file(&upper, &crossing), "touches or crosses itself");
    let flat: Vec<P2> = upper.iter().map(|p| [p[0], 0.0]).collect();
    refused(file(&flat, &flat), "no thickness");
    let wedge = |sign: f64| -> Vec<P2> {
        (0..=20)
            .map(|i| f64::from(i) / 20.0)
            .map(|x| [x, sign * 0.2 * x * (1.0 - x)])
            .collect()
    };
    refused(file(&wedge(1.0), &wedge(-1.0)), "leading edge");
    // A thin round nose with points far apart is none.
    let thin = |side| surface("0004", DEFINED, side, 14);
    assert!(file(&thin(Side::Upper), &thin(Side::Lower)).is_ok());
}

#[test]
fn a_design_keeps_the_section_and_a_command_gives_the_text() {
    let text = selig("2412", DEFINED, 41, 5);
    let made = read(&text);
    assert_eq!(made.name(), Some("SYNTHETIC SECTION"));
    let stored = AirfoilProfile::<String>::File(made.clone());
    let json = serde_json::to_string(&stored).unwrap();
    assert!(json.starts_with(r#"{"type":"file","name":"SYNTHETIC SECTION","points":81,"#));
    // Read back to the last bit, without the file.
    let read_back: AirfoilProfile<String> = serde_json::from_str(&json).unwrap();
    assert_eq!(read_back, stored);
    assert_eq!(read_back.file(), Some(&made));

    let command = |value: serde_json::Value| {
        serde_json::from_value::<AirfoilProfile<ValueInput>>(value).map_err(|e| e.to_string())
    };
    let given = command(serde_json::json!({ "type": "file", "text": text })).unwrap();
    assert_eq!(given.file(), Some(&made));
    let named = serde_json::json!({ "type": "file", "text": text, "name": "Tip" });
    assert_eq!(command(named).unwrap().file().unwrap().name(), Some("Tip"));
    refused(
        command(serde_json::json!({ "type": "file", "text": "nothing" })),
        "the file has no points",
    );
    refused(
        command(serde_json::json!({ "type": "file", "text": text, "points": 3 })),
        "either the file's text or a stored section",
    );

    // A damaged section is refused when it is used, not when it is read:
    // the rest of the design opens.
    let mut value = serde_json::to_value(&stored).unwrap();
    value["upper"].as_array_mut().unwrap().pop();
    let damaged = serde_json::from_value::<AirfoilProfile<f64>>(value).unwrap();
    refused(UnitSection::new(&damaged, DEFINED), "choose the file again");
}

#[test]
fn a_file_names_no_designation() {
    // Even one that says it is a NACA airfoil, and has its shape.
    let text = selig("0012", DEFINED, 41, 6).replace("SYNTHETIC SECTION", "NACA 0012");
    let profile = AirfoilProfile::<f64>::File(read(&text));
    assert_eq!(profile.designation(), None);
    // A code replaces it as a whole: it has no values to keep.
    let params = Parameters::default();
    let applied = apply_preset(
        &params,
        None,
        Some(&profile.inputs()),
        &naca("2412"),
        Formulas::Keep,
    );
    assert_eq!(applied.profile, naca("2412").inputs());
    assert!(applied.kept.is_empty());
}

/// A generated airfoil with a named chord, and a dimension elsewhere that
/// is a quarter of it.
fn quarter_of_a_chord() -> (AirfoilDef<ParamId>, Parameters, ParamId) {
    let mut params = Parameters::default();
    let text = |value: &str| ValueInput::Name(value.to_owned());
    let made = AirfoilDef {
        profile: naca("2412").inputs(),
        trailing_edge: TrailingEdge::Custom {
            thickness: text("Edge = 1 mm"),
        },
        placement: Placement {
            chord: text("Chord = 300 mm"),
            incidence_angle: text("Incidence = 2 deg"),
            pivot_ratio: text("25 %"),
            x: ValueInput::Number(0.0),
            y: text("Chord / 10"),
        },
    }
    .resolve(&mut params, OWNER, "Sketch1", "a", None)
    .unwrap();
    let quarter = params
        .add_dimension("Chord * 0.25", Unit::MM, "", Some(FeatureUid(9)))
        .unwrap();
    (made.def, params, quarter)
}

#[test]
fn a_file_takes_a_profiles_place_and_its_parameters_stay() {
    let (old, mut params, quarter) = quarter_of_a_chord();
    let is = |params: &Parameters, value: f64| {
        let now = params.value(quarter).unwrap();
        assert!((now - value).abs() < 1e-9, "{now}, not {value}");
    };
    is(&params, 75.0);
    let text = selig("4415", DEFINED, 41, 5);
    let (made, reading) = old
        .replaced_by_file(&mut params, OWNER, "Sketch1", "a", &text)
        .unwrap();
    assert!(made.created.is_empty(), "{:?}", made.created);
    assert_eq!(made.def.placement, old.placement);
    assert_eq!(made.def.trailing_edge, old.trailing_edge);
    assert_eq!(made.def.profile.file(), Some(&reading.section));
    // The same edges as the generated section had.
    let names: Vec<&str> = made
        .section
        .outline()
        .iter()
        .map(|(e, _)| e.name())
        .collect();
    assert_eq!(names, ["lower", "trailing_edge", "upper"]);

    // The chord from 300 to 400 mm: the geometry and the dimension follow,
    // and the formula of the place.
    let chord = |params: &Parameters| {
        let section = AirfoilSection::new(&made.def.values(params).unwrap()).unwrap();
        assert!(
            (section.pivot[1] - 0.1 * dist(section.leading_edge, section.chord_end)).abs() < 1e-9
        );
        dist(section.leading_edge, section.chord_end)
    };
    assert!((chord(&params) - 300.0).abs() < 1e-9);
    params
        .set_expression(made.def.placement.chord, "400 mm")
        .unwrap();
    assert!((chord(&params) - 400.0).abs() < 1e-9);
    is(&params, 100.0);
    params.rename(made.def.placement.chord, "Root").unwrap();
    assert_eq!(params.get(quarter).unwrap().expression(), "Root * 0.25");

    // And another file in place of this one.
    let (again, _) = made
        .def
        .replaced_by_file(
            &mut params,
            OWNER,
            "Sketch1",
            "a",
            &selig("0012", SHARP, 31, 5),
        )
        .unwrap();
    assert_eq!(again.def.placement, old.placement);
    assert_ne!(again.def.profile, made.def.profile);
    is(&params, 100.0);
}

#[test]
fn a_refused_file_leaves_the_airfoil_as_it_was() {
    let (old, mut params, _) = quarter_of_a_chord();
    let (made, _) = old
        .replaced_by_file(
            &mut params,
            OWNER,
            "Sketch1",
            "a",
            &selig("4415", DEFINED, 41, 5),
        )
        .unwrap();
    // 1 mm is thicker than a section of 0.1 % on 300 mm.
    let thin = |side| -> Vec<P2> {
        surface("0012", DEFINED, side, 21)
            .into_iter()
            .map(|p| [p[0], p[1] / 120.0])
            .collect()
    };
    let mut points = thin(Side::Upper);
    points.reverse();
    points.extend_from_slice(&thin(Side::Lower)[1..]);
    for (text, part) in [
        ("no points at all".to_owned(), "the file has no points"),
        (
            lines(&points, 7),
            "the trailing edge must be thinner than the airfoil section",
        ),
    ] {
        for def in [&old, &made.def] {
            let before = params.clone();
            let error = def
                .replaced_by_file(&mut params, OWNER, "Sketch1", "a", &text)
                .unwrap_err();
            let ModelError::Invalid(error) = error else {
                panic!("{error:?}");
            };
            refused::<()>(Err(error), part);
            assert_eq!(params, before);
            assert!(AirfoilSection::new(&def.values(&params).unwrap()).is_ok());
        }
    }
}

/// The section between two profiles, which no designation names, kept as a
/// stored one (mitcad#7196): the same curves, and fitted together with the
/// profiles it is between it changes nothing of theirs.
#[test]
fn a_section_between_two_profiles_is_stored_as_it_is() {
    let ends = [naca("2415"), naca("6409")];
    let fitted = UnitSection::matched(&[(&ends[0], DEFINED), (&ends[1], DEFINED)]).unwrap();
    let blend = fitted[0].between(&fitted[1], 0.4).unwrap();
    let stored = FileSection::from_curves(Some("Blend".to_owned()), &blend).unwrap();
    assert_eq!(stored.name(), Some("Blend"));
    let text = serde_json::to_string(&stored).unwrap();
    let read: FileSection = serde_json::from_str(&text).unwrap();
    assert_eq!(read, stored);

    let middle = AirfoilProfile::File(read);
    let again =
        UnitSection::matched(&[(&ends[0], DEFINED), (&middle, DEFINED), (&ends[1], DEFINED)])
            .unwrap();
    assert_eq!([&again[0], &again[2]], [&fitted[0], &fitted[1]]);
    assert_eq!(again[1].upper.knots, blend.upper.knots);
    for (made, wanted) in [
        (&again[1].upper, &blend.upper),
        (&again[1].lower, &blend.lower),
    ] {
        for (a, b) in made.control.iter().zip(&wanted.control) {
            assert!(dist(*a, *b) < 1e-13, "{a:?} {b:?}");
        }
    }

    // A file's own section is stored without stations, as it always was.
    let own = serde_json::to_value(read_file("2412")).unwrap();
    assert!(own.get("stations").is_none(), "{own}");
    // Stations that do not go with the curves are refused.
    let mut damaged = serde_json::to_value(&stored).unwrap();
    damaged["stations"].as_array_mut().unwrap().remove(3);
    let damaged: FileSection = serde_json::from_value(damaged).unwrap();
    assert!(damaged.check().unwrap_err().contains("damaged"));
}

fn read_file(code: &str) -> FileSection {
    read(&selig(code, DEFINED, 41, 6))
}
