// SPDX-License-Identifier: MIT
//! Which added mass to move, and how far, for a wanted stability margin
//! (mitcad#6077).
//!
//! The neutral point `x_n` does not move with the masses, so a margin `m` by
//! the mean chord `c` wants the center of gravity at `x_n − m c`. A mass
//! `m_i` of the aircraft's whole mass `M` that moves by `d` moves the center
//! of gravity by `d m_i / M`: it must move by `(x_n − m c − x_cg) M / m_i`.

use crate::aircraft::Mass;

/// A center of gravity this near to the wanted one is there (m).
const THERE: f64 = 0.5e-3;

/// A mass that is not modelled, with its place aft (m).
#[derive(Clone, Debug, PartialEq)]
pub struct PointMass {
    pub name: String,
    /// kg.
    pub mass: f64,
    pub aft: f64,
}

/// What to do for the wanted margin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// The center of gravity is there already.
    Nothing,
    /// Move the mass of this index by so much aft (m, toward the nose
    /// negative). `inside` is whether its new place is known to lie between
    /// the fuselage's ends: without a fuselage nobody knows.
    Move { index: usize, by: f64, inside: bool },
    /// No single mass is enough within the fuselage.
    NotEnough,
    /// There is no added mass to move.
    NoMasses,
}

/// How to reach a stability margin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Advice {
    /// The wanted margin, by the mean chord.
    pub target: f64,
    /// The x of the center of gravity that gives it (m).
    pub center: f64,
    /// How far aft the center of gravity must move (m).
    pub shift: f64,
    pub step: Step,
}

/// Whether a mass is the battery by its name: what a flyer moves first.
fn is_battery(name: &str) -> bool {
    name.to_lowercase().contains("batter")
}

/// The advice for a margin `target`, with the neutral point's x and the
/// mean chord (m), the aircraft's mass, the masses that can be moved and the
/// x of the fuselage's ends. The battery is asked first, then the others
/// from the heaviest on; the first that is enough within the fuselage is
/// taken.
pub fn advise(
    target: f64,
    neutral: f64,
    chord: f64,
    whole: &Mass,
    masses: &[PointMass],
    fuselage: Option<[f64; 2]>,
) -> Advice {
    let center = neutral - target * chord;
    let shift = center - whole.center[0];
    let mut order: Vec<usize> = (0..masses.len()).collect();
    order.sort_by(|&a, &b| {
        let (a, b) = (&masses[a], &masses[b]);
        is_battery(&b.name)
            .cmp(&is_battery(&a.name))
            .then(b.mass.total_cmp(&a.mass))
    });
    let step = if shift.abs() < THERE {
        Step::Nothing
    } else if order.is_empty() {
        Step::NoMasses
    } else {
        order
            .into_iter()
            .map(|index| (index, shift * whole.mass / masses[index].mass))
            .find(|&(index, by)| {
                fuselage.is_none_or(|[nose, tail]| {
                    let to = masses[index].aft + by;
                    to >= nose && to <= tail
                })
            })
            .map_or(Step::NotEnough, |(index, by)| Step::Move {
                index,
                by,
                inside: fuselage.is_some(),
            })
    };
    Advice {
        target,
        center,
        shift,
        step,
    }
}

impl Advice {
    /// In words; `masses` are those it was made with.
    pub fn words(&self, masses: &[PointMass]) -> String {
        let percent = ((1000.0 * self.target).round() / 10.0).to_string();
        let shift = format!("{:.0}", 1e3 * self.shift.abs());
        let aft = self.shift > 0.0;
        match self.step {
            Step::Nothing => {
                format!("The center of gravity gives the wanted stability margin of {percent} %.")
            }
            Step::Move { index, by, inside } => {
                let name = &masses[index].name;
                let way = format!("{:.0}", 1e3 * by.abs());
                match (aft, inside) {
                    (true, true) => format!(
                        "For a stability margin of {percent} % move {name} {way} mm toward the tail. The center of gravity then moves {shift} mm toward the tail."
                    ),
                    (false, true) => format!(
                        "For a stability margin of {percent} % move {name} {way} mm toward the nose. The center of gravity then moves {shift} mm toward the nose."
                    ),
                    (true, false) => format!(
                        "For a stability margin of {percent} % move {name} {way} mm toward the tail. No fuselage is picked: check that it fits there."
                    ),
                    (false, false) => format!(
                        "For a stability margin of {percent} % move {name} {way} mm toward the nose. No fuselage is picked: check that it fits there."
                    ),
                }
            }
            Step::NotEnough if aft => format!(
                "For a stability margin of {percent} % the center of gravity must move {shift} mm toward the tail. No single added mass is enough for that within the fuselage: move several, or add weight in the tail."
            ),
            Step::NotEnough => format!(
                "For a stability margin of {percent} % the center of gravity must move {shift} mm toward the nose. No single added mass is enough for that within the fuselage: move several, or add weight in the nose."
            ),
            Step::NoMasses if aft => format!(
                "For a stability margin of {percent} % the center of gravity must move {shift} mm toward the tail. Give the battery as an added mass to see how far to move it."
            ),
            Step::NoMasses => format!(
                "For a stability margin of {percent} % the center of gravity must move {shift} mm toward the nose. Give the battery as an added mass to see how far to move it."
            ),
        }
    }
}
