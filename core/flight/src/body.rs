// SPDX-License-Identifier: MIT
//! The rigid body: its state, mass and inertia, the equations of motion over
//! a flat ground in body axes with the attitude as a quaternion, and one
//! step of the classical fourth-order Runge-Kutta method.
//!
//! The equations are the usual ones of flight mechanics (Stevens, Lewis and
//! Johnson, Aircraft Control and Simulation, 3rd ed., 2015, chapter 1):
//!
//! - `m (dv/dt + ω × v) = F + m g`
//! - `I dω/dt + ω × (I ω + h) = M`, with the whole 3 × 3 inertia, so an
//!   unsymmetric aircraft is allowed; `h` is the spin of its rotors
//! - `dq/dt = ½ q (0, ω)`, normalized after each step; `dx/dt = R(q) v`

use mitcad_vec3::{Vec3, add, add_scaled, cross, dot, scale, sub};

use crate::air::Load;
use crate::error::FlightError;

/// A 3 × 3 matrix, row by row.
pub type Mat3 = [[f64; 3]; 3];

pub fn mat_vec(m: &Mat3, v: Vec3) -> Vec3 {
    [dot(m[0], v), dot(m[1], v), dot(m[2], v)]
}

/// An attitude as a unit quaternion `[w, x, y, z]` that turns body axes into
/// the ground's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat(pub [f64; 4]);

impl Quat {
    pub const LEVEL: Quat = Quat([1.0, 0.0, 0.0, 0.0]);

    /// From roll, pitch and heading (radians; turned in the order heading,
    /// pitch, roll).
    pub fn from_angles(roll: f64, pitch: f64, heading: f64) -> Self {
        let (sr, cr) = (0.5 * roll).sin_cos();
        let (sp, cp) = (0.5 * pitch).sin_cos();
        let (sy, cy) = (0.5 * heading).sin_cos();
        Quat([
            cr * cp * cy + sr * sp * sy,
            sr * cp * cy - cr * sp * sy,
            cr * sp * cy + sr * cp * sy,
            cr * cp * sy - sr * sp * cy,
        ])
    }

    /// Roll, pitch and heading (radians); the pitch within ±90°.
    pub fn angles(self) -> [f64; 3] {
        let [w, x, y, z] = self.0;
        [
            (2.0 * (w * x + y * z)).atan2(1.0 - 2.0 * (x * x + y * y)),
            (2.0 * (w * y - z * x)).clamp(-1.0, 1.0).asin(),
            (2.0 * (w * z + x * y)).atan2(1.0 - 2.0 * (y * y + z * z)),
        ]
    }

    /// A body vector in the ground's axes.
    pub fn to_ground(self, v: Vec3) -> Vec3 {
        let [w, x, y, z] = self.0;
        let axis = [x, y, z];
        let t = scale(cross(axis, v), 2.0);
        add(add_scaled(v, t, w), cross(axis, t))
    }

    /// A ground vector in body axes.
    pub fn to_body(self, v: Vec3) -> Vec3 {
        let [w, x, y, z] = self.0;
        Quat([w, -x, -y, -z]).to_ground(v)
    }

    fn rate(self, turn: Vec3) -> [f64; 4] {
        let [w, x, y, z] = self.0;
        let [p, q, r] = turn;
        [
            0.5 * (-x * p - y * q - z * r),
            0.5 * (w * p + y * r - z * q),
            0.5 * (w * q + z * p - x * r),
            0.5 * (w * r + x * q - y * p),
        ]
    }

    fn normalized(self) -> Self {
        let length = self.0.iter().map(|v| v * v).sum::<f64>().sqrt();
        Quat(self.0.map(|v| v / length))
    }
}

/// The aircraft's mass (kg) and its inertia about the centre of mass in
/// body axes (kg·m²; the products of inertia with their minus sign, so that
/// `L = I ω`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mass {
    mass: f64,
    inertia: Mat3,
    inverse: Mat3,
}

impl Mass {
    pub fn new(mass: f64, inertia: Mat3) -> Result<Self, FlightError> {
        if !(mass.is_finite() && mass > 0.0) {
            return Err(FlightError::Mass(
                "the aircraft has no mass: give its bodies materials or type a mass".to_owned(),
            ));
        }
        let refused = || {
            FlightError::Mass(
                "the aircraft's inertia is not one a body can have: its mass lies on a line or at a point"
                    .to_owned(),
            )
        };
        let largest = inertia
            .iter()
            .flatten()
            .fold(0.0_f64, |m, v| m.max(v.abs()));
        let symmetric =
            (0..3).all(|i| (0..3).all(|j| (inertia[i][j] - inertia[j][i]).abs() <= 1e-9 * largest));
        let [a, b, c] = inertia;
        let determinant = dot(a, cross(b, c));
        let positive =
            a[0] > 0.0 && a[0] * b[1] - a[1] * b[0] > 0.0 && determinant > 1e-12 * largest.powi(3);
        if !(largest.is_finite() && symmetric && positive) {
            return Err(refused());
        }
        // Rows of the inverse of a symmetric matrix.
        let inverse = [cross(b, c), cross(c, a), cross(a, b)].map(|r| scale(r, 1.0 / determinant));
        Ok(Self {
            mass,
            inertia,
            inverse,
        })
    }

    pub fn mass(&self) -> f64 {
        self.mass
    }

    pub fn inertia(&self) -> &Mat3 {
        &self.inertia
    }
}

/// Where the aircraft is and how it moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    /// The centre of mass in the ground's axes (m); the height is `-z`.
    pub position: Vec3,
    pub attitude: Quat,
    /// Over the ground, in body axes (m/s).
    pub velocity: Vec3,
    /// Roll, pitch and yaw rates in body axes (rad/s).
    pub turn: Vec3,
}

impl State {
    pub fn height(&self) -> f64 {
        -self.position[2]
    }

    pub fn is_finite(&self) -> bool {
        self.position
            .iter()
            .chain(&self.attitude.0)
            .chain(&self.velocity)
            .chain(&self.turn)
            .all(|v| v.is_finite())
    }
}

/// The time rates of a state.
#[derive(Clone, Copy, Debug)]
pub struct Rate {
    pub position: Vec3,
    pub attitude: [f64; 4],
    pub velocity: Vec3,
    pub turn: Vec3,
}

/// The rates of `state` under `load` (body axes, about the centre of mass),
/// a gravity of `gravity` m/s² down and the rotors' spin `spin` (kg·m²/s).
pub fn rate(state: &State, mass: &Mass, load: &Load, gravity: f64, spin: Vec3) -> Rate {
    let weight = state.attitude.to_body([0.0, 0.0, gravity]);
    let turn = state.turn;
    let momentum = add(mat_vec(&mass.inertia, turn), spin);
    Rate {
        position: state.attitude.to_ground(state.velocity),
        attitude: state.attitude.rate(turn),
        velocity: sub(
            add_scaled(weight, load.force, 1.0 / mass.mass),
            cross(turn, state.velocity),
        ),
        turn: mat_vec(&mass.inverse, sub(load.moment, cross(turn, momentum))),
    }
}

fn moved(state: &State, rate: &Rate, dt: f64) -> State {
    State {
        position: add_scaled(state.position, rate.position, dt),
        attitude: Quat(std::array::from_fn(|i| {
            state.attitude.0[i] + dt * rate.attitude[i]
        })),
        velocity: add_scaled(state.velocity, rate.velocity, dt),
        turn: add_scaled(state.turn, rate.turn, dt),
    }
}

/// One step of `dt` seconds of the classical fourth-order Runge-Kutta
/// method; `rate_at` gives the rates of a state.
pub fn step(state: &State, dt: f64, rate_at: impl Fn(&State) -> Rate) -> State {
    let k1 = rate_at(state);
    let k2 = rate_at(&moved(state, &k1, 0.5 * dt));
    let k3 = rate_at(&moved(state, &k2, 0.5 * dt));
    let k4 = rate_at(&moved(state, &k3, dt));
    let mean3 = |f: fn(&Rate) -> Vec3| {
        let ends = add(f(&k1), f(&k4));
        scale(add_scaled(ends, add(f(&k2), f(&k3)), 2.0), 1.0 / 6.0)
    };
    let mean = Rate {
        position: mean3(|k| k.position),
        attitude: std::array::from_fn(|i| {
            (k1.attitude[i] + 2.0 * (k2.attitude[i] + k3.attitude[i]) + k4.attitude[i]) / 6.0
        }),
        velocity: mean3(|k| k.velocity),
        turn: mean3(|k| k.turn),
    };
    let mut next = moved(state, &mean, dt);
    next.attitude = next.attitude.normalized();
    next
}
