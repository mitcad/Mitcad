// SPDX-License-Identifier: MIT
//! What a solve gives: the forces, how sure they are, and the flow.

use mitcad_airfoil::Air;
use mitcad_vec3::{self as v3, Vec3};
use mitcad_voxel::IsoSurface;

use crate::along::{PathPlace, Read, along};
use crate::around::{Outline, around};
use crate::field::{At, Field, When};
use crate::forces::{Summary, Track};
use crate::lines::{Line, Steps, trace};
use crate::problem::{Frame, Numbers};
use crate::slice::{Slice, slice};
use crate::surface::Surface;
use crate::vortices::vortices;

/// Why a solve ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    /// Two windows of the force agree.
    Settled,
    /// The wind has travelled as far as a solve goes, and the force still
    /// changes.
    Longest,
    /// The caller stopped it.
    Stopped,
    /// It still runs: the flow so far.
    Running,
}

impl Ended {
    /// The name the results give.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Settled => "settled",
            Self::Longest => "longest",
            Self::Stopped => "stopped",
            Self::Running => "running",
        }
    }
}

/// A flow solved.
#[derive(Clone, Debug, PartialEq)]
pub struct Results {
    pub frame: Frame,
    pub numbers: Numbers,
    /// The bodies' box in the tunnel (mm).
    pub low: Vec3,
    pub high: Vec3,
    /// The wind's speed (m/s) and what blows.
    pub speed: f64,
    pub fluid: Air,
    pub ground: Option<f64>,
    /// `CPU` or the GPU's name.
    pub device: String,
    /// How long the solve took.
    pub seconds: f64,
    /// Lengths of the body the wind travelled.
    pub travel: f64,
    pub ended: Ended,
    /// The coefficients over the travel, thinned.
    pub track: Track,
    pub summary: Summary,
    /// In the tunnel's coordinates.
    pub field: Field,
    pub surface: Surface,
}

impl Results {
    /// Half the density times the speed squared (Pa).
    pub fn dynamic_pressure(&self) -> f64 {
        0.5 * self.fluid.density * self.speed * self.speed
    }

    /// A force coefficient of 1 in newtons.
    pub fn force_of_one(&self) -> f64 {
        self.dynamic_pressure() * self.numbers.frontal_area * 1e-6
    }

    /// Drag, side force and lift (N): along the wind, to its side and up.
    pub fn force(&self) -> [f64; 3] {
        self.summary.force.map(|c| c * self.force_of_one())
    }

    /// The largest force across the wind at a moment (N); [`Self::force`] is the
    /// mean over time.
    pub fn largest_across(&self) -> f64 {
        self.summary.across * self.force_of_one()
    }

    /// The force in the design's axes (N).
    pub fn force_in_design(&self) -> Vec3 {
        self.frame.vector_back(self.force())
    }

    /// The torque about the bodies' middle ([`Frame::origin`]) in the
    /// design's axes (N·m).
    pub fn moment(&self) -> Vec3 {
        let scale = self.force_of_one() * self.numbers.length * 1e-3;
        self.frame
            .vector_back(self.summary.torque.map(|c| c * scale))
    }

    /// Vortices shed in a second.
    pub fn shedding_frequency(&self) -> Option<f64> {
        self.summary
            .shedding
            .map(|s| s * self.speed / (self.numbers.length * 1e-3))
    }

    /// The flow at a point of the design; its velocity in the design's
    /// axes, over the wind's speed.
    pub fn at(&self, point: Vec3, when: When) -> Option<At> {
        self.field
            .at(self.frame.point(point), when)
            .map(|at| self.turned(at))
    }

    fn turned(&self, at: At) -> At {
        At {
            velocity: self.frame.vector_back(at.velocity),
            pressure: at.pressure,
        }
    }

    /// The bodies' surface in the design: its points and the flow of the air
    /// beside each.
    pub fn surface_flow(&self, when: When) -> (Vec<Vec3>, Vec<Option<At>>) {
        (
            self.surface
                .points
                .iter()
                .map(|p| self.frame.point_back(*p))
                .collect(),
            self.surface
                .beside(&self.field, when)
                .into_iter()
                .map(|at| at.map(|at| self.turned(at)))
                .collect(),
        )
    }

    /// The flow in a plane of the design.
    pub fn slice(&self, when: When, origin: Vec3, normal: Vec3) -> Option<Slice> {
        let mut cut = slice(
            &self.field,
            when,
            self.frame.point(origin),
            self.frame.vector(normal),
        )?;
        for (p, at) in cut.points.iter_mut().zip(&mut cut.at) {
            *p = self.frame.point_back(*p);
            *at = self.turned(*at);
        }
        Some(cut)
    }

    /// The pressure around each body that a plane of the design cuts
    /// ([`crate::around`]); none when the plane stands square to the flow.
    pub fn around(&self, when: When, origin: Vec3, normal: Vec3) -> Option<Vec<Outline>> {
        around(
            &self.surface,
            &self.field,
            &self.frame,
            when,
            origin,
            normal,
        )
    }

    /// What places of the design read, each with whether it is on a body's
    /// edge ([`crate::along`]).
    pub fn along(&self, when: When, places: &[(Vec3, bool)]) -> Vec<Option<Read>> {
        let places: Vec<PathPlace> = places
            .iter()
            .map(|(point, edge)| PathPlace {
                point: self.frame.point(*point),
                edge: *edge,
            })
            .collect();
        along(&self.surface, &self.field, when, &places)
    }

    /// The surfaces of the vortices in the design, with the speed over the
    /// wind's at each point.
    pub fn vortices(&self, when: When, strength: f64) -> (IsoSurface, Vec<f64>) {
        let (mut surface, speeds) = vortices(&self.field, when, strength, self.numbers.length);
        for p in &mut surface.points {
            *p = self.frame.point_back(*p);
        }
        (surface, speeds)
    }

    /// `count` streamlines in the design: through points spread evenly over
    /// what the wind sees of the bodies, a length ahead of them; or, with
    /// `from`, through points around that one, up and down the wind.
    pub fn lines(&self, when: When, count: usize, from: Option<Vec3>) -> Vec<Line> {
        let length = self.numbers.length;
        let both = from.is_some();
        let (centre, reach) = match from {
            Some(from) => (self.frame.point(from), [0.25 * length; 2]),
            None => {
                let middle = [0, 1, 2].map(|d| 0.5 * (self.low[d] + self.high[d]));
                (
                    [self.low[0] - length, middle[1], middle[2]],
                    // The ellipse around the bodies' rectangle.
                    [1, 2].map(|d| 0.5 * (self.high[d] - self.low[d]) * 1.25),
                )
            }
        };
        self.lines_around(when, count, centre, reach, both)
    }

    /// `count` streamlines through points spread over an ellipse across the
    /// tunnel about `centre` (in the tunnel), down the wind and, with `both`, up
    /// it.
    pub(crate) fn lines_around(
        &self,
        when: When,
        count: usize,
        centre: Vec3,
        reach: [f64; 2],
        both: bool,
    ) -> Vec<Line> {
        let finest = self
            .field
            .boxes
            .last()
            .map_or(self.numbers.cell_size, |b| b.grid.size);
        let tunnel = self
            .field
            .boxes
            .first()
            .map_or(0.0, |b| b.grid.cells[0] as f64 * b.grid.size);
        let step = 0.5 * finest;
        let steps = Steps {
            length: step,
            most: (2.0 * tunnel / step) as usize,
            keep: 4,
        };
        let velocity = |p: Vec3| self.field.at(p, when).map(|at| at.velocity);
        // A sunflower's seeds: evenly spread for any count.
        let golden = std::f64::consts::PI * (3.0 - 5f64.sqrt());
        (0..count)
            .filter_map(|k| {
                let r = if count == 1 {
                    0.0
                } else {
                    ((k as f64 + 0.5) / count as f64).sqrt()
                };
                let turn = golden * k as f64;
                let start = v3::add(
                    centre,
                    [0.0, r * turn.cos() * reach[0], r * turn.sin() * reach[1]],
                );
                let mut line = trace(&velocity, start, &steps, both);
                if line.points.len() < 2 {
                    return None;
                }
                for p in &mut line.points {
                    *p = self.frame.point_back(*p);
                }
                // Millimetres over the speed's share to seconds.
                for t in &mut line.times {
                    *t *= 1e-3 / self.speed;
                }
                Some(line)
            })
            .collect()
    }

    /// What the results cannot be asked, in words, for the report, with the
    /// bodies' names.
    pub fn limits(&self, names: &[String]) -> Vec<String> {
        let warning = self.numbers.warning(names);
        warning
            .into_iter()
            .chain(LIMITS.map(str::to_owned))
            .collect()
    }
}

/// Said with a drag outside the range the solver is held to.
pub const NOT_CHECKED: &str =
    "Not checked at this speed and size. The real drag can be very different.";

/// Said when the cells are too coarse for a body, by its name.
pub fn too_thin(name: Option<&str>) -> String {
    let name = name.unwrap_or("a body");
    format!(
        "Not checked: {name} is only a few cells thick, and its drag can come out far too high. Smaller cells help."
    )
}

/// Said when the wake swings and the solve cannot tell how often.
pub const SWINGS: &str = "The force across the flow swings, too slowly or too unevenly to tell how often. The bodies can still vibrate.";

/// What every external flow study leaves out.
pub const LIMITS: [&str; 9] = [
    "The fluid has one density. Speeds above 0.3 times the speed of sound are refused.",
    "The bodies stand still and stiff in a steady flow: nothing turns, bends or flutters.",
    "Drag, lift and side force are means over time. Behind many bodies the force swings about them: for strength or vibration use the largest force across the flow.",
    "The surfaces are smooth and the flow comes in without turbulence.",
    "Walls and gaps thinner than two or three cells are not seen as they are.",
    "The drag is compared with published values only for a ball and round bars at Reynolds numbers from 20 to 100, where it is within about 10 %.",
    "Lift and stall of a wing at flying speeds: use an aircraft study.",
    "The flow inside a pipe, a valve or a manifold is not solved: the study has no inlet or outlet.",
    "A water surface and its waves are not solved, so a boat's hull gets the drag of a body deep under water.",
];
