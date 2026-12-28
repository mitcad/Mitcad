// SPDX-License-Identifier: MIT
//! Setback Corners as commands take them (mitcad#4000, follow-up of
//! mitcad#3952), with the mock kernel, whose refusals of a listed setback
//! are placed at its vertex as the geometry's are: a setback shorter than
//! the roundings' reach, longer than the corner's edges, a pair that
//! leaves none of an edge between them, a vertex where no corner is set
//! back. Each refuses the creation and the edit of a Fillet or Chamfer
//! with the document unchanged, the refusal's places naming the vertex.
//! The preview of a fillet on each of two bodies (mitcad#3829) reports the
//! corners of both, each with its body, so that a row on the second body
//! starts at its corner's worked-out distance; that row goes to the kernel
//! as the distance it works out. The geometry's refusals are
//! `cli.fillet_setback_refusals`.

use serde_json::{Value, json};

use mitcad_model::notice::{FeatureError, NoticePlace};
use mitcad_model::test_support::{Block, block, corner, side, top_edge};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus, VertexName};
use mitcad_model_api::DocumentApi;

/// The rectangle's region of the block's sketches.
const REGION: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn run(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

/// The report of a preview of `command`.
fn preview(doc: &mut Document<MockKernel>, command: Value) -> Value {
    serde_json::from_str(&doc.preview(&command.to_string()).unwrap()).unwrap()
}

/// The corners a preview reports: body, vertex and distance each.
fn corners(report: &Value) -> Vec<(String, String, f64)> {
    report["setback_corners"]
        .as_array()
        .unwrap_or_else(|| panic!("no setback corners: {report}"))
        .iter()
        .map(|c| {
            (
                c["body"].as_str().expect("a body").to_owned(),
                c["vertex"].as_str().expect("a vertex").to_owned(),
                c["distance"].as_f64().expect("a distance"),
            )
        })
        .collect()
}

/// Whether a refusal's places name `vertex` (its faces in any order).
fn placed_at(error: &str, vertex: &str) -> bool {
    let vertex: VertexName = vertex.parse().expect("a vertex name");
    FeatureError::from_text(error).places.iter().any(|p| {
        matches!(p, NoticePlace::Vertex { .. })
            && p.name().and_then(|n| n.parse::<VertexName>().ok()) == Some(vertex.clone())
    })
}

/// The three edges of the block's corner at the end of its first two
/// sides: one corner set back.
fn corner_edges(b: &Block) -> Vec<String> {
    vec![
        corner(b.extrude, 1, 1).to_string(),
        top_edge(b.extrude, 1, &b.region, 0).to_string(),
        top_edge(b.extrude, 1, &b.region, 1).to_string(),
    ]
}

/// A 2 mm fillet with setback corners of the edges or faces in `set`
/// (`{"edges": …}` or `{"faces": …}`) of `body`, `setbacks` listed.
fn fillet(body: &str, set: Value, setbacks: Value) -> Value {
    let mut set = set;
    set["size"] = json!({"type": "constant", "radius": 2.0});
    json!({"type": "fillet", "body": body, "sets": [set],
           "rolling_ball_corners": false, "setbacks": setbacks})
}

/// A 1 mm chamfer with blend corners of `edges`, `setbacks` listed.
fn chamfer(body: &str, edges: &[String], setbacks: Value) -> Value {
    json!({"type": "chamfer", "body": body,
           "sets": [{"edges": edges, "size": {"type": "equal_distance", "distance": 1.0}}],
           "corner": "blend", "setbacks": setbacks})
}

/// Asserts that `command` (an add_feature or edit_feature) is refused
/// with `words` placed at `vertices`, the document as it was: the same
/// file, no undo step, no feature added, every feature as it computed.
fn refused(doc: &mut Document<MockKernel>, command: Value, words: &str, vertices: &[&str]) {
    let saved = doc.to_json();
    let depth = doc.undo_depth();
    let features = doc.features().count();
    let statuses = all_statuses(doc);
    let error = run(doc, command.clone()).unwrap_err();
    assert!(error.contains(words), "{command}: {error}");
    for vertex in vertices {
        assert!(placed_at(&error, vertex), "{command}: {vertex} in {error}");
    }
    assert_eq!(doc.to_json(), saved, "{command}");
    assert_eq!(doc.undo_depth(), depth, "{command}");
    assert_eq!(doc.features().count(), features, "{command}");
    assert_eq!(all_statuses(doc), statuses, "{command}");
}

/// Every feature's status, in timeline order.
fn all_statuses(doc: &Document<MockKernel>) -> Vec<Option<FeatureStatus>> {
    doc.features().map(|f| doc.status(f.uid).cloned()).collect()
}

fn add(def: &Value) -> Value {
    json!({"cmd": "add_feature", "def": def})
}

fn edit(uid: &str, def: &Value) -> Value {
    json!({"cmd": "edit_feature", "uid": uid, "def": def})
}

#[test]
fn geometry_refusals_change_nothing_on_creation_and_edit() {
    let mut b = block();
    let body = b.body.to_string();
    let edges = json!({"edges": corner_edges(&b)});
    // The corner and its worked-out setback: 1.5 times the 2 mm radius.
    let report = preview(
        &mut b.doc,
        json!({"cmd": "add_feature", "def": fillet(&body, edges.clone(), json!([]))}),
    );
    let found = corners(&report);
    assert_eq!(found.len(), 1, "{report}");
    let (on, vertex, automatic) = found[0].clone();
    assert_eq!(on, body);
    assert!((automatic - 3.0).abs() < 1e-6, "{automatic}");
    // Shorter than the roundings reach (the 2 mm radius), longer than the
    // block's 20 mm edge, at a vertex where no corner is set back.
    let other = vertex.replace(":end(", ":start(");
    let cases = [
        (&vertex, 1.5, "too small"),
        (&vertex, 20.0, "shorter than the setback"),
        (&other, 4.0, "no corner is set back"),
    ];
    let listing = |listed: &String, distance: f64| {
        fillet(
            &body,
            edges.clone(),
            json!([{"vertex": listed, "distance": distance}]),
        )
    };
    // A new fillet: refused, the block as it was.
    let history = b.history(b.body);
    for (listed, distance, words) in cases {
        let def = listing(listed, distance);
        refused(&mut b.doc, add(&def), words, &[listed.as_str()]);
        assert_eq!(b.history(b.body), history);
    }
    // An edit of the fillet: refused, the fillet as it was.
    let reply = run(&mut b.doc, add(&fillet(&body, edges.clone(), json!([])))).unwrap();
    let uid = reply["uid"].as_str().expect("uid").to_owned();
    let history = b.history(b.body);
    for (listed, distance, words) in cases {
        let def = listing(listed, distance);
        refused(&mut b.doc, edit(&uid, &def), words, &[listed.as_str()]);
        assert_eq!(b.history(b.body), history);
        assert_eq!(b.doc.status(uid.parse().unwrap()), Some(&FeatureStatus::Ok));
    }

    // At the roundings' reach and just inside the edge: built.
    for distance in [2.0, 19.0] {
        let def = fillet(
            &body,
            edges.clone(),
            json!([{"vertex": vertex, "distance": distance}]),
        );
        run(
            &mut b.doc,
            json!({"cmd": "edit_feature", "uid": uid, "def": def}),
        )
        .unwrap();
        assert_eq!(b.doc.status(uid.parse().unwrap()), Some(&FeatureStatus::Ok));
        assert!(
            b.history(b.body)
                .contains(&format!(",setbacks {vertex}={distance})")),
            "{}",
            b.history(b.body)
        );
    }
}

#[test]
fn a_chamfer_blend_corner_refused_changes_nothing() {
    let mut b = block();
    let body = b.body.to_string();
    let edges = corner_edges(&b);
    let report = preview(
        &mut b.doc,
        json!({"cmd": "add_feature", "def": chamfer(&body, &edges, json!([]))}),
    );
    let (_, vertex, automatic) = corners(&report)[0].clone();
    // Twice the 1 mm bevel.
    assert!((automatic - 2.0).abs() < 1e-6, "{automatic}");
    let cases = [(0.5, "too small"), (25.0, "shorter than the setback")];
    let listing = |distance: f64| {
        chamfer(
            &body,
            &edges,
            json!([{"vertex": vertex, "distance": distance}]),
        )
    };
    for (distance, words) in cases {
        refused(
            &mut b.doc,
            add(&listing(distance)),
            words,
            &[vertex.as_str()],
        );
    }
    let reply = run(&mut b.doc, add(&chamfer(&body, &edges, json!([])))).unwrap();
    let uid = reply["uid"].as_str().expect("uid").to_owned();
    for (distance, words) in cases {
        refused(
            &mut b.doc,
            edit(&uid, &listing(distance)),
            words,
            &[vertex.as_str()],
        );
    }
}

#[test]
fn setbacks_at_an_edges_two_ends_refused_change_nothing() {
    let mut b = block();
    let body = b.body.to_string();
    // Every edge of the four sides: the block's eight corners.
    let sides =
        json!({"faces": (0..4).map(|i| side(b.extrude, 1, i).to_string()).collect::<Vec<_>>()});
    let report = preview(
        &mut b.doc,
        json!({"cmd": "add_feature", "def": fillet(&body, sides.clone(), json!([]))}),
    );
    let found = corners(&report);
    assert_eq!(found.len(), 8, "{report}");
    // Two corners at the ends of one edge: two faces in common.
    let faces = |v: &str| v.parse::<VertexName>().unwrap().faces().to_vec();
    let (a, c) = found
        .iter()
        .enumerate()
        .flat_map(|(i, x)| found[..i].iter().map(move |y| (x.1.clone(), y.1.clone())))
        .find(|(x, y)| {
            let (fx, fy) = (faces(x), faces(y));
            fx.iter().filter(|f| fy.contains(f)).count() >= 2
        })
        .expect("two corners of one edge");
    // 12 and 10 mm at the ends of a 20 mm edge leave none of it: a new
    // fillet and an edit refused.
    let def = fillet(
        &body,
        sides.clone(),
        json!([{"vertex": a, "distance": 12.0}, {"vertex": c, "distance": 10.0}]),
    );
    let words = "leave none of it between them";
    refused(&mut b.doc, add(&def), words, &[a.as_str(), c.as_str()]);
    let reply = run(&mut b.doc, add(&fillet(&body, sides.clone(), json!([])))).unwrap();
    let uid = reply["uid"].as_str().expect("uid").to_owned();
    refused(
        &mut b.doc,
        edit(&uid, &def),
        words,
        &[a.as_str(), c.as_str()],
    );
    // 12 and 7 mm leave 1 mm: built.
    let def = fillet(
        &body,
        sides,
        json!([{"vertex": a, "distance": 12.0}, {"vertex": c, "distance": 7.0}]),
    );
    run(
        &mut b.doc,
        json!({"cmd": "edit_feature", "uid": uid, "def": def}),
    )
    .unwrap();
    assert_eq!(b.doc.status(uid.parse().unwrap()), Some(&FeatureStatus::Ok));
}

#[test]
fn a_second_bodys_corners_start_at_their_worked_out_setback() {
    let mut b = block();
    let first = b.body.to_string();
    // A second block beside the first, a body of its own.
    let sketch = run(&mut b.doc, json!({"cmd": "sketch.create"})).unwrap()["uid"]
        .as_str()
        .expect("a sketch")
        .to_owned();
    run(
        &mut b.doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [100, 0],
               "width": 60, "height": 40}),
    )
    .unwrap();
    let extrude = run(
        &mut b.doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": sketch, "region": REGION}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}),
    )
    .unwrap()["uid"]
        .as_str()
        .expect("an extrusion")
        .to_owned();
    let second = format!("{extrude}.b0");
    let sides = |feature: &str| {
        json!({"faces": (0..4)
            .map(|i| side(feature.parse().unwrap(), 1, i).to_string())
            .collect::<Vec<_>>()})
    };
    let one = fillet(&first, sides(&b.extrude.to_string()), json!([]));
    let two = fillet(&second, sides(&extrude), json!([]));

    // The panel's preview of a fillet on each body: the corners of both,
    // each with its body and its worked-out 3 mm.
    let batch = |two: &Value| json!({"cmd": "add_feature", "def": one, "more": [two]});
    let report = preview(&mut b.doc, batch(&two));
    assert_eq!(report["status"], json!("ok"), "{report}");
    let found = corners(&report);
    assert_eq!(found.len(), 16, "{report}");
    for body in [&first, &second] {
        assert_eq!(
            found.iter().filter(|(on, _, _)| on == body).count(),
            8,
            "{body}: {report}"
        );
    }
    assert!(
        found.iter().all(|(_, _, d)| (d - 3.0).abs() < 1e-6),
        "{report}"
    );
    let (_, vertex, automatic) = found
        .iter()
        .find(|(on, _, _)| *on == second)
        .cloned()
        .expect("a corner of the second body");

    // A row on the second body at that distance: the same preview, and
    // the kernel gets the distance it works out there.
    let listed = fillet(
        &second,
        sides(&extrude),
        json!([{"vertex": vertex, "distance": automatic}]),
    );
    let again = preview(&mut b.doc, batch(&listed));
    assert_eq!(again["status"], json!("ok"), "{again}");
    // Equal, not near: the row's distance is not looked at, the corners are
    // worked out again by the same computation.
    assert_eq!(corners(&again), found);
    run(&mut b.doc, json!({"cmd": "add_feature", "def": one})).unwrap();
    let added = run(&mut b.doc, json!({"cmd": "add_feature", "def": listed})).unwrap();
    let uid = added["uid"].as_str().expect("uid");
    assert_eq!(b.doc.status(uid.parse().unwrap()), Some(&FeatureStatus::Ok));
    let history = b.history(second.parse().unwrap());
    assert!(
        history.contains(&format!(",setbacks {vertex}=3)")),
        "{history}"
    );
}
