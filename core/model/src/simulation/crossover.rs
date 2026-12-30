// SPDX-License-Identifier: MIT
//! A loudspeaker study's crossover (mitcad#7998): the drivers by way, each
//! way's filters as rows the user picks, and the target of Fit to Target.
//! Here: the rows and their checks, the stages the calculation takes of them
//! (`mitcad_acoustics::crossover`), which of their values a fit may change,
//! and the fitted values put back into the rows.
//!
//! Values are in the units a person buys parts by: Ω, mH, µF, Hz, dB, ms.

use mitcad_acoustics::crossover::{
    Band, BandShape, Family, Network, Part, PartKind, Place, Rounding, Row, Series, Stage, Tuned,
    Value, spare_resistors, wind_coils,
};
use serde::{Deserialize, Serialize};

use crate::features::OccurrencePath;

/// How far from its value a fit may move a part or a frequency: to a quarter
/// and to four times it.
const FIT_FACTOR: f64 = 4.0;
/// How far a fit may move a gain, dB.
const FIT_GAIN: f64 = 12.0;
/// The longest delay a fit tries, ms: a third of a metre of way.
const FIT_DELAY: f64 = 1.0;
/// The most rows of a way.
const MOST_FILTERS: usize = 30;

/// A family of filters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterFamily {
    Butterworth,
    #[default]
    LinkwitzRiley,
    Bessel,
}

impl FilterFamily {
    fn family(self) -> Family {
        match self {
            Self::Butterworth => Family::Butterworth,
            Self::LinkwitzRiley => Family::LinkwitzRiley,
            Self::Bessel => Family::Bessel,
        }
    }
}

/// The form of an equalizer band.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EqualizerShape {
    #[default]
    Peak,
    LowShelf,
    HighShelf,
}

/// A row of a way. The passive ones are made for `load` Ω, the drivers' own
/// impedance when it is left out.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum FilterKind {
    LowPass {
        #[serde(default)]
        family: FilterFamily,
        order: u32,
        frequency: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        load: Option<f64>,
    },
    HighPass {
        #[serde(default)]
        family: FilterFamily,
        order: u32,
        frequency: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        load: Option<f64>,
    },
    BandPass {
        #[serde(default)]
        family: FilterFamily,
        order: u32,
        from: f64,
        to: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        load: Option<f64>,
    },
    /// Two resistors that take `reduction` dB.
    Level {
        reduction: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        load: Option<f64>,
    },
    /// Against the voice coil's inductance, by the drivers' own values.
    ImpedanceCorrection {},
    /// Against the peak of the impedance at the drivers' resonance.
    ResonanceCorrection {},
    Notch {
        frequency: f64,
        depth: f64,
        quality: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        load: Option<f64>,
    },
    /// The drivers joined the other way round.
    Inverted {},
    ActiveLowPass {
        #[serde(default)]
        family: FilterFamily,
        order: u32,
        frequency: f64,
    },
    ActiveHighPass {
        #[serde(default)]
        family: FilterFamily,
        order: u32,
        frequency: f64,
    },
    /// dB.
    Gain { gain: f64 },
    /// ms.
    Delay { delay: f64 },
    Equalizer {
        #[serde(default)]
        shape: EqualizerShape,
        frequency: f64,
        gain: f64,
        quality: f64,
    },
}

/// A row of a way with what the user or a fit said of its values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudyFilter {
    pub kind: FilterKind,
    /// Its parts' values instead of those its kind gives, in the parts' own
    /// order (Ω, mH, µF); none: as its kind gives them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<f64>,
    /// Fit to Target leaves it as it is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub held: bool,
    /// Not in the way now.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
}

/// Drivers that hang on one filter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudyWay {
    pub name: String,
    /// Where the drivers are in the design.
    pub drivers: Vec<OccurrencePath>,
    /// Joined one after another instead of side by side.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub series: bool,
    /// From the amplifier to the drivers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<StudyFilter>,
    /// The amplifier it hangs on, from 1.
    #[serde(default = "first", skip_serializing_if = "is_first")]
    pub amplifier: u32,
    /// The diameter of the coils' wire, mm: their resistance follows from
    /// it.
    #[serde(default = "usual_wire")]
    pub wire: f64,
}

fn first() -> u32 {
    1
}

fn is_first(amplifier: &u32) -> bool {
    *amplifier == 1
}

fn usual_wire() -> f64 {
    1.0
}

/// The drivers of a way as its passive filters see them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WayLoad {
    /// Ω: the drivers' rated impedance, joined as they are.
    pub impedance: f64,
    /// Ω and H of the voice coils.
    pub resistance: f64,
    pub inductance: f64,
    /// The resonance of the drivers in the box or in free air, Hz, with its Q
    /// values.
    pub resonance: f64,
    pub qms: f64,
    pub qes: f64,
}

/// A part of the crossover, for the lists.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CrossoverPart {
    pub way: usize,
    pub filter: usize,
    /// Its place among the row's parts.
    pub part: usize,
    /// `resistor`, `inductor` or `capacitor`.
    pub kind: &'static str,
    /// Ω, mH or µF.
    pub value: f64,
    pub unit: &'static str,
    /// A coil's own resistance, Ω.
    pub resistance: f64,
}

/// A part's unit in the lists over its SI one.
fn unit(kind: PartKind) -> (&'static str, &'static str, f64) {
    match kind {
        PartKind::Resistor => ("resistor", "Ω", 1.0),
        PartKind::Inductor => ("inductor", "mH", 1e-3),
        PartKind::Capacitor => ("capacitor", "µF", 1e-6),
    }
}

/// The parts of a stage, in the order the calculation counts them.
fn parts_of(stage: &Stage) -> Vec<Part> {
    let mut parts = Vec::new();
    if let Stage::Series(network) | Stage::Shunt(network) = stage {
        network.parts(&mut |part| parts.push(*part));
    }
    parts
}

fn network_mut(stage: &mut Stage) -> Option<&mut Network> {
    match stage {
        Stage::Series(network) | Stage::Shunt(network) => Some(network),
        _ => None,
    }
}

impl StudyFilter {
    pub fn new(kind: FilterKind) -> Self {
        Self {
            kind,
            parts: Vec::new(),
            held: false,
            off: false,
        }
    }

    /// The row as the calculation takes it.
    fn row(&self, load: &WayLoad) -> Row {
        let own = |given: Option<f64>| given.unwrap_or(load.impedance);
        match self.kind {
            FilterKind::LowPass {
                family,
                order,
                frequency,
                load,
            } => Row::LowPass {
                family: family.family(),
                order: order as usize,
                frequency,
                load: own(load),
            },
            FilterKind::HighPass {
                family,
                order,
                frequency,
                load,
            } => Row::HighPass {
                family: family.family(),
                order: order as usize,
                frequency,
                load: own(load),
            },
            FilterKind::BandPass {
                family,
                order,
                from,
                to,
                load,
            } => Row::BandPass {
                family: family.family(),
                order: order as usize,
                from,
                to,
                load: own(load),
            },
            FilterKind::Level { reduction, load } => Row::Level {
                reduction,
                load: own(load),
            },
            FilterKind::ImpedanceCorrection {} => Row::ImpedanceCorrection {
                resistance: load.resistance,
                inductance: load.inductance,
            },
            FilterKind::ResonanceCorrection {} => Row::ResonanceCorrection {
                frequency: load.resonance,
                resistance: load.resistance,
                qms: load.qms,
                qes: load.qes,
            },
            FilterKind::Notch {
                frequency,
                depth,
                quality,
                load,
            } => Row::Notch {
                frequency,
                depth,
                quality,
                load: own(load),
            },
            FilterKind::Inverted {} => Row::Inverted,
            FilterKind::ActiveLowPass {
                family,
                order,
                frequency,
            } => Row::ActiveLowPass {
                family: family.family(),
                order: order as usize,
                frequency,
            },
            FilterKind::ActiveHighPass {
                family,
                order,
                frequency,
            } => Row::ActiveHighPass {
                family: family.family(),
                order: order as usize,
                frequency,
            },
            FilterKind::Gain { gain } => Row::Gain(gain),
            FilterKind::Delay { delay } => Row::Delay(delay * 1e-3),
            FilterKind::Equalizer {
                shape,
                frequency,
                gain,
                quality,
            } => Row::Equalizer(Band {
                shape: match shape {
                    EqualizerShape::Peak => BandShape::Peak,
                    EqualizerShape::LowShelf => BandShape::LowShelf,
                    EqualizerShape::HighShelf => BandShape::HighShelf,
                },
                frequency,
                gain,
                quality,
            }),
        }
    }

    /// Its stages for such drivers, its own values in the parts.
    fn stages(&self, load: &WayLoad) -> Result<Vec<Stage>, String> {
        if matches!(self.kind, FilterKind::ImpedanceCorrection {}) && load.inductance <= 0.0 {
            return Err(
                "an impedance correction needs the drivers' voice coil inductance (Le)".to_owned(),
            );
        }
        let mut stages = self.row(load).stages().map_err(|e| e.to_string())?;
        if !self.parts.is_empty() {
            let count: usize = stages.iter().map(|s| parts_of(s).len()).sum();
            if count != self.parts.len() {
                return Err(format!(
                    "a filter has {count} parts and {} values for them",
                    self.parts.len()
                ));
            }
            let mut values = self.parts.iter();
            for stage in &mut stages {
                if let Some(network) = network_mut(stage) {
                    network.parts_mut(&mut |part| {
                        if let Some(value) = values.next() {
                            part.value = value * unit(part.kind).2;
                        }
                    });
                }
            }
        }
        Ok(stages)
    }

    /// Whether it is made of parts that are bought.
    pub fn is_passive(&self) -> bool {
        matches!(
            self.kind,
            FilterKind::LowPass { .. }
                | FilterKind::HighPass { .. }
                | FilterKind::BandPass { .. }
                | FilterKind::Level { .. }
                | FilterKind::ImpedanceCorrection {}
                | FilterKind::ResonanceCorrection {}
                | FilterKind::Notch { .. }
        )
    }
}

impl StudyWay {
    /// Why the way cannot be kept, if it cannot.
    pub fn check(&self) -> Result<(), String> {
        let name = &self.name;
        if name.trim().is_empty() {
            return Err("a driver group of the crossover has no name".to_owned());
        }
        if self.drivers.is_empty() {
            return Err(format!("{name} has no driver"));
        }
        if self.filters.len() > MOST_FILTERS {
            return Err(format!("{name} has more than {MOST_FILTERS} filters"));
        }
        if !(1..=16).contains(&self.amplifier) {
            return Err(format!("the amplifier of {name} must be from 1 to 16"));
        }
        if !(0.1..=5.0).contains(&self.wire) {
            return Err(format!(
                "the coil wire of {name} must be from 0.1 to 5 mm thick"
            ));
        }
        // What is wrong with a row's numbers is found with drivers of round
        // values: their own do not change it.
        let load = WayLoad {
            impedance: 8.0,
            resistance: 6.0,
            inductance: 1e-3,
            resonance: 50.0,
            qms: 4.0,
            qes: 0.4,
        };
        for filter in &self.filters {
            if filter.parts.iter().any(|v| !(v.is_finite() && *v > 0.0)) {
                return Err(format!("{name}: a part's value must be positive"));
            }
            filter.stages(&load).map_err(|e| format!("{name}: {e}"))?;
        }
        Ok(())
    }

    /// The stages of each row, from the amplifier to the drivers; none of a
    /// row that is off.
    fn stages_by_row(&self, load: &WayLoad) -> Result<Vec<Vec<Stage>>, String> {
        self.filters
            .iter()
            .map(|filter| {
                if filter.off {
                    return Ok(Vec::new());
                }
                let mut stages = filter.stages(load)?;
                wind_coils(&mut stages, self.wire * 1e-3);
                // Own values are those of the parts as they are.
                if filter.parts.is_empty()
                    && matches!(filter.kind, FilterKind::ResonanceCorrection {})
                {
                    spare_resistors(&mut stages).map_err(|e| e.to_string())?;
                }
                Ok(stages)
            })
            .collect::<Result<_, String>>()
            .map_err(|e| format!("{}: {e}", self.name))
    }

    /// The way's stages, from the amplifier to the drivers.
    pub fn stages(&self, load: &WayLoad) -> Result<Vec<Stage>, String> {
        Ok(self.stages_by_row(load)?.concat())
    }

    /// The way's parts, `way` its place in the crossover.
    pub fn parts(&self, way: usize, load: &WayLoad) -> Result<Vec<CrossoverPart>, String> {
        let mut out = Vec::new();
        for (filter, stages) in self.stages_by_row(load)?.iter().enumerate() {
            for (part, own) in stages.iter().flat_map(parts_of).enumerate() {
                let (kind, unit, size) = unit(own.kind);
                out.push(CrossoverPart {
                    way,
                    filter,
                    part,
                    kind,
                    value: own.value / size,
                    unit,
                    resistance: own.resistance,
                });
            }
        }
        Ok(out)
    }

    /// The values a fit may change, with the limits it keeps them within.
    pub fn tuned(&self, way: usize, load: &WayLoad) -> Result<Vec<Tuned>, String> {
        let mut out = Vec::new();
        let mut stage = 0;
        for (filter, stages) in self.filters.iter().zip(self.stages_by_row(load)?) {
            for own in &stages {
                if !filter.held {
                    out.extend(values_of(own).into_iter().map(|(value, low, high)| Tuned {
                        place: Place { way, stage, value },
                        low,
                        high,
                    }));
                }
                stage += 1;
            }
        }
        Ok(out)
    }

    /// The way with the values of `fitted`, its stages after a fit.
    pub fn with_stages(&self, load: &WayLoad, fitted: &[Stage]) -> Result<Self, String> {
        let mut out = self.clone();
        let mut rest = fitted;
        for (filter, before) in out.filters.iter_mut().zip(self.stages_by_row(load)?) {
            if rest.len() < before.len() {
                return Err(format!("{}: the fit lost a filter", self.name));
            }
            let (own, after) = rest.split_at(before.len());
            rest = after;
            if filter.held || filter.off || own.is_empty() {
                continue;
            }
            if filter.is_passive() {
                filter.parts = own
                    .iter()
                    .flat_map(parts_of)
                    .map(|part| round_to(part.value / unit(part.kind).2, 5))
                    .collect();
                continue;
            }
            take_active(&mut filter.kind, &own[0]);
        }
        Ok(out)
    }
}

/// `value` with so many digits that count.
fn round_to(value: f64, digits: usize) -> f64 {
    let places = digits.saturating_sub(1);
    format!("{value:.places$e}").parse().unwrap_or(value)
}

/// The values of a stage a fit may change, with their limits.
fn values_of(stage: &Stage) -> Vec<(Value, f64, f64)> {
    let around = |v: f64| (v / FIT_FACTOR, v * FIT_FACTOR);
    match stage {
        Stage::Series(_) | Stage::Shunt(_) => parts_of(stage)
            .iter()
            .enumerate()
            .map(|(i, part)| {
                let (low, high) = around(part.value);
                (Value::Part(i), low, high)
            })
            .collect(),
        Stage::Inverted => Vec::new(),
        Stage::Gain(gain) => vec![(Value::Gain, gain - FIT_GAIN, gain + FIT_GAIN)],
        Stage::Delay(delay) => {
            let most = (FIT_DELAY * 1e-3).max(delay * 2.0);
            vec![(Value::Delay, 0.0, most)]
        }
        Stage::Equalizer(band) => {
            let (low, high) = around(band.frequency);
            let (least, most) = around(band.quality);
            vec![
                (Value::Frequency, low, high),
                (Value::Gain, band.gain - FIT_GAIN, band.gain + FIT_GAIN),
                (Value::Quality, least, most),
            ]
        }
        Stage::LowPass { frequency, .. } | Stage::HighPass { frequency, .. } => {
            let (low, high) = around(*frequency);
            vec![(Value::Frequency, low, high)]
        }
    }
}

/// Puts an active stage's values into its row.
fn take_active(kind: &mut FilterKind, stage: &Stage) {
    match (kind, stage) {
        (FilterKind::Gain { gain }, Stage::Gain(new)) => *gain = round_to(*new, 4),
        (FilterKind::Delay { delay }, Stage::Delay(new)) => *delay = round_to(new * 1e3, 4),
        (FilterKind::ActiveLowPass { frequency, .. }, Stage::LowPass { frequency: new, .. })
        | (FilterKind::ActiveHighPass { frequency, .. }, Stage::HighPass { frequency: new, .. }) => {
            *frequency = round_to(*new, 4)
        }
        (
            FilterKind::Equalizer {
                frequency,
                gain,
                quality,
                ..
            },
            Stage::Equalizer(band),
        ) => {
            *frequency = round_to(band.frequency, 4);
            *gain = round_to(band.gain, 4);
            *quality = round_to(band.quality, 4);
        }
        _ => {}
    }
}

/// The values parts are sold in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoldValues {
    E12,
    E24,
    /// As it is worked out: a coil wound to its value.
    Exact,
}

impl SoldValues {
    fn series(self) -> Option<Series> {
        match self {
            Self::E12 => Some(Series::E12),
            Self::E24 => Some(Series::E24),
            Self::Exact => None,
        }
    }
}

/// The target of Fit to Target.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StudyFit {
    /// The range fitted, Hz.
    pub from: f64,
    pub to: f64,
    /// dB for each octave upwards: 0 flat, negative falling.
    pub slope: f64,
    /// The level in the middle of the range, dB; none: as loud as the
    /// drivers can follow the target.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<f64>,
    /// The lowest impedance the amplifier may see, Ω; none: any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub least_impedance: Option<f64>,
    pub resistors: SoldValues,
    pub coils: SoldValues,
    pub capacitors: SoldValues,
}

impl Default for StudyFit {
    fn default() -> Self {
        Self {
            from: 200.0,
            to: 15_000.0,
            slope: 0.0,
            level: None,
            least_impedance: None,
            resistors: SoldValues::E24,
            coils: SoldValues::E12,
            capacitors: SoldValues::E12,
        }
    }
}

impl StudyFit {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// What is wrong with the values, in words.
    pub fn problem(&self) -> Option<String> {
        let whole = |v: f64| v.is_finite() && v > 0.0;
        if !(whole(self.from) && whole(self.to) && self.from < self.to) {
            return Some("the target's range must rise from a frequency above zero".to_owned());
        }
        if !(self.slope.is_finite() && self.slope.abs() <= 24.0) {
            return Some("the target may rise or fall by at most 24 dB in an octave".to_owned());
        }
        if self
            .level
            .is_some_and(|level| !(20.0..=160.0).contains(&level))
        {
            return Some("the target's level must be from 20 to 160 dB".to_owned());
        }
        if self.least_impedance.is_some_and(|z| !whole(z)) {
            return Some("the lowest impedance must be positive".to_owned());
        }
        None
    }

    pub fn rounding(&self) -> Rounding {
        Rounding {
            resistors: self.resistors.series(),
            inductors: self.coils.series(),
            capacitors: self.capacitors.series(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOAD: WayLoad = WayLoad {
        impedance: 8.0,
        resistance: 6.0,
        inductance: 0.5e-3,
        resonance: 50.0,
        qms: 4.0,
        qes: 0.4,
    };

    fn way(kinds: &[FilterKind]) -> StudyWay {
        StudyWay {
            name: "Woofer".to_owned(),
            drivers: vec![OccurrencePath::default()],
            series: false,
            filters: kinds.iter().map(|k| StudyFilter::new(*k)).collect(),
            amplifier: 1,
            wire: 1.0,
        }
    }

    fn second_order() -> FilterKind {
        FilterKind::LowPass {
            family: FilterFamily::Butterworth,
            order: 2,
            frequency: 2000.0,
            load: None,
        }
    }

    /// A second order Butterworth low-pass for 8 Ω at 2 kHz has the coil
    /// √2 R / ω and the capacitor 1 / (√2 R ω), shown in mH and µF; the
    /// values a user gives take their place, and a row that is off gives
    /// none.
    #[test]
    fn a_rows_parts_are_shown_and_changed_in_the_units_they_are_sold_by() {
        let mut way = way(&[second_order()]);
        let omega = std::f64::consts::TAU * 2000.0;
        let parts = way.parts(0, &LOAD).unwrap();
        let root = std::f64::consts::SQRT_2;
        let wanted = [
            ("inductor", root * 8.0 / omega * 1e3),
            ("capacitor", 1.0 / (root * 8.0 * omega) * 1e6),
        ];
        assert_eq!(parts.len(), 2);
        for (part, (kind, value)) in parts.iter().zip(wanted) {
            assert_eq!(part.kind, kind);
            assert!((part.value / value - 1.0).abs() < 1e-9, "{part:?}");
        }
        assert!(parts[0].resistance > 0.0);

        way.filters[0].parts = vec![0.82, 6.8];
        let parts = way.parts(0, &LOAD).unwrap();
        assert!((parts[1].value - 6.8).abs() < 1e-9);
        way.filters[0].parts = vec![0.82];
        assert!(way.check().unwrap_err().contains("2 parts and 1 values"));
        way.filters[0].parts.clear();
        way.filters[0].off = true;
        assert_eq!(way.parts(0, &LOAD).unwrap(), []);
    }

    /// The coil's wire is a part of a resonance correction's resistance,
    /// Re (1 + Qes / Qms); values a fit or the user gave are the parts' own,
    /// and nothing is taken off them.
    #[test]
    fn a_resonance_corrections_resistor_leaves_room_for_the_coils_wire() {
        let mut way = way(&[FilterKind::ResonanceCorrection {}]);
        let parts = way.parts(0, &LOAD).unwrap();
        assert_eq!(
            [parts[0].kind, parts[1].kind, parts[2].kind],
            ["resistor", "inductor", "capacitor"]
        );
        assert!(parts[1].resistance > 0.5);
        assert!((parts[0].value + parts[1].resistance - 6.0 * 1.1).abs() < 1e-9);
        way.filters[0].parts = vec![4.7, 8.2, 1000.0];
        let given = way.parts(0, &LOAD).unwrap();
        assert!((given[0].value - 4.7).abs() < 1e-12);
    }

    /// The fitted stages go back to the rows they came from, past a row that
    /// is held and one that is off; the held row's values are not offered.
    #[test]
    fn fitted_values_go_back_to_their_own_rows() {
        let mut way = way(&[
            FilterKind::Gain { gain: -2.0 },
            second_order(),
            FilterKind::Level {
                reduction: 3.0,
                load: None,
            },
            FilterKind::Delay { delay: 0.1 },
        ]);
        way.filters[1].off = true;
        way.filters[2].held = true;
        let tuned = way.tuned(0, &LOAD).unwrap();
        // The gain is stage 0, the level's two resistors 1 and 2, the delay 3.
        let places: Vec<(usize, Value)> = tuned
            .iter()
            .map(|t| (t.place.stage, t.place.value))
            .collect();
        assert_eq!(places, [(0, Value::Gain), (3, Value::Delay)]);

        let mut stages = way.stages(&LOAD).unwrap();
        stages[0] = Stage::Gain(-3.5);
        stages[3] = Stage::Delay(0.2e-3);
        let fitted = way.with_stages(&LOAD, &stages).unwrap();
        assert_eq!(fitted.filters[0].kind, FilterKind::Gain { gain: -3.5 });
        assert_eq!(fitted.filters[1], way.filters[1]);
        assert_eq!(fitted.filters[2], way.filters[2]);
        assert_eq!(fitted.filters[3].kind, FilterKind::Delay { delay: 0.2 });
    }

    #[test]
    fn a_filter_no_one_can_make_is_refused_in_words() {
        let third = FilterKind::HighPass {
            family: FilterFamily::LinkwitzRiley,
            order: 3,
            frequency: 2000.0,
            load: None,
        };
        let error = way(&[third]).check().unwrap_err();
        assert!(error.contains("second or the fourth order"), "{error}");
        let error = StudyWay {
            drivers: Vec::new(),
            ..way(&[])
        }
        .check()
        .unwrap_err();
        assert!(error.contains("has no driver"), "{error}");
    }
}
