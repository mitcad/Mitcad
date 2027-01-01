// SPDX-License-Identifier: MIT
//! The aircraft's whole result: stall, flight by speed, balance, stability,
//! the curves by angle of attack, the strips, and in words what the method
//! does not cover. Angles are in degrees here, the rest in SI units, along
//! the aircraft's axes (x aft, y right, z up).

use mitcad_vec3::Vec3;
use serde::{Deserialize, Serialize};

use crate::aircraft::{
    HighestLift, LOWEST_REYNOLDS, Mass, Model, Reference, State, TRUSTED_REYNOLDS,
};
use crate::control::{Control, Stage};
use crate::error::AeroError;
use crate::lattice::Motion;
use crate::surface::{ControlSurface, Role, Strip, Surface};

/// The limits of the method, said with every result.
pub const LIMITS: [&str; 8] = [
    "An estimate for fixed-wing models in air up to the first stall, below 0.3 times the speed of sound, with rigid wings.",
    "Whole aircraft were not compared with measurements; the balance of wing and tail follows the textbook formula.",
    "Against measured airfoils at model sizes the wing sections' drag was about 10 % off and their highest lift about 0.1 too high. So the real stall speed can be higher than told here, by about 5 % with sections of 4 to 6 % camber and 10 to 15 % with little or none: fly faster than that. Against large measured wings the highest lift came out 7 to 23 % too high, the most with sections over 18 % thick.",
    "The lift of thin symmetric sections at small angles, as in a tail, is less sure at model sizes, and the neutral point with it. The results tell when the trained section model and the estimate put it more than 3 % of the mean chord apart; the advice on the center of gravity then takes the forward one.",
    "Below a Reynolds number of 60,000 the drag and the stall are uncertain.",
    "The control surfaces count as sealed at the hinge. An open gap of 1 % of the chord leaves about 76 % of their effect, so they then need about 30 % more deflection than told. Tape over the gap closes it.",
    "The fuselage counts as smooth, and as laminar below a Reynolds number of 500,000 unless Rough Surface is on: wing joints, hatches and a rough skin can make its friction up to 2.5 times as large.",
    "Left out: the propeller's stream, the ground, landing gear and wires (give them as extra drag area), the flow where wing and fuselage meet, flutter.",
];
/// What is said when a section's data do not reach a strip's Reynolds
/// number.
pub(crate) const UNTRUSTED: &str =
    "At some sections the Reynolds number is outside the range of the section data.";
/// The stability margins between which a model usually flies well, as
/// shares of the mean chord.
pub const USUAL_MARGIN: (f64, f64) = (0.05, 0.15);
/// The speeds of the flight table.
const SPEEDS: usize = 16;
/// The fastest one over the stall speed.
const FASTEST: f64 = 2.5;
/// The angle the stability is read over (radians).
const BESIDE: f64 = 0.5 * std::f64::consts::PI / 180.0;
/// The turning rate the damping is read over, by span or chord.
const TURNING: f64 = 0.01;

/// A row of the curves by angle of attack, the control surfaces at rest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AngleRow {
    pub angle: f64,
    pub lift: f64,
    pub induced_drag: f64,
    pub profile_drag: f64,
    /// The fuselage's and the extra drag.
    pub body_drag: f64,
    pub drag: f64,
    /// About the center of gravity, nose up positive.
    pub moment: f64,
    pub lift_to_drag: f64,
}

/// A balanced flight at a speed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SpeedRow {
    pub speed: f64,
    pub angle: f64,
    /// Degrees, trailing edge down positive.
    pub elevator: f64,
    /// N: level flight needs this thrust.
    pub drag: f64,
    pub lift_to_drag: f64,
    /// Without thrust (m/s).
    pub sink_rate: f64,
    /// Degrees below the horizon.
    pub glide_angle: f64,
    /// The most any strip uses of its highest lift.
    pub used: f64,
}

/// The slowest flight.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stall {
    pub speed: f64,
    /// The highest lift coefficient of the balanced aircraft.
    pub lift: f64,
    pub angle: f64,
    /// Where the wing stalls first, in words.
    pub first: String,
    /// The elevator's largest deflection ends it before the wing stalls.
    pub elevator_ends: bool,
}

/// Coefficients per radian (of angle, or of turning rate by `span / 2V` or
/// `chord / 2V`); roll positive with the right wing down, yaw with the nose
/// to the right, pitch nose up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Derivatives {
    pub lift_angle: f64,
    pub moment_angle: f64,
    pub lift_pitching: f64,
    pub moment_pitching: f64,
    pub side_sideslip: f64,
    pub roll_sideslip: f64,
    pub yaw_sideslip: f64,
    pub roll_rolling: f64,
    pub yaw_rolling: f64,
    pub roll_yawing: f64,
    pub yaw_yawing: f64,
}

/// What a control surface does for each degree.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ControlEffect {
    pub name: String,
    pub lift: f64,
    pub side: f64,
    pub roll: f64,
    pub pitch: f64,
    pub yaw: f64,
}

/// A strip's state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StripRow {
    /// N/m across the span.
    pub lift_per_span: f64,
    pub lift: f64,
    pub drag: f64,
    pub moment: f64,
    /// The section's effective angle of attack.
    pub angle: f64,
    pub reynolds: f64,
    /// The part of the highest lift in use (1 at stall).
    pub used: f64,
    /// Whether the section data are trusted at the strip's Reynolds number.
    pub trusted: bool,
    /// Its whole force (N) and its moment about the middle of its
    /// quarter-chord line (N·m), along the aircraft's axes.
    pub force: Vec3,
    pub turning: Vec3,
}

/// The strips in a state of the aircraft.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StripStates {
    pub speed: f64,
    pub angle: f64,
    pub rows: Vec<StripRow>,
}

/// The aircraft's result.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AeroResults {
    pub reference: Reference,
    pub mass: Option<Mass>,
    /// kg/m³.
    pub density: f64,
    /// The speed of the curves by angle, the stability and the strips.
    pub speed: f64,
    pub stall: Option<Stall>,
    /// The flight with the highest lift-to-drag ratio.
    pub best_glide: Option<SpeedRow>,
    /// The flight at [`AeroResults::speed`].
    pub level: Option<SpeedRow>,
    /// The x of the neutral point and of the center of gravity (m).
    pub neutral_point: Option<f64>,
    /// How far the neutral point lies behind the center of gravity, by the
    /// mean chord.
    pub stability_margin: Option<f64>,
    /// What the fuselage takes from the margin.
    pub fuselage_margin: f64,
    /// The x of the fuselage's nose and tail (m).
    #[serde(default)]
    pub fuselage_ends: Option<[f64; 2]>,
    /// The x between which the center of gravity gives the usual margin,
    /// from the front one to the rear one.
    pub usual_center: Option<[f64; 2]>,
    pub angles: Vec<AngleRow>,
    pub speeds: Vec<SpeedRow>,
    pub derivatives: Derivatives,
    pub control_effects: Vec<ControlEffect>,
    /// The strips in flight, and when the wing stalls.
    pub in_flight: StripStates,
    pub at_stall: Option<StripStates>,
    /// What the test flight takes (mitcad#6077): the surfaces, controls and
    /// strips, and the velocity at each strip by a vortex of 1 m²/s on each
    /// strip, row by row.
    pub surfaces: Vec<Surface>,
    pub controls: Vec<ControlSurface>,
    pub strips: Vec<Strip>,
    pub influence: Vec<Vec3>,
    pub limits: Vec<String>,
    pub warnings: Vec<String>,
}

/// Where along the wing a strip is, in words.
fn where_on(surface: &Surface, place: f64) -> String {
    // A wing given from tip to tip counts from its middle.
    let out = if surface.mirrored {
        place
    } else {
        (2.0 * place - 1.0).abs()
    };
    let name = &surface.name;
    if out < 0.35 {
        format!("{name} stalls first near the middle")
    } else if out < 0.7 {
        format!("{name} stalls first halfway to the tips")
    } else {
        format!("{name} stalls first near the tips")
    }
}

impl Model {
    pub(crate) fn angle_row(&self, state: &State) -> AngleRow {
        let area = self.pressure(state.speed()) * self.reference.area;
        AngleRow {
            angle: state.alpha().to_degrees(),
            lift: state.lift / area,
            induced_drag: state.induced_drag / area,
            profile_drag: state.profile_drag / area,
            body_drag: state.body_drag / area,
            drag: state.drag / area,
            moment: state.pitching() / (area * self.reference.chord),
            lift_to_drag: state.lift / state.drag,
        }
    }

    fn speed_row(&self, state: &State) -> SpeedRow {
        let glide = (state.drag / state.lift).atan();
        SpeedRow {
            speed: state.speed(),
            angle: state.alpha().to_degrees(),
            elevator: self.elevator_of(state).to_degrees(),
            drag: state.drag,
            lift_to_drag: state.lift / state.drag,
            // Along the glide the lift carries only the weight's part
            // across it, so it is flown a little slower.
            sink_rate: state.speed() * glide.cos().sqrt() * glide.sin(),
            glide_angle: glide.to_degrees(),
            used: state.strips.iter().map(|s| s.used).fold(0.0, f64::max),
        }
    }

    pub(crate) fn strip_rows(&self, state: &State) -> StripStates {
        let rows = state
            .strips
            .iter()
            .zip(&state.lift_per_span)
            .zip(self.lattice.strips())
            .zip(&state.strip_loads)
            .map(|(((s, lift), strip), &[force, turning])| StripRow {
                lift_per_span: *lift,
                lift: s.lift,
                drag: s.reading.cd,
                moment: s.reading.cm,
                angle: s.alpha.to_degrees(),
                reynolds: s.reynolds,
                used: s.used,
                trusted: strip
                    .sections
                    .iter()
                    .all(|&k| self.aircraft.sections[k].trusts(s.reynolds)),
                force,
                turning,
            })
            .collect();
        StripStates {
            speed: state.speed(),
            angle: state.alpha().to_degrees(),
            rows,
        }
    }

    fn stall_words(&self, highest: &HighestLift) -> String {
        let first = self
            .lattice
            .strips()
            .iter()
            .zip(&highest.state.strips)
            .filter(|(strip, _)| self.aircraft.surfaces[strip.surface].role == Role::Wing)
            .max_by(|a, b| a.1.used.total_cmp(&b.1.used));
        first.map_or(String::new(), |(strip, _)| {
            where_on(&self.aircraft.surfaces[strip.surface], strip.place)
        })
    }

    /// The curves by angle of attack, the control surfaces at rest: from a
    /// little negative lift until the lift has fallen twice.
    pub fn angles(&self, speed: f64, control: &Control) -> Result<Vec<AngleRow>, AeroError> {
        let step = 1.0_f64.to_radians();
        let neutral = self.neutral();
        let zero = self.straight(speed, 0.0, &neutral, None, control)?;
        let mut rows = vec![self.angle_row(&zero)];
        let mut state = zero.clone();
        for k in 1..=10 {
            match self.straight(
                speed,
                -step * f64::from(k),
                &neutral,
                Some(&state.turn),
                control,
            ) {
                Ok(found) => state = found,
                Err(AeroError::NotSettled) => break,
                Err(e) => return Err(e),
            }
            let row = self.angle_row(&state);
            let done = row.lift < -0.2 || state.strips.iter().any(|s| s.used > 1.0);
            rows.insert(0, row);
            if done {
                break;
            }
        }
        state = zero;
        let (mut most, mut falls) = (rows.last().map_or(0.0, |r| r.lift), 0);
        for k in 1..=45 {
            control.report(Stage::Angles, f64::from(k) / 25.0);
            match self.straight(
                speed,
                step * f64::from(k),
                &neutral,
                Some(&state.turn),
                control,
            ) {
                Ok(found) => state = found,
                Err(AeroError::NotSettled) => break,
                Err(e) => return Err(e),
            }
            let row = self.angle_row(&state);
            rows.push(row);
            if row.lift > most {
                (most, falls) = (row.lift, 0);
            } else {
                falls += 1;
                if falls == 2 {
                    break;
                }
            }
        }
        Ok(rows)
    }

    /// The change of the coefficients with angle, sideslip and turning
    /// around a state, its control surfaces held.
    pub fn derivatives(
        &self,
        state: &State,
        control: &Control,
    ) -> Result<(Derivatives, f64), AeroError> {
        let speed = state.speed();
        let r = self.reference;
        let area = self.pressure(speed) * r.area;
        let at =
            |motion: Motion| self.state(&motion, &state.deflections, Some(&state.turn), control);
        let alpha = state.alpha();
        let turned = |axis: usize, rate: f64| {
            let mut motion = Motion::straight(speed, alpha, 0.0);
            motion.turn[axis] = rate;
            motion
        };
        // Half the difference of two states on both sides over the step.
        let half = |a: f64, b: f64, step: f64| (a - b) / (2.0 * step);
        let up = at(Motion::straight(speed, alpha + BESIDE, 0.0))?;
        let down = at(Motion::straight(speed, alpha - BESIDE, 0.0))?;
        let lift_angle = half(up.lift, down.lift, BESIDE) / area;
        let moment_angle = half(up.pitching(), down.pitching(), BESIDE) / (area * r.chord);
        // The force across the chord moves with the angle at the neutral
        // point.
        let across = half(up.force[2], down.force[2], BESIDE) / area;
        let right = at(Motion::straight(speed, alpha, BESIDE))?;
        let left = at(Motion::straight(speed, alpha, -BESIDE))?;
        let side = area * r.span;
        // Rates by which a wing tip or the chord's end moves by TURNING of
        // the speed.
        let (by_span, by_chord) = (2.0 * speed / r.span, 2.0 * speed / r.chord);
        let pitch = [1.0, -1.0].map(|s| at(turned(1, s * TURNING * by_chord)));
        // Rolling right turns about −x, yawing right about −z.
        let roll = [1.0, -1.0].map(|s| at(turned(0, -s * TURNING * by_span)));
        let yaw = [1.0, -1.0].map(|s| at(turned(2, -s * TURNING * by_span)));
        let [p0, p1] = pitch;
        let [r0, r1] = roll;
        let [y0, y1] = yaw;
        let (p0, p1, r0, r1, y0, y1) = (p0?, p1?, r0?, r1?, y0?, y1?);
        let derivatives = Derivatives {
            lift_angle,
            moment_angle,
            lift_pitching: half(p0.lift, p1.lift, TURNING) / area,
            moment_pitching: half(p0.pitching(), p1.pitching(), TURNING) / (area * r.chord),
            side_sideslip: half(right.force[1], left.force[1], BESIDE) / area,
            roll_sideslip: -half(right.moment[0], left.moment[0], BESIDE) / side,
            yaw_sideslip: -half(right.moment[2], left.moment[2], BESIDE) / side,
            roll_rolling: -half(r0.moment[0], r1.moment[0], TURNING) / side,
            yaw_rolling: -half(r0.moment[2], r1.moment[2], TURNING) / side,
            roll_yawing: -half(y0.moment[0], y1.moment[0], TURNING) / side,
            yaw_yawing: -half(y0.moment[2], y1.moment[2], TURNING) / side,
        };
        Ok((derivatives, -moment_angle / across))
    }

    /// What each control surface does around a state.
    pub fn control_effects(
        &self,
        state: &State,
        control: &Control,
    ) -> Result<Vec<ControlEffect>, AeroError> {
        let area = self.pressure(state.speed()) * self.reference.area;
        let side = area * self.reference.span;
        let step = 1.0_f64.to_radians();
        self.aircraft
            .controls
            .iter()
            .enumerate()
            .map(|(k, surface)| {
                let at = |sign: f64| {
                    let mut deflections = state.deflections.clone();
                    deflections[k] += sign * step;
                    self.state(&state.motion, &deflections, Some(&state.turn), control)
                };
                let (more, less) = (at(1.0)?, at(-1.0)?);
                let half = |a: f64, b: f64| 0.5 * (a - b);
                Ok(ControlEffect {
                    name: surface.name.clone(),
                    lift: half(more.lift, less.lift) / area,
                    side: half(more.force[1], less.force[1]) / area,
                    roll: -half(more.moment[0], less.moment[0]) / side,
                    pitch: half(more.pitching(), less.pitching()) / (area * self.reference.chord),
                    yaw: -half(more.moment[2], less.moment[2]) / side,
                })
            })
            .collect()
    }

    /// The balanced flights by speed, from just above the stall.
    fn speeds(&self, stall: f64, control: &Control) -> Result<Vec<State>, AeroError> {
        let mut states: Vec<State> = Vec::with_capacity(SPEEDS);
        // From the fastest, whose small angle is easy to find.
        for k in (0..SPEEDS).rev() {
            control.report(Stage::Speeds, 1.0 - k as f64 / SPEEDS as f64);
            let share = k as f64 / (SPEEDS - 1) as f64;
            let speed = stall * (1.02 + (FASTEST - 1.02) * share * share.sqrt());
            if speed > crate::aircraft::LARGEST_MACH * self.aircraft.air.sound {
                continue;
            }
            if let Some(state) = self.level(speed, states.last(), control)? {
                states.push(state);
            }
        }
        states.reverse();
        Ok(states)
    }

    /// The flight with the highest lift-to-drag ratio: between the table's
    /// best speed and its neighbors, by the golden section.
    fn best_glide(&self, states: &[State], control: &Control) -> Result<Option<State>, AeroError> {
        let ratio = |s: &State| s.lift / s.drag;
        let Some(i) =
            (0..states.len()).max_by(|&a, &b| ratio(&states[a]).total_cmp(&ratio(&states[b])))
        else {
            return Ok(None);
        };
        let mut best = states[i].clone();
        let (mut low, mut high) = (
            states[i.saturating_sub(1)].speed(),
            states[(i + 1).min(states.len() - 1)].speed(),
        );
        let golden = 0.5 * (5.0_f64.sqrt() - 1.0);
        let at = |speed: f64, near: &State| self.level(speed, Some(near), control);
        let mut inner = [high - golden * (high - low), low + golden * (high - low)];
        let mut found = [at(inner[0], &best)?, at(inner[1], &best)?];
        for _ in 0..8 {
            let value = |s: &Option<State>| s.as_ref().map_or(f64::NEG_INFINITY, ratio);
            let (left, right) = (value(&found[0]), value(&found[1]));
            for state in found.iter().flatten() {
                if ratio(state) > ratio(&best) {
                    best = state.clone();
                }
            }
            if left > right {
                high = inner[1];
                inner = [high - golden * (high - low), inner[0]];
                let next = at(inner[0], &best)?;
                found = [next, found[0].take()];
            } else {
                low = inner[0];
                inner = [inner[1], low + golden * (high - low)];
                let next = at(inner[1], &best)?;
                found = [found[1].take(), next];
            }
        }
        Ok(Some(best))
    }

    /// Refuses a speed whose Reynolds number is too small for the method,
    /// and warns of one that makes it uncertain.
    pub(crate) fn check_reynolds(
        &self,
        speed: f64,
        warnings: &mut Vec<String>,
    ) -> Result<(), AeroError> {
        let reynolds = self.aircraft.air.reynolds(speed, self.reference.chord);
        if reynolds < LOWEST_REYNOLDS {
            return Err(AeroError::Input(format!(
                "the Reynolds number is {reynolds:.0}; below {LOWEST_REYNOLDS:.0} the method does not hold: the aircraft is too small or too slow"
            )));
        }
        if reynolds < TRUSTED_REYNOLDS {
            warnings.push(format!(
                "The Reynolds number is {reynolds:.0}. Below {TRUSTED_REYNOLDS:.0} the drag and the stall are uncertain."
            ));
        }
        Ok(())
    }

    /// The whole result, at `speed` or, without one, in the flight with the
    /// highest lift-to-drag ratio.
    pub fn results(&self, speed: Option<f64>, control: &Control) -> Result<AeroResults, AeroError> {
        let mut warnings = Vec::new();
        if speed.is_none() && self.aircraft.mass.is_none() {
            return Err(AeroError::Input(
                "the aircraft needs a mass or a speed".to_owned(),
            ));
        }
        if let Some(speed) = speed {
            self.check_reynolds(speed, &mut warnings)?;
        }
        let mut result = AeroResults {
            reference: self.reference,
            mass: self.aircraft.mass,
            density: self.aircraft.air.density,
            surfaces: self.aircraft.surfaces.clone(),
            controls: self.aircraft.controls.clone(),
            strips: self.lattice.strips().to_vec(),
            influence: self.lattice.influence(),
            limits: LIMITS.map(str::to_owned).to_vec(),
            ..AeroResults::default()
        };
        // The flight the curves and the stability belong to.
        let mut flight: Option<State> = None;
        if self.aircraft.mass.is_some() {
            control.report(Stage::Stall, 0.0);
            match self.stall_speed(control) {
                Ok((stall, highest)) => {
                    control.report(Stage::Stall, 1.0);
                    if speed.is_none() {
                        self.check_reynolds(stall, &mut warnings)?;
                    } else {
                        // The speed given may be trusted where the stall is
                        // not.
                        let chord = self.reference.chord;
                        let reynolds = self.aircraft.air.reynolds(stall, chord);
                        if reynolds < TRUSTED_REYNOLDS {
                            warnings.push(format!(
                                "The stall speed is uncertain: the Reynolds number there is {reynolds:.0}, below {TRUSTED_REYNOLDS:.0}."
                            ));
                        }
                    }
                    if highest.elevator_ends {
                        warnings.push(
                            "The elevator's largest deflection ends slow flight before the wing stalls."
                                .to_owned(),
                        );
                    }
                    result.stall = Some(Stall {
                        speed: stall,
                        lift: highest.coefficient,
                        angle: highest.alpha.to_degrees(),
                        first: self.stall_words(&highest),
                        elevator_ends: highest.elevator_ends,
                    });
                    result.at_stall = Some(self.strip_rows(&highest.state));
                    if self.has_elevator() {
                        let states = self.speeds(stall, control)?;
                        result.speeds = states.iter().map(|s| self.speed_row(s)).collect();
                        let best = self.best_glide(&states, control)?;
                        result.best_glide = best.as_ref().map(|s| self.speed_row(s));
                        flight = match speed {
                            None => best,
                            Some(speed) if speed < stall => {
                                warnings.push(format!(
                                    "The aircraft stalls below {stall:.1} m/s; it cannot fly level at {speed:.1} m/s."
                                ));
                                None
                            }
                            Some(speed) => {
                                let near = states.iter().min_by(|a, b| {
                                    (a.speed() - speed)
                                        .abs()
                                        .total_cmp(&(b.speed() - speed).abs())
                                });
                                self.level(speed, near, control)?
                            }
                        };
                    } else {
                        flight = self.by_itself(control)?;
                        if let (Some(speed), Some(state)) = (speed, &flight) {
                            warnings.push(format!(
                                "Without an elevator the aircraft flies at {:.1} m/s by itself, not at {speed:.1} m/s.",
                                state.speed()
                            ));
                        }
                    }
                }
                // Balanced nowhere: the curves are still worth seeing.
                Err(AeroError::Input(why)) => warnings.push(sentence(&why)),
                Err(e) => return Err(e),
            }
            if flight.is_none() && !warnings.iter().any(|w| w.contains("cannot fly level")) {
                warnings.push(
                    "The aircraft cannot be balanced. Move the center of gravity forward."
                        .to_owned(),
                );
            }
        }
        result.level = flight.as_ref().map(|s| self.speed_row(s));
        let state = match (flight, speed) {
            (Some(state), _) => state,
            (None, Some(speed)) => self.straight(speed, 0.0, &self.neutral(), None, control)?,
            (None, None) => {
                let speed = result
                    .stall
                    .as_ref()
                    .map_or(f64::NAN, |stall| 1.5 * stall.speed);
                if !speed.is_finite() {
                    return Err(AeroError::Input(
                        "the aircraft cannot be balanced at any angle; move the center of gravity forward or give a speed"
                            .to_owned(),
                    ));
                }
                self.straight(speed, 0.0, &self.neutral(), None, control)?
            }
        };
        result.speed = state.speed();
        result.in_flight = self.strip_rows(&state);
        control.report(Stage::Stability, 0.0);
        let (derivatives, behind) = self.derivatives(&state, control)?;
        result.derivatives = derivatives;
        let point = self.moment_point()[0];
        // `behind` is by the mean chord.
        let neutral = point + behind * self.reference.chord;
        result.neutral_point = Some(neutral);
        if self.aircraft.mass.is_some() {
            result.stability_margin = Some(behind);
            let chord = self.reference.chord;
            result.usual_center = Some([
                neutral - USUAL_MARGIN.1 * chord,
                neutral - USUAL_MARGIN.0 * chord,
            ]);
            if behind < 0.0 {
                warnings.push(
                    "The aircraft is not stable: its center of gravity lies behind the neutral point."
                        .to_owned(),
                );
            }
        }
        if let Some(fuselage) = &self.aircraft.fuselage {
            result.fuselage_margin = fuselage.moment_slope()
                / (self.reference.area * self.reference.chord * derivatives.lift_angle);
            result.fuselage_ends = fuselage
                .cuts
                .first()
                .zip(fuselage.cuts.last())
                .map(|(nose, tail)| [nose.at[0], tail.at[0]]);
        } else {
            warnings.push(
                "No fuselage is picked: its drag is missing, and the real neutral point lies farther forward."
                    .to_owned(),
            );
        }
        result.control_effects = self.control_effects(&state, control)?;
        control.report(Stage::Stability, 1.0);
        result.angles = self.angles(result.speed, control)?;
        control.report(Stage::Angles, 1.0);
        if result.in_flight.rows.iter().any(|r| !r.trusted) {
            warnings.push(UNTRUSTED.to_owned());
        }
        result.warnings = warnings;
        Ok(result)
    }
}

/// A reason as a sentence of its own.
fn sentence(why: &str) -> String {
    let mut letters = why.chars();
    let first = letters
        .next()
        .map_or(String::new(), |c| c.to_uppercase().to_string());
    format!("{first}{}.", letters.as_str())
}
