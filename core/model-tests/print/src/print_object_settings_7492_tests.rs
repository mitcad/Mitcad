// SPDX-License-Identifier: MIT
//! The values the Bambu Studio family reads from an object of a 3MF
//! project (mitcad#7492: supports, brim, and in OrcaSlicer the
//! accelerations) stand once on `<object>` in
//! `Metadata/model_settings.config`, never on a `<part>`, where the slicer
//! drops them; the parts' own (walls) stay on the parts. An object whose
//! bodies differ in such a value gets none, with a warning. A value the
//! slicer keeps once for the whole project (mitcad#7496: in Bambu Studio
//! and QIDI Studio the accelerations, in all three the skirt) is the first
//! body's, on no object or part, with a warning.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;

use super::print_files_tests::{command, export_to, small_block};

type Values = BTreeMap<String, String>;

/// An `<object>`: its own values and each part's.
#[derive(Debug, Default)]
struct Object {
    values: Values,
    parts: Vec<Values>,
}

/// A 3MF's project settings and its objects by name; a value written twice
/// in one place fails.
fn read(data: &[u8]) -> (Map<String, Value>, BTreeMap<String, Object>) {
    let package = mitcad_3mf::read_package(data).unwrap();
    let project =
        serde_json::from_slice(package.file("Metadata/project_settings.config").unwrap()).unwrap();
    let model =
        std::str::from_utf8(package.file("Metadata/model_settings.config").unwrap()).unwrap();
    let mut objects = BTreeMap::new();
    for block in model.split("<object ").skip(1) {
        let block = block.split("</object>").next().unwrap();
        let mut object = Object::default();
        let mut in_part = false;
        for line in block.lines().map(str::trim) {
            if line.starts_with("<part ") {
                object.parts.push(Values::new());
                in_part = true;
            } else if line == "</part>" {
                in_part = false;
            } else if let Some(rest) = line.strip_prefix("<metadata key=\"") {
                let (key, rest) = rest.split_once("\" value=\"").unwrap();
                let value = rest.strip_suffix("\"/>").unwrap();
                let into = match in_part {
                    true => object.parts.last_mut().unwrap(),
                    false => &mut object.values,
                };
                let before = into.insert(key.to_owned(), value.to_owned());
                assert_eq!(before, None, "{key} twice in {model}");
            }
        }
        objects.insert(object.values["name"].clone(), object);
    }
    (project, objects)
}

/// Values without the name and the filament slot.
fn own(values: &Values) -> Vec<(&str, &str)> {
    values
        .iter()
        .filter(|(key, _)| !matches!(key.as_str(), "name" | "extruder"))
        .map(|(key, value)| (key.as_str(), value.as_str()))
        .collect()
}

/// The export's warnings about values an object cannot keep: each one's
/// text for agents, its words for people and its keys.
fn object_warnings(result: &Value) -> Vec<(String, String, Value)> {
    warnings_about(result, "whole object")
}

/// The export's warnings with some words in them, as [`object_warnings`].
fn warnings_about(result: &Value, words: &str) -> Vec<(String, String, Value)> {
    result["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .filter(|(_, text)| text.as_str().unwrap().contains(words))
        .map(|(i, text)| {
            (
                text.as_str().unwrap().to_owned(),
                result["warning_messages"][i].as_str().unwrap().to_owned(),
                result["warning_keys"][i].clone(),
            )
        })
        .collect()
}

fn set(doc: &mut Document<MockKernel>, body: BodyUid, values: Value) {
    for (key, value) in values.as_object().unwrap() {
        command(
            doc,
            json!({"cmd": "set_property", "owner": body.to_string(), "set": "Print Process",
                   "key": key, "value": value}),
        );
    }
}

/// A design whose process prints 0.2 mm layers, with `more` values.
fn with_process(more: Value) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let mut values = json!({"layer_height": 0.2});
    values
        .as_object_mut()
        .unwrap()
        .extend(more.as_object().unwrap().clone());
    command(
        &mut doc,
        json!([
            {"cmd": "create_print_profile", "kind": "process", "name": "Standard",
             "values": values},
            {"cmd": "set_property", "owner": "C0", "set": "Print Process", "key": "profile",
             "value": "standard"},
        ]),
    );
    doc
}

fn plate(doc: &mut Document<MockKernel>, name: &str, items: Value) {
    command(
        doc,
        json!([{"cmd": "add_print_plate", "name": name},
               {"cmd": "place_on_plate", "plate": name, "items": items}]),
    );
}

/// The plates' export: its result, the files written in their order.
fn export_plates(
    doc: &mut Document<MockKernel>,
    dialect: &str,
    plates: &str,
) -> (Value, Vec<Vec<u8>>) {
    let path = mitcad_model::testing::unique_temp_dir("object-settings").join("out.3mf");
    let result = command(
        doc,
        json!({"cmd": "export", "path": path.to_str().unwrap(), "dialect": dialect,
               "plates": plates}),
    );
    let files = result["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| std::fs::read(file.as_str().unwrap()).unwrap())
        .collect();
    (result, files)
}

/// The report's case with all six keys: Body1 sets them and six walls,
/// Body2 turns supports off itself and keeps the process's four walls. The
/// accelerations are the object's in OrcaSlicer alone.
#[test]
fn a_body_s_object_values_stand_on_its_object_and_its_walls_on_its_part() {
    let mut doc = with_process(json!({"perimeters": 4}));
    let first = small_block(&mut doc);
    let second = small_block(&mut doc);
    set(
        &mut doc,
        first,
        json!({"support_material": true, "brim_type": "outer_only",
               "external_perimeter_acceleration": 3000, "perimeter_acceleration": 2500,
               "top_solid_infill_acceleration": 2000, "bridge_acceleration": 1500,
               "perimeters": 6}),
    );
    set(&mut doc, second, json!({"support_material": false}));
    plate(
        &mut doc,
        "Both",
        json!([{"body": first.to_string()}, {"body": second.to_string()}]),
    );
    for dialect in ["orcaslicer", "bambu_studio", "qidi_studio"] {
        let (result, files) = export_plates(&mut doc, dialect, "one_file");
        let (project, objects) = read(&files[0]);
        let mut expected = vec![("brim_type", "outer_only"), ("enable_support", "1")];
        if dialect == "orcaslicer" {
            expected.extend([
                ("bridge_acceleration", "1500"),
                ("inner_wall_acceleration", "2500"),
                ("outer_wall_acceleration", "3000"),
                ("top_surface_acceleration", "2000"),
            ]);
            expected.sort_unstable();
            assert_eq!(own(&objects["Body1"].parts[0]), [("wall_loops", "6")]);
        }
        assert_eq!(own(&objects["Body1"].values), expected, "{dialect}");
        let walls = &objects["Body1"].parts[0]["wall_loops"];
        assert_eq!(walls, "6", "{dialect}");
        assert_eq!(own(&objects["Body2"].values), [("enable_support", "0")]);
        assert_eq!(own(&objects["Body2"].parts[0]), [("wall_loops", "4")]);
        // What both print with is the project's alone.
        assert_eq!(project["layer_height"], "0.2");
        assert!(!project.contains_key("enable_support"), "{project:?}");
        assert!(object_warnings(&result).is_empty(), "{result}");
    }
}

/// Two bodies of one material and two imported processes that keep keys
/// MitCad has no setting for (mitcad#7722): the project has the first
/// body's, and one warning names those the second body's process keeps
/// otherwise or alone, not one that only the first keeps nor the printers
/// a preset is for. How the filaments are mapped to the extruders, which
/// the second alone says, is the project's without a warning. A file per
/// plate keeps each its own. PrusaSlicer's project the same.
#[test]
fn a_second_process_s_kept_keys_are_in_one_warning() {
    const STYLE: &str = "acme_seam_style";
    const LATER: &str = "acme_only_second";
    const MODE: &str = "filament_map_mode";
    let mut doc = Document::new(MockKernel::default());
    let dir = mitcad_model::testing::unique_temp_dir("kept-settings");
    let mut processes = Vec::new();
    for (name, kept) in [
        (
            "Fine",
            json!({STYLE: "round", "acme_note": "both", "acme_only_first": "1",
                   "compatible_printers": ["Acme X"]}),
        ),
        (
            "Fast",
            json!({STYLE: "sharp", "acme_note": "both", LATER: "2", MODE: "Manual",
                   "compatible_printers": ["Acme Y"]}),
        ),
    ] {
        let mut preset = json!({"type": "process", "name": name, "layer_height": "0.2"});
        preset
            .as_object_mut()
            .unwrap()
            .extend(kept.as_object().unwrap().clone());
        let path = dir.join(format!("{name}.json"));
        std::fs::write(&path, preset.to_string()).unwrap();
        let read = command(
            &mut doc,
            json!({"cmd": "import_print_profile", "path": path.to_str().unwrap(),
                   "choose": name == "Fine"}),
        );
        processes.push(read["processes"][0]["id"].as_str().unwrap().to_owned());
    }
    for (id, style) in processes.iter().zip(["round", "sharp"]) {
        command(
            &mut doc,
            json!({"cmd": "edit_print_profile", "id": id,
                   "slicer": {"prusaslicer": {STYLE: style}}}),
        );
    }
    let first = small_block(&mut doc);
    let second = small_block(&mut doc);
    set(&mut doc, second, json!({"profile": processes[1]}));
    plate(&mut doc, "One", json!([{"body": first.to_string()}]));
    plate(&mut doc, "Two", json!([{"body": second.to_string()}]));
    // The warnings that name the key, each one's keys.
    let warned = |result: &Value| -> Vec<Value> {
        let texts = result["warnings"].as_array().unwrap();
        let about = texts.iter().enumerate();
        about
            .filter(|(_, text)| text.as_str().unwrap().contains(STYLE))
            .map(|(i, _)| result["warning_keys"][i].clone())
            .collect()
    };

    let (result, files) = export_plates(&mut doc, "bambu_studio", "one_file");
    let (project, _) = read(&files[0]);
    assert_eq!(project[STYLE], "round");
    assert_eq!(project["acme_only_first"], "1");
    assert!(!project.contains_key(LATER), "{project:?}");
    assert_eq!(project[MODE], "Manual");
    assert_eq!(warned(&result), [json!([LATER, STYLE])], "{result}");

    let (result, files) = export_plates(&mut doc, "bambu_studio", "file_per_plate");
    assert_eq!(read(&files[0]).0[STYLE], "round");
    assert_eq!(read(&files[1]).0[STYLE], "sharp");
    assert!(warned(&result).is_empty(), "{result}");

    let (result, files) = export_plates(&mut doc, "prusaslicer", "one_file");
    let package = mitcad_3mf::read_package(&files[0]).unwrap();
    let config = package.file("Metadata/Slic3r_PE.config").unwrap();
    let config = std::str::from_utf8(config).unwrap();
    assert!(config.contains("; acme_seam_style = round\n"), "{config}");
    assert_eq!(warned(&result), [json!([STYLE])], "{result}");
}

/// Bodies of two processes on two plates, one in two copies: every object
/// has its own process's acceleration; in a file per plate, the value a
/// whole plate shares is its project's.
#[test]
fn every_object_keeps_its_process_s_acceleration_on_every_plate() {
    let mut doc = with_process(json!({"external_perimeter_acceleration": 3000}));
    let bodies: Vec<BodyUid> = (0..3).map(|_| small_block(&mut doc)).collect();
    command(
        &mut doc,
        json!({"cmd": "create_print_profile", "kind": "process", "name": "Fast",
               "values": {"layer_height": 0.2, "external_perimeter_acceleration": 5000}}),
    );
    set(&mut doc, bodies[2], json!({"profile": "fast"}));
    plate(
        &mut doc,
        "One",
        json!([{"body": bodies[0].to_string(), "count": 2}]),
    );
    plate(
        &mut doc,
        "Two",
        json!([{"body": bodies[1].to_string()}, {"body": bodies[2].to_string()}]),
    );
    const KEY: &str = "outer_wall_acceleration";

    let (_, files) = export_plates(&mut doc, "orcaslicer", "one_file");
    let (project, objects) = read(&files[0]);
    assert!(!project.contains_key(KEY), "{project:?}");
    assert_eq!(objects.len(), 4, "{objects:?}");
    for (name, object) in &objects {
        let expected = if name == "Body3" { "5000" } else { "3000" };
        assert_eq!(own(&object.values), [(KEY, expected)], "{name}");
        assert!(own(&object.parts[0]).is_empty(), "{object:?}");
    }

    let (_, files) = export_plates(&mut doc, "orcaslicer", "file_per_plate");
    let (project, objects) = read(&files[0]);
    assert_eq!(project[KEY], json!(["3000"]));
    assert!(objects.values().all(|o| own(&o.values).is_empty()));
    let (project, objects) = read(&files[1]);
    assert!(!project.contains_key(KEY), "{project:?}");
    assert_eq!(own(&objects["Body2"].values), [(KEY, "3000")]);
    assert_eq!(own(&objects["Body3"].values), [(KEY, "5000")]);
}

/// An occurrence of two bodies is one object: what both print with stays
/// on it though another object differs; what one of them lacks is left out
/// with a warning, and nothing else of any object is. Without plates every
/// body is a part of the file's one object.
#[test]
fn an_object_whose_bodies_differ_leaves_the_value_out_with_a_warning() {
    let mut doc = with_process(json!({"perimeters": 4}));
    let (_, kit) = doc
        .create_component(Some("Kit"), Transform::IDENTITY, true)
        .unwrap();
    let inner = [small_block(&mut doc), small_block(&mut doc)];
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let alone = small_block(&mut doc);
    set(
        &mut doc,
        inner[0],
        json!({"support_material": true, "brim_type": "outer_only", "perimeters": 6}),
    );
    set(&mut doc, inner[1], json!({"support_material": true}));
    set(&mut doc, alone, json!({"brim_type": "no_brim"}));
    plate(
        &mut doc,
        "Both",
        json!([{"occurrence": kit.to_string()}, {"body": alone.to_string()}]),
    );

    let (result, files) = export_plates(&mut doc, "orcaslicer", "one_file");
    let (_, objects) = read(&files[0]);
    assert_eq!(objects.len(), 2, "{objects:?}");
    let (name, together) = objects.iter().find(|(_, o)| o.parts.len() == 2).unwrap();
    assert_eq!(own(&together.values), [("enable_support", "1")]);
    let walls: Vec<_> = together.parts.iter().map(own).collect();
    assert_eq!(walls, [[("wall_loops", "6")], [("wall_loops", "4")]]);
    assert_eq!(own(&objects["Body3"].values), [("brim_type", "no_brim")]);
    let warnings = object_warnings(&result);
    let [(text, message, keys)] = warnings.as_slice() else {
        panic!("one warning about the object: {result}");
    };
    assert_eq!(*text, format!("brim_type: {message}"));
    assert!(message.contains(name.as_str()), "{message}");
    assert!(!message.contains("brim_type"), "{message}");
    assert_eq!(*keys, json!(["brim_type"]));

    let (result, data) = export_to(&mut doc, "one-object.3mf", "orcaslicer");
    let (_, objects) = read(&data);
    let object = objects.values().next().unwrap();
    assert_eq!((objects.len(), object.parts.len()), (1, 3));
    assert!(own(&object.values).is_empty(), "{object:?}");
    assert!(object.parts.iter().all(|p| p.contains_key("wall_loops")));
    assert!(object.parts.iter().all(|p| own(p).len() == 1), "{object:?}");
    let warnings = object_warnings(&result);
    assert_eq!(warnings.len(), 1, "{result}");
    assert_eq!(warnings[0].2, json!(["brim_type", "enable_support"]));
}

/// Two bodies of two processes, each on a plate, the second with skirts:
/// Bambu Studio and QIDI Studio keep the accelerations once for the whole
/// project (mitcad#7496), so no part or object has one, the project has the
/// first body's and one warning names them; OrcaSlicer keeps them on the
/// objects. The skirts are the project's in all three: the first body has
/// none, so the slicer's own stay. A file per plate keeps every value.
#[test]
fn a_value_of_the_whole_project_is_the_first_body_s_with_a_warning() {
    let mut doc = with_process(json!({
        "external_perimeter_acceleration": 3000, "perimeter_acceleration": 2500, "perimeters": 4,
    }));
    let first = small_block(&mut doc);
    let second = small_block(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "create_print_profile", "kind": "process", "name": "Fast",
               "values": {"layer_height": 0.2, "external_perimeter_acceleration": 5000,
                          "perimeter_acceleration": 4000, "perimeters": 4}}),
    );
    set(&mut doc, second, json!({"profile": "fast", "skirts": 2}));
    plate(&mut doc, "One", json!([{"body": first.to_string()}]));
    plate(&mut doc, "Two", json!([{"body": second.to_string()}]));
    const INNER: &str = "inner_wall_acceleration";
    const OUTER: &str = "outer_wall_acceleration";
    for dialect in ["bambu_studio", "qidi_studio", "orcaslicer"] {
        let on_objects = dialect == "orcaslicer";
        let (result, files) = export_plates(&mut doc, dialect, "one_file");
        let (project, objects) = read(&files[0]);
        for (name, [inner, outer]) in [("Body1", ["2500", "3000"]), ("Body2", ["4000", "5000"])] {
            let object = &objects[name];
            let expected = match on_objects {
                true => vec![(INNER, inner), (OUTER, outer)],
                false => Vec::new(),
            };
            assert_eq!(own(&object.values), expected, "{dialect} {name}");
            assert!(own(&object.parts[0]).is_empty(), "{dialect} {object:?}");
        }
        assert!(!project.contains_key("skirt_loops"), "{project:?}");
        let warnings = warnings_about(&result, "whole project");
        let [(_, message, keys)] = warnings.as_slice() else {
            panic!("one warning about the project: {result}");
        };
        assert!(!message.contains("skirt_loops"), "{message}");
        if on_objects {
            assert!(!project.contains_key(OUTER), "{project:?}");
            assert_eq!(*keys, json!(["skirt_loops"]));
        } else {
            assert_eq!(project[INNER], json!(["2500"]), "{dialect}");
            assert_eq!(project[OUTER], json!(["3000"]), "{dialect}");
            assert_eq!(*keys, json!([INNER, OUTER, "skirt_loops"]));
        }

        // What the warning tells to do.
        let (result, files) = export_plates(&mut doc, dialect, "file_per_plate");
        for (file, outer) in files.iter().zip(["3000", "5000"]) {
            assert_eq!(read(file).0[OUTER], json!([outer]), "{dialect}");
        }
        assert_eq!(read(&files[1]).0["skirt_loops"], "2", "{dialect}");
        assert!(warnings_about(&result, "whole project").is_empty());
    }
}
