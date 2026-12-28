// SPDX-License-Identifier: MIT
//! What is asked of a cooling solve (mitcad#6431): bodies that are heated or
//! held warm, in still air or a wind, with fans and vents; and the room of cells
//! laid around them.
//!
//! The room is the airflow's tunnel ([`crate::problem`]). In still air its X
//! runs up, where the warm air goes, so its long end is above the bodies.
//!
//! **Steps.** The solver's steps follow the fastest air expected: the wind's, a
//! fan's freely blowing, or what the warmth lifts, `sqrt(g b dT H)` over the
//! bodies' height. The warmth is found from the heat by the mean heat transfer
//! of an upright plate (Churchill and Chu, Int. J. Heat Mass Transfer 18 (1975)
//! 1323-1329) or of one along a wind (Pohlhausen's `0.664 Re^1/2 Pr^1/3`), with
//! radiation; it only sets the steps, and a flow that comes out faster is
//! stepped again with shorter ones.

use mitcad_airfoil::Air;
use mitcad_vec3::{self as v3, Vec3};

use crate::cuts::extent;
use crate::error::FlowError;
use crate::heat::{MOST_ZONES, Part, WarmLayout, WarmSide, WarmTank};
use crate::openings::{Opening, OpeningKind, Place};
use crate::problem::{CELLS_ACROSS, Detail, Frame, Laid, MOST_MACH, SPEED, stirred, volume};
use crate::sight::{Skin, sent, skin};
use crate::tank::{Layout, Side, Start};
use crate::thin;

/// Stefan and Boltzmann's constant, W/(m² K⁴).
const BOLTZMANN: f64 = 5.670_374_419e-8;
/// The standard gravity, m/s².
const GRAVITY: f64 = 9.806_65;
/// 0 °C in K.
pub const ZERO_CELSIUS: f64 = 273.15;
/// The heat capacity of dry air at constant pressure, J/(kg K): within 0.3 % of
/// it from -40 to 130 °C.
const CAPACITY: f64 = 1006.0;
/// The most diffusivity in cells squared per step: a slow, small case takes
/// shorter steps instead.
const MOST_DIFFUSIVITY: f64 = 0.1;
/// The least warmth the steps are set for (K).
const LEAST_WARMTH: f64 = 0.5;
/// The most warmth over the air's the solver is right for: beyond it the air's
/// own density and conductivity change too much along the way.
pub const MOST_WARMTH: f64 = 120.0;
/// The cells a gap needs.
const GAP_CELLS: f64 = 4.0;
/// The share of the bodies' surface that may face narrower gaps, or belong to
/// thinner walls.
const NARROW_SHARE: f64 = 0.05;

/// The Rayleigh numbers over the bodies' height of the measured heat sinks the
/// solver was compared with (the crate's README). None has run yet, so no
/// result is checked; the range follows them.
pub const MEASURED: Option<(f64, f64)> = None;

/// What heats a body.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum BodyHeat {
    /// Only what it touches.
    #[default]
    None,
    /// Heat made evenly in it (W).
    Power(f64),
    /// Held at a temperature (°C).
    Held(f64),
}

/// A body.
#[derive(Clone, Debug, PartialEq)]
pub struct CooledBody {
    /// Its closed surface in the design (mm), triangles counter-clockwise
    /// seen from outside.
    pub surface: Vec<[Vec3; 3]>,
    /// Each triangle's face, counted from 0 in the body.
    pub faces: Vec<u32>,
    /// W/(m K).
    pub conductivity: f64,
    /// The share of a black surface's heat it radiates, 0 to 1.
    pub emissivity: f64,
    pub heat: BodyHeat,
}

/// Bodies cooled by air.
#[derive(Clone, Debug, PartialEq)]
pub struct CoolingProblem {
    pub bodies: Vec<CooledBody>,
    pub openings: Vec<Opening>,
    /// The surrounding air's temperature (°C), which the surroundings have too.
    pub ambient: f64,
    /// Metres above the sea.
    pub height: f64,
    /// Where a wind blows to and its speed (m/s); none: still air.
    pub wind: Option<(Vec3, f64)>,
    /// Where things fall to.
    pub down: Vec3,
    pub detail: Detail,
}

/// The surrounding air.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WarmAir {
    pub air: Air,
    /// W/(m K).
    pub conductivity: f64,
    pub kelvin: f64,
}

impl WarmAir {
    /// The standard air's conductivity (U.S. Standard Atmosphere, 1976, (53)).
    pub fn at(height: f64, celsius: f64) -> Result<Self, String> {
        let air = Air::at(height, celsius)?;
        let kelvin = celsius + ZERO_CELSIUS;
        Ok(Self {
            air,
            conductivity: 2.646_38e-3 * kelvin.powf(1.5)
                / (kelvin + 245.4 * 10f64.powf(-12.0 / kelvin)),
            kelvin,
        })
    }

    /// The heat that warms a cubic metre by a kelvin (J).
    pub fn heat(&self) -> f64 {
        self.air.density * CAPACITY
    }

    /// m²/s, of its momentum and of its heat.
    pub fn viscosity(&self) -> f64 {
        self.air.viscosity / self.air.density
    }

    pub fn diffusivity(&self) -> f64 {
        self.conductivity / self.heat()
    }
}

/// The numbers of a cooling problem.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoolingNumbers {
    /// The bodies' middle dimension and their height (mm).
    pub length: f64,
    pub height: f64,
    pub cells_across: f64,
    /// mm.
    pub cell_size: f64,
    /// The bodies' surface (mm²).
    pub area: f64,
    /// The heat made in them (W).
    pub power: f64,
    /// The warmth the steps are set by (K).
    pub expected: f64,
    /// The speed one of the solver's units stands for (m/s).
    pub speed: f64,
    /// The first body whose walls are too thin for the cells, and whether gaps
    /// between the bodies' surfaces are.
    pub thin: Option<u32>,
    pub narrow: bool,
}

/// A cooling problem laid out.
pub struct Room {
    pub frame: Frame,
    pub numbers: CoolingNumbers,
    pub air: WarmAir,
    laid: Laid,
    /// The bodies in the room, and their faces with the body of each.
    pub(crate) bodies: Vec<Vec<[Vec3; 3]>>,
    faces: Vec<Vec<[Vec3; 3]>>,
    face_bodies: Vec<u32>,
    pub(crate) places: Vec<Place>,
    parts: Vec<CooledBody>,
    pub low: Vec3,
    pub high: Vec3,
    /// The solver's speed, in cells per step, and a step's time (s).
    pub speed: f64,
    pub step: f64,
    wind: Option<f64>,
    up: Vec3,
}

fn refuse<T>(why: impl Into<String>) -> Result<T, FlowError> {
    Err(FlowError::Setup(why.into()))
}

fn positive(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

/// Why an opening cannot be solved, if it cannot.
pub fn opening_problem(kind: &OpeningKind) -> Option<&'static str> {
    match kind {
        OpeningKind::Vent { open } => (!(open.is_finite() && *open > 0.0 && *open <= 1.0))
            .then_some("a vent's open share must be above 0 and at most 100 %"),
        OpeningKind::Fan { curve, .. } => {
            let finite = curve.iter().flatten().all(|v| v.is_finite() && *v >= 0.0);
            let rising = curve.windows(2).all(|w| w[1][0] > w[0][0]);
            let falling = curve.windows(2).all(|w| w[1][1] <= w[0][1]);
            if curve.len() < 2 || !finite {
                Some("a fan's curve needs at least two points of a flow and a pressure")
            } else if !rising || !falling {
                Some(
                    "along a fan's curve the flow must rise and the pressure must not: give the points in the order of their flow",
                )
            } else if curve[0][1] <= 0.0 {
                Some("a fan's curve must begin with a pressure above 0")
            } else {
                None
            }
        }
    }
}

impl Room {
    /// Lays the room out, refusing in words what cannot be solved. `slower`:
    /// how many times faster air than expected the steps are for.
    pub fn new(problem: &CoolingProblem, slower: f64) -> Result<Self, FlowError> {
        let air = WarmAir::at(problem.height, problem.ambient).or_else(refuse)?;
        let Some(down) = v3::unit(problem.down) else {
            return refuse("the study needs a direction things fall to");
        };
        if problem.bodies.is_empty() {
            return refuse("the study has no body to cool");
        }
        for body in &problem.bodies {
            if !body
                .surface
                .iter()
                .flatten()
                .flatten()
                .all(|v| v.is_finite())
            {
                return refuse("a body's surface has a point that is not finite");
            }
            if volume(&body.surface) <= 0.0 {
                return refuse("a body does not enclose a volume: only solid bodies are cooled");
            }
            if !positive(body.conductivity) {
                return refuse("a body's thermal conductivity must be positive");
            }
            if !(0.0..=1.0).contains(&body.emissivity) {
                return refuse("a surface's emissivity must be from 0 to 1");
            }
            match body.heat {
                BodyHeat::Power(power) if !power.is_finite() => {
                    return refuse("a body's heat must be a number");
                }
                BodyHeat::Held(held) if !(held.is_finite() && held > -ZERO_CELSIUS) => {
                    return refuse("a held temperature must be above absolute zero");
                }
                _ => {}
            }
        }
        if problem.openings.len() > MOST_ZONES {
            return refuse(format!(
                "a study takes at most {MOST_ZONES} fans and vents together"
            ));
        }
        for opening in &problem.openings {
            if let Some(why) = opening_problem(&opening.kind) {
                return refuse(why);
            }
        }
        let wind = match problem.wind {
            None => None,
            Some((direction, speed)) => {
                let Some(along) = v3::unit(direction) else {
                    return refuse("the wind needs a direction");
                };
                if !positive(speed) {
                    return refuse("the wind's speed must be positive");
                }
                if speed > MOST_MACH * air.air.sound {
                    return refuse(format!(
                        "the wind is {:.2} times as fast as sound: the cooling study holds the air at one density, which is right up to {MOST_MACH} times",
                        speed / air.air.sound
                    ));
                }
                Some((along, speed))
            }
        };
        let up = v3::scale(down, -1.0);
        let ahead = wind.map_or(up, |(along, _)| along);
        // Its Z as near up as the wind allows, else any across.
        let rest = v3::add_scaled(up, ahead, -v3::dot(up, ahead));
        let above = v3::unit(rest)
            .filter(|_| v3::norm(rest) > 0.1)
            .unwrap_or_else(|| {
                let least = (0..3)
                    .min_by(|a, b| ahead[*a].abs().total_cmp(&ahead[*b].abs()))
                    .unwrap_or(0);
                let mut axis = [0.0; 3];
                axis[least] = 1.0;
                v3::unit(v3::add_scaled(axis, ahead, -v3::dot(axis, ahead)))
                    .unwrap_or([0.0, 0.0, 1.0])
            });
        let axes = [ahead, v3::cross(above, ahead), above];
        let turned = Frame {
            origin: [0.0; 3],
            axes,
        };
        let (low, high) = extent(
            problem
                .bodies
                .iter()
                .flat_map(|b| b.surface.iter().flatten())
                .map(|p| turned.point(*p)),
        );
        let middle = [0, 1, 2].map(|d| 0.5 * (low[d] + high[d]));
        let half = [0, 1, 2].map(|d| 0.5 * (high[d] - low[d]));
        let frame = Frame {
            origin: turned.point_back(middle),
            axes,
        };
        let mut sizes = half.map(|v| 2.0 * v);
        sizes.sort_by(f64::total_cmp);
        let length = sizes[1];
        if !positive(length) {
            return refuse("the bodies have no size");
        }
        if let Detail::Cell(size) = problem.detail
            && !positive(size)
        {
            return refuse("the cell size must be positive");
        }
        let across = problem.detail.across(length);
        if across < CELLS_ACROSS.0 {
            return refuse(format!(
                "the cells are too large: {across:.1} across the bodies, at least {} are needed",
                CELLS_ACROSS.0
            ));
        }
        if across > CELLS_ACROSS.1 {
            return refuse(format!(
                "the cells are too small: {across:.0} across the bodies, at most {}",
                CELLS_ACROSS.1
            ));
        }
        let h = length / across;
        let placed = |t: &[Vec3; 3]| t.map(|p| frame.point(p));
        let bodies: Vec<Vec<[Vec3; 3]>> = problem
            .bodies
            .iter()
            .map(|body| body.surface.iter().map(placed).collect())
            .collect();
        let places = problem
            .openings
            .iter()
            .map(|opening| Place::of(opening.face.iter().map(placed).collect(), &bodies))
            .collect::<Result<Vec<_>, _>>()?;
        let mut faces: Vec<Vec<[Vec3; 3]>> = Vec::new();
        let mut face_bodies = Vec::new();
        for (index, body) in problem.bodies.iter().enumerate() {
            let first = faces.len();
            let count = body.faces.iter().max().map_or(1, |face| *face as usize + 1);
            faces.resize(first + count, Vec::new());
            face_bodies.resize(first + count, index as u32);
            for (number, triangle) in bodies[index].iter().enumerate() {
                let face = body.faces.get(number).map_or(0, |face| *face as usize);
                faces[first + face].push(*triangle);
            }
        }

        // The warmth and the speeds to expect.
        let area: f64 = bodies.iter().flatten().map(size_of).sum();
        let upward = frame.vector(up);
        let height = {
            let heights = bodies
                .iter()
                .flatten()
                .flatten()
                .map(|p| v3::dot(*p, upward));
            let (from, to) = heights.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
                (a.min(v), b.max(v))
            });
            to - from
        };
        let power: f64 = problem
            .bodies
            .iter()
            .map(|b| match b.heat {
                BodyHeat::Power(power) => power,
                _ => 0.0,
            })
            .sum();
        let held = problem
            .bodies
            .iter()
            .filter_map(|b| match b.heat {
                BodyHeat::Held(held) => Some((held - problem.ambient).abs()),
                _ => None,
            })
            .reduce(f64::max);
        let heated = problem
            .bodies
            .iter()
            .any(|b| matches!(b.heat, BodyHeat::Power(power) if power != 0.0));
        if !heated && held.is_none() {
            return refuse("nothing heats the bodies: give one its heat or a held temperature");
        }
        let emissivity =
            problem.bodies.iter().map(|b| b.emissivity).sum::<f64>() / problem.bodies.len() as f64;
        let powers: f64 = problem
            .bodies
            .iter()
            .map(|b| match b.heat {
                BodyHeat::Power(power) => power.abs(),
                _ => 0.0,
            })
            .sum();
        let warmed = warmth(
            &air,
            powers,
            area * 1e-6,
            height * 1e-3,
            wind.map(|(_, speed)| (speed, length * 1e-3)),
            emissivity,
        );
        let expected = warmed.max(held.unwrap_or(0.0)).max(LEAST_WARMTH);
        let lifted = (GRAVITY * expected / air.kelvin * height * 1e-3).sqrt();
        let blown = problem
            .openings
            .iter()
            .zip(&places)
            .map(|(opening, place)| match &opening.kind {
                OpeningKind::Fan { curve, .. } => {
                    curve.last().map_or(0.0, |p| p[0]) / (place.area * 1e-6)
                }
                OpeningKind::Vent { .. } => 0.0,
            })
            .fold(0.0, f64::max);
        if blown > MOST_MACH * air.air.sound {
            return refuse("a fan's curve blows faster through its face than the study can follow");
        }
        let fastest = slower * lifted.max(blown).max(wind.map_or(0.0, |(_, speed)| speed));
        let most = MOST_DIFFUSIVITY * fastest * h * 1e-3 / air.diffusivity();
        let speed = SPEED.min(most);
        let step = speed * h * 1e-3 / fastest;

        let thin = bodies
            .iter()
            .position(|body| thin::thin_share(body, 2.0 * h) > NARROW_SHARE)
            .map(|body| body as u32);
        let narrow = {
            // Turned inside out, the walls of the bodies are the gaps between
            // them.
            let turned: Vec<[Vec3; 3]> = bodies
                .iter()
                .flatten()
                .map(|[a, b, c]| [*a, *c, *b])
                .collect();
            thin::narrow_share(&turned, GAP_CELLS * h) > NARROW_SHARE
        };
        let (laid, _) = Laid::around(length, half, h, None);
        Ok(Self {
            frame,
            numbers: CoolingNumbers {
                length,
                height,
                cells_across: across,
                cell_size: h,
                area,
                power,
                expected,
                speed: fastest,
                thin,
                narrow,
            },
            air,
            laid,
            bodies,
            faces,
            face_bodies,
            places,
            parts: problem.bodies.clone(),
            low: half.map(|v| -v),
            high: half,
            speed,
            step,
            wind: wind.map(|(_, speed)| speed),
            up: upward,
        })
    }

    /// The cells the solve keeps, with the layers around the boxes.
    pub fn cells(&self) -> usize {
        self.laid.count()
    }

    /// The bytes a solve needs: the airflow's, two temperatures, the velocity
    /// and the kinds beside each cell, the mean's, and the bodies' records.
    pub fn memory(&self) -> u64 {
        const BYTES: usize = 27 * 4 + 4 + 16 + 8 + 16 + 4 + 4;
        const RECORD: f64 = 4.0 * crate::heat::CELL_WORDS as f64 + 16.0;
        let volume: f64 = self.bodies.iter().map(|b| volume(b)).sum();
        let own = volume / self.numbers.cell_size.powi(3);
        (self.cells() * BYTES) as u64 + (own * RECORD) as u64
    }

    /// The cell updates in one step of the outermost box.
    pub fn updates(&self) -> f64 {
        self.laid.updates()
    }

    /// Lengths of the bodies the solver's speed travels in one step of the
    /// outermost box.
    pub fn travel(&self) -> f64 {
        self.speed * self.laid.substeps() as f64 / self.numbers.cells_across
    }

    /// Watts in one of the finest box's heats a step.
    pub fn watts(&self) -> f64 {
        self.air.heat() * (self.numbers.cell_size * 1e-3).powi(3) / self.step
    }

    /// The Rayleigh number of a warmth (K) over the bodies' height.
    pub fn rayleigh(&self, warmth: f64) -> f64 {
        rayleigh(&self.air, warmth, self.numbers.height * 1e-3)
    }

    /// Whether a wind blows.
    pub fn windy(&self) -> bool {
        self.wind.is_some()
    }

    /// Each face's body.
    pub(crate) fn face_bodies(&self) -> &[u32] {
        &self.face_bodies
    }

    /// The boxes ready to step.
    pub fn warm_tank(&self) -> Result<WarmTank, FlowError> {
        self.warm_tank_until(&|| false)
    }

    /// [`Room::warm_tank`] that ends with [`FlowError::Cancelled`] soon after
    /// `stop` says so (mitcad#7063).
    pub fn warm_tank_until(&self, stop: &(dyn Fn() -> bool + Sync)) -> Result<WarmTank, FlowError> {
        Ok(self.tank(1, stop)?.0)
    }

    /// The boxes ready to step, and the bodies' skin. Ends with
    /// [`FlowError::Cancelled`] soon after `stop` says so: it looks while it
    /// finds the bodies in each box's cells, at each plane of the cells filled
    /// and of their heat, and while it finds what the bodies' surface sees.
    pub(crate) fn tank(
        &self,
        threads: usize,
        stop: &(dyn Fn() -> bool + Sync),
    ) -> Result<(WarmTank, Skin), FlowError> {
        let h = self.numbers.cell_size * 1e-3;
        let in_steps = self.step / (h * h);
        let still = [0.0; 3];
        let blows = self
            .wind
            .map_or(0.0, |wind| self.speed * wind / self.numbers.speed);
        let along = [blows, 0.0, 0.0];
        let far = || Side::Far(if blows > 0.0 { along } else { still });
        let start = if blows > 0.0 {
            stirred(blows, self.low, self.high, self.numbers.length)
        } else {
            Start::Uniform(still)
        };
        let lift = GRAVITY / self.air.kelvin * self.step * self.step / h;
        let watts = self.watts();
        let layout = WarmLayout {
            layout: Layout {
                origin: self.laid.origin,
                size: self.numbers.cell_size * self.laid.substeps() as f64,
                cells: self.laid.cells,
                boxes: self.laid.boxes.clone(),
                sides: [[far(), Side::Outlet], [far(), far()], [far(), far()]],
                viscosity: self.air.viscosity() * in_steps,
                bodies: &nothing,
                start,
                centre: [0.0; 3],
            },
            bodies: &self.bodies,
            parts: self
                .parts
                .iter()
                .map(|body| Part {
                    ratio: self.air.conductivity / body.conductivity,
                    source: match body.heat {
                        BodyHeat::Power(power) => power / watts,
                        _ => 0.0,
                    },
                    held: match body.heat {
                        BodyHeat::Held(held) => Some(held + ZERO_CELSIUS - self.air.kelvin),
                        _ => None,
                    },
                })
                .collect(),
            places: self.places.clone(),
            sides: [[WarmSide::Open; 2]; 3],
            alpha: self.air.diffusivity() * in_steps,
            lift: v3::scale(self.up, lift),
            ambient: self.air.kelvin,
        };
        let mut warm = WarmTank::new_until(layout, stop)?;
        for (count, body) in warm.counts.iter().zip(&self.parts) {
            if *count == 0 && body.heat != BodyHeat::None {
                return refuse(
                    "a heated body is thinner than the cells, so they do not see it: choose more detail",
                );
            }
        }
        for zone in &warm.zones {
            if zone.cells.is_empty() {
                return refuse(
                    "a fan or a vent is smaller than the cells, so they do not see it: choose more detail",
                );
            }
        }
        let finest = warm.heat.len() - 1;
        let found = skin(
            &warm.shape,
            &warm.tank.levels[finest],
            &warm.heat[finest],
            &self.faces,
            &self.face_bodies,
            threads,
            stop,
        );
        let Some((skin, seen)) = found else {
            return Err(FlowError::Cancelled);
        };
        let heat = &mut warm.heat[finest];
        for (own, [area, seen]) in heat.cells[..heat.solids].iter_mut().zip(&seen) {
            let emissivity = self.parts[own.body as usize].emissivity;
            own.loss = (sent(emissivity, *seen) * BOLTZMANN * area * 1e-6 / watts) as f32;
        }
        Ok((warm, skin))
    }
}

/// No bodies: a cooling tank takes them from its own list.
pub(crate) fn nothing(grid: &mitcad_voxel::VoxelGrid) -> crate::tank::Cuts {
    crate::tank::Cuts {
        solid: vec![false; grid.cell_count()],
        links: Default::default(),
    }
}

fn size_of([a, b, c]: &[Vec3; 3]) -> f64 {
    0.5 * v3::norm(v3::cross(v3::sub(*b, *a), v3::sub(*c, *a)))
}

fn rayleigh(air: &WarmAir, warmth: f64, height: f64) -> f64 {
    GRAVITY * warmth.abs() / air.kelvin * height.powi(3) / (air.viscosity() * air.diffusivity())
}

/// The warmth (K) at which a surface of `area` (m²) and `height` (m) gives
/// `power` (W) to the air and by radiation; `wind`: its speed and the length
/// along it (m).
fn warmth(
    air: &WarmAir,
    power: f64,
    area: f64,
    height: f64,
    wind: Option<(f64, f64)>,
    emissivity: f64,
) -> f64 {
    if power <= 0.0 {
        return 0.0;
    }
    let prandtl = air.viscosity() / air.diffusivity();
    let shape = (1.0 + (0.492 / prandtl).powf(9.0 / 16.0)).powf(4.0 / 9.0);
    let blown = wind.map_or(0.0, |(speed, length)| {
        let reynolds = speed * length / air.viscosity();
        0.664 * reynolds.sqrt() * prandtl.cbrt() * air.conductivity / length
    });
    let given = |warm: f64| {
        let nusselt = 0.68 + 0.67 * rayleigh(air, warm, height).powf(0.25) / shape;
        let still = nusselt * air.conductivity / height;
        let kelvin = air.kelvin + warm;
        let sent = emissivity * BOLTZMANN * (kelvin.powi(4) - air.kelvin.powi(4));
        (still.max(blown) * warm + sent) * area
    };
    // The heat given grows with the warmth: halved until it is found.
    let (mut low, mut high) = (0.0, 5000.0);
    for _ in 0..60 {
        let middle = 0.5 * (low + high);
        if given(middle) < power {
            low = middle;
        } else {
            high = middle;
        }
    }
    high
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_air_has_its_tabled_values() {
        // At 26.85 °C: 26.3e-3 W/(m K), Pr 0.707 (Incropera, table A.4).
        let air = WarmAir::at(0.0, 26.85).expect("air");
        assert!((air.conductivity - 26.3e-3).abs() < 0.3e-3, "{air:?}");
        let prandtl = air.viscosity() / air.diffusivity();
        assert!((prandtl - 0.707).abs() < 0.01, "{prandtl}");
    }

    #[test]
    fn a_curve_that_rises_or_is_short_is_refused() {
        let fan = |curve: &[[f64; 2]]| {
            opening_problem(&OpeningKind::Fan {
                curve: curve.to_vec(),
                inward: false,
            })
        };
        assert_eq!(fan(&[[0.0, 30.0], [0.01, 0.0]]), None);
        assert!(fan(&[[0.0, 30.0]]).is_some());
        assert!(fan(&[[0.0, 10.0], [0.01, 20.0]]).is_some());
        assert!(fan(&[[0.01, 30.0], [0.0, 20.0]]).is_some());
        assert!(fan(&[[0.0, 0.0], [0.01, 0.0]]).is_some());
        assert!(opening_problem(&OpeningKind::Vent { open: 0.0 }).is_some());
        assert_eq!(opening_problem(&OpeningKind::Vent { open: 1.0 }), None);
    }
}
