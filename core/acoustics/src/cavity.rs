// SPDX-License-Identifier: MIT
//! The air inside the box and its walls (section C).
//!
//! - **The air by finite elements** ([`air_modes`]): quadratic tetrahedra,
//!   the pressure at their nodes, rigid walls; its standing waves by
//!   frequency and shape (Kirkup and Jones, "Computational methods for the
//!   acoustic modal analysis of an enclosed fluid", Applied Acoustics 48,
//!   1996, state the problem and its check).
//! - **All together** ([`Cavity`]): at each frequency one small system of
//!   the air's modes, the walls' modes, the cones, the ports' mouths and
//!   the drivers' circuit, coupled both ways. To the air's modes come the
//!   air's still answers to each cone, mouth and wall mode, and what the
//!   elements' own equations still miss at any frequency of the range, so
//!   that the air right before a small cone, in a port's end and in damping
//!   material is there too.
//! - **Damping material** fills regions of the mesh, as a fluid of its own
//!   by its flow resistivity ([`crate::miki`]).
//!
//! Outside the mouths the air is a mass that ends there; the radiation has
//! its own calculation ([`crate::radiation`]), which takes the speeds found
//! here.

mod basis;
mod couple;
mod elements;
mod modes;

use crate::Complex;
use crate::air::Air;
use crate::control::Control;
use crate::driver::{Driver, PassiveRadiator};
use crate::error::AcousticsError;
use crate::response::{Channel, PortEnd, Space};
use crate::surface::Walls;
use crate::vector::Vector;

pub use couple::Cavity;
pub(crate) use elements::TRIANGLE;

/// A face of the air's mesh on its surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AirFace {
    /// The tetrahedron.
    pub tet: u32,
    /// Which of its faces ([`TET_FACES`]).
    pub side: u8,
    /// The group: a cone, a port's mouth, a wall.
    pub group: u32,
}

/// The faces of a tetrahedron as local nodes: corners so that the normal
/// points out of it, then the middles of their edges. The order of the
/// finite element solver's `TET10_FACES`.
pub const TET_FACES: [[usize; 6]; 4] = [
    [1, 2, 3, 5, 9, 8],
    [0, 3, 2, 7, 9, 6],
    [0, 1, 3, 4, 8, 7],
    [0, 2, 1, 6, 5, 4],
];

/// The air inside the box as quadratic tetrahedra: one body of air or
/// several that do not touch (the chambers).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AirMesh {
    /// m.
    pub nodes: Vec<Vector>,
    /// Corners 0 to 3, `(p1 − p0) × (p2 − p0) · (p3 − p0) > 0`, then the
    /// middles of the edges 01, 12, 02, 03, 13, 23: the order of the finite
    /// element solver's `Tet10`.
    pub tets: Vec<[u32; 10]>,
    /// The region of each tetrahedron: 0 is air, any other one the damping
    /// material that names it.
    pub regions: Vec<u32>,
    /// Every face on the surface.
    pub faces: Vec<AirFace>,
    /// The name of each tetrahedron's chamber, where ports join chambers and
    /// their air is one body; such a port's own air counts to either. Empty:
    /// each separate body of air is a chamber.
    pub chambers: Vec<u32>,
}

/// The standing waves of the air between rigid walls. [`air_modes`] has the
/// resonances of chambers through a port between them among these,
/// [`Cavity::standing_waves`] has not: they are tunings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AirModes {
    /// Hz, ascending; 0 for each separate body of air.
    pub frequencies: Vec<f64>,
    /// The pressure of each at the mesh's nodes, scaled so that its square
    /// has a mean of 1 over the whole air.
    pub shapes: Vec<Vec<f64>>,
}

/// Damping material in a region of the mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Absorber {
    pub region: u32,
    /// N s/m⁴.
    pub flow_resistivity: f64,
}

/// A driver whose cone borders on the air.
#[derive(Clone, Debug, PartialEq)]
pub struct CavityDriver {
    pub driver: Driver,
    /// The groups of the cone's faces in the air's mesh: its rear, and its
    /// front too when that looks into a chamber. Empty of a driver that
    /// looks outside and is closed at its back: it meets no air of the box.
    pub groups: Vec<u32>,
    /// Where the cone goes on a positive voltage.
    pub direction: Vector,
    /// Whether its front looks into the open.
    pub outside: bool,
    /// Wired the other way round.
    pub reversed: bool,
    /// Points on the walls where its frame is held; empty: its frame moves
    /// no wall and no wall moves it.
    pub frame: Vec<Vector>,
}

/// A passive radiator whose cone borders on the air.
#[derive(Clone, Debug, PartialEq)]
pub struct CavityRadiator {
    pub radiator: PassiveRadiator,
    pub groups: Vec<u32>,
    pub direction: Vector,
    pub outside: bool,
    pub frame: Vec<Vector>,
}

/// A port's outer mouth, where the mesh ends.
#[derive(Clone, Debug, PartialEq)]
pub struct Mouth {
    pub groups: Vec<u32>,
    /// How it ends outside.
    pub end: PortEnd,
    /// The Q of the port's own losses at the box's tuning.
    pub quality: Option<f64>,
}

/// The box with its air, walls and drivers.
#[derive(Clone, Debug, PartialEq)]
pub struct CavityInput {
    pub air: Air,
    pub mesh: AirMesh,
    pub absorbers: Vec<Absorber>,
    pub drivers: Vec<CavityDriver>,
    pub radiators: Vec<CavityRadiator>,
    pub mouths: Vec<Mouth>,
    pub channels: Vec<Channel>,
    /// The walls; none: rigid.
    pub walls: Option<Walls>,
    /// The groups of the air's faces that lie on the walls, by panel.
    pub panels: Vec<Vec<u32>>,
    /// The highest frequency asked for, Hz: the air's modes go on to 1.5
    /// times it.
    pub highest: f64,
    /// The loss factor of the air itself.
    pub air_loss: f64,
    pub space: Space,
    /// Where the level is given, m.
    pub distance: f64,
}

/// The usual loss factor of the air in a box without filling.
pub const USUAL_AIR_LOSS: f64 = 0.01;

/// How strongly the parts of the box meet a standing wave: the mean of its
/// pressure over each cone or mouth beside its largest pressure anywhere,
/// −1 to 1.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meeting {
    pub drivers: Vec<f64>,
    pub radiators: Vec<f64>,
    pub mouths: Vec<f64>,
}

/// A resonance of the air in the box with its mouths open and its cones and
/// walls held.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenMode {
    /// Hz.
    pub frequency: f64,
    /// How fast the air moves in each mouth, the fastest 1.
    pub mouths: Vec<f64>,
    /// Whether it is a tuning of the box: the air in the ports swings against
    /// the chambers' air, whose pressure is about even in each of them. In a
    /// standing wave it is not.
    pub tuning: bool,
    /// The port whose air has the largest part in it.
    pub through: Opening,
}
/// What a tuning's air goes through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opening {
    /// A port to the outside, by its place in [`CavityInput::mouths`].
    Mouth(usize),
    /// The ports between two chambers, by the chambers' names in
    /// [`AirMesh::chambers`], the lower one first.
    Chambers([u32; 2]),
}

/// What a channel does for 1 V of its source, the others' sources at 0 V.
/// Each inner list runs along the frequencies; amplitudes are rms.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CavityChannel {
    /// Ω.
    pub impedance: Vec<Complex>,
    /// The pressure at the input's distance from all the air pushed into
    /// the open, the way there left out of the phase, Pa: as Box Response
    /// has it, so that the two compare.
    pub pressure: Vec<Complex>,
    /// By driver: the speed of its cone along its direction, m/s.
    pub driver_speed: Vec<Vec<Complex>>,
    /// By passive radiator.
    pub radiator_speed: Vec<Vec<Complex>>,
    /// By mouth: the mean speed of the air out of it, m/s.
    pub mouth_speed: Vec<Vec<Complex>>,
    /// By wall mode: the speed of its amplitude; times the mode's shape it
    /// is the walls' speed.
    pub wall_speed: Vec<Vec<Complex>>,
    /// By panel: the root mean square of its speed square to itself, over
    /// its inner face, m/s.
    pub panel_speed: Vec<Vec<f64>>,
    /// By function of the air's basis: its amplitude, Pa
    /// ([`Cavity::pressure`]).
    pub air: Vec<Vec<Complex>>,
}

/// The response of the box with its air and walls.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CavityResponse {
    /// Hz.
    pub frequencies: Vec<f64>,
    pub channels: Vec<CavityChannel>,
}

impl CavityChannel {
    /// The panel that moves the most and at which of the frequencies: its
    /// place, the frequency's place and the speed. None without walls.
    pub fn liveliest_panel(&self) -> Option<(usize, usize, f64)> {
        let mut most: Option<(usize, usize, f64)> = None;
        for (panel, speeds) in self.panel_speed.iter().enumerate() {
            for (at, speed) in speeds.iter().enumerate() {
                if most.is_none_or(|(_, _, best)| *speed > best) {
                    most = Some((panel, at, *speed));
                }
            }
        }
        most
    }
}

/// The standing waves of the air up to a frequency between rigid walls.
pub fn air_modes(
    mesh: &AirMesh,
    air: &Air,
    highest: f64,
    control: &Control,
) -> Result<AirModes, AcousticsError> {
    modes::standing_waves(mesh, air, highest, control).map(|(modes, _)| modes)
}
