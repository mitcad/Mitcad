// SPDX-License-Identifier: MIT
//! Align picked at the preview's points (mitcad#7752) with the mock kernel:
//! `build_preview` with `lines` gives seven points on the first member's
//! section (`align_points`), and the alignment a point names puts that very
//! point of the section on the line, in the preview and as placed, whatever
//! the line's direction, Rotate, Flip and Chain. A shown sketch stays shown
//! through repeated placings with the preference None and hides by hand.

use serde_json::{Value, json};

use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, UsedSketchHiding};
use mitcad_model_build::prelude::*;
use mitcad_model_tests_support::test_library::*;

const ALIGNS: [&str; 7] = [
    "center",
    "above",
    "below",
    "left_above",
    "right_above",
    "left_below",
    "right_below",
];

/// An L of two lines on XY, its uid: `c4` from (0, 0) to (1000, 0), or the
/// other way when `reversed`, and `c5` from (1000, 0) to (1000, 600).
fn corner(doc: &mut Document<MockKernel>, reversed: bool) -> String {
    let (start, end) = if reversed { ("p2", "p1") } else { ("p1", "p2") };
    let def = json!({"type": "sketch", "plane": "xy", "entities": [
        {"id": "p1", "type": "point", "at": [0, 0]},
        {"id": "p2", "type": "point", "at": [1000, 0]},
        {"id": "p3", "type": "point", "at": [1000, 600]},
        {"id": "c4", "type": "line", "start": start, "end": end},
        {"id": "c5", "type": "line", "start": "p2", "end": "p3"}]});
    command(doc, json!({"cmd": "add_feature", "def": def})).unwrap()["uid"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// `build_place`'s fields: a 20 x 40 section along the first line.
fn fields(sketch: &str, align: &str, rotate: i32, flip: bool, chain: bool) -> Value {
    json!({"part": part("p20x40"), "rotate": format!("{rotate} deg"), "flip": flip,
           "lines": {"curves": [{"sketch": sketch, "curve": "c4"}], "align": align,
                     "chain": chain}})
}

fn preview(doc: &Document<MockKernel>, mut fields: Value) -> Value {
    fields["query"] = json!("build_preview");
    let answer = query(doc, fields);
    assert_eq!(answer["problems"], json!([]), "{answer}");
    answer["lines"].clone()
}

fn vector(value: &Value) -> [f64; 3] {
    std::array::from_fn(|i| {
        value[i]
            .as_f64()
            .unwrap_or_else(|| panic!("no vector: {value}"))
    })
}

/// Where the point `align` names is on the first member's section: across
/// its width (x) and its height (y), from its middle.
fn on_section(lines: &Value, align: &str) -> [f64; 2] {
    let points = lines["align_points"].as_array().unwrap();
    assert_eq!(points.len(), ALIGNS.len(), "{points:?}");
    let point = points.iter().find(|p| p["align"] == align).unwrap();
    let frame = &lines["frames"][0];
    let (at, origin) = (vector(&point["at"]), vector(&frame["origin"]));
    let along = |axis: &str| -> f64 {
        let axis = vector(&frame[axis]);
        (0..3).map(|i| (at[i] - origin[i]) * axis[i]).sum()
    };
    let length = lines["lengths"][0].as_f64().unwrap();
    let in_from_end = along("z_axis");
    assert!(in_from_end > 0.0 && in_from_end < length / 2.0, "{point}");
    [along("x_axis"), along("y_axis")]
}

/// How far a point of the section is from the picked line, which is on the
/// design's X axis.
fn off_line(origin: [f64; 3], x: [f64; 3], y: [f64; 3], [across, up]: [f64; 2]) -> f64 {
    let at: [f64; 3] = std::array::from_fn(|i| origin[i] + across * x[i] + up * y[i]);
    at[1].hypot(at[2])
}

#[test]
fn a_picked_point_of_the_section_goes_onto_the_line() {
    for reversed in [false, true] {
        let mut doc = design();
        let s = corner(&mut doc, reversed);
        for rotate in [0, 90, 180, 270] {
            for flip in [false, true] {
                let chain = flip != reversed;
                let shown = if rotate < 180 {
                    "center"
                } else {
                    "right_below"
                };
                let case = format!("{reversed} {rotate} {flip} {chain} {shown}");
                let now = preview(&doc, fields(&s, shown, rotate, flip, chain));
                assert_eq!(now["count"], if chain { 2 } else { 1 }, "{case}");
                let mut places: Vec<[f64; 2]> = Vec::new();
                for align in ALIGNS {
                    let point = on_section(&now, align);
                    // The middle, a side's middle or a corner of 20 x 40.
                    let halves = [point[0].abs() / 10.0, point[1].abs() / 20.0];
                    assert!(
                        halves.iter().all(|h| h.min((h - 1.0).abs()) < 1e-6),
                        "{case} {align}: {point:?}"
                    );
                    let sides = match align {
                        "center" => 0.0,
                        "above" | "below" => 1.0,
                        _ => 2.0,
                    };
                    assert!(
                        (halves[0] + halves[1] - sides).abs() < 1e-6,
                        "{case} {align}"
                    );
                    assert!(
                        places
                            .iter()
                            .all(|p| (p[0] - point[0]).hypot(p[1] - point[1]) > 1.0),
                        "{case} {align}: two at {point:?}"
                    );
                    places.push(point);
                    // Picked: the same point of the section on the line.
                    let then = preview(&doc, fields(&s, align, rotate, flip, chain));
                    let frame = &then["frames"][0];
                    let off = off_line(
                        vector(&frame["origin"]),
                        vector(&frame["x_axis"]),
                        vector(&frame["y_axis"]),
                        point,
                    );
                    assert!(off < 1e-6, "{case} {align}: {off} off the line");
                }
            }
        }
    }
}

#[test]
fn a_picked_point_is_on_the_line_as_placed_and_after_undo_and_redo() {
    let mut doc = design();
    let s = corner(&mut doc, true);
    let now = preview(&doc, fields(&s, "center", 90, true, true));
    for align in ALIGNS {
        let point = on_section(&now, align);
        let answer = place(&mut doc, fields(&s, align, 90, true, true));
        all_ok(&doc);
        let member = component(&json!({"component": answer["members"][0]}));
        let off = |doc: &Document<MockKernel>| {
            let placed = doc.path_transform(&doc.placed_in_host(member).unwrap());
            let axis = |v| placed.apply_vector(v);
            off_line(
                placed.translation,
                axis([1.0, 0.0, 0.0]),
                axis([0.0, 1.0, 0.0]),
                point,
            )
        };
        assert!(off(&doc) < 1e-6, "{align}: {} off the line", off(&doc));
        command(&mut doc, json!({"cmd": "undo"})).unwrap();
        assert!(doc.build_parts_info().is_empty());
        command(&mut doc, json!({"cmd": "redo"})).unwrap();
        assert!(off(&doc) < 1e-6, "{align}: {} after redo", off(&doc));
        command(&mut doc, json!({"cmd": "undo"})).unwrap();
    }
}

#[test]
fn a_shown_sketch_stays_shown_through_repeated_placings_with_none() {
    let mut doc = design();
    doc.set_used_sketch_hiding(UsedSketchHiding::None);
    let s = corner(&mut doc, false);
    let uid = s.parse().unwrap();
    for curve in ["c4", "c5"] {
        let mut placing = fields(&s, "left_above", 0, false, false);
        placing["lines"]["curves"][0]["curve"] = json!(curve);
        place(&mut doc, placing);
        assert_eq!(doc.feature_shown(uid), Some(true), "after {curve}");
    }
    doc.set_feature_visible(uid, false).unwrap();
    assert_eq!(doc.feature_shown(uid), Some(false));
}
