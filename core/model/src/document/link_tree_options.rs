// SPDX-License-Identifier: MIT
//! A design linked with its components and options (mitcad#2695;
//! `commands.md`, "A whole design linked with its components" and "Options
//! of inserted components"; `docs/configurations.md`, decision 8).
//!
//! `insert_component` of a design with components (`link_tree.rs`) with
//! `parameters` or `config` keeps the file's design as a source of this
//! design (`library_sources`, as a design linked with options without
//! components does), configures it (the row, the values, the source's
//! rules and bindings: `crate::part_options::configure_state`) and reads
//! the configured design with its components, joints, motion links and
//! grounding as a plain linked tree reads the file. [`TreeOptions`]
//! records the source, the row, the values as written (expressions of
//! this design's parameters or constants) and the values they had.
//!
//! The options change in place (`set_component_parameters`): the kept
//! source is configured again and the tree updated as Update Link updates
//! it, so that its uids stay (a flexible occurrence keeps its own values
//! within the new limits, and a joint of the parent on one of its parts
//! holds). A change of this design's parameters that changes a value does
//! the same in its undo step ([`Document::follow_tree_options`]); a value
//! the source's rules or closed table do not allow keeps the tree as it
//! was and gives the options an `error`, the change itself goes through
//! (decision 11). A file read again (Update Link, opening) becomes the
//! kept source and is read in the options.
//!
//! Two inserts of one file with the same row and values share one
//! component; other options make a component of their own. The first is
//! named after the file (`slide`), another of the same file after its row
//! too (`slide (L450)`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{Value, json};

use super::component_options::{
    file_source, file_stem, naming, rows_json, source_id, trial_values_in,
};
use super::components::{check_transform, design_digest, file_label, recorded_link_path};
use super::copy::CopySource;
use super::link_tree::{TreeUpdate, single_component, top_now};
use super::mounts::{Inserted, MountFrame, SourceMount};
use super::{
    ComponentOptions, DocState, Document, InsertOptions, ModelError, OptionsChange, OptionsChanged,
    invalid,
};
use crate::assembly::{ExternalLink, LinkTree, TreeOptions};
use crate::build::{LibrarySourceDef, SourceId};
use crate::expr::{Expr, format_number_exact, replace_references, value_to_expression};
use crate::features::{BaseDef, FeatureDef, ValueInput};
use crate::ids::ComponentUid;
use crate::kernel::Kernel;
use crate::parameters::Parameters;
use crate::part_options::{self, ConfiguredSource, PartValue};
use mitcad_model_base::internal::values::split_named;

/// The options a design linked with its components is read in now, and
/// the source the design keeps for them when that is new (a file read
/// again, or a link that takes its first options): put into a state by
/// [`DocState::keep_tree_options`].
pub(super) struct OptionsRead {
    pub source: Option<LibrarySourceDef>,
    pub options: TreeOptions,
}

/// A file read again for a design linked with its components and options:
/// its design configured, or the options alone when a bound value breaks
/// the source's rules now (with the rule, in words).
pub(super) enum FileOptions {
    Read(Box<DocState>, OptionsRead),
    Kept(OptionsRead, String),
}

/// A source configured in a design's parameters: the source in the row and
/// values, the values as written after the cascade moved constants, and
/// the values they have.
struct Configured {
    configured: ConfiguredSource,
    parameters: BTreeMap<String, String>,
    values: BTreeMap<String, String>,
}

/// The values as written, as values an insert takes.
fn as_inputs(texts: &BTreeMap<String, String>) -> BTreeMap<String, ValueInput> {
    texts
        .iter()
        .map(|(name, text)| (name.clone(), ValueInput::Name(text.clone())))
        .collect()
}

/// The values a trial gives, as [`TreeOptions::values`] records them.
fn value_texts(values: &[(String, PartValue)]) -> BTreeMap<String, String> {
    values
        .iter()
        .map(|(name, value)| {
            let text = match value {
                PartValue::Number(n) => format_number_exact(*n),
                PartValue::Text(text) => text.clone(),
            };
            (name.clone(), text)
        })
        .collect()
}

/// A value of an option as written: an expression as it is, a number (mm
/// or rad) in the source's parameter's unit (`450 mm`).
fn option_text(design: &DocState, name: &str, input: &ValueInput) -> String {
    match input {
        ValueInput::Name(text) => text.clone(),
        ValueInput::Number(n) => {
            let unit = design
                .parameters
                .find(name)
                .and_then(|id| design.parameters.get(id))
                .map(|p| p.unit());
            match unit {
                Some(unit) if !unit.is_text() => value_to_expression(*n, unit),
                _ => format_number_exact(*n),
            }
        }
    }
}

/// Whether a value as written is bound to this design's parameters: it is
/// not a constant.
fn is_bound(text: &str) -> bool {
    let expression = split_named(text).map_or(text, |(_, rest)| rest).trim();
    !Expr::parse(expression).is_ok_and(|e| e.is_constant())
}

/// The source's design `design` (named `label`) in the row `config` and
/// the values `texts`, evaluated in `params`: the cascade moves constants
/// (written into the values), a bound value that breaks a rule is left
/// for the caller (`configured.broken`). An unknown row is refused with
/// the rows.
fn configure_tree(
    params: &Parameters,
    design: &DocState,
    label: &str,
    config: Option<&str>,
    texts: &BTreeMap<String, String>,
) -> Result<Configured, ModelError> {
    if let Some(row) = config
        && design.configurations.row(row).is_none()
    {
        return Err(invalid(format!(
            "{label} has no configuration {row} (its rows: {})",
            super::library_parts::row_names(&design.configurations)
        )));
    }
    let (values, pinned) = trial_values_in(params, design, label, &as_inputs(texts))?;
    let mut configured =
        part_options::configure_state(design, label, config, &values, &pinned).map_err(invalid)?;
    // A closed table's row goes with its combination, as in the design
    // itself: the row the values choose sets its other parameters too,
    // but for those the values set.
    let table = configured.state.configurations.clone();
    if table.closed
        && configured.broken.is_none()
        && let Some(row) = table.matching_row(&configured.state.parameters).cloned()
    {
        let mut expressions = Vec::new();
        for (name, expression) in &row.values {
            if table.is_option(name) || texts.contains_key(name.as_str()) {
                continue;
            }
            if let Some(id) = configured.state.parameters.find(name) {
                expressions.push((id, expression.as_str()));
            }
        }
        if !expressions.is_empty() {
            configured
                .state
                .parameters
                .set_expressions(&expressions)
                .map_err(|e| invalid(format!("{label} {}: {e}", row.name)))?;
            configured.state.settle_bindings();
        }
    }
    let mut parameters = texts.clone();
    for moved in &configured.moves {
        parameters.insert(moved.option.clone(), moved.to_expression.clone());
    }
    let values = if configured.moves.is_empty() {
        value_texts(&values)
    } else {
        let (moved, _) = trial_values_in(params, design, label, &as_inputs(&parameters))?;
        value_texts(&moved)
    };
    Ok(Configured {
        configured,
        parameters,
        values,
    })
}

impl DocState {
    /// The expressions that bind a linked design's options to parameters in
    /// this design follow parameter renames. The source's option names and
    /// any named-expression prefix stay as written.
    pub(super) fn rename_in_tree_options(&mut self, old: &str, new: &str) {
        for options in self
            .assembly
            .components
            .iter_mut()
            .filter_map(|component| component.link.as_mut()?.tree.as_mut()?.options.as_mut())
        {
            for text in options.parameters.values_mut() {
                let start = split_named(text)
                    .and_then(|_| text.find('='))
                    .map_or(0, |i| i + 1);
                let (prefix, expression) = text.split_at(start);
                if let Ok(expr) = Expr::parse(expression)
                    && expr.references().contains(&old)
                {
                    *text = format!(
                        "{prefix}{}",
                        replace_references(expression, &expr, old, new)
                    );
                }
            }
        }
    }

    /// The options of a design linked with its components and options as
    /// read: a new source kept in the design (the one of the same text
    /// when it has it), the options naming it.
    pub(super) fn keep_tree_options(&mut self, read: OptionsRead) -> TreeOptions {
        let OptionsRead {
            source,
            mut options,
        } = read;
        if let Some(mut source) = source {
            source.id = source_id(self, &source);
            if self.library_sources.get(source.id).is_none() {
                self.library_sources.0.push(source.clone());
            }
            options.source = source.id;
        }
        options
    }

    /// The options of the design linked with its components `component`
    /// set, nothing else changed.
    fn set_tree_options_record(&mut self, component: ComponentUid, options: TreeOptions) {
        if let Some(tree) = self
            .assembly
            .component_mut(component)
            .and_then(|c| c.link.as_mut())
            .and_then(|l| l.tree.as_mut())
        {
            tree.options = Some(options);
        }
    }
}

/// The link, tree and options of a design linked with its components and
/// options.
fn tree_options_of(
    state: &DocState,
    component: ComponentUid,
) -> Option<(ExternalLink, LinkTree, TreeOptions)> {
    let c = state.assembly.component(component)?;
    if c.library.is_some() {
        return None;
    }
    let link = c.link.clone()?;
    let tree = link.tree.clone()?;
    let options = tree.options.clone()?;
    Some((link, tree, options))
}

impl<K: Kernel> Document<K> {
    /// Inserts a design with components linked with options
    /// (`insert_component` with `path` and `parameters` or `config`):
    /// `design` read from `resolved` (its text `text`). The same file in
    /// the same row and values as a component of this design already: that
    /// component placed again.
    pub(super) fn insert_tree_with_options(
        &mut self,
        path: &str,
        options: &InsertOptions,
        design: &DocState,
        text: &str,
        resolved: &Path,
    ) -> Result<Inserted, ModelError> {
        check_transform(&options.transform)?;
        let parent = self.state.assembly.active;
        self.state.editable(parent)?;
        let stem = file_stem(path);
        // Recorded relative to the design when in its project (mitcad#929).
        let recorded = recorded_link_path(path, resolved, options.base.as_deref());
        let mut source = file_source(&recorded, design, &stem)?;
        let label = source.label();
        let texts: BTreeMap<String, String> = options
            .parameters
            .iter()
            .flatten()
            .map(|(name, value)| (name.clone(), option_text(design, name, value)))
            .collect();
        let config = options.config.clone();
        if let Some(shared) = self.shared_tree(&recorded, config.as_deref(), &texts, options) {
            return self.place_shared_tree(shared, options, parent, path);
        }
        let made = configure_tree(
            &self.state.parameters,
            design,
            &label,
            config.as_deref(),
            &texts,
        )?;
        let configured = &made.configured.state;
        // As its one component (mitcad#2429) when it has that shape.
        let single = single_component(configured);
        let origin = CopySource::Document(resolved.parent());
        let mut read = self.design_tree(configured, path, &origin, None, None, single.as_ref())?;
        let bodies = std::mem::take(&mut read.root);
        let looks = std::mem::take(&mut read.root_looks);
        let mounts = std::mem::take(&mut read.mounts);
        // Named after the file; a second component of the file, in other
        // options, after its row too (decision 8).
        let another = self.state.assembly.components.iter().any(|c| {
            c.library.is_none()
                && c.link
                    .as_ref()
                    .is_some_and(|l| l.path == recorded && l.tree.is_some())
        });
        let wanted = options
            .name
            .clone()
            .unwrap_or_else(|| match (&config, another) {
                (Some(row), true) => format!("{stem} ({row})"),
                _ => stem.clone(),
            });
        let plan = match &options.mount {
            Some(mount) => Some(self.plan_mount(&mounts, mount, &wanted)?),
            None => None,
        };
        let dropped = match &single {
            Some(top) => options.transform.after(&top.placement),
            None => options.transform,
        };
        let transform = plan.as_ref().map_or(dropped, |p| p.placement);
        let policy = match &single {
            Some(top) => configured.assembly.policy(top.component),
            None => configured.assembly.root_policy,
        };
        let moves = made.configured.moves.clone();
        let broken = made.configured.broken.clone();
        let tree_options = TreeOptions {
            source: SourceId(0),
            config,
            parameters: made.parameters,
            values: made.values,
            error: broken.as_ref().map(|b| b.text.clone()),
        };
        let digest = design_digest(text);
        let file = file_label(path);
        let undo = format!("Insert {file}");
        self.apply(|state| {
            source.id = source_id(state, &source);
            if state.library_sources.get(source.id).is_none() {
                state.library_sources.0.push(source.clone());
            }
            let name = match &options.name {
                Some(name) => {
                    state.check_component_name(name, ComponentUid(u32::MAX))?;
                    name.clone()
                }
                None => state.free_component_name(&wanted),
            };
            let made = state.assembly.create(Some(&name), None);
            state.assembly.set_policy(made, policy);
            let occurrence = state.assembly.place(made, parent, transform);
            let base = BaseDef {
                source: Some(file.clone()),
                linked_tree: true,
                ..BaseDef::new(bodies)
            };
            let added = state.add_feature_in(&FeatureDef::Base(base), None, made)?;
            state.give_new_link_looks(added.uid, &looks)?;
            let frames = super::mounts::add_linked_mounts(state, made, &mounts)?;
            let mut tree = state.build_link_tree(made, &read, &file)?;
            tree.options = Some(TreeOptions {
                source: source.id,
                ..tree_options
            });
            state.assembly.component_mut(made).expect("made").link = Some(ExternalLink {
                path: recorded,
                digest,
                feature: added.uid,
                envelope: None,
                frames: Vec::new(),
                looks: true,
                given: Vec::new(),
                parts: None,
                unlinked: Vec::new(),
                tree: Some(tree),
                board: None,
            });
            let joint = match &plan {
                Some(plan) => Some(super::mounts::attach_mount(
                    state, parent, occurrence, &frames, plan,
                )?),
                None => None,
            };
            let inserted = Inserted {
                component: made,
                occurrence,
                joint,
                frames,
                plan,
                moves,
                broken,
            };
            Ok((undo, inserted))
        })
    }

    /// A component of this design linked with its components from the
    /// file `recorded` in the row `config` and the values `texts` (and,
    /// when the insert names it, of that name), which another insert of
    /// them places again.
    fn shared_tree(
        &self,
        recorded: &str,
        config: Option<&str>,
        texts: &BTreeMap<String, String>,
        options: &InsertOptions,
    ) -> Option<ComponentUid> {
        self.state
            .assembly
            .components
            .iter()
            .filter(|c| options.name.as_ref().is_none_or(|name| *name == c.name))
            .find(|c| {
                tree_options_of(&self.state, c.uid).is_some_and(|(link, _, o)| {
                    link.path == recorded
                        && link.parts.is_none()
                        && o.config.as_deref() == config
                        && o.parameters == *texts
                })
            })
            .map(|c| c.uid)
    }

    /// Another occurrence of the linked component `made` (an insert of the
    /// same file in the same options), placed as an insert places it.
    fn place_shared_tree(
        &mut self,
        made: ComponentUid,
        options: &InsertOptions,
        parent: ComponentUid,
        path: &str,
    ) -> Result<Inserted, ModelError> {
        // (The parent is editable: neither it nor one of its components.)
        let name = self.state.assembly.name(made);
        // Its mount frames, its own joint origins on them.
        let own: Vec<_> = self
            .frames_under(made)
            .into_iter()
            .filter(|f| f.frame.path.is_empty())
            .collect();
        let frames: Vec<MountFrame> = own.iter().map(|f| f.frame.clone()).collect();
        let mounts: Vec<SourceMount> = own
            .iter()
            .map(|f| SourceMount {
                spec: f.frame.spec.clone(),
                feature: f.frame.feature,
                frame: f.local,
            })
            .collect();
        let plan = match &options.mount {
            Some(mount) => Some(self.plan_mount(&mounts, mount, &name)?),
            None => None,
        };
        // As its one component (mitcad#2429): where the design's root
        // places that one.
        let top = self
            .state
            .assembly
            .component(made)
            .and_then(|c| c.link.as_ref())
            .and_then(|l| l.tree.as_ref())
            .and_then(|t| t.top);
        let dropped = match &top {
            Some(top) => options.transform.after(&top.placement),
            None => options.transform,
        };
        let transform = plan.as_ref().map_or(dropped, |p| p.placement);
        let undo = format!("Insert {}", file_label(path));
        self.apply(|state| {
            let occurrence = state.assembly.place(made, parent, transform);
            let joint = match &plan {
                Some(plan) => Some(super::mounts::attach_mount(
                    state, parent, occurrence, &frames, plan,
                )?),
                None => None,
            };
            let inserted = Inserted {
                component: made,
                occurrence,
                joint,
                frames,
                plan,
                moves: Vec::new(),
                broken: None,
            };
            Ok((undo, inserted))
        })
    }

    /// Changes the options of a design linked with its components
    /// (`set_component_parameters`; one without options yet takes its
    /// first, its file read now): the kept source configured in the new
    /// row and values and the tree updated in place, as one undo step
    /// (`Change Options of Slide`). A bound value that breaks the source's
    /// rules is kept with the options' `error` (`broken`), the tree as it
    /// was.
    pub(super) fn set_tree_options(
        &mut self,
        change: &OptionsChange,
    ) -> Result<OptionsChanged, ModelError> {
        let component = change.component;
        let c = self
            .state
            .assembly
            .component(component)
            .ok_or_else(|| invalid(format!("component {component} does not exist")))?;
        let name = c.name.clone();
        let link = c
            .link
            .clone()
            .ok_or_else(|| invalid(format!("{name} is not a linked design")))?;
        let tree = link
            .tree
            .clone()
            .ok_or_else(|| invalid(format!("{name} is not linked with its components")))?;
        if change.parameters.is_empty() && change.config.is_none() {
            return Err(invalid("set_component_parameters: nothing to change"));
        }
        if link.parts.is_some() {
            return Err(invalid(format!(
                "{name} links chosen parts of its design; a design linked with options takes \
                 the whole design"
            )));
        }
        let old = tree.options.clone();
        // The source kept, or the file read now for its first options.
        let (source, fresh, digest) = match &old {
            Some(o) => {
                let source = self
                    .state
                    .library_sources
                    .get(o.source)
                    .cloned()
                    .ok_or_else(|| {
                        invalid(format!("library source {} is not in the design", o.source))
                    })?;
                (source, false, link.digest.clone())
            }
            None => {
                let (text, design) = self.read_link(&link, None)?;
                let source = file_source(&link.path, &design, &file_stem(&link.path))?;
                (source, true, design_digest(&text))
            }
        };
        let label = source.label();
        let design = source
            .design
            .state()
            .map_err(|e| invalid(format!("{label}: {e}")))?;
        let mut texts = old
            .as_ref()
            .map(|o| o.parameters.clone())
            .unwrap_or_default();
        for (option, value) in &change.parameters {
            match value {
                Some(value) => {
                    texts.insert(option.clone(), option_text(&design, option, value));
                }
                // Its own value dropped, so that the row's holds; none to
                // drop is no error.
                None => {
                    texts.remove(option);
                }
            }
        }
        let config = change
            .config
            .clone()
            .or_else(|| old.as_ref().and_then(|o| o.config.clone()));
        let made = configure_tree(
            &self.state.parameters,
            &design,
            &label,
            config.as_deref(),
            &texts,
        )?;
        let moves = made.configured.moves.clone();
        let broken = made.configured.broken.clone();
        let options = TreeOptions {
            source: old.as_ref().map_or(SourceId(0), |o| o.source),
            config,
            parameters: made.parameters,
            values: made.values,
            error: broken.as_ref().map(|b| b.text.clone()),
        };
        // Read in the options, but for a value the rules do not allow.
        let (read, envelopes) = if broken.is_none() {
            let state = &made.configured.state;
            let top = top_now(&tree, state);
            let folder = self.part_folder(component);
            let origin = CopySource::Document(folder.as_deref());
            let read = self.design_tree(
                state,
                &link.path,
                &origin,
                None,
                Some((component, &tree)),
                top.as_ref(),
            )?;
            let envelopes = self.read_tree_envelopes(
                state,
                &link.path,
                read.parts.as_deref(),
                &tree,
                read.top.as_ref(),
            )?;
            (Some(read), envelopes)
        } else {
            (None, Vec::new())
        };
        let update = TreeUpdate {
            component,
            digest,
            file: file_label(&link.path),
            read,
            envelopes,
            options: Some(OptionsRead {
                source: fresh.then_some(source),
                options,
            }),
        };
        let undo = format!("Change Options of {name}");
        self.apply(|state| {
            let mut messages = Vec::new();
            state.update_link_tree(update, &mut messages)?;
            let part = state
                .assembly
                .component(component)
                .and_then(|c| c.link.as_ref())
                .map_or(link.feature, |l| l.feature);
            let changed = OptionsChanged {
                component,
                part,
                moves,
                broken,
            };
            Ok((undo, changed))
        })
    }

    /// A design linked with its components and options read again from
    /// its file (Update Link, opening): the file's design `design` (at
    /// `path`) as the source kept from now on, configured in the options;
    /// the options alone when a bound value breaks its rules now.
    pub(super) fn tree_file_options(
        &self,
        path: &str,
        design: &DocState,
        options: &TreeOptions,
    ) -> Result<FileOptions, ModelError> {
        let source = file_source(path, design, &file_stem(path))?;
        let label = source.label();
        let made = configure_tree(
            &self.state.parameters,
            design,
            &label,
            options.config.as_deref(),
            &options.parameters,
        )?;
        let error = made.configured.broken.as_ref().map(|b| b.text.clone());
        let read = OptionsRead {
            source: Some(source),
            options: TreeOptions {
                source: options.source,
                config: options.config.clone(),
                parameters: made.parameters,
                values: made.values,
                error: error.clone(),
            },
        };
        Ok(match error {
            Some(why) => FileOptions::Kept(read, why),
            None => FileOptions::Read(Box::new(made.configured.state), read),
        })
    }

    /// The design a link with its components shows read from its file
    /// (Show as Envelope): in its options when it has them, else as the
    /// file has it; as the file has it too when the options cannot be
    /// taken.
    pub(super) fn tree_design_in_options(&self, tree: &LinkTree, design: DocState) -> DocState {
        let Some(options) = &tree.options else {
            return design;
        };
        let label = self
            .state
            .library_sources
            .get(options.source)
            .map_or_else(String::new, LibrarySourceDef::label);
        match configure_tree(
            &self.state.parameters,
            &design,
            &label,
            options.config.as_deref(),
            &options.parameters,
        ) {
            Ok(made) if made.configured.broken.is_none() => made.configured.state,
            _ => design,
        }
    }

    /// The designs linked with their components and options whose values
    /// change in `next` (an edit of this design's parameters): each read
    /// again in its options and updated in place, in the edit's undo step;
    /// one whose values the source's rules do not allow, or that cannot be
    /// read in them, keeps what it was with the options' `error`
    /// (decision 11: the change itself goes through). Whether anything
    /// changed.
    pub(super) fn follow_tree_options(&self, next: &mut DocState) -> Result<bool, ModelError> {
        let linked: Vec<ComponentUid> = next
            .assembly
            .components
            .iter()
            .filter(|c| tree_options_of(next, c.uid).is_some())
            .map(|c| c.uid)
            .collect();
        let mut changed = false;
        for component in linked {
            let Some((link, tree, options)) = tree_options_of(next, component) else {
                continue;
            };
            let Some(source) = next.library_sources.get(options.source).cloned() else {
                continue;
            };
            let label = source.label();
            let Ok(design) = source.design.state() else {
                continue;
            };
            let failed = |next: &mut DocState, why: String, values: BTreeMap<String, String>| {
                if options.error.as_deref() == Some(why.as_str()) && options.values == values {
                    return false;
                }
                next.set_tree_options_record(
                    component,
                    TreeOptions {
                        values,
                        error: Some(why),
                        ..options.clone()
                    },
                );
                true
            };
            let values = match trial_values_in(
                &next.parameters,
                &design,
                &label,
                &as_inputs(&options.parameters),
            ) {
                Ok((values, _)) => value_texts(&values),
                Err(e) => {
                    changed |= failed(next, e.to_string(), options.values.clone());
                    continue;
                }
            };
            // A previous error can leave these same values in the record.
            // Configure again to distinguish recovery from a rule still broken.
            if values == options.values && options.error.is_none() {
                continue;
            }
            let made = match configure_tree(
                &next.parameters,
                &design,
                &label,
                options.config.as_deref(),
                &options.parameters,
            ) {
                Ok(made) => made,
                Err(e) => {
                    changed |= failed(next, e.to_string(), values);
                    continue;
                }
            };
            if let Some(broken) = &made.configured.broken {
                changed |= failed(next, broken.text.clone(), made.values);
                continue;
            }
            let now = TreeOptions {
                source: options.source,
                config: options.config.clone(),
                parameters: made.parameters.clone(),
                values: made.values.clone(),
                error: None,
            };
            let state = &made.configured.state;
            let top = top_now(&tree, state);
            let folder = self.part_folder(component);
            let origin = CopySource::Document(folder.as_deref());
            let read = self
                .design_tree_in(
                    &next.assembly,
                    state,
                    &link.path,
                    &origin,
                    None,
                    Some((component, &tree)),
                    top.as_ref(),
                )
                .and_then(|read| {
                    let envelopes = self.read_tree_envelopes(
                        state,
                        &link.path,
                        read.parts.as_deref(),
                        &tree,
                        read.top.as_ref(),
                    )?;
                    Ok((read, envelopes))
                });
            let mut trial = next.clone();
            let outcome = read.and_then(|(read, envelopes)| {
                let update = TreeUpdate {
                    component,
                    digest: link.digest.clone(),
                    file: file_label(&link.path),
                    read: Some(read),
                    envelopes,
                    options: Some(OptionsRead {
                        source: None,
                        options: now,
                    }),
                };
                let mut messages = Vec::new();
                trial.update_link_tree(update, &mut messages)
            });
            match outcome {
                Ok(()) => {
                    *next = trial;
                    changed = true;
                }
                Err(ModelError::Cancelled) => return Err(ModelError::Cancelled),
                Err(e) => changed |= failed(next, e.to_string(), made.values),
            }
        }
        Ok(changed)
    }

    /// The options of a design linked with its components and options as
    /// the queries show them (`component_options`): `part` is its base
    /// feature; None for another component.
    pub(super) fn tree_component_options(
        &self,
        component: ComponentUid,
    ) -> Option<ComponentOptions> {
        let (link, _, options) = tree_options_of(&self.state, component)?;
        let source = self.state.library_sources.get(options.source)?;
        let label = source.label();
        let bound: BTreeSet<String> = options
            .parameters
            .iter()
            .filter(|(_, text)| is_bound(text))
            .map(|(name, _)| name.clone())
            .collect();
        let made = source
            .design
            .state()
            .map_err(|e| invalid(format!("{label}: {e}")))
            .and_then(|design| {
                configure_tree(
                    &self.state.parameters,
                    &design,
                    &label,
                    options.config.as_deref(),
                    &options.parameters,
                )
            });
        let (configured, error) = match made {
            Ok(made) => {
                let error = options
                    .error
                    .clone()
                    .or_else(|| made.configured.broken.as_ref().map(|b| b.text.clone()));
                (Some(made.configured), error)
            }
            Err(e) => (
                None,
                Some(options.error.clone().unwrap_or_else(|| e.to_string())),
            ),
        };
        let combination = configured
            .as_ref()
            .map(|c| {
                part_options::combination(
                    &c.state,
                    options.config.as_deref(),
                    &naming(source, false),
                    &BTreeMap::new(),
                )
            })
            .unwrap_or_default();
        Some(ComponentOptions {
            component,
            part: link.feature,
            source: options.source,
            config: options.config,
            parameters: options.parameters,
            bound,
            configured,
            combination,
            error,
        })
    }

    /// The `configure` query of a design linked with its components and
    /// options: as a derived part's (the choosers with its values,
    /// `overrides` tried instead, its rows), with its `parameters` as
    /// written and its `error`. None for another component.
    pub(super) fn tree_configure_json(
        &self,
        component: ComponentUid,
        overrides: &BTreeMap<String, ValueInput>,
        config: Option<&str>,
    ) -> Option<Result<Value, ModelError>> {
        let (_, _, options) = tree_options_of(&self.state, component)?;
        Some(self.tree_configure_answer(&options, overrides, config))
    }

    fn tree_configure_answer(
        &self,
        options: &TreeOptions,
        overrides: &BTreeMap<String, ValueInput>,
        config: Option<&str>,
    ) -> Result<Value, ModelError> {
        let source = self
            .state
            .library_sources
            .get(options.source)
            .ok_or_else(|| {
                invalid(format!(
                    "library source {} is not in the design",
                    options.source
                ))
            })?;
        let label = source.label();
        let design = source
            .design
            .state()
            .map_err(|e| invalid(format!("{label}: {e}")))?;
        // The row tried, one the source has.
        if let Some(row) = config
            && design.configurations.row(row).is_none()
        {
            return Err(invalid(format!(
                "{label} has no configuration {row} (its rows: {})",
                super::library_parts::row_names(&design.configurations)
            )));
        }
        let row = config.or(options.config.as_deref());
        let mut texts = options.parameters.clone();
        for (option, value) in overrides {
            texts.insert(option.clone(), option_text(&design, option, value));
        }
        let (values, pinned) =
            trial_values_in(&self.state.parameters, &design, &label, &as_inputs(&texts))?;
        let mut answer = part_options::configure_json(
            &design,
            &label,
            row,
            &values,
            &pinned,
            &texts,
            Some(&naming(source, false)),
        )
        .map_err(invalid)?;
        rows_json(&mut answer, &design, row);
        answer["parameters"] = json!(options.parameters);
        answer["error"] = options.error.clone().map_or(Value::Null, Value::from);
        Ok(answer)
    }
}
