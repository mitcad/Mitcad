// SPDX-License-Identifier: MIT
//! What the BUILD rules read of placed parts: every part, its bodies' box,
//! the BUILD host and the paths from it, library source updates and the
//! appearance a part inherits. A single part's record, derived part,
//! source, metadata, mount frames and length (`PartInfo`) and its
//! designation and part number are read in the model
//! (`mitcad_model::internal::build`) and re-exported here.

use std::collections::{BTreeMap, BTreeSet};

use crate::{LibrarySourceDef, SourceId};
use mitcad_model::expr::{Expr, Unit};
use mitcad_model::features::{FeatureDef, ValueInput};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::{BoundingBox, Kernel};
use mitcad_model::parameters::{ParamId, Parameters};
use mitcad_model::part_options::{self, ConfiguredSource, PartValue};
use mitcad_model::topo::FaceName;
use mitcad_model::transform::Transform;
use mitcad_model::{DocState, Document, ModelError};

// What BUILD reads of a placed part (`Document::part_info`) and what a
// list gives it are in the model, which the parts list and the
// properties use (mitcad#777).
pub use mitcad_model::internal::build::{
    PartInfo, chosen_standard, designation, has_text_options, part_number, part_option_values,
    typed_section,
};

/// The document's BUILD methods of this block, as an extension trait
/// (mitcad#777): BUILD planning lives in a crate above the model.
pub trait PartsBuild<K: Kernel> {
    /// Every BUILD part, in the order the components were made.
    fn build_parts_info(&self) -> Vec<PartInfo>;

    /// The box of a part's bodies at the marker, in its coordinates.
    fn part_bounds(&self, component: ComponentUid) -> Option<BoundingBox>;

    /// The component BUILD places parts in (mitcad#394): the active one
    /// when its policy takes components, else the nearest one up from it
    /// that takes them and can be edited, as the design policy puts a new
    /// component beside a part ("goes beside it", mitcad#292). In a new
    /// design that is its active Component1 itself, which takes components
    /// (mitcad#421). The active component when
    /// none up takes components.
    fn build_host(&self) -> ComponentUid;

    /// The path of a component from the BUILD host
    /// ([`Document::build_host`]): its placement there is the path's.
    fn placed_in_host(&self, component: ComponentUid) -> Option<Vec<OccurrenceUid>>;

    /// The BUILD host's placement in the design.
    fn host_placement(&self) -> Transform;

    /// The BUILD host's first path from the design's root, the one
    /// [`Self::host_placement`] places it by; empty for the root.
    fn build_host_path(&self) -> Vec<OccurrenceUid>;
}

impl<K: Kernel> PartsBuild<K> for Document<K> {
    fn build_parts_info(&self) -> Vec<PartInfo> {
        self.state()
            .assembly
            .components
            .iter()
            .filter_map(|c| self.part_info(c.uid))
            .collect()
    }

    fn part_bounds(&self, component: ComponentUid) -> Option<BoundingBox> {
        let mut all: Option<BoundingBox> = None;
        for body in self.component_bodies(component) {
            let shape = self.body_shape(body)?;
            let Ok(Some(b)) = self.kernel().bounding_box(shape) else {
                continue;
            };
            all = Some(match all {
                Some(a) => a.union(&b),
                None => b,
            });
        }
        all
    }

    fn build_host(&self) -> ComponentUid {
        // A timber frame's own component while it drives its fasteners
        // (mitcad#522).
        if let Some(host) = self
            .build_host_override()
            .filter(|c| self.assembly().exists(*c))
        {
            return host;
        }
        let a = self.assembly();
        let active = a.active;
        if a.policy(active).components {
            return active;
        }
        let Ok(path) = mitcad_model::internal::links::first_path(a, active, None) else {
            return active;
        };
        (0..path.len())
            .rev()
            .find_map(|i| {
                let parent = a.occurrence(path[i])?.parent;
                (a.policy(parent).components && self.state().editable(parent).is_ok())
                    .then_some(parent)
            })
            .unwrap_or(active)
    }

    fn placed_in_host(&self, component: ComponentUid) -> Option<Vec<OccurrenceUid>> {
        let a = self.assembly();
        let host = self.build_host();
        let mut found = None;
        let mut todo: Vec<(ComponentUid, Vec<OccurrenceUid>)> = vec![(host, Vec::new())];
        while let Some((c, path)) = todo.pop() {
            if c == component && !path.is_empty() {
                found = Some(path);
                break;
            }
            if path.len() > 32 {
                continue;
            }
            for o in a.children(c) {
                let mut next = path.clone();
                next.push(o.uid);
                todo.push((o.component, next));
            }
        }
        found
    }

    fn host_placement(&self) -> Transform {
        let a = self.assembly();
        let host = self.build_host();
        if host.is_root() {
            return Transform::IDENTITY;
        }
        a.paths_to(host)
            .first()
            .map_or(Transform::IDENTITY, |path| self.path_transform(path))
    }

    fn build_host_path(&self) -> Vec<OccurrenceUid> {
        self.assembly()
            .paths_to(self.build_host())
            .into_iter()
            .next()
            .unwrap_or_default()
    }
}

/// A definition in command form, its values by their parameters' names.
pub(crate) fn as_input(def: &FeatureDef, params: &Parameters) -> FeatureDef<ValueInput> {
    def.map_params(&mut |_, id: &ParamId| Ok::<_, ()>(ValueInput::Name(params.name(*id))))
        .expect("names never fail")
}

/// The source's state in a row with values set, as the derived part makes
/// it (for frames and sizes before the part exists).
pub fn source_state(
    source: &LibrarySourceDef,
    config: Option<&str>,
    values: &[(String, PartValue)],
) -> Result<DocState, String> {
    mitcad_model::internal::features::configured(source, config, values)
}

/// The chosen options evaluated in the parent document. Text and
/// non-length numeric units follow the source, as derived-part slots do;
/// lengths retain BUILD's millimetre fallback for bare expressions.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceOptionValues {
    pub values: Vec<(String, PartValue)>,
    pub pinned: BTreeSet<String>,
}

impl SourceOptionValues {
    /// The values after the shared cascade, including options it moved.
    /// Validate before caching so the same numbers from a bound request
    /// cannot reuse a constant request that the cascade repaired.
    pub fn normalized(
        &self,
        configured: &ConfiguredSource,
    ) -> Result<Vec<(String, PartValue)>, String> {
        let names: BTreeSet<_> = self
            .values
            .iter()
            .map(|(name, _)| name)
            .chain(configured.moves.iter().map(|m| &m.option))
            .collect();
        let params = &configured.state.parameters;
        names
            .into_iter()
            .map(|name| {
                let id = params
                    .find(name)
                    .ok_or_else(|| format!("there is no parameter {name}"))?;
                let value = match params.text(id) {
                    Some(text) => PartValue::Text(text.to_owned()),
                    None => PartValue::Number(
                        params
                            .value(id)
                            .filter(|n| n.is_finite())
                            .ok_or_else(|| format!("{name}: not a finite value"))?,
                    ),
                };
                Ok((name.clone(), value))
            })
            .collect()
    }
}

/// Reads expressions and records only parent-bound values as pinned,
/// matching a committed derived part's constant/bound distinction.
pub fn source_option_values<K: Kernel>(
    doc: &Document<K>,
    source: &LibrarySourceDef,
    values: &BTreeMap<String, ValueInput>,
) -> Result<SourceOptionValues, ModelError> {
    let design = source.design.state().map_err(ModelError::Invalid)?;
    let params = doc.parameters();
    let mut pinned = BTreeSet::new();
    let values = values
        .iter()
        .map(|(name, value)| {
            let parameter = design
                .parameters
                .find(name)
                .and_then(|id| design.parameters.get(id))
                .ok_or_else(|| ModelError::Invalid(format!("there is no parameter {name}")))?;
            let source_unit = parameter.unit();
            let unit = if !source_unit.is_text() && source_unit.dims() == Unit::MM.dims() {
                Unit::MM
            } else {
                source_unit
            };
            if let ValueInput::Name(text) = value {
                let expression = mitcad_model::internal::values::split_named(text)
                    .map_or(text.as_str(), |(_, e)| e);
                let parsed = Expr::parse(expression)
                    .map_err(|e| ModelError::Invalid(format!("“{text}”: {e}")))?;
                if !parsed.is_constant() {
                    pinned.insert(name.clone());
                }
            }
            let evaluated = match value {
                ValueInput::Name(text) if unit.is_text() => {
                    let expression = mitcad_model::internal::values::split_named(text)
                        .map_or(text.as_str(), |(_, e)| e);
                    let parsed = Expr::parse(expression)
                        .map_err(|e| ModelError::Invalid(format!("“{text}”: {e}")))?;
                    let text = parsed
                        .eval_text(params.table(), &params.context())
                        .map_err(|e| ModelError::Invalid(format!("“{text}”: {e}")))?;
                    PartValue::Text(text)
                }
                _ => PartValue::Number(mitcad_model::internal::build::value_in(doc, value, unit)?),
            };
            Ok((name.clone(), evaluated))
        })
        .collect::<Result<_, ModelError>>()?;
    Ok(SourceOptionValues { values, pinned })
}

/// Whether a value a command gives is a constant (not bound to the
/// design's parameters).
fn is_constant(value: &ValueInput) -> bool {
    match value {
        ValueInput::Number(_) => true,
        ValueInput::Name(text) => {
            let expression =
                mitcad_model::internal::values::split_named(text).map_or(text.as_str(), |(_, e)| e);
            Expr::parse(expression).is_ok_and(|e| e.is_constant())
        }
    }
}

/// The row that the option values `values` choose in a closed table of the
/// source (mitcad#6281: a Size given in a part's `parameters`): the source
/// is used in that row, with the row's metadata, as when it is named by
/// `config`. Values that no row has together, or that contradict the row,
/// are refused with the option's name. Nothing for values that choose no
/// row.
pub(crate) fn take_chosen_row<K: Kernel>(
    doc: &Document<K>,
    source: &mut crate::place::SourceUse,
    values: &BTreeMap<String, ValueInput>,
) -> Result<(), ModelError> {
    let design = source.def.design.state().map_err(ModelError::Invalid)?;
    let table = &design.configurations;
    if !values.keys().any(|name| table.is_row_option(name)) {
        return Ok(());
    }
    let label = source.def.label();
    let at = |e: String| ModelError::Invalid(format!("{label}: {e}"));
    let chosen = source_option_values(doc, &source.def, values)?;
    let configured = part_options::configure(
        &source.def,
        source.config.as_deref(),
        &chosen.values,
        &chosen.pinned,
    )
    .map_err(at)?;
    let given = values.keys().cloned().collect();
    let length = part_options::length_parameter(source.def.build.as_ref());
    part_options::check_given(&label, &configured, &given, length.as_deref())
        .map_err(ModelError::Invalid)?;
    let row = matching_row(&configured);
    if row.is_some() && row != source.config {
        if let Some(build) = &source.def.build {
            source.meta = crate::BuildMeta::read_row(build, row.as_deref()).map_err(at)?;
        }
        source.config = row;
    }
    Ok(())
}

/// The name of the row a configured source's options have.
fn matching_row(configured: &ConfiguredSource) -> Option<String> {
    let state = &configured.state;
    state
        .configurations
        .matching_row(&state.parameters)
        .map(|row| row.name.clone())
}

/// What a change of a part's row or options does to it (`build_edit`'s
/// `config` and `parameters`, mitcad#6281): the row it is then made in
/// (None: it stays), and its own values that the row sets now, which go.
#[derive(Debug, Clone, Default)]
pub(crate) struct ChosenRow {
    pub row: Option<String>,
    pub gone: BTreeSet<String>,
}

/// The row that `config` and the option values `given` choose for the part
/// `info`: as `take_chosen_row` checks them, with the part's other values.
pub(crate) fn edited_row<K: Kernel>(
    doc: &Document<K>,
    info: &PartInfo,
    config: Option<&str>,
    given: &BTreeMap<String, ValueInput>,
) -> Result<ChosenRow, ModelError> {
    let named = ChosenRow {
        row: config.map(str::to_owned),
        gone: BTreeSet::new(),
    };
    let (Some(source), Some(def), Some(part)) = (&info.source, &info.def, info.part) else {
        return Ok(named);
    };
    let design = source.design.state().map_err(ModelError::Invalid)?;
    let table = &design.configurations;
    let chooses = given.keys().any(|name| table.is_row_option(name));
    if !table.options.iter().any(|name| table.is_row_option(name)) || (config.is_none() && !chooses)
    {
        return Ok(named);
    }
    let label = source.label();
    let names: BTreeSet<String> = given.keys().cloned().collect();
    let gone = row_values(doc.state(), part, &names, config.is_some());
    let (mut values, mut pinned) = part_options::part_values(def, doc.parameters(), part);
    values.retain(|(name, _)| !names.contains(name) && !gone.contains(name));
    pinned.retain(|name| !names.contains(name));
    let kept = pinned.clone();
    let tried = source_option_values(doc, source, given)?;
    values.extend(tried.values);
    pinned.extend(tried.pinned);
    let start = config.or(def.config.as_deref());
    let configured = part_options::configure(source, start, &values, &pinned)
        .map_err(|e| ModelError::Invalid(format!("{label}: {e}")))?;
    let length = part_options::length_parameter(source.build.as_ref());
    part_options::check_given(&label, &configured, &names, length.as_deref())
        .map_err(ModelError::Invalid)?;
    if let Some(row) = config {
        part_options::check_row(&label, &configured, row, &kept).map_err(ModelError::Invalid)?;
    }
    Ok(ChosenRow {
        row: matching_row(&configured).or(named.row),
        gone,
    })
}

/// Whether the option values `given` choose the row of the BUILD part
/// `component` in its source's closed table.
pub(crate) fn chooses_row<K: Kernel>(
    doc: &Document<K>,
    component: ComponentUid,
    given: &BTreeMap<String, ValueInput>,
) -> bool {
    if given.is_empty() {
        return false;
    }
    let state = doc.state();
    state
        .assembly
        .component(component)
        .and_then(|c| c.build.as_ref()?.source)
        .and_then(|id| state.library_sources.get(id))
        .and_then(|source| source.design.state().ok())
        .is_some_and(|design| {
            given
                .keys()
                .any(|name| design.configurations.is_row_option(name))
        })
}

/// The constants of the part `part` that go with the row it leaves
/// (`part_options::released`): the options `given` choose another, or it
/// is chosen by its name (`named`).
pub(crate) fn row_values(
    state: &DocState,
    part: FeatureUid,
    given: &BTreeSet<String>,
    named: bool,
) -> BTreeSet<String> {
    let Some(FeatureDef::DerivedPart(def)) = state.entry(part).map(|e| &e.def) else {
        return BTreeSet::new();
    };
    let Some(source) = state.library_sources.get(def.source) else {
        return BTreeSet::new();
    };
    let Ok(design) = source.design.state() else {
        return BTreeSet::new();
    };
    let own = def
        .parameters
        .iter()
        .filter(|(_, id)| !part_options::is_bound(&state.parameters, **id, part))
        .map(|(name, _)| name.as_str());
    let length = part_options::length_parameter(source.build.as_ref());
    part_options::released(&design.configurations, own, given, named, length.as_deref())
}

/// Gives a placement kept to be made anew (a set's, a member's by two
/// points) what a `build_edit` names: the row `config` and the values
/// `given` (mitcad#6281). Its constants that go with the row it leaves
/// are the new row's, and a row that an option bound to the design's
/// parameters does not allow is refused.
pub(crate) fn rebase_row<K: Kernel>(
    doc: &Document<K>,
    base: &mut crate::PlaceInput,
    config: Option<&str>,
    given: &BTreeMap<String, ValueInput>,
) -> Result<(), ModelError> {
    if let Some(row) = config {
        base.part.config = Some(row.to_owned());
    }
    let source = base
        .part
        .source
        .and_then(|id| doc.state().library_sources.get(id));
    if let Some(source) = source {
        let design = source.design.state().map_err(ModelError::Invalid)?;
        let table = &design.configurations;
        let length = part_options::length_parameter(source.build.as_ref());
        let names: BTreeSet<String> = given.keys().cloned().collect();
        for values in [&mut base.part.parameters, &mut base.parameters] {
            let own = values
                .iter()
                .filter(|(_, value)| is_constant(value))
                .map(|(name, _)| name.as_str());
            let gone =
                part_options::released(table, own, &names, config.is_some(), length.as_deref());
            values.retain(|name, _| !gone.contains(name) && !names.contains(name));
        }
        let mut values = base.part.parameters.clone();
        values.extend(base.parameters.clone());
        if let Some(row) = config
            && table.row(row).is_some()
            && values.keys().any(|name| table.is_row_option(name))
        {
            let label = source.label();
            let tried = source_option_values(doc, source, &values)?;
            let configured =
                part_options::configure(source, Some(row), &tried.values, &tried.pinned)
                    .map_err(|e| ModelError::Invalid(format!("{label}: {e}")))?;
            part_options::check_row(&label, &configured, row, &tried.pinned)
                .map_err(ModelError::Invalid)?;
        }
    }
    base.parameters.extend(given.clone());
    Ok(())
}

/// Gives the kept placement `base` of the part `info` the row the part is
/// in now, which an edit may have chosen since (mitcad#6281), and the row
/// options and columns it has bound to the design's parameters.
pub(crate) fn follow_part_row<K: Kernel>(
    doc: &Document<K>,
    base: &mut crate::PlaceInput,
    info: &PartInfo,
) -> Result<(), ModelError> {
    let (Some(source), Some(def), Some(part)) = (&info.source, &info.def, info.part) else {
        return Ok(());
    };
    let design = source.design.state().map_err(ModelError::Invalid)?;
    let table = &design.configurations;
    let length = part_options::length_parameter(source.build.as_ref());
    let of_row = |name: &str| {
        Some(name) != length.as_deref() && (table.is_row_option(name) || table.is_row_column(name))
    };
    base.part.config = info.config();
    base.part.parameters.retain(|name, _| !of_row(name));
    base.parameters.retain(|name, _| !of_row(name));
    let params = doc.parameters();
    for (name, id) in &def.parameters {
        if of_row(name)
            && part_options::is_bound(params, *id, part)
            && let Some(own) = params.get(*id)
        {
            // One of the design's by its name, the part's own by what it
            // follows.
            let value = if params.owner(*id) == Some(part) {
                own.expression().to_owned()
            } else {
                params.name(*id)
            };
            base.parameters
                .insert(name.clone(), ValueInput::Name(value));
        }
    }
    Ok(())
}

/// The source for planning or preview, using the same cascade and bound
/// value refusal as a committed derived part. Constants may be repaired.
pub fn source_state_with_options(
    source: &LibrarySourceDef,
    config: Option<&str>,
    values: &SourceOptionValues,
) -> Result<ConfiguredSource, String> {
    let configured =
        mitcad_model::part_options::configure(source, config, &values.values, &values.pinned)?;
    if let Some(broken) = &configured.broken {
        return Err(broken.text.clone());
    }
    Ok(configured)
}

/// The source's default value of a parameter, in its row.
pub(crate) fn default_value(
    source: &LibrarySourceDef,
    config: Option<&str>,
    name: &str,
) -> Option<f64> {
    let state = source_state(source, config, &[]).ok()?;
    let id = state.parameters.find(name)?;
    state.parameters.value(id)
}

/// The source of an id, or why there is none.
pub(crate) fn source_of(state: &DocState, id: SourceId) -> Result<LibrarySourceDef, String> {
    state
        .library_sources
        .get(id)
        .cloned()
        .ok_or_else(|| format!("library source {id} is not in the design"))
}

/// The document's BUILD methods of this block, as an extension trait
/// (mitcad#777): BUILD planning lives in a crate above the model.
pub trait LibraryPartsBuild<K: Kernel> {
    /// Moves library sources to other versions (`update_library_parts` with
    /// `source`), as one undo step: each takes that version's design and
    /// `build`, and every derived part made from it recomputes. Returns one
    /// line per source.
    fn update_library_sources(
        &mut self,
        changes: &[(SourceId, Option<String>)],
    ) -> Result<Vec<String>, mitcad_model::ModelError>;
}

impl<K: Kernel> LibraryPartsBuild<K> for Document<K> {
    fn update_library_sources(
        &mut self,
        changes: &[(SourceId, Option<String>)],
    ) -> Result<Vec<String>, mitcad_model::ModelError> {
        use crate::place::refuse;
        if changes.is_empty() {
            return Err(refuse("no library sources to change"));
        }
        let resolver = self
            .link_resolver()
            .ok_or_else(|| refuse("no component libraries are set up here"))?;
        let mut planned = Vec::new();
        for (id, rev) in changes {
            let old = source_of(self.state(), *id).map_err(refuse)?;
            // A sketch's section (mitcad#5762) follows its sketch.
            if old.section.is_some() {
                return Err(refuse(format!(
                    "{} is a section of a sketch of this design: it follows its sketch, not a \
                     library",
                    old.label()
                )));
            }
            let read = resolver
                .library_source(&mitcad_model::library::LibraryRequest {
                    library: old.library.library.clone(),
                    url: old.library.url.clone(),
                    rev: rev.clone().unwrap_or_else(|| old.library.rev.clone()),
                    component: old.library.component.clone(),
                })
                .map_err(|e| refuse(format!("{}: {e}", old.label())))?;
            let new = LibrarySourceDef::from_library(*id, &read).map_err(refuse)?;
            let line = if new.library.rev == old.library.rev && new.design == old.design {
                format!("{}: unchanged", old.label())
            } else {
                format!(
                    "{}: version {} -> {}",
                    old.label(),
                    old.library.version_text(),
                    new.library.version_text()
                )
            };
            planned.push((new, line));
        }
        let label = match planned.as_slice() {
            [(new, _)] => {
                let version = if new.library.label.is_empty() {
                    new.library.rev.chars().take(7).collect()
                } else {
                    new.library.label.clone()
                };
                format!("Update {} to {version}", new.label())
            }
            _ => "Update Library Components".to_owned(),
        };
        let lines: Vec<String> = planned.iter().map(|(_, l)| l.clone()).collect();
        self.apply(|state| {
            for (new, _) in planned {
                if let Some(source) = state.library_sources.get_mut(new.id) {
                    *source = new;
                }
            }
            Ok((label, lines))
        })
    }
}

/// Gives a derived part's bodies their source's appearance and material
/// (mitcad#478: a timber member shows its wood; mitcad#1817: and is made
/// of it), for a part whose library block names a `material`: when the
/// source's bodies that set an appearance all set the same, every body the
/// part makes takes it (the first `count`, at least one), and a document
/// appearance of the source is copied into the design when it has none of
/// that id. The material is the library's
/// (`DocState::library_part_material`): the one the source's bodies all
/// name, else the block's species or product with its density. A source
/// that binds its bodies' looks to its parameters gives them by body in
/// the part's combination, as an inserted component's
/// (`Document::apply`, `document/build_looks.rs`; mitcad#6280).
pub(crate) fn inherit_appearance(
    state: &mut DocState,
    part: FeatureUid,
    source: &LibrarySourceDef,
) {
    if source.design.state().is_ok_and(|d| d.binds_looks()) {
        return;
    }
    // Only parts whose library block names a material (timber, sheets,
    // their metal parts): slot profiles look as they did.
    if source
        .build
        .as_ref()
        .is_none_or(|b| b.get("material").is_none())
    {
        return;
    }
    let Ok(design) = source.design.state() else {
        return;
    };
    let shown: Vec<&mitcad_model::BodyAttributes> = design
        .body_attributes
        .values()
        .filter(|a| a.visible)
        .collect();
    let same = |pick: &dyn Fn(&mitcad_model::BodyAttributes) -> Option<String>| {
        let values: Vec<String> = shown.iter().filter_map(|a| pick(a)).collect();
        match values.first() {
            Some(first) if values.iter().all(|v| v == first) => Some(first.clone()),
            _ => None,
        }
    };
    let appearance = same(&|a| a.appearance.clone());
    // The ends' look (mitcad#484: a timber member's end grain): the
    // appearance the source's bodies give the caps of their extrusion
    // (`<F>:start(...)`, `<F>:end(...)`, the faces at z = 0 and L), when
    // they give one, goes to the part's end faces, cut or not.
    let caps: BTreeSet<&String> = shown
        .iter()
        .flat_map(|a| a.face_appearances.iter())
        .filter(|(face, _)| {
            face.parse::<FaceName>()
                .is_ok_and(|name| name.role == "start" || name.role == "end")
        })
        .map(|(_, id)| id)
        .collect();
    let ends = match (caps.len(), source.build.as_ref()) {
        (1, Some(build)) if build.get("length").is_some() => caps.first().map(|id| (*id).clone()),
        _ => None,
    };
    for id in appearance.iter().chain(ends.iter()) {
        if mitcad_model::appearance::library_appearance(id).is_none()
            && !state.appearances.iter().any(|a| &a.id == id)
            && let Some(own) = design.appearances.iter().find(|a| &a.id == id)
        {
            state.appearances.push(own.clone());
        }
    }
    // After the appearances: a material the block makes offers the
    // part's look (mitcad#1817).
    let material = state.library_part_material(part, source);
    if appearance.is_none() && material.is_none() && ends.is_none() {
        return;
    }
    let count = shown.len().max(1);
    for i in 0..count {
        let entry = state
            .body_attributes
            .entry(mitcad_model::ids::BodyUid::new(part, i as u32))
            .or_default();
        if entry.appearance.is_none() {
            entry.appearance = appearance.clone();
        }
        if entry.material.is_none() && entry.material_expr.is_none() {
            entry.material = material.clone();
        }
        if let Some(id) = &ends {
            for end in ["end_a", "end_b"] {
                entry
                    .face_appearances
                    .entry(FaceName::new(part, end, None).to_string())
                    .or_insert_with(|| id.clone());
            }
        }
    }
}
