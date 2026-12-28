// SPDX-License-Identifier: MIT
//! Panels whose chord goes along an arc of an ellipse, against the ellipse,
//! closed formulas and the "arched" wing of tools/wing-sections-reference.py.

use mitcad_vec3::{distance, sub};
use mitcad_wing::{ChordLaw, Piece, Role, Side, TipSpec, Wing, WingSpec};

use super::support::{
    arch, arched, away, closes, enclosed, four_digit_area, patch, prism, reference, sharp, wing,
};

/// The script's rows: x and y of the upper and of the lower surface at 5, 30
/// and 70 % of the mean line.
const SECTIONS: [(f64, [[f64; 4]; 3]); 5] = [
    (
        100.0,
        [
            [-60.104271, 19.511577, -58.788819, -5.583344],
            [15.278854, 29.763510, 14.858319, -12.662809],
            [134.903023, 16.200194, 133.137197, -9.641042],
        ],
    ),
    (
        300.0,
        [
            [-56.112343, 24.214530, -55.012263, 3.228283],
            [14.259845, 32.944024, 13.908163, -2.536031],
            [126.001583, 21.082800, 124.524867, -0.527571],
        ],
    ),
    (
        800.0,
        [
            [47.620984, 61.452906, 48.509971, 49.902451],
            [96.699322, 68.001890, 97.227216, 48.438619],
            [175.345945, 64.151904, 175.110894, 52.207437],
        ],
    ),
    (
        900.0,
        [
            [105.807793, 81.357948, 106.400434, 70.757625],
            [150.637531, 86.971599, 151.192555, 69.039612],
            [222.610270, 84.714832, 222.693675, 73.763508],
        ],
    ),
    (
        990.0,
        [
            [165.877190, 99.151278, 166.213988, 90.052160],
            [204.184075, 103.658819, 204.714579, 88.292451],
            [265.749727, 102.703308, 266.051704, 93.321876],
        ],
    ),
];

/// The script's volumes of the panels, and their areas from above.
const PANELS: [(f64, f64); 3] = [
    (3_071_313.7, 114_817.528_6),
    (1_426_496.1, 80_500.0),
    (567_112.9, 45_344.955_7),
];

#[test]
fn an_arched_wing_has_the_computed_sections() {
    let wing = Wing::new(&arched()).unwrap();
    for (z, rows) in SECTIONS {
        let section = wing.section(z).unwrap();
        for [ux, uy, lx, ly] in rows {
            for (curve, p) in [(&section.upper, [ux, uy]), (&section.lower, [lx, ly])] {
                let far = away(curve, p);
                assert!(far < 0.001, "{z}: {p:?} is {far} mm away");
            }
        }
    }
    let area: f64 = PANELS.iter().map(|p| p.1).sum();
    assert!((wing.planform_area() - area).abs() < 1e-3);
}

/// The chord at a share of the span.
type Law<'a> = &'a dyn Fn(f64) -> f64;

/// The square of the chord goes as the square of the place on the arc.
#[test]
fn the_chord_goes_along_the_ellipse() {
    let chord = |spec: &WingSpec, s: f64| Wing::new(spec).unwrap().placement(400.0 * s).chord;
    let part = |inner: f64, outer: f64, arc: [f64; 2]| {
        let mut spec = arch(inner, outer);
        spec.panels[0].chord_law = ChordLaw::Elliptical { arc: Some(arc) };
        spec
    };
    let cases: [(WingSpec, Law<'_>); 5] = [
        // To 60 % of the chord: 100 and 60 are an ellipse's 100 √(1 − 0.64 t²).
        (arch(100.0, 60.0), &|s| 100.0 * (1.0 - 0.64 * s * s).sqrt()),
        (arch(60.0, 100.0), &|s| {
            100.0 * (1.0 - 0.64 * (1.0 - s).powi(2)).sqrt()
        }),
        (arch(80.0, 80.0), &|_| 80.0),
        // A quarter of a circle from 0.6 to 0.8 of its radius.
        (part(80.0, 60.0, [0.6, 0.8]), &|s| {
            100.0 * (1.0 - (0.6 + 0.2 * s).powi(2)).sqrt()
        }),
        (part(60.0, 80.0, [0.8, 0.6]), &|s| {
            100.0 * (1.0 - (0.8 - 0.2 * s).powi(2)).sqrt()
        }),
    ];
    for (i, (spec, wanted)) in cases.iter().enumerate() {
        for s in [0.0, 0.1, 0.35, 0.5, 0.8, 0.97, 1.0] {
            let (found, wanted) = (chord(spec, s), wanted(s));
            assert!(
                (found - wanted).abs() < 1e-10,
                "case {i}, {s}: {found} {wanted}"
            );
        }
    }
}

/// The line the sweep is measured at stays straight, the others bend by
/// their distance from it.
#[test]
fn the_line_of_the_sweep_is_straight() {
    let mut spec = arched();
    spec.root.incidence = 0.0;
    for panel in &mut spec.panels {
        panel.outer.incidence = 0.0;
    }
    for ratio in [0.0, 0.25, 0.75] {
        spec.panels[2].sweep_reference_ratio = ratio;
        let wing = Wing::new(&spec).unwrap();
        let start = wing.chord_point(750.0, ratio);
        for z in [770.0, 850.0, 960.0, 1000.0] {
            let at = wing.chord_point(z, ratio);
            let x = start[0] + (z - 750.0) * 25f64.to_radians().tan();
            assert!((at[0] - x).abs() < 1e-9, "{ratio} {z}: {at:?}");
            let y = start[1] + (z - 750.0) * 12f64.to_radians().tan();
            assert!((at[1] - y).abs() < 1e-9, "{ratio} {z}: {at:?}");
            let nose = wing.chord_point(z, 0.0);
            let ahead = ratio * wing.placement(z).chord;
            assert!((at[0] - nose[0] - ahead).abs() < 1e-9);
        }
    }
}

/// The derivatives against differences, also near a narrow end, and past
/// both ends along straight lines.
#[test]
fn a_bent_surface_has_its_derivatives_and_goes_on_straight() {
    let narrow = arch(100.0, 10.0);
    for (spec, panel, places) in [
        (arched(), 2, [760.0, 880.0, 995.0]),
        (narrow, 0, [40.0, 300.0, 398.0]),
    ] {
        let wing = Wing::new(&spec).unwrap();
        let step = 1e-4;
        for (side, u) in [(Side::Upper, 0.3), (Side::Lower, 0.8)] {
            let point = |z: f64| wing.surface(panel, side, u, z).at;
            for z in places {
                let made = wing.surface(panel, side, u, z).dz;
                let dz = sub(point(z + step), point(z - step)).map(|v| v / (2.0 * step));
                assert!(distance(made, dz) < 1e-6, "{z}: {made:?} {dz:?}");
            }
            let (start, end) = (wing.panels()[panel].start, wing.panels()[panel].end);
            for (from, to) in [(start, start - 30.0), (end, end + 30.0)] {
                let edge = wing.surface(panel, side, u, from);
                let past = wing.surface(panel, side, u, to);
                let straight = [0, 1, 2].map(|k| edge.at[k] + (to - from) * edge.dz[k]);
                assert!(distance(past.at, straight) < 1e-9);
            }
        }
    }
}

#[test]
fn the_panels_close_with_the_computed_volumes() {
    let whole = wing(arched(), TipSpec::Flat);
    for (number, (volume, _)) in (1..).zip(PANELS) {
        let shell = whole.shell(Piece::Panel(number)).unwrap();
        closes(&shell);
        let off = shell.volume / volume - 1.0;
        assert!(off.abs() < 1e-5, "panel {number}: {}", shell.volume);
    }
    let all = whole.shell(Piece::Panels).unwrap();
    closes(&all);
    for inside in enclosed(&all, [[0.0; 3], [300.0, -200.0, 500.0]]) {
        assert!((inside / all.volume - 1.0).abs() < 1e-3, "{inside}");
    }
}

/// Sections of one shape on a chord whose square goes from `a²` to `b²` as
/// the square of the place: a third of the way in the mean.
#[test]
fn an_arch_has_its_formula_s_volume() {
    for (inner, outer) in [
        (100.0, 60.0),
        (60.0, 100.0),
        (100.0, 100.0),
        (100.0, 10.0),
        (300.0, 6.0),
    ] {
        let shell = wing(arch(inner, outer), TipSpec::Flat)
            .shell(Piece::Whole)
            .unwrap();
        let (wide, narrow) = (f64::max(inner, outer), f64::min(inner, outer));
        let mean = wide * wide - (wide * wide - narrow * narrow) / 3.0;
        let volume = 400.0 * mean * four_digit_area(0.12);
        let off = shell.volume / volume - 1.0;
        // The profile's own fit.
        assert!(off.abs() < 1e-4, "{inner} to {outer}: {}", shell.volume);
        closes(&shell);
    }
}

/// The faces against the exact surface, down to a fiftieth of the chord and
/// with a twist, on no more sections than the bend needs.
#[test]
fn the_faces_are_within_the_tolerance() {
    let twisted = |outer: f64, degrees: f64| {
        let mut spec = arch(300.0, outer);
        spec.panels[0].outer.incidence = f64::to_radians(degrees);
        spec
    };
    for (spec, index, most) in [
        (arched(), 2, 20),
        (arch(150.0, 300.0), 0, 20),
        (twisted(150.0, -10.0), 0, 20),
        (twisted(30.0, 5.0), 0, 42),
        (twisted(6.0, 0.0), 0, 75),
    ] {
        let wing = Wing::new(&spec).unwrap();
        let shell = wing.shell(Piece::Panels).unwrap();
        let panel = &wing.panels()[index];
        for (side, role) in [
            (Side::Upper, Role::Upper(panel.number)),
            (Side::Lower, Role::Lower(panel.number)),
        ] {
            let face = patch(&shell, role);
            assert_eq!(face.v_degree, 3);
            assert!(face.nv <= most, "{index}: {} rows", face.nv);
            for i in 0..=60 {
                // Closer together at the outer end.
                let share = (f64::from(i) / 60.0).sqrt();
                let z = panel.start + (panel.end - panel.start) * share;
                for u in [0.0, 0.13, 0.5, 0.88, 1.0] {
                    let far = distance(face.eval(u, z)[0], wing.surface(index, side, u, z).at);
                    // 0.000 002 of the longest chord.
                    assert!(far <= 0.0006, "{role:?} {u} {z}: {far}");
                }
            }
        }
    }
}

/// To a thousandth of the chord, between any two sections: the last ones are
/// 0.0002 mm apart, where the chord bends most.
#[test]
fn the_faces_are_within_the_tolerance_up_to_a_very_narrow_end() {
    let wing = Wing::new(&sharp(arch(300.0, 0.3))).unwrap();
    let shell = wing.shell(Piece::Panels).unwrap();
    for (side, role) in [(Side::Upper, Role::Upper(1)), (Side::Lower, Role::Lower(1))] {
        let face = patch(&shell, role);
        for w in face.v_knots.windows(2) {
            for share in [0.2, 0.5, 0.85] {
                let z = w[0] + share * (w[1] - w[0]);
                for u in [0.0, 0.5, 1.0] {
                    let far = distance(face.eval(u, z)[0], wing.surface(0, side, u, z).at);
                    assert!(far <= 0.0006, "{role:?} {u} {z}: {far}");
                }
            }
        }
    }
}

/// A constant panel, its law whichever, and one that narrows from it evenly
/// at first: there is no edge between them.
#[test]
fn a_constant_panel_goes_over_into_an_elliptical_one() {
    let mut spec = reference();
    spec.panels.truncate(2);
    for panel in &mut spec.panels {
        panel.sweep = 0.0;
        panel.dihedral = 0.0;
        panel.outer.profile = spec.root.profile.clone();
        panel.outer.incidence = spec.root.incidence;
    }
    spec.panels[0].outer.chord = 300.0;
    spec.panels[1].outer.chord = 120.0;
    for law in [ChordLaw::Linear, ChordLaw::Elliptical { arc: None }] {
        spec.panels[0].chord_law = law;
        spec.panels[1].chord_law = ChordLaw::Elliptical { arc: None };
        let wing = Wing::new(&spec).unwrap();
        for u in [0.0, 0.2, 0.7, 1.0] {
            let [a, b] = [0, 1].map(|panel| wing.surface(panel, Side::Upper, u, 400.0));
            assert!(distance(a.at, b.at) < 1e-9);
            assert!(distance(a.dz, b.dz) < 1e-12, "{u}: {:?} {:?}", a.dz, b.dz);
        }
        let shell = wing.shell(Piece::Whole).unwrap();
        closes(&shell);
        let inner = patch(&shell, Role::Upper(1));
        assert_eq!((inner.v_degree, inner.nv), (1, 2));
        assert_eq!(patch(&shell, Role::Upper(2)).v_degree, 3);
    }
}

/// Equal chords make the law no difference.
#[test]
fn a_prism_is_one_with_either_law() {
    let linear = wing(prism(), TipSpec::Flat);
    let mut spec = prism();
    spec.panels[0].chord_law = ChordLaw::Elliptical { arc: None };
    let elliptical = Wing::new(&spec).unwrap();
    for z in [0.0, 37.0, 100.0] {
        for u in [0.0, 0.3, 1.0] {
            let [a, b] = [&linear, &elliptical].map(|w| w.surface(0, Side::Upper, u, z));
            assert!(distance(a.at, b.at) < 1e-9 && distance(a.dz, b.dz) < 1e-12);
        }
    }
    let volumes = [linear, elliptical].map(|w| w.shell(Piece::Whole).unwrap().volume);
    assert!((volumes[0] / volumes[1] - 1.0).abs() < 1e-12, "{volumes:?}");
}
