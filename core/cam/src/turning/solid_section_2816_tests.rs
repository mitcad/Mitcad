// SPDX-License-Identifier: MIT
//! The 3D stock compared with a revolved section (mitcad#2816): a setup
//! without a model has no part mesh, so its cut stock is compared with the
//! section it is turned to.

use super::TurningProgram;
use super::profile::{PV, TurnPart};
use super::solid::{SolidTarget, simulate_solid_against};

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
