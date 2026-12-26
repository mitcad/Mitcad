// SPDX-License-Identifier: MIT
//! Property values that refer to other values (mitcad#4504): a text value
//! may name, in braces as a title block field does, a parameter
//! (`{param:Length}`) or another property of the same owner (`{Key}`,
//! `{Set/Key}`), the computed ones included (`{Mass}`, `{Volume}`,
//! `{Area}`, `{Thickness}`, `{File name}`, mitcad#6006). The value is
//! stored as written; wherever it
//! is read (Property Sets, the bills of materials, title blocks, Find in
//! Design) it is filled in, a mass, area or volume with the design's
//! decimals of physical quantities. A name that names nothing stays as
//! written and is listed as missing; a value that would refer back to
//! itself is refused when it is set, and one that does so anyway (an
//! older file) stays as written where it closes the circle. A parameter
//! renamed takes its references in properties along, as in drawings, and
//! copied properties refer to the parameters of the copy (mitcad#6735).
//!
//! A parameter's number filled in is grouped by three when the design's
//! Thousands separator is on, as the other numbers of property values are
//! (mitcad#5434); drawings' texts and title block fields take the same
//! text ([`Document::parameter_shown_text`]). A property of a number or
//! quantity type may be exactly one parameter reference
//! (`{param:Length}`, mitcad#5434): kept as written, it reads as the
//! parameter's value with the property's own decimals and unit, as a
//! number typed in would; a parameter whose unit does not fit the type is
//! refused when it is set.
//!
//! A stored text has decimals too (mitcad#5675): its own, else the
//! design's Decimals; every number its `{param:Name}` references fill in
//! (a length, an angle, an area, a volume, a plain number) is written with
//! them, wherever the text is shown. A text without either keeps the
//! automatic texts above; drawings' own texts never take them.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use super::physical_decimals::ValueStyle;
use super::{DocState, Document, ModelError, invalid};
use crate::drawing::DecimalSeparator;
use crate::drawing::parameter_text;
use crate::drawing::template_def;
use crate::expr::{DEFAULT_DECIMALS, Dims};
use crate::ids::OccurrenceUid;
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::properties::{
    BaseType, COMPUTED_SET, DisplayUnit, Property, PropertyGroup, PropertyOwner, PropertyValue,
    fixed_decimals, parameter_reference, same_name, takes_own_decimals,
};

/// A referring value filled in: its text and the names in its braces
/// that name nothing (each once, as written inside the braces).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct FilledText {
    pub text: String,
    pub missing: Vec<String>,
    /// Why a number's parameter reference is shown as written although
    /// the parameter is there (mitcad#5434: its unit no longer fits).
    pub unfit: Option<String>,
}

/// What a number's or quantity's value that is one parameter reference
/// stands for (mitcad#5434).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum NumberReference {
    /// The parameter's value as the property keeps a number (mm, mm²,
    /// mm³, radians, a plain number as it is).
    Value(f64),
    /// The design has no such parameter.
    Missing,
    /// The parameter's unit does not fit the type: why, in words.
    Unfit(String),
}

/// The dimensions a property type's numbers have (mitcad#5434): none for
/// a mass, which no parameter has.
fn type_dims(base: BaseType) -> Option<Dims> {
    match base {
        BaseType::Number => Some(Dims::NONE),
        BaseType::Length => Some(Dims::LENGTH),
        BaseType::Area => Some(Dims::AREA),
        BaseType::Volume => Some(Dims::VOLUME),
        BaseType::Angle => Some(Dims::ANGLE),
        _ => None,
    }
}

/// A property type's numbers in words (`a length`, `a plain number`).
fn type_words(base: BaseType) -> &'static str {
    match base {
        BaseType::Number => "a plain number",
        BaseType::Length => "a length",
        BaseType::Area => "an area",
        BaseType::Volume => "a volume",
        BaseType::Angle => "an angle",
        BaseType::Mass => "a mass",
        _ => "a number",
    }
}

/// A parameter's dimensions in words.
fn dims_words(dims: Dims) -> &'static str {
    match dims {
        Dims::NONE => "a plain number",
        Dims::LENGTH => "a length",
        Dims::AREA => "an area",
        Dims::VOLUME => "a volume",
        Dims::ANGLE => "an angle",
        _ => "another quantity",
    }
}

/// The warning a person reads about a number's parameter reference whose
/// parameter does not fit its type (mitcad#5434).
fn unfit_warning(why: &str) -> String {
    format!("The parameter it refers to is {why}; shown as written")
}

/// A stored property found by a reference: its owner, set and key.
type Found = (PropertyOwner, String, String);

/// Whether a text names anything in braces (`{Mass}`, `{param:Length}`).
pub(crate) fn has_references(text: &str) -> bool {
    template_def::keys(text)
        .iter()
        .any(|k| !k.trim().is_empty())
}

/// Whether a stored value refers to other values: a text that names
/// something in braces.
pub(crate) fn refers(value: &PropertyValue) -> bool {
    matches!(value, PropertyValue::Text(text) if has_references(text))
}

/// A reference's set and key: `Set/Key` or `Key`, trimmed.
fn set_and_key(key: &str) -> (Option<&str>, &str) {
    match key.rsplit_once('/') {
        Some((set, key)) => (Some(set.trim()), key.trim()),
        None => (None, key.trim()),
    }
}

/// The owners whose stored values a reference of `owner` reads, nearest
/// first: an occurrence's own, then its component's.
fn reading_owners(state: &DocState, owner: PropertyOwner) -> Vec<PropertyOwner> {
    let mut owners = vec![owner];
    if let PropertyOwner::Occurrence(o) = owner
        && let Some(occurrence) = state.assembly.occurrence(o)
    {
        owners.push(PropertyOwner::Component(occurrence.component));
    }
    owners
}

/// A text with its references filled in by `value` (none: the reference
/// stays as written and is listed as missing); braces with nothing in
/// them stay as they are.
fn fill_with(text: &str, value: &mut dyn FnMut(&str) -> Option<String>) -> FilledText {
    let mut missing: Vec<String> = Vec::new();
    let text = template_def::fill(text, &mut |key| {
        if key.is_empty() {
            return "{}".to_owned();
        }
        match value(key) {
            Some(v) => v,
            None => {
                if !missing.iter().any(|m| m == key) {
                    missing.push(key.to_owned());
                }
                format!("{{{key}}}")
            }
        }
    });
    FilledText {
        text,
        missing,
        unfit: None,
    }
}

impl DocState {
    /// The first stored property among `owners` that `{Set/Key}` or
    /// `{Key}` names (a key alone: in any set), the computed set never.
    fn stored_reference(
        &self,
        owners: &[PropertyOwner],
        set: Option<&str>,
        key: &str,
    ) -> Option<(Found, &Property)> {
        if set.is_some_and(|s| same_name(s, COMPUTED_SET)) {
            return None;
        }
        owners.iter().find_map(|owner| {
            self.properties.sets(*owner).iter().find_map(|group| {
                if set.is_some_and(|s| !same_name(s, &group.name)) {
                    return None;
                }
                let p = group.properties.iter().find(|p| same_name(&p.key, key))?;
                Some(((*owner, group.name.clone(), p.key.clone()), p))
            })
        })
    }

    /// A stored value's text as a reference fills it in: a number or
    /// quantity with its own decimals (mitcad#4791), else a mass, area or
    /// volume with the design's decimals of physical quantities; a number
    /// with `style`'s separator and grouping, a text as written.
    pub(super) fn reference_value_text(&self, property: &Property, style: ValueStyle) -> String {
        if let Some(filled) = self.number_reference_text(property, style) {
            return filled.text;
        }
        self.property_value_text(property, &property.value, style)
    }

    /// `value` as `property` shows it: with its own decimals or the
    /// design's, in its type's unit, with `style`'s separator and grouping.
    fn property_value_text(
        &self,
        property: &Property,
        value: &PropertyValue,
        style: ValueStyle,
    ) -> String {
        let store = &self.properties;
        let base = store.base_of(&property.ty).unwrap_or(BaseType::Text);
        let own = store.own_type(&property.ty).and_then(|t| t.unit.as_deref());
        let unit = DisplayUnit::of(base, own, &self.parameters.context())
            .ok()
            .flatten();
        let label = property.unit.as_deref().or(own);
        let decimals = self.property_decimals(base, property);
        self.value_text(base, value, decimals, unit, label, style)
    }

    /// The decimals of the numbers a stored text's `{param:Name}`
    /// references fill in (mitcad#5675): its own, else the design's
    /// Decimals; none: each parameter's automatic text (an area or a
    /// volume with the design's decimals).
    fn text_decimals(&self, property: &Property) -> Option<u8> {
        let base = self.properties.base_of(&property.ty).ok()?;
        self.property_decimals(base, property)
    }

    /// A parameter's value as a property's reference fills it in, as a
    /// title block shows it: a text parameter's text; an area or a volume
    /// with the design's decimals of physical quantities when it has them,
    /// every other number with its automatic text (mitcad#5434: a length's
    /// or an angle's decimals never the design's); an angle in degrees
    /// with `°`; a number with `style`'s separator, its digits grouped by
    /// three when the style and the design's Thousands separator say so
    /// (mitcad#5434). `decimals` (a stored text's, mitcad#5675): every
    /// number with exactly that many decimals, rounded in the parameter's
    /// unit. None when the design has no such parameter.
    pub(super) fn parameter_value_text(
        &self,
        name: &str,
        style: ValueStyle,
        decimals: Option<u8>,
    ) -> Option<String> {
        let parameters = &self.parameters;
        let parameter = parameters.get(parameters.find(name)?)?;
        if parameter.is_text() {
            return Some(parameter.text().unwrap_or_default().to_owned());
        }
        let unit = parameter.unit();
        let decimals = decimals.or_else(|| {
            self.physical_decimals
                .filter(|_| matches!(unit.dims(), Dims::AREA | Dims::VOLUME))
        });
        let text = match decimals {
            Some(decimals) => {
                let number = fixed_decimals(parameter.value_in_unit(), usize::from(decimals));
                let unit = unit.to_string();
                if unit.is_empty() {
                    number
                } else {
                    format!("{number} {unit}")
                }
            }
            None => parameter.formatted_value(DEFAULT_DECIMALS),
        };
        let text = match text.strip_suffix(" deg") {
            Some(number) => format!("{number}°"),
            None => text,
        };
        let text = style.separator.write(&text);
        Some(if style.grouped && self.thousands_separator {
            style.separator.group(&text)
        } else {
            text
        })
    }

    /// The parameter a number's or quantity's value refers to as its whole
    /// value (mitcad#5434): its name as written; none for another value
    /// or type.
    pub(crate) fn number_reference_name<'a>(&self, property: &'a Property) -> Option<&'a str> {
        let base = self.properties.base_of(&property.ty).ok()?;
        match &property.value {
            PropertyValue::Text(text) if takes_own_decimals(base) => parameter_reference(text),
            _ => None,
        }
    }

    /// The design's parameter `name` as a value of type `base` keeps it
    /// (mitcad#5434): None when the design has no such parameter; why in
    /// words (`a length, not an area`) when its unit does not fit the
    /// type: a text parameter never, a mass never (no parameter is one).
    pub(crate) fn parameter_as_value(
        &self,
        base: BaseType,
        name: &str,
    ) -> Result<Option<f64>, String> {
        let parameters = &self.parameters;
        let Some(parameter) = parameters.find(name).and_then(|id| parameters.get(id)) else {
            return Ok(None);
        };
        let kind = type_words(base);
        if parameter.is_text() {
            return Err(format!("a text, not {kind}"));
        }
        let dims = parameter.unit().dims();
        if type_dims(base) != Some(dims) {
            return Err(format!("{}, not {kind}", dims_words(dims)));
        }
        Ok(Some(parameter.value()))
    }

    /// What a number's or quantity's value that is one parameter
    /// reference stands for (mitcad#5434); none for another value.
    pub(crate) fn number_reference(&self, property: &Property) -> Option<NumberReference> {
        let name = self.number_reference_name(property)?;
        let base = self.properties.base_of(&property.ty).ok()?;
        Some(match self.parameter_as_value(base, name) {
            Ok(Some(value)) => NumberReference::Value(value),
            Ok(None) => NumberReference::Missing,
            Err(why) => NumberReference::Unfit(why),
        })
    }

    /// A number's or quantity's value that is one parameter reference
    /// filled in (mitcad#5434): the parameter's value as a number of the
    /// property reads, with its own decimals (else the design's for a
    /// mass, area or volume), its unit and `style`'s separator and
    /// grouping; a parameter the design lacks or whose unit does not fit
    /// leaves the reference as written. None for another value.
    pub(crate) fn number_reference_text(
        &self,
        property: &Property,
        style: ValueStyle,
    ) -> Option<FilledText> {
        let written = || match &property.value {
            PropertyValue::Text(text) => text.clone(),
            _ => String::new(),
        };
        Some(match self.number_reference(property)? {
            NumberReference::Value(value) => FilledText {
                text: self.property_value_text(property, &PropertyValue::Number(value), style),
                ..FilledText::default()
            },
            // As a text's missing name: as written inside its braces.
            NumberReference::Missing => {
                let text = written();
                let inner = text.trim().trim_start_matches('{').trim_end_matches('}');
                FilledText {
                    missing: vec![inner.trim().to_owned()],
                    text,
                    unfit: None,
                }
            }
            NumberReference::Unfit(why) => FilledText {
                text: written(),
                missing: Vec::new(),
                unfit: Some(unfit_warning(&why)),
            },
        })
    }

    /// A text of `owner` with its references filled in from this design's
    /// parameters and stored properties, `computed(key)` giving the values
    /// worked out (none: the reference stays as written). `decimals`: those
    /// of its parameters' numbers (a stored text's, mitcad#5675; none:
    /// their automatic texts). `visiting`: the stored values being filled
    /// in, so that a circle stops.
    fn fill_stored(
        &self,
        owner: PropertyOwner,
        text: &str,
        style: ValueStyle,
        decimals: Option<u8>,
        computed: &mut dyn FnMut(PropertyOwner, &str) -> Option<String>,
        visiting: &mut Vec<Found>,
    ) -> FilledText {
        let owners = reading_owners(self, owner);
        fill_with(text, &mut |key| {
            if let Some(name) = parameter_text::referenced(key) {
                return self.parameter_value_text(name, style, decimals);
            }
            let (set, name) = set_and_key(key);
            if name.is_empty() {
                return None;
            }
            if let Some((found, property)) = self.stored_reference(&owners, set, name) {
                // A number's parameter reference (mitcad#5434) as the
                // property shows it (one that cannot be filled in as
                // written, as a text's is).
                if let Some(filled) = self.number_reference_text(property, style) {
                    return Some(filled.text);
                }
                return match &property.value {
                    PropertyValue::Text(inner) if has_references(inner) => {
                        if visiting.contains(&found) {
                            return None;
                        }
                        visiting.push(found.clone());
                        // With the decimals of the text it reads.
                        let decimals = self.text_decimals(property);
                        let filled =
                            self.fill_stored(found.0, inner, style, decimals, computed, visiting);
                        visiting.pop();
                        Some(filled.text)
                    }
                    _ => Some(self.reference_value_text(property, style)),
                };
            }
            if set.is_none_or(|s| same_name(s, COMPUTED_SET)) {
                return computed(owner, name);
            }
            None
        })
    }

    /// A text of a linked design's component `owner` (mitcad#4504) with
    /// its references to the design's parameters and stored properties
    /// filled in; those to values worked out stay as written, so that the
    /// component linked fills them in from its own bodies. Its parameters'
    /// numbers with `property`'s decimals (mitcad#5675).
    pub(super) fn fill_stored_references(
        &self,
        owner: PropertyOwner,
        property: &Property,
        text: &str,
    ) -> FilledText {
        self.fill_stored(
            owner,
            text,
            ValueStyle::SHOWN,
            self.text_decimals(property),
            &mut |_, _| None,
            &mut Vec::new(),
        )
    }

    /// Why a value `text` given to `owner`'s `set` / `key` cannot be
    /// stored: it would refer back to itself, directly or through other
    /// stored values. None when it does not.
    fn reference_circle(
        &self,
        owner: PropertyOwner,
        set: &str,
        key: &str,
        text: &str,
    ) -> Option<String> {
        let target = |found: &Found| {
            found.0 == owner && same_name(&found.1, set) && same_name(&found.2, key)
        };
        // Each step: the stored value reached and the names on the way.
        let mut stack: Vec<(PropertyOwner, String, Vec<String>)> =
            vec![(owner, text.to_owned(), Vec::new())];
        let mut seen: Vec<Found> = Vec::new();
        while let Some((at, text, path)) = stack.pop() {
            let owners = reading_owners(self, at);
            for reference in template_def::keys(&text) {
                if parameter_text::referenced(&reference).is_some() {
                    continue;
                }
                let (ref_set, name) = set_and_key(&reference);
                if name.is_empty() {
                    continue;
                }
                let found = self.stored_reference(&owners, ref_set, name);
                let names_target = match &found {
                    Some((found, _)) => target(found),
                    // Not stored yet: the value being set, when it names it.
                    None => {
                        owners.contains(&owner)
                            && same_name(name, key)
                            && ref_set.is_none_or(|s| same_name(s, set))
                    }
                };
                if names_target {
                    return Some(if path.is_empty() {
                        format!("{key} refers to itself: a value cannot refer back to itself")
                    } else {
                        format!(
                            "{key} refers to itself through {}: a value cannot refer back to \
                             itself",
                            path.join(", ")
                        )
                    });
                }
                let Some((found, property)) = found else {
                    continue;
                };
                if seen.contains(&found) {
                    continue;
                }
                if let PropertyValue::Text(inner) = &property.value
                    && has_references(inner)
                {
                    let mut next = path.clone();
                    next.push(found.2.clone());
                    stack.push((found.0, inner.clone(), next));
                }
                seen.push(found);
            }
        }
        None
    }

    /// Its properties' references to the parameter `old` made references
    /// to `new` (as drawings' texts follow a rename, mitcad#2483).
    pub(super) fn rename_parameter_in_properties(&mut self, old: &str, new: &str) {
        for sets in self.properties.owners.values_mut() {
            change_texts(sets, &|text| {
                parameter_text::rename_references(text, old, new)
            });
        }
    }

    /// The parameters that the properties of the owners `copied` picks
    /// refer to: what a copy of them needs (mitcad#6735).
    pub(super) fn parameters_in_properties(
        &self,
        copied: &dyn Fn(PropertyOwner) -> bool,
    ) -> BTreeSet<ParamId> {
        let mut found = BTreeSet::new();
        for (owner, sets) in &self.properties.owners {
            if !copied(*owner) {
                continue;
            }
            for property in sets.iter().flat_map(|group| &group.properties) {
                if let PropertyValue::Text(text) = &property.value {
                    let names = parameter_text::references(text);
                    found.extend(names.iter().filter_map(|name| self.parameters.find(name)));
                }
            }
        }
        found
    }

    /// The properties of `occurrences`, which place a copy of the component
    /// they placed in `source` (Make Unique, mitcad#6735), refer to the
    /// copy's parameters from now on: `copies` has those of `source`, each
    /// with its copy.
    pub(super) fn follow_copied_parameters(
        &mut self,
        source: &DocState,
        occurrences: &BTreeSet<OccurrenceUid>,
        copies: &HashMap<ParamId, ParamId>,
    ) {
        let parameters = &self.parameters;
        for occurrence in occurrences {
            let owner = PropertyOwner::Occurrence(*occurrence);
            if let Some(sets) = self.properties.owners.get_mut(&owner) {
                change_texts(sets, &|text| {
                    parameter_text::map_references(text, &mut |name| {
                        let id = source.parameters.find(name)?;
                        let copy = copies.get(&id).filter(|copy| **copy != id)?;
                        Some(parameters.name(*copy))
                    })
                });
            }
        }
    }
}

/// The texts among the values of an owner's properties made what `change`
/// gives for them, where it gives one; sets without such a text stay
/// shared.
fn change_texts(sets: &mut Arc<Vec<PropertyGroup>>, change: &dyn Fn(&str) -> Option<String>) {
    let changed = |property: &Property| match &property.value {
        PropertyValue::Text(text) => change(text),
        _ => None,
    };
    let any = sets
        .iter()
        .flat_map(|group| &group.properties)
        .any(|property| changed(property).is_some());
    if !any {
        return;
    }
    for group in Arc::make_mut(sets) {
        for property in &mut group.properties {
            if let Some(text) = changed(property) {
                property.value = PropertyValue::Text(text);
            }
        }
    }
}

impl<K: Kernel> Document<K> {
    /// A referring text of `owner` filled in: its parameters, its other
    /// stored values and the values the document works out for it (an
    /// occurrence: its component's), each number in `style` (mitcad#4791:
    /// grouped by three when the design's Thousands separator is on, never
    /// in a CSV export), its parameters' numbers with `decimals` (a stored
    /// text's, mitcad#5675; none: their automatic texts).
    fn fill_property_text_styled(
        &self,
        owner: PropertyOwner,
        text: &str,
        style: ValueStyle,
        decimals: Option<u8>,
    ) -> FilledText {
        let mut computed = |at: PropertyOwner, key: &str| {
            let at = match at {
                PropertyOwner::Occurrence(o) => {
                    PropertyOwner::Component(self.assembly().occurrence(o)?.component)
                }
                other => other,
            };
            self.computed_values(at)
                .into_iter()
                .find(|p| same_name(&p.key, key))
                .map(|p| self.state.reference_value_text(&p, style))
        };
        self.state
            .fill_stored(owner, text, style, decimals, &mut computed, &mut Vec::new())
    }

    /// A stored property's value of `owner` filled in, in `style`: a
    /// number's parameter reference (mitcad#5434) with the property's own
    /// decimals and unit, a text's references (mitcad#4504) with theirs,
    /// its parameters' numbers with the text's decimals (its own, else the
    /// design's Decimals, mitcad#5675); none for a value that refers to
    /// nothing.
    pub(crate) fn filled_property(
        &self,
        owner: PropertyOwner,
        property: &Property,
        style: ValueStyle,
    ) -> Option<FilledText> {
        if let Some(filled) = self.state.number_reference_text(property, style) {
            return Some(filled);
        }
        match &property.value {
            PropertyValue::Text(text) if has_references(text) => {
                let decimals = self.state.text_decimals(property);
                Some(self.fill_property_text_styled(owner, text, style, decimals))
            }
            _ => None,
        }
    }

    /// What a drawing's text, a note or a title block field shows for the
    /// design's parameter `name` (mitcad#2483, mitcad#5434), as a
    /// property's reference fills it in: a text parameter's text as typed;
    /// an area or a volume with the design's decimals of physical
    /// quantities when it has them (mitcad#3370), every other number with
    /// its automatic text (an angle's degrees as `°`); a number with the
    /// drawing's decimal `separator` (mitcad#4118) and its digits grouped
    /// by three when the design's Thousands separator is on. None when the
    /// design has no such parameter. Not a stored text's: the design's
    /// Decimals of lengths and angles (mitcad#5675) are not these texts'.
    pub fn parameter_shown_text(&self, name: &str, separator: DecimalSeparator) -> Option<String> {
        self.state
            .parameter_value_text(name, ValueStyle::shown(separator), None)
    }

    /// The parameter `name` a value of type `base` written as one
    /// parameter reference (mitcad#5434) stands for: its value (none when
    /// the design has no such parameter: the reference then shows as
    /// written, with a warning), refused in words when the parameter's
    /// unit does not fit the type.
    pub(super) fn check_parameter_reference(
        &self,
        base: BaseType,
        name: &str,
    ) -> Result<Option<f64>, ModelError> {
        self.state
            .parameter_as_value(base, name)
            .map_err(|why| invalid(format!("the parameter is {why}")))
    }

    /// Refuses a value that would refer back to itself (mitcad#4504).
    pub(super) fn check_reference_circle(
        &self,
        owner: PropertyOwner,
        set: &str,
        key: &str,
        value: &PropertyValue,
    ) -> Result<(), ModelError> {
        match value {
            PropertyValue::Text(text) if has_references(text) => {
                match self.state.reference_circle(owner, set, key, text) {
                    Some(why) => Err(invalid(why)),
                    None => Ok(()),
                }
            }
            _ => Ok(()),
        }
    }

    /// A stored property's value filled in (mitcad#4504): its text and the
    /// names it refers to that name nothing, each once as written inside
    /// its braces, with the warning a person reads about them (also about
    /// a number's parameter whose unit does not fit, mitcad#5434); none
    /// for a value that refers to nothing.
    pub fn property_reference_text(
        &self,
        owner: PropertyOwner,
        property: &Property,
    ) -> Option<(String, Vec<String>, Option<String>)> {
        let filled = self.filled_property(owner, property, ValueStyle::SHOWN)?;
        let warning = filled_warning(&filled);
        Some((filled.text, filled.missing, warning))
    }
}

/// What a person reads about a value filled in: about the references that
/// name nothing (mitcad#4504), else about a number's parameter that does
/// not fit its type (mitcad#5434); none when everything was filled in.
pub(crate) fn filled_warning(filled: &FilledText) -> Option<String> {
    if filled.missing.is_empty() {
        filled.unfit.clone()
    } else {
        Some(missing_warning(&filled.missing))
    }
}

/// What a person reads about references that name nothing (mitcad#4504).
pub(crate) fn missing_warning(missing: &[String]) -> String {
    let names: Vec<String> = missing.iter().map(|m| format!("{{{m}}}")).collect();
    format!(
        "Refers to nothing in this design: {}; shown as written",
        names.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_are_found_in_texts() {
        assert!(has_references("{Mass}"));
        assert!(has_references("about {param:Length} long"));
        assert!(!has_references("plain"));
        assert!(!has_references("{}"));
        assert!(!has_references("open { brace"));
        assert!(refers(&PropertyValue::Text("{Set/Key}".to_owned())));
        assert!(!refers(&PropertyValue::Integer(3)));
    }

    #[test]
    fn missing_names_stay_as_written() {
        let filled = fill_with("A {x} B {y} {x} {}", &mut |key| {
            (key == "y").then(|| "Y".to_owned())
        });
        assert_eq!(filled.text, "A {x} B Y {x} {}");
        assert_eq!(filled.missing, vec!["x".to_owned()]);
        assert_eq!(
            missing_warning(&filled.missing),
            "Refers to nothing in this design: {x}; shown as written"
        );
    }
}
