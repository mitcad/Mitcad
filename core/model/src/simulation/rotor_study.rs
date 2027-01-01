// SPDX-License-Identifier: MIT
//! What the kinds of study that read a rotor have in common, a propeller's
//! (mitcad#6074), a wind turbine's (mitcad#8139) and a fan's (mitcad#8138):
//! the document prepares, solves and keeps them by this one trait
//! (`document/simulation_propeller.rs`).

use mitcad_propeller::Control;

use super::SimulationStudy;
use super::blades::BladeSurface;
use super::light_results::LightResults;
use crate::transform::Transform;

/// The own values of a study of a rotor.
pub trait RotorStudy: Clone + Send + Sync + 'static {
    /// What is read off the study's bodies.
    type Reading: Send + Sync + 'static;
    type Results: LightResults;

    /// The values of a study of this kind; none of another.
    fn of(study: &SimulationStudy) -> Option<&Self>;

    /// Why a study of another kind is refused, in words.
    fn other_kind(name: &str) -> String;

    /// What keeps the study from being solved besides its bodies.
    fn problems(&self) -> Vec<String>;

    /// The key of the results: the values and each body's shape and place.
    fn key(&self, bodies: &[(u128, Transform)]) -> String;

    /// The key of what is read: the operating point is left out.
    fn blade_key(&self, bodies: &[(u128, Transform)]) -> String;

    fn read(&self, surface: &BladeSurface, control: &Control) -> Result<Self::Reading, String>;

    fn solve(
        &self,
        key: String,
        blades: &Self::Reading,
        control: &Control,
    ) -> Result<Self::Results, String>;
}
