// SPDX-License-Identifier: MIT
//! Mass property overrides (mitcad#5822, GitHub #1825) on the mock kernel
//! (`MockKernel::physical`: the properties of the bodies' boxes): measured
//! masses of components give the assembly's total and center in Physical
//! Properties and at the Center of Mass marker; a body without a material
//! takes its measured mass; a component holding bodies and a sub-component
//! counts once with an estimate from its bodies, its child keeping its own
//! values when measured alone; given centers and moments turn with a
//! rotated placement; edits of the geometry and the material leave the
//! measured mass, Restore takes the current ones; undo, redo, save and
//! reopen keep them; Property Sets and the bill of materials agree. Each
//! placement of a part in a nested assembly counts its manual mass
//! (mitcad#8185).

use std::f64::consts::FRAC_PI_2;

use serde_json::{Value, json};

use mitcad_model::testing::MockKernel;
use mitcad_model::{BomView, Document};
use mitcad_model_api::{AnalysisApi, DocumentApi};

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap_or(Value::Null)
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(answer) => panic!("{command} was done: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn design() -> Document<MockKernel> {
    let doc = Document::new(MockKernel::default());
    doc.kernel().physical.set(true);
    doc.kernel().measures.set(true);
    doc
}

/// A 20 x 20 rectangle at `corner` extruded by `height` in the active
/// component (sketch `sketch`, the extrusion the next feature).
fn block(doc: &mut Document<MockKernel>, sketch: &str, corner: [f64; 2], height: f64) {
    command(
        doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": corner, "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": sketch, "region": R}],
                "extent": {"type": "distance", "distance": height}, "operation": "new_body"}},
        ]),
    );
}

fn root(doc: &mut Document<MockKernel>) {
    command(doc, json!({"cmd": "activate_component", "component": "C0"}));
}

fn near(actual: &Value, expected: f64, tolerance: f64) {
    let value = actual
        .as_f64()
        .unwrap_or_else(|| panic!("{actual} is no number"));
    assert!(
        (value - expected).abs() <= tolerance,
        "{actual} instead of {expected}"
    );
}

fn near_point(actual: &Value, expected: [f64; 3]) {
    for (i, expected) in expected.into_iter().enumerate() {
        near(&actual[i], expected, 1e-6);
    }
}

/// The marker's center and mass are the window's total's.
fn marker_agrees(doc: &Document<MockKernel>, answer: &Value) {
    let marker = query(doc, json!({"query": "center_of_mass"}));
    near(
        &marker["mass"],
        answer["total"]["mass"].as_f64().unwrap(),
        1e-12,
    );
    for i in 0..3 {
        near(
            &marker["center_of_mass"][i],
            answer["total"]["center_of_mass"][i].as_f64().unwrap(),
            1e-9,
        );
    }
}

/// A computed value of the first level of `property_sets` for `owner`.
fn computed(doc: &Document<MockKernel>, owner: Value, key: &str) -> Option<f64> {
    let mut asked = owner;
    asked["query"] = json!("property_sets");
    asked["computed"] = json!(true);
    let levels = query(doc, asked);
    levels["levels"][0]["sets"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["name"] == "Computed")
        .flat_map(|s| s["properties"].as_array().unwrap().clone())
        .find(|p| p["key"] == key)
        .and_then(|p| p["value"].as_f64())
}

/// The reported case: a 250 g battery centered at x = 0 and a 0.75 kg
/// motor at x = 100 weigh 1 kg with their center at x = 75 in the window
/// and at the marker; the motor's center moved to x = 120 gives x = 90.
/// Neither has a material: the measured masses count, never a default.
#[test]
fn measured_masses_give_the_assembly_total_and_center() {
    let mut doc = design();
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Battery",
               "transform": {"translation": [-10, -10, 0]}}),
    );
    block(&mut doc, "F1", [0.0, 0.0], 10.0);
    root(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Motor",
               "transform": {"translation": [90, -10, 0]}}),
    );
    block(&mut doc, "F3", [0.0, 0.0], 10.0);
    root(&mut doc);
    command(&mut doc, json!({"cmd": "add_center_of_mass"}));

    // Without overrides and materials: no mass anywhere.
    let answer = query(&doc, json!({"query": "properties"}));
    assert_eq!(answer["total"]["no_material"], 2, "{answer}");

    command(
        &mut doc,
        json!({"cmd": "override_mass_properties", "component": "Battery", "mass": 250, "unit": "g"}),
    );
    command(
        &mut doc,
        json!({"cmd": "override_mass_properties", "component": "Motor", "mass": 0.75}),
    );
    let answer = query(&doc, json!({"query": "properties"}));
    let total = &answer["total"];
    near(&total["mass"], 1.0, 1e-12);
    // The calculated centers, of the bodies' volumes (no material).
    near_point(&total["center_of_mass"], [75.0, 0.0, 5.0]);
    assert_eq!(total.get("no_material"), None, "{answer}");
    assert_eq!(total["overridden"], 2, "{answer}");
    for body in answer["bodies"].as_array().unwrap() {
        assert!(body["covered_by"].is_number(), "{answer}");
        // Its own row still says it has no material.
        assert_eq!(body["no_material"], true, "{answer}");
    }
    let marker = query(&doc, json!({"query": "center_of_mass"}));
    near_point(&marker["center_of_mass"], [75.0, 0.0, 5.0]);
    near(&marker["mass"], 1.0, 1e-12);
    assert_eq!(marker["bodies"], 2, "{marker}");
    assert_eq!(marker["without_material"], 0, "{marker}");
    marker_agrees(&doc, &answer);

    // The motor's center at x = 120 (30 mm along its own X).
    command(
        &mut doc,
        json!({"cmd": "override_mass_properties", "component": "Motor", "mass": 0.75,
               "center": [30, 10, 5]}),
    );
    let answer = query(&doc, json!({"query": "properties"}));
    near_point(&answer["total"]["center_of_mass"], [90.0, 0.0, 5.0]);
    marker_agrees(&doc, &answer);
    let text = doc
        .analysis(&json!({"query": "properties"}).to_string(), false)
        .unwrap();
    assert!(text.contains("Mass override of Motor"), "{text}");
    assert!(
        text.contains(
            "Total: mass 1.000000 kg, volume 8000.000 mm3, center of mass [90.000, 0.000, 5.000]"
        ),
        "{text}"
    );

    // The list of overrides.
    let listed = query(&doc, json!({"query": "mass_overrides"}));
    let overrides = listed["overrides"].as_array().unwrap();
    assert_eq!(overrides.len(), 2, "{listed}");
    assert_eq!(overrides[0]["target"]["name"], "Battery", "{listed}");
    near(&overrides[0]["stored"]["mass"], 0.25, 1e-15);
    assert_eq!(overrides[1]["stored"]["center"], json!([30.0, 10.0, 5.0]));
}

/// A body without a material takes its measured mass, center and inertia;
/// what no object has is refused in words; Restore takes the override
/// away and the body has no mass again.
#[test]
fn a_body_without_a_material_takes_its_measured_values() {
    let mut doc = design();
    block(&mut doc, "F1", [0.0, 0.0], 10.0);
    command(
        &mut doc,
        json!({"cmd": "override_mass_properties", "body": "F2.b0", "mass": 0.5}),
    );
    let answer = query(&doc, json!({"query": "properties"}));
    let body = &answer["bodies"][0];
    assert_eq!(body.get("no_material"), None, "{answer}");
    near(&body["mass"], 0.5, 1e-12);
    near(&body["counted_mass"], 0.5, 1e-12);
    // Mass alone: the volume's center, an estimate of the inertia.
    near_point(&body["center_of_mass"], [10.0, 10.0, 5.0]);
    assert_eq!(body["mass_override"]["manual"], json!(["mass"]), "{answer}");
    assert_eq!(body["mass_override"]["target"]["body"], "F2.b0");
    assert_eq!(body["calculated"].get("mass"), None, "{answer}");
    near(&answer["total"]["mass"], 0.5, 1e-12);
    assert_eq!(answer["total"].get("no_material"), None, "{answer}");
    let text = doc
        .analysis(&json!({"query": "properties"}).to_string(), false)
        .unwrap();
    assert!(
        text.contains("(F2.b0): no material, manual mass properties"),
        "{text}"
    );

    // Its own center and moments.
    command(
        &mut doc,
        json!({"cmd": "override_mass_properties", "body": "F2.b0", "mass": 0.5,
               "center": [1, 2, 3], "inertia": {"ixx": 10, "iyy": 20, "izz": 25, "ixy": 1}}),
    );
    let answer = query(&doc, json!({"query": "properties"}));
    let body = &answer["bodies"][0];
    near_point(&body["center_of_mass"], [1.0, 2.0, 3.0]);
    assert_eq!(
        body["inertia"],
        json!([[10.0, 1.0, 0.0], [1.0, 20.0, 0.0], [0.0, 0.0, 25.0]])
    );
    assert_eq!(
        body["mass_override"]["manual"],
        json!(["mass", "center", "inertia"])
    );
    // The calculated values for comparison.
    near_point(&body["calculated"]["center_of_mass"], [10.0, 10.0, 5.0]);

    // Refused: no mass, moments no object has, the root, an unknown unit;
    // nothing changed. (A negative mass and negative moments:
    // `MassOverride::check`'s own test.)
    let undo_label =
        |doc: &Document<MockKernel>| query(doc, json!({"query": "document"}))["undo"].clone();
    let before = undo_label(&doc);
    for (bad, words) in [
        (json!({"body": "F2.b0", "mass": 0}), "greater than zero"),
        (
            json!({"body": "F2.b0", "mass": 1, "inertia": {"ixx": 1, "iyy": 1, "izz": 3}}),
            "physically impossible",
        ),
        (json!({"component": "C0", "mass": 1}), "root component"),
        (json!({"body": "F2.b0", "mass": 1, "unit": "lb"}), "unit"),
        (json!({"mass": 1}), "name a body"),
    ] {
        let mut asked = bad.clone();
        asked["cmd"] = json!("override_mass_properties");
        let error = refused(&mut doc, asked);
        assert!(error.contains(words), "{bad}: {error}");
    }
    assert_eq!(undo_label(&doc), before);

    // Restore: no material, so no mass again.
    let restored = command(
        &mut doc,
        json!({"cmd": "restore_mass_properties", "body": "F2.b0"}),
    );
    assert_eq!(restored["changed"], true, "{restored}");
    assert_eq!(undo_label(&doc), "Restore Mass Properties of Body1");
    let answer = query(&doc, json!({"query": "properties"}));
    assert_eq!(answer["bodies"][0]["no_material"], true, "{answer}");
    assert_eq!(answer["total"]["no_material"], 1, "{answer}");
    // Nothing to restore: no undo step.
    let again = command(
        &mut doc,
        json!({"cmd": "restore_mass_properties", "body": "F2.b0"}),
    );
    assert_eq!(again["changed"], false, "{again}");
}

/// A component holding two bodies and a sub-component with a third:
/// its mass alone stands for all three once, at the center of their
/// volumes (none has a material); the sub-component's own override shows
/// when it is measured alone. Property Sets and the bill of materials take
/// the same masses.
#[test]
fn a_nested_component_counts_once_with_its_estimate() {
    let mut doc = design();
    command(&mut doc, json!({"cmd": "create_component", "name": "Pack"}));
    block(&mut doc, "F1", [0.0, 0.0], 10.0);
    block(&mut doc, "F3", [40.0, 0.0], 10.0);
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Cell",
               "transform": {"translation": [0, 40, 0]}}),
    );
    block(&mut doc, "F5", [0.0, 0.0], 10.0);
    root(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "override_mass_properties", "component": "Cell", "mass": 0.1}),
    );
    command(
        &mut doc,
        json!({"cmd": "override_mass_properties", "component": "Pack", "mass": 2.0}),
    );

    let answer = query(&doc, json!({"query": "properties"}));
    assert_eq!(answer["bodies"].as_array().unwrap().len(), 3, "{answer}");
    let groups = answer["overrides"].as_array().unwrap();
    assert_eq!(groups.len(), 1, "{answer}");
    assert_eq!(groups[0]["bodies"], 3, "{answer}");
    assert_eq!(groups[0]["target"]["name"], "Pack");
    near(&answer["total"]["mass"], 2.0, 1e-12);
    // The three 4000 mm³ blocks' centers (10, 10), (50, 10), (10, 50).
    near_point(
        &answer["total"]["center_of_mass"],
        [70.0 / 3.0, 70.0 / 3.0, 5.0],
    );
    assert_eq!(answer["total"]["overridden"], 1, "{answer}");
    let counted: f64 = answer["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["counted_mass"].as_f64().unwrap())
        .sum();
    assert!((counted - 2.0).abs() <= 1e-12, "{answer}");
    marker_agrees(&doc, &answer);

    // The sub-component alone keeps its own; the component alone, its own.
    let cell = query(&doc, json!({"query": "properties", "components": ["Cell"]}));
    near(&cell["total"]["mass"], 0.1, 1e-12);
    assert!(
        cell["components"][0]["component_override"].is_object(),
        "{cell}"
    );
    let pack = query(&doc, json!({"query": "properties", "components": ["Pack"]}));
    near(&pack["total"]["mass"], 2.0, 1e-12);

    // Property Sets: each component's own mass.
    let pack_mass = computed(&doc, json!({"component": "C1"}), "Mass");
    assert_eq!(pack_mass, Some(2.0));
    let cell_mass = computed(&doc, json!({"component": "C2"}), "Mass");
    assert_eq!(cell_mass, Some(0.1));
    // The bill of materials: Pack weighs its override, the design too.
    let list = doc.bom_view(BomView::Structured);
    assert_eq!(list.mass, Some(2.0), "{list:?}");
    let pack_row = list
        .rows
        .iter()
        .find(|r| r.component.to_string() == "C1")
        .unwrap();
    assert_eq!(pack_row.mass, Some(2.0));

    // Without Pack's, Cell's stands for its body and Pack's two bodies have
    // no mass: the total says so.
    command(
        &mut doc,
        json!({"cmd": "restore_mass_properties", "component": "Pack"}),
    );
    let answer = query(&doc, json!({"query": "properties"}));
    assert_eq!(answer["total"]["no_material"], 2, "{answer}");
    near(&answer["total"]["known_mass"], 0.1, 1e-12);
    assert_eq!(computed(&doc, json!({"component": "C1"}), "Mass"), None);
}

/// A center and moments given along a component's own axes turn with its
/// placement (turned 90 degrees about Z at (100, 20, 30)): the center lies
/// where the placement puts it and the tensor is L I Lᵀ, Ixx and Iyy
/// swapped and Ixy negated. A body's own override in that component turns
/// the same way.
#[test]
fn given_centers_and_moments_turn_with_the_placement() {
    let mut doc = design();
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Arm", "transform": {
            "translation": [100, 20, 30], "rotation": {"axis": [0, 0, 1], "angle": FRAC_PI_2}}}),
    );
    block(&mut doc, "F1", [0.0, 0.0], 20.0);
    root(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "override_mass_properties", "component": "Arm", "mass": 2.0,
               "center": [10, 0, 0], "inertia": {"ixx": 1, "iyy": 2, "izz": 2.5, "ixy": 0.5}}),
    );
    let answer = query(&doc, json!({"query": "properties"}));
    let group = &answer["overrides"][0];
    near_point(&group["center_of_mass"], [100.0, 30.0, 30.0]);
    let expected = [[2.0, -0.5, 0.0], [-0.5, 1.0, 0.0], [0.0, 0.0, 2.5]];
    for (i, row) in expected.iter().enumerate() {
        for (j, value) in row.iter().enumerate() {
            near(&group["inertia"][i][j], *value, 1e-12);
        }
    }
    // The total of one part is that part, about its own center.
    near_point(&answer["total"]["center_of_mass"], [100.0, 30.0, 30.0]);
    near(&answer["total"]["inertia"][0][1], -0.5, 1e-12);
    // The stored values stay in Arm's coordinates.
    assert_eq!(group["stored"]["center"], json!([10.0, 0.0, 0.0]));

    // The body's own, measured alone: moved and turned the same way.
    command(
        &mut doc,
        json!({"cmd": "override_mass_properties", "body": "F2.b0", "mass": 1.0,
               "center": [0, 10, 0], "inertia": {"ixx": 3, "iyy": 4, "izz": 5}}),
    );
    let alone = query(&doc, json!({"query": "properties", "bodies": ["F2.b0"]}));
    let body = &alone["bodies"][0];
    near_point(&body["center_of_mass"], [90.0, 20.0, 30.0]);
    near(&body["inertia"][0][0], 4.0, 1e-12);
    near(&body["inertia"][1][1], 3.0, 1e-12);
    // In the whole design Arm's stands for it.
    let answer = query(&doc, json!({"query": "properties"}));
    near(&answer["total"]["mass"], 2.0, 1e-12);
    assert_eq!(answer["bodies"][0]["covered_by"], 0, "{answer}");
}

/// Geometry and material edits leave a measured mass as it is; Restore
/// takes the current geometry and material; undo, redo, save and reopen
/// keep the override.
#[test]
fn edits_keep_the_measured_mass_and_restore_takes_the_current_values() {
    let mut doc = design();
    block(&mut doc, "F1", [0.0, 0.0], 10.0);
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": "F2.b0", "material": "steel"}),
    );
    command(
        &mut doc,
        json!({"cmd": "override_mass_properties", "body": "F2.b0", "mass": 0.3}),
    );
    let label =
        |doc: &Document<MockKernel>| query(doc, json!({"query": "document"}))["undo"].clone();
    assert_eq!(label(&doc), "Override Mass Properties of Body1");
    // A taller block of another material: still 0.3 kg.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": R}],
               "extent": {"type": "distance", "distance": 30}, "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": "F2.b0", "material": "aluminum"}),
    );
    let mass = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "properties"}))["bodies"][0]["mass"]
            .as_f64()
            .unwrap()
    };
    assert!((mass(&doc) - 0.3).abs() <= 1e-12);
    assert_eq!(computed(&doc, json!({"body": "F2.b0"}), "Mass"), Some(0.3));

    // Saved and opened again.
    // A read document builds its shapes at its first recompute.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.kernel().physical.set(true);
    opened.kernel().measures.set(true);
    command(&mut opened, json!({"cmd": "recompute"}));
    assert_eq!(
        query(&opened, json!({"query": "mass_overrides"}))["overrides"]
            .as_array()
            .map(Vec::len),
        Some(1),
        "the override was not read"
    );
    assert!((mass(&opened) - 0.3).abs() <= 1e-12);
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert_eq!(
        file["mass_overrides"],
        json!([{"body": "F2.b0", "mass": 0.3}])
    );

    // Restore: the current block (12000 mm³) of aluminum.
    command(
        &mut doc,
        json!({"cmd": "restore_mass_properties", "body": "F2.b0"}),
    );
    let current = 20.0 * 20.0 * 30.0 * 2.70e-6;
    assert!((mass(&doc) - current).abs() <= 1e-12);
    // Undo brings the override back, redo takes it away again.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!((mass(&doc) - 0.3).abs() <= 1e-12);
    command(&mut doc, json!({"cmd": "redo"}));
    assert!((mass(&doc) - current).abs() <= 1e-12);
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert_eq!(file.get("mass_overrides"), None);
}

/// A part calculated at 1 kg with a manual mass of 2 kg, placed twice in a
/// subassembly of the design (mitcad#8185): each placement is an entry of
/// 2 kg; 3 kg entered on one of them leaves the other, and restored it is
/// 2 kg again. The body measured alone keeps its own calculated mass.
#[test]
fn each_nested_placement_of_a_part_counts_its_manual_mass() {
    let mut doc = design();
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Assembly"}),
    );
    command(&mut doc, json!({"cmd": "create_component", "name": "Part"}));
    block(&mut doc, "F1", [0.0, 0.0], 10.0);
    command(
        &mut doc,
        json!({"cmd": "create_material", "id": "test_dense", "name": "Test dense", "density": 250}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": "F2.b0", "material": "test_dense"}),
    );
    root(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": "Assembly:1/Part:1",
               "transform": {"translation": [50, 0, 0]}}),
    );
    command(
        &mut doc,
        json!({"cmd": "override_mass_properties", "component": "Part", "mass": 2}),
    );
    let check = |doc: &Document<MockKernel>, masses: [f64; 2]| {
        let answer = query(doc, json!({"query": "properties"}));
        let entries = answer["overrides"].as_array().unwrap();
        assert_eq!(entries.len(), 2, "{answer}");
        for (entry, mass) in entries.iter().zip(masses) {
            assert_eq!(entry["bodies"], 1, "{answer}");
            near(&entry["mass"], mass, 1e-12);
        }
        near(&answer["total"]["mass"], masses[0] + masses[1], 1e-12);
        for body in answer["bodies"].as_array().unwrap() {
            near(&body["mass"], 1.0, 1e-9);
        }
    };
    check(&doc, [2.0, 2.0]);
    let second = doc.instances()[1].path_name.clone();
    command(
        &mut doc,
        json!({"cmd": "override_mass_properties", "occurrence": second, "mass": 3}),
    );
    check(&doc, [2.0, 3.0]);
    command(
        &mut doc,
        json!({"cmd": "restore_mass_properties", "occurrence": second}),
    );
    check(&doc, [2.0, 2.0]);
}
