// SPDX-License-Identifier: MIT
//! The air, the walls, the cones and the mouths in one system at each
//! frequency.
//!
//! The pressure is `p = Σ a_i φ_i` of the air's basis (`basis`). With
//! `B_s = ∮ φ (d_s · n) dS`, `n` out of the air:
//!
//! - **the air:** `[K − k² (1 − jη) M + damping material] a = −jωρ Σ B_s v_s`
//! - **a cone:** `jωm v + (R + 1/jωC)(v − v_f) − Bl i = B a`, `v_f` its
//!   frame's speed
//! - **a mouth:** `jω m_e v + r v = B a`, `m_e` the air past its end
//! - **a wall's mode:** `m (ω₀² (1 + jη) − ω²) / jω · v = B a + ` the
//!   frames' forces: the motor's and the suspension's, the other way round
//! - **the wiring**, as in the box's circuit.

use rayon::prelude::*;

use super::basis::{AirSystem, Basis, Regional, Weight};
use super::elements::Joint;
use super::modes::{Solver, eigen, product, standing_waves};
use super::{
    AirModes, CavityChannel, CavityInput, CavityResponse, Meeting, Mouth, OpenMode, Opening,
};
use crate::Complex;
use crate::air::Air;
use crate::control::{Control, Progress};
use crate::dense::Square;
use crate::error::{AcousticsError, setup};
use crate::response::{Coil, Wire, Wires};
use crate::surface::{Finder, Nearest};
use crate::threads::pool;
use crate::vector::{Vector, add, dot, length, scale, unit};

use std::f64::consts::{PI, TAU};

const J: Complex = Complex::new(0.0, 1.0);

/// The basis goes on to so many times the highest frequency.
const BEYOND: f64 = 1.5;

/// A part that moves as one: its hold on the air and on the walls.
struct Mover {
    /// `B`: over the basis.
    air: Vec<f64>,
    /// The mean of each wall mode's shape along its direction at its frame.
    frame: Vec<f64>,
    /// Its mass in the system, without the air the mesh has.
    mass: f64,
    /// How its area pushes the open air, m²: 0 of a part that does not.
    open: f64,
}

/// A mode of the walls.
struct Wall {
    air: Vec<f64>,
    /// The open air it pushes at a speed of 1.
    open: f64,
}

/// A panel's part in the walls' modes: its area, and
/// `∮ (ψ_a · n)(ψ_b · n) dS` by rows.
struct Panel {
    area: f64,
    squares: Vec<f64>,
}

struct Material {
    flow_resistivity: f64,
    stiffness: Vec<f64>,
    mass: Vec<f64>,
}

/// The box with its air, walls and drivers, ready to answer at any
/// frequency up to its highest.
pub struct Cavity {
    input: CavityInput,
    waves: AirModes,
    meetings: Vec<Meeting>,
    basis: Vec<Vec<f64>>,
    /// `Φᵀ K Φ` by rows; `Φᵀ M Φ` is 1.
    stiffness: Vec<f64>,
    materials: Vec<Material>,
    drivers: Vec<Mover>,
    radiators: Vec<Mover>,
    mouths: Vec<Mover>,
    /// The resistance of each mouth's port, kg/s.
    losses: Vec<f64>,
    walls: Vec<Wall>,
    panels: Vec<Panel>,
    open: Vec<OpenMode>,
}

/// The part of a resonance's energy that even pressures in the chambers have
/// to hold for it to be a tuning. One of a port has nearly all of it there, a
/// quarter wave of a long box 0.8; a standing wave has a mean of about
/// nothing in its chamber.
const EVEN: f64 = 0.5;

/// The chambers and the openings between them over the basis: what tells a
/// tuning from a standing wave.
struct Chambers {
    /// The mesh's names for them.
    names: Vec<u32>,
    /// m³.
    volumes: Vec<f64>,
    /// By chamber: `∫ φ dV`.
    air: Vec<Vec<f64>>,
    /// By mouth: the chamber its port opens from.
    mouths: Vec<usize>,
    joints: Vec<Joint>,
}

/// A resonance with the mouths open, and what the ports' losses follow from.
struct Swing {
    mode: OpenMode,
    /// By mouth: the part of the resonance's energy that its port's air
    /// carries, all ports' parts together 1, and the mass by flow, kg/m⁴,
    /// that has this part at the mouth's speed.
    ports: Vec<[f64; 2]>,
}

/// What the faces of a moving part give before there is a basis.
struct Load {
    /// `∮ N (d · n) dS` at the mesh's nodes.
    nodal: Vec<f64>,
    /// `∮ |d · n| dS`.
    area: f64,
}

impl Cavity {
    /// Works out the standing waves, the still answers and every coupling.
    pub fn new(input: CavityInput, control: &Control) -> Result<Self, AcousticsError> {
        check(&input)?;
        let air = input.air;
        let (waves, still) = standing_waves(&input.mesh, &air, BEYOND * input.highest, control)?;
        let rooms = input.mesh.rooms();
        let of_rooms = input.mesh.over_rooms(&rooms);
        let joints = input.mesh.joints(&rooms)?;
        let cones = input
            .drivers
            .iter()
            .map(|one| (&one.groups, one.direction, one.outside, one.driver.sd))
            .chain(
                input
                    .radiators
                    .iter()
                    .map(|one| (&one.groups, one.direction, one.outside, one.radiator.sd)),
            );
        let mut loads = Vec::new();
        for (groups, direction, outside, area) in cones {
            loads.push(cone_load(&input, groups, direction, outside, area)?);
        }
        for mouth in &input.mouths {
            let load = load(&input, &mouth.groups, &mut |_, normal| length(normal));
            if load.area <= 0.0 {
                return setup("a port's outer mouth has no face in the air's mesh");
            }
            loads.push(load);
        }
        let of_walls = WallFaces::new(&input)?;
        let modes = input.walls.as_ref().map_or(0, |walls| walls.modes.len());
        let wall_loads: Vec<Vec<f64>> = (0..modes).map(|mode| of_walls.nodal(mode)).collect();
        control.check()?;
        let mut regional = Vec::new();
        for absorber in &input.absorbers {
            let (stiffness, mass) = input.mesh.region_values(absorber.region, &still.matrices)?;
            regional.push(Regional {
                flow_resistivity: absorber.flow_resistivity,
                stiffness,
                mass,
            });
        }
        let of_air = AirSystem {
            air,
            loss: input.air_loss,
            matrices: &still.matrices,
            regional: &regional,
        };
        let mut grown = Basis::new(&of_air);
        for shape in &waves.shapes {
            grown.take(shape.clone(), 1e-7);
        }
        let moving: Vec<&Vec<f64>> = loads
            .iter()
            .map(|load| &load.nodal)
            .chain(&wall_loads)
            .filter(|nodal| nodal.iter().any(|v| *v != 0.0))
            .collect();
        for nodal in &moving {
            let mut answer = (*nodal).clone();
            still.solver.solve(&mut answer);
            grown.take(answer, 1e-7);
        }
        control.check()?;
        let mut shares = vec![Complex::new(1.0, 0.0), Complex::from(still.shift)];
        let mut more = Vec::new();
        for region in &regional {
            let factor = region.middle(&air, input.highest);
            more.push((factor, &region.stiffness));
            shares.extend([Complex::from(factor), Complex::new(0.0, 0.0)]);
        }
        let of_regions;
        let solver = if more.is_empty() {
            &still.solver
        } else {
            of_regions = Solver::new(&still.matrices, still.shift, &more)?;
            &of_regions
        };
        let weight = Weight { solver, shares };
        let threads = pool(control.threads())?;
        grown.grow(&moving, &weight, input.highest, &threads, control)?;
        let stiffness = grown.whole(0);
        let materials = regional
            .iter()
            .enumerate()
            .map(|(index, region)| Material {
                flow_resistivity: region.flow_resistivity,
                stiffness: grown.whole(2 + 2 * index),
                mass: grown.whole(3 + 2 * index),
            })
            .collect();
        let basis = grown.functions;
        let on_basis =
            |nodal: &[f64]| -> Vec<f64> { basis.iter().map(|one| product(nodal, one)).collect() };
        let finder = input
            .walls
            .as_ref()
            .map(|walls| Finder::new(&walls.nodes, &walls.triangles));
        let frame = |points: &[Vector], direction: Vector| -> Vec<f64> {
            let (Some(walls), Some(finder)) = (&input.walls, &finder) else {
                return Vec::new();
            };
            let along = unit(direction).unwrap_or(direction);
            let places: Vec<Nearest> = points.iter().filter_map(|p| finder.nearest(*p)).collect();
            let share = 1.0 / places.len().max(1) as f64;
            let mean = |shape: &[Vector]| {
                let moved = places.iter().map(|place| {
                    let at = moved(shape, &walls.triangles, place);
                    share * dot(at, along)
                });
                moved.sum::<f64>()
            };
            walls.modes.iter().map(|mode| mean(&mode.shape)).collect()
        };
        // Data sheets give a cone's mass with the air on both its faces; the
        // mesh has that of each face in it.
        let mass = |whole: f64, area: f64, outside: bool, groups: &[u32]| {
            let radius = (area / PI).sqrt();
            let of_a_face = 8.0 / 3.0 * air.density * radius.powi(3);
            let faces = match (outside, groups.is_empty()) {
                (_, true) => 0.0,
                (true, false) => 1.0,
                (false, false) => 2.0,
            };
            (whole - faces * of_a_face).max(0.3 * whole)
        };
        let (of_drivers, rest) = loads.split_at(input.drivers.len());
        let (of_radiators, of_mouths) = rest.split_at(input.radiators.len());
        let drivers: Vec<Mover> = input
            .drivers
            .iter()
            .zip(of_drivers)
            .map(|(one, load)| Mover {
                air: on_basis(&load.nodal),
                frame: frame(&one.frame, one.direction),
                mass: mass(one.driver.mms, one.driver.sd, one.outside, &one.groups),
                open: if one.outside { one.driver.sd } else { 0.0 },
            })
            .collect();
        let radiators: Vec<Mover> = input
            .radiators
            .iter()
            .zip(of_radiators)
            .map(|(one, load)| Mover {
                air: on_basis(&load.nodal),
                frame: frame(&one.frame, one.direction),
                mass: mass(one.radiator.mms, one.radiator.sd, one.outside, &one.groups),
                open: if one.outside { one.radiator.sd } else { 0.0 },
            })
            .collect();
        let mouths: Vec<Mover> = input
            .mouths
            .iter()
            .zip(of_mouths)
            .map(|(one, load)| Mover {
                air: on_basis(&load.nodal),
                frame: Vec::new(),
                mass: air.density * load.area * end_length(one.end.added(load.area), load.area),
                open: load.area,
            })
            .collect();
        let walls = (0..modes)
            .zip(&wall_loads)
            .map(|(mode, nodal)| Wall {
                air: on_basis(nodal),
                open: of_walls.flow(mode),
            })
            .collect();
        let panels = of_walls.panels(input.panels.len(), modes);
        let areas: Vec<f64> = loads.iter().map(|load| load.area).collect();
        let nodal: Vec<&Vec<f64>> = loads.iter().map(|load| &load.nodal).collect();
        let waves = without_tunings(waves, &of_rooms, &rooms.volumes);
        let meetings = meetings(&input, &waves, &nodal, &areas);
        let chamber_of = |mouth: &Mouth| {
            let mut faces = input.mesh.faces.iter();
            let face = faces.find(|face| mouth.groups.contains(&face.group));
            face.map_or(0, |face| rooms.of[face.tet as usize])
        };
        let chambers = Chambers {
            mouths: input.mouths.iter().map(chamber_of).collect(),
            air: of_rooms.iter().map(|load| on_basis(load)).collect(),
            joints: joints
                .iter()
                .map(|joint| Joint {
                    between: joint.between,
                    stiffness: on_basis(&joint.stiffness),
                    mass: on_basis(&joint.mass),
                })
                .collect(),
            names: rooms.names,
            volumes: rooms.volumes,
        };
        let swings = open_modes(&stiffness, &mouths, &chambers, &air, BEYOND * input.highest);
        let losses = losses(&input, &swings, of_mouths);
        let open = swings.into_iter().map(|swing| swing.mode).collect();
        Ok(Self {
            waves,
            meetings,
            basis,
            stiffness,
            materials,
            drivers,
            radiators,
            mouths,
            losses,
            walls,
            panels,
            open,
            input,
        })
    }

    /// The standing waves between rigid walls, up to 1.5 times the highest
    /// frequency, and how the cones and mouths meet each. The resonances of
    /// chambers through a port between them are among the open modes instead.
    pub fn standing_waves(&self) -> (&AirModes, &[Meeting]) {
        (&self.waves, &self.meetings)
    }

    /// The resonances of the air with its mouths open, ascending, the box's
    /// true tunings among them; none of a box without a port.
    pub fn open_modes(&self) -> &[OpenMode] {
        &self.open
    }

    /// The response at the given frequencies.
    pub fn respond(
        &self,
        frequencies: &[f64],
        control: &Control,
    ) -> Result<CavityResponse, AcousticsError> {
        let most = self.input.highest * (1.0 + 1e-9);
        if frequencies.iter().any(|f| !(*f > 0.0 && *f <= most)) {
            return setup("a frequency lies outside the range the air inside was calculated for");
        }
        let wires = Wires::of(&self.input.channels);
        let threads = control.threads();
        let workers = pool(threads)?;
        let mut solved = Vec::with_capacity(frequencies.len());
        for some in frequencies.chunks(4 * threads) {
            control.check()?;
            let part: Result<Vec<_>, AcousticsError> = workers.install(|| {
                some.par_iter()
                    .map(|frequency| self.solve_at(&wires, *frequency))
                    .collect()
            });
            solved.extend(part?);
            control.report(Progress {
                fraction: solved.len() as f64 / frequencies.len() as f64,
                frequency: some.last().copied(),
                seconds_left: None,
            });
        }
        let channels = (0..self.input.channels.len())
            .map(|channel| self.channel(&wires, channel, frequencies, &solved))
            .collect();
        Ok(CavityResponse {
            frequencies: frequencies.to_vec(),
            channels,
        })
    }

    /// The places of the unknowns: the air, the walls, the drivers, the
    /// radiators, the mouths, the wiring and the end.
    fn places(&self, wires: &Wires) -> [usize; 6] {
        let walls = self.basis.len();
        let drivers = walls + self.walls.len();
        let radiators = drivers + self.drivers.len();
        let mouths = radiators + self.radiators.len();
        let wiring = mouths + self.mouths.len();
        [
            walls,
            drivers,
            radiators,
            mouths,
            wiring,
            wiring + 2 * wires.all.len(),
        ]
    }

    /// Every unknown for 1 V of each channel in turn.
    fn solve_at(&self, wires: &Wires, frequency: f64) -> Result<Vec<Vec<Complex>>, AcousticsError> {
        let one = Complex::new(1.0, 0.0);
        let air = &self.input.air;
        let speed = TAU * frequency;
        let jw = J * speed;
        let square = air.wave_number(frequency).powi(2);
        let [walls, drivers, _, mouths, wiring, end] = self.places(wires);
        let count = self.basis.len();
        let mut system = Square::zeros(end);
        for i in 0..count {
            for j in 0..count {
                system.add(i, j, Complex::from(self.stiffness[i * count + j]));
            }
            let own = Complex::new(1.0, -self.input.air_loss) * -square;
            system.add(i, i, own);
        }
        for material in &self.materials {
            let [of_stiffness, of_mass] = Regional::more(material.flow_resistivity, air, frequency);
            let of_mass = of_mass * -square;
            for i in 0..count {
                for j in 0..count {
                    let at = i * count + j;
                    let value = of_stiffness * material.stiffness[at] + of_mass * material.mass[at];
                    system.add(i, j, value);
                }
            }
        }
        let push = jw * air.density;
        let meet = |system: &mut Square, place: usize, load: &[f64]| {
            for (i, share) in load.iter().enumerate() {
                system.add(i, place, push * share);
                system.add(place, i, Complex::from(*share));
            }
        };
        for (mode, wall) in self.walls.iter().enumerate() {
            meet(&mut system, walls + mode, &wall.air);
        }
        let modes = self.input.walls.iter().flat_map(|walls| &walls.modes);
        for (index, mode) in modes.enumerate() {
            let own = (TAU * mode.frequency).powi(2);
            let impedance = (Complex::new(own, own * mode.loss) - speed * speed) * mode.mass / jw;
            system.add(walls + index, walls + index, -impedance);
        }
        let suspended = self
            .input
            .drivers
            .iter()
            .map(|cone| (cone.driver.rms, cone.driver.cms))
            .chain(
                self.input
                    .radiators
                    .iter()
                    .map(|cone| (cone.radiator.rms, cone.radiator.cms)),
            );
        let cones = self.drivers.iter().chain(&self.radiators);
        for (index, (cone, (rms, cms))) in cones.zip(suspended).enumerate() {
            let place = drivers + index;
            let spring = one / (jw * cms) + rms;
            meet(&mut system, place, &cone.air);
            system.add(place, place, -(jw * cone.mass + spring));
            for (mode, share) in cone.frame.iter().enumerate() {
                // The frame moves the suspension, and is moved by it.
                system.add(place, walls + mode, spring * share);
                system.add(walls + mode, place, spring * share);
                for (other, also) in cone.frame.iter().enumerate() {
                    system.add(walls + mode, walls + other, -spring * share * also);
                }
            }
        }
        for (index, mouth) in self.mouths.iter().enumerate() {
            let place = mouths + index;
            meet(&mut system, place, &mouth.air);
            system.add(place, place, -(jw * mouth.mass + self.losses[index]));
        }
        let coils: Vec<Coil> = self
            .input
            .drivers
            .iter()
            .map(|one| Coil::of(&one.driver, one.reversed))
            .collect();
        let at = (drivers, wiring);
        wires.equations(&mut system, &self.input.channels, &coils, at, jw);
        for (index, wire) in wires.all.iter().enumerate() {
            let Wire::Driver(driver) = wire else {
                continue;
            };
            let current = wiring + 2 * index + 1;
            let force = coils[*driver].force;
            for (mode, share) in self.drivers[*driver].frame.iter().enumerate() {
                // The coil moves against the magnet on its frame, and pushes
                // it back.
                system.add(current, walls + mode, Complex::from(force * share));
                system.add(walls + mode, current, Complex::from(-force * share));
            }
        }
        let Some(factor) = system.factor() else {
            return setup("the box with its air and walls has no solution: check its values");
        };
        Ok(wires
            .roots
            .iter()
            .map(|root| {
                let mut right = vec![Complex::new(0.0, 0.0); end];
                right[wiring + 2 * root] = one;
                factor.solve(&right)
            })
            .collect())
    }

    /// A channel's response from the unknowns of every frequency.
    fn channel(
        &self,
        wires: &Wires,
        channel: usize,
        frequencies: &[f64],
        solved: &[Vec<Vec<Complex>>],
    ) -> CavityChannel {
        let [walls, drivers, radiators, mouths, wiring, _] = self.places(wires);
        let one = |place: usize| -> Vec<Complex> {
            solved.iter().map(|all| all[channel][place]).collect()
        };
        let some =
            |first: usize, end: usize| -> Vec<Vec<Complex>> { (first..end).map(one).collect() };
        let current = wiring + 2 * wires.roots[channel] + 1;
        let radiation = self.input.space.angle() * self.input.distance;
        let pressure = |(frequency, all): (&f64, &Vec<Vec<Complex>>)| {
            let all = &all[channel];
            let movers = self
                .drivers
                .iter()
                .chain(&self.radiators)
                .chain(&self.mouths);
            let of_movers = movers
                .zip(&all[drivers..])
                .map(|(mover, speed)| speed * mover.open);
            let of_walls = self
                .walls
                .iter()
                .zip(&all[walls..])
                .map(|(wall, speed)| speed * wall.open);
            let flow: Complex = of_movers.chain(of_walls).sum();
            flow * J * (TAU * frequency * self.input.air.density / radiation)
        };
        let panel_speed = self
            .panels
            .iter()
            .map(|panel| {
                let speed = |all: &Vec<Vec<Complex>>| {
                    let speeds = &all[channel][walls..drivers];
                    let mut square = 0.0;
                    for (row, a) in speeds.iter().enumerate() {
                        for (column, b) in speeds.iter().enumerate() {
                            let share = panel.squares[row * speeds.len() + column];
                            square += share * (a * b.conj()).re;
                        }
                    }
                    (square.max(0.0) / panel.area).sqrt()
                };
                solved.iter().map(speed).collect()
            })
            .collect();
        CavityChannel {
            impedance: one(current).iter().map(|i| i.inv()).collect(),
            pressure: frequencies.iter().zip(solved).map(pressure).collect(),
            driver_speed: some(drivers, radiators),
            radiator_speed: some(radiators, mouths),
            mouth_speed: some(mouths, wiring),
            wall_speed: some(walls, drivers),
            panel_speed,
            air: some(0, walls),
        }
    }

    /// The pressure at the air's nodes at one of the response's
    /// frequencies, Pa for 1 V.
    pub fn pressure(&self, channel: &CavityChannel, at: usize) -> Vec<Complex> {
        let mut whole = vec![Complex::new(0.0, 0.0); self.input.mesh.nodes.len()];
        for (one, amplitudes) in self.basis.iter().zip(&channel.air) {
            let amplitude = amplitudes[at];
            for (sum, share) in whole.iter_mut().zip(one) {
                *sum += amplitude * share;
            }
        }
        whole
    }

    /// The speed of the walls' nodes at one of the response's frequencies,
    /// m/s for 1 V; empty of rigid walls.
    pub fn wall_motion(&self, channel: &CavityChannel, at: usize) -> Vec<[Complex; 3]> {
        let Some(walls) = &self.input.walls else {
            return Vec::new();
        };
        let mut whole = vec![[Complex::new(0.0, 0.0); 3]; walls.nodes.len()];
        for (mode, amplitudes) in walls.modes.iter().zip(&channel.wall_speed) {
            let amplitude = amplitudes[at];
            for (sum, moved) in whole.iter_mut().zip(&mode.shape) {
                for axis in 0..3 {
                    sum[axis] += amplitude * moved[axis];
                }
            }
        }
        whole
    }
}

/// The length of the air past an end; a mouth held at no pressure at all
/// would have none, so a trace of its radius stays.
fn end_length(length: f64, area: f64) -> f64 {
    length.max(1e-3 * (area / PI).sqrt())
}

fn check(input: &CavityInput) -> Result<(), AcousticsError> {
    if input.drivers.is_empty() {
        return setup("the loudspeaker has no driver");
    }
    if let Some(walls) = &input.walls {
        walls.check()?;
        if !walls.modes.is_empty() && input.panels.iter().all(Vec::is_empty) {
            return setup("the box's walls have no face on the air inside");
        }
    }
    let mut joined = vec![0; input.drivers.len()];
    for driver in input.channels.iter().flat_map(|one| one.wiring.drivers()) {
        match joined.get_mut(driver) {
            Some(count) => *count += 1,
            None => return setup("an amplifier channel names a driver that is not there"),
        }
    }
    if joined.iter().any(|count| *count != 1) {
        return setup("every driver must be joined to one amplifier channel");
    }
    if input
        .channels
        .iter()
        .any(|one| one.wiring.drivers().is_empty())
    {
        return setup("an amplifier channel has no driver");
    }
    if !(input.distance > 0.0 && input.air_loss >= 0.0) {
        return setup("the level needs a distance over zero and the air a loss of zero or more");
    }
    let good = |absorber: &super::Absorber| absorber.flow_resistivity > 0.0;
    if !input.absorbers.iter().all(good) {
        return setup("a damping material needs a flow resistivity over zero");
    }
    Ok(())
}

/// The load of the faces of `groups` whose normal movement `along` gives
/// from the place and the normal times the area.
fn load(input: &CavityInput, groups: &[u32], along: &mut dyn FnMut(Vector, Vector) -> f64) -> Load {
    let mut nodal = vec![0.0; input.mesh.nodes.len()];
    let mut area = 0.0;
    for face in &input.mesh.faces {
        if !groups.contains(&face.group) {
            continue;
        }
        input
            .mesh
            .over_face(face, &mut |nodes, shares, place, normal| {
                let push = along(place, normal);
                area += push.abs();
                for (node, share) in nodes.iter().zip(shares) {
                    nodal[*node as usize] += push * share;
                }
            });
    }
    Load { nodal, area }
}

/// The load of a cone: its faces' own, scaled so that each side pushes as
/// much air as the driver's moving area does.
fn cone_load(
    input: &CavityInput,
    groups: &[u32],
    direction: Vector,
    outside: bool,
    area: f64,
) -> Result<Load, AcousticsError> {
    let Some(along) = unit(direction) else {
        return setup("a cone needs a direction to move along");
    };
    let mut load = load(input, groups, &mut |_, normal| dot(along, normal));
    if groups.is_empty() && outside {
        // Closed at its back.
        return Ok(load);
    }
    let sides = if outside { 1.0 } else { 2.0 };
    let factor = sides * area / load.area;
    if !(0.25..=4.0).contains(&factor) {
        return setup(
            "a cone's faces in the box do not fit its moving area: check its faces and its direction",
        );
    }
    load.nodal.iter_mut().for_each(|v| *v *= factor);
    load.area *= factor;
    Ok(load)
}

/// How a mode moves a place of the walls.
fn moved(shape: &[Vector], triangles: &[[u32; 3]], at: &Nearest) -> Vector {
    let nodes = triangles[at.triangle];
    (0..3).fold([0.0; 3], |sum, k| {
        add(sum, scale(shape[nodes[k] as usize], at.weights[k]))
    })
}

/// A Gauss point of the air's faces on the walls.
struct WallPoint {
    nodes: [u32; 6],
    shares: [f64; 6],
    /// The normal out of the air times the area.
    normal: Vector,
    at: Nearest,
    panel: usize,
}

/// The air's faces on the walls, each Gauss point with its place on them.
struct WallFaces<'a> {
    input: &'a CavityInput,
    points: Vec<WallPoint>,
}

impl<'a> WallFaces<'a> {
    fn new(input: &'a CavityInput) -> Result<Self, AcousticsError> {
        let mut points = Vec::new();
        let Some(walls) = input.walls.as_ref().filter(|walls| !walls.modes.is_empty()) else {
            return Ok(Self { input, points });
        };
        let finder = Finder::new(&walls.nodes, &walls.triangles);
        // The box's size, to tell a face that lies on no wall.
        let mut low = [f64::INFINITY; 3];
        let mut high = [f64::NEG_INFINITY; 3];
        for node in &input.mesh.nodes {
            for axis in 0..3 {
                low[axis] = low[axis].min(node[axis]);
                high[axis] = high[axis].max(node[axis]);
            }
        }
        let size = length(crate::vector::sub(high, low));
        let mut far = 0.0f64;
        for face in &input.mesh.faces {
            let panel = |groups: &Vec<u32>| groups.contains(&face.group);
            let Some(panel) = input.panels.iter().position(panel) else {
                continue;
            };
            input
                .mesh
                .over_face(face, &mut |nodes, shares, place, normal| {
                    if let Some(at) = finder.nearest(place) {
                        far = far.max(at.distance);
                        points.push(WallPoint {
                            nodes: *nodes,
                            shares: *shares,
                            normal,
                            at,
                            panel,
                        });
                    }
                });
        }
        if far > 0.05 * size {
            return setup("a panel's face inside the box does not lie on the box's walls");
        }
        Ok(Self { input, points })
    }

    /// The movement of a mode out of the air at each point, times its area.
    fn normal(&self, mode: usize) -> impl Iterator<Item = (&WallPoint, f64)> {
        let walls = self.input.walls.as_ref();
        self.points.iter().filter_map(move |point| {
            let walls = walls?;
            let at = moved(&walls.modes[mode].shape, &walls.triangles, &point.at);
            Some((point, dot(at, point.normal)))
        })
    }

    fn nodal(&self, mode: usize) -> Vec<f64> {
        let mut nodal = vec![0.0; self.input.mesh.nodes.len()];
        for (point, push) in self.normal(mode) {
            for (node, share) in point.nodes.iter().zip(&point.shares) {
                nodal[*node as usize] += push * share;
            }
        }
        nodal
    }

    fn flow(&self, mode: usize) -> f64 {
        self.normal(mode).map(|(_, push)| push).sum()
    }

    fn panels(&self, count: usize, modes: usize) -> Vec<Panel> {
        let mut panels: Vec<Panel> = (0..count)
            .map(|_| Panel {
                area: 0.0,
                squares: vec![0.0; modes * modes],
            })
            .collect();
        if modes == 0 {
            return Vec::new();
        }
        let pushes: Vec<Vec<f64>> = (0..modes)
            .map(|mode| self.normal(mode).map(|(_, push)| push).collect())
            .collect();
        for (index, point) in self.points.iter().enumerate() {
            let area = length(point.normal);
            let panel = &mut panels[point.panel];
            panel.area += area;
            for a in 0..modes {
                for b in 0..modes {
                    panel.squares[a * modes + b] += pushes[a][index] * pushes[b][index] / area;
                }
            }
        }
        // A panel without a face on the air has no speed.
        for panel in &mut panels {
            panel.area = panel.area.max(f64::MIN_POSITIVE);
        }
        panels
    }
}

fn meetings(
    input: &CavityInput,
    waves: &AirModes,
    nodal: &[&Vec<f64>],
    areas: &[f64],
) -> Vec<Meeting> {
    waves
        .shapes
        .iter()
        .map(|shape| {
            let most = shape.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            let mut means = nodal.iter().zip(areas).map(|(load, area)| {
                // A driver closed at its back meets none.
                if *area > 0.0 {
                    product(load, shape) / (area * most)
                } else {
                    0.0
                }
            });
            let mut some = |count: usize| means.by_ref().take(count).collect::<Vec<f64>>();
            Meeting {
                drivers: some(input.drivers.len()),
                radiators: some(input.radiators.len()),
                mouths: some(input.mouths.len()),
            }
        })
        .collect()
}

/// What the squares of a pressure would be if each chamber had its mean
/// everywhere, `Σ (∫ p dV)² / V`; `air` gives the integrals.
fn even(air: &[Vec<f64>], volumes: &[f64], pressure: &[f64]) -> f64 {
    let own = air.iter().zip(volumes);
    own.map(|(air, volume)| product(air, pressure).powi(2) / volume)
        .sum()
}

/// The standing waves alone: the air of chambers that a port joins is one
/// mesh, whose lowest waves are the chambers' resonances through that port.
fn without_tunings(waves: AirModes, air: &[Vec<f64>], volumes: &[f64]) -> AirModes {
    let whole: f64 = volumes.iter().sum();
    let (frequencies, shapes) = waves
        .frequencies
        .into_iter()
        .zip(waves.shapes)
        .filter(|(frequency, shape)| *frequency <= 0.0 || even(air, volumes, shape) <= EVEN * whole)
        .unzip();
    AirModes {
        frequencies,
        shapes,
    }
}

/// The resonances with open mouths: a mouth's mass gives its speed by the
/// pressure, so that the air's own problem is left, `[K + ρ Σ B Bᵀ / m] a =
/// k² a`.
fn open_modes(
    stiffness: &[f64],
    mouths: &[Mover],
    chambers: &Chambers,
    air: &Air,
    highest: f64,
) -> Vec<Swing> {
    if mouths.is_empty() && chambers.joints.is_empty() {
        return Vec::new();
    }
    let count = chambers.air[0].len();
    let mut whole = stiffness.to_vec();
    for mouth in mouths {
        for i in 0..count {
            for j in 0..count {
                whole[i * count + j] += air.density * mouth.air[i] * mouth.air[j] / mouth.mass;
            }
        }
    }
    let Ok(pairs) = eigen(&whole, count) else {
        return Vec::new();
    };
    let frequency = |square: f64| square.max(0.0).sqrt() * air.sound_speed / TAU;
    // A chamber without a mouth keeps its zero.
    let least = 1e-4 * highest;
    pairs
        .into_iter()
        .filter(|(square, _)| frequency(*square) > least && frequency(*square) <= highest)
        .filter_map(|(square, along)| {
            let speeds: Vec<f64> = mouths
                .iter()
                .map(|mouth| product(&mouth.air, &along) / mouth.mass)
                .collect();
            let most = speeds.iter().fold(f64::MIN_POSITIVE, |m, v| m.max(v.abs()));
            let own = chambers.air.iter().zip(&chambers.volumes);
            let pressures: Vec<f64> = own
                .map(|(air, volume)| product(air, &along) / volume)
                .collect();
            // By mouth: ∮ ∂p/∂n dS there, and that times the pressure that
            // drives it, the port's part of the energy, k² ∫ p² dV = k².
            let through = mouths.iter().zip(&speeds);
            let flows: Vec<f64> = through
                .map(|(mouth, speed)| air.density * mouth.open * speed)
                .collect();
            let driving = |mouth: usize| pressures[chambers.mouths[mouth]];
            let energies: Vec<f64> = (0..mouths.len())
                .map(|mouth| (flows[mouth] * driving(mouth)).abs())
                .collect();
            // The ports of a chamber swing together, the ones between two
            // chambers are one opening.
            let outer = (0..mouths.len()).map(|mouth| {
                let together: f64 = (0..mouths.len())
                    .filter(|other| chambers.mouths[*other] == chambers.mouths[mouth])
                    .map(|other| energies[other])
                    .sum();
                ([together, energies[mouth]], Opening::Mouth(mouth))
            });
            let inner = chambers.joints.iter().map(|joint| {
                let flow =
                    product(&joint.stiffness, &along) - square * product(&joint.mass, &along);
                let [a, b] = joint.between;
                let energy = (flow * (pressures[a] - pressures[b])).abs();
                let names = [chambers.names[a], chambers.names[b]];
                ([energy; 2], Opening::Chambers(names))
            });
            let (_, through) = inner
                .chain(outer)
                .max_by(|(a, _), (b, _)| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])))?;
            // The chambers' means have less than the whole energy: what flows
            // through all ports times what drives it has a sum of `held`, not
            // of 1. Beside it each port has its true part, and a Q gives the
            // resonance the loss that it stands for.
            let held = even(&chambers.air, &chambers.volumes, &along);
            Some(Swing {
                mode: OpenMode {
                    frequency: frequency(square),
                    mouths: speeds.iter().map(|v| v / most).collect(),
                    tuning: held > EVEN,
                    through,
                },
                ports: (0..mouths.len())
                    .map(|mouth| {
                        let mass = air.density * (driving(mouth) / flows[mouth]).abs();
                        [energies[mouth] / (square * held), mass / held]
                    })
                    .collect(),
            })
        })
        .collect()
}

/// The resistance of each mouth's port from its Q, `ω M / Q`, at the tuning
/// that is its own: the one whose energy it carries the most of.
fn losses(input: &CavityInput, swings: &[Swing], loads: &[Load]) -> Vec<f64> {
    let own = |(index, mouth): (usize, &Mouth)| {
        let tunings = swings.iter().filter(|swing| swing.mode.tuning);
        let swing = tunings.max_by(|a, b| a.ports[index][0].total_cmp(&b.ports[index][0]))?;
        let [energy, mass] = swing.ports[index];
        // Air that does not move there tells nothing of the port.
        if energy <= 0.0 {
            return None;
        }
        let resistance = TAU * swing.mode.frequency * mass / mouth.quality?;
        Some(resistance * loads[index].area * loads[index].area)
    };
    let mouths = input.mouths.iter().enumerate();
    mouths.map(|one| own(one).unwrap_or(0.0)).collect()
}
