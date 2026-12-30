// SPDX-License-Identifier: MIT
//! The box's response at once (section B): chambers, ports, passive
//! radiators and drivers as lumped elements of one circuit (Small,
//! "Closed-Box Loudspeaker Systems", 1972, and "Vented-Box Loudspeaker
//! Systems", 1973), solved at each frequency for every type of box alike.
//!
//! Every amplitude is a phasor of a time that runs as `e^{+jωt}`, rms, for
//! 1 V (rms) of the channel's source; a peak is √2 of it.
//!
//! The unknowns at a frequency are the chambers' pressures, the ports'
//! flows, the cones' speeds, and the voltage and current of every element
//! of the wiring. One system holds them all, so several drivers share a
//! chamber, a source or both without a special case.

use std::f64::consts::{PI, SQRT_2, TAU};

use crate::Complex;
use crate::air::{Air, decibels, level, unwrapped_phase};
use crate::dense::{Square, solve_real, symmetric_eigen};
use crate::driver::{Driver, PassiveRadiator};
use crate::error::{AcousticsError, setup};
use crate::material::miki;

const J: Complex = Complex::new(0.0, 1.0);

/// The air's speed in a port above which it is heard, m/s (peak; 5 % of the
/// speed of sound, Small 1973).
pub const LOUD_PORT: f64 = 17.0;

/// What lies on one side of a cone, or at one end of a port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The open air.
    Outside,
    /// A chamber, by its place in [`BoxModel::chambers`].
    Chamber(usize),
    /// Neither: the driver's own closed back, whose air its values already
    /// have in them.
    Closed,
}

/// The losses of a chamber, as Q values at its own resonance; none: no such
/// loss.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChamberLosses {
    /// By absorption in its walls and air (Small's Q_A).
    pub absorption: Option<f64>,
    /// By leaks (Small's Q_L).
    pub leak: Option<f64>,
}

impl ChamberLosses {
    /// The usual losses of a well-built box without filling: with the
    /// ports' usual ones about 8 in all, within the 5 to 20 that Small
    /// (1973) measured.
    pub const USUAL: Self = Self {
        absorption: Some(100.0),
        leak: Some(10.0),
    };

    /// No losses.
    pub const NONE: Self = Self {
        absorption: None,
        leak: None,
    };
}

/// The usual Q of a port's own losses (Small's Q_P).
pub const USUAL_PORT_Q: f64 = 100.0;

/// Damping material in a chamber.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Filling {
    /// The share of the chamber's volume it fills, 0 to 1.
    pub share: f64,
    /// Its flow resistivity, N s/m⁴.
    pub flow_resistivity: f64,
}

/// A closed volume of air.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chamber {
    /// Its volume of air, filling and all, m³.
    pub volume: f64,
    pub losses: ChamberLosses,
    pub filling: Option<Filling>,
}

/// How a port ends, for the air that moves with it past the end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PortEnd {
    /// Flush in a wall: 8/3π of its radius more.
    Flanged,
    /// Free in the air: 0.613 of its radius more (Levine and Schwinger,
    /// 1948).
    Free,
    /// So many metres more.
    Length(f64),
}

impl PortEnd {
    /// The length it adds to a port whose opening has `area`, m.
    pub fn added(self, area: f64) -> f64 {
        let radius = (area / PI).sqrt();
        match self {
            Self::Flanged => 8.0 / (3.0 * PI) * radius,
            Self::Free => 0.6133 * radius,
            Self::Length(length) => length,
        }
    }
}

/// A port, or several equal ones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Port {
    /// The side its flow is counted from.
    pub from: Side,
    /// The side its flow is counted to: the open air of an ordinary port.
    pub to: Side,
    /// The opening of one port, m².
    pub area: f64,
    /// Its length, m.
    pub length: f64,
    /// Its ends, at `from` and at `to`.
    pub ends: [PortEnd; 2],
    /// How many there are.
    pub count: usize,
    /// The Q of its own losses at the box's resonance; none: no losses.
    pub quality: Option<f64>,
}

impl Port {
    /// The air's mass in it, by flow: `ρ L / S`, kg/m⁴.
    fn mass(&self, air: &Air) -> f64 {
        let length = self.length + self.ends[0].added(self.area) + self.ends[1].added(self.area);
        air.density * length / (self.area * self.count.max(1) as f64)
    }
}

/// A driver in the box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MountedDriver {
    pub driver: Driver,
    /// What its cone moves into on a positive voltage.
    pub front: Side,
    pub rear: Side,
    /// Wired the other way round.
    pub reversed: bool,
}

/// A passive radiator in the box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MountedRadiator {
    pub radiator: PassiveRadiator,
    pub front: Side,
    pub rear: Side,
}

/// How drivers are joined to a source.
#[derive(Clone, Debug, PartialEq)]
pub enum Wiring {
    /// A driver, by its place in [`BoxModel::drivers`].
    Driver(usize),
    Series(Vec<Wiring>),
    Parallel(Vec<Wiring>),
}

impl Wiring {
    /// The drivers it joins.
    pub fn drivers(&self) -> Vec<usize> {
        match self {
            Self::Driver(driver) => vec![*driver],
            Self::Series(parts) | Self::Parallel(parts) => {
                parts.iter().flat_map(Self::drivers).collect()
            }
        }
    }
}

/// One output of an amplifier with what is joined to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Channel {
    pub wiring: Wiring,
    /// The resistance of the source and the cable, Ω.
    pub source_resistance: f64,
}

/// The space the sound goes into.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Space {
    /// To one side of a large wall, as data sheets give it.
    #[default]
    Half,
    /// To every side.
    Full,
}

impl Space {
    /// Its solid angle.
    pub fn angle(self) -> f64 {
        match self {
            Self::Half => TAU,
            Self::Full => 2.0 * TAU,
        }
    }
}

/// A box with its drivers, as a circuit.
#[derive(Clone, Debug, PartialEq)]
pub struct BoxModel {
    pub air: Air,
    pub chambers: Vec<Chamber>,
    pub drivers: Vec<MountedDriver>,
    pub ports: Vec<Port>,
    pub radiators: Vec<MountedRadiator>,
    pub channels: Vec<Channel>,
    pub space: Space,
    /// Where the level is given, m.
    pub distance: f64,
}

/// A resonance of the box with its cones held: a port's or a passive
/// radiator's tuning.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    /// Hz.
    pub frequency: f64,
    /// What moves the most in it.
    pub mover: Mover,
}

/// A port or a passive radiator, by its place in the box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mover {
    Port(usize),
    Radiator(usize),
}

/// What a channel does for 1 V of its source, the other channels' sources
/// at 0 V. Each inner list runs along the frequencies.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChannelResponse {
    /// What the source sees, its own resistance included, Ω.
    pub impedance: Vec<Complex>,
    /// The pressure at the model's distance, the way there left out of the
    /// phase, Pa.
    pub pressure: Vec<Complex>,
    /// Seconds.
    pub group_delay: Vec<f64>,
    /// By driver: how far its cone goes, m.
    pub excursion: Vec<Vec<Complex>>,
    /// By driver: the voltage at its own terminals, V.
    pub terminals: Vec<Vec<Complex>>,
    /// By driver: the air it pushes into the open, m³/s.
    pub driver_flow: Vec<Vec<Complex>>,
    /// By port: the air's speed in it, `from` to `to`, m/s.
    pub port_speed: Vec<Vec<Complex>>,
    /// By port: the air it pushes into the open, m³/s.
    pub port_flow: Vec<Vec<Complex>>,
    /// By passive radiator: how far its cone goes, m.
    pub radiator_excursion: Vec<Vec<Complex>>,
    /// By passive radiator: the air it pushes into the open, m³/s.
    pub radiator_flow: Vec<Vec<Complex>>,
    /// The air the chambers' leaks let into the open, m³/s. It sounds as the
    /// ports' does (Small 1973): what comes out in all is what the box's air
    /// is squeezed by.
    pub leak_flow: Vec<Complex>,
}

impl ChannelResponse {
    /// The level for a voltage (rms), dB.
    pub fn levels(&self, volts: f64) -> Vec<f64> {
        self.pressure.iter().map(|p| level(p * volts)).collect()
    }

    /// The pressure's phase without jumps, degrees.
    pub fn phases(&self) -> Vec<f64> {
        unwrapped_phase(&self.pressure)
    }

    /// The peak excursion of a driver for a voltage (rms), m.
    pub fn peak_excursion(&self, driver: usize, volts: f64) -> Vec<f64> {
        peaks(&self.excursion[driver], volts)
    }

    /// The peak speed of the air in a port for a voltage (rms), m/s: over
    /// [`LOUD_PORT`] it is heard.
    pub fn peak_port_speed(&self, port: usize, volts: f64) -> Vec<f64> {
        peaks(&self.port_speed[port], volts)
    }
}

fn peaks(amplitudes: &[Complex], volts: f64) -> Vec<f64> {
    amplitudes
        .iter()
        .map(|a| SQRT_2 * a.norm() * volts)
        .collect()
}

/// The response of every channel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Response {
    /// Hz.
    pub frequencies: Vec<f64>,
    pub channels: Vec<ChannelResponse>,
}

/// What stops a channel from playing louder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    /// A driver's excursion.
    Excursion(usize),
    /// A driver's rated power.
    Power(usize),
    /// A passive radiator's excursion.
    Radiator(usize),
    /// Nothing among the drivers' values.
    None,
}

/// The loudest a channel plays at one frequency.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loudest {
    /// The source's voltage, V (rms); infinite without a limit.
    pub volts: f64,
    /// dB.
    pub level: f64,
    pub limit: Limit,
}

/// The places of the unknowns.
struct Places {
    ports: usize,
    radiators: usize,
    drivers: usize,
    /// The voltage of each element of the wiring, then its current.
    wires: usize,
    count: usize,
}

/// An element of the wiring, laid out flat.
pub(crate) enum Wire {
    Driver(usize),
    Series(Vec<usize>),
    Parallel(Vec<usize>),
}

/// The channels' wirings laid out flat, with the root of each channel.
pub(crate) struct Wires {
    pub(crate) all: Vec<Wire>,
    pub(crate) roots: Vec<usize>,
}

/// A driver's coil as the wiring sees it.
#[derive(Clone, Copy)]
pub(crate) struct Coil {
    pub(crate) resistance: f64,
    pub(crate) inductance: f64,
    /// Bl, negative when it is wired the other way round.
    pub(crate) force: f64,
}

impl Coil {
    pub(crate) fn of(driver: &Driver, reversed: bool) -> Self {
        Self {
            resistance: driver.re,
            inductance: driver.le,
            force: if reversed { -driver.bl } else { driver.bl },
        }
    }
}

impl Wires {
    pub(crate) fn of(channels: &[Channel]) -> Self {
        let mut wires = Self {
            all: Vec::new(),
            roots: Vec::new(),
        };
        for channel in channels {
            let root = wires.lay(&channel.wiring);
            wires.roots.push(root);
        }
        wires
    }

    fn lay(&mut self, wiring: &Wiring) -> usize {
        let wire = match wiring {
            Wiring::Driver(driver) => Wire::Driver(*driver),
            Wiring::Series(parts) => Wire::Series(parts.iter().map(|p| self.lay(p)).collect()),
            Wiring::Parallel(parts) => Wire::Parallel(parts.iter().map(|p| self.lay(p)).collect()),
        };
        self.all.push(wire);
        self.all.len() - 1
    }

    /// The equations of the wiring: two for each of its elements. The one
    /// at an element's voltage ties it to its source or its parent, the one
    /// at its current ties its voltage to its current. The unknowns are the
    /// cones' speeds from `at.0` on and each element's voltage and current
    /// from `at.1` on; a cone's own equation, its forces against its
    /// movement as `… − Z v = 0`, gets its motor.
    pub(crate) fn equations(
        &self,
        system: &mut Square,
        channels: &[Channel],
        coils: &[Coil],
        at: (usize, usize),
        jw: Complex,
    ) {
        let one = Complex::new(1.0, 0.0);
        let voltage = |wire: usize| at.1 + 2 * wire;
        let current = |wire: usize| at.1 + 2 * wire + 1;
        for (channel, root) in channels.iter().zip(&self.roots) {
            // The source: V + Rs I = E.
            system.add(voltage(*root), voltage(*root), one);
            system.add(
                voltage(*root),
                current(*root),
                Complex::from(channel.source_resistance),
            );
        }
        for (index, wire) in self.all.iter().enumerate() {
            let own = current(index);
            match wire {
                Wire::Driver(driver) => {
                    let coil = coils[*driver];
                    let force = Complex::from(coil.force);
                    let cone = at.0 + driver;
                    // V = (Re + jω Le) I + Bl v.
                    system.add(own, voltage(index), one);
                    system.add(own, own, -(jw * coil.inductance + coil.resistance));
                    system.add(own, cone, -force);
                    system.add(cone, own, force);
                }
                Wire::Series(parts) => {
                    system.add(own, voltage(index), one);
                    for part in parts {
                        system.add(own, voltage(*part), -one);
                        system.add(voltage(*part), current(*part), one);
                        system.add(voltage(*part), own, -one);
                    }
                }
                Wire::Parallel(parts) => {
                    system.add(own, own, one);
                    for part in parts {
                        system.add(own, current(*part), -one);
                        system.add(voltage(*part), voltage(*part), one);
                        system.add(voltage(*part), voltage(index), -one);
                    }
                }
            }
        }
    }
}

impl BoxModel {
    /// An empty box in such air, in half space at 1 m.
    pub fn new(air: Air) -> Self {
        Self {
            air,
            chambers: Vec::new(),
            drivers: Vec::new(),
            ports: Vec::new(),
            radiators: Vec::new(),
            channels: Vec::new(),
            space: Space::Half,
            distance: 1.0,
        }
    }

    /// Whether the circuit can be calculated: every index in range, every
    /// measure over zero, every driver joined to one source.
    pub fn check(&self) -> Result<(), AcousticsError> {
        let positive = |value: f64| value.is_finite() && value > 0.0;
        if self.drivers.is_empty() {
            return setup("the loudspeaker has no driver");
        }
        for chamber in &self.chambers {
            if !positive(chamber.volume) {
                return setup("a chamber has no air in it");
            }
            let qualities = [chamber.losses.absorption, chamber.losses.leak];
            if qualities.into_iter().flatten().any(|q| !positive(q)) {
                return setup("the losses of a chamber must be over zero");
            }
            if let Some(filling) = chamber.filling
                && !((0.0..=1.0).contains(&filling.share) && positive(filling.flow_resistivity))
            {
                return setup(
                    "a chamber's damping material needs a flow resistivity and cannot fill more than the chamber",
                );
            }
        }
        for port in &self.ports {
            if !positive(port.area) || !(port.length.is_finite() && port.length >= 0.0) {
                return setup("a port needs an opening and a length");
            }
            let whole = port.length + port.ends[0].added(port.area) + port.ends[1].added(port.area);
            if !positive(whole) {
                return setup("a port needs an opening and a length");
            }
            if port.quality.is_some_and(|q| !positive(q)) {
                return setup("the losses of a port must be over zero");
            }
        }
        let sides = self
            .ports
            .iter()
            .map(|port| [port.from, port.to])
            .chain(
                self.drivers
                    .iter()
                    .map(|driver| [driver.front, driver.rear]),
            )
            .chain(self.radiators.iter().map(|cone| [cone.front, cone.rear]));
        for [one, other] in sides {
            for side in [one, other] {
                if let Side::Chamber(chamber) = side
                    && chamber >= self.chambers.len()
                {
                    return setup("a driver or port opens into a chamber that is not there");
                }
            }
        }
        let mut joined = vec![0usize; self.drivers.len()];
        for channel in &self.channels {
            let drivers = channel.wiring.drivers();
            if drivers.is_empty() {
                return setup("an amplifier channel has no driver");
            }
            for driver in drivers {
                match joined.get_mut(driver) {
                    Some(count) => *count += 1,
                    None => return setup("an amplifier channel names a driver that is not there"),
                }
            }
        }
        if joined.iter().any(|count| *count != 1) {
            return setup("every driver must be joined to one amplifier channel");
        }
        if !positive(self.distance) {
            return setup("the distance of the level must be over zero");
        }
        Ok(())
    }

    /// The chamber's compliance at a frequency, its filling taken as a
    /// fluid of its own (Miki 1990), m³/Pa.
    fn compliance(&self, chamber: usize, frequency: f64) -> Complex {
        let chamber = &self.chambers[chamber];
        let share = chamber.filling.map_or(0.0, |filling| filling.share);
        let open = Complex::from(chamber.volume * (1.0 - share) / self.air.stiffness());
        match chamber.filling {
            Some(filling) if share > 0.0 => {
                let fluid = miki(&self.air, filling.flow_resistivity, frequency);
                open + Complex::from(chamber.volume * share) / fluid.stiffness
            }
            _ => open,
        }
    }

    /// The ports and the passive radiators: their mass by flow, their own
    /// stiffness by volume, and the sides they join, `from` to `to`.
    fn movers(&self) -> Vec<(Mover, f64, f64, [Side; 2])> {
        let ports = self.ports.iter().enumerate().map(|(index, port)| {
            let mass = port.mass(&self.air);
            (Mover::Port(index), mass, 0.0, [port.from, port.to])
        });
        let radiators = self.radiators.iter().enumerate().map(|(index, cone)| {
            let square = cone.radiator.sd * cone.radiator.sd;
            (
                Mover::Radiator(index),
                cone.radiator.mms / square,
                1.0 / (cone.radiator.cms * square),
                [cone.rear, cone.front],
            )
        });
        ports.chain(radiators).collect()
    }

    /// The stiffness between the volumes the movers push, at a frequency.
    fn stiffness(&self, movers: &[(Mover, f64, f64, [Side; 2])], frequency: f64) -> Vec<f64> {
        let n = movers.len();
        let mut stiffness = vec![0.0; n * n];
        for (index, (_, _, own, _)) in movers.iter().enumerate() {
            stiffness[index * n + index] += own;
        }
        for chamber in 0..self.chambers.len() {
            let spring = 1.0 / self.compliance(chamber, frequency).re;
            let into: Vec<f64> = movers
                .iter()
                .map(|(_, _, _, [from, to])| {
                    let at = |side: &Side| f64::from(u8::from(*side == Side::Chamber(chamber)));
                    at(to) - at(from)
                })
                .collect();
            for i in 0..n {
                for j in 0..n {
                    stiffness[i * n + j] += spring * into[i] * into[j];
                }
            }
        }
        stiffness
    }

    /// The box's resonances with the drivers' cones held, ascending: one
    /// for each port and passive radiator that has a chamber.
    pub fn tunings(&self) -> Vec<Tuning> {
        let movers = self.movers();
        let n = movers.len();
        let at = |frequency: f64| {
            let mut scaled = self.stiffness(&movers, frequency);
            for i in 0..n {
                for j in 0..n {
                    scaled[i * n + j] /= (movers[i].1 * movers[j].1).sqrt();
                }
            }
            symmetric_eigen(&scaled, n)
        };
        (0..n)
            .filter_map(|index| {
                // A filling's stiffness follows the frequency: found again
                // at the one it gave.
                let mut found: Option<Tuning> = None;
                for _ in 0..4 {
                    let pairs = at(found.map_or(50.0, |tuning| tuning.frequency));
                    let (value, vector) = &pairs[index];
                    let frequency = value.max(0.0).sqrt() / TAU;
                    let most = (0..n)
                        .max_by(|a, b| vector[*a].abs().total_cmp(&vector[*b].abs()))
                        .unwrap_or(0);
                    if frequency < 0.1 {
                        return None;
                    }
                    found = Some(Tuning {
                        frequency,
                        mover: movers[most].0,
                    });
                }
                found
            })
            .collect()
    }

    /// The mass by flow a port or radiator needs, everything else as it
    /// is, for the box to have a resonance at `frequency` with its cones
    /// held.
    fn mass_for(&self, mover: Mover, frequency: f64) -> Result<f64, AcousticsError> {
        let movers = self.movers();
        let n = movers.len();
        let Some(place) = movers.iter().position(|(one, ..)| *one == mover) else {
            return setup("the port to tune is not there");
        };
        if !(frequency > 0.0 && frequency.is_finite()) {
            return setup("the frequency to tune to must be over zero");
        }
        let square = (TAU * frequency).powi(2);
        let mut dynamic = self.stiffness(&movers, frequency);
        for i in 0..n {
            dynamic[i * n + i] -= square * movers[i].1;
        }
        // Its own stiffness and that of the others behind it.
        let own = dynamic[place * n + place] + square * movers[place].1;
        let others: Vec<usize> = (0..n).filter(|i| *i != place).collect();
        let mut rest = own;
        if !others.is_empty() {
            let mut inner = Vec::with_capacity(others.len() * others.len());
            for i in &others {
                inner.extend(others.iter().map(|j| dynamic[i * n + j]));
            }
            let side: Vec<f64> = others.iter().map(|i| dynamic[i * n + place]).collect();
            // Singular: the others alone resonate at that very frequency.
            rest = match solve_real(&inner, &side) {
                Some(solved) => own - side.iter().zip(&solved).map(|(a, b)| a * b).sum::<f64>(),
                None => f64::NAN,
            };
        }
        if rest.is_nan() || rest <= 0.0 {
            return setup(
                "nothing tunes the box to that frequency by this opening: its other openings or the radiator's own suspension stand against it",
            );
        }
        Ok(rest / square)
    }

    /// The length that tunes the box to `frequency` by one of its ports,
    /// everything else as it is, m. Refused in words when no length does.
    pub fn port_length_for(&self, port: usize, frequency: f64) -> Result<f64, AcousticsError> {
        self.check()?;
        let mass = self.mass_for(Mover::Port(port), frequency)?;
        let port = &self.ports[port];
        let whole = mass * port.area * port.count.max(1) as f64 / self.air.density;
        let length = whole - port.ends[0].added(port.area) - port.ends[1].added(port.area);
        if length <= 0.0 {
            return setup(
                "the port would have no length left at that frequency: give it a larger opening or tune lower",
            );
        }
        Ok(length)
    }

    /// The moving mass of a passive radiator that tunes the box to
    /// `frequency`, its added mass included, kg.
    pub fn radiator_mass_for(
        &self,
        radiator: usize,
        frequency: f64,
    ) -> Result<f64, AcousticsError> {
        self.check()?;
        let mass = self.mass_for(Mover::Radiator(radiator), frequency)?;
        let area = self.radiators[radiator].radiator.sd;
        Ok(mass * area * area)
    }

    /// The angular frequency at which a chamber's losses are given: its
    /// resonance with its ports and radiators, or in a closed one with its
    /// drivers.
    fn loss_reference(&self, chamber: usize) -> f64 {
        let compliance = self.compliance(chamber, 50.0).re;
        let here = Side::Chamber(chamber);
        let open: f64 = self
            .movers()
            .iter()
            .filter(|(_, _, _, [from, to])| (*from == here) != (*to == here))
            .map(|(_, mass, own, _)| (own + 1.0 / compliance) / mass)
            .sum();
        if open > 0.0 {
            return open.sqrt();
        }
        self.drivers
            .iter()
            .filter(|driver| (driver.front == here) != (driver.rear == here))
            .map(|mounted| {
                let driver = &mounted.driver;
                let spring = driver.sd * driver.sd / compliance;
                ((1.0 / driver.cms + spring) / driver.mms).sqrt()
            })
            .fold(None, |most: Option<f64>, one| {
                Some(most.map_or(one, |most| most.max(one)))
            })
            .unwrap_or(TAU * 50.0)
    }

    /// What a chamber's leaks let out for each pascal in it, m³/s: through a
    /// resistance of Q / (ω C).
    fn leak(&self, chamber: usize, references: &[f64], frequency: f64) -> f64 {
        let quality = self.chambers[chamber].losses.leak;
        quality.map_or(0.0, |quality| {
            references[chamber] * self.compliance(chamber, frequency).re / quality
        })
    }

    /// The air all the leaks let into the open, m³/s.
    fn leaked(&self, solved: &[Complex], references: &[f64], frequency: f64) -> Complex {
        (0..self.chambers.len())
            .map(|chamber| solved[chamber] * self.leak(chamber, references, frequency))
            .sum()
    }

    fn places(&self, wires: &Wires) -> Places {
        let ports = self.chambers.len();
        let radiators = ports + self.ports.len();
        let drivers = radiators + self.radiators.len();
        let wire = drivers + self.drivers.len();
        Places {
            ports,
            radiators,
            drivers,
            wires: wire,
            count: wire + 2 * wires.all.len(),
        }
    }

    /// Every unknown at a frequency for 1 V of each channel in turn.
    fn solve_at(
        &self,
        wires: &Wires,
        places: &Places,
        references: &[f64],
        frequency: f64,
    ) -> Result<Vec<Vec<Complex>>, AcousticsError> {
        let one = Complex::new(1.0, 0.0);
        let speed = TAU * frequency;
        let jw = J * speed;
        let mut system = Square::zeros(places.count);
        // Adds `factor` times the pressure on a side to a row.
        let pressure = |system: &mut Square, row: usize, side: Side, factor: Complex| {
            if let Side::Chamber(chamber) = side {
                system.add(row, chamber, factor);
            }
        };
        for (index, chamber) in self.chambers.iter().enumerate() {
            let compliance = self.compliance(index, frequency);
            let resonance = references[index];
            let volume = compliance.re;
            let mut into = one / (jw * compliance);
            if let Some(quality) = chamber.losses.absorption {
                into += 1.0 / (resonance * volume * quality);
            }
            let leak = self.leak(index, references, frequency);
            // What flows in less what the air takes up and lets out: 0.
            system.add(index, index, -(one / into + leak));
        }
        let flow_into = |system: &mut Square, side: Side, column: usize, factor: f64| {
            if let Side::Chamber(chamber) = side {
                system.add(chamber, column, Complex::from(factor));
            }
        };
        for (index, port) in self.ports.iter().enumerate() {
            let row = places.ports + index;
            let mass = port.mass(&self.air);
            // Its losses are given at the resonance of the chamber it opens
            // from, else of the one it opens to.
            let reference = match (port.from, port.to) {
                (Side::Chamber(chamber), _) | (_, Side::Chamber(chamber)) => references[chamber],
                _ => speed,
            };
            let loss = port
                .quality
                .map_or(0.0, |quality| reference * mass / quality);
            pressure(&mut system, row, port.from, one);
            pressure(&mut system, row, port.to, -one);
            system.add(row, row, -(jw * mass + loss));
            flow_into(&mut system, port.to, row, 1.0);
            flow_into(&mut system, port.from, row, -1.0);
        }
        for (index, cone) in self.radiators.iter().enumerate() {
            let row = places.radiators + index;
            let area = cone.radiator.sd;
            let impedance =
                jw * cone.radiator.mms + cone.radiator.rms + one / (jw * cone.radiator.cms);
            pressure(&mut system, row, cone.rear, Complex::from(area));
            pressure(&mut system, row, cone.front, Complex::from(-area));
            system.add(row, row, -impedance);
            flow_into(&mut system, cone.front, row, area);
            flow_into(&mut system, cone.rear, row, -area);
        }
        for (index, mounted) in self.drivers.iter().enumerate() {
            let row = places.drivers + index;
            let driver = &mounted.driver;
            let impedance = jw * driver.mms + driver.rms + one / (jw * driver.cms);
            pressure(&mut system, row, mounted.rear, Complex::from(driver.sd));
            pressure(&mut system, row, mounted.front, Complex::from(-driver.sd));
            system.add(row, row, -impedance);
            flow_into(&mut system, mounted.front, row, driver.sd);
            flow_into(&mut system, mounted.rear, row, -driver.sd);
        }
        let coils: Vec<Coil> = self
            .drivers
            .iter()
            .map(|mounted| Coil::of(&mounted.driver, mounted.reversed))
            .collect();
        let at = (places.drivers, places.wires);
        wires.equations(&mut system, &self.channels, &coils, at, jw);
        let Some(factor) = system.factor() else {
            return setup("the loudspeaker's circuit has no solution: check its values");
        };
        Ok(wires
            .roots
            .iter()
            .map(|root| {
                let mut right = vec![Complex::new(0.0, 0.0); places.count];
                right[places.wires + 2 * root] = one;
                factor.solve(&right)
            })
            .collect())
    }

    /// The air an unknown flow pushes into the open: `from` to `to`.
    fn outward(from: Side, to: Side) -> f64 {
        let out = |side: Side| f64::from(u8::from(side == Side::Outside));
        out(to) - out(from)
    }

    /// The air all that moves pushes into the open, m³/s.
    fn outflow(&self, places: &Places, solved: &[Complex]) -> Complex {
        let ports = self.ports.iter().enumerate();
        let ports =
            ports.map(|(i, port)| solved[places.ports + i] * Self::outward(port.from, port.to));
        let cones = self.radiators.iter().enumerate();
        let cones = cones.map(|(i, cone)| {
            solved[places.radiators + i] * cone.radiator.sd * Self::outward(cone.rear, cone.front)
        });
        let drivers = self.drivers.iter().enumerate();
        let drivers = drivers.map(|(i, one)| {
            solved[places.drivers + i] * one.driver.sd * Self::outward(one.rear, one.front)
        });
        ports.chain(cones).chain(drivers).sum()
    }

    /// The pressure at the model's distance of so much flow into the open,
    /// the way there left out of the phase, Pa.
    pub fn pressure_of(&self, flow: Complex, frequency: f64) -> Complex {
        flow * J * (TAU * frequency * self.air.density / (self.space.angle() * self.distance))
    }

    /// The response at the given frequencies.
    pub fn respond(&self, frequencies: &[f64]) -> Result<Response, AcousticsError> {
        self.check()?;
        if frequencies.iter().any(|f| !(f.is_finite() && *f > 0.0)) {
            return setup("a frequency must be over zero");
        }
        let wires = Wires::of(&self.channels);
        let places = self.places(&wires);
        let references: Vec<f64> = (0..self.chambers.len())
            .map(|chamber| self.loss_reference(chamber))
            .collect();
        let mut channels: Vec<ChannelResponse> = self
            .channels
            .iter()
            .map(|_| ChannelResponse {
                excursion: vec![Vec::new(); self.drivers.len()],
                terminals: vec![Vec::new(); self.drivers.len()],
                driver_flow: vec![Vec::new(); self.drivers.len()],
                port_speed: vec![Vec::new(); self.ports.len()],
                port_flow: vec![Vec::new(); self.ports.len()],
                radiator_excursion: vec![Vec::new(); self.radiators.len()],
                radiator_flow: vec![Vec::new(); self.radiators.len()],
                ..ChannelResponse::default()
            })
            .collect();
        for &frequency in frequencies {
            let solve = |f: f64| self.solve_at(&wires, &places, &references, f);
            let here = solve(frequency)?;
            // The group delay by a central difference of the pressure.
            let step = 1e-4;
            let (low, high) = (frequency * (1.0 - step), frequency * (1.0 + step));
            let (before, after) = (solve(low)?, solve(high)?);
            let jw = J * TAU * frequency;
            for (index, response) in channels.iter_mut().enumerate() {
                let solved = &here[index];
                let root = places.wires + 2 * wires.roots[index];
                response.impedance.push(solved[root + 1].inv());
                let pressure = |solved: &[Complex], f: f64| {
                    let leaked = self.leaked(solved, &references, f);
                    self.pressure_of(self.outflow(&places, solved) + leaked, f)
                };
                let now = pressure(solved, frequency);
                response.pressure.push(now);
                let leaked = self.leaked(solved, &references, frequency);
                response.leak_flow.push(leaked);
                let change = pressure(&after[index], high) - pressure(&before[index], low);
                let delay = -(change / now).im / (TAU * (high - low));
                let delay = if delay.is_finite() { delay } else { 0.0 };
                response.group_delay.push(delay);
                for (wire, kind) in wires.all.iter().enumerate() {
                    if let Wire::Driver(driver) = kind {
                        let volts = solved[places.wires + 2 * wire];
                        response.terminals[*driver].push(volts);
                    }
                }
                for (driver, mounted) in self.drivers.iter().enumerate() {
                    let speed = solved[places.drivers + driver];
                    response.excursion[driver].push(speed / jw);
                    let out = Self::outward(mounted.rear, mounted.front) * mounted.driver.sd;
                    response.driver_flow[driver].push(speed * out);
                }
                for (at, port) in self.ports.iter().enumerate() {
                    let flow = solved[places.ports + at];
                    let area = port.area * port.count.max(1) as f64;
                    response.port_speed[at].push(flow / area);
                    response.port_flow[at].push(flow * Self::outward(port.from, port.to));
                }
                for (at, cone) in self.radiators.iter().enumerate() {
                    let speed = solved[places.radiators + at];
                    response.radiator_excursion[at].push(speed / jw);
                    let out = Self::outward(cone.rear, cone.front) * cone.radiator.sd;
                    response.radiator_flow[at].push(speed * out);
                }
            }
        }
        Ok(Response {
            frequencies: frequencies.to_vec(),
            channels,
        })
    }

    /// The loudest a channel plays at each frequency of its response,
    /// within every driver's and passive radiator's excursion and every
    /// driver's rated power, taken at its rated impedance (at its coil's
    /// resistance without one).
    pub fn loudest(&self, channel: &ChannelResponse) -> Vec<Loudest> {
        (0..channel.pressure.len())
            .map(|at| {
                let mut found = (f64::INFINITY, Limit::None);
                let mut within = |most: Option<f64>, amplitude: f64, limit: Limit| {
                    if let Some(most) = most
                        && amplitude > 0.0
                        && most / amplitude < found.0
                    {
                        found = (most / amplitude, limit);
                    }
                };
                for (index, mounted) in self.drivers.iter().enumerate() {
                    let driver = &mounted.driver;
                    let excursion = SQRT_2 * channel.excursion[index][at].norm();
                    within(driver.xmax, excursion, Limit::Excursion(index));
                    let rated = driver.rated_impedance.unwrap_or(driver.re);
                    let volts = driver.power.map(|power| (power * rated).sqrt());
                    let terminal = channel.terminals[index][at].norm();
                    within(volts, terminal, Limit::Power(index));
                }
                for (index, cone) in self.radiators.iter().enumerate() {
                    let excursion = SQRT_2 * channel.radiator_excursion[index][at].norm();
                    within(cone.radiator.xmax, excursion, Limit::Radiator(index));
                }
                let (volts, limit) = found;
                let one = level(channel.pressure[at]);
                let level = if volts.is_finite() {
                    one + decibels(volts)
                } else {
                    f64::INFINITY
                };
                Loudest {
                    volts,
                    level,
                    limit,
                }
            })
            .collect()
    }
}
