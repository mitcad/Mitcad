// SPDX-License-Identifier: MIT
//! Where two edges a view draws cross, as a point a dimension measures
//! from (mitcad#4626, cloud report #1827) on the mock kernel: a block's
//! top with straight edges, circles and arcs drawn on it, seen from the
//! top at 1:1. A press held still lists each crossing within reach for a
//! dimension (`intersection`: the two edges, the point shown with both),
//! of two straight edges, a straight edge and a circle (its two crossings
//! told apart), a straight edge touching a circle, and two circles; not
//! where lines overlap, where an edge is not drawn, nor for a plain click
//! or another annotation. Linear, aligned, ordinate, Auto, baseline and
//! chain dimensions measure to the crossings, follow the edges as they
//! change, keep them through saving and opening and in the export, and are
//! broken in words, never moved to another crossing, when theirs is gone.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The edges drawn on the block's top: their places in `names`.
/// An upright straight edge x = 30.
const UPRIGHT: usize = 0;
/// A straight edge across it, y = 20.
const ACROSS: usize = 1;
/// A circle about (30, 40.25) of radius 8.5: the upright crosses it at
/// y = 31.75 and y = 48.75.
const RIM: usize = 2;
/// A circle about (42, 40.25) of radius 6, crossing the rim.
const SMALL: usize = 3;
/// A straight edge x = 21.5 touching the rim at (21.5, 40.25).
const TANGENT: usize = 4;
/// A straight edge along the across one, y = 20 from x = 50 to 80: where
/// they overlap they meet at no point of their own.
const OVERLAP: usize = 5;
/// An upright x = 70 (y 5 to 30), drawn only above y = 15, and a straight
/// edge y = 10 (x 60 to 90) it crosses where it is not drawn.
const UNDRAWN: usize = 6;
const LOW: usize = 7;
/// The block's other edges: one short line out of the way.
const REST: usize = 8;

const RIM_AT: [f64; 2] = [30.0, 40.25];
const RIM_RADIUS: f64 = 8.5;
const SMALL_AT: [f64; 2] = [42.0, 40.25];
const SMALL_RADIUS: f64 = 6.0;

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

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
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

fn value(entry: &Value) -> f64 {
    entry["value"]
        .as_f64()
        .unwrap_or_else(|| panic!("no value: {entry}"))
}

fn line(start: [f64; 2], end: [f64; 2]) -> CurveGeometry {
    CurveGeometry::Line {
        start: [start[0], start[1], 20.0],
        end: [end[0], end[1], 20.0],
    }
}

fn circle(center: [f64; 2], radius: f64) -> CurveGeometry {
    let start = [center[0] + radius, center[1], 20.0];
    CurveGeometry::Circle {
        center: [center[0], center[1], 20.0],
        normal: [0.0, 0.0, 1.0],
        radius,
        start,
        end: start,
    }
}

/// A polyline of a circle on the top, for the view to draw.
fn circle_points(center: [f64; 2], radius: f64) -> Vec<[f64; 3]> {
    (0..=720)
        .map(|i| {
            let a = std::f64::consts::TAU * f64::from(i) / 720.0;
            [
                center[0] + radius * a.cos(),
                center[1] + radius * a.sin(),
                20.0,
            ]
        })
        .collect()
}

fn on_top(points: &[[f64; 2]]) -> Vec<[f64; 3]> {
    points.iter().map(|p| [p[0], p[1], 20.0]).collect()
}

/// The edges on the top: the upright from y = 5 to `upright_top`, the
/// across one at `across_y`, the rim of `rim_radius`; drawn as the view
/// sees them (the undrawn upright only above y = 15).
fn shape(
    doc: &Document<MockKernel>,
    names: &[String],
    upright_top: f64,
    across_y: f64,
    rim_radius: f64,
) {
    let mut curves = doc.kernel().edge_curves.borrow_mut();
    let mut set = |i: usize, curve: CurveGeometry| {
        curves.insert(names[i].clone(), curve);
    };
    set(UPRIGHT, line([30.0, 5.0], [30.0, upright_top]));
    set(ACROSS, line([10.0, across_y], [60.0, across_y]));
    set(RIM, circle(RIM_AT, rim_radius));
    set(SMALL, circle(SMALL_AT, SMALL_RADIUS));
    set(TANGENT, line([21.5, 30.0], [21.5, 50.0]));
    set(OVERLAP, line([50.0, across_y], [80.0, across_y]));
    set(UNDRAWN, line([70.0, 5.0], [70.0, 30.0]));
    set(LOW, line([60.0, 10.0], [90.0, 10.0]));
    for i in REST..names.len() {
        set(i, line([90.0, 57.0], [96.0, 57.0]));
    }
    *doc.kernel().drawn_curves.borrow_mut() = vec![
        on_top(&[[30.0, 5.0], [30.0, upright_top]]),
        on_top(&[[10.0, across_y], [60.0, across_y]]),
        circle_points(RIM_AT, rim_radius),
        circle_points(SMALL_AT, SMALL_RADIUS),
        on_top(&[[21.5, 30.0], [21.5, 50.0]]),
        on_top(&[[50.0, across_y], [80.0, across_y]]),
        on_top(&[[70.0, 15.0], [70.0, 30.0]]),
        on_top(&[[60.0, 10.0], [90.0, 10.0]]),
    ];
}

/// A 100 x 60 x 20 block (F2.b0) with the edges of [`shape`] on its top; a
/// drawing whose view 1 looks at the top at 1:1.
fn block() -> (Document<MockKernel>, Vec<String>) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 100, "height": 60},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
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
    assert!(names.len() > REST, "{names:?}");
    shape(&doc, &names, 55.0, 20.0, RIM_RADIUS);
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [200, 150], "scale": "1:1"}),
    );
    (doc, names)
}

/// Where a point of the top is on the sheet.
fn sheet_at(doc: &Document<MockKernel>, at: [f64; 2]) -> [f64; 2] {
    let view = sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == 1)
        .cloned()
        .expect("the top view");
    let place = point(&view["place"]);
    [place[0] + at[0], place[1] + at[1]]
}

/// What a press held still at a point of the top lists for an annotation
/// `type` (none: the Dimension tool's Auto).
fn held(doc: &Document<MockKernel>, at: [f64; 2], kind: Option<&str>) -> Value {
    let mut asked = json!({"query": "drawing_pick", "drawing": "D1", "view": 1,
                           "at": sheet_at(doc, at), "choices": true});
    if let Some(kind) = kind {
        asked["type"] = json!(kind);
    }
    query(doc, asked)
}

/// The crossings a held press at a point of the top lists for a `type`.
fn crossings(doc: &Document<MockKernel>, at: [f64; 2], kind: Option<&str>) -> Vec<Value> {
    held(doc, at, kind)["choices"]
        .as_array()
        .map(|c| {
            c.iter()
                .filter(|c| c.get("intersection").is_some())
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// The crossing a held press at a point of the top lists there (within
/// 1e-6 mm), of the edges `a` and `b` (either way round): its answer.
fn crossing_at(
    doc: &Document<MockKernel>,
    names: &[String],
    at: [f64; 2],
    edges: (usize, usize),
) -> Value {
    let on_sheet = sheet_at(doc, at);
    let listed = crossings(doc, at, None);
    listed
        .iter()
        .find(|c| {
            let p = point(&c["at"]);
            let (first, second) = (&c["pick"]["edge"], &c["pick"]["crossing"]["edge"]);
            let (a, b) = (names[edges.0].as_str(), names[edges.1].as_str());
            near(p[0], on_sheet[0])
                && near(p[1], on_sheet[1])
                && ((first == a && second == b) || (first == b && second == a))
        })
        .cloned()
        .unwrap_or_else(|| panic!("no crossing at {at:?}: {listed:?}"))
}

/// A dimension of `picks` of a `type`, along a direction or none; its
/// entry, not broken.
fn dimension(
    doc: &mut Document<MockKernel>,
    kind: &str,
    along: Option<&str>,
    picks: Value,
) -> Value {
    let mut add = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                         "type": kind, "picks": picks});
    if let Some(along) = along {
        add["along"] = json!(along);
    }
    let added = command(doc, add);
    let entry = annotation(doc, &added["annotation"]);
    assert_eq!(entry["broken"], false, "{entry}");
    entry
}

/// Where the upright crosses the rim at `y`, below the rim's centre or
/// above it.
fn rim_crossing(radius: f64, above: bool) -> [f64; 2] {
    let y = (radius * radius - (30.0 - RIM_AT[0]).powi(2)).sqrt();
    [30.0, if above { RIM_AT[1] + y } else { RIM_AT[1] - y }]
}

/// Where the rim and the small circle cross, the lower or the upper.
fn circles_crossing(upper: bool) -> [f64; 2] {
    let d = SMALL_AT[0] - RIM_AT[0];
    let along = (d * d + RIM_RADIUS * RIM_RADIUS - SMALL_RADIUS * SMALL_RADIUS) / (2.0 * d);
    let height = (RIM_RADIUS * RIM_RADIUS - along * along).sqrt();
    [
        RIM_AT[0] + along,
        if upper {
            RIM_AT[1] + height
        } else {
            RIM_AT[1] - height
        },
    ]
}

#[test]
fn a_held_press_lists_the_crossings_of_drawn_edges() {
    let (doc, names) = block();
    // Two straight edges: once.
    let straight = crossing_at(&doc, &names, [30.0, 20.0], (UPRIGHT, ACROSS));
    assert_eq!(straight["seen"], "point", "{straight}");
    assert_eq!(straight["intersection"]["first"], "edge", "{straight}");
    assert_eq!(straight["intersection"]["second"], "edge", "{straight}");
    assert_eq!(straight["intersection"]["one_body"], true, "{straight}");
    assert!(straight["pick"].get("point").is_none(), "{straight}");
    // Shown as the point with both edges under it.
    let items = straight["items"].as_array().unwrap();
    assert!(items.iter().filter(|i| i.get("line").is_some()).count() >= 2);
    let shown = items
        .iter()
        .find_map(|i| i.get("point"))
        .expect("the point shown");
    let at = sheet_at(&doc, [30.0, 20.0]);
    assert!(near(point(shown)[0], at[0]) && near(point(shown)[1], at[1]));

    // A straight edge and a circle: twice, told apart by their sense.
    let lower = crossing_at(
        &doc,
        &names,
        rim_crossing(RIM_RADIUS, false),
        (UPRIGHT, RIM),
    );
    let upper = crossing_at(&doc, &names, rim_crossing(RIM_RADIUS, true), (UPRIGHT, RIM));
    assert_ne!(lower["pick"], upper["pick"]);
    assert_ne!(
        lower["pick"]["crossing"]["sense"],
        upper["pick"]["crossing"]["sense"]
    );
    let kinds = [
        lower["intersection"]["first"].as_str().unwrap(),
        lower["intersection"]["second"].as_str().unwrap(),
    ];
    assert!(
        kinds.contains(&"edge") && kinds.contains(&"circle"),
        "{lower}"
    );
    assert!(
        lower["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i.get("circle").is_some()),
        "{lower}"
    );

    // A straight edge touching a circle: once, a touch.
    let touch = crossing_at(&doc, &names, [21.5, 40.25], (TANGENT, RIM));
    assert_eq!(touch["pick"]["crossing"]["sense"], 0, "{touch}");

    // Two circles: twice.
    let a = crossing_at(&doc, &names, circles_crossing(false), (RIM, SMALL));
    let b = crossing_at(&doc, &names, circles_crossing(true), (RIM, SMALL));
    assert_eq!(a["intersection"]["first"], "circle", "{a}");
    assert_eq!(a["intersection"]["second"], "circle", "{a}");
    assert_ne!(a["pick"], b["pick"]);

    // Where two straight edges overlap: no point of their own.
    assert!(crossings(&doc, [55.0, 20.0], None).is_empty());
    // Where an edge is not drawn: none.
    assert!(crossings(&doc, [70.0, 10.0], None).is_empty());

    // For a linear and an ordinate dimension too; not for a note, an
    // angle, a diameter nor a balloon.
    assert!(!crossings(&doc, [30.0, 20.0], Some("linear")).is_empty());
    assert!(!crossings(&doc, [30.0, 20.0], Some("ordinate")).is_empty());
    for kind in ["note", "angle", "diameter", "balloon"] {
        assert!(
            crossings(&doc, [30.0, 20.0], Some(kind)).is_empty(),
            "{kind}"
        );
    }
    // A plain click or the hover there picks as before: no crossing.
    let click = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 1,
               "at": sheet_at(&doc, [30.0, 20.0])}),
    );
    assert!(click.get("intersection").is_none(), "{click}");
    assert!(click["pick"].get("crossing").is_none(), "{click}");
}

#[test]
fn dimensions_measure_to_crossings_and_follow_the_edges() {
    let (mut doc, names) = block();
    let straight = crossing_at(&doc, &names, [30.0, 20.0], (UPRIGHT, ACROSS))["pick"].clone();
    let lower = crossing_at(
        &doc,
        &names,
        rim_crossing(RIM_RADIUS, false),
        (UPRIGHT, RIM),
    )["pick"]
        .clone();
    let upper =
        crossing_at(&doc, &names, rim_crossing(RIM_RADIUS, true), (UPRIGHT, RIM))["pick"].clone();
    let touch = crossing_at(&doc, &names, [21.5, 40.25], (TANGENT, RIM))["pick"].clone();
    let circles = crossing_at(&doc, &names, circles_crossing(true), (RIM, SMALL))["pick"].clone();
    let corner = json!({"body": "F2.b0", "edge": names[ACROSS], "point": "start"});

    // Linear: from the straight crossing up to the rim's lower crossing.
    let rise = rim_crossing(RIM_RADIUS, false)[1] - 20.0;
    let linear = dimension(
        &mut doc,
        "linear",
        Some("vertical"),
        json!([straight, lower]),
    );
    assert!(near(value(&linear), rise), "{linear}");
    assert!(linear["picks"][1]["crossing"].is_object(), "{linear}");
    // Aligned: from the rim's upper crossing to its touch.
    let top = rim_crossing(RIM_RADIUS, true);
    let aligned = dimension(&mut doc, "linear", Some("aligned"), json!([upper, touch]));
    assert!(
        near(value(&aligned), (top[0] - 21.5).hypot(top[1] - 40.25)),
        "{aligned}"
    );
    // Ordinate: from an edge's end to where the circles cross.
    let ordinate = dimension(
        &mut doc,
        "ordinate",
        Some("horizontal"),
        json!([corner, circles]),
    );
    assert!(
        near(value(&ordinate).abs(), circles_crossing(true)[0] - 10.0),
        "{ordinate}"
    );
    // The Auto of two crossings: a linear dimension of them.
    let auto = dimension(&mut doc, "dimension", None, json!([straight, upper]));
    assert_eq!(auto["type"], "linear", "{auto}");
    let up = top[1] - 20.0;
    assert!(near(value(&auto), up), "{auto}");
    // A baseline and a chain from the straight crossing over the rim's.
    for (series, expected) in [
        ("baseline", [rise, up]),
        ("chain", [rise, top[1] - rim_crossing(RIM_RADIUS, false)[1]]),
    ] {
        let beside = sheet_at(&doc, [5.0, 30.0]);
        let made = command(
            &mut doc,
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
                   "series": series, "along": "vertical", "at": beside,
                   "picks": [straight, lower, upper]}),
        );
        let ids = made["annotations"].as_array().unwrap().clone();
        assert_eq!(ids.len(), 2, "{made}");
        let mut values: Vec<f64> = ids
            .iter()
            .map(|id| {
                let link = annotation(&doc, id);
                assert_eq!(link["broken"], false, "{link}");
                value(&link).abs()
            })
            .collect();
        values.sort_by(f64::total_cmp);
        let mut expected = expected.to_vec();
        expected.sort_by(f64::total_cmp);
        assert!(
            values.iter().zip(&expected).all(|(v, e)| near(*v, *e)),
            "{series}: {values:?}, not {expected:?}"
        );
    }

    // Saved and opened again: the same picks and values.
    let saved = doc.to_json();
    let mut opened = Document::from_json(&saved, doc.kernel().fork().unwrap()).unwrap();
    assert_eq!(opened.to_json(), saved);
    // A design read from its text is not built yet: its bodies are made
    // by the recompute, as on opening (mitcad#4716).
    opened.recompute();
    for entry in [&linear, &aligned, &ordinate, &auto] {
        let again = annotation(&opened, &entry["id"]);
        assert_eq!(again["broken"], false, "{again}");
        assert_eq!(again["picks"], entry["picks"], "{again}");
        assert!(near(value(&again), value(entry)), "{again}");
    }

    // The export draws them with their values.
    let dir = mitcad_model::testing::unique_temp_dir("edge-crossings");
    let svg = dir.join("edge-crossings.svg");
    let written = command(
        &mut doc,
        json!({"cmd": "export_drawing", "drawing": "D1", "path": svg.to_string_lossy()}),
    );
    assert!(
        written["dimensions"].as_u64().unwrap_or(0) >= 4,
        "{written}"
    );
    let text = std::fs::read_to_string(&svg).unwrap();
    for entry in [&linear, &aligned] {
        let measured = entry["measured"].as_str().unwrap_or_default();
        assert!(
            !measured.is_empty() && text.contains(measured),
            "{measured}"
        );
    }
    mitcad_model::testing::remove_temp(&dir);

    // The across edge moved up and the rim made larger: the crossings
    // move with them.
    shape(&doc, &names, 55.0, 22.0, 10.0);
    let lower_now = rim_crossing(10.0, false)[1];
    let upper_now = rim_crossing(10.0, true);
    let linear_now = annotation(&doc, &linear["id"]);
    assert_eq!(linear_now["broken"], false, "{linear_now}");
    assert!(near(value(&linear_now), lower_now - 22.0), "{linear_now}");
    let auto_now = annotation(&doc, &auto["id"]);
    assert!(near(value(&auto_now), upper_now[1] - 22.0), "{auto_now}");
    let aligned_now = annotation(&doc, &aligned["id"]);
    assert_eq!(aligned_now["broken"], true, "{aligned_now}");
}

#[test]
fn a_crossing_that_is_gone_breaks_its_dimension_in_words() {
    let (mut doc, names) = block();
    let straight = crossing_at(&doc, &names, [30.0, 20.0], (UPRIGHT, ACROSS))["pick"].clone();
    let lower = crossing_at(
        &doc,
        &names,
        rim_crossing(RIM_RADIUS, false),
        (UPRIGHT, RIM),
    )["pick"]
        .clone();
    let upper =
        crossing_at(&doc, &names, rim_crossing(RIM_RADIUS, true), (UPRIGHT, RIM))["pick"].clone();
    let touch = crossing_at(&doc, &names, [21.5, 40.25], (TANGENT, RIM))["pick"].clone();
    let to_lower = dimension(
        &mut doc,
        "linear",
        Some("vertical"),
        json!([straight, lower]),
    );
    let to_upper = dimension(
        &mut doc,
        "linear",
        Some("vertical"),
        json!([straight, upper]),
    );
    let to_touch = dimension(
        &mut doc,
        "linear",
        Some("horizontal"),
        json!([straight, touch]),
    );

    // The upright shortened below the rim's top: its upper crossing is
    // gone; the dimension to it is broken in words and not moved to the
    // lower one, which stays.
    shape(&doc, &names, 45.0, 20.0, RIM_RADIUS);
    let gone = annotation(&doc, &to_upper["id"]);
    assert_eq!(gone["broken"], true, "{gone}");
    assert!(
        gone["error"]
            .as_str()
            .is_some_and(|e| e.contains("no longer cross")),
        "{gone}"
    );
    let kept = annotation(&doc, &to_lower["id"]);
    assert_eq!(kept["broken"], false, "{kept}");
    assert!(near(value(&kept), value(&to_lower)), "{kept}");
    // Back: found again.
    shape(&doc, &names, 55.0, 20.0, RIM_RADIUS);
    let back = annotation(&doc, &to_upper["id"]);
    assert_eq!(back["broken"], false, "{back}");
    assert!(near(value(&back), value(&to_upper)), "{back}");

    // The rim made smaller: the tangent line no longer touches it.
    shape(&doc, &names, 55.0, 20.0, 8.0);
    let untouched = annotation(&doc, &to_touch["id"]);
    assert_eq!(untouched["broken"], true, "{untouched}");
    assert!(
        untouched["error"]
            .as_str()
            .is_some_and(|e| e.contains("no longer touch")),
        "{untouched}"
    );
    // The across edge moved off the upright's reach: the straight
    // crossing is gone from every dimension of it.
    shape(&doc, &names, 55.0, 2.0, RIM_RADIUS);
    for entry in [&to_lower, &to_upper, &to_touch] {
        let now = annotation(&doc, &entry["id"]);
        assert_eq!(now["broken"], true, "{now}");
    }
}

#[test]
fn a_crossing_is_refused_where_no_point_is_measured_to() {
    let (mut doc, names) = block();
    let straight = crossing_at(&doc, &names, [30.0, 20.0], (UPRIGHT, ACROSS))["pick"].clone();
    let edge = json!({"body": "F2.b0", "edge": names[TANGENT]});
    for (kind, picks) in [
        ("angle", json!([straight, edge])),
        ("diameter", json!([straight])),
        ("radius", json!([straight])),
    ] {
        let error = refused(
            &mut doc,
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                   "type": kind, "picks": picks}),
        );
        assert!(error.contains("where two edges cross"), "{kind}: {error}");
    }
    // A point of its first edge with it, or one edge twice: refused.
    let mut with_point = straight.clone();
    with_point["point"] = json!("start");
    let mut twice = straight.clone();
    twice["crossing"]["edge"] = straight["edge"].clone();
    for pick in [with_point, twice] {
        let error = refused(
            &mut doc,
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                   "type": "linear", "along": "horizontal", "picks": [pick, edge]}),
        );
        assert!(error.contains("where two edges cross"), "{error}");
    }
}
