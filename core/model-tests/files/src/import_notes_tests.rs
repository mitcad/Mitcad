// SPDX-License-Identifier: MIT
//! Import notes on timeline items (the model's `document/import_notes.rs`):
//! a note is information with its message (mitcad#1040), kept in the
//! design file and answered in the timeline and by scripts.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::placeholder::BUILDS_NOTHING;
use mitcad_model::test_support::{block, def, top_edge};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::{DocumentApi, ScriptApi};

const STANDS_IN: &str = "Stands in for Extrude5 (its result is not in the file's history)";

fn item(doc: &Document<MockKernel>, name: &str) -> Value {
    let timeline: Value =
        serde_json::from_str(&doc.query(r#"{"query": "timeline"}"#).unwrap()).unwrap();
    timeline["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == name)
        .cloned()
        .unwrap_or_else(|| panic!("no {name} in {timeline}"))
}

#[test]
fn an_import_note_is_information_with_its_message() {
    let mut b = block();
    b.doc
        .set_import_notes(&[(b.extrude, STANDS_IN.to_owned())])
        .unwrap();
    // Information (mitcad#1040): the feature stays ok, its level is info,
    // the note its notice; `error` carries only a failure.
    let extrude = item(&b.doc, "Extrude1");
    assert_eq!(extrude["status"], "ok");
    assert_eq!(extrude["level"], "info");
    assert_eq!(extrude["error"], Value::Null);
    assert_eq!(
        extrude["notices"],
        json!([{"level": "info", "message": STANDS_IN, "target": b.extrude.to_string()}])
    );
    assert_eq!(extrude["import"], STANDS_IN);
    assert_eq!(item(&b.doc, "Sketch1")["status"], "ok");
    assert_eq!(item(&b.doc, "Sketch1")["level"], Value::Null);
    assert!(item(&b.doc, "Sketch1").get("notices").is_none());
    assert!(item(&b.doc, "Sketch1").get("import").is_none());
    let feature: Value = serde_json::from_str(
        &b.doc
            .query(&json!({"query": "feature", "uid": b.extrude}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(feature["status"], "ok");
    assert_eq!(feature["level"], "info");
    assert_eq!(feature["notices"], extrude["notices"]);
    assert_eq!(feature["import"], STANDS_IN);
    // Scripts see it as the timeline does.
    let script = json!([{"expect": {"feature": "Extrude1", "status": "ok",
                                    "error_contains": "Stands in for Extrude5"}}]);
    b.doc.run_script(&script.to_string()).unwrap();
    // An undo step; an empty note removes it.
    b.doc.undo();
    assert_eq!(b.doc.import_note(b.extrude), None);
    assert_eq!(item(&b.doc, "Extrude1")["level"], Value::Null);
    b.doc.redo();
    assert_eq!(b.doc.import_note(b.extrude), Some(STANDS_IN));
    b.doc
        .set_import_notes(&[(b.extrude, String::new())])
        .unwrap();
    assert_eq!(b.doc.import_note(b.extrude), None);
    assert_eq!(item(&b.doc, "Extrude1")["level"], Value::Null);
    assert!(
        b.doc
            .set_import_notes(&[("F99".parse().unwrap(), "x".to_owned())])
            .is_err()
    );
}

#[test]
fn a_placeholder_is_suppressed_and_builds_nothing() {
    let mut b = block();
    let added = b
        .doc
        .add_import_placeholder(
            Some("Extrude2"),
            "ExtrudeFeature",
            "Suppressed in the file",
            None,
        )
        .unwrap();
    assert_eq!(added.name, "Extrude2");
    let placeholder = item(&b.doc, "Extrude2");
    assert_eq!(placeholder["type"], "placeholder");
    assert_eq!(placeholder["suppressed"], true);
    assert_eq!(placeholder["status"], "suppressed");
    // A state is not a severity: its note is information.
    assert_eq!(placeholder["error"], Value::Null);
    assert_eq!(placeholder["level"], "info");
    assert_eq!(
        placeholder["notices"][0]["message"],
        "Suppressed in the file"
    );
    assert_eq!(b.doc.bodies().len(), 1);
    // Unsuppressed it still builds nothing, and says so: a warning, then
    // the note.
    b.doc.set_suppressed(added.uid, false).unwrap();
    let placeholder = item(&b.doc, "Extrude2");
    assert_eq!(placeholder["status"], "warning");
    assert_eq!(placeholder["level"], "warning");
    assert_eq!(placeholder["error"], Value::Null);
    assert_eq!(
        placeholder["notices"],
        json!([
            {"level": "warning", "message": BUILDS_NOTHING, "target": added.uid.to_string()},
            {"level": "info", "message": "Suppressed in the file",
             "target": added.uid.to_string()}
        ])
    );
    assert_eq!(b.doc.bodies().len(), 1);
    // Features may share a name (mitcad#1107): the item's name is kept;
    // without one it gets the default (the second placeholder's).
    let other = b
        .doc
        .add_import_placeholder(Some("Extrude1"), "", "Failed in the file", None)
        .unwrap();
    assert_eq!(other.name, "Extrude1");
    let unnamed = b
        .doc
        .add_import_placeholder(Some(" "), "", "Failed in the file", None)
        .unwrap();
    assert_eq!(unnamed.name, "Placeholder3");
}

#[test]
fn joins_use_the_join_tolerance_an_importer_set() {
    let mut b = block();
    let join = mitcad_model::test_support::extrude(b.sketch, &[&b.region], 5.0, "join", &[]);
    b.doc.add_feature(&join, None).unwrap();
    // The model's own joins are exact.
    assert_eq!(b.doc.join_tolerance(), None);
    assert_eq!(b.doc.kernel().count("join_within"), 0);
    assert!(b.doc.kernel().count("join") > 0);
    // Set: the join is evaluated again, within the tolerance; the new
    // body is not (it joins nothing).
    let extrusions = b.doc.kernel().count("extrude");
    b.doc.set_join_tolerance(Some(0.01)).unwrap();
    assert_eq!(b.doc.join_tolerance(), Some(0.01));
    assert_eq!(b.doc.kernel().count("join_within"), 1);
    assert_eq!(b.doc.kernel().count("extrude"), extrusions + 1);
    assert!(
        b.doc
            .kernel()
            .specs
            .borrow()
            .contains(&"join within 0.01".to_owned())
    );
    // Unchanged: nothing is evaluated.
    b.doc.set_join_tolerance(Some(0.01)).unwrap();
    assert_eq!(b.doc.kernel().count("join_within"), 1);
    assert!(b.doc.set_join_tolerance(Some(0.0)).is_err());
    assert!(b.doc.set_join_tolerance(Some(f64::NAN)).is_err());
    // The design file keeps it; files without it have none.
    let text = b.doc.to_json();
    let saved: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(saved["join_tolerance"], 0.01);
    let mut reopened = Document::from_json(&text, MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.join_tolerance(), Some(0.01));
    assert_eq!(reopened.kernel().count("join_within"), 1);
    assert_eq!(reopened.to_json(), text);
    // An undo step takes it back.
    b.doc.undo();
    assert_eq!(b.doc.join_tolerance(), None);
    assert!(
        serde_json::from_str::<Value>(&b.doc.to_json())
            .unwrap()
            .get("join_tolerance")
            .is_none()
    );
    let mut bad = saved;
    bad["join_tolerance"] = json!(-1.0);
    assert!(Document::from_json(&bad.to_string(), MockKernel::default()).is_err());
}

#[test]
fn a_combine_s_join_unites_within_the_join_tolerance() {
    // (mitcad#397) Exact for the model's own designs; within the
    // tolerance an importer set.
    let mut b = block();
    let other = mitcad_model::test_support::extrude(b.sketch, &[&b.region], 5.0, "new_body", &[]);
    let tool = b.doc.add_feature(&other, None).unwrap().uid;
    let combine = mitcad_model::test_support::def(json!({"type": "combine", "target": "F2.b0",
        "tools": [format!("{tool}.b0")], "operation": "join"}));
    b.doc.add_feature(&combine, None).unwrap();
    assert_eq!(b.doc.kernel().count("unite_within"), 0);
    assert_eq!(b.doc.kernel().count("unite"), 1);
    b.doc.set_join_tolerance(Some(0.01)).unwrap();
    assert_eq!(b.doc.kernel().count("unite_within"), 1);
    assert!(
        b.doc
            .kernel()
            .specs
            .borrow()
            .contains(&"unite within 0.01".to_owned())
    );
}

#[test]
fn import_notes_survive_save_and_reopen() {
    let mut b = block();
    b.doc
        .set_import_notes(&[(b.extrude, STANDS_IN.to_owned())])
        .unwrap();
    b.doc
        .add_import_placeholder(
            Some("Fillet2"),
            "FilletFeature",
            "Suppressed in the file",
            None,
        )
        .unwrap();
    let text = b.doc.to_json();
    let saved: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(saved["features"][1]["import_note"], STANDS_IN);
    assert_eq!(saved["features"][2]["type"], "placeholder");
    assert!(saved["features"][0].get("import_note").is_none());
    let mut reopened = Document::from_json(&text, MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(item(&reopened, "Extrude1")["status"], "ok");
    assert_eq!(item(&reopened, "Extrude1")["level"], "info");
    assert_eq!(item(&reopened, "Extrude1")["import"], STANDS_IN);
    assert_eq!(item(&reopened, "Fillet2")["status"], "suppressed");
    assert_eq!(
        item(&reopened, "Fillet2")["notices"][0]["message"],
        "Suppressed in the file"
    );
    assert_eq!(reopened.to_json(), text);
}

#[test]
fn an_edit_that_builds_clears_the_note() {
    let mut b = block();
    b.doc
        .set_import_notes(&[(b.extrude, STANDS_IN.to_owned())])
        .unwrap();
    // Renaming is no edit of the definition.
    b.doc.rename_feature(b.extrude, "Pad").unwrap();
    assert_eq!(item(&b.doc, "Pad")["level"], "info");
    // A dimension that makes it fail keeps the note under the error.
    b.doc.set_parameter("d3", 0.0).unwrap();
    assert_eq!(item(&b.doc, "Pad")["status"], "error");
    assert_eq!(item(&b.doc, "Pad")["level"], "error");
    assert_eq!(item(&b.doc, "Pad")["notices"][0]["level"], "error");
    assert_eq!(item(&b.doc, "Pad")["notices"][1]["level"], "info");
    assert_eq!(b.doc.import_note(b.extrude), Some(STANDS_IN));
    // One that builds clears it; undo brings it back.
    b.doc.set_parameter("d3", 25.0).unwrap();
    assert_eq!(item(&b.doc, "Pad")["status"], "ok");
    assert_eq!(b.doc.import_note(b.extrude), None);
    b.doc.undo();
    assert_eq!(b.doc.import_note(b.extrude), Some(STANDS_IN));
    // An edit of the definition that builds clears it too.
    let def = json!({"type": "extrude",
        "profiles": [{"sketch": b.sketch, "region": b.region}],
        "extent": {"type": "distance", "distance": 30}, "operation": "new_body"});
    b.doc
        .command(&json!({"cmd": "edit_feature", "uid": b.extrude, "def": def}).to_string())
        .unwrap();
    assert_eq!(item(&b.doc, "Pad")["status"], "ok");
    assert_eq!(b.doc.import_note(b.extrude), None);
    // Deleting the feature drops its note.
    b.doc.undo();
    b.doc.delete_feature(b.extrude, false).unwrap();
    assert_eq!(b.doc.import_notes().count(), 0);
}

/// mitcad#5379 (GitHub mitcad/Mitcad#1731): an import's stand-in at the end
/// of the timeline, a base feature that replaces Body1 with the file's
/// body, masks an edit before it. Its note stays information until an edit
/// rebuilds Body1 before it; then it warns that changes before it do not
/// show, until undo. An edit that rebuilds nothing before it leaves it
/// information.
#[test]
fn a_stand_in_warns_when_it_masks_an_edit_before_it() {
    const STAND_IN: &str = "Stands in for Extrude28 (its sketch has no profiles)";
    const MASKS: &str = "Replaces the bodies of earlier features: changes before it do not show";
    let b = block();
    let brep = serde_json::to_value(mitcad_model::features::Brep::new(b"6 box".to_vec())).unwrap();
    let mut saved: Value = serde_json::from_str(&b.doc.to_json()).unwrap();
    saved["features"].as_array_mut().unwrap().push(json!({
        "uid": "F3", "name": "Base1", "type": "base", "bodies": [{"brep": brep}],
        "replaces": [b.body.to_string()]
    }));
    let mut doc = Document::from_json(&saved.to_string(), MockKernel::default()).unwrap();
    doc.recompute();
    let stand_in: mitcad_model::FeatureUid = "F3".parse().unwrap();
    doc.set_import_notes(&[(stand_in, STAND_IN.to_owned())])
        .unwrap();
    assert_eq!(item(&doc, "Base1")["status"], "ok");
    assert_eq!(item(&doc, "Base1")["level"], "info");
    // A sketch after it: nothing before it is rebuilt.
    doc.add_sketch(mitcad_model::features::SketchPlane::Xy)
        .unwrap();
    assert_eq!(item(&doc, "Base1")["level"], "info");
    // Extrude1's distance: Body1 is built again before the stand-in.
    doc.set_parameter("d3", 30.0).unwrap();
    let base = item(&doc, "Base1");
    assert_eq!(base["status"], "warning", "{base}");
    assert_eq!(base["level"], "warning", "{base}");
    assert_eq!(
        base["notices"],
        json!([{"level": "warning", "message": MASKS, "target": "F3"},
               {"level": "info", "message": STAND_IN, "target": "F3"}])
    );
    assert_eq!(doc.import_note(stand_in), Some(STAND_IN));
    // Only the stand-in warns.
    assert_eq!(item(&doc, "Extrude1")["level"], Value::Null);
    // It keeps warning through another edit, and undo takes it back.
    doc.set_parameter("d3", 35.0).unwrap();
    assert_eq!(item(&doc, "Base1")["level"], "warning");
    doc.undo();
    doc.undo();
    assert_eq!(item(&doc, "Base1")["level"], "info");
    assert!(
        item(&doc, "Base1")["notices"]
            .to_string()
            .find(MASKS)
            .is_none()
    );
}

#[test]
fn an_importer_s_chamfers_keep_the_strips_their_exact_size_leaves() {
    // mitcad#5849: a bevel at its exact size that goes past a narrow face
    // keeps the strip of that face it leaves where an importer set the
    // document's join tolerance, as the file's body has it; the model's own
    // designs take it away with the face (mitcad#1783).
    let mut b = block();
    b.doc
        .add_feature(
            &def(json!({"type": "chamfer", "body": "F2.b0",
                        "edges": [top_edge(b.extrude, 1, &b.region, 0)],
                        "size": {"type": "equal_distance", "distance": 2.0}})),
            None,
        )
        .unwrap();
    assert_eq!(item(&b.doc, "Chamfer1")["status"], "ok");
    assert_eq!(b.doc.kernel().count("chamfer_keeping_strips"), 0);
    assert!(b.doc.kernel().count("chamfer") > 0);
    // Set: the chamfer is evaluated again, keeping strips 1e-5 mm wide and
    // wider.
    b.doc.set_join_tolerance(Some(0.01)).unwrap();
    assert_eq!(b.doc.kernel().count("chamfer_keeping_strips"), 1);
    assert_eq!(*b.doc.kernel().kept_strips.borrow(), vec![1e-5]);
    assert_eq!(item(&b.doc, "Chamfer1")["status"], "ok");
    // Taken back: the chamfer is the model's own again.
    b.doc.undo();
    assert_eq!(b.doc.join_tolerance(), None);
    assert_eq!(b.doc.kernel().count("chamfer_keeping_strips"), 1);
}

#[test]
fn an_importer_s_contact_line_fillets_keep_what_the_file_s_bodies_have() {
    // mitcad#5974: a fillet on the contact line in an importer's document
    // (its join tolerance set, as the `.f3d` import's) is built as an
    // importer's, which keeps a result whose edges end off their vertices
    // and says so; the model's own fillets, on the contact line or the
    // middle line, refuse such a result.
    let mut b = block();
    let edge = top_edge(b.extrude, 1, &b.region, 0);
    let added = b
        .doc
        .add_feature(
            &def(json!({"type": "fillet", "body": "F2.b0", "edges": [edge],
                        "radius": 2.0, "narrow_face_ride": "contact_line"})),
            None,
        )
        .unwrap();
    assert_eq!(item(&b.doc, "Fillet1")["status"], "ok");
    assert_eq!(b.doc.kernel().count("fillet_as_imported"), 0);
    // Set: evaluated again, as an importer's.
    b.doc.set_join_tolerance(Some(0.01)).unwrap();
    assert_eq!(b.doc.kernel().count("fillet_as_imported"), 1);
    assert_eq!(item(&b.doc, "Fillet1")["status"], "ok");
    // On the middle line it is the model's own fillet, also there.
    b.doc
        .edit_feature(
            added.uid,
            &def(json!({"type": "fillet", "body": "F2.b0", "edges": [edge],
                        "radius": 2.0, "narrow_face_ride": "middle_line"})),
        )
        .unwrap();
    assert_eq!(item(&b.doc, "Fillet1")["status"], "ok");
    assert_eq!(b.doc.kernel().count("fillet_as_imported"), 1);
}
