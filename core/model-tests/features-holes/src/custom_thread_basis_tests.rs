// SPDX-License-Identifier: MIT
//! A custom thread based on a standard, with a designation and a class
//! (mitcad#4503, GitHub mitcad/Mitcad#1546), with the mock kernel: the
//! basis gives the profile's rules (ISO metric as before, Unified, the
//! Whitworth profile with its Rounded Crests and Roots, the trapezoidal one
//! with its crest clearance), the size is always its own major diameter and
//! pitch, and the designation and the class are labels the `threads` query
//! reports. Custom threads saved before keep their definition and texts.
//! The hole callouts' texts are in drawing-views' hole_callout_tests.

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

/// The rod's round face: circle c1 extruded by Extrude1 (F2).
const SIDE: &str = "F2:side(c1)";
/// The wall of Hole1 (F3) in the rod.
const BORE: &str = "F3:hole0.wall";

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

fn status(doc: &Document<MockKernel>) -> FeatureStatus {
    doc.status(FeatureUid(3)).cloned().expect("recomputed")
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

/// A rod of `diameter` 9 long (Sketch1 F1, Extrude1 F2).
fn rod(diameter: f64) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": diameter}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": "r{c1}"}],
               "extent": {"type": "distance", "distance": 9}, "operation": "new_body"}}),
    );
    doc
}

/// Thread1 (F3) on the rod's round face; `fields` are the definition's
/// own (`thread`, `custom`, `modeled`, `rounded`).
fn thread_def(fields: Value) -> Value {
    let mut def = json!({"type": "thread", "faces": [{"body": "F2.b0", "face": SIDE}]});
    for (key, value) in fields.as_object().unwrap() {
        def[key] = value.clone();
    }
    def
}

fn add(def: Value) -> Value {
    json!({"cmd": "add_feature", "def": def})
}

fn edit(def: Value) -> Value {
    json!({"cmd": "edit_feature", "uid": "F3", "def": def})
}

/// Hole1 (F3): a tapped hole of `thread` drilled at `drill` 9 deep into
/// the rod along its axis.
fn tapped_hole_def(drill: f64, thread: Value) -> Value {
    json!({"type": "hole",
           "placement": {"type": "plane", "plane": "xy", "points": [[0, 0, 0]]},
           "diameter": drill, "flip": true,
           "extent": {"type": "distance", "depth": 9}, "thread": thread})
}

/// The one thread the threads query lists.
fn listed(doc: &Document<MockKernel>) -> Value {
    let threads = query(doc, json!({"query": "threads"}));
    assert_eq!(threads.as_array().map(Vec::len), Some(1), "{threads}");
    threads[0].clone()
}

/// The feature's definition as the model keeps it.
fn saved_def(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "feature", "uid": "F3"}))["def"].clone()
}

/// Saved and reopened: the document read back from its file, recomputed.
fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    opened
}

/// Asserts a number of the threads query within 0.000001 mm.
fn assert_near(thread: &Value, key: &str, wanted: f64) {
    let value = thread[key].as_f64().unwrap_or(f64::NAN);
    assert!(
        (value - wanted).abs() < 1e-6,
        "{key} {value}, wanted {wanted}: {thread}"
    );
}

#[test]
fn an_iso_metric_basis_names_the_thread_and_changes_no_geometry() {
    // Case 1: external M10x0.5 6h, left hand.
    let mut doc = rod(10.0);
    let fields = |class: &str, designation: &str| {
        json!({"thread": {"standard": "custom", "class": class, "right_handed": false},
               "custom": {"major": 10, "pitch": 0.5, "designation": designation},
               "modeled": true})
    };
    command(&mut doc, add(thread_def(fields("6h", "M10x0.5"))));
    assert_eq!(status(&doc), FeatureStatus::Ok);
    let thread = listed(&doc);
    assert_eq!(thread["designation"], "M10x0.5", "{thread}");
    assert_eq!(thread["class"], "6h", "{thread}");
    assert_eq!(thread["basis"], "iso_metric", "{thread}");
    assert_eq!(thread["right_handed"], false, "{thread}");
    assert_near(&thread, "major_diameter", 10.0);
    assert_near(&thread, "minor_diameter", 9.458734);
    assert_near(&thread, "pitch_diameter", 9.675240);
    let spec = last_spec(&doc, "thread ");
    assert!(
        spec.starts_with(&format!(
            "thread {SIDE} pitch 0.5 diameters 10.0000/9.4587/9.6752 angle"
        )),
        "{spec}"
    );
    // The 60-degree profile: no other flank angle.
    assert!(!spec.contains("flanks"), "{spec}");

    // The same thread without a designation or a class is cut the same.
    let mut plain = rod(10.0);
    command(
        &mut plain,
        add(thread_def(
            json!({"thread": {"standard": "custom", "right_handed": false},
                              "custom": {"major": 10, "pitch": 0.5}, "modeled": true}),
        )),
    );
    assert_eq!(last_spec(&plain, "thread "), spec);
    assert_eq!(listed(&plain)["designation"], "10x0.5");

    // Only the class changed: no other geometry.
    command(&mut doc, edit(thread_def(fields("4h", "M10x0.5"))));
    assert_eq!(status(&doc), FeatureStatus::Ok);
    assert_eq!(listed(&doc)["class"], "4h");
    assert_eq!(last_spec(&doc, "thread "), spec);

    // Kept through save and reopen.
    let opened = reopened(&doc);
    let def = saved_def(&opened);
    assert_eq!(def["custom"]["designation"], "M10x0.5", "{def}");
    assert_eq!(def["thread"]["class"], "4h", "{def}");
    assert!(def["custom"].get("basis").is_none(), "{def}");
    assert_eq!(listed(&opened)["designation"], "M10x0.5");
    assert_eq!(last_spec(&opened, "thread "), spec);
}

#[test]
fn a_custom_class_is_one_of_its_basis_on_its_side() {
    // Case 5: a tapped hole takes the basis's internal classes only; 6g is
    // refused with the table's words and nothing changes.
    let mut doc = rod(30.0);
    let hole = |class: &str| {
        tapped_hole_def(
            9.0,
            json!({"standard": "custom", "class": class,
                   "custom": {"major": 10, "pitch": 0.5, "designation": "M10x0.5"}}),
        )
    };
    let before = doc.to_json();
    let error = refused(&mut doc, add(hole("6g")));
    assert!(
        error.contains("class 6g is for external threads; use 6H for a hole"),
        "{error}"
    );
    assert_eq!(doc.to_json(), before);
    // With 6H it is made, bored at its basic minor diameter.
    command(&mut doc, add(hole("6H")));
    assert_eq!(status(&doc), FeatureStatus::Ok);
    let spec = last_spec(&doc, "hole ");
    assert!(spec.contains("diameter 9.458734 "), "{spec}");
    let thread = listed(&doc);
    assert_eq!(thread["designation"], "M10x0.5", "{thread}");
    assert_eq!(thread["class"], "6H", "{thread}");
    assert_eq!(thread["internal"], true, "{thread}");

    // Case 4 on a shaft: the Unified basis's 2A, not 2B.
    let mut doc = rod(25.4);
    let unified = |class: &str| {
        thread_def(json!({"thread": {"standard": "custom", "class": class},
                          "custom": {"major": 25.4, "pitch": 25.4 / 32.0,
                                     "basis": "unified", "designation": "1-32 UN"}}))
    };
    command(&mut doc, add(unified("2A")));
    assert_eq!(status(&doc), FeatureStatus::Ok);
    let thread = listed(&doc);
    assert_eq!(thread["designation"], "1-32 UN", "{thread}");
    assert_eq!(thread["basis"], "unified", "{thread}");
    assert_near(&thread, "minor_diameter", 24.540740);
    assert_near(&thread, "pitch_diameter", 24.884444);
    command(&mut doc, edit(unified("2B")));
    assert_eq!(
        status(&doc),
        FeatureStatus::failed("class 2B is for internal threads; use 2A for a shaft")
    );
    // Another basis's class is no class of this one.
    let error = refused(&mut doc, edit(unified("6g")));
    assert!(error.contains("unknown Unified thread class 6g"), "{error}");
}

#[test]
fn a_whitworth_basis_takes_its_profile_and_rounded_crests_and_roots() {
    // Case 2: the RMS thread, 0.8 in, 36 threads per inch.
    let mut doc = rod(20.32);
    let rms = |rounded: bool| {
        thread_def(json!({"thread": {"standard": "custom"},
                          "custom": {"major": 20.32, "pitch": 25.4 / 36.0, "basis": "whitworth",
                                     "designation": "RMS 0.8 in - 36"},
                          "modeled": true, "rounded": rounded}))
    };
    command(&mut doc, add(rms(true)));
    assert_eq!(status(&doc), FeatureStatus::Ok);
    let thread = listed(&doc);
    assert_eq!(thread["designation"], "RMS 0.8 in - 36", "{thread}");
    assert_eq!(thread["basis"], "whitworth", "{thread}");
    assert!(thread["class"].is_null(), "{thread}");
    assert_near(&thread, "minor_diameter", 19.416427);
    assert_near(&thread, "pitch_diameter", 19.868214);
    let spec = last_spec(&doc, "thread ");
    assert!(spec.contains("diameters 20.3200/19.4164/19.8682"), "{spec}");
    assert!(spec.contains("flanks 27.5000 deg"), "{spec}");
    assert!(spec.contains("rounded 0.096893"), "{spec}");
    // Off by default: flat crests and roots.
    command(&mut doc, edit(rms(false)));
    let spec = last_spec(&doc, "thread ");
    assert!(
        spec.contains("flanks 27.5000 deg") && !spec.contains("rounded"),
        "{spec}"
    );
    // An ISO metric basis has no rounded crests and roots.
    let error = refused(
        &mut doc,
        edit(thread_def(json!({"thread": {"standard": "custom"},
                               "custom": {"major": 20.32, "pitch": 0.5},
                               "modeled": true, "rounded": true}))),
    );
    assert!(error.contains("has rounded crests and roots"), "{error}");
}

#[test]
fn a_trapezoidal_basis_is_cut_as_the_tables_size() {
    // Case 3: Tr12x3, outside and inside, as the table's Tr12x3.
    let shaft = |thread: Value| {
        let mut doc = rod(12.0);
        command(&mut doc, add(thread_def(thread)));
        assert_eq!(status(&doc), FeatureStatus::Ok);
        doc
    };
    let custom = shaft(json!({"thread": {"standard": "custom"},
                              "custom": {"major": 12, "pitch": 3, "basis": "trapezoidal",
                                         "designation": "Tr12x3"},
                              "modeled": true}));
    let table = shaft(
        json!({"thread": {"standard": "trapezoidal", "designation": "Tr12x3"},
                             "modeled": true}),
    );
    let spec = last_spec(&custom, "thread ");
    assert!(spec.contains("diameters 12.0000/8.5000/10.5000"), "{spec}");
    assert!(spec.contains("flanks 15.0000 deg"), "{spec}");
    assert_eq!(spec, last_spec(&table, "thread "));
    let thread = listed(&custom);
    assert_eq!(thread["designation"], "Tr12x3", "{thread}");
    assert_near(&thread, "pitch_diameter", 10.5);

    let nut = |thread: Value| {
        let mut doc = rod(30.0);
        command(&mut doc, add(tapped_hole_def(9.0, thread)));
        assert_eq!(status(&doc), FeatureStatus::Ok);
        doc
    };
    let custom = nut(json!({"standard": "custom", "modeled": true,
                            "custom": {"major": 12, "pitch": 3, "basis": "trapezoidal",
                                       "designation": "Tr12x3"}}));
    let table = nut(json!({"standard": "trapezoidal", "designation": "Tr12x3", "modeled": true}));
    let spec = last_spec(&custom, "thread ");
    assert!(spec.starts_with(&format!("thread {BORE} ")), "{spec}");
    assert!(spec.contains("diameters 12.5000/9.0000/10.5000"), "{spec}");
    assert_eq!(spec, last_spec(&table, "thread "));
    assert_eq!(last_spec(&custom, "hole "), last_spec(&table, "hole "));
}

#[test]
fn a_designation_is_only_a_name() {
    // Case 7: `M10x1` at a pitch of 0.5 is cut at 0.5.
    let mut doc = rod(10.0);
    command(
        &mut doc,
        add(thread_def(json!({"thread": {"standard": "custom"},
                              "custom": {"major": 10, "pitch": 0.5, "designation": "  M10x1 "},
                              "modeled": true}))),
    );
    assert_eq!(status(&doc), FeatureStatus::Ok);
    let spec = last_spec(&doc, "thread ");
    assert!(
        spec.starts_with(&format!("thread {SIDE} pitch 0.5 ")),
        "{spec}"
    );
    let thread = listed(&doc);
    assert_eq!(thread["designation"], "M10x1", "{thread}");
    assert_eq!(thread["pitch"], 0.5, "{thread}");
    // Stored without its outer spaces, case kept.
    assert_eq!(saved_def(&doc)["custom"]["designation"], "M10x1");

    // One line of at most 128 characters; a refused one changes nothing.
    let named = |designation: &str| {
        edit(thread_def(json!({"thread": {"standard": "custom"},
                               "custom": {"major": 10, "pitch": 0.5,
                                          "designation": designation}})))
    };
    let error = refused(&mut doc, named("M10\nx0.5"));
    assert!(error.contains("one line of text"), "{error}");
    let error = refused(&mut doc, named(&"x".repeat(129)));
    assert!(error.contains("at most 128 characters"), "{error}");
    assert_eq!(saved_def(&doc)["custom"]["designation"], "M10x1");
    command(&mut doc, named(&"x".repeat(128)));
    assert_eq!(listed(&doc)["designation"], "x".repeat(128));
    // An unknown basis is refused.
    let error = refused(
        &mut doc,
        edit(thread_def(json!({"thread": {"standard": "custom"},
                               "custom": {"major": 10, "pitch": 0.5, "basis": "npt"}}))),
    );
    assert!(error.contains("npt"), "{error}");
}

#[test]
fn a_custom_thread_saved_before_keeps_its_definition_and_texts() {
    // Case 6: a custom thread without a basis, a designation or a class
    // (as saved before mitcad#4503) opens and saves as it was.
    let mut doc = rod(10.0);
    command(
        &mut doc,
        add(thread_def(json!({"thread": {"standard": "custom"},
                              "custom": {"major": 10, "pitch": 0.5}, "modeled": true}))),
    );
    let spec = last_spec(&doc, "thread ");
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let text = file.to_string();
    assert!(!text.contains("\"designation\""), "{text}");
    let opened = reopened(&doc);
    assert_eq!(status(&opened), FeatureStatus::Ok);
    let def = saved_def(&opened);
    let keys: Vec<&String> = def["custom"].as_object().unwrap().keys().collect();
    assert_eq!(keys, ["major", "pitch"], "{def}");
    assert!(def["thread"].get("class").is_none(), "{def}");
    let thread = listed(&opened);
    assert_eq!(thread["designation"], "10x0.5", "{thread}");
    assert_eq!(thread["basis"], "iso_metric", "{thread}");
    assert_eq!(last_spec(&opened, "thread "), spec);
    let again: Value = serde_json::from_str(&opened.to_json()).unwrap();
    assert!(!again.to_string().contains("\"designation\""), "{again}");
}

#[test]
fn the_panels_table_offers_the_bases_with_their_classes() {
    let doc = Document::new(MockKernel::default());
    let all = query(&doc, json!({"query": "thread_sizes", "standard": "custom"}));
    let custom = &all["standards"][0];
    assert_eq!(custom["standard"], "custom", "{all}");
    let bases = custom["bases"].as_array().unwrap();
    let ids: Vec<&str> = bases.iter().filter_map(|b| b["basis"].as_str()).collect();
    assert_eq!(ids, ["iso_metric", "unified", "whitworth", "trapezoidal"]);
    assert_eq!(bases[0]["title"], "ISO Metric profile");
    assert_eq!(bases[2]["title"], "British Standard Whitworth");
    assert!(
        bases[0]["classes_internal"]
            .as_array()
            .unwrap()
            .contains(&json!("6H"))
    );
    assert!(
        bases[1]["classes_external"]
            .as_array()
            .unwrap()
            .contains(&json!("2A"))
    );
    assert_eq!(bases[0]["designation_prefix"], "M");
    assert_eq!(bases[3]["designation_prefix"], "Tr");
    assert!(bases[1]["designation_prefix"].is_null());

    // A chamfer follows the basis's diameters.
    let chamfer = |basis: &str| {
        query(
            &doc,
            json!({"query": "thread_chamfer", "standard": "custom", "basis": basis,
                   "major": 20.32, "pitch": 25.4 / 36.0}),
        )["diameter"]
            .as_f64()
            .unwrap()
    };
    let pitch = 25.4 / 36.0;
    assert!((chamfer("whitworth") - (19.416427 - pitch / 10.0)).abs() < 1e-6);
    let h = 3f64.sqrt() / 2.0 * pitch;
    assert!((chamfer("iso_metric") - (20.32 - 1.25 * h - pitch / 10.0)).abs() < 1e-9);
}
