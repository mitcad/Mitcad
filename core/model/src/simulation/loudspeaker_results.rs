// SPDX-License-Identifier: MIT
//! What a loudspeaker study shows of its solves (mitcad#7998): the air and
//! walls' response and the radiation through the study's crossover, worked
//! out anew at every change of a filter without another solve; the fit of
//! the crossover to a target; and the numbers a kept result is compared by.

use std::collections::HashSet;
use std::sync::Arc;

use mitcad_acoustics::crossover::{
    Band, BandShape, FitProblem, Stage, Sum, SumInput, Target, fit, round_parts,
};
use mitcad_acoustics::files::{write_frd, write_zma};
use mitcad_acoustics::{Complex, Curve, unwrapped_phase};
use serde::{Deserialize, Serialize};

use super::crossover::CrossoverPart;
use super::loudspeaker::StudyLoudspeaker;
use super::loudspeaker_inside::{InsideResults, Liveliest, complex};
use super::loudspeaker_outside::{ConeMotion, Heard, OutsideResults, Sound, WayMotion};
use super::loudspeaker_response::{
    BoxResponse, BoxSetup, ImpedanceCurve, Measured, Slot, StudyDriver, WayCurve, answer,
    impedance_curves, through_filters,
};

/// The solves a study has now.
#[derive(Debug, Clone, Default)]
pub struct Solves {
    pub inside: Option<Arc<InsideResults>>,
    pub outside: Option<Arc<OutsideResults>>,
}

/// The volts at each way's drivers at the study's voltage, by way and then
/// frequency.
fn volts_of(values: &StudyLoudspeaker, sum: &Sum) -> Vec<Vec<Complex>> {
    sum.shares
        .iter()
        .map(|share| share.transfer.iter().map(|t| t * values.voltage).collect())
        .collect()
}

fn way_curves(setup: &BoxSetup, sum: &Sum) -> Vec<WayCurve> {
    setup
        .ways
        .iter()
        .zip(&sum.shares)
        .map(|(way, share)| WayCurve {
            name: way.name.clone(),
            level: levels(&share.pressure[0]),
            phase: unwrapped_phase(&share.pressure[0]),
        })
        .collect()
}

fn levels(pressures: &[Complex]) -> Vec<f64> {
    pressures
        .iter()
        .map(|p| mitcad_acoustics::level(*p))
        .collect()
}

/// The response with the air and the walls.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InsideSound {
    /// Hz.
    pub frequencies: Vec<f64>,
    /// dB and degrees at the study's distance and voltage.
    pub level: Vec<f64>,
    pub phase: Vec<f64>,
    /// Box Response at the same frequencies, dB.
    pub box_level: Vec<f64>,
    pub ways: Vec<WayCurve>,
    pub impedance: Vec<ImpedanceCurve>,
    /// Each panel's speed, mm/s (root mean square over it and over time).
    pub panels: Vec<super::loudspeaker_outside::PanelCurve>,
    pub liveliest: Option<Liveliest>,
    /// By frequency and way: the volts at its drivers.
    #[serde(skip)]
    pub drives: Vec<Vec<Complex>>,
}

/// The radiation with the crossover.
pub struct OutsideSound {
    pub sound: Sound,
    pub ways: Vec<WayCurve>,
    pub impedance: Vec<ImpedanceCurve>,
    pub heard: Heard,
    /// By way and frequency: the volts at its drivers.
    pub volts: Vec<Vec<Complex>>,
    /// The ways together at the listener and every angle of the directivity.
    pub sum: Sum,
}

/// The air a cone pushes into the open at a speed along its look, m³/s.
fn outward(setup: &BoxSetup, index: usize) -> f64 {
    use mitcad_acoustics::Side;
    let (area, front, rear) = match setup.slots[index] {
        Slot::Driver(d) => {
            let own = &setup.model.drivers[d];
            (own.driver.sd, own.front, own.rear)
        }
        Slot::Radiator(r) => {
            let own = &setup.model.radiators[r];
            (own.radiator.sd, own.front, own.rear)
        }
    };
    let open = |side: Side| f64::from(u8::from(side == Side::Outside));
    area * (open(front) - open(rear))
}

/// The inside's response through the filters. A driver's measured curves take
/// the model's place as in Box Response.
pub fn inside_sound(
    values: &StudyLoudspeaker,
    setup: &BoxSetup,
    drivers: &[StudyDriver],
    inside: &InsideResults,
) -> Result<InsideSound, String> {
    let frequencies = &inside.frequencies;
    let model = &setup.model;
    let at_once = answer(values, drivers, setup, frequencies)?;
    let measured = Measured::new(setup, drivers, frequencies)?;
    let ways = inside
        .ways
        .iter()
        .zip(&setup.ways)
        .enumerate()
        .map(|(index, (own, way))| {
            let mut pressure = complex(&own.pressure);
            for (cone, slot) in setup.slots.iter().enumerate() {
                let Slot::Driver(d) = *slot else {
                    continue;
                };
                if !way.drivers.contains(&d) {
                    continue;
                }
                for (at, frequency) in frequencies.iter().enumerate() {
                    let Some(one) = measured.pressure(d, at) else {
                        continue;
                    };
                    let [re, im] = own.cones[cone][at];
                    let flow = Complex::new(re, im) * outward(setup, cone);
                    let volts = at_once.channels[index].terminals[d][at];
                    pressure[at] +=
                        one * volts / model.distance - model.pressure_of(flow, *frequency);
                }
            }
            let mut impedance = complex(&own.impedance);
            for (at, z) in impedance.iter_mut().enumerate() {
                *z = measured.impedance(index, at).unwrap_or(*z);
            }
            (impedance, vec![pressure])
        })
        .collect();
    let (_, sum) = through_filters(values, setup, frequencies, ways)?;
    let volts = volts_of(values, &sum);
    let drives: Vec<Vec<Complex>> = (0..frequencies.len())
        .map(|at| volts.iter().map(|own| own[at]).collect())
        .collect();
    let speeds: Vec<Vec<f64>> = drives
        .iter()
        .enumerate()
        .map(|(at, drive)| inside.panel_speeds(at, drive))
        .collect();
    Ok(InsideSound {
        level: levels(&sum.pressure[0]),
        phase: unwrapped_phase(&sum.pressure[0]),
        box_level: levels(&at_once.sum.pressure[0]),
        ways: way_curves(setup, &sum),
        impedance: impedance_curves(&sum),
        panels: if inside.walls_moved {
            inside
                .panels
                .iter()
                .enumerate()
                .map(|(panel, name)| super::loudspeaker_outside::PanelCurve {
                    name: name.clone(),
                    share: speeds.iter().map(|own| Some(own[panel] * 1e3)).collect(),
                })
                .collect()
        } else {
            Vec::new()
        },
        liveliest: inside
            .walls_moved
            .then(|| inside.liveliest(&drives))
            .flatten(),
        frequencies: frequencies.clone(),
        drives,
    })
}

/// How each way moves the cones and the ports at some frequencies, for 1 V
/// at its drivers: as the air and the walls were solved where they were, else
/// as Box Response has it. With it, each way's impedance.
fn way_motions(
    setup: &BoxSetup,
    drivers: &[StudyDriver],
    inside: Option<&InsideResults>,
    frequencies: &[f64],
) -> Result<Vec<(WayMotion, Vec<Complex>)>, String> {
    let response = setup
        .model
        .respond(frequencies)
        .map_err(|e| e.to_string())?;
    let measured = Measured::new(setup, drivers, frequencies)?;
    // The inside's place of each frequency, where it was solved.
    let places: Vec<Option<usize>> = frequencies
        .iter()
        .map(|f| {
            let inside = inside?;
            let at = inside.at(*f);
            ((inside.frequencies.get(at)? / f - 1.0).abs() < 1e-6).then_some(at)
        })
        .collect();
    let phasor = |[re, im]: [f64; 2]| Complex::new(re, im);
    Ok(setup
        .ways
        .iter()
        .zip(&response.channels)
        .enumerate()
        .map(|(index, (way, channel))| {
            let solved = inside.and_then(|inside| inside.ways.get(index));
            let cone = |cone: usize, at: usize| -> ConeMotion {
                if let Slot::Driver(d) = setup.slots[cone]
                    && way.drivers.contains(&d)
                    && let Some(one) = measured.pressure(d, at)
                {
                    return ConeMotion::Measured(one * channel.terminals[d][at]);
                }
                if let (Some(place), Some(own)) = (places[at], solved) {
                    let speed = phasor(own.cones[cone][place]);
                    return ConeMotion::Flow(speed * outward(setup, cone));
                }
                ConeMotion::Flow(match setup.slots[cone] {
                    Slot::Driver(d) => channel.driver_flow[d][at],
                    Slot::Radiator(r) => channel.radiator_flow[r][at],
                })
            };
            let port = |port: usize, at: usize| -> Complex {
                if let (Some(place), Some(own)) = (places[at], solved)
                    && let Some(speed) = own.mouths[port].get(place)
                {
                    // The mean over its mouth.
                    return phasor(*speed) * setup.mouths[port];
                }
                channel.port_flow[port][at]
            };
            let every = 0..frequencies.len();
            let motion = WayMotion {
                cones: (0..setup.slots.len())
                    .map(|c| every.clone().map(|at| cone(c, at)).collect())
                    .collect(),
                ports: (0..setup.model.ports.len())
                    .map(|p| every.clone().map(|at| port(p, at)).collect())
                    .collect(),
            };
            let impedance = every
                .map(|at| {
                    measured
                        .impedance(index, at)
                        .or_else(|| Some(phasor(*solved?.impedance.get(places[at]?)?)))
                        .unwrap_or(channel.impedance[at])
                })
                .collect();
            (motion, impedance)
        })
        .collect())
}

/// The sound around the box through the filters; None before a frequency is
/// solved.
pub fn outside_sound(
    values: &StudyLoudspeaker,
    setup: &BoxSetup,
    drivers: &[StudyDriver],
    inside: Option<&InsideResults>,
    outside: &OutsideResults,
) -> Result<Option<OutsideSound>, String> {
    let frequencies = outside.frequencies();
    if frequencies.is_empty() {
        return Ok(None);
    }
    let (motions, impedances): (Vec<_>, Vec<_>) =
        way_motions(setup, drivers, inside, &frequencies)?
            .into_iter()
            .unzip();
    let heard = outside.heard(&motions);
    let ways = impedances
        .into_iter()
        .zip(&heard.pressure)
        .map(|(impedance, pressure)| (impedance, pressure.clone()))
        .collect();
    let (_, sum) = through_filters(values, setup, &frequencies, ways)?;
    let volts = volts_of(values, &sum);
    let known = inside
        .and_then(|inside| inside.frequencies.last().copied())
        .unwrap_or(0.0);
    Ok(Some(OutsideSound {
        sound: outside.sound(&heard, &sum.pressure, &volts, known)?,
        ways: way_curves(setup, &sum),
        impedance: impedance_curves(&sum),
        heard,
        volts,
        sum,
    }))
}

/// Which response the crossover is worked out on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Basis {
    /// Box Response.
    #[default]
    Box,
    /// The radiation at the listener, where it is solved.
    Radiation,
}

/// The ways for the crossover: Box Response over the whole range, or the
/// radiation at the listener.
fn basis_input(
    values: &StudyLoudspeaker,
    setup: &BoxSetup,
    drivers: &[StudyDriver],
    solves: &Solves,
    basis: Basis,
    range: [f64; 2],
) -> Result<SumInput, String> {
    if basis == Basis::Box {
        let [from, to] = range;
        let frequencies = mitcad_acoustics::frequencies(from, to, 24);
        return Ok(answer(values, drivers, setup, &frequencies)?.input);
    }
    let outside = solves
        .outside
        .as_ref()
        .filter(|outside| !outside.solved.solved.is_empty())
        .ok_or("the sound around the box is not solved for the design as it is now")?;
    let frequencies = outside.frequencies();
    let (motions, impedances): (Vec<_>, Vec<_>) =
        way_motions(setup, drivers, solves.inside.as_deref(), &frequencies)?
            .into_iter()
            .unzip();
    let heard = outside.heard(&motions);
    let ways = impedances
        .into_iter()
        .zip(heard.pressure)
        .map(|(impedance, mut pressure)| {
            pressure.truncate(1);
            (impedance, pressure)
        })
        .collect();
    through_filters(values, setup, &frequencies, ways).map(|(input, _)| input)
}

/// What Fit to Target found.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FitOutcome {
    /// How far the level is from the target, dB: before, fitted and with the
    /// values that are sold, each as the root of the mean square.
    pub before: f64,
    pub fitted: f64,
    pub sold: f64,
    /// The largest difference with the values that are sold, dB.
    pub largest: f64,
    /// The level the target has in the middle of its range, dB.
    pub level: f64,
}

/// Fit to Target: the crossover with its filters' values fitted to the
/// study's target and its parts rounded to values that are sold.
pub fn fitted_crossover(
    values: &StudyLoudspeaker,
    setup: &BoxSetup,
    drivers: &[StudyDriver],
    solves: &Solves,
    basis: Basis,
) -> Result<(StudyLoudspeaker, FitOutcome), String> {
    let words = |e: mitcad_acoustics::AcousticsError| e.to_string();
    let range = [values.fit.from, values.fit.to];
    if values.ways.is_empty() {
        return Err("the crossover has no driver group: add one and its filters first".to_owned());
    }
    let mut tuned = Vec::new();
    for (index, (way, own)) in values.ways.iter().zip(&setup.ways).enumerate() {
        tuned.extend(way.tuned(index, &own.load)?);
    }
    if tuned.is_empty() {
        return Err("the crossover has no filter value to fit: add a filter, or let one be changed that is held".to_owned());
    }
    let input = basis_input(values, setup, drivers, solves, basis, range)?;
    let known = [
        input.frequencies.first().copied().unwrap_or(0.0),
        input.frequencies.last().copied().unwrap_or(0.0),
    ];
    // The first and last solved are within a step of the range's ends.
    let step = (1.0 / f64::from(values.radiation.per_octave.max(1))).exp2() * 1.01;
    if basis == Basis::Radiation && (known[0] > range[0] * step || known[1] < range[1] / step) {
        return Err(format!(
            "the sound around the box is solved from {:.0} to {:.0} Hz, not over the target's whole range: choose a narrower target, or solve the radiation over a wider range",
            known[0], known[1]
        ));
    }
    let problem = FitProblem {
        input,
        tuned,
        target: Target {
            level: values.fit.level,
            slope: values.fit.slope,
            curve: None,
        },
        from: range[0],
        to: range[1],
        weights: Vec::new(),
        least_impedance: values.fit.least_impedance,
    };
    let fitted = fit(&problem).map_err(words)?;
    let sold = round_parts(&problem, &fitted, values.fit.rounding()).map_err(words)?;
    let mut out = values.clone();
    for ((way, own), stages) in out.ways.iter_mut().zip(&setup.ways).zip(&sold.ways) {
        *way = way.with_stages(&own.load, stages)?;
    }
    Ok((
        out,
        FitOutcome {
            before: fitted.before,
            fitted: fitted.error,
            sold: sold.error,
            largest: sold.largest,
            level: sold.level,
        },
    ))
}

/// The passive parts of every way.
pub fn crossover_parts(
    values: &StudyLoudspeaker,
    setup: &BoxSetup,
) -> Result<Vec<CrossoverPart>, String> {
    let mut out = Vec::new();
    for (index, (way, own)) in values.ways.iter().zip(&setup.ways).enumerate() {
        out.extend(way.parts(index, &own.load)?);
    }
    Ok(out)
}

/// A part as the design's purchased items call it.
pub fn part_name(part: &CrossoverPart) -> String {
    let kind = match part.kind {
        "resistor" => "Resistor",
        "inductor" => "Inductor",
        _ => "Capacitor",
    };
    let digits = (2 - part.value.abs().max(1e-9).log10().floor() as i32).clamp(0, 6) as usize;
    let value = format!("{:.digits$}", part.value);
    let value = if value.contains('.') {
        value.trim_end_matches('0').trim_end_matches('.')
    } else {
        &value
    };
    format!("{kind} {value} {} (crossover)", part.unit)
}

/// The curves Save Response writes.
pub struct SavedCurves<'a> {
    pub frequencies: &'a [f64],
    pub level: &'a [f64],
    pub phase: &'a [f64],
    pub ways: &'a [WayCurve],
    pub impedance: &'a [ImpedanceCurve],
    /// The same at angles of the directivity.
    pub aside: Vec<AsideCurves>,
}

/// The level and the phase at an angle, of the whole and of each way.
#[derive(Debug, Clone, PartialEq)]
pub struct AsideCurves {
    /// "right-30", "up-10": what a file is named after.
    pub name: String,
    pub level: Vec<f64>,
    pub phase: Vec<f64>,
    pub ways: Vec<WayCurve>,
}

impl OutsideSound {
    /// The curves at an angle of the directivity: to the side (negative to
    /// the left) or, `vertical`, up.
    pub fn aside(
        &self,
        outside: &OutsideResults,
        vertical: bool,
        degrees: f64,
    ) -> Result<AsideCurves, String> {
        let side = match (vertical, degrees < 0.0) {
            (false, true) => "left",
            (false, false) => "right",
            (true, true) => "down",
            (true, false) => "up",
        };
        let size = degrees.abs();
        let point = outside.point_at(vertical, degrees).ok_or_else(|| {
            format!(
                "nothing is solved {size}° to the {side}: the angles are the steps of the directivity"
            )
        })?;
        let (level, phase) = outside.curve_at_angle(&self.sum.pressure[point]);
        let ways = self
            .ways
            .iter()
            .zip(&self.sum.shares)
            .map(|(way, share)| {
                let (level, phase) = outside.curve_at_angle(&share.pressure[point]);
                WayCurve {
                    name: way.name.clone(),
                    level,
                    phase,
                }
            })
            .collect();
        Ok(AsideCurves {
            name: format!("{side}-{size}"),
            level,
            phase,
            ways,
        })
    }
}

/// A file of Save Response: what is added to the name the user gives, and its
/// text.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedFile {
    pub suffix: String,
    pub text: String,
}

/// A name as a part of a file's: letters, digits and dashes.
fn in_file_name(name: &str) -> String {
    let plain: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    let mut parts: Vec<&str> = plain.split('-').filter(|part| !part.is_empty()).collect();
    if parts.is_empty() {
        parts.push("group");
    }
    parts.join("-")
}

/// Gives a file whose name another one before it has a number, so that none
/// is written over another: groups' names may differ in punctuation alone,
/// or in capitals, which some systems do not tell apart in file names, and
/// one may be called like an angle.
fn told_apart(files: &mut [SavedFile]) {
    let mut taken = HashSet::new();
    for file in files {
        let whole = file.suffix.clone();
        let (name, ending) = whole.rsplit_once('.').unwrap_or((whole.as_str(), ""));
        let mut count = 1;
        while !taken.insert(file.suffix.to_lowercase()) {
            count += 1;
            file.suffix = format!("{name}-{count}.{ending}");
        }
    }
}

/// The files of Save Response: the level with the phase of the whole and of
/// each way (`.frd`), what each amplifier sees (`.zma`) and the active
/// filters' values as text.
pub fn saved_files(
    values: &StudyLoudspeaker,
    setup: &BoxSetup,
    curves: &SavedCurves<'_>,
    title: &str,
) -> Result<Vec<SavedFile>, String> {
    let words = |e: mitcad_acoustics::AcousticsError| e.to_string();
    let curve = |values: &[f64], phases: &[f64]| Curve {
        frequencies: curves.frequencies.to_vec(),
        values: values.to_vec(),
        phases: phases.to_vec(),
    };
    // `at` is what an angle's files are named after; empty of the listener's.
    let whole_and_ways = |at: &str,
                          level: &[f64],
                          phase: &[f64],
                          ways: &[WayCurve]|
     -> Result<Vec<SavedFile>, mitcad_acoustics::AcousticsError> {
        let (ending, title) = if at.is_empty() {
            (String::new(), title.to_owned())
        } else {
            (format!("-{at}"), format!("{title}, {at} degrees"))
        };
        let mut files = vec![SavedFile {
            suffix: format!("{ending}.frd"),
            text: write_frd(&curve(level, phase), &title)?,
        }];
        if ways.len() > 1 {
            for way in ways {
                files.push(SavedFile {
                    suffix: format!("-{}{ending}.frd", in_file_name(&way.name)),
                    text: write_frd(
                        &curve(&way.level, &way.phase),
                        &format!("{title}, {}", way.name),
                    )?,
                });
            }
        }
        Ok(files)
    };
    let mut out = whole_and_ways("", curves.level, curves.phase, curves.ways).map_err(words)?;
    for own in &curves.aside {
        out.extend(whole_and_ways(&own.name, &own.level, &own.phase, &own.ways).map_err(words)?);
    }
    for (index, own) in curves.impedance.iter().enumerate() {
        out.push(SavedFile {
            suffix: if curves.impedance.len() > 1 {
                format!("-amplifier-{}.zma", index + 1)
            } else {
                ".zma".to_owned()
            },
            text: write_zma(&curve(&own.size, &own.phase), title).map_err(words)?,
        });
    }
    let active = active_text(values, setup, title)?;
    if let Some(text) = active {
        out.push(SavedFile {
            suffix: "-filters.txt".to_owned(),
            text,
        });
    }
    told_apart(&mut out);
    Ok(out)
}

/// The active filters as lines a person types into a processor; None without
/// one.
fn active_text(
    values: &StudyLoudspeaker,
    setup: &BoxSetup,
    title: &str,
) -> Result<Option<String>, String> {
    let mut out = format!("{title}\n");
    let mut any = false;
    for (way, own) in values.ways.iter().zip(&setup.ways) {
        let mut lines = Vec::new();
        for stage in way.stages(&own.load)? {
            if let Some(line) = active_line(&stage) {
                // A turned driver alone makes no active crossover.
                any |= !matches!(stage, Stage::Inverted);
                lines.push(format!("  {line}\n"));
            }
        }
        if !lines.is_empty() {
            out.push_str(&format!("\n{}\n", way.name));
            out.extend(lines);
        }
    }
    Ok(any.then_some(out))
}

fn active_line(stage: &Stage) -> Option<String> {
    Some(match stage {
        Stage::Series(_) | Stage::Shunt(_) => return None,
        Stage::Inverted => "Inverted".to_owned(),
        Stage::Gain(gain) => format!("Gain {gain:.2} dB"),
        Stage::Delay(delay) => format!("Delay {:.3} ms", delay * 1e3),
        Stage::LowPass {
            family,
            order,
            frequency,
        } => format!(
            "Low-pass {frequency:.1} Hz, {}, order {order}",
            family_name(*family)
        ),
        Stage::HighPass {
            family,
            order,
            frequency,
        } => format!(
            "High-pass {frequency:.1} Hz, {}, order {order}",
            family_name(*family)
        ),
        Stage::Equalizer(Band {
            shape,
            frequency,
            gain,
            quality,
        }) => {
            let shape = match shape {
                BandShape::Peak => "Peak",
                BandShape::LowShelf => "Low shelf",
                BandShape::HighShelf => "High shelf",
            };
            format!("{shape} {frequency:.1} Hz, {gain:.2} dB, Q {quality:.3}")
        }
    })
}

fn family_name(family: mitcad_acoustics::crossover::Family) -> &'static str {
    use mitcad_acoustics::crossover::Family;
    match family {
        Family::Butterworth => "Butterworth",
        Family::LinkwitzRiley => "Linkwitz-Riley",
        Family::Bessel => "Bessel",
    }
}

/// A study's result as it is kept: Box Response with what the solves give
/// while they are current.
pub struct Whole<'a> {
    pub response: &'a BoxResponse,
    pub inside: Option<InsideSound>,
    pub outside: Option<Sound>,
}

#[cfg(test)]
#[path = "loudspeaker_results_tests.rs"]
mod tests;
