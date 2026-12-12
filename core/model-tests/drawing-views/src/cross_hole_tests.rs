// SPDX-License-Identifier: MIT
//! A cross hole of a turned part on a drawing (mitcad#4047) on the mock
//! kernel: a hole of diameter 9 whose ends meet the part's round outside
//! and a bore, so that no circle bounds it. Seen from the side it is
//! offered as a hole with circular ends is (a Diameter, a Center Mark, the
//! view's automatic centreline); a section along its axis cuts it along two
//! lines, the edges of the cut faces at the hole, each a pick as a planar
//! face's cut line is, and a dimension on one of them or on both is the
//! hole's diameter, in the section and in its detail view.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::{CurveGeometry, SurfaceGeometry};
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The cross hole's round face.
const HOLE: &str = "F2:side(c1[c4,c2])";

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

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}"))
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

/// What a click at a sheet point of a view picks, of what is wanted (none:
/// the Dimension tool's Auto).
fn pick_at(doc: &Document<MockKernel>, view: u64, at: [f64; 2], want: Option<&str>) -> Value {
    let mut asked = json!({"query": "drawing_pick", "drawing": "D1", "view": view, "at": at});
    if let Some(want) = want {
        asked["want"] = json!(want);
    }
    query(doc, asked)
}

/// An annotation of a type (`dimension`: the picks choose it) with these
/// picks (model picks or sheet points) on a view, placed at a sheet point;
/// its entry, not broken.
fn added(
    doc: &mut Document<MockKernel>,
    view: u64,
    kind: &str,
    picks: Value,
    at: [f64; 2],
) -> Value {
    let added = command(
        doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": view, "type": kind,
               "picks": picks, "at": at}),
    );
    let entry = annotation(doc, &added["annotation"]);
    assert_eq!(entry["broken"], false, "{entry}");
    entry
}

/// A diameter of 9 on the cross hole's round face, picked whole.
fn assert_hole_diameter(entry: &Value) {
    assert_eq!(entry["type"], "diameter", "{entry}");
    assert!(
        (entry["value"].as_f64().unwrap() - 9.0).abs() < 1e-9,
        "{entry}"
    );
    let picks = entry["picks"].as_array().unwrap();
    assert_eq!(picks.len(), 1, "{entry}");
    assert_eq!(picks[0]["face"], HOLE, "{entry}");
    assert!(picks[0].get("on_cut").is_none(), "{entry}");
}

/// A 40 x 30 x 20 block (F2.b0) standing for a turned part with a cross
/// hole: its side `HOLE` is a round face of diameter 9 about the axis at
/// y 15, z 10 along x, from where it meets the part's round outside (its
/// end at x 0 above and below the axis, x 0.5 beside it) to where it meets
/// a bore (x 14 above and below, x 16 beside it). No circle bounds it: its
/// ends are curves that are no circles, and its other two edges run along
/// it beside the axis. A drawing on A3 with a front view at 1:1 (view 1:
/// the model's x and z, hidden lines shown) and a top view above it
/// (view 2: the model's x and y).
fn cross_hole() -> Document<MockKernel> {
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
    doc.kernel().lists_geometry.set(true);
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    let find = |with: &str| {
        names
            .iter()
            .find(|n| n.contains(HOLE) && n.contains(with))
            .cloned()
            .unwrap_or_else(|| panic!("no edge of {HOLE} and {with}: {names:?}"))
    };
    let curve = |start: [f64; 3], end: [f64; 3]| CurveGeometry::Other {
        kind: "bspline".to_owned(),
        start,
        end,
    };
    let beside = CurveGeometry::Line {
        start: [0.5, 10.5, 10.0],
        end: [16.0, 10.5, 10.0],
    };
    {
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        // Where it meets the round outside, from its top to its side.
        curves.insert(find(":start("), curve([0.0, 15.0, 14.5], [0.5, 19.5, 10.0]));
        // Where it meets the bore, from its bottom to its other side.
        curves.insert(find(":end("), curve([14.0, 15.0, 5.5], [16.0, 10.5, 10.0]));
        curves.insert(find("side(c4["), beside.clone());
        curves.insert(find("side(c2["), beside);
    }
    doc.kernel().surfaces.borrow_mut().insert(
        HOLE.to_owned(),
        SurfaceGeometry::Cylinder {
            origin: [0.0, 15.0, 10.0],
            axis: [1.0, 0.0, 0.0],
            radius: 4.5,
        },
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "style": {"hidden_lines": true}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "above"}),
    );
    doc
}

/// Where a point of a view at 1:1 drawn from its place is on the sheet.
fn on_view(doc: &Document<MockKernel>, id: u64, x: f64, y: f64) -> [f64; 2] {
    let place = point(&view(doc, id)["place"]);
    [place[0] + x, place[1] + y]
}

/// The cross hole's block cut by a section along the hole's axis (y 15
/// of the top view), seen from the front (its x the model's x, its y the
/// model's z, at 1:1), with the cut faces as the kernel gives them: the
/// material above and below the hole from the outside to the bore (x 0 to
/// 14), and beyond the bore (x 20 to 40). The section's id and where the
/// model's x 0, z 0 is on the sheet (its box's low corner).
fn section(doc: &mut Document<MockKernel>) -> (u64, [f64; 2]) {
    doc.kernel().cuts_sections.set(true);
    let at = |x: f64, z: f64| [x, 15.0, z];
    *doc.kernel().drawn_cuts.borrow_mut() = vec![
        vec![vec![
            at(0.0, 14.5),
            at(14.0, 14.5),
            at(14.0, 20.0),
            at(0.0, 20.0),
        ]],
        vec![vec![
            at(0.0, 0.0),
            at(14.0, 0.0),
            at(14.0, 5.5),
            at(0.0, 5.5),
        ]],
        vec![vec![
            at(20.0, 0.0),
            at(40.0, 0.0),
            at(40.0, 20.0),
            at(20.0, 20.0),
        ]],
    ];
    let line = [on_view(&*doc, 2, -5.0, 15.0), on_view(&*doc, 2, 45.0, 15.0)];
    let section = command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 2,
               "line": line, "flip": true, "at": [300, 200]}),
    )["view"]
        .as_u64()
        .unwrap();
    let low = point(&view(&*doc, section)["box"][0]);
    (section, low)
}

#[test]
fn a_cross_holes_cut_lines_in_a_section_and_its_detail_give_its_diameter() {
    let mut doc = cross_hole();
    let (section, low) = section(&mut doc);
    let on = |x: f64, z: f64| [low[0] + x, low[1] + z];

    // Each cut line at the hole is a pick of the hole's round face, a
    // piece of its cut line, as a planar face's is.
    let upper = pick_at(&doc, section, on(7.0, 14.5), Some("line"));
    assert_eq!(upper["pick"]["face"], HOLE, "{upper}");
    assert!(upper["pick"]["on_cut"].is_array(), "{upper}");
    assert_eq!(upper["seen"], "line", "{upper}");
    let lower = pick_at(&doc, section, on(7.0, 5.5), Some("line"));
    assert_eq!(lower["pick"]["face"], HOLE, "{lower}");
    assert!(lower["pick"]["on_cut"].is_array(), "{lower}");
    assert_ne!(upper["pick"], lower["pick"]);
    // The Dimension tool's Auto: a click there is the hole, which makes a
    // dimension alone.
    let auto = pick_at(&doc, section, on(7.0, 14.5), None);
    assert_eq!(auto["pick"]["face"], HOLE, "{auto}");
    assert_eq!(auto["alone"], true, "{auto}");

    // Auto on one cut line, on both, and on a click there: the hole's
    // diameter, 9, on its round face seen from the side.
    let placed = on(7.0, 30.0);
    for picks in [
        json!([upper["pick"]]),
        json!([upper["pick"], lower["pick"]]),
        json!([on(7.0, 14.5)]),
    ] {
        let entry = added(&mut doc, section, "dimension", picks, placed);
        assert_hole_diameter(&entry);
    }
    // A Diameter on a cut line, picked or clicked: the same.
    for picks in [json!([lower["pick"]]), json!([on(7.0, 5.5)])] {
        let entry = added(&mut doc, section, "diameter", picks, placed);
        assert_hole_diameter(&entry);
    }

    // A detail of the crossing in the section, at twice its scale.
    let center = on(7.0, 10.0);
    let detail = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": section,
               "center": center, "radius": 8, "at": [330, 70]}),
    )["view"]
        .as_u64()
        .unwrap();
    let scale = view(&doc, detail)["scale"].as_f64().unwrap();
    let in_detail = |x: f64, z: f64| {
        let p = on(x, z);
        [
            330.0 + scale * (p[0] - center[0]),
            70.0 + scale * (p[1] - center[1]),
        ]
    };
    let upper = pick_at(&doc, detail, in_detail(7.0, 14.5), Some("line"));
    assert_eq!(upper["pick"]["face"], HOLE, "{upper}");
    assert!(upper["pick"]["on_cut"].is_array(), "{upper}");
    let auto = pick_at(&doc, detail, in_detail(7.0, 5.5), None);
    assert_eq!(auto["pick"]["face"], HOLE, "{auto}");
    assert_eq!(auto["alone"], true, "{auto}");
    let placed = in_detail(7.0, 17.0);
    for (kind, picks) in [
        ("dimension", json!([upper["pick"]])),
        ("dimension", json!([in_detail(7.0, 5.5)])),
        ("diameter", json!([in_detail(7.0, 14.5)])),
    ] {
        let entry = added(&mut doc, detail, kind, picks, placed);
        assert_hole_diameter(&entry);
    }
}

/// The Dimension tool's Auto on the two lines a section draws of a bore
/// cut along its axis (mitcad#4356, GitHub mitcad/Mitcad#1427): its
/// diameter, written Ø9; the Linear type keeps the distance between them,
/// 9 without Ø.
#[test]
fn both_cut_lines_of_a_hole_give_its_diameter_written_with_a_diameter_sign() {
    let mut doc = cross_hole();
    let (section, low) = section(&mut doc);
    let on = |x: f64, z: f64| [low[0] + x, low[1] + z];
    let upper = pick_at(&doc, section, on(7.0, 14.5), Some("line"));
    let lower = pick_at(&doc, section, on(7.0, 5.5), Some("line"));
    assert_eq!(upper["pick"]["face"], HOLE, "{upper}");
    assert_eq!(lower["pick"]["face"], HOLE, "{lower}");
    let placed = on(30.0, 10.0);
    let both = json!([upper["pick"], lower["pick"]]);
    let entry = added(&mut doc, section, "dimension", both.clone(), placed);
    assert_hole_diameter(&entry);
    assert_eq!(entry["label"], "Ø9", "{entry}");
    let linear = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": section,
               "type": "linear", "along": "vertical", "picks": both, "at": placed}),
    );
    let entry = annotation(&doc, &linear["annotation"]);
    assert_eq!(entry["broken"], false, "{entry}");
    assert_eq!(entry["type"], "linear", "{entry}");
    assert!(near(entry["value"].as_f64().unwrap(), 9.0), "{entry}");
    assert_eq!(entry["label"], "9", "{entry}");
}

#[test]
fn a_cross_hole_whose_ends_are_no_circles_is_seen_from_the_side() {
    let mut doc = cross_hole();
    // The front view sees it from the side: its axis from where it meets
    // the outside to where it meets the bore, x 0 to 16 at z 10, and its
    // outlines 4.5 either side.
    let outline = on_view(&doc, 1, 8.0, 14.5);
    let round = pick_at(&doc, 1, outline, Some("round"));
    assert_eq!(round["pick"]["face"], HOLE, "{round}");
    assert!(round["pick"].get("on_cut").is_none(), "{round}");
    assert_eq!(round["seen"], "axis", "{round}");
    let face = json!({"body": "F2.b0", "face": HOLE});
    let placed = on_view(&doc, 1, 8.0, 30.0);
    let entry = added(&mut doc, 1, "diameter", json!([face]), placed);
    assert_hole_diameter(&entry);
    let entry = added(&mut doc, 1, "dimension", json!([outline]), placed);
    assert_hole_diameter(&entry);
    // A Center Mark on it from the side: its centreline.
    added(&mut doc, 1, "center_mark", json!([face]), placed);

    // The view's automatic centreline along it (hidden lines shown): a
    // chain line at z 10 over the hole's length.
    let level = on_view(&doc, 1, 0.0, 10.0)[1];
    let (from, to) = (
        on_view(&doc, 1, 0.0, 0.0)[0],
        on_view(&doc, 1, 16.0, 0.0)[0],
    );
    let chain: Vec<([f64; 2], [f64; 2])> = sheet(&doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["class"] == "center-mark")
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .filter(|i| i["pen"] == "chain")
        .filter_map(|i| {
            let line = i.get("line")?;
            let (a, b) = (point(&line[0]), point(&line[1]));
            (near(a[1], level) && near(b[1], level)).then_some((a, b))
        })
        .collect();
    assert!(!chain.is_empty(), "no automatic centreline at {level}");
    let low = chain
        .iter()
        .map(|(a, b)| a[0].min(b[0]))
        .fold(f64::INFINITY, f64::min);
    let high = chain
        .iter()
        .map(|(a, b)| a[0].max(b[0]))
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(low <= from + 1e-6 && high >= to - 1e-6, "{chain:?}");
}
