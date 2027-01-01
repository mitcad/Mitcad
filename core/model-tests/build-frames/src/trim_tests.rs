// SPDX-License-Identifier: MIT
//! Ends trimmed to a face (mitcad#8196) with the mock kernel, on square tubes
//! 40 x 40 along sketch lines (`steel.rs`): several members on both sides of
//! a plane, one of them a brace, end on it or a gap short of it, keep to it
//! when it or their lines move, and are cut in one undo step or not at all;
//! what ends a trim leaves the end as it is; a profile on a joint is trimmed
//! at the end the joint does not hold; a mitred end leaves its corner. The
//! solids and round tubes are cut by OCCT in `cli.build_trim`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_build::PartsBuild;
use mitcad_model_tests_support::steel::*;
use mitcad_model_tests_support::test_library::*;

type Lines = Vec<([f64; 2], [f64; 2])>;

/// Three members left of the plane x = 500 (one short of it, one past it,
/// the last a brace) and two right of it (one short of it, one whose start
/// is past it), then one that is never picked.
fn lines(brace_end: [f64; 2]) -> Lines {
    vec![
        ([0.0, 0.0], [400.0, 0.0]),
        ([0.0, 200.0], [600.0, 200.0]),
        ([0.0, 800.0], brace_end),
        ([1000.0, 400.0], [520.0, 400.0]),
        ([480.0, 600.0], [1000.0, 600.0]),
        ([0.0, 1500.0], [450.0, 1500.0]),
    ]
}

/// The end each picked member is trimmed at, and its other end's place.
const ENDS: [(&str, [f64; 2]); 5] = [
    ("b", [0.0, 0.0]),
    ("b", [0.0, 200.0]),
    ("b", [0.0, 800.0]),
    ("b", [1000.0, 400.0]),
    ("a", [1000.0, 600.0]),
];

fn plane_def(x: f64) -> Value {
    json!({"type": "construction_plane",
           "definition": {"type": "offset", "plane": "yz", "distance": x}})
}

/// A construction plane across X, after everything there is.
fn add_plane(doc: &mut Document<MockKernel>, x: f64) -> String {
    let added = command(doc, json!({"cmd": "add_feature", "def": plane_def(x)}))
        .unwrap_or_else(|e| panic!("plane: {e}"));
    added["uid"].as_str().unwrap().to_owned()
}

fn move_plane(doc: &mut Document<MockKernel>, plane: &str, x: f64) {
    command(
        doc,
        json!({"cmd": "edit_feature", "uid": plane, "def": plane_def(x)}),
    )
    .unwrap_or_else(|e| panic!("moving the plane: {e}"));
    all_ok(doc);
}

/// `build_trim`'s fields.
fn fields(to: Value, members: &[Value], gap: Value) -> Value {
    let members: Vec<Value> = members.iter().map(|m| json!({"component": m})).collect();
    json!({"to": {"geometry": to}, "members": members, "gap": gap})
}

/// What a trim would do, without doing it.
fn planned(doc: &Document<MockKernel>, mut fields: Value) -> Value {
    fields["query"] = json!("build_trims");
    query(doc, fields)
}

/// How far each corner of a member's end is off the plane through `point`
/// across `normal`, on the side the normal looks to. The end's cut is read
/// from its angle and its lean as `build_parts` gives them, the section 40 x
/// 40 about the axis, and placed as the design places the member.
fn off(doc: &Document<MockKernel>, member: &Value, end: &str, point: P3, normal: P3) -> [f64; 4] {
    let row = row(doc, member);
    let cut = &row["ends"][end];
    let angle = cut["angle"].as_f64().unwrap_or(0.0);
    let lean = match (cut["turn_angle"].as_f64(), cut["tilt"].as_str()) {
        (Some(turn), _) => [-turn.sin(), turn.cos()],
        (None, Some("-x")) => [0.0, -1.0],
        (None, Some("y")) => [1.0, 0.0],
        (None, Some("-y")) => [-1.0, 0.0],
        _ => [0.0, 1.0],
    };
    let along = |c: [f64; 2]| lean[0] * c[0] + lean[1] * c[1];
    let corners = [[-20.0, -20.0], [20.0, -20.0], [20.0, 20.0], [-20.0, 20.0]];
    let low = corners.map(along).into_iter().fold(f64::INFINITY, f64::min);
    corners.map(|c| {
        let in_by = (along(c) - low) * angle.tan();
        let z = if end == "b" {
            number(&row["length"]) - in_by
        } else {
            in_by
        };
        let p = seen(doc, member, [c[0], c[1], z]);
        (0..3).map(|i| (p[i] - point[i]) * normal[i]).sum()
    })
}

/// The picked members end on the plane at `x`, `gap` short of it on their
/// own sides, and their other ends are where their lines have them.
fn on_plane(doc: &Document<MockKernel>, m: &[Value], x: f64, gap: f64) {
    for (i, (end, other)) in ENDS.iter().enumerate() {
        let side = if i < 3 { -gap } else { gap };
        let ends = off(doc, &m[i], end, [x, 0.0, 0.0], [1.0, 0.0, 0.0]);
        assert!(
            ends.iter().all(|d| near(*d, side)),
            "member {i} is {ends:?} off x = {x}, not {side}: {}",
            made_of(doc, &m[i])
        );
        let z = if *end == "b" {
            0.0
        } else {
            number(&row(doc, &m[i])["length"])
        };
        let stays = seen(doc, &m[i], [0.0, 0.0, z]);
        assert!(
            near(stays[0], other[0]) && near(stays[1], other[1]),
            "member {i}: its other end is at {stays:?}, not {other:?}"
        );
    }
}

fn parts(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "build_parts"}))
}

fn order(doc: &Document<MockKernel>) -> Vec<String> {
    doc.features().map(|f| f.uid.to_string()).collect()
}

fn lengths(doc: &Document<MockKernel>, m: &[Value]) -> Vec<f64> {
    m[..5]
        .iter()
        .map(|m| number(&cut_row(doc, m)["length"]))
        .collect()
}

fn all_near(a: &[f64], b: &[f64]) {
    assert!(
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| near(*a, *b)),
        "{a:?}, not {b:?}"
    );
}

/// The frame with its plane at x = 500, not trimmed yet.
fn frame() -> (Document<MockKernel>, String, Vec<Value>, String) {
    let mut doc = steel();
    let (sketch, m) = flat_frame(&mut doc, &lines([400.0, 1100.0]));
    let plane = add_plane(&mut doc, 500.0);
    (doc, sketch, m, plane)
}

#[test]
fn members_on_both_sides_of_a_plane_end_on_it_and_follow_it() {
    let (mut doc, sketch, m, plane) = frame();
    let (before, was) = (parts(&doc), order(&doc));
    let alone = row(&doc, &m[5]);
    let to = json!(plane);

    // The preview says it all and changes nothing.
    let depth = doc.undo_depth();
    let plan = planned(&doc, fields(to.clone(), &m[..5], json!(0)));
    assert_eq!(plan["problems"], json!([]), "{plan}");
    let ends = plan["ends"].as_array().unwrap();
    // The brace meets the plane at atan(3/4): 500 / 0.8 along its axis and
    // 20 * 3/4 more on its long side.
    let wanted = [500.0, 500.0, 640.0, 500.0, 500.0];
    all_near(
        &ends
            .iter()
            .map(|e| number(&e["length"]))
            .collect::<Vec<_>>(),
        &wanted,
    );
    let picked: Vec<&str> = ends.iter().map(|e| e["end"].as_str().unwrap()).collect();
    assert_eq!(picked, ["b", "b", "b", "b", "a"], "{plan}");
    assert!(near(number(&ends[2]["angle"]), 0.75_f64.atan()), "{plan}");
    assert_eq!((doc.undo_depth(), parts(&doc)), (depth, before.clone()));

    run(
        &mut doc,
        "build_trim",
        fields(to.clone(), &m[..5], json!(0)),
    )
    .unwrap();
    on_plane(&doc, &m, 500.0, 0.0);
    all_near(&lengths(&doc, &m), &wanted);
    assert_eq!(row(&doc, &m[5]), alone);

    // One step back and forth.
    assert!(doc.undo().is_some());
    assert_eq!((parts(&doc), order(&doc)), (before, was));
    assert!(doc.redo().is_some());
    on_plane(&doc, &m, 500.0, 0.0);

    // 10 mm short of it, square to the plane: the brace 10 / 0.8 shorter.
    run(&mut doc, "build_trim", fields(to, &m[..5], json!("10 mm"))).unwrap();
    on_plane(&doc, &m, 500.0, 10.0);
    all_near(&lengths(&doc, &m), &[490.0, 490.0, 627.5, 490.0, 490.0]);

    // The plane moves, then the brace's line turns: 0.6 of it along X.
    move_plane(&mut doc, &plane, 450.0);
    on_plane(&doc, &m, 450.0, 10.0);
    move_lines(&mut doc, &sketch, &lines([300.0, 1200.0]));
    on_plane(&doc, &m, 450.0, 10.0);
    let turned = 440.0 / 0.6 + 20.0 * 4.0 / 3.0;
    all_near(&lengths(&doc, &m), &[440.0, 440.0, turned, 540.0, 540.0]);
    assert_eq!(row(&doc, &m[5]), alone);

    // Saved and opened again they still follow.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    measure_boxes(opened.kernel());
    opened.recompute();
    all_ok(&opened);
    on_plane(&opened, &m, 450.0, 10.0);
    move_plane(&mut opened, &plane, 500.0);
    on_plane(&opened, &m, 500.0, 10.0);
}

#[test]
fn one_member_that_cannot_be_trimmed_leaves_all_as_they_were() {
    let mut doc = steel();
    let mut all = lines([400.0, 1100.0]);
    // One along the plane, one behind which the plane lies.
    all.push(([700.0, 0.0], [700.0, 300.0]));
    let (_, m) = flat_frame(&mut doc, &all);
    let plane = add_plane(&mut doc, 500.0);
    let before = (parts(&doc), order(&doc));
    let picked: Vec<Value> = [0, 6, 1].map(|i| m[i].clone()).to_vec();
    let asked = fields(json!(plane), &picked, json!(0));
    let plan = planned(&doc, asked.clone());
    assert_eq!(plan["ends"].as_array().unwrap().len(), 2, "{plan}");
    assert_eq!(plan["problems"][0]["component"], m[6], "{plan}");
    let refused = run(&mut doc, "build_trim", asked).unwrap_err();
    assert!(refused.contains("runs along the profile"), "{refused}");
    assert_eq!((parts(&doc), order(&doc)), before);

    // A gap below zero.
    let refused = run(
        &mut doc,
        "build_trim",
        fields(json!(plane), &m[..2], json!(-1)),
    )
    .unwrap_err();
    assert!(refused.contains("zero or more"), "{refused}");

    // The first follows the second's end, placed after it; the second cannot
    // follow the first.
    let end_of = |doc: &Document<MockKernel>, member: &Value| {
        let path: Vec<String> = doc
            .placed_in_host(uid(member))
            .unwrap()
            .iter()
            .map(ToString::to_string)
            .collect();
        json!({"occurrence": path.join("/"),
               "geometry": {"mount": format!("{}:mount(end_b)", derived(doc, uid(member)))}})
    };
    let to = end_of(&doc, &m[1]);
    run(
        &mut doc,
        "build_trim",
        json!({"to": to, "members": [{"component": m[0]}]}),
    )
    .unwrap();
    assert!(near(number(&row(&doc, &m[0])["length"]), 600.0));
    let before = (parts(&doc), order(&doc));
    let to = end_of(&doc, &m[0]);
    let refused = run(
        &mut doc,
        "build_trim",
        json!({"to": to, "members": [{"component": m[3]}, {"component": m[1]}]}),
    )
    .unwrap_err();
    assert!(refused.contains("a cycle"), "{refused}");
    assert_eq!((parts(&doc), order(&doc)), before);
}

#[test]
fn an_end_no_longer_trimmed_stays_where_it_was_cut() {
    let (mut doc, _, m, plane) = frame();
    run(
        &mut doc,
        "build_trim",
        fields(json!(plane), &m[..5], json!(0)),
    )
    .unwrap();

    // Flipped, the end at the plane has the other name and follows it still.
    run(
        &mut doc,
        "build_edit",
        json!({"component": m[2], "flip": true}),
    )
    .unwrap();
    assert!(row(&doc, &m[2])["trims"]["a"].is_object());
    move_plane(&mut doc, &plane, 480.0);
    let ends = off(&doc, &m[2], "a", [480.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
    assert!(ends.iter().all(|d| near(*d, 0.0)), "{ends:?}");

    // An angle typed in Ends is the end's own.
    let ends = json!({"b": {"angle": "20 deg", "tilt": "x"}});
    run(
        &mut doc,
        "build_edit",
        json!({"component": m[0], "ends": ends}),
    )
    .unwrap();
    assert!(row(&doc, &m[0]).get("trims").is_none());
    move_plane(&mut doc, &plane, 500.0);
    assert!(near(number(&row(&doc, &m[0])["length"]), 480.0));

    // Deleted among the operations, the end is square as long as it was.
    let id = |doc: &Document<MockKernel>, member: &Value| {
        query(doc, json!({"query": "build_operations"}))["operations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|op| op["detail"] == "trim" && op["ends"][0]["component"] == *member)
            .map(|op| op["id"].clone())
            .unwrap()
    };
    let trim = id(&doc, &m[1]);
    run(&mut doc, "delete_set", json!({"operations": [trim]})).unwrap();
    assert_eq!(row(&doc, &m[1])["ends"]["b"], Value::Null);

    // Without the plane every member is as it was cut last.
    let was: Vec<(Value, Value)> = m
        .iter()
        .map(|m| row(&doc, m))
        .map(|r| (r["length"].clone(), r["ends"].clone()))
        .collect();
    command(&mut doc, json!({"cmd": "delete_feature", "uid": plane})).unwrap();
    all_ok(&doc);
    for (member, (length, ends)) in m.iter().zip(&was) {
        let now = row(&doc, member);
        assert!(now.get("trims").is_none(), "{now}");
        assert!(near(number(&now["length"]), number(length)), "{now}");
        assert_eq!(now["ends"], *ends);
    }
}

#[test]
fn a_profile_on_a_joint_is_trimmed_at_its_free_end_in_any_direction() {
    let mut doc = steel();
    let post = first(&mut doc, "p30", [0.0; 3], 1000.0);
    let on = derived(&doc, component(&post));
    let arm = place(
        &mut doc,
        json!({"part": part("tube40"),
               "at": {"occurrence": post["occurrence"],
                      "geometry": {"mount": format!("{on}:mount(slot_x+_1)")}, "offset": 300},
               "length": 500}),
    );
    all_ok(&doc);
    let arm = arm["component"].clone();
    let foot = seen(&doc, &arm, [0.0; 3]);
    // Oblique to both sides of the section.
    let (point, normal) = ([420.0, 0.0, 300.0], [0.8, 0.36, 0.48]);
    let to = json!({"origin": point, "normal": normal});
    let mut held = fields(to.clone(), std::slice::from_ref(&arm), json!(0));
    held["members"][0]["end"] = json!("a");
    let refused = run(&mut doc, "build_trim", held).unwrap_err();
    assert!(refused.contains("is placed by its End A"), "{refused}");

    let asked = fields(to, std::slice::from_ref(&arm), json!(4));
    run(&mut doc, "build_trim", asked).unwrap();
    let on_face = |doc: &Document<MockKernel>, what: &str| {
        let ends = off(doc, &arm, "b", point, normal);
        assert!(ends.iter().all(|d| near(*d, -4.0)), "{what}: {ends:?}");
    };
    on_face(&doc, "trimmed");
    let row_now = row(&doc, &arm);
    assert!(row_now["ends"]["b"]["turn_angle"].is_number(), "{row_now}");
    assert_eq!(seen(&doc, &arm, [0.0; 3]), foot);

    // Moved along the post and turned on it, it still ends there.
    for edit in [
        json!({"component": arm, "at": {"offset": 350}}),
        json!({"component": arm, "rotate": "90 deg"}),
    ] {
        run(&mut doc, "build_edit", edit.clone()).unwrap();
        on_face(&doc, &edit.to_string());
    }
    // A length typed is its own.
    run(
        &mut doc,
        "build_edit",
        json!({"component": arm, "length": 200}),
    )
    .unwrap();
    let row_now = row(&doc, &arm);
    assert!(row_now.get("trims").is_none(), "{row_now}");
    assert!(near(number(&row_now["length"]), 200.0), "{row_now}");
}

#[test]
fn a_mitred_end_trimmed_leaves_its_corner_and_no_parameter_behind() {
    // A U open to the left, mitred at both its corners: its lower member is
    // trimmed at End B, its upper one at End A.
    let u = |x: f64| -> Lines {
        vec![
            ([0.0, 0.0], [x, 0.0]),
            ([x, 0.0], [x, 600.0]),
            ([x, 600.0], [0.0, 600.0]),
        ]
    };
    let mut doc = steel();
    let (sketch, m) = flat_frame(&mut doc, &u(1000.0));
    for member in &m[..2] {
        let joint = json!({"end": "b", "condition": "mitre"});
        run(
            &mut doc,
            "build_edit",
            json!({"component": member, "joint": joint}),
        )
        .unwrap();
    }
    let plane = add_plane(&mut doc, 800.0);
    let user = |doc: &Document<MockKernel>| -> Vec<Value> {
        let all = query(doc, json!({"query": "parameters"}));
        let all = all.as_array().unwrap().iter();
        all.filter(|p| p["kind"] == "user").cloned().collect()
    };
    // The partner is on its line, mitred at both ends.
    let partner = |doc: &Document<MockKernel>, x: f64| {
        let now = row(doc, &m[1]);
        for end in ["a", "b"] {
            let angle = number(&now["ends"][end]["angle"]);
            assert!(near(angle, std::f64::consts::FRAC_PI_4), "{end}: {now}");
        }
        assert!(near(number(&now["length"]), 640.0), "{now}");
        let foot = seen(doc, &m[1], [0.0; 3]);
        assert!(near(foot[0], x) && near(foot[1], -20.0), "{foot:?}");
        now["ends"].clone()
    };
    let trimmed = |doc: &Document<MockKernel>| {
        for (member, end) in [(&m[0], "b"), (&m[2], "a")] {
            let ends = off(doc, member, end, [800.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
            assert!(ends.iter().all(|d| near(*d, 0.0)), "{end}: {ends:?}");
        }
    };
    let (before, was, ends) = (parts(&doc), user(&doc), partner(&doc, 1000.0));

    let picked = [m[0].clone(), m[2].clone()];
    run(
        &mut doc,
        "build_trim",
        fields(json!(plane), &picked, json!(0)),
    )
    .unwrap();
    trimmed(&doc);
    assert_eq!(partner(&doc, 1000.0), ends);
    assert_eq!(user(&doc), was);

    // The corners move: the partner goes with them, the trimmed ends stay.
    move_lines(&mut doc, &sketch, &u(1100.0));
    trimmed(&doc);
    partner(&doc, 1100.0);

    assert!(doc.undo().is_some());
    assert!(doc.undo().is_some());
    assert_eq!((parts(&doc), user(&doc)), (before, was));
}
