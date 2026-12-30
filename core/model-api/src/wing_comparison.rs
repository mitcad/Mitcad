// SPDX-License-Identifier: MIT
//! Two Wing Structures side by side (mitcad#7785; `reference/simulation.md`,
//! "Linked wings"): the
//! `wing_structure_comparison` query, whether they are made to the same outer
//! shape, and what each of them weighs, where its center of gravity lies and
//! how hard it is to turn.
//!
//! The numbers are those of the bodies the structures have now, each counted
//! once, without the wing they are made in; nothing is kept.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use mitcad_model::features::FeatureDef;
use mitcad_model::features::wing_structure::WingStructureDef;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, MaterialSource};
use mitcad_wing::WingSpec;

/// The `wing_structure_comparison` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct WingComparisonQuery {
    /// Two Wing Structures by uid or name.
    structures: [String; 2],
}

/// A feature by its uid or its name, which no other feature may have.
pub(super) fn feature_ref<K: Kernel>(
    doc: &Document<K>,
    text: &str,
) -> Result<FeatureUid, ApiError> {
    if let Ok(uid) = text.parse::<FeatureUid>()
        && doc.feature(uid).is_some()
    {
        return Ok(uid);
    }
    let mut named = doc.features().filter(|entry| entry.name == text);
    match (named.next(), named.next()) {
        (Some(entry), None) => Ok(entry.uid),
        (None, _) => Err(ApiError(format!("no feature is named {text}"))),
        (Some(_), Some(_)) => Err(ApiError(format!(
            "several features are named {text}: give the one you mean by its uid"
        ))),
    }
}

/// Bodies together: volume (mm³), mass (kg), center (mm) and inertia about
/// it (kg·mm²), in the design's coordinates.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Weight {
    volume: f64,
    mass: f64,
    center: [f64; 3],
    inertia: [[f64; 3]; 3],
}

impl Weight {
    /// This and another one: the inertia about the common center.
    fn with(&self, other: &Self) -> Self {
        let mass = self.mass + other.mass;
        if mass <= 0.0 {
            return Self {
                volume: self.volume + other.volume,
                ..Self::default()
            };
        }
        let center: [f64; 3] = std::array::from_fn(|k| {
            (self.mass * self.center[k] + other.mass * other.center[k]) / mass
        });
        let mut inertia = [[0.0; 3]; 3];
        for part in [self, other] {
            let r: [f64; 3] = std::array::from_fn(|k| part.center[k] - center[k]);
            let square: f64 = r.iter().map(|v| v * v).sum();
            for i in 0..3 {
                for j in 0..3 {
                    let own = if i == j { square } else { 0.0 };
                    inertia[i][j] += part.inertia[i][j] + part.mass * (own - r[i] * r[j]);
                }
            }
        }
        Self {
            volume: self.volume + other.volume,
            mass,
            center,
            inertia,
        }
    }
}

/// `inertia` in the axes that `place` turns its own into.
fn turned(inertia: [[f64; 3]; 3], place: &Transform) -> [[f64; 3]; 3] {
    let r = &place.linear;
    std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            let mut sum = 0.0;
            for (a, row) in inertia.iter().enumerate() {
                for (b, value) in row.iter().enumerate() {
                    sum += r[i][a] * value * r[j][b];
                }
            }
            sum
        })
    })
}

/// A structure's numbers.
struct Structure {
    uid: FeatureUid,
    name: String,
    wing: String,
    spec: WingSpec,
    parts: usize,
    ribs: usize,
    spar_length: f64,
    weight: Weight,
    /// The parts that no material was chosen for, which count as steel.
    unset: Vec<String>,
}

/// The wing's values without what its stations and sections are called.
fn unnamed(mut spec: WingSpec) -> WingSpec {
    spec.root.name.clear();
    for panel in &mut spec.panels {
        panel.name.clear();
        panel.outer.name.clear();
    }
    spec
}

/// A body where the design places the component of its structure, whose
/// place is `path`.
fn weighed<K: Kernel>(
    doc: &Document<K>,
    body: BodyUid,
    path: &[mitcad_model::ids::OccurrenceUid],
) -> Result<Weight, ApiError> {
    let failed = |e: &dyn std::fmt::Display| {
        ApiError(format!(
            "{} could not be measured: {e}",
            doc.body_name(body)
        ))
    };
    let shape = doc.body_shape(body).ok_or_else(|| failed(&"it is gone"))?;
    // A part that is a component of its own lies farther in.
    let within = doc.body_component(body).and_then(|component| {
        let paths = doc.assembly().paths_to(component);
        paths.into_iter().find(|p| p.starts_with(path))
    });
    let path = within.as_deref().unwrap_or(path);
    let place = doc.path_transform(path);
    let (material, _) = doc.body_material(body, (!path.is_empty()).then_some(path));
    let found = doc
        .kernel()
        .physical_properties(shape, material.density)
        .map_err(|e| failed(&e))?;
    Ok(Weight {
        volume: found.volume,
        mass: found.mass,
        center: place.apply_point(found.center_of_mass),
        inertia: turned(found.inertia, &place),
    })
}

fn structure<K: Kernel>(doc: &Document<K>, text: &str) -> Result<Structure, ApiError> {
    let uid = feature_ref(doc, text)?;
    let entry = doc
        .feature(uid)
        .ok_or_else(|| ApiError(format!("no feature is named {text}")))?;
    let name = entry.name.clone();
    let FeatureDef::WingStructure(def) = &entry.def else {
        return Err(ApiError(format!("{name} is not a wing structure")));
    };
    let record = doc
        .wing_structure_record(uid)
        .ok_or_else(|| ApiError(format!("{name} has no result to compare")))?;
    let values: WingStructureDef<f64> = def
        .map_params(&mut |_, id| {
            let value = doc.parameters().value(*id);
            value.ok_or_else(|| "one of its values is missing".to_owned())
        })
        .map_err(|e| ApiError(format!("{name}: {e}")))?;
    let fit = doc
        .wing_structure_fit(&values)
        .map_err(|why| ApiError(format!("{name}: {}", why.message)))?;
    let spec = doc
        .evaluated_wing(def.source)
        .map_err(|e| ApiError(format!("{name}: {e}")))?
        .spec()
        .clone();
    let paths = doc.assembly().paths_to(entry.component);
    let path = paths.into_iter().next().unwrap_or_default();
    let mut weight = Weight::default();
    let (mut parts, mut unset) = (0, Vec::new());
    for part in &record.parts {
        // One that a later feature took is a part no more.
        if doc.body_shape(part.body).is_none() {
            continue;
        }
        weight = weight.with(&weighed(doc, part.body, &path)?);
        parts += 1;
        if doc.body_material(part.body, None).1 == MaterialSource::Default {
            unset.push(doc.body_name(part.body));
        }
    }
    let halves = &fit.structure.halves;
    Ok(Structure {
        uid,
        name,
        wing: doc
            .feature(def.source)
            .map(|wing| wing.name.clone())
            .unwrap_or_default(),
        spec: unnamed(spec),
        parts,
        ribs: halves.iter().map(|half| half.ribs.len()).sum(),
        spar_length: halves
            .iter()
            .flat_map(|half| &half.spars)
            .map(|spar| spar.member.length())
            .sum(),
        weight,
        unset,
    })
}

fn structure_json(found: &Structure) -> Value {
    let weight = &found.weight;
    let mut notes = Vec::new();
    if !found.unset.is_empty() {
        notes.push(format!(
            "{} has parts without a material, which count as steel: {}.",
            found.name,
            found.unset.join(", ")
        ));
    }
    json!({
        "uid": found.uid,
        "name": found.name,
        "wing": found.wing,
        "parts": found.parts,
        "rib_count": found.ribs,
        "spar_length": found.spar_length,
        "volume": weight.volume,
        "mass": weight.mass,
        "center_of_gravity": (weight.mass > 0.0).then_some(weight.center),
        "inertia": weight.inertia,
        "notes": notes,
    })
}

/// The `wing_structure_comparison` query's answer: `structures`, each with
/// its numbers, `same_shape`, and `change`, the second's less the first's.
pub(super) fn comparison_json<K: Kernel>(
    doc: &Document<K>,
    query: &WingComparisonQuery,
) -> Result<Value, ApiError> {
    let [first, second] = &query.structures;
    let (first, second) = (structure(doc, first)?, structure(doc, second)?);
    if first.uid == second.uid {
        return Err(ApiError(format!(
            "{} is given twice: choose two wing structures",
            first.name
        )));
    }
    let same = first.spec == second.spec;
    let (a, b) = (&first.weight, &second.weight);
    let whole = |a: usize, b: usize| b as i64 - a as i64;
    let center = (a.mass > 0.0 && b.mass > 0.0)
        .then(|| -> [f64; 3] { std::array::from_fn(|k| b.center[k] - a.center[k]) });
    let note = if same {
        "Both are made to the same outer shape: in the air they are the same wing, and only their mass and balance differ."
    } else {
        "They are made to different outer shapes: they differ in the air too."
    };
    Ok(json!({
        "same_shape": same,
        "structures": [structure_json(&first), structure_json(&second)],
        "change": {
            "parts": whole(first.parts, second.parts),
            "rib_count": whole(first.ribs, second.ribs),
            "spar_length": second.spar_length - first.spar_length,
            "volume": b.volume - a.volume,
            "mass": b.mass - a.mass,
            "center_of_gravity": center,
        },
        "notes": [note],
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two balls on a bar's ends: the center between them and the inertia
    /// about it, and the same turned a quarter round z.
    #[test]
    fn two_masses_together() {
        let ball = |x: f64| Weight {
            volume: 1.0,
            mass: 2.0,
            center: [x, 0.0, 0.0],
            inertia: [[0.0; 3]; 3],
        };
        let both = Weight::default().with(&ball(-3.0)).with(&ball(3.0));
        assert_eq!((both.volume, both.mass), (2.0, 4.0));
        assert_eq!(both.center, [0.0; 3]);
        assert_eq!(
            both.inertia,
            [[0.0, 0.0, 0.0], [0.0, 36.0, 0.0], [0.0, 0.0, 36.0]]
        );
        let quarter = Transform {
            linear: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            translation: [0.0; 3],
        };
        assert_eq!(
            turned(both.inertia, &quarter),
            [[36.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 36.0]]
        );
    }
}
