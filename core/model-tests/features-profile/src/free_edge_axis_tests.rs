// SPDX-License-Identifier: MIT
//! A straight free edge of a surface body as an axis (mitcad#2889, a
//! follow-up of mitcad#2820) in documents with the mock kernel: the block
//! with its top face unstitched leaves an open shell whose rim is free
//! edges; a surface revolution and a surface helix turn about one of them
//! (`{"body", "openings": [one free edge]}`, the form a path's free edges
//! have), keep it through saving and opening again and take an edit of the
//! edge's point; a point and a plane along a path of free edges; named
//! references and sketch lines keep their forms; openings that pick no
//! edge, several or a curved one are refused in words.

use serde_json::{Value, json};

use mitcad_model::datum::Datum;
use mitcad_model::features::geom_ref::AxisRef;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::FaceName;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.command(&value.to_string()).unwrap()).unwrap()
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn ok(doc: &Document<MockKernel>, uid: FeatureUid) {
    assert_eq!(
        status(doc, uid),
        FeatureStatus::Ok,
        "{:?}",
        status(doc, uid)
    );
}

fn error(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match status(doc, uid) {
        FeatureStatus::Failed(message) => message.agent_text().to_owned(),
        other => panic!("expected a failure, got {other:?}"),
    }
}

/// The last spec the kernel was asked for that starts so.
fn last_spec(doc: &Document<MockKernel>, start: &str) -> String {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|spec| spec.starts_with(start))
        .cloned()
        .unwrap_or_default()
}

/// The 60 x 40 x 20 block (F1, F2, body F2.b0) with its top face taken
/// out by Unstitch (F3): F2.b0 is left an open shell. A sketch on XZ (F4)
/// with a circle (c1) and a line (`line`).
struct Setup {
    doc: Document<MockKernel>,
    solid_top: String,
    shell: BodyUid,
    /// The face whose opening the mock kernel gives the rim's two
    /// straight edges for, and the one it gives a circle for.
    straight: String,
    round: String,
    line: String,
}

/// The free edges the mock kernel gives for the opening along the
/// straight face: the rim's edge along x and the one along y.
fn rim() -> Vec<Curve3> {
    vec![
        Curve3::Line {
            start: [0.0, 0.0, 20.0],
            end: [60.0, 0.0, 20.0],
        },
        Curve3::Line {
            start: [60.0, 0.0, 20.0],
            end: [60.0, 40.0, 20.0],
        },
    ]
}

/// A circle, the free edge of the opening along the round face.
fn circle() -> Vec<Curve3> {
    vec![Curve3::Conic {
        center: [30.0, 20.0, 0.0],
        normal: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        major: 5.0,
        minor: 5.0,
        start: 0.0,
        end: std::f64::consts::TAU,
        closed: true,
    }]
}

/// Gives the kernel the free edges of the shell's openings.
fn free_edges(kernel: &MockKernel, faces: &[String], s: &Setup) {
    let straight = faces.iter().position(|f| *f == s.straight).unwrap();
    let round = faces.iter().position(|f| *f == s.round).unwrap();
    let mut curves = kernel.free_edge_curves.borrow_mut();
    curves.insert(straight, rim());
    curves.insert(round, circle());
}

fn setup() -> Setup {
    let b = block();
    let top = FaceName::end(b.extrude, b.region.clone()).to_string();
    let shell = b.body;
    let mut doc = b.doc;
    let unstitch = doc
        .add_feature(
            &def(json!({"type": "unstitch", "body": shell, "faces": [top]})),
            None,
        )
        .unwrap()
        .uid;
    ok(&doc, unstitch);
    let faces: Vec<String> = doc
        .body_shape(shell)
        .unwrap()
        .faces
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(faces.len() >= 2, "{faces:?}");
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xz"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F4", "center": [30, -40], "diameter": 10}),
    );
    let line = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F4", "start": [70, -30], "end": [80, -30]}),
    );
    let line = line["made"][0].as_str().unwrap().to_owned();
    let s = Setup {
        doc,
        solid_top: top,
        shell,
        straight: faces[0].clone(),
        round: faces[1].clone(),
        line,
    };
    free_edges(s.doc.kernel(), &faces, &s);
    s
}

/// The rim's free edge nearest `at` as an axis.
fn free_axis(s: &Setup, at: [f64; 3]) -> Value {
    json!({"body": s.shell, "openings": [{"opening": {"faces": [s.straight]}, "at": [at]}]})
}

/// A full surface revolution of the circle's region about `axis`.
fn revolve(axis: Value) -> Value {
    json!({"type": "revolve", "profiles": [{"sketch": "F4", "region": "r{c1}"}],
           "axis": axis, "extent": {"type": "full"}, "operation": "new_body", "surface": true})
}

/// A surface helix of the sketch's line about `axis`, 2 turns of pitch 5.
fn helix(s: &Setup, axis: Value) -> Value {
    json!({"type": "helix", "curves": {"sketch": "F4", "curves": [s.line]}, "surface": true,
           "axis": axis, "pitch": 5, "revolutions": 2, "operation": "new_body"})
}

/// The definition of feature `uid` in a saved document.
fn saved_feature(saved: &str, uid: FeatureUid) -> Value {
    let file: Value = serde_json::from_str(saved).unwrap();
    file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == uid.to_string())
        .cloned()
        .unwrap()
}

/// The saved document opened again with a kernel that gives the same free
/// edges, recomputed.
fn reopened(saved: &str, s: &Setup) -> Document<MockKernel> {
    let faces: Vec<String> = s
        .doc
        .body_shape(s.shell)
        .unwrap()
        .faces
        .iter()
        .map(ToString::to_string)
        .collect();
    let kernel = MockKernel::default();
    free_edges(&kernel, &faces, s);
    let mut opened = Document::from_json(saved, kernel).unwrap();
    assert_eq!(opened.to_json(), saved);
    // Reading evaluates nothing: recompute builds it.
    opened.recompute();
    opened
}

#[test]
fn a_surface_revolve_turns_about_a_straight_rim_edge() {
    let mut s = setup();
    let uid = s
        .doc
        .add_feature(&def(revolve(free_axis(&s, [30.0, 0.0, 20.0]))), None)
        .unwrap()
        .uid;
    ok(&s.doc, uid);
    // About the rim's edge along x, from its start to its end.
    let spec = last_spec(&s.doc, &format!("revolve {uid} "));
    assert!(
        spec.contains("axis [0.0, 0.0, 20.0] [1.0, 0.0, 0.0]"),
        "{spec}"
    );
    assert!(s.doc.kernel().count("opening_curves") > 0);

    // Saved as given, opened again and rebuilt about the same edge.
    let saved = s.doc.to_json();
    let feature = saved_feature(&saved, uid);
    assert_eq!(
        feature["axis"],
        json!({"body": s.shell.to_string(),
               "openings": [{"opening": {"faces": [s.straight]}, "at": [[30.0, 0.0, 20.0]]}]})
    );
    let opened = reopened(&saved, &s);
    ok(&opened, uid);
    let spec = last_spec(&opened, &format!("revolve {uid} "));
    assert!(
        spec.contains("axis [0.0, 0.0, 20.0] [1.0, 0.0, 0.0]"),
        "{spec}"
    );

    // An edit picks the rim's other straight edge by its point.
    s.doc
        .edit_feature(uid, &def(revolve(free_axis(&s, [60.0, 20.0, 20.0]))))
        .unwrap();
    ok(&s.doc, uid);
    let spec = last_spec(&s.doc, &format!("revolve {uid} "));
    assert!(
        spec.contains("axis [60.0, 0.0, 20.0] [0.0, 1.0, 0.0]"),
        "{spec}"
    );
}

#[test]
fn a_surface_helix_rises_along_a_straight_rim_edge() {
    let mut s = setup();
    let uid = s
        .doc
        .add_feature(&def(helix(&s, free_axis(&s, [30.0, 0.0, 20.0]))), None)
        .unwrap()
        .uid;
    ok(&s.doc, uid);
    let spec = last_spec(&s.doc, &format!("helix_sheet({uid}: "));
    assert!(
        spec.contains("axis [0.0, 0.0, 20.0] [1.0, 0.0, 0.0] pitch 5 revolutions 2"),
        "{spec}"
    );

    let saved = s.doc.to_json();
    let feature = saved_feature(&saved, uid);
    assert_eq!(
        feature["axis"]["openings"][0]["at"][0],
        json!([30.0, 0.0, 20.0])
    );
    let opened = reopened(&saved, &s);
    ok(&opened, uid);

    // Flipped, it rises the other way along the edge; an edit to the other
    // edge turns it about that one.
    let mut flipped = helix(&s, free_axis(&s, [60.0, 20.0, 20.0]));
    flipped["flip"] = json!(true);
    s.doc.edit_feature(uid, &def(flipped)).unwrap();
    ok(&s.doc, uid);
    let spec = last_spec(&s.doc, &format!("helix_sheet({uid}: "));
    assert!(
        spec.contains("axis [60.0, 0.0, 20.0] [-0.0, -1.0, -0.0]"),
        "{spec}"
    );
}

#[test]
fn named_axes_and_sketch_lines_keep_working() {
    let mut s = setup();
    // An origin axis and a sketch line, as before.
    for axis in [json!("x"), json!({"sketch": "F4", "curve": s.line})] {
        let uid = s
            .doc
            .add_feature(&def(revolve(axis.clone())), None)
            .unwrap()
            .uid;
        ok(&s.doc, uid);
        let saved = saved_feature(&s.doc.to_json(), uid);
        assert_eq!(saved["axis"], axis);
        let uid = s
            .doc
            .add_feature(&def(helix(&s, axis.clone())), None)
            .unwrap()
            .uid;
        ok(&s.doc, uid);
    }
    // References keep their forms: written back as read.
    for axis in [
        json!("z"),
        json!("F7"),
        json!({"sketch": "F4", "curve": "c2"}),
        json!({"body": "F2.b0", "edge": "E{F2:side(c1[c4,c2])|F2:side(c2[c1,c3])}"}),
        json!({"origin": [1.0, 2.0, 3.0], "direction": [0.0, 0.0, 1.0]}),
        json!({"body": "F2.b0", "openings": [{"opening": {"faces": ["F2:side(c1[c4,c2])"]},
                                              "at": [[1.0, 2.0, 3.0]]}]}),
    ] {
        let read: AxisRef = serde_json::from_value(axis.clone()).unwrap();
        assert_eq!(
            matches!(read, AxisRef::FreeEdge { .. }),
            axis.get("openings").is_some(),
            "{axis}"
        );
        assert_eq!(serde_json::to_value(&read).unwrap(), axis);
    }
    // Named edges beside free ones are a path, not an axis.
    let both = json!({"body": "F2.b0", "edges": ["E{F2:side(c1[c4,c2])|F2:side(c2[c1,c3])}"],
                      "openings": [{"opening": {"faces": ["F2:side(c1[c4,c2])"]}}]});
    let refused = serde_json::from_value::<AxisRef>(both)
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("an axis of open edges is one free edge"),
        "{refused}"
    );
}

#[test]
fn free_edges_that_are_no_axis_are_refused_in_words() {
    let mut s = setup();
    let mut refused = |axis: Value| {
        let uid = s.doc.add_feature(&def(revolve(axis)), None).unwrap().uid;
        error(&s.doc, uid)
    };
    // Both straight edges of the opening.
    let two = json!({"body": "F2.b0", "openings": [{"opening": {"faces": [s.straight]},
                                                    "at": [[30, 0, 20], [60, 20, 20]]}]});
    let message = refused(two);
    assert!(
        message.contains("the axis's openings pick more than one free edge"),
        "{message}"
    );
    // A circle.
    let round = json!({"body": "F2.b0", "openings": [{"opening": {"faces": [s.round]}}]});
    let message = refused(round);
    assert!(
        message.contains("the free edge picked as the axis is not straight"),
        "{message}"
    );
    // Only the free edges of another face: none.
    let none = json!({"body": "F2.b0", "openings": [{"opening": {"faces": [s.straight]},
                                                     "faces": [s.round]}]});
    let message = refused(none);
    assert!(
        message.contains("the axis's openings pick no free edge of the body"),
        "{message}"
    );
    // The face Unstitch took out is no longer the shell's: no opening runs
    // along it.
    let top = json!({"body": "F2.b0", "openings": [{"opening": {"faces": [s.solid_top]}}]});
    let message = refused(top);
    assert!(
        message.contains("has no opening along the faces"),
        "{message}"
    );
    // No openings at all.
    let empty = json!({"body": "F2.b0", "openings": []});
    let message = s
        .doc
        .add_feature(&def(revolve(empty)), None)
        .map(|added| error(&s.doc, added.uid))
        .unwrap_or_else(|e| e.to_string());
    assert!(message.contains("the axis picks no free edge"), "{message}");
}

#[test]
fn a_point_and_a_plane_along_a_free_edge() {
    let mut s = setup();
    let path = free_axis(&s, [30.0, 0.0, 20.0]);
    // Halfway along the rim's edge along x.
    let point = s
        .doc
        .add_feature(
            &def(
                json!({"type": "construction_point", "definition": {"type": "along_path",
                        "path": path, "distance": 0.5}}),
            ),
            None,
        )
        .unwrap()
        .uid;
    ok(&s.doc, point);
    let Some(Datum::Point(found)) = s.doc.datum(point) else {
        panic!("a point");
    };
    let p = found.point;
    assert!(
        (p[0] - 30.0).abs() < 1e-9 && p[1].abs() < 1e-9 && (p[2] - 20.0).abs() < 1e-9,
        "{p:?}"
    );
    // A plane across it there: its normal along x.
    let plane = s
        .doc
        .add_feature(
            &def(
                json!({"type": "construction_plane", "definition": {"type": "along_path",
                        "path": path, "distance": 0.5}}),
            ),
            None,
        )
        .unwrap()
        .uid;
    ok(&s.doc, plane);
    let Some(Datum::Plane(found)) = s.doc.datum(plane) else {
        panic!("a plane");
    };
    let n = found.normal();
    assert!((n[0].abs() - 1.0).abs() < 1e-9, "{n:?}");
    // The definition keeps the free edge.
    let saved = saved_feature(&s.doc.to_json(), point);
    assert_eq!(
        saved["definition"]["path"]["openings"][0]["at"][0],
        json!([30.0, 0.0, 20.0])
    );
}
