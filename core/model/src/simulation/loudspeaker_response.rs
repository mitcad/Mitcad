// SPDX-License-Identifier: MIT
//! Box Response (mitcad#7998): the loudspeaker's response worked out at once
//! from its air ([`BoxAir`]), its drivers' values and the study's crossover,
//! as a circuit (`mitcad_acoustics::response`), and what a goal asks of it:
//! a port's length for a tuning and volumes for the usual alignments.

use std::f64::consts::{SQRT_2, TAU};

use mitcad_acoustics::crossover::{Sum, SumInput, Way, sum};
use mitcad_acoustics::{
    AlignmentKind, BoxModel, Chamber, ChamberLosses, Channel, ChannelResponse, Complex, Curve,
    Filling, LOUD_PORT, MountedDriver, MountedRadiator, Mover, Port, PortEnd, Side, Wiring,
    alignments, decibels, frequencies, level, unwrapped_phase,
};
use serde::{Deserialize, Serialize};

use super::crossover::WayLoad;
use super::loudspeaker::StudyLoudspeaker;
use super::loudspeaker_box::BoxAir;
use crate::driver_data::{DriverGiven, DriverKind, MeasuredCurve};
use crate::features::OccurrencePath;
use crate::ids::ComponentUid;
use crate::transform::Transform;

/// The frequencies of Box Response, Hz.
const FROM: f64 = 20.0;
const TO: f64 = 20_000.0;
const PER_OCTAVE: usize = 24;
/// The voltage a measured level curve is taken at: a data sheet's.
const SHEET_VOLTS: f64 = 2.83;
/// The Q by all losses of the vented boxes suggested.
const VENTED_QUALITY: f64 = 7.0;
/// mm to m, mm² to m², mm³ to m³.
const MM: f64 = 1e-3;
const MM2: f64 = 1e-6;
const MM3: f64 = 1e-9;

/// A driver or a passive radiator of a study.
#[derive(Debug, Clone, PartialEq)]
pub struct StudyDriver {
    pub component: ComponentUid,
    pub occurrence: OccurrencePath,
    /// Its name where it is placed.
    pub name: String,
    pub given: DriverGiven,
    pub placement: Transform,
}

/// Where a study's driver is among the model's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Driver(usize),
    Radiator(usize),
}

/// A way of the crossover with its drivers found.
#[derive(Debug, Clone, PartialEq)]
pub struct WaySetup {
    pub name: String,
    /// By their places among the model's drivers.
    pub drivers: Vec<usize>,
    pub series: bool,
    pub load: WayLoad,
    pub amplifier: usize,
}

/// The box as a circuit, one channel for each way.
#[derive(Debug, Clone, PartialEq)]
pub struct BoxSetup {
    pub model: BoxModel,
    /// By the study's driver.
    pub slots: Vec<Slot>,
    pub ways: Vec<WaySetup>,
    /// By port: the area of its mouth, m².
    pub mouths: Vec<f64>,
}

/// The circuit of a study's box.
pub fn box_setup(
    values: &StudyLoudspeaker,
    drivers: &[StudyDriver],
    air: &BoxAir,
) -> Result<BoxSetup, String> {
    let mut model = BoxModel::new(values.air());
    model.space = values.space();
    model.distance = values.distance * MM;
    let loss = |q: f64| (q > 0.0).then_some(q);
    for chamber in &air.chambers {
        let filled: f64 = chamber.damping.iter().map(|(_, volume)| volume).sum();
        // Several materials in one chamber count by their volumes.
        let resistivity: f64 = chamber
            .damping
            .iter()
            .map(|(index, volume)| {
                let material = values.damping.get(*index).map(|d| d.material);
                volume * material.unwrap_or_default().flow_resistivity()
            })
            .sum();
        model.chambers.push(Chamber {
            volume: chamber.volume * MM3,
            losses: ChamberLosses {
                absorption: loss(values.losses.absorption),
                leak: loss(values.losses.leak),
            },
            filling: (filled > 0.0).then(|| Filling {
                share: (filled / chamber.volume).min(1.0),
                flow_resistivity: resistivity / filled,
            }),
        });
    }
    let mut slots = Vec::with_capacity(drivers.len());
    for (driver, sides) in drivers.iter().zip(&air.drivers) {
        let words = |why: String| format!("{}: {why}", driver.name);
        let (front, rear) = (sides.front.side(), sides.rear.side());
        match driver.given.kind {
            DriverKind::Driver => {
                slots.push(Slot::Driver(model.drivers.len()));
                model.drivers.push(MountedDriver {
                    driver: driver.given.driver(&model.air).map_err(words)?,
                    front,
                    rear,
                    reversed: false,
                });
            }
            DriverKind::PassiveRadiator => {
                slots.push(Slot::Radiator(model.radiators.len()));
                model.radiators.push(MountedRadiator {
                    radiator: driver.given.passive_radiator(&model.air).map_err(words)?,
                    front,
                    rear,
                });
            }
        }
    }
    for port in &air.ports {
        model.ports.push(Port {
            from: port.from.side(),
            to: port.to.side(),
            area: port.area * MM2,
            length: port.even_length * MM,
            ends: [PortEnd::Free, PortEnd::Flanged],
            count: 1,
            quality: loss(values.losses.port),
        });
    }
    for (port, own) in values.ports.iter().zip(&mut model.ports) {
        if let Some(length) = port.length {
            own.length = length * MM;
        }
    }
    let ways = way_setups(values, drivers, &slots, &model)?;
    model.channels = ways
        .iter()
        .map(|way| {
            let own = way.drivers.iter().map(|d| Wiring::Driver(*d)).collect();
            Channel {
                wiring: if way.series {
                    Wiring::Series(own)
                } else {
                    Wiring::Parallel(own)
                },
                source_resistance: 0.0,
            }
        })
        .collect();
    model.check().map_err(|e| e.to_string())?;
    let mouths = air.ports.iter().map(|port| port.mouth_area * MM2).collect();
    Ok(BoxSetup {
        model,
        slots,
        ways,
        mouths,
    })
}

/// The ways with their drivers; all drivers side by side in one when the
/// study names none.
fn way_setups(
    values: &StudyLoudspeaker,
    drivers: &[StudyDriver],
    slots: &[Slot],
    model: &BoxModel,
) -> Result<Vec<WaySetup>, String> {
    let place = |index: usize| match slots[index] {
        Slot::Driver(place) => Some(place),
        Slot::Radiator(_) => None,
    };
    if values.ways.is_empty() {
        let own: Vec<usize> = (0..slots.len()).filter_map(place).collect();
        return Ok(vec![WaySetup {
            name: "All drivers".to_owned(),
            load: load_of(model, &own, false),
            drivers: own,
            series: false,
            amplifier: 0,
        }]);
    }
    let mut out = Vec::with_capacity(values.ways.len());
    for way in &values.ways {
        let mut own = Vec::with_capacity(way.drivers.len());
        for wanted in &way.drivers {
            let index = drivers
                .iter()
                .position(|d| d.occurrence == *wanted)
                .ok_or_else(|| {
                    format!(
                        "{} has a driver that is not in the study: choose the drivers of this group again",
                        way.name
                    )
                })?;
            own.push(place(index).ok_or_else(|| {
                format!(
                    "{} is a passive radiator: it hangs on no amplifier",
                    drivers[index].name
                )
            })?);
        }
        out.push(WaySetup {
            name: way.name.clone(),
            load: load_of(model, &own, way.series),
            drivers: own,
            series: way.series,
            amplifier: way.amplifier.saturating_sub(1) as usize,
        });
    }
    // The amplifiers as they are used, from 0 without a gap.
    let mut used: Vec<usize> = out.iter().map(|way| way.amplifier).collect();
    used.sort_unstable();
    used.dedup();
    for way in &mut out {
        way.amplifier = used.binary_search(&way.amplifier).unwrap_or(0);
    }
    if let Some(index) = (0..drivers.len()).find(|index| {
        place(*index).is_some_and(|own| !out.iter().any(|way| way.drivers.contains(&own)))
    }) {
        return Err(format!(
            "{} is in no driver group of the crossover",
            drivers[index].name
        ));
    }
    Ok(out)
}

/// What a way's filters see of its drivers.
fn load_of(model: &BoxModel, drivers: &[usize], series: bool) -> WayLoad {
    let own: Vec<_> = drivers.iter().map(|d| &model.drivers[*d].driver).collect();
    let joined = |each: &dyn Fn(usize) -> f64| {
        let values = (0..own.len()).map(each);
        if series {
            values.sum::<f64>()
        } else {
            let whole: f64 = values.map(|v| 1.0 / v.max(1e-9)).sum();
            1.0 / whole.max(1e-9)
        }
    };
    let mean = |each: &dyn Fn(usize) -> f64| {
        (0..own.len()).map(each).sum::<f64>() / own.len().max(1) as f64
    };
    // The air of a closed chamber raises a driver's resonance and its Q values
    // alike (Small 1972), the way's drivers there going together. In one with
    // a port or a passive radiator the impedance has two peaks, and the values
    // stay those in free air.
    let raised = |d: usize| {
        let mounted = &model.drivers[drivers[d]];
        let of_air = [mounted.front, mounted.rear].map(|side| {
            let Side::Chamber(index) = side else {
                return 0.0;
            };
            if !is_closed(model, index) {
                return 0.0;
            }
            let area: f64 = drivers
                .iter()
                .map(|other| &model.drivers[*other])
                .filter(|other| (other.front == side) != (other.rear == side))
                .map(|other| other.driver.sd)
                .sum();
            model.air.stiffness() * area / model.chambers[index].volume
        });
        (1.0 + (of_air[0] + of_air[1]) * own[d].sd * own[d].cms).sqrt()
    };
    WayLoad {
        // Without a rating a driver counts as a quarter more than its coil.
        impedance: joined(&|d| own[d].rated_impedance.unwrap_or(1.25 * own[d].re)),
        resistance: joined(&|d| own[d].re),
        // One that is not given leaves the way's unknown.
        inductance: if own.iter().all(|d| d.le > 0.0) {
            joined(&|d| own[d].le)
        } else {
            0.0
        },
        resonance: mean(&|d| own[d].fs() * raised(d)),
        qms: mean(&|d| own[d].qms() * raised(d)),
        qes: mean(&|d| own[d].qes(0.0) * raised(d)),
    }
}

/// Whether a chamber has neither a port nor a passive radiator.
fn is_closed(model: &BoxModel, index: usize) -> bool {
    let own = Side::Chamber(index);
    let radiators = &model.radiators;
    !model.ports.iter().any(|p| p.from == own || p.to == own)
        && !radiators.iter().any(|r| r.front == own || r.rear == own)
}

/// A driver's part of Box Response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DriverCurve {
    pub name: String,
    pub passive: bool,
    /// The cone's peak excursion, mm.
    pub excursion: Vec<f64>,
    /// mm.
    pub xmax: Option<f64>,
    /// Up to here its cone moves as one piece, Hz.
    pub rigid_until: Option<f64>,
    /// From here on its measured curve is used, Hz.
    pub measured_from: Option<f64>,
}

/// A port's part of Box Response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortCurve {
    pub name: String,
    /// The air's peak speed in it, m/s.
    pub speed: Vec<f64>,
}

/// A way's part of Box Response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WayCurve {
    pub name: String,
    pub level: Vec<f64>,
    pub phase: Vec<f64>,
}

/// What an amplifier sees.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImpedanceCurve {
    /// Ω.
    pub size: Vec<f64>,
    /// Degrees.
    pub phase: Vec<f64>,
    /// The lowest one, Ω, and where, Hz.
    pub lowest: f64,
    pub lowest_at: f64,
}

/// A resonance of the box by a port or a passive radiator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TuningRow {
    /// Hz.
    pub frequency: f64,
    /// The port's or the passive radiator's name.
    pub by: String,
}

/// A chamber's part of Box Response.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ChamberRow {
    /// Litres of air, damping material and all.
    pub volume: f64,
    /// The share of it damping material fills.
    pub filled: f64,
    /// Its resonance with its drivers when it is closed, Hz.
    pub resonance: Option<f64>,
}

/// Box Response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoxResponse {
    pub box_type: BoxType,
    /// Hz.
    pub frequencies: Vec<f64>,
    /// dB at the study's distance and voltage.
    pub level: Vec<f64>,
    /// Degrees, without jumps.
    pub phase: Vec<f64>,
    /// ms.
    pub group_delay: Vec<f64>,
    /// By amplifier.
    pub impedance: Vec<ImpedanceCurve>,
    pub ways: Vec<WayCurve>,
    pub drivers: Vec<DriverCurve>,
    pub ports: Vec<PortCurve>,
    /// The largest level by the drivers' excursion and rated power, dB; none
    /// where nothing limits it.
    pub loudest: Vec<Option<f64>>,
    pub tunings: Vec<TuningRow>,
    pub chambers: Vec<ChamberRow>,
    /// Where the level is 3 dB below that of 200 to 500 Hz, Hz.
    pub lower_limit: Option<f64>,
    pub warnings: Vec<String>,
    pub notes: Vec<String>,
}

/// What a box is, by what was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoxType {
    Closed,
    Vented,
    PassiveRadiator,
    /// A driver between two chambers.
    BandPass,
}

impl BoxType {
    fn of(model: &BoxModel) -> Self {
        let within = |side: Side| matches!(side, Side::Chamber(_));
        if model
            .drivers
            .iter()
            .any(|d| within(d.front) && within(d.rear))
        {
            Self::BandPass
        } else if !model.radiators.is_empty() {
            Self::PassiveRadiator
        } else if !model.ports.is_empty() {
            Self::Vented
        } else {
            Self::Closed
        }
    }
}

/// The response at some frequencies with every way through its filter.
pub struct Answer {
    pub channels: Vec<ChannelResponse>,
    pub input: SumInput,
    pub sum: Sum,
}

/// The frequencies a driver's measured phase is fitted to the model's at:
/// half an octave to each side of where its curve begins to count.
fn around(from: f64) -> impl Iterator<Item = f64> {
    (-12..=12).map(move |k| from * (f64::from(k) / 24.0).exp2())
}

/// Ascending, each once.
fn ascending(mut frequencies: Vec<f64>) -> Vec<f64> {
    frequencies.sort_by(f64::total_cmp);
    frequencies.dedup();
    frequencies
}

/// The study's drivers' measured curves at some frequencies, where they take
/// the model's place: from the frequency the user gives on, over a third of
/// an octave, up to their last point.
pub(super) struct Measured {
    /// By the model's driver and the frequency: Pa at 1 m for 1 V at its
    /// terminals, in time with the model. Empty of a driver without a curve.
    levels: Vec<Vec<Option<Complex>>>,
    /// By way and frequency, Ω: where all its drivers have one.
    impedances: Vec<Vec<Option<Complex>>>,
}

/// A measured curve that is used, with the frequency from which it is.
fn used(curve: Option<&MeasuredCurve>, what: &str) -> Result<Option<(f64, Curve)>, String> {
    let Some((from, own)) = curve.and_then(|c| Some((c.used_above?, c.curve()))) else {
        return Ok(None);
    };
    if own.covers(from) {
        Ok(Some((from, own)))
    } else {
        Err(format!(
            "its measured {what} has no point at {from:.0} Hz, from which it is to be used"
        ))
    }
}

impl Measured {
    pub fn new(
        setup: &BoxSetup,
        drivers: &[StudyDriver],
        frequencies: &[f64],
    ) -> Result<Self, String> {
        let own: Vec<&StudyDriver> = drivers
            .iter()
            .zip(&setup.slots)
            .filter(|(_, slot)| matches!(slot, Slot::Driver(_)))
            .map(|(driver, _)| driver)
            .collect();
        let mut levels = Vec::with_capacity(own.len());
        let mut impedances = Vec::with_capacity(own.len());
        for driver in &own {
            let words = |why: String| format!("{}: {why}", driver.name);
            levels.push(used(driver.given.response.as_ref(), "level").map_err(words)?);
            impedances.push(used(driver.given.impedance.as_ref(), "impedance").map_err(words)?);
        }
        let mut out = Self {
            levels: vec![Vec::new(); own.len()],
            impedances: vec![vec![None; frequencies.len()]; setup.ways.len()],
        };
        if levels.iter().chain(&impedances).all(Option::is_none) {
            return Ok(out);
        }
        let words = |e: mitcad_acoustics::AcousticsError| e.to_string();
        let model = &setup.model;
        let begins = levels.iter().flatten().flat_map(|(from, _)| around(*from));
        let every = ascending(frequencies.iter().copied().chain(begins).collect());
        let response = model.respond(&every).map_err(words)?;
        let places: Vec<usize> = frequencies
            .iter()
            .map(|f| every.partition_point(|other| other < f))
            .collect();
        for (d, level) in levels.iter().enumerate() {
            let way = setup.ways.iter().position(|way| way.drivers.contains(&d));
            let (Some((from, curve)), Some(way)) = (level, way) else {
                continue;
            };
            let channel = &response.channels[way];
            let modelled: Vec<Complex> = every
                .iter()
                .enumerate()
                .map(|(at, f)| {
                    model.pressure_of(channel.driver_flow[d][at], *f) * model.distance * SHEET_VOLTS
                        / channel.terminals[d][at]
                })
                .collect();
            let whole = curve
                .pressures_above(*from, &every, &modelled)
                .map_err(words)?;
            out.levels[d] = places
                .iter()
                .map(|at| whole[*at].filter(|_| every[*at] > *from))
                .map(|own| own.map(|p| p / SHEET_VOLTS))
                .collect();
        }
        for (index, way) in setup.ways.iter().enumerate() {
            let each: Option<Vec<&(f64, Curve)>> = way
                .drivers
                .iter()
                .map(|d| impedances[*d].as_ref())
                .collect();
            let Some(each) = each.filter(|each| !each.is_empty()) else {
                continue;
            };
            let from = each.iter().map(|(from, _)| *from).fold(0.0, f64::max);
            let joined_at = |f: f64| -> Option<Complex> {
                let own: Vec<Complex> = each
                    .iter()
                    .map(|(_, curve)| curve.impedance_at(f))
                    .collect::<Option<_>>()?;
                Some(if way.series {
                    own.iter().sum()
                } else {
                    own.iter().map(|z| z.inv()).sum::<Complex>().inv()
                })
            };
            let (at, joined): (Vec<f64>, Vec<Complex>) =
                ascending(frequencies.iter().copied().chain([from]).collect())
                    .into_iter()
                    .filter_map(|f| Some((f, joined_at(f)?)))
                    .unzip();
            let modelled: Vec<Complex> = places
                .iter()
                .map(|at| response.channels[index].impedance[*at])
                .collect();
            out.impedances[index] = Curve::of_impedances(&at, &joined)
                .impedances_above(from, frequencies, &modelled)
                .map_err(|e| format!("{}: {e}", way.name))?
                .into_iter()
                .zip(frequencies)
                .map(|(own, f)| own.filter(|_| *f > from))
                .collect();
        }
        Ok(out)
    }

    /// The pressure of a driver at a frequency's place, Pa at 1 m for 1 V at
    /// its terminals, where its measured curve takes the model's place.
    pub fn pressure(&self, driver: usize, at: usize) -> Option<Complex> {
        *self.levels[driver].get(at)?
    }

    /// The same of a way's impedance.
    pub fn impedance(&self, way: usize, at: usize) -> Option<Complex> {
        self.impedances[way][at]
    }
}

/// Works out the box at the frequencies, every way for 1 V at its drivers,
/// and adds the ways through their filters.
pub fn answer(
    values: &StudyLoudspeaker,
    drivers: &[StudyDriver],
    setup: &BoxSetup,
    frequencies: &[f64],
) -> Result<Answer, String> {
    let words = |e: mitcad_acoustics::AcousticsError| e.to_string();
    let model = &setup.model;
    let response = model.respond(frequencies).map_err(words)?;
    let measured = Measured::new(setup, drivers, frequencies)?;
    let mut ways = Vec::with_capacity(setup.ways.len());
    for (index, (way, channel)) in setup.ways.iter().zip(&response.channels).enumerate() {
        let mut pressure = Vec::with_capacity(frequencies.len());
        let mut impedance = Vec::with_capacity(frequencies.len());
        for (at, frequency) in frequencies.iter().enumerate() {
            let flow = |flows: &[Vec<Complex>]| flows.iter().map(|f| f[at]).sum::<Complex>();
            let mut whole = model.pressure_of(
                flow(&channel.port_flow) + flow(&channel.radiator_flow) + channel.leak_flow[at],
                *frequency,
            );
            for d in 0..model.drivers.len() {
                // A driver of another way only goes along with the air.
                let own = measured
                    .pressure(d, at)
                    .filter(|_| way.drivers.contains(&d));
                whole += match own {
                    Some(measured) => measured * channel.terminals[d][at] / model.distance,
                    None => model.pressure_of(channel.driver_flow[d][at], *frequency),
                };
            }
            pressure.push(whole);
            let own = measured.impedance(index, at);
            impedance.push(own.unwrap_or(channel.impedance[at]));
        }
        ways.push((impedance, vec![pressure]));
    }
    let (input, sum) = through_filters(values, setup, frequencies, ways)?;
    Ok(Answer {
        channels: response.channels,
        input,
        sum,
    })
}

/// The ways, each with its drivers' impedance and what they give at each
/// point for 1 V, through their filters and together.
pub(super) fn through_filters(
    values: &StudyLoudspeaker,
    setup: &BoxSetup,
    frequencies: &[f64],
    ways: Vec<(Vec<Complex>, Vec<Vec<Complex>>)>,
) -> Result<(SumInput, Sum), String> {
    let ways = ways
        .into_iter()
        .zip(&setup.ways)
        .enumerate()
        .map(|(index, ((impedance, pressure), way))| {
            Ok(Way {
                stages: match values.ways.get(index) {
                    Some(own) => own.stages(&way.load)?,
                    None => Vec::new(),
                },
                impedance,
                pressure,
                amplifier: way.amplifier,
            })
        })
        .collect::<Result<_, String>>()?;
    let input = SumInput {
        frequencies: frequencies.to_vec(),
        ways,
        volts: values.voltage,
    };
    let sum = sum(&input).map_err(|e| e.to_string())?;
    Ok((input, sum))
}

/// What each amplifier sees.
pub(super) fn impedance_curves(sum: &Sum) -> Vec<ImpedanceCurve> {
    sum.impedance
        .iter()
        .zip(&sum.lowest)
        .map(|(curve, lowest)| ImpedanceCurve {
            size: curve.iter().map(|z| z.norm()).collect(),
            phase: curve.iter().map(|z| z.arg().to_degrees()).collect(),
            lowest: lowest.impedance,
            lowest_at: lowest.frequency,
        })
        .collect()
}

impl Answer {
    /// The peak of an amplitude that each channel gives for 1 V, through the
    /// ways' filters.
    fn peak(&self, volts: f64, at: usize, of: impl Fn(&ChannelResponse) -> Complex) -> f64 {
        let whole: Complex = self
            .channels
            .iter()
            .zip(&self.sum.shares)
            .map(|(channel, share)| of(channel) * share.transfer[at])
            .sum();
        SQRT_2 * volts * whole.norm()
    }
}

/// The group delay of pressures, ms.
fn group_delay(frequencies: &[f64], phases: &[f64]) -> Vec<f64> {
    let count = frequencies.len();
    (0..count)
        .map(|at| {
            let (one, other) = (at.saturating_sub(1), (at + 1).min(count - 1));
            let turn = (phases[other] - phases[one]).to_radians();
            let step = TAU * (frequencies[other] - frequencies[one]);
            if step > 0.0 { -turn / step * 1e3 } else { 0.0 }
        })
        .collect()
}

/// Where the level is 3 dB below its mean from 200 to 500 Hz.
fn lower_limit(frequencies: &[f64], level: &[f64]) -> Option<f64> {
    let middle: Vec<f64> = frequencies
        .iter()
        .zip(level)
        .filter(|(f, _)| (200.0..=500.0).contains(*f))
        .map(|(_, level)| *level)
        .collect();
    let wanted = middle.iter().sum::<f64>() / middle.len().max(1) as f64 - 3.0;
    let start = frequencies.iter().position(|f| *f >= 200.0)?;
    let below = (0..start).rev().find(|at| level[*at] < wanted)?;
    let (low, high) = (level[below], level[below + 1]);
    let share = if high > low {
        (wanted - low) / (high - low)
    } else {
        1.0
    };
    Some(frequencies[below] * (frequencies[below + 1] / frequencies[below]).powf(share))
}

/// Works out Box Response.
pub fn box_response(
    values: &StudyLoudspeaker,
    drivers: &[StudyDriver],
    air: &BoxAir,
) -> Result<BoxResponse, String> {
    let setup = box_setup(values, drivers, air)?;
    let model = &setup.model;
    let frequencies = frequencies(FROM, TO, PER_OCTAVE);
    let answer = answer(values, drivers, &setup, &frequencies)?;
    let volts = values.voltage;
    let whole = &answer.sum.pressure[0];
    let phase = unwrapped_phase(whole);
    let every = 0..frequencies.len();
    let mut warnings = Vec::new();
    let mut notes = air.notes.clone();

    let mut curves = Vec::with_capacity(drivers.len());
    for (driver, slot) in drivers.iter().zip(&setup.slots) {
        let name = &driver.name;
        let (excursion, xmax): (Vec<f64>, _) = match *slot {
            Slot::Driver(d) => (
                every
                    .clone()
                    .map(|at| answer.peak(volts, at, |c| c.excursion[d][at]) / MM)
                    .collect(),
                model.drivers[d].driver.xmax,
            ),
            Slot::Radiator(r) => (
                every
                    .clone()
                    .map(|at| answer.peak(volts, at, |c| c.radiator_excursion[r][at]) / MM)
                    .collect(),
                model.radiators[r].radiator.xmax,
            ),
        };
        let xmax = xmax.map(|x| x / MM);
        if let Some(xmax) = xmax
            && let Some(at) = every
                .clone()
                .filter(|at| excursion[*at] > xmax)
                .max_by(|a, b| excursion[*a].total_cmp(&excursion[*b]))
        {
            warnings.push(format!(
                "The cone of {name} goes {:.1} mm at {:.0} Hz, past its largest excursion of {xmax:.1} mm.",
                excursion[at], frequencies[at]
            ));
        }
        let (mut rigid_until, mut measured_from) = (None, None);
        if let Slot::Driver(d) = *slot {
            let limit = model.drivers[d].driver.rigid_until(&model.air);
            rigid_until = Some(limit);
            measured_from = driver.given.response.as_ref().and_then(|c| c.used_above);
            if let Some(end) = driver
                .given
                .response
                .as_ref()
                .filter(|curve| curve.used_above.is_some())
                .and_then(|curve| curve.points.last())
                .filter(|end| end[0] < 0.99 * TO)
            {
                notes.push(format!(
                    "The measured level of {name} ends at {:.0} Hz: above it the calculated one is shown.",
                    end[0]
                ));
            }
            if limit < TO && measured_from.is_none_or(|from| from > limit) {
                notes.push(format!(
                    "Above about {limit:.0} Hz the cone of {name} no longer moves as one piece: its own measured curve in Driver Data is better there."
                ));
            }
        }
        curves.push(DriverCurve {
            name: name.clone(),
            passive: matches!(slot, Slot::Radiator(_)),
            excursion,
            xmax,
            rigid_until,
            measured_from,
        });
    }
    let port_name = |index: usize| {
        values
            .ports
            .get(index)
            .map_or_else(String::new, |port| port.name.clone())
    };
    let ports: Vec<PortCurve> = (0..model.ports.len())
        .map(|p| PortCurve {
            name: port_name(p),
            speed: every
                .clone()
                .map(|at| answer.peak(volts, at, |c| c.port_speed[p][at]))
                .collect(),
        })
        .collect();
    for port in &ports {
        let most = every
            .clone()
            .max_by(|a, b| port.speed[*a].total_cmp(&port.speed[*b]));
        if let Some(at) = most.filter(|at| port.speed[*at] > LOUD_PORT) {
            warnings.push(format!(
                "The air in {} goes {:.0} m/s at {:.0} Hz: above {LOUD_PORT:.0} m/s it is heard as a noise.",
                port.name, port.speed[at], frequencies[at]
            ));
        }
    }
    let level: Vec<f64> = whole.iter().map(|p| level(*p)).collect();
    let loudest = every
        .clone()
        .map(|at| loudest_at(&answer, model, volts, at).map(|more| level[at] + more))
        .collect();
    let tunings = model
        .tunings()
        .iter()
        .map(|tuning| TuningRow {
            frequency: tuning.frequency,
            by: match tuning.mover {
                Mover::Port(p) => port_name(p),
                Mover::Radiator(r) => drivers
                    .iter()
                    .zip(&setup.slots)
                    .find(|(_, slot)| **slot == Slot::Radiator(r))
                    .map_or_else(String::new, |(driver, _)| driver.name.clone()),
            },
        })
        .collect();
    let impedance = impedance_curves(&answer.sum);
    let ways = setup
        .ways
        .iter()
        .zip(&answer.sum.shares)
        .map(|(way, share)| WayCurve {
            name: way.name.clone(),
            level: share.pressure[0]
                .iter()
                .map(|p| mitcad_acoustics::level(*p))
                .collect(),
            phase: unwrapped_phase(&share.pressure[0]),
        })
        .collect();
    Ok(BoxResponse {
        box_type: BoxType::of(model),
        group_delay: group_delay(&frequencies, &phase),
        lower_limit: lower_limit(&frequencies, &level),
        chambers: chamber_rows(model),
        level,
        phase,
        impedance,
        ways,
        drivers: curves,
        ports,
        loudest,
        tunings,
        frequencies,
        warnings,
        notes,
    })
}

/// How much louder than now the loudspeaker plays at a frequency before a
/// cone goes past its excursion or a driver gets more than its rated power,
/// dB; None without a limit.
fn loudest_at(answer: &Answer, model: &BoxModel, volts: f64, at: usize) -> Option<f64> {
    let mut most = f64::INFINITY;
    let mut within = |limit: Option<f64>, now: f64| {
        if let Some(limit) = limit
            && now > 0.0
        {
            most = most.min(limit / now);
        }
    };
    for (d, mounted) in model.drivers.iter().enumerate() {
        let driver = &mounted.driver;
        within(driver.xmax, answer.peak(volts, at, |c| c.excursion[d][at]));
        let rated = driver
            .power
            .map(|power| (power * driver.rated_impedance.unwrap_or(driver.re)).sqrt());
        within(
            rated,
            answer.peak(volts, at, |c| c.terminals[d][at]) / SQRT_2,
        );
    }
    for (r, mounted) in model.radiators.iter().enumerate() {
        within(
            mounted.radiator.xmax,
            answer.peak(volts, at, |c| c.radiator_excursion[r][at]),
        );
    }
    most.is_finite().then(|| decibels(most))
}

/// The chambers with the resonance of a closed one's drivers on its air.
fn chamber_rows(model: &BoxModel) -> Vec<ChamberRow> {
    model
        .chambers
        .iter()
        .enumerate()
        .map(|(index, chamber)| {
            let own = Side::Chamber(index);
            let behind: Vec<_> = model
                .drivers
                .iter()
                .filter(|d| (d.front == own) != (d.rear == own))
                .collect();
            // Several alike move together as one: their areas and the
            // springs' forces add.
            let resonance = (is_closed(model, index) && !behind.is_empty()).then(|| {
                let area: f64 = behind.iter().map(|d| d.driver.sd).sum();
                let mass: f64 = behind.iter().map(|d| d.driver.mms).sum();
                let spring: f64 = behind.iter().map(|d| 1.0 / d.driver.cms).sum();
                let of_air = model.air.stiffness() * area * area / chamber.volume;
                ((spring + of_air) / mass).sqrt() / TAU
            });
            ChamberRow {
                volume: chamber.volume * 1e3,
                filled: chamber.filling.map_or(0.0, |f| f.share),
                resonance,
            }
        })
        .collect()
}

/// A box to suggest for a driver.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SuggestedBox {
    pub kind: &'static str,
    pub name: &'static str,
    pub vented: bool,
    /// Litres.
    pub volume: f64,
    /// A closed box's resonance with the driver, a vented one's tuning, Hz.
    pub resonance: f64,
    /// Where the level is 3 dB down, Hz.
    pub lower_limit: f64,
    /// dB.
    pub ripple: f64,
}

/// The usual boxes for a driver, closed ones first; a kind the driver has
/// none of is left out.
pub fn suggested_boxes(
    values: &StudyLoudspeaker,
    given: &DriverGiven,
) -> Result<Vec<SuggestedBox>, String> {
    let air = values.air();
    let driver = given.driver(&air)?;
    Ok(alignments(&driver, &air, 0.0, VENTED_QUALITY)
        .into_iter()
        .map(|found| {
            let (kind, name, vented) = match found.kind {
                AlignmentKind::ClosedCritical => ("closed_critical", "Closed, tightest", false),
                AlignmentKind::ClosedBessel => ("closed_bessel", "Closed, even delay", false),
                AlignmentKind::ClosedButterworth => ("closed_butterworth", "Closed, flat", false),
                AlignmentKind::ClosedSmall => ("closed_small", "Closed, small", false),
                AlignmentKind::VentedQuasiButterworth => {
                    ("vented_quasi_butterworth", "Vented, flat", true)
                }
                AlignmentKind::VentedButterworth => {
                    ("vented_butterworth", "Vented, flattest", true)
                }
                AlignmentKind::VentedChebyshev => {
                    ("vented_chebyshev", "Vented, a little uneven", true)
                }
            };
            SuggestedBox {
                kind,
                name,
                vented,
                volume: found.volume * 1e3,
                resonance: found.resonance,
                lower_limit: found.lower_limit,
                ripple: found.ripple,
            }
        })
        .collect())
}

/// How much longer a port has to be, mm (shorter below 0), for the box to
/// resonate at `frequency`, everything else as it is.
pub fn port_change_for(
    values: &StudyLoudspeaker,
    drivers: &[StudyDriver],
    air: &BoxAir,
    port: usize,
    frequency: f64,
) -> Result<f64, String> {
    let setup = box_setup(values, drivers, air)?;
    let own = setup
        .model
        .ports
        .get(port)
        .ok_or_else(|| "the port to tune is not there".to_owned())?;
    let wanted = setup
        .model
        .port_length_for(port, frequency)
        .map_err(|e| e.to_string())?;
    Ok((wanted - own.length) / MM)
}

#[cfg(test)]
#[path = "loudspeaker_response_tests.rs"]
pub(in crate::simulation) mod tests;
