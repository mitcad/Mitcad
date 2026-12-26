// SPDX-License-Identifier: MIT
//! A linked skeleton's parameters renamed there while their old names are
//! given to others (mitcad#6874), with the mock kernel: the design follows
//! the parameters by their numbers, not by the names.
//!
//! - `Width` renamed and a new `Width` made in one save, and two names
//!   swapped in one save: the design keeps its size, its formulas and texts
//!   take the new names, in one undo step and on opening.
//! - A name another renamed parameter leaves is not taken for one in use.
//! - The name decides when the number measures another kind of thing now,
//!   and first when the file's numbers are new: another design in its place,
//!   or one saved by a MitCad that kept no numbers.

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::ids::ComponentUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FileFormat, SaveStamp};

use super::skeleton_parameters_6566_tests::{
    Folder, add, all_built, block, board, command, common, field, has, is_long, names, query, set,
    skeleton,
};

fn rename(doc: &mut Document<MockKernel>, name: &str, new_name: &str) {
    command(
        doc,
        json!({"cmd": "rename_parameter", "name": name, "new_name": new_name}),
    );
}

/// `a` and `b` take each other's names.
fn swap(doc: &mut Document<MockKernel>, a: &str, b: &str) {
    rename(doc, a, "Meanwhile");
    rename(doc, b, a);
    rename(doc, "Meanwhile", b);
}

/// Whether a parameter of the design has exactly this formula.
fn has_formula(doc: &Document<MockKernel>, formula: &str) -> bool {
    query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["expression"] == formula)
}

#[test]
fn a_renamed_parameter_is_followed_when_its_old_name_is_another_ones() {
    let folder = Folder::new("6874-reused");
    let mut source = common();
    folder.save(&source, "Common.mitcad");
    let mut part = Document::new(MockKernel::default());
    let (linked, _, _) = folder.insert(&mut part, "Common.mitcad");
    block(&mut part, "Width / 8");
    is_long(&part, ComponentUid::ROOT, 50.0);
    command(
        &mut part,
        json!({"cmd": "set_property", "owner": "C0", "set": "Identity",
               "key": "Description", "value": "{param:Width} wide"}),
    );

    // One save: Width is Outer_Width, and Width is something else.
    rename(&mut source, "Width", "Outer_Width");
    add(&mut source, "Width", "90 mm");
    folder.save(&source, "Common.mitcad");
    let steps = part.undo_depth();
    let lines = folder.update(&mut part, linked);
    assert!(
        !has(&lines, "is named") && !has(&lines, "no longer has"),
        "{lines:?}"
    );
    assert_eq!(names(&part, "linked"), ["Outer_Width", "Height", "Width"]);
    assert_eq!(field(&part, "Outer_Width", "text"), "400 mm");
    assert_eq!(field(&part, "Width", "text"), "90 mm");
    assert!(has_formula(&part, "Outer_Width / 8"));
    assert!(part.to_json().contains("{param:Outer_Width} wide"));
    is_long(&part, ComponentUid::ROOT, 50.0);
    all_built(&part);

    // One undo takes it back.
    assert_eq!(part.undo_depth(), steps + 1);
    part.undo();
    assert_eq!(names(&part, "linked"), ["Width", "Height"]);
    assert_eq!(field(&part, "Width", "text"), "400 mm");
    assert!(has_formula(&part, "Width / 8"));
    assert!(part.to_json().contains("{param:Width} wide"));
    is_long(&part, ComponentUid::ROOT, 50.0);

    // Followed from then on under the new name.
    part.redo();
    set(&mut source, "Outer_Width", "480 mm");
    folder.save(&source, "Common.mitcad");
    folder.update(&mut part, linked);
    is_long(&part, ComponentUid::ROOT, 60.0);
}

#[test]
fn two_parameters_that_swap_names_keep_what_follows_them() {
    let folder = Folder::new("6874-swapped");
    let mut source = common();
    folder.save(&source, "Common.mitcad");
    folder.save(&board(), "Board.mitcad");
    let mut doc = Document::new(MockKernel::default());
    let (linked, _, _) = folder.insert(&mut doc, "Common.mitcad");
    // An extrusion, a formula of both, a linked design's option, a text and
    // an explode step.
    let housing: ComponentUid = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Housing"}),
    )["component"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    doc.activate_component(housing).unwrap();
    block(&mut doc, "Width / 8");
    doc.activate_component(ComponentUid::ROOT).unwrap();
    add(&mut doc, "Rest", "Width - Height / 2");
    let (shelf, _, _) = folder.insert_with(
        &mut doc,
        "Board.mitcad",
        json!({"parameters": {"Length": "Width / 4"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C0", "set": "Identity",
               "key": "Description", "value": "{param:Width} by {param:Height}"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_explode_view", "steps": [
            {"occurrences": ["Housing:1"], "distance": "2 * Height", "direction": "z"}]}),
    );
    folder.save(&doc, "Cabinet.mitcad");

    let step = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "explode_views"}))[0]["steps"][0]["distance"].clone()
    };
    let follows = |doc: &Document<MockKernel>, width: &str, height: &str| {
        assert_eq!(names(doc, "linked"), [width, height]);
        assert_eq!(field(doc, width, "text"), "400 mm");
        assert_eq!(field(doc, height, "text"), "300 mm");
        assert!(has_formula(doc, &format!("{width} / 8")));
        assert_eq!(
            field(doc, "Rest", "expression"),
            format!("{width} - {height} / 2")
        );
        assert_eq!(field(doc, "Rest", "text"), "250 mm");
        assert_eq!(step(doc), format!("2 * {height}"));
        let text = format!("{{param:{width}}} by {{param:{height}}}");
        assert!(doc.to_json().contains(&text));
        is_long(doc, housing, 50.0);
        is_long(doc, shelf, 100.0);
        all_built(doc);
    };
    follows(&doc, "Width", "Height");

    swap(&mut source, "Width", "Height");
    folder.save(&source, "Common.mitcad");
    let steps = doc.undo_depth();
    let lines = folder.update(&mut doc, linked);
    assert!(
        !has(&lines, "is named") && !has(&lines, "no longer has"),
        "{lines:?}"
    );
    follows(&doc, "Height", "Width");
    assert_eq!(doc.undo_depth(), steps + 1);
    doc.undo();
    follows(&doc, "Width", "Height");

    // The same when the design is opened.
    let (opened, _) = folder.open("Cabinet.mitcad");
    follows(&opened, "Height", "Width");
    assert_eq!(opened.undo_depth(), 0);
}

#[test]
fn a_name_another_renamed_parameter_leaves_is_free() {
    let folder = Folder::new("6874-left");
    let mut source = common();
    add(&mut source, "Depth", "50 mm");
    folder.save(&source, "Common.mitcad");
    let mut part = Document::new(MockKernel::default());
    // This design's own Width.
    add(&mut part, "Width", "10 mm");
    let (linked, _, _) = folder.insert(&mut part, "Common.mitcad");
    assert_eq!(names(&part, "linked"), ["Common_Width", "Height", "Depth"]);
    add(&mut part, "Total", "Common_Width + Height / 2 + 3 * Depth");

    // Width is Height, Height is Depth, and Depth is Width.
    rename(&mut source, "Depth", "Meanwhile");
    rename(&mut source, "Height", "Depth");
    rename(&mut source, "Width", "Height");
    rename(&mut source, "Meanwhile", "Width");
    folder.save(&source, "Common.mitcad");
    let lines = folder.update(&mut part, linked);
    let named: Vec<&String> = lines.iter().filter(|l| l.contains("is named")).collect();
    assert_eq!(
        named,
        [
            "Common: its parameter Width is named Common_Width in this design, which has another \
             Width"
        ]
    );
    assert_eq!(names(&part, "linked"), ["Height", "Depth", "Common_Width"]);
    assert_eq!(
        field(&part, "Total", "expression"),
        "Height + Depth / 2 + 3 * Common_Width"
    );
    assert_eq!(field(&part, "Total", "text"), "700 mm");
    assert_eq!(field(&part, "Width", "text"), "10 mm");
}

#[test]
fn the_name_decides_when_the_number_measures_another_kind_of_thing() {
    let folder = Folder::new("6874-kind");
    let mut source = common();
    folder.save(&source, "Common.mitcad");
    let mut part = Document::new(MockKernel::default());
    let (linked, _, _) = folder.insert(&mut part, "Common.mitcad");
    block(&mut part, "Width / 8");
    rename(&mut source, "Width", "Turn");
    command(
        &mut source,
        json!({"cmd": "set_parameter", "name": "Turn", "expression": "30 deg", "unit": "deg"}),
    );
    add(&mut source, "Width", "80 mm");
    folder.save(&source, "Common.mitcad");
    folder.update(&mut part, linked);
    assert_eq!(names(&part, "linked"), ["Width", "Height", "Turn"]);
    assert_eq!(field(&part, "Turn", "unit"), "deg");
    assert!(has_formula(&part, "Width / 8"));
    is_long(&part, ComponentUid::ROOT, 10.0);
}

fn save_at(doc: &Document<MockKernel>, path: &Path, time: &str) {
    let stamp = SaveStamp {
        time: time.to_owned(),
        by: String::new(),
        with: "MitCad 1.2.3".to_owned(),
    };
    doc.save_file_stamped(path, FileFormat::Single, &stamp)
        .unwrap();
}

#[test]
fn another_design_in_the_files_place_is_followed_by_names() {
    let folder = Folder::new("6874-again");
    let file = folder.file("Common.mitcad");
    save_at(&common(), &file, "2026-12-01T10:00:00Z");
    let mut part = Document::new(MockKernel::default());
    let (linked, _, _) = folder.insert(&mut part, "Common.mitcad");
    block(&mut part, "Width / 8");

    // Made again without Height, and with one more parameter before Width:
    // Width has the number Height had.
    add(&mut part, "Half", "Height / 2");
    let mut again = skeleton(&[("Depth", "50 mm"), ("Width", "400 mm")]);
    save_at(&again, &file, "2026-12-02T10:00:00Z");
    let lines = folder.update(&mut part, linked);
    assert!(
        has(&lines, "no longer has the parameter Height"),
        "{lines:?}"
    );
    assert_eq!(names(&part, "linked"), ["Width", "Height", "Depth"]);
    assert_eq!(field(&part, "Half", "text"), "150 mm");
    assert!(has_formula(&part, "Width / 8"));
    is_long(&part, ComponentUid::ROOT, 50.0);

    // The same design from now on: by its numbers.
    swap(&mut again, "Width", "Depth");
    save_at(&again, &file, "2026-12-03T10:00:00Z");
    folder.update(&mut part, linked);
    assert_eq!(names(&part, "linked"), ["Depth", "Height", "Width"]);
    assert!(has_formula(&part, "Depth / 8"));
    is_long(&part, ComponentUid::ROOT, 50.0);
}

#[test]
fn a_file_numbered_anew_by_an_older_version_is_followed_by_names() {
    let folder = Folder::new("6874-older");
    let mut source = skeleton(&[("Spare", "1 mm"), ("Width", "400 mm"), ("Height", "300 mm")]);
    folder.save(&source, "Common.mitcad");
    let mut part = Document::new(MockKernel::default());
    let (linked, _, _) = folder.insert(&mut part, "Common.mitcad");
    block(&mut part, "Width / 8");

    // Spare deleted by a MitCad that kept no numbers: Height has the number
    // Width had.
    source.delete_parameter("Spare").unwrap();
    folder.save(&source, "Common.mitcad");
    let file = folder.file("Common.mitcad");
    let text = std::fs::read_to_string(&file).unwrap();
    let mut saved: Value = serde_json::from_str(&text).unwrap();
    let numbered = saved["parameters"].as_array_mut().unwrap();
    assert_eq!(numbered[0]["id"], 1, "{numbered:?}");
    for parameter in numbered {
        parameter.as_object_mut().unwrap().remove("id");
    }
    saved.as_object_mut().unwrap().remove("next_parameter");
    std::fs::write(&file, saved.to_string()).unwrap();
    let lines = folder.update(&mut part, linked);
    assert!(!has(&lines, "no longer has"), "{lines:?}");
    assert_eq!(names(&part, "linked"), ["Width", "Height"]);
    assert_eq!(field(&part, "Height", "text"), "300 mm");
    assert!(has_formula(&part, "Width / 8"));
    is_long(&part, ComponentUid::ROOT, 50.0);

    // The numbers it has now are followed.
    let mut source = folder.read("Common.mitcad");
    swap(&mut source, "Width", "Height");
    folder.save(&source, "Common.mitcad");
    folder.update(&mut part, linked);
    assert!(has_formula(&part, "Height / 8"));
    is_long(&part, ComponentUid::ROOT, 50.0);
}
