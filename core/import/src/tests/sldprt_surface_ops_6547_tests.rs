// SPDX-License-Identifier: MIT
//! Surface cuts, scales about a body's centre, trimmed and extended
//! surfaces, and a boundary between two sections, as the `.sldprt` reader
//! gives them (mitcad#6547).

use super::*;
use mitcad_model::kernel::Curve3;
use mitcad_model_api::DocumentApi;

/// The definition of a feature the import made.
fn def_of(doc: &Document<MockKernel>, uid: &str) -> Value {
    let query = json!({"query": "feature", "uid": uid}).to_string();
    let answer: Value = serde_json::from_str(&doc.query(&query).unwrap()).unwrap();
    answer["def"].clone()
}

/// The body an item's own feature made.
fn body_of(report: &DesignReport, item: usize) -> String {
    format!("{}.b0", report.items[item].features[0])
}

/// The walls of the block of `extrude`, as a surface body with a free edge
/// at each side of its lower opening.
fn sheet(index: i64) -> Value {
    let mut item = extrude(index, 0, "NewBodyFeatureOperation", "d2");
    item["detail"]["isSolid"] = json!(false);
    item
}

fn block(index: i64) -> Value {
    extrude(index, 0, "NewBodyFeatureOperation", "d2")
}

fn item(index: i64, object_type: &str, detail: Value) -> Value {
    json!({"index": index, "name": format!("Item{index}"), "objectType": object_type,
           "detail": detail})
}

/// A replay of `items` on a kernel that measures bodies by their boxes, and
/// whose surface bodies have four free edges.
fn replayed(items: Vec<Value>) -> (Document<MockKernel>, DesignReport) {
    let kernel = MockKernel::default();
    kernel.measures.set(true);
    kernel.copies_by_bounds.set(true);
    let corners = [
        [0.0, 0.0, 0.0],
        [40.0, 0.0, 0.0],
        [40.0, 20.0, 0.0],
        [0.0, 20.0, 0.0],
    ];
    let lines = (0..4)
        .map(|i| Curve3::Line {
            start: corners[i],
            end: corners[(i + 1) % 4],
        })
        .collect();
    kernel.free_edge_curves.borrow_mut().insert(0, lines);
    let mut doc = Document::new(kernel);
    let report = import(
        &mut doc,
        &dump(json!({
            "schema": "mitcad-f3d-dump", "schema_version": 2,
            "source": {"mode": "f3d_stream", "file": "test.f3d"},
            "parameters": {"model": [
                {"name": "d2", "expression": "10 mm", "value": 1.0, "unit": "mm"},
                {"name": "d3", "expression": "0.0 deg", "value": 0.0, "unit": "deg"},
                {"name": "d5", "expression": "2 mm", "value": 0.2, "unit": "mm"},
                {"name": "d7", "expression": "2", "value": 2.0, "unit": ""},
                {"name": "d8", "expression": "1", "value": 1.0, "unit": ""},
                {"name": "d9", "expression": "0.5", "value": 0.5, "unit": ""}
            ]},
            "timeline": {"items": items}
        })),
    );
    (doc, report)
}

#[test]
fn a_surface_cut_splits_its_body_and_keeps_the_side_the_file_keeps() {
    let cut = |solids: i64, solid: Value, points: Value| {
        let mut items = vec![rectangle_sketch(0)];
        items.extend((1..=solids).map(block));
        items.push(sheet(solids + 1));
        items.push(item(
            solids + 2,
            "SurfaceCutFeature",
            json!({"_solid": solid, "_surface": [solids + 1], "_keep_points": points}),
        ));
        let last = items.len() - 1;
        let (doc, report) = replayed(items);
        (doc, report, last)
    };
    let points = json!([[20.0, 10.0, 5.0]]);
    let (doc, report, last) = cut(1, json!([1]), points.clone());
    let made = &report.items[last];
    assert_eq!(made.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(made.input_provenance, Some(InputProvenance::Read));
    let def = def_of(&doc, &made.features[0]);
    assert_eq!(def["type"], "split_body", "{def}");
    assert_eq!(def["bodies"], json!([body_of(&report, 1)]), "{def}");
    assert_eq!(def["tool"]["body"], json!(body_of(&report, 2)), "{def}");
    assert_eq!(def["keep"], json!([{"point": [20.0, 10.0, 5.0]}]), "{def}");
    // Of two solids the one the record names a face of.
    let (doc, report, last) = cut(2, json!([2]), points.clone());
    let made = &report.items[last];
    assert_eq!(made.outcome, Outcome::Parametric, "{}", report.text());
    let def = def_of(&doc, &made.features[0]);
    assert_eq!(def["bodies"], json!([body_of(&report, 2)]), "{def}");
    // Of two solids none named, and no side told: not a cut.
    for (solids, points) in [(2, points), (1, json!([]))] {
        let (_, report, last) = cut(solids, json!([]), points);
        assert_ne!(
            report.items[last].outcome,
            Outcome::Parametric,
            "{}",
            report.text()
        );
    }
}

#[test]
fn a_scale_is_about_a_point_at_its_bodys_centre() {
    let scale = |factors: Value| {
        let mut detail = json!({"_about_centre": true});
        for (key, value) in factors.as_object().expect("factors") {
            detail[key] = value.clone();
        }
        replayed(vec![
            rectangle_sketch(0),
            block(1),
            item(2, "ScaleFeature", detail),
        ])
    };
    let (doc, report) = scale(json!({"isUniform": true, "scaleFactor": param("d7", "2", 2.0, "")}));
    let made = &report.items[2];
    assert_eq!(made.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(made.input_provenance, Some(InputProvenance::Read));
    assert_eq!(made.features.len(), 2, "{}", report.text());
    let point = def_of(&doc, &made.features[0]);
    assert_eq!(point["type"], "construction_point", "{point}");
    assert_eq!(point["definition"]["type"], "body_center", "{point}");
    let def = def_of(&doc, &made.features[1]);
    assert_eq!(def["type"], "scale", "{def}");
    assert_eq!(def["bodies"], json!([body_of(&report, 1)]), "{def}");
    assert_eq!(def["point"], json!(made.features[0]), "{def}");
    assert_eq!(
        def["scale"],
        json!({"type": "uniform", "factor": "d7"}),
        "{def}"
    );
    // The block of 40 × 20 × 10 mm twice as large about its middle.
    let uid = doc.bodies()[0].uid;
    let bounds = doc.body_shape(uid).unwrap().bounds.expect("bounds");
    for (found, expected) in [
        (bounds.min, [-20.0, -10.0, -5.0]),
        (bounds.max, [60.0, 30.0, 15.0]),
    ] {
        for (a, b) in found.iter().zip(expected) {
            assert!((a - b).abs() < 1e-9, "{bounds:?}");
        }
    }
    // A factor of its own along each axis.
    let (doc, report) = scale(json!({"isUniform": false,
        "xScale": param("d7", "2", 2.0, ""), "yScale": param("d8", "1", 1.0, ""),
        "zScale": param("d9", "0.5", 0.5, "")}));
    let made = &report.items[2];
    assert_eq!(made.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(
        def_of(&doc, &made.features[1])["scale"],
        json!({"type": "non_uniform", "x": "d7", "y": "d8", "z": "d9"})
    );
}

/// The box of the piece a trim keeps, of the walls of the block.
fn trimmed(centre: [f64; 3], diagonal: f64) -> (Document<MockKernel>, DesignReport) {
    replayed(vec![
        rectangle_sketch(0),
        sheet(1),
        sheet(2),
        item(
            3,
            "SurfaceTrimFeature",
            json!({"_tool": [2],
                   "_trimmed": [{"body": [1], "centre": centre, "diagonal": diagonal}]}),
        ),
    ])
}

#[test]
fn a_trim_keeps_the_piece_whose_box_the_file_keeps() {
    // The walls of 40 × 20 × 10 mm.
    let diagonal = 2100.0_f64.sqrt();
    let (doc, report) = trimmed([20.0, 10.0, 5.0], diagonal);
    let made = &report.items[3];
    assert_eq!(made.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(made.input_provenance, Some(InputProvenance::Read));
    let def = def_of(&doc, &made.features[0]);
    assert_eq!(def["type"], "trim_surface", "{def}");
    assert_eq!(def["body"], json!(body_of(&report, 1)), "{def}");
    assert_eq!(def["tool"]["body"], json!(body_of(&report, 2)), "{def}");
    assert_eq!(def["keep"], json!([[20.0, 10.0, 5.0]]), "{def}");
    // Another place, another size: not the file's piece.
    for (centre, diagonal) in [
        ([20.0, 10.0, 8.0], diagonal),
        ([20.0, 10.0, 5.0], 0.5 * diagonal),
    ] {
        let (_, report) = trimmed(centre, diagonal);
        assert_ne!(
            report.items[3].outcome,
            Outcome::Parametric,
            "{}",
            report.text()
        );
    }
}

#[test]
fn an_extension_of_every_free_edge_is_an_extend() {
    let extended = |edges: u64| {
        replayed(vec![
            rectangle_sketch(0),
            sheet(1),
            item(
                2,
                "SurfaceExtendFeature",
                json!({"_body": [1], "edges": edges, "distance": param("d5", "2 mm", 0.2, "mm")}),
            ),
        ])
    };
    let (doc, report) = extended(4);
    let made = &report.items[2];
    assert_eq!(made.outcome, Outcome::Parametric, "{}", report.text());
    // How the file goes on past the edges is not read.
    assert_eq!(made.input_provenance, Some(InputProvenance::Inferred));
    let def = def_of(&doc, &made.features[0]);
    assert_eq!(def["type"], "extend_surface", "{def}");
    assert_eq!(def["body"], json!(body_of(&report, 1)), "{def}");
    assert_eq!(def["openings"].as_array().map(Vec::len), Some(1), "{def}");
    // Some of the edges only: which is not told.
    let (_, report) = extended(1);
    assert_ne!(
        report.items[2].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
}

/// A boundary between two free sections comes as the loft it is.
#[test]
fn a_boundary_between_two_sections_is_a_loft() {
    let section = |i: i64| {
        json!({"index": i, "entity": {"kind": "profile", "sketch": format!("Sketch{}", i + 1),
               "sketch_timeline_index": i}})
    };
    let (doc, report) = replayed(vec![
        rectangle_sketch(0),
        rectangle_sketch(1),
        item(
            2,
            "LoftFeature",
            json!({"isSolid": true, "isClosed": false, "loftSections": [section(0), section(1)],
                   "operation": "NewBodyFeatureOperation"}),
        ),
    ]);
    let made = &report.items[2];
    assert_eq!(made.outcome, Outcome::Parametric, "{}", report.text());
    let def = def_of(&doc, &made.features[0]);
    assert_eq!(def["type"], "loft", "{def}");
    assert_eq!(def["sections"].as_array().map(Vec::len), Some(2), "{def}");
}
