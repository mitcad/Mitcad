// SPDX-License-Identifier: MIT
//! Inserted components with options (mitcad#801; `reference/parameters.md`, "Options
//! of inserted components"; the rules' side is `crate::part_options`).
//!
//! A library part or a linked design inserted with `parameters` is made
//! by a derived part of a source the design keeps (`library_sources`, as
//! BUILD keeps its parts' sources), so its values, expressions of the
//! design's parameters, are evaluated at recompute: a change of a
//! parameter it uses recomputes that part only. Here: inserting such a
//! component, changing its options afterwards (a BUILD part's too), what
//! the queries say of them, and their updates (another version or row of
//! a library part, a linked file that changed). Their bodies take the
//! materials and appearances their source gives them (mitcad#1923,
//! `linked_looks.rs`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::component_reuse::{
    ProductKey, per_occurrence_names, per_occurrence_texts, renamed_after_values,
};
use super::components::{
    check_transform, file_label, followed_link, named_file, recorded_link_path, resolve_path,
};
use super::design_digest::{design_digest, digest_now};
use super::link_rebuilds::{LinkBelow, LinkWalk};
use super::link_tree_options::option_text;
use super::link_updates::UnreadLinkFile;
use super::linked_component_names::DesignName;
use super::linked_looks::{
    LookOrigin, PartLooks, PartSources, Recorded, may_paint_faces, part_sources, places_grain,
    taken_line, wants_grain,
};
use super::linked_masses::wants_masses;
use super::linked_policy::{LinkedPolicies, whole_design_policy};
use super::mounts::{Inserted, MountFrame, listed_mounts};
use super::{DocState, Document, InsertOptions, LibraryChange, LibraryPart, ModelError, invalid};
use crate::assembly::ExternalLink;
use crate::build::{LibrarySourceDef, SourceDesign, SourceId};
use crate::expr::{Expr, ParamKind, Unit};
use crate::features::derived_part::{CutBack, DerivedPartDef, Ends};
use crate::features::geom_ref::{GeomRef, valid_mount_name};
use crate::features::joint::{JointOriginDef, MOUNT_PREFIX, MountSpec};
use crate::features::{FeatureDef, Operation, ValueInput};
use crate::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::library::{DesignPart, LibraryRef, LibraryRequest, LibrarySource, PartRef, part_name};
use crate::modeled_threads::DesignThreads;
use crate::parameters::{ParamId, Parameters};
use crate::part_options::{
    self, BrokenRule, Combination, ConfiguredSource, Naming, OptionMove, PartValue,
};
use crate::policy::Policy;
use crate::recompute::Recomputed;
use mitcad_model_base::internal::values::split_named;

/// A change of an inserted component's options (`set_component_parameters`).
#[derive(Debug, Clone, PartialEq)]
pub struct OptionsChange {
    pub component: ComponentUid,
    /// New values by option: an expression of the design's parameters or a
    /// number; None removes the component's own value (the row's holds).
    pub parameters: BTreeMap<String, Option<ValueInput>>,
    /// Another configuration row to start from (not for a BUILD part, whose
    /// row is `build_edit`'s).
    pub config: Option<String>,
    /// One occurrence of the component only (mitcad#2691,
    /// `component_reuse.rs`): it moves to a component of the source in the
    /// new values (one the design has, else a new one), and a component
    /// left without occurrences goes. None: every occurrence.
    pub occurrence: Option<OccurrenceUid>,
    /// Its threads modeled, or thread data only (mitcad#6716); None: as
    /// they are.
    pub modeled_threads: Option<bool>,
}

impl OptionsChange {
    /// Whether it changes nothing.
    pub(super) fn is_empty(&self) -> bool {
        self.parameters.is_empty() && self.config.is_none() && self.modeled_threads.is_none()
    }
}

/// What a change of options did.
#[derive(Debug, Clone, PartialEq)]
pub struct OptionsChanged {
    pub component: ComponentUid,
    /// The derived part that makes it.
    pub part: FeatureUid,
    /// The constants the source's rules moved (and that the part now keeps).
    pub moves: Vec<OptionMove>,
    /// The rule a bound value breaks: the part fails with it.
    pub broken: Option<BrokenRule>,
    /// The one occurrence changed (`OptionsChange::occurrence`).
    pub occurrence: Option<OccurrenceUid>,
    /// `component` is one the design had in those values already.
    pub reused: bool,
    /// The component the occurrence left, gone with its last occurrence.
    pub removed: Option<ComponentUid>,
}

/// An inserted component's options as the queries show them.
#[derive(Debug, Clone)]
pub struct ComponentOptions {
    pub component: ComponentUid,
    /// The derived part that makes it, and its source.
    pub part: FeatureUid,
    pub source: SourceId,
    /// The row it starts from (the source's default row when None).
    pub config: Option<String>,
    /// Its values as written, by option: the part's own expression, or the
    /// name of the design's parameter it uses.
    pub parameters: BTreeMap<String, String>,
    /// The options bound to the design's parameters.
    pub bound: BTreeSet<String>,
    /// The source's design in its combination (None when it cannot be
    /// made: then `error` says why).
    pub configured: Option<ConfiguredSource>,
    pub combination: Combination,
    pub error: Option<String>,
    /// The threads of its source's design in its options (mitcad#6716; none
    /// known while the source cannot be configured), and whether the
    /// component has them modeled.
    pub threads: DesignThreads,
    pub modeled_threads: bool,
}

impl DocState {
    /// The derived part that makes a component with options: a BUILD
    /// part's, or the part of a component inserted with `parameters`.
    pub(crate) fn options_part(&self, component: ComponentUid) -> Option<FeatureUid> {
        let c = self.assembly.component(component)?;
        let uid = match (&c.build, &c.link) {
            (Some(record), _) => record.part?,
            (None, Some(link)) => link.feature,
            (None, None) => return None,
        };
        matches!(self.entry(uid)?.def, FeatureDef::DerivedPart(_)).then_some(uid)
    }
}

/// How a source names its parts: a library's pattern and standard; a BUILD
/// part's default is the name and the row, as BUILD names them.
/// `chosen` is the standard the part is named by when its row has it
/// (mitcad#949: the Standard filter's, else the one its record has).
pub(super) fn naming<'a>(source: &'a LibrarySourceDef, build: bool, chosen: &'a str) -> Naming<'a> {
    Naming {
        pattern: &source.library.designation,
        standard: &source.standard,
        name: &source.name,
        fallback: if build || source.standard.trim().is_empty() {
            "{name} {config}"
        } else {
            "{standard} {config}"
        },
        // Its rows' standards (mitcad#6281): `{standard}` is the row's own.
        rows: Some(&source.rows),
        chosen,
    }
}

/// The standard a component's library record names it by (mitcad#949);
/// empty for none.
pub(super) fn recorded_standard(state: &DocState, component: ComponentUid) -> &str {
    state
        .assembly
        .component(component)
        .and_then(|c| c.library.as_ref())
        .map_or("", |library| library.standard.as_str())
}

/// A library part's record for its combination: the source's library, the
/// row, the designation, the row's part number and page when it has its
/// own, and its suppliers' articles (mitcad#6298; none when the
/// combination is no row).
pub(super) fn record_of(source: &LibrarySourceDef, combination: &Combination) -> LibraryRef {
    let mut reference = source.library.clone();
    reference.config = combination.row.clone();
    reference.designation = combination.designation.clone();
    reference.standard = combination.standard.clone();
    reference.supplier_parts = source.row_supplier_parts(combination.row.as_deref());
    if let Some(number) = &combination.part_number {
        reference.part_number = number.clone();
    }
    if let Some(url) = &combination.supplier_url {
        reference.supplier_url = url.clone();
    }
    reference
}

/// A derived part in command form: its values by their parameters' names.
fn part_input(state: &DocState, def: &DerivedPartDef) -> DerivedPartDef<ValueInput> {
    def.map_params(&mut |_, id: &ParamId| Ok::<_, ()>(ValueInput::Name(state.parameters.name(*id))))
        .expect("names never fail")
}

/// A derived part's definition.
pub(super) fn part_def(state: &DocState, part: FeatureUid) -> Result<DerivedPartDef, ModelError> {
    match state.entry(part).map(|e| &e.def) {
        Some(FeatureDef::DerivedPart(def)) => Ok(def.clone()),
        Some(_) => Err(invalid(format!("{part} is not a derived part"))),
        None => Err(ModelError::NoSuchFeature(part)),
    }
}

impl DocState {
    /// Whether the design binds a body's appearance or material, or a
    /// face's appearance, to an expression of its parameters (mitcad#800):
    /// then a source's changed options alone can give a part's bodies
    /// other looks (mitcad#6003: a library screw's Finish).
    pub fn binds_looks(&self) -> bool {
        self.body_attributes.values().any(|a| {
            a.appearance_expr.is_some()
                || a.material_expr.is_some()
                || !a.face_appearance_exprs.is_empty()
        })
    }
}

/// Runs the source's rules on a part's values as the design gives them
/// now: the constants the cascade moves are written into the part (so that
/// it keeps them), a bound value that breaks a rule is left for the part to
/// fail with. Returns the source in its combination.
fn settle_options(state: &mut DocState, part: FeatureUid) -> Result<ConfiguredSource, ModelError> {
    let def = part_def(state, part)?;
    let source = state
        .library_sources
        .get(def.source)
        .cloned()
        .ok_or_else(|| {
            invalid(format!(
                "library source {} is not in the design",
                def.source
            ))
        })?;
    let (values, pinned) = part_options::part_values(&def, &state.parameters, part);
    let configured = part_options::configure(&source, def.config.as_deref(), &values, &pinned)
        .map_err(|e| invalid(format!("{}: {e}", source.label())))?;
    if !configured.moves.is_empty() {
        let mut input = part_input(state, &def);
        for moved in &configured.moves {
            input.parameters.insert(
                moved.option.clone(),
                ValueInput::Name(moved.to_expression.clone()),
            );
        }
        state.edit_feature(part, &FeatureDef::DerivedPart(input))?;
    }
    Ok(configured)
}

/// A derived part's source `source` in the part's row (`config`, else
/// its own) with the values the design gives the part now, as the part
/// evaluates it (mitcad#1923: what it gives the part's bodies). In another
/// row the part's own constants that go with the row are the row's
/// (mitcad#6281); a row a bound option does not allow is refused.
pub(super) fn configured_part(
    state: &DocState,
    part: FeatureUid,
    source: &LibrarySourceDef,
    config: Option<&str>,
) -> Result<DocState, ModelError> {
    let def = part_def(state, part)?;
    let (mut values, pinned) = part_options::part_values(&def, &state.parameters, part);
    if config.is_some() {
        let gone = released_values(state, &def, part, source, &BTreeSet::new(), true);
        values.retain(|(name, _)| !gone.contains(name));
    }
    let label = source.label();
    let configured =
        part_options::configure(source, config.or(def.config.as_deref()), &values, &pinned)
            .map_err(|e| invalid(format!("{label}: {e}")))?;
    if let Some(row) = config {
        part_options::check_row(&label, &configured, row, &pinned).map_err(invalid)?;
    }
    Ok(configured.state)
}

/// The constants of the derived part `def` (the part `part`) that go when
/// its options change (mitcad#6281, `part_options::released`): the values
/// `given` or another `row` of its source `source` set them.
fn released_values(
    state: &DocState,
    def: &DerivedPartDef,
    part: FeatureUid,
    source: &LibrarySourceDef,
    given: &BTreeSet<String>,
    row: bool,
) -> BTreeSet<String> {
    let Ok(design) = source.state() else {
        return BTreeSet::new();
    };
    let own = def
        .parameters
        .iter()
        .filter(|(_, id)| !part_options::is_bound(&state.parameters, **id, part))
        .map(|(name, _)| name.as_str());
    let length = source.length_parameter().map(str::to_owned);
    part_options::released(&design.configurations, own, given, row, length.as_deref())
}

/// Whether the values and the row a change gives a component go together
/// (mitcad#6281): `configured` is its source `source` with the change
/// made, `bound` its options bound to the design's parameters.
pub(super) fn check_change(
    source: &LibrarySourceDef,
    configured: &ConfiguredSource,
    change: &OptionsChange,
    bound: &BTreeSet<String>,
) -> Result<(), ModelError> {
    let label = source.label();
    let given: BTreeSet<String> = change
        .parameters
        .iter()
        .filter(|(_, value)| value.is_some())
        .map(|(option, _)| option.clone())
        .collect();
    let length = source.length_parameter().map(str::to_owned);
    part_options::check_given(&label, configured, &given, length.as_deref()).map_err(invalid)?;
    if let Some(row) = &change.config {
        let kept: BTreeSet<String> = bound
            .iter()
            .filter(|option| !change.parameters.contains_key(*option))
            .cloned()
            .collect();
        part_options::check_row(&label, configured, row, &kept).map_err(invalid)?;
    }
    Ok(())
}

/// Where a library source's images are read from: its library at the
/// version it was read at (mitcad#1923).
pub(super) fn library_origin(source: &LibrarySourceDef) -> LookOrigin {
    LookOrigin::Library(LibraryRequest {
        library: source.library.library.clone(),
        url: source.library.url.clone(),
        rev: source.library.rev.clone(),
        component: source.library.component.clone(),
    })
}

/// A component linked with options read again (part of `update_links` and
/// `update_link`): its derived part, the file read again as a source (None:
/// the source the design keeps, read for its materials only, mitcad#1923),
/// the file's digest, and what the source gives the part's bodies (None
/// when that could not be taken: they keep what they have).
pub(super) struct OptionsUpdate {
    pub component: ComponentUid,
    pub part: FeatureUid,
    pub source: Option<LibrarySourceDef>,
    pub digest: String,
    pub looks: Option<PartLooks>,
    /// Its sketches and construction geometry read again in the new
    /// source (mitcad#4271); None: they stay as they are.
    pub references: Option<super::link_references::ReferenceUpdate>,
}

impl OptionsUpdate {
    /// Whether it gives any body a grain direction (mitcad#7659).
    pub(super) fn gives_grain(&self) -> bool {
        super::linked_looks::gives_grain(given_looks(&self.looks))
    }
}

/// A part's record and name after its options, row or version changed:
/// a library part's record takes the combination's row and designation.
/// A name the model gave follows the values (mitcad#2030, mitcad#2691):
/// one that was its old designation (or that with a free name's ` (k)`)
/// takes the new one, and a variant's (`Cable box 60 (Shelf A)`, its
/// designation, or a linked design's source name, followed by its
/// per-occurrence values `old_per`) the new designation and values; a name
/// the user typed stays.
fn refresh_record(
    state: &mut DocState,
    component: ComponentUid,
    configured: &DocState,
    old_per: &[String],
) {
    let Some(part) = state.options_part(component) else {
        return;
    };
    let Ok(def) = part_def(state, part) else {
        return;
    };
    refresh_record_of(
        state,
        component,
        def.source,
        def.config.as_deref(),
        configured,
        old_per,
    );
}

/// [`refresh_record`] of a library part linked with its components and
/// options (mitcad#2948), whose source is `source` in the row `config`
/// (else the source's default), `configured` its design in its options and
/// `old_per` its per-occurrence values before; another component stays as
/// it is.
pub(super) fn refresh_library_record(
    state: &mut DocState,
    component: ComponentUid,
    source: SourceId,
    config: Option<&str>,
    configured: &DocState,
    old_per: &[String],
) {
    if state
        .assembly
        .component(component)
        .is_some_and(|c| c.library.is_some())
    {
        refresh_record_of(state, component, source, config, configured, old_per);
    }
}

/// [`refresh_record`] of a part whose source is `source` in the row
/// `config`: a derived part's, or a library part linked with its
/// components and options.
fn refresh_record_of(
    state: &mut DocState,
    component: ComponentUid,
    source: SourceId,
    config: Option<&str>,
    configured: &DocState,
    old_per: &[String],
) {
    if let Some(change) = record_change(state, component, source, config, configured, old_per) {
        change.apply(state, component);
    }
}

/// What changed options make of a component's name and library record.
struct RecordChange {
    /// The name it takes, before it is made free; None: it keeps its own.
    name: Option<String>,
    /// A library part's record.
    library: Option<LibraryRef>,
}

impl RecordChange {
    /// Gives `component` the name, made free, and the record.
    fn apply(self, state: &mut DocState, component: ComponentUid) {
        if let Some(name) = self.name {
            state.name_by_model(component, &name);
        }
        if let Some(library) = self.library
            && let Some(c) = state.assembly.component_mut(component)
        {
            c.library = Some(library);
        }
    }
}

/// The change [`refresh_record_of`] makes; None for a BUILD part and a
/// component or source that is not there.
fn record_change(
    state: &DocState,
    component: ComponentUid,
    source: SourceId,
    config: Option<&str>,
    configured: &DocState,
    old_per: &[String],
) -> Option<RecordChange> {
    let c = state.assembly.component(component)?;
    if c.build.is_some() {
        return None;
    }
    let source = state.library_sources.get(source)?;
    let (old_base, new_base, reference) = match &c.library {
        Some(old) => {
            let combination = part_options::combination(
                configured,
                config,
                &naming(source, false, &old.standard),
                &BTreeMap::new(),
            );
            // A part of a library design of several parts stays that part
            // (mitcad#2909), named after it.
            let reference =
                super::design_parts::with_part(record_of(source, &combination), old.part.as_ref());
            (
                old.designation.clone(),
                reference.designation.clone(),
                Some(reference),
            )
        }
        // A design file's: what its component is named by (mitcad#7917).
        None => {
            let base = state.source_name_base(component).unwrap_or(&source.name);
            (base.to_owned(), base.to_owned(), None)
        }
    };
    let new_per = per_occurrence_texts(configured);
    // A name given in this design stays.
    let name = if state.has_own_name(component) {
        None
    } else {
        renamed_after_values(&c.name, (&old_base, old_per), (&new_base, &new_per))
    };
    Some(RecordChange {
        name,
        library: reference,
    })
}

impl DocState {
    /// The free name the library part `component` takes for the name
    /// `kept` of the part it replaces with other options (mitcad#7601), by
    /// the rule of [`refresh_record`]: the name its designation gives when
    /// `kept` was made from the designation `was`; None when `kept` stays
    /// (a name the user typed, or the same designation). The name its
    /// insert gave `component` is given up for it.
    pub(super) fn name_after_designation(
        &mut self,
        component: ComponentUid,
        kept: &str,
        was: &str,
    ) -> Option<String> {
        let c = self.assembly.component_mut(component)?;
        let now = c.library.as_ref()?.designation.as_str();
        let wanted = renamed_after_values(kept, (was, &[]), (now, &[]))?;
        c.name.clear();
        Some(self.free_component_name(&wanted))
    }
}

/// A linked design as a source the design keeps: written as one file, so
/// that its text holds everything (as a library's source is), named by
/// its path.
pub(super) fn file_source(
    path: &str,
    state: &DocState,
    stem: &str,
) -> Result<LibrarySourceDef, ModelError> {
    if crate::file::has_references(state) {
        return Err(invalid(format!(
            "{path}: B-rep data it refers to is missing"
        )));
    }
    Ok(LibrarySourceDef {
        id: SourceId(0),
        library: LibraryRef {
            path: path.to_owned(),
            component: stem.to_owned(),
            ..LibraryRef::default()
        },
        name: stem.to_owned(),
        standard: String::new(),
        design: SourceDesign::new(crate::file::single_file(state)),
        build: None,
        supplier: String::new(),
        part_number: String::new(),
        supplier_url: String::new(),
        rows: BTreeMap::new(),
        section: None,
        piping: None,
    })
}

/// The source of the same design the design keeps already, else the next
/// free id.
pub(super) fn source_id(state: &DocState, source: &LibrarySourceDef) -> SourceId {
    state
        .library_sources
        .iter()
        .find(|s| {
            s.library == source.library
                && s.design.sha256 == source.design.sha256
                && s.section == source.section
        })
        .map_or_else(|| state.library_sources.next_id(), |s| s.id)
}

/// Adds a part's mount frames to its component: a joint origin on each
/// frame of its derived part (`F7:mount(name)`), so that the frames follow
/// its options.
fn add_part_mounts(
    state: &mut DocState,
    component: ComponentUid,
    part: FeatureUid,
    specs: &[MountSpec],
) -> Result<Vec<MountFrame>, ModelError> {
    let mut taken: BTreeSet<String> = state.features.iter().map(|f| f.name.clone()).collect();
    let mut frames = Vec::with_capacity(specs.len());
    for spec in specs {
        let name =
            crate::exchange::unique_name(&format!("{MOUNT_PREFIX}{}", spec.name), &mut taken);
        let def = FeatureDef::JointOrigin(JointOriginDef::<ValueInput> {
            geometry: GeomRef::Mount {
                feature: part,
                name: spec.name.clone(),
            },
            frame_override: None,
            offset: None,
            angle: None,
            flip: false,
            mount: Some(spec.clone()),
        });
        let added = state.add_feature_in(&def, Some(&name), component)?;
        frames.push(MountFrame {
            spec: spec.clone(),
            path: Vec::new(),
            feature: added.uid,
        });
    }
    Ok(frames)
}

/// A part's mount frames after its options changed (mitcad#2691): each
/// joint origin on a frame of the derived part `part` takes the frame's
/// values (a grid's cells and pitch) as its source evaluates them in the
/// new values, and a frame the source has now and the component not yet
/// is added. Where a frame is follows the part at recompute; a frame the
/// source no longer has stays (joints may use it) and fails with the
/// part's reason.
fn refresh_part_mounts(
    state: &mut DocState,
    component: ComponentUid,
    part: FeatureUid,
    configured: &DocState,
) -> Result<(), ModelError> {
    let specs: Vec<MountSpec> = listed_mounts(configured)
        .into_iter()
        .map(|(_, spec)| spec)
        .filter(|spec| valid_mount_name(&spec.name))
        .collect();
    let mut have: BTreeMap<String, FeatureUid> = BTreeMap::new();
    for entry in state.features.iter().filter(|e| e.component == component) {
        if let FeatureDef::JointOrigin(def) = &entry.def
            && let GeomRef::Mount { feature, name } = &def.geometry
            && *feature == part
        {
            have.entry(name.clone()).or_insert(entry.uid);
        }
    }
    let mut added = Vec::new();
    for spec in specs {
        match have.get(&spec.name) {
            Some(uid) => {
                let position = state.require(*uid)?;
                let mut entry = (*state.features[position]).clone();
                if let FeatureDef::JointOrigin(def) = &mut entry.def {
                    let numbers = spec.numbers();
                    if def.mount.as_ref() == Some(&numbers) {
                        continue;
                    }
                    def.mount = Some(numbers);
                }
                state.features[position] = std::sync::Arc::new(entry);
            }
            None => added.push(spec),
        }
    }
    if !added.is_empty() {
        add_part_mounts(state, component, part, &added)?;
    }
    Ok(())
}

/// What an insert with options reads first: the source, the row it starts
/// from, whether it is a library's, the root policy of a linked design,
/// the link's path and digest, and the undo label's name.
struct OptionsInsert {
    source: LibrarySourceDef,
    config: Option<String>,
    /// The standard a library part is named by when its row has several
    /// (mitcad#949); empty: the row's first.
    standard: String,
    library: bool,
    /// What a design file calls its component (mitcad#7917); None for a
    /// library's, named by its designation.
    named: Option<DesignName>,
    /// The design's policy, which its component takes (mitcad#220).
    policy: Policy,
    path: String,
    digest: String,
    label: Option<String>,
    /// Where the source's images are read from (mitcad#1923).
    origin: LookOrigin,
    /// The parts of a library design of several parts to make, each a
    /// component (mitcad#2909), and all the parts the design has (whose
    /// `mounts` say which frames are whose); both empty: the whole design
    /// in one component.
    parts: Vec<DesignPart>,
    all_parts: Vec<DesignPart>,
}

/// One component an insert with options makes: the whole design, or one
/// part of a library design of several parts (mitcad#2909) with its
/// bodies, its mount frames and what its source gives its bodies.
struct OptionsUnit {
    part: Option<DesignPart>,
    name: String,
    specs: Vec<MountSpec>,
    looks: Option<PartLooks>,
}

impl<K: Kernel> Document<K> {
    /// Inserts a library's component with options (`insert_component` with
    /// `library` and `parameters`).
    pub(super) fn insert_library_with_options(
        &mut self,
        part: &LibraryPart,
        options: &InsertOptions,
        parameters: &BTreeMap<String, ValueInput>,
        reuse: bool,
    ) -> Result<Inserted, ModelError> {
        let request = LibraryRequest {
            library: part.library.clone(),
            url: part.url.clone(),
            rev: part.rev.clone(),
            component: part.component.clone(),
        };
        let read = self.library_source(&request).map_err(invalid)?;
        self.insert_library_read(part, options, parameters, &read, reuse)
    }

    /// [`Document::insert_library_with_options`] of a component read
    /// already; a design of several parts makes a component of each part
    /// (mitcad#2909), or of the one `part.part` names. `reuse` as there.
    pub(super) fn insert_library_read(
        &mut self,
        part: &LibraryPart,
        options: &InsertOptions,
        parameters: &BTreeMap<String, ValueInput>,
        read: &LibrarySource,
        reuse: bool,
    ) -> Result<Inserted, ModelError> {
        let parts = super::design_parts::chosen_parts(read, part.part.as_deref())?;
        let mut source = LibrarySourceDef::from_library(SourceId(0), read).map_err(invalid)?;
        // What the Piping tool reads of the placed part (mitcad#7161).
        source.piping = self.library_piping(&LibraryRequest {
            library: read.library.clone(),
            url: read.url.clone(),
            rev: read.rev.clone(),
            component: read.component.clone(),
        });
        // A design whose components are joined (a hinge), linked: with its
        // components and joints, read in the options (mitcad#2948), as
        // without options (mitcad#2911).
        if options.link && parts.is_empty() {
            // A design cut to length with its length an option at any
            // library version (mitcad#4462, mitcad#5168).
            let design = source
                .state()
                .map_err(|e| invalid(format!("{}: {e}", source.label())))?;
            if super::link_tree::library_keeps_components(&design) {
                return self.insert_library_tree_with_options(
                    part, options, parameters, read, source, &design,
                );
            }
        }
        let digest = design_digest(&read.text);
        let origin = library_origin(&source);
        // As a library part without options brings it (mitcad#6600).
        let policy = source
            .state()
            .map(|design| whole_design_policy(&design))
            .map_err(|e| invalid(format!("{}: {e}", source.label())))?;
        let insert = OptionsInsert {
            source,
            config: part.config.clone(),
            standard: part.standard.clone(),
            library: true,
            named: None,
            policy,
            path: read.path.clone(),
            digest,
            label: None,
            origin,
            parts,
            all_parts: read.parts.clone(),
        };
        self.insert_with_options(insert, options, parameters, reuse)
    }

    /// Inserts a design file linked with options (`insert_component` with
    /// `path` and `parameters`).
    pub(super) fn insert_file_with_options(
        &mut self,
        path: &str,
        options: &InsertOptions,
        parameters: &BTreeMap<String, ValueInput>,
        reuse: bool,
    ) -> Result<Inserted, ModelError> {
        let resolved = std::path::absolute(resolve_path(path, options.base.as_deref()))
            .map_err(|e| invalid(format!("cannot resolve {path}: {e}")))?;
        let text = std::fs::read_to_string(&resolved)
            .map_err(|e| invalid(format!("cannot read {path}: {e}")))?;
        let (design, _) = crate::file::load_state_at(&text, &resolved)
            .map_err(|e| invalid(format!("{path}: {e}")))?;
        let stem = file_stem(path);
        // A row of the design's (mitcad#2695), one it has.
        if let Some(row) = &options.config
            && design.configurations.row(row).is_none()
        {
            return Err(invalid(format!(
                "{} has no configuration {row} (its rows: {})",
                file_label(path),
                super::library_parts::row_names(&design.configurations)
            )));
        }
        // Recorded relative to the design when in its project (mitcad#929),
        // as `update_links` reads it again.
        let recorded = recorded_link_path(path, &resolved, options.base.as_deref());
        // Read again from where it was read while the design has no folder
        // (mitcad#2691: an occurrence moved to other options).
        self.remember_link_folder(&recorded, options.base.as_deref());
        let insert = OptionsInsert {
            source: file_source(&recorded, &design, &stem)?,
            config: options.config.clone(),
            standard: String::new(),
            library: false,
            named: Some(DesignName::of(&design, path)),
            policy: design.assembly.root_policy,
            path: recorded,
            digest: design_digest(&text),
            label: Some(file_label(path)),
            origin: LookOrigin::Folder(resolved.parent().map(Path::to_path_buf)),
            parts: Vec::new(),
            all_parts: Vec::new(),
        };
        self.insert_with_options(insert, options, parameters, reuse)
    }

    /// Inserts a component with options; with `reuse`, another occurrence
    /// of a component of the same source in the same option values when
    /// the design has one (mitcad#2691, `component_reuse.rs`; with a
    /// `name`, only one of that name).
    fn insert_with_options(
        &mut self,
        insert: OptionsInsert,
        options: &InsertOptions,
        parameters: &BTreeMap<String, ValueInput>,
        reuse: bool,
    ) -> Result<Inserted, ModelError> {
        check_transform(&options.transform)?;
        let parent = self.state.assembly.active;
        self.state.editable(parent)?;
        if !options.link {
            return Err(invalid(
                "a copy has the design's own parameters: insert it linked to give it options, \
                 or change the copy's parameters",
            ));
        }
        let OptionsInsert {
            mut source,
            config,
            standard,
            library,
            named,
            policy,
            path,
            digest,
            label,
            origin,
            parts,
            all_parts,
        } = insert;
        source.id = source_id(&self.state, &source);
        let design = source
            .state()
            .map_err(|e| invalid(format!("{}: {e}", source.label())))?;
        let (values, pinned) = self.trial_values(&design, &source.label(), parameters)?;
        let configured = part_options::configure_state(
            &design,
            &source.label(),
            config.as_deref(),
            &values,
            &pinned,
        )
        .map_err(invalid)?;
        // Values that no row of the table has together are refused
        // (mitcad#6281).
        if !options.own_values {
            let length = source.length_parameter().map(str::to_owned);
            let given: BTreeSet<String> = parameters.keys().cloned().collect();
            part_options::check_given(&source.label(), &configured, &given, length.as_deref())
                .map_err(invalid)?;
        }
        // The same source in the same values as a component of the design
        // already: that component placed again. Not for the parts of a
        // library design of several parts (mitcad#2909), each a component.
        if reuse && parts.is_empty() {
            let texts: BTreeMap<String, String> = parameters
                .iter()
                .map(|(name, value)| (name.clone(), option_text(&design, name, value)))
                .collect();
            let key = ProductKey::of(source.id, &configured.state, &texts, &pinned)
                .with_modeled_threads(options.modeled_threads);
            if let Some(shared) = self.reusable(&key, options.name.as_deref(), None) {
                let undo = format!(
                    "Insert {}",
                    label
                        .clone()
                        .unwrap_or_else(|| self.state.assembly.name(shared))
                );
                return self.place_shared(
                    shared,
                    &configured.state,
                    options,
                    parent,
                    undo,
                    configured.moves.clone(),
                    configured.broken.clone(),
                );
            }
        }
        // Nothing to model in a design without cosmetic threads.
        if options.modeled_threads {
            super::check_modeled_threads(&configured.state, &source.label())?;
        }
        let combination = part_options::combination(
            &configured.state,
            config.as_deref(),
            &naming(&source, false, &standard),
            &BTreeMap::new(),
        );
        // The materials and appearances its source gives its bodies
        // (mitcad#1923); a source that cannot give them leaves them to the
        // next `update_links`.
        let looks_of = |only: &[String]| -> Result<Option<PartLooks>, ModelError> {
            match self.part_looks(&configured.state, &source, &origin, only) {
                Ok(looks) => Ok(Some(looks)),
                Err(ModelError::Cancelled) => Err(ModelError::Cancelled),
                Err(_) => Ok(None),
            }
        };
        let wanted = options.name.clone().unwrap_or_else(|| {
            if library && !combination.designation.is_empty() {
                combination.designation.clone()
            } else if let Some(named) = &named {
                named.base.clone()
            } else {
                source.name.clone()
            }
        });
        let specs: Vec<MountSpec> = listed_mounts(&configured.state)
            .into_iter()
            .map(|(_, spec)| spec)
            .filter(|spec| valid_mount_name(&spec.name))
            .collect();
        // A library design of several parts (mitcad#2909): a component of
        // each part asked for, with its bodies and its own mount frames,
        // named after the whole and the part; else one of the whole design.
        let owners = super::design_parts::frame_parts(&configured.state, &parts, &all_parts);
        let mut units = Vec::with_capacity(parts.len().max(1));
        if parts.is_empty() {
            units.push(OptionsUnit {
                part: None,
                name: wanted.clone(),
                specs,
                looks: looks_of(&[])?,
            });
        } else {
            for (k, part) in parts.iter().enumerate() {
                units.push(OptionsUnit {
                    part: Some(part.clone()),
                    name: part_name(&wanted, &part.name),
                    specs: specs
                        .iter()
                        .filter(|s| owners.get(&s.name) == Some(&k))
                        .cloned()
                        .collect(),
                    looks: looks_of(&part.bodies)?,
                });
            }
        }
        let plan = match &options.mount {
            Some(mount) => {
                let mut mounts = self.design_mounts(&configured.state, &path)?;
                // Only the frames of the parts inserted.
                if !parts.is_empty() {
                    mounts.retain(|m| owners.contains_key(&m.spec.name));
                }
                Some(self.plan_mount(&mounts, mount, &wanted)?)
            }
            None => None,
        };
        // The part placed by its frame; the others go where the design has
        // them beside it.
        let lead = plan
            .as_ref()
            .and_then(|p| {
                units
                    .iter()
                    .position(|u| u.specs.iter().any(|s| s.name == p.frame))
            })
            .unwrap_or(0);
        let transform = plan.as_ref().map_or(options.transform, |p| p.placement);
        let reference = library.then(|| record_of(&source, &combination));
        // A design file that comes in flat and shows a sketch or
        // construction feature comes with them, read in the row and values
        // given, as it does linked whole (mitcad#4271, mitcad#3800). A
        // library part brings its bodies only, as before.
        let mut references = if library || !parts.is_empty() {
            None
        } else {
            self.options_reference_read(&configured.state, &path, None)?
        };
        // The design's joints between two of the parts made (mitcad#2948).
        let joints =
            super::design_parts::part_joints(self, &configured.state, &path, &parts, &all_parts)?;
        // The overlaps the design accepts (mitcad#7242) and its mass
        // overrides (mitcad#8185).
        let overlaps = configured.state.overlaps_for_links();
        let masses = self.masses_to_link(&configured.state, &path, true)?;
        let label = format!("Insert {}", label.unwrap_or_else(|| wanted.clone()));
        let inserted = self.apply(|state| {
            state.library_sources.keep(&source);
            let mut made_all: Vec<Inserted> = Vec::with_capacity(units.len());
            let mut part_features = Vec::with_capacity(units.len());
            let mut together = None;
            for (k, unit) in units.iter().enumerate() {
                let name = if options.name.is_some() {
                    state.check_component_name(&unit.name, ComponentUid(u32::MAX))?;
                    unit.name.clone()
                } else {
                    state.free_component_name(&unit.name)
                };
                let made = state.assembly.create(Some(&name), None);
                state.assembly.set_policy(made, policy);
                let occurrence = state.assembly.place(made, parent, transform);
                let together = *together.get_or_insert(made);
                let def = DerivedPartDef::<ValueInput> {
                    source: source.id,
                    config: config.clone(),
                    parameters: parameters.clone(),
                    ends: Ends { a: None, b: None },
                    operation: Operation::NewBody,
                    cuts: Vec::new(),
                    cut_back: CutBack::none(),
                    bodies: unit
                        .part
                        .as_ref()
                        .map(|p| p.bodies.clone())
                        .unwrap_or_default(),
                    modeled_threads: options.modeled_threads,
                };
                let added = state.add_feature_in(&FeatureDef::DerivedPart(def), None, made)?;
                let settled = settle_options(state, added.uid)?;
                let frames = add_part_mounts(state, made, added.uid, &unit.specs)?;
                // After its part and frames (mitcad#4271).
                let linked = match references.take() {
                    Some(read) => Some(state.add_link_references(made, read)?),
                    None => None,
                };
                let part_ref = unit.part.as_ref().map(|p| PartRef {
                    id: p.id.clone(),
                    name: p.name.clone(),
                    together,
                });
                let component = state.assembly.component_mut(made).expect("made");
                component.link = Some(ExternalLink {
                    path: path.clone(),
                    digest: digest.clone(),
                    feature: added.uid,
                    envelope: None,
                    frames: Vec::new(),
                    looks: false,
                    grain: false,
                    given: Vec::new(),
                    parts: None,
                    unlinked: Vec::new(),
                    tree: None,
                    board: None,
                    references: linked,
                    policy: true,
                    overlaps: overlaps.clone(),
                    masses: masses.clone(),
                    // Its derived part finds them.
                    failures: Vec::new(),
                    naming: named
                        .as_ref()
                        .map(|named| named.naming(options.name.is_some(), &wanted)),
                });
                component.library = reference
                    .clone()
                    .map(|r| super::design_parts::with_part(r, part_ref.as_ref()));
                if let Some(looks) = &unit.looks {
                    state.give_part_looks(made, added.uid, looks);
                }
                let placed = if k == lead { plan.clone() } else { None };
                let joint = match &placed {
                    Some(plan) => Some(super::mounts::attach_mount(
                        state, parent, occurrence, &frames, plan,
                    )?),
                    None => None,
                };
                made_all.push(Inserted {
                    component: made,
                    occurrence,
                    joint,
                    frames,
                    plan: placed,
                    moves: settled.moves,
                    broken: settled.broken,
                    reused: false,
                    others: Vec::new(),
                });
                part_features.push(added.uid);
            }
            // The design's joints between two of the parts made join them
            // here (mitcad#2948).
            if !joints.is_empty() {
                let occurrences: Vec<_> = made_all.iter().map(|m| m.occurrence).collect();
                state.join_parts(parent, &joints, &occurrences, &part_features)?;
            }
            let mut inserted = made_all.remove(lead);
            inserted.others = made_all;
            Ok((label, inserted))
        })?;
        // What failed in its design (mitcad#7658), which the parts warn of.
        self.say_failures(inserted.component);
        for other in &inserted.others {
            self.say_failures(other.component);
        }
        Ok(inserted)
    }

    /// The values an insert gives its source, evaluated in the design's
    /// parameters now, and the names of those bound to them.
    fn trial_values(
        &self,
        design: &DocState,
        label: &str,
        parameters: &BTreeMap<String, ValueInput>,
    ) -> Result<TrialValues, ModelError> {
        trial_values_in(&self.state.parameters, design, label, parameters)
    }

    /// Changes an inserted component's options (`set_component_parameters`):
    /// its values (expressions of the design's parameters) and its row, as
    /// one undo step (`Change Options of Shelf board`). The source's rules
    /// move its constants (`moves`); a bound value that breaks a rule is
    /// kept, and the part fails with the rule (`broken`).
    ///
    /// With `occurrence` (mitcad#2691) only that occurrence changes: it
    /// moves to a component of the source in the new values, one the
    /// design has (`reused`) or a new one, and a component left without
    /// occurrences goes (`removed`). A component whose source keeps
    /// options per occurrence changes with its variants, each keeping its
    /// own per-occurrence values (`component_reuse.rs`).
    ///
    /// What fails in the source in the new values is said with the
    /// command's answer (mitcad#7658); the part warns of it.
    pub fn set_component_parameters(
        &mut self,
        change: &OptionsChange,
    ) -> Result<OptionsChanged, ModelError> {
        let changed = self.set_options(change)?;
        // (A design linked with its components says them as it is read.)
        if self.state.options_part(changed.component).is_some() {
            let mut told = self.state.inserted_together(changed.component);
            // Its variants changed with it (mitcad#7202).
            if change.occurrence.is_none() {
                told.extend(self.variants(changed.component));
            }
            for part in told {
                self.say_failures(part);
            }
        }
        Ok(changed)
    }

    /// [`Document::set_component_parameters`] but for what is said of it.
    fn set_options(&mut self, change: &OptionsChange) -> Result<OptionsChanged, ModelError> {
        if change.modeled_threads.is_some() && !self.state.is_library_component(change.component) {
            return Err(invalid(format!(
                "{} is not a library component: its threads are changed in its own design",
                self.state.assembly.name(change.component)
            )));
        }
        // A library part linked as its bodies in its row (mitcad#5555); one
        // without options too when its threads are to be modeled
        // (mitcad#6716).
        let linked = self
            .linked_library_options(change.component)
            .or_else(|| {
                change
                    .modeled_threads
                    .and_then(|_| self.state.linked_threads_choice(change.component))
            })
            .cloned();
        if let Some(reference) = linked {
            return self.set_linked_library_options(change, &reference);
        }
        if let Some(occurrence) = change.occurrence {
            return self.set_occurrence_options(change, occurrence, false);
        }
        let variants = self.variants(change.component);
        if variants.is_empty() {
            return self.set_options_in_place(change);
        }
        self.set_family_options(change, &variants)
    }

    /// [`Document::set_component_parameters`] of the component itself, in
    /// place: its uid, occurrences and the joints on them stay.
    pub(super) fn set_options_in_place(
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
        let build = c.build.is_some();
        // A design linked with its components (mitcad#2695): read again in
        // the options, in place.
        let tree = c.link.as_ref().and_then(|l| l.tree.as_ref());
        // A library part linked with its components takes other options
        // when it was inserted with them (mitcad#2948).
        let takes = tree.is_some_and(|t| c.library.is_none() || t.options.is_some());
        if takes && self.state.options_part(component).is_none() {
            return self.set_tree_options(change);
        }
        let part = self.state.options_part(component).ok_or_else(|| {
            invalid(format!(
                "{name} has no options: insert a library part or a linked design with \
                 `parameters`, or place a BUILD part"
            ))
        })?;
        if change.is_empty() {
            return Err(invalid("set_component_parameters: nothing to change"));
        }
        if build && change.config.is_some() {
            return Err(invalid(format!(
                "{name} is a BUILD part: its row is build_edit's config"
            )));
        }
        let def = part_def(&self.state, part)?;
        let source = self.state.library_sources.get(def.source).ok_or_else(|| {
            invalid(format!(
                "library source {} is not in the design",
                def.source
            ))
        })?;
        let label = source.label();
        let design = source
            .state()
            .map_err(|e| invalid(format!("{label}: {e}")))?;
        for (option, value) in &change.parameters {
            let param = design
                .parameters
                .find(option)
                .and_then(|id| design.parameters.get(id))
                .ok_or_else(|| invalid(format!("{label} has no parameter {option}")))?;
            if value.is_some() && param.kind() != ParamKind::User {
                return Err(invalid(format!(
                    "{option} of {label} is not a user parameter"
                )));
            }
        }
        if let Some(row) = &change.config
            && design.configurations.row(row).is_none()
        {
            return Err(invalid(format!(
                "{label} has no configuration {row} (its rows: {})",
                super::library_parts::row_names(&design.configurations)
            )));
        }
        // Values that no row of the table has together are refused
        // (mitcad#6281); a value that cannot be worked out is refused where
        // the part takes it, below.
        if let Ok((values, pinned)) = self.changed_values(&def, part, &design, &label, change) {
            let row = change.config.as_deref().or(def.config.as_deref());
            if let Ok(configured) = part_options::configure(source, row, &values, &pinned) {
                check_change(source, &configured, change, &pinned)?;
                if change.modeled_threads == Some(true) {
                    super::check_modeled_threads(&configured.state, &label)?;
                }
            }
        }
        // The parts of a library design inserted with it (mitcad#2909) take
        // the same change: one configured design underneath. Each with its
        // derived part and the bodies that make it.
        let fellows: Vec<(ComponentUid, FeatureUid, Vec<String>)> = self
            .state
            .inserted_together(component)
            .into_iter()
            .filter_map(|c| {
                let part = self.state.options_part(c)?;
                let bodies = part_def(&self.state, part).ok()?.bodies;
                Some((c, part, bodies))
            })
            .collect();
        // Another row may show other bodies, of other materials: they take
        // what the source gives them in it (mitcad#1923). Values alone read
        // them again after the evaluation, where they change what the
        // source gives (`follow_part_looks`, mitcad#6301). A BUILD part,
        // which has no link and no row to change here, follows its options
        // with every edit (mitcad#6280, `build_looks.rs`).
        let looks_row: Option<Option<&str>> = change.config.as_deref().map(Some);
        let known = part_sources(&self.result);
        let looks: Vec<Option<PartLooks>> = match looks_row {
            Some(row) => {
                let (values, pinned) = self.changed_values(&def, part, &design, &label, change)?;
                let origin = match self
                    .state
                    .assembly
                    .component(component)
                    .and_then(|c| c.library.as_ref())
                {
                    Some(_) => library_origin(source),
                    None => LookOrigin::Folder(self.part_folder(component)),
                };
                match part_options::configure(source, row, &values, &pinned) {
                    Ok(configured) => {
                        let mut looks = Vec::with_capacity(fellows.len());
                        for (_, _, bodies) in &fellows {
                            looks.push(
                                match self.part_looks(&configured.state, source, &origin, bodies) {
                                    Ok(looks) => Some(looks),
                                    Err(ModelError::Cancelled) => {
                                        return Err(ModelError::Cancelled);
                                    }
                                    Err(_) => None,
                                },
                            );
                        }
                        looks
                    }
                    Err(_) => fellows.iter().map(|_| None).collect(),
                }
            }
            None => fellows.iter().map(|_| None).collect(),
        };
        // A design file linked with its sketches and construction geometry
        // reads them again in the new row and values, so that a sketch the
        // row changes changes with it (mitcad#4271); one linked without
        // them takes them when the design shows one there.
        let references = if build
            || self
                .state
                .assembly
                .component(component)
                .is_some_and(|c| c.library.is_some())
        {
            None
        } else {
            let config = change.config.as_deref().or(def.config.as_deref());
            match self.changed_values(&def, part, &design, &label, change) {
                Ok((values, pinned)) => {
                    match part_options::configure(source, config, &values, &pinned) {
                        Ok(configured) => self.options_reference_update(
                            &self.state,
                            component,
                            &configured.state,
                        )?,
                        // A value its rules refuse: the part fails with the
                        // rule, the sketches stay as they were.
                        Err(_) => None,
                    }
                }
                Err(_) => None,
            }
        };
        let mut messages = Vec::new();
        // Its per-occurrence values now, which a variant's name shows
        // (mitcad#2691).
        let old_pers: Vec<Vec<String>> = fellows
            .iter()
            .map(|(fellow, _, _)| self.per_occurrence_texts_of(*fellow))
            .collect();
        let undo = format!("Change Options of {name}");
        let changed = self.apply(|state| {
            let mut asked = None;
            if let Some((update, lines)) = references {
                state.apply_reference_update(component, update)?;
                messages = lines;
            }
            for (((fellow, part, _), looks), old_per) in fellows.iter().zip(&looks).zip(&old_pers) {
                let (fellow, part) = (*fellow, *part);
                let def = part_def(state, part)?;
                let mut input = part_input(state, &def);
                // Its own values that go with the row it leaves
                // (mitcad#6281).
                if let Some(source) = state.library_sources.get(def.source) {
                    let given = change.parameters.keys().cloned().collect();
                    let row = change.config.is_some();
                    let gone = released_values(state, &def, part, source, &given, row);
                    input.parameters.retain(|name, _| !gone.contains(name));
                }
                for (option, value) in &change.parameters {
                    match value {
                        Some(value) => {
                            input.parameters.insert(option.clone(), value.clone());
                        }
                        None => {
                            input.parameters.remove(option);
                        }
                    }
                }
                if let Some(row) = &change.config {
                    input.config = Some(row.clone());
                }
                if let Some(modeled) = change.modeled_threads {
                    input.modeled_threads = modeled;
                }
                // A BUILD part's material follows the row its options
                // choose, as `build_edit`'s `config` does.
                let material = if build {
                    state.library_material_of(part)
                } else {
                    None
                };
                state.edit_feature(part, &FeatureDef::DerivedPart(input))?;
                let settled = settle_options(state, part)?;
                state.follow_library_material(part, material.as_deref());
                refresh_record(state, fellow, &settled.state, old_per);
                // Its mount frames follow the values (mitcad#2691).
                refresh_part_mounts(state, fellow, part, &settled.state)?;
                if let Some(looks) = looks {
                    if let Some(bodies) = known.get(&part) {
                        state.record_part_bodies(fellow, bodies);
                    }
                    state.give_part_looks(fellow, part, looks);
                }
                if fellow == component {
                    asked = Some(OptionsChanged {
                        component,
                        part,
                        moves: settled.moves,
                        broken: settled.broken,
                        occurrence: None,
                        reused: false,
                        removed: None,
                    });
                }
            }
            let changed = asked.ok_or_else(|| invalid(format!("{name} has no options")))?;
            Ok((undo, changed))
        })?;
        // A sketch a feature here uses that the new row does not have keeps
        // its last geometry, said as Update Link says it; the command's
        // lines once the step is taken (mitcad#4253).
        self.link_messages.extend(messages);
        Ok(changed)
    }

    /// The design files linked with options and with their sketches and
    /// construction geometry (mitcad#4271) whose values change in `next`
    /// (an edit of this design's parameters that a value uses): their
    /// sketches and construction geometry read again in the new values, in
    /// the edit's undo step, as the part's bodies follow them at
    /// recompute. A part whose new values its source's rules refuse fails
    /// with the rule and keeps them as they were. Whether anything changed;
    /// the lines for those a feature here uses that the design no longer
    /// has go to `messages`.
    pub(super) fn follow_part_references(
        &self,
        next: &mut DocState,
        messages: &mut Vec<String>,
    ) -> Result<bool, ModelError> {
        let linked: Vec<(ComponentUid, FeatureUid)> = next
            .assembly
            .components
            .iter()
            .filter(|c| c.library.is_none() && c.build.is_none())
            .filter(|c| c.link.as_ref().is_some_and(|l| l.references.is_some()))
            .filter_map(|c| Some((c.uid, next.options_part(c.uid)?)))
            .collect();
        let mut changed = false;
        for (component, part) in linked {
            let Ok(def) = part_def(next, part) else {
                continue;
            };
            let (values, pinned) = part_options::part_values(&def, &next.parameters, part);
            // Only a part the edit gives other values; one made by this
            // edit read them already.
            let before = part_def(&self.state, part)
                .ok()
                .map(|old| part_options::part_values(&old, &self.state.parameters, part).0);
            if before.is_none_or(|before| before == values) {
                continue;
            }
            let Some(source) = next.library_sources.get(def.source) else {
                continue;
            };
            let Ok(configured) =
                part_options::configure(source, def.config.as_deref(), &values, &pinned)
            else {
                continue;
            };
            if let Some((update, lines)) =
                self.options_reference_update(next, component, &configured.state)?
            {
                next.apply_reference_update(component, update)?;
                messages.extend(lines);
                changed = true;
            }
        }
        Ok(changed)
    }

    /// The bodies of components linked with options whose source `next`
    /// replaces by another design that shows none of the bodies their links
    /// record (mitcad#6305, `DocState::forget_part_bodies`): `result`, the
    /// evaluation of `next`, numbered them after those that went, and they
    /// are to be numbered by their places. Only a design that gives its
    /// bodies nothing comes here: another was asked for its bodies before.
    /// Whether any are, evaluated again then.
    pub(super) fn renumber_replaced_parts(
        &self,
        next: &mut DocState,
        result: &Recomputed<K::Shape>,
    ) -> bool {
        let replaced: Vec<(ComponentUid, FeatureUid)> = next
            .linked_option_parts()
            .into_iter()
            .filter(
                |(_, part)| match (part_def(&self.state, *part), part_def(next, *part)) {
                    (Ok(old), Ok(new)) => old.source != new.source,
                    _ => false,
                },
            )
            .collect();
        if replaced.is_empty() {
            return false;
        }
        let now = part_sources(result);
        let mut renumbered = false;
        for (component, part) in replaced {
            if let Some(bodies) = now.get(&part) {
                renumbered |= next.forget_part_bodies(component, bodies);
            }
        }
        renumbered
    }

    /// The library parts with options whose values an edit of this design's
    /// parameters changes in `next` take the record of their combination
    /// now, and a name the model gave follows it (mitcad#7601), as when
    /// their options are changed ([`refresh_record`]), in the edit's undo
    /// step. A combination the source's rules refuse leaves both as they
    /// were, for the next one it allows to follow; a part whose record the
    /// edit itself changed has them already. The version recorded stays.
    /// `result`: the evaluation of `next`, when it was evaluated; it stays
    /// that of `next`.
    pub(super) fn follow_part_records(
        &self,
        next: &mut DocState,
        result: Option<&mut Recomputed<K::Shape>>,
    ) {
        if next.parameters == self.state.parameters {
            return;
        }
        let library_of = |state: &DocState, component: ComponentUid| -> Option<LibraryRef> {
            state.assembly.component(component)?.library.clone()
        };
        let mut changes: Vec<(ComponentUid, RecordChange)> = Vec::new();
        for (component, part) in next.linked_option_parts() {
            let Some(library) = library_of(next, component) else {
                continue;
            };
            if library_of(&self.state, component).as_ref() != Some(&library) {
                continue;
            }
            let (Ok(old), Ok(def)) = (part_def(&self.state, part), part_def(next, part)) else {
                continue;
            };
            let (values, pinned) = part_options::part_values(&def, &next.parameters, part);
            if part_options::part_values(&old, &self.state.parameters, part).0 == values {
                continue;
            }
            let Some(source) = next.library_sources.get(def.source) else {
                continue;
            };
            let config = def.config.as_deref();
            let Ok(configured) = part_options::configure(source, config, &values, &pinned) else {
                continue;
            };
            if configured.broken.is_some() {
                continue;
            }
            // The per-occurrence values a variant's name shows.
            let old_per = if per_occurrence_names(&configured.state).is_empty() {
                Vec::new()
            } else {
                self.per_occurrence_texts_of(component)
            };
            let Some(mut change) = record_change(
                next,
                component,
                def.source,
                config,
                &configured.state,
                &old_per,
            ) else {
                continue;
            };
            if let Some(record) = &mut change.library {
                record.rev.clone_from(&library.rev);
                record.label.clone_from(&library.label);
            }
            if change.name.is_some() || change.library.as_ref() != Some(&library) {
                changes.push((component, change));
            }
        }
        if changes.is_empty() {
            return;
        }
        let evaluated = next.assembly.clone();
        // The old names go first, so that two parts that trade sizes in one
        // edit each take the plain name the other leaves.
        for (component, change) in &changes {
            if change.name.is_some()
                && let Some(c) = next.assembly.component_mut(*component)
            {
                c.name.clear();
            }
        }
        for (component, change) in changes {
            change.apply(next, component);
        }
        // Names and records are nothing evaluation reads.
        if let Some(result) = result {
            result.take_alike_assembly(&evaluated, &next.assembly);
        }
    }

    /// The components linked with options record the bodies of their designs
    /// that their parts have in `result`, the evaluation of `next`, each
    /// under its number (mitcad#6305). Those whose bodies are others than
    /// before the edit, or whose values changed and whose design gives
    /// other looks with other values, take the materials, appearances and
    /// painted faces their design gives them in their row and values now
    /// (mitcad#6301), in the edit's undo step. A material, an appearance or
    /// a face's set by hand stays on its body. A part that failed keeps
    /// what it has. `stale`: those whose bodies showed the looks of others.
    /// Whether a body's print orientation changed, which evaluation reads:
    /// `next` is evaluated again then; else `result` is that of `next` with
    /// what its links record.
    pub(super) fn follow_part_looks(
        &self,
        next: &mut DocState,
        result: &mut Recomputed<K::Shape>,
        stale: &BTreeSet<ComponentUid>,
    ) -> Result<bool, ModelError> {
        let linked = next.linked_option_parts();
        if linked.is_empty() {
            return Ok(false);
        }
        let last = part_sources(&self.result);
        let now = part_sources(result);
        let parameters_changed = next.parameters != self.state.parameters;
        let mut turned = false;
        // The assembly `result` was evaluated with, once a link changes.
        let mut evaluated = None;
        for (component, part) in linked {
            let Some(bodies) = now.get(&part) else {
                continue;
            };
            if !next.knows_part_bodies(component, bodies) {
                evaluated.get_or_insert_with(|| next.assembly.clone());
            }
            let recorded = next.record_part_bodies(component, bodies);
            // One made by this edit took its looks already.
            let (Ok(old), Ok(def)) = (part_def(&self.state, part), part_def(next, part)) else {
                continue;
            };
            let (values, pinned) = part_options::part_values(&def, &next.parameters, part);
            let shown = |bodies: &[String]| -> BTreeSet<String> {
                bodies.iter().filter(|b| !b.is_empty()).cloned().collect()
            };
            // Another row or source gave them its looks in the edit itself.
            let others = stale.contains(&component)
                || recorded != Recorded::Known
                || (old.source == def.source
                    && old.config == def.config
                    && last.get(&part).map(|was| shown(was)) != Some(shown(bodies)));
            let other_values = parameters_changed
                && part_options::part_values(&old, &self.state.parameters, part).0 != values;
            // The given centers of its design's manual masses lie where the
            // design places them in this row and these values (mitcad#8185).
            let replaced = old.source != def.source || old.config != def.config;
            if next.masses_to_place(&self.state, component, others || other_values || replaced)
                && let Some(source) = next.library_sources.get(def.source)
                && let Ok(configured) =
                    part_options::configure(source, def.config.as_deref(), &values, &pinned)
            {
                let masses = self.masses_to_link(&configured.state, &source.label(), true)?;
                evaluated.get_or_insert_with(|| next.assembly.clone());
                next.keep_masses(component, masses);
            }
            if !others && !other_values {
                continue;
            }
            let Some(source) = next.library_sources.get(def.source).cloned() else {
                continue;
            };
            let Ok(configured) =
                part_options::configure(&source, def.config.as_deref(), &values, &pinned)
            else {
                continue;
            };
            // What other values can change on the same bodies.
            let looks_vary = configured.state.binds_looks()
                || may_paint_faces(&configured.state)
                || configured.state.structure_materials_vary()
                || places_grain(&configured.state);
            if !others && !looks_vary {
                continue;
            }
            let library = next
                .assembly
                .component(component)
                .is_some_and(|c| c.library.is_some());
            let origin = if library {
                library_origin(&source)
            } else {
                LookOrigin::Folder(self.component_link_folder(next, component))
            };
            let before = next.print_orientations(part);
            match self.part_looks(&configured.state, &source, &origin, &def.bodies) {
                Ok(looks) => {
                    evaluated.get_or_insert_with(|| next.assembly.clone());
                    next.give_part_looks(component, part, &looks);
                }
                Err(ModelError::Cancelled) => return Err(ModelError::Cancelled),
                // They keep what they have.
                Err(_) => {}
            }
            turned |= next.print_orientations(part) != before;
        }
        // What the links record is nothing that evaluation gives another
        // result for: the bodies have these numbers.
        if !turned && let Some(before) = evaluated {
            result.take_alike_assembly(&before, &next.assembly);
        }
        Ok(turned)
    }

    /// The values and bound option names the derived part `def` (the part
    /// `part`) of the source's design `design` (named `label`) takes after
    /// `change`: its own now, those `change` gives instead.
    fn changed_values(
        &self,
        def: &DerivedPartDef,
        part: FeatureUid,
        design: &DocState,
        label: &str,
        change: &OptionsChange,
    ) -> Result<TrialValues, ModelError> {
        let (mut values, mut pinned) = part_options::part_values(def, &self.state.parameters, part);
        let given: BTreeMap<String, ValueInput> = change
            .parameters
            .iter()
            .filter_map(|(option, value)| Some((option.clone(), value.clone()?)))
            .collect();
        let (tried, tried_bound) = self.trial_values(design, label, &given)?;
        // Its own values that go with the row it leaves (mitcad#6281).
        let gone = match self.state.library_sources.get(def.source) {
            Some(source) => {
                let given = change.parameters.keys().cloned().collect();
                let row = change.config.is_some();
                released_values(&self.state, def, part, source, &given, row)
            }
            None => BTreeSet::new(),
        };
        values.retain(|(option, _)| {
            !change.parameters.contains_key(option) && !gone.contains(option)
        });
        values.extend(tried);
        pinned.retain(|option| !change.parameters.contains_key(option));
        pinned.extend(tried_bound);
        Ok((values, pinned))
    }

    /// An inserted component's options (one with a derived part: inserted
    /// with `parameters`, or a BUILD part; a design linked with its
    /// components and options, mitcad#2695), None for another component.
    pub fn component_options(&self, component: ComponentUid) -> Option<ComponentOptions> {
        self.state.component_options(component)
    }
}

impl DocState {
    /// [`Document::component_options`] of a design's state (worked out
    /// without the kernel): a design read to be linked or copied gives its
    /// components with options their purchased items (mitcad#2941).
    pub(crate) fn component_options(&self, component: ComponentUid) -> Option<ComponentOptions> {
        let state = self;
        let Some(part) = state.options_part(component) else {
            return self.tree_component_options(component);
        };
        let def = part_def(state, part).ok()?;
        let source = state.library_sources.get(def.source)?;
        let params = &state.parameters;
        let parameters = def
            .parameters
            .iter()
            .map(|(name, id)| {
                let text = if params.owner(*id) == Some(part) {
                    params
                        .get(*id)
                        .map(|p| p.expression().to_owned())
                        .unwrap_or_default()
                } else {
                    params.name(*id)
                };
                (name.clone(), text)
            })
            .collect();
        let (values, bound) = part_options::part_values(&def, params, part);
        let numbers: BTreeMap<String, f64> = values
            .iter()
            .filter_map(|(name, value)| match value {
                PartValue::Number(n) => Some((name.clone(), *n)),
                PartValue::Text(_) => None,
            })
            .collect();
        let build = state
            .assembly
            .component(component)
            .is_some_and(|c| c.build.is_some());
        let (configured, error) =
            match part_options::configure(source, def.config.as_deref(), &values, &bound) {
                Ok(configured) => {
                    let error = configured.broken.as_ref().map(|b| b.text.clone());
                    (Some(configured), error)
                }
                Err(e) => (None, Some(e)),
            };
        let combination = configured
            .as_ref()
            .map(|c| {
                part_options::combination(
                    &c.state,
                    def.config.as_deref(),
                    &naming(source, build, recorded_standard(state, component)),
                    &numbers,
                )
            })
            .unwrap_or_default();
        let threads = configured
            .as_ref()
            .map(|c| state.component_threads(component, &c.state))
            .unwrap_or_default();
        Some(ComponentOptions {
            component,
            part,
            source: def.source,
            config: def.config.clone(),
            parameters,
            bound,
            configured,
            combination,
            error,
            threads,
            modeled_threads: def.modeled_threads,
        })
    }
}

impl<K: Kernel> Document<K> {
    /// Whether an inserted component has options to change (mitcad#2865,
    /// the Browser's gear on its row): one with options
    /// ([`Document::component_options`]) whose source design has a
    /// published parameter (a field of its form) or a configuration option
    /// (with the rows of its table to choose). These are the components
    /// whose Edit Options card shows fields; any other one's card says it
    /// has no options. Reads the source as the design keeps it; nothing is
    /// configured.
    pub fn component_has_options(&self, component: ComponentUid) -> bool {
        // A library part linked as its bodies in its row (mitcad#5555), or
        // one with nothing to choose but its threads (mitcad#6716).
        if self.linked_library_options(component).is_some()
            || self.state.linked_threads_choice(component).is_some()
        {
            return true;
        }
        let state = &self.state;
        let source = match state.options_part(component) {
            Some(part) => part_def(state, part).ok().map(|def| def.source),
            // A design linked with its components and options (mitcad#2695).
            None => state
                .assembly
                .component(component)
                .filter(|c| c.library.is_none())
                .and_then(|c| c.link.as_ref())
                .and_then(|link| link.tree.as_ref())
                .and_then(|tree| tree.options.as_ref())
                .map(|options| options.source),
        };
        source
            .and_then(|id| state.library_sources.get(id))
            .and_then(|source| source.state().ok())
            .is_some_and(|design| {
                design_has_options(&design) || state.component_threads(component, &design).choice
            })
    }

    /// The `configure` query of an inserted component (mitcad#801): the
    /// choosers' view of its options with its values, `overrides` (by
    /// option, expressions of the design's parameters) tried instead of
    /// its own. Its bound options are shown driven; nothing changes.
    pub fn component_configure_json(
        &self,
        component: ComponentUid,
        overrides: &BTreeMap<String, ValueInput>,
    ) -> Result<Value, ModelError> {
        self.component_configure_json_in(component, overrides, None)
    }

    /// [`Document::component_configure_json`] in the row `config` of its
    /// source instead of its own when given (mitcad#2695: the Edit Options
    /// dialog's preview of another row); an unknown row is refused with
    /// the rows. Nothing changes.
    pub fn component_configure_json_in(
        &self,
        component: ComponentUid,
        overrides: &BTreeMap<String, ValueInput>,
        config: Option<&str>,
    ) -> Result<Value, ModelError> {
        let name = self.state.assembly.name(component);
        // A library part linked as its bodies in its row (mitcad#5555).
        if let Some(reference) = self
            .linked_library_options(component)
            .or_else(|| self.state.linked_threads_choice(component))
        {
            return self.linked_library_configure(reference, overrides, config);
        }
        // A design linked with its components and options (mitcad#2695).
        if self.state.options_part(component).is_none()
            && let Some(answer) = self.tree_configure_json(component, overrides, config)
        {
            return answer;
        }
        let part = self
            .state
            .options_part(component)
            .ok_or_else(|| invalid(format!("{name} has no options")))?;
        let def = part_def(&self.state, part)?;
        let source = self.state.library_sources.get(def.source).ok_or_else(|| {
            invalid(format!(
                "library source {} is not in the design",
                def.source
            ))
        })?;
        let label = source.label();
        let design = source
            .state()
            .map_err(|e| invalid(format!("{label}: {e}")))?;
        // The row tried, one the source has (mitcad#2695).
        if let Some(row) = config
            && design.configurations.row(row).is_none()
        {
            return Err(invalid(format!(
                "{label} has no configuration {row} (its rows: {})",
                super::library_parts::row_names(&design.configurations)
            )));
        }
        let row = config.or(def.config.as_deref());
        let (mut values, mut pinned) =
            part_options::part_values(&def, &self.state.parameters, part);
        let (tried, tried_bound) = self.trial_values(&design, &label, overrides)?;
        // Its own values that go with the row it would leave (mitcad#6281).
        let given = overrides.keys().cloned().collect();
        let gone = released_values(&self.state, &def, part, source, &given, config.is_some());
        values.retain(|(name, _)| !overrides.contains_key(name) && !gone.contains(name));
        values.extend(tried);
        pinned.retain(|name| !overrides.contains_key(name));
        pinned.extend(tried_bound);
        let mut expressions: BTreeMap<String, String> = self
            .component_options(component)
            .map(|o| o.parameters)
            .unwrap_or_default();
        expressions.retain(|name, _| !gone.contains(name));
        for (option, value) in overrides {
            let text = match value {
                ValueInput::Number(n) => crate::expr::format_number_exact(*n),
                ValueInput::Name(text) => text.clone(),
            };
            expressions.insert(option.clone(), text);
        }
        let build = self
            .state
            .assembly
            .component(component)
            .is_some_and(|c| c.build.is_some());
        let mut answer = part_options::configure_json(
            &design,
            &label,
            row,
            &values,
            &pinned,
            &expressions,
            Some(&naming(
                source,
                build,
                recorded_standard(&self.state, component),
            )),
        )
        .map_err(invalid)?;
        rows_json(&mut answer, &design, row);
        // Its values as written and what is wrong with them (mitcad#2695),
        // as a design linked with options gives them.
        if let Some(options) = self.component_options(component) {
            answer["parameters"] = serde_json::json!(options.parameters);
            answer["error"] = options.error.map_or(Value::Null, Value::from);
        }
        self.show_modeled_threads(&mut answer, component, def.modeled_threads);
        Ok(answer)
    }

    /// A component with options in the parts list (not a BUILD part's,
    /// which `build_list_entry` gives): its library record for the
    /// combination of its options; one with other values than its row sets
    /// marked as changed from that row's part (mitcad#8163).
    #[doc(hidden)]
    pub fn options_list_entry(
        &self,
        component: ComponentUid,
    ) -> Option<crate::build::part_info::ListEntry> {
        let c = self.state.assembly.component(component)?;
        if c.build.is_some() {
            return None;
        }
        let library = c.library.as_ref()?;
        let options = self.component_options(component)?;
        let source = self.state.library_sources.get(options.source)?;
        let record = |combination: &Combination| {
            // A part of a library design of several parts: a row of its own,
            // named after the part (mitcad#2909).
            let mut reference = super::design_parts::with_part(
                record_of(source, combination),
                library.part.as_ref(),
            );
            // Its version as recorded on the component.
            reference.rev.clone_from(&library.rev);
            reference.label.clone_from(&library.label);
            reference
        };
        if let Some((combination, values)) = self.modified_combination(component, &options, source)
        {
            let row = record(&combination);
            return Some(super::modified_parts::modified_entry(row, values, &c.name));
        }
        let reference = record(&options.combination);
        Some(crate::build::part_info::ListEntry {
            designation: reference.designation.clone(),
            part_number: reference.part_number.clone(),
            library: reference,
            modified: None,
        })
    }

    /// Linked library parts with options to another version or row
    /// (`update_library_parts`): each takes the source at the version, its
    /// derived part the row; one undo step, one line per part. Parts
    /// without options are refused here: change them apart.
    pub(super) fn update_options_parts(
        &mut self,
        changes: &[LibraryChange],
    ) -> Result<Vec<String>, ModelError> {
        let mut planned = Vec::with_capacity(changes.len());
        // The lines of what failed in the parts' designs (mitcad#7200).
        let mut failed = Vec::new();
        for change in changes {
            let c = self
                .state
                .assembly
                .component(change.component)
                .ok_or_else(|| invalid(format!("component {} does not exist", change.component)))?;
            let part = self.state.options_part(change.component).ok_or_else(|| {
                invalid(format!(
                    "{} has no options: change the parts with options and the others apart",
                    c.name
                ))
            })?;
            let old = c.library.clone().ok_or_else(|| {
                invalid(format!(
                    "{} is not a part of a library (update_links reads a linked file again)",
                    c.name
                ))
            })?;
            let request = LibraryRequest {
                library: old.library.clone(),
                url: old.url.clone(),
                rev: change.rev.clone().unwrap_or_else(|| old.rev.clone()),
                component: old.component.clone(),
            };
            let read = self
                .library_source(&request)
                .map_err(|e| invalid(format!("{}: {e}", c.name)))?;
            let mut source = LibrarySourceDef::from_library(SourceId(0), &read)
                .map_err(|e| invalid(format!("{}: {e}", c.name)))?;
            source.piping = self.library_piping(&request);
            if let Some(row) = &change.config {
                let design = source
                    .design
                    .state()
                    .map_err(|e| invalid(format!("{}: {e}", c.name)))?;
                if design.configurations.row(row).is_none() {
                    return Err(invalid(format!(
                        "{}: {} has no configuration {row} (its rows: {})",
                        c.name,
                        source.label(),
                        super::library_parts::row_names(&design.configurations)
                    )));
                }
            }
            let mut line = format!("{}:", c.name);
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
            // A row that an option bound to this design's parameters does
            // not allow is refused (mitcad#6281).
            if change.config.is_some() {
                configured_part(&self.state, part, &source, change.config.as_deref())
                    .map_err(|e| invalid(format!("{}: {e}", c.name)))?;
            }
            // A part of a library design of several parts takes its bodies
            // as that version names them (mitcad#2909).
            let bodies = match &old.part {
                Some(own) => Some(super::design_parts::part_bodies(&read, own, &c.name)?),
                None => None,
            };
            // The materials and appearances the source gives its bodies at
            // the version and row (mitcad#1923).
            let own = bodies.as_deref().unwrap_or(&[]);
            let configured = configured_part(&self.state, part, &source, change.config.as_deref());
            // What another reading left there.
            let _ = self.take_failed_features();
            let looks = configured
                .as_ref()
                .map_err(ModelError::clone)
                .and_then(|configured| {
                    self.part_looks(configured, &source, &library_origin(&source), own)
                });
            // What failed there (mitcad#7200, mitcad#7658).
            if let (Ok(configured), false) =
                (&configured, matches!(looks, Err(ModelError::Cancelled)))
            {
                let names = (c.name.as_str(), source.label());
                failed.extend(self.options_failure_lines(names, configured, &read.path, own)?);
            }
            let looks = match looks {
                Ok(looks) => Some(looks),
                Err(ModelError::Cancelled) => return Err(ModelError::Cancelled),
                Err(e) => {
                    line.push_str(&format!(" (its materials cannot be taken: {e})"));
                    None
                }
            };
            let old_per = self.per_occurrence_texts_of(change.component);
            // Its design policy at the version (mitcad#6600).
            let policy = match (&c.link, source.state()) {
                (Some(link), Ok(design)) => {
                    self.policy_to_take(&design, change.component, link, read.rev != old.rev)?
                }
                _ => None,
            };
            planned.push((
                change.component,
                part,
                source,
                change.config.clone(),
                line,
                looks,
                old_per,
                bodies,
                policy,
            ));
        }
        let label = match planned.as_slice() {
            [(uid, ..)] => format!("Update {}", self.state.assembly.name(*uid)),
            _ => "Update Library Components".to_owned(),
        };
        let known = part_sources(&self.result);
        let said = self.link_messages.len();
        let mut lines = self.apply(|state| {
            let mut lines = Vec::with_capacity(planned.len());
            for (component, part, mut source, config, line, looks, old_per, bodies, policy) in
                planned
            {
                state.take_linked_policies(policy);
                source.id = source_id(state, &source);
                state.library_sources.keep(&source);
                let def = part_def(state, part)?;
                let replaced = def.source != source.id;
                let mut input = part_input(state, &def);
                input.source = source.id;
                if let Some(row) = config {
                    // Its own values that go with the row (mitcad#6281).
                    let gone = released_values(state, &def, part, &source, &BTreeSet::new(), true);
                    input.parameters.retain(|name, _| !gone.contains(name));
                    input.config = Some(row);
                }
                if let Some(bodies) = bodies {
                    input.bodies = bodies;
                }
                state.edit_feature(part, &FeatureDef::DerivedPart(input))?;
                let settled = settle_options(state, part)?;
                refresh_record(state, component, &settled.state, &old_per);
                refresh_part_mounts(state, component, part, &settled.state)?;
                if let Some(looks) = &looks {
                    if let Some(bodies) = known.get(&part) {
                        state.record_part_bodies(component, bodies);
                    }
                    if replaced {
                        state.forget_part_bodies(component, &shown_bodies(looks));
                    }
                    state.give_part_looks(component, part, looks);
                }
                lines.push(line);
            }
            lines.extend(failed);
            Ok((label, lines))
        })?;
        // What the edit says of the faces that are gone (mitcad#7934) is
        // among the update's lines.
        lines.extend(
            self.link_messages
                .drain(said.min(self.link_messages.len())..),
        );
        Ok(lines)
    }

    /// Linked designs with options whose files changed (part of
    /// `update_links`, and of `update_link` for the components among `only`,
    /// mitcad#1416): each component, its part, the file read again as a
    /// source, the new digest and what the source gives the part's bodies
    /// (mitcad#1923); a line per file that changed or could not be read. A
    /// link made before mitcad#1921 (`ExternalLink::looks` false) takes
    /// the materials of its file once, even when the file is unchanged, and
    /// one made before mitcad#7659 the grain directions. The
    /// design policies the files give go into `policies` (mitcad#6600: an
    /// unchanged file's for a link that did not take it yet). What failed in
    /// the changed design in the part's row and values is named with the
    /// reason in a line of its own (mitcad#7200); the part itself warns of it
    /// (mitcad#7658). `walk` as for the other linked designs (mitcad#8165,
    /// `link_rebuilds.rs`).
    pub(super) fn options_file_updates(
        &self,
        base: Option<&Path>,
        only: &dyn Fn(ComponentUid) -> bool,
        walk: Option<&LinkWalk>,
        messages: &mut Vec<String>,
        unread_files: &mut Vec<UnreadLinkFile>,
        policies: &mut LinkedPolicies,
    ) -> Result<Vec<OptionsUpdate>, ModelError> {
        let mut updates = Vec::new();
        for c in self
            .state
            .assembly
            .components
            .iter()
            .filter(|c| only(c.uid))
        {
            let (Some(link), None, None) = (&c.link, &c.library, &c.build) else {
                continue;
            };
            let Some(part) = self.state.options_part(c.uid) else {
                continue;
            };
            let before = messages.len();
            let keep = |messages: &[String]| {
                if let Some(walk) = walk {
                    walk.keep(c.uid, &messages[before..]);
                }
            };
            // Only a file in the design's project is read (mitcad#929).
            let resolved = match followed_link(&link.path, base) {
                Ok(resolved) => resolved,
                Err(why) => {
                    messages.push(why.kept_design(&c.name));
                    if let Some(file) = named_file(&link.path, base) {
                        unread_files.extend(UnreadLinkFile::of_last(messages, &file));
                    }
                    keep(messages);
                    continue;
                }
            };
            if let Some(line) = self.link_round_line(walk, c.uid, link, &resolved) {
                messages.push(line);
                keep(messages);
                continue;
            }
            let text = match LinkWalk::read(walk, &resolved) {
                Ok(text) => text,
                Err(e) => {
                    messages.push(format!(
                        "{}: cannot read {} ({e}); it keeps the design saved with the project",
                        c.name, link.path
                    ));
                    unread_files.extend(UnreadLinkFile::of_last(messages, &resolved));
                    keep(messages);
                    continue;
                }
            };
            let digest = digest_now(&link.digest, &text);
            let origin = LookOrigin::Folder(resolved.parent().map(Path::to_path_buf));
            let mut same = digest == link.digest;
            // What it links in turn (mitcad#8165).
            let mut rebuilt = None;
            match self.link_below(walk, c.uid, link, &resolved, same)? {
                LinkBelow::File => {}
                LinkBelow::Read(design) => {
                    same = false;
                    rebuilt = design;
                }
                LinkBelow::Settled(_) => {
                    if !walk.is_some_and(LinkWalk::nested) {
                        messages.extend(self.state.gone_reference_lines(c.uid, link));
                    }
                    continue;
                }
                LinkBelow::Kept(line) => {
                    messages.push(line);
                    keep(messages);
                    continue;
                }
            }
            if same {
                let masses = wants_masses(link, &text);
                if (!link.policy || masses)
                    && let Ok((design, _)) = crate::file::load_state_at(&text, &resolved)
                    && let Some(taken) = self.policy_to_take(&design, c.uid, link, false)?
                {
                    messages.extend(self.state.taken_policy_line(&taken, &link.path));
                    policies.push(taken);
                }
                if !link.looks || wants_grain(link, &text) || masses {
                    // Saved before mitcad#1921: the materials of the source
                    // it keeps, once; or before mitcad#7659: the grain
                    // directions; or before mitcad#8185: which body is
                    // which there, for its mass overrides.
                    let kept = part_def(&self.state, part)
                        .ok()
                        .and_then(|def| self.state.library_sources.get(def.source).cloned());
                    if let Some(source) = kept {
                        let looks = self.update_looks(part, &source, &origin, &c.name, messages)?;
                        if looks.is_some() {
                            messages.extend(taken_line(
                                &c.name,
                                link,
                                given_looks(&looks),
                                &link.path,
                            ));
                            updates.push(OptionsUpdate {
                                component: c.uid,
                                part,
                                source: None,
                                digest,
                                looks,
                                references: None,
                            });
                        }
                    }
                }
                // What its linked sketches no longer have, said again until
                // it is repaired (mitcad#4271, as mitcad#3537).
                messages.extend(self.state.gone_reference_lines(c.uid, link));
                continue;
            }
            let read = match rebuilt {
                Some(design) => Ok(*design),
                None => crate::file::load_state_at(&text, &resolved)
                    .map(|(design, _)| design)
                    .map_err(|e| invalid(e.to_string())),
            };
            let read = read.and_then(|design| {
                let source = file_source(&link.path, &design, &file_stem(&link.path))?;
                Ok((source, self.policy_to_take(&design, c.uid, link, true)?))
            });
            match read {
                Ok((source, policy)) => {
                    messages.push(format!("{} is updated from {}", c.name, link.path));
                    if let Some(walk) = walk {
                        walk.take(c.uid);
                    }
                    policies.extend(policy);
                    // What another reading left there.
                    let _ = self.take_failed_features();
                    let looks = self.update_looks(part, &source, &origin, &c.name, messages)?;
                    let mut failed = Vec::new();
                    // Its sketches and construction geometry read again in
                    // its row and values (mitcad#4271); a part whose values
                    // the changed design's rules refuse fails with the rule
                    // and keeps them as they were.
                    let references = match configured_part(&self.state, part, &source, None) {
                        Ok(configured) => {
                            let read =
                                self.options_reference_update(&self.state, c.uid, &configured);
                            // The part leaves out what its design cannot
                            // build (mitcad#7200). A design that gives its
                            // bodies nothing and brings no sketches was not
                            // evaluated above.
                            if !matches!(read, Err(ModelError::Cancelled)) {
                                failed = self.options_failure_lines(
                                    (c.name.as_str(), source.label()),
                                    &configured,
                                    &link.path,
                                    &[],
                                )?;
                            }
                            match read {
                                Ok(Some((update, lines))) => {
                                    messages.extend(lines);
                                    Some(update)
                                }
                                Ok(None) => None,
                                Err(ModelError::Cancelled) => return Err(ModelError::Cancelled),
                                Err(_) => None,
                            }
                        }
                        Err(_) => None,
                    };
                    messages.extend(failed);
                    updates.push(OptionsUpdate {
                        component: c.uid,
                        part,
                        source: Some(source),
                        digest,
                        looks,
                        references,
                    });
                }
                Err(e) => {
                    messages.push(format!(
                        "{}: {e}; it keeps the design saved with the project",
                        c.name
                    ));
                    unread_files.extend(UnreadLinkFile::of_last(messages, &resolved));
                    keep(messages);
                }
            }
        }
        Ok(updates)
    }

    /// A line for each feature that failed in the design `configured` (the
    /// source `source` of the component `name`, linked with options, in its
    /// row and values, read from `path`, mitcad#7200): of the evaluation
    /// that read it just now, else of one made for them. `only`: the
    /// component's bodies by name when it is one part of a library design of
    /// several parts (mitcad#2909), else empty.
    fn options_failure_lines(
        &self,
        (name, source): (&str, String),
        configured: &DocState,
        path: &str,
        only: &[String],
    ) -> Result<Vec<String>, ModelError> {
        if !self.linked_design_evaluated() {
            self.recompute_linked(configured, path)?;
        }
        let failed = self.take_failed_features().unwrap_or_default();
        Ok(failed
            .iter()
            .filter(|feature| feature.concerns_named(only))
            .map(|feature| feature.failure.line(name, &source))
            .collect())
    }

    /// Library parts with options linked before mitcad#1921 (part of
    /// `update_links`): each takes the materials and appearances of the
    /// source the design keeps for it, once (mitcad#1923); one linked
    /// before mitcad#7659 the grain directions, one before mitcad#8185 the
    /// record of its bodies that the source's mass overrides go by.
    pub(super) fn options_library_look_updates(
        &self,
        messages: &mut Vec<String>,
    ) -> Result<Vec<OptionsUpdate>, ModelError> {
        let mut updates = Vec::new();
        for c in &self.state.assembly.components {
            let (Some(link), Some(library), None) = (&c.link, &c.library, &c.build) else {
                continue;
            };
            let Some(part) = self.state.options_part(c.uid) else {
                continue;
            };
            let Some(source) = part_def(&self.state, part)
                .ok()
                .and_then(|def| self.state.library_sources.get(def.source))
                .filter(|source| {
                    let text = source.design.text().unwrap_or_default();
                    !link.looks || wants_grain(link, text) || wants_masses(link, text)
                })
                .cloned()
            else {
                continue;
            };
            let origin = library_origin(&source);
            let looks = self.update_looks(part, &source, &origin, &c.name, messages)?;
            if looks.is_some() {
                let from = format!("{} {}", library.library, library.version_text());
                messages.extend(taken_line(&c.name, link, given_looks(&looks), &from));
                updates.push(OptionsUpdate {
                    component: c.uid,
                    part,
                    source: None,
                    digest: link.digest.clone(),
                    looks,
                    references: None,
                });
            }
        }
        Ok(updates)
    }

    /// What `source` gives the bodies of the derived part `part` of the
    /// component `name` read again (mitcad#1923); None, with a line, when
    /// that cannot be taken.
    fn update_looks(
        &self,
        part: FeatureUid,
        source: &LibrarySourceDef,
        origin: &LookOrigin,
        name: &str,
        messages: &mut Vec<String>,
    ) -> Result<Option<PartLooks>, ModelError> {
        // A part of a library design of several parts: its own bodies
        // (mitcad#2909).
        let only = part_def(&self.state, part)
            .map(|def| def.bodies)
            .unwrap_or_default();
        match configured_part(&self.state, part, source, None)
            .and_then(|configured| self.part_looks(&configured, source, origin, &only))
        {
            Ok(looks) => Ok(Some(looks)),
            Err(ModelError::Cancelled) => Err(ModelError::Cancelled),
            Err(e) => {
                messages.push(format!(
                    "{name}: its materials cannot be taken from its design ({e}); its bodies \
                     keep theirs"
                ));
                Ok(None)
            }
        }
    }

    /// The folder of the file a component is linked to, when it is
    /// followed (mitcad#1923: where its design's images are).
    pub(super) fn part_folder(&self, component: ComponentUid) -> Option<PathBuf> {
        self.component_link_folder(&self.state, component)
    }

    /// [`Document::part_folder`] of a component of the state `state`.
    fn component_link_folder(&self, state: &DocState, component: ComponentUid) -> Option<PathBuf> {
        let link = state.assembly.component(component)?.link.as_ref()?;
        let base = self.source_directory();
        followed_link(&link.path, base.as_deref())
            .ok()?
            .parent()
            .map(Path::to_path_buf)
    }
}

/// The bodies of its design that what it gives a part's bodies is of;
/// none when that is not known (a design that gives its bodies nothing).
fn shown_bodies(looks: &PartLooks) -> Vec<String> {
    looks
        .iter()
        .flatten()
        .filter_map(|look| look.body.clone())
        .collect()
}

/// Puts the files read again into a state (`update_links`): each part
/// takes its new source, and its link the new digest; its bodies take what
/// the source gives them (mitcad#1923). `known`: which bodies of their
/// sources the parts' bodies are now (mitcad#6301).
pub(super) fn apply_file_updates(
    state: &mut DocState,
    updates: Vec<OptionsUpdate>,
    known: &PartSources,
) -> Result<(), ModelError> {
    for update in updates {
        let OptionsUpdate {
            component,
            part,
            source,
            digest,
            looks,
            references,
        } = update;
        if let Some(references) = references {
            state.apply_reference_update(component, references)?;
        }
        let mut replaced = false;
        if let Some(mut source) = source {
            source.id = source_id(state, &source);
            state.library_sources.keep(&source);
            let def = part_def(state, part)?;
            replaced = def.source != source.id;
            let mut input = part_input(state, &def);
            input.source = source.id;
            state.edit_feature(part, &FeatureDef::DerivedPart(input))?;
            settle_options(state, part)?;
            if let Some(link) = state
                .assembly
                .component_mut(component)
                .and_then(|c| c.link.as_mut())
            {
                link.digest = digest;
            }
            // It has the file; what the design links in turn is recorded
            // after (mitcad#8165).
            state.linked_through.remove(&component);
        }
        if let Some(looks) = &looks {
            if let Some(bodies) = known.get(&part) {
                state.record_part_bodies(component, bodies);
            }
            if replaced {
                state.forget_part_bodies(component, &shown_bodies(looks));
            }
            state.give_part_looks(component, part, looks);
        }
    }
    Ok(())
}

/// The source's rows in a `configure` answer, which a part's edit panel
/// offers (mitcad#1812): their names in the table's order, the part's own
/// row `config` (null for the source's default) and that default; and
/// whether its rows are the only combinations: a part's edit panel offers
/// an open table's options beside its rows (mitcad#1950); and whether
/// the options' values choose the row (mitcad#2691,
/// `Configurations::rows_by_options`).
pub(super) fn rows_json(answer: &mut Value, design: &DocState, config: Option<&str>) {
    let table = &design.configurations;
    answer["rows"] = Value::from(
        table
            .rows
            .iter()
            .map(|row| row.name.clone())
            .collect::<Vec<_>>(),
    );
    answer["config"] = config.map_or(Value::Null, Value::from);
    answer["default_row"] = table
        .default_row()
        .map_or(Value::Null, |row| Value::from(row.name.clone()));
    answer["closed"] = Value::from(table.closed);
    answer["open"] = Value::from(table.open.clone());
    answer["rows_by_options"] = Value::from(table.rows_by_options());
}

/// What looks taken give the part's bodies; nothing when the source gives
/// none or it could not be taken.
fn given_looks(looks: &Option<PartLooks>) -> &[super::linked_looks::SourceLook] {
    looks
        .as_ref()
        .and_then(|looks| looks.as_deref())
        .unwrap_or_default()
}

/// A library part linked as its bodies in its row whose design has options
/// (mitcad#5555, [`LibraryRef::options`]): placed as the library gives it,
/// with no values of its own, it has no derived part, yet its options are
/// there to change. `configure` reads them from its library design in its
/// row; a change replaces it, in every place or in the one occurrence, by
/// the same library part inserted with the values (Replace Component keeps
/// its occurrences and the joints on them), one undo step `Change Options
/// of …`. In every place its name follows its designation as any later
/// change's does (mitcad#7601): one the model gave takes the new one, one
/// the user typed stays.
impl<K: Kernel> Document<K> {
    /// The library reference of such a part; None for any other component
    /// (one with a derived part, a BUILD part, a linked tree with options).
    pub(super) fn linked_library_options(&self, component: ComponentUid) -> Option<&LibraryRef> {
        let state = &self.state;
        if state.options_part(component).is_some() {
            return None;
        }
        let c = state.assembly.component(component)?;
        let tree_options = c
            .link
            .as_ref()
            .and_then(|link| link.tree.as_ref())
            .is_some_and(|tree| tree.options.is_some());
        if c.build.is_some() || tree_options {
            return None;
        }
        c.library.as_ref().filter(|library| library.options)
    }

    /// A component's `modeled_threads` in a `configure` answer (mitcad#6716,
    /// `part_options::configure_json`): its choice `on`, where it offers
    /// one.
    pub(super) fn show_modeled_threads(
        &self,
        answer: &mut Value,
        component: ComponentUid,
        on: bool,
    ) {
        if !self.state.is_library_component(component) {
            answer["modeled_threads"] = Value::Null;
        } else if answer["modeled_threads"].is_boolean() {
            answer["modeled_threads"] = Value::Bool(on);
        }
    }

    /// The `configure` answer of such a part: its library design's options
    /// in its row (`config` instead when given), `overrides` tried; its
    /// own values none (`parameters`), so its row's hold.
    fn linked_library_configure(
        &self,
        reference: &LibraryRef,
        overrides: &BTreeMap<String, ValueInput>,
        config: Option<&str>,
    ) -> Result<Value, ModelError> {
        let request = LibraryRequest {
            library: reference.library.clone(),
            url: reference.url.clone(),
            rev: reference.rev.clone(),
            component: reference.component.clone(),
        };
        let (source, design) = self.library_options_design(&request)?;
        let label = source.name.clone();
        if let Some(row) = config
            && design.configurations.row(row).is_none()
        {
            return Err(invalid(format!(
                "{label} has no configuration {row} (its rows: {})",
                super::library_parts::row_names(&design.configurations)
            )));
        }
        let row = config.or(reference.config.as_deref());
        let (values, pinned) = self.trial_values(&design, &label, overrides)?;
        let expressions: BTreeMap<String, String> = overrides
            .iter()
            .map(|(option, value)| {
                let text = match value {
                    ValueInput::Number(n) => crate::expr::format_number_exact(*n),
                    ValueInput::Name(text) => text.clone(),
                };
                (option.clone(), text)
            })
            .collect();
        let naming = super::library_parts::library_naming(&source, &reference.standard);
        let mut answer = part_options::configure_json(
            &design,
            &label,
            row,
            &values,
            &pinned,
            &expressions,
            Some(&naming),
        )
        .map_err(invalid)?;
        rows_json(&mut answer, &design, row);
        answer["parameters"] = serde_json::json!({});
        answer["error"] = Value::Null;
        Ok(answer)
    }

    /// The `form` answer of such a part: its library design's form in its
    /// row (`config` instead when given), `parameters` tried (None: the
    /// row's value), as the library's form before an insert gives it.
    pub(super) fn linked_library_form(
        &self,
        reference: &LibraryRef,
        parameters: &BTreeMap<String, Option<ValueInput>>,
        config: Option<&str>,
    ) -> Result<super::component_reuse::ComponentForm, ModelError> {
        let part = LibraryPart {
            library: reference.library.clone(),
            url: reference.url.clone(),
            rev: reference.rev.clone(),
            component: reference.component.clone(),
            config: config
                .map(str::to_owned)
                .or_else(|| reference.config.clone()),
            standard: reference.standard.clone(),
            part: reference.part.as_ref().map(|p| p.id.clone()),
        };
        let values: BTreeMap<String, ValueInput> = parameters
            .iter()
            .filter_map(|(option, value)| value.clone().map(|value| (option.clone(), value)))
            .collect();
        let mut form = self.library_form(&part, &values)?;
        // A component's form, not a record for an insert.
        form.library = None;
        Ok(form)
    }

    /// `set_component_parameters` of such a part: the same library part in
    /// the values (and the row) given, in its place.
    fn set_linked_library_options(
        &mut self,
        change: &OptionsChange,
        reference: &LibraryRef,
    ) -> Result<OptionsChanged, ModelError> {
        let component = change.component;
        let name = self.state.assembly.name(component);
        if change.is_empty() {
            return Err(invalid("set_component_parameters: nothing to change"));
        }
        if change.parameters.is_empty()
            && change.config.is_none()
            && change.modeled_threads == Some(false)
        {
            return Err(invalid(format!("the threads of {name} are not modeled")));
        }
        let occurrence = match change.occurrence {
            // Another component's is refused (mitcad#7608): the replacement
            // would take that component's place.
            Some(occurrence) => self.own_occurrence(component, occurrence)?.uid,
            None => self
                .state
                .assembly
                .occurrences_of(component)
                .map(|o| o.uid)
                .next()
                .ok_or_else(|| invalid(format!("{name} is not placed")))?,
        };
        // The only occurrence is the whole component, as for a component
        // with options (`set_occurrence_options`): it keeps a name the user
        // typed, and the old component goes.
        let whole = change.occurrence.is_none()
            || self
                .state
                .assembly
                .occurrences_of(component)
                .map(|o| o.uid)
                .eq([occurrence]);
        let config = change.config.clone().or_else(|| reference.config.clone());
        let with = self.remade(component, config.as_deref())?;
        let parameters: BTreeMap<String, ValueInput> = change
            .parameters
            .iter()
            .filter_map(|(option, value)| value.clone().map(|value| (option.clone(), value)))
            .collect();
        let replace = super::ReplaceOptions {
            occurrence,
            own_values: false,
            all: whole,
            with,
            base: None,
            name: None,
            parameters: Some(parameters),
            config: None,
            modeled_threads: change.modeled_threads == Some(true),
        };
        let depth = self.undo_depth();
        let replaced = self.replace_own_options(&replace, Some(&reference.designation))?;
        self.merge_undo(depth, &format!("Change Options of {name}"));
        let new = replaced.component;
        let part = self
            .component_options(new)
            .map(|o| o.part)
            .ok_or_else(|| invalid(format!("{} has no options", self.state.assembly.name(new))))?;
        Ok(OptionsChanged {
            component: new,
            part,
            moves: Vec::new(),
            broken: None,
            occurrence: change.occurrence,
            reused: false,
            removed: (change.occurrence.is_some() && replaced.removed).then_some(component),
        })
    }
}

/// Whether a source design has options to choose (mitcad#2865): a
/// configuration option (with the rows of its table) or a published
/// parameter (a field of its form). A library component of such a design
/// linked in its row keeps them to change (mitcad#5555,
/// [`LibraryRef::options`]).
pub(super) fn design_has_options(design: &DocState) -> bool {
    if !design.configurations.options.is_empty() {
        return true;
    }
    let form = design.form();
    !form.fields.is_empty() || !form.sections.is_empty()
}

/// A file's name without its extension, for a component's name.
pub(super) fn file_stem(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Inserted")
        .to_owned()
}

/// The values a trial gives a component's parameters, and the names of
/// those bound to the design's parameters.
pub(super) type TrialValues = (Vec<(String, PartValue)>, BTreeSet<String>);

/// The values `parameters` give a source's design `design` (named `label`
/// in messages), evaluated in the parameters `params` of the design that
/// inserts it, and the names of those bound to them.
pub(super) fn trial_values_in(
    params: &Parameters,
    design: &DocState,
    label: &str,
    parameters: &BTreeMap<String, ValueInput>,
) -> Result<TrialValues, ModelError> {
    let mut values = Vec::with_capacity(parameters.len());
    let mut pinned = BTreeSet::new();
    for (name, input) in parameters {
        let param = design
            .parameters
            .find(name)
            .and_then(|id| design.parameters.get(id))
            .ok_or_else(|| invalid(format!("{label} has no parameter {name}")))?;
        if param.kind() != ParamKind::User {
            return Err(invalid(format!(
                "{name} of {label} is not a user parameter: a component's options are its \
                 source's user parameters"
            )));
        }
        let (value, bound) = match input {
            ValueInput::Number(number) => (PartValue::Number(*number), false),
            ValueInput::Name(text) => {
                let expression = split_named(text)
                    .map_or(text.as_str(), |(_, rest)| rest)
                    .trim();
                let mut trial = params.clone();
                let id = match params.find(expression) {
                    Some(id) => id,
                    None => {
                        let unit = param.unit();
                        let unit = if !unit.is_text() && unit.dims() == Unit::MM.dims() {
                            Unit::of_length(params.context().default_length_unit)
                        } else {
                            unit
                        };
                        trial
                            .add_dimension(expression, unit, "", None)
                            .map_err(|e| invalid(format!("{name}: {e}")))?
                    }
                };
                let value = match trial.text(id) {
                    Some(text) => PartValue::Text(text.to_owned()),
                    None => PartValue::Number(trial.value(id).unwrap_or(f64::NAN)),
                };
                (
                    value,
                    !Expr::parse(expression).is_ok_and(|e| e.is_constant()),
                )
            }
        };
        if bound {
            pinned.insert(name.clone());
        }
        values.push((name.clone(), value));
    }
    Ok((values, pinned))
}
