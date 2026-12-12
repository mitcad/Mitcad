// SPDX-License-Identifier: MIT
//! The outer ends of center marks' lines and the ends of centerlines as
//! points a dimension picks (mitcad#4289, GitHub mitcad/Mitcad#1476) on the
//! mock kernel: a plate with a hole, a center mark on the hole and a
//! centerline between the plate's sides seen from the top, and a stepped
//! shaft's automatic centerline seen from the side. `drawing_pick` offers
//! each end as a point to a dimension's clicks, hover and pick list
//! (`center_end`), not to other annotations; a dimension from an end
//! measures from it and starts its extension line 1 mm beyond it, follows
//! the line's reach (its own, Link Ends, the drawing's) and the model, is
//! broken in words when its center mark or centerline is deleted, and is
//! kept by a save. A click on a center mark's line away from its tips
//! still picks the circle's centre (mitcad#1338).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::{CurveGeometry, SurfaceGeometry};
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The hole's centre on the plate's top.
const HOLE_AT: [f64; 2] = [50.0, 30.0];

/// The plate's edges among its block's: their places in `names`; the rest
/// lie on the hole's circle.
const RIGHT: usize = 0;
const TOP: usize = 1;
const BOTTOM: usize = 2;
const LEFT: usize = 3;
const HOLE_EDGE: usize = 4;

/// How far a center line runs past its circle or its line (paper mm).
const BEYOND: f64 = 2.5;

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

fn same(a: [f64; 2], b: [f64; 2]) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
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

/// The group `A<id>` of the sheet.
fn group(doc: &Document<MockKernel>, id: &Value) -> Value {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("A{id}").as_str())
        .cloned()
        .unwrap_or_else(|| panic!("no group of annotation {id}"))
}

fn value(entry: &Value) -> f64 {
    entry["value"]
        .as_f64()
        .unwrap_or_else(|| panic!("no value: {entry}"))
}

/// Its value now, not broken.
fn value_now(doc: &Document<MockKernel>, id: &Value) -> f64 {
    let entry = annotation(doc, id);
    assert_eq!(entry["broken"], false, "{entry}");
    value(&entry)
}

fn line(start: [f64; 2], end: [f64; 2]) -> CurveGeometry {
    CurveGeometry::Line {
        start: [start[0], start[1], 20.0],
        end: [end[0], end[1], 20.0],
    }
}

/// The plate's top, 100 x 60, with a hole of `radius` at [`HOLE_AT`].
fn shape(doc: &Document<MockKernel>, names: &[String], radius: f64) {
    let hole = CurveGeometry::Circle {
        center: [HOLE_AT[0], HOLE_AT[1], 20.0],
        normal: [0.0, 0.0, 1.0],
        radius,
        start: [HOLE_AT[0] + radius, HOLE_AT[1], 20.0],
        end: [HOLE_AT[0] + radius, HOLE_AT[1], 20.0],
    };
    let mut curves = doc.kernel().edge_curves.borrow_mut();
    let mut set = |i: usize, curve: CurveGeometry| {
        curves.insert(names[i].clone(), curve);
    };
    set(RIGHT, line([100.0, 0.0], [100.0, 60.0]));
    set(TOP, line([100.0, 60.0], [0.0, 60.0]));
    set(BOTTOM, line([0.0, 0.0], [100.0, 0.0]));
    set(LEFT, line([0.0, 60.0], [0.0, 0.0]));
    for i in HOLE_EDGE..names.len() {
        set(i, hole.clone());
    }
}

/// The edges' names of the block F2.b0, its geometry listed.
fn edge_names(doc: &Document<MockKernel>) -> Vec<String> {
    doc.kernel().lists_geometry.set(true);
    let body: BodyUid = "F2.b0".parse().unwrap();
    doc.kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect()
}

/// A 100 x 60 x 20 plate (F2.b0) with a hole of 5 at [`HOLE_AT`]; a
/// drawing whose view 1 looks at its top at 1:1, its automatic center
/// marks off; a center mark annotation on the hole (its id returned with
/// the edges' names).
fn plate() -> (Document<MockKernel>, Vec<String>, Value) {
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
    let names = edge_names(&doc);
    assert!(names.len() > HOLE_EDGE, "{names:?}");
    shape(&doc, &names, 5.0);
    // The hole's circle is drawn: an automatic center mark is of what the
    // view shows (mitcad#1286).
    doc.kernel().drawn_curves.borrow_mut().push(
        (0..=32)
            .map(|i| {
                let a = std::f64::consts::TAU * f64::from(i) / 32.0;
                [HOLE_AT[0] + 5.0 * a.cos(), HOLE_AT[1] + 5.0 * a.sin(), 20.0]
            })
            .collect(),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [200, 150], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "center_marks": false}),
    );
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
               "type": "center_mark", "picks": [{"body": "F2.b0", "edge": names[HOLE_EDGE]}]}),
    );
    let mark = added["annotation"].clone();
    assert_eq!(annotation(&doc, &mark)["broken"], false);
    (doc, names, mark)
}

/// Where a point of the plate's top (or of the shaft's front) is on the
/// sheet: view 1's place plus the point at the view's `scale`.
fn on_view(doc: &Document<MockKernel>, at: [f64; 2], scale: f64) -> [f64; 2] {
    let view = sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == 1)
        .cloned()
        .expect("view 1");
    let place = point(&view["place"]);
    [place[0] + at[0] * scale, place[1] + at[1] * scale]
}

fn on_top(doc: &Document<MockKernel>, at: [f64; 2]) -> [f64; 2] {
    on_view(doc, at, 1.0)
}

/// What a click at a sheet point picks for an annotation `type` (none: a
/// dimension whose picks choose its type).
fn pick_at(doc: &Document<MockKernel>, at: [f64; 2], kind: Option<&str>) -> Value {
    let mut asked = json!({"query": "drawing_pick", "drawing": "D1", "view": 1, "at": at});
    if let Some(kind) = kind {
        asked["type"] = json!(kind);
    }
    query(doc, asked)
}

/// A dimension of `picks` (picks or sheet points) of a `type`, along a
/// direction or none, placed at a sheet point or not; its entry, not
/// broken.
fn dimension(
    doc: &mut Document<MockKernel>,
    kind: &str,
    along: Option<&str>,
    picks: Value,
    at: Option<[f64; 2]>,
) -> Value {
    let mut add = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                         "type": kind, "picks": picks});
    if let Some(along) = along {
        add["along"] = json!(along);
    }
    if let Some(at) = at {
        add["at"] = json!(at);
    }
    let added = command(doc, add);
    let entry = annotation(doc, &added["annotation"]);
    assert_eq!(entry["broken"], false, "{entry}");
    entry
}

fn edit(doc: &mut Document<MockKernel>, id: &Value, fields: Value) {
    let mut c = json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id});
    for (k, v) in fields.as_object().unwrap() {
        c[k] = v.clone();
    }
    command(doc, c);
}

/// Whether an answer of `drawing_pick` is an end of a center line of
/// `kind` (`center_mark` or `centerline`), seen as a point at `at`
/// (sheet).
fn is_end(answer: &Value, kind: &str, at: [f64; 2]) -> bool {
    answer["center_end"] == kind
        && answer["seen"] == "point"
        && answer["pick"].get("drawn").is_some()
        && same(point(&answer["at"]), at)
}

/// The pick of the outer end of the hole's center mark's top arm.
fn top_tip(names: &[String]) -> Value {
    json!({"body": "F2.b0", "edge": names[HOLE_EDGE],
           "drawn": {"kind": "center_mark", "arm": "up"}, "point": "end"})
}

/// Whether a dimension's group has a thin line starting at `from` (sheet):
/// an extension line.
fn has_extension_from(group: &Value, from: [f64; 2]) -> bool {
    group["items"].as_array().unwrap().iter().any(|i| {
        i.get("line")
            .is_some_and(|l| same(point(&l[0]), from) || same(point(&l[1]), from))
    })
}

#[test]
fn a_center_marks_outer_end_is_a_point_for_a_dimensions_clicks_only() {
    let (mut doc, names, mark) = plate();
    // The top arm's tip: the hole's rim (35) and 2.5 more.
    let tip = on_top(&doc, [50.0, 30.0 + 5.0 + BEYOND]);
    let beside = [tip[0] + 0.3, tip[1] + 0.3];
    for kind in [None, Some("linear"), Some("ordinate")] {
        let picked = pick_at(&doc, beside, kind);
        assert!(is_end(&picked, "center_mark", tip), "{kind:?}: {picked}");
        assert_eq!(picked["pick"]["drawn"]["kind"], "center_mark", "{picked}");
        assert_eq!(picked["pick"]["drawn"]["arm"], "up", "{picked}");
        assert_eq!(picked["pick"]["point"], "end", "{picked}");
        assert_eq!(picked["pick"]["edge"], names[HOLE_EDGE].as_str());
    }
    // The Auto: a point alone measures nothing; a second pick is wanted.
    assert_eq!(pick_at(&doc, beside, None)["alone"], false);
    // Each arm's tip: right, left and down too.
    for (arm, at) in [
        ("right", [50.0 + 5.0 + BEYOND, 30.0]),
        ("left", [50.0 - 5.0 - BEYOND, 30.0]),
        ("down", [50.0, 30.0 - 5.0 - BEYOND]),
    ] {
        let end = on_top(&doc, at);
        let picked = pick_at(&doc, [end[0] + 0.2, end[1] - 0.2], None);
        assert!(is_end(&picked, "center_mark", end), "{arm}: {picked}");
        assert_eq!(picked["pick"]["drawn"]["arm"], arm, "{picked}");
    }
    // Not for what is no linear or ordinate dimension.
    for kind in ["note", "angle", "diameter", "center_mark", "balloon"] {
        let picked = pick_at(&doc, beside, Some(kind));
        assert!(picked.get("center_end").is_none(), "{kind}: {picked}");
    }
    // A press held still lists it.
    let held = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 1, "at": beside,
               "choices": true}),
    );
    let choices = held["choices"].as_array().expect("a pick list");
    assert!(
        choices.iter().any(|c| is_end(c, "center_mark", tip)),
        "{held}"
    );
    // On the line near the centre, away from the tip: the centre, as
    // always (mitcad#1338).
    let centre = pick_at(&doc, on_top(&doc, [50.0, 31.5]), None);
    assert_eq!(centre["pick"]["point"], "center", "{centre}");
    assert!(centre.get("center_end").is_none(), "{centre}");

    // A click at the tip and one on the plate's right side, placed above
    // them: horizontal, the centre to the edge, its extension line from
    // 1 mm above the tip.
    let right = on_top(&doc, [100.0, 20.0]);
    let above = on_top(&doc, [75.0, 80.0]);
    let entry = dimension(
        &mut doc,
        "dimension",
        None,
        json!([beside, right]),
        Some(above),
    );
    assert_eq!(entry["type"], "linear", "{entry}");
    assert_eq!(entry["along"], "horizontal", "{entry}");
    assert!(near(value(&entry), 50.0), "{entry}");
    assert_eq!(entry["picks"][0]["drawn"]["kind"], "center_mark", "{entry}");
    assert_eq!(entry["picks"][0]["point"], "end", "{entry}");
    assert!(
        has_extension_from(&group(&doc, &entry["id"]), [tip[0], tip[1] + 1.0]),
        "{}",
        group(&doc, &entry["id"])
    );

    // The view's automatic marks on and the annotation deleted: the
    // automatic mark's tip is picked the same way.
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_annotation", "drawing": "D1", "annotation": mark}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "center_marks": true}),
    );
    let automatic = pick_at(&doc, beside, None);
    assert!(is_end(&automatic, "center_mark", tip), "{automatic}");
    assert!(near(value_now(&doc, &entry["id"]), 50.0));
}

#[test]
fn a_dimension_from_a_center_marks_end_follows_its_reach_and_the_model() {
    let (mut doc, names, mark) = plate();
    let bottom = json!({"body": "F2.b0", "edge": names[BOTTOM]});
    let right = json!({"body": "F2.b0", "edge": names[RIGHT]});
    let up = dimension(
        &mut doc,
        "linear",
        Some("vertical"),
        json!([top_tip(&names), bottom]),
        None,
    );
    // From the plate's bottom to the tip: 30 + 5 + 2.5.
    assert!(near(value(&up), 37.5), "{up}");
    let high_above = on_top(&doc, [75.0, 90.0]);
    let across = dimension(
        &mut doc,
        "linear",
        Some("horizontal"),
        json!([top_tip(&names), right]),
        Some(high_above),
    );
    assert!(near(value(&across), 50.0), "{across}");
    // An ordinate from the hole's centre to the tip, and a chain from the
    // centre over the tip to the plate's top right corner.
    let centre = json!({"body": "F2.b0", "edge": names[HOLE_EDGE], "point": "center"});
    let ordinate = dimension(
        &mut doc,
        "ordinate",
        Some("vertical"),
        json!([centre, top_tip(&names)]),
        None,
    );
    assert!(near(value(&ordinate).abs(), 7.5), "{ordinate}");
    let corner = json!({"body": "F2.b0", "edge": names[TOP], "point": "start"});
    let beside = on_top(&doc, [120.0, 30.0]);
    let chain = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
               "series": "chain", "along": "vertical", "at": beside,
               "picks": [centre, top_tip(&names), corner]}),
    );
    let links: Vec<Value> = chain["annotations"].as_array().unwrap().clone();
    assert_eq!(links.len(), 2, "{chain}");
    assert!(near(value_now(&doc, &links[0]), 7.5));
    assert!(near(value_now(&doc, &links[1]), 22.5));

    // The top arm 4 mm longer: the dimension measures to its new end.
    edit(&mut doc, &mark, json!({"reach": {"top": 4}}));
    assert!(near(value_now(&doc, &up["id"]), 41.5));
    assert!(near(value_now(&doc, &across["id"]), 50.0));
    // Link Ends: the bottom arm 2 longer moves the top one by as much.
    edit(
        &mut doc,
        &mark,
        json!({"reach": {"linked": true, "bottom": 2}}),
    );
    assert_eq!(
        annotation(&doc, &mark)["reach"],
        json!({"top": 6.0, "bottom": 2.0, "linked": true})
    );
    assert!(near(value_now(&doc, &up["id"]), 43.5));
    // The drawing's reach, 1 more on every end.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "center_reach": 1}),
    );
    assert!(near(value_now(&doc, &up["id"]), 44.5));
    // The hole 8 in radius: the tip moves out with its rim.
    shape(&doc, &names, 8.0);
    assert!(near(
        value_now(&doc, &up["id"]),
        30.0 + 8.0 + BEYOND + 6.0 + 1.0
    ));
    assert!(near(value_now(&doc, &across["id"]), 50.0));
    // Its extension line starts 1 mm beyond the tip as it is now.
    let tip = on_top(&doc, [50.0, 30.0 + 8.0 + BEYOND + 7.0]);
    let drawn = group(&doc, &across["id"]);
    assert!(
        has_extension_from(&drawn, [tip[0], tip[1] + 1.0]),
        "{drawn}"
    );

    // The center mark deleted: broken, in words; no longer offered.
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_annotation", "drawing": "D1", "annotation": mark}),
    );
    for id in [&up["id"], &across["id"], &ordinate["id"]] {
        let broken = annotation(&doc, id);
        assert_eq!(broken["broken"], true, "{broken}");
        assert!(
            broken["error"]
                .as_str()
                .is_some_and(|e| e.contains("center mark") && e.contains("gone")),
            "{broken}"
        );
    }
    let there = pick_at(&doc, [tip[0] + 0.3, tip[1] + 0.3], None);
    assert!(there.get("center_end").is_none(), "{there}");
}

#[test]
fn a_centerlines_ends_are_points_that_follow_its_reach() {
    let (mut doc, names, _) = plate();
    // A centerline between the plate's left and right sides: upright at
    // x 50, from 2.5 below the plate to 2.5 above it, its start by its
    // first pick's direction (the right side, upward): the lower end.
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "centerline",
               "picks": [{"body": "F2.b0", "edge": names[RIGHT]},
                         {"body": "F2.b0", "edge": names[LEFT]}]}),
    );
    let centerline = added["annotation"].clone();
    let upper = on_top(&doc, [50.0, 60.0 + BEYOND]);
    let lower = on_top(&doc, [50.0, -BEYOND]);
    let picked = pick_at(&doc, [upper[0] + 0.3, upper[1] + 0.3], None);
    assert!(is_end(&picked, "centerline", upper), "{picked}");
    assert_eq!(picked["pick"]["drawn"]["kind"], "centerline", "{picked}");
    assert_eq!(picked["pick"]["drawn"]["centerline"], centerline);
    assert_eq!(picked["pick"]["point"], "end", "{picked}");
    let start = pick_at(&doc, [lower[0] - 0.3, lower[1] - 0.3], Some("linear"));
    assert!(is_end(&start, "centerline", lower), "{start}");
    assert_eq!(start["pick"]["point"], "start", "{start}");
    for kind in ["angle", "note"] {
        let other = pick_at(&doc, [upper[0] + 0.3, upper[1] + 0.3], Some(kind));
        assert!(other.get("center_end").is_none(), "{kind}: {other}");
    }

    // Clicks at the upper end and on the right side, placed above: 50,
    // the extension line from 1 mm above the end.
    let right = on_top(&doc, [100.0, 20.0]);
    let above = on_top(&doc, [75.0, 80.0]);
    let entry = dimension(
        &mut doc,
        "dimension",
        None,
        json!([[upper[0] + 0.3, upper[1] + 0.3], right]),
        Some(above),
    );
    assert_eq!(entry["along"], "horizontal", "{entry}");
    assert!(near(value(&entry), 50.0), "{entry}");
    assert!(
        has_extension_from(&group(&doc, &entry["id"]), [upper[0], upper[1] + 1.0]),
        "{}",
        group(&doc, &entry["id"])
    );
    // Along it, from the plate's bottom: its overhang counts.
    let end = json!({"body": "F2.b0", "edge": names[RIGHT], "point": "end",
                     "drawn": {"kind": "centerline", "centerline": centerline}});
    let bottom = json!({"body": "F2.b0", "edge": names[BOTTOM]});
    let along = dimension(
        &mut doc,
        "linear",
        Some("vertical"),
        json!([bottom, end]),
        None,
    );
    assert!(near(value(&along), 62.5), "{along}");
    // Its end 3 further: the dimension follows.
    edit(&mut doc, &centerline, json!({"reach": {"end": 3}}));
    assert!(near(value_now(&doc, &along["id"]), 65.5));
    // The plate 80 high: its sides longer, the end higher.
    {
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        curves.insert(names[RIGHT].clone(), line([100.0, 0.0], [100.0, 80.0]));
        curves.insert(names[LEFT].clone(), line([0.0, 80.0], [0.0, 0.0]));
    }
    assert!(near(value_now(&doc, &along["id"]), 85.5));
    // Deleted: broken in words.
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_annotation", "drawing": "D1", "annotation": centerline}),
    );
    let broken = annotation(&doc, &along["id"]);
    assert_eq!(broken["broken"], true, "{broken}");
    assert!(
        broken["error"]
            .as_str()
            .is_some_and(|e| e.contains("centreline") && e.contains("gone")),
        "{broken}"
    );
}

#[test]
fn a_saved_dimension_from_an_end_is_kept() {
    let (mut doc, names, _) = plate();
    let entry = dimension(
        &mut doc,
        "linear",
        Some("horizontal"),
        json!([top_tip(&names), {"body": "F2.b0", "edge": names[RIGHT]}]),
        None,
    );
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let picks = &file["drawings"][0]["sheets"][0]["views"][0]["annotations"][1]["picks"];
    assert_eq!(picks[0], top_tip(&names), "{picks}");
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    // Its plate built and shaped again: the same value.
    loaded.recompute();
    let again = edge_names(&loaded);
    assert_eq!(again, names);
    shape(&loaded, &again, 5.0);
    assert!(near(value_now(&loaded, &entry["id"]), 50.0));
}

#[test]
fn an_end_is_refused_where_no_point_is_measured_from() {
    let (mut doc, names, _) = plate();
    let tip = top_tip(&names);
    for (kind, picks) in [
        ("angle", json!([tip, {"body": "F2.b0", "edge": names[TOP]}])),
        ("diameter", json!([tip])),
        ("radius", json!([tip])),
        ("note", json!([tip])),
    ] {
        let error = refused(
            &mut doc,
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                   "type": kind, "picks": picks, "text": "A"}),
        );
        assert!(error.contains("linear or an ordinate"), "{kind}: {error}");
    }
    // A center mark's line has no start, and its centre is not its end.
    for point in ["start", "center"] {
        let mut wrong = tip.clone();
        wrong["point"] = json!(point);
        let error = refused(
            &mut doc,
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                   "type": "linear", "along": "horizontal",
                   "picks": [wrong, {"body": "F2.b0", "edge": names[RIGHT]}]}),
        );
        assert!(error.contains("outer end"), "{point}: {error}");
    }
    // A round face's automatic centerline is picked by an end only.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
               "type": "linear", "along": "horizontal",
               "picks": [{"body": "F2.b0", "face": "F2:side(c1[c4,c2])",
                          "drawn": {"kind": "axis_centerline"}},
                         {"body": "F2.b0", "edge": names[RIGHT]}]}),
    );
    assert!(error.contains("start or its end"), "{error}");
}

/// A 40 x 30 x 20 block (F2.b0) whose three sides are round faces about
/// the one axis x 20, y 15 along z (tools of mitcad#3526's
/// `stepped_axis_tests`): a shaft's step of radius 5 from z 0 to 4, a bore
/// of radius 4 over the same span and a bore of radius 3 from z 2 to
/// `top`. A drawing on A3 with a front view at 1:2, hidden lines shown:
/// one automatic centerline over them, from z -5 to `top` + 5.
fn stepped(doc: Option<Document<MockKernel>>, top: f64) -> Document<MockKernel> {
    let fresh = doc.is_none();
    let mut doc = doc.unwrap_or_else(|| {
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
        doc
    });
    let names = edge_names(&doc);
    let half = |z: f64, radius: f64| CurveGeometry::Circle {
        center: [20.0, 15.0, z],
        normal: [0.0, 0.0, 1.0],
        radius,
        start: [20.0 + radius, 15.0, z],
        end: [20.0 - radius, 15.0, z],
    };
    for (side, radius, low, high) in [
        ("F2:side(c1[c4,c2])", 5.0, 0.0, 4.0),
        ("F2:side(c2[c1,c3])", 4.0, 0.0, 4.0),
        ("F2:side(c3[c2,c4])", 3.0, 2.0, top),
    ] {
        let find = |with: &str| {
            names
                .iter()
                .find(|n| n.contains(side) && n.contains(with))
                .cloned()
                .unwrap_or_else(|| panic!("no edge of {side} and {with}: {names:?}"))
        };
        let (upper, lower) = (find(":end("), find(":start("));
        {
            let mut curves = doc.kernel().edge_curves.borrow_mut();
            curves.insert(lower, half(low, radius));
            curves.insert(upper, half(high, radius));
        }
        doc.kernel().surfaces.borrow_mut().insert(
            side.to_owned(),
            SurfaceGeometry::Cylinder {
                origin: [20.0, 15.0, 0.0],
                axis: [0.0, 0.0, 1.0],
                radius,
            },
        );
    }
    if fresh {
        command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
        command(
            &mut doc,
            json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
                   "at": [150, 150], "scale": "1:2"}),
        );
        command(
            &mut doc,
            json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
                   "style": {"hidden_lines": true}}),
        );
    }
    doc
}

/// Where the shaft's axis point at height `z` is on the sheet (the front
/// view draws x to the right and z upward, at 1:2).
fn on_axis(doc: &Document<MockKernel>, z: f64) -> [f64; 2] {
    on_view(doc, [20.0, z], 0.5)
}

#[test]
fn an_automatic_centerlines_ends_seen_from_the_side_are_points() {
    let mut doc = stepped(None, 20.0);
    // Its ends: 2.5 mm of paper (5 of the model) past the faces.
    let (low, high) = (on_axis(&doc, -5.0), on_axis(&doc, 25.0));
    let upper = pick_at(&doc, [high[0] + 0.3, high[1] + 0.3], None);
    assert!(is_end(&upper, "centerline", high), "{upper}");
    assert_eq!(upper["pick"]["drawn"]["kind"], "axis_centerline", "{upper}");
    assert!(upper["pick"]["drawn"].get("mark").is_none(), "{upper}");
    assert_eq!(upper["pick"]["face"], "F2:side(c3[c2,c4])", "{upper}");
    assert_eq!(upper["pick"]["point"], "end", "{upper}");
    let lower = pick_at(&doc, [low[0] - 0.3, low[1] - 0.3], Some("linear"));
    assert!(is_end(&lower, "centerline", low), "{lower}");
    assert_eq!(lower["pick"]["point"], "start", "{lower}");
    let angle = pick_at(&doc, [high[0] + 0.3, high[1] + 0.3], Some("angle"));
    assert!(angle.get("center_end").is_none(), "{angle}");

    // Between its two ends, by clicks: along the axis, 30 of the model,
    // its extension lines 1 mm beyond each end.
    let entry = dimension(
        &mut doc,
        "linear",
        Some("vertical"),
        json!([[low[0] - 0.3, low[1] - 0.3], [high[0] + 0.3, high[1] + 0.3]]),
        Some([low[0] + 30.0, (low[1] + high[1]) / 2.0]),
    );
    assert!(near(value(&entry), 30.0), "{entry}");
    for pick in entry["picks"].as_array().unwrap() {
        assert_eq!(pick["drawn"]["kind"], "axis_centerline", "{entry}");
    }
    let drawn = group(&doc, &entry["id"]);
    assert!(
        has_extension_from(&drawn, [high[0] + 1.0, high[1]]),
        "{drawn}"
    );

    // The block and its bore 10 longer: its top end moves with it. (An
    // edit of the model, so the view's geometry is taken afresh, not only
    // the mock's curves.)
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": R}],
               "extent": {"type": "distance", "distance": 30}, "operation": "new_body"}}),
    );
    let mut doc = stepped(Some(doc), 30.0);
    let longer = value_now(&doc, &entry["id"]);
    assert!(near(longer, 40.0), "{longer}");
    // The view's automatic centerlines off: broken, in words.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "center_marks": false}),
    );
    let broken = annotation(&doc, &entry["id"]);
    assert_eq!(broken["broken"], true, "{broken}");
    assert!(
        broken["error"]
            .as_str()
            .is_some_and(|e| e.contains("automatic centerlines")),
        "{broken}"
    );
}

#[test]
fn a_center_marks_centerline_seen_from_the_side_has_ends_that_follow_its_reach() {
    let mut doc = stepped(None, 20.0);
    // The view's automatic centerlines off; a center mark on the narrow
    // bore: its centerline from z 2 - 5 to 20 + 5.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "center_marks": false}),
    );
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
               "type": "center_mark", "picks": [{"body": "F2.b0", "face": "F2:side(c3[c2,c4])"}]}),
    );
    let mark = added["annotation"].clone();
    let (low, high) = (on_axis(&doc, -3.0), on_axis(&doc, 25.0));
    let upper = pick_at(&doc, [high[0] + 0.3, high[1] + 0.3], None);
    assert!(is_end(&upper, "centerline", high), "{upper}");
    assert_eq!(upper["pick"]["drawn"]["mark"], mark, "{upper}");
    let lower = pick_at(&doc, [low[0] - 0.3, low[1] - 0.3], None);
    assert!(is_end(&lower, "centerline", low), "{lower}");

    let end = |point: &str| {
        json!({"body": "F2.b0", "face": "F2:side(c3[c2,c4])", "point": point,
               "drawn": {"kind": "axis_centerline", "mark": mark}})
    };
    let entry = dimension(
        &mut doc,
        "linear",
        Some("vertical"),
        json!([end("start"), end("end")]),
        None,
    );
    assert!(near(value(&entry), 28.0), "{entry}");
    // Its end 2 mm of paper further: 4 of the model.
    edit(&mut doc, &mark, json!({"reach": {"end": 2}}));
    assert!(near(value_now(&doc, &entry["id"]), 32.0));
    // The center mark deleted: broken in words.
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_annotation", "drawing": "D1", "annotation": mark}),
    );
    let gone = annotation(&doc, &entry["id"]);
    assert_eq!(gone["broken"], true, "{gone}");
    assert!(
        gone["error"]
            .as_str()
            .is_some_and(|e| e.contains("center mark") && e.contains("gone")),
        "{gone}"
    );
}
