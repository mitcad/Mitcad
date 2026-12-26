// SPDX-License-Identifier: MIT
//! A large design's body names and used parameters are looked up once, not
//! once for each body or deleted feature (mitcad#6623). The counts are of
//! the work: the tables of every body's name made, and the definitions
//! copied to read their parameters.

use std::collections::BTreeSet;

use serde_json::json;

use super::{Document, ModelError, name_tables_made_on_this_thread};
use crate::features::definitions_copied_on_this_thread;
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::test_support::def;
use crate::testing::MockKernel;

/// Adds `count` boxes in one command; their bodies get their default names.
fn add_boxes(doc: &mut Document<MockKernel>, count: usize) -> Vec<BodyUid> {
    doc.add_features_with("Boxes", |batch| {
        (0..count)
            .map(|k| -> Result<BodyUid, ModelError> {
                let at = 10.0 * k as f64;
                let block = def(json!({"type": "box", "plane": "xy", "corner": [at, 0.0],
                    "length": 5.0, "width": 5.0, "height": 5.0, "operation": "new_body"}));
                let added = batch.add(&block, None, ComponentUid::ROOT)?;
                Ok(BodyUid::new(added.uid, 0))
            })
            .collect()
    })
    .expect("boxes added")
}

#[test]
fn a_list_of_200_body_names_makes_no_name_table_for_each_body() {
    let mut doc = Document::new(MockKernel::default());
    let bodies = add_boxes(&mut doc, 200);
    let table = doc.body_display_names();
    let before = name_tables_made_on_this_thread();
    let names: Vec<String> = bodies.iter().map(|body| doc.body_name(*body)).collect();
    let made = name_tables_made_on_this_thread() - before;
    assert!(made <= 1, "{made} tables of all the names for one list");
    let wanted: Vec<String> = (1..=200).map(|n| format!("Body{n}")).collect();
    assert_eq!(names, wanted);
    for (body, name) in bodies.iter().zip(&names) {
        assert_eq!(table.get(body), Some(name));
    }

    // A body without a stored name still gets the one it would be given,
    // and one that is not in the design goes by its id.
    doc.state.body_names.remove(&bodies[4]);
    assert_eq!(doc.body_name(bodies[4]), "Body5");
    let gone = BodyUid::new(FeatureUid(9999), 0);
    assert_eq!(doc.body_name(gone), gone.to_string());
}

#[test]
fn deleting_50_of_500_features_copies_each_definition_at_most_once() {
    let mut doc = Document::new(MockKernel::default());
    // 430 boxes and 20 sketches that stay, and a plane with 49 on it.
    add_boxes(&mut doc, 430);
    let first = doc
        .add_features_with("Sketches and planes", |batch| {
            for k in 0..20 {
                let circle = def(json!({"type": "sketch", "plane": "xy", "entities": [
                    {"id": "p1", "type": "point", "at": [k, 0]},
                    {"id": "c2", "type": "circle", "center": "p1", "radius": 2}],
                    "dimensions": [{"id": "k3", "type": "diameter", "curve": "c2", "value": 4}]}));
                batch.add(&circle, None, ComponentUid::ROOT)?;
            }
            let plane = |on: String| {
                def(json!({"type": "construction_plane",
                    "definition": {"type": "offset", "plane": on, "distance": 10}}))
            };
            let first = batch
                .add(&plane("xy".to_owned()), None, ComponentUid::ROOT)?
                .uid;
            for _ in 0..49 {
                batch.add(&plane(first.to_string()), None, ComponentUid::ROOT)?;
            }
            Ok(first)
        })
        .expect("added");
    assert_eq!(doc.features().count(), 500);
    let owned = |doc: &Document<MockKernel>| -> BTreeSet<FeatureUid> {
        let params = doc.parameters();
        params.iter().filter_map(|p| params.owner(p.id())).collect()
    };
    assert_eq!(owned(&doc).len(), 500, "every feature has a value");
    let parameters = doc.parameters().iter().count();

    let before = definitions_copied_on_this_thread();
    let removed = doc.delete_feature(first, true).expect("deleted");
    let copied = definitions_copied_on_this_thread() - before;
    assert_eq!(removed.len(), 50);
    assert!(
        copied <= 430,
        "{copied} definitions copied; 430 stay besides the sketches, which are not copied"
    );
    // Their parameters went with them, the others' stayed.
    let left: BTreeSet<FeatureUid> = doc.features().map(|f| f.uid).collect();
    assert_eq!(left.len(), 450);
    assert_eq!(owned(&doc), left);
    assert_eq!(doc.parameters().iter().count(), parameters - 50);
}

/// Deleted together, one's parameter that a feature left still uses stays
/// as a user parameter, and those nothing uses go.
#[test]
fn a_parameter_in_use_outlives_the_features_deleted_together() {
    let mut doc = Document::new(MockKernel::default());
    let bodies = add_boxes(&mut doc, 3);
    let height = |doc: &Document<MockKernel>, body: BodyUid| {
        let params = doc.feature(body.feature).unwrap().def.params();
        doc.parameters().name(params[2])
    };
    let used = height(&doc, bodies[0]);
    let last = height(&doc, bodies[2]);
    doc.set_parameter_expression(&last, &format!("{used} * 2"), None)
        .expect("set");
    let gone: BTreeSet<FeatureUid> = bodies[..2].iter().map(|b| b.feature).collect();
    doc.apply(|state| Ok(("Delete".to_owned(), state.remove_features(&gone))))
        .expect("deleted");
    let kept = doc.parameters().find(&used).expect("still used");
    assert_eq!(doc.parameters().owner(kept), None);
    assert_eq!(doc.parameters().iter().count(), 4);
}
