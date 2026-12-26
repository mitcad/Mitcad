// SPDX-License-Identifier: MIT
//! The `parameter_locations` query (mitcad#3255, GitHub mitcad/Mitcad#957):
//! every parameter's references with their model paths, read-only, for
//! Edit Parameters' grouping by model location or by parameter.

use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model_commands::ModelPlace;
use mitcad_model_commands::prelude::*;
use serde_json::{Value, json};

/// `{"parameters": [{name, references}]}` in the parameters' order; each
/// reference as a `parameter_uses` use (without `direct` and `via`: every
/// one is direct) with its `paths`.
pub(super) fn parameter_locations_json<K: Kernel>(doc: &Document<K>) -> Value {
    let parameters: Vec<Value> = doc
        .parameter_locations()
        .into_iter()
        .map(|(name, references)| {
            let references: Vec<Value> = references
                .iter()
                .map(|reference| {
                    let u = &reference.usage;
                    let mut value = json!({"kind": u.kind.as_str()});
                    let fields = [
                        ("owner", u.owner.as_ref()),
                        ("owner_type", u.owner_type.as_ref()),
                        ("component", u.component.as_ref()),
                        ("field", u.field.as_ref()),
                        ("slot", u.slot.as_ref()),
                        ("parameter", u.parameter.as_ref()),
                        ("expression", u.expression.as_ref()),
                        ("text", u.text.as_ref()),
                    ];
                    for (key, field) in fields {
                        if let Some(field) = field {
                            value[key] = json!(field);
                        }
                    }
                    if u.own {
                        value["own"] = json!(true);
                    }
                    if u.suppressed {
                        value["suppressed"] = json!(true);
                    }
                    value["paths"] = json!(
                        reference
                            .paths
                            .iter()
                            .map(|path| path.iter().map(place_json).collect::<Vec<_>>())
                            .collect::<Vec<_>>()
                    );
                    value
                })
                .collect();
            json!({"name": name, "references": references})
        })
        .collect();
    json!({ "parameters": parameters })
}

/// A place of a path: `kind`, `uid`, `name`, `occurrence` (empty in the
/// root) and `feature` (the timeline's feature, none for a component).
fn place_json(place: &ModelPlace) -> Value {
    let mut value = json!({
        "kind": place.kind.as_str(),
        "uid": place.uid,
        "name": place.name,
        "occurrence": place.occurrence,
    });
    if let Some(feature) = place.feature {
        value["feature"] = json!(feature.to_string());
    }
    value
}
