// SPDX-License-Identifier: MIT
//! The elliptical chord distribution of a wing's panels and the alignment of
//! its wingtip (mitcad#7196) with the mock kernel: what is kept in the file,
//! the ratios as parameters, a split that divides the ellipse, the numbers
//! and lines of `wing_info`, and refusals in words. The chords are worked
//! out by hand from docs/wings.md "Chord distribution": 900 mm to 500 mm
//! along an ellipse is `√(0.64 · 900² + 0.36 · 500²)` = 780 mm at 60 %.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn run(doc: &mut Document<MockKernel>, value: &Value) -> Result<Value, String> {
    doc.command(&value.to_string())
        .map(|answer| serde_json::from_str(&answer).unwrap())
        .map_err(|e| e.to_string())
}

#[track_caller]
fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    run(doc, &value).unwrap_or_else(|e| panic!("{value}: {e}"))
}

#[track_caller]
fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    let answer = doc
        .query(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.stitch_closes.set(true);
    kernel
}

/// 900 mm to 500 mm over 800 mm, then 200 mm more; the fields of `second`
/// in the first panel and those of `extra` in the wing beside their own.
fn wing(second: Value, extra: Value) -> Value {
    let mut def = json!({"type": "wing", "plane": "xy", "root_chord": "900 mm",
        "root_profile": {"type": "naca_four_digit", "camber_ratio": 0,
                         "camber_position_ratio": 0, "thickness_ratio": "12 %"},
        "sections": [{"id": "p1", "span": "800 mm", "chord": "500 mm"},
                     {"id": "p2", "span": "200 mm", "chord": "400 mm"}],
        "operation": "new_body"});
    for (key, item) in second.as_object().unwrap() {
        def["sections"][0][key] = item.clone();
    }
    for (key, item) in extra.as_object().unwrap() {
        def[key] = item.clone();
    }
    def
}

fn elliptical() -> Value {
    json!({"chord_distribution": {"type": "elliptical"}})
}

/// A design with the parameter Share, 0.8, and the wing F1, computed.
#[track_caller]
fn design(def: Value) -> Document<MockKernel> {
    let mut doc = Document::new(kernel());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Share", "expression": "0.8", "unit": ""}),
    );
    command(&mut doc, json!({"cmd": "add_feature", "def": def}));
    ok(&doc);
    doc
}

/// The wing is computed; its definition.
#[track_caller]
fn ok(doc: &Document<MockKernel>) -> Value {
    let feature = query(doc, json!({"query": "feature", "uid": "F1"}));
    assert_eq!(feature["status"], "ok", "{feature}");
    feature["def"].clone()
}

fn info(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "wing_info", "uid": "F1"}))
}

#[track_caller]
fn near(found: &Value, expected: f64) {
    let found = found.as_f64().unwrap();
    assert!((found - expected).abs() < 1e-8, "{found}, not {expected}");
}

/// The formula and the value of the parameter that a definition names.
#[track_caller]
fn known(doc: &Document<MockKernel>, name: &Value) -> (String, f64) {
    let all = query(doc, json!({"query": "parameters"}));
    let found = all
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == *name)
        .unwrap_or_else(|| panic!("no parameter {name}"));
    (
        found["expression"].as_str().unwrap().to_owned(),
        found["value"].as_f64().unwrap(),
    )
}

#[track_caller]
fn has(doc: &Document<MockKernel>, name: &Value, text: &str, value: f64) {
    let (found, number) = known(doc, name);
    assert_eq!(found, text);
    assert!((number - value).abs() < 1e-9, "{number}, not {value}");
}

/// The linear distribution is what a section has that names none: it is not
/// kept. An elliptical one is, and the file opens to the same.
#[test]
fn a_chord_distribution_is_kept_when_it_is_no_linear_one() {
    let linear = json!({"chord_distribution": {"type": "linear"}});
    let doc = design(wing(linear, json!({})));
    let plain = design(wing(json!({}), json!({})));
    assert_eq!(doc.to_json(), plain.to_json());
    assert!(ok(&doc)["sections"][0].get("chord_distribution").is_none());

    let doc = design(wing(elliptical(), json!({})));
    let def = ok(&doc);
    assert_eq!(
        def["sections"][0]["chord_distribution"],
        json!({"type": "elliptical"})
    );
    assert!(def["sections"][1].get("chord_distribution").is_none());
    let saved = doc.to_json();
    let mut opened = Document::from_json(&saved, kernel()).unwrap();
    opened.recompute();
    assert_eq!(opened.to_json(), saved);
    assert_eq!(ok(&opened), def);
}

/// The ratios and the alignment's share are parameters without a unit, with
/// names and formulas as any other value; a percentage is a share.
#[test]
fn the_ratios_and_the_alignment_are_parameters() {
    let bent = json!({"chord_distribution": {"type": "elliptical",
                      "start_ratio": "From = 10 %", "end_ratio": "Share + From"}});
    let tip = json!({"wingtip": {"type": "pointed", "alignment":
                     {"type": "custom", "chord_ratio": "Line = Share / 4"}}});
    let mut doc = design(wing(bent, tip));
    let before = doc.to_json();
    let def = ok(&doc);
    let law = def["sections"][0]["chord_distribution"].clone();
    assert_eq!(law["start_ratio"], "From");
    has(&doc, &law["start_ratio"], "0.1", 0.1);
    has(&doc, &law["end_ratio"], "Share + From", 0.9);
    let alignment = &def["wingtip"]["alignment"];
    assert_eq!(alignment["type"], "custom");
    has(&doc, &alignment["chord_ratio"], "Share / 4", 0.2);
    near(&info(&doc)["tip_alignment"]["chord_ratio"], 0.2);

    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Share", "value": 0.6}),
    );
    ok(&doc);
    near(&info(&doc)["tip_alignment"]["chord_ratio"], 0.15);
    let after = doc.to_json();
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), before);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(doc.to_json(), after);
    let mut opened = Document::from_json(&after, kernel()).unwrap();
    opened.recompute();
    assert_eq!(opened.to_json(), after);
    assert_eq!(info(&opened), info(&doc));
}

/// The inner part ends on the ellipse where the outer one starts, so that
/// the area stays; a second split divides a part.
#[test]
fn a_split_divides_the_ellipse() {
    let mut doc = design(wing(elliptical(), json!({})));
    let before = doc.to_json();
    let area = info(&doc)["planform_area"].as_f64().unwrap();
    let split = |doc: &mut Document<MockKernel>, section: &str, at_ratio: &str| {
        let done = command(
            doc,
            json!({"cmd": "edit_wing_sections", "uid": "F1", "op": "split",
                   "section": section, "at_ratio": at_ratio}),
        );
        done["section"].as_str().unwrap().to_owned()
    };
    let arcs = |doc: &Document<MockKernel>| -> Vec<Option<[f64; 2]>> {
        ok(doc)["sections"]
            .as_array()
            .unwrap()
            .iter()
            .map(|section| {
                let law = section.get("chord_distribution")?;
                Some(["start_ratio", "end_ratio"].map(|field| known(doc, &law[field]).1))
            })
            .collect()
    };
    assert_eq!(split(&mut doc, "p1", "60 %"), "p3");
    assert_eq!(arcs(&doc), [Some([0.0, 0.6]), Some([0.6, 1.0]), None]);
    near(&info(&doc)["stations"][1]["chord"], 780.0);
    let after = info(&doc)["planform_area"].as_f64().unwrap();
    assert!((after - area).abs() < 1e-9 * area, "{after}, not {area}");

    assert_eq!(split(&mut doc, "p1", "50 %"), "p4");
    assert_eq!(
        arcs(&doc),
        [Some([0.0, 0.6]), Some([0.6, 0.8]), Some([0.8, 1.0]), None]
    );
    let after = info(&doc)["planform_area"].as_f64().unwrap();
    assert!((after - area).abs() < 1e-9 * area, "{after}, not {area}");
    for _ in 0..2 {
        command(&mut doc, json!({"cmd": "undo"}));
    }
    assert_eq!(doc.to_json(), before);
}

/// Formulas for the ratios give one for the new place, and what uses the
/// start by its name keeps its value and its link.
#[test]
fn a_split_keeps_the_formulas_of_the_ratios() {
    let bent = json!({"chord_distribution": {"type": "elliptical",
                      "start_ratio": "From = Share * 0.25", "end_ratio": "Share + 0.2"}});
    let tip = json!({"wingtip": {"type": "raked", "chord_ratio": "From * 2"}});
    let mut doc = design(wing(bent, tip));
    let split = json!({"cmd": "edit_wing_sections", "uid": "F1", "op": "split",
                       "section": "p1", "at_ratio": "25 %"});
    command(&mut doc, split.clone());
    let def = ok(&doc);
    let [inner, outer] = [0, 1].map(|i| def["sections"][i]["chord_distribution"].clone());
    let middle = "(Share * 0.25) * 0.75 + (Share + 0.2) * 0.25";
    has(&doc, &inner["start_ratio"], "Share * 0.25", 0.2);
    has(&doc, &inner["end_ratio"], middle, 0.4);
    assert_eq!(outer["start_ratio"], "From");
    has(&doc, &outer["start_ratio"], middle, 0.4);
    has(&doc, &outer["end_ratio"], "Share + 0.2", 1.0);
    has(
        &doc,
        &def["wingtip"]["chord_ratio"],
        "((From - (Share + 0.2) * 0.25) / 0.75) * 2",
        0.4,
    );

    // Something outside the wing would get another value.
    command(&mut doc, json!({"cmd": "undo"}));
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Other", "expression": "From / 2", "unit": ""}),
    );
    let saved = doc.to_json();
    let error = run(&mut doc, &split).unwrap_err();
    assert!(error.contains("“From”"), "{error}");
    assert!(error.contains("make a user parameter"), "{error}");
    assert_eq!(doc.to_json(), saved);
}

/// The outline of a panel follows its bent edges: the points between the
/// stations have the ellipse's chords.
#[test]
fn the_outline_follows_the_ellipse() {
    let doc = design(wing(elliptical(), json!({})));
    let answer = info(&doc);
    let panels = answer["panels"].as_array().unwrap();
    let laws: Vec<&Value> = panels.iter().map(|p| &p["chord_distribution"]).collect();
    assert_eq!(laws, ["elliptical", "linear"]);
    let points = panels[0]["outline"].as_array().unwrap();
    assert_eq!(points.len(), 73);
    assert_eq!(points.first(), points.last());
    assert_eq!(panels[1]["outline"].as_array().unwrap().len(), 49);
    let number = |value: &Value| value.as_f64().unwrap();
    // The leading edge: a quarter of the chord ahead of the straight line at
    // x = 0. (Within the surfaces' own accuracy.)
    let bent = points[55..72].iter().chain([&points[0]]);
    let mut count = 0;
    for point in bent {
        let s = number(&point[2]) / 800.0;
        let chord = ((1.0 - s * s) * 900.0 * 900.0 + s * s * 500.0 * 500.0).sqrt();
        let x = number(&point[0]);
        assert!((x + chord / 4.0).abs() < 0.01, "{point}: {chord}");
        count += 1;
    }
    assert_eq!(count, 18);
}

/// An untwisted linear panel, 500 mm to 400 mm over 200 mm: a point of the
/// chord has a straight line seen from above, and the tip ends on it.
#[test]
fn an_aligned_tip_ends_on_its_line() {
    let aligned = |tip: Value, symmetry: &str| {
        let doc = design(wing(
            json!({}),
            json!({"wingtip": tip, "symmetry": symmetry}),
        ));
        info(&doc)["tip_alignment"].clone()
    };
    let on = |point: &Value, x: f64, z: f64| {
        near(&point[0], x);
        near(&point[2], z);
    };
    // 40 mm on, a chord would be 380 mm long.
    for (kind, ratio) in [
        ("leading_edge", 0.0),
        ("quarter_chord", 0.25),
        ("mid_chord", 0.5),
        ("trailing_edge", 1.0),
    ] {
        let x = (ratio - 0.25) * 380.0;
        for tip in ["elliptical", "pointed", "raked"] {
            let tip = json!({"type": tip, "extension": "40 mm", "alignment": {"type": kind}});
            let found = aligned(tip, "half");
            near(&found["chord_ratio"], ratio);
            on(&found["end_point"], x, 1040.0);
            let line = found["line"].as_array().unwrap();
            on(line.first().unwrap(), (ratio - 0.25) * 500.0, 800.0);
            on(line.last().unwrap(), x, 1040.0);
        }
    }
    // The tip's own offset is beside the line. The half that there is, is
    // the one on the other side.
    let tip = json!({"type": "pointed", "extension": "40 mm", "offset": "5 mm",
                     "alignment": {"type": "trailing_edge"}});
    let found = aligned(tip, "mirrored");
    on(&found["end_point"], 290.0, -1040.0);
    on(
        found["line"].as_array().unwrap().last().unwrap(),
        285.0,
        -1040.0,
    );
    // A tip that is not aligned has none.
    assert!(aligned(json!({"type": "pointed"}), "half").is_null());
}

/// Nothing is said of a field that is not known, and the design stays as it
/// was.
#[test]
fn what_cannot_stand_together_is_refused_in_words() {
    let mut doc = design(wing(json!({}), json!({})));
    let saved = doc.to_json();
    let bent = |law: Value| wing(json!({"chord_distribution": law}), json!({}));
    let tip = |tip: Value| wing(json!({}), json!({"wingtip": tip}));
    let quarter = json!({"type": "quarter_chord"});
    let mut cases = vec![
        (
            bent(json!({"type": "elliptical", "start_ratio": "20 %"})),
            "both a start and an end ratio or neither",
        ),
        (
            bent(json!({"type": "linear", "start_ratio": 0, "end_ratio": 1})),
            "only an elliptical chord distribution",
        ),
        (
            tip(json!({"type": "elliptical", "termination_ratio": "50 %", "alignment": quarter})),
            "either an alignment or a tip point",
        ),
        (
            tip(json!({"type": "raked", "alignment": {"type": "mid_chord", "chord_ratio": 0.5}})),
            "only a custom tip alignment",
        ),
        (
            tip(json!({"type": "raked", "alignment": {"type": "custom"}})),
            "needs its chord ratio",
        ),
    ];
    for kind in ["flat", "beveled", "rounded"] {
        cases.push((
            tip(json!({"type": kind, "alignment": quarter})),
            "have no point to align",
        ));
    }
    for (def, says) in cases {
        let error = run(&mut doc, &json!({"cmd": "add_feature", "def": def})).unwrap_err();
        assert!(error.contains(says), "{def}: {error}");
        assert!(!error.contains("unknown field"), "{error}");
        assert_eq!(doc.to_json(), saved, "{def}");
    }
}
