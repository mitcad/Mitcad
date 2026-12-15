// SPDX-License-Identifier: MIT
//! Project Sketch Again (mitcad#4678, GitHub mitcad/Mitcad#1615) with the
//! mock kernel: a master sketch of a parent component projected whole into
//! sketches of its child components follows an ordinary edit of the master
//! (a dimension) on its own; a curve added to the master and a curve taken
//! out of it come in and go with `sketch.project_sketch_again`, in one undo
//! step that save and reopen keep. Another earlier sketch takes the
//! projected one's place with the projected curves' ids kept, and a curve
//! it has nothing for is taken out as unsure. A sketch that projects one
//! sketch through two occurrences of its component refreshes only the one
//! named, and keeps the other's link. A later sketch, the sketch itself, a
//! sketch never projected and a projection with Projection Link off are
//! refused in words.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::test_support::allow_attachments;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn rejected(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .map(|r| panic!("{command} must fail, got {r}"))
        .unwrap_err()
        .to_string()
}

fn sketch(doc: &Document<MockKernel>, uid: &str) -> Value {
    let query = json!({"query": "sketch", "uid": uid});
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn uid(result: &Value) -> String {
    result["uid"].as_str().unwrap().to_owned()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

fn xy(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    close(a[0], b[0]) && close(a[1], b[1])
}

/// The curves of a type in the sketch.
fn curves(s: &Value, kind: &str) -> Vec<Value> {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == kind)
        .cloned()
        .collect()
}

/// The one curve of a type in the sketch.
fn curve(s: &Value, kind: &str) -> Value {
    let found = curves(s, kind);
    assert_eq!(found.len(), 1, "one {kind} in {s}");
    found[0].clone()
}

/// The new curve of a sketch edit.
fn made(result: &Value) -> String {
    result["entities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e.as_str().unwrap().to_owned())
        .find(|e| e.starts_with('c'))
        .unwrap_or_else(|| panic!("no curve in {result}"))
}

fn projections(s: &Value) -> Vec<Value> {
    s["projections"].as_array().cloned().unwrap_or_default()
}

/// The sources of a sketch's projections, as the query lists them.
fn sources(s: &Value) -> Vec<Value> {
    projections(s).iter().map(|p| p["source"].clone()).collect()
}

fn length(list: &Value) -> usize {
    list.as_array().map_or(0, Vec::len)
}

/// Whether a line of the sketch runs from `a` to `b`, either way round.
fn has_line(s: &Value, a: [f64; 2], b: [f64; 2]) -> bool {
    curves(s, "line").iter().any(|l| {
        let (start, end) = (xy(&l["geometry"]["start"]), xy(&l["geometry"]["end"]));
        (near(start, a) && near(end, b)) || (near(start, b) && near(end, a))
    })
}

/// Whether the sketch has a circle round `center` of `radius`.
fn has_circle(s: &Value, center: [f64; 2], radius: f64) -> bool {
    curves(s, "circle").iter().any(|c| {
        near(xy(&c["geometry"]["center"]), center)
            && close(c["geometry"]["radius"].as_f64().unwrap(), radius)
    })
}

/// A master sketch's outline: a line from (0, 0) to (60, 0) and a hole of
/// diameter 10 round (30, 20) (a dimension); the sketch's uid, the
/// line's and circle's ids and the diameter's parameter.
fn master(doc: &mut Document<MockKernel>) -> (String, String, String, String) {
    let uid = uid(&command(doc, json!({"cmd": "sketch.create"})));
    let line = made(&command(
        doc,
        json!({"cmd": "sketch.add_line", "sketch": uid, "start": [0, 0], "end": [60, 0]}),
    ));
    let circle = command(
        doc,
        json!({"cmd": "sketch.add_circle", "sketch": uid, "center": [30, 20], "diameter": 10}),
    );
    let diameter = circle["parameters"][0].as_str().unwrap().to_owned();
    let circle = circle["curves"][0].as_str().unwrap().to_owned();
    (uid, line, circle, diameter)
}

#[test]
fn a_master_sketch_drives_its_child_components_and_takes_new_and_removed_curves() {
    // Component P (placed at the root) holds the master sketch; its child
    // C1, 10 above it, projects the whole master sketch into a sketch of
    // its own, and so does its child C2, 20 above it, beside a sketch of
    // C1's (a complementary side cut) projected whole too.
    let mut doc = Document::new(MockKernel::default());
    let (parent, at_parent) = doc
        .create_component(Some("P"), Transform::IDENTITY, true)
        .unwrap();
    let (master, line, circle, diameter) = master(&mut doc);
    let (_, at_child) = doc
        .create_component(Some("C1"), Transform::translation([0.0, 0.0, 10.0]), true)
        .unwrap();
    allow_attachments(&mut doc);
    let child = uid(&command(&mut doc, json!({"cmd": "sketch.create"})));
    let parent_path = at_parent.to_string();
    command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": child, "source": {"sketch": master},
               "linked": true, "occurrence": parent_path}),
    );
    let side = uid(&command(&mut doc, json!({"cmd": "sketch.create"})));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": side, "start": [0, 40], "end": [60, 40]}),
    );
    doc.activate_component(parent).unwrap();
    doc.create_component(Some("C2"), Transform::translation([0.0, 0.0, 20.0]), true)
        .unwrap();
    allow_attachments(&mut doc);
    let sibling = uid(&command(&mut doc, json!({"cmd": "sketch.create"})));
    command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": sibling, "source": {"sketch": master},
               "linked": true, "occurrence": parent_path}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": sibling, "source": {"sketch": side},
               "linked": true, "occurrence": format!("{at_parent}/{at_child}")}),
    );
    let projected = sketch(&doc, &child);
    assert_eq!(projections(&projected).len(), 2, "{projected}");
    assert!(has_line(&projected, [0.0, 0.0], [60.0, 0.0]), "{projected}");
    assert!(has_circle(&projected, [30.0, 20.0], 5.0), "{projected}");
    let beside = sketch(&doc, &sibling);
    assert_eq!(projections(&beside).len(), 3, "{beside}");
    assert!(has_line(&beside, [0.0, 40.0], [60.0, 40.0]), "{beside}");

    // An ordinary edit of the master: the hole's diameter. Both children
    // follow it on their own.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": diameter, "value": 16}),
    );
    assert!(has_circle(&sketch(&doc, &child), [30.0, 20.0], 8.0));
    assert!(has_circle(&sketch(&doc, &sibling), [30.0, 20.0], 8.0));

    // A second hole added to the master and its line taken out: the child
    // has a projection of neither until Project Sketch Again.
    let hole = command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": master, "center": [50, 20], "diameter": 6}),
    )["curves"][0]
        .as_str()
        .unwrap()
        .to_owned();
    command(
        &mut doc,
        json!({"cmd": "sketch.remove", "sketch": master, "items": [line]}),
    );
    let before = sketch(&doc, &child);
    assert_eq!(projections(&before).len(), 2, "{before}");
    assert_eq!(curves(&before, "circle").len(), 1, "{before}");

    let done = command(
        &mut doc,
        json!({"cmd": "sketch.project_sketch_again", "sketch": child, "source": master}),
    );
    let again = &done["sketch_again"];
    assert_eq!(again["source"], json!(master), "{done}");
    assert_eq!(length(&again["added"]), 1, "{done}");
    assert_eq!(again["added"][0]["source"], json!(hole), "{done}");
    assert_eq!(again["unchanged"], json!([circle]), "{done}");
    assert_eq!(length(&again["missing"]), 1, "{done}");
    assert_eq!(again["missing"][0]["source"], json!(line), "{done}");
    assert_eq!(length(&again["updated"]), 0, "{done}");
    assert_eq!(length(&again["unsure"]), 0, "{done}");
    let after = sketch(&doc, &child);
    assert!(has_circle(&after, [30.0, 20.0], 8.0), "{after}");
    assert!(has_circle(&after, [50.0, 20.0], 3.0), "{after}");
    assert!(curves(&after, "line").is_empty(), "{after}");
    let listed = sources(&after);
    assert_eq!(listed.len(), 2, "{after}");
    assert!(listed.contains(&json!({"sketch": master, "curve": hole})));
    assert!(listed.contains(&json!({"sketch": master, "curve": circle})));
    // The new projection goes through the same occurrence as the others.
    for p in projections(&after) {
        assert_eq!(p["link"]["source"], json!(parent_path), "{after}");
    }
    let child_uid = child.parse().unwrap();
    assert_eq!(doc.warnings(child_uid), Vec::<String>::new());

    // One undo step takes it back, and redo makes it again.
    command(&mut doc, json!({"cmd": "undo"}));
    let undone = sketch(&doc, &child);
    assert_eq!(projections(&undone).len(), 2, "{undone}");
    assert_eq!(curves(&undone, "circle").len(), 1, "{undone}");
    assert_eq!(curves(&undone, "line").len(), 1, "{undone}");
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(sources(&sketch(&doc, &child)), listed);

    // Saved and opened again: the sources and the geometry stay.
    let mut loaded = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    loaded.recompute();
    let reopened = sketch(&loaded, &child);
    assert_eq!(sources(&reopened), listed);
    assert!(has_circle(&reopened, [50.0, 20.0], 3.0), "{reopened}");
}

#[test]
fn another_earlier_sketch_takes_the_place_with_the_curves_ids_kept() {
    let mut doc = Document::new(MockKernel::default());
    let (first, _, _, _) = master(&mut doc);
    // The replacement: the outline longer, the hole moved with its middle.
    let replacement = uid(&command(&mut doc, json!({"cmd": "sketch.create"})));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": replacement, "start": [0, 0], "end": [70, 0]}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": replacement, "center": [35, 20],
               "diameter": 10}),
    );
    let target = uid(&command(&mut doc, json!({"cmd": "sketch.create"})));
    command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": target, "source": {"sketch": first},
               "linked": true}),
    );
    let before = sketch(&doc, &target);
    let line_id = curve(&before, "line")["id"].clone();
    let circle_id = curve(&before, "circle")["id"].clone();

    let done = command(
        &mut doc,
        json!({"cmd": "sketch.project_sketch_again", "sketch": target, "source": first,
               "replacement": replacement}),
    );
    let again = &done["sketch_again"];
    assert_eq!(again["source"], json!(replacement), "{done}");
    assert_eq!(length(&again["updated"]), 2, "{done}");
    assert_eq!(length(&again["added"]), 0, "{done}");
    assert_eq!(length(&again["missing"]), 0, "{done}");
    assert_eq!(length(&again["unsure"]), 0, "{done}");
    let after = sketch(&doc, &target);
    let line = curve(&after, "line");
    let circle = curve(&after, "circle");
    // The same curves, now where the replacement has them.
    assert_eq!(line["id"], line_id, "{after}");
    assert_eq!(circle["id"], circle_id, "{after}");
    assert!(has_line(&after, [0.0, 0.0], [70.0, 0.0]), "{after}");
    assert!(has_circle(&after, [35.0, 20.0], 5.0), "{after}");
    for source in sources(&after) {
        assert_eq!(source["sketch"], json!(replacement), "{after}");
    }
    let uid = target.parse().unwrap();
    assert_eq!(doc.warnings(uid), Vec::<String>::new());
}

#[test]
fn a_curve_the_replacement_has_nothing_for_is_taken_out_as_unsure() {
    let mut doc = Document::new(MockKernel::default());
    let (first, _, circle, _) = master(&mut doc);
    // Only the line.
    let replacement = uid(&command(&mut doc, json!({"cmd": "sketch.create"})));
    let line = made(&command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": replacement, "start": [0, 0], "end": [60, 0]}),
    ));
    let target = uid(&command(&mut doc, json!({"cmd": "sketch.create"})));
    command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": target, "source": {"sketch": first},
               "linked": true}),
    );
    let done = command(
        &mut doc,
        json!({"cmd": "sketch.project_sketch_again", "sketch": target, "source": first,
               "replacement": replacement}),
    );
    let again = &done["sketch_again"];
    assert_eq!(again["unsure"], json!([circle]), "{done}");
    assert_eq!(length(&again["missing"]), 1, "{done}");
    assert_eq!(length(&again["updated"]), 1, "{done}");
    // Keyed by the replacement's curve it follows now.
    assert_eq!(again["updated"][0]["source"], json!(line), "{done}");
    // Said before it is kept.
    let warnings: Vec<String> = done["warning_messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w.as_str().unwrap().to_owned())
        .collect();
    assert!(
        warnings.iter().any(|w| w.contains("match no curve")),
        "{warnings:?}"
    );
    let after = sketch(&doc, &target);
    assert!(curves(&after, "circle").is_empty(), "{after}");
    assert_eq!(projections(&after).len(), 1, "{after}");
}

#[test]
fn a_sketch_projected_through_two_occurrences_refreshes_only_the_one_named() {
    // A:1 at (100, 0, 0) holds a sketch with a line; A:2 at (0, 100, 0).
    // The root's sketch projects that sketch whole through both.
    let mut doc = Document::new(MockKernel::default());
    let (a, first) = doc
        .create_component(Some("A"), Transform::translation([100.0, 0.0, 0.0]), true)
        .unwrap();
    let source = uid(&command(&mut doc, json!({"cmd": "sketch.create"})));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": source, "start": [0, 0], "end": [10, 0]}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let second = doc
        .add_occurrence(
            a,
            ComponentUid::ROOT,
            Transform::translation([0.0, 100.0, 0.0]),
        )
        .unwrap();
    allow_attachments(&mut doc);
    let target = uid(&command(&mut doc, json!({"cmd": "sketch.create"})));
    for at in [first, second] {
        command(
            &mut doc,
            json!({"cmd": "sketch.project", "sketch": target, "source": {"sketch": source},
                   "linked": true, "occurrence": at.to_string()}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": source, "start": [0, 5], "end": [10, 5]}),
    );
    // Which one is not chosen for the user.
    let error = rejected(
        &mut doc,
        json!({"cmd": "sketch.project_sketch_again", "sketch": target, "source": source}),
    );
    assert!(error.contains("more than one occurrence"), "{error}");
    let done = command(
        &mut doc,
        json!({"cmd": "sketch.project_sketch_again", "sketch": target, "source": source,
               "occurrence": first.to_string()}),
    );
    assert_eq!(length(&done["sketch_again"]["added"]), 1, "{done}");
    let after = sketch(&doc, &target);
    let through = |at: &str| {
        projections(&after)
            .iter()
            .filter(|p| p["link"]["source"] == json!(at))
            .count()
    };
    assert_eq!(through(&first.to_string()), 2, "{after}");
    assert_eq!(through(&second.to_string()), 1, "{after}");
    // The new line where the first occurrence places it.
    assert!(has_line(&after, [100.0, 5.0], [110.0, 5.0]), "{after}");
}

#[test]
fn later_own_unprojected_and_unlinked_sources_are_refused_in_words() {
    let mut doc = Document::new(MockKernel::default());
    let (first, _, _, _) = master(&mut doc);
    let other = uid(&command(&mut doc, json!({"cmd": "sketch.create"})));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": other, "start": [0, 0], "end": [5, 5]}),
    );
    let target = uid(&command(&mut doc, json!({"cmd": "sketch.create"})));
    command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": target, "source": {"sketch": first},
               "linked": true}),
    );
    let unlinked = uid(&command(&mut doc, json!({"cmd": "sketch.create"})));
    command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": unlinked, "source": {"sketch": first},
               "linked": false, "keep_source": true}),
    );
    let later = uid(&command(&mut doc, json!({"cmd": "sketch.create"})));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": later, "start": [0, 0], "end": [60, 0]}),
    );
    let before = sketch(&doc, &target);
    let refused = |doc: &mut Document<MockKernel>, fields: Value| {
        let mut cmd = json!({"cmd": "sketch.project_sketch_again"});
        for (key, value) in fields.as_object().unwrap() {
            cmd[key] = value.clone();
        }
        rejected(doc, cmd)
    };
    let error = refused(
        &mut doc,
        json!({"sketch": target, "source": first, "replacement": later}),
    );
    assert!(error.contains("later in the timeline"), "{error}");
    let error = refused(
        &mut doc,
        json!({"sketch": target, "source": first, "replacement": target}),
    );
    assert!(error.contains("its own geometry"), "{error}");
    let error = refused(&mut doc, json!({"sketch": target, "source": other}));
    assert!(error.contains("no linked projection"), "{error}");
    let error = refused(&mut doc, json!({"sketch": unlinked, "source": first}));
    assert!(error.contains("Projection Link is off"), "{error}");
    // Nothing changed.
    assert_eq!(sketch(&doc, &target), before);
}
