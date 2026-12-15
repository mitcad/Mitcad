// SPDX-License-Identifier: MIT
//! Breaks in line with the parent (mitcad#4712, GitHub #1609) on the mock
//! kernel: a long bar's front view broken across its length, and the
//! projected views above it and beside it, in third and first angle.
//!
//! - Inherit Break: a projected view added in line with its parent takes
//!   the parent's breaks across the axis both share, with their gap, and
//!   follows them when they are added, edited or removed; the other
//!   axis's breaks stay the parent's own. A view without the setting (a
//!   design file written before) keeps its full length; turned off, the
//!   bands it took stay as its own. The setting is saved only where it is
//!   on and read back.
//! - A break of its own across the shared axis makes it break on its own,
//!   the bands it took kept (refused with Inherit Break on in the same
//!   command);
//!   Inherit Break is refused for a view that cannot take them.
//! - A break's sides are edited by number (view millimetres), an
//!   overlapping band refused, and kept through save and reopen.
//! - A Break's click on a view in line with a broken parent snaps to the
//!   parent's band sides (near where this view shows them or near the
//!   parent's break line), and a band on both sides takes the parent's
//!   gap; then the grid while Snap to Grid is on; other line tools' snaps
//!   are unchanged.

use serde_json::{Value, json};

use mitcad_model::Document;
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

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("not a number: {value}"))
}

fn point(value: &Value) -> [f64; 2] {
    [number(&value[0]), number(&value[1])]
}

fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    let answer = query(doc, json!({"query": "drawing", "drawing": "D1"}));
    answer["sheets"][0]["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}: {answer}"))
}

/// A view's box on the sheet: its lower left and upper right corners.
fn sheet_box(doc: &Document<MockKernel>, id: u64) -> [[f64; 2]; 2] {
    let v = view(doc, id);
    assert!(v["box"].is_array(), "view {id} has no box: {v}");
    [point(&v["box"][0]), point(&v["box"][1])]
}

fn place(doc: &Document<MockKernel>, id: u64) -> [f64; 2] {
    point(&view(doc, id)["place"])
}

/// A bar 120 mm long, 20 by 20, its front view at 1:1 on an A3 sheet of
/// the projection method given.
fn long_bar(projection: &str) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 120, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_sheet", "drawing": "D1", "projection": projection}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [180, 150], "scale": "1:1"}),
    );
    doc
}

/// A projected view of the front view on a side, with Inherit Break as
/// asked (left out: the default).
fn projected(doc: &mut Document<MockKernel>, side: &str, inherit: Option<bool>) -> u64 {
    let mut add = json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected",
                         "parent": 1, "side": side});
    if let Some(on) = inherit {
        add["inherit_breaks"] = json!(on);
    }
    command(doc, add)["view"].as_u64().unwrap()
}

/// The front view's sheet points a fraction `a` and `b` of the way across
/// its box along `axis`, at the middle of the other axis.
fn across(doc: &Document<MockKernel>, axis: usize, a: f64, b: f64) -> ([f64; 2], [f64; 2]) {
    let [lo, hi] = sheet_box(doc, 1);
    let mut from = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    let mut to = from;
    from[axis] = lo[axis] + a * (hi[axis] - lo[axis]);
    to[axis] = lo[axis] + b * (hi[axis] - lo[axis]);
    (from, to)
}

fn add_break(
    doc: &mut Document<MockKernel>,
    id: u64,
    direction: &str,
    from: [f64; 2],
    to: [f64; 2],
) {
    command(
        doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
               "add_break": {"direction": direction, "from": from, "to": to}}),
    );
}

/// Whether two views' boxes span the same along a sheet axis.
fn same_span(doc: &Document<MockKernel>, a: u64, b: u64, axis: usize) -> bool {
    let (p, q) = (sheet_box(doc, a), sheet_box(doc, b));
    near(p[0][axis], q[0][axis]) && near(p[1][axis], q[1][axis])
}

fn span(doc: &Document<MockKernel>, id: u64, axis: usize) -> f64 {
    let [lo, hi] = sheet_box(doc, id);
    hi[axis] - lo[axis]
}

/// How many objects of a saved design carry `inherit_breaks`, and how many
/// of them with it on.
fn inherit_keys(value: &Value) -> (usize, usize) {
    match value {
        Value::Object(map) => {
            let mut out = match map.get("inherit_breaks") {
                Some(Value::Bool(true)) => (1, 1),
                Some(_) => (1, 0),
                None => (0, 0),
            };
            for v in map.values() {
                let (a, b) = inherit_keys(v);
                out = (out.0 + a, out.1 + b);
            }
            out
        }
        Value::Array(items) => items
            .iter()
            .map(inherit_keys)
            .fold((0, 0), |s, (a, b)| (s.0 + a, s.1 + b)),
        _ => (0, 0),
    }
}

#[test]
fn views_in_line_take_their_parents_breaks_in_both_projection_methods() {
    for projection in ["third_angle", "first_angle"] {
        let mut doc = long_bar(projection);
        let above = projected(&mut doc, "above", None);
        let beside = projected(&mut doc, "right", None);
        for id in [above, beside] {
            let v = view(&doc, id);
            assert_eq!(v["can_inherit_breaks"], true, "{projection}: {v}");
            assert_eq!(v["inherit_breaks"], true, "{projection}: {v}");
        }
        let long = span(&doc, 1, 0);
        // A break across the bar's length: the view above, which shares
        // the front's x, is as short and lines up; the one beside does not
        // take it.
        let (from, to) = across(&doc, 0, 0.3, 0.6);
        add_break(&mut doc, 1, "horizontal", from, to);
        assert!(span(&doc, 1, 0) < long - 20.0, "{projection}: not shorter");
        assert!(
            same_span(&doc, 1, above, 0),
            "{projection}: above not in line"
        );
        let v = view(&doc, above);
        assert_eq!(v["breaks"], json!([]), "{projection}: {v}");
        assert_eq!(
            v["inherited_breaks"].as_array().unwrap().len(),
            1,
            "{projection}: {v}"
        );
        assert!(near(number(&v["inherited_breaks"][0]["gap"]), 6.0), "{v}");
        assert_eq!(
            view(&doc, beside)["inherited_breaks"],
            json!([]),
            "{projection}"
        );
        assert!(same_span(&doc, 1, beside, 1), "{projection}");
        // A break across its height: the view beside, which shares the
        // front's y, takes that one.
        let tall = span(&doc, 1, 1);
        let (from, to) = across(&doc, 1, 0.3, 0.7);
        add_break(&mut doc, 1, "vertical", from, to);
        assert!(span(&doc, 1, 1) < tall - 1.0, "{projection}: not lower");
        assert!(
            same_span(&doc, 1, beside, 1),
            "{projection}: beside not in line"
        );
        assert_eq!(
            view(&doc, beside)["inherited_breaks"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            view(&doc, above)["inherited_breaks"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        // The parent's break edited by number, with another gap: the view
        // above follows.
        let parent = view(&doc, 1);
        let band = parent["breaks"]
            .as_array()
            .unwrap()
            .iter()
            .position(|b| b["direction"] == "horizontal")
            .unwrap();
        let start = number(&parent["breaks"][band]["from"]);
        command(
            &mut doc,
            json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
                   "edit_break": {"index": band, "to": start + 10.0, "gap": 4}}),
        );
        assert!(
            same_span(&doc, 1, above, 0),
            "{projection}: not following the edit"
        );
        let inherited = view(&doc, above)["inherited_breaks"][0].clone();
        assert!(near(number(&inherited["to"]), start + 10.0), "{inherited}");
        assert!(near(number(&inherited["gap"]), 4.0), "{inherited}");
        // Removed: both full length again.
        command(
            &mut doc,
            json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "breaks": []}),
        );
        assert!(near(span(&doc, 1, 0), long), "{projection}");
        assert!(same_span(&doc, 1, above, 0), "{projection}");
        assert!(same_span(&doc, 1, beside, 1), "{projection}");
        assert_eq!(view(&doc, above)["inherited_breaks"], json!([]));
    }
}

#[test]
fn inherit_break_is_saved_where_on_and_turning_it_off_keeps_the_bands() {
    let mut doc = long_bar("third_angle");
    let inheriting = projected(&mut doc, "above", None);
    // As a view of a design file written before has it: off.
    let independent = projected(&mut doc, "below", Some(false));
    let long = span(&doc, 1, 0);
    let (from, to) = across(&doc, 0, 0.2, 0.5);
    add_break(&mut doc, 1, "horizontal", from, to);
    assert!(same_span(&doc, 1, inheriting, 0));
    assert!(
        near(span(&doc, independent, 0), long),
        "the old view keeps its length"
    );
    assert_eq!(view(&doc, independent)["inherit_breaks"], false);
    // Saved only where it is on, and read back.
    let saved = doc.to_json();
    let (keys, on) = inherit_keys(&serde_json::from_str(&saved).unwrap());
    assert_eq!((keys, on), (1, 1), "{saved}");
    // Its bodies built again, as the other reopened designs' are, so that
    // the views are drawn.
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(view(&opened, inheriting)["inherit_breaks"], true);
    assert_eq!(view(&opened, independent)["inherit_breaks"], false);
    assert!(same_span(&opened, 1, inheriting, 0));
    assert!(near(span(&opened, independent, 0), long));
    // Turned on for the old view: it takes the parent's break.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": independent,
               "inherit_breaks": true}),
    );
    assert!(same_span(&doc, 1, independent, 0));
    // Turned off: the band it took is its own, the view as it was; the
    // parent's later change no longer moves it.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": inheriting,
               "inherit_breaks": false}),
    );
    let v = view(&doc, inheriting);
    assert_eq!(v["inherit_breaks"], false, "{v}");
    assert_eq!(v["inherited_breaks"], json!([]), "{v}");
    assert_eq!(v["breaks"].as_array().unwrap().len(), 1, "{v}");
    assert!(same_span(&doc, 1, inheriting, 0));
    let short = span(&doc, inheriting, 0);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "breaks": []}),
    );
    assert!(near(span(&doc, inheriting, 0), short));
    assert!(near(span(&doc, independent, 0), long));
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(same_span(&doc, 1, independent, 0));
}

#[test]
fn own_breaks_across_the_shared_axis_make_a_view_break_on_its_own() {
    let mut doc = long_bar("third_angle");
    let above = projected(&mut doc, "above", None);
    let [lo, hi] = sheet_box(&doc, above);
    let middle = (lo[1] + hi[1]) / 2.0;
    // The other way is its own while it inherits.
    let x = (lo[0] + hi[0]) / 2.0;
    let c = lo[1] + 0.3 * (hi[1] - lo[1]);
    let d = lo[1] + 0.6 * (hi[1] - lo[1]);
    add_break(&mut doc, above, "vertical", [x, c], [x, d]);
    let v = view(&doc, above);
    assert_eq!(v["breaks"].as_array().unwrap().len(), 1, "{v}");
    assert_eq!(v["inherit_breaks"], true, "{v}");
    // The parent broken near its left end: the view above takes it.
    let (from, to) = across(&doc, 0, 0.1, 0.2);
    add_break(&mut doc, 1, "horizontal", from, to);
    assert!(same_span(&doc, 1, above, 0));
    let [lo, hi] = sheet_box(&doc, above);
    let a = lo[0] + 0.6 * (hi[0] - lo[0]);
    let b = lo[0] + 0.8 * (hi[0] - lo[0]);
    // A break of its own across the shared axis asked together with
    // Inherit Break on: refused.
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": above, "inherit_breaks": true,
               "add_break": {"direction": "horizontal", "from": [a, middle], "to": [b, middle]}}),
    );
    assert!(error.contains("Inherit Break"), "{error}");
    // Alone, as the Break tool asks it: the view breaks on its own from
    // now on, the parent's band it took kept as its own beside the new one
    // and the other way's.
    add_break(&mut doc, above, "horizontal", [a, middle], [b, middle]);
    let v = view(&doc, above);
    assert_eq!(v["inherit_breaks"], false, "{v}");
    assert_eq!(v["inherited_breaks"], json!([]), "{v}");
    assert_eq!(v["breaks"].as_array().unwrap().len(), 3, "{v}");
    assert!(span(&doc, above, 0) < span(&doc, 1, 0) - 10.0, "{v}");
    // The parent's band removed: the view keeps its own.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "breaks": []}),
    );
    assert_eq!(view(&doc, above)["breaks"].as_array().unwrap().len(), 3);
    command(&mut doc, json!({"cmd": "undo"}));
    // On again, its own across the shared axis give way to the parent's.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": above, "inherit_breaks": true}),
    );
    let v = view(&doc, above);
    assert_eq!(v["breaks"].as_array().unwrap().len(), 1, "{v}");
    assert_eq!(v["breaks"][0]["direction"], "vertical", "{v}");
    assert!(same_span(&doc, 1, above, 0));
    // Not for a base view, a view from a corner or one out of line.
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "inherit_breaks": true}),
    );
    assert!(error.contains("in line with its parent"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "above_right", "inherit_breaks": true}),
    );
    assert!(error.contains("in line with its parent"), "{error}");
    let corner = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "above_right"}),
    )["view"]
        .as_u64()
        .unwrap();
    let v = view(&doc, corner);
    assert_eq!(v["can_inherit_breaks"], false, "{v}");
    assert_eq!(v["inherit_breaks"], false, "{v}");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": above, "aligned": false}),
    );
    let v = view(&doc, above);
    assert_eq!(v["can_inherit_breaks"], false, "{v}");
    assert_eq!(v["inherited_breaks"], json!([]), "{v}");
}

#[test]
fn a_breaks_sides_are_edited_by_number_and_kept() {
    let mut doc = long_bar("third_angle");
    let (from, to) = across(&doc, 0, 0.2, 0.3);
    add_break(&mut doc, 1, "horizontal", from, to);
    let (from, to) = across(&doc, 0, 0.6, 0.7);
    add_break(&mut doc, 1, "horizontal", from, to);
    let breaks = view(&doc, 1)["breaks"].clone();
    let first = number(&breaks[0]["from"]);
    let second = number(&breaks[1]["from"]);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "edit_break": {"index": 0, "from": first - 2.5, "to": first + 7.5}}),
    );
    let edited = view(&doc, 1)["breaks"][0].clone();
    assert!(near(number(&edited["from"]), first - 2.5), "{edited}");
    assert!(near(number(&edited["to"]), first + 7.5), "{edited}");
    // Overlapping the other, backwards, or a break it does not have:
    // refused, nothing changed.
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "edit_break": {"index": 0, "to": second + 1.0}}),
    );
    assert!(error.contains("overlap"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "edit_break": {"index": 1, "to": second - 1.0}}),
    );
    assert!(error.contains("before its end"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "edit_break": {"index": 2, "from": 0}}),
    );
    assert!(error.contains("no such break"), "{error}");
    assert_eq!(view(&doc, 1)["breaks"][0], edited);
    // Through save and reopen.
    let opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    assert_eq!(view(&opened, 1)["breaks"], view(&doc, 1)["breaks"]);
}

#[test]
fn a_breaks_clicks_snap_to_the_parents_band_sides_then_the_grid() {
    let mut doc = long_bar("third_angle");
    let above = projected(&mut doc, "above", Some(false));
    let (from, to) = across(&doc, 0, 0.3, 0.6);
    add_break(&mut doc, 1, "horizontal", from, to);
    // The parent's band with a gap of its own.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "edit_break": {"index": 0, "gap": 4}}),
    );
    let band = view(&doc, 1)["breaks"][0].clone();
    let (start, end) = (number(&band["from"]), number(&band["to"]));
    let p = place(&doc, 1);
    let c = place(&doc, above);
    assert!(near(c[0], p[0]), "in line: {c:?} {p:?}");
    let [lo, hi] = sheet_box(&doc, above);
    let y = (lo[1] + hi[1]) / 2.0;
    let pick = |doc: &Document<MockKernel>, x: f64, direction: Option<&str>| {
        let mut q = json!({"query": "drawing_pick", "drawing": "D1", "view": above,
                           "at": [x, y], "want": "snap"});
        if let Some(d) = direction {
            q["break"] = json!(d);
        }
        query(doc, q)
    };
    // Near where this view shows the band's start: that side.
    let answer = pick(&doc, c[0] + start + 1.0, Some("horizontal"));
    assert_eq!(answer["seen"], "break_side", "{answer}");
    assert_eq!(answer["pick"]["break_side"]["side"], "start", "{answer}");
    let at_start = point(&answer["at"]);
    assert!(near(at_start[0], c[0] + start), "{answer}");
    // Near the parent's break line on the far side of its gap: the band's
    // end, where this view (unbroken) shows it. The parent closes its band
    // toward its origin: from the band's start beyond it, to its end
    // before it.
    let line = if start >= 0.0 {
        p[0] + start + 4.0
    } else {
        p[0] + end
    };
    let answer = pick(&doc, line + 0.5, Some("horizontal"));
    assert_eq!(answer["pick"]["break_side"]["side"], "end", "{answer}");
    let at_end = point(&answer["at"]);
    assert!(near(at_end[0], c[0] + end), "{answer}");
    // A vertical break does not take the horizontal band's sides.
    let answer = pick(&doc, c[0] + start + 1.0, Some("vertical"));
    assert_ne!(answer["seen"], "break_side", "{answer}");
    // Without the Break's direction (another line tool): no band sides.
    let answer = pick(&doc, c[0] + start + 1.0, None);
    assert_ne!(answer["seen"], "break_side", "{answer}");
    // A band on both sides takes the parent's gap: the views line up.
    add_break(&mut doc, above, "horizontal", at_start, at_end);
    let own = view(&doc, above)["breaks"][0].clone();
    assert!(near(number(&own["from"]), start), "{own}");
    assert!(near(number(&own["to"]), end), "{own}");
    assert!(near(number(&own["gap"]), 4.0), "{own}");
    assert!(same_span(&doc, 1, above, 0));
    // Far from the band and the view's points: on the sheet's grid along
    // the direction while Snap to Grid is on (as `drawing_snap`'s `along`,
    // mitcad#4635), nothing while it is off.
    let far = |doc: &Document<MockKernel>| {
        let q = json!({"query": "drawing_pick", "drawing": "D1", "view": above,
                       "at": [c[0] + 1.3, hi[1] + 40.0], "want": "snap",
                       "break": "horizontal"});
        query(doc, q)
    };
    assert!(far(&doc)["pick"].is_null(), "{}", far(&doc));
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "grid": 5, "snap_grid": true}),
    );
    let answer = far(&doc);
    assert_eq!(answer["seen"], "grid", "{answer}");
    let at = point(&answer["at"]);
    let steps = at[0] / 5.0;
    assert!(near(steps, steps.round()), "{answer}");
    assert!((at[0] - (c[0] + 1.3)).abs() <= 2.5 + 1e-9, "{answer}");
    assert!(near(at[1], hi[1] + 40.0), "{answer}");
}
