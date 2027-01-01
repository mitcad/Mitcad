// SPDX-License-Identifier: MIT
//! What a component with options was when it last built, kept while it does
//! not (mitcad#7978).
//!
//! A new version or other options of a component may fail to build. What uses
//! its faces keeps their names then, which are those of the faces it had
//! before, and the version that builds again may have given such a name to
//! another face (`F7:part(F1:import(4))`, a number). So the edit that leaves
//! a component unbuilt keeps what it was ([`DocState::built_parts`]) with the
//! design it was made from, and the edit that has it built again evaluates
//! that once more and follows the faces from there, over any number of
//! failures and through a save.
//!
//! Where nothing was kept (a design saved unbuilt before this) or it no longer
//! evaluates, `parts.rs` marks what a name does not tell for certain.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::parts::{Made, PART_ROLE};
use crate::build::SourceId;
use crate::document::component_options::part_def;
use crate::document::{DocState, Document};
use crate::features::FeatureDef;
use crate::features::derived_part::{evaluate_source, evaluate_source_modeled};
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::kernel::Kernel;
use crate::part_options::{PartValue, configure, part_values};

/// A component with options as it last built: its design, by the source that
/// the document keeps, and its options with the values they had.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuiltPart {
    pub(crate) source: SourceId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    config: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    values: BTreeMap<String, PartValue>,
    /// Those of the values that were bound to the design's parameters.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    bound: BTreeSet<String>,
    /// Only these bodies of its design; every body when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    bodies: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    modeled_threads: bool,
    /// Which body of its design each of its bodies was, by number (empty for
    /// a number none had).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    numbers: Vec<String>,
}

impl BuiltPart {
    /// The derived part `part` as `state` has it, its bodies numbered as
    /// `numbers` lists them; None where a value is no number.
    pub(super) fn of(state: &DocState, part: FeatureUid, numbers: Vec<String>) -> Option<Self> {
        let def = part_def(state, part).ok()?;
        let (values, bound) = part_values(&def, &state.parameters, part);
        let finite = |value: &PartValue| match value {
            PartValue::Number(number) => number.is_finite(),
            PartValue::Text(_) => true,
        };
        if !values.iter().all(|(_, value)| finite(value)) {
            return None;
        }
        Some(Self {
            source: def.source,
            config: def.config,
            values: values.into_iter().collect(),
            bound,
            bodies: def.bodies,
            modeled_threads: def.modeled_threads,
            numbers,
        })
    }

    /// Whether both are one design in the same options.
    pub(super) fn is_as(&self, other: &Self) -> bool {
        self.source == other.source
            && self.config == other.config
            && self.values == other.values
            && self.bodies == other.bodies
            && self.modeled_threads == other.modeled_threads
    }

    /// Its bodies evaluated again, from the design that `state` keeps, with
    /// their faces named as `part`, which makes `component`, names them; None
    /// where that fails. (The ends of a part cut to length are named here
    /// after its design's faces; what uses them names them `end_a` and
    /// `end_b`, which stay.)
    pub(super) fn made<K: Kernel>(
        &self,
        kernel: &K,
        state: &DocState,
        (component, part): (ComponentUid, FeatureUid),
    ) -> Option<Made<K::Shape>> {
        let source = state.library_sources.get(self.source)?;
        let values: Vec<(String, PartValue)> = self
            .values
            .iter()
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect();
        let configured = configure(source, self.config.as_deref(), &values, &self.bound).ok()?;
        if configured.broken.is_some() {
            return None;
        }
        let mut made = if self.modeled_threads {
            evaluate_source_modeled(kernel, &configured.state).ok()?.1
        } else {
            evaluate_source(kernel, &configured.state).ok()?
        };
        made.keep_named(&self.bodies);
        if made.bodies.is_empty() {
            return None;
        }
        let numbers: Vec<u32> = if self.numbers.is_empty() {
            state.assembly.part_numbers(component, part, &made.sources)
        } else {
            made.sources
                .iter()
                .map(|body| {
                    let at = self.numbers.iter().position(|known| known == body)?;
                    u32::try_from(at).ok()
                })
                .collect::<Option<_>>()?
        };
        let prefix = format!("{part}:{PART_ROLE}");
        let mut bodies = Vec::with_capacity(made.bodies.len());
        let mut listed: Vec<String> = Vec::new();
        for ((shape, body), number) in made.bodies.iter().zip(made.sources).zip(numbers) {
            let shape = kernel.rename_faces(shape, &prefix, &[]).ok()?;
            bodies.push((BodyUid::new(part, number), shape));
            let at = number as usize;
            if listed.len() <= at {
                listed.resize_with(at + 1, String::new);
            }
            listed[at] = body;
        }
        Some((bodies, listed))
    }
}

impl<K: Kernel> Document<K> {
    /// `part`, which `after` leaves unbuilt, is kept there as it was here,
    /// `numbers` being its bodies' (see [`BuiltPart`]), unless an earlier edit
    /// left it unbuilt already.
    pub(super) fn keep_built(&self, after: &mut DocState, part: FeatureUid, numbers: Vec<String>) {
        if after.built_parts.contains_key(&part) {
            return;
        }
        let Some(built) = BuiltPart::of(&self.state, part, numbers) else {
            return;
        };
        // The edit let its design go with its last use.
        if let Some(source) = self.state.library_sources.get(built.source) {
            after.library_sources.keep(source);
        }
        after.built_parts.insert(part, built);
    }

    /// Only the parts that are still there are kept, and their designs only
    /// as long as they are.
    pub(super) fn settle_built_parts(&self, after: &mut DocState) {
        if after.built_parts.is_empty() && self.state.built_parts.is_empty() {
            return;
        }
        let mut kept = std::mem::take(&mut after.built_parts);
        kept.retain(|part, _| {
            after
                .entry(*part)
                .is_some_and(|entry| matches!(entry.def, FeatureDef::DerivedPart(_)))
        });
        after.built_parts = kept;
        after.prune_library_sources(&self.state);
    }
}
