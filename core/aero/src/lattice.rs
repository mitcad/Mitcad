// SPDX-License-Identifier: MIT
//! The vortex lattice: horseshoe vortices on flat panels, their bound legs
//! on each panel's quarter chord, the flow held along the panel at its
//! three-quarter chord (Katz and Plotkin, "Low-Speed Aerodynamics", 2nd
//! ed., Cambridge 2001; Bertin and Smith, "Aerodynamics for Engineers").
//!
//! The legs trail along the aircraft's own x axis, not along the wind, so
//! the matrix belongs to the aircraft alone: it is factorised once, and
//! every speed, angle, turning rate, twist and control deflection is a sum
//! of its solutions for unit motions and unit turns of single strips.

use std::f64::consts::PI;

use mitcad_vec3::{Vec3, add, add_scaled, combine, cross, dot, scale, sub};

use crate::control::{Control, Stage};
use crate::dense::Factors;
use crate::error::AeroError;
use crate::horseshoe::horseshoe;
use crate::surface::{ControlSurface, Division, Strip, Surface, is_line};

/// The way the wake trails.
pub const AFT: Vec3 = [1.0, 0.0, 0.0];
/// The unit motions: the air's velocity along each axis and the aircraft's
/// turning rate about each.
const MOTIONS: usize = 6;
/// A vortex leg passing another surface has a core of this share of its
/// strip's width: a sheet seen as single lines would throw a tail strip
/// that lies in it about.
const CORE: f64 = 0.5;

/// How the aircraft moves.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Motion {
    /// The air's velocity at `about`, seen from the aircraft (m/s).
    pub velocity: Vec3,
    /// The aircraft's turning rate (rad/s), right-handed about the axes.
    pub turn: Vec3,
    /// The point the turning rate is about.
    pub about: Vec3,
}

impl Motion {
    /// Flight at `speed` with an angle of attack and a sideslip (positive
    /// from the right), without turning.
    pub fn straight(speed: f64, alpha: f64, sideslip: f64) -> Self {
        let (sin_a, cos_a) = alpha.sin_cos();
        let (sin_b, cos_b) = sideslip.sin_cos();
        Self {
            velocity: scale([cos_a * cos_b, -sin_b, sin_a * cos_b], speed),
            ..Self::default()
        }
    }

    /// The air's velocity at a point.
    pub fn at(&self, point: Vec3) -> Vec3 {
        sub(self.velocity, cross(self.turn, sub(point, self.about)))
    }

    /// The unit motions' shares, the turning rate about the origin.
    fn shares(&self) -> [f64; MOTIONS] {
        let v = add(self.velocity, cross(self.turn, self.about));
        let [p, q, r] = self.turn;
        [v[0], v[1], v[2], p, q, r]
    }
}

/// The `k`th unit motion's air velocity at a point.
fn unit_motion(k: usize, point: Vec3) -> Vec3 {
    let mut axis = [0.0; 3];
    axis[k % 3] = 1.0;
    if k < 3 {
        axis
    } else {
        scale(cross(axis, point), -1.0)
    }
}

struct Panel {
    strip: usize,
    a: Vec3,
    b: Vec3,
}

/// The aircraft's strips with their effect on each other.
pub struct Lattice {
    strips: Vec<Strip>,
    panels: Vec<Panel>,
    /// The panels' circulations for the unit motions and the strips' unit
    /// turns, panel by panel.
    response: Vec<f64>,
    /// The same summed over each strip.
    strip_response: Vec<f64>,
    /// The wake's velocity along strip `i`'s `up` far behind the aircraft by
    /// a circulation of 1 m²/s on strip `j`, row by row.
    far: Vec<f64>,
}

/// The strips' state: their circulations and the forces on them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StripLoads {
    /// m²/s.
    pub circulation: Vec<f64>,
    /// Without the drag along the wind (N).
    pub force: Vec<Vec3>,
    /// About the origin (N·m).
    pub moment: Vec<Vec3>,
}

impl Lattice {
    /// The lattice of the surfaces, each divided by `division`.
    pub fn new(
        surfaces: &[Surface],
        controls: &[ControlSurface],
        division: &dyn Fn(&Surface) -> Division,
        control: &Control,
    ) -> Result<Self, AeroError> {
        if surfaces.is_empty() {
            return Err(AeroError::Input("the aircraft has no wing".to_owned()));
        }
        let mut strips = Vec::new();
        let mut panels = Vec::new();
        let mut points = Vec::new();
        for (index, surface) in surfaces.iter().enumerate() {
            let division = division(surface);
            let own = surface.strips(index, division.strips, controls)?;
            let count = division.panels.max(1);
            for strip in own {
                let [a, b] = strip.ends;
                if !is_line(a, b) {
                    return Err(AeroError::Input(format!(
                        "{}: a strip has no width",
                        surface.name
                    )));
                }
                let [ca, cb] = strip.end_chords;
                let t = strip.control_place;
                let quarter = combine(a, 1.0 - t, b, t);
                let chord = ca + t * (cb - ca);
                for k in 0..count {
                    // From the quarter chord to the panel's own.
                    let bound = (k as f64 + 0.25) / count as f64 - 0.25;
                    let point = (k as f64 + 0.75) / count as f64 - 0.25;
                    panels.push(Panel {
                        strip: strips.len(),
                        a: add_scaled(a, AFT, bound * ca),
                        b: add_scaled(b, AFT, bound * cb),
                    });
                    points.push(add_scaled(quarter, AFT, point * chord));
                }
                strips.push(strip);
            }
        }
        let n = panels.len();
        let mut rows = Vec::with_capacity(n * n);
        for (i, &point) in points.iter().enumerate() {
            if i % 16 == 0 {
                control.check()?;
                control.report(Stage::Lattice, 0.3 * i as f64 / n as f64);
            }
            let own = &strips[panels[i].strip];
            rows.extend(panels.iter().map(|p| {
                let other = &strips[p.strip];
                let core = core_of(own, other);
                dot(horseshoe(point, p.a, p.b, AFT, core), own.up)
            }));
        }
        let factors = Factors::new(n, rows, control)?;
        control.report(Stage::Lattice, 0.7);
        let columns = MOTIONS + strips.len();
        let mut response = vec![0.0; n * columns];
        for c in 0..columns {
            control.check()?;
            let right: Vec<f64> = panels
                .iter()
                .zip(&points)
                .map(|(panel, &point)| {
                    if c < MOTIONS {
                        -dot(unit_motion(c, point), strips[panel.strip].up)
                    } else if panel.strip == c - MOTIONS {
                        -1.0
                    } else {
                        0.0
                    }
                })
                .collect();
            for (i, value) in factors.solve(&right).into_iter().enumerate() {
                response[i * columns + c] = value;
            }
        }
        let mut strip_response = vec![0.0; strips.len() * columns];
        for (panel, row) in panels.iter().zip(response.chunks_exact(columns)) {
            let sum = &mut strip_response[panel.strip * columns..(panel.strip + 1) * columns];
            for (total, value) in sum.iter_mut().zip(row) {
                *total += value;
            }
        }
        let far = far_field(&strips);
        control.report(Stage::Lattice, 1.0);
        Ok(Self {
            strips,
            panels,
            response,
            strip_response,
            far,
        })
    }

    pub fn strips(&self) -> &[Strip] {
        &self.strips
    }

    /// The point of a strip's quarter-chord line beside its control points.
    pub fn place(&self, strip: usize) -> Vec3 {
        let s = &self.strips[strip];
        combine(s.ends[0], 1.0 - s.control_place, s.ends[1], s.control_place)
    }

    /// The air's velocity across a twisted strip's chord line over that
    /// across the untwisted one: what turns the flow at its panels.
    pub fn twist_wash(&self, strip: usize, motion: &Motion) -> f64 {
        let s = &self.strips[strip];
        let wind = motion.at(self.place(strip));
        let (sin, cos) = s.twist.sin_cos();
        dot(wind, s.up) * (cos - 1.0) + dot(wind, AFT) * sin
    }

    fn sums(&self, table: &[f64], motion: &Motion, wash: &[f64]) -> Vec<f64> {
        let shares = motion.shares();
        table
            .chunks_exact(MOTIONS + self.strips.len())
            .map(|row| {
                let (by_motion, by_turn) = row.split_at(MOTIONS);
                let sum = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
                sum(by_motion, &shares) + sum(by_turn, wash)
            })
            .collect()
    }

    /// The strips' circulations (m²/s) in a motion, with a velocity `wash`
    /// (m/s) across each strip's panels beside the motion's own.
    pub fn circulation(&self, motion: &Motion, wash: &[f64]) -> Vec<f64> {
        self.sums(&self.strip_response, motion, wash)
    }

    /// What strip `j`'s wash of 1 m/s changes in strip `i`'s circulation.
    pub fn turn_response(&self, i: usize, j: usize) -> f64 {
        self.strip_response[i * (MOTIONS + self.strips.len()) + MOTIONS + j]
    }

    /// The forces on the strips' bound legs, `ρ V × Γ`, in air of
    /// `density`. The induced drag is not in them: it comes from the far
    /// field ([`Lattice::induced_drag`]).
    pub fn loads(&self, motion: &Motion, wash: &[f64], density: f64) -> StripLoads {
        let count = self.strips.len();
        let mut loads = StripLoads {
            circulation: vec![0.0; count],
            force: vec![[0.0; 3]; count],
            moment: vec![[0.0; 3]; count],
        };
        let circulations = self.sums(&self.response, motion, wash);
        for (panel, circulation) in self.panels.iter().zip(circulations) {
            let middle = combine(panel.a, 0.5, panel.b, 0.5);
            let force = scale(
                cross(motion.at(middle), sub(panel.b, panel.a)),
                density * circulation,
            );
            let i = panel.strip;
            loads.circulation[i] += circulation;
            loads.force[i] = add(loads.force[i], force);
            loads.moment[i] = add(loads.moment[i], cross(middle, force));
        }
        loads
    }

    /// Each strip's induced drag (N), from the wake's velocity far behind
    /// the aircraft (Trefftz' plane). Their sum is the aircraft's; a single
    /// surface's share of it is not its own drag.
    pub fn induced_drag(&self, circulation: &[f64], density: f64) -> Vec<f64> {
        let n = self.strips.len();
        self.strips
            .iter()
            .enumerate()
            .map(|(i, strip)| {
                let wash: f64 = self.far[i * n..(i + 1) * n]
                    .iter()
                    .zip(circulation)
                    .map(|(w, g)| w * g)
                    .sum();
                -0.5 * density * circulation[i] * wash * strip.width
            })
            .collect()
    }

    /// The velocity (m/s) at each strip's [`Lattice::place`] by a horseshoe
    /// vortex of 1 m²/s on each strip's quarter chord, row by row: the
    /// downwash of a lifting line with several surfaces, for the test
    /// flight (mitcad#6077).
    pub fn influence(&self) -> Vec<Vec3> {
        let n = self.strips.len();
        let mut list = Vec::with_capacity(n * n);
        for (i, own) in self.strips.iter().enumerate() {
            let place = self.place(i);
            list.extend(
                self.strips
                    .iter()
                    .map(|s| horseshoe(place, s.ends[0], s.ends[1], AFT, core_of(own, s))),
            );
        }
        list
    }
}

/// The core of `other`'s vortices seen from `own`: none on one surface.
fn core_of(own: &Strip, other: &Strip) -> f64 {
    if own.surface == other.surface {
        0.0
    } else {
        CORE * other.width
    }
}

/// The wake's velocities far behind the aircraft: each strip leaves two
/// straight vortices, against x from its first end and along x from its
/// second.
fn far_field(strips: &[Strip]) -> Vec<f64> {
    let mut far = Vec::with_capacity(strips.len() * strips.len());
    for own in strips {
        let t = own.control_place;
        let place = combine(own.ends[0], 1.0 - t, own.ends[1], t);
        far.extend(strips.iter().map(|other| {
            let core = core_of(own, other);
            let line = |from: Vec3| {
                let r = [0.0, place[1] - from[1], place[2] - from[2]];
                scale(cross(AFT, r), 1.0 / (2.0 * PI * (dot(r, r) + core * core)))
            };
            dot(sub(line(other.ends[1]), line(other.ends[0])), own.up)
        }));
    }
    far
}
