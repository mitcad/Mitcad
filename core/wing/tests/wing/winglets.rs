// SPDX-License-Identifier: MIT
//! Winglets: upright, leaning and downward ones close, leave the wing along
//! its surfaces and have the lengths they are given.

use std::f64::consts::FRAC_PI_2;

use mitcad_sketch::airfoil::{AirfoilProfile, TrailingEdge};
use mitcad_vec3::{cross, distance, dot, norm, unit};
use mitcad_wing::{EndProfile, Piece, Role, Shell, TipSpec, Wing, WingSpec, WingletSpec};

use super::support::{closes, ends, four_digit_area, patch, prism, reference, sharp, wing};

fn winglet(height: f64, cant: f64, chord: f64, junction_radius: f64) -> WingletSpec {
    WingletSpec {
        height,
        cant: cant.to_radians(),
        sweep: 0.0,
        toe: 0.0,
        chord,
        twist: 0.0,
        junction_radius,
        end: None,
    }
}

fn tip(spec: WingletSpec) -> TipSpec {
    TipSpec::Winglet(Box::new(spec))
}

/// The farthest point of the tip's faces along z.
fn reach(shell: &Shell) -> f64 {
    let mut most = 0.0f64;
    for patch in &shell.patches {
        let ([a, b], [c, d]) = (ends(&patch.u_knots), ends(&patch.v_knots));
        for i in 0..=200 {
            for j in 0..=60 {
                let u = a + (b - a) * f64::from(i) / 200.0;
                let v = c + (d - c) * f64::from(j) / 60.0;
                most = most.max(patch.eval(u, v)[0][2]);
            }
        }
    }
    most
}

/// One section of 0012 all along: swept square to its middle line it takes
/// its area times the length, round the bend too.
#[test]
fn an_upright_winglet_has_its_lengths_and_volume() {
    let wing = wing(prism(), tip(winglet(80.0, 90.0, 100.0, 20.0)));
    let made = wing.winglet().unwrap();
    let bend = 1.5 * FRAC_PI_2 * 20.0;
    assert!((made.junction_length - bend).abs() < 1e-9);
    assert!((made.developed_length - 80.0).abs() < 1e-12);
    assert!((wing.developed_half_span() - 180.0).abs() < 1e-9);
    // The bend goes as far up as outwards.
    let above = made.projected_height - (80.0 - bend);
    assert!((above - made.projected_span).abs() < 1e-9, "{made:?}");
    let [start, after, end] = &made.stations[..] else {
        panic!("{made:?}");
    };
    assert_eq!((start.along, after.along), (0.0, made.junction_length));
    assert_eq!((start.normal, start.chord), ([0.0, 0.0, 1.0], 100.0));
    for station in [after, end] {
        assert!(distance(station.normal, [0.0, 1.0, 0.0]) < 1e-12);
        assert!(distance(station.y_axis, [0.0, 0.0, -1.0]) < 1e-12);
        for p in &station.outline {
            assert!((p[1] - station.point[1]).abs() < 1e-9);
        }
    }
    let shell = wing.shell(Piece::Tip).unwrap();
    let volume = four_digit_area(0.12) * 100.0 * 100.0 * 80.0;
    assert!(
        (shell.volume / volume - 1.0).abs() < 1e-4,
        "{}",
        shell.volume
    );
    assert!((reach(&shell) - wing.overall_half_span()).abs() < 1e-2);
    closes(&shell);
    closes(&wing.shell(Piece::Whole).unwrap());
}

/// On the last panel with sweep, dihedral, taper and twist, with values of
/// its own for all of them, up and down.
#[test]
fn a_winglet_leaves_the_wing_along_its_surfaces() {
    for (cant, sharp_edge) in [(82.0, false), (-60.0, false), (20.0, true)] {
        let spec = WingletSpec {
            sweep: 0.5,
            toe: -0.03,
            twist: 0.05,
            end: Some(EndProfile {
                profile: AirfoilProfile::from_designation("2408").unwrap(),
                trailing_edge: if sharp_edge {
                    TrailingEdge::Sharp
                } else {
                    TrailingEdge::Standard
                },
            }),
            ..winglet(140.0, cant, 60.0, 30.0)
        };
        let base = if sharp_edge {
            sharp(reference())
        } else {
            reference()
        };
        let wing = wing(base, tip(spec));
        let whole = wing.shell(Piece::Whole).unwrap();
        closes(&whole);
        for (panel, role) in [
            (Role::Upper(3), Role::TipUpper),
            (Role::Lower(3), Role::TipLower),
        ] {
            for i in 1..20 {
                let u = f64::from(i) / 20.0;
                let [a, b] = [(panel, 1000.0), (role, 0.0)].map(|(role, v)| {
                    let [at, du, dv] = patch(&whole, role).eval(u, v);
                    (at, unit(cross(du, dv)).unwrap())
                });
                assert!(distance(a.0, b.0) < 1e-6);
                let angle = norm(cross(a.1, b.1)).asin();
                assert!(angle < 1e-3 && dot(a.1, b.1) > 0.0, "{cant} {u}: {angle}");
            }
        }
        let made = wing.winglet().unwrap();
        assert_eq!(made.projected_height > 0.0, cant > 0.0);
        let end = &made.stations[made.stations.len() - 1];
        assert!((end.chord - 60.0).abs() < 1e-9);
        assert!((end.incidence - 0.02).abs() < 1e-12);
        assert!((end.normal[2].acos() - cant.abs().to_radians()).abs() < 1e-9);
    }
}

/// Straight on it needs no bend.
#[test]
fn a_winglet_straight_outwards_is_a_panel_more() {
    let wing = wing(prism(), tip(winglet(50.0, 0.0, 100.0, 0.0)));
    assert_eq!(wing.winglet().unwrap().stations.len(), 2);
    let shell = wing.shell(Piece::Whole).unwrap();
    closes(&shell);
    let volume = four_digit_area(0.12) * 100.0 * 100.0 * 150.0;
    assert!((shell.volume / volume - 1.0).abs() < 1e-5);
    assert!((wing.overall_half_span() - 150.0).abs() < 1e-9);
}

#[test]
fn a_winglet_that_is_none_is_refused() {
    let sharp_end = WingletSpec {
        end: Some(EndProfile {
            profile: AirfoilProfile::from_designation("0012").unwrap(),
            trailing_edge: TrailingEdge::Sharp,
        }),
        ..winglet(80.0, 90.0, 100.0, 20.0)
    };
    let swept = WingletSpec {
        sweep: 1.6,
        ..winglet(80.0, 90.0, 100.0, 20.0)
    };
    let turned = WingletSpec {
        toe: 1.0,
        twist: 1.0,
        ..winglet(80.0, 90.0, 100.0, 20.0)
    };
    let cases = [
        (winglet(0.0, 90.0, 100.0, 20.0), "height is zero"),
        (winglet(80.0, 100.0, 100.0, 20.0), "cant must be"),
        (winglet(80.0, 90.0, 0.0, 20.0), "chord at the winglet's tip"),
        (winglet(80.0, 90.0, 100.0, 0.0), "needs a junction radius"),
        // The section is 6 mm thick on either side.
        (winglet(80.0, 90.0, 100.0, 4.0), "run into itself"),
        (winglet(80.0, 90.0, 100.0, 60.0), "longer than the whole"),
        (sharp_end, "do not fit together"),
        (swept, "sweep must be less"),
        (turned, "wrong way round"),
    ];
    for (spec, says) in cases {
        let given = format!("{spec:?}");
        let error = Wing::new(&WingSpec {
            tip: tip(spec),
            ..prism()
        })
        .unwrap_err();
        assert!(error.contains(says), "{given}: {error}");
    }
}
