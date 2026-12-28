// SPDX-License-Identifier: MIT
//! Export on Save (mitcad#7241) with the mock kernel: the setting in the
//! design (an undo step that recomputes nothing, kept in the file, no word
//! of it while nothing was ever chosen), which saves write their files and
//! which leave them, where, a file somebody else put there, failures that
//! leave the older file, and the run of the application: of the saved
//! state, waited for by a later save, given up.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::exchange::{BaseInput, ImportBody, read_stl};
use mitcad_model::test_support::block;
use mitcad_model::testing::{MockKernel, MockShape, remove_temp, unique_temp_dir};
use mitcad_model_api::{DocumentApi, prepare_export_on_save};

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|r| serde_json::from_str(&r).unwrap())
        .map_err(|e| e.to_string())
}

fn query(doc: &Document<MockKernel>, name: &str) -> Value {
    let answer = doc.query(&json!({"query": name}).to_string()).unwrap();
    serde_json::from_str(&answer).unwrap()
}

/// A block whose saves write an STL file.
fn design() -> Document<MockKernel> {
    let mut doc = block().doc;
    command(
        &mut doc,
        json!({"cmd": "set_export_on_save", "formats": {"stl": {"refinement": "low"}}}),
    )
    .unwrap();
    doc
}

/// What a caller keeps of the files written, from save to save.
#[derive(Default)]
struct Known(serde_json::Map<String, Value>);

impl Known {
    fn note(&mut self, answer: &Value) {
        for file in answer["files"].as_array().unwrap() {
            if file["status"] == "written" {
                self.0.insert(
                    file["format"].as_str().unwrap().to_owned(),
                    json!({"path": file["path"], "sha256": file["sha256"],
                           "signature": file["signature"]}),
                );
            }
        }
    }

    fn save(&mut self, doc: &mut Document<MockKernel>, design: &Path) -> Value {
        let answer = command(
            doc,
            json!({"cmd": "write_export_on_save", "design": design, "written": self.0}),
        )
        .unwrap();
        self.note(&answer);
        answer
    }
}

fn statuses(answer: &Value) -> Vec<&str> {
    answer["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| file["status"].as_str().unwrap())
        .collect()
}

/// The design saved, read and built again.
fn read_again(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let mut read = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    read.recompute();
    read
}

/// The folder has these names, and no temporary folder among them.
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn hide(doc: &mut Document<MockKernel>, visible: bool) {
    command(
        doc,
        json!({"cmd": "set_body_visible", "uid": "F2.b0", "visible": visible}),
    )
    .unwrap();
}

#[test]
fn the_setting_is_one_undo_step_and_kept_in_the_design() {
    let mut doc = block().doc;
    let off = query(&doc, "export_on_save");
    assert_eq!(off["on"], json!(false));
    assert_eq!(off["written"], json!([]));
    assert_eq!(off["folder"], json!({"in": "beside"}));
    assert!(query(&doc, "document").get("export_on_save").is_none());
    // A design in which nothing was chosen is written as before.
    let before = doc.to_json();
    assert!(!before.contains("export_on_save"), "{before}");

    let depth = query(&doc, "document")["undo_depth"].as_u64().unwrap();
    let set = json!({"cmd": "set_export_on_save",
        "formats": {"3mf": null, "step": {"schema": "ap242", "unit": "in"}},
        "folder": {"in": "design", "path": "exports/v2"}});
    let answer = command(&mut doc, set.clone()).unwrap();
    assert_eq!(answer["changed"], json!(true));
    assert_eq!(answer["written"], json!(["step", "3mf"]));
    assert_eq!(command(&mut doc, set).unwrap()["changed"], json!(false));
    let document = query(&doc, "document");
    assert_eq!(document["undo_depth"].as_u64().unwrap(), depth + 1);
    assert_eq!(document["undo"], json!("Export on Save"));
    assert_eq!(document["export_on_save"], json!(["step", "3mf"]));

    let read = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    assert_eq!(
        query(&read, "export_on_save"),
        query(&doc, "export_on_save")
    );
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    assert_eq!(query(&doc, "export_on_save"), off);
}

#[test]
fn a_setting_no_save_could_write_is_refused() {
    let mut doc = block().doc;
    for (mut set, word) in [
        (json!({"formats": {"obj": {}}}), "obj"),
        (json!({"formats": {"stl": {"path": "/tmp/x.stl"}}}), "path"),
        (json!({"formats": {"stl": {"refinement": "finest"}}}), "stl"),
        (
            json!({"formats": {"3mf": {"plates": "file_per_plate"}}}),
            "one file",
        ),
        (
            json!({"folder": {"in": "design", "path": "../x"}}),
            "inside",
        ),
        (json!({"folder": {"in": "somewhere"}}), "folder"),
    ] {
        set["cmd"] = json!("set_export_on_save");
        let error = command(&mut doc, set.clone()).unwrap_err();
        assert!(error.contains(word), "{set}: {error}");
    }
    assert_eq!(query(&doc, "export_on_save")["on"], json!(false));
}

#[test]
fn only_a_save_that_changes_the_files_writes_them() {
    let dir = unique_temp_dir("export-on-save-7241");
    let file = dir.join("Bracket.mitcad");
    let mut doc = block().doc;
    let mut known = Known::default();
    // Nothing ticked: nothing written.
    let answer = known.save(&mut doc, &file);
    assert_eq!(answer["files"], json!([]));
    assert_eq!(answer["rolled_back"], json!(false));
    assert!(names(&dir).is_empty());

    let mut doc = design();
    let answer = known.save(&mut doc, &file);
    assert_eq!(statuses(&answer), ["written"]);
    assert_eq!(names(&dir), ["Bracket.stl"]);
    // The file File › Export writes of the visible bodies.
    let exported = dir.join("exported.stl");
    command(
        &mut doc,
        json!({"cmd": "export", "path": exported, "visible": true, "refinement": "low"}),
    )
    .unwrap();
    let written = dir.join("Bracket.stl");
    assert_eq!(
        read_stl(&fs::read(&written).unwrap()).len(),
        read_stl(&fs::read(&exported).unwrap()).len()
    );

    // Saved again, and after a change of nothing the file has.
    assert_eq!(statuses(&known.save(&mut doc, &file)), ["unchanged"]);
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "unused", "expression": "5 mm"}),
    )
    .unwrap();
    assert_eq!(statuses(&known.save(&mut doc, &file)), ["unchanged"]);

    // The options, then what is shown.
    command(
        &mut doc,
        json!({"cmd": "set_export_on_save",
               "formats": {"stl": {"refinement": "low", "ascii": true}}}),
    )
    .unwrap();
    assert_eq!(statuses(&known.save(&mut doc, &file)), ["written"]);
    assert!(fs::read(&written).unwrap().starts_with(b"solid"));
    let text = fs::read(&written).unwrap();
    // Nothing shown: said, and the older file stays.
    hide(&mut doc, false);
    let answer = known.save(&mut doc, &file);
    assert_eq!(statuses(&answer), ["failed"]);
    assert_eq!(answer["files"][0]["why"], json!("export"));
    assert_eq!(fs::read(&written).unwrap(), text);
    hide(&mut doc, true);
    assert_eq!(statuses(&known.save(&mut doc, &file)), ["unchanged"]);
    // The file gone, the next save writes it.
    fs::rename(&written, dir.join("moved.stl")).unwrap();
    assert_eq!(statuses(&known.save(&mut doc, &file)), ["written"]);
    remove_temp(&dir);
}

#[test]
fn a_file_of_somebody_else_is_replaced_only_when_the_user_says_so() {
    let dir = unique_temp_dir("export-on-save-7241-foreign");
    let file = dir.join("Bracket.mitcad");
    let target = dir.join("Bracket.stl");
    fs::write(&target, "somebody else's").unwrap();
    let mut doc = design();
    let mut known = Known::default();
    assert_eq!(statuses(&known.save(&mut doc, &file)), ["foreign"]);
    assert_eq!(fs::read(&target).unwrap(), b"somebody else's");
    assert_eq!(names(&dir), ["Bracket.stl"]);

    // Allowed once for this file: replaced now, and later whatever wrote it.
    known.0.insert(
        "stl".to_owned(),
        json!({"path": target, "sha256": "", "signature": "", "replace": true}),
    );
    assert_eq!(statuses(&known.save(&mut doc, &file)), ["written"]);
    // MitCad's own file changed by another program is no longer MitCad's.
    fs::write(&target, "edited since").unwrap();
    command(
        &mut doc,
        json!({"cmd": "set_export_on_save", "formats": {"stl": {"refinement": "high"}}}),
    )
    .unwrap();
    assert_eq!(statuses(&known.save(&mut doc, &file)), ["foreign"]);
    assert_eq!(fs::read(&target).unwrap(), b"edited since");
    // The same file under a design of another name is not this design's.
    let copy = dir.join("Copy.mitcad");
    fs::write(dir.join("Copy.stl"), "another").unwrap();
    assert_eq!(statuses(&known.save(&mut doc, &copy)), ["foreign"]);
    remove_temp(&dir);
}

#[test]
fn a_failed_file_leaves_the_older_one_and_the_next_save_tries_again() {
    let dir = unique_temp_dir("export-on-save-7241-failed");
    let file = dir.join("Bracket.mitcad");
    let target = dir.join("Bracket.stl");
    let mut doc = design();
    let mut known = Known::default();
    known.save(&mut doc, &file);
    let first = fs::read(&target).unwrap();

    // Write-protected: it stays.
    let writable = fs::metadata(&target).unwrap().permissions();
    let mut protected = writable.clone();
    protected.set_readonly(true);
    fs::set_permissions(&target, protected).unwrap();
    command(
        &mut doc,
        json!({"cmd": "set_export_on_save",
               "formats": {"stl": {"refinement": "low", "ascii": true}}}),
    )
    .unwrap();
    let answer = known.save(&mut doc, &file);
    assert_eq!(statuses(&answer), ["failed"]);
    assert_eq!(answer["files"][0]["why"], json!("read_only"));
    assert_eq!(fs::read(&target).unwrap(), first);
    assert_eq!(names(&dir), ["Bracket.stl"]);
    fs::set_permissions(&target, writable).unwrap();
    assert_eq!(statuses(&known.save(&mut doc, &file)), ["written"]);
    assert_ne!(fs::read(&target).unwrap(), first);

    // Half way: a STEP file without its end is never put in place. The mock
    // kernel's is a row of bytes.
    let step = dir.join("Bracket.step");
    fs::write(&step, "the older file").unwrap();
    known.0.insert(
        "step".to_owned(),
        json!({"path": step, "sha256": "", "signature": "", "replace": true}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_export_on_save", "formats": {"step": {}, "stl": {}}}),
    )
    .unwrap();
    doc.kernel().written_file_bytes.set(Some(4096));
    let answer = known.save(&mut doc, &file);
    // One file's failure leaves the other to be written.
    assert_eq!(statuses(&answer), ["failed", "written"]);
    assert_eq!(answer["files"][0]["why"], json!("unfinished"));
    assert_eq!(fs::read(&step).unwrap(), b"the older file");
    assert_eq!(names(&dir), ["Bracket.step", "Bracket.stl"]);

    // A folder of its name.
    let other = dir.join("Other.mitcad");
    fs::create_dir(dir.join("Other.stl")).unwrap();
    command(
        &mut doc,
        json!({"cmd": "set_export_on_save", "formats": {"stl": {}}}),
    )
    .unwrap();
    let answer = known.save(&mut doc, &other);
    assert_eq!(answer["files"][0]["why"], json!("is_folder"));
    remove_temp(&dir);
}

#[test]
fn the_folder_is_the_designs_the_projects_or_this_computers() {
    let dir = unique_temp_dir("export-on-save-7241-folders");
    let home = dir.join("designs");
    fs::create_dir(&home).unwrap();
    let file = home.join("Bracket.mitcad");
    let mut doc = design();
    let mut save = |folder: Value, more: Value| -> Value {
        command(
            &mut doc,
            json!({"cmd": "set_export_on_save", "folder": folder}),
        )
        .unwrap();
        let mut write = json!({"cmd": "write_export_on_save", "design": file});
        for (name, value) in more.as_object().unwrap() {
            write[name] = value.clone();
        }
        command(&mut doc, write).unwrap()["files"][0].clone()
    };
    // Planned first: nothing is made.
    let own = json!({"in": "design", "path": "to print/v2"});
    let planned = save(own.clone(), json!({"plan": true}));
    assert_eq!(planned["status"], json!("planned"));
    assert!(names(&home).is_empty());
    let written = save(own, json!({}));
    assert_eq!(written["path"], planned["path"]);
    assert!(home.join("to print/v2/Bracket.stl").is_file());

    let project = json!({"in": "project", "path": "shop"});
    assert_eq!(save(project.clone(), json!({}))["why"], json!("no_project"));
    save(project, json!({"project": dir}));
    assert!(dir.join("shop/Bracket.stl").is_file());

    // A folder of the computer: none here until this user chose one.
    let computer = json!({"in": "computer"});
    assert_eq!(
        save(computer.clone(), json!({}))["why"],
        json!("folder_not_chosen")
    );
    let chosen = dir.join("chosen here");
    assert_eq!(
        save(computer.clone(), json!({"folder": chosen}))["why"],
        json!("folder_missing")
    );
    assert!(!chosen.exists());
    fs::create_dir(&chosen).unwrap();
    assert_eq!(
        save(computer, json!({"folder": chosen}))["status"],
        json!("written")
    );
    assert_eq!(names(&chosen), ["Bracket.stl"]);
    remove_temp(&dir);
}

#[test]
fn a_design_file_that_names_a_folder_outside_its_own_writes_nothing_there() {
    let dir = unique_temp_dir("export-on-save-7241-elsewhere");
    let home = dir.join("downloads");
    fs::create_dir(&home).unwrap();
    // Not one the command takes: written into the file by hand.
    let mut doc = design();
    command(
        &mut doc,
        json!({"cmd": "set_export_on_save", "folder": {"in": "design", "path": "MARK"}}),
    )
    .unwrap();
    let text = doc.to_json();
    assert_eq!(text.matches("MARK").count(), 1);
    for path in ["../stolen", "..", "a/../../stolen"] {
        let mut read =
            Document::from_json(&text.replace("MARK", path), MockKernel::default()).unwrap();
        let answer = command(
            &mut read,
            json!({"cmd": "write_export_on_save", "design": home.join("Bracket.mitcad"),
                   "replace": true}),
        )
        .unwrap();
        assert_eq!(answer["files"][0]["why"], json!("folder_outside"), "{path}");
    }
    assert_eq!(names(&dir), ["downloads"]);
    assert!(names(&home).is_empty());
    remove_temp(&dir);
}

#[test]
fn a_rolled_back_design_writes_what_it_shows_and_says_so() {
    let dir = unique_temp_dir("export-on-save-7241-marker");
    let file = dir.join("Bracket.mitcad");
    let mut doc = design();
    let mut known = Known::default();
    assert_eq!(known.save(&mut doc, &file)["rolled_back"], json!(false));
    doc.add_base_feature(BaseInput::new(vec![ImportBody {
        name: Some("Later".to_owned()),
        color: None,
        shape: MockShape::imported("part", 6),
        face_colors: Vec::new(),
    }]))
    .unwrap();
    let whole = known.save(&mut doc, &file);
    assert_eq!(whole["files"][0]["bodies"], json!(2));
    let marker = query(&doc, "document")["marker"].as_u64().unwrap();
    command(
        &mut doc,
        json!({"cmd": "set_marker", "position": marker - 1}),
    )
    .unwrap();
    let answer = known.save(&mut doc, &file);
    assert_eq!(answer["rolled_back"], json!(true));
    assert_eq!(statuses(&answer), ["written"]);
    assert_eq!(answer["files"][0]["bodies"], json!(1));
    remove_temp(&dir);
}

/// The application's run for a save, `written` as it is known then.
fn prepared(
    doc: &Document<MockKernel>,
    file: &Path,
    written: &Value,
) -> mitcad_model_api::ExportOnSaveRun<MockKernel> {
    prepare_export_on_save(
        doc,
        &json!({"design": file, "written": written}).to_string(),
        None,
    )
    .unwrap()
}

#[test]
fn a_run_writes_the_saved_state_whatever_is_edited_meanwhile() {
    let dir = unique_temp_dir("export-on-save-7241-run");
    let file = dir.join("Bracket.mitcad");
    let mut doc = design();
    let mut run = prepared(&doc, &file, &json!({}));
    assert!(!run.is_settled());
    // Edited before the files are written: what was saved is written.
    hide(&mut doc, false);
    let answer = run.run(&|| false);
    assert_eq!(statuses(&answer), ["written"]);
    assert_eq!(answer["files"][0]["bodies"], json!(1));

    // Saved again before that run ended: the state then, once the run's
    // file is known as this design's.
    hide(&mut doc, true);
    command(
        &mut doc,
        json!({"cmd": "set_export_on_save", "formats": {"stl": {"ascii": true}}}),
    )
    .unwrap();
    let mut next = prepared(&doc, &file, &json!({}));
    let mut known = Known::default();
    known.note(&answer);
    next.know(&json!(known.0).to_string()).unwrap();
    assert!(!next.is_settled());
    let answer = next.run(&|| false);
    assert_eq!(statuses(&answer), ["written"]);
    known.note(&answer);

    // Nothing changed since: settled, without a copy of the design.
    assert!(prepared(&doc, &file, &json!(known.0)).is_settled());
    remove_temp(&dir);
}

#[test]
fn a_run_given_up_leaves_the_older_file() {
    let dir = unique_temp_dir("export-on-save-7241-stopped");
    let file = dir.join("Bracket.mitcad");
    let target = dir.join("Bracket.stl");
    fs::write(&target, "older").unwrap();
    let doc = design();
    let mut run = prepared(&doc, &file, &json!({}));
    // The user is asked about the file that is there, and lets it go.
    assert_eq!(statuses(&run.run(&|| false)), ["foreign"]);
    run.replace();
    assert_eq!(statuses(&run.run(&|| true)), ["stopped"]);
    assert_eq!(fs::read(&target).unwrap(), b"older");
    assert_eq!(names(&dir), ["Bracket.stl"]);

    let mut run = prepared(&doc, &file, &json!({}));
    run.run(&|| false);
    run.replace();
    assert_eq!(statuses(&run.run(&|| false)), ["written"]);
    assert_ne!(fs::read(&target).unwrap(), b"older");
    remove_temp(&dir);
}

/// What a file is told to be made of: the shown bodies, and for a slicer's
/// file also the print settings and the bodies that are hidden (a print
/// plate prints those it holds).
#[test]
fn a_slicers_file_follows_values_print_settings_and_hidden_bodies() {
    let mut doc = design();
    let height = doc
        .parameters()
        .iter()
        .find(|p| p.value() == 20.0)
        .unwrap()
        .name()
        .to_owned();
    let signatures = |doc: &Document<MockKernel>| {
        (
            doc.export_signature(None, false),
            doc.export_signature(None, true),
        )
    };
    let set_height = |doc: &mut Document<MockKernel>, value: f64| {
        command(
            doc,
            json!({"cmd": "set_parameter", "name": height, "value": value}),
        )
        .unwrap();
    };
    let first = signatures(&doc);
    assert_eq!(signatures(&read_again(&doc)), first);

    // A value of a feature: the body is another one.
    set_height(&mut doc, 25.0);
    let higher = signatures(&doc);
    assert_ne!(higher.0, first.0);
    assert_ne!(higher.1, first.1);

    // A print setting of the body is in a slicer's file alone.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "F2.b0", "set": "Print Process",
               "key": "perimeters", "value": 5}),
    )
    .unwrap();
    let walls = signatures(&doc);
    assert_eq!(walls.0, higher.0);
    assert_ne!(walls.1, higher.1);
    // Another property is in none.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "F2.b0", "set": "Workshop",
               "key": "Shelf", "value": "A3"}),
    )
    .unwrap();
    assert_eq!(signatures(&doc), walls);

    // A hidden body is in no file of the shown ones, but may be on a plate.
    hide(&mut doc, false);
    let hidden = signatures(&doc);
    set_height(&mut doc, 30.0);
    let changed = signatures(&doc);
    assert_eq!(changed.0, hidden.0);
    assert_ne!(changed.1, hidden.1);
}

/// The design read again has the same files, also when a parameter made
/// before others is gone: their ids are other ones then.
#[test]
fn a_design_read_again_has_the_same_files() {
    let mut block = block();
    command(
        &mut block.doc,
        json!({"cmd": "add_parameter", "name": "unused", "expression": "5 mm"}),
    )
    .unwrap();
    block.join_boss();
    command(
        &mut block.doc,
        json!({"cmd": "delete_parameter", "name": "unused"}),
    )
    .unwrap();
    let read = read_again(&block.doc);
    assert_eq!(read.bodies().len(), 1);
    for print in [false, true] {
        assert_eq!(
            read.export_signature(None, print),
            block.doc.export_signature(None, print)
        );
    }
}

#[test]
fn a_folder_a_stopped_program_left_is_used_up() {
    let dir = unique_temp_dir("export-on-save-7241-left");
    let file = dir.join("Bracket.mitcad");
    let mut doc = design();
    let mut known = Known::default();
    let hash = mitcad_model::file::Sha256::of(b"Bracket.stl").to_string();
    let left: PathBuf = dir.join(format!(".mitcad-export-{}", &hash[..12]));
    fs::create_dir(&left).unwrap();
    fs::write(left.join("Bracket.stl"), "half").unwrap();
    assert_eq!(statuses(&known.save(&mut doc, &file)), ["written"]);
    assert_eq!(names(&dir), ["Bracket.stl"]);
    remove_temp(&dir);
}
