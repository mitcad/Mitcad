// SPDX-License-Identifier: MIT
//! Bodies that print 100 % sparse infill in a pattern that does not work at
//! it (mitcad#7719): the warning of a 3MF export's bodies and of the bodies
//! a `set_property` changed (`print_files/full_infill.rs` has the words,
//! [`print_keys::full_infill`] the rule).

use serde_json::Value;

use super::{Document, EffectivePrint, PrintFrom, PrintTarget};
use crate::exchange::Exported;
use crate::features::FeatureDef;
use crate::ids::{BodyUid, ComponentUid};
use crate::kernel::Kernel;
use crate::print_files::full_infill::{Body, warnings};
use crate::print_keys::{self, Dialect, PrintSet, full_infill};
use crate::print_profile::{PROFILE_KEY, PrintPropertySet, from_property, print_set_of, value_of};
use crate::properties::{PropertyOwner, same_name};

impl<K: Kernel> Document<K> {
    /// Whether a body has an Infill Zone of 100 %.
    fn full_infill_zone(&self, body: BodyUid) -> bool {
        self.infill_zones_on(body)
            .is_some_and(|(_, def)| def.zones.iter().any(|z| full_infill::is_full(z.density)))
    }

    /// The warnings of a 3MF export for a slicer: `settings` those of the
    /// parts written, in the parts' order. The bodies sent as one part
    /// (mitcad#5564) print with its settings, each with its own zones.
    pub(crate) fn exported_full_infill(
        &self,
        dialect: Dialect,
        settings: &[EffectivePrint],
        exported: &Exported,
    ) -> Vec<String> {
        let body = |uid: BodyUid, settings| Body {
            name: self.body_name(uid),
            settings,
            zone: self.full_infill_zone(uid),
        };
        let bodies: Vec<Body<'_>> = match (&exported.merged, settings.first()) {
            (Some(merged), Some(first)) => merged
                .joined
                .iter()
                .chain(merged.apart.iter().map(|(uid, _)| uid))
                .map(|uid| body(*uid, first))
                .collect(),
            _ => exported
                .parts
                .iter()
                .zip(settings)
                .map(|((uid, _), settings)| body(*uid, settings))
                .collect(),
        };
        warnings(dialect, &bodies)
    }

    /// The slicer the design prints with: the one its printer names a
    /// preset of or whose block it keeps, else Bambu Studio (the
    /// application's `designDialectOf`).
    fn design_slicer(&self) -> Dialect {
        let root = self.effective_print(&PrintTarget::Component(ComponentUid::ROOT));
        let preset = root
            .values
            .get("printer_settings_id")
            .and_then(|(names, _)| names.as_object()?.keys().min().cloned());
        preset
            .or_else(|| root.raw.keys().next().cloned())
            .and_then(|id| Dialect::from_id(&id))
            .unwrap_or(Dialect::BambuStudio)
    }

    /// Whether anything in the design asks for 100 % infill: a value of an
    /// owner, a profile or a plate, or an Infill Zone. Without one no body
    /// needs to be looked at.
    fn asks_full_infill(&self) -> bool {
        let Some(def) = print_keys::key(full_infill::DENSITY) else {
            return false;
        };
        let set = def.set.property_set();
        let full = |value: Option<print_keys::Value>| {
            value.is_some_and(|value| full_infill::is_full_value(&value))
        };
        let state = &self.state;
        state.properties.owners.keys().any(|owner| {
            let own = state.properties.get(*owner, set, def.key);
            full(own.and_then(|p| from_property(def, &p.value).ok()))
        }) || state.print_profiles.iter().any(|p| full(p.value(def.key)))
            || state.print_plates.iter().any(|plate| {
                let own: Option<&Value> = plate.values.get(def.key);
                full(own.and_then(|value| value_of(def, value).ok()))
            })
            || self.features().any(|entry| {
                matches!(&entry.def, FeatureDef::InfillZones(def)
                    if def.zones.iter().any(|z| full_infill::is_full(z.density)))
            })
    }

    /// The warnings of a property just set on an owner: of the bodies that
    /// take their infill density or pattern from it (its value or its
    /// process profile) and now print 100 % in a pattern that does not
    /// work, or of a component without bodies by its own settings. None for
    /// any other property.
    pub fn full_infill_warnings(&self, owner: PropertyOwner, set: &str, key: &str) -> Vec<String> {
        let process = matches!(
            print_set_of(set),
            Some(PrintPropertySet::Layer(PrintSet::Process))
        );
        let asked = [full_infill::DENSITY, full_infill::PATTERN, PROFILE_KEY]
            .iter()
            .any(|k| same_name(k, key.trim()));
        if !process || !asked || !self.asks_full_infill() {
            return Vec::new();
        }
        let dialect = self.design_slicer();
        if !full_infill::limits(dialect) {
            return Vec::new();
        }
        let given = |settings: &EffectivePrint| {
            [full_infill::DENSITY, full_infill::PATTERN]
                .iter()
                .any(|key| {
                    matches!(
                        settings.values.get(*key),
                        Some((_, PrintFrom::Owner(from) | PrintFrom::Profile { owner: from, .. }))
                            if *from == owner
                    )
                })
        };
        let mut printed: Vec<(String, EffectivePrint, bool)> = Vec::new();
        for instance in self.instances() {
            if matches!(owner, PropertyOwner::Body(body) if body != instance.body) {
                continue;
            }
            let target = PrintTarget::Body(instance.body, Some(instance.path));
            let settings = self.effective_print(&target);
            if given(&settings) {
                let zone = self.full_infill_zone(instance.body);
                printed.push((self.body_name(instance.body), settings, zone));
            }
        }
        if printed.is_empty()
            && let PropertyOwner::Component(component) = owner
        {
            let settings = self.effective_print(&PrintTarget::Component(component));
            if given(&settings) {
                printed.push((self.print_owner_name(owner), settings, false));
            }
        }
        let bodies: Vec<Body<'_>> = printed
            .iter()
            .map(|(name, settings, zone)| Body {
                name: name.clone(),
                settings,
                zone: *zone,
            })
            .collect();
        warnings(dialect, &bodies)
    }
}
