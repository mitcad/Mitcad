// SPDX-License-Identifier: MIT
//! What a material cuts like and its own cutting numbers (mitcad#7215,
//! docs/cam.md "What a material cuts like") through the JSON api on the mock
//! kernel: made, copied, edited and refused; in the queries, the design
//! file, an import, a library's copy and its update, and the comparison of
//! versions.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model_api::DocumentApi;
use mitcad_model_diff::diff_states;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// A material as `materials` lists it.
fn material(doc: &Document<MockKernel>, id: &str) -> Value {
    query(doc, json!({"query": "materials"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == id)
        .unwrap_or_else(|| panic!("no {id}"))
        .clone()
}

/// A design with a material of its own that cuts like Aluminum 6061 with a
/// number of its own.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "create_material", "id": "alloy", "name": "Shop Alloy", "density": 2.7,
               "machining": {"group": "aluminium_6061", "numbers": {"carbide_vc": 220}}}),
    );
    doc
}

fn machining(doc: &Document<MockKernel>) -> Value {
    material(doc, "alloy")["machining"].clone()
}

#[test]
fn the_values_are_made_copied_edited_and_refused() {
    let mut doc = design();
    assert_eq!(
        machining(&doc),
        json!({"group": "aluminium_6061", "numbers": {"carbide_vc": 220.0}})
    );
    assert_eq!(material(&doc, "alloy")["cuts_like"], json!("Aluminum 6061"));
    // The built-in ones have theirs; glass has none.
    assert_eq!(
        material(&doc, "steel")["machining"],
        json!({"group": "steel_1040"})
    );
    assert!(material(&doc, "glass").get("machining").is_none());
    assert!(material(&doc, "glass").get("cuts_like").is_none());
    // A material the user makes has none by itself, whatever its name says.
    command(
        &mut doc,
        json!({"cmd": "create_material", "id": "bare", "name": "Aluminum 6061", "density": 2.7}),
    );
    assert!(material(&doc, "bare").get("machining").is_none());
    // A copy keeps its source's.
    command(
        &mut doc,
        json!({"cmd": "create_material", "id": "copy", "based_on": "alloy"}),
    );
    assert_eq!(material(&doc, "copy")["machining"], machining(&doc));

    // The fields given change, one undo step each; null takes one away.
    let depth = doc.undo_depth();
    let edit = |doc: &mut Document<MockKernel>, machining: Value| {
        command(
            doc,
            json!({"cmd": "edit_material", "id": "alloy", "machining": machining}),
        )
    };
    edit(&mut doc, json!({"numbers": {"tap_vc": 12}}));
    assert_eq!(
        machining(&doc)["numbers"],
        json!({"carbide_vc": 220.0, "tap_vc": 12.0})
    );
    edit(&mut doc, json!({"numbers": {"carbide_vc": null}}));
    edit(&mut doc, json!({"group": "aluminium_7075"}));
    assert_eq!(
        machining(&doc),
        json!({"group": "aluminium_7075", "numbers": {"tap_vc": 12.0}})
    );
    assert_eq!(doc.undo_depth(), depth + 3);
    edit(&mut doc, Value::Null);
    assert!(machining(&doc).is_null());
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(machining(&doc)["group"], json!("aluminium_7075"));

    for (wrong, says) in [
        (json!({"group": "cheese"}), "cheese"),
        (
            json!({"numbers": {"speed": 3}}),
            "speed is no cutting number",
        ),
        (json!({"numbers": {"carbide_vc": 0}}), "above zero"),
    ] {
        let e = refused(
            &mut doc,
            json!({"cmd": "edit_material", "id": "alloy", "machining": wrong}),
        );
        assert!(e.contains(says), "{e}");
    }
    // A built-in one is read only.
    refused(
        &mut doc,
        json!({"cmd": "edit_material", "id": "steel", "machining": {"group": "steel_4140"}}),
    );
}

#[test]
fn the_design_file_an_import_and_the_comparison_have_them() {
    let mut doc = design();
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(file["materials"][0]["machining"], machining(&doc));
    let reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(machining(&reopened), machining(&doc));
    assert_eq!(reopened.to_json(), saved);

    // The comparison of versions names the group as the windows do.
    let before = doc.state().clone();
    command(
        &mut doc,
        json!({"cmd": "edit_material", "id": "alloy",
               "machining": {"group": "titanium_6al4v", "numbers": {"carbide_vc": 40}}}),
    );
    let diff = diff_states(&before, doc.state());
    assert_eq!(diff.materials.len(), 1);
    let text = diff.to_plain_text();
    assert!(text.contains("Aluminum 6061 -> Titanium 6Al-4V"), "{text}");
    assert!(text.contains("220 -> 40"), "{text}");
    assert!(!text.contains("aluminium_6061"), "{text}");

    // A file of materials.
    let csv = "name,density [g/cm3],machining_group,machining_carbide_vc\n\
               Shop Bronze,8.8,brass_c360,150\n\
               Shop Glass,2.5,,\n";
    command(
        &mut doc,
        json!({"cmd": "import_materials", "text": csv, "format": "csv"}),
    );
    let imported = |name: &str| {
        doc.custom_materials()
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("no {name}"))
            .machining
    };
    assert_eq!(
        json!(imported("Shop Bronze")),
        json!({"group": "brass_c360", "numbers": {"carbide_vc": 150.0}})
    );
    assert_eq!(imported("Shop Glass"), None);
}

#[test]
fn a_librarys_copy_is_updated_with_them() {
    let project = unique_temp_dir("material-machining");
    let path = project.to_string_lossy().to_string();
    let mut doc = Document::new(MockKernel::default());
    let made = command(
        &mut doc,
        json!({"cmd": "create_material", "name": "Crib Steel", "density": 7.85,
               "machining": {"group": "steel_1040"}, "library": "project", "project": path}),
    );
    let id = made["id"].as_str().unwrap().to_owned();
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": "C0", "material": id,
               "library": "project", "project": path}),
    );
    let group = |doc: &Document<MockKernel>| {
        doc.custom_materials()[0]
            .machining
            .and_then(|m| m.group)
            .map(|g| g.word())
    };
    assert_eq!(group(&doc), Some("steel_1040"));
    // Changed in the library from this design: its copy takes the change.
    let edit = |doc: &mut Document<MockKernel>, group: &str| {
        command(
            doc,
            json!({"cmd": "edit_material", "id": id, "machining": {"group": group},
                   "library": "project", "project": path}),
        )
    };
    edit(&mut doc, "stainless_304");
    assert_eq!(group(&doc), Some("stainless_304"));
    // Changed from another design: the copy stays until it is updated, and
    // its row says that the library's was changed.
    edit(&mut Document::new(MockKernel::default()), "steel_4140");
    assert_eq!(group(&doc), Some("stainless_304"));
    let copy = doc.custom_materials()[0].id.clone();
    let row = |doc: &Document<MockKernel>, place: &str, id: &str| {
        let items = query(
            doc,
            json!({"query": "library_items", "kind": "material", "by_place": true,
                   "project": path}),
        );
        items["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["place"] == place && r["id"] == id)
            .unwrap_or_else(|| panic!("no {place} row: {items}"))
            .clone()
    };
    assert_eq!(
        row(&doc, "project", &id)["item"]["machining"],
        json!({"group": "steel_4140"})
    );
    assert_eq!(row(&doc, "design", &copy)["changed"], json!(true));
    command(
        &mut doc,
        json!({"cmd": "update_from_print_library", "kind": "material", "id": copy,
               "project": path}),
    );
    assert_eq!(group(&doc), Some("steel_4140"));
    assert_eq!(row(&doc, "design", &copy)["changed"], json!(false));
    remove_temp(&project);
}
