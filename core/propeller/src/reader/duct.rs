// SPDX-License-Identifier: MIT
//! What a fan's rotor runs in, read off its housing's triangulation
//! (mitcad#8138): the duct's radius beside the blades' tips, its rounding at
//! the inlet, the free area of its outlet, and the vanes or struts in it.
//!
//! Planes across the axis cut the housing. From the axis a ray meets in each
//! the core (a motor's mount, a cone), then free air, then the duct's wall;
//! where it meets a vane it is passed over.

use std::f64::consts::PI;

use mitcad_airfoil::Outline;
use mitcad_airfoil::cut::{cut, refine, weld};
use mitcad_vec3::{self as v3, Vec3};

use super::{BladeReading, Turned, across};
use crate::control::{Control, PropellerError, refused};

/// The rays of a plane.
const RAYS: usize = 144;
/// The planes that look for the duct's ends.
const PLANES: usize = 60;
/// The share of the rays that must meet a wall where there is a duct: a slot
/// for wires may let some through.
const WALLED: f64 = 0.75;
/// An inlet's loss by the pressure of the speed behind it, over the radius of
/// its rounding by the duct's diameter: Idelchik, "Handbook of Hydraulic
/// Resistance", entrances with a rounded edge in a wall.
const ROUNDED: [(f64, f64); 7] = [
    (0.0, 0.5),
    (0.02, 0.36),
    (0.04, 0.26),
    (0.06, 0.2),
    (0.08, 0.15),
    (0.12, 0.09),
    (0.2, 0.03),
];

/// A row of vanes or struts, at the middle of the duct.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VanesReading {
    pub count: usize,
    /// mm.
    pub chord: f64,
    /// By the chord.
    pub thickness: f64,
    /// Behind the rotor, as the air goes.
    pub behind: bool,
}

/// The duct round a rotor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DuctReading {
    /// Beside the blades' tips, mm.
    pub radius: f64,
    /// The free area of the outlet, mm².
    pub outlet: f64,
    /// The inlet's loss by the pressure of the speed at the rotor.
    pub inlet: f64,
    pub vanes: Option<VanesReading>,
}

/// The housing cut by a plane across the axis.
struct Plane {
    loops: Vec<Vec<Vec3>>,
}

impl Plane {
    /// The free stretch of a ray that holds the radius `at`: from the core
    /// (0: none) to the wall (none: no wall). None where `at` lies in
    /// material.
    fn free(&self, angle: f64, at: f64) -> Option<(f64, Option<f64>)> {
        let (s, c) = angle.sin_cos();
        let (mut core, mut wall, mut outside) = (0.0_f64, None::<f64>, 0);
        for points in &self.loops {
            for (i, a) in points.iter().enumerate() {
                let b = points[(i + 1) % points.len()];
                let (from, to) = (c * a[1] - s * a[0], c * b[1] - s * b[0]);
                if (from < 0.0) == (to < 0.0) {
                    continue;
                }
                let t = from / (from - to);
                let radius = c * (a[0] + t * (b[0] - a[0])) + s * (a[1] + t * (b[1] - a[1]));
                if radius > at {
                    outside += 1;
                    wall = Some(wall.map_or(radius, |known| known.min(radius)));
                } else if radius > 0.0 {
                    core = core.max(radius);
                }
            }
        }
        (outside % 2 == 0).then_some((core, wall))
    }

    /// The free stretches of all rays that are not in a vane.
    fn stretches(&self, at: f64) -> Vec<(f64, Option<f64>)> {
        (0..RAYS)
            // Off the middle, so that no ray runs along an edge.
            .filter_map(|i| self.free(2.0 * PI * (i as f64 + 0.317) / RAYS as f64, at))
            .collect()
    }

    /// The wall's radius: three quarters of the rays meet it no farther out,
    /// so that a facet's middle does not count and a slot neither. None where
    /// there is no wall all round.
    fn wall(&self, at: f64) -> Option<f64> {
        let stretches = self.stretches(at);
        let mut walls: Vec<f64> = stretches.iter().filter_map(|(_, wall)| *wall).collect();
        if walls.is_empty() || (walls.len() as f64) < WALLED * stretches.len() as f64 {
            return None;
        }
        walls.sort_by(f64::total_cmp);
        Some(walls[(3 * walls.len() / 4).min(walls.len() - 1)])
    }

    /// The free area round the axis, where a wall is.
    fn area(&self, at: f64) -> f64 {
        let squares: Vec<f64> = self
            .stretches(at)
            .iter()
            .filter_map(|(core, wall)| wall.map(|wall| wall * wall - core * core))
            .collect();
        PI * squares.iter().sum::<f64>() / squares.len().max(1) as f64
    }
}

/// The housing about the rotor's axis, its third coordinate growing with the
/// air.
struct Housing {
    body: Turned,
    /// A radius in the free air of the duct.
    at: f64,
}

impl Housing {
    fn plane(&self, height: f64) -> Plane {
        Plane {
            loops: cut(&self.body.points, &self.body.triangles, &|p| p[2] - height).closed,
        }
    }

    /// The last height with a wall from `inside`, where one is, toward `end`.
    fn end(&self, inside: f64, end: f64, control: &Control) -> Result<f64, PropellerError> {
        let step = (end - inside) / PLANES as f64;
        let mut last = inside;
        for i in 1..PLANES {
            control.check()?;
            let height = inside + step * i as f64;
            if self.plane(height).wall(self.at).is_none() {
                break;
            }
            last = height;
        }
        let mut open = last + step;
        for _ in 0..8 {
            let middle = 0.5 * (last + open);
            if self.plane(middle).wall(self.at).is_some() {
                last = middle;
            } else {
                open = middle;
            }
        }
        Ok(last)
    }

    /// The vanes or struts between two heights, those behind the rotor's tips
    /// at `tips` before the others.
    fn vanes(&self, from: f64, to: f64, tips: f64) -> Result<Option<VanesReading>, PropellerError> {
        let mut rows: [Vec<(f64, f64)>; 2] = [Vec::new(), Vec::new()];
        for found in self.body.loops(self.at)? {
            let count = found.points.len() as f64;
            let height = found.points.iter().map(|p| p[1]).sum::<f64>() / count;
            if found.whole || height < from || height > to {
                continue;
            }
            let read = match Outline::from_loop(&found.points, false) {
                Ok((outline, place)) => (place.chord, outline.thickness().min(1.0)),
                // Too plain for a section: a strut as long as it is wide.
                Err(_) => (found.width(), 1.0),
            };
            rows[usize::from(height <= tips)].push(read);
        }
        let behind = !rows[0].is_empty();
        let row = &rows[usize::from(!behind)];
        if row.is_empty() {
            return Ok(None);
        }
        let mean =
            |value: fn(&(f64, f64)) -> f64| row.iter().map(value).sum::<f64>() / row.len() as f64;
        Ok(Some(VanesReading {
            count: row.len(),
            chord: mean(|r| r.0),
            thickness: mean(|r| r.1),
            behind,
        }))
    }
}

/// The inlet's loss for a rounding by the duct's diameter.
fn inlet_loss(rounding: f64) -> f64 {
    let above = ROUNDED
        .partition_point(|row| row.0 < rounding)
        .clamp(1, ROUNDED.len() - 1);
    let (a, b) = (ROUNDED[above - 1], ROUNDED[above]);
    a.1 + (b.1 - a.1) * ((rounding - a.0) / (b.0 - a.0)).clamp(0.0, 1.0)
}

/// The duct that closed triangulated bodies, the rotor not among them, make
/// round a rotor read; none when no wall stands round the blades' tips.
pub fn read_duct(
    points: &[Vec3],
    triangles: &[[u32; 3]],
    blades: &BladeReading,
    control: &Control,
) -> Result<Option<DuctReading>, PropellerError> {
    let Some(tip) = blades.stations.last() else {
        return Ok(None);
    };
    if points.is_empty() || triangles.is_empty() {
        return Ok(None);
    }
    let direction = blades.axis.direction;
    let (e1, e2) = across(direction);
    // The air goes against the thrust.
    let along = if v3::dot(blades.thrust_direction, direction) > 0.0 {
        -1.0
    } else {
        1.0
    };
    let turned: Vec<Vec3> = points
        .iter()
        .map(|&p| {
            let q = v3::sub(p, blades.axis.origin);
            [
                v3::dot(q, e1),
                v3::dot(q, e2),
                along * v3::dot(q, direction),
            ]
        })
        .collect();
    let radius = turned.iter().map(|p| p[0].hypot(p[1])).fold(0.0, f64::max);
    let (mut points, triangles) = weld(&turned, triangles, 1e-7 * radius);
    let triangles = refine(&mut points, triangles, radius / 30.0);
    let (first, last) = points
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), p| {
            (low.min(p[2]), high.max(p[2]))
        });
    let housing = Housing {
        body: Turned {
            points,
            triangles,
            radius,
            used_as: super::RotorUse::Fan,
        },
        at: (0.5 * (blades.radius.powi(2) + blades.blade_start.powi(2))).sqrt(),
    };
    // The middle of the tip's chord.
    let tips = along * tip.height + 0.25 * tip.chord * tip.twist.sin();
    if !(first < tips && tips < last) {
        return Ok(None);
    }
    let Some(wall) = housing.plane(tips).wall(housing.at) else {
        return Ok(None);
    };
    let outside = blades.ring.map_or(blades.radius, |ring| ring.outer);
    if wall <= outside {
        return refused("the rotor touches its housing");
    }
    let outlet = housing.end(tips, last, control)?;
    let inlet = housing.end(tips, first, control)?;
    let opening = housing.plane(inlet).wall(housing.at).unwrap_or(wall);
    Ok(Some(DuctReading {
        radius: wall,
        outlet: housing.plane(outlet).area(housing.at),
        inlet: inlet_loss((opening - wall).max(0.0) / (2.0 * wall)),
        vanes: housing.vanes(inlet, outlet, tips)?,
    }))
}
