// SPDX-License-Identifier: MIT
//! References between the entries of a `model_command` array (mitcad#1897),
//! with the mock kernel: a parametric closed outline with a clockwise arc,
//! its constraints and dimensions and the extrusion of it, built in one
//! array without predicting an id; wrongly typed references; a refused
//! entry undoing the entries before it, and a failed feature stopping the
//! array with the earlier work kept; a spline's ends taken by name, and a
//! closed spline's refused (mitcad#4247); a corner of two profiles, the
//! second on a frame named inside a text (mitcad#7465).
//!
//! [`run`] runs an array as both MCP servers do (`core/ffi/src/mcp.rs`
//! `run_commands`, `app/MainWindowMcp.cpp`), with the shared rules of
//! `mitcad_mcp` (`check_refs`, `resolve_entry`, `entry_failed`); the
//! servers' own runs are `tools/cli/mcp-array-refs-test.cmake`.

use serde_json::{Value, json};

use mitcad_mcp::{check_refs, entry_failed, resolve_entry};
use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(
        &doc.query(&query.to_string())
            .unwrap_or_else(|e| panic!("{query}: {e}")),
    )
    .unwrap()
}

fn undo_depth(doc: &Document<MockKernel>) -> u64 {
    query(doc, json!({"query": "document"}))["undo_depth"]
        .as_u64()
        .unwrap()
}

/// A profile picked by a point inside it becomes its region, on the
/// document as the entries before left it (as `mcp_resolve_command`).
fn profiles_by_point(doc: &Document<MockKernel>, mut command: Value) -> Result<Value, String> {
    let Some(profiles) = command
        .pointer("/def/profiles")
        .and_then(Value::as_array)
        .cloned()
    else {
        return Ok(command);
    };
    let mut picked = Vec::with_capacity(profiles.len());
    for profile in &profiles {
        let request = match (profile.get("sketch"), profile.get("point")) {
            (Some(sketch), Some(point)) => {
                json!({"query": "profiles", "sketch": sketch, "point": point})
            }
            _ => {
                picked.push(profile.clone());
                continue;
            }
        };
        let found: Value =
            serde_json::from_str(&doc.query(&request.to_string()).map_err(|e| e.to_string())?)
                .unwrap();
        let [one] = found.as_array().map(Vec::as_slice).unwrap_or_default() else {
            return Err(format!("no single profile region: {request} found {found}"));
        };
        picked.push(json!({"sketch": one["sketch"], "region": one["region"]}));
    }
    command["def"]["profiles"] = Value::Array(picked);
    Ok(command)
}

/// Runs `entries` as one `model_command` array: names and references
/// checked before anything runs; each entry's references replaced by the
/// results before it right before it runs; a refused entry undoes the
/// entries before it (`applied` false, `entry`, `undone`); an entry whose
/// added or edited feature fails stops the array, applied (`stopped_at`).
fn run(doc: &mut Document<MockKernel>, entries: &[Value]) -> Value {
    let list: Vec<&Value> = entries.iter().collect();
    if let Err((entry, error)) = check_refs(&list) {
        return json!({"applied": false, "entry": entry, "error": error, "undone": 0});
    }
    let depth = undo_depth(doc);
    let mut results: Vec<Value> = Vec::new();
    let mut stopped = Value::Null;
    for i in 0..list.len() {
        let ran = resolve_entry(&list, i, &results)
            .and_then(|command| profiles_by_point(doc, command))
            .and_then(|command| doc.command(&command.to_string()).map_err(|e| e.to_string()));
        match ran {
            Ok(text) => {
                let result: Value = serde_json::from_str(&text).unwrap();
                let failed = entry_failed(&result);
                results.push(result);
                if failed && i + 1 < list.len() {
                    stopped = json!(i);
                    break;
                }
            }
            Err(error) => {
                let mut undone = 0;
                while undo_depth(doc) > depth {
                    command(doc, json!({"cmd": "undo"}));
                    undone += 1;
                }
                return json!({"applied": false, "entry": i, "undone": undone,
                              "error": format!("commands[{i}]: {error}")});
            }
        }
    }
    json!({"applied": true, "ran": results.len(), "results": results, "stopped_at": stopped})
}

fn sketch(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "sketch", "uid": uid}))
}

fn entity(s: &Value, id: &Value) -> Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == *id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
        .clone()
}

fn assert_at(s: &Value, id: &Value, expected: [f64; 2]) {
    let at = &entity(s, id)["at"];
    let (x, y) = (at[0].as_f64().unwrap(), at[1].as_f64().unwrap());
    let close = |a: f64, b: f64| (a - b).abs() <= 1e-6 * b.abs().max(1.0);
    assert!(
        close(x, expected[0]) && close(y, expected[1]),
        "{id} is at ({x}, {y}), not {expected:?}"
    );
}

/// The parameters, then a closed outline on Sketch1 drawn by references:
/// a line along the bottom, one up the right side, a clockwise arc across
/// the top that sags inwards, and a line down the left side to the first
/// point; its constraints and the arc's radius; then its extrusion. Its
/// coordinates follow w and h, the arc's sag is 10 at w = 60 (radius 50).
fn outline() -> Vec<Value> {
    vec![
        json!({"cmd": "add_parameter", "name": "w", "value": 60}),
        json!({"cmd": "add_parameter", "name": "h", "value": 40}),
        json!({"cmd": "add_parameter", "name": "t", "value": 5}),
        json!({"cmd": "sketch.create", "as": "sk"}),
        json!({"cmd": "sketch.add_line", "sketch": {"ref": "sk.uid"}, "as": "l1",
               "start": ["0", "0"], "end": ["w", 0]}),
        json!({"cmd": "sketch.add_line", "sketch": {"ref": "sk.uid"}, "as": "l2",
               "start": {"ref": "l1.end"}, "end": ["w", "h"]}),
        json!({"cmd": "sketch.arc", "sketch": {"ref": "sk.uid"}, "as": "a1",
               "mode": "three_point", "start": {"ref": "l2.end"}, "through": [30, 30],
               "end": [0, "h"]}),
        json!({"cmd": "sketch.add_line", "sketch": {"ref": "sk.uid"}, "as": "l3",
               "start": {"ref": "a1.end"}, "end": {"ref": "l1.start"}}),
        json!({"cmd": "sketch.add_constraint", "sketch": {"ref": "sk.uid"},
               "constraint": {"type": "horizontal", "line": {"ref": "l1.made.0"}}}),
        json!({"cmd": "sketch.add_constraint", "sketch": {"ref": "sk.uid"},
               "constraint": {"type": "vertical", "line": {"ref": "l3.made.0"}}}),
        json!({"cmd": "sketch.add_dimension", "sketch": {"ref": "sk.uid"}, "as": "radius",
               "dimension": {"type": "radius", "curve": {"ref": "a1.made.0"}}}),
        json!({"cmd": "add_feature", "as": "body",
               "def": {"type": "extrude",
                       "profiles": [{"sketch": {"ref": "sk.uid"}, "point": [30, 10]}],
                       "extent": {"type": "distance", "distance": "t"},
                       "operation": "new_body"}}),
    ]
}

#[test]
fn a_parametric_outline_with_a_clockwise_arc_and_its_extrusion_in_one_array() {
    let mut d = Document::new(MockKernel::default());
    let entries = outline();
    let ran = run(&mut d, &entries);
    assert_eq!(ran["applied"], true, "{ran}");
    assert_eq!(ran["ran"], entries.len(), "{ran}");
    assert!(ran["stopped_at"].is_null(), "{ran}");
    let results = &ran["results"];
    let sk = results[3]["uid"].as_str().unwrap().to_owned();
    // Fully constrained and dimensioned once the arc's radius is in.
    assert_eq!(results[10]["status"]["dof"], 0, "{}", results[10]);
    // The extrusion of the outline made a body.
    assert!(
        results[11].get("failed_features").is_none(),
        "{}",
        results[11]
    );
    assert_eq!(
        query(&d, json!({"query": "bodies"}))
            .as_array()
            .unwrap()
            .len(),
        1
    );
    // One undo step for the whole array is the servers' merge_undo; here
    // each entry is one.
    let s = sketch(&d, &sk);
    let (first, corner) = (&results[4]["inputs"]["start"], &results[4]["inputs"]["end"]);
    let (top_right, top_left) = (&results[5]["inputs"]["end"], &results[6]["inputs"]["end"]);
    assert_at(&s, first, [0.0, 0.0]);
    assert_at(&s, corner, [60.0, 0.0]);
    assert_at(&s, top_right, [60.0, 40.0]);
    assert_at(&s, top_left, [0.0, 40.0]);
    // The references joined the curves: l2 starts at l1's end, the arc at
    // l2's end, l3 runs from the arc's end as written to the first point.
    assert_eq!(results[5]["inputs"]["start"], *corner);
    assert_eq!(results[6]["inputs"]["start"], *top_right);
    assert_eq!(results[7]["inputs"]["start"], *top_left);
    assert_eq!(results[7]["inputs"]["end"], *first);
    // The arc is clockwise as written: stored counter-clockwise from its
    // end to its start, while a1.end named the end as written.
    let arc = entity(&s, &results[6]["made"][0]);
    assert_eq!(arc["start"], *top_left, "{arc}");
    assert_eq!(arc["end"], *top_right, "{arc}");

    // Changing the parameters moves the geometry they drive.
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "w", "value": 80}),
    );
    let s = sketch(&d, &sk);
    assert!(s["error"].is_null(), "{s}");
    assert_at(&s, corner, [80.0, 0.0]);
    assert_at(&s, top_right, [80.0, 40.0]);
    assert_at(&s, top_left, [0.0, 40.0]);
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "h", "value": 45}),
    );
    let s = sketch(&d, &sk);
    assert_at(&s, top_right, [80.0, 45.0]);
    assert_at(&s, top_left, [0.0, 45.0]);
    assert_at(&s, first, [0.0, 0.0]);
}

#[test]
fn a_reference_that_names_nothing_or_the_wrong_kind_undoes_the_entries_before_it() {
    let mut d = Document::new(MockKernel::default());
    for (i, field, bad, says) in [
        // A curve where a line takes a point.
        (7, "end", json!({"ref": "l1.made.0"}), "not a point"),
        // A path the result does not have.
        (5, "start", json!({"ref": "l1.finish"}), "has no finish"),
        // The arc made no point at its through.
        (7, "start", json!({"ref": "a1.through"}), "is null"),
    ] {
        let mut entries = outline();
        entries[i][field] = bad;
        let ran = run(&mut d, &entries);
        assert_eq!(ran["applied"], false, "{ran}");
        assert_eq!(ran["entry"], i, "{ran}");
        assert!(ran["undone"].as_u64().unwrap() > 0, "{ran}");
        let error = ran["error"].as_str().unwrap();
        assert!(error.starts_with(&format!("commands[{i}]: ")), "{error}");
        assert!(error.contains(says), "{error}");
        // The entries before it are undone: no parameter, no sketch.
        assert_eq!(undo_depth(&d), 0, "{ran}");
        assert_eq!(query(&d, json!({"query": "parameters"})), json!([]));
        let timeline = query(&d, json!({"query": "timeline"}));
        assert_eq!(timeline["features"], json!([]), "{timeline}");
    }
}

#[test]
fn a_failed_feature_stops_the_array_and_keeps_what_ran() {
    let mut d = Document::new(MockKernel::default());
    d.kernel().fail.borrow_mut().insert("extrude");
    let mut entries = outline();
    // An entry after the extrusion, which does not run.
    entries.push(json!({"cmd": "rename_feature", "uid": {"ref": "body.uid"},
                        "name": "Plate"}));
    let ran = run(&mut d, &entries);
    assert_eq!(ran["applied"], true, "{ran}");
    assert_eq!(ran["stopped_at"], 11, "{ran}");
    assert_eq!(ran["ran"], 12, "{ran}");
    let failed = &ran["results"][11]["failed_features"];
    assert_eq!(failed[0]["edited"], true, "{ran}");
    // The sketch and the failed extrusion stay in the timeline.
    let timeline = query(&d, json!({"query": "timeline"}));
    let features = timeline["features"].as_array().unwrap();
    assert_eq!(features.len(), 2, "{timeline}");
    assert_eq!(features[1]["type"], "extrude", "{timeline}");
    assert_eq!(features[1]["status"], "error", "{timeline}");
}

/// A chain of centre-mode arcs in one array (mitcad#3713): the first arc's
/// `end` is a direction, and its result names the end point the arc made
/// there as `inputs.end`, so the second arc starts at it, joined, whichever
/// way the first arc turns.
#[test]
fn a_center_mode_arc_names_its_end_point_for_the_next_entry() {
    let center: [f64; 2] = [14.571, 321.38];
    let start: [f64; 2] = [17.029, 323.1];
    let toward: [f64; 2] = [12.079, 319.711];
    // The first arc's end: on its circle, toward the direction written.
    let radius = (start[0] - center[0]).hypot(start[1] - center[1]);
    let (dx, dy) = (toward[0] - center[0], toward[1] - center[1]);
    let length = dx.hypot(dy);
    let end_at = [
        center[0] + dx / length * radius,
        center[1] + dy / length * radius,
    ];
    for clockwise in [false, true] {
        let mut d = Document::new(MockKernel::default());
        let entries = vec![
            json!({"cmd": "sketch.create", "plane": "yz", "upright": true, "as": "sf"}),
            json!({"cmd": "sketch.arc", "sketch": {"ref": "sf.uid"}, "mode": "center",
                   "center": center, "start": start, "end": toward,
                   "clockwise": clockwise, "as": "a1"}),
            json!({"cmd": "sketch.arc", "sketch": {"ref": "sf.uid"}, "mode": "center",
                   "center": center, "start": {"ref": "a1.end"}, "end": [15.37, 318.488]}),
        ];
        let ran = run(&mut d, &entries);
        assert_eq!(ran["applied"], true, "clockwise {clockwise}: {ran}");
        assert_eq!(ran["ran"], 3, "{ran}");
        // The array's steps as one, as the servers merge them.
        command(
            &mut d,
            json!({"cmd": "merge_undo", "depth": 0, "label": "Commands"}),
        );
        assert_eq!(undo_depth(&d), 1, "{ran}");
        let results = &ran["results"];
        let sk = results[0]["uid"].as_str().unwrap().to_owned();
        let s = sketch(&d, &sk);
        // a1.end is the first arc's end point, where its direction points.
        let a1_end = &results[1]["inputs"]["end"];
        assert!(a1_end.is_string(), "{}", results[1]);
        assert_at(&s, a1_end, end_at);
        let a1_start = &results[1]["inputs"]["start"];
        assert_at(&s, a1_start, start);
        // Stored counter-clockwise: a clockwise arc from its end as written.
        let arc = entity(&s, &results[1]["made"][0]);
        if clockwise {
            assert_eq!(arc["start"], *a1_end, "{arc}");
            assert_eq!(arc["end"], *a1_start, "{arc}");
        } else {
            assert_eq!(arc["start"], *a1_start, "{arc}");
            assert_eq!(arc["end"], *a1_end, "{arc}");
        }
        // The second arc starts at that same point: joined.
        assert_eq!(results[2]["inputs"]["start"], *a1_end, "{}", results[2]);
        let second = entity(&s, &results[2]["made"][0]);
        assert_eq!(second["start"], *a1_end, "{second}");
        assert!(results[2]["inputs"]["end"].is_string(), "{}", results[2]);
        // One undo takes the whole array back.
        command(&mut d, json!({"cmd": "undo"}));
        assert_eq!(undo_depth(&d), 0);
        let timeline = query(&d, json!({"query": "timeline"}));
        assert_eq!(timeline["features"], json!([]), "{timeline}");
    }
}

/// A spline then a line from its end (mitcad#4247): the spline's result
/// names the points at its own two ends `inputs.start` and `inputs.end`.
fn spline_then_line(mut spline: Value) -> Vec<Value> {
    spline["cmd"] = json!("sketch.spline");
    spline["sketch"] = json!({"ref": "sk.uid"});
    spline["as"] = json!("s");
    vec![
        json!({"cmd": "sketch.create", "name": "Spl", "plane": "xy", "as": "sk"}),
        spline,
        json!({"cmd": "sketch.add_line", "sketch": {"ref": "sk.uid"},
               "start": {"ref": "s.end"}, "end": [20, -10]}),
    ]
}

/// The reported array (mitcad#4247): a fit point spline, then a line from
/// `s.end`. It applies as one undo step, and the line starts at the
/// spline's last point, the same point (joined); `s.start` is its first.
#[test]
fn a_fit_point_spline_names_its_ends_for_the_next_entry() {
    let mut d = Document::new(MockKernel::default());
    let entries = spline_then_line(json!({"points": [[0, 0], [10, 8], [20, 0]]}));
    let ran = run(&mut d, &entries);
    assert_eq!(ran["applied"], true, "{ran}");
    assert_eq!(ran["ran"], 3, "{ran}");
    command(
        &mut d,
        json!({"cmd": "merge_undo", "depth": 0, "label": "Commands"}),
    );
    assert_eq!(undo_depth(&d), 1, "{ran}");
    let results = &ran["results"];
    let s = sketch(&d, results[0]["uid"].as_str().unwrap());
    let inputs = &results[1]["inputs"];
    // The points as written stay as they were.
    let points = inputs["points"].as_array().unwrap();
    assert_eq!(points.len(), 3, "{inputs}");
    assert_eq!(inputs["start"], points[0], "{inputs}");
    assert_eq!(inputs["end"], points[2], "{inputs}");
    assert_at(&s, &inputs["start"], [0.0, 0.0]);
    assert_at(&s, &inputs["end"], [20.0, 0.0]);
    let spline = entity(&s, &results[1]["made"][0]);
    assert_eq!(spline["points"][0], inputs["start"], "{spline}");
    assert_eq!(spline["points"][2], inputs["end"], "{spline}");
    // The line starts at that same point: joined.
    assert_eq!(
        results[2]["inputs"]["start"], inputs["end"],
        "{}",
        results[2]
    );
    let line = entity(&s, &results[2]["made"][0]);
    assert_eq!(line["start"], inputs["end"], "{line}");
    assert_at(&s, &line["end"], [20.0, -10.0]);
    // `s.start` resolves too, to the first point.
    let from_start = [
        entries[1].clone(),
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": {"ref": "s.start"},
               "end": [0, -10]}),
    ];
    let resolved = resolve_entry(
        &from_start.iter().collect::<Vec<_>>(),
        1,
        &[results[1].clone()],
    )
    .unwrap();
    assert_eq!(resolved["start"], inputs["start"], "{resolved}");
    // One undo takes the whole array back.
    command(&mut d, json!({"cmd": "undo"}));
    assert_eq!(undo_depth(&d), 0);
    let timeline = query(&d, json!({"query": "timeline"}));
    assert_eq!(timeline["features"], json!([]), "{timeline}");
}

/// A degree-3 spline by control points (mitcad#4247): `s.start` and
/// `s.end` are where the curve ends, its first and last control points,
/// not the inner poles, which the curve does not pass through.
#[test]
fn a_control_point_spline_names_the_curves_ends_not_its_inner_poles() {
    let mut d = Document::new(MockKernel::default());
    let entries =
        spline_then_line(json!({"points": [[0, 0], [5, 10], [15, 10], [20, 0]], "degree": 3}));
    let ran = run(&mut d, &entries);
    assert_eq!(ran["applied"], true, "{ran}");
    assert_eq!(ran["ran"], 3, "{ran}");
    let results = &ran["results"];
    let s = sketch(&d, results[0]["uid"].as_str().unwrap());
    let inputs = &results[1]["inputs"];
    let spline = entity(&s, &results[1]["made"][0]);
    assert_eq!(spline["degree"], 3, "{spline}");
    let control = spline["control"].as_array().unwrap();
    assert_eq!(control.len(), 4, "{spline}");
    assert_eq!(inputs["start"], control[0], "{inputs}");
    assert_eq!(inputs["end"], control[3], "{inputs}");
    for inner in &control[1..3] {
        assert_ne!(inputs["start"], *inner, "{inputs}");
        assert_ne!(inputs["end"], *inner, "{inputs}");
    }
    assert_at(&s, &inputs["start"], [0.0, 0.0]);
    assert_at(&s, &inputs["end"], [20.0, 0.0]);
    // The line starts at the curve's end point: joined.
    let line = entity(&s, &results[2]["made"][0]);
    assert_eq!(line["start"], inputs["end"], "{line}");
}

/// A corner of two profiles in one array (mitcad#7465): the second goes on
/// the first one's end B, whose frame is named with the `part` of the
/// first one's answer inside a text; `mounts` lists that frame, and
/// `lifted` and `axis` say that a lying part rests on its point's plane.
#[test]
fn a_corner_of_two_profiles_is_built_in_one_array() {
    use mitcad_model_tests_support::test_library;
    let mut d = test_library::design();
    let ran = run(
        &mut d,
        &[
            json!({"cmd": "build_place", "part": test_library::part("p30"), "as": "a",
                   "at": {"point": [0, 0, 0], "direction": [1, 0, 0]}, "length": 400}),
            json!({"cmd": "build_place", "part": test_library::part("p30"), "length": 200,
                   "at": {"occurrence": {"ref": "a.occurrence"}, "place": "end",
                          "geometry": {"mount": {"ref": "<a.part>:mount(end_b)"}},
                          "direction": [0, 1, 0]}}),
        ],
    );
    assert_eq!(ran["applied"], true, "{ran}");
    assert_eq!(ran["ran"], 2, "{ran}");
    let (first, second) = (&ran["results"][0], &ran["results"][1]);
    assert!(
        first["mounts"]
            .as_array()
            .unwrap()
            .contains(&json!("end_b")),
        "{first}"
    );
    assert_eq!(
        first["axis"],
        json!({"start": [0.0, 0.0, 15.0], "direction": [1.0, 0.0, 0.0]}),
        "{first}"
    );
    assert_eq!(
        first["lifted"],
        json!({"distance": 15.0, "direction": [0.0, 0.0, 1.0]}),
        "{first}"
    );
    assert!(first["note"].as_str().unwrap().contains("15 mm"), "{first}");
    assert_eq!(second["place"], "end", "{second}");
    // On the first one's axis, not lifted again.
    assert_eq!(second["axis"]["start"][2], 15.0, "{second}");
    assert_eq!(
        second["axis"]["direction"],
        json!([0.0, 1.0, 0.0]),
        "{second}"
    );
    assert_eq!(second.get("lifted"), None, "{second}");
    test_library::all_ok(&d);
    // The preview says the same before it is placed.
    let preview = query(
        &d,
        json!({"query": "build_preview", "part": test_library::part("p30"),
               "at": {"point": [0, 500, 0], "direction": [1, 0, 0]}, "length": 400}),
    );
    assert_eq!(preview["lifted"], first["lifted"], "{preview}");
}

/// A closed spline has no ends (mitcad#4247): its result records only its
/// `points`, and `s.end` is refused as before, the entries before it undone.
#[test]
fn a_closed_spline_has_no_ends_to_name() {
    let spline = json!({"points": [[0, 0], [10, 8], [20, 0]], "closed": true});
    let mut d = Document::new(MockKernel::default());
    let ran = run(&mut d, &spline_then_line(spline.clone())[..2]);
    assert_eq!(ran["applied"], true, "{ran}");
    let inputs = &ran["results"][1]["inputs"];
    assert_eq!(inputs["points"].as_array().unwrap().len(), 3, "{inputs}");
    assert!(inputs.get("start").is_none(), "{inputs}");
    assert!(inputs.get("end").is_none(), "{inputs}");

    let mut d = Document::new(MockKernel::default());
    let ran = run(&mut d, &spline_then_line(spline));
    assert_eq!(ran["applied"], false, "{ran}");
    assert_eq!(ran["entry"], 2, "{ran}");
    assert_eq!(ran["undone"], 2, "{ran}");
    let error = ran["error"].as_str().unwrap();
    assert!(
        error.starts_with("commands[2]: {\"ref\": \"s.end\"}: the result of entry 1 has no end"),
        "{error}"
    );
    assert_eq!(undo_depth(&d), 0, "{ran}");
    let timeline = query(&d, json!({"query": "timeline"}));
    assert_eq!(timeline["features"], json!([]), "{timeline}");
}
