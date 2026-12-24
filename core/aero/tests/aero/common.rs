// SPDX-License-Identifier: MIT
//! Wings and sections for the tests.

use std::f64::consts::PI;

use mitcad_aero::{Aircraft, Control, Division, Lattice, Model, Motion, Role, Station, Surface};
use mitcad_airfoil::section::SectionData;
use mitcad_airfoil::{Air, Reading};

/// A thin section of the ideal flow: 2π sin α, no stall.
pub struct Ideal {
    /// The angle without lift (radians).
    pub zero_lift: f64,
    pub drag: f64,
    /// About the quarter chord, nose up positive.
    pub moment: f64,
    /// Thin airfoil theory's effect of a control surface.
    pub flap: f64,
}

impl SectionData for Ideal {
    fn at(&self, alpha: f64, _reynolds: f64, deflection: f64) -> Reading {
        let cl = 2.0 * PI * (alpha - self.zero_lift + self.flap * deflection).sin();
        Reading {
            cl,
            cd: self.drag,
            cm: self.moment,
            attached_lift: cl,
            stalled: false,
        }
    }

    fn stall(&self, _reynolds: f64, _deflection: f64) -> (f64, f64) {
        (-1.5, 1.5)
    }

    fn trusts(&self, _reynolds: f64) -> bool {
        true
    }
}

pub fn ideal(drag: f64) -> Box<dyn SectionData> {
    Box::new(Ideal {
        zero_lift: 0.0,
        drag,
        moment: 0.0,
        flap: 0.6,
    })
}

pub fn station(x: f64, y: f64, z: f64, chord: f64) -> Station {
    Station {
        leading: [x, y, z],
        chord,
        twist: 0.0,
        section: 0,
    }
}

/// A straight-tapered wing of span 1 with its quarter chord on x = 0.
pub fn tapered(aspect: f64, taper: f64) -> Surface {
    let root = 2.0 / (aspect * (1.0 + taper));
    Surface {
        name: "Wing".to_owned(),
        role: Role::Wing,
        stations: vec![
            station(-0.25 * root, 0.0, 0.0, root),
            station(-0.25 * root * taper, 0.5, 0.0, root * taper),
        ],
        mirrored: true,
    }
}

pub fn lattice(surface: &Surface, strips: usize, panels: usize) -> Lattice {
    Lattice::new(
        std::slice::from_ref(surface),
        &[],
        &|_| Division { strips, panels },
        &Control::none(),
    )
    .expect("a lattice")
}

/// Lift coefficient and induced drag coefficient of a flat lattice in ideal
/// flow.
pub fn flat(surface: &Surface, lattice: &Lattice, alpha: f64) -> (f64, f64) {
    let motion = Motion::straight(1.0, alpha, 0.0);
    let count = lattice.strips().len();
    let wash: Vec<f64> = (0..count).map(|i| lattice.twist_wash(i, &motion)).collect();
    let loads = lattice.loads(&motion, &wash, 1.0);
    let half = 0.5 * surface.area();
    let lift: f64 = loads
        .force
        .iter()
        .map(|f| f[2] * alpha.cos() - f[0] * alpha.sin())
        .sum();
    let drag: f64 = lattice.induced_drag(&loads.circulation, 1.0).iter().sum();
    (lift / half, drag / half)
}

pub fn model(aircraft: Aircraft) -> Model {
    Model::new(aircraft, &Control::none()).expect("a model")
}

pub fn sea_level() -> Air {
    Air::at(0.0, 15.0).expect("air")
}
