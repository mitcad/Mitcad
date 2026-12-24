// SPDX-License-Identifier: MIT
//! A propeller's load along its blades for a strength analysis: for each
//! blade strips along the radius, each with its force at the quarter chord
//! and its moment, in the design's millimeters and newtons. The strips'
//! forces add up to the thrust and their moments about the axis to the
//! torque.

use mitcad_vec3::{self as v3, Vec3};
use serde::{Deserialize, Serialize};

use crate::reader::BladeReading;
use crate::rotor::Performance;

/// The strips of one blade.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BladeLoad {
    /// A point on the axis.
    pub origin: Vec3,
    /// From the axis along the blade (unit).
    pub direction: Vec3,
    /// By rising radius, without gaps.
    pub strips: Vec<LoadStrip>,
}

/// A strip of a blade and what acts on it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoadStrip {
    /// Its inner and outer radius, mm.
    pub from: f64,
    pub to: f64,
    /// Where the force acts, mm.
    pub point: Vec3,
    /// N.
    pub force: Vec3,
    /// N·mm.
    pub moment: Vec3,
}

/// The strips of every blade at a performance of the propeller read.
pub fn blade_loads(reading: &BladeReading, performance: &Performance) -> Vec<BladeLoad> {
    const MM: f64 = 1000.0;
    let thrust = reading.thrust_direction;
    let (turning, blades) = (reading.rotation_axis, reading.azimuths.len());
    (0..blades)
        .map(|blade| {
            let strips = performance
                .rings
                .iter()
                .map(|ring| {
                    let radius = MM * ring.radius();
                    let (point, outward) = reading.quarter_chord(blade, radius);
                    // The blade's way, and the turn that lifts its leading
                    // edge toward the thrust.
                    let ahead = v3::cross(turning, outward);
                    let lifting = v3::cross(ahead, thrust);
                    LoadStrip {
                        from: MM * ring.from,
                        to: MM * ring.to,
                        point,
                        force: v3::combine(
                            thrust,
                            ring.axial * ring.length(),
                            ahead,
                            -ring.tangential * ring.length(),
                        ),
                        moment: v3::scale(lifting, MM * ring.moment * ring.length()),
                    }
                })
                .collect();
            BladeLoad {
                origin: reading.axis.origin,
                direction: reading.blade_direction(blade),
                strips,
            }
        })
        .collect()
}
