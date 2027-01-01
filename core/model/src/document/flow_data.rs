// SPDX-License-Identifier: MIT
//! Flow data in the document (mitcad#7193; the blocks themselves:
//! `crate::flow_data`; the format: `docs/libraries.md`, *Flow data*).
//!
//! - The design's own block is the root's ([`DesignFlow::root`]), another
//!   component's its own ([`crate::assembly::ComponentDef::flow`]). Their
//!   expressions follow renames as the bindings do (`bindings.rs`), their
//!   tables and columns too (`table_readers.rs`), and the names of their
//!   ends follow the mount frames ([`DocState::flow_follows_frames`]).
//!   What they use cannot be deleted.
//! - A component made from a source design with options has the data of the
//!   source in its row and options, worked out when they are read; one
//!   inserted without options keeps the block its design gave it,
//!   evaluated (`given_facts.rs`); a copy with its history keeps the block
//!   as written, its parameters and tables copied with it (`copy.rs`).
//! - A component's block takes the place of those of the components inside
//!   it ([`DocState::flow_components`]).
//! - A mirrored component has no mount frames of its own, so its data is
//!   not calculated ([`DocState::mirrored_from`]).
//! - The commands are each one undo step that recomputes nothing.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};

use super::copy::CopiedParameters;
use super::{DocState, Document, ModelError, invalid};
use crate::expr::Expr;
use crate::features::joint::mount_of;
use crate::features::{FeatureDef, component_pattern};
use crate::flow_data::{
    EvaluatedFlow, FlowBlock, FlowProblem, FrameState, ReadFlow, shape_problem,
};
use crate::ids::{ComponentUid, FeatureUid};
use crate::kernel::Kernel;

/// Where a component's flow data come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowOrigin {
    /// The component's own block, which the commands change.
    Own,
    /// The design it is linked from.
    Design,
    /// The source design it is made from, in its row and options.
    Options,
    /// The component it is the mirror image of.
    Mirrored,
}

impl FlowOrigin {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Own => "own",
            Self::Design => "design",
            Self::Options => "options",
            Self::Mirrored => "mirrored",
        }
    }
}

/// A component's flow data.
#[derive(Debug, Clone, PartialEq)]
pub struct FlowData {
    pub component: ComponentUid,
    pub origin: FlowOrigin,
    /// The block as written: the component's, or its source design's; None
    /// when nothing is written for the whole of it.
    pub written: Option<FlowBlock>,
    /// The sources the written block names.
    pub sources: Map<String, Value>,
    /// What its values are.
    pub evaluated: EvaluatedFlow,
}

/// A block that only says why there is nothing to calculate with.
fn not_calculated(why: &str) -> EvaluatedFlow {
    EvaluatedFlow {
        block: json!({"not_calculated": why}),
        problems: vec![FlowProblem {
            part: "block",
            id: String::new(),
            text: why.to_owned(),
        }],
    }
}

impl FlowBlock {
    /// The block in a copy whose parameters and tables came along under
    /// other names.
    pub(super) fn follow_copy(&mut self, params: &CopiedParameters) {
        self.edit_texts(&mut |text| *text = params.expression(text));
        self.rename_tables(params.renamed_tables());
    }
}

impl DocState {
    /// The block a component has in this design, as written or as its
    /// design gave it.
    pub(crate) fn flow_block(&self, component: ComponentUid) -> Option<&FlowBlock> {
        if component.is_root() {
            self.flow.root.as_ref()
        } else {
            self.assembly.component(component)?.flow.as_ref()
        }
    }

    fn set_flow_block(&mut self, component: ComponentUid, block: Option<FlowBlock>) {
        if component.is_root() {
            self.flow.root = block;
        } else if let Some(def) = self.assembly.component_mut(component) {
            def.flow = block;
        }
    }

    /// Gives a copied component its block, unless it has one.
    pub(super) fn give_flow(&mut self, component: ComponentUid, block: FlowBlock) {
        if self.flow_block(component).is_none() {
            self.set_flow_block(component, Some(block));
        }
    }

    /// Takes the flow data read from the design's file. A block of a
    /// component the design does not have is left out, with a warning.
    pub(crate) fn take_read_flow(&mut self, read: ReadFlow, warnings: &mut Vec<String>) {
        self.flow = read.design;
        let mut lost = false;
        for (uid, block) in read.components {
            match uid.parse::<ComponentUid>() {
                Ok(uid) if self.assembly.exists(uid) => self.set_flow_block(uid, Some(block)),
                _ => lost = true,
            }
        }
        if lost {
            warnings.push(
                "flow data of components that are not in the design were left out".to_owned(),
            );
        }
    }

    /// How many components of the design have flow data of their own.
    #[doc(hidden)]
    pub fn flow_data_count(&self) -> usize {
        self.flow_blocks().count()
    }

    /// The design's components with a block, the root first.
    pub(crate) fn flow_blocks(&self) -> impl Iterator<Item = (ComponentUid, &FlowBlock)> {
        self.flow
            .root
            .iter()
            .map(|block| (ComponentUid::ROOT, block))
            .chain(
                self.assembly
                    .components
                    .iter()
                    .filter_map(|c| Some((c.uid, c.flow.as_ref()?))),
            )
    }

    fn flow_blocks_mut(&mut self) -> impl Iterator<Item = &mut FlowBlock> {
        self.flow.root.iter_mut().chain(
            self.assembly
                .components
                .iter_mut()
                .filter_map(|c| c.flow.as_mut()),
        )
    }

    /// Runs `edit` on every expression of the design's flow data.
    pub(super) fn edit_flow_texts(&mut self, edit: &mut dyn FnMut(&mut String)) {
        for block in self.flow_blocks_mut() {
            block.edit_texts(edit);
        }
    }

    /// The flow data with an expression for which `uses` holds, in words.
    pub(super) fn flow_users_where(&self, uses: &dyn Fn(&Expr) -> bool) -> Vec<String> {
        self.flow_blocks()
            .filter(|(_, block)| block.any_expression(uses))
            .map(|(component, _)| self.flow_name(component))
            .collect()
    }

    fn flow_name(&self, component: ComponentUid) -> String {
        format!("the flow data of {}", self.assembly.name(component))
    }

    /// The flow data that read points from the table `table`, from its
    /// column `column` when given, in words.
    pub(super) fn flow_table_users(&self, table: &str, column: Option<&str>) -> Vec<String> {
        self.flow_blocks()
            .filter(|(_, block)| {
                block
                    .tables()
                    .get(table)
                    .is_some_and(|read| column.is_none_or(|column| read.contains(column)))
            })
            .map(|(component, _)| self.flow_name(component))
            .collect()
    }

    /// The table `table` (`column` None) or its column renamed `new` where
    /// flow data read points.
    pub(super) fn rename_table_in_flow(&mut self, table: &str, column: Option<&str>, new: &str) {
        for block in self.flow_blocks_mut() {
            block.rename_table(table, column, new);
        }
    }

    /// The tables whose rows the design's flow data pick by a key, which
    /// more than one row may have.
    pub(crate) fn flow_keyed_tables(&self) -> BTreeSet<String> {
        self.flow_blocks()
            .flat_map(|(_, block)| block.keyed_tables())
            .collect()
    }

    /// `component` and everything placed in it.
    fn components_within(&self, component: ComponentUid) -> BTreeSet<ComponentUid> {
        let mut within = BTreeSet::from([component]);
        let mut todo = vec![component];
        while let Some(c) = todo.pop() {
            for o in self.assembly.children(c) {
                if within.insert(o.component) {
                    todo.push(o.component);
                }
            }
        }
        within
    }

    /// The mount frames of `component` and of what is placed in it, by
    /// their features: each name, and whether the frame is there now.
    fn frames_within(&self, component: ComponentUid) -> BTreeMap<FeatureUid, (String, bool)> {
        let within = self.components_within(component);
        self.features
            .iter()
            .enumerate()
            .filter(|(_, entry)| within.contains(&entry.component))
            .filter_map(|(i, entry)| {
                let FeatureDef::JointOrigin(def) = &entry.def else {
                    return None;
                };
                let name = mount_of(&entry.name, def)?.name;
                let there = i < self.marker && !entry.suppressed;
                Some((entry.uid, (name, there)))
            })
            .collect()
    }

    /// What `block` gives as the block of `component`.
    fn evaluated_flow(
        &self,
        component: ComponentUid,
        block: &FlowBlock,
        sources: &Map<String, Value>,
    ) -> EvaluatedFlow {
        let mut frames: BTreeMap<String, bool> = BTreeMap::new();
        for (name, there) in self.frames_within(component).into_values() {
            *frames.entry(name).or_default() |= there;
        }
        block.evaluate(
            &self.parameters,
            &self.tables,
            sources,
            &|name| match frames.get(name) {
                Some(true) => FrameState::There,
                Some(false) => FrameState::Suppressed,
                None => FrameState::Missing,
            },
        )
    }

    /// The flow data of a component made from a source design with options:
    /// the source's in the component's row and options. None when the
    /// component has no such source, or the source no flow data.
    fn options_flow(&self, component: ComponentUid) -> Option<FlowData> {
        let source = self.options_source_of(component)?;
        let design = self
            .library_sources
            .get(source)
            .and_then(|s| s.design.state().ok())?;
        // A source without flow data needs no options worked out.
        if !design.may_have_flow() {
            return None;
        }
        let data = |written, sources, evaluated| {
            Some(FlowData {
                component,
                origin: FlowOrigin::Options,
                written,
                sources,
                evaluated,
            })
        };
        let options = self.component_options(component)?;
        let Some(configured) = &options.configured else {
            let why = options
                .error
                .clone()
                .unwrap_or_else(|| "the component's options cannot be worked out".to_owned());
            return data(None, Map::new(), not_calculated(&why));
        };
        let state = &configured.state;
        // One part of a design of several (mitcad#2909) has the data of the
        // component its bodies are in.
        let from = self
            .chosen_component(component, state)
            .unwrap_or(ComponentUid::ROOT);
        if let Some(found) = state.flow_data_of(from) {
            return data(found.written, found.sources, found.evaluated);
        }
        let whole = from.is_root().then(|| state.whole_flow()).flatten()?;
        let evaluated = EvaluatedFlow {
            block: whole.value().clone(),
            problems: Vec::new(),
        };
        data(None, Map::new(), evaluated)
    }

    /// The component of the source design `state` that holds the bodies of
    /// the one part of it `component` is made of; None for the whole
    /// design.
    pub(super) fn chosen_component(
        &self,
        component: ComponentUid,
        state: &DocState,
    ) -> Option<ComponentUid> {
        let part = self.options_part(component)?;
        let FeatureDef::DerivedPart(def) = &self.entry(part)?.def else {
            return None;
        };
        let owners: BTreeSet<ComponentUid> = state
            .body_names
            .iter()
            .filter(|(_, name)| def.bodies.contains(*name))
            .filter_map(|(body, _)| Some(state.entry(body.feature)?.component))
            .collect();
        match owners.len() {
            1 => owners.first().copied(),
            _ => None,
        }
    }

    /// Whether anything in this design can give flow data: tells cheaply
    /// that a source needs no options worked out for them.
    fn may_have_flow(&self) -> bool {
        self.flow_blocks().next().is_some()
            || self
                .library_sources
                .iter()
                .any(|s| s.design.state().is_ok_and(|design| design.may_have_flow()))
    }

    /// The component a mirrored component is the mirror image of
    /// (mitcad#5521).
    pub(super) fn mirrored_from(&self, component: ComponentUid) -> Option<ComponentUid> {
        let placed = |occurrence| Some(self.assembly.occurrence(occurrence)?.component);
        self.features
            .iter()
            .flat_map(|f| component_pattern::mirrored(&f.def))
            .filter(|m| !m.deleted)
            .find_map(|m| {
                if m.component == component {
                    return placed(*m.source.0.last()?);
                }
                m.inner
                    .iter()
                    .find(|inner| placed(inner.image) == Some(component))
                    .and_then(|inner| placed(inner.source))
            })
            .filter(|source| *source != component)
    }

    /// The flow data of a component: of the source design it is made from
    /// with options, else its own block or the one its design gave it. A
    /// mirrored component of one with flow data has them as not calculated.
    /// None for a component without.
    pub(crate) fn flow_data_of(&self, component: ComponentUid) -> Option<FlowData> {
        if let Some(data) = self.options_flow(component) {
            return Some(data);
        }
        if let Some(block) = self.flow_block(component) {
            return Some(FlowData {
                component,
                origin: if self.editable(component).is_ok() {
                    FlowOrigin::Own
                } else {
                    FlowOrigin::Design
                },
                written: Some(block.clone()),
                sources: block.sources(&self.flow.sources),
                evaluated: self.evaluated_flow(component, block, &self.flow.sources),
            });
        }
        if !self.may_have_flow() {
            return None;
        }
        let source = self.mirrored_from(component)?;
        self.flow_data_of(source)?;
        Some(FlowData {
            component,
            origin: FlowOrigin::Mirrored,
            written: None,
            sources: Map::new(),
            evaluated: not_calculated(&format!(
                "it is a mirror image of {} and has no mount frames of its own",
                self.assembly.name(source)
            )),
        })
    }

    /// The flow data of what is in `component`, each component once: its
    /// own when it has some, else those of the components placed in it, the
    /// same way.
    pub(crate) fn flow_components(&self, component: ComponentUid) -> Vec<FlowData> {
        let live = self.live_assembly();
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        let mut todo = vec![component];
        while let Some(c) = todo.pop() {
            if !seen.insert(c) {
                continue;
            }
            match self.flow_data_of(c) {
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

    /// The component around `component` whose flow data take the place of
    /// its own, wherever it is placed; None when they are used somewhere.
    pub(crate) fn flow_replaced_by(&self, component: ComponentUid) -> Option<ComponentUid> {
        let used = self
            .flow_components(ComponentUid::ROOT)
            .iter()
            .any(|data| data.component == component);
        if used || component.is_root() {
            return None;
        }
        let mut seen = BTreeSet::from([component]);
        let mut todo = vec![component];
        while let Some(c) = todo.pop() {
            for parent in self.assembly.occurrences_of(c).map(|o| o.parent) {
                if !seen.insert(parent) {
                    continue;
                }
                if self.flow_data_of(parent).is_some() {
                    return Some(parent);
                }
                todo.push(parent);
            }
        }
        None
    }

    /// The evaluated block a component gives where it goes without its
    /// parameters.
    pub(crate) fn given_flow_of(&self, component: ComponentUid) -> Option<FlowBlock> {
        self.flow_data_of(component)
            .map(|data| FlowBlock::new(data.evaluated.block))
    }

    /// The evaluated block this design gives a component that holds all of
    /// it: its own, else that of its only component with one. Several
    /// components with flow data and none for the whole are not calculated:
    /// how they are connected is not known where they are one body.
    pub(crate) fn whole_flow(&self) -> Option<FlowBlock> {
        let mut found = self.flow_components(ComponentUid::ROOT);
        let only = found.pop()?;
        let mut memo = BTreeMap::new();
        let once =
            super::purchased_items::placements(&self.live_assembly(), only.component, &mut memo, 0);
        let block = if found.is_empty() && once == 1 {
            only.evaluated.block
        } else {
            not_calculated(
                "several parts inside it have flow data, and there are none for the whole of it",
            )
            .block
        };
        Some(FlowBlock::new(block))
    }

    /// The evaluated block an insert of this design without options gives
    /// the component standing for `from`: the design's own, else that of
    /// `from` when the insert stands for the design's one component
    /// (mitcad#2429).
    pub(crate) fn inserted_flow(&self, from: ComponentUid) -> Option<FlowBlock> {
        self.given_flow_of(ComponentUid::ROOT).or_else(|| {
            (!from.is_root())
                .then(|| self.given_flow_of(from))
                .flatten()
        })
    }

    /// The block a copy of `component` with its history takes: as written,
    /// for the parameters and tables copied with it. `whole_design`: the
    /// copy stands for this design, whose own block is then its one
    /// component's. Evaluated for a component whose options give it, as the
    /// copy has none.
    pub(super) fn flow_to_copy(
        &self,
        component: ComponentUid,
        whole_design: bool,
        same_document: bool,
    ) -> Option<FlowBlock> {
        let design = (whole_design
            && super::link_tree::single_component(self)
                .is_some_and(|top| top.component == component))
        .then(|| self.flow.root.clone())
        .flatten();
        let block = design
            .or_else(|| {
                self.options_flow(component)
                    .map(|data| FlowBlock::new(data.evaluated.block))
            })
            .or_else(|| self.flow_block(component).cloned())
            .or_else(|| self.given_flow_of(component))?;
        Some(if same_document {
            block
        } else {
            block.with_sources(&self.flow.sources)
        })
    }

    /// The ends of the design's own blocks and the mount frames they named
    /// in `before`, by component: each end with the frame's feature.
    fn named_frames(&self, before: &DocState) -> Vec<(ComponentUid, Vec<(String, FeatureUid)>)> {
        if self.flow_blocks().next().is_none() {
            return Vec::new();
        }
        // Linked components keep what their designs gave them.
        let linked: BTreeSet<ComponentUid> = self
            .assembly
            .components
            .iter()
            .filter_map(|c| Some((c.uid, c.link.as_ref()?)))
            .flat_map(|(uid, link)| {
                let inside = link.tree.iter().flat_map(|tree| &tree.components);
                std::iter::once(uid).chain(inside.map(|record| record.component))
            })
            .collect();
        self.flow_blocks()
            .filter(|(component, _)| {
                !linked.contains(component) && before.assembly.exists(*component)
            })
            .filter_map(|(component, block)| {
                let ends = block.ends();
                if ends.is_empty() {
                    return None;
                }
                let old = before.frames_within(component);
                let named = ends
                    .into_iter()
                    .filter_map(|end| {
                        let uid = old.iter().find(|(_, (name, _))| *name == end)?.0;
                        Some((end, *uid))
                    })
                    .collect();
                Some((component, named))
            })
            .collect()
    }

    /// After an edit: the ends of the design's own blocks follow the mount
    /// frames renamed since `before`. Refused when a joint origin a block
    /// names is a mount frame no more.
    pub(super) fn flow_follows_frames(&mut self, before: &DocState) -> Result<(), ModelError> {
        for (component, named) in self.named_frames(before) {
            let now = self.frames_within(component);
            let mut renamed = BTreeMap::new();
            for (end, uid) in named {
                match now.get(&uid) {
                    Some((name, _)) if *name != end => {
                        renamed.insert(end, name.clone());
                    }
                    Some(_) => {}
                    // Another frame has taken the name.
                    None if now.values().any(|(name, _)| *name == end) => {}
                    None if self.is_plain_origin(uid) => {
                        return Err(self.frame_is_used(component, &end));
                    }
                    // Gone with what held it: the query says that the end
                    // has no mount frame.
                    None => {}
                }
            }
            if !renamed.is_empty()
                && let Some(mut block) = self.flow_block(component).cloned()
            {
                block.rename_frames(&renamed);
                self.set_flow_block(component, Some(block));
            }
        }
        Ok(())
    }

    /// Whether a feature is a joint origin that is no mount frame.
    fn is_plain_origin(&self, uid: FeatureUid) -> bool {
        self.entry(uid).is_some_and(|entry| {
            matches!(&entry.def, FeatureDef::JointOrigin(def)
                if mount_of(&entry.name, def).is_none())
        })
    }

    /// After a deletion: refused when a mount frame a block of the design
    /// names went and the block stays.
    pub(super) fn flow_keeps_frames(&self, before: &DocState) -> Result<(), ModelError> {
        for (component, named) in self.named_frames(before) {
            for (end, uid) in named {
                if self.entry(uid).is_none()
                    && !self
                        .frames_within(component)
                        .values()
                        .any(|(name, _)| *name == end)
                {
                    return Err(self.frame_is_used(component, &end));
                }
            }
        }
        Ok(())
    }

    fn frame_is_used(&self, component: ComponentUid, end: &str) -> ModelError {
        invalid(format!(
            "the mount frame {end} is used by {}",
            self.flow_name(component)
        ))
    }

    /// A block for `component` as the design keeps it, or why it cannot be
    /// kept: a component whose data come from its design, a shape that is
    /// not the format's, or a part whose values are not worked out.
    fn checked_flow_block(
        &self,
        component: ComponentUid,
        block: Value,
        sources: &Map<String, Value>,
    ) -> Result<FlowBlock, ModelError> {
        self.flow_is_own(component)?;
        if let Some(why) = shape_problem(&block) {
            return Err(invalid(why));
        }
        let block = FlowBlock::new(block).kept();
        let evaluated = self.evaluated_flow(component, &block, sources);
        match evaluated.problems.first() {
            Some(problem) => Err(invalid(problem.told())),
            None => Ok(block),
        }
    }

    /// Refuses a change of flow data that are another design's.
    fn flow_is_own(&self, component: ComponentUid) -> Result<(), ModelError> {
        self.editable(component)?;
        if self.options_flow(component).is_some() {
            return Err(invalid(format!(
                "the flow data of {} are those of the design it is made from; they change only \
                 there",
                self.assembly.name(component)
            )));
        }
        Ok(())
    }

    /// The design's sources with `given` in them: each new or in the place
    /// of the one of its id, a null taking it out.
    fn merged_flow_sources(
        &self,
        given: Map<String, Value>,
    ) -> Result<Map<String, Value>, ModelError> {
        let mut sources = self.flow.sources.clone();
        for (id, source) in given {
            match source {
                Value::Null => {
                    sources.remove(&id);
                }
                Value::Object(_) => {
                    sources.insert(id, source);
                }
                _ => return Err(invalid(format!("the source {id} must be an object"))),
            }
        }
        Ok(sources)
    }
}

impl<K: Kernel> Document<K> {
    /// The flow data of a component with where they come from, as written
    /// and with their values; None for a component without.
    pub fn flow_data_of(&self, component: ComponentUid) -> Option<FlowData> {
        self.state.flow_data_of(component)
    }

    /// The flow data the design uses, each component once: a component's
    /// take the place of those of the components inside it.
    pub fn flow_components(&self) -> Vec<FlowData> {
        self.state.flow_components(ComponentUid::ROOT)
    }

    /// The component around `component` whose flow data take the place of
    /// its own.
    pub fn flow_replaced_by(&self, component: ComponentUid) -> Option<ComponentUid> {
        self.state.flow_replaced_by(component)
    }

    /// The tables whose rows flow data pick by a key, which more than one
    /// row may have.
    pub fn flow_keyed_tables(&self) -> BTreeSet<String> {
        self.state.flow_keyed_tables()
    }

    /// Sets the block of a component in the place of what it had, with
    /// sources merged into the design's: one undo step that recomputes
    /// nothing. Refused for a component whose flow data are its design's,
    /// and when a part of the block has no value.
    pub fn set_flow_data(
        &mut self,
        component: ComponentUid,
        block: Value,
        sources: Map<String, Value>,
    ) -> Result<FlowData, ModelError> {
        let sources = self.state.merged_flow_sources(sources)?;
        let block = self.state.checked_flow_block(component, block, &sources)?;
        let label = format!("Set Flow Data of {}", self.state.assembly.name(component));
        self.put_flow_data(component, label, Some(block), sources)?;
        self.kept_flow(component)
    }

    /// Changes keys of a component's block: each key of `changes` takes the
    /// place of the block's own, a null takes it out. Otherwise as
    /// [`Document::set_flow_data`].
    pub fn edit_flow_data(
        &mut self,
        component: ComponentUid,
        changes: Map<String, Value>,
        sources: Map<String, Value>,
    ) -> Result<FlowData, ModelError> {
        self.state.flow_is_own(component)?;
        let mut block = self
            .own_flow(component)?
            .value()
            .as_object()
            .cloned()
            .unwrap_or_default();
        for (key, value) in changes {
            if value.is_null() {
                block.remove(&key);
            } else {
                block.insert(key, value);
            }
        }
        let sources = self.state.merged_flow_sources(sources)?;
        let block = self
            .state
            .checked_flow_block(component, Value::Object(block), &sources)?;
        let label = format!("Edit Flow Data of {}", self.state.assembly.name(component));
        self.put_flow_data(component, label, Some(block), sources)?;
        self.kept_flow(component)
    }

    /// Removes a component's block, with the sources only it named: one
    /// undo step that recomputes nothing.
    pub fn remove_flow_data(&mut self, component: ComponentUid) -> Result<(), ModelError> {
        self.state.flow_is_own(component)?;
        let named = self.own_flow(component)?.source_ids();
        let others: BTreeSet<String> = self
            .state
            .flow_blocks()
            .filter(|(c, _)| *c != component)
            .flat_map(|(_, block)| block.source_ids())
            .collect();
        let mut sources = self.state.flow.sources.clone();
        for id in named.difference(&others) {
            sources.remove(id);
        }
        let label = format!(
            "Remove Flow Data of {}",
            self.state.assembly.name(component)
        );
        self.put_flow_data(component, label, None, sources)
    }

    fn own_flow(&self, component: ComponentUid) -> Result<&FlowBlock, ModelError> {
        self.state.flow_block(component).ok_or_else(|| {
            invalid(format!(
                "{} has no flow data",
                self.state.assembly.name(component)
            ))
        })
    }

    fn kept_flow(&self, component: ComponentUid) -> Result<FlowData, ModelError> {
        self.state
            .flow_data_of(component)
            .ok_or_else(|| invalid("the flow data were not kept"))
    }

    /// Keeps `block` and `sources` as the undo step `label`.
    fn put_flow_data(
        &mut self,
        component: ComponentUid,
        label: String,
        block: Option<FlowBlock>,
        sources: Map<String, Value>,
    ) -> Result<(), ModelError> {
        if self.state.flow_block(component) == block.as_ref() && self.state.flow.sources == sources
        {
            return Ok(());
        }
        self.apply_with(|state| {
            state.set_flow_block(component, block);
            state.flow.sources = sources;
            Ok((label, (), false))
        })
    }
}
