// SPDX-License-Identifier: MIT
//! Shaft splines (mitcad#2646) in documents with the mock kernel: an ISO
//! 4156 spline cut into a shaft from the end nearer the pick, with a
//! run-out and its teeth as a parameter; its mate in a bore taking its
//! sizes; DIN 5480 and ISO 14 splines; the callout of a spline's face; and
//! the refusals, in words. A hub component's bore mating a shaft
//! component's spline (mitcad#2708): its spaces on the shaft's teeth where
//! the two are assembled, following the shaft's tooth count and the
//! occurrences' moves, and the failures in words; and the shaft's component
//! not replaced by a link while the hub mates it (mitcad#6500).

use serde_json::{Value, json};

use mitcad_model::features::{SketchPlane, ValueInput};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::{Axis, Cylinder};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{FaceName, SegmentKey};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus, ModelError};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.command(&value.to_string()).unwrap()).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> Result<FeatureUid, ModelError> {
    doc.add_feature(&def(value), None).map(|added| added.uid)
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn ok(doc: &Document<MockKernel>, uid: FeatureUid) {
    assert_eq!(status(doc, uid), FeatureStatus::Ok, "{uid}");
}

fn rejected(doc: &mut Document<MockKernel>, value: Value) -> String {
    match add(doc, value) {
        Err(error) => error.to_string(),
        Ok(uid) => match status(doc, uid) {
            FeatureStatus::Failed(message) => message.agent_text().to_owned(),
            other => panic!("expected a failure, got {other:?}"),
        },
    }
}

fn last_spec(doc: &Document<MockKernel>) -> String {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|s| s.starts_with("gear_sweep"))
        .cloned()
        .expect("a sweep")
}

/// A round bar on XY about the origin, `diameter` across (the parameter
/// `name`) and `length` up z: its body and side face.
fn bar(
    doc: &mut Document<MockKernel>,
    name: &str,
    diameter: &str,
    length: f64,
) -> (String, String) {
    command(
        doc,
        json!({"cmd": "add_parameter", "name": name, "expression": diameter}),
    );
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let added = doc
        .add_circle(sketch, [0.0, 0.0], &ValueInput::Name(name.into()))
        .unwrap();
    let extrude = add(
        doc,
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": added.region}],
               "extent": {"type": "distance", "distance": length},
               "operation": "new_body"}),
    )
    .unwrap();
    ok(doc, extrude);
    let side = FaceName::side(extrude, SegmentKey::closed(added.curves[0]));
    (format!("{extrude}.b0"), side.to_string())
}

/// A hub's bore as the kernel gives it: `face` a hole's wall `radius`
/// across half, `length` up z from the origin.
fn bore(doc: &Document<MockKernel>, face: &str, radius: f64, length: f64) {
    doc.kernel().face_cylinders.borrow_mut().insert(
        face.to_owned(),
        Cylinder {
            axis: Axis {
                origin: [0.0, 0.0, 0.0],
                direction: [0.0, 0.0, 1.0],
            },
            radius,
            length,
            internal: true,
        },
    );
}

fn spline(body: &str, face: &str, extra: Value) -> Value {
    let mut value = json!({"type": "shaft_spline", "body": body, "face": face});
    for (k, v) in extra.as_object().unwrap() {
        value[k] = v.clone();
    }
    value
}

/// The lines of a hole callout on a face of `body`.
fn callout(doc: &mut Document<MockKernel>, body: &str, face: &str) -> Value {
    let added = command(
        doc,
        json!({"cmd": "add_annotation", "kind": "hole_callout",
               "a": {"body": body, "face": face}, "at": [31.25, 0.0, 39.0]}),
    );
    let name = added["name"].as_str().unwrap().to_owned();
    query(doc, json!({"query": "annotations"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == name.as_str())
        .map(|a| a["label"]["lines"].clone())
        .expect("the callout")
}

#[test]
fn an_iso_4156_spline_cuts_a_shaft_and_its_mate_a_bore() {
    let mut doc = Document::new(MockKernel::default());
    // The callouts measure their picks (as the annotation tests do).
    doc.kernel().measures_selections.set(true);
    // EXT 24z x 2.5m x 30P: a shaft of its major diameter, 62.5.
    let (shaft, side) = bar(&mut doc, "shaft_d", "62.5 mm", 40.0);
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "z", "expression": "24", "unit": ""}),
    );
    let outside = add(
        &mut doc,
        spline(
            &shaft,
            &side,
            json!({"standard": "iso_4156", "module": 2.5, "teeth": "z", "fit": "f",
                   "length": 20, "near": [31.25, 0, 39]}),
        ),
    )
    .unwrap();
    ok(&doc, outside);
    // From the top end (nearer the pick) down 20 mm.
    let spec = last_spec(&doc);
    assert!(spec.contains("at [0.0, 0.0, 40.0]"), "{spec}");
    assert!(spec.ends_with("from 0 length 20 twist 0"), "{spec}");
    // Its callout names it (the body keeps its id and takes the teeth's
    // faces).
    assert_eq!(
        callout(&mut doc, &shaft, &format!("{outside}:tip(1)")),
        json!(["EXT 24z x 2.5m x 30P x f ISO 4156"])
    );

    // The mate in a hub's bore of the internal minor diameter, 57.5: the
    // whole bore's length.
    let (hub, wall) = bar(&mut doc, "hub_d", "80 mm", 20.0);
    bore(&doc, &wall, 28.75, 20.0);
    let inside = add(&mut doc, spline(&hub, &wall, json!({"mate": outside}))).unwrap();
    ok(&doc, inside);
    let spec = last_spec(&doc);
    assert!(spec.ends_with("from 0 length 20 twist 0"), "{spec}");
    assert_eq!(
        callout(&mut doc, &hub, &format!("{inside}:tip(1)")),
        json!(["INT 24z x 2.5m x 30P x H ISO 4156"])
    );

    // A tooth more: the major diameter 65, less f's 0.052, does not fit the shaft (the
    // mate's minor diameter 60 is wider than its bore: it turns the bore
    // out to it).
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "z", "value": 25}),
    );
    match status(&doc, outside) {
        FeatureStatus::Failed(message) => assert!(
            message
                .agent_text()
                .contains("the shaft is thinner than the spline's major diameter of 64.948 mm"),
            "{}",
            message.agent_text()
        ),
        other => panic!("expected a failure, got {other:?}"),
    }
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "z", "value": 24}),
    );
    ok(&doc, outside);
    ok(&doc, inside);
}

#[test]
fn a_run_out_follows_the_spline_and_the_start_is_measured_from_an_end() {
    let mut doc = Document::new(MockKernel::default());
    let (shaft, side) = bar(&mut doc, "shaft_d", "62.5 mm", 40.0);
    let uid = add(
        &mut doc,
        spline(
            &shaft,
            &side,
            json!({"standard": "iso_4156", "module": 2.5, "teeth": 24, "root": "fillet",
                   "offset": 5, "length": 15, "run_out": 3}),
        ),
    )
    .unwrap();
    ok(&doc, uid);
    // From the low end (no pick), 5 mm up, 15 mm and the run-out's 3.
    let spec = last_spec(&doc);
    assert!(spec.contains("at [0.0, 0.0, 5.0]"), "{spec}");
    assert!(spec.ends_with("from 0 length 18 twist 0"), "{spec}");
    // Without a length, the rest of the face from the offset.
    let rest = add(
        &mut doc,
        spline(
            &shaft,
            &side,
            json!({"standard": "iso_4156", "module": 2.5, "teeth": 24, "offset": 10,
                   "flip": true}),
        ),
    )
    .unwrap();
    ok(&doc, rest);
    let spec = last_spec(&doc);
    assert!(spec.contains("at [0.0, 0.0, 30.0]"), "{spec}");
    assert!(spec.ends_with("from 0 length 30 twist 0"), "{spec}");
}

#[test]
fn din_5480_and_iso_14_splines_fit_their_shafts() {
    let mut doc = Document::new(MockKernel::default());
    // W 25x1.25x18 on a 25 mm shaft: turned down to 24.75.
    let (shaft, side) = bar(&mut doc, "shaft_d", "25 mm", 30.0);
    let din = add(
        &mut doc,
        spline(
            &shaft,
            &side,
            json!({"standard": "din_5480", "reference_diameter": 25, "module": 1.25,
                   "teeth": 18, "fit": "e"}),
        ),
    )
    .unwrap();
    ok(&doc, din);
    let wrong = rejected(
        &mut doc,
        spline(
            &shaft,
            &side,
            json!({"standard": "din_5480", "reference_diameter": 25, "module": 1.25,
                   "teeth": 20}),
        ),
    );
    assert!(
        wrong.contains("20 teeth do not fit a reference diameter of 25 mm with module 1.25: DIN 5480 takes 18 or 19 teeth for it"),
        "{wrong}"
    );
    // ISO 14 6x23x26 on a 26 mm shaft.
    let (bar26, side26) = bar(&mut doc, "keyed_d", "26 mm", 30.0);
    let keys = add(
        &mut doc,
        spline(
            &bar26,
            &side26,
            json!({"standard": "iso_14", "size": "6x23x26"}),
        ),
    )
    .unwrap();
    ok(&doc, keys);
    let unknown = rejected(
        &mut doc,
        spline(
            &bar26,
            &side26,
            json!({"standard": "iso_14", "size": "6x23x27"}),
        ),
    );
    assert!(unknown.contains("ISO 14 has no such size"), "{unknown}");
}

#[test]
fn shaft_splines_refuse_in_words() {
    let mut doc = Document::new(MockKernel::default());
    let (shaft, side) = bar(&mut doc, "shaft_d", "62.5 mm", 40.0);
    let iso = |extra: Value| {
        let mut v = json!({"standard": "iso_4156", "module": 2.5, "teeth": 24});
        for (k, x) in extra.as_object().unwrap() {
            v[k] = x.clone();
        }
        v
    };
    // Too thin a shaft for module 3.
    let thin = rejected(&mut doc, spline(&shaft, &side, iso(json!({"module": 3}))));
    assert!(
        thin.contains("the shaft is thinner than the spline's major diameter of 75 mm"),
        "{thin}"
    );
    let angle = rejected(
        &mut doc,
        spline(&shaft, &side, iso(json!({"pressure_angle": "20 deg"}))),
    );
    assert!(angle.contains("30, 37.5 or 45 degrees"), "{angle}");
    let flat = rejected(
        &mut doc,
        spline(
            &shaft,
            &side,
            iso(json!({"pressure_angle": "45 deg", "root": "flat"})),
        ),
    );
    assert!(flat.contains("have a fillet root"), "{flat}");
    let missing = rejected(&mut doc, spline(&shaft, &side, json!({"module": 2.5})));
    assert!(missing.contains("standard"), "{missing}");
    let extra = rejected(
        &mut doc,
        spline(&shaft, &side, iso(json!({"size": "6x23x26"}))),
    );
    assert!(
        extra.contains("an ISO 4156 spline takes no size"),
        "{extra}"
    );
    let negative = rejected(&mut doc, spline(&shaft, &side, iso(json!({"run_out": -1}))));
    assert!(
        negative.contains("run-out must not be negative"),
        "{negative}"
    );
    // A mate that is no spline, and a mate on a shaft.
    let shaft_feature: FeatureUid = shaft.split('.').next().unwrap().parse().unwrap();
    let no_spline = rejected(
        &mut doc,
        spline(&shaft, &side, json!({"mate": shaft_feature})),
    );
    assert!(
        no_spline.contains("the mate is not a shaft spline"),
        "{no_spline}"
    );
    let outside = add(&mut doc, spline(&shaft, &side, iso(json!({"length": 10})))).unwrap();
    ok(&doc, outside);
    let (other, other_side) = bar(&mut doc, "other_d", "62.5 mm", 40.0);
    let on_shaft = rejected(
        &mut doc,
        spline(&other, &other_side, json!({"mate": outside})),
    );
    assert!(
        on_shaft.contains("a mating spline goes into a bore: pick the hole's wall"),
        "{on_shaft}"
    );
    // A bore wider than the minor diameter, and a fit class in a bore.
    let (hub, wall) = bar(&mut doc, "hub_d", "80 mm", 20.0);
    bore(&doc, &wall, 30.0, 20.0);
    let wide = rejected(&mut doc, spline(&hub, &wall, json!({"mate": outside})));
    assert!(
        wide.contains("the bore is wider than the spline's minor diameter of 57.5 mm"),
        "{wide}"
    );
    bore(&doc, &wall, 28.0, 20.0);
    let fitted = rejected(&mut doc, spline(&hub, &wall, iso(json!({"fit": "f"}))));
    assert!(fitted.contains("an internal spline is H"), "{fitted}");
    let sized = rejected(
        &mut doc,
        spline(&hub, &wall, json!({"mate": outside, "teeth": 20})),
    );
    assert!(sized.contains("leave out teeth"), "{sized}");
}

// ---------------------------------------------------------------------------
// Mating another component's spline (mitcad#2708)

fn near3(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1.0e-9)
}

/// Tooth 1's direction (an internal spline's space 1) as the spline's
/// result keeps it, in its component's coordinates.
fn tooth(doc: &Document<MockKernel>, uid: FeatureUid) -> [f64; 3] {
    let frame = doc
        .last_result()
        .result(uid)
        .and_then(|r| r.output.as_ref())
        .and_then(|o| o.mounts.as_ref())
        .and_then(|m| m.get("spline").copied())
        .unwrap_or_else(|| panic!("{uid} has no frame spline"));
    std::array::from_fn(|r| frame.linear[r][0])
}

/// A placement turned `degrees` about z and moved `up` along it.
fn turned(degrees: f64, up: f64) -> Transform {
    Transform::translation([0.0, 0.0, up])
        .after(&Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], degrees.to_radians()).unwrap())
}

/// The sweeps the mock kernel made for a feature, in order.
fn sweeps(doc: &Document<MockKernel>, uid: FeatureUid) -> Vec<String> {
    let lead = format!("gear_sweep {uid} ");
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .filter(|s| s.starts_with(&lead))
        .cloned()
        .collect()
}

fn failure(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match status(doc, uid) {
        FeatureStatus::Failed(message) => message.agent_text().to_owned(),
        other => panic!("expected a failure, got {other:?}"),
    }
}

/// Save Component as Design of a shaft with Replace with a Link takes its
/// spline out of this design: refused in words while a hub outside mates
/// with it, and done once the hub's spline has its own sizes (mitcad#6500).
#[test]
fn a_shaft_is_not_replaced_by_a_link_while_a_hub_mates_its_spline() {
    let dir = mitcad_model::testing::unique_temp_dir("6500-shaft-link");
    let mut doc = Document::new(MockKernel::default());
    // The shaft (O2) in a gearbox (O1), the hub (O3) beside the gearbox.
    let (gearbox, _) = doc
        .create_component(Some("Gearbox"), turned(0.0, 5.0), true)
        .unwrap();
    doc.create_component(Some("Shaft"), turned(90.0, 0.0), true)
        .unwrap();
    assert_eq!(
        doc.assembly().occurrence(OccurrenceUid(2)).unwrap().parent,
        gearbox
    );
    let (shaft, side) = bar(&mut doc, "shaft_d", "62.5 mm", 40.0);
    let sizes = json!({"standard": "iso_4156", "module": 2.5, "teeth": 24});
    let outside = add(&mut doc, spline(&shaft, &side, sizes.clone())).unwrap();
    ok(&doc, outside);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.create_component(Some("Hub"), turned(30.0, 10.0), true)
        .unwrap();
    let (hub, wall) = bar(&mut doc, "hub_d", "80 mm", 20.0);
    bore(&doc, &wall, 25.0, 20.0);
    let mated = json!({"mate": outside, "mate_link": {"source": "O1/O2", "target": "O3"}});
    let inside = add(&mut doc, spline(&hub, &wall, mated)).unwrap();
    ok(&doc, inside);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let outside_name = doc.feature(outside).unwrap().name.clone();
    let inside_name = doc.feature(inside).unwrap().name.clone();

    // The shaft itself, and the gearbox that holds it: the hub's spline is
    // named, no file is written and the design stays as it was.
    let save = |component: &str, replace: bool| {
        json!({"cmd": "save_component_as_design", "component": component, "base": dir,
               "path": dir.join(format!("{component}.mitcad")), "replace": replace})
    };
    let before = doc.to_json();
    for component in ["Shaft", "Gearbox"] {
        let error = doc
            .command(&save(component, true).to_string())
            .unwrap_err()
            .to_string();
        let words = format!(
            "{component} cannot be replaced by a link while {inside_name} mates with \
             {outside_name} in it: a linked component keeps no splines to mate with; give \
             {inside_name} its own sizes first"
        );
        assert!(error.contains(&words), "{error}");
        assert!(!dir.join(format!("{component}.mitcad")).exists());
        assert_eq!(doc.to_json(), before);
        ok(&doc, inside);
    }
    // Without the link the shaft keeps its spline here: saved.
    command(&mut doc, save("Shaft", false));
    assert!(dir.join("Shaft.mitcad").exists());
    assert_eq!(doc.to_json(), before);

    // As the words say: the hub's spline with its own sizes does not need
    // the shaft's, and the link replaces the shaft.
    doc.edit_feature(inside, &def(spline(&hub, &wall, sizes)))
        .unwrap();
    ok(&doc, inside);
    command(&mut doc, save("Shaft", true));
    assert!(doc.feature(outside).is_none());
    ok(&doc, inside);
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_hub_component_mates_a_shaft_component_spline_where_they_are_assembled() {
    let mut doc = Document::new(MockKernel::default());
    // The shaft's component (O1) turned 90 degrees about z: a bar 62.5
    // across, EXT z x 2.5m x 30P with tooth 1 at 10 degrees.
    let shaft_at = turned(90.0, 0.0);
    doc.create_component(Some("Shaft"), shaft_at, true).unwrap();
    let (shaft, side) = bar(&mut doc, "shaft_d", "62.5 mm", 40.0);
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "z", "expression": "24", "unit": ""}),
    );
    let outside = add(
        &mut doc,
        spline(
            &shaft,
            &side,
            json!({"standard": "iso_4156", "module": 2.5, "teeth": "z", "fit": "f",
                   "angle": "10 deg"}),
        ),
    )
    .unwrap();
    ok(&doc, outside);

    // The hub's component (O2) turned 30 degrees and 10 up: a bore 50
    // across, narrower than the internal minor diameters of 24 and 23
    // teeth (57.5 and 55), which it turns out.
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let mut hub_at = turned(30.0, 10.0);
    doc.create_component(Some("Hub"), hub_at, true).unwrap();
    let (hub, wall) = bar(&mut doc, "hub_d", "80 mm", 20.0);
    bore(&doc, &wall, 25.0, 20.0);
    let link = json!({"source": "O1", "target": "O2"});
    let inside = add(
        &mut doc,
        spline(&hub, &wall, json!({"mate": outside, "mate_link": link})),
    )
    .unwrap();
    ok(&doc, inside);
    assert_eq!(doc.feature(inside).unwrap().component, ComponentUid(2));
    // Its space 1 lies on the shaft's tooth 1 in the assembly, which in
    // the hub's own coordinates is 60 degrees on from the shaft's.
    let shaft_tooth = shaft_at.apply_vector(tooth(&doc, outside));
    let hub_space = hub_at.apply_vector(tooth(&doc, inside));
    assert!(
        near3(shaft_tooth, hub_space),
        "{shaft_tooth:?} {hub_space:?}"
    );
    assert!(!near3(tooth(&doc, outside), tooth(&doc, inside)));
    let made = sweeps(&doc, inside);

    // The shaft takes a tooth less: the hub's spline follows it.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "z", "value": 23}),
    );
    ok(&doc, outside);
    ok(&doc, inside);
    let now = sweeps(&doc, inside);
    assert!(now.len() > made.len(), "{now:?}");
    assert_ne!(now.last(), made.last(), "the outline of 23 spaces");
    let def = query(&doc, json!({"query": "feature", "uid": inside}));
    assert_eq!(def["def"]["mate_link"], link, "{def}");

    // The hub turns on the shaft: its spline turns back with it.
    hub_at = turned(45.0, 10.0);
    doc.set_occurrence_transform(OccurrenceUid(2), hub_at, false)
        .unwrap();
    ok(&doc, inside);
    let shaft_tooth = shaft_at.apply_vector(tooth(&doc, outside));
    let hub_space = hub_at.apply_vector(tooth(&doc, inside));
    assert!(
        near3(shaft_tooth, hub_space),
        "{shaft_tooth:?} {hub_space:?}"
    );
    // The link is listed with the occurrences the spline refers to.
    let entry = doc.feature(inside).unwrap();
    let used = mitcad_model::internal::joints::referenced_occurrences(&entry.def);
    assert!(used.contains(&OccurrenceUid(1)) && used.contains(&OccurrenceUid(2)));

    // The shaft's spline suppressed: the hub's fails on the timeline, in
    // words.
    doc.set_suppressed(outside, true).unwrap();
    let missing = failure(&doc, inside);
    assert!(
        missing
            .contains("the shaft's spline it mates with is not made at this point of the timeline"),
        "{missing}"
    );
    doc.set_suppressed(outside, false).unwrap();
    ok(&doc, inside);

    // A mate of another component without its occurrence, and one through
    // an occurrence of another component than the mate's.
    let unlinked = rejected(&mut doc, spline(&hub, &wall, json!({"mate": outside})));
    assert!(
        unlinked.contains(
            "the mate is in another component: pick the shaft's spline in its occurrence"
        ),
        "{unlinked}"
    );
    doc.undo();
    let elsewhere = rejected(
        &mut doc,
        spline(
            &hub,
            &wall,
            json!({"mate": outside, "mate_link": {"source": "O2", "target": "O2"}}),
        ),
    );
    assert!(
        elsewhere.contains("the mate is not in the component its occurrence places"),
        "{elsewhere}"
    );
    doc.undo();
    ok(&doc, inside);

    // Deleting the shaft's spline alone is refused, naming the hub's;
    // with what depends on it, the hub's goes too.
    let hub_name = doc.feature(inside).unwrap().name.clone();
    match doc.delete_feature(outside, false) {
        Err(ModelError::Dependents { dependents, .. }) => {
            assert_eq!(dependents, vec![hub_name]);
        }
        other => panic!("expected the dependents, got {other:?}"),
    }
    let deleted = doc.delete_feature(outside, true).unwrap();
    assert_eq!(deleted, vec![outside, inside]);
}
