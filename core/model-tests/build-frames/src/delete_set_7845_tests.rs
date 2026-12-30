// SPDX-License-Identifier: MIT
//! Deleting several things at once (mitcad#7845) with the mock kernel:
//! what a Build tool made goes as one operation and the design is as before
//! it; what a component, a member, a body and a feature take is what their
//! own commands take; a set of all kinds goes in one undo step, nothing in
//! it twice; and the operations at a place come the most particular first.
//! The plan of each names what the command then takes. What stays because
//! it is linked: `delete_plan_7409_tests` (`core/model-tests/links`).

use std::collections::BTreeSet;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_build::BuildRole;
use mitcad_model_tests_support::steel;
use mitcad_model_tests_support::test_library::*;

use super::connection_7472_tests as ways;
use super::line_frame_5893_tests as lines;
use super::mount_sets_7328_tests as mounts;
use super::piping_7161_tests as piping;

type Doc = Document<MockKernel>;

/// Numbers to a nanometre, so that a placement worked out another way
/// compares equal.
fn rounded(value: &Value) -> Value {
    match value {
        Value::Number(n) => n
            .as_f64()
            .map_or_else(|| value.clone(), |v| json!((v * 1e6).round() / 1e6 + 0.0)),
        Value::Array(items) => items.iter().map(rounded).collect(),
        Value::Object(fields) => fields
            .iter()
            .map(|(k, v)| (k.clone(), rounded(v)))
            .collect::<serde_json::Map<_, _>>()
            .into(),
        _ => value.clone(),
    }
}

/// The design's features, components, parameters and Build parts (their
/// sizes, ends, cuts and what they are on).
fn content(doc: &Doc) -> Value {
    let a = doc.assembly();
    json!({
        "features": doc.features().map(|f| f.uid.to_string()).collect::<Vec<_>>(),
        "components": a.components.iter().map(|c| c.uid.to_string()).collect::<Vec<_>>(),
        "parameters": doc.parameters().iter().map(|p| p.name().to_owned()).collect::<BTreeSet<_>>(),
        "parts": rounded(&query(doc, json!({"query": "build_parts"}))["parts"]),
    })
}

/// Where every occurrence of the design's root stands.
fn places(doc: &Doc) -> Value {
    let world: Vec<Value> = doc
        .assembly()
        .occurrences
        .iter()
        .filter(|o| o.parent.is_root())
        .map(|o| json!([o.uid.to_string(), placed(doc, o.uid)]))
        .collect();
    rounded(&json!(world))
}

/// The operations of a kind.
fn operations(doc: &Doc, kind: &str) -> Vec<Value> {
    let answer = query(doc, json!({"query": "build_operations"}));
    answer["operations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|op| op["kind"] == json!(kind))
        .cloned()
        .collect()
}

fn ids(operations: &[Value]) -> Vec<Value> {
    operations.iter().map(|op| op["id"].clone()).collect()
}

/// Deletes a set, one undo step whose undo gives the design back, having
/// compared what the plan said with what is gone. Returns the plan.
#[track_caller]
fn delete(doc: &mut Doc, set: Value) -> Value {
    let mut ask = set.clone();
    ask["query"] = json!("delete_set_plan");
    let was = doc.to_json();
    let plan = query(doc, ask);
    assert_eq!(doc.to_json(), was, "the plan changes nothing");
    let before = content(doc);
    let mut run = set;
    run["cmd"] = json!("delete_set");
    let depth = doc.undo_depth();
    let answer = command(doc, run.clone()).unwrap_or_else(|e| panic!("{run}: {e}"));
    all_ok(doc);
    assert_eq!(doc.undo_depth(), depth + 1, "one undo step");
    let after = content(doc);
    for list in ["features", "components"] {
        let gone: Vec<&Value> = before[list]
            .as_array()
            .unwrap()
            .iter()
            .filter(|uid| !after[list].as_array().unwrap().contains(uid))
            .collect();
        assert_eq!(json!(gone), plan[list], "{plan}");
    }
    assert_eq!(answer["delete"], plan["delete"]);
    assert_eq!(answer["along"], plan["along"]);
    command(doc, json!({"cmd": "undo"})).unwrap();
    assert_eq!(doc.to_json(), was, "one undo brings all back");
    command(doc, json!({"cmd": "redo"})).unwrap();
    assert_eq!(content(doc), after);
    plan
}

/// Deletes a set and undoes it, then runs the command that took the same
/// thing before: what is left is the same. Returns the plan.
#[track_caller]
fn as_its_command(doc: &mut Doc, set: Value, own: Value) -> Value {
    let plan = delete(doc, set);
    let (left, at) = (content(doc), places(doc));
    run(doc, json!({"cmd": "undo"}));
    run(doc, own.clone());
    all_ok(doc);
    assert_eq!(content(doc), left, "{own}: {plan}");
    assert_eq!(places(doc), at, "{own}: {plan}");
    plan
}

/// The design before a tool made something, and with it.
struct Made {
    kind: &'static str,
    before: Value,
    places: Value,
    doc: Doc,
}

fn made(kind: &'static str, mut doc: Doc, make: impl FnOnce(&mut Doc)) -> Made {
    let (before, places) = (content(&doc), places(&doc));
    make(&mut doc);
    all_ok(&doc);
    assert_ne!(content(&doc), before, "{kind}");
    Made {
        kind,
        before,
        places,
        doc,
    }
}

fn run(doc: &mut Doc, step: Value) -> Value {
    command(doc, step.clone()).unwrap_or_else(|e| panic!("{step}: {e}"))
}

fn frame_of(doc: &Doc, answer: &Value, frame: &str) -> Value {
    json!({"mount": format!("{}:mount({frame})", derived(doc, component(answer)))})
}

/// Two beams along X, 2000 apart.
fn beams() -> (Doc, Value, Value) {
    let mut doc = design();
    let [one, two] = [0.0, 2000.0].map(|y| {
        place(
            &mut doc,
            json!({"part": part("beam148"), "at": {"point": [0.0, y, 0.0]},
                   "to": {"point": [3000.0, y, 0.0]}, "lie": "edge"}),
        )
    });
    (doc, one, two)
}

#[test]
fn an_operation_goes_and_the_design_is_as_before_it() {
    let mut all: Vec<Made> = Vec::new();
    // Connections of a library: a connector part, and only a screw.
    for way in ["standard", "direct"] {
        let mut doc = ways::design();
        let post = ways::post(&mut doc, 0.0);
        let bar = ways::bar(&mut doc, &post, "slot_x+_1", 100.0, json!({}));
        let at = ways::junction(&doc, &bar, &post);
        all.push(made("connection", doc, |doc| {
            ways::connect(doc, &at, json!({"connection": ways::way(way)})).unwrap();
        }));
    }
    // A joist housed in its beam.
    let (mut doc, beam, _) = beams();
    let on = frame_of(&doc, &beam, "face_yn");
    place(
        &mut doc,
        json!({"part": {"source": "S1"},
               "at": {"occurrence": beam["occurrence"], "geometry": on, "offset": 1000},
               "length": 1000}),
    );
    all.push(made("wood_joint", doc, |doc| {
        let found = query(doc, json!({"query": "build_junctions"}));
        run(
            doc,
            json!({"cmd": "build_connect", "junction": found["junctions"][0]["id"],
                   "joint": {"kind": "housing", "depth": 10}}),
        );
    }));
    // A fillet weld of a stem on a wall.
    let mut doc = Document::new(MockKernel::default());
    let kernel = doc.kernel();
    kernel.box_faces.set(true);
    kernel.box_edges.set(true);
    kernel.copies_by_bounds.set(true);
    kernel.lists_geometry.set(true);
    for (corner, [length, width, height]) in
        [([0, -100], [10, 200, 100]), ([-80, -5], [80, 10, 100])]
    {
        run(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy",
                   "corner": corner, "length": length, "width": width, "height": height,
                   "operation": "new_body"}}),
        );
    }
    all.push(made("weld", doc, |doc| {
        run(
            doc,
            json!({"cmd": "add_feature", "def": {"type": "weld", "kind": "fillet",
                   "body": "F2.b0", "other": "F1.b0", "edges": ["E{F2:side0|F2:side1}"],
                   "size": 5}}),
        );
    }));
    let mut doc = design();
    let tube = first(&mut doc, "tube40", [0.0; 3], 1000.0);
    all.push(made("end_cap", doc, |doc| {
        run(
            doc,
            json!({"cmd": "build_end_cap", "thickness": 5,
                   "ends": [{"component": tube["component"], "end": "b"}]}),
        );
    }));
    // A base plate of a steel frame (mitcad#7286).
    let mut doc = steel::steel();
    let post = steel::frame3d(&mut doc, &[([0.0; 3], [0.0, 0.0, 1000.0])]);
    all.push(made("frame_plate", doc, |doc| {
        run(
            doc,
            json!({"cmd": "build_frame_plate", "kind": "base", "thickness": 10,
                   "overhang": [40], "at": [{"component": post[0], "end": "a"}]}),
        );
    }));
    // Joists between two beams, two screws at each end.
    let (doc, one, two) = beams();
    let (on, to) = (
        frame_of(&doc, &one, "face_yn"),
        frame_of(&doc, &two, "face_yp"),
    );
    all.push(made("spacing_set", doc, |doc| {
        place(
            doc,
            json!({"part": {"source": "S1"},
                   "at": {"occurrence": one["occurrence"], "geometry": on},
                   "rotate": "90 deg",
                   "length": {"bind": {"occurrence": two["occurrence"], "geometry": to}},
                   "spacing": {"mode": "centre", "distance": 1000,
                               "fastener": part("wood-screw"), "fastener_count": 2}}),
        );
    }));
    let mut doc = design();
    let sketch = lines::sketch(&mut doc, &lines::SQUARE, &lines::SIDES);
    all.push(made("line_frame", doc, |doc| {
        place(doc, lines::fields(&sketch, None, "mitre"));
    }));
    all.push(made("timber_frame", design(), |doc| {
        run(
            doc,
            json!({"cmd": "build_frame", "kind": "wall", "part": part("rows98"),
                   "start": [0, 0, 0], "end": [1800, 0, 0], "height": 2400,
                   "spacing": 600, "fastener": part("wood-screw")}),
        );
    }));
    all.push(made("piping_line", piping::design(), |doc| {
        let pipe = piping::first_pipe(doc, "22", 500.0);
        let elbow = piping::on(doc, "elbow_90", &pipe, "end_b", json!({}));
        piping::on(doc, "pipe", &elbow, "end_b", json!({"length": 300}));
    }));
    // A cabinet with its parameters, its panels and their joints, whose end
    // faces the boxes' faces and outlines give.
    let doc = design();
    doc.kernel().box_faces.set(true);
    doc.kernel().box_face_outlines.set(true);
    all.push(made("casework", doc, |doc| {
        run(
            doc,
            json!({"cmd": "add_casework", "type": "cabinet", "width": 600, "depth": 300,
                   "height": 600, "shelves": 1}),
        );
    }));
    all.push(made("gear_drive", design(), |doc| {
        run(
            doc,
            json!({"cmd": "add_gear_drive", "drive": {"type": "planetary", "module": 1,
                   "face_width": 8, "sun_teeth": 18, "planet_teeth": 30, "planets": 3,
                   "fixed": "ring", "planet_bore": 6}}),
        );
    }));
    for Made {
        kind,
        before,
        places: at,
        mut doc,
    } in all
    {
        let found = operations(&doc, kind);
        assert_eq!(found.len(), 1, "{kind}: {found:?}");
        let plan = delete(&mut doc, json!({"operations": ids(&found)}));
        assert_eq!(content(&doc), before, "{kind}: {plan}");
        assert_eq!(places(&doc), at, "{kind}: what stays moved");
        assert!(operations(&doc, kind).is_empty(), "{kind}");
    }
}

#[test]
fn mounts_and_ends_go_and_the_parts_they_worked_on_stay() {
    // One mount of five, then the others by their cell.
    let (mut doc, _, five) = mounts::count_set(5, json!({}));
    let found = operations(&doc, "mount");
    assert_eq!(found.len(), 6);
    assert!(found.iter().all(|m| m["joints"].is_null()), "{found:?}"); // holes show them
    let middle = format!("mount:{}", five[2]);
    let plan = delete(&mut doc, json!({"operations": [middle]}));
    assert_eq!(plan["components"], json!([]), "{plan}");
    assert_eq!(plan["stays"][0]["component"], json!(five[2]), "{plan}");
    assert_eq!(plan["stays"][0]["why"], "unmounted", "{plan}");
    assert_eq!(mounts::mounts(&doc).len(), 4);
    delete(
        &mut doc,
        json!({"operations": [format!("mounts:{}", five[0])]}),
    );
    assert!(mounts::mounts(&doc).is_empty());
    for bracket in &five {
        assert!(doc.assembly().exists(bracket.parse().unwrap()));
    }

    // The four miters of a frame: the members as a frame without them.
    let (mut doc, _, mitred, _) =
        lines::preview_and_place(&lines::SQUARE, &lines::SIDES, None, "mitre");
    let (_, _, square, _) = lines::preview_and_place(&lines::SQUARE, &lines::SIDES, None, "none");
    let ends = operations(&doc, "ends");
    assert_eq!(ends.len(), 4, "{ends:?}");
    assert!(ends.iter().all(|e| e["detail"] == "mitre"), "{ends:?}");
    let members: Vec<_> = doc
        .assembly()
        .components
        .iter()
        .filter(|c| c.build.is_some())
        .map(|c| c.uid)
        .collect();
    let plan = delete(&mut doc, json!({"operations": ids(&ends)}));
    assert_eq!(plan["features"], json!([]), "{plan}");
    let now = lines::placed(&doc, &members);
    assert!(
        now.iter().zip(&square).all(|(a, b)| lines::near(a, b)),
        "{now:?}, was {mitred:?}, wanted {square:?}"
    );

    // One of its profiles goes as a member; all that are left, as the frame.
    let parts: Vec<String> = members
        .iter()
        .map(|c| derived(&doc, *c).to_string())
        .collect();
    let plan = delete(&mut doc, json!({"features": [parts[3]]}));
    assert_eq!(plan["components"], json!([members[3]]), "{plan}");
    assert_eq!(plan["delete"][0]["profiles"], Value::Null, "{plan}");
    let plan = delete(&mut doc, json!({"features": &parts[..3]}));
    assert_eq!(plan["delete"][0]["profiles"], 3, "{plan}");
    assert!(operations(&doc, "line_frame").is_empty(), "{plan}");
    assert!(doc.timeline_groups().is_empty(), "its group goes");
}

/// A rail on a post, joined by a connector with a nut and a screw, and the
/// connector's component.
fn with_connector() -> (Doc, Value) {
    let mut doc = design();
    let post = first(&mut doc, "p30", [0.0; 3], 1000.0);
    let on = frame_of(&doc, &post, "slot_x+_1");
    place(
        &mut doc,
        json!({"part": {"source": "S1"}, "length": 300,
               "at": {"occurrence": post["occurrence"], "geometry": on, "offset": 500}}),
    );
    let found = query(&doc, json!({"query": "build_junctions"}));
    let connector = run(
        &mut doc,
        json!({"cmd": "build_connect", "junction": found["junctions"][0]["id"],
               "part": part("bracket30")}),
    );
    all_ok(&doc);
    (doc, connector["component"].clone())
}

/// Has `by` as what added the component `of`, and no other, in a design's
/// text: the record of each says it.
fn added_by(design: &mut Value, of: &Value, by: &Value) {
    match design {
        Value::Array(items) => items.iter_mut().for_each(|item| added_by(item, of, by)),
        Value::Object(fields) => {
            let uid = fields.get("uid").cloned();
            if let Some(Value::Object(record)) = fields.get_mut("build") {
                if uid.as_ref() == Some(of) {
                    record.insert("added_by".to_owned(), by.clone());
                }
                if let Some(Value::Array(adds)) = record.get_mut("adds") {
                    adds.retain(|item| item != of);
                    if uid.as_ref() == Some(by) {
                        adds.push(of.clone());
                    }
                }
            }
            for item in fields.values_mut() {
                added_by(item, of, by);
            }
        }
        _ => {}
    }
}

#[test]
fn a_part_and_what_added_it_go_once_in_whichever_order_they_are_picked() {
    let (doc, connector) = with_connector();
    let fasteners = operations(&doc, "fasteners");
    let [nut, screw] = [0, 1].map(|k| fasteners[0]["parts"][k]["component"].clone());
    let own = doc.to_json();
    // And a chain: the screw added by the nut, which the connector added.
    let mut chain: Value = serde_json::from_str(&own).unwrap();
    added_by(&mut chain, &screw, &nut);
    let chain = chain.to_string();
    let all = [&connector, &nut, &screw];
    for (text, picked, gone) in [
        (&own, vec![&connector, &screw], all.to_vec()),
        (&own, vec![&screw, &connector], all.to_vec()),
        // Alone it goes without what added it.
        (&own, vec![&screw], vec![&screw]),
        (&chain, all.to_vec(), all.to_vec()),
        (&chain, vec![&screw, &nut, &connector], all.to_vec()),
        (&chain, vec![&screw, &nut], vec![&nut, &screw]),
        // The one between them is not picked, and goes with the connector.
        (&chain, vec![&connector, &screw], all.to_vec()),
    ] {
        let mut doc = Document::from_json(text, MockKernel::default()).unwrap();
        doc.recompute();
        let occurrences: Vec<String> = picked
            .iter()
            .map(|c| {
                let component = c.as_str().unwrap().parse().unwrap();
                let first = doc.assembly().occurrences_of(component).next();
                first.unwrap().uid.to_string()
            })
            .collect();
        let plan = delete(&mut doc, json!({"components": occurrences}));
        let set =
            |list: &[&Value]| -> BTreeSet<String> { list.iter().map(|c| c.to_string()).collect() };
        let went: Vec<&Value> = plan["components"].as_array().unwrap().iter().collect();
        assert_eq!(set(&went), set(&gone), "{picked:?}: {plan}");
    }
}

#[test]
fn a_connectors_fasteners_a_hole_still_needed_and_a_mounts_copies_go_as_before() {
    // The nut and the screw of a connector: it stays, with its hole.
    let (mut doc, connector) = with_connector();
    let connector = &connector;
    let fasteners = operations(&doc, "fasteners");
    assert_eq!(fasteners.len(), 1, "{fasteners:?}");
    let plan = as_its_command(
        &mut doc,
        json!({"operations": ids(&fasteners)}),
        json!({"cmd": "build_edit", "component": connector, "fasteners": false}),
    );
    assert_eq!(plan["components"].as_array().unwrap().len(), 2, "{plan}");
    assert!(!plan["components"].as_array().unwrap().contains(connector));
    assert_eq!(operations(&doc, "connection").len(), 1);

    // Two bars across a post from each other share the hole through it: it
    // stays, and is said to, until the second connection goes too.
    let mut doc = ways::design();
    let post = ways::post(&mut doc, 0.0);
    let bars =
        ["slot_x+_1", "slot_x-_1"].map(|slot| ways::bar(&mut doc, &post, slot, 100.0, json!({})));
    let bare = content(&doc);
    let [one, two] = bars.map(|bar| ways::junction(&doc, &bar, &post));
    for at in [&one, &two] {
        ways::connect(&mut doc, at, json!({"connection": ways::way("direct")})).unwrap();
    }
    all_ok(&doc);
    let plan = as_its_command(
        &mut doc,
        json!({"operations": [format!("connection:{one}")]}),
        json!({"cmd": "build_connect", "junction": one, "disconnect": true}),
    );
    let hole: Vec<&Value> = plan["stays"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["why"] == "hole")
        .collect();
    assert_eq!(hole.len(), 1, "{plan}");
    assert_eq!(hole[0]["component"], post["component"], "{plan}");
    let plan = delete(
        &mut doc,
        json!({"operations": [format!("connection:{two}")]}),
    );
    assert_eq!(content(&doc), bare, "{plan}");

    // Delete Spacing Set on a copy of a Count set's mount: the copies go and
    // the first mount stays.
    let (mut doc, _, five) = mounts::count_set(5, json!({}));
    let plan = as_its_command(
        &mut doc,
        json!({"operations": [format!("spacing:{}", five[0])]}),
        json!({"cmd": "build_remove", "component": five[0], "set": true}),
    );
    assert_eq!(plan["components"], json!(five[1..]), "{plan}");
}

/// A post, a bar connected to it and a mounted bracket, a plain component
/// with a block and a sketch another block uses.
fn mixed() -> (Doc, Value, Value) {
    let mut doc = ways::design();
    let post = ways::post(&mut doc, 0.0);
    let bar = ways::bar(&mut doc, &post, "slot_x+_1", 100.0, json!({}));
    let at = ways::junction(&doc, &bar, &post);
    ways::connect(&mut doc, &at, json!({"connection": ways::way("standard")})).unwrap();
    let bracket = mounts::bracket(&mut doc);
    let mut fields = mounts::mount_fields(&post, bracket, 300.0, json!({"hole": {"kind": "none"}}));
    fields["at"]["point"] = json!([-10.0, 0.0, 300.0]);
    run(&mut doc, fields);
    for name in ["Plain", "Kept"] {
        run(&mut doc, json!({"cmd": "create_component", "name": name}));
        run(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy",
                   "corner": [200, 200], "length": 10, "width": 10, "height": 10,
                   "operation": "new_body"}}),
        );
        run(
            &mut doc,
            json!({"cmd": "activate_component", "component": "C0"}),
        );
    }
    all_ok(&doc);
    (doc, post, bar)
}

fn occurrence_of(doc: &Doc, name: &str) -> String {
    let a = doc.assembly();
    let found = a
        .occurrences
        .iter()
        .find(|o| a.name(o.component) == name)
        .unwrap_or_else(|| panic!("no {name}"));
    found.uid.to_string()
}

/// The occurrence of the connection's screw.
fn screw(doc: &Doc) -> String {
    let a = doc.assembly();
    let found = a.occurrences.iter().find(|o| {
        let build = a.component(o.component).and_then(|c| c.build.as_ref());
        build.is_some_and(|b| b.role == BuildRole::Fastener)
    });
    found.expect("a screw").uid.to_string()
}

#[test]
fn each_thing_takes_what_its_own_command_takes() {
    let (doc, post, bar) = mixed();
    let text = doc.to_json();
    let plain = occurrence_of(&doc, "Plain");
    let feature = doc
        .features()
        .filter(|f| doc.assembly().name(f.component) == "Plain")
        .map(|f| f.uid.to_string())
        .next()
        .unwrap();
    let of_bar = derived(&doc, component(&bar)).to_string();
    for (set, own) in [
        // Delete Component of a plain one, and of a member.
        (
            json!({"components": [plain]}),
            json!({"cmd": "delete_occurrence", "occurrence": plain}),
        ),
        (
            json!({"components": [post["occurrence"]]}),
            json!({"cmd": "build_remove", "component": post["component"]}),
        ),
        // A member's cell in the timeline stands for the member.
        (
            json!({"features": [of_bar]}),
            json!({"cmd": "build_remove", "component": bar["component"]}),
        ),
        (
            json!({"features": [feature]}),
            json!({"cmd": "delete_feature", "uid": feature}),
        ),
        (
            json!({"bodies": [format!("{feature}.b0")]}),
            json!({"cmd": "add_feature",
                   "def": {"type": "remove_body", "bodies": [format!("{feature}.b0")]}}),
        ),
    ] {
        let open = || {
            let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
            opened.recompute();
            opened
        };
        let (mut a, mut b) = (open(), open());
        let answer = run(&mut a, {
            let mut step = set.clone();
            step["cmd"] = json!("delete_set");
            step
        });
        if own["cmd"] == "add_feature" {
            let body = own["def"].clone();
            run(
                &mut b,
                json!({"cmd": "activate_component", "component": "Plain"}),
            );
            run(&mut b, json!({"cmd": "add_feature", "def": body}));
            run(
                &mut b,
                json!({"cmd": "activate_component", "component": "C0"}),
            );
        } else {
            let own_answer = run(&mut b, own.clone());
            if own["cmd"] == "build_remove" {
                // What stays is said in the same words.
                assert_eq!(answer["notices"], own_answer["notices"], "{set}");
            }
        }
        assert_eq!(content(&a), content(&b), "{set}");
        assert_eq!(places(&a), places(&b), "{set}");
    }
}

#[test]
fn a_set_of_every_kind_goes_in_one_step_and_nothing_in_it_twice() {
    let (mut doc, post, bar) = mixed();
    let connection = ids(&operations(&doc, "connection"));
    let mount = operations(&doc, "mount");
    let screw = screw(&doc);
    let plain = occurrence_of(&doc, "Plain");
    let bracket = mounts::mounts(&doc)[0]["component"].clone();
    // A mount with Hole None is shown by its joint (mitcad#7935).
    let joint = &mount[0]["joints"][0];
    assert_eq!(joint["mounted"], bracket, "{mount:?}");
    assert_eq!(joint["uid"], mounts::mounts(&doc)[0]["joint"], "{mount:?}");
    assert_eq!(joint["occurrences"], json!([""]), "{mount:?}");
    let mount = ids(&mount);
    let bracket = doc
        .assembly()
        .occurrences_of(bracket.as_str().unwrap().parse().unwrap())
        .next()
        .unwrap()
        .uid
        .to_string();
    let block = doc
        .features()
        .find(|f| doc.assembly().name(f.component) == "Plain")
        .map(|f| f.uid.to_string())
        .unwrap();
    // The connection with its screw, the mount with its component, and a
    // component with its body.
    let plan = delete(
        &mut doc,
        json!({"components": [screw, bracket, plain], "bodies": [format!("{block}.b0")],
               "operations": [connection[0], mount[0]]}),
    );
    let going = plan["delete"].as_array().unwrap();
    assert_eq!(going.len(), 6, "{plan}");
    let place = |key: &str, value: &str| {
        going
            .iter()
            .position(|g| g[key] == json!(value))
            .unwrap_or_else(|| panic!("no {value}: {plan}"))
    };
    let with = |key: &str, value: &str| going[place(key, value)]["with"].clone();
    let connection = place("operation", connection[0].as_str().unwrap());
    assert_eq!(with("occurrence", &screw), json!(connection), "{plan}");
    assert_eq!(
        with("operation", mount[0].as_str().unwrap()),
        json!(place("occurrence", &bracket)),
        "{plan}"
    );
    assert_eq!(
        with("kind", "body"),
        json!(place("occurrence", &plain)),
        "{plan}"
    );
    // The two profiles and the component not picked are what is left, the
    // connection's holes among what went along.
    let left: Vec<String> = doc
        .assembly()
        .components
        .iter()
        .filter(|c| !c.uid.is_root())
        .map(|c| c.uid.to_string())
        .collect();
    let kept = doc
        .assembly()
        .components
        .iter()
        .find(|c| c.name == "Kept")
        .unwrap()
        .uid;
    assert_eq!(
        json!(left),
        json!([post["component"], bar["component"], kept]),
        "{plan}"
    );
    let holes = plan["along"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| a["why"] == "hole")
        .count();
    assert!(holes >= 2, "{plan}");
    // Nothing is deleted when one of the set is not in the design.
    let was = doc.to_json();
    let refused = command(
        &mut doc,
        json!({"cmd": "delete_set", "components": [post["occurrence"]],
               "operations": ["mount:C99"]}),
    )
    .unwrap_err();
    assert!(
        refused.contains("the Build operation is no longer in the design"),
        "{refused}"
    );
    assert_eq!(doc.to_json(), was);
}

#[test]
fn the_operations_at_a_place_come_the_most_particular_first() {
    let kinds = |doc: &Doc, at: Value| -> Vec<String> {
        let mut ask = at;
        ask["query"] = json!("build_operations");
        query(doc, ask)["operations"]
            .as_array()
            .unwrap()
            .iter()
            .map(|op| op["kind"].as_str().unwrap().to_owned())
            .collect()
    };
    let (doc, post, bar) = mixed();
    let screw = screw(&doc);
    assert_eq!(
        kinds(&doc, json!({"occurrence": screw})),
        ["connection"],
        "a screw is of its connection"
    );
    // A hole's face on the post, and the post's own face far from anything.
    let hole = operations(&doc, "connection")[0]["features"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| f["uid"].as_str()?.parse().ok())
        .find(|f| {
            doc.feature(*f).is_some_and(|e| {
                e.component == component(&post)
                    && matches!(e.def, mitcad_model::features::FeatureDef::Hole(_))
            })
        })
        .unwrap();
    assert_eq!(
        kinds(
            &doc,
            json!({"occurrence": post["occurrence"], "feature": hole,
                   "point": [10.0, 0.0, 110.0]})
        ),
        ["connection"]
    );
    assert!(
        kinds(
            &doc,
            json!({"occurrence": bar["occurrence"], "point": [10.0, 0.0, 180.0]})
        )
        .is_empty(),
        "a plain profile is no operation"
    );
    // A mitered end before its whole frame; the member's middle only that.
    // The miters' cuts clip the members' boxes, as the geometry does: how far
    // an end reaches is the section's size.
    let mut doc = design();
    doc.kernel().half_space_cuts.set(true);
    let sketch = lines::sketch(&mut doc, &lines::SQUARE, &lines::SIDES);
    let answer = place(&mut doc, lines::fields(&sketch, None, "mitre"));
    all_ok(&doc);
    let member = answer["members"][0].as_str().unwrap().parse().unwrap();
    let path: Vec<String> = doc.assembly().paths_to(member)[0]
        .iter()
        .map(ToString::to_string)
        .collect();
    let at = |z: f64| json!({"occurrence": path.join("/"), "point": [10.0, 0.0, z]});
    assert_eq!(kinds(&doc, at(3.0)), ["ends", "line_frame"]);
    assert_eq!(kinds(&doc, at(250.0)), ["line_frame"]);
}
