// SPDX-License-Identifier: MIT
//! The mounts of one operation (mitcad#7328), with the mock kernel: what
//! the timeline shows as one cell, and one mount taken out of it.
//!
//! - `build_mounts` gives each mount its operation and its kind: a Count
//!   set (`repeat`), a pattern's and a mirror's copies (`pattern`), what one
//!   panel mounted one after the other (`series`), the same after the design
//!   is saved and opened; a design without the series (one of before) shows
//!   its Count sets and patterns and its other mounts alone;
//! - a mount taken out of the middle, of the start, of the end, of a set of
//!   two, of a pattern and of a series: every place, joint, hole and screw
//!   stays, the others stay joined, one undo step;
//! - the count changed after one was taken out;
//! - dissolved and removed one by one and all, with undo and redo;
//! - the holes of a whole operation brought along.
//!
//! The bracket is a plate 40 x 40 x 4 on XY lying on its underside, the
//! face frame `base` there, as in the Mount Component tests of mitcad#4345.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model_tests_support::test_library::*;

/// A bracket with four hole frames of 5.5 mm (M5's clearance) 24 apart;
/// the active component again after.
pub(super) fn bracket(doc: &mut Document<MockKernel>) -> ComponentUid {
    let parent = doc.active_component();
    command(doc, json!({"cmd": "create_component", "name": "Bracket"})).unwrap();
    let made = doc.active_component();
    doc.add_feature(
        &def(json!({"type": "box", "plane": "xy", "corner": [-20, -20],
                    "length": 40, "width": 40, "height": 4, "operation": "new_body"})),
        None,
    )
    .unwrap();
    doc.add_feature(
        &def(json!({"type": "joint_origin",
                    "geometry": {"origin": [0, 0, 0], "normal": [0, 0, -1], "x_axis": [1, 0, 0]},
                    "mount": {"name": "base", "kind": "face"}})),
        Some("mount:base"),
    )
    .unwrap();
    for (k, (x, y)) in [(-12.0, -12.0), (12.0, -12.0), (12.0, 12.0), (-12.0, 12.0)]
        .iter()
        .enumerate()
    {
        let hole = format!("hole_{}", k + 1);
        doc.add_feature(
            &def(json!({"type": "joint_origin",
                        "geometry": {"origin": [x, y, 0], "normal": [0, 0, -1],
                                     "x_axis": [1, 0, 0]},
                        "mount": {"name": hole, "kind": "hole", "diameter": 5.5}})),
            Some(&format!("mount:{hole}")),
        )
        .unwrap();
    }
    command(
        doc,
        json!({"cmd": "activate_component", "component": parent.to_string()}),
    )
    .unwrap();
    doc.recompute();
    made
}

/// `build_mount` of the bracket `offset` from end A of the profile's x+
/// side, drilled through, with `more` fields over it.
pub(super) fn mount_fields(profile: &Value, made: ComponentUid, offset: f64, more: Value) -> Value {
    let mut fields = json!({"cmd": "build_mount", "component": made.to_string(),
        "at": {"occurrence": profile["occurrence"], "point": [20.0, 0.0, 500.0],
               "offset": offset, "from": "a"},
        "hole": {"kind": "drill", "depth": "through"}});
    if let (Some(into), Some(over)) = (fields.as_object_mut(), more.as_object()) {
        for (key, value) in over {
            into.insert(key.clone(), value.clone());
        }
    }
    fields
}

/// The screw every hole gets.
fn screws() -> Value {
    json!({"screw_part": {"library": "test-fasteners", "url": URL, "rev": "v1.0.0",
                          "component": "screw6-seat"},
           "length": 16})
}

pub(super) fn texts(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// The mounts `build_mounts` lists.
pub(super) fn mounts(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "build_mounts"}))["mounts"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// The mount of `component`.
pub(super) fn mount(doc: &Document<MockKernel>, component: &str) -> Value {
    mounts(doc)
        .into_iter()
        .find(|m| m["component"] == json!(component))
        .unwrap_or_else(|| panic!("{component} is not listed"))
}

/// The timeline's cells of the mounts: the kind of each and its mounts, a
/// mount alone with no kind, in the order of their first mounts.
pub(super) fn cells(doc: &Document<MockKernel>) -> Vec<(String, Vec<String>)> {
    let mut keys: Vec<String> = Vec::new();
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for m in mounts(doc) {
        let component = m["component"].as_str().unwrap().to_owned();
        let key = m["operation"]
            .as_str()
            .map_or_else(|| component.clone(), str::to_owned);
        let kind = m["operation_kind"].as_str().unwrap_or_default().to_owned();
        if let Some(k) = keys.iter().position(|k| *k == key) {
            assert_eq!(out[k].0, kind, "one kind: {m}");
            out[k].1.push(component);
        } else {
            keys.push(key);
            out.push((kind, vec![component]));
        }
    }
    out
}

pub(super) fn cell(kind: &str, mounts: &[String]) -> (String, Vec<String>) {
    (kind.to_owned(), mounts.to_vec())
}

/// The mounts whose set's spacing breaks without them.
fn breaking(doc: &Document<MockKernel>) -> Vec<String> {
    mounts(doc)
        .iter()
        .filter(|m| m["breaks_spacing"] == json!(true))
        .map(|m| m["component"].as_str().unwrap().to_owned())
        .collect()
}

/// Where the occurrences of `component` stand in the design.
fn placed(doc: &Document<MockKernel>, component: &str) -> Vec<Value> {
    fn walk(level: &Value, component: &str, out: &mut Vec<Value>) {
        for occurrence in level.as_array().into_iter().flatten() {
            if occurrence["component"] == json!(component) {
                out.push(occurrence["world"].clone());
            }
            walk(&occurrence["children"], component, out);
        }
    }
    let mut out = Vec::new();
    walk(
        &query(doc, json!({"query": "components"}))["occurrences"],
        component,
        &mut out,
    );
    out
}

/// What the mounts of `components` made and where it is: their places,
/// joints, points with their coordinates, holes and screws with their
/// places. The timeline's features and their definitions besides.
fn made(doc: &Document<MockKernel>, components: &[String]) -> Value {
    let each: Vec<Value> = components
        .iter()
        .map(|c| {
            let m = mount(doc, c);
            let points: Vec<Value> = texts(&m["features"])
                .iter()
                .filter_map(|f| match doc.datum(f.parse::<FeatureUid>().unwrap()) {
                    Some(mitcad_model::datum::Datum::Point(p)) => Some(json!(p.point)),
                    _ => None,
                })
                .collect();
            assert_eq!(points.len(), 4, "{m}");
            let screws: Vec<Value> = m["hardware"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|h| json!(placed(doc, h["component"].as_str().unwrap())))
                .collect();
            json!({"at": placed(doc, c), "joint": m["joint"], "adds": m["adds"],
                   "hardware": m["hardware"], "points": points, "screws": screws})
        })
        .collect();
    json!({"mounts": each, "timeline": features(doc)})
}

/// The timeline's features with their definitions.
pub(super) fn features(doc: &Document<MockKernel>) -> Vec<Value> {
    doc.state()
        .features
        .iter()
        .map(|f| {
            let uid = f.uid.to_string();
            let def = query(doc, json!({"query": "feature", "uid": uid}))["def"].clone();
            json!([uid, def])
        })
        .collect()
}

/// How far along the profile a mount is, by its `at.offset`.
fn offset(doc: &Document<MockKernel>, component: &str) -> f64 {
    mount(doc, component)["mount"]["at"]["offset"]
        .as_f64()
        .unwrap()
}

/// How high the lowest point of a mount is (the profile stands on z = 0).
fn height(doc: &Document<MockKernel>, component: &str) -> f64 {
    texts(&mount(doc, component)["features"])
        .iter()
        .filter_map(|f| match doc.datum(f.parse::<FeatureUid>().unwrap()) {
            Some(mitcad_model::datum::Datum::Point(p)) => Some(p.point[2]),
            _ => None,
        })
        .fold(f64::INFINITY, f64::min)
}

/// A standing p40 profile with a Count set of `count` brackets, the first
/// 100 from end A, 100 apart, `more` fields over it; the set's mounts.
pub(super) fn count_set(count: u32, more: Value) -> (Document<MockKernel>, Value, Vec<String>) {
    let mut doc = design();
    let profile = first(&mut doc, "p40", [0.0, 0.0, 0.0], 1000.0);
    all_ok(&doc);
    let made = bracket(&mut doc);
    let mut fields = mount_fields(&profile, made, 100.0, more);
    fields["repeat"] = json!({"count": count, "distance": 100});
    let answer = command(&mut doc, fields).unwrap();
    all_ok(&doc);
    let copies = texts(&answer["copies"]);
    assert_eq!(copies.len(), count as usize, "{answer}");
    (doc, profile, copies)
}

/// A bracket and two copies of it at 100, 300 and 600, as one panel mounts
/// them with Shift+click on Mount.
fn series() -> (Document<MockKernel>, Value, Vec<String>) {
    let mut doc = design();
    let profile = first(&mut doc, "p40", [0.0, 0.0, 0.0], 1000.0);
    all_ok(&doc);
    let made = bracket(&mut doc);
    command(&mut doc, mount_fields(&profile, made, 100.0, json!({}))).unwrap();
    let mut mounts = vec![made.to_string()];
    for offset in [300.0, 600.0] {
        let mut fields = mount_fields(&profile, made, offset, json!({}));
        fields["copy"] = json!(true);
        fields["series"] = json!(mounts.last().unwrap());
        let depth = doc.undo_depth();
        let answer = command(&mut doc, fields).unwrap();
        assert_eq!(doc.undo_depth(), depth + 1, "one undo step: {answer}");
        mounts.push(answer["component"].as_str().unwrap().to_owned());
    }
    all_ok(&doc);
    (doc, profile, mounts)
}

/// The bracket mounted once and patterned; the mounts, the original first.
fn patterned(mut pattern: Value) -> (Document<MockKernel>, Vec<String>) {
    let mut doc = design();
    let profile = first(&mut doc, "p40", [0.0, 0.0, 0.0], 1000.0);
    all_ok(&doc);
    let one = bracket(&mut doc);
    command(&mut doc, mount_fields(&profile, one, 100.0, json!({}))).unwrap();
    let occurrence = doc.assembly().occurrences_of(one).next().unwrap().uid;
    pattern["objects"] = json!({"type": "components", "occurrences": [occurrence]});
    let answer = command(
        &mut doc,
        json!({"cmd": "build_mount_edit", "component": one.to_string(), "pattern": pattern}),
    )
    .unwrap();
    all_ok(&doc);
    (doc, texts(&answer["copies"]))
}

/// The mounts of a Circular Pattern about the profile's axis.
fn circular() -> (Document<MockKernel>, Vec<String>) {
    patterned(
        json!({"type": "circular_pattern", "axis": "z", "quantity": 4,
                     "angle": std::f64::consts::TAU}),
    )
}

/// The design saved and opened.
pub(super) fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.set_link_resolver(Some(TestLibrary::new()));
    opened.recompute();
    all_ok(&opened);
    opened
}

fn take_out(doc: &mut Document<MockKernel>, component: &str) -> Value {
    command(
        doc,
        json!({"cmd": "build_mount_take_out", "component": component}),
    )
    .unwrap()
}

pub(super) fn step(doc: &mut Document<MockKernel>, cmd: &str) {
    command(doc, json!({"cmd": cmd})).unwrap();
    all_ok(doc);
}

/// `component` taken out of its set as one undo step that moves and makes
/// nothing, the cells `after` then, also after undo and redo and after the
/// design is saved and opened.
fn assert_taken_out(
    doc: &mut Document<MockKernel>,
    component: &str,
    after: &[(String, Vec<String>)],
) {
    let all: Vec<String> = mounts(doc)
        .iter()
        .map(|m| m["component"].as_str().unwrap().to_owned())
        .collect();
    let before = cells(doc);
    let was = made(doc, &all);
    let depth = doc.undo_depth();
    let answer = take_out(doc, component);
    all_ok(doc);
    assert_eq!(doc.undo_depth(), depth + 1, "one undo step");
    assert!(mount(doc, component)["operation"].is_null(), "{answer}");
    assert_eq!(cells(doc), after, "{answer}");
    assert_eq!(made(doc, &all), was, "nothing moved or made");
    let rest = texts(&answer["rest"]);
    assert!(!rest.contains(&component.to_owned()), "{answer}");
    assert_eq!(
        mount(doc, &rest[0])["operation_kind"],
        answer["rest_kind"],
        "{answer}"
    );
    assert_eq!(cells(&reopened(doc)), after, "saved and opened");
    step(doc, "undo");
    assert_eq!(cells(doc), before, "undone");
    assert_eq!(made(doc, &all), was);
    step(doc, "redo");
    assert_eq!(cells(doc), after, "redone");
    assert_eq!(made(doc, &all), was);
}

#[test]
fn a_count_set_is_one_operation_also_when_saved_and_opened() {
    let (doc, _, five) = count_set(5, json!({}));
    assert_eq!(cells(&doc), vec![cell("repeat", &five)]);
    assert_eq!(mount(&doc, &five[3])["operation"], json!(five[0]));
    // Without its first or last mount the spacing stays even.
    assert_eq!(breaking(&doc), five[1..4].to_vec());
    assert_eq!(cells(&reopened(&doc)), vec![cell("repeat", &five)]);
}

#[test]
fn a_patterns_and_a_mirrors_copies_are_one_operation_with_their_mount() {
    let (doc, four) = circular();
    assert_eq!(four.len(), 4);
    assert_eq!(cells(&doc), vec![cell("pattern", &four)]);
    assert!(breaking(&doc).is_empty(), "no spacing to break");
    assert_eq!(cells(&reopened(&doc)), vec![cell("pattern", &four)]);

    let (doc, two) = patterned(json!({"type": "mirror", "plane": "yz"}));
    assert_eq!(two.len(), 2);
    assert_eq!(cells(&doc), vec![cell("pattern", &two)]);
    assert_eq!(cells(&reopened(&doc)), vec![cell("pattern", &two)]);
}

#[test]
fn what_one_panel_mounts_one_after_the_other_is_one_operation() {
    let (mut doc, profile, three) = series();
    assert_eq!(cells(&doc), vec![cell("series", &three)]);
    assert!(breaking(&doc).is_empty());
    assert_eq!(cells(&reopened(&doc)), vec![cell("series", &three)]);
    // Each is edited alone and stays in the series.
    command(
        &mut doc,
        json!({"cmd": "build_mount_edit", "component": three[1], "at": {"offset": 350.0}}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(offset(&doc, &three[0]), 100.0);
    assert_eq!(offset(&doc, &three[1]), 350.0);
    assert_eq!(offset(&doc, &three[2]), 600.0);
    assert_eq!(cells(&doc), vec![cell("series", &three)]);
    // One undo takes the last mount back whole.
    step(&mut doc, "undo");
    step(&mut doc, "undo");
    assert_eq!(cells(&doc), vec![cell("series", &three[..2])]);

    // A mount of another panel is a cell of its own, and a mount joins only
    // a mounted component, in words.
    let mut fields = mount_fields(&profile, three[0].parse().unwrap(), 800.0, json!({}));
    fields["copy"] = json!(true);
    let alone = command(&mut doc, fields.clone()).unwrap();
    let alone = alone["component"].as_str().unwrap().to_owned();
    assert_eq!(
        cells(&doc),
        vec![cell("series", &three[..2]), cell("", &[alone])]
    );
    fields["series"] = profile["component"].clone();
    let count = mounts(&doc).len();
    let err = command(&mut doc, fields).unwrap_err();
    assert!(
        err.contains("is no mounted component: a mount joins the series of a mounted one"),
        "{err}"
    );
    assert_eq!(mounts(&doc).len(), count, "nothing mounted");
}

#[test]
fn a_count_set_mounted_in_a_series_is_in_it_whole() {
    // The panel mounts the copy and then gives it its count.
    let (mut doc, _, three) = series();
    let answer = command(
        &mut doc,
        json!({"cmd": "build_mount_edit", "component": three[2],
               "repeat": {"count": 2, "distance": 100}}),
    )
    .unwrap();
    all_ok(&doc);
    let set = texts(&answer["copies"]);
    assert_eq!(set.len(), 2, "{answer}");
    let four: Vec<String> = three[..2].iter().chain(&set).cloned().collect();
    assert_eq!(cells(&doc), vec![cell("series", &four)]);
    // The Count set is still edited as one set, and stays in the series.
    let answer = command(
        &mut doc,
        json!({"cmd": "build_mount_edit", "component": four[2], "repeat": {"count": 3}}),
    )
    .unwrap();
    all_ok(&doc);
    let set = texts(&answer["copies"]);
    assert_eq!(set.len(), 3, "{answer}");
    let five: Vec<String> = four[..2].iter().chain(&set).cloned().collect();
    assert_eq!(cells(&doc), vec![cell("series", &five)]);
    assert_eq!(breaking(&doc), vec![set[1].clone()]);
}

#[test]
fn a_design_of_before_shows_its_sets_as_cells_and_its_other_mounts_alone() {
    // The Count set's record is written as it was before: no series.
    let (doc, _, three) = count_set(3, json!({}));
    let text = doc.to_json();
    assert!(!text.contains("\"series\""), "the set alone says it");
    assert_eq!(cells(&reopened(&doc)), vec![cell("repeat", &three)]);

    // Mounts of one panel without the series it now writes.
    let mut doc = design();
    let profile = first(&mut doc, "p40", [0.0, 0.0, 0.0], 1000.0);
    let made = bracket(&mut doc);
    command(&mut doc, mount_fields(&profile, made, 100.0, json!({}))).unwrap();
    let mut fields = mount_fields(&profile, made, 300.0, json!({}));
    fields["copy"] = json!(true);
    let copy = command(&mut doc, fields).unwrap()["component"]
        .as_str()
        .unwrap()
        .to_owned();
    all_ok(&doc);
    assert_eq!(
        cells(&reopened(&doc)),
        vec![cell("", &[made.to_string()]), cell("", &[copy])]
    );
}

#[test]
fn a_mount_taken_out_of_the_middle_leaves_a_series_at_its_places() {
    let (mut doc, _, five) = count_set(5, json!({"hardware": screws()}));
    let rest: Vec<String> = [0, 1, 3, 4].map(|k| five[k].clone()).to_vec();
    let after = vec![cell("series", &rest), cell("", &five[2..3])];
    // `build_mounts` lists the mounts in the order they were made.
    assert_taken_out(&mut doc, &five[2], &after);
    assert_eq!(
        doc.undo_label(),
        Some(
            format!(
                "Take {} out of 5 mounts",
                doc.assembly().name(five[2].parse().unwrap())
            )
            .as_str()
        )
    );
    // Each is edited alone, by its own place.
    for (k, component) in five.iter().enumerate() {
        assert_eq!(offset(&doc, component), 100.0 * (k as f64 + 1.0));
        assert!(mount(&doc, component)["mount"]["repeat"].is_null());
    }
    let others = made(&doc, &rest)["mounts"].clone();
    command(
        &mut doc,
        json!({"cmd": "build_mount_edit", "component": five[2], "at": {"offset": 340.0}}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(made(&doc, &rest)["mounts"], others, "the others stay");
}

#[test]
fn the_first_mount_taken_out_makes_the_next_one_the_lead() {
    let (mut doc, _, five) = count_set(5, json!({"hardware": screws()}));
    assert_taken_out(
        &mut doc,
        &five[0],
        &[cell("", &five[..1]), cell("repeat", &five[1..])],
    );
    let lead = mount(&doc, &five[1]);
    assert_eq!(lead["mount"]["repeat"]["count"], json!(4), "{lead}");
    assert_eq!(mount(&doc, &five[4])["set"], json!(five[1]));

    // The count changed after it: the set goes on from its new first mount.
    let alone = made(&doc, &five[..1])["mounts"].clone();
    let answer = command(
        &mut doc,
        json!({"cmd": "build_mount_edit", "component": five[3],
               "repeat": {"count": 6, "distance": 120}}),
    )
    .unwrap();
    all_ok(&doc);
    let six = texts(&answer["copies"]);
    assert_eq!(six.len(), 6, "{answer}");
    assert_eq!(six[..4], five[1..], "the mounts that were stay");
    let low = height(&doc, &five[0]) - 100.0;
    for (k, component) in six.iter().enumerate() {
        let expected = low + 200.0 + 120.0 * k as f64;
        assert!(
            (height(&doc, component) - expected).abs() < 1e-3,
            "mount {k}"
        );
    }
    assert_eq!(made(&doc, &five[..1])["mounts"], alone, "it stays");
    assert_eq!(
        cells(&doc),
        vec![cell("", &five[..1]), cell("repeat", &six)]
    );
}

#[test]
fn the_last_mount_taken_out_leaves_the_count_set_one_shorter() {
    let (mut doc, _, four) = count_set(4, json!({}));
    assert_taken_out(
        &mut doc,
        &four[3],
        &[cell("repeat", &four[..3]), cell("", &four[3..])],
    );
    // Two of the three left: the one taken out is not counted.
    let answer = command(
        &mut doc,
        json!({"cmd": "build_mount_edit", "component": four[0], "repeat": {"count": 2}}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(texts(&answer["copies"]), four[..2].to_vec(), "{answer}");
    assert_eq!(
        cells(&doc),
        vec![cell("repeat", &four[..2]), cell("", &four[3..])]
    );
}

#[test]
fn a_set_of_two_becomes_two_single_mounts() {
    for k in 0..2 {
        let (mut doc, _, two) = count_set(2, json!({"hardware": screws()}));
        assert_taken_out(
            &mut doc,
            &two[k],
            &[cell("", &two[..1]), cell("", &two[1..])],
        );
        for component in &two {
            let m = mount(&doc, component);
            assert!(m["set"].is_null(), "{m}");
            assert!(m["mount"]["repeat"].is_null(), "{m}");
        }
        // Neither has a set left to be taken out of.
        let err = command(
            &mut doc,
            json!({"cmd": "build_mount_take_out", "component": two[1 - k]}),
        )
        .unwrap_err();
        assert!(
            err.contains("is mounted on its own: there is no set to take it out of"),
            "{err}"
        );
    }
}

#[test]
fn a_mount_is_taken_out_of_a_pattern_and_of_a_series() {
    let (mut doc, four) = circular();
    assert_taken_out(
        &mut doc,
        &four[0],
        &[cell("", &four[..1]), cell("pattern", &four[1..])],
    );
    let (mut doc, _, three) = series();
    assert_taken_out(
        &mut doc,
        &three[0],
        &[cell("", &three[..1]), cell("series", &three[1..])],
    );
    // Not a mounted component, in words.
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Plate"}),
    )
    .unwrap();
    let err = command(
        &mut doc,
        json!({"cmd": "build_mount_take_out", "component": "Plate"}),
    )
    .unwrap_err();
    assert!(
        err.contains("Plate is not mounted by Mount Component: there is no mount to take out"),
        "{err}"
    );
}

#[test]
fn mounts_are_dissolved_one_by_one_and_all() {
    let (mut doc, _, five) = count_set(5, json!({"hardware": screws()}));
    let was = features(&doc);
    // One from between: the others stay joined at their places.
    let rest: Vec<String> = [0, 1, 3, 4].map(|k| five[k].clone()).to_vec();
    let kept = made(&doc, &rest);
    let answer = command(
        &mut doc,
        json!({"cmd": "build_mount_dissolve", "component": five[2], "set": false}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(texts(&answer["dissolved"]), vec![five[2].clone()]);
    assert_eq!(cells(&doc), vec![cell("series", &rest)]);
    assert_eq!(made(&doc, &rest), kept);
    step(&mut doc, "undo");
    assert_eq!(cells(&doc), vec![cell("repeat", &five)]);
    step(&mut doc, "redo");
    assert_eq!(cells(&doc), vec![cell("series", &rest)]);

    // All that are left, as one step named by them.
    let depth = doc.undo_depth();
    let answer = command(
        &mut doc,
        json!({"cmd": "build_mount_dissolve", "component": five[4], "set": true}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(texts(&answer["dissolved"]), rest, "{answer}");
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(doc.undo_label(), Some("Dissolve the 4 mounts of Bracket"));
    assert!(cells(&doc).is_empty());
    assert_eq!(features(&doc), was, "every feature is kept");
    step(&mut doc, "undo");
    assert_eq!(cells(&doc), vec![cell("series", &rest)]);
    step(&mut doc, "redo");
    assert!(cells(&doc).is_empty());
}

#[test]
fn mounts_are_removed_one_by_one_and_all() {
    let (mut doc, _, five) = count_set(5, json!({"hardware": screws()}));
    let at: Vec<Vec<Value>> = five.iter().map(|c| placed(&doc, c)).collect();
    // The first: the next one leads, nothing else changes.
    let others = made(&doc, &five[1..])["mounts"].clone();
    let holes = texts(&mount(&doc, &five[0])["features"]);
    let answer = command(
        &mut doc,
        json!({"cmd": "build_mount_remove", "component": five[0], "set": false}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(texts(&answer["unmounted"]), vec![five[0].clone()]);
    assert_eq!(cells(&doc), vec![cell("repeat", &five[1..])]);
    assert_eq!(made(&doc, &five[1..])["mounts"], others);
    let removed = texts(&answer["removed"]["features"]);
    assert!(holes.iter().all(|h| removed.contains(h)), "{answer}");
    assert_eq!(placed(&doc, &five[0]), at[0], "it stays where it was");
    step(&mut doc, "undo");
    assert_eq!(cells(&doc), vec![cell("repeat", &five)]);
    step(&mut doc, "redo");
    assert_eq!(cells(&doc), vec![cell("repeat", &five[1..])]);

    // The others in one step; every component stays in its place.
    command(
        &mut doc,
        json!({"cmd": "build_mount_remove", "component": five[2], "set": true}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(
        doc.undo_label(),
        Some(
            format!(
                "Remove the 4 mounts of {}",
                doc.assembly().name(five[1].parse().unwrap())
            )
            .as_str()
        )
    );
    assert!(cells(&doc).is_empty());
    for (component, was) in five.iter().zip(&at) {
        assert_eq!(&placed(&doc, component), was, "{component} stays");
    }
    step(&mut doc, "undo");
    assert_eq!(cells(&doc), vec![cell("repeat", &five[1..])]);
    assert_eq!(made(&doc, &five[1..])["mounts"], others);
    step(&mut doc, "redo");
    assert!(cells(&doc).is_empty());
}

#[test]
fn left_out_the_set_of_a_series_is_the_mount_alone() {
    let (mut doc, _, three) = series();
    let answer = command(
        &mut doc,
        json!({"cmd": "build_mount_dissolve", "component": three[1]}),
    )
    .unwrap();
    assert_eq!(texts(&answer["dissolved"]), vec![three[1].clone()]);
    assert_eq!(
        cells(&doc),
        vec![cell("series", &[three[0].clone(), three[2].clone()])]
    );
    let answer = command(
        &mut doc,
        json!({"cmd": "build_mount_remove", "component": three[0]}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(texts(&answer["unmounted"]), vec![three[0].clone()]);
    assert_eq!(cells(&doc), vec![cell("", &three[2..])]);
}

#[test]
fn the_holes_of_all_mounts_of_an_operation_are_brought_along() {
    let (mut doc, _, two) = count_set(2, json!({}));
    // A point of each read before its joint, then the joints driven along
    // the side: both mounts are out of date.
    for component in &two {
        let m = mount(&doc, component);
        let joint = query(&doc, json!({"query": "feature", "uid": m["joint"]}));
        command(
            &mut doc,
            json!({"cmd": "reorder_feature", "uid": texts(&m["features"])[0],
                   "index": joint["index"]}),
        )
        .unwrap();
    }
    for (k, component) in two.iter().enumerate() {
        let joint = mount(&doc, component)["joint"].clone();
        command(
            &mut doc,
            json!({"cmd": "drive_joint", "joint": joint, "values": {"tx": 300 + 100 * k}}),
        )
        .unwrap();
    }
    let stale = |doc: &Document<MockKernel>| {
        mounts(doc)
            .iter()
            .filter(|m| m["out_of_date"] == json!(true))
            .count()
    };
    assert_eq!(stale(&doc), 2);
    let depth = doc.undo_depth();
    let answer = command(
        &mut doc,
        json!({"cmd": "build_mount_refresh", "component": two[1], "set": true}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(texts(&answer["refreshed"]), two, "{answer}");
    assert_eq!(doc.undo_depth(), depth + 1, "one undo step");
    assert_eq!(
        doc.undo_label(),
        Some("Bring the holes of 2 mounts of Bracket along")
    );
    assert_eq!(stale(&doc), 0);
}
