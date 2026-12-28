// SPDX-License-Identifier: MIT
//! Weld symbols proposed from BUILD's joints on a drawing's view
//! (mitcad#2350) with the mock kernel: a two-member frame, a profile's end
//! on another's side (a T), gets one fillet weld all around on an edge of
//! the joint, keyed by the joint; proposing again keeps it as edited and
//! adds nothing, a deleted one comes back with the weld asked for, and
//! the members asked for are checked. Members crossing side by side
//! (mitcad#2379) get a fillet all around where they touch; a joint whose
//! members touch along no edge is skipped in words naming it. On a section
//! a member left whole has its joint's weld in front of the plane too
//! (mitcad#7008).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_build::prelude::*;
use mitcad_model_tests_support::test_library::*;

/// The corners of a 30 x 30 profile's section, round its axis.
const SECTION: [[f64; 2]; 4] = [[-15.0, -15.0], [15.0, -15.0], [15.0, 15.0], [-15.0, 15.0]];

/// The named edges of a placed part's body.
fn edge_names(doc: &Document<MockKernel>, part: ComponentUid) -> Vec<String> {
    let body: BodyUid = format!("{}.b0", derived(doc, part)).parse().unwrap();
    doc.kernel()
        .edges(doc.body_shape(body).expect("the part's body"))
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect()
}

/// Whether an edge of a derived part lies round its end A: between a side
/// and the end face, which the derived part names `end_a` when its end is
/// square (`derived_part.rs`, `end_faces`), else its source's `start`.
fn round_end_a(edge: &str) -> bool {
    edge.contains(":side") && (edge.contains(":end_a") || edge.contains(":start"))
}

/// A post 1000 long and a rail 300 long whose end A stands on the post's
/// side half way up (a T joint); the kernel lists the post's four long
/// edges and the rail's four edges round its end A (in the parts' own
/// coordinates, their axes along z). Returns the document, the post and the
/// rail.
fn t_joint() -> (Document<MockKernel>, Value, Value) {
    let mut doc = design();
    let post = first(&mut doc, "p30", [0.0; 3], 1000.0);
    let pd = derived(&doc, component(&post));
    let rail = place(
        &mut doc,
        json!({"part": {"source": "S1"},
               "at": {"occurrence": post["occurrence"],
                      "geometry": {"mount": format!("{pd}:mount(slot_x+_1)")},
                      "offset": 500.0},
               "length": 300}),
    );
    all_ok(&doc);
    doc.kernel().lists_geometry.set(true);
    let long: Vec<String> = edge_names(&doc, component(&post))
        .into_iter()
        .filter(|name| name.matches(":side").count() == 2)
        .collect();
    let end_a: Vec<String> = edge_names(&doc, component(&rail))
        .into_iter()
        .filter(|name| round_end_a(name))
        .collect();
    assert_eq!(long.len(), 4, "{long:?}");
    assert_eq!(end_a.len(), 4, "{end_a:?}");
    {
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        for (k, name) in long.iter().enumerate() {
            let [x, y] = SECTION[k];
            curves.insert(
                name.clone(),
                CurveGeometry::Line {
                    start: [x, y, 0.0],
                    end: [x, y, 1000.0],
                },
            );
        }
        for (k, name) in end_a.iter().enumerate() {
            let ([x0, y0], [x1, y1]) = (SECTION[k], SECTION[(k + 1) % 4]);
            curves.insert(
                name.clone(),
                CurveGeometry::Line {
                    start: [x0, y0, 0.0],
                    end: [x1, y1, 0.0],
                },
            );
        }
    }
    (doc, post, rail)
}

/// The [`t_joint`] with a drawing of the design, its front view at 1:10.
fn frame() -> (Document<MockKernel>, Value, Value) {
    let (mut doc, post, rail) = t_joint();
    front_view(&mut doc);
    (doc, post, rail)
}

/// A drawing of the design with its front view at 1:10.
fn front_view(doc: &mut Document<MockKernel>) {
    command(doc, json!({"cmd": "add_drawing", "size": "A3"})).unwrap();
    command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [200, 150], "scale": "1:10"}),
    )
    .unwrap();
}

/// Every edge of a placed part's body as a 30 x 30 bar `length` long in
/// its own coordinates (its axis along z, end A at `from`): its four long
/// edges at the section's corners, the edges round each end the section's
/// outline there.
fn bar_edges(doc: &Document<MockKernel>, part: ComponentUid, length: f64, from: f64) {
    let names = edge_names(doc, part);
    let mut curves = doc.kernel().edge_curves.borrow_mut();
    let (mut long, mut end_a, mut end_b) = (0, 0, 0);
    for name in names {
        let curve = if name.matches(":side").count() == 2 {
            let [x, y] = SECTION[long % 4];
            long += 1;
            CurveGeometry::Line {
                start: [x, y, from],
                end: [x, y, from + length],
            }
        } else if name.contains(":side") {
            let (k, z) = if round_end_a(&name) {
                end_a += 1;
                (end_a - 1, from)
            } else {
                end_b += 1;
                (end_b - 1, from + length)
            };
            let ([x0, y0], [x1, y1]) = (SECTION[k % 4], SECTION[(k + 1) % 4]);
            CurveGeometry::Line {
                start: [x0, y0, z],
                end: [x1, y1, z],
            }
        } else {
            continue;
        };
        curves.insert(name, curve);
    }
    assert_eq!((long, end_a), (4, 4), "{part}");
}

/// A post 1000 long and a rail 300 long beside it, across it half way up
/// (a `cross` joint: the rail's side on the post's side, mitcad#2379);
/// both bodies' edges listed as bars, the rail's `shift` along its own
/// axis (beyond the post: the members touch along no edge); a drawing
/// with its front view at 1:10. Returns the document, the post and the
/// rail.
fn crossing(shift: f64) -> (Document<MockKernel>, Value, Value) {
    let mut doc = design();
    let post = first(&mut doc, "p30", [0.0; 3], 1000.0);
    let rail = place(
        &mut doc,
        json!({"part": {"source": "S1"},
               "at": {"geometry": "xz", "point": [30, 0, 500]}, "length": 300}),
    );
    all_ok(&doc);
    doc.kernel().lists_geometry.set(true);
    bar_edges(&doc, component(&post), 1000.0, 0.0);
    bar_edges(&doc, component(&rail), 300.0, shift);
    front_view(&mut doc);
    (doc, post, rail)
}

fn welds(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| a["type"] == "weld")
        .cloned()
        .collect()
}

fn propose(doc: &mut Document<MockKernel>, extra: Value) -> Value {
    let mut asked = json!({"cmd": "propose_drawing_welds", "drawing": "D1", "view": 1});
    for (key, value) in extra.as_object().unwrap() {
        asked[key] = value.clone();
    }
    command(doc, asked).unwrap_or_else(|e| panic!("propose_drawing_welds: {e}"))
}

#[test]
fn a_t_joint_gets_a_fillet_weld_all_around_on_its_edge() {
    let (mut doc, post, rail) = frame();
    let answer = propose(&mut doc, json!({}));
    assert_eq!(
        answer["annotations"].as_array().unwrap().len(),
        1,
        "{answer}"
    );
    assert_eq!(answer["skipped"], json!([]), "{answer}");
    let id = answer["annotations"][0].as_u64().unwrap();
    let undo = query(&doc, json!({"query": "document"}))["undo"].clone();
    assert_eq!(undo, format!("Propose weld symbol {id} in Drawing1"));
    let found = welds(&doc);
    assert_eq!(found.len(), 1);
    let weld = &found[0];
    assert_eq!(weld["weld"]["arrow_side"]["symbol"], "fillet");
    assert_eq!(
        weld["weld"]["all_around"], true,
        "the end's outline closes: {weld}"
    );
    assert_eq!(
        weld["weld"]["joint"],
        format!("{}:end_a|{}:slot_x+_1", component(&rail), component(&post))
    );
    // On an edge of the rail's end, where the rail's occurrence places it.
    let picked = weld["picks"][0]["edge"].as_str().unwrap();
    assert!(round_end_a(picked), "{picked}");
    assert_eq!(weld["picks"][0]["occurrence"], rail["occurrence"]);
    assert_eq!(weld["label"], "fillet (arrow side) / all around");
}

#[test]
fn a_member_picked_on_the_view_chooses_its_joints() {
    let (mut doc, post, rail) = frame();
    // A second rail on the post's other side: a joint that is not picked.
    doc.kernel().lists_geometry.set(false);
    let pd = derived(&doc, component(&post));
    place(
        &mut doc,
        json!({"part": {"source": "S1"},
               "at": {"occurrence": post["occurrence"],
                      "geometry": {"mount": format!("{pd}:mount(slot_x-_1)")},
                      "offset": 500.0},
               "length": 300}),
    );
    all_ok(&doc);
    doc.kernel().lists_geometry.set(true);
    assert_eq!(doc.build_junctions(None).len(), 2);
    let body = format!("{}.b0", derived(&doc, component(&rail)));
    let edge = edge_names(&doc, component(&rail))
        .into_iter()
        .find(|name| round_end_a(name))
        .unwrap();
    let answer = propose(
        &mut doc,
        json!({"picks": [{"body": body, "occurrence": rail["occurrence"], "edge": edge}]}),
    );
    assert_eq!(
        answer["annotations"].as_array().unwrap().len(),
        1,
        "{answer}"
    );
    assert_eq!(answer["skipped"], json!([]), "{answer}");
    assert_eq!(
        welds(&doc)[0]["weld"]["joint"],
        format!("{}:end_a|{}:slot_x+_1", component(&rail), component(&post))
    );
    let error = command(
        &mut doc,
        json!({"cmd": "propose_drawing_welds", "drawing": "D1", "view": 1, "picks": []}),
    )
    .unwrap_err();
    assert!(error.contains("pick the members"), "{error}");
}

#[test]
fn proposing_again_keeps_edited_welds_and_brings_back_deleted_ones() {
    let (mut doc, post, _) = frame();
    let id = propose(&mut doc, json!({}))["annotations"][0]
        .as_u64()
        .unwrap();
    // Edited: a 4 mm throat with a process number.
    let mut edited = welds(&doc)[0]["weld"].clone();
    edited["arrow_side"]["size"] = json!(4.0);
    edited["tail"] = json!("135");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "weld": edited}),
    )
    .unwrap();
    let again = propose(&mut doc, json!({}));
    assert_eq!(again["annotations"], json!([]), "{again}");
    assert_eq!(again["removed"], json!([]), "{again}");
    let found = welds(&doc);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0]["weld"]["arrow_side"]["size"], 4.0);
    assert_eq!(found[0]["weld"]["tail"], "135");
    // Deleted, then proposed again for the post's joints with the weld
    // asked for: all around still added where the joint closes.
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_annotation", "drawing": "D1", "annotation": id}),
    )
    .unwrap();
    assert!(welds(&doc).is_empty());
    let back = propose(
        &mut doc,
        json!({"members": [post["component"]],
               "weld": {"arrow_side": {"symbol": "fillet", "size": 3}, "tail": "141"}}),
    );
    assert_eq!(back["annotations"].as_array().unwrap().len(), 1, "{back}");
    let found = welds(&doc);
    assert_eq!(found[0]["weld"]["arrow_side"]["size"], 3.0);
    assert_eq!(found[0]["weld"]["tail"], "141");
    assert_eq!(found[0]["weld"]["all_around"], true);
    // No members is refused; a weld that cannot be too.
    let error = command(
        &mut doc,
        json!({"cmd": "propose_drawing_welds", "drawing": "D1", "view": 1, "members": []}),
    )
    .unwrap_err();
    assert!(error.contains("members"), "{error}");
    let error = command(
        &mut doc,
        json!({"cmd": "propose_drawing_welds", "drawing": "D1", "view": 1,
               "weld": {"tail": "141"}}),
    )
    .unwrap_err();
    assert!(error.contains("arrow side"), "{error}");
}

/// Members crossing side by side (mitcad#2379) share no edge: the weld
/// goes where they touch, a fillet all around the contact (the rail's
/// edges along the post's side and the post's edges across the rail's
/// close round it), its arrow on an edge of one of them there.
#[test]
fn members_crossing_side_by_side_get_a_fillet_all_around_where_they_touch() {
    let (mut doc, post, rail) = crossing(0.0);
    let junctions = doc.build_junctions(None);
    assert_eq!(junctions.len(), 1, "{junctions:?}");
    assert_eq!(junctions[0].kind, "cross");
    let answer = propose(&mut doc, json!({}));
    assert_eq!(answer["skipped"], json!([]), "{answer}");
    assert_eq!(
        answer["annotations"].as_array().unwrap().len(),
        1,
        "{answer}"
    );
    let found = welds(&doc);
    assert_eq!(found.len(), 1);
    let weld = &found[0];
    assert_eq!(weld["weld"]["arrow_side"]["symbol"], "fillet");
    assert_eq!(
        weld["weld"]["all_around"], true,
        "the contact's outline closes: {weld}"
    );
    assert_eq!(weld["weld"]["joint"], junctions[0].id);
    let picked = weld["picks"][0]["edge"].as_str().unwrap().to_owned();
    let occurrence = &weld["picks"][0]["occurrence"];
    let of = |part: &Value| {
        edge_names(&doc, component(part)).contains(&picked) && *occurrence == part["occurrence"]
    };
    assert!(of(&post) || of(&rail), "{picked} {occurrence}");
    // Proposed again: kept, nothing added.
    let again = propose(&mut doc, json!({}));
    assert_eq!(again["annotations"], json!([]), "{again}");
    assert_eq!(welds(&doc).len(), 1);
}

/// A joint whose members touch along no edge gets no weld: skipped with
/// words naming the joint, its kind and its two members (mitcad#2379).
#[test]
fn a_joint_touching_along_no_edge_is_skipped_in_words_naming_it() {
    let (mut doc, post, rail) = crossing(1000.0);
    let junctions = doc.build_junctions(None);
    assert_eq!(junctions.len(), 1, "{junctions:?}");
    let answer = propose(&mut doc, json!({}));
    assert_eq!(answer["annotations"], json!([]), "{answer}");
    let skipped = answer["skipped"].as_array().unwrap();
    assert_eq!(skipped.len(), 1, "{answer}");
    assert_eq!(skipped[0]["joint"], junctions[0].id);
    let why = skipped[0]["why"].as_str().unwrap();
    let name = |part: &Value| {
        doc.assembly()
            .component(component(part))
            .unwrap()
            .name
            .clone()
    };
    assert!(why.starts_with("the cross joint of "), "{why}");
    assert!(
        why.contains(&name(&post)) && why.contains(&name(&rail)),
        "{why}"
    );
    assert!(why.ends_with("no weld can be placed"), "{why}");
    assert!(welds(&doc).is_empty());
}

/// A section across the rail that keeps its far end takes the T joint's
/// edges away with the post (mitcad#7008): cut, the rail gets no symbol;
/// left whole, it is drawn with those edges and gets one; and none when all
/// of it lies in front of the plane.
#[test]
fn a_member_a_section_leaves_whole_gets_its_joints_weld_in_front_of_the_plane() {
    let (mut doc, _, rail) = t_joint();
    bar_edges(&doc, component(&rail), 300.0, 0.0);
    front_view(&mut doc);
    let place = query(&doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["views"][0]
        ["place"]
        .clone();
    let at = |k: usize| place[k].as_f64().unwrap();
    let body = format!("{}.b0", derived(&doc, component(&rail)));
    // The rail runs from x 15 to 315: across it, and far past its end.
    for (x, placed) in [(100.0, true), (1200.0, false)] {
        let line = [
            [at(0) + x / 10.0, at(1) - 5.0],
            [at(0) + x / 10.0, at(1) + 105.0],
        ];
        let id = command(
            &mut doc,
            json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
                   "at": [330, 150], "line": line, "bounded": false}),
        )
        .unwrap()["view"]
            .clone();
        let cut = propose(&mut doc, json!({"view": id}));
        assert_eq!(cut["annotations"], json!([]), "{cut}");
        let why = cut["skipped"][0]["why"].as_str().unwrap();
        assert!(why.starts_with("the view shows no edge of the "), "{why}");
        command(
            &mut doc,
            json!({"cmd": "edit_drawing_hatch", "drawing": "D1", "view": id, "body": body,
                   "occurrence": rail["occurrence"], "sectioned": false}),
        )
        .unwrap();
        let whole = propose(&mut doc, json!({"view": id}));
        let added = whole["annotations"].as_array().unwrap().len();
        assert_eq!(added, usize::from(placed), "{whole}");
        if placed {
            let found = welds(&doc);
            assert_eq!(found[0]["broken"], false, "{found:?}");
            assert_eq!(found[0]["picks"][0]["occurrence"], rail["occurrence"]);
        }
        // Sectioned again for the next section of the sheet.
        command(
            &mut doc,
            json!({"cmd": "edit_drawing_hatch", "drawing": "D1", "view": id, "body": body,
                   "occurrence": rail["occurrence"], "reset": true}),
        )
        .unwrap();
    }
}
