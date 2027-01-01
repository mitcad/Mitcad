// SPDX-License-Identifier: MIT
//! The whole aircraft in a flow: the strips' forces, the induced drag, the
//! sections' drag and moment and the fuselage, about its center of gravity,
//! and the states a flyer asks for: balanced at an angle, in level flight
//! at a speed, at the highest lift.

use mitcad_airfoil::Air;
use mitcad_airfoil::section::SectionData;
use mitcad_vec3::{Vec3, add, cross, dot, norm, scale, sub};
use serde::{Deserialize, Serialize};

use crate::control::Control;
use crate::coupling::{Coupling, StripState};
use crate::error::AeroError;
use crate::fuselage::Fuselage;
use crate::lattice::{Lattice, Motion};
use crate::surface::{ControlKind, ControlSurface, Division, Role, Surface};

/// The standard gravity (m/s²).
pub const GRAVITY: f64 = 9.80665;
/// The largest deflection a balanced flight may need (radians).
pub const LARGEST_DEFLECTION: f64 = 25.0 * std::f64::consts::PI / 180.0;
/// The method's limit: above it the air's compression counts.
pub const LARGEST_MACH: f64 = 0.3;
/// Below this Reynolds number of the mean chord there is no result.
pub const LOWEST_REYNOLDS: f64 = 2.0e4;
/// Below this one the result says that it is uncertain.
pub const TRUSTED_REYNOLDS: f64 = 6.0e4;

/// The step of the angle on the way to the highest lift (radians).
const STEP: f64 = std::f64::consts::PI / 180.0;
/// The balance's rest: of the weight, and of the weight times the chord.
const BALANCED: f64 = 1e-9;

/// The aircraft's mass and how it is spread.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mass {
    /// kg.
    pub mass: f64,
    /// The center of gravity (m).
    pub center: Vec3,
    /// About the center of gravity, along the aircraft's axes (kg·m²).
    pub inertia: [[f64; 3]; 3],
}

/// What is computed: metres, kilograms, seconds, radians; x aft, y right,
/// z up.
pub struct Aircraft {
    pub surfaces: Vec<Surface>,
    pub controls: Vec<ControlSurface>,
    /// The sections the surfaces' stations name.
    pub sections: Vec<Box<dyn SectionData>>,
    pub fuselage: Option<Fuselage>,
    /// The mass; without it only the forces at a speed are computed, their
    /// moments about [`Aircraft::moment_point`].
    pub mass: Option<Mass>,
    /// Drag of what is not modelled, a landing gear's or wires' (m²).
    pub extra_drag_area: f64,
    pub air: Air,
}

/// What the coefficients are by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Reference {
    /// The wings' area (m²).
    pub area: f64,
    pub span: f64,
    /// The mean aerodynamic chord (m) and the x of its leading edge.
    pub chord: f64,
    pub chord_leading: f64,
}

/// The forces of a state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub motion: Motion,
    /// Each control surface's deflection (radians).
    pub deflections: Vec<f64>,
    /// N, along the aircraft's axes.
    pub force: Vec3,
    /// About the center of gravity (N·m).
    pub moment: Vec3,
    /// Across the wind, up (N).
    pub lift: f64,
    /// Along the wind (N): the strips' induced drag, their sections'
    /// profile drag, the fuselage's, and the extra drag.
    pub drag: f64,
    pub induced_drag: f64,
    pub profile_drag: f64,
    pub body_drag: f64,
    pub strips: Vec<StripState>,
    /// Lift along each strip's `up` by its width (N/m).
    pub lift_per_span: Vec<f64>,
    /// Each strip's whole force (N) and its moment about the middle of its
    /// quarter-chord line (N·m), along the aircraft's axes. They add up to
    /// the state's without the fuselage and the extra drag.
    pub strip_loads: Vec<[Vec3; 2]>,
    /// The strips' turns, the start for a state nearby.
    pub turn: Vec<f64>,
}

impl State {
    pub fn alpha(&self) -> f64 {
        let v = self.motion.velocity;
        v[2].atan2(v[0])
    }

    pub fn speed(&self) -> f64 {
        norm(self.motion.velocity)
    }

    /// Nose up positive (N·m).
    pub fn pitching(&self) -> f64 {
        self.moment[1]
    }
}

/// The wing at its highest lift.
#[derive(Clone, Debug, PartialEq)]
pub struct HighestLift {
    pub coefficient: f64,
    pub alpha: f64,
    pub state: State,
    /// Whether the elevator's largest deflection, not the wing, ends it.
    pub elevator_ends: bool,
}

/// The aircraft with its lattice.
pub struct Model {
    pub aircraft: Aircraft,
    pub lattice: Lattice,
    pub reference: Reference,
}

/// The state for two unknowns from the strips' turns nearby.
type Flown<'a> = dyn Fn([f64; 2], Option<&[f64]>) -> Result<State, AeroError> + 'a;

fn input(text: &str) -> AeroError {
    AeroError::Input(text.to_owned())
}

impl Model {
    pub fn new(aircraft: Aircraft, control: &Control) -> Result<Self, AeroError> {
        Self::divided(aircraft, &|s| Division::of(s.role), control)
    }

    /// With its surfaces divided otherwise than usual.
    pub fn divided(
        aircraft: Aircraft,
        division: &dyn Fn(&Surface) -> Division,
        control: &Control,
    ) -> Result<Self, AeroError> {
        let wings: Vec<&Surface> = aircraft
            .surfaces
            .iter()
            .filter(|s| s.role == Role::Wing)
            .collect();
        if wings.is_empty() {
            return Err(input("the aircraft has no wing"));
        }
        for surface in &aircraft.surfaces {
            if surface
                .stations
                .iter()
                .any(|s| s.section >= aircraft.sections.len())
            {
                return Err(AeroError::Input(format!(
                    "{}: a section has no data",
                    surface.name
                )));
            }
        }
        if let Some(mass) = &aircraft.mass
            && !(mass.mass.is_finite()
                && mass.mass > 0.0
                && mass.center.iter().all(|v| v.is_finite()))
        {
            return Err(input("the aircraft's mass must be above 0"));
        }
        if !(aircraft.extra_drag_area.is_finite() && aircraft.extra_drag_area >= 0.0) {
            return Err(input("the extra drag area must not be negative"));
        }
        let area: f64 = wings.iter().map(|w| w.area()).sum();
        let mean = |value: &dyn Fn(&Surface) -> f64| {
            wings.iter().map(|w| w.area() * value(w)).sum::<f64>() / area
        };
        let reference = Reference {
            area,
            span: wings.iter().map(|w| w.span()).fold(0.0, f64::max),
            chord: mean(&|w| w.mean_chord()),
            chord_leading: mean(&|w| w.mean_chord_leading()),
        };
        let lattice = Lattice::new(&aircraft.surfaces, &aircraft.controls, division, control)?;
        Ok(Self {
            aircraft,
            lattice,
            reference,
        })
    }

    /// The point the moments are about: the center of gravity, else the
    /// quarter of the mean chord.
    pub fn moment_point(&self) -> Vec3 {
        self.aircraft.mass.map_or(
            [
                self.reference.chord_leading + 0.25 * self.reference.chord,
                0.0,
                0.0,
            ],
            |m| m.center,
        )
    }

    /// The x of the neutral point (m) at a speed: in level flight, or, where
    /// no elevator balances the aircraft, at an angle of attack (radians).
    pub fn neutral_point_at(
        &self,
        speed: f64,
        alpha: f64,
        control: &Control,
    ) -> Result<f64, AeroError> {
        let level = if self.has_elevator() && self.aircraft.mass.is_some() {
            self.level(speed, None, control)?
        } else {
            None
        };
        let state = match level {
            Some(state) => state,
            None => self.straight(speed, alpha, &self.neutral(), None, control)?,
        };
        let (_, behind) = self.derivatives(&state, control)?;
        Ok(self.moment_point()[0] + behind * self.reference.chord)
    }

    /// The same with other data of the same sections, in their order: the
    /// matrix stays, and the aircraft has its own data again afterwards.
    pub fn neutral_point_with(
        &mut self,
        sections: Vec<Box<dyn SectionData>>,
        speed: f64,
        alpha: f64,
        control: &Control,
    ) -> Result<f64, AeroError> {
        if sections.len() != self.aircraft.sections.len() {
            return Err(input(
                "the section data do not match the aircraft's sections",
            ));
        }
        let own = std::mem::replace(&mut self.aircraft.sections, sections);
        let found = self.neutral_point_at(speed, alpha, control);
        self.aircraft.sections = own;
        found
    }

    /// The weight (N), 0 without a mass.
    pub fn weight(&self) -> f64 {
        self.aircraft.mass.map_or(0.0, |m| m.mass * GRAVITY)
    }

    /// The dynamic pressure at a speed (Pa).
    pub fn pressure(&self, speed: f64) -> f64 {
        0.5 * self.aircraft.air.density * speed * speed
    }

    /// No deflection anywhere.
    pub fn neutral(&self) -> Vec<f64> {
        vec![0.0; self.aircraft.controls.len()]
    }

    /// Every elevator turned by `angle`.
    fn elevators(&self, angle: f64) -> Vec<f64> {
        self.aircraft
            .controls
            .iter()
            .map(|c| {
                if c.kind == ControlKind::Elevator {
                    angle
                } else {
                    0.0
                }
            })
            .collect()
    }

    pub fn has_elevator(&self) -> bool {
        self.aircraft
            .controls
            .iter()
            .any(|c| c.kind == ControlKind::Elevator)
    }

    fn coupling(&self) -> Coupling<'_> {
        Coupling {
            lattice: &self.lattice,
            sections: &self.aircraft.sections,
            air: self.aircraft.air,
        }
    }

    /// The strips' turns alone in a motion: the start for a state farther
    /// on.
    pub(crate) fn turns(
        &self,
        motion: &Motion,
        deflections: &[f64],
        start: Option<&[f64]>,
        control: &Control,
    ) -> Result<Vec<f64>, AeroError> {
        let motion = Motion {
            about: self.moment_point(),
            ..*motion
        };
        let found = self
            .coupling()
            .solve(&motion, deflections, start, control)?;
        Ok(found.turn)
    }

    /// The aircraft in a motion (its turning rate about the center of
    /// gravity) with its control surfaces turned.
    pub fn state(
        &self,
        motion: &Motion,
        deflections: &[f64],
        start: Option<&[f64]>,
        control: &Control,
    ) -> Result<State, AeroError> {
        let about = self.moment_point();
        let motion = Motion { about, ..*motion };
        let speed = norm(motion.velocity);
        if !(speed.is_finite() && speed > 0.0) {
            return Err(input("the speed must be above 0"));
        }
        let air = self.aircraft.air;
        if speed > LARGEST_MACH * air.sound {
            return Err(AeroError::Input(format!(
                "{speed:.0} m/s is above {LARGEST_MACH} times the speed of sound; the calculation holds below {:.0} m/s",
                LARGEST_MACH * air.sound
            )));
        }
        let coupling = self.coupling();
        let coupled = coupling.solve(&motion, deflections, start, control)?;
        let wash = coupling.wash(&motion, &coupled.turn, &coupled.strips);
        let loads = self.lattice.loads(&motion, &wash, air.density);
        let induced = self.lattice.induced_drag(&loads.circulation, air.density);
        let wind = scale(motion.velocity, 1.0 / speed);
        let mut state = State {
            motion,
            deflections: deflections.to_vec(),
            turn: coupled.turn,
            ..State::default()
        };
        // About the origin, moved to the center of gravity at the end.
        let mut moment = [0.0; 3];
        for (i, strip) in self.lattice.strips().iter().enumerate() {
            let s = &coupled.strips[i];
            let middle = strip.middle();
            let area = strip.chord * strip.width;
            let pressure = 0.5 * air.density * s.speed * s.speed;
            let local = motion.at(middle);
            let profile = scale(local, pressure * area * s.reading.cd / norm(local));
            let force = add(loads.force[i], add(profile, scale(wind, induced[i])));
            state.force = add(state.force, force);
            // The sections' own moment turns about the span. As their lift it
            // comes from the air across the swept line: its pressures are
            // `cos²` of the sweep times the section's by the whole speed.
            let across = strip.sweep.cos().powi(2);
            let own = scale(
                strip.along(),
                pressure * across * area * strip.chord * s.reading.cm,
            );
            let turning = sub(add(loads.moment[i], own), cross(middle, loads.force[i]));
            moment = add(moment, add(turning, cross(middle, force)));
            state.strip_loads.push([force, turning]);
            state.induced_drag += induced[i];
            state.profile_drag += dot(profile, wind);
            state
                .lift_per_span
                .push(dot(loads.force[i], strip.up) / strip.width);
        }
        if let Some(fuselage) = &self.aircraft.fuselage {
            let (force, turning) = fuselage.load(&motion, &air);
            state.force = add(state.force, force);
            moment = add(moment, turning);
            state.body_drag += dot(force, wind);
        }
        let extra = self.pressure(speed) * self.aircraft.extra_drag_area;
        state.force = add(state.force, scale(wind, extra));
        moment = add(moment, cross(about, scale(wind, extra)));
        state.body_drag += extra;
        state.moment = sub(moment, cross(about, state.force));
        state.drag = dot(state.force, wind);
        let up = [-wind[2], 0.0, wind[0]];
        state.lift = dot(state.force, up) / norm(up);
        state.strips = coupled.strips;
        Ok(state)
    }

    /// A straight flight at an angle of attack.
    pub fn straight(
        &self,
        speed: f64,
        alpha: f64,
        deflections: &[f64],
        start: Option<&[f64]>,
        control: &Control,
    ) -> Result<State, AeroError> {
        self.state(
            &Motion::straight(speed, alpha, 0.0),
            deflections,
            start,
            control,
        )
    }

    /// The elevator that takes the pitching moment away at an angle of
    /// attack; without an elevator the state as it is. None when its
    /// largest deflection is not enough.
    fn balanced(
        &self,
        speed: f64,
        alpha: f64,
        near: Option<&State>,
        control: &Control,
    ) -> Result<Option<State>, AeroError> {
        let at = |angle: f64, start: Option<&[f64]>| {
            self.straight(speed, alpha, &self.elevators(angle), start, control)
        };
        let mut angle = near.map_or(0.0, |s| self.elevator_of(s));
        let mut state = at(angle, near.map(|s| s.turn.as_slice()))?;
        if !self.has_elevator() {
            return Ok(Some(state));
        }
        let wanted = BALANCED * self.pressure(speed) * self.reference.area * self.reference.chord;
        // The first step from a small turn, the others from the one before.
        let mut before: Option<(f64, f64)> = None;
        for _ in 0..30 {
            let moment = state.pitching();
            if moment.abs() <= wanted {
                return Ok(Some(state));
            }
            let slope = match before {
                Some((a, m)) => (moment - m) / (angle - a),
                None => {
                    let small = 1e-3;
                    (at(angle + small, Some(&state.turn))?.pitching() - moment) / small
                }
            };
            if slope == 0.0 || !slope.is_finite() {
                return Ok(None);
            }
            let step = (-moment / slope).clamp(-0.15, 0.15);
            let next = (angle + step).clamp(-LARGEST_DEFLECTION, LARGEST_DEFLECTION);
            if next == angle {
                // At its end, or as near as the numbers go.
                return Ok((moment.abs() <= 1e4 * wanted).then_some(state));
            }
            before = Some((angle, moment));
            angle = next;
            state = at(angle, Some(&state.turn))?;
        }
        Ok((state.pitching().abs() <= 1e4 * wanted).then_some(state))
    }

    /// A state's elevator deflection (radians), 0 without one.
    pub fn elevator_of(&self, state: &State) -> f64 {
        self.aircraft
            .controls
            .iter()
            .zip(&state.deflections)
            .find(|(c, _)| c.kind == ControlKind::Elevator)
            .map_or(0.0, |(_, d)| *d)
    }

    /// The highest lift at a speed, balanced by the elevator if there is
    /// one: the angle grows by one degree until the lift has fallen twice.
    pub fn highest_lift(&self, speed: f64, control: &Control) -> Result<HighestLift, AeroError> {
        self.highest_lift_from(speed, 0, control)
    }

    /// The highest lift, looked for from `first` degrees on.
    fn highest_lift_from(
        &self,
        speed: f64,
        first: i32,
        control: &Control,
    ) -> Result<HighestLift, AeroError> {
        let scale = self.pressure(speed) * self.reference.area;
        let mut best: Option<State> = None;
        let mut before: Option<State> = None;
        let mut falls = 0;
        let mut elevator_ends = false;
        let mut lifts: Vec<(f64, f64)> = Vec::new();
        for k in first..45 {
            control.check()?;
            let alpha = STEP * f64::from(k);
            let found = match self.balanced(speed, alpha, before.as_ref(), control) {
                Ok(Some(state)) => state,
                Ok(None) if best.is_some() => {
                    elevator_ends = falls == 0;
                    break;
                }
                // Not balanced at a small angle yet: with a tail that
                // cannot hold the nose down there, a larger one may do.
                Ok(None) => continue,
                Err(AeroError::NotSettled) if best.is_some() => break,
                Err(e) => return Err(e),
            };
            lifts.push((alpha, found.lift / scale));
            if best.as_ref().is_none_or(|b| found.lift > b.lift) {
                best = Some(found.clone());
                falls = 0;
            } else {
                falls += 1;
                if falls == 2 {
                    break;
                }
            }
            before = Some(found);
        }
        let Some(state) = best else {
            return Err(input(
                "the aircraft cannot be balanced at any angle; move the center of gravity forward",
            ));
        };
        // The top of the parabola through the highest point and its
        // neighbors.
        let i = lifts
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.1.total_cmp(&b.1.1))
            .map_or(0, |(i, _)| i);
        let (mut alpha, mut coefficient) = lifts[i];
        if i > 0 && i + 1 < lifts.len() {
            let (left, right) = (lifts[i - 1].1, lifts[i + 1].1);
            let bend = left - 2.0 * coefficient + right;
            if bend < 0.0 {
                let share = 0.5 * (left - right) / bend;
                coefficient -= 0.25 * (left - right) * share;
                alpha += share * STEP;
            }
        }
        Ok(HighestLift {
            coefficient,
            alpha,
            state,
            elevator_ends,
        })
    }

    /// The speed below which the balanced aircraft cannot carry its weight,
    /// with the wing there: repeated until it stands still, since the
    /// highest lift depends on the speed by the Reynolds number.
    pub fn stall_speed(&self, control: &Control) -> Result<(f64, HighestLift), AeroError> {
        let weight = self.weight();
        if weight <= 0.0 {
            return Err(input("the stall speed needs the aircraft's mass"));
        }
        let speed_of = |coefficient: f64| {
            (2.0 * weight / (self.aircraft.air.density * self.reference.area * coefficient)).sqrt()
        };
        let mut speed = speed_of(1.0);
        let mut first = 0;
        for _ in 0..8 {
            let highest = self.highest_lift_from(speed, first, control)?;
            // The highest lift moves little with the speed.
            first = (highest.alpha.to_degrees() as i32 - 3).max(0);
            if highest.coefficient <= 0.0 {
                return Err(input("the wing does not lift"));
            }
            let next = speed_of(highest.coefficient);
            let change = (next / speed - 1.0).abs();
            speed = next;
            if change < 1e-4 {
                return Ok((speed, highest));
            }
        }
        let highest = self.highest_lift(speed, control)?;
        Ok((speed, highest))
    }

    /// Level flight at a speed: lift equal to the weight, no pitching
    /// moment. None when the elevator or the wing cannot do it.
    pub fn level(
        &self,
        speed: f64,
        near: Option<&State>,
        control: &Control,
    ) -> Result<Option<State>, AeroError> {
        let weight = self.weight();
        if weight <= 0.0 {
            return Err(input("level flight needs the aircraft's mass"));
        }
        if !self.has_elevator() {
            return Err(input("level flight at a chosen speed needs an elevator"));
        }
        let at = |v: [f64; 2], start: Option<&[f64]>| {
            self.straight(speed, v[0], &self.elevators(v[1]), start, control)
        };
        self.newton(
            near.map_or([0.03, 0.0], |s| [s.alpha(), self.elevator_of(s)]),
            near.map(|s| s.turn.clone()),
            [1e-3, 1e-3],
            [0.05, 0.1],
            &at,
            &|v| v[0].abs() < 0.6 && v[1].abs() <= LARGEST_DEFLECTION,
        )
    }

    /// How an aircraft without an elevator flies by itself: the angle at
    /// which it is balanced and the speed that carries it there.
    pub fn by_itself(&self, control: &Control) -> Result<Option<State>, AeroError> {
        let weight = self.weight();
        if weight <= 0.0 {
            return Err(input("the flight speed needs the aircraft's mass"));
        }
        let first = (2.0 * weight / (self.aircraft.air.density * self.reference.area * 0.5)).sqrt();
        let at = |v: [f64; 2], start: Option<&[f64]>| {
            self.straight(v[1], v[0], &self.neutral(), start, control)
        };
        self.newton(
            [0.05, first],
            None,
            [1e-3, 1e-3 * first],
            [0.05, 0.3 * first],
            &at,
            &|v| v[0].abs() < 0.6 && v[1] > 0.1 * first && v[1] < 10.0 * first,
        )
    }

    /// Newton's method for two unknowns until the lift is the weight and
    /// the pitching moment is gone.
    fn newton(
        &self,
        first: [f64; 2],
        mut turn: Option<Vec<f64>>,
        small: [f64; 2],
        longest: [f64; 2],
        at: &Flown,
        allowed: &dyn Fn([f64; 2]) -> bool,
    ) -> Result<Option<State>, AeroError> {
        let weight = self.weight();
        let chord = self.reference.chord;
        let rest =
            |s: &State| -> [f64; 2] { [s.lift / weight - 1.0, s.pitching() / (weight * chord)] };
        let mut v = first;
        // A step past stall that does not settle is no balance.
        let settled = |found: Result<State, AeroError>| match found {
            Ok(state) => Ok(Some(state)),
            Err(AeroError::NotSettled) => Ok(None),
            Err(e) => Err(e),
        };
        for _ in 0..40 {
            let Some(state) = settled(at(v, turn.as_deref()))? else {
                return Ok(None);
            };
            let r = rest(&state);
            if r[0].abs() < BALANCED && r[1].abs() < BALANCED {
                return Ok(Some(state));
            }
            let mut slopes = [[0.0; 2]; 2];
            for k in 0..2 {
                let mut beside = v;
                beside[k] += small[k];
                let Some(other) = settled(at(beside, Some(&state.turn)))? else {
                    return Ok(None);
                };
                let q = rest(&other);
                slopes[k] = [(q[0] - r[0]) / small[k], (q[1] - r[1]) / small[k]];
            }
            let [[a, c], [b, d]] = slopes;
            let det = a * d - b * c;
            if det == 0.0 || !det.is_finite() {
                return Ok(None);
            }
            let step = [(-r[0] * d + r[1] * b) / det, (r[0] * c - r[1] * a) / det];
            let share = (0..2)
                .map(|k| longest[k] / step[k].abs().max(1e-300))
                .fold(1.0, f64::min);
            v = [v[0] + share * step[0], v[1] + share * step[1]];
            if !allowed(v) {
                return Ok(None);
            }
            turn = Some(state.turn);
        }
        Ok(None)
    }
}
