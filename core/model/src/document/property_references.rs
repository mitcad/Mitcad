// SPDX-License-Identifier: MIT
//! Property values that refer to other values (mitcad#4504): a text value
//! may name, in braces as a title block field does, a parameter
//! (`{param:Length}`) or another property of the same owner (`{Key}`,
//! `{Set/Key}`), the computed ones included (`{Mass}`, `{Volume}`,
//! `{Area}`, `{Thickness}`). The value is stored as written; wherever it
//! is read (Property Sets, the bills of materials, title blocks, Find in
//! Design) it is filled in, a mass, area or volume with the design's
//! decimals of physical quantities. A name that names nothing stays as
//! written and is listed as missing; a value that would refer back to
//! itself is refused when it is set, and one that does so anyway (an
//! older file) stays as written where it closes the circle. A parameter
//! renamed takes its references in properties along, as in drawings.

use super::physical_decimals::ValueStyle;
use super::{DocState, Document, ModelError, invalid};
use crate::drawing::DecimalSeparator;
use crate::drawing::parameter_text;
use crate::drawing::template_def;
use crate::expr::{DEFAULT_DECIMALS, Dims};
use crate::kernel::Kernel;
use crate::properties::{
    BaseType, COMPUTED_SET, DisplayUnit, Property, PropertyOwner, PropertyValue, fixed_decimals,
    same_name,
};

/// A referring value filled in: its text and the names in its braces
/// that name nothing (each once, as written inside the braces).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct FilledText {
    pub text: String,
    pub missing: Vec<String>,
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
    FilledText { text, missing }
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
        let store = &self.properties;
        let base = store.base_of(&property.ty).unwrap_or(BaseType::Text);
        let own = store.own_type(&property.ty).and_then(|t| t.unit.as_deref());
        let unit = DisplayUnit::of(base, own, &self.parameters.context())
            .ok()
            .flatten();
        let label = property.unit.as_deref().or(own);
        self.value_text(base, &property.value, property.decimals, unit, label, style)
    }

    /// A parameter's value as a property's reference fills it in, as a
    /// title block shows it: a text parameter's text; an area or a volume
    /// with the design's decimals of physical quantities when it has them;
    /// an angle in degrees with `°`; a number with `separator`. None when
    /// the design has no such parameter.
    pub(super) fn parameter_value_text(
        &self,
        name: &str,
        separator: DecimalSeparator,
    ) -> Option<String> {
        let parameters = &self.parameters;
        let parameter = parameters.get(parameters.find(name)?)?;
        if parameter.is_text() {
            return Some(parameter.text().unwrap_or_default().to_owned());
        }
        let unit = parameter.unit();
        let text = match self.physical_decimals {
            Some(decimals) if matches!(unit.dims(), Dims::AREA | Dims::VOLUME) => {
                let number = fixed_decimals(parameter.value_in_unit(), usize::from(decimals));
                format!("{number} {unit}")
            }
            _ => {
                let text = parameter.formatted_value(DEFAULT_DECIMALS);
                match text.strip_suffix(" deg") {
                    Some(number) => format!("{number}°"),
                    None => text,
                }
            }
        };
        Some(separator.write(&text))
    }

    /// A text of `owner` with its references filled in from this design's
    /// parameters and stored properties, `computed(key)` giving the values
    /// worked out (none: the reference stays as written). `visiting`: the
    /// stored values being filled in, so that a circle stops.
    fn fill_stored(
        &self,
        owner: PropertyOwner,
        text: &str,
        style: ValueStyle,
        computed: &mut dyn FnMut(PropertyOwner, &str) -> Option<String>,
        visiting: &mut Vec<Found>,
    ) -> FilledText {
        let owners = reading_owners(self, owner);
        fill_with(text, &mut |key| {
            if let Some(name) = parameter_text::referenced(key) {
                return self.parameter_value_text(name, style.separator);
            }
            let (set, name) = set_and_key(key);
            if name.is_empty() {
                return None;
            }
            if let Some((found, property)) = self.stored_reference(&owners, set, name) {
                return match &property.value {
                    PropertyValue::Text(inner) if has_references(inner) => {
                        if visiting.contains(&found) {
                            return None;
                        }
                        visiting.push(found.clone());
                        let filled = self.fill_stored(found.0, inner, style, computed, visiting);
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
    /// component linked fills them in from its own bodies.
    pub(super) fn fill_stored_references(&self, owner: PropertyOwner, text: &str) -> FilledText {
        self.fill_stored(
            owner,
            text,
            ValueStyle::SHOWN,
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
            let uses = sets.iter().any(|g| {
                g.properties.iter().any(|p| {
                    matches!(&p.value, PropertyValue::Text(t)
                        if parameter_text::rename_references(t, old, new).is_some())
                })
            });
            if !uses {
                continue;
            }
            for group in std::sync::Arc::make_mut(sets).iter_mut() {
                for property in &mut group.properties {
                    if let PropertyValue::Text(text) = &property.value
                        && let Some(renamed) = parameter_text::rename_references(text, old, new)
                    {
                        property.value = PropertyValue::Text(renamed);
                    }
                }
            }
        }
    }
}

impl<K: Kernel> Document<K> {
    /// A referring text of `owner` filled in: its parameters, its other
    /// stored values and the values the document works out for it (an
    /// occurrence: its component's), each with `separator` where it is a
    /// number, grouped by three when the design's Thousands separator is
    /// on (mitcad#4791).
    pub(crate) fn fill_property_text(
        &self,
        owner: PropertyOwner,
        text: &str,
        separator: DecimalSeparator,
    ) -> FilledText {
        self.fill_property_text_styled(owner, text, ValueStyle::shown(separator))
    }

    /// [`Document::fill_property_text`] with its numbers in `style`
    /// (mitcad#4791: never grouped in a CSV export).
    pub(crate) fn fill_property_text_styled(
        &self,
        owner: PropertyOwner,
        text: &str,
        style: ValueStyle,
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
            .fill_stored(owner, text, style, &mut computed, &mut Vec::new())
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
    /// its braces, with the warning a person reads about them; none for a
    /// value that refers to nothing.
    pub fn property_reference_text(
        &self,
        owner: PropertyOwner,
        property: &Property,
    ) -> Option<(String, Vec<String>, Option<String>)> {
        match &property.value {
            PropertyValue::Text(text) if has_references(text) => {
                let filled = self.fill_property_text(owner, text, DecimalSeparator::Point);
                let warning =
                    (!filled.missing.is_empty()).then(|| missing_warning(&filled.missing));
                Some((filled.text, filled.missing, warning))
            }
            _ => None,
        }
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
