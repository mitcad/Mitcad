// SPDX-License-Identifier: MIT
//! An assembly's computed Volume, Area and Mass as the totals of its
//! components (mitcad#4789) on the mock kernel: a root without bodies of
//! its own holding a copied design placed twice, a linked design (hidden)
//! and a sub-assembly whose only body is its sub-component's. The root's
//! values are the sums, each placement counted, equal to Physical
//! Properties' totals; `{Mass}` and `{Area}` fill in on the root and on an
//! occurrence, the Bill of Materials' property columns read a component's
//! values (one piece's, its quantity as before) and a title block field
//! `{Mass}` of the root's drawing shows the total. A body without a
//! material leaves the totals without a mass; a component without
//! sub-components has its body's values.

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drawing::DecimalSeparator;
use mitcad_model::ids::ComponentUid;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap_or(Value::Null)
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A part design: a 40 × 30 × `height` steel block in its root.
fn part(height: f64) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures.set(true);
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": height}, "operation": "new_body"}},
            {"cmd": "set_component_material", "component": "C0", "material": "steel"},
        ]),
    );
    doc
}

fn base(dir: &Path) -> String {
    dir.to_string_lossy().into_owned()
}

/// A 10 × 10 × `length` block of the active component: its body.
fn block(doc: &mut Document<MockKernel>, length: f64) -> String {
    command(
        doc,
        json!({"cmd": "add_feature", "def": {
            "type": "box", "plane": {"type": "origin", "plane": "xy"},
            "corner": [0, 0], "length": length, "width": 10, "height": 10,
            "operation": "new_body"
        }}),
    )["uid"]
        .as_str()
        .unwrap()
        .to_owned()
        + ".b0"
}

/// A new component `name` placed in the active component, which it
/// leaves active: its component and its occurrence.
fn component(doc: &mut Document<MockKernel>, name: &str) -> (String, String) {
    let made = command(doc, json!({"cmd": "create_component", "name": name}));
    (
        made["component"].as_str().unwrap().to_owned(),
        made["occurrence"].as_str().unwrap().to_owned(),
    )
}

fn activate_root(doc: &mut Document<MockKernel>) {
    command(doc, json!({"cmd": "activate_component", "component": "C0"}));
}

/// A computed value's number (mm³, mm², kg) of the first level the
/// `property_sets` query gives for `owner` (`{"component": …}`,
/// `{"occurrence": …}` or `{"body": …}`); none when it has no such value.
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
        .map(|p| {
            p["value"]
                .as_f64()
                .unwrap_or_else(|| panic!("{key} is no number: {p}"))
        })
}

fn of_component(doc: &Document<MockKernel>, component: &str, key: &str) -> Option<f64> {
    computed(doc, json!({"component": component}), key)
}

/// Equal but for rounding.
fn near(actual: f64, expected: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= 1e-9 * expected.abs().max(1.0),
        "{what}: {actual} is not {expected}"
    );
}

/// Physical Properties' total of the whole design.
fn physical_total(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "properties"}))["total"].clone()
}

/// A property set on `owner` (a component or an occurrence) in the set
/// Identity, as the answer gives it.
fn set(doc: &mut Document<MockKernel>, owner: &str, key: &str, value: &str) -> Value {
    command(
        doc,
        json!({"cmd": "set_property", "owner": owner, "set": "Identity", "key": key,
               "value": value}),
    )
}

/// The first sheet's TITLE field given `text`, as the title block editor
/// sends it.
fn title_text(doc: &mut Document<MockKernel>, text: &str) {
    let sheet = query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": 0}),
    )["sheets"][0]
        .clone();
    let mut layout = sheet["title_block_layout"].clone();
    for f in layout["fields"].as_array_mut().unwrap() {
        if f["label"] == "TITLE" {
            f["text"] = json!(text);
        }
    }
    command(
        doc,
        json!({"cmd": "edit_drawing_title_block", "drawing": "D1", "title_block": layout}),
    );
}

/// A title block field's text on the first sheet, by its label.
fn field(doc: &Document<MockKernel>, label: &str) -> String {
    let answer = query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": 0}),
    );
    answer["sheets"][0]["title_fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["label"] == label)
        .unwrap_or_else(|| panic!("no field {label}: {answer}"))["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn an_assemblys_volume_area_and_mass_are_the_totals_of_its_components() {
    let dir = mitcad_model::testing::unique_temp_dir("4789-assembly-totals");
    std::fs::write(dir.join("bracket.mitcad"), part(5.0).to_json()).unwrap();
    std::fs::write(dir.join("plate.mitcad"), part(8.0).to_json()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures.set(true);
    doc.kernel().physical.set(true);
    // Every body has a material: at least the design's.
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": "C0", "material": "steel"}),
    );
    // A copied design, placed twice.
    let copy = command(
        &mut doc,
        json!({"cmd": "insert_component", "path": "bracket.mitcad", "base": base(&dir),
               "name": "Bracket", "link": false}),
    );
    let bracket = copy["component"].as_str().unwrap().to_owned();
    command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": copy["occurrence"],
               "transform": [[1, 0, 0, 100], [0, 1, 0, 0], [0, 0, 1, 0]]}),
    );
    // A linked design, hidden: a total of the design, not of the view.
    let linked = command(
        &mut doc,
        json!({"cmd": "insert_component", "path": "plate.mitcad", "base": base(&dir),
               "name": "Plate", "link": true}),
    );
    let plate = linked["component"].as_str().unwrap().to_owned();
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_visible", "occurrence": linked["occurrence"],
               "visible": false}),
    );
    // A sub-assembly without bodies of its own: Frame holding Leg.
    activate_root(&mut doc);
    let (frame, frame_occurrence) = component(&mut doc, "Frame");
    let (leg, _) = component(&mut doc, "Leg");
    block(&mut doc, 60.0);
    activate_root(&mut doc);

    let total = physical_total(&doc);
    for (key, physical) in [("Volume", "volume"), ("Area", "area"), ("Mass", "mass")] {
        let one = |component: &str| {
            of_component(&doc, component, key).unwrap_or_else(|| panic!("{component} has no {key}"))
        };
        let (bracket_value, plate_value, leg_value) = (one(&bracket), one(&plate), one(&leg));
        for (name, value) in [
            ("Bracket", bracket_value),
            ("Plate", plate_value),
            ("Leg", leg_value),
        ] {
            assert!(value > 0.0, "{name}'s {key}: {value}");
        }
        // The sub-assembly: its sub-component's.
        near(one(&frame), leg_value, &format!("Frame's {key}"));
        // Its occurrence: its component's.
        near(
            computed(&doc, json!({"occurrence": frame_occurrence}), key)
                .unwrap_or_else(|| panic!("Frame's occurrence has no {key}")),
            leg_value,
            &format!("Frame's occurrence's {key}"),
        );
        // The root: each placement counted, the hidden one too.
        let root = one("C0");
        near(
            root,
            2.0 * bracket_value + plate_value + leg_value,
            &format!("the root's {key}"),
        );
        // As Physical Properties totals the same bodies.
        near(
            root,
            total[physical]
                .as_f64()
                .unwrap_or_else(|| panic!("no total {physical}: {total}")),
            &format!("the root's {key} and Physical Properties'"),
        );
    }

    // `{Mass}` and `{Area}` fill in on the root, without a warning.
    let mass_text = doc
        .component_property_of(ComponentUid::ROOT, None, "Mass")
        .expect("the root's mass");
    let area_text = doc
        .component_property_of(ComponentUid::ROOT, None, "Area")
        .expect("the root's area");
    let weight = set(&mut doc, "C0", "Weight", "{Mass}");
    assert_eq!(weight["text"], mass_text.as_str(), "{weight}");
    assert!(weight.get("warning").is_none(), "{weight}");
    let surface = set(&mut doc, "C0", "Surface", "{Area}");
    assert_eq!(surface["text"], area_text.as_str(), "{surface}");
    assert!(surface.get("warning").is_none(), "{surface}");
    // And on an occurrence: its component's.
    let frame_uid: ComponentUid = frame.parse().unwrap();
    let on_occurrence = set(&mut doc, &frame_occurrence, "Weight", "{Mass}");
    assert_eq!(
        on_occurrence["text"],
        doc.component_property_of(frame_uid, None, "Mass")
            .unwrap()
            .as_str(),
        "{on_occurrence}"
    );
    assert!(on_occurrence.get("warning").is_none(), "{on_occurrence}");

    // The Bill of Materials' property columns: one piece's values, the
    // quantity as before.
    let rows = query(
        &doc,
        json!({"query": "parts_list", "properties": ["Mass", "Area"]}),
    )["rows"]
        .clone();
    let row = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "Bracket")
        .unwrap_or_else(|| panic!("no Bracket: {rows}"))
        .clone();
    assert_eq!(row["quantity"], 2, "{row}");
    let bracket_uid: ComponentUid = bracket.parse().unwrap();
    for key in ["Mass", "Area"] {
        assert_eq!(
            row["properties"][key],
            doc.component_property_of(bracket_uid, None, key)
                .unwrap()
                .as_str(),
            "{row}"
        );
    }

    // A drawing of the root: a title block field `{Mass}` and `{Area}`
    // show the totals.
    command(&mut doc, json!({"cmd": "add_drawing", "template": "iso"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "scale": "1:2"}),
    );
    title_text(&mut doc, "M={Mass} A={Area}");
    let title = |key: &str| {
        doc.component_property_for_title(ComponentUid::ROOT, key, DecimalSeparator::Point)
            .unwrap_or_else(|| panic!("no {key} for the title block"))
    };
    let expected = format!("M={} A={}", title("Mass"), title("Area"));
    assert_eq!(field(&doc, "TITLE"), expected);
}

#[test]
fn a_body_without_a_material_leaves_the_totals_without_a_mass() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures.set(true);
    doc.kernel().physical.set(true);
    let (steel, _) = component(&mut doc, "Steel part");
    let body = block(&mut doc, 20.0);
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": steel, "material": "steel"}),
    );
    activate_root(&mut doc);
    let (bare, _) = component(&mut doc, "Bare part");
    block(&mut doc, 30.0);
    activate_root(&mut doc);

    // A component without sub-components: its body's values, Area too.
    for key in ["Volume", "Area", "Mass"] {
        near(
            of_component(&doc, &steel, key).unwrap_or_else(|| panic!("no {key}")),
            computed(&doc, json!({"body": body}), key)
                .unwrap_or_else(|| panic!("the body has no {key}")),
            key,
        );
    }
    // The part without a material has a volume and an area, no mass; and
    // so has the root.
    assert!(of_component(&doc, &bare, "Area").is_some());
    assert!(of_component(&doc, &bare, "Mass").is_none());
    for key in ["Volume", "Area"] {
        near(
            of_component(&doc, "C0", key).unwrap(),
            of_component(&doc, &steel, key).unwrap() + of_component(&doc, &bare, key).unwrap(),
            &format!("the root's {key}"),
        );
    }
    assert!(of_component(&doc, "C0", "Mass").is_none());
    let total = physical_total(&doc);
    assert!(total.get("mass").is_none(), "{total}");
    assert_eq!(total["no_material"], 1, "{total}");
}
