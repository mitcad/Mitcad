// SPDX-License-Identifier: MIT
//! A command array's entries that only set parameters to plain values, run
//! with one rebuild (mitcad#7909), in both servers: `[L, W, H]` of a box
//! rebuilt every feature after the box once for each. The model's own
//! command `set_parameters_together` sets them, and says where they have to
//! run one by one (`reference/parameters.md`, "Several values with one
//! rebuild").

use serde_json::{Value, json};

use crate::array_refs::has_refs;

/// The fields of an entry of such a run: `as` names its result only.
const FIELDS: &[&str] = &["cmd", "name", "value", "expression", "as"];

/// The parameter an entry sets to a plain value, and that value: a number,
/// or a text the model reads. None for any other entry, and for one that
/// changes more of the parameter, refers to an earlier result or gives
/// both a value and an expression.
fn plain_value(entry: &Value) -> Option<(&str, &Value)> {
    let fields = entry.as_object()?;
    if entry["cmd"] != "set_parameter"
        || fields.keys().any(|key| !FIELDS.contains(&key.as_str()))
        || has_refs(entry)
    {
        return None;
    }
    let value = match (fields.get("value"), fields.get("expression")) {
        (Some(value), None) if value.is_number() || value.is_string() => value,
        (None, Some(text)) if text.is_string() => text,
        _ => return None,
    };
    Some((entry["name"].as_str()?, value))
}

/// The entries from `from` on that set a parameter each, no two the same
/// one: how many, and the command that sets them with one rebuild. None
/// for fewer than two.
pub fn parameter_run(entries: &[&Value], from: usize) -> Option<(usize, Value)> {
    let mut set: Vec<(&str, &Value)> = Vec::new();
    for entry in entries.iter().skip(from) {
        match plain_value(entry) {
            Some((name, value)) if set.iter().all(|(other, _)| *other != name) => {
                set.push((name, value));
            }
            _ => break,
        }
    }
    if set.len() < 2 {
        return None;
    }
    let values: Vec<Value> = set
        .iter()
        .map(|(name, value)| json!({"name": name, "value": value}))
        .collect();
    Some((
        set.len(),
        json!({"cmd": "set_parameters_together", "values": values}),
    ))
}

/// The entries' own results from the `answer` of that command: each the
/// parameters its value changed (`changed`), and how the design stands
/// after the one rebuild (`error`, `failed_features`). The rebuild itself
/// (`recomputed`, and the warnings and messages it gave) is the last
/// entry's; the others recomputed nothing. None where the model set
/// nothing, as they have to run one by one.
pub fn parameter_run_results(answer: &Value) -> Option<Vec<Value>> {
    if answer["together"] != true {
        return None;
    }
    let changed = answer["changed"].as_array()?;
    let mut whole = answer.clone();
    let fields = whole.as_object_mut()?;
    fields.remove("together");
    fields.remove("changed");
    let last = changed.len().checked_sub(1)?;
    Some(
        changed
            .iter()
            .enumerate()
            .map(|(i, names)| {
                let mut own = if i == last {
                    whole.clone()
                } else {
                    let mut own = json!({"recomputed": 0});
                    for key in ["error", "error_notice", "failed_features"] {
                        if let Some(value) = whole.get(key) {
                            own[key] = value.clone();
                        }
                    }
                    own
                };
                own["changed"] = names.clone();
                own
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_ends_at_the_first_entry_that_is_more_than_a_plain_value() {
        let set = |name: &str| json!({"cmd": "set_parameter", "name": name, "value": 5});
        let others = [
            json!({"cmd": "undo_nothing"}),
            json!({"cmd": "set_parameter", "name": "H", "value": 5, "comment": "high"}),
            json!({"cmd": "set_parameter", "name": "H", "value": {"ref": "a.height"}}),
            json!({"cmd": "set_parameter", "name": "H", "value": 5, "expression": "5"}),
            json!({"cmd": "set_parameter", "name": "H", "value": true}),
            set("L"),
        ];
        for other in others {
            let entries = [
                json!({"cmd": "set_parameter", "name": "L", "value": 60, "as": "first"}),
                json!({"cmd": "set_parameter", "name": "W", "expression": "55 mm"}),
                other.clone(),
                set("X"),
            ];
            let entries: Vec<&Value> = entries.iter().collect();
            let (count, command) = parameter_run(&entries, 0).expect("L and W");
            assert_eq!(count, 2, "{other}");
            assert_eq!(
                command["values"],
                json!([{"name": "L", "value": 60}, {"name": "W", "value": "55 mm"}])
            );
            assert_eq!(parameter_run(&entries, 3), None, "{other}");
        }
    }
}
