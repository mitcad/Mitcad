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
pub(crate) const SHAFT: &str = "F2:side(c1[c4,c2])";
/// The block's side that stands for a bore of 36 along x, about the axis
/// at y 30, z 24, from x 0 to 50.
pub(crate) const BORE: &str = "F2:side(c3[c2,c4])";

pub(crate) fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

pub(crate) fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

pub(crate) fn annotation(doc: &Document<MockKernel>, id: &Value) -> Value {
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

pub(crate) fn near(a: f64, b: f64) -> bool {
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
/// and its side `BORE` for a bore of 36 (internal; its end circles at x 0
/// and 50), with `thread` (none: the faces plain) made after it (F3). The
/// kernel draws the shaft's and
/// the bore's outlines along x (and, `end_circle`, the shaft's circle at
/// x 40), so that the view draws their threads by convention. A drawing on
/// A3 with one base view at 1:1 looking `direction`.
fn turned(thread: Option<Value>, end_circle: bool, direction: &str) -> Document<MockKernel> {
    turned_with(thread, end_circle, direction, false)
}

/// [`turned`], the bore's outlines hidden when `hidden_bore` (lines the
/// kernel gives only when the view shows hidden edges).
pub(crate) fn turned_with(
    thread: Option<Value>,
    end_circle: bool,
    direction: &str,
    hidden_bore: bool,
) -> Document<MockKernel> {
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
    let circle = |x: f64, z: f64, radius: f64| {
        let rim = [x, 30.0, z + radius];
        CurveGeometry::Circle {
            center: [x, 30.0, z],
            normal: [1.0, 0.0, 0.0],
            radius,
            start: rim,
            end: rim,
        }
    };
    {
        // The round faces' end circles: where the shaft and the bore run
        // along their axes (a Diameter picked on a round face seen from
        // the side measures between them; mitcad#4716: the bore had none).
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        curves.insert(find(&[SHAFT, ":start("]), circle(0.0, 52.0, 5.0));
        curves.insert(find(&[SHAFT, ":end("]), circle(40.0, 52.0, 5.0));
        curves.insert(find(&[BORE, ":start("]), circle(0.0, 24.0, 18.0));
        curves.insert(find(&[BORE, ":end("]), circle(50.0, 24.0, 18.0));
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
        let mut hidden = doc.kernel().hidden_curves.borrow_mut();
        for (z, to, bore) in [
            (57.0, 40.0, false),
            (47.0, 40.0, false),
            (42.0, 50.0, true),
            (6.0, 50.0, true),
        ] {
            if bore && hidden_bore {
                hidden.push(vec![[0.0, 30.0, z], [to, 30.0, z]]);
            } else {
                drawn.push(vec![[0.0, 30.0, z], [to, 30.0, z]]);
            }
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
pub(crate) fn added(
    doc: &mut Document<MockKernel>,
    kind: &str,
    picks: Value,
    at: [f64; 2],
) -> Value {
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
pub(crate) fn assert_thread(entry: &Value, designation: &str, major: f64, face: &str) {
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

/// A custom thread of `major` and `pitch` on the bore (mitcad#4628): its
/// designation `<major>x<pitch>`, its minor diameter D − 5H/4.
fn custom_bore_thread(major: f64, pitch: f64) -> Value {
    json!({"type": "thread", "faces": [{"body": "F2.b0", "face": BORE}],
           "thread": {"standard": "custom"}, "custom": {"major": major, "pitch": pitch}})
}

/// The bore's M40x3 (minor diameter 36.752, its crests 0.376 off the
/// bore's wall of 36).
fn m40x3_bore_thread() -> Value {
    json!({"type": "thread", "faces": [{"body": "F2.b0", "face": BORE}],
           "thread": {"designation": "M40x3", "class": "6H"}})
}

/// The warnings of the view `id` (none: empty).
fn view_warnings(doc: &Document<MockKernel>, id: u64) -> Vec<String> {
    sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .and_then(|v| v["warnings"].as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|w| w.as_str().map(str::to_owned))
        .collect()
}

/// The sheet's warnings about threads not drawn.
fn sheet_thread_warnings(doc: &Document<MockKernel>) -> Vec<String> {
    sheet(doc)["warnings"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|w| w.as_str())
        .filter(|w| w.contains("not drawn"))
        .map(str::to_owned)
        .collect()
}

/// The warning for the M40x3 on the bore of 36.
const M40X3_ON_36: &str =
    "thread M40x3 not drawn: the hole's Ø36 does not match the thread's minor diameter Ø36.75";

#[test]
fn auto_on_a_bores_root_line_writes_its_designation_across_its_major_diameter() {
    // The reported case (mitcad#4628, cloud report 1832): a custom thread
    // of 40 x 3.7 (minor diameter 35.995) in a bore of 36. The bore's
    // roots (the thread's major diameter) are thin lines 2 mm outside its
    // own lines.
    let mut doc = turned(Some(custom_bore_thread(40.0, 3.7)), false, "front");
    let roots = thin_line_middles(&doc);
    assert_eq!(roots.len(), 2, "{:?}", view_items(&doc, "thin"));
    assert!(
        view_warnings(&doc, 1).is_empty(),
        "the bore fits its thread"
    );
    let low = roots
        .iter()
        .copied()
        .min_by(|a, b| a[1].total_cmp(&b[1]))
        .unwrap();
    let high = roots
        .iter()
        .copied()
        .max_by(|a, b| a[1].total_cmp(&b[1]))
        .unwrap();
    // Both roots are the thread's: either picks it, by its designation.
    for at in [low, high] {
        let picked = query(
            &doc,
            json!({"query": "drawing_pick", "drawing": "D1", "view": 1, "at": at}),
        );
        assert_eq!(picked["thread"], "40x3.7", "{picked}");
        assert_eq!(picked["pick"]["face"], BORE, "{picked}");
    }
    let entry = added(&mut doc, "dimension", json!([low]), [low[0] - 30.0, low[1]]);
    assert_thread(&entry, "40x3.7", 40.0, BORE);
    // The bore's own Ø36 beside it, by the Diameter type on its face.
    let bore = added(
        &mut doc,
        "diameter",
        json!([face(BORE)]),
        [low[0] - 60.0, low[1]],
    );
    assert_eq!(bore["label"], "Ø36", "{bore}");
    // Its own texts as on any dimension: M40 in place of the value (the
    // reporter's), which keeps the measurement and the pick; a new size
    // changes the value under it.
    let id = entry["id"].clone();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "format": {"replace": "M40"}}),
    );
    let shown = annotation(&doc, &id);
    assert_eq!(shown["label"], "M40", "{shown}");
    assert_eq!(shown["measured"], "40x3.7", "{shown}");
    assert!(near(shown["value"].as_f64().unwrap(), 40.0), "{shown}");
    // 40.5 x 3.9: its minor diameter 36.278 still fits the bore.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F3", "def": custom_bore_thread(40.5, 3.9)}),
    );
    let shown = annotation(&doc, &id);
    assert_eq!(shown["broken"], false, "{shown}");
    assert_eq!(shown["label"], "M40", "{shown}");
    assert_eq!(shown["measured"], "40.5x3.9", "{shown}");
    assert!(near(shown["value"].as_f64().unwrap(), 40.5), "{shown}");
    assert!(view_warnings(&doc, 1).is_empty());
    // Another on the other root, with a tolerance class after the
    // designation.
    let roots = thin_line_middles(&doc);
    let high = roots
        .iter()
        .copied()
        .max_by(|a, b| a[1].total_cmp(&b[1]))
        .unwrap();
    let other = added(
        &mut doc,
        "dimension",
        json!([high]),
        [high[0] - 30.0, high[1]],
    );
    assert_thread(&other, "40.5x3.9", 40.5, BORE);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": other["id"],
               "format": {"after": "-6H"}}),
    );
    let label = annotation(&doc, &other["id"])["label"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        label.starts_with("40.5x3.9") && label.ends_with("-6H"),
        "{label}"
    );
}

#[test]
fn a_bore_that_does_not_fit_its_thread_says_why_it_is_not_drawn() {
    // mitcad#4628: an M40x3 (crests at 36.752) on the bore of 36: no line
    // of the view lies on its crests or its roots, so the view draws no
    // thread there, and says why, with both diameters; the sheet's
    // warnings too.
    let mut doc = turned(Some(m40x3_bore_thread()), false, "front");
    assert!(thin_line_middles(&doc).is_empty(), "no roots drawn");
    assert_eq!(view_warnings(&doc, 1), [M40X3_ON_36]);
    assert_eq!(
        sheet_thread_warnings(&doc),
        [format!("view 1: {M40X3_ON_36}")]
    );
    // The bore's own lines stay, and a Dimension on them measures them.
    let entry = added(&mut doc, "diameter", json!([face(BORE)]), [120.0, 150.0]);
    assert_eq!(entry["label"], "Ø36", "{entry}");

    // The base view at [200, 150] draws the block's middle (x 50, z 30)
    // there. A detail about the bore's upper line (x 25, z 42) shows it and
    // says so too; one about the block's corner (x 95, z 55), far from the
    // bore, shows none of its lines: no warning of its own.
    let detail = |doc: &mut Document<MockKernel>, center: [f64; 2], at: [f64; 2]| {
        command(
            doc,
            json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": 1,
                   "center": center, "radius": 8, "at": at}),
        )["view"]
            .as_u64()
            .unwrap()
    };
    let on_bore = detail(&mut doc, [175.0, 162.0], [330.0, 60.0]);
    let on_corner = detail(&mut doc, [245.0, 175.0], [330.0, 240.0]);
    assert_eq!(view_warnings(&doc, on_bore), [M40X3_ON_36]);
    assert!(
        view_warnings(&doc, on_corner).is_empty(),
        "{:?}",
        sheet(&doc)
    );
    assert_eq!(view_warnings(&doc, 1), [M40X3_ON_36]);

    // A bore that matches the M40x3's minor diameter: drawn, no warning.
    let mut doc = turned(Some(m40x3_bore_thread()), false, "front");
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F3", "def": custom_bore_thread(40.0, 3.7)}),
    );
    assert_eq!(thin_line_middles(&doc).len(), 2);
    assert!(view_warnings(&doc, 1).is_empty());
    assert!(sheet_thread_warnings(&doc).is_empty());
}

#[test]
fn a_hidden_bore_that_does_not_fit_its_thread_warns_only_where_its_lines_show() {
    // mitcad#4628: the bore's lines hidden by the block. A view without
    // hidden edges draws none of them: nothing shows the misfit, no
    // warning. With hidden edges it draws them dashed, and says why the
    // thread is not drawn over them.
    let mut doc = turned_with(Some(m40x3_bore_thread()), false, "front", true);
    assert!(view_warnings(&doc, 1).is_empty(), "{:?}", sheet(&doc));
    assert!(sheet_thread_warnings(&doc).is_empty());
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "style": {"hidden_lines": true}}),
    );
    assert_eq!(view_warnings(&doc, 1), [M40X3_ON_36]);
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

/// The thin straight lines the view draws (sheet mm), each from its end
/// with the smaller x.
fn thin_lines(doc: &Document<MockKernel>) -> Vec<([f64; 2], [f64; 2])> {
    view_items(doc, "thin")
        .iter()
        .filter_map(|i| {
            let line = i.get("line")?;
            let (a, b) = (point(&line[0]), point(&line[1]));
            Some(if a[0] <= b[0] { (a, b) } else { (b, a) })
        })
        .collect()
}

#[test]
fn a_taper_threads_dimension_measures_its_major_diameter_at_the_gauge_plane() {
    // A cosmetic R 1/8 (ISO 7-1, 28 threads per inch, its gauge diameter
    // 9.728 at its gauge plane 4 mm from its small end) tapering 1:16 on
    // the shaft along x from 0 to 40: the view draws it growing from its
    // small end (which end of the view's lines that is, the test reads from
    // the roots' widths).
    let thread = json!({"type": "thread", "faces": [{"body": "F2.b0", "face": SHAFT}],
                        "thread": {"standard": "iso_taper", "designation": "R 1/8"},
                        "taper": true});
    let mut doc = turned(Some(thread), true, "front");
    let threads = query(&doc, json!({"query": "threads"}));
    let listed = threads
        .as_array()
        .or_else(|| threads["threads"].as_array())
        .and_then(|list| list.first())
        .cloned()
        .unwrap_or_else(|| panic!("no thread listed: {threads}"));
    let pitch = 25.4 / 28.0;
    let depth = 0.640327 * pitch;
    // Where it starts: the gauge diameter less the gauge length's taper.
    let start_major = 9.728 - 4.0 / 16.0;
    assert!(
        near(
            listed["start_major_diameter"].as_f64().unwrap(),
            start_major
        ),
        "{listed}"
    );
    assert!(
        (listed["start_minor_diameter"].as_f64().unwrap() - (start_major - 2.0 * depth)).abs()
            < 1e-4,
        "{listed}"
    );
    assert!(
        near(listed["gauge_length"].as_f64().unwrap(), 4.0),
        "{listed}"
    );
    assert!(
        near(listed["gauge_major_diameter"].as_f64().unwrap(), 9.728),
        "{listed}"
    );

    // Its roots, thin, narrowing towards the small end.
    let roots = thin_lines(&doc);
    assert_eq!(roots.len(), 2, "{:?}", view_items(&doc, "thin"));
    let (upper, lower) = if roots[0].0[1] > roots[1].0[1] {
        (roots[0], roots[1])
    } else {
        (roots[1], roots[0])
    };
    let axis_y = (upper.0[1] + lower.0[1]) / 2.0;
    // Which of the lines' ends is the small one is the view's: the roots'
    // widths at both ends tell.
    let first = upper.0[1] - lower.0[1];
    let second = upper.1[1] - lower.1[1];
    assert!(
        ((first - second).abs() - 40.0 / 16.0).abs() < 1e-4,
        "{upper:?} {lower:?}"
    );
    let (wide_end, small_end) = if first > second {
        (upper.0, upper.1)
    } else {
        (upper.1, upper.0)
    };
    // Auto on its root, near the wide end: the thread's designation, the
    // gauge diameter its value.
    let on = [
        wide_end[0] + 0.25 * (small_end[0] - wide_end[0]),
        wide_end[1] + 0.25 * (small_end[1] - wide_end[1]),
    ];
    // Away from the thread beyond its small end.
    let beyond = (small_end[0] - wide_end[0]).signum();
    let small_end = small_end[0];
    let entry = added(
        &mut doc,
        "dimension",
        json!([on]),
        [small_end + beyond * 20.0, axis_y + 20.0],
    );
    assert_eq!(entry["type"], "diameter", "{entry}");
    assert_eq!(entry["label"], "R 1/8", "{entry}");
    assert!(near(entry["value"].as_f64().unwrap(), 9.728), "{entry}");
    assert_eq!(
        entry["picks"][0]["drawn"],
        json!({"kind": "thread"}),
        "{entry}"
    );

    // Its extension lines run along the axis on the gauge diameter, from
    // the small end out beyond it, where its line lies.
    let id = entry["id"].as_u64().unwrap();
    let group = sheet(&doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("A{id}").as_str())
        .cloned()
        .unwrap_or_else(|| panic!("no group of the dimension"));
    let along: Vec<([f64; 2], [f64; 2])> = group["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| {
            let line = i.get("line")?;
            let (a, b) = (point(&line[0]), point(&line[1]));
            ((a[1] - b[1]).abs() < 1e-9 && (a[0] - b[0]).abs() > 1e-6).then_some((a, b))
        })
        .collect();
    for side in [-1.0, 1.0] {
        let y = axis_y + side * 9.728 / 2.0;
        assert!(
            along.iter().any(|(a, b)| (a[1] - y).abs() < 1e-6
                && (a[0] - small_end) * beyond >= -1e-6
                && (b[0] - small_end) * beyond >= -1e-6),
            "no extension line at {y}: {along:?} in {group}"
        );
    }
}

#[test]
fn two_clicks_on_a_bores_root_lines_give_one_diameter_written_as_its_designation() {
    // mitcad#4683: the custom 40 x 3.7 in the bore of 36 (which fits it).
    // Both of its thin root lines clicked are one pick of the thread: a
    // diameter of its major diameter, two arrows, written 40x3.7.
    let mut doc = turned(Some(custom_bore_thread(40.0, 3.7)), false, "front");
    let roots = thin_line_middles(&doc);
    assert_eq!(roots.len(), 2, "{:?}", view_items(&doc, "thin"));
    let (low, high) = if roots[0][1] < roots[1][1] {
        (roots[0], roots[1])
    } else {
        (roots[1], roots[0])
    };
    assert!(near(high[1] - low[1], 40.0), "{roots:?}");
    let entry = added(
        &mut doc,
        "dimension",
        json!([low, high]),
        [low[0] - 30.0, low[1]],
    );
    assert_thread(&entry, "40x3.7", 40.0, BORE);
}
