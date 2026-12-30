// SPDX-License-Identifier: MIT
//! What is asked of the solved sources: their sum, the directions around
//! the box, the power, the shares of the panels and the edges' effect.

use std::f64::consts::PI;

use super::{FrequencyResult, Motion};
use crate::Complex;
use crate::air::{Air, decibels};
use crate::error::{AcousticsError, setup};
use crate::surface::Surface;
use crate::vector::{Vector, add, cross, length, scale, sub, unit};

/// Points around the loudspeaker by angles, at one distance from a place on
/// it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Directions {
    centre: Vector,
    front: Vector,
    right: Vector,
    up: Vector,
    distance: f64,
}

impl Directions {
    /// Around `centre`, m, where 0° is `front` and `up` is about up. Refused
    /// when these are no directions or the same one.
    pub fn new(
        centre: Vector,
        front: Vector,
        up: Vector,
        distance: f64,
    ) -> Result<Self, AcousticsError> {
        let same = "the loudspeaker's front and its upward direction must be two directions";
        let (Some(front), Some(up)) = (unit(front), unit(up)) else {
            return setup(same);
        };
        let aside = cross(front, up);
        let Some(right) = unit(aside).filter(|_| length(aside) > 1e-6) else {
            return setup(same);
        };
        if !(distance > 0.0 && distance.is_finite()) {
            return setup("the listening distance must be over zero");
        }
        Ok(Self {
            centre,
            front,
            right,
            up: cross(right, front),
            distance,
        })
    }

    /// m.
    pub fn distance(&self) -> f64 {
        self.distance
    }

    /// The point straight in front.
    pub fn axis(&self) -> Vector {
        self.at(0.0, 0.0)
    }

    /// The point at so many degrees to the side, positive to the right as
    /// one looks out along the front, and up.
    pub fn at(&self, aside: f64, above: f64) -> Vector {
        let ((s, c), (up, level)) = (aside.to_radians().sin_cos(), above.to_radians().sin_cos());
        let flat = add(scale(self.front, c * level), scale(self.right, s * level));
        let way = add(flat, scale(self.up, up));
        add(self.centre, scale(way, self.distance))
    }

    /// The points of a horizontal circle at such angles (degrees).
    pub fn horizontal(&self, angles: &[f64]) -> Vec<Vector> {
        angles.iter().map(|angle| self.at(*angle, 0.0)).collect()
    }

    /// The points of a vertical circle at such angles (degrees), over 90°
    /// behind the loudspeaker.
    pub fn vertical(&self, angles: &[f64]) -> Vec<Vector> {
        angles.iter().map(|angle| self.at(0.0, *angle)).collect()
    }

    /// The angles of a whole circle from −180° to 180° in about such steps,
    /// 0° among them.
    pub fn circle(step: f64) -> Vec<f64> {
        let steps = (180.0 / step.clamp(0.1, 180.0)).round().max(1.0) as i32;
        (-steps..=steps)
            .map(|at| 180.0 * f64::from(at) / f64::from(steps))
            .collect()
    }
}

/// The pressure of all sources at each point, Pa: each at its own speed
/// (m/s; a panel's modes have theirs already, so 1).
pub fn together(result: &FrequencyResult, speeds: &[Complex]) -> Vec<Complex> {
    let points = result.pressure.first().map_or(0, Vec::len);
    let mut sums = vec![Complex::new(0.0, 0.0); points];
    for (pressure, speed) in result.pressure.iter().zip(speeds) {
        for (sum, p) in sums.iter_mut().zip(pressure) {
            *sum += p * speed;
        }
    }
    sums
}

/// The sound power of all sources together at such speeds, W.
pub fn power(result: &FrequencyResult, speeds: &[Complex]) -> f64 {
    let mut power = 0.0;
    for (row, moving) in result.load.iter().zip(speeds) {
        for (load, sounding) in row.iter().zip(speeds) {
            power += (moving.conj() * sounding * load).re;
        }
    }
    power
}

/// How much louder than a source of the same power that is alike to every
/// side in the open a point at such a distance hears it, dB. With a floor or
/// a wall 3 dB of it are the mirror's, for each one.
pub fn directivity_index(air: &Air, pressure: Complex, distance: f64, power: f64) -> f64 {
    let even = air.density * air.sound_speed * power / (4.0 * PI * distance * distance);
    if even <= 0.0 {
        return 0.0;
    }
    decibels(pressure.norm() / even.sqrt())
}

/// The walls' sound against the drivers', dB: below zero where it is the
/// weaker one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PanelShares {
    /// By panel.
    pub panels: Vec<f64>,
    /// Of all panels together: theirs may add up or cancel.
    pub all: f64,
}

/// The sound of each panel in dB against that of the drivers and the ports
/// together, at one of the points or, without one, in the power to every
/// side. `drivers` and `panels` are the places of the sources.
pub fn panel_shares(
    result: &FrequencyResult,
    speeds: &[Complex],
    drivers: &[usize],
    panels: &[usize],
    point: Option<usize>,
) -> PanelShares {
    let size = |some: &[usize]| -> f64 {
        let none = Complex::new(0.0, 0.0);
        let own: Vec<Complex> = speeds
            .iter()
            .enumerate()
            .map(|(source, speed)| if some.contains(&source) { *speed } else { none })
            .collect();
        match point {
            Some(point) => together(result, &own).get(point).map_or(0.0, |p| p.norm()),
            None => power(result, &own).max(0.0).sqrt(),
        }
    };
    let whole = size(drivers);
    let share = |some: &[usize]| {
        if whole > 0.0 {
            decibels(size(some) / whole)
        } else {
            0.0
        }
    };
    PanelShares {
        panels: panels.iter().map(|panel| share(&[*panel])).collect(),
        all: share(panels),
    }
}

/// The pressure a source gives at each point when it sits in an endless flat
/// baffle instead of the box, Pa for the speeds it is solved with: Rayleigh's
/// integral, `jωρ/2π ∫ v e^{−jkr}/r dS`. `at` is the frequency's place among
/// the problem's (a panel's speeds go by it). A point behind the baffle hears
/// nothing of it; ask for points in front.
pub fn baffled(
    air: &Air,
    surface: &Surface,
    source: &Motion,
    frequency: f64,
    at: usize,
    points: &[Vector],
) -> Vec<Complex> {
    // The source's own faces, as fine as the elements would be.
    let own: Vec<usize> = (0..surface.triangles.len())
        .filter(|triangle| source.groups().contains(&surface.groups[*triangle]))
        .collect();
    let faces = Surface {
        nodes: surface.nodes.clone(),
        triangles: own.iter().map(|t| surface.triangles[*t]).collect(),
        groups: own.iter().map(|t| surface.groups[*t]).collect(),
    }
    .refined(air.wavelength(frequency) / 12.0);
    let k = air.wave_number(frequency);
    let rate = Complex::new(0.0, frequency * air.density);
    let speeds = source.speeds(&faces, at);
    let pushes: Vec<(Vector, Complex)> = speeds
        .iter()
        .enumerate()
        .map(|(t, v)| (faces.centroid(t), rate * v * (0.5 * length(faces.cross(t)))))
        .collect();
    points
        .iter()
        .map(|point| {
            pushes
                .iter()
                .map(|(place, push)| {
                    let r = length(sub(*point, *place));
                    push * Complex::from_polar(1.0 / r, -k * r)
                })
                .sum()
        })
        .collect()
}

/// What the box makes of a source at each point: its pressure on the box
/// over its pressure in an endless baffle ([`baffled`]). It is the effect of
/// the edges alone, −6 dB in the lowest bass, and laid on a curve measured
/// in such a baffle it gives the driver's on this box.
pub fn box_effect(on_box: &[Complex], in_baffle: &[Complex]) -> Vec<Complex> {
    let none = Complex::new(0.0, 0.0);
    on_box
        .iter()
        .zip(in_baffle)
        .map(|(on_box, in_baffle)| {
            if *in_baffle == none {
                none
            } else {
                on_box / in_baffle
            }
        })
        .collect()
}

/// The angles to the left and to the right within which the level stays
/// within 6 dB of the one at 0°; none on a side where it always does.
/// `angles` ascend over 0°.
pub fn coverage(angles: &[f64], levels: &[f64]) -> [Option<f64>; 2] {
    let both: Vec<(f64, f64)> = angles.iter().copied().zip(levels.iter().copied()).collect();
    let after = both.partition_point(|(angle, _)| *angle < 0.0);
    let front = match (after.checked_sub(1).map(|at| both[at]), both.get(after)) {
        (_, Some((angle, level))) if *angle == 0.0 => *level,
        (Some((a, low)), Some((b, high))) => low - a / (b - a) * (high - low),
        _ => return [None, None],
    };
    let limit = front - decibels(2.0);
    [
        falls(both[..after].iter().rev(), front, limit),
        falls(both[after..].iter(), front, limit),
    ]
}

/// The angle at which the levels first fall under `limit`, from `front` at
/// 0° on.
fn falls<'a>(side: impl Iterator<Item = &'a (f64, f64)>, front: f64, limit: f64) -> Option<f64> {
    let mut last = (0.0, front);
    for &(angle, level) in side {
        if level < limit {
            let share = (last.1 - limit) / (last.1 - level);
            return Some(last.0 + share * (angle - last.0));
        }
        last = (angle, level);
    }
    None
}
