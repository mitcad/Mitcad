// SPDX-License-Identifier: MIT
//! The wingtips on the wing of three panels, whose last one is swept,
//! tapered and twisted, and on a prism: their faces close, reach as far as
//! they say, hold the volumes of tools/wing-sections-reference.py or of a
//! closed formula, and leave the panel along its surfaces where they should.

use std::f64::consts::PI;

use mitcad_vec3::{Vec3, cross, distance, dot, norm, sub, unit};
use mitcad_wing::{Patch, Piece, Role, Shell, TipSpec, Wing, WingSpec};

use super::support::{
    arch, arched, cap, closes, enclosed, ends, four_digit_area, patch, prism, reference, sharp,
    wing,
};

fn elliptical(extension: f64) -> TipSpec {
    TipSpec::Elliptical {
        extension,
        termination_ratio: 0.5,
        alignment: None,
        offset: 0.0,
        height: 0.0,
    }
}

fn pointed(extension: f64) -> TipSpec {
    TipSpec::Pointed {
        extension,
        termination_ratio: 0.5,
        alignment: None,
        offset: 0.0,
        height: 0.0,
    }
}

fn beveled(extension: f64, degrees: f64) -> TipSpec {
    TipSpec::Beveled {
        extension,
        rotation: degrees.to_radians(),
    }
}

fn raked(extension: f64, sweep: f64, chord_ratio: f64, radii: [f64; 2]) -> TipSpec {
    TipSpec::Raked {
        extension,
        sweep: sweep.to_radians(),
        alignment: None,
        chord_ratio,
        height: 0.0,
        rotation: 0.0,
        leading_edge_radius: radii[0],
        trailing_edge_radius: radii[1],
    }
}

/// A raked tip whose end is turned by 5 degrees and lies higher.
fn with_a_turned_end(radii: [f64; 2]) -> TipSpec {
    TipSpec::Raked {
        extension: 37.5,
        sweep: 0.5,
        alignment: None,
        chord_ratio: 0.6,
        height: 3.0,
        rotation: 5f64.to_radians(),
        leading_edge_radius: radii[0],
        trailing_edge_radius: radii[1],
    }
}

/// The largest z of the faces.
fn reach(shell: &Shell) -> f64 {
    let highest = |patch: &Patch| {
        let ([a, b], [c, d]) = (ends(&patch.u_knots), ends(&patch.v_knots));
        let mut highest = f64::NEG_INFINITY;
        for i in 0..=120 {
            for j in 0..=40 {
                let u = a + (b - a) * f64::from(i) / 120.0;
                let v = c + (d - c) * f64::from(j) / 40.0;
                highest = highest.max(patch.eval(u, v)[0][2]);
            }
        }
        highest
    };
    shell
        .patches
        .iter()
        .map(highest)
        .fold(f64::NEG_INFINITY, f64::max)
}

/// Every type on the reference wing: extension and the script's volume.
#[test]
fn the_tips_have_the_computed_reach_and_volume() {
    let cases = [
        (TipSpec::Rounded { extension: None }, 7.502_159, 7_246.59),
        (
            TipSpec::Rounded {
                extension: Some(20.0),
            },
            20.0,
            19_085.04,
        ),
        (elliptical(37.5), 37.5, 37_113.13),
        (pointed(75.0), 75.0, 38_535.91),
        (beveled(15.0, 30.0), 15.0, 15_623.87),
        (raked(37.5, 45.0, 0.5, [0.0; 2]), 37.5, 33_718.92),
        (raked(37.5, 45.0, 0.5, [20.0, 10.0]), 37.5, 33_617.00),
    ];
    for (tip, extension, volume) in cases {
        let wing = wing(reference(), tip);
        // The panels' span stays, the tip comes on top.
        assert!((wing.half_span() - 1000.0).abs() < 1e-9);
        let overall = wing.overall_half_span();
        assert!(
            (overall - 1000.0 - extension).abs() < 1e-5,
            "{tip:?}: {overall}"
        );
        let shell = wing.shell(Piece::Tip).unwrap();
        assert!((reach(&shell) - overall).abs() < 0.02, "{tip:?}");
        let off = (shell.volume / volume - 1.0).abs();
        assert!(off < 1e-4, "{tip:?}: {}", shell.volume);
        assert!(shell.volume_tolerance < 1e-3 * volume, "{tip:?}");
        for inside in enclosed(&shell, [[180.0, 100.0, 1000.0], [0.0, 0.0, 900.0]]) {
            assert!((inside / volume - 1.0).abs() < 0.01, "{tip:?}: {inside}");
        }
    }
}

/// On the script's arched wing, whose last panel narrows ever faster: what
/// goes on from the panel goes on along its tangent.
#[test]
fn the_tips_on_an_elliptical_panel_have_the_computed_volumes() {
    let cases = [
        (TipSpec::Rounded { extension: None }, 7_198.58),
        (
            TipSpec::Rounded {
                extension: Some(20.0),
            },
            18_748.17,
        ),
        (elliptical(37.5), 35_849.50),
        (pointed(75.0), 38_535.91),
        (beveled(15.0, 30.0), 15_546.29),
        (raked(37.5, 45.0, 0.5, [20.0, 10.0]), 33_617.00),
    ];
    for (tip, volume) in cases {
        let wing = wing(arched(), tip);
        let shell = wing.shell(Piece::Tip).unwrap();
        let off = (shell.volume / volume - 1.0).abs();
        assert!(off < 1e-4, "{tip:?}: {}", shell.volume);
        closes(&wing.shell(Piece::Whole).unwrap());
    }
}

#[test]
fn every_tip_closes_on_a_finite_trailing_edge() {
    every_tip_closes([reference(), prism()]);
}

#[test]
fn every_tip_closes_on_a_sharp_trailing_edge() {
    every_tip_closes([sharp(reference()), sharp(prism())]);
}

/// Joined and alone.
fn every_tip_closes(wings: [WingSpec; 2]) {
    let turned = TipSpec::Raked {
        extension: 40.0,
        sweep: 0.6,
        alignment: None,
        chord_ratio: 0.6,
        height: 6.0,
        rotation: -0.05,
        leading_edge_radius: 15.0,
        trailing_edge_radius: 12.0,
    };
    let aside = TipSpec::Elliptical {
        extension: 50.0,
        termination_ratio: 0.3,
        alignment: None,
        offset: 25.0,
        height: 8.0,
    };
    for spec in wings {
        for tip in [
            TipSpec::Rounded { extension: None },
            TipSpec::Rounded {
                extension: Some(12.0),
            },
            elliptical(30.0),
            aside,
            pointed(60.0),
            beveled(14.0, -35.0),
            beveled(5.0, 0.0),
            raked(37.5, 45.0, 0.5, [0.0; 2]),
            raked(37.5, 30.0, 0.6, [15.0, 0.0]),
            raked(37.5, 30.0, 0.6, [0.0, 10.0]),
            turned,
            with_a_turned_end([15.0, 0.0]),
        ] {
            let wing = Wing::new(&WingSpec {
                tip,
                ..spec.clone()
            })
            .unwrap_or_else(|e| panic!("{tip:?}: {e}"));
            let whole = wing.shell(Piece::Whole).unwrap();
            closes(&whole);
            let alone = wing.shell(Piece::Tip).unwrap();
            closes(&alone);
            let panels = wing.shell(Piece::Panels).unwrap();
            assert!((panels.volume + alone.volume - whole.volume).abs() < 1e-6);
            // Joined there is no face at the station.
            let inside = |role: Role| matches!(role, Role::TipBase | Role::End(_) | Role::Start(_));
            assert!(!whole.caps.iter().any(|c| inside(c.role)));
            assert!(alone.caps.iter().any(|c| c.role == Role::TipBase));
        }
    }
}

/// The angle between the normals of two faces at a point they share.
fn angle(a: [Vec3; 3], b: [Vec3; 3]) -> f64 {
    assert!(distance(a[0], b[0]) < 1e-6, "{:?} {:?}", a[0], b[0]);
    let [n, m] = [a, b].map(|p| unit(cross(p[1], p[2])).unwrap());
    norm(cross(n, m)).asin()
}

#[test]
fn round_tips_leave_the_panel_along_its_surfaces() {
    for (tip, upper, lower) in [
        (
            TipSpec::Rounded {
                extension: Some(20.0),
            },
            (Role::TipSide, 0.0),
            (Role::TipSide, PI),
        ),
        (
            elliptical(37.5),
            (Role::TipUpper, 0.0),
            (Role::TipLower, 0.0),
        ),
    ] {
        let shell = wing(reference(), tip).shell(Piece::Whole).unwrap();
        for (panel, (role, v)) in [(Role::Upper(3), upper), (Role::Lower(3), lower)] {
            for i in 1..20 {
                let u = f64::from(i) / 20.0;
                let made = angle(
                    patch(&shell, panel).eval(u, 1000.0),
                    patch(&shell, role).eval(u, v),
                );
                assert!(made < 1e-3, "{role:?} {u}: {made}");
            }
        }
    }
}

/// A tip on a prism against closed formulas.
#[test]
fn tips_on_a_prism_have_their_formulas_volumes() {
    let area = 1e4 * four_digit_area(0.12);
    let volume = |tip: TipSpec| wing(prism(), tip).shell(Piece::Tip).unwrap().volume;
    let near = |made: f64, wanted: f64| {
        assert!((made / wanted - 1.0).abs() < 1e-4, "{made} {wanted}");
    };
    // The integral of cos² over the height of an ellipse.
    near(volume(elliptical(30.0)), area * 30.0 * 2.0 / 3.0);
    near(volume(pointed(30.0)), area * 10.0);
    // Without an angle the panel goes on.
    near(volume(beveled(30.0, 0.0)), area * 30.0);
    // Quarter circles of 20 mm at both corners of the last 20 of 40 mm: the
    // chord is 60 + 2 √(400 − h²) at the height h over the arcs' centers.
    let corners = 72_000.0 + 240.0 * PI * 100.0 + 4.0 * (8_000.0 - 8_000.0 / 3.0);
    near(
        volume(raked(40.0, 0.0, 1.0, [20.0, 20.0])),
        area * (20.0 + corners / 1e4),
    );
}

/// The corners of a raked tip are arcs that touch the edges and the end.
#[test]
fn a_raked_tip_s_corners_are_round_from_above() {
    let shell = wing(prism(), raked(40.0, 0.0, 1.0, [20.0, 12.0]))
        .shell(Piece::Whole)
        .unwrap();
    let face = patch(&shell, Role::TipUpper);
    let [from, to] = ends(&face.v_knots);
    let mut round = [0, 0];
    for i in 0..=200 {
        let v = from + (to - from) * f64::from(i) / 200.0;
        for (corner, (u, line, side, radius)) in [(0.0, -25.0, 1.0, 20.0), (1.0, 75.0, -1.0, 12.0)]
            .into_iter()
            .enumerate()
        {
            let [x, _, z] = face.eval(u, v)[0];
            let h = z - (140.0 - radius);
            let off = if h <= 0.0 {
                x - line
            } else {
                round[corner] += 1;
                (x - line - side * radius).hypot(h) - radius
            };
            assert!(off.abs() < 0.001, "{corner} {z}: {x} is {off} away");
        }
    }
    assert!(round.iter().all(|n| *n > 20), "{round:?}");
    // The flat end has the chord that is left.
    let end = cap(&shell, Role::Tip);
    assert!((end.origin[2] - 140.0).abs() < 1e-9);
    let tail = [face.eval(0.0, to)[0], face.eval(1.0, to)[0]];
    assert!((tail[1][0] - tail[0][0] - 68.0).abs() < 0.001, "{tail:?}");
    // The trailing edge bends with its corner; with a sharp one it is plane
    // between the curved sides.
    assert_eq!(patch(&shell, Role::TipTrailingEdge).nu, 2);
    let shell = wing(prism(), raked(40.0, 0.0, 1.0, [20.0, 0.0]))
        .shell(Piece::Tip)
        .unwrap();
    assert_eq!(cap(&shell, Role::TipTrailingEdge).outline.len(), 4);
}

/// Behind a leading edge that alone is round and before a turned end the
/// trailing edge is no plane. Its sides arrive at the end along it, so with
/// straight lines across the two derivatives would be parallel all along the
/// end. The surface is the one the tip with sharp corners has there, and it
/// has a normal up to the end.
#[test]
fn a_turned_raked_tip_s_trailing_edge_has_a_normal_at_the_end() {
    let edge_of = |spec: WingSpec, radii: [f64; 2]| {
        let shell = wing(spec, with_a_turned_end(radii))
            .shell(Piece::Tip)
            .unwrap();
        patch(&shell, Role::TipTrailingEdge).clone()
    };
    for spec in [reference(), prism()] {
        let round = edge_of(spec.clone(), [15.0, 0.0]);
        let straight = edge_of(spec.clone(), [0.0, 0.0]);
        let chord = spec.panels[spec.panels.len() - 1].outer.chord;
        assert_eq!(round.nu, 4);
        let ([a, b], [c, d]) = (ends(&round.v_knots), ends(&straight.v_knots));
        for i in 0..=100 {
            let v = a + (b - a) * f64::from(i) / 100.0;
            for j in 1..20 {
                let [at, du, dv] = round.eval(f64::from(j) / 20.0, v);
                let normal = cross(du, dv);
                assert!(
                    norm(normal) > 1e-3 * norm(du) * norm(dv),
                    "{v}, {j}: {du:?} along {dv:?}"
                );
                // The ruled tip's point at the same height and as far across.
                let whole = straight.eval(0.0, d)[0][2] - straight.eval(0.0, c)[0][2];
                let out = c + (d - c) * (at[2] - straight.eval(0.0, c)[0][2]) / whole;
                let [low, high] = [0.0, 1.0].map(|u| straight.eval(u, out)[0]);
                let across = sub(high, low);
                let share = dot(sub(at, low), across) / dot(across, across);
                assert!((0.0..=1.0).contains(&share), "{share}");
                let off = distance(at, straight.eval(share, out)[0]);
                assert!(off < 4e-6 * chord, "{v}, {j}: {off}");
                // Outwards all the way: no line crosses the one before.
                let same = straight.eval(share, out);
                assert!(dot(normal, cross(same[1], same[2])) > 0.0, "{v}, {j}");
            }
        }
    }
}

/// The beveled end is one plane that leans about the chord, its upper edge
/// the longer one.
#[test]
fn a_beveled_tip_ends_in_a_plane() {
    for (degrees, longer) in [(30.0, Role::TipUpper), (-30.0, Role::TipLower)] {
        let shell = wing(reference(), beveled(15.0, degrees))
            .shell(Piece::Tip)
            .unwrap();
        let end = cap(&shell, Role::Tip);
        let normal = cross(end.x_axis, end.y_axis);
        let lean = 30f64.to_radians();
        assert!((normal[2] - lean.cos()).abs() < 1e-12, "{normal:?}");
        // The chord, at -2 degrees, lies in it.
        let chord = [2f64.to_radians().cos(), 2f64.to_radians().sin(), 0.0];
        assert!(dot(normal, chord).abs() < 1e-12);
        let highest = [Role::TipUpper, Role::TipLower].map(|role| {
            let face = patch(&shell, role);
            let top = (0..=200)
                .map(|i| {
                    let p = face.eval(f64::from(i) / 200.0, 1.0)[0];
                    assert!(dot(sub(p, end.origin), normal).abs() < 1e-9);
                    p[2]
                })
                .fold(f64::NEG_INFINITY, f64::max);
            (role, top)
        });
        for (role, top) in highest {
            assert!(top <= 1015.0 + 1e-3);
            assert_eq!(
                (top - 1015.0).abs() < 1e-3,
                role == longer,
                "{role:?} {top}"
            );
        }
    }
}

/// A rounded tip's trailing edge is a plane face where the panel is not
/// twisted, and its one surface ends there in half an ellipse.
#[test]
fn a_rounded_tip_s_trailing_edge() {
    let shell = wing(prism(), TipSpec::Rounded { extension: None })
        .shell(Piece::Tip)
        .unwrap();
    assert_eq!(shell.patches.len(), 1);
    let edge = cap(&shell, Role::TipTrailingEdge);
    assert_eq!(edge.outline.len(), 2);
    // It looks aft.
    assert!(cross(edge.x_axis, edge.y_axis)[0] > 0.999_999);
    // On the twisted panel it is a patch, on a sharp edge there is none.
    let twisted = wing(reference(), TipSpec::Rounded { extension: None })
        .shell(Piece::Tip)
        .unwrap();
    assert_eq!(patch(&twisted, Role::TipTrailingEdge).nu, 2);
    let none = wing(sharp(reference()), TipSpec::Rounded { extension: None })
        .shell(Piece::Tip)
        .unwrap();
    assert_eq!((none.patches.len(), none.caps.len()), (1, 1));
}

/// An elliptical panel from 240 mm to 24 mm over 400 mm narrows ever
/// faster: gone on straight, its chord runs out after
/// `24² · 400 / (240² − 24²)` = 4.04 mm (docs/wings.md, "Wingtips";
/// mitcad#7391). A tip that goes on along the panel has to be shorter; a
/// larger end chord gives it room, and the others need none.
#[test]
fn a_tip_fits_where_a_steep_ellipse_leaves_it_room() {
    let made = |outer: f64, tip: TipSpec| {
        Wing::new(&WingSpec {
            tip,
            ..arch(240.0, outer)
        })
    };
    let rounded = |extension: f64| TipSpec::Rounded {
        extension: Some(extension),
    };
    for tip in [elliptical(6.0), rounded(6.0), beveled(6.0, 30.0)] {
        let error = made(24.0, tip).unwrap_err();
        assert!(error.contains("run into each other"), "{tip:?}: {error}");
    }
    let raked = raked(6.0, 45.0, 0.5, [0.0; 2]);
    for tip in [elliptical(3.0), rounded(3.0), pointed(12.0), raked] {
        closes(&made(24.0, tip).unwrap().shell(Piece::Whole).unwrap());
    }
    closes(
        &made(48.0, elliptical(12.0))
            .unwrap()
            .shell(Piece::Whole)
            .unwrap(),
    );
}
