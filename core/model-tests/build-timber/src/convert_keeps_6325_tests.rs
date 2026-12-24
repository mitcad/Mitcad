// SPDX-License-Identifier: MIT
//! Convert to Features keeps what the view does with a part's bodies
//! (mitcad#6325), with the mock kernel: a placed profile whose component
//! places a cap, an explode view of that component whose first step moves
//! the profile's body along its end face and turns it about a slot's frame
//! and whose second moves the cap along the other end face, an explode view
//! of the root that moves the profile along its own end face, the body
//! isolated and not selectable. Converted, the steps move the new body the
//! same way, the view shows it alone and does not pick it, and undo gives
//! the part all of them back. A step whose direction was gone already does
//! not refuse the conversion.

use serde_json::{Value, json};

use mitcad_model::features::{GeomRef, OccurrencePath, SketchPlane};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, ExplodePart, ExplodeState, Isolated, Unselectable};
use mitcad_model_tests_support::test_library::*;

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    command(doc, cmd).unwrap_or_else(|e| panic!("{text}: {e}"))
}

/// A 30 x 30 profile 400 long whose component places a cap, a block at its
/// far end: the profile's component, its derived part, its path from the
/// root and the cap's path from the component.
fn capped(
    doc: &mut Document<MockKernel>,
) -> (ComponentUid, FeatureUid, OccurrencePath, OccurrencePath) {
    let placed = first(doc, "p30", [100.0, 0.0, 0.0], 400.0);
    let profile = component(&placed);
    let part = derived(doc, profile);
    let (cap, at) = doc
        .add_component(
            Some("Cap"),
            profile,
            Transform::translation([0.0, 0.0, 400.0]),
        )
        .unwrap();
    let active = doc.assembly().active;
    doc.activate_component(cap).unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
    doc.activate_component(active).unwrap();
    all_ok(doc);
    let path = doc.assembly().paths_to(profile).remove(0);
    (
        profile,
        part,
        OccurrencePath(path),
        OccurrencePath(vec![at]),
    )
}

fn convert(doc: &mut Document<MockKernel>, profile: ComponentUid, old: BodyUid) -> BodyUid {
    let answer = run(
        doc,
        json!({"cmd": "convert_derived_part", "component": profile.to_string()}),
    );
    answer["bodies"][old.to_string()]
        .as_str()
        .unwrap_or_else(|| panic!("{old}: {answer}"))
        .parse()
        .unwrap()
}

/// The bodies the view shows.
fn shown(doc: &Document<MockKernel>) -> Vec<BodyUid> {
    doc.shown_instances().iter().map(|i| i.body).collect()
}

/// `now` does what `was` did, with the body `new` in place of `old`.
fn assert_same_motions(was: &ExplodeState, now: &ExplodeState, old: BodyUid, new: BodyUid) {
    assert_eq!(now.warnings, Vec::<String>::new());
    assert_eq!(was.steps.len(), now.steps.len());
    for (a, b) in was.steps.iter().zip(&now.steps) {
        let parts: Vec<ExplodePart> = a
            .parts
            .iter()
            .map(|part| match part {
                ExplodePart::Body(body) if *body == old => ExplodePart::Body(new),
                other => other.clone(),
            })
            .collect();
        assert_eq!(b.parts, parts, "{}", a.name);
        assert!(
            (a.distance - b.distance).abs() < 1e-9 && (a.angle - b.angle).abs() < 1e-9,
            "{a:?} {b:?}"
        );
        assert_eq!(a.direction.is_some(), b.direction.is_some(), "{b:?}");
        assert_eq!(a.axis.is_some(), b.axis.is_some(), "{b:?}");
        if let (Some(u), Some(v)) = (a.direction, b.direction) {
            assert!(close(u, v), "{a:?} {b:?}");
        }
        if let (Some((p, u)), Some((q, v))) = (a.axis, b.axis) {
            assert!(close(p, q) && close(u, v), "{a:?} {b:?}");
        }
        for point in [[0.0; 3], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]] {
            assert!(
                close(
                    a.transform.apply_point(point),
                    b.transform.apply_point(point)
                ),
                "{a:?} {b:?}"
            );
        }
    }
}

#[test]
fn a_converted_part_keeps_its_explode_steps_isolation_and_selectable() {
    let mut doc = design();
    let (profile, part, path, cap) = capped(&mut doc);
    let old = BodyUid::new(part, 0);
    assert_eq!(doc.component_bodies(profile), vec![old]);
    let end = |name: &str| json!({"body": old.to_string(), "face": format!("{part}:{name}")});
    run(
        &mut doc,
        json!({"cmd": "add_explode_view", "name": "Apart", "component": profile.to_string(),
               "steps": [
                   {"bodies": [old.to_string()],
                    "distance": 60, "direction": {"geometry": end("end_b")},
                    "angle": 90,
                    "axis": {"geometry": {"mount": format!("{part}:mount(slot_x+_1)")}}},
                   {"occurrences": [cap.to_string()],
                    "distance": 25, "direction": {"geometry": end("end_a"), "flip": true}}]}),
    );
    run(
        &mut doc,
        json!({"cmd": "add_explode_view", "name": "Whole", "steps": [
                   {"occurrences": [path.to_string()], "distance": 40,
                    "direction": {"occurrence": path.to_string(), "geometry": end("end_b")}}]}),
    );
    let apart = doc.explode_state("Apart", None).unwrap();
    let whole = doc.explode_state("Whole", None).unwrap();
    assert!(apart.warnings.is_empty(), "{:?}", apart.warnings);
    assert!(whole.warnings.is_empty(), "{:?}", whole.warnings);
    // The body turns about the slot's frame, along x, and moves 60 along z.
    assert_eq!(apart.steps[0].parts, vec![ExplodePart::Body(old)]);
    assert!(close(
        apart.steps[0].transform.apply_point([0.0, 10.0, 0.0]),
        [0.0, 0.0, 70.0]
    ));
    assert!(close(
        apart.steps[1].transform.apply_point([0.0; 3]),
        [0.0, 0.0, 25.0]
    ));
    assert!(close(
        whole.steps[0].transform.apply_point([0.0; 3]),
        [0.0, 0.0, 40.0]
    ));

    // The profile's body alone in the view, and not picked there.
    let isolated = |body: BodyUid| {
        vec![Isolated {
            body: Some(body),
            occurrence: path.to_string(),
        }]
    };
    let unselectable = |body: BodyUid| {
        vec![Unselectable {
            body: Some(body),
            sketch: None,
            occurrence: path.to_string(),
        }]
    };
    assert_eq!(shown(&doc).len(), 2, "the profile and its cap");
    doc.set_isolation(isolated(old)).unwrap();
    doc.set_selectable(unselectable(old).remove(0), false)
        .unwrap();
    assert_eq!(shown(&doc), vec![old]);
    assert_eq!(doc.unselectable(), unselectable(old));
    let before = doc.to_json();

    let new = convert(&mut doc, profile, old);
    all_ok(&doc);
    assert_ne!(new.feature, part);
    assert_eq!(doc.component_bodies(profile), vec![new]);
    let steps = &doc.explode_view("Apart").unwrap().steps;
    assert_eq!(steps[0].bodies, vec![new]);
    // Along the new body's faces and about the copied joint origin.
    for axis in [&steps[0].direction, &steps[1].direction] {
        let geometry = axis.as_ref().unwrap().geometry.as_ref();
        assert!(
            matches!(geometry, Some(GeomRef::Face { body, face })
                if *body == new && face.feature == new.feature),
            "{geometry:?}"
        );
    }
    assert!(steps[1].direction.as_ref().unwrap().flip);
    assert!(matches!(
        steps[0].axis.as_ref().unwrap().geometry,
        Some(GeomRef::Datum(_))
    ));
    assert_same_motions(&apart, &doc.explode_state("Apart", None).unwrap(), old, new);
    assert_same_motions(&whole, &doc.explode_state("Whole", None).unwrap(), old, new);
    assert_eq!(doc.isolation(), isolated(new));
    assert_eq!(shown(&doc), vec![new]);
    assert_eq!(doc.unselectable(), unselectable(new));

    // One step back: the part has all of them again.
    assert_eq!(doc.undo().as_deref(), Some("Convert to Features"));
    assert_eq!(doc.to_json(), before);
    assert_eq!(doc.explode_state("Apart", None).unwrap(), apart);
    assert_eq!(doc.explode_state("Whole", None).unwrap(), whole);
    assert_eq!(shown(&doc), vec![old]);
    assert_eq!(doc.isolation(), isolated(old));
    assert_eq!(doc.unselectable(), unselectable(old));
}

#[test]
fn a_step_whose_direction_was_gone_does_not_refuse() {
    let mut doc = design();
    let (profile, part, _, _) = capped(&mut doc);
    let old = BodyUid::new(part, 0);
    // A face its library design does not have (any more).
    run(
        &mut doc,
        json!({"cmd": "add_explode_view", "name": "Apart", "component": profile.to_string(),
               "steps": [{"bodies": [old.to_string()], "distance": 60,
                          "direction": {"geometry": {
                              "body": old.to_string(),
                              "face": format!("{part}:part(F90:top)")}}}]}),
    );
    let direction = doc.explode_view("Apart").unwrap().steps[0]
        .direction
        .clone();
    let was = doc.explode_state("Apart", None).unwrap();
    assert_eq!(was.warnings.len(), 1, "{:?}", was.warnings);

    let new = convert(&mut doc, profile, old);
    let step = &doc.explode_view("Apart").unwrap().steps[0];
    assert_eq!(step.bodies, vec![new]);
    assert_eq!(step.direction, direction);
    // It says so as before, and no more than that.
    let now = doc.explode_state("Apart", None).unwrap();
    assert_eq!(now.warnings.len(), 1, "{:?}", now.warnings);
    assert_eq!(now.steps[0].parts, vec![ExplodePart::Body(new)]);
}
