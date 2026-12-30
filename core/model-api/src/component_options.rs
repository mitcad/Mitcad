// SPDX-License-Identifier: MIT
//! Options of inserted components in commands and queries (mitcad#801;
//! `reference/parameters.md`, "Options of inserted components"): the answer of
//! `set_component_parameters`, the `configure` query of a component, and
//! what `library_parts` and `parts_list` say of a component with options.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::ApiError;
use super::prelude::*;
use mitcad_model::features::ValueInput;
use mitcad_model::ids::ComponentUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::part_options::{self, BrokenRule, OptionMove};
use mitcad_model::{Document, OptionsChanged};

/// What a component with options says of them: `part` (its derived part),
/// `source`, `config` (the row it starts from), `parameters` (its values as
/// written, by option), `row` (its combination's row, or null),
/// `designation`, `error` (the rule a bound value breaks, or why its
/// source cannot be made; null), `options` (as the `configure` query
/// gives them, its bound ones driven), `warnings` (the warnings of its
/// source's rules that apply to its values, mitcad#2691), `threads` and
/// `modeled_threads` (mitcad#6716). None for
/// another component.
pub(crate) fn options_json<K: Kernel>(doc: &Document<K>, component: ComponentUid) -> Option<Value> {
    let options = doc.component_options(component)?;
    let choosers = options.configured.as_ref().map_or_else(
        || json!([]),
        |c| part_options::options_json(&c.state, &options.parameters),
    );
    let warnings = match &options.configured {
        Some(c) => c.state.configurations.warnings(&c.state.parameters),
        None => Vec::new(),
    };
    Some(json!({
        "part": options.part,
        "source": options.source,
        "config": options.config,
        "parameters": options.parameters,
        "row": options.combination.row,
        "designation": options.combination.designation,
        "error": options.error,
        "options": choosers,
        "warnings": super::configurations::warnings_json(&warnings),
        // Its variants (mitcad#2691): the components of its source in its
        // values but for those kept per occurrence.
        "variants": doc.component_variants(component),
        // Whether it has threads, and its choice Modeled Threads (null
        // where there is nothing to choose, mitcad#6716).
        "threads": options.threads.any,
        "modeled_threads": options.threads.choice_json(options.modeled_threads),
    }))
}

/// The answer of `set_component_parameters` and `set_occurrence_parameters`:
/// the component, its part, the `moves` of its constants, `refused` (the
/// rule a bound value breaks, or null) and its options and `warnings` as
/// [`options_json`] gives them; with its threads modeled how many stay
/// cosmetic (`cosmetic_threads`, mitcad#7715); with an occurrence (mitcad#2691) also
/// `occurrence`, `reused` (the component is one the design had in those
/// values) and `removed` (the component it left, gone, or null).
pub(crate) fn changed_json<K: Kernel>(doc: &Document<K>, changed: &OptionsChanged) -> Value {
    let mut value = options_json(doc, changed.component).unwrap_or_else(|| json!({}));
    value["component"] = json!(changed.component);
    value["name"] = json!(doc.assembly().name(changed.component));
    value["part"] = json!(changed.part);
    value["moves"] = json!(
        changed
            .moves
            .iter()
            .map(OptionMove::json)
            .collect::<Vec<_>>()
    );
    value["refused"] = changed
        .broken
        .as_ref()
        .map_or(Value::Null, BrokenRule::json);
    value["reused"] = json!(changed.reused);
    if doc.state().has_modeled_threads(changed.component) {
        let kept = doc.threads_left_cosmetic(changed.component);
        super::mounts::tell_cosmetic_threads(&mut value, Some(kept));
    }
    if let Some(occurrence) = changed.occurrence {
        value["occurrence"] = json!(occurrence);
        value["occurrence_name"] = json!(doc.assembly().occurrence_name(occurrence));
        value["removed"] = json!(changed.removed);
    }
    value
}

/// The `configure` query with `component`: the choosers' view of that
/// component's options, `parameters` tried instead of its own, in the row
/// `config` instead of its own when given (mitcad#2695).
pub(crate) fn configure_json<K: Kernel>(
    doc: &Document<K>,
    component: &str,
    parameters: &BTreeMap<String, ValueInput>,
    config: Option<&str>,
) -> Result<Value, ApiError> {
    let uid = doc.component_ref(component)?;
    let mut value = doc.component_configure_json_in(uid, parameters, config)?;
    value["component"] = json!(uid);
    // Its threads that stay cosmetic, of the component as it is
    // (mitcad#7715): not known of values that are only tried.
    if parameters.is_empty() && config.is_none() {
        super::mounts::tell_cosmetic_threads(&mut value, doc.cosmetic_threads(uid)?);
    }
    Ok(value)
}
