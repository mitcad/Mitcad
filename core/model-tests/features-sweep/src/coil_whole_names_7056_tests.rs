// SPDX-License-Identifier: MIT
//! Whether a coil's faces also have the names of whole faces (mitcad#7056),
//! with the mock kernel: a coil added now has not; one of a design saved
//! before the choice has, also after an edit, another save and a script; and
//! what the names of its faces mean there, by the program that saved the
//! design, in a feature, in a joint and in an appearance.

use serde_json::{Value, json};

use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;
use mitcad_model_api::script_export::export_script;

/// A square coil of `revolutions` turns, a body of its own.
fn coil(revolutions: f64) -> Value {
    json!({"type": "coil", "plane": "xy", "center": [0, 0], "diameter": 40,
        "helix": {"type": "revolutions_and_pitch", "revolutions": revolutions, "pitch": 10},
        "section": "square", "section_size": 4, "operation": "new_body"})
}

fn whole_names(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let answer: Value = serde_json::from_str(
        &doc.query(&json!({"query": "feature", "uid": uid}).to_string())
            .unwrap(),
    )
    .unwrap();
    answer["def"]["whole_names"].clone()
}

/// Whether the last coil the kernel got was to have the whole names.
fn asked(doc: &Document<MockKernel>) -> bool {
    let specs = doc.kernel().specs.borrow();
    let spec = specs.last().expect("a spec");
    assert!(spec.starts_with("coil "), "{spec}");
    spec.ends_with(" whole names")
}

/// The design of a file, opened and built (reading a file evaluates nothing).
fn open(file: &str, kernel: MockKernel) -> Document<MockKernel> {
    let mut doc = Document::from_json(file, kernel).unwrap();
    doc.recompute();
    doc
}

/// The design's file as a program before the choice saved it, with
/// `statistics`.
fn file_before(doc: &Document<MockKernel>, statistics: &Value) -> String {
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    for feature in file["features"].as_array_mut().unwrap() {
        if feature["type"] == "coil" {
            let taken = feature.as_object_mut().unwrap().remove("whole_names");
            assert_eq!(taken, Some(json!(false)));
        }
    }
    file["statistics"] = statistics.clone();
    file.to_string()
}

#[test]
fn a_coil_saved_before_the_choice_keeps_the_whole_names() {
    let mut b = block();
    let uid = b.doc.add_feature(&def(coil(3.0)), None).unwrap().uid;
    assert_eq!(b.doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(whole_names(&b.doc, uid), json!(false));
    assert!(!asked(&b.doc));

    // Opened from a file without it: with the names, which the next save
    // and a script write.
    let file = file_before(&b.doc, &json!({}));
    let mut before = open(&file, MockKernel::default());
    assert_eq!(before.status(uid), Some(&FeatureStatus::Ok));
    assert!(asked(&before));
    assert_eq!(whole_names(&before, uid), json!(true));
    let script = export_script(&before, None).unwrap().script;
    let written: Vec<&Value> = script
        .iter()
        .filter(|step| step["def"]["type"] == "coil")
        .map(|step| &step["def"]["whole_names"])
        .collect();
    assert_eq!(written, [&json!(true)]);
    // An edit that does not give it leaves it so.
    before.edit_feature(uid, &def(coil(4.0))).unwrap();
    assert!(asked(&before));
    assert_eq!(whole_names(&before, uid), json!(true));
    let again = open(&before.to_json(), MockKernel::default());
    assert!(asked(&again));
    // Another coil added to that design has its pieces' names alone.
    let new = before.add_feature(&def(coil(2.0)), None).unwrap().uid;
    assert_eq!(whole_names(&before, new), json!(false));
    assert!(!asked(&before));

    // The design of today opens as it was saved.
    let reopened = open(&b.doc.to_json(), MockKernel::default());
    assert_eq!(whole_names(&reopened, uid), json!(false));
    assert!(!asked(&reopened));
}

/// The last coil of these designs is F3, the shell of its body F4.
const COIL: FeatureUid = FeatureUid(3);
const SHELL: FeatureUid = FeatureUid(4);

/// Gives the coil's faces `F3:start` and `F3:end` these other names.
fn name_ends(kernel: &MockKernel, start: [&str; 2], end: [&str; 2]) {
    let mut aliases = kernel.face_aliases.lock().unwrap();
    for (face, names) in [("F3:start", start), ("F3:end", end)] {
        aliases.insert(face.to_owned(), names.map(str::to_owned).to_vec());
    }
}

/// A kernel that gives the coil's two faces names that a slot across a
/// thread gives: `F3:side0#1` is a piece of the second third on one, and of
/// the whole face the second piece, `F3:side0_whole#1`, is the other.
fn cut_kernel() -> MockKernel {
    let kernel = MockKernel::default();
    name_ends(
        &kernel,
        ["F3:side0#1#0", "F3:side0_whole#0"],
        ["F3:side0#0#1", "F3:side0_whole#1"],
    );
    kernel
}

/// A coil saved with `F3:side0#1` picked as a shell's opening (`feature`)
/// and as a coloured face (`look`), by the program of `statistics`.
fn cut_design(feature: bool, look: bool, statistics: &Value) -> Document<MockKernel> {
    let picked = "F3:side0#1";
    let look = look.then_some(picked);
    design_with(feature.then_some(picked), look, statistics, cut_kernel())
}

fn design_with(
    opening: Option<&str>,
    look: Option<&str>,
    statistics: &Value,
    kernel: MockKernel,
) -> Document<MockKernel> {
    let mut b = block();
    let uid = b.doc.add_feature(&def(coil(3.0)), None).unwrap().uid;
    assert_eq!(uid, COIL);
    // (The mock takes the opening out: a face that the names are not on.)
    let shell = json!({"type": "shell", "body": "F3.b0", "faces": ["F3:side0"], "inside": 0.5});
    assert_eq!(b.doc.add_feature(&def(shell), None).unwrap().uid, SHELL);
    let mut file: Value = serde_json::from_str(&file_before(&b.doc, statistics)).unwrap();
    if let Some(name) = opening {
        file["features"][3]["faces"] = json!([name]);
    }
    if let Some(name) = look {
        let bodies = file["bodies"].as_array_mut().unwrap();
        let body = bodies.iter_mut().find(|b| b["uid"] == "F3.b0").unwrap();
        body["face_appearances"] = json!({name: "paint_red"});
    }
    open(&file.to_string(), kernel)
}

/// The warnings of a feature about names that may be others'.
fn unsure(doc: &Document<MockKernel>, uid: FeatureUid) -> usize {
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    doc.warnings(uid)
        .iter()
        .filter(|w| w.contains("as the coil's faces are built in pieces now"))
        .count()
}

fn opening(doc: &Document<MockKernel>) -> Value {
    let answer: Value = serde_json::from_str(
        &doc.query(&json!({"query": "feature", "uid": SHELL}).to_string())
            .unwrap(),
    )
    .unwrap();
    answer["def"]["faces"].clone()
}

/// The coloured face's stored name and the faces that show it.
fn painted(doc: &Document<MockKernel>) -> Vec<(String, Vec<String>)> {
    doc.face_appearances("F3.b0".parse().unwrap())
        .into_iter()
        .map(|look| (look.face, look.faces))
        .collect()
}

fn auto_fix(doc: &mut Document<MockKernel>, features: &Value) -> Value {
    let command = json!({"cmd": "auto_fix", "features": features});
    serde_json::from_str(&doc.command(&command.to_string()).unwrap()).unwrap()
}

/// The names the coil lists as unsure.
fn unsure_names(doc: &Document<MockKernel>) -> Value {
    let query = json!({"query": "feature", "uid": COIL});
    let answer: Value = serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap();
    answer["def"]["unsure_names"].clone()
}

/// Of a program that saved both kinds of names, or none that is known. (One
/// of today that saved the design once can have copied older features.)
fn unknown() -> [Value; 4] {
    let day = "2026-12-20T10:00:00Z";
    [
        json!({"created": day, "last_saved": day, "last_saved_with": "MitCad 0.96.0"}),
        json!({}),
        json!({"last_saved": "2026-12-20T10:00:00Z", "last_saved_with": "MitCad 0.48.0"}),
        json!({"created": "2026-11-20T10:00:00Z", "last_saved": "2026-12-20T10:00:00Z",
               "last_saved_with": "MitCad 0.96.0"}),
    ]
}

#[test]
fn a_design_from_before_the_pieces_keeps_the_faces_it_was_saved_with() {
    let statistics = json!({"created": "2026-11-20T10:00:00Z",
        "last_saved": "2026-12-20T10:00:00Z", "last_saved_with": "MitCad 0.88.0"});
    let doc = cut_design(true, true, &statistics);
    assert_eq!(unsure(&doc, SHELL) + unsure(&doc, COIL), 0);
    assert_eq!(opening(&doc), json!(["F3:side0_whole#1"]));
    let end = vec!["F3:side0_whole#1".to_owned()];
    assert_eq!(painted(&doc), [("F3:side0_whole#1".to_owned(), end)]);
    // Saved by another program after that, it stays so.
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["statistics"] = unknown()[3].clone();
    let again = open(&file.to_string(), cut_kernel());
    assert_eq!(unsure(&again, SHELL) + unsure(&again, COIL), 0);
    assert_eq!(opening(&again), json!(["F3:side0_whole#1"]));
    assert_eq!(painted(&again), painted(&doc));
}

/// A feature's name that finds another face read the other way: as it is
/// stored, with a warning that Auto Fix, or another face, takes away.
#[test]
fn a_features_name_of_an_unknown_time_is_kept_and_told() {
    for statistics in unknown() {
        let mut doc = cut_design(true, false, &statistics);
        assert_eq!((unsure(&doc, SHELL), unsure(&doc, COIL)), (1, 0));
        assert_eq!(opening(&doc), json!(["F3:side0#1"]));
        // The next save does not lose it, whoever makes it.
        let file = doc.to_json();
        let again = open(&file, cut_kernel());
        assert_eq!(unsure(&again, SHELL), 1);

        // An edit that keeps the face keeps the question; another face ends it.
        let mut picked = open(&file, cut_kernel());
        let shell = |face: &str, inside: f64| {
            def(json!({"type": "shell", "body": "F3.b0", "faces": [face], "inside": inside}))
        };
        picked
            .edit_feature(SHELL, &shell("F3:side0#1", 0.6))
            .unwrap();
        assert_eq!(unsure(&picked, SHELL), 1);
        picked
            .edit_feature(SHELL, &shell("F3:side0#0#1", 0.6))
            .unwrap();
        assert_eq!(unsure(&picked, SHELL), 0);

        let fixed = auto_fix(&mut doc, &json!([SHELL]));
        assert_eq!(fixed["fixed"], 1, "{fixed}");
        assert_eq!(fixed["left"], json!([]));
        assert_eq!(unsure(&doc, SHELL), 0);
        assert_eq!(opening(&doc), json!(["F3:side0#1"]));
        let again = open(&doc.to_json(), cut_kernel());
        assert_eq!(unsure(&again, SHELL), 0);
        doc.undo().unwrap();
        assert_eq!(unsure(&doc, SHELL), 1);
    }
}

/// An appearance's name likewise, told by the coil, as nothing else of the
/// design has warnings of its own for it.
#[test]
fn an_appearances_name_of_an_unknown_time_is_kept_and_told() {
    for statistics in unknown() {
        let mut doc = cut_design(false, true, &statistics);
        assert_eq!((unsure(&doc, COIL), unsure(&doc, SHELL)), (1, 0));
        let before = painted(&doc);
        assert_eq!(before[0].0, "F3:side0#1");
        assert_eq!(before[0].1, ["F3:side0#1#0"]);
        let fixed = auto_fix(&mut doc, &json!([]));
        assert_eq!(fixed["fixed"], 1, "{fixed}");
        assert_eq!(unsure(&doc, COIL), 0);
        assert_eq!(painted(&doc), before);
    }
}

/// A flank that nothing cut is one face with every reading: painted or
/// picked, whoever saved the design, it is told by no one.
#[test]
fn a_painted_flank_without_a_cut_opens_without_a_warning() {
    let picked = "F3:side0#0";
    for statistics in unknown() {
        let kernel = MockKernel::default();
        name_ends(
            &kernel,
            [picked, "F3:side0_whole"],
            ["F3:side1#0", "F3:side1_whole"],
        );
        let doc = design_with(Some(picked), Some(picked), &statistics, kernel);
        assert_eq!((unsure(&doc, COIL), unsure(&doc, SHELL)), (0, 0));
        assert_eq!(
            painted(&doc),
            [(picked.to_owned(), vec![picked.to_owned()])]
        );
        // (They are listed, for a cut that comes.)
        assert_eq!(
            unsure_names(&doc),
            json!([{"feature": "F3", "names": [picked]}, {"feature": "F4", "names": [picked]}])
        );
    }
}

/// The coil's warning is about the bodies as they are after the last
/// feature: it goes and comes with a later one.
#[test]
fn the_coils_warning_follows_the_bodies() {
    let mut doc = cut_design(false, true, &json!({}));
    assert_eq!(unsure(&doc, COIL), 1);
    // Both readings find one face.
    name_ends(
        doc.kernel(),
        ["F3:side0#1#0", "F3:side0_whole#1"],
        ["F3:side0#0#1", "F3:side0_whole#0"],
    );
    doc.add_feature(&def(coil(2.0)), None).unwrap();
    assert_eq!(unsure(&doc, COIL), 0);
    name_ends(
        doc.kernel(),
        ["F3:side0#1#0", "F3:side0_whole#0"],
        ["F3:side0#0#1", "F3:side0_whole#1"],
    );
    doc.add_feature(&def(coil(2.0)), None).unwrap();
    assert_eq!(unsure(&doc, COIL), 1);
}

/// A kernel as [`cut_kernel`] with round faces, whose centres a joint takes.
fn round_kernel() -> MockKernel {
    let kernel = cut_kernel();
    for (face, x) in [
        ("F3:start", 1.0),
        ("F3:side0#1", 1.0),
        ("F3:side0_whole#1", 2.0),
        ("F4:start", 0.0),
    ] {
        let center = [x, 0.0, 0.0];
        let ball = SurfaceGeometry::Sphere {
            center,
            radius: 3.0,
        };
        kernel.surfaces.borrow_mut().insert(face.to_owned(), ball);
    }
    kernel
}

/// A joint's side on a face.
fn origin(occurrence: &str, body: &str, face: &str) -> Value {
    json!({"occurrence": occurrence, "geometry": {"body": body, "face": face}})
}

/// A joint finds its geometry when it is applied, not when it is evaluated:
/// its name is told as another feature's, and Auto Fix keeps it.
#[test]
fn a_joints_name_of_an_unknown_time_is_kept_and_told() {
    let mut doc = Document::new(round_kernel());
    for (name, coils) in [("Plate", 3), ("Pin", 1)] {
        doc.create_component(Some(name), Transform::IDENTITY, true)
            .unwrap();
        for _ in 0..coils {
            doc.add_feature(&def(coil(3.0)), None).unwrap();
        }
        doc.activate_component(ComponentUid::ROOT).unwrap();
    }
    let joint = json!({"cmd": "add_joint", "kind": "rigid",
        "a": origin("Pin:1", "F4.b0", "F4:start"), "b": origin("Plate:1", "F3.b0", "F3:start")});
    let added: Value = serde_json::from_str(&doc.command(&joint.to_string()).unwrap()).unwrap();
    let joint: FeatureUid = added["uid"].as_str().unwrap().parse().unwrap();
    assert_eq!(doc.status(joint), Some(&FeatureStatus::Ok), "{added}");
    for statistics in unknown() {
        let mut file: Value = serde_json::from_str(&file_before(&doc, &statistics)).unwrap();
        let features = file["features"].as_array_mut().unwrap();
        let saved = features
            .iter_mut()
            .find(|f| f["uid"] == joint.to_string())
            .unwrap();
        let text = saved.to_string();
        assert!(text.contains("\"F3:start\""), "{text}");
        *saved = serde_json::from_str(&text.replace("F3:start", "F3:side0#1")).unwrap();
        let mut opened = open(&file.to_string(), round_kernel());
        assert_eq!((unsure(&opened, joint), unsure(&opened, COIL)), (1, 0));
        // Also when a later feature is added to the results there are.
        opened.add_feature(&def(coil(2.0)), None).unwrap();
        assert_eq!(unsure(&opened, joint), 1);
        let fixed = auto_fix(&mut opened, &json!([joint]));
        assert_eq!(fixed["fixed"], 1, "{fixed}");
        assert_eq!(unsure(&opened, joint), 0);
        let again = open(&opened.to_json(), round_kernel());
        assert_eq!(unsure(&again, joint), 0);
    }
}

/// An edit of the coil that says nothing of the unsure names keeps them,
/// also one that gives the choice of its names.
#[test]
fn an_edit_of_the_coil_keeps_the_unsure_names() {
    for whole_names in [None, Some(true)] {
        let mut doc = cut_design(true, false, &json!({}));
        let listed = unsure_names(&doc);
        assert_eq!(listed, json!([{"feature": "F4", "names": ["F3:side0#1"]}]));
        let mut edited = coil(4.0);
        if let Some(whole) = whole_names {
            edited["whole_names"] = json!(whole);
        }
        doc.edit_feature(COIL, &def(edited)).unwrap();
        assert_eq!(unsure_names(&doc), listed, "{whole_names:?}");
        assert_eq!(unsure(&doc, SHELL), 1);
    }
}

#[test]
fn a_choice_given_is_kept() {
    let mut b = block();
    let mut given = coil(3.0);
    given["whole_names"] = json!(true);
    let uid = b.doc.add_feature(&def(given), None).unwrap().uid;
    assert_eq!(whole_names(&b.doc, uid), json!(true));
    assert!(asked(&b.doc));
    // An edit without it keeps it; one with it changes it.
    b.doc.edit_feature(uid, &def(coil(4.0))).unwrap();
    assert_eq!(whole_names(&b.doc, uid), json!(true));
    let mut given = coil(4.0);
    given["whole_names"] = json!(false);
    b.doc.edit_feature(uid, &def(given)).unwrap();
    assert_eq!(whole_names(&b.doc, uid), json!(false));
    assert!(!asked(&b.doc));
}
