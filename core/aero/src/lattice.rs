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
//!
//! **In a sideslip** a wing's lift rolls it, also without dihedral: the
//! vortices that run along the chords from the bound legs to the trailing
//! edge meet the air from the side and carry a force, and the wake, which
//! goes with the air, turns to one side and takes about half of it back
//! (M. Queijo, NACA Report 1269, 1956). The first is in [`Lattice::loads`].
//! The second is the change of the wake's velocity as it turns, by the
//! tangent of the sideslip and only on the wake's own surface: up to 15° it
//! stays within 1 % of a wake that lies along the air.

use std::f64::consts::PI;

use mitcad_vec3::{Vec3, add, add_scaled, combine, cross, dot, scale, sub};

use crate::control::{Control, Stage};
use crate::dense::Factors;
use crate::error::AeroError;
use crate::horseshoe::{blown, horseshoe};
use crate::junction::Junctions;
use crate::surface::{ControlSurface, Division, Strip, Surface, is_line};

/// The way the wake trails.
pub const AFT: Vec3 = [1.0, 0.0, 0.0];
/// The unit motions: the air's velocity along each axis and the aircraft's
/// turning rate about each.
const MOTIONS: usize = 6;
/// A vortex leg passing another surface has a core of this share of its
/// strip's width: a sheet seen as single lines would throw a tail strip
/// that lies in it about. Where one surface stands on the other there is
/// none ([`crate::junction`]).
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

/// The trailing edge behind the `k`th end of a strip.
fn trailing_edge(strip: &Strip, k: usize) -> Vec3 {
    add_scaled(strip.ends[k], AFT, 0.75 * strip.end_chords[k])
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
    /// What a circulation of 1 m²/s on strip `j` changes in panel `i`'s as
    /// its wake turns to the side by 45°, by the turn's tangent, row by row.
    aside: Vec<f64>,
    /// The same summed over each strip.
    strip_aside: Vec<f64>,
    /// The wake's velocity along strip `i`'s `up` far behind the aircraft by
    /// a circulation of 1 m²/s on strip `j`, row by row.
    far: Vec<f64>,
    junctions: Junctions,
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
        let junctions = Junctions::of(surfaces);
        let mut divided = Vec::with_capacity(surfaces.len());
        for (index, surface) in junctions.surfaces.iter().enumerate() {
            let division = division(surface);
            let places = &junctions.places[index];
            let mut own = surface.strips_from(index, division.strips, controls, places)?;
            junctions.weld(&mut own);
            divided.push((surface, division.panels.max(1), own));
        }
        let mut strips = Vec::new();
        let mut panels = Vec::new();
        let mut points = Vec::new();
        for (surface, count, own) in divided {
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
                let core = core_of(own, other, &junctions);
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
        let mut aside = vec![0.0; n * strips.len()];
        for (j, strip) in strips.iter().enumerate() {
            control.check()?;
            let [a, b] = [0, 1].map(|k| trailing_edge(strip, k));
            let right: Vec<f64> = panels
                .iter()
                .zip(&points)
                .map(|(panel, &point)| {
                    let own = &strips[panel.strip];
                    if own.surface == strip.surface {
                        dot(sub(blown(point, a), blown(point, b)), own.up)
                    } else {
                        0.0
                    }
                })
                .collect();
            for (i, value) in factors.solve(&right).into_iter().enumerate() {
                aside[i * strips.len() + j] = value;
            }
        }
        let by_strip = |table: &[f64], columns: usize| {
            let mut sums = vec![0.0; strips.len() * columns];
            for (panel, row) in panels.iter().zip(table.chunks_exact(columns)) {
                let sum = &mut sums[panel.strip * columns..(panel.strip + 1) * columns];
                for (total, value) in sum.iter_mut().zip(row) {
                    *total += value;
                }
            }
            sums
        };
        let strip_response = by_strip(&response, columns);
        let strip_aside = by_strip(&aside, strips.len());
        let far = far_field(&strips, &junctions);
        control.report(Stage::Lattice, 1.0);
        Ok(Self {
            strips,
            panels,
            response,
            strip_response,
            aside,
            strip_aside,
            far,
            junctions,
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

    /// How far each strip's wake turns to the side in a motion: the tangent,
    /// none where the air does not come from ahead.
    fn sideways(&self, motion: &Motion) -> Vec<f64> {
        (0..self.strips.len())
            .map(|i| {
                let [x, y, _] = motion.at(self.place(i));
                if x > 0.0 {
                    (y / x).clamp(-1.0, 1.0)
                } else {
                    0.0
                }
            })
            .collect()
    }

    /// Adds to `sums` (strips or panels) what the wake's turn to the side
    /// changes, by the strips' circulations before it.
    fn blow(&self, table: &[f64], sums: &mut [f64], motion: &Motion, circulation: &[f64]) {
        let turned: Vec<f64> = self
            .sideways(motion)
            .iter()
            .zip(circulation)
            .map(|(side, g)| side * g)
            .collect();
        if turned.iter().all(|t| *t == 0.0) {
            return;
        }
        for (sum, row) in sums.iter_mut().zip(table.chunks_exact(turned.len())) {
            *sum += row.iter().zip(&turned).map(|(a, t)| a * t).sum::<f64>();
        }
    }

    /// The strips' circulations (m²/s) in a motion, with a velocity `wash`
    /// (m/s) across each strip's panels beside the motion's own.
    pub fn circulation(&self, motion: &Motion, wash: &[f64]) -> Vec<f64> {
        let before = self.sums(&self.strip_response, motion, wash);
        let mut circulation = before.clone();
        self.blow(&self.strip_aside, &mut circulation, motion, &before);
        circulation
    }

    /// What strip `j`'s wash of 1 m/s changes in strip `i`'s circulation,
    /// the wake straight behind the aircraft.
    pub fn turn_response(&self, i: usize, j: usize) -> f64 {
        self.strip_response[i * (MOTIONS + self.strips.len()) + MOTIONS + j]
    }

    /// The same for all strips in a motion, row by row.
    pub fn turn_responses(&self, motion: &Motion) -> Vec<f64> {
        let n = self.strips.len();
        let straight: Vec<f64> = (0..n * n)
            .map(|k| self.turn_response(k / n, k % n))
            .collect();
        let side = self.sideways(motion);
        if side.iter().all(|s| *s == 0.0) {
            return straight;
        }
        let mut responses = straight.clone();
        for (i, row) in responses.chunks_exact_mut(n).enumerate() {
            for (k, from) in straight.chunks_exact(n).enumerate() {
                let by = self.strip_aside[i * n + k] * side[k];
                if by != 0.0 {
                    for (value, r) in row.iter_mut().zip(from) {
                        *value += by * r;
                    }
                }
            }
        }
        responses
    }

    /// What a circulation of 1 m²/s on strip `j` changes in strip `i`'s as
    /// its wake turns to the side, by the tangent of the turn toward y.
    pub fn aside(&self, i: usize, j: usize) -> f64 {
        self.strip_aside[i * self.strips.len() + j]
    }

    /// The forces on the strips' vortices, `ρ V × Γ`, in air of `density`:
    /// on their bound legs and on the legs from there to the trailing edge,
    /// which only air from the side or across them meets. The induced drag
    /// is not in them: it comes from the far field
    /// ([`Lattice::induced_drag`]).
    pub fn loads(&self, motion: &Motion, wash: &[f64], density: f64) -> StripLoads {
        let count = self.strips.len();
        let mut loads = StripLoads {
            circulation: vec![0.0; count],
            force: vec![[0.0; 3]; count],
            moment: vec![[0.0; 3]; count],
        };
        let before = self.sums(&self.strip_response, motion, wash);
        let mut circulations = self.sums(&self.response, motion, wash);
        self.blow(&self.aside, &mut circulations, motion, &before);
        for (panel, circulation) in self.panels.iter().zip(circulations) {
            let i = panel.strip;
            loads.circulation[i] += circulation;
            // In along the first end, over to the second and out along it.
            let [a, b] = [0, 1].map(|k| trailing_edge(&self.strips[i], k));
            for (from, to) in [(a, panel.a), (panel.a, panel.b), (panel.b, b)] {
                let middle = combine(from, 0.5, to, 0.5);
                let force = scale(
                    cross(motion.at(middle), sub(to, from)),
                    density * circulation,
                );
                loads.force[i] = add(loads.force[i], force);
                loads.moment[i] = add(loads.moment[i], cross(middle, force));
            }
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

    /// The wake's velocity (m/s) along strip `i`'s `up` far behind the
    /// aircraft by a circulation of 1 m²/s on strip `j`. Half of it turns a
    /// surface's force back, however the surface is swept (Munk's stagger
    /// theorem, NACA Report 121).
    pub fn wake(&self, i: usize, j: usize) -> f64 {
        self.far[i * self.strips.len() + j]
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
            list.extend(self.strips.iter().map(|s| {
                let core = core_of(own, s, &self.junctions);
                horseshoe(place, s.ends[0], s.ends[1], AFT, core)
            }));
        }
        list
    }
}

/// The core of `other`'s vortices seen from `own`: none on one surface or
/// on one that meets it.
fn core_of(own: &Strip, other: &Strip, junctions: &Junctions) -> f64 {
    if own.surface == other.surface || junctions.joins(own.surface, other.surface) {
        0.0
    } else {
        CORE * other.width
    }
}

/// The wake's velocities far behind the aircraft: each strip leaves two
/// straight vortices, against x from its first end and along x from its
/// second.
fn far_field(strips: &[Strip], junctions: &Junctions) -> Vec<f64> {
    let mut far = Vec::with_capacity(strips.len() * strips.len());
    for own in strips {
        let t = own.control_place;
        let place = combine(own.ends[0], 1.0 - t, own.ends[1], t);
        far.extend(strips.iter().map(|other| {
            let core = core_of(own, other, junctions);
            let line = |from: Vec3| {
                let r = [0.0, place[1] - from[1], place[2] - from[2]];
                scale(cross(AFT, r), 1.0 / (2.0 * PI * (dot(r, r) + core * core)))
            };
            dot(sub(line(other.ends[1]), line(other.ends[0])), own.up)
        }));
    }
    far
}
