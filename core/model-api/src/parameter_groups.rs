// SPDX-License-Identifier: MIT
//! Groups of user parameters (mitcad#2180, `mitcad_model::parameter_groups`;
//! see `reference/parameters.md`, "Parameter groups"): the commands
//! `add_parameter_group`, `rename_parameter_group`, `delete_parameter_group`
//! and `set_parameter_group`, and the `parameter_groups` query; the form
//! properties of groups (mitcad#2691): `set_parameter_group_properties`
//! and `order_parameter_group`.
//! `add_parameter` and `set_parameter` take a `group` too, and the
//! `parameters` query gives each parameter's.

use mitcad_model_commands::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum GroupCommand {
        // A group, with the parents it lacks; it may hold no parameter.
        "add_parameter_group" => Add { group: String },
        // `new_group` is the whole new path.
        "rename_parameter_group" => Rename {
            group: String,
            new_group: String,
        },
        // Its parameters move to its parent group, never deleted.
        "delete_parameter_group" => Delete { group: String },
        // Parameters moved into a group in one undo step; "" takes them
        // out of their groups.
        "set_parameter_group" => Set {
            names: Vec<String>,
            #[serde(default)]
            group: String,
        },
        // A group's form properties (mitcad#2691, `parameter_forms.rs`):
        // null or "" clears one.
        "set_parameter_group_properties" => SetProperties {
            group: String,
            #[serde(default, deserialize_with = "super::limits::present")]
            label: Option<Value>,
            #[serde(default, deserialize_with = "super::limits::present")]
            help: Option<Value>,
            #[serde(default, deserialize_with = "super::limits::present")]
            icon: Option<Value>,
            #[serde(default)]
            collapsed: Option<bool>,
            #[serde(default, deserialize_with = "super::limits::present")]
            visible_when: Option<Value>,
            #[serde(default, deserialize_with = "super::limits::present")]
            published: Option<Value>,
            #[serde(default)]
            order: Option<Vec<String>>,
        },
        // A group's own parameters and/or subgroups in form order; ""
        // for the top level (mitcad#2691).
        "order_parameter_group" => Order {
            #[serde(default)]
            group: String,
            #[serde(default)]
            parameters: Option<Vec<String>>,
            #[serde(default)]
            subgroups: Option<Vec<String>>,
        },
    }
}

/// The `parameter_groups` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GroupsQuery {}

pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: GroupCommand,
) -> Result<Value, ApiError> {
    Ok(match command {
        GroupCommand::Add { group } => json!({"group": doc.add_parameter_group(&group)?}),
        GroupCommand::Rename { group, new_group } => {
            json!({"group": doc.rename_parameter_group(&group, &new_group)?})
        }
        GroupCommand::Delete { group } => {
            json!({"moved": doc.delete_parameter_group(&group)?})
        }
        GroupCommand::Set { names, group } => {
            json!({"group": doc.set_parameters_group(&names, &group)?})
        }
        GroupCommand::SetProperties {
            group,
            label,
            help,
            icon,
            collapsed,
            visible_when,
            published,
            order,
        } => {
            let edit = super::parameter_forms::group_edit(
                label.as_ref(),
                help.as_ref(),
                icon.as_ref(),
                collapsed,
                visible_when.as_ref(),
                published.as_ref(),
                order,
            )?;
            json!({"group": doc.set_parameter_group_properties(&group, &edit)?})
        }
        GroupCommand::Order {
            group,
            parameters,
            subgroups,
        } => {
            let path =
                doc.order_parameter_group(&group, parameters.as_deref(), subgroups.as_deref())?;
            json!({"group": path})
        }
    })
}

/// The `parameter_groups` query: every group with its path, its own name,
/// its parent (`""` at the top) and the names of the parameters in it
/// (not in its subgroups), a parent before its subgroups, in the order
/// the groups were made or put in (`order_parameter_group`). Each has its
/// form properties (mitcad#2691): `label`, `help`, `icon`, `collapsed`,
/// `visible_when`, `published` (its own flag or null) and `order` (its own
/// parameters in form order, as set); `order` beside `groups` is the top
/// level's.
pub(crate) fn groups_json<K: Kernel>(doc: &Document<K>) -> Value {
    use mitcad_model::parameter_forms::GroupProperties;
    use mitcad_model::parameter_groups::{group_name, parent_path};
    let groups = doc.parameter_groups();
    let parameters = doc.parameters();
    let none = GroupProperties::default();
    let order = |path: &str| -> Vec<String> {
        groups
            .properties(path)
            .unwrap_or(&none)
            .order
            .iter()
            .map(|id| parameters.name(*id))
            .collect()
    };
    let list: Vec<Value> = groups
        .paths()
        .iter()
        .map(|path| {
            let names: Vec<String> = groups
                .members_of(path)
                .into_iter()
                .map(|id| parameters.name(id))
                .collect();
            let g = groups.properties(path).unwrap_or(&none);
            json!({
                "path": path,
                "name": group_name(path),
                "parent": parent_path(path),
                "parameters": names,
                "label": g.label,
                "help": g.help,
                "icon": g.icon,
                "collapsed": g.collapsed,
                "visible_when": g.visible_when,
                "published": g.published,
                "order": order(path),
            })
        })
        .collect();
    json!({"groups": list, "order": order("")})
}
