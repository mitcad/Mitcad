// SPDX-License-Identifier: MIT
//! Flow data of components (mitcad#7193), with the mock kernel: a valve
//! whose bore and Kv are options and whose curve is in a table. The query
//! as written and evaluated, unknown keys, what follows a rename and what
//! is not deleted, undo and the file; then the valve in another design:
//! linked, copied, in another size, option and library version, pasted,
//! saved as a design, replaced, converted and with its history discarded;
//! and a block in the place of those of the components inside.

use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::pipe_flow::{Block, Law};
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model_api::DocumentApi;

use super::purchased_inserted_tests::{base, insert};
use super::purchased_items_tests::{command, query};

type Doc = Document<MockKernel>;

const V1: &str = "7193719371937193719371937193719371937193";
const V2: &str = "7193719371937193719371937193719371937194";

fn run(doc: &mut Doc, step: Value) -> Value {
    command(doc, step.clone()).unwrap_or_else(|e| panic!("{step}: {e}"))
}

fn refused(doc: &mut Doc, step: Value) -> String {
    let before = doc.to_json();
    let error = command(doc, step.clone()).expect_err(&step.to_string());
    assert_eq!(doc.to_json(), before, "{step} changed the design");
    error
}

fn flow(doc: &Doc, component: &str) -> Value {
    query(doc, json!({"query": "flow_data", "component": component}))
}

fn flow_of(doc: &Doc, component: ComponentUid) -> Value {
    flow(doc, &component.to_string())
}

/// A joint origin `z` above the origin.
fn origin_at(z: f64) -> Value {
    json!({"type": "joint_origin",
           "geometry": {"origin": [0, 0, z], "normal": [0, 0, 1], "x_axis": [1, 0, 0]}})
}

/// A joint origin that is the mount frame `name`.
fn frame_at(name: &str, z: f64) -> Value {
    let mut def = origin_at(z);
    def["mount"] = json!({"name": name, "kind": "face"});
    def
}

fn frame(doc: &mut Doc, name: &str, z: f64) -> FeatureUid {
    let answer = run(doc, json!({"cmd": "add_feature", "def": frame_at(name, z)}));
    answer["uid"].as_str().unwrap().parse().unwrap()
}

/// The valve's block: a pipe of its bore, its Kv, and a curve of the table
/// `Curves` picked by the option `Kind`.
fn block() -> Value {
    json!({
        "ends": {"end_a": {"bore": "D", "mark": "A"}, "end_b": {"bore": "D"}},
        "paths": [
            {"id": "main", "from": "end_a", "to": "end_b", "laws": [
                {"kind": "pipe", "diameter": "D", "length": "2 * D", "roughness": 0.0015,
                 "source": "sheet"},
                {"kind": "kv", "kv": "K", "source": "sheet"},
                {"kind": "curve", "points": {"table": "Curves", "key": {"param": "Kind"}},
                 "source": "sheet"}]},
            {"id": "bypass", "from": "end_a", "to": "end_b", "when": "K > 8", "laws": null},
        ],
    })
}

fn sources() -> Value {
    json!({"sheet": {"kind": "maker", "text": "A data sheet, edition 1", "date": "2026-12-26"}})
}

/// The valve: `D` (20 mm), `K` (6.3) and `Kind` ('soft') in the rows DN20
/// and DN25 of an open table, a box, the mount frames `end_a` and `end_b`,
/// and its flow data.
fn valve() -> Doc {
    let mut doc = Document::new(MockKernel::default());
    for step in [
        json!({"cmd": "add_parameter", "name": "D", "expression": "20 mm"}),
        json!({"cmd": "add_parameter", "name": "K", "expression": "6.3", "unit": ""}),
        json!({"cmd": "add_parameter", "name": "Kind", "expression": "'soft'"}),
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": "2 * D", "width": 30, "height": 30, "operation": "new_body"}}),
        json!({"cmd": "set_table", "name": "Curves", "table": {
            "columns": [{"name": "Key", "unit": "text"}, {"name": "Flow_m3h", "unit": ""},
                        {"name": "Pressure_kPa", "unit": ""}],
            "rows": [["soft", 0, 0], ["soft", 1, 4], ["soft", 2, 15],
                     ["hard", 0, 0], ["hard", 2, 40]]}}),
    ] {
        run(&mut doc, step);
    }
    frame(&mut doc, "end_a", 0.0);
    frame(&mut doc, "end_b", 40.0);
    run(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["D", "K", "Kind"], "default": "DN20",
            "rows": [
                {"name": "DN20", "values": {"D": "20 mm", "K": "6.3", "Kind": "'soft'"}},
                {"name": "DN25", "values": {"D": "25 mm", "K": "10", "Kind": "'hard'"}}]}}),
    );
    run(
        &mut doc,
        json!({"cmd": "set_flow_data", "data": block(), "sources": sources()}),
    );
    doc
}

/// The bore, the Kv, the points of the curve and the paths of an entry's
/// evaluated block, all numbers.
fn values(entry: &Value) -> (f64, f64, Vec<f64>, usize) {
    let evaluated = &entry["evaluated"];
    assert!(
        evaluated.get("not_calculated").is_none(),
        "not calculated: {entry}"
    );
    let laws = evaluated["paths"][0]["laws"].as_array().unwrap();
    let points = laws[2]["points"]["pressure"].as_array().unwrap();
    (
        evaluated["ends"]["end_a"]["bore"].as_f64().unwrap(),
        laws[1]["kv"].as_f64().unwrap(),
        points.iter().map(|p| p.as_f64().unwrap()).collect(),
        evaluated["paths"].as_array().unwrap().len(),
    )
}

fn dn20() -> (f64, f64, Vec<f64>, usize) {
    (20.0, 6.3, vec![0.0, 4.0, 15.0], 1)
}

fn dn25() -> (f64, f64, Vec<f64>, usize) {
    (25.0, 10.0, vec![0.0, 40.0], 2)
}

/// The valve's design changed to its row DN25.
fn larger() -> Doc {
    let mut doc = valve();
    for (name, expression) in [("D", "25 mm"), ("K", "10"), ("Kind", "'hard'")] {
        run(
            &mut doc,
            json!({"cmd": "set_parameter", "name": name, "expression": expression}),
        );
    }
    doc
}

fn holder(dir: &Path, link: bool) -> (Doc, ComponentUid) {
    std::fs::write(dir.join("valve.mitcad"), valve().to_json()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let made = insert(&mut doc, dir, "valve.mitcad", "Valve", link);
    (doc, made)
}

#[test]
fn a_design_gives_its_block_as_written_and_with_its_values() {
    let mut doc = valve();
    let entry = flow(&doc, "C0");
    assert_eq!(entry["origin"], "own");
    assert_eq!(entry["written"], block());
    assert_eq!(entry["sources"], sources());
    assert_eq!(values(&entry), dn20());
    assert_eq!(entry["problems"], json!([]));
    assert_eq!(entry["not_calculated"], json!([]));
    // The evaluated block has all that a calculation needs with it.
    assert_eq!(entry["evaluated"]["sources"], sources());
    let read = Block::read(&entry["evaluated"]);
    let laws = read.paths[0].laws.as_ref().unwrap();
    assert!(
        matches!(laws[0], Law::Pipe { diameter, length, .. } if diameter == 20.0 && length == 40.0),
        "{laws:?}"
    );
    // Without a component: what the design uses.
    let all = query(&doc, json!({"query": "flow_data"}));
    assert_eq!(all["components"].as_array().unwrap().len(), 1);
    assert_eq!(all["components"][0]["component"], "C0");

    // The points of a curve share their key: no problem of the table.
    let tables = query(&doc, json!({"query": "tables"}));
    assert_eq!(tables["tables"][0]["problems"], json!([]));

    // The values follow the parameters, and so does `when`.
    run(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "K", "expression": "10"}),
    );
    let entry = flow(&doc, "C0");
    assert_eq!(values(&entry), (20.0, 10.0, vec![0.0, 4.0, 15.0], 2));
    assert_eq!(entry["not_calculated"][0]["id"], "bypass");
    assert_eq!(entry["problems"], json!([]));
}

#[test]
fn each_command_is_one_step_and_undone_whole() {
    let mut doc = valve();
    let before = doc.to_json();
    run(
        &mut doc,
        json!({"cmd": "edit_flow_data",
               "changes": {"closed": ["end_b"], "paths": [], "ends": {"end_b": {"bore": "D + 1 mm"}}}}),
    );
    let entry = flow(&doc, "C0");
    assert_eq!(entry["evaluated"]["ends"]["end_b"]["bore"], 21.0);
    assert_eq!(entry["written"]["paths"], json!([]));
    doc.undo().unwrap();
    assert_eq!(doc.to_json(), before);
    // A null takes a key out.
    run(
        &mut doc,
        json!({"cmd": "edit_flow_data", "changes": {"paths": null, "closed": ["end_a", "end_b"]}}),
    );
    assert_eq!(flow(&doc, "C0")["written"].get("paths"), None);
    doc.undo().unwrap();

    // Removed with the source only it named.
    run(&mut doc, json!({"cmd": "remove_flow_data"}));
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert_eq!(file.get("flow"), None);
    let error = doc
        .query(&json!({"query": "flow_data", "component": "C0"}).to_string())
        .unwrap_err()
        .to_string();
    assert!(error.contains("has no flow data"), "{error}");
    assert!(
        refused(&mut doc, json!({"cmd": "remove_flow_data"})).contains("has no flow data"),
        "a second removal"
    );
    doc.undo().unwrap();
    assert_eq!(doc.to_json(), before);

    // The same again is no step.
    run(
        &mut doc,
        json!({"cmd": "set_flow_data", "data": block(), "sources": sources()}),
    );
    doc.undo().unwrap();
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert_eq!(file.get("flow"), None, "the undo is of the valve's own");
}

#[test]
fn a_block_whose_values_are_not_worked_out_is_refused_in_words() {
    let mut doc = valve();
    for (changes, words) in [
        (
            json!({"ends": {"end_a": {"bore": "Nothing"}, "end_b": {"bore": 20}}}),
            "the end end_a: a value cannot be worked out",
        ),
        (
            json!({"ends": {"end_c": {"bore": 20}, "end_b": {"bore": 20}}}),
            "the end end_c: there is no mount frame of its name",
        ),
        (
            json!({"paths": [{"id": "main", "from": "end_a", "to": "end_b",
                   "laws": [{"kind": "kv", "kv": "D"}]}]}),
            "has a unit where a plain number belongs",
        ),
        (
            json!({"paths": [{"id": "main", "from": "end_a", "to": "end_b", "laws": [
                   {"kind": "curve", "points": {"table": "Curves", "key": "medium"}}]}]}),
            "the table Curves has no row of its key",
        ),
        (
            json!({"paths": [{"from": "end_a", "to": "end_b"}]}),
            "paths needs its id",
        ),
        (
            json!({"paths": [{"id": "a"}, {"id": "a"}]}),
            "paths have a twice",
        ),
        (json!({"nodes": "mid"}), "nodes must be a list of names"),
    ] {
        let error = refused(
            &mut doc,
            json!({"cmd": "edit_flow_data", "changes": changes}),
        );
        assert!(error.contains(words), "{error}");
    }
    let error = refused(&mut doc, json!({"cmd": "set_flow_data", "data": 3}));
    assert!(error.contains("must be an object"), "{error}");
}

#[test]
fn what_this_version_does_not_know_is_kept_and_not_calculated() {
    let mut doc = valve();
    let mut newer = block();
    newer["heat"] = json!({"emitter": {"exponent": 1.3}});
    newer["ends"]["end_a"]["seal"] = json!("flat");
    newer["paths"][0]["laws"][1]["fouling"] = json!(0.1);
    newer["paths"][1] = json!({"id": "relief", "from": "end_a", "to": "end_b",
                               "laws": [{"kind": "regulator", "opens": 50}]});
    newer["stores"] = json!([{"id": "steam", "at": "end_a", "kind": "steam", "amount": "D"}]);
    run(&mut doc, json!({"cmd": "set_flow_data", "data": newer}));
    let entry = flow(&doc, "C0");
    assert_eq!(entry["written"], newer);
    let unknown: Vec<(&str, &str)> = entry["not_calculated"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["part"].as_str().unwrap(), p["id"].as_str().unwrap()))
        .collect();
    assert_eq!(
        unknown,
        [("path", "main"), ("path", "relief"), ("store", "steam")]
    );
    let words = entry["not_calculated"].to_string();
    assert!(
        words.contains("fouling") && words.contains("regulator"),
        "{words}"
    );
    assert_eq!(entry["problems"], json!([]));

    // A file of a newer version, read and saved unchanged.
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["flow"]["version"] = json!(2);
    file["flow"]["cases"] = json!([{"id": "winter"}]);
    let written = file["flow"].clone();
    let reopened = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    let again: Value = serde_json::from_str(&reopened.to_json()).unwrap();
    assert_eq!(again["flow"], written);
}

#[test]
fn an_older_version_sees_one_top_level_key_it_does_not_know() {
    let mut doc = valve();
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert_eq!(file["flow"]["version"], 1);
    assert_eq!(file["flow"]["components"]["C0"], block());
    // Without that key the file is the one of a design without flow data:
    // nothing that an older version reads strictly has anything of them.
    run(&mut doc, json!({"cmd": "remove_flow_data"}));
    let without: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let mut older = file;
    older.as_object_mut().unwrap().remove("flow");
    assert_eq!(older, without);

    // So for a linked component, whose block its design gave it.
    let dir = unique_temp_dir("7193-older");
    let (holder, made) = holder(&dir, true);
    let file: Value = serde_json::from_str(&holder.to_json()).unwrap();
    let kept = &file["flow"]["components"][made.to_string()];
    assert_eq!(kept["ends"]["end_a"]["bore"], 20.0, "{file}");
    for component in file["components"].as_array().unwrap() {
        assert_eq!(component.get("flow"), None, "{component}");
    }
    remove_temp(&dir);
}

#[test]
fn a_block_of_a_component_that_is_gone_is_left_out_with_a_warning() {
    let mut file: Value = serde_json::from_str(&valve().to_json()).unwrap();
    file["flow"]["components"]["C9"] = json!({"closed": []});
    let doc = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    assert!(
        doc.load_warnings()
            .iter()
            .any(|w| w.contains("flow data of components that are not in the design")),
        "{:?}",
        doc.load_warnings()
    );
    assert_eq!(values(&flow(&doc, "C0")), dn20());
}

#[test]
fn renames_rewrite_the_block() {
    let mut doc = valve();
    let origin = doc
        .features()
        .find(|f| f.def.type_name() == "joint_origin")
        .unwrap()
        .uid;
    for step in [
        json!({"cmd": "rename_parameter", "name": "D", "new_name": "Bore"}),
        json!({"cmd": "rename_parameter", "name": "Kind", "new_name": "Seat"}),
        json!({"cmd": "rename_table", "name": "Curves", "new_name": "Losses"}),
        json!({"cmd": "rename_table_column", "table": "Losses", "name": "Pressure_kPa",
               "new_name": "Drop"}),
        json!({"cmd": "rename_table_column", "table": "Losses", "name": "Key", "new_name": "Which"}),
        json!({"cmd": "edit_feature", "uid": origin, "def": frame_at("inlet", 0.0)}),
    ] {
        run(&mut doc, step);
    }
    let entry = flow(&doc, "C0");
    let written = &entry["written"];
    assert_eq!(
        written["ends"],
        json!({"inlet": {"bore": "Bore", "mark": "A"}, "end_b": {"bore": "Bore"}})
    );
    assert_eq!(written["paths"][0]["from"], "inlet");
    assert_eq!(written["paths"][0]["laws"][0]["length"], "2 * Bore");
    assert_eq!(
        written["paths"][0]["laws"][2]["points"],
        json!({"table": "Losses", "key": {"param": "Seat"},
               "columns": {"pressure": "Drop", "key": "Which"}})
    );
    // The values are what they were.
    let laws = &entry["evaluated"]["paths"][0]["laws"];
    assert_eq!(
        laws[2]["points"],
        json!({"flow": [0.0, 1.0, 2.0], "pressure": [0.0, 4.0, 15.0]})
    );
    assert_eq!(entry["problems"], json!([]));

    // The columns' own names again: no `columns` left. Each rename is one
    // step.
    doc.undo().unwrap();
    assert_eq!(flow(&doc, "C0")["written"]["paths"][0]["from"], "end_a");
    for (name, new_name) in [("Drop", "Pressure_kPa"), ("Which", "Key")] {
        run(
            &mut doc,
            json!({"cmd": "rename_table_column", "table": "Losses", "name": name,
                   "new_name": new_name}),
        );
    }
    assert_eq!(
        flow(&doc, "C0")["written"]["paths"][0]["laws"][2]["points"],
        json!({"table": "Losses", "key": {"param": "Seat"}})
    );
}

#[test]
fn what_flow_data_use_is_not_deleted() {
    let mut doc = valve();
    // The options go first, so that only the flow data use the parameter.
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Rough", "expression": "0.01 mm"}),
    );
    let mut changed = block();
    changed["paths"][0]["laws"][0]["roughness"] = json!("Rough");
    run(&mut doc, json!({"cmd": "set_flow_data", "data": changed}));
    let used = "the flow data of";
    for step in [
        json!({"cmd": "delete_parameter", "name": "Rough"}),
        json!({"cmd": "delete_table", "name": "Curves"}),
        // A column it reads.
        json!({"cmd": "set_table", "name": "Curves", "table": {
            "columns": [{"name": "Key", "unit": "text"}, {"name": "Flow_m3h", "unit": ""}],
            "rows": [["soft", 0], ["soft", 1]]}}),
    ] {
        let error = refused(&mut doc, step);
        assert!(error.contains(used), "{error}");
    }
    let origin = doc
        .features()
        .find(|f| f.def.type_name() == "joint_origin")
        .unwrap()
        .uid;
    let error = refused(&mut doc, json!({"cmd": "delete_feature", "uid": origin}));
    assert!(
        error.contains("the mount frame end_a is used by the flow data of"),
        "{error}"
    );
    // A joint origin that is no mount frame any more.
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": origin, "def": origin_at(0.0)}),
    );
    assert!(error.contains(used), "{error}");

    // Without the flow data they go.
    run(&mut doc, json!({"cmd": "remove_flow_data"}));
    run(
        &mut doc,
        json!({"cmd": "delete_parameter", "name": "Rough"}),
    );
    run(&mut doc, json!({"cmd": "delete_feature", "uid": origin}));
}

#[test]
fn an_end_suppressed_in_a_row_takes_its_path_away() {
    let mut doc = valve();
    let drain = frame(&mut doc, "drain", 10.0);
    let mut with_drain = block();
    with_drain["ends"]["drain"] = json!({"bore": 8});
    with_drain["nodes"] = json!(["mid"]);
    with_drain["paths"] = json!([
        {"id": "a", "from": "end_a", "to": "mid", "laws": []},
        {"id": "b", "from": "mid", "to": "end_b", "laws": []},
        {"id": "drain", "from": "mid", "to": "drain", "laws": null}]);
    run(
        &mut doc,
        json!({"cmd": "set_flow_data", "data": with_drain}),
    );
    assert_eq!(flow(&doc, "C0")["not_calculated"][0]["id"], "drain");
    run(
        &mut doc,
        json!({"cmd": "suppress_feature", "uid": drain, "expression": "K < 8"}),
    );
    let entry = flow(&doc, "C0");
    assert_eq!(entry["written"], with_drain);
    assert_eq!(entry["evaluated"]["ends"].get("drain"), None, "{entry}");
    assert_eq!(entry["evaluated"]["paths"].as_array().unwrap().len(), 2);
    assert_eq!(entry["not_calculated"], json!([]));
    run(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "K", "expression": "10"}),
    );
    assert_eq!(
        flow(&doc, "C0")["evaluated"]["paths"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
}

#[test]
fn a_linked_component_has_the_values_and_follows_its_file() {
    let dir = unique_temp_dir("7193-linked");
    let (mut doc, made) = holder(&dir, true);
    let entry = flow_of(&doc, made);
    assert_eq!(entry["origin"], "design");
    assert_eq!(values(&entry), dn20());
    // Points inline and numbers only: it reads no table or parameter here.
    assert_eq!(
        entry["written"]["paths"][0]["laws"][2]["points"],
        json!({"flow": [0.0, 1.0, 2.0], "pressure": [0.0, 4.0, 15.0]})
    );
    assert_eq!(entry["written"]["sources"], sources());
    // By its occurrence too.
    let occurrence = doc.assembly().occurrences_of(made).next().unwrap().uid;
    assert_eq!(
        query(
            &doc,
            json!({"query": "flow_data", "occurrence": occurrence})
        ),
        entry
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "remove_flow_data", "component": made}),
    );
    assert!(error.contains("changes only with that file"), "{error}");

    // Saved and opened: nothing to take again from the unchanged file.
    let saved = doc.to_json();
    let mut doc = Document::from_json(&saved, MockKernel::default()).unwrap();
    doc.recompute();
    assert_eq!(flow_of(&doc, made), entry);
    let answer = run(&mut doc, json!({"cmd": "update_links", "base": base(&dir)}));
    assert!(!answer.to_string().contains("flow data"), "{answer}");

    // The file in another size.
    std::fs::write(dir.join("valve.mitcad"), larger().to_json()).unwrap();
    run(
        &mut doc,
        json!({"cmd": "update_link", "component": "Valve", "base": base(&dir)}),
    );
    assert_eq!(values(&flow_of(&doc, made)), dn25());
    doc.undo().unwrap();
    assert_eq!(values(&flow_of(&doc, made)), dn20());
    remove_temp(&dir);
}

#[test]
fn a_link_saved_before_takes_the_flow_data_of_its_unchanged_file() {
    let dir = unique_temp_dir("7193-stale");
    let (doc, made) = holder(&dir, true);
    let mut before: Value = serde_json::from_str(&doc.to_json()).unwrap();
    before.as_object_mut().unwrap().remove("flow");
    let mut doc = Document::from_json(&before.to_string(), MockKernel::default()).unwrap();
    doc.recompute();
    assert!(doc.flow_data_of(made).is_none());
    let answer = run(&mut doc, json!({"cmd": "update_links", "base": base(&dir)}));
    assert!(
        answer.to_string().contains("Valve takes the flow data of"),
        "{answer}"
    );
    assert_eq!(values(&flow_of(&doc, made)), dn20());
    remove_temp(&dir);
}

#[test]
fn a_copy_keeps_its_expressions_with_what_they_read() {
    let dir = unique_temp_dir("7193-copied");
    std::fs::write(dir.join("valve.mitcad"), valve().to_json()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    // The names are taken here by others.
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "D", "expression": "7 mm"}),
    );
    run(
        &mut doc,
        json!({"cmd": "set_table", "name": "Curves", "table": {
            "columns": [{"name": "X", "unit": ""}], "rows": [[1]]}}),
    );
    let made = insert(&mut doc, &dir, "valve.mitcad", "Valve", false);
    let entry = flow_of(&doc, made);
    assert_eq!(entry["origin"], "own");
    assert_eq!(values(&entry), dn20());
    let bore = entry["written"]["ends"]["end_a"]["bore"].as_str().unwrap();
    assert_ne!(bore, "D");
    let table = &entry["written"]["paths"][0]["laws"][2]["points"]["table"];
    assert_ne!(table, "Curves");
    // It follows the parameter copied with it.
    run(
        &mut doc,
        json!({"cmd": "set_parameter", "name": bore, "expression": "32 mm"}),
    );
    assert_eq!(values(&flow_of(&doc, made)).0, 32.0);

    // Pasted in the same design: its own block.
    let occurrence = doc.assembly().occurrences_of(made).next().unwrap().uid;
    let pasted = run(
        &mut doc,
        json!({"cmd": "paste_new", "occurrence": occurrence}),
    );
    let pasted = pasted["component"].as_str().unwrap();
    let copy = flow(&doc, pasted);
    assert_eq!(copy["origin"], "own");
    assert_eq!(values(&copy).0, 32.0);
    remove_temp(&dir);
}

#[test]
fn saved_as_a_design_replaced_and_without_history_it_keeps_its_data() {
    let dir = unique_temp_dir("7193-saved");
    let (mut doc, made) = holder(&dir, false);
    run(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": made,
               "path": dir.join("saved.mitcad"), "base": base(&dir)}),
    );
    let saved = std::fs::read_to_string(dir.join("saved.mitcad")).unwrap();
    let saved = Document::from_json(&saved, MockKernel::default()).unwrap();
    let entry = flow(&saved, "C0");
    assert_eq!(values(&entry), dn20());
    assert_eq!(entry["evaluated"]["sources"], sources());

    // Without its history the values stay: their parameters do too.
    run(
        &mut doc,
        json!({"cmd": "discard_history", "component": made}),
    );
    assert_eq!(values(&flow_of(&doc, made)), dn20());

    // Replaced by a link to a file in the other size.
    std::fs::write(dir.join("larger.mitcad"), larger().to_json()).unwrap();
    let occurrence = doc.assembly().occurrences_of(made).next().unwrap().uid;
    let answer = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence, "path": "larger.mitcad",
               "base": base(&dir)}),
    );
    let entry = flow(&doc, answer["component"].as_str().unwrap());
    assert_eq!(values(&entry), dn25());

    // Saved as a design and replaced by the link to it: with the mount
    // frames its ends name, where they were.
    let (mut doc, made) = holder(&dir, false);
    run(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": made,
               "path": dir.join("linked.mitcad"), "base": base(&dir), "replace": true}),
    );
    let entry = flow_of(&doc, made);
    assert_eq!(entry["origin"], "design");
    assert_eq!(values(&entry), dn20());
    assert_eq!(entry["problems"], json!([]));
    let frames: Vec<(String, [f64; 3])> = doc
        .frames_under(made)
        .into_iter()
        .map(|f| (f.frame.spec.name, f.at.apply_point([0.0; 3])))
        .collect();
    assert_eq!(
        frames,
        [
            ("end_a".to_owned(), [0.0; 3]),
            ("end_b".to_owned(), [0.0, 0.0, 40.0])
        ]
    );
    // The unchanged file gives nothing else.
    let answer = run(&mut doc, json!({"cmd": "update_links", "base": base(&dir)}));
    assert!(!answer.to_string().contains("flow data"), "{answer}");
    assert_eq!(flow_of(&doc, made), entry);
    // One step, undone whole.
    doc.undo().unwrap();
    assert_eq!(flow_of(&doc, made)["origin"], "own");
    assert_eq!(values(&flow_of(&doc, made)), dn20());
    remove_temp(&dir);
}

#[test]
fn a_block_takes_the_place_of_those_inside() {
    let dir = unique_temp_dir("7193-inside");
    let (mut doc, valve) = holder(&dir, true);
    let bare = Document::new(MockKernel::default());
    assert!(bare.flow_components().is_empty());
    let used = |doc: &Doc| -> Vec<String> {
        query(doc, json!({"query": "flow_data"}))["components"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["component"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(used(&doc), [valve.to_string()]);
    // The design names the frames of the valve inside it as its own ends.
    run(
        &mut doc,
        json!({"cmd": "set_flow_data", "data": {
            "ends": {"end_a": {"bore": 20}, "end_b": {"bore": 20}},
            "paths": [{"id": "all", "from": "end_a", "to": "end_b",
                       "laws": [{"kind": "kv", "kv": 4}]}]}}),
    );
    assert_eq!(used(&doc), ["C0"]);
    let entry = flow_of(&doc, valve);
    assert_eq!(entry["replaced_by"]["component"], "C0");
    assert_eq!(flow(&doc, "C0")["replaced_by"], Value::Null);

    // Linked with its components, each has its own.
    std::fs::write(dir.join("group.mitcad"), doc.to_json()).unwrap();
    let mut top = Document::new(MockKernel::default());
    let group = insert(&mut top, &dir, "group.mitcad", "Group", true);
    assert_eq!(used(&top), [group.to_string()]);
    assert_eq!(flow_of(&top, group)["evaluated"]["paths"][0]["id"], "all");
    remove_temp(&dir);
}

/// The valve in a library in memory, in the second version with a larger
/// Kv; or another design in its place.
#[derive(Default)]
struct Library {
    text: Option<String>,
}

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        let mut doc = valve();
        if request.rev == V2 {
            let mut changed = block();
            changed["paths"][0]["laws"][1]["kv"] = json!("K + 1");
            run(&mut doc, json!({"cmd": "set_flow_data", "data": changed}));
        }
        Ok(LibrarySource {
            text: self.text.clone().unwrap_or_else(|| doc.to_json()),
            store: MemoryStore::new(),
            rev: request.rev.clone(),
            label: if request.rev == V1 {
                "v1.0.0"
            } else {
                "v1.1.0"
            }
            .to_owned(),
            library: "test-valves".to_owned(),
            url: "https://example.org/valves.git".to_owned(),
            library_name: "Test valves".to_owned(),
            component: request.component.clone(),
            authors: vec!["Valve makers".to_owned()],
            path: "valves/valve.mitcad".to_owned(),
            name: "Valve".to_owned(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: String::new(),
            supplier: None,
            part_number: None,
            supplier_url: None,
            build: None,
            rows: Default::default(),
            non_printable: false,
            not_sectioned: false,
            parts: Vec::new(),
        })
    }
}

/// A design with the library's valve, and `more` of the insert's fields.
fn with_library_valve(more: Value) -> (Doc, String) {
    from_library(Library::default(), more)
}

fn from_library(library: Library, more: Value) -> (Doc, String) {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(library)));
    let mut step = json!({"cmd": "insert_component", "library": {"id": "test-valves",
        "url": "https://example.org/valves.git", "rev": V1, "component": "valve"}});
    for (key, value) in more.as_object().unwrap() {
        if key == "config" {
            step["library"]["config"] = value.clone();
        } else {
            step[key] = value.clone();
        }
    }
    let answer = run(&mut doc, step);
    (doc, answer["component"].as_str().unwrap().to_owned())
}

#[test]
fn a_library_part_follows_its_row_and_its_version() {
    let (mut doc, part) = with_library_valve(json!({"config": "DN25"}));
    let entry = flow(&doc, &part);
    assert_eq!(entry["row"], "DN25", "{entry}");
    assert_eq!(values(&entry), dn25());
    run(
        &mut doc,
        json!({"cmd": "update_library_parts",
               "changes": [{"component": part, "config": "DN20"}]}),
    );
    assert_eq!(values(&flow(&doc, &part)), dn20());
    run(
        &mut doc,
        json!({"cmd": "update_library_parts", "changes": [{"component": part, "rev": V2}]}),
    );
    assert_eq!(values(&flow(&doc, &part)).1, 7.3);
    doc.undo().unwrap();
    doc.undo().unwrap();
    assert_eq!(values(&flow(&doc, &part)), dn25());
}

#[test]
fn a_part_with_options_gives_the_data_of_its_kept_source() {
    let (mut doc, part) =
        with_library_valve(json!({"parameters": {"D": "20 mm", "K": "6.3", "Kind": "'soft'"}}));
    let entry = flow(&doc, &part);
    assert_eq!(entry["origin"], "options");
    assert_eq!(entry["written"], block());
    assert_eq!(values(&entry), dn20());
    let error = refused(
        &mut doc,
        json!({"cmd": "set_flow_data", "component": part, "data": {}}),
    );
    assert!(!error.is_empty());

    // Another option, its values worked out again without the library.
    let saved = doc.to_json();
    let mut doc = Document::from_json(&saved, MockKernel::default()).unwrap();
    doc.recompute();
    run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": part,
               "parameters": {"D": "25 mm", "K": "10", "Kind": "'hard'"}}),
    );
    let entry = flow(&doc, &part);
    assert_eq!(values(&entry), dn25());
    assert_eq!(entry["options"]["K"], "10", "{entry}");

    // Converted to features, its data follow the parameters it had.
    run(
        &mut doc,
        json!({"cmd": "convert_derived_part", "component": part}),
    );
    let entry = flow(&doc, &part);
    assert_eq!(entry["origin"], "own", "{entry}");
    assert_eq!(values(&entry), dn25());
}

#[test]
fn a_design_taken_as_one_body_has_the_data_of_its_only_component() {
    // The valve copied into a design that has an option of its own; as one
    // derived part that design is one body.
    let dir = unique_temp_dir("7193-one-body");
    let (mut doc, valve) = holder(&dir, false);
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "W", "expression": "5 mm"}),
    );
    let one = doc.to_json();
    let first = doc.assembly().occurrences_of(valve).next().unwrap().uid;
    run(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": first,
               "transform": {"translation": [100, 0, 0]}}),
    );
    let two = doc.to_json();
    let options = json!({"parameters": {"W": "6 mm"}});
    let (top, part) = from_library(Library { text: Some(one) }, options.clone());
    assert_eq!(values(&flow(&top, &part)), dn20());
    // Placed twice, how the two are connected is not known.
    let (top, part) = from_library(Library { text: Some(two) }, options);
    let entry = flow(&top, &part);
    let why = entry["not_calculated"][0].clone();
    assert_eq!(why["part"], "block", "{entry}");
    assert!(
        why["text"]
            .as_str()
            .unwrap()
            .contains("several parts inside it"),
        "{why}"
    );
    remove_temp(&dir);
}
