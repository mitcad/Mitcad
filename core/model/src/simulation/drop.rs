// SPDX-License-Identifier: MIT
//! Drop studies (mitcad#6432): the bodies fall on a hard floor or are struck
//! by a hard ball, solved in time with their inertia. Their settings in the
//! study (`"drop"` in the file form), what the solve makes of them on the
//! meshes, and what the results say of each body's strength. The solve is
//! [`mitcad_fea::solve_impact`]; its method and limits are in the README of
//! `mitcad-fea`.
//!
//! **What moves.** Without a ball the bodies fall, from a height or at a
//! speed, along a direction or so that a picked face, edge or corner hits
//! first; gravity goes on along the fall. With a ball the bodies rest, held by
//! the study's supports or lying on the floor when a direction or what lies
//! on it is given, and the ball flies into the place picked.
//!
//! **Materials.** A body yields along its material's stress–strain curve, or
//! as the study says; without either it stays elastic, and the results tell
//! where its strength was passed. It breaks only when it yields and the
//! study or its material tells the strain it breaks at. That fast straining
//! makes most materials stronger is left out unless given.
//!
//! Heights and sizes are in mm, speeds in m/s, masses in kg, times in s.

use serde::{Deserialize, Serialize};

use mitcad_fea::contacts::closest_on_triangle;
use mitcad_fea::impact::estimate::expected_step;
use mitcad_fea::impact::{Ball, Estimate, Floor, Impact, automatic_end, solve_seconds};
use mitcad_fea::store::StoredResults;
use mitcad_fea::{BodyLaw, Control, ImpactProblem, ImpactSettings, RateLaw, SymTensor};
use mitcad_tetmesh::{LocalRegion, LocalSize};
use mitcad_vec3::{self as v3, Vec3};

use super::mesher::{AnalysisBody, face_indices};
use super::nonlinear::{PlasticBody, hardening_of};
use super::problem::{BodyInput, JoinedMeshes, join_bodies, static_problem};
use super::{BodyNames, Entities, STANDARD_GRAVITY, SimulationStudy, StudyKind, SupportSpec};
use crate::ids::BodyUid;
use crate::material::MaterialProperties;

/// The coefficient of friction of a study that gives none: on the floor and
/// between bodies without a contact of their own.
pub const DEFAULT_FRICTION: f64 = 0.3;
/// The highest speed a study takes, m/s: above it materials behave as this
/// analysis does not know.
pub const MAX_SPEED: f64 = 1000.0;
/// The density of a ball whose diameter is not given, kg/mm³: steel.
const BALL_DENSITY: f64 = 7.85e-6;
/// The elements across a ball's radius where it hits.
const ACROSS_RADIUS: f64 = 4.0;
/// How much lower than what was picked to hit first another part may be, as
/// a share of the bodies' size.
const LEVEL: f64 = 1e-3;
/// m/s in mm/s.
const SPEED_TO_SOLVER: f64 = 1000.0;
/// kg in t.
const MASS_TO_SOLVER: f64 = 1e-3;

fn is_false(value: &bool) -> bool {
    !*value
}

/// A drop study's settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudyDrop {
    /// The height fallen from, mm: the bodies', or the ball's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    /// The speed at the impact instead, m/s.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
    /// The way down to the floor in the design; none: what hits first tells,
    /// else −Z.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<[f64; 3]>,
    /// The face, edge or corner that hits the floor first instead of a
    /// direction: the bodies fall square onto a face, and with their center
    /// of mass above an edge or a corner. With a ball, what lies on the
    /// floor.
    #[serde(default, skip_serializing_if = "Entities::is_empty")]
    pub first: Entities,
    /// The coefficient of friction on the floor and between bodies without a
    /// contact of their own; none: 0.3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub friction: Option<f64>,
    /// The ball that strikes the bodies; none: they fall.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ball: Option<DropBall>,
    /// The time solved, s; none: found from the size, the speed and the
    /// materials.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<f64>,
    /// Mass scaling: elements that need a shorter time step than this, s,
    /// are made heavier; none: no mass is added.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mass_scaling: Option<f64>,
    /// The moments kept; none: 40.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frames: Option<usize>,
    /// What bodies do past their elastic limit, where it is not their
    /// material's own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<DropBody>,
}

/// A hard ball that flies into the bodies.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DropBall {
    /// kg.
    pub mass: f64,
    /// mm; none: a steel ball's of its mass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diameter: Option<f64>,
    /// The face, edge or corner it hits, in its middle.
    #[serde(default, skip_serializing_if = "Entities::is_empty")]
    pub at: Entities,
    /// The point it flies towards; with a face, the face's point nearest it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point: Option<[f64; 3]>,
    /// The way it flies; none: square into the surface.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<[f64; 3]>,
}

impl DropBall {
    /// Its radius, mm.
    pub fn radius(&self) -> f64 {
        0.5 * self
            .diameter
            .unwrap_or_else(|| (6.0 * self.mass / (std::f64::consts::PI * BALL_DENSITY)).cbrt())
    }
}

/// How much stronger a material is when it is strained fast: its yield
/// stress grows by `coefficient` times the logarithm of the strain rate over
/// `reference` (Johnson and Cook).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DropRate {
    pub coefficient: f64,
    /// The strain rate its stress–strain curve was measured at, 1/s.
    #[serde(default = "slowly")]
    pub reference: f64,
}

/// The strain rate of an ordinary tensile test, 1/s.
fn slowly() -> f64 {
    1e-3
}

/// What a body of a drop study does past its elastic limit. It names a
/// body, the same in every placement the study has it in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DropBody {
    pub body: BodyUid,
    /// It stays elastic, whatever its material gives.
    #[serde(default, skip_serializing_if = "is_false")]
    pub elastic: bool,
    /// The stress at which it yields, MPa, with a tangent modulus; none: its
    /// material's yield strength.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yield_strength: Option<f64>,
    /// The slope of its stress–strain line past yield, MPa (0: perfectly
    /// plastic).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tangent_modulus: Option<f64>,
    /// A stress–strain curve of its own: (strain, stress in MPa) from the
    /// yield point on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub curve: Vec<[f64; 2]>,
    /// The plastic strain it breaks at; none: its material's elongation at
    /// break.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub breaking_strain: Option<f64>,
    /// It does not break, whatever its material gives.
    #[serde(default, skip_serializing_if = "is_false")]
    pub never_breaks: bool,
    /// How fast straining strengthens it; none: left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate: Option<DropRate>,
}

impl DropBody {
    /// A body with its material's own law.
    pub fn new(body: BodyUid) -> Self {
        Self {
            body,
            elastic: false,
            yield_strength: None,
            tangent_modulus: None,
            curve: Vec::new(),
            breaking_strain: None,
            never_breaks: false,
            rate: None,
        }
    }

    /// The body as the solve reads it, its material's values in it: the
    /// curve and the yield strength where it gives none, and the strain at
    /// break from the elongation of a tensile test, as a true strain. One
    /// that has no law stays elastic.
    pub fn with_material(&self, material: &MaterialProperties) -> DropBody {
        let mut body = self.clone();
        if !body.elastic && body.tangent_modulus.is_none() && body.curve.is_empty() {
            body.curve.clone_from(&material.stress_strain_curve);
            body.elastic = body.curve.is_empty();
        }
        if body.elastic {
            return DropBody {
                elastic: true,
                ..DropBody::new(self.body)
            };
        }
        if body.tangent_modulus.is_some() && body.yield_strength.is_none() {
            body.yield_strength = material.yield_strength;
        }
        if body.never_breaks {
            body.breaking_strain = None;
        } else if body.breaking_strain.is_none() {
            body.breaking_strain = material
                .elongation
                .filter(|percent| percent.is_finite() && *percent > 0.0)
                .map(|percent| (percent / 100.0).ln_1p());
        }
        body
    }

    /// The solver's law of a body whose material's values are in it.
    fn solver_law(&self) -> Result<BodyLaw, String> {
        if self.elastic {
            return Ok(BodyLaw::default());
        }
        let plastic = PlasticBody {
            body: self.body,
            yield_strength: self.yield_strength,
            tangent_modulus: self.tangent_modulus,
            curve: self.curve.clone(),
        };
        Ok(BodyLaw {
            hardening: Some(hardening_of(&plastic, None)?),
            breaking: self.breaking_strain,
            rate: self.rate.map(|rate| RateLaw {
                coefficient: rate.coefficient,
                reference: rate.reference,
            }),
        })
    }

    /// The stress it starts to yield at, MPa, with its material's values in
    /// it; none for one that stays elastic.
    pub fn yields_at(&self) -> Option<f64> {
        if self.elastic {
            None
        } else if let Some(first) = self.curve.first() {
            Some(first[1])
        } else {
            self.yield_strength
        }
    }

    /// Why the values cannot be kept, if they cannot.
    fn check(&self) -> Result<(), String> {
        let positive = |value: Option<f64>| value.is_none_or(|v| v.is_finite() && v > 0.0);
        if !positive(self.yield_strength) {
            return Err("its yield strength must be positive".to_owned());
        }
        if let Some(tangent) = self.tangent_modulus
            && !(tangent.is_finite() && tangent >= 0.0)
        {
            return Err("its tangent modulus must be 0 or more".to_owned());
        }
        if self.tangent_modulus.is_some() && !self.curve.is_empty() {
            return Err("it takes a tangent modulus or a stress–strain curve, not both".to_owned());
        }
        if self.yield_strength.is_some() && self.tangent_modulus.is_none() {
            return Err(
                "a yield strength of its own goes with a tangent modulus; without one it follows a stress–strain curve"
                    .to_owned(),
            );
        }
        if !positive(self.breaking_strain) {
            return Err("the strain it breaks at must be above 0".to_owned());
        }
        if self.never_breaks && self.breaking_strain.is_some() {
            return Err("it has a strain it breaks at and is set never to break".to_owned());
        }
        if self.elastic
            && (self.tangent_modulus.is_some()
                || !self.curve.is_empty()
                || self.breaking_strain.is_some()
                || self.rate.is_some())
        {
            return Err("a body that stays elastic neither yields nor breaks".to_owned());
        }
        if let Some(rate) = self.rate
            && !(rate.coefficient.is_finite()
                && rate.coefficient >= 0.0
                && rate.reference.is_finite()
                && rate.reference > 0.0)
        {
            return Err(
                "its strengthening with speed needs a coefficient of 0 or more and a strain rate above 0"
                    .to_owned(),
            );
        }
        Ok(())
    }
}

/// How a body behaves in a drop study, for its settings and its results.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DropLaw {
    pub body: BodyUid,
    /// `"elastic"`, `"bilinear"` or `"curve"`.
    pub law: &'static str,
    /// Whether its curve or its yield strength is its material's.
    pub from_material: bool,
    /// The plastic strain it breaks at; none: it does not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub breaking_strain: Option<f64>,
    /// Whether that is its material's elongation at break.
    pub breaking_from_material: bool,
    /// Whether fast straining strengthens it.
    pub rate: bool,
    /// Why the law cannot be used; none when it can.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

impl StudyDrop {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// What the study says of a body, or its material's own law.
    pub fn body(&self, body: BodyUid) -> DropBody {
        self.bodies
            .iter()
            .find(|b| b.body == body)
            .cloned()
            .unwrap_or_else(|| DropBody::new(body))
    }

    /// The speed at the impact, m/s; none: neither a height nor a speed.
    pub fn impact_speed(&self) -> Option<f64> {
        self.speed.or_else(|| {
            self.height
                .map(|h| (2.0 * STANDARD_GRAVITY * h).sqrt() / SPEED_TO_SOLVER)
        })
    }

    /// Whether there is a floor: always under a fall, under a struck body
    /// when the way down is given.
    pub fn has_floor(&self) -> bool {
        self.ball.is_none() || self.direction.is_some() || !self.first.is_empty()
    }

    /// Why the settings cannot be kept, if they cannot.
    pub fn check(&self, study: &SimulationStudy, names: &BodyNames<'_>) -> Result<(), String> {
        let name = &study.name;
        let refuse = |why: &str| Err(format!("{name}: {why}"));
        let positive = |value: Option<f64>| value.is_none_or(|v| v.is_finite() && v > 0.0);
        if self.height.is_some() && self.speed.is_some() {
            return refuse("give the height or the speed of the impact, not both");
        }
        if !positive(self.height) {
            return refuse("the height must be above 0");
        }
        if !positive(self.speed) {
            return refuse("the speed must be above 0");
        }
        if self.impact_speed().is_some_and(|speed| speed > MAX_SPEED) {
            return refuse("the impact is faster than 1000 m/s");
        }
        if self.direction.is_some() && !self.first.is_empty() {
            return refuse("give the way down or what hits first, not both");
        }
        if self.direction.is_some_and(|d| !points(d)) {
            return refuse("the way down needs a direction");
        }
        if count(&self.first) > 1 {
            return refuse("one face, edge or corner hits the floor first; pick only one");
        }
        if self.friction.is_some_and(|f| !(f.is_finite() && f >= 0.0)) {
            return refuse("the coefficient of friction must not be negative");
        }
        if !positive(self.time) {
            return refuse("the time to solve must be above 0");
        }
        if !positive(self.mass_scaling) {
            return refuse("the time step of mass scaling must be above 0");
        }
        if self
            .frames
            .is_some_and(|n| !(1..=mitcad_fea::impact::MAX_FRAMES).contains(&n))
        {
            return Err(format!(
                "{name}: a drop test keeps 1 to {} moments",
                mitcad_fea::impact::MAX_FRAMES
            ));
        }
        if let Some(ball) = &self.ball {
            if !(ball.mass.is_finite() && ball.mass > 0.0) {
                return refuse("the ball's mass must be above 0");
            }
            if !positive(ball.diameter) {
                return refuse("the ball's diameter must be above 0");
            }
            if count(&ball.at) > 1 {
                return refuse("the ball hits one face, edge or corner; pick only one");
            }
            if ball.point.is_some_and(|p| !p.iter().all(|v| v.is_finite())) {
                return refuse("the point the ball hits is not finite");
            }
            if ball.direction.is_some_and(|d| !points(d)) {
                return refuse("the way the ball flies needs a direction");
            }
        }
        for (i, body) in self.bodies.iter().enumerate() {
            let id = body.body;
            if self.bodies[..i].iter().any(|b| b.body == id) {
                return Err(format!("{name}: body {} has two laws", names.body(id)));
            }
            if !study.bodies.iter().any(|b| b.body == id) {
                return Err(format!(
                    "{name}: body {} has a law but is not in the study",
                    names.body(id)
                ));
            }
            body.check()
                .map_err(|why| format!("{name}: body {}: {why}", names.body(id)))?;
        }
        Ok(())
    }
}

/// Whether a vector points anywhere.
fn points(v: [f64; 3]) -> bool {
    v.iter().all(|x| x.is_finite()) && v3::unit(v).is_some()
}

/// How many faces, edges and corners are picked.
fn count(at: &Entities) -> usize {
    at.faces.len() + at.edges.len() + at.vertices.len()
}

/// A body's law with its material's values.
pub fn law_of(drop: &StudyDrop, body: BodyUid, material: &MaterialProperties) -> DropLaw {
    let own = drop.body(body);
    let whole = own.with_material(material);
    let law = if whole.elastic {
        "elastic"
    } else if whole.tangent_modulus.is_some() {
        "bilinear"
    } else {
        "curve"
    };
    let ends_unused =
        whole.elastic && !own.elastic && (own.breaking_strain.is_some() || own.rate.is_some());
    let problem = whole
        .solver_law()
        .and_then(|law| match (law.hardening, material.youngs_modulus) {
            (Some(hardening), Some(youngs)) => hardening
                .yield_curve(youngs, "the material")
                .map(|_| ())
                .map_err(|e| e.to_string()),
            _ => Ok(()),
        })
        .err()
        .or_else(|| {
            ends_unused.then(|| {
                "it must yield before it breaks or grows stronger with speed: give it a tangent modulus or a stress–strain curve".to_owned()
            })
        });
    DropLaw {
        body,
        law,
        from_material: match law {
            "bilinear" => own.yield_strength.is_none(),
            "curve" => own.curve.is_empty(),
            _ => false,
        },
        breaking_strain: whole.breaking_strain,
        breaking_from_material: whole.breaking_strain.is_some() && own.breaking_strain.is_none(),
        rate: whole.rate.is_some(),
        problem,
    }
}

/// The study with each body's law from its material in it, as its key and
/// its solve read it; `material` gives a body's.
pub fn with_laws<'a>(
    study: &SimulationStudy,
    material: impl Fn(&super::StudyBody) -> &'a MaterialProperties,
) -> SimulationStudy {
    let mut resolved = study.clone();
    resolved.drop.bodies.clear();
    for body in &study.bodies {
        if !resolved.drop.bodies.iter().any(|b| b.body == body.body) {
            let law = study.drop.body(body.body).with_material(material(body));
            resolved.drop.bodies.push(law);
        }
    }
    resolved
}

/// What keeps a drop study from being solved besides its bodies, their
/// materials and what it names, in words.
pub fn problems(study: &SimulationStudy) -> Vec<String> {
    let mut problems = Vec::new();
    if study.kind != StudyKind::Drop {
        return problems;
    }
    let drop = &study.drop;
    if drop.impact_speed().is_none() {
        problems.push(
            if drop.ball.is_some() {
                "the ball has no speed: give it one, or the height it falls from"
            } else {
                "give the height the bodies fall from, or their speed"
            }
            .to_owned(),
        );
    }
    if let Some(ball) = &drop.ball
        && ball.at.is_empty()
        && ball.point.is_none()
    {
        problems.push("pick the place the ball hits".to_owned());
    }
    for support in &study.supports {
        let name = &support.name;
        if drop.ball.is_none() {
            problems.push(format!(
                "support {name}: a body that is held does not fall; delete the support, or strike the bodies with a ball"
            ));
            continue;
        }
        match &support.kind {
            SupportSpec::Elastic { .. } => problems.push(format!(
                "support {name}: a drop test takes no support that gives; hold the faces instead"
            )),
            SupportSpec::Displacement { x, y, z, .. }
                if [x, y, z].iter().any(|v| v.is_some_and(|v| v != 0.0)) =>
            {
                problems.push(format!(
                    "support {name}: a drop test takes no support that moves the bodies; set its displacements to 0"
                ));
            }
            _ => {}
        }
    }
    problems
}

/// What the study's check says besides its problems, in words. `names` are
/// the bodies' names and `laws` their laws, in the same order.
pub fn notes(study: &SimulationStudy, names: &[String], laws: &[DropLaw]) -> Vec<String> {
    if study.kind != StudyKind::Drop {
        return Vec::new();
    }
    let mut notes = Vec::new();
    if !study.loads.is_empty() {
        notes.push("a drop test does not use the study's loads".to_owned());
    }
    let with = |wanted: &dyn Fn(&DropLaw) -> bool| {
        let list: Vec<&str> = names
            .iter()
            .zip(laws)
            .filter(|(_, law)| wanted(law))
            .map(|(name, _)| name.as_str())
            .collect();
        (!list.is_empty()).then(|| list.join(", "))
    };
    let set_elastic = |law: &DropLaw| study.drop.body(law.body).elastic;
    if let Some(list) = with(&|law| law.law == "elastic" && !set_elastic(law)) {
        notes.push(format!(
            "calculated as elastic, however high the stress: {list}. The material gives no stress–strain curve; the results show where its strength was passed"
        ));
    }
    if let Some(list) = with(&|law| law.law != "elastic" && law.breaking_strain.is_none()) {
        notes.push(format!(
            "calculated without breaking: {list}. No strain at break is given"
        ));
    }
    if let Some(list) = with(&|law| law.breaking_from_material) {
        notes.push(format!(
            "breaks at its material's elongation at break: {list}"
        ));
    }
    if let Some(list) = with(&|law| law.law != "elastic" && !law.rate) {
        notes.push(format!(
            "the speed of straining, which makes most materials stronger, is left out: {list}"
        ));
    }
    if study.drop.mass_scaling.is_some() {
        notes.push("mass is added to the smallest elements; the results tell how much".to_owned());
    }
    notes
}

/// The area vector of a triangle, twice its area long.
fn area_vector([a, b, c]: &[Vec3; 3]) -> Vec3 {
    v3::cross(v3::sub(*b, *a), v3::sub(*c, *a))
}

/// The middle of triangles by their areas.
fn middle_of(triangles: &[[Vec3; 3]]) -> Option<Vec3> {
    let (mut sum, mut whole) = ([0.0; 3], 0.0);
    for t in triangles {
        let area = v3::norm(area_vector(t));
        for p in t {
            sum = v3::add_scaled(sum, *p, area / 3.0);
        }
        whole += area;
    }
    (whole > 0.0).then(|| v3::scale(sum, 1.0 / whole))
}

/// The point of the triangles nearest `target` and the way out of the body
/// there: the mean of the normals of those that meet at it.
fn nearest_on(triangles: &[[Vec3; 3]], target: Vec3) -> Option<(Vec3, Vec3)> {
    let points: Vec<Vec3> = triangles
        .iter()
        .map(|t| closest_on_triangle(target, t))
        .collect();
    let (at, distance) = points
        .iter()
        .map(|p| (*p, v3::distance(*p, target)))
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    let near = 1e-6 * (1.0 + v3::norm(target)).max(distance);
    let mut out = [0.0; 3];
    for (t, p) in triangles.iter().zip(&points) {
        if v3::distance(*p, at) <= near {
            out = v3::add(out, v3::unit(area_vector(t)).unwrap_or_default());
        }
    }
    Some((at, v3::unit(out)?))
}

/// The corners of the boundary triangles the test takes by their tag.
fn boundary(joined: &JoinedMeshes, wanted: impl Fn(u32) -> bool) -> Vec<[Vec3; 3]> {
    let mesh = &joined.mesh;
    mesh.faces
        .iter()
        .filter(|f| wanted(f.face))
        .map(|f| {
            let nodes = mesh.face_nodes(f);
            [nodes[0], nodes[1], nodes[2]].map(|n| mesh.nodes[n])
        })
        .collect()
}

/// The bodies' center of mass.
fn center_of_mass(joined: &JoinedMeshes) -> Vec3 {
    let mesh = &joined.mesh;
    let (mut sum, mut whole) = ([0.0; 3], 0.0);
    for element in &mesh.elements {
        let density = joined
            .bodies
            .get(element.body)
            .and_then(|b| joined.materials.get(b.material))
            .and_then(|m| m.density)
            .unwrap_or(1.0);
        let [a, b, c, d] = [0, 1, 2, 3].map(|k| mesh.nodes[element.nodes[k]]);
        let volume = v3::dot(v3::sub(b, a), v3::cross(v3::sub(c, a), v3::sub(d, a)));
        let mass = density * volume.abs();
        for p in [a, b, c, d] {
            sum = v3::add_scaled(sum, p, 0.25 * mass);
        }
        whole += mass;
    }
    if whole > 0.0 {
        v3::scale(sum, 1.0 / whole)
    } else {
        sum
    }
}

/// The picked nodes of an edge: its middle and, for one with two ends, the
/// line between them.
fn edge_line(joined: &JoinedMeshes, tags: &[u32]) -> Option<(Vec3, Option<Vec3>)> {
    let mesh = &joined.mesh;
    let (mut sum, mut whole) = ([0.0; 3], 0.0);
    let mut ends: std::collections::BTreeMap<usize, usize> = std::collections::BTreeMap::new();
    for segment in mesh.edges.iter().filter(|e| tags.contains(&e.edge)) {
        let [a, middle, b] = segment.nodes;
        let length = v3::distance(mesh.nodes[a], mesh.nodes[b]);
        sum = v3::add_scaled(sum, mesh.nodes[middle], length);
        whole += length;
        for end in [a, b] {
            *ends.entry(end).or_default() += 1;
        }
    }
    let mut single = ends
        .iter()
        .filter(|(_, count)| **count == 1)
        .map(|(n, _)| mesh.nodes[*n]);
    let line = match (single.next(), single.next()) {
        (Some(a), Some(b)) => Some(v3::sub(b, a)),
        _ => None,
    };
    (whole > 0.0).then(|| (v3::scale(sum, 1.0 / whole), line))
}

/// The way down to the floor.
fn way_down(study: &SimulationStudy, joined: &JoinedMeshes) -> Result<Vec3, String> {
    let drop = &study.drop;
    if let Some(direction) = drop.direction {
        return v3::unit(direction).ok_or_else(|| "the way down has no direction".to_owned());
    }
    if drop.first.is_empty() {
        return Ok([0.0, 0.0, -1.0]);
    }
    let picked = joined.selection("what hits first", &drop.first)?;
    let instead = "give the way down as a direction instead";
    let (down, nodes) = if !picked.faces.is_empty() {
        let triangles = boundary(joined, |tag| picked.faces.contains(&tag));
        let (mut out, mut whole) = ([0.0; 3], 0.0);
        for t in &triangles {
            let area = area_vector(t);
            out = v3::add(out, area);
            whole += v3::norm(area);
        }
        if v3::norm(out) < 0.5 * whole {
            return Err(format!(
                "the face that hits first goes around the body: pick an edge or a corner, or {instead}"
            ));
        }
        (v3::unit(out), triangles.into_iter().flatten().collect())
    } else if !picked.edges.is_empty() {
        let (middle, line) = edge_line(joined, &picked.edges)
            .ok_or("the edge that hits first is not in the mesh")?;
        let line = line.and_then(v3::unit).ok_or_else(|| {
            format!("the edge that hits first is closed: pick a corner or a face, or {instead}")
        })?;
        let arm = v3::sub(middle, center_of_mass(joined));
        let across = v3::add_scaled(arm, line, -v3::dot(arm, line));
        let nodes = joined
            .mesh
            .edges
            .iter()
            .filter(|e| picked.edges.contains(&e.edge))
            .flat_map(|e| e.nodes.map(|n| joined.mesh.nodes[n]))
            .collect::<Vec<Vec3>>();
        (v3::unit(across), nodes)
    } else {
        let corner = joined
            .mesh
            .vertices
            .iter()
            .find(|v| picked.vertices.contains(&v.vertex))
            .map(|v| joined.mesh.nodes[v.node])
            .ok_or("the corner that hits first is not in the mesh")?;
        let arm = v3::sub(corner, center_of_mass(joined));
        (v3::unit(arm), vec![corner])
    };
    let down =
        down.ok_or_else(|| format!("what hits first is at the bodies' center of mass: {instead}"))?;
    let lowest = |points: &[Vec3]| {
        points
            .iter()
            .map(|p| v3::dot(*p, down))
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let all = &joined.mesh.nodes;
    let highest = all
        .iter()
        .map(|p| v3::dot(*p, down))
        .fold(f64::INFINITY, f64::min);
    let reach = lowest(all);
    if reach - lowest(&nodes) > LEVEL * (reach - highest) {
        return Err(format!(
            "what was picked cannot hit first: another part of the bodies is lower when it points down; {instead}"
        ));
    }
    Ok(down)
}

/// The solver's ball, `speed` in m/s.
fn solver_ball(ball: &DropBall, speed: f64, joined: &JoinedMeshes) -> Result<Ball, String> {
    let gone = || "the place the ball hits is not in the mesh".to_owned();
    let picked = joined.selection("the ball", &ball.at)?;
    let mesh = &joined.mesh;
    let (triangles, target) = if !picked.faces.is_empty() {
        let triangles = boundary(joined, |tag| picked.faces.contains(&tag));
        let target = ball.point.or_else(|| middle_of(&triangles));
        (triangles, target)
    } else {
        let target = if !picked.edges.is_empty() {
            edge_line(joined, &picked.edges).map(|(middle, _)| middle)
        } else if !picked.vertices.is_empty() {
            mesh.vertices
                .iter()
                .find(|v| picked.vertices.contains(&v.vertex))
                .map(|v| mesh.nodes[v.node])
        } else {
            ball.point
        };
        (boundary(joined, |_| true), target)
    };
    let target = target.ok_or_else(gone)?;
    let (at, along) = match ball.direction {
        // A point typed is flown at as it is.
        Some(direction) if ball.at.is_empty() => (target, v3::unit(direction)),
        Some(direction) => (
            nearest_on(&triangles, target).ok_or_else(gone)?.0,
            v3::unit(direction),
        ),
        None => {
            let (at, out) = nearest_on(&triangles, target).ok_or_else(gone)?;
            (at, Some(v3::scale(out, -1.0)))
        }
    };
    let along = along.ok_or("the ball has no direction to fly in")?;
    Ok(Ball {
        mass: ball.mass * MASS_TO_SOLVER,
        radius: ball.radius(),
        at,
        velocity: v3::scale(along, speed * SPEED_TO_SOLVER),
    })
}

/// The solver's problem of a drop study whose laws are resolved
/// ([`with_laws`]).
pub fn drop_problem(
    study: &SimulationStudy,
    joined: JoinedMeshes,
) -> Result<ImpactProblem, String> {
    if study.kind != StudyKind::Drop {
        return Err(format!("{} is not a drop test", study.name));
    }
    let drop = &study.drop;
    let speed = drop
        .impact_speed()
        .ok_or("the study has neither a height nor a speed")?;
    let friction = drop.friction.unwrap_or(DEFAULT_FRICTION);
    let down = if drop.has_floor() {
        Some(way_down(study, &joined)?)
    } else {
        None
    };
    let ball = drop
        .ball
        .as_ref()
        .map(|ball| solver_ball(ball, speed, &joined))
        .transpose()?;
    // The supports and contacts as every study's; its loads are not used.
    let mut held = study.clone();
    held.loads.clear();
    held.load_cases.clear();
    let problem = static_problem(&held, joined)?;
    let velocities = match (down, &ball) {
        (Some(down), None) => {
            vec![v3::scale(down, speed * SPEED_TO_SOLVER); problem.bodies.len()]
        }
        _ => Vec::new(),
    };
    let laws = study
        .bodies
        .iter()
        .zip(&problem.bodies)
        .map(|(body, setup)| {
            drop.bodies
                .iter()
                .find(|law| law.body == body.body)
                .map_or_else(|| Ok(BodyLaw::default()), DropBody::solver_law)
                .map_err(|why| format!("body {}: {why}", setup.name))
        })
        .collect::<Result<Vec<BodyLaw>, String>>()?;
    Ok(ImpactProblem {
        mesh: problem.mesh,
        bodies: problem.bodies,
        materials: problem.materials,
        laws,
        velocities,
        supports: problem.supports,
        contacts: problem.contacts,
        gravity: down.map_or([0.0; 3], |down| v3::scale(down, STANDARD_GRAVITY)),
        floor: down.map(|down| Floor {
            normal: v3::scale(down, -1.0),
            friction,
        }),
        ball,
        settings: ImpactSettings {
            end: drop.time,
            mass_scaling: drop.mass_scaling,
            frames: drop.frames.unwrap_or(mitcad_fea::impact::FRAMES),
            friction,
            ..ImpactSettings::default()
        },
    })
}

/// Solves a drop study whose bodies are meshed: the results under `key`.
pub fn solve_drop(
    study: &SimulationStudy,
    key: String,
    bodies: Vec<BodyInput>,
    mesh_info: String,
    control: &Control,
) -> Result<StoredResults, String> {
    let names = bodies.iter().map(|body| body.name.clone()).collect();
    let problem = drop_problem(study, join_bodies(bodies)?)?;
    let solved = mitcad_fea::solve_impact(&problem, control).map_err(|e| e.to_string())?;
    Ok(StoredResults {
        key,
        mesh: solved.mesh,
        bodies: names,
        mesh_info,
        solution: solved.solution,
        eigen: None,
        thermal: None,
        nonlinear: None,
        contact: None,
        structural: None,
        topology: None,
        printed: None,
        vibration: None,
        impact: Some(solved.impact),
    })
}

/// Makes a body's mesh finer where the ball of a drop study hits it: four
/// elements across the ball's radius there, unless the study's smallest
/// element is larger.
pub fn finer_where_hit(study: &SimulationStudy, body: &mut AnalysisBody) {
    if study.kind != StudyKind::Drop {
        return;
    }
    let Some(ball) = &study.drop.ball else {
        return;
    };
    let radius = ball.radius();
    let Some(at) = hit_place(ball, body).filter(|_| radius.is_finite() && radius > 0.0) else {
        return;
    };
    let size = (radius / ACROSS_RADIUS).max(body.sizes.min_size.unwrap_or(0.0));
    body.sizes.local.push(LocalSize {
        region: LocalRegion::Box {
            low: at.map(|x| x - 0.5 * radius),
            high: at.map(|x| x + 0.5 * radius),
        },
        size,
    });
}

/// Where a ball hits this body; none when it hits another.
fn hit_place(ball: &DropBall, body: &AnalysisBody) -> Option<Vec3> {
    let surface = &body.surface.triangulation;
    let all = 0..surface.triangles.len();
    if let Some(face) = ball.at.faces.first() {
        let picked = face_indices(&body.faces, face);
        let triangles: Vec<[Vec3; 3]> = all
            .filter(|t| picked.contains(&surface.faces[*t]))
            .map(|t| surface.corners(t))
            .collect();
        let target = ball.point.or_else(|| middle_of(&triangles))?;
        return nearest_on(&triangles, target).map(|(at, _)| at);
    }
    if let Some(edge) = ball.at.edges.first() {
        let text = edge.to_string();
        return body
            .edges
            .iter()
            .find(|(name, _)| name.to_string() == text)
            .and_then(|(_, middle)| *middle);
    }
    if let Some(vertex) = ball.at.vertices.first() {
        // The point that every one of its faces has.
        let mut shared: Option<std::collections::BTreeSet<u32>> = None;
        for face in vertex.faces() {
            let picked = face_indices(&body.faces, face);
            let own: std::collections::BTreeSet<u32> = all
                .clone()
                .filter(|t| picked.contains(&surface.faces[*t]))
                .flat_map(|t| surface.triangles[t])
                .collect();
            shared = Some(match shared {
                Some(before) => before.intersection(&own).copied().collect(),
                None => own,
            });
        }
        let point = shared?.into_iter().next()?;
        return Some(surface.points[point as usize]);
    }
    let point = ball.point?;
    let triangles: Vec<[Vec3; 3]> = all.map(|t| surface.corners(t)).collect();
    let (at, _) = nearest_on(&triangles, point)?;
    (v3::distance(at, point) <= ball.radius()).then_some(at)
}

/// A body's outline for the time a solve will take, before it is meshed.
#[derive(Debug, Clone, PartialEq)]
pub struct Outline {
    pub volume: f64,
    pub area: f64,
    pub low: Vec3,
    pub high: Vec3,
    /// Its elements, about, and the smallest size something asks for, none
    /// when nothing makes the mesh finer.
    pub elements: f64,
    pub smallest: Option<f64>,
    pub material: mitcad_fea::Material,
}

impl Outline {
    /// The outline of a body with `elements` elements, the smallest of the
    /// size `smallest`.
    pub fn of(
        body: &AnalysisBody,
        elements: f64,
        smallest: Option<f64>,
        material: mitcad_fea::Material,
    ) -> Self {
        let surface = &body.surface.triangulation;
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in &surface.points {
            low = [0, 1, 2].map(|k| low[k].min(p[k]));
            high = [0, 1, 2].map(|k| high[k].max(p[k]));
        }
        Self {
            // What the triangles enclose when the kernel has not measured it.
            volume: body
                .surface
                .volume
                .unwrap_or_else(|| surface.enclosed_volume()),
            area: (0..surface.triangles.len())
                .map(|t| 0.5 * v3::norm(area_vector(&surface.corners(t))))
                .sum(),
            low,
            high,
            elements,
            smallest,
            material,
        }
    }
}

/// What solving a drop study will be, before its bodies are meshed; none
/// while a speed or a material's value is missing.
pub fn estimate(study: &SimulationStudy, bodies: &[Outline]) -> Option<Estimate> {
    let drop = &study.drop;
    let speed = drop.impact_speed()? * SPEED_TO_SOLVER;
    let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    let (mut volume, mut area, mut mass, mut elements) = (0.0, 0.0, 0.0, 0.0);
    let mut step = f64::INFINITY;
    for body in bodies {
        low = [0, 1, 2].map(|k| low[k].min(body.low[k]));
        high = [0, 1, 2].map(|k| high[k].max(body.high[k]));
        volume += body.volume;
        area += body.area;
        mass += body.volume * body.material.density?;
        elements += body.elements;
        step = step.min(expected_step(
            body.volume,
            body.elements,
            body.smallest,
            &body.material,
        )?);
    }
    if let Some(target) = drop.mass_scaling {
        step = step.max(target);
    }
    let impact = Impact {
        mass: drop.ball.as_ref().map_or(mass, |b| b.mass * MASS_TO_SOLVER),
        speed,
        ball: drop.ball.as_ref().map(DropBall::radius),
        volume,
        area,
        diagonal: v3::distance(low, high),
    };
    let end = drop
        .time
        .or_else(|| automatic_end(&impact, bodies.iter().map(|b| &b.material)))?;
    let steps = (end / step).ceil();
    let pieces = 8.0 * elements;
    (steps.is_finite() && pieces > 0.0).then(|| Estimate {
        end,
        automatic: drop.time.is_none(),
        step,
        steps,
        elements: pieces,
        seconds: solve_seconds(pieces, steps),
    })
}

/// The bytes a drop study's solve needs, about: the elements as they move
/// and the moments it keeps.
pub fn memory(study: &SimulationStudy, elements: f64, nodes: f64) -> f64 {
    let frames = study.drop.frames.unwrap_or(mitcad_fea::impact::FRAMES) as f64 + 1.0;
    8.0 * elements * 200.0 + nodes * (400.0 + 40.0 * frames)
}

/// A body's highest stress over the whole time: where, how high and when.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HighestStress {
    pub node: usize,
    pub at: Vec3,
    /// Von Mises, MPa.
    pub value: f64,
    /// s.
    pub time: f64,
}

/// The highest stress of each body in the results' order; none for a body
/// without elements or results that are no drop study's.
pub fn highest_stresses(results: &StoredResults) -> Vec<Option<HighestStress>> {
    let mut highest = vec![None::<HighestStress>; results.bodies.len()];
    let (Some(impact), Some(case)) = (&results.impact, results.solution.cases.first()) else {
        return highest;
    };
    for (element, stresses) in results.mesh.elements.iter().zip(&case.stress) {
        let Some(best) = highest.get_mut(element.body) else {
            continue;
        };
        for (node, stress) in element.nodes.iter().zip(stresses) {
            let value = SymTensor::von_mises(stress);
            if best.is_none_or(|b| value > b.value) {
                *best = Some(HighestStress {
                    node: *node,
                    at: results.mesh.nodes[*node],
                    value,
                    time: impact
                        .highest_times
                        .get(*node)
                        .copied()
                        .map_or(0.0, f64::from),
                });
            }
        }
    }
    highest
}

/// What the results of a drop study warn of, in words. `strengths` are the
/// bodies' yield and tensile strengths, MPa, in the results' order.
pub fn warnings(results: &StoredResults, strengths: &[[Option<f64>; 2]]) -> Vec<String> {
    let Some(impact) = &results.impact else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let highest = highest_stresses(results);
    for (index, name) in results.bodies.iter().enumerate() {
        let (Some(body), Some(peak)) = (
            impact.bodies.get(index),
            highest.get(index).copied().flatten(),
        ) else {
            continue;
        };
        let [yields, tensile] = strengths.get(index).copied().unwrap_or_default();
        if body.broken > 0 {
            out.push(format!("{name} breaks."));
        } else if tensile.is_some_and(|limit| peak.value > limit) {
            out.push(format!(
                "The stress in {name} passes its material's tensile strength. It may break there."
            ));
        } else if body.plastic > 0.0 {
            out.push(format!("{name} yields and does not take its shape back."));
        } else if !body.yields && yields.is_some_and(|limit| peak.value > limit) {
            out.push(format!(
                "The stress in {name} passes its material's yield strength, but the body was calculated as elastic. The true stress is lower, and the body does not take its shape back."
            ));
        }
    }
    if impact.touched.is_none() {
        out.push("Nothing touched the bodies in the time solved.".to_owned());
    } else if impact.touching {
        out.push(
            "The bodies were still touched when the time ended. Solve a longer time to see the whole impact."
                .to_owned(),
        );
    }
    let missing = impact.energy_error();
    if missing > ENERGY_LIMIT {
        out.push(format!(
            "The energies do not add up: {:.0} % is missing. Do not trust the results, and make the elements smaller.",
            100.0 * missing
        ));
    }
    if impact.added_mass > 0.0 {
        out.push(format!(
            "Mass scaling added {:.1} % to the bodies' mass.",
            100.0 * impact.added_mass / impact.mass
        ));
    }
    out
}

/// The share of the energy that may be missing before the results say so.
pub const ENERGY_LIMIT: f64 = 0.05;
