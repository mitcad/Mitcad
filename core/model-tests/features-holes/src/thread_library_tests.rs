// SPDX-License-Identifier: MIT
//! Thread libraries of one's own (mitcad#4520, GitHub mitcad/Mitcad#1548)
//! through the JSON api, with the mock kernel and This project's folder of
//! thread lists: a library size chosen without Custom becomes a named
//! custom thread with its origin, rebuilds without the library, is detached
//! by a change of its size, takes a newer version only on request (all or
//! none), refuses conflicting sizes, and the Thread Library window's
//! operations, import and export follow the ticket's rules.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was not refused: {result}"),
        Err(error) => error.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A project folder of its own; its thread lists are in
/// `print-library/threads`.
fn project(name: &str) -> (PathBuf, PathBuf) {
    let project = mitcad_model::testing::unique_temp_path(name);
    let threads = project.join("print-library").join("threads");
    std::fs::create_dir_all(&threads).unwrap();
    (project, threads)
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn list(name: &str, sizes: Vec<Value>) -> Value {
    json!({"format": "mitcad-thread-list", "schema": 1, "name": name, "sizes": sizes})
}

fn write(folder: &Path, file: &str, value: &Value) -> PathBuf {
    let path = folder.join(file);
    std::fs::write(&path, value.to_string()).unwrap();
    path
}

/// The RMS objective thread, 0.8 in and 36 threads per inch, Whitworth:
/// no built-in size has it.
fn rms(version: u32, tpi: f64) -> Value {
    json!({"id": "rms-08", "version": version, "basis": "whitworth",
           "designation": "RMS 0.8 in - 36", "major": {"in": 0.8}, "pitch": {"tpi": tpi}})
}

/// A rod of 20.32 mm (0.8 in) 9 long (Sketch1 F1, Extrude1 F2).
fn rod() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 20.32}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": "r{c1}"}],
               "extent": {"type": "distance", "distance": 9}, "operation": "new_body"}}),
    );
    doc
}

/// Thread1 (F3) on the rod, choosing a library size.
fn thread_choosing(choice: Value, fields: Value) -> Value {
    let mut def = json!({"type": "thread", "faces": [{"body": "F2.b0", "face": "F2:side(c1)"}],
                         "thread": {"standard": "iso_metric", "designation": "M20x1.5"},
                         "custom": {"library_size": choice}, "modeled": true});
    for (key, value) in fields.as_object().unwrap() {
        def[key] = value.clone();
    }
    json!({"cmd": "add_feature", "def": def})
}

fn saved_def(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "feature", "uid": uid}))["def"].clone()
}

fn library(doc: &Document<MockKernel>, project: &Path) -> Value {
    query(
        doc,
        json!({"query": "thread_library", "project": text(project)}),
    )
}

fn offered(doc: &Document<MockKernel>, project: &Path) -> Vec<Value> {
    let sizes = query(
        doc,
        json!({"query": "thread_sizes", "library": true, "project": text(project)}),
    );
    sizes["library"]["sizes"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// The pitch Thread1 (F3) is built with: the saved definition holds its
/// values as parameters.
fn built_pitch(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "threads"}))[0]["pitch"].clone()
}

fn assert_near(value: &Value, wanted: f64) {
    let got = value.as_f64().unwrap_or(f64::NAN);
    assert!((got - wanted).abs() < 1e-9, "{got}, wanted {wanted}");
}

#[test]
fn a_whitworth_library_size_is_chosen_without_custom_and_rebuilds_without_the_library() {
    let (project, threads) = project("thread-lib-choose");
    let file = write(
        &threads,
        "microscope.json",
        &list("Microscope", vec![rms(1, 36.0)]),
    );
    let mut doc = rod();
    // Offered with its place, list, identity and values; the panel and the
    // query agree with the saved definition.
    let sizes = offered(&doc, &project);
    assert_eq!(sizes.len(), 1, "{sizes:?}");
    let size = &sizes[0];
    assert_eq!(size["library"], "project");
    assert_eq!(size["list"], "Microscope");
    assert_eq!(size["id"], "rms-08");
    assert_eq!(size["version"], 1);
    assert_eq!(size["basis"], "whitworth");
    assert_eq!(size["major"], json!({"in": 0.8}));
    assert_eq!(size["pitch"], json!({"tpi": 36.0}));
    assert_eq!(size["choosable"], true);
    command(
        &mut doc,
        thread_choosing(
            json!({"library": "project", "id": "rms-08", "project": text(&project)}),
            json!({}),
        ),
    );
    assert_eq!(doc.status(FeatureUid(3)), Some(&FeatureStatus::Ok));
    let def = saved_def(&doc, "F3");
    assert_eq!(def["thread"]["standard"], "custom");
    let custom = &def["custom"];
    assert_eq!(custom["basis"], "whitworth");
    assert_eq!(custom["designation"], "RMS 0.8 in - 36");
    assert_eq!(
        custom["origin"],
        json!({"library": "project", "id": "rms-08", "version": 1})
    );
    let threads_now = query(&doc, json!({"query": "threads"}));
    assert_eq!(threads_now[0]["designation"], "RMS 0.8 in - 36");
    assert_near(&threads_now[0]["pitch"], size["pitch_mm"].as_f64().unwrap());
    assert_near(&threads_now[0]["major_diameter"], 20.32);
    // Without the library (the list emptied) the design opens and builds
    // the same, its designation and origin as saved.
    std::fs::write(&file, list("Microscope", vec![]).to_string()).unwrap();
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(opened.status(FeatureUid(3)), Some(&FeatureStatus::Ok));
    assert_eq!(saved_def(&opened, "F3"), def);
    assert_eq!(query(&opened, json!({"query": "threads"})), threads_now);
}

#[test]
fn a_designation_only_names_a_library_size() {
    // A library size designated M10x1 at a pitch of 0.5: the built-in
    // M10x1 changes nothing of it.
    let (project, threads) = project("thread-lib-name");
    let size = json!({"id": "m10-fine", "version": 1, "basis": "iso_metric",
                      "designation": "M20x1.5", "major": {"mm": 20.32}, "pitch": {"mm": 0.5}});
    write(&threads, "fine.json", &list("Fine", vec![size]));
    let mut doc = rod();
    command(
        &mut doc,
        thread_choosing(
            json!({"designation": "M20x1.5", "project": text(&project)}),
            json!({}),
        ),
    );
    let def = saved_def(&doc, "F3");
    assert_near(&built_pitch(&doc), 0.5);
    assert_eq!(def["custom"]["origin"]["id"], "m10-fine");
}

#[test]
fn choosing_by_designation_needs_exactly_one_size_after_the_basis() {
    let (project, threads) = project("thread-lib-candidates");
    let mut unified = rms(1, 36.0);
    unified["id"] = json!("un-08");
    unified["basis"] = json!("unified");
    write(
        &threads,
        "a.json",
        &list("Whitworth sizes", vec![rms(1, 36.0)]),
    );
    write(&threads, "b.json", &list("Unified sizes", vec![unified]));
    let mut doc = rod();
    let by_name = |basis: Option<&str>| {
        let mut choice = json!({"designation": "RMS 0.8 in - 36", "project": text(&project)});
        if let Some(basis) = basis {
            choice["basis"] = json!(basis);
        }
        thread_choosing(choice, json!({}))
    };
    let error = refused(&mut doc, by_name(None));
    assert!(error.contains("2 library thread sizes"), "{error}");
    assert!(error.contains("list “Whitworth sizes”"), "{error}");
    assert!(error.contains("list “Unified sizes”"), "{error}");
    command(&mut doc, by_name(Some("unified")));
    assert_eq!(saved_def(&doc, "F3")["custom"]["origin"]["id"], "un-08");
    // Two of one basis: refused even with the basis.
    let mut second = rms(1, 36.0);
    second["id"] = json!("rms-other");
    write(&threads, "c.json", &list("More", vec![second]));
    let mut doc = rod();
    let error = refused(&mut doc, by_name(Some("whitworth")));
    assert!(error.contains("2 library thread sizes"), "{error}");
    // The panel's Thread Type stays as the command gave it otherwise.
    assert!(doc.feature(FeatureUid(3)).is_none());
}

#[test]
fn a_change_of_the_size_detaches_it_and_other_options_do_not() {
    let (project, threads) = project("thread-lib-detach");
    write(&threads, "m.json", &list("Microscope", vec![rms(1, 36.0)]));
    let mut doc = rod();
    command(
        &mut doc,
        thread_choosing(
            json!({"library": "project", "id": "rms-08", "project": text(&project)}),
            json!({}),
        ),
    );
    let def = saved_def(&doc, "F3");
    let origin = def["custom"]["origin"].clone();
    let edit = |change: &dyn Fn(&mut Value)| {
        let mut def = def.clone();
        change(&mut def);
        json!({"cmd": "edit_feature", "uid": "F3", "def": def})
    };
    // The hand, a class and the same major diameter in inches: kept.
    command(
        &mut doc,
        edit(&|d| d["thread"]["right_handed"] = json!(false)),
    );
    assert_eq!(saved_def(&doc, "F3")["custom"]["origin"], origin);
    command(&mut doc, edit(&|d| d["thread"]["class"] = json!("A")));
    assert_eq!(saved_def(&doc, "F3")["custom"]["origin"], origin);
    command(&mut doc, edit(&|d| d["custom"]["major"] = json!("0.8 in")));
    assert_eq!(saved_def(&doc, "F3")["custom"]["origin"], origin);
    // An edit that does not name the origin keeps it.
    command(
        &mut doc,
        edit(&|d| {
            d["custom"].as_object_mut().unwrap().remove("origin");
        }),
    );
    assert_eq!(saved_def(&doc, "F3")["custom"]["origin"], origin);
    // The pitch changed: detached, and undo brings the origin back.
    command(&mut doc, edit(&|d| d["custom"]["pitch"] = json!(0.75)));
    assert!(saved_def(&doc, "F3")["custom"].get("origin").is_none());
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(saved_def(&doc, "F3")["custom"]["origin"], origin);
    // So does a new designation.
    command(
        &mut doc,
        edit(&|d| d["custom"]["designation"] = json!("RMS")),
    );
    assert!(saved_def(&doc, "F3")["custom"].get("origin").is_none());
}

#[test]
fn a_newer_version_changes_nothing_until_taken_and_keep_these_is_remembered() {
    let (project, threads) = project("thread-lib-update");
    write(&threads, "m.json", &list("Microscope", vec![rms(1, 36.0)]));
    let mut doc = rod();
    command(
        &mut doc,
        thread_choosing(
            json!({"library": "project", "id": "rms-08", "project": text(&project)}),
            json!({}),
        ),
    );
    let before = saved_def(&doc, "F3");
    // Version 2, other values: the design does not change.
    write(&threads, "m.json", &list("Microscope", vec![rms(2, 40.0)]));
    assert_eq!(saved_def(&doc, "F3"), before);
    let updates = library(&doc, &project)["updates"].clone();
    assert_eq!(updates.as_array().map(Vec::len), Some(1), "{updates}");
    assert_eq!(updates[0]["from_version"], 1);
    assert_eq!(updates[0]["size"]["version"], 2);
    // Keep these: no longer offered.
    command(
        &mut doc,
        json!({"cmd": "thread_library.keep", "project": text(&project)}),
    );
    assert_eq!(library(&doc, &project)["updates"], json!([]));
    assert_eq!(saved_def(&doc, "F3")["custom"]["origin"]["declined"], 2);
    // Version 3: offered again, and taken on request; only the size's
    // fields change.
    write(&threads, "m.json", &list("Microscope", vec![rms(3, 40.0)]));
    let kept = saved_def(&doc, "F3");
    command(
        &mut doc,
        json!({"cmd": "thread_library.update", "features": ["F3"], "project": text(&project)}),
    );
    let after = saved_def(&doc, "F3");
    assert_near(&built_pitch(&doc), 25.4 / 40.0);
    assert_eq!(
        after["custom"]["origin"],
        json!({"library": "project", "id": "rms-08", "version": 3})
    );
    assert_eq!(after["modeled"], before["modeled"]);
    // One undo step.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(saved_def(&doc, "F3"), kept);
    assert_near(&built_pitch(&doc), 25.4 / 36.0);
}

#[test]
fn an_update_that_would_fail_for_one_use_changes_none() {
    let (project, threads) = project("thread-lib-update-all");
    let mut unified = rms(1, 36.0);
    unified["basis"] = json!("unified");
    write(&threads, "m.json", &list("Sizes", vec![unified.clone()]));
    let mut doc = rod();
    let choice = json!({"library": "project", "id": "rms-08", "project": text(&project)});
    command(&mut doc, thread_choosing(choice.clone(), json!({})));
    // Hole1 (F4), a tapped hole of the same size with a Unified class.
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "hole",
               "placement": {"type": "plane", "plane": "xy", "points": [[0, 0, 0]]},
               "diameter": 5, "flip": true, "extent": {"type": "distance", "depth": 5},
               "thread": {"standard": "unified", "class": "2B",
                          "custom": {"library_size": choice}}}}),
    );
    let hole = saved_def(&doc, "F4");
    assert_eq!(hole["thread"]["custom"]["origin"]["id"], "rms-08");
    // Version 2 on the ISO metric basis: the hole's class 2B does not fit
    // it, so neither use is updated.
    let mut metric = unified;
    metric["version"] = json!(2);
    metric["basis"] = json!("iso_metric");
    write(&threads, "m.json", &list("Sizes", vec![metric]));
    let thread = saved_def(&doc, "F3");
    let error = refused(
        &mut doc,
        json!({"cmd": "thread_library.update", "project": text(&project)}),
    );
    assert!(!error.is_empty());
    assert_eq!(saved_def(&doc, "F3"), thread);
    assert_eq!(saved_def(&doc, "F4"), hole);
}

#[test]
fn a_conflicting_size_cannot_be_chosen_or_taken_and_no_feature_changes() {
    let (project, threads) = project("thread-lib-conflict");
    let file = write(&threads, "m.json", &list("Microscope", vec![rms(1, 36.0)]));
    let mut doc = rod();
    let choice = json!({"library": "project", "id": "rms-08", "project": text(&project)});
    command(&mut doc, thread_choosing(choice.clone(), json!({})));
    let saved = saved_def(&doc, "F3");
    // The same id and version with other values (a hand edit).
    std::fs::write(&file, list("Microscope", vec![rms(1, 40.0)]).to_string()).unwrap();
    let sizes = offered(&doc, &project);
    assert_eq!(sizes[0]["choosable"], false);
    assert!(sizes[0]["conflict"].is_string(), "{sizes:?}");
    let mut other = rod();
    let error = refused(&mut other, thread_choosing(choice, json!({})));
    assert!(error.contains("conflicting"), "{error}");
    assert_eq!(library(&doc, &project)["updates"], json!([]));
    assert_eq!(saved_def(&doc, "F3"), saved);
    // Corrected by a new version: an update is offered.
    std::fs::write(&file, list("Microscope", vec![rms(2, 40.0)]).to_string()).unwrap();
    assert_eq!(
        library(&doc, &project)["updates"].as_array().map(Vec::len),
        Some(1)
    );
}

#[test]
fn the_library_windows_operations_raise_versions_only_for_content() {
    let (project, threads) = project("thread-lib-edit");
    let mut doc = rod();
    let p = text(&project);
    command(
        &mut doc,
        json!({"cmd": "thread_library.new_list", "library": "project", "name": "DIN 13-3", "project": p}),
    );
    let made = command(
        &mut doc,
        json!({"cmd": "thread_library.new_size", "library": "project", "list": "DIN 13-3",
               "size": {"basis": "iso_metric", "designation": "M10x0.5",
                        "major": {"mm": 10}, "pitch": {"mm": 0.5}}, "project": p}),
    );
    let id = made["id"].as_str().unwrap().to_owned();
    assert_eq!(made["version"], 1);
    let stamp = |doc: &Document<MockKernel>| {
        library(doc, &project)["places"][1]["lists"][0]["stamp"].clone()
    };
    // The same values: no change, no new version.
    let shown = stamp(&doc);
    let same = command(
        &mut doc,
        json!({"cmd": "thread_library.edit_size", "library": "project", "id": id,
               "size": {"major": {"mm": 10.0}}, "stamp": shown, "project": p}),
    );
    assert_eq!(same["version"], 1);
    // A new pitch: version 2, once.
    let edited = command(
        &mut doc,
        json!({"cmd": "thread_library.edit_size", "library": "project", "id": id,
               "size": {"pitch": {"mm": 0.75}, "designation": "M10x0.75"}, "project": p}),
    );
    assert_eq!(edited["version"], 2);
    // A rename changes no version; the file stays.
    let renamed = command(
        &mut doc,
        json!({"cmd": "thread_library.rename_list", "library": "project", "list": "DIN 13-3",
               "name": "Fine", "project": p}),
    );
    assert_eq!(renamed["file"], edited["file"]);
    let lists = &library(&doc, &project)["places"][1]["lists"];
    assert_eq!(lists[0]["name"], "Fine");
    assert_eq!(lists[0]["sizes"][0]["version"], 2);
    // A file changed outside MitCad since it was shown is not overwritten.
    let old_stamp = stamp(&doc);
    let path = PathBuf::from(edited["file"].as_str().unwrap());
    let mut hand = std::fs::read_to_string(&path).unwrap();
    hand.push('\n');
    std::fs::write(&path, &hand).unwrap();
    let error = refused(
        &mut doc,
        json!({"cmd": "thread_library.delete_size", "library": "project", "id": id,
               "stamp": old_stamp, "project": p}),
    );
    assert!(error.contains("changed outside MitCad"), "{error}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), hand);
    // Duplicate: a built-in M10x1 can, an NPT size and Tr10x4(P2) cannot.
    command(
        &mut doc,
        json!({"cmd": "thread_library.duplicate_size",
               "from": {"standard": "iso_metric", "designation": "M10x1"},
               "library": "project", "list": "Fine", "project": p}),
    );
    for (standard, designation) in [("npt", "1/2 - 14 NPT"), ("trapezoidal", "Tr10x4(P2)")] {
        refused(
            &mut doc,
            json!({"cmd": "thread_library.duplicate_size",
                   "from": {"standard": standard, "designation": designation},
                   "library": "project", "list": "Fine", "project": p}),
        );
    }
    let sizes = &library(&doc, &project)["places"][1]["lists"][0]["sizes"];
    assert_eq!(sizes.as_array().map(Vec::len), Some(2));
    assert_eq!(sizes[1]["designation"], "M10x1");
    assert!(threads.join("din-13-3.json").exists());
}

#[test]
fn a_moved_list_keeps_ids_versions_and_values_and_matches_the_design() {
    let (source_project, source_threads) = project("thread-lib-move-from");
    let file = write(
        &source_threads,
        "m.json",
        &list("Microscope", vec![rms(2, 36.0)]),
    );
    let mut doc = rod();
    command(
        &mut doc,
        thread_choosing(
            json!({"library": "project", "id": "rms-08", "project": text(&source_project)}),
            json!({}),
        ),
    );
    // Exported as stored, imported into another place without clashes.
    let export = source_project.join("exported.json");
    command(
        &mut doc,
        json!({"cmd": "thread_library.export_list", "library": "project", "list": "Microscope",
               "path": text(&export), "project": text(&source_project)}),
    );
    assert_eq!(
        std::fs::read(&export).unwrap(),
        std::fs::read(&file).unwrap()
    );
    let (target, target_threads) = project("thread-lib-move-to");
    let plan = command(
        &mut doc,
        json!({"cmd": "thread_library.import_list", "library": "project",
               "path": text(&export), "project": text(&target)}),
    );
    assert_eq!(plan["added"], json!(["rms-08"]));
    assert_eq!(plan["list"], "Microscope");
    let sizes = offered(&doc, &target);
    assert_eq!(
        (sizes[0]["id"].clone(), sizes[0]["version"].clone()),
        (json!("rms-08"), json!(2))
    );
    assert_eq!(sizes[0]["choosable"], true);
    // The design's copy matches: current, no update, no conflict; a
    // renamed list and file change none of this.
    let after = library(&doc, &target);
    assert_eq!(after["updates"], json!([]));
    let moved = target_threads.join("microscope.json");
    std::fs::rename(&moved, target_threads.join("renamed.json")).unwrap();
    command(
        &mut doc,
        json!({"cmd": "thread_library.rename_list", "library": "project", "list": "Microscope",
               "name": "Objectives", "project": text(&target)}),
    );
    assert_eq!(library(&doc, &target)["updates"], json!([]));
    assert_eq!(offered(&doc, &target)[0]["choosable"], true);
    // Importing the same file again changes nothing.
    let again = command(
        &mut doc,
        json!({"cmd": "thread_library.import_list", "library": "project",
               "path": text(&export), "project": text(&target)}),
    );
    assert_eq!(again["files"], json!([]));
    assert_eq!(again["matched"], json!(["rms-08"]));
}

#[test]
fn import_clashes_and_replace_after_a_restored_library() {
    let (project, threads) = project("thread-lib-replace");
    let source = project.join("v3.json");
    let mut doc = rod();
    // The design holds v4.
    write(&threads, "m.json", &list("Microscope", vec![rms(4, 36.0)]));
    command(
        &mut doc,
        thread_choosing(
            json!({"library": "project", "id": "rms-08", "project": text(&project)}),
            json!({}),
        ),
    );
    // The place restored to v2 with other values; the file has v3 with yet
    // others.
    write(&threads, "m.json", &list("Microscope", vec![rms(2, 40.0)]));
    std::fs::write(&source, list("Microscope", vec![rms(3, 32.0)]).to_string()).unwrap();
    let p = text(&project);
    let import = |choice: Option<&str>| {
        let mut command = json!({"cmd": "thread_library.import_list", "library": "project",
                                 "path": text(&source), "project": p});
        if let Some(choice) = choice {
            command["clashes"] = json!(choice);
        }
        command
    };
    // No choice: nothing, the clash named.
    let error = refused(&mut doc, import(None));
    assert!(
        error.contains("Keep existing, Replace or Keep both"),
        "{error}"
    );
    let check = query(
        &doc,
        json!({"query": "thread_library_import", "library": "project", "path": text(&source),
               "project": p}),
    );
    assert_eq!(check["clashes"], json!(["rms-08"]));
    // Keep existing: nothing written.
    let kept = command(&mut doc, import(Some("keep_existing")));
    assert_eq!(kept["files"], json!([]));
    // Replace: v5, the design keeps v4.
    let design = saved_def(&doc, "F3");
    let replaced = command(&mut doc, import(Some("replace")));
    assert_eq!(
        replaced["replaced"],
        json!([{"id": "rms-08", "version": 5}])
    );
    let sizes = offered(&doc, &project);
    assert_eq!(sizes[0]["version"], 5);
    assert_eq!(sizes[0]["pitch"], json!({"tpi": 32.0}));
    assert_eq!(saved_def(&doc, "F3"), design);
    // Undo writes the place back.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(offered(&doc, &project)[0]["version"], 2);
    // Keep both: a new list `Microscope (2)` with the file's size under a
    // new id.
    let both = command(&mut doc, import(Some("keep_both")));
    assert_eq!(both["list"], "Microscope (2)");
    assert_ne!(both["added"][0], "rms-08");
}

#[test]
fn a_list_copied_by_hand_loads_and_invalid_lists_are_reported() {
    let (project, threads) = project("thread-lib-refresh");
    let doc = rod();
    assert!(offered(&doc, &project).is_empty());
    write(&threads, "hand.json", &list("By hand", vec![rms(1, 36.0)]));
    let mut bad = list("Broken", vec![rms(1, 36.0)]);
    bad["sizes"][0]["id"] = json!("other");
    bad["sizes"][0]["major"] = json!({"mm": 10, "in": 0.4});
    write(&threads, "broken.json", &bad);
    let answer = query(
        &doc,
        json!({"query": "thread_sizes", "library": true, "project": text(&project)}),
    );
    let sizes = answer["library"]["sizes"].as_array().unwrap();
    assert_eq!(sizes.len(), 1);
    assert_eq!(sizes[0]["list"], "By hand");
    let problems = answer["library"]["problems"].as_array().unwrap();
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0]["record"], "size 1 (RMS 0.8 in - 36)");
    assert!(
        problems[0]["file"]
            .as_str()
            .unwrap()
            .ends_with("broken.json")
    );
    // The built-in sizes are as they were.
    assert_eq!(
        answer["standards"],
        query(&doc, json!({"query": "thread_sizes"}))["standards"]
    );
}

#[test]
fn undercuts_and_chamfers_follow_the_saved_values_by_todays_rules() {
    // An undercut takes its row by the pitch: 0.5 has one, a pitch of 36
    // threads per inch has none.
    let doc = rod();
    let undercut = |pitch: f64| {
        doc.query(
            &json!({"query": "thread_undercut", "standard": "custom", "basis": "whitworth",
                    "major": 20.32, "pitch": pitch})
            .to_string(),
        )
    };
    assert!(undercut(0.5).is_ok());
    assert!(undercut(25.4 / 36.0).is_err());
    let chamfer = query(
        &doc,
        json!({"query": "thread_chamfer", "standard": "custom", "basis": "whitworth",
               "major": 20.32, "pitch": 25.4 / 36.0}),
    );
    assert!(chamfer.is_object());
}

#[test]
fn save_as_size_keeps_a_custom_threads_size_and_changes_no_feature() {
    let (project, _) = project("thread-lib-save");
    let p = text(&project);
    let mut doc = rod();
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "thread",
               "faces": [{"body": "F2.b0", "face": "F2:side(c1)"}],
               "thread": {"standard": "custom", "class": "A"},
               "custom": {"major": "0.8 in", "pitch": "25.4 mm / 36", "basis": "whitworth"}}}),
    );
    let before = saved_def(&doc, "F3");
    // No designation: one is asked for first.
    let error = refused(
        &mut doc,
        json!({"cmd": "thread_library.save_size", "feature": "F3", "library": "project",
               "list": "Microscope", "project": p}),
    );
    assert!(error.contains("designation"), "{error}");
    command(
        &mut doc,
        json!({"cmd": "thread_library.save_size", "feature": "F3", "library": "project",
               "list": "Microscope", "designation": "RMS 0.8 in - 36", "project": p}),
    );
    // The evaluated values, its basis and the designation; inches and
    // threads per inch on the Whitworth basis; no class; the feature as it
    // was.
    let sizes = offered(&doc, &project);
    assert_eq!(sizes.len(), 1);
    assert_eq!(sizes[0]["basis"], "whitworth");
    assert_eq!(sizes[0]["designation"], "RMS 0.8 in - 36");
    assert_eq!(sizes[0]["major"], json!({"in": 0.8}));
    assert_eq!(sizes[0]["pitch"], json!({"tpi": 36.0}));
    assert_eq!(saved_def(&doc, "F3"), before);
    // From a panel's values: mm on the ISO metric basis.
    command(
        &mut doc,
        json!({"cmd": "thread_library.save_size", "major": 10, "pitch": 0.5,
               "library": "project", "list": "Microscope", "designation": "M10x0.5",
               "project": p}),
    );
    let sizes = offered(&doc, &project);
    assert_eq!(sizes[1]["major"], json!({"mm": 10.0}));
    assert_eq!(sizes[1]["basis"], "iso_metric");
}

/// What the mock kernel was last asked for whose text starts with `kind`.
fn last_spec(doc: &Document<MockKernel>, kind: &str) -> String {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|s| s.starts_with(kind))
        .cloned()
        .unwrap_or_default()
}

#[test]
fn a_tapped_hole_of_a_library_size_is_bored_at_its_basic_minor_diameter() {
    // mitcad#4647, item 4: the Hole panel fills Diameter with a tap drill
    // for a tapered pipe thread only. A straight thread's bore, a library
    // size's too, is its basis's basic minor diameter, whatever the
    // definition's diameter: nothing to fill in.
    let (project, threads) = project("thread-lib-tapped-hole");
    let size = json!({"id": "shop-m10x0-6", "version": 1, "basis": "iso_metric",
                      "designation": "M10x0.6 shop", "major": {"mm": 10}, "pitch": {"mm": 0.6}});
    write(&threads, "shop.json", &list("Shop", vec![size]));
    let mut doc = rod();
    // Hole1 (F3) along the rod's axis, its Diameter left at 5 mm.
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "hole",
               "placement": {"type": "plane", "plane": "xy", "points": [[0, 0, 0]]},
               "diameter": 5, "flip": true, "extent": {"type": "distance", "depth": 5},
               "thread": {"standard": "iso_metric", "class": "6H",
                          "custom": {"library_size": {"library": "project", "id": "shop-m10x0-6",
                                                      "project": text(&project)}}}}}),
    );
    assert_eq!(doc.status(FeatureUid(3)), Some(&FeatureStatus::Ok));
    let hole = saved_def(&doc, "F3");
    assert_eq!(hole["thread"]["standard"], "custom", "{hole}");
    assert_eq!(hole["thread"]["class"], "6H", "{hole}");
    assert_eq!(
        hole["thread"]["custom"]["designation"], "M10x0.6 shop",
        "{hole}"
    );
    assert_eq!(
        hole["thread"]["custom"]["origin"],
        json!({"library": "project", "id": "shop-m10x0-6", "version": 1})
    );
    // ISO 68-1: D1 = D - 1.082532 P = 9.350481 mm.
    let spec = last_spec(&doc, "hole ");
    assert!(spec.contains("diameter 9.350481 "), "{spec}");
    let listed = query(&doc, json!({"query": "threads"}));
    assert_eq!(listed[0]["name"], "Hole1", "{listed}");
    assert_eq!(listed[0]["designation"], "M10x0.6 shop", "{listed}");
    let minor = listed[0]["minor_diameter"].as_f64().unwrap_or(f64::NAN);
    assert!((minor - (10.0 - 1.082532 * 0.6)).abs() < 1e-6, "{listed}");
}
