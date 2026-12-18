// SPDX-License-Identifier: MIT
//! Surface Extrude, Surface Revolve and Surface Loft of a curve feature's
//! curve (mitcad#5021, GitHub mitcad/Mitcad#1670) with the mock kernel: a
//! Curve on Face on a cylindrical face, an Intersection Curve of a plane
//! and a block and a Helix Curve on the cylinder, each the `curves` of a
//! surface extrusion along a direction and of a surface revolution, and a
//! `feature_curve` section of a surface loft; the surfaces made again when
//! the curve changes, kept through save and reopen, failing in words when
//! the curve feature is suppressed; the refusals in words (no direction, a
//! feature that makes no curve, a solid extrusion, revolution or loft of
//! it, a projected axis, a perpendicular end without its face). Sketch
//! curves in these features stay as they were (`surface_modelling_tests`).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::ids::FeatureUid;
use mitcad_model::testing::{MockKernel, RoundFace};
use mitcad_model::topo::TopoName;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// The refusal of a command.
fn refused(doc: &mut Document<MockKernel>, value: Value) -> String {
    match doc.command(&value.to_string()) {
        Ok(result) => panic!("{value} was not refused: {result}"),
        Err(error) => error.to_string(),
    }
}

fn uid(name: &str) -> FeatureUid {
    name.parse().unwrap()
}

fn status(doc: &Document<MockKernel>, feature: &str) -> FeatureStatus {
    doc.status(uid(feature)).cloned().expect("recomputed")
}

fn ok(doc: &Document<MockKernel>, feature: &str) {
    assert_eq!(status(doc, feature), FeatureStatus::Ok, "{feature}");
}

/// The failure's message a person reads and its agents' text.
fn failure(doc: &Document<MockKernel>, feature: &str) -> (String, String) {
    match status(doc, feature) {
        FeatureStatus::Failed(error) => (error.message.clone(), error.agent_text().to_owned()),
        other => panic!("expected a failure of {feature}, got {other:?}"),
    }
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    command(doc, json!({"cmd": "add_feature", "def": def}))["uid"]
        .as_str()
        .expect("a uid")
        .to_owned()
}

fn add_refused(doc: &mut Document<MockKernel>, def: Value) -> String {
    refused(doc, json!({"cmd": "add_feature", "def": def}))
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

fn references(doc: &Document<MockKernel>, feature: &str, of: &str) -> bool {
    doc.feature(uid(feature))
        .unwrap()
        .def
        .references()
        .features
        .contains(&uid(of))
}

/// The block's side face over c1, which the tests make round.
fn side() -> String {
    "F2:side(c1[c4,c2])"
        .parse::<TopoName>()
        .unwrap()
        .to_string()
}

/// Sketch1 (F1) and a 60 x 40 block 20 high (Extrude1, F2, body F2.b0)
/// whose side face over c1 is a cylinder of 20 mm diameter about the Z
/// axis from z = 0.
fn cylinder_block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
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
    doc
}

fn curve_on_face(points: Value) -> Value {
    json!({"type": "curve_on_face", "face": {"body": "F2.b0", "face": side()}, "points": points})
}

fn surface_extrude(curve: &str) -> Value {
    json!({"type": "extrude", "surface": true, "curves": {"feature": curve},
           "direction": [0, 0, 1], "extent": {"type": "distance", "distance": 5},
           "operation": "new_body"})
}

fn surface_revolve(curve: &str) -> Value {
    json!({"type": "revolve", "surface": true, "curves": {"feature": curve}, "axis": "z",
           "extent": {"type": "angle", "angle": "90 deg"}, "operation": "new_body"})
}

fn surface_loft(first: &str, second: &str) -> Value {
    json!({"type": "loft", "surface": true, "operation": "new_body",
           "sections": [{"type": "feature_curve", "feature": first},
                        {"type": "feature_curve", "feature": second}]})
}

#[test]
fn a_curve_on_a_cylinder_is_extruded_revolved_and_lofted_as_surfaces() {
    let mut doc = cylinder_block();
    let curve = add(
        &mut doc,
        curve_on_face(json!([[10, 0, 5], [30, 0, 10], [50, 0, 15]])),
    );
    assert_eq!(curve, "F3");
    ok(&doc, &curve);

    // Extruded along +Z, its one piece the wall `F4:side(c1)`.
    let extrude = add(&mut doc, surface_extrude(&curve));
    ok(&doc, &extrude);
    assert_eq!(
        specs(&doc, &format!("extrude_sheet({extrude}:")).last(),
        Some(&format!(
            "extrude_sheet({extrude}: c1 along [0, 0, 1] 5 back 0)"
        ))
    );
    assert!(references(&doc, &extrude, &curve));
    // Turned a quarter about Z.
    let revolve = add(&mut doc, surface_revolve(&curve));
    ok(&doc, &revolve);
    let turned = specs(&doc, &format!("revolve_sheet({revolve}:"));
    assert!(
        turned
            .last()
            .is_some_and(|s| s.starts_with(&format!("revolve_sheet({revolve}: c1 angles 1.57"))),
        "{turned:?}"
    );
    assert!(references(&doc, &revolve, &curve));
    // Lofted to a second curve on the face.
    let other = add(
        &mut doc,
        curve_on_face(json!([[10, 0, 8], [30, 0, 12], [50, 0, 18]])),
    );
    let loft = add(&mut doc, surface_loft(&curve, &other));
    ok(&doc, &loft);
    assert_eq!(
        specs(&doc, &format!("loft_sheet({loft}:")).last(),
        Some(&format!(
            "loft_sheet({loft}: c1 | c1 ruled false closed false)"
        ))
    );
    assert!(references(&doc, &loft, &curve) && references(&doc, &loft, &other));

    // The curve edited to other points: each surface is made again from it.
    let before = [
        specs(&doc, &format!("extrude_sheet({extrude}:")).len(),
        specs(&doc, &format!("revolve_sheet({revolve}:")).len(),
        specs(&doc, &format!("loft_sheet({loft}:")).len(),
    ];
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": curve,
               "def": curve_on_face(json!([[5, 0, 4], [20, 0, 6], [40, 0, 9], [55, 0, 12]]))}),
    );
    ok(&doc, &curve);
    let after = [
        specs(&doc, &format!("extrude_sheet({extrude}:")).len(),
        specs(&doc, &format!("revolve_sheet({revolve}:")).len(),
        specs(&doc, &format!("loft_sheet({loft}:")).len(),
    ];
    for (k, feature) in [&extrude, &revolve, &loft].into_iter().enumerate() {
        ok(&doc, feature);
        assert!(after[k] > before[k], "{feature} was not made again");
    }

    // Saved and reopened: the same definitions, the surfaces made again.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.recompute();
    for feature in [&extrude, &revolve, &loft] {
        ok(&loaded, feature);
    }
    let file: Value = serde_json::from_str(&saved).unwrap();
    let text = file.to_string();
    assert!(
        text.contains(&format!("\"curves\":{{\"feature\":\"{curve}\"}}")),
        "{text}"
    );
    assert!(
        text.contains(&format!(
            "{{\"feature\":\"{curve}\",\"type\":\"feature_curve\"}}"
        )) || text.contains(&format!(
            "{{\"type\":\"feature_curve\",\"feature\":\"{curve}\"}}"
        )),
        "{text}"
    );

    // Suppressed, the curve feature has no curve: each surface says so.
    command(
        &mut doc,
        json!({"cmd": "suppress_feature", "uid": curve, "suppressed": true}),
    );
    for feature in [&extrude, &revolve, &loft] {
        let (message, agents) = failure(&doc, feature);
        assert!(message.contains("has no curve"), "{feature}: {message}");
        assert!(agents.contains("CurveOnFace1"), "{feature}: {agents}");
    }
}

#[test]
fn an_intersection_curve_and_a_helix_curve_are_extruded_revolved_and_lofted() {
    let mut doc = cylinder_block();
    let plane = |doc: &mut Document<MockKernel>, z: f64| {
        add(
            doc,
            json!({"type": "construction_plane", "definition": {"type": "offset", "plane": "xy",
                   "distance": z}}),
        )
    };
    // The block's section at z = 10: four lines, one closed curve.
    let low = plane(&mut doc, 10.0);
    let section = add(
        &mut doc,
        json!({"type": "intersection_curve", "first": {"geometry": [low]},
               "second": {"geometry": [{"body": "F2.b0"}]}}),
    );
    ok(&doc, &section);
    let extrude = add(&mut doc, surface_extrude(&section));
    ok(&doc, &extrude);
    let pushed = specs(&doc, &format!("extrude_sheet({extrude}:"));
    let last = pushed.last().expect("extruded");
    for piece in ["c1", "c2", "c3", "c4"] {
        assert!(last.contains(piece), "{last}");
    }
    assert!(last.ends_with(" along [0, 0, 1] 5 back 0)"), "{last}");
    let revolve = add(&mut doc, surface_revolve(&section));
    ok(&doc, &revolve);
    // Lofted to the section at z = 15; it follows the plane.
    let high = plane(&mut doc, 15.0);
    let upper = add(
        &mut doc,
        json!({"type": "intersection_curve", "first": {"geometry": [high]},
               "second": {"geometry": [{"body": "F2.b0"}]}}),
    );
    let loft = add(&mut doc, surface_loft(&section, &upper));
    ok(&doc, &loft);
    let lofts = specs(&doc, &format!("loft_sheet({loft}:")).len();
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": high, "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 18}}}),
    );
    ok(&doc, &loft);
    assert!(specs(&doc, &format!("loft_sheet({loft}:")).len() > lofts);

    // A Helix Curve on the cylinder, one exact helix: extruded, turned,
    // lofted to another helix on it.
    let helix = add(
        &mut doc,
        json!({"type": "helix_curve", "axis": {"body": "F2.b0", "face": side()},
               "pitch": 5, "revolutions": 4}),
    );
    ok(&doc, &helix);
    let wall = add(&mut doc, surface_extrude(&helix));
    ok(&doc, &wall);
    assert_eq!(
        specs(&doc, &format!("extrude_sheet({wall}:")).last(),
        Some(&format!(
            "extrude_sheet({wall}: c1 along [0, 0, 1] 5 back 0)"
        ))
    );
    let turned = add(&mut doc, surface_revolve(&helix));
    ok(&doc, &turned);
    let other = add(
        &mut doc,
        json!({"type": "helix_curve", "axis": {"body": "F2.b0", "face": side()},
               "pitch": 4, "revolutions": 5}),
    );
    let lofted = add(&mut doc, surface_loft(&helix, &other));
    ok(&doc, &lofted);
    // The helix's pitch changed: the surfaces are made again.
    let made = specs(&doc, &format!("extrude_sheet({wall}:")).len();
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": helix, "def": {"type": "helix_curve",
               "axis": {"body": "F2.b0", "face": side()}, "pitch": 4, "revolutions": 5}}),
    );
    for feature in [&wall, &turned] {
        ok(&doc, feature);
    }
    assert!(specs(&doc, &format!("extrude_sheet({wall}:")).len() > made);
}

#[test]
fn a_curve_feature_in_these_features_is_refused_in_words() {
    let mut doc = cylinder_block();
    let curve = add(
        &mut doc,
        curve_on_face(json!([[10, 0, 5], [30, 0, 10], [50, 0, 15]])),
    );
    // No direction: a curve feature's curve lies in no sketch plane.
    let mut no_direction = surface_extrude(&curve);
    no_direction.as_object_mut().unwrap().remove("direction");
    let message = add_refused(&mut doc, no_direction);
    assert!(
        message.contains("give the direction to extrude it along"),
        "{message}"
    );
    // A feature that makes no curve.
    let message = add_refused(&mut doc, surface_extrude("F2"));
    assert!(message.contains("makes no curve"), "{message}");
    let message = add_refused(&mut doc, surface_revolve("F2"));
    assert!(message.contains("makes no curve"), "{message}");
    let message = add_refused(&mut doc, surface_loft(&curve, "F2"));
    assert!(message.contains("makes no curve"), "{message}");
    // A solid extrusion, revolution or loft of it: a surface only.
    let mut solid = surface_extrude(&curve);
    solid.as_object_mut().unwrap().remove("surface");
    let message = add_refused(&mut doc, solid);
    assert!(message.contains("takes sketch profiles"), "{message}");
    let mut solid = surface_revolve(&curve);
    solid.as_object_mut().unwrap().remove("surface");
    let message = add_refused(&mut doc, solid);
    assert!(message.contains("takes sketch profiles"), "{message}");
    let other = add(
        &mut doc,
        curve_on_face(json!([[10, 0, 8], [30, 0, 12], [50, 0, 18]])),
    );
    let mut solid = surface_loft(&curve, &other);
    solid.as_object_mut().unwrap().remove("surface");
    let message = add_refused(&mut doc, solid);
    assert!(
        message.contains("only a surface loft has sections of curves"),
        "{message}"
    );
    // A projected axis: there is no sketch plane to project it into.
    let mut projected = surface_revolve(&curve);
    projected
        .as_object_mut()
        .unwrap()
        .insert("project_axis".to_owned(), json!(true));
    let message = add_refused(&mut doc, projected);
    assert!(message.contains("project the axis"), "{message}");
    // A perpendicular end needs the face the curve lies on.
    let mut perpendicular = surface_loft(&curve, &other);
    perpendicular.as_object_mut().unwrap().insert(
        "start_condition".to_owned(),
        json!({"type": "perpendicular", "weight": 1}),
    );
    let message = add_refused(&mut doc, perpendicular);
    assert!(
        message.contains("perpendicular needs the face"),
        "{message}"
    );
    // A curve feature's curve beside sketch curves' fields is no input.
    let message = add_refused(
        &mut doc,
        json!({"type": "extrude", "surface": true,
               "curves": {"feature": curve, "sketch": "F1", "curves": ["c1"]},
               "direction": [0, 0, 1], "extent": {"type": "distance", "distance": 5},
               "operation": "new_body"}),
    );
    assert!(!message.is_empty());
}
