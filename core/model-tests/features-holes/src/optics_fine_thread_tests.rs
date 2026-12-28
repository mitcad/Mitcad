// SPDX-License-Identifier: MIT
//! The fine pitches of optics in the ISO metric thread table (mitcad#3869),
//! with the mock kernel: the `thread_sizes` query that fills the Thread and
//! Hole panels lists M30x1, M42x1 and M50x0.75 (and M42x0.75, M48x0.75,
//! M52x0.75, M55x0.75) with each size's coarse pitch still first; a
//! cosmetic M42x1 thread on a Ø42 rod and an M50x0.75 tapped hole keep
//! their designation, pitch and class through save, reopen and edit, and
//! the threads query gives them.

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

/// The rod's round face: circle c1 extruded by Extrude1 (F2).
const SIDE: &str = "F2:side(c1)";
/// The wall of Hole1 (F3) through the rod.
const BORE: &str = "F3:hole0.wall";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn status(doc: &Document<MockKernel>, uid: u64) -> FeatureStatus {
    doc.status(FeatureUid(uid)).cloned().expect("recomputed")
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

/// Thread1 (F3): a cosmetic thread of `thread` on the rod's round face.
fn thread_def(thread: Value) -> Value {
    json!({"type": "thread", "faces": [{"body": "F2.b0", "face": SIDE}], "thread": thread})
}

/// Hole1 (F3): a tapped hole of `thread` drilled at `drill` through the
/// rod along its axis.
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

fn assert_thread(
    thread: &Value,
    face: &str,
    designation: &str,
    class: &str,
    major: f64,
    pitch: f64,
) {
    for (key, wanted) in [
        ("feature", json!("F3")),
        ("face", json!(face)),
        ("standard", json!("iso_metric")),
        ("designation", json!(designation)),
        ("class", json!(class)),
        ("modeled", json!(false)),
        ("major_diameter", json!(major)),
        ("pitch", json!(pitch)),
    ] {
        assert_eq!(thread[key], wanted, "{key}: {thread}");
    }
    let minor = thread["minor_diameter"].as_f64().unwrap();
    assert!(
        (minor - (major - 1.25 * 3f64.sqrt() / 2.0 * pitch)).abs() < 1e-6,
        "{thread}"
    );
}

/// Saved and reopened: the document read back from its file, recomputed.
fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    opened
}

#[test]
fn the_panels_size_table_lists_the_fine_pitches_of_optics_after_the_coarse_ones() {
    let doc = Document::new(MockKernel::default());
    let table = query(
        &doc,
        json!({"query": "thread_sizes", "standard": "iso_metric"}),
    );
    let sizes = table["standards"][0]["sizes"].as_array().unwrap().clone();
    let size = |name: &str| {
        sizes
            .iter()
            .find(|s| s["size"] == name)
            .unwrap_or_else(|| panic!("no size {name}"))
            .clone()
    };
    assert_eq!(
        size("30")["designations"],
        json!(["M30x3.5", "M30x3", "M30x2", "M30x1.5", "M30x1", "M30x0.75"])
    );
    assert_eq!(
        size("42")["designations"],
        json!([
            "M42x4.5", "M42x4", "M42x3", "M42x2", "M42x1.5", "M42x1", "M42x0.75"
        ])
    );
    assert_eq!(
        size("50")["designations"],
        json!(["M50x3", "M50x2", "M50x1.5", "M50x1", "M50x0.75"])
    );
    // M36x1 (mitcad#3908) comes after size 36's coarse pitches. Of the sizes
    // beside it 38 has the 1 mm of ISO 261's clause 5.4 too, finer than its
    // table's 1.5 mm; 35 is left out of the clause (mitcad#7006).
    assert_eq!(
        size("36")["designations"],
        json!(["M36x4", "M36x3", "M36x2", "M36x1.5", "M36x1"])
    );
    assert_eq!(size("35")["designations"], json!(["M35x1.5"]));
    assert_eq!(size("38")["designations"], json!(["M38x1.5", "M38x1"]));
    for (name, first, last) in [
        ("48", "M48x5", "M48x0.75"),
        ("52", "M52x5", "M52x0.75"),
        ("55", "M55x4", "M55x0.75"),
    ] {
        let entry = size(name);
        let designations = entry["designations"].as_array().unwrap();
        assert_eq!(designations.first().unwrap(), first, "{entry}");
        assert_eq!(designations.last().unwrap(), last, "{entry}");
    }
    // No size was added: the sizes around them are as before.
    let names: Vec<&str> = sizes.iter().filter_map(|s| s["size"].as_str()).collect();
    let at = names.iter().position(|n| *n == "42").unwrap();
    assert_eq!(
        names[at - 1..at + 6],
        ["40", "42", "45", "48", "50", "52", "55"]
    );
    let at = names.iter().position(|n| *n == "36").unwrap();
    assert_eq!(names[at - 2..at + 3], ["33", "35", "36", "38", "39"]);
    assert_eq!(table["standards"][0]["default_class_internal"], "6H");
    assert_eq!(table["standards"][0]["default_class_external"], "6g");
}

#[test]
fn an_m42x1_thread_keeps_its_pitch_through_save_reopen_and_edit() {
    let mut doc = rod(42.0);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": thread_def(json!({"designation": "M42x1", "class": "6g"}))}),
    );
    assert_eq!(status(&doc, 3), FeatureStatus::Ok);
    assert!(
        doc.warnings(FeatureUid(3)).is_empty(),
        "{:?}",
        doc.warnings(FeatureUid(3))
    );
    assert_thread(&listed(&doc), SIDE, "M42x1", "6g", 42.0, 1.0);

    let mut opened = reopened(&doc);
    assert_eq!(status(&opened, 3), FeatureStatus::Ok);
    let def = query(&opened, json!({"query": "feature", "uid": "F3"}))["def"].clone();
    assert_eq!(def["thread"]["designation"], "M42x1", "{def}");
    assert_eq!(def["thread"]["class"], "6g", "{def}");
    assert_thread(&listed(&opened), SIDE, "M42x1", "6g", 42.0, 1.0);

    // Edited to the T thread's pitch, then back to the coarse pitch.
    command(
        &mut opened,
        json!({"cmd": "edit_feature", "uid": "F3",
               "def": thread_def(json!({"designation": "M42x0.75", "class": "6g"}))}),
    );
    assert_eq!(status(&opened, 3), FeatureStatus::Ok);
    assert_thread(&listed(&opened), SIDE, "M42x0.75", "6g", 42.0, 0.75);
    let again = reopened(&opened);
    assert_thread(&listed(&again), SIDE, "M42x0.75", "6g", 42.0, 0.75);
    command(
        &mut opened,
        json!({"cmd": "edit_feature", "uid": "F3",
               "def": thread_def(json!({"designation": "M42", "class": "6g"}))}),
    );
    assert_thread(&listed(&opened), SIDE, "M42x4.5", "6g", 42.0, 4.5);
}

#[test]
fn an_m50x0_75_tapped_hole_keeps_its_pitch_through_save_reopen_and_edit() {
    let drill = 50.0 - 1.25 * 3f64.sqrt() / 2.0 * 0.75;
    let mut doc = rod(60.0);
    command(
        &mut doc,
        json!({"cmd": "add_feature",
               "def": tapped_hole_def(drill, json!({"designation": "M50x0.75", "class": "6H"}))}),
    );
    assert_eq!(status(&doc, 3), FeatureStatus::Ok);
    let thread = listed(&doc);
    assert_thread(&thread, BORE, "M50x0.75", "6H", 50.0, 0.75);
    assert_eq!(thread["internal"], true, "{thread}");

    let mut opened = reopened(&doc);
    assert_eq!(status(&opened, 3), FeatureStatus::Ok);
    let def = query(&opened, json!({"query": "feature", "uid": "F3"}))["def"].clone();
    assert_eq!(def["thread"]["designation"], "M50x0.75", "{def}");
    assert_eq!(def["thread"]["class"], "6H", "{def}");
    assert_thread(&listed(&opened), BORE, "M50x0.75", "6H", 50.0, 0.75);

    // Edited to another class: the size stays.
    command(
        &mut opened,
        json!({"cmd": "edit_feature", "uid": "F3",
               "def": tapped_hole_def(drill, json!({"designation": "M50x0.75", "class": "5H"}))}),
    );
    assert_eq!(status(&opened, 3), FeatureStatus::Ok);
    assert_thread(&listed(&opened), BORE, "M50x0.75", "5H", 50.0, 0.75);
    assert_thread(
        &listed(&reopened(&opened)),
        BORE,
        "M50x0.75",
        "5H",
        50.0,
        0.75,
    );
}
