// SPDX-License-Identifier: MIT
//! Commands and queries of configuration tables and library parts
//! (mitcad#64, mitcad#63; `reference/assemblies.md`, "Libraries and configurations").
//! Inserting a library part is `insert_component` with `library`
//! (`components.rs`).

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use super::prelude::*;
use mitcad_model::configurations::{ConfigurationRule, Configurations};
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, LibraryChange, LibraryPart};
use mitcad_model_build::prelude::*;

/// Only the physical Material column is contextual. Explicitly qualified
/// user/library properties keep their existing stored-value semantics.
pub(super) fn physical_material_column(key: &str) -> bool {
    let (set, key) = match key.rsplit_once('/') {
        Some((set, key)) => (Some(set.trim()), key.trim()),
        None => (None, key.trim()),
    };
    key.eq_ignore_ascii_case("Material")
        && set.is_none_or(|set| set.eq_ignore_ascii_case("Computed"))
}

/// A library part in `insert_component`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LibraryInput {
    /// The library's id.
    id: String,
    #[serde(default)]
    url: String,
    /// A commit or a tag; left out, the newest version on this computer
    /// (mitcad#2691), whose commit is recorded.
    #[serde(default)]
    rev: String,
    component: String,
    #[serde(default)]
    config: Option<String>,
    /// The standard the part is named by when its row names several
    /// (mitcad#949, the Standard filter's: `DIN 912`).
    #[serde(default)]
    standard: String,
    /// One part of a library design of several parts (mitcad#2909): its
    /// id in the manifest's `parts`; every part when left out.
    #[serde(default)]
    part: Option<String>,
}

impl LibraryInput {
    pub(crate) fn part(self) -> LibraryPart {
        LibraryPart {
            library: self.id,
            url: self.url,
            rev: self.rev,
            component: self.component,
            config: self.config,
            standard: self.standard,
            part: self.part,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ChangeInput {
    #[serde(default)]
    component: Option<String>,
    /// A BUILD library source instead of a component (mitcad#375).
    #[serde(default)]
    source: Option<mitcad_model_build::SourceId>,
    #[serde(default)]
    rev: Option<String>,
    #[serde(default)]
    config: Option<String>,
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum LibraryCommand {
        /// The design's configuration table; null or an empty table removes
        /// it.
        "set_configurations" => SetConfigurations {
            #[serde(default)]
            configurations: Option<Configurations>,
        },
        "apply_configuration" => ApplyConfiguration {
            name: String,
        },
        /// Linked library parts to other versions or rows, one undo step.
        "update_library_parts" => UpdateLibraryParts {
            changes: Vec<ChangeInput>,
        },
        /// Option values chosen, with the cascade of the rules (mitcad#797,
        /// `configurations.rs`).
        "configure" => Configure {
            values: serde_json::Map<String, Value>,
        },
        /// One configuration row per key of a table column, setting an
        /// option to it (mitcad#806); `columns`, other columns of the
        /// table, become the closed table's parameter columns (mitcad#1044).
        "generate_configuration_rows" => GenerateConfigurationRows {
            table: String,
            column: String,
            option: String,
            #[serde(default)]
            columns: Vec<String>,
        },
    }
}

/// What the `parts_list` query adds to its rows when asked.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct RowExtras {
    /// `order_parts` (mitcad#6166, `order_list.rs`).
    pub order: bool,
    /// `equal_parts` (mitcad#7323, [`add_equal_parts`]).
    pub equal_parts: bool,
}

/// The document's methods of this module used across the model, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
pub(crate) trait LibrariesCrateOps<K: Kernel> {
    fn run_library_command(&mut self, command: LibraryCommand) -> Result<Value, ApiError>;

    /// The `configurations` query: the table, the values of each selector,
    /// the row the parameters have now and what is wrong with the table,
    /// the rules' problems with their places (mitcad#1064); with `rules`,
    /// all of it for the table with those rules instead of its own.
    fn configurations_json(&self, rules: Option<Vec<ConfigurationRule>>) -> Value;

    /// The `library_parts` query: the components that came from
    /// libraries.
    fn library_parts_json(&self) -> Value;

    /// The `parts_list` query (a bill of materials).
    fn parts_list_json(&self) -> Value;

    /// The `parts_list` query with columns of property values (mitcad#496):
    /// each row's `properties` has the text of each key (`Key` or
    /// `Set/Key`) the component has, stored, from its library or computed.
    fn parts_list_with(&self, keys: &[String]) -> Value;
    /// The `parts_list` query's rows, each with the `extras` asked for.
    fn bom_list_with(&self, keys: &[String], group_identical: bool, extras: RowExtras) -> Value;

    /// The `parts_list` query's structured or parts-only view
    /// (mitcad#1985): each row as the list's, with its `level`, `item`
    /// (none for a Reference), `quantity` (in its parent, or in the whole
    /// design; 0 for a Reference), `placed`, `bom_structure`, `mass` and
    /// `volume` of one; and the `totals`. With `group_identical` the rows
    /// of equal parts are combined (mitcad#2215), each with the
    /// `group_names` of the rows it holds, as the list's; the `extras` as
    /// the list's.
    fn bom_view_with(
        &self,
        keys: &[String],
        view: mitcad_model::BomView,
        group_identical: bool,
        extras: RowExtras,
    ) -> Value;

    /// The `library_usage` query (mitcad#418, mitcad#518): the library parts
    /// the design uses, BUILD sources and inserted library components
    /// alike, one entry per library and component (whatever its version)
    /// with how many times the design places it, in the order the parts
    /// list has them, and `rows`: the same count per configuration row
    /// (the row each use was placed in, in the order they first appear).
    /// Uses placed without a row (the default row) are in `count` only.
    /// Parts placed nowhere are left out.
    fn library_usage_json(&self) -> Value;
}

impl<K: Kernel> LibrariesCrateOps<K> for Document<K> {
    fn run_library_command(&mut self, command: LibraryCommand) -> Result<Value, ApiError> {
        Ok(match command {
            LibraryCommand::SetConfigurations { configurations } => {
                let set = self.set_configurations(configurations.unwrap_or_default())?;
                json!({
                    "rows": self.configurations().rows.len(),
                    "options": set.options,
                    "added": set.added,
                    "warnings": set.warnings,
                })
            }
            LibraryCommand::ApplyConfiguration { name } => {
                let changed = self.apply_configuration(&name)?;
                json!({
                    "changed": changed,
                    "moves": super::configurations::moves_json(self.configuration_moves()),
                })
            }
            LibraryCommand::Configure { values } => self.configure_command(&values)?,
            LibraryCommand::GenerateConfigurationRows {
                table,
                column,
                option,
                columns,
            } => {
                let generated =
                    self.generate_configuration_rows(&table, &column, &option, &columns)?;
                let created: Vec<&str> =
                    generated.created.iter().map(|p| p.name.as_str()).collect();
                json!({
                    "rows": generated.rows,
                    "added": generated.added,
                    "updated": generated.updated,
                    "created": created,
                    "moves": super::configurations::moves_json(self.configuration_moves()),
                })
            }
            LibraryCommand::UpdateLibraryParts { changes } => {
                // BUILD's library sources (mitcad#375).
                if changes.iter().any(|c| c.source.is_some()) {
                    let mut sources = Vec::new();
                    for c in changes {
                        let (Some(source), None, None) = (c.source, &c.component, &c.config) else {
                            return Err(ApiError(
                                "a change names a source or a component; a source's rows are its \
                                 parts' own (build_edit's config)"
                                    .to_owned(),
                            ));
                        };
                        sources.push((source, c.rev));
                    }
                    let lines = self.update_library_sources(&sources)?;
                    return Ok(json!({"changes": lines}));
                }
                let changes = changes
                    .into_iter()
                    .map(|c| {
                        let component = c
                            .component
                            .as_deref()
                            .ok_or_else(|| ApiError("a change names its component".to_owned()))?;
                        Ok(LibraryChange {
                            component: self.component_ref(component)?,
                            rev: c.rev,
                            config: c.config,
                        })
                    })
                    .collect::<Result<Vec<_>, ApiError>>()?;
                let lines = self.update_library_parts(&changes)?;
                json!({"changes": lines})
            }
        })
    }

    fn configurations_json(&self, rules: Option<Vec<ConfigurationRule>>) -> Value {
        let tried;
        let table = match rules {
            Some(rules) => {
                tried = Configurations {
                    rules,
                    ..self.configurations().clone()
                };
                &tried
            }
            None => self.configurations(),
        };
        let parameters = self.parameters();
        let rule_problems: Vec<Value> = table
            .placed_rule_problems(parameters)
            .into_iter()
            .map(|p| {
                json!({
                    "index": p.index,
                    "rule": p.rule,
                    "place": p.place,
                    "level": if p.warning { "warning" } else { "error" },
                    "message": p.message,
                })
            })
            .collect();
        json!({
            "configurations": if table.is_empty() { Value::Null } else { json!(table) },
            "selector_values": table.selector_values(),
            "current": table.current(parameters).map(|row| row.name.clone()),
            "problems": table.problems(parameters),
            "rule_problems": rule_problems,
        })
    }

    fn library_parts_json(&self) -> Value {
        let a = self.live_assembly();
        let parts: Vec<Value> = a
            .components
            .iter()
            .filter_map(|c| {
                let library = c.library.as_ref()?;
                let mut part = json!({
                    "component": c.uid,
                    "name": c.name,
                    "linked": c.link.is_some(),
                    "occurrences": a.occurrences_of(c.uid).count(),
                    "library": library,
                    "version": library.version_text(),
                });
                // Inserted with options (mitcad#801).
                if let Some(options) = super::component_options::options_json(self, c.uid) {
                    part["options"] = options;
                }
                Some(part)
            })
            .collect();
        let mut parts = parts;
        // BUILD's library sources (mitcad#375), with the derived parts
        // made from them. A section of a sketch of the design (mitcad#5762)
        // is no library's part: `build_parts` names it (`section`).
        for source in self
            .state()
            .library_sources
            .iter()
            .filter(|s| s.section.is_none())
        {
            let mut uses: Vec<mitcad_model::ids::FeatureUid> = self
                .features()
                .filter(|f| matches!(&f.def, mitcad_model::features::FeatureDef::DerivedPart(d) if d.source == source.id))
                .map(|f| f.uid)
                .collect();
            // The base features of designs linked with their components in
            // options of this source (mitcad#2695).
            uses.extend(a.components.iter().filter_map(|c| {
                let link = c.link.as_ref()?;
                let options = link.tree.as_ref()?.options.as_ref()?;
                (options.source == source.id).then_some(link.feature)
            }));
            let l = &source.library;
            parts.push(json!({
                "source": source.id,
                "component": null,
                "name": source.label(),
                "library": l,
                "url": mitcad_model::library::shown_url(&l.url),
                "rev": l.rev,
                "label": l.label,
                "designation": l.designation,
                "build": source.build,
                "supplier": source.supplier,
                "part_number": source.part_number,
                "supplier_url": source.supplier_url,
                "config": null,
                "version": l.version_text(),
                "uses": uses,
            }));
        }
        json!({"parts": parts})
    }

    fn parts_list_json(&self) -> Value {
        self.parts_list_with(&[])
    }

    fn parts_list_with(&self, keys: &[String]) -> Value {
        let list = self.parts_list();
        // The parts to buy for printable bearings (mitcad#577) follow.
        let purchased = self.purchased_rows(&list);
        let drives = super::gear_drives::drive_members(self);
        let mut rows: Vec<Value> = list
            .into_iter()
            .map(|row| {
                let library = row.library.as_ref();
                let license =
                    library.and_then(|l| mitcad_model::library::listed_license(&l.license));
                let mut value = json!({
                    "component": row.component,
                    "name": row.name,
                    "designation": row.designation,
                    "quantity": row.quantity,
                    "linked": row.linked,
                    "library": library.map(|l| l.library.clone()),
                    "version": library.map(|l| l.version_text()),
                    "config": library.and_then(|l| l.config.clone()),
                    // None for a component of MitCad's own libraries, which
                    // asks nothing of the design (mitcad#6936); the
                    // component's record keeps it.
                    "license": license,
                    // The licence as the lists name it (mitcad#6093).
                    "license_name": license.map(mitcad_model::library::license_name),
                    "authors": library.map(|l| l.authors.clone()),
                    "url": library.map(|l| mitcad_model::library::shown_url(&l.url)),
                    "supplier": row.supplier,
                    "part_number": row.part_number,
                    "supplier_url": row.supplier_url,
                    // The suppliers' articles of its row (mitcad#949), and
                    // as the parts list's column.
                    "supplier_parts": row.supplier_parts,
                    "supplier_parts_text":
                        mitcad_model::library::supplier_parts_text(&row.supplier_parts),
                });
                // One with other values than its row sets (mitcad#8163).
                if let Some(modified) = &row.modified {
                    value["modified"] = json!({"from": modified.from, "values": modified.values});
                }
                // A component with options (mitcad#801).
                if let Some(options) = super::component_options::options_json(self, row.component) {
                    value["options"] = options;
                }
                // Its form and origin (mitcad#1980) and its BOM Structure
                // (mitcad#1985).
                value["kind"] = json!(self.component_kind(row.component, Some(&row)).as_str());
                value["bom_structure"] =
                    json!(self.bom_structure(row.component, Some(&row)).as_str());
                // How it is made (mitcad#7292); null for a purchased or
                // reference one, and where the design does not say.
                value["manufacturing_method"] =
                    method_json(self.manufacturing_method(row.component, Some(&row)));
                // A gear drive's member or housing (mitcad#2827): the
                // drive's component it is placed in.
                if let Some((frame, name)) = drives.get(&row.component) {
                    value["gear_drive"] = json!({"component": frame, "name": name});
                }
                if !keys.is_empty() {
                    let mut properties = serde_json::Map::new();
                    for key in keys {
                        let text = self.component_property_text(row.component, &row, key);
                        properties.insert(key.clone(), json!(text));
                    }
                    value["properties"] = Value::Object(properties);
                    // The same without thousands separators while the
                    // design groups digits (mitcad#4791): what the CSV
                    // export writes.
                    if self.thousands_separator() {
                        let plain: serde_json::Map<String, Value> = keys
                            .iter()
                            .map(|key| {
                                let text =
                                    self.component_property_text_plain(row.component, &row, key);
                                (key.clone(), json!(text))
                            })
                            .collect();
                        value["properties_plain"] = Value::Object(plain);
                    }
                }
                value
            })
            .collect();
        for mut row in purchased {
            if !keys.is_empty() {
                let none: serde_json::Map<String, Value> =
                    keys.iter().map(|k| (k.clone(), Value::Null)).collect();
                row["properties"] = Value::Object(none);
            }
            rows.push(row);
        }
        json!({"rows": rows})
    }

    fn bom_list_with(&self, keys: &[String], group_identical: bool, extras: RowExtras) -> Value {
        let RowExtras { order, equal_parts } = extras;
        let equal = equal_parts.then(|| self.equal_library_parts());
        let legacy = self.parts_list_with(keys);
        let ordered = if order { self.parts_list() } else { Vec::new() };
        let codes = if order {
            super::order_list::ordered_codes(self)
        } else {
            std::collections::BTreeMap::new()
        };
        let mut rows = Vec::new();
        for row in self.bom_rows(group_identical) {
            let mut value = legacy["rows"]
                .as_array()
                .and_then(|rows| {
                    rows.iter().find(|r| {
                        r["component"] == json!(row.part.component) && r["purchased"] != true
                    })
                })
                .cloned()
                .unwrap_or_else(|| json!({"component": row.part.component}));
            value["name"] = json!(row.part.name);
            value["designation"] = json!(row.part.designation);
            value["quantity"] = json!(row.part.quantity);
            value["body"] = json!(row.body);
            value["group_names"] = json!(row.names);
            // A body listed on its own: its own Part number, Supplier and
            // properties (mitcad#3538).
            if let Some(body) = row.body {
                value["part_number"] = json!(row.part.part_number);
                value["supplier"] = json!(row.part.supplier);
                add_body_values(self, &mut value, body, keys);
            }
            // A row of one body says that body's kind; a row of bodies of
            // no listed component its component's (mitcad#1980).
            if let Some(body) = row.body {
                value["kind"] = json!(self.body_kind(body).as_str());
            }
            if value["kind"].is_null() {
                value["kind"] = json!(self.component_kind(row.part.component, None).as_str());
            }
            if value["bom_structure"].is_null() {
                value["bom_structure"] =
                    json!(self.bom_structure(row.part.component, None).as_str());
            }
            if value["manufacturing_method"].is_null() {
                value["manufacturing_method"] =
                    method_json(self.manufacturing_method(row.part.component, None));
            }
            // A Flex item's row says how much of what (mitcad#1713): its
            // routed length, and the type it was copied from.
            if let Some(flex) = self.flex_length_of_row(row.part.component, row.body) {
                value["flex"] = json!(flex.feature);
                value["length"] = json!(flex.length);
                if let Some(id) = &flex.type_id {
                    value["flex_type"] = json!(id);
                }
            }
            if !row.materials.is_empty() {
                let material = row
                    .materials
                    .iter()
                    .filter_map(|id| self.material(id))
                    .map(|material| material.name.clone())
                    .collect::<Vec<_>>()
                    .join(", ");
                for key in keys.iter().filter(|key| physical_material_column(key)) {
                    if !value["properties"].is_object() {
                        value["properties"] = json!({});
                    }
                    value["properties"][key.as_str()] = json!(material);
                }
            }
            // A column of a material property (mitcad#1213: `Young's
            // modulus`, `density`): the row's material's value in the
            // design's units, unless the component has the property itself.
            if let [id] = row.materials.as_slice()
                && let Some(material) = self.material(id)
            {
                // Lengths, stresses and densities in the design's system,
                // temperatures in the preferred unit (mitcad#1213).
                let system = super::materials::MaterialsOps::material_system(self);
                let temperature = mitcad_model::material_units::preferred_temperature();
                for key in keys {
                    let Some(text) =
                        super::materials::material_value_text(material, key, system, temperature)
                    else {
                        continue;
                    };
                    let own = value["properties"]
                        .get(key.as_str())
                        .and_then(Value::as_str)
                        .is_some_and(|own| !own.is_empty());
                    if own {
                        continue;
                    }
                    if !value["properties"].is_object() {
                        value["properties"] = json!({});
                    }
                    value["properties"][key.as_str()] = json!(text);
                }
            }
            add_edit_targets(self, &mut value, &row.owners, keys);
            if let Some(equal) = &equal {
                add_equal_parts(self, &mut value, equal, &row.owners);
            }
            if order {
                value["order_parts"] =
                    super::order_list::order_parts(self, &row.needs, &ordered, &codes);
            }
            rows.push(value);
        }
        // Purchased hardware has no shape and must not be geometry-grouped.
        rows.extend(purchased_hardware(&legacy).into_iter().map(|row| {
            if order {
                super::order_list::with_order_part(row)
            } else {
                row
            }
        }));
        json!({"rows": rows, "group_identical": group_identical})
    }

    fn bom_view_with(
        &self,
        keys: &[String],
        view: mitcad_model::BomView,
        group_identical: bool,
        extras: RowExtras,
    ) -> Value {
        let RowExtras { order, equal_parts } = extras;
        let equal = equal_parts.then(|| self.equal_library_parts());
        let legacy = self.parts_list_with(keys);
        let ordered = if order { self.parts_list() } else { Vec::new() };
        let codes = if order {
            super::order_list::ordered_codes(self)
        } else {
            std::collections::BTreeMap::new()
        };
        let list = self.bom_view_grouped(view, group_identical);
        // A grouped row's members by name, as the list's tooltips have them
        // (mitcad#2215).
        use mitcad_model::ids::{BodyUid, ComponentUid};
        use mitcad_model::properties::PropertyOwner;
        let member_name = |(component, body): &(ComponentUid, Option<BodyUid>)| match body {
            Some(body) => self.body_name(*body),
            None => legacy["rows"]
                .as_array()
                .and_then(|rows| {
                    rows.iter()
                        .find(|r| r["component"] == json!(component) && r["purchased"] != true)
                })
                .and_then(|r| r["name"].as_str())
                .map(str::to_owned)
                .or_else(|| {
                    self.assembly()
                        .component(*component)
                        .map(|c| c.name.clone())
                })
                .unwrap_or_default(),
        };
        let mut rows = Vec::new();
        for row in &list.rows {
            let mut value = match row.body {
                // A body of the root's own: its name.
                Some(body) => {
                    let name = self.body_name(body);
                    // Its own Part number and Supplier (mitcad#3538).
                    let own = |key: &str| {
                        self.owner_property_text(PropertyOwner::Body(body), key)
                            .unwrap_or_default()
                    };
                    let mut value = json!({"component": row.component, "name": name,
                                           "designation": name, "body": body,
                                           "kind": self.body_kind(body).as_str(),
                                           "manufacturing_method": method_json(
                                               self.manufacturing_method(row.component, None)),
                                           "part_number": own("Part number"),
                                           "supplier": own("Supplier")});
                    if !keys.is_empty() {
                        let none: serde_json::Map<String, Value> =
                            keys.iter().map(|k| (k.clone(), Value::Null)).collect();
                        value["properties"] = Value::Object(none);
                        add_body_values(self, &mut value, body, keys);
                    }
                    value
                }
                None => legacy["rows"]
                    .as_array()
                    .and_then(|rows| {
                        rows.iter().find(|r| {
                            r["component"] == json!(row.component) && r["purchased"] != true
                        })
                    })
                    .cloned()
                    .unwrap_or_else(|| json!({"component": row.component})),
            };
            value["level"] = json!(row.level);
            value["item"] = json!(row.item);
            value["quantity"] = json!(row.quantity);
            value["placed"] = json!(row.placed);
            value["bom_structure"] = json!(row.structure.as_str());
            value["mass"] = json!(row.mass);
            value["volume"] = json!(row.volume);
            value["group_names"] = json!(row.members.iter().map(member_name).collect::<Vec<_>>());
            // Whose properties it shows (mitcad#3538): each member's body
            // or component, once.
            let mut owners: Vec<PropertyOwner> = Vec::new();
            for (component, body) in &row.members {
                let owner = match body {
                    Some(body) => PropertyOwner::Body(*body),
                    None => PropertyOwner::Component(*component),
                };
                if !owners.contains(&owner) {
                    owners.push(owner);
                }
            }
            add_edit_targets(self, &mut value, &owners, keys);
            if let Some(equal) = &equal {
                add_equal_parts(self, &mut value, equal, &owners);
            }
            if order {
                value["order_parts"] =
                    super::order_list::order_parts(self, &row.needs, &ordered, &codes);
            }
            rows.push(value);
        }
        let mut quantity: usize = list.rows.iter().map(|r| r.quantity).sum();
        // The hardware to buy for printable bearings (mitcad#577) and the
        // purchased items of designs (mitcad#2913): parts too, each a
        // Purchased item numbered after the others; in the structured view
        // right below the design, after its own rows (mitcad#2913).
        let mut number = list
            .rows
            .iter()
            .filter(|r| r.item.is_some() && (view == mitcad_model::BomView::Parts || r.level == 1))
            .count();
        for mut row in purchased_hardware(&legacy) {
            number += 1;
            row["level"] = json!(1);
            row["item"] = json!(number.to_string());
            row["placed"] = row["quantity"].clone();
            quantity += row["quantity"].as_u64().unwrap_or(0) as usize;
            if order {
                row = super::order_list::with_order_part(row);
            }
            rows.push(row);
        }
        let view = match view {
            mitcad_model::BomView::Structured => "structured",
            mitcad_model::BomView::Parts => "parts",
        };
        json!({"rows": rows, "view": view, "group_identical": group_identical,
               "totals": {"quantity": quantity, "mass": list.mass, "volume": list.volume}})
    }

    fn library_usage_json(&self) -> Value {
        struct Usage {
            library: String,
            url: String,
            component: String,
            count: usize,
            rows: Vec<(String, usize)>,
        }
        let mut parts: Vec<Usage> = Vec::new();
        for row in self.parts_list() {
            let Some(library) = row.library.as_ref() else {
                continue;
            };
            if row.quantity == 0 {
                continue;
            }
            let at = match parts
                .iter()
                .position(|p| p.library == library.library && p.component == library.component)
            {
                Some(at) => at,
                None => {
                    parts.push(Usage {
                        library: library.library.clone(),
                        url: mitcad_model::library::shown_url(&library.url),
                        component: library.component.clone(),
                        count: 0,
                        rows: Vec::new(),
                    });
                    parts.len() - 1
                }
            };
            let part = &mut parts[at];
            part.count += row.quantity;
            if let Some(config) = library.config.as_ref().filter(|c| !c.is_empty()) {
                match part.rows.iter_mut().find(|r| &r.0 == config) {
                    Some(counted) => counted.1 += row.quantity,
                    None => part.rows.push((config.clone(), row.quantity)),
                }
            }
        }
        let parts: Vec<Value> = parts
            .into_iter()
            .map(|part| {
                let rows: Vec<Value> = part
                    .rows
                    .into_iter()
                    .map(|(config, count)| json!({"config": config, "count": count}))
                    .collect();
                json!({"library": part.library, "url": part.url, "component": part.component,
                       "count": part.count, "rows": rows})
            })
            .collect();
        json!({ "parts": parts })
    }
}

/// A bill of materials' row's owner and where its cells are set
/// (mitcad#3538): with one owner, its id as `owner` (a component's `C3`, a
/// body's listed on its own `F7.b0`) and `edit`: `part_number`, `supplier`
/// and each property column's key in `properties`, each `{set, key}` the
/// value is set as (`set_property`), or null where it is worked out or a
/// library's alone. A row that combines several owners has `owners`, how
/// many, and no `edit`: it is set row by row, with the rows shown
/// separately.
fn add_edit_targets<K: Kernel>(
    doc: &Document<K>,
    value: &mut Value,
    owners: &[mitcad_model::properties::PropertyOwner],
    keys: &[String],
) {
    let [owner] = owners else {
        if owners.len() > 1 {
            value["owners"] = json!(owners.len());
        }
        return;
    };
    let target = |key: &str| {
        doc.bom_cell_target(*owner, key)
            .map_or(Value::Null, |(set, key)| json!({"set": set, "key": key}))
    };
    let properties: serde_json::Map<String, Value> =
        keys.iter().map(|key| (key.clone(), target(key))).collect();
    value["owner"] = json!(owner.to_string());
    value["edit"] = json!({
        "part_number": target("Part number"),
        "supplier": target("Supplier"),
        "properties": properties,
    });
}

/// A row's `equal_parts` (mitcad#7323), when its library part has equal ones
/// in the design, whatever their part numbers: all of them, the row's own
/// too, in one order in each of their rows, each with its `owner`, its
/// `part_number` (empty for none) and `edit`, where that is set
/// (`{set, key}`, or null). A row that combines other parts has none.
fn add_equal_parts<K: Kernel>(
    doc: &Document<K>,
    value: &mut Value,
    equal: &mitcad_model::EqualParts,
    owners: &[mitcad_model::properties::PropertyOwner],
) {
    let parts = doc.equal_parts_of(equal, owners);
    if parts.is_empty() {
        return;
    }
    let parts: Vec<Value> = parts
        .iter()
        .map(|part| {
            let edit = doc
                .bom_cell_target(part.owner, "Part number")
                .map(|(set, key)| json!({"set": set, "key": key}));
            json!({"owner": part.owner.to_string(), "part_number": part.part_number,
                   "edit": edit})
        })
        .collect();
    value["equal_parts"] = json!(parts);
}

/// A body row's own values (mitcad#3538): its Part number and Supplier
/// (its component's Supplier while it has none, as the row has it) and
/// the property columns it stores itself.
fn add_body_values<K: Kernel>(
    doc: &Document<K>,
    value: &mut Value,
    body: mitcad_model::ids::BodyUid,
    keys: &[String],
) {
    use mitcad_model::properties::PropertyOwner;
    let owner = PropertyOwner::Body(body);
    for key in keys {
        // A body is made as its component is (mitcad#7292).
        if mitcad_model::is_method_column(key) {
            if !value["properties"].is_object() {
                value["properties"] = json!({});
            }
            value["properties"][key.as_str()] = json!(
                doc.body_component(body)
                    .map(|component| doc.manufacturing_method(component, None).text())
            );
            continue;
        }
        if let Some(text) = doc.owner_property_text(owner, key) {
            if !value["properties"].is_object() {
                value["properties"] = json!({});
            }
            value["properties"][key.as_str()] = json!(text);
            // Ungrouped for the CSV export (mitcad#4791).
            if doc.thousands_separator() {
                if !value["properties_plain"].is_object() {
                    value["properties_plain"] = json!({});
                }
                value["properties_plain"][key.as_str()] =
                    json!(doc.owner_property_text_plain(owner, key));
            }
        }
    }
}

/// A component's Manufacturing Method in a parts list's row (mitcad#7292):
/// `method` and whether it was worked out; null for none.
pub(super) fn method_json(method: mitcad_model::ComponentMethod) -> Value {
    method.method().map_or(Value::Null, |m| {
        json!({"method": m.as_str(), "text": method.text(),
               "automatic": matches!(method, mitcad_model::ComponentMethod::Automatic(_))})
    })
}

/// The hardware to buy for printable bearings (mitcad#577) of a parts
/// list: no component and no shape; a Library part, Purchased.
fn purchased_hardware(legacy: &Value) -> Vec<Value> {
    legacy["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["purchased"] == true)
        .cloned()
        .map(|mut row| {
            if row["kind"].is_null() {
                row["kind"] = json!(mitcad_model::ComponentKind::LibraryPart.as_str());
            }
            if row["bom_structure"].is_null() {
                row["bom_structure"] = json!(mitcad_model::BomStructure::Purchased.as_str());
            }
            row
        })
        .collect()
}

/// The `parts_list` query's rows of the kinds (mitcad#1980) and BOM
/// Structures (mitcad#1985) asked for: every one of either when its list
/// is empty. A kind or a structure that is none is refused, in words.
pub(super) fn filter_parts_list(
    mut list: Value,
    kinds: &[String],
    structures: &[String],
) -> Result<Value, ApiError> {
    use mitcad_model::{BomStructure, ComponentKind};
    let wanted: Vec<ComponentKind> = kinds
        .iter()
        .map(|text| {
            ComponentKind::parse(text).ok_or_else(|| {
                let all: Vec<&str> = ComponentKind::ALL.iter().map(|k| k.as_str()).collect();
                ApiError(format!(
                    "there is no kind {text}; the kinds are {}",
                    all.join(", ")
                ))
            })
        })
        .collect::<Result<_, _>>()?;
    let structures: Vec<BomStructure> = structures
        .iter()
        .map(|text| {
            BomStructure::parse(text).ok_or_else(|| {
                let all: Vec<&str> = BomStructure::ALL.iter().map(|s| s.as_str()).collect();
                ApiError(format!(
                    "there is no BOM Structure {text}; the structures are {}",
                    all.join(", ")
                ))
            })
        })
        .collect::<Result<_, _>>()?;
    if wanted.is_empty() && structures.is_empty() {
        return Ok(list);
    }
    if let Some(rows) = list["rows"].as_array_mut() {
        rows.retain(|row| {
            let kind = row["kind"].as_str().and_then(ComponentKind::parse);
            let structure = row["bom_structure"].as_str().and_then(BomStructure::parse);
            (wanted.is_empty() || kind.is_some_and(|k| wanted.contains(&k)))
                && (structures.is_empty() || structure.is_some_and(|s| structures.contains(&s)))
        });
    }
    list["kinds"] = json!(wanted.iter().map(|k| k.as_str()).collect::<Vec<_>>());
    list["bom_structures"] = json!(structures.iter().map(|s| s.as_str()).collect::<Vec<_>>());
    Ok(list)
}

/// The `library_source` query (mitcad#1812): a library source's design as
/// the design keeps it, for Open Source Design of a derived part: `source`,
/// `name`, `library`, `version`, `sha256` and `text` (the design file's
/// text at the part's pinned version; null while it is a reference into
/// the project's store not read yet).
pub(crate) fn library_source_json<K: Kernel>(
    doc: &Document<K>,
    source: &str,
) -> Result<Value, ApiError> {
    let id: mitcad_model::build::SourceId = source
        .parse()
        .map_err(|e: mitcad_model::ids::IdError| ApiError(e.to_string()))?;
    let def = doc
        .state()
        .library_sources
        .get(id)
        .ok_or_else(|| ApiError(format!("library source {id} is not in the design")))?;
    Ok(json!({
        "source": id,
        "name": def.label(),
        "library": def.library.library,
        "version": def.library.version_text(),
        "sha256": def.design.sha256.to_string(),
        "text": def.design.text(),
    }))
}

/// The fields of the `installed_libraries` query (mitcad#7465): without
/// any, the libraries alone; with one, the components they choose.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct InstalledLibrariesQuery {
    /// Every word of it is in the component's name, id or category or its
    /// library's name or id, in any case.
    #[serde(default)]
    search: Option<String>,
    /// A library's id or name.
    #[serde(default)]
    library: Option<String>,
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    offset: Option<usize>,
    /// The most components of the answer, [`LISTED`] when left out.
    #[serde(default)]
    limit: Option<usize>,
    /// Each component's options, published parameters and rows too.
    #[serde(default)]
    detail: bool,
}

/// The components a search answers when it does not say how many.
const LISTED: usize = 50;

impl InstalledLibrariesQuery {
    /// Whether it asks for components, not the libraries alone.
    fn of_components(&self) -> bool {
        self.search.is_some()
            || self.library.is_some()
            || self.category.is_some()
            || self.offset.is_some()
            || self.limit.is_some()
            || self.detail
    }

    /// The components of `library` it chooses, in the library's order;
    /// `words` those of its search in lower case.
    fn chosen<'a>(
        &self,
        library: &'a mitcad_model::library::InstalledLibrary,
        words: &[String],
    ) -> Vec<&'a mitcad_model::library::InstalledComponent> {
        let same = |a: &str, b: &str| a.to_lowercase() == b.trim().to_lowercase();
        if let Some(wanted) = &self.library
            && !same(&library.id, wanted)
            && !same(&library.name, wanted)
        {
            return Vec::new();
        }
        library
            .components
            .iter()
            .filter(|c| {
                self.category
                    .as_ref()
                    .is_none_or(|wanted| same(&c.category, wanted))
            })
            .filter(|c| {
                let text = [&c.id, &c.name, &c.category, &library.id, &library.name]
                    .map(|text| text.to_lowercase())
                    .join("\n");
                words.iter().all(|word| text.contains(word.as_str()))
            })
            .collect()
    }
}

/// The `installed_libraries` query (mitcad#2691): the component libraries
/// on this computer, each at its newest version, as the library resolver
/// lists them without fetching anything: what `insert_component`'s
/// `library` names. Without fields each library with how many components it
/// has of which categories; with one the page of the components asked for,
/// in their libraries (mitcad#7465: a library of thousands does not fit an
/// agent's context). `libraries` is empty where no libraries are set up.
pub(crate) fn installed_libraries_json<K: Kernel>(
    doc: &Document<K>,
    query: &InstalledLibrariesQuery,
) -> Result<Value, ApiError> {
    let libraries = match doc.link_resolver() {
        Some(resolver) => resolver.installed_libraries().map_err(ApiError)?,
        None => Vec::new(),
    };
    let listed = query.of_components();
    let words: Vec<String> = query
        .search
        .iter()
        .flat_map(|text| text.split_whitespace())
        .map(str::to_lowercase)
        .collect();
    let offset = query.offset.unwrap_or(0);
    let limit = query.limit.unwrap_or(LISTED);
    let mut total = 0;
    let mut shown = 0;
    let libraries: Vec<Value> = libraries
        .iter()
        .filter_map(|library| {
            let chosen = query.chosen(library, &words);
            // Where this library's components start among all.
            let before = total;
            total += chosen.len();
            let mut value = library_row(library);
            if !listed {
                let mut categories: BTreeMap<&str, usize> = BTreeMap::new();
                for component in &chosen {
                    *categories.entry(&component.category).or_default() += 1;
                }
                value["component_count"] = json!(chosen.len());
                value["categories"] = json!(categories);
                return Some(value);
            }
            let components: Vec<Value> = chosen
                .iter()
                .enumerate()
                .filter(|(i, _)| before + i >= offset && before + i - offset < limit)
                .map(|(_, c)| {
                    let mut row = json!({"id": c.id, "name": c.name, "category": c.category,
                        "configurable": !c.options.is_empty() || !c.published.is_empty()});
                    if query.detail {
                        row["options"] = json!(c.options);
                        row["published"] = json!(c.published);
                        row["rows"] = json!(c.rows);
                        row["default_row"] = json!(c.default_row);
                        row["threads"] = json!(c.threads);
                    }
                    row
                })
                .collect();
            if components.is_empty() {
                return None;
            }
            shown += components.len();
            value["components"] = json!(components);
            Some(value)
        })
        .collect();
    let mut answer = json!({"libraries": libraries, "total": total});
    if listed {
        answer["offset"] = json!(offset);
        let next = offset + shown;
        if shown > 0 && next < total {
            answer["hint"] = json!(format!(
                "{shown} of {total} components: more words in search narrow them, and offset \
                 {next} gives the next ones"
            ));
        }
    } else if total > 0 {
        answer["hint"] = json!(
            "search (words of a name, id, category or library), library or category lists \
             components; detail: true gives their options and rows"
        );
    }
    Ok(answer)
}

/// A library's own fields in the `installed_libraries` answer.
fn library_row(library: &mitcad_model::library::InstalledLibrary) -> Value {
    json!({"id": library.id, "name": library.name, "url": library.url,
    "rev": library.rev, "label": library.label, "license": library.license,
    // Who gets it from MitCad Cloud (mitcad#6093): null when
    // not known.
    "access": (!library.access.is_empty()).then_some(&library.access),
    // For a newer MitCad than this one (mitcad#7272): the
    // version listed, and one newer than it.
    "needs_mitcad": library.needs_mitcad.as_ref().map(|needs| json!({
        "library": needs.library,
        "mitcad": needs.mitcad,
        "text": format!("{} needs MitCad {} or newer.", needs.library, needs.mitcad),
    })),
    "newer_needs_mitcad": library.newer_needs_mitcad.as_ref().map(|needs| json!({
        "library": needs.library,
        "mitcad": needs.mitcad,
        "text": format!("A newer version of {} needs MitCad {} or newer.",
                        needs.library, needs.mitcad),
    }))})
}
