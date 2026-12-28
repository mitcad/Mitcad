// SPDX-License-Identifier: MIT
//! A panel split at a station of its own values is the same wing.

use mitcad_sketch::airfoil::{AirfoilProfile, TrailingEdge};
use mitcad_vec3::distance;
use mitcad_wing::{ChordLaw, PanelSpec, Piece, Side, Station, TipSpec, Wing, WingSpec};

use super::support::{arch, arched, prism, reference};

/// The definition with the panel `index` in two at `share` of its span, the
/// new one, numbered 9, the inner part.
fn split(spec: &WingSpec, index: usize, share: f64) -> WingSpec {
    let values = Wing::new(spec).unwrap().split_values(index, share).unwrap();
    let old = &spec.panels[index];
    let laws = values.arcs.map_or([ChordLaw::Linear; 2], |arcs| {
        arcs.map(|arc| ChordLaw::Elliptical { arc: Some(arc) })
    });
    let inner = PanelSpec {
        number: 9,
        name: "New".to_owned(),
        span: old.span * share,
        chord_law: laws[0],
        outer: Station {
            name: "Between".to_owned(),
            chord: values.chord,
            incidence: values.incidence,
            pivot_ratio: values.pivot_ratio,
            trailing_edge: if values.profile.is_some() {
                TrailingEdge::Standard
            } else {
                old.outer.trailing_edge.clone()
            },
            profile: values
                .profile
                .map_or_else(|| old.outer.profile.clone(), AirfoilProfile::File),
        },
        ..old.clone()
    };
    let mut made = spec.clone();
    made.panels[index].span = old.span * (1.0 - share);
    made.panels[index].chord_law = laws[1];
    made.panels.insert(index, inner);
    made
}

/// The two wings have the same points everywhere.
fn same(a: &Wing, b: &Wing) {
    for i in 0..=40 {
        let z = a.half_span() * f64::from(i) / 40.0;
        let (p, q) = (a.panel_at(z), b.panel_at(z));
        for side in [Side::Upper, Side::Lower] {
            for u in [0.0, 0.03, 0.2, 0.6, 0.93, 1.0] {
                let (s, t) = (a.surface(p, side, u, z).at, b.surface(q, side, u, z).at);
                assert!(distance(s, t) < 1e-9, "{z} {side:?} {u}: {s:?} {t:?}");
            }
        }
    }
    let volumes = [a, b].map(|w| w.shell(Piece::Whole).unwrap().volume);
    assert!((volumes[0] / volumes[1] - 1.0).abs() < 1e-11, "{volumes:?}");
}

#[test]
fn a_blend_of_two_profiles_split_twice_keeps_its_shape() {
    let mut spec = reference();
    // The pivot changes along the panel too, and the sweep is the leading
    // edge's.
    spec.panels[2].outer.pivot_ratio = 0.6;
    spec.panels[2].sweep_reference_ratio = 0.0;
    let whole = Wing::new(&spec).unwrap();
    let values = whole.split_values(2, 0.4).unwrap();
    assert_eq!(values.arcs, None);
    assert!((values.chord - 180.0).abs() < 1e-9);
    assert!((values.incidence + 0.8f64.to_radians()).abs() < 1e-12);
    assert!((values.pivot_ratio - 0.39).abs() < 1e-12);
    let profile = values.profile.unwrap();
    assert_eq!(profile.name(), Some("NACA 2410 / NACA 0010"));

    let once = split(&spec, 2, 0.4);
    same(&whole, &Wing::new(&once).unwrap());
    // The outer part, between a stored section and a profile.
    let twice = split(&once, 3, 0.7);
    assert_eq!(twice.panels.len(), 5);
    same(&whole, &Wing::new(&twice).unwrap());
}

#[test]
fn a_panel_of_one_profile_split_keeps_it() {
    let mut spec = prism();
    spec.root.trailing_edge = TrailingEdge::Custom { thickness: 0.8 };
    let outer = &mut spec.panels[0].outer;
    outer.trailing_edge = TrailingEdge::Custom { thickness: 0.8 };
    outer.chord = 60.0;
    outer.incidence = 0.05;
    let whole = Wing::new(&spec).unwrap();
    assert_eq!(whole.split_values(0, 0.3).unwrap().profile, None);
    same(&whole, &Wing::new(&split(&spec, 0, 0.3)).unwrap());
}

/// The parts have the parts of the arc, whose places a share of the span
/// divides evenly; also a part of a part, and on a panel that widens.
#[test]
fn an_elliptical_panel_split_twice_keeps_its_shape() {
    let arcs = |spec: &WingSpec, index: usize, share: f64| {
        let values = Wing::new(spec).unwrap().split_values(index, share).unwrap();
        values.arcs.unwrap().concat()
    };
    let near = |found: &[f64], wanted: [f64; 4]| {
        let far = |(a, b): (&f64, f64)| (a - b).abs() > 1e-12;
        assert!(!found.iter().zip(wanted).any(far), "{found:?} {wanted:?}");
    };
    // Between two profiles with a twist, its sweep at 75 % of the chord.
    let blend = arched();
    near(&arcs(&blend, 2, 0.4), [0.2, 0.48, 0.48, 0.9]);
    // One profile that narrows and one that widens.
    let narrow = arch(300.0, 60.0);
    near(&arcs(&narrow, 0, 0.4), [0.0, 0.4, 0.4, 1.0]);
    let wide = arch(60.0, 300.0);
    near(&arcs(&wide, 0, 0.4), [1.0, 0.6, 0.6, 0.0]);
    for (spec, index) in [(blend, 2), (narrow, 0), (wide, 0)] {
        let whole = Wing::new(&spec).unwrap();
        let once = split(&spec, index, 0.4);
        same(&whole, &Wing::new(&once).unwrap());
        for (part, share) in [(index, 0.25), (index + 1, 0.7)] {
            let twice = split(&once, part, share);
            same(&whole, &Wing::new(&twice).unwrap());
        }
    }
}

/// An edge of one thickness on two chords is another share of each: between
/// them the profile is one of its own.
#[test]
fn an_elliptical_panel_with_an_edge_of_its_own_thickness_splits() {
    let mut spec = arch(300.0, 100.0);
    spec.root.trailing_edge = TrailingEdge::Custom { thickness: 0.8 };
    spec.panels[0].outer.trailing_edge = TrailingEdge::Custom { thickness: 0.8 };
    let whole = Wing::new(&spec).unwrap();
    assert!(whole.split_values(0, 0.3).unwrap().profile.is_some());
    same(&whole, &Wing::new(&split(&spec, 0, 0.3)).unwrap());
    // On equal chords it is one.
    spec.panels[0].outer.chord = 300.0;
    let whole = Wing::new(&spec).unwrap();
    assert_eq!(whole.split_values(0, 0.3).unwrap().profile, None);
}

#[test]
fn a_split_needs_a_place_inside_the_panel() {
    let wing = Wing::new(&reference()).unwrap();
    for share in [0.0, 1.0, -0.5, 0.000_01, f64::NAN] {
        let error = wing.split_values(0, share).unwrap_err();
        assert!(error.contains("between its two ends"), "{share}: {error}");
    }
    assert!(wing.split_values(3, 0.5).is_err());
    assert_eq!(wing.spec().tip, TipSpec::Flat);
}
