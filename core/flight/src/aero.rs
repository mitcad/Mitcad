// SPDX-License-Identifier: MIT
//! The aircraft of the aerodynamics study (mitcad#6073) made one that flies:
//! its strips with their sections, its controls, its fuselage and its mass,
//! turned from the study's axes (x aft, y right, z up) into the body's (x
//! forward, y right, z down).
//!
//! In a steady flow the flight rests on the study's own solution. There a
//! strip's section works at the angle `Γ / (π c k V) - δ`, with `k` the
//! cosine of its sweep and `δ` the turn that brings the lattice to the
//! circulations Γ. With the lattice's response `A` (circulations by the
//! air's velocity across the strips) and `B` its inverse, that velocity is
//! `w - B Γ + Γ / (π c k)`: what the vortices do to a section's angle, the
//! chords of all surfaces counted in. The force is turned by half the
//! wake's velocity far behind its own surface and by the lifting line's
//! downwash of the others, as the study takes its induced drag from the wake.
//! Where the wake goes to the side it changes the circulations by `S Γ`, and
//! that velocity by `B S Γ`.

use std::f64::consts::PI;

use mitcad_aero::{ControlKind, Fuselage, Model, Motion, Strip as StudyStrip};
use mitcad_airfoil::Air;
use mitcad_vec3::{Vec3, add, add_scaled, cross, dot, norm, scale, sub, unit};

use crate::air::{Flow, Load};
use crate::aircraft::Aircraft;
use crate::body::Mass;
use crate::error::FlightError;
use crate::linalg::solve;
use crate::strips::{BodyAir, Influence, Leg, Strip, StripModel};

/// How far a control surface turns for a full input: the study's largest
/// deflection.
const FULL_DEFLECTION: f64 = mitcad_aero::aircraft::LARGEST_DEFLECTION;

/// A vector of the study's axes in body axes, and back: half a turn about y.
fn turned(v: Vec3) -> Vec3 {
    [-v[0], v[1], -v[2]]
}

/// The fuselage and what is not modelled, as the study has them.
struct StudyBodies {
    fuselage: Option<Fuselage>,
    extra_drag_area: f64,
    center: Vec3,
    sound: f64,
}

impl BodyAir for StudyBodies {
    fn load(&self, flow: &Flow) -> Load {
        let motion = Motion {
            velocity: turned(scale(flow.velocity, -1.0)),
            turn: turned(flow.turn),
            about: self.center,
        };
        let air = Air {
            density: flow.density,
            viscosity: flow.viscosity,
            sound: self.sound,
        };
        let (force, moment) = self
            .fuselage
            .as_ref()
            .map_or(([0.0; 3], [0.0; 3]), |f| f.load(&motion, &air));
        let speed = norm(motion.velocity);
        let extra = scale(
            motion.velocity,
            0.5 * air.density * speed * self.extra_drag_area,
        );
        Load {
            force: turned(add(force, extra)),
            // From the origin to the center of gravity.
            moment: turned(sub(moment, cross(self.center, force))),
        }
    }
}

/// The lift coefficient and the turn (radians) an elevator's sense is read
/// at.
const SENSE_LIFT: f64 = 0.5;
const SENSE_TURN: f64 = 2.0 * PI / 180.0;
/// The fastest flight it is read at, by the speed of sound.
const SENSE_MACH: f64 = 0.2;

/// Which way each control surface's trailing edge goes to raise the nose: 1
/// down, −1 up. An elevator is one piece on one hinge, so it turns one way
/// all along, the one that raises the nose in the study's own solution:
/// behind the center of gravity up, on a canard down, and on a wing without
/// a tail up even where the wing is ahead of the center of gravity, as the
/// bent section turns the nose more than its lift does by its short arm.
fn raising(model: &Model) -> Result<Vec<f64>, FlightError> {
    let (aircraft, none) = (&model.aircraft, mitcad_aero::Control::none());
    let air = &aircraft.air;
    let speed = (2.0 * model.weight() / (air.density * model.reference.area * SENSE_LIFT))
        .sqrt()
        .min(SENSE_MACH * air.sound);
    let pitching = |k: usize, angle: f64| {
        let mut deflections = model.neutral();
        deflections[k] = angle;
        model
            .straight(speed, 0.0, &deflections, None, &none)
            .map(|state| state.pitching())
            .map_err(|e| FlightError::Air(e.to_string()))
    };
    aircraft
        .controls
        .iter()
        .enumerate()
        .map(|(k, control)| {
            if control.kind != ControlKind::Elevator {
                return Ok(-1.0);
            }
            let raises = pitching(k, SENSE_TURN)? > pitching(k, -SENSE_TURN)?;
            Ok(if raises { 1.0 } else { -1.0 })
        })
        .collect()
}

/// How far a strip's trailing edge goes down for a full elevator, aileron
/// and rudder input (radians): the elevator raises the nose, the ailerons
/// roll and the rudder turns to the right wherever they are. `raises` is the
/// way its control surface raises the nose ([`raising`]).
fn deflection(strip: &StudyStrip, kind: ControlKind, raises: f64) -> [f64; 3] {
    let middle = strip.middle();
    let full = |sense: bool| {
        if sense {
            FULL_DEFLECTION
        } else {
            -FULL_DEFLECTION
        }
    };
    match kind {
        ControlKind::Elevator => [raises * FULL_DEFLECTION, 0.0, 0.0],
        // The right one goes up, the left one down.
        ControlKind::Aileron => [0.0, full(middle[1] < 0.0), 0.0],
        // The trailing edge goes to the right, away from a side that looks
        // to the left.
        ControlKind::Rudder => [0.0, 0.0, full(strip.up[1] < 0.0)],
        // No stick moves a flap.
        ControlKind::Flap => [0.0; 3],
    }
}

/// The strip across its swept quarter-chord line, where its section works.
fn strip(
    study: &StudyStrip,
    controls: &[mitcad_aero::ControlSurface],
    raises: &[f64],
    center: Vec3,
) -> Option<Strip> {
    let along = unit(sub(study.ends[1], study.ends[0]))?;
    let cos = study.sweep.cos();
    // Square to the line in the strip's plane, against the flow, then turned
    // by the twist, which is given along the flow.
    let ahead = unit(cross(study.up, along))?;
    let (sin_t, cos_t) = (study.twist.tan() / cos).atan().sin_cos();
    let forward = add_scaled(scale(ahead, cos_t), study.up, sin_t);
    let up = add_scaled(scale(study.up, cos_t), ahead, -sin_t);
    Some(Strip {
        at: turned(sub(study.middle(), center)),
        forward: turned(forward),
        up: turned(up),
        chord: study.chord * cos,
        width: study.width / cos,
        sections: study.sections,
        blend: study.blend,
        surface: study.surface,
        deflection: study.control.map_or([0.0; 3], |(k, _)| {
            deflection(study, controls[k].kind, raises[k])
        }),
    })
}

/// The solid angle in which the triangle of these corners is seen from the
/// origin, with the sign of `a · (b × c)` (A. van Oosterom and J. Strackee,
/// "The Solid Angle of a Plane Triangle", IEEE Transactions on Biomedical
/// Engineering 30(2), 1983). None in the triangle's own plane, the mean of
/// its two sides.
fn solid_angle(a: Vec3, b: Vec3, c: Vec3) -> f64 {
    let (la, lb, lc) = (norm(a), norm(b), norm(c));
    let volume = dot(a, cross(b, c));
    if volume.abs() <= 1e-12 * la * lb * lc {
        return 0.0;
    }
    let below = la * lb * lc + dot(a, b) * lc + dot(b, c) * la + dot(a, c) * lb;
    2.0 * volume.atan2(below)
}

/// The velocity along x at a point by a circulation of 1 m²/s on another
/// surface's strip, spread evenly over its chord: a sheet of vortices of the
/// strength `1 / c` gives `Ω / (4π c)`, with `Ω` the solid angle it is seen in
/// (Biot and Savart's law summed over the sheet; its vortices along x give
/// none). Right beside the sheet that is the `Γ / 2c` by which the air is
/// faster over a wing and slower under it. One line at the quarter chord has
/// no such bound: the lowest strip of a fin on a tailplane, under a
/// millimetre from it, met air blown backwards and read as stalled.
fn along_chord(at: Vec3, strip: &StudyStrip) -> f64 {
    let corner = |k: usize, share: f64| {
        let quarter = sub(strip.ends[k], at);
        add_scaled(quarter, [1.0, 0.0, 0.0], share * strip.end_chords[k])
    };
    let [a, b, c, d] = [
        corner(0, -0.25),
        corner(1, -0.25),
        corner(1, 0.75),
        corner(0, 0.75),
    ];
    let chord = 0.5 * (strip.end_chords[0] + strip.end_chords[1]);
    (solid_angle(a, b, c) + solid_angle(a, c, d)) / (4.0 * PI * chord)
}

/// The induced velocities at the strips by each other's unit vortices, in
/// body axes. Along its `up` a strip meets of its own surface half the
/// wake's velocity far behind, not the one at its quarter chord: that one
/// changes with the sweep, the induced drag of a surface does not (M. Munk,
/// "The Minimum Induced Drag of Aerofoils", NACA Report 121). Along the
/// aircraft it meets the other surfaces' vortices spread over their chords
/// ([`along_chord`]). What the angles of the sections see more or less than
/// that is in [`beside`].
fn velocities(model: &Model) -> Vec<Vec3> {
    let study = model.lattice.strips();
    let n = study.len();
    let mut velocity = model.lattice.influence();
    for (k, v) in velocity.iter_mut().enumerate() {
        let (i, j) = (k / n, k % n);
        if study[i].surface == study[j].surface {
            let up = study[i].up;
            *v = add_scaled(*v, up, 0.5 * model.lattice.wake(i, j) - dot(*v, up));
        } else {
            v[0] = along_chord(model.lattice.place(i), &study[j]);
        }
    }
    velocity.into_iter().map(turned).collect()
}

/// What only the sections' angles see, row by row: the lattice's velocity
/// across each strip by the circulations, without the lifting line's; and
/// what a wake turned to the side adds to it, by the turn's tangent.
fn beside(model: &Model, strips: &[Strip], velocity: &[Vec3]) -> Option<[Vec<f64>; 2]> {
    let n = strips.len();
    let response: Vec<f64> = (0..n * n)
        .map(|k| model.lattice.turn_response(k / n, k % n))
        .collect();
    let mut out = vec![0.0; n * n];
    let mut aside = vec![0.0; n * n];
    for j in 0..n {
        let mut column = vec![0.0; n];
        column[j] = 1.0;
        let mut turned: Vec<f64> = (0..n).map(|i| model.lattice.aside(i, j)).collect();
        if !solve(&mut response.clone(), &mut column) || !solve(&mut response.clone(), &mut turned)
        {
            return None;
        }
        for i in 0..n {
            let line = dot(velocity[i * n + j], strips[i].up);
            let own = if i == j {
                // Chord and cosine of the sweep are in the strip's chord.
                1.0 / (PI * strips[i].chord)
            } else {
                0.0
            };
            // Across the swept line the same velocity: the sweep shortens
            // the flow along the chord, not the one across the wing.
            out[i * n + j] = own - column[i] - line;
            aside[i * n + j] = turned[i];
        }
    }
    Some([out, aside])
}

/// The strips' vortices along their chords, from the center of gravity in
/// body axes.
fn legs(model: &Model, center: Vec3) -> Vec<[Leg; 2]> {
    let ends = |s: &StudyStrip| {
        [0, 1].map(|k| Leg {
            from: turned(sub(s.ends[k], center)),
            length: 0.75 * s.end_chords[k],
        })
    };
    model.lattice.strips().iter().map(ends).collect()
}

/// The points of the aircraft that can touch the ground, from the center of
/// gravity in body axes: the ends of every strip at its leading and trailing
/// edge, and the fuselage's cuts.
fn outline(model: &Model, center: Vec3) -> Vec<Vec3> {
    let mut points = Vec::new();
    for strip in model.lattice.strips() {
        for (k, chord) in strip.end_chords.into_iter().enumerate() {
            // The chord turns about the leading edge.
            let quarter = strip.untwisted_end(k);
            let (sin, cos) = strip.twist.sin_cos();
            let leading = [quarter[0] - 0.25 * chord, quarter[1], quarter[2]];
            let trailing = add_scaled(leading, [1.0, 0.0, 0.0], chord * cos);
            points.extend([leading, add_scaled(trailing, strip.up, -chord * sin)]);
        }
    }
    for cut in model.aircraft.fuselage.iter().flat_map(|f| &f.cuts) {
        let (side, rise) = ([0.0, 0.5 * cut.width, 0.0], [0.0, 0.0, 0.5 * cut.height]);
        points.extend([1.0, -1.0].map(|way| add_scaled(cut.at, side, way)));
        points.extend([1.0, -1.0].map(|way| add_scaled(cut.at, rise, way)));
    }
    points.into_iter().map(|p| turned(sub(p, center))).collect()
}

/// The aircraft of a study's model, ready to fly. The study's mass must be
/// known, its inertia too.
pub fn from_aerodynamics(model: Model) -> Result<Aircraft, FlightError> {
    let study = model.aircraft.mass.ok_or_else(|| {
        FlightError::Mass(
            "the aircraft has no mass: give its bodies materials or type a mass".to_owned(),
        )
    })?;
    let center = study.center;
    // Half a turn about y changes the sign of xy and yz.
    let sign = |i: usize, j: usize| if (i == 1) == (j == 1) { 1.0 } else { -1.0 };
    let inertia =
        std::array::from_fn(|i| std::array::from_fn(|j| sign(i, j) * study.inertia[i][j]));
    let mass = Mass::new(study.mass, inertia)?;
    let unusable =
        || FlightError::Air("the wing's strips cannot be flown: check its shape".to_owned());
    let raises = raising(&model)?;
    let strips: Vec<Strip> = model
        .lattice
        .strips()
        .iter()
        .map(|s| strip(s, &model.aircraft.controls, &raises, center))
        .collect::<Option<_>>()
        .ok_or_else(unusable)?;
    let velocity = velocities(&model);
    let [beside, aside] = beside(&model, &strips, &velocity).ok_or_else(unusable)?;
    let legs = legs(&model, center);
    let outline = outline(&model, center);
    let aircraft = model.aircraft;
    let bodies = StudyBodies {
        fuselage: aircraft.fuselage,
        extra_drag_area: aircraft.extra_drag_area,
        center,
        sound: aircraft.air.sound,
    };
    let air = StripModel::new(
        strips,
        aircraft.sections,
        Influence {
            velocity,
            beside,
            aside,
            legs,
        },
        vec![Box::new(bodies)],
    )?;
    let mut flown = Aircraft::new(mass, Box::new(air), aircraft.air);
    flown.outline = outline;
    Ok(flown)
}
