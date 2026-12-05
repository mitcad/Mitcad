// SPDX-License-Identifier: MIT
//! A drag starts where the occurrences are shown and a release keeps where
//! the drag showed them (mitcad#3345, GitHub mitcad/Mitcad#1126: a limited
//! slider whose side a later feature had moved off it jumped on the first
//! preview, and a release that succeeded came back where it started).
//!
//! A stem (a link without bodies) slides on a fixed point of the root along
//! z, between -3.6 and 0 mm, so its height is the slide's value; a cap is
//! held 4 mm above it by a constraint set of three plane alignments the same
//! way round, so it moves with the stem.
//!
//! - Where every joint and row holds, a drag without travel moves nothing,
//!   a small one follows the slide, and its release recomputes to the
//!   preview with one undo step; a drag past the limit stops there.
//! - Where a later feature (here a captured position) moved the stem off
//!   the slider, the preview and the release are refused, naming the
//!   slider, and nothing moves: no undo step, every occurrence where it was.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::ids::OccurrenceUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::{DocumentApi, ScriptApi};

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn translation(doc: &Document<MockKernel>, o: OccurrenceUid) -> Vec3 {
    doc.placement(o).unwrap().translation
}

fn assert_at(found: Vec3, wanted: Vec3, what: &str) {
    assert!(
        (0..3).all(|i| (found[i] - wanted[i]).abs() < 1e-6),
        "{what}: {found:?}, not {wanted:?}"
    );
}

/// The stem on its slider and the cap held to it.
struct Rig {
    doc: Document<MockKernel>,
    stem: OccurrenceUid,
    cap: OccurrenceUid,
    /// The slider's uid, as the answers' `values` key it.
    slider: String,
}

fn rig() -> Rig {
    let mut doc = Document::new(MockKernel::default());
    let (_, stem) = doc
        .create_component(Some("Stem"), Transform::translation([0.0; 3]), false)
        .unwrap();
    let (_, cap) = doc
        .create_component(Some("Cap"), Transform::translation([0.0, 0.0, 4.0]), false)
        .unwrap();
    let added = run(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "slider",
               "a": {"occurrence": "Stem:1", "geometry": {"point": [0.0, 0.0, 0.0]}},
               "b": {"geometry": {"point": [0.0, 0.0, 0.0]}},
               "limits": {"tz": {"min": -3.6, "max": 0.0}}}),
    );
    assert_eq!(added["error"], Value::Null, "{added}");
    let slider = added["uid"].as_str().unwrap().to_owned();
    let row = |plane: &str, offset: f64| {
        json!({"type": "align", "flip": true, "offset": offset,
               "a": {"occurrence": "Cap:1", "geometry": plane},
               "b": {"occurrence": "Stem:1", "geometry": plane}})
    };
    let set = run(
        &mut doc,
        json!({"cmd": "add_constraint_set",
               "rows": [row("xz", 0.0), row("yz", 0.0), row("xy", 4.0)]}),
    );
    assert_eq!(set["error"], Value::Null, "{set}");
    let rig = Rig {
        doc,
        stem,
        cap,
        slider,
    };
    assert_at(translation(&rig.doc, stem), [0.0; 3], "the stem");
    assert_at(translation(&rig.doc, cap), [0.0, 0.0, 4.0], "the cap");
    rig
}

fn joint_drag(doc: &Document<MockKernel>, from: Vec3, to: Vec3) -> Result<Value, String> {
    let text = json!({"query": "joint_drag", "occurrence": "Cap:1",
                      "point": from, "target": to})
    .to_string();
    doc.query(&text)
        .map(|answer| serde_json::from_str(&answer).unwrap())
        .map_err(|e| e.to_string())
}

/// The transform a preview gives an occurrence, None when it does not
/// move it.
fn previewed(answer: &Value, o: OccurrenceUid) -> Option<[f64; 3]> {
    let placement = answer["placements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["occurrence"] == o.to_string())?;
    let rows = placement["transform"].as_array().unwrap();
    Some(std::array::from_fn(|i| rows[i][3].as_f64().unwrap()))
}

#[test]
fn a_drag_starts_where_the_components_are_and_its_release_keeps_the_preview() {
    let mut rig = rig();
    let top = [0.0, 0.0, 4.0];

    // No travel: nothing moves.
    let still = joint_drag(&rig.doc, top, top).unwrap();
    for o in [rig.stem, rig.cap] {
        if let Some(at) = previewed(&still, o) {
            assert_at(at, translation(&rig.doc, o), "a drag without travel");
        }
    }

    // 1 mm down: the slide follows, the cap with the stem.
    let down = [0.0, 0.0, 3.0];
    let preview = joint_drag(&rig.doc, top, down).unwrap();
    let slide = preview["values"][&rig.slider]["tz"].as_f64().unwrap();
    assert!((slide + 1.0).abs() < 1e-6, "{preview}");
    let cap_shown = previewed(&preview, rig.cap).expect("the cap moves");
    assert_at(cap_shown, down, "the cap's preview");

    // The release recomputes to the preview, in one undo step.
    let depth = rig.doc.undo_depth();
    run(
        &mut rig.doc,
        json!({"cmd": "drag_occurrence", "occurrence": "Cap:1", "point": top, "target": down}),
    );
    assert_eq!(rig.doc.undo_depth(), depth + 1);
    assert_at(
        translation(&rig.doc, rig.cap),
        cap_shown,
        "the released cap",
    );
    assert_at(
        translation(&rig.doc, rig.stem),
        [0.0, 0.0, -1.0],
        "the released stem",
    );
    rig.doc.undo();
    assert_at(translation(&rig.doc, rig.cap), top, "the cap after undo");
    rig.doc.redo();
    assert_at(translation(&rig.doc, rig.cap), down, "the cap after redo");

    // Past the limit: it stops at -3.6 mm, and the release keeps that.
    let low = [0.0, 0.0, -5.0];
    let preview = joint_drag(&rig.doc, down, low).unwrap();
    let slide = preview["values"][&rig.slider]["tz"].as_f64().unwrap();
    assert!((slide + 3.6).abs() < 1e-6, "{preview}");
    run(
        &mut rig.doc,
        json!({"cmd": "drag_occurrence", "occurrence": "Cap:1", "point": down, "target": low}),
    );
    assert_at(
        translation(&rig.doc, rig.cap),
        [0.0, 0.0, 0.4],
        "the cap at the limit",
    );
}

#[test]
fn a_joint_a_later_feature_moved_off_refuses_the_drag_and_moves_nothing() {
    let mut rig = rig();
    // A captured position later in the timeline puts the stem off the
    // slider's axis: the slider no longer holds where it is shown.
    let captured = run(
        &mut rig.doc,
        json!({"cmd": "add_feature", "def": {"type": "capture_position",
               "positions": [{"occurrence": rig.stem.to_string(),
                              "transform": [[1.0, 0.0, 0.0, 5.0], [0.0, 1.0, 0.0, 0.0],
                                            [0.0, 0.0, 1.0, 0.0]]}]}}),
    );
    assert_eq!(captured["error"], Value::Null, "{captured}");
    let joints = query(&rig.doc, json!({"query": "joints"}));
    assert_eq!(joints["joints"][0]["solved"], false, "{joints}");
    let stem = translation(&rig.doc, rig.stem);
    let cap = translation(&rig.doc, rig.cap);
    assert_at(stem, [5.0, 0.0, 0.0], "the captured stem");

    // Neither without travel nor with a little: refused, naming the slider.
    let top = [0.0, 0.0, 4.0];
    for target in [top, [0.0, 0.0, 3.9]] {
        let refused = joint_drag(&rig.doc, top, target).unwrap_err();
        assert!(refused.contains("Cap:1 cannot be dragged"), "{refused}");
        assert!(refused.contains("Joint1"), "{refused}");
    }

    // The release too, and nothing changes.
    let depth = rig.doc.undo_depth();
    let refused = rig
        .doc
        .command(
            &json!({"cmd": "drag_occurrence", "occurrence": "Cap:1",
                    "point": top, "target": [0.0, 0.0, 3.0]})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(refused.contains("Joint1"), "{refused}");
    assert_eq!(rig.doc.undo_depth(), depth);
    assert_at(translation(&rig.doc, rig.stem), stem, "the stem stays");
    assert_at(translation(&rig.doc, rig.cap), cap, "the cap stays");

    // A script says the same (`mitcad-cli run`): a query and a command
    // expected refused, the command leaving everything where it was.
    let script = json!([
        {"expect": {"query": {"query": "joint_drag", "occurrence": "Cap:1",
                              "point": top, "target": top},
                    "error_contains": "cannot be dragged"}},
        {"expect": {"command": {"cmd": "drag_occurrence", "occurrence": "Cap:1",
                                "point": top, "target": [0.0, 0.0, 3.0]},
                    "error_contains": "Joint1"}}
    ]);
    rig.doc.run_script(&script.to_string()).unwrap();
    assert_eq!(rig.doc.undo_depth(), depth);
    // An expectation of a refusal fails where the command succeeds.
    let mut free = self::rig();
    let script = json!([
        {"expect": {"command": {"cmd": "drag_occurrence", "occurrence": "Cap:1",
                                "point": top, "target": [0.0, 0.0, 3.0]},
                    "error_contains": "Joint1"}}
    ]);
    let error = free.doc.run_script(&script.to_string()).unwrap_err();
    assert!(error.to_string().contains("to be refused"), "{error}");
}
