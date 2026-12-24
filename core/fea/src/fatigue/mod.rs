// SPDX-License-Identifier: MIT
//! Fatigue by the stress life method (mitcad#6150): how many times a load
//! may repeat before a crack starts, from the stresses a linear static
//! analysis left at the bodies' surface nodes.
//!
//! - [`curve`]: the S-N curve of the material's smooth specimen (its own
//!   table, or for steels an estimate from the tensile strength) and the
//!   part's, lowered by the surface finish, the size, the kind of loading,
//!   the reliability and a notch that is not modelled.
//! - [`rainflow`]: a load history as cycles (ASTM E1049).
//! - [`evaluate`]: each surface node's stress amplitude and mean, the mean
//!   stress correction, Miner's sum, the life and the factor the loads may
//!   be multiplied by.
//!
//! Sources: Budynas and Nisbett, *Shigley's Mechanical Engineering Design*,
//! 11th edition, chapter 6 (the S-N line, the modifying factors, the mean
//! stress lines; the 10th edition's finish factors beside them); ASTM
//! E1049-85 sections 5.4.4 and 5.4.5 (rainflow counting); Miner, *Cumulative
//! damage in fatigue*, 1945; Haibach, *Betriebsfestigkeit* (the line under the
//! endurance limit); ASME III NB-3222.4(e)(5) (load cycles that take turns).
//! Each constant names its equation or table.
//!
//! What it does not do: strain life (stresses over the yield strength, lives
//! under a thousand cycles), critical planes, welds, crack growth.
//!
//! Stresses are in megapascals and lengths in millimetres here, unlike the
//! rest of the crate: the factors' formulas hold in those units only.

pub mod curve;
pub mod evaluate;
pub mod rainflow;
#[cfg(test)]
mod tests;

pub use curve::{FactorValues, Finish, Loading, PartCurve, PartFactors, Reliability, SnCurve};
pub use evaluate::{
    BodyFatigue, BodyWorst, Criterion, CyclePart, CycleStress, EventLoad, EventShare, FatigueEvent,
    FatigueField, FatigueSettings, MeanStress, Together, evaluate,
};
pub use rainflow::{CountedCycle, rainflow, rainflow_repeating, reversals};
