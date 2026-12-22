// SPDX-License-Identifier: MIT
//! Contour Roll (mitcad#3126): the profile's bends, the neutral radius of
//! the K-factor, and the rolled blank of each unroll method.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use super::*;
use crate::Document;
use crate::test_support::def;
use crate::testing::MockKernel;
use serde_json::json;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * b.abs().max(1.0)
}

#[test]
fn a_corner_between_two_lines_becomes_a_bend() {
    // Up the line r = 50, then out along h = 40: a right turn towards the
    // material (on the right), so the profile is the bend's outside, of
    // radius r + t = 5, both lines set back 5.
    let lines = [
        Piece::Line {
            a: [50.0, 0.0],
            b: [50.0, 40.0],
        },
        Piece::Line {
            a: [50.0, 40.0],
            b: [80.0, 40.0],
        },
    ];
    let bent = with_bends(&lines, false, 2.0, 3.0).unwrap();
    assert_eq!(bent.len(), 3);
    assert!(close(bent[0].end()[1], 35.0));
    let Piece::Arc {
        c,
        rho,
        start,
        sweep,
    } = bent[1]
    else {
        panic!("a bend arc");
    };
    assert!(close(c[0], 55.0) && close(c[1], 35.0) && close(rho, 5.0));
    assert!(close(start, PI) && close(sweep, -FRAC_PI_2));
    assert!(close(bent[1].end()[0], 55.0) && close(bent[1].end()[1], 40.0));
    assert!(close(bent[2].start()[0], 55.0) && close(bent[2].length(), 25.0));
    // The material on the left: the profile is the bend's inside, radius 3.
    let bent = with_bends(&lines, true, 2.0, 3.0).unwrap();
    assert!(matches!(bent[1], Piece::Arc { rho, .. } if close(rho, 3.0)));
    // A corner beside an arc is refused in words.
    let arc_then_line = [
        Piece::Arc {
            c: [60.0, 0.0],
            rho: 10.0,
            start: PI,
            sweep: -FRAC_PI_2,
        },
        Piece::Line {
            a: [60.0, 10.0],
            b: [60.0, 30.0],
        },
    ];
    let error = with_bends(&arc_then_line, false, 2.0, 3.0).unwrap_err();
    assert!(error.contains("must run on tangent"), "{error}");
}

#[test]
fn the_neutral_line_lies_the_k_factor_from_the_inside() {
    let line = Piece::Line {
        a: [50.0, 0.0],
        b: [50.0, 40.0],
    };
    // The material outwards: the front is the roll's inside.
    let (m, w) = neutral_moment(&line, false, 2.0, 0.3);
    assert!(close(w, 40.0) && close(m / w, 50.6));
    // The material inwards: the back is the roll's inside, at 48.
    let (m, _) = neutral_moment(&line, true, 2.0, 0.3);
    assert!(close(m / 40.0, 48.6));
    // A quarter arc flaring out, the material towards its centre: inside
    // radius 8, neutral 9.
    let arc = Piece::Arc {
        c: [60.0, 40.0],
        rho: 10.0,
        start: PI,
        sweep: -FRAC_PI_2,
    };
    let (m, w) = neutral_moment(&arc, false, 2.0, 0.5);
    assert!(close(w, 4.5 * PI));
    assert!(close(m, 270.0 * PI - 81.0));
    assert!(close(inside_radius(10.0, -FRAC_PI_2, false, 2.0), 8.0));
}

#[test]
fn an_arc_through_the_side_facing_the_axis_comes_nearest_it() {
    let through = Piece::Arc {
        c: [20.0, 0.0],
        rho: 5.0,
        start: FRAC_PI_2,
        sweep: PI,
    };
    assert!(close(through.least_r(), 15.0));
    let away = Piece::Arc {
        c: [20.0, 0.0],
        rho: 5.0,
        start: -FRAC_PI_2,
        sweep: PI,
    };
    assert!(close(away.least_r(), 20.0));
    let backwards = Piece::Arc {
        c: [20.0, 0.0],
        rho: 5.0,
        start: 3.0 * FRAC_PI_2,
        sweep: -PI,
    };
    assert!(close(backwards.least_r(), 15.0));
}

/// The rolled blank of each unroll method on the mock kernel: a line 50
/// from the axis, 40 long, flaring out in a quarter arc of radius 10 (t 2,
/// K 0.5), rolled a quarter turn.
#[test]
fn each_unroll_method_gives_its_blank() {
    let mut doc = Document::new(MockKernel::default());
    let rules = doc
        .add_feature(
            &def(
                json!({"type": "sheet_rules", "thickness": 2, "bend_radius": 3,
                "allowance": {"type": "k_factor", "k": 0.5}, "reference_side": "front",
                "bend_relief": {"type": "rectangular", "width": 2, "depth": 3},
                "corner_relief": {"type": "round", "width": 2, "depth": 3}}),
            ),
            None,
        )
        .unwrap();
    let sketch = doc
        .add_feature(
            &def(json!({"type": "sketch", "plane": "xy",
               "entities": [{"id": "p1", "type": "point", "at": [0, 0]},
                            {"id": "p2", "type": "point", "at": [0, 40]},
                            {"id": "c3", "type": "line", "start": "p1", "end": "p2"},
                            {"id": "p4", "type": "point", "at": [50, 0]},
                            {"id": "p5", "type": "point", "at": [50, 40]},
                            {"id": "c6", "type": "line", "start": "p4", "end": "p5"},
                            {"id": "p7", "type": "point", "at": [60, 40]},
                            {"id": "p8", "type": "point", "at": [60, 50]},
                            {"id": "c9", "type": "arc", "center": "p7", "start": "p8",
                             "end": "p5"}]})),
            None,
        )
        .unwrap();
    let roll = |extra: serde_json::Value| {
        let mut d = json!({"type": "sheet_contour_roll", "rules": rules.uid.to_string(),
                           "sketch": sketch.uid.to_string(), "curves": ["c6", "c9"],
                           "axis": "c3", "angle": FRAC_PI_2});
        for (k, v) in extra.as_object().unwrap() {
            d[k] = v.clone();
        }
        def(d)
    };
    let added = doc.add_feature(&roll(json!({})), None).unwrap();
    let body = crate::ids::BodyUid::new(added.uid, 0);
    let rolled = |doc: &Document<MockKernel>| {
        let state = doc.sheet_state_json(Some(body));
        assert_eq!(state["status"], "valid", "{state}");
        let e = state["charts"][0]["embedding"].clone();
        assert_eq!(e["type"], "rolled", "{state}");
        (
            e["neutral_radius"].as_f64().unwrap(),
            e["angle_extent"].as_f64().unwrap(),
            e["pieces"][1]["to"].as_f64().unwrap(),
        )
    };
    // The K-factor: the mean radius of the neutral line, 51 along the line
    // and 60 + 9 cos(a) about the arc.
    let width = 40.0 + 4.5 * PI;
    let (radius, angle, across) = rolled(&doc);
    assert!(close(across, width), "{across}");
    assert!(
        close(radius, (2040.0 + 270.0 * PI - 81.0) / width),
        "{radius}"
    );
    assert!(close(angle, FRAC_PI_2));
    // A developed length of 100: the radius that gives it.
    doc.edit_feature(
        added.uid,
        &roll(json!({"unroll": "developed_length", "developed_length": 100})),
    )
    .unwrap();
    let (radius, angle, _) = rolled(&doc);
    assert!(close(radius * angle, 100.0), "{radius}");
    // A neutral radius of 55.
    doc.edit_feature(
        added.uid,
        &roll(json!({"unroll": "neutral_radius", "neutral_radius": 55})),
    )
    .unwrap();
    let (radius, angle, _) = rolled(&doc);
    assert!(close(radius, 55.0) && close(angle, FRAC_PI_2));
    // A full turn of the line alone opens by the thickness at the neutral
    // radius, 51.
    doc.edit_feature(added.uid, &roll(json!({"curves": ["c6"], "angle": TAU})))
        .unwrap();
    let state = doc.sheet_state_json(Some(body));
    let e = &state["charts"][0]["embedding"];
    let radius = e["neutral_radius"].as_f64().unwrap();
    let angle = e["angle_extent"].as_f64().unwrap();
    assert!(close(radius, 51.0), "{state}");
    assert!(close(angle, TAU - 2.0 / 51.0), "{state}");
    assert!(close(radius * angle, TAU * 51.0 - 2.0));
}

/// A plate 100 x 40 on the XY plane, its front at z 0 and its back at z 2.
fn plate() -> SheetState {
    let uid = FeatureUid(3);
    let mut region = rectangle(uid, 10, [0.0, 0.0], [100.0, 40.0]).unwrap();
    super::super::develop::orient(&mut region).unwrap();
    SheetState {
        schema: 2,
        algorithm: ALGORITHM_VERSION,
        body: BodyUid::new(uid, 0),
        owner: crate::ids::ComponentUid::ROOT,
        shape_generation: String::new(),
        rules: FeatureUid(1),
        rules_version: String::new(),
        panels: Vec::new(),
        charts: vec![SheetPatch {
            domain: SheetDomainRef::Panel(PanelId {
                feature: uid,
                slot: 0,
            }),
            regions: vec![region],
            embedding: SheetEmbedding::Plane {
                front_frame: SketchFrame::XY,
                front_to_back_sign: MaterialParity::Positive,
            },
        }],
        bends: Vec::new(),
        joins: Vec::new(),
        opened: Vec::new(),
        opened_panels: Vec::new(),
        lineage: Vec::new(),
        overlays: Vec::new(),
        gaps: Vec::new(),
        invalidated: None,
        blockers: Vec::new(),
        approximation: None,
    }
}

/// A joined roll's profile lies along a free straight edge of a flat face,
/// on its end face from one end of the edge to the other (mitcad#3216).
#[test]
fn a_joined_rolls_profile_runs_along_a_whole_edge() {
    let state = plate();
    // On the end face x = 100: at the front, within the thickness.
    for z in [0.0, 1.0, 2.0] {
        let (found, _) = edges_along(&state, 2.0, [100.0, 40.0, z], [100.0, 0.0, z]);
        assert_eq!(found.len(), 1, "{z}");
        let port = &found[0].port;
        assert!(close(port.width, 40.0) && close(port.m[0], 1.0) && close(port.n[2], 1.0));
    }
    // Along part of the edge: said so.
    let (found, partly) = edges_along(&state, 2.0, [100.0, 30.0, 0.0], [100.0, 10.0, 0.0]);
    assert!(found.is_empty() && partly);
    let error = edge_of(&state, 2.0, [100.0, 30.0, 0.0], [100.0, 10.0, 0.0])
        .err()
        .unwrap();
    assert!(error.contains("part of the sheet's edge"), "{error}");
    // Off the end face, or across it from the front to the back.
    for (a, b) in [
        ([100.0, 40.0, 3.0], [100.0, 0.0, 3.0]),
        ([101.0, 40.0, 0.0], [101.0, 0.0, 0.0]),
        ([100.0, 40.0, 0.0], [100.0, 0.0, 2.0]),
    ] {
        let error = edge_of(&state, 2.0, a, b).err().unwrap();
        assert!(error.contains("does not lie along"), "{error}");
    }
}

/// Where a joined roll goes (mitcad#3216): leaving the plate's edge x = 100
/// upwards (+z, towards the back), a quarter bend of radius 3 from the edge
/// (t 2: the front its outside, radius 5) ends at x 105, z 5, where the
/// roll drawn on the edge moves; leaving along +x it runs on tangent from
/// the plate, no bend, where it is drawn.
#[test]
fn a_joined_roll_starts_where_its_bend_ends() {
    let rules: SheetRulesDef<f64> = serde_json::from_value(json!({
        "thickness": 2, "bend_radius": 3, "allowance": {"type": "k_factor", "k": 0.5},
        "reference_side": "front",
        "bend_relief": {"type": "rectangular", "width": 2, "depth": 3},
        "corner_relief": {"type": "round", "width": 2, "depth": 3}}))
    .unwrap();
    let edge = || edge_of(&plate(), 2.0, [100.0, 40.0, 0.0], [100.0, 0.0, 0.0]).unwrap();
    // Up from the edge, its material towards the plate (-x) at the start.
    let up = placed(
        edge(),
        &rules,
        None,
        [0.0, 0.0, 1.0],
        [100.0, 40.0, 0.0],
        [98.0, 40.0, 0.0],
    )
    .unwrap();
    let metrics = up.metrics.as_ref().unwrap();
    assert!(close(metrics.angle, FRAC_PI_2) && close(metrics.radius, 3.0));
    assert!(close(metrics.allowance, 2.0 * PI));
    assert!(close(up.shift[0], 5.0) && close(up.shift[1], 0.0) && close(up.shift[2], 5.0));
    // Its own radius takes the rules' place.
    let own = placed(
        edge(),
        &rules,
        Some(1.0),
        [0.0, 0.0, 1.0],
        [100.0, 40.0, 0.0],
        [98.0, 40.0, 0.0],
    )
    .unwrap();
    assert!(close(own.shift[0], 3.0) && close(own.shift[2], 3.0));
    // On along the plate: a plain seam, the roll where it is drawn.
    let on = placed(
        edge(),
        &rules,
        None,
        [1.0, 0.0, 0.0],
        [100.0, 40.0, 0.0],
        [100.0, 40.0, 2.0],
    )
    .unwrap();
    assert!(on.metrics.is_none() && on.shift.iter().all(|v| v.abs() < 1e-12));
    // Its material on the other side of the profile: refused in words.
    let error = placed(
        edge(),
        &rules,
        None,
        [0.0, 0.0, 1.0],
        [100.0, 40.0, 0.0],
        [102.0, 40.0, 0.0],
    )
    .err()
    .unwrap();
    assert!(error.contains("flip the roll's side"), "{error}");
}

/// A roll along a path (mitcad#5243), the reporter's case on the mock
/// kernel: rules t 2, bend radius 3, K 0.5. The profile sketch on the YZ
/// plane (sketch u along -Z, v along +Y): a U channel whose section in the
/// path's coordinates (a along +Y, the path's left; b along +Z) runs from
/// the flange tip (0, 15) to (-20, 15), down the web to (-20, -15) and out
/// to (0, -15); the material on its right, outside the channel, so the
/// web lies from a = -22 to -20 and its corners bend at 3 inside. The path
/// on the XY plane leaves the origin along +X: a line of 100, a quarter arc
/// to the left of radius 200 about (100, 200), a line of 100 along +Y. The
/// web is at the arc's outside: the section lies 200 (the flange tips) to
/// 222 (the web's back) from the arc's axis.
struct PathCase {
    doc: Document<MockKernel>,
    rules: String,
    profile: String,
    path: String,
}

fn path_case(section: serde_json::Value, path: serde_json::Value) -> PathCase {
    let mut doc = Document::new(MockKernel::default());
    let rules = doc
        .add_feature(
            &def(
                json!({"type": "sheet_rules", "thickness": 2, "bend_radius": 3,
                "allowance": {"type": "k_factor", "k": 0.5}, "reference_side": "front",
                "bend_relief": {"type": "rectangular", "width": 2, "depth": 3},
                "corner_relief": {"type": "round", "width": 2, "depth": 3}}),
            ),
            None,
        )
        .unwrap();
    let profile = doc
        .add_feature(
            &def(json!({"type": "sketch", "plane": "yz", "entities": section})),
            None,
        )
        .unwrap();
    let route = doc
        .add_feature(
            &def(json!({"type": "sketch", "plane": "xy", "entities": path})),
            None,
        )
        .unwrap();
    PathCase {
        doc,
        rules: rules.uid.to_string(),
        profile: profile.uid.to_string(),
        path: route.uid.to_string(),
    }
}

/// The U channel's profile: sketch (u, v) is the section's (-b, a).
fn u_channel() -> serde_json::Value {
    json!([{"id": "p1", "type": "point", "at": [-15, 0]},
           {"id": "p2", "type": "point", "at": [-15, -20]},
           {"id": "p3", "type": "point", "at": [15, -20]},
           {"id": "p4", "type": "point", "at": [15, 0]},
           {"id": "c5", "type": "line", "start": "p1", "end": "p2"},
           {"id": "c6", "type": "line", "start": "p2", "end": "p3"},
           {"id": "c7", "type": "line", "start": "p3", "end": "p4"}])
}

/// Line, quarter arc to the left of radius 200, line.
fn line_arc_line() -> serde_json::Value {
    json!([{"id": "p1", "type": "point", "at": [0, 0]},
           {"id": "p2", "type": "point", "at": [100, 0]},
           {"id": "c3", "type": "line", "start": "p1", "end": "p2"},
           {"id": "p4", "type": "point", "at": [100, 200]},
           {"id": "p5", "type": "point", "at": [300, 200]},
           {"id": "c6", "type": "arc", "center": "p4", "start": "p2", "end": "p5"},
           {"id": "p7", "type": "point", "at": [300, 300]},
           {"id": "c8", "type": "line", "start": "p5", "end": "p7"}])
}

impl PathCase {
    fn roll(&self, curves: &[&str], path: &[&str], extra: serde_json::Value) -> serde_json::Value {
        let mut d = json!({"type": "sheet_contour_roll", "rules": self.rules,
                           "sketch": self.profile, "curves": curves,
                           "path": {"sketch": self.path, "curves": path}});
        for (k, v) in extra.as_object().unwrap() {
            d[k] = v.clone();
        }
        d
    }

    /// The roll's chart: its runs and the blank's width.
    fn rolled(&self, uid: FeatureUid) -> (Vec<serde_json::Value>, f64) {
        let state = self
            .doc
            .sheet_state_json(Some(crate::ids::BodyUid::new(uid, 0)));
        assert_eq!(state["status"], "valid", "{state}");
        assert_eq!(state["charts"].as_array().unwrap().len(), 1, "{state}");
        let e = &state["charts"][0]["embedding"];
        assert_eq!(e["type"], "rolled", "{state}");
        let pieces = e["pieces"].as_array().unwrap();
        let width = pieces.last().unwrap()["to"].as_f64().unwrap();
        (e["path"].as_array().unwrap().clone(), width)
    }
}

/// The reporter's case: one sheet, one blank whose length is the straight
/// runs plus the arc at the neutral radius of the unroll method.
#[test]
fn a_u_channel_runs_along_a_path_of_line_arc_line() {
    let mut case = path_case(u_channel(), line_arc_line());
    let curves = ["c5", "c6", "c7"];
    let path = ["c3", "c6", "c8"];
    let added = case
        .doc
        .add_feature(
            &def(case.roll(
                &curves,
                &path,
                json!({"unroll": "section_k_factor", "section_k_factor": 0.85}),
            )),
            None,
        )
        .unwrap();
    assert_eq!(case.doc.bodies().len(), 1);
    let (runs, width) = case.rolled(added.uid);
    // Across: 17 + 24 + 17 of the lines, two quarter bends at 3 + 0.5 t.
    assert!(close(width, 58.0 + 4.0 * PI), "{width}");
    assert_eq!(runs.len(), 3);
    let (inside, outside) = (200.0, 222.0);
    let arc = &runs[1];
    assert!(close(arc["inside"].as_f64().unwrap(), inside), "{arc}");
    assert!(close(arc["outside"].as_f64().unwrap(), outside), "{arc}");
    assert!(close(arc["turn"].as_f64().unwrap(), FRAC_PI_2), "{arc}");
    // Section K 0.85: 0.85 of the section's radial depth from the inside.
    let neutral = inside + 0.85 * (outside - inside);
    assert!(
        close(arc["neutral_radius"].as_f64().unwrap(), neutral),
        "{arc}"
    );
    let length = runs[2]["to"].as_f64().unwrap();
    assert!(
        close(length, 100.0 + 100.0 + FRAC_PI_2 * neutral),
        "{length}"
    );
    // The section's start and the arc's start along the blank.
    assert!(close(runs[0]["to"].as_f64().unwrap(), 100.0));
    assert!(close(runs[1]["from"].as_f64().unwrap(), 100.0));
    // Section K-Factor without a value: 0.85 too.
    case.doc
        .edit_feature(
            added.uid,
            &def(case.roll(&curves, &path, json!({"unroll": "section_k_factor"}))),
        )
        .unwrap();
    let (runs, _) = case.rolled(added.uid);
    assert!(close(runs[1]["neutral_radius"].as_f64().unwrap(), neutral));
    // The K-factor: the mean distance from the arc's axis of the neutral
    // line, 200 - a: the flanges' middles 208.5, the web's neutral line
    // 221 (K 0.5 from its front at 220), the bends' neutral arcs of radius
    // 4 about a = -17 at a mean of 217 + 8/π.
    case.doc
        .edit_feature(added.uid, &def(case.roll(&curves, &path, json!({}))))
        .unwrap();
    let (runs, width) = case.rolled(added.uid);
    let moment = 2.0 * 17.0 * 208.5 + 24.0 * 221.0 + 4.0 * PI * (217.0 + 8.0 / PI);
    assert!(
        close(runs[1]["neutral_radius"].as_f64().unwrap(), moment / width),
        "{}",
        runs[1]
    );
    // A developed length: the arc takes what the lines leave.
    case.doc
        .edit_feature(
            added.uid,
            &def(case.roll(
                &curves,
                &path,
                json!({"unroll": "developed_length", "developed_length": 550}),
            )),
        )
        .unwrap();
    let (runs, _) = case.rolled(added.uid);
    assert!(close(runs[2]["to"].as_f64().unwrap(), 550.0), "{}", runs[2]);
    assert!(close(
        runs[1]["neutral_radius"].as_f64().unwrap(),
        350.0 / FRAC_PI_2
    ));
    // The path picked from its other end runs from the profile's plane.
    case.doc
        .edit_feature(
            added.uid,
            &def(case.roll(&curves, &["c8", "c6", "c3"], json!({}))),
        )
        .unwrap();
    let (reversed, _) = case.rolled(added.uid);
    assert!(close(reversed[0]["to"].as_f64().unwrap(), 100.0));
    assert!(reversed[1]["turn"].as_f64().unwrap() > 0.0);
}

/// An L section (the top flange and the web) along the same path: the
/// section from 200 to 222 from the arc's axis again.
#[test]
fn an_l_section_runs_along_a_path() {
    let section = json!([{"id": "p1", "type": "point", "at": [-15, 0]},
                         {"id": "p2", "type": "point", "at": [-15, -20]},
                         {"id": "p3", "type": "point", "at": [15, -20]},
                         {"id": "c5", "type": "line", "start": "p1", "end": "p2"},
                         {"id": "c6", "type": "line", "start": "p2", "end": "p3"}]);
    let mut case = path_case(section, line_arc_line());
    let added = case
        .doc
        .add_feature(
            &def(case.roll(
                &["c5", "c6"],
                &["c3", "c6", "c8"],
                json!({"unroll": "section_k_factor", "section_k_factor": 0.9}),
            )),
            None,
        )
        .unwrap();
    let (runs, width) = case.rolled(added.uid);
    // 17 of the flange, the web 27 from its bend to the end, one bend.
    assert!(close(width, 44.0 + 2.0 * PI), "{width}");
    let neutral = 200.0 + 0.9 * 22.0;
    assert!(close(runs[1]["neutral_radius"].as_f64().unwrap(), neutral));
    assert!(close(
        runs[2]["to"].as_f64().unwrap(),
        200.0 + FRAC_PI_2 * neutral
    ));
}

/// A path with two arcs, to the left and then to the right (an S): one
/// sheet, each arc at its own neutral radius by one K; a sharp corner in
/// the path, a path off the profile's plane and the Neutral Radius method
/// along a path are refused in words.
#[test]
fn a_path_of_two_arcs_rolls_each_about_its_centre() {
    let path = json!([{"id": "p1", "type": "point", "at": [0, 0]},
                      {"id": "p2", "type": "point", "at": [100, 0]},
                      {"id": "c3", "type": "line", "start": "p1", "end": "p2"},
                      {"id": "p4", "type": "point", "at": [100, 200]},
                      {"id": "p5", "type": "point", "at": [300, 200]},
                      {"id": "c6", "type": "arc", "center": "p4", "start": "p2", "end": "p5"},
                      {"id": "p7", "type": "point", "at": [450, 200]},
                      {"id": "p8", "type": "point", "at": [450, 350]},
                      {"id": "c9", "type": "arc", "center": "p7", "start": "p8", "end": "p5"},
                      {"id": "p10", "type": "point", "at": [550, 350]},
                      {"id": "c11", "type": "line", "start": "p8", "end": "p10"},
                      {"id": "p12", "type": "point", "at": [100, 100]},
                      {"id": "c13", "type": "line", "start": "p2", "end": "p12"},
                      {"id": "p14", "type": "point", "at": [10, 50]},
                      {"id": "p15", "type": "point", "at": [100, 50]},
                      {"id": "c16", "type": "line", "start": "p14", "end": "p15"}]);
    let mut case = path_case(u_channel(), path);
    let curves = ["c5", "c6", "c7"];
    let added = case
        .doc
        .add_feature(
            &def(case.roll(
                &curves,
                &["c3", "c6", "c9", "c11"],
                json!({"unroll": "section_k_factor"}),
            )),
            None,
        )
        .unwrap();
    assert_eq!(case.doc.bodies().len(), 1);
    let (runs, _) = case.rolled(added.uid);
    assert_eq!(runs.len(), 4);
    // To the right about (450, 200): the web nearest its axis, the
    // section from 150 - 22 = 128 to 150.
    let right = &runs[2];
    assert!(right["turn"].as_f64().unwrap() < 0.0, "{right}");
    assert!(close(right["inside"].as_f64().unwrap(), 128.0), "{right}");
    assert!(close(right["outside"].as_f64().unwrap(), 150.0), "{right}");
    let (first, second) = (200.0 + 0.85 * 22.0, 128.0 + 0.85 * 22.0);
    assert!(close(right["neutral_radius"].as_f64().unwrap(), second));
    assert!(close(
        runs[3]["to"].as_f64().unwrap(),
        200.0 + FRAC_PI_2 * (first + second)
    ));
    // The feature's checks refuse the edit itself; what the path's geometry
    // refuses fails the roll's recompute, its status carrying the words.
    let refused = |case: &mut PathCase, path: &[&str], extra: serde_json::Value, words: &str| {
        let roll = def(case.roll(&curves, path, extra));
        let error = match case.doc.edit_feature(added.uid, &roll) {
            Err(error) => error.to_string(),
            Ok(_) => case
                .doc
                .status(added.uid)
                .and_then(|status| status.error())
                .unwrap_or_default()
                .to_string(),
        };
        assert!(error.contains(words), "{error}");
    };
    // A sharp corner between the first line and the line square to it.
    refused(
        &mut case,
        &["c3", "c13"],
        json!({}),
        "the path turns a sharp corner where its curves 1 and 2 meet",
    );
    // A path whose ends both lie off the profile's plane.
    refused(
        &mut case,
        &["c16"],
        json!({}),
        "the path does not start on the profile's plane",
    );
    refused(
        &mut case,
        &["c3"],
        json!({"unroll": "neutral_radius", "neutral_radius": 50}),
        "each arc of a path has its own radius",
    );
}

/// Section K-Factor on a roll about an axis (mitcad#5243): the line 50
/// from the axis and its thickness to 52, K 0.85: 51.7.
#[test]
fn the_section_k_factor_places_an_axis_rolls_neutral_radius() {
    let mut doc = Document::new(MockKernel::default());
    let rules = doc
        .add_feature(
            &def(
                json!({"type": "sheet_rules", "thickness": 2, "bend_radius": 3,
                "allowance": {"type": "k_factor", "k": 0.5}, "reference_side": "front",
                "bend_relief": {"type": "rectangular", "width": 2, "depth": 3},
                "corner_relief": {"type": "round", "width": 2, "depth": 3}}),
            ),
            None,
        )
        .unwrap();
    let sketch = doc
        .add_feature(
            &def(json!({"type": "sketch", "plane": "xy",
               "entities": [{"id": "p1", "type": "point", "at": [0, 0]},
                            {"id": "p2", "type": "point", "at": [0, 40]},
                            {"id": "c3", "type": "line", "start": "p1", "end": "p2"},
                            {"id": "p4", "type": "point", "at": [50, 0]},
                            {"id": "p5", "type": "point", "at": [50, 40]},
                            {"id": "c6", "type": "line", "start": "p4", "end": "p5"}]})),
            None,
        )
        .unwrap();
    let added = doc
        .add_feature(
            &def(
                json!({"type": "sheet_contour_roll", "rules": rules.uid.to_string(),
                        "sketch": sketch.uid.to_string(), "curves": ["c6"], "axis": "c3",
                        "angle": FRAC_PI_2, "unroll": "section_k_factor"}),
            ),
            None,
        )
        .unwrap();
    let state = doc.sheet_state_json(Some(crate::ids::BodyUid::new(added.uid, 0)));
    let e = &state["charts"][0]["embedding"];
    assert!(e.get("path").is_none(), "{state}");
    let radius = e["neutral_radius"].as_f64().unwrap();
    assert!(close(radius, 50.0 + 0.85 * 2.0), "{radius}");
}

/// A flat region of a roll (mitcad#5356): a line of the profile at right
/// angles to the axis turns in one plane, its front and its back planes
/// across the axis. A sketch on either cuts towards the other; one between
/// them or in another plane is refused.
#[test]
fn a_sketch_on_a_flat_region_cuts_through_it() {
    // A line from r 20 out to r 60 at h 0 about the y axis, the material
    // on its right (-h): the front at y 0, the back at y -2.
    let r = RolledEmbedding {
        centre: [0.0; 3],
        axis: [0.0, 1.0, 0.0],
        radial_start: [1.0, 0.0, 0.0],
        angular_direction: [0.0, 0.0, 1.0],
        angle_extent: FRAC_PI_2,
        neutral_radius: 40.0,
        pieces: vec![RolledPiece {
            start: [20.0, 0.0],
            end: [60.0, 0.0],
            centre: None,
            sweep: 0.0,
            from: 0.0,
            to: 40.0,
        }],
        material_left: false,
        k_factor: 0.5,
        path: Vec::new(),
    };
    let frame = |y: f64| SketchFrame {
        origin: [5.0, y, 7.0],
        x_axis: [1.0, 0.0, 0.0],
        y_axis: [0.0, 0.0, 1.0],
    };
    assert_eq!(flat_side(&r, &frame(0.0), 2.0), Some([0.0, -1.0, 0.0]));
    assert_eq!(flat_side(&r, &frame(-2.0), 2.0), Some([0.0, 1.0, 0.0]));
    assert_eq!(flat_side(&r, &frame(-1.0), 2.0), None);
    assert_eq!(flat_side(&r, &SketchFrame::XY, 2.0), None);
    // A line along the axis turns into a cylinder: no flat region.
    let cylinder = RolledEmbedding {
        pieces: vec![RolledPiece {
            start: [50.0, 0.0],
            end: [50.0, 40.0],
            centre: None,
            sweep: 0.0,
            from: 0.0,
            to: 40.0,
        }],
        ..r
    };
    assert_eq!(flat_side(&cylinder, &frame(0.0), 2.0), None);
}

/// The faces of a roll's body named after the front's and the back's
/// curves of its section pick its panel (mitcad#5356: Sheet Cut's Face and
/// the Flat Pattern's Fixed Face take them); the line across the
/// profile's end is a wall, no surface.
#[test]
fn a_rolls_front_and_back_faces_pick_its_panel() {
    let mut doc = Document::new(MockKernel::default());
    let rules = doc
        .add_feature(
            &def(
                json!({"type": "sheet_rules", "thickness": 2, "bend_radius": 3,
                "allowance": {"type": "k_factor", "k": 0.5}, "reference_side": "front",
                "bend_relief": {"type": "rectangular", "width": 2, "depth": 3},
                "corner_relief": {"type": "round", "width": 2, "depth": 3}}),
            ),
            None,
        )
        .unwrap();
    let sketch = doc
        .add_feature(
            &def(json!({"type": "sketch", "plane": "xy",
               "entities": [{"id": "p1", "type": "point", "at": [0, 0]},
                            {"id": "p2", "type": "point", "at": [0, 40]},
                            {"id": "c3", "type": "line", "start": "p1", "end": "p2"},
                            {"id": "p4", "type": "point", "at": [50, 0]},
                            {"id": "p5", "type": "point", "at": [50, 40]},
                            {"id": "c6", "type": "line", "start": "p4", "end": "p5"}]})),
            None,
        )
        .unwrap();
    let added = doc
        .add_feature(
            &def(
                json!({"type": "sheet_contour_roll", "rules": rules.uid.to_string(),
                        "sketch": sketch.uid.to_string(), "curves": ["c6"], "axis": "c3",
                        "angle": FRAC_PI_2}),
            ),
            None,
        )
        .unwrap();
    let body = crate::ids::BodyUid::new(added.uid, 0);
    // One line: c1 the front, c2 across its end, c3 the back, c4 across
    // its start.
    for k in [1, 3] {
        let face = format!("{}:side(c{k})", added.uid);
        let answer = doc
            .sheet_reference_json(body, Some(&face), None, None)
            .unwrap();
        assert_eq!(answer["domain"]["kind"], "panel", "{answer}");
        assert_eq!(
            answer["domain"]["id"]["feature"],
            json!(added.uid),
            "{answer}"
        );
        assert_eq!(answer["domain"]["id"]["slot"], 0, "{answer}");
    }
    for k in [2, 4] {
        let face = format!("{}:side(c{k})", added.uid);
        assert!(
            doc.sheet_reference_json(body, Some(&face), None, None)
                .is_err(),
            "{face}"
        );
    }
}

/// A curved region of a roll (mitcad#5373): a line of the profile along
/// the axis turns into a cylinder, one slanted to it into a cone. A plane
/// touching its front or its back along one of its lines within the turn,
/// or the face itself, wraps a cut onto it, sunk towards the other
/// surface; a plane between them, past the turn or across the axis does
/// not.
#[test]
fn a_sketch_touching_a_curved_region_wraps_onto_it() {
    use crate::developed::{DevelopedSurface, Development};
    // The line r 50 from h 0 to 40, the material on its right (outwards):
    // the front r 50, the back r 52.
    let cylinder = RolledEmbedding {
        centre: [0.0; 3],
        axis: [0.0, 1.0, 0.0],
        radial_start: [1.0, 0.0, 0.0],
        angular_direction: [0.0, 0.0, 1.0],
        angle_extent: FRAC_PI_2,
        neutral_radius: 51.0,
        pieces: vec![RolledPiece {
            start: [50.0, 0.0],
            end: [50.0, 40.0],
            centre: None,
            sweep: 0.0,
            from: 0.0,
            to: 40.0,
        }],
        material_left: false,
        k_factor: 0.5,
        path: Vec::new(),
    };
    let touching = |radius: f64, phi: f64| {
        let (sin, cos) = f64::sin_cos(phi);
        SketchFrame {
            origin: [radius * cos, 10.0, radius * sin],
            x_axis: [-sin, 0.0, cos],
            y_axis: [0.0, 1.0, 0.0],
        }
    };
    let front = curved_side(&cylinder, &touching(50.0, PI / 6.0), None, 2.0).unwrap();
    assert_eq!(
        front.development.surface,
        DevelopedSurface::Cylinder { radius: 50.0 }
    );
    assert!(front.development.internal, "sunk outwards, to the back");
    let back = curved_side(&cylinder, &touching(52.0, PI / 6.0), None, 2.0).unwrap();
    assert_eq!(
        back.development.surface,
        DevelopedSurface::Cylinder { radius: 52.0 }
    );
    assert!(!back.development.internal, "sunk inwards, to the front");
    assert!(curved_side(&cylinder, &touching(51.0, PI / 6.0), None, 2.0).is_none());
    assert!(curved_side(&cylinder, &touching(50.0, 2.0), None, 2.0).is_none());
    assert!(curved_side(&cylinder, &SketchFrame::XY, None, 2.0).is_none());
    // A sketch on the cylindrical face itself.
    let face = Development::cylinder([0.0, 5.0, 0.0], [0.0, -1.0, 0.0], 52.0, true);
    let on_face = curved_side(&cylinder, &SketchFrame::XY, Some(&face), 2.0).unwrap();
    assert!(!on_face.development.internal);
    let other = Development::cylinder([0.0, 5.0, 0.0], [0.0, 1.0, 0.0], 51.0, false);
    assert!(curved_side(&cylinder, &SketchFrame::XY, Some(&other), 2.0).is_none());

    // The line from (40, 0) to (52, 16), the material on its right (out
    // and down, along (0.8, -0.6)): a cone of half angle atan(3/4) whose
    // apex is at h -160/3. The plane touching it along its line at 0
    // degrees, its origin 10 up the line at (46, 8), x across the roll and
    // y up the line, is the cone's development laid against it there.
    let cone = RolledEmbedding {
        pieces: vec![RolledPiece {
            start: [40.0, 0.0],
            end: [52.0, 16.0],
            centre: None,
            sweep: 0.0,
            from: 0.0,
            to: 20.0,
        }],
        ..cylinder
    };
    let frame = SketchFrame {
        origin: [46.0, 8.0, 0.0],
        x_axis: [0.0, 0.0, 1.0],
        y_axis: [0.6, 0.8, 0.0],
    };
    let side = curved_side(&cone, &frame, None, 2.0).unwrap();
    let d = &side.development;
    let DevelopedSurface::Cone { half_angle } = d.surface else {
        panic!("{:?}", d.surface);
    };
    assert!(close(half_angle, 0.75_f64.atan()), "{half_angle}");
    assert!(close(d.origin[1], -160.0 / 3.0), "{:?}", d.origin);
    assert!(d.internal, "sunk outwards along the cone's normal");
    let at = |p: [f64; 2]| d.point(p);
    let o = at([0.0, 0.0]);
    assert!(
        (0..3).all(|i| (o[i] - frame.origin[i]).abs() <= 1e-9),
        "{o:?}"
    );
    // Up its line the plane and the cone agree; across it the point lies
    // on the cone, as far round it as the development says.
    let up = at([0.0, 5.0]);
    assert!(
        (0..3).all(|i| (up[i] - [49.0, 12.0, 0.0][i]).abs() <= 1e-9),
        "{up:?}"
    );
    for p in [[3.0, 0.0], [-4.0, 2.0], [2.5, -6.0]] {
        let q = at(p);
        let r = q[0].hypot(q[2]);
        assert!((r - (40.0 + 0.75 * q[1])).abs() <= 1e-9, "{p:?} {q:?}");
    }
    // The back cone, 2 along the normal: its apex 2 / sin(half angle) =
    // 10/3 lower.
    let back = SketchFrame {
        origin: [47.6, 6.8, 0.0],
        ..frame
    };
    let side = curved_side(&cone, &back, None, 2.0).unwrap();
    assert!(close(side.development.origin[1], -170.0 / 3.0));
    assert!(!side.development.internal);
}

/// The U channel along line, arc, line (Section K-Factor 0.85) laid flat
/// (mitcad#5719): a blank of 543.533 x 70.566 whose path arc runs from 100
/// to 443.533 along it, the faces of the developed solid divided at the
/// arc's limits and at the section's two bends, so that each straight and
/// bent region is a face of its own.
#[test]
fn a_path_rolls_flat_pattern_has_a_face_for_each_straight_and_bent_region() {
    let mut case = path_case(u_channel(), line_arc_line());
    let added = case
        .doc
        .add_feature(
            &def(case.roll(
                &["c5", "c6", "c7"],
                &["c3", "c6", "c8"],
                json!({"unroll": "section_k_factor", "section_k_factor": 0.85}),
            )),
            None,
        )
        .unwrap();
    let body = crate::ids::BodyUid::new(added.uid, 0);
    // The blank as a drawing's Flat Pattern view and the cut sheet take it:
    // with the body's settings, a new item's while it has none.
    let outcome = case.doc.developed_flat_pattern(body).unwrap();
    let pattern = match &*outcome {
        Ok(pattern) => pattern,
        Err(failure) => panic!("{:?}", failure.diagnostics),
    };
    let neutral = 200.0 + 0.85 * 22.0;
    let (length, width) = (200.0 + FRAC_PI_2 * neutral, 58.0 + 4.0 * PI);
    assert!((length - 543.533).abs() < 1e-3);
    assert!((width - 70.566).abs() < 1e-3);
    let (lo, hi) = pattern.bounds().unwrap();
    assert!(close(hi[0] - lo[0], length), "{lo:?} {hi:?}");
    assert!(close(hi[1] - lo[1], width), "{lo:?} {hi:?}");
    let drawn = pattern.drawn_tangents();
    // Across the blank: the path arc's limits (the same places from either
    // end, however the blank is seen).
    let mut across: Vec<f64> = drawn
        .iter()
        .filter(|l| close(l.start[0], l.end[0]))
        .map(|l| {
            assert!(close((l.end[1] - l.start[1]).abs(), width), "{l:?}");
            l.start[0] - lo[0]
        })
        .collect();
    across.sort_by(f64::total_cmp);
    assert_eq!(across.len(), 2, "{drawn:?}");
    assert!(close(across[0], 100.0) && close(across[1], 100.0 + FRAC_PI_2 * neutral));
    // Along it: the section's two bends, each from 17 of the flange's line.
    let mut along: Vec<f64> = drawn
        .iter()
        .filter(|l| close(l.start[1], l.end[1]))
        .map(|l| {
            assert!(close((l.end[0] - l.start[0]).abs(), length), "{l:?}");
            l.start[1] - lo[1]
        })
        .collect();
    along.sort_by(f64::total_cmp);
    let bends = [17.0, 17.0 + 2.0 * PI, 41.0 + 2.0 * PI, 41.0 + 4.0 * PI];
    assert_eq!(along.len(), bends.len(), "{drawn:?}");
    for (at, expected) in along.iter().zip(bends) {
        assert!(close(*at, expected), "{along:?}");
    }
    assert_eq!(drawn.len(), 6, "{drawn:?}");
    // The developed solid's front and back of the roll's panel in pieces.
    let faces: Vec<String> = pattern
        .solid
        .faces
        .iter()
        .map(ToString::to_string)
        .collect();
    for role in ["sheet_front", "sheet_back"] {
        for piece in ["#0", "#1"] {
            let name = format!("{}:{role}(0){piece}", added.uid);
            assert!(faces.contains(&name), "{name}: {faces:?}");
        }
    }
    // Blank size, thickness and area as before.
    assert!(close(pattern.thickness, 2.0));
    assert!(close(pattern.area, length * width), "{}", pattern.area);
}

/// Whether the feature succeeded.
fn succeeded(doc: &Document<MockKernel>, uid: FeatureUid) {
    let status = doc.status(uid);
    assert!(status.is_some_and(|s| s.is_ok()), "{status:?}");
}

/// The sizes of a body's box, smallest first.
fn extents(doc: &Document<MockKernel>, body: crate::ids::BodyUid) -> [f64; 3] {
    let bounds = doc.body_shape(body).unwrap().bounds.unwrap();
    let mut sizes: [f64; 3] = std::array::from_fn(|i| bounds.max[i] - bounds.min[i]);
    sizes.sort_by(f64::total_cmp);
    sizes
}

/// Unfold with no bends lays a Contour Roll flat whole and Refold gives the
/// rolled body back as it was (mitcad#5719): along a path and about an
/// axis, through undo, redo and a reopened design; an Unfold with bends is
/// refused in words.
#[test]
fn a_contour_roll_unfolds_whole_and_refolds_as_it_was() {
    // Along the path: the blank 543.533 x 70.566, 2 thick.
    let mut case = path_case(u_channel(), line_arc_line());
    let roll = case
        .doc
        .add_feature(
            &def(case.roll(
                &["c5", "c6", "c7"],
                &["c3", "c6", "c8"],
                json!({"unroll": "section_k_factor", "section_k_factor": 0.85}),
            )),
            None,
        )
        .unwrap()
        .uid;
    let neutral = 200.0 + 0.85 * 22.0;
    let length = 200.0 + FRAC_PI_2 * neutral;
    unfold_and_refold(&mut case.doc, roll, [2.0, 58.0 + 4.0 * PI, length]);

    // About an axis: a line 50 from it, 40 long, a quarter turn at the
    // neutral radius 51 (K 0.5, 2 thick).
    let mut doc = Document::new(MockKernel::default());
    let rules = doc
        .add_feature(
            &def(
                json!({"type": "sheet_rules", "thickness": 2, "bend_radius": 3,
                "allowance": {"type": "k_factor", "k": 0.5}, "reference_side": "front",
                "bend_relief": {"type": "rectangular", "width": 2, "depth": 3},
                "corner_relief": {"type": "round", "width": 2, "depth": 3}}),
            ),
            None,
        )
        .unwrap();
    let sketch = doc
        .add_feature(
            &def(json!({"type": "sketch", "plane": "xy",
               "entities": [{"id": "p1", "type": "point", "at": [0, 0]},
                            {"id": "p2", "type": "point", "at": [0, 40]},
                            {"id": "c3", "type": "line", "start": "p1", "end": "p2"},
                            {"id": "p4", "type": "point", "at": [50, 0]},
                            {"id": "p5", "type": "point", "at": [50, 40]},
                            {"id": "c6", "type": "line", "start": "p4", "end": "p5"}]})),
            None,
        )
        .unwrap();
    let roll = doc
        .add_feature(
            &def(
                json!({"type": "sheet_contour_roll", "rules": rules.uid.to_string(),
                        "sketch": sketch.uid.to_string(), "curves": ["c6"], "axis": "c3",
                        "angle": FRAC_PI_2}),
            ),
            None,
        )
        .unwrap()
        .uid;
    unfold_and_refold(&mut doc, roll, [2.0, 40.0, 51.0 * FRAC_PI_2]);
}

/// The Unfold of the roll `roll` with no bends and its Refold: the flat
/// body's box `flat` (smallest first), the roll's body and chart back
/// after the Refold, undo, redo and a reopened design; Bends refused.
fn unfold_and_refold(doc: &mut Document<MockKernel>, roll: FeatureUid, flat: [f64; 3]) {
    let body = crate::ids::BodyUid::new(roll, 0);
    let rolled_shape = doc.body_shape(body).unwrap().history.clone();
    let rolled = doc.sheet_state_json(Some(body));
    assert_eq!(
        rolled["charts"][0]["embedding"]["type"], "rolled",
        "{rolled}"
    );
    let unfold = doc
        .add_feature(
            &def(json!({"type": "sheet_unfold", "body": body,
                        "stationary": {"feature": roll, "slot": 0}, "bends": []})),
            None,
        )
        .unwrap()
        .uid;
    succeeded(doc, unfold);
    let laid = doc.sheet_state_json(Some(body));
    assert_eq!(laid["status"], "valid", "{laid}");
    assert_eq!(laid["charts"][0]["embedding"]["type"], "plane", "{laid}");
    // The blank's material as the roll's chart: its developed lengths.
    assert_eq!(laid["charts"][0]["regions"], rolled["charts"][0]["regions"]);
    let sizes = extents(doc, body);
    for (size, expected) in sizes.iter().zip(flat) {
        assert!((size - expected).abs() < 1e-6, "{sizes:?} {flat:?}");
    }
    let refold = doc
        .add_feature(
            &def(json!({"type": "sheet_refold", "body": body, "unfold": unfold})),
            None,
        )
        .unwrap()
        .uid;
    succeeded(doc, refold);
    let back = doc.sheet_state_json(Some(body));
    assert_eq!(back["status"], "valid", "{back}");
    assert_eq!(
        back["charts"][0]["embedding"],
        rolled["charts"][0]["embedding"]
    );
    assert_eq!(back["charts"][0]["regions"], rolled["charts"][0]["regions"]);
    assert_eq!(doc.body_shape(body).unwrap().history, rolled_shape);
    // Undo takes the Refold away, redo gives it back.
    doc.undo();
    let undone = doc.sheet_state_json(Some(body));
    assert_eq!(
        undone["charts"][0]["embedding"]["type"], "plane",
        "{undone}"
    );
    doc.redo();
    assert_eq!(doc.body_shape(body).unwrap().history, rolled_shape);
    // Reopened, the same.
    let text = doc.to_json();
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.recompute();
    succeeded(&opened, refold);
    let reopened = opened.sheet_state_json(Some(body));
    assert_eq!(
        reopened["charts"][0]["embedding"],
        rolled["charts"][0]["embedding"]
    );
    assert_eq!(opened.body_shape(body).unwrap().history, rolled_shape);
    // An Unfold with bends: the roll is opened whole.
    let refused = doc
        .add_feature(
            &def(json!({"type": "sheet_unfold", "body": body,
                        "stationary": {"feature": roll, "slot": 0},
                        "bends": [{"feature": roll, "slot": 0}]})),
            None,
        )
        .unwrap()
        .uid;
    let error = doc
        .status(refused)
        .and_then(|s| s.error())
        .unwrap_or_default()
        .to_string();
    assert!(
        error.contains("a contour roll is unfolded whole"),
        "{error}"
    );
}
