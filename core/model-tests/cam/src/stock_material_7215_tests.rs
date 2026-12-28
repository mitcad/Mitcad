// SPDX-License-Identifier: MIT
//! A CAM setup's stock is a material of the design (mitcad#7215, docs/cam.md
//! "The stock's material"), on the mock kernel's box (40 x 30 x 10):
//!
//! - From Body: the body's own material, its component's, the root's, a
//!   linked design's and an expression's; the Stock Body's before the
//!   bodies'; several bodies alike and different; none.
//! - One picked by hand: the warning when it is cut otherwise than the
//!   body, a library's copied in within the same undo step, a deleted one.
//! - A new setup's start: From Body, or an earlier setup's material when the
//!   bodies have none.
//! - The speeds: a material without a cutting group, one with numbers of its
//!   own with and without a tool's row for it, which no library gets.
//! - Another material on the body puts only the operations out of date whose
//!   speeds change.
//! - Designs from before with each of the 13 words: the same speeds,
//!   toolpaths and programs, before and after the first edit.

use serde_json::{Value, json};

use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::{Document, FileFormat};
use mitcad_model_api::DocumentApi;

use crate::v_carve_5836_tests::{command, query, refusal};

/// Every word of before, the built-in material it means, and that one's
/// name.
const WORDS: [(&str, &str, &str); 13] = [
    ("steel_1040", "steel_1040", "Steel 1040"),
    ("steel_4140", "steel_4140", "Alloy Steel 4140"),
    ("stainless_304", "stainless_steel", "Stainless Steel"),
    ("stainless_316", "stainless_316", "Stainless Steel 316"),
    ("aluminium_6061", "aluminum", "Aluminum"),
    ("aluminium_7075", "aluminum_7075", "Aluminum 7075"),
    ("brass_c360", "brass", "Brass"),
    ("copper_c110", "copper", "Copper"),
    ("plastic", "pom", "POM"),
    ("softwood", "wood_pine", "Wood - Pine"),
    ("hardwood", "wood_oak", "Wood - Oak"),
    ("mdf", "mdf_raw", "MDF - raw"),
    ("plywood", "plywood_birch", "Plywood - birch"),
];

/// The spindle speed of tool 1's row for the word at `index`.
fn row_rpm(index: usize) -> f64 {
    3000.0 + 100.0 * index as f64
}

fn mock() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    kernel
}

/// A mill with a 10 mm end mill (1) that has plain speeds (5000 rpm) and a
/// row for each word of before, and one (2) with plain speeds alone.
fn mill() -> Value {
    let rows: Vec<Value> = WORDS
        .iter()
        .enumerate()
        .map(|(i, (word, ..))| {
            json!({"material": word, "spindle_rpm": row_rpm(i), "feed": 900 + i, "plunge_feed": 250})
        })
        .collect();
    json!({
        "id": "mill",
        "machine": {
            "name": "Mill",
            "controller": "linuxcnc",
            "travel": {"min": [0, 0, -500], "max": [1000, 500, 0]},
            "spindle": {"min_rpm": 0, "max_rpm": 12000, "spin_up_seconds": 2,
                        "nose_diameter": 60, "nose_length": 80, "power_kw": 7.5},
            "max_feed": 15000,
            "rapid_feed": 15000,
            "rigidity": "medium",
            "tool_changer": {"kind": "controller"}
        },
        "tools": {"tools": [
            {"number": 1, "name": "10 mm end mill", "shape": {"kind": "flat"}, "diameter": 10,
             "flute_length": 25, "length": 40, "flutes": 3, "tool_material": "carbide",
             "cutting": {"spindle_rpm": 5000, "feed": 800, "plunge_feed": 200},
             "cutting_data": rows},
            {"number": 2, "name": "10 mm end mill, plain", "shape": {"kind": "flat"}, "diameter": 10,
             "flute_length": 25, "length": 40, "flutes": 3, "tool_material": "carbide",
             "cutting": {"spindle_rpm": 4000, "feed": 700, "plunge_feed": 150}}
        ]}
    })
}

/// A box in the active component; its body's uid.
fn add_box(doc: &mut Document<MockKernel>, x: f64) -> String {
    let made = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [x, 0],
               "length": 40, "width": 30, "height": 10, "operation": "new_body"}}),
    );
    format!("{}.b0", made["uid"].as_str().unwrap())
}

/// One box and the mill; the box's body. Nobody gave it a material.
fn part() -> (Document<MockKernel>, String) {
    let mut doc = Document::new(mock());
    let body = add_box(&mut doc, 0.0);
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": mill()}),
    );
    (doc, body)
}

/// The part with Setup 1 and three Facings: with the rows' tool, the same
/// with typed speeds, and with the tool without rows.
fn machined() -> (Document<MockKernel>, String) {
    let (mut doc, body) = part();
    command(
        &mut doc,
        json!([
            {"cmd": "cam_setup_add", "setup": {}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "name": "Rows", "kind": {"type": "facing"}, "tool": 1, "depths": {"bottom": -1}}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "name": "Typed", "kind": {"type": "facing"}, "tool": 1, "depths": {"bottom": -1},
                "cutting": {"spindle_rpm": 6000, "feed": 650, "plunge_feed": 100}}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "name": "Plain", "kind": {"type": "facing"}, "tool": 2, "depths": {"bottom": -1}}},
        ]),
    );
    (doc, body)
}

fn give(doc: &mut Document<MockKernel>, body: &str, material: &str) {
    command(
        doc,
        json!({"cmd": "set_body_material", "uid": body, "material": material}),
    );
}

/// Sets Setup 1's Stock Material.
fn pick(doc: &mut Document<MockKernel>, material: Value) {
    command(
        doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"stock_material": material}}),
    );
}

fn setups(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "cam_setups"}))["setups"]
        .as_array()
        .unwrap()
        .clone()
}

/// What Setup 1's Stock Material means now.
fn now(doc: &Document<MockKernel>) -> Value {
    setups(doc)[0]["stock_material_now"].clone()
}

/// The material Setup 1's stock is, by name, and whose it is.
fn from(doc: &Document<MockKernel>) -> (String, String, String) {
    let now = now(doc);
    let word = |key: &str| now[key].as_str().unwrap_or("-").to_owned();
    (word("name"), word("source"), word("owner"))
}

fn is(found: (String, String, String), name: &str, source: &str, owner: &str) {
    assert_eq!(
        (found.0.as_str(), found.1.as_str(), found.2.as_str()),
        (name, source, owner)
    );
}

/// The value an operation (by its place) takes for its spindle speed.
fn rpm(doc: &Document<MockKernel>, index: usize) -> Value {
    let op = setups(doc)[0]["operations"][index]["id"].clone();
    query(
        doc,
        json!({"query": "cam_operation_auto", "setup": 1, "operation": op}),
    )["values"]["spindle_rpm"]
        .clone()
}

fn states(doc: &Document<MockKernel>) -> Vec<String> {
    query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["state"].as_str().unwrap().to_owned())
        .collect()
}

fn generate(doc: &mut Document<MockKernel>) {
    command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    assert_eq!(states(doc), ["up_to_date"; 3]);
}

fn program(doc: &Document<MockKernel>) -> String {
    query(doc, json!({"query": "cam_post", "setup": 1}))["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Whether a program turns the spindle at a speed.
fn runs_at(program: &str, rpm: f64) -> bool {
    let word = format!("S{rpm}");
    program
        .split_whitespace()
        .any(|w| w.trim_end_matches(".0") == word)
}

#[test]
fn from_body_is_the_bodys_own_material_then_its_components() {
    let mut doc = Document::new(mock());
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Bracket"}),
    );
    let body = add_box(&mut doc, 0.0);
    command(
        &mut doc,
        json!([
            {"cmd": "activate_component", "component": "C0"},
            {"cmd": "cam_machine_put", "machine": mill()},
            {"cmd": "cam_setup_add", "setup": {}},
        ]),
    );
    assert_eq!(
        setups(&doc)[0]["stock_material"],
        json!({"from": "body"}),
        "a new setup starts From Body"
    );
    // Nobody gave it one: not the steel a body without a material weighs as.
    let none = now(&doc);
    assert_eq!(none["from"], json!("body"));
    assert_eq!(none["missing"], json!("no_material"), "{none}");
    assert!(none["name"].is_null());
    assert_eq!(
        none["warning"],
        json!("The body has no material. Choose the stock's material.")
    );
    assert_eq!(none["help"], json!("choose"));

    // The root's, the component's over it, the body's own over both.
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": "C0", "material": "steel"}),
    );
    let (name, source, _) = from(&doc);
    assert_eq!((name.as_str(), source.as_str()), ("Steel", "design"));
    let steel = now(&doc);
    // What it is cut as has another name.
    assert_eq!(steel["group"], json!("steel_1040"));
    assert_eq!(steel["cuts_like"], json!("Steel 1040"));
    assert_eq!(steel["own_numbers"], json!(false));
    assert!(steel["warning"].is_null(), "{steel}");
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": "Bracket", "material": "brass"}),
    );
    is(from(&doc), "Brass", "component", "Bracket");
    give(&mut doc, &body, "aluminum");
    let (name, source, _) = from(&doc);
    assert_eq!((name.as_str(), source.as_str()), ("Aluminum", "body"));
    // An undo of the body's material is an undo here.
    command(&mut doc, json!({"cmd": "undo"}));
    is(from(&doc), "Brass", "component", "Bracket");
}

#[test]
fn from_body_follows_an_expression() {
    let (mut doc, body) = machined();
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "Stock", "expression": "'Brass'"},
            {"cmd": "set_body_material", "uid": body,
             "expression": "if(Stock = 'Brass'; 'brass'; 'copper')"},
        ]),
    );
    assert_eq!(from(&doc).0, "Brass");
    assert_eq!(rpm(&doc, 0)["value"], json!(row_rpm(6)));
    generate(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Stock", "expression": "'Copper'"}),
    );
    assert_eq!(from(&doc).0, "Copper");
    assert_eq!(rpm(&doc, 0)["value"], json!(row_rpm(7)));
    assert_eq!(states(&doc), ["out_of_date", "up_to_date", "up_to_date"]);
}

#[test]
fn from_body_takes_a_linked_designs_material() {
    let folder = unique_temp_dir("cam-stock-linked");
    let file = folder.join("Plate.mitcad");
    let mut source = Document::new(mock());
    let body = add_box(&mut source, 0.0);
    command(
        &mut source,
        json!({"cmd": "create_material", "id": "shop_bronze", "name": "Shop Bronze",
               "density": 8.8, "machining": {"group": "brass_c360"}}),
    );
    give(&mut source, &body, "shop_bronze");
    source.save_file(&file, FileFormat::Single).unwrap();

    let mut doc = Document::new(mock());
    command(
        &mut doc,
        json!({"cmd": "insert_component", "path": "Plate.mitcad",
               "base": folder.to_string_lossy()}),
    );
    command(
        &mut doc,
        json!([
            {"cmd": "cam_machine_put", "machine": mill()},
            {"cmd": "cam_setup_add", "setup": {}},
        ]),
    );
    assert_eq!(from(&doc).0, "Shop Bronze");
    assert_eq!(now(&doc)["cuts_like"], json!("Brass C360"));

    // Its design changes, and the link is updated: the setup follows.
    give(&mut source, &body, "copper");
    source.save_file(&file, FileFormat::Single).unwrap();
    doc.update_link(None, Some(&folder)).unwrap();
    assert_eq!(from(&doc).0, "Copper");
    remove_temp(&folder);
}

#[test]
fn several_bodies_give_the_one_material_they_all_have() {
    let (mut doc, first) = part();
    let second = add_box(&mut doc, 60.0);
    command(&mut doc, json!({"cmd": "cam_setup_add", "setup": {}}));
    assert_eq!(
        now(&doc)["warning"],
        json!("The bodies have no material. Choose the stock's material.")
    );
    // One of them has none: no majority, no guess.
    give(&mut doc, &first, "aluminum");
    let different =
        json!("The bodies do not all have the same material. Choose the stock's material.");
    let mixed = now(&doc);
    assert_eq!(mixed["missing"], json!("several"), "{mixed}");
    assert_eq!(mixed["warning"], different);
    assert!(mixed["id"].is_null());
    give(&mut doc, &second, "aluminum");
    assert_eq!(from(&doc).0, "Aluminum");
    assert!(now(&doc)["warning"].is_null());
    // Two materials that are cut alike are two all the same.
    give(&mut doc, &first, "wood_oak");
    give(&mut doc, &second, "wood_birch");
    assert_eq!(now(&doc)["warning"], different);
    // Only the bodies the setup machines count.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"bodies": [second]}}),
    );
    assert_eq!(from(&doc).0, "Wood - Birch");
}

#[test]
fn a_stock_body_with_a_material_goes_before_the_bodies() {
    let (mut doc, body) = part();
    let blank = add_box(&mut doc, 0.0);
    give(&mut doc, &body, "aluminum");
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"bodies": [body],
               "stock": {"kind": "body", "body": blank}}}),
    );
    // The blank has none: the part's.
    let (name, source, _) = from(&doc);
    assert_eq!((name.as_str(), source.as_str()), ("Aluminum", "body"));
    give(&mut doc, &blank, "cast_iron");
    let (name, source, _) = from(&doc);
    assert_eq!(
        (name.as_str(), source.as_str()),
        ("Cast Iron", "stock_body")
    );
}

#[test]
fn a_material_picked_by_hand_is_compared_with_the_body() {
    let (mut doc, body) = machined();
    // The body has none: nothing to compare with.
    pick(&mut doc, json!({"material": "titanium"}));
    let picked = now(&doc);
    assert_eq!(picked["from"], json!("picked"));
    assert_eq!(picked["name"], json!("Titanium"));
    assert!(picked["warning"].is_null(), "{picked}");
    give(&mut doc, &body, "aluminum");
    let picked = now(&doc);
    assert_eq!(
        picked["warning"],
        json!("The stock is Titanium, but the body is Aluminum.")
    );
    assert_eq!(picked["help"], json!("from_body"));
    assert_eq!(
        picked["body_material"],
        json!({"id": "aluminum", "name": "Aluminum"})
    );
    // One that is cut alike is no reason to warn: oak and birch.
    give(&mut doc, &body, "wood_oak");
    pick(&mut doc, json!({"material": "wood_birch"}));
    assert!(now(&doc)["warning"].is_null(), "{}", now(&doc));
    // Back to From Body.
    pick(&mut doc, json!({"from": "body"}));
    assert_eq!(from(&doc).0, "Wood - Oak");

    // A material there is not is refused; null gives none, which is said by
    // no warning.
    let e = refusal(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1,
               "changes": {"stock_material": {"material": "cheese"}}}),
    );
    assert!(e.contains("there is no material cheese"), "{e}");
    pick(&mut doc, Value::Null);
    assert!(setups(&doc)[0].get("stock_material").is_none());
    assert!(now(&doc).is_null());
    assert_eq!(rpm(&doc, 0)["value"], json!(5000.0));
}

#[test]
fn a_deleted_material_leaves_the_setup_and_the_tools() {
    let (mut doc, body) = machined();
    command(
        &mut doc,
        json!({"cmd": "create_material", "id": "shop_alloy", "name": "Shop Alloy", "density": 2.7,
               "machining": {"group": "aluminium_6061", "numbers": {"carbide_vc": 200}}}),
    );
    give(&mut doc, &body, "brass");
    pick(&mut doc, json!({"material": "shop_alloy"}));
    put_row(&mut doc, "shop_alloy", 7000.0);
    assert_eq!(rpm(&doc, 0)["value"], json!(7000.0));
    command(
        &mut doc,
        json!({"cmd": "delete_material", "id": "shop_alloy"}),
    );
    assert_eq!(from(&doc).0, "Brass");
    assert_eq!(design_rows(&doc), Value::Null);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(now(&doc)["name"], json!("Shop Alloy"));
    assert_eq!(rpm(&doc, 0)["value"], json!(7000.0));
}

#[test]
fn a_new_setup_of_bodies_without_a_material_starts_with_the_last_ones() {
    let (mut doc, body) = part();
    command(
        &mut doc,
        json!([
            {"cmd": "cam_setup_add", "setup": {"stock_material": {"material": "steel_4140"}}},
            {"cmd": "cam_setup_add", "setup": {}},
            // Of other bodies: nothing is known of them.
            {"cmd": "cam_setup_add", "setup": {"bodies": [body]}},
        ]),
    );
    let given: Vec<Value> = setups(&doc)
        .iter()
        .map(|s| s["stock_material"].clone())
        .collect();
    assert_eq!(
        given,
        [
            json!({"material": "steel_4140"}),
            json!({"material": "steel_4140"}),
            json!({"from": "body"}),
        ]
    );
    // The setup panel asks for the same before it is made.
    let asked = query(&doc, json!({"query": "cam_setup_work", "changes": {}}));
    assert_eq!(asked["stock_material"], json!({"material": "steel_4140"}));
    assert_eq!(
        asked["stock_material_now"]["name"],
        json!("Alloy Steel 4140")
    );
    // A body with a material is the first to be asked.
    give(&mut doc, &body, "aluminum");
    let asked = query(&doc, json!({"query": "cam_setup_work", "changes": {}}));
    assert_eq!(asked["stock_material"], json!({"from": "body"}));
    assert_eq!(asked["stock_material_now"]["name"], json!("Aluminum"));
}

#[test]
fn a_librarys_material_comes_in_with_the_setup() {
    let project = unique_temp_dir("cam-stock-library");
    let path = project.to_string_lossy().to_string();
    let (mut doc, _) = part();
    let made = command(
        &mut doc,
        json!({"cmd": "create_material", "name": "Crib Steel", "density": 7.85,
               "machining": {"group": "steel_4140"}, "library": "project", "project": path}),
    );
    let id = made["id"].clone();
    let before = doc.to_json();
    let depth = doc.undo_depth();
    // As the setup panel asks for it: the design has no copy yet.
    let asked = query(
        &doc,
        json!({"query": "cam_setup_work", "changes": {"stock_material": {"material": id}},
               "library": "project", "project": path}),
    );
    assert_eq!(asked["stock_material_now"]["name"], json!("Crib Steel"));
    assert_eq!(doc.to_json(), before);

    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock_material": {"material": id}},
               "library": "project", "project": path}),
    );
    assert_eq!(doc.undo_depth(), depth + 1, "one undo step");
    assert_eq!(doc.custom_materials().len(), 1);
    assert_eq!(now(&doc)["name"], json!("Crib Steel"));
    // A second time it is the same copy.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1,
               "changes": {"stock_material": {"material": id}},
               "library": "project", "project": path}),
    );
    assert_eq!(doc.custom_materials().len(), 1);
    while doc.undo_depth() > depth {
        command(&mut doc, json!({"cmd": "undo"}));
    }
    assert!(doc.custom_materials().is_empty());
    assert!(setups(&doc).is_empty());
    remove_temp(&project);
}

/// Gives tool 1 a row for a material of the design.
fn put_row(doc: &mut Document<MockKernel>, material: &str, rpm: f64) {
    let mut tool = mill()["tools"]["tools"][0].clone();
    tool["design_cutting_data"] =
        json!([{"material": material, "spindle_rpm": rpm, "feed": 1500, "plunge_feed": 400}]);
    command(
        doc,
        json!({"cmd": "cam_tool_put", "machine": "mill", "tool": tool}),
    );
}

/// Tool 1's rows for the design's own materials.
fn design_rows(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_machines"}))["machines"][0]["tools"]["tools"][0]
        ["design_cutting_data"]
        .clone()
}

#[test]
fn a_material_without_a_group_or_with_its_own_numbers() {
    let (mut doc, body) = machined();
    command(
        &mut doc,
        json!([
            {"cmd": "create_material", "id": "shop_alloy", "name": "Shop Alloy", "density": 2.7},
            {"cmd": "set_body_material", "uid": body, "material": "shop_alloy"},
        ]),
    );
    // A material the user makes gets no cutting group by itself.
    let bare = now(&doc);
    assert_eq!(bare["name"], json!("Shop Alloy"));
    assert!(bare["group"].is_null(), "{bare}");
    assert_eq!(bare["warning"], json!("Shop Alloy has no cutting values."));
    assert_eq!(bare["help"], json!("set_values"));
    let speed = rpm(&doc, 0);
    assert_eq!(speed["value"], json!(5000.0), "the tool's own speed");
    assert_eq!(speed["missing_material_name"], json!("Shop Alloy"));
    let asked = json!({"query": "cam_cutting_calculate", "setup": 1, "operation": 2});
    let e = doc.query(&asked.to_string()).unwrap_err().to_string();
    assert!(e.contains("Shop Alloy has no cutting values"), "{e}");

    // With a group alone it takes the group's row.
    command(
        &mut doc,
        json!({"cmd": "edit_material", "id": "shop_alloy",
               "machining": {"group": "aluminium_6061"}}),
    );
    let speed = rpm(&doc, 0);
    assert_eq!(speed["value"], json!(row_rpm(4)));
    assert_eq!(speed["material_name"], json!("Shop Alloy"));
    let plain = query(&doc, asked.clone());
    assert!(plain.get("own_numbers").is_none(), "{plain}");

    // With a number of its own that row was worked out for other numbers:
    // the tool's own speeds, until it has a row for this material.
    command(
        &mut doc,
        json!({"cmd": "edit_material", "id": "shop_alloy",
               "machining": {"numbers": {"carbide_vc": 100}}}),
    );
    assert_eq!(now(&doc)["own_numbers"], json!(true));
    let speed = rpm(&doc, 0);
    assert_eq!(speed["value"], json!(5000.0));
    assert_eq!(speed["missing_material"], json!("shop_alloy"));
    // The calculator takes the number: 100 m/min at 10 mm.
    let tool = mill()["tools"]["tools"][0].clone();
    let row = query(
        &doc,
        json!({"query": "cam_cutting_calculate", "material": {"material": "shop_alloy"},
               "tool": tool, "machine": "mill"}),
    );
    assert_eq!(row["own_numbers"], json!(true), "{row}");
    assert_eq!(row["material_name"], json!("Shop Alloy"));
    assert_eq!(row["design_row"], json!(true));
    assert_eq!(row["row"]["material"], json!("shop_alloy"));
    let worked_out = row["row"]["spindle_rpm"].as_f64().unwrap();
    assert!((3170.0..=3190.0).contains(&worked_out), "{row}");
    put_row(&mut doc, "shop_alloy", worked_out);
    let speed = rpm(&doc, 0);
    assert_eq!(speed["value"], json!(worked_out));
    assert_eq!(speed["of"], json!("cutting_data"));
    // An editor that does not send the design's rows keeps them.
    command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": "mill", "tool": mill()["tools"]["tools"][0]}),
    );
    assert_eq!(design_rows(&doc)[0]["material"], json!("shop_alloy"));

    // The machine saved in a library leaves them in the design and says so.
    let project = unique_temp_dir("cam-stock-rows");
    let saved = command(
        &mut doc,
        json!({"cmd": "cam_machine_to_library", "machine": "mill", "library": "project",
               "project": project.to_string_lossy()}),
    );
    assert!(
        saved["note"]
            .as_str()
            .unwrap()
            .contains("stay in this design"),
        "{saved}"
    );
    let text = std::fs::read_to_string(saved["path"].as_str().unwrap()).unwrap();
    assert!(!text.contains("shop_alloy"), "{text}");
    assert!(text.contains("aluminium_6061"), "{text}");
    assert_eq!(design_rows(&doc)[0]["material"], json!("shop_alloy"));

    // Taken back from that library, the tool keeps them: they are no
    // difference from it, and a changed length alone goes.
    let mut back = |field: Value| {
        command(
            &mut doc,
            json!({"cmd": "cam_design_tool_update", "machine": "mill", "numbers": [1],
                   "field": field, "project": project.to_string_lossy()}),
        )["updated"]
            .clone()
    };
    assert_eq!(back(json!("other")), json!([]));
    assert_eq!(back(Value::Null), json!([]));
    let mut longer = mill()["tools"]["tools"][0].clone();
    longer["length"] = json!(45);
    command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": "mill", "tool": longer}),
    );
    let done = command(
        &mut doc,
        json!({"cmd": "cam_design_tool_update", "machine": "mill", "numbers": [1],
               "project": project.to_string_lossy()}),
    );
    assert_eq!(done["updated"], json!([1]));
    let machines = query(&doc, json!({"query": "cam_machines"}));
    let tool = &machines["machines"][0]["tools"]["tools"][0];
    assert_eq!(tool["length"], json!(40.0));
    assert_eq!(design_rows(&doc)[0]["material"], json!("shop_alloy"));
    remove_temp(&project);
}

#[test]
fn another_material_on_the_body_puts_only_its_speeds_out_of_date() {
    let (mut doc, body) = machined();
    generate(&mut doc);
    let without = program(&doc);
    give(&mut doc, &body, "aluminum");
    // Typed speeds and a tool without rows are what they were.
    assert_eq!(states(&doc), ["out_of_date", "up_to_date", "up_to_date"]);
    generate(&mut doc);
    let aluminum = program(&doc);
    assert_ne!(aluminum, without);
    assert!(runs_at(&aluminum, row_rpm(4)), "{aluminum}");
    // Its density or its name is no reason, nor another material that is cut
    // alike.
    command(
        &mut doc,
        json!([
            {"cmd": "create_material", "id": "like", "based_on": "aluminum", "name": "Other",
             "density": 2.6},
            {"cmd": "set_body_material", "uid": body, "material": "like"},
        ]),
    );
    assert_eq!(states(&doc), ["up_to_date"; 3]);
    assert_eq!(program(&doc), aluminum);
    // Titanium has no row in the tool: its plain speeds, as at first.
    give(&mut doc, &body, "titanium");
    assert_eq!(states(&doc), ["out_of_date", "up_to_date", "up_to_date"]);
    generate(&mut doc);
    assert_eq!(program(&doc), without);
    // An undo brings the toolpaths of before back.
    command(&mut doc, json!({"cmd": "undo"})); // the Generate
    command(&mut doc, json!({"cmd": "undo"})); // titanium
    assert_eq!(states(&doc), ["up_to_date"; 3]);
    // The operations' picks and the setup are no part of it: the same
    // material picked by hand.
    pick(&mut doc, json!({"material": "aluminum"}));
    assert_eq!(states(&doc), ["up_to_date"; 3]);
}

#[test]
fn a_copy_in_another_design_leaves_its_material_behind() {
    let (mut doc, _) = machined();
    command(
        &mut doc,
        json!({"cmd": "create_material", "id": "shop_alloy", "name": "Shop Alloy", "density": 2.7,
               "machining": {"group": "aluminium_6061"}}),
    );
    for (picked, kept) in [
        (json!({"material": "shop_alloy"}), json!({"from": "body"})),
        // Every design has the built-in ones.
        (json!({"material": "brass"}), json!({"material": "brass"})),
    ] {
        pick(&mut doc, picked.clone());
        // In the same design it is the same material.
        let here = command(&mut doc, json!({"cmd": "cam_setup_paste", "setup": 1}));
        let copy = setups(&doc)
            .into_iter()
            .find(|s| s["id"] == here["setup"])
            .unwrap();
        assert_eq!(copy["stock_material"], picked);
        let (mut other, _) = part();
        let copied = setups(&doc)[0].clone();
        command(
            &mut other,
            json!({"cmd": "cam_setup_paste", "copied": copied}),
        );
        assert_eq!(setups(&other)[0]["stock_material"], kept);
    }
}

#[test]
fn the_setup_sheet_and_simulate_name_the_material() {
    let (mut doc, body) = machined();
    give(&mut doc, &body, "steel");
    generate(&mut doc);
    let sheet = query(&doc, json!({"query": "cam_setup_sheet", "setup": 1}));
    let html = sheet["html"].as_str().unwrap();
    assert!(
        html.contains("<th>Stock material</th><td>Steel</td>"),
        "{html}"
    );
    assert!(!html.contains("steel_1040"), "{html}");
}

/// The design's file as a MitCad from before wrote it: Setup 1's material a
/// word, or none.
fn older(doc: &Document<MockKernel>, word: Option<&str>) -> String {
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let setup = file["cam"]["setups"][0].as_object_mut().unwrap();
    setup.remove("cut_as");
    match word {
        Some(word) => setup.insert("stock_material".to_owned(), json!(word)),
        None => setup.remove("stock_material"),
    };
    file.to_string()
}

fn open(text: &str) -> Document<MockKernel> {
    let mut doc = Document::from_json(text, mock()).unwrap();
    doc.recompute();
    doc
}

/// Setup 1's stock in the design's file.
fn written(doc: &Document<MockKernel>) -> Value {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let setup = &file["cam"]["setups"][0];
    json!([setup["stock_material"], setup["cut_as"]])
}

#[test]
fn a_design_of_before_keeps_its_speeds_and_its_programs() {
    for (i, (word, id, name)) in WORDS.into_iter().enumerate() {
        for of_the_body in [false, true] {
            let (mut doc, body) = machined();
            if of_the_body {
                give(&mut doc, &body, id);
            }
            // Generated with the word, as the MitCad of before did.
            let mut doc = open(&older(&doc, Some(word)));
            assert_eq!(rpm(&doc, 0)["value"], json!(row_rpm(i)), "{word}");
            generate(&mut doc);
            let posted = program(&doc);
            assert!(runs_at(&posted, row_rpm(i)), "{word}: {posted}");

            // That file opened: nothing is out of date, the setup shows a
            // design material, and saved as it is the word is still there.
            let mut doc = open(&older(&doc, Some(word)));
            let choice = if of_the_body {
                json!({"from": "body"})
            } else {
                json!({"material": id})
            };
            assert_eq!(states(&doc), ["up_to_date"; 3], "{word}");
            assert_eq!(program(&doc), posted, "{word}");
            assert_eq!(setups(&doc)[0]["stock_material"], choice, "{word}");
            assert_eq!(now(&doc)["name"], json!(name), "{word}");
            assert!(now(&doc)["warning"].is_null(), "{word}: {}", now(&doc));
            assert!(setups(&doc)[0].get("cut_as").is_none());
            assert_eq!(written(&doc), json!([word, null]), "{word}");

            // Any edit writes the material down, and still nothing is out
            // of date.
            command(
                &mut doc,
                json!({"cmd": "add_parameter", "name": "spare", "value": 3}),
            );
            assert_eq!(written(&doc), json!([choice, word]), "{word}");
            let doc = open(&doc.to_json());
            assert_eq!(states(&doc), ["up_to_date"; 3], "{word}");
            assert_eq!(program(&doc), posted, "{word}");
            assert_eq!(rpm(&doc, 0)["value"], json!(row_rpm(i)), "{word}");
        }
    }
}

#[test]
fn a_word_of_before_with_other_bodies_is_picked_by_hand() {
    // The body is another material: the word's, picked, and the setup says
    // that they differ.
    let (mut doc, body) = machined();
    give(&mut doc, &body, "aluminum");
    let doc = open(&older(&doc, Some("steel_1040")));
    assert_eq!(
        setups(&doc)[0]["stock_material"],
        json!({"material": "steel_1040"})
    );
    assert_eq!(
        now(&doc)["warning"],
        json!("The stock is Steel 1040, but the body is Aluminum.")
    );

    // One of the same group with numbers of its own is cut otherwise.
    let (mut doc, body) = machined();
    command(
        &mut doc,
        json!([
            {"cmd": "create_material", "id": "own", "name": "Own Steel", "density": 7.8,
             "machining": {"group": "steel_1040", "numbers": {"carbide_vc": 90}}},
            {"cmd": "set_body_material", "uid": body, "material": "own"},
        ]),
    );
    let doc = open(&older(&doc, Some("steel_1040")));
    assert_eq!(
        setups(&doc)[0]["stock_material"],
        json!({"material": "steel_1040"})
    );
    assert_eq!(rpm(&doc, 0)["value"], json!(row_rpm(0)));

    // A material of the design in the built-in one's place counts only when
    // it is cut the same: else the word keeps its own numbers.
    for (group, choice) in [
        (json!("aluminium_6061"), json!({"material": "aluminum"})),
        (json!("aluminium_7075"), json!("aluminium_6061")),
    ] {
        let (mut doc, _) = machined();
        command(
            &mut doc,
            json!({"cmd": "create_material", "id": "aluminum", "name": "Shop Aluminum",
                   "density": 2.7, "machining": {"group": group}}),
        );
        let mut doc = open(&older(&doc, Some("aluminium_6061")));
        assert_eq!(rpm(&doc, 0)["value"], json!(row_rpm(4)));
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": "spare", "value": 3}),
        );
        assert_eq!(written(&doc)[0], choice);
        assert_eq!(rpm(&doc, 0)["value"], json!(row_rpm(4)));
    }
}

#[test]
fn a_design_of_before_without_a_stock_material_has_none() {
    let (mut doc, body) = machined();
    give(&mut doc, &body, "aluminum");
    let mut doc = open(&older(&doc, None));
    generate(&mut doc);
    assert!(runs_at(&program(&doc), 5000.0));
    let mut doc = open(&older(&doc, None));
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "spare", "value": 3}),
    );
    // The body's material changes nothing for it: Not Given.
    assert_eq!(states(&doc), ["up_to_date"; 3]);
    assert!(setups(&doc)[0].get("stock_material").is_none());
    assert!(now(&doc).is_null());
    assert_eq!(written(&doc), json!([null, null]));
    assert_eq!(rpm(&doc, 0)["value"], json!(5000.0));
    // Until another is chosen.
    pick(&mut doc, json!({"from": "body"}));
    assert_eq!(states(&doc), ["out_of_date", "up_to_date", "up_to_date"]);
}

#[test]
fn a_command_may_still_give_a_word() {
    let (mut doc, _) = machined();
    for (word, id, _) in WORDS {
        pick(&mut doc, json!(word));
        assert_eq!(
            setups(&doc)[0]["stock_material"],
            json!({"material": id}),
            "{word}"
        );
    }
    pick(&mut doc, json!("titanium_6al4v"));
    assert_eq!(now(&doc)["name"], json!("Titanium"));
    pick(&mut doc, json!("cast_iron_gray"));
    assert_eq!(now(&doc)["name"], json!("Cast Iron"));
}
