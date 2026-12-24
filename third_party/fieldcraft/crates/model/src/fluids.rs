//! Fluid domains: the box a fluid step solves the flow in.
//!
//! A [`FluidDomain`] is an axis-aligned box filled with a fluid material and divided into cubic
//! cells of one spacing. Each of the six box faces carries a [`FaceCondition`] (a wall, a moving
//! or slip wall, a velocity inlet, a pressure outlet, or a periodic pair). Solid bodies of the
//! geometry placed in the box ([`FluidDomain::obstacles`], by body name) take their cells out of
//! the fluid; their faces are no-slip walls unless a [`SurfaceBoundary`] names one as a moving
//! wall. The forces the fluid exerts on every face are a fluid step's result.
//!
//! Like the rest of the model this is solver-neutral and unit-consistent: lengths, velocities,
//! pressures and accelerations are in the model's unit system, and the solver chooses its own
//! scaled units from them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::fluid_zones::{ActuatorDisk, Fan, PorousZone};
use crate::geometry::{Entity, GeometryRef};
use crate::loads::SurfaceRadiation;
use crate::{
    Error, Material, Model, Result, context, finite, insert_new, nonnegative, not_in_use, positive, remove_existing, replace_existing, require,
};

/// Most obstacle bodies in one domain.
pub const MAX_OBSTACLES: usize = 1000;

/// Most thin walls in one domain.
pub const MAX_BAFFLES: usize = 64;

/// Most surface conditions in one domain.
pub const MAX_SURFACE_CONDITIONS: usize = 10_000;

/// Most cells along one side of a domain: the cell count is the product of the three, so this
/// bounds every count derived from a domain before the solver applies its own caps.
pub const MAX_CELLS_PER_SIDE: u64 = 1 << 20;

/// How far the box extent may be from a whole number of spacings, relative to the spacing.
const WHOLE_CELLS_TOLERANCE: f64 = 1e-6; // unit-factors: relative to the spacing
/// How far off a fan's middle a symmetry plane may cut it, relative to its extent.
const SYMMETRIC_CUT: f64 = 1e-9; // unit-factors: relative to the fan's extent
/// How near a part's end may be to a symmetry plane and still be on it (it ends at the plane, so
/// reaches it without crossing it), relative to the spacing: the round-off of coordinates the
/// plane and the part were both built from.
const ON_PLANE: f64 = 1e-6; // unit-factors: relative to the spacing

/// A face of the domain box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoxFace {
    XMin,
    XMax,
    YMin,
    YMax,
    ZMin,
    ZMax,
}

impl BoxFace {
    pub const ALL: [BoxFace; 6] = [BoxFace::XMin, BoxFace::XMax, BoxFace::YMin, BoxFace::YMax, BoxFace::ZMin, BoxFace::ZMax];

    /// The axis normal to the face: 0, 1 or 2.
    pub fn axis(self) -> usize {
        match self {
            BoxFace::XMin | BoxFace::XMax => 0,
            BoxFace::YMin | BoxFace::YMax => 1,
            BoxFace::ZMin | BoxFace::ZMax => 2,
        }
    }

    /// Whether the face is at the upper end of its axis.
    pub fn is_max(self) -> bool {
        matches!(self, BoxFace::XMax | BoxFace::YMax | BoxFace::ZMax)
    }

    /// The face across the box.
    pub fn opposite(self) -> BoxFace {
        match self {
            BoxFace::XMin => BoxFace::XMax,
            BoxFace::XMax => BoxFace::XMin,
            BoxFace::YMin => BoxFace::YMax,
            BoxFace::YMax => BoxFace::YMin,
            BoxFace::ZMin => BoxFace::ZMax,
            BoxFace::ZMax => BoxFace::ZMin,
        }
    }

    /// `x_min`, `x_max`, …
    pub fn name(self) -> &'static str {
        match self {
            BoxFace::XMin => "x_min",
            BoxFace::XMax => "x_max",
            BoxFace::YMin => "y_min",
            BoxFace::YMax => "y_max",
            BoxFace::ZMin => "z_min",
            BoxFace::ZMax => "z_max",
        }
    }

    /// The face's index in [`BoxFace::ALL`].
    pub fn index(self) -> usize {
        2 * self.axis() + usize::from(self.is_max())
    }

    /// The face of `axis` (0, 1, 2; larger values mean z) at its upper end when `max`.
    pub fn of(axis: usize, max: bool) -> BoxFace {
        match (axis, max) {
            (0, false) => BoxFace::XMin,
            (0, true) => BoxFace::XMax,
            (1, false) => BoxFace::YMin,
            (1, true) => BoxFace::YMax,
            (_, false) => BoxFace::ZMin,
            (_, true) => BoxFace::ZMax,
        }
    }
}

/// How a velocity inlet's velocity varies over its face.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Profile {
    /// The same velocity everywhere on the face.
    #[default]
    Uniform,
    /// The velocity times `4 s (1 − s)` across each direction of the face that ends at walls
    /// (not periodic), `s` from 0 to 1 across the box: fully developed laminar flow between
    /// plates (one such direction) or in a rectangular duct approximated by the product (two).
    /// The given velocity is the peak. A direction that ends at a symmetry plane is the half of
    /// the whole model's: the profile peaks at the plane.
    Parabolic,
}

/// The condition on a face of the domain box.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum FaceCondition {
    /// A no-slip wall at rest.
    Wall {},
    /// A no-slip wall sliding in its own plane (the velocity has no component normal to the
    /// face).
    MovingWall { velocity: [f64; 3] },
    /// A frictionless wall: no flow through it, no shear.
    Slip {},
    /// A symmetry plane: half of a symmetric model is solved, the box face its mirror plane. The
    /// flow is the slip face's (no flow through it, no shear), and no heat crosses it, neither
    /// in the fluid nor in a conducting solid it cuts: its thermal condition is adiabatic, always
    /// ([`FluidDomain::symmetry_warnings`] lists the inputs that would break the symmetry).
    Symmetry {},
    /// A velocity inlet (or outlet, if the velocity points out of the box).
    Velocity {
        velocity: [f64; 3],
        #[serde(default, skip_serializing_if = "is_uniform")]
        profile: Profile,
    },
    /// A pressure outlet (or inlet) at this gauge pressure.
    Pressure {
        pressure: f64,
        /// How the flow leaves through the face (default: uniform).
        #[serde(default, skip_serializing_if = "Outflow::is_uniform")]
        outflow: Outflow,
        /// A characteristic outflow's relaxation σ, above 0 and at most 1 (left out:
        /// [`Outflow::CHARACTERISTIC_SIGMA`]); refused with any other outflow.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sigma: Option<f64>,
    },
    /// What leaves through this face enters through the opposite one, which must be periodic too.
    Periodic {},
}

/// How the flow leaves through a pressure face.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outflow {
    /// The face at the given pressure, the flow crossing it normally, its velocity set by that
    /// pressure. Where a wake that has not recovered reaches the face, the speed jumps in the last
    /// cell layer.
    #[default]
    Uniform,
    /// The face at the given pressure, the flow leaving it as it arrives: its velocity, normal and
    /// tangential, is carried out from inside by a convective outflow condition. Where the flow
    /// comes back in, as the uniform outlet. For outlets that a wake or vortices reach.
    Convective,
    /// As the uniform outlet, but partially non-reflecting: each cell's density and normal
    /// velocity follow a characteristic balance, so an outgoing pressure wave leaves instead of
    /// coming back, while the pressure relaxes towards the given one at a rate set by `sigma`.
    /// For acoustic waves and start-up transients; CPU only, without checkpoints.
    Characteristic,
}

impl Outflow {
    /// A characteristic outflow's σ when the face gives none.
    pub const CHARACTERISTIC_SIGMA: f64 = 0.25;

    pub fn is_uniform(&self) -> bool {
        *self == Outflow::Uniform
    }
}

fn is_uniform(p: &Profile) -> bool {
    *p == Profile::Uniform
}

impl Default for FaceCondition {
    fn default() -> Self {
        FaceCondition::Wall {}
    }
}

impl FaceCondition {
    /// `wall`, `moving_wall`, `slip`, `symmetry`, `velocity`, `pressure` or `periodic`.
    pub fn name(&self) -> &'static str {
        match self {
            FaceCondition::Wall {} => "wall",
            FaceCondition::MovingWall { .. } => "moving_wall",
            FaceCondition::Slip {} => "slip",
            FaceCondition::Symmetry {} => "symmetry",
            FaceCondition::Velocity { .. } => "velocity",
            FaceCondition::Pressure { .. } => "pressure",
            FaceCondition::Periodic {} => "periodic",
        }
    }

    /// Whether the flow slips along the face without crossing it: a slip face or a symmetry
    /// plane.
    pub fn is_slip(&self) -> bool {
        matches!(self, FaceCondition::Slip {} | FaceCondition::Symmetry {})
    }

    pub fn is_symmetry(&self) -> bool {
        matches!(self, FaceCondition::Symmetry {})
    }

    fn validate(&self, face: BoxFace) -> Result<()> {
        match *self {
            FaceCondition::Wall {} | FaceCondition::Slip {} | FaceCondition::Symmetry {} | FaceCondition::Periodic {} => Ok(()),
            FaceCondition::MovingWall { velocity } => {
                vector("wall velocity", velocity)?;
                if velocity.get(face.axis()).is_some_and(|v| *v != 0.0) {
                    return Err(Error::Invalid(format!(
                        "a moving wall slides in its own plane: the {} component of its velocity must be 0",
                        ["x", "y", "z"].get(face.axis()).copied().unwrap_or("normal")
                    )));
                }
                Ok(())
            }
            FaceCondition::Velocity { velocity, .. } => vector("inlet velocity", velocity).map(|_| ()),
            FaceCondition::Pressure { pressure, outflow, sigma } => {
                finite("pressure", pressure)?;
                match (outflow, sigma) {
                    (Outflow::Characteristic, Some(s)) if !(s > 0.0 && s <= 1.0) => {
                        Err(Error::Invalid(format!("the characteristic outflow's sigma is {s}: give one above 0 and at most 1")))
                    }
                    (Outflow::Uniform | Outflow::Convective, Some(_)) => Err(Error::Invalid(
                        "sigma belongs to a characteristic outflow only: give `\"outflow\": \"characteristic\"` or leave sigma out".into(),
                    )),
                    _ => Ok(()),
                }
            }
        }
    }
}

/// The conditions on the six faces of the box; every face is a wall unless given.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BoxFaces {
    pub x_min: FaceCondition,
    pub x_max: FaceCondition,
    pub y_min: FaceCondition,
    pub y_max: FaceCondition,
    pub z_min: FaceCondition,
    pub z_max: FaceCondition,
}

impl BoxFaces {
    pub fn get(&self, face: BoxFace) -> &FaceCondition {
        match face {
            BoxFace::XMin => &self.x_min,
            BoxFace::XMax => &self.x_max,
            BoxFace::YMin => &self.y_min,
            BoxFace::YMax => &self.y_max,
            BoxFace::ZMin => &self.z_min,
            BoxFace::ZMax => &self.z_max,
        }
    }

    pub fn get_mut(&mut self, face: BoxFace) -> &mut FaceCondition {
        match face {
            BoxFace::XMin => &mut self.x_min,
            BoxFace::XMax => &mut self.x_max,
            BoxFace::YMin => &mut self.y_min,
            BoxFace::YMax => &mut self.y_max,
            BoxFace::ZMin => &mut self.z_min,
            BoxFace::ZMax => &mut self.z_max,
        }
    }

    /// Whether the faces of `axis` (0, 1, 2) are a periodic pair.
    pub fn periodic(&self, axis: usize) -> bool {
        BoxFace::ALL.iter().any(|f| f.axis() == axis && matches!(self.get(*f), FaceCondition::Periodic {}))
    }
}

/// The condition on a face of an obstacle body.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum SurfaceCondition {
    /// A no-slip wall at rest (every obstacle face is one unless told otherwise).
    Wall {},
    /// A no-slip wall moving with this velocity (tangential motion of a rotating or sliding
    /// surface; the body itself does not move).
    MovingWall { velocity: [f64; 3] },
}

/// A condition on one named face of an obstacle body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurfaceBoundary {
    /// `{"body": "Body1", "face": "F2:top"}`; the face name also selects its split pieces
    /// (`F2:top#0`, …), as in sets.
    pub face: GeometryRef,
    pub condition: SurfaceCondition,
}

/// What a boundary does to the fluid's temperature.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ThermalCondition {
    /// No heat crosses it (every boundary, unless told otherwise); at an inlet the fluid enters
    /// at the initial temperature, at an outlet it leaves at the temperature it has.
    Adiabatic {},
    /// Held at this temperature (at an inlet, the fluid enters at it).
    Temperature { value: f64 },
    /// A heat flux into the fluid (power per area; negative draws heat out).
    Flux { value: f64 },
}

impl ThermalCondition {
    pub fn name(&self) -> &'static str {
        match self {
            ThermalCondition::Adiabatic {} => "adiabatic",
            ThermalCondition::Temperature { .. } => "temperature",
            ThermalCondition::Flux { .. } => "flux",
        }
    }

    fn validate(&self) -> Result<()> {
        match self {
            ThermalCondition::Adiabatic {} => Ok(()),
            ThermalCondition::Temperature { value } | ThermalCondition::Flux { value } => finite(self.name(), *value).map(|_| ()),
        }
    }
}

impl Default for ThermalCondition {
    fn default() -> Self {
        ThermalCondition::Adiabatic {}
    }
}

/// The thermal condition of each box face.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BoxThermalFaces {
    pub x_min: ThermalCondition,
    pub x_max: ThermalCondition,
    pub y_min: ThermalCondition,
    pub y_max: ThermalCondition,
    pub z_min: ThermalCondition,
    pub z_max: ThermalCondition,
}

impl BoxThermalFaces {
    pub fn get(&self, face: BoxFace) -> &ThermalCondition {
        match face {
            BoxFace::XMin => &self.x_min,
            BoxFace::XMax => &self.x_max,
            BoxFace::YMin => &self.y_min,
            BoxFace::YMax => &self.y_max,
            BoxFace::ZMin => &self.z_min,
            BoxFace::ZMax => &self.z_max,
        }
    }

    pub fn get_mut(&mut self, face: BoxFace) -> &mut ThermalCondition {
        match face {
            BoxFace::XMin => &mut self.x_min,
            BoxFace::XMax => &mut self.x_max,
            BoxFace::YMin => &mut self.y_min,
            BoxFace::YMax => &mut self.y_max,
            BoxFace::ZMin => &mut self.z_min,
            BoxFace::ZMax => &mut self.z_max,
        }
    }
}

/// A thermal condition on one named face of an obstacle body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurfaceThermalBoundary {
    pub face: GeometryRef,
    pub condition: ThermalCondition,
}

/// An obstacle that conducts heat (conjugate heat transfer): its cells carry a temperature that
/// diffuses with its material's conductivity and heat capacity, coupled to the fluid's
/// temperature across every face it shares with the fluid (the temperature and the heat flux are
/// continuous there), and it may generate heat (a component's power).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConductingSolid {
    /// An obstacle body of the domain.
    pub body: String,
    /// A material with a density, a conductivity (isotropic, or orthotropic along the domain's
    /// axes: a board's in-plane and through-thickness values) and a specific heat.
    pub material: String,
    /// The heat it generates (power), spread evenly over its volume; negative draws heat out.
    #[serde(default, skip_serializing_if = "crate::contact::is_zero")]
    pub power: f64,
    /// The highest temperature the component may reach (kelvin; a junction or case limit): the
    /// solve reports its peak against it. None for no limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<f64>,
    /// Radiation from its faces that touch the fluid to surroundings at an ambient temperature,
    /// through the fluid (taken as transparent). None: it loses heat only to the fluid and the
    /// walls it touches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radiation: Option<SurfaceRadiation>,
}

/// A thin layer of thermal interface material between two touching conducting solids (a paste,
/// a pad, a gap filler): not resolved in the lattice, it adds its resistance to every face
/// between cells of the two bodies. Given either as a resistance per area or as the layer's
/// thickness and conductivity (`R = t / k`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThermalContact {
    /// Two conducting solids of the domain.
    pub bodies: [String; 2],
    /// The resistance per area (K·m²/W).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resistance: Option<f64>,
    /// The layer's thickness, with its `conductivity`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thickness: Option<f64>,
    /// The layer's conductivity, with its `thickness`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conductivity: Option<f64>,
}

impl ThermalContact {
    /// The resistance per area, from whichever form the contact is given in (zero when it is
    /// given in neither: [`ThermalContact::validate`] refuses that).
    pub fn resistance(&self) -> f64 {
        match (self.resistance, self.thickness, self.conductivity) {
            (Some(r), ..) => r,
            (None, Some(t), Some(k)) => t / k,
            _ => 0.0,
        }
    }

    fn validate(&self) -> Result<()> {
        match (self.resistance, self.thickness, self.conductivity) {
            (Some(r), None, None) => {
                positive("resistance", r)?;
            }
            (None, Some(t), Some(k)) => {
                positive("thickness", t)?;
                positive("conductivity", k)?;
                positive("resistance (thickness over conductivity)", t / k)?;
            }
            _ => {
                return Err(Error::Invalid(
                    "give either a `resistance` per area or a layer's `thickness` and `conductivity`, not both or neither".into(),
                ));
            }
        }
        if self.bodies[0] == self.bodies[1] {
            return Err(Error::Invalid(format!("a contact joins two bodies; `{}` is named twice", self.bodies[0])));
        }
        Ok(())
    }

    /// Whether it joins `a` and `b`, in either order.
    pub fn joins(&self, a: &str, b: &str) -> bool {
        let [x, y] = &self.bodies;
        (x == a && y == b) || (x == b && y == a)
    }

    fn name(&self) -> String {
        format!("{}–{}", self.bodies[0], self.bodies[1])
    }
}

/// A full-span planar, no-slip sheet between fluid cells. Its position must lie on a
/// lattice face. The sheet has no thermal storage or in-plane conduction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThinWall {
    pub name: String,
    pub axis: crate::Axis,
    pub position: f64,
    /// Conductance per area (W/(m² K)); zero is an insulating baffle.
    pub conductance: f64,
}

/// Heat in the fluid: a temperature field advected with the flow and diffused with the
/// material's diffusivity k / (ρ c), its conditions on the boundaries, and buoyancy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FluidThermal {
    /// The temperature everywhere at the start (kelvin; 0 °C when left out), and the reference
    /// of the buoyancy.
    pub initial_temperature: f64,
    /// Gravity for the buoyancy (Boussinesq: a force per mass of −β (T − T₀) g on the fluid);
    /// zero for none. Separate from the domain's `acceleration`, which is a plain body force.
    pub gravity: [f64; 3],
    /// The fluid's volumetric thermal expansion coefficient β (per temperature); needed with
    /// a gravity.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expansion: Option<f64>,
    pub faces: BoxThermalFaces,
    /// Conditions on named faces of the obstacles (adiabatic unless listed).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub surfaces: Vec<SurfaceThermalBoundary>,
    /// Obstacles that conduct heat; the others are walls with the conditions in `surfaces`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub solids: Vec<ConductingSolid>,
    /// Thermal interface layers between touching conducting solids; touching solids not listed
    /// are in perfect contact.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub contacts: Vec<ThermalContact>,
    /// The temperature (kelvin) the lattice-Boltzmann scheme's temperature lattice counts from:
    /// its walls are not invariant under a shift of the temperature scale, so this is part of
    /// the model, never of how it is shown. 0 °C, the scale the scheme was verified on; a model
    /// from before SI storage keeps the zero of the system it was typed in (0 K for
    /// m-kg-s-N-Pa, 0 °F for in-lbf-s-psi), so it solves as it did.
    #[serde(skip_serializing_if = "is_celsius_zero")]
    pub temperature_zero: f64,
}

fn is_celsius_zero(t: &f64) -> bool {
    *t == crate::units::CELSIUS_ZERO
}

impl Default for FluidThermal {
    fn default() -> Self {
        FluidThermal {
            initial_temperature: crate::units::CELSIUS_ZERO,
            gravity: [0.0; 3],
            expansion: None,
            faces: BoxThermalFaces::default(),
            surfaces: Vec::new(),
            solids: Vec::new(),
            contacts: Vec::new(),
            temperature_zero: crate::units::CELSIUS_ZERO,
        }
    }
}

impl FluidThermal {
    fn validate(&self, obstacles: &[String]) -> Result<()> {
        finite("initial temperature", self.initial_temperature)?;
        finite("temperature zero", self.temperature_zero)?;
        vector("gravity", self.gravity)?;
        if let Some(b) = self.expansion {
            finite("expansion coefficient", b)?;
            if b < 0.0 {
                return Err(Error::Invalid(format!("the expansion coefficient {b} is negative")));
            }
        }
        if self.gravity != [0.0; 3] && self.expansion.is_none() {
            return Err(Error::Invalid("buoyancy needs the fluid's expansion coefficient (`expansion`) with its gravity".into()));
        }
        for face in BoxFace::ALL {
            self.faces.get(face).validate().map_err(|e| context("box face", face.name(), e))?;
        }
        if self.surfaces.len() > MAX_SURFACE_CONDITIONS {
            return Err(Error::Limit(format!("a fluid domain holds at most {MAX_SURFACE_CONDITIONS} thermal surface conditions")));
        }
        for (i, s) in self.surfaces.iter().enumerate() {
            s.condition.validate()?;
            if !matches!(s.face.entity, Entity::Face(_)) {
                return Err(Error::Invalid(format!("thermal conditions go on faces, not on the {}", s.face)));
            }
            if !obstacles.contains(&s.face.body) {
                return Err(Error::Invalid(format!(
                    "the {} is not on an obstacle of the domain (list body `{}` in `obstacles`)",
                    s.face, s.face.body
                )));
            }
            if self.surfaces.get(..i).is_some_and(|before| before.iter().any(|b| b.face == s.face)) {
                return Err(Error::Invalid(format!("the {} has two thermal conditions", s.face)));
            }
            if self.solids.iter().any(|c| c.body == s.face.body) {
                return Err(Error::Invalid(format!(
                    "the {} is on a conducting solid: its faces exchange heat with the fluid, so they take no thermal condition",
                    s.face
                )));
            }
        }
        for (i, c) in self.solids.iter().enumerate() {
            finite("power", c.power).map_err(|e| context("conducting solid", &c.body, e))?;
            if let Some(limit) = c.limit {
                finite("temperature limit", limit).map_err(|e| context("conducting solid", &c.body, e))?;
                if limit <= 0.0 {
                    return Err(context(
                        "conducting solid",
                        &c.body,
                        Error::Invalid(format!("the temperature limit {limit} K is not above absolute zero")),
                    ));
                }
            }
            if let Some(rad) = &c.radiation {
                rad.validate().map_err(|e| context("conducting solid", &c.body, e))?;
            }
            if !obstacles.contains(&c.body) {
                return Err(Error::Invalid(format!("conducting solid `{}` is not an obstacle of the domain (list it in `obstacles`)", c.body)));
            }
            if self.solids.get(..i).is_some_and(|before| before.iter().any(|b| b.body == c.body)) {
                return Err(Error::Invalid(format!("conducting solid `{}` is listed twice", c.body)));
            }
        }
        if self.contacts.len() > MAX_SURFACE_CONDITIONS {
            return Err(Error::Limit(format!("a fluid domain holds at most {MAX_SURFACE_CONDITIONS} thermal contacts")));
        }
        for (i, c) in self.contacts.iter().enumerate() {
            c.validate().map_err(|e| context("thermal contact", &c.name(), e))?;
            for body in &c.bodies {
                if !self.solids.iter().any(|s| s.body == *body) {
                    return Err(context(
                        "thermal contact",
                        &c.name(),
                        Error::Invalid(format!("`{body}` is not a conducting solid of the domain (list it in `solids`)")),
                    ));
                }
            }
            if self.contacts.get(..i).is_some_and(|before| before.iter().any(|b| b.joins(&c.bodies[0], &c.bodies[1]))) {
                return Err(context("thermal contact", &c.name(), Error::Invalid("the two bodies have a contact already".into())));
            }
        }
        Ok(())
    }
}

/// What a conducting solid needs of its material: a density, a conductivity and a specific heat
/// (the material keeps them positive).
fn material_fits_solid(m: &Material, name: &str) -> Result<()> {
    let thermal = m.thermal.as_ref();
    if !(thermal.is_some_and(|t| t.conductivity.is_some() && t.specific_heat.is_some()) && m.density.is_some()) {
        return Err(Error::Invalid(format!("material `{name}` needs a density, a positive conductivity and a specific heat to conduct heat")));
    }
    Ok(())
}

/// What a fluid domain needs of its material: a density and fluid behaviour, and with heat a
/// positive isotropic conductivity and specific heat (the diffusivity k / (ρ c)).
fn material_fits_fluid_domain(m: &Material, name: &str, d: &FluidDomain) -> Result<()> {
    let Some(fluid) = m.fluid else {
        return Err(Error::Invalid(format!("material `{name}` has no fluid behaviour (a viscosity)")));
    };
    if fluid.needs_temperature() && d.thermal.is_none() {
        return Err(Error::Invalid(format!(
            "material `{name}` has a {} viscosity, which depends on the temperature: give the fluid domain heat (`thermal`)",
            fluid.name()
        )));
    }
    if m.density.is_none() {
        return Err(Error::Invalid(format!("material `{name}` has no density")));
    }
    if d.thermal.is_some() {
        let thermal = m.thermal.as_ref();
        match thermal.and_then(|t| t.conductivity) {
            Some(crate::Directional::Isotropic(k)) if k > 0.0 => {}
            Some(crate::Directional::Isotropic(_)) | None => {
                return Err(Error::Invalid(format!("material `{name}` needs a positive isotropic conductivity for heat in the fluid")));
            }
            Some(crate::Directional::Orthotropic(_)) => {
                return Err(Error::Invalid(format!("material `{name}`: a fluid's conductivity is isotropic")));
            }
        }
        if !thermal.and_then(|t| t.specific_heat).is_some_and(|c| c > 0.0) {
            return Err(Error::Invalid(format!("material `{name}` needs a positive specific heat for heat in the fluid")));
        }
    }
    Ok(())
}

/// The most liquid regions a free surface lists.
pub const MAX_LIQUID_REGIONS: usize = 1000;

/// A box of the domain that holds liquid at the start of a free-surface flow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LiquidRegion {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl LiquidRegion {
    pub fn validate(&self) -> Result<()> {
        for a in 0..3 {
            let (lo, hi) = (self.min.get(a).copied().unwrap_or(0.0), self.max.get(a).copied().unwrap_or(0.0));
            finite("liquid region min", lo)?;
            finite("liquid region max", hi)?;
            if !(hi >= lo) {
                return Err(Error::Invalid(format!(
                    "liquid region: the {} range {lo}..{hi} is empty",
                    ["x", "y", "z"].get(a).copied().unwrap_or("?")
                )));
            }
        }
        Ok(())
    }
}

/// A free surface: the fluid cells hold liquid where `liquid` says and gas elsewhere, and the
/// liquid moves through the gas (a filling cavity, a collapsing column, a wave). The gas is at
/// rest at the gauge pressure 0 and carries no momentum. Velocity inlets inject liquid.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FreeSurface {
    /// The regions that hold liquid at the start (the cells whose centres they contain); the
    /// rest of the box is gas. Empty when every drop comes in through an inlet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub liquid: Vec<LiquidRegion>,
}

impl FreeSurface {
    /// Check the regions; `inlet` says whether a velocity inlet injects liquid.
    pub fn validate(&self, inlet: bool) -> Result<()> {
        if self.liquid.len() > MAX_LIQUID_REGIONS {
            return Err(Error::Limit(format!("a free surface lists at most {MAX_LIQUID_REGIONS} liquid regions")));
        }
        for (i, r) in self.liquid.iter().enumerate() {
            r.validate().map_err(|e| context("liquid region", &i.to_string(), e))?;
        }
        if self.liquid.is_empty() && !inlet {
            return Err(Error::Invalid(
                "the free surface has no liquid: give `free_surface` a `liquid` region, or a velocity inlet on a box face".into(),
            ));
        }
        Ok(())
    }
}

/// Where a boundary condition goes: a face of the box, or a named face of an obstacle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FluidBoundary {
    Box(BoxFace),
    Surface(GeometryRef),
}

/// An absorbing layer inside the box next to one open face (a velocity or pressure face): within `width` of the
/// face the flow is pulled toward the face's target state, so waves leave instead of coming back (Xu & Sagaut,
/// J. Comput. Phys. 245:14, 2013). The cells inside it are not physical flow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AbsorbingLayer {
    pub face: BoxFace,
    /// The layer's thickness from the face into the box: a whole number of spacings.
    pub width: f64,
    /// The fraction of a wave's amplitude the layer may send back, above 0 and below 1.
    pub reflection: f64,
    /// The velocity the layer pulls toward at a pressure face (the far-field velocity); required there, refused at a
    /// velocity face, whose layer pulls toward the face's own velocity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_velocity: Option<[f64; 3]>,
}

/// A fluid domain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FluidDomain {
    /// A material with a density and fluid behaviour ([`crate::Fluid`]).
    pub material: String,
    /// The box's lower and upper corners.
    pub min: [f64; 3],
    pub max: [f64; 3],
    /// The side of the cubic cells; each extent of the box must be a whole number of spacings.
    pub spacing: f64,
    #[serde(default)]
    pub faces: BoxFaces,
    /// Solid bodies of the geometry in the box (by name): their cells are not fluid.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub obstacles: Vec<String>,
    /// Conditions on named faces of the obstacles (each face once).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub surfaces: Vec<SurfaceBoundary>,
    /// The fluid's velocity at the start.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub initial_velocity: [f64; 3],
    /// A body acceleration on the fluid (gravity, or a uniform driving force per mass).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub acceleration: [f64; 3],
    /// The chordal tolerance obstacles are triangulated with (default: a tenth of the spacing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<f64>,
    /// Heat in the fluid (a temperature field, buoyancy); `None` for an isothermal flow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thermal: Option<FluidThermal>,
    /// Vents, grilles, filters and perforated plates as porous resistance zones.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub porous: Vec<PorousZone>,
    /// Fans: zones that raise the pressure by their pressure–flow curve.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fans: Vec<Fan>,
    /// Actuator disks: cylindrical momentum-source zones for propellers and rotors.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actuator_disks: Vec<ActuatorDisk>,
    /// Thin walls: zero-thickness no-slip sheets on lattice faces, passing heat through their
    /// conductance when the domain has heat (CPU only).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub baffles: Vec<ThinWall>,
    /// A free surface: liquid in part of the box, gas elsewhere ([`FreeSurface`]); `None` for a
    /// box full of one fluid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub free_surface: Option<FreeSurface>,
    /// Absorbing layers next to open faces, at most one per face ([`AbsorbingLayer`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<AbsorbingLayer>,
    /// Refinement boxes, by level: entry k is level k + 1.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refinement: Vec<Refinement>,
}

/// Most refinement levels in one domain: a work cap. It bounds the depth of the refined time loop's recursion and the
/// finest level's steps per level-0 step (2^8 = 256 at the cap), with three levels of headroom over the five of the
/// published runs this refinement follows (Spinelli et al. 2023).
pub const MAX_REFINEMENT_LEVELS: usize = 8;

/// The parent cells between a face of a refinement box and the face of its parent box, where the two do not both
/// lie on the domain box's face: the ring of parent cells next to the box holds the finer level's two ghost layers
/// (Qi, Klimach & Roller 2019, §2.2), and the interpolation that fills them reads one parent cell further out.
pub const REFINEMENT_MARGIN: u64 = 2;

/// The ghost layers a finer level keeps inside each interface face of its grid: two, one per fine step of a coarse
/// step. Both are filled at the synchronous step; after the first fine step the outer one is spent and the inner one
/// still gives the second fine step its neighbours (Qi, Klimach & Roller 2019, §2.2).
pub const GHOST_LAYERS: usize = 2;

fn nesting_message(face: &str, level: u32) -> String {
    format!("its {face} face must lie on the domain box's face or at least {REFINEMENT_MARGIN} cells of level {level} inside the level above it")
}

/// The largest lattice index a refinement face may take on its level's lattice: a box inside the domain's cell
/// cap, one level finer than the cap.
const MAX_REFINEMENT_FACE: f64 = (MAX_CELLS_PER_SIDE << MAX_REFINEMENT_LEVELS) as f64;

/// A refinement box: inside it the cells are `spacing / 2^level` on a side (ratio 2 per level, the time step
/// halved with the spacing). One box per level, level 1 inside the domain box, level L + 1 inside level L.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Refinement {
    /// 1 for half the domain's spacing, 2 for a quarter, ….
    pub level: u32,
    /// The box's lower and upper corners, on cell faces of the level above it (`level − 1`).
    pub min: [f64; 3],
    pub max: [f64; 3],
}

/// A refinement box on its parent level's lattice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefinementBox {
    pub level: u32,
    /// The box spans parent cells `lo..hi` along each axis: cells of side `spacing / 2^(level − 1)`, counted from
    /// the domain's `min`.
    pub lo: [u64; 3],
    pub hi: [u64; 3],
}

/// The lattice index of a face at `value` on a lattice of `spacing` counted from `origin`, when the face lies on a
/// cell face (within the tolerance [`FluidDomain::cells`] uses) and inside the cap.
fn lattice_face(value: f64, origin: f64, spacing: f64) -> Option<u64> {
    let cells = (value - origin) / spacing;
    let whole = cells.round();
    let on_face = (cells - whole).abs() <= WHOLE_CELLS_TOLERANCE * whole.max(1.0);
    (on_face && (0.0..=MAX_REFINEMENT_FACE).contains(&whole)).then_some(whole as u64)
}

fn is_zero(v: &[f64; 3]) -> bool {
    v.iter().all(|c| *c == 0.0)
}

/// An absorbing layer's thickness in whole cells: a whole number of spacings (within the box's tolerance), at least one.
fn whole_layer_cells(spacing: f64, width: f64) -> Result<u64> {
    let h = positive("spacing", spacing)?;
    let cells = finite("the layer's width", width)? / h;
    let whole = cells.round();
    if !(whole >= 1.0 && whole <= MAX_CELLS_PER_SIDE as f64) || (cells - whole).abs() > WHOLE_CELLS_TOLERANCE * whole.max(1.0) {
        return Err(Error::Invalid(format!("the width {width} must be a whole number of spacings {h}, at least one")));
    }
    Ok(whole as u64)
}

fn vector(what: &str, v: [f64; 3]) -> Result<[f64; 3]> {
    for c in v {
        finite(what, c)?;
    }
    Ok(v)
}

impl FluidDomain {
    /// The checks of the absorbing layers: one per face, on a velocity or pressure face, a whole number of spacings
    /// wide and no wider than the box along the axis together with the opposite face's layer, a reflection between 0
    /// and 1, and a reference velocity exactly where the face is a pressure face.
    fn validate_layers(&self) -> Result<()> {
        let n = self.cells()?;
        for (i, l) in self.layers.iter().enumerate() {
            let check = || -> Result<()> {
                if self.layers.get(..i).is_some_and(|before| before.iter().any(|o| o.face == l.face)) {
                    return Err(Error::Invalid("a face takes one absorbing layer".into()));
                }
                let condition = self.faces.get(l.face);
                if !matches!(condition, FaceCondition::Velocity { .. } | FaceCondition::Pressure { .. }) {
                    return Err(Error::Invalid(format!(
                        "an absorbing layer goes on a velocity or pressure face; {} is {}",
                        l.face.name(),
                        condition.name()
                    )));
                }
                let cells = whole_layer_cells(self.spacing, l.width)?;
                let opposite = match self.layers.iter().find(|o| o.face == l.face.opposite()) {
                    Some(o) => whole_layer_cells(self.spacing, o.width)?,
                    None => 0,
                };
                let extent = n.get(l.face.axis()).copied().unwrap_or(0);
                if cells + opposite > extent {
                    return Err(Error::Invalid(format!(
                        "the layers on {} and {} are {} cells together, wider than the box's {extent} cells along that axis",
                        l.face.name(),
                        l.face.opposite().name(),
                        cells + opposite
                    )));
                }
                if !(l.reflection > 0.0 && l.reflection < 1.0) {
                    return Err(Error::Invalid(format!("reflection {} must be above 0 and below 1", l.reflection)));
                }
                match (condition, l.reference_velocity) {
                    (FaceCondition::Pressure { .. }, Some(v)) => {
                        vector("reference velocity", v)?;
                    }
                    (FaceCondition::Pressure { .. }, None) => {
                        return Err(Error::Invalid(
                            "a pressure face's layer needs a reference_velocity: the far-field velocity it pulls toward".into(),
                        ));
                    }
                    (_, Some(_)) => {
                        return Err(Error::Invalid(
                            "a velocity face's layer pulls toward the face's own velocity; leave out reference_velocity".into(),
                        ));
                    }
                    (_, None) => {}
                }
                Ok(())
            };
            check().map_err(|e| context("absorbing layer", l.face.name(), e))?;
        }
        Ok(())
    }

    /// Whether thin walls divide the domain.
    pub fn has_baffles(&self) -> bool {
        !self.baffles.is_empty()
    }

    /// The first box face with a characteristic outflow and its σ (the default when it gives
    /// none).
    pub fn characteristic_outlet(&self) -> Option<(BoxFace, f64)> {
        self.characteristic_outlets().next()
    }

    /// Every box face with a characteristic outflow and its σ.
    pub fn characteristic_outlets(&self) -> impl Iterator<Item = (BoxFace, f64)> + '_ {
        BoxFace::ALL.into_iter().filter_map(|f| match *self.faces.get(f) {
            FaceCondition::Pressure { outflow: Outflow::Characteristic, sigma, .. } => Some((f, sigma.unwrap_or(Outflow::CHARACTERISTIC_SIGMA))),
            _ => None,
        })
    }

    /// The lattice face `position` lies on along `axis`, counted in cells from `min`: an
    /// interior face (1 to cells − 1), within a millionth of a spacing.
    pub fn face_layer(&self, axis: crate::Axis, position: f64) -> Result<u64> {
        let a = axis.index();
        let n = self.cells()?.get(a).copied().unwrap_or(0);
        let layer = (finite("the position", position)? - self.min.get(a).copied().unwrap_or(0.0)) / self.spacing;
        let whole = layer.round();
        if !(whole >= 1.0 && whole < n as f64 && (layer - whole).abs() <= WHOLE_CELLS_TOLERANCE) {
            return Err(Error::Invalid("the position must lie on a lattice face inside the box".into()));
        }
        Ok(whole as u64)
    }

    /// The number of cells along each axis, checked to be whole and within
    /// [`MAX_CELLS_PER_SIDE`].
    pub fn cells(&self) -> Result<[u64; 3]> {
        let h = positive("spacing", self.spacing)?;
        let mut n = [0u64; 3];
        for (axis, slot) in n.iter_mut().enumerate() {
            let (lo, hi) = (self.min.get(axis).copied().unwrap_or(0.0), self.max.get(axis).copied().unwrap_or(0.0));
            let name = ["x", "y", "z"].get(axis).copied().unwrap_or("?");
            if !(lo.is_finite() && hi.is_finite() && hi > lo) {
                return Err(Error::Invalid(format!("the box's {name} range {lo}..{hi} is empty or not finite")));
            }
            let cells = (hi - lo) / h;
            let whole = cells.round();
            if !(whole >= 1.0 && whole <= MAX_CELLS_PER_SIDE as f64) {
                return Err(Error::Invalid(format!("the box spans {cells} spacings along {name}; it must span 1 to {MAX_CELLS_PER_SIDE} cells")));
            }
            if (cells - whole).abs() > WHOLE_CELLS_TOLERANCE * whole.max(1.0) {
                return Err(Error::Invalid(format!("the box's {name} extent {} is not a whole number of spacings {h} ({cells} cells)", hi - lo)));
            }
            *slot = whole as u64;
        }
        Ok(n)
    }

    /// The obstacles that conduct heat (none without thermal settings).
    pub fn solids(&self) -> impl Iterator<Item = &ConductingSolid> {
        self.thermal.iter().flat_map(|t| t.solids.iter())
    }

    /// The box faces that are symmetry planes, in [`BoxFace::ALL`] order.
    pub fn symmetry_planes(&self) -> impl Iterator<Item = BoxFace> + '_ {
        BoxFace::ALL.into_iter().filter(|f| self.faces.get(*f).is_symmetry())
    }

    /// The coordinate of box face `face` along its axis.
    pub fn face_at(&self, face: BoxFace) -> f64 {
        if face.is_max() { self.max.get(face.axis()) } else { self.min.get(face.axis()) }.copied().unwrap_or(0.0)
    }

    /// Whether a part of the model spanning `lo..hi` along symmetry plane `plane`'s axis reaches
    /// the plane: it ends at the plane or crosses it, from its geometry (where its cells fall
    /// does not matter). Such a part is half of one part of the whole model, continued across the
    /// plane as its mirror image; one short of the plane mirrors into a second part.
    pub fn reaches_plane(&self, plane: BoxFace, lo: f64, hi: f64) -> bool {
        let (at, tolerance) = (self.face_at(plane), ON_PLANE * self.spacing);
        if plane.is_max() { hi >= at - tolerance } else { lo <= at + tolerance }
    }

    /// Whether symmetry plane `plane` cuts a part spanning `lo..hi` along its axis: the part
    /// reaches past the plane on both sides (one that ends at it is not cut).
    pub fn plane_cuts(&self, plane: BoxFace, lo: f64, hi: f64) -> bool {
        let (at, tolerance) = (self.face_at(plane), ON_PLANE * self.spacing);
        lo < at - tolerance && at + tolerance < hi
    }

    /// The inputs that are not symmetric about the domain's symmetry planes, one message each:
    /// a body force, a buoyancy gravity or an initial velocity with a component normal to a
    /// plane, a velocity inlet or moving wall on another face whose velocity crosses it, a fan or
    /// actuator disk it cuts off its middle, a fan it cuts that blows through it, an actuator
    /// disk it reaches whose thrust crosses it or whose swirl axis is not normal to it. The solution of the half is then not
    /// half of the whole model's.
    /// (Obstacles are geometry the model does not hold: the fluid solve's setup warns about one
    /// a plane cuts off its middle.)
    pub fn symmetry_warnings(&self) -> Vec<String> {
        let (mut out, mut off_middle) = (Vec::new(), Vec::new());
        for plane in self.symmetry_planes() {
            let a = plane.axis();
            let normal = |v: [f64; 3]| v.get(a).is_some_and(|c| *c != 0.0);
            let axis = ["x", "y", "z"].get(a).copied().unwrap_or("normal");
            let mut warn = |what: String| {
                out.push(format!(
                    "symmetry plane {}: {what} has a {axis} component, normal to the plane, so the model is not symmetric about it",
                    plane.name()
                ))
            };
            if normal(self.acceleration) {
                warn("the acceleration".into());
            }
            if normal(self.initial_velocity) {
                warn("the initial velocity".into());
            }
            if let Some(t) = &self.thermal
                && normal(t.gravity)
            {
                warn("the buoyancy's gravity".into());
            }
            for face in BoxFace::ALL.into_iter().filter(|f| f.axis() != a) {
                match *self.faces.get(face) {
                    FaceCondition::Velocity { velocity, .. } if normal(velocity) => warn(format!("the inlet velocity on {}", face.name())),
                    FaceCondition::MovingWall { velocity } if normal(velocity) => warn(format!("the wall velocity on {}", face.name())),
                    _ => {}
                }
            }
            // A fan the plane cuts: its mirror image must be its part beyond the plane, and blow
            // the same way. (One that ends at the plane is half of one fan; one short of it mirrors
            // into a second fan.)
            let at = self.face_at(plane);
            for fan in &self.fans {
                let (lo, hi) = (fan.min.get(a).copied().unwrap_or(0.0), fan.max.get(a).copied().unwrap_or(0.0));
                if !self.plane_cuts(plane, lo, hi) {
                    continue;
                }
                if fan.direction.axis_sign().0 == a {
                    warn(format!("the direction of fan `{}`, which it cuts,", fan.name));
                } else if ((at - lo) - (hi - at)).abs() > SYMMETRIC_CUT * (hi - lo) {
                    off_middle.push(format!(
                        "symmetry plane {}: it cuts fan `{}` off its middle, so the fan is not symmetric about it",
                        plane.name(),
                        fan.name
                    ));
                }
            }
            // An actuator disk the plane reaches continues across it as its mirror image: a
            // reflection flips the thrust's normal component and the torque's in-plane components.
            for disk in &self.actuator_disks {
                let (lo, hi) = disk.bounds();
                let (lo, hi) = (lo.get(a).copied().unwrap_or(0.0), hi.get(a).copied().unwrap_or(0.0));
                if !self.reaches_plane(plane, lo, hi) {
                    continue;
                }
                if self.plane_cuts(plane, lo, hi) && ((at - lo) - (hi - at)).abs() > SYMMETRIC_CUT * (hi - lo) {
                    off_middle.push(format!(
                        "symmetry plane {}: it cuts actuator disk `{}` off its middle, so the disk is not symmetric about it",
                        plane.name(),
                        disk.name
                    ));
                }
                if disk.thrust != 0.0 && normal(disk.axis) {
                    off_middle.push(format!(
                        "symmetry plane {}: actuator disk `{}` has a {axis} component of its axis, normal to the plane, so its mirror image thrusts the other way",
                        plane.name(),
                        disk.name
                    ));
                }
                if disk.torque != 0.0 && disk.axis.iter().enumerate().any(|(i, c)| i != a && *c != 0.0) {
                    off_middle.push(format!(
                        "symmetry plane {}: actuator disk `{}` has a swirl torque about an axis not normal to the plane, so its mirror image swirls the other way",
                        plane.name(),
                        disk.name
                    ));
                }
            }
            out.append(&mut off_middle);
        }
        out
    }

    /// Check everything that does not need the rest of the model.
    pub fn validate(&self) -> Result<()> {
        for (what, v) in [("min", self.min), ("max", self.max), ("initial velocity", self.initial_velocity), ("acceleration", self.acceleration)] {
            vector(what, v)?;
        }
        self.cells()?;
        for face in BoxFace::ALL {
            let c = self.faces.get(face);
            c.validate(face).map_err(|e| context("box face", face.name(), e))?;
            let other = self.faces.get(face.opposite());
            // Both faces of a pair are visited, so checking one direction finds every broken pair.
            if matches!(c, FaceCondition::Periodic {}) && !matches!(other, FaceCondition::Periodic {}) {
                return Err(Error::Invalid(format!(
                    "box face {} is periodic but {} is {}: periodic faces come in opposite pairs",
                    face.name(),
                    face.opposite().name(),
                    other.name()
                )));
            }
        }
        if self.obstacles.len() > MAX_OBSTACLES {
            return Err(Error::Limit(format!("a fluid domain holds at most {MAX_OBSTACLES} obstacles")));
        }
        for (i, b) in self.obstacles.iter().enumerate() {
            GeometryRef::body(b.as_str())?;
            if self.obstacles.get(..i).is_some_and(|before| before.contains(b)) {
                return Err(Error::Invalid(format!("obstacle `{b}` is listed twice")));
            }
        }
        if let Some(t) = &self.thermal {
            t.validate(&self.obstacles).map_err(|e| context("thermal", "settings", e))?;
            if let Some(face) = self.symmetry_planes().find(|f| *t.faces.get(*f) != ThermalCondition::Adiabatic {}) {
                return Err(Error::Invalid(format!(
                    "box face {} is a symmetry plane, so no heat crosses it: its thermal condition is adiabatic, not {}",
                    face.name(),
                    t.faces.get(face).name()
                )));
            }
        }
        self.validate_layers()?;
        if self.baffles.len() > MAX_BAFFLES {
            return Err(Error::Limit(format!("a fluid domain holds at most {MAX_BAFFLES} baffles")));
        }
        let mut layers: Vec<(crate::Axis, u64)> = Vec::with_capacity(self.baffles.len());
        for b in &self.baffles {
            let check = || -> Result<(crate::Axis, u64)> {
                GeometryRef::body(b.name.as_str())?;
                nonnegative("its conductance", b.conductance)?;
                let layer = self.face_layer(b.axis, b.position)?;
                if self.faces.periodic(b.axis.index()) {
                    return Err(Error::Invalid("periodic faces normal to a sheet are not supported yet".into()));
                }
                if self.baffles.iter().filter(|o| o.name == b.name).count() > 1 {
                    return Err(Error::Invalid("the name is used twice".into()));
                }
                if layers.iter().any(|&(axis, l)| axis != b.axis || l == layer) {
                    return Err(Error::Invalid("sheets in one domain must be parallel and on distinct faces".into()));
                }
                Ok((b.axis, layer))
            };
            let layer = check().map_err(|e| context("baffle", &b.name, e))?;
            layers.push(layer);
        }
        if self.has_baffles()
            && BoxFace::ALL.iter().any(|f| matches!(self.faces.get(*f), FaceCondition::Velocity { .. } | FaceCondition::Pressure { .. }))
        {
            return Err(Error::Invalid("baffles do not yet support inlet or outlet faces".into()));
        }
        if self.surfaces.len() > MAX_SURFACE_CONDITIONS {
            return Err(Error::Limit(format!("a fluid domain holds at most {MAX_SURFACE_CONDITIONS} surface conditions")));
        }
        for (i, s) in self.surfaces.iter().enumerate() {
            if !matches!(s.face.entity, Entity::Face(_)) {
                return Err(Error::Invalid(format!("surface conditions go on faces, not on the {}", s.face)));
            }
            if !self.obstacles.contains(&s.face.body) {
                return Err(Error::Invalid(format!(
                    "the {} is not on an obstacle of the domain (list body `{}` in `obstacles`)",
                    s.face, s.face.body
                )));
            }
            if let SurfaceCondition::MovingWall { velocity } = s.condition {
                vector("wall velocity", velocity)?;
            }
            if self.surfaces.get(..i).is_some_and(|before| before.iter().any(|o| o.face == s.face)) {
                return Err(Error::Invalid(format!("the {} has two conditions", s.face)));
            }
        }
        if let Some(t) = self.tolerance {
            positive("tolerance", t)?;
        }
        crate::fluid_zones::validate_zones(&self.porous, &self.fans, &self.actuator_disks)?;
        if let Some(fs) = &self.free_surface {
            let inlet = BoxFace::ALL.iter().any(|f| matches!(self.faces.get(*f), FaceCondition::Velocity { .. }));
            fs.validate(inlet).map_err(|e| context("free surface", "settings", e))?;
        }
        self.refinement_boxes()?;
        Ok(())
    }

    /// The refinement boxes on their parent lattices, checked: the levels are contiguous from 1, each box lies on
    /// cell faces of the level above it, inside that level's box with [`REFINEMENT_MARGIN`] parent cells to spare
    /// unless it lies on the domain's face, and its ghost-layered grid stays within [`MAX_CELLS_PER_SIDE`].
    pub fn refinement_boxes(&self) -> Result<Vec<RefinementBox>> {
        if self.refinement.len() > MAX_REFINEMENT_LEVELS {
            return Err(Error::Limit(format!("a fluid domain holds at most {MAX_REFINEMENT_LEVELS} refinement levels")));
        }
        for (k, r) in self.refinement.iter().enumerate() {
            if r.level as usize != k + 1 {
                return Err(Error::Invalid(format!("levels are 1, 2, … with one box each: entry {k} must be level {}, not {}", k + 1, r.level)));
            }
        }
        if self.refinement.is_empty() {
            return Ok(Vec::new());
        }
        let cells = self.cells()?;
        let mut boxes: Vec<RefinementBox> = Vec::new();
        for r in &self.refinement {
            let parent = boxes.last().copied();
            let b = self.refinement_box(r, cells, parent).map_err(|e| context("refinement level", &r.level.to_string(), e))?;
            boxes.push(b);
        }
        Ok(boxes)
    }

    /// One refinement box on its parent lattice, given the parent box (`None` for level 1, which sits in the
    /// domain). Its level is already checked to be `parent level + 1`.
    fn refinement_box(&self, r: &Refinement, cells: [u64; 3], parent: Option<RefinementBox>) -> Result<RefinementBox> {
        vector("min", r.min)?;
        vector("max", r.max)?;
        let level = r.level;
        let shift = level.saturating_sub(1);
        let hp = self.spacing / f64::from(1u32 << shift);
        let mut lo = [0u64; 3];
        let mut hi = [0u64; 3];
        for a in 0..3 {
            let name = ["x", "y", "z"][a];
            let face = |max: bool| BoxFace::of(a, max).name();
            let lo_a = lattice_face(r.min[a], self.min[a], hp).ok_or_else(|| {
                Error::Invalid(format!("its {} face at {} is not on a cell face of level {} (spacing {hp})", face(false), r.min[a], shift))
            })?;
            let hi_a = lattice_face(r.max[a], self.min[a], hp).ok_or_else(|| {
                Error::Invalid(format!("its {} face at {} is not on a cell face of level {} (spacing {hp})", face(true), r.max[a], shift))
            })?;
            if hi_a <= lo_a {
                return Err(Error::Invalid(format!("its {name} range is empty")));
            }
            // The parent box, and the domain box, in the parent's cells.
            let (plo, phi) = match parent {
                None => (0, cells[a]),
                Some(p) => (p.lo[a].saturating_mul(2), p.hi[a].saturating_mul(2)),
            };
            let n = cells[a].saturating_mul(1u64 << shift);
            let margin = REFINEMENT_MARGIN;
            let lower_ok = lo_a >= plo && (lo_a == 0 || lo_a >= plo.saturating_add(margin));
            let upper_ok = hi_a <= phi && (hi_a == n || hi_a.saturating_add(margin) <= phi);
            if !lower_ok {
                return Err(Error::Invalid(nesting_message(face(false), shift)));
            }
            if !upper_ok {
                return Err(Error::Invalid(nesting_message(face(true), shift)));
            }
            let side = hi_a.saturating_sub(lo_a).saturating_mul(2).saturating_add(2 * GHOST_LAYERS as u64);
            if side > MAX_CELLS_PER_SIDE {
                return Err(Error::Invalid(format!("its {name} side would be {side} cells, above the cap of {MAX_CELLS_PER_SIDE}")));
            }
            lo[a] = lo_a;
            hi[a] = hi_a;
        }
        Ok(RefinementBox { level, lo, hi })
    }

    /// Set one boundary's thermal condition (an adiabatic obstacle face removes its entry,
    /// adiabatic being the default). Needs the domain's thermal settings; the caller validates
    /// the result ([`Model::set_fluid_thermal_boundary`] does).
    pub fn set_thermal_boundary(&mut self, at: FluidBoundary, condition: ThermalCondition) -> Result<()> {
        let Some(t) = &mut self.thermal else {
            return Err(Error::Invalid("the domain has no thermal settings (`thermal`), so no boundary has a thermal condition".into()));
        };
        match at {
            FluidBoundary::Box(face) => *t.faces.get_mut(face) = condition,
            FluidBoundary::Surface(face) => {
                t.surfaces.retain(|s| s.face != face);
                if condition != (ThermalCondition::Adiabatic {}) {
                    t.surfaces.push(SurfaceThermalBoundary { face, condition });
                }
            }
        }
        Ok(())
    }

    /// Set the condition on one boundary: a box face, or a named face of an obstacle, which
    /// takes a wall or a moving wall (a wall there removes the entry, walls being the default).
    /// A symmetry plane sets the face's thermal condition too (adiabatic). The caller validates
    /// the result ([`Model::set_fluid_boundary`] does).
    pub fn set_boundary(&mut self, at: FluidBoundary, condition: FaceCondition) -> Result<()> {
        match at {
            FluidBoundary::Box(face) => {
                *self.faces.get_mut(face) = condition;
                if let (FaceCondition::Symmetry {}, Some(t)) = (condition, &mut self.thermal) {
                    *t.faces.get_mut(face) = ThermalCondition::Adiabatic {};
                }
            }
            FluidBoundary::Surface(face) => {
                let c = match condition {
                    FaceCondition::Wall {} => SurfaceCondition::Wall {},
                    FaceCondition::MovingWall { velocity } => SurfaceCondition::MovingWall { velocity },
                    other => return Err(Error::Invalid(format!("the {face} takes a wall or a moving wall, not {}", other.name()))),
                };
                self.surfaces.retain(|s| s.face != face);
                if c != (SurfaceCondition::Wall {}) {
                    self.surfaces.push(SurfaceBoundary { face, condition: c });
                }
            }
        }
        Ok(())
    }
}

impl Model {
    pub fn fluid_domains(&self) -> &BTreeMap<String, FluidDomain> {
        &self.fluid_domains
    }

    pub fn fluid_domain(&self, name: &str) -> Option<&FluidDomain> {
        self.fluid_domains.get(name)
    }

    fn check_fluid_domain(&self, d: &FluidDomain) -> Result<()> {
        d.validate()?;
        require(&self.materials, "material", &d.material)?;
        if let Some(m) = self.materials.get(&d.material) {
            material_fits_fluid_domain(m, &d.material, d)?;
        }
        for c in d.solids() {
            require(&self.materials, "material", &c.material)?;
            if let Some(m) = self.materials.get(&c.material) {
                material_fits_solid(m, &c.material).map_err(|e| context("conducting solid", &c.body, e))?;
            }
        }
        Ok(())
    }

    /// The fluid domains `material` must keep fitting when it is replaced.
    pub(crate) fn check_material_fits_fluid_domains(&self, name: &str, material: &Material) -> Result<()> {
        for (domain, d) in &self.fluid_domains {
            if d.material == name {
                material_fits_fluid_domain(material, name, d).map_err(|e| context("fluid domain", domain, e))?;
            }
            for c in d.solids().filter(|c| c.material == name) {
                material_fits_solid(material, name).map_err(|e| context("fluid domain", domain, context("conducting solid", &c.body, e)))?;
            }
        }
        Ok(())
    }

    /// Set (with `Some((min, max))`) or remove (with `None`) the refinement box of `level` in domain `name`. A new
    /// level is added after the last one; removing a level that has finer ones is refused by the domain's validation.
    pub fn set_fluid_refinement(&mut self, name: &str, level: u32, region: Option<([f64; 3], [f64; 3])>) -> Result<()> {
        let mut d = self.fluid_domains.get(name).cloned().ok_or_else(|| Error::NotFound(format!("fluid domain `{name}`")))?;
        match region {
            Some((min, max)) => match d.refinement.iter_mut().find(|r| r.level == level) {
                Some(r) => {
                    r.min = min;
                    r.max = max;
                }
                None => d.refinement.push(Refinement { level, min, max }),
            },
            None => {
                let k = d
                    .refinement
                    .iter()
                    .position(|r| r.level == level)
                    .ok_or_else(|| Error::NotFound(format!("fluid domain `{name}`: refinement level {level}")))?;
                d.refinement.remove(k);
            }
        }
        self.replace_fluid_domain(name, d)
    }

    /// Set the thermal condition on one boundary of a domain.
    pub fn set_fluid_thermal_boundary(&mut self, name: &str, at: FluidBoundary, condition: ThermalCondition) -> Result<()> {
        let mut d = self.fluid_domains.get(name).cloned().ok_or_else(|| Error::NotFound(format!("fluid domain `{name}`")))?;
        d.set_thermal_boundary(at, condition).map_err(|e| context("fluid domain", name, e))?;
        self.replace_fluid_domain(name, d)
    }

    /// Set (or, with `None`, clear) the temperature limit of one of a domain's conducting solids.
    pub fn set_component_limit(&mut self, name: &str, body: &str, limit: Option<f64>) -> Result<()> {
        let mut d = self.fluid_domains.get(name).cloned().ok_or_else(|| Error::NotFound(format!("fluid domain `{name}`")))?;
        let solid = d.thermal.as_mut().and_then(|t| t.solids.iter_mut().find(|c| c.body == body)).ok_or_else(|| {
            context(
                "fluid domain",
                name,
                Error::Invalid(format!(
                    "`{body}` is not a conducting solid of the domain, so it has no temperature to limit (list it in the thermal settings' `solids`)"
                )),
            )
        })?;
        solid.limit = limit;
        self.replace_fluid_domain(name, d)
    }

    pub fn add_fluid_domain(&mut self, name: &str, domain: FluidDomain) -> Result<()> {
        self.check_name_not_a_region(name)?;
        self.check_fluid_domain(&domain).map_err(|e| context("fluid domain", name, e))?;
        insert_new(&mut self.fluid_domains, "fluid domain", name, domain)
    }

    pub fn replace_fluid_domain(&mut self, name: &str, domain: FluidDomain) -> Result<()> {
        self.check_fluid_domain(&domain).map_err(|e| context("fluid domain", name, e))?;
        replace_existing(&mut self.fluid_domains, "fluid domain", name, domain)
    }

    /// The steps that solve a fluid domain, as `step \`name\`` strings.
    pub fn fluid_domain_users(&self, name: &str) -> Vec<String> {
        self.steps.iter().filter(|s| s.procedure.fluid_domain() == Some(name)).map(|s| format!("step `{}`", s.name)).collect()
    }

    pub fn remove_fluid_domain(&mut self, name: &str) -> Result<()> {
        not_in_use("fluid domain", name, self.fluid_domain_users(name))?;
        remove_existing(&mut self.fluid_domains, "fluid domain", name).map(|_| ())
    }

    /// Set (with `Some`) or remove (with `None`) the absorbing layer on box face `face` of domain `name`.
    pub fn set_absorbing_layer(&mut self, name: &str, face: BoxFace, layer: Option<AbsorbingLayer>) -> Result<()> {
        let mut d = self.fluid_domains.get(name).cloned().ok_or_else(|| Error::NotFound(format!("fluid domain `{name}`")))?;
        if let Some(l) = &layer
            && l.face != face
        {
            return Err(context("fluid domain", name, Error::Invalid(format!("the absorbing layer is on {}, not {}", l.face.name(), face.name()))));
        }
        match (d.layers.iter().position(|l| l.face == face), layer) {
            (Some(i), Some(l)) => {
                if let Some(slot) = d.layers.get_mut(i) {
                    *slot = l;
                }
            }
            (Some(i), None) => {
                d.layers.remove(i);
            }
            (None, Some(l)) => d.layers.push(l),
            (None, None) => {}
        }
        self.replace_fluid_domain(name, d)
    }

    /// Set (with `Some`) or remove (with `None`) an actuator disk named `disk_name` on fluid
    /// domain `name`.
    pub fn set_actuator_disk(&mut self, name: &str, disk_name: &str, disk: Option<ActuatorDisk>) -> Result<()> {
        let mut d = self.fluid_domains.get(name).cloned().ok_or_else(|| Error::NotFound(format!("fluid domain `{name}`")))?;
        if let Some(ad) = &disk
            && ad.name != disk_name
        {
            return Err(context("fluid domain", name, Error::Invalid(format!("the actuator disk is named `{}`, not `{disk_name}`", ad.name))));
        }
        match (d.actuator_disks.iter().position(|ad| ad.name == disk_name), disk) {
            (Some(i), Some(ad)) => {
                if let Some(slot) = d.actuator_disks.get_mut(i) {
                    *slot = ad;
                }
            }
            (Some(i), None) => {
                d.actuator_disks.remove(i);
            }
            (None, Some(ad)) => d.actuator_disks.push(ad),
            (None, None) => {}
        }
        self.replace_fluid_domain(name, d)
    }

    /// Set the condition on one boundary of a domain.
    pub fn set_fluid_boundary(&mut self, name: &str, at: FluidBoundary, condition: FaceCondition) -> Result<()> {
        let mut d = self.fluid_domains.get(name).cloned().ok_or_else(|| Error::NotFound(format!("fluid domain `{name}`")))?;
        d.set_boundary(at, condition).map_err(|e| context("fluid domain", name, e))?;
        self.replace_fluid_domain(name, d)
    }

    /// The fluid domains that use a material.
    pub(crate) fn fluid_domains_of_material(&self, material: &str) -> impl Iterator<Item = &str> {
        self.fluid_domains.iter().filter(move |(_, d)| d.material == material || d.solids().any(|c| c.material == material)).map(|(n, _)| n.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Directional, Fluid, Material, Procedure, Step};

    fn water() -> Material {
        Material { density: Some(1.0e-9), fluid: Some(Fluid::Newtonian { viscosity: 1.0e-9 }), ..Material::default() }
    }

    pub(crate) fn channel() -> FluidDomain {
        FluidDomain {
            material: "Water".into(),
            min: [0.0, 0.0, 0.0],
            max: [10.0, 2.0, 1.0],
            spacing: 0.5,
            faces: BoxFaces {
                x_min: FaceCondition::Velocity { velocity: [1.0, 0.0, 0.0], profile: Profile::Parabolic },
                x_max: FaceCondition::Pressure { pressure: 0.0, outflow: Outflow::Uniform, sigma: None },
                z_min: FaceCondition::Periodic {},
                z_max: FaceCondition::Periodic {},
                ..BoxFaces::default()
            },
            obstacles: vec![],
            surfaces: vec![],
            initial_velocity: [0.0; 3],
            acceleration: [0.0; 3],
            tolerance: None,
            thermal: None,
            porous: vec![],
            fans: vec![],
            actuator_disks: vec![],
            baffles: vec![],
            free_surface: None,
            layers: Vec::new(),
            refinement: vec![],
        }
    }

    /// A Cross-WLF melt's viscosity depends on the temperature: its domain needs heat, and the
    /// heat cannot be taken away from it.
    #[test]
    fn a_temperature_dependent_viscosity_needs_heat_in_the_domain() {
        let mut m = Model::default();
        let melt = Fluid::CrossWlf { d1: 1.0e12, d2: 373.0, a1: 28.0, a2: 51.6, critical_stress: 3.0e4, index: 0.3 };
        let heat = crate::Thermal { conductivity: Some(Directional::Isotropic(0.2)), specific_heat: Some(2000.0), ..Default::default() };
        m.add_material("Water", Material { density: Some(900.0), fluid: Some(melt), thermal: Some(heat), ..Material::default() }).unwrap();
        let e = m.add_fluid_domain("Flow", channel()).unwrap_err().to_string();
        assert!(e.contains("Cross-WLF") && e.contains("thermal"), "{e}");
        let mut hot = channel();
        hot.thermal = Some(FluidThermal { initial_temperature: 500.0, ..FluidThermal::default() });
        m.add_fluid_domain("Flow", hot).unwrap();
        assert!(m.replace_fluid_domain("Flow", channel()).is_err(), "heat stays while the melt fills the domain");
        // A shear-thinning fluid that ignores the temperature needs none.
        let mut n = Model::default();
        n.add_material("Water", Material { fluid: Some(Fluid::PowerLaw { consistency: 1.0, index: 0.5, reference_shear_rate: None }), ..water() })
            .unwrap();
        n.add_fluid_domain("Flow", channel()).unwrap();
    }

    #[test]
    fn thermal_settings_validate_and_need_the_materials_heat_properties() {
        let mut m = Model::default();
        m.add_material("Water", water()).unwrap();
        let thermal = |f: &dyn Fn(&mut FluidThermal)| {
            let mut d = channel();
            let mut t = FluidThermal { initial_temperature: 20.0, ..FluidThermal::default() };
            f(&mut t);
            d.thermal = Some(t);
            d
        };
        // heat in the fluid needs a conductivity and a specific heat on the material
        assert!(m.add_fluid_domain("Flow", thermal(&|_| {})).is_err());
        let mut hot = water();
        hot.thermal = Some(crate::Thermal { conductivity: Some(Directional::Isotropic(0.6)), specific_heat: Some(4180.0), ..Default::default() });
        m.replace_material("Water", hot.clone()).unwrap();
        m.add_fluid_domain("Flow", thermal(&|_| {})).unwrap();
        m.add_fluid_domain(
            "Hot",
            thermal(&|t| {
                t.faces.y_min = ThermalCondition::Temperature { value: 50.0 };
                t.gravity = [0.0, -9810.0, 0.0];
                t.expansion = Some(2e-4);
            }),
        )
        .unwrap();
        for d in [
            thermal(&|t| t.initial_temperature = f64::NAN),
            thermal(&|t| t.gravity = [0.0, -1.0, 0.0]),
            thermal(&|t| t.expansion = Some(-1.0)),
            thermal(&|t| t.faces.x_min = ThermalCondition::Flux { value: f64::INFINITY }),
            thermal(&|t| {
                t.surfaces = vec![SurfaceThermalBoundary {
                    face: GeometryRef::face("Nope", "F1").unwrap(),
                    condition: ThermalCondition::Temperature { value: 1.0 },
                }]
            }),
        ] {
            assert!(m.add_fluid_domain("Bad", d).is_err());
        }
        let mut aniso = hot;
        aniso.thermal =
            Some(crate::Thermal { conductivity: Some(Directional::Orthotropic([1.0; 3])), specific_heat: Some(1.0), ..Default::default() });
        m.add_material("Oil", aniso.clone()).unwrap();
        let mut d = thermal(&|_| {});
        d.material = "Oil".into();
        assert!(m.add_fluid_domain("Aniso", d).is_err(), "a fluid's conductivity is isotropic");
        assert!(m.replace_material("Water", water()).is_err(), "the domains with heat keep needing the heat properties");
        assert!(m.replace_material("Water", aniso).is_err());
        // setting conditions
        m.set_fluid_thermal_boundary("Flow", FluidBoundary::Box(BoxFace::XMin), ThermalCondition::Temperature { value: 80.0 }).unwrap();
        assert_eq!(m.fluid_domain("Flow").unwrap().thermal.as_ref().unwrap().faces.x_min, ThermalCondition::Temperature { value: 80.0 });
        assert!(m.set_fluid_thermal_boundary("Flow", FluidBoundary::Box(BoxFace::XMin), ThermalCondition::Flux { value: f64::NAN }).is_err());
        let mut plain = channel();
        plain.thermal = None;
        m.add_fluid_domain("Plain", plain).unwrap();
        assert!(
            m.set_fluid_thermal_boundary("Plain", FluidBoundary::Box(BoxFace::XMin), ThermalCondition::Adiabatic {}).is_err(),
            "no thermal settings"
        );
    }

    #[test]
    fn conducting_solids_need_an_obstacle_and_a_material_that_conducts() {
        let mut m = Model::default();
        let mut hot = water();
        hot.thermal = Some(crate::Thermal { conductivity: Some(Directional::Isotropic(0.6)), specific_heat: Some(4180.0), ..Default::default() });
        m.add_material("Water", hot).unwrap();
        let alu = Material {
            density: Some(2700.0),
            thermal: Some(crate::Thermal { conductivity: Some(Directional::Isotropic(237.0)), specific_heat: Some(900.0), ..Default::default() }),
            ..Material::default()
        };
        m.add_material("Alu", alu.clone()).unwrap();
        // a board: in-plane and through-thickness conductivities
        let mut fr4 = alu.clone();
        fr4.thermal = Some(crate::Thermal {
            conductivity: Some(Directional::Orthotropic([20.0, 20.0, 0.3])),
            specific_heat: Some(1100.0),
            ..Default::default()
        });
        m.add_material("Board", fr4).unwrap();
        m.add_material("Steel", Material { density: Some(7800.0), ..Material::default() }).unwrap();
        let with = |f: &dyn Fn(&mut FluidDomain)| {
            let mut d = channel();
            d.obstacles = vec!["Sink".into(), "Pcb".into()];
            d.thermal = Some(FluidThermal {
                initial_temperature: 293.15,
                solids: vec![
                    ConductingSolid { body: "Sink".into(), material: "Alu".into(), power: 0.0, limit: None, radiation: None },
                    ConductingSolid { body: "Pcb".into(), material: "Board".into(), power: 5.0, limit: Some(368.15), radiation: None },
                ],
                ..FluidThermal::default()
            });
            f(&mut d);
            d
        };
        fn solids(d: &mut FluidDomain) -> &mut Vec<ConductingSolid> {
            &mut d.thermal.as_mut().unwrap().solids
        }
        m.add_fluid_domain("Flow", with(&|_| {})).unwrap();
        for (why, d) in [
            ("not an obstacle", with(&|d| d.obstacles.truncate(1))),
            ("listed twice", with(&|d| solids(d)[1].body = "Sink".into())),
            ("power not a number", with(&|d| solids(d)[0].power = f64::NAN)),
            ("limit not a number", with(&|d| solids(d)[0].limit = Some(f64::INFINITY))),
            ("limit at absolute zero", with(&|d| solids(d)[0].limit = Some(0.0))),
            ("no such material", with(&|d| solids(d)[0].material = "Nope".into())),
            ("no conductivity", with(&|d| solids(d)[0].material = "Steel".into())),
            (
                "a thermal condition on a conducting face",
                with(&|d| {
                    d.thermal.as_mut().unwrap().surfaces = vec![SurfaceThermalBoundary {
                        face: GeometryRef::face("Sink", "F1").unwrap(),
                        condition: ThermalCondition::Temperature { value: 1.0 },
                    }]
                }),
            ),
        ] {
            assert!(m.add_fluid_domain("Bad", d).is_err(), "{why}");
        }
        // the solid's material is in use, keeps fitting, and follows a rename
        assert!(m.material_users("Alu").contains(&"fluid domain `Flow`".to_string()));
        assert!(m.remove_material("Alu").is_err());
        assert!(m.replace_material("Alu", Material { density: Some(1.0), ..Material::default() }).is_err());
        m.rename(crate::rename::Kind::Material, "Alu", "Aluminium").unwrap();
        assert_eq!(m.fluid_domain("Flow").unwrap().solids().next().unwrap().material, "Aluminium");
        // it round-trips, and a domain without solids writes none
        let json = serde_json::to_string(m.fluid_domain("Flow").unwrap()).unwrap();
        assert_eq!(&serde_json::from_str::<FluidDomain>(&json).unwrap(), m.fluid_domain("Flow").unwrap());
        assert!(!serde_json::to_string(&FluidThermal::default()).unwrap().contains("solids"));
        // a solid without a limit writes none, and one written before limits reads as none
        assert!(json.contains(r#""limit":368.15"#) && json.matches("limit").count() == 1, "{json}");
        let old: ConductingSolid = serde_json::from_str(r#"{"body": "Sink", "material": "Aluminium"}"#).unwrap();
        assert_eq!(old.limit, None);
        // a limit set and cleared on a conducting solid; refused on a body that is not one
        m.set_component_limit("Flow", "Sink", Some(358.15)).unwrap();
        assert_eq!(m.fluid_domain("Flow").unwrap().solids().next().unwrap().limit, Some(358.15));
        m.set_component_limit("Flow", "Sink", None).unwrap();
        assert_eq!(m.fluid_domain("Flow").unwrap().solids().next().unwrap().limit, None);
        let e = m.set_component_limit("Flow", "Nope", Some(358.15)).unwrap_err().to_string();
        assert!(e.contains("`Nope` is not a conducting solid"), "{e}");
        assert!(m.set_component_limit("Flow", "Sink", Some(-1.0)).is_err());
        assert!(m.set_component_limit("Nope", "Sink", Some(358.15)).is_err());
    }

    #[test]
    fn thermal_contacts_join_two_conducting_solids_with_a_positive_resistance() {
        let mut m = Model::default();
        let mut hot = water();
        hot.thermal = Some(crate::Thermal { conductivity: Some(Directional::Isotropic(0.6)), specific_heat: Some(4180.0), ..Default::default() });
        m.add_material("Water", hot).unwrap();
        let alu = Material {
            density: Some(2700.0),
            thermal: Some(crate::Thermal { conductivity: Some(Directional::Isotropic(237.0)), specific_heat: Some(900.0), ..Default::default() }),
            ..Material::default()
        };
        m.add_material("Alu", alu).unwrap();
        let paste = |r: Option<f64>, t: Option<f64>, k: Option<f64>| ThermalContact {
            bodies: ["Die".into(), "Lid".into()],
            resistance: r,
            thickness: t,
            conductivity: k,
        };
        let with = |f: &dyn Fn(&mut FluidThermal)| {
            let mut d = channel();
            d.obstacles = vec!["Die".into(), "Lid".into(), "Case".into()];
            let mut t = FluidThermal {
                solids: vec![
                    ConductingSolid { body: "Die".into(), material: "Alu".into(), power: 1.0, limit: None, radiation: None },
                    ConductingSolid { body: "Lid".into(), material: "Alu".into(), power: 0.0, limit: None, radiation: None },
                ],
                contacts: vec![paste(Some(1e-5), None, None)],
                ..FluidThermal::default()
            };
            f(&mut t);
            d.thermal = Some(t);
            d
        };
        m.add_fluid_domain("Flow", with(&|_| {})).unwrap();
        m.add_fluid_domain("Pad", with(&|t| t.contacts = vec![paste(None, Some(1e-4), Some(5.0))])).unwrap();
        let pad = m.fluid_domain("Pad").unwrap().thermal.as_ref().unwrap().contacts[0].clone();
        assert!((pad.resistance() - 2e-5).abs() < 1e-20);
        for (why, d, says) in [
            ("neither form", with(&|t| t.contacts = vec![paste(None, None, None)]), "either"),
            ("both forms", with(&|t| t.contacts = vec![paste(Some(1.0), Some(1.0), Some(1.0))]), "either"),
            ("a thickness alone", with(&|t| t.contacts = vec![paste(None, Some(1.0), None)]), "either"),
            ("zero", with(&|t| t.contacts = vec![paste(Some(0.0), None, None)]), "positive"),
            ("negative", with(&|t| t.contacts = vec![paste(Some(-1.0), None, None)]), "positive"),
            ("not a number", with(&|t| t.contacts = vec![paste(Some(f64::NAN), None, None)]), "positive"),
            ("infinite", with(&|t| t.contacts = vec![paste(None, Some(1.0), Some(f64::INFINITY))]), "positive"),
            ("overflowing", with(&|t| t.contacts = vec![paste(None, Some(1e300), Some(1e-300))]), "positive"),
            ("itself", with(&|t| t.contacts[0].bodies[1] = "Die".into()), "named twice"),
            ("not conducting", with(&|t| t.contacts[0].bodies[1] = "Case".into()), "`Case` is not a conducting solid"),
            (
                "twice, either way round",
                with(&|t| t.contacts.push(ThermalContact { bodies: ["Lid".into(), "Die".into()], ..paste(Some(1.0), None, None) })),
                "already",
            ),
        ] {
            let e = m.add_fluid_domain("Bad", d).err().map(|e| e.to_string()).unwrap_or_default();
            assert!(e.contains("thermal contact `") && e.contains(says), "{why}: {e}");
        }
        // it round-trips in either form, and a domain without contacts writes none
        for name in ["Flow", "Pad"] {
            let json = serde_json::to_string(m.fluid_domain(name).unwrap()).unwrap();
            assert_eq!(&serde_json::from_str::<FluidDomain>(&json).unwrap(), m.fluid_domain(name).unwrap());
        }
        assert!(!serde_json::to_string(&FluidThermal::default()).unwrap().contains("contacts"));
    }

    #[test]
    fn domains_validate_and_refer_to_a_fluid_material() {
        let mut m = Model::default();
        assert!(m.add_fluid_domain("Flow", channel()).is_err(), "no material yet");
        m.add_material("Water", water()).unwrap();
        m.add_fluid_domain("Flow", channel()).unwrap();
        assert_eq!(m.fluid_domain("Flow").unwrap().cells().unwrap(), [20, 4, 2]);

        let bad = |f: &dyn Fn(&mut FluidDomain)| {
            let mut d = channel();
            f(&mut d);
            d
        };
        for d in [
            bad(&|d| d.spacing = 0.0),
            bad(&|d| d.spacing = f64::NAN),
            bad(&|d| d.spacing = 0.3),
            bad(&|d| d.max[0] = -1.0),
            bad(&|d| d.min[1] = f64::INFINITY),
            bad(&|d| d.spacing = 1e-300),
            bad(&|d| d.faces.z_max = FaceCondition::Wall {}),
            bad(&|d| d.faces.y_min = FaceCondition::MovingWall { velocity: [1.0, 1.0, 0.0] }),
            bad(&|d| d.faces.x_min = FaceCondition::Velocity { velocity: [f64::NAN, 0.0, 0.0], profile: Profile::Uniform }),
            bad(&|d| d.faces.x_max = FaceCondition::Pressure { pressure: f64::INFINITY, outflow: Outflow::Convective, sigma: None }),
            bad(&|d| d.obstacles = vec!["A".into(), "A".into()]),
            bad(&|d| d.obstacles = vec![String::new()]),
            bad(&|d| d.surfaces = vec![SurfaceBoundary { face: GeometryRef::face("B", "f").unwrap(), condition: SurfaceCondition::Wall {} }]),
            bad(&|d| {
                d.obstacles = vec!["B".into()];
                d.surfaces = vec![SurfaceBoundary { face: GeometryRef::body("B").unwrap(), condition: SurfaceCondition::Wall {} }];
            }),
            bad(&|d| d.tolerance = Some(0.0)),
            bad(&|d| d.acceleration = [0.0, f64::NAN, 0.0]),
        ] {
            assert!(m.add_fluid_domain("Bad", d.clone()).is_err(), "{d:?}");
        }
        let mut solid = water();
        solid.fluid = None;
        m.add_material("Steel", Material { elastic: None, density: Some(7.85e-9), ..Material::default() }).unwrap();
        assert!(m.add_fluid_domain("Dry", FluidDomain { material: "Steel".into(), ..channel() }).is_err());
        assert!(m.replace_material("Water", solid).is_err(), "a domain needs the fluid behaviour");
        assert!(matches!(m.remove_material("Water"), Err(Error::InUse(_))));

        // A step refers to the domain, which then cannot be deleted.
        let fluid = Procedure::Fluid {
            domain: "Flow".into(),
            end_time: Some(1.0),
            steps: None,
            time_step: None,
            frames: 4,
            magic: None,
            sigma: None,
            collision: None,
            turbulence: None,
            steady: None,
            walls: Default::default(),
            inlet_ramp: None,
            trace_bulk_one: false,
        };
        m.add_step(Step::new("Run", fluid.clone()), None).unwrap();
        assert!(matches!(m.remove_fluid_domain("Flow"), Err(Error::InUse(_))));
        // The collision operator: named in lower case, left out when not given, nothing else.
        let regularized: Procedure =
            serde_json::from_value(serde_json::json!({"type": "fluid", "domain": "Flow", "end_time": 1.0, "collision": "regularized"})).unwrap();
        assert!(matches!(regularized, Procedure::Fluid { collision: Some(crate::Collision::Regularized), .. }));
        assert!(!serde_json::to_string(&fluid).unwrap().contains("collision"));
        assert!(
            serde_json::from_value::<Procedure>(serde_json::json!({"type": "fluid", "domain": "Flow", "end_time": 1.0, "collision": "cumulant"}))
                .is_err()
        );
        assert_eq!(serde_json::from_str::<Procedure>(&serde_json::to_string(&regularized).unwrap()).unwrap(), regularized);
        // The hybrid collision and its σ: a number or "dynamic", written back the same way, and
        // left out when not given.
        let hrr = |sigma: serde_json::Value| {
            serde_json::from_value::<Procedure>(
                serde_json::json!({"type": "fluid", "domain": "Flow", "end_time": 1.0, "collision": "hrr", "sigma": sigma}),
            )
        };
        let fixed = hrr(serde_json::json!(0.97)).unwrap();
        assert!(matches!(fixed, Procedure::Fluid { collision: Some(crate::Collision::Hrr), sigma: Some(crate::HrrSigma::Value(0.97)), .. }));
        assert!(serde_json::to_string(&fixed).unwrap().contains("\"sigma\":0.97"));
        assert_eq!(serde_json::from_str::<Procedure>(&serde_json::to_string(&fixed).unwrap()).unwrap(), fixed);
        let dynamic = hrr(serde_json::json!("dynamic")).unwrap();
        assert!(matches!(dynamic, Procedure::Fluid { sigma: Some(crate::HrrSigma::Dynamic), .. }));
        assert!(serde_json::to_string(&dynamic).unwrap().contains("\"sigma\":\"dynamic\""));
        assert_eq!(serde_json::from_str::<Procedure>(&serde_json::to_string(&dynamic).unwrap()).unwrap(), dynamic);
        assert!(dynamic.validate().is_ok(), "the model holds it; the solver says it is not supported yet");
        assert!(hrr(serde_json::json!("static")).is_err());
        assert!(hrr(serde_json::json!(true)).is_err());
        assert!(!serde_json::to_string(&fluid).unwrap().contains("sigma"));
        assert!(hrr(serde_json::json!(1.0)).unwrap().validate().is_ok());
        for bad in [0.0, -0.1, 1.5, f64::INFINITY] {
            let p = match fixed.clone() {
                Procedure::Fluid { domain, end_time, steps, time_step, frames, magic, collision, turbulence, steady, .. } => Procedure::Fluid {
                    domain,
                    end_time,
                    steps,
                    time_step,
                    frames,
                    magic,
                    sigma: Some(crate::HrrSigma::Value(bad)),
                    collision,
                    turbulence,
                    steady,
                    walls: Default::default(),
                    inlet_ramp: None,
                    trace_bulk_one: false,
                },
                other => other,
            };
            let e = p.validate().unwrap_err().to_string();
            assert!(e.contains("σ"), "{bad}: {e}");
            if bad == 0.0 {
                assert!(e.contains("cannot be 0") && e.contains("diverges"), "{e}");
            }
        }
        let nan = crate::HrrSigma::Value(f64::NAN).validate().unwrap_err().to_string();
        assert!(nan.contains("above 0 and at most 1"), "{nan}");
        // Vreman's model: its constant, the default turbulent Prandtl number, a wall model, and
        // written back the same way; a field it does not have (Van Driest's damping) is refused,
        // and Smagorinsky's model still takes every field it has.
        let turbulence = |t: serde_json::Value| serde_json::from_value::<crate::Turbulence>(t);
        let vreman = turbulence(serde_json::json!({"type": "vreman", "constant": 0.18})).unwrap();
        assert_eq!(vreman, crate::Turbulence::Vreman { constant: 0.18, prandtl: 0.9, wall_model: None });
        assert_eq!(
            (vreman.name(), vreman.constant(), vreman.prandtl(), vreman.van_driest(), vreman.wall_model()),
            ("vreman", Some(0.18), 0.9, None, None)
        );
        let walled =
            turbulence(serde_json::json!({"type": "vreman", "constant": 0.17, "prandtl": 0.85, "wall_model": "spalding_bounce_halfway"})).unwrap();
        assert_eq!(walled.wall_model(), Some(crate::WallModel::SpaldingBounceHalfway));
        assert_eq!(serde_json::from_str::<crate::Turbulence>(&serde_json::to_string(&walled).unwrap()).unwrap(), walled);
        assert!(turbulence(serde_json::json!({"type": "vreman", "constant": 0.18, "van_driest": 26})).is_err());
        assert!(turbulence(serde_json::json!({"type": "vreman"})).is_err(), "the constant is required");
        let smagorinsky =
            turbulence(serde_json::json!({"type": "smagorinsky", "constant": 0.1, "prandtl": 0.85, "van_driest": 26, "wall_model": "musker"}))
                .unwrap();
        assert_eq!(
            (smagorinsky.name(), smagorinsky.van_driest(), smagorinsky.wall_model()),
            ("smagorinsky", Some(26.0), Some(crate::WallModel::Musker))
        );
        assert!(turbulence(serde_json::json!({"type": "smagorinsky", "constant": 0.1, "damping": 26})).is_err());
        // Spalart–Allmaras: TMR's inflow ν̃/ν of 3 by default; unknown fields refused; written back the same way.
        let sa = turbulence(serde_json::json!({"type": "spalart_allmaras"})).unwrap();
        assert_eq!(sa, crate::Turbulence::SpalartAllmaras { prandtl: 0.9, wall_model: None, inflow_ratio: 3.0 });
        assert_eq!((sa.name(), sa.constant(), sa.van_driest(), sa.wall_model()), ("spalart_allmaras", None, None, None));
        let walled = turbulence(serde_json::json!({"type": "spalart_allmaras", "wall_model": "musker", "inflow_ratio": 5})).unwrap();
        assert_eq!(walled, crate::Turbulence::SpalartAllmaras { prandtl: 0.9, wall_model: Some(crate::WallModel::Musker), inflow_ratio: 5.0 });
        for t in [sa, walled] {
            assert_eq!(serde_json::from_str::<crate::Turbulence>(&serde_json::to_string(&t).unwrap()).unwrap(), t);
        }
        assert!(turbulence(serde_json::json!({"type": "spalart_allmaras", "constant": 0.1})).is_err());
        // Van Driest's damping is a subgrid model's: the Reynolds-averaged ν_t damps itself.
        assert!(turbulence(serde_json::json!({"type": "spalart_allmaras", "van_driest": 26})).is_err());
        // The JSON form reads back to the same model, through the same checks.
        let text = serde_json::to_string(&m).unwrap();
        assert_eq!(serde_json::from_str::<Model>(&text).unwrap(), m);
        assert!(serde_json::from_str::<Model>(&text.replace("\"spacing\":0.5", "\"spacing\":0.3")).is_err());
        // Fluid steps take nothing structural, and need a domain and one length.
        let mut listed = Step::new("Listed", fluid.clone());
        listed.output.insert(crate::OutputVariable::Stress);
        assert!(m.add_step(listed, None).is_err());
        for bad in [
            Procedure::Fluid {
                domain: "Nope".into(),
                end_time: Some(1.0),
                steps: None,
                time_step: None,
                frames: 4,
                magic: None,
                sigma: None,
                collision: None,
                turbulence: None,
                steady: None,
                walls: Default::default(),
                inlet_ramp: None,
                trace_bulk_one: false,
            },
            Procedure::Fluid {
                domain: "Flow".into(),
                end_time: Some(1.0),
                steps: Some(5),
                time_step: None,
                frames: 4,
                magic: None,
                sigma: None,
                collision: None,
                turbulence: None,
                steady: None,
                walls: Default::default(),
                inlet_ramp: None,
                trace_bulk_one: false,
            },
            Procedure::Fluid {
                domain: "Flow".into(),
                end_time: None,
                steps: None,
                time_step: None,
                frames: 4,
                magic: None,
                sigma: None,
                collision: None,
                turbulence: None,
                steady: None,
                walls: Default::default(),
                inlet_ramp: None,
                trace_bulk_one: false,
            },
            Procedure::Fluid {
                domain: "Flow".into(),
                end_time: Some(-1.0),
                steps: None,
                time_step: None,
                frames: 4,
                magic: None,
                sigma: None,
                collision: None,
                turbulence: None,
                steady: None,
                walls: Default::default(),
                inlet_ramp: None,
                trace_bulk_one: false,
            },
            Procedure::Fluid {
                domain: "Flow".into(),
                end_time: None,
                steps: Some(0),
                time_step: None,
                frames: 4,
                magic: None,
                sigma: None,
                collision: None,
                turbulence: None,
                steady: None,
                walls: Default::default(),
                inlet_ramp: None,
                trace_bulk_one: false,
            },
            Procedure::Fluid {
                domain: "Flow".into(),
                end_time: Some(1.0),
                steps: None,
                time_step: Some(0.0),
                frames: 4,
                magic: None,
                sigma: None,
                collision: None,
                turbulence: None,
                steady: None,
                walls: Default::default(),
                inlet_ramp: None,
                trace_bulk_one: false,
            },
            Procedure::Fluid {
                domain: "Flow".into(),
                end_time: Some(1.0),
                steps: None,
                time_step: None,
                frames: 0,
                magic: None,
                sigma: None,
                collision: None,
                turbulence: None,
                steady: None,
                walls: Default::default(),
                inlet_ramp: None,
                trace_bulk_one: false,
            },
            Procedure::Fluid {
                domain: "Flow".into(),
                end_time: Some(1.0),
                steps: None,
                time_step: None,
                frames: 4,
                magic: Some(0.0),
                sigma: None,
                collision: None,
                turbulence: None,
                steady: None,
                walls: Default::default(),
                inlet_ramp: None,
                trace_bulk_one: false,
            },
            Procedure::Fluid {
                domain: "Flow".into(),
                end_time: Some(1.0),
                steps: None,
                time_step: None,
                frames: 4,
                magic: Some(f64::NAN),
                sigma: None,
                collision: None,
                turbulence: None,
                steady: None,
                walls: Default::default(),
                inlet_ramp: None,
                trace_bulk_one: false,
            },
        ] {
            assert!(m.add_step(Step::new("Bad", bad.clone()), None).is_err(), "{bad:?}");
        }
        // The steady-state rule's numbers are checked too.
        let steady = |st: crate::Steady| Procedure::Fluid {
            domain: "Flow".into(),
            end_time: Some(1.0),
            steps: None,
            time_step: None,
            frames: 4,
            magic: None,
            sigma: None,
            collision: None,
            turbulence: None,
            steady: Some(st),
            walls: Default::default(),
            inlet_ramp: None,
            trace_bulk_one: false,
        };
        let rule = crate::Steady { monitors: vec![], tolerance: 1e-3, window: None, min_time: None, divergence: None, averaging: None };
        let monitored = crate::Steady {
            monitors: vec![
                crate::FlowMonitor::MassFlow { face: BoxFace::XMax },
                crate::FlowMonitor::Force {
                    faces: vec![FluidBoundary::Box(BoxFace::YMin), FluidBoundary::Surface(crate::GeometryRef::face("Ball", "F3").unwrap())],
                },
                crate::FlowMonitor::Heat { faces: vec![FluidBoundary::Box(BoxFace::XMin)] },
                crate::FlowMonitor::MeanTemperature {},
            ],
            tolerance: 1e-4,
            window: Some(0.1),
            min_time: Some(0.2),
            divergence: Some(0.5),
            averaging: None,
        };
        m.add_step(Step::new("Steady", steady(monitored)), None).unwrap();
        // The rule and its monitors read back from JSON to the same model.
        let text = serde_json::to_string(&m).unwrap();
        assert!(text.contains("\"mean_temperature\"") && text.contains("\"F3\""), "{text}");
        assert_eq!(serde_json::from_str::<Model>(&text).unwrap(), m);
        m.remove_step("Steady").unwrap();
        let force = |n: usize| crate::FlowMonitor::Force { faces: vec![FluidBoundary::Box(BoxFace::XMin); n] };
        for bad in [
            crate::Steady { tolerance: 0.0, ..rule.clone() },
            crate::Steady { tolerance: f64::NAN, ..rule.clone() },
            crate::Steady { tolerance: 1.0, ..rule.clone() },
            crate::Steady { window: Some(-1.0), ..rule.clone() },
            crate::Steady { window: Some(f64::INFINITY), ..rule.clone() },
            crate::Steady { min_time: Some(-1.0), ..rule.clone() },
            crate::Steady { min_time: Some(f64::NAN), ..rule.clone() },
            crate::Steady { divergence: Some(1e-4), ..rule.clone() },
            crate::Steady { divergence: Some(f64::INFINITY), ..rule.clone() },
            crate::Steady { monitors: vec![force(0)], ..rule.clone() },
            crate::Steady { monitors: vec![force(1001)], ..rule.clone() },
            crate::Steady { monitors: vec![crate::FlowMonitor::MeanTemperature {}; 101], ..rule.clone() },
        ] {
            assert!(m.add_step(Step::new("Bad", steady(bad.clone())), None).is_err(), "{bad:?}");
        }
        m.remove_step("Run").unwrap();
        m.remove_fluid_domain("Flow").unwrap();
        m.remove_material("Water").unwrap();
    }

    #[test]
    fn boundaries_are_set_one_at_a_time() {
        let mut m = Model::default();
        m.add_material("Water", water()).unwrap();
        let mut d = channel();
        d.obstacles = vec!["Ball".into()];
        m.add_fluid_domain("Flow", d).unwrap();
        m.set_fluid_boundary("Flow", FluidBoundary::Box(BoxFace::YMax), FaceCondition::Slip {}).unwrap();
        assert_eq!(m.fluid_domain("Flow").unwrap().faces.y_max, FaceCondition::Slip {});
        let face = GeometryRef::face("Ball", "F1").unwrap();
        let spin = FaceCondition::MovingWall { velocity: [0.0, 1.0, 0.0] };
        m.set_fluid_boundary("Flow", FluidBoundary::Surface(face.clone()), spin).unwrap();
        assert_eq!(m.fluid_domain("Flow").unwrap().surfaces.len(), 1);
        m.set_fluid_boundary("Flow", FluidBoundary::Surface(face.clone()), FaceCondition::Wall {}).unwrap();
        assert!(m.fluid_domain("Flow").unwrap().surfaces.is_empty(), "walls are the default");
        // Wrong kinds and broken pairs are refused and change nothing.
        let before = m.clone();
        assert!(m.set_fluid_boundary("Flow", FluidBoundary::Box(BoxFace::ZMin), FaceCondition::Wall {}).is_err());
        assert!(m.set_fluid_boundary("Flow", FluidBoundary::Surface(face), FaceCondition::Slip {}).is_err(), "obstacle faces are walls");
        assert!(m.set_fluid_boundary("Nope", FluidBoundary::Box(BoxFace::XMin), FaceCondition::Wall {}).is_err());
        assert_eq!(m, before);

        // The JSON forms.
        let at: FluidBoundary = serde_json::from_value(serde_json::json!("x_min")).unwrap();
        assert_eq!(at, FluidBoundary::Box(BoxFace::XMin));
        let at: FluidBoundary = serde_json::from_value(serde_json::json!({"body": "Ball", "face": "F1"})).unwrap();
        assert!(matches!(at, FluidBoundary::Surface(_)));
        assert!(serde_json::from_value::<FaceCondition>(serde_json::json!({"type": "wall", "velocity": [1, 0, 0]})).is_err());
        // A pressure face is uniform unless it says otherwise, and writes `outflow` only then.
        let uniform = FaceCondition::Pressure { pressure: 0.0, outflow: Outflow::Uniform, sigma: None };
        assert_eq!(serde_json::from_value::<FaceCondition>(serde_json::json!({"type": "pressure", "pressure": 0})).unwrap(), uniform);
        assert_eq!(serde_json::to_value(uniform).unwrap(), serde_json::json!({"type": "pressure", "pressure": 0.0}));
        let convective = serde_json::json!({"type": "pressure", "pressure": 0.0, "outflow": "convective"});
        let c: FaceCondition = serde_json::from_value(convective.clone()).unwrap();
        assert_eq!(c, FaceCondition::Pressure { pressure: 0.0, outflow: Outflow::Convective, sigma: None });
        assert_eq!(serde_json::to_value(c).unwrap(), convective);
        assert!(serde_json::from_value::<FaceCondition>(serde_json::json!({"type": "pressure", "pressure": 0, "outflow": "sponge"})).is_err());
    }

    /// A symmetry plane is one choice: the slip flow and no heat through it, for the fluid and
    /// the solids it cuts. Setting it makes the face adiabatic; a held temperature or a flux on
    /// it is refused; obstacle faces cannot take it.
    #[test]
    fn a_symmetry_plane_sets_its_face_adiabatic_and_keeps_it() {
        let mut m = Model::default();
        let heat = crate::Thermal { conductivity: Some(Directional::Isotropic(0.6)), specific_heat: Some(4180.0), ..Default::default() };
        m.add_material("Water", Material { thermal: Some(heat), ..water() }).unwrap();
        let mut d = channel();
        d.obstacles = vec!["Ball".into()];
        let mut t = FluidThermal::default();
        t.faces.y_max = ThermalCondition::Temperature { value: 350.0 };
        d.thermal = Some(t);
        m.add_fluid_domain("Flow", d).unwrap();
        let sym = FaceCondition::Symmetry {};
        m.set_fluid_boundary("Flow", FluidBoundary::Box(BoxFace::YMax), sym).unwrap();
        let d = m.fluid_domain("Flow").unwrap();
        assert_eq!((d.faces.y_max, d.thermal.as_ref().unwrap().faces.y_max), (sym, ThermalCondition::Adiabatic {}));
        assert!(d.faces.y_max.is_slip() && FaceCondition::Slip {}.is_slip() && !FaceCondition::Wall {}.is_slip());
        assert_eq!(d.symmetry_planes().collect::<Vec<_>>(), [BoxFace::YMax]);
        let before = m.clone();
        for held in [ThermalCondition::Temperature { value: 300.0 }, ThermalCondition::Flux { value: 10.0 }] {
            let e = m.set_fluid_thermal_boundary("Flow", FluidBoundary::Box(BoxFace::YMax), held).unwrap_err().to_string();
            assert!(e.contains("y_max is a symmetry plane"), "{e}");
        }
        let face = GeometryRef::face("Ball", "F1").unwrap();
        assert!(m.set_fluid_boundary("Flow", FluidBoundary::Surface(face), sym).is_err(), "obstacle faces are walls");
        assert_eq!(m, before);
        let mut edited = m.fluid_domain("Flow").unwrap().clone();
        edited.thermal.as_mut().unwrap().faces.y_max = ThermalCondition::Temperature { value: 300.0 };
        assert!(m.replace_fluid_domain("Flow", edited).is_err(), "a whole domain is checked the same way");
        assert_eq!(serde_json::to_value(sym).unwrap(), serde_json::json!({"type": "symmetry"}));
        assert_eq!(serde_json::from_value::<FaceCondition>(serde_json::json!({"type": "symmetry"})).unwrap(), sym);
    }

    /// The inputs that break the symmetry about the plane are each named; tangential ones are not.
    #[test]
    fn inputs_that_cross_a_symmetry_plane_are_warned_about() {
        let mut d = channel();
        d.faces.y_max = FaceCondition::Symmetry {};
        assert!(d.symmetry_warnings().is_empty(), "the channel is symmetric about y_max");
        d.acceleration = [0.1, 0.0, 0.0];
        d.initial_velocity = [1.0, 0.0, 0.5];
        assert!(d.symmetry_warnings().is_empty(), "along the plane: symmetric");
        d.acceleration = [0.0, -9.81, 0.0];
        d.initial_velocity = [1.0, 0.2, 0.0];
        d.faces.x_min = FaceCondition::Velocity { velocity: [1.0, 0.1, 0.0], profile: Profile::Uniform };
        d.faces.y_min = FaceCondition::Velocity { velocity: [0.0, 1.0, 0.0], profile: Profile::Uniform };
        let w = d.symmetry_warnings();
        assert_eq!(w.len(), 3, "{w:?}");
        for (w, what) in w.iter().zip(["the acceleration", "the initial velocity", "the inlet velocity on x_min"]) {
            assert!(w.starts_with("symmetry plane y_max: ") && w.contains(what) && w.contains("y component"), "{w}");
        }
        // A model with such a domain reports them in its check, on the step.
        let mut m = Model::default();
        m.add_material("Water", water()).unwrap();
        m.add_fluid_domain("Flow", d).unwrap();
        m.add_step(
            Step::new(
                "Run",
                Procedure::Fluid {
                    domain: "Flow".into(),
                    end_time: Some(1.0),
                    steps: None,
                    time_step: None,
                    frames: 2,
                    magic: None,
                    sigma: None,
                    collision: None,
                    turbulence: None,
                    steady: None,
                    walls: Default::default(),
                    inlet_ramp: None,
                    trace_bulk_one: false,
                },
            ),
            None,
        )
        .unwrap();
        let found: Vec<_> = m.check().into_iter().filter(|c| c.message.starts_with("symmetry plane")).collect();
        assert_eq!(found.len(), 3, "{found:?}");
        assert!(found.iter().all(|c| c.severity == crate::Severity::Warning && c.subject == "step `Run`"), "{found:?}");
    }

    /// A fan is warned about where the plane cuts it blowing through it or off its middle; one
    /// that blows toward the plane without reaching it mirrors into a second fan, which is fine.
    #[test]
    fn fans_are_warned_about_where_the_plane_cuts_them() {
        use crate::fluid_zones::FanDirection;
        let fan = |name: &str, min: [f64; 3], max: [f64; 3], direction| Fan {
            name: name.into(),
            min,
            max,
            direction,
            curve: vec![[0.0, 10.0], [1.0, 0.0]],
            relaxation: None,
        };
        let mut d = channel();
        d.faces.y_max = FaceCondition::Symmetry {};
        d.fans = vec![
            fan("Toward", [4.0, 0.5, 0.0], [4.5, 1.5, 1.0], FanDirection::YPlus),
            fan("Across", [6.0, 1.0, 0.0], [6.5, 3.0, 1.0], FanDirection::XPlus),
            fan("Ending", [2.0, 1.0, 0.0], [2.5, 2.0, 1.0], FanDirection::XPlus),
        ];
        assert!(d.symmetry_warnings().is_empty(), "{:?}", d.symmetry_warnings());
        d.fans.push(fan("Through", [4.0, 1.5, 0.0], [4.5, 2.5, 1.0], FanDirection::YPlus));
        d.fans.push(fan("Lopsided", [8.0, 1.0, 0.0], [8.5, 2.5, 1.0], FanDirection::XPlus));
        let w = d.symmetry_warnings();
        assert_eq!(w.len(), 2, "{w:?}");
        assert!(w[0].starts_with("symmetry plane y_max: the direction of fan `Through`, which it cuts, has a y component"), "{}", w[0]);
        assert!(w[1].starts_with("symmetry plane y_max: it cuts fan `Lopsided` off its middle"), "{}", w[1]);
    }

    /// An actuator disk the plane reaches is warned about when its thrust crosses the plane or its
    /// swirl axis is not normal to it; one clear of the plane mirrors into a second disk.
    #[test]
    fn actuator_disks_are_warned_about_where_the_plane_reaches_them() {
        let disk = |name: &str, center: [f64; 3], axis: [f64; 3], torque| ActuatorDisk {
            name: name.into(),
            center,
            axis,
            radius: 0.4,
            hub_radius: 0.0,
            thickness: 0.5,
            thrust: 1.0,
            torque,
        };
        let mut d = channel();
        d.faces.y_max = FaceCondition::Symmetry {};
        d.actuator_disks = vec![
            disk("OnPlane", [5.0, 2.0, 0.5], [1.0, 0.0, 0.0], 0.0),
            disk("Clear", [3.0, 0.8, 0.5], [0.0, 1.0, 1.0], 0.5),
            disk("Touching", [7.0, 1.75, 0.5], [0.0, 1.0, 0.0], 0.0),
        ];
        let w = d.symmetry_warnings();
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(w[0].contains("`Touching`") && w[0].contains("thrusts the other way"), "{}", w[0]);
        d.actuator_disks = vec![
            disk("Swirl", [5.0, 2.0, 0.5], [1.0, 0.0, 0.0], 0.5),
            disk("Turning", [7.0, 2.0, 0.5], [0.0, 1.0, 0.0], 0.5),
            disk("Lopsided", [9.0, 1.8, 0.5], [1.0, 0.0, 0.0], 0.0),
        ];
        d.actuator_disks[1].thrust = 0.0;
        let w = d.symmetry_warnings();
        assert_eq!(w.len(), 2, "{w:?}");
        assert!(w[0].contains("`Swirl`") && w[0].contains("swirls the other way"), "{}", w[0]);
        assert!(w[1].contains("`Lopsided`") && w[1].contains("off its middle"), "{}", w[1]);
    }

    /// A characteristic outflow writes its σ only when given; σ is refused outside (0, 1] and with
    /// any other outflow; faces saved without it load as before.
    #[test]
    fn a_characteristic_outflow_carries_its_sigma() {
        let json = serde_json::json!({"type": "pressure", "pressure": 0.0, "outflow": "characteristic", "sigma": 0.5});
        let c: FaceCondition = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(c, FaceCondition::Pressure { pressure: 0.0, outflow: Outflow::Characteristic, sigma: Some(0.5) });
        assert_eq!(serde_json::to_value(c).unwrap(), json);
        let bare = serde_json::json!({"type": "pressure", "pressure": 0.0, "outflow": "characteristic"});
        let c: FaceCondition = serde_json::from_value(bare.clone()).unwrap();
        assert_eq!(serde_json::to_value(c).unwrap(), bare);

        let mut d = channel();
        assert_eq!(d.characteristic_outlet(), None);
        d.faces.x_max = c;
        d.validate().unwrap();
        assert_eq!(d.characteristic_outlet(), Some((BoxFace::XMax, Outflow::CHARACTERISTIC_SIGMA)));
        for sigma in [1e-9, 1.0] {
            d.faces.x_max = FaceCondition::Pressure { pressure: 0.0, outflow: Outflow::Characteristic, sigma: Some(sigma) };
            d.validate().unwrap();
            assert_eq!(d.characteristic_outlet(), Some((BoxFace::XMax, sigma)));
        }
        for sigma in [0.0, -0.25, 1.0 + 1e-12, f64::NAN, f64::INFINITY] {
            d.faces.x_max = FaceCondition::Pressure { pressure: 0.0, outflow: Outflow::Characteristic, sigma: Some(sigma) };
            assert!(d.validate().unwrap_err().to_string().contains("above 0 and at most 1"), "{sigma}");
        }
        for outflow in [Outflow::Uniform, Outflow::Convective] {
            d.faces.x_max = FaceCondition::Pressure { pressure: 0.0, outflow, sigma: Some(0.25) };
            assert!(d.validate().unwrap_err().to_string().contains("characteristic outflow only"), "{outflow:?}");
        }
        // Two faces are the solver's limit, not the model's.
        d.faces.x_max = FaceCondition::Pressure { pressure: 0.0, outflow: Outflow::Characteristic, sigma: None };
        d.faces.x_min = d.faces.x_max;
        d.validate().unwrap();
        assert_eq!(d.characteristic_outlets().count(), 2);

        // A domain saved before the option loads to the same faces and writes the same JSON.
        let saved = serde_json::to_value(channel()).unwrap();
        assert!(saved["faces"]["x_max"].get("sigma").is_none() && saved["faces"]["x_max"].get("outflow").is_none());
        let loaded: FluidDomain = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(loaded, channel());
        assert_eq!(serde_json::to_value(loaded).unwrap(), saved);
    }

    fn layer(face: BoxFace, width: f64, reflection: f64, reference_velocity: Option<[f64; 3]>) -> AbsorbingLayer {
        AbsorbingLayer { face, width, reflection, reference_velocity }
    }

    /// The channel with its material, so the domain is added to a model.
    fn channel_model() -> Model {
        let mut m = Model::default();
        m.add_material("Water", water()).unwrap();
        m.add_fluid_domain("Flow", channel()).unwrap();
        m
    }

    #[test]
    fn absorbing_layer_is_kept_on_an_open_face() {
        let mut m = channel_model();
        let outlet = layer(BoxFace::XMax, 1.0, 0.01, Some([1.0, 0.0, 0.0]));
        m.set_absorbing_layer("Flow", BoxFace::XMax, Some(outlet.clone())).unwrap();
        assert_eq!(m.fluid_domain("Flow").unwrap().layers, vec![outlet.clone()]);
        // the inlet's layer pulls toward the inlet's own velocity: no reference velocity
        let inlet = layer(BoxFace::XMin, 1.0, 0.01, None);
        m.set_absorbing_layer("Flow", BoxFace::XMin, Some(inlet.clone())).unwrap();
        assert_eq!(m.fluid_domain("Flow").unwrap().layers, vec![outlet.clone(), inlet.clone()]);
        // setting a face again replaces its layer; `None` removes it
        m.set_absorbing_layer("Flow", BoxFace::XMax, Some(layer(BoxFace::XMax, 2.0, 0.05, Some([1.0, 0.0, 0.0])))).unwrap();
        assert_eq!(m.fluid_domain("Flow").unwrap().layers.len(), 2);
        m.set_absorbing_layer("Flow", BoxFace::XMax, None).unwrap();
        assert_eq!(m.fluid_domain("Flow").unwrap().layers, vec![layer(BoxFace::XMin, 1.0, 0.01, None)]);
    }

    #[test]
    fn absorbing_layer_refuses_a_wall_face() {
        let mut m = channel_model();
        let e = m.set_absorbing_layer("Flow", BoxFace::YMin, Some(layer(BoxFace::YMin, 1.0, 0.01, None))).unwrap_err().to_string();
        assert!(e.contains("y_min") && e.contains("velocity or pressure face"), "{e}");
    }

    #[test]
    fn absorbing_layer_refuses_a_width_off_the_lattice_and_a_bad_reflection() {
        let mut m = channel_model();
        // spacing 0.5: 1.5 spacings is not a whole number of cells
        assert!(m.set_absorbing_layer("Flow", BoxFace::XMin, Some(layer(BoxFace::XMin, 0.75, 0.01, None))).is_err());
        assert!(m.set_absorbing_layer("Flow", BoxFace::XMin, Some(layer(BoxFace::XMin, 0.0, 0.01, None))).is_err());
        assert!(m.set_absorbing_layer("Flow", BoxFace::XMin, Some(layer(BoxFace::XMin, f64::NAN, 0.01, None))).is_err());
        for r in [0.0, 1.0, -0.1, f64::NAN] {
            assert!(m.set_absorbing_layer("Flow", BoxFace::XMin, Some(layer(BoxFace::XMin, 1.0, r, None))).is_err(), "reflection {r}");
        }
        assert!(m.fluid_domain("Flow").unwrap().layers.is_empty());
    }

    #[test]
    fn absorbing_layer_needs_a_reference_velocity_on_a_pressure_face_only() {
        let mut m = channel_model();
        let e = m.set_absorbing_layer("Flow", BoxFace::XMax, Some(layer(BoxFace::XMax, 1.0, 0.01, None))).unwrap_err().to_string();
        assert!(e.contains("reference_velocity"), "{e}");
        assert!(m.set_absorbing_layer("Flow", BoxFace::XMax, Some(layer(BoxFace::XMax, 1.0, 0.01, Some([f64::INFINITY, 0.0, 0.0])))).is_err());
        let e = m.set_absorbing_layer("Flow", BoxFace::XMin, Some(layer(BoxFace::XMin, 1.0, 0.01, Some([1.0, 0.0, 0.0])))).unwrap_err().to_string();
        assert!(e.contains("leave out reference_velocity"), "{e}");
    }

    #[test]
    fn absorbing_layers_on_a_face_pair_must_fit_the_box() {
        let mut m = channel_model();
        // the box is 10 long: 6 + 5 = 11 is wider than the box along x
        m.set_absorbing_layer("Flow", BoxFace::XMin, Some(layer(BoxFace::XMin, 6.0, 0.01, None))).unwrap();
        let e = m.set_absorbing_layer("Flow", BoxFace::XMax, Some(layer(BoxFace::XMax, 5.0, 0.01, Some([1.0, 0.0, 0.0])))).unwrap_err().to_string();
        assert!(e.contains("wider than the box"), "{e}");
        m.set_absorbing_layer("Flow", BoxFace::XMax, Some(layer(BoxFace::XMax, 4.0, 0.01, Some([1.0, 0.0, 0.0])))).unwrap();
    }

    #[test]
    fn a_face_takes_one_absorbing_layer() {
        let mut d = channel();
        let l = layer(BoxFace::XMin, 1.0, 0.01, None);
        d.layers = vec![l.clone(), l];
        let e = d.validate().unwrap_err().to_string();
        assert!(e.contains("one absorbing layer"), "{e}");
    }

    #[test]
    fn turning_a_layered_face_into_a_wall_is_refused() {
        let mut m = channel_model();
        m.set_absorbing_layer("Flow", BoxFace::XMax, Some(layer(BoxFace::XMax, 1.0, 0.01, Some([1.0, 0.0, 0.0])))).unwrap();
        let e = m.set_fluid_boundary("Flow", FluidBoundary::Box(BoxFace::XMax), FaceCondition::Wall {}).unwrap_err().to_string();
        assert!(e.contains("absorbing layer") && e.contains("x_max"), "{e}");
        assert!(matches!(m.fluid_domain("Flow").unwrap().faces.x_max, FaceCondition::Pressure { .. }));
    }

    #[test]
    fn a_set_layer_must_name_its_own_face() {
        let mut m = channel_model();
        assert!(m.set_absorbing_layer("Flow", BoxFace::XMax, Some(layer(BoxFace::XMin, 1.0, 0.01, None))).is_err());
        assert!(m.set_absorbing_layer("Nope", BoxFace::XMin, None).is_err());
    }

    #[test]
    fn absorbing_layers_round_trip_through_json() {
        let mut d = channel();
        d.layers = vec![layer(BoxFace::XMax, 1.0, 0.01, Some([1.0, 0.0, 0.0])), layer(BoxFace::XMin, 2.0, 0.05, None)];
        let saved = serde_json::to_value(&d).unwrap();
        assert_eq!(saved["layers"][0]["face"], "x_max");
        assert_eq!(serde_json::from_value::<FluidDomain>(saved).unwrap(), d);
        // a domain without layers writes no key, and one written before layers reads as none
        let plain = serde_json::to_string(&channel()).unwrap();
        assert!(!plain.contains("layers"), "{plain}");
        assert!(serde_json::from_str::<AbsorbingLayer>(r#"{"face": "x_min", "width": 1.0, "reflection": 0.01, "extra": 1}"#).is_err());
    }

    /// Level 1 of the channel: x 2..5 on the 0.5 parent lattice (cells 4..10), the full y and z extent but
    /// for the parent cells beside it.
    fn level_one() -> Refinement {
        Refinement { level: 1, min: [2.0, 0.0, 0.0], max: [5.0, 1.0, 1.0] }
    }

    #[test]
    fn a_refinement_box_is_kept_and_read_back_on_its_parent_lattice() {
        let mut d = channel();
        d.refinement = vec![level_one()];
        d.validate().unwrap();
        let boxes = d.refinement_boxes().unwrap();
        assert_eq!(boxes, vec![RefinementBox { level: 1, lo: [4, 0, 0], hi: [10, 2, 2] }]);
    }

    #[test]
    fn refinement_levels_are_contiguous_from_one() {
        let mut lone = channel();
        lone.refinement = vec![Refinement { level: 2, ..level_one() }];
        let e = lone.validate().unwrap_err().to_string();
        assert!(e.contains("entry 0 must be level 1, not 2"), "{e}");
        let mut two = channel();
        two.refinement = vec![level_one(), Refinement { min: [6.0, 0.0, 0.0], max: [8.0, 1.0, 1.0], ..level_one() }];
        let e = two.validate().unwrap_err().to_string();
        assert!(e.contains("entry 1 must be level 2, not 1"), "{e}");
    }

    #[test]
    fn a_refinement_box_off_the_parent_lattice_is_refused() {
        let mut d = channel();
        d.refinement = vec![Refinement { min: [2.25, 0.0, 0.0], ..level_one() }];
        let e = d.validate().unwrap_err().to_string();
        assert!(e.contains("x_min face at 2.25 is not on a cell face of level 0"), "{e}");
    }

    #[test]
    fn a_refinement_box_needs_two_parent_cells_to_the_level_above() {
        let mut d = channel();
        d.refinement = vec![Refinement { min: [0.5, 0.0, 0.0], ..level_one() }];
        let e = d.validate().unwrap_err().to_string();
        assert!(e.contains("x_min face must lie on the domain box's face"), "{e}");

        // Level 2 one level-1 cell inside level 1 is refused; two cells inside is accepted.
        let level_two = |min_x: f64| Refinement { level: 2, min: [min_x, 0.0, 0.0], max: [min_x + 0.25, 0.25, 0.5] };
        let mut inside = channel();
        inside.refinement = vec![level_one(), level_two(2.25)];
        assert!(inside.validate().is_err());
        inside.refinement = vec![level_one(), level_two(2.5)];
        inside.validate().unwrap();
    }

    #[test]
    fn an_empty_refinement_box_is_refused() {
        let mut d = channel();
        d.refinement = vec![Refinement { min: [5.0, 0.0, 0.0], max: [2.0, 1.0, 1.0], ..level_one() }];
        let e = d.validate().unwrap_err().to_string();
        assert!(e.contains("its x range is empty"), "{e}");
    }

    #[test]
    fn non_finite_refinement_corners_are_refused() {
        let mut d = channel();
        d.refinement = vec![Refinement { min: [f64::NAN, 0.0, 0.0], ..level_one() }];
        assert!(d.validate().is_err());
        d.refinement = vec![Refinement { max: [5.0, f64::INFINITY, 1.0], ..level_one() }];
        assert!(d.validate().is_err());
    }

    #[test]
    fn a_refined_grid_wider_than_the_cell_cap_is_refused() {
        let mut d = channel();
        d.min = [0.0; 3];
        d.max = [MAX_CELLS_PER_SIDE as f64, 1.0, 1.0];
        d.spacing = 1.0;
        d.validate().unwrap();
        // 2^19 parent cells give 2^20 cells and four ghost layers along x
        let half = (MAX_CELLS_PER_SIDE / 2) as f64;
        d.refinement = vec![Refinement { level: 1, min: [2.0, 0.0, 0.0], max: [2.0 + half, 1.0, 1.0] }];
        let e = d.validate().unwrap_err().to_string();
        assert!(e.contains("x side would be") && e.contains("above the cap"), "{e}");
    }

    #[test]
    fn more_than_the_cap_of_levels_is_refused() {
        let mut d = channel();
        d.refinement = (1..=MAX_REFINEMENT_LEVELS + 1).map(|l| Refinement { level: l as u32, min: [0.0; 3], max: [1.0; 3] }).collect();
        let e = d.validate().unwrap_err().to_string();
        assert!(e.contains("at most 8 refinement levels"), "{e}");
    }

    #[test]
    fn removing_a_level_with_a_finer_one_is_refused() {
        let mut m = channel_model();
        m.set_fluid_refinement("Flow", 1, Some(([2.0, 0.0, 0.0], [5.0, 1.0, 1.0]))).unwrap();
        m.set_fluid_refinement("Flow", 2, Some(([2.5, 0.0, 0.0], [2.75, 0.25, 0.5]))).unwrap();
        assert!(m.set_fluid_refinement("Flow", 1, None).is_err(), "level 2 sits inside level 1");
        assert_eq!(m.fluid_domain("Flow").unwrap().refinement.len(), 2, "a refused removal changes nothing");
        m.set_fluid_refinement("Flow", 2, None).unwrap();
        m.set_fluid_refinement("Flow", 1, None).unwrap();
        assert!(m.fluid_domain("Flow").unwrap().refinement.is_empty());
        let e = m.set_fluid_refinement("Flow", 1, None).unwrap_err().to_string();
        assert!(e.contains("refinement level 1"), "{e}");
    }

    #[test]
    fn refinement_round_trips_through_json() {
        let saved = serde_json::to_value(channel()).unwrap();
        assert!(saved.get("refinement").is_none(), "a domain without boxes writes no key");
        let mut d = channel();
        d.refinement = vec![level_one()];
        let json = serde_json::to_value(&d).unwrap();
        assert_eq!(json["refinement"][0]["level"], 1);
        let loaded: FluidDomain = serde_json::from_value(json).unwrap();
        assert_eq!(loaded, d);
    }
}
