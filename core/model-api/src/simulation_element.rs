// SPDX-License-Identifier: MIT
//! What the results view reads under the pointer (mitcad#8205,
//! `simulation_element`): the stress, the strain and the displacement at the
//! nodes of one element of a picture that `simulation_field` gave with its
//! `elements`, on that element's side where the picture is unaveraged. Asked
//! while the pointer moves, so only the element's own surroundings are read.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::simulation::{self, FieldAveraging, FieldQuery};
use mitcad_fea::probe::{ProbeValues, values_at_nodes};
use mitcad_fea::store::StoredResults;
use mitcad_fea::surface::{Averaging, Quantity};
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model::simulation::StudyKind;

/// The `simulation_element` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ElementQuery {
    study: String,
    /// The element, as `elements` of `simulation_field` numbers it: from 0, a
    /// triangle of a beam's or a shell's surface from -1 down.
    element: i64,
    /// The field's `results`: a reading of others is refused.
    #[serde(default)]
    results: Option<String>,
    /// What the picture was asked with.
    #[serde(default)]
    load_case: Option<String>,
    #[serde(default)]
    quantity: Option<String>,
    #[serde(default)]
    averaging: FieldAveraging,
    #[serde(default)]
    scale: Option<f64>,
    #[serde(default)]
    time: Option<f64>,
    #[serde(default)]
    so_far: bool,
}

/// The `simulation_element` query: for each node of the element its place
/// (`at`) and where the picture has it (`drawn`), three numbers each, and
/// `von_mises` (MPa), `equivalent_strain`, `displacement` (mm) and `values`,
/// the shown quantity's in `unit`, one each; null where there is none.
pub(super) fn element_json<K: Kernel>(
    doc: &Document<K>,
    query: &ElementQuery,
) -> Result<Value, ApiError> {
    let kind = doc.simulation_study(&query.study)?.kind;
    let thermal = query.quantity.as_deref().is_some_and(|name| {
        mitcad_fea::thermal::ThermalQuantity::named(name).is_some()
            || mitcad_fea::MemberQuantity::named(name).is_some()
            || name == super::simulation_transient::TIME_TO_REACH
    });
    if !(simulation::keeps_elements(kind) || kind == StudyKind::Drop) || thermal {
        return Err(ApiError(format!(
            "{} has no stress and strain of an element to read with this quantity",
            query.study
        )));
    }
    let (Some(results), _) = simulation::shown_results(doc, &query.study, query.so_far) else {
        return Ok(json!({"study": query.study, "solved": false}));
    };
    if query
        .results
        .as_ref()
        .is_some_and(|key| *key != results.key)
    {
        return Err(ApiError(format!(
            "the results of {} are others now: ask for the field again",
            query.study
        )));
    }
    let mut field: FieldQuery = serde_json::from_value(json!({
        "study": query.study,
        "load_case": query.load_case,
        "quantity": query.quantity,
        "scale": query.scale,
        "time": query.time,
        "so_far": query.so_far,
    }))
    .map_err(|e| ApiError(e.to_string()))?;
    field.averaging = query.averaging;
    field.element = Some(query.element);
    simulation::field_one(doc, &field)
}

/// An element's nodes as they are read.
pub(super) struct ElementNodes {
    /// The nodes' places, their displacements (mm) and their stresses.
    places: Vec<[f64; 3]>,
    pub(super) values: Vec<ProbeValues>,
    /// Whether the strains are known: a beam's and a shell's are not.
    strained: bool,
    /// The element among the solid ones.
    pub(super) solid: Option<usize>,
}

impl ElementNodes {
    /// The nodes of `element` in the load case `case`, the `case_index`th of
    /// the results.
    pub(super) fn of(
        results: &StoredResults,
        case: &mitcad_fea::StaticResult,
        case_index: usize,
        element: i64,
        averaging: Averaging,
    ) -> Result<Self, ApiError> {
        let mesh = &results.mesh;
        if let Ok(solid) = usize::try_from(element) {
            let own = mesh
                .elements
                .get(solid)
                .ok_or_else(|| ApiError(format!("the results have no element {element}")))?;
            return Ok(Self {
                places: own.nodes.iter().map(|node| mesh.nodes[*node]).collect(),
                values: values_at_nodes(mesh, case, solid, averaging).to_vec(),
                strained: true,
                solid: Some(solid),
            });
        }
        // A triangle of a beam's or a shell's surface.
        let found = results.structural.as_ref().and_then(|structural| {
            let number = usize::try_from(-1 - element).ok()?;
            let corners = structural.triangles.get(number)?;
            Some((structural, corners, structural.cases.get(case_index)?))
        });
        let (structural, corners, shown) =
            found.ok_or_else(|| ApiError(format!("the results have no element {element}")))?;
        let corners = corners.map(|corner| corner as usize);
        Ok(Self {
            places: corners.iter().map(|k| structural.points[*k]).collect(),
            values: corners
                .iter()
                .map(|k| ProbeValues {
                    displacement: shown.displacement[*k],
                    stress: shown.stress[*k],
                    strain: Default::default(),
                })
                .collect(),
            strained: false,
            solid: None,
        })
    }

    /// `quantity` at each node.
    pub(super) fn read(&self, quantity: Quantity) -> Vec<f64> {
        self.values
            .iter()
            .map(|at| quantity.value(at.displacement, &at.stress, &at.strain))
            .collect()
    }

    /// Writes the nodes into `answer`, with the `shown` quantity's values and
    /// the shape drawn at `scale`.
    pub(super) fn write(&self, answer: &mut Value, shown: &[Option<f64>], scale: f64) {
        let drawn: Vec<f64> = self
            .places
            .iter()
            .zip(&self.values)
            .flat_map(|(place, at)| [0, 1, 2].map(|k| place[k] + scale * at.displacement[k]))
            .collect();
        answer["at"] = json!(self.places.as_flattened());
        answer["drawn"] = json!(drawn);
        answer["von_mises"] = json!(self.read(Quantity::VonMises));
        answer["equivalent_strain"] = if self.strained {
            json!(self.read(Quantity::EquivalentStrain))
        } else {
            Value::Null
        };
        answer["displacement"] = json!(self.read(Quantity::Displacement));
        answer["values"] = json!(shown);
    }
}
