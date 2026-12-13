// SPDX-License-Identifier: MIT
//! A thread's lines as the Dimension tool's pick (mitcad#4573) on the mock
//! kernel. A view draws a thread by ISO 6410, its roots thin; Auto on a
//! root line (seen from the side) or on the root's three-quarter circle
//! (seen end on) picks the thread: a diameter of its major diameter,
//! written as its designation without Ø (`M10x1.5`, a bore's `M40x3`).
//! Auto on the threaded face itself gives the same; the Diameter type and
//! a face without a thread keep the face's own `Ø`. A new size changes the
//! text and the value; a removed thread leaves the dimension broken.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::{CurveGeometry, SurfaceGeometry};
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::{Axis, Cylinder, Kernel};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
/// The block's side that stands for a shaft of 10 along x, about the axis
/// at y 30, z 52, from x 0 to 40.
const SHAFT: &str = "F2:side(c1[c4,c2])";
/// The block's side that stands for a bore of 36 along x, about the axis
/// at y 30, z 24, from x 0 to 50.
const BORE: &str = "F2:side(c3[c2,c4])";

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

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

fn annotation(doc: &Document<MockKernel>, id: &Value) -> Value {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == *id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// The items of the view's lines (its one view's) drawn with `pen`.
fn view_items(doc: &Document<MockKernel>, pen: &str) -> Vec<Value> {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["class"] == "view")
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .filter(|i| i["pen"] == pen)
        .collect()
}

/// The middles of the thin straight lines the view draws (sheet mm): the
/// threads' roots seen from the side.
fn thin_line_middles(doc: &Document<MockKernel>) -> Vec<[f64; 2]> {
    view_items(doc, "thin")
        .iter()
        .filter_map(|i| {
            let line = i.get("line")?;
            let (a, b) = (point(&line[0]), point(&line[1]));
            Some([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0])
        })
        .collect()
}

/// The thread on the shaft: Thread3 (F3), cosmetic.
fn shaft_thread(designation: &str, class: &str) -> Value {
    json!({"type": "thread", "faces": [{"body": "F2.b0", "face": SHAFT}],
           "thread": {"designation": designation, "class": class}})
}

/// A 100 x 60 x 60 block (F2.b0) whose side `SHAFT` stands for a shaft of
/// 10 (its round face seen from the side by its end circles at x 0 and 40)
/// and its side `BORE` for a bore of 36 (internal), with `thread` (none:
/// the faces plain) made after it (F3). The kernel draws the shaft's and
/// the bore's outlines along x (and, `end_circle`, the shaft's circle at
/// x 40), so that the view draws their threads by convention. A drawing on
/// A3 with one base view at 1:1 looking `direction`.
fn turned(thread: Option<Value>, end_circle: bool, direction: &str) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 100, "height": 60},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 60}, "operation": "new_body"}},
        ]),
    );
    doc.kernel().lists_geometry.set(true);
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    let find = |with: &[&str]| {
        names
            .iter()
            .find(|n| with.iter().all(|w| n.contains(w)))
            .cloned()
            .unwrap_or_else(|| panic!("no edge of {with:?}: {names:?}"))
    };
    let circle = |x: f64| {
        let rim = [x, 30.0, 57.0];
        CurveGeometry::Circle {
            center: [x, 30.0, 52.0],
            normal: [1.0, 0.0, 0.0],
            radius: 5.0,
            start: rim,
            end: rim,
        }
    };
    {
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        curves.insert(find(&[SHAFT, ":start("]), circle(0.0));
        curves.insert(find(&[SHAFT, ":end("]), circle(40.0));
    }
    {
        let mut surfaces = doc.kernel().surfaces.borrow_mut();
        surfaces.insert(
            SHAFT.to_owned(),
            SurfaceGeometry::Cylinder {
                origin: [0.0, 30.0, 52.0],
                axis: [1.0, 0.0, 0.0],
                radius: 5.0,
            },
        );
        surfaces.insert(
            BORE.to_owned(),
            SurfaceGeometry::Cylinder {
                origin: [0.0, 30.0, 24.0],
                axis: [1.0, 0.0, 0.0],
                radius: 18.0,
            },
        );
    }
    {
        let mut cylinders = doc.kernel().face_cylinders.borrow_mut();
        cylinders.insert(
            SHAFT.to_owned(),
            Cylinder {
                axis: Axis {
                    origin: [0.0, 30.0, 52.0],
                    direction: [1.0, 0.0, 0.0],
                },
                radius: 5.0,
                length: 40.0,
                internal: false,
            },
        );
        cylinders.insert(
            BORE.to_owned(),
            Cylinder {
                axis: Axis {
                    origin: [0.0, 30.0, 24.0],
                    direction: [1.0, 0.0, 0.0],
                },
                radius: 18.0,
                length: 50.0,
                internal: true,
            },
        );
    }
    {
        // The outlines the kernel's projection gives, along x: the
        // shaft's at z 47 and 57, the bore's at z 6 and 42; the threads'
        // lines clear of the block's edges.
        let mut drawn = doc.kernel().drawn_curves.borrow_mut();
        for (z, to) in [(57.0, 40.0), (47.0, 40.0), (42.0, 50.0), (6.0, 50.0)] {
            drawn.push(vec![[0.0, 30.0, z], [to, 30.0, z]]);
        }
        if end_circle {
            drawn.push(
                (0..=48)
                    .map(|i| {
                        let a = std::f64::consts::TAU * f64::from(i) / 48.0;
                        [40.0, 30.0 + 5.0 * a.cos(), 52.0 + 5.0 * a.sin()]
                    })
                    .collect(),
            );
        }
    }
    if let Some(thread) = thread {
        command(&mut doc, json!({"cmd": "add_feature", "def": thread}));
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": direction,
               "at": [200, 150], "scale": "1:1"}),
    );
    doc
}

/// An annotation of a type (`dimension`: the picks choose it) with these
/// picks (model topology or sheet points) on the view, its text at `at`;
/// its entry, not broken.
fn added(doc: &mut Document<MockKernel>, kind: &str, picks: Value, at: [f64; 2]) -> Value {
    let added = command(
        doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": kind,
               "picks": picks, "at": at}),
    );
    let entry = annotation(doc, &added["annotation"]);
    assert_eq!(entry["broken"], false, "{entry}");
    entry
}

/// A diameter of `major` written as `designation`, picked on the thread
/// on `face`.
fn assert_thread(entry: &Value, designation: &str, major: f64, face: &str) {
    assert_eq!(entry["type"], "diameter", "{entry}");
    assert_eq!(entry["label"], designation, "{entry}");
    assert_eq!(entry["measured"], designation, "{entry}");
    assert!(near(entry["value"].as_f64().unwrap(), major), "{entry}");
    let picks = entry["picks"].as_array().unwrap();
    assert_eq!(picks.len(), 1, "{entry}");
    assert_eq!(picks[0]["face"], face, "{entry}");
    assert_eq!(picks[0]["drawn"], json!({"kind": "thread"}), "{entry}");
}

fn face(name: &str) -> Value {
    json!({"body": "F2.b0", "face": name})
}

#[test]
fn auto_on_a_threads_root_line_seen_from_the_side_writes_its_designation() {
    let mut doc = turned(Some(shaft_thread("M10x1.5", "6g")), false, "front");
    // The view draws the shaft's thread: its two roots thin.
    let roots = thin_line_middles(&doc);
    assert_eq!(roots.len(), 2, "{:?}", view_items(&doc, "thin"));
    let top = roots
        .iter()
        .copied()
        .max_by(|a, b| a[1].total_cmp(&b[1]))
        .unwrap();
    // A click there picks the thread, named by its designation.
    let picked = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 1, "at": top}),
    );
    assert_eq!(picked["thread"], "M10x1.5", "{picked}");
    assert_eq!(
        picked["pick"]["drawn"],
        json!({"kind": "thread"}),
        "{picked}"
    );
    assert_eq!(picked["alone"], true, "{picked}");
    // Auto there: the thread's diameter, its major one, written as the
    // thread table writes it, without Ø.
    let entry = added(&mut doc, "dimension", json!([top]), [top[0], top[1] + 20.0]);
    assert_thread(&entry, "M10x1.5", 10.0, SHAFT);

    // A new size: its words and its value follow.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F3", "def": shaft_thread("M8x1.25", "6g")}),
    );
    let entry = annotation(&doc, &entry["id"]);
    assert_eq!(entry["broken"], false, "{entry}");
    assert_thread(&entry, "M8x1.25", 8.0, SHAFT);

    // The thread removed: the dimension is broken, saying so.
    command(&mut doc, json!({"cmd": "delete_feature", "uid": "F3"}));
    let entry = annotation(&doc, &entry["id"]);
    assert_eq!(entry["broken"], true, "{entry}");
    assert!(
        entry["error"].as_str().unwrap().contains("thread"),
        "{entry}"
    );
}

#[test]
fn auto_on_a_bores_root_line_writes_its_designation_across_its_major_diameter() {
    // The reported case: a cosmetic M40x3 in a bore of 36. The bore's
    // roots (the thread's major diameter) are thin lines 2 mm outside
    // its own lines.
    let thread = json!({"type": "thread", "faces": [{"body": "F2.b0", "face": BORE}],
                        "thread": {"designation": "M40x3", "class": "6H"}});
    let mut doc = turned(Some(thread), false, "front");
    let roots = thin_line_middles(&doc);
    assert_eq!(roots.len(), 2, "{:?}", view_items(&doc, "thin"));
    let low = roots
        .iter()
        .copied()
        .min_by(|a, b| a[1].total_cmp(&b[1]))
        .unwrap();
    let entry = added(&mut doc, "dimension", json!([low]), [low[0] - 30.0, low[1]]);
    assert_thread(&entry, "M40x3", 40.0, BORE);
    // Its own texts as on any dimension: M40 in place of the value, or a
    // tolerance class after it.
    let id = entry["id"].clone();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "format": {"after": "-6H"}}),
    );
    let label = annotation(&doc, &id)["label"].as_str().unwrap().to_owned();
    assert!(
        label.starts_with("M40x3") && label.ends_with("-6H"),
        "{label}"
    );
}

#[test]
fn auto_on_a_threads_root_circle_seen_end_on_writes_its_designation() {
    let mut doc = turned(Some(shaft_thread("M10x1.5", "6g")), true, "right");
    // The root's three-quarter circle, thin.
    let arcs: Vec<Value> = view_items(&doc, "thin")
        .into_iter()
        .filter_map(|i| i.get("arc").cloned())
        .collect();
    assert_eq!(arcs.len(), 1, "{:?}", view_items(&doc, "thin"));
    let arc = &arcs[0];
    let center = point(&arc["center"]);
    let radius = arc["radius"].as_f64().unwrap();
    let middle = (arc["start"].as_f64().unwrap() + arc["end"].as_f64().unwrap()) / 2.0;
    let on = [
        center[0] + radius * middle.cos(),
        center[1] + radius * middle.sin(),
    ];
    let entry = added(
        &mut doc,
        "dimension",
        json!([on]),
        [center[0] + 30.0, center[1] + 30.0],
    );
    assert_thread(&entry, "M10x1.5", 10.0, SHAFT);
}

#[test]
fn auto_on_a_threaded_face_is_the_threads_and_the_diameter_type_keeps_its_own() {
    let mut doc = turned(Some(shaft_thread("M10x1.5", "6g")), false, "front");
    let at = [150.0, 220.0];
    // The shaft's round face itself, picked whole: the thread's.
    let entry = added(&mut doc, "dimension", json!([face(SHAFT)]), at);
    assert_thread(&entry, "M10x1.5", 10.0, SHAFT);
    // The Diameter type measures the face as it is picked: Ø10.
    let entry = added(&mut doc, "diameter", json!([face(SHAFT)]), at);
    assert_eq!(entry["label"], "Ø10", "{entry}");
    assert!(entry["picks"][0].get("drawn").is_none(), "{entry}");
    // A thread's lines are measured by a diameter alone.
    let refused = doc
        .command(
            &json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                    "type": "radius", "at": at,
                    "picks": [{"body": "F2.b0", "face": SHAFT, "drawn": {"kind": "thread"}}]})
            .to_string(),
        )
        .expect_err("a radius of a thread's lines");
    assert!(refused.to_string().contains("thread"), "{refused}");

    // Without a thread the face's diameter, Ø10, as before.
    let mut doc = turned(None, false, "front");
    let entry = added(&mut doc, "dimension", json!([face(SHAFT)]), at);
    assert_eq!(entry["type"], "diameter", "{entry}");
    assert_eq!(entry["label"], "Ø10", "{entry}");
    assert!(entry["picks"][0].get("drawn").is_none(), "{entry}");
    assert!(
        thin_line_middles(&doc).is_empty(),
        "no roots without a thread"
    );
}
