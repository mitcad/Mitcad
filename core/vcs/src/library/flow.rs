// SPDX-License-Identifier: MIT
//! The flow data of a library's designs (mitcad#7193): `library check`
//! looks at them in every row (`mitcad_model::flow_data::check`) and prints
//! each path's drop at 1 m/s, and the index says which laws a component has
//! and whether all its paths are known. The format is in
//! `docs/libraries.md`, *Flow data*.

use std::collections::BTreeMap;

use mitcad_model::DocState;
use mitcad_model::flow_data::check::{RowFindings, check_design, summary};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::manifest::Problems;

/// The flow data of a design as the index keeps them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexedFlow {
    /// It has flow data.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub any: bool,
    /// The kinds of the laws in them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub laws: Vec<String>,
    /// Every path's loss is known, in every row.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub all_known: bool,
}

impl IndexedFlow {
    pub(super) fn of(state: &DocState) -> Self {
        summary(state)
            .map(|(laws, all_known)| Self {
                any: true,
                laws,
                all_known,
            })
            .unwrap_or_default()
    }

    /// As the lists of libraries give it: null for a component without flow
    /// data.
    pub(super) fn json(&self) -> Value {
        if self.any {
            json!({"laws": self.laws, "all_known": self.all_known})
        } else {
            Value::Null
        }
    }
}

/// How many rows a message names; it counts the rest.
const ROWS_NAMED: usize = 5;

/// Each text once, with the rows it is of when it is not of all.
fn by_text<'a>(
    rows: &'a [RowFindings],
    texts: impl Fn(&'a RowFindings) -> &'a Vec<String>,
) -> Vec<String> {
    let all: Vec<&str> = {
        let mut names: Vec<&str> = rows.iter().filter_map(|r| r.row.as_deref()).collect();
        names.dedup();
        names
    };
    let mut order: Vec<String> = Vec::new();
    let mut found: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for row in rows {
        for text in texts(row) {
            let text = match &row.component {
                Some(component) => format!("{component}, {text}"),
                None => text.clone(),
            };
            if !found.contains_key(&text) {
                order.push(text.clone());
            }
            found.entry(text).or_default().extend(row.row.as_deref());
        }
    }
    order
        .into_iter()
        .map(|text| {
            let of = &found[&text];
            if of.len() == all.len() {
                return text;
            }
            let named = of.iter().take(ROWS_NAMED).copied().collect::<Vec<_>>();
            let named = named.join(", ");
            match of.len().saturating_sub(ROWS_NAMED) {
                0 => format!("{text} (in {named})"),
                1 => format!("{text} (in {named} and one more row)"),
                plural_count => format!("{text} (in {named} and {plural_count} more rows)"),
            }
        })
        .collect()
}

/// What the check says of the flow data of the component `id`'s design.
pub(super) fn check(id: &str, text: &str, out: &mut Problems) {
    // Looked at only where there are any: a design's state is read for it.
    if !text.contains("\"flow\"") {
        return;
    }
    let Ok((state, _)) = mitcad_model::file::load_state(text) else {
        // Its errors are the check's already.
        return;
    };
    let rows = check_design(&state);
    for error in by_text(&rows, |row| &row.findings.errors) {
        out.error(format!("{id}: flow data: {error}"));
    }
    for warning in by_text(&rows, |row| &row.findings.warnings) {
        out.warn(format!("{id}: flow data: {warning}"));
    }
    for row in &rows {
        let name = row.row.as_ref().map(|r| format!(" {r}"));
        let component = row.component.as_ref().map(|c| format!(", {c}"));
        for drop in &row.findings.drops {
            out.drops.push(format!(
                "{id}{}{}: {drop}",
                name.as_deref().unwrap_or_default(),
                component.as_deref().unwrap_or_default()
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use mitcad_model::flow_data::check::FlowFindings;

    use super::*;

    #[test]
    fn a_text_is_said_once_with_the_rows_it_is_of() {
        let row = |name: &str, errors: &[&str]| RowFindings {
            row: Some(name.to_owned()),
            component: None,
            findings: FlowFindings {
                errors: errors.iter().map(|e| (*e).to_owned()).collect(),
                ..FlowFindings::default()
            },
        };
        let rows = [row("DN15", &["a", "b"]), row("DN20", &["a"])];
        assert_eq!(by_text(&rows, |r| &r.findings.errors), ["a", "b (in DN15)"]);

        // Five rows are named and the rest counted.
        let rows = [
            row("R1", &["six", "seven"]),
            row("R2", &["six", "seven"]),
            row("R3", &["six", "seven"]),
            row("R4", &["six", "seven"]),
            row("R5", &["six", "seven"]),
            row("R6", &["six", "seven"]),
            row("R7", &["seven"]),
            row("R8", &[]),
        ];
        assert_eq!(
            by_text(&rows, |r| &r.findings.errors),
            [
                "six (in R1, R2, R3, R4, R5 and one more row)",
                "seven (in R1, R2, R3, R4, R5 and 2 more rows)"
            ]
        );
    }
}
