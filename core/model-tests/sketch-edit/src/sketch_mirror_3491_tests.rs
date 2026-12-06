// SPDX-License-Identifier: MIT
//! Mirror holds each point's symmetry once (mitcad#3491, GitHub
//! mitcad/Mitcad#1180), with the mock kernel: a Slot and its Offset
//! mirrored about the y axis, then both about the x axis, leave nothing
//! redundant and no freedom of their own, and the copies follow the
//! original, also after save and reopen, undo and redo. The same design as
//! Mirror wrote it before (a Symmetry of every mirrored curve) warns with
//! Auto Fix offered; Auto Fix holds each point once in one undo step with
//! the same shape and freedom, and Undo brings the warning back.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::FeatureUid;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The start of the sketch's warning about what Mirror wrote before.
const REPEATS: &str = "A mirror's symmetries hold some points twice: ";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn sketch(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "sketch", "uid": "F1"}))
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|a| a.iter().map(|v| v.as_str().unwrap().to_owned()).collect())
        .unwrap_or_default()
}

fn entities(s: &Value) -> &Vec<Value> {
    s["entities"].as_array().unwrap()
}

fn entity<'a>(s: &'a Value, id: &str) -> &'a Value {
    entities(s)
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
}

fn at(s: &Value, id: &str) -> [f64; 2] {
    let e = entity(s, id);
    [e["at"][0].as_f64().unwrap(), e["at"][1].as_f64().unwrap()]
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) <= 1e-6
}

/// The line the mirror made along the sketch's own axis `axis`.
fn axis_line(s: &Value, axis: &str) -> String {
    entities(s)
        .iter()
        .find(|e| e["type"] == "line" && e["axis"] == axis)
        .unwrap_or_else(|| panic!("no {axis} axis line in {s}"))["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn timeline_entry(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "timeline"}))["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == json!(uid))
        .cloned()
        .unwrap_or_else(|| panic!("no {uid} in the timeline"))
}

fn repeats_warnings(doc: &Document<MockKernel>) -> Vec<String> {
    doc.warnings(FeatureUid(1))
        .iter()
        .filter(|w| w.starts_with(REPEATS))
        .cloned()
        .collect()
}

/// The reported design: a slot from (10, 12) to (30, 16), 6 wide, and its
/// offset 2 out, everything a window over them picks.
struct Design {
    doc: Document<MockKernel>,
    /// Every entity of the slot and its offset.
    original: Vec<String>,
}

fn slot_and_offset() -> Design {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.slot", "sketch": "F1", "mode": "center_to_center",
               "a": [10, 12], "b": [30, 16], "width": 6}),
    );
    let s = sketch(&doc);
    let outline: Vec<String> = entities(&s)
        .iter()
        .filter(|e| e["type"] != "point" && e["construction"] != true)
        .map(|e| e["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(outline.len(), 4, "{s}");
    command(
        &mut doc,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": outline, "distance": 2}),
    );
    let s = sketch(&doc);
    assert_eq!(s["redundant"], json!([]), "{s}");
    let original: Vec<String> = entities(&s)
        .iter()
        .map(|e| e["id"].as_str().unwrap().to_owned())
        .collect();
    // The mirror lines, the sketch's own axes, made first: the mirrors
    // then make nothing but the copies and their constraints.
    for axis in ["y", "x"] {
        command(
            &mut doc,
            json!({"cmd": "sketch.axis", "sketch": "F1", "axis": axis}),
        );
    }
    let s = sketch(&doc);
    assert_eq!(s["redundant"], json!([]), "{s}");
    Design { doc, original }
}

/// Mirrors `entities` about the sketch's own axis `axis`: what it made (in
/// the order of `entities`) and the constraints it added.
fn mirror(
    doc: &mut Document<MockKernel>,
    entities: &[String],
    axis: &str,
) -> (Vec<String>, Vec<String>, Value) {
    let mirrored = command(
        doc,
        json!({"cmd": "sketch.mirror", "sketch": "F1", "entities": entities, "axis": axis}),
    );
    (
        strings(&mirrored["made"]),
        strings(&mirrored["constraints"]),
        mirrored.clone(),
    )
}

/// The reported case mirrored: the slot and its offset about the y axis,
/// then both about the x axis. Returns the design, each copy pairing and
/// the constraints both mirrors added.
struct Mirrored {
    design: Design,
    /// (originals, copies) of each mirror, about y then x.
    pairs: [(Vec<String>, Vec<String>); 2],
    added: Vec<String>,
    /// The mirror commands' answers (their edits' status).
    answers: Vec<Value>,
}

fn mirrored_twice() -> Mirrored {
    let mut design = slot_and_offset();
    let original = design.original.clone();
    let (first, mut added, one) = mirror(&mut design.doc, &original, "y");
    let mut both = original.clone();
    both.extend(first.iter().cloned());
    let (second, more, two) = mirror(&mut design.doc, &both, "x");
    added.extend(more);
    Mirrored {
        design,
        pairs: [(original, first), (both, second)],
        added,
        answers: vec![one, two],
    }
}

/// Each point of the originals has its copy where the mirror puts it. A
/// line's Symmetry holds the two lines, its ends paired as they are
/// nearest: the copy of a line whose ends nothing else holds (an offset's
/// construction line across the gap) may have them the other way round
/// after a large drag, the same line. So such a line's copy is checked as a
/// line, its ends in either order; every other point as it is.
fn assert_follow(s: &Value, pairs: &[(Vec<String>, Vec<String>); 2]) {
    let mirrors: [fn([f64; 2]) -> [f64; 2]; 2] = [|p| [-p[0], p[1]], |p| [p[0], -p[1]]];
    // The points that are an end of a line and of nothing else.
    let users = |p: &str| -> Vec<&Value> {
        entities(s)
            .iter()
            .filter(|e| {
                ["start", "end", "center"]
                    .iter()
                    .any(|k| e[*k].as_str() == Some(p))
            })
            .collect()
    };
    let line_only = |p: &str| {
        let used = users(p);
        used.len() == 1 && used[0]["type"] == "line"
    };
    for ((originals, copies), mirrored) in pairs.iter().zip(mirrors) {
        assert_eq!(originals.len(), copies.len());
        for (p, q) in originals.iter().zip(copies) {
            let e = entity(s, p);
            if e["type"] == "point" && !line_only(p) {
                assert!(
                    near(at(s, q), mirrored(at(s, p))),
                    "{q} is not {p} mirrored: {s}"
                );
            }
            if e["type"] == "line" {
                let c = entity(s, q);
                let ends = |e: &Value| {
                    [
                        at(s, e["start"].as_str().unwrap()),
                        at(s, e["end"].as_str().unwrap()),
                    ]
                };
                let (a, b) = (ends(e).map(mirrored), ends(c));
                assert!(
                    (near(a[0], b[0]) && near(a[1], b[1]))
                        || (near(a[0], b[1]) && near(a[1], b[0])),
                    "{q} is not {p} mirrored: {s}"
                );
            }
        }
    }
}

#[test]
fn a_slot_and_its_offset_mirrored_twice_repeat_nothing() {
    let Mirrored {
        mut design,
        pairs,
        answers,
        ..
    } = mirrored_twice();
    let doc = &mut design.doc;
    let s = sketch(doc);
    assert_eq!(s["redundant"], json!([]), "no Redundant warning: {s}");
    // No new freedom: the same as the copies held whole by a Symmetry of
    // every curve, as Mirror held them before (every copied point held,
    // twice where shared). Not the design's own count before the copies:
    // the offset's lines touch its arcs at their shared corners, a point
    // where the solve counts the freedom of a regular point beside it, and
    // with the copies tied to the originals it counts that of the corners
    // themselves, whatever holds the copies.
    let (before, _) = as_written_before();
    assert_eq!(
        s["dof"],
        sketch(&before)["dof"],
        "no new freedom; the mirrors' answers {answers:?}; the sketch {s}"
    );
    assert!(repeats_warnings(doc).is_empty());
    assert_follow(&s, &pairs);

    // The original slot's end centre moved: the copies follow.
    let centre = entities(&s)
        .iter()
        .find(|e| {
            e["type"] == "arc"
                && design
                    .original
                    .contains(&e["id"].as_str().unwrap().to_owned())
        })
        .unwrap()["center"]
        .as_str()
        .unwrap()
        .to_owned();
    let was = at(&s, &centre);
    command(
        doc,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": centre,
               "to": [was[0] + 3.0, was[1] + 4.0]}),
    );
    let moved = sketch(doc);
    assert!(!near(at(&moved, &centre), was), "the centre moved: {moved}");
    assert_follow(&moved, &pairs);
    assert_eq!(moved["redundant"], json!([]));

    // Saved and opened again: the same.
    let mut back = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    back.recompute();
    let reopened = sketch(&back);
    assert_eq!(reopened["redundant"], json!([]));
    assert_eq!(reopened["dof"], moved["dof"]);
    assert_follow(&reopened, &pairs);

    // Undo and redo: the same.
    command(doc, json!({"cmd": "undo"}));
    command(doc, json!({"cmd": "undo"}));
    let s = sketch(doc);
    assert_eq!(s["redundant"], json!([]));
    command(doc, json!({"cmd": "redo"}));
    command(doc, json!({"cmd": "redo"}));
    let s = sketch(doc);
    assert_eq!(s["redundant"], json!([]));
    assert_follow(&s, &pairs);
}

/// The reported case as Mirror wrote it before mitcad#3491, saved: the
/// copies, and a Symmetry of every mirrored line and arc with its copy in
/// place of what the mirrors write now.
fn as_written_before() -> (Document<MockKernel>, u64) {
    let Mirrored {
        design,
        pairs,
        added,
        ..
    } = mirrored_twice();
    let s = sketch(&design.doc);
    let axes = [axis_line(&s, "y"), axis_line(&s, "x")];
    let saved = design.doc.to_json();
    // The freedom of the design as the mirrors write it now, saved and
    // opened the same way: the copies are held whole either way.
    let mut now = Document::from_json(&saved, MockKernel::default()).unwrap();
    now.recompute();
    let dof = sketch(&now)["dof"].as_u64().unwrap();
    let mut file: Value = serde_json::from_str(&saved).unwrap();
    let constraints = file["features"][0]["constraints"].as_array_mut().unwrap();
    // Only the mirrors' own constraints go.
    constraints.retain(|c| {
        let mirrors = matches!(
            c["type"].as_str(),
            Some("symmetric" | "equal" | "coincident")
        );
        !(mirrors && added.contains(&c["id"].as_str().unwrap().to_owned()))
    });
    let mut id = 1000;
    for ((originals, copies), axis) in pairs.iter().zip(&axes) {
        for (a, b) in originals.iter().zip(copies) {
            if entity(&s, a)["type"] != "point" {
                constraints.push(json!({"id": format!("k{id}"), "type": "symmetric",
                                        "a": a, "b": b, "axis": axis}));
                id += 1;
            }
        }
    }
    let mut doc = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    doc.recompute();
    (doc, dof)
}

#[test]
fn what_mirror_wrote_before_is_held_once_by_auto_fix() {
    let (mut doc, dof) = as_written_before();
    let before = sketch(&doc);
    assert_ne!(before["redundant"], json!([]), "the repeats: {before}");
    assert_eq!(before["dof"].as_u64().unwrap(), dof, "{before}");
    let warned = repeats_warnings(&doc);
    assert_eq!(warned.len(), 1, "{:?}", doc.warnings(FeatureUid(1)));
    assert_eq!(timeline_entry(&doc, "F1")["auto_fix"], json!(1));
    let depth = doc.undo_depth();

    let report = command(&mut doc, json!({"cmd": "auto_fix", "features": ["F1"]}));
    assert_eq!(report["fixed"], 1, "{report}");
    assert_eq!(report["left"], json!([]), "{report}");
    assert_eq!(report["label"], "Auto Fix Sketch1");
    let after = sketch(&doc);
    assert_eq!(after["redundant"], json!([]), "{after}");
    assert_eq!(after["dof"].as_u64().unwrap(), dof, "the same freedom");
    for e in entities(&before) {
        if e["type"] == "point" {
            let id = e["id"].as_str().unwrap();
            assert!(near(at(&after, id), at(&before, id)), "{id} stays");
        }
    }
    assert_eq!(
        entities(&after).len(),
        entities(&before).len(),
        "the same geometry"
    );
    assert!(repeats_warnings(&doc).is_empty());
    assert_eq!(timeline_entry(&doc, "F1")["auto_fix"], Value::Null);

    // One undo step: Undo brings the warning back, Redo fixes it again.
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(doc.undo_label(), Some("Auto Fix Sketch1"));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(repeats_warnings(&doc), warned);
    assert_eq!(sketch(&doc)["redundant"], before["redundant"]);
    command(&mut doc, json!({"cmd": "redo"}));
    assert!(repeats_warnings(&doc).is_empty());
    assert_eq!(sketch(&doc)["redundant"], json!([]));
}
