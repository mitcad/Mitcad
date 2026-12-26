// SPDX-License-Identifier: MIT
//! Projected Curve (mitcad#4962, GitHub mitcad/Mitcad#1669) with the mock
//! kernel: an Intersection Curve whose one input is sketch curves and the
//! other faces or bodies sweeps the curves along their sketch's normal (or
//! a picked direction), both ways or one way, and sections the swept
//! surface with the faces; the curve is named `ProjectedCurve<n>`, is a
//! path for a Pipe, follows the sketch and the face, and is saved and read
//! back; its refusals are said in words. The geometry is checked with the
//! real kernel by `tools/cli/tests/projected_curve_4962.json`
//! (`cli.projected_curve_4962`).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::{MockKernel, RoundFace};
use mitcad_model::topo::TopoName;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .query(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn uid(name: &str) -> FeatureUid {
    name.parse().unwrap()
}

fn status(doc: &Document<MockKernel>, feature: &str) -> FeatureStatus {
    doc.status(uid(feature)).cloned().expect("recomputed")
}

fn error(doc: &Document<MockKernel>, feature: &str) -> String {
    match status(doc, feature) {
        FeatureStatus::Failed(message) => message.agent_text().to_owned(),
        other => panic!("expected a failure, got {other:?}"),
    }
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    command(doc, json!({"cmd": "add_feature", "def": def}))["uid"]
        .as_str()
        .expect("a uid")
        .to_owned()
}

fn specs(doc: &Document<MockKernel>, prefix: &str) -> Vec<String> {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .filter(|s| s.starts_with(prefix))
        .cloned()
        .collect()
}

/// The block's side face over c1, which the tests make a cylinder's.
fn side() -> String {
    "F2:side(c1[c4,c2])"
        .parse::<TopoName>()
        .unwrap()
        .to_string()
}

/// A mock kernel whose sections give `curves`.
fn kernel_giving(curves: Vec<Curve3>) -> MockKernel {
    let kernel = MockKernel::default();
    *kernel.crossing.borrow_mut() = Some(curves);
    kernel
}

/// What the kernel's section gives for a projected circle: one closed
/// curve on the face (a circle of radius 5 at z = 20 stands for it).
fn loop_on_face() -> Curve3 {
    Curve3::Conic {
        center: [30.0, 20.0, 20.0],
        normal: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        major: 5.0,
        minor: 5.0,
        start: 0.0,
        end: std::f64::consts::TAU,
        closed: true,
    }
}

/// Sketch1 (F1) and a 60 x 40 block 20 high (Extrude1, F2, body F2.b0)
/// whose side face over c1 is a cylinder's; the parameter `d` = 10 and
/// Sketch3 (F3) on `plane` with a circle `d` across at (30, 20), c1.
fn design(kernel: MockKernel, plane: &str) -> Document<MockKernel> {
    let mut doc = Document::new(kernel);
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60,
               "height": 40}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}),
    );
    doc.kernel().round_faces.borrow_mut().insert(
        side(),
        RoundFace::cylinder([0.0, 0.0, 0.0], 10.0, 20.0, [1.0, 0.0, 0.0]),
    );
    doc.kernel().surfaces.borrow_mut().insert(
        side(),
        SurfaceGeometry::Cylinder {
            origin: [0.0, 0.0, 10.0],
            axis: [0.0, 0.0, 1.0],
            radius: 10.0,
        },
    );
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "d", "value": 10}),
    );
    command(&mut doc, json!({"cmd": "sketch.create", "plane": plane}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F3", "center": [30, 20], "diameter": "d"}),
    );
    doc
}

/// A Projected Curve of Sketch3's circle onto the side face, with the
/// extra fields `more`.
fn projected(more: Value) -> Value {
    let mut def = json!({"type": "intersection_curve",
        "first": {"sketch": "F3", "curves": ["c1"]},
        "second": {"geometry": [{"body": "F2.b0", "face": side()}]}});
    if let (Some(def), Some(more)) = (def.as_object_mut(), more.as_object()) {
        for (key, value) in more {
            def.insert(key.clone(), value.clone());
        }
    }
    def
}

/// The last surface sweep the kernel was asked for: its direction (as the
/// mock writes it), its length along it and its length back.
fn last_sweep(doc: &Document<MockKernel>) -> (String, f64, f64) {
    let asked = specs(doc, "extrude_sheet(");
    let last = asked.last().expect("a surface sweep").clone();
    let (_, rest) = last.split_once(" along [").expect(&last);
    let (direction, rest) = rest.split_once("] ").expect(&last);
    let (one, two) = rest
        .trim_end_matches(')')
        .split_once(" back ")
        .expect(&last);
    (
        direction.to_owned(),
        one.parse().expect(&last),
        two.parse().expect(&last),
    )
}

#[test]
fn a_circle_projected_onto_a_face_both_ways_and_one_way_follows_sketch_and_face() {
    let mut doc = design(kernel_giving(vec![loop_on_face()]), "xy");
    let curve = add(&mut doc, projected(json!({})));
    assert_eq!(curve, "F4");
    assert_eq!(status(&doc, "F4"), FeatureStatus::Ok);
    // Named as a Projected Curve, a curve feature as every curve: listed
    // by the feature_curves query (the Construction folder).
    let curves = query(&doc, json!({"query": "feature_curves"}));
    assert_eq!(curves[0]["name"], "ProjectedCurve1", "{curves}");
    assert_eq!(curves[0]["uid"], "F4", "{curves}");
    let made = doc.feature_curve(uid("F4")).expect("a curve");
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].name, "F4:curve1");
    assert_eq!(made[0].curve, loop_on_face());
    // Both ways along the sketch's normal, through the block.
    let (direction, one, two) = last_sweep(&doc);
    assert_eq!(direction, "0, 0, 1");
    assert!(one > 20.0 && two == one, "{one} {two}");
    // The swept surface sectioned with the picked face only.
    let asked = specs(&doc, "shape_section ");
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(
        asked[0].starts_with("shape_section extrude_sheet(F4,sheet) with ")
            && asked[0].ends_with(&format!("[{}]", side())),
        "{asked:?}"
    );

    // A Pipe along it.
    let pipe = add(
        &mut doc,
        json!({"type": "pipe", "path": {"feature": "F4"}, "size": 2, "operation": "new_body"}),
    );
    assert_eq!(status(&doc, &pipe), FeatureStatus::Ok);

    // One way: only along the normal.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F4", "def": projected(json!({"both_sides": false}))}),
    );
    assert_eq!(status(&doc, "F4"), FeatureStatus::Ok);
    let (direction, one, two) = last_sweep(&doc);
    assert_eq!(direction, "0, 0, 1");
    assert!(one > 20.0 && two == 0.0, "{one} {two}");
    // Flipped: one way against it.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F4",
               "def": projected(json!({"both_sides": false, "flip": true}))}),
    );
    assert_eq!(status(&doc, "F4"), FeatureStatus::Ok);
    let (direction, _, two) = last_sweep(&doc);
    assert_eq!(direction, "0, 0, -1");
    assert_eq!(two, 0.0);

    // Made again when the sketch changes (the circle's diameter) and when
    // the face changes (the block's height).
    let before = specs(&doc, "extrude_sheet(F4").len();
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "d", "value": 12}),
    );
    assert_eq!(status(&doc, "F4"), FeatureStatus::Ok);
    let after_sketch = specs(&doc, "extrude_sheet(F4").len();
    assert!(after_sketch > before, "{before} {after_sketch}");
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
               "extent": {"type": "distance", "distance": 30}, "operation": "new_body"}}),
    );
    assert_eq!(status(&doc, "F4"), FeatureStatus::Ok);
    let after_face = specs(&doc, "extrude_sheet(F4").len();
    assert!(after_face > after_sketch, "{after_sketch} {after_face}");
    assert_eq!(status(&doc, &pipe), FeatureStatus::Ok);

    // Saved with its one side and flip, and read back as it was.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let def = file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["type"] == "intersection_curve")
        .cloned()
        .expect("the curve saved");
    assert_eq!(def["both_sides"], json!(false), "{def}");
    assert_eq!(def["flip"], json!(true), "{def}");
    assert!(def.get("direction").is_none(), "{def}");
    let mut loaded = Document::from_json(&saved, kernel_giving(vec![loop_on_face()])).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.recompute();
    assert_eq!(status(&loaded, "F4"), FeatureStatus::Ok);
    assert_eq!(status(&loaded, &pipe), FeatureStatus::Ok);
    let (direction, _, two) = last_sweep(&loaded);
    assert_eq!(direction, "0, 0, -1");
    assert_eq!(two, 0.0);
    let curves = query(&loaded, json!({"query": "feature_curves"}));
    assert_eq!(curves[0]["name"], "ProjectedCurve1", "{curves}");
}

#[test]
fn a_spline_projected_along_a_picked_direction() {
    // A spline on XY projected along a fixed axis at an angle to the
    // sketch's normal (0, 0.6, 0.8) onto the whole body.
    let mut doc = design(kernel_giving(vec![loop_on_face()]), "xy");
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.spline", "sketch": "F3", "points": [[10, 5], [30, 10], [50, 5]]}),
    );
    let id = made["made"][0].as_str().expect("the spline").to_owned();
    let curve = add(
        &mut doc,
        json!({"type": "intersection_curve",
               "first": {"sketch": "F3", "curves": [id]},
               "second": {"geometry": [{"body": "F2.b0"}]},
               "direction": {"origin": [0, 0, 0], "direction": [0, 3, 4]}, "both_sides": false}),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok, "{}", doc.to_json());
    let (direction, one, two) = last_sweep(&doc);
    assert_eq!(direction, "0, 0.6, 0.8");
    assert!(one > 0.0 && two == 0.0, "{one} {two}");
    let curves = query(&doc, json!({"query": "feature_curves"}));
    assert_eq!(curves[0]["name"], "ProjectedCurve1", "{curves}");
    // The whole body taken: the section names no face.
    let asked = specs(&doc, "shape_section ");
    assert!(
        asked.last().is_some_and(|s| s
            .starts_with(&format!("shape_section extrude_sheet({curve},sheet) with "))
            && !s.contains(&side())),
        "{asked:?}"
    );
    // The direction is saved and read back.
    let saved = doc.to_json();
    let loaded = Document::from_json(&saved, kernel_giving(vec![loop_on_face()])).unwrap();
    assert_eq!(loaded.to_json(), saved);
    let feature = query(&loaded, json!({"query": "feature", "uid": curve}));
    assert_eq!(
        feature["def"]["direction"]["direction"][2].as_f64(),
        Some(4.0),
        "{feature}"
    );

    // Along the sketch's own plane the curves would sweep along
    // themselves: refused in words.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": curve, "def": {"type": "intersection_curve",
               "first": {"sketch": "F3", "curves": [id]},
               "second": {"geometry": [{"body": "F2.b0"}]}, "direction": "x"}}),
    );
    let message = error(&doc, &curve);
    assert!(message.contains("lies in the sketch's plane"), "{message}");
}

#[test]
fn a_projection_that_misses_is_refused_in_words_and_one_on_both_sides_kept() {
    // Nothing where the projection meets the faces.
    let mut doc = design(kernel_giving(Vec::new()), "xy");
    let curve = add(&mut doc, projected(json!({"both_sides": false})));
    let message = error(&doc, &curve);
    assert!(
        message.contains("do not meet the faces or bodies")
            && message.contains("project the other way, or both ways"),
        "{message}"
    );
    // Two loops apart (both sides of a cylinder): both kept (mitcad#6788),
    // as far from where the circle starts, at (35, 20, 0), as each other.
    let far = Curve3::Conic {
        center: [30.0, 20.0, -20.0],
        normal: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        major: 5.0,
        minor: 5.0,
        start: 0.0,
        end: std::f64::consts::TAU,
        closed: true,
    };
    doc.clear_memory_cache();
    *doc.kernel().crossing.borrow_mut() = Some(vec![far.clone(), loop_on_face()]);
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": curve, "def": projected(json!({}))}),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    let made = |doc: &Document<MockKernel>| -> Vec<(String, Curve3)> {
        doc.feature_curve(uid(&curve))
            .expect("a curve")
            .iter()
            .map(|p| (p.name.clone(), p.curve.clone()))
            .collect()
    };
    assert_eq!(
        made(&doc),
        [
            (format!("{curve}:curve1"), loop_on_face()),
            (format!("{curve}:curve2"), far.clone())
        ]
    );
    // A Pipe along both is refused in words, without coordinates or names.
    let pipe = add(
        &mut doc,
        json!({"type": "pipe", "path": {"feature": curve}, "size": 2, "operation": "new_body"}),
    );
    let FeatureStatus::Failed(refused) = status(&doc, &pipe) else {
        panic!("the pipe did not fail");
    };
    assert!(
        refused.message.contains("in 2 separate runs") && !refused.message.contains('('),
        "{refused:?}"
    );
    // A keep point under the block keeps the loop there, and the pipe runs
    // round it.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": curve, "def": projected(json!({"keep": [30, 26, -19]}))}),
    );
    assert_eq!(made(&doc), [(format!("{curve}:curve1"), far)]);
    assert_eq!(status(&doc, &pipe), FeatureStatus::Ok);
}

#[test]
fn only_a_projection_takes_a_direction_one_side_or_a_flip_and_no_plane() {
    let mut doc = design(MockKernel::default(), "xy");
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xz"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F4", "start": [0, -5], "end": [60, -5]}),
    );
    // Two sketches' curves: no direction, one side or flip.
    for extra in [
        json!({"direction": "z"}),
        json!({"both_sides": false}),
        json!({"flip": true}),
    ] {
        let mut def = json!({"type": "intersection_curve",
            "first": {"sketch": "F3", "curves": ["c1"]},
            "second": {"sketch": "F4", "curves": ["c1"]}});
        for (key, value) in extra.as_object().unwrap() {
            def[key] = value.clone();
        }
        let refused = doc.command(&json!({"cmd": "add_feature", "def": def}).to_string());
        assert!(
            refused.as_ref().is_err_and(|e| e
                .to_string()
                .contains("taken only when sketch curves are projected")),
            "{extra}: {refused:?}"
        );
    }
    // Sketch curves onto a plane: faces or bodies are wanted.
    let refused = doc.command(
        &json!({"cmd": "add_feature", "def": {"type": "intersection_curve",
                "first": {"sketch": "F3", "curves": ["c1"]}, "second": {"geometry": ["xz"]}}})
        .to_string(),
    );
    assert!(
        refused
            .as_ref()
            .is_err_and(|e| e.to_string().contains("not onto a plane")),
        "{refused:?}"
    );
    // A direction that is neither an axis nor a plane.
    let refused = doc.command(
        &json!({"cmd": "add_feature", "def": projected(json!({"direction": {"body": "F2.b0"}}))})
            .to_string(),
    );
    assert!(
        refused
            .as_ref()
            .is_err_and(|e| e.to_string().contains("the projection direction")),
        "{refused:?}"
    );
    // An Intersection Curve of two sketches is still named so and saved
    // without the projection's fields.
    let curve = add(
        &mut doc,
        json!({"type": "intersection_curve",
               "first": {"sketch": "F3", "curves": ["c1"]},
               "second": {"sketch": "F4", "curves": ["c1"]}}),
    );
    let saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let def = saved["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == json!(curve) || f["type"] == "intersection_curve")
        .cloned()
        .expect("saved");
    for field in ["direction", "both_sides", "flip"] {
        assert!(def.get(field).is_none(), "{field}: {def}");
    }
    let names = query(&doc, json!({"query": "feature", "uid": curve}));
    assert_eq!(names["name"], "IntersectionCurve1", "{names}");
}
