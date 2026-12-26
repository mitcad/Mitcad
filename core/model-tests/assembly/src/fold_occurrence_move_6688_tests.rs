// SPDX-License-Identifier: MIT
//! Keep as Placement (mitcad#6688): `fold_occurrence_move` takes a Move of
//! components out of the timeline and keeps the place it gave them as their
//! own placement, in one undo step. The reported case (a component turned
//! 180° about Z), a Move of two components, what stays as it was after the
//! Move, and each refusal: it names its reason and changes nothing.

use serde_json::{Value, json};

use mitcad_model::datum::Vec3;
use mitcad_model::features::{FeatureDef, SketchPlane, ValueInput};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{allow_attachments, def, extrude, num};
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn uid(result: &Value) -> FeatureUid {
    result["uid"].as_str().unwrap().parse().unwrap()
}

/// Adds a feature to the root; it builds.
fn add(doc: &mut Document<MockKernel>, definition: Value) -> FeatureUid {
    let added = uid(&run(
        doc,
        json!({"cmd": "add_feature", "component": "C0", "def": definition}),
    ));
    assert_eq!(doc.status(added), Some(&FeatureStatus::Ok), "{added}");
    added
}

/// Three points of an occurrence, as its component's coordinates have
/// them, where `t` puts them: they tell any two placements apart.
fn seen(t: &Transform) -> [Vec3; 3] {
    [[0.0; 3], [10.0, 0.0, 0.0], [0.0, 10.0, 5.0]].map(|p| t.apply_point(p))
}

fn assert_same(a: &Transform, b: &Transform, what: &str) {
    for (a, b) in seen(a).iter().zip(&seen(b)) {
        assert!(
            (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9),
            "{what}: {a:?} != {b:?}"
        );
    }
}

/// Where an occurrence is shown, and its own placement.
fn shown(doc: &Document<MockKernel>, o: OccurrenceUid) -> Transform {
    doc.placement(o).unwrap()
}

fn own(doc: &Document<MockKernel>, o: OccurrenceUid) -> Transform {
    doc.assembly().occurrence(o).unwrap().transform
}

fn names(doc: &Document<MockKernel>) -> Vec<String> {
    doc.features().map(|f| f.name.clone()).collect()
}

/// A 10 x 10 x 5 box in the active component.
fn block(doc: &mut Document<MockKernel>) -> BodyUid {
    let added = doc
        .add_feature(
            &def(
                json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 10,
                        "width": 10, "height": 5, "operation": "new_body"}),
            ),
            None,
        )
        .unwrap();
    BodyUid::new(added.uid, 0)
}

/// An extruded 10 x 10 x 5 block in the active component: its body and its
/// top face, whose plane the mock kernel knows (it has none for a box's).
fn extruded_block(doc: &mut Document<MockKernel>) -> (BodyUid, String) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let added = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    (BodyUid::new(added, 0), format!("{added}:end({region})"))
}

/// Base:1 at the origin and Lid:1 at (30, 0, 0), a block in each; the root
/// is active.
struct Parts {
    doc: Document<MockKernel>,
    base: OccurrenceUid,
    lid: OccurrenceUid,
    lid_component: ComponentUid,
    base_body: BodyUid,
}

const LID: Vec3 = [30.0, 0.0, 0.0];

fn parts() -> Parts {
    let mut doc = Document::new(MockKernel::default());
    let (_, base) = doc
        .create_component(Some("Base"), Transform::IDENTITY, true)
        .unwrap();
    let base_body = block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (lid_component, lid) = doc
        .create_component(Some("Lid"), Transform::translation(LID), true)
        .unwrap();
    block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    allow_attachments(&mut doc);
    Parts {
        doc,
        base,
        lid,
        lid_component,
        base_body,
    }
}

/// 180° about the Z axis through the origin: (30, 0, 0) goes to (-30, 0, 0).
fn turn(occurrences: &[OccurrenceUid]) -> Value {
    json!({"type": "move_occurrence", "occurrences": occurrences,
           "transform": {"type": "rotate", "axis": {"type": "origin", "axis": "z"},
                         "angle": "180 deg"}})
}

fn shift(occurrence: OccurrenceUid, x: f64) -> Value {
    json!({"type": "move_occurrence", "occurrences": [occurrence],
           "transform": {"type": "translate_xyz", "x": x, "y": 0, "z": 0}})
}

fn fold(feature: FeatureUid) -> Value {
    json!({"cmd": "fold_occurrence_move", "feature": feature})
}

/// The command refuses with a message that holds every one of `says`, and
/// the design, its undo steps and what is shown stay as they were.
fn assert_refused(doc: &mut Document<MockKernel>, feature: FeatureUid, says: &[&str]) {
    let design = doc.to_json();
    let depth = doc.undo_depth();
    let places: Vec<Option<Transform>> = doc
        .assembly()
        .occurrences
        .iter()
        .map(|o| doc.placement(o.uid))
        .collect();
    let error = doc
        .command(&fold(feature).to_string())
        .expect_err("refused")
        .to_string();
    for text in says {
        assert!(error.contains(text), "{error:?} says {text:?}");
    }
    assert_eq!(doc.to_json(), design, "the design is unchanged");
    assert_eq!(doc.undo_depth(), depth, "no undo step");
    let after: Vec<Option<Transform>> = doc
        .assembly()
        .occurrences
        .iter()
        .map(|o| doc.placement(o.uid))
        .collect();
    assert_eq!(after, places, "nothing moved");
}

/// The reported case: deleting the Move takes the turn back; Keep as
/// Placement keeps the turned place without it, in the file too, and one
/// Undo brings the Move and the old placement back.
#[test]
fn a_turned_component_keeps_its_place_without_the_move() {
    let Parts {
        mut doc, base, lid, ..
    } = parts();
    let before = own(&doc, lid);
    let turned_by = add(&mut doc, turn(&[lid]));
    assert_eq!(doc.feature(turned_by).unwrap().name, "Move1");
    let turned = shown(&doc, lid);
    let [origin, x, _] = seen(&turned);
    assert!((origin[0] + 30.0).abs() < 1e-9 && (x[0] + 40.0).abs() < 1e-9);
    assert_same(&own(&doc, lid), &before, "the Move leaves its own place");

    doc.delete_feature(turned_by, false).unwrap();
    assert_same(&shown(&doc, lid), &before, "deleted, it goes back");
    doc.undo().unwrap();
    assert_same(&shown(&doc, lid), &turned, "the Move is back");

    // The angle's parameter goes with the Move.
    let angle = |doc: &Document<MockKernel>| {
        doc.parameters()
            .iter()
            .any(|p| p.comment() == "Move1 angle")
    };
    assert!(angle(&doc));

    let depth = doc.undo_depth();
    let answer = run(&mut doc, fold(turned_by));
    assert!(!angle(&doc));
    assert_eq!(answer["deleted"], json!(turned_by), "{answer}");
    assert_eq!(answer["occurrences"][0]["occurrence"], json!(lid));
    assert_eq!(answer["occurrences"][0]["name"], "Lid:1", "{answer}");
    let x_of = answer["occurrences"][0]["transform"][0][3].as_f64();
    assert!((x_of.unwrap() + 30.0).abs() < 1e-9, "{answer}");
    assert!(!names(&doc).contains(&"Move1".to_owned()));
    assert_same(&shown(&doc, lid), &turned, "shown where the Move put it");
    assert_same(&own(&doc, lid), &turned, "by its own placement");
    assert_same(&shown(&doc, base), &Transform::IDENTITY, "Base stays");
    assert_eq!(doc.undo_depth(), depth + 1, "one undo step");
    assert_eq!(doc.undo_label(), Some("Keep as Placement: Move1"));

    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    assert_same(&shown(&opened, lid), &turned, "saved and opened");
    assert!(!names(&opened).contains(&"Move1".to_owned()));
    // It is an ordinary placement: it can be set again.
    opened
        .set_occurrence_transform(lid, Transform::translation(LID), false)
        .unwrap();

    doc.undo().unwrap();
    assert!(names(&doc).contains(&"Move1".to_owned()));
    assert_same(&own(&doc, lid), &before, "undone: the old own placement");
    assert_same(&shown(&doc, lid), &turned, "undone: turned by the Move");
    doc.redo().unwrap();
    assert_same(&own(&doc, lid), &turned, "redone");
    assert!(!names(&doc).contains(&"Move1".to_owned()));
}

#[test]
fn a_move_of_two_components_folds_both_in_one_step() {
    let Parts {
        mut doc, base, lid, ..
    } = parts();
    let moved = add(&mut doc, turn(&[base, lid]));
    let places = [shown(&doc, base), shown(&doc, lid)];
    let depth = doc.undo_depth();
    let answer = run(&mut doc, fold(moved));
    assert_eq!(answer["occurrences"].as_array().map(Vec::len), Some(2));
    assert_eq!(doc.undo_depth(), depth + 1);
    for (o, at) in [base, lid].into_iter().zip(&places) {
        assert_same(&shown(&doc, o), at, "shown where the Move put it");
        assert_same(&own(&doc, o), at, "by its own placement");
    }
    doc.undo().unwrap();
    assert_same(&own(&doc, base), &Transform::IDENTITY, "undone: Base");
    assert_same(&own(&doc, lid), &Transform::translation(LID), "undone: Lid");

    // One of them grounded: neither is folded.
    run(
        &mut doc,
        json!({"cmd": "ground_occurrence", "occurrence": "Base:1"}),
    );
    assert_refused(&mut doc, moved, &["Base:1 is grounded"]);
}

/// Features after the Move see the component where the Move put it, before
/// and after; features inside the moved component go with it.
#[test]
fn what_comes_after_the_move_or_lies_inside_the_component_stays() {
    for command in [
        json!({"cmd": "add_as_built_joint", "kind": "rigid", "a": "Lid:1", "b": "Base:1"}),
        json!({"cmd": "add_rigid_group", "occurrences": ["Base:1", "Lid:1"]}),
    ] {
        let Parts {
            mut doc,
            base,
            lid,
            lid_component,
            ..
        } = parts();
        own_cut(&mut doc, lid_component, lid, "explicit");
        let moved = add(&mut doc, turn(&[lid]));
        let holder = uid(&run(&mut doc, command));
        assert_eq!(doc.status(holder), Some(&FeatureStatus::Ok));
        let places = [shown(&doc, base), shown(&doc, lid)];
        run(&mut doc, fold(moved));
        assert_eq!(doc.status(holder), Some(&FeatureStatus::Ok));
        assert_same(&shown(&doc, base), &places[0], "Base stays");
        assert_same(&shown(&doc, lid), &places[1], "Lid stays");
    }
}

/// A sketch on the sibling's face inside an assembly: the assembly's Move
/// moves both, so it folds; the sibling's own Move would leave the sketch
/// elsewhere, so it does not.
#[test]
fn a_link_inside_what_moves_does_not_hold_the_move() {
    let mut doc = Document::new(MockKernel::default());
    let (sub, sub_at) = doc
        .create_component(Some("Sub"), Transform::IDENTITY, true)
        .unwrap();
    let (_, plate) = doc
        .create_component(Some("Plate"), Transform::translation(LID), true)
        .unwrap();
    let top = extruded_block(&mut doc);
    doc.activate_component(sub).unwrap();
    doc.create_component(Some("Cover"), Transform::IDENTITY, true)
        .unwrap();
    allow_attachments(&mut doc);
    sketch_on_top(&mut doc, &top, &format!("{sub_at}/{plate}"));
    doc.activate_component(ComponentUid::ROOT).unwrap();

    let moved = add(&mut doc, turn(&[sub_at]));
    let at = shown(&doc, sub_at);
    run(&mut doc, fold(moved));
    assert_same(&own(&doc, sub_at), &at, "Sub folded");

    let inner = uid(&run(
        &mut doc,
        json!({"cmd": "add_feature", "component": "Sub", "def": shift(plate, 5.0)}),
    ));
    assert_eq!(doc.status(inner), Some(&FeatureStatus::Ok));
    assert_refused(&mut doc, inner, &["Plate:1", "Sketch"]);
}

/// A free part a flexible occurrence keeps elsewhere is moved by its
/// component's Move too: it stays where it is shown after the fold.
#[test]
fn a_kept_free_part_of_a_flexible_component_stays() {
    let mut doc = Document::new(MockKernel::default());
    let (_, box1) = doc
        .create_component(Some("Box"), Transform::IDENTITY, true)
        .unwrap();
    let (_, lid) = doc
        .create_component(Some("Lid"), Transform::translation([0.0, 0.0, 10.0]), false)
        .unwrap();
    doc.create_component(Some("Base"), Transform::IDENTITY, false)
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.set_occurrence_flexible(box1, true).unwrap();
    run(
        &mut doc,
        json!({"cmd": "drag_occurrence", "occurrence": "Box:1/Lid:1",
               "point": [0, 0, 10], "target": [20, 0, 10]}),
    );
    let moved = uid(&run(
        &mut doc,
        json!({"cmd": "add_feature", "component": "Box", "def": shift(lid, 5.0)}),
    ));
    let free = doc.path_transform(&[box1, lid]);
    assert!((seen(&free)[0][0] - 25.0).abs() < 1e-6, "dragged and moved");
    run(&mut doc, fold(moved));
    assert_same(&doc.path_transform(&[box1, lid]), &free, "the free part");
    assert_same(
        &own(&doc, lid),
        &Transform::translation([5.0, 0.0, 10.0]),
        "the Box's own placement",
    );
}

// The refusals.

#[test]
fn another_feature_that_places_the_component_refuses_it() {
    let Parts { mut doc, lid, .. } = parts();
    let first = add(&mut doc, turn(&[lid]));
    let second = add(&mut doc, shift(lid, 5.0));
    assert_refused(&mut doc, first, &["Lid:1 is placed by Move2 too"]);
    assert_refused(&mut doc, second, &["Lid:1 is placed by Move1 too"]);
    doc.delete_feature(second, false).unwrap();
    doc.set_occurrence_transform(lid, Transform::translation([0.0, 40.0, 0.0]), true)
        .unwrap();
    assert_refused(&mut doc, first, &["Lid:1 is placed by Position1 too"]);
}

#[test]
fn a_patterns_copy_refuses_it_and_so_does_a_pattern_of_the_component() {
    let Parts { mut doc, lid, .. } = parts();
    let pattern = add(
        &mut doc,
        json!({"type": "rectangular_pattern",
               "objects": {"type": "components", "occurrences": [lid.to_string()]},
               "direction1": {"axis": "y", "quantity": 2, "distance": 20},
               "distance_type": "spacing"}),
    );
    let name = doc.feature(pattern).unwrap().name.clone();
    let copy = doc
        .assembly()
        .occurrences
        .iter()
        .find(|o| o.pattern.is_some())
        .expect("the pattern's copy")
        .uid;
    let of_copy = add(&mut doc, shift(copy, 5.0));
    assert_refused(&mut doc, of_copy, &["is placed by", &name]);
    doc.delete_feature(of_copy, false).unwrap();
    // The source moved after the pattern: its copy would go along.
    let of_source = add(&mut doc, turn(&[lid]));
    assert_refused(&mut doc, of_source, &["Lid:1", &name, "Move"]);
}

#[test]
fn a_grounded_component_and_one_of_a_linked_design_refuse_it() {
    let Parts { mut doc, lid, .. } = parts();
    let moved = add(&mut doc, turn(&[lid]));
    run(
        &mut doc,
        json!({"cmd": "ground_occurrence", "occurrence": "Lid:1"}),
    );
    assert_refused(&mut doc, moved, &["Lid:1 is grounded"]);

    // A design of two parts linked with its components: a Move of one of
    // them in this design places nothing and is not kept either.
    let dir = unique_temp_dir("6688-linked");
    std::fs::write(dir.join("pair.mitcad"), parts().doc.to_json()).unwrap();
    let linked = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": "pair.mitcad", "name": "Pair",
               "base": dir.to_string_lossy()}),
    );
    let pair: ComponentUid = linked["component"].as_str().unwrap().parse().unwrap();
    let part = doc
        .assembly()
        .occurrences
        .iter()
        .find(|o| o.parent == pair)
        .expect("a part of the linked design")
        .uid;
    let inside = doc
        .add_feature_to(&def(shift(part, 5.0)), None, Some(ComponentUid::ROOT))
        .unwrap()
        .uid;
    assert_refused(&mut doc, inside, &["Pair is linked from pair.mitcad"]);
}

#[test]
fn a_joint_a_constraint_or_a_rigid_group_before_the_move_refuses_it() {
    let before = [
        (
            json!({"cmd": "add_as_built_joint", "kind": "rigid", "a": "Lid:1", "b": "Base:1"}),
            "Lid:1",
        ),
        (
            json!({"cmd": "add_constraint_set",
                   "rows": [{"type": "align", "flip": true, "offset": 0,
                             "a": {"occurrence": "Lid:1", "geometry": "xz"},
                             "b": {"occurrence": "Base:1", "geometry": "xz"}}]}),
            "Lid:1",
        ),
        (
            json!({"cmd": "add_rigid_group", "occurrences": ["Base:1", "Lid:1"]}),
            "Lid:1",
        ),
    ];
    for (command, placed) in before {
        let Parts { mut doc, lid, .. } = parts();
        let holder = uid(&run(&mut doc, command));
        assert_eq!(doc.status(holder), Some(&FeatureStatus::Ok));
        let name = doc.feature(holder).unwrap().name.clone();
        // (A Move along the constraint's plane holds it.)
        let moved = add(&mut doc, shift(lid, 5.0));
        assert_refused(&mut doc, moved, &[placed, &name, "Move1"]);
        // Suppressed, it uses nothing.
        doc.set_suppressed(holder, true).unwrap();
        let at = shown(&doc, lid);
        run(&mut doc, fold(moved));
        assert_same(&own(&doc, lid), &at, "folded once nothing uses it");
    }
}

/// An Extrude Cut of the Lid's own block, 3 deep, whose scope is its own
/// component (`explicit`) or what it finds (`automatic`).
fn own_cut(
    doc: &mut Document<MockKernel>,
    component: ComponentUid,
    at: OccurrenceUid,
    scope: &str,
) -> FeatureUid {
    doc.activate_component(component).unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [2.0, 2.0], &num(4.0), &num(4.0))
        .unwrap()
        .region;
    let context = json!({"component": component, "occurrence": at.to_string()});
    let targets = if scope == "explicit" {
        json!({"type": "explicit", "included": [context.clone()]})
    } else {
        json!({"type": "automatic"})
    };
    let definition: FeatureDef<ValueInput> = def(json!({"type": "extrude", "operation": "cut",
            "profiles": [{"sketch": sketch, "region": region}],
            "extent": {"type": "distance", "distance": 3},
            "cut_scope": {"context": context, "targets": targets}}));
    let cut = doc.add_feature(&definition, None).unwrap().uid;
    assert_eq!(doc.status(cut), Some(&FeatureStatus::Ok));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    cut
}

/// A cut that looks for what it reaches in other components depends on
/// where they lie; one of its own component alone does not
/// (`what_comes_after_the_move_or_lies_inside_the_component_stays`).
#[test]
fn a_cut_that_can_reach_another_component_before_the_move_refuses_it() {
    let Parts {
        mut doc,
        base,
        lid,
        lid_component,
        ..
    } = parts();
    let cut = own_cut(&mut doc, lid_component, lid, "automatic");
    let name = doc.feature(cut).unwrap().name.clone();
    let of_lid = add(&mut doc, turn(&[lid]));
    assert_refused(&mut doc, of_lid, &["Lid:1", &name]);
    doc.delete_feature(of_lid, false).unwrap();
    let of_base = add(&mut doc, shift(base, 5.0));
    assert_refused(&mut doc, of_base, &["Base:1", &name]);
}

/// A linked sketch on the top face of an [`extruded_block`] seen at
/// `occurrence`, in the active component.
fn sketch_on_top(
    doc: &mut Document<MockKernel>,
    (body, face): &(BodyUid, String),
    occurrence: &str,
) -> FeatureUid {
    let sketch = uid(&run(
        doc,
        json!({"cmd": "sketch.create", "occurrence": occurrence,
               "plane": {"face": face, "body": body}}),
    ));
    assert_eq!(doc.status(sketch), Some(&FeatureStatus::Ok));
    sketch
}

#[test]
fn geometry_linked_from_the_component_before_the_move_refuses_it() {
    let Parts {
        mut doc,
        base,
        lid,
        lid_component,
        ..
    } = parts();
    let base_component = doc.assembly().occurrence(base).unwrap().component;
    doc.activate_component(base_component).unwrap();
    let top = extruded_block(&mut doc);
    doc.activate_component(lid_component).unwrap();
    let sketch = sketch_on_top(&mut doc, &top, &base.to_string());
    let name = doc.feature(sketch).unwrap().name.clone();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    // Either side of the link.
    let of_base = add(&mut doc, turn(&[base]));
    assert_refused(&mut doc, of_base, &["Base:1", &name]);
    doc.delete_feature(of_base, false).unwrap();
    let of_lid = add(&mut doc, turn(&[lid]));
    assert_refused(&mut doc, of_lid, &["Lid:1", &name]);
}

#[test]
fn a_move_that_places_nothing_now_and_another_feature_refuse_it() {
    let Parts {
        mut doc,
        lid,
        base_body,
        ..
    } = parts();
    let moved = add(&mut doc, turn(&[lid]));
    doc.set_suppressed(moved, true).unwrap();
    assert_refused(&mut doc, moved, &["Move1 is suppressed"]);
    doc.set_suppressed(moved, false).unwrap();
    doc.set_marker(doc.marker() - 1).unwrap();
    assert_refused(&mut doc, moved, &["Move1 is after the timeline marker"]);
    doc.set_marker(doc.features().count()).unwrap();
    assert_refused(
        &mut doc,
        base_body.feature,
        &["is not a Move of components"],
    );
}

/// A pose is for the session: the design's placement does not come from
/// one.
#[test]
fn a_posed_component_refuses_it_until_its_pose_is_reset() {
    let Parts { mut doc, lid, .. } = parts();
    let moved = add(&mut doc, turn(&[lid]));
    let turned = shown(&doc, lid);
    doc.pose_occurrence(&[lid], &Transform::translation([0.0, 7.0, 0.0]))
        .unwrap();
    assert_refused(&mut doc, moved, &["Lid:1 is posed"]);
    doc.reset_assembly_pose(lid).unwrap();
    run(&mut doc, fold(moved));
    assert_same(&own(&doc, lid), &turned, "folded where the Move put it");
}
