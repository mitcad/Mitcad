// SPDX-License-Identifier: MIT
//! Appearances (mitcad#46): the library's physically based parameters, the
//! document's own appearances created, edited, assigned and deleted as
//! undo steps, saved in the design file, and older files.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use mitcad_model_diff::diff_states;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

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

fn query(doc: &Document<MockKernel>, query: &str) -> Value {
    serde_json::from_str(&doc.query(&json!({"query": query}).to_string()).unwrap()).unwrap()
}

fn appearance(doc: &Document<MockKernel>, id: &str) -> Option<Value> {
    query(doc, "appearances")
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
}

/// The ids of the document's own appearances.
fn custom(doc: &Document<MockKernel>) -> Vec<String> {
    query(doc, "appearances")
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| a["library"] == false)
        .map(|a| a["id"].as_str().unwrap().to_owned())
        .collect()
}

fn body_appearance(doc: &Document<MockKernel>) -> Value {
    query(doc, "bodies")[0]["appearance"].clone()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, "document")["undo"].clone()
}

/// A 20 x 20 x 20 block (F2.b0) on a rectangle on XY.
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    doc
}

#[test]
fn appearances_are_created_edited_assigned_deleted_and_undone() {
    let mut doc = block();
    let created = command(
        &mut doc,
        json!({"cmd": "create_appearance", "based_on": "chrome", "name": "Dull Chrome",
               "roughness": 0.3}),
    );
    assert_eq!(created["id"], "custom1");
    assert_eq!(undo_label(&doc), "Create Appearance Dull Chrome");
    let made = appearance(&doc, "custom1").unwrap();
    let chrome = appearance(&doc, "chrome").unwrap();
    assert_eq!(made["library"], false);
    assert_eq!(made["metalness"], 1.0);
    assert_eq!(made["roughness"], 0.3);
    assert_eq!(made["base_color"], chrome["base_color"]);

    // Without a base: the default look, the next free id and name.
    let second = command(&mut doc, json!({"cmd": "create_appearance"}));
    assert_eq!(second["id"], "custom2");
    let plain = appearance(&doc, "custom2").unwrap();
    assert_eq!(plain["name"], "Appearance2");
    assert_eq!(plain["base_color"], json!([0.8, 0.8, 0.8]));
    assert_eq!(plain["roughness"], 0.5);
    command(
        &mut doc,
        json!({"cmd": "create_appearance", "id": "my_red", "name": "My Red",
               "base_color": [0.9, 0.1, 0.1], "coat": 1.0}),
    );
    assert_eq!(custom(&doc), ["custom1", "custom2", "my_red"]);

    // Edits change what is given; an edit that changes nothing is no step.
    command(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "my_red", "roughness": 0.15,
               "emission": 2.0, "emission_color": [1.0, 0.5, 0.0], "opacity": 0.5}),
    );
    assert_eq!(undo_label(&doc), "Edit Appearance My Red");
    let red = appearance(&doc, "my_red").unwrap();
    assert_eq!(red["roughness"], 0.15);
    assert_eq!(red["coat"], 1.0);
    assert_eq!(red["emission"], 2.0);
    assert_eq!(red["opacity"], 0.5);
    let revision = query(&doc, "document")["revision"].clone();
    command(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "my_red", "roughness": 0.15}),
    );
    assert_eq!(query(&doc, "document")["revision"], revision);
    command(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "my_red", "name": "Signal Red"}),
    );
    assert_eq!(undo_label(&doc), "Edit Appearance My Red");
    assert_eq!(appearance(&doc, "my_red").unwrap()["name"], "Signal Red");

    // Assigned to the body; the query says which bodies use it.
    command(
        &mut doc,
        json!({"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": "my_red"}),
    );
    assert_eq!(body_appearance(&doc), "my_red");
    assert_eq!(
        appearance(&doc, "my_red").unwrap()["bodies"],
        json!(["F2.b0"])
    );

    // Deleting it gives the body the default look in the same step.
    let deleted = command(
        &mut doc,
        json!({"cmd": "delete_appearance", "id": "my_red"}),
    );
    assert_eq!(deleted["bodies"], json!(["F2.b0"]));
    assert_eq!(undo_label(&doc), "Delete Appearance Signal Red");
    assert!(appearance(&doc, "my_red").is_none());
    assert_eq!(body_appearance(&doc), Value::Null);

    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(body_appearance(&doc), "my_red");
    assert_eq!(appearance(&doc, "my_red").unwrap()["name"], "Signal Red");
    command(&mut doc, json!({"cmd": "undo"})); // the assignment
    command(&mut doc, json!({"cmd": "undo"})); // the rename
    assert_eq!(appearance(&doc, "my_red").unwrap()["name"], "My Red");
    command(&mut doc, json!({"cmd": "undo"})); // the edit
    assert_eq!(appearance(&doc, "my_red").unwrap()["roughness"], 0.5);
    command(&mut doc, json!({"cmd": "undo"})); // the creation
    assert_eq!(custom(&doc), ["custom1", "custom2"]);
    for _ in 0..5 {
        command(&mut doc, json!({"cmd": "redo"}));
    }
    assert!(appearance(&doc, "my_red").is_none());
    assert_eq!(body_appearance(&doc), Value::Null);
    assert_eq!(custom(&doc), ["custom1", "custom2"]);

    // A library appearance is assigned the same way.
    command(
        &mut doc,
        json!({"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": "plastic_red"}),
    );
    assert_eq!(
        appearance(&doc, "plastic_red").unwrap()["bodies"],
        json!(["F2.b0"])
    );
}

#[test]
fn what_cannot_be_an_appearance_is_refused() {
    let mut doc = block();
    let cases = [
        (
            json!({"cmd": "edit_appearance", "id": "chrome", "roughness": 0.5}),
            "library appearance",
        ),
        (
            json!({"cmd": "delete_appearance", "id": "paint_red"}),
            "library appearance",
        ),
        (
            json!({"cmd": "create_appearance", "id": "chrome"}),
            "an appearance chrome exists",
        ),
        (
            json!({"cmd": "create_appearance", "name": "Chrome"}),
            "an appearance is named Chrome",
        ),
        (
            json!({"cmd": "create_appearance", "id": "my red"}),
            "no appearance id",
        ),
        (
            json!({"cmd": "create_appearance", "based_on": "unobtainium"}),
            "there is no appearance unobtainium",
        ),
        (
            json!({"cmd": "create_appearance", "roughness": 1.5}),
            "roughness must be between 0 and 1",
        ),
        (
            json!({"cmd": "create_appearance", "ior": 0.9}),
            "ior must be between 1 and 5",
        ),
        (
            json!({"cmd": "create_appearance", "base_color": [0.5, 2.0, 0.0]}),
            "base_color",
        ),
        (
            json!({"cmd": "create_appearance", "name": " "}),
            "needs a name",
        ),
        (
            json!({"cmd": "create_appearance", "shininess": 0.5}),
            "shininess",
        ),
        (
            json!({"cmd": "edit_appearance", "id": "custom9", "roughness": 0.5}),
            "there is no appearance custom9",
        ),
        (
            json!({"cmd": "edit_appearance", "roughness": 0.5}),
            "needs the appearance's id",
        ),
    ];
    for (cmd, expected) in cases {
        let error = refused(&mut doc, cmd.clone());
        assert!(error.contains(expected), "{cmd}: {error}");
    }
    command(&mut doc, json!({"cmd": "create_appearance"}));
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "custom1", "based_on": "chrome"}),
    );
    assert!(error.contains("only for create_appearance"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "custom1", "metalness": -0.1}),
    );
    assert!(error.contains("metalness"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "create_appearance", "name": "Appearance1"}),
    );
    assert!(error.contains("named Appearance1"), "{error}");
    assert_eq!(custom(&doc), ["custom1"]);
}

#[test]
fn appearances_are_saved_and_read_back() {
    let mut doc = block();
    let plain = doc.to_json();
    assert!(!plain.contains("\"appearances\""), "none: left out");
    let before = doc.state().clone();
    command(
        &mut doc,
        json!({"cmd": "create_appearance", "id": "oak_board", "name": "Oak Board",
               "based_on": "wood_oak", "texture": {"path": "textures/oak.png", "size": [200, 50],
               "rotation": 0.5, "projection": "planar"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "create_appearance", "based_on": "glass_clear", "base_color": [0.8, 1.0, 0.9]}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": "oak_board"}),
    );
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let oak = &file["appearances"][0];
    assert_eq!(oak["id"], "oak_board");
    assert_eq!(
        oak["texture"],
        json!({"path": "textures/oak.png", "size": [200.0, 50.0], "rotation": 0.5,
               "projection": "planar"})
    );
    assert_eq!(file["appearances"][1]["transmission"], 1.0);
    assert!(file["appearances"][1].get("texture").is_none());
    assert_eq!(file["bodies"][0]["appearance"], "oak_board");

    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(query(&loaded, "appearances"), query(&doc, "appearances"));
    assert_eq!(body_appearance(&loaded), "oak_board");

    // A texture is cleared with null.
    command(
        &mut loaded,
        json!({"cmd": "edit_appearance", "id": "oak_board", "texture": null}),
    );
    assert!(
        appearance(&loaded, "oak_board")
            .unwrap()
            .get("texture")
            .is_none()
    );

    // Older files without appearances, and bodies that name an appearance
    // in neither list (an import's), load as before.
    let old = Document::from_json(&plain, MockKernel::default()).unwrap();
    assert!(custom(&old).is_empty());
    let foreign = saved.replace(
        "\"appearance\": \"oak_board\"",
        "\"appearance\": \"imported_look\"",
    );
    let mut loaded = Document::from_json(&foreign, MockKernel::default()).unwrap();
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(body_appearance(&loaded), "imported_look");

    // Parameters left out of a file are the default's.
    let mut file: Value = serde_json::from_str(&saved).unwrap();
    file["appearances"] = json!([{"id": "short", "name": "Short", "metalness": 1.0}]);
    let loaded = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    let short = appearance(&loaded, "short").unwrap();
    assert_eq!(short["metalness"], 1.0);
    assert_eq!(short["roughness"], 0.5);
    assert_eq!(short["ior"], 1.5);

    // The comparison of versions lists them.
    let diff = diff_states(&before, doc.state());
    let texts: Vec<&str> = diff.appearances.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "Oak Board (oak_board): added",
            "Appearance1 (custom1): added"
        ]
    );
    assert!(diff.summary.contains("+2 appearances"), "{}", diff.summary);

    // Broken entries are refused with where they are.
    for (broken, expected) in [
        (
            json!([{"id": "chrome", "name": "Mine"}]),
            "appearances[0]: chrome is a library appearance's id",
        ),
        (
            json!([{"id": "a", "name": "A"}, {"id": "a", "name": "B"}]),
            "appearances[1]: appearance a is listed more than once",
        ),
        (
            json!([{"id": "a", "name": "A", "roughness": 2.0}]),
            "appearances[0]: roughness",
        ),
        (
            json!([{"id": "a", "name": "A", "gloss": 2.0}]),
            "appearances[0]",
        ),
        (json!([{"id": "a b", "name": "A"}]), "appearances[0]"),
    ] {
        file["appearances"] = broken;
        let Err(error) = Document::from_json(&file.to_string(), MockKernel::default()) else {
            panic!("{} was read", file["appearances"]);
        };
        assert!(error.to_string().contains(expected), "{error}");
    }
}

// Appearances of single faces (mitcad#53).

const SIDE: &str = "F2:side(c1[c4,c2])";

fn face_appearances(doc: &Document<MockKernel>) -> Value {
    query(doc, "bodies")[0]
        .get("face_appearances")
        .cloned()
        .unwrap_or(Value::Null)
}

#[test]
fn faces_get_appearances_of_their_own_as_undo_steps() {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": "steel_satin"}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_face_appearance", "uid": "F2.b0", "faces": [SIDE],
               "appearance": "paint_red"}),
    );
    assert_eq!(undo_label(&doc), "Set Appearance of Face of Body1");
    assert_eq!(
        face_appearances(&doc),
        json!([{"face": SIDE, "appearance": "paint_red", "faces": [SIDE]}])
    );
    // The body keeps its own appearance for its other faces.
    assert_eq!(body_appearance(&doc), "steel_satin");
    assert_eq!(
        appearance(&doc, "paint_red").unwrap()["faces"],
        json!([{"body": "F2.b0", "face": SIDE}])
    );
    // The same again is no undo step; two faces are one.
    let depth = query(&doc, "document")["undo_depth"].clone();
    command(
        &mut doc,
        json!({"cmd": "set_face_appearance", "uid": "F2.b0", "faces": [SIDE],
               "appearance": "paint_red"}),
    );
    assert_eq!(query(&doc, "document")["undo_depth"], depth);
    let end = format!("F2:end({R})");
    command(
        &mut doc,
        json!({"cmd": "set_face_appearance", "uid": "F2.b0", "faces": [SIDE, end],
               "appearance": "paint_blue"}),
    );
    assert_eq!(undo_label(&doc), "Set Appearance of 2 Faces of Body1");
    let faces = face_appearances(&doc);
    assert_eq!(faces.as_array().unwrap().len(), 2);
    assert!(
        faces
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f["appearance"] == "paint_blue")
    );

    // Undo and redo.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(
        face_appearances(&doc),
        json!([{"face": SIDE, "appearance": "paint_red", "faces": [SIDE]}])
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(face_appearances(&doc), Value::Null);
    command(&mut doc, json!({"cmd": "redo"}));
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(face_appearances(&doc).as_array().unwrap().len(), 2);

    // Clearing one face, then all.
    command(
        &mut doc,
        json!({"cmd": "set_face_appearance", "uid": "F2.b0", "faces": [SIDE], "appearance": null}),
    );
    assert_eq!(undo_label(&doc), "Clear Appearance of Face of Body1");
    assert_eq!(face_appearances(&doc)[0]["face"], end);
    command(
        &mut doc,
        json!({"cmd": "clear_face_appearances", "uid": "F2.b0"}),
    );
    assert_eq!(undo_label(&doc), "Clear Face Appearances of Body1");
    assert_eq!(face_appearances(&doc), Value::Null);
    assert_eq!(body_appearance(&doc), "steel_satin");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(face_appearances(&doc)[0]["face"], end);

    // Faces that are not there, or are no face names, are refused.
    for (faces, expected) in [
        (
            json!(["F2:side(c9[c1,c2])"]),
            "Body1 has no face F2:side(c9[c1,c2])",
        ),
        (json!(["nonsense"]), "nonsense is no face name"),
        (json!([]), "no faces are given"),
    ] {
        let error = refused(
            &mut doc,
            json!({"cmd": "set_face_appearance", "uid": "F2.b0", "faces": faces,
                   "appearance": "paint_red"}),
        );
        assert!(error.contains(expected), "{error}");
    }
    let error = refused(
        &mut doc,
        json!({"cmd": "set_face_appearance", "uid": "F9.b0", "faces": [SIDE],
               "appearance": "paint_red"}),
    );
    assert!(error.contains("does not exist"), "{error}");

    // Deleting an appearance a face uses gives the face its body's.
    let id = command(
        &mut doc,
        json!({"cmd": "create_appearance", "based_on": "paint_green"}),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    command(
        &mut doc,
        json!({"cmd": "set_face_appearance", "uid": "F2.b0", "faces": [SIDE], "appearance": id}),
    );
    let deleted = command(&mut doc, json!({"cmd": "delete_appearance", "id": id}));
    assert_eq!(deleted["faces"], json!([{"body": "F2.b0", "face": SIDE}]));
    assert_eq!(face_appearances(&doc)[0]["face"], end);
    assert_eq!(face_appearances(&doc).as_array().unwrap().len(), 1);
}

#[test]
fn face_appearances_follow_faces_a_sketch_edit_renames() {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "set_face_appearance", "uid": "F2.b0", "faces": [SIDE],
               "appearance": "paint_red"}),
    );
    // A fillet between c1 and c2 in the sketch: c1's side face now ends on
    // the fillet's arc, so its name changes.
    command(
        &mut doc,
        json!({"cmd": "sketch.fillet", "sketch": "F1", "a": "c1", "b": "c2", "radius": 3}),
    );
    let faces = face_appearances(&doc);
    assert_eq!(faces[0]["face"], SIDE, "the assigned name is kept");
    let now = faces[0]["faces"].as_array().unwrap();
    assert_eq!(now.len(), 1, "{faces}");
    let renamed = now[0].as_str().unwrap();
    assert_ne!(renamed, SIDE);
    assert!(renamed.starts_with("F2:side(c1["), "{renamed}");
    // Undoing the fillet finds the face by its own name again.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(face_appearances(&doc)[0]["faces"], json!([SIDE]));
    // A face that is gone finds nothing (the body keeps the override).
    command(
        &mut doc,
        json!({"cmd": "sketch.remove", "sketch": "F1", "items": ["c1"]}),
    );
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert_eq!(
        file["bodies"][0]["face_appearances"],
        json!({SIDE: "paint_red"}),
        "the override is kept"
    );
    let bodies = query(&doc, "bodies");
    for body in bodies.as_array().unwrap() {
        for look in body["face_appearances"].as_array().into_iter().flatten() {
            assert_eq!(look["faces"], json!([]), "{bodies}");
        }
    }
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(face_appearances(&doc)[0]["faces"], json!([SIDE]));
}

/// `set_face_appearance` of these faces of the block, with more fields.
fn set_faces(faces: &[&str], fields: Value) -> Value {
    let mut set = json!({"cmd": "set_face_appearance", "uid": "F2.b0", "faces": faces});
    set.as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    set
}

/// The names the first face appearance's face has now.
fn found_faces(doc: &Document<MockKernel>) -> Vec<String> {
    serde_json::from_value(face_appearances(doc)[0]["faces"].clone()).unwrap()
}

/// A face a sketch edit renamed is changed and cleared by the name its look
/// was assigned by and by the one it has now, its filament material and its
/// expression with it (mitcad#7455).
#[test]
fn a_renamed_faces_look_is_changed_and_cleared_by_either_name() {
    // The fillet between c1 and c2 renames c1's side face.
    let round = json!({"cmd": "sketch.fillet", "sketch": "F1", "a": "c1", "b": "c2", "radius": 3});
    let mut doc = block();
    let red = json!({"appearance": "paint_red", "filament_material": "pla"});
    command(&mut doc, set_faces(&[SIDE], red));
    command(&mut doc, round.clone());
    let renamed = found_faces(&doc).remove(0);
    assert_ne!(renamed, SIDE);
    let blue = json!({"appearance": "paint_blue"});
    for name in [SIDE, renamed.as_str()] {
        command(&mut doc, set_faces(&[name], blue.clone()));
        assert_eq!(
            face_appearances(&doc),
            json!([{"face": SIDE, "appearance": "paint_blue", "faces": [renamed],
                    "filament_material": "pla"}]),
            "changed by {name}"
        );
        let depth = query(&doc, "document")["undo_depth"].clone();
        command(&mut doc, set_faces(&[name], blue.clone()));
        assert_eq!(query(&doc, "document")["undo_depth"], depth);
        command(&mut doc, json!({"cmd": "undo"}));

        command(&mut doc, set_faces(&[name], json!({"appearance": null})));
        assert_eq!(undo_label(&doc), "Clear Appearance of Face of Body1");
        assert_eq!(face_appearances(&doc), Value::Null, "cleared by {name}");
        assert!(!doc.to_json().contains("face_materials"));
        command(&mut doc, json!({"cmd": "undo"}));
        assert_eq!(face_appearances(&doc)[0]["appearance"], "paint_red");
    }

    // A design in which the face got a second colour beside the first.
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["bodies"][0]["face_appearances"][renamed.as_str()] = json!("paint_green");
    for name in [SIDE, renamed.as_str()] {
        let mut old = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
        command(&mut old, json!({"cmd": "recompute"}));
        assert_eq!(face_appearances(&old).as_array().unwrap().len(), 2);
        command(&mut old, set_faces(&[name], json!({"appearance": null})));
        assert_eq!(face_appearances(&old), Value::Null, "cleared by {name}");
    }

    // An expression: ended, the appearance it gave stays; a colour set by
    // hand ends it too.
    let mut doc = block();
    let bound = json!({"expression": "'paint_red'"});
    command(&mut doc, set_faces(&[SIDE], bound));
    command(&mut doc, round);
    for name in [SIDE, renamed.as_str()] {
        for (change, look) in [
            (json!({"expression": ""}), "paint_red"),
            (blue.clone(), "paint_blue"),
        ] {
            assert!(doc.to_json().contains("face_appearance_exprs"));
            command(&mut doc, set_faces(&[name], change));
            assert!(!doc.to_json().contains("face_appearance_exprs"), "{name}");
            assert_eq!(
                face_appearances(&doc),
                json!([{"face": SIDE, "appearance": look, "faces": [renamed]}])
            );
            command(&mut doc, json!({"cmd": "undo"}));
        }
    }
}

/// Where the name a look was assigned by finds two faces alike, a command on
/// one of them leaves the other its look, and that name alone is refused
/// (mitcad#7455).
#[test]
fn a_look_two_faces_share_after_a_sketch_edit_is_taken_from_the_given_one_only() {
    let mut doc = block();
    let red = json!({"appearance": "paint_red", "filament_material": "pla"});
    command(&mut doc, set_faces(&[SIDE], red));
    // A notch across c1 leaves it in two pieces, each as like the name.
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [8, -5],
               "width": 4, "height": 10}),
    );
    let pieces = found_faces(&doc);
    assert_eq!(pieces.len(), 2, "{pieces:?}");
    let shared = face_appearances(&doc);
    for change in [
        json!({"appearance": null}),
        json!({"appearance": "paint_blue"}),
    ] {
        let error = refused(&mut doc, set_faces(&[SIDE], change));
        assert!(error.contains("several faces"), "{error}");
        assert_eq!(face_appearances(&doc), shared);
    }
    for (given, other) in [(&pieces[0], &pieces[1]), (&pieces[1], &pieces[0])] {
        let look = |face: &String, appearance: &str| {
            json!({"face": face, "appearance": appearance, "faces": [face],
                   "filament_material": "pla"})
        };
        command(&mut doc, set_faces(&[given], json!({"appearance": null})));
        assert_eq!(face_appearances(&doc), json!([look(other, "paint_red")]));
        command(&mut doc, json!({"cmd": "undo"}));

        command(
            &mut doc,
            set_faces(&[given], json!({"appearance": "paint_blue"})),
        );
        let looks = face_appearances(&doc);
        let looks = looks.as_array().unwrap();
        assert_eq!(looks.len(), 2, "{looks:?}");
        assert!(looks.contains(&look(other, "paint_red")), "{looks:?}");
        assert!(looks.contains(&look(given, "paint_blue")), "{looks:?}");
        command(&mut doc, json!({"cmd": "undo"}));
    }
    // Both given: the look goes whole.
    let both = [pieces[0].as_str(), pieces[1].as_str()];
    command(&mut doc, set_faces(&both, json!({"appearance": null})));
    assert_eq!(face_appearances(&doc), Value::Null);
}

#[test]
fn face_appearances_are_saved_and_read_back() {
    let mut doc = block();
    let plain = doc.to_json();
    let before = doc.state().clone();
    command(
        &mut doc,
        json!({"cmd": "set_face_appearance", "uid": "F2.b0", "faces": [SIDE],
               "appearance": "rubber"}),
    );
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        file["bodies"][0]["face_appearances"],
        json!({SIDE: "rubber"})
    );
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(face_appearances(&loaded), face_appearances(&doc));
    // Older files have none.
    let mut old = Document::from_json(&plain, MockKernel::default()).unwrap();
    command(&mut old, json!({"cmd": "recompute"}));
    assert_eq!(face_appearances(&old), Value::Null);
    assert!(!plain.contains("face_appearances"));
    // A name that is no face name is refused.
    let broken = saved.replace(SIDE, "F2:");
    let Err(error) = Document::from_json(&broken, MockKernel::default()) else {
        panic!("a broken face name was read");
    };
    assert!(error.to_string().contains("no face name"), "{error}");
    // The comparison of versions lists the body's change.
    let diff = diff_states(&before, doc.state());
    assert_eq!(diff.bodies.len(), 1, "{:?}", diff.bodies);
}

/// The first bytes of a PNG file and some more: what the model checks of
/// an embedded image.
fn png_bytes() -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend_from_slice(&[0, 0, 0, 13, b'I', b'H', b'D', b'R', 1, 2, 3]);
    bytes
}

#[test]
fn texture_images_are_embedded_and_kept_by_a_copy() {
    let mut doc = block();
    let data = mitcad_model::internal::base64::encode(&png_bytes());
    let sha = mitcad_model::internal::sha256::Sha256::of(&png_bytes()).to_string();
    command(
        &mut doc,
        json!({"cmd": "create_appearance", "id": "checker", "name": "Checker",
               "texture": {"path": "checker.png", "size": [20, 20], "data": data}}),
    );
    let listed = appearance(&doc, "checker").unwrap();
    assert_eq!(
        listed["texture"],
        json!({"path": "checker.png", "size": [20.0, 20.0], "rotation": 0.0,
               "projection": "box", "embedded": true, "image_sha256": sha})
    );
    // A copy keeps the image.
    command(
        &mut doc,
        json!({"cmd": "create_appearance", "id": "checker2", "name": "Checker 2",
               "based_on": "checker"}),
    );
    assert_eq!(
        appearance(&doc, "checker2").unwrap()["texture"]["image_sha256"],
        sha
    );

    // Without the data and `embedded` the texture is the file again.
    command(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "checker",
               "texture": {"path": "checker.png", "size": [40, 10]}}),
    );
    let listed = appearance(&doc, "checker").unwrap();
    assert!(listed["texture"].get("embedded").is_none(), "{listed}");
    assert!(
        doc.query(&json!({"query": "appearance_image", "id": "checker"}).to_string())
            .is_err()
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "checker",
               "texture": {"path": "c.png", "embedded": true}}),
    );
    assert!(error.contains("no embedded image to keep"), "{error}");
    // What is no PNG or JPEG image is refused.
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "checker",
               "texture": {"path": "c.png", "data": mitcad_model::internal::base64::encode(b"GIF89a")}}),
    );
    assert!(error.contains("no PNG or JPEG"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "checker",
               "texture": {"path": "c.png", "data": "not base64!"}}),
    );
    assert!(error.contains("no base64"), "{error}");
}

/// An appearance's class as the `appearances` query lists it.
fn class(doc: &Document<MockKernel>, id: &str) -> Value {
    appearance(doc, id).unwrap()["class"].clone()
}

/// mitcad#1102: an appearance's class. The library's come from their ids
/// and are never written; one of the design's is written only when set,
/// round-trips, and is Other without one.
#[test]
fn an_appearance_class_is_kept_only_when_set() {
    let mut doc = block();
    assert_eq!(class(&doc, "steel_satin"), "metal");
    assert_eq!(class(&doc, "plastic_red"), "plastic");
    assert_eq!(class(&doc, "resin_clear"), "resin");
    assert_eq!(class(&doc, "paint_red"), "other");
    command(
        &mut doc,
        json!({"cmd": "create_appearance", "id": "spool_green", "name": "Spool Green",
               "base_color": [0.0, 0.8, 0.2], "class": "fdm_plastic"}),
    );
    // A copy of a library plastic stores no class: Other until set.
    command(
        &mut doc,
        json!({"cmd": "create_appearance", "id": "red_copy", "name": "Red Copy",
               "based_on": "plastic_red"}),
    );
    assert_eq!(class(&doc, "spool_green"), "fdm_plastic");
    assert_eq!(class(&doc, "red_copy"), "other");
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(file["appearances"][0]["class"], "fdm_plastic");
    assert!(file["appearances"][1].get("class").is_none(), "{file}");
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    assert_eq!(class(&loaded, "spool_green"), "fdm_plastic");
    // Set in the Appearances window: an undo step; Other takes it away.
    command(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "red_copy", "class": "plastic"}),
    );
    assert_eq!(class(&doc, "red_copy"), "plastic");
    assert_eq!(undo_label(&doc), "Edit Appearance Red Copy");
    command(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "red_copy", "class": "other"}),
    );
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert!(file["appearances"][1].get("class").is_none(), "{file}");
    // An unknown class is refused.
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_appearance", "id": "red_copy", "class": "stone"}),
    );
    assert!(error.contains("stone"), "{error}");
}

/// mitcad#1133: a design saved before the library's filament colours and
/// its beech (mitcad#7578), whose own appearances have ids the library has
/// taken since (`filament_red`, `filament_black` named as the library's
/// Filament - Black, `wood_beech` named as its Wood - Beech), opens:
/// each keeps its values under a free id (and a free name where the
/// library's has its name), every reference follows, one warning says so,
/// and the library's Filament - Red is still offered.
#[test]
fn own_appearances_with_ids_the_library_took_open_under_free_ids() {
    const SIDE: &str = "F2:side(c1[c4,c2])";
    let mut doc = block();
    command(
        &mut doc,
        json!([
            {"cmd": "create_appearance", "id": "my_red", "name": "My Red",
             "base_color": [0.1, 0.2, 0.9]},
            {"cmd": "create_appearance", "id": "my_black", "name": "Dark Night",
             "base_color": [0.3, 0.3, 0.3]},
            {"cmd": "create_appearance", "id": "my_beech", "name": "Shop Beech",
             "base_color": [0.8, 0.6, 0.5]},
            {"cmd": "set_body_appearance", "uid": "F2.b0", "expression": "'my_red'"},
            {"cmd": "set_face_appearance", "uid": "F2.b0", "faces": [SIDE], "appearance": "my_black"},
            {"cmd": "create_material", "id": "shop_pla", "name": "Shop PLA", "density": 1.24,
             "appearances": ["my_red", "plastic_black", "my_black", "my_beech"]},
        ]),
    );
    // As a design of an older version wrote them.
    let older = doc
        .to_json()
        .replace("\"my_red\"", "\"filament_red\"")
        .replace("'my_red'", "'filament_red'")
        .replace("\"my_black\"", "\"filament_black\"")
        .replace("\"Dark Night\"", "\"Filament - Black\"")
        .replace("\"my_beech\"", "\"wood_beech\"")
        .replace("\"Shop Beech\"", "\"Wood - Beech\"");
    assert!(older.contains("\"filament_red\""), "{older}");

    let mut loaded = Document::from_json(&older, MockKernel::default())
        .unwrap_or_else(|e| panic!("the design does not open: {e}"));
    command(&mut loaded, json!({"cmd": "recompute"}));
    let warnings = loaded.load_warnings().join("\n");
    let red_warnings = loaded
        .load_warnings()
        .iter()
        .filter(|w| w.contains("filament_red_2"))
        .count();
    assert_eq!(red_warnings, 1, "{warnings}");
    assert!(warnings.contains("filament_black_2"), "{warnings}");
    let free = ["filament_red_2", "filament_black_2", "wood_beech_2"];
    assert_eq!(custom(&loaded), free);
    let red = appearance(&loaded, "filament_red_2").unwrap();
    assert_eq!(red["name"], "My Red");
    assert_eq!(red["base_color"], json!([0.1, 0.2, 0.9]));
    assert_eq!(red["bodies"], json!(["F2.b0"]));
    let black = appearance(&loaded, "filament_black_2").unwrap();
    assert_eq!(black["name"], "Filament - Black (2)");
    assert_eq!(black["base_color"], json!([0.3, 0.3, 0.3]));
    // The own beech keeps its colour and gets no grain it did not have.
    let beech = appearance(&loaded, "wood_beech_2").unwrap();
    assert_eq!(beech["name"], "Wood - Beech (2)");
    assert_eq!(beech["base_color"], json!([0.8, 0.6, 0.5]));
    assert!(beech["texture"].is_null(), "{beech}");
    // The body keeps its colour: its binding follows the new id, as does
    // its face's appearance.
    let body = query(&loaded, "bodies")[0].clone();
    assert_eq!(body["appearance"], "filament_red_2");
    assert_eq!(body["appearance_expr"], "'filament_red_2'");
    assert_eq!(
        body["face_appearances"][0]["appearance"],
        "filament_black_2"
    );
    // The material's list follows.
    let file: Value = serde_json::from_str(&loaded.to_json()).unwrap();
    let material = file["materials"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == "shop_pla")
        .cloned()
        .unwrap();
    assert_eq!(material["appearance"], "filament_red_2");
    assert_eq!(
        material["appearances"],
        json!(["plastic_black", "filament_black_2", "wood_beech_2"])
    );
    // The library's are still offered, unchanged.
    let library_red = appearance(&loaded, "filament_red").unwrap();
    assert_eq!(library_red["library"], true);
    assert_eq!(library_red["name"], "Filament - Red");
    assert_eq!(library_red["class"], "fdm_plastic");
    assert_eq!(library_red["bodies"], json!([]));
    assert_eq!(
        appearance(&loaded, "filament_black").unwrap()["name"],
        "Filament - Black"
    );
    // Saved again, the free ids are the design's from now on.
    let again = Document::from_json(&loaded.to_json(), MockKernel::default()).unwrap();
    assert!(
        again.load_warnings().is_empty(),
        "{:?}",
        again.load_warnings()
    );
    assert_eq!(custom(&again), free);
}
