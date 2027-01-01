// SPDX-License-Identifier: MIT
//! A blower's spiral read off its housing (mitcad#8138): the tongue, which way
//! the spiral grows (the way the wheel has to turn), its smallest section
//! beside the tongue, its width along the axis and its outlet.
//!
//! Rays from the wheel's outlet meet the spiral's wall at a distance that
//! grows round the axis and falls back at the tongue. Lengths are in the
//! points' own unit.

use std::f64::consts::TAU;

use mitcad_vec3::{self as v3, Vec3};

use crate::blower::Spiral;
use crate::control::Control;
use crate::error::PumpError;
use crate::ring_cut::{Body, SpinFrame};

/// The rays round the axis.
const RAYS: usize = 720;
/// The least fall of the wall's distance at a tongue.
const FALL: f64 = 1.08;
/// The steps along the outlet that look for its end.
const STEPS: usize = 60;

/// A spiral as read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpiralReading {
    pub spiral: Spiral,
    /// What the wheel turns about by the right-hand rule to blow along the
    /// spiral (unit).
    pub rotation_axis: Vec3,
    /// The direction out of the outlet (unit).
    pub outlet_direction: Vec3,
    /// Where the housing's two walls beside the wheel stand along the frame's
    /// axis, the lower first.
    pub walls: [f64; 2],
}

/// The distance along a ray (unit direction) at which it first meets the
/// bodies' surfaces.
fn hit(bodies: &[Body], origin: Vec3, direction: Vec3) -> Option<f64> {
    let mut nearest: Option<f64> = None;
    for body in bodies {
        for t in &body.triangles {
            let [a, b, c] = t.map(|i| body.points[i as usize]);
            let (e1, e2) = (v3::sub(b, a), v3::sub(c, a));
            let p = v3::cross(direction, e2);
            let determinant = v3::dot(e1, p);
            if determinant == 0.0 {
                continue;
            }
            let s = v3::sub(origin, a);
            let u = v3::dot(s, p) / determinant;
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let q = v3::cross(s, e1);
            let v = v3::dot(direction, q) / determinant;
            if v < 0.0 || u + v > 1.0 {
                continue;
            }
            let distance = v3::dot(e2, q) / determinant;
            if distance > 0.0 && nearest.is_none_or(|known| distance < known) {
                nearest = Some(distance);
            }
        }
    }
    nearest
}

/// Reads the spiral round a wheel whose blades end at `radius`, their middle
/// at `height` along the frame's axis. None when no wall stands round the
/// wheel; refused in words when the walls are no spiral.
pub fn read_spiral(
    housing: &[Body],
    frame: &SpinFrame,
    radius: f64,
    height: f64,
    control: &Control,
) -> Result<Option<SpiralReading>, PumpError> {
    let refuse = |text: &str| Err(PumpError::Value(text.to_owned()));
    let from = 1.001 * radius;
    let angle = |i: usize| TAU * (i as f64 + 0.283) / RAYS as f64;
    let mut walls: Vec<Option<f64>> = Vec::with_capacity(RAYS);
    for i in 0..RAYS {
        control.check()?;
        let direction = frame.outward(angle(i));
        let distance = hit(housing, frame.point(from, angle(i), height), direction);
        walls.push(distance.map(|distance| from + distance));
    }
    let met = walls.iter().flatten().count();
    if met < RAYS / 2 {
        return Ok(None);
    }
    // A ray that leaves through the outlet counts as far as the farthest
    // wall: the way to it is no step.
    let farthest = walls.iter().flatten().copied().fold(0.0, f64::max);
    let far = |i: usize| walls[i % RAYS].unwrap_or(farthest);
    // The largest step between two neighboring rays: at the tongue.
    let step = |i: usize| (far(i) / far(i + 1)).ln();
    let Some(at) = (0..RAYS).max_by(|&a, &b| step(a).abs().total_cmp(&step(b).abs())) else {
        return Ok(None);
    };
    if step(at).abs() < FALL.ln() {
        return refuse("the housing round the wheel is no spiral: its wall has no tongue");
    }
    let grows = step(at) > 0.0;
    // The ray that meets the tongue, and the others from it as the spiral
    // grows.
    let tongue = if grows { at + 1 } else { at } % RAYS;
    let after = |k: usize| {
        if grows {
            (tongue + k) % RAYS
        } else {
            (tongue + RAYS - k) % RAYS
        }
    };
    let place = |i: usize| walls[i].map(|wall| frame.point(wall, angle(i), height));
    let Some(edge) = place(tongue) else {
        return refuse("the spiral's tongue was not found");
    };
    let nearest = (RAYS / 2..RAYS)
        .filter_map(|k| place(after(k)))
        .map(|p| (v3::distance(p, edge), p))
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let Some((across, opposite)) = nearest else {
        return refuse("the spiral's end was not found");
    };
    // The housing's free width beside the wheel, half a turn from the tongue.
    let half = after(RAYS / 2);
    let beside = frame.point(0.5 * (from + far(half)), angle(half), height);
    let (up, down) = (frame.z, v3::scale(frame.z, -1.0));
    let (Some(above), Some(below)) = (hit(housing, beside, up), hit(housing, beside, down)) else {
        return refuse("the housing is open beside the wheel: its lid is missing");
    };
    let width = above + below;
    // Out of the outlet: across the smallest section, on with the rotation.
    let sideways = v3::scale(v3::sub(opposite, edge), 1.0 / across);
    let mut outward = v3::cross(frame.z, sideways);
    let on = v3::scale(frame.around(angle(tongue)), if grows { 1.0 } else { -1.0 });
    if v3::dot(outward, on) < 0.0 {
        outward = v3::scale(outward, -1.0);
    }
    // Nearer the wall: past the tongue its thickness is taken off the way
    // across.
    let start = v3::add_scaled(edge, v3::sub(opposite, edge), 0.75);
    let (mut throat, mut outlet, mut length) = (across * width, across * width, 0.0);
    // The first and the last middle between the outlet's two walls.
    let mut middles: Option<(Vec3, Vec3)> = None;
    // How far along the last section lies, and its ways to the two walls.
    let mut known: Option<[f64; 3]> = None;
    for i in 1..=STEPS {
        control.check()?;
        let along = 2.0 * farthest * i as f64 / STEPS as f64;
        let at = v3::add_scaled(start, outward, along);
        let walls = [sideways, v3::scale(sideways, -1.0), up, down]
            .map(|direction| hit(housing, at, direction));
        let [Some(a), Some(b), Some(c), Some(d)] = walls else {
            break;
        };
        // Past the end of one of the outlet's walls the way across goes on to
        // what stands outside, such as an ear: no wall opens by more than 45
        // degrees.
        if known.is_some_and(|[before, one, other]| f64::max(a - one, b - other) > along - before) {
            continue;
        }
        known = Some([along, a, b]);
        outlet = (a + b) * (c + d);
        throat = f64::min(throat, outlet);
        length = along;
        // Before the tongue the way across goes on past it, through the spiral.
        if a + b < 1.5 * across {
            let middle = v3::add_scaled(at, sideways, 0.5 * (a - b));
            middles = Some((middles.map_or(middle, |(first, _)| first), middle));
        }
    }
    // The outlet's walls tell where it blows. The smallest section does not: the
    // spiral still grows there, which turns the shortest way across it.
    let outlet_direction = middles
        .and_then(|(first, last)| v3::unit(v3::sub(last, first)))
        .unwrap_or(outward);
    Ok(Some(SpiralReading {
        spiral: Spiral {
            throat,
            base_diameter: 2.0 * far(tongue),
            width,
            outlet,
            length: length.max(farthest / STEPS as f64),
        },
        rotation_axis: v3::scale(frame.z, if grows { 1.0 } else { -1.0 }),
        outlet_direction,
        walls: [height - below, height + above],
    }))
}
