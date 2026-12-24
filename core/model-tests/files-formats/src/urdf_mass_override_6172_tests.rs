// SPDX-License-Identifier: MIT
//! Mass overrides in the inertials of URDF links (mitcad#6172, a follow-up
//! of mitcad#5822) with the mock kernel, whose blocks have a mass and a
//! center but no moments of their own. No joints: every link's frame is the
//! design's, so an inertial reads in design coordinates (metres, kg m²).

use std::collections::BTreeMap;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap_or(Value::Null)
}

/// A block of 10 x 10 x 5 at x = `x` in the active component; its body.
fn block(doc: &mut Document<MockKernel>, x: f64) -> String {
    let sketch = command(doc, json!({"cmd": "sketch.create"}))["uid"].clone();
    command(
        doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [x, 0], "width": 10,
               "height": 10}),
    );
    let made = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": sketch, "region": R}],
               "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}}),
    );
    format!("{}.b0", made["uid"].as_str().unwrap())
}

fn component(doc: &mut Document<MockKernel>, name: &str, transform: Value) {
    command(
        doc,
        json!({"cmd": "create_component", "name": name, "transform": transform}),
    );
}

fn root(doc: &mut Document<MockKernel>) {
    command(doc, json!({"cmd": "activate_component", "component": "C0"}));
}

/// A link's `inertial`: the mass (kg), the center (m) and `ixx`, `iyy`,
/// `izz`, `ixy`, `ixz`, `iyz` (kg m²).
#[derive(Debug)]
struct Written {
    mass: f64,
    center: Vec<f64>,
    inertia: Vec<f64>,
}

/// The exported links' inertials by the links' names, and the warnings.
fn exported(doc: &mut Document<MockKernel>) -> (BTreeMap<String, Written>, Vec<String>) {
    let dir = mitcad_model::testing::unique_temp_dir("urdf-mass-override");
    let path = dir.join("robot.urdf");
    let result = command(
        doc,
        json!({"cmd": "export", "path": path.to_str().unwrap(), "refinement": "low"}),
    );
    let text = std::fs::read_to_string(dir.join("robot/urdf/robot.urdf")).unwrap();
    let xml = roxmltree::Document::parse(&text).unwrap();
    let links = xml
        .root_element()
        .children()
        .filter(|n| n.has_tag_name("link"))
        .map(|link| {
            let inertial = link
                .children()
                .find(|n| n.has_tag_name("inertial"))
                .unwrap();
            let read = |tag: &str, name: &str| -> Vec<f64> {
                inertial
                    .children()
                    .find(|n| n.has_tag_name(tag))
                    .and_then(|n| n.attribute(name))
                    .unwrap_or_else(|| panic!("no {tag} {name}: {text}"))
                    .split_whitespace()
                    .map(|v| v.parse().unwrap())
                    .collect()
            };
            let written = Written {
                mass: read("mass", "value")[0],
                center: read("origin", "xyz"),
                inertia: ["ixx", "iyy", "izz", "ixy", "ixz", "iyz"]
                    .iter()
                    .map(|name| read("inertia", name)[0])
                    .collect(),
            };
            (link.attribute("name").unwrap().to_owned(), written)
        })
        .collect();
    let warnings = result["warnings"]
        .as_array()
        .map(|list| {
            list.iter()
                .map(|w| w.as_str().unwrap_or_default().to_owned())
                .collect()
        })
        .unwrap_or_default();
    (links, warnings)
}

fn near(actual: &[f64], expected: &[f64], what: &str) {
    assert!(
        actual.len() == expected.len()
            && actual
                .iter()
                .zip(expected)
                .all(|(a, b)| (a - b).abs() <= 1e-9),
        "{what}: {actual:?} instead of {expected:?}"
    );
}

/// A component's override gives its link's inertial: all of it as entered
/// (Base), or the mass with the center and the moments estimated from its
/// bodies, turned with the placement (Arm, whose sub-component's own
/// override does not count again). Each of a definition's occurrences lies
/// in a link of its own, which gets the whole mass, so nothing is split; an
/// occurrence's own override comes before the definition's.
#[test]
fn a_component_override_gives_its_links_inertial() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().physical.set(true);
    component(&mut doc, "Base", json!({"translation": [0, 0, 0]}));
    block(&mut doc, 0.0);
    root(&mut doc);
    component(
        &mut doc,
        "Arm",
        json!({"translation": [100, 20, 0],
               "rotation": {"axis": [0, 0, 1], "angle": std::f64::consts::FRAC_PI_2}}),
    );
    block(&mut doc, 0.0);
    component(&mut doc, "Tip", json!({"translation": [40, 0, 0]}));
    block(&mut doc, 0.0);
    root(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": "Arm:1",
               "transform": {"translation": [300, 0, 0]}}),
    );
    for values in [
        json!({"component": "Base", "mass": 2, "center": [1, 2, 3],
               "inertia": {"ixx": 30, "iyy": 40, "izz": 50, "ixy": 5, "ixz": -4, "iyz": 3}}),
        json!({"component": "Arm", "mass": 1.5}),
        json!({"component": "Tip", "mass": 9}),
    ] {
        let mut asked = values;
        asked["cmd"] = json!("override_mass_properties");
        command(&mut doc, asked);
    }

    let (links, warnings) = exported(&mut doc);
    let base = &links["Base_1"];
    near(&[base.mass], &[2.0], "Base's mass");
    near(&base.center, &[0.001, 0.002, 0.003], "Base's center");
    near(
        &base.inertia,
        &[30e-6, 40e-6, 50e-6, 5e-6, -4e-6, 3e-6],
        "Base's moments",
    );
    // Arm's two bodies are centered at (5, 5) and (45, 5) of Arm, turned a
    // quarter: 40 mm apart along Y, 0.75 kg each.
    let arm = &links["Arm_1"];
    near(&[arm.mass], &[1.5], "Arm's mass");
    near(&arm.center, &[0.095, 0.045, 0.0025], "Arm's center");
    near(
        &arm.inertia,
        &[600e-6, 0.0, 600e-6, 0.0, 0.0, 0.0],
        "Arm's moments",
    );
    let copy = &links["Arm_2"];
    near(&[copy.mass], &[1.5], "the copy's mass");
    near(&copy.center, &[0.325, 0.005, 0.0025], "the copy's center");
    near(
        &copy.inertia,
        &[0.0, 600e-6, 600e-6, 0.0, 0.0, 0.0],
        "the copy's moments",
    );
    let told = warnings.join("\n");
    assert!(
        !told.contains("mass override") && !told.contains("no material"),
        "{told}"
    );

    command(
        &mut doc,
        json!({"cmd": "override_mass_properties", "occurrence": "Arm:2", "mass": 0.75}),
    );
    let (links, _) = exported(&mut doc);
    near(&[links["Arm_1"].mass], &[1.5], "Arm:1's mass");
    near(&[links["Arm_2"].mass], &[0.75], "Arm:2's own mass");
}

/// Two overridden components in a rigid group are one link with both
/// masses; a body's own override gives the base link's; the default
/// density's warning counts only the body without an override.
#[test]
fn overrides_in_one_link_add_up() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().physical.set(true);
    let body = block(&mut doc, 0.0);
    for (name, y) in [("Left", 100), ("Right", 200), ("Plain", 300)] {
        component(&mut doc, name, json!({"translation": [0, y, 0]}));
        block(&mut doc, 0.0);
        root(&mut doc);
    }
    command(
        &mut doc,
        json!({"cmd": "add_rigid_group", "occurrences": ["Left:1", "Right:1"]}),
    );
    for values in [
        json!({"body": body, "mass": 300, "unit": "g", "center": [1, 2, 3]}),
        json!({"component": "Left", "mass": 1}),
        json!({"component": "Right", "mass": 3}),
    ] {
        let mut asked = values;
        asked["cmd"] = json!("override_mass_properties");
        command(&mut doc, asked);
    }

    let (links, warnings) = exported(&mut doc);
    let base = &links["base_link"];
    near(&[base.mass], &[0.3], "the body's mass");
    near(&base.center, &[0.001, 0.002, 0.003], "the body's center");
    // Centers at y = 105 (1 kg) and 205 (3 kg): 180 together, and
    // 1 · 75² + 3 · 25² kg mm² about X and Z.
    let group = &links["Left_1"];
    near(&[group.mass], &[4.0], "the group's mass");
    near(&group.center, &[0.005, 0.18, 0.0025], "the group's center");
    near(
        &group.inertia,
        &[7500e-6, 0.0, 7500e-6, 0.0, 0.0, 0.0],
        "the group's moments",
    );
    assert!(!links.contains_key("Right_1"), "{links:?}");
    assert!(
        warnings
            .iter()
            .any(|w| w.starts_with("1 body has no material")),
        "{warnings:?}"
    );
}
