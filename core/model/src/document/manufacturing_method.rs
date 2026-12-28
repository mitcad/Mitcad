// SPDX-License-Identifier: MIT
//! A component's Manufacturing Method (mitcad#7292).
//!
//! **Manufacturing Method** (`Bill of Materials / Manufacturing Method`)
//! says how a component is made. The user's choice is stored beside BOM
//! Structure and goes with the component into copies, linked designs and
//! other designs; without one the method is *Automatic*: worked out from
//! what the design knows and never stored, shown as `Milling (automatic)`.
//!
//! Automatic is the first of these that holds: a sheet part (Sheet Metal),
//! a Build profile (Cut to Length); then, when only one of them holds, a
//! body in a CNC setup (Milling or Turning, by the setup's kind), a print
//! bed face, a print plate or a printer of its own (3D Printing), a Plastic
//! Rule or a plastic part feature (Injection Molding). None of them, or
//! several: no method is guessed.
//!
//! A purchased or reference component is not made here: it has no method
//! (BOM Structure says so), and what it stores stays, unseen, for when it
//! is made again.

use std::collections::BTreeSet;

use serde_json::Value;

use super::property_references::FilledText;
use super::{BomStructure, ComponentKind, Document, ModelError, PartsListRow, invalid};
use crate::features::FeatureDef;
use crate::ids::{BodyUid, ComponentUid};
use crate::kernel::Kernel;
use crate::print_plates::PlateTarget;
use crate::print_profile::{PROFILE_KEY, ProfileKind};
use crate::properties::{
    BOM_SET, BaseType, MANUFACTURING_METHOD_KEY, Property, PropertyOwner, PropertyValue, Source,
    same_name,
};

/// How a component is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ManufacturingMethod {
    SheetMetal,
    Milling,
    Turning,
    Printing,
    Molding,
    CutToLength,
    Other,
}

/// The choice that leaves the method to what the design knows.
pub const AUTOMATIC_METHOD: &str = "Automatic";

impl ManufacturingMethod {
    /// Every method, in the order the lists give them.
    pub const ALL: [Self; 7] = [
        Self::SheetMetal,
        Self::Milling,
        Self::Turning,
        Self::Printing,
        Self::Molding,
        Self::CutToLength,
        Self::Other,
    ];

    /// As the property and the lists write it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SheetMetal => "Sheet Metal",
            Self::Milling => "Milling",
            Self::Turning => "Turning",
            Self::Printing => "3D Printing",
            Self::Molding => "Injection Molding",
            Self::CutToLength => "Cut to Length",
            Self::Other => "Other",
        }
    }

    /// A method by its text, without regard to case.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        Self::ALL
            .into_iter()
            .find(|m| m.as_str().eq_ignore_ascii_case(text))
    }

    /// Whether the Manufacturing Check has checks for it.
    pub fn is_checked(self) -> bool {
        matches!(
            self,
            Self::SheetMetal | Self::Milling | Self::Printing | Self::Molding
        )
    }

    /// What Automatic shows for it.
    pub fn automatic_text(self) -> String {
        format!("{} (automatic)", self.as_str())
    }
}

/// The property's choices: Automatic and every method.
pub fn manufacturing_method_choices() -> Vec<&'static str> {
    std::iter::once(AUTOMATIC_METHOD)
        .chain(ManufacturingMethod::ALL.iter().map(|m| m.as_str()))
        .collect()
}

/// A component's method and where it comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComponentMethod {
    /// Bought, a reference or a container: it has none.
    NotMade,
    /// The user's choice.
    Chosen(ManufacturingMethod),
    /// Worked out from what the design knows.
    Automatic(ManufacturingMethod),
    /// The design says nothing of it, or several things.
    Unknown,
}

impl ComponentMethod {
    pub fn method(self) -> Option<ManufacturingMethod> {
        match self {
            Self::Chosen(method) | Self::Automatic(method) => Some(method),
            Self::NotMade | Self::Unknown => None,
        }
    }

    /// As the property and the lists show it: `Milling`, `Milling
    /// (automatic)`, empty for none.
    pub fn text(self) -> String {
        match self {
            Self::Chosen(method) => method.as_str().to_owned(),
            Self::Automatic(method) => method.automatic_text(),
            Self::NotMade | Self::Unknown => String::new(),
        }
    }
}

impl<K: Kernel> Document<K> {
    /// Whether a component is made by the design's owner and so has a
    /// Manufacturing Method: not a purchased or reference one, nor a
    /// drawing's container. `row`: its parts list row, when the caller has
    /// it.
    pub fn has_manufacturing_method(
        &self,
        component: ComponentUid,
        row: Option<&PartsListRow>,
    ) -> bool {
        component.is_root()
            || !(self.is_drawing_container(component)
                || matches!(
                    self.bom_structure(component, row),
                    BomStructure::Purchased | BomStructure::Reference
                ))
    }

    /// A component's Manufacturing Method (the module's documentation says
    /// how).
    pub fn manufacturing_method(
        &self,
        component: ComponentUid,
        row: Option<&PartsListRow>,
    ) -> ComponentMethod {
        if !self.has_manufacturing_method(component, row) {
            return ComponentMethod::NotMade;
        }
        match self.stored_manufacturing_method(component) {
            Some(method) => ComponentMethod::Chosen(method),
            None => self
                .automatic_manufacturing_method(component, row)
                .map_or(ComponentMethod::Unknown, ComponentMethod::Automatic),
        }
    }

    /// The user's choice; none for Automatic.
    fn stored_manufacturing_method(&self, component: ComponentUid) -> Option<ManufacturingMethod> {
        self.state
            .properties
            .get(
                PropertyOwner::Component(component),
                BOM_SET,
                MANUFACTURING_METHOD_KEY,
            )
            .and_then(|p| match &p.value {
                PropertyValue::Text(text) => ManufacturingMethod::parse(text),
                _ => None,
            })
    }

    /// Sets a component's method (the `set_property` command): one of the
    /// methods, or Automatic, which stores nothing. One undo step.
    pub(super) fn set_manufacturing_method(
        &mut self,
        owner: PropertyOwner,
        value: Option<&Value>,
        source: Source,
    ) -> Result<Property, ModelError> {
        let PropertyOwner::Component(component) = owner else {
            return Err(invalid(
                "a manufacturing method belongs to a component, not to a placement or a body of it",
            ));
        };
        if !self.has_manufacturing_method(component, None) {
            return Err(invalid(
                "a purchased or reference component has no manufacturing method; change its BOM Structure first",
            ));
        }
        let choices = || manufacturing_method_choices().join(", ");
        let Some(Value::String(text)) = value else {
            return Err(invalid(format!(
                "{MANUFACTURING_METHOD_KEY} is one of {}",
                choices()
            )));
        };
        let typed = text.trim();
        if typed.is_empty() || typed.eq_ignore_ascii_case(AUTOMATIC_METHOD) {
            let store = &self.state.properties;
            if store
                .get(owner, BOM_SET, MANUFACTURING_METHOD_KEY)
                .is_some()
            {
                self.apply_with(|state| {
                    state
                        .properties
                        .remove(owner, BOM_SET, MANUFACTURING_METHOD_KEY);
                    Ok((format!("Set {MANUFACTURING_METHOD_KEY}"), (), false))
                })?;
            }
            return Ok(Property::new(
                MANUFACTURING_METHOD_KEY,
                BaseType::Text,
                PropertyValue::Text(AUTOMATIC_METHOD.to_owned()),
                Source::Computed,
            ));
        }
        let Some(method) = ManufacturingMethod::parse(typed) else {
            return Err(invalid(format!(
                "{MANUFACTURING_METHOD_KEY} is one of {}, not {typed}",
                choices()
            )));
        };
        let mut property = Property::new(
            MANUFACTURING_METHOD_KEY,
            BaseType::Text,
            PropertyValue::Text(method.as_str().to_owned()),
            source,
        );
        // A linked design's own choice stays beside the user's, as every
        // property's does.
        if source == Source::User
            && let Some(existing) =
                self.state
                    .properties
                    .get(owner, BOM_SET, MANUFACTURING_METHOD_KEY)
            && existing.source != Source::User
        {
            let imported = existing
                .imported
                .clone()
                .unwrap_or_else(|| existing.value.clone());
            property.source = existing.source;
            property.imported = (!imported.same(&property.value)).then_some(imported);
        }
        let stored = property.clone();
        self.apply_with(|state| {
            state.properties.put(owner, BOM_SET, property);
            Ok((format!("Set {MANUFACTURING_METHOD_KEY}"), (), false))
        })?;
        Ok(stored)
    }

    /// What Automatic is for a component: none when the design says
    /// nothing of it, or several things.
    pub fn automatic_manufacturing_method(
        &self,
        component: ComponentUid,
        row: Option<&PartsListRow>,
    ) -> Option<ManufacturingMethod> {
        match self.component_kind(component, row) {
            ComponentKind::SheetMetal => return Some(ManufacturingMethod::SheetMetal),
            ComponentKind::BuildProfile => return Some(ManufacturingMethod::CutToLength),
            _ => {}
        }
        let bodies = self.last_result().bodies_of(component);
        let mut clues = self.cnc_methods(&bodies);
        if self.has_print_clue(component, &bodies) {
            clues.insert(ManufacturingMethod::Printing);
        }
        if self.has_plastic_clue(component) {
            clues.insert(ManufacturingMethod::Molding);
        }
        match clues.len() {
            1 => clues.pop_first(),
            _ => None,
        }
    }

    /// Milling or Turning for each kind of CNC setup that machines one of
    /// the bodies. A setup without a list of bodies machines every one but
    /// what holds its stock.
    fn cnc_methods(&self, bodies: &[BodyUid]) -> BTreeSet<ManufacturingMethod> {
        self.state
            .cam
            .setups
            .iter()
            .filter(|setup| {
                bodies.iter().any(|body| {
                    if setup.bodies.is_empty() {
                        setup.fixtures.iter().all(|fixture| fixture.body != *body)
                    } else {
                        setup.bodies.iter().any(|machined| machined.body == *body)
                    }
                })
            })
            .map(|setup| match self.state.cam.is_turned(setup) {
                true => ManufacturingMethod::Turning,
                false => ManufacturingMethod::Milling,
            })
            .collect()
    }

    /// Whether the design prepares a component for 3D printing: a body of
    /// it with a print bed face or direction, it or a body of it on a print
    /// plate, or a printer chosen for it, one of its placements or a body.
    fn has_print_clue(&self, component: ComponentUid, bodies: &[BodyUid]) -> bool {
        if bodies.iter().any(|b| self.print_orientation(*b).is_some()) {
            return true;
        }
        let placed_as = |occurrence| {
            self.assembly()
                .occurrence(occurrence)
                .is_some_and(|o| o.component == component)
        };
        let on_a_plate = self
            .state
            .print_plates
            .iter()
            .flat_map(|plate| plate.items.iter())
            .any(|item| match &item.target {
                PlateTarget::Body(body) => bodies.contains(body),
                PlateTarget::Occurrence(path) => path.last().copied().is_some_and(placed_as),
            });
        let printers = ProfileKind::Printer.set().property_set();
        on_a_plate
            || self
                .state
                .properties
                .owners
                .iter()
                .filter(|(owner, _)| match owner {
                    PropertyOwner::Component(c) => *c == component,
                    PropertyOwner::Occurrence(o) => placed_as(*o),
                    PropertyOwner::Body(b) => bodies.contains(b),
                })
                .flat_map(|(_, sets)| sets.iter())
                .filter(|set| same_name(&set.name, printers))
                .any(|set| {
                    set.properties
                        .iter()
                        .any(|p| same_name(&p.key, PROFILE_KEY))
                })
    }

    /// Whether a Plastic Rule or a plastic part feature is in the
    /// component, at the marker and not suppressed.
    fn has_plastic_clue(&self, component: ComponentUid) -> bool {
        self.features().take(self.marker()).any(|entry| {
            entry.component == component
                && !entry.suppressed
                && matches!(
                    entry.def,
                    FeatureDef::PlasticRule(_)
                        | FeatureDef::Boss(_)
                        | FeatureDef::Lip(_)
                        | FeatureDef::Groove(_)
                        | FeatureDef::SnapFit(_)
                        | FeatureDef::Rest(_)
                )
        })
    }

    /// What Automatic shows in the property sets and the lists instead of
    /// its own name.
    pub(super) fn automatic_method_text(
        &self,
        component: ComponentUid,
        row: Option<&PartsListRow>,
    ) -> FilledText {
        FilledText {
            text: self
                .automatic_manufacturing_method(component, row)
                .map_or_else(String::new, ManufacturingMethod::automatic_text),
            missing: Vec::new(),
            unfit: None,
        }
    }
}
