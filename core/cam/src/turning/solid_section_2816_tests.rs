// SPDX-License-Identifier: MIT
//! The 3D stock compared with a revolved section (mitcad#2816): a setup
//! without a model has no part mesh, so its cut stock is compared with the
//! section it is turned to. A cube well inside the section is the part's,
//! one well outside it material left; one on the surface is neither.

use super::TurningProgram;
use super::profile::{PV, TurnPart};
use super::solid::{SolidTarget, Voxels, simulate_solid_against};

/// A bar 20 mm across and 20 long, its face at Z 0.
fn bar() -> TurnPart {
    TurnPart {
        outside: vec![PV::new(0.0, 0.0), PV::new(10.0, 0.0), PV::new(10.0, -20.0)],
        inside: Vec::new(),
        stock_radius: 10.0,
        stock_inner_radius: 0.0,
        stock_face: 0.0,
    }
}

/// The bar turned to Ø12 from its face to Z -10, the bar's own diameter
/// behind.
fn stepped() -> TurnPart {
    TurnPart {
        outside: vec![
            PV::new(0.0, 0.0),
            PV::new(6.0, 0.0),
            PV::new(6.0, -10.0),
            PV::new(10.0, -10.0),
            PV::new(10.0, -20.0),
        ],
        ..bar()
    }
}

/// The cube whose centre is nearest `p`.
fn cube_at(v: &Voxels, p: [f64; 3]) -> usize {
    let at = |k: usize| (((p[k] - v.origin[k]) / v.step).floor() as usize).min(v.n[k] - 1);
    (at(2) * v.n[1] + at(1)) * v.n[0] + at(0)
}

#[test]
fn a_section_holds_the_cubes_well_inside_it() {
    let v = Voxels::new([-10.0, -10.0, -25.0], [10.0, 10.0, 0.0], 0.5, 400_000);
    let (near, deep) = v.section_masks(&stepped());
    // Well inside the Ø12 and the Ø20: the part's, all round.
    for p in [[3.0, 0.0, -5.0], [0.0, -8.0, -15.0]] {
        let i = cube_at(&v, p);
        assert!(near[i] && deep[i], "{p:?}");
    }
    // Outside the Ø12, in front of the shoulder: not the part's.
    let i = cube_at(&v, [8.0, 0.0, -5.0]);
    assert!(!near[i] && !deep[i]);
    // On the Ø12's surface (the cube centred at 4.25, 4.25, about 6.01
    // from the axis): neither left nor a gouge.
    let i = cube_at(&v, [4.3, 4.3, -5.0]);
    assert!(near[i] && !deep[i]);
}

#[test]
fn the_bar_uncut_is_left_over_the_section_it_is_turned_to() {
    let program = TurningProgram::new("Bar", [60.0, 50.0]);
    let sim = |target: &TurnPart| {
        simulate_solid_against(
            &bar(),
            &program,
            (-25.0, 0.1),
            (0.5, 400_000),
            Some(SolidTarget::Section(target)),
        )
    };
    // Against the bar itself nothing is left and nothing cut into.
    let same = sim(&bar());
    assert_eq!(same.left, 0.0);
    assert_eq!(same.gouge, 0.0);
    // Against the step: the ring between Ø12 and Ø20 over 10 mm is left,
    // less the cubes along the surfaces.
    let step = sim(&stepped());
    let ring = std::f64::consts::PI * (100.0 - 36.0) * 10.0;
    assert!(
        step.left > 0.8 * ring && step.left < 1.05 * ring,
        "{} {ring}",
        step.left
    );
    assert_eq!(step.gouge, 0.0);
}
