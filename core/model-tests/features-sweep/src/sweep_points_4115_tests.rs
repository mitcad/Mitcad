// SPDX-License-Identifier: MIT
//! Points as a sweep's profiles (mitcad#4115, MitCad Cloud report #1479) in
//! documents with the mock kernel: a 10 mm circle at the middle of a
//! 100 mm arc with the arc's end points as profiles reaches the kernel with
//! a tip at each end of the path as it runs (also flipped), the whole path
//! swept on a point's side whatever the distances say, and the preview's
//! `sweep_path` tells the panel which ends have one; a point in the arc's
//! middle is refused in words ("a point can only be a profile at an end of
//! the path"), and so are only points, a point twice, a point at the end
//! where the profile lies, a taper or end scale, a guide rail and a surface
//! sweep; the points are saved as `profile_points`. The loft of the
//! reproduction (the arc's start point, the circle and its end point along
//! the arc as the centre line) reaches the kernel as such. The geometry
//! (one valid solid with its tips on the arc's ends within 0.01 mm) is
//! checked in `geometry.sweep_point_tips`, the reporter's design in
//! `cli.sweep_point_tips_reported`.

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn added(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid
}

/// What becomes of the feature: its error when it is refused as it is
/// added or fails to build, else "ok".
fn outcome(doc: &mut Document<MockKernel>, value: Value) -> String {
    match doc.add_feature(&def(value), None) {
        Err(e) => e.to_string(),
        Ok(added) => match status(doc, added.uid) {
            FeatureStatus::Failed(message) => message.agent_text().to_owned(),
            _ => "ok".to_owned(),
        },
    }
}

/// A feature's definition as saved, its values by their parameters' names.
fn saved_def(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let params = doc.parameters();
    let def = doc
        .feature(uid)
        .unwrap()
        .def
        .map_params(&mut |_, id| Ok::<_, ()>(params.name(*id)))
        .unwrap();
    serde_json::to_value(&def).unwrap()
}

fn last_spec(doc: &Document<MockKernel>, prefix: &str) -> String {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|spec| spec.starts_with(prefix))
        .cloned()
        .unwrap_or_default()
}

/// The three numbers after `label` in a spec line.
fn point_after(spec: &str, label: &str) -> Option<[f64; 3]> {
    let rest = &spec[spec.find(label)? + label.len()..];
    let mut numbers = rest.split_whitespace().map(|n| n.parse::<f64>().ok());
    Some([numbers.next()??, numbers.next()??, numbers.next()??])
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() <= 1e-9)
}

/// The radius of a quarter circle 100 mm long.
const RADIUS: f64 = 200.0 / std::f64::consts::PI;

/// Sketch1 (F1, XY) with a quarter circle about (0, -R) from 45 to 135
/// degrees through the origin, 100 mm long, and a line from the origin
/// along -X; Sketch2 (F2, YZ) with a 10 mm circle about the origin (region
/// `r{c1}`), square to the arc at its middle and to the line at its start.
/// The arc's and the line's ids, the arc's start and end points (as it
/// runs, counter-clockwise) with where they are.
struct Setup {
    doc: Document<MockKernel>,
    arc: String,
    line: String,
    start: (String, [f64; 3]),
    end: (String, [f64; 3]),
}

fn setup() -> Setup {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let a = RADIUS * std::f64::consts::FRAC_1_SQRT_2;
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "three_point",
               "start": [a, a - RADIUS], "through": [0, 0], "end": [-a, a - RADIUS]}),
    );
    let arc = made["made"][0].as_str().unwrap().to_owned();
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [-50, 0]}),
    );
    let line = made["made"][0].as_str().unwrap().to_owned();
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "yz"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F2", "center": [0, 0], "diameter": 10}),
    );
    let sketch: Value = serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap();
    let entities = sketch["entities"].as_array().unwrap();
    let entity = |id: &str| {
        entities
            .iter()
            .find(|e| e["id"] == id)
            .unwrap_or_else(|| panic!("no {id} in {sketch}"))
            .clone()
    };
    let point = |id: &str| {
        let at = &entity(id)["at"];
        (
            id.to_owned(),
            [at[0].as_f64().unwrap(), at[1].as_f64().unwrap(), 0.0],
        )
    };
    let curve = entity(&arc);
    let start = point(curve["start"].as_str().unwrap());
    let end = point(curve["end"].as_str().unwrap());
    // Counter-clockwise from the right-hand end.
    assert!(start.1[0] > 0.0 && end.1[0] < 0.0, "{curve}");
    Setup {
        doc,
        arc,
        line,
        start,
        end,
    }
}

fn point_ref(id: &str) -> Value {
    json!({"sketch": "F1", "point": id})
}

/// A sweep of the circle along `path` (a curve of Sketch1) with `points`
/// as profiles (none: no `profile_points`), `extra` fields added.
fn sweep_along(path: &str, points: Vec<Value>, extra: Value) -> Value {
    let mut value = json!({"type": "sweep", "profiles": [{"sketch": "F2", "region": "r{c1}"}],
        "path": {"sketch": "F1", "curves": [path]}, "operation": "new_body"});
    if !points.is_empty() {
        value["profile_points"] = Value::Array(points);
    }
    for (key, item) in extra.as_object().unwrap() {
        value[key] = item.clone();
    }
    value
}

fn sweep(s: &Setup, points: &[&str], extra: Value) -> Value {
    sweep_along(&s.arc, points.iter().map(|p| point_ref(p)).collect(), extra)
}

#[test]
fn points_at_the_ends_of_the_path_reach_the_kernel_as_tips() {
    let mut s = setup();
    let (start, end) = (s.start.clone(), s.end.clone());
    // The distances are not used on a point's side: the whole path.
    let both = sweep(
        &s,
        &[&start.0, &end.0],
        json!({"extent": {"type": "partial", "fraction": 0.3, "fraction2": 0.4}}),
    );
    let uid = added(&mut s.doc, both);
    assert_eq!(status(&s.doc, uid), FeatureStatus::Ok);
    let spec = last_spec(&s.doc, "sweep ");
    assert!(spec.contains(" extents 1 1 Perpendicular"), "{spec}");
    let tip = |label| point_after(&spec, label).unwrap_or_else(|| panic!("no {label} in {spec}"));
    assert!(near(tip(" start tip "), start.1), "{spec}");
    assert!(near(tip(" end tip "), end.1), "{spec}");

    // Flipped, the path runs from the arc's end: its points change ends;
    // a twist is kept.
    let flipped = sweep(
        &s,
        &[&start.0, &end.0],
        json!({"flip": true, "twist_angle": "90 deg"}),
    );
    s.doc.edit_feature(uid, &def(flipped)).unwrap();
    assert_eq!(status(&s.doc, uid), FeatureStatus::Ok);
    let spec = last_spec(&s.doc, "sweep ");
    assert!(spec.contains(" twist 1.5707963267948966 "), "{spec}");
    let tip = |label| point_after(&spec, label).unwrap_or_else(|| panic!("no {label} in {spec}"));
    assert!(near(tip(" start tip "), end.1), "{spec}");
    assert!(near(tip(" end tip "), start.1), "{spec}");

    // One point: only its side is the whole path; the other keeps its
    // distance.
    let one = sweep(
        &s,
        &[&end.0],
        json!({"extent": {"type": "partial", "fraction": 0.3, "fraction2": 0.4}}),
    );
    s.doc.edit_feature(uid, &def(one)).unwrap();
    assert_eq!(status(&s.doc, uid), FeatureStatus::Ok);
    let spec = last_spec(&s.doc, "sweep ");
    assert!(spec.contains(" extents 1 0.4 "), "{spec}");
    assert!(!spec.contains(" start tip "), "{spec}");
    assert!(spec.contains(" end tip "), "{spec}");

    // Saved as `profile_points`, the points as picked.
    let saved = saved_def(&s.doc, uid);
    assert_eq!(
        saved["profile_points"],
        json!([point_ref(&end.0)]),
        "{saved}"
    );
}

#[test]
fn the_preview_tells_which_ends_have_a_point() {
    let mut s = setup();
    let preview = |doc: &mut Document<MockKernel>, value: Value| -> Value {
        let command = json!({"cmd": "add_feature", "def": value});
        let report: Value =
            serde_json::from_str(&doc.preview(&command.to_string()).unwrap()).unwrap();
        report["sweep_path"].clone()
    };
    let (start, end) = (s.start.0.clone(), s.end.0.clone());
    let both = sweep(&s, &[&start, &end], json!({}));
    assert_eq!(
        preview(&mut s.doc, both),
        json!({"closed": false, "profile_at": "inside", "start_tip": true, "end_tip": true})
    );
    let end_only = sweep(&s, &[&end], json!({}));
    assert_eq!(
        preview(&mut s.doc, end_only),
        json!({"closed": false, "profile_at": "inside", "end_tip": true})
    );
    // Without points as before, and nothing written.
    let none = sweep(&s, &[], json!({}));
    assert_eq!(
        preview(&mut s.doc, none.clone()),
        json!({"closed": false, "profile_at": "inside"})
    );
    let uid = added(&mut s.doc, none);
    let saved = saved_def(&s.doc, uid);
    assert!(saved.get("profile_points").is_none(), "{saved}");
}

#[test]
fn points_elsewhere_and_unfit_options_are_refused_in_words() {
    let mut s = setup();
    let (start, end) = (s.start.0.clone(), s.end.0.clone());
    // The arc's middle, the origin, as a fixed point.
    let middle = json!({"point": [0.0, 0.0, 0.0]});
    let at_an_end = "a point can only be a profile at an end of the path";
    let cases = [
        (
            sweep_along(&s.arc, vec![middle.clone()], json!({})),
            at_an_end,
        ),
        (
            sweep_along(&s.arc, vec![point_ref(&start), middle.clone()], json!({})),
            at_an_end,
        ),
        (
            sweep(&s, &[&start, &start], json!({})),
            "a point is selected twice as a profile",
        ),
        (
            sweep(&s, &[&start], json!({"taper_angle": "5 deg"})),
            "a sweep to a point takes no taper or end scale: the point sizes the profile",
        ),
        (
            sweep(&s, &[&end], json!({"end_scale": 2})),
            "a sweep to a point takes no taper or end scale: the point sizes the profile",
        ),
        (
            sweep(
                &s,
                &[&end],
                json!({"guide_rail": {"sketch": "F1", "curves": [s.line]}}),
            ),
            "a sweep to a point takes no guide rail or guide surfaces",
        ),
        (
            sweep(&s, &[&end], json!({"surface": true})),
            "a surface sweep takes no points as profiles",
        ),
        // The line starts at the profile: its start is the profile's end.
        (
            sweep_along(&s.line, vec![middle.clone()], json!({})),
            "a point can only be a profile at the end of the path away from the profile",
        ),
    ];
    for (value, expected) in cases {
        let found = outcome(&mut s.doc, value.clone());
        assert!(found.contains(expected), "{value}: {found}");
    }
    // Only points: no sweep.
    let mut only = sweep(&s, &[&start, &end], json!({}));
    only.as_object_mut().unwrap().remove("profiles");
    let found = outcome(&mut s.doc, only);
    assert!(
        found.contains("a point can only be a profile beside a profile that is not a point"),
        "{found}"
    );
    // The line's far end takes a point: the circle narrows to it.
    let tipped = sweep_along(
        &s.line,
        vec![json!({"point": [-50.0, 0.0, 0.0]})],
        json!({}),
    );
    assert_eq!(outcome(&mut s.doc, tipped), "ok");
    let spec = last_spec(&s.doc, "sweep ");
    assert!(spec.contains(" end tip -50 0 0"), "{spec}");
}

#[test]
fn the_reproduction_loft_reaches_the_kernel_along_its_centre_line() {
    let mut s = setup();
    let (start, end) = (s.start.0.clone(), s.end.0.clone());
    let uid = added(
        &mut s.doc,
        json!({"type": "loft", "sections": [
                {"type": "point", "point": point_ref(&start)},
                {"type": "profile", "sketch": "F2", "region": "r{c1}"},
                {"type": "point", "point": point_ref(&end)}],
               "centerline": {"sketch": "F1", "curves": [s.arc]},
               "operation": "new_body"}),
    );
    assert_eq!(status(&s.doc, uid), FeatureStatus::Ok);
    let spec = last_spec(&s.doc, "loft ");
    assert!(spec.contains("; region r{c1}; point "), "{spec}");
    assert!(spec.contains(&format!("centerline {}", s.arc)), "{spec}");
}
