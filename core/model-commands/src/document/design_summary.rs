// SPDX-License-Identifier: MIT
//! The design's summary (mitcad#1088, File › Design Properties…): Title,
//! Subject, Author, Keywords and Comments, kept as the root component's
//! property set `Summary` (the set and keys the `.ipt` import fills), so
//! that the summary shows in Property Sets…, searches and title blocks
//! like any other property. With them the design's Component name
//! (mitcad#7917), which is no property but the name of the root component.

use super::{Document, ModelError};
use crate::ids::ComponentUid;
use crate::kernel::Kernel;
use crate::properties::{BaseType, Property, PropertyOwner, PropertyValue, Source};
use mitcad_model::assembly::ROOT_NAME;

/// The root's property set that holds the summary.
pub use mitcad_model::SUMMARY_SET;

/// The summary's keys, in the order Design Properties… shows them.
pub const SUMMARY_KEYS: [&str; 5] = ["Title", "Subject", "Author", "Keywords", "Comments"];

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait DesignSummaryCommands<K: Kernel> {
    /// The summary's texts in [`SUMMARY_KEYS`]' order, empty where the
    /// root has no such property.
    fn design_summary(&self) -> Vec<(&'static str, String)>;

    /// Sets the summary's texts given (`changes`: a key of
    /// [`SUMMARY_KEYS`] and its text; an empty or blank text removes the
    /// property) as one undo step, `Design Properties`. A text as the
    /// property has it already changes nothing; with no change no step is
    /// made. A user's text over an imported one keeps the imported value
    /// beside it, as `set_property` does. With `component_name` the design's
    /// Component name too (mitcad#7917), the name of its root as Rename
    /// gives it; an empty or blank one takes it away. A name that is refused
    /// refuses them all. Returns how many changed.
    fn set_design_summary(
        &mut self,
        component_name: Option<&str>,
        changes: &[(&str, String)],
    ) -> Result<usize, ModelError>;

    /// The design's Component name (mitcad#7917): its root component's,
    /// which the assemblies that link the design name it by; None while the
    /// root has its default name.
    fn design_component_name(&self) -> Option<String>;
}

impl<K: Kernel> DesignSummaryCommands<K> for Document<K> {
    fn design_summary(&self) -> Vec<(&'static str, String)> {
        SUMMARY_KEYS
            .iter()
            .map(|key| {
                let text = self
                    .component_stored_property(ComponentUid::ROOT, &format!("{SUMMARY_SET}/{key}"))
                    .unwrap_or_default();
                (*key, text)
            })
            .collect()
    }

    fn design_component_name(&self) -> Option<String> {
        let name = self.assembly().name(ComponentUid::ROOT);
        (name != ROOT_NAME).then_some(name)
    }

    fn set_design_summary(
        &mut self,
        component_name: Option<&str>,
        changes: &[(&str, String)],
    ) -> Result<usize, ModelError> {
        // The root's name as it is to be; None: as it is.
        let formula = self.component_name_formula(ComponentUid::ROOT).is_some();
        let renamed = component_name
            .map(|name| match name.trim() {
                "" => ROOT_NAME,
                name => name,
            })
            .filter(|name| formula || self.assembly().name(ComponentUid::ROOT) != *name)
            .map(str::to_owned);
        let owner = PropertyOwner::Component(ComponentUid::ROOT);
        let store = &self.state().properties;
        let mut edits: Vec<(String, Option<Property>)> = Vec::new();
        for (key, text) in changes {
            let Some(key) = SUMMARY_KEYS
                .iter()
                .find(|k| k.eq_ignore_ascii_case(key.trim()))
            else {
                return Err(ModelError::Invalid(format!(
                    "{key} is no summary field ({})",
                    SUMMARY_KEYS.join(", ")
                )));
            };
            let existing = store.get(owner, SUMMARY_SET, key);
            if text.trim().is_empty() {
                if existing.is_some() {
                    edits.push(((*key).to_owned(), None));
                }
                continue;
            }
            let value = PropertyValue::Text(text.clone());
            if existing.is_some_and(|p| p.value.same(&value) && p.ty == BaseType::Text.as_str()) {
                continue;
            }
            let mut property = Property::new(key, BaseType::Text, value, Source::User);
            if let Some(existing) = existing
                && existing.source != Source::User
                && existing.source != Source::Computed
            {
                // The imported value stays beside the user's.
                let imported = existing
                    .imported
                    .clone()
                    .unwrap_or_else(|| existing.value.clone());
                property.source = existing.source;
                property.imported = (!imported.same(&property.value)).then_some(imported);
            }
            edits.push(((*key).to_owned(), Some(property)));
        }
        let count = edits.len() + usize::from(renamed.is_some());
        if count == 0 {
            return Ok(0);
        }
        self.apply_with(|state| {
            if let Some(name) = renamed {
                state.check_component_name(&name, ComponentUid::ROOT)?;
                state.assembly.root_name = name;
                // A literal name takes a formula's place (mitcad#3861).
                state.name_formulas.components.remove(&ComponentUid::ROOT);
            }
            for (key, property) in edits {
                match property {
                    Some(property) => state.properties.put(owner, SUMMARY_SET, property),
                    None => {
                        state.properties.remove(owner, SUMMARY_SET, &key);
                    }
                }
            }
            Ok(("Design Properties".to_owned(), (), false))
        })?;
        Ok(count)
    }
}
