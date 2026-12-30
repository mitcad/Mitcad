// SPDX-License-Identifier: MIT
//! The faces of the panels: they close, they are the wing, and their volume
//! is what tools/wing-sections-reference.py adds up.

use mitcad_vec3::distance;
use mitcad_wing::{Piece, Role, Side, TipSpec, Wing};

use super::support::{closes, enclosed, patch, prism, reference, sharp, wing};

/// The script's volumes of the three panels.
const PANELS: [f64; 3] = [2_938_565.4, 1_426_496.1, 528_210.0];

const ROUNDED: TipSpec = TipSpec::Rounded { extension: None };

#[test]
fn the_panels_close_with_the_computed_volumes() {
    for tip in [TipSpec::Flat, ROUNDED] {
        let wing = wing(reference(), tip.clone());
        let outer = if tip == TipSpec::Flat {
            Role::Tip
        } else {
            Role::End(3)
        };
        let ends = [
            (1, Role::Root, Role::End(1)),
            (2, Role::Start(2), Role::End(2)),
            (3, Role::Start(3), outer),
        ];
        for ((number, start, end), volume) in ends.into_iter().zip(PANELS) {
            let shell = wing.shell(Piece::Panel(number)).unwrap();
            assert_eq!(
                shell.patches.iter().map(|p| p.role).collect::<Vec<_>>(),
                [
                    Role::Upper(number),
                    Role::Lower(number),
                    Role::TrailingEdge(number)
                ]
            );
            assert_eq!(
                shell.caps.iter().map(|c| c.role).collect::<Vec<_>>(),
                [start, end]
            );
            closes(&shell);
            let off = shell.volume / volume - 1.0;
            assert!(off.abs() < 1e-5, "panel {number}: {}", shell.volume);
            assert!(shell.volume_tolerance < 5e-4 * volume);
        }
        let all = wing.shell(Piece::Panels).unwrap();
        assert_eq!((all.patches.len(), all.caps.len()), (9, 2));
        assert_eq!(all.caps[1].role, outer);
        closes(&all);
        let sum: f64 = PANELS.iter().sum();
        assert!((all.volume / sum - 1.0).abs() < 1e-5, "{}", all.volume);
        // Seen from two places the faces hold the same.
        for inside in enclosed(&all, [[0.0; 3], [300.0, -200.0, 500.0]]) {
            assert!((inside / all.volume - 1.0).abs() < 1e-3, "{inside}");
        }
    }
    let error = wing(reference(), TipSpec::Flat)
        .shell(Piece::Panel(7))
        .unwrap_err();
    assert!(error.contains("no such panel"), "{error}");
}

/// The faces against the exact surface at the same place, and at stations
/// the same poles on both sides.
#[test]
fn a_twisted_panel_s_faces_are_within_the_tolerance() {
    let mut spec = reference();
    spec.panels[1].outer.incidence = -0.3;
    let wing = Wing::new(&spec).unwrap();
    let shell = wing.shell(Piece::Whole).unwrap();
    for (index, panel) in wing.panels().iter().enumerate() {
        for (side, role) in [
            (Side::Upper, Role::Upper(panel.number)),
            (Side::Lower, Role::Lower(panel.number)),
        ] {
            let face = patch(&shell, role);
            for i in 0..=30 {
                let z = panel.start + (panel.end - panel.start) * f64::from(i) / 30.0;
                for u in [0.0, 0.13, 0.5, 0.88, 1.0] {
                    let far = distance(face.eval(u, z)[0], wing.surface(index, side, u, z).at);
                    // 0.000 002 of the longest chord.
                    assert!(far <= 0.0006, "{role:?} {u} {z}: {far}");
                }
            }
        }
    }
    let (inner, outer) = (patch(&shell, Role::Upper(1)), patch(&shell, Role::Upper(2)));
    // Untwisted, the first is ruled.
    assert_eq!((inner.v_degree, inner.nv), (1, 2));
    assert_eq!(outer.v_degree, 3);
    assert_eq!(inner.u_knots, outer.u_knots);
    for i in 0..inner.nu {
        assert_eq!(
            inner.poles[i * inner.nv + inner.nv - 1],
            outer.poles[i * outer.nv]
        );
    }
}

#[test]
fn a_sharp_trailing_edge_has_no_face() {
    for spec in [sharp(reference()), sharp(prism())] {
        let panels = spec.panels.len();
        let shell = Wing::new(&spec).unwrap().shell(Piece::Whole).unwrap();
        assert_eq!(shell.patches.len(), 2 * panels);
        assert!(shell.caps.iter().all(|cap| cap.outline.len() == 2));
        closes(&shell);
    }
}
