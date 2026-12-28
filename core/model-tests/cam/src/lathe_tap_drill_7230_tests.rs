// SPDX-License-Identifier: MIT
//! Tapping on a lathe's axis with a taper pipe tap (mitcad#7230): a tap
//! without a Tap Drill of its own takes the tap drill of the hole's thread.
//! It wanted a straight thread's before: a 1/2-14 NPT hole drilled 17.5 mm
//! was too narrow, and a 19.52 mm drill was asked for. A block 40 x 40 x 30
//! turned about its middle, with a tapped hole 25 deep there.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;

use super::{command, query, wall};

/// The block with a hole of `thread` on its axis, bored as wide as given;
/// on a lathe with a drill (1) and a tap (2).
fn tapped(thread: &Value, bore: f64, drill: f64, tap: &Value) -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.cuts_keep_bounds.set(true);
    kernel.copies_by_bounds.set(true);
    kernel.measures_selections.set(true);
    kernel.side_planes.borrow_mut().insert(
        "F1:top".into(),
        mitcad_model::kernel::Plane {
            origin: [0.0, 0.0, 30.0],
            normal: [0.0, 0.0, 1.0],
        },
    );
    wall(
        &kernel,
        "F2:hole0.wall",
        [20.0, 20.0, 5.0],
        [0.0, 0.0, 1.0],
        bore,
        25.0,
        true,
        1.0,
    );
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 40, "height": 30, "operation": "new_body"}},
            {"cmd": "add_feature", "def": {"type": "hole",
             "placement": {"type": "face", "body": "F1.b0", "face": "F1:top",
                           "points": [[20, 20, 30]]},
             "diameter": bore, "extent": {"type": "distance", "depth": 25},
             "thread": thread}},
            {"cmd": "cam_machine_put", "machine": {
                "id": "lathe",
                "machine": {
                    "name": "Lathe",
                    "controller": "linuxcnc_turning",
                    "travel": {"min": [-5, 0, -300], "max": [150, 0, 200]},
                    "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0,
                                "nose_length": 0},
                    "max_feed": 5000,
                    "rapid_feed": 20000,
                    "lathe": {"turret_stations": 8, "chuck_diameter": 160, "chuck_length": 50}
                },
                "tools": {"tools": [
                    {"number": 1, "name": "Drill", "shape": {"kind": "drill", "point_angle": 118},
                     "diameter": drill, "flute_length": 40, "length": 60},
                    tap
                ]}
            }},
            {"cmd": "cam_setup_add", "setup": {
                "stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 5},
                "lathe": {"program_number": 7230}
            }},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "name": "Drill", "kind": {"type": "turn_drill", "depth": 22}, "tool": 1}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "name": "Tap", "kind": {"type": "turn_drill", "cycle": "tapping", "depth": 15},
                "tool": 2}},
        ]),
    );
    doc
}

fn tap(diameter: f64, shape: Value) -> Value {
    json!({"number": 2, "name": "Tap", "shape": shape, "diameter": diameter,
           "flute_length": 20, "length": 40})
}

fn half_npt() -> Value {
    json!({"standard": "npt", "designation": "1/2-14 NPT", "taper": true})
}

/// What Generate and Post Process say of the tapping, the same in both; it
/// is made and written all the same.
fn said(doc: &mut Document<MockKernel>) -> Vec<String> {
    let made = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    let made = &made["setups"][0];
    for operation in made["operations"].as_array().unwrap() {
        assert_eq!(operation["state"], json!("up_to_date"), "{made:#}");
    }
    let found: Vec<String> = made["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["kind"] == json!("hole"))
        .map(|f| f["message"].as_str().unwrap().to_owned())
        .collect();
    let posted = query(doc, json!({"query": "cam_post", "setup": 1}));
    assert!(
        posted["text"].as_str().unwrap().contains("G33.1 Z-15."),
        "{posted:#}"
    );
    let warned = posted.get("warnings").cloned().unwrap_or(json!([]));
    assert_eq!(warned, json!(found), "{posted:#}");
    found
}

fn too_narrow(hole: &str, drill: &str) -> Vec<String> {
    vec![format!(
        "Tap: the hole drilled before it is {hole} mm wide, narrower than the tap's drill \
         ({drill} mm)."
    )]
}

/// The reported hole: right for its thread when drilled 17.5 mm, and the
/// tap simulated in it takes nothing more away; drilled 15 mm the warning
/// names the thread's tap drill. An Rc 1/2 hole the same way.
#[test]
fn a_taper_pipe_tap_on_a_lathe_wants_its_threads_tap_drill() {
    let npt = || tap(21.336, json!({"kind": "tap", "pitch": 1.814}));
    let mut doc = tapped(&half_npt(), 17.473, 17.5, &npt());
    assert_eq!(said(&mut doc), Vec::<String>::new());
    let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
    let numbers = |key: &str| -> Vec<f64> {
        sim["stock"][key]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect()
    };
    let widest = numbers("z")
        .into_iter()
        .zip(numbers("inner"))
        .filter(|(z, _)| (-14.0..-1.0).contains(z))
        .map(|(_, inner)| inner)
        .reduce(f64::max)
        .unwrap();
    assert!((widest - 8.75).abs() < 1e-6, "{widest}");

    let mut doc = tapped(&half_npt(), 17.473, 15.0, &npt());
    assert_eq!(said(&mut doc), too_narrow("15", "17.47"));

    let rc = json!({"standard": "iso_taper", "designation": "Rc 1/2", "taper": true});
    let rc_tap = tap(20.955, json!({"kind": "tap", "pitch": 1.814}));
    assert_eq!(
        said(&mut tapped(&rc, 18.1, 18.0, &rc_tap)),
        Vec::<String>::new()
    );
}

/// A Tap Drill of the tap's own, a forming tap, a tap of another size and a
/// straight thread of the same size want what they did before.
#[test]
fn every_other_tap_on_a_lathe_wants_what_it_did() {
    let straight = json!({"standard": "custom", "custom": {"major": 21.336, "pitch": 1.814}});
    let cutting = || json!({"kind": "tap", "pitch": 1.814});
    for (thread, bore, tap, drill) in [
        (
            half_npt(),
            17.473,
            tap(
                21.336,
                json!({"kind": "tap", "pitch": 1.814, "tap_drill": 19}),
            ),
            "19",
        ),
        (
            half_npt(),
            17.473,
            tap(
                21.336,
                json!({"kind": "tap", "pitch": 1.814, "forming": true}),
            ),
            "20.43",
        ),
        (half_npt(), 17.473, tap(26.67, cutting()), "24.86"),
        (straight, 19.372, tap(21.336, cutting()), "19.52"),
    ] {
        let mut doc = tapped(&thread, bore, 17.5, &tap);
        assert_eq!(said(&mut doc), too_narrow("17.5", drill), "{tap}");
    }
}
