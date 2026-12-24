// SPDX-License-Identifier: MIT
//! The whole pump: the impeller with what it runs in, and its performance.

use std::f64::consts::PI;

use crate::control::Control;
use crate::curve::{self, CurvePoint};
use crate::design_flow::{self, DesignFlow};
use crate::error::{PumpError, SPECIFIC_SPEEDS};
use crate::impeller::Impeller;
use crate::liquid::Liquid;
use crate::losses::{self, Balance};
use crate::suction::{self, SuctionHead};

/// A wear ring: the narrow gap that parts the outlet's pressure from the
/// inlet's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    pub diameter: f64,
    pub gap: f64,
    pub length: f64,
}

/// A volute casing with the nozzle after it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Casing {
    /// The smallest section, where the spiral ends.
    pub throat_area: f64,
    /// The spiral's inner diameter and width.
    pub base_diameter: f64,
    pub width: f64,
    /// Where the spiral begins, from the tongue, rad.
    pub tongue_angle: f64,
    pub nozzle_length: f64,
    pub nozzle_diameter: f64,
}

impl Casing {
    /// A volute that suits an impeller, around a throat of `throat_area`.
    /// Its other proportions are assumptions near the published volutes of
    /// the README's pumps: a base diameter of 1.1 D₂, a width of
    /// b₂ + 0.04 D₂, a tongue at 30°, and a nozzle as long as D₂ that opens
    /// by 8°.
    pub fn around(impeller: &Impeller, throat_area: f64) -> Self {
        let diameter = impeller.outlet.diameter;
        let mut casing = Self {
            throat_area,
            base_diameter: 1.1 * diameter,
            width: impeller.outlet.width + 0.04 * diameter,
            tongue_angle: 30f64.to_radians(),
            nozzle_length: diameter,
            nozzle_diameter: 0.0,
        };
        casing.nozzle_diameter =
            casing.throat_diameter() + 2.0 * diameter * 4f64.to_radians().tan();
        casing
    }

    /// The diameter of a circle of the throat's area.
    pub fn throat_diameter(&self) -> f64 {
        (4.0 * self.throat_area / PI).sqrt()
    }
}

/// A pump to calculate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pump {
    pub impeller: Impeller,
    /// rad/s.
    pub omega: f64,
    pub liquid: Liquid,
    /// The ring at the suction opening, and one behind the impeller when
    /// it has one (with balance holes).
    pub front_ring: Ring,
    pub rear_ring: Option<Ring>,
    /// The equivalent sand roughness of the channels (impeller and casing)
    /// and of the impeller's outer faces.
    pub roughness: f64,
    pub outer_roughness: f64,
    /// The gap between the impeller's outer faces and the casing.
    pub side_gap: f64,
    /// The casing; none: one that suits the impeller
    /// ([`design_flow::suiting_throat`]).
    pub casing: Option<Casing>,
}

impl Pump {
    /// A pump of which only the impeller, the ring's diameter and gap and
    /// the roughness are known: a ring 0.07 D₂ long and side gaps of
    /// 0.03 D₂ (the proportions of the README's pump A), no ring behind the
    /// impeller.
    pub fn of_impeller(
        impeller: Impeller,
        omega: f64,
        liquid: Liquid,
        ring_diameter: f64,
        ring_gap: f64,
        roughness: f64,
    ) -> Self {
        let diameter = impeller.outlet.diameter;
        Self {
            impeller,
            omega,
            liquid,
            front_ring: Ring {
                diameter: ring_diameter,
                gap: ring_gap,
                length: 0.07 * diameter,
            },
            rear_ring: None,
            roughness,
            outer_roughness: roughness,
            side_gap: 0.03 * diameter,
            casing: None,
        }
    }

    /// The speed in revolutions a minute.
    pub fn rpm(&self) -> f64 {
        self.omega * 30.0 / PI
    }

    /// The outlet's circumferential speed.
    pub fn outlet_speed(&self) -> f64 {
        self.omega * self.impeller.outlet.diameter / 2.0
    }

    /// Refuses in words what cannot be calculated.
    pub fn check(&self) -> Result<(), PumpError> {
        self.impeller.check()?;
        self.liquid.check()?;
        let refuse_unless = |ok: bool, text: &str| {
            if ok {
                Ok(())
            } else {
                Err(PumpError::Value(text.to_owned()))
            }
        };
        let positive = |v: f64| v.is_finite() && v > 0.0;
        let not_negative = |v: f64| v.is_finite() && v >= 0.0;
        let outlet = &self.impeller.outlet;
        refuse_unless(positive(self.omega), "the rotation speed must be positive")?;
        for ring in std::iter::once(&self.front_ring).chain(self.rear_ring.as_ref()) {
            refuse_unless(positive(ring.gap), "the ring gap must be positive")?;
            refuse_unless(
                positive(ring.length) && positive(ring.diameter),
                "the ring's diameter and length must be positive",
            )?;
            refuse_unless(
                ring.diameter < outlet.diameter,
                "the ring must be smaller than the impeller",
            )?;
            refuse_unless(
                ring.gap < 0.05 * ring.diameter,
                "the ring gap is over a twentieth of the ring's diameter: that is no narrow gap",
            )?;
        }
        refuse_unless(
            not_negative(self.roughness) && not_negative(self.outer_roughness),
            "the roughness must not be negative",
        )?;
        refuse_unless(
            self.roughness < 0.1 * outlet.width,
            "the roughness is over a tenth of the outlet's width",
        )?;
        refuse_unless(positive(self.side_gap), "the side gap must be positive")?;
        if let Some(casing) = &self.casing {
            refuse_unless(
                positive(casing.throat_area),
                "the casing's throat area must be positive",
            )?;
            refuse_unless(
                casing.width.is_finite()
                    && casing.width >= outlet.width
                    && casing.base_diameter.is_finite()
                    && casing.base_diameter > outlet.diameter
                    && (0.0..2.0 * PI).contains(&casing.tongue_angle)
                    && positive(casing.nozzle_length)
                    && positive(casing.nozzle_diameter),
                "the casing does not fit around the impeller",
            )?;
        }
        Ok(())
    }
}

/// n √Q / H^0.75 in rpm, m³/s and m.
pub fn specific_speed(rpm: f64, flow: f64, head: f64) -> f64 {
    rpm * flow.sqrt() / head.powf(0.75)
}

/// What a pump does.
#[derive(Clone, Debug, PartialEq)]
pub struct Performance {
    /// The design flow, taken as the best one, with its range.
    pub flow: DesignFlow,
    /// The balance of head and power at it.
    pub best: Balance,
    pub specific_speed: f64,
    /// The casing used and whether it was assumed.
    pub casing: Casing,
    pub casing_assumed: bool,
    /// The suction head needed at the design flow.
    pub suction: SuctionHead,
    /// From [`crate::CURVE_FROM`] to [`crate::CURVE_TO`] times the design
    /// flow.
    pub curve: Vec<CurvePoint>,
}

impl Performance {
    /// Whether the efficiency still grows where the curve ends: the best
    /// flow may then be larger than the design flow says.
    pub fn grows_past_the_curve(&self) -> bool {
        match self.curve.as_slice() {
            [.., before, last] => last.efficiency > before.efficiency,
            _ => false,
        }
    }
}

/// Calculates a pump: its design flow, the casing when it is not known,
/// the losses there, the curves and the suction head.
pub fn solve(pump: &Pump, control: &Control) -> Result<Performance, PumpError> {
    pump.check()?;
    control.check()?;
    let (flow, casing) = design_flow::find(pump)?;
    control.report(0.3);
    control.check()?;
    let best = losses::at_flow(pump, &casing, flow.flow)?;
    let specific = specific_speed(pump.rpm(), flow.flow, best.head);
    if !SPECIFIC_SPEEDS.contains(&specific) {
        return Err(design_flow::wrong_throat(
            pump,
            flow.suiting_throat,
            PumpError::SpecificSpeed(specific),
        ));
    }
    let curve = curve::around(pump, &casing, &best, control)?;
    control.report(1.0);
    Ok(Performance {
        flow,
        specific_speed: specific,
        casing,
        casing_assumed: pump.casing.is_none(),
        suction: suction::needed(pump, flow.flow + best.leakage),
        best,
        curve,
    })
}
