// SPDX-License-Identifier: MIT
//! Deleting a derived offset's whole result (mitcad#4525, GitHub
//! mitcad/Mitcad#1577): an offset of a chain with a spline (one the sketch
//! computes after every solve) could not be deleted after reopening its
//! sketch, as each of its curves and points was refused alone. Now
//! `sketch.remove` with all of its curves (its results and round corners),
//! with or without their points, deletes them with the offset's record in
//! one undo step; the result does not come back when the source changes,
//! and the source, the other side of a two-sided offset and the sketch's
//! other geometry stay. A part of the result alone is still refused, in
//! words that say how to delete it.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const SELECT_ALL: &str = "select all of the offset's curves";
const CONVERT: &str = "Convert to Unlinked Sketch Geometry";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn rejected(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .map(|r| panic!("{command} must fail, got {r}"))
        .unwrap_err()
        .to_string()
}

fn sketch(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

fn with_sketch() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    d
}

fn text(v: &Value) -> String {
    v.as_str()
        .unwrap_or_else(|| panic!("{v} is no id"))
        .to_owned()
}

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

fn find<'a>(s: &'a Value, id: &str) -> Option<&'a Value> {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
}

fn entity<'a>(s: &'a Value, id: &str) -> &'a Value {
    find(s, id).unwrap_or_else(|| panic!("{id} not in {}", s["entities"]))
}

fn ids(s: &Value) -> Vec<String> {
    list(&s["entities"])
        .iter()
        .map(|e| text(&e["id"]))
        .collect()
}

fn at(s: &Value, id: &str) -> [f64; 2] {
    let p = &entity(s, id)["at"];
    [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The points a curve of the `sketch` query uses: its ends, its centre,
/// its control or fit points.
fn points_of(s: &Value, id: &str) -> Vec<String> {
    let e = entity(s, id);
    let mut out = Vec::new();
    for key in ["start", "end", "center"] {
        if let Some(p) = e[key].as_str() {
            out.push(p.to_owned());
        }
    }
    for key in ["control", "points"] {
        for p in list(&e[key]) {
            if let Some(p) = p.as_str() {
                out.push(p.to_owned());
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// The curves an offset of the `sketch` query made: its results, then its
/// round corners.
fn made(offset: &Value) -> Vec<String> {
    let mut out: Vec<String> = list(&offset["results"]).iter().map(text).collect();
    out.extend(list(&offset["corners"]).iter().map(|c| text(&c["arc"])));
    out
}

/// The points of `curves`, each once.
fn their_points(s: &Value, curves: &[String]) -> Vec<String> {
    let mut out: Vec<String> = curves.iter().flat_map(|c| points_of(s, c)).collect();
    out.sort();
    out.dedup();
    out
}

fn remove(d: &mut Document<MockKernel>, items: &[String]) -> Value {
    command(
        d,
        json!({"cmd": "sketch.remove", "sketch": "F1", "items": items}),
    )
}

fn remove_refused(d: &mut Document<MockKernel>, items: &[String]) -> String {
    rejected(
        d,
        json!({"cmd": "sketch.remove", "sketch": "F1", "items": items}),
    )
}

/// A convex outline, counter-clockwise: three lines and a spline arching
/// over the top; the chain of its curves and the bottom line's end point
/// (its corner with the right line).
fn outline(d: &mut Document<MockKernel>) -> (Value, String) {
    let end_of = |s: &Value, id: &str, last: bool| {
        let e = entity(s, id);
        let points = match e["type"].as_str().unwrap() {
            "spline" => list(&e["control"]),
            "fitted_spline" => list(&e["points"]),
            _ => vec![e["start"].clone(), e["end"].clone()],
        };
        text(if last {
            points.last().unwrap()
        } else {
            &points[0]
        })
    };
    let add = |d: &mut Document<MockKernel>, start: Value, end: Value| {
        text(
            &command(
                d,
                json!({"cmd": "sketch.add_line", "sketch": "F1", "start": start, "end": end}),
            )["made"][0],
        )
    };
    let bottom = add(d, json!([0, 0]), json!([40, 0]));
    let s = sketch(d);
    let (b0, b1) = (end_of(&s, &bottom, false), end_of(&s, &bottom, true));
    let right = add(d, json!(b1), json!([40, 20]));
    let r1 = end_of(&sketch(d), &right, true);
    let top = text(
        &command(
            d,
            json!({"cmd": "sketch.spline", "sketch": "F1", "points": [r1, [20, 28], [0, 20]]}),
        )["made"][0],
    );
    let t1 = end_of(&sketch(d), &top, true);
    let left = add(d, json!(t1), json!(b0));
    (json!([bottom, right, top, left]), b1)
}

/// The outline, a circle of its own beside it and the outline's derived
/// offset 1.5 mm outward with its round corners: the chain, the outline's
/// bottom right corner point, the circle and the offset's id.
fn outline_and_offset(d: &mut Document<MockKernel>) -> (Value, String, String, String) {
    let (chain, b1) = outline(d);
    let circle = text(
        &command(
            d,
            json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center",
                   "center": [20, -20], "radius": 3}),
        )["made"][0],
    );
    let answer = command(
        d,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": chain, "distance": 1.5}),
    );
    let offset = text(&answer["constraints"][0]);
    let s = sketch(d);
    let record = &s["offsets"][0];
    assert_eq!(record["derived"], true, "{s}");
    assert_eq!(list(&record["results"]).len(), 4, "{s}");
    assert_eq!(list(&record["corners"]).len(), 4, "{s}");
    (chain, b1, circle, offset)
}

/// The round corner of an offset about `centre`, if there is one.
fn corner_about(s: &Value, offset: &Value, centre: [f64; 2]) -> Option<String> {
    list(&offset["corners"])
        .iter()
        .map(|c| text(&c["arc"]))
        .find(|a| {
            let g = &entity(s, a)["geometry"]["center"];
            dist([g[0].as_f64().unwrap(), g[1].as_f64().unwrap()], centre) < 1e-6
        })
}

#[test]
fn the_whole_result_goes_with_its_curves_or_with_their_points() {
    for with_points in [false, true] {
        let mut d = with_sketch();
        let (chain, b1, circle, _) = outline_and_offset(&mut d);
        let before = sketch(&d);
        let curves = made(&before["offsets"][0]);
        let points = their_points(&before, &curves);
        let mut items = curves.clone();
        if with_points {
            items.extend(points.iter().cloned());
        }
        remove(&mut d, &items);
        let s = sketch(&d);
        assert!(s["error"].is_null(), "{s}");
        assert!(list(&s["offsets"]).is_empty(), "the record goes: {s}");
        for id in curves.iter().chain(&points) {
            assert!(find(&s, id).is_none(), "{id} stays: {s}");
        }
        // The source, its points and the circle stay; nothing else went.
        for c in list(&chain).iter().map(text).chain([circle.clone()]) {
            assert!(find(&s, &c).is_some(), "{c} went: {s}");
        }
        assert_eq!(
            ids(&s).len(),
            ids(&before).len() - curves.len() - points.len(),
            "with points {with_points}: {s}"
        );
        // The source changes: the result does not come back.
        command(
            &mut d,
            json!({"cmd": "sketch.drag", "sketch": "F1", "entity": b1, "to": [44, -3]}),
        );
        let moved = sketch(&d);
        assert!(moved["error"].is_null(), "{moved}");
        assert!(dist(at(&moved, &b1), [44.0, -3.0]) < 1e-6, "{moved}");
        assert!(list(&moved["offsets"]).is_empty(), "{moved}");
        assert_eq!(ids(&moved), ids(&s), "nothing made again: {moved}");
        // Undo the drag, then the deletion in one step: the offset and its
        // result are back, linked to the source again.
        command(&mut d, json!({"cmd": "undo"}));
        command(&mut d, json!({"cmd": "undo"}));
        let back = sketch(&d);
        assert_eq!(back["offsets"], before["offsets"], "{back}");
        assert_eq!(ids(&back), ids(&before), "{back}");
        command(
            &mut d,
            json!({"cmd": "sketch.drag", "sketch": "F1", "entity": b1, "to": [44, -3]}),
        );
        let follows = sketch(&d);
        let corner = at(&follows, &b1);
        assert!(
            corner_about(&follows, &follows["offsets"][0], corner).is_some(),
            "the corner follows the source again: {follows}"
        );
    }
}

#[test]
fn a_part_of_the_result_is_refused_and_the_sketch_stays() {
    let mut d = with_sketch();
    outline_and_offset(&mut d);
    let before = sketch(&d);
    let record = before["offsets"][0].clone();
    let curves = made(&record);
    let results: Vec<String> = list(&record["results"]).iter().map(text).collect();
    let points = their_points(&before, &curves);
    let parts: Vec<Vec<String>> = vec![
        // One result curve.
        vec![results[0].clone()],
        // All but one round corner.
        curves[..curves.len() - 1].to_vec(),
        // The results without their corners.
        results.clone(),
        // A point it computes.
        vec![points[0].clone()],
        // All of its points without the curves.
        points.clone(),
    ];
    for items in parts {
        let error = remove_refused(&mut d, &items);
        assert!(error.contains("follows offset"), "{items:?}: {error}");
        assert!(error.contains(SELECT_ALL), "{items:?}: {error}");
        assert!(error.contains(CONVERT), "{items:?}: {error}");
        let s = sketch(&d);
        assert_eq!(s["offsets"], before["offsets"], "{items:?}");
        assert_eq!(s["entities"], before["entities"], "{items:?}");
    }
}

#[test]
fn held_points_and_other_geometry_stay_when_the_result_goes() {
    let mut d = with_sketch();
    outline_and_offset(&mut d);
    let s = sketch(&d);
    let record = s["offsets"][0].clone();
    // A line result (the offset of one of the outline's lines).
    let bottom = list(&record["results"])
        .iter()
        .map(text)
        .find(|r| entity(&s, r)["type"] == "line")
        .unwrap_or_else(|| panic!("no line result: {s}"));
    // A point held on the bottom result with a Coincident (mitcad#2278).
    let start = entity(&s, &bottom)["geometry"]["start"].clone();
    let end = entity(&s, &bottom)["geometry"]["end"].clone();
    let middle = [
        (start[0].as_f64().unwrap() + end[0].as_f64().unwrap()) / 2.0,
        (start[1].as_f64().unwrap() + end[1].as_f64().unwrap()) / 2.0 - 0.2,
    ];
    let point = text(
        &command(
            &mut d,
            json!({"cmd": "sketch.add_point", "sketch": "F1", "at": middle}),
        )["entities"][0],
    );
    command(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "coincident", "point": point, "entity": bottom}}),
    );
    let held = sketch(&d);
    assert!(
        list(&held["constraints"])
            .iter()
            .any(|k| k["entity"] == bottom.as_str()),
        "{held}"
    );
    let line = text(
        &command(
            &mut d,
            json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [-10, -10], "end": [-5, -12]}),
        )["made"][0],
    );
    remove(&mut d, &made(&record));
    let s = sketch(&d);
    assert!(s["error"].is_null(), "{s}");
    assert!(list(&s["offsets"]).is_empty(), "{s}");
    // The held point stays where it was, free; its Coincident went with
    // the curve.
    assert!(find(&s, &point).is_some(), "{s}");
    assert!(dist(at(&s, &point), at(&held, &point)) < 1e-6, "{s}");
    assert!(
        list(&s["constraints"])
            .iter()
            .all(|k| k["entity"] != bottom.as_str()),
        "{s}"
    );
    assert_eq!(points_of(&s, &line).len(), 2, "{s}");
}

#[test]
fn one_side_of_a_two_sided_offset_goes_alone() {
    let mut d = with_sketch();
    let (chain, b1) = outline(&mut d);
    command(
        &mut d,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": chain, "distance": 1.5,
               "direction": "two_sides", "distance2": 2}),
    );
    let before = sketch(&d);
    let records = list(&before["offsets"]);
    assert_eq!(records.len(), 2, "{before}");
    assert!(records.iter().all(|o| o["derived"] == true), "{before}");
    // The side with round corners, about the source's corners: outward.
    let (gone, kept): (Vec<Value>, Vec<Value>) = records
        .into_iter()
        .partition(|o| !list(&o["corners"]).is_empty());
    assert_eq!((gone.len(), kept.len()), (1, 1), "{before}");
    let (gone, kept) = (&gone[0], &kept[0]);
    let mut gone_ids = made(gone);
    gone_ids.extend(their_points(&before, &made(gone)));
    remove(&mut d, &made(gone));
    let s = sketch(&d);
    assert!(s["error"].is_null(), "{s}");
    let left = list(&s["offsets"]);
    assert_eq!(left.len(), 1, "{s}");
    assert_eq!(left[0]["id"], kept["id"], "{s}");
    assert!(left[0]["pair"].is_null(), "an offset to one side now: {s}");
    for c in made(kept) {
        assert!(find(&s, &c).is_some(), "{c} of the other side went: {s}");
    }
    for c in made(gone) {
        assert!(find(&s, &c).is_none(), "{c} stays: {s}");
    }
    // The source changes: the other side follows, the deleted one does not
    // come back.
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": b1, "to": [44, -3]}),
    );
    let moved = sketch(&d);
    assert!(moved["error"].is_null(), "{moved}");
    assert_eq!(list(&moved["offsets"]).len(), 1, "{moved}");
    // The kept side's spline result is fitted again and may get other
    // control points; its curves and everything else stay the same.
    let curves = |s: &Value| -> Vec<String> {
        list(&s["entities"])
            .iter()
            .filter(|e| e["type"] != "point")
            .map(|e| text(&e["id"]))
            .collect()
    };
    assert_eq!(curves(&moved), curves(&s), "{moved}");
    for id in &gone_ids {
        assert!(find(&moved, id).is_none(), "{id} came back: {moved}");
    }
    let kept_points = their_points(&moved, &made(kept));
    for id in ids(&moved) {
        assert!(
            find(&s, &id).is_some() || kept_points.contains(&id),
            "{id} is new and not the other side's: {moved}"
        );
    }
    // Undo: both sides, paired again.
    command(&mut d, json!({"cmd": "undo"}));
    command(&mut d, json!({"cmd": "undo"}));
    let back = sketch(&d);
    assert_eq!(back["offsets"], before["offsets"], "{back}");
}

#[test]
fn deleting_the_derived_offset_by_its_id_still_keeps_its_curves() {
    let mut d = with_sketch();
    let (_, _, _, offset) = outline_and_offset(&mut d);
    let before = sketch(&d);
    let curves = made(&before["offsets"][0]);
    remove(&mut d, &[offset]);
    let s = sketch(&d);
    assert!(list(&s["offsets"]).is_empty(), "{s}");
    for c in &curves {
        assert!(find(&s, c).is_some(), "{c} went: {s}");
    }
}
