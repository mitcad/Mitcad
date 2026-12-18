// SPDX-License-Identifier: MIT
//! Optimize Design (mitcad#5143, see `reference/app-and-agents.md`, "Optimize Design:
//! unused resources"): the query `unused_resources`, by
//! `Document::unused_resources`, and the command
//! `remove_unused_resources`, run by `Document::remove_unused_resources`.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, ResourceKind, ResourceRef};

/// An item of the command: its kind's key and its id.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ItemIn {
    kind: String,
    id: String,
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum UnusedResourcesCommand {
        "remove_unused_resources" => Remove {
            /// The items, one undo step for all of them.
            items: Vec<ItemIn>,
        },
    }
}

fn reference_json(item: &ResourceRef) -> Value {
    json!({"kind": item.kind.key(), "id": item.id})
}

/// The `unused_resources` query: the kinds with unused items, in their
/// order, each with its items and their total; the total of all.
pub(crate) fn query<K: Kernel>(doc: &Document<K>) -> Value {
    let unused = doc.unused_resources();
    let mut kinds = Vec::new();
    let mut total = 0;
    for kind in ResourceKind::ALL {
        let items: Vec<Value> = unused
            .iter()
            .filter(|item| item.kind == kind)
            .map(|item| {
                let mut value = json!({"id": item.id, "name": item.name, "bytes": item.bytes});
                if !item.freed_by.is_empty() {
                    value["freed_by"] = item.freed_by.iter().map(reference_json).collect();
                }
                value
            })
            .collect();
        if items.is_empty() {
            continue;
        }
        let bytes: u64 = unused
            .iter()
            .filter(|item| item.kind == kind)
            .map(|item| item.bytes)
            .sum();
        total += bytes;
        kinds.push(json!({"kind": kind.key(), "items": items, "bytes": bytes}));
    }
    json!({"kinds": kinds, "bytes": total})
}

/// Runs the command: the items removed and what they added to the file.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: UnusedResourcesCommand,
) -> Result<Value, ApiError> {
    let UnusedResourcesCommand::Remove { items } = command;
    let mut refs = Vec::with_capacity(items.len());
    for item in items {
        let kind = ResourceKind::from_key(item.kind.trim()).ok_or_else(|| {
            let kinds: Vec<&str> = ResourceKind::ALL.iter().map(|k| k.key()).collect();
            ApiError(format!(
                "There is no kind of unused item called {}: the kinds are {}.",
                item.kind,
                kinds.join(", ")
            ))
        })?;
        refs.push(ResourceRef { kind, id: item.id });
    }
    let removed = doc.remove_unused_resources(&refs)?;
    let listed: Vec<Value> = removed.removed.iter().map(reference_json).collect();
    Ok(json!({"removed": listed, "bytes": removed.bytes}))
}
