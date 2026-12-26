// SPDX-License-Identifier: MIT
//! A mill setup's work axes (mitcad#3012) through the JSON api on the
//! mock kernel: the block 40 x 30 x 10 from the origin on a router. The
//! orientation says which two axes are given (Z and X, Z and Y, X and Y),
//! each picked or the design's own; the third follows, right-handed. A
//! flip turns its axis and the one that follows, and the stock corners of
//! the work zero follow the axes. The axis that follows is neither picked
//! nor flipped, picks along each other are refused, and a lathe keeps its
//! own axes. A setup without any of it keeps its axes and its JSON.

use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

const X: [f64; 3] = [1.0, 0.0, 0.0];
const Y: [f64; 3] = [0.0, 1.0, 0.0];
const Z: [f64; 3] = [0.0, 0.0, 1.0];

const ALONG: &str = "The work axes picked lie along each other: pick axes at right angles.";
const ALONG_DESIGN: &str = "The work axis picked lies along the design's axis given with it: \
                            pick the other axis too, at right angles.";
const LATHE_AXES: &str = "A lathe's axes are its own: the orientation, a Y pick and the flips \
                          are a mill's; Reverse Z turns a lathe's part round.";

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

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was taken: {result}"),
        Err(e) => e.to_string(),
    }
}

fn router() -> Value {
    json!({
        "id": "router",
        "machine": {
            "name": "Router", "controller": "linuxcnc",
            "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
            "spindle": {"min_rpm": 1000, "max_rpm": 10000, "nose_diameter": 50, "nose_length": 80},
            "max_feed": 5000, "rapid_feed": 6000, "tool_changer": {"kind": "manual"}
        },
        "tools": {"tools": [{"number": 1, "shape": {"kind": "flat"}, "diameter": 6,
                             "flute_length": 18, "length": 25,
                             "cutting": {"spindle_rpm": 8000, "feed": 1200, "plunge_feed": 300}}]}
    })
}

fn lathe() -> Value {
    json!({
        "id": "lathe",
        "machine": {
            "name": "Lathe", "controller": "fanuc_turning",
            "travel": {"min": [-5, 0, -300], "max": [150, 0, 200]},
            "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0, "nose_length": 0},
            "max_feed": 5000, "rapid_feed": 20000,
            "lathe": {"turret_stations": 8, "chuck_diameter": 160, "chuck_length": 50}
        },
        "tools": {"tools": [{"number": 1, "shape": {"kind": "turning", "nose_radius": 0.4},
                             "diameter": 20, "flute_length": 3, "length": 30}]}
    })
}

/// The block 40 x 30 x 10 from the origin (its sketch F1, its body
/// F2.b0) with a router.
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": router()},
        ]),
    );
    doc
}

fn add(wcs: Value) -> Value {
    json!({"cmd": "cam_setup_add", "setup": {"machine": "router", "wcs": wcs}})
}

/// The first setup's work (origin and axes, model coordinates) and its
/// stored `wcs`.
fn first_setup(doc: &Document<MockKernel>) -> (Value, Value) {
    let setups = query(doc, json!({"query": "cam_setups"}));
    let setup = &setups["setups"][0];
    (setup["work"].clone(), setup["wcs"].clone())
}

/// A setup with `wcs` on the block: its work and its stored `wcs`.
fn setup_work(wcs: Value) -> (Value, Value) {
    let mut doc = block();
    command(&mut doc, add(wcs));
    first_setup(&doc)
}

fn vector(v: &Value) -> [f64; 3] {
    std::array::from_fn(|k| v[k].as_f64().unwrap_or(f64::NAN))
}

fn neg(v: [f64; 3]) -> [f64; 3] {
    v.map(|c| -c)
}

#[track_caller]
fn near(got: [f64; 3], want: [f64; 3], what: &str) {
    assert!(
        (0..3).all(|k| (got[k] - want[k]).abs() < 1e-9),
        "{what}: {got:?}, wanted {want:?}"
    );
}

#[track_caller]
fn axes_are(work: &Value, x: [f64; 3], y: [f64; 3], z: [f64; 3]) {
    assert!(work.get("error").is_none(), "{work}");
    for (key, want) in [("x", x), ("y", y), ("z", z)] {
        near(vector(&work[key]), want, &format!("{key} in {work}"));
    }
}

#[test]
fn z_and_x_without_anything_new_keeps_its_axes_and_its_json() {
    let mut doc = block();
    command(&mut doc, add(json!({})));
    // An X picked along the design's Y, as before: X along it, Y follows.
    command(&mut doc, add(json!({"x": "y"})));
    let setups = query(&doc, json!({"query": "cam_setups"}));
    axes_are(&setups["setups"][0]["work"], X, Y, Z);
    near(
        vector(&setups["setups"][0]["work"]["origin"]),
        [0.0, 0.0, 10.0],
        "top front left",
    );
    axes_are(&setups["setups"][1]["work"], Y, neg(X), Z);
    // Nothing new written: neither in the setups nor in the file.
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    for setup in file["cam"]["setups"].as_array().unwrap() {
        let wcs = &setup["wcs"];
        for key in [
            "orientation",
            "y",
            "y_occurrence",
            "flip_x",
            "flip_y",
            "flip_z",
        ] {
            assert!(wcs.get(key).is_none(), "{key} written: {wcs}");
        }
    }
    // The default orientation given is the same and not written either.
    let (work, wcs) = setup_work(json!({"orientation": "z_and_x", "flip_x": false}));
    axes_are(&work, X, Y, Z);
    assert_eq!(
        wcs,
        json!({"origin": {"kind": "stock", "corner": "top_front_left"}})
    );
}

#[test]
fn flips_of_z_and_x_turn_y_with_them_and_the_corner_follows() {
    let corner = json!({"kind": "stock", "corner": "top_front_left"});
    // Flip Z: upside down; the top's front left is the design's (0, 30, 0).
    let (work, wcs) = setup_work(json!({"origin": corner, "flip_z": true}));
    axes_are(&work, X, neg(Y), neg(Z));
    near(vector(&work["origin"]), [0.0, 30.0, 0.0], "flip Z corner");
    assert_eq!(wcs["flip_z"], json!(true));
    // Flip X: half round Z; the front left is the design's highest X and Y.
    let (work, _) = setup_work(json!({"origin": corner, "flip_x": true}));
    axes_are(&work, neg(X), neg(Y), Z);
    near(vector(&work["origin"]), [40.0, 30.0, 10.0], "flip X corner");
    // Both: half round Y.
    let (work, _) = setup_work(json!({"flip_x": true, "flip_z": true}));
    axes_are(&work, neg(X), Y, neg(Z));
    near(vector(&work["origin"]), [40.0, 0.0, 0.0], "both corner");
    // The stock in the work axes is the same box, from the work zero.
    near(vector(&work["stock_min"]), [0.0, 0.0, -10.0], "stock min");
    near(vector(&work["stock_max"]), [40.0, 30.0, 0.0], "stock max");
}

#[test]
fn the_flipped_frame_is_the_one_the_toolpaths_use() {
    // A facing of the stock 1 mm above the bodies, the part upside down:
    // the 1 mm is under the design's bottom, the toolpath down to the
    // bodies' top in the work axes.
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"machine": "router", "wcs": {"flip_z": true},
               "stock": {"kind": "around_bodies", "top": 1}}}),
    );
    let (work, _) = first_setup(&doc);
    near(vector(&work["origin"]), [0.0, 30.0, -1.0], "work zero");
    near(vector(&work["stock_min"]), [0.0, 0.0, -11.0], "stock min");
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "name": "Face", "kind": {"type": "facing"}, "tool": 1, "inputs": [{"kind": "stock"}]}}),
    );
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let op = &paths["operations"][0];
    assert!(op.get("error").is_none(), "{op}");
    let bottom = op["bounds"][0][2].as_f64().unwrap();
    assert!((bottom + 1.0).abs() < 1e-6, "{op}");
    // The program is written in the same frame.
    command(&mut doc, json!({"cmd": "cam_generate"}));
    let post = query(&doc, json!({"query": "cam_post", "setup": 1}));
    let text = post["text"].as_str().unwrap();
    let lowest = text
        .split_whitespace()
        .filter_map(|word| word.strip_prefix('Z')?.parse::<f64>().ok())
        .fold(f64::INFINITY, f64::min);
    assert!((lowest + 1.0).abs() < 1e-6, "{text}");
}

#[test]
fn z_and_y_takes_y_and_works_out_x() {
    let s = FRAC_1_SQRT_2;
    let (work, wcs) = setup_work(json!({"orientation": "z_and_y",
        "y": {"origin": [0, 0, 0], "direction": [1, 1, 0]}}));
    axes_are(&work, [s, -s, 0.0], [s, s, 0.0], Z);
    assert_eq!(wcs["orientation"], json!("z_and_y"));
    // A Y picked aslant to Z is turned square to it.
    let (work, _) = setup_work(json!({"orientation": "z_and_y",
        "y": {"origin": [0, 0, 0], "direction": [0, 1, 1]}}));
    axes_are(&work, X, Y, Z);
    // Without a pick, the axes Z and X would give; a flip of Y turns X
    // with it, a flip of Z too.
    let (work, _) = setup_work(json!({"orientation": "z_and_y"}));
    axes_are(&work, X, Y, Z);
    let (work, _) = setup_work(json!({"orientation": "z_and_y", "flip_y": true}));
    axes_are(&work, neg(X), neg(Y), Z);
    let (work, _) = setup_work(json!({"orientation": "z_and_y", "flip_z": true}));
    axes_are(&work, neg(X), Y, neg(Z));
    // Z picked across the design's X, Y along the design's Z: X follows.
    let (work, _) = setup_work(json!({"orientation": "z_and_y", "z": "x", "y": "z"}));
    axes_are(&work, Y, Z, X);
}

#[test]
fn x_and_y_works_out_z() {
    // X along the design's X and Y up the design's Z: the tool along the
    // design's -Y (the block's front face up).
    let (work, _) = setup_work(json!({"orientation": "x_and_y", "x": "x", "y": "z"}));
    axes_are(&work, X, Z, neg(Y));
    let (work, _) =
        setup_work(json!({"orientation": "x_and_y", "x": "x", "y": "z", "flip_y": true}));
    axes_are(&work, X, neg(Z), Y);
    let (work, _) =
        setup_work(json!({"orientation": "x_and_y", "x": "x", "y": "z", "flip_x": true}));
    axes_are(&work, neg(X), Z, Y);
    // Y alone picked: X the design's.
    let (work, _) = setup_work(json!({"orientation": "x_and_y", "y": "z"}));
    axes_are(&work, X, Z, neg(Y));
}

/// A component (its sketch F1 a rectangle 20 x 20, its body F2.b0, 10
/// high) placed once, turned a quarter round the design's Z.
fn turned_plate() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Plate",
               "transform": {"translation": [0, 0, 0],
                             "rotation": {"axis": [0, 0, 1], "angle": FRAC_PI_2}}}),
    );
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "activate_component", "component": "C0"},
            {"cmd": "cam_machine_put", "machine": router()},
        ]),
    );
    doc
}

#[test]
fn a_y_picked_in_a_placed_component_is_placed() {
    let mut doc = turned_plate();
    // The rectangle's second side runs along the component's Y: the
    // design's -X where the component is placed.
    command(
        &mut doc,
        add(json!({"orientation": "z_and_y", "y": {"sketch": "F1", "curve": "c2"}})),
    );
    let (work, wcs) = first_setup(&doc);
    axes_are(&work, Y, neg(X), Z);
    assert_eq!(wcs["y"], json!({"sketch": "F1", "curve": "c2"}));
    // Its first side, along the component's X (the design's Y), as X with
    // the design's own Y: along each other.
    let e = refused(
        &mut doc,
        add(json!({"orientation": "x_and_y", "x": {"sketch": "F1", "curve": "c1"}})),
    );
    assert_eq!(e, ALONG_DESIGN);
    // With its Y picked too: X along the design's Y, Y along -X, Z up.
    command(
        &mut doc,
        add(
            json!({"orientation": "x_and_y", "x": {"sketch": "F1", "curve": "c1"},
                   "y": {"sketch": "F1", "curve": "c2"}}),
        ),
    );
    let setups = query(&doc, json!({"query": "cam_setups"}));
    axes_are(&setups["setups"][1]["work"], Y, neg(X), Z);
    // A placement that is gone.
    let e = refused(
        &mut doc,
        add(
            json!({"orientation": "z_and_y", "y": {"sketch": "F1", "curve": "c2"},
                   "y_occurrence": "O99"}),
        ),
    );
    assert_eq!(e, "A placement a CAM input was picked in is gone.");
}

#[test]
fn picks_along_each_other_are_refused() {
    let mut doc = block();
    let cases = [
        (
            json!({"orientation": "x_and_y", "x": "x",
                   "y": {"origin": [0, 0, 0], "direction": [-2, 0, 0]}}),
            ALONG,
        ),
        (json!({"orientation": "z_and_y", "z": "z", "y": "z"}), ALONG),
        (json!({"orientation": "z_and_y", "y": "z"}), ALONG_DESIGN),
        (json!({"orientation": "x_and_y", "x": "y"}), ALONG_DESIGN),
    ];
    for (wcs, want) in cases {
        assert_eq!(refused(&mut doc, add(wcs.clone())), want, "{wcs}");
    }
    // The setup's live work in the panel says the same.
    let work = query(
        &doc,
        json!({"query": "cam_setup_work", "changes": {"machine": "router",
               "wcs": {"orientation": "x_and_y", "x": "x", "y": "x"}}}),
    );
    assert_eq!(work["work"]["error"], json!(ALONG), "{work}");
}

#[test]
fn the_axis_that_follows_is_neither_picked_nor_flipped() {
    let mut doc = block();
    let cases = [
        (
            json!({"y": "y"}),
            "Y follows from Z and X: clear the Y pick, or choose Z and Y or X and Y.",
        ),
        (
            json!({"flip_y": true}),
            "Y follows from Z and X: flip Z or X instead.",
        ),
        (
            json!({"orientation": "z_and_y", "x": "x"}),
            "X follows from Z and Y: clear the X pick, or choose Z and X or X and Y.",
        ),
        (
            json!({"orientation": "z_and_y", "flip_x": true}),
            "X follows from Z and Y: flip Z or Y instead.",
        ),
        (
            json!({"orientation": "x_and_y", "z": "z"}),
            "Z follows from X and Y: clear the Z pick, or choose Z and X or Z and Y.",
        ),
        (
            json!({"orientation": "x_and_y", "flip_z": true}),
            "Z follows from X and Y: flip X or Y instead.",
        ),
        (
            json!({"orientation": "z_and_y", "y": {"sketch": "F1", "curve": "c99"}}),
            "The work Y cannot be found: pick a straight edge or an axis.",
        ),
    ];
    for (wcs, want) in cases {
        let e = refused(&mut doc, add(wcs.clone()));
        assert!(e.contains(want), "{wcs}: {e}");
    }
}

#[test]
fn editing_and_reopening_keeps_the_orientation_picks_and_flips() {
    let mut doc = block();
    command(&mut doc, add(json!({})));
    let wcs = json!({"origin": {"kind": "stock", "corner": "top_front_left"},
                     "orientation": "x_and_y", "x": "x", "y": "z", "flip_y": true});
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"wcs": wcs}}),
    );
    let (work, stored) = first_setup(&doc);
    axes_are(&work, X, neg(Z), Y);
    assert_eq!(stored, wcs);
    let saved = doc.to_json();
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(reopened.to_json(), saved);
    reopened.recompute();
    let (again, stored) = first_setup(&reopened);
    assert_eq!(stored, wcs);
    assert_eq!(again, work);
    // Back to Z and X with nothing: nothing new kept.
    command(
        &mut reopened,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"wcs": {}}}),
    );
    let (work, stored) = first_setup(&reopened);
    axes_are(&work, X, Y, Z);
    assert_eq!(
        stored,
        json!({"origin": {"kind": "stock", "corner": "top_front_left"}})
    );
}

#[test]
fn a_lathe_keeps_its_own_axes_and_reverse_z() {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": lathe()}),
    );
    for wcs in [
        json!({"flip_z": true}),
        json!({"flip_x": true}),
        json!({"orientation": "z_and_y"}),
        json!({"orientation": "z_and_x", "y": "y"}),
    ] {
        let e = refused(
            &mut doc,
            json!({"cmd": "cam_setup_add", "setup": {"machine": "lathe", "wcs": wcs}}),
        );
        assert_eq!(e, LATHE_AXES, "{wcs}");
    }
    // Its own fields stay: Reverse Z turns Z down the design's (as in
    // reverse_z_2763_tests.rs), nothing new written.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"machine": "lathe",
               "stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 5},
               "lathe": {"reverse_z": true}}}),
    );
    let (work, wcs) = first_setup(&doc);
    assert!(work.get("error").is_none(), "{work}");
    near(vector(&work["z"]), neg(Z), "reversed Z");
    for key in ["orientation", "y", "flip_x", "flip_y", "flip_z"] {
        assert!(wcs.get(key).is_none(), "{key} written: {wcs}");
    }
    // A mill setup moved onto the lathe with a flip is refused as well.
    command(&mut doc, add(json!({"flip_z": true})));
    let e = refused(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 2, "changes": {"machine": "lathe"}}),
    );
    assert_eq!(e, LATHE_AXES);
}
