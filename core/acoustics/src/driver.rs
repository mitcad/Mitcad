// SPDX-License-Identifier: MIT
//! A driver's and a passive radiator's values: the full set from what a data
//! sheet gives, and the values that contradict each other (the small signal
//! values of Thiele and Small; Small, "Direct-Radiator Loudspeaker System
//! Analysis", 1972).
//!
//! Four products and one sum tie the values together:
//!
//! - `Fs² Mms Cms = 1 / 4π²`
//! - `Vas = ρ c² Sd² Cms`
//! - `Qms Rms = 2π Fs Mms`
//! - `Qes Bl² = 2π Fs Mms Re`
//! - `1/Qts = 1/Qms + 1/Qes`
//!
//! The moving mass Mms has the air's load on both faces, as data sheets
//! give it.

use std::f64::consts::{PI, TAU};

use crate::air::{Air, REFERENCE_PRESSURE, decibels};
use crate::error::{AcousticsError, setup};

/// One of a driver's values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Quantity {
    /// The voice coil's resistance, Ω.
    Re,
    /// The voice coil's inductance, H.
    Le,
    /// The motor's force factor, N/A.
    Bl,
    /// The moving mass with its air, kg.
    Mms,
    /// The suspension's compliance, m/N.
    Cms,
    /// The suspension's mechanical resistance, kg/s.
    Rms,
    /// The cone's moving area, m².
    Sd,
    /// The excursion one way the motor stays linear to, m.
    Xmax,
    /// The resonance in free air, Hz.
    Fs,
    /// The Q of the resonance by the suspension's losses.
    Qms,
    /// The Q of the resonance by the motor.
    Qes,
    /// The Q of the resonance by both.
    Qts,
    /// The air as stiff as the suspension, m³.
    Vas,
    /// The level at 1 m for 2.83 V in half space, dB.
    Sensitivity,
    /// The rated impedance, Ω.
    RatedImpedance,
    /// The rated power, W.
    Power,
}

impl Quantity {
    /// Every value, in the order a form shows them.
    pub const ALL: [Quantity; 16] = [
        Quantity::Re,
        Quantity::Le,
        Quantity::Bl,
        Quantity::Mms,
        Quantity::Cms,
        Quantity::Rms,
        Quantity::Sd,
        Quantity::Xmax,
        Quantity::Fs,
        Quantity::Qms,
        Quantity::Qes,
        Quantity::Qts,
        Quantity::Vas,
        Quantity::Sensitivity,
        Quantity::RatedImpedance,
        Quantity::Power,
    ];

    /// Its usual short name (`Mms`).
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Re => "Re",
            Self::Le => "Le",
            Self::Bl => "Bl",
            Self::Mms => "Mms",
            Self::Cms => "Cms",
            Self::Rms => "Rms",
            Self::Sd => "Sd",
            Self::Xmax => "Xmax",
            Self::Fs => "Fs",
            Self::Qms => "Qms",
            Self::Qes => "Qes",
            Self::Qts => "Qts",
            Self::Vas => "Vas",
            Self::Sensitivity => "Sensitivity",
            Self::RatedImpedance => "Rated impedance",
            Self::Power => "Rated power",
        }
    }

    fn place(self) -> usize {
        self as usize
    }
}

/// A driver's values as far as they are known.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DriverValues([Option<f64>; Quantity::ALL.len()]);

impl DriverValues {
    /// No value known.
    pub fn new() -> Self {
        Self::default()
    }

    /// The value, when it is known.
    pub fn get(&self, quantity: Quantity) -> Option<f64> {
        self.0[quantity.place()]
    }

    /// Sets or takes away a value.
    pub fn set(&mut self, quantity: Quantity, value: Option<f64>) {
        self.0[quantity.place()] = value;
    }

    /// The same with one value more.
    pub fn with(mut self, quantity: Quantity, value: f64) -> Self {
        self.set(quantity, Some(value));
        self
    }

    /// The known values, in the order of [`Quantity::ALL`].
    pub fn known(&self) -> impl Iterator<Item = (Quantity, f64)> + '_ {
        Quantity::ALL
            .into_iter()
            .filter_map(|quantity| self.get(quantity).map(|value| (quantity, value)))
    }
}

/// A given value that the other values contradict.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contradiction {
    /// The value.
    pub quantity: Quantity,
    /// As it was given.
    pub given: f64,
    /// As it follows from the others.
    pub follows: f64,
}

impl Contradiction {
    /// How far the given value is off: a share of the one that follows, or
    /// dB of a sensitivity.
    pub fn difference(&self) -> f64 {
        if self.quantity == Quantity::Sensitivity {
            self.given - self.follows
        } else {
            self.given / self.follows - 1.0
        }
    }
}

/// The full set that follows from the given values.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Completed {
    /// The given values, unchanged, and those that follow from them.
    pub values: DriverValues,
    /// Those that follow.
    pub derived: Vec<Quantity>,
    /// The given values that the others contradict by more than the
    /// tolerance.
    pub contradictions: Vec<Contradiction>,
}

/// The difference between a data sheet's values that rounding explains.
pub const TOLERANCE: f64 = 0.05;

/// The same of a sensitivity, dB: sheets give it over a band, not at the
/// flat part that follows from the values.
pub const SENSITIVITY_TOLERANCE: f64 = 2.0;

/// A product of powers of the values that is a constant; the first one is
/// the value the others are said to give.
struct Product {
    powers: Vec<(Quantity, f64)>,
    constant: f64,
}

impl Product {
    /// The logarithm's part of the known values, and the unknown ones.
    fn split(&self, values: &DriverValues) -> (f64, Vec<(Quantity, f64)>) {
        let mut rest = self.constant.ln();
        let mut unknown = Vec::new();
        for (quantity, power) in &self.powers {
            match values.get(*quantity) {
                Some(value) => rest -= power * value.ln(),
                None => unknown.push((*quantity, *power)),
            }
        }
        (rest, unknown)
    }

    /// The value of `quantity` that the others give.
    fn gives(&self, quantity: Quantity, values: &DriverValues) -> Option<f64> {
        let mut others = *values;
        others.set(quantity, None);
        let (rest, unknown) = self.split(&others);
        match unknown[..] {
            [(_, power)] => Some((rest / power).exp()),
            _ => None,
        }
    }
}

fn products(air: &Air) -> [Product; 4] {
    use Quantity::*;
    let product = |powers: &[(Quantity, f64)], constant| Product {
        powers: powers.to_vec(),
        constant,
    };
    [
        product(&[(Fs, 2.0), (Mms, 1.0), (Cms, 1.0)], 1.0 / (4.0 * PI * PI)),
        product(&[(Vas, 1.0), (Sd, -2.0), (Cms, -1.0)], air.stiffness()),
        product(&[(Qms, 1.0), (Rms, 1.0), (Fs, -1.0), (Mms, -1.0)], TAU),
        product(
            &[(Qes, 1.0), (Bl, 2.0), (Fs, -1.0), (Mms, -1.0), (Re, -1.0)],
            TAU,
        ),
    ]
}

/// The total Q's tie: the value of `quantity` that the other two give; none
/// when they cannot.
fn q_gives(quantity: Quantity, values: &DriverValues) -> Option<f64> {
    let share = |quantity| values.get(quantity).map(|q| 1.0 / q);
    let one = match quantity {
        Quantity::Qts => share(Quantity::Qms)? + share(Quantity::Qes)?,
        Quantity::Qms => share(Quantity::Qts)? - share(Quantity::Qes)?,
        Quantity::Qes => share(Quantity::Qts)? - share(Quantity::Qms)?,
        _ => return None,
    };
    (one > 1e-9).then(|| 1.0 / one)
}

/// The level at 1 m in half space for 2.83 V, over the resonance and below
/// the coil's inductance: `p = ρ Sd Bl U / (2π Re Mms)`.
fn sensitivity(air: &Air, values: &DriverValues) -> Option<f64> {
    let of = |quantity| values.get(quantity);
    let acceleration = of(Quantity::Bl)? * 2.83 / (of(Quantity::Re)? * of(Quantity::Mms)?);
    let pressure = air.density * of(Quantity::Sd)? * acceleration / TAU;
    Some(decibels(pressure / REFERENCE_PRESSURE))
}

/// Works out every value that follows from the given ones, and names those
/// that contradict each other by more than `tolerance` (a share;
/// [`TOLERANCE`]). A given value is never changed. Values that are not over
/// zero are refused.
pub fn complete(
    given: &DriverValues,
    air: &Air,
    tolerance: f64,
) -> Result<Completed, AcousticsError> {
    for (quantity, value) in given.known() {
        // A coil may have no inductance worth telling.
        let least = if quantity == Quantity::Le {
            -1e-300
        } else {
            0.0
        };
        if !value.is_finite() || (quantity != Quantity::Sensitivity && value <= least) {
            let symbol = quantity.symbol();
            return setup(format!("the driver's {symbol} must be over zero"));
        }
    }
    let products = products(air);
    let mut values = *given;
    let mut derived = Vec::new();
    while follow(&products, &mut values, &mut derived) {}
    let was_given = |quantity: Quantity| given.get(quantity).is_some();
    let mut contradictions = Vec::new();
    for product in &products {
        // The value to name: the first of the product's that was given.
        let mut named = product.powers.iter().map(|(quantity, _)| *quantity);
        let Some(quantity) = named.find(|quantity| was_given(*quantity)) else {
            continue;
        };
        if let (Some(value), Some(follows)) =
            (values.get(quantity), product.gives(quantity, &values))
        {
            contradictions.push(Contradiction {
                quantity,
                given: value,
                follows,
            });
        }
    }
    let of_q = [Quantity::Qts, Quantity::Qes, Quantity::Qms];
    if let Some(quantity) = of_q.into_iter().find(|quantity| was_given(*quantity))
        && let (Some(value), Some(follows)) = (values.get(quantity), q_gives(quantity, &values))
    {
        contradictions.push(Contradiction {
            quantity,
            given: value,
            follows,
        });
    }
    // A total Q over one of its parts leaves the other none.
    if let Some(total) = values.get(Quantity::Qts) {
        for part in [Quantity::Qes, Quantity::Qms] {
            if let Some(value) = values.get(part)
                && total > value * (1.0 + tolerance)
                && !contradictions.iter().any(|c| c.quantity == Quantity::Qts)
            {
                contradictions.push(Contradiction {
                    quantity: Quantity::Qts,
                    given: total,
                    follows: value,
                });
            }
        }
    }
    contradictions.retain(|c| c.difference().abs() > tolerance);
    if let Some(follows) = sensitivity(air, &values) {
        match given.get(Quantity::Sensitivity) {
            None => {
                values.set(Quantity::Sensitivity, Some(follows));
                derived.push(Quantity::Sensitivity);
            }
            Some(value) if (value - follows).abs() > SENSITIVITY_TOLERANCE => {
                contradictions.push(Contradiction {
                    quantity: Quantity::Sensitivity,
                    given: value,
                    follows,
                });
            }
            Some(_) => {}
        }
    }
    Ok(Completed {
        values,
        derived,
        contradictions,
    })
}

/// Sets the next value (or two) that follow; false when none does.
fn follow(products: &[Product; 4], values: &mut DriverValues, derived: &mut Vec<Quantity>) -> bool {
    let mut take = |values: &mut DriverValues, quantity: Quantity, value: f64| {
        let good = value.is_finite() && value > 0.0;
        if good {
            values.set(quantity, Some(value));
            derived.push(quantity);
        }
        good
    };
    for product in products {
        let (rest, unknown) = product.split(values);
        if let [(quantity, power)] = unknown[..]
            && take(values, quantity, (rest / power).exp())
        {
            return true;
        }
    }
    for quantity in [Quantity::Qts, Quantity::Qes, Quantity::Qms] {
        if values.get(quantity).is_none()
            && let Some(value) = q_gives(quantity, values)
            && take(values, quantity, value)
        {
            return true;
        }
    }
    // Two products with the same two unknown values.
    for (index, first) in products.iter().enumerate() {
        for second in &products[index + 1..] {
            let (one, a) = first.split(values);
            let (two, b) = second.split(values);
            let ([(x, ax), (y, ay)], [(bq, b0), (br, b1)]) = (&a[..], &b[..]) else {
                continue;
            };
            let (bx, by) = if (bq, br) == (x, y) {
                (*b0, *b1)
            } else if (bq, br) == (y, x) {
                (*b1, *b0)
            } else {
                continue;
            };
            let determinant = ax * by - ay * bx;
            if determinant.abs() < 1e-9 {
                continue;
            }
            let first_value = ((one * by - two * ay) / determinant).exp();
            let second_value = ((ax * two - bx * one) / determinant).exp();
            if take(values, *x, first_value) && take(values, *y, second_value) {
                return true;
            }
        }
    }
    false
}

/// A driver with every value the calculations need.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Driver {
    /// The voice coil's resistance, Ω.
    pub re: f64,
    /// The voice coil's inductance, H.
    pub le: f64,
    /// The motor's force factor, N/A.
    pub bl: f64,
    /// The moving mass with its air, kg.
    pub mms: f64,
    /// The suspension's compliance, m/N.
    pub cms: f64,
    /// The suspension's mechanical resistance, kg/s.
    pub rms: f64,
    /// The cone's moving area, m².
    pub sd: f64,
    /// The excursion one way the motor stays linear to, m.
    pub xmax: Option<f64>,
    /// The rated impedance, Ω.
    pub rated_impedance: Option<f64>,
    /// The rated power, W.
    pub power: Option<f64>,
}

/// The value needed, or the refusal that names it.
fn needed(values: &DriverValues, quantity: Quantity) -> Result<f64, AcousticsError> {
    values.get(quantity).ok_or_else(|| {
        let symbol = quantity.symbol();
        AcousticsError::Setup(format!(
            "the driver's {symbol} is missing and does not follow from its other values"
        ))
    })
}

impl Driver {
    /// The driver of the given values, completed; the first missing value
    /// is named.
    pub fn from_values(given: &DriverValues, air: &Air) -> Result<Self, AcousticsError> {
        let values = complete(given, air, TOLERANCE)?.values;
        let need = |quantity| needed(&values, quantity);
        Ok(Self {
            re: need(Quantity::Re)?,
            le: values.get(Quantity::Le).unwrap_or(0.0),
            bl: need(Quantity::Bl)?,
            mms: need(Quantity::Mms)?,
            cms: need(Quantity::Cms)?,
            rms: need(Quantity::Rms)?,
            sd: need(Quantity::Sd)?,
            xmax: values.get(Quantity::Xmax),
            rated_impedance: values.get(Quantity::RatedImpedance),
            power: values.get(Quantity::Power),
        })
    }

    /// The resonance in free air, Hz.
    pub fn fs(&self) -> f64 {
        1.0 / (TAU * (self.mms * self.cms).sqrt())
    }

    /// The Q of the resonance by the suspension's losses.
    pub fn qms(&self) -> f64 {
        TAU * self.fs() * self.mms / self.rms
    }

    /// The Q of the resonance by the motor, with a resistance (Ω) of the
    /// source and the cable in series.
    pub fn qes(&self, source_resistance: f64) -> f64 {
        TAU * self.fs() * self.mms * (self.re + source_resistance) / (self.bl * self.bl)
    }

    /// The Q of the resonance by both.
    pub fn qts(&self, source_resistance: f64) -> f64 {
        1.0 / (1.0 / self.qms() + 1.0 / self.qes(source_resistance))
    }

    /// The air as stiff as the suspension, m³.
    pub fn vas(&self, air: &Air) -> f64 {
        air.stiffness() * self.sd * self.sd * self.cms
    }

    /// The radius of a flat piston of the cone's area, m.
    pub fn radius(&self) -> f64 {
        (self.sd / PI).sqrt()
    }

    /// Its full set of values.
    pub fn values(&self, air: &Air) -> DriverValues {
        let mut values = DriverValues::new()
            .with(Quantity::Re, self.re)
            .with(Quantity::Le, self.le)
            .with(Quantity::Bl, self.bl)
            .with(Quantity::Mms, self.mms)
            .with(Quantity::Cms, self.cms)
            .with(Quantity::Rms, self.rms)
            .with(Quantity::Sd, self.sd)
            .with(Quantity::Fs, self.fs())
            .with(Quantity::Qms, self.qms())
            .with(Quantity::Qes, self.qes(0.0))
            .with(Quantity::Qts, self.qts(0.0))
            .with(Quantity::Vas, self.vas(air));
        values.set(Quantity::Xmax, self.xmax);
        values.set(Quantity::RatedImpedance, self.rated_impedance);
        values.set(Quantity::Power, self.power);
        values.set(Quantity::Sensitivity, sensitivity(air, &values));
        values
    }

    /// The frequency from which a rigid piston of the cone's area is no
    /// longer to be trusted: where the way round it is [`RIGID_WAYS`] waves
    /// long (`k a` = 2). A rule of thumb: the cone's own first bending mode
    /// is not among a driver's values, and the results say so.
    pub fn rigid_until(&self, air: &Air) -> f64 {
        RIGID_WAYS * air.sound_speed / (TAU * self.radius())
    }
}

/// The waves on a cone's circumference up to which it counts as one rigid
/// piece ([`Driver::rigid_until`]).
pub const RIGID_WAYS: f64 = 2.0;

/// A passive radiator: a cone without a motor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PassiveRadiator {
    /// The moving mass with its air and any added mass, kg.
    pub mms: f64,
    /// The suspension's compliance, m/N.
    pub cms: f64,
    /// The suspension's mechanical resistance, kg/s.
    pub rms: f64,
    /// The cone's moving area, m².
    pub sd: f64,
    /// The excursion one way it may go to, m.
    pub xmax: Option<f64>,
}

impl PassiveRadiator {
    /// The radiator of the given values (as a driver's, without its motor).
    pub fn from_values(given: &DriverValues, air: &Air) -> Result<Self, AcousticsError> {
        let values = complete(given, air, TOLERANCE)?.values;
        let need = |quantity| needed(&values, quantity);
        Ok(Self {
            mms: need(Quantity::Mms)?,
            cms: need(Quantity::Cms)?,
            rms: need(Quantity::Rms)?,
            sd: need(Quantity::Sd)?,
            xmax: values.get(Quantity::Xmax),
        })
    }

    /// Its resonance in free air, Hz.
    pub fn fs(&self) -> f64 {
        1.0 / (TAU * (self.mms * self.cms).sqrt())
    }
}
