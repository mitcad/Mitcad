// SPDX-License-Identifier: MIT
//! Library parts whose own values differ from what their row of the
//! library's table sets (mitcad#8163).
//!
//! A row sets more than its options: ISO 4017's row M5x20 gives the head
//! height 3.5 mm. A part with another value there is no longer what the row
//! stands for, so the lists name it `modified from ISO 4017 M5x20`, give it
//! none of the row's part number, page and articles, and count it apart from
//! the row's part and from one with other changes. Options, a cut length and
//! what the row leaves free are the library's to choose and change nothing.
//!
//! It is worked out whenever a list is made and never written into the
//! part's record: that stays the row's (its name follows it), and is listed
//! again once the values are the row's.
//!
//! A linked part is compared with the table its source keeps in the design.
//! A copy has the design's own parameters and no table: it keeps what its
//! row set ([`RowDimension`]) from its insert on.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use mitcad_model_base::internal::configurations::apply_values;

use super::component_options::{ComponentOptions, naming, recorded_standard};
use super::component_reuse::{part_value, same_value};
use super::{DocState, Document};
use crate::build::LibrarySourceDef;
use crate::build::part_info::ListEntry;
use crate::configurations::ConfigurationRow;
use crate::ids::ComponentUid;
use crate::kernel::Kernel;
use crate::library::LibraryRef;
use crate::parameters::ParamId;
use crate::part_options::{self, Combination, PartValue};

/// The values a part has where its row sets others, by the names the
/// library gives the parameters; None for a copy's whose parameter is gone.
pub type ModifiedValues = BTreeMap<String, Option<PartValue>>;

/// What a changed library part is listed as.
#[derive(Debug, Clone, PartialEq)]
pub struct Modified {
    /// The designation of the row's part.
    pub from: String,
    pub values: ModifiedValues,
}

impl Modified {
    /// What the lists name the part.
    pub fn designation(&self) -> String {
        format!("modified from {}", self.from)
    }
}

/// Whether two parts are changed alike: neither is, or both are from the
/// same part and to the same values.
pub fn same_modification(a: Option<&Modified>, b: Option<&Modified>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.from == b.from
                && a.values.len() == b.values.len()
                && a.values
                    .iter()
                    .zip(&b.values)
                    .all(|((x, own), (y, other))| {
                        x == y
                            && match (own, other) {
                                (Some(own), Some(other)) => same_value(own, other),
                                (None, None) => true,
                                _ => false,
                            }
                    })
        }
        _ => false,
    }
}

/// A parameter that the row of a copied library part set, and the value it
/// set. A design file has them at its top level (`library_row_dimensions`),
/// so that a MitCad without them opens the design.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RowDimension {
    /// The parameter's name in the library.
    pub name: String,
    /// The copy's own parameter; None when it was gone already as the copy
    /// was saved as a design.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "parameter_number"
    )]
    pub parameter: Option<ParamId>,
    pub value: PartValue,
}

/// A parameter as the file numbers it.
mod parameter_number {
    use super::{Deserialize, ParamId, Serialize};

    pub fn serialize<S: serde::Serializer>(
        id: &Option<ParamId>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        id.map(ParamId::raw).serialize(serializer)
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<ParamId>, D::Error> {
        Ok(Option::<u32>::deserialize(deserializer)?.map(ParamId::from_raw))
    }
}

/// The parameter a library component is cut to length by, if any: its
/// `build` block's, or a pipe's `piping` block's.
pub(super) fn cut_length(build: Option<&Value>, piping: Option<&Value>) -> Option<String> {
    part_options::length_parameter(build).or_else(|| part_options::length_parameter(piping))
}

impl DocState {
    /// What `row` sets in this library design beside its options and the
    /// `length` a part is cut to, with the values it gives.
    pub(super) fn row_dimensions(
        &self,
        row: Option<&ConfigurationRow>,
        length: Option<&str>,
    ) -> Vec<RowDimension> {
        let Some(row) = row else {
            return Vec::new();
        };
        row.values
            .keys()
            .filter(|name| !self.configurations.is_option(name) && Some(name.as_str()) != length)
            .filter_map(|name| {
                let id = self.parameters.find(name)?;
                Some(RowDimension {
                    name: name.clone(),
                    parameter: Some(id),
                    value: part_value(self.parameters.get(id)?),
                })
            })
            .collect()
    }

    /// `dimensions` of a component of this design for its copy, whose
    /// parameters are `copied`. One whose parameter nothing of the copy uses
    /// goes, unless it differs from the row already.
    pub(super) fn copied_row_dimensions(
        &self,
        dimensions: &[RowDimension],
        copied: &HashMap<ParamId, ParamId>,
    ) -> Vec<RowDimension> {
        dimensions
            .iter()
            .filter_map(|dimension| {
                let parameter = dimension.parameter.and_then(|id| copied.get(&id).copied());
                (parameter.is_some() || self.changed_dimension(dimension).is_some()).then(|| {
                    RowDimension {
                        parameter,
                        ..dimension.clone()
                    }
                })
            })
            .collect()
    }

    /// The value a dimension has now when it is not the row's.
    fn changed_dimension(&self, dimension: &RowDimension) -> Option<Option<PartValue>> {
        let now = dimension
            .parameter
            .and_then(|id| self.parameters.get(id))
            .map(part_value);
        match &now {
            Some(value) if same_value(value, &dimension.value) => None,
            _ => Some(now),
        }
    }

    /// The entry of a copied library part with other values than its row
    /// set; None for every other component.
    fn modified_copy_entry(&self, component: ComponentUid) -> Option<ListEntry> {
        let c = self.assembly.component(component)?;
        if c.link.is_some() || c.build.is_some() {
            return None;
        }
        let values: ModifiedValues = c
            .row_dimensions
            .iter()
            .filter_map(|d| Some((d.name.clone(), self.changed_dimension(d)?)))
            .collect();
        if values.is_empty() {
            return None;
        }
        Some(modified_entry(c.library.clone()?, values, &c.name))
    }
}

/// The entry of a part that differs in `values` from the one `record` is
/// of; `name` stands for a designation the library does not give.
pub(super) fn modified_entry(
    mut record: LibraryRef,
    values: ModifiedValues,
    name: &str,
) -> ListEntry {
    let from = if record.designation.trim().is_empty() {
        name.to_owned()
    } else {
        record.designation.clone()
    };
    let modified = Modified { from, values };
    record.designation = modified.designation();
    // They are the row's part's.
    record.part_number.clear();
    record.supplier_url.clear();
    record.supplier_parts.clear();
    ListEntry {
        designation: record.designation.clone(),
        part_number: String::new(),
        library: record,
        modified: Some(modified),
    }
}

impl<K: Kernel> Document<K> {
    /// What the lists say of a part made by BUILD, one with options or a
    /// changed copy; None for a component that its own record describes.
    pub(super) fn library_list_entry(&self, component: ComponentUid) -> Option<ListEntry> {
        self.build_list_entry(component)
            .or_else(|| self.options_list_entry(component))
            .or_else(|| self.state.modified_copy_entry(component))
    }

    /// Whether two components are library parts changed alike, or neither is
    /// changed: equal geometry does not make a changed part the row's.
    pub(super) fn modified_alike(&self, a: ComponentUid, b: ComponentUid) -> bool {
        let modified = |component| self.library_list_entry(component)?.modified;
        a == b || same_modification(modified(a).as_ref(), modified(b).as_ref())
    }

    /// The combination of the row that the linked part `component` is
    /// changed from, and the values it has instead; None when it has all that
    /// its row sets. `options` are its options, of `source`.
    pub(super) fn modified_combination(
        &self,
        component: ComponentUid,
        options: &ComponentOptions,
        source: &LibrarySourceDef,
    ) -> Option<(Combination, ModifiedValues)> {
        let configured = &options.configured.as_ref()?.state;
        let parameters = &configured.parameters;
        let (row, changed) = configured.configurations.changed_row(
            parameters,
            options.combination.row.as_deref(),
            options.config.as_deref(),
            cut_length(source.build.as_ref(), source.piping.as_ref()).as_deref(),
        )?;
        let value = |name: &str| Some(part_value(parameters.get(parameters.find(name)?)?));
        let values: ModifiedValues = changed
            .iter()
            .map(|name| (name.clone(), value(name)))
            .collect();
        // Named as it is with the row's values, its options as they are.
        let mut unchanged = configured.clone();
        let mut set = row.clone();
        set.values.retain(|name, _| changed.contains(name));
        if apply_values(&mut unchanged.parameters, &set).is_err() {
            return Some((options.combination.clone(), values));
        }
        // A derived part's designation may name its values (`{L}`).
        let named: Vec<&String> = match self.state.options_part(component) {
            Some(_) => options.parameters.keys().collect(),
            None => Vec::new(),
        };
        let numbers: BTreeMap<String, f64> = named
            .into_iter()
            .filter_map(|name| {
                let p = unchanged.parameters.get(unchanged.parameters.find(name)?)?;
                match part_value(p) {
                    PartValue::Number(number) => Some((name.clone(), number)),
                    PartValue::Text(_) => None,
                }
            })
            .collect();
        let combination = part_options::combination(
            &unchanged,
            Some(&row.name),
            &naming(source, false, recorded_standard(&self.state, component)),
            &numbers,
        );
        Some((combination, values))
    }
}
