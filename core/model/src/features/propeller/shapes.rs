// SPDX-License-Identifier: MIT
//! A blade's sections where their shape depends on the chord (mitcad#8138): a
//! plate that is equally thick however wide it is, and any section with a
//! least thickness, which on a chord of 1 are the thicker the narrower the
//! blade is. The other sections are one outline for all chords
//! (`blade.rs`).
//!
//! Every one is fitted on the same stations, found once for the chords the
//! blade has near each of its stations ([`Varying::new`]), so the outlines
//! blend as the fixed ones do.

use std::rc::Rc;

use super::outline::{Outline, Round};
use crate::sketch::airfoil::{
    CurvedPlate, Held, Offsets, Side, SurfacePoint, Surfaces, UnitSection, UnitTrailingEdge,
};

/// A section with its camber turned over, as a wind turbine's blade has it
/// (mitcad#8139): in a mirror at its chord, its two surfaces changing places,
/// so that the upper one stays on the side of the placement's normal.
pub(super) struct TurnedOver<S>(pub(super) S);

impl<S: std::ops::Deref<Target: Surfaces>> Surfaces for TurnedOver<S> {
    fn at(&self, side: Side, s: f64) -> SurfacePoint {
        let other = match side {
            Side::Upper => Side::Lower,
            Side::Lower => Side::Upper,
        };
        let point = self.0.at(other, s);
        let over = |[x, y]: [f64; 2]| [x, -y];
        SurfacePoint {
            at: over(point.at),
            derivative: over(point.derivative),
        }
    }

    fn breaks(&self) -> Vec<f64> {
        self.0.breaks()
    }

    fn check(&self) -> Result<(), String> {
        self.0.check()
    }
}

/// A station's section by what it is made from.
#[derive(Clone)]
pub(super) enum Shape {
    Airfoil(Rc<dyn Surfaces>),
    Round(Round),
    /// Millimeters, then shares of the chord.
    Plate {
        thickness: f64,
        camber: f64,
        position: f64,
        /// Bent to its lower side.
        turned_over: bool,
    },
}

/// See the module.
#[derive(Clone)]
pub(super) struct Varying {
    shapes: Vec<Shape>,
    /// The least thickness, mm.
    least: Option<f64>,
    /// The twist axis on the chord.
    axis: f64,
    /// The knots every section is fitted on.
    knots: Vec<f64>,
}

impl std::fmt::Debug for Varying {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Varying")
            .field("sections", &self.shapes.len())
            .field("least", &self.least)
            .finish_non_exhaustive()
    }
}

/// `shape` on a chord of 1 for the chord `chord`, given to `then`.
fn on_chord<R>(
    shape: &Shape,
    least: Option<f64>,
    chord: f64,
    then: impl FnOnce(&dyn Surfaces) -> Result<R, String>,
) -> Result<R, String> {
    match shape {
        Shape::Round(round) => then(round),
        Shape::Plate {
            thickness,
            camber,
            position,
            turned_over,
        } => {
            let thickness = least.map_or(*thickness, |least| least.max(*thickness));
            let plate = CurvedPlate::new(thickness / chord, *camber, *position)?;
            let plate = Offsets::new(plate, UnitTrailingEdge::AsDefined);
            if *turned_over {
                then(&TurnedOver(&plate))
            } else {
                then(&plate)
            }
        }
        Shape::Airfoil(airfoil) => match least {
            Some(least) => then(&Held::new(&**airfoil, least / chord)?),
            None => then(&**airfoil),
        },
    }
}

impl Varying {
    /// Of the stations' shapes, whose blade has the chords `chords[i]`
    /// around the station `i`.
    pub(super) fn new(
        shapes: Vec<Shape>,
        least: Option<f64>,
        axis: f64,
        chords: &[[f64; 3]],
    ) -> Result<Self, String> {
        let mut taken = Vec::new();
        for (shape, chords) in shapes.iter().zip(chords) {
            for chord in chords {
                let section = on_chord(shape, least, *chord, |s| UnitSection::fit(&[s]))?;
                taken.push(section[0].upper.distinct_knots().0);
            }
        }
        // A section fitted on more stations than it needs is as near.
        let mut knots: Vec<f64> = taken.into_iter().flatten().collect();
        knots.sort_by(f64::total_cmp);
        // Two breaks next to each other share one, as in a fit of all.
        knots.dedup_by(|b, a| *b - *a < 1e-3);
        let last = knots.len() - 1;
        knots[last] = 1.0;
        Ok(Self {
            shapes,
            least,
            axis,
            knots,
        })
    }

    /// The section of `station` where the chord is `chord`.
    pub(super) fn section(&self, station: usize, chord: f64) -> Result<UnitSection, String> {
        on_chord(&self.shapes[station], self.least, chord, |surfaces| {
            surfaces.check()?;
            Ok(UnitSection::on_stations(surfaces, &self.knots))
        })
    }

    /// Its outline from the blade's axis; `own`, the station's, where no such
    /// section can be made, which [`super::blade::Blade::new`] refuses.
    pub(super) fn outline(&self, station: usize, chord: f64, own: &Outline) -> Outline {
        let round = match &self.shapes[station] {
            Shape::Round(round) => Some(*round),
            _ => None,
        };
        let axis = if round.is_some() { 0.5 } else { self.axis };
        on_chord(&self.shapes[station], self.least, chord, |surfaces| {
            let curves = UnitSection::curves_on_stations(surfaces, &self.knots);
            Ok(Outline::of(curves, axis, round))
        })
        .unwrap_or_else(|_| own.clone())
    }
}
