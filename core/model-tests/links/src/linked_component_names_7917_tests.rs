// SPDX-License-Identifier: MIT
//! What a component linked from a design file is called (mitcad#7917) with
//! the mock kernel: the name given with the insert, else the design's
//! Component name, else its file's name; which of them it is, and so
//! whether it follows the design, is recorded and saved. A name given here
//! stays until Use Source Name; so does one of a design saved before the
//! record.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::ComponentUid;
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model_api::DocumentApi;

const FILE: &str = "gearbox-04.mitcad";

/// What makes a design.
type Make = fn() -> Document<MockKernel>;

fn command(doc: &mut Document<MockKernel>, command: &Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|reply| serde_json::from_str(&reply).unwrap())
        .map_err(|e| e.to_string())
}

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    command(doc, &cmd).unwrap_or_else(|e| panic!("{cmd}: {e}"))
}

fn block(doc: &mut Document<MockKernel>) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
}

fn holder() -> Document<MockKernel> {
    Document::new(MockKernel::default())
}

/// A design of one block with the options Depth and Label (kept per
/// occurrence).
fn part() -> Document<MockKernel> {
    let mut doc = holder();
    for parameter in [
        json!({"cmd": "add_parameter", "name": "Depth", "expression": "5 mm"}),
        json!({"cmd": "add_parameter", "name": "Label", "expression": "'Cables'",
               "published": true, "per_occurrence": true}),
    ] {
        run(&mut doc, parameter);
    }
    block(&mut doc);
    doc
}

/// A design of a block and the component Child, in the rows Short and Long.
fn assembly() -> Document<MockKernel> {
    let mut doc = part();
    run(
        &mut doc,
        json!({"cmd": "create_component", "name": "Child"}),
    );
    block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    run(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Depth"], "default": "Short",
            "rows": [{"name": "Short", "values": {"Depth": "5 mm"}},
                     {"name": "Long", "values": {"Depth": "8 mm"}}]}}),
    );
    doc
}

/// Saves the design `make` makes as `file` with the Component name `name`
/// (empty: none) and the title `title`: nothing else differs between two.
fn save_titled(dir: &Path, file: &str, make: Make, name: &str, title: &str) {
    let mut doc = make();
    run(
        &mut doc,
        json!({"cmd": "set_design_summary", "component_name": name, "title": title}),
    );
    std::fs::write(dir.join(file), doc.to_json()).unwrap();
}

fn save(dir: &Path, file: &str, make: Make, name: &str) {
    save_titled(dir, file, make, name, "Drawing title");
}

fn base(dir: &Path) -> String {
    dir.to_string_lossy().into_owned()
}

/// `file` linked into `doc`, with more fields of the command.
fn link(doc: &mut Document<MockKernel>, dir: &Path, file: &str, more: Value) -> ComponentUid {
    let mut cmd = json!({"cmd": "insert_component", "path": file, "base": base(dir)});
    for (key, value) in more.as_object().unwrap() {
        cmd[key] = value.clone();
    }
    component(&run(doc, cmd))
}

fn component(reply: &Value) -> ComponentUid {
    reply["component"].as_str().unwrap().parse().unwrap()
}

fn name(doc: &Document<MockKernel>, component: ComponentUid) -> String {
    doc.assembly().name(component)
}

/// The names of all components, and where those of linked designs are from.
fn names(doc: &Document<MockKernel>) -> Vec<(String, String)> {
    let answer: Value =
        serde_json::from_str(&doc.query(r#"{"query": "components"}"#).unwrap()).unwrap();
    let text = |value: &Value| value.as_str().unwrap_or("").to_owned();
    answer["components"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["uid"] != "C0")
        .map(|c| (text(&c["name"]), text(&c["name_from"])))
        .collect()
}

fn named(name: &str, from: &str) -> (String, String) {
    (name.to_owned(), from.to_owned())
}

fn rename(doc: &mut Document<MockKernel>, component: ComponentUid, to: Value) {
    let mut cmd = json!({"cmd": "rename_component", "component": component.to_string()});
    for (key, value) in to.as_object().unwrap() {
        cmd[key] = value.clone();
    }
    run(doc, cmd);
}

fn update_link(doc: &mut Document<MockKernel>, dir: &Path, component: ComponentUid) -> Value {
    run(
        doc,
        json!({"cmd": "update_link", "component": component.to_string(), "base": base(dir)}),
    )
}

fn update_all(doc: &mut Document<MockKernel>, dir: &Path) {
    run(doc, json!({"cmd": "update_links", "base": base(dir)}));
}

fn use_source(
    doc: &mut Document<MockKernel>,
    dir: &Path,
    component: ComponentUid,
) -> Result<Value, String> {
    command(
        doc,
        &json!({"cmd": "use_source_name", "component": component.to_string(), "base": base(dir)}),
    )
}

/// The design `text` opened from `dir` as the application opens it.
fn open(dir: &Path, text: &str) -> Document<MockKernel> {
    let path: PathBuf = dir.join("holder.mitcad");
    std::fs::write(&path, text).unwrap();
    let mut doc = Document::from_json_at(text, &path, MockKernel::default()).unwrap();
    doc.update_links(Some(dir)).unwrap();
    doc.recompute();
    doc
}

#[test]
fn an_insert_names_the_component_after_its_design() {
    let dir = unique_temp_dir("7917-insert");
    let ways: [(Make, Value); 5] = [
        (part, json!({})),
        (part, json!({"parameters": {"Depth": "8 mm"}})),
        (assembly, json!({})),
        (assembly, json!({"config": "Long"})),
        (assembly, json!({"parts": {"occurrences": ["Child:1"]}})),
    ];
    for (make, more) in ways {
        for (given, expected) in [("Gearbox", "Gearbox"), ("", "gearbox-04")] {
            save(&dir, FILE, make, given);
            let mut doc = holder();
            let linked = link(&mut doc, &dir, FILE, more.clone());
            assert_eq!(name(&doc, linked), expected, "{more}");
            assert_eq!(names(&doc)[0].1, "source", "{more}");
            // Placed again it is the same component, its occurrence numbered.
            let placed = doc.assembly().occurrences_of(linked).next().unwrap().uid;
            run(
                &mut doc,
                json!({"cmd": "copy_occurrence", "occurrence": placed.to_string()}),
            );
            let again = doc.assembly().occurrences_of(linked).nth(1).unwrap().uid;
            assert_eq!(
                doc.assembly().occurrence_name(again),
                format!("{expected}:2")
            );

            // The name given goes before both.
            let mut doc = holder();
            let mut told = more.clone();
            told["name"] = json!("Drive unit");
            let linked = link(&mut doc, &dir, FILE, told);
            assert_eq!(name(&doc, linked), "Drive unit", "{more}");
            assert_eq!(names(&doc)[0].1, "own", "{more}");
        }
    }

    // Taken here: numbered as any name. A copy is no link: its file's name.
    save(&dir, FILE, part, "Gearbox");
    let mut doc = holder();
    run(
        &mut doc,
        json!({"cmd": "create_component", "name": "Gearbox"}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    link(&mut doc, &dir, FILE, json!({}));
    link(&mut doc, &dir, FILE, json!({"link": false}));
    assert_eq!(
        names(&doc),
        [
            named("Gearbox", ""),
            named("Gearbox (1)", "source"),
            named("gearbox-04", "")
        ]
    );
    remove_temp(&dir);
}

#[test]
fn a_changed_component_name_is_followed_and_nothing_else_renames() {
    let dir = unique_temp_dir("7917-follow");
    save(&dir, FILE, assembly, "Gearbox");
    let mut updated = holder();
    run(
        &mut updated,
        json!({"cmd": "create_component", "name": "Gearbox"}),
    );
    updated.activate_component(ComponentUid::ROOT).unwrap();
    let local: ComponentUid = "C1".parse().unwrap();
    let linked = link(&mut updated, &dir, FILE, json!({}));
    assert_eq!(name(&updated, linked), "Gearbox (1)");
    let mut other = holder();
    let there = link(&mut other, &dir, FILE, json!({}));
    let other = other.to_json();

    // A change of the design that leaves its name leaves the number too,
    // also once the plain name is free.
    rename(&mut updated, local, json!({"name": "Old gearbox"}));
    save_titled(&dir, FILE, assembly, "Gearbox", "Another title");
    for _ in 0..2 {
        update_link(&mut updated, &dir, linked);
        assert_eq!(name(&updated, linked), "Gearbox (1)");
    }

    // Only the name changes: Update Link in one parent, one step.
    save_titled(&dir, FILE, assembly, "Reducer", "Another title");
    let depth = updated.undo_depth();
    let done = update_link(&mut updated, &dir, linked);
    assert_eq!(done["updated"], json!([linked.to_string()]), "{done}");
    let expected = [
        named("Old gearbox", ""),
        named("Reducer", "source"),
        named("Child", ""),
    ];
    assert_eq!(names(&updated), expected);
    assert_eq!(updated.undo_depth(), depth + 1);
    updated.undo().unwrap();
    assert_eq!(name(&updated, linked), "Gearbox (1)");
    updated.redo().unwrap();
    assert_eq!(name(&updated, linked), "Reducer");
    let done = update_link(&mut updated, &dir, linked);
    assert_eq!(done["updated"], json!([]), "{done}");
    assert_eq!(updated.undo_depth(), depth + 1);

    // Opening does it in the other.
    let mut opened = open(&dir, &other);
    assert_eq!(name(&opened, there), "Reducer");

    // The name taken away: the file's name now. Without one before and
    // after, another file name is no other name.
    save(&dir, FILE, assembly, "");
    update_all(&mut opened, &dir);
    assert_eq!(name(&opened, there), "gearbox-04");
    std::fs::rename(dir.join(FILE), dir.join("moved.mitcad")).unwrap();
    save_titled(&dir, "moved.mitcad", assembly, "", "Moved");
    run(
        &mut opened,
        json!({"cmd": "set_link_path", "component": there.to_string(),
               "path": "moved.mitcad", "base": base(&dir)}),
    );
    assert_eq!(names(&opened)[0], named("gearbox-04", "source"));
    // Its first Component name is followed.
    save(&dir, "moved.mitcad", assembly, "Gearbox");
    update_all(&mut opened, &dir);
    assert_eq!(name(&opened, there), "Gearbox");

    // Two designs that trade their names.
    save(&dir, "one.mitcad", part, "One");
    save(&dir, "two.mitcad", part, "Two");
    let mut doc = holder();
    let one = link(&mut doc, &dir, "one.mitcad", json!({}));
    let two = link(&mut doc, &dir, "two.mitcad", json!({}));
    save(&dir, "one.mitcad", part, "Two");
    save(&dir, "two.mitcad", part, "One");
    update_all(&mut doc, &dir);
    assert_eq!((name(&doc, one), name(&doc, two)), named("Two", "One"));
    remove_temp(&dir);
}

#[test]
fn a_name_given_here_stays_until_use_source_name() {
    let dir = unique_temp_dir("7917-own");
    save(&dir, FILE, part, "Gearbox");
    let mut doc = holder();
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Side", "expression": "'left'"}),
    );
    let mut linked = Vec::new();
    for more in [json!({"name": "Inserted"}), json!({}), json!({}), json!({})] {
        linked.push(link(&mut doc, &dir, FILE, more));
    }
    rename(&mut doc, linked[1], json!({"name": "Renamed"}));
    // The name it has, typed: that one from now on.
    let same = name(&doc, linked[2]);
    rename(&mut doc, linked[2], json!({"name": same}));
    rename(&mut doc, linked[3], json!({"formula": "'Drive ' & Side"}));
    let kept = [
        named("Inserted", "own"),
        named("Renamed", "own"),
        named(&same, "own"),
        named("Drive left", "own"),
    ];
    assert_eq!(names(&doc), kept);
    // Also when the design is called so for a while, and saved in between.
    let mut doc = open(&dir, &doc.to_json());
    for source in ["Renamed", "Reducer"] {
        save(&dir, FILE, part, source);
        update_all(&mut doc, &dir);
        assert_eq!(names(&doc), kept);
    }

    // Use Source Name with the file as it was read: one step, the formula
    // gone; again it changes nothing.
    let formula = linked[3];
    let depth = doc.undo_depth();
    let reply = use_source(&mut doc, &dir, formula).unwrap();
    assert_eq!(component(&reply), formula, "{reply}");
    assert_eq!(reply["name"], "Reducer", "{reply}");
    assert_eq!(doc.undo_depth(), depth + 1);
    assert!(doc.component_name_formula(formula).is_none());
    use_source(&mut doc, &dir, formula).unwrap();
    assert_eq!(doc.undo_depth(), depth + 1);
    doc.undo().unwrap();
    assert_eq!(names(&doc), kept);
    assert!(doc.component_name_formula(formula).is_some());
    doc.redo().unwrap();

    // From then on it follows, after a save too; the others stay.
    let mut doc = open(&dir, &doc.to_json());
    save(&dir, FILE, part, "Transmission");
    update_all(&mut doc, &dir);
    assert_eq!(names(&doc)[..3], kept[..3]);
    assert_eq!(names(&doc)[3], named("Transmission", "source"));

    // A component of this design made a link by Save Component as Design
    // keeps its name, also once Replace Component links another design.
    let mut doc = holder();
    run(
        &mut doc,
        json!({"cmd": "create_component", "name": "Motor"}),
    );
    block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    run(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": "Motor",
               "path": dir.join("motor.mitcad"), "base": base(&dir), "replace": true}),
    );
    assert_eq!(names(&doc), [named("Motor", "own")]);
    let motor: ComponentUid = "C1".parse().unwrap();
    let placed = doc.assembly().occurrences_of(motor).next().unwrap().uid;
    run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": placed.to_string(),
               "path": FILE, "base": base(&dir)}),
    );
    assert_eq!(names(&doc), [named("Motor", "own")]);
    remove_temp(&dir);
}

#[test]
fn an_older_design_and_an_unread_one_keep_their_names() {
    let dir = unique_temp_dir("7917-older");
    save(&dir, FILE, part, "Gearbox");
    let mut doc = holder();
    let linked = link(&mut doc, &dir, FILE, json!({"name": "gearbox-04"}));
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    // Saved before the record: nothing says where the name is from.
    let record = file
        .as_object_mut()
        .unwrap()
        .remove("linked_component_names");
    assert_eq!(record, Some(json!({"C1": "own"})));
    save(&dir, FILE, part, "Reducer");
    let mut old = open(&dir, &file.to_string());
    assert_eq!(names(&old), [named("gearbox-04", "unknown")]);

    // Refused while the design is not there, the name kept.
    let away = dir.join("away.mitcad");
    std::fs::rename(dir.join(FILE), &away).unwrap();
    let depth = old.undo_depth();
    let error = use_source(&mut old, &dir, linked).unwrap_err();
    assert!(error.contains("cannot be read"), "{error}");
    assert_eq!(names(&old), [named("gearbox-04", "unknown")]);
    assert_eq!(old.undo_depth(), depth);
    std::fs::rename(&away, dir.join(FILE)).unwrap();
    use_source(&mut old, &dir, linked).unwrap();
    assert_eq!(names(&old), [named("Reducer", "source")]);

    // One that follows its design keeps the last name read, and takes the
    // new one when the design is back.
    save(&dir, "away.mitcad", part, "Transmission");
    std::fs::rename(dir.join(FILE), dir.join("before.mitcad")).unwrap();
    let mut old = open(&dir, &old.to_json());
    assert_eq!(names(&old), [named("Reducer", "source")]);
    std::fs::rename(&away, dir.join(FILE)).unwrap();
    update_all(&mut old, &dir);
    assert_eq!(names(&old), [named("Transmission", "source")]);

    // Only a component linked from a design has such a name.
    run(&mut old, json!({"cmd": "create_component", "name": "Own"}));
    let error = use_source(&mut old, &dir, "C2".parse().unwrap()).unwrap_err();
    assert!(error.contains("linked from a design file"), "{error}");
    remove_temp(&dir);
}

#[test]
fn what_tells_components_of_one_design_apart_follows_its_name() {
    let dir = unique_temp_dir("7917-qualified");
    // Two rows of a subassembly.
    save(&dir, FILE, assembly, "Gearbox");
    let mut doc = holder();
    let short = link(&mut doc, &dir, FILE, json!({"config": "Short"}));
    let long = link(&mut doc, &dir, FILE, json!({"config": "Long"}));
    assert_eq!(name(&doc, short), "Gearbox");
    assert_eq!(name(&doc, long), "Gearbox (Long)");
    save(&dir, FILE, assembly, "Reducer");
    update_all(&mut doc, &dir);
    assert_eq!(name(&doc, short), "Reducer");
    assert_eq!(name(&doc, long), "Reducer (Long)");
    // The row is said again by Use Source Name.
    rename(&mut doc, long, json!({"name": "Mine"}));
    let reply = use_source(&mut doc, &dir, long).unwrap();
    assert_eq!(reply["name"], "Reducer (Long)");

    // A value of one occurrence.
    save(&dir, "box.mitcad", part, "Box");
    let mut doc = holder();
    link(
        &mut doc,
        &dir,
        "box.mitcad",
        json!({"parameters": {"Depth": "8 mm"}}),
    );
    let placed = doc.assembly().occurrences.first().unwrap().uid;
    let labelled = run(
        &mut doc,
        json!({"cmd": "set_occurrence_parameters", "occurrence": placed.to_string(),
               "parameters": {"Label": "'Shelf A'"}}),
    );
    assert_eq!(labelled["name"], "Box (Shelf A)", "{labelled}");
    save(&dir, "box.mitcad", part, "Case");
    update_all(&mut doc, &dir);
    assert_eq!(names(&doc), [named("Case (Shelf A)", "source")]);

    // An occurrence shown by its envelope is a component of its own.
    let mut doc = holder();
    let linked = link(&mut doc, &dir, "box.mitcad", json!({}));
    let placed = doc.assembly().occurrences_of(linked).next().unwrap().uid;
    run(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": placed.to_string()}),
    );
    run(
        &mut doc,
        json!({"cmd": "set_link_envelope", "occurrence": placed.to_string(), "detail": 4,
               "base": base(&dir)}),
    );
    save(&dir, "box.mitcad", part, "Cabinet");
    update_all(&mut doc, &dir);
    assert_eq!(
        names(&doc),
        [
            named("Cabinet", "source"),
            named("Cabinet Envelope", "source")
        ]
    );
    remove_temp(&dir);
}
