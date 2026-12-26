// SPDX-License-Identifier: MIT
//! Shared by the topic modules: the measuring mock kernel, the stored-geometry
//! fixture and the builders of the block design and of sketches.

use super::*;
use mitcad_model_api::DocumentApi;

pub(super) fn dump(value: Value) -> Dump {
    Dump::from_json(&value.to_string()).expect("a dump")
}

pub(super) fn param(name: &str, expression: &str, value: f64, unit: &str) -> Value {
    json!({"kind": "parameter", "name": name, "expression": expression, "value": value, "unit": unit})
}

/// A 40 x 20 mm rectangle on XY from (0, 0) (cm in the IR), its width
/// dimensioned with d1.
pub(super) fn rectangle_sketch(index: i64) -> Value {
    let p = |id: &str, x: f64, y: f64| json!({"id": id, "xyz": [x, y, 0.0]});
    let line = |id: &str, a: &str, b: &str| json!({"id": id, "type": "SketchLine", "startSketchPoint": a, "endSketchPoint": b});
    json!({
        "index": index, "name": format!("Sketch{}", index + 1), "objectType": "Sketch",
        "detail": {
            "referencePlane": {"kind": "construction_plane", "name": "XY", "origin": "XY"},
            "model_frame": {"sketch_to_model": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                                                [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
            "points": [p("p0", 0.0, 0.0), p("p1", 4.0, 0.0), p("p2", 4.0, 2.0), p("p3", 0.0, 2.0)],
            "curves": [line("c0", "p0", "p1"), line("c1", "p1", "p2"),
                       line("c2", "p2", "p3"), line("c3", "p3", "p0")],
            "constraints": [
                {"id": "k0", "type": "HorizontalConstraint", "refs": {"entities": ["c0"]}},
                {"id": "k1", "type": "VerticalConstraint", "refs": {"entities": ["c1"]}},
                {"id": "k2", "type": "PolygonConstraint", "refs": {"entities": ["c0", "c1"]}}
            ],
            "dimensions": [
                {"id": "d0", "type": "SketchLinearDimension",
                 "parameter": param("d1", "40 mm", 4.0, "mm"),
                 "props": {"orientation": "HorizontalDimensionOrientation"},
                 "refs": {"entities": ["p0", "p1"]}, "textPosition": [2.0, -0.5, 0.0]}
            ]
        }
    })
}

pub(super) fn extrude(index: i64, sketch: i64, operation: &str, distance: &str) -> Value {
    json!({
        "index": index, "name": format!("Extrude{index}"), "objectType": "ExtrudeFeature",
        "detail": {
            "operation": operation,
            "profile": [{"kind": "profile", "sketch": "Sketch1", "sketch_timeline_index": sketch}],
            "extentType": "OneSideFeatureExtentType",
            "extentOne": {"_type": "DistanceExtentDefinition",
                          "distance": param(distance, "10 mm", 1.0, "mm")},
            "taperAngleOne": param("d3", "0.0 deg", 0.0, "deg")
        },
        "_f3d": {"extrude": {"operation_code": 4, "direction": 1.0}}
    })
}

pub(super) fn block_dump() -> Dump {
    dump(json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "f3d_stream", "file": "block.f3d"},
        "parameters": {
            "user": [{"name": "width", "expression": "height * 2", "value": 4.0, "unit": "mm"},
                     {"name": "height", "expression": "20 mm", "value": 2.0, "unit": "mm",
                      "isFavorite": true}],
            "model": [
                {"name": "d1", "expression": "width", "value": 4.0, "unit": "mm",
                 "createdBy": {"kind": "sketch_dimension", "sketch": "Sketch1",
                               "sketch_timeline_index": 0, "id": "d0"}},
                {"name": "d2", "expression": "10 mm", "value": 1.0, "unit": "mm",
                 "createdBy": {"kind": "feature", "objectType": "ExtrudeFeature",
                               "name": "Extrude1", "timeline_index": 1}},
                {"name": "d3", "expression": "0.0 deg", "value": 0.0, "unit": "deg",
                 "createdBy": {"kind": "feature", "objectType": "ExtrudeFeature",
                               "name": "Extrude1", "timeline_index": 1}}
            ]
        },
        "timeline": {"items": [rectangle_sketch(0), extrude(1, 0, "NewBodyFeatureOperation", "d2")]}
    }))
}

pub(super) fn import(doc: &mut Document<MockKernel>, dump: &Dump) -> DesignReport {
    import_design(doc, dump, &mut NoGeometry, &Options::default())
}

/// The mock kernel of the tests that measure (the mock's module `replay`): a
/// solid's "volume" and "area" come from its history and face names, so the
/// same operations give the same values in another document. A test that
/// needs more of it sets that on top
/// (`MockKernel { edge_points: true, ..replay_kernel() }`).
pub(super) fn replay_kernel() -> MockKernel {
    MockKernel {
        replays: true,
        ..MockKernel::default()
    }
}

/// The import's clock at the wall clock's pace for the whole test process
/// (mitcad#874): a test whose outcome hangs on a time limit (the item's,
/// a share, the design's, a definition's own) calls it first, so that the
/// limit runs out when the test expects however loaded the machine is.
pub(super) fn wall_clock() {
    mitcad_model::monitor::wall_pace_for_tests();
}

/// `value` (a report, or a part of one, as JSON) without the times the
/// import measured, at any depth: an item's `seconds` (mitcad#4796), its
/// definitions' part of it, `evaluated_seconds` (mitcad#5048), a
/// referenced document's `seconds`, and any later `…_seconds`. Two imports
/// that build the same differ in them by a hundredth of a second now and
/// then (mitcad#5060); everything else the report says stays to compare.
pub(super) fn unmeasured(mut value: Value) -> Value {
    fn strip(value: &mut Value) {
        match value {
            Value::Object(fields) => {
                fields.retain(|key, _| key != "seconds" && !key.ends_with("_seconds"));
                fields.values_mut().for_each(strip);
            }
            Value::Array(values) => values.iter_mut().for_each(strip),
            _ => {}
        }
    }
    strip(&mut value);
    value
}

/// The whole report as its JSON gives it, without the measured times
/// ([`unmeasured`]).
pub(super) fn unmeasured_report(report: &DesignReport) -> Value {
    unmeasured(serde_json::to_value(report).unwrap())
}

/// History states and stored bodies given by the test.
#[derive(Default)]
pub(super) struct TestGeometry {
    pub(super) states: Vec<Vec<MockShape>>,
    /// The state each item made, by item index.
    pub(super) items: HashMap<i64, usize>,
    /// States that cannot be built.
    pub(super) broken: Vec<usize>,
    /// The component (object id) of every body and of the items' states.
    pub(super) component: Option<u64>,
    /// Bodies have ids: the same shape in different states the same.
    pub(super) ids: bool,
    /// Items whose state the history does not hold (suppressed).
    pub(super) without_result: Vec<i64>,
    /// Items whose operation changed no body (failed in the file).
    pub(super) unchanged: Vec<i64>,
    /// Items naming an earlier item's operation (failed in the file).
    pub(super) shared: Vec<i64>,
    /// The state before the operations no item names right before an
    /// item's own, by item index.
    pub(super) starts: HashMap<i64, usize>,
    /// Per state, the lineage (`StoredBody::lineage`) of each body.
    pub(super) lineages: Vec<Vec<u64>>,
    /// The states `release_before` was given, in order.
    pub(super) released_before: Vec<usize>,
}

impl StoredGeometry<MockShape> for TestGeometry {
    fn state_count(&mut self) -> usize {
        self.states.len()
    }

    fn item_state(&mut self, index: i64) -> Option<usize> {
        self.items.get(&index).copied()
    }

    fn item_without_result(&mut self, index: i64) -> bool {
        self.without_result.contains(&index)
    }

    fn item_unchanged(&mut self, index: i64) -> bool {
        self.unchanged.contains(&index)
    }

    fn item_start(&mut self, index: i64) -> Option<usize> {
        self.starts.get(&index).copied()
    }

    fn item_shares_operation(&mut self, index: i64) -> bool {
        self.shared.contains(&index)
    }

    fn state(&mut self, index: usize) -> Result<Vec<StoredBody<MockShape>>, String> {
        if self.broken.contains(&index) {
            return Err(format!("state {index} cannot be built"));
        }
        Ok(self.states[index]
            .iter()
            .enumerate()
            .map(|(i, shape)| StoredBody {
                shape: shape.clone(),
                name: None,
                source: format!("state {index} body {i}"),
                component: self.component,
                id: self
                    .ids
                    .then(|| self.states.iter().flatten().position(|s| s == shape))
                    .flatten()
                    .map(|p| p as u64),
                lineage: self.lineages.get(index).and_then(|l| l.get(i)).copied(),
            })
            .collect())
    }

    fn final_bodies(&mut self) -> Result<Vec<StoredBody<MockShape>>, String> {
        let last = self.states.len() - 1;
        self.state(last)
    }

    fn item_components(&mut self, index: i64) -> Option<Vec<u64>> {
        self.items
            .contains_key(&index)
            .then(|| self.component.into_iter().collect())
    }

    fn release_before(&mut self, state: usize) {
        self.released_before.push(state);
    }
}

pub(super) fn shapes(doc: &Document<MockKernel>) -> Vec<MockShape> {
    doc.bodies().iter().map(|b| b.shape.clone()).collect()
}

/// Two rectangles side by side: 40 x 20 and 10 x 20 mm.
pub(super) fn two_rectangles(index: i64) -> Value {
    let p = |id: &str, x: f64, y: f64| json!({"id": id, "xyz": [x, y, 0.0]});
    let line = |id: &str, a: &str, b: &str| json!({"id": id, "type": "SketchLine", "startSketchPoint": a, "endSketchPoint": b});
    json!({
        "index": index, "name": format!("Sketch{}", index + 1), "objectType": "Sketch",
        "detail": {
            "referencePlane": {"kind": "construction_plane", "name": "XY", "origin": "XY"},
            "model_frame": {"sketch_to_model": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                                                [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
            "points": [p("p0", 0.0, 0.0), p("p1", 4.0, 0.0), p("p2", 4.0, 2.0), p("p3", 0.0, 2.0),
                       p("p4", 5.0, 0.0), p("p5", 6.0, 0.0), p("p6", 6.0, 2.0), p("p7", 5.0, 2.0)],
            "curves": [line("c0", "p0", "p1"), line("c1", "p1", "p2"),
                       line("c2", "p2", "p3"), line("c3", "p3", "p0"),
                       line("c4", "p4", "p5"), line("c5", "p5", "p6"),
                       line("c6", "p6", "p7"), line("c7", "p7", "p4")]
        }
    })
}

pub(super) fn timeline_dump(items: Vec<Value>) -> Dump {
    dump(json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "f3d_stream", "file": "test.f3d"},
        "parameters": {"model": [
            {"name": "d2", "expression": "10 mm", "value": 1.0, "unit": "mm"},
            {"name": "d3", "expression": "0.0 deg", "value": 0.0, "unit": "deg"},
            {"name": "d5", "expression": "2 mm", "value": 0.2, "unit": "mm"}
        ]},
        "timeline": {"items": items}
    }))
}

pub(super) fn add(doc: &mut Document<MockKernel>, def: Value) {
    let def: FeatureDef<mitcad_model::ValueInput> = serde_json::from_value(def).unwrap();
    let added = doc.add_feature(&def, None).unwrap();
    assert_eq!(doc.status(added.uid).and_then(|s| s.error()), None);
}

/// The two rectangles with their curves' geometry and an extrusion whose
/// decoded profile loops select the small one (mitcad#96).
pub(super) fn decoded_small_rectangle() -> Vec<Value> {
    let mut sketch = two_rectangles(0);
    let corners = [
        ([0.0, 0.0], [4.0, 0.0]),
        ([4.0, 0.0], [4.0, 2.0]),
        ([4.0, 2.0], [0.0, 2.0]),
        ([0.0, 2.0], [0.0, 0.0]),
        ([5.0, 0.0], [6.0, 0.0]),
        ([6.0, 0.0], [6.0, 2.0]),
        ([6.0, 2.0], [5.0, 2.0]),
        ([5.0, 2.0], [5.0, 0.0]),
    ];
    for (c, (a, b)) in sketch["detail"]["curves"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .zip(corners)
    {
        c["geometry"] = json!({"type": "Line3D", "startPoint": [a[0], a[1], 0.0],
                               "endPoint": [b[0], b[1], 0.0]});
    }
    let record = |id: &str, k: u64| {
        json!({"id": id, "primary": k, "secondary": 0, "tag": 3, "reversed": false,
               "piece": 1, "pieces": 1})
    };
    let mut item = extrude(1, 0, "NewBodyFeatureOperation", "d2");
    item["detail"]["_f3d_profile_loops"] = json!([{"loops": [{"outer": true, "curves": [
        record("c4", 4), record("c5", 5), record("c6", 6), record("c7", 7)]}], "children": []}]);
    vec![sketch, item]
}

/// A fillet whose edges the decoder does not give, and an extrusion after
/// it.
pub(super) fn fillet_item(index: i64) -> Value {
    json!({"index": index, "name": "Fillet1", "objectType": "FilletFeature",
           "detail": {"edgeSets": [{"radius": param("d5", "2 mm", 0.2, "mm")}]}})
}

/// The block's history: nothing, the block, the block joined again.
pub(super) fn block_history(broken: Vec<usize>) -> (Vec<Value>, TestGeometry) {
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        extrude(2, 0, "JoinFeatureOperation", "d2"),
    ];
    let mut reference = Document::new(replay_kernel());
    import_design(
        &mut reference,
        &timeline_dump(items[..2].to_vec()),
        &mut NoGeometry,
        &Options::default(),
    );
    let block = shapes(&reference);
    let region = "r{c5[c8,c6],c6[c5,c7],c7[c6,c8],c8[c7,c5]}";
    add(
        &mut reference,
        json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": region}],
               "extent": {"type": "distance", "distance": "d2"}, "flip": false,
               "operation": "join"}),
    );
    let geometry = TestGeometry {
        states: vec![Vec::new(), block, shapes(&reference)],
        items: HashMap::from([(1, 1), (2, 2)]),
        broken,
        component: None,
        ids: false,
        ..TestGeometry::default()
    };
    (items, geometry)
}

/// A circle of 10 mm diameter on XY (cm in the IR).
pub(super) fn circle_sketch(index: i64) -> Value {
    json!({
        "index": index, "name": format!("Sketch{}", index + 1), "objectType": "Sketch",
        "detail": {
            "referencePlane": {"kind": "construction_plane", "name": "XY", "origin": "XY"},
            "model_frame": {"sketch_to_model": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                                                [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
            "points": [{"id": "p0", "xyz": [2.0, 1.0, 0.0]}],
            "curves": [{"id": "c0", "type": "SketchCircle", "centerSketchPoint": "p0", "radius": 0.5}]
        }
    })
}

/// A thread item as the decoder gives it: its size, flags and the face
/// found in the history (its cylinder's axis as the file has it, `axis_z`
/// along z; a point on it, cm).
pub(super) fn thread_item(
    index: i64,
    info: Value,
    full: bool,
    axis_z: f64,
    point: [f64; 3],
) -> Value {
    json!({
        "index": index, "name": format!("Thread{index}"), "objectType": "ThreadFeature",
        "detail": {
            "threadInfo": info, "isModeled": false, "isFullLength": full,
            "threadLength": param("d4", "12 mm", 1.2, "mm"),
            "threadOffset": param("d5", "1 mm", 0.1, "mm"),
            "threadLocation": "HighEndThreadLocation",
            "inputCylindricalFaces": [{
                "kind": "face", "objectType": "BRepFace",
                "geometry": {"type": "Cylinder", "origin": [2.0, 1.0, 0.0],
                             "axis": [0.0, 0.0, axis_z], "radius": 0.5},
                "point_on_face": point,
                "_f3d": {"recipe": "bounded_face", "found": "before state 2"}
            }]
        }
    })
}

/// The block dump with components: the root (object 3), Plate (10) placed
/// twice 10 cm apart, each with Pin (20) 1 cm along X in it, and an
/// occurrence of a component of another document.
pub(super) fn assembly_dump(named: bool) -> Dump {
    let mut value: Value = serde_json::to_value(block_dump()).unwrap();
    let matrix = |x: f64| {
        json!([
            [1.0, 0.0, 0.0, x],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0]
        ])
    };
    let pin = json!({"component": "Pin", "isReferencedComponent": false,
                     "_f3d": {"component_object": 20, "local_transform": matrix(1.0)}, "children": []});
    value["document"] = json!({"root_component": "Assembly"});
    value["components"] = json!([
        {"name": "Assembly", "is_root": true, "_f3d": {"object_id": 3}},
        {"name": "Plate", "_f3d": {"object_id": 10}},
        {"name": "Pin", "_f3d": {"object_id": 20}}]);
    value["occurrences"] = json!([
        {"component": "Plate", "transform": matrix(0.0), "isGrounded": true,
         "_f3d": {"component_object": 10}, "children": [pin]},
        {"component": "Plate", "transform": matrix(10.0), "isLightBulbOn": false,
         "_f3d": {"component_object": 10}, "children": [pin]},
        {"component": null, "isReferencedComponent": true, "transform": matrix(0.0),
         "_f3d": {"component_object": 3, "external_key": "00ff"}}]);
    if named {
        value["timeline"]["items"][1]["component"] = json!("Plate");
    }
    Dump::from_json(&value.to_string()).unwrap()
}

/// The smaller of the two rectangles' regions in Sketch1 (F1), 10 x 20 mm.
pub(super) const SMALL: &str = "r{c13[c16,c14],c14[c13,c15],c15[c14,c16],c16[c15,c13]}";

/// A document with Sketch1 of the two rectangles (F1) and the features
/// `defs` after it, made by the plain test kernel: the file's bodies.
pub(super) fn reference(defs: Vec<Value>) -> Document<MockKernel> {
    let mut doc = Document::new(replay_kernel());
    import_design(
        &mut doc,
        &timeline_dump(vec![two_rectangles(0)]),
        &mut NoGeometry,
        &Options::default(),
    );
    for def in defs {
        add(&mut doc, def);
    }
    doc
}

pub(super) fn extrusion_of(region: &str) -> Value {
    json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": region}],
           "extent": {"type": "distance", "distance": 10}, "operation": "new_body"})
}

// Polygons, sketch patterns, offsets and concentric circle dimensions
// (mitcad#36).

/// A dump of one sketch on XY with the given model parameters.
pub(super) fn group_sketch_dump(
    params: Vec<Value>,
    points: Vec<Value>,
    curves: Vec<Value>,
    constraints: Value,
    dimensions: Value,
) -> Dump {
    dump(json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "f3d_stream", "file": "groups.f3d"},
        "parameters": {"model": params},
        "timeline": {"items": [{
            "index": 0, "name": "Sketch1", "objectType": "Sketch",
            "detail": {
                "referencePlane": {"kind": "construction_plane", "name": "XY", "origin": "XY"},
                "model_frame": {"sketch_to_model": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                                                    [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
                "points": points, "curves": curves,
                "constraints": constraints, "dimensions": dimensions
            }
        }]}
    }))
}

pub(super) fn gpoint(id: &str, x: f64, y: f64) -> Value {
    json!({"id": id, "xyz": [x, y, 0.0]})
}

pub(super) fn gfixed(id: &str, x: f64, y: f64) -> Value {
    json!({"id": id, "xyz": [x, y, 0.0], "isFixed": true})
}

pub(super) fn gline(id: &str, a: &str, b: &str) -> Value {
    json!({"id": id, "type": "SketchLine", "startSketchPoint": a, "endSketchPoint": b})
}

pub(super) fn gcircle(id: &str, center: &str, radius: f64) -> Value {
    json!({"id": id, "type": "SketchCircle", "centerSketchPoint": center, "radius": radius})
}

pub(super) fn sketch_query(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(&doc.query(r#"{"query": "sketch", "uid": "F1"}"#).unwrap()).unwrap()
}

/// The id of the point at `at` (sketch mm).
pub(super) fn point_at(s: &Value, at: [f64; 2]) -> String {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| {
            e["type"] == "point"
                && (e["at"][0].as_f64().unwrap() - at[0]).abs() < 1e-6
                && (e["at"][1].as_f64().unwrap() - at[1]).abs() < 1e-6
        })
        .unwrap_or_else(|| panic!("a point at {at:?}"))["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

pub(super) fn entity<'a>(s: &'a Value, id: &str) -> &'a Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("{id}"))
}

pub(super) fn at(s: &Value, id: &str) -> [f64; 2] {
    let e = entity(s, id);
    [e["at"][0].as_f64().unwrap(), e["at"][1].as_f64().unwrap()]
}

pub(super) fn radius(s: &Value, id: &str) -> f64 {
    entity(s, id)["geometry"]["radius"].as_f64().unwrap()
}

pub(super) fn assert_parametric(report: &DesignReport) {
    assert_eq!(
        report.items[0].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
}

/// The large rectangle of `two_rectangles` (Mitcad's key; [`SMALL`] the
/// small one).
pub(super) const LARGE: &str = "r{c9[c12,c10],c10[c9,c11],c11[c10,c12],c12[c11,c9]}";

/// One profile of the two rectangles extruded as a new body by 10 mm (the
/// decoded direction along the sketch's normal first), against the file's
/// state `right`: an extrusion of a region by a distance (mm), flipped or
/// not, which the history names when `known`; `slow` extrusions take
/// long (mitcad#78). The report, the definition of the item's feature
/// (when it has one), how many slow extrusions were asked for, and the
/// seconds the import took.
pub(super) fn slow_profile_import(
    known: bool,
    right: (&str, f64, bool),
    slow: SlowExtrusions,
    item_seconds: f64,
) -> (DesignReport, Value, usize, f64) {
    slow_profile_import_failing(known, right, slow, item_seconds, false)
}

/// [`slow_profile_import`], the slow extrusions failing once their time has
/// run where `fails` ([`MockKernel::slow_fails`], mitcad#4880).
pub(super) fn slow_profile_import_failing(
    known: bool,
    right: (&str, f64, bool),
    slow: SlowExtrusions,
    item_seconds: f64,
    fails: bool,
) -> (DesignReport, Value, usize, f64) {
    let items = vec![
        two_rectangles(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let kernel = || MockKernel {
        directed: true,
        ..replay_kernel()
    };
    let mut reference = Document::new(kernel());
    import_design(
        &mut reference,
        &timeline_dump(items[..1].to_vec()),
        &mut NoGeometry,
        &Options::default(),
    );
    let (region, distance, flip) = right;
    add(
        &mut reference,
        json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": region}],
               "extent": {"type": "distance", "distance": distance}, "flip": flip,
               "operation": "new_body"}),
    );
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), shapes(&reference)],
        items: if known {
            HashMap::from([(1, 1)])
        } else {
            HashMap::new()
        },
        ..TestGeometry::default()
    };
    let mut doc = Document::new(MockKernel {
        slow: Some(slow),
        slow_fails: fails,
        ..kernel()
    });
    let started = std::time::Instant::now();
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut geometry,
        &Options {
            item_seconds,
            ..Options::default()
        },
    );
    let elapsed = started.elapsed().as_secs_f64();
    let def = report.items[1]
        .features
        .first()
        .and_then(|uid| {
            doc.query(&format!(r#"{{"query": "feature", "uid": "{uid}"}}"#))
                .ok()
        })
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .map(|def| def["def"].clone())
        .unwrap_or_default();
    (report, def, doc.kernel().slow_calls.get(), elapsed)
}
