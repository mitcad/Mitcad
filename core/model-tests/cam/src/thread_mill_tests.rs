// SPDX-License-Identifier: MIT
//! Thread Milling through the model, on the mock kernel: an 80 x 60 x 20
//! plate with Hole features' threads: M10x1.5 blind (F2), M10x1.5 through
//! (F3), M6 under a Ø11 counterbore (F4), M4 left-hand (F5) and Tr10x4(P2)
//! (F6); a plain Ø8.5 hole (F7) and a Ø10 boss standing 12 high on it
//! (F8). The stock's top is the plate's (or the boss's).
//!
//! - The thread, its hand, its ends and its depth come from the hole; a
//!   thread chosen or typed; every depth is Turn Threading's own.
//! - Refused over solid, unless Already Drilled.
//! - Outside on a boss, once the room round it is cut.
//! - What it tells and what it refuses, in words; the panel's values.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::features::thread_table::{self, ThreadStandard};
use mitcad_model::kernel::{Axis, Cylinder, Plane};
use mitcad_model::notice::{FeatureError, NoticePlace};
use mitcad_model::testing::MockKernel;
use mitcad_model_cam::cam::threading::{Form, ThreadCut, auto_depth};

use crate::v_carve_5836_tests::{command, query, refusal};

pub(crate) const BLIND: [f64; 2] = [15.0, 15.0];
pub(crate) const THROUGH: [f64; 2] = [60.0, 15.0];
const SUNK: [f64; 2] = [40.0, 40.0];
pub(crate) const LEFT: [f64; 2] = [10.0, 45.0];
const LEAD: [f64; 2] = [70.0, 45.0];
pub(crate) const PLAIN: [f64; 2] = [38.0, 15.0];
pub(crate) const BOSS: [f64; 2] = [25.0, 40.0];

/// The plate's top.
const TOP: f64 = 20.0;

/// A round face from the first to the second of `z`. A hole's axis runs from
/// its start, its top here, into the material, as the kernel has it: a
/// tapped hole's thread is measured from there.
pub(crate) fn wall(
    kernel: &MockKernel,
    face: &str,
    at: [f64; 2],
    z: [f64; 2],
    diameter: f64,
    hole: bool,
) {
    let (from, up) = if hole { (z[1], -1.0) } else { (z[0], 1.0) };
    let axis = [0.0, 0.0, up];
    let origin = [at[0], at[1], from];
    let (radius, length) = (diameter / 2.0, z[1] - z[0]);
    kernel.face_cylinders.borrow_mut().insert(
        face.into(),
        Cylinder {
            axis: Axis {
                origin,
                direction: axis,
            },
            radius,
            length,
            internal: hole,
        },
    );
    kernel
        .face_areas
        .borrow_mut()
        .insert(face.into(), std::f64::consts::TAU * radius * length);
    kernel.surfaces.borrow_mut().insert(
        face.into(),
        SurfaceGeometry::Cylinder {
            origin,
            axis,
            radius,
        },
    );
    // No material over (and under) the hole.
    if hole {
        let r = diameter / 2.0;
        kernel.openings.borrow_mut().push((
            [at[0] - r, at[1] - r],
            [at[0] + r, at[1] + r],
            (z[0] > 0.0).then_some(z[0]),
        ));
    }
}

fn tool(number: u32, shape: Value, diameter: f64, teeth: f64) -> Value {
    json!({"number": number, "shape": shape, "diameter": diameter, "flute_length": teeth,
           "length": 40, "shank_diameter": diameter - 2.0,
           "cutting": {"spindle_rpm": 6000, "feed": 300, "plunge_feed": 150}})
}

fn thread_tool(number: u32, diameter: f64, teeth: f64, more: Value) -> Value {
    let mut shape = json!({"kind": "thread_mill", "angle": 60});
    for (k, v) in more.as_object().unwrap() {
        shape[k] = v.clone();
    }
    tool(number, shape, diameter, teeth)
}

/// A mill with a drill (1), an end mill (2) and the thread mills.
pub(crate) fn machine() -> Value {
    json!({
        "id": "mill",
        "machine": {"name": "Mill", "controller": "linuxcnc",
            "travel": {"min": [0, 0, -200], "max": [600, 400, 0]},
            "spindle": {"min_rpm": 100, "max_rpm": 12000, "spin_up_seconds": 1,
                        "nose_diameter": 50, "nose_length": 80},
            "max_feed": 5000, "rapid_feed": 6000, "tool_changer": {"kind": "manual"}},
        "tools": {"tools": [
            tool(1, json!({"kind": "drill", "point_angle": 118}), 8.5, 35.0),
            tool(2, json!({"kind": "flat"}), 6.0, 20.0),
            thread_tool(3, 7.6, 2.0, json!({})),
            thread_tool(4, 7.6, 12.0, json!({"pitch": 1.5})),
            thread_tool(5, 7.6, 2.0, json!({"tip_radius": 0.05})),
            thread_tool(6, 3.0, 1.0, json!({"left_hand": true})),
            thread_tool(7, 6.0, 2.0, json!({"angle": 30})),
            thread_tool(8, 4.0, 1.5, json!({})),
        ]}
    })
}

fn plate() -> Document<MockKernel> {
    plate_with(false)
}

/// The mock kernel with the plate's top and its round faces.
pub(crate) fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.cuts_keep_bounds.set(true);
    kernel.copies_by_bounds.set(true);
    kernel.box_faces.set(true);
    kernel.measures_selections.set(true);
    kernel.side_planes.borrow_mut().insert(
        "F1:top".into(),
        Plane {
            origin: [0.0, 0.0, TOP],
            normal: [0.0, 0.0, 1.0],
        },
    );
    wall(&kernel, "F2:hole0.wall", BLIND, [5.0, TOP], 8.5, true);
    wall(&kernel, "F3:hole0.wall", THROUGH, [0.0, TOP], 8.5, true);
    wall(&kernel, "F4:hole0.wall", SUNK, [4.0, 14.0], 5.0, true);
    wall(&kernel, "F4:hole0.bore", SUNK, [14.0, TOP], 11.0, true);
    wall(&kernel, "F5:hole0.wall", LEFT, [10.0, TOP], 3.3, true);
    wall(&kernel, "F6:hole0.wall", LEAD, [0.0, TOP], 8.0, true);
    wall(&kernel, "F7:hole0.wall", PLAIN, [5.0, TOP], 8.5, true);
    wall(&kernel, "F8:side0", BOSS, [TOP, 32.0], 10.0, false);
    kernel
}

/// The plate, with the boss on it when `boss`: the work zero on its top.
pub(crate) fn plate_with(boss: bool) -> Document<MockKernel> {
    let mut doc = Document::new(kernel());
    let hole = |at: [f64; 2], diameter: f64, depth: f64, more: Value| {
        let mut def = json!({"type": "hole",
            "placement": {"type": "face", "body": "F1.b0", "face": "F1:top",
                          "points": [[at[0], at[1], TOP]]},
            "diameter": diameter, "extent": {"type": "distance", "depth": depth}});
        for (k, v) in more.as_object().unwrap() {
            def[k] = v.clone();
        }
        json!({"cmd": "add_feature", "def": def})
    };
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 80, "width": 60, "height": TOP, "operation": "new_body"}},
            hole(BLIND, 8.5, 15.0, json!({"thread": {"designation": "M10x1.5", "class": "6H", "length": 12}})),
            hole(THROUGH, 8.5, 20.0, json!({"thread": {"designation": "M10x1.5", "class": "6H"}})),
            hole(SUNK, 5.0, 16.0, json!({"thread": {"designation": "M6x1"},
                 "kind": {"type": "counterbore", "diameter": 11, "depth": 6}})),
            hole(LEFT, 3.3, 10.0, json!({"thread": {"designation": "M4x0.7", "right_handed": false}})),
            hole(LEAD, 8.0, 20.0, json!({"thread": {"standard": "trapezoidal", "designation": "Tr10x4(P2)"}})),
            hole(PLAIN, 8.5, 15.0, json!({})),
        ]),
    );
    if boss {
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "cylinder",
                   "plane": {"origin": [0, 0, TOP], "normal": [0, 0, 1]}, "center": BOSS,
                   "diameter": 10, "height": 12, "operation": "join"}}),
        );
    }
    command(
        &mut doc,
        json!([
            {"cmd": "cam_machine_put", "machine": machine()},
            {"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies"}}},
        ]),
    );
    doc
}

pub(crate) fn at(face: &str) -> Value {
    json!({"kind": "point", "at": {"body": "F1.b0", "face": face}})
}

/// A Thread Milling of `face` with the kind's `values`, of holes there
/// already.
pub(crate) fn thread(face: &str, tool: u32, values: Value) -> Value {
    let mut kind = json!({"type": "thread_mill", "already_drilled": true});
    for (k, v) in values.as_object().unwrap() {
        kind[k] = v.clone();
    }
    json!({"kind": kind, "tool": tool, "inputs": [at(face)]})
}

/// The operation added last and generated: its toolpath, or its refusal.
pub(crate) fn generate(doc: &mut Document<MockKernel>, operation: Value) -> Result<Value, String> {
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
    );
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let last = paths["operations"].as_array().unwrap().last().unwrap();
    match last.get("error").and_then(Value::as_str) {
        Some(e) => Err(e.to_owned()),
        None => Ok(last.clone()),
    }
}

fn notes(doc: &mut Document<MockKernel>) -> Vec<String> {
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    let ops = generated["setups"][0]["operations"].as_array().unwrap();
    ops.last().unwrap()["notes"]
        .as_array()
        .map(|n| n.iter().map(|n| n.as_str().unwrap().to_owned()).collect())
        .unwrap_or_default()
}

pub(crate) fn auto(doc: &Document<MockKernel>, operation: Value) -> Value {
    query(
        doc,
        json!({"query": "cam_operation_auto", "setup": 1, "changes": operation}),
    )["values"]
        .clone()
}

/// A thread milled round an axis.
#[derive(Debug)]
struct Cut {
    /// How far the tool's middle is from the axis in its last turn.
    radius: f64,
    /// The turns, of every pass.
    turns: usize,
    ccw: bool,
    /// The height one turn climbs, less than nothing down.
    climb: f64,
    low: f64,
    high: f64,
}

/// The thread cut round `axis`, by its whole turns.
fn milled(path: &Value, axis: [f64; 2]) -> Cut {
    let n = |v: &Value| v.as_f64().unwrap();
    let mut out = Cut {
        radius: 0.0,
        turns: 0,
        ccw: false,
        climb: 0.0,
        low: f64::INFINITY,
        high: f64::NEG_INFINITY,
    };
    let mut from = 0.0;
    for m in path["toolpath"]["moves"].as_array().unwrap() {
        let to = [n(&m["to"][0]), n(&m["to"][1]), n(&m["to"][2])];
        if let Some(c) = m.get("center") {
            let (x, y) = (n(&c[0]), n(&c[1]));
            out.low = out.low.min(to[2]).min(from);
            out.high = out.high.max(to[2]).max(from);
            if (x - axis[0]).hypot(y - axis[1]) < 1e-9 {
                out.turns += 1;
                out.radius = (to[0] - x).hypot(to[1] - y);
                out.ccw = m["ccw"].as_bool().unwrap();
                out.climb = to[2] - from;
            }
        }
        from = to[2];
    }
    assert!(out.turns > 0, "no turn round {axis:?}: {path}");
    out
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} is not {b}");
}

/// The crest and the depth Turn Threading has for a standard thread.
fn turned(standard: ThreadStandard, size: &str, inside: bool, tip: Option<f64>) -> (f64, f64) {
    let data = thread_table::lookup(standard, size).unwrap();
    let cut = ThreadCut::of(&data, inside, None).unwrap();
    let depth = auto_depth(Some(cut.form), cut.pitch, inside, cut.form.angle(), tip).unwrap();
    (cut.diameter, depth)
}

#[test]
fn a_blind_holes_thread_is_cut_from_its_bottom_up() {
    let mut doc = plate();
    let path = generate(&mut doc, thread("F2:hole0.wall", 3, json!({}))).unwrap();
    let cut = milled(&path, BLIND);
    let (crest, depth) = turned(ThreadStandard::IsoMetric, "M10x1.5", true, None);
    near(cut.radius, crest / 2.0 + depth - 3.8);
    // A right-hand thread, climb: counter-clockwise and up, 1.5 a turn.
    assert!(cut.ccw, "{cut:?}");
    near(cut.climb, 1.5);
    // 12 deep from the hole's start; the teeth no lower.
    near(cut.low, -12.0);
    assert!(cut.high >= 0.0, "{cut:?}");
    assert_eq!(notes(&mut doc), Vec::<String>::new());
    // Its three passes, each a third.
    let values = auto(&doc, thread("F2:hole0.wall", 3, json!({})));
    assert_eq!(values["thread_name"]["value"], "M10x1.5 - 6H");
    assert_eq!(values["thread_name"]["source"], "model");
    assert_eq!(values["thread_passes"]["value"], 3);
    near(values["thread_depth"]["value"].as_f64().unwrap(), depth);
    near(values["bottom"]["value"].as_f64().unwrap(), -12.0);
    // The spindle turns the cutter's way.
    let op = query(&doc, json!({"query": "cam_operations", "setup": 1}))["operations"][0].clone();
    assert_eq!(op["name"], "Thread Milling 1");
    // Conventional: the other way round, from the top down.
    let mut other = thread("F2:hole0.wall", 3, json!({}));
    other["direction"] = json!("conventional");
    let cut = milled(&generate(&mut doc, other).unwrap(), BLIND);
    assert!(!cut.ccw && cut.climb < 0.0, "{cut:?}");
}

#[test]
fn a_mill_with_rows_of_teeth_goes_round_once_for_all_of_them() {
    let mut doc = plate();
    // 8 rows, 12 mm of teeth, over a thread 12 mm deep: one turn.
    let path = generate(&mut doc, thread("F2:hole0.wall", 4, json!({"passes": 1}))).unwrap();
    let cut = milled(&path, BLIND);
    assert_eq!(cut.turns, 1, "{cut:?}");
    near(cut.low, -12.0);
    // Through 20 mm and a pitch past it: one, and one 12 mm higher.
    let path = generate(&mut doc, thread("F3:hole0.wall", 4, json!({"passes": 1}))).unwrap();
    let cut = milled(&path, THROUGH);
    assert_eq!(cut.turns, 2, "{cut:?}");
    near(cut.low, -21.5);
    // On another pitch: refused with both.
    let e = generate(&mut doc, thread("F4:hole0.wall", 4, json!({}))).unwrap_err();
    assert!(
        e.contains("1.5 mm apart") && e.contains("pitch is 1 mm"),
        "{e}"
    );
}

#[test]
fn a_through_holes_thread_goes_a_pitch_past_it() {
    let mut doc = plate();
    let path = generate(&mut doc, thread("F3:hole0.wall", 3, json!({}))).unwrap();
    near(milled(&path, THROUGH).low, -21.5);
    let short = thread("F3:hole0.wall", 3, json!({"break_through": 0}));
    near(
        milled(&generate(&mut doc, short).unwrap(), THROUGH).low,
        -20.0,
    );
}

#[test]
fn under_a_counterbore_it_starts_at_the_counterbores_floor() {
    let mut doc = plate();
    let path = generate(&mut doc, thread("F4:hole0.wall", 8, json!({}))).unwrap();
    let cut = milled(&path, SUNK);
    let (crest, depth) = turned(ThreadStandard::IsoMetric, "M6x1", true, None);
    near(cut.radius, crest / 2.0 + depth - 2.0);
    near(cut.low, -16.0);
    // From the floor at Z-6 half a pitch and the lead, no more.
    assert!(cut.high > -6.0 && cut.high < -3.0, "{cut:?}");
}

#[test]
fn a_left_hand_thread_and_a_left_hand_cutter() {
    let mut doc = plate();
    // The cutter turning counter-clockwise climbs clockwise inside; a
    // left-hand thread then goes up.
    let path = generate(&mut doc, thread("F5:hole0.wall", 6, json!({}))).unwrap();
    let cut = milled(&path, LEFT);
    assert!(!cut.ccw, "{cut:?}");
    near(cut.climb, 0.7);
    // The spindle's word is the cutter's.
    let posted = query(&doc, json!({"query": "cam_post", "setup": 1}));
    let code = posted["text"].as_str().unwrap();
    assert!(code.contains("M4") && !code.contains("M3"), "{code}");
    // As a right-hand thread when told so.
    let right = thread("F5:hole0.wall", 6, json!({"left_hand": false}));
    let cut = milled(&generate(&mut doc, right).unwrap(), LEFT);
    assert!(cut.climb < 0.0, "{cut:?}");
}

#[test]
fn a_trapezoidal_thread_of_two_starts() {
    let mut doc = plate();
    let path = generate(&mut doc, thread("F6:hole0.wall", 7, json!({"passes": 1}))).unwrap();
    let cut = milled(&path, LEAD);
    let (crest, depth) = {
        let data = thread_table::lookup(ThreadStandard::Trapezoidal, "Tr10x4(P2)").unwrap();
        (data.major - data.pitch, Form::Trapezoidal.depth(2.0, true))
    };
    near(cut.radius, crest / 2.0 + depth - 3.0);
    // Its lead a turn, both starts.
    near(cut.climb, 4.0);
    let values = auto(&doc, thread("F6:hole0.wall", 7, json!({})));
    assert_eq!(values["thread_name"]["value"], "Tr10x4(P2)");
    near(values["thread_pitch"]["value"].as_f64().unwrap(), 2.0);
}

#[test]
fn over_solid_it_is_refused_until_the_hole_is_drilled() {
    let mut doc = plate();
    let checked = |tool: u32| thread("F2:hole0.wall", tool, json!({"already_drilled": false}));
    let e = generate(&mut doc, checked(3)).unwrap_err();
    assert!(e.contains("undrilled material at X15 Y15"), "{e}");
    assert!(e.contains("tick Already Drilled"), "{e}");
    // The hole is the refusal's place; the person reads the heights with
    // their unit and no coordinates (mitcad#6648).
    let refused = FeatureError::from_text(&e);
    assert!(
        refused
            .message
            .starts_with("Tool 3 would cut into undrilled material: the stock there is at Z")
            && refused.message.contains(" mm. Drill Ø")
            && refused.message.ends_with(
                " mm first, in an earlier operation of this setup, or tick Already Drilled."
            ),
        "{refused:?}"
    );
    let [NoticePlace::Point { at: place }] = refused.places.as_slice() else {
        panic!("{:?}", refused.places);
    };
    near(place[0], BLIND[0]);
    near(place[1], BLIND[1]);
    let mut doc = plate();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "drill"}, "tool": 1, "inputs": [at("F2:hole0.wall")]}}),
    );
    let path = generate(&mut doc, checked(3)).unwrap();
    near(milled(&path, BLIND).low, -12.0);
}

/// A hole drilled a little too small for the thread passes, but never one
/// the thread mill itself does not go into.
#[test]
fn a_hole_drilled_narrower_than_the_mill_is_refused() {
    let doc = plate();
    let mut machine = query(&doc, json!({"query": "cam_machines"}))["machines"][0].clone();
    let tools = machine["tools"]["tools"].as_array_mut().unwrap();
    let drill = json!({"kind": "drill", "point_angle": 118});
    tools.push(tool(21, drill, 8.0, 35.0));
    tools.push(thread_tool(22, 8.2, 2.0, json!({})));
    let mut put = serde_json::Map::new();
    for key in ["id", "machine", "tools"] {
        put.insert(key.to_owned(), machine[key].clone());
    }
    let put = json!({"cmd": "cam_machine_put", "machine": put});
    for (drilled, mill, words) in [
        (21, 22, Some("undrilled material at X15 Y15")),
        (21, 3, None),
        (1, 22, None),
    ] {
        let mut doc = plate();
        command(&mut doc, put.clone());
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "drill"}, "tool": drilled, "inputs": [at("F2:hole0.wall")]}}),
        );
        let checked = thread("F2:hole0.wall", mill, json!({"already_drilled": false}));
        let made = generate(&mut doc, checked);
        match words {
            Some(words) => {
                let e = made.unwrap_err();
                assert!(e.contains(words), "{e}");
            }
            None => {
                assert!(made.is_ok(), "{drilled} {mill}: {made:?}");
                // With next to no room on the way down it is told.
                let told = notes(&mut doc);
                assert_eq!(
                    told.iter().any(|n| n.contains("mm to spare across")),
                    mill == 22,
                    "{mill}: {told:?}"
                );
            }
        }
    }
}

/// At the other copies of a pattern only its own operations have cut: a
/// thread mill, which cuts nothing with its end, goes down there only when
/// the drilling is in the pattern too.
#[test]
fn a_pattern_s_copies_need_holes_drilled_in_the_pattern() {
    let mut doc = plate();
    let mut add = |operation: Value| {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        )["operation"]
            .as_u64()
            .unwrap()
    };
    let drill = add(json!({"kind": {"type": "drill"}, "tool": 1,
                           "inputs": [at("F2:hole0.wall")]}));
    let mill = add(thread(
        "F2:hole0.wall",
        3,
        json!({"already_drilled": false}),
    ));
    let mut error = |operations: &[u64]| {
        command(
            &mut doc,
            json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"patterns": [
                {"name": "Plates", "operations": operations,
                 "kind": {"type": "linear", "count": 3}}]}}),
        );
        let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
        let last = paths["operations"].as_array().unwrap().last().unwrap();
        last["error"].as_str().map(str::to_owned)
    };
    let e = error(&[mill]).expect("refused");
    assert!(
        e.contains("Its holes are drilled outside the pattern Plates"),
        "{e}"
    );
    assert_eq!(error(&[drill, mill]), None);
}

#[test]
fn a_thread_chosen_or_typed_on_a_plain_hole() {
    let mut doc = plate();
    let e = generate(&mut doc, thread("F7:hole0.wall", 3, json!({}))).unwrap_err();
    assert!(e.contains("no thread of its own"), "{e}");
    let chosen =
        |size: &str, standard: &str| json!({"thread": {"standard": standard, "designation": size}});
    let path = generate(
        &mut doc,
        thread("F7:hole0.wall", 3, chosen("M10x1.5", "iso_metric")),
    )
    .unwrap();
    let standard = milled(&path, PLAIN);
    // The whole wall: 15 deep.
    near(standard.low, -15.0);
    let path = generate(
        &mut doc,
        thread("F7:hole0.wall", 3, json!({"diameter": 10, "pitch": 1.5})),
    )
    .unwrap();
    let typed = milled(&path, PLAIN);
    near(typed.radius, standard.radius);
    // Half of it given.
    let e = generate(&mut doc, thread("F7:hole0.wall", 3, json!({"pitch": 1.5}))).unwrap_err();
    assert!(e.contains("go together"), "{e}");
    // A taper pipe thread: not yet.
    let e = generate(
        &mut doc,
        thread("F7:hole0.wall", 3, chosen("1/8-27 NPT", "npt")),
    )
    .unwrap_err();
    assert!(e.contains("taper pipe thread is not milled yet"), "{e}");
    // Inch threads and pipe threads of other forms are worked out alike.
    for (standard, name, size, angle) in [
        (ThreadStandard::Unified, "unified", "7/16-14 UNC", 60.0),
        (ThreadStandard::Whitworth, "whitworth", "G 1/8", 55.0),
    ] {
        let mut op = thread("F7:hole0.wall", 3, chosen(size, name));
        op["kind"]["already_drilled"] = json!(true);
        let values = auto(&doc, op);
        let (crest, depth) = turned(standard, size, true, None);
        near(values["thread_crest"]["value"].as_f64().unwrap(), crest);
        near(values["thread_depth"]["value"].as_f64().unwrap(), depth);
        assert!(angle > 0.0);
    }
}

/// Threads of two depths in one program: one tool, listed as wide as it is.
#[test]
fn one_cutter_mills_threads_of_several_sizes() {
    let mut doc = plate();
    generate(&mut doc, thread("F2:hole0.wall", 3, json!({}))).unwrap();
    let fine = json!({"diameter": 9.5, "pitch": 1});
    generate(&mut doc, thread("F7:hole0.wall", 3, fine)).unwrap();
    let posted = query(&doc, json!({"query": "cam_post", "setup": 1}));
    let code = posted["text"]
        .as_str()
        .unwrap_or_else(|| panic!("{posted}"));
    assert!(code.contains("D7.6 mm"), "{code}");
    assert_eq!(code.matches("T3 M6").count(), 1, "{code}");
}

/// A partial-profile mill goes as deep as Turn Threading's insert of the
/// same tip radius: M10x1.5 inside with 0.05: 0.924 mm.
#[test]
fn a_tip_radius_goes_as_deep_as_turn_threading() {
    let mut doc = plate();
    let depth = |doc: &Document<MockKernel>, tool: u32, kind: Value| {
        auto(doc, thread("F2:hole0.wall", tool, kind))["thread_depth"]["value"]
            .as_f64()
            .unwrap()
    };
    let (crest, partial) = turned(ThreadStandard::IsoMetric, "M10x1.5", true, Some(0.05));
    assert!((partial - 0.924).abs() < 5e-4, "{partial}");
    near(depth(&doc, 5, json!({})), partial);
    near(depth(&doc, 3, json!({"tip_radius": 0.05})), partial);
    // The operation's in place of the tool's.
    let (_, blunter) = turned(ThreadStandard::IsoMetric, "M10x1.5", true, Some(0.1));
    near(depth(&doc, 5, json!({"tip_radius": 0.1})), blunter);
    let path = generate(&mut doc, thread("F2:hole0.wall", 5, json!({}))).unwrap();
    near(milled(&path, BLIND).radius, crest / 2.0 + partial - 3.8);
    // The depth typed, and an allowance on it.
    let mut op = thread("F2:hole0.wall", 3, json!({"depth": 0.7}));
    op["stock_to_leave"] = json!(0.1);
    let path = generate(&mut doc, op.clone()).unwrap();
    near(milled(&path, BLIND).radius, crest / 2.0 + 0.6 - 3.8);
    // A negative one opens the thread: for a tight gauge.
    op["stock_to_leave"] = json!(-0.1);
    let path = generate(&mut doc, op).unwrap();
    near(milled(&path, BLIND).radius, crest / 2.0 + 0.8 - 3.8);
}

#[test]
fn a_boss_is_threaded_outside_once_the_room_round_it_is_cut() {
    let mut doc = plate_with(true);
    let kind = json!({"thread": {"standard": "iso_metric", "designation": "M10x1.5"},
                      "already_drilled": false});
    let mut op = thread("F8:side0", 3, kind);
    op["depths"] = json!({"top": 0, "bottom": -10});
    let e = generate(&mut doc, op.clone()).unwrap_err();
    let refused = FeatureError::from_text(&e);
    assert!(
        refused
            .message
            .contains(" mm. Clear the stock round the boss down to Z-10 mm first, "),
        "{refused:?}"
    );
    assert!(
        refused
            .agent_text()
            .contains("Clear the stock round the boss down to Z-10 first, "),
        "{refused:?}"
    );
    assert_eq!(refused.places.len(), 1, "{refused:?}");
    op["kind"]["already_drilled"] = json!(true);
    let path = generate(&mut doc, op).unwrap();
    let cut = milled(&path, BOSS);
    let (crest, depth) = turned(ThreadStandard::IsoMetric, "M10x1.5", false, None);
    near(crest, 10.0);
    near(cut.radius, crest / 2.0 - depth + 3.8);
    // Climb round the outside is clockwise; a right-hand thread goes down.
    assert!(!cut.ccw && cut.climb < 0.0, "{cut:?}");
    near(cut.low, -10.0);
    // A hole and a boss together, or a boss without a thread told.
    let mut both = thread("F8:side0", 3, json!({}));
    both["inputs"] = json!([at("F8:side0"), at("F2:hole0.wall")]);
    let e = generate(&mut doc, both).unwrap_err();
    assert!(e.contains("two operations"), "{e}");
    let e = generate(&mut doc, thread("F8:side0", 3, json!({}))).unwrap_err();
    assert!(e.contains("A picked boss has no thread of its own"), "{e}");
}

#[test]
fn what_it_tells_and_what_it_refuses() {
    let mut doc = plate();
    // A 60-degree mill on a 30-degree thread: told, cut.
    generate(&mut doc, thread("F6:hole0.wall", 8, json!({}))).unwrap();
    let told = notes(&mut doc);
    assert!(
        told.iter().any(|n| n.contains("thread angle is 60°")),
        "{told:?}"
    );
    // The hole drilled for another thread: told.
    let wide = json!({"thread": {"standard": "iso_metric", "designation": "M12x1.75"}});
    generate(&mut doc, thread("F7:hole0.wall", 3, wide)).unwrap();
    let told = notes(&mut doc);
    assert!(
        told.iter()
            .any(|n| n.contains("The picked hole is Ø8.5 mm")),
        "{told:?}"
    );
    // Two threads in one operation, a mill too wide, no thread mill.
    let mut two = thread("F2:hole0.wall", 8, json!({}));
    two["inputs"] = json!([at("F2:hole0.wall"), at("F4:hole0.wall")]);
    let e = generate(&mut doc, two).unwrap_err();
    assert!(e.contains("different threads"), "{e}");
    let e = generate(&mut doc, thread("F5:hole0.wall", 3, json!({}))).unwrap_err();
    assert!(e.contains("does not go into"), "{e}");
    let e = generate(&mut doc, thread("F2:hole0.wall", 2, json!({}))).unwrap_err();
    assert!(e.contains("choose one as the tool"), "{e}");
    // The thread mill in another operation.
    let e = generate(
        &mut doc,
        json!({"kind": {"type": "helical_bore"}, "tool": 3, "inputs": [at("F2:hole0.wall")]}),
    )
    .unwrap_err();
    assert!(e.contains("only Thread Milling cuts with it"), "{e}");
    // Out of range, told as it is given.
    for (kind, more, words) in [
        (json!({"passes": 0}), json!({}), "from 1 to 50"),
        (json!({"starts": 21}), json!({}), "1 to 20 starts"),
        (
            json!({}),
            json!({"stepover": 1}),
            "no Step Down or Stepover",
        ),
    ] {
        let mut op = thread("F2:hole0.wall", 3, kind);
        for (k, v) in more.as_object().unwrap() {
            op[k] = v.clone();
        }
        let e = refusal(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": op}),
        );
        assert!(e.contains(words), "{e}");
    }
}

/// A shank wider than the hole, over teeth and a neck shorter than the
/// thread is deep, would hit the hole's mouth; a tool that sticks out less
/// than the thread is deep brings its holder there. Both are refused, and
/// pass with a neck long enough.
#[test]
fn a_thread_deeper_than_the_tool_reaches_is_refused() {
    let mut doc = plate();
    let mut machine = query(&doc, json!({"query": "cam_machines"}))["machines"][0].clone();
    let mut add = |number: u32, length: f64, shank: f64, neck: Value| {
        let mut t = thread_tool(number, 7.6, 2.0, json!({}));
        t["length"] = json!(length);
        t["shank_diameter"] = json!(shank);
        if !neck.is_null() {
            t["neck"] = neck;
        }
        machine["tools"]["tools"].as_array_mut().unwrap().push(t);
    };
    add(21, 40.0, 10.0, Value::Null);
    add(22, 40.0, 10.0, json!({"diameter": 5, "length": 12}));
    add(23, 11.0, 5.0, Value::Null);
    add(24, 40.0, 8.0, Value::Null);
    add(25, 40.0, 8.0, json!({"diameter": 5, "length": 12}));
    let mut put = serde_json::Map::new();
    for key in ["id", "machine", "tools"] {
        put.insert(key.to_owned(), machine[key].clone());
    }
    command(&mut doc, json!({"cmd": "cam_machine_put", "machine": put}));
    // The thread of F2 is 12 mm deep.
    let mut made = |tool: u32| generate(&mut doc, thread("F2:hole0.wall", tool, json!({})));
    let e = made(21).unwrap_err();
    assert!(e.contains("The Ø10 shank does not go into"), "{e}");
    let e = made(23).unwrap_err();
    assert!(e.contains("the tool sticks out 11 mm"), "{e}");
    // It goes into the hole, but is wider than the mill it goes round with.
    let e = made(24).unwrap_err();
    assert!(e.contains("would cut into the thread"), "{e}");
    for reaches in [22, 25] {
        near(milled(&made(reaches).unwrap(), BLIND).low, -12.0);
    }
}

#[test]
fn it_opens_as_it_was_saved() {
    let mut doc = plate();
    let kind = json!({"thread": {"standard": "iso_metric", "designation": "M10x1.5"},
                      "passes": 2, "spring_passes": 1, "constant_area": true, "tip_radius": 0.08,
                      "holes": {"mode": "same_thread"}});
    let path = generate(&mut doc, thread("F2:hole0.wall", 3, kind)).unwrap();
    // Same Thread: the through one too.
    assert!(milled(&path, THROUGH).turns > 0 && milled(&path, BLIND).turns > 0);
    let saved = doc.to_json();
    let again = Document::from_json(&saved, MockKernel::default()).unwrap();
    let ops = |d: &Document<MockKernel>| {
        query(d, json!({"query": "cam_operations", "setup": 1}))["operations"].clone()
    };
    assert_eq!(ops(&doc), ops(&again));
    // The left-hand and the partial-profile mill as well.
    let tools = |d: &Document<MockKernel>| {
        query(d, json!({"query": "cam_machines"}))["machines"][0]["tools"].clone()
    };
    assert_eq!(tools(&doc), tools(&again));
    assert_eq!(tools(&doc)["tools"][5]["shape"]["left_hand"], true);
    assert_eq!(tools(&doc)["tools"][4]["shape"]["tip_radius"], 0.05);
}

/// An M30 x 3.5 needs a hole 26.2 mm wide: 24 mm, a tenth too small, would
/// press the mill's core into its wall.
#[test]
fn a_large_hole_a_tenth_too_small_is_refused() {
    let doc = plate();
    let mut machine = query(&doc, json!({"query": "cam_machines"}))["machines"][0].clone();
    let tools = machine["tools"]["tools"].as_array_mut().unwrap();
    let drill = json!({"kind": "drill", "point_angle": 118});
    tools.push(tool(21, drill.clone(), 24.0, 35.0));
    tools.push(tool(22, drill, 26.0, 35.0));
    let mut put = serde_json::Map::new();
    for key in ["id", "machine", "tools"] {
        put.insert(key.to_owned(), machine[key].clone());
    }
    let put = json!({"cmd": "cam_machine_put", "machine": put});
    for (drilled, passes) in [(21, false), (22, true)] {
        let mut doc = plate();
        command(&mut doc, put.clone());
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "drill", "oversize_ok": true}, "tool": drilled,
                "inputs": [at("F7:hole0.wall")]}}),
        );
        let m30 = json!({"diameter": 30, "pitch": 3.5, "already_drilled": false});
        let mut op = thread("F7:hole0.wall", 3, m30);
        // (Over the drill's point.)
        op["depths"] = json!({"bottom": -6});
        let made = generate(&mut doc, op);
        assert_eq!(made.is_ok(), passes, "{drilled}: {made:?}");
        if let Err(e) = made {
            assert!(e.contains("undrilled material at X38 Y15"), "{e}");
        }
    }
}
