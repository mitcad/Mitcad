// SPDX-License-Identifier: MIT
//! The thread lists' files, loading, shadowing, conflicts and import plans
//! (mitcad#4520).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::*;

fn folder(name: &str) -> PathBuf {
    let dir = crate::testing::unique_temp_path(name);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn size(id: &str, version: u32, designation: &str, major: Value, pitch: Value) -> Value {
    json!({"id": id, "version": version, "basis": "iso_metric", "designation": designation,
           "major": major, "pitch": pitch})
}

fn list(name: &str, sizes: Vec<Value>) -> Value {
    json!({"format": LIST_FORMAT, "schema": SCHEMA, "name": name, "sizes": sizes})
}

fn write(folder: &Path, file: &str, value: &Value) -> PathBuf {
    let path = folder.join(file);
    std::fs::write(&path, value.to_string()).unwrap();
    path
}

fn rms(id: &str, version: u32) -> Value {
    json!({"id": id, "version": version, "basis": "whitworth",
           "designation": "RMS 0.8 in - 36", "major": {"in": 0.8}, "pitch": {"tpi": 36}})
}

#[test]
fn a_size_has_one_unit_for_each_value_and_fixed_numbers() {
    let dir = folder("thread-list-units");
    let path = write(&dir, "rms.json", &list("Microscope", vec![rms("rms", 1)]));
    let (name, sizes) = parse_list(&path, &std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(name, "Microscope");
    let rms = &sizes[0];
    assert!((rms.major_mm() - 20.32).abs() < 1e-9);
    assert!((rms.pitch_mm() - 25.4 / 36.0).abs() < 1e-12);
    // Two units of one value, an expression, no unit: refused with the
    // record.
    for (major, pitch) in [
        (json!({"mm": 10, "in": 0.4}), json!({"mm": 1})),
        (json!({"mm": "d"}), json!({"mm": 1})),
        (json!(10), json!({"mm": 1})),
        (json!({"mm": 10}), json!({"mm": 1, "tpi": 25})),
        (json!({"mm": 10}), json!({"mm": -1})),
        (json!({"mm": 10}), json!({"mm": 9.9})),
    ] {
        let bad = list(
            "Bad",
            vec![size("a", 1, "M10", major.clone(), pitch.clone())],
        );
        let problem = parse_list(&path, bad.to_string().as_bytes()).unwrap_err();
        assert_eq!(
            problem.record.as_deref(),
            Some("size 1 (M10)"),
            "{major} {pitch}"
        );
    }
    // A designation is required, unique within the list; ids too.
    let no_name = list(
        "L",
        vec![size("a", 1, " ", json!({"mm": 10}), json!({"mm": 1}))],
    );
    assert!(parse_list(&path, no_name.to_string().as_bytes()).is_err());
    let twice = list(
        "L",
        vec![
            size("a", 1, "M10", json!({"mm": 10}), json!({"mm": 1})),
            size("b", 1, "M10", json!({"mm": 10}), json!({"mm": 0.75})),
        ],
    );
    let problem = parse_list(&path, twice.to_string().as_bytes()).unwrap_err();
    assert!(problem.message.contains("designation"), "{problem:?}");
    let ids = list(
        "L",
        vec![
            size("a", 1, "M10", json!({"mm": 10}), json!({"mm": 1})),
            size("a", 1, "M12", json!({"mm": 12}), json!({"mm": 1})),
        ],
    );
    let problem = parse_list(&path, ids.to_string().as_bytes()).unwrap_err();
    assert!(problem.message.contains("id"), "{problem:?}");
}

#[test]
fn a_newer_schema_is_not_loaded_and_is_reported() {
    let dir = folder("thread-list-schema");
    let mut newer = list("Future", vec![rms("rms", 1)]);
    newer["schema"] = json!(SCHEMA + 1);
    newer["extra"] = json!("something new");
    write(&dir, "future.json", &newer);
    let place = load_place(ThreadPlace::User, Some(&dir));
    assert!(place.lists.is_empty());
    assert_eq!(place.problems.len(), 1);
    assert!(
        place.problems[0].message.contains("newer MitCad"),
        "{:?}",
        place.problems
    );
}

#[test]
fn one_invalid_list_does_not_hide_the_valid_ones() {
    let dir = folder("thread-list-invalid");
    write(&dir, "good.json", &list("Good", vec![rms("rms", 1)]));
    let mut bad = list(
        "Bad",
        vec![
            size("m10", 1, "M10x0.5", json!({"mm": 10}), json!({"mm": 0.5})),
            size("m12", 1, "M12x0.5", json!({"mm": 12}), json!({"mm": 0})),
        ],
    );
    write(&dir, "bad.json", &bad);
    let place = load_place(ThreadPlace::User, Some(&dir));
    assert_eq!(place.lists.len(), 1);
    assert_eq!(place.lists[0].name, "Good");
    // The failing list adds no sizes, not even its valid first one.
    assert!(place.find("m10").is_none());
    assert_eq!(place.problems.len(), 1);
    let text = place.problems[0].text();
    assert!(text.starts_with("bad.json, size 2 (M12x0.5)"), "{text}");
    // Repaired: it loads whole.
    bad["sizes"][1]["pitch"] = json!({"mm": 0.5});
    write(&dir, "bad.json", &bad);
    let place = load_place(ThreadPlace::User, Some(&dir));
    assert_eq!(place.lists.len(), 2);
    assert!(place.problems.is_empty());
}

#[test]
fn an_id_in_two_lists_makes_both_invalid_and_leaves_the_others() {
    let dir = folder("thread-list-ids");
    write(&dir, "a.json", &list("A", vec![rms("shared", 1)]));
    let mut other = rms("shared", 1);
    other["designation"] = json!("RMS other");
    write(&dir, "b.json", &list("B", vec![other]));
    write(
        &dir,
        "c.json",
        &list(
            "C",
            vec![size(
                "m10",
                1,
                "M10x0.5",
                json!({"mm": 10}),
                json!({"mm": 0.5}),
            )],
        ),
    );
    let place = load_place(ThreadPlace::User, Some(&dir));
    let names: Vec<&str> = place.lists.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["C"]);
    assert_eq!(place.problems.len(), 2, "{:?}", place.problems);
    assert!(place.problems.iter().any(|p| p.file.ends_with("a.json")));
    assert!(place.problems.iter().any(|p| p.file.ends_with("b.json")));
}

#[test]
fn the_projects_size_shadows_the_users_of_the_same_id_only() {
    let user = folder("thread-shadow-user");
    let project = folder("thread-shadow-project");
    write(&user, "u.json", &list("Mine", vec![rms("rms", 1)]));
    // The same designation under another id, in a list of its own (one
    // list cannot hold a designation twice): no shadowing.
    let mut same_text = size(
        "other",
        1,
        "RMS 0.8 in - 36",
        json!({"mm": 20.32}),
        json!({"tpi": 36}),
    );
    same_text["basis"] = json!("whitworth");
    write(&project, "p.json", &list("Project", vec![rms("rms", 1)]));
    write(&project, "q.json", &list("Other", vec![same_text]));
    let library = ThreadLibrary::load(&ThreadFolders {
        user: Some(user),
        project: Some(project),
    });
    let sizes = library.sizes();
    let users: Vec<&OfferedSize> = sizes
        .iter()
        .filter(|s| s.place == ThreadPlace::User)
        .collect();
    assert_eq!(users.len(), 1);
    assert!(users[0].shadowed && !users[0].choosable());
    assert!(
        sizes
            .iter()
            .filter(|s| s.place == ThreadPlace::Project)
            .all(OfferedSize::choosable)
    );
    // By designation: two choosable sizes are left, so it is refused with
    // both listed; by id it is the project's.
    let choice = SizeChoice::ByDesignation {
        designation: "RMS 0.8 in - 36".to_owned(),
        basis: Some(ThreadBasis::Whitworth),
    };
    let error = library.choose(&choice).unwrap_err();
    assert!(error.starts_with("2 library thread sizes"), "{error}");
    assert!(error.contains("This project, list “Project”"), "{error}");
    let chosen = library
        .choose(&SizeChoice::ById {
            library: "project".to_owned(),
            id: "rms".to_owned(),
        })
        .unwrap();
    assert_eq!(chosen.place, ThreadPlace::Project);
    assert!(
        library
            .choose(&SizeChoice::ById {
                library: "user".to_owned(),
                id: "rms".to_owned(),
            })
            .is_err()
    );
}

#[test]
fn other_values_for_a_version_seen_this_session_are_a_conflict() {
    let dir = folder("thread-session-conflict");
    write(&dir, "a.json", &list("A", vec![rms("rms", 3)]));
    let first = load_place(ThreadPlace::User, Some(&dir));
    assert!(first.conflicts.is_empty());
    // The same values in other units: no conflict.
    let mut in_mm = rms("rms", 3);
    in_mm["major"] = json!({"mm": 20.32});
    in_mm["pitch"] = json!({"mm": 25.4 / 36.0});
    write(&dir, "a.json", &list("A", vec![in_mm]));
    assert!(
        load_place(ThreadPlace::User, Some(&dir))
            .conflicts
            .is_empty()
    );
    // A hand edit of the values without a new version: conflicting.
    let mut changed = rms("rms", 3);
    changed["pitch"] = json!({"tpi": 40});
    write(&dir, "a.json", &list("A", vec![changed.clone()]));
    let place = load_place(ThreadPlace::User, Some(&dir));
    assert!(place.conflicts.contains_key("rms"));
    // With its version corrected it is not.
    changed["version"] = json!(4);
    write(&dir, "a.json", &list("A", vec![changed]));
    assert!(
        load_place(ThreadPlace::User, Some(&dir))
            .conflicts
            .is_empty()
    );
}

#[test]
fn built_in_sizes_duplicate_when_straight_single_start_and_of_a_basis() {
    let (basis, designation, major, pitch) =
        built_in_content(ThreadStandard::IsoMetric, "M10x1").unwrap();
    assert_eq!(basis, ThreadBasis::IsoMetric);
    assert_eq!(designation, "M10x1");
    assert_eq!((major, pitch), (Major::Mm(10.0), Pitch::Mm(1.0)));
    let (basis, _, major, pitch) = built_in_content(ThreadStandard::Unified, "1/4-20 UNC").unwrap();
    assert_eq!(basis, ThreadBasis::Unified);
    assert_eq!((major, pitch), (Major::In(0.25), Pitch::Tpi(20.0)));
    assert!(built_in_content(ThreadStandard::Npt, "1/2 - 14 NPT").is_err());
    assert!(built_in_content(ThreadStandard::Trapezoidal, "Tr10x4(P2)").is_err());
    assert!(built_in_content(ThreadStandard::Trapezoidal, "Tr10x2").is_ok());
}

fn no_known(_: &str) -> Vec<(u32, SizeContent)> {
    Vec::new()
}

#[test]
fn an_import_without_clashes_keeps_ids_versions_and_values() {
    let place_dir = folder("thread-import-plain");
    let source_dir = folder("thread-import-plain-source");
    let source = write(
        &source_dir,
        "din.json",
        &list("DIN 13-3", vec![rms("rms", 7)]),
    );
    let data = std::fs::read(&source).unwrap();
    let place = load_place(ThreadPlace::User, Some(&place_dir));
    let plan = plan_import(&place, &place_dir, &source, &data, None, &no_known).unwrap();
    assert_eq!(plan.added, ["rms"]);
    assert_eq!(plan.new_list.as_deref(), Some("DIN 13-3"));
    let (path, text) = &plan.writes[0];
    assert_eq!(path.file_name().unwrap(), "din-13-3.json");
    let written: Value = serde_json::from_str(text).unwrap();
    assert_eq!(written["sizes"][0]["version"], 7);
    assert_eq!(written["sizes"][0]["major"], json!({"in": 0.8}));
    // Imported once: the same file again changes nothing.
    std::fs::write(path, text).unwrap();
    let place = load_place(ThreadPlace::User, Some(&place_dir));
    let again = plan_import(&place, &place_dir, &source, &data, None, &no_known).unwrap();
    assert!(again.writes.is_empty(), "{again:?}");
    assert_eq!(again.matched, ["rms"]);
    // The source is not changed.
    assert_eq!(std::fs::read(&source).unwrap(), data);
}

#[test]
fn import_clashes_follow_the_one_choice() {
    let place_dir = folder("thread-import-clash");
    let source_dir = folder("thread-import-clash-source");
    let mut ours = rms("rms", 2);
    ours["pitch"] = json!({"tpi": 40});
    write(
        &place_dir,
        "mine.json",
        &list(
            "DIN 13-3",
            vec![
                ours,
                size("m10", 1, "M10x0.5", json!({"mm": 10}), json!({"mm": 0.5})),
            ],
        ),
    );
    let source = write(
        &source_dir,
        "in.json",
        &list("DIN 13-3", vec![rms("rms", 3)]),
    );
    let data = std::fs::read(&source).unwrap();
    let place = load_place(ThreadPlace::User, Some(&place_dir));
    // No choice: refused, naming the choices.
    let error = plan_import(&place, &place_dir, &source, &data, None, &no_known).unwrap_err();
    assert!(
        error.contains("Keep existing, Replace or Keep both"),
        "{error}"
    );
    // Keep existing: nothing.
    let keep = plan_import(
        &place,
        &place_dir,
        &source,
        &data,
        Some(ClashChoice::KeepExisting),
        &no_known,
    )
    .unwrap();
    assert!(keep.writes.is_empty());
    assert_eq!(keep.kept, ["rms"]);
    // Keep both: a new list with the file's size under a new id; the name
    // taken gets a number.
    let both = plan_import(
        &place,
        &place_dir,
        &source,
        &data,
        Some(ClashChoice::KeepBoth),
        &no_known,
    )
    .unwrap();
    assert_eq!(both.new_list.as_deref(), Some("DIN 13-3 (2)"));
    assert_eq!(both.added.len(), 1);
    assert_ne!(both.added[0], "rms");
    // Replace after a restored library: the design holds v4, the place has
    // v2 with other values, the file v3 with yet others: v5.
    let design = |id: &str| -> Vec<(u32, SizeContent)> {
        if id == "rms" {
            vec![(
                4,
                SizeContent::new(
                    ThreadBasis::Whitworth,
                    "RMS 0.8 in - 36",
                    20.32,
                    25.4 / 32.0,
                ),
            )]
        } else {
            Vec::new()
        }
    };
    let replace = plan_import(
        &place,
        &place_dir,
        &source,
        &data,
        Some(ClashChoice::Replace),
        &design,
    )
    .unwrap();
    assert_eq!(replace.replaced, [("rms".to_owned(), 5)]);
    assert_eq!(replace.writes.len(), 1);
    assert!(replace.writes[0].0.ends_with("mine.json"));
    let written: Value = serde_json::from_str(&replace.writes[0].1).unwrap();
    assert_eq!(written["sizes"][0]["version"], 5);
    assert_eq!(written["sizes"][0]["pitch"]["tpi"].as_f64(), Some(36.0));
    assert_eq!(written["sizes"][1]["id"], "m10");
}

#[test]
fn an_import_with_a_known_version_conflict_or_an_invalid_file_does_nothing() {
    let place_dir = folder("thread-import-conflict");
    let source_dir = folder("thread-import-conflict-source");
    let mut ours = rms("rms", 3);
    ours["pitch"] = json!({"tpi": 40});
    write(&place_dir, "mine.json", &list("Mine", vec![ours]));
    let source = write(&source_dir, "in.json", &list("In", vec![rms("rms", 3)]));
    let data = std::fs::read(&source).unwrap();
    let place = load_place(ThreadPlace::User, Some(&place_dir));
    for choice in [
        None,
        Some(ClashChoice::Replace),
        Some(ClashChoice::KeepBoth),
    ] {
        let error = plan_import(&place, &place_dir, &source, &data, choice, &no_known).unwrap_err();
        assert!(error.contains("conflicts"), "{error}");
    }
    let bad = write(&source_dir, "bad.json", &json!({"format": "other"}));
    let bad_data = std::fs::read(&bad).unwrap();
    assert!(plan_import(&place, &place_dir, &bad, &bad_data, None, &no_known).is_err());
}
