// SPDX-License-Identifier: MIT
//! Typed property sets on components, occurrences and bodies (mitcad#496,
//! [`crate::properties`]): the commands that set and remove properties
//! and define own types (each an undo step that recomputes nothing), what
//! the document works out when asked (computed values, a library part's
//! data; never stored, so a recompute leaves the design file as it was),
//! and the answers of the `property_sets`, `property_types` and
//! `property_search` queries.
//!
//! An occurrence shows its component's properties as inherited; a value
//! set on the occurrence overrides the component's for that occurrence
//! only.

use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};

use super::file_names::FILE_NAME_KEY;
use super::physical_decimals::ValueStyle;
use super::property_references::{FilledText, NumberReference, filled_warning};
use super::{DocState, Document, MaterialSource, ModelError, PartsListRow, invalid};
use crate::drawing::DecimalSeparator;
use crate::ids::{BodyUid, ComponentUid, OccurrenceUid};
use crate::kernel::{Kernel, MassProperties};
use crate::properties::{
    BOM_SET, BOM_STRUCTURE_KEY, BaseType, COMPUTED_SET, DisplayUnit, LIBRARY_SET,
    MANUFACTURING_METHOD_KEY, Property, PropertyFilter, PropertyOwner, PropertyStore, PropertyType,
    PropertyValue, Source, check_key, check_own_decimals, check_set_name, format_value,
    has_own_decimals, parameter_reference, parse_value, same_name, takes_own_decimals,
};

/// The keys the document works out (in [`COMPUTED_SET`]); `Kind` a
/// component's form and origin (mitcad#1980); `Thickness` a sheet metal
/// body's or a rib's and its component's (mitcad#4504); `File name` the design's or
/// a linked component's file (mitcad#6006).
const COMPUTED_KEYS: [&str; 8] = [
    "Volume",
    "Area",
    "Mass",
    "Length",
    "Material",
    "Kind",
    "Thickness",
    FILE_NAME_KEY,
];

/// The set of a component's standing rows (mitcad#2138), the one a
/// component brought in from the web stores its part number in
/// (mitcad#1579).
pub(crate) const IDENTITY_SET: &str = "Identity";

/// The keys a component's Property Sets always lists (mitcad#2138): what
/// a parts list's Part Number and Description columns read. Shown empty
/// in [`IDENTITY_SET`] while the component stores none of them; never
/// stored empty.
pub(crate) const STANDING_KEYS: [&str; 2] = ["Part number", "Description"];

/// The key of a part's number (mitcad#2138, mitcad#3538).
#[doc(hidden)]
pub const PART_NUMBER_KEY: &str = "Part number";

/// The standing row a body listed on its own in the bill of materials has
/// (mitcad#3538): the Part number its row and a drawing's parts list read.
const BODY_STANDING_KEYS: [&str; 1] = [PART_NUMBER_KEY];

/// The computed `Material` of a body without a material anywhere
/// (mitcad#1817): said so, never a default's name.
pub(crate) const NO_MATERIAL: &str = "No material";

/// A property as a level shows it: stored, inherited from the component
/// or worked out.
#[derive(Debug, Clone)]
pub(crate) struct ShownProperty {
    pub set: String,
    pub property: Property,
    /// Computed: it cannot be set.
    pub read_only: bool,
    /// The component's, shown on its occurrence.
    pub inherited: bool,
    /// The occurrence's own value over its component's.
    pub overrides: bool,
    /// The value a library gives where a stored one overrides it.
    pub library: Option<PropertyValue>,
    /// Where `library` comes from: a library, or worked out (a BOM
    /// Structure the user chose over the one worked out, mitcad#1985).
    pub library_source: Source,
    /// A stored value that refers to other values, filled in
    /// (mitcad#4504); none for any other.
    pub filled: Option<FilledText>,
}

/// A change of an own type: what is given changes.
#[derive(Debug, Clone, Default)]
pub struct PropertyTypeChange {
    pub new_name: Option<String>,
    pub base: Option<BaseType>,
    pub values: Option<Vec<Value>>,
    /// `Some(None)` removes the unit.
    pub unit: Option<Option<String>>,
    /// `Some(None)` removes the default.
    pub default: Option<Option<Value>>,
    pub description: Option<String>,
}

impl DocState {
    /// Copies the properties of copied components, occurrences and the
    /// bodies of copied features from `source` (a component's copy, a
    /// design inserted as a component), with the own types they use that
    /// this design does not define. The parameters their values refer to are
    /// named as in the copy, which `params` knows (mitcad#6735).
    pub(super) fn copy_properties(
        &mut self,
        source: &DocState,
        components: &std::collections::BTreeMap<ComponentUid, ComponentUid>,
        occurrences: &std::collections::HashMap<
            crate::ids::OccurrenceUid,
            crate::ids::OccurrenceUid,
        >,
        features: &std::collections::HashMap<crate::ids::FeatureUid, crate::ids::FeatureUid>,
        params: &super::copy::CopiedParameters,
    ) {
        for (owner, sets) in &source.properties.owners {
            let target = match owner {
                PropertyOwner::Component(c) => {
                    components.get(c).map(|c| PropertyOwner::Component(*c))
                }
                PropertyOwner::Occurrence(o) => {
                    occurrences.get(o).map(|o| PropertyOwner::Occurrence(*o))
                }
                PropertyOwner::Body(b) => features
                    .get(&b.feature)
                    .map(|f| PropertyOwner::Body(crate::ids::BodyUid::new(*f, b.index))),
            };
            let Some(target) = target else {
                continue;
            };
            for group in sets.iter() {
                for property in &group.properties {
                    if BaseType::parse(&property.ty).is_none()
                        && self.properties.own_type(&property.ty).is_none()
                        && let Some(ty) = source.properties.own_type(&property.ty)
                    {
                        self.properties.types.push(ty.clone());
                    }
                    let mut property = property.clone();
                    // A print profile chosen comes with it (mitcad#640).
                    if matches!(
                        crate::print_profile::print_set_of(&group.name),
                        Some(crate::print_profile::PrintPropertySet::Layer(_))
                    ) && same_name(&property.key, crate::print_profile::PROFILE_KEY)
                        && let PropertyValue::Text(id) = &property.value
                        && let Some(mine) = self.copy_print_profile(source, id)
                    {
                        property.value = PropertyValue::Text(mine);
                    }
                    if let PropertyValue::Text(text) = &property.value
                        && let Some(renamed) = params.property_text(text)
                    {
                        property.value = PropertyValue::Text(renamed);
                    }
                    self.properties.put(target, &group.name, property);
                }
            }
        }
        self.sync_profile_types();
    }

    /// Gives `copy` the stored properties of `owner`, both of this design
    /// (Paste New of a component copied as its bodies, mitcad#6739): the
    /// own types, the print profiles and the parameters they name are the
    /// design's, so they stay as they are.
    pub(super) fn repeat_properties(&mut self, owner: PropertyOwner, copy: PropertyOwner) {
        if let Some(sets) = self.properties.owners.get(&owner).cloned() {
            self.properties.owners.insert(copy, sets);
        }
    }

    /// Gives `new` the stored properties of `old`, whose place it takes as
    /// the same component in other options (mitcad#8163): what the user typed
    /// stays, and what a linked design gives is what `new` came with.
    pub(super) fn hand_over_properties(&mut self, old: PropertyOwner, new: PropertyOwner) {
        let given = self.properties.sets(new).to_vec();
        self.repeat_properties(old, new);
        if let PropertyOwner::Component(component) = new {
            self.follow_source_properties(component, &given, Source::Linked);
        }
    }

    /// Whether a property owner is part of the definition: a component or
    /// occurrence that exists, a body of a feature on the timeline. The
    /// design file keeps only these owners' properties.
    pub(crate) fn property_owner_kept(&self, owner: PropertyOwner) -> bool {
        match owner {
            PropertyOwner::Component(c) => self.assembly.exists(c),
            PropertyOwner::Occurrence(o) => self.assembly.occurrence(o).is_some(),
            // (By the features' index: the design file and the importers
            // ask for every body, mitcad#841.)
            PropertyOwner::Body(b) => self.position(b.feature).is_some(),
        }
    }
}

impl<K: Kernel> Document<K> {
    /// The design's own property types and stored properties.
    pub fn property_store(&self) -> &PropertyStore {
        &self.state.properties
    }

    /// Why an owner cannot take properties, if it cannot.
    pub(crate) fn check_property_owner(&self, owner: PropertyOwner) -> Result<(), ModelError> {
        let there = self.state.property_owner_kept(owner)
            && match owner {
                PropertyOwner::Body(b) => {
                    self.body_shape(b).is_some() || self.state.body_names.contains_key(&b)
                }
                _ => true,
            };
        if there {
            Ok(())
        } else {
            Err(invalid(format!(
                "{} {owner} does not exist",
                owner.level().as_str()
            )))
        }
    }

    /// The unit a type's quantities are shown and typed in.
    pub(super) fn property_unit(&self, ty: &str) -> Option<DisplayUnit> {
        let store = &self.state.properties;
        let base = store.base_of(ty).ok()?;
        let own = store.own_type(ty).and_then(|t| t.unit.as_deref());
        DisplayUnit::of(base, own, &self.parameters().context())
            .ok()
            .flatten()
    }

    /// A value given for a type: in `unit` when one is given (a quantity's
    /// number or text without its own unit), else as [`parse_value`] reads
    /// it.
    pub(crate) fn property_value_of(
        &self,
        ty: &str,
        input: &Value,
        unit: Option<&str>,
    ) -> Result<PropertyValue, ModelError> {
        let store = &self.state.properties;
        let base = store.base_of(ty).map_err(invalid)?;
        // A number or quantity written as one parameter reference
        // (mitcad#5434): kept as written, its parameter's unit fitting the
        // type and its value one the own type allows.
        if takes_own_decimals(base)
            && let Value::String(text) = input
            && let Some(name) = parameter_reference(text)
        {
            let current = self.check_parameter_reference(base, name)?;
            if let (Some(own), Some(current)) = (store.own_type(ty), current)
                && !own.allows(&PropertyValue::Number(current))
            {
                return Err(invalid(format!(
                    "{} does not allow the parameter's value",
                    own.name
                )));
            }
            return Ok(PropertyValue::Text(text.trim().to_owned()));
        }
        let context = self.parameters().context();
        let shown = match unit.filter(|_| base.is_quantity()) {
            Some(unit) => Some(DisplayUnit::parse(base, unit).map_err(invalid)?),
            None => self.property_unit(ty),
        };
        let value = match (input, unit, shown) {
            (Value::Number(n), Some(_), Some(shown)) if base.is_quantity() => {
                let n = n
                    .as_f64()
                    .ok_or_else(|| invalid(format!("{input} is not a number")))?;
                PropertyValue::Number(shown.to_canonical(n))
            }
            _ => parse_value(base, input, shown, &context).map_err(invalid)?,
        };
        if let Some(own) = store.own_type(ty)
            && !own.allows(&value)
        {
            let allowed: Vec<String> = own
                .values
                .iter()
                .map(|v| format_value(base, v, shown, own.unit.as_deref()))
                .collect();
            return Err(invalid(format!(
                "{} allows {}; not {}",
                own.name,
                allowed.join(", "),
                format_value(base, &value, shown, own.unit.as_deref())
            )));
        }
        Ok(value)
    }

    /// Sets a property (the `set_property` command): its type the one
    /// given, else the property's, else what the value is (text, integer,
    /// number, yes/no); its value the one given, else the own type's
    /// default. A user's value over an imported one keeps the imported
    /// value, so the property shows that it was changed. `decimals`
    /// (mitcad#4791): `Some(Some(n))` gives a number or quantity its own
    /// decimals, `Some(None)` takes them away, None keeps the property's
    /// (an occurrence's new value over its component's takes the
    /// component's); given without a value, the value stays. One undo
    /// step.
    #[allow(clippy::too_many_arguments)]
    pub fn set_property(
        &mut self,
        owner: PropertyOwner,
        set: &str,
        key: &str,
        ty: Option<&str>,
        value: Option<&Value>,
        unit: Option<&str>,
        source: Source,
        decimals: Option<Option<u8>>,
    ) -> Result<Property, ModelError> {
        self.check_property_owner(owner)?;
        check_set_name(set).map_err(invalid)?;
        check_key(key).map_err(invalid)?;
        // The print sets keep the key map's keys and types (mitcad#640).
        if let Some(print) = crate::print_profile::print_set_of(set) {
            if decimals.is_some() {
                return Err(invalid("print settings have no decimals of their own"));
            }
            return self.set_print_property(owner, print, key, value, source);
        }
        // An occurrence's own value over its component's takes the
        // component's spelling of the set and key.
        let (set, key) = match owner {
            PropertyOwner::Occurrence(o) => self
                .assembly()
                .occurrence(o)
                .map(|o| PropertyOwner::Component(o.component))
                .and_then(|c| {
                    let group = self
                        .state
                        .properties
                        .sets(c)
                        .iter()
                        .find(|g| same_name(&g.name, set))?;
                    let property = group.properties.iter().find(|p| same_name(&p.key, key))?;
                    Some((group.name.clone(), property.key.clone()))
                })
                .unwrap_or_else(|| (set.trim().to_owned(), key.trim().to_owned())),
            _ => (set.trim().to_owned(), key.trim().to_owned()),
        };
        let (set, key) = (set.as_str(), key.as_str());
        // BOM Structure by its own spelling (mitcad#1985).
        let bom_structure = is_bom_structure(set, key);
        let (set, key) = if bom_structure {
            (BOM_SET, BOM_STRUCTURE_KEY)
        } else {
            (set, key)
        };
        if source == Source::Computed {
            return Err(invalid("computed values are not stored"));
        }
        // A component's Manufacturing Method (mitcad#7292): Automatic or
        // one of its methods.
        if is_manufacturing_method(set, key) {
            return self.set_manufacturing_method(owner, value, source);
        }
        // A component's Part number or Description emptied (mitcad#2138),
        // or a body's Part number (mitcad#3538): nothing stays stored; its
        // standing row shows it empty again.
        if self
            .standing_keys(owner)
            .iter()
            .any(|standing| same_name(standing, key))
            && value.is_some_and(|v| v.as_str().is_some_and(|t| t.trim().is_empty()))
        {
            if self.state.properties.get(owner, set, key).is_some() {
                self.remove_property(owner, set, key)?;
            }
            return Ok(Property::new(
                key,
                BaseType::Text,
                PropertyValue::Text(String::new()),
                source,
            ));
        }
        let store = &self.state.properties;
        let existing = store.get(owner, set, key).cloned();
        let ty = match (ty, &existing, value) {
            (Some(ty), _, _) => {
                // A standard type by its name, an own type by its spelling.
                match store.own_type(ty.trim()) {
                    Some(own) => own.name.clone(),
                    None => store
                        .base_of(ty.trim())
                        .map_err(invalid)?
                        .as_str()
                        .to_owned(),
                }
            }
            (None, Some(existing), _) => existing.ty.clone(),
            (None, None, Some(value)) => match value {
                Value::String(_) => "text",
                Value::Bool(_) => "boolean",
                Value::Number(n) if n.is_i64() || n.is_u64() => "integer",
                Value::Number(_) => "number",
                _ => return Err(invalid(format!("{value} is no property value"))),
            }
            .to_owned(),
            (None, None, None) => {
                return Err(invalid(format!("{key} needs a type or a value")));
            }
        };
        let base = store.base_of(&ty).map_err(invalid)?;
        let value_given = value.is_some();
        let value = match value {
            Some(value) => self.property_value_of(&ty, value, unit)?,
            None => match (
                store.own_type(&ty).and_then(|t| t.default.clone()),
                &existing,
            ) {
                // Only its decimals change (mitcad#4791): the value stays.
                (_, Some(existing)) if decimals.is_some() && same_name(&existing.ty, &ty) => {
                    existing.value.clone()
                }
                (Some(default), _) => default,
                (None, Some(existing)) if same_name(&existing.ty, &ty) => existing.value.clone(),
                _ => return Err(invalid(format!("{key} needs a value"))),
            },
        };
        // BOM Structure is one of its five (mitcad#1985), as the lists
        // write it.
        let value = if bom_structure {
            let all = || {
                super::BomStructure::ALL
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            match &value {
                PropertyValue::Text(text) if base == BaseType::Text => {
                    match super::BomStructure::parse(text) {
                        Some(choice) => PropertyValue::Text(choice.as_str().to_owned()),
                        None => {
                            return Err(invalid(format!(
                                "{BOM_STRUCTURE_KEY} is one of {}, not {text}",
                                all()
                            )));
                        }
                    }
                }
                _ => {
                    return Err(invalid(format!("{BOM_STRUCTURE_KEY} is one of {}", all())));
                }
            }
        } else {
            value
        };
        // A value that refers to other values (mitcad#4504) never back to
        // itself.
        self.check_reference_circle(owner, set, key, &value)?;
        // A plain number's label: the one given, else the property's.
        let label = if base == BaseType::Number {
            unit.map(str::to_owned)
                .or_else(|| existing.as_ref().and_then(|e| e.unit.clone()))
        } else {
            None
        };
        // Its own decimals (mitcad#4791): the ones given, else the
        // property's, else (an occurrence's own value over its
        // component's) the component's; none for a type that has none (a
        // text has them since mitcad#5675: its parameter references').
        let decimals_given = decimals.is_some();
        let decimals = match decimals {
            Some(Some(decimals)) => {
                check_own_decimals(base, decimals).map_err(invalid)?;
                Some(decimals)
            }
            Some(None) => None,
            None => match &existing {
                Some(existing) => existing.decimals,
                None => match owner {
                    PropertyOwner::Occurrence(o) => self
                        .assembly()
                        .occurrence(o)
                        .and_then(|o| {
                            self.state.properties.get(
                                PropertyOwner::Component(o.component),
                                set,
                                key,
                            )
                        })
                        .and_then(|p| p.decimals),
                    _ => None,
                },
            }
            .filter(|_| has_own_decimals(base)),
        };
        let mut property = Property::new(key, base, value, source).with_unit(label);
        property.ty = ty;
        property.decimals = decimals;
        if let Some(existing) = &existing
            && source == Source::User
            && existing.source != Source::User
        {
            // The imported value stays beside the user's.
            let imported = existing
                .imported
                .clone()
                .unwrap_or_else(|| existing.value.clone());
            property.source = existing.source;
            property.imported = (!imported.same(&property.value)).then_some(imported);
        }
        let label = if value_given || !decimals_given {
            format!("Set {key}")
        } else {
            format!("Decimals of {key}")
        };
        let stored = property.clone();
        let set = set.to_owned();
        self.apply_with(|state| {
            state.properties.put(owner, &set, property);
            Ok((label, (), false))
        })?;
        Ok(stored)
    }

    /// Removes a property (the `remove_property` command). One undo step.
    pub fn remove_property(
        &mut self,
        owner: PropertyOwner,
        set: &str,
        key: &str,
    ) -> Result<(), ModelError> {
        if self.state.properties.get(owner, set, key).is_none() {
            return Err(invalid(format!("{owner} has no property {set} / {key}")));
        }
        let label = format!("Remove {key}");
        self.apply_with(|state| {
            state.properties.remove(owner, set, key);
            Ok((label, (), false))
        })
    }

    /// Adds properties an importer read (`rvt`, `ifc`, `ipt`, `f3d`), each
    /// of a standard type or an own type the store has, as one undo step
    /// named `label`; an importer merges it into its own. Properties that
    /// do not fit (an owner that is not there, a value not of its type)
    /// are left out: the count of those added. Nothing is added, and no
    /// step made, when none fits.
    pub fn import_properties(
        &mut self,
        label: &str,
        items: Vec<(PropertyOwner, String, Property)>,
    ) -> usize {
        let store = &self.state.properties;
        let mut kept = Vec::with_capacity(items.len());
        for (owner, set, mut property) in items {
            if !self.state.property_owner_kept(owner)
                || check_set_name(&set).is_err()
                || check_key(&property.key).is_err()
                || property.source == Source::Computed
            {
                continue;
            }
            let Ok(base) = store.base_of(&property.ty) else {
                continue;
            };
            let Ok(value) = property.value.clone().conform_stored(base) else {
                continue;
            };
            property.value = value;
            kept.push((owner, set, property));
        }
        let count = kept.len();
        if count == 0 {
            return 0;
        }
        let label = label.to_owned();
        let applied = self.apply_with(|state| {
            for (owner, set, property) in kept {
                state.properties.put(owner, &set, property);
            }
            Ok((label, (), false))
        });
        if applied.is_ok() { count } else { 0 }
    }

    /// A type from its fields as a command gives them: values and default
    /// read as the base type's (in the type's unit).
    #[allow(clippy::too_many_arguments)]
    fn property_type_of(
        &self,
        name: &str,
        base: BaseType,
        values: &[Value],
        unit: Option<&str>,
        default: Option<&Value>,
        description: &str,
    ) -> Result<PropertyType, ModelError> {
        let context = self.parameters().context();
        let unit = unit.map(str::trim).filter(|u| !u.is_empty());
        let shown = DisplayUnit::of(base, unit, &context).map_err(invalid)?;
        let read = |v: &Value| parse_value(base, v, shown, &context).map_err(invalid);
        let ty = PropertyType {
            name: name.trim().to_owned(),
            base,
            values: values.iter().map(read).collect::<Result<_, _>>()?,
            unit: unit.map(str::to_owned),
            default: default.map(read).transpose()?,
            description: description.trim().to_owned(),
        };
        ty.check().map_err(invalid)?;
        ty.conformed().map_err(invalid)
    }

    /// Defines an own type (the `define_property_type` command). One undo
    /// step.
    pub fn define_property_type(
        &mut self,
        name: &str,
        base: BaseType,
        values: &[Value],
        unit: Option<&str>,
        default: Option<&Value>,
        description: &str,
    ) -> Result<PropertyType, ModelError> {
        let ty = self.property_type_of(name, base, values, unit, default, description)?;
        if self.state.properties.own_type(&ty.name).is_some() {
            return Err(invalid(format!("a property type {} exists", ty.name)));
        }
        let label = format!("Define {}", ty.name);
        let made = ty.clone();
        self.apply_with(|state| {
            state.properties.types.push(ty);
            Ok((label, (), false))
        })?;
        Ok(made)
    }

    /// Changes an own type (the `edit_property_type` command): a new name
    /// renames the properties of the type too; new values must allow every
    /// value its properties have; the base changes only while no property
    /// uses the type. One undo step.
    pub fn edit_property_type(
        &mut self,
        name: &str,
        change: &PropertyTypeChange,
    ) -> Result<PropertyType, ModelError> {
        let store = &self.state.properties;
        let old = store
            .own_type(name)
            .cloned()
            .ok_or_else(|| invalid(format!("there is no own property type {name}")))?;
        let uses = store.uses_of(&old.name);
        let base = change.base.unwrap_or(old.base);
        if base != old.base && !uses.is_empty() {
            return Err(invalid(format!(
                "{} is used by {} properties; its base type cannot change",
                old.name,
                uses.len()
            )));
        }
        let unit = match &change.unit {
            Some(unit) => unit.clone(),
            None if base == old.base => old.unit.clone(),
            None => None,
        };
        // Unchanged values and default as they are kept (canonical numbers).
        let kept = |v: &PropertyValue| v.to_json();
        let values: Vec<Value> = match &change.values {
            Some(values) => values.clone(),
            None => old.values.iter().map(kept).collect(),
        };
        let default = match &change.default {
            Some(default) => default.clone(),
            None => old.default.as_ref().map(kept),
        };
        let new_name = change.new_name.as_deref().unwrap_or(&old.name);
        let description = change.description.as_deref().unwrap_or(&old.description);
        let ty = self.property_type_of(
            new_name,
            base,
            &values,
            unit.as_deref(),
            default.as_ref(),
            description,
        )?;
        if !same_name(&ty.name, &old.name) && store.own_type(&ty.name).is_some() {
            return Err(invalid(format!("a property type {} exists", ty.name)));
        }
        for (owner, set, key) in &uses {
            let property = store.get(*owner, set, key).expect("listed by uses_of");
            // A parameter reference by its parameter's value (mitcad#5434);
            // one that is not filled in by none.
            let value = match self.state.number_reference(property) {
                Some(NumberReference::Value(v)) => Some(PropertyValue::Number(v)),
                Some(_) => None,
                None => Some(property.value.clone()),
            };
            if let Some(value) = value
                && !ty.allows(&value)
            {
                return Err(invalid(format!(
                    "{owner} {set} / {key} has the value {}, which {} would not allow",
                    format_value(base, &value, None, None),
                    ty.name
                )));
            }
        }
        let label = format!("Edit {}", old.name);
        let changed = ty.clone();
        self.apply_with(|state| {
            let store = &mut state.properties;
            if let Some(slot) = store
                .types
                .iter_mut()
                .find(|t| same_name(&t.name, &old.name))
            {
                *slot = ty.clone();
            }
            if ty.name != old.name {
                let renamed = ty.name.clone();
                store.change_type_uses(&old.name, |p| p.ty = renamed.clone());
            }
            Ok((label, (), false))
        })?;
        Ok(changed)
    }

    /// Removes an own type (the `remove_property_type` command): its
    /// properties keep their values under its base type. The number of
    /// them. One undo step.
    pub fn remove_property_type(&mut self, name: &str) -> Result<usize, ModelError> {
        let store = &self.state.properties;
        let ty = store
            .own_type(name)
            .cloned()
            .ok_or_else(|| invalid(format!("there is no own property type {name}")))?;
        let count = store.uses_of(&ty.name).len();
        let label = format!("Remove {}", ty.name);
        self.apply_with(|state| {
            let store = &mut state.properties;
            store.types.retain(|t| !same_name(&t.name, &ty.name));
            let base = ty.base.as_str().to_owned();
            let unit = ty.unit.clone();
            store.change_type_uses(&ty.name, |p| {
                p.ty = base.clone();
                // A number keeps the label its type gave it.
                if ty.base == BaseType::Number && p.unit.is_none() {
                    p.unit = unit.clone();
                }
            });
            Ok((label, (), false))
        })?;
        Ok(count)
    }

    // What the document works out.

    /// The values the document works out for an owner (never stored): a
    /// body's volume, area, mass and material, a component's volume, area
    /// and mass (with its sub-components', mitcad#4789), a BUILD member's
    /// length and its Kind, when `computed`; a component's library data
    /// and its BOM Structure always
    /// (cheap; mitcad#1985). `row`: the component's parts list row, when
    /// the caller has it.
    fn derived_properties(
        &self,
        owner: PropertyOwner,
        computed: bool,
        row: Option<&PartsListRow>,
    ) -> Vec<ShownProperty> {
        let mut out = Vec::new();
        let mut push =
            |set: &str, key: &str, base: BaseType, value: PropertyValue, source: Source| {
                out.push(ShownProperty {
                    set: set.to_owned(),
                    property: Property::new(key, base, value, source),
                    read_only: source == Source::Computed,
                    inherited: false,
                    overrides: false,
                    library: None,
                    library_source: Source::Library,
                    filled: None,
                });
            };
        let number = PropertyValue::Number;
        match owner {
            PropertyOwner::Body(b) if computed => {
                let Some(shape) = self.body_shape(b) else {
                    return out;
                };
                // A body without a material anywhere has none and no mass
                // (mitcad#1817): never steel unasked.
                let (material, source) = self.body_material(b, None);
                let material = (source != MaterialSource::Default).then_some(material);
                if let Ok(mass) = self.kernel().mass_properties(shape) {
                    let c = Source::Computed;
                    push(
                        COMPUTED_SET,
                        "Volume",
                        BaseType::Volume,
                        number(mass.volume),
                        c,
                    );
                    push(COMPUTED_SET, "Area", BaseType::Area, number(mass.area), c);
                    // The body's own mass override first (mitcad#5822),
                    // also without a material.
                    let manual = self
                        .mass_in_effect(&super::MassTarget::Body(b))
                        .map(|manual| manual.mass);
                    if let Some(kg) = manual
                        .or_else(|| material.map(|material| mass.volume * material.density * 1e-6))
                    {
                        push(COMPUTED_SET, "Mass", BaseType::Mass, number(kg), c);
                    }
                }
                push(
                    COMPUTED_SET,
                    "Material",
                    BaseType::Text,
                    PropertyValue::Text(
                        material.map_or_else(|| NO_MATERIAL.to_owned(), |m| m.name.to_owned()),
                    ),
                    Source::Computed,
                );
                // A Flex item's body has its routed length (mitcad#1713).
                if let Some(flex) = self.flex_length(b.feature) {
                    push(
                        COMPUTED_SET,
                        "Length",
                        BaseType::Length,
                        number(flex.length),
                        Source::Computed,
                    );
                }
                // A sheet metal body has its Sheet Rules' thickness
                // (mitcad#4504), a wing's rib its own (mitcad#7196).
                if let Some(thickness) = self.part_thickness(b) {
                    push(
                        COMPUTED_SET,
                        "Thickness",
                        BaseType::Length,
                        number(thickness),
                        Source::Computed,
                    );
                }
                // Its component's file (mitcad#6006): the root's or a
                // linked component's.
                if let Some(name) = self.body_file_name(b) {
                    push(
                        COMPUTED_SET,
                        FILE_NAME_KEY,
                        BaseType::Text,
                        PropertyValue::Text(name),
                        Source::Computed,
                    );
                }
            }
            PropertyOwner::Component(c) => {
                self.component_library_values(c, row, &mut push);
                if computed {
                    self.component_computed_values(c, row, &mut push);
                }
            }
            _ => {}
        }
        // A component's BOM Structure (mitcad#1985): worked out, as a
        // library's values are; the user's stored choice overrides it.
        if let PropertyOwner::Component(c) = owner {
            out.push(ShownProperty {
                set: BOM_SET.to_owned(),
                property: Property::new(
                    BOM_STRUCTURE_KEY,
                    BaseType::Text,
                    PropertyValue::Text(self.bom_structure_default(c, row).as_str().to_owned()),
                    Source::Computed,
                ),
                read_only: false,
                inherited: false,
                overrides: false,
                library: None,
                library_source: Source::Library,
                filled: None,
            });
            // Its Manufacturing Method (mitcad#7292): Automatic, shown as
            // the method it works out.
            out.push(ShownProperty {
                set: BOM_SET.to_owned(),
                property: Property::new(
                    MANUFACTURING_METHOD_KEY,
                    BaseType::Text,
                    PropertyValue::Text(super::AUTOMATIC_METHOD.to_owned()),
                    Source::Computed,
                ),
                read_only: false,
                inherited: false,
                overrides: false,
                library: None,
                library_source: Source::Library,
                filled: Some(self.automatic_method_text(c, row)),
            });
        }
        out
    }

    /// The values the document works out for an owner, alone (no library
    /// data, no BOM Structure): what a property's reference to a computed
    /// value reads (mitcad#4504). An occurrence's are its component's.
    pub(super) fn computed_values(&self, owner: PropertyOwner) -> Vec<Property> {
        let owner = match owner {
            PropertyOwner::Occurrence(o) => match self.assembly().occurrence(o) {
                Some(occurrence) => PropertyOwner::Component(occurrence.component),
                None => return Vec::new(),
            },
            other => other,
        };
        match owner {
            PropertyOwner::Component(c) => {
                let mut out = Vec::new();
                self.component_computed_values(c, None, &mut |_, key, base, value, source| {
                    out.push(Property::new(key, base, value, source));
                });
                out
            }
            _ => self
                .derived_properties(owner, true, None)
                .into_iter()
                .filter(|shown| shown.property.source == Source::Computed)
                .map(|shown| shown.property)
                .collect(),
        }
    }

    /// The thickness of a sheet metal body at the marker (mitcad#4504): its
    /// Sheet Rules'; none for another body.
    fn sheet_thickness(&self, body: BodyUid) -> Option<f64> {
        if !self.is_sheet_metal_body(body) {
            return None;
        }
        let result = self.last_result();
        let state = result.sheets.get(&body)?;
        result
            .sheet_rules
            .get(&state.value.rules)
            .map(|rules| rules.value.thickness)
    }

    /// The thickness of a body made of a sheet: a sheet metal body's, or
    /// that of a rib of a Wing Structure (mitcad#7196).
    fn part_thickness(&self, body: BodyUid) -> Option<f64> {
        self.sheet_thickness(body)
            .or_else(|| self.structure_part(body)?.thickness)
    }

    /// The bodies a component's computed Volume, Area and Mass count
    /// (mitcad#4789): its own and those of every occurrence below it, at
    /// every depth, each placement once (a component placed twice counts
    /// twice), linked components' included, hidden ones too (a total of
    /// the design, not of the view). Each with the occurrence path from
    /// the root its material is looked up by (none for the root's own
    /// bodies), as Physical Properties takes them: a machined occurrence
    /// counts its pieces, a linked design's envelope its shared body.
    /// The component's first placement stands for it (not one a Remove
    /// Component step ended, mitcad#8216); a component placed nowhere
    /// counts its own bodies alone. A wing's outer shape that only
    /// is its structure's reference counts nowhere (mitcad#7196).
    fn counted_bodies(&self, c: ComponentUid) -> Vec<(BodyUid, Option<Vec<OccurrenceUid>>)> {
        let assembly = &*self.live_assembly();
        let Ok(placed) = crate::links::first_path(assembly, c, None) else {
            return self
                .physical_component_bodies(c)
                .into_iter()
                .map(|body| (body, None))
                .collect();
        };
        let machined = &self.result.machined;
        let bodies = |path: &[OccurrenceUid], component: ComponentUid| {
            machined.shown(path, self.physical_component_bodies(component))
        };
        // Where the bodies are placed does not change what they measure.
        assembly
            .instances_at(
                &|_| crate::transform::Transform::IDENTITY,
                &self.result.joints.flexed,
                &bodies,
            )
            .into_iter()
            .filter(|i| i.path.starts_with(&placed))
            .map(|i| (i.body, (!i.path.is_empty()).then_some(i.path)))
            .collect()
    }

    /// A component's computed values: its volume, area and mass (its
    /// bodies and those of the occurrences below it, mitcad#4789,
    /// [`Document::counted_bodies`]), a BUILD member's length and its Kind
    /// (mitcad#1980), its sheet metal bodies' thickness (mitcad#4504).
    fn component_computed_values(
        &self,
        c: ComponentUid,
        row: Option<&PartsListRow>,
        push: &mut impl FnMut(&str, &str, BaseType, PropertyValue, Source),
    ) {
        let number = PropertyValue::Number;
        let mut volume = 0.0;
        let mut area = 0.0;
        let mut kg = 0.0;
        let mut measured = 0;
        let mut without_material = 0;
        // Its own sheet metal bodies' and ribs' thicknesses (mitcad#4504):
        // one when they all have the same.
        let mut thicknesses: Vec<f64> = Vec::new();
        // The design's bodies, each measured once however often it is
        // placed; bodies of imports in progress are no bodies of the
        // design.
        let mut shapes: HashMap<BodyUid, (&K::Shape, Option<MassProperties>)> = HashMap::new();
        for body in self.bodies() {
            if self.body_component(body.uid) == Some(c)
                && let Some(thickness) = self.part_thickness(body.uid)
                && !thicknesses.iter().any(|t| (t - thickness).abs() < 1e-9)
            {
                thicknesses.push(thickness);
            }
            shapes.insert(body.uid, (body.shape, None));
        }
        // Mass overrides (mitcad#5822): the component's own definition's
        // stands for all it holds; else one below it stands for its
        // subtree once, a body's for the body.
        let own = (!c.is_root())
            .then(|| self.mass_in_effect(&super::MassTarget::Component(c)))
            .flatten()
            .map(|manual| manual.mass);
        let above = crate::links::first_path(self.assembly(), c, None)
            .map(|path| path.len())
            .unwrap_or(0);
        let mut counted_overrides: HashSet<(Vec<OccurrenceUid>, Vec<BodyUid>)> = HashSet::new();
        for (body, path) in self.counted_bodies(c) {
            let Some((shape, measure)) = shapes.get_mut(&body) else {
                continue;
            };
            let manual = self.applied_mass_override(
                body,
                path.as_deref().unwrap_or_default(),
                if c.is_root() { 0 } else { above + 1 },
            );
            let mass = match *measure {
                Some(mass) => mass,
                None => match self.kernel().mass_properties(*shape) {
                    Ok(mass) => {
                        *measure = Some(mass);
                        mass
                    }
                    Err(_) => continue,
                },
            };
            let (material, source) = self.body_material(body, path.as_deref());
            volume += mass.volume;
            area += mass.area;
            match manual {
                Some(manual) => {
                    // A component's override once per placement of it.
                    let first = manual
                        .group(path.as_deref().unwrap_or_default())
                        .is_none_or(|group| counted_overrides.insert(group));
                    if first {
                        kg += manual.value.mass;
                    }
                }
                None if source == MaterialSource::Default => without_material += 1,
                None => kg += mass.volume * material.density * 1e-6,
            }
            measured += 1;
        }
        if measured > 0 || own.is_some() {
            let s = Source::Computed;
            if measured > 0 {
                push(COMPUTED_SET, "Volume", BaseType::Volume, number(volume), s);
                push(COMPUTED_SET, "Area", BaseType::Area, number(area), s);
            }
            // No mass while a counted body has no material (mitcad#1817)
            // and no override stands for it.
            if let Some(kg) = own.or((without_material == 0).then_some(kg)) {
                push(COMPUTED_SET, "Mass", BaseType::Mass, number(kg), s);
            }
        }
        if let Some(length) = self.part_info(c).and_then(|info| info.length) {
            let s = Source::Computed;
            push(
                COMPUTED_SET,
                "Length",
                BaseType::Length,
                number(length.1),
                s,
            );
        }
        if let [thickness] = thicknesses.as_slice() {
            push(
                COMPUTED_SET,
                "Thickness",
                BaseType::Length,
                number(*thickness),
                Source::Computed,
            );
        }
        push(
            COMPUTED_SET,
            "Kind",
            BaseType::Text,
            PropertyValue::Text(self.component_kind(c, row).as_str().to_owned()),
            Source::Computed,
        );
        // The design's file name for the root, a linked component's file
        // name; none for a component kept in the design (mitcad#6006).
        if let Some(name) = self.component_file_name(c) {
            push(
                COMPUTED_SET,
                FILE_NAME_KEY,
                BaseType::Text,
                PropertyValue::Text(name),
                Source::Computed,
            );
        }
    }

    /// A component's library data: a library or BUILD part's designation,
    /// supplier, part number, library and version, and a BUILD part's
    /// material and grade.
    fn component_library_values(
        &self,
        component: ComponentUid,
        row: Option<&PartsListRow>,
        push: &mut impl FnMut(&str, &str, BaseType, PropertyValue, Source),
    ) {
        if component.is_root() {
            return;
        }
        let looked_up;
        let row = match row {
            Some(row) => Some(row),
            None => {
                looked_up = self
                    .parts_list()
                    .into_iter()
                    .find(|r| r.component == component);
                looked_up.as_ref()
            }
        };
        let info = self.part_info(component);
        let Some(row) = row.filter(|r| r.library.is_some() || info.is_some()) else {
            return;
        };
        let mut text = |key: &str, value: &str| {
            if !value.trim().is_empty() {
                push(
                    LIBRARY_SET,
                    key,
                    BaseType::Text,
                    PropertyValue::Text(value.trim().to_owned()),
                    Source::Library,
                );
            }
        };
        text("Designation", row.designation.as_str());
        // The library's supplier, not the parts list's: a Supplier of the
        // component's own comes first there (mitcad#3538).
        text(
            "Supplier",
            row.library.as_ref().map_or("", |l| l.supplier.as_str()),
        );
        // The entry's own number, not the parts list's: a number of the
        // component's own comes first there (mitcad#2138).
        text(
            "Part number",
            self.library_part_number(component)
                .unwrap_or_default()
                .as_str(),
        );
        if let Some(library) = &row.library {
            text("Library", library.library.as_str());
            text("Version", library.version_text().as_str());
        }
        // A part whose library does not allow printing it as a service
        // (mitcad#2214); nothing is shown for a printable one.
        if self.non_printable_record(component).is_some() {
            text("Print service", "Not for print services");
        }
        if let Some(info) = &info
            && let Some(material) = &info.meta.material
        {
            let name = if material.species.is_empty() {
                &material.product
            } else {
                &material.species
            };
            text("Material", name.as_str());
            text(
                "Grade",
                info.record
                    .grade
                    .as_deref()
                    .unwrap_or(material.grade.as_str()),
            );
            text("Finish", material.finish.as_str());
        }
    }

    /// What one level shows: stored properties, then the ones worked out
    /// that no stored one of the same set and key overrides.
    fn level_properties(
        &self,
        owner: PropertyOwner,
        computed: bool,
        row: Option<&PartsListRow>,
    ) -> Vec<ShownProperty> {
        let mut shown: Vec<ShownProperty> = Vec::new();
        for group in self.state.properties.sets(owner) {
            for property in &group.properties {
                // A value that refers to other values, filled in
                // (mitcad#4504); a number's parameter reference with the
                // property's own decimals and unit (mitcad#5434).
                let filled = self.filled_property(owner, property, ValueStyle::SHOWN);
                shown.push(ShownProperty {
                    set: group.name.clone(),
                    property: property.clone(),
                    read_only: false,
                    inherited: false,
                    overrides: false,
                    library: None,
                    library_source: Source::Library,
                    filled,
                });
            }
        }
        for derived in self.derived_properties(owner, computed, row) {
            let stored = shown.iter().position(|s| {
                same_name(&s.set, &derived.set) && same_name(&s.property.key, &derived.property.key)
            });
            match stored {
                Some(i) => {
                    if !shown[i].property.value.same(&derived.property.value) {
                        shown[i].library = Some(derived.property.value);
                        shown[i].library_source = derived.property.source;
                    }
                }
                None => shown.push(derived),
            }
        }
        // Only a component that is made here has a Manufacturing Method
        // (mitcad#7292).
        let made = matches!(owner, PropertyOwner::Component(c)
            if self.has_manufacturing_method(c, row));
        if !made {
            shown.retain(|s| !is_manufacturing_method(&s.set, &s.property.key));
        }
        shown
    }

    /// An occurrence's properties: its component's as inherited, its own
    /// over them.
    fn occurrence_properties(
        &self,
        occurrence: crate::ids::OccurrenceUid,
        computed: bool,
    ) -> Vec<ShownProperty> {
        let Some(component) = self.assembly().occurrence(occurrence).map(|o| o.component) else {
            return Vec::new();
        };
        let mut shown: Vec<ShownProperty> = self
            .level_properties(PropertyOwner::Component(component), computed, None)
            .into_iter()
            .map(|mut s| {
                s.inherited = true;
                // An occurrence has no method of its own (mitcad#7292).
                s.read_only |= is_manufacturing_method(&s.set, &s.property.key);
                s
            })
            .collect();
        for own in self.level_properties(PropertyOwner::Occurrence(occurrence), false, None) {
            let inherited = shown.iter().position(|s| {
                !s.read_only
                    && same_name(&s.set, &own.set)
                    && same_name(&s.property.key, &own.property.key)
            });
            match inherited {
                Some(i) => {
                    shown[i] = ShownProperty {
                        overrides: true,
                        ..own
                    };
                }
                None => shown.push(own),
            }
        }
        shown
    }

    /// The properties shown for an owner on its level.
    pub(crate) fn shown_properties(
        &self,
        owner: PropertyOwner,
        computed: bool,
    ) -> Vec<ShownProperty> {
        match owner {
            PropertyOwner::Occurrence(o) => self.occurrence_properties(o, computed),
            _ => self.level_properties(owner, computed, None),
        }
    }

    /// A shown property as the queries give it.
    pub(crate) fn property_json(&self, shown: &ShownProperty) -> Value {
        let store = &self.state.properties;
        let p = &shown.property;
        let base = store.base_of(&p.ty).unwrap_or(BaseType::Text);
        let own = store.own_type(&p.ty);
        let unit = self.property_unit(&p.ty);
        let label = p
            .unit
            .as_deref()
            .or_else(|| own.and_then(|t| t.unit.as_deref()));
        let text = |v: &PropertyValue| format_value(base, v, unit, label);
        // A value that refers to other values shows them filled in
        // (mitcad#4504); a number or quantity with its own or the design's
        // decimals, grouped by three when the design says so (mitcad#4791);
        // a stored one on Automatic with the design's Decimals
        // (mitcad#5675).
        let shown_text = match &shown.filled {
            Some(filled) => filled.text.clone(),
            None => self.state.value_text(
                base,
                &p.value,
                self.state.property_decimals(base, p),
                unit,
                label,
                ValueStyle::SHOWN,
            ),
        };
        let mut value = json!({
            "set": shown.set,
            "key": p.key,
            "type": p.ty,
            "base": base.as_str(),
            "value": p.value.to_json(),
            "text": shown_text,
            "source": p.source.as_str(),
            "read_only": shown.read_only,
            "inherited": shown.inherited,
            "overrides": shown.overrides,
            "edited": p.edited() || shown.library.is_some(),
        });
        match unit {
            Some(unit) => value["unit"] = json!(unit.symbol()),
            None => {
                if let Some(label) = label.filter(|_| base == BaseType::Number) {
                    value["unit"] = json!(label);
                }
            }
        }
        // The value as written, and the names it refers to that name
        // nothing (mitcad#4504).
        if is_manufacturing_method(&shown.set, &p.key) {
            // Automatic is shown as what it works out, and chosen by its
            // own name (mitcad#7292).
            let plain = text(&p.value);
            if plain != value["text"] {
                value["edit_text"] = json!(plain);
            }
        } else if let Some(filled) = &shown.filled {
            value["written"] = json!(text(&p.value));
            if !filled.missing.is_empty() {
                value["missing"] = json!(filled.missing);
            }
            // Also a number's parameter whose unit does not fit
            // (mitcad#5434).
            if let Some(warning) = filled_warning(filled) {
                value["warning"] = json!(warning);
            }
        } else {
            // A number shown rounded or grouped (mitcad#4791) is edited as
            // its value, ungrouped.
            let plain = text(&p.value);
            if plain != value["text"] {
                value["edit_text"] = json!(plain);
            }
        }
        // Its own decimals (mitcad#4791).
        if let Some(decimals) = p.decimals {
            value["decimals"] = json!(decimals);
        }
        // What the source gave, where the value differs from it.
        if let Some(imported) = &p.imported {
            value["source_value"] = json!(text(imported));
        } else if let Some(library) = &shown.library {
            value["source_value"] = json!(text(library));
            value["source_of_value"] = json!(shown.library_source.as_str());
        }
        if let Some(own) = own.filter(|t| !t.values.is_empty()) {
            value["choices"] = json!(own.values.iter().map(text).collect::<Vec<_>>());
        } else if is_bom_structure(&shown.set, &p.key) {
            // BOM Structure is one of five (mitcad#1985).
            value["choices"] = json!(
                super::BomStructure::ALL
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
            );
        } else if is_manufacturing_method(&shown.set, &p.key) {
            value["choices"] = json!(super::manufacturing_method_choices());
        }
        // A print setting's plain name (mitcad#640); the key is its tooltip.
        if let Some(name) = super::print_key_name(&shown.set, &p.key) {
            value["name"] = json!(name);
        }
        value
    }

    /// One level of the `property_sets` query: the owner, its name and its
    /// sets with their properties.
    pub fn property_level_json(&self, owner: PropertyOwner, computed: bool) -> Value {
        let name = match owner {
            PropertyOwner::Component(c) => self.assembly().name(c),
            PropertyOwner::Occurrence(o) => self.assembly().occurrence_name(o),
            PropertyOwner::Body(b) => self.body_name(b),
        };
        let mut sets: Vec<(String, Vec<Value>)> = Vec::new();
        for shown in self.shown_properties(owner, computed) {
            let value = self.property_json(&shown);
            match sets
                .iter_mut()
                .find(|(name, _)| same_name(name, &shown.set))
            {
                Some((_, properties)) => properties.push(value),
                None => sets.push((shown.set.clone(), vec![value])),
            }
        }
        self.add_standing_rows(owner, &mut sets);
        let sets: Vec<Value> = sets
            .into_iter()
            .map(|(name, properties)| json!({"name": name, "properties": properties}))
            .collect();
        let mut value = json!({
            "level": owner.level().as_str(),
            "owner": owner,
            "name": name,
            "sets": sets,
        });
        if let PropertyOwner::Occurrence(o) = owner
            && let Some(occurrence) = self.assembly().occurrence(o)
        {
            value["component"] = json!(occurrence.component);
        }
        value
    }

    /// The standing rows of an owner's level (mitcad#2138): a component's
    /// (not the root's, the design, which no parts list lists) are `Part
    /// number` and `Description`; a body listed on its own in the bill of
    /// materials has its `Part number` (mitcad#3538); an occurrence and
    /// another body have none.
    pub(crate) fn standing_keys(&self, owner: PropertyOwner) -> &'static [&'static str] {
        match owner {
            PropertyOwner::Component(c) if !c.is_root() => &STANDING_KEYS,
            PropertyOwner::Body(b) if self.body_listed_alone(b) => &BODY_STANDING_KEYS,
            _ => &[],
        }
    }

    /// Where a bill of materials' cell of `owner` is set (mitcad#3538):
    /// the set and the key of its column `key` (`Key` or `Set/Key`, as the
    /// `parts_list` query's property columns, and `Part number` and
    /// `Supplier`). The set the owner stores the key in (its own sets
    /// before a Library set), else the one the key names, else Identity;
    /// none for a value worked out or a library's alone (its Computed and
    /// Library sets, a computed key, `Designation`, `Library`, `Version`,
    /// `License` and the other library data), which stay read-only.
    pub fn bom_cell_target(&self, owner: PropertyOwner, key: &str) -> Option<(String, String)> {
        let (set, name) = set_and_key(key);
        if name.is_empty() {
            return None;
        }
        if let Some(set) = set {
            if set.is_empty() || same_name(set, COMPUTED_SET) || same_name(set, LIBRARY_SET) {
                return None;
            }
            if is_bom_structure(set, name) {
                return Some((BOM_SET.to_owned(), BOM_STRUCTURE_KEY.to_owned()));
            }
            if is_manufacturing_method(set, name) {
                return self.method_cell_target(owner);
            }
            return Some((set.to_owned(), name.to_owned()));
        }
        if same_name(name, MANUFACTURING_METHOD_KEY) {
            return self.method_cell_target(owner);
        }
        if same_name(name, BOM_STRUCTURE_KEY) {
            return matches!(owner, PropertyOwner::Component(c) if !c.is_root())
                .then(|| (BOM_SET.to_owned(), BOM_STRUCTURE_KEY.to_owned()));
        }
        let stored = self.state.properties.sets(owner);
        if let Some((group, property)) = stored
            .iter()
            .filter(|group| !same_name(&group.name, LIBRARY_SET))
            .find_map(|group| {
                group
                    .properties
                    .iter()
                    .find(|p| same_name(&p.key, name))
                    .map(|p| (group, p))
            })
        {
            return Some((group.name.clone(), property.key.clone()));
        }
        const SOURCE_KEYS: [&str; 7] = [
            "Designation",
            "Library",
            "Version",
            "License",
            "Grade",
            "Finish",
            "Print service",
        ];
        if COMPUTED_KEYS.iter().any(|k| same_name(k, name))
            || SOURCE_KEYS.iter().any(|k| same_name(k, name))
        {
            return None;
        }
        // The set another owner of the design keeps the key in, so that
        // a column's values stay in one set.
        let shared = self
            .state
            .properties
            .owners
            .values()
            .flat_map(|sets| sets.iter())
            .filter(|group| {
                !same_name(&group.name, LIBRARY_SET) && !same_name(&group.name, COMPUTED_SET)
            })
            .find(|group| group.properties.iter().any(|p| same_name(&p.key, name)))
            .map(|group| group.name.clone());
        Some((
            shared.unwrap_or_else(|| IDENTITY_SET.to_owned()),
            name.to_owned(),
        ))
    }

    /// Where a bill of materials' Manufacturing Method cell is set
    /// (mitcad#7292): in the component; none for a component that has no
    /// method and for a body, which shows its component's.
    fn method_cell_target(&self, owner: PropertyOwner) -> Option<(String, String)> {
        matches!(owner, PropertyOwner::Component(c) if self.has_manufacturing_method(c, None))
            .then(|| (BOM_SET.to_owned(), MANUFACTURING_METHOD_KEY.to_owned()))
    }

    /// The text of an owner's own property `Key` or `Set/Key` as the
    /// property sets show it (mitcad#3538: a body listed on its own shows
    /// its own values in the bill of materials' property columns); none
    /// for a property it does not store.
    pub fn owner_property_text(&self, owner: PropertyOwner, key: &str) -> Option<String> {
        let (set, name) = set_and_key(key);
        self.level_properties(owner, false, None)
            .iter()
            .filter(|s| !s.read_only)
            .find(|s| {
                same_name(&s.property.key, name) && set.is_none_or(|set| same_name(set, &s.set))
            })
            .map(|s| self.shown_text(owner, s, ValueStyle::SHOWN))
    }

    /// [`Document::owner_property_text`] with its numbers never grouped
    /// (mitcad#4791): what a bill of materials' CSV export writes.
    pub fn owner_property_text_plain(&self, owner: PropertyOwner, key: &str) -> Option<String> {
        let (set, name) = set_and_key(key);
        self.level_properties(owner, false, None)
            .iter()
            .filter(|s| !s.read_only)
            .find(|s| {
                same_name(&s.property.key, name) && set.is_none_or(|set| same_name(set, &s.set))
            })
            .map(|s| self.shown_text(owner, s, ValueStyle::PLAIN))
    }

    /// A shown property's value of `owner`'s level as text in `style`
    /// (mitcad#4791): a value that refers to others filled in
    /// (mitcad#4504); a number or quantity with its own decimals, else a
    /// mass, area or volume with the design's, and a stored number, length
    /// or angle too (mitcad#5675); a number with the style's
    /// separator, grouped by three when the style and the design's
    /// Thousands separator say so; a text, a whole number or a yes/no as
    /// it is.
    fn shown_text(&self, owner: PropertyOwner, shown: &ShownProperty, style: ValueStyle) -> String {
        let p = &shown.property;
        if let Some(filled) = &shown.filled {
            return if style == ValueStyle::SHOWN {
                filled.text.clone()
            } else {
                self.filled_property(owner, p, style)
                    .map_or_else(|| filled.text.clone(), |f| f.text)
            };
        }
        let store = &self.state.properties;
        let base = store.base_of(&p.ty).unwrap_or(BaseType::Text);
        let label = p
            .unit
            .as_deref()
            .or_else(|| store.own_type(&p.ty).and_then(|t| t.unit.as_deref()));
        self.state.value_text(
            base,
            &p.value,
            self.state.property_decimals(base, p),
            self.property_unit(&p.ty),
            label,
            style,
        )
    }

    /// A component's standing rows (mitcad#2138): `Part number` and
    /// `Description` in [`IDENTITY_SET`] with an empty value while the
    /// component stores no property of that key in any set (one stored is
    /// listed in its own row instead), so that they are typed in place.
    /// Only in the `property_sets` query: nothing is stored, and the
    /// lists, the searches and an occurrence's inherited values do not see
    /// them. The Identity set comes first when the component has none.
    fn add_standing_rows(&self, owner: PropertyOwner, sets: &mut Vec<(String, Vec<Value>)>) {
        let stored = self.state.properties.sets(owner);
        for key in self.standing_keys(owner) {
            let has = stored
                .iter()
                .flat_map(|group| group.properties.iter())
                .any(|p| same_name(&p.key, key));
            if has {
                continue;
            }
            let shown = ShownProperty {
                set: IDENTITY_SET.to_owned(),
                property: Property::new(
                    key,
                    BaseType::Text,
                    PropertyValue::Text(String::new()),
                    Source::User,
                ),
                read_only: false,
                inherited: false,
                overrides: false,
                library: None,
                library_source: Source::Library,
                filled: None,
            };
            let mut value = self.property_json(&shown);
            value["standing"] = json!(true);
            match sets
                .iter_mut()
                .find(|(name, _)| same_name(name, IDENTITY_SET))
            {
                Some((_, properties)) => properties.push(value),
                None => sets.insert(0, (IDENTITY_SET.to_owned(), vec![value])),
            }
        }
    }

    /// The `property_types` query: the standard types and the design's
    /// own, each own type with its values as numbers and text and how many
    /// properties use it.
    pub fn property_types_json(&self) -> Value {
        let store = &self.state.properties;
        let standard: Vec<&str> = BaseType::ALL.iter().map(|t| t.as_str()).collect();
        let types: Vec<Value> = store
            .types
            .iter()
            .map(|t| {
                let unit = self.property_unit(&t.name);
                let label = t.unit.as_deref();
                let text = |v: &PropertyValue| format_value(t.base, v, unit, label);
                let values: Vec<Value> = t
                    .values
                    .iter()
                    .map(|v| json!({"value": v.to_json(), "text": text(v)}))
                    .collect();
                json!({
                    "name": t.name,
                    "base": t.base.as_str(),
                    "values": values,
                    "unit": t.unit,
                    "default": t.default.as_ref().map(|v| json!({"value": v.to_json(), "text": text(v)})),
                    "description": t.description,
                    "uses": store.uses_of(&t.name).len(),
                })
            })
            .collect();
        json!({"standard": standard, "types": types})
    }

    /// The `property_search` query: every component, occurrence (with its
    /// inherited values) and body at the marker that has a property the
    /// search matches (`FireRating = EI60`, `Pset_WallCommon/FireRating`,
    /// `Mass > 10 kg`); computed values only when the search names one.
    pub fn property_search_json(&self, text: &str) -> Result<Value, String> {
        let filter = PropertyFilter::parse(text)?;
        let computed = filter
            .set
            .as_deref()
            .is_none_or(|s| same_name(s, COMPUTED_SET))
            && COMPUTED_KEYS.iter().any(|k| same_name(k, &filter.key));
        let context = self.parameters().context();
        // Not what a Remove Component step ended (mitcad#8216).
        let a = self.live_assembly();
        let mut owners: Vec<PropertyOwner> = vec![PropertyOwner::Component(ComponentUid::ROOT)];
        owners.extend(
            a.components
                .iter()
                .filter(|c| a.ended().is_empty() || !self.state.is_removed(c.uid))
                .map(|c| PropertyOwner::Component(c.uid)),
        );
        owners.extend(
            a.occurrences
                .iter()
                .map(|o| PropertyOwner::Occurrence(o.uid)),
        );
        owners.extend(
            self.live_bodies()
                .iter()
                .map(|b| PropertyOwner::Body(b.uid)),
        );
        let store = &self.state.properties;
        let mut matches = Vec::new();
        for owner in owners {
            for shown in self.shown_properties(owner, computed) {
                let p = &shown.property;
                if !filter.names(&shown.set, &p.key) {
                    continue;
                }
                let base = store.base_of(&p.ty).unwrap_or(BaseType::Text);
                let unit = self.property_unit(&p.ty);
                // A value that refers to others by what it shows
                // (mitcad#4504); a number's parameter reference by the
                // parameter's value (mitcad#5434).
                let filled = match self.state.number_reference(p) {
                    Some(NumberReference::Value(v)) => Some(PropertyValue::Number(v)),
                    _ => shown
                        .filled
                        .as_ref()
                        .map(|f| PropertyValue::Text(f.text.clone())),
                };
                if !filter.matches(base, filled.as_ref().unwrap_or(&p.value), unit, &context) {
                    continue;
                }
                let mut found = self.property_level_header(owner);
                found["set"] = json!(shown.set);
                found["key"] = json!(p.key);
                found["text"] = self.property_json(&shown)["text"].clone();
                found["inherited"] = json!(shown.inherited);
                matches.push(found);
                break;
            }
        }
        Ok(json!({"matches": matches}))
    }

    /// An owner's level, id, name and component (of an occurrence or body).
    fn property_level_header(&self, owner: PropertyOwner) -> Value {
        let a = self.assembly();
        let (name, component) = match owner {
            PropertyOwner::Component(c) => (a.name(c), None),
            PropertyOwner::Occurrence(o) => (
                a.occurrence_name(o),
                a.occurrence(o).map(|occurrence| occurrence.component),
            ),
            PropertyOwner::Body(b) => (self.body_name(b), self.body_component(b)),
        };
        let mut value = json!({"level": owner.level().as_str(), "owner": owner, "name": name});
        if let Some(component) = component {
            value["component"] = json!(component);
        }
        value
    }

    /// The text of a component's property for a parts list column: `key`
    /// is `Key` or `Set/Key`; stored, library and computed values alike,
    /// as Property Sets shows them (own decimals, the design's decimals,
    /// grouped by three when the design says so, mitcad#4791).
    pub fn component_property_text(
        &self,
        component: ComponentUid,
        row: &PartsListRow,
        key: &str,
    ) -> Option<String> {
        self.component_property_of(component, Some(row), key)
    }

    /// [`Document::component_property_text`] with its numbers never
    /// grouped (mitcad#4791): what a bill of materials' CSV export writes,
    /// so that a spreadsheet reads them as numbers.
    pub fn component_property_text_plain(
        &self,
        component: ComponentUid,
        row: &PartsListRow,
        key: &str,
    ) -> Option<String> {
        self.component_property_with(component, Some(row), key, ValueStyle::PLAIN)
    }

    /// [`Document::component_property_text`] as a drawing's parts list
    /// shows it (mitcad#3370): a mass, area or volume number (its Mass
    /// column) with the design's decimals of physical quantities when it
    /// has them, as a title block shows it; a stored text (a weighed note)
    /// and other values as they are. A number value with the drawing's
    /// decimal `separator` (mitcad#4118), a text as typed.
    pub fn component_property_text_for_list(
        &self,
        component: ComponentUid,
        row: &PartsListRow,
        key: &str,
        separator: DecimalSeparator,
    ) -> Option<String> {
        self.component_property_with(component, Some(row), key, ValueStyle::shown(separator))
    }

    /// A mass in kilograms as the design's properties write it (its mass
    /// unit), for a drawing's title block (mitcad#707 phase 4): with the
    /// design's decimals of physical quantities when it has them
    /// (mitcad#3189), the drawing's decimal `separator` (mitcad#4118) and
    /// its digits grouped by three when the design says so (mitcad#4791).
    pub fn mass_text(&self, kg: f64, separator: DecimalSeparator) -> String {
        self.state.value_text(
            BaseType::Mass,
            &PropertyValue::Number(kg),
            None,
            self.property_unit(BaseType::Mass.as_str()),
            None,
            ValueStyle::shown(separator),
        )
    }

    /// [`Document::component_property_of`] as a drawing's title block
    /// shows it (mitcad#3189): a mass, area or volume number with the
    /// design's decimals of physical quantities when it has them; text
    /// (a weighed note) and other values as they are. A number value with
    /// the drawing's decimal `separator` (mitcad#4118), a text as typed.
    pub fn component_property_for_title(
        &self,
        component: ComponentUid,
        key: &str,
        separator: DecimalSeparator,
    ) -> Option<String> {
        self.component_property_with(component, None, key, ValueStyle::shown(separator))
    }

    /// [`Document::component_stored_property`] as a drawing's title block
    /// shows it, as [`Document::component_property_for_title`] does: a
    /// stored `Mass` number with the design's decimals and the drawing's
    /// decimal `separator`, a stored text as written.
    pub fn component_stored_property_for_title(
        &self,
        component: ComponentUid,
        key: &str,
        separator: DecimalSeparator,
    ) -> Option<String> {
        self.component_level_text_with(component, None, key, false, ValueStyle::shown(separator))
    }

    /// The text of a component's property, `Key` or `Set/Key`: stored,
    /// library and computed values alike, as Property Sets shows them;
    /// its parts list row looked up when not given (a drawing's title
    /// block, mitcad#707 phase 4).
    pub fn component_property_of(
        &self,
        component: ComponentUid,
        row: Option<&PartsListRow>,
        key: &str,
    ) -> Option<String> {
        self.component_property_with(component, row, key, ValueStyle::SHOWN)
    }

    /// [`Document::component_property_of`] with its numbers in `style`
    /// (mitcad#4791).
    fn component_property_with(
        &self,
        component: ComponentUid,
        row: Option<&PartsListRow>,
        key: &str,
        style: ValueStyle,
    ) -> Option<String> {
        let (set, name) = set_and_key(key);
        let computed = set.is_none_or(|s| same_name(s, COMPUTED_SET))
            && COMPUTED_KEYS.iter().any(|k| same_name(k, name));
        self.component_level_text_with(component, row, key, computed, style)
    }

    /// The text of a component's own property, `Key` or `Set/Key`: stored
    /// or from its library, never one worked out (a drawing's title block
    /// honours a stored `Mass` and works the mass out itself otherwise,
    /// mitcad#722).
    pub fn component_stored_property(&self, component: ComponentUid, key: &str) -> Option<String> {
        self.component_level_text(component, None, key, false)
    }

    fn component_level_text(
        &self,
        component: ComponentUid,
        row: Option<&PartsListRow>,
        key: &str,
        computed: bool,
    ) -> Option<String> {
        self.component_level_text_with(component, row, key, computed, ValueStyle::SHOWN)
    }

    /// [`Document::component_level_text`] with its numbers in `style`
    /// ([`Document::shown_text`]): a drawing's decimal separator
    /// (mitcad#4118), grouped or not (mitcad#4791); a value that refers to
    /// others filled in with them (mitcad#4504); a text, a whole number or
    /// a yes/no as it is.
    fn component_level_text_with(
        &self,
        component: ComponentUid,
        row: Option<&PartsListRow>,
        key: &str,
        computed: bool,
        style: ValueStyle,
    ) -> Option<String> {
        let (set, name) = set_and_key(key);
        let owner = PropertyOwner::Component(component);
        self.level_properties(owner, computed, row)
            .iter()
            .find(|s| {
                same_name(&s.property.key, name) && set.is_none_or(|set| same_name(set, &s.set))
            })
            .map(|s| self.shown_text(owner, s, style))
    }

    /// What a BUILD part's lists show of it, as properties to store in the
    /// [`LIBRARY_SET`] (Convert to Features, mitcad#1815): its library data
    /// (designation, supplier, part number, material, grade), its section
    /// and its length, so that the parts list keeps it as it was listed
    /// when it no longer follows its library.
    #[doc(hidden)]
    pub fn library_snapshot(&self, component: ComponentUid) -> Vec<Property> {
        let mut out: Vec<Property> = self
            .derived_properties(PropertyOwner::Component(component), false, None)
            .into_iter()
            .filter(|shown| same_name(&shown.set, LIBRARY_SET))
            .map(|shown| shown.property)
            .collect();
        if let Some(info) = self.part_info(component) {
            if let Some([width, height]) = info.meta.section_size() {
                out.push(Property::new(
                    "Section",
                    BaseType::Text,
                    PropertyValue::Text(format!(
                        "{} x {} mm",
                        crate::build::round(width),
                        crate::build::round(height)
                    )),
                    Source::Library,
                ));
            }
            if let Some((_, length)) = info.length {
                out.push(Property::new(
                    "Length",
                    BaseType::Length,
                    PropertyValue::Number(length),
                    Source::Library,
                ));
            }
        }
        out
    }
}

/// Whether a set and key name a component's BOM Structure (mitcad#1985).
fn is_bom_structure(set: &str, key: &str) -> bool {
    same_name(set, BOM_SET) && same_name(key, BOM_STRUCTURE_KEY)
}

/// Whether a set and key name a component's Manufacturing Method
/// (mitcad#7292).
fn is_manufacturing_method(set: &str, key: &str) -> bool {
    same_name(set, BOM_SET) && same_name(key, MANUFACTURING_METHOD_KEY)
}

/// Whether a column's `key` (`Key` or `Set/Key`) is a component's
/// Manufacturing Method (mitcad#7292).
pub fn is_method_column(key: &str) -> bool {
    let (set, name) = set_and_key(key);
    is_manufacturing_method(set.unwrap_or(BOM_SET), name)
}

/// A property's `Set/Key` or `Key` split, trimmed.
fn set_and_key(key: &str) -> (Option<&str>, &str) {
    match key.rsplit_once('/') {
        Some((set, key)) => (Some(set.trim()), key.trim()),
        None => (None, key.trim()),
    }
}
