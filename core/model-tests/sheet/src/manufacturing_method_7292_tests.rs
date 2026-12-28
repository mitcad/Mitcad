// SPDX-License-Identifier: MIT
//! A component's Manufacturing Method (mitcad#7292) on the mock kernel: what
//! Automatic is for each clue of the design, for none and for two at once;
//! the property set, copied, undone and shown in the Bill of Materials; a
//! purchased component without one; Sheet Rules' limits for the
//! Manufacturing Check, and files without either.

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{ComponentMethod, Document, ManufacturingMethod};
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};

type Doc = Document<MockKernel>;

const SET: &str = "Bill of Materials";
const KEY: &str = "Manufacturing Method";

fn query(doc: &Doc, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn try_command(doc: &mut Doc, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap_or(Value::Null))
        .map_err(|e| e.to_string())
}

fn command(doc: &mut Doc, command: Value) -> Value {
    try_command(doc, command.clone()).unwrap_or_else(|e| panic!("{command}: {e}"))
}

/// A new component beside the root's others, active.
fn component(doc: &mut Doc, name: &str) -> ComponentUid {
    command(doc, json!({"cmd": "activate_component", "component": "C0"}));
    let made = command(doc, json!({"cmd": "create_component", "name": name}));
    made["component"].as_str().unwrap().parse().unwrap()
}

fn solid(doc: &mut Doc) -> BodyUid {
    let added = doc
        .add_feature(
            &def(json!({"type": "box", "plane": "xy", "corner": [0, 0],
                        "length": 10, "width": 10, "height": 10, "operation": "new_body"})),
            None,
        )
        .unwrap();
    BodyUid::new(added.uid, 0)
}

/// A component with a 10 mm box.
fn block(doc: &mut Doc, name: &str) -> (ComponentUid, BodyUid) {
    let made = component(doc, name);
    (made, solid(doc))
}

fn rules(manufacturing: Option<Value>) -> Value {
    let mut rules = json!({"type":"sheet_rules","thickness":1,"bend_radius":2,
        "allowance":{"type":"k_factor","k":0.4},"reference_side":"front",
        "bend_relief":{"type":"round","width":1,"depth":3},
        "corner_relief":{"type":"rectangular","width":1,"depth":3}});
    if let Some(limits) = manufacturing {
        rules["manufacturing"] = limits;
    }
    rules
}

fn sheet_part(doc: &mut Doc, name: &str) -> ComponentUid {
    let made = component(doc, name);
    let rules = doc.add_feature(&def(rules(None)), None).unwrap().uid;
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(40.0), &num(20.0))
        .unwrap()
        .region;
    doc.add_feature(
        &def(
            json!({"type":"sheet_face","rules":rules,"profiles":[{"sketch":sketch,"region":region}]}),
        ),
        None,
    )
    .unwrap();
    made
}

fn setup(doc: &mut Doc, setup: Value) {
    command(doc, json!({"cmd": "cam_setup_add", "setup": setup}));
}

/// The design read back from its file's text and computed, as when it is
/// opened.
fn reopened(text: &str) -> Doc {
    let mut doc = Document::from_json(text, MockKernel::default()).unwrap();
    doc.recompute();
    doc
}

/// The component's only placement.
fn placement(doc: &Doc, component: ComponentUid) -> String {
    let occurrence = doc.assembly().occurrences_of(component).next().unwrap();
    occurrence.uid.to_string()
}

/// A body as its component's only placement places it, as a CNC setup names
/// it.
fn placed(doc: &Doc, component: ComponentUid, body: BodyUid) -> Value {
    json!({"body": body.to_string(), "occurrence": placement(doc, component)})
}

/// The property of a component's own level, as Properties shows it.
fn property(doc: &Doc, component: ComponentUid) -> Option<Value> {
    let levels = query(
        doc,
        json!({"query": "property_sets", "component": component}),
    );
    levels["levels"][0]["sets"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["name"] == SET)
        .flat_map(|s| s["properties"].as_array().unwrap().clone())
        .find(|p| p["key"] == KEY)
}

fn set(doc: &mut Doc, owner: &str, value: &str) -> Result<Value, String> {
    try_command(
        doc,
        json!({"cmd": "set_property", "owner": owner, "set": SET, "key": KEY, "value": value}),
    )
}

fn automatic(doc: &Doc, component: ComponentUid) -> Option<ManufacturingMethod> {
    doc.automatic_manufacturing_method(component, None)
}

#[test]
fn automatic_takes_each_clue_of_the_design_and_guesses_nothing() {
    let mut doc = Document::new(MockKernel::default());
    let plate = sheet_part(&mut doc, "Plate");
    assert_eq!(
        automatic(&doc, plate),
        Some(ManufacturingMethod::SheetMetal)
    );

    // Nothing is said of a plain block, nor of a component without bodies.
    let (bare, _) = block(&mut doc, "Bare");
    assert_eq!(automatic(&doc, bare), None);
    assert_eq!(
        doc.manufacturing_method(bare, None),
        ComponentMethod::Unknown
    );
    let empty = component(&mut doc, "Empty");
    assert_eq!(automatic(&doc, empty), None);

    // A body in a CNC setup, whatever else the design has.
    let (milled, milled_body) = block(&mut doc, "Milled");
    let machined = placed(&doc, milled, milled_body);
    setup(&mut doc, json!({"bodies": [machined]}));
    assert_eq!(automatic(&doc, milled), Some(ManufacturingMethod::Milling));
    assert_eq!(automatic(&doc, bare), None);
    // On a lathe: Turning.
    let (turned, turned_body) = block(&mut doc, "Turned");
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": {
            "id": "lathe",
            "machine": {
                "name": "Lathe", "controller": "fanuc_turning",
                "travel": {"min": [-60, -40, -300], "max": [150, 40, 200]},
                "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0, "nose_length": 0},
                "max_feed": 5000, "rapid_feed": 20000,
                "lathe": {"turret_stations": 12, "chuck_diameter": 160, "chuck_length": 50}}}}),
    );
    let machined = placed(&doc, turned, turned_body);
    setup(&mut doc, json!({"machine": "lathe", "bodies": [machined]}));
    assert_eq!(automatic(&doc, turned), Some(ManufacturingMethod::Turning));

    // A print bed direction, a print plate, a printer of its own.
    let (printed, printed_body) = block(&mut doc, "Printed");
    command(
        &mut doc,
        json!({"cmd": "set_print_orientation", "uid": printed_body.to_string(), "down": [0, 0, -1]}),
    );
    assert_eq!(
        automatic(&doc, printed),
        Some(ManufacturingMethod::Printing)
    );
    let (own_printer, _) = block(&mut doc, "Own Printer");
    command(
        &mut doc,
        json!({"cmd": "create_print_profile", "kind": "printer", "id": "bench", "name": "Bench",
               "values": {"nozzle_diameter": 0.4}}),
    );
    assert_eq!(automatic(&doc, own_printer), None);
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": own_printer, "set": "Print Printer",
               "key": "profile", "value": "bench"}),
    );
    assert_eq!(
        automatic(&doc, own_printer),
        Some(ManufacturingMethod::Printing)
    );
    let (plated, plated_body) = block(&mut doc, "Plated");
    command(&mut doc, json!({"cmd": "add_print_plate"}));
    command(
        &mut doc,
        json!({"cmd": "place_on_plate", "plate": "Plate 1",
               "items": [{"body": plated_body.to_string()}]}),
    );
    assert_eq!(automatic(&doc, plated), Some(ManufacturingMethod::Printing));
    assert_eq!(
        automatic(&doc, bare),
        None,
        "another plate's body is no clue"
    );

    // A Plastic Rule in the component.
    let (molded, _) = block(&mut doc, "Molded");
    doc.add_feature(
        &def(json!({"type": "plastic_rule", "rule_name": "ABS", "thickness": 1.5})),
        None,
    )
    .unwrap();
    assert_eq!(automatic(&doc, molded), Some(ManufacturingMethod::Molding));

    // Two at once: no guess, and none is stored.
    command(
        &mut doc,
        json!({"cmd": "set_print_orientation", "uid": milled_body.to_string(), "down": [0, 0, -1]}),
    );
    assert_eq!(automatic(&doc, milled), None);
    let shown = property(&doc, milled).unwrap();
    assert_eq!(shown["text"], "");
    assert_eq!(shown["value"], "Automatic");
    assert!(!doc.to_json().contains(KEY));
}

#[test]
fn a_setup_without_a_list_machines_every_body_but_what_holds_the_stock() {
    let mut doc = Document::new(MockKernel::default());
    let (part, _) = block(&mut doc, "Part");
    let (vise, vise_body) = block(&mut doc, "Vise");
    let holds = placed(&doc, vise, vise_body);
    setup(&mut doc, json!({"fixtures": [holds]}));
    assert_eq!(automatic(&doc, part), Some(ManufacturingMethod::Milling));
    assert_eq!(automatic(&doc, vise), None);
}

#[test]
fn the_property_is_set_shown_copied_and_undone() {
    let mut doc = Document::new(MockKernel::default());
    let (part, body) = block(&mut doc, "Part");
    let owner = part.to_string();
    let before = doc.to_json();
    let shown = property(&doc, part).unwrap();
    assert_eq!(shown["read_only"], false);
    assert_eq!(shown["edit_text"], "Automatic");
    assert_eq!(
        shown["choices"],
        json!([
            "Automatic",
            "Sheet Metal",
            "Milling",
            "Turning",
            "3D Printing",
            "Injection Molding",
            "Cut to Length",
            "Other"
        ])
    );
    // What Automatic works out is shown as such.
    let machined = placed(&doc, part, body);
    setup(&mut doc, json!({"bodies": [machined]}));
    assert_eq!(property(&doc, part).unwrap()["text"], "Milling (automatic)");

    // The user's choice, in its own spelling and one undo step.
    let answer = set(&mut doc, &owner, "injection molding").unwrap();
    assert_eq!(answer["value"], "Injection Molding", "{answer}");
    assert_eq!(
        doc.manufacturing_method(part, None),
        ComponentMethod::Chosen(ManufacturingMethod::Molding)
    );
    let shown = property(&doc, part).unwrap();
    assert_eq!(shown["text"], "Injection Molding");
    assert_eq!(shown["source_value"], "Automatic");
    doc.undo();
    assert_eq!(property(&doc, part).unwrap()["text"], "Milling (automatic)");
    doc.redo();
    assert_eq!(property(&doc, part).unwrap()["text"], "Injection Molding");

    // Kept in the file, with the component.
    let read = reopened(&doc.to_json());
    assert_eq!(
        read.manufacturing_method(part, None).method(),
        Some(ManufacturingMethod::Molding)
    );

    // A placement and a body have none of their own; they show the
    // component's.
    let occurrence = placement(&doc, part);
    for other in [occurrence.as_str(), body.to_string().as_str()] {
        let refused = set(&mut doc, other, "Milling").unwrap_err();
        assert!(refused.contains("belongs to a component"), "{refused}");
    }
    let refused = set(&mut doc, &owner, "Magic").unwrap_err();
    assert!(refused.contains("Sheet Metal, Milling"), "{refused}");

    // An independent copy, beside it in the design, has it too.
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    let pasted = command(
        &mut doc,
        json!({"cmd": "paste_new", "occurrence": occurrence}),
    );
    let copy: ComponentUid = serde_json::from_value(pasted["component"].clone()).unwrap();
    assert_ne!(copy, part);
    assert_eq!(
        doc.manufacturing_method(copy, None),
        ComponentMethod::Chosen(ManufacturingMethod::Molding)
    );

    // Automatic again: nothing is stored.
    set(&mut doc, &owner, "Automatic").unwrap();
    assert_eq!(
        doc.manufacturing_method(part, None),
        ComponentMethod::Automatic(ManufacturingMethod::Milling)
    );
    // A file without the property reads as before: Automatic.
    assert!(!before.contains(KEY));
    let old = reopened(&before);
    assert_eq!(
        old.manufacturing_method(part, None),
        ComponentMethod::Unknown
    );
}

#[test]
fn the_bill_of_materials_lists_it_and_leaves_purchased_components_out() {
    let mut doc = Document::new(MockKernel::default());
    let (part, body) = block(&mut doc, "Part");
    let (bought, _) = block(&mut doc, "Bought");
    let machined = placed(&doc, part, body);
    setup(&mut doc, json!({"bodies": [machined]}));
    set(&mut doc, &bought.to_string(), "Turning").unwrap();
    // A body of the design's own is made as the design is.
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    solid(&mut doc);
    set(&mut doc, "C0", "Other").unwrap();
    let rows = |doc: &Doc, view: &str| {
        query(
            doc,
            json!({"query": "parts_list", "view": view, "properties": [KEY]}),
        )["rows"]
            .as_array()
            .unwrap()
            .clone()
    };
    let text = |rows: &[Value], component: &str| {
        rows.iter()
            .find(|r| r["component"] == component)
            .unwrap_or_else(|| panic!("no {component}: {rows:?}"))["properties"][KEY]
            .clone()
    };
    let (part_id, bought_id) = (part.to_string(), bought.to_string());
    for view in ["list", "structured", "parts"] {
        let listed = rows(&doc, view);
        assert_eq!(text(&listed, &part_id), "Milling (automatic)", "{view}");
        assert_eq!(text(&listed, &bought_id), "Turning", "{view}");
    }
    let listed = rows(&doc, "parts");
    assert_eq!(text(&listed, "C0"), "Other");
    let row = listed
        .iter()
        .find(|r| r["component"] == part_id.as_str())
        .unwrap();
    assert_eq!(
        row["manufacturing_method"],
        json!({"method": "Milling", "text": "Milling (automatic)", "automatic": true})
    );
    assert_eq!(
        row["edit"]["properties"][KEY],
        json!({"set": SET, "key": KEY})
    );

    // Bought: it has no method any more, and none can be set.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": bought_id, "set": SET,
               "key": "BOM Structure", "value": "Purchased"}),
    );
    assert_eq!(
        doc.manufacturing_method(bought, None),
        ComponentMethod::NotMade
    );
    assert_eq!(property(&doc, bought), None);
    let listed = rows(&doc, "parts");
    assert_eq!(text(&listed, &bought_id), Value::Null);
    let refused = set(&mut doc, &bought_id, "Milling").unwrap_err();
    assert!(refused.contains("purchased or reference"), "{refused}");
    // Made here again, it has the method it had.
    doc.undo();
    assert_eq!(
        doc.manufacturing_method(bought, None),
        ComponentMethod::Chosen(ManufacturingMethod::Turning)
    );
}

#[test]
fn sheet_rules_keep_their_manufacturing_limits_and_older_files_read_as_before() {
    let mut doc = Document::new(MockKernel::default());
    let plain = doc.add_feature(&def(rules(None)), None).unwrap().uid;
    let text = doc.to_json();
    assert!(!text.contains("manufacturing"), "{text}");
    let read = reopened(&text);
    let limits = |doc: &Doc, uid| {
        doc.last_result()
            .sheet_rules
            .get(&uid)
            .unwrap()
            .value
            .manufacturing
            .clone()
    };
    assert_eq!(limits(&read, plain), None);

    let given = json!({"hole_to_bend": {"times": 3}, "hole_to_edge": {"length": 4},
                       "largest_blank": {"width": 1000, "length": 2000}, "longest_bend": 900});
    let made = doc.add_feature(&def(rules(Some(given))), None).unwrap().uid;
    let read = reopened(&doc.to_json());
    for doc in [&doc, &read] {
        let filled = limits(doc, made).unwrap().filled();
        assert_eq!(filled.hole_to_bend.unwrap().at(1.0), 3.0);
        assert_eq!(filled.hole_to_edge.unwrap().at(1.0), 4.0);
        assert_eq!(filled.smallest_hole.unwrap().at(1.0), 1.0);
        assert_eq!(filled.largest_blank.unwrap().length, 2000.0);
        assert_eq!(filled.longest_bend, Some(900.0));
    }
}
