// SPDX-License-Identifier: MIT
//! M36x1 in the ISO metric thread table (mitcad#3908), and a large
//! diameter at a fine pitch as a custom thread, with the mock kernel: the `thread_sizes` query that fills the Thread and
//! Hole panels lists M36x1 after size 36's ISO 261 pitches, M36x4 still
//! first; an M36x1 thread on a Ø36 rod and an M36x1 tapped hole keep their
//! designation, pitch and class through save, reopen and edit, cosmetic
//! and modeled; a custom 36 x 0.75 thread and a custom 45 x 1 tapped hole
//! are cut at their own diameter and pitch. The modeled geometry with the
//! real kernel is in tools/cli/tests/large_fine_threads.json.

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

/// The thread the mock kernel was last asked to model, as it writes it.
fn last_thread_spec(doc: &Document<MockKernel>) -> String {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|s| s.starts_with("thread "))
        .cloned()
        .unwrap_or_default()
}

/// Asserts that the last modeled thread is on `face` at `pitch` with the
/// basic profile's diameters of `major` (D, D1 = D - 5H/4, D2 = D - 3H/4).
fn assert_modeled(doc: &Document<MockKernel>, face: &str, major: f64, pitch: f64) {
    let h = 3f64.sqrt() / 2.0 * pitch;
    let wanted = format!(
        "thread {face} pitch {pitch} diameters {major:.4}/{:.4}/{:.4} angle",
        major - 1.25 * h,
        major - 0.75 * h
    );
    let spec = last_thread_spec(doc);
    assert!(spec.starts_with(&wanted), "{spec}\nwanted {wanted}");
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
/// own (`thread`, `custom`, `modeled`).
fn thread_def(fields: Value) -> Value {
    let mut def = json!({"type": "thread", "faces": [{"body": "F2.b0", "face": SIDE}]});
    for (key, value) in fields.as_object().unwrap() {
        def[key] = value.clone();
    }
    def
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

fn assert_m36x1(thread: &Value, face: &str, class: &str, modeled: bool) {
    for (key, wanted) in [
        ("feature", json!("F3")),
        ("face", json!(face)),
        ("standard", json!("iso_metric")),
        ("designation", json!("M36x1")),
        ("class", json!(class)),
        ("modeled", json!(modeled)),
        ("major_diameter", json!(36.0)),
        ("pitch", json!(1.0)),
    ] {
        assert_eq!(thread[key], wanted, "{key}: {thread}");
    }
    let minor = thread["minor_diameter"].as_f64().unwrap();
    assert!(
        (minor - (36.0 - 1.25 * 3f64.sqrt() / 2.0)).abs() < 1e-9,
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
fn the_panels_size_table_lists_m36x1_after_the_coarse_pitches() {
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
        size("36")["designations"],
        json!(["M36x4", "M36x3", "M36x2", "M36x1.5", "M36x1"])
    );
    // M30x1 and the sizes around 36 are as they were, but for the finer
    // pitches of mitcad#7006.
    assert_eq!(
        size("30")["designations"],
        json!(["M30x3.5", "M30x3", "M30x2", "M30x1.5", "M30x1", "M30x0.75"])
    );
    assert_eq!(size("35")["designations"], json!(["M35x1.5"]));
    assert_eq!(size("38")["designations"], json!(["M38x1.5", "M38x1"]));
    let names: Vec<&str> = sizes.iter().filter_map(|s| s["size"].as_str()).collect();
    let at = names.iter().position(|n| *n == "36").unwrap();
    assert_eq!(names[at - 2..at + 3], ["33", "35", "36", "38", "39"]);
    assert_eq!(table["standards"][0]["default_class_internal"], "6H");
    assert_eq!(table["standards"][0]["default_class_external"], "6g");
    // Custom stays offered for a pitch the table does not have.
    let all = query(&doc, json!({"query": "thread_sizes"}));
    let custom = all["standards"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["standard"] == "custom")
        .cloned()
        .unwrap_or_else(|| panic!("no custom thread: {all}"));
    assert_eq!(custom["custom"], true, "{custom}");
}

#[test]
fn an_m36x1_thread_keeps_its_pitch_through_save_reopen_and_edit() {
    let mut doc = rod(36.0);
    command(
        &mut doc,
        json!({"cmd": "add_feature",
               "def": thread_def(json!({"thread": {"designation": "M36x1", "class": "6g"}}))}),
    );
    assert_eq!(status(&doc, 3), FeatureStatus::Ok);
    assert!(
        doc.warnings(FeatureUid(3)).is_empty(),
        "{:?}",
        doc.warnings(FeatureUid(3))
    );
    assert_m36x1(&listed(&doc), SIDE, "6g", false);

    let mut opened = reopened(&doc);
    assert_eq!(status(&opened, 3), FeatureStatus::Ok);
    let def = query(&opened, json!({"query": "feature", "uid": "F3"}))["def"].clone();
    assert_eq!(def["thread"]["designation"], "M36x1", "{def}");
    assert_eq!(def["thread"]["class"], "6g", "{def}");
    assert_m36x1(&listed(&opened), SIDE, "6g", false);

    // Edited to modeled: cut at 1 mm on the basic profile, and so again
    // after save and reopen.
    command(
        &mut opened,
        json!({"cmd": "edit_feature", "uid": "F3",
               "def": thread_def(json!({"thread": {"designation": "M36x1", "class": "6g"},
                                        "modeled": true}))}),
    );
    assert_eq!(status(&opened, 3), FeatureStatus::Ok);
    assert_m36x1(&listed(&opened), SIDE, "6g", true);
    assert_modeled(&opened, SIDE, 36.0, 1.0);
    let again = reopened(&opened);
    assert_m36x1(&listed(&again), SIDE, "6g", true);
    assert_modeled(&again, SIDE, 36.0, 1.0);

    // The size alone is still the coarse pitch.
    command(
        &mut opened,
        json!({"cmd": "edit_feature", "uid": "F3",
               "def": thread_def(json!({"thread": {"designation": "M36", "class": "6g"},
                                        "modeled": true}))}),
    );
    assert_eq!(listed(&opened)["designation"], "M36x4");
    assert_modeled(&opened, SIDE, 36.0, 4.0);
}

#[test]
fn an_m36x1_tapped_hole_keeps_its_pitch_through_save_reopen_and_edit() {
    let drill = 36.0 - 1.25 * 3f64.sqrt() / 2.0;
    let mut doc = rod(50.0);
    command(
        &mut doc,
        json!({"cmd": "add_feature",
               "def": tapped_hole_def(drill, json!({"designation": "M36x1", "class": "6H",
                                                    "modeled": true}))}),
    );
    assert_eq!(status(&doc, 3), FeatureStatus::Ok);
    let thread = listed(&doc);
    assert_m36x1(&thread, BORE, "6H", true);
    assert_eq!(thread["internal"], true, "{thread}");
    assert_modeled(&doc, BORE, 36.0, 1.0);

    let mut opened = reopened(&doc);
    assert_eq!(status(&opened, 3), FeatureStatus::Ok);
    let def = query(&opened, json!({"query": "feature", "uid": "F3"}))["def"].clone();
    assert_eq!(def["thread"]["designation"], "M36x1", "{def}");
    assert_eq!(def["thread"]["class"], "6H", "{def}");
    assert_m36x1(&listed(&opened), BORE, "6H", true);
    assert_modeled(&opened, BORE, 36.0, 1.0);

    // Edited to another class and cosmetic: the size stays.
    command(
        &mut opened,
        json!({"cmd": "edit_feature", "uid": "F3",
               "def": tapped_hole_def(drill, json!({"designation": "M36x1", "class": "5H"}))}),
    );
    assert_eq!(status(&opened, 3), FeatureStatus::Ok);
    assert_m36x1(&listed(&opened), BORE, "5H", false);
    assert_m36x1(&listed(&reopened(&opened)), BORE, "5H", false);
}

#[test]
fn a_fine_pitch_the_table_does_not_list_is_a_custom_thread() {
    // M36x0.75 is not in the table; Custom takes 36 and 0.75 on the same
    // 60-degree profile, and keeps them through save and reopen.
    let mut doc = rod(36.0);
    let refused = doc.command(
        &json!({"cmd": "add_feature",
                "def": thread_def(json!({"thread": {"designation": "M36x0.75", "class": "6g"}}))})
        .to_string(),
    );
    assert!(refused.is_err() || status(&doc, 3) != FeatureStatus::Ok);
    let mut doc = rod(36.0);
    command(
        &mut doc,
        json!({"cmd": "add_feature",
               "def": thread_def(json!({"thread": {"standard": "custom"},
                                        "custom": {"major": 36, "pitch": 0.75},
                                        "modeled": true}))}),
    );
    assert_eq!(status(&doc, 3), FeatureStatus::Ok);
    assert_modeled(&doc, SIDE, 36.0, 0.75);
    let thread = listed(&doc);
    assert_eq!(thread["standard"], "custom", "{thread}");
    assert_eq!(thread["designation"], "36x0.75", "{thread}");
    assert_eq!(thread["major_diameter"], 36.0, "{thread}");
    assert_eq!(thread["pitch"], 0.75, "{thread}");
    let opened = reopened(&doc);
    assert_eq!(status(&opened, 3), FeatureStatus::Ok);
    assert_modeled(&opened, SIDE, 36.0, 0.75);

    // A custom 45 x 1 tapped hole, bored at its minor diameter: custom
    // still, though the table lists M45x1 (mitcad#7006).
    let mut doc = rod(60.0);
    command(
        &mut doc,
        json!({"cmd": "add_feature",
               "def": tapped_hole_def(44.0, json!({"standard": "custom",
                                                   "custom": {"major": 45, "pitch": 1},
                                                   "modeled": true}))}),
    );
    assert_eq!(status(&doc, 3), FeatureStatus::Ok);
    assert_modeled(&doc, BORE, 45.0, 1.0);
    let thread = listed(&doc);
    assert_eq!(thread["standard"], "custom", "{thread}");
    assert_eq!(thread["internal"], true, "{thread}");
    assert_eq!(thread["major_diameter"], 45.0, "{thread}");
    assert_eq!(thread["pitch"], 1.0, "{thread}");
    let opened = reopened(&doc);
    assert_eq!(status(&opened, 3), FeatureStatus::Ok);
    assert_modeled(&opened, BORE, 45.0, 1.0);
}
