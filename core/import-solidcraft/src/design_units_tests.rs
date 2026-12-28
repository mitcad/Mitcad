// SPDX-License-Identifier: MIT
//! Numbers without a unit beside a parameter (`w - 1`) in designs of
//! another unit than the millimetre (mitcad#7173), on the mock kernel: each
//! gets the unit the file reads it in, which depends on where it stands.
//! What the expressions become one by one: `core/solidcraft/src/expr.rs`.

use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureDef};
use serde_json::{Value, json};

use super::*;

/// A design of the pinned format in `units` with `w` (4 in), the count `n`
/// (3) and more parameters.
fn design(units: &str, params: &[Value], features: Value) -> Value {
    let mut all = vec![
        json!({"name": "w", "expr": "4 in", "unit": "in"}),
        json!({"name": "n", "expr": "3", "unit": ""}),
    ];
    all.extend_from_slice(params);
    json!({"format": format!("solidcraft/{}", mitcad_solidcraft::format::PINNED),
        "name": "Units", "units": units, "params": all, "features": features})
}

fn import(design: Value) -> (Document<MockKernel>, SolidcraftReport) {
    let file = mitcad_solidcraft::SolidcraftFile::from_value(design).unwrap();
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_edges.set(true);
    let report = import_solidcraft_file(
        &mut doc,
        file,
        "u.solidcraft",
        &SolidcraftOptions::default(),
    )
    .unwrap();
    (doc, report)
}

/// The expression and the value (mm, radians) of the parameter `name`.
fn parameter(doc: &Document<MockKernel>, name: &str) -> (String, f64) {
    let p = doc.parameters();
    let id = p.find(name).unwrap_or_else(|| panic!("no {name}"));
    (
        p.get(id).unwrap().expression().to_owned(),
        p.value(id).unwrap(),
    )
}

fn assert_parameters(doc: &Document<MockKernel>, expected: &[(&str, &str, f64)]) {
    for (name, text, value) in expected {
        let (e, v) = parameter(doc, name);
        assert_eq!(e, *text, "{name}");
        assert!((v - value).abs() < 1e-9, "{name}: {v}, not {value}");
    }
}

/// Whether the report says that a number was read in another unit.
fn said(report: &SolidcraftReport) -> bool {
    report.notes.iter().any(|n| n.contains("without a unit"))
}

/// A block of sizes and a place given by sums.
fn block() -> Value {
    json!([{"id": 1, "name": "Block", "type": "box", "body_names": ["Block"],
        "param_names": ["d1", "d2", "d3"], "corner": ["w + 1", "0", "0"],
        "length": "w - 1", "width": "0.5 * (w - 2) * (n - 1)", "height": "5",
        "operation": "new_body"}])
}

/// A feature's sums are in the design's unit, its counts stay counts, a
/// lone number is millimetres; the sizes still follow their parameter.
#[test]
fn a_features_sums_are_in_the_designs_unit() {
    let (mut doc, report) = import(design("in", &[], block()));
    assert_parameters(
        &doc,
        &[
            ("d1", "w - 1 in", 76.2),
            ("d2", "0.5 * (w - 2 in) * (n - 1)", 50.8),
            ("d3", "5", 5.0),
        ],
    );
    assert!(!said(&report), "{:?}", report.notes);
    let along_x = |doc: &Document<MockKernel>| {
        let body = doc.bodies()[0].uid;
        let b = doc.body_shape(body).unwrap().bounds.unwrap();
        [b.min[0], b.max[0]]
    };
    let assert_along_x = |doc: &Document<MockKernel>, expected: [f64; 2]| {
        let found = along_x(doc);
        assert!(
            (0..2).all(|i| (found[i] - expected[i]).abs() < 1e-9),
            "{found:?}, not {expected:?}"
        );
    };
    assert_along_x(&doc, [127.0, 203.2]);
    doc.set_parameter_expression("w", "5 in", None).unwrap();
    assert_along_x(&doc, [152.4, 254.0]);
}

/// A design in millimetres comes in as it is written.
#[test]
fn a_design_in_millimetres_stays_as_it_is_written() {
    let own = json!({"name": "own", "expr": "w - 1", "unit": "in"});
    let (doc, report) = import(design("mm", &[own], block()));
    assert_parameters(
        &doc,
        &[
            ("d1", "w - 1", 100.6),
            ("d2", "0.5 * (w - 2) * (n - 1)", 99.6),
            ("d3", "5", 5.0),
            // (A parameter reads its numbers in its own unit.)
            ("own", "w - 1", 76.2),
        ],
    );
    assert!(!said(&report), "{:?}", report.notes);
}

/// A parameter reads a length's numbers in its own unit, and one that is
/// no length in the design's.
#[test]
fn a_parameters_sums_are_in_its_own_unit_or_the_designs() {
    let params = [
        json!({"name": "own", "expr": "w - 1", "unit": "in"}),
        json!({"name": "metric", "expr": "w - 1", "unit": "mm"}),
        json!({"name": "ratio", "expr": "(w - 1) / (1 in)", "unit": ""}),
        json!({"name": "turn", "expr": "atan2(w - 1, 3)", "unit": "deg"}),
    ];
    let (doc, report) = import(design("in", &params, json!([])));
    assert_parameters(
        &doc,
        &[
            ("own", "w - 1", 76.2),
            ("metric", "w - 1", 100.6),
            ("ratio", "(w - 1 in) / (1 in)", 3.0),
            ("turn", "atan2(w - 1 in; 3 in)", std::f64::consts::FRAC_PI_4),
        ],
    );
    assert!(!said(&report), "{:?}", report.notes);
}

/// What the number stands beside cannot be told where the power is a
/// parameter: it is read in millimetres as before, and the report says so
/// in a design of another unit.
#[test]
fn a_sum_that_cannot_be_told_apart_is_said() {
    for (units, expected) in [("in", true), ("mm", false)] {
        let mut features = block();
        features[0]["length"] = json!("w^n / w^2 + 1");
        let (doc, report) = import(design(units, &[], features));
        assert_parameters(&doc, &[("d1", "w^n / w^2 + 1", 102.6)]);
        assert_eq!(said(&report), expected, "{units}: {:?}", report.notes);
    }
}

/// A joint's numbers are millimetres in every design.
#[test]
fn a_joints_sums_are_in_millimetres() {
    let at = |z: f64| json!([[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, z, 1]]);
    let mut v = design("in", &[], json!([]));
    v["components"] = json!([{"id": 101, "name": "Base"}, {"id": 102, "name": "Arm"}]);
    v["occurrences"] = json!([
        {"id": 201, "component": 101, "name": "Base:1", "grounded": true, "transform": at(0.0)},
        {"id": 202, "component": 102, "name": "Arm:1", "transform": at(100.6)}]);
    v["assembly"] = json!({
        "joints": [{"id": 80, "name": "Above", "kind": "point_on_plane", "flip": false,
            "a": {"occurrence": 201,
                  "snap": {"type": "frame", "origin": [0, 0, 0], "z": [0, 0, 1], "x": [1, 0, 0]}},
            "b": {"occurrence": 202, "snap": {"type": "point", "point": [0, 0, 0]}},
            "angle": 0.0, "offset": 100.6, "exprs": {"offset": "w - 1"},
            "offset_xy": [0.0, 0.0], "limits": [], "values": [], "base_values": []}]});
    let (doc, report) = import(v);
    let above = report.joints.iter().find(|j| j.name == "Above").unwrap();
    assert_eq!(above.outcome, Outcome::Parametric, "{:?}", above.notes);
    assert!(!said(&report), "{:?}", report.notes);
    let assembly = doc.assembly();
    let arm = assembly
        .children(ComponentUid::ROOT)
        .find(|o| assembly.occurrence_name(o.uid) == "Arm:1")
        .unwrap()
        .uid;
    let height = doc.placement(arm).unwrap().translation[2];
    assert!((height - 100.6).abs() < 1e-6, "{height}");
}

/// A sheet metal rule's numbers are in the unit it was typed in, whatever
/// the design's; a rule that names none is in millimetres.
#[test]
fn a_sheet_rules_sums_are_in_the_rules_unit() {
    let line = |a: u32, b: u32| json!({"id": format!("l{a}"), "type": "line", "a": a, "b": b});
    let corner = |id: &str, at: [f64; 2]| json!({"id": id, "pos": at, "fixed": true});
    let features = json!([
        {"id": 1, "name": "Outline", "type": "sketch",
         "plane": {"type": "origin", "name": "XY"},
         "sketch": {
            "points": [corner("origin", [0.0, 0.0]), corner("p1", [0.0, 0.0]),
                corner("p2", [80.0, 0.0]), corner("p3", [80.0, 50.0]), corner("p4", [0.0, 50.0])],
            "curves": [line(1, 2), line(2, 3), line(3, 4), line(4, 1)],
            "constraints": []}},
        {"id": 2, "name": "Base", "type": "sheet_base", "body_names": ["Tray"], "sketch": 1,
         "profiles": {"type": "all"}}]);
    let sizes = |design_units: &str, rule_units: Option<&str>| {
        let mut v = design(design_units, &[], features.clone());
        let mut rule = json!({"name": "Plate", "thickness": "w / 40", "k_factor": "0.5",
            "bend_radius": "Thickness + 0.1", "relief_width": "0.1", "relief_depth": "1/16"});
        if let Some(units) = rule_units {
            rule["units"] = json!(units);
        }
        v["sheet"] = json!({"rules": [rule], "active": "Plate"});
        let (doc, report) = import(v);
        assert!(!said(&report), "{:?}", report.notes);
        let rules = doc
            .features()
            .find_map(|f| match &f.def {
                FeatureDef::SheetRules(def) => Some(def.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no rule: {:?}", report.features));
        let value = |id| doc.parameters().value(id).unwrap();
        [
            value(rules.thickness),
            value(rules.bend_radius),
            value(rules.bend_relief.width),
            value(rules.bend_relief.depth),
        ]
    };
    for (design_units, rule_units, expected) in [
        ("in", Some("in"), [2.54, 5.08, 0.1, 1.5875]),
        ("mm", Some("in"), [2.54, 5.08, 0.1, 1.5875]),
        ("in", None, [2.54, 2.64, 0.1, 0.0625]),
    ] {
        let found = sizes(design_units, rule_units);
        assert!(
            (0..4).all(|i| (found[i] - expected[i]).abs() < 1e-9),
            "design in {design_units}, rule in {rule_units:?}: {found:?}, not {expected:?}"
        );
    }
}

/// A plastic rule likewise.
#[test]
fn a_plastic_rules_sums_are_in_the_rules_unit() {
    let mut v = design(
        "mm",
        &[],
        json!([
            {"id": 1, "name": "Case", "type": "box", "body_names": ["Case"], "corner": [0, 0, 0],
             "length": "80", "width": "60", "height": "10", "operation": "new_body"},
            {"id": 2, "name": "Post", "type": "boss", "body": "Case", "position": [40, 30, 10],
             "direction": [0, 0, 1], "diameter": "10", "height": "12"}]),
    );
    v["plastic"] = json!({"active": "Inches", "rules": [{"name": "Inches", "units": "in",
        "thickness": "w / 40", "nominal_radius": "0.5 * Thickness",
        "clearance": "Thickness + 0.1", "draft": "1", "max_thickness": "w - 3"}]});
    let (doc, report) = import(v);
    let rule = doc
        .features()
        .find_map(|f| match &f.def {
            FeatureDef::PlasticRule(def) => Some(def.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no rule: {:?}", report.features));
    let value = |id| doc.parameters().value(id).unwrap();
    for (what, id, expected) in [
        ("thickness", Some(rule.thickness), 2.54),
        ("radius", rule.nominal_radius, 1.27),
        ("clearance", rule.clearance, 5.08),
        ("draft", rule.draft_angle, 1f64.to_radians()),
        ("largest", rule.max_thickness, 25.4),
    ] {
        let found = value(id.unwrap_or_else(|| panic!("no {what}")));
        assert!((found - expected).abs() < 1e-9, "{what}: {found}");
    }
}

/// An equation curve's formulas and range in a design in inches: a plain
/// `x` counts inches, so does what a formula gives without a unit; a plain
/// `t` over a length counts the inches of it.
#[test]
fn an_equation_curves_numbers_are_in_the_designs_unit() {
    let points: Vec<Value> = std::iter::once(json!({"id": "origin", "pos": [0, 0], "fixed": true}))
        .chain((0..15).map(|i| {
            let (curve, step) = (i / 5, i % 5);
            json!({"id": format!("p{}", i + 1), "pos": [10 * step, 40 * curve + step * step]})
        }))
        .collect();
    let spline = |id: &str, first: u32| {
        json!({"id": id, "type": "spline",
            "pts": (first..first + 5).collect::<Vec<_>>()})
    };
    let (doc, report) = import(design(
        "in",
        &[json!({"name": "a", "expr": "4", "unit": ""})],
        json!([{"id": 1, "name": "Curves", "type": "sketch",
            "plane": {"type": "origin", "name": "XY"},
            "sketch": {"points": points, "constraints": [],
                "curves": [spline("s1", 1), spline("s2", 6), spline("s3", 11)],
                "equations": [
                    {"curve": "s1", "y": "x^2/a + 1", "start": "-1", "end": "1",
                     "tolerance": 0.01},
                    {"curve": "s2", "x": "t", "y": "w - 1 + t / 5", "start": "0", "end": "2 in",
                     "tolerance": 0.01, "variable_unit": "range"},
                    {"curve": "s3", "x": "t", "y": "t / 2 + w", "start": "0", "end": "w",
                     "tolerance": 0.01}]}}]),
    ));
    let sketch = doc.features().find(|f| f.name == "Curves").unwrap();
    let FeatureDef::Sketch(def) = &sketch.def else {
        panic!("Curves is not a sketch: {:?}", sketch.def)
    };
    let dropped = report.sketches.iter().map(|s| &s.dropped);
    assert_eq!(def.equations.len(), 3, "{:?}", dropped.collect::<Vec<_>>());
    let bare = |text: &str| text.split_whitespace().collect::<String>();
    let texts: Vec<[String; 4]> = def
        .equations
        .iter()
        .map(|q| [bare(&q.x), bare(&q.y), bare(&q.start), bare(&q.end)])
        .collect();
    assert_eq!(
        texts,
        [
            ["", "((x/((1in)/(1mm)))^2/a+1)*(1in)", "-1in", "1in"],
            ["t", "w-1in+t/5", "0", "2in"],
            ["t*(1in)", "t/2*(1in)+w", "0", "(w)/(1in)"],
        ]
    );
    assert!(!said(&report), "{:?}", report.notes);
}

/// Parameters of each kind mitcad#7185 is about, each by its name, its
/// expression and its unit.
fn parameters(list: &[(&str, &str, &str)]) -> Vec<Value> {
    list.iter()
        .map(|(name, expr, unit)| json!({"name": name, "expr": expr, "unit": unit}))
        .collect()
}

/// A number and its unit are one value, also after a division, and feet
/// with inches their sum (mitcad#7185): the same in every design.
#[test]
fn a_division_by_a_number_with_a_unit_is_one_by_a_length() {
    let params = parameters(&[
        ("ratio", "10 mm / 2 mm", ""),
        ("pitches", "w / 10 mm", ""),
        ("halves", "w / 1/2 in", ""),
        ("tall", "5' 3\"", "in"),
        ("thick", "3 / 4 in", "in"),
        ("feet", "w / 1' 6 in", ""),
        ("back", "-5 mm / 2 mm * w", "mm"),
    ]);
    for units in ["mm", "in"] {
        let (doc, _) = import(design(units, &params, json!([])));
        assert_parameters(
            &doc,
            &[
                ("ratio", "10 mm / (2 mm)", 5.0),
                // 101.6 mm / 10 mm, 4 in / 0.5 in, 63 in, 0.75 in,
                // 4 in / 18 in.
                ("pitches", "w / (10 mm)", 10.16),
                ("halves", "w / (1 / 2 * (1 in))", 8.0),
                ("tall", "5 ft + 3 in", 1600.2),
                ("thick", "3 / 4 * (1 in)", 19.05),
                ("feet", "w / (1 ft + 6 in)", 2.0 / 9.0),
                ("back", "-5 mm / (2 mm) * w", -254.0),
            ],
        );
    }
}

/// A length is rounded in the parameter's own unit or the design's, a
/// whole number of it stays that number (mitcad#7185).
#[test]
fn a_length_is_rounded_in_the_files_unit() {
    let params = parameters(&[
        ("inches", "floor(3.5 in)", "in"),
        ("three", "floor(76.2 mm)", "in"),
        ("metric", "ceil(w / 3)", "mm"),
        ("rows", "floor(w - 0.5 in) / 1 in", ""),
        ("steps", "floor(3 in / 1 in)", ""),
    ]);
    let mut features = block();
    features[0]["length"] = json!("floor(w - 0.5 in)");
    features[0]["width"] = json!("trunc(76.2 mm)");
    features[0]["height"] = json!("round(w / 3)");
    // The parameters' own units are the same in both designs.
    let own = [
        ("inches", "floor(3.5 in; 1)", 76.2),
        ("three", "floor(76.2 mm; 1)", 76.2),
        ("metric", "ceil(w / 3; 1)", 34.0),
        ("steps", "floor(3 in / (1 in); 1)", 3.0),
    ];
    // 4 in - 0.5 in is 3.5 in: 3 in, or 88.9 mm: 88 mm.
    let (doc, report) = import(design("in", &params, features.clone()));
    assert_parameters(&doc, &own);
    assert_parameters(
        &doc,
        &[
            ("rows", "floor(w - 0.5 in; 1 in) / (1 in)", 3.0),
            ("d1", "floor(w - 0.5 in; 1 in)", 76.2),
            ("d2", "trunc(76.2 mm / (1 in)) * (1 in)", 76.2),
            ("d3", "mround(w / 3; 1 in)", 25.4),
        ],
    );
    assert!(!said(&report), "{:?}", report.notes);
    let (doc, _) = import(design("mm", &params, features));
    assert_parameters(&doc, &own);
    assert_parameters(
        &doc,
        &[
            ("rows", "floor(w - 0.5 in; 1) / (1 in)", 88.0 / 25.4),
            ("d1", "floor(w - 0.5 in; 1)", 88.0),
            ("d2", "trunc(76.2 mm)", 76.0),
            ("d3", "mround(w / 3; 1)", 34.0),
        ],
    );
}

/// The hyperbolic functions take and give plain numbers (mitcad#7185).
#[test]
fn hyperbolic_functions_give_the_files_values() {
    let params = parameters(&[
        ("s", "sinh(1)", ""),
        ("c", "cosh(n / 2)", ""),
        ("t", "tanh(0.5)", ""),
        ("back_s", "asinh(1)", ""),
        ("back_c", "acosh(n - 1)", ""),
        ("back_t", "atanh(0.5)", ""),
        ("sag", "w * (cosh(n / 2) - 1)", "in"),
    ]);
    for units in ["mm", "in"] {
        let (doc, _) = import(design(units, &params, json!([])));
        assert_parameters(
            &doc,
            &[
                // (e - 1/e) / 2, (e^1.5 + e^-1.5) / 2, (e - 1) / (e + 1).
                ("s", "sinh(1 rad)", 1.175_201_193_643_8),
                ("c", "cosh(n / 2 * (1 rad))", 2.352_409_615_243_2),
                ("t", "tanh(0.5 rad)", 0.462_117_157_260_0),
                // ln(1 + sqrt 2), ln(2 + sqrt 3), ln(3) / 2.
                ("back_s", "asinh(1) / (1 rad)", 0.881_373_587_019_5),
                ("back_c", "acosh(n - 1) / (1 rad)", 1.316_957_896_924_8),
                ("back_t", "atanh(0.5) / (1 rad)", 0.549_306_144_334_1),
                // 101.6 mm times 1.3524096152432.
                ("sag", "w * (cosh(n / 2 * (1 rad)) - 1)", 137.404_816_908_7),
            ],
        );
    }
}

/// A rounding of something that cannot be told to be a length is an error
/// with its reason where the units differ, not another value (mitcad#7185).
#[test]
fn a_rounding_that_cannot_be_told_apart_is_an_error() {
    let params = parameters(&[("cut", "floor(w^n / w^2)", "mm")]);
    let error = |units: &str| {
        let (doc, report) = import(design(units, &params, json!([])));
        let cut = report.parameters.iter().find(|p| p.name == "cut").unwrap();
        assert_eq!(
            doc.parameters().find("cut").is_none(),
            cut.error.is_some(),
            "{units}"
        );
        cut.error.clone()
    };
    let said = error("in").unwrap();
    assert!(said.contains("cannot be told"), "{said}");
    assert_eq!(error("mm"), None);
}

/// A remainder is never negative, and 0 where the quotient is a whole
/// number up to float noise (mitcad#7188): of numbers and lengths, with a
/// negative value on either side.
#[test]
fn a_remainder_is_the_files() {
    let params = parameters(&[
        ("back", "-1 % 3", ""),
        ("called", "mod(-7, n)", ""),
        ("under", "5 % -3", ""),
        ("whole", "3 in % 1 in", "in"),
        ("tenths", "mod(0.3, 0.1)", ""),
        ("rest", "mod(-w, 1.5 in)", "in"),
        ("across", "w % -3 in", "in"),
    ]);
    let mut features = block();
    features[0]["length"] = json!("w % 1.5");
    for (units, length) in [
        // 4 in less 2 of 1.5 in; 101.6 mm less 67 of 1.5 mm.
        ("in", ("d1", "mod(w; 1.5 in)", 25.4)),
        ("mm", ("d1", "mod(w; 1.5)", 1.1)),
    ] {
        let (doc, _) = import(design(units, &params, features.clone()));
        assert_parameters(
            &doc,
            &[
                // -1 + 3, -7 + 9, 5 - 3.
                ("back", "mod(-1; 3)", 2.0),
                ("called", "mod(-7; abs(n))", 2.0),
                ("under", "mod(5; abs(-3))", 2.0),
                ("whole", "mod(3 in; 1 in)", 0.0),
                ("tenths", "mod(0.3; 0.1)", 0.0),
                // -4 in + 4.5 in, 4 in - 3 in.
                ("rest", "mod(-w; 1.5 in)", 12.7),
                ("across", "mod(w; abs(-3 in))", 25.4),
                length,
            ],
        );
    }
}

/// A decimal comma in grouping parentheses is one, also at a number's start
/// and in a mixed number's fraction (mitcad#7188).
#[test]
fn a_decimal_comma_in_parentheses_comes_in() {
    let params = parameters(&[
        ("group", "(2,5 + n) * 2", ""),
        ("long", "(2,5 in + w) * 2", "in"),
        ("start", "(,5 + n) * 2", ""),
        ("fraction", "(2 1/8,5) * 17", ""),
        ("inner", "max((1,5), 1)", ""),
        ("outer", "(max(1,2) + ,5) * 2", ""),
    ]);
    for units in ["mm", "in"] {
        let (doc, _) = import(design(units, &params, json!([])));
        assert_parameters(
            &doc,
            &[
                ("group", "(2.5 + n) * 2", 11.0),
                // 13 in.
                ("long", "(2.5 in + w) * 2", 330.2),
                ("start", "(.5 + n) * 2", 7.0),
                // 2 times 1 / 8.5, as SolidCraft reads it.
                ("fraction", "2 * 1 / 8.5 * 17", 4.0),
                ("inner", "max(1.5; 1)", 1.5),
                ("outer", "(max(1; 2) + .5) * 2", 5.0),
            ],
        );
    }
}

/// A signum and a condition of a tiny value, a micrometre with the Greek
/// letter and full-width characters give the file's values (the same fault
/// elsewhere, mitcad#7188).
#[test]
fn signs_conditions_and_other_spellings_give_the_files_values() {
    let params = parameters(&[
        ("tiny", "sign(1 / 10000000000)", ""),
        ("minus", "sign(-w)", ""),
        ("none", "sign(w - 4 in)", ""),
        ("picked", "if(1 / 10000000000, 2, 3)", ""),
        ("other", "if(n - 3, 2, 3)", ""),
        ("micro", "5 \u{3bc}m", "mm"),
        (
            "wide",
            "\u{ff08}\u{ff12}\u{ff0c}\u{ff15} in + w\u{ff09}\u{ff0a}2",
            "in",
        ),
    ]);
    for units in ["mm", "in"] {
        let (doc, _) = import(design(units, &params, json!([])));
        assert_parameters(
            &doc,
            &[
                (
                    "tiny",
                    "sign(1 / 10000000000) - sign(-(1 / 10000000000))",
                    1.0,
                ),
                ("minus", "sign(-w) - sign(-(-w))", -1.0),
                ("none", "sign(w - 4 in) - sign(-(w - 4 in))", 0.0),
                ("picked", "if(1 / 10000000000; 2; 3)", 2.0),
                ("other", "if(n - 3; 2; 3)", 3.0),
                ("micro", "5 um", 0.005),
                // 13 in.
                ("wide", "(2.5 in + w) * 2", 330.2),
            ],
        );
    }
}
