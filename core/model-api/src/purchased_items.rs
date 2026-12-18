// SPDX-License-Identifier: MIT
//! Purchased items of a design (mitcad#2913, `mitcad_model::PurchasedItem`;
//! see `reference/linked-designs.md`, "Purchased items of a design"): the commands
//! `add_purchased_item`, `edit_purchased_item` and
//! `remove_purchased_item`, and the `purchased_items` query. The parts
//! list's rows of them are the purchased rows of `bearings.rs`.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use crate::prelude::*;
use mitcad_model::ids::ComponentUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, EvaluatedItem, PurchasedItem, PurchasedItemEdit};

/// An expression in a command: a text, or a number written as one.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum Expression {
    Number(f64),
    Text(String),
}

impl Expression {
    fn text(self) -> String {
        match self {
            Self::Number(number) => number.to_string(),
            Self::Text(text) => text,
        }
    }
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum PurchasedItemCommand {
        "add_purchased_item" => Add {
            designation: String,
            /// A count: an expression of the design's parameters.
            quantity: Expression,
            /// A length: an expression of the design's parameters.
            #[serde(default)]
            length: Option<Expression>,
            #[serde(default)]
            supplier: String,
            #[serde(default)]
            part_number: String,
            #[serde(default)]
            supplier_url: String,
        },
        // What is left out stays; an empty length removes it.
        "edit_purchased_item" => Edit {
            designation: String,
            #[serde(default)]
            new_designation: Option<String>,
            #[serde(default)]
            quantity: Option<Expression>,
            #[serde(default)]
            length: Option<Expression>,
            #[serde(default)]
            supplier: Option<String>,
            #[serde(default)]
            part_number: Option<String>,
            #[serde(default)]
            supplier_url: Option<String>,
        },
        "remove_purchased_item" => Remove { designation: String },
    }
}

fn failed(error: mitcad_model::ModelError) -> ApiError {
    ApiError(error.to_string())
}

/// An item as the commands answer and the query lists it: as written,
/// with what the parameters give (`value`: `quantity`, `length` in mm or
/// null) or why they give nothing (`error`).
fn item_json(item: &PurchasedItem, value: &Result<mitcad_model::PurchasedRow, String>) -> Value {
    let (value, error) = match value {
        Ok(row) => (
            json!({"quantity": row.quantity, "length": row.length}),
            Value::Null,
        ),
        Err(error) => (Value::Null, json!(error)),
    };
    json!({
        "designation": item.designation,
        "quantity": item.quantity,
        "length": item.length,
        "supplier": item.supplier,
        "part_number": item.part_number,
        "supplier_url": item.supplier_url,
        "value": value,
        "error": error,
    })
}

/// A design's own item as the commands answer it, worked out with its
/// parameters.
fn own_item_json<K: Kernel>(doc: &Document<K>, item: &PurchasedItem) -> Value {
    item_json(item, &item.evaluate(doc.parameters()))
}

pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: PurchasedItemCommand,
) -> Result<Value, ApiError> {
    Ok(match command {
        PurchasedItemCommand::Add {
            designation,
            quantity,
            length,
            supplier,
            part_number,
            supplier_url,
        } => {
            let item = doc
                .add_purchased_item(PurchasedItem {
                    designation,
                    quantity: quantity.text(),
                    length: length.map(Expression::text),
                    supplier,
                    part_number,
                    supplier_url,
                })
                .map_err(failed)?;
            own_item_json(doc, &item)
        }
        PurchasedItemCommand::Edit {
            designation,
            new_designation,
            quantity,
            length,
            supplier,
            part_number,
            supplier_url,
        } => {
            let item = doc
                .edit_purchased_item(
                    &designation,
                    PurchasedItemEdit {
                        designation: new_designation,
                        quantity: quantity.map(Expression::text),
                        length: length.map(Expression::text),
                        supplier,
                        part_number,
                        supplier_url,
                    },
                )
                .map_err(failed)?;
            own_item_json(doc, &item)
        }
        PurchasedItemCommand::Remove { designation } => {
            doc.remove_purchased_item(&designation).map_err(failed)?;
            json!({"designation": designation.trim()})
        }
    })
}

/// The `purchased_items` query: the design's own items (the root's), or
/// with `component` those of a component made from a design with options
/// as its options give them; each as written, with what it gives or why
/// it gives nothing.
pub(crate) fn items_json<K: Kernel>(
    doc: &Document<K>,
    component: Option<&str>,
) -> Result<Value, ApiError> {
    let uid = match component.map(str::trim).filter(|c| !c.is_empty()) {
        Some(text) => doc.component_ref(text)?,
        None => ComponentUid::ROOT,
    };
    let items: Vec<EvaluatedItem> = doc.purchased_items_of(uid).ok_or_else(|| {
        ApiError(format!(
            "{} has no purchased items of its own: the design has them, and the components \
             inserted from a design that has them",
            doc.assembly().name(uid)
        ))
    })?;
    let items: Vec<Value> = items
        .iter()
        .map(|(item, value)| item_json(item, value))
        .collect();
    Ok(json!({"component": uid, "items": items}))
}
