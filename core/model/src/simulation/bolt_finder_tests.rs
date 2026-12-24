// SPDX-License-Identifier: MIT
//! Bolts found on the design without a kernel (mitcad#3355): a library
//! item's size read, the proposed preload, the pieces along a bolt's axis
//! and where its section goes, a fresh finding merged into the study's
//! bolts, and the found bolts' file form.

use serde_json::json;

use super::*;
use crate::simulation::SimulationStudy;

fn uid(text: &str) -> BodyUid {
    text.parse().expect("a body uid")
}

fn m5x20() -> BoltNominal {
    BoltNominal {
        source: BoltSource::Library,
        designation: "M5x20".to_owned(),
        diameter: 5.0,
        length: Some(20.0),
        pitch: 0.8,
    }
}

fn found(body: &str, z: f64) -> FoundBolt {
    FoundBolt {
        body: uid(body),
        occurrence: OccurrencePath::default(),
        nominal: m5x20(),
        section: AxisSpec {
            origin: [0.0, 0.0, z],
            direction: [0.0, 0.0, 1.0],
        },
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn a_library_items_size_names_its_diameter_and_length() {
    let size = fastener_size;
    assert_eq!(size("M5x20"), Some(("M5x20".to_owned(), 5.0, 20.0, None)));
    assert_eq!(
        size("ISO 4762 M5x16"),
        Some(("M5x16".to_owned(), 5.0, 16.0, None))
    );
    assert_eq!(
        size("M10x20 DIN 933"),
        Some(("M10x20".to_owned(), 10.0, 20.0, None))
    );
    assert_eq!(size("M1.6x8"), Some(("M1.6x8".to_owned(), 1.6, 8.0, None)));
    // A fine pitch between the diameter and the length.
    assert_eq!(
        size("M10x1.25x40"),
        Some(("M10x1.25x40".to_owned(), 10.0, 40.0, Some(1.25)))
    );
    // A nut's and a washer's size have no length; other words are no size.
    assert_eq!(size("ISO 4032 M5"), None);
    assert_eq!(size("M6"), None);
    assert_eq!(size("Mount x2"), None);
    assert_eq!(size("M5x"), None);
    assert_eq!(size(""), None);
}

#[test]
fn the_proposed_preload_is_seventy_percent_of_an_8_8_bolts_yield_over_its_stress_area() {
    // ISO 898-1's stress areas: M5 14.2 mm², M8 36.6 mm².
    let m5 = m5x20();
    assert!((m5.stress_area() - 14.182_548).abs() < 1e-5);
    assert_eq!(proposed_preload(&m5), 6354.0);
    let m8 = BoltNominal {
        source: BoltSource::Thread,
        designation: "M8x1.25".to_owned(),
        diameter: 8.0,
        length: None,
        pitch: 1.25,
    };
    assert!((m8.stress_area() - 36.608_543).abs() < 1e-5);
    assert_eq!(proposed_preload(&m8), 16401.0);
    // On the M8's plain 8 mm shank, 50.27 mm², the stress reads 27 % less
    // than on the 36.6 mm² of ISO 898-1.
    assert!((m8.thread_stress_ratio() - 50.265 / 36.6).abs() < 1e-3);
    // A fine thread's core is thicker: M10x1.25 61.2 mm², where the coarse
    // M10 has 58.0 (ISO 898-1).
    let fine = BoltNominal {
        source: BoltSource::Library,
        designation: "M10x1.25x40".to_owned(),
        diameter: 10.0,
        length: Some(40.0),
        pitch: 1.25,
    };
    assert!((fine.stress_area() - 61.2).abs() < 0.05);
}

#[test]
fn crossings_become_pieces_that_intersect_and_subtract() {
    // A line from -10 to 30 entering at 0.25 (0) and leaving at 0.5 (10),
    // entering at 0.75 (20) and leaving at 1 (30); a touch is left out.
    let spans = material_spans(
        &[(0.75, true), (0.25, true), (0.5, false), (1.0, false)],
        -10.0,
        30.0,
    );
    assert_eq!(spans, vec![(0.0, 10.0), (20.0, 30.0)]);
    assert!(material_spans(&[(0.5, false)], 0.0, 1.0).is_empty());
    assert_eq!(
        intersect_spans(&spans, &[(5.0, 25.0)]),
        vec![(5.0, 10.0), (20.0, 25.0)]
    );
    assert_eq!(
        subtract_spans(&[(0.0, 30.0)], &[(5.0, 10.0), (20.0, 25.0)]),
        vec![(0.0, 5.0), (10.0, 20.0), (25.0, 30.0)]
    );
    assert!(subtract_spans(&[(0.0, 1.0)], &[(-1.0, 2.0)]).is_empty());
}

#[test]
fn the_section_goes_in_the_middle_of_the_clamped_body_under_the_head() {
    // Two plates under a head at 2.5: the upper plate's middle.
    let plates = vec![vec![(-8.0, 0.0)], vec![(-16.0, -8.0)]];
    assert!(close(section_along(&plates, Some(2.5)).unwrap(), -4.0));
    // The head below: the lower plate's.
    assert!(close(section_along(&plates, Some(-18.5)).unwrap(), -12.0));
    // A stud through two nuts and a plate: the middle of all of it.
    let stud = vec![vec![(0.0, 5.0)], vec![(5.0, 15.0)], vec![(15.0, 20.0)]];
    assert!(close(section_along(&stud, None).unwrap(), 10.0));
    assert_eq!(section_along(&[], Some(1.0)), None);
}

#[test]
fn a_fresh_finding_keeps_bolts_by_hand_and_the_found_bolts_edits() {
    // A first finding: two proposed bolts, preloaded by the proposal.
    let first = merge_found_bolts(&[], vec![found("F3.b0", -4.0), found("F4.b0", -6.0)]);
    assert_eq!(first.len(), 2);
    assert_eq!(first[0].name, "Bolt1");
    assert_eq!(first[1].name, "Bolt2");
    assert!(first.iter().all(|b| b.automatic));
    assert_eq!(first[0].preload, PreloadSpec::Force { force: 6354.0 });
    assert_eq!(first[0].nominal, Some(m5x20()));
    assert_eq!(
        first[0].kind,
        BoltSpec::Body {
            body: uid("F3.b0"),
            occurrence: OccurrencePath::default(),
            section: Some(AxisSpec {
                origin: [0.0, 0.0, -4.0],
                direction: [0.0, 0.0, 1.0]
            })
        }
    );
    // The user renames, preloads and suppresses Bolt1 and adds Bolt9 on a
    // third body by hand.
    let mut edited = first.clone();
    edited[0].name = "Top".to_owned();
    edited[0].preload = PreloadSpec::Shortening { shortening: 0.02 };
    edited[0].suppressed = true;
    let by_hand = StudyBolt {
        name: "Bolt9".to_owned(),
        kind: BoltSpec::Body {
            body: uid("F5.b0"),
            occurrence: OccurrencePath::default(),
            section: None,
        },
        preload: PreloadSpec::Force { force: 1000.0 },
        suppressed: false,
        automatic: false,
        nominal: None,
        resolved: None,
    };
    edited.push(by_hand.clone());
    // Found again: Bolt1's body with its section moved, Bolt2's no more,
    // the hand-made bolt's body (not proposed again) and a new one.
    let again = merge_found_bolts(
        &edited,
        vec![
            found("F3.b0", -5.0),
            found("F5.b0", -1.0),
            found("F6.b0", -2.0),
        ],
    );
    let names: Vec<&str> = again.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["Bolt9", "Top", "Bolt1"]);
    assert_eq!(again[0], by_hand);
    assert_eq!(
        again[1].preload,
        PreloadSpec::Shortening { shortening: 0.02 }
    );
    assert!(again[1].suppressed && again[1].automatic);
    assert!(matches!(
        again[1].kind,
        BoltSpec::Body { section: Some(s), .. } if close(s.origin[2], -5.0)
    ));
    assert!(matches!(
        again[2].kind,
        BoltSpec::Body { body, .. } if body == uid("F6.b0")
    ));
    // Nothing found: the automatic bolts go, the hand-made one stays.
    assert_eq!(merge_found_bolts(&again, Vec::new()), vec![by_hand]);
}

#[test]
fn a_found_bolt_keeps_its_file_form_and_is_checked() {
    let study: SimulationStudy = serde_json::from_value(json!({
        "name": "Joint",
        "bodies": [{"body": "F1.b0"}, {"body": "F2.b0"}, {"body": "F3.b0"}],
        "bolts": [{"name": "Bolt1", "bolt": "body", "body": "F3.b0",
                   "section": {"origin": [0.0, 0.0, -4.0], "direction": [0.0, 0.0, 1.0]},
                   "preload": "force", "force": 6354.0, "automatic": true,
                   "nominal": {"source": "library", "designation": "M5x20", "diameter": 5.0,
                               "length": 20.0, "pitch": 0.8}}],
        "auto_contacts": false,
    }))
    .expect("a study");
    study.check().expect("a valid study");
    assert!(study.bolts[0].automatic);
    assert_eq!(study.bolts[0].nominal, Some(m5x20()));
    let value = serde_json::to_value(&study).expect("serializes");
    assert_eq!(value["bolts"][0]["automatic"], true);
    assert_eq!(value["bolts"][0]["nominal"]["source"], "library");
    assert_eq!(value["bolts"][0]["nominal"]["length"], 20.0);
    let back: SimulationStudy = serde_json::from_value(value).expect("reads back");
    assert_eq!(back, study);
    // A size without a positive diameter is refused in words.
    let mut wrong = study.clone();
    if let Some(nominal) = wrong.bolts[0].nominal.as_mut() {
        nominal.diameter = 0.0;
    }
    let text = wrong.check().expect_err("refused");
    assert!(
        text.contains("nominal size needs a positive diameter"),
        "{text}"
    );
}

#[test]
fn a_body_in_two_placements_is_two_bolts() {
    // mitcad#3896: one screw component placed twice, each placement a
    // study body of its own: Find Bolts proposes a bolt on each, and a
    // fresh finding keeps each bolt on its own placement.
    let path = |text: &str| -> OccurrencePath {
        serde_json::from_value(json!(text)).expect("an occurrence path")
    };
    let placed = |occurrence: &str, x: f64| FoundBolt {
        occurrence: path(occurrence),
        section: AxisSpec {
            origin: [x, 0.0, 16.0],
            direction: [0.0, 0.0, 1.0],
        },
        ..found("F1.b0", 0.0)
    };
    let first = merge_found_bolts(&[], vec![placed("O1", 100.0), placed("O2", 140.0)]);
    let names: Vec<&str> = first.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["Bolt1", "Bolt2"]);
    assert!(matches!(
        &first[1].kind,
        BoltSpec::Body { body, occurrence, section: Some(s) }
            if *body == uid("F1.b0") && *occurrence == path("O2") && close(s.origin[0], 140.0)
    ));
    // Found again with the second screw's section moved: each bolt keeps
    // its name on its own placement.
    let mut edited = first.clone();
    edited[1].name = "Right".to_owned();
    let again = merge_found_bolts(&edited, vec![placed("O1", 100.0), placed("O2", 141.0)]);
    let names: Vec<&str> = again.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["Bolt1", "Right"]);
    assert!(matches!(
        &again[1].kind,
        BoltSpec::Body { occurrence, section: Some(s), .. }
            if *occurrence == path("O2") && close(s.origin[0], 141.0)
    ));
    // A bolt added by hand on one placement keeps that one from being
    // proposed again, not the other.
    let by_hand = StudyBolt {
        name: "Left".to_owned(),
        automatic: false,
        ..first[0].clone()
    };
    let merged = merge_found_bolts(&[by_hand], vec![placed("O1", 100.0), placed("O2", 140.0)]);
    let names: Vec<&str> = merged.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["Left", "Bolt1"]);

    // The study tells its placements apart: a bolt names the placement it
    // is on; one that names none of a body placed twice is refused in
    // words, as is one on a placement the study does not have.
    let study = |bolts: serde_json::Value| -> SimulationStudy {
        serde_json::from_value(json!({
            "name": "Joint",
            "bodies": [{"body": "F1.b0", "occurrence": "O1"},
                       {"body": "F1.b0", "occurrence": "O2"},
                       {"body": "F4.b0"}, {"body": "F5.b0"}],
            "bolts": bolts,
            "auto_contacts": false,
        }))
        .expect("a study")
    };
    let both = study(serde_json::to_value(&first).expect("bolts"));
    both.check().expect("a bolt on each placement");
    assert_eq!(both.placements_of(uid("F1.b0")), 2);
    assert_eq!(both.body_index(uid("F1.b0"), &path("O2")), Ok(1));
    assert_eq!(both.body_index(uid("F4.b0"), &path("")), Ok(2));
    let text = study(json!([{"name": "Bolt1", "bolt": "body", "body": "F1.b0",
                              "preload": "force", "force": 1.0}]))
    .check()
    .expect_err("refused");
    assert!(text.contains("in more than one placement"), "{text}");
    let text = study(json!([{"name": "Bolt1", "bolt": "body", "body": "F1.b0",
                              "occurrence": "O3", "preload": "force", "force": 1.0}]))
    .check()
    .expect_err("refused");
    assert!(
        text.contains("not in the study in that placement"),
        "{text}"
    );
    // The same placement twice is refused; two placements are not.
    let mut twice = both.clone();
    twice.bodies[1].occurrence = path("O1");
    twice.bolts.clear();
    let text = twice.check().expect_err("refused");
    assert!(
        text.contains("more than once in the same placement"),
        "{text}"
    );
    // The file form keeps each bolt's placement.
    let value = serde_json::to_value(&both).expect("serializes");
    assert_eq!(value["bolts"][1]["occurrence"], "O2");
    assert_eq!(value["bodies"][1]["occurrence"], "O2");
}
