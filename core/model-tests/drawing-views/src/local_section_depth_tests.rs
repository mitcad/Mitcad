// SPDX-License-Identifier: MIT
//! A local section's depth picked on a view across it (mitcad#3854, GitHub
//! #1278): an edge, an axis or a hole's centre picked on a view projected
//! from the local section's view sets the plane of the cut, square to the
//! view, through it. The kernel is given the plane's level along the view's
//! direction; the reference is kept by its topological names, found again
//! on every draw so that the cut follows the model, said on the view when
//! it is lost (the depth value then cuts), given up for the depth value,
//! and the boundary is drawn again in place, keeping its depth.
//!
//! The mock kernel gives a box's cut face where the plane crosses it; the
//! tests give the block's edges and a face the curves and the surface they
//! stand for (the mock's `edge_curves` and `surfaces`).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::Kernel;
use mitcad_model::datum::{CurveGeometry, SurfaceGeometry};
use mitcad_model::ids::BodyUid;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// A view of the first sheet in the `drawing` query.
fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}"))
}

/// Whether the front view's group draws hatch lines.
fn hatched(doc: &Document<MockKernel>) -> bool {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["groups"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter(|g| g["id"] == "view-front")
        .flat_map(|g| g["items"].as_array().cloned().unwrap_or_default())
        .any(|item| item.get("line").is_some() && item["pen"] == "hatch")
}

/// The levels of the local sections the kernel was given by the front
/// view's last projection that had any.
fn last_levels(doc: &Document<MockKernel>) -> Vec<Option<f64>> {
    doc.kernel()
        .projected_locals
        .borrow()
        .iter()
        .rev()
        .find(|l| !l.is_empty())
        .map(|l| l.iter().map(|c| c.level).collect())
        .unwrap_or_default()
}

fn line(start: [f64; 3], end: [f64; 3]) -> CurveGeometry {
    CurveGeometry::Line { start, end }
}

/// The block 40 x 30 x 20 from the origin (F2.b0, its front at y 0 nearest
/// the front view's eye, its back at y 30), its front view at 1:1 (view 1)
/// and the view projected to its right (view 2, looking across it), and
/// the block's edges standing for a step's edge lying across the front
/// view's direction 12 deep (0), an edge running along it (1) and a hole's
/// rim seen end on in the side view 18 deep (2). Their names.
fn stepped() -> (Document<MockKernel>, Vec<String>) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    assert!(names.len() >= 3, "{names:?}");
    {
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        curves.insert(
            names[0].clone(),
            line([40.0, 12.0, 0.0], [40.0, 12.0, 20.0]),
        );
        curves.insert(names[1].clone(), line([40.0, 0.0, 5.0], [40.0, 30.0, 5.0]));
        curves.insert(
            names[2].clone(),
            CurveGeometry::Circle {
                center: [40.0, 18.0, 10.0],
                normal: [1.0, 0.0, 0.0],
                radius: 3.0,
                start: [40.0, 21.0, 10.0],
                end: [40.0, 21.0, 10.0],
            },
        );
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "right"}),
    );
    (doc, names)
}

/// A local section of the front view, the view's x 10..30 and y 5..15,
/// 5 deep by its value, its depth picked as `pick` on view 2.
fn cut_to(doc: &mut Document<MockKernel>, pick: Value) {
    command(
        doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "add_local_section": {"boundary": [[90, 115], [110, 115], [110, 125], [90, 125]],
                                     "depth": 5, "depth_from": {"view": 2, "pick": pick}}}),
    );
}

fn edge(name: &str) -> Value {
    json!({"body": "F2.b0", "edge": name})
}

#[test]
fn a_local_section_cuts_through_an_edge_or_a_hole_center_picked_on_a_view_across_it() {
    let (mut doc, names) = stepped();
    cut_to(&mut doc, edge(&names[0]));

    // Kept as picked, with its depth value; the kernel cuts through the
    // edge, 12 behind the front (the front view looks along -y), and the
    // cut faces hatch within the boundary.
    let local = &view(&doc, 1)["local_sections"][0];
    assert_eq!(local["depth"], 5.0, "{local}");
    assert_eq!(local["depth_from"]["view"], 2, "{local}");
    assert_eq!(
        local["depth_from"]["pick"]["edge"],
        names[0].as_str(),
        "{local}"
    );
    let levels = last_levels(&doc);
    assert_eq!(levels.len(), 1);
    assert!(levels[0].is_some_and(|l| near(l, -12.0)), "{levels:?}");
    assert!(hatched(&doc));

    // The model moves the edge: the cut follows it, found again on the
    // next draw.
    doc.kernel().edge_curves.borrow_mut().insert(
        names[0].clone(),
        line([40.0, 16.0, 0.0], [40.0, 16.0, 20.0]),
    );
    assert!(view(&doc, 1)["warnings"].is_null());
    let levels = last_levels(&doc);
    assert!(levels[0].is_some_and(|l| near(l, -16.0)), "{levels:?}");

    // A hole's rim seen end on: its centre.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "edit_local_section": {"index": 0, "depth_from": {"view": 2, "pick": edge(&names[2])}}}),
    );
    let levels = last_levels(&doc);
    assert!(levels[0].is_some_and(|l| near(l, -18.0)), "{levels:?}");

    // The middle of an edge running toward the eye is a point of one depth.
    let mut middle = edge(&names[1]);
    middle["point"] = json!("center");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "edit_local_section": {"index": 0, "depth_from": {"view": 2, "pick": middle}}}),
    );
    let levels = last_levels(&doc);
    assert!(levels[0].is_some_and(|l| near(l, -15.0)), "{levels:?}");

    // Given up: the depth value cuts again (5 behind the front), and the
    // reference is gone from the query.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "edit_local_section": {"index": 0, "depth_from": null}}),
    );
    assert!(view(&doc, 1)["local_sections"][0]["depth_from"].is_null());
    assert_eq!(last_levels(&doc), vec![None]);
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(view(&doc, 1)["local_sections"][0]["depth_from"].is_object());

    // A depth value typed in the panel sets the depth again.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "local_section_depth": {"index": 0, "depth": 8}}),
    );
    let local = &view(&doc, 1)["local_sections"][0];
    assert_eq!(local["depth"], 8.0);
    assert!(local["depth_from"].is_null(), "{local}");
}

#[test]
fn an_axis_across_the_view_sets_the_depth_and_one_along_it_is_refused() {
    let (mut doc, _) = stepped();
    let across = format!("F2:end({R})");
    let along = format!("F2:start({R})");
    {
        let mut surfaces = doc.kernel().surfaces.borrow_mut();
        surfaces.insert(
            across.clone(),
            SurfaceGeometry::Cylinder {
                origin: [20.0, 22.0, 10.0],
                axis: [0.0, 0.0, 1.0],
                radius: 4.0,
            },
        );
        surfaces.insert(
            along.clone(),
            SurfaceGeometry::Cylinder {
                origin: [20.0, 22.0, 10.0],
                axis: [0.0, 1.0, 0.0],
                radius: 4.0,
            },
        );
    }
    cut_to(&mut doc, json!({"body": "F2.b0", "face": across}));
    let levels = last_levels(&doc);
    assert!(levels[0].is_some_and(|l| near(l, -22.0)), "{levels:?}");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "edit_local_section": {"index": 0,
                                      "depth_from": {"view": 2, "pick": {"body": "F2.b0", "face": along}}}}),
    );
    assert!(error.contains("runs toward the eye"), "{error}");
}

#[test]
fn a_depth_pick_that_gives_no_depth_is_refused_in_words() {
    let (mut doc, names) = stepped();
    let add = |pick: Value, on: u64| {
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "add_local_section": {"boundary": [[90, 115], [110, 115], [110, 125], [90, 125]],
                                     "depth": 5, "depth_from": {"view": on, "pick": pick}}})
    };
    // An edge running toward the eye, picked whole.
    let error = refused(&mut doc, add(edge(&names[1]), 2));
    assert!(error.contains("runs toward the eye"), "{error}");
    // On the local section's own view.
    let error = refused(&mut doc, add(edge(&names[0]), 1));
    assert!(error.contains("another view"), "{error}");
    // On a view that is not there.
    let error = refused(&mut doc, add(edge(&names[0]), 9));
    assert!(error.contains("no such view"), "{error}");
    // An edge the body does not have.
    let error = refused(&mut doc, add(edge(&names[0].replace("F2:", "F9:")), 2));
    assert!(error.contains("not on its body"), "{error}");
    // A click where nothing is.
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "add_local_section": {"boundary": [[90, 115], [110, 115], [110, 125], [90, 125]],
                                     "depth": 5, "depth_from": {"view": 2, "at": [5, 5]}}}),
    );
    assert!(error.contains("nothing to pick"), "{error}");
    assert!(
        view(&doc, 1)["local_sections"]
            .as_array()
            .is_none_or(Vec::is_empty)
    );
}

#[test]
fn a_lost_depth_pick_is_said_on_the_view_which_cuts_at_its_depth_value() {
    let (mut doc, names) = stepped();
    cut_to(&mut doc, edge(&names[0]));
    assert!(view(&doc, 1)["warnings"].is_null());

    // Saved and opened again: the reference kept, cut through it.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let stored = &file["drawings"][0]["sheets"][0]["views"][0]["local_sections"][0];
    assert_eq!(stored["depth_from"]["view"], 2, "{stored}");
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);

    // The side view deleted: the view says so and cuts at its depth value.
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_view", "drawing": "D1", "view": 2}),
    );
    let warnings = view(&doc, 1)["warnings"].to_string();
    assert!(
        warnings.contains("it cuts at its depth value"),
        "{warnings}"
    );
    assert_eq!(last_levels(&doc), vec![None]);
    assert!(hatched(&doc));
}

#[test]
fn a_finished_boundary_is_drawn_again_in_place_keeping_its_depth() {
    let (mut doc, names) = stepped();
    cut_to(&mut doc, edge(&names[0]));
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "edit_local_section": {"index": 0, "boundary": [[85, 112], [105, 112], [95, 126]],
                                      "shape": "spline"}}),
    );
    let local = &view(&doc, 1)["local_sections"][0];
    assert_eq!(local["shape"], "spline", "{local}");
    assert_eq!(
        local["boundary"].as_array().map(Vec::len),
        Some(3),
        "{local}"
    );
    assert_eq!(local["depth"], 5.0);
    assert_eq!(local["depth_from"]["view"], 2, "{local}");
    // Its corners run straight now, the reference kept.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "edit_local_section": {"index": 0, "shape": "straight"}}),
    );
    let local = &view(&doc, 1)["local_sections"][0];
    assert!(local["shape"].is_null(), "{local}");
    assert_eq!(local["depth_from"]["view"], 2, "{local}");
    // A boundary that crosses itself is refused; one past the index too.
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "edit_local_section": {"index": 0,
                                      "boundary": [[90, 115], [110, 125], [110, 115], [90, 125]],
                                      "shape": "straight"}}),
    );
    assert!(error.contains("crosses itself"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "edit_local_section": {"index": 3, "depth": 4}}),
    );
    assert!(error.contains("no such local section"), "{error}");
}
