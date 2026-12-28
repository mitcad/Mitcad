// SPDX-License-Identifier: MIT
//! The panel's sections against points computed by tools/wing-reference.py,
//! which shares no code with them, and against straight prisms and ruled
//! panels; the loft's distance and the values that make no wing.

use super::super::{Operation, WingBodies, WingDef};
use super::*;
use crate::features::geom_ref::GeomRef;
use crate::sketch::airfoil::{AirfoilProfile, MIN_TRAILING_EDGE, NacaFourDigit, TrailingEdge};
use crate::sketch::geometry::Nurbs;

fn naca(code: &str) -> AirfoilProfile<f64> {
    AirfoilProfile::from_designation(code).unwrap()
}

/// A constant panel of 0012, 100 mm long with a 100 mm chord.
fn plain() -> WingDef<f64> {
    WingDef {
        plane: None::<GeomRef>,
        center: Default::default(),
        span: Some(100.0),
        root_chord: 100.0,
        tip_chord: None,
        sweep_angle: None,
        dihedral_angle: None,
        incidence_angle: None,
        twist_angle: None,
        twist_axis_ratio: None,
        root_profile: Box::new(naca("0012")),
        tip_profile: None,
        trailing_edge: TrailingEdge::Standard,
        operation: Operation::NewBody,
        participants: Vec::new(),
        at: None,
        links: std::collections::BTreeMap::new(),
        root_name: None,
        sections: Vec::new(),
        wingtip: None,
        symmetry: WingSymmetry::Half,
        bodies: WingBodies::Joined,
    }
}

/// The ticket's panel: 800 mm, chords 300 and 180 mm, 12 degrees sweep, 5
/// dihedral, 2 root incidence, -3 twist, so -1 at the tip.
fn swept(tip: Option<&str>) -> WingDef<f64> {
    WingDef {
        span: Some(800.0),
        root_chord: 300.0,
        tip_chord: Some(180.0),
        sweep_angle: Some(12f64.to_radians()),
        dihedral_angle: Some(5f64.to_radians()),
        incidence_angle: Some(2f64.to_radians()),
        twist_angle: Some((-3f64).to_radians()),
        root_profile: Box::new(naca("2412")),
        tip_profile: tip.map(naca).map(Box::new),
        ..plain()
    }
}

/// The distance of a point from a curve, by its polyline of 4000 pieces.
fn distance(spline: &Nurbs, p: P2) -> f64 {
    let points: Vec<P2> = (0..=4000)
        .map(|i| spline.point(f64::from(i) / 4000.0))
        .collect();
    points
        .windows(2)
        .map(|w| {
            let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
            let along =
                ((p[0] - w[0][0]) * d[0] + (p[1] - w[0][1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]);
            let t = along.clamp(0.0, 1.0);
            length([w[0][0] + t * d[0], w[0][1] + t * d[1]], p)
        })
        .fold(f64::INFINITY, f64::min)
}

/// The rows of tools/wing-reference.py: a station's x and y on the upper
/// and on the lower surface.
fn holds(panel: &Panel, share: f64, rows: &[[f64; 4]]) {
    let section = panel.section(share).unwrap();
    for [ux, uy, lx, ly] in rows {
        for (curve, p) in [(&section.upper, [*ux, *uy]), (&section.lower, [*lx, *ly])] {
            let far = distance(curve, p);
            assert!(far < 0.001, "{share}: {p:?} is {far} mm away");
        }
    }
}

#[test]
fn a_swept_twisted_panel_has_the_computed_sections() {
    let panel = Panel::new(&swept(None)).unwrap();
    holds(
        &panel,
        0.0,
        &[
            [-60.472606, 14.148799, -59.356139, -7.150073],
            [15.365633, 23.102376, 15.008711, -12.906215],
            [135.824166, 10.751973, 134.325453, -11.180320],
        ],
    );
    holds(
        &panel,
        0.5,
        &[
            [36.364820, 45.044235, 37.703719, 28.034357],
            [96.827119, 53.792814, 97.295756, 24.988338],
            [193.419560, 46.438466, 192.680296, 28.867259],
        ],
    );
    holds(
        &panel,
        1.0,
        &[
            [133.367117, 76.569641, 134.704897, 63.842890],
            [178.526543, 84.315865, 179.443410, 62.729112],
            [251.090435, 80.698366, 250.881148, 67.509963],
        ],
    );
    // The tip's incidence is the root's and the twist: -1 degree.
    let tip = panel.placement(1.0);
    assert!((tip.incidence_angle.to_degrees() + 1.0).abs() < 1e-12);
    assert!((panel.placement(0.5).incidence_angle.to_degrees() - 0.5).abs() < 1e-12);
    // Its quarter chord, about which the twist turns, is 800 tan 12° aft and
    // 800 tan 5° up of the root's.
    let quarter = panel.section(1.0).unwrap().quarter_chord;
    assert!((quarter[0] - 170.045_249).abs() < 1e-5, "{quarter:?}");
    assert!((quarter[1] - 69.990_931).abs() < 1e-5, "{quarter:?}");
}

#[test]
fn different_profiles_blend_at_their_own_sizes() {
    let panel = Panel::new(&swept(Some("0012"))).unwrap();
    holds(
        &panel,
        0.5,
        &[
            [36.640100, 44.632120, 37.421076, 27.602755],
            [96.947399, 52.105887, 97.146023, 23.300393],
            [193.297943, 45.091307, 192.778351, 27.514521],
        ],
    );
    holds(
        &panel,
        1.0,
        &[
            [133.939064, 75.760104, 134.162400, 62.965184],
            [178.855338, 80.949465, 179.232419, 59.346540],
            [250.917813, 77.998603, 251.148012, 64.810548],
        ],
    );
    // The same profile given again is the root's.
    let same = Panel::new(&swept(Some("2412"))).unwrap();
    let linked = Panel::new(&swept(None)).unwrap();
    assert_eq!(same.section(0.3), linked.section(0.3));
    assert_eq!(same.shares, linked.shares);
}

#[test]
fn an_untwisted_panel_is_ruled_and_a_constant_one_is_a_prism() {
    let panel = Panel::new(&plain()).unwrap();
    assert_eq!(panel.shares, [0.0, 1.0]);
    let root = panel.section(0.0).unwrap();
    assert_eq!(root, panel.section(1.0).unwrap());
    assert!((panel.volume().unwrap() - 100.0 * area(&root)).abs() < 1e-9);
    // A four-digit section's area: the integral of twice its thickness,
    // 10 t (0.2969/1.5 - 0.126/2 - 0.3516/3 + 0.2843/4 - 0.1015/5) c².
    let exact = 10.0
        * 0.12
        * (0.2969 / 1.5 - 0.126 / 2.0 - 0.3516 / 3.0 + 0.2843 / 4.0 - 0.1015 / 5.0)
        * 1e4;
    assert!((area(&root) - exact).abs() < 0.04, "{}", area(&root));

    // Taper, sweep, dihedral and incidence alone keep it ruled.
    let mut def = swept(Some("4415"));
    def.twist_angle = None;
    let panel = Panel::new(&def).unwrap();
    assert_eq!(panel.shares, [0.0, 1.0]);
    assert!(panel.deviation(&panel.shares).unwrap() < 1e-9);
}

#[test]
fn a_twisted_panel_gets_the_sections_its_tolerance_needs() {
    let panel = Panel::new(&swept(None)).unwrap();
    // 0.0006 mm for a 300 mm chord: six sections do, five do not.
    assert!((panel.tolerance() - 0.0006).abs() < 1e-15);
    assert_eq!(panel.shares.len(), 6);
    let even = |n: usize| -> Vec<f64> { (0..n).map(|i| i as f64 / (n - 1) as f64).collect() };
    assert!(panel.deviation(&even(6)).unwrap() <= panel.tolerance());
    assert!(panel.deviation(&even(5)).unwrap() > panel.tolerance());
    // Straight between the ends it would be more than a millimeter off.
    assert!(panel.deviation(&even(2)).unwrap() > 1.0);

    // A short panel twisted far needs more; one twisted too far is refused.
    let mut def = plain();
    def.twist_angle = Some(30f64.to_radians());
    let more = Panel::new(&def).unwrap();
    assert!((7..MAX_SECTIONS).contains(&more.shares.len()));
    assert!(more.deviation(&more.shares).unwrap() <= more.tolerance());
    def.span = Some(0.5);
    def.root_chord = 400.0;
    def.tip_chord = Some(20.0);
    def.twist_angle = Some(80f64.to_radians());
    def.twist_axis_ratio = Some(1.0);
    let refused = Panel::new(&def).unwrap_err();
    assert!(refused.contains("twisted too far"), "{refused}");
}

#[test]
fn the_twist_axis_stays_where_it_is() {
    for pivot in [0.0, 0.25, 0.6, 1.0] {
        let mut def = swept(None);
        def.twist_axis_ratio = Some(pivot);
        let panel = Panel::new(&def).unwrap();
        def.incidence_angle = None;
        def.twist_angle = None;
        let flat = Panel::new(&def).unwrap();
        for share in [0.0, 0.4, 1.0] {
            let on = |p: &Panel| p.placement(share).point([pivot, 0.0]);
            let (a, b) = (on(&panel), on(&flat));
            assert!(length(a, b) < 1e-9, "{pivot} {share}: {a:?} {b:?}");
        }
        // Without incidence the quarter chord is the swept one whatever the
        // axis is.
        let quarter = flat.section(0.0).unwrap().quarter_chord;
        assert!(length(quarter, [0.0, 0.0]) < 1e-12);
    }
}

#[test]
fn a_negative_span_and_a_custom_trailing_edge() {
    let mut def = swept(None);
    def.span = Some(-800.0);
    def.trailing_edge = TrailingEdge::Custom { thickness: 1.5 };
    let panel = Panel::new(&def).unwrap();
    // The same sections on the other side of the root.
    def.span = Some(800.0);
    let other = Panel::new(&def).unwrap();
    assert_eq!(panel.span, -other.span);
    assert_eq!(panel.section(0.7), other.section(0.7));
    assert_eq!(panel.volume(), other.volume());
    // As thick everywhere along the span.
    for share in [0.0, 0.35, 1.0] {
        let [a, b] = panel.section(share).unwrap().trailing_edge.unwrap();
        assert!((length(a, b) - 1.5).abs() < 1e-6, "{share}");
    }
    def.trailing_edge = TrailingEdge::Sharp;
    let sharp = Panel::new(&def).unwrap();
    assert_eq!(sharp.section(0.35).unwrap().trailing_edge, None);
}

/// An edge the kernel's loft could take for one point at the wing's size is
/// refused, not widened or left out; one a little thicker is made as it is.
#[test]
fn a_trailing_edge_too_thin_for_the_loft_is_refused() {
    let with = |mut def: WingDef<f64>, thickness: f64| {
        def.trailing_edge = TrailingEdge::Custom { thickness };
        Panel::new(&def)
    };
    // 142 mm across: 0.000 28 mm; the 800 mm panel, 890 mm: 0.0018 mm.
    for (def, thin, thick) in [
        (plain(), 0.000_25, 0.000_35),
        (swept(None), 0.001_5, 0.002_2),
        (swept(Some("0012")), 0.001_5, 0.002_2),
    ] {
        let error = with(def.clone(), thin).unwrap_err();
        assert!(error.contains("too thin to model on a wing"), "{error}");
        let panel = with(def, thick).unwrap();
        for share in [0.0, 0.5, 1.0] {
            let [a, b] = panel.section(share).unwrap().trailing_edge.unwrap();
            assert!((length(a, b) / thick - 1.0).abs() < 1e-3, "{share}");
        }
    }
    // A sharp edge has no corners to tell apart.
    let mut def = swept(None);
    def.span = Some(5000.0);
    def.trailing_edge = TrailingEdge::Sharp;
    assert!(Panel::new(&def).is_ok());
}

#[test]
fn what_makes_no_wing_is_refused_in_words() {
    type Change<'a> = &'a dyn Fn(&mut WingDef<f64>);
    let refused = |change: Change| -> String {
        let mut def = swept(Some("0012"));
        change(&mut def);
        Panel::new(&def).unwrap_err()
    };
    let cases: [(Change, &str); 16] = [
        (&|d| d.span = Some(0.0), "span is zero"),
        (&|d| d.span = Some(f64::NAN), "span is zero"),
        (&|d| d.span = Some(0.001), "too short"),
        (&|d| d.root_chord = 0.0, "root chord"),
        (&|d| d.tip_chord = Some(-20.0), "tip chord"),
        (&|d| d.tip_chord = Some(f64::INFINITY), "tip chord"),
        (&|d| d.sweep_angle = Some(1.6), "sweep"),
        (&|d| d.dihedral_angle = Some(-1.6), "dihedral"),
        (&|d| d.incidence_angle = Some(2.0), "root incidence"),
        (&|d| d.twist_angle = Some(-2.0), "tip is the wrong way"),
        (&|d| d.twist_angle = Some(f64::NAN), "tip is the wrong way"),
        (&|d| d.twist_axis_ratio = Some(25.0), "twist axis"),
        (&|d| d.twist_axis_ratio = Some(-0.1), "twist axis"),
        (
            &|d| d.trailing_edge = TrailingEdge::Custom { thickness: 0.0 },
            "trailing edge",
        ),
        (
            // Thicker than the tip's section.
            &|d| d.trailing_edge = TrailingEdge::Custom { thickness: 60.0 },
            "thinner",
        ),
        (
            // The standard edge of a chord this short is no edge.
            &|d| d.tip_chord = Some(MIN_TRAILING_EDGE),
            "trailing edge",
        ),
    ];
    for (i, (change, says)) in cases.iter().enumerate() {
        let error = refused(*change);
        assert!(error.contains(says), "case {i}: {error}");
    }
    // A profile's own fault says which end it is at.
    let mut def = swept(None);
    def.tip_profile = Some(Box::new(AirfoilProfile::NacaFourDigit(NacaFourDigit {
        camber_ratio: 0.0,
        camber_position_ratio: 0.0,
        thickness_ratio: 12.0,
    })));
    let error = Panel::new(&def).unwrap_err();
    assert!(error.starts_with("tip profile: "), "{error}");
}

/// A tip whose lower surface comes through the upper one in the middle.
#[test]
fn surfaces_that_cross_between_the_ends_are_refused() {
    let mut panel = Panel::new(&swept(Some("0012"))).unwrap();
    for p in &mut panel.tip.lower.control {
        p[1] += 0.5 * p[0] * (1.0 - p[0]);
    }
    let error = panel.check_blend().unwrap_err();
    assert!(error.contains("cross between them"), "{error}");
}
