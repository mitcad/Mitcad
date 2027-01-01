// SPDX-License-Identifier: MIT
//! A component's sizes as MitCad Cloud lists them on the component's page
//! (mitcad#8141; `ConfigTable` of the service's `api/openapi.yaml`): the
//! options, the closed table's other columns, the default row, and each row
//! with its values as the choosers of Insert from Library show them (a
//! text's text, a number in its parameter's unit). A row's value that is a
//! formula is evaluated in the row; the service never reads a design.

use mitcad_model::expr::{DEFAULT_DECIMALS, format_value};
use mitcad_model::internal::configurations::apply_values;
use serde_json::{Map, Value, json};

use super::api::options_state;
use super::index::DesignRead;
use super::manifest::ManifestComponent;

/// What the service takes of a table; one beyond it refuses the version.
const MAX_OPTIONS: usize = 16;
const MAX_COLUMNS: usize = 64;
const MAX_NAME: usize = 60;
const MAX_ROW_NAME: usize = 120;
const MAX_VALUE: usize = 200;

fn fits(text: &str, most: usize, what: &str) -> Result<(), String> {
    if text.chars().count() <= most {
        return Ok(());
    }
    Err(format!("{what} is longer than {most} characters"))
}

/// The table of `component`, whose design file is `design`; None for a
/// component with one size, and for one whose table lists no size. The
/// value of an option that the rows leave open is not in them: it is chosen
/// beside them. `Err`: why the table cannot be sent, in words.
pub fn size_table(component: &ManifestComponent, design: &[u8]) -> Result<Option<Value>, String> {
    let read = DesignRead::of(design).ok_or("its design cannot be read")?;
    let state = read.state().ok_or("its design cannot be read")?;
    let state = options_state(state, component);
    let table = &state.configurations;
    let Some(default) = table.default_row() else {
        return Ok(None);
    };
    let chosen_freely = if table.closed {
        !table.open.is_empty()
    } else {
        !table.options.is_empty()
    };
    if table.rows.len() < 2 && !chosen_freely {
        return Ok(None);
    }
    let columns: Vec<&String> = table
        .parameters
        .iter()
        .filter(|name| !table.is_option(name))
        .collect();
    if table.options.len() > MAX_OPTIONS {
        return Err(format!("its table has more than {MAX_OPTIONS} options"));
    }
    if columns.len() > MAX_COLUMNS {
        return Err(format!("its table has more than {MAX_COLUMNS} columns"));
    }
    for name in table.options.iter().chain(columns.iter().copied()) {
        fits(name, MAX_NAME, "the name of a column")?;
    }
    let mut rows = Vec::with_capacity(table.rows.len());
    for row in &table.rows {
        fits(&row.name, MAX_ROW_NAME, "the name of a size")?;
        let mut parameters = state.parameters.clone();
        apply_values(&mut parameters, row).map_err(|e| format!("{}: {e}", row.name))?;
        let mut values = Map::new();
        let set = table.options.iter().filter(|name| !table.is_open(name));
        for name in set.chain(columns.iter().copied()) {
            let parameter = parameters
                .find(name)
                .and_then(|id| parameters.get(id))
                .ok_or_else(|| format!("parameter {name} does not exist"))?;
            let text = match parameter.text() {
                Some(text) => text.to_owned(),
                None => format_value(parameter.value(), parameter.unit(), DEFAULT_DECIMALS),
            };
            fits(&text, MAX_VALUE, "a value of its table")?;
            values.insert(name.clone(), json!(text));
        }
        rows.push(json!({"name": row.name, "values": values}));
    }
    Ok(Some(json!({
        "options": table.options,
        "columns": columns,
        "default": default.name,
        "rows": rows,
    })))
}
