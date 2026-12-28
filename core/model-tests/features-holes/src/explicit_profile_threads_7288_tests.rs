// SPDX-License-Identifier: MIT
//! A modelled custom thread that gives its profile's diameters (mitcad#7288,
//! GitHub mitcad/Mitcad#2012), with the mock kernel: one turn of 30 mm over
//! a rod 20 mm across and 30 mm long, crests 20, root 10 and 15 at the pitch
//! diameter. The basic size's major diameter, 35 as reported or 20, which
//! leaves the calculated profile no core at that pitch, changes nothing of
//! the thread; the threads query lists both. Without diameters of its own
//! the calculated profile still needs its core. The solids are
//! `cli.explicit_profile_thread_7288`'s, the panel's keeping of the
//! definition the ui-thread-profile test's.

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

const REPORTED: &str = "thread F2:side(c1) pitch 30 diameters 20.0000/10.0000/15.0000 angle 0.000000 right true \
     part None";

fn command(doc: &mut Document<MockKernel>, command: Value) {
    doc.command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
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

/// A rod 20 across and 30 long (Sketch1 F1, Extrude1 F2).
fn rod() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 20}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": "r{c1}"}],
               "extent": {"type": "distance", "distance": 30}, "operation": "new_body"}}),
    );
    doc
}

/// The reported thread's definition with the basic size's `major`, and
/// `extra` fields in place of its own (null: left out).
fn reported(major: f64, extra: Value) -> Value {
    let mut def = json!({"type": "thread", "faces": [{"body": "F2.b0", "face": "F2:side(c1)"}],
        "thread": {"standard": "custom"},
        "custom": {"designation": "M20x30", "major": major, "pitch": 30},
        "diameters": {"major": 20, "minor": 10, "pitch": 15},
        "starts": 1, "radial_clearance": 0, "flank_clearance": 0,
        "modeled": true, "ends": "run_out"});
    for (key, value) in extra.as_object().unwrap() {
        if value.is_null() {
            def.as_object_mut().unwrap().remove(key);
        } else {
            def[key] = value.clone();
        }
    }
    def
}

fn add(def: Value) -> Value {
    json!({"cmd": "add_feature", "def": def})
}

fn edit(def: Value) -> Value {
    json!({"cmd": "edit_feature", "uid": "F3", "def": def})
}

/// The rod with the thread `def` on it (Thread1 F3), made without a fault
/// or a warning.
fn threaded(def: Value) -> Document<MockKernel> {
    let mut doc = rod();
    command(&mut doc, add(def));
    assert_clean(&doc);
    doc
}

fn assert_clean(doc: &Document<MockKernel>) {
    assert_eq!(doc.status(FeatureUid(3)), Some(&FeatureStatus::Ok));
    assert!(
        doc.warnings(FeatureUid(3)).is_empty(),
        "{:?}",
        doc.warnings(FeatureUid(3))
    );
}

fn last_spec(doc: &Document<MockKernel>) -> String {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|s| s.starts_with("thread"))
        .cloned()
        .unwrap_or_default()
}

fn saved_def(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "feature", "uid": "F3"}))["def"].clone()
}

fn listed(doc: &Document<MockKernel>) -> Value {
    let threads = query(doc, json!({"query": "threads"}));
    assert_eq!(threads.as_array().map(Vec::len), Some(1), "{threads}");
    threads[0].clone()
}

#[test]
fn the_given_profile_is_cut_whatever_the_basic_size() {
    for major in [35.0, 20.0] {
        let mut doc = threaded(reported(major, json!({})));
        assert_eq!(last_spec(&doc), REPORTED, "{major}");

        // The basic size apart from the profile that is cut.
        let thread = listed(&doc);
        assert_eq!(thread["major_diameter"], major, "{thread}");
        assert_eq!(thread["pitch"], 30.0, "{thread}");
        assert_eq!(
            thread["profile"],
            json!({"major_diameter": 20.0, "minor_diameter": 10.0, "pitch_diameter": 15.0})
        );
        // (35 - 1.0825 x 30; at 20 there is none.)
        if major > 30.0 {
            let minor = thread["minor_diameter"].as_f64().unwrap();
            assert!((minor - 2.524_047).abs() < 1e-5, "{thread}");
        } else {
            assert!(thread["minor_diameter"].is_null(), "{thread}");
            assert!(thread["pitch_diameter"].is_null(), "{thread}");
        }

        // The definition as the model gives it, sent back unchanged: the
        // same parameters, the same thread.
        let before = saved_def(&doc);
        let parameters = query(&doc, json!({"query": "parameters"}));
        command(&mut doc, edit(before.clone()));
        assert_clean(&doc);
        assert_eq!(saved_def(&doc), before);
        assert_eq!(query(&doc, json!({"query": "parameters"})), parameters);
        assert_eq!(last_spec(&doc), REPORTED);

        // Saved, opened and recomputed.
        let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
        opened.recompute();
        assert_clean(&opened);
        assert_eq!(saved_def(&opened), before);
        assert_eq!(last_spec(&opened), REPORTED);
        assert_eq!(listed(&opened), thread);
    }
}

#[test]
fn each_diameter_follows_its_own_parameter() {
    let mut doc = threaded(reported(20.0, json!({})));
    let names = saved_def(&doc)["diameters"].clone();
    for (key, value, wanted) in [
        ("minor", 9.0, "20.0000/9.0000/15.0000"),
        ("pitch", 14.0, "20.0000/9.0000/14.0000"),
        ("major", 19.0, "19.0000/9.0000/14.0000"),
    ] {
        // The field typed over, the others by their parameters.
        let mut def = saved_def(&doc);
        def["diameters"][key] = json!(format!("{value} mm"));
        command(&mut doc, edit(def));
        assert_eq!(doc.status(FeatureUid(3)), Some(&FeatureStatus::Ok));
        assert_eq!(saved_def(&doc)["diameters"], names, "{key}");
        let spec = last_spec(&doc);
        assert!(spec.contains(wanted), "{key}: {spec}");
    }
    let minor = names["minor"].as_str().unwrap();
    doc.set_parameter(minor, 8.0).unwrap();
    let spec = last_spec(&doc);
    assert!(spec.contains("19.0000/8.0000/14.0000"), "{spec}");
}

#[test]
fn a_calculated_profile_still_needs_its_core() {
    // The implicit 20 mm size at a pitch of 30 mm.
    let mut doc = rod();
    let error = refused(&mut doc, add(reported(20.0, json!({"diameters": null}))));
    assert!(error.contains("leaves no core"), "{error}");
    assert!(error.contains("18.4752 mm"), "{error}");
    // Taking the diameters away from a thread that has them.
    let mut doc = threaded(reported(20.0, json!({})));
    let error = refused(&mut doc, edit(reported(20.0, json!({"diameters": null}))));
    assert!(error.contains("leaves no core"), "{error}");
}

#[test]
fn profiles_that_cannot_be_cut_are_refused() {
    let mut doc = threaded(reported(20.0, json!({})));
    for (extra, wanted) in [
        (
            json!({"diameters": {"major": 20, "minor": 15, "pitch": 10}}),
            "must grow from the minor",
        ),
        (
            json!({"diameters": {"major": 20, "minor": 0, "pitch": 15}}),
            "must grow from the minor",
        ),
        (
            json!({"diameters": {"major": 15, "minor": 10, "pitch": 15}}),
            "must grow from the minor",
        ),
        (
            json!({"custom": {"major": 20, "pitch": 0}}),
            "pitch must be greater than zero",
        ),
        // At a pitch of 4 a flank reaches 2 / tan 30 = 3.46 on the
        // diameter either way of the pitch diameter, not 5 or 4.
        (
            json!({"custom": {"major": 20, "pitch": 4},
                   "diameters": {"major": 20, "minor": 14, "pitch": 15}}),
            "flanks meet before its major diameter",
        ),
        (
            json!({"custom": {"major": 20, "pitch": 4},
                   "diameters": {"major": 20, "minor": 14, "pitch": 18}}),
            "flanks meet before its minor diameter",
        ),
        (json!({"radial_clearance": -1}), "radial clearance"),
    ] {
        let error = refused(&mut doc, edit(reported(20.0, extra.clone())));
        assert!(error.contains(wanted), "{extra}: {error}");
    }
    // Clearances the given profile has no room for fail the feature: 5 mm
    // take all of the root's radius, and the crest is 15 - 5 tan 30 = 12.1
    // mm wide.
    for (extra, wanted) in [
        (json!({"radial_clearance": 5}), "no core"),
        (json!({"flank_clearance": 6}), "leaves no usable tooth"),
    ] {
        command(&mut doc, edit(reported(20.0, extra.clone())));
        let Some(FeatureStatus::Failed(message)) = doc.status(FeatureUid(3)) else {
            panic!("{extra} did not fail");
        };
        assert!(message.contains(wanted), "{extra}: {message}");
    }
    // A parameter that takes the root past the pitch diameter fails it too.
    command(&mut doc, edit(reported(20.0, json!({}))));
    assert_clean(&doc);
    let names = saved_def(&doc)["diameters"].clone();
    doc.set_parameter(names["minor"].as_str().unwrap(), 16.0)
        .unwrap();
    assert!(matches!(
        doc.status(FeatureUid(3)),
        Some(FeatureStatus::Failed(_))
    ));
}

#[test]
fn the_end_chamfer_goes_past_the_given_root() {
    // A tenth of the pitch inside the root, 10 - 3, for either basic size.
    for major in [35.0, 20.0] {
        let doc = threaded(reported(major, json!({"chamfer": "both"})));
        let spec = last_spec(&doc);
        assert!(
            spec.contains("chamfer 45.0000 deg 7.0000"),
            "{major}: {spec}"
        );
        let answer = query(
            &doc,
            json!({"query": "thread_chamfer", "standard": "custom", "major": major, "pitch": 30,
                   "diameters": {"major": 20, "minor": 10, "pitch": 15}}),
        );
        assert_eq!(answer["diameter"], 7.0, "{answer}");
    }
    // A root too thin for it is refused in words.
    let mut doc = rod();
    let thin = json!({"diameters": {"major": 20, "minor": 2, "pitch": 11}, "chamfer": "both"});
    command(&mut doc, add(reported(20.0, thin)));
    let Some(FeatureStatus::Failed(message)) = doc.status(FeatureUid(3)) else {
        panic!("a chamfer past the axis");
    };
    assert!(message.contains("a diameter of its own"), "{message}");
}

#[test]
fn the_thread_profile_query_gives_the_calculated_diameters() {
    let doc = rod();
    let near = |answer: &Value, key: &str, wanted: f64| {
        let value = answer[key].as_f64().unwrap_or(f64::NAN);
        assert!((value - wanted).abs() < 1e-3, "{key} {value}: {answer}");
    };
    let iso = query(
        &doc,
        json!({"query": "thread_profile", "major": 10, "pitch": 1.5}),
    );
    near(&iso, "major_diameter", 10.0);
    near(&iso, "minor_diameter", 8.376);
    near(&iso, "pitch_diameter", 9.026);
    // A trapezoidal screw's root and nut's root with their clearance.
    let mut trapezoidal =
        json!({"query": "thread_profile", "major": 12, "pitch": 3, "basis": "trapezoidal"});
    let screw = query(&doc, trapezoidal.clone());
    near(&screw, "minor_diameter", 8.5);
    trapezoidal["internal"] = json!(true);
    let nut = query(&doc, trapezoidal);
    near(&nut, "major_diameter", 12.5);
    near(&nut, "minor_diameter", 9.0);
    // No core, no diameters to start from but the major one.
    let coarse = query(
        &doc,
        json!({"query": "thread_profile", "major": 20, "pitch": 30}),
    );
    near(&coarse, "major_diameter", 20.0);
    assert!(coarse["minor_diameter"].is_null(), "{coarse}");
    assert!(coarse["pitch_diameter"].is_null(), "{coarse}");
}
