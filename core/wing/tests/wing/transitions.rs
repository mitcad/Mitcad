// SPDX-License-Identifier: MIT
//! Panels that go over into each other without an edge: the surfaces have
//! one tangent plane, or one curvature too, at the station; the others are
//! the ones they were.

use mitcad_vec3::{Vec3, cross, distance, norm, unit};
use mitcad_wing::{ChordLaw, Piece, Role, Side, TipSpec, Transition, Wing, WingSpec};

use super::support::{closes, enclosed, patch, reference, wing};

fn joined(at: &[(usize, Transition)]) -> WingSpec {
    let mut spec = reference();
    for (panel, transition) in at {
        spec.panels[*panel].chord_law = ChordLaw::Joined(*transition);
    }
    spec
}

/// The greatest angle between the faces of two panels at their station.
fn edge(wing: &Wing, inner: usize) -> f64 {
    let z = wing.stations()[inner + 1].z;
    let mut most = 0.0f64;
    for side in [Side::Upper, Side::Lower] {
        for i in 1..20 {
            let u = f64::from(i) / 20.0;
            let [n, m] = [inner, inner + 1].map(|panel| {
                let point = wing.surface(panel, side, u, z);
                unit(cross(point.du, point.dz)).unwrap()
            });
            most = most.max(norm(cross(n, m)).asin());
        }
    }
    most
}

/// The last panel has nothing to go over into.
#[test]
fn a_transition_of_the_last_panel_changes_nothing() {
    let whole = |spec: WingSpec| wing(spec, TipSpec::Flat).shell(Piece::Whole).unwrap();
    let plain = whole(reference());
    assert_eq!(whole(joined(&[(2, Transition::Smooth)])), plain);
}

#[test]
fn a_tangent_transition_bends_the_outer_panel_only() {
    let made = wing(joined(&[(0, Transition::Tangent)]), TipSpec::Flat);
    let plain = wing(reference(), TipSpec::Flat);
    assert!(edge(&plain, 0) > 0.01);
    assert!(edge(&made, 0) < 1e-9, "{}", edge(&made, 0));
    assert_eq!(
        [0, 1, 2].map(|panel| made.bends(panel)),
        [false, true, false]
    );
    let [made, plain] = [made, plain].map(|wing| wing.shell(Piece::Whole).unwrap());
    for role in [Role::Upper(1), Role::Lower(1), Role::Upper(3)] {
        assert_eq!(patch(&made, role), patch(&plain, role), "{role:?}");
    }
    closes(&made);
}

#[test]
fn a_smooth_transition_has_one_curvature() {
    let made = wing(
        joined(&[(0, Transition::Smooth), (1, Transition::Smooth)]),
        TipSpec::Flat,
    );
    const STEP: f64 = 1e-3;
    for inner in [0, 1] {
        assert!(edge(&made, inner) < 1e-9, "{}", edge(&made, inner));
        let z = made.stations()[inner + 1].z;
        for u in [0.2, 0.6, 1.0] {
            let slope = |panel: usize, z: f64| made.surface(panel, Side::Upper, u, z).dz;
            let bend = |a: Vec3, b: Vec3| [0, 1, 2].map(|k| (b[k] - a[k]) / STEP);
            let before = bend(slope(inner, z - STEP), slope(inner, z));
            let after = bend(slope(inner + 1, z), slope(inner + 1, z + STEP));
            assert!(norm(before) > 1e-6, "{before:?}");
            assert!(distance(before, after) < 1e-3 * norm(before));
        }
    }
    let shell = made.shell(Piece::Whole).unwrap();
    closes(&shell);
    for inside in enclosed(&shell, [[0.0; 3], [300.0, -200.0, 500.0]]) {
        assert!((inside / shell.volume - 1.0).abs() < 0.01, "{inside}");
    }
}

#[test]
fn what_a_transition_cannot_do_is_said() {
    let mut spec = joined(&[(0, Transition::Tangent)]);
    let split = Wing::new(&spec).unwrap().split_values(1, 0.5).unwrap_err();
    assert!(split.contains("another shape"), "{split}");
    spec.panels[1].chord_law = ChordLaw::Elliptical { arc: None };
    let error = Wing::new(&spec).unwrap_err();
    assert!(error.contains("elliptical chord distribution"), "{error}");
    // A chord that falls to a tenth goes on falling past the station.
    let mut spec = joined(&[(0, Transition::Tangent)]);
    spec.panels[0].span = 100.0;
    spec.panels[0].outer.chord = 30.0;
    spec.panels[1].outer.chord = 30.0;
    let error = Wing::new(&spec).unwrap_err();
    assert!(error.contains("section is lost"), "{error}");
}
