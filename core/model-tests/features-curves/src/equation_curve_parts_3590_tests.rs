// SPDX-License-Identifier: MIT
//! The near pass of a 3D Equation Curve (mitcad#3579) along the part of
//! the path a Pipe or a Sweep covers, and for a Sweep its profile's width
//! around the path (mitcad#3590), through the JSON api with the mock
//! kernel. Only passes inside the covered part count; a Sweep is checked
//! where every copy of its profile holds a circle about the path (the
//! perpendicular orientation, the path through the profile). Refused
//! before the geometry kernel is asked, with no names, ids or coordinates
//! in the text.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::FeatureUid;
use mitcad_model::notice::{FeatureError, NoticePlace, user_text_leaks};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn uid(name: &str) -> FeatureUid {
    name.parse().unwrap()
}

fn status(doc: &Document<MockKernel>, feature: &str) -> FeatureStatus {
    doc.status(uid(feature)).cloned().expect("recomputed")
}

fn failure(doc: &Document<MockKernel>, feature: &str) -> FeatureError {
    match status(doc, feature) {
        FeatureStatus::Failed(error) => error,
        other => panic!("expected a failure, got {other:?}"),
    }
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    command(doc, json!({"cmd": "add_feature", "def": def}))["uid"]
        .as_str()
        .expect("a uid")
        .to_owned()
}

/// The figure-eight of mitcad#3579 whose two passes over the origin lie
/// 1 mm apart (z = 0.5 at t = 0, z = -0.5 at t = π), so that it does not
/// cross itself, run from `start` over one whole turn: it ends where it
/// starts. From its lowest point (`-PI/2`) the passes lie a quarter and
/// three quarters along its length; from the origin (`0`) at its start
/// and halfway.
fn near_eight(start: &str) -> Value {
    json!({"type": "equation_curve", "x": "10*sin(2*t)", "y": "10*sin(t)",
           "z": "0.5*cos(t)", "start": start, "end": format!("{start}+2*PI")})
}

/// A partial extent: `fraction` on from the profile, `fraction2` back.
fn partial(fraction: f64, fraction2: Option<f64>) -> Value {
    match fraction2 {
        Some(back) => json!({"type": "partial", "fraction": fraction, "fraction2": back}),
        None => json!({"type": "partial", "fraction": fraction}),
    }
}

fn pipe(doc: &mut Document<MockKernel>, curve: &str, size: f64, extent: Option<Value>) -> String {
    let mut def = json!({"type": "pipe", "path": {"feature": curve}, "size": size,
                         "operation": "new_body"});
    if let Some(extent) = extent {
        def["extent"] = extent;
    }
    add(doc, def)
}

/// The kernel specs of a feature: none when it was refused before the
/// kernel was asked.
fn asked(doc: &Document<MockKernel>, kind: &str, feature: &str) -> usize {
    let lead = format!("{kind} {feature} ");
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .filter(|s| s.starts_with(&lead))
        .count()
}

/// The text says what is wrong in words, without what a person does not
/// see.
fn in_words(error: &FeatureError) {
    assert!(
        user_text_leaks(&error.message).is_none(),
        "{:?} names what a person does not see",
        error.message
    );
    assert!(!error.message.contains("EquationCurve"), "{error:?}");
    assert!(!error.message.contains('('), "{error:?}");
}

/// The places are the two passes over the origin, 1 mm apart.
fn painted_at_the_passes(error: &FeatureError) {
    let mut zs: Vec<f64> = error
        .places
        .iter()
        .map(|place| match place {
            NoticePlace::Point { at } => {
                assert!(at[0].abs() <= 0.05 && at[1].abs() <= 0.05, "{at:?}");
                at[2]
            }
            other => panic!("points expected: {other:?}"),
        })
        .collect();
    zs.sort_by(f64::total_cmp);
    assert_eq!(zs.len(), 2, "{error:?}");
    assert!((zs[0] + 0.5).abs() <= 0.05, "{zs:?}");
    assert!((zs[1] - 0.5).abs() <= 0.05, "{zs:?}");
}

/// A Pipe refused as a path that comes about 1 mm close to itself under
/// a 2 mm section.
fn pipe_refused_as_near(error: &FeatureError) {
    assert!(
        error.message.contains("the path comes within ")
            && error.message.contains(" mm of itself, closer than")
            && error
                .message
                .contains("closer than the pipe's section of 2 mm is wide"),
        "{error:?}"
    );
    in_words(error);
    painted_at_the_passes(error);
}

/// Made, the kernel asked: no near pass refused it.
fn made(doc: &Document<MockKernel>, kind: &str, feature: &str) {
    assert_eq!(status(doc, feature), FeatureStatus::Ok, "{kind} {feature}");
    assert!(asked(doc, kind, feature) >= 1, "the kernel was not asked");
}

#[test]
fn a_pipe_along_part_of_the_path_counts_only_the_passes_in_that_part() {
    let mut doc = Document::new(MockKernel::default());
    // The section at the lowest point: the passes a quarter and three
    // quarters along.
    let curve = add(&mut doc, near_eight("-PI/2"));
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    // Half of it holds one pass only: the pipe is made.
    let half = pipe(&mut doc, &curve, 2.0, Some(partial(0.5, None)));
    made(&doc, "pipe", &half);
    // Nine tenths of it hold both: refused, the kernel not asked.
    let most = pipe(&mut doc, &curve, 2.0, Some(partial(0.9, None)));
    pipe_refused_as_near(&failure(&doc, &most));
    assert_eq!(asked(&doc, "pipe", &most), 0, "the kernel was asked");
    // Back across the start: six tenths on and three back hold both,
    // three on and two back one only.
    let both_ways = pipe(&mut doc, &curve, 2.0, Some(partial(0.6, Some(0.3))));
    pipe_refused_as_near(&failure(&doc, &both_ways));
    assert_eq!(asked(&doc, "pipe", &both_ways), 0, "the kernel was asked");
    let short = pipe(&mut doc, &curve, 2.0, Some(partial(0.3, Some(0.2))));
    made(&doc, "pipe", &short);
    // A section that fits between the passes, along nine tenths.
    let thin = pipe(&mut doc, &curve, 0.5, Some(partial(0.9, None)));
    made(&doc, "pipe", &thin);
    // Lengthening the half to nine tenths refuses it.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": half, "def": {"type": "pipe",
               "path": {"feature": curve}, "size": 2, "extent": partial(0.9, None),
               "operation": "new_body"}}),
    );
    pipe_refused_as_near(&failure(&doc, &half));
}

/// A circle of `diameter` on the YZ plane about the point (0, 10, 0),
/// where the figure-eight from the origin passes a quarter along its
/// length, nearly square to the plane; its region.
fn profile_at_the_top(doc: &mut Document<MockKernel>, diameter: f64) -> (String, String) {
    let sketch = command(doc, json!({"cmd": "sketch.create", "plane": "yz"}))["uid"]
        .as_str()
        .expect("a sketch")
        .to_owned();
    // The YZ plane's sketch y runs along the model's Y.
    let circle = command(
        doc,
        json!({"cmd": "sketch.add_circle", "sketch": sketch, "center": [0, 10],
               "diameter": diameter}),
    );
    let region = circle["region"].as_str().expect("a region").to_owned();
    (sketch, region)
}

fn sweep(
    doc: &mut Document<MockKernel>,
    (sketch, region): &(String, String),
    curve: &str,
    more: Value,
) -> String {
    let mut def = json!({"type": "sweep", "profiles": [{"sketch": sketch, "region": region}],
                         "path": {"feature": curve}, "operation": "new_body"});
    for (key, value) in more.as_object().expect("an object") {
        def[key] = value.clone();
    }
    add(doc, def)
}

/// A Sweep refused as a path that comes about 1 mm close to itself,
/// closer than its profile of about 2 mm is wide around it.
fn sweep_refused_as_near(error: &FeatureError) {
    assert!(
        error.message.contains("the path comes within ")
            && error.message.contains(" mm of itself, closer than")
            && error.message.contains("mm width around the path")
            && error
                .message
                .contains("the sweep would pass through itself"),
        "{error:?}"
    );
    in_words(error);
    painted_at_the_passes(error);
}

#[test]
fn a_sweep_whose_profile_is_wider_around_the_path_than_the_gap_is_refused() {
    let mut doc = Document::new(MockKernel::default());
    let wide = profile_at_the_top(&mut doc, 2.0);
    let narrow = profile_at_the_top(&mut doc, 0.8);
    // From the origin: the passes at the start and halfway, the profile a
    // quarter along.
    let curve = add(&mut doc, near_eight("0"));
    // Along the whole path: the 2 mm circle around it reaches across the
    // 1 mm gap.
    let whole = sweep(&mut doc, &wide, &curve, json!({}));
    sweep_refused_as_near(&failure(&doc, &whole));
    assert_eq!(asked(&doc, "sweep", &whole), 0, "the kernel was asked");
    // The 0.8 mm circle fits between the passes.
    let fits = sweep(&mut doc, &narrow, &curve, json!({}));
    made(&doc, "sweep", &fits);
    // Half the path on from the profile holds the pass halfway, not the
    // one at the start: made.
    let half = sweep(
        &mut doc,
        &wide,
        &curve,
        json!({"extent": partial(0.5, None)}),
    );
    made(&doc, "sweep", &half);
    // Three tenths back as well run across the start: refused.
    let both_ways = sweep(
        &mut doc,
        &wide,
        &curve,
        json!({"extent": partial(0.5, Some(0.3))}),
    );
    sweep_refused_as_near(&failure(&doc, &both_ways));
    assert_eq!(asked(&doc, "sweep", &both_ways), 0, "the kernel was asked");
    // A parallel sweep keeps the profile's direction, not a circle square
    // to the path: not checked, the kernel is asked.
    let parallel = sweep(&mut doc, &wide, &curve, json!({"orientation": "parallel"}));
    assert!(
        asked(&doc, "sweep", &parallel) >= 1,
        "the kernel was not asked"
    );
    assert!(
        !matches!(status(&doc, &parallel), FeatureStatus::Failed(ref e) if e.message.contains("comes within")),
        "{:?}",
        status(&doc, &parallel)
    );
}
