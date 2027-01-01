// SPDX-License-Identifier: MIT
//! Loudspeaker studies (mitcad#7998): a box with its drivers, its response
//! at once, the air and the walls inside it, the sound around it and its
//! crossover. The calculations are `mitcad_acoustics`'s.
//!
//! Here: what the study is set up with ([`StudyLoudspeaker`]), its checks and
//! its keys. The drivers' values are not in the study but in the drivers'
//! components (`crate::driver_data`). The air is found from the bodies
//! ([`super::loudspeaker_air`]), the box's response is worked out in
//! [`super::loudspeaker_box`], and the crossover's rows are in
//! [`super::crossover`].

use mitcad_acoustics::{Air, Space};
use serde::{Deserialize, Serialize};

use super::crossover::{StudyFit, StudyWay};
use super::propeller::key_of;
use super::{SimulationStudy, StudyBody, StudyKind};
use crate::features::OccurrencePath;
use crate::topo::EdgeName;
use crate::transform::Transform;

/// The most frequencies to an octave.
pub const MOST_PER_OCTAVE: u32 = 48;
/// The highest frequency of a study, Hz.
pub const HIGHEST: f64 = 20_000.0;
/// The lowest one, Hz.
pub const LOWEST: f64 = 5.0;

/// The frequencies from `from` to `to`, Hz, `per_octave` to an octave (a
/// divisor of [`MOST_PER_OCTAVE`]): places of one grid through 20 Hz, so that
/// a coarser list is among a finer one and a wider range has the ones of a
/// narrower.
pub fn grid(from: f64, to: f64, per_octave: u32) -> Vec<f64> {
    let most = f64::from(MOST_PER_OCTAVE);
    let place = |f: f64| most * (f / 20.0).log2();
    let (first, last) = (
        (place(from) - 1e-6).ceil() as i64,
        (place(to) + 1e-6).floor() as i64,
    );
    let step = i64::from(MOST_PER_OCTAVE / per_octave.clamp(1, MOST_PER_OCTAVE));
    // From a place every coarser grid has too.
    let first = first + (step - first.rem_euclid(step)) % step;
    (first..=last)
        .step_by(step as usize)
        .map(|k| 20.0 * (k as f64 / most).exp2())
        .collect()
}

/// The rim of an opening: a closed chain of a body's edges.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rim {
    pub body: StudyBody,
    pub edges: Vec<EdgeName>,
}

impl Rim {
    fn check(&self, what: &str) -> Result<(), String> {
        if self.edges.is_empty() {
            return Err(format!("{what} names no edge"));
        }
        Ok(())
    }
}

/// A port of the box: its outer mouth, which the study closes, and what the
/// user says of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudyPort {
    pub name: String,
    /// The rim of the mouth that opens to the outside, or into the other
    /// chamber.
    pub mouth: Rim,
    /// The rim of its inner end; none: found by following the port straight
    /// in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inner: Option<Rim>,
    /// Its length along its middle, mm, instead of the one found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<f64>,
    /// The design's parameter that is the port's length: Tune To puts the
    /// length into it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameter: Option<String>,
}

/// What damps the air: a body of it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum DampingMaterial {
    /// Loose polyester or natural wool.
    #[default]
    Wool,
    /// Open-celled foam.
    Foam,
    Felt,
    /// Another one by its flow resistivity, N·s/m⁴.
    Other {
        flow_resistivity: f64,
    },
}

impl DampingMaterial {
    /// N·s/m⁴.
    pub fn flow_resistivity(self) -> f64 {
        use mitcad_acoustics::usual;
        match self {
            Self::Wool => usual::WOOL,
            Self::Foam => usual::FOAM,
            Self::Felt => usual::FELT,
            Self::Other { flow_resistivity } => flow_resistivity,
        }
    }
}

/// A body of the study that is damping material: the sound goes through it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudyDamping {
    pub body: StudyBody,
    #[serde(default)]
    pub material: DampingMaterial,
}

/// The losses of the box, as Q values at its own resonance (the smaller,
/// the more is lost); 0: no such loss.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BoxLosses {
    /// By absorption in the walls and the air.
    pub absorption: f64,
    /// By leaks.
    pub leak: f64,
    /// By friction in the ports.
    pub port: f64,
}

impl Default for BoxLosses {
    /// The usual ones of a well-built box without filling.
    fn default() -> Self {
        let usual = mitcad_acoustics::ChamberLosses::USUAL;
        Self {
            absorption: usual.absorption.unwrap_or(0.0),
            leak: usual.leak.unwrap_or(0.0),
            port: mitcad_acoustics::USUAL_PORT_Q,
        }
    }
}

/// Where the loudspeaker plays.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Surroundings {
    /// In the open, away from every wall.
    #[default]
    Open,
    /// Standing on a large floor.
    Floor,
    /// Its back against a large wall.
    Wall,
    /// On a floor and against a wall.
    FloorAndWall,
}

/// How the box is held while its walls move.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Standing {
    /// On four feet at the corners of its bottom.
    #[default]
    Feet,
    /// Its whole bottom on a floor.
    Floor,
    /// Hung softly: nothing holds it.
    Free,
}

/// The air and the walls inside the box, solved by finite elements.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AirAndWalls {
    /// Whether Solve works them out.
    pub solve: bool,
    /// Whether the walls move, or are as if of stone.
    pub walls_move: bool,
    /// Up to this frequency, Hz.
    pub highest: f64,
    pub standing: Standing,
    /// The way up, in the design's coordinates.
    pub up: [f64; 3],
}

impl Default for AirAndWalls {
    fn default() -> Self {
        Self {
            solve: true,
            walls_move: true,
            highest: 1000.0,
            standing: Standing::default(),
            up: [0.0, 0.0, 1.0],
        }
    }
}

/// How the radiation's elements are solved.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RadiationMethod {
    /// By the free memory.
    #[default]
    Auto,
    /// The matrix in memory.
    Direct,
    /// Its products worked out as they are needed.
    Iterative,
}

/// The sound around the box, solved by boundary elements.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StudyRadiation {
    pub solve: bool,
    /// From and to these frequencies, Hz.
    pub lowest: f64,
    pub highest: f64,
    /// Frequencies to an octave.
    pub per_octave: u32,
    /// Degrees between the directions of the directivity.
    pub angle_step: f64,
    /// The distance the directivity is given at, mm.
    pub distance: f64,
    pub method: RadiationMethod,
}

impl Default for StudyRadiation {
    fn default() -> Self {
        Self {
            solve: true,
            lowest: 50.0,
            highest: 5000.0,
            per_octave: 6,
            angle_step: 10.0,
            distance: 2000.0,
            method: RadiationMethod::default(),
        }
    }
}

/// What a loudspeaker study is set up with, besides its bodies.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StudyLoudspeaker {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ports: Vec<StudyPort>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub damping: Vec<StudyDamping>,
    /// The drivers by the filter they hang on; none: all of them side by
    /// side on one amplifier.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ways: Vec<StudyWay>,
    pub losses: BoxLosses,
    /// The amplifier's voltage, V (rms).
    pub voltage: f64,
    /// Where the level is given, mm.
    pub distance: f64,
    /// Whether Box Response is of a loudspeaker in a large wall, as data
    /// sheets give it, or in the open.
    pub in_wall: bool,
    pub surroundings: Surroundings,
    /// The air's temperature, °C.
    pub temperature: f64,
    /// The way to the listener, in the design's coordinates; none: where
    /// the first driver looks that looks to a side, else the way out of the
    /// first such port
    /// ([`listening`](super::loudspeaker_outside::listening)).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub listening: Option<[f64; 3]>,
    pub air_and_walls: AirAndWalls,
    pub radiation: StudyRadiation,
    /// The target of Fit to Target.
    #[serde(skip_serializing_if = "StudyFit::is_default")]
    pub fit: StudyFit,
    /// The crossover's parts the study put among the design's purchased
    /// items, by their names there: the next time they are changed instead of
    /// put beside.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub listed_parts: Vec<String>,
}

impl Default for StudyLoudspeaker {
    fn default() -> Self {
        Self {
            ports: Vec::new(),
            damping: Vec::new(),
            ways: Vec::new(),
            losses: BoxLosses::default(),
            voltage: 2.83,
            distance: 1000.0,
            in_wall: true,
            surroundings: Surroundings::default(),
            temperature: 20.0,
            listening: None,
            air_and_walls: AirAndWalls::default(),
            radiation: StudyRadiation::default(),
            fit: StudyFit::default(),
            listed_parts: Vec::new(),
        }
    }
}

/// Whether a direction can be used.
fn is_direction(v: &[f64; 3]) -> bool {
    v.iter().all(|c| c.is_finite()) && v.iter().map(|c| c * c).sum::<f64>() > 1e-24
}

impl StudyLoudspeaker {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Why a study cannot keep the values, if it cannot.
    pub fn check(&self, study: &SimulationStudy) -> Result<(), String> {
        let name = &study.name;
        if study.kind != StudyKind::Loudspeaker {
            return if self.is_default() {
                Ok(())
            } else {
                Err(format!(
                    "{name}: only a loudspeaker study takes ports, damping material and a crossover"
                ))
            };
        }
        self.problem_of_values()
            .map_or(Ok(()), |why| Err(format!("{name}: {why}")))
    }

    /// What is wrong with the values themselves, in words.
    fn problem_of_values(&self) -> Option<String> {
        let positive = |v: f64| v.is_finite() && v > 0.0;
        for (i, port) in self.ports.iter().enumerate() {
            if port.name.trim().is_empty() {
                return Some("a port has no name".to_owned());
            }
            if self.ports[..i].iter().any(|p| p.name == port.name) {
                return Some(format!("two ports are named {}", port.name));
            }
            let rims = [Some(&port.mouth), port.inner.as_ref()];
            for rim in rims.into_iter().flatten() {
                if let Err(why) = rim.check(&port.name) {
                    return Some(why);
                }
            }
            if port.length.is_some_and(|length| !positive(length)) {
                return Some(format!("the length of {} must be positive", port.name));
            }
        }
        for (i, damping) in self.damping.iter().enumerate() {
            if self.damping[..i].iter().any(|d| d.body == damping.body) {
                return Some("a body has two damping materials".to_owned());
            }
            let resistivity = damping.material.flow_resistivity();
            if !(positive(resistivity) && resistivity <= 1e7) {
                return Some(
                    "the flow resistivity of a damping material must be positive and at most 10 000 000 N·s/m⁴"
                        .to_owned(),
                );
            }
        }
        for (i, way) in self.ways.iter().enumerate() {
            if self.ways[..i].iter().any(|w| w.name == way.name) {
                return Some(format!("two driver groups are named {}", way.name));
            }
            if let Err(why) = way.check() {
                return Some(why);
            }
            for driver in &way.drivers {
                let twice = way.drivers.iter().filter(|d| *d == driver).count() > 1
                    || self.ways[..i].iter().any(|w| w.drivers.contains(driver));
                if twice {
                    return Some("a driver is in the crossover twice".to_owned());
                }
            }
        }
        let losses = [self.losses.absorption, self.losses.leak, self.losses.port];
        if losses.iter().any(|q| !(q.is_finite() && *q >= 0.0)) {
            return Some("a loss must be zero or more".to_owned());
        }
        if !(positive(self.voltage) && self.voltage <= 1000.0) {
            return Some("the voltage must be positive and at most 1000 V".to_owned());
        }
        if !(positive(self.distance) && self.distance <= 1e6) {
            return Some(
                "the distance of the level must be positive and at most 1000 m".to_owned(),
            );
        }
        if !(-50.0..=80.0).contains(&self.temperature) {
            return Some("the air's temperature must be from -50 to 80 °C".to_owned());
        }
        if self.listening.is_some_and(|v| !is_direction(&v))
            || !is_direction(&self.air_and_walls.up)
        {
            return Some("a direction must be finite and not zero".to_owned());
        }
        let walls = &self.air_and_walls;
        if !(50.0..=5000.0).contains(&walls.highest) {
            return Some(
                "the air and the walls are solved up to a frequency from 50 to 5000 Hz".to_owned(),
            );
        }
        let radiation = &self.radiation;
        if !(radiation.lowest.is_finite()
            && radiation.highest.is_finite()
            && radiation.lowest >= LOWEST
            && radiation.highest > radiation.lowest
            && radiation.highest <= HIGHEST)
        {
            return Some(format!(
                "the radiation goes from {LOWEST} Hz or more up to {HIGHEST} Hz or less"
            ));
        }
        // The grid of the inside has these among it, so that the walls'
        // movement is known at each.
        if radiation.per_octave == 0 || !MOST_PER_OCTAVE.is_multiple_of(radiation.per_octave) {
            return Some(format!(
                "an octave has 1, 2, 3, 4, 6, 8, 12, 16, 24 or {MOST_PER_OCTAVE} frequencies"
            ));
        }
        if !(2.0..=45.0).contains(&radiation.angle_step) {
            return Some("the step of the directivity must be from 2 to 45 degrees".to_owned());
        }
        if !(positive(radiation.distance) && radiation.distance <= 1e6) {
            return Some(
                "the distance of the directivity must be positive and at most 1000 m".to_owned(),
            );
        }
        self.fit.problem()
    }

    /// The air it plays in.
    pub fn air(&self) -> Air {
        Air::at(self.temperature)
    }

    /// The space Box Response radiates into.
    pub fn space(&self) -> Space {
        if self.in_wall {
            Space::Half
        } else {
            Space::Full
        }
    }

    /// The way of a driver, by its place in `ways`.
    pub fn way_of(&self, driver: &OccurrencePath) -> Option<usize> {
        self.ways.iter().position(|w| w.drivers.contains(driver))
    }

    /// The damping material of a body.
    pub fn damping_of(&self, body: &StudyBody) -> Option<DampingMaterial> {
        self.damping
            .iter()
            .find(|d| d.body == *body)
            .map(|d| d.material)
    }

    /// The values the air inside the box follows from: everything else of
    /// the study leaves it as it is.
    fn of_the_air(&self) -> impl Serialize + '_ {
        #[derive(Serialize)]
        struct OfTheAir<'a> {
            ports: Vec<(&'a Rim, Option<&'a Rim>)>,
            damping: Vec<&'a StudyBody>,
        }
        OfTheAir {
            ports: self
                .ports
                .iter()
                .map(|p| (&p.mouth, p.inner.as_ref()))
                .collect(),
            damping: self.damping.iter().map(|d| &d.body).collect(),
        }
    }
}

/// The key of the air found in a study's bodies: its ports and damping
/// bodies, the drivers' cones and which body is whose (`parts`), and the
/// bodies' shapes and places.
pub fn air_key(
    values: &StudyLoudspeaker,
    parts: &impl Serialize,
    bodies: &[(u128, Transform)],
) -> String {
    key_of("loudspeaker-air-v1", &(values.of_the_air(), parts), bodies)
}

/// The key of a study's Box Response as it is kept and compared: everything
/// but what only a longer solve follows.
pub fn box_key(
    values: &StudyLoudspeaker,
    parts: &impl Serialize,
    bodies: &[(u128, Transform)],
) -> String {
    let own = StudyLoudspeaker {
        air_and_walls: AirAndWalls::default(),
        radiation: StudyRadiation::default(),
        surroundings: Surroundings::default(),
        fit: StudyFit::default(),
        listed_parts: Vec::new(),
        ..values.clone()
    };
    key_of("loudspeaker-box-v1", &(own, parts), bodies)
}

/// What of the study the air and the walls inside follow from: not the
/// filters nor the amplifier's voltage, which change them at once.
#[derive(Serialize)]
struct OfTheInside<'a> {
    air: String,
    ways: Vec<(&'a [OccurrencePath], bool)>,
    damping: Vec<f64>,
    losses: BoxLosses,
    in_wall: bool,
    distance: f64,
    temperature: f64,
    solved: AirAndWalls,
}

/// The key of the air and the walls inside. `parts` are the drivers' whole
/// data and the walls' materials.
pub fn inside_key(
    values: &StudyLoudspeaker,
    air: &str,
    parts: &impl Serialize,
    bodies: &[(u128, Transform)],
) -> String {
    let own = OfTheInside {
        air: air.to_owned(),
        ways: values
            .ways
            .iter()
            .map(|way| (way.drivers.as_slice(), way.series))
            .collect(),
        damping: values
            .damping
            .iter()
            .map(|d| d.material.flow_resistivity())
            .collect(),
        // The solved air has no leak.
        losses: BoxLosses {
            leak: 0.0,
            ..values.losses
        },
        in_wall: values.in_wall,
        distance: values.distance,
        temperature: values.temperature,
        solved: AirAndWalls {
            solve: true,
            ..values.air_and_walls
        },
    };
    key_of("loudspeaker-inside-v2", &(own, parts), bodies)
}

/// The key of the sound around the box: its outside, its surroundings and
/// the settings but for how high and how finely the frequencies go, so that
/// a wider range goes on from what is solved. `inside` is the key of the
/// walls' movement, when it is among the sources.
pub fn outside_key(
    values: &StudyLoudspeaker,
    air: &str,
    inside: Option<&str>,
    bodies: &[(u128, Transform)],
) -> String {
    let radiation = &values.radiation;
    let own = (
        air,
        inside,
        values.surroundings,
        values.temperature,
        values.listening,
        values.air_and_walls.up,
        (radiation.angle_step, radiation.distance, radiation.method),
    );
    key_of("loudspeaker-outside-v1", &own, bodies)
}
