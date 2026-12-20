// SPDX-License-Identifier: MIT
//! Display States (mitcad#5530, see `reference/app-and-agents.md`,
//! "Display States"): the commands `add_display_state`,
//! `apply_display_state`, `rename_display_state` and
//! `delete_display_state`, run by the document's methods of the same names,
//! and the `display_states` query; and View › Show's kinds as the
//! `document` query and the states answer them (`show`).

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, HiddenKinds, SavedDisplay, ShowKind};

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DisplayStateCommand {
        "add_display_state" => Add {
            /// The next free `DisplayState<n>` when left out.
            #[serde(default)]
            name: String,
            /// Replace a state of the same name instead of refusing.
            #[serde(default)]
            replace: bool,
        },
        "apply_display_state" => Apply {
            name: String,
        },
        "rename_display_state" => Rename {
            name: String,
            new_name: String,
        },
        "delete_display_state" => Delete {
            name: String,
        },
    }
}

/// Runs a Display State command: `name` for an added one, else nothing.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DisplayStateCommand,
) -> Result<Value, ApiError> {
    Ok(match command {
        DisplayStateCommand::Add { name, replace } => {
            json!({"name": doc.add_display_state(&name, replace)?})
        }
        DisplayStateCommand::Apply { name } => {
            doc.apply_display_state(&name)?;
            json!({})
        }
        DisplayStateCommand::Rename { name, new_name } => {
            doc.rename_display_state(&name, &new_name)?;
            json!({})
        }
        DisplayStateCommand::Delete { name } => {
            // The render shots and drawing views that show by it keep its
            // name and show the design's display (mitcad#5538): said.
            let users = doc.display_state_users(&name);
            doc.delete_display_state(&name)?;
            let mut out = json!({});
            if !users.shots.is_empty() || !users.drawing_views.is_empty() {
                out["shots"] = json!(users.shots);
                out["drawing_views"] = users
                    .drawing_views
                    .iter()
                    .map(|(drawing, view)| json!({"drawing": drawing, "view": view}))
                    .collect();
                // One whole sentence (mitcad#1284): the lists say which.
                out["warnings"] = json!([
                    "render shots or drawing views used the deleted display state: they \
                     show what the design shows until another display state is chosen for them"
                ]);
            }
            out
        }
    })
}

/// View › Show's kinds as shown (`true`) or hidden, every kind and group by
/// its key; a group (`construction`, `sketches`) is shown while every kind
/// of it is.
pub(crate) fn show_json(hidden: &HiddenKinds) -> Value {
    let mut show = Map::new();
    for kind in ShowKind::ALL {
        let shown = kind.kinds().iter().all(|k| !hidden.hides(*k));
        show.insert(kind.key().to_owned(), json!(shown));
    }
    Value::Object(show)
}

/// The kinds hidden in occurrences and below them, by path, as
/// [`show_json`]; only the paths that lead to an occurrence.
pub(crate) fn scoped_json<'a, K: Kernel>(
    doc: &Document<K>,
    scoped: impl IntoIterator<Item = (&'a String, &'a HiddenKinds)>,
) -> Value {
    let assembly = doc.assembly();
    let mut out = Map::new();
    for (path, hidden) in scoped {
        if assembly.find_path(path).is_some_and(|p| !p.is_empty()) {
            out.insert(path.clone(), show_json(hidden));
        }
    }
    Value::Object(out)
}

fn state_json<K: Kernel>(doc: &Document<K>, saved: &SavedDisplay) -> Value {
    let mut value = json!({
        "name": saved.name,
        "origin": saved.origin,
        "isolated": saved.isolated,
        "show": show_json(&saved.hidden),
        "features": saved.features,
        "bodies": saved.bodies,
        "occurrences": saved.occurrences,
    });
    if !saved.scoped.is_empty() {
        value["scoped"] = scoped_json(doc, &saved.scoped);
    }
    if !saved.folders.is_empty() {
        value["folders"] = json!(saved.folders);
    }
    // The named views that bring it with their cameras.
    let views: Vec<&str> = doc
        .named_views()
        .iter()
        .filter(|v| v.display_state.as_deref() == Some(saved.name.as_str()))
        .map(|v| v.name.as_str())
        .collect();
    if !views.is_empty() {
        value["named_views"] = json!(views);
    }
    // The render shots and drawing views that show by it (mitcad#5538).
    let users = doc.display_state_users(&saved.name);
    if !users.shots.is_empty() {
        value["shots"] = json!(users.shots);
    }
    if !users.drawing_views.is_empty() {
        value["drawing_views"] = users
            .drawing_views
            .iter()
            .map(|(drawing, view)| json!({"drawing": drawing, "view": view}))
            .collect();
    }
    value
}

/// The `display_states` query: the states in the order they were saved.
pub(crate) fn query<K: Kernel>(doc: &Document<K>) -> Value {
    Value::Array(
        doc.display_states()
            .iter()
            .map(|saved| state_json(doc, saved))
            .collect(),
    )
}
