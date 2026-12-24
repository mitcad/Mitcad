// SPDX-License-Identifier: MIT
//! A copy of a component within the design takes the results of what it
//! copies (mitcad#5920): the `.f3d` import fills the second arrangement of
//! another document from the first one's copy, and its features were
//! evaluated again although their inputs are the same. What is taken is what
//! an evaluation of the copy gives; a sketch that projects a sibling's line
//! is the same wherever their parent is placed, so what is made of it is
//! taken too; a feature that reads something outside the copied component is
//! evaluated. A copied sketch that projects an edge of a neighbour the copy
//! shares reads the neighbour's finished body: what is made of the sketch is
//! taken where the sketch is still the same, but for rounding in its
//! numbers, and evaluated where it is not.

use std::collections::BTreeSet;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::{SketchOutput, SketchPlane};
use mitcad_model::ids::{BodyUid, ComponentUid, EntityUid, FeatureUid, OccurrenceUid};
use mitcad_model::sketch::Ref;
use mitcad_model::sketch::gives_same::SketchDifference;
use mitcad_model::sketch::project::ProjectionFollow;
use mitcad_model::test_support::{def, extrude, num};
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model::topo::{RegionKey, TopoName};
use mitcad_model::transform::Transform;
use mitcad_model::{ComponentCopy, Document};

fn shift(x: f64, y: f64, z: f64) -> Transform {
    Transform::translation([x, y, z])
}

/// A 10 x 10 rectangle on a sketch of its own in the active component: the
/// sketch, one of the rectangle's lines and its region.
fn rectangle(doc: &mut Document<MockKernel>) -> (FeatureUid, EntityUid, RegionKey) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let made = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap();
    (sketch, made.curves[0], made.region)
}

/// The region of `sketch` extruded 5 mm into a body of the active component.
fn raise(doc: &mut Document<MockKernel>, sketch: FeatureUid, region: &RegionKey) {
    doc.add_feature(&extrude(sketch, &[region], 5.0, "new_body", &[]), None)
        .unwrap();
}

/// The types of the features the last recompute evaluated.
fn evaluated(doc: &Document<MockKernel>) -> Vec<&'static str> {
    doc.stats()
        .evaluated
        .iter()
        .map(|uid| doc.feature(*uid).unwrap().def.type_name())
        .collect()
}

fn shapes(doc: &Document<MockKernel>) -> Vec<MockShape> {
    doc.last_result()
        .bodies
        .values()
        .map(|body| body.value.clone())
        .collect()
}

/// The design is the one an evaluation of every feature gives: the versions
/// of the results and bodies, and the bodies' shapes.
fn assert_as_evaluated(doc: &mut Document<MockKernel>) {
    let (versions, made) = (doc.versions(), shapes(doc));
    doc.try_recompute_all().unwrap();
    assert_eq!(doc.versions(), versions);
    assert_eq!(shapes(doc), made);
}

/// An empty component placed in the root, away from the others, to fill.
fn empty(doc: &mut Document<MockKernel>) -> ComponentUid {
    doc.add_component(Some("Empty"), ComponentUid::ROOT, shift(0.0, 200.0, 0.0))
        .unwrap()
        .0
}

/// A sub-assembly with a block that places a part (a block), placed twice in
/// the root: the sub-assembly, the part and the sub-assembly's second
/// occurrence.
fn assembly() -> (
    Document<MockKernel>,
    ComponentUid,
    ComponentUid,
    OccurrenceUid,
) {
    let mut doc = Document::new(MockKernel::default());
    let (sub, _) = doc
        .add_component(Some("Sub"), ComponentUid::ROOT, Transform::IDENTITY)
        .unwrap();
    let (part, _) = doc
        .add_component(Some("Part"), sub, shift(20.0, 0.0, 0.0))
        .unwrap();
    for component in [part, sub] {
        doc.activate_component(component).unwrap();
        let (sketch, _, region) = rectangle(&mut doc);
        raise(&mut doc, sketch, &region);
    }
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let second = doc
        .add_occurrence(sub, ComponentUid::ROOT, shift(100.0, 0.0, 0.0))
        .unwrap();
    (doc, sub, part, second)
}

fn assert_all_taken(doc: &mut Document<MockKernel>, copy: &ComponentCopy, results: usize) {
    assert_eq!(copy.results.taken, results, "{:?}", copy.results);
    assert!(copy.results.apart.is_empty(), "{:?}", copy.results);
    // The sketches are evaluated: their results are not taken.
    assert!(evaluated(doc).iter().all(|t| *t == "sketch"));
    assert_as_evaluated(doc);
}

#[test]
fn a_second_arrangement_takes_the_results_of_the_first() {
    // With the part copied too, and with the part shared.
    for (copied, results) in [(true, 2), (false, 1)] {
        let (mut doc, sub, part, _) = assembly();
        let into = empty(&mut doc);
        let also: BTreeSet<ComponentUid> = copied.then_some(part).into_iter().collect();
        let copy = doc
            .fill_component_sharing(sub, into, Some("Second"), &also)
            .unwrap();
        assert_eq!(copy.features.len(), 2 * results);
        assert_all_taken(&mut doc, &copy, results);
    }
}

#[test]
fn a_component_made_unique_takes_the_results_it_had() {
    let (mut doc, _, part, second) = assembly();
    let (_, copy) = doc
        .make_unique_sharing(second, &BTreeSet::from([part]))
        .unwrap();
    assert_all_taken(&mut doc, &copy, 2);
}

/// Projects `line` of `source`, seen at `from`, into `sketch`, seen at `to`.
fn project(
    doc: &mut Document<MockKernel>,
    (source, line, from): (FeatureUid, EntityUid, &[OccurrenceUid]),
    (sketch, to): (FeatureUid, &[OccurrenceUid]),
) {
    doc.project_sketch_geometry(
        sketch,
        source,
        Some(&[Ref::Curve(line)]),
        true,
        Some(from),
        Some(to),
        false,
        false,
    )
    .unwrap();
}

#[test]
fn what_is_made_of_a_siblings_projected_line_is_taken_wherever_the_copy_is() {
    // A bearing with a ring and a cage whose sketch projects a line of the
    // ring's; the copy is placed elsewhere.
    let mut doc = Document::new(MockKernel::default());
    let (bearing, bearing_at) = doc
        .add_component(Some("Bearing"), ComponentUid::ROOT, shift(50.0, 0.0, 0.0))
        .unwrap();
    let (ring, ring_at) = doc
        .add_component(Some("Ring"), bearing, Transform::IDENTITY)
        .unwrap();
    let (cage, cage_at) = doc
        .add_component(Some("Cage"), bearing, shift(20.0, 0.0, 0.0))
        .unwrap();
    doc.activate_component(ring).unwrap();
    let (source, line, _) = rectangle(&mut doc);
    doc.activate_component(cage).unwrap();
    let (sketch, _, region) = rectangle(&mut doc);
    project(
        &mut doc,
        (source, line, &[bearing_at, ring_at]),
        (sketch, &[bearing_at, cage_at]),
    );
    raise(&mut doc, sketch, &region);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let into = empty(&mut doc);
    let copy = doc
        .fill_component_sharing(bearing, into, None, &BTreeSet::from([ring, cage]))
        .unwrap();
    assert_eq!(copy.features.len(), 3);
    assert_all_taken(&mut doc, &copy, 1);
}

#[test]
fn a_sketch_that_projects_a_line_outside_the_copied_component_is_evaluated() {
    // The copy sees the frame's line from elsewhere, 200 mm away as it is
    // placed: its sketch differs, which is told with why it is evaluated.
    let mut doc = Document::new(MockKernel::default());
    let (frame, frame_at) = doc
        .add_component(Some("Frame"), ComponentUid::ROOT, Transform::IDENTITY)
        .unwrap();
    let (part, part_at) = doc
        .add_component(Some("Part"), ComponentUid::ROOT, shift(20.0, 0.0, 0.0))
        .unwrap();
    doc.activate_component(frame).unwrap();
    let (source, line, _) = rectangle(&mut doc);
    doc.activate_component(part).unwrap();
    let (sketch, _, region) = rectangle(&mut doc);
    project(&mut doc, (source, line, &[frame_at]), (sketch, &[part_at]));
    raise(&mut doc, sketch, &region);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let into = empty(&mut doc);
    let copy = doc
        .fill_component_sharing(part, into, None, &BTreeSet::new())
        .unwrap();
    assert_eq!(
        copy.results.apart,
        [(
            copy.features[&sketch],
            "it reads what the copy does not have (geometry by 2.0e2 mm)".to_owned()
        )]
    );
    assert_as_evaluated(&mut doc);
}

/// A bearing with a ring, a box 20 long, and a cage: a sketch that projects
/// the ring's long top edge and the revolve of a rectangle of it, which reads
/// the whole sketch; with `top`, a sketch that projects the ring's top face
/// and the extrusion of it, which reads the region it finds. The ring then
/// gets the feature `later` gives for its body, and the bearing is copied
/// sharing the ring. What was copied and the cage's sketch.
fn copied_bearing(
    top: bool,
    later: impl Fn(BodyUid) -> Value,
) -> (Document<MockKernel>, ComponentCopy, FeatureUid) {
    let kernel = MockKernel::default();
    // (The box's edges lie on its bounds as they are at the time.)
    kernel.box_faces.set(true);
    kernel.box_edges.set(true);
    kernel.box_edge_curves.set(true);
    kernel.box_face_outlines.set(true);
    let mut doc = Document::new(kernel);
    let (bearing, bearing_at) = doc
        .add_component(Some("Bearing"), ComponentUid::ROOT, Transform::IDENTITY)
        .unwrap();
    let (ring, ring_at) = doc
        .add_component(Some("Ring"), bearing, Transform::IDENTITY)
        .unwrap();
    let (cage, cage_at) = doc
        .add_component(Some("Cage"), bearing, shift(100.0, 0.0, 0.0))
        .unwrap();
    doc.activate_component(ring).unwrap();
    let block = json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 20,
                       "width": 10, "height": 10, "operation": "new_body"});
    let made = doc.add_feature(&def(block), None).unwrap().uid;
    let body = BodyUid::new(made, 0);
    doc.activate_component(cage).unwrap();
    let (sketch, drawn, source) = if top {
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        (sketch, None, format!("{made}:top"))
    } else {
        let (sketch, _, region) = rectangle(&mut doc);
        (
            sketch,
            Some(region),
            format!("E{{{made}:side0|{made}:top}}"),
        )
    };
    let source: TopoName = source.parse().unwrap();
    doc.project_from(
        sketch,
        &source,
        Some(body),
        true,
        Some(&[bearing_at, ring_at]),
        Some(&[bearing_at, cage_at]),
        false,
    )
    .unwrap();
    if let Some(region) = drawn {
        let profile = json!({"sketch": sketch, "region": region});
        let revolve = json!({"type": "revolve", "profiles": [profile], "axis": "y",
                             "extent": {"type": "full"}, "operation": "new_body"});
        doc.add_feature(&def(revolve), None).unwrap();
    } else {
        let region = doc.sketch_output(sketch).unwrap().regions[0].key.clone();
        raise(&mut doc, sketch, &region);
    }
    doc.activate_component(ring).unwrap();
    doc.add_feature(&def(later(body)), None).unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    // (The ring reads nothing outside itself, the cage reads the ring.)
    assert_eq!(doc.sharing_blocker(ring, &BTreeSet::new()), None);
    let into = empty(&mut doc);
    let copy = doc
        .fill_component_sharing(bearing, into, None, &BTreeSet::new())
        .unwrap();
    assert_eq!(copy.features.len(), 2);
    (doc, copy, sketch)
}

/// The ring made `length` long after the cage.
fn lengthened(length: f64) -> impl Fn(BodyUid) -> Value {
    move |body| {
        json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": length,
               "width": 10, "height": 10, "operation": "join", "participants": [body]})
    }
}

/// What a feature would not take the same from the sketches `a` and `b`.
fn difference(
    doc: &Document<MockKernel>,
    a: FeatureUid,
    b: FeatureUid,
) -> Option<SketchDifference> {
    let as_is = |name: &str| name.to_owned();
    let (a, b) = (doc.sketch_output(a).unwrap(), doc.sketch_output(b).unwrap());
    a.difference(b, &as_is)
}

#[test]
fn what_is_made_of_a_sketch_that_is_the_same_on_the_finished_neighbour_is_taken() {
    // The ring's other top edge is rounded after the cage: the projected one
    // is where it was.
    let (mut doc, copy, sketch) = copied_bearing(false, |body| {
        let ring = body.feature;
        json!({"type": "fillet", "body": body, "radius": 1,
               "edges": [format!("E{{{ring}:side2|{ring}:top}}")]})
    });
    assert_eq!(difference(&doc, sketch, copy.features[&sketch]), None);
    assert_all_taken(&mut doc, &copy, 1);
}

#[test]
fn what_is_made_of_a_sketch_whose_numbers_are_rounded_otherwise_is_taken() {
    // The projected edge comes back a millionth of a micrometre longer: the
    // geometry kernel takes the two for one. Of the whole sketch (a revolve),
    // and of the region the projected face's outline bounds (an extrusion).
    for top in [false, true] {
        let (mut doc, copy, sketch) = copied_bearing(top, lengthened(20.000_000_001));
        let copied = copy.features[&sketch];
        let solved = |sketch| doc.sketch_output(sketch).unwrap().solved.clone();
        assert_ne!(solved(sketch), solved(copied));
        assert_eq!(difference(&doc, sketch, copied), None);
        assert_eq!(copy.results.taken, 1, "{:?}", copy.results);
        assert!(copy.results.apart.is_empty(), "{:?}", copy.results);
        // The versions are those an evaluation of the copy gives.
        let versions = doc.versions();
        doc.try_recompute_all().unwrap();
        assert_eq!(doc.versions(), versions);
    }
}

#[test]
fn what_is_made_of_a_sketch_the_finished_neighbour_changed_is_evaluated() {
    // The ring gets longer after the cage, and the projected edge with it: by
    // its own length, and by a nanometre, which is no rounding.
    for (top, length) in [(false, 40.0), (false, 20.000_001), (true, 20.000_001)] {
        let (mut doc, copy, sketch) = copied_bearing(top, lengthened(length));
        let copied = copy.features[&sketch];
        let by = difference(&doc, sketch, copied).and_then(|d| d.by);
        assert!(by.is_some_and(|mm| (mm - (length - 20.0)).abs() < 1e-9));
        assert_eq!(copy.results.taken, 0, "{:?}", copy.results);
        // Told with what of the sketch differs.
        let [(uid, why)] = &copy.results.apart[..] else {
            panic!("{:?}", copy.results);
        };
        assert_eq!(*uid, copied);
        let told = "a body of another component differs (geometry by ";
        assert!(why.starts_with(told), "{why}");
        let made = if top { "extrude" } else { "revolve" };
        assert!(evaluated(&doc).contains(&made));
        assert_as_evaluated(&mut doc);
    }
}

#[test]
fn a_sketch_gives_the_same_whatever_its_projections_followed_but_not_otherwise_placed() {
    let mut doc = Document::new(MockKernel::default());
    let (sketch, _, _) = rectangle(&mut doc);
    let output = doc.sketch_output(sketch).unwrap().clone();
    let from = |other: &SketchOutput| output.difference(other, &|name| name.to_owned());
    let mut followed = output.clone();
    followed.follow = Arc::new(vec![ProjectionFollow {
        lost: true,
        ..ProjectionFollow::default()
    }]);
    assert_eq!(from(&followed), None);
    // Rounding is no difference, what the geometry kernel tells apart is.
    let mut placed = output.clone();
    placed.frame.origin[0] = 1e-12;
    assert_eq!(from(&placed), None);
    placed.frame.origin[0] = 1e-6;
    let told = from(&placed).map(|d| d.to_string());
    assert_eq!(told.as_deref(), Some("plane by 1.0e-6 mm"));
    let mut without = output.clone();
    without.regions.clear();
    let told = from(&without).map(|d| d.to_string());
    assert_eq!(told.as_deref(), Some("regions"));
}
