// SPDX-License-Identifier: MIT
//! An annotation tool's picks on a view kept between picks (mitcad#4888,
//! cloud report #1907) on the mock kernel: a second `drawing_pick` on an
//! unchanged view projects nothing and works out no candidates again, and
//! answers as the first; the hidden and tangent lines a pick asks about
//! (mitcad#3499) come from a projection of only the bodies near it, one
//! for all the edges near a click; a
//! projection that fails is not asked of the kernel again; `prepare` works
//! a sheet's picks out ahead, so that a pick then finds them kept.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use mitcad_model_drawing::DrawingCache;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The hidden line's ends on the first block's bottom (model x, y; the top
/// view's x and y).
const HIDDEN: [[f64; 2]; 2] = [[5.0, 10.0], [35.0, 10.0]];
/// A click beside the hidden line's middle: the hidden edge is within
/// reach and lies on no line the view draws.
const ON_HIDDEN: [f64; 2] = [20.0, 10.2];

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

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

/// A 40 x 30 x 20 block (F2.b0) seen in the top view (view 2: the model's
/// x and y at 1:1) of a drawing whose front view is view 1; its edge 0 a
/// line along x on its bottom (y 10, z 0), which the kernel gives as a
/// hidden line when asked for hidden edges and the view does not draw.
/// With `second`, another such block (F4.b0) that far along x, shown by
/// both views too. Returns the hidden edge's name.
fn blocks(second: Option<f64>) -> (Document<MockKernel>, String) {
    let (doc, edge, _) = blocks_hiding(second, None);
    (doc, edge)
}

/// [`blocks`], and with `second_hidden` the second block's edge 0 a line
/// on its bottom between those points too (model x, y), a hidden line as
/// the first block's. Returns the second hidden edge's name too.
fn blocks_hiding(
    second: Option<f64>,
    second_hidden: Option<[[f64; 2]; 2]>,
) -> (Document<MockKernel>, String, Option<String>) {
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
    if let Some(x) = second {
        command(
            &mut doc,
            json!([
                {"cmd": "sketch.create"},
                {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [x, 0], "width": 40, "height": 30},
                {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
                  "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            ]),
        );
    }
    doc.kernel().lists_geometry.set(true);
    let edge = hide(&doc, "F2.b0", HIDDEN);
    let second_edge = second_hidden.map(|line| hide(&doc, "F4.b0", line));
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "above"}),
    );
    // Drawn, as the application shows the sheet before a tool picks.
    sheet(&doc);
    (doc, edge, second_edge)
}

/// Makes edge 0 of `body` a line between the points `line` on its bottom
/// (model x, y; z 0), which the kernel gives as a hidden line when asked
/// for hidden edges. Returns the edge's name.
fn hide(doc: &Document<MockKernel>, body: &str, line: [[f64; 2]; 2]) -> String {
    let body: BodyUid = body.parse().unwrap();
    let edge = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .find_map(|e| e.name)
        .unwrap();
    let ends = [[line[0][0], line[0][1], 0.0], [line[1][0], line[1][1], 0.0]];
    doc.kernel().edge_curves.borrow_mut().insert(
        edge.clone(),
        CurveGeometry::Line {
            start: ends[0],
            end: ends[1],
        },
    );
    doc.kernel().hidden_curves.borrow_mut().push(ends.to_vec());
    edge
}

/// Where a point of the first block (the top view's) is on the sheet.
fn on_top(doc: &Document<MockKernel>, at: [f64; 2]) -> [f64; 2] {
    let view = sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == 2)
        .cloned()
        .expect("the top view");
    let place = point(&view["place"]);
    [place[0] + at[0], place[1] + at[1]]
}

/// What a press held still of the Dimension tool's Auto at a point of the
/// top view lists (its pick and every choice, each with whether it is on
/// a line the view does not draw).
fn held(doc: &Document<MockKernel>, at: [f64; 2]) -> Value {
    query(
        doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 2,
               "at": on_top(doc, at), "choices": true, "outline": true}),
    )
}

/// The held press's choice of the whole edge `edge`.
fn listed(held: &Value, edge: &str) -> Value {
    held["choices"]
        .as_array()
        .unwrap_or_else(|| panic!("no choices: {held}"))
        .iter()
        .find(|c| {
            c["pick"]["edge"] == edge
                && c["pick"].get("point").is_none()
                && c["pick"].get("extreme").is_none()
        })
        .cloned()
        .unwrap_or_else(|| panic!("{edge} not listed: {held}"))
}

#[test]
fn a_second_pick_on_an_unchanged_view_projects_nothing_and_answers_the_same() {
    let (doc, edge) = blocks(None);
    let projected = doc.kernel().count("project_view");
    let first = held(&doc, ON_HIDDEN);
    // The hidden edge on no line the view draws: its lines with hidden
    // and tangent ones projected once, and the edge listed as hidden.
    assert_eq!(doc.kernel().count("project_view"), projected + 1, "{first}");
    assert_eq!(listed(&first, &edge)["undrawn"], "hidden", "{first}");
    let kept = doc.drawing_cache().pick_views();
    assert!(kept >= 1, "the view's picks are kept");
    // Asked again, and again elsewhere on the view: nothing projected,
    // nothing worked out again, the same answer.
    let again = held(&doc, ON_HIDDEN);
    assert_eq!(again, first);
    held(&doc, HIDDEN[0]);
    assert_eq!(
        doc.kernel().count("project_view"),
        projected + 1,
        "a pick on an unchanged view projects nothing"
    );
    assert_eq!(doc.drawing_cache().pick_views(), kept);
}

#[test]
fn a_pick_projects_the_hidden_lines_of_the_bodies_near_it_alone() {
    let (doc, edge) = blocks(Some(100.0));
    let before = doc.kernel().projected.borrow().len();
    let first = held(&doc, ON_HIDDEN);
    assert_eq!(listed(&first, &edge)["undrawn"], "hidden", "{first}");
    let projected = doc.kernel().projected.borrow().clone();
    assert_eq!(projected.len(), before + 1, "{projected:?}");
    assert_eq!(
        projected.last().map(Vec::len),
        Some(1),
        "only the block near the pick is projected: {projected:?}"
    );
    // Its projection kept: asked again, nothing projected.
    assert_eq!(held(&doc, ON_HIDDEN), first);
    assert_eq!(doc.kernel().projected.borrow().len(), before + 1);
}

/// Two hidden edges near one click, the first block's beside the second
/// block (whose box does not reach it) and the second's inside both
/// blocks' boxes: one projection of the bodies near either serves both,
/// not one for each (on a view of many bodies, a projection of seconds
/// for each edge near a click).
#[test]
fn hidden_edges_near_one_click_ask_one_projection() {
    // The second block from x 37; its hidden line at y 12 from x 38.
    let (doc, edge, second) = blocks_hiding(Some(37.0), Some([[38.0, 12.0], [70.0, 12.0]]));
    let second = second.unwrap();
    let before = doc.kernel().projected.borrow().len();
    // 1.8 from the first's end (35, 10) and from the second's (38, 12).
    let first = held(&doc, [36.5, 11.0]);
    assert_eq!(listed(&first, &edge)["undrawn"], "hidden", "{first}");
    assert_eq!(listed(&first, &second)["undrawn"], "hidden", "{first}");
    let projected = doc.kernel().projected.borrow().clone();
    assert_eq!(
        projected.len(),
        before + 1,
        "one projection for the click: {projected:?}"
    );
    assert_eq!(
        projected.last().map(Vec::len),
        Some(2),
        "of both blocks: {projected:?}"
    );
}

#[test]
fn a_projection_that_fails_is_not_asked_again() {
    let (doc, _) = blocks(None);
    // The views drawn; from now on the kernel fails every projection.
    doc.kernel().fail.borrow_mut().insert("project_view");
    let asked = doc.kernel().count("project_view");
    let first = held(&doc, ON_HIDDEN);
    assert_eq!(doc.kernel().count("project_view"), asked + 1, "{first}");
    let again = held(&doc, ON_HIDDEN);
    assert_eq!(again, first);
    assert_eq!(
        doc.kernel().count("project_view"),
        asked + 1,
        "the failed projection is not asked again"
    );
}

#[test]
fn prepared_picks_are_found_kept_by_a_pick() {
    let (doc, edge) = blocks(None);
    let prepared = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "prepare": true}),
    );
    assert_eq!(prepared["prepared"], 2, "{prepared}");
    let kept = doc.drawing_cache().pick_views();
    assert!(kept >= 2, "both views' picks kept: {kept}");
    let one = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 1, "prepare": true}),
    );
    assert_eq!(one["prepared"], 1, "{one}");
    // The pick finds them kept: a plain click there takes nothing (the
    // hidden line is not drawn), the held press lists it as hidden.
    let answer = held(&doc, ON_HIDDEN);
    assert!(answer["pick"].is_null(), "{answer}");
    assert_eq!(listed(&answer, &edge)["undrawn"], "hidden", "{answer}");
    assert_eq!(doc.drawing_cache().pick_views(), kept);
}
