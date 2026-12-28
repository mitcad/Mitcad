// SPDX-License-Identifier: MIT
//! What a study's stresses are measured against: the strengths of each body
//! of the results, found by the body it is and not by its place in the
//! study's list, and the lowest factors over them. Beams and shells count
//! with their members' combined stress and their faces' von Mises stress.

use std::collections::BTreeMap;

use mitcad_fea::store::StoredResults;
use mitcad_fea::{EigenSummary, NonlinearResults, StructuralResults};
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model::simulation::bolts::BoltSpec;
use mitcad_model::simulation::nonlinear::hardening_of;
use mitcad_model::simulation::study_bodies::StudyBodies;
use mitcad_model::simulation::{StudyBody, StudyKind, StudyProbe};
use serde_json::{Value, json};

use super::ApiError;
use super::simulation_report::number;
use super::simulation_rubber::{self, Motion};

/// A body's strengths, MPa; none: its material does not give it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct BodyStrength {
    pub yields: Option<f64>,
    pub tensile: Option<f64>,
    /// The equivalent plastic strain it breaks at: the elongation at break
    /// as a true strain.
    pub breaks_at: Option<f64>,
    /// The equivalent plastic strain its stress–strain curve ends at.
    pub curve_end: Option<f64>,
    /// The highest temperature its material is meant for, °C.
    pub hottest: Option<f64>,
    /// Whether it is of rubber, and the largest stretch its material's data
    /// holds for (mitcad#6434).
    pub rubber: bool,
    pub holds_to: Option<f64>,
    /// Whether a nonlinear study follows it as linear elastic.
    pub elastic: bool,
}

/// The strengths of a study's bodies (their materials').
#[derive(Debug, Clone, Default)]
pub(super) struct Strengths {
    bodies: Vec<(StudyBody, BodyStrength)>,
    /// The study's probes, whose temperatures over time are listed
    /// (mitcad#6152).
    pub probes: Vec<StudyProbe>,
    /// What the study's numbers assume of its materials, in words.
    pub material_notes: Vec<String>,
    /// What its supports, bolts and thermal conditions leave out of them.
    pub method_notes: Vec<String>,
    /// The bolt connectors' materials by the bolts' names.
    pub bolt_materials: BTreeMap<String, String>,
    /// The one temperature the study gives every body, °C.
    uniform: Option<f64>,
    /// The supports that move their faces, and the key of the results they
    /// are of (mitcad#6434).
    motions: Vec<Motion>,
    key: Option<String>,
    /// The bodies' density, g/cm³, when it is one.
    density: Option<f64>,
}

/// The strengths in the results' order.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Placed {
    /// By the mesh's body numbers.
    pub solids: Vec<BodyStrength>,
    /// By the results' members and shells.
    pub members: Vec<BodyStrength>,
    pub shells: Vec<BodyStrength>,
    /// The one temperature the study gives every body, °C.
    pub uniform: Option<f64>,
    /// An optimised shape's density, g/cm³: its bodies', when it is one.
    pub density: Option<f64>,
}

impl Strengths {
    pub fn of<K: Kernel>(doc: &Document<K>, study: &str) -> Result<Self, ApiError> {
        let study = doc.simulation_study(study)?;
        let laws = doc.simulation_study_with_laws(study);
        let bodies = study
            .bodies
            .iter()
            .map(|body| {
                let properties = &doc.simulation_material(study, body).properties;
                let mut strength = BodyStrength {
                    yields: properties.yield_strength,
                    tensile: properties.tensile_strength,
                    breaks_at: properties.elongation.map(|a| (a / 100.0).ln_1p()),
                    curve_end: None,
                    hottest: properties.max_service_temperature,
                    rubber: properties.rubber.is_some(),
                    elastic: study.kind == StudyKind::Nonlinear
                        && properties.rubber.is_none()
                        && laws.nonlinear.plastic_of(body.body).is_none(),
                    holds_to: doc
                        .simulation_rubber(study, body)
                        .and_then(Result::ok)
                        .and_then(|rubber| rubber.holds_to),
                };
                // A plastic body yields where the study's law begins: the
                // study's own yield strength or its curve's first point,
                // which need not be the material's.
                if study.kind == StudyKind::Nonlinear
                    && let Some(plastic) = laws.nonlinear.plastic_of(body.body)
                    && let Some(youngs) = properties.youngs_modulus
                    && let Ok(law) = hardening_of(plastic, properties.yield_strength)
                    && let Ok(curve) = law.yield_curve(youngs, "")
                {
                    strength.yields = Some(curve.initial());
                    strength.curve_end = curve.end();
                }
                // So does a drop study's (mitcad#6432).
                if study.kind == StudyKind::Drop
                    && let Some(limit) = laws.drop.body(body.body).yields_at()
                {
                    strength.yields = Some(limit);
                }
                (body.clone(), strength)
            })
            .collect();
        let motions = if study.kind == StudyKind::Nonlinear {
            simulation_rubber::motions(&laws)
        } else {
            Vec::new()
        };
        Ok(Self {
            bodies,
            probes: study.probes.clone(),
            material_notes: doc.simulation_material_notes(study),
            method_notes: doc.simulation_method_notes(study),
            bolt_materials: study
                .bolts
                .iter()
                .filter_map(|bolt| match &bolt.kind {
                    BoltSpec::Connector { material, .. } => {
                        let of = match material {
                            None => "Steel".to_owned(),
                            Some(id) => doc.material(id)?.name.clone(),
                        };
                        Some((bolt.name.clone(), of))
                    }
                    BoltSpec::Body { .. } => None,
                })
                .collect(),
            uniform: study.temperatures.as_ref().and_then(|t| t.uniform),
            key: if motions.is_empty() {
                None
            } else {
                Some(doc.simulation_key(&study.name)?)
            },
            motions,
            density: one_density(
                study
                    .bodies
                    .iter()
                    .map(|body| doc.simulation_material(study, body).density),
            ),
        })
    }

    /// The supports that move their faces, as they did in `results`; none
    /// when the study has changed since.
    pub fn motions_of(&self, results: &StoredResults) -> Option<&[Motion]> {
        (self.key.as_ref() == Some(&results.key)).then_some(self.motions.as_slice())
    }

    /// The bodies' density, g/cm³, when it is one.
    pub fn density(&self) -> Option<f64> {
        self.density
    }

    /// The lowest yield strength of the bodies; none when one gives none.
    pub fn lowest_yield(&self) -> Option<f64> {
        weakest(self.bodies.iter().map(|(_, strength)| strength)).yields
    }

    /// The strengths of the results' bodies. A body the study has no more
    /// has none known.
    pub fn placed(&self, results: &StoredResults) -> Placed {
        // An optimised shape is one body made of all the study's bodies, and
        // which of them a place was is not kept: the weakest counts, as in
        // the optimisation's own stress limit.
        if results.topology.is_some() {
            return Placed {
                solids: vec![weakest(self.bodies.iter().map(|(_, strength)| strength))],
                density: self.density,
                ..Placed::default()
            };
        }
        let of = |bodies: &[StudyBody]| -> Vec<BodyStrength> {
            bodies
                .iter()
                .map(|body| {
                    self.bodies
                        .iter()
                        .find(|(own, _)| own == body)
                        .map(|(_, strength)| *strength)
                        .unwrap_or_default()
                })
                .collect()
        };
        match StudyBodies::of(results) {
            Some(origin) => Placed {
                solids: of(&origin.solids),
                members: of(&origin.members),
                shells: of(&origin.shells),
                uniform: self.uniform,
                // An optimised shape alone has one.
                density: None,
            },
            None => Placed {
                solids: self.bodies.iter().map(|(_, strength)| *strength).collect(),
                uniform: self.uniform,
                ..Placed::default()
            },
        }
    }
}

/// The density all of them have; none when they differ.
fn one_density(mut densities: impl Iterator<Item = f64>) -> Option<f64> {
    let first = densities.next().filter(|d| *d > 0.0)?;
    densities
        .all(|d| (d - first).abs() <= 1e-9 * first)
        .then_some(first)
}

/// The lowest of each strength; none where a body gives none, whose
/// strength may be the lowest.
fn weakest<'a>(bodies: impl Iterator<Item = &'a BodyStrength> + Clone) -> BodyStrength {
    let lowest = |pick: fn(&BodyStrength) -> Option<f64>| {
        let all: Option<Vec<f64>> = bodies.clone().map(pick).collect();
        all?.into_iter().reduce(f64::min)
    };
    BodyStrength {
        yields: lowest(|s| s.yields),
        tensile: lowest(|s| s.tensile),
        ..BodyStrength::default()
    }
}

/// A beam or shell body's largest stress in a case.
struct Idealised<'a> {
    name: &'a String,
    strength: BodyStrength,
    stress: f64,
    /// On the member's line; a shell keeps no place.
    at: Option<[f64; 3]>,
}

fn idealised<'a>(
    structural: &'a StructuralResults,
    placed: &Placed,
    case: usize,
) -> Vec<Idealised<'a>> {
    let mut found = Vec::new();
    for (index, member) in structural.members.iter().enumerate() {
        let largest = member
            .cases
            .get(case)
            .into_iter()
            .flatten()
            .max_by(|a, b| a.stress.equivalent.total_cmp(&b.stress.equivalent));
        if let Some(station) = largest {
            let share = if member.length > 0.0 {
                station.at / member.length
            } else {
                0.0
            };
            let along = |k: usize| member.start[k] + share * (member.end[k] - member.start[k]);
            found.push(Idealised {
                name: &member.name,
                strength: placed.members.get(index).copied().unwrap_or_default(),
                stress: station.stress.equivalent,
                at: Some([0, 1, 2].map(along)),
            });
        }
    }
    for (index, shell) in structural.shells.iter().enumerate() {
        if let Some(summary) = shell.cases.get(case) {
            let [bottom, top] = summary.max_von_mises;
            found.push(Idealised {
                name: &shell.name,
                strength: placed.shells.get(index).copied().unwrap_or_default(),
                stress: bottom.max(top),
                at: None,
            });
        }
    }
    found
}

/// The largest stress of the beam and shell bodies in the case of that
/// index, with its place, its body and the body's tensile strength.
pub(super) fn largest_on_idealised(
    structural: &StructuralResults,
    placed: &Placed,
    case: usize,
) -> Value {
    json!(
        idealised(structural, placed, case)
            .into_iter()
            .max_by(|a, b| a.stress.total_cmp(&b.stress))
            .map(|body| json!({
                "value": body.stress,
                "at": body.at,
                "body": body.name,
                "tensile_strength": body.strength.tensile,
            }))
    )
}

/// The lowest strength over the stress of a load case, with its place and
/// its body, over the bodies that give the strength `pick` takes; null when
/// none does or nothing is stressed. `stresses` are the solid bodies' nodes'
/// von Mises stresses.
pub(super) fn lowest_factor(
    results: &StoredResults,
    placed: &Placed,
    stresses: &[f64],
    load_case: &str,
    pick: fn(&BodyStrength) -> Option<f64>,
) -> Value {
    let node_bodies = results.mesh.node_bodies();
    let solids = stresses.iter().enumerate().filter_map(|(node, stress)| {
        let body = *node_bodies.get(node)?;
        let strength = pick(placed.solids.get(body)?)?;
        let at = results.mesh.nodes.get(node).copied();
        (*stress > 0.0).then(|| (strength / stress, at, results.bodies.get(body)))
    });
    let cases = &results.solution.cases;
    let others = results
        .structural
        .iter()
        .zip(cases.iter().position(|case| case.load_case == load_case))
        .flat_map(|(structural, case)| idealised(structural, placed, case))
        .filter_map(|body| {
            let strength = pick(&body.strength)?;
            (body.stress > 0.0).then(|| (strength / body.stress, body.at, Some(body.name)))
        });
    json!(
        solids
            .chain(others)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(value, at, body)| json!({"value": value, "at": at, "body": body}))
    )
}

/// The body of a buckling study that yields before the lowest multiplier in
/// the direction of the loads, and at how many times the loads (mitcad#6634):
/// its yield strength over its largest von Mises stress under them.
pub(super) fn yields_before(
    eigen: &EigenSummary,
    bodies: &[String],
    placed: &Placed,
) -> Option<Value> {
    let buckles = eigen
        .modes
        .iter()
        .map(|mode| mode.eigenvalue)
        .filter(|multiplier| *multiplier > 0.0)
        .fold(f64::INFINITY, f64::min);
    let (body, multiplier) = bodies
        .iter()
        .zip(&placed.solids)
        .zip(&eigen.stress)
        .filter(|(_, stress)| **stress > 0.0)
        .filter_map(|((name, strength), stress)| Some((name, strength.yields? / stress)))
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    (multiplier < buckles).then(|| json!({"body": body, "multiplier": multiplier}))
}

/// What makes the results' numbers less sure than they look, in words.
pub(super) fn warnings(results: &StoredResults, placed: &Placed) -> Vec<String> {
    let mut found = Vec::new();
    found.extend(without_yield_strength(results, placed));
    if let Some(nonlinear) = &results.nonlinear {
        found.extend(stretched_too_far(results, nonlinear, placed));
        if nonlinear.summary.large_displacements {
            found.extend(strained_past_the_law(results, placed));
        }
    }
    found.extend(too_hot(results, placed));
    found
}

/// The bodies hotter than their materials are meant for, and those hot
/// enough that their strength at room temperature is not theirs.
fn too_hot(results: &StoredResults, placed: &Placed) -> Vec<String> {
    let stressed = !results.solution.cases.is_empty();
    let mut highest = vec![f64::NEG_INFINITY; results.bodies.len()];
    if let Some(thermal) = &results.thermal {
        let node_bodies = results.mesh.node_bodies();
        // A thermal stress study is at one time's temperatures; a thermal
        // study over time counts them all.
        let times = thermal
            .transient
            .iter()
            .filter(|_| !stressed)
            .flat_map(|over_time| &over_time.temperature);
        for temperature in std::iter::once(&thermal.temperature).chain(times) {
            for (value, body) in temperature.iter().zip(&node_bodies) {
                if let Some(most) = highest.get_mut(*body) {
                    *most = most.max(*value);
                }
            }
        }
    } else if let Some(uniform) = placed.uniform {
        highest.fill(uniform);
    }
    let bodies = results.bodies.iter().zip(&placed.solids);
    bodies
        .zip(highest)
        .filter_map(|((name, strength), reached)| past_its_heat(name, strength, reached, stressed))
        .collect()
}

/// What a body's highest temperature (°C) says of its strength (`stressed`:
/// the study has a safety factor) and of what its material is meant for.
fn past_its_heat(
    name: &str,
    strength: &BodyStrength,
    reached: f64,
    stressed: bool,
) -> Option<String> {
    /// Aluminium keeps 0.95 of its proof strength here and 0.55 at 250 °C
    /// (EN 1999-1-2, 6061-T6); most plastics give way before it.
    const WARM: f64 = 100.0;
    let highest = number(reached);
    match strength.hottest {
        Some(limit) if reached > limit => {
            let limit = number(limit);
            Some(if stressed {
                format!(
                    "{name} reaches {highest} °C, above the {limit} °C its material is meant for. The safety factor uses the strength at room temperature, so the real one is lower."
                )
            } else {
                format!(
                    "{name} reaches {highest} °C, above the {limit} °C its material is meant for."
                )
            })
        }
        _ if reached <= WARM => None,
        _ if stressed => Some(format!(
            "{name} reaches {highest} °C. The safety factor uses the strength at room temperature, and most materials are weaker when hot."
        )),
        Some(_) => None,
        None => Some(format!(
            "{name} reaches {highest} °C, and its material gives no maximum service temperature to compare it with."
        )),
    }
}

/// The plastic bodies stretched past what is known of their materials, over
/// every step kept.
fn stretched_too_far(
    results: &StoredResults,
    nonlinear: &NonlinearResults,
    placed: &Placed,
) -> Vec<String> {
    let node_bodies = results.mesh.node_bodies();
    let mut largest = vec![0.0_f64; results.bodies.len()];
    for step in 0..nonlinear.plastic_strain.len() {
        let strains = nonlinear.nodal_plastic_strain(&results.mesh, step);
        for (strain, body) in strains.iter().flatten().zip(&node_bodies) {
            if let Some(most) = largest.get_mut(*body) {
                *most = most.max(*strain);
            }
        }
    }
    let bodies = results.bodies.iter().zip(&placed.solids);
    bodies
        .zip(largest)
        .flat_map(|((name, strength), strain)| {
            let section = (!nonlinear.summary.large_displacements)
                .then(|| section_kept(name, strain))
                .flatten();
            past_its_data(name, strength, strain)
                .into_iter()
                .chain(section)
        })
        .collect()
}

/// What a plastic body's largest equivalent plastic strain says of a study
/// with small displacements (mitcad#6634): the true stress works on the
/// section as it was, so tension carries `1 + strain` times too much (320.0
/// for 303.8 MPa at 5 %).
fn section_kept(name: &str, strain: f64) -> Option<String> {
    let percent = number((strain * 1e3).round() / 10.0);
    (strain > 0.02).then(|| {
        format!(
            "{name} yields by {percent} %, and with small displacements its section stays as it was: in tension it carries up to about {percent} % too much. Turn on Large Displacements."
        )
    })
}

/// The elastic bodies strained past what the linear elastic law holds for,
/// over every step kept of a study with large displacements.
fn strained_past_the_law(results: &StoredResults, placed: &Placed) -> Vec<String> {
    if !placed.solids.iter().any(|body| body.elastic) {
        return Vec::new();
    }
    let node_bodies = results.mesh.node_bodies();
    let mut range = vec![(1.0_f64, 1.0_f64); results.bodies.len()];
    for case in &results.solution.cases {
        for (strain, body) in case.nodal_strain(&results.mesh).iter().zip(&node_bodies) {
            let Some((shortest, longest)) = range.get_mut(*body) else {
                continue;
            };
            // Green–Lagrange strains: a length grows by √(1 + 2 E).
            let [most, _, least] = strain.principal();
            let stretch = |strain: f64| (1.0 + 2.0 * strain).max(0.0).sqrt();
            *shortest = shortest.min(stretch(least));
            *longest = longest.max(stretch(most));
        }
    }
    results
        .bodies
        .iter()
        .zip(&placed.solids)
        .zip(range)
        .filter(|((_, strength), _)| strength.elastic)
        .filter_map(|((name, _), (shortest, longest))| {
            past_the_elastic_law(name, shortest, longest)
        })
        .collect()
}

/// What an elastic body's shortest and longest stretch say of the law it
/// follows in large displacements (Saint Venant and Kirchhoff's,
/// `s = E l (l² − 1) / 2`) against rubber's (Treloar, "The Physics of Rubber
/// Elasticity": `s = E (l − 1/l²) / 3`).
fn past_the_elastic_law(name: &str, shortest: f64, longest: f64) -> Option<String> {
    let change = (1.0 - shortest).max(longest - 1.0);
    (change > 0.05).then(|| {
        format!(
            "{name} is calculated as elastic, and its length changes by up to {} % at one place. That law is for a few percent: a soft body is 12 % too soft at 5 % of compression and 43 % at 20 %, and 13 % and 57 % too stiff in tension. Give its material a rubber law, or let it yield.",
            number((change * 1e3).round() / 10.0)
        )
    })
}

/// What a body's largest equivalent plastic strain says when it is past the
/// strain its material breaks at, or past the end of its curve; of a
/// material that gives neither, that nobody can tell (mitcad#6634).
fn past_its_data(name: &str, strength: &BodyStrength, strain: f64) -> Option<String> {
    /// Stretched by more than this a body is worth a look: the most brittle
    /// metals in use, cast ones, break at 1 to 3 %.
    const LARGE: f64 = 0.02;
    // A true strain as a tensile test gives it, % of the length.
    let percent = |strain: f64| number((strain.exp_m1() * 1e4).round() / 100.0);
    if let Some(breaks_at) = strength.breaks_at.filter(|limit| strain > *limit) {
        return Some(format!(
            "{name} stretches by {} %, more than the {} % its material breaks at. It has broken before this, and the results after the break do not hold.",
            percent(strain),
            percent(breaks_at)
        ));
    }
    if strength.breaks_at.is_none() && strength.curve_end.is_none() {
        return (strain > LARGE).then(|| {
            format!(
                "{name} stretches by {} %. Its material gives neither an elongation at break nor a stress–strain curve, so whether it has broken is not known.",
                percent(strain)
            )
        });
    }
    let end = strength.curve_end.filter(|end| strain > *end)?;
    Some(format!(
        "{name} stretches by {} %, past the end of its stress–strain curve at {} %. The stress is kept at the curve's last value from there, and the body may have broken.",
        percent(strain),
        percent(end)
    ))
}

/// The bodies that the lowest safety factor does not cover, when it covers
/// others; a study without any has no safety factor.
fn without_yield_strength(results: &StoredResults, placed: &Placed) -> Option<String> {
    if results.solution.cases.is_empty()
        || results.eigen.is_some()
        || results.topology.is_some()
        || results.printed.is_some()
    {
        return None;
    }
    let structural = results.structural.as_ref();
    let members = structural.map_or(&[] as &[_], |s| s.members.as_slice());
    let shells = structural.map_or(&[] as &[_], |s| s.shells.as_slice());
    let names: Vec<&String> = results
        .bodies
        .iter()
        .chain(members.iter().map(|member| &member.name))
        .chain(shells.iter().map(|shell| &shell.name))
        .collect();
    let strengths = [&placed.solids, &placed.members, &placed.shells];
    let unknown: Vec<&str> = names
        .iter()
        .zip(strengths.into_iter().flatten())
        .filter(|(_, strength)| strength.yields.is_none())
        .map(|(name, _)| name.as_str())
        .collect();
    (!unknown.is_empty() && unknown.len() < names.len()).then(|| {
        format!(
            "The safety factor does not cover {}: the material gives no yield strength.",
            unknown.join(", ")
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two aluminiums of one stiffness, 7075 T6 (469 MPa) before 6061 T6
    /// (241 MPa): a shape made of both is as strong as the second.
    #[test]
    fn an_optimised_shape_is_as_strong_as_its_weakest_body() {
        let of = |yields: f64, tensile: Option<f64>| BodyStrength {
            yields: Some(yields),
            tensile,
            ..BodyStrength::default()
        };
        let both = [of(469.0, Some(538.0)), of(241.0, Some(290.0))];
        assert_eq!(weakest(both.iter()), both[1]);
        // One that gives no strength may be the weakest.
        let unknown = [both[0], of(241.0, None)];
        assert_eq!(weakest(unknown.iter()), of(241.0, None));
        assert_eq!(weakest([].iter()), BodyStrength::default());
    }

    /// By hand: 250 / 100 = 2.5 of steel, 40 / 10 = 4 of a plastic less
    /// stressed, a beam of 235 / 47 = 5 or, stressed more, 2; a body without
    /// a yield strength counts nowhere however stressed it is.
    #[test]
    fn the_lowest_factor_is_over_every_body_that_has_a_strength() {
        use mitcad_fea::{Mesh, Method, StaticResult, StaticSolution, Tet10};
        let names = ["Plate", "Clip", "Wood"].map(str::to_owned);
        let mut mesh = Mesh::default();
        for body in 0..names.len() {
            for k in 0..10 {
                mesh.nodes.push([10.0 * body as f64, f64::from(k), 0.0]);
            }
            mesh.elements.push(Tet10 {
                nodes: std::array::from_fn(|k| 10 * body + k),
                body,
            });
        }
        // Each body's third node is stressed most.
        let mut stresses = vec![1.0; 30];
        for (node, stress) in [(2, 100.0), (12, 10.0), (22, 900.0)] {
            stresses[node] = stress;
        }
        let beam = |stress: f64| {
            let mut station = mitcad_fea::structural_results::MemberStation {
                at: 30.0,
                ..Default::default()
            };
            station.stress.equivalent = stress;
            StructuralResults {
                members: vec![mitcad_fea::structural_results::MemberResults {
                    name: "Post".to_owned(),
                    length: 60.0,
                    end: [0.0, 0.0, 60.0],
                    cases: vec![vec![station]],
                    ..Default::default()
                }],
                ..Default::default()
            }
        };
        let mut results = StoredResults {
            key: String::new(),
            mesh,
            bodies: names.to_vec(),
            mesh_info: String::new(),
            solution: StaticSolution {
                cases: vec![StaticResult {
                    load_case: "Tip".to_owned(),
                    displacement: Vec::new(),
                    strain: Vec::new(),
                    stress: Vec::new(),
                    reactions: Vec::new(),
                    iterations: 0,
                    applied: Default::default(),
                }],
                method: Method::Direct,
                dofs: 0,
                memory: 0,
                device: String::new(),
                gpu_full: None,
            },
            eigen: None,
            thermal: None,
            nonlinear: None,
            contact: None,
            structural: Some(beam(47.0)),
            topology: None,
            printed: None,
            vibration: None,
            impact: None,
        };
        let of = |yields: Option<f64>| BodyStrength {
            yields,
            ..BodyStrength::default()
        };
        let placed = Placed {
            solids: vec![of(Some(250.0)), of(Some(40.0)), of(None)],
            members: vec![of(Some(235.0))],
            ..Placed::default()
        };
        let lowest = |results: &StoredResults| {
            lowest_factor(results, &placed, &stresses, "Tip", |body| body.yields)
        };
        assert_eq!(
            lowest(&results),
            json!({"value": 2.5, "at": [0.0, 2.0, 0.0], "body": "Plate"})
        );
        results.structural = Some(beam(117.5));
        assert_eq!(
            lowest(&results),
            json!({"value": 2.0, "at": [0.0, 0.0, 30.0], "body": "Post"})
        );
        let none = Placed::default();
        assert!(lowest_factor(&results, &none, &stresses, "Tip", |b| b.yields).is_null());
    }

    /// PLA is meant for 52 °C and softens at 58 °C; 6061-T6 has lost 21 % of
    /// its proof strength at 200 °C (EN 1999-1-2).
    #[test]
    fn a_hot_body_is_named() {
        let of = |hottest: Option<f64>| BodyStrength {
            hottest,
            ..BodyStrength::default()
        };
        let clip = |reached: f64, stressed: bool| {
            past_its_heat("Clip", &of(Some(52.0)), reached, stressed)
        };
        assert_eq!(clip(52.0, true), None);
        assert_eq!(
            clip(60.0, true).as_deref(),
            Some(
                "Clip reaches 60 °C, above the 52 °C its material is meant for. The safety factor uses the strength at room temperature, so the real one is lower."
            )
        );
        assert_eq!(
            clip(60.0, false).as_deref(),
            Some("Clip reaches 60 °C, above the 52 °C its material is meant for.")
        );
        let hot = "Rib reaches 200 °C. The safety factor uses the strength at room temperature, and most materials are weaker when hot.";
        for limit in [None, Some(400.0)] {
            let rib =
                |reached: f64, stressed: bool| past_its_heat("Rib", &of(limit), reached, stressed);
            assert_eq!(rib(200.0, true).as_deref(), Some(hot));
            assert_eq!(rib(100.0, true), None);
            assert_eq!(rib(200.0, false).is_some(), limit.is_none());
        }
        assert_eq!(
            past_its_heat("Rib", &of(None), f64::NEG_INFINITY, true),
            None
        );
    }

    /// A column of 10 by 10 by 100 mm of S235, fixed at its foot, pushed with
    /// 1000 N: 10 MPa against 235, and Euler's 432 MPa.
    #[test]
    fn a_short_column_yields_before_it_buckles() {
        let euler = std::f64::consts::PI.powi(2) * 210_000.0 * 100.0 / 12.0 / (4.0 * 100.0 * 100.0);
        assert!(
            (euler * 100.0 - 43_180.0).abs() < 10.0 && euler > 235.0,
            "{euler}"
        );
        let mode = |eigenvalue: f64| mitcad_fea::ModeInfo {
            eigenvalue,
            rigid: false,
            participation: [0.0; 6],
            effective_mass: [0.0; 6],
        };
        let mut eigen = EigenSummary {
            kind: mitcad_fea::EigenKind::Buckling,
            modes: vec![mode(-3.0), mode(euler / 10.0)],
            total_mass: [0.0; 6],
            centre: [0.0; 3],
            load_case: None,
            stress: vec![10.0],
        };
        let bodies = ["Column".to_owned()];
        let placed = Placed {
            solids: vec![BodyStrength {
                yields: Some(235.0),
                ..BodyStrength::default()
            }],
            ..Placed::default()
        };
        let first = yields_before(&eigen, &bodies, &placed).expect("yields first");
        assert_eq!(first, json!({"body": "Column", "multiplier": 23.5}));
        // Twice as long it buckles at a quarter of that.
        eigen.modes[1].eigenvalue /= 4.0;
        assert_eq!(yields_before(&eigen, &bodies, &placed), None);
        assert_eq!(yields_before(&eigen, &bodies, &Placed::default()), None);
    }

    /// The percents of the note, from the two laws' closed forms; and a
    /// true stress of 320 MPa at a stretch of 5 % on the first section.
    #[test]
    fn a_strain_past_the_law_is_named() {
        let kirchhoff = |l: f64| l * (l * l - 1.0) / 2.0;
        let rubber = |l: f64| (l - 1.0 / (l * l)) / 3.0;
        let said = past_the_elastic_law("Foot", 0.8, 1.1).expect("said");
        assert!(said.contains("up to 20 % at one place"), "{said}");
        for (stretch, told) in [
            (0.95, "12 % too soft at 5 %"),
            (0.8, "43 % at 20 %"),
            (1.05, "13 % and"),
            (1.2, "57 % too stiff"),
        ] {
            let off = (kirchhoff(stretch) / rubber(stretch) - 1.0).abs();
            assert!(said.contains(told), "{told}");
            assert!(told.starts_with(&format!("{:.0} %", 100.0 * off)), "{off}");
        }
        assert_eq!(past_the_elastic_law("Foot", 0.96, 1.04), None);

        let said = section_kept("Bar", 0.05).expect("said");
        let too_much = 100.0 * (320.0 / (320.0 / 1.05) - 1.0);
        assert!(said.contains(&format!("about {too_much:.0} % too much")));
        assert_eq!(section_kept("Bar", 0.01), None);
    }

    /// A tensile test's elongation of 26 % and a curve ending at 5 %, both
    /// as true strains ln(1 + A).
    #[test]
    fn a_body_stretched_past_its_data_is_named() {
        let strength = BodyStrength {
            breaks_at: Some(0.26_f64.ln_1p()),
            curve_end: Some(0.05_f64.ln_1p()),
            ..BodyStrength::default()
        };
        let at = |elongation: f64| past_its_data("Clip", &strength, elongation.ln_1p());
        assert_eq!(at(0.049), None);
        assert_eq!(
            at(0.2).as_deref(),
            Some(
                "Clip stretches by 20 %, past the end of its stress–strain curve at 5 %. The stress is kept at the curve's last value from there, and the body may have broken."
            )
        );
        assert_eq!(
            at(0.28).as_deref(),
            Some(
                "Clip stretches by 28 %, more than the 26 % its material breaks at. It has broken before this, and the results after the break do not hold."
            )
        );
        // Neither is given: said once the stretch is large.
        let nothing = BodyStrength::default();
        assert_eq!(past_its_data("Clip", &nothing, 0.01), None);
        assert_eq!(
            past_its_data("Clip", &nothing, 0.28_f64.ln_1p()).as_deref(),
            Some(
                "Clip stretches by 28 %. Its material gives neither an elongation at break nor a stress–strain curve, so whether it has broken is not known."
            )
        );
    }
}
