// SPDX-License-Identifier: MIT
//! Topology studies (mitcad#1335 section 13, mitcad#3281): the material
//! of the study's bodies (the design space) that carries the study's loads
//! most stiffly with a target share of its volume or a target mass. Their
//! settings (`"topology"` in the file form) and their solve through
//! `mitcad-fea` ([`mitcad_fea::topology`]).
//!
//! A topology study has the supports, loads and load cases of a static
//! study. Faces with supports and loads keep their material within an
//! offset (a frictionless support, most often a symmetry plane, does not);
//! the study may keep more faces and whole bodies, and keep other bodies'
//! volume empty (obstacles). Manufacturing constraints: symmetry planes
//! across X, Y or Z, the smallest member (the filter radius), an overhang
//! angle for 3D printing with its build direction, an extrusion direction
//! and a milling direction, from one side or both; the directions along an
//! axis by name or any other as a vector (mitcad#4810). A minimum safety
//! factor holds the stresses under the material's yield strength over it
//! during the optimisation (mitcad#4810). Kept bodies and obstacles are
//! placed by their occurrences, as the study's bodies are (mitcad#3883,
//! mitcad#4810).
//!
//! The solve meshes the bodies (for the loads and supports), optimises on
//! a voxel grid, and then checks the result as a body
//! ([`verify`]): the densities' iso-surface at the study's threshold,
//! smoothed, meshed by the analysis mesher, its faces near the faces of the
//! supports and loads given their tags, solved as a linear static study;
//! its compliance against the voxels' of the same design cut at the
//! threshold (not the grey design the optimisation ended on, whose grey
//! voxels still carry load). The results keep the densities and
//! the history ([`mitcad_fea::TopologyResult`]) and the check's static
//! results as their load cases, on the optimised shape's mesh.
//!
//! With the target Lightest ([`super::lightest`], mitcad#6645) the check is
//! part of the optimisation: every round's body is analysed and steers the
//! next, and the buckling of the last one is worked out besides.

use std::collections::HashMap;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use super::lightest::{self, TargetName};
use super::problem::{
    BodyInput, SizedBy, join_bodies, solve_error, solver_settings, static_problem,
};
use super::stage_times;
use super::{BodyNames, Entities, LoadSpec, SimulationStudy, StudyBody, StudyKind, SupportSpec};
use crate::ids::BodyUid;
use crate::topo::FaceName;
use crate::transform::Transform;
use mitcad_fea::store::StoredResults;
use mitcad_fea::topology::iso::{IsoSurface, iso_surface, iso_surface_within};
use mitcad_fea::topology::lightest::{Found, LightestEnd, Wanted};
use mitcad_fea::topology::lightest_shape::{AnalysedShape, optimise_lightest};
use mitcad_fea::topology::{Surface, VoxelGrid};
use mitcad_fea::{
    Control, Direction, FeaError, Milling, StaticSolution, TopologyIteration, TopologyResult,
    TopologySettings, TopologyStatus, Verification,
};
use mitcad_tetmesh::{FaceSurface, MeshControl, MeshSizes, SurfaceMesh, Triangulation};
use mitcad_vec3::{self as v3, Vec3};

/// The volume fraction of a new topology study.
pub const DEFAULT_FRACTION: f64 = 0.3;
/// The density at which the shape's surface lies by default.
pub const DEFAULT_THRESHOLD: f64 = 0.5;
/// The smoothing steps of the shape by default.
pub const DEFAULT_SMOOTHING: usize = 10;
/// The most design iterations by default.
pub const DEFAULT_ITERATIONS: usize = 200;
/// The most design iterations a study may ask for.
pub const MAX_ITERATIONS: usize = 2000;
/// The most smoothing steps.
pub const MAX_SMOOTHING: usize = 200;

/// An axis by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AxisName {
    X,
    Y,
    Z,
}

impl AxisName {
    pub fn index(self) -> usize {
        match self {
            Self::X => 0,
            Self::Y => 1,
            Self::Z => 2,
        }
    }
}

/// A direction along an axis: `x` (towards larger X), `-x`, and so on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DirectionName {
    #[serde(rename = "x")]
    PlusX,
    #[serde(rename = "-x")]
    MinusX,
    #[serde(rename = "y")]
    PlusY,
    #[serde(rename = "-y")]
    MinusY,
    #[serde(rename = "z")]
    PlusZ,
    #[serde(rename = "-z")]
    MinusZ,
}

impl DirectionName {
    pub fn solver(self) -> Direction {
        let (axis, positive) = match self {
            Self::PlusX => (0, true),
            Self::MinusX => (0, false),
            Self::PlusY => (1, true),
            Self::MinusY => (1, false),
            Self::PlusZ => (2, true),
            Self::MinusZ => (2, false),
        };
        Direction::axis(axis, positive)
    }
}

/// A direction of a manufacturing constraint (mitcad#4810): along an axis
/// by name (`"x"`, `"-z"`, …) or any other as a vector `[x, y, z]` in the
/// design's coordinates (its length does not matter).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DirectionSpec {
    Named(DirectionName),
    Vector([f64; 3]),
}

impl DirectionSpec {
    /// The solver's unit direction; none for a zero or not finite vector.
    pub fn solver(self) -> Option<Direction> {
        match self {
            Self::Named(name) => Some(name.solver()),
            Self::Vector(v) => Direction::new(v),
        }
    }
}

impl From<DirectionName> for DirectionSpec {
    fn from(name: DirectionName) -> Self {
        Self::Named(name)
    }
}

/// Bodies a topology study's settings name (kept bodies, obstacles), each
/// in a placement (mitcad#4810): in the file form a body's uid, or
/// `{"body", "occurrence"}` for the body in the placement its occurrence
/// path gives, as a study's bodies are written.
mod placed_bodies {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use crate::ids::BodyUid;
    use crate::simulation::StudyBody;

    #[derive(Serialize, Deserialize)]
    #[serde(untagged)]
    enum Form {
        Uid(BodyUid),
        Placed(StudyBody),
    }

    pub fn serialize<S: Serializer>(bodies: &[StudyBody], s: S) -> Result<S::Ok, S::Error> {
        let forms: Vec<Form> = bodies
            .iter()
            .map(|b| {
                if b.occurrence.is_empty() {
                    Form::Uid(b.body)
                } else {
                    Form::Placed(b.clone())
                }
            })
            .collect();
        forms.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<StudyBody>, D::Error> {
        let forms = Vec::<Form>::deserialize(d)?;
        Ok(forms
            .into_iter()
            .map(|form| match form {
                Form::Uid(body) => StudyBody {
                    body,
                    occurrence: Default::default(),
                },
                Form::Placed(body) => body,
            })
            .collect())
    }
}

/// A symmetry plane across an axis at a coordinate (mm).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SymmetryPlane {
    pub axis: AxisName,
    pub at: f64,
}

/// 3D printing's overhang: the build direction and the smallest angle an
/// overhang may make with the build plate (degrees).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Overhang {
    pub build: DirectionSpec,
    #[serde(default = "default_overhang")]
    pub angle: f64,
}

fn default_overhang() -> f64 {
    45.0
}

fn default_fraction() -> f64 {
    DEFAULT_FRACTION
}

fn is_default_fraction(value: &f64) -> bool {
    *value == DEFAULT_FRACTION
}

fn default_threshold() -> f64 {
    DEFAULT_THRESHOLD
}

fn is_default_threshold(value: &f64) -> bool {
    *value == DEFAULT_THRESHOLD
}

fn default_smoothing() -> usize {
    DEFAULT_SMOOTHING
}

fn is_default_smoothing(value: &usize) -> bool {
    *value == DEFAULT_SMOOTHING
}

fn yes() -> bool {
    true
}

fn is_yes(value: &bool) -> bool {
    *value
}

/// A topology study's settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudyTopology {
    /// The least material that holds the lowest safety factor instead of a
    /// share of the volume or a mass (mitcad#6645); none: those.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<TargetName>,
    /// The share of the design space's volume the result keeps (0 to 1;
    /// the kept regions count).
    #[serde(
        default = "default_fraction",
        skip_serializing_if = "is_default_fraction"
    )]
    pub volume_fraction: f64,
    /// A target mass (kg) instead of the volume fraction: the design
    /// space's material's density gives the fraction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mass: Option<f64>,
    /// The voxels' side (mm); none: the box in about 60 000 voxels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voxel_size: Option<f64>,
    /// The density filter's radius (mm): members are at least about twice
    /// it; none: 1.5 voxels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter_radius: Option<f64>,
    /// How far around the faces of the supports and loads the material is
    /// kept beyond the voxels the faces pass through (mm); none: 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_offset: Option<f64>,
    /// More faces kept, with the same offset.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keep_faces: Vec<FaceName>,
    /// The study's bodies kept whole: without an occurrence path in every
    /// placement the study has the body in, with one in that placement
    /// only (mitcad#4810).
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "placed_bodies")]
    pub keep_bodies: Vec<StudyBody>,
    /// Bodies of the design whose volume stays empty, each where its
    /// occurrence places it (mitcad#4810): the path given, else its
    /// component's first placement. Not a placement the study analyses.
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "placed_bodies")]
    pub obstacles: Vec<StudyBody>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub symmetry: Vec<SymmetryPlane>,
    /// The result is the same along this direction (an extrusion; its
    /// sense does not matter).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extrusion: Option<DirectionSpec>,
    /// The direction a milling tool moves into the part: every void is
    /// open towards it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub milling: Option<DirectionSpec>,
    /// The milling tool also comes from the other side: every void is open
    /// towards one of the two (mitcad#4810).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub two_sided_milling: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overhang: Option<Overhang>,
    /// The most design iterations; none: 200.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_iterations: Option<usize>,
    /// The largest change of a density at which the design is done; none:
    /// 0.01.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<f64>,
    /// The density at which the shape's surface lies.
    #[serde(
        default = "default_threshold",
        skip_serializing_if = "is_default_threshold"
    )]
    pub threshold: f64,
    /// The smoothing steps of the shape.
    #[serde(
        default = "default_smoothing",
        skip_serializing_if = "is_default_smoothing"
    )]
    pub smoothing: usize,
    /// Whether the shape is checked with a static analysis after the
    /// optimisation.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub verify: bool,
    /// The lowest safety factor (the material's yield strength over the
    /// von Mises stress) the result may have: a stress constraint during
    /// the optimisation (mitcad#4810, the method of moving asymptotes),
    /// and the checked shape's results say whether it holds there. With
    /// the target Lightest what the shape must hold, 2 when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_safety_factor: Option<f64>,
    /// With the target Lightest: how far the loaded faces may move at the
    /// most, mm; none: not limited (mitcad#6645).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_displacement: Option<f64>,
}

impl Default for StudyTopology {
    fn default() -> Self {
        Self {
            target: None,
            volume_fraction: DEFAULT_FRACTION,
            mass: None,
            voxel_size: None,
            filter_radius: None,
            keep_offset: None,
            keep_faces: Vec::new(),
            keep_bodies: Vec::new(),
            obstacles: Vec::new(),
            symmetry: Vec::new(),
            extrusion: None,
            milling: None,
            two_sided_milling: false,
            overhang: None,
            max_iterations: None,
            tolerance: None,
            threshold: DEFAULT_THRESHOLD,
            smoothing: DEFAULT_SMOOTHING,
            verify: true,
            min_safety_factor: None,
            max_displacement: None,
        }
    }
}

impl StudyTopology {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// What the lightest shape must hold; none with another target.
    pub fn wanted(&self) -> Option<Wanted> {
        self.target.map(|TargetName::Lightest| {
            lightest::wanted(self.min_safety_factor, self.max_displacement)
        })
    }

    /// Why the settings cannot be kept for `study`, in words.
    pub fn check(&self, study: &SimulationStudy, names: &BodyNames<'_>) -> Result<(), String> {
        let name = &study.name;
        let fraction = self.volume_fraction;
        if !(fraction.is_finite() && fraction > 0.0 && fraction < 1.0) {
            return Err(format!(
                "{name}: the volume fraction must be between 0 and 1"
            ));
        }
        let positive = |v: Option<f64>| v.is_none_or(|v| v.is_finite() && v > 0.0);
        if !positive(self.mass) {
            return Err(format!("{name}: the target mass must be positive"));
        }
        if !positive(self.voxel_size) {
            return Err(format!("{name}: the voxel size must be positive"));
        }
        if !positive(self.filter_radius) {
            return Err(format!("{name}: the filter radius must be positive"));
        }
        if self
            .keep_offset
            .is_some_and(|v| !(v.is_finite() && v >= 0.0))
        {
            return Err(format!(
                "{name}: the offset kept around supports and loads must not be negative"
            ));
        }
        for (i, plane) in self.symmetry.iter().enumerate() {
            if !plane.at.is_finite() {
                return Err(format!("{name}: a symmetry plane's position is not finite"));
            }
            if self.symmetry[..i].iter().any(|p| p.axis == plane.axis) {
                return Err(format!("{name}: two symmetry planes across the same axis"));
            }
        }
        if let Some(overhang) = &self.overhang
            && !(overhang.angle.is_finite() && overhang.angle > 0.0 && overhang.angle < 90.0)
        {
            return Err(format!(
                "{name}: the overhang angle must be between 0° and 90°"
            ));
        }
        for (what, direction) in [
            ("extrusion", self.extrusion),
            ("milling", self.milling),
            ("build", self.overhang.map(|o| o.build)),
        ] {
            if direction.is_some_and(|d| d.solver().is_none()) {
                return Err(format!("{name}: the {what} direction must not be zero"));
            }
        }
        if self.two_sided_milling && self.milling.is_none() {
            return Err(format!(
                "{name}: two-sided milling needs a milling direction"
            ));
        }
        if let Some(iterations) = self.max_iterations
            && !(1..=MAX_ITERATIONS).contains(&iterations)
        {
            return Err(format!(
                "{name}: a topology optimization takes 1 to {MAX_ITERATIONS} iterations"
            ));
        }
        if let Some(tolerance) = self.tolerance
            && !(tolerance.is_finite() && tolerance > 0.0 && tolerance < 1.0)
        {
            return Err(format!(
                "{name}: the optimization's tolerance must be between 0 and 1"
            ));
        }
        if !(self.threshold.is_finite() && self.threshold > 0.0 && self.threshold < 1.0) {
            return Err(format!(
                "{name}: the shape's threshold must be between 0 and 1"
            ));
        }
        if self.smoothing > MAX_SMOOTHING {
            return Err(format!(
                "{name}: the shape takes at most {MAX_SMOOTHING} smoothing steps"
            ));
        }
        lightest::check_limits(
            name,
            self.target.is_some(),
            self.min_safety_factor,
            self.max_displacement,
        )?;
        if self.target.is_some() {
            if fraction != DEFAULT_FRACTION || self.mass.is_some() {
                return Err(format!(
                    "{name}: the target Lightest finds the volume itself: leave out the volume and the mass to keep"
                ));
            }
            if !self.verify {
                return Err(format!(
                    "{name}: the target Lightest always checks the shape, as the check decides what is light enough: leave the check on"
                ));
            }
        }
        for (i, kept) in self.keep_bodies.iter().enumerate() {
            let body = names.placed(kept);
            if self.keep_bodies[..i].contains(kept) {
                return Err(format!("{name}: kept body {body} is listed more than once"));
            }
            if !study.bodies.iter().any(|b| b.body == kept.body) {
                return Err(format!(
                    "{name}: kept body {body} is not one of the study's bodies"
                ));
            }
        }
        for (i, obstacle) in self.obstacles.iter().enumerate() {
            let body = names.placed(obstacle);
            if self.obstacles[..i].contains(obstacle) {
                return Err(format!("{name}: obstacle {body} is listed more than once"));
            }
            // The same placement as a study body's (a component placed
            // twice may be studied in one placement and be an obstacle in
            // the other; the document compares the placements themselves).
            if study
                .bodies
                .iter()
                .any(|b| b.body == obstacle.body && b.occurrence == obstacle.occurrence)
            {
                return Err(format!(
                    "{name}: obstacle {body} is one of the study's bodies: keep it out of the study"
                ));
            }
        }
        Ok(())
    }

    /// The study bodies (their indices) a kept body names: without an
    /// occurrence path every placement of the body, with one the study body
    /// in that placement. `path` gives a study body's placement as the
    /// document resolves it (its own path, else its component's first
    /// placement).
    pub fn kept_indices(
        &self,
        study: &SimulationStudy,
        path: &dyn Fn(&StudyBody) -> Vec<crate::ids::OccurrenceUid>,
    ) -> Vec<usize> {
        study
            .bodies
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                self.keep_bodies.iter().any(|kept| {
                    kept.body == b.body
                        && (kept.occurrence.is_empty() || kept.occurrence.0 == path(b))
                })
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// The kept faces as entities, for the study's check of names.
    pub fn kept_entities(&self) -> Entities {
        Entities {
            faces: self.keep_faces.clone(),
            ..Entities::default()
        }
    }
}

/// A body named by the settings, with its placement when it has one
/// (`F2.b0 in O1/O4`).
pub fn placed_label(body: &StudyBody) -> String {
    if body.occurrence.is_empty() {
        body.body.to_string()
    } else {
        format!("{} in {}", body.body, body.occurrence)
    }
}

/// What keeps a topology study from being solved besides its bodies and
/// entities, in words.
pub fn problems(study: &SimulationStudy) -> Vec<String> {
    let mut problems = Vec::new();
    if study.kind != StudyKind::Topology {
        return problems;
    }
    if study.supports.is_empty() {
        problems.push("the study has no supports".to_owned());
    }
    if study.loads.is_empty() {
        problems.push("the study has no loads".to_owned());
    }
    for load in &study.loads {
        if matches!(load.kind, LoadSpec::Gravity { .. }) {
            problems.push(format!(
                "load {}: a topology optimization takes no gravity, as its weight changes with its shape",
                load.name
            ));
        }
        // mitcad#6074.
        if matches!(
            load.kind,
            LoadSpec::Rotation { .. } | LoadSpec::Propeller { .. }
        ) {
            problems.push(format!(
                "load {}: a topology optimization takes no rotation and no propeller's load, as its shape and weight change",
                load.name
            ));
        }
    }
    for (load, _) in study.aircraft_studies() {
        problems.push(format!(
            "load {}: a topology optimization takes no aircraft's load, as its shape changes",
            load.name
        ));
    }
    for support in &study.supports {
        if let SupportSpec::Displacement { x, y, z, .. } = &support.kind
            && [x, y, z].iter().any(|v| v.is_some_and(|v| v != 0.0))
        {
            problems.push(format!(
                "support {}: a topology optimization's supports hold at 0: they do not move",
                support.name
            ));
        }
    }
    // mitcad#6151.
    problems.extend(super::conditions::refused_by_optimization(
        study,
        "a topology optimization",
    ));
    problems.extend(manufacturing_problems(&study.topology));
    if study.topology.target.is_some() {
        problems.extend(lightest::problems(study));
    }
    if study.convergence.is_some() {
        problems.push("a topology optimization has no mesh convergence; turn it off".to_owned());
    }
    problems
}

/// The manufacturing constraints that undo each other, in words. Each acts
/// on the densities the one before it left: the symmetry on the variables,
/// then the milling, which fills under material, then the overhangs, which
/// take unsupported material away.
fn manufacturing_problems(topology: &StudyTopology) -> Vec<String> {
    const NEAR: f64 = 1e-9;
    let mut problems = Vec::new();
    let milling = topology.milling.and_then(DirectionSpec::solver);
    let build = topology.overhang.and_then(|o| o.build.solver());
    for plane in &topology.symmetry {
        let axis = plane.axis.index();
        let name = ["X", "Y", "Z"][axis];
        // The mirror image of the direction is the direction itself, or its
        // opposite where the tool comes from both sides.
        if milling.is_some_and(|direction| {
            let along = direction.vector()[axis].abs();
            along > NEAR && !(topology.two_sided_milling && along > 1.0 - NEAR)
        }) {
            problems.push(format!(
                "milling does not keep the shape symmetric across {name}: mill across that axis, \
                 turn on Two-Sided Milling along it, or turn the symmetry off"
            ));
        }
        if build.is_some_and(|direction| direction.vector()[axis].abs() > NEAR) {
            problems.push(format!(
                "3D printing does not keep the shape symmetric across {name}: choose a build \
                 direction across that axis, or turn the symmetry off"
            ));
        }
    }
    if let (Some(milling), Some(build)) = (milling, build)
        && v3::dot(milling.vector(), build.vector()).abs() < 1.0 - NEAR
    {
        problems.push(
            "milling and 3D printing in different directions undo each other: mill along the \
             build direction, or turn one of them off"
                .to_owned(),
        );
    }
    problems
}

/// The key of a topology study's results: also the obstacles' shapes.
/// Each obstacle is given with its shape's version and the placement its
/// occurrence puts it in (mitcad#4810): an occurrence moved makes the
/// results out of date.
pub fn topology_key(base: &str, obstacles: &[(BodyUid, u128, Transform)]) -> String {
    if obstacles.is_empty() {
        return base.to_owned();
    }
    let mut fingerprint = crate::fingerprint::Fingerprint::new("simulation topology");
    fingerprint.str(base);
    fingerprint.u64(obstacles.len() as u64);
    for (body, version, placement) in obstacles {
        fingerprint.str(&body.to_string());
        fingerprint.bytes(&version.to_le_bytes());
        if !placement.is_identity() {
            for value in placement
                .linear
                .iter()
                .flatten()
                .chain(&placement.translation)
            {
                fingerprint.bytes(&value.to_bits().to_le_bytes());
            }
        }
    }
    format!("{:032x}", fingerprint.finish())
}

/// The design so far of a running optimisation, for its progress.
#[derive(Clone, Debug, PartialEq)]
pub struct TopologyLive {
    pub grid: VoxelGrid,
    pub density: Vec<f64>,
    pub history: Vec<TopologyIteration>,
    /// Where the search for the lightest shape is (mitcad#6645).
    pub lightest: Option<LightestLive>,
    /// The bodies it has analysed, in their order.
    pub bodies: Vec<TriedBody>,
}

/// A body that the search for the lightest shape analysed.
#[derive(Clone, Debug, PartialEq)]
pub struct TriedBody {
    /// How long its meshing and its analysis took.
    pub seconds: f64,
    /// What they found, or why it could not be analysed.
    pub found: Result<Found, String>,
    /// Per load case how the loaded node moves that moves the farthest, mm.
    pub moved: Vec<Vec3>,
    /// Where it is the weakest ([`lightest::weakest_of`]).
    pub weakest: Option<lightest::Weakest>,
}

impl std::fmt::Display for TriedBody {
    /// For a log, not for the user.
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{:.1} s: ", self.seconds)?;
        match &self.found {
            Ok(found) => write!(
                f,
                "factor {:.3}, displacement {:.5}, volume {:.0}",
                found.lowest(),
                found.displacement,
                found.amount
            )?,
            Err(why) => f.write_str(why)?,
        }
        for [x, y, z] in &self.moved {
            write!(f, ", moved ({x:.5}, {y:.5}, {z:.5})")?;
        }
        if let Some(weakest) = &self.weakest {
            let ([x, y, z], [low, high]) = (weakest.place, weakest.stresses);
            write!(f, ", weakest ({x:.1}, {y:.1}, {z:.1})")?;
            write!(f, ", share {:.3}, {:.2} deep", weakest.share, weakest.deep)?;
            write!(f, " ({low:.0}..{high:.0} MPa)")?;
        }
        Ok(())
    }
}

/// Where a running search for the lightest shape is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightestLive {
    /// The round, from 1; 0 while the full design space is looked at.
    pub round: usize,
    pub step: LightestStep,
    /// What the last body's analysis found.
    pub found: Option<Found>,
}

/// What a round of the search is at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightestStep {
    Optimising,
    /// Analysing the shape as a body.
    Checking,
    /// Working out when the last shape buckles.
    Buckling,
}

/// What a topology study's solve takes besides its meshed bodies: the
/// obstacles' closed surfaces, each where its occurrence places it, and
/// the kept bodies (indices into the study's bodies) as the document
/// resolves their placements (none: by the paths as written).
#[derive(Clone, Debug, Default)]
pub struct TopologyInputs {
    pub obstacles: Vec<Surface>,
    pub kept_bodies: Option<Vec<usize>>,
}

/// The iso-surface of a result at `threshold` with `smoothing` steps.
/// The iso-surface's triangles are coarsened (Decimate's quadric edge
/// collapses, `crate::mesh_tools::decimate`) within a twentieth of a
/// voxel: marching tetrahedra leaves many triangles far smaller than a
/// voxel, which the body made of the shape and the mesh of its check do not
/// need (the check's tet10 mesh otherwise follows them down to a size that
/// does not fit in memory).
/// Only the load path makes the shape: material above the threshold that
/// does not reach the supports floats and is left out
/// ([`TopologyResult::load_path`]).
///
/// A lightest shape is flush with its design space's faces
/// ([`iso_surface_within`], mitcad#7197): its members are a few voxels thick, and
/// pulled inwards at the faces they would be the thinnest at their edges, where a
/// bent one has its highest stress, and uneven along their length.
pub fn shape_of(result: &TopologyResult, threshold: f64, smoothing: usize) -> IsoSurface {
    let density = result.load_path(threshold);
    let tolerance = result.grid.size / 20.0;
    if result.is_lightest() {
        let space: Vec<bool> = result
            .roles
            .iter()
            .map(|role| *role != mitcad_fea::topology::Role::Void)
            .collect();
        let raw = iso_surface_within(&result.grid, &density, threshold, smoothing, &space);
        // The edges along the design space's faces stay where they are.
        coarsened_to(raw, tolerance, std::f64::consts::FRAC_PI_4)
    } else {
        coarsened(
            iso_surface(&result.grid, &density, threshold, smoothing),
            tolerance,
        )
    }
}

/// `shape` with its triangles collapsed within `tolerance`; as it is when
/// the decimation refuses it.
pub(crate) fn coarsened(shape: IsoSurface, tolerance: f64) -> IsoSurface {
    coarsened_to(shape, tolerance, std::f64::consts::FRAC_PI_2)
}

/// The same, the edges kept whose triangles meet at more than `sharp_angle`.
fn coarsened_to(shape: IsoSurface, tolerance: f64, sharp_angle: f64) -> IsoSurface {
    use crate::mesh_tools::decimate::{DecimateOptions, decimate};
    if shape.triangles.is_empty() {
        return shape;
    }
    let mesh = crate::exchange::TriangleMesh {
        vertices: shape.points.clone(),
        triangles: shape.triangles.clone(),
    };
    let options = DecimateOptions {
        triangles: None,
        tolerance: Some(tolerance),
        sharp_angle,
    };
    match decimate(&mesh, &options) {
        Ok(done) if !done.mesh.triangles.is_empty() => IsoSurface {
            points: done.mesh.vertices,
            triangles: done.mesh.triangles,
            dropped: shape.dropped,
        },
        _ => shape,
    }
}

/// The density a target mass is measured by, t/mm³: the materials' own.
/// Refused in words when they differ, as the mass then follows from where
/// the material is kept and not from how much of it.
pub fn one_density<'a>(
    materials: impl Iterator<Item = &'a mitcad_fea::Material>,
) -> Result<f64, String> {
    let mut found: Option<(f64, &str)> = None;
    for material in materials {
        let density = material
            .density
            .filter(|d| *d > 0.0)
            .ok_or("a target mass needs the material's density")?;
        match found {
            None => found = Some((density, material.name.as_str())),
            Some((first, name)) if (density - first).abs() > 1e-9 * first => {
                return Err(format!(
                    "a target mass needs bodies of one density; {name} and {} differ: give the volume to keep instead",
                    material.name
                ));
            }
            Some(_) => {}
        }
    }
    found
        .map(|(density, _)| density)
        .ok_or_else(|| "a target mass needs the material's density".to_owned())
}

/// Solves a topology study whose bodies are meshed: the optimisation,
/// then the check of its shape (when the study asks for it).
#[allow(clippy::too_many_arguments)]
pub fn solve_topology(
    study: &SimulationStudy,
    key: String,
    bodies: Vec<BodyInput>,
    mesh_info: String,
    inputs: &TopologyInputs,
    control: &Control,
    meshing: &MeshControl,
    live: &Mutex<Option<TopologyLive>>,
) -> Result<StoredResults, String> {
    if study.kind != StudyKind::Topology {
        return Err(format!("{} is not a topology optimization", study.name));
    }
    let names: Vec<String> = bodies.iter().map(|b| b.name.clone()).collect();
    let joined = join_bodies(bodies)?;
    let settings = &study.topology;
    let kept_faces = joined
        .selection("the kept faces", &settings.kept_entities())?
        .faces;
    let problem = static_problem(study, joined)?;
    let solver = solver_settings(study);
    let defaults = TopologySettings::default();
    let mut fea = TopologySettings {
        volume_fraction: settings.volume_fraction,
        voxel_size: settings.voxel_size,
        filter_radius: settings.filter_radius,
        preserve_offset: settings.keep_offset,
        preserve_faces: kept_faces,
        // The kept bodies in their placements: as the document resolved
        // them, else by the paths as written.
        preserve_bodies: match &inputs.kept_bodies {
            Some(kept) => kept.clone(),
            None => settings.kept_indices(study, &|b| b.occurrence.0.clone()),
        },
        symmetry: settings
            .symmetry
            .iter()
            .map(|p| (p.axis.index(), p.at))
            .collect(),
        extrusion: settings.extrusion.and_then(DirectionSpec::solver),
        milling: settings
            .milling
            .and_then(DirectionSpec::solver)
            .map(|direction| Milling {
                direction,
                two_sided: settings.two_sided_milling,
            }),
        overhang: settings
            .overhang
            .and_then(|o| o.build.solver().map(|build| (build, o.angle.to_radians()))),
        min_safety_factor: settings.min_safety_factor,
        max_iterations: settings.max_iterations.unwrap_or(DEFAULT_ITERATIONS),
        tolerance: settings.tolerance.unwrap_or(defaults.tolerance),
        memory_limit: solver.memory_limit,
        ..defaults
    };
    let wanted = settings.wanted();
    if let Some(wanted) = &wanted {
        fea.min_safety_factor = Some(wanted.safety_factor);
    }
    let lock = || match live.lock() {
        Ok(slot) => slot,
        Err(poisoned) => poisoned.into_inner(),
    };
    // What the last body's analysis found, for the progress.
    let last_found = std::cell::Cell::new(None);
    let tried = std::cell::RefCell::new(Vec::<TriedBody>::new());
    let observer = |snapshot: &mitcad_fea::TopologySnapshot| {
        *lock() = Some(TopologyLive {
            grid: *snapshot.grid,
            density: snapshot.density.to_vec(),
            history: snapshot.history.to_vec(),
            lightest: wanted.is_some().then(|| LightestLive {
                round: snapshot.round,
                step: LightestStep::Optimising,
                found: last_found.get(),
            }),
            bodies: tried.borrow().clone(),
        });
    };
    let step = |step: LightestStep| {
        if let Some(at) = lock().as_mut().and_then(|live| live.lightest.as_mut()) {
            at.step = step;
            at.found = last_found.get();
        }
    };
    control.report(mitcad_fea::Stage::Check, 0.0);
    // Stopped by a cancel between its parts too (mitcad#6426).
    let model = mitcad_fea::topology::voxel_model_until(&problem, &fea, &inputs.obstacles, control)
        .map_err(|e| solve_error(e, SizedBy::TopologyVoxels))?;
    if let Some(mass) = settings.mass {
        fea.volume_fraction = mass_share(&problem, &model, mass)?;
    }
    let design_space = mitcad_fea::topology::body_volumes(&problem, &model.plan.grid);
    let filled = mitcad_fea::topology::filled_faces(&problem, &model);
    let wall = mitcad_fea::topology::rounded_wall(&problem, &model.plan.grid);
    control.check().map_err(|e| e.to_string())?;
    let to_check = ToCheck {
        problem: &problem,
        model: &model,
        settings,
        tolerance: fea.solver_tolerance,
        solver: &solver,
        meshing,
    };
    let (result, volume, checked) = match wanted {
        Some(wanted) => {
            // The checks report no progress of their own: the search's goes
            // on.
            let quiet = control.quiet();
            let mut check = |result: &TopologyResult| -> Result<AnalysedShape<Kept>, FeaError> {
                step(LightestStep::Checking);
                let began = std::time::Instant::now();
                let (volume, checked) = to_check.check(result, &quiet);
                // A stop during the check says so, not that it failed.
                control.check()?;
                let checked = checked.map(|checked| {
                    let (found, factors) = lightest::found_of(&checked.0, &model, volume);
                    (checked, found, factors)
                });
                let weakest = checked.as_ref().ok().and_then(|(checked, _, factors)| {
                    lightest::weakest_of(&checked.0, &model, factors)
                });
                let body = TriedBody {
                    seconds: began.elapsed().as_secs_f64(),
                    found: checked
                        .as_ref()
                        .map(|(_, found, _)| *found)
                        .map_err(Clone::clone),
                    moved: checked
                        .as_ref()
                        .map(|(checked, _, _)| checked.0.moved.clone())
                        .unwrap_or_default(),
                    weakest,
                };
                stage_times::body(tried.borrow().len() + 1, &body);
                if let Some(live) = lock().as_mut() {
                    live.bodies.push(body.clone());
                }
                tried.borrow_mut().push(body);
                let (checked, found, factors) = checked.map_err(FeaError::Setup)?;
                last_found.set(Some(found));
                Ok(AnalysedShape {
                    found,
                    nodes: checked.0.problem.mesh.nodes.clone(),
                    factors,
                    moved: checked.0.moved.clone(),
                    kept: (volume, checked),
                })
            };
            let (mut result, kept) =
                optimise_lightest(&model, &fea, wanted, control, Some(&observer), &mut check)
                    .map_err(|e| solve_error(e, SizedBy::TopologyVoxels))?;
            match kept {
                Some((volume, checked)) => {
                    if let Some(search) = result.lightest.as_mut()
                        && search.end != LightestEnd::Stopped
                    {
                        step(LightestStep::Buckling);
                        search.buckling = lightest::buckling_of(&checked.0, &solver, &quiet);
                        if control.check().is_err() {
                            search.end = LightestEnd::Stopped;
                            result.status = TopologyStatus::Stopped;
                        }
                    }
                    (result, volume, Some(Ok(checked)))
                }
                None => {
                    let why = result
                        .lightest
                        .as_ref()
                        .and_then(|l| l.rounds.get(l.chosen?)?.found.as_ref().err().cloned())
                        .unwrap_or_else(|| "the shape was not checked".to_owned());
                    let volume = shape_of(&result, settings.threshold, settings.smoothing).volume();
                    (result, volume, Some(Err(why)))
                }
            }
        }
        None => {
            let result =
                mitcad_fea::topology::optimise_model(&model, &fea, control, Some(&observer))
                    .map_err(|e| solve_error(e, SizedBy::TopologyVoxels))?;
            if settings.verify {
                let (volume, checked) = to_check.check(&result, control);
                (result, volume, Some(checked))
            } else {
                (result, 0.0, None)
            }
        }
    };
    let mut result = result;
    let empty = || StaticSolution {
        cases: Vec::new(),
        method: mitcad_fea::Method::Iterative,
        dofs: 0,
        memory: 0,
        // The voxel solves run on the CPU (the optimisation's own
        // multigrid); a checked shape names its static solve's device.
        device: "CPU".to_owned(),
        gpu_full: None,
    };
    let (mesh, solution, info, bodies) = match checked {
        Some(Ok((checked, voxels))) => {
            let name = format!("{} shape", study.name);
            let info = super::mesh_info_json(&[(name.clone(), checked.info)]).to_string();
            result.verification = Some(Verification {
                compliance: Ok(checked.compliance),
                voxel_compliance: voxels,
                volume,
            });
            (checked.problem.mesh, checked.solution, info, vec![name])
        }
        // A stop during the check keeps the optimisation's result.
        Some(Err(why)) => {
            result.verification = Some(Verification {
                compliance: Err(why),
                voxel_compliance: result.compliance(),
                volume,
            });
            (mitcad_fea::Mesh::default(), empty(), mesh_info, names)
        }
        None => (mitcad_fea::Mesh::default(), empty(), mesh_info, names),
    };
    Ok(StoredResults {
        key,
        mesh,
        bodies,
        mesh_info: with_design_space(&info, design_space, (filled, wall), study.topology.overhang),
        solution,
        eigen: None,
        thermal: None,
        nonlinear: None,
        contact: None,
        structural: None,
        topology: Some(result),
        printed: None,
        vibration: None,
        impact: None,
    })
}

/// A checked shape: its volume, its analysis and the voxels' compliance of
/// the same design.
type Kept = (f64, (Checked, f64));

/// What the check of a design's shape takes besides the design.
struct ToCheck<'a> {
    problem: &'a mitcad_fea::StaticProblem,
    model: &'a mitcad_fea::topology::VoxelModel,
    settings: &'a StudyTopology,
    tolerance: f64,
    solver: &'a mitcad_fea::SolverSettings,
    meshing: &'a MeshControl,
}

impl ToCheck<'_> {
    /// The volume of a design's shape and the shape's analysis as a body
    /// with the voxels' compliance of the same design cut at the threshold
    /// (not the grey design the optimisation ended on), or why it could not
    /// be analysed.
    fn check(
        &self,
        result: &TopologyResult,
        control: &Control,
    ) -> (f64, Result<(Checked, f64), String>) {
        let threshold = self.settings.threshold;
        let shape = shape_of(result, threshold, self.settings.smoothing);
        // Its load path only, as the shape.
        let cut: Vec<f64> = result
            .load_path(threshold)
            .iter()
            .map(|d| if *d > threshold { 1.0 } else { 0.0 })
            .collect();
        let checked =
            mitcad_fea::topology::compliance_of(self.model, &cut, self.tolerance, control)
                .map_err(|e| format!("the cut design cannot be solved on its voxels: {e}"))
                .and_then(|voxels| {
                    verify(
                        self.problem,
                        &shape,
                        result,
                        self.solver,
                        control,
                        self.meshing,
                    )
                    .map(|checked| (checked, voxels))
                });
        (shape.volume(), checked)
    }
}

/// The faces a shape's body is meshed with: each plane between two layers of the voxels
/// that triangles of it lie in is one, the rest of it the first. So the mesh keeps the
/// sharp edges a lightest shape has along its design space's faces, where one without
/// faces has its nodes to either side of them.
fn plane_faces(shape: &IsoSurface, grid: &VoxelGrid) -> (Vec<u32>, Vec<FaceSurface>) {
    let mut surfaces = vec![FaceSurface::Other];
    let mut numbers = HashMap::new();
    let faces = shape
        .triangles
        .iter()
        .map(|triangle| {
            let corners = triangle.map(|i| shape.points[i as usize]);
            for d in 0..3 {
                let [a, b, c] = corners.map(|p| (p[d] - grid.origin[d]) / grid.size);
                let layer = a.round();
                if [a, b, c].iter().any(|at| (at - layer).abs() > 1e-9) {
                    continue;
                }
                let normal = v3::cross(
                    v3::sub(corners[1], corners[0]),
                    v3::sub(corners[2], corners[0]),
                );
                let up = normal[d] > 0.0;
                return *numbers.entry((d, layer as i64, up)).or_insert_with(|| {
                    let mut outward = [0.0; 3];
                    outward[d] = if up { 1.0 } else { -1.0 };
                    surfaces.push(FaceSurface::Plane {
                        point: corners[0],
                        normal: outward,
                    });
                    surfaces.len() as u32 - 1
                });
            }
            0
        })
        .collect();
    (faces, surfaces)
}

/// The surface the body of a result's `shape` is meshed from: a lightest shape with its
/// [`plane_faces`], the shape of another target as one free-form face, also where it
/// has flat sides (mitcad#7836).
pub(super) fn body_surface(shape: &IsoSurface, result: &TopologyResult) -> SurfaceMesh {
    let (faces, surfaces) = if result.is_lightest() {
        plane_faces(shape, &result.grid)
    } else {
        (vec![0; shape.triangles.len()], vec![FaceSurface::Other])
    };
    let triangulation = Triangulation {
        points: shape.points.clone(),
        triangles: shape.triangles.clone(),
        faces,
    };
    SurfaceMesh {
        triangulation: triangulation.clone(),
        surfaces,
        reference: Some(triangulation),
        volume: Some(shape.volume()),
    }
}

/// The share of the design space's voxels that weighs `mass` (kg). The
/// optimisation keeps a share of its voxels, whose volume is not quite the
/// bodies' and leaves out the obstacles'.
fn mass_share(
    problem: &mitcad_fea::StaticProblem,
    model: &mitcad_fea::topology::VoxelModel,
    mass: f64,
) -> Result<f64, String> {
    let density = one_density(
        problem
            .bodies
            .iter()
            .map(|body| &problem.materials[body.material]),
    )?;
    let voxels = model
        .roles
        .iter()
        .filter(|role| **role != mitcad_fea::topology::Role::Void)
        .count();
    // t/mm³ · mm³ = t; the masses in kg.
    let whole = density * voxels as f64 * model.plan.grid.size.powi(3) * 1000.0;
    let fraction = mass / whole;
    if !(fraction > 0.0 && fraction < 1.0) {
        return Err(format!(
            "the target mass {mass} kg is not less than the design space's {whole:.4} kg"
        ));
    }
    Ok(fraction)
}

/// The mesh's facts with the volumes of the design space's bodies and of
/// their voxels (mm³; [`mitcad_fea::topology::body_volumes`]), how many of
/// the bodies' faces the voxels filled in
/// ([`mitcad_fea::topology::filled_faces`]), the wall whose thickness they
/// round the most ([`mitcad_fea::topology::rounded_wall`]), and for a
/// printed design the overhang angle asked and the one the voxels hold
/// (degrees; [`mitcad_fea::topology::held_overhang`]).
fn with_design_space(
    info: &str,
    (volume, voxel_volume): (f64, f64),
    (filled_faces, wall): (usize, Option<mitcad_fea::topology::RoundedWall>),
    overhang: Option<Overhang>,
) -> String {
    let mut info = serde_json::from_str::<serde_json::Value>(info)
        .ok()
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    info["design_space"] = serde_json::json!({
        "volume": volume,
        "voxel_volume": voxel_volume,
        "filled_faces": filled_faces,
        "wall": wall.map(|w| serde_json::json!({
            "thickness": w.thickness,
            "on_voxels": w.on_voxels,
        })),
    });
    if let Some(overhang) = overhang
        && let Some(build) = overhang.build.solver()
    {
        let held = mitcad_fea::topology::held_overhang(build, overhang.angle.to_radians());
        info["overhang"] = serde_json::json!({"asked": overhang.angle, "held": held.to_degrees()});
    }
    info.to_string()
}

/// The optimised shape solved as a body.
pub struct Checked {
    /// The body with its mesh, supports and loads.
    pub problem: mitcad_fea::StaticProblem,
    pub solution: StaticSolution,
    pub info: mitcad_tetmesh::MeshInfo,
    /// The work of the loads summed over the load cases.
    pub compliance: f64,
    /// The largest movement of the loaded faces, mm, and per load case that of
    /// the loaded node that moves the farthest.
    pub displacement: f64,
    pub moved: Vec<Vec3>,
}

/// Checks the optimised shape (see the module): meshed, its faces near
/// the original ones tagged as they are, solved with
/// the study's supports (a frictionless one along the original face's
/// normal), loads (each with its original force along its original line, see
/// [`carried`]) and load cases. Refused in words when the shape is empty,
/// cannot be meshed, or a support or load is on edges or vertices (which do
/// not carry onto the shape).
pub fn verify(
    problem: &mitcad_fea::StaticProblem,
    shape: &IsoSurface,
    result: &TopologyResult,
    solver: &mitcad_fea::SolverSettings,
    control: &Control,
    meshing: &MeshControl,
) -> Result<Checked, String> {
    if shape.triangles.is_empty() {
        return Err("the optimized shape is empty".to_owned());
    }
    let on_points = problem
        .supports
        .iter()
        .any(|s| !s.selection.edges.is_empty() || !s.selection.vertices.is_empty())
        || problem.loads.iter().any(|l| {
            matches!(
                &l.kind,
                mitcad_fea::LoadKind::Force {
                    target: mitcad_fea::Target::Edges(_) | mitcad_fea::Target::Vertices(_),
                    ..
                }
            )
        });
    if on_points {
        return Err(
            "a support or load on edges or vertices does not carry onto the optimized shape"
                .to_owned(),
        );
    }
    let h = result.grid.size;
    let surface = body_surface(shape, result);
    // Elements of one to one and a half voxels: the shape has no detail
    // below a voxel, and its facets' angles are the voxels' steps smoothed,
    // not a curvature to follow (with the default curvature sizing and a
    // quarter voxel's smallest element, a 24 × 8 × 4 mm part on 0.5 mm
    // voxels meshed into 926 241 unknowns).
    let sizes = MeshSizes {
        max_size: Some(1.5 * h),
        min_size: Some(h),
        curvature: 1.0,
        ..MeshSizes::default()
    };
    let meshed = mitcad_tetmesh::mesh_body(&surface, &sizes, meshing)
        .map_err(|e| format!("the optimized shape cannot be meshed: {e}"))?;
    control.check().map_err(|e| e.to_string())?;
    let mut mesh = meshed.mesh;
    // Every face of the bodies, not only those with a support or a load: a
    // facet of the shape belongs to the face it was made from, so that a pad
    // in a larger face does not take the facets round it.
    let original: Vec<([Vec3; 3], Vec3, u32)> = problem
        .mesh
        .faces
        .iter()
        .filter_map(|face| {
            let nodes = problem.mesh.face_nodes(face);
            let corners = [nodes[0], nodes[1], nodes[2]].map(|n| problem.mesh.nodes[n]);
            let normal = v3::unit(v3::cross(
                v3::sub(corners[1], corners[0]),
                v3::sub(corners[2], corners[0]),
            ))?;
            Some((corners, normal, face.face))
        })
        .collect();
    let buckets = Buckets::new(&original, 2.0 * h);
    let unused = u32::MAX - 1;
    for face in &mut mesh.faces {
        let element = &mesh.elements[face.element];
        let local = mitcad_fea::mesh::TET10_FACES[face.local];
        let corners = [local[0], local[1], local[2]].map(|l| mesh.nodes[element.nodes[l]]);
        let centre = v3::scale(
            v3::add(v3::add(corners[0], corners[1]), corners[2]),
            1.0 / 3.0,
        );
        let normal = v3::unit(v3::cross(
            v3::sub(corners[1], corners[0]),
            v3::sub(corners[2], corners[0]),
        ))
        .unwrap_or([0.0; 3]);
        face.face = buckets
            .nearest(&original, centre, normal, REACH * h)
            .unwrap_or(unused);
    }
    let supports = problem
        .supports
        .iter()
        .map(|support| mitcad_fea::Support {
            kind: match &support.kind {
                mitcad_fea::SupportKind::Frictionless => mitcad_fea::SupportKind::Sliding {
                    directions: original_normals(&mesh, &original, &support.selection.faces),
                },
                kind => kind.clone(),
            },
            ..support.clone()
        })
        .collect();
    let loads = problem
        .loads
        .iter()
        .map(|load| {
            // The smoothed shape's facets lie off an area's plane by as much
            // as they may lie off their own face.
            let mut load = load.clone();
            if let mitcad_fea::LoadKind::OnPart {
                area: Some(area), ..
            } = &mut load.kind
            {
                *area = area.reaching(REACH * h);
            }
            carried(&problem.mesh, &mesh, &load)
        })
        .collect::<Result<_, _>>()?;
    let checked_problem = mitcad_fea::StaticProblem {
        mesh,
        bodies: vec![mitcad_fea::BodySetup {
            name: "the optimized shape".to_owned(),
            material: 0,
        }],
        materials: vec![problem.materials[problem.bodies[0].material].clone()],
        supports,
        loads,
        load_cases: problem.load_cases.clone(),
        contacts: Vec::new(),
    };
    let solution = mitcad_fea::solve_static(&checked_problem, solver, control).map_err(|e| {
        let why = solve_error(e, SizedBy::TopologyVoxels);
        format!("the optimized shape cannot be solved: {why}")
    })?;
    // The loads' work: Σ f · u per case.
    let density = |_: usize| checked_problem.materials[0].required_density();
    let forces: Vec<Vec<Vec3>> = checked_problem
        .loads
        .iter()
        .map(|load| mitcad_fea::loads::nodal_forces(&checked_problem.mesh, load, &density))
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    let cases: Vec<Vec<(usize, f64)>> = if checked_problem.load_cases.is_empty() {
        vec![(0..forces.len()).map(|l| (l, 1.0)).collect()]
    } else {
        checked_problem
            .load_cases
            .iter()
            .map(|c| c.loads.clone())
            .collect()
    };
    let mut compliance = 0.0;
    for (case, loads) in solution.cases.iter().zip(&cases) {
        for &(load, factor) in loads {
            for (f, u) in forces[load].iter().zip(&case.displacement) {
                compliance += factor * v3::dot(*f, *u);
            }
        }
    }
    let moved = lightest::loaded_displacements(&forces, &cases, &solution.cases);
    Ok(Checked {
        displacement: lightest::largest(&moved),
        moved,
        problem: checked_problem,
        solution,
        info: meshed.info,
        compliance,
    })
}

/// How far a facet of the smoothed shape may lie from the face it was made
/// from, in voxels.
const REACH: f64 = 1.5;

/// A load for the shape's `mesh`, whose facets of the original faces have
/// another area and another centre (a rounded rim, of which a facet counts or
/// not on each side; a pad's edge by whole facets).
///
/// A force on whole faces, and a pressure on them that pushes one way, act
/// through the centre of the original faces: spread evenly over the shape's
/// facets a pull would also bend a straight bar, by another amount in every
/// mesh. So they become the force at that point, carried onto the facets with
/// the same force and moment. A pressure that pushes several ways, as in a
/// hole, and a pressure on an area or a liquid's are changed so that their
/// force along the original one is kept; where the original pressures cancel
/// each other, the sum of the sizes of the nodes' forces. Any other load, a
/// total force or moment, stays as it is.
fn carried(
    original: &mitcad_fea::Mesh,
    mesh: &mitcad_fea::Mesh,
    load: &mitcad_fea::Load,
) -> Result<mitcad_fea::Load, String> {
    use mitcad_fea::{LoadKind, PartLoad, Target};
    let faces = match &load.kind {
        LoadKind::Force {
            target: Target::Faces(faces),
            ..
        }
        | LoadKind::Pressure { faces, .. }
        | LoadKind::OnPart {
            faces,
            load: PartLoad::Pressure { .. },
            ..
        } => faces,
        _ => return Ok(load.clone()),
    };
    if mesh.faces_tagged(faces).next().is_none() {
        return Err(format!(
            "load {}: the optimized shape has no surface left where it acts",
            load.name
        ));
    }
    // An area's or a liquid's pressure stays on its own part of the faces.
    let whole = !matches!(load.kind, LoadKind::OnPart { .. });
    if whole && let Some((force, point)) = one_way(original, load)? {
        return Ok(mitcad_fea::Load {
            kind: LoadKind::Remote {
                faces: faces.clone(),
                point,
                force,
                moment: [0.0; 3],
            },
            ..load.clone()
        });
    }
    if matches!(load.kind, LoadKind::Force { .. }) {
        return Ok(load.clone());
    }
    // The force and the sum of the sizes of the nodes' forces.
    let pushed = |mesh: &mitcad_fea::Mesh| {
        mitcad_fea::loads::nodal_forces(mesh, load, &|_| Ok(0.0))
            .map(|forces| {
                let size: f64 = forces.iter().map(|&f| v3::norm(f)).sum();
                (forces.into_iter().fold([0.0; 3], v3::add), size)
            })
            .map_err(|e| e.to_string())
    };
    let ((force, size), (carried, carried_size)) = (pushed(original)?, pushed(mesh)?);
    let kept = v3::dot(force, carried);
    let factor = if v3::norm(force) > 0.1 * size && kept > 0.0 {
        v3::dot(force, force) / kept
    } else if carried_size > 0.0 {
        size / carried_size
    } else {
        // A pressure of 0.
        1.0
    };
    let mut changed = load.clone();
    match &mut changed.kind {
        LoadKind::Pressure { pressure, .. } => *pressure *= factor,
        LoadKind::OnPart {
            load: PartLoad::Pressure { pressure, liquid },
            ..
        } => {
            *pressure *= factor;
            if let Some(liquid) = liquid {
                liquid.per_depth *= factor;
            }
        }
        _ => {}
    }
    Ok(changed)
}

/// The force of a load spread over faces of `mesh` that pushes the same way
/// everywhere, and the point it acts through; none for one that does not, or
/// that is 0.
fn one_way(
    mesh: &mitcad_fea::Mesh,
    load: &mitcad_fea::Load,
) -> Result<Option<(Vec3, Vec3)>, String> {
    let parts = mitcad_fea::loads::face_point_forces(mesh, load, f64::INFINITY)
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    let (mut force, mut point, mut sizes) = ([0.0; 3], [0.0; 3], 0.0);
    for (at, part) in parts {
        let size = v3::norm(part);
        force = v3::add(force, part);
        point = v3::add_scaled(point, at, size);
        sizes += size;
    }
    let same_way = sizes > 0.0 && v3::norm(force) >= (1.0 - 1e-9) * sizes;
    Ok(same_way.then(|| (force, v3::scale(point, 1.0 / sizes))))
}

/// The directions a frictionless support on the faces `tags` holds the
/// nodes of `mesh` along: at each node of a face the normal of the
/// original face (`original`: corners, normal, tag) at its nearest point.
/// The smoothed shape's rim is rounded: held along its own normals, tilted
/// to all sides, a symmetry plane would carry loads along itself (the
/// condition is `u · n = 0` with the plane's one normal).
fn original_normals(
    mesh: &mitcad_fea::Mesh,
    original: &[([Vec3; 3], Vec3, u32)],
    tags: &[u32],
) -> Vec<(usize, Vec3)> {
    let mut out = Vec::new();
    for &tag in tags {
        let triangles: Vec<&([Vec3; 3], Vec3, u32)> =
            original.iter().filter(|t| t.2 == tag).collect();
        let Some(first) = triangles.first() else {
            continue;
        };
        let flat = triangles.iter().all(|t| v3::dot(t.1, first.1) > 1.0 - 1e-9);
        let nodes: std::collections::BTreeSet<usize> = mesh
            .faces_tagged(&[tag])
            .flat_map(|face| mesh.face_nodes(face))
            .collect();
        for node in nodes {
            let point = mesh.nodes[node];
            let away = |t: &([Vec3; 3], Vec3, u32)| {
                let [a, b, c] = t.0;
                v3::distance(
                    point,
                    mitcad_fea::topology::grid::closest_on_triangle(point, a, b, c),
                )
            };
            let normal = if flat {
                Some(first.1)
            } else {
                triangles
                    .iter()
                    .map(|t| (away(t), t.1))
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .map(|(_, normal)| normal)
            };
            out.extend(normal.map(|normal| (node, normal)));
        }
    }
    out
}

/// The original faces' triangles in cubes of a side, for the nearest one.
struct Buckets {
    side: f64,
    cells: HashMap<[i64; 3], Vec<usize>>,
}

impl Buckets {
    fn key(&self, p: Vec3) -> [i64; 3] {
        p.map(|v| (v / self.side).floor() as i64)
    }

    fn new(triangles: &[([Vec3; 3], Vec3, u32)], side: f64) -> Self {
        let mut buckets = Self {
            side,
            cells: HashMap::new(),
        };
        for (index, (corners, _, _)) in triangles.iter().enumerate() {
            let low = [0, 1, 2].map(|d| corners[0][d].min(corners[1][d]).min(corners[2][d]));
            let high = [0, 1, 2].map(|d| corners[0][d].max(corners[1][d]).max(corners[2][d]));
            let (a, b) = (buckets.key(low), buckets.key(high));
            for i in a[0]..=b[0] {
                for j in a[1]..=b[1] {
                    for k in a[2]..=b[2] {
                        buckets.cells.entry([i, j, k]).or_default().push(index);
                    }
                }
            }
        }
        buckets
    }

    /// The tag of the triangle nearest to `point` within `reach` whose
    /// normal lies within 45° of `normal`.
    fn nearest(
        &self,
        triangles: &[([Vec3; 3], Vec3, u32)],
        point: Vec3,
        normal: Vec3,
        reach: f64,
    ) -> Option<u32> {
        let centre = self.key(point);
        let mut best: Option<(f64, u32)> = None;
        for i in centre[0] - 1..=centre[0] + 1 {
            for j in centre[1] - 1..=centre[1] + 1 {
                for k in centre[2] - 1..=centre[2] + 1 {
                    let Some(list) = self.cells.get(&[i, j, k]) else {
                        continue;
                    };
                    for &index in list {
                        let (corners, n, tag) = &triangles[index];
                        if v3::dot(*n, normal) < std::f64::consts::FRAC_1_SQRT_2 {
                            continue;
                        }
                        let closest = mitcad_fea::topology::grid::closest_on_triangle(
                            point, corners[0], corners[1], corners[2],
                        );
                        let distance = v3::distance(point, closest);
                        if distance <= reach && best.is_none_or(|(d, _)| distance < d) {
                            best = Some((distance, *tag));
                        }
                    }
                }
            }
        }
        best.map(|(_, tag)| tag)
    }
}
