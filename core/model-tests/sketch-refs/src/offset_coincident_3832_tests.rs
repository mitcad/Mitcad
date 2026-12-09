// SPDX-License-Identifier: MIT
//! Offset of a drawn line held by a Coincident at a linked projection's end
//! (mitcad#3832, GitHub mitcad/Mitcad#1336), with the mock kernel: Sketch1
//! has a line and a tangent arc that share a point; Sketch2 projects the
//! arc linked and has a line drawn to its start. The drawn end and the
//! projected end keep a point each, and an active Coincident holds them:
//! Offset takes them as one end, so the two curves offset as one chain
//! picked either way round, the offset joins at the corner, follows a
//! change of the source through the link, is edited again with Edit Offset
//! and goes with one undo. The line projected too joins through the shared
//! source point, as before; ends at the same place without a Coincident, or
//! with an inactive one, are no chain; the inactive one's refusal says to
//! turn it on (mitcad#3873). The chain refusal's places are the ends it is
//! about, or the branch point, on the sketch's plane (mitcad#3907).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::notice::{FeatureError, NoticePlace};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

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
        &doc.query(&json!({"query": "sketch", "uid": "F2"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

fn xy(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    close(a[0], b[0]) && close(a[1], b[1])
}

fn entities(s: &Value) -> &Vec<Value> {
    s["entities"].as_array().unwrap()
}

fn ids(s: &Value) -> Vec<Value> {
    entities(s).iter().map(|e| e["id"].clone()).collect()
}

/// The one curve of a type that no offset made.
fn source_curve(s: &Value, kind: &str) -> Value {
    let made: Vec<&Value> = s["offsets"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|o| o["results"].as_array().unwrap())
        .collect();
    let found: Vec<&Value> = entities(s)
        .iter()
        .filter(|e| e["type"] == kind && !made.contains(&&e["id"]))
        .collect();
    assert_eq!(found.len(), 1, "one {kind} in {s}");
    found[0].clone()
}

/// Where Offset takes a point to be: the sketch query's
/// `offset_point_aliases`, which Chain Selection reads too.
fn offset_end<'a>(s: &'a Value, point: &'a str) -> &'a str {
    s["offset_point_aliases"][point].as_str().unwrap_or(point)
}

/// How Sketch2's line comes to the projected arc's start.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Line {
    /// Drawn, an active Coincident holding its end at the arc's start (the
    /// report).
    Held,
    /// Projected from Sketch1 too: the two share their source point.
    Projected,
    /// Drawn to the same place, no Coincident.
    Overlapping,
    /// Drawn, its Coincident made inactive.
    Inactive,
}

/// Sketch1 (F1) on XY: a line from (0, 0) to (20, 0) and an arc round
/// (20, 10) of radius 10 from (20, 0) to (30, 10), sharing (20, 0).
/// Sketch2 (F2) projects the arc linked; its line is as `line` says.
/// Returns the document and Sketch2's line and arc.
fn fixture(line: Line) -> (Document<MockKernel>, String, String) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
            {"id": "p1", "type": "point", "at": [0, 0]},
            {"id": "p2", "type": "point", "at": [20, 0]},
            {"id": "c3", "type": "line", "start": "p1", "end": "p2"},
            {"id": "p4", "type": "point", "at": [20, 10]},
            {"id": "p5", "type": "point", "at": [30, 10]},
            {"id": "c6", "type": "arc", "start": "p2", "end": "p5", "center": "p4"},
        ]}}),
    );
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": "F2",
               "source": {"sketch": "F1", "curve": "c6"}, "linked": true}),
    );
    if line == Line::Projected {
        command(
            &mut doc,
            json!({"cmd": "sketch.project", "sketch": "F2",
                   "source": {"sketch": "F1", "curve": "c3"}, "linked": true}),
        );
    } else {
        command(
            &mut doc,
            json!({"cmd": "sketch.add_line", "sketch": "F2", "start": [0, 0], "end": [20, 0]}),
        );
    }
    let s = sketch(&doc);
    let (line_curve, arc) = (source_curve(&s, "line"), source_curve(&s, "arc"));
    let line_end = line_curve["end"].as_str().unwrap().to_owned();
    let arc_start = arc["start"].as_str().unwrap().to_owned();
    if line != Line::Projected {
        assert_ne!(line_end, arc_start, "each keeps its own point: {s}");
    }
    assert!(near(
        xy(&line_curve["geometry"]["end"]),
        xy(&arc["geometry"]["start"])
    ));
    if matches!(line, Line::Held | Line::Inactive) {
        command(
            &mut doc,
            json!({"cmd": "sketch.add_constraint", "sketch": "F2",
                   "constraint": {"type": "coincident", "point": line_end,
                                  "entity": arc_start}}),
        );
    }
    let s = sketch(&doc);
    // The Coincident stays a constraint: a projected point is not merged.
    let coincident = s["constraints"].as_array().unwrap().iter().find(|c| {
        c["type"] == "coincident"
            && ((c["point"] == line_end && c["entity"] == arc_start)
                || (c["point"] == arc_start && c["entity"] == line_end))
    });
    assert_eq!(
        coincident.is_some(),
        matches!(line, Line::Held | Line::Inactive),
        "{s}"
    );
    if line == Line::Inactive {
        let k = coincident.unwrap()["id"].clone();
        command(
            &mut doc,
            json!({"cmd": "sketch.set_active", "sketch": "F2", "items": [k],
                   "active": false}),
        );
    }
    let s = sketch(&doc);
    assert_eq!(s["solved"], true, "{s}");
    let joined = offset_end(&s, &line_end) == offset_end(&s, &arc_start);
    assert_eq!(
        joined,
        matches!(line, Line::Held | Line::Projected),
        "Chain Selection's joins for {line:?}: {s}"
    );
    let picked = [line_curve, arc].map(|c| c["id"].as_str().unwrap().to_owned());
    let [line_id, arc_id] = picked;
    (doc, line_id, arc_id)
}

/// The one offset: its results are a line and an arc that share a point,
/// the arc round the source arc's centre `center`. Returns the offset's id.
fn assert_joined_offset(doc: &Document<MockKernel>, center: [f64; 2]) -> Value {
    let s = sketch(doc);
    assert_eq!(s["solved"], true, "{s}");
    let offsets = s["offsets"].as_array().unwrap();
    assert_eq!(offsets.len(), 1, "{s}");
    let results = offsets[0]["results"].as_array().unwrap();
    assert_eq!(results.len(), 2, "{s}");
    let [line, arc] = ["line", "arc"].map(|kind| {
        entities(&s)
            .iter()
            .find(|e| e["type"] == kind && results.contains(&e["id"]))
            .unwrap_or_else(|| panic!("no offset {kind} in {s}"))
    });
    assert!(
        ["start", "end"]
            .iter()
            .any(|l| ["start", "end"].iter().any(|a| line[*l] == arc[*a])),
        "the offset line and arc share their corner: {s}"
    );
    let source = source_curve(&s, "arc");
    assert!(near(xy(&source["geometry"]["center"]), center), "{s}");
    assert!(near(xy(&arc["geometry"]["center"]), center), "{s}");
    offsets[0]["id"].clone()
}

fn offset(line: &str, arc: &str, reversed: bool) -> Value {
    let curves = if reversed { [arc, line] } else { [line, arc] };
    json!({"cmd": "sketch.offset", "sketch": "F2", "curves": curves,
           "distance": "wall_thk", "direction": "one_side", "corners": "sharp"})
}

#[test]
fn a_drawn_line_held_at_a_projected_end_offsets_with_the_projected_arc() {
    for line in [Line::Held, Line::Projected] {
        let (mut doc, line_id, arc_id) = fixture(line);
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": "wall_thk", "expression": "3 mm"}),
        );
        let before = sketch(&doc);
        // Picked either way round; the panel's preview applies the edit and
        // undoes it, one step.
        for reversed in [false, true] {
            command(&mut doc, offset(&line_id, &arc_id, reversed));
            assert_joined_offset(&doc, [20.0, 10.0]);
            command(&mut doc, json!({"cmd": "undo"}));
            let undone = sketch(&doc);
            assert_eq!(undone["offsets"], json!([]), "{line:?}");
            assert_eq!(ids(&undone), ids(&before), "{line:?}");
        }
        command(&mut doc, offset(&line_id, &arc_id, false));
        assert_joined_offset(&doc, [20.0, 10.0]);

        // The source moves: the projection follows its link, the drawn end
        // its Coincident, and the offset both.
        command(
            &mut doc,
            json!({"cmd": "sketch.move", "sketch": "F1", "entities": ["c6"], "by": [6, 0]}),
        );
        command(&mut doc, json!({"cmd": "recompute"}));
        let k = assert_joined_offset(&doc, [26.0, 10.0]);

        // Edit Offset makes it again.
        command(
            &mut doc,
            json!({"cmd": "sketch.edit_offset", "sketch": "F2", "offset": k, "distance": 4}),
        );
        assert_joined_offset(&doc, [26.0, 10.0]);
        let mut reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
        reopened.recompute();
        assert_joined_offset(&reopened, [26.0, 10.0]);
    }
}

#[test]
fn ends_at_one_place_without_an_active_coincident_are_no_chain() {
    for line in [Line::Overlapping, Line::Inactive] {
        let (mut doc, line_id, arc_id) = fixture(line);
        let error = rejected(
            &mut doc,
            json!({"cmd": "sketch.offset", "sketch": "F2", "curves": [line_id, arc_id],
                   "distance": 3, "corners": "sharp"}),
        );
        assert!(
            error.contains("not one connected chain"),
            "{line:?}: {error}"
        );
        assert_eq!(sketch(&doc)["offsets"], json!([]));
    }
}

/// The message a person reads: the refusal's text before its places and
/// detail for agents.
fn message(error: &str) -> &str {
    error.split("\n[placed: ").next().unwrap_or(error)
}

/// The refusal's places (mitcad#3907): the points hovering its message
/// paints, each where it lies in the design.
fn points_of(error: &str) -> Vec<[f64; 3]> {
    FeatureError::from_text(error)
        .places
        .iter()
        .map(|place| match place {
            NoticePlace::Point { at } => *at,
            other => panic!("a point, not {other:?}: {error}"),
        })
        .collect()
}

/// Ends an inactive Coincident holds: the refusal says the constraint is
/// inactive and to turn it on, not to add a Coincident (mitcad#3873); ends
/// without one keep the suggestion. Words only: the ids are in the detail,
/// and the two ends are its places (mitcad#3907), both at the corner.
#[test]
fn an_inactive_coincident_at_the_ends_says_to_turn_it_on() {
    for line in [Line::Overlapping, Line::Inactive] {
        let (mut doc, line_id, arc_id) = fixture(line);
        let error = rejected(
            &mut doc,
            json!({"cmd": "sketch.offset", "sketch": "F2", "curves": [line_id, arc_id],
                   "distance": 3, "corners": "sharp"}),
        );
        let said = message(&error);
        let inactive = "a curve's end is held at another curve's end by a Coincident \
                        constraint that is inactive; turn the constraint on to join them";
        let suggested = "a curve ends at another curve's end but on a point of its own; a \
                         Coincident constraint joins them";
        assert!(
            said.contains("not one connected chain"),
            "{line:?}: {error}"
        );
        if line == Line::Inactive {
            assert!(said.contains(inactive), "{error}");
            assert!(!said.contains(suggested), "{error}");
            assert!(error.contains("inactive Coincident k"), "{error}");
        } else {
            assert!(said.contains(suggested), "{error}");
            assert!(!said.contains("inactive"), "{error}");
        }
        for id in [&line_id, &arc_id] {
            assert!(!said.contains(id.as_str()), "no ids in {said:?}");
        }
        // The two ends, at the line's end and the arc's start (one place
        // when they lie at exactly the same point), on Sketch2's XY plane.
        let points = points_of(&error);
        assert!(
            (1..=2).contains(&points.len()),
            "{line:?}: the ends as places: {error}"
        );
        for at in &points {
            assert!(
                near([at[0], at[1]], [20.0, 0.0]) && close(at[2], 0.0),
                "{line:?}: {at:?} in {error}"
            );
        }
        assert!(!said.contains("20"), "no coordinates in {said:?}");
        assert_eq!(sketch(&doc)["offsets"], json!([]));
    }
}

/// Curves that branch (mitcad#3907): the refusal's place is the branch
/// point, where it lies on the sketch's plane, here YZ: no x, and as far
/// from the origin as it is in the sketch.
#[test]
fn a_branch_is_the_refusal_s_place_on_the_sketch_s_plane() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "yz", "entities": [
            {"id": "p1", "type": "point", "at": [0, 0]},
            {"id": "p2", "type": "point", "at": [20, 0]},
            {"id": "p3", "type": "point", "at": [30, 10]},
            {"id": "p4", "type": "point", "at": [20, -10]},
            {"id": "c5", "type": "line", "start": "p1", "end": "p2"},
            {"id": "c6", "type": "line", "start": "p2", "end": "p3"},
            {"id": "c7", "type": "line", "start": "p2", "end": "p4"},
        ]}}),
    );
    let error = rejected(
        &mut doc,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": ["c5", "c6", "c7"],
               "distance": 3, "corners": "sharp"}),
    );
    let said = message(&error);
    assert!(
        said.contains("the curves are not one connected chain: 3 of them end at one point"),
        "{error}"
    );
    assert!(!said.contains("p2"), "no ids in {said:?}");
    let points = points_of(&error);
    assert_eq!(points.len(), 1, "the branch point: {error}");
    let at = points[0];
    assert!(close(at[0], 0.0), "on the YZ plane: {at:?}");
    assert!(close(at[1].hypot(at[2]), 20.0), "{at:?}");
}
