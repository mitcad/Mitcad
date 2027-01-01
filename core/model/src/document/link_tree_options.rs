// SPDX-License-Identifier: MIT
//! A design linked with its components and options (mitcad#2695;
//! `reference/linked-designs.md`, "A design linked with its components" and "Options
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
//! holds). A change of this design's parameters that changes a value, or
//! of a table that a value looks up in itself (mitcad#6696), does the same
//! in its undo step ([`Document::follow_tree_options`]); the
//! lines reading it again writes (a placement's own value of a joint the
//! new options leave out dropped) are the command's, as Update Link's are
//! (mitcad#4253, [`Document::take_link_messages`]); a value
//! the source's rules or closed table do not allow keeps the tree as it
//! was and gives the options an `error`, the change itself goes through
//! (decision 11). A file read again (Update Link, opening) becomes the
//! kept source and is read in the options.
//!
//! Two inserts of one file that give its design the same values (its
//! user parameters after the row, the values and the cascade; a value
//! bound to this design's parameters by its expression) share one
//! component (mitcad#2691, `component_reuse.rs`); other options make a
//! component of their own. The first is named after the file (`slide`),
//! another of the same file after its row too (`slide (L450)`).
//!
//! A library part whose design joins its components (mitcad#2911)
//! inserted with options is linked the same way (mitcad#2948,
//! [`Document::insert_library_tree_with_options`]): the library's
//! component is the kept source, the part is named and recorded as a
//! library part with options is, each insert makes its own component, its
//! images come from its library ([`TreeOrigin`]), and another version
//! replaces its source in place ([`Document::update_library_tree_options`]).
//!
//! The kept source is read as its options read it
//! ([`LibrarySourceDef::state`], mitcad#5168): a library part cut to length
//! whose design at its version has no length option (mitcad#4462) has it
//! here too, on insert, an options change, another version, an edit of a
//! bound parameter, the `configure` query and the component's options.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};

use super::component_options::{
    check_change, file_source, file_stem, naming, recorded_standard, rows_json, source_id,
    trial_values_in,
};
use super::component_reuse::{ProductKey, per_occurrence_texts, renamed_after_values};
use super::components::{check_transform, file_label, recorded_link_path};
use super::copy::CopySource;
use super::design_digest::{design_digest, digest_now};
use super::link_tree::{TreeUpdate, single_component, top_now};
use super::linked_component_names::DesignName;
use super::linked_looks::{grain_line, wants_grain};
use super::mounts::Inserted;
use super::{
    ComponentOptions, DocState, Document, InsertOptions, LibraryChange, LibraryPart, ModelError,
    OptionsChange, OptionsChanged, invalid,
};
use crate::assembly::{ExternalLink, LinkTree, TreeOptions};
use crate::build::{LibrarySourceDef, SourceId};
use crate::expr::{Expr, format_number_exact, replace_references, value_to_expression};
use crate::features::{BaseDef, FeatureDef, ValueInput};
use crate::ids::ComponentUid;
use crate::kernel::Kernel;
use crate::library::{LibraryRequest, LibrarySource, LinkResolver};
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
pub(super) struct Configured {
    pub configured: ConfiguredSource,
    pub parameters: BTreeMap<String, String>,
    pub values: BTreeMap<String, String>,
}

/// The values as written, as values an insert takes.
pub(super) fn as_inputs(texts: &BTreeMap<String, String>) -> BTreeMap<String, ValueInput> {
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
pub(super) fn option_text(design: &DocState, name: &str, input: &ValueInput) -> String {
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

/// Where the expression of a value as written starts: after the `=` of a
/// named one (`Length = Drawer + 50 mm`), else at its start.
fn expression_start(text: &str) -> usize {
    split_named(text)
        .and_then(|_| text.find('='))
        .map_or(0, |i| i + 1)
}

/// Whether a value as written looks something up in one of `tables` itself
/// (mitcad#6696); of a named one (`Length = INDEX(Sizes.Length; 1)`) the
/// expression counts.
fn reads_table(text: &str, tables: &BTreeSet<String>) -> bool {
    let expression = split_named(text).map_or(text, |(_, rest)| rest).trim();
    Expr::parse(expression).is_ok_and(|expr| {
        expr.table_references()
            .iter()
            .any(|(table, _)| tables.contains(*table))
    })
}

/// Whether a value as written is bound to this design's parameters: it is
/// not a constant.
pub(super) fn is_bound(text: &str) -> bool {
    let expression = split_named(text).map_or(text, |(_, rest)| rest).trim();
    !Expr::parse(expression).is_ok_and(|e| e.is_constant())
}

/// Lets go of the constants among a component's values as written (`texts`)
/// that another `row` of its source, or the values `given`, set
/// (mitcad#6281, `part_options::released`).
pub(super) fn release_texts(
    source: &LibrarySourceDef,
    design: &DocState,
    texts: &mut BTreeMap<String, String>,
    given: &BTreeSet<String>,
    row: bool,
) {
    let length = part_options::length_parameter(source.build.as_ref());
    let own = texts
        .iter()
        .filter(|(_, text)| !is_bound(text))
        .map(|(name, _)| name.as_str());
    let gone = part_options::released(&design.configurations, own, given, row, length.as_deref());
    texts.retain(|name, _| !gone.contains(name));
}

/// The options of values as written that are bound to this design's
/// parameters ([`is_bound`]).
pub(super) fn bound_names(texts: &BTreeMap<String, String>) -> BTreeSet<String> {
    texts
        .iter()
        .filter(|(_, text)| is_bound(text))
        .map(|(name, _)| name.clone())
        .collect()
}

/// The source's design `design` (named `label`) in the row `config` and
/// the values `texts`, evaluated in `params`: the cascade moves constants
/// (written into the values), a bound value that breaks a rule is left
/// for the caller (`configured.broken`). An unknown row is refused with
/// the rows.
pub(super) fn configure_tree(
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
    let configured =
        part_options::configure_state(design, label, config, &values, &pinned).map_err(invalid)?;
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
        self.edit_tree_option_expressions(|expression| {
            if let Ok(expr) = Expr::parse(expression)
                && expr.references().contains(&old)
            {
                *expression = replace_references(expression, &expr, old, new);
            }
        });
    }

    /// Runs `edit` on the expression of every value of a linked design's
    /// options as written: without the name in front of a named one
    /// (`Length = Drawer + 50 mm`), which stays.
    pub(super) fn edit_tree_option_expressions(&mut self, mut edit: impl FnMut(&mut String)) {
        for options in self
            .assembly
            .components
            .iter_mut()
            .filter_map(|component| component.link.as_mut()?.tree.as_mut()?.options.as_mut())
        {
            for text in options.parameters.values_mut() {
                let start = expression_start(text);
                let mut expression = text.split_off(start);
                edit(&mut expression);
                text.push_str(&expression);
            }
        }
    }

    /// The options of linked designs whose value's expression `uses` holds
    /// for, in words: `the option Length of slide`.
    pub(super) fn tree_option_users(&self, uses: &dyn Fn(&Expr) -> bool) -> Vec<String> {
        let mut users = Vec::new();
        for component in &self.assembly.components {
            let Some(options) = component
                .link
                .as_ref()
                .and_then(|link| link.tree.as_ref()?.options.as_ref())
            else {
                continue;
            };
            for (option, text) in &options.parameters {
                if Expr::parse(&text[expression_start(text)..]).is_ok_and(|expr| uses(&expr)) {
                    users.push(format!("the option {option} of {}", component.name));
                }
            }
        }
        users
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
            self.library_sources.keep(&source);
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

/// Where a design linked with its components and options reads the images
/// of its appearances from: its file's folder, or its library at the
/// version recorded (a library part, mitcad#2948; nothing to read without
/// libraries set up here).
enum TreeOrigin {
    Folder(Option<PathBuf>),
    Library(Option<Arc<dyn LinkResolver>>, LibraryRequest),
}

impl TreeOrigin {
    fn copy_source(&self) -> CopySource<'_> {
        match self {
            Self::Folder(folder) => CopySource::Document(folder.as_deref()),
            Self::Library(Some(resolver), request) => CopySource::Library {
                resolver: &**resolver,
                request,
            },
            Self::Library(None, _) => CopySource::SameDocument,
        }
    }
}

/// What the base features of a design linked with its components say they
/// come from, and its messages name: the file, or a library part's library
/// and file (`test-hinges hinge-box.mitcad`, mitcad#2948).
fn tree_file(state: &DocState, component: ComponentUid, path: &str) -> String {
    match state
        .assembly
        .component(component)
        .and_then(|c| c.library.as_ref())
    {
        Some(library) => format!("{} {}", library.library, file_label(path)),
        None => file_label(path),
    }
}

/// What a component linking the design file `path` with its components and
/// options is named: the design's `base`; a second one of the file, in other
/// options, after its row `config` too (decision 8). `except`: the component
/// itself, when it is there already.
pub(super) fn tree_name(
    state: &DocState,
    base: &str,
    path: &str,
    config: Option<&str>,
    except: Option<ComponentUid>,
) -> String {
    let another = state.assembly.components.iter().any(|c| {
        Some(c.uid) != except
            && c.library.is_none()
            && c.link
                .as_ref()
                .is_some_and(|l| l.path == path && l.tree.is_some())
    });
    match config {
        Some(row) if another => format!("{base} ({row})"),
        _ => base.to_owned(),
    }
}

/// Whether `component` is a library part linked with its components and
/// options (mitcad#2948): its source is the one the design keeps, which
/// another version replaces.
pub(super) fn is_library_tree_with_options(state: &DocState, component: ComponentUid) -> bool {
    state
        .assembly
        .component(component)
        .is_some_and(|c| c.library.is_some())
        && tree_options_of(state, component).is_some()
}

/// The link, tree and options of a design linked with its components and
/// options (a file's, or a library part's, mitcad#2948).
fn tree_options_of(
    state: &DocState,
    component: ComponentUid,
) -> Option<(ExternalLink, LinkTree, TreeOptions)> {
    let c = state.assembly.component(component)?;
    let link = c.link.clone()?;
    let tree = link.tree.clone()?;
    let options = tree.options.clone()?;
    Some((link, tree, options))
}

impl<K: Kernel> Document<K> {
    /// Inserts a design with components linked with options
    /// (`insert_component` with `path` and `parameters` or `config`):
    /// `design` read from `resolved` (its text `text`). With `reuse`, the
    /// same file in the same values as a component of this design already:
    /// that component placed again (mitcad#2691).
    pub(super) fn insert_tree_with_options(
        &mut self,
        path: &str,
        options: &InsertOptions,
        design: &DocState,
        text: &str,
        resolved: &Path,
        reuse: bool,
    ) -> Result<Inserted, ModelError> {
        check_transform(&options.transform)?;
        let parent = self.state.assembly.active;
        self.state.editable(parent)?;
        let stem = file_stem(path);
        // Recorded relative to the design when in its project (mitcad#929).
        let recorded = recorded_link_path(path, resolved, options.base.as_deref());
        // Read again from where it was read while the design has no folder
        // (mitcad#2691: an occurrence moved to other options).
        self.remember_link_folder(&recorded, options.base.as_deref());
        let mut source = file_source(&recorded, design, &stem)?;
        let label = source.label();
        let texts: BTreeMap<String, String> = options
            .parameters
            .iter()
            .flatten()
            .map(|(name, value)| (name.clone(), option_text(design, name, value)))
            .collect();
        let config = options.config.clone();
        // Chosen parts only (mitcad#3958): named in the design as the
        // file has it, taken from it configured.
        let chosen = match &options.parts {
            Some(input) => Some(super::link_parts::resolve_parts(design, input)?),
            None => None,
        };
        let made = configure_tree(
            &self.state.parameters,
            design,
            &label,
            config.as_deref(),
            &texts,
        )?;
        // Values that no row of the table has together are refused
        // (mitcad#6281).
        if !options.own_values {
            let given: BTreeSet<String> = texts.keys().cloned().collect();
            part_options::check_given(&label, &made.configured, &given, None).map_err(invalid)?;
        }
        // A value that breaks the design's rules gives chosen parts nothing
        // to read them from.
        if let (Some(_), Some(broken)) = (&chosen, &made.configured.broken) {
            return Err(invalid(format!(
                "{} cannot be linked in these options: {}",
                file_label(path),
                broken.text
            )));
        }
        // Chosen parts make a component of their own: another insert of
        // the file may hold other parts or the whole design.
        if reuse && chosen.is_none() {
            let bound: BTreeSet<String> = made
                .parameters
                .iter()
                .filter(|(_, text)| is_bound(text))
                .map(|(name, _)| name.clone())
                .collect();
            let key = ProductKey::of(
                source_id(&self.state, &source),
                &made.configured.state,
                &made.parameters,
                &bound,
            );
            if let Some(shared) = self.reusable(&key, options.name.as_deref(), None) {
                return self.place_shared(
                    shared,
                    &made.configured.state,
                    options,
                    parent,
                    format!("Insert {}", file_label(path)),
                    made.configured.moves.clone(),
                    made.configured.broken.clone(),
                );
            }
        }
        let configured = &made.configured.state;
        // As its one component (mitcad#2429) when it has that shape; chosen
        // parts are named from its root.
        let single = if chosen.is_some() {
            None
        } else {
            single_component(configured)
        };
        let origin = CopySource::Document(resolved.parent());
        let mut read = self.design_tree(
            configured,
            path,
            &origin,
            chosen.as_deref(),
            None,
            single.as_ref(),
        )?;
        // A chosen part the row or the values take out of the design is
        // said in words (mitcad#3958): nothing else stands in for it.
        if let Some(part) = read.parts.iter().flatten().find(|p| p.gone) {
            let file = file_label(path);
            let what = match part.body {
                Some(_) => None,
                None => Some(design.assembly.path_name(&part.occurrence)),
            };
            let closed = design.configurations.closed;
            return Err(invalid(match (what, &config) {
                (Some(name), Some(row)) if closed => format!(
                    "{name} is not in {file} in the configuration row {row}: choose another row \
                     or untick it"
                ),
                (None, Some(row)) if closed => format!(
                    "A chosen body is not in {file} in the configuration row {row}: choose \
                     another row or untick it"
                ),
                (Some(name), Some(row)) => format!(
                    "{name} is not in {file} in the preset {row}: choose another preset or \
                     untick it"
                ),
                (None, Some(row)) => format!(
                    "A chosen body is not in {file} in the preset {row}: choose another preset \
                     or untick it"
                ),
                (Some(name), None) => format!(
                    "{name} is not in {file} in these options: choose other values or untick it"
                ),
                (None, None) => format!(
                    "A chosen body is not in {file} in these options: choose other values or \
                     untick it"
                ),
            }));
        }
        // What failed in it (mitcad#7200, mitcad#7658).
        let failures = self
            .take_link_failures(read.parts.as_deref())
            .unwrap_or_default();
        let chosen_parts = read.parts.clone();
        let bodies = std::mem::take(&mut read.root);
        let looks = std::mem::take(&mut read.root_looks);
        // Kept in the read too: the frames of its parts ride on the
        // components built for them (mitcad#4955).
        let mounts = read.mounts.clone();
        // Named after the design (mitcad#7917).
        let named = DesignName::of(design, path);
        let wanted = options.name.clone().unwrap_or_else(|| {
            tree_name(&self.state, &named.base, &recorded, config.as_deref(), None)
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
        // The overlaps it accepts (mitcad#7242).
        let overlaps = configured.overlaps_for_links();
        let masses = self.masses_to_link(configured, path, false)?;
        let moves = made.configured.moves.clone();
        let broken = made.configured.broken.clone();
        let tree_options = TreeOptions {
            source: SourceId(0),
            config,
            parameters: made.parameters,
            values: made.values,
            error: broken.as_ref().map(|b| b.text.clone()),
            modeled_threads: false,
        };
        let digest = design_digest(text);
        let file = file_label(path);
        let undo = format!("Insert {file}");
        let inserted = self.apply(|state| {
            source.id = source_id(state, &source);
            state.library_sources.keep(&source);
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
            // Its bodies' names in the design (mitcad#3623).
            state.give_new_link_names(added.uid);
            let mut frames = super::mounts::add_linked_mounts(state, made, &mounts)?;
            let mut tree = state.build_link_tree(made, &read, &file)?;
            // Frames of the design's parts ride on them (mitcad#4955).
            super::mounts::frame_paths(state, made, &mut frames);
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
                grain: true,
                given: Vec::new(),
                // Its chosen parts (mitcad#3958), each with its name now.
                parts: chosen_parts,
                unlinked: Vec::new(),
                tree: Some(tree),
                board: None,
                references: None,
                policy: true,
                overlaps,
                masses,
                failures,
                naming: Some(named.naming(options.name.is_some(), &wanted)),
            });
            // With a mechanism that can move in its row: Flexible
            // (mitcad#3608).
            state.flexible_by_default(occurrence);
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
                reused: false,
                others: Vec::new(),
            };
            Ok((undo, inserted))
        })?;
        self.say_failures(inserted.component);
        Ok(inserted)
    }

    /// Where the design linked with its components `component` (in
    /// `state`) reads the images of its appearances from: a library
    /// part's library at its recorded version (mitcad#2948), else its
    /// file's folder.
    fn tree_origin(&self, state: &DocState, component: ComponentUid) -> TreeOrigin {
        match state
            .assembly
            .component(component)
            .and_then(|c| c.library.as_ref())
        {
            Some(library) => TreeOrigin::Library(
                self.link_resolver(),
                LibraryRequest {
                    library: library.library.clone(),
                    url: library.url.clone(),
                    rev: library.rev.clone(),
                    component: library.component.clone(),
                },
            ),
            None => TreeOrigin::Folder(self.part_folder(component)),
        }
    }

    /// Inserts a library part whose design joins its components (a box
    /// with a hinged lid, [`super::link_tree::library_keeps_components`])
    /// linked with options (`insert_component` with `library` and
    /// `parameters`, mitcad#2948): as a design file with components is
    /// linked with options, its design (`design`, from the library's
    /// component `read`, kept as `source`) configured in the row and the
    /// values and read with its components and joints, read only; named
    /// and recorded as a library part with options is (its designation in
    /// those options).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn insert_library_tree_with_options(
        &mut self,
        part: &LibraryPart,
        options: &InsertOptions,
        parameters: &BTreeMap<String, ValueInput>,
        read: &LibrarySource,
        mut source: LibrarySourceDef,
        design: &DocState,
    ) -> Result<Inserted, ModelError> {
        check_transform(&options.transform)?;
        let parent = self.state.assembly.active;
        self.state.editable(parent)?;
        let label = source.label();
        let texts: BTreeMap<String, String> = parameters
            .iter()
            .map(|(name, value)| (name.clone(), option_text(design, name, value)))
            .collect();
        let config = part.config.clone();
        let made = configure_tree(
            &self.state.parameters,
            design,
            &label,
            config.as_deref(),
            &texts,
        )?;
        // Values that no row of the table has together are refused
        // (mitcad#6281).
        if !options.own_values {
            let length = part_options::length_parameter(source.build.as_ref());
            let given: BTreeSet<String> = texts.keys().cloned().collect();
            part_options::check_given(&label, &made.configured, &given, length.as_deref())
                .map_err(invalid)?;
        }
        // Its threads modeled when asked (mitcad#6716).
        if options.modeled_threads {
            super::check_modeled_threads(&made.configured.state, &label)?;
        }
        let mut kept = Vec::new();
        let modeled = self.with_modeled_threads(
            &made.configured.state,
            options.modeled_threads,
            &label,
            &mut kept,
        )?;
        let configured = modeled.as_ref().unwrap_or(&made.configured.state);
        let combination = part_options::combination(
            configured,
            config.as_deref(),
            &naming(&source, false, &part.standard),
            &BTreeMap::new(),
        );
        // As its one component (mitcad#2429) when it has that shape.
        let single = single_component(configured);
        // Its images from the commit it was read at.
        let origin = TreeOrigin::Library(
            self.link_resolver(),
            LibraryRequest {
                library: read.library.clone(),
                url: read.url.clone(),
                rev: read.rev.clone(),
                component: read.component.clone(),
            },
        );
        let mut tree_read = self.design_tree(
            configured,
            &read.path,
            &origin.copy_source(),
            None,
            None,
            single.as_ref(),
        )?;
        // What failed in it (mitcad#7200, mitcad#7658).
        let failures = self.take_link_failures(None).unwrap_or_default();
        let bodies = std::mem::take(&mut tree_read.root);
        let looks = std::mem::take(&mut tree_read.root_looks);
        // Kept in the read too: the frames of its parts ride on the
        // components built for them (mitcad#4955).
        let mounts = tree_read.mounts.clone();
        let wanted = options.name.clone().unwrap_or_else(|| {
            if combination.designation.is_empty() {
                source.name.clone()
            } else {
                combination.designation.clone()
            }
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
        // The overlaps it accepts (mitcad#7242).
        let overlaps = configured.overlaps_for_links();
        let masses = self.masses_to_link(configured, &read.path, false)?;
        let moves = made.configured.moves.clone();
        let broken = made.configured.broken.clone();
        let reference = super::component_options::record_of(&source, &combination);
        let tree_options = TreeOptions {
            source: SourceId(0),
            config,
            parameters: made.parameters,
            values: made.values,
            error: broken.as_ref().map(|b| b.text.clone()),
            modeled_threads: options.modeled_threads,
        };
        let digest = design_digest(&read.text);
        let file = format!("{} {}", read.library, file_label(&read.path));
        let path = read.path.clone();
        let undo = format!("Insert {wanted}");
        let inserted = self.apply(|state| {
            source.id = source_id(state, &source);
            state.library_sources.keep(&source);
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
            // Its bodies' names in the design (mitcad#3623).
            state.give_new_link_names(added.uid);
            let mut frames = super::mounts::add_linked_mounts(state, made, &mounts)?;
            let mut tree = state.build_link_tree(made, &tree_read, &file)?;
            // Frames of the design's parts ride on them (mitcad#4955).
            super::mounts::frame_paths(state, made, &mut frames);
            tree.options = Some(TreeOptions {
                source: source.id,
                ..tree_options
            });
            let component = state.assembly.component_mut(made).expect("made");
            component.link = Some(ExternalLink {
                path,
                digest,
                feature: added.uid,
                envelope: None,
                frames: Vec::new(),
                looks: true,
                grain: true,
                given: Vec::new(),
                parts: None,
                unlinked: Vec::new(),
                tree: Some(tree),
                board: None,
                references: None,
                policy: true,
                overlaps,
                masses,
                failures,
                // By its designation.
                naming: None,
            });
            component.library = Some(reference);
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
                reused: false,
                others: Vec::new(),
            };
            Ok((undo, inserted))
        })?;
        // Threads that stay cosmetic (mitcad#6716).
        self.link_messages.extend(kept);
        self.say_failures(inserted.component);
        Ok(inserted)
    }

    /// Library parts linked with their components and options
    /// (mitcad#2948) to another version or row (`update_library_parts`):
    /// each keeps the library's component at the version as its source,
    /// configured in its values and the row, and is read again in place as
    /// Update Link reads a linked file (its joints keep their uids, a
    /// flexible occurrence its own values within the new limits); one
    /// undo step, a line per part and one for each part kept for this
    /// design or own value dropped. Other parts are refused here: change
    /// them apart.
    pub(super) fn update_library_tree_options(
        &mut self,
        changes: &[LibraryChange],
    ) -> Result<Vec<String>, ModelError> {
        let mut planned = Vec::with_capacity(changes.len());
        // The lines of what failed in the parts' designs (mitcad#7200).
        let mut failed = Vec::new();
        for change in changes {
            let component = change.component;
            let c = self
                .state
                .assembly
                .component(component)
                .ok_or_else(|| invalid(format!("component {component} does not exist")))?;
            let name = c.name.clone();
            let (Some(old), Some((link, tree, options))) =
                (c.library.clone(), tree_options_of(&self.state, component))
            else {
                return Err(invalid(format!(
                    "{name} is not linked with its components and options: change the parts \
                     linked with their components and options and the others apart"
                )));
            };
            let request = LibraryRequest {
                library: old.library.clone(),
                url: old.url.clone(),
                rev: change.rev.clone().unwrap_or_else(|| old.rev.clone()),
                component: old.component.clone(),
            };
            let read = self
                .library_source(&request)
                .map_err(|e| invalid(format!("{name}: {e}")))?;
            let source = LibrarySourceDef::from_library(SourceId(0), &read)
                .map_err(|e| invalid(format!("{name}: {e}")))?;
            let label = source.label();
            // Cut to length: its length an option at this version too
            // (mitcad#5168).
            let design = source
                .state()
                .map_err(|e| invalid(format!("{name}: {e}")))?;
            let config = change.config.clone().or_else(|| options.config.clone());
            // Its own values that go with the row it leaves (mitcad#6281).
            let mut texts = options.parameters.clone();
            if change.config.is_some() {
                release_texts(&source, &design, &mut texts, &BTreeSet::new(), true);
            }
            let made = configure_tree(
                &self.state.parameters,
                &design,
                &label,
                config.as_deref(),
                &texts,
            )
            .map_err(|e| invalid(format!("{name}: {e}")))?;
            if let Some(row) = &change.config {
                part_options::check_row(&label, &made.configured, row, &bound_names(&texts))
                    .map_err(|e| invalid(format!("{name}: {e}")))?;
            }
            if let Some(broken) = &made.configured.broken {
                return Err(invalid(format!("{name}: {}", broken.text)));
            }
            let mut line = format!("{name}:");
            if read.rev != old.rev {
                let mut new = old.clone();
                new.rev.clone_from(&read.rev);
                new.label.clone_from(&read.label);
                line.push_str(&format!(
                    " version {} -> {}",
                    old.version_text(),
                    new.version_text()
                ));
            }
            if let Some(row) = &change.config {
                line.push_str(&format!(
                    " size {} -> {row}",
                    old.config.as_deref().unwrap_or("-")
                ));
            }
            if line.ends_with(':') {
                line.push_str(" unchanged");
            }
            // Its threads modeled at the version too (mitcad#6716).
            let mut kept = Vec::new();
            let modeled = self
                .with_modeled_threads(
                    &made.configured.state,
                    options.modeled_threads,
                    &label,
                    &mut kept,
                )
                .map_err(|e| invalid(format!("{name}: {e}")))?;
            for text in kept {
                line.push_str(&format!(" ({text})"));
            }
            let state = modeled.as_ref().unwrap_or(&made.configured.state);
            let top = top_now(&tree, state);
            let origin = TreeOrigin::Library(
                self.link_resolver(),
                LibraryRequest {
                    rev: read.rev.clone(),
                    ..request
                },
            );
            let tree_read = self
                .design_tree(
                    state,
                    &link.path,
                    &origin.copy_source(),
                    None,
                    Some((component, &tree)),
                    top.as_ref(),
                )
                .map_err(|e| invalid(format!("{name}: {e}")))?;
            let failures = self.take_link_failures(None).unwrap_or_default();
            failed.extend(self.state.failure_lines(component, &failures));
            let update = TreeUpdate {
                component,
                digest: design_digest(&read.text),
                file: format!("{} {}", read.library, file_label(&link.path)),
                read: Some(tree_read),
                envelopes: Vec::new(),
                options: Some(OptionsRead {
                    source: Some(source),
                    options: TreeOptions {
                        source: options.source,
                        config: config.clone(),
                        parameters: made.parameters,
                        values: made.values,
                        error: None,
                        modeled_threads: options.modeled_threads,
                    },
                }),
                failures,
            };
            let old_per = self.per_occurrence_texts_of(component);
            // Its design policy at the version (mitcad#6600).
            let policy = self.policy_to_take(
                &made.configured.state,
                component,
                &link,
                read.rev != old.rev,
            )?;
            planned.push((
                component,
                update,
                config,
                made.configured.state,
                old_per,
                line,
                policy,
            ));
        }
        let label = match planned.as_slice() {
            [(uid, ..)] => format!("Update {}", self.state.assembly.name(*uid)),
            _ => "Update Library Components".to_owned(),
        };
        let mut lines = Vec::with_capacity(planned.len());
        let mut next = self.state_to_edit();
        {
            let state = &mut next;
            for (component, update, config, configured, old_per, line, policy) in planned {
                lines.push(line);
                state.update_link_tree(update, &mut lines)?;
                state.take_linked_policies(policy);
                // The source kept now, and the record of the version and
                // the row (its designation in them).
                let kept = state
                    .assembly
                    .component(component)
                    .and_then(|c| c.link.as_ref()?.tree.as_ref()?.options.as_ref())
                    .map(|o| o.source);
                if let Some(source) = kept {
                    super::component_options::refresh_library_record(
                        state,
                        component,
                        source,
                        config.as_deref(),
                        &configured,
                        &old_per,
                    );
                }
            }
        }
        // What uses the faces of the parts stays on them, as Update Link
        // keeps it (mitcad#7934).
        lines.extend(self.follow_updated_faces(&self.state, &mut next)?);
        lines.extend(failed);
        self.apply(|state| {
            *state = next;
            Ok((label, lines))
        })
    }

    /// The library parts linked with their components and options that were
    /// saved before their bodies took the grain directions their designs
    /// give them (mitcad#7659; part of `update_links`): each is read again
    /// in place, once, from the source the design keeps for it, into
    /// `trees`, with a line when it gives any. One whose values its rules
    /// refuse waits until they are allowed.
    pub(super) fn library_tree_grain_updates(
        &self,
        messages: &mut Vec<String>,
        trees: &mut Vec<TreeUpdate>,
    ) -> Result<(), ModelError> {
        for c in &self.state.assembly.components {
            let (Some(library), Some((link, tree, options))) =
                (&c.library, tree_options_of(&self.state, c.uid))
            else {
                continue;
            };
            let Some(source) = self
                .state
                .library_sources
                .get(options.source)
                .filter(|s| s.design.text().is_some_and(|t| wants_grain(&link, t)))
            else {
                continue;
            };
            let Some(configured) = self
                .state
                .component_options(c.uid)
                .filter(|options| options.error.is_none())
                .and_then(|options| options.configured)
            else {
                continue;
            };
            let origin = self.tree_origin(&self.state, c.uid);
            // Its threads as they are, said when they were read.
            let read = self
                .with_modeled_threads(
                    &configured.state,
                    options.modeled_threads,
                    &source.label(),
                    &mut Vec::new(),
                )
                .and_then(|modeled| {
                    let state = modeled.as_ref().unwrap_or(&configured.state);
                    let top = top_now(&tree, state);
                    self.design_tree(
                        state,
                        &link.path,
                        &origin.copy_source(),
                        link.parts.as_deref(),
                        Some((c.uid, &tree)),
                        top.as_ref(),
                    )
                });
            match read {
                Ok(read) => {
                    if read.gives_grain() {
                        let from = format!("{} {}", library.library, library.version_text());
                        messages.push(grain_line(&c.name, &from));
                    }
                    trees.push(TreeUpdate {
                        component: c.uid,
                        digest: link.digest.clone(),
                        file: tree_file(&self.state, c.uid, &link.path),
                        read: Some(read),
                        envelopes: Vec::new(),
                        options: None,
                        failures: link.failures.clone(),
                    });
                }
                Err(ModelError::Cancelled) => return Err(ModelError::Cancelled),
                Err(e) => messages.push(format!(
                    "{}: {e}; it keeps the bodies saved with the design",
                    c.name
                )),
            }
        }
        Ok(())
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
        if change.is_empty() {
            return Err(invalid("set_component_parameters: nothing to change"));
        }
        // Chosen parts (mitcad#3958) are read again in the new options,
        // each keeping its place in the link.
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
                (source, true, digest_now(&link.digest, &text))
            }
        };
        let label = source.label();
        // A library part cut to length with its length an option
        // (mitcad#5168); a file's source is its design.
        let design = source
            .state()
            .map_err(|e| invalid(format!("{label}: {e}")))?;
        let mut texts = old
            .as_ref()
            .map(|o| o.parameters.clone())
            .unwrap_or_default();
        // Its own values that go with the row it leaves (mitcad#6281).
        let given: BTreeSet<String> = change.parameters.keys().cloned().collect();
        release_texts(
            &source,
            &design,
            &mut texts,
            &given,
            change.config.is_some(),
        );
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
        // Values that no row of the table has together are refused
        // (mitcad#6281).
        check_change(&source, &made.configured, change, &bound_names(&texts))?;
        let moves = made.configured.moves.clone();
        let broken = made.configured.broken.clone();
        // A variant's name follows its values (mitcad#2691): the source's
        // name and its per-occurrence values; a library part's its
        // designation and those values (with its record, below).
        let old_per = self.per_occurrence_texts_of(component);
        // A name given in this design stays (mitcad#7917).
        let renamed = if is_library_tree_with_options(&self.state, component)
            || self.state.has_own_name(component)
        {
            None
        } else {
            let base = self
                .state
                .source_name_base(component)
                .unwrap_or(&source.name);
            renamed_after_values(
                &name,
                (base, &old_per),
                (base, &per_occurrence_texts(&made.configured.state)),
            )
        };
        let options = TreeOptions {
            source: old.as_ref().map_or(SourceId(0), |o| o.source),
            config,
            parameters: made.parameters,
            values: made.values,
            error: broken.as_ref().map(|b| b.text.clone()),
            modeled_threads: change
                .modeled_threads
                .unwrap_or_else(|| old.as_ref().is_some_and(|options| options.modeled_threads)),
        };
        if change.modeled_threads == Some(true) {
            super::check_modeled_threads(&made.configured.state, &label)?;
        }
        // The lines Update Link would give for the same change (a flexible
        // placement's own value of a joint the options leave out dropped):
        // the command's, once the step is taken (mitcad#4253).
        let mut messages = Vec::new();
        // Read in the options, but for a value the rules do not allow.
        let (read, envelopes, failures) = if broken.is_none() {
            let modeled = self.with_modeled_threads(
                &made.configured.state,
                options.modeled_threads,
                &label,
                &mut messages,
            )?;
            let state = modeled.as_ref().unwrap_or(&made.configured.state);
            let top = top_now(&tree, state);
            let origin = self.tree_origin(&self.state, component);
            let read = self.design_tree(
                state,
                &link.path,
                &origin.copy_source(),
                link.parts.as_deref(),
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
            // What failed in them (mitcad#7200, mitcad#7658).
            let failures = self
                .take_link_failures(link.parts.as_deref())
                .unwrap_or_default();
            messages.extend(self.state.failure_lines(component, &failures));
            (Some(read), envelopes, failures)
        } else {
            (None, Vec::new(), Vec::new())
        };
        // A library part's record follows its row and designation
        // (mitcad#2948), as a derived part's does.
        let record = broken
            .is_none()
            .then(|| (options.source, options.config.clone()));
        let configured = made.configured.state;
        // The design policy of a file read now that changed (mitcad#6600).
        let policy = self.policy_to_take(&design, component, &link, digest != link.digest)?;
        let update = TreeUpdate {
            component,
            digest,
            file: tree_file(&self.state, component, &link.path),
            read,
            envelopes,
            options: Some(OptionsRead {
                source: fresh.then_some(source),
                options,
            }),
            failures,
        };
        let undo = format!("Change Options of {name}");
        let mut next = self.state_to_edit();
        let changed = {
            let state = &mut next;
            state.update_link_tree(update, &mut messages)?;
            if let Some(wanted) = &renamed {
                state.name_by_model(component, wanted);
            }
            // With the policy the design's Component name, which the new
            // values' name then goes by (mitcad#7917).
            state.take_linked_policies(policy);
            if let Some((source, row)) = &record {
                super::component_options::refresh_library_record(
                    state,
                    component,
                    *source,
                    row.as_deref(),
                    &configured,
                    &old_per,
                );
            }
            let part = state
                .assembly
                .component(component)
                .and_then(|c| c.link.as_ref())
                .map_or(link.feature, |l| l.feature);
            OptionsChanged {
                component,
                part,
                moves,
                broken,
                occurrence: None,
                reused: false,
                removed: None,
            }
        };
        // What uses the faces of its bodies stays on them, as Update Link
        // keeps it (mitcad#7934).
        messages.extend(self.follow_updated_faces(&self.state, &mut next)?);
        self.apply(|state| {
            *state = next;
            Ok((undo, ()))
        })?;
        self.link_messages.extend(messages);
        Ok(changed)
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
                modeled_threads: options.modeled_threads,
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
        let kept = self.state.library_sources.get(options.source);
        let label = kept.map_or_else(String::new, LibrarySourceDef::label);
        // A library part cut to length with its length an option, as its
        // kept source reads it (mitcad#5168).
        let lengthened =
            kept.and_then(|s| part_options::with_cut_length_option(&design, s.build.as_ref()));
        match configure_tree(
            &self.state.parameters,
            lengthened.as_ref().unwrap_or(&design),
            &label,
            options.config.as_deref(),
            &options.parameters,
        ) {
            Ok(made) if made.configured.broken.is_none() => made.configured.state,
            _ => design,
        }
    }

    /// The designs linked with their components and options whose values
    /// change in `next` (an edit of this design's parameters, or of a table
    /// that a value looks up in itself, mitcad#6696; after an edit of
    /// tables alone, only those that read one of them are looked at): each
    /// read again in its options and updated in place, in the edit's undo
    /// step; one whose values the source's rules do not allow, or that cannot be
    /// read in them, keeps what it was with the options' `error`
    /// (decision 11: the change itself goes through). Whether anything
    /// changed; the lines reading them again wrote, as Update Link gives
    /// them, go to `messages` (mitcad#4253).
    pub(super) fn follow_tree_options(
        &self,
        next: &mut DocState,
        messages: &mut Vec<String>,
    ) -> Result<bool, ModelError> {
        // None: the parameters changed, and any value may have.
        let changed_tables = (next.parameters == self.state.parameters)
            .then(|| next.tables.changed_since(&self.state.tables));
        let linked: Vec<ComponentUid> = next
            .assembly
            .components
            .iter()
            .filter_map(|c| Some((c.uid, c.link.as_ref()?.tree.as_ref()?.options.as_ref()?)))
            .filter(|(_, options)| {
                changed_tables.as_ref().is_none_or(|tables| {
                    options
                        .parameters
                        .values()
                        .any(|text| reads_table(text, tables))
                })
            })
            .map(|(uid, _)| uid)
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
            // With the length option of a part cut to length (mitcad#5168).
            let Ok(design) = source.state() else {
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
                modeled_threads: options.modeled_threads,
            };
            let mut kept = Vec::new();
            let modeled = self.with_modeled_threads(
                &made.configured.state,
                options.modeled_threads,
                &label,
                &mut kept,
            )?;
            let state = modeled.as_ref().unwrap_or(&made.configured.state);
            let top = top_now(&tree, state);
            let origin = self.tree_origin(next, component);
            let read = self
                .design_tree_in(
                    &next.assembly,
                    state,
                    &link.path,
                    &origin.copy_source(),
                    // Its chosen parts (mitcad#3958).
                    link.parts.as_deref(),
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
            // What failed in them (mitcad#7200, mitcad#7658).
            let failures = self
                .take_link_failures(link.parts.as_deref())
                .unwrap_or_default();
            let failed_lines = next.failure_lines(component, &failures);
            let mut trial = next.clone();
            let file = tree_file(next, component, &link.path);
            let old_per = self.per_occurrence_texts_of(component);
            let outcome = read.and_then(|(read, envelopes)| {
                let update = TreeUpdate {
                    component,
                    digest: link.digest.clone(),
                    file,
                    read: Some(read),
                    envelopes,
                    options: Some(OptionsRead {
                        source: None,
                        options: now,
                    }),
                    failures,
                };
                let mut lines = Vec::new();
                trial.update_link_tree(update, &mut lines)?;
                // A library part's record follows its designation
                // (mitcad#2948).
                super::component_options::refresh_library_record(
                    &mut trial,
                    component,
                    options.source,
                    options.config.as_deref(),
                    state,
                    &old_per,
                );
                // What uses the faces of its bodies stays on them
                // (mitcad#7934).
                lines.extend(self.follow_updated_faces(next, &mut trial)?);
                Ok(lines)
            });
            match outcome {
                Ok(lines) => {
                    *next = trial;
                    changed = true;
                    // Only a refresh that was taken: one that failed
                    // keeps the tree as it was.
                    messages.extend(kept);
                    messages.extend(lines);
                    messages.extend(failed_lines);
                }
                Err(ModelError::Cancelled) => return Err(ModelError::Cancelled),
                Err(e) => changed |= failed(next, e.to_string(), made.values),
            }
        }
        Ok(changed)
    }
}

impl DocState {
    /// The options of a design linked with its components and options as
    /// the queries show them (`component_options`): `part` is its base
    /// feature; None for another component.
    pub(super) fn tree_component_options(
        &self,
        component: ComponentUid,
    ) -> Option<ComponentOptions> {
        let (link, _, options) = tree_options_of(self, component)?;
        let source = self.library_sources.get(options.source)?;
        let label = source.label();
        let bound: BTreeSet<String> = options
            .parameters
            .iter()
            .filter(|(_, text)| is_bound(text))
            .map(|(name, _)| name.clone())
            .collect();
        // With the length option of a part cut to length (mitcad#5168).
        let made = source
            .state()
            .map_err(|e| invalid(format!("{label}: {e}")))
            .and_then(|design| {
                configure_tree(
                    &self.parameters,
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
                    &naming(source, false, recorded_standard(self, component)),
                    &BTreeMap::new(),
                )
            })
            .unwrap_or_default();
        let threads = configured
            .as_ref()
            .map(|c| self.component_threads(component, &c.state))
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
            threads,
            modeled_threads: options.modeled_threads,
        })
    }
}

impl<K: Kernel> Document<K> {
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
        let standard = recorded_standard(&self.state, component);
        let answer = self.tree_configure_answer(&options, overrides, config, standard);
        Some(answer.map(|mut answer| {
            self.show_modeled_threads(&mut answer, component, options.modeled_threads);
            answer
        }))
    }

    fn tree_configure_answer(
        &self,
        options: &TreeOptions,
        overrides: &BTreeMap<String, ValueInput>,
        config: Option<&str>,
        standard: &str,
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
        // With the length option of a part cut to length (mitcad#5168).
        let design = source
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
        // Its own values that go with the row it would leave (mitcad#6281).
        let given: BTreeSet<String> = overrides.keys().cloned().collect();
        release_texts(source, &design, &mut texts, &given, config.is_some());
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
            Some(&naming(source, false, standard)),
        )
        .map_err(invalid)?;
        rows_json(&mut answer, &design, row);
        answer["parameters"] = json!(options.parameters);
        answer["error"] = options.error.clone().map_or(Value::Null, Value::from);
        Ok(answer)
    }
}
