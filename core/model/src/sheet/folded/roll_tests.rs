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
        opened: Vec::new(),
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
        opened: Vec::new(),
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
    // An Unfold of a bend that is no arc of the roll is refused in words
    // (mitcad#5722: the roll's arcs are its bends).
    let refused = doc
        .add_feature(
            &def(json!({"type": "sheet_unfold", "body": body,
                        "stationary": {"feature": roll, "slot": 0},
                        "bends": [{"feature": roll, "slot": 9}]})),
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
        error.contains("is not an arc of this contour roll"),
        "{error}"
    );
}

/// The roll's chart in the sheet's state (mitcad#5722).
fn embedding(doc: &Document<MockKernel>, body: crate::ids::BodyUid) -> RolledEmbedding {
    let state = doc.sheet_state_json(Some(body));
    assert_eq!(state["status"], "valid", "{state}");
    assert_eq!(state["charts"][0]["embedding"]["type"], "rolled", "{state}");
    serde_json::from_value(state["charts"][0]["embedding"].clone()).unwrap()
}

/// Adds an Unfold of the arcs `slots` of the roll `roll` (mitcad#5722),
/// which succeeds.
fn open_arcs(doc: &mut Document<MockKernel>, roll: FeatureUid, slots: &[u32]) -> FeatureUid {
    let bends: Vec<serde_json::Value> = slots
        .iter()
        .map(|slot| json!({"feature": roll, "slot": slot}))
        .collect();
    let uid = doc
        .add_feature(
            &def(
                json!({"type": "sheet_unfold", "body": crate::ids::BodyUid::new(roll, 0),
                        "stationary": {"feature": roll, "slot": 0}, "bends": bends}),
            ),
            None,
        )
        .unwrap()
        .uid;
    succeeded(doc, uid);
    uid
}

/// Adds a Refold of the arcs `slots` (none: all) the Unfold `unfold` of the
/// roll `roll` opened (mitcad#5722), which succeeds.
fn roll_back(doc: &mut Document<MockKernel>, roll: FeatureUid, unfold: FeatureUid, slots: &[u32]) {
    let mut d = json!({"type": "sheet_refold", "body": crate::ids::BodyUid::new(roll, 0),
                       "unfold": unfold});
    if !slots.is_empty() {
        d["bends"] = slots
            .iter()
            .map(|slot| json!({"feature": roll, "slot": slot}))
            .collect();
    }
    let uid = doc.add_feature(&def(d), None).unwrap().uid;
    succeeded(doc, uid);
}

/// A Flat Pattern's bounds and number of tangent lines drawn.
type Flat = (([f64; 2], [f64; 2]), usize);

/// Two Flat Patterns of the same blank: the same bounds and tangent lines.
fn same_flat(a: Flat, b: Flat) {
    let ((alo, ahi), an) = a;
    let ((blo, bhi), bn) = b;
    assert_eq!(an, bn);
    for i in 0..2 {
        assert!(
            close(alo[i], blo[i]) && close(ahi[i], bhi[i]),
            "{a:?} {b:?}"
        );
    }
}

/// The path of the roll's newest sweep: its curves' names and ends.
fn swept(doc: &Document<MockKernel>, roll: FeatureUid) -> Vec<(String, Curve3)> {
    let paths = doc.kernel().swept_paths.borrow();
    let (_, path) = paths.iter().rev().find(|(f, _)| *f == roll).unwrap();
    path.iter()
        .map(|p| (p.name.clone(), p.curve.clone()))
        .collect()
}

/// Chosen arcs of the U channel rolled along a line, an arc and a line
/// (Section K-Factor 0.85) opened and rolled back (mitcad#5722). Its arcs:
/// the section's two bends (slots 0 and 1), then the path's arc (slot 2).
/// The path's arc opened: the body runs straight along +x, 100 + 343.533 +
/// 100 long. The section's first bend opened: the web and the far flange
/// turned back by its quarter turn about its end, laid on from the near
/// flange 2π (its developed width) further. Both, then each rolled back,
/// back to the roll's own body; the blank and its Flat Pattern stay.
#[test]
fn chosen_arcs_of_a_path_roll_open_and_roll_back() {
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
    let doc = &mut case.doc;
    let body = crate::ids::BodyUid::new(roll, 0);
    let rolled = doc.sheet_state_json(Some(body));
    let rolled_shape = doc.body_shape(body).unwrap().history.clone();
    let rolled_path = swept(doc, roll);
    let original = embedding(doc, body);
    assert_eq!(
        original.arcs(),
        vec![
            RolledArc::Section(1),
            RolledArc::Section(3),
            RolledArc::Path(1)
        ]
    );
    let names: Vec<&str> = rolled_path.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["c3", "c6", "c8"]);
    // The blank as a drawing's Flat Pattern view takes it (the body has no
    // Flat Pattern item).
    let flat = |doc: &Document<MockKernel>| -> Flat {
        let outcome = doc.developed_flat_pattern(body).unwrap();
        match &*outcome {
            Ok(pattern) => (pattern.bounds().unwrap(), pattern.drawn_tangents().len()),
            Err(failure) => panic!("{:?}", failure.diagnostics),
        }
    };
    let flat_before = flat(doc);
    let arc = FRAC_PI_2 * (200.0 + 0.85 * 22.0);
    assert!((arc - 343.533).abs() < 1e-3);
    let near = |p: [f64; 3], q: [f64; 3]| (0..3).all(|i| (p[i] - q[i]).abs() < 1e-9);

    // Only the path's arc: one straight run along +x.
    let unfold = open_arcs(doc, roll, &[2]);
    let laid = embedding(doc, body);
    assert_eq!(laid.opened, vec![2]);
    let path = swept(doc, roll);
    assert_eq!(path.len(), 3);
    let mut x = 0.0;
    for ((name, curve), length) in path.iter().zip([100.0, arc, 100.0]) {
        let Curve3::Line { start, end } = curve else {
            panic!("{name}: a straight run, not {curve:?}");
        };
        assert!(near(*start, [x, 0.0, 0.0]), "{name}: {start:?}");
        x += length;
        assert!(near(*end, [x, 0.0, 0.0]), "{name}: {end:?}");
    }
    assert!(close(x, 200.0 + arc));
    // The blank, its places and its Flat Pattern as they were.
    let state = doc.sheet_state_json(Some(body));
    assert_eq!(
        state["charts"][0]["regions"],
        rolled["charts"][0]["regions"]
    );
    same_flat(flat(doc), flat_before);
    // A point of the near flange at the arc's middle lies on the straight run.
    let p = laid.point([100.0 + arc / 2.0, 5.0], 0.0);
    assert!(close(p[0], 100.0 + arc / 2.0), "{p:?}");
    let (chart, _) = laid.coordinates(p).unwrap();
    assert!(close(chart[0], 100.0 + arc / 2.0) && close(chart[1], 5.0));
    // Rolled back: the roll's own body and chart.
    roll_back(doc, roll, unfold, &[]);
    assert_eq!(embedding(doc, body), original);
    assert_eq!(doc.body_shape(body).unwrap().history, rolled_shape);
    let back = swept(doc, roll);
    assert_eq!(back.len(), 3);
    assert!(matches!(back[1].1, Curve3::Conic { .. }), "{back:?}");
    for ((_, curve), (_, was)) in back.iter().zip(&rolled_path) {
        let (Some((a, b)), Some((c, d))) = (
            mitcad_model_base::curves::curve_ends(curve),
            mitcad_model_base::curves::curve_ends(was),
        ) else {
            panic!("{curve:?} {was:?}");
        };
        assert!(
            mitcad_vec3::distance(a, c) < 1e-9 && mitcad_vec3::distance(b, d) < 1e-9,
            "{curve:?} {was:?}"
        );
    }

    // One section bend: the far side of the section laid on from it.
    let unfold = open_arcs(doc, roll, &[0]);
    let laid = embedding(doc, body);
    assert_eq!(laid.opened, vec![0]);
    let lying = laid.laid();
    assert!(
        lying
            .pieces
            .iter()
            .all(|p| p.centre.is_some() == (p.sweep != 0.0))
    );
    assert!(lying.pieces[1].centre.is_none());
    let tip = lying.pieces[4].end;
    let two_pi = 2.0 * PI;
    assert!(
        close(tip[0], -44.0 - two_pi) && close(tip[1], -5.0),
        "{tip:?}"
    );
    let (front, back) = laid_section(&laid, 2.0).unwrap();
    assert_eq!(front.len(), 5);
    assert_eq!(back.len(), 5);
    assert!(close(front[1].length(), two_pi) && close(back[1].length(), two_pi));
    // The path as it was rolled.
    assert!(matches!(swept(doc, roll)[1].1, Curve3::Conic { .. }));
    // A face of the bend picks it; so does its bend's face name.
    let picked = doc
        .sheet_reference_json(body, Some(&format!("{roll}:side(c2)")), None, None)
        .unwrap();
    assert_eq!(picked["domain"]["kind"], "panel", "{picked}");
    assert_eq!(
        picked["bend"],
        json!({"feature": roll, "slot": 0}),
        "{picked}"
    );
    // Both bends' faces and the path's arc: open the path's arc too, with
    // another Unfold.
    let second = open_arcs(doc, roll, &[2]);
    let laid = embedding(doc, body);
    assert_eq!(laid.opened, vec![0, 2]);
    assert!(
        swept(doc, roll)
            .iter()
            .all(|(_, c)| matches!(c, Curve3::Line { .. }))
    );
    // Opened twice is refused in words.
    let again = doc
        .add_feature(
            &def(json!({"type": "sheet_unfold", "body": body,
                        "stationary": {"feature": roll, "slot": 0},
                        "bends": [{"feature": roll, "slot": 0}]})),
            None,
        )
        .unwrap()
        .uid;
    let error = doc
        .status(again)
        .and_then(|s| s.error())
        .unwrap_or_default()
        .to_string();
    assert!(error.contains("is open already"), "{error}");
    doc.undo();
    // Each rolled back by its own Unfold's Refold: the section's bend
    // first, chosen, then the path's arc, all that Unfold holds.
    roll_back(doc, roll, unfold, &[0]);
    assert_eq!(embedding(doc, body).opened, vec![2]);
    roll_back(doc, roll, second, &[]);
    assert_eq!(embedding(doc, body), original);
    assert_eq!(doc.body_shape(body).unwrap().history, rolled_shape);
    same_flat(flat(doc), flat_before);

    // Both in one Unfold, all rolled back by its Refold.
    let unfold = open_arcs(doc, roll, &[0, 2]);
    assert_eq!(embedding(doc, body).opened, vec![0, 2]);
    roll_back(doc, roll, unfold, &[]);
    let back = doc.sheet_state_json(Some(body));
    assert_eq!(
        back["charts"][0]["embedding"],
        rolled["charts"][0]["embedding"]
    );
    assert_eq!(doc.body_shape(body).unwrap().history, rolled_shape);
    // Reopened, the same.
    let text = doc.to_json();
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(embedding(&opened, body), original);
}

/// Picks on a path roll's faces name its arcs (mitcad#5722): a face of a
/// bend of the section that bend; a face of a line of the section the
/// path's arc where the point lies on it, none on a straight run.
#[test]
fn picks_on_a_rolls_faces_name_its_arcs() {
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
    let doc = &case.doc;
    let body = crate::ids::BodyUid::new(roll, 0);
    let e = embedding(doc, body);
    let arc = FRAC_PI_2 * (200.0 + 0.85 * 22.0);
    let pick = |face: &str, at: Option<[f64; 3]>| {
        doc.sheet_reference_json(body, Some(&format!("{roll}:{face}")), None, at)
            .unwrap()
    };
    // The section's front: c1 flange, c2 bend, c3 web, c4 bend, c5 flange;
    // c6 across its end; the back c7 (the far flange) to c11 (the near
    // one).
    for (face, slot) in [
        ("side(c2)", 0),
        ("side(c4)", 1),
        ("side(c10)", 0),
        ("side(c8)", 1),
    ] {
        let answer = pick(face, None);
        assert_eq!(answer["domain"]["kind"], "panel", "{face}: {answer}");
        assert_eq!(
            answer["bend"],
            json!({"feature": roll, "slot": slot}),
            "{face}: {answer}"
        );
    }
    let on_arc = e.point([100.0 + arc / 2.0, 5.0], 0.0);
    let on_line = e.point([50.0, 5.0], 0.0);
    for face in ["side(c1)", "side(c11)"] {
        let answer = pick(face, Some(on_arc));
        assert_eq!(
            answer["bend"],
            json!({"feature": roll, "slot": 2}),
            "{face}: {answer}"
        );
        let answer = pick(face, Some(on_line));
        assert_eq!(answer["domain"]["kind"], "panel", "{face}: {answer}");
        assert!(answer.get("bend").is_none(), "{face}: {answer}");
        assert!(pick(face, None).get("bend").is_none());
    }
    // An edit gives the arc back by its bend's face name.
    let answer = pick("sheet_bend_front(2)", None);
    assert_eq!(answer["domain"]["kind"], "panel", "{answer}");
    assert_eq!(
        answer["bend"],
        json!({"feature": roll, "slot": 2}),
        "{answer}"
    );
    // It lies on the web, the line of the section that is curved along the
    // arc alone, at the arc's middle (mitcad#6200): a pick there is the arc
    // again.
    assert!(answer.get("fold").is_none(), "{answer}");
    assert_eq!(answer["face"], json!(format!("{roll}:side(c3)")));
    let at: [f64; 3] = serde_json::from_value(answer["at"].clone()).unwrap();
    let web = 0.5 * (e.pieces[2].from + e.pieces[2].to);
    assert!(near3(at, e.point([100.0 + arc / 2.0, web], 0.0)), "{at:?}");
    let again = pick("side(c3)", Some(at));
    assert_eq!(again["bend"], answer["bend"], "{again}");

    // Where on the blank a face was picked, and the face there back again
    // (mitcad#6200); no place without a point.
    let picked = pick("side(c1)", Some(e.point([493.5, 8.0], 0.0)));
    assert_eq!(picked["blank_at"], json!([493.5, 8.0]), "{picked}");
    // On the back too.
    let picked = pick("side(c11)", Some(e.point([493.5, 8.0], 2.0)));
    assert_eq!(picked["blank_at"], json!([493.5, 8.0]), "{picked}");
    assert!(pick("side(c1)", None).get("blank_at").is_none());
    let place = doc.sheet_blank_place_json(body, [493.5, 8.0]).unwrap();
    assert_eq!(place["domain"]["kind"], "panel", "{place}");
    assert_eq!(place["face"], json!(format!("{roll}:side(c1)")), "{place}");
    let at: [f64; 3] = serde_json::from_value(place["at"].clone()).unwrap();
    assert!(near3(at, [308.0, 200.0 + 393.5 - arc, 15.0]), "{at:?}");
    let picked = pick("side(c1)", Some(at));
    assert_eq!(picked["blank_at"], json!([493.5, 8.0]), "{picked}");
}

/// The slot of the roll's arc a pick's answer names as `key`.
fn slot_of(answer: &serde_json::Value, key: &str) -> u32 {
    let slot = answer[key]["slot"].as_u64();
    u32::try_from(slot.unwrap_or_else(|| panic!("{key}: {answer}"))).unwrap()
}

/// A section of one half circle of radius 15 (mitcad#6290), its material
/// outside it, rolled along a line, an arc and a line (Section K-Factor
/// 0.85, the section 200 to 217 from the arc's axis). Its arcs: the
/// section's (slot 0) and the path's (slot 1). Each front and back face
/// lies on the section's arc and takes it, naming the path's arc there as
/// the other one; the walls along the roll at the section's ends (c4 at its
/// start, c2 at its end) take the path's arc. Opened as picked, the roll
/// runs straight; an edit loads the arc as the wall, there too; rolled
/// back, the roll's own body.
#[test]
fn the_walls_of_a_half_circle_section_pick_the_paths_arc() {
    let section = json!([{"id": "p1", "type": "point", "at": [0, 0]},
                         {"id": "p2", "type": "point", "at": [-15, 0]},
                         {"id": "p3", "type": "point", "at": [15, 0]},
                         {"id": "c4", "type": "arc", "center": "p1", "start": "p2", "end": "p3"}]);
    let mut case = path_case(section, line_arc_line());
    let roll = case
        .doc
        .add_feature(
            &def(case.roll(
                &["c4"],
                &["c3", "c6", "c8"],
                json!({"unroll": "section_k_factor", "section_k_factor": 0.85}),
            )),
            None,
        )
        .unwrap()
        .uid;
    let doc = &mut case.doc;
    succeeded(doc, roll);
    let body = crate::ids::BodyUid::new(roll, 0);
    let rolled_shape = doc.body_shape(body).unwrap().history.clone();
    let original = embedding(doc, body);
    assert_eq!(
        original.arcs(),
        vec![RolledArc::Section(0), RolledArc::Path(1)]
    );
    let (length, width) = (original.length(), original.width());
    assert!(close(width, 16.0 * PI), "{width}");
    let arc = FRAC_PI_2 * (200.0 + 0.85 * 17.0);
    assert!(close(length, 200.0 + arc), "{length}");
    let pick = |doc: &Document<MockKernel>, face: &str, at: Option<[f64; 3]>| {
        doc.sheet_reference_json(body, Some(&format!("{roll}:{face}")), None, at)
            .unwrap()
    };
    let middle = 100.0 + arc / 2.0;

    // The front and the back: the section's arc, and which other one the
    // pick could mean where the path turns.
    for (face, depth) in [("side(c1)", 0.0), ("side(c3)", 2.0)] {
        let answer = pick(doc, face, Some(original.point([middle, 20.0], depth)));
        assert_eq!(answer["domain"]["kind"], "panel", "{face}: {answer}");
        assert_eq!(slot_of(&answer, "bend"), 0, "{face}: {answer}");
        assert_eq!(slot_of(&answer, "other_bend"), 1, "{face}: {answer}");
        assert!(answer.get("wall").is_none(), "{face}: {answer}");
        for at in [None, Some(original.point([50.0, 20.0], depth))] {
            let answer = pick(doc, face, at);
            assert_eq!(slot_of(&answer, "bend"), 0, "{face}: {answer}");
            assert!(answer.get("other_bend").is_none(), "{face}: {answer}");
        }
    }
    // The walls: the path's arc where it turns, no panel's surface.
    for (face, y, end) in [("side(c4)", 0.0, "start"), ("side(c2)", width, "end")] {
        let answer = pick(doc, face, Some(original.point([middle, y], 1.0)));
        assert_eq!(answer["wall"], end, "{face}: {answer}");
        assert_eq!(slot_of(&answer, "bend"), 1, "{face}: {answer}");
        assert!(answer.get("domain").is_none(), "{face}: {answer}");
        assert!(answer.get("other_bend").is_none(), "{face}: {answer}");
        for at in [None, Some(original.point([50.0, y], 1.0))] {
            let answer = pick(doc, face, at);
            assert_eq!(answer["wall"], end, "{face}: {answer}");
            assert!(answer.get("bend").is_none(), "{face}: {answer}");
        }
    }

    // What an edit loads for the arc: the wall at the section's start, at
    // the arc's middle; a pick there is the arc again.
    let loaded = pick(doc, "sheet_bend_front(1)", None);
    assert_eq!(slot_of(&loaded, "bend"), 1, "{loaded}");
    assert_eq!(loaded["face"], json!(format!("{roll}:side(c4)")));
    let at: [f64; 3] = serde_json::from_value(loaded["at"].clone()).unwrap();
    assert!(
        near3(at, original.point([middle, 0.0], 1.0)),
        "{at:?} {loaded}"
    );
    let picked = pick(doc, "side(c4)", Some(at));
    let slot = slot_of(&picked, "bend");
    assert_eq!(slot, 1, "{picked}");

    // Opened as picked: one straight run along +x.
    let unfold = open_arcs(doc, roll, &[slot]);
    let laid = embedding(doc, body);
    assert_eq!(laid.opened, vec![1]);
    let mut x = 0.0;
    for ((name, curve), run) in swept(doc, roll).iter().zip([100.0, arc, 100.0]) {
        let Curve3::Line { start, end } = curve else {
            panic!("{name}: a straight run, not {curve:?}");
        };
        assert!(near3(*start, [x, 0.0, 0.0]), "{name}: {start:?}");
        x += run;
        assert!(near3(*end, [x, 0.0, 0.0]), "{name}: {end:?}");
    }
    assert!(close(x, length));
    // The wall of the run laid straight still picks it, for the Refold.
    let loaded = pick(doc, "sheet_bend_front(1)", None);
    assert_eq!(loaded["face"], json!(format!("{roll}:side(c4)")));
    let at: [f64; 3] = serde_json::from_value(loaded["at"].clone()).unwrap();
    assert!(near3(at, [middle, 0.0, 16.0]), "{at:?}");
    let picked = pick(doc, "side(c4)", Some(at));
    roll_back(doc, roll, unfold, &[slot_of(&picked, "bend")]);
    assert_eq!(embedding(doc, body), original);
    assert_eq!(doc.body_shape(body).unwrap().history, rolled_shape);
}

/// The same section turned a quarter turn about an axis (mitcad#6290): a
/// half circle of radius 15 about a point 60 from the axis, bulging away
/// from it. Its arcs: the section's (slot 0), then the turn (slot 1), which
/// its walls take wherever they are picked. Opened, the section runs
/// straight, as long as the blank; rolled back, the roll's own body.
#[test]
fn the_walls_of_a_half_circle_section_pick_the_turn() {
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
                            {"id": "p4", "type": "point", "at": [60, 20]},
                            {"id": "p5", "type": "point", "at": [60, 5]},
                            {"id": "p6", "type": "point", "at": [60, 35]},
                            {"id": "c7", "type": "arc", "center": "p4", "start": "p5", "end": "p6"}]})),
            None,
        )
        .unwrap();
    let roll = doc
        .add_feature(
            &def(
                json!({"type": "sheet_contour_roll", "rules": rules.uid.to_string(),
                        "sketch": sketch.uid.to_string(), "curves": ["c7"], "axis": "c3",
                        "angle": FRAC_PI_2}),
            ),
            None,
        )
        .unwrap()
        .uid;
    succeeded(&doc, roll);
    let body = crate::ids::BodyUid::new(roll, 0);
    let rolled_shape = doc.body_shape(body).unwrap().history.clone();
    let original = embedding(&doc, body);
    assert_eq!(
        original.arcs(),
        vec![RolledArc::Section(0), RolledArc::Turn]
    );
    let length = original.length();
    let pick = |doc: &Document<MockKernel>, face: &str, at: Option<[f64; 3]>| {
        doc.sheet_reference_json(body, Some(&format!("{roll}:{face}")), None, at)
            .unwrap()
    };
    for face in ["side(c1)", "side(c3)"] {
        let answer = pick(&doc, face, None);
        assert_eq!(answer["domain"]["kind"], "panel", "{face}: {answer}");
        assert_eq!(slot_of(&answer, "bend"), 0, "{face}: {answer}");
        assert_eq!(slot_of(&answer, "other_bend"), 1, "{face}: {answer}");
    }
    for face in ["side(c2)", "side(c4)"] {
        let answer = pick(&doc, face, None);
        assert_eq!(slot_of(&answer, "bend"), 1, "{face}: {answer}");
        assert!(answer.get("domain").is_none(), "{face}: {answer}");
    }
    let loaded = pick(&doc, "sheet_bend_front(1)", None);
    assert!(loaded.get("fold").is_none(), "{loaded}");
    assert_eq!(loaded["face"], json!(format!("{roll}:side(c4)")));
    let at: [f64; 3] = serde_json::from_value(loaded["at"].clone()).unwrap();
    assert!(
        near3(at, original.point([length / 2.0, 0.0], 1.0)),
        "{at:?}"
    );
    let slot = slot_of(&pick(&doc, "side(c4)", Some(at)), "bend");
    assert_eq!(slot, 1);

    let unfold = open_arcs(&mut doc, roll, &[slot]);
    let laid = embedding(&doc, body);
    assert_eq!(laid.opened, vec![1]);
    // The section run straight along the direction the roll turned towards.
    let [first, last] = [0.0, length].map(|x| laid.point([x, 5.0], 0.0));
    let run: [f64; 3] = std::array::from_fn(|i| last[i] - first[i]);
    let want = original.angular_direction.map(|v| v * length);
    assert!(near3(run, want), "{run:?} {want:?}");
    assert!((extents(&doc, body)[2] - length).abs() < 1e-6);
    let slot = slot_of(&pick(&doc, "side(c2)", None), "bend");
    roll_back(&mut doc, roll, unfold, &[slot]);
    assert_eq!(embedding(&doc, body), original);
    assert_eq!(doc.body_shape(body).unwrap().history, rolled_shape);
}

/// Adds an Unfold of the arcs `slots` of the roll `roll`, its Fixed Face
/// picked at the chart point `at` of the roll's blank (mitcad#6200), which
/// succeeds.
fn open_arcs_fixed(
    doc: &mut Document<MockKernel>,
    roll: FeatureUid,
    slots: &[u32],
    at: [f64; 2],
) -> FeatureUid {
    let bends: Vec<serde_json::Value> = slots
        .iter()
        .map(|slot| json!({"feature": roll, "slot": slot}))
        .collect();
    let uid = doc
        .add_feature(
            &def(
                json!({"type": "sheet_unfold", "body": crate::ids::BodyUid::new(roll, 0),
                        "stationary": {"feature": roll, "slot": 0}, "stationary_at": at,
                        "bends": bends}),
            ),
            None,
        )
        .unwrap()
        .uid;
    succeeded(doc, uid);
    uid
}

/// Whether the region of the blank from `lo` to `hi` lies the same on the
/// rolls `a` and `b`, front and back.
fn lies_the_same(a: &RolledEmbedding, b: &RolledEmbedding, lo: [f64; 2], hi: [f64; 2]) -> bool {
    [0.05, 0.5, 0.95].iter().all(|u| {
        [0.05, 0.5, 0.95].iter().all(|v| {
            let p = [lo[0] + u * (hi[0] - lo[0]), lo[1] + v * (hi[1] - lo[1])];
            [0.0, 2.0]
                .iter()
                .all(|depth| near3(a.point(p, *depth), b.point(p, *depth)))
        })
    })
}

/// The U channel along a line, an arc and a line with its path's arc
/// opened and the Fixed Face picked on the last run (mitcad#6200): that run
/// stays where the roll has it, along +y from (300, 200) to (300, 300), and
/// the arc and the first run run straight into it from (300, 100 - arc).
/// The blank and its Flat Pattern stay, and the Refold gives the roll's own
/// body back, bit for bit, also after reopening.
#[test]
fn the_fixed_run_of_a_path_roll_stays_when_the_arc_before_it_opens() {
    let (mut case, roll, original) = u_channel_roll();
    let doc = &mut case.doc;
    let body = crate::ids::BodyUid::new(roll, 0);
    let arc = FRAC_PI_2 * (200.0 + 0.85 * 22.0);
    let w = original.width();
    let rolled = doc.sheet_state_json(Some(body));
    let rolled_shape = doc.body_shape(body).unwrap().history.clone();
    let rolled_path = swept(doc, roll);
    let flat = |doc: &Document<MockKernel>| -> Flat {
        let outcome = doc.developed_flat_pattern(body).unwrap();
        match &*outcome {
            Ok(pattern) => (pattern.bounds().unwrap(), pattern.drawn_tangents().len()),
            Err(failure) => panic!("{:?}", failure.diagnostics),
        }
    };
    let flat_before = flat(doc);

    let unfold = open_arcs_fixed(doc, roll, &[2], [493.5, 8.0]);
    let laid = embedding(doc, body);
    assert_eq!(laid.opened, vec![2]);
    // The last run as it was, the first moved: its near flange, 8 from its
    // tip, was at (50, -8, 15).
    assert!(lies_the_same(
        &laid,
        &original,
        [100.0 + arc, 0.0],
        [200.0 + arc, w]
    ));
    assert!(near3(original.point([50.0, 8.0], 0.0), [50.0, -8.0, 15.0]));
    assert!(near3(
        laid.point([50.0, 8.0], 0.0),
        [308.0, 150.0 - arc, 15.0]
    ));
    let mut y = 100.0 - arc;
    for ((name, curve), length) in swept(doc, roll).iter().zip([100.0, arc, 100.0]) {
        let Curve3::Line { start, end } = curve else {
            panic!("{name}: a straight run, not {curve:?}");
        };
        assert!(near3(*start, [300.0, y, 0.0]), "{name}: {start:?}");
        y += length;
        assert!(near3(*end, [300.0, y, 0.0]), "{name}: {end:?}");
    }
    assert!(close(y, 300.0));
    let state = doc.sheet_state_json(Some(body));
    assert_eq!(
        state["charts"][0]["regions"],
        rolled["charts"][0]["regions"]
    );
    same_flat(flat(doc), flat_before);
    // Reopened, the same.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(embedding(&opened, body), laid);
    // The roll's own body back.
    let own = |doc: &Document<MockKernel>| {
        assert_eq!(embedding(doc, body), original);
        assert_eq!(doc.body_shape(body).unwrap().history, rolled_shape);
        for ((_, curve), (_, was)) in swept(doc, roll).iter().zip(&rolled_path) {
            let (Some((a, b)), Some((c, d))) = (
                mitcad_model_base::curves::curve_ends(curve),
                mitcad_model_base::curves::curve_ends(was),
            ) else {
                panic!("{curve:?} {was:?}");
            };
            assert!(near3(a, c) && near3(b, d), "{curve:?} {was:?}");
        }
    };
    roll_back(doc, roll, unfold, &[]);
    own(doc);

    // Picked on the first run, or on the arc opened itself: the roll's
    // start stays, as without a point.
    for at in [[50.0, 8.0], [250.0, 8.0]] {
        let unfold = open_arcs_fixed(doc, roll, &[2], at);
        assert_eq!(embedding(doc, body), with_open(&original, &[2]), "{at:?}");
        roll_back(doc, roll, unfold, &[]);
        own(doc);
    }
}

/// A section bend and the path's arc opened with the Fixed Face on the far
/// flange of the last run (mitcad#6200): that region stays, in one Unfold,
/// each arc rolled back by itself, and in two Unfolds, each rolled back in
/// turn; every time the roll's own chart comes back.
#[test]
fn a_fixed_region_past_two_opened_arcs_stays_and_rolls_back() {
    let (mut case, roll, original) = u_channel_roll();
    let doc = &mut case.doc;
    let body = crate::ids::BodyUid::new(roll, 0);
    let (l, w) = (original.length(), original.width());
    let far = [493.5, w - 8.0];
    let stays = |doc: &Document<MockKernel>, opened: &[u32]| {
        let laid = embedding(doc, body);
        assert_eq!(laid.opened, opened);
        assert!(
            lies_the_same(&laid, &original, [l - 100.0, w - 17.0], [l, w]),
            "{opened:?}: {laid:?}"
        );
    };
    let unfold = open_arcs_fixed(doc, roll, &[0, 2], far);
    stays(doc, &[0, 2]);
    // The near flange laid on past the web, on the first run.
    let near = embedding(doc, body).point([50.0, 0.0], 0.0);
    assert!(
        near3(near, [320.0, 350.0 - l, 12.0 + 2.0 * PI + 17.0]),
        "{near:?}"
    );
    roll_back(doc, roll, unfold, &[0]);
    stays(doc, &[2]);
    roll_back(doc, roll, unfold, &[2]);
    assert_eq!(embedding(doc, body), original);

    let first = open_arcs_fixed(doc, roll, &[2], [493.5, 8.0]);
    let between = embedding(doc, body);
    let second = open_arcs_fixed(doc, roll, &[0], far);
    stays(doc, &[0, 2]);
    roll_back(doc, roll, second, &[]);
    assert_eq!(embedding(doc, body), between);
    roll_back(doc, roll, first, &[]);
    assert_eq!(embedding(doc, body), original);
}

/// Holes ride with their regions when the region past the opened arc is
/// the fixed one (mitcad#6200, with mitcad#5728's cuts): the far hole on
/// the last run stays, the near one on the first run moves, and both come
/// back.
#[test]
fn holes_ride_with_their_regions_past_a_fixed_one() {
    use super::super::roll_cuts::{Cell, plan};
    use super::super::roll_open::held;
    let (_case, _roll, original) = u_channel_roll();
    let w = original.width();
    let near = ([40.0, 5.0], [60.0, 11.0]);
    let far = ([480.0, w - 11.0], [500.0, w - 5.0]);
    let regions = cut_blank(&original, &[near, far]);
    let a = Cell {
        run: Some(0),
        piece: 0,
    };
    let b = Cell {
        run: Some(2),
        piece: 4,
    };
    let at = Some([490.0, w - 8.0]);
    let opened = held(&original, with_open(&original, &[2]), at).unwrap();
    let carries = plan(&regions, &original, None, &opened, 2.0).unwrap();
    let holes = [(a, near, false), (b, far, true)];
    moved_with_their_cells(&carries, &original, &opened, &holes);
    let rolled = held(&opened, with_open(&opened, &[]), at).unwrap();
    let back = plan(
        &regions,
        &opened,
        Some((&original, regions.as_slice())),
        &rolled,
        2.0,
    )
    .unwrap();
    moved_with_their_cells(&back, &opened, &rolled, &holes);
    assert!(lies_the_same(
        &rolled,
        &original,
        [0.0, 0.0],
        [original.length(), w]
    ));
}

/// The same about an axis (mitcad#5722): an L of a line 50 from the axis
/// and a line out from it at 40 along it, the material on the left (the
/// axis' side), its corner a bend of inside radius 3 (slot 0), turned a
/// quarter turn (the turn: slot 1). The bend opened: the section one
/// straight line 50 from the axis, 64 + 2π long, still turned. The turn
/// opened: the section run straight along the direction it turned
/// towards. Both; each rolled back to the roll's own body.
#[test]
fn chosen_arcs_of_an_axis_roll_open_and_roll_back() {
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
                            {"id": "p7", "type": "point", "at": [80, 40]},
                            {"id": "c8", "type": "line", "start": "p5", "end": "p7"}]})),
            None,
        )
        .unwrap();
    let roll = doc
        .add_feature(
            &def(
                json!({"type": "sheet_contour_roll", "rules": rules.uid.to_string(),
                        "sketch": sketch.uid.to_string(), "curves": ["c6", "c8"], "axis": "c3",
                        "angle": FRAC_PI_2, "side": "left"}),
            ),
            None,
        )
        .unwrap()
        .uid;
    succeeded(&doc, roll);
    let body = crate::ids::BodyUid::new(roll, 0);
    let rolled_shape = doc.body_shape(body).unwrap().history.clone();
    let original = embedding(&doc, body);
    assert_eq!(
        original.arcs(),
        vec![RolledArc::Section(1), RolledArc::Turn]
    );
    let two_pi = 2.0 * PI;
    assert!(
        close(original.width(), 64.0 + two_pi),
        "{}",
        original.width()
    );
    let length = original.length();

    // The bend: one line up at r = 50, still turned.
    let unfold = open_arcs(&mut doc, roll, &[0]);
    let laid = embedding(&doc, body);
    assert_eq!(laid.opened, vec![0]);
    let lying = laid.laid();
    for piece in &lying.pieces {
        assert!(piece.centre.is_none(), "{piece:?}");
        assert!(
            close(piece.start[0], 50.0) && close(piece.end[0], 50.0),
            "{piece:?}"
        );
    }
    assert!(close(lying.pieces[2].end[1], 64.0 + two_pi));
    assert!(lying.path.is_empty() && close(lying.angle_extent, FRAC_PI_2));
    assert!(
        doc.body_shape(body)
            .unwrap()
            .history
            .starts_with("revolve(")
    );
    // A face of the bend picks it, a face of a line the turn.
    let picked = doc
        .sheet_reference_json(body, Some(&format!("{roll}:side(c2)")), None, None)
        .unwrap();
    assert_eq!(
        picked["bend"],
        json!({"feature": roll, "slot": 0}),
        "{picked}"
    );
    let picked = doc
        .sheet_reference_json(body, Some(&format!("{roll}:side(c1)")), None, None)
        .unwrap();
    assert_eq!(
        picked["bend"],
        json!({"feature": roll, "slot": 1}),
        "{picked}"
    );
    roll_back(&mut doc, roll, unfold, &[]);
    assert_eq!(embedding(&doc, body), original);
    assert_eq!(doc.body_shape(body).unwrap().history, rolled_shape);

    // The Fixed Face on the flange past the bend (mitcad#6200): the bend
    // opened, the flange stays along the line it starts from, and the
    // wall before the bend is laid on from it.
    let w = original.width();
    let flange = original.pieces[2].from;
    let unfold = open_arcs_fixed(&mut doc, roll, &[0], [length / 2.0, w - 5.0]);
    let held = embedding(&doc, body);
    for y in [flange, w - 5.0, w] {
        for depth in [0.0, 2.0] {
            assert!(
                near3(held.point([0.0, y], depth), original.point([0.0, y], depth)),
                "{y} {depth}"
            );
        }
    }
    // The wall's far end: the whole width back from the flange's end, in
    // the flange's line.
    let (tip, d) = (
        original.point([0.0, w], 0.0),
        original.tangent([0.0, w]).unwrap()[2],
    );
    let end = held.point([0.0, 0.0], 0.0);
    let want: [f64; 3] = std::array::from_fn(|i| tip[i] - w * d[i]);
    assert!(near3(end, want), "{end:?} {want:?}");
    roll_back(&mut doc, roll, unfold, &[]);
    assert_eq!(embedding(&doc, body), original);
    assert_eq!(doc.body_shape(body).unwrap().history, rolled_shape);
    // The turn opened: the plane the roll starts in stays, wherever on the
    // turn the Fixed Face is picked.
    let unfold = open_arcs_fixed(&mut doc, roll, &[1], [length / 2.0, 5.0]);
    assert_eq!(embedding(&doc, body), with_open(&original, &[1]));
    roll_back(&mut doc, roll, unfold, &[]);
    assert_eq!(embedding(&doc, body), original);

    // The turn: the L run straight along +z (the sketch's front), from r
    // 48 to 80 and h 0 to 42, as long as the blank.
    let unfold = open_arcs(&mut doc, roll, &[1]);
    assert_eq!(embedding(&doc, body).opened, vec![1]);
    let mut expected = [32.0, 42.0, length];
    expected.sort_by(f64::total_cmp);
    let sizes = extents(&doc, body);
    for (size, want) in sizes.iter().zip(expected) {
        assert!((size - want).abs() < 1e-6, "{sizes:?} {expected:?}");
    }
    roll_back(&mut doc, roll, unfold, &[]);
    assert_eq!(embedding(&doc, body), original);
    assert_eq!(doc.body_shape(body).unwrap().history, rolled_shape);

    // Both: a flat strip 2 thick, 64 + 2π wide and as long as the blank;
    // the turn rolled back first, then the bend.
    let unfold = open_arcs(&mut doc, roll, &[0, 1]);
    let mut expected = [2.0, 64.0 + two_pi, length];
    expected.sort_by(f64::total_cmp);
    let sizes = extents(&doc, body);
    for (size, want) in sizes.iter().zip(expected) {
        assert!((size - want).abs() < 1e-6, "{sizes:?} {expected:?}");
    }
    roll_back(&mut doc, roll, unfold, &[1]);
    assert_eq!(embedding(&doc, body).opened, vec![0]);
    roll_back(&mut doc, roll, unfold, &[]);
    assert_eq!(embedding(&doc, body), original);
    assert_eq!(doc.body_shape(body).unwrap().history, rolled_shape);
    // The whole roll still lies flat and rolls back as before (mitcad#5719).
    let mut flat = [2.0, 64.0 + two_pi, length];
    flat.sort_by(f64::total_cmp);
    unfold_and_refold(&mut doc, roll, flat);
}

/// The U channel rolled along a line, an arc and a line (Section K-Factor
/// 0.85) of [`chosen_arcs_of_a_path_roll_open_and_roll_back`]: the
/// document, the roll and its chart (mitcad#5728).
fn u_channel_roll() -> (PathCase, FeatureUid, RolledEmbedding) {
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
    let original = embedding(&case.doc, crate::ids::BodyUid::new(roll, 0));
    (case, roll, original)
}

/// The blank of the roll `r` with rectangular holes (their lower and
/// upper chart corners) cut through it, as a cut leaves its chart
/// (mitcad#5728).
fn cut_blank(r: &RolledEmbedding, holes: &[([f64; 2], [f64; 2])]) -> Vec<MaterialRegion> {
    let owner = FeatureUid(900);
    let mut region =
        super::super::rectangle(owner, 0, [0.0, 0.0], [r.length(), r.width()]).unwrap();
    for (k, (lo, hi)) in holes.iter().enumerate() {
        let hole = super::super::rectangle(owner, k as u32 + 1, *lo, *hi).unwrap();
        region.loops.push(hole.loops[0].clone());
    }
    vec![region]
}

/// The roll `r` with the arcs `slots` opened.
fn with_open(r: &RolledEmbedding, slots: &[u32]) -> RolledEmbedding {
    RolledEmbedding {
        opened: slots.to_vec(),
        ..r.clone()
    }
}

fn near3(p: [f64; 3], q: [f64; 3]) -> bool {
    (0..3).all(|i| (p[i] - q[i]).abs() < 1e-9)
}

/// A hole of a cell (its lower and upper chart corners), and whether it
/// stays where it is.
type Hole = (super::super::roll_cuts::Cell, ([f64; 2], [f64; 2]), bool);

/// The holes `holes` of cells `cells` carried rigidly from the roll as
/// `from` lays it to the roll as `to` lays it: each `Moved` from the roll
/// as it lies now, the identity where `identity` says so, and every corner
/// of the hole on the front and the back where `to` puts it.
fn moved_with_their_cells(
    carries: &[super::super::roll_cuts::Carry],
    from: &RolledEmbedding,
    to: &RolledEmbedding,
    holes: &[Hole],
) {
    use super::super::roll_cuts::Carry;
    assert_eq!(carries.len(), holes.len(), "{carries:?}");
    for (carry, (cell, (lo, hi), identity)) in carries.iter().zip(holes) {
        let Carry::Moved {
            cell: c,
            earlier: false,
            motion,
        } = carry
        else {
            panic!("{carry:?}");
        };
        assert_eq!(c, cell);
        assert_eq!(motion.is_identity(), *identity, "{motion:?}");
        for p in [*lo, *hi, [lo[0], hi[1]], [hi[0], lo[1]]] {
            for depth in [0.0, 2.0] {
                let moved = motion.apply_point(from.point(p, depth));
                let there = to.point(p, depth);
                assert!(
                    mitcad_vec3::distance(moved, there) < 1e-9,
                    "{moved:?} {there:?}"
                );
            }
        }
    }
}

/// A U channel rolled along a line, an arc and a line with a hole cut
/// through a flat region of each flange (mitcad#5728): the near flange on
/// the first straight run, the far flange on the last. The cut roll's
/// path arc opened, then its first section bend opened, each refolded:
/// the holes are carried with their cells, the near one where it was, the
/// far one moved rigidly with its flange, and back where the cut roll has
/// them. Its blank's cells hold the holes: those two only.
#[test]
fn holes_in_a_path_rolls_flanges_ride_with_its_arcs_opened_and_rolled_back() {
    use super::super::roll_cuts::{Cell, plan, touched};
    let (_case, _roll, original) = u_channel_roll();
    let w = original.width();
    let arc = FRAC_PI_2 * (200.0 + 0.85 * 22.0);
    assert!(close(original.length(), 200.0 + arc));
    let near = ([40.0, 5.0], [60.0, 11.0]);
    let far = ([480.0, w - 11.0], [500.0, w - 5.0]);
    let regions = cut_blank(&original, &[near, far]);
    let a = Cell {
        run: Some(0),
        piece: 0,
    };
    let b = Cell {
        run: Some(2),
        piece: 4,
    };
    assert_eq!(touched(&regions, &original).unwrap(), vec![a, b]);
    assert!(
        touched(&cut_blank(&original, &[]), &original)
            .unwrap()
            .is_empty()
    );
    // The holes' middles: the near one 8 from the near flange's tip at
    // x 50; the far one 8 from the far flange's tip, 46.467 along the
    // path's last line (along +y from (300, 200)), its left -x.
    let (near_middle, far_middle) = ([50.0, 8.0], [490.0, w - 8.0]);
    assert!(near3(original.point(near_middle, 0.0), [50.0, -8.0, 15.0]));
    assert!(near3(
        original.point(far_middle, 0.0),
        [308.0, 590.0 - arc, -15.0]
    ));

    // The path's arc opened: the run straight along +x; the near hole
    // stays, the far one comes with the last run.
    let opened = with_open(&original, &[2]);
    let carries = plan(&regions, &original, None, &opened, 2.0).unwrap();
    moved_with_their_cells(
        &carries,
        &original,
        &opened,
        &[(a, near, true), (b, far, false)],
    );
    assert!(near3(opened.point(near_middle, 0.0), [50.0, -8.0, 15.0]));
    assert!(near3(opened.point(far_middle, 0.0), [490.0, -8.0, -15.0]));
    // Refolded: back where the cut roll has them.
    let back = plan(
        &regions,
        &opened,
        Some((&original, regions.as_slice())),
        &original,
        2.0,
    )
    .unwrap();
    moved_with_their_cells(
        &back,
        &opened,
        &original,
        &[(a, near, true), (b, far, false)],
    );

    // The first section bend opened: the web and the far flange turned
    // back by its quarter turn, laid on 2π further; the far flange runs
    // across the path's plane from b 12, its hole's middle at b 3.
    let opened = with_open(&original, &[0]);
    let carries = plan(&regions, &original, None, &opened, 2.0).unwrap();
    moved_with_their_cells(
        &carries,
        &original,
        &opened,
        &[(a, near, true), (b, far, false)],
    );
    assert!(near3(opened.point(near_middle, 0.0), [50.0, -8.0, 15.0]));
    assert!(near3(
        opened.point(far_middle, 0.0),
        [344.0 + 2.0 * PI, 590.0 - arc, 3.0]
    ));
    let back = plan(
        &regions,
        &opened,
        Some((&original, regions.as_slice())),
        &original,
        2.0,
    )
    .unwrap();
    moved_with_their_cells(
        &back,
        &opened,
        &original,
        &[(a, near, true), (b, far, false)],
    );
}

/// Holes on the cells an arc opened bends or lays flat (mitcad#5728): a
/// hole in the near flange along the path's arc lies flat with the arc
/// opened, its walls extruded through the plane the flange lies in from
/// the blank, and rolls back with the arc from the roll as it was before
/// the Unfold; made while the arc lay open, it is built from the blank on
/// the cell rolled back (mitcad#6201). A hole in a section bend along the
/// path's arc is built from the blank with only one of the two arcs opened,
/// and lies flat with both.
#[test]
fn holes_on_arcs_lie_flat_or_roll_back_as_they_were() {
    use super::super::roll_cuts::{Carry, Cell, plan};
    let (_case, _roll, original) = u_channel_roll();
    let hole = ([200.0, 5.0], [220.0, 11.0]);
    let regions = cut_blank(&original, &[hole]);
    let cell = Cell {
        run: Some(1),
        piece: 0,
    };
    let opened = with_open(&original, &[2]);
    let carries = plan(&regions, &original, None, &opened, 2.0).unwrap();
    let [
        Carry::Flat {
            cells,
            frame,
            back: through,
        },
    ] = carries.as_slice()
    else {
        panic!("{carries:?}");
    };
    assert_eq!(cells, &vec![cell]);
    for p in [hole.0, hole.1, [hole.0[0], hole.1[1]]] {
        for depth in [0.0, 2.0] {
            let at = mitcad_vec3::add(frame.point(p), mitcad_vec3::scale(*through, depth));
            assert!(near3(at, opened.point(p, depth)), "{at:?}");
        }
    }
    // Refolded: from the roll before the Unfold, where it was.
    let back = plan(
        &regions,
        &opened,
        Some((&original, regions.as_slice())),
        &original,
        2.0,
    )
    .unwrap();
    let [
        Carry::Moved {
            cell: c,
            earlier: true,
            motion,
        },
    ] = back.as_slice()
    else {
        panic!("{back:?}");
    };
    assert_eq!(*c, cell);
    assert!(motion.is_identity(), "{motion:?}");
    // Cut while the arc lay open: from the blank, on the cell rolled back.
    let bent = |carries: &[Carry], cell: Cell| {
        assert!(
            matches!(carries, [Carry::Bent(c)] if *c == cell),
            "{carries:?}"
        );
    };
    let uncut = cut_blank(&original, &[]);
    let carries = plan(
        &regions,
        &opened,
        Some((&original, uncut.as_slice())),
        &original,
        2.0,
    )
    .unwrap();
    bent(&carries, cell);
    bent(
        &plan(&regions, &opened, None, &original, 2.0).unwrap(),
        cell,
    );

    // In the first section bend along the path's arc.
    let two_pi = 2.0 * PI;
    let bend = ([200.0, 18.0], [220.0, 16.0 + two_pi]);
    let regions = cut_blank(&original, &[bend]);
    for slots in [&[2][..], &[0][..]] {
        bent(
            &plan(&regions, &original, None, &with_open(&original, slots), 2.0).unwrap(),
            Cell {
                run: Some(1),
                piece: 1,
            },
        );
    }
    let both = with_open(&original, &[0, 2]);
    let carries = plan(&regions, &original, None, &both, 2.0).unwrap();
    let [Carry::Flat { cells, .. }] = carries.as_slice() else {
        panic!("{carries:?}");
    };
    assert_eq!(
        cells,
        &vec![Cell {
            run: Some(1),
            piece: 1
        }]
    );

    // In the far flange along the path's arc: the first section bend
    // opened carries the flange farther from the arc's centre, so its
    // region along the arc grows (no rigid motion) and the cut is built from
    // the blank; with the path's arc opened too it lies flat.
    let w = original.width();
    let far = ([200.0, w - 11.0], [220.0, w - 5.0]);
    let regions = cut_blank(&original, &[far]);
    bent(
        &plan(&regions, &original, None, &with_open(&original, &[0]), 2.0).unwrap(),
        Cell {
            run: Some(1),
            piece: 4,
        },
    );
    let carries = plan(&regions, &original, None, &both, 2.0).unwrap();
    let [Carry::Flat { cells, .. }] = carries.as_slice() else {
        panic!("{carries:?}");
    };
    assert_eq!(
        cells,
        &vec![Cell {
            run: Some(1),
            piece: 4
        }]
    );
    // Along the path's last line the same bend opened moves the far
    // flange rigidly: a hole there moves with it.
    let last = ([480.0, w - 11.0], [500.0, w - 5.0]);
    let regions = cut_blank(&original, &[last]);
    let carries = plan(&regions, &original, None, &with_open(&original, &[0]), 2.0).unwrap();
    assert!(
        matches!(carries.as_slice(), [Carry::Moved { earlier: false, .. }]),
        "{carries:?}"
    );
}

/// The cut roll's body built again (mitcad#5728, with the mock kernel):
/// uncut, the roll's own body as it lies; cut, that body less the
/// material the cuts took, moved with their cells (the far hole's moved),
/// and refolded the roll's own body less the holes again.
#[test]
fn a_cut_rolls_body_is_built_again_with_its_cuts() {
    use super::super::roll_cuts::{Lying, carried};
    let (case, roll, original) = u_channel_roll();
    let kernel = case.doc.kernel();
    let rolled_shape = case
        .doc
        .body_shape(crate::ids::BodyUid::new(roll, 0))
        .unwrap()
        .clone();
    let by = FeatureUid(901);
    let opened = with_open(&original, &[2]);
    let opened_shape = rolled_body(kernel, roll, &opened, 2.0).unwrap();
    // Uncut: the roll's own body as it lies.
    let uncut = cut_blank(&original, &[]);
    let lying = Lying {
        chart: &original,
        regions: &uncut,
        body: &rolled_shape,
    };
    let built = carried(kernel, by, roll, 2.0, &uncut, &lying, None, &opened).unwrap();
    assert_eq!(built.history, opened_shape.history);
    let built = carried(kernel, by, roll, 2.0, &uncut, &lying, None, &original).unwrap();
    assert_eq!(built.history, rolled_shape.history);
    // Cut: two holes, two tools; the far one moved.
    let w = original.width();
    let regions = cut_blank(
        &original,
        &[
            ([40.0, 5.0], [60.0, 11.0]),
            ([480.0, w - 11.0], [500.0, w - 5.0]),
        ],
    );
    let cut = kernel
        .boolean(
            crate::kernel::BooleanOp::Cut,
            &[&rolled_shape],
            &rolled_shape,
        )
        .unwrap()
        .pieces
        .remove(0)
        .shape;
    let now = Lying {
        chart: &original,
        regions: &regions,
        body: &cut,
    };
    let built = carried(kernel, by, roll, 2.0, &regions, &now, None, &opened).unwrap();
    assert!(
        built
            .history
            .starts_with(&format!("cut(cut({},", opened_shape.history)),
        "{}",
        built.history
    );
    assert_eq!(
        built.history.matches("moved(").count(),
        1,
        "{}",
        built.history
    );
    // Refolded: the roll's own body, less the holes.
    let lying = Lying {
        chart: &opened,
        regions: &regions,
        body: &built,
    };
    let back = carried(
        kernel,
        by,
        roll,
        2.0,
        &regions,
        &lying,
        Some(&now),
        &original,
    )
    .unwrap();
    assert!(
        back.history
            .starts_with(&format!("cut(cut({},", rolled_shape.history)),
        "{}",
        back.history
    );
}

/// The walls of the holes `regions` through the cell `cell` of the roll `r`
/// (2 thick), from 0.02 in front of the sheet to 0.02 behind it, each as
/// the points where its two curves' cubics meet (mitcad#6201).
fn walls_of(
    regions: &[MaterialRegion],
    r: &RolledEmbedding,
    cell: super::super::roll_cuts::Cell,
) -> Vec<[Vec<[f64; 3]>; 2]> {
    use super::super::roll_bent::walls;
    use super::super::roll_cuts::{edges, step_of};
    let all = edges(regions, r, step_of(r)).unwrap();
    let mut slot = 0;
    let bands = walls(&all, r, cell, 2.0, [-0.02, 2.02], &mut slot).unwrap();
    assert_eq!(slot, bands.len());
    bands
        .iter()
        .map(|band| {
            [&band.from, &band.to].map(|curve| {
                let Curve3::BSpline {
                    degree: 3,
                    poles,
                    knots,
                    ..
                } = curve
                else {
                    panic!("{curve:?}");
                };
                assert_eq!(knots.len(), poles.len() + 4);
                poles.iter().step_by(3).copied().collect()
            })
        })
        .collect()
}

/// A hole on a cell bent another way (mitcad#6201) is walled from the
/// blank: in the section bend along the path's arc with neither arc open (a
/// torus, cut while both lay open), with the section bend open (a flat
/// ring) and with the path's arc open (a cylinder), and in the far flange
/// moved farther from the arc's centre (a cylinder about it). Each wall
/// starts and ends at the hole's corners on the roll as it lies, and its
/// straight lines run through the thickness at right angles to the sheet
/// from the hole's outline.
#[test]
fn holes_on_cells_bent_another_way_are_walled_from_the_blank() {
    use super::super::roll_cuts::Cell;
    let (_case, _roll, original) = u_channel_roll();
    let w = original.width();
    let bend = ([200.0, 18.0], [220.0, 22.0]);
    let far = ([200.0, w - 11.0], [220.0, w - 5.0]);
    let cell = |piece: usize| Cell {
        run: Some(1),
        piece,
    };
    let rolled: &[u32] = &[];
    for (hole, slots, cell) in [
        (bend, rolled, cell(1)),
        (bend, &[0][..], cell(1)),
        (bend, &[2][..], cell(1)),
        (far, &[0][..], cell(4)),
    ] {
        let (lo, hi) = hole;
        let new = with_open(&original, slots);
        let walls = walls_of(&cut_blank(&original, &[hole]), &new, cell);
        assert_eq!(walls.len(), 4, "{slots:?}");
        let corners = [lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]];
        for [front, back] in &walls {
            assert_eq!(front.len(), back.len());
            for (points, depth) in [(front, -0.02), (back, 2.02)] {
                for p in [points[0], points[points.len() - 1]] {
                    assert!(
                        corners
                            .iter()
                            .any(|c| mitcad_vec3::distance(p, new.point(*c, depth)) < 1e-9),
                        "{slots:?} {p:?}"
                    );
                }
            }
            for (p, q) in front.iter().zip(back) {
                assert!(close(mitcad_vec3::distance(*p, *q), 2.04));
                let middle = mitcad_vec3::scale(mitcad_vec3::add(*p, *q), 0.5);
                let (at, depth) = new.coordinates(middle).unwrap();
                assert!((depth - 1.0).abs() < 1e-9, "{slots:?} {depth}");
                let off = [at[0] - lo[0], hi[0] - at[0], at[1] - lo[1], hi[1] - at[1]]
                    .into_iter()
                    .fold(f64::INFINITY, f64::min);
                assert!(off.abs() < 1e-8, "{slots:?} {at:?}");
            }
        }
    }
}

/// A hole over a cell's side, up to it, and a hair over it (mitcad#6201):
/// each cell takes the walls that enter it, continued past its side by its
/// own map; a wall along the side divides neither cell; a round hole's
/// outermost point is found between the samples of its edge.
#[test]
fn a_holes_walls_reach_past_the_cells_side() {
    use super::super::roll_bent::{cell_chart, on_cut_out};
    use super::super::roll_cuts::{Cell, edges, step_of, touched};
    use crate::sheet::BoundedCurve2Ext;
    let (_case, _roll, original) = u_channel_roll();
    let new = with_open(&original, &[0]);
    let flange = Cell {
        run: Some(1),
        piece: 0,
    };
    let bend = Cell {
        run: Some(1),
        piece: 1,
    };
    // The near flange ends and its bend begins at y 17.
    assert!(close(original.pieces[0].to, 17.0));
    let over = cut_blank(&original, &[([200.0, 12.0], [220.0, 19.0])]);
    assert_eq!(walls_of(&over, &new, flange).len(), 3);
    assert_eq!(walls_of(&over, &new, bend).len(), 3);

    let up_to = cut_blank(&original, &[([200.0, 12.0], [220.0, 17.0])]);
    assert_eq!(touched(&up_to, &original).unwrap(), vec![flange, bend]);
    assert!(walls_of(&up_to, &new, bend).is_empty());
    let walls = walls_of(&up_to, &new, flange);
    assert_eq!(walls.len(), 3);
    // The two that end on the side go on 1 past it, along the flange.
    let chart = cell_chart(&new, flange).unwrap();
    for x in [200.0, 220.0] {
        let past = chart.point([x, 18.0], -0.02);
        assert_eq!(
            walls
                .iter()
                .flat_map(|[front, _]| front)
                .filter(|p| mitcad_vec3::distance(**p, past) < 1e-6)
                .count(),
            1,
            "{x}"
        );
    }
    // The pieces of the flange's slab by their points on its two faces.
    let all = edges(&up_to, &new, step_of(&new)).unwrap();
    let on = |points: &[([f64; 2], f64)]| {
        on_cut_out(
            &all,
            &chart,
            [-0.02, 2.02],
            points.iter().map(|(p, depth)| chart.point(*p, *depth)),
        )
    };
    assert_eq!(
        on(&[([210.0, 14.0], -0.02), ([205.0, 16.0], 2.02)]),
        Some(true)
    );
    assert_eq!(
        on(&[([150.0, 14.0], -0.02), ([210.0, 5.0], 2.02)]),
        Some(false)
    );
    assert_eq!(on(&[([200.0, 14.0], 1.0)]), None);

    // A circle whose top lies 0.001 past the side, between two samples.
    let mut round = cut_blank(&original, &[([200.0, 12.0], [220.0, 17.0])]);
    let edge = &mut round[0].loops[1].edges;
    edge.truncate(1);
    edge[0].curve = BoundedCurve2::from_geometry(SegmentGeometry::Circle {
        center: [210.0, 14.001],
        radius: 3.0,
        start: 0.0,
    })
    .unwrap();
    edge[0].curve.range = ParamSpan {
        first: 0.03,
        last: 0.03 + TAU,
    };
    assert_eq!(touched(&round, &original).unwrap(), vec![flange, bend]);
    assert_eq!(walls_of(&round, &new, bend).len(), 1);
}
