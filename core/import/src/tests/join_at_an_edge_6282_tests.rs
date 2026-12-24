// SPDX-License-Identifier: MIT
//! A join whose tool touches the body it names along an edge only
//! (mitcad#6282): the file keeps both in the one body and its state adds the
//! whole prism, where MitCad's extrusion makes the tool a body of its own.
//! It comes in as a new body joined with the named one, the two one body.

use super::*;

/// The large rectangle's block, and the small one's joined to it by an
/// extrusion of 10 mm. The file's state after the join: the two in one body.
fn run(adds: f64) -> (DesignReport, Document<TestKernel>) {
    let mut items = decoded_small_rectangle();
    let mut join = items.pop().unwrap();
    join["index"] = json!(2);
    join["name"] = json!("Extrude2");
    join["detail"]["operation"] = json!("JoinFeatureOperation");
    join["detail"]["participantBodies"] = json!([{"kind": "body", "objectType": "BRepBody",
        "_f3d": {"producer": 1, "body_index": 0}}]);
    join["_f3d"]["extrude"]["operation_code"] = json!(1);
    let mut block = extrude(1, 0, "NewBodyFeatureOperation", "d2");
    let record = |id: &str, k: u64| {
        json!({"id": id, "primary": k, "secondary": 0, "tag": 3, "reversed": false,
               "piece": 1, "pieces": 1})
    };
    block["detail"]["_f3d_profile_loops"] = json!([{"loops": [{"outer": true, "curves": [
        record("c0", 0), record("c1", 1), record("c2", 2), record("c3", 3)]}], "children": []}]);
    items.extend([block, join]);

    let kernel = || TestKernel {
        prisms: true,
        ..TestKernel::default()
    };
    let mut file = Document::new(kernel());
    import_design(
        &mut file,
        &timeline_dump(vec![two_rectangles(0)]),
        &mut NoGeometry,
        &Options::default(),
    );
    add(&mut file, extrusion_of(LARGE));
    let before = shapes(&file);
    add(&mut file, extrusion_of(SMALL));
    add(
        &mut file,
        json!({"type": "combine", "target": "F2.b0", "tools": ["F3.b0"], "operation": "join",
               "one_body": true}),
    );
    let mut after = shapes(&file);
    assert_eq!(after.len(), 1);
    // (What the state adds beyond the prism.)
    if adds != 0.0 {
        after[0].history.push_str(&format!("[prism {adds}]"));
    }
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), before, after],
        items: HashMap::from([(1, 1), (2, 2)]),
        ..TestGeometry::default()
    };
    let kernel = kernel();
    // The extrusion's own join reaches no body.
    *kernel.mock.touch.borrow_mut() = Some(vec![false]);
    let mut doc = Document::new(kernel);
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut geometry,
        &Options::default(),
    );
    (report, doc)
}

#[test]
fn a_join_touching_its_body_along_an_edge_stays_one_body() {
    let (report, doc) = run(0.0);
    let text = report.text();
    let join = &report.items[2];
    assert_eq!(join.outcome, Outcome::Parametric, "{text}");
    assert_eq!(join.verified, Some(true), "{text}");
    assert_eq!(join.features.len(), 2, "{text}");
    let note = join.note.as_deref().unwrap_or_default();
    assert!(note.contains("along an edge only"), "{text}");
    assert_eq!(doc.bodies().len(), 1, "{text}");
}

/// A state that adds another volume than the whole prism is no such join.
#[test]
fn a_join_that_adds_less_than_its_prism_is_not_taken_so() {
    let (report, _) = run(-500.0);
    let text = report.text();
    let note = report.items[2].note.as_deref().unwrap_or_default();
    assert!(!note.contains("along an edge only"), "{text}");
}
