// SPDX-License-Identifier: MIT
//! The sizes picked geometry gives a flange (mitcad#3125), the angle of a
//! Fix Edges double bend and a corner chamfer's second distance from its
//! angle, with no kernel: a panel in z in [0, 1] whose edge y = 0 runs
//! from x = 100 to x = 0 (its canonical direction -x, outward -y, front
//! +z), thickness 1, bend radius 1.

use super::super::bends::fixed_edges_angle;
use super::super::corners::chamfer_second;
use super::*;
use crate::features::sheet::SheetRulesDef;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, FRAC_PI_6, PI};

fn rules() -> SheetRulesDef<f64> {
    serde_json::from_value(serde_json::json!({
        "thickness": 1, "bend_radius": 1,
        "allowance": {"type": "k_factor", "k": 0.44}, "reference_side": "front",
        "bend_relief": {"type": "round", "width": 1, "depth": 2},
        "corner_relief": {"type": "round", "width": 1, "depth": 2}
    }))
    .expect("rules")
}

fn frame() -> PortFrame {
    PortFrame {
        origin: [100.0, 0.0, 0.0],
        m: [0.0, -1.0, 0.0],
        e: [-1.0, 0.0, 0.0],
        n: [0.0, 0.0, 1.0],
        to_operation: Isometry2::IDENTITY,
        width: 100.0,
    }
}

/// A flange of `angle` at the edge, its length measured `mode`.
fn flange(angle: f64, mode: &str) -> SheetFlangeDef<f64> {
    serde_json::from_value(serde_json::json!({
        "body": "F3.b0",
        "boundary": {"panel": {"feature": "F3", "slot": 0},
            "curve": {"type": "sketch", "sketch": "F2", "segment": "c1[c4,c2]"}},
        "angle": angle, "length": {"mode": mode, "value": 0}, "position": "edge"
    }))
    .expect("flange")
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn the_angle_from_a_plane_turns_from_the_plane_instead_of_the_panel() {
    let f = frame();
    // The panel's own front: the angle as typed.
    assert!(close(angle_from([0.0, 0.0, 1.0], &f, 0.5).unwrap(), 0.5));
    // Its back: the other way round.
    assert!(close(
        angle_from([0.0, 0.0, -1.0], &f, FRAC_PI_2).unwrap(),
        -FRAC_PI_2
    ));
    // A wall plane facing +y: at 0 the wall stands up along it, 30 degrees
    // more leans it back over the panel.
    assert!(close(
        angle_from([0.0, 1.0, 0.0], &f, 0.0).unwrap(),
        FRAC_PI_2
    ));
    assert!(close(
        angle_from([0.0, 1.0, 0.0], &f, FRAC_PI_6).unwrap(),
        FRAC_PI_2 + FRAC_PI_6
    ));
    // Facing -y, a right angle lays the wall flat: refused in words.
    let flat = angle_from([0.0, -1.0, 0.0], &f, FRAC_PI_2).unwrap_err();
    assert!(flat.contains("lie flat"), "{flat}");
    // A plane across the edge is not along it.
    let across = angle_from([1.0, 0.0, 0.0], &f, 0.0).unwrap_err();
    assert!(across.contains("does not run along"), "{across}");
}

#[test]
fn the_length_to_a_pick_ends_the_wall_on_it() {
    let f = frame();
    let rules = rules();
    let plane = Picked::Plane {
        origin: [0.0, 0.0, 30.0],
        normal: [0.0, 0.0, 1.0],
    };
    // A right angle at the edge: the wall's outer surface starts at
    // z = 2 and its outer virtual sharp is 2 below that, the inner one 1.
    for (mode, length) in [
        ("tangent", 28.0),
        ("outer", 30.0),
        ("inner", 29.0),
        ("outer_tangent", 30.0),
    ] {
        let d = flange(FRAC_PI_2, mode);
        let got = length_to(&plane, &f, &d, &rules).unwrap();
        assert!(close(got, length), "{mode}: {got}");
    }
    // A vertex at z = 30 and an edge along the flange's edge at that
    // height give the same.
    let d = flange(FRAC_PI_2, "outer");
    let vertex = Picked::Point([40.0, -7.0, 30.0]);
    assert!(close(length_to(&vertex, &f, &d, &rules).unwrap(), 30.0));
    let edge = Picked::Line {
        origin: [0.0, 5.0, 30.0],
        direction: [1.0, 0.0, 0.0],
    };
    assert!(close(length_to(&edge, &f, &d, &rules).unwrap(), 30.0));
    // At 45 degrees the wall runs into the plane z = 30 along its slant.
    let slanted = flange(FRAC_PI_4, "tangent");
    let got = length_to(&plane, &f, &slanted, &rules).unwrap();
    // The outer surface's root: the bend's centre (100, 0, 2) and the
    // radius 2 at 45 degrees, z = 2 - 2 cos 45.
    let root_z = 2.0 - 2.0 * FRAC_PI_4.cos();
    assert!(close(got, (30.0 - root_z) / FRAC_PI_4.sin()), "{got}");
    // Refused in words: an edge that slants along the wall, a plane the
    // wall runs parallel to, a pick behind the bend.
    let up = Picked::Line {
        origin: [0.0, 0.0, 0.0],
        direction: [0.0, 0.0, 1.0],
    };
    let e = length_to(&up, &f, &d, &rules).unwrap_err();
    assert!(e.contains("slants along the wall"), "{e}");
    let parallel = Picked::Plane {
        origin: [0.0, -5.0, 0.0],
        normal: [0.0, 1.0, 0.0],
    };
    let e = length_to(&parallel, &f, &d, &rules).unwrap_err();
    assert!(e.contains("never reaches it"), "{e}");
    let below = Picked::Point([50.0, 0.0, -3.0]);
    let e = length_to(&below, &f, &d, &rules).unwrap_err();
    assert!(e.contains("behind it"), "{e}");
}

#[test]
fn the_width_between_two_picks_is_where_they_cross_the_edge() {
    let f = frame();
    // A vertex at x = 70, a plane x = 20, a line along y at x = 40.
    let vertex = Picked::Point([70.0, 5.0, 3.0]);
    assert!(close(along_edge(&vertex, &f).unwrap(), 30.0));
    let plane = Picked::Plane {
        origin: [20.0, 0.0, 0.0],
        normal: [1.0, 0.0, 0.0],
    };
    assert!(close(along_edge(&plane, &f).unwrap(), 80.0));
    let line = Picked::Line {
        origin: [40.0, 0.0, 0.0],
        direction: [0.0, 1.0, 0.0],
    };
    assert!(close(along_edge(&line, &f).unwrap(), 60.0));
    // From 30 to 80 of the 100 mm edge: 20 before its middle, 30 after.
    let SheetFlangeWidth::Middle {
        before,
        after,
        root,
    } = between_width(80.0, 30.0, 100.0, Some(0.0)).unwrap()
    else {
        panic!("a width from the middle");
    };
    assert!(close(before, 20.0) && close(after, 30.0) && root == Some(0.0));
    // Picks past the edge's ends overhang it.
    let SheetFlangeWidth::Middle { before, after, .. } =
        between_width(-5.0, 110.0, 100.0, None).unwrap()
    else {
        panic!("a width from the middle");
    };
    assert!(close(before, 55.0) && close(after, 60.0));
    // Refused in words: two picks at one place, a pick along the edge.
    let e = between_width(40.0, 40.0, 100.0, None).unwrap_err();
    assert!(e.contains("at one place"), "{e}");
    let along = Picked::Line {
        origin: [0.0, 3.0, 0.0],
        direction: [1.0, 0.0, 0.0],
    };
    let e = along_edge(&along, &f).unwrap_err();
    assert!(e.contains("crosses it nowhere"), "{e}");
    let along = Picked::Plane {
        origin: [0.0, 3.0, 0.0],
        normal: [0.0, 1.0, 0.0],
    };
    let e = along_edge(&along, &f).unwrap_err();
    assert!(e.contains("crosses it nowhere"), "{e}");
}

#[test]
fn fix_edges_finds_the_angle_that_keeps_both_edges() {
    // 5 apart across, 10 along, middle radius 2.5: 30 degrees, a straight
    // of 5 sqrt 3 that runs exactly the 10 along.
    let a = fixed_edges_angle(5.0, 10.0, 2.5).unwrap();
    assert!(close(a, FRAC_PI_6), "{a}");
    // 5 apart across and 5 along: two quarter turns with no straight.
    let a = fixed_edges_angle(5.0, 5.0, 2.5).unwrap();
    assert!(close(a, FRAC_PI_2), "{a}");
    // Edges level along the panels, or behind each other: refused.
    for g in [0.0, -4.0, 3.0] {
        let e = fixed_edges_angle(5.0, g, 2.5).unwrap_err();
        assert!(e.contains("no double bend"), "{g}: {e}");
    }
}

#[test]
fn a_chamfer_by_distance_and_angle_finds_its_second_distance() {
    // A square corner: 45 degrees gives two equal distances, 30 degrees
    // tan 30 of the first.
    assert!(close(
        chamfer_second(2.0, FRAC_PI_4, FRAC_PI_2).unwrap(),
        2.0
    ));
    assert!(close(
        chamfer_second(2.0, FRAC_PI_6, FRAC_PI_2).unwrap(),
        2.0 * FRAC_PI_6.tan()
    ));
    // An angle that with the corner's reaches 180 degrees, or none.
    let e = chamfer_second(2.0, FRAC_PI_2, FRAC_PI_2).unwrap_err();
    assert!(e.contains("too large"), "{e}");
    assert!(chamfer_second(2.0, 0.0, FRAC_PI_2).is_err());
    assert!(chamfer_second(2.0, PI, FRAC_PI_4).is_err());
}
