// SPDX-License-Identifier: MIT
//! What a design lets one choose, apart from the design (mitcad#6102): its
//! user parameters with their form properties, the tables they look values
//! up in and its configuration table, as a small design file of their own
//! without features. A component library keeps it for each of its designs
//! in its index file, so that the sizes, options and form fields of a
//! design are known without the design.
//!
//! Every reader of a design's options reads it as it reads the design
//! ([`super::load_state`]): the sizes, the rules, the allowed values and
//! the form are worked out from it, never kept as answers. A parameter of a
//! feature (`d3`) is left out unless something kept refers to it; then it
//! is a user parameter of the same expression and unit, without form
//! properties, as the feature that owned it is not there.

#[allow(unused_imports)]
use crate::ops::*;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};

use super::{FileError, load_state, v2};
use crate::document::DocState;

/// The fields of a design file kept, besides its parameters and features.
const KEPT: [&str; 7] = [
    "format",
    "version",
    "units",
    "tables",
    "configurations",
    "parameter_groups",
    "parameter_group_properties",
];

/// The fields kept of a parameter of a feature that something refers to.
const KEPT_OF_OWNED: [&str; 11] = [
    "name",
    "expression",
    "unit",
    "expression_units",
    "min",
    "max",
    "step",
    "strict",
    "values",
    "type",
    "linked",
];

/// What the design file `json` lets one choose, as a design file's JSON
/// (see the module); None for a design with nothing to choose: no user
/// parameter and no configuration table. A file this build does not read
/// is an error.
pub fn design_choices(json: &str) -> Result<Option<Value>, FileError> {
    let (state, _) = load_state(json)?;
    let kept = DocState {
        parameters: state.parameters,
        parameter_forms: state.parameter_forms,
        parameter_groups: state.parameter_groups,
        configurations: state.configurations,
        tables: state.tables,
        ..DocState::default()
    };
    let saved: Value =
        serde_json::from_str(&v2::save(&kept)).map_err(|e| FileError::Syntax(e.to_string()))?;
    let Value::Object(mut saved) = saved else {
        return Err(FileError::NotADesign);
    };
    let mut out = Map::new();
    for key in KEPT {
        if let Some(value) = saved.remove(key) {
            out.insert(key.to_owned(), value);
        }
    }
    // An empty table the file has is a table all the same.
    if has_table(json) && !out.contains_key("configurations") {
        out.insert("configurations".to_owned(), json!({}));
    }
    let parameters = match saved.remove("parameters") {
        Some(Value::Array(list)) => kept_parameters(list, &out),
        _ => Vec::new(),
    };
    if parameters.is_empty() && !out.contains_key("configurations") {
        return Ok(None);
    }
    out.insert("parameters".to_owned(), Value::Array(parameters));
    out.insert("features".to_owned(), json!([]));
    Ok(Some(Value::Object(out)))
}

/// Whether a design file has a configuration table, also an empty one.
fn has_table(json: &str) -> bool {
    #[derive(serde::Deserialize)]
    struct Head {
        #[serde(default)]
        configurations: Option<serde::de::IgnoredAny>,
    }
    serde_json::from_str::<Head>(json.trim_start_matches('\u{feff}'))
        .is_ok_and(|head| head.configurations.is_some())
}

/// The user parameters of a file's list, and those of features that they
/// or the `rest` kept refer to (by any word that is their name: one too
/// many does no harm), in the file's order.
fn kept_parameters(list: Vec<Value>, rest: &Map<String, Value>) -> Vec<Value> {
    let mut parameters: Vec<Map<String, Value>> = list
        .into_iter()
        .filter_map(|p| match p {
            Value::Object(p) => Some(p),
            _ => None,
        })
        .collect();
    let mut owned: BTreeMap<String, usize> = BTreeMap::new();
    let mut keep = BTreeSet::new();
    let mut words = BTreeSet::new();
    for (i, p) in parameters.iter_mut().enumerate() {
        // The value is worked out from the expression; no reader of the
        // choices shows the comment.
        p.remove("value");
        p.remove("comment");
        p.remove("id");
        // A linked design's parameter (mitcad#6566) is nothing to choose.
        if p.contains_key("owner") || p.contains_key("linked") {
            p.retain(|key, _| KEPT_OF_OWNED.contains(&key.as_str()));
            if let Some(name) = p.get("name").and_then(Value::as_str) {
                owned.insert(name.to_owned(), i);
            }
        } else {
            keep.insert(i);
            p.values().for_each(|value| add_words(value, &mut words));
        }
    }
    for value in rest.values() {
        add_words(value, &mut words);
    }
    while !words.is_empty() {
        let found: Vec<usize> = std::mem::take(&mut words)
            .iter()
            .filter_map(|word| owned.remove(word))
            .collect();
        for i in found {
            keep.insert(i);
            parameters[i]
                .values()
                .for_each(|value| add_words(value, &mut words));
        }
    }
    parameters
        .into_iter()
        .enumerate()
        .filter(|(i, _)| keep.contains(i))
        .map(|(_, p)| Value::Object(p))
        .collect()
}

/// The words of a value's texts and keys that may be parameters' names.
fn add_words(value: &Value, words: &mut BTreeSet<String>) {
    let mut add = |text: &str| {
        words.extend(
            text.split(|c: char| !c.is_alphanumeric() && c != '_')
                .filter(|word| !word.is_empty())
                .map(str::to_owned),
        );
    };
    match value {
        Value::String(text) => add(text),
        Value::Array(items) => items.iter().for_each(|item| add_words(item, words)),
        Value::Object(fields) => {
            for (key, field) in fields {
                add_words(&Value::String(key.clone()), words);
                add_words(field, words);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn design(parameters: Value, more: Value) -> String {
        let mut file = json!({"format": "mitcad", "version": 2,
            "units": {"length": "mm", "angle": "deg"}, "parameters": parameters,
            "features": [{"uid": "F1", "name": "Box1", "type": "box", "plane": "xy",
                          "corner": ["d1", "d2"], "length": "d3", "width": "d4", "height": "d5",
                          "operation": "new_body"}]});
        for (key, value) in more.as_object().unwrap() {
            file[key] = value.clone();
        }
        file.to_string()
    }

    /// The box's own parameters, the length by `length`.
    fn owned(length: &str) -> Vec<Value> {
        [("d1", "0 mm"), ("d2", "0 mm"), ("d3", length), ("d4", "20 mm"), ("d5", "d4 / 2")]
            .into_iter()
            .map(|(name, expression)| {
                json!({"name": name, "expression": expression, "unit": "mm", "owner": "F1"})
            })
            .collect()
    }

    fn names(choices: &Value) -> Vec<&str> {
        choices["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|p| p["name"].as_str())
            .collect()
    }

    #[test]
    fn the_choices_are_the_parameters_and_the_table_without_features() {
        let mut parameters = owned("Width");
        parameters.push(json!({"name": "Width", "expression": "40 mm", "unit": "mm",
            "comment": "Across", "published": true, "min": "10 mm", "max": "90 mm"}));
        let table = json!({"options": ["Width"], "default": "Wide", "rows": [
            {"name": "Narrow", "values": {"Width": "20 mm"}, "part_number": "N-20"},
            {"name": "Wide", "values": {"Width": "80 mm"}}]});
        let json = design(json!(parameters), json!({"configurations": table}));
        let choices = design_choices(&json).unwrap().expect("choices");
        assert_eq!(names(&choices), ["Width"], "{choices}");
        assert_eq!(choices["features"], json!([]));
        assert_eq!(choices["parameters"][0].get("comment"), None);
        assert_eq!(
            choices["configurations"]["rows"][0]["part_number"],
            json!("N-20")
        );
        // Read as the design is: the same table, options and form.
        let (whole, _) = load_state(&json).unwrap();
        let (read, warnings) = load_state(&choices.to_string()).unwrap();
        assert_eq!(warnings, Vec::<String>::new());
        assert_eq!(read.configurations, whole.configurations);
        assert_eq!(
            crate::part_options::options_json(&read, &BTreeMap::new()),
            crate::part_options::options_json(&whole, &BTreeMap::new())
        );
        assert_eq!(read.form(), whole.form());
        // The choices of the choices are the choices.
        assert_eq!(
            design_choices(&choices.to_string()).unwrap().as_ref(),
            Some(&choices)
        );
    }

    #[test]
    fn a_feature_s_parameter_is_kept_when_a_choice_refers_to_it() {
        let mut parameters = owned("40 mm");
        parameters.push(json!({"name": "Gap", "expression": "d5 + 1 mm", "unit": "mm"}));
        let json = design(json!(parameters), json!({}));
        let choices = design_choices(&json).unwrap().expect("choices");
        // d5 is named by Gap, d4 by d5; the others by nothing.
        assert_eq!(names(&choices), ["d4", "d5", "Gap"], "{choices}");
        let (read, _) = load_state(&choices.to_string()).unwrap();
        let gap = read.parameters.find("Gap").unwrap();
        assert_eq!(read.parameters.value(gap), Some(11.0));
    }

    #[test]
    fn a_design_without_parameters_of_its_own_has_nothing_to_choose() {
        assert_eq!(
            design_choices(&design(json!(owned("40 mm")), json!({}))).unwrap(),
            None
        );
        assert!(design_choices("{}").is_err());
    }
}
