// SPDX-License-Identifier: MIT
//! Analyses of a body that Move Features into a Component moves show what
//! they showed (mitcad#6520), with the mock kernel: a section on its face, a
//! minimum distance, an interference check and a draft along its face, into
//! a new component and into an existing one placed otherwise. A section
//! through the axis of a round face, which starts its turn from the axes of
//! the face's component, keeps its plane there.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::{CurveGeometry, SurfaceGeometry};
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::EdgeName;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query(doc: &Doc, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn kept(doc: &Doc) -> Value {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["analyses"].clone()
}

fn shown(doc: &Doc) -> Vec<Value> {
    let analyses = query(doc, json!({"query": "analyses"}));
    let analyses = analyses.as_array().unwrap().clone();
    for analysis in &analyses {
        assert_eq!(analysis["error"], Value::Null, "{analysis}");
    }
    analyses
}

fn vector(value: &Value) -> [f64; 3] {
    std::array::from_fn(|i| value[i].as_f64().unwrap_or_else(|| panic!("{value}")))
}

/// The normal and the distance from the origin of a section's plane. (The
/// point it is given by may be another of the same plane.)
fn plane(analysis: &Value) -> [f64; 4] {
    let section = &analysis["section"];
    let (o, n) = (vector(&section["origin"]), vector(&section["normal"]));
    [n[0], n[1], n[2], o[0] * n[0] + o[1] * n[1] + o[2] * n[2]]
}

#[track_caller]
fn same(now: &[f64], was: &[f64]) {
    let near = now.iter().zip(was).all(|(a, b)| (a - b).abs() < 1e-6);
    assert!(now.len() == was.len() && near, "{now:?} is not {was:?}");
}

/// Quarter turn about Z, then a move.
fn turned(translation: [f64; 3]) -> Transform {
    Transform {
        linear: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        translation,
    }
}

/// A box in the active component, by an extrusion.
fn extrude(doc: &mut Doc, corner: [f64; 2], width: f64, height: f64) -> BodyUid {
    let sketch = run(doc, json!({"cmd": "sketch.create"}))["uid"].clone();
    run(
        doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": corner,
               "width": width, "height": 20}),
    );
    let made = run(
        doc,
        json!({"cmd": "add_feature", "def": {
            "type": "extrude", "profiles": [{"sketch": sketch, "region": R}],
            "extent": {"type": "distance", "distance": height}, "operation": "new_body"}}),
    );
    BodyUid::new(made["uid"].as_str().unwrap().parse().unwrap(), 0)
}

/// The path that places a body's component, its only one.
fn path_of(doc: &Doc, body: BodyUid) -> String {
    let component = doc.body_component(body).unwrap();
    let paths = doc.assembly().paths_to(component);
    assert_eq!(paths.len(), 1, "{paths:?}");
    let steps: Vec<String> = paths[0].iter().map(ToString::to_string).collect();
    steps.join("/")
}

/// A block of 20 mm in `Arm`, 50 up; a wall in the root that overlaps it
/// 5 x 20 x 10 and a post 30 from it.
struct Rig {
    doc: Doc,
    arm: (ComponentUid, OccurrenceUid),
    bin: (ComponentUid, OccurrenceUid),
    block: BodyUid,
}

impl Rig {
    fn new() -> Self {
        let mut doc = Document::new(MockKernel::default());
        doc.kernel().measures_selections.set(true);
        doc.kernel().box_interferences.set(true);
        let above = Transform::translation([0.0, 0.0, 50.0]);
        let arm = doc.create_component(Some("Arm"), above, true).unwrap();
        let block = extrude(&mut doc, [0.0, 0.0], 20.0, 20.0);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let wall = extrude(&mut doc, [15.0, 0.0], 20.0, 60.0);
        let post = extrude(&mut doc, [50.0, 0.0], 10.0, 60.0);
        let bin = doc
            .create_component(Some("Bin"), turned([100.0, 0.0, 0.0]), false)
            .unwrap();
        let top = json!({"body": block, "face": format!("{}:end({R})", block.feature)});
        for def in [
            json!({"type": "section", "plane": top, "occurrence": arm.1, "offset": -5}),
            json!({"type": "minimum_distance", "first": [{"body": block, "occurrence": arm.1}],
                   "second": [{"body": post}]}),
            json!({"type": "interference",
                   "bodies": [{"body": block, "occurrence": arm.1}, wall]}),
            json!({"type": "draft", "bodies": [block], "pull": top, "occurrence": arm.1}),
        ] {
            run(&mut doc, json!({"cmd": "add_analysis", "def": def}));
        }
        Self {
            doc,
            arm,
            bin,
            block,
        }
    }

    /// What the analyses find, as numbers of the design.
    fn found(&self) -> Vec<f64> {
        let analyses = shown(&self.doc);
        let name = |i: usize| analyses[i]["name"].clone();
        let mut found = plane(&analyses[0]).to_vec();
        let distance = query(
            &self.doc,
            json!({"query": "minimum_distance", "name": name(1)}),
        );
        found.extend(distance["distance"].as_f64());
        let overlaps = query(&self.doc, json!({"query": "interference", "name": name(2)}));
        let pairs = overlaps["pairs"].as_array().unwrap();
        found.extend(pairs.iter().filter_map(|pair| pair["volume"].as_f64()));
        found.extend(vector(&analyses[3]["pull_direction"]));
        found
    }
}

#[test]
fn analyses_of_a_moved_body_show_what_they_showed() {
    let wanted = [
        &[0.0, 0.0, 1.0, 65.0][..],
        &[30.0],
        &[1000.0],
        &[0.0, 0.0, 1.0],
    ]
    .concat();
    for into in ["child", "new", "existing"] {
        let mut rig = Rig::new();
        same(&rig.found(), &wanted);
        let was = kept(&rig.doc);
        let mut command = json!({"cmd": "move_to_component", "component": rig.arm.0});
        let destination = match into {
            "new" => json!({"kind": "new", "parent": "C0", "parent_occurrence": "",
                            "name": "Moved"}),
            "existing" => json!({"kind": "existing", "component": rig.bin.0,
                                 "occurrence": rig.bin.1}),
            _ => Value::Null,
        };
        if !destination.is_null() {
            let features: Vec<_> = rig
                .doc
                .features()
                .filter(|f| f.component == rig.arm.0)
                .map(|f| f.uid)
                .collect();
            command["features"] = json!(features);
            command["source_occurrence"] = json!(rig.arm.1);
            command["destination"] = destination;
        }
        run(&mut rig.doc, command);

        let at = path_of(&rig.doc, rig.block);
        assert_ne!(at, rig.arm.1.to_string(), "{into}");
        let now = kept(&rig.doc);
        for path in [
            &now[0]["occurrence"],
            &now[1]["first"][0]["occurrence"],
            &now[2]["bodies"][0]["occurrence"],
            &now[3]["occurrence"],
        ] {
            assert_eq!(*path, json!(at), "{into}: {now}");
        }
        assert_eq!(now[1]["second"], was[1]["second"], "{into}");
        assert_eq!(now[2]["bodies"][1], was[2]["bodies"][1], "{into}");
        same(&rig.found(), &wanted);

        rig.doc.undo().unwrap();
        assert_eq!(kept(&rig.doc), was, "{into}");
        same(&rig.found(), &wanted);
    }
}

/// A peg about the design's Z goes into a component turned a quarter about
/// Z, and into one turned over about X, where the peg's axis points the
/// other way: sections through its axis, one turned about the edge of its
/// top, and a draft along that edge's axis are as they were.
#[test]
fn sections_through_a_moved_axis_stay_in_place() {
    let over = Transform {
        linear: [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]],
        translation: [0.0; 3],
    };
    for placed in [turned([0.0; 3]), over] {
        let mut doc = Document::new(MockKernel::default());
        let (arm_component, arm) = doc
            .create_component(Some("Arm"), Transform::IDENTITY, true)
            .unwrap();
        run(
            &mut doc,
            json!([
                {"cmd": "sketch.create"},
                {"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 10},
                {"cmd": "add_feature", "def": {"type": "extrude",
                  "profiles": [{"sketch": "F1", "region": "r{c1}"}],
                  "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            ]),
        );
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let (bin_component, bin) = doc.create_component(Some("Bin"), placed, false).unwrap();
        // The axis lies on the same line in both components, so the kernel
        // describes the face and the edge alike in both.
        let side = "F2:side(c1)";
        doc.kernel().surfaces.borrow_mut().insert(
            side.to_owned(),
            SurfaceGeometry::Cylinder {
                origin: [0.0; 3],
                axis: [0.0, 0.0, 1.0],
                radius: 5.0,
            },
        );
        let rim: EdgeName = format!("E{{{side}|F2:end(r{{c1}})}}").parse().unwrap();
        doc.kernel().edge_curves.borrow_mut().insert(
            rim.to_string(),
            CurveGeometry::Circle {
                center: [0.0; 3],
                normal: [0.0, 0.0, 1.0],
                radius: 5.0,
                start: [5.0, 0.0, 0.0],
                end: [5.0, 0.0, 0.0],
            },
        );
        let peg = json!({"body": "F2.b0", "face": side});
        let rim = json!({"body": "F2.b0", "edge": rim.to_string()});
        for def in [
            json!({"type": "section", "plane": peg, "occurrence": arm, "angle": 0.3,
                   "offset": 1}),
            json!({"type": "section", "plane": "xz", "axis": rim, "axis_occurrence": arm,
                   "angle": 0.3, "offset": 1}),
            json!({"type": "section", "plane": peg, "occurrence": arm, "axis": rim,
                   "axis_occurrence": arm, "angle": 0.3, "offset": 1, "flip": true}),
            json!({"type": "draft", "bodies": ["F2.b0"], "pull": rim, "occurrence": arm}),
        ] {
            run(&mut doc, json!({"cmd": "add_analysis", "def": def}));
        }
        let (was, before) = (kept(&doc), shown(&doc));

        run(
            &mut doc,
            json!({"cmd": "move_to_component", "component": arm_component,
                   "features": ["F1", "F2"], "source_occurrence": arm,
                   "destination": {"kind": "existing", "component": bin_component,
                                   "occurrence": bin}}),
        );
        let (now, after) = (kept(&doc), shown(&doc));
        assert_eq!(now[0]["occurrence"], json!(bin), "{now}");
        assert_eq!(now[1]["axis_occurrence"], json!(bin), "{now}");
        assert_eq!(now[3]["occurrence"], json!(bin), "{now}");
        // Its turn starts elsewhere there.
        let angle = now[0]["angle"].as_f64().unwrap();
        assert!((angle - 0.3).abs() > 0.1, "{now}");
        for (after, before) in after.iter().zip(&before).take(3) {
            same(&plane(after), &plane(before));
        }
        same(
            &vector(&after[3]["pull_direction"]),
            &vector(&before[3]["pull_direction"]),
        );

        doc.undo().unwrap();
        assert_eq!(kept(&doc), was);
    }
}
