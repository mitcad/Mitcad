// SPDX-License-Identifier: MIT
//! A section view's depth behind the cut (mitcad#6983): what lies farther
//! behind the cutting plane is left out of the view, its details, its
//! dimensions and the PDF, SVG and DXF, the cut faces and their hatching
//! staying as they are; each leg of an offset or an angled section measures
//! it from its own plane, a section limited to its line within its stretch
//! only. It is set in millimetres or to a point of the sheet its line on the
//! parent is dragged to, removed, undone, redone, saved and opened.
//!
//! The mock kernel draws a box's edges, a section's what lies behind its
//! plane of them within the depth, and its cut face.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::drawing::{CutPath, trim_number};
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The height of the A3 sheet, mm.
const SHEET_HEIGHT: f64 = 297.0;

type Line = ([f64; 2], [f64; 2]);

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

/// Whether these are the stretches, in turn.
fn same(got: &[[f64; 2]], want: &[[f64; 2]]) -> bool {
    got.len() == want.len()
        && got
            .iter()
            .zip(want)
            .all(|(g, w)| near(g[0], w[0]) && near(g[1], w[1]))
}

/// A block 40 x 30 x 20 from the origin and a post 10 x 10 x 40 at x 50 to
/// 60, 30 behind the section plane x = 20.
fn bodies() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [50, 0], "width": 10, "height": 10},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
              "extent": {"type": "distance", "distance": 40}, "operation": "new_body"}},
        ]),
    );
    doc.kernel().cuts_sections.set(true);
    doc
}

/// The bodies and a drawing with their front view at 1:1.
fn block_and_post() -> Document<MockKernel> {
    let mut doc = bodies();
    draw_front(&mut doc);
    doc
}

fn draw_front(doc: &mut Document<MockKernel>) {
    command(doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 200], "scale": "1:1"}),
    );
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

/// The sheet point of the model's x and z on the front view.
fn on_front(doc: &Document<MockKernel>, x: f64, z: f64) -> [f64; 2] {
    let place = point(&view(doc, 1)["place"]);
    [place[0] + x, place[1] + z]
}

/// A section of the front view at x = 20, its line from z 5 to z 15, the
/// view looking along +x, with these further fields; its id.
fn section(doc: &mut Document<MockKernel>, extra: Value) -> u64 {
    let line = json!([on_front(doc, 20.0, 5.0), on_front(doc, 20.0, 15.0)]);
    added(doc, json!({"line": line}), extra)
}

/// A section of the front view along these corners (the model's x and z).
fn path_section(
    doc: &mut Document<MockKernel>,
    cut: &str,
    corners: &[[f64; 2]],
    extra: Value,
) -> u64 {
    let path: Vec<[f64; 2]> = corners.iter().map(|c| on_front(doc, c[0], c[1])).collect();
    added(doc, json!({"path": path, "cut": cut}), extra)
}

fn added(doc: &mut Document<MockKernel>, line: Value, extra: Value) -> u64 {
    let mut add = json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section",
                         "parent": 1, "at": [300, 200]});
    for fields in [&line, &extra] {
        for (k, v) in fields.as_object().unwrap() {
            add[k] = v.clone();
        }
    }
    command(doc, add)["view"].as_u64().unwrap()
}

fn set_depth(doc: &mut Document<MockKernel>, id: u64, depth: Value) {
    command(
        doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "depth": depth}),
    );
}

/// The lines of a view on the sheet: its outlines, or its hatching.
fn lines(doc: &Document<MockKernel>, id: u64, hatching: bool) -> Vec<Line> {
    let sheet = sheet(doc);
    let name = view(doc, id)["group"].clone();
    let group = sheet["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["class"] == "view" && g["id"] == name)
        .unwrap_or_else(|| panic!("no group {name} of view {id}"))
        .clone();
    group["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item.get("line").is_some() && (item["pen"] == "hatch") == hatching)
        .map(|item| (point(&item["line"][0]), point(&item["line"][1])))
        .collect()
}

/// The section's lines above the block's top, which only the post has.
fn above_the_block(doc: &Document<MockKernel>, id: u64) -> Vec<Line> {
    let floor = lines(doc, id, false)
        .iter()
        .fold(f64::INFINITY, |low, (a, b)| low.min(a[1]).min(b[1]));
    lines(doc, id, false)
        .into_iter()
        .filter(|(a, b)| a[1].max(b[1]) > floor + 20.0 + 1e-6)
        .collect()
}

/// The stretches of the model's z along which the section shows the post's
/// upright edges at y 10 (the block has none there), from the lowest.
fn post_edge(doc: &Document<MockKernel>, id: u64) -> Vec<[f64; 2]> {
    // The view's x is the model's -y, the block's far side (y 30) at its
    // left; its floor is z 0.
    let all = lines(doc, id, false);
    let low = |k: usize| {
        all.iter()
            .fold(f64::INFINITY, |low, (a, b)| low.min(a[k]).min(b[k]))
    };
    let (left, floor) = (low(0), low(1));
    let mut found: Vec<[f64; 2]> = Vec::new();
    for (a, b) in &all {
        if !near(a[0], left + 20.0) || !near(b[0], left + 20.0) || near(a[1], b[1]) {
            continue;
        }
        let ends = [a[1].min(b[1]) - floor, a[1].max(b[1]) - floor];
        // The post's near and far edges lie on one another.
        if !found
            .iter()
            .any(|f| near(f[0], ends[0]) && near(f[1], ends[1]))
        {
            found.push(ends);
        }
    }
    found.sort_by(|a, b| a[0].total_cmp(&b[0]));
    found
}

/// Where the section's depth ends on the parent: the leg it lies behind, its
/// lowest and highest corner, and the way the depth grows.
#[derive(Debug)]
struct DepthLine {
    leg: u64,
    low: [f64; 2],
    high: [f64; 2],
    behind: [f64; 2],
}

fn depth_lines(doc: &Document<MockKernel>, id: u64) -> Vec<DepthLine> {
    view(doc, id)["cut_line"]["depth_lines"]
        .as_array()
        .unwrap_or_else(|| panic!("no depth lines: {}", view(doc, id)))
        .iter()
        .map(|d| {
            let (a, b) = (point(&d["line"][0]), point(&d["line"][1]));
            DepthLine {
                leg: d["leg"].as_u64().unwrap(),
                low: [a[0].min(b[0]), a[1].min(b[1])],
                high: [a[0].max(b[0]), a[1].max(b[1])],
                behind: point(&d["behind"]),
            }
        })
        .collect()
}

/// The depths of the section planes the kernel was given.
fn depths_given(doc: &Document<MockKernel>) -> Vec<Option<f64>> {
    doc.kernel()
        .projected_sections
        .borrow()
        .iter()
        .flatten()
        .map(|plane| plane.depth)
        .collect()
}

#[test]
fn what_lies_beyond_the_depth_is_left_out_and_the_cut_stays() {
    let mut doc = block_and_post();
    let id = section(&mut doc, json!({}));
    // Without a depth: everything behind the plane, the post with it.
    assert!(view(&doc, id)["depth"].is_null());
    assert!(!above_the_block(&doc, id).is_empty());
    assert!(same(&post_edge(&doc, id), &[[0.0, 40.0]]));
    assert_eq!(depths_given(&doc).last(), Some(&None));
    assert!(depth_lines(&doc, id).is_empty());
    let hatching = lines(&doc, id, true);
    assert!(!hatching.is_empty());

    // 20 mm: the block, whose far side is just that far, and no post.
    set_depth(&mut doc, id, json!(20));
    assert_eq!(view(&doc, id)["depth"], 20.0);
    assert!(above_the_block(&doc, id).is_empty());
    assert!(post_edge(&doc, id).is_empty());
    assert_eq!(depths_given(&doc).last(), Some(&Some(20.0)));
    // The cut face hatched as before.
    assert_eq!(lines(&doc, id, true), hatching);

    // Given as the view is made.
    let made = section(&mut doc, json!({"depth": 20, "at": [300, 80]}));
    assert_eq!(view(&doc, made)["depth"], 20.0);
    assert!(above_the_block(&doc, made).is_empty());
}

#[test]
fn a_depth_is_set_dragged_removed_undone_and_saved() {
    let mut doc = block_and_post();
    let id = section(&mut doc, json!({}));
    set_depth(&mut doc, id, json!(20));
    // Its line on the parent: upright, 20 behind the cutting line, across
    // the whole view.
    let shown = depth_lines(&doc, id);
    let [
        DepthLine {
            leg: 0,
            low,
            high,
            behind,
        },
    ] = shown.as_slice()
    else {
        panic!("one line, the first leg's: {shown:?}");
    };
    let (bottom, top) = (on_front(&doc, 40.0, 0.0), on_front(&doc, 40.0, 40.0));
    assert!(
        near(low[0], bottom[0]) && near(high[0], bottom[0]),
        "{shown:?}"
    );
    assert!(
        near(low[1], bottom[1]) && near(high[1], top[1]),
        "{shown:?}"
    );
    assert!(near(behind[0], 1.0) && near(behind[1], 0.0), "{shown:?}");

    // Dragged 12 farther: the post again, one undo step.
    let to = [high[0] + 12.0, high[1] - 7.0];
    set_depth(&mut doc, id, json!({"leg": 0, "to": to}));
    let depth = view(&doc, id)["depth"].as_f64().unwrap();
    assert!(near(depth, 32.0), "{depth}");
    assert!(!above_the_block(&doc, id).is_empty());
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(view(&doc, id)["depth"], 20.0);
    assert!(above_the_block(&doc, id).is_empty());
    command(&mut doc, json!({"cmd": "redo"}));
    assert!(near(view(&doc, id)["depth"].as_f64().unwrap(), 32.0));
    assert!(!above_the_block(&doc, id).is_empty());
    set_depth(&mut doc, id, json!(20));

    // Saved and opened again.
    let saved = doc.to_json();
    let kind = |text: &str| -> Value {
        let file: Value = serde_json::from_str(text).unwrap();
        file["drawings"][0]["sheets"][0]["views"][1]["kind"].clone()
    };
    assert_eq!(kind(&saved)["depth"], 20.0);
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.kernel().cuts_sections.set(true);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(view(&loaded, id)["depth"], 20.0);
    assert!(above_the_block(&loaded, id).is_empty());

    // Removed: everything again, and nothing of it in the file.
    set_depth(&mut doc, id, Value::Null);
    assert!(view(&doc, id)["depth"].is_null());
    assert!(!above_the_block(&doc, id).is_empty());
    assert!(depth_lines(&doc, id).is_empty());
    let kind = kind(&doc.to_json());
    assert!(kind.get("depth").is_none(), "{kind}");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(view(&doc, id)["depth"], 20.0);
}

#[test]
fn what_is_no_depth_is_refused_in_words() {
    let mut doc = block_and_post();
    let id = section(&mut doc, json!({}));
    let edit = |view: u64, depth: Value| {
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": view,
               "depth": depth})
    };
    for depth in [json!(0), json!(-3)] {
        let error = refused(&mut doc, edit(id, depth));
        assert!(error.contains("depth is more than zero"), "{error}");
    }
    // Its line dragged in front of the cut.
    for x in [19.0, 11.0] {
        let to = on_front(&doc, x, 10.0);
        let error = refused(&mut doc, edit(id, json!({"leg": 0, "to": to})));
        assert!(error.contains("depth is more than zero"), "{error}");
    }
    let error = refused(&mut doc, edit(1, json!(20)));
    assert!(error.contains("no section depth"), "{error}");
    assert!(view(&doc, id)["depth"].is_null());

    // A cross-section shows nothing behind its plane.
    let line = json!([on_front(&doc, 20.0, 5.0), on_front(&doc, 20.0, 15.0)]);
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "line": line, "at": [300, 80], "section_type": "cross_section", "depth": 20}),
    );
    assert!(error.contains("nothing behind its plane"), "{error}");
    let cross = section(
        &mut doc,
        json!({"at": [300, 80], "section_type": "cross_section"}),
    );
    let error = refused(&mut doc, edit(cross, json!(20)));
    assert!(error.contains("nothing behind its plane"), "{error}");
}

#[test]
fn a_section_limited_to_its_line_is_cut_short_within_its_stretch_only() {
    let mut doc = block_and_post();
    let id = section(&mut doc, json!({"bounded": true}));
    assert!(same(&post_edge(&doc, id), &[[0.0, 40.0]]));
    set_depth(&mut doc, id, json!(20));
    // The line runs from z 5 to z 15: the post stays below and above.
    let left = post_edge(&doc, id);
    assert!(same(&left, &[[0.0, 5.0], [15.0, 40.0]]), "{left:?}");
    // Its line on the parent is as long as the cut.
    let shown = depth_lines(&doc, id);
    assert_eq!(shown.len(), 1);
    assert!(
        near(shown[0].low[1], on_front(&doc, 0.0, 5.0)[1]),
        "{shown:?}"
    );
    assert!(
        near(shown[0].high[1], on_front(&doc, 0.0, 15.0)[1]),
        "{shown:?}"
    );
}

#[test]
fn an_offset_section_measures_its_depth_behind_each_leg() {
    let mut doc = block_and_post();
    // Up x 20 to z 15, across to x 30 and up it.
    let id = path_section(
        &mut doc,
        "offset",
        &[[20.0, 5.0], [20.0, 15.0], [30.0, 15.0], [30.0, 35.0]],
        json!({"depth": 25}),
    );
    // 25 behind x 20 lies in front of the post, 25 behind x 30 in it.
    let left = post_edge(&doc, id);
    assert!(same(&left, &[[15.0, 40.0]]), "{left:?}");
    // A line behind each leg, the first and the last across the view.
    let shown = depth_lines(&doc, id);
    assert_eq!(shown.len(), 2, "{shown:?}");
    let wanted = [(0, 45.0, 0.0, 15.0), (1, 55.0, 15.0, 40.0)];
    for (line, (leg, x, from, to)) in shown.iter().zip(wanted) {
        let (low, high) = (line.low, line.high);
        assert_eq!(line.leg, leg);
        let (a, b) = (on_front(&doc, x, from), on_front(&doc, x, to));
        assert!(near(low[0], a[0]) && near(low[1], a[1]), "{leg}: {shown:?}");
        assert!(
            near(high[0], b[0]) && near(high[1], b[1]),
            "{leg}: {shown:?}"
        );
    }
    // The second leg's line dragged to x 48: 18 behind both.
    let to = on_front(&doc, 48.0, 27.0);
    set_depth(&mut doc, id, json!({"leg": 1, "to": to}));
    let depth = view(&doc, id)["depth"].as_f64().unwrap();
    assert!(near(depth, 18.0), "{depth}");
    assert!(post_edge(&doc, id).is_empty());
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
               "depth": {"leg": 2, "to": to}}),
    );
    assert!(error.contains("no such leg"), "{error}");
}

#[test]
fn an_angled_sections_depth_lines_meet_between_its_legs() {
    let mut doc = block_and_post();
    // Along z 12 to x 20, then up at 45 degrees; it keeps what lies below.
    let id = path_section(
        &mut doc,
        "angled",
        &[[5.0, 12.0], [20.0, 12.0], [30.0, 22.0]],
        json!({"depth": 2}),
    );
    let ends = |doc: &Document<MockKernel>, leg: usize| -> [[f64; 2]; 2] {
        let line = view(doc, id)["cut_line"]["depth_lines"][leg]["line"].clone();
        [point(&line[0]), point(&line[1])]
    };
    assert_eq!(depth_lines(&doc, id).len(), 2);
    // Both end where the plane halving the bend meets 2 behind the legs.
    let corner = on_front(&doc, 20.0 + 2.0 * (22.5_f64).to_radians().tan(), 10.0);
    let (first, second) = (ends(&doc, 0), ends(&doc, 1));
    for meets in [first[1], second[0]] {
        assert!(
            near(meets[0], corner[0]) && near(meets[1], corner[1]),
            "{first:?} {second:?} {corner:?}"
        );
    }
    let h = std::f64::consts::FRAC_1_SQRT_2;
    let behind = depth_lines(&doc, id)[1].behind;
    assert!(near(behind[0], h) && near(behind[1], -h), "{behind:?}");
    // The second leg's line dragged 3 farther behind it.
    let to = [second[0][0] + 3.0 * h, second[0][1] - 3.0 * h];
    set_depth(&mut doc, id, json!({"leg": 1, "to": to}));
    let depth = view(&doc, id)["depth"].as_f64().unwrap();
    assert!(near(depth, 5.0), "{depth}");
}

#[test]
fn an_angled_section_bends_three_times_across_the_part_or_along_its_line() {
    let mut doc = block_and_post();
    let corners = [
        [5.0, 6.0],
        [12.0, 6.0],
        [17.0, 11.0],
        [27.0, 11.0],
        [32.0, 6.0],
    ];
    let id = path_section(&mut doc, "angled", &corners, json!({}));
    assert_eq!(view(&doc, id)["cut"], "angled");
    let cut = |doc: &Document<MockKernel>| {
        let given = doc
            .kernel()
            .projected_paths
            .borrow()
            .iter()
            .rev()
            .find_map(Clone::clone);
        match given {
            Some(CutPath::Aligned(cut)) => cut,
            other => panic!("an aligned cut: {other:?}"),
        }
    };
    let across = cut(&doc);
    assert_eq!(across.legs.len(), 4);
    assert!(across.legs[0].from.is_infinite() && across.legs[3].to.is_infinite());
    // Each leg starts at its corner and looks the way the first does.
    for (leg, corner) in across.legs.iter().zip(&corners) {
        assert!(near(leg.start[0], corner[0]) && near(leg.start[2], corner[1]));
        assert!(leg.normal[2] > 0.0, "{leg:?}");
    }
    // Its mark goes through all five corners.
    let handles = view(&doc, id)["cut_line"].clone();
    assert_eq!(handles["corners"].as_array().unwrap().len(), 5);
    let mark = sheet(&doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["class"] == "section-line")
        .cloned()
        .unwrap();
    let chain = mark["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["pen"] == "chain")
        .count();
    assert_eq!(chain, 4, "{mark}");

    // Only Along the Line: from the first corner to the last.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "bounded": true}),
    );
    let along = cut(&doc);
    assert!(near(along.legs[0].from, 0.0), "{along:?}");
    assert!(near(along.legs[3].to, 50.0_f64.sqrt()), "{along:?}");

    // Saved and opened again, all its corners with it.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(view(&loaded, id)["cut_line"]["corners"], handles["corners"]);
}

#[test]
fn a_detail_of_the_section_ends_at_its_depth_too() {
    let mut doc = block_and_post();
    let id = section(&mut doc, json!({}));
    let [low, high] = {
        let shown = view(&doc, id)["box"].clone();
        [point(&shown[0]), point(&shown[1])]
    };
    // Round the block's top edge in front of the post.
    let center = [high[0] - 5.0, low[1] + 20.0];
    let detail = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": id,
               "center": center, "radius": 8, "at": [300, 80]}),
    )["view"]
        .as_u64()
        .unwrap();
    let above = |doc: &Document<MockKernel>| {
        lines(doc, detail, false)
            .iter()
            .filter(|(a, b)| a[1].max(b[1]) > 80.0 + 1e-6)
            .count()
    };
    assert!(above(&doc) > 0);
    set_depth(&mut doc, id, json!(20));
    assert!(!lines(&doc, detail, false).is_empty());
    assert_eq!(above(&doc), 0);
}

#[test]
fn a_dimension_on_what_lies_beyond_the_depth_is_broken() {
    let mut doc = bodies();
    doc.kernel().lists_geometry.set(true);
    let body: BodyUid = "F4.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .take(2)
        .collect();
    assert_eq!(names.len(), 2);
    // Two uprights of the post, 30 behind the plane and 10 apart.
    for (name, y) in names.iter().zip([0.0, 10.0]) {
        doc.kernel().edge_curves.borrow_mut().insert(
            name.clone(),
            CurveGeometry::Line {
                start: [50.0, y, 0.0],
                end: [50.0, y, 40.0],
            },
        );
    }
    draw_front(&mut doc);
    let id = section(&mut doc, json!({}));
    let add = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": id,
                     "type": "linear", "along": "horizontal",
                     "picks": [{"body": "F4.b0", "edge": names[0]},
                               {"body": "F4.b0", "edge": names[1]}]});
    let dimension = command(&mut doc, add.clone())["annotation"].clone();
    let shown = |doc: &Document<MockKernel>| {
        sheet(doc)["annotations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["id"] == dimension)
            .cloned()
            .unwrap()
    };
    let whole = shown(&doc);
    assert_eq!(whole["broken"], false, "{whole}");
    assert!(near(whole["value"].as_f64().unwrap(), 10.0), "{whole}");

    set_depth(&mut doc, id, json!(20));
    let broken = shown(&doc);
    assert_eq!(broken["broken"], true, "{broken}");
    let why = "beyond the section's depth";
    assert!(
        broken["error"].as_str().is_some_and(|e| e.contains(why)),
        "{broken}"
    );
    let error = refused(&mut doc, add);
    assert!(error.contains(why), "{error}");

    // The depth removed: as it was.
    set_depth(&mut doc, id, Value::Null);
    assert_eq!(shown(&doc)["broken"], false);
}

/// The sheet's PDF and SVG, and how many lines its DXF has.
fn exported(doc: &mut Document<MockKernel>, name: &str) -> (String, String, usize) {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    let mut files = Vec::new();
    for file in ["sheet.pdf", "sheet.svg", "sheet.dxf"] {
        let path = dir.join(file).to_string_lossy().into_owned();
        command(
            doc,
            json!({"cmd": "export_drawing", "path": path, "drawing": "D1"}),
        );
        files.push(String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned());
    }
    std::fs::remove_dir_all(&dir).ok();
    let entities = files[2].lines().filter(|l| l.trim() == "LINE").count();
    let [pdf, svg, _] = files.try_into().unwrap();
    (pdf, svg, entities)
}

#[test]
fn the_exports_agree_with_the_view() {
    let mut doc = block_and_post();
    let id = section(&mut doc, json!({}));
    let post = above_the_block(&doc, id);
    assert!(!post.is_empty());
    let all = |doc: &Document<MockKernel>| {
        sheet(doc)["groups"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|g| g["items"].as_array().unwrap().clone())
            .filter(|item| item.get("line").is_some())
            .count()
    };
    let n = |v: f64, decimals: usize| trim_number(v, decimals);
    let in_pdf = |(a, b): &Line| {
        format!(
            "{} {} m {} {} l",
            n(a[0], 4),
            n(a[1], 4),
            n(b[0], 4),
            n(b[1], 4)
        )
    };
    let in_svg = |(a, b): &Line| {
        format!(
            r#"<line x1="{}" y1="{}" x2="{}" y2="{}""#,
            n(a[0], 3),
            n(SHEET_HEIGHT - a[1], 3),
            n(b[0], 3),
            n(SHEET_HEIGHT - b[1], 3)
        )
    };
    let (pdf, svg, dxf) = exported(&mut doc, "section-depth-none");
    for line in &post {
        assert!(pdf.contains(&in_pdf(line)), "{line:?}");
        assert!(svg.contains(&in_svg(line)), "{line:?}");
    }
    let drawn = all(&doc);

    // The post gone from each; the depth's own line, which only the
    // selected view shows in the window, in none and on no sheet group.
    set_depth(&mut doc, id, json!(20));
    assert_eq!(depth_lines(&doc, id).len(), 1);
    let gone = drawn - all(&doc);
    assert!(gone >= post.len(), "{gone}");
    let (short_pdf, short_svg, short_dxf) = exported(&mut doc, "section-depth-20");
    for line in &post {
        assert!(!short_pdf.contains(&in_pdf(line)), "{line:?}");
        assert!(!short_svg.contains(&in_svg(line)), "{line:?}");
    }
    assert_eq!(dxf - short_dxf, gone);
    assert_eq!(
        svg.matches("<line ").count() - short_svg.matches("<line ").count(),
        gone
    );
}
