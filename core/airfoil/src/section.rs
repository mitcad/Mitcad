// SPDX-License-Identifier: MIT
//! A wing's section as the flow studies read it (mitcad#6073): lift, drag
//! and moment over every angle of attack by Reynolds number and by the
//! deflection of a control surface, whatever its source is.

use serde::{Deserialize, Serialize};

use crate::estimate::estimate;
use crate::flap;
use crate::outline::Outline;
use crate::polar::{Polar, Reading, within_a_turn};
use crate::trained;

/// Below this Reynolds number a rough surface's extra drag stays the same.
const ROUGH_FROM: f64 = 1.0e4;

/// Where a section's data come from when nobody gives a table: chosen by
/// name, never changed from one to the other on the way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// The trained model ([`crate::trained`]).
    Model,
    /// The estimate of formulas ([`mod@crate::estimate`]).
    Estimate,
}

impl Source {
    /// The section's data from its outline, on a wing of an aspect ratio.
    pub fn polar(self, outline: &Outline, aspect: f64) -> Result<Polar, String> {
        match self {
            Source::Model => trained::polar(outline, aspect),
            Source::Estimate => estimate(outline, aspect),
        }
    }
}

/// The data of a section over all angles.
pub trait SectionData: Send + Sync {
    /// At an angle of attack (radians, any), a Reynolds number and a
    /// control surface's deflection (radians, trailing edge down positive).
    fn at(&self, alpha: f64, reynolds: f64, deflection: f64) -> Reading;

    /// The angles of the negative and the positive stall (radians).
    fn stall(&self, reynolds: f64, deflection: f64) -> (f64, f64);

    /// Whether its source stands behind it at a Reynolds number.
    fn trusts(&self, reynolds: f64) -> bool;
}

/// A polar without a control surface: a deflection changes nothing.
impl SectionData for Polar {
    fn at(&self, alpha: f64, reynolds: f64, _deflection: f64) -> Reading {
        Polar::at(self, alpha, reynolds)
    }

    fn stall(&self, reynolds: f64, _deflection: f64) -> (f64, f64) {
        self.stalls(reynolds)
    }

    fn trusts(&self, reynolds: f64) -> bool {
        Polar::trusts(self, reynolds)
    }
}

/// A section with or without a control surface.
#[derive(Clone, Debug)]
pub struct Section {
    polar: Polar,
    hinge: Option<f64>,
    /// The thickness of a rough section.
    rough: Option<f64>,
    /// The lift slope a control surface's effect is counted with.
    slope: f64,
}

impl Section {
    /// The section's data from its outline by a source, on a wing of an
    /// aspect ratio, with a control surface behind `hinge` (in chords; 0:
    /// the whole section turns).
    /// `rough` is a surface whose flow is turbulent from the nose, as a 3D
    /// printed skin's.
    pub fn from_outline(
        source: Source,
        outline: &Outline,
        aspect: f64,
        hinge: Option<f64>,
        rough: bool,
    ) -> Result<Section, String> {
        let section = Self::new(source.polar(outline, aspect)?, hinge);
        Ok(if rough {
            section.roughened(outline.thickness())
        } else {
            section
        })
    }

    /// The section with a surface whose flow is turbulent from the nose, by
    /// its thickness.
    pub fn roughened(mut self, thickness: f64) -> Section {
        self.rough = Some(thickness);
        self
    }

    /// The section's data from a polar, as from a table
    /// ([`crate::table::polar`]).
    pub fn new(polar: Polar, hinge: Option<f64>) -> Section {
        let (sum, count) = polar.curves().fold((0.0, 0.0), |(s, n), (_, curve)| {
            (s + curve.slope(), n + 1.0)
        });
        Self {
            polar,
            hinge,
            rough: None,
            slope: sum / count,
        }
    }

    /// The section's polar with its control surface at rest and its surface
    /// smooth.
    pub fn polar(&self) -> &Polar {
        &self.polar
    }

    /// How far a deflection worth the angle `worth` moves the negative and
    /// the positive stall, `(low, high)` with the control surface at rest, to
    /// smaller angles: by the part of `worth` that does not go into the
    /// highest lift.
    fn sooner(&self, worth: f64, reynolds: f64, (low, high): (f64, f64)) -> (f64, f64) {
        let moved = |toward: bool, stall: f64| {
            let lifts = if toward {
                flap::GAIN * worth.abs()
            } else {
                let highest = self.polar.at(stall, reynolds).cl.abs();
                (flap::LOSS * worth.abs()).min(flap::MOST_LOST * highest / self.slope)
            };
            worth - lifts.copysign(worth)
        };
        (moved(worth < 0.0, low), moved(worth > 0.0, high))
    }

    /// What a rough surface adds to the drag: the friction of a layer
    /// turbulent from the nose over a smooth plate's, whose layer begins
    /// laminar (Prandtl and Schlichting's law with and without the laminar
    /// front), on both sides, with a factor for the thickness. The highest
    /// lift is left as it is, though a rough nose lowers it: how much at
    /// model sizes is not known, so a rough study warns of its stall speed.
    fn rough_drag(&self, reynolds: f64) -> f64 {
        self.rough.map_or(0.0, |thickness| {
            let reynolds = reynolds.max(ROUGH_FROM);
            let turbulent = 0.455 / reynolds.log10().powf(2.58);
            let laminar = 1.328 / reynolds.sqrt();
            let smooth = laminar.max(turbulent - 1700.0 / reynolds);
            let form = 1.0 + 2.0 * thickness + 60.0 * thickness.powi(4);
            2.0 * form * (turbulent - smooth).max(0.0)
        })
    }
}

impl SectionData for Section {
    /// A deflection worth an angle `w` lifts the curve by `w` times the
    /// slope at small angles, but the highest lift only by a part of that
    /// ([`flap::GAIN`], [`flap::LOSS`], [`flap::MOST_LOST`]): so the curve is
    /// moved by the other part along the angles and by this one along the
    /// lift, the parts changing evenly from one stall to the other.
    fn at(&self, alpha: f64, reynolds: f64, deflection: f64) -> Reading {
        let mut reading = match self.hinge {
            // The whole section turns.
            Some(0.0) => self.polar.at(alpha + deflection, reynolds),
            Some(hinge) if deflection != 0.0 => {
                let alpha = within_a_turn(alpha);
                let worth = flap::worth(hinge, deflection);
                let (low, high) = self.polar.stalls(reynolds);
                let (at_low, at_high) = self.sooner(worth, reynolds, (low, high));
                let (first, last) = (low - at_low, high - at_high);
                // Whole between the stalls, where it was measured; a flap in
                // the flow from the side or behind does nothing.
                let fade = if alpha < first {
                    alpha.cos() / first.cos()
                } else if alpha > last {
                    alpha.cos() / last.cos()
                } else {
                    1.0
                }
                .clamp(0.0, 1.0);
                let share = ((alpha - first) / (last - first)).clamp(0.0, 1.0);
                let along = fade * (at_low + share * (at_high - at_low));
                let mut reading = self.polar.at(alpha + along, reynolds);
                let lift = self.slope * (fade * worth - along);
                reading.cl += lift;
                reading.attached_lift += lift;
                reading.cm += flap::moment(hinge, deflection) * fade;
                reading.cd += flap::drag(hinge, deflection);
                reading
            }
            _ => self.polar.at(alpha, reynolds),
        };
        reading.cd += self.rough_drag(reynolds);
        reading
    }

    fn stall(&self, reynolds: f64, deflection: f64) -> (f64, f64) {
        let (low, high) = self.polar.stalls(reynolds);
        if self.hinge == Some(0.0) {
            return (low - deflection, high - deflection);
        }
        let worth = self
            .hinge
            .map_or(0.0, |hinge| flap::worth(hinge, deflection));
        let (at_low, at_high) = self.sooner(worth, reynolds, (low, high));
        (low - at_low, high - at_high)
    }

    fn trusts(&self, reynolds: f64) -> bool {
        self.polar.trusts(reynolds)
    }
}
