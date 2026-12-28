// SPDX-License-Identifier: MIT
//! What a cooling solve gives (mitcad#6431): the bodies' temperatures, the heat
//! through each face with its transfer coefficient, what the fans and vents
//! pass, and the air's temperature with its flow.

use mitcad_vec3::{self as v3, Vec3};
use mitcad_voxel::VoxelGrid;

use crate::cooling::{BodyHeat, CoolingNumbers, MEASURED, MOST_WARMTH};
use crate::field::{COVERED, Field, When};
use crate::lines::Line;
use crate::results::{Ended, Results};

/// A temperature's counts reach this far either way.
const MOST_COUNTS: f64 = 30_000.0;

/// A body's heat, the mean over the last window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyResult {
    pub heat: BodyHeat,
    /// °C, over its cells.
    pub mean: f64,
    pub highest: f64,
    /// The heat made in it, or that keeps a held one at its temperature (W).
    pub power: f64,
    /// Given to the air, radiated to the surroundings, and passed on to
    /// bodies it touches (W; negative: taken).
    pub air: f64,
    pub radiated: f64,
    pub touching: f64,
}

/// A face's heat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceResult {
    pub body: u32,
    /// Counted from 0 in its body.
    pub face: u32,
    /// mm².
    pub area: f64,
    /// °C.
    pub mean: f64,
    /// W.
    pub air: f64,
    pub radiated: f64,
}

impl FaceResult {
    /// The heat transfer coefficient to air at `ambient` (°C), in W/(m² K), with
    /// or without what it radiates; none where the face is no warmer or colder
    /// than the air, or takes heat from air it is warmer than.
    pub fn coefficient(&self, ambient: f64, radiation: bool) -> Option<f64> {
        let over = self.mean - ambient;
        let heat = self.air + if radiation { self.radiated } else { 0.0 };
        let value = heat / (self.area * 1e-6 * over);
        (over.abs() > 1e-3 && value.is_finite() && value > 0.0).then_some(value)
    }
}

/// What passes a fan or a vent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpeningResult {
    pub fan: bool,
    /// m³/s, a fan's the way it blows, a vent's out of its face.
    pub flow: f64,
    /// The pressure the fan gives or the vent takes (Pa).
    pub pressure: f64,
}

/// The heat at a moment of the solve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeatReading {
    /// Lengths of the bodies the air has had time to travel.
    pub travel: f64,
    /// The hottest body's highest temperature (°C).
    pub highest: f64,
    /// The heat the bodies give to the air and radiate (W).
    pub air: f64,
    pub radiated: f64,
}

/// A cooling solved.
#[derive(Clone, Debug, PartialEq)]
pub struct CoolingResults {
    /// The air's flow, its speeds over [`CoolingNumbers::speed`]; no force is
    /// counted.
    pub flow: Results,
    pub numbers: CoolingNumbers,
    /// °C.
    pub ambient: f64,
    /// Whether a wind blew.
    pub windy: bool,
    /// The Rayleigh number of the hottest body's warmth over the bodies'
    /// height.
    pub rayleigh: f64,
    pub bodies: Vec<BodyResult>,
    pub faces: Vec<FaceResult>,
    pub openings: Vec<OpeningResult>,
    pub history: Vec<HeatReading>,
    /// The heat the bodies give over what is made in them, less 1.
    pub balance: f64,
    /// The change of the temperatures between the last two windows, over the
    /// warmth.
    pub change: Option<f64>,
    /// Kelvins over the ambient air's of each box's cells, in counts of
    /// `count` K; the bodies' cells too.
    pub(crate) warmth: Vec<Vec<i16>>,
    pub(crate) count: f64,
    /// Kelvins over the ambient air's at the flow surface's points.
    pub(crate) surface: Vec<f32>,
}

/// The kelvins of a box's cells in counts, and what one is.
pub(crate) fn counted(boxes: &[Vec<f32>]) -> (Vec<Vec<i16>>, f64) {
    let most = boxes
        .iter()
        .flatten()
        .fold(0.0f32, |m, v| m.max(v.abs()))
        .max(1e-6);
    let count = f64::from(most) / MOST_COUNTS;
    let counts = boxes
        .iter()
        .map(|cells| {
            cells
                .iter()
                .map(|v| (f64::from(*v) / count).round() as i16)
                .collect()
        })
        .collect();
    (counts, count)
}

/// The mean of eight cells each ([`Field::thin`] does the same to the flow).
pub(crate) fn halved(grid: &VoxelGrid, cells: &[f32]) -> Vec<f32> {
    let half = grid.cells.map(|c| c / 2);
    let mut out = Vec::with_capacity(half[0] * half[1] * half[2]);
    for z in 0..half[2] {
        for y in 0..half[1] {
            for x in 0..half[0] {
                let sum: f32 = (0..8usize)
                    .map(|c| {
                        cells[grid.cell_index([
                            2 * x + (c & 1),
                            2 * y + (c >> 1 & 1),
                            2 * z + (c >> 2 & 1),
                        ])]
                    })
                    .sum();
                out.push(0.125 * sum);
            }
        }
    }
    out
}

impl CoolingResults {
    /// Whether the bodies and their warmth are like those of the measured heat
    /// sinks, and the cells fine enough.
    pub fn checked(&self) -> bool {
        self.checked_in(MEASURED)
    }

    /// [`Self::checked`] with the measured heat sinks' range of Rayleigh
    /// numbers.
    pub fn checked_in(&self, measured: Option<(f64, f64)>) -> bool {
        measured.is_some_and(|(least, most)| (least..=most).contains(&self.rayleigh))
            && !self.windy
            && self.openings.is_empty()
            && self.numbers.thin.is_none()
            && !self.numbers.narrow
            && self.flow.ended == Ended::Settled
    }

    /// The hottest body's highest temperature (°C).
    pub fn highest(&self) -> f64 {
        self.bodies
            .iter()
            .map(|b| b.highest)
            .fold(f64::NEG_INFINITY, f64::max)
    }

    /// Kelvins per watt: the highest warmth of the bodies over the heat they
    /// give. None when they give none.
    pub fn resistance(&self) -> Option<f64> {
        let given: f64 = self.bodies.iter().map(|b| b.air + b.radiated).sum();
        let value = (self.highest() - self.ambient) / given;
        (value.is_finite() && value > 0.0).then_some(value)
    }

    /// The same of one body: its highest warmth over the heat it gives to the
    /// air and the surroundings itself.
    pub fn resistance_of(&self, body: usize) -> Option<f64> {
        let body = self.bodies.get(body)?;
        let value = (body.highest - self.ambient) / (body.air + body.radiated);
        (value.is_finite() && value > 0.0).then_some(value)
    }

    /// The temperature (°C) at a point of the design, in the air or in a body;
    /// none outside the air solved.
    pub fn temperature_at(&self, point: Vec3) -> Option<f64> {
        self.warmth_at(self.flow.frame.point(point))
            .map(|v| self.ambient + v)
    }

    /// The warmth at a point of the tunnel, from the finest box that has it.
    pub(crate) fn warmth_at(&self, p: Vec3) -> Option<f64> {
        warmth_at(&self.flow.field, &self.warmth, p).map(|v| v * self.count)
    }

    /// The temperatures (°C) at the points of the flow's surface
    /// ([`Results::surface_flow`]).
    pub fn surface_temperatures(&self) -> Vec<f64> {
        self.surface
            .iter()
            .map(|v| self.ambient + f64::from(*v))
            .collect()
    }

    /// The temperatures (°C) of a box's cells, the bodies' too, in the order of
    /// its flow's.
    pub(crate) fn cell_temperatures(&self, index: usize) -> impl Iterator<Item = f64> + '_ {
        self.warmth[index]
            .iter()
            .map(|counts| self.ambient + self.count * f64::from(*counts))
    }

    /// `count` streamlines in the design: past the bodies, or with `from` around
    /// a point; each up and down its way.
    pub fn lines(&self, count: usize, from: Option<Vec3>) -> Vec<Line> {
        let flow = &self.flow;
        let length = flow.numbers.length;
        let (centre, reach) = match from {
            Some(from) => (flow.frame.point(from), [0.25 * length; 2]),
            // Right behind the bodies, where the air that has cooled them
            // comes together.
            None => {
                let middle = [0, 1, 2].map(|d| 0.5 * (flow.low[d] + flow.high[d]));
                (
                    [flow.high[0] + 0.1 * length, middle[1], middle[2]],
                    [1, 2].map(|d| 0.5 * (flow.high[d] - flow.low[d]) * 1.25),
                )
            }
        };
        flow.lines_around(When::Mean, count, centre, reach, true)
    }

    /// Why the temperatures are not checked, in words; none when they are.
    pub fn warnings(&self, names: &[String]) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(body) = self.numbers.thin {
            let name = names.get(body as usize).map_or("a body", String::as_str);
            out.push(thin_words(name));
        }
        if self.numbers.narrow {
            out.push(NARROW.to_owned());
        }
        if self.highest() - self.ambient > MOST_WARMTH {
            out.push(TOO_WARM.to_owned());
        }
        if self.balance.abs() > 0.01 {
            out.push(UNBALANCED.to_owned());
        }
        if !self.checked() {
            out.push(NOT_CHECKED.to_owned());
        }
        out
    }
}

/// The weighted counts at a point of the tunnel: the cells under a finer box do
/// not count.
fn warmth_at(field: &Field, warmth: &[Vec<i16>], p: Vec3) -> Option<f64> {
    let within = |grid: &VoxelGrid, room: f64| {
        (0..3).all(|d| {
            let t = (p[d] - grid.origin[d]) / grid.size;
            t >= room && t <= grid.cells[d] as f64 - room
        })
    };
    let index = (0..field.boxes.len())
        .rev()
        .find(|k| within(&field.boxes[*k].grid, 0.5))
        .or_else(|| (within(&field.boxes.first()?.grid, 0.0)).then_some(0))?;
    let (held, cells) = (&field.boxes[index], &warmth[index]);
    let grid = &held.grid;
    let (mut low, mut share) = ([0usize; 3], [0.0; 3]);
    for d in 0..3 {
        let t = (p[d] - grid.origin[d]) / grid.size - 0.5;
        let whole = t.floor().clamp(0.0, grid.cells[d].saturating_sub(2) as f64);
        low[d] = whole as usize;
        share[d] = (t - whole).clamp(0.0, 1.0);
    }
    let (mut sum, mut known) = (0.0, 0.0);
    for corner in 0..8usize {
        let c = [corner & 1, corner >> 1 & 1, corner >> 2 & 1];
        let weight: f64 = (0..3)
            .map(|d| if c[d] == 1 { share[d] } else { 1.0 - share[d] })
            .product();
        let cell = grid.cell_index([0, 1, 2].map(|d| (low[d] + c[d]).min(grid.cells[d] - 1)));
        if held.mean[cell][3] != COVERED {
            known += weight;
            sum += weight * f64::from(cells[cell]);
        }
    }
    (known > 1e-9).then(|| sum / known)
}

/// The temperature in a plane of the design with its points and triangles
/// ([`Results::slice`]), bodies cut open too.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WarmSlice {
    pub points: Vec<Vec3>,
    /// °C.
    pub temperatures: Vec<f64>,
    pub triangles: Vec<[u32; 3]>,
}

/// The most points along a side of a section's picture.
const MOST_POINTS: usize = 400;

impl CoolingResults {
    /// The temperature where the plane through `origin` with `normal` (both of the
    /// design) cuts the second finest box, the bodies' inside with it.
    pub fn slice(&self, origin: Vec3, normal: Vec3) -> Option<WarmSlice> {
        let frame = &self.flow.frame;
        let (origin, normal) = (frame.point(origin), v3::unit(frame.vector(normal))?);
        let boxes = &self.flow.field.boxes;
        let grid = boxes.get(boxes.len().saturating_sub(2))?.grid;
        let along = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]
            .into_iter()
            .map(|axis: Vec3| v3::add_scaled(axis, normal, -v3::dot(axis, normal)))
            .find(|a| v3::norm(*a) > 0.1)
            .and_then(v3::unit)?;
        let across = v3::cross(normal, along);
        let mut low = [f64::INFINITY; 2];
        let mut high = [f64::NEG_INFINITY; 2];
        for corner in 0..8usize {
            let p = [0, 1, 2].map(|d| {
                let end = (corner >> d & 1) as f64 * grid.cells[d] as f64 * grid.size;
                grid.origin[d] + end - origin[d]
            });
            for (d, axis) in [along, across].into_iter().enumerate() {
                low[d] = low[d].min(v3::dot(p, axis));
                high[d] = high[d].max(v3::dot(p, axis));
            }
        }
        let widest = (high[0] - low[0]).max(high[1] - low[1]);
        let step = (0.5 * grid.size).max(widest / MOST_POINTS as f64);
        let count = [0, 1].map(|d| ((high[d] - low[d]) / step).ceil() as usize + 1);
        let mut slice = WarmSlice::default();
        let mut numbers = vec![None; count[0] * count[1]];
        for j in 0..count[1] {
            for i in 0..count[0] {
                let u = (low[0] + i as f64 * step).min(high[0]);
                let v = (low[1] + j as f64 * step).min(high[1]);
                let p = v3::add_scaled(v3::add_scaled(origin, along, u), across, v);
                let inside = (0..3).all(|d| {
                    let t = (p[d] - grid.origin[d]) / grid.size;
                    t >= -1e-9 && t <= grid.cells[d] as f64 + 1e-9
                });
                if let Some(warmth) = inside.then(|| self.warmth_at(p)).flatten() {
                    numbers[i + count[0] * j] = Some(slice.points.len() as u32);
                    slice.points.push(frame.point_back(p));
                    slice.temperatures.push(self.ambient + warmth);
                }
            }
        }
        for j in 1..count[1] {
            for i in 1..count[0] {
                let corner = |a: usize, b: usize| numbers[i - a + count[0] * (j - b)];
                if let [Some(a), Some(b), Some(c), Some(d)] =
                    [corner(1, 1), corner(0, 1), corner(0, 0), corner(1, 0)]
                {
                    slice.triangles.extend([[a, b, c], [a, c, d]]);
                }
            }
        }
        (!slice.triangles.is_empty()).then_some(slice)
    }
}

/// Said with every result outside the range the solver was compared with
/// measurements in.
pub const NOT_CHECKED: &str = "Not checked against measured heat sinks of this size and warmth. The real temperatures can be different: leave room, and measure the real thing.";

/// Said when a body's walls are too thin for the cells.
pub fn thin_words(name: &str) -> String {
    format!(
        "{name} is thinner than two cells in places, so the heat spreads through it more or less easily than in the real one. Smaller cells help."
    )
}

/// Said when gaps are too narrow for the cells.
pub const NARROW: &str = "Some gaps, such as those between fins, are narrower than four cells, so the air in them comes out slower or faster than it is. Smaller cells help.";

/// Said when the bodies are warmer than the method is right for.
pub const TOO_WARM: &str = "The bodies are more than 120 °C warmer than the air. The air's own changes with its temperature are left out, so the temperatures are rough.";

/// Said when the heat given is not the heat made.
pub const UNBALANCED: &str = "The bodies give off more than 1 % more or less heat than is made in them: the temperatures had not settled.";

/// What every cooling leaves out.
pub const LIMITS: [&str; 8] = [
    "The temperatures are those that settle in the end. How long the warming takes is not told.",
    "The air's density, viscosity and conductivity are those of the surrounding air. Its lift follows its temperature.",
    "Bodies that touch pass their heat on as if they were one piece. A real joint without paste or a pad is worse.",
    "Surfaces radiate to the surroundings as far as they see them. Warm bodies do not radiate to each other, nor to the inside of a case.",
    "The surroundings, such as walls and a table, have the air's temperature, and nothing stands near the bodies but what the study has.",
    "The air's small eddies are followed only as far as the cells show them. In a fast wind or behind a fan the real cooling is often better.",
    "A fan pushes the air evenly and straight through its face: no swirl, no hub. A vent is an evenly open plate.",
    "Walls and gaps thinner than the cells are not seen as they are.",
];
