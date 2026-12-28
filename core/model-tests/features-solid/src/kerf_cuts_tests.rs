// SPDX-License-Identifier: MIT
//! Kerf Cuts (mitcad/Mitcad#964) in documents with the mock kernel: the
//! board measured (its thickness and length from the From end), the kerfs
//! cut from it under its id, the layout kept with the result, From as an
//! end face or an end edge, an edit that pushes the bend off the board,
//! a thick skin's warning and the refusals of picks that are no board's
//! face and end. The volumes are checked with OCCT in `cli.kerf_cuts`
//! (`tools/cli/tests/kerf_cuts.json`).

use mitcad_model_commands::prelude::*;
use serde_json::{Value, json};

use mitcad_model::features::FeatureDef;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Curve3;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus, ModelError};

fn add(doc: &mut Document<MockKernel>, value: Value) -> Result<FeatureUid, ModelError> {
    doc.add_feature(&def(value), None).map(|added| added.uid)
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn error(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match status(doc, uid) {
        FeatureStatus::Failed(message) => message.agent_text().to_owned(),
        other => panic!("expected a failure, got {other:?}"),
    }
}

fn cuts(doc: &Document<MockKernel>) -> usize {
    doc.kernel().calls.borrow().get("cut").copied().unwrap_or(0)
}

fn line(start: [f64; 3], end: [f64; 3]) -> Curve3 {
    Curve3::Line { start, end }
}

/// The top face's outline from x = `from` to x = `to`, 100 across, at
/// z = 20.
fn outline(from: f64, to: f64) -> Vec<Curve3> {
    vec![
        line([from, 0.0, 20.0], [to, 0.0, 20.0]),
        line([to, 0.0, 20.0], [to, 100.0, 20.0]),
        line([to, 100.0, 20.0], [from, 100.0, 20.0]),
        line([from, 100.0, 20.0], [from, 0.0, 20.0]),
    ]
}

/// A board 1000 x 100 x 20 (Box1, F1.b0): its top F1:top (z = 20) is cut,
/// its end F1:side3 (x = 0) is From.
fn board() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_edges.set(true);
    *doc.kernel().curves.borrow_mut() = outline(0.0, 1000.0);
    add(
        &mut doc,
        json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
               "length": 1000, "width": 100, "height": 20, "operation": "new_body"}),
    )
    .unwrap();
    doc
}

/// blocklayer's example: 300 outside, 90°, a 2 mm kerf, 3 mm of wood left,
/// its spacing (Glue Gap, empty), from 100 along the board; `more` fields
/// replace these.
fn kerf_cuts(more: Value) -> Value {
    let mut def = json!({"type": "kerf_cuts", "body": "F1.b0", "face": "F1:top",
                         "from_face": "F1:side3", "distance": 100, "radius": 300,
                         "angle": "90 deg", "kerf_width": 2, "min_thickness": 3,
                         "kerfs_close": "glue_gap"});
    for (key, value) in more.as_object().unwrap() {
        if value.is_null() {
            def.as_object_mut().unwrap().remove(key);
        } else {
            def[key] = value.clone();
        }
    }
    def
}

#[test]
fn cuts_sixteen_kerfs_and_keeps_the_body() {
    let mut doc = board();
    let uid = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_eq!(cuts(&doc), 1);
    assert!(doc.body_shape("F1.b0".parse().unwrap()).is_some());
    let output = doc.kerf_cuts_output(uid).expect("the layout is kept");
    assert_eq!(output.layout.count, 16);
    assert!((output.thickness - 20.0).abs() < 1e-6);
    assert!((output.board_length - 1000.0).abs() < 1e-6);
    assert!((output.layout.centers[0] - 100.0).abs() < 1e-6);
    assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));
}

#[test]
fn from_edge_gives_the_same_layout() {
    let mut doc = board();
    let by_face = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let mut other = board();
    let by_edge = add(
        &mut other,
        kerf_cuts(json!({"from_face": null, "from_edge": "E{F1:side3|F1:top}"})),
    )
    .unwrap();
    assert_eq!(status(&other, by_edge), FeatureStatus::Ok);
    // Equal, not near: the edge gives the same end, so both layouts come
    // from the same numbers by the same computation.
    assert_eq!(
        doc.kerf_cuts_output(by_face).unwrap().layout,
        other.kerf_cuts_output(by_edge).unwrap().layout
    );
}

#[test]
fn refuses_a_non_planar_face() {
    // Without box faces the mock kernel has a side face curved.
    let mut doc = board();
    doc.kernel().box_faces.set(false);
    let uid = add(&mut doc, kerf_cuts(json!({"face": "F1:side0"}))).unwrap();
    assert!(
        error(&doc, uid).contains("the face to cut must be planar"),
        "{}",
        error(&doc, uid)
    );
}

#[test]
fn refuses_from_not_perpendicular_to_the_face() {
    let mut doc = board();
    let uid = add(&mut doc, kerf_cuts(json!({"from_face": "F1:bottom"}))).unwrap();
    assert!(
        error(&doc, uid).contains("at right angles to the face"),
        "{}",
        error(&doc, uid)
    );
}

#[test]
fn refuses_from_not_at_an_end() {
    // The face runs on past From's side of the board.
    let mut doc = board();
    *doc.kernel().curves.borrow_mut() = outline(-1000.0, 1000.0);
    let uid = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    assert!(
        error(&doc, uid).contains("From must be an end of the board"),
        "{}",
        error(&doc, uid)
    );
}

#[test]
fn refuses_when_both_or_no_from_are_given() {
    let mut doc = board();
    let none = doc.add_feature(&def(kerf_cuts(json!({"from_face": null}))), None);
    assert!(none.unwrap_err().to_string().contains("no From"));
    let both = doc.add_feature(
        &def(kerf_cuts(json!({"from_edge": "E{F1:side3|F1:top}"}))),
        None,
    );
    assert!(both.unwrap_err().to_string().contains("not both"));
}

#[test]
fn refuses_when_thickness_cannot_be_measured() {
    // A bore through the board under the face's middle.
    let mut doc = board();
    doc.kernel().tube_bore.set(Some(10.0));
    let uid = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    assert!(
        error(&doc, uid).contains("thickness cannot be measured"),
        "{}",
        error(&doc, uid)
    );
}

#[test]
fn edit_that_overruns_fails_and_says_by_how_much() {
    let mut doc = board();
    let uid = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    doc.edit_feature(uid, &def(kerf_cuts(json!({"distance": 600}))))
        .unwrap();
    assert!(
        error(&doc, uid).contains("runs 72.2 mm past the end of the board"),
        "{}",
        error(&doc, uid)
    );
}

#[test]
fn thick_skin_warns_but_cuts() {
    let mut doc = board();
    let uid = add(&mut doc, kerf_cuts(json!({"min_thickness": 12}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_eq!(cuts(&doc), 1);
    assert!(
        doc.warnings(uid)
            .iter()
            .any(|w| w.contains("more than half the board's thickness")),
        "{:?}",
        doc.warnings(uid)
    );
}

#[test]
fn needs_the_values_its_choices_use() {
    let mut doc = board();
    let result = doc.add_feature(&def(kerf_cuts(json!({"radius": null}))), None);
    assert!(result.unwrap_err().to_string().contains("radius"));
    let result = doc.add_feature(&def(kerf_cuts(json!({"tool": "tapered_flat"}))), None);
    assert!(result.unwrap_err().to_string().contains("diameter"));
}

#[test]
fn the_type_is_listed() {
    assert!(FeatureDef::TYPE_NAMES.contains(&"kerf_cuts"));
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    use mitcad_model_api::DocumentApi;
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

#[test]
fn the_query_reports_the_layout() {
    let mut doc = board();
    let uid = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let answer = query(&doc, json!({"query": "kerf_cuts", "uid": uid}));
    assert_eq!(answer["status"], "ok", "{answer}");
    assert_eq!(answer["count"], 16);
    assert_eq!(answer["kerf_width"], 2.0);
    assert!((answer["spacing"].as_f64().unwrap() - 31.416).abs() < 1e-3);
    assert!((answer["wood_between"].as_f64().unwrap() - 29.416).abs() < 1e-3);
    assert_eq!(answer["centers"].as_array().unwrap().len(), 16);
    assert!((answer["outside_radius"].as_f64().unwrap() - 300.0).abs() < 1e-6);
    assert!((answer["inside_radius"].as_f64().unwrap() - 280.0).abs() < 1e-6);
    assert!((answer["angle_deg"].as_f64().unwrap() - 90.0).abs() < 1e-6);
    assert!((answer["thickness"].as_f64().unwrap() - 20.0).abs() < 1e-6);
    assert!((answer["depth"].as_f64().unwrap() - 17.0).abs() < 1e-6);
    assert!((answer["board_length"].as_f64().unwrap() - 1000.0).abs() < 1e-6);
    assert_eq!(answer["warnings"], json!([]));
}

#[test]
fn the_query_reports_a_failure_and_no_preview_without_one() {
    let mut doc = board();
    let uid = add(&mut doc, kerf_cuts(json!({"distance": 600}))).unwrap();
    let answer = query(&doc, json!({"query": "kerf_cuts", "uid": uid}));
    assert_eq!(answer["status"], "error", "{answer}");
    assert!(
        answer["error"]
            .as_str()
            .unwrap()
            .contains("past the end of the board")
    );
    let none = {
        use mitcad_model_api::DocumentApi;
        doc.query(&json!({"query": "kerf_cuts", "preview": true}).to_string())
    };
    assert!(
        none.unwrap_err()
            .to_string()
            .contains("no Kerf Cuts feature is being previewed")
    );
}

#[test]
fn the_preview_reports_the_layout_for_the_panel() {
    use mitcad_model_api::DocumentApi;
    let mut doc = board();
    let command = json!({"cmd": "add_feature", "def": kerf_cuts(json!({}))});
    let report: Value = serde_json::from_str(&doc.preview(&command.to_string()).unwrap()).unwrap();
    assert_eq!(report["kerf_cuts"]["count"], 16, "{report}");
    assert!((report["kerf_cuts"]["spacing"].as_f64().unwrap() - 31.416).abs() < 1e-3);
    let previewed = query(&doc, json!({"query": "kerf_cuts", "preview": true}));
    assert_eq!(previewed["status"], "preview");
    assert_eq!(previewed["count"], 16);
}

/// The top face's outline from x = `from` to x = `to` and y = `near` to
/// y = `far`, at z = 20.
fn outline_across(from: f64, to: f64, near: f64, far: f64) -> Vec<Curve3> {
    vec![
        line([from, near, 20.0], [to, near, 20.0]),
        line([to, near, 20.0], [to, far, 20.0]),
        line([to, far, 20.0], [from, far, 20.0]),
        line([from, far, 20.0], [from, near, 20.0]),
    ]
}

#[test]
fn kerfs_reach_across_the_whole_board() {
    // The face narrower than the board (its long edges chamfered 10 mm):
    // the kerfs still run out through the board's sides, 1 mm past each.
    let mut doc = board();
    *doc.kernel().curves.borrow_mut() = outline_across(0.0, 1000.0, 10.0, 90.0);
    let uid = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let specs = doc.kernel().specs.borrow().clone();
    let spec = specs
        .iter()
        .rev()
        .find(|s| s.starts_with("extrude F2"))
        .expect("the kerfs' extrusion");
    assert!(
        spec.contains("from offset -51:") && spec.contains("distance 102 taper"),
        "{spec}"
    );
}

#[test]
fn refuses_a_kerf_over_a_hole() {
    // A blind hole under the second kerf, 131.416 mm from the end in the
    // middle across: no wood under it to the board's far face.
    let mut doc = board();
    doc.kernel().blind_hole_floor.set(Some([
        100.0 + 300.0 * std::f64::consts::FRAC_PI_2 / 15.0,
        50.0,
        5.0,
    ]));
    let uid = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    assert!(
        error(&doc, uid).contains("under the kerf 131.4 mm from the end"),
        "{}",
        error(&doc, uid)
    );
}

#[test]
fn a_kerf_runs_over_a_window() {
    // An opening right through the board under the second kerf, 131.4 mm from
    // the end, a quarter across: there is wood beside it, so the kerfs are
    // cut as without it. (The mock's opening is known to lines into the
    // board only: along the kerf it finds the whole width.)
    let mut doc = board();
    let whole = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let whole = doc.kerf_cuts_output(whole).unwrap().clone();
    let window = |near: f64, far: f64| {
        let doc = board();
        let opening = ([125.0, near], [140.0, far], None);
        doc.kernel().openings.borrow_mut().push(opening);
        doc
    };
    let mut doc = window(70.0, 80.0);
    let uid = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_eq!(doc.kerf_cuts_output(uid).unwrap(), whole);

    // None in the middle of the wood along the kerf either: refused.
    let mut doc = window(40.0, 60.0);
    let uid = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    assert_eq!(
        error(&doc, uid),
        "there is no wood under the kerf 131.4 mm from the end"
    );
}

#[test]
fn the_output_keeps_the_wood_along_each_kerf() {
    // From the centre line over half the face's width each way, along the
    // kerf: 50, 40 where the long edges are chamfered 10 mm, 50 / cos 30°
    // where it is slanted, there but for the hundredth of a millimetre either
    // side of the kerf that it is measured at.
    let slanted = 50.0 / std::f64::consts::FRAC_PI_6.cos();
    for (near, angle, half) in [
        (0.0, "0 deg", 50.0),
        (10.0, "0 deg", 40.0),
        (0.0, "30 deg", slanted),
    ] {
        let mut doc = board();
        *doc.kernel().curves.borrow_mut() = outline_across(0.0, 1000.0, near, 100.0 - near);
        let uid = add(&mut doc, kerf_cuts(json!({"kerf_angle": angle}))).unwrap();
        let output = doc.kerf_cuts_output(uid).unwrap();
        assert_eq!(output.wood.len(), output.layout.count as usize);
        for wood in &output.wood {
            assert!(
                matches!(wood[..], [[from, to]]
                    if (from + half).abs() < 0.01 && (to - half).abs() < 0.01),
                "{wood:?} is not {half} each way"
            );
        }
    }
}

#[test]
fn in_longer_board_needs_a_distance() {
    // Without one the first kerf would sit on the board's end and overrun.
    let mut doc = board();
    let result = doc.add_feature(&def(kerf_cuts(json!({"distance": null}))), None);
    assert!(result.unwrap_err().to_string().contains("a distance"));
    // End to End takes none.
    let end_to_end = kerf_cuts(json!({"distance": null, "extent": "end_to_end",
                                      "specify_by": "radius", "radius": 637}));
    assert!(doc.add_feature(&def(end_to_end), None).is_ok());
}

#[test]
fn refuses_values_out_of_range() {
    let mut doc = board();
    for (more, words) in [
        (
            json!({"radius": -300}),
            "the kerf cuts' radius must be greater than zero",
        ),
        (
            json!({"kerf_width": 0}),
            "the kerf cuts' kerf width must be greater than zero",
        ),
        (
            json!({"min_thickness": -1}),
            "the kerf cuts' min thickness must be greater than zero",
        ),
        (
            json!({"glue_gap": -1}),
            "the kerf cuts' glue gap must not be negative",
        ),
        (
            json!({"distance": -5}),
            "the kerf cuts' distance must not be negative",
        ),
        (
            json!({"angle": "400 deg"}),
            "the kerf cuts' angle must be more than 0° and at most 360°",
        ),
        (
            json!({"tool": "tapered_flat", "diameter": 6, "included_angle": "180 deg"}),
            "the kerf cuts' included angle must be from 0° to less than 180°",
        ),
        (
            json!({"tool": "tapered_flat", "diameter": 6, "included_angle": "60 deg", "tip": -1}),
            "the kerf cuts' tip must not be negative",
        ),
    ] {
        let result = doc.add_feature(&def(kerf_cuts(more.clone())), None);
        let message = result.expect_err("refused").to_string();
        assert!(message.contains(words), "{more}: {message}");
    }
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9)
}

#[test]
fn the_output_keeps_the_frame_and_the_pivot() {
    let mut doc = board();
    let uid = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let output = doc.kerf_cuts_output(uid).expect("the layout is kept");
    assert!(
        near(output.frame.origin, [0.0, 50.0, 20.0]),
        "{:?}",
        output.frame
    );
    assert!(near(output.frame.x_axis, [1.0, 0.0, 0.0]));
    assert!(near(output.frame.y_axis, [0.0, 0.0, -1.0]));
    assert!((output.board_width - 100.0).abs() < 1e-9);
    // blocklayer's spacing (Glue Gap, empty): the kerfs close about the
    // thickness.
    assert_eq!(output.pivot_depth, output.thickness);

    let mut doc = board();
    let uid = add(&mut doc, kerf_cuts(json!({"kerfs_close": null}))).unwrap();
    let output = doc.kerf_cuts_output(uid).unwrap();
    assert_eq!(output.pivot_depth, output.layout.depth);

    let mut doc = board();
    let uid = add(&mut doc, kerf_cuts(json!({"glue_gap": 0.5}))).unwrap();
    let output = doc.kerf_cuts_output(uid).unwrap();
    assert_eq!(output.pivot_depth, output.layout.depth);
}

#[test]
fn the_output_keeps_the_boards_sides() {
    // Across the board (y) from its centre line (y = 50): the bounding box,
    // 50 each way, also with its long edges chamfered (the face 80 wide) and
    // with slanted kerfs, which run along the board too.
    let mut doc = board();
    let uid = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    assert_eq!(doc.kerf_cuts_output(uid).unwrap().sides, [-50.0, 50.0]);
    let mut doc = board();
    *doc.kernel().curves.borrow_mut() = outline_across(0.0, 1000.0, 10.0, 90.0);
    let uid = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let output = doc.kerf_cuts_output(uid).unwrap();
    assert_eq!(output.sides, [-50.0, 50.0]);
    assert!((output.board_width - 80.0).abs() < 1e-9);
    let mut doc = board();
    let uid = add(&mut doc, kerf_cuts(json!({"kerf_angle": "30 deg"}))).unwrap();
    assert_eq!(doc.kerf_cuts_output(uid).unwrap().sides, [-50.0, 50.0]);
}

#[test]
fn measures_the_board_past_a_kerf_cut_into_the_opposite_face() {
    // A Kerf Cuts on the top cuts its first kerf at the board's middle
    // (500), 17 deep: a ray from the bottom there meets 3 of wood (the
    // mock's opening), which would leave no room for a second Kerf Cuts' 3
    // of uncut wood. Its thickness is then measured at its bend (100): 20.
    let mut doc = board();
    // A cut takes wood out of the box (the mock's bounds would otherwise
    // grow by the kerfs' overshoot past the face).
    doc.kernel().cuts_keep_bounds.set(true);
    let top = add(&mut doc, kerf_cuts(json!({"distance": 500}))).unwrap();
    assert_eq!(doc.kerf_cuts_output(top).unwrap().layout.centers[0], 500.0);
    doc.kernel()
        .openings
        .borrow_mut()
        .push(([499.0, 0.0], [501.0, 100.0], Some(3.0)));
    let bottom = add(
        &mut doc,
        kerf_cuts(json!({"face": "F1:bottom", "distance": 100})),
    )
    .unwrap();
    assert_eq!(status(&doc, bottom), FeatureStatus::Ok);
    assert_eq!(doc.kerf_cuts_output(bottom).unwrap().thickness, 20.0);
}

/// The direction of the kerfs' extrusion, from the mock kernel's log.
fn kerf_direction(doc: &Document<MockKernel>) -> [f64; 3] {
    let specs = doc.kernel().specs.borrow().clone();
    let spec = specs
        .iter()
        .rev()
        .find(|s| s.starts_with("extrude F2"))
        .expect("the kerfs' extrusion");
    let numbers: Vec<f64> = spec
        .split("along [")
        .nth(1)
        .and_then(|rest| rest.split(']').next())
        .expect("a direction")
        .split(',')
        .map(|n| n.trim().parse().unwrap())
        .collect();
    [numbers[0], numbers[1], numbers[2]]
}

fn close(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6)
}

#[test]
fn slanted_kerfs_cut_in_the_kerf_frame() {
    use mitcad_model::features::kerf_cuts::Hand;
    let mut doc = board();
    let uid = add(&mut doc, kerf_cuts(json!({"kerf_angle": "30 deg"}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let output = doc.kerf_cuts_output(uid).unwrap();
    assert!(
        near(output.frame.origin, [0.0, 50.0, 20.0]),
        "{:?}",
        output.frame
    );
    assert!(
        close(output.frame.x_axis, [0.8660254, 0.5, 0.0]),
        "{:?}",
        output.frame
    );
    assert!(near(output.frame.y_axis, [0.0, 0.0, -1.0]));
    assert_eq!(output.hand, Hand::Right);
    let direction = kerf_direction(&doc);
    assert!(close(direction, [-0.5, 0.8660254, 0.0]), "{direction:?}");

    let mut doc = board();
    let uid = add(
        &mut doc,
        kerf_cuts(json!({"kerf_angle": "30 deg", "hand": "left"})),
    )
    .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let output = doc.kerf_cuts_output(uid).unwrap();
    assert_eq!(output.hand, Hand::Left);
    assert!(
        close(output.frame.x_axis, [0.8660254, -0.5, 0.0]),
        "{:?}",
        output.frame
    );
    let direction = kerf_direction(&doc);
    assert!(close(direction, [0.5, 0.8660254, 0.0]), "{direction:?}");
}

#[test]
fn wood_samples_follow_the_slanted_kerf() {
    // A blind hole under the second kerf's line, a quarter across from the
    // centre line: the kerf crosses the centre line 136.3 mm from the end.
    let hole = [121.84223055494371, 75.0, 5.0];
    let mut doc = board();
    doc.kernel().blind_hole_floor.set(Some(hole));
    let uid = add(&mut doc, kerf_cuts(json!({"kerf_angle": "30 deg"}))).unwrap();
    assert!(
        error(&doc, uid).contains("under the kerf 136.3 mm from the end"),
        "{}",
        error(&doc, uid)
    );
    // No square kerf passes over it.
    let mut doc = board();
    doc.kernel().blind_hole_floor.set(Some(hole));
    let uid = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
}

/// A board 2000 x 100 x 20, otherwise as [`board`].
fn long_board() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_edges.set(true);
    *doc.kernel().curves.borrow_mut() = outline(0.0, 2000.0);
    add(
        &mut doc,
        json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
               "length": 2000, "width": 100, "height": 20, "operation": "new_body"}),
    )
    .unwrap();
    doc
}

#[test]
fn a_slanted_bend_past_360_is_accepted() {
    let bend = json!({"radius": 150, "angle": "540 deg", "kerf_angle": "30 deg",
                      "kerf_width": 3, "kerfs_close": "touching"});
    // The bend uses some 1730 mm of the board's centre line.
    let mut doc = long_board();
    let uid = add(&mut doc, kerf_cuts(bend.clone())).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);

    let mut square = bend;
    square["kerf_angle"] = Value::Null;
    let mut doc = long_board();
    let result = doc.add_feature(&def(kerf_cuts(square)), None);
    let message = result.expect_err("refused").to_string();
    assert!(
        message.contains("the kerf cuts' angle must be more than 0° and at most 360°"),
        "{message}"
    );
}

#[test]
fn refuses_a_kerf_angle_out_of_range() {
    let mut doc = board();
    for angle in ["90 deg", "-1 deg"] {
        let result = doc.add_feature(&def(kerf_cuts(json!({"kerf_angle": angle}))), None);
        let message = result.expect_err("refused").to_string();
        assert!(
            message.contains("the kerf cuts' kerf angle must be from 0° to less than 90°"),
            "{angle}: {message}"
        );
    }
}

#[test]
fn a_helix_in_a_longer_board_needs_its_turns() {
    let mut doc = board();
    let helix = kerf_cuts(
        json!({"specify_by": "helix_rise", "radius": 150, "rise": 120,
                                 "angle": null}),
    );
    let result = doc.add_feature(&def(helix), None);
    let message = result.expect_err("refused").to_string();
    assert!(
        message.contains("the kerf cuts need their turns"),
        "{message}"
    );
}

#[test]
fn the_query_reports_the_helix() {
    let bend = json!({"radius": 150, "angle": "540 deg", "kerf_angle": "30 deg",
                      "kerf_width": 3, "kerfs_close": "touching"});
    let mut doc = long_board();
    let uid = add(&mut doc, kerf_cuts(bend)).unwrap();
    let answer = query(&doc, json!({"query": "kerf_cuts", "uid": uid}));
    let number = |key: &str| {
        answer[key]
            .as_f64()
            .unwrap_or_else(|| panic!("{key}: {answer}"))
    };
    assert!((number("kerf_angle_deg") - 30.0).abs() < 1e-9, "{answer}");
    assert_eq!(answer["hand"], "right");
    assert!((number("turns") - 1.5).abs() < 1e-9, "{answer}");
    assert!((number("rise") - 544.1).abs() < 0.1, "{answer}");
    for key in [
        "positions",
        "edge_offset",
        "turn_gap",
        "helix_height",
        "board_length_used",
    ] {
        assert!(!answer[key].is_null(), "{key}: {answer}");
    }

    // Square kerfs: the answer is the one it always was.
    let mut doc = board();
    let uid = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let answer = query(&doc, json!({"query": "kerf_cuts", "uid": uid}));
    for key in [
        "kerf_angle_deg",
        "hand",
        "positions",
        "edge_offset",
        "rise",
        "turn_gap",
        "helix_height",
        "turns",
        "board_length_used",
    ] {
        assert!(answer.get(key).is_none(), "{key}: {answer}");
    }
}

#[test]
fn a_helixs_turns_are_unitless() {
    // A bare "1.5" in an inch design is 1.5 turns, not 1.5 in.
    assert!(mitcad_model::parameters::slot_unit("turns").is_unitless());
}
