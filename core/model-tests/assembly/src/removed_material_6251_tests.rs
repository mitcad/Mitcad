// SPDX-License-Identifier: MIT
//! The material a previewed cut removes (mitcad#6251) with the mock
//! kernel's box Booleans: asked for with the preview, it names each body
//! the cut changes, what shows it, the occurrence when it is machined there
//! only (mitcad#2131), and gives the material itself; a body the tool
//! passes that is not cut is not named, nor is the tool a Combine takes
//! away. A body whose material the kernel cannot work out is named as
//! unknown instead, and the preview stays ok. An Extrude's cut of its own
//! component is what the body shares with the tool (mitcad#6499), without a
//! cut of the whole bodies. The amounts of real cuts are
//! `cli.cut_preview_removed`'s (the OCCT kernel).
//!
//! The design: a plate (10 x 10 x 5) placed at the origin and at x = 20,
//! two solids of the root at x = 40 and x = 60, and a bar of the root along
//! X over y 8 to 12, 10 high, which passes through all of them: it takes
//! y 8 to 10 of each, 100 mm3.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, Transform};
use mitcad_model_api::DocumentApi;

struct Design {
    doc: Document<MockKernel>,
    plate: ComponentUid,
    first: OccurrenceUid,
    plate_body: BodyUid,
    solid: BodyUid,
    other: BodyUid,
    bar: BodyUid,
}

fn block(doc: &mut Document<MockKernel>, corner: [f64; 2], size: [f64; 3]) -> BodyUid {
    let uid = doc
        .add_feature(
            &def(json!({"type":"box", "plane":"xy", "corner":corner,
                "length":size[0], "width":size[1], "height":size[2], "operation":"new_body"})),
            None,
        )
        .unwrap()
        .uid;
    BodyUid::new(uid, 0)
}

fn design(bar_y: f64, bar_width: f64) -> Design {
    let kernel = MockKernel::default();
    kernel.box_booleans.set(true);
    kernel.measures.set(true);
    let mut doc = Document::new(kernel);
    let (plate, first) = doc
        .create_component(Some("Plate"), Transform::IDENTITY, true)
        .unwrap();
    let plate_body = block(&mut doc, [0.0, 0.0], [10.0, 10.0, 5.0]);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.copy_occurrence(first, Some(Transform::translation([20.0, 0.0, 0.0])))
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let solid = block(&mut doc, [40.0, 0.0], [10.0, 10.0, 5.0]);
    let other = block(&mut doc, [60.0, 0.0], [10.0, 10.0, 5.0]);
    let bar = block(&mut doc, [-5.0, bar_y], [80.0, bar_width, 10.0]);
    Design {
        doc,
        plate,
        first,
        plate_body,
        solid,
        other,
        bar,
    }
}

impl Design {
    /// A Combine Cut by the bar of the bodies `picked`, each with its
    /// component and occurrence ("" for the root).
    fn cut(&self, picked: &[(ComponentUid, String, BodyUid)]) -> Value {
        let mut included: Vec<Value> = Vec::new();
        let mut bodies: Vec<Value> = Vec::new();
        for (component, occurrence, body) in picked {
            let target = json!({"component": component, "occurrence": occurrence});
            if !included.contains(&target) {
                included.push(target);
            }
            bodies.push(json!({"component": component, "occurrence": occurrence, "body": body}));
        }
        json!({"type":"combine", "tools":[self.bar], "operation":"cut",
            "cut_scope":{"context":{"component":"C0","occurrence":""},
                "targets":{"type":"explicit","included":included,"bodies":bodies}}})
    }

    fn at_first(&self) -> (ComponentUid, String, BodyUid) {
        (self.plate, self.first.to_string(), self.plate_body)
    }

    /// The report of the command's preview, asked for what it removes.
    fn preview(&mut self, mut command: Value) -> Value {
        command["removed_material"] = json!(true);
        let report = self.doc.preview(&command.to_string()).unwrap();
        let report: Value = serde_json::from_str(&report).unwrap();
        assert_eq!(report["status"], "ok", "{report}");
        report
    }
}

fn root(body: BodyUid) -> (ComponentUid, String, BodyUid) {
    (ComponentUid::ROOT, String::new(), body)
}

fn add(cut: Value) -> Value {
    json!({"cmd": "add_feature", "def": cut})
}

#[test]
fn a_cut_names_what_it_removes_of_the_bodies_it_cuts_only() {
    let mut d = design(8.0, 4.0);
    let report = d.preview(add(d.cut(&[root(d.solid)])));
    assert_eq!(
        report["removed_material"],
        json!([{"body": d.solid, "shown": [d.solid], "amount": 100.0}])
    );
    assert!(report.get("removed_material_unknown").is_none());
    let bounds = d.doc.preview_removed_shape(0).unwrap().bounds.unwrap();
    assert_eq!(
        (bounds.min, bounds.max),
        ([40.0, 8.0, 0.0], [50.0, 10.0, 5.0])
    );
    assert!(d.doc.preview_removed_shape(1).is_none());

    // The other solid checked too, then left out again.
    let report = d.preview(add(d.cut(&[root(d.solid), root(d.other)])));
    assert_eq!(
        report["removed_material"],
        json!([{"body": d.solid, "shown": [d.solid], "amount": 100.0},
               {"body": d.other, "shown": [d.other], "amount": 100.0}])
    );
    let report = d.preview(add(d.cut(&[root(d.other)])));
    assert_eq!(
        report["removed_material"],
        json!([{"body": d.other, "shown": [d.other], "amount": 100.0}])
    );
}

#[test]
fn it_is_worked_out_only_when_asked() {
    let mut d = design(8.0, 4.0);
    let command = add(d.cut(&[root(d.solid)]));
    let report = d.doc.preview(&command.to_string()).unwrap();
    let report: Value = serde_json::from_str(&report).unwrap();
    assert_eq!(report["status"], "ok");
    assert!(report.get("removed_material").is_none());
    assert!(d.doc.preview_removed_shape(0).is_none());
}

#[test]
fn a_machined_occurrence_loses_it_there_only() {
    let mut d = design(8.0, 4.0);
    let report = d.preview(add(d.cut(&[d.at_first(), root(d.solid)])));
    let removed = report["removed_material"].as_array().unwrap();
    assert_eq!(removed.len(), 2, "{report}");
    assert_eq!(removed[0]["body"], json!(d.plate_body));
    assert_eq!(removed[0]["occurrence"], json!(d.first));
    assert_eq!(removed[0]["amount"], json!(100.0));
    // Shown by the piece the occurrence has instead of the plate's body.
    let shown = removed[0]["shown"].as_array().unwrap();
    assert_eq!(shown.len(), 1);
    assert_ne!(shown[0], json!(d.plate_body));
    assert_eq!(removed[1]["body"], json!(d.solid));
    assert!(removed[1].get("occurrence").is_none());
}

#[test]
fn a_body_taken_whole_is_all_removed() {
    // The bar holds all of every body.
    let mut d = design(-1.0, 12.0);
    let report = d.preview(add(d.cut(&[d.at_first(), root(d.solid)])));
    assert_eq!(
        report["removed_material"],
        json!([{"body": d.plate_body, "shown": [d.plate_body], "amount": 500.0,
                "occurrence": d.first},
               {"body": d.solid, "shown": [d.solid], "amount": 500.0}])
    );
}

#[test]
fn an_edited_cut_is_measured_against_the_bodies_before_it() {
    let mut d = design(8.0, 4.0);
    let uid = d
        .doc
        .add_feature(&def(d.cut(&[root(d.solid)])), None)
        .unwrap()
        .uid;
    // The marker stands after the cut: its bodies are cut already.
    let cut = d.cut(&[root(d.solid), root(d.other)]);
    let report = d.preview(json!({"cmd": "edit_feature", "uid": uid, "def": cut}));
    assert_eq!(
        report["removed_material"],
        json!([{"body": d.solid, "shown": [d.solid], "amount": 100.0},
               {"body": d.other, "shown": [d.other], "amount": 100.0}])
    );
}

#[test]
fn a_body_it_cannot_be_worked_out_for_is_unknown_and_the_preview_ok() {
    let mut d = design(8.0, 4.0);
    let command = add(d.cut(&[root(d.solid), root(d.other)]));
    d.preview(command.clone());
    // The Boolean that takes what the cut left of the first solid away
    // from it fails.
    let left = d.doc.preview_body(d.solid).unwrap().history.clone();
    d.doc.kernel().boolean_fail_tools.borrow_mut().insert(left);
    let report = d.preview(command);
    assert_eq!(
        report["removed_material"],
        json!([{"body": d.other, "shown": [d.other], "amount": 100.0}])
    );
    assert_eq!(report["removed_material_unknown"], json!([d.solid]));
}

/// An Extrude Cut in the root, x 35 to 55 and y 8 to 12, 10 mm up: 100 mm3
/// of `solid`, the one body it cuts: its Local Body, or with `scoped` of the
/// root's bodies under Affected components (the bar left out).
fn bar_extruded(d: &mut Design, scoped: bool) -> Value {
    let sketch = d.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = d
        .doc
        .add_rectangle(sketch, [35.0, 8.0], &num(20.0), &num(4.0))
        .unwrap()
        .region;
    let mut cut = json!({"type":"extrude", "profiles":[{"sketch":sketch, "region":region}],
        "extent":{"type":"distance","distance":10}, "operation":"cut"});
    if scoped {
        cut["cut_scope"] = json!({"context":{"component":"C0","occurrence":""},
            "targets":{"type":"explicit", "included":[{"component":"C0","occurrence":""}],
                "excluded_bodies":[{"component":"C0","occurrence":"","body":d.bar}]}});
    } else {
        cut["participants"] = json!([d.solid]);
    }
    cut
}

/// The cuts and the intersections the kernel has made.
fn booleans(d: &Design) -> (usize, usize) {
    let kernel = d.doc.kernel();
    (kernel.count("cut"), kernel.count("intersect"))
}

#[test]
fn an_extruded_cut_is_what_the_body_shares_with_its_tool() {
    // (mitcad#6499: a cut of the body as it was by what is left of it
    // intersects all the faces the two share, seconds on a dense outline.)
    for scoped in [false, true] {
        let mut d = design(8.0, 4.0);
        // Previewed without what it removes: the feature is evaluated, and
        // the next preview takes its result.
        let command = add(bar_extruded(&mut d, scoped));
        d.doc.preview(&command.to_string()).unwrap();
        let (cuts, intersections) = booleans(&d);
        let report = d.preview(command);
        assert_eq!(
            report["removed_material"],
            json!([{"body": d.solid, "shown": [d.solid], "amount": 100.0}])
        );
        let bounds = d.doc.preview_removed_shape(0).unwrap().bounds.unwrap();
        assert_eq!(
            (bounds.min, bounds.max),
            ([40.0, 8.0, 0.0], [50.0, 10.0, 5.0])
        );
        // No cut of the whole bodies.
        assert_eq!(booleans(&d), (cuts, intersections + 1));
    }
}

#[test]
fn an_extruded_cut_of_another_component_is_not_measured_by_its_tool() {
    // The tool lies in the root's coordinates, the body it cuts in its
    // component's, 20 mm away: what they share there is not what it took.
    let mut d = design(8.0, 4.0);
    d.doc.activate_component(ComponentUid::ROOT).unwrap();
    let (slab, at) = d
        .doc
        .create_component(Some("Slab"), Transform::translation([80.0, 0.0, 0.0]), true)
        .unwrap();
    let slab_body = block(&mut d.doc, [0.0, 0.0], [10.0, 10.0, 5.0]);
    d.doc.activate_component(ComponentUid::ROOT).unwrap();
    let sketch = d.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = d
        .doc
        .add_rectangle(sketch, [75.0, 8.0], &num(20.0), &num(4.0))
        .unwrap()
        .region;
    let command = add(json!({"type":"extrude",
        "profiles":[{"sketch":sketch, "region":region}],
        "extent":{"type":"distance","distance":10}, "operation":"cut",
        "cut_scope":{"context":{"component":"C0","occurrence":""},
            "targets":{"type":"explicit",
                "included":[{"component":slab, "occurrence":at.to_string()}]}}}));
    let (_, intersections) = booleans(&d);
    let report = d.preview(command);
    assert_eq!(
        report["removed_material"],
        json!([{"body": slab_body, "shown": [slab_body], "amount": 100.0}])
    );
    let bounds = d.doc.preview_removed_shape(0).unwrap().bounds.unwrap();
    assert_eq!(
        (bounds.min, bounds.max),
        ([0.0, 8.0, 0.0], [10.0, 10.0, 5.0])
    );
    assert_eq!(booleans(&d).1, intersections);
}
