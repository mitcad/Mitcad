// SPDX-License-Identifier: MIT
//! Toolpath patterns whose spacings name parameters of the design
//! (mitcad#6686): the block of `machined()` with Contour 1 and Drill 1 in a
//! pattern. A rename of the parameters is followed in its undo step and
//! leaves the toolpaths as they were (up to date, failed or out of date);
//! a parameter that only a spacing uses is not deleted, and a feature's own
//! stays when the feature goes.

use super::*;
use mitcad_model::cam::operations_computed_on_this_thread as computed;

const NO_TOOL: &str = "The operation's tool is not in the machine's tool library.";

fn add_parameter(doc: &mut Document<MockKernel>, name: &str, value: f64) {
    command(
        doc,
        json!({"cmd": "add_parameter", "name": name, "value": value}),
    );
}

fn rename(doc: &mut Document<MockKernel>, name: &str, new_name: &str) {
    command(
        doc,
        json!({"cmd": "rename_parameter", "name": name, "new_name": new_name}),
    );
}

fn set_pattern(doc: &mut Document<MockKernel>, kind: Value) {
    let ids: Vec<Value> = operations(doc)[2..]
        .iter()
        .map(|o| o["id"].clone())
        .collect();
    command(
        doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"patterns": [
            {"name": "Plates", "operations": ids, "kind": kind}]}}),
    );
}

/// The block with a Grid of 2 x 2, 60 mm apart along X (`gap_x`) and 45 mm
/// along Y (`gap_y + 5`), its toolpaths not generated.
fn grid() -> Document<MockKernel> {
    let mut doc = machined();
    add_parameter(&mut doc, "gap_x", 60.0);
    add_parameter(&mut doc, "gap_y", 40.0);
    set_pattern(
        &mut doc,
        json!({"type": "grid", "count": 2, "spacing": "gap_x",
               "count2": 2, "spacing2": "gap_y + 5"}),
    );
    doc
}

fn generate(doc: &mut Document<MockKernel>) {
    command(doc, json!({"cmd": "cam_generate", "setup": 1}));
}

fn pattern(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_setups"}))["setups"][0]["patterns"][0].clone()
}

/// The two spacings as they are typed.
fn typed(doc: &Document<MockKernel>) -> [Value; 2] {
    let kind = &pattern(doc)["kind"];
    [kind["spacing"].clone(), kind["spacing2"].clone()]
}

fn assert_copies(doc: &Document<MockKernel>) {
    let pattern = pattern(doc);
    assert_eq!(pattern["spacings"], json!([60.0, 45.0]), "{pattern}");
    let shifts: Vec<Value> = pattern["copies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["shift"].clone())
        .collect();
    assert_eq!(
        shifts,
        [
            json!([0.0, 0.0]),
            json!([60.0, 0.0]),
            json!([0.0, 45.0]),
            json!([60.0, 45.0])
        ],
        "{pattern}"
    );
}

#[test]
fn a_grid_s_spacings_follow_a_rename_and_its_toolpaths_stay_up_to_date() {
    let mut doc = grid();
    generate(&mut doc);
    assert_copies(&doc);
    assert_eq!(states(&doc), ["up_to_date"; 4]);
    let before = doc.to_json();
    let post = query(&doc, json!({"query": "cam_post", "setup": 1}));

    let at = computed();
    rename(&mut doc, "gap_x", "pitch_x");
    let one_renamed = doc.to_json();
    rename(&mut doc, "gap_y", "pitch_y");
    assert_eq!(typed(&doc), [json!("pitch_x"), json!("pitch_y + 5")]);
    assert_copies(&doc);
    assert_eq!(states(&doc), ["up_to_date"; 4]);
    assert_eq!(query(&doc, json!({"query": "cam_post", "setup": 1})), post);
    assert_eq!(computed() - at, 0, "a rename computes no toolpath again");

    // The spacings follow the parameters under their new names.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "pitch_x", "value": 70}),
    );
    assert_eq!(pattern(&doc)["spacings"], json!([70.0, 45.0]));
    command(&mut doc, json!({"cmd": "undo"}));

    // Each rename is one undo step with its spacing.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), one_renamed);
    assert_eq!(typed(&doc), [json!("pitch_x"), json!("gap_y + 5")]);
    assert_eq!(states(&doc), ["up_to_date"; 4]);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), before);
    assert_eq!(typed(&doc), [json!("gap_x"), json!("gap_y + 5")]);
    assert_copies(&doc);
    assert_eq!(states(&doc), ["up_to_date"; 4]);
    assert_eq!(query(&doc, json!({"query": "cam_post", "setup": 1})), post);
}

/// A toolpath that is not up to date is not made so by a rename: one out of
/// date stays it, one that failed stays failed with its reason, also after
/// the rename's undo.
#[test]
fn a_rename_leaves_failed_and_out_of_date_toolpaths_as_they_are() {
    let mut doc = grid();
    generate(&mut doc);
    let drill = operations(&doc)[3]["id"].clone();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": drill,
               "changes": {"depths": {"bottom": -10}}}),
    );
    let out_of_date = ["up_to_date", "up_to_date", "up_to_date", "out_of_date"];
    assert_eq!(states(&doc), out_of_date);
    rename(&mut doc, "gap_x", "pitch_x");
    assert_eq!(states(&doc), out_of_date);

    command(
        &mut doc,
        json!({"cmd": "cam_tool_delete", "machine": "router", "number": 2}),
    );
    generate(&mut doc);
    let failed = |doc: &Document<MockKernel>| {
        assert_eq!(
            states(doc),
            ["up_to_date", "up_to_date", "up_to_date", "failed"]
        );
        assert_eq!(operations(doc)[3]["error"], json!(NO_TOOL));
    };
    failed(&doc);
    rename(&mut doc, "gap_y", "pitch_y");
    failed(&doc);
    command(&mut doc, json!({"cmd": "undo"}));
    failed(&doc);
}

/// A spacing that names a parameter and reads a table.
#[test]
fn a_spacing_with_a_table_and_a_parameter_follows_both_renames() {
    let mut doc = machined();
    add_parameter(&mut doc, "gap", 5.0);
    command(
        &mut doc,
        json!({"cmd": "set_table", "name": "Plates", "table": {
            "columns": [{"name": "Pitch", "unit": "mm"}], "rows": [[60]]}}),
    );
    set_pattern(
        &mut doc,
        json!({"type": "linear", "count": 2, "spacing": "INDEX(Plates.Pitch; 1) + gap"}),
    );
    generate(&mut doc);
    rename(&mut doc, "gap", "margin");
    command(
        &mut doc,
        json!({"cmd": "rename_table", "name": "Plates", "new_name": "Sheets"}),
    );
    let pattern = pattern(&doc);
    assert_eq!(
        pattern["kind"]["spacing"],
        json!("INDEX(Sheets.Pitch; 1) + margin")
    );
    assert_eq!(pattern["spacings"], json!([65.0]));
    assert_eq!(states(&doc), ["up_to_date"; 4]);
}

#[test]
fn a_parameter_only_a_spacing_uses_is_not_deleted() {
    let mut doc = grid();
    for name in ["gap_x", "gap_y"] {
        let message = refused(&mut doc, json!({"cmd": "delete_parameter", "name": name}));
        assert!(
            message.ends_with(&format!(
                "parameter {name} is used by the CAM setup Setup 1"
            )),
            "{message}"
        );
    }
    assert_copies(&doc);
    // Without the pattern both go.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"patterns": []}}),
    );
    for name in ["gap_x", "gap_y"] {
        command(&mut doc, json!({"cmd": "delete_parameter", "name": name}));
    }
}

#[test]
fn a_feature_s_parameter_a_spacing_uses_stays_when_the_feature_goes() {
    let mut doc = machined();
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
              "extent": {"type": "distance", "distance": "pitch = 60 mm"}, "operation": "new_body"}},
            {"cmd": "cam_setup_edit", "setup": 1, "changes": {"bodies": ["F2.b0"]}},
        ]),
    );
    let parameter = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "parameters"}))
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == "pitch")
            .cloned()
    };
    assert_eq!(parameter(&doc).unwrap()["owner"], json!("F4"));
    let delete = json!({"cmd": "delete_feature", "uid": "F4"});

    // Nothing uses it: it goes with its feature.
    command(&mut doc, delete.clone());
    assert_eq!(parameter(&doc), None);
    command(&mut doc, json!({"cmd": "undo"}));

    set_pattern(
        &mut doc,
        json!({"type": "linear", "count": 2, "spacing": "pitch"}),
    );
    command(&mut doc, delete);
    let kept = parameter(&doc).unwrap();
    assert_eq!(kept["owner"], Value::Null, "{kept}");
    assert_eq!(kept["kind"], json!("user"), "{kept}");
    assert_eq!(pattern(&doc)["spacings"], json!([60.0]));
}

/// Two parameters of a linked skeleton that swap their names there
/// (mitcad#6874): the spacings follow them, and the toolpaths stay up to
/// date.
#[test]
fn toolpaths_stay_up_to_date_when_a_skeletons_parameters_swap_names() {
    let folder = unique_temp_dir("6874-toolpaths");
    let file = folder.join("Common.mitcad");
    let mut source = Document::new(MockKernel::default());
    add_parameter(&mut source, "gap_x", 60.0);
    add_parameter(&mut source, "gap_y", 40.0);
    command(
        &mut source,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 7}}}),
    );
    source.save_file(&file, FileFormat::Single).unwrap();
    let mut doc = machined();
    command(
        &mut doc,
        json!({"cmd": "insert_component", "path": "Common.mitcad",
               "base": folder.to_string_lossy()}),
    );
    set_pattern(
        &mut doc,
        json!({"type": "grid", "count": 2, "spacing": "gap_x",
               "count2": 2, "spacing2": "gap_y + 5"}),
    );
    generate(&mut doc);
    assert_copies(&doc);
    assert_eq!(states(&doc), ["up_to_date"; 4]);

    rename(&mut source, "gap_x", "meanwhile");
    rename(&mut source, "gap_y", "gap_x");
    rename(&mut source, "meanwhile", "gap_y");
    source.save_file(&file, FileFormat::Single).unwrap();
    let at = computed();
    doc.update_link(None, Some(&folder)).unwrap();
    assert_eq!(typed(&doc), [json!("gap_y"), json!("gap_x + 5")]);
    assert_copies(&doc);
    assert_eq!(states(&doc), ["up_to_date"; 4]);
    assert_eq!(computed() - at, 0, "a rename computes no toolpath again");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(typed(&doc), [json!("gap_x"), json!("gap_y + 5")]);
    assert_eq!(states(&doc), ["up_to_date"; 4]);
    remove_temp(&folder);
}
