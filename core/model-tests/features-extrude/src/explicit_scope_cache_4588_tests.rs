// SPDX-License-Identifier: MIT
//! A saved explicit cut scope reads only what it names (mitcad#4588, GitHub
//! mitcad/Mitcad#1603): a cut of its own component only keeps its result
//! when other parts move, or when its own occurrence moves with its bodies,
//! as a Local Bodies cut does; one that also includes another part reads
//! where that part lies against its own. The open command's preview still
//! lists every component the cut reaches, and cuts the same. A side To
//! Next and a hole read every component as before.
//!
//! Three components, each a 10 mm box at its origin, placed 20 mm apart
//! along z: A (C1, O1), B (C2, O2) and C (C3, O3). A's own sketch has a
//! 4 x 4 square inside its box; extruded 60 mm up it goes through all
//! three boxes.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus, Transform};

struct Parts {
    doc: Document<MockKernel>,
    /// A's, B's and C's box features and bodies.
    boxes: [FeatureUid; 3],
    bodies: [BodyUid; 3],
    sketch: FeatureUid,
    region: Value,
}

const A: OccurrenceUid = OccurrenceUid(1);
const B: OccurrenceUid = OccurrenceUid(2);
const C: OccurrenceUid = OccurrenceUid(3);

fn parts() -> Parts {
    let mut doc = Document::new(MockKernel::default());
    let mut boxes = Vec::new();
    for (i, name) in ["A", "B", "C"].into_iter().enumerate() {
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let (_, occurrence) = doc
            .create_component(
                Some(name),
                Transform::translation([0.0, 0.0, i as f64 * 20.0]),
                true,
            )
            .unwrap();
        assert_eq!(occurrence, OccurrenceUid(i as u32 + 1));
        boxes.push(
            doc.add_feature(
                &def(
                    json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 10,
                            "width": 10, "height": 10, "operation": "new_body"}),
                ),
                None,
            )
            .unwrap()
            .uid,
        );
    }
    doc.activate_component(ComponentUid(1)).unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [2.0, 2.0], &num(4.0), &num(4.0))
        .unwrap()
        .region;
    let boxes: [FeatureUid; 3] = boxes.try_into().unwrap();
    Parts {
        doc,
        bodies: boxes.map(|b| BodyUid::new(b, 0)),
        boxes,
        sketch,
        region: serde_json::to_value(region).unwrap(),
    }
}

/// A's context and an explicit scope including `included` (A's at O1).
fn explicit(included: &[(u32, OccurrenceUid)]) -> Value {
    let included: Vec<Value> = included
        .iter()
        .map(|(c, o)| json!({"component": format!("C{c}"), "occurrence": o.to_string()}))
        .collect();
    json!({"context": {"component": "C1", "occurrence": "O1"},
           "targets": {"type": "explicit", "included": included}})
}

impl Parts {
    fn extrude(&self, extent: Value, scope: Value) -> Value {
        json!({"type": "extrude",
               "profiles": [{"sketch": self.sketch, "region": self.region}],
               "extent": extent, "operation": "cut", "cut_scope": scope})
    }

    fn add(&mut self, value: &Value) -> FeatureUid {
        let uid = self.doc.add_feature(&def(value.clone()), None).unwrap().uid;
        assert_eq!(self.doc.status(uid), Some(&FeatureStatus::Ok), "{value}");
        uid
    }

    /// Places `occurrence` at `at` in the root, as a drag leaves it, and
    /// whether `cut` was evaluated again for it.
    fn moved(&mut self, occurrence: OccurrenceUid, at: [f64; 3], cut: FeatureUid) -> bool {
        self.doc
            .set_occurrence_transform(occurrence, Transform::translation(at), false)
            .unwrap();
        self.doc.stats().evaluated.contains(&cut)
    }

    fn history(&self, body: BodyUid) -> String {
        self.doc.body_shape(body).unwrap().history.clone()
    }

    fn cut_bodies(&self) -> [bool; 3] {
        self.bodies
            .map(|b| self.doc.body_shape(b).unwrap().history.starts_with("cut("))
    }
}

#[test]
fn an_owner_only_cut_keeps_its_result_when_other_parts_or_its_own_move() {
    let mut p = parts();
    let value = p.extrude(
        json!({"type": "distance", "distance": 60}),
        explicit(&[(1, A)]),
    );
    let cut = p.add(&value);
    assert_eq!(p.cut_bodies(), [true, false, false]);
    let cut_a = p.history(p.bodies[0]);

    // Editing it lists every part the cut reaches: B and C unchecked and
    // available to check, though the saved result read neither.
    let report = p.doc.preview_edit(cut, &def(value.clone())).unwrap();
    assert_eq!(report.status, FeatureStatus::Ok);
    let targets = report.cut_targets.unwrap();
    let row = |component: u32| {
        targets
            .rows
            .iter()
            .find(|r| r.component == ComponentUid(component))
            .unwrap_or_else(|| panic!("no row of C{component}: {:?}", targets.rows))
    };
    assert!(row(1).checked && row(1).eligible && row(1).intersects);
    for other in [2, 3] {
        assert!(
            !row(other).checked && row(other).eligible && row(other).intersects,
            "{:?}",
            row(other)
        );
    }
    assert_eq!(
        (targets.selected_components, targets.selected_bodies),
        (1, 1)
    );

    // Another part moves (a drag along its joints): the cut is reused.
    assert!(!p.moved(B, [100.0, 0.0, 20.0], cut), "B moved");
    assert!(!p.moved(C, [0.0, 100.0, 40.0], cut), "C moved");
    // Its own occurrence moves with its bodies: their relative geometry is
    // the same, so is the cut.
    assert!(!p.moved(A, [0.0, 30.0, 5.0], cut), "A moved");
    assert_eq!(p.doc.status(cut), Some(&FeatureStatus::Ok));
    assert_eq!(p.cut_bodies(), [true, false, false]);
    assert_eq!(p.history(p.bodies[0]), cut_a, "the same cut");

    // Its own body changes: the cut is made again.
    p.doc
        .edit_feature(
            p.boxes[0],
            &def(
                json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 10,
                        "width": 10, "height": 12, "operation": "new_body"}),
            ),
        )
        .unwrap();
    assert!(p.doc.stats().evaluated.contains(&cut), "A's box changed");
    assert_eq!(p.doc.status(cut), Some(&FeatureStatus::Ok));
    // Its tool changes: likewise.
    let deeper = p.extrude(
        json!({"type": "distance", "distance": 8}),
        explicit(&[(1, A)]),
    );
    p.doc.edit_feature(cut, &def(deeper)).unwrap();
    assert!(p.doc.stats().evaluated.contains(&cut), "the extent changed");
    assert_eq!(p.doc.status(cut), Some(&FeatureStatus::Ok));
    assert_eq!(p.cut_bodies(), [true, false, false]);
}

#[test]
fn an_automatic_cut_still_reads_where_the_other_parts_are() {
    let mut p = parts();
    let cut = p.add(&p.extrude(
        json!({"type": "distance", "distance": 60}),
        json!({"context": {"component": "C1", "occurrence": "O1"},
               "targets": {"type": "automatic"}}),
    ));
    assert_eq!(p.cut_bodies(), [true, true, true]);
    // B moves away from the tool: found again, it is no longer cut.
    assert!(p.moved(B, [100.0, 0.0, 20.0], cut));
    assert_eq!(p.cut_bodies(), [true, false, true]);
}

#[test]
fn symmetric_and_through_all_owner_only_cuts_ignore_other_parts() {
    for extent in [
        json!({"type": "symmetric", "distance": 30}),
        json!({"type": "through_all", "both_sides": true}),
        json!({"type": "through_all"}),
    ] {
        let mut p = parts();
        let cut = p.add(&p.extrude(extent.clone(), explicit(&[(1, A)])));
        assert_eq!(p.cut_bodies(), [true, false, false], "{extent}");
        let cut_a = p.history(p.bodies[0]);
        // The editor's preview makes the same tool: through all goes as far
        // as the included component's bodies reach, so it reaches neither
        // B nor C; the symmetric one 30 mm each way, into B (listed,
        // unchecked) but not C. A is listed, checked.
        let report = p
            .doc
            .preview_edit(cut, &def(p.extrude(extent.clone(), explicit(&[(1, A)]))))
            .unwrap();
        assert_eq!(report.status, FeatureStatus::Ok, "{extent}");
        let rows = report.cut_targets.unwrap().rows;
        assert!(
            rows.iter()
                .any(|r| r.component == ComponentUid(1) && r.checked && r.intersects),
            "{extent}: {rows:?}"
        );
        let reached: Vec<ComponentUid> = rows
            .iter()
            .filter(|r| r.component != ComponentUid(1) && r.intersects)
            .map(|r| r.component)
            .collect();
        let expected = if extent["type"] == "symmetric" {
            vec![ComponentUid(2)]
        } else {
            Vec::new()
        };
        assert_eq!(reached, expected, "{extent}: {rows:?}");
        assert!(
            rows.iter()
                .all(|r| r.component == ComponentUid(1) || !r.checked),
            "{extent}: {rows:?}"
        );
        p.doc.clear_preview();
        assert!(!p.moved(B, [100.0, 0.0, 20.0], cut), "{extent}: B moved");
        assert!(!p.moved(A, [0.0, -40.0, 0.0], cut), "{extent}: A moved");
        assert_eq!(p.history(p.bodies[0]), cut_a, "{extent}");
    }
}

#[test]
fn a_to_next_side_still_reads_the_parts_it_may_end_at() {
    let mut p = parts();
    let value = p.extrude(json!({"type": "to_next"}), explicit(&[(1, A)]));
    let cut = p.doc.add_feature(&def(value), None).unwrap().uid;
    // Where a side To Next ends depends on every part in its way, checked
    // or not: moving one evaluates the cut again.
    assert!(p.moved(B, [100.0, 0.0, 20.0], cut));
}

#[test]
fn a_cut_including_another_part_reads_where_it_lies_against_its_own() {
    let mut p = parts();
    let cut = p.add(&p.extrude(
        json!({"type": "distance", "distance": 60}),
        explicit(&[(1, A), (2, B)]),
    ));
    assert_eq!(p.cut_bodies(), [true, true, false]);
    // A part it does not include moves, or is placed once more: reused.
    assert!(!p.moved(C, [100.0, 0.0, 40.0], cut), "C moved");
    p.doc.activate_component(ComponentUid::ROOT).unwrap();
    p.doc
        .copy_occurrence(C, Some(Transform::translation([300.0, 0.0, 0.0])))
        .unwrap();
    assert!(
        !p.doc.stats().evaluated.contains(&cut),
        "C placed once more"
    );
    // B moves against A: the cut is made again where B is now.
    assert!(p.moved(B, [1.0, 0.0, 20.0], cut), "B moved");
    assert_eq!(p.cut_bodies(), [true, true, false]);
    // A follows by the same amount: they lie as they did when the cut was
    // first made, and that result is reused.
    assert!(!p.moved(A, [1.0, 0.0, 0.0], cut), "A moved with B");
    assert_eq!(p.cut_bodies(), [true, true, false]);
    // B placed once more: its definition is shared now, so the cut
    // machines the included occurrence in this assembly only
    // (mitcad#2131), evaluated again.
    p.doc
        .copy_occurrence(B, Some(Transform::translation([300.0, 0.0, 20.0])))
        .unwrap();
    assert!(p.doc.stats().evaluated.contains(&cut), "B became shared");
    assert_eq!(p.doc.status(cut), Some(&FeatureStatus::Ok));
    assert!(p.doc.machined_occurrences().at(&[B]).is_some());
}

#[test]
fn an_owner_only_revolve_cut_keeps_its_result_when_other_parts_move() {
    let mut p = parts();
    let cut = p.add(&json!({"type": "revolve",
        "profiles": [{"sketch": p.sketch, "region": p.region}],
        "axis": "y", "operation": "cut", "extent": {"type": "full"},
        "cut_scope": explicit(&[(1, A)])}));
    assert!(p.cut_bodies()[0]);
    assert!(!p.moved(B, [100.0, 0.0, 20.0], cut), "B moved");
    assert!(!p.moved(A, [0.0, 0.0, -50.0], cut), "A moved");
    assert_eq!(p.doc.status(cut), Some(&FeatureStatus::Ok));
}

#[test]
fn a_saved_owner_only_scope_stays_explicit_through_save_and_reopen() {
    let mut p = parts();
    let value = p.extrude(
        json!({"type": "distance", "distance": 60}),
        explicit(&[(1, A)]),
    );
    let cut = p.add(&value);
    let saved = p.doc.to_json();
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.status(cut), Some(&FeatureStatus::Ok));
    assert_eq!(reopened.to_json(), saved);
    let design: Value = serde_json::from_str(&saved).unwrap();
    let scope = &design["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == json!(cut))
        .unwrap()["cut_scope"];
    assert_eq!(scope["targets"]["type"], "explicit");
    assert_eq!(
        scope["targets"]["included"],
        json!([{"component": "C1", "occurrence": "O1"}])
    );
}
