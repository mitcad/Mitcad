// SPDX-License-Identifier: MIT
//! What steps a tank's flow: the CPU ([`crate::cpu`]) or the GPU
//! (`crate::gpu`), the same steps on both.

use crate::error::FlowError;
use crate::heat::Push;
use crate::lattice::Q;
use crate::tank::{OPEN, WallCell};

/// The force and torque on the bodies at a step, in the finest box's cells
/// and steps with a density of 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    pub force: [f64; 3],
    pub torque: [f64; 3],
}

/// The density less 1 and the velocity of a cell.
pub type Macro = [f32; 4];

/// Steps a tank's flow.
pub trait Backend {
    /// The device's name for the results.
    fn device(&self) -> String;

    /// Whether every box is at a whole step: false once a stop left a box's
    /// step halfway (mitcad#6426: a CPU box whose one step takes longer
    /// than a second), whose flow is then not kept.
    fn whole(&self) -> bool {
        true
    }

    /// Takes `steps` steps of the outermost box and adds a sample of each;
    /// with `average` the flow of each is added to the mean.
    fn run(
        &mut self,
        steps: usize,
        average: bool,
        samples: &mut Vec<Sample>,
    ) -> Result<(), FlowError>;

    /// Forgets the mean.
    fn restart_mean(&mut self) -> Result<(), FlowError>;

    /// The flow now in a box's own cells ([`crate::tank::Level::grid`]).
    fn now(&mut self, level: usize) -> Result<Vec<Macro>, FlowError>;

    /// The mean flow in a box's own cells; the flow now when nothing was
    /// added to it.
    fn mean(&mut self, level: usize) -> Result<Vec<Macro>, FlowError>;
}

/// Steps the heat of a tank beside its flow ([`crate::heat::WarmTank`]).
pub trait Heat: Backend {
    /// What each of the bodies' cells gave at the temperatures now, in the
    /// order of their records: to the air, to the surroundings, to another
    /// body; and its temperature.
    fn exchanged(&mut self) -> Result<Vec<[f32; 4]>, FlowError>;

    /// The air in each fan's and vent's cells: its velocity first.
    fn zone_air(&mut self) -> Result<Vec<Vec<Macro>>, FlowError>;

    /// Moves each body's temperature and sets what the fans and vents do.
    fn adjust(&mut self, shifts: &[f32], pushes: &[Push]) -> Result<(), FlowError>;

    /// The temperatures now in a box's own cells.
    fn warm_now(&mut self, level: usize) -> Result<Vec<f32>, FlowError>;

    /// Their mean, as [`Backend::mean`].
    fn warm_mean(&mut self, level: usize) -> Result<Vec<f32>, FlowError>;
}

/// What the walls of a cell send back at the next step, by the direction in
/// which it arrives, from its populations before and after the collision
/// ((E.1) to (E.3) and the moving walls' part).
#[inline]
pub fn reflect(wall: &WallCell, before: &[f32; Q], after: &[f32; Q]) -> [f32; Q] {
    let mut back = [0.0; Q];
    for (i, q) in wall.q.iter().enumerate() {
        if *q > OPEN {
            let j = 26 - i;
            let at_wall = (1.0 - q) * before[i] + q * after[i];
            back[j] = (at_wall + q * after[j]) / (1.0 + q) + wall.add[j];
        }
    }
    back
}
