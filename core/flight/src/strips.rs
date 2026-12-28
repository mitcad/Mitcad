// SPDX-License-Identifier: MIT
//! The air model that flies: every strip of the wings and the tail makes
//! its own force from its own speed, angle and section data, so that
//! damping, a stall that begins at one wing tip, autorotation and a bad
//! balance follow from the geometry (the strip method over the whole range
//! of angles: Selig, AIAA 2010-7635 and J. Aircraft 51(6), 2014).
//!
//! **Induced velocity.** Each strip carries a horseshoe vortex and every
//! strip sees all of them (the lifting line of several surfaces: Phillips
//! and Snyder, J. Aircraft 37(4), 2000). The velocities of unit vortices
//! come in as a matrix, computed once. In a steady flow the strips rest on
//! the lifting line's nonlinear solution, or, with the part of [`Influence`]
//! that only the sections' angles see, on a vortex lattice's.
//!
//! **Turning.** Where the aircraft turns, the air's angle changes along a
//! strip's chord as if its section were bent (Katz and Plotkin, "Low-Speed
//! Aerodynamics", 2nd ed., chapter 5): the lift follows the angle at three
//! quarters of the chord, and the section has a moment `−π/8 c ω / V` of its
//! own about its quarter chord. On a wing without a tail that is most of the
//! pitch damping.
//!
//! **Sideslip.** Air from the side meets the vortices along the chords, and
//! the wake goes with it to the side: so a wing's lift rolls it also without
//! dihedral (NACA Report 1269). Both come from the lattice with
//! [`Influence::legs`] and [`Influence::aside`].
//!
//! **Lag.** The induced velocity follows its steady value with a first-order
//! lag of our own: a surface's effect on itself within half a chord's way,
//! another surface's effect in the time the air travels between them. The
//! steady value depends on the induced velocity itself, and more strongly
//! the narrower the strips are (by about chord over strip width), so a
//! plain step of the lag swings up for many strips at a high speed. A
//! surface's own part is therefore taken at the end of the step, by one
//! step of Newton's method per step of the flight: a small linear system
//! for each surface.
//!
//! **Past stall** lift falls with the angle and a lifting line has many
//! solutions, saw-toothed along the span. A smoothing term `μ d²Γ/dy²` on
//! the strips past their highest lift stops that (Chattot's artificial
//! viscosity). Its size follows from the lifting line: a wave of wave
//! number `k` in the circulation makes the downwash `k Γ / 4` at the line,
//! and a section whose circulation falls by `g` per unit of downwash
//! answers with `g k Γ / 4`. The wave dies out for every `k` when `g k / 4`
//! stays below `1 + μ k²`, that is when `μ` is above `g² / 64`. The term has a length (about a third
//! of a chord for a sharp stall), not a number of strips, so it does not
//! grow with the refinement and leaves a dropping wing alone.

use std::f64::consts::PI;

use mitcad_airfoil::{Reading, SectionData};
use mitcad_vec3::{Vec3, add, add_scaled, cross, distance, dot, norm, scale, unit};

use crate::air::{AirModel, Controls, Flow, Load};
use crate::error::FlightError;
use crate::linalg::solve;

/// The smoothing over its smallest sufficient size.
const SMOOTHING: f64 = 2.0;
/// The angle over which a section's slope is read (radians).
const SLOPE_STEP: f64 = 0.005;

/// An induced velocity at a strip: the three components in body axes, then
/// what only the section's angle sees, a velocity along the strip's `up`
/// that does not turn the force.
type Wash = [f64; 4];

/// The square of a strip's [`Strip::span`], kept above 0.
fn square(span: Vec3) -> f64 {
    dot(span, span).max(1e-6)
}

fn plus(a: Wash, b: Wash, by: f64) -> Wash {
    std::array::from_fn(|i| a[i] + by * b[i])
}

/// What the strips' vortices of 1 m²/s do at each other (m/s), row by row
/// (`[i * n + j]`: at strip `i` by strip `j`), each vortex positive along
/// `forward × up`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Influence {
    /// The induced velocity in body axes; empty: a flight without downwash.
    pub velocity: Vec<Vec3>,
    /// A velocity along the strip's `up` beside it that only the section's
    /// angle sees: what a surface with a chord does over a lifting line.
    /// Empty: none.
    pub beside: Vec<f64>,
    /// What comes to `beside` as the wake turns to the right, by the tangent
    /// of the turn. Empty: none.
    pub aside: Vec<f64>,
    /// Each strip's vortices along its chords, from its quarter-chord line's
    /// left and right ends to the trailing edge. Empty: none.
    pub legs: Vec<[Leg; 2]>,
}

/// A vortex along a chord, straight back from `from` (body axes about the
/// centre of mass).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Leg {
    pub from: Vec3,
    pub length: f64,
}

/// A strip of a surface; lengths in metres, body axes about the centre of
/// mass.
#[derive(Clone, Debug, PartialEq)]
pub struct Strip {
    /// The middle of its quarter-chord line.
    pub at: Vec3,
    /// The unit vector along the chord, forward.
    pub forward: Vec3,
    /// The unit vector out of its upper side, across the chord.
    pub up: Vec3,
    pub chord: f64,
    /// Along the span.
    pub width: f64,
    /// The sections beside it, and the share of the second.
    pub sections: [usize; 2],
    pub blend: f64,
    /// The surface it belongs to: a wing with both its halves is one, and
    /// its strips follow each other from tip to tip.
    pub surface: usize,
    /// How far its control surface turns (radians, trailing edge down
    /// positive) for a full elevator, aileron and rudder input.
    pub deflection: [f64; 3],
}

/// The air's forces on what is no wing: a fuselage's drag and turning
/// moment (mitcad#6073's), or none.
pub trait BodyAir: Send {
    fn load(&self, flow: &Flow) -> Load;
}

/// The strips' forces with their lagging downwash.
pub struct StripModel {
    strips: Vec<Strip>,
    sections: Vec<Box<dyn SectionData>>,
    bodies: Vec<Box<dyn BodyAir>>,
    /// The first strip of each surface, and the end.
    surfaces: Vec<usize>,
    /// At strip `i` by a unit vortex on strip `j`, row by row.
    influence: Vec<Wash>,
    aside: Vec<f64>,
    legs: Vec<[Leg; 2]>,
    /// The way from each surface's middle to each strip, along the length of
    /// the aircraft (m), at least the strip's half chord: strip by strip.
    way: Vec<f64>,
    area: f64,
    /// The circulations the memory rests on.
    circulation: Vec<f64>,
    /// At each strip by each surface.
    induced: Vec<Wash>,
}

/// The flow the strips' equations are solved in.
struct Around<'a> {
    flow: &'a Flow,
    controls: &'a Controls,
    /// [`StripModel::influence`] with the wake where the flow takes it.
    influence: &'a [Wash],
}

/// What a strip does in a flow.
struct StripFlow {
    /// The speed across the span.
    speed: f64,
    alpha: f64,
    /// The unit vector of the lift.
    lift: Vec3,
    /// The air along the strip's ends (m/s), the way of its drag.
    stream: Vec3,
    reynolds: f64,
    deflection: f64,
}

impl Strip {
    fn across(&self) -> Vec3 {
        cross(self.forward, self.up)
    }

    /// The way from end to end across the aircraft's axis, along which the
    /// ends lie: its length is the cosine of the strip's sweep.
    fn span(&self) -> Vec3 {
        let [_, y, z] = self.across();
        [0.0, y, z]
    }

    /// The air that meets the strip. A swept strip's section works in the
    /// part of it across the quarter-chord line; its drag, mostly friction,
    /// goes with the whole of it but what blows from end to end.
    fn flow(&self, wash: Wash, viscosity: f64, density: f64, controls: &Controls) -> StripFlow {
        let [x, y, z, beside] = wash;
        let wind = [x, y, z];
        let span = self.span();
        let ahead = -dot(wind, self.forward);
        let upward = dot(wind, self.up);
        let speed = ahead.hypot(upward);
        let (sin, cos) = if speed > 0.0 {
            (upward / speed, ahead / speed)
        } else {
            (0.0, 1.0)
        };
        let [elevator, ailerons, rudder] = self.deflection;
        StripFlow {
            speed,
            alpha: (upward + beside).atan2(ahead),
            lift: add_scaled(scale(self.up, cos), self.forward, sin),
            stream: add_scaled(wind, span, -dot(wind, span) / square(span)),
            reynolds: density * speed * self.chord / viscosity,
            deflection: elevator * controls.elevator
                + ailerons * controls.ailerons
                + rudder * controls.rudder,
        }
    }
}

impl StripModel {
    /// Strips with their sections, their influence on each other and what
    /// else the air pushes.
    pub fn new(
        strips: Vec<Strip>,
        sections: Vec<Box<dyn SectionData>>,
        influence: Influence,
        bodies: Vec<Box<dyn BodyAir>>,
    ) -> Result<Self, FlightError> {
        let refuse = |text: &str| Err(FlightError::Air(text.to_owned()));
        let n = strips.len();
        if n == 0 {
            return refuse("the aircraft has no wing");
        }
        let fits = |len: usize| len == 0 || len == n * n;
        let finite = influence
            .velocity
            .iter()
            .flatten()
            .chain(&influence.beside)
            .chain(&influence.aside)
            .chain(influence.legs.iter().flatten().flat_map(|l| &l.from))
            .chain(influence.legs.iter().flatten().map(|l| &l.length))
            .all(|v| v.is_finite());
        let fitting = fits(influence.velocity.len())
            && fits(influence.beside.len())
            && fits(influence.aside.len())
            && (influence.legs.is_empty() || influence.legs.len() == n);
        if !fitting || !finite {
            return refuse("the wing strips' influence on each other does not fit the strips");
        }
        let (aside, legs) = (influence.aside, influence.legs);
        let influence = (0..n * n)
            .map(|k| {
                let [x, y, z] = influence.velocity.get(k).copied().unwrap_or_default();
                [x, y, z, influence.beside.get(k).copied().unwrap_or(0.0)]
            })
            .collect();
        let mut surfaces = vec![0];
        for (i, strip) in strips.iter().enumerate() {
            let across = [strip.forward, strip.up];
            let square = across.iter().all(|v| (norm(*v) - 1.0).abs() < 1e-6)
                && dot(strip.forward, strip.up).abs() < 1e-6;
            let sizes = strip.chord.is_finite()
                && strip.width.is_finite()
                && strip.chord > 0.0
                && strip.width > 0.0
                && strip
                    .at
                    .iter()
                    .chain(&strip.deflection)
                    .all(|v| v.is_finite());
            let known = strip.sections.iter().all(|&k| k < sections.len());
            if !square || !sizes || !known {
                return refuse("a wing strip has no size, no direction or no section");
            }
            if i > 0 && strip.surface != strips[i - 1].surface {
                if strips[..i].iter().any(|s| s.surface == strip.surface) {
                    return refuse("the wing strips of a surface do not follow each other");
                }
                surfaces.push(i);
            }
        }
        surfaces.push(n);
        let mut way = Vec::with_capacity(n * (surfaces.len() - 1));
        for strip in &strips {
            for range in surfaces.windows(2) {
                let part = &strips[range[0]..range[1]];
                let area: f64 = part.iter().map(|s| s.chord * s.width).sum();
                let middle: f64 = part
                    .iter()
                    .map(|s| s.at[0] * s.chord * s.width)
                    .sum::<f64>()
                    / area;
                way.push((strip.at[0] - middle).abs().max(0.5 * strip.chord));
            }
        }
        let area = strips.iter().map(|s| s.chord * s.width).sum();
        let count = surfaces.len() - 1;
        Ok(Self {
            circulation: vec![0.0; n],
            induced: vec![[0.0; 4]; n * count],
            strips,
            sections,
            bodies,
            surfaces,
            influence,
            aside,
            legs,
            way,
            area,
        })
    }

    pub fn strips(&self) -> &[Strip] {
        &self.strips
    }

    fn surface_count(&self) -> usize {
        self.surfaces.len() - 1
    }

    /// The air that meets each strip without any downwash; what a turning
    /// aircraft's section meets more at three quarters of its chord than at
    /// a quarter is for its angle only.
    fn free_wind(&self, flow: &Flow) -> Vec<Wash> {
        self.strips
            .iter()
            .map(|s| {
                let [x, y, z] = add(flow.velocity, cross(flow.turn, s.at));
                // Along the aircraft, as the lattice's panels lie.
                let back = [-0.5 * s.chord / square(s.span()).sqrt(), 0.0, 0.0];
                let more = -dot(cross(flow.turn, back), s.up);
                [-x, -y, -z, more]
            })
            .collect()
    }

    /// The influences with the wake turned to the side by the flow; none
    /// where it stays straight behind.
    fn blown(&self, flow: &Flow) -> Option<Vec<Wash>> {
        if self.aside.is_empty() {
            return None;
        }
        // The wake goes to the right where the aircraft goes to the left.
        let side: Vec<f64> = self
            .strips
            .iter()
            .map(|s| {
                let [ahead, right, _] = add(flow.velocity, cross(flow.turn, s.at));
                if ahead > 0.0 {
                    (-right / ahead).clamp(-1.0, 1.0)
                } else {
                    0.0
                }
            })
            .collect();
        if side.iter().all(|s| *s == 0.0) {
            return None;
        }
        let mut influence = self.influence.clone();
        for (k, (wash, aside)) in influence.iter_mut().zip(&self.aside).enumerate() {
            wash[3] += aside * side[k % side.len()];
        }
        Some(influence)
    }

    /// The force and moment of the air on strip `i`'s vortices along its
    /// chords, `ρ V × Γ`: in along the left end's, out along the right one's.
    fn along_chords(&self, i: usize, circulation: f64, flow: &Flow) -> Load {
        let Some(legs) = self.legs.get(i) else {
            return Load::default();
        };
        legs.iter().zip([-circulation, circulation]).fold(
            Load::default(),
            |sum, (leg, circulation)| {
                let back = [-leg.length, 0.0, 0.0];
                let at = add_scaled(leg.from, back, 0.5);
                let air = scale(add(flow.velocity, cross(flow.turn, at)), -1.0);
                let force = scale(cross(air, back), flow.density * circulation);
                let moment = cross(at, force);
                sum.plus(Load { force, moment })
            },
        )
    }

    /// What strip `i` meets with the memory as it is.
    fn met(&self, i: usize, free: &[Wash], flow: &Flow, controls: &Controls) -> StripFlow {
        self.strips[i].flow(
            plus(free[i], self.induced_at(i), 1.0),
            flow.viscosity,
            flow.density,
            controls,
        )
    }

    fn induced_at(&self, strip: usize) -> Wash {
        let count = self.surface_count();
        self.induced[strip * count..(strip + 1) * count]
            .iter()
            .fold([0.0; 4], |sum, d| plus(sum, *d, 1.0))
    }

    fn reading(&self, strip: &Strip, at: &StripFlow, alpha: f64) -> Reading {
        let of = |k: usize| self.sections[k].at(alpha, at.reynolds, at.deflection);
        let [first, second] = strip.sections;
        if first == second || strip.blend == 0.0 {
            return of(first);
        }
        of(first).blend(&of(second), strip.blend)
    }

    fn is_stalled(&self, strip: &Strip, at: &StripFlow) -> bool {
        let of = |k: usize| self.sections[k].stall(at.reynolds, at.deflection);
        let ([first, second], t) = (strip.sections, strip.blend);
        let (a, b) = (of(first), of(second));
        let (low, high) = (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1));
        !(low..=high).contains(&at.alpha)
    }

    /// A strip's circulation in the air `wash`, how it changes with that air,
    /// and the smoothing's size (m²).
    fn vortex(&self, i: usize, wash: Wash, flow: &Flow, controls: &Controls) -> (f64, Wash, f64) {
        let strip = &self.strips[i];
        let at = strip.flow(wash, flow.viscosity, flow.density, controls);
        let half = 0.5 * strip.chord;
        let cl = self.reading(strip, &at, at.alpha).cl;
        let above = self.reading(strip, &at, at.alpha + SLOPE_STEP).cl;
        let below = self.reading(strip, &at, at.alpha - SLOPE_STEP).cl;
        let slope = half * (above - below) / (2.0 * SLOPE_STEP);
        let smoothing = if slope < 0.0 && self.is_stalled(strip, &at) {
            SMOOTHING * slope * slope / 64.0
        } else {
            0.0
        };
        // A falling lift is left to the smoothing and the lag: taken into
        // the system it could make it singular.
        let [x, y, z] = scale(at.lift, slope.max(0.0));
        (
            half * at.speed * cl,
            [x, y, z, slope.max(0.0) * at.alpha.cos()],
            smoothing,
        )
    }

    /// One step of Newton's method for the circulations of the strips
    /// `from..to`: `Γ = Γ_i(base_i + share_i Σ w_ij Γ_j) + μ Γ''`. Returns
    /// the largest change left over the largest circulation.
    fn improve(
        &self,
        range: std::ops::Range<usize>,
        base: &[Wash],
        share: &[f64],
        around: &Around<'_>,
        gamma: &mut [f64],
        damping: f64,
    ) -> f64 {
        let n = self.strips.len();
        let &Around {
            flow,
            controls,
            influence,
        } = around;
        let (from, size) = (range.start, range.len());
        let mut a = vec![0.0; size * size];
        let mut b = vec![0.0; size];
        for i in range.clone() {
            let row = &influence[i * n..(i + 1) * n];
            let own = range
                .clone()
                .fold([0.0; 4], |sum, j| plus(sum, row[j], gamma[j]));
            let wash = plus(base[i], own, share[i]);
            let (circulation, slope, smoothing) = self.vortex(i, wash, flow, controls);
            let k = i - from;
            let mut left = circulation - gamma[i];
            a[k * size + k] = 1.0;
            for j in range.clone() {
                let by: f64 = slope.iter().zip(&row[j]).map(|(s, w)| s * w).sum();
                a[k * size + j - from] -= share[i] * by;
            }
            if smoothing > 0.0 {
                for j in [i.wrapping_sub(1), i + 1] {
                    if range.contains(&j) && self.strips[j].surface == self.strips[i].surface {
                        let step = distance(self.strips[i].at, self.strips[j].at);
                        let mu = smoothing / (step * step).max(1e-12);
                        a[k * size + k] += mu;
                        a[k * size + j - from] -= mu;
                        left += mu * (gamma[j] - gamma[i]);
                    }
                }
            }
            b[k] = left;
        }
        if !solve(&mut a, &mut b) {
            return f64::INFINITY;
        }
        let mut most = 0.0_f64;
        for (k, change) in b.iter().enumerate() {
            gamma[from + k] += damping * change;
            most = most.max(change.abs());
        }
        let largest = gamma.iter().fold(1e-12_f64, |m, g| m.max(g.abs()));
        most / largest
    }

    /// The circulations of the strips `range` at rest in the air `base`,
    /// starting from those in `gamma`; false when they do not come to rest
    /// (past stall).
    fn rest(
        &self,
        range: std::ops::Range<usize>,
        base: &[Wash],
        around: &Around<'_>,
        gamma: &mut [f64],
    ) -> bool {
        let whole = vec![1.0; self.strips.len()];
        let mut damping = 1.0;
        let mut before = f64::INFINITY;
        for _ in 0..200 {
            let left = self.improve(range.clone(), base, &whole, around, gamma, damping);
            if !left.is_finite() {
                gamma[range].fill(0.0);
                return false;
            }
            if left < 1e-12 {
                return true;
            }
            // Past stall the steps swing: shorter ones.
            damping = if left > 0.7 * before {
                (0.7 * damping).max(0.05)
            } else {
                (1.2_f64 * damping).min(1.0)
            };
            before = left;
        }
        false
    }

    /// At strip `i` by the surface `s` with these circulations.
    fn by_surface(&self, i: usize, s: usize, influence: &[Wash], gamma: &[f64]) -> Wash {
        let row = &influence[i * self.strips.len()..];
        (self.surfaces[s]..self.surfaces[s + 1])
            .fold([0.0; 4], |sum, j| plus(sum, row[j], gamma[j]))
    }

    /// The lift coefficient, angle of attack (radians) and stall of each
    /// strip, for a table or a test.
    pub fn strip_states(&self, flow: &Flow, controls: &Controls) -> Vec<(f64, f64, bool)> {
        let wind = self.free_wind(flow);
        self.strips
            .iter()
            .enumerate()
            .map(|(i, strip)| {
                let at = self.met(i, &wind, flow, controls);
                let cl = self.reading(strip, &at, at.alpha).cl;
                (cl, at.alpha, self.is_stalled(strip, &at))
            })
            .collect()
    }

    /// The strips' circulations (m²/s) the downwash rests on.
    pub fn circulation(&self) -> &[f64] {
        &self.circulation
    }
}

impl AirModel for StripModel {
    fn load(&self, flow: &Flow, controls: &Controls) -> Load {
        let wind = self.free_wind(flow);
        let mut sum = self
            .bodies
            .iter()
            .fold(Load::default(), |sum, body| sum.plus(body.load(flow)));
        for (i, strip) in self.strips.iter().enumerate() {
            let at = self.met(i, &wind, flow, controls);
            let c = self.reading(strip, &at, at.alpha);
            let pressure = 0.5 * flow.density * at.speed * at.speed * strip.chord * strip.width;
            let area = strip.chord * strip.width;
            let drag = 0.5 * flow.density * norm(at.stream) * area * c.cd;
            let force = add_scaled(scale(at.lift, pressure * c.cl), at.stream, drag);
            // The section's pressures, `cos²` of the sweep times their own by
            // the whole speed, lie on chords along the aircraft's axis: they
            // turn about the way across it, on an arm longer by `1 / cos`
            // than the strip's chord.
            let span = strip.span();
            // The section's own damping, `−π/8 c ω / V` as a coefficient.
            let turning = -PI / 16.0
                * flow.density
                * at.speed
                * strip.chord
                * area
                * strip.chord
                * dot(strip.across(), flow.turn);
            let moment = add_scaled(
                cross(strip.at, force),
                span,
                (pressure * strip.chord * c.cm + turning) / square(span),
            );
            sum = sum.plus(Load { force, moment });
            let circulation = 0.5 * at.speed * strip.chord * c.cl;
            sum = sum.plus(self.along_chords(i, circulation, flow));
        }
        sum
    }

    fn follow(&mut self, flow: &Flow, controls: &Controls, dt: f64) {
        let count = self.surface_count();
        let speed = norm(flow.velocity);
        let wind = self.free_wind(flow);
        let blown = self.blown(flow);
        let influence = blown.as_deref().unwrap_or(&self.influence);
        let n = self.strips.len();
        // The share of the way to the steady value in this step.
        let share = |way: f64| -(-dt * speed / way).exp_m1();
        let mut gamma = self.circulation.clone();
        let mut base = vec![[0.0; 4]; n];
        let mut own = vec![0.0; n];
        for s in 0..count {
            for i in 0..n {
                let phi = share(self.way[i * count + s]);
                let d = self.induced[i * count + s];
                if (self.surfaces[s]..self.surfaces[s + 1]).contains(&i) {
                    // Half a chord's way; what is kept of it, for now.
                    own[i] = share(0.5 * self.strips[i].chord);
                    base[i] = plus(base[i], d, 1.0 - own[i]);
                } else {
                    let target = self.by_surface(i, s, influence, &self.circulation);
                    let next = plus(d, plus(target, d, -1.0), phi);
                    self.induced[i * count + s] = next;
                    base[i] = plus(base[i], next, 1.0);
                }
            }
        }
        for i in 0..n {
            base[i] = plus(base[i], wind[i], 1.0);
        }
        for s in 0..count {
            let range = self.surfaces[s]..self.surfaces[s + 1];
            self.improve(
                range.clone(),
                &base,
                &own,
                &Around {
                    flow,
                    controls,
                    influence,
                },
                &mut gamma,
                1.0,
            );
            for i in range {
                let target = self.by_surface(i, s, influence, &gamma);
                let d = self.induced[i * count + s];
                self.induced[i * count + s] = plus(d, plus(target, d, -1.0), own[i]);
            }
        }
        self.circulation = gamma;
    }

    fn settle(&mut self, flow: &Flow, controls: &Controls) -> bool {
        let n = self.strips.len();
        let wind = self.free_wind(flow);
        let blown = self.blown(flow);
        let influence = blown.as_deref().unwrap_or(&self.influence);
        let around = Around {
            flow,
            controls,
            influence,
        };
        // From a flow without downwash, so that the result does not depend
        // on what was asked before.
        let mut gamma = vec![0.0; n];
        let settled = self.rest(0..n, &wind, &around, &mut gamma);
        let count = self.surface_count();
        for i in 0..n {
            for s in 0..count {
                self.induced[i * count + s] = self.by_surface(i, s, influence, &gamma);
            }
        }
        self.circulation = gamma;
        settled
    }

    /// Each surface's own circulations in the wash of the others as it is
    /// remembered: a finite wing answers it with its own downwash, not with
    /// its sections' slope.
    fn catch_up(&mut self, flow: &Flow, controls: &Controls) {
        let count = self.surface_count();
        let mut base = self.free_wind(flow);
        for (i, air) in base.iter_mut().enumerate() {
            for s in 0..count {
                if !(self.surfaces[s]..self.surfaces[s + 1]).contains(&i) {
                    *air = plus(*air, self.induced[i * count + s], 1.0);
                }
            }
        }
        let blown = self.blown(flow);
        let influence = blown.as_deref().unwrap_or(&self.influence);
        let around = Around {
            flow,
            controls,
            influence,
        };
        let mut gamma = self.circulation.clone();
        for s in 0..count {
            let range = self.surfaces[s]..self.surfaces[s + 1];
            if !self.rest(range.clone(), &base, &around, &mut gamma) {
                gamma[range.clone()].copy_from_slice(&self.circulation[range.clone()]);
            }
            for i in range {
                self.induced[i * count + s] = self.by_surface(i, s, influence, &gamma);
            }
        }
        self.circulation = gamma;
    }

    fn memory(&self) -> Vec<f64> {
        let mut memory = self.circulation.clone();
        memory.extend(self.induced.iter().flatten());
        memory
    }

    fn set_memory(&mut self, memory: &[f64]) {
        let n = self.strips.len();
        if memory.len() != n + 4 * self.induced.len() {
            return;
        }
        self.circulation.copy_from_slice(&memory[..n]);
        for (d, m) in self.induced.iter_mut().zip(memory[n..].as_chunks::<4>().0) {
            *d = *m;
        }
    }

    /// A surface's effect on itself is behind by a few thousandths of a
    /// second and is left out here ([`AirModel::catch_up`] keeps it at
    /// rest); what counts is the wing's downwash on its way to the tail.
    fn memory_lag(&self, flow: &Flow) -> Vec<f64> {
        let speed = norm(flow.velocity).max(1e-6);
        let count = self.surface_count();
        let mut lag = vec![0.0; self.strips.len()];
        for (i, strip) in self.strips.iter().enumerate() {
            for s in 0..count {
                let own = self.strips[self.surfaces[s]].surface == strip.surface;
                let seconds = if own {
                    0.0
                } else {
                    self.way[i * count + s] / speed
                };
                lag.extend([seconds; 4]);
            }
        }
        lag
    }

    fn stalled(&self, flow: &Flow, controls: &Controls) -> f64 {
        let wind = self.free_wind(flow);
        self.strips
            .iter()
            .enumerate()
            .filter(|(i, strip)| {
                let at = self.met(*i, &wind, flow, controls);
                self.is_stalled(strip, &at)
            })
            .map(|(_, strip)| strip.chord * strip.width)
            .sum::<f64>()
            / self.area
    }

    /// The air in the cylinder about each strip's chord, for the strips that
    /// move the air up and down.
    fn moved_air(&self, density: f64) -> f64 {
        self.strips
            .iter()
            .map(|s| {
                let across = unit(s.across()).map_or(0.0, |a| a[1].abs());
                0.25 * PI * density * s.chord * s.chord * s.width * across
            })
            .sum()
    }
}
