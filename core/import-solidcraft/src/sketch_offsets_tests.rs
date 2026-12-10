// SPDX-License-Identifier: MIT
//! The file's associative sketch offsets as MitCad's sketch offsets, what
//! mitcad#3985 adds to mitcad#3980's mapping (whose tests, an open chain of
//! lines, a circle and driven distances, are in `tests.rs`), on the mock
//! kernel: a closed outline with arcs whose corner roles a newer format
//! lists (`topology`), its distance on the side `reverse` keeps, following a
//! changed distance parameter; and what stays left out with its reason. A
//! profile of the offset's outline extruded, on the geometry kernel:
//! `core/solidcraft/tests/designs/sketch-offset-band.*` (ctest
//! `solidcraft.designs`).

use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, EntityUid, FeatureDef, ParamId};
use serde_json::{Value, json};

use super::*;

fn import_value(v: Value, set: &[(&str, &str)]) -> (Document<MockKernel>, SolidcraftReport) {
    let file = mitcad_solidcraft::SolidcraftFile::from_value(v).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let options = SolidcraftOptions {
        set_parameters: set
            .iter()
            .map(|(n, e)| ((*n).to_owned(), (*e).to_owned()))
            .collect(),
        ..SolidcraftOptions::default()
    };
    let report = import_solidcraft_file(&mut doc, file, "t.solidcraft", &options).unwrap();
    (doc, report)
}

/// A design of one sketch on XY.
fn design(params: Value, sketch: Value) -> Value {
    json!({"format": "solidcraft/63", "name": "Offsets", "params": params,
        "features": [{"id": 1, "name": "Sketch1", "type": "sketch",
            "plane": {"type": "origin", "name": "XY"}, "sketch": sketch}],
        "next_id": 2})
}

/// The sketch's definition as JSON, its values by their parameters' names.
fn sketch_def(doc: &Document<MockKernel>) -> Value {
    let f = doc.features().find(|f| f.name == "Sketch1").unwrap();
    let named: FeatureDef<String> = f
        .def
        .map_params(&mut |_, id: &ParamId| Ok::<_, ()>(doc.parameters().name(*id)))
        .unwrap();
    serde_json::to_value(&named).unwrap()
}

fn entity<'a>(def: &'a Value, id: &Value) -> &'a Value {
    def["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == *id)
        .unwrap_or_else(|| panic!("no entity {id} in {def}"))
}

/// Where the solved sketch has point `id` (`p7`).
fn solved_at(doc: &Document<MockKernel>, id: &Value) -> [f64; 2] {
    let f = doc.features().find(|f| f.name == "Sketch1").unwrap();
    let output = doc.sketch_output(f.uid).expect("the sketch evaluates");
    let n: u32 = id.as_str().unwrap()[1..].parse().unwrap();
    output.solved.points[&EntityUid(n)]
}

fn sketch_report(report: &SolidcraftReport) -> &SketchReport {
    report
        .sketches
        .iter()
        .find(|s| s.name == "Sketch1")
        .unwrap()
}

fn outcome(report: &SolidcraftReport) -> (Outcome, Vec<String>) {
    let f = report
        .features
        .iter()
        .find(|f| f.name == "Sketch1")
        .unwrap();
    (f.outcome, f.notes.clone())
}

/// A slot (two lines and two half circles, counter-clockwise) offset 3
/// outward: the side of a negative distance, which `reverse` keeps for the
/// positive driving value `wall`; the outline's corner roles listed as a
/// newer format does (none retired).
fn slot_outline(wall: &str) -> Value {
    design(
        json!([{"name": "wall", "expr": wall, "unit": "mm"},
               {"name": "d1", "expr": "10", "unit": "mm", "model": true},
               {"name": "d2", "expr": "wall", "unit": "mm", "model": true}]),
        json!({
            "points": [
                {"id": "origin", "pos": [0.0, 0.0], "fixed": true},
                {"id": "c1", "pos": [0.0, 0.0]},
                {"id": "c2", "pos": [40.0, 0.0]},
                {"id": "p3", "pos": [0.0, -10.0]},
                {"id": "p4", "pos": [40.0, -10.0]},
                {"id": "p5", "pos": [40.0, 10.0]},
                {"id": "p6", "pos": [0.0, 10.0]},
                {"id": "p7", "pos": [0.0, -13.0], "fixed": true},
                {"id": "p8", "pos": [40.0, -13.0], "fixed": true},
                {"id": "p9", "pos": [40.0, 13.0], "fixed": true},
                {"id": "p10", "pos": [0.0, 13.0], "fixed": true}
            ],
            "curves": [
                {"id": "l1", "type": "line", "a": 3, "b": 4},
                {"id": "a2", "type": "arc", "c": 2, "a": 4, "b": 5},
                {"id": "l3", "type": "line", "a": 5, "b": 6},
                {"id": "a4", "type": "arc", "c": 1, "a": 6, "b": 3},
                {"id": "l5", "type": "line", "a": 7, "b": 8},
                {"id": "a6", "type": "arc", "c": 2, "a": 8, "b": 9},
                {"id": "l7", "type": "line", "a": 9, "b": 10},
                {"id": "a8", "type": "arc", "c": 1, "a": 10, "b": 7}
            ],
            "constraints": [
                {"id": "k1", "type": "coincident", "p": 0, "q": 1},
                {"id": "k2", "type": "horizontal", "l": 0},
                {"id": "k3", "type": "parallel", "a": 0, "b": 4},
                {"id": "k4", "type": "parallel", "a": 2, "b": 6},
                {"id": "k5", "type": "radius", "c": 1, "value": 10.0, "param": "d1"},
                {"id": "k6", "type": "offset_distance", "output": "a6", "value": 3.0,
                 "reverse": true, "param": "d2"}
            ],
            "offsets": [
                {"sources": [["l1", true], ["a2", true], ["l3", true], ["a4", true]],
                 "outputs": ["l5", "a6", "l7", "a8"], "distance": -3.0, "closed": true,
                 "topology": {"version": 1, "id": "o20", "roles": [
                     {"output": "l5", "kind": "line", "start": "p7", "end": "p8",
                      "retired": false},
                     {"output": "a6", "kind": "arc", "start": "p8", "end": "p9",
                      "retired": false},
                     {"output": "l7", "kind": "line", "start": "p9", "end": "p10",
                      "retired": false},
                     {"output": "a8", "kind": "arc", "start": "p10", "end": "p7",
                      "retired": false}]}}
            ]
        }),
    )
}

/// A closed outline with arcs and corner roles: MitCad's offset record of
/// the same chain, its results the roles' curves; each arc's result about
/// its source's centre, the gap a construction line along a radius (the
/// record's helpers) as long as the distance; on the right of the chain
/// (outside); the results' ends no longer pinned; it follows the distance.
#[test]
fn a_closed_outline_with_arcs_comes_in_as_a_sketch_offset() {
    let (doc, report) = import_value(slot_outline("3 mm"), &[]);
    let (o, notes) = outcome(&report);
    assert_eq!(o, Outcome::Parametric, "{notes:?}");
    let sk = sketch_report(&report);
    assert!(sk.dropped.is_empty(), "{:?}", sk.dropped);
    assert_eq!(sk.dimensions_mapped, sk.dimensions);
    let def = sketch_def(&doc);
    let offsets = def["offsets"].as_array().expect("an offset record");
    assert_eq!(offsets.len(), 1, "{def}");
    let offset = &offsets[0];
    assert!(offset["left"].is_null(), "outside is the right: {offset}");
    assert_eq!(offset["distance"], "d2");
    let p = doc.parameters();
    assert_eq!(p.get(p.find("d2").unwrap()).unwrap().expression(), "wall");
    let helpers = offset["helpers"].as_array().expect("helpers");
    assert_eq!(helpers.len(), 2, "{offset}");
    let dims = def["dimensions"].as_array().unwrap();
    for h in helpers {
        assert_eq!(entity(&def, h)["construction"], true);
        assert!(
            dims.iter()
                .any(|d| d["type"] == "length" && d["line"] == *h && d["value"] == "d2"),
            "{def}"
        );
    }
    let (curves, results) = (
        offset["curves"].as_array().unwrap(),
        offset["results"].as_array().unwrap(),
    );
    assert_eq!((curves.len(), results.len()), (4, 4));
    for (c, r) in curves.iter().zip(results) {
        let (c, r) = (entity(&def, c), entity(&def, r));
        assert_eq!(c["type"], r["type"]);
        if c["type"] == "arc" {
            assert_eq!(c["center"], r["center"], "about the source's centre");
        } else {
            assert!(
                dims.iter().any(|d| d["type"] == "line_distance"
                    && d["a"] == c["id"]
                    && d["b"] == r["id"]
                    && d["value"] == "d2"),
                "{def}"
            );
        }
        for end in ["start", "end"] {
            assert!(entity(&def, &r[end]).get("fixed").is_none(), "{def}");
        }
    }

    // A thicker wall: the outer arc 15 from its centre, the lines 15 off.
    let (doc, _) = import_value(slot_outline("3 mm"), &[("wall", "5 mm")]);
    let def = sketch_def(&doc);
    let results = def["offsets"][0]["results"].as_array().unwrap().clone();
    let arc = entity(&def, &results[1]).clone();
    let center = solved_at(&doc, &arc["center"]);
    for end in ["start", "end"] {
        let at = solved_at(&doc, &arc[end]);
        assert!(
            ((at[0] - center[0]).hypot(at[1] - center[1]) - 15.0).abs() < 1e-6,
            "{at:?}"
        );
    }
    let line = entity(&def, &results[0]).clone();
    let start = solved_at(&doc, &line["start"]);
    assert!((start[1] + 15.0).abs() < 1e-6, "{start:?}");
}

/// What MitCad's offset does not take as the file has it stays left out,
/// its curves where the file solved them, with the reason in the sketch's
/// record: output curves that are not at the offset's distance, an outline
/// whose corner vanished at its distance (a retired role) and a free-form
/// offset.
#[test]
fn offsets_mitcad_cannot_take_stay_left_out_with_their_reasons() {
    let v = design(
        json!([]),
        json!({
            "points": [
                {"id": "origin", "pos": [0.0, 0.0], "fixed": true},
                {"id": "p1", "pos": [0.0, 0.0]},
                {"id": "p2", "pos": [40.0, 0.0]},
                {"id": "p3", "pos": [0.0, 7.0], "fixed": true},
                {"id": "p4", "pos": [40.0, 6.0], "fixed": true},
                {"id": "p5", "pos": [0.0, 20.0]},
                {"id": "p6", "pos": [40.0, 20.0]},
                {"id": "p7", "pos": [0.0, 25.0], "fixed": true},
                {"id": "p8", "pos": [40.0, 25.0], "fixed": true}
            ],
            "curves": [
                {"id": "l1", "type": "line", "a": 1, "b": 2},
                {"id": "l2", "type": "line", "a": 3, "b": 4},
                {"id": "l3", "type": "line", "a": 5, "b": 6},
                {"id": "l4", "type": "line", "a": 7, "b": 8}
            ],
            "constraints": [
                {"id": "k1", "type": "offset_distance", "output": "l2", "value": 6.0}
            ],
            "offsets": [
                {"sources": [["l1", true]], "outputs": ["l2"], "distance": 6.0,
                 "closed": false},
                {"sources": [["l3", true]], "outputs": ["l4"], "distance": 5.0,
                 "closed": true,
                 "topology": {"version": 1, "id": "o9", "roles": [
                     {"output": "l4", "kind": "line", "start": "p7", "end": "p8",
                      "retired": false},
                     {"output": "a5", "kind": "arc", "start": "p8", "end": "p8",
                      "retired": true}]}}
            ],
            "freeform_offsets": [
                {"source": "l3", "output": "l4", "forward": true, "distance": 5.0}
            ]
        }),
    );
    let (doc, report) = import_value(v, &[]);
    let sk = sketch_report(&report);
    let has = |text: &str| sk.dropped.iter().any(|d| d.contains(text));
    assert!(
        has("do not lie at its distance from their sources"),
        "{:?}",
        sk.dropped
    );
    assert!(has("corner arcs come and go"), "{:?}", sk.dropped);
    assert!(
        has("an offset of a spline, an ellipse or a conic"),
        "{:?}",
        sk.dropped
    );
    assert!(
        has("3 offsets are left out of the sketch"),
        "{:?}",
        sk.dropped
    );
    // Its distance stays left out with it.
    assert!(has("k1 (offset_distance)"), "{:?}", sk.dropped);
    let def = sketch_def(&doc);
    assert!(
        def["offsets"]
            .as_array()
            .is_none_or(|offsets| offsets.is_empty()),
        "{def}"
    );
    // The output curves stay where the file solved them, held.
    let fixed = def["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "point" && e["fixed"] == true)
        .count();
    assert_eq!(fixed, 4, "the outputs' points: {def}");
}
