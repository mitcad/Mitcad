// SPDX-License-Identifier: MIT
//! The tap drill of a tapped hole is the thread table's, in CAM as in the
//! Hole panel (mitcad#7220): Make Hole Operations looked for a 19.52 mm
//! drill for a hole tapped 1/2-14 NPT, whose tap drill is 17.47 mm, and the
//! warning of a drill too large used the same rule. The plate of
//! `holes_h1a_tests` without its boss, with tapped holes 8 deep (F9, F10, …).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::cam::library::set_user_cam_library;
use mitcad_model::testing::{MockKernel, unique_temp_dir};

use super::{command, plate_kernel, plate_with, query, wall};

/// Where the tapped holes are, in the features' order.
const PLACES: [[f64; 2]; 6] = [
    [20.0, 20.0],
    [40.0, 25.0],
    [20.0, 35.0],
    [30.0, 15.0],
    [40.0, 10.0],
    [52.0, 22.0],
];

/// What the mock kernel tells of the plate's top and the holes' walls, as
/// wide as `bores`.
fn holes_known(kernel: &MockKernel, bores: &[f64]) {
    kernel.copies_by_bounds.set(true);
    kernel.measures_selections.set(true);
    kernel.side_planes.borrow_mut().insert(
        "F1:top".into(),
        mitcad_model::kernel::Plane {
            origin: [0.0, 0.0, 10.0],
            normal: [0.0, 0.0, 1.0],
        },
    );
    for (i, (bore, at)) in bores.iter().zip(PLACES).enumerate() {
        wall(
            kernel,
            &format!("F{}:hole0.wall", 9 + i),
            [at[0], at[1], 2.0],
            [0.0, 0.0, 1.0],
            *bore,
            8.0,
            true,
            1.0,
        );
    }
}

fn tapped_hole(at: [f64; 2], bore: f64, thread: &Value) -> Value {
    json!({"type": "hole",
        "placement": {"type": "face", "body": "F1.b0", "face": "F1:top",
                      "points": [[at[0], at[1], 10]]},
        "diameter": bore, "extent": {"type": "distance", "depth": 8}, "thread": thread})
}

/// The plate with a hole tapped with each thread, bored as wide as given.
fn tapped(threads: &[(Value, f64)]) -> Document<MockKernel> {
    let mut doc = plate_with(false);
    let bores: Vec<f64> = threads.iter().map(|(_, bore)| *bore).collect();
    holes_known(doc.kernel(), &bores);
    for ((thread, bore), at) in threads.iter().zip(PLACES) {
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": tapped_hole(at, *bore, thread)}),
        );
    }
    doc
}

fn half_npt() -> (Value, f64) {
    (
        json!({"standard": "npt", "designation": "1/2-14 NPT", "taper": true}),
        17.473,
    )
}

fn drill_tool(number: u32, diameter: f64) -> Value {
    json!({"number": number, "name": format!("{diameter} mm drill"),
           "shape": {"kind": "drill", "point_angle": 118},
           "diameter": diameter, "flute_length": 40, "length": 60,
           "cutting": {"spindle_rpm": 8000, "feed": 300, "plunge_feed": 150}})
}

/// The tap drill the Hole panel fills in for a taper pipe thread.
fn panel_drill(doc: &Document<MockKernel>, standard: &str, designation: &str) -> f64 {
    let answer = query(doc, json!({"query": "thread_sizes", "standard": standard}));
    answer["standards"][0]["sizes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| {
            s["designations"]
                .as_array()
                .unwrap()
                .contains(&json!(designation))
        })
        .and_then(|s| s["tap_drill"].as_f64())
        .unwrap_or_else(|| panic!("no tap drill of {designation}: {answer:#}"))
}

/// The plan's row of the holes of a thread.
fn row<'a>(plan: &'a Value, thread: &str) -> &'a Value {
    plan["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["thread"] == json!(thread))
        .unwrap_or_else(|| panic!("no {thread}: {plan:#}"))
}

/// The group's tap drill is the Hole panel's for a taper pipe thread; a
/// straight thread's, a custom one's too, is its major diameter less its
/// pitch, as before.
#[test]
fn a_groups_tap_drill_is_the_hole_panels() {
    let doc = tapped(&[
        half_npt(),
        (
            json!({"standard": "npt", "designation": "1/4-18 NPT", "taper": true}),
            10.721,
        ),
        (
            json!({"standard": "iso_taper", "designation": "Rc 1/2", "taper": true}),
            18.1,
        ),
        (json!({"designation": "M8x1.25"}), 6.647),
        (
            json!({"standard": "unified", "designation": "1/2-13 UNC"}),
            10.584,
        ),
        (
            json!({"standard": "custom", "custom": {"major": 12, "pitch": 3}}),
            8.752,
        ),
    ]);
    let plan = query(
        &doc,
        json!({"query": "cam_hole_plan", "setup": 1, "spot": false}),
    );
    let half = panel_drill(&doc, "npt", "1/2-14 NPT");
    assert!((half - 17.473).abs() < 1e-3, "{half}");
    for (thread, drill) in [
        ("1/2-14 NPT", half),
        ("1/4-18 NPT", panel_drill(&doc, "npt", "1/4-18 NPT")),
        ("Rc 1/2", panel_drill(&doc, "iso_taper", "Rc 1/2")),
        ("M8x1.25", 6.75),
        ("1/2-13 UNC", 12.7 - 25.4 / 13.0),
        ("12x3", 9.0),
    ] {
        let found = row(&plan, thread)["drill_diameter"].as_f64().unwrap();
        assert!((found - drill).abs() < 1e-3, "{thread}: {found}, {drill}");
    }
}

/// The reported hole with a library that has a 17.5 and a 19.5 mm drill:
/// the 17.5 mm one is picked, where the 19.5 mm one was, and its Drill
/// takes it.
#[test]
fn a_half_inch_npt_hole_takes_the_17_5_mm_drill_of_a_library() {
    let _library = crate::USER_LIBRARY
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    set_user_cam_library(Some(unique_temp_dir("cam-tap-drill")));
    let mut doc = tapped(&[half_npt()]);
    command(
        &mut doc,
        json!({"cmd": "cam_tool_library_put", "library": "user", "id": "drills",
               "name": "Shop drills", "new": true}),
    );
    for (number, diameter) in [(1, 19.5), (2, 17.5)] {
        command(
            &mut doc,
            json!({"cmd": "cam_tool_library_tool_put", "library": "user", "file": "drills",
                   "tool": drill_tool(number, diameter)}),
        );
    }
    let plan = query(
        &doc,
        json!({"query": "cam_hole_plan", "setup": 1, "spot": false}),
    );
    set_user_cam_library(None);
    let picked = &row(&plan, "1/2-14 NPT")["tool"];
    assert_eq!(picked["pick"]["diameter"], json!(17.5), "{plan:#}");
    assert_eq!(picked["pick"]["from"], json!("user/drills"), "{plan:#}");
    assert!(
        picked["message"]
            .as_str()
            .unwrap()
            .contains("1/2-14 NPT hole (tap drill Ø17.473)"),
        "{plan:#}"
    );
    let drill = plan["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["name"] == json!("Drill 1/2-14 NPT (Ø17.5)"))
        .unwrap_or_else(|| panic!("{plan:#}"));
    let tool = plan["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["tool"]["number"] == drill["tool"])
        .unwrap_or_else(|| panic!("{plan:#}"));
    assert_eq!(tool["tool"]["diameter"], json!(17.5), "{plan:#}");
}

/// The warning of a drill, everywhere it is told: the operation in the
/// setup (the Browser), Generate and Post Process; none in all three when
/// there is none.
fn warned(doc: &mut Document<MockKernel>, operation: &Value) -> Option<String> {
    let setups = query(doc, json!({"query": "cam_setups"}));
    let listed = setups["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == *operation)
        .unwrap()["warning"]
        .clone();
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    let posted = query(doc, json!({"query": "cam_post", "setup": 1}));
    let all = if listed.is_null() {
        Value::Null
    } else {
        json!([listed])
    };
    assert_eq!(generated["setups"][0]["warnings"], all, "{generated:#}");
    assert_eq!(posted["warnings"], all, "{posted:#}");
    listed.as_str().map(str::to_owned)
}

/// Generate wants the hole of a cutting tap drilled to its thread's tap
/// drill: a 1/2-14 NPT tap without a Tap Drill of its own taps the hole a
/// 17.5 mm drill made, where a 19.52 mm one was asked for. A Tap Drill of
/// the tap's own, and a forming tap's half pitch, stay as they were.
#[test]
fn a_taper_pipe_tap_goes_into_the_hole_its_thread_wants() {
    let mut doc = tapped(&[half_npt()]);
    command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": "router", "tool": drill_tool(6, 17.5)}),
    );
    let input = json!([{"kind": "point", "at": {"body": "F1.b0", "face": "F9:hole0.wall"}}]);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "name": "Drill", "kind": {"type": "drill"}, "tool": 6, "inputs": input,
            "depths": {"bottom": -8}}}),
    );
    let tap = |shape: Value| {
        json!({"cmd": "cam_tool_put", "machine": "router", "tool": {
            "number": 9, "name": "Tap", "shape": shape, "diameter": 21.336,
            "flute_length": 20, "length": 60,
            "cutting": {"spindle_rpm": 8000, "feed": 14512, "plunge_feed": 14512}}})
    };
    command(&mut doc, tap(json!({"kind": "tap", "pitch": 1.814})));
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "name": "Tap", "kind": {"type": "drill", "cycle": "tapping"}, "tool": 9,
            "inputs": input, "depths": {"bottom": -2}}}),
    );
    for (shape, wanted) in [
        (json!({"kind": "tap", "pitch": 1.814}), None),
        (
            json!({"kind": "tap", "pitch": 1.814, "tap_drill": 19.0}),
            Some("Drill Ø19 below"),
        ),
        (
            json!({"kind": "tap", "pitch": 1.814, "forming": true}),
            Some("Drill Ø20.429 below"),
        ),
    ] {
        command(&mut doc, tap(shape.clone()));
        let made = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        let tapping = &made["setups"][0]["operations"][1];
        match wanted {
            None => assert_eq!(tapping["state"], json!("up_to_date"), "{made:#}"),
            Some(words) => assert!(
                tapping["error"]
                    .as_str()
                    .unwrap_or_default()
                    .contains(words),
                "{shape}: {made:#}"
            ),
        }
    }
}

/// A drilling of the 1/2-14 NPT hole with a 19.5 mm drill, saved before
/// the tap drill was right, says the drill is too large when the design is
/// opened, generated and posted, and stays as it was saved. The 17.5 mm
/// drill, and Accept Oversize, say nothing; a straight thread is told as
/// before, with the thread it has now.
#[test]
fn a_saved_drilling_of_a_taper_thread_with_too_large_a_drill_says_so() {
    let threads = [half_npt(), (json!({"designation": "M8x1.25"}), 6.647)];
    let mut doc = tapped(&threads);
    for (number, diameter) in [(5, 19.5), (6, 17.5), (7, 6.8), (8, 7.0)] {
        command(
            &mut doc,
            json!({"cmd": "cam_tool_put", "machine": "router",
                   "tool": drill_tool(number, diameter)}),
        );
    }
    let drilling = |face: &str, tool: u32| {
        json!({"name": "Holes", "kind": {"type": "drill"}, "tool": tool,
               "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": face}}],
               "depths": {"bottom": -5}})
    };
    let id = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1,
               "operation": drilling("F9:hole0.wall", 5)}),
    )["operation"]
        .clone();
    let kernel = plate_kernel();
    holes_known(&kernel, &[17.473, 6.647]);
    let saved = doc.to_json();
    let mut doc = Document::from_json(&saved, kernel).unwrap();
    // A document read from a file builds its bodies before its holes are
    // known: a setup listed before that keeps no answer for after it.
    let early = query(&doc, json!({"query": "cam_setups"}));
    let early = &early["setups"][0]["operations"][0]["warning"];
    assert!(early.is_null(), "{early}");
    doc.recompute();
    assert_eq!(
        warned(&mut doc, &id).as_deref(),
        Some(
            "Holes: the Ø19.5 drill is over the tap drill Ø17.473 of its 1/2-14 NPT holes: \
             the thread would be shallow."
        )
    );
    let kept = query(&doc, json!({"query": "cam_operations", "setup": 1}));
    assert_eq!(kept["operations"][0]["tool"], json!(5), "{kept:#}");

    let edit = |doc: &mut Document<MockKernel>, changes: Value| {
        command(
            doc,
            json!({"cmd": "cam_operation_edit", "operation": id, "changes": changes}),
        );
    };
    edit(
        &mut doc,
        json!({"kind": {"type": "drill", "oversize_ok": true}}),
    );
    assert_eq!(warned(&mut doc, &id), None);
    edit(&mut doc, drilling("F9:hole0.wall", 6));
    assert_eq!(warned(&mut doc, &id), None);
    edit(&mut doc, drilling("F10:hole0.wall", 7));
    assert_eq!(warned(&mut doc, &id), None);
    edit(&mut doc, drilling("F10:hole0.wall", 8));
    let words = |thread: &str| {
        Some(format!(
            "Holes: the Ø7 drill is over the tap drill Ø6.75 of its {thread} holes: the thread \
             would be shallow."
        ))
    };
    assert_eq!(warned(&mut doc, &id), words("M8x1.25"));
    // The same bore, another class: no shape changes, the words do.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F10",
               "def": tapped_hole(PLACES[1], 6.647, &json!({"designation": "M8x1.25", "class": "6G"}))}),
    );
    assert_eq!(warned(&mut doc, &id), words("M8x1.25 - 6G"));
}

/// The thread a Thread feature gives a plain hole counts as a Hole
/// feature's own does: put on it, and changed on the same bore, it is in the
/// Browser's warning at once.
#[test]
fn a_thread_features_thread_is_in_the_warning_at_once() {
    let mut doc = plate_with(false);
    holes_known(doc.kernel(), &[6.647]);
    let mut plain = tapped_hole(PLACES[0], 6.647, &Value::Null);
    plain.as_object_mut().unwrap().remove("thread");
    command(&mut doc, json!({"cmd": "add_feature", "def": plain}));
    command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": "router", "tool": drill_tool(5, 7.0)}),
    );
    let id = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "name": "Holes", "kind": {"type": "drill"}, "tool": 5,
            "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": "F9:hole0.wall"}}],
            "depths": {"bottom": -5}}}),
    )["operation"]
        .clone();
    let told = warned(&mut doc, &id).unwrap();
    assert!(told.contains("Ø7 drill for Ø6.647 holes"), "{told}");
    let thread = |class: &str| {
        json!({"type": "thread", "faces": [{"body": "F1.b0", "face": "F9:hole0.wall"}],
               "thread": {"designation": "M8x1.25", "class": class}})
    };
    let added = command(&mut doc, json!({"cmd": "add_feature", "def": thread("6H")}));
    let words = |class: &str| {
        Some(format!(
            "Holes: the Ø7 drill is over the tap drill Ø6.75 of its M8x1.25 - {class} holes: the \
             thread would be shallow."
        ))
    };
    assert_eq!(warned(&mut doc, &id), words("6H"));
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": added["uid"], "def": thread("6G")}),
    );
    assert_eq!(warned(&mut doc, &id), words("6G"));
}

/// A hole made narrower where it is moves no pick of its drilling, so the
/// toolpath is as it was; the drill is too large all the same, and the
/// Browser's kept answer goes.
#[test]
fn a_hole_made_narrower_in_its_place_is_told_at_once() {
    let plain = |bore: f64| {
        let mut def = tapped_hole(PLACES[0], bore, &Value::Null);
        def.as_object_mut().unwrap().remove("thread");
        def
    };
    let mut doc = plate_with(false);
    holes_known(doc.kernel(), &[8.0]);
    command(&mut doc, json!({"cmd": "add_feature", "def": plain(8.0)}));
    command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": "router", "tool": drill_tool(5, 8.0)}),
    );
    let id = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "name": "Holes", "kind": {"type": "drill"}, "tool": 5,
            "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": "F9:hole0.wall"}}],
            "depths": {"bottom": -5}}}),
    )["operation"]
        .clone();
    assert_eq!(warned(&mut doc, &id), None);
    holes_known(doc.kernel(), &[7.5]);
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F9", "def": plain(7.5)}),
    );
    assert_eq!(
        warned(&mut doc, &id).as_deref(),
        Some(
            "Holes: Ø8 drill for Ø7.5 holes: 0.5 mm oversize. Tick Accept Oversize in the \
             drilling if it is meant (clearance holes)."
        )
    );
}
