// SPDX-License-Identifier: MIT
//! Preferences › Sketch › Hide a sketch when a feature uses it
//! (mitcad#2393, GitHub mitcad/Mitcad#652): set to None
//! ([`Document::set_used_sketch_hiding`]) a shown planar sketch that a
//! feature starts to use keeps its light bulb on, set in the feature's own
//! undo step; a hidden one stays hidden, sketches already hidden are not
//! touched, and with All features again the default of mitcad#7 applies.
//! Non-construction features (mitcad#3414, GitHub mitcad/Mitcad#1145):
//! the same while construction features (Helix Curve, Plane Along Path)
//! are all that use it; the first other consumer (Extrude) hides it.
//! A used sketch shown again by its light bulb hides again when another
//! feature that hides it starts to use it (mitcad#3605, GitHub
//! mitcad/Mitcad#1215), and only then.

use serde_json::{Value, json};

use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, UsedSketchHiding};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// A feature's `visible` and `visible_set` in the `timeline` query.
fn light_bulb(doc: &Document<MockKernel>, uid: &str) -> (Value, Value) {
    let timeline = query(doc, json!({"query": "timeline"}));
    let feature = timeline["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == uid)
        .unwrap_or_else(|| panic!("{uid} is not in {timeline}"))
        .clone();
    (feature["visible"].clone(), feature["visible_set"].clone())
}

const SHOWN: (Value, Value) = (Value::Bool(true), Value::Bool(false));
const HIDDEN: (Value, Value) = (Value::Bool(false), Value::Bool(false));
const SHOWN_BY_HAND: (Value, Value) = (Value::Bool(true), Value::Bool(true));
const HIDDEN_BY_HAND: (Value, Value) = (Value::Bool(false), Value::Bool(true));

fn set_visible(doc: &mut Document<MockKernel>, uid: &str, visible: bool) {
    command(
        doc,
        json!({"cmd": "set_feature_visible", "uid": uid, "visible": visible}),
    );
}

/// A new sketch on XY with a 60 x 40 rectangle at `corner`: its uid and
/// the rectangle's region.
fn sketch_with_rectangle(doc: &mut Document<MockKernel>, corner: [i32; 2]) -> (String, Value) {
    let sketch = command(doc, json!({"cmd": "sketch.create"}))["uid"]
        .as_str()
        .unwrap()
        .to_owned();
    let added = command(
        doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": corner,
               "width": 60, "height": 40}),
    );
    (sketch, added["region"].clone())
}

fn extrude(doc: &mut Document<MockKernel>, sketch: &str, region: &Value) -> String {
    let added = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": sketch, "region": region}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}),
    );
    added["uid"].as_str().unwrap().to_owned()
}

/// Off: the extruded sketch stays shown, in the extrusion's undo step;
/// undo and redo take the light bulb with it; it is saved as a light bulb
/// set by hand. On again: the next sketch hides when extruded.
#[test]
fn a_shown_sketch_stays_shown_when_extruded_with_the_preference_off() {
    let mut doc = Document::new(MockKernel::default());
    assert_eq!(doc.used_sketch_hiding(), UsedSketchHiding::All);
    doc.set_used_sketch_hiding(UsedSketchHiding::None);
    assert_eq!(doc.used_sketch_hiding(), UsedSketchHiding::None);
    let (first, region) = sketch_with_rectangle(&mut doc, [0, 0]);
    assert_eq!(light_bulb(&doc, &first), SHOWN);

    let extrusion = extrude(&mut doc, &first, &region);
    assert_eq!(light_bulb(&doc, &first), SHOWN_BY_HAND);
    assert_eq!(doc.undo_label(), Some("Add Extrude1"));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(light_bulb(&doc, &first), SHOWN);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(light_bulb(&doc, &first), SHOWN_BY_HAND);

    // Saved and read back as a light bulb set by hand, whatever the
    // preference of the document that reads it.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(file["features"][0]["visible"], true);
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    loaded.recompute();
    assert_eq!(light_bulb(&loaded, &first), SHOWN_BY_HAND);

    // The eye still hides it; then it follows the default, hidden.
    set_visible(&mut doc, &first, false);
    assert_eq!(light_bulb(&doc, &first), HIDDEN);
    // Deleting the last consumer shows it again, as with the preference on.
    command(&mut doc, json!({"cmd": "delete_feature", "uid": extrusion}));
    assert_eq!(light_bulb(&doc, &first), SHOWN);

    // On again: a second sketch hides when extruded.
    doc.set_used_sketch_hiding(UsedSketchHiding::All);
    let (second, region) = sketch_with_rectangle(&mut doc, [100, 0]);
    assert_eq!(light_bulb(&doc, &second), SHOWN);
    extrude(&mut doc, &second, &region);
    assert_eq!(light_bulb(&doc, &second), HIDDEN);
    assert_eq!(light_bulb(&doc, &first), SHOWN);
}

/// Off: a sketch hidden by hand while unused stays hidden when a feature
/// starts to use it (its light bulb goes back to the default, which hides
/// it); a sketch that a feature uses already, hidden as the preference
/// was on, is not touched by turning it off nor by a second consumer.
#[test]
fn hidden_sketches_stay_hidden_with_the_preference_off() {
    let mut doc = Document::new(MockKernel::default());
    let (used, used_region) = sketch_with_rectangle(&mut doc, [0, 0]);
    extrude(&mut doc, &used, &used_region);
    assert_eq!(light_bulb(&doc, &used), HIDDEN);

    doc.set_used_sketch_hiding(UsedSketchHiding::None);
    assert_eq!(light_bulb(&doc, &used), HIDDEN);
    extrude(&mut doc, &used, &used_region);
    assert_eq!(light_bulb(&doc, &used), HIDDEN);

    let (hidden, region) = sketch_with_rectangle(&mut doc, [100, 0]);
    set_visible(&mut doc, &hidden, false);
    assert_eq!(light_bulb(&doc, &hidden), HIDDEN_BY_HAND);
    extrude(&mut doc, &hidden, &region);
    assert_eq!(light_bulb(&doc, &hidden), HIDDEN);
}

/// Off: an edit that moves an extrusion from one sketch to a shown one
/// keeps the new one shown and shows the one it left, by default.
#[test]
fn an_edit_that_takes_another_sketch_keeps_it_shown_with_the_preference_off() {
    let mut doc = Document::new(MockKernel::default());
    let (first, first_region) = sketch_with_rectangle(&mut doc, [0, 0]);
    let (second, second_region) = sketch_with_rectangle(&mut doc, [100, 0]);
    let extrusion = extrude(&mut doc, &first, &first_region);
    assert_eq!(light_bulb(&doc, &first), HIDDEN);

    doc.set_used_sketch_hiding(UsedSketchHiding::None);
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": extrusion, "def": {"type": "extrude",
               "profiles": [{"sketch": second, "region": second_region}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}),
    );
    assert_eq!(light_bulb(&doc, &first), SHOWN);
    assert_eq!(light_bulb(&doc, &second), SHOWN_BY_HAND);
}

/// A new sketch on XY with a 60 x 40 rectangle at `corner` and a line
/// below it: its uid, the rectangle's region and the line.
fn sketch_with_rectangle_and_line(
    doc: &mut Document<MockKernel>,
    corner: [i32; 2],
) -> (String, Value, String) {
    let (sketch, region) = sketch_with_rectangle(doc, corner);
    let made = command(
        doc,
        json!({"cmd": "sketch.add_line", "sketch": sketch,
               "start": [corner[0], corner[1] - 20], "end": [corner[0] + 60, corner[1] - 20]}),
    );
    let line = made["made"][0].as_str().unwrap().to_owned();
    (sketch, region, line)
}

/// A Helix Curve about a sketch line (construction).
fn helix_about(doc: &mut Document<MockKernel>, sketch: &str, line: &str) -> String {
    let added = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "helix_curve",
               "axis": {"sketch": sketch, "curve": line},
               "radius": 10, "pitch": 5, "revolutions": 2}}),
    );
    added["uid"].as_str().unwrap().to_owned()
}

/// A Plane Along Path on a sketch line (construction).
fn plane_along(doc: &mut Document<MockKernel>, sketch: &str, line: &str) -> String {
    let added = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "along_path",
                              "path": {"sketch": sketch, "curve": line}, "distance": 0.5}}}),
    );
    added["uid"].as_str().unwrap().to_owned()
}

/// Each choice on fresh shown sketches: a Helix Curve, a Plane Along Path
/// and an Extrude, each the sketch's first consumer. None keeps all three
/// shown, All features hides all three, Non-construction features keeps
/// the two used by construction features shown and hides the extruded one.
#[test]
fn each_choice_on_helix_curve_plane_along_path_and_extrude() {
    for (hiding, construction, extruded) in [
        (UsedSketchHiding::None, SHOWN_BY_HAND, SHOWN_BY_HAND),
        (UsedSketchHiding::All, HIDDEN, HIDDEN),
        (UsedSketchHiding::NonConstruction, SHOWN_BY_HAND, HIDDEN),
    ] {
        let mut doc = Document::new(MockKernel::default());
        doc.set_used_sketch_hiding(hiding);
        assert_eq!(doc.used_sketch_hiding(), hiding);

        let (helix_sketch, _, line) = sketch_with_rectangle_and_line(&mut doc, [0, 0]);
        assert_eq!(light_bulb(&doc, &helix_sketch), SHOWN);
        helix_about(&mut doc, &helix_sketch, &line);
        assert_eq!(
            light_bulb(&doc, &helix_sketch),
            construction,
            "{hiding:?}: Helix Curve"
        );

        let (plane_sketch, _, line) = sketch_with_rectangle_and_line(&mut doc, [100, 0]);
        plane_along(&mut doc, &plane_sketch, &line);
        assert_eq!(
            light_bulb(&doc, &plane_sketch),
            construction,
            "{hiding:?}: Plane Along Path"
        );

        let (extruded_sketch, region) = sketch_with_rectangle(&mut doc, [200, 0]);
        extrude(&mut doc, &extruded_sketch, &region);
        assert_eq!(
            light_bulb(&doc, &extruded_sketch),
            extruded,
            "{hiding:?}: Extrude"
        );
    }
    assert_eq!(UsedSketchHiding::default(), UsedSketchHiding::All);
    for hiding in UsedSketchHiding::ALL {
        assert_eq!(UsedSketchHiding::from_id(hiding.id()), Some(hiding));
    }
    assert_eq!(
        UsedSketchHiding::from_id("non_construction"),
        Some(UsedSketchHiding::NonConstruction)
    );
    assert_eq!(UsedSketchHiding::from_id("some"), None);
}

/// Non-construction features, the mixed sequence: a Helix Curve keeps its
/// sketch shown, a second construction consumer (Plane Along Path) changes
/// nothing, an Extrude of the same sketch hides it, in its own undo step;
/// Undo and Redo bring the light bulbs back with each step. An unrelated
/// sketch is untouched, a sketch hidden by hand stays hidden, deleting the
/// Extrude while the Helix Curve still uses the sketch leaves it hidden
/// (it shows only when its last consumer goes), and changing the
/// preference rewrites no light bulb.
#[test]
fn construction_keeps_a_sketch_shown_until_another_feature_uses_it() {
    let mut doc = Document::new(MockKernel::default());
    doc.set_used_sketch_hiding(UsedSketchHiding::NonConstruction);
    let (sketch, region, line) = sketch_with_rectangle_and_line(&mut doc, [0, 0]);
    let (unrelated, _) = sketch_with_rectangle(&mut doc, [100, 0]);

    let helix = helix_about(&mut doc, &sketch, &line);
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);
    let plane = plane_along(&mut doc, &sketch, &line);
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);
    let extrusion = extrude(&mut doc, &sketch, &region);
    assert_eq!(light_bulb(&doc, &sketch), HIDDEN);
    assert_eq!(light_bulb(&doc, &unrelated), SHOWN);

    // Undo and Redo, step by step.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(light_bulb(&doc, &sketch), HIDDEN);
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(light_bulb(&doc, &sketch), SHOWN);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);
    command(&mut doc, json!({"cmd": "redo"}));
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(light_bulb(&doc, &sketch), HIDDEN);
    assert_eq!(light_bulb(&doc, &unrelated), SHOWN);

    // Without the Extrude, the construction features still use it: hidden.
    command(&mut doc, json!({"cmd": "delete_feature", "uid": extrusion}));
    assert_eq!(light_bulb(&doc, &sketch), HIDDEN);

    // A sketch hidden by hand stays hidden under a Helix Curve and an
    // Extrude.
    let (hidden, hidden_region, hidden_line) = sketch_with_rectangle_and_line(&mut doc, [200, 0]);
    set_visible(&mut doc, &hidden, false);
    assert_eq!(light_bulb(&doc, &hidden), HIDDEN_BY_HAND);
    helix_about(&mut doc, &hidden, &hidden_line);
    assert_eq!(light_bulb(&doc, &hidden), HIDDEN);
    extrude(&mut doc, &hidden, &hidden_region);
    assert_eq!(light_bulb(&doc, &hidden), HIDDEN);

    // A preference change applies to the next commands only.
    let (kept, _, kept_line) = sketch_with_rectangle_and_line(&mut doc, [300, 0]);
    plane_along(&mut doc, &kept, &kept_line);
    assert_eq!(light_bulb(&doc, &kept), SHOWN_BY_HAND);
    doc.set_used_sketch_hiding(UsedSketchHiding::All);
    assert_eq!(light_bulb(&doc, &kept), SHOWN_BY_HAND);
    assert_eq!(light_bulb(&doc, &unrelated), SHOWN);

    // The first sketch's consumers deleted: hidden while the Plane Along
    // Path still uses it, shown by default when its last consumer goes.
    command(&mut doc, json!({"cmd": "delete_feature", "uid": helix}));
    assert_eq!(light_bulb(&doc, &sketch), HIDDEN);
    command(&mut doc, json!({"cmd": "delete_feature", "uid": plane}));
    assert_eq!(light_bulb(&doc, &sketch), SHOWN);
}

// mitcad#3605 (GitHub mitcad/Mitcad#1215): a used sketch shown again by
// its light bulb hides again when another feature that hides it starts to
// use it.

/// A new sketch on XY with two 60 x 40 rectangles side by side: its uid and
/// the two regions.
fn sketch_with_two_rectangles(doc: &mut Document<MockKernel>, x: i32) -> (String, [Value; 2]) {
    let (sketch, first) = sketch_with_rectangle(doc, [x, 0]);
    let added = command(
        doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [x + 100, 0],
               "width": 60, "height": 40}),
    );
    (sketch, [first, added["region"].clone()])
}

/// The uids of the timeline's features, in order.
fn timeline_uids(doc: &Document<MockKernel>) -> Vec<String> {
    query(doc, json!({"query": "timeline"}))["features"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["uid"].as_str().unwrap().to_owned())
        .collect()
}

fn extrude_def(sketch: &str, region: &Value, distance: i32) -> Value {
    json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
           "extent": {"type": "distance", "distance": distance}, "operation": "new_body"})
}

/// The reported case with All features (the default): the first Extrude
/// of one region hides the sketch; shown again with its eye, the Extrude
/// of another region hides it again, in that Extrude's undo step; Undo
/// brings back the sketch shown by hand without the second Extrude, Redo
/// both. An unrelated sketch shown by hand is untouched.
#[test]
fn a_sketch_shown_again_hides_when_extruded_again() {
    let mut doc = Document::new(MockKernel::default());
    assert_eq!(doc.used_sketch_hiding(), UsedSketchHiding::All);
    let (sketch, regions) = sketch_with_two_rectangles(&mut doc, 0);
    let (other, other_region) = sketch_with_rectangle(&mut doc, [0, 200]);
    extrude(&mut doc, &other, &other_region);
    set_visible(&mut doc, &other, true);
    assert_eq!(light_bulb(&doc, &other), SHOWN_BY_HAND);

    extrude(&mut doc, &sketch, &regions[0]);
    assert_eq!(light_bulb(&doc, &sketch), HIDDEN);
    set_visible(&mut doc, &sketch, true);
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);

    let features = timeline_uids(&doc);
    let second = extrude(&mut doc, &sketch, &regions[1]);
    assert_eq!(light_bulb(&doc, &sketch), HIDDEN);
    assert_eq!(doc.undo_label(), Some("Add Extrude3"));
    assert_eq!(light_bulb(&doc, &other), SHOWN_BY_HAND);

    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(timeline_uids(&doc), features);
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);
    command(&mut doc, json!({"cmd": "redo"}));
    assert!(timeline_uids(&doc).contains(&second));
    assert_eq!(light_bulb(&doc, &sketch), HIDDEN);
    assert_eq!(light_bulb(&doc, &other), SHOWN_BY_HAND);

    // The eye still hides and shows it by hand.
    set_visible(&mut doc, &sketch, true);
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);
    set_visible(&mut doc, &sketch, false);
    assert_eq!(light_bulb(&doc, &sketch), HIDDEN);
}

/// All features: an edit or a recompute that keeps which features use the
/// sketch (another distance, another region of the same sketch, a
/// reorder) keeps it shown by hand; an edit that makes another feature use
/// it hides it, and the sketch that feature left shows by default; undo
/// takes both back. Losing the last consumer shows it as before.
#[test]
fn only_a_new_consumer_hides_a_sketch_shown_by_hand() {
    let mut doc = Document::new(MockKernel::default());
    let (sketch, regions) = sketch_with_two_rectangles(&mut doc, 0);
    let first = extrude(&mut doc, &sketch, &regions[0]);
    let (other, other_region) = sketch_with_rectangle(&mut doc, [0, 200]);
    let moved = extrude(&mut doc, &other, &other_region);
    set_visible(&mut doc, &sketch, true);
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);

    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": first, "def": extrude_def(&sketch, &regions[0], 20)}),
    );
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": first, "def": extrude_def(&sketch, &regions[1], 20)}),
    );
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);
    command(&mut doc, json!({"cmd": "recompute"}));
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);
    command(
        &mut doc,
        json!({"cmd": "reorder_feature", "uid": first, "index": 3}),
    );
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);

    // The other sketch's Extrude takes this sketch's region instead.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": moved, "def": extrude_def(&sketch, &regions[0], 10)}),
    );
    assert_eq!(light_bulb(&doc, &sketch), HIDDEN);
    assert_eq!(light_bulb(&doc, &other), SHOWN);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);
    assert_eq!(light_bulb(&doc, &other), HIDDEN);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(light_bulb(&doc, &sketch), HIDDEN);

    // Shown by hand again; deleting one of two consumers keeps it shown,
    // the last one forgets the light bulb (shown by default).
    set_visible(&mut doc, &sketch, true);
    command(&mut doc, json!({"cmd": "delete_feature", "uid": moved}));
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);
    command(&mut doc, json!({"cmd": "delete_feature", "uid": first}));
    assert_eq!(light_bulb(&doc, &sketch), SHOWN);
}

/// None: a shown sketch stays shown through repeated use, also one shown
/// again by hand after All features hid it.
#[test]
fn a_shown_sketch_stays_shown_through_repeated_use_with_the_preference_off() {
    let mut doc = Document::new(MockKernel::default());
    let (hidden_first, hidden_regions) = sketch_with_two_rectangles(&mut doc, 0);
    extrude(&mut doc, &hidden_first, &hidden_regions[0]);
    assert_eq!(light_bulb(&doc, &hidden_first), HIDDEN);
    set_visible(&mut doc, &hidden_first, true);

    doc.set_used_sketch_hiding(UsedSketchHiding::None);
    let (sketch, regions) = sketch_with_two_rectangles(&mut doc, 300);
    extrude(&mut doc, &sketch, &regions[0]);
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);
    extrude(&mut doc, &sketch, &regions[1]);
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);
    extrude(&mut doc, &sketch, &regions[0]);
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);

    extrude(&mut doc, &hidden_first, &hidden_regions[1]);
    assert_eq!(light_bulb(&doc, &hidden_first), SHOWN_BY_HAND);
}

/// Non-construction features: a construction feature that starts to use a
/// sketch shown by hand keeps it shown, an Extrude hides it, each time.
#[test]
fn only_non_construction_consumers_hide_a_sketch_shown_again() {
    let mut doc = Document::new(MockKernel::default());
    doc.set_used_sketch_hiding(UsedSketchHiding::NonConstruction);
    let (sketch, region, line) = sketch_with_rectangle_and_line(&mut doc, [0, 0]);

    helix_about(&mut doc, &sketch, &line);
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);
    extrude(&mut doc, &sketch, &region);
    assert_eq!(light_bulb(&doc, &sketch), HIDDEN);

    set_visible(&mut doc, &sketch, true);
    plane_along(&mut doc, &sketch, &line);
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);
    extrude(&mut doc, &sketch, &region);
    assert_eq!(light_bulb(&doc, &sketch), HIDDEN);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);
}

/// A preview (kept or cleared), a failed command and a timeline scrub leave
/// the light bulb of a sketch shown by hand as it was.
#[test]
fn previews_failures_and_scrubbing_keep_the_light_bulb() {
    let mut doc = Document::new(MockKernel::default());
    let (sketch, regions) = sketch_with_two_rectangles(&mut doc, 0);
    extrude(&mut doc, &sketch, &regions[0]);
    set_visible(&mut doc, &sketch, true);
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);

    let add = json!({"cmd": "add_feature", "def": extrude_def(&sketch, &regions[1], 10)});
    doc.preview(&add.to_string()).unwrap();
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);
    doc.clear_preview();
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);

    let missing = json!({"cmd": "add_feature",
                         "def": extrude_def(&sketch, &json!("r{c90}"), 10)});
    assert!(doc.preview(&missing.to_string()).is_err());
    assert!(doc.command(&missing.to_string()).is_err());
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);

    command(&mut doc, json!({"cmd": "set_marker", "position": 1}));
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);
    command(&mut doc, json!({"cmd": "set_marker", "position": 2}));
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);
}

/// Non-construction features: a Composite Curve is a curve feature like a
/// Helix Curve, so its sketch stays shown (mitcad#6473).
#[test]
fn a_composite_curve_keeps_its_sketch_shown() {
    let mut doc = Document::new(MockKernel::default());
    doc.set_used_sketch_hiding(UsedSketchHiding::NonConstruction);
    let (sketch, region, line) = sketch_with_rectangle_and_line(&mut doc, [0, 0]);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "composite_curve",
               "curves": [{"sketch": sketch, "curve": line}]}}),
    );
    assert_eq!(light_bulb(&doc, &sketch), SHOWN_BY_HAND);
    extrude(&mut doc, &sketch, &region);
    assert_eq!(light_bulb(&doc, &sketch), HIDDEN);
}
