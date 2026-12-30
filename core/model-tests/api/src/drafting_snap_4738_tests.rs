// SPDX-License-Identifier: MIT
//! Snaps and tracking in a drawing's spaces (mitcad#4738): the query
//! `drafting_snap` finds an end and an intersection of a drawing's lines,
//! a drawing's settings (`drafting_snap_settings`, one undo step) change
//! which snaps run, the command line's base point drives polar tracking,
//! `END` typed at a point prompt snaps the next click to an end alone and
//! the click after to the running snaps again, `TT` points and points
//! acquired by resting send tracking paths until the next point is given.

use serde_json::{Value, json};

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
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// A design with one drawing, D1, whose model space has two lines
/// crossing at (50, 50) and a third along the x axis from 200 to 300.
fn drawing() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [100, 100]},
            {"type": "LINE", "start": [0, 100], "end": [100, 0]},
            {"type": "LINE", "start": [200, 0], "end": [300, 0]}
        ]}),
    );
    doc
}

/// Where a click at `at` lands in D1's model space.
fn snap_at(doc: &Document<MockKernel>, at: [f64; 2], aperture: f64) -> Value {
    query(
        doc,
        json!({"query": "drafting_snap", "drawing": "D1", "at": at, "aperture": aperture}),
    )
}

fn point(r: &Value) -> [f64; 2] {
    let p = r["point"].as_array().unwrap_or_else(|| panic!("{r}"));
    [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9
}

fn typed(doc: &mut Document<MockKernel>, text: &str) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "text", "text": text}}),
    )
}

fn click(doc: &mut Document<MockKernel>, at: [f64; 2]) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "point", "at": at}}),
    )
}

#[test]
fn the_running_snaps_find_ends_and_intersections_and_the_settings_change_them() {
    let mut doc = drawing();
    let r = snap_at(&doc, [49.0, 51.5], 3.0);
    assert_eq!(r["snap"], "intersection", "{r}");
    assert!(near(point(&r), [50.0, 50.0]), "{r}");
    assert_eq!(r["entities"].as_array().unwrap().len(), 2, "{r}");
    assert_eq!(r["hint"], "Intersection");
    assert_eq!(r["drawing"], "D1");
    // Through the index: the two lines near the point only.
    assert!(r["looked_at"].as_u64().unwrap() <= 2, "{r}");
    let r = snap_at(&doc, [299.0, 1.0], 3.0);
    assert_eq!(r["snap"], "endpoint", "{r}");
    assert!(near(point(&r), [300.0, 0.0]));

    let r = command(
        &mut doc,
        json!({"cmd": "drafting_snap_settings", "drawing": "D1", "running": ["midpoint"]}),
    );
    assert_eq!(r["snaps"]["running"], json!(["midpoint"]), "{r}");
    let undo = query(&doc, json!({"query": "document"}))["undo"].clone();
    assert!(
        undo.as_str().unwrap().starts_with("Change the snaps of"),
        "{undo}"
    );
    let r = snap_at(&doc, [250.5, 1.0], 3.0);
    assert_eq!(r["snap"], "midpoint", "{r}");
    assert!(near(point(&r), [250.0, 0.0]));
    // Off: the pointer itself.
    command(
        &mut doc,
        json!({"cmd": "drafting_snap_settings", "drawing": "D1", "object_snaps": false}),
    );
    let r = snap_at(&doc, [250.5, 1.0], 3.0);
    assert!(r.get("snap").is_none(), "{r}");
    assert!(near(point(&r), [250.5, 1.0]));
    // Refused, nothing changed.
    let error = doc
        .command(
            &json!({"cmd": "drafting_snap_settings", "drawing": "D1", "polar_angle": 0})
                .to_string(),
        )
        .unwrap_err();
    assert!(error.to_string().contains("polar angle"), "{error}");
    assert!(
        doc.query(
            &json!({"query": "drafting_snap", "drawing": "D1", "at": [0, 0], "aperture": -1})
                .to_string()
        )
        .is_err()
    );
}

#[test]
fn an_override_holds_for_the_next_click_and_tracking_from_the_command_line() {
    let mut doc = drawing();
    typed(&mut doc, "l");
    typed(&mut doc, "0,200");
    // Polar tracking from the base point, every 90°.
    let r = snap_at(&doc, [100.5, 199.2], 2.0);
    assert_eq!(r["guide"], "polar", "{r}");
    assert!(near(point(&r), [100.5, 200.0]), "{r}");
    assert_eq!(r["hint"], "Polar: 100.5000 < 0°");

    // END: an end alone for the next click.
    let r = typed(&mut doc, "end");
    assert_eq!(r["prompt"]["snap"], "endpoint", "{r}");
    let r = snap_at(&doc, [49.0, 51.5], 3.0);
    assert!(r.get("snap").is_none(), "no intersection under END: {r}");
    let r = snap_at(&doc, [99.0, 1.0], 3.0);
    assert_eq!(r["snap"], "endpoint", "{r}");
    let at = point(&r);
    click(&mut doc, at);
    // The click after: the running snaps again.
    let r = snap_at(&doc, [49.0, 51.5], 3.0);
    assert_eq!(r["snap"], "intersection", "{r}");

    // TT: a temporary tracking point for the next point.
    typed(&mut doc, "tt");
    let r = typed(&mut doc, "100,300");
    assert_eq!(r["prompt"]["tracking"], json!([[100.0, 300.0]]), "{r}");
    let r = snap_at(&doc, [0.5, 299.5], 2.0);
    assert_eq!(r["guide"], "tracking", "{r}");
    assert!(near(point(&r), [0.5, 300.0]), "{r}");
    assert_eq!(r["acquired"][0]["at"], json!([100.0, 300.0]), "{r}");
    // Where the polar ray up from the base point crosses its path.
    let r = snap_at(&doc, [100.3, 299.6], 2.0);
    assert_eq!(r["guide"], "tracking", "{r}");
    assert!(near(point(&r), [100.0, 300.0]), "{r}");
    assert_eq!(r["lines"].as_array().unwrap().len(), 2, "{r}");

    // Resting on an end acquires it; its vertical path then tracks.
    let rest = |doc: &Document<MockKernel>, time: f64| {
        query(
            doc,
            json!({"query": "drafting_snap", "drawing": "D1", "at": [199.5, 0.5],
                   "aperture": 3, "time": time}),
        )
    };
    rest(&doc, 10.0);
    let r = rest(&doc, 10.5);
    let acquired = r["acquired"].as_array().unwrap();
    assert!(
        acquired
            .iter()
            .any(|a| a["at"] == json!([200.0, 0.0]) && a["snap"] == "endpoint"),
        "{r}"
    );
    let r = snap_at(&doc, [200.3, 150.0], 2.0);
    assert_eq!(r["guide"], "tracking", "{r}");
    assert!(near(point(&r), [200.0, 150.0]), "{r}");
    // A point given: the acquired points and the TT point are dropped.
    click(&mut doc, [100.0, 100.0]);
    let r = snap_at(&doc, [200.3, 150.0], 2.0);
    assert!(r.get("guide").is_none(), "{r}");
    assert_eq!(r["acquired"], json!([]), "{r}");
}

/// The toggles (owner's decisions of 14.12.2026: F3 snaps, F8 ortho, F10
/// polar, F11 tracking and their buttons): the drawing query gives their
/// state as `drafting_snaps`, and turning one while a command runs keeps
/// the command going from its base point.
#[test]
fn the_drawing_query_gives_the_toggles_and_a_toggle_keeps_the_running_command() {
    let mut doc = drawing();
    let toggles = |doc: &Document<MockKernel>| {
        let answer = query(
            doc,
            json!({"query": "drawing", "drawing": "D1", "geometry": false}),
        );
        answer["drafting_snaps"].clone()
    };
    let t = toggles(&doc);
    assert_eq!(t["object_snaps"], true, "{t}");
    assert_eq!(t["ortho"], false, "{t}");
    assert_eq!(t["polar"], true, "{t}");
    assert_eq!(t["tracking"], true, "{t}");

    typed(&mut doc, "l");
    typed(&mut doc, "0,200");
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_snap_settings", "drawing": "D1", "ortho": true}),
    );
    assert_eq!(r["snaps"]["ortho"], true, "{r}");
    let t = toggles(&doc);
    assert_eq!(t["ortho"], true, "{t}");
    // Line still asks from its base point: ortho holds the pointer to the
    // axis through it.
    let r = snap_at(&doc, [100.5, 230.0], 2.0);
    assert_eq!(r["guide"], "ortho", "{r}");
    assert!(near(point(&r), [100.5, 200.0]), "{r}");
    let r = typed(&mut doc, "100,200");
    assert_eq!(r["command"], "line", "{r}");
    assert!(r.get("ended").is_none(), "{r}");

    // Turned off again: the drawing's state follows.
    command(
        &mut doc,
        json!({"cmd": "drafting_snap_settings", "drawing": "D1",
               "object_snaps": false, "ortho": false}),
    );
    let t = toggles(&doc);
    assert_eq!(t["object_snaps"], false, "{t}");
    assert_eq!(t["ortho"], false, "{t}");
}

/// The Object snap menu's choices (mitcad#7755): kinds turned on snap beside
/// the drawing's running ones, one turned off does not, and neither the
/// master switch nor a typed override gives way to them.
#[test]
fn kinds_turned_on_or_off_for_a_query_run_beside_the_drawings_own() {
    let mut doc = drawing();
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "POINT", "at": [150, 50]},
            {"type": "CIRCLE", "center": [400, 0], "radius": 20}
        ]}),
    );
    let snap = |doc: &Document<MockKernel>, at: [f64; 2], extra: Value| {
        let mut asked = json!({"query": "drafting_snap", "drawing": "D1", "at": at, "aperture": 3});
        if let (Some(asked), Some(extra)) = (asked.as_object_mut(), extra.as_object()) {
            asked.extend(extra.clone());
        }
        query(doc, asked)
    };
    let on = json!({"midpoint": true, "node": true, "perpendicular": true, "tangent": true});
    // From (360, 0) the tangent touches the circle at 120°.
    let touch = [390.0, 20.0 * 120f64.to_radians().sin()];
    for (at, base, kind, target) in [
        ([250.5, 1.0], None, "midpoint", [250.0, 0.0]),
        ([299.0, 1.0], None, "endpoint", [300.0, 0.0]),
        ([150.5, 50.5], None, "node", [150.0, 50.0]),
        ([400.5, 0.5], None, "center", [400.0, 0.0]),
        (
            [231.0, 0.5],
            Some([230.0, 40.0]),
            "perpendicular",
            [230.0, 0.0],
        ),
        ([389.5, 17.8], Some([360.0, 0.0]), "tangent", touch),
    ] {
        let mut extra = json!({"running_changes": on});
        if let Some(base) = base {
            extra["base"] = json!(base);
        }
        let r = snap(&doc, at, extra);
        assert_eq!(r["snap"], kind, "{r}");
        assert!(near(point(&r), target), "{r}");
    }
    // A typed override alone; the master switch over all of them.
    let r = snap(
        &doc,
        [250.5, 1.0],
        json!({"running_changes": on, "snap": "endpoint"}),
    );
    assert!(r.get("snap").is_none(), "{r}");
    command(
        &mut doc,
        json!({"cmd": "drafting_snap_settings", "drawing": "D1", "object_snaps": false}),
    );
    let r = snap(&doc, [250.5, 1.0], json!({"running_changes": on}));
    assert!(r.get("snap").is_none(), "{r}");
    // One the drawing runs turned off.
    command(
        &mut doc,
        json!({"cmd": "drafting_snap_settings", "drawing": "D1", "object_snaps": true,
               "running": ["endpoint", "midpoint"]}),
    );
    let off = json!({"running_changes": {"midpoint": false}});
    let r = snap(&doc, [250.5, 1.0], off.clone());
    assert!(r.get("snap").is_none(), "{r}");
    let r = snap(&doc, [299.0, 1.0], off);
    assert_eq!(r["snap"], "endpoint", "{r}");
}

// --- The Origin snap (mitcad#5932) ----------------------------------------------

/// A design with one drawing, D1, with nothing drawn.
fn empty_drawing() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    doc
}

/// The `LINE`s of D1's model space, as start and end.
fn lines_of(doc: &Document<MockKernel>) -> Vec<([f64; 2], [f64; 2])> {
    let r = query(
        doc,
        json!({"query": "drafting_query", "drawing": "D1",
               "window": [[-1000, -1000], [1000, 1000]]}),
    );
    let xy = |v: &Value| {
        let p = v.as_array().unwrap_or_else(|| panic!("{v}"));
        [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]
    };
    r["entities"]
        .as_array()
        .unwrap_or_else(|| panic!("{r}"))
        .iter()
        .filter(|e| e["type"] == "LINE")
        .map(|e| (xy(&e["start"]), xy(&e["end"])))
        .collect()
}

#[test]
fn the_origin_snaps_in_a_new_drawing_and_a_click_there_gives_it_exactly() {
    let mut doc = empty_drawing();
    let snaps = query(&doc, json!({"query": "drawing", "drawing": "D1"}))["drafting_snaps"].clone();
    assert!(
        snaps["running"]
            .as_array()
            .unwrap()
            .contains(&json!("origin")),
        "{snaps}"
    );
    let r = typed(&mut doc, "l");
    assert_eq!(r["command"], "line", "{r}");
    let r = snap_at(&doc, [0.4, -0.3], 1.0);
    assert_eq!(r["snap"], "origin", "{r}");
    assert_eq!(r["hint"], "Origin", "{r}");
    assert_eq!(point(&r), [0.0, 0.0], "{r}");
    click(&mut doc, point(&r));
    typed(&mut doc, "10,5");
    typed(&mut doc, "");
    assert_eq!(lines_of(&doc), vec![([0.0, 0.0], [10.0, 5.0])]);
    // Away from it: nothing.
    let r = snap_at(&doc, [3.0, 3.0], 1.0);
    assert!(r.get("snap").is_none(), "{r}");

    // The line's end on the origin is the line's snap now.
    let r = snap_at(&doc, [0.2, -0.3], 1.0);
    assert_eq!(r["snap"], "endpoint", "{r}");
    assert_eq!(point(&r), [0.0, 0.0], "{r}");

    // A moved and turned UCS, in a drawing with nothing drawn: its origin
    // and the world's.
    let mut doc = empty_drawing();
    typed(&mut doc, "ucs");
    typed(&mut doc, "20,10");
    typed(&mut doc, "@10<30");
    let r = snap_at(&doc, [20.4, 9.8], 1.0);
    assert_eq!(r["snap"], "origin", "{r}");
    assert!(near(point(&r), [20.0, 10.0]), "{r}");
    let r = snap_at(&doc, [0.2, -0.3], 1.0);
    assert_eq!(r["snap"], "origin", "{r}");
    assert_eq!(point(&r), [0.0, 0.0], "{r}");
}
