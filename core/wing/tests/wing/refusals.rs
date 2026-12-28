// SPDX-License-Identifier: MIT
//! Values that make no wing are refused in words that name the section or
//! the panel meant.

use mitcad_sketch::airfoil::{AirfoilProfile, NacaFourDigit, TrailingEdge};
use mitcad_wing::{ChordLaw, Piece, TipSpec, Wing, WingSpec};

use super::support::{arch, prism, reference, sharp};

type Change<'a> = &'a dyn Fn(&mut WingSpec);

fn refused(spec: WingSpec, change: Change<'_>) -> String {
    let mut spec = spec;
    change(&mut spec);
    Wing::new(&spec).unwrap_err()
}

#[test]
fn a_section_of_several_is_named() {
    let cases: [(Change<'_>, &str); 13] = [
        (&|s| s.panels.clear(), "needs a panel"),
        (&|s| s.root.chord = 0.0, "root chord"),
        (&|s| s.panels[1].outer.chord = -1.0, "“Station 2”"),
        (&|s| s.panels[0].outer.chord = f64::NAN, "“Station 1”"),
        (&|s| s.panels[2].span = 0.0, "“Outer” is zero"),
        (&|s| s.panels[2].span = 0.001, "too short"),
        (&|s| s.panels[1].sweep = 1.6, "sweep of the panel “Middle”"),
        (
            &|s| s.panels[0].dihedral = -1.6,
            "dihedral of the panel “Inner”",
        ),
        (&|s| s.panels[1].outer.incidence = 1.7, "“Station 2”"),
        (&|s| s.panels[1].outer.pivot_ratio = 1.2, "twist axis"),
        (
            &|s| s.panels[1].sweep_reference_ratio = -0.1,
            "sweep is measured",
        ),
        (
            &|s| s.panels[1].outer.trailing_edge = TrailingEdge::Sharp,
            "for the whole wing",
        ),
        (
            &|s| {
                s.panels[1].outer.profile = AirfoilProfile::NacaFourDigit(NacaFourDigit {
                    camber_ratio: 0.0,
                    camber_position_ratio: 0.0,
                    thickness_ratio: 12.0,
                });
            },
            "profile of the section “Station 2”",
        ),
    ];
    for (i, (change, says)) in cases.iter().enumerate() {
        let error = refused(reference(), *change);
        assert!(error.contains(says), "case {i}: {error}");
    }
}

/// A single panel has a root and a tip, as it always had.
#[test]
fn a_single_panel_s_ends_are_its_root_and_tip() {
    let thin = TrailingEdge::Custom {
        thickness: 0.000_25,
    };
    let cases: [(Change<'_>, &str); 6] = [
        (&|s| s.panels[0].span = 0.0, "the wing's span is zero"),
        (&|s| s.panels[0].outer.chord = 0.0, "the wing's tip chord"),
        (&|s| s.panels[0].sweep = -1.6, "the wing's sweep"),
        (
            &|s| s.panels[0].outer.incidence = 2.0,
            "tip is the wrong way",
        ),
        (
            &|s| s.root.trailing_edge = TrailingEdge::Sharp,
            "one end of the wing",
        ),
        (
            &|s| {
                s.root.trailing_edge = thin.clone();
                s.panels[0].outer.trailing_edge = thin.clone();
            },
            "too thin to model",
        ),
    ];
    for (i, (change, says)) in cases.iter().enumerate() {
        let error = refused(prism(), *change);
        assert!(error.contains(says), "case {i}: {error}");
    }
}

fn raked(values: [f64; 7]) -> TipSpec {
    let [extension, sweep, chord_ratio, height, rotation, lead, trail] = values;
    TipSpec::Raked {
        extension,
        sweep,
        alignment: None,
        chord_ratio,
        height,
        rotation,
        leading_edge_radius: lead,
        trailing_edge_radius: trail,
    }
}

#[test]
fn a_wingtip_that_is_none_is_refused() {
    let point = |extension: f64, termination_ratio: f64, offset: f64| TipSpec::Pointed {
        extension,
        termination_ratio,
        alignment: None,
        offset,
        height: 0.0,
    };
    let bevel = |extension: f64, rotation: f64| TipSpec::Beveled {
        extension,
        rotation,
    };
    let cases = [
        (point(0.0, 0.5, 0.0), "extension is zero"),
        (point(f64::NAN, 0.5, 0.0), "extension is zero"),
        (point(20.0, 1.5, 0.0), "must lie on the chord"),
        (point(20.0, 0.5, f64::INFINITY), "finite"),
        (
            TipSpec::Rounded {
                extension: Some(-3.0),
            },
            "extension is zero",
        ),
        // A thickness of 15 mm at 60 degrees takes 26 mm.
        (bevel(10.0, 60f64.to_radians()), "cut into the last panel"),
        (bevel(10.0, 1.6), "less than 90 degrees"),
        (raked([37.5, 1.6, 0.5, 0.0, 0.0, 0.0, 0.0]), "sweep"),
        (
            raked([37.5, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0]),
            "end must be greater",
        ),
        (
            raked([37.5, 0.5, 0.5, 0.0, 1.6, 0.0, 0.0]),
            "wrong way round",
        ),
        (
            raked([37.5, 0.5, 0.5, 0.0, 0.0, -1.0, 0.0]),
            "zero or greater",
        ),
        (raked([37.5, 0.5, 0.5, 0.0, 0.0, 0.001, 0.0]), "too small"),
        (
            raked([37.5, 0.0, 0.5, 0.0, 0.0, 90.0, 0.0]),
            "inside the last panel",
        ),
        (raked([200.0, 0.0, 0.3, 0.0, 0.0, 30.0, 40.0]), "do not fit"),
    ];
    for (tip, says) in cases {
        let error = refused(reference(), &|s| s.tip = tip);
        assert!(error.contains(says), "{tip:?}: {error}");
    }
    let flat = Wing::new(&reference()).unwrap();
    assert!(flat.shell(Piece::Tip).unwrap_err().contains("flat wingtip"));
}

/// A panel that tapers so fast that it would end within the tip.
#[test]
fn a_tip_on_a_panel_that_runs_out_is_refused() {
    let error = refused(prism(), &|s| {
        s.panels[0].outer.chord = 20.0;
        s.tip = TipSpec::Elliptical {
            extension: 40.0,
            termination_ratio: 0.5,
            alignment: None,
            offset: 0.0,
            height: 0.0,
        };
    });
    assert!(error.contains("run into each other"), "{error}");
}

#[test]
fn an_arc_that_is_none_is_refused() {
    for arc in [[0.5, 0.5], [-0.1, 1.0], [0.0, 1.1], [f64::NAN, 1.0]] {
        let law = ChordLaw::Elliptical { arc: Some(arc) };
        let named = refused(reference(), &|s| s.panels[1].chord_law = law);
        assert!(
            named.contains("of the panel “Middle” must start"),
            "{named}"
        );
        let only = refused(prism(), &|s| s.panels[0].chord_law = law);
        assert!(only.contains("of the wing must start"), "{only}");
    }
}

/// To a ten-thousandth of the chord: 100 sections leave the faces some 10 000
/// times the tolerance away. A two-thousandth is still within it.
#[test]
fn an_arc_to_almost_a_point_is_refused() {
    let only = refused(sharp(arch(100.0, 0.01)), &|_| ());
    assert!(only.contains("the wing narrows too far"), "{only}");
    let named = refused(sharp(reference()), &|s| {
        s.panels[2].chord_law = ChordLaw::Elliptical { arc: None };
        s.panels[2].outer.chord = 0.02;
    });
    assert!(named.contains("“Outer” narrows too far"), "{named}");
}

#[test]
fn an_alignment_that_is_none_is_refused() {
    let elliptical = |ratio: f64| TipSpec::Elliptical {
        extension: 30.0,
        termination_ratio: 0.5,
        alignment: Some(ratio),
        offset: 0.0,
        height: 0.0,
    };
    let pointed = |ratio: f64| TipSpec::Pointed {
        extension: 30.0,
        termination_ratio: 0.5,
        alignment: Some(ratio),
        offset: 0.0,
        height: 0.0,
    };
    let raked = |ratio: f64, sweep: f64| TipSpec::Raked {
        extension: 30.0,
        sweep,
        alignment: Some(ratio),
        chord_ratio: 0.5,
        height: 0.0,
        rotation: 0.0,
        leading_edge_radius: 0.0,
        trailing_edge_radius: 0.0,
    };
    for ratio in [-0.01, 1.01, f64::NAN] {
        for tip in [elliptical(ratio), pointed(ratio), raked(ratio, 0.0)] {
            let error = refused(reference(), &|s| s.tip = tip);
            assert!(error.contains("aligned to must lie"), "{tip:?}: {error}");
        }
    }
    // The last panel's quarter chord has 25 degrees, 65 are left.
    let sweep = |degrees: f64| raked(0.25, f64::to_radians(degrees));
    let error = refused(reference(), &|s| s.tip = sweep(65.1));
    assert!(error.contains("must together be less"), "{error}");
    let mut spec = reference();
    spec.tip = sweep(-60.0);
    assert!(Wing::new(&spec).is_ok());
}
