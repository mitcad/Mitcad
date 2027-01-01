// SPDX-License-Identifier: MIT
//! Driver data in the document (mitcad#7998; the blocks themselves:
//! `crate::driver_data`; the format: `docs/libraries.md`, *Driver data*).
//!
//! They follow what the flow data do (`flow_data.rs`), without expressions:
//!
//! - The design's own block is the root's
//!   ([`crate::driver_data::DesignDrivers::root`]), another component's its
//!   own ([`crate::assembly::ComponentDef::driver`]).
//! - A component linked or inserted from a design has the block its design
//!   gives it (`given_facts.rs`), one made from a source design with options
//!   that of its source; a copy keeps the block as written (`copy.rs`).
//! - A component's block takes the place of those of the components inside
//!   it ([`DocState::driver_components`]): a driver is one, whatever parts it
//!   is drawn of.
//! - A mirrored component has the values of the one it mirrors, not the
//!   places of its cone's faces, which are the mirror image's own.
//! - The commands are each one undo step that recomputes nothing.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::flow_data::FlowOrigin;
use super::{DocState, Document, ModelError, invalid};
use crate::driver_data::{DriverBlock, ReadDrivers};
use crate::ids::ComponentUid;
use crate::kernel::Kernel;

/// A component's driver data.
#[derive(Debug, Clone, PartialEq)]
pub struct DriverData {
    pub component: ComponentUid,
    /// Whose they are, as of flow data.
    pub origin: FlowOrigin,
    pub block: DriverBlock,
}

impl DocState {
    /// The block a component has in this design.
    pub(crate) fn driver_block(&self, component: ComponentUid) -> Option<&DriverBlock> {
        if component.is_root() {
            self.drivers.root.as_ref()
        } else {
            self.assembly.component(component)?.driver.as_ref()
        }
    }

    fn set_driver_block(&mut self, component: ComponentUid, block: Option<DriverBlock>) {
        if component.is_root() {
            self.drivers.root = block;
        } else if let Some(def) = self.assembly.component_mut(component) {
            def.driver = block;
        }
    }

    /// Gives a copied component its block, unless it has one.
    pub(super) fn give_driver(&mut self, component: ComponentUid, block: DriverBlock) {
        if self.driver_block(component).is_none() {
            self.set_driver_block(component, Some(block));
        }
    }

    /// Takes the driver data read from the design's file. A block of a
    /// component the design does not have is left out, with a warning.
    pub(crate) fn take_read_drivers(&mut self, read: ReadDrivers, warnings: &mut Vec<String>) {
        self.drivers = read.design;
        let mut lost = false;
        for (uid, block) in read.components {
            match uid.parse::<ComponentUid>() {
                Ok(uid) if self.assembly.exists(uid) => self.set_driver_block(uid, Some(block)),
                _ => lost = true,
            }
        }
        if lost {
            warnings.push(
                "driver data of components that are not in the design were left out".to_owned(),
            );
        }
    }

    /// The design's components with a block, the root first.
    pub(crate) fn driver_blocks(&self) -> impl Iterator<Item = (ComponentUid, &DriverBlock)> {
        self.drivers
            .root
            .iter()
            .map(|block| (ComponentUid::ROOT, block))
            .chain(
                self.assembly
                    .components
                    .iter()
                    .filter_map(|c| Some((c.uid, c.driver.as_ref()?))),
            )
    }

    /// How many components of the design have driver data of their own.
    #[doc(hidden)]
    pub fn driver_data_count(&self) -> usize {
        self.driver_blocks().count()
    }

    /// Whether anything in this design can give driver data: tells cheaply
    /// that a source needs no options worked out for them.
    fn may_have_drivers(&self) -> bool {
        self.driver_blocks().next().is_some()
            || self.library_sources.iter().any(|s| {
                s.design
                    .state()
                    .is_ok_and(|design| design.may_have_drivers())
            })
    }

    /// The block of a component made from a source design with options: the
    /// source's, of the whole of it or of the component its bodies are in.
    fn options_driver(&self, component: ComponentUid) -> Option<DriverBlock> {
        let source = self.options_source_of(component)?;
        let design = self
            .library_sources
            .get(source)
            .and_then(|s| s.design.state().ok())?;
        if !design.may_have_drivers() {
            return None;
        }
        let options = self.component_options(component)?;
        let state = &options.configured.as_ref()?.state;
        let from = self
            .chosen_component(component, state)
            .unwrap_or(ComponentUid::ROOT);
        state
            .driver_data_of(from)
            .map(|data| data.block)
            .or_else(|| from.is_root().then(|| state.whole_driver()).flatten())
    }

    /// The driver data of a component: of the source design it is made from
    /// with options, else its own block or the one its design gave it, else
    /// those of the component it is the mirror image of. None for a
    /// component that is no driver.
    pub(crate) fn driver_data_of(&self, component: ComponentUid) -> Option<DriverData> {
        let data = |origin, block| {
            Some(DriverData {
                component,
                origin,
                block,
            })
        };
        if let Some(block) = self.options_driver(component) {
            return data(FlowOrigin::Options, block);
        }
        if let Some(block) = self.driver_block(component) {
            let origin = if self.editable(component).is_ok() {
                FlowOrigin::Own
            } else {
                FlowOrigin::Design
            };
            return data(origin, block.clone());
        }
        if !self.may_have_drivers() {
            return None;
        }
        let source = self.driver_data_of(self.mirrored_from(component)?)?;
        let mut block = source.block.value().clone();
        if let Some(map) = block.as_object_mut() {
            map.remove("cone");
        }
        data(FlowOrigin::Mirrored, DriverBlock::new(block))
    }

    /// The driver data of what is in `component`, each component once: its
    /// own when it has some, else those of the components placed in it, the
    /// same way.
    pub(crate) fn driver_components(&self, component: ComponentUid) -> Vec<DriverData> {
        let live = self.live_assembly();
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        let mut todo = vec![component];
        while let Some(c) = todo.pop() {
            if !seen.insert(c) {
                continue;
            }
            match self.driver_data_of(c) {
                Some(data) => out.push(data),
                None => {
                    let mut children: Vec<ComponentUid> =
                        live.children(c).map(|o| o.component).collect();
                    // The first placed is taken first.
                    children.reverse();
                    todo.extend(children);
                }
            }
        }
        out
    }

    /// The block this design gives a component that holds all of it as one:
    /// its own, else that of its only component with one, placed once. A
    /// design with several drivers is no driver.
    pub(crate) fn whole_driver(&self) -> Option<DriverBlock> {
        let mut found = self.driver_components(ComponentUid::ROOT);
        let only = found.pop()?;
        let mut memo = BTreeMap::new();
        let once =
            super::purchased_items::placements(&self.live_assembly(), only.component, &mut memo, 0);
        (found.is_empty() && once == 1).then_some(only.block)
    }

    /// The block an insert of this design without options gives the
    /// component standing for `from`.
    pub(crate) fn inserted_driver(&self, from: ComponentUid) -> Option<DriverBlock> {
        self.given_driver_of(ComponentUid::ROOT).or_else(|| {
            (!from.is_root())
                .then(|| self.given_driver_of(from))
                .flatten()
        })
    }

    /// The block a component gives where it goes.
    pub(crate) fn given_driver_of(&self, component: ComponentUid) -> Option<DriverBlock> {
        self.driver_data_of(component).map(|data| data.block)
    }

    /// The block a copy of `component` with its history takes.
    /// `whole_design`: the copy stands for this design, whose own block is
    /// then its one component's.
    pub(super) fn driver_to_copy(
        &self,
        component: ComponentUid,
        whole_design: bool,
    ) -> Option<DriverBlock> {
        let design = (whole_design
            && super::link_tree::single_component(self)
                .is_some_and(|top| top.component == component))
        .then(|| self.drivers.root.clone())
        .flatten();
        design.or_else(|| self.given_driver_of(component))
    }

    /// Refuses a change of driver data that are another design's.
    fn driver_is_own(&self, component: ComponentUid) -> Result<(), ModelError> {
        self.editable(component)?;
        if self.options_driver(component).is_some() {
            return Err(invalid(format!(
                "the driver data of {} are those of the design it is made from; they change only \
                 there",
                self.assembly.name(component)
            )));
        }
        Ok(())
    }
}

impl<K: Kernel> Document<K> {
    /// The driver data of a component with whose they are; None for a
    /// component that is no driver.
    pub fn driver_data_of(&self, component: ComponentUid) -> Option<DriverData> {
        self.state.driver_data_of(component)
    }

    /// The drivers the design uses, each component once: a component's data
    /// take the place of those of the components inside it.
    pub fn driver_components(&self) -> Vec<DriverData> {
        self.state.driver_components(ComponentUid::ROOT)
    }

    /// Sets the block of a component in the place of what it had: one undo
    /// step that recomputes nothing. Refused for a component whose driver
    /// data are its design's, and for a block that cannot be read.
    pub fn set_driver_data(
        &mut self,
        component: ComponentUid,
        block: Value,
    ) -> Result<DriverData, ModelError> {
        self.state.driver_is_own(component)?;
        let block = DriverBlock::new(block);
        block.read().map_err(invalid)?;
        let label = format!("Set Driver Data of {}", self.state.assembly.name(component));
        self.put_driver_data(component, label, Some(block))?;
        self.kept_driver(component)
    }

    /// Changes keys of a component's block: each key of `changes` takes the
    /// place of the block's own, a null takes it out; the keys of `values`
    /// likewise one by one. A component without a block gets one. Otherwise
    /// as [`Document::set_driver_data`].
    pub fn edit_driver_data(
        &mut self,
        component: ComponentUid,
        changes: Map<String, Value>,
    ) -> Result<DriverData, ModelError> {
        self.state.driver_is_own(component)?;
        let mut block = self
            .state
            .driver_block(component)
            .and_then(|block| block.value().as_object().cloned())
            .unwrap_or_default();
        for (key, value) in changes {
            let of_values = key == "values";
            match value {
                Value::Null => {
                    block.remove(&key);
                }
                Value::Object(given) if of_values => {
                    let mut values = match block.remove(&key) {
                        Some(Value::Object(values)) => values,
                        _ => Map::new(),
                    };
                    for (name, value) in given {
                        if value.is_null() {
                            values.remove(&name);
                        } else {
                            values.insert(name, value);
                        }
                    }
                    block.insert(key, Value::Object(values));
                }
                value => {
                    block.insert(key, value);
                }
            }
        }
        let block = DriverBlock::new(Value::Object(block));
        block.read().map_err(invalid)?;
        let label = format!(
            "Edit Driver Data of {}",
            self.state.assembly.name(component)
        );
        self.put_driver_data(component, label, Some(block))?;
        self.kept_driver(component)
    }

    /// Removes a component's block: one undo step that recomputes nothing.
    pub fn remove_driver_data(&mut self, component: ComponentUid) -> Result<(), ModelError> {
        self.state.driver_is_own(component)?;
        if self.state.driver_block(component).is_none() {
            return Err(invalid(format!(
                "{} has no driver data",
                self.state.assembly.name(component)
            )));
        }
        let label = format!(
            "Remove Driver Data of {}",
            self.state.assembly.name(component)
        );
        self.put_driver_data(component, label, None)
    }

    fn kept_driver(&self, component: ComponentUid) -> Result<DriverData, ModelError> {
        self.state
            .driver_data_of(component)
            .ok_or_else(|| invalid("the driver data were not kept"))
    }

    /// Keeps `block` as the undo step `label`; the same again is no step.
    fn put_driver_data(
        &mut self,
        component: ComponentUid,
        label: String,
        block: Option<DriverBlock>,
    ) -> Result<(), ModelError> {
        if self.state.driver_block(component) == block.as_ref() {
            return Ok(());
        }
        self.apply_with(|state| {
            state.set_driver_block(component, block);
            Ok((label, (), false))
        })
    }
}
