// SPDX-License-Identifier: MIT
//! The user parameters of linked skeleton designs (mitcad#6566, cloud
//! report #2431): a design linked for its sketches and construction
//! geometry (`link_references.rs`, with bodies or without) gives its user
//! parameters to the design that links it, so that one set of values
//! drives every design made around the skeleton.
//!
//! Each comes in as a parameter of the kind [`ParamKind::Linked`], with
//! its value, unit and comment there, and is used by name as this design's
//! own are; nothing here changes, renames or deletes it. Its expression is
//! its value written out, so that this design opens and builds without the
//! skeleton's file. A model parameter (`d1`) stays behind; a parameter the
//! skeleton itself follows from a skeleton it links comes along, as one of
//! its own.
//!
//! [`DocState::linked_parameters`] records what each follows. Reading the
//! skeleton again (opening this design, Update Link, Update All Links,
//! Edit in Place) gives them their values, units, comments and groups in
//! the same step as its geometry:
//!
//! - A parameter follows the skeleton's of its number there (a parameter's
//!   id, which the skeleton's file keeps and gives to no other one, also
//!   after an undo there, `parameter_numbers.rs`) that measures the same kind
//!   of thing. One of another name was renamed: this design's expressions take
//!   the new name, as after a rename here, also when the old name is another
//!   parameter's there now (mitcad#6874). The renames of one read are taken
//!   together ([`rename_steps`]), so that two can swap their names.
//! - Where the skeleton no longer has that number, or it measures another
//!   kind of thing, the parameter follows the skeleton's of the name it had
//!   there.
//! - The name comes first only when the skeleton's numbers are not those of
//!   the last read ([`ReadParameters::numbered_anew`]): another design is in
//!   the file's place (made again; it was created at another time), whose
//!   numbers say nothing of the earlier one's, or a MitCad from before
//!   mitcad#6566 saved the file, which numbers its parameters by their
//!   places, and one before them was deleted.
//! - One the skeleton no longer has goes when nothing here uses it; else
//!   it stays with its last value, marked `gone`, and each read of the
//!   links says so.
//! - A value that something here refuses (a strict limit, a division by
//!   zero, a unit of another kind where it is used) leaves the last one,
//!   with a line; the skeleton is read for it again next time.
//!
//! A name this design or another linked skeleton has already is prefixed
//! with the linked component's (`Common_Width`), with a line; the name
//! then stays, also when the other goes.
//!
//! When the link goes (its component deleted or replaced, linked with
//! options or with chosen parts, converted to features), each of its
//! parameters that this design uses becomes a user parameter of its own
//! with its last value, with a line, and the others go
//! ([`DocState::settle_linked_parameters`], after every edit). Replace
//! Component hands them to the replacement's parameters of the same name
//! first ([`DocState::hand_over_parameters`]).
//!
//! A link made before mitcad#6566 takes them from its unchanged file when
//! its design is opened or its links are updated
//! ([`crate::assembly::LinkReferences::parameters`]).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::{ComponentCopy, DocState, Document, ModelError, configurations, invalid};
use crate::expr::{
    ParamKind, ParamSpec, Unit, is_reserved_name, text_literal, value_to_expression,
};
use crate::ids::ComponentUid;
use crate::kernel::Kernel;
use crate::notice::FeatureError;
use crate::parameters::{ParamId, Parameter, Parameters};

/// What a linked skeleton's parameter follows (mitcad#6566), as the design
/// and its file keep it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkedParameter {
    /// The linked component whose design gives it.
    pub component: ComponentUid,
    /// Its number in that design, kept through renames there.
    pub source: u32,
    /// When that design was created, as its statistics said when it was last
    /// read (mitcad#6874): the number is of that design, not of another one
    /// put in its file's place. None while not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<String>,
    /// Its name there when it was last read.
    pub name: String,
    /// Its parameter group there; empty for none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    /// That design no longer has it, and this one uses it: it keeps its
    /// last value.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gone: bool,
}

/// A user parameter of a linked design as read.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ReadParameter {
    source: u32,
    name: String,
    /// Its value there, written out in its unit.
    expression: String,
    unit: Unit,
    comment: String,
    group: String,
}

/// The user parameters of a linked design as read, with what tells whether
/// their numbers are those of an earlier read (mitcad#6874).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ReadParameters {
    parameters: Vec<ReadParameter>,
    /// When the design was created; None while its file does not say.
    created: Option<String>,
    /// The file has numbers of its own. Without them its parameters are
    /// numbered by their places, which are their numbers as long as none
    /// was deleted.
    keeps_numbers: bool,
}

impl ReadParameters {
    pub(super) fn is_empty(&self) -> bool {
        self.parameters.is_empty()
    }

    /// Whether the numbers `held` took at the last read are not this read's:
    ///
    /// - The design is another one, created at another time.
    /// - The file has no numbers of its own and a number is missing. A
    ///   MitCad that keeps the numbers writes them once a parameter was
    ///   deleted (`file/v2.rs`, `parameter_ids_out`), so one from before
    ///   saved this file and numbered the parameters after the deleted one
    ///   anew.
    fn numbered_anew(&self, held: &[(ParamId, LinkedParameter)]) -> bool {
        held.iter().filter(|(_, l)| !l.gone).any(|(_, l)| {
            let missing = self.parameters.iter().all(|r| r.source != l.source);
            !self.numbers_of(l) || (missing && !self.keeps_numbers)
        })
    }

    /// Whether the number `linked` keeps is one of this design, as far as
    /// its time of creation says.
    fn numbers_of(&self, linked: &LinkedParameter) -> bool {
        linked.created.is_none() || linked.created == self.created
    }
}

/// The user parameters linked components take from their designs read, by
/// component.
pub(super) type LinkedParameters = Vec<(ComponentUid, ReadParameters)>;

/// The name that finding the uses of a parameter renames it to, on a copy
/// of the design that is then dropped.
const PROBE: &str = "_uses_of_this_";

/// The user parameters the design `source`, read from the file's text
/// `text`, gives the designs that link it as a skeleton, in the order they
/// were made: its own and those of the skeletons it links. None of a Drawing
/// Only design, which is linked for its drawings.
pub(super) fn design_parameters(source: &DocState, text: &str) -> ReadParameters {
    let parameters = if super::drawing_only::drawing_only_source(source) {
        Vec::new()
    } else {
        given_parameters(source)
    };
    ReadParameters {
        parameters,
        created: crate::file::design_created(text),
        keeps_numbers: crate::file::keeps_parameter_numbers(&source.parameters),
    }
}

fn given_parameters(source: &DocState) -> Vec<ReadParameter> {
    source
        .parameters
        .iter()
        .filter(|p| matches!(p.kind(), ParamKind::User | ParamKind::Linked))
        .map(|p| ReadParameter {
            source: p.id().raw(),
            name: p.name().to_owned(),
            expression: value_expression(p),
            unit: p.unit(),
            comment: p.comment().to_owned(),
            group: source.shown_parameter_group(p.id()).unwrap_or_default(),
        })
        .collect()
}

/// A parameter's value written out, its unit with it.
fn value_expression(p: &Parameter) -> String {
    match p.text() {
        Some(text) => text_literal(text),
        None => value_to_expression(p.value(), p.unit()),
    }
}

/// The renames `renames` (old name, new name) of one edit, each old and each
/// new name once, as steps to make one after another (mitcad#6874): each
/// after the one that frees its new name; names given round in a circle (two
/// swapped) with one of them under a name between, which `taken` says is
/// free here.
fn rename_steps(
    renames: Vec<(String, String)>,
    taken: impl Fn(&str) -> bool,
) -> Vec<(String, String)> {
    let mut pending = renames;
    let mut held: BTreeSet<String> = pending.iter().map(|(old, _)| old.clone()).collect();
    let mut steps = Vec::new();
    while !pending.is_empty() {
        if let Some(i) = pending.iter().position(|(_, new)| !held.contains(new)) {
            let (old, new) = pending.remove(i);
            held.remove(&old);
            steps.push((old, new));
            continue;
        }
        // Each waits for another's name: circles only.
        let between = (1..)
            .map(|n| format!("_renamed_{n}_"))
            .find(|name| {
                !taken(name) && !held.contains(name) && pending.iter().all(|(_, new)| new != name)
            })
            .expect("a free name exists");
        let old = std::mem::replace(&mut pending[0].0, between.clone());
        held.remove(&old);
        held.insert(between.clone());
        steps.push((old, between));
    }
    steps
}

/// Whether a parameter or a table has the name `name`.
fn name_taken(parameters: &Parameters, name: &str) -> bool {
    parameters.find(name).is_some() || parameters.tables().is_some_and(|t| t.has_table(name))
}

/// Whether two units measure the same kind of thing, a text being one.
fn same_kind(a: Unit, b: Unit) -> bool {
    a.is_text() == b.is_text() && a.dims() == b.dims()
}

/// A component's name as the start of a parameter's name: its letters and
/// digits, with `_` for each run of anything else.
fn name_prefix(component: &str) -> String {
    let mut out = String::new();
    for c in component.chars() {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    let name = out.trim_end_matches('_');
    if name.chars().next().is_some_and(char::is_alphabetic) {
        name.to_owned()
    } else {
        format!("_{name}")
    }
}

impl DocState {
    /// Whether `component` follows its design as a skeleton and gives this
    /// design its user parameters: linked whole for its sketches and
    /// construction geometry, not in options.
    pub(super) fn gives_parameters(&self, component: ComponentUid) -> bool {
        self.options_part(component).is_none()
            && self.assembly.component(component).is_some_and(|c| {
                c.library.is_none()
                    && c.link.as_ref().is_some_and(|l| {
                        l.references.is_some() && l.board.is_none() && l.parts.is_none()
                    })
            })
    }

    /// Whether the skeleton link of `component` has not taken its design's
    /// user parameters yet, all of them as they are there: made before
    /// mitcad#6566, or one of them was refused here.
    pub(super) fn wants_parameters(&self, component: ComponentUid) -> bool {
        self.gives_parameters(component)
            && self
                .assembly
                .component(component)
                .and_then(|c| c.link.as_ref()?.references.as_ref())
                .is_some_and(|r| !r.parameters)
    }

    /// The parameters `component` gives this design, in the order they
    /// came.
    fn parameters_from(&self, component: ComponentUid) -> Vec<(ParamId, LinkedParameter)> {
        self.linked_parameters
            .iter()
            .filter(|(_, l)| l.component == component)
            .map(|(id, l)| (*id, l.clone()))
            .collect()
    }

    /// What a linked design's parameter follows (mitcad#6566); None for a
    /// parameter of this design.
    pub fn linked_parameter(&self, id: ParamId) -> Option<&LinkedParameter> {
        self.linked_parameters.get(&id)
    }

    /// The group a parameter is shown in: a user parameter's own; a linked
    /// design's under one named after its component, with its group there
    /// below it (`Common/Frame`).
    pub fn shown_parameter_group(&self, id: ParamId) -> Option<String> {
        let Some(linked) = self.linked_parameters.get(&id) else {
            return self.parameter_groups.group_of(id).map(str::to_owned);
        };
        // A name with a separator in it is one group, not two.
        let name = self
            .assembly
            .name(linked.component)
            .split(crate::parameter_groups::SEPARATOR)
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("-");
        Some(if linked.group.is_empty() {
            name
        } else {
            format!(
                "{name}{}{}",
                crate::parameter_groups::SEPARATOR,
                linked.group
            )
        })
    }

    /// The linked components take the user parameters their designs gave
    /// them when read (see the module's text), with a line for each that
    /// is named otherwise here, gone from its design or refused.
    pub(super) fn take_linked_parameters(
        &mut self,
        linked: LinkedParameters,
    ) -> Result<Vec<String>, ModelError> {
        let mut lines = Vec::new();
        for (component, read) in linked {
            if !self.gives_parameters(component) {
                continue;
            }
            let taken = self.follow_parameters(component, read, &mut lines)?;
            if let Some(references) = self
                .assembly
                .component_mut(component)
                .and_then(|c| c.link.as_mut()?.references.as_mut())
            {
                references.parameters = taken;
            }
        }
        Ok(lines)
    }

    /// The parameters of `component` as its design has them now, `read`;
    /// false when one of them was refused here.
    fn follow_parameters(
        &mut self,
        component: ComponentUid,
        read: ReadParameters,
        lines: &mut Vec<String>,
    ) -> Result<bool, ModelError> {
        let name = self.assembly.name(component);
        // Those gone at an earlier read last: a number they had there may be
        // another one's since.
        let mut held = self.parameters_from(component);
        held.sort_by_key(|(_, linked)| linked.gone);
        let anew = read.numbered_anew(&held);
        let numbered: Vec<bool> = held.iter().map(|(_, l)| read.numbers_of(l)).collect();
        let ReadParameters {
            parameters: read,
            created,
            ..
        } = read;
        let mut fresh: Vec<Option<ReadParameter>> = read.into_iter().map(Some).collect();
        let mut matched: Vec<Option<ReadParameter>> = held.iter().map(|_| None).collect();
        // By their numbers there, then by their names (the module's text);
        // the names first when the numbers are new.
        for by_number in [!anew, anew] {
            for (((id, linked), numbered), found) in held.iter().zip(&numbered).zip(&mut matched) {
                if found.is_some() || (by_number && !numbered) {
                    continue;
                }
                let unit = self.parameters.get(*id).map(Parameter::unit);
                let is_same = |r: &ReadParameter| {
                    if by_number {
                        r.source == linked.source && unit.is_some_and(|u| same_kind(u, r.unit))
                    } else {
                        r.name == linked.name
                    }
                };
                *found = fresh
                    .iter_mut()
                    .find(|r| matches!(r, Some(r) if is_same(r)))
                    .and_then(Option::take);
            }
        }
        let mut found: Vec<(ParamId, ReadParameter)> = Vec::new();
        let mut renamed: Vec<(ParamId, String)> = Vec::new();
        for ((id, linked), read) in held.into_iter().zip(matched) {
            match read {
                Some(read) => {
                    if read.name != linked.name {
                        renamed.push((id, read.name.clone()));
                    }
                    found.push((id, read));
                }
                None if self.parameter_in_use(id) => {
                    lines.push(self.gone_parameter_line(&name, id));
                    if let Some(linked) = self.linked_parameters.get_mut(&id) {
                        linked.gone = true;
                    }
                }
                None => self.remove_linked_parameter(id)?,
            }
        }
        self.rename_linked_parameters(&name, &renamed, lines)?;
        for (id, read) in &found {
            self.linked_parameters.insert(
                *id,
                LinkedParameter {
                    component,
                    source: read.source,
                    created: created.clone(),
                    name: read.name.clone(),
                    group: read.group.clone(),
                    gone: false,
                },
            );
        }
        let taken = self.follow_values(&name, &found, lines);
        for read in fresh.into_iter().flatten() {
            self.add_linked_parameter(component, &name, read, created.clone(), lines)?;
        }
        Ok(taken)
    }

    /// Gives the parameters `renamed` of the linked component `component`
    /// their names there now, together (mitcad#6874): a name that another of
    /// them leaves is free. What uses them follows, as after a rename here;
    /// a line for each that is named otherwise here.
    fn rename_linked_parameters(
        &mut self,
        component: &str,
        renamed: &[(ParamId, String)],
        lines: &mut Vec<String>,
    ) -> Result<(), ModelError> {
        let left: Vec<ParamId> = renamed.iter().map(|(id, _)| *id).collect();
        // Those that take their own names first, so that no name made with
        // the component's before it takes one of them.
        let mut given: BTreeSet<String> = renamed
            .iter()
            .filter(|(_, there)| self.linked_name_free(there, &left))
            .map(|(_, there)| there.clone())
            .collect();
        let mut renames = Vec::new();
        for (id, there) in renamed {
            let here = if given.contains(there) {
                there.clone()
            } else {
                let here = self.free_linked_name(component, there, &left, &given);
                lines.push(prefixed_line(component, there, &here));
                given.insert(here.clone());
                here
            };
            let old = self.parameters.name(*id);
            if here != old {
                renames.push((old, here));
            }
        }
        for (old, new) in rename_steps(renames, |name| name_taken(&self.parameters, name)) {
            if let Some(id) = self.parameters.find(&old) {
                self.parameters.rename_linked(id, &new)?;
                self.follow_parameter_rename(&old, &new)?;
            }
        }
        Ok(())
    }

    /// Gives the linked parameters `found` their values, units and
    /// comments there: the values together, as they belong together, so
    /// that what uses several of them never sees a mix of old and new ones;
    /// when that is refused, one by one, those refused keeping their last
    /// value with a line. False when any was refused.
    fn follow_values(
        &mut self,
        component: &str,
        found: &[(ParamId, ReadParameter)],
        lines: &mut Vec<String>,
    ) -> bool {
        let changed: Vec<&(ParamId, ReadParameter)> = found
            .iter()
            .filter(|(id, read)| {
                self.parameters.get(*id).is_some_and(|p| {
                    p.expression() != read.expression
                        || p.unit() != read.unit
                        || p.comment() != read.comment
                })
            })
            .collect();
        let mut all = self.parameters.clone();
        let together = changed
            .iter()
            .all(|(id, read)| self.check_unit_change(*id, read.unit).is_ok())
            && {
                let values: Vec<(ParamId, &str, Unit, &str)> = changed
                    .iter()
                    .map(|(id, r)| (*id, r.expression.as_str(), r.unit, r.comment.as_str()))
                    .collect();
                all.follow_linked(&values).is_ok()
            };
        if together {
            self.parameters = all;
            return true;
        }
        let mut taken = true;
        for (id, read) in changed {
            let set = self.check_unit_change(*id, read.unit).and_then(|()| {
                let value = (
                    *id,
                    read.expression.as_str(),
                    read.unit,
                    read.comment.as_str(),
                );
                Ok(self.parameters.follow_linked(&[value])?)
            });
            if let Err(e) = set {
                taken = false;
                lines.push(
                    FeatureError::new(format!(
                        "{component}: its parameter {} has a new value that this design cannot \
                         use; it keeps its last value until what uses it here allows the new one",
                        self.parameters.name(*id)
                    ))
                    .with_detail(format!(
                        "{component}: its parameter {} cannot become {}: {e}",
                        self.parameters.name(*id),
                        read.expression
                    ))
                    .text(),
                );
            }
        }
        taken
    }

    /// A parameter of the linked component `component`, whose name is
    /// `name`, that this design does not have yet.
    fn add_linked_parameter(
        &mut self,
        component: ComponentUid,
        name: &str,
        read: ReadParameter,
        created: Option<String>,
        lines: &mut Vec<String>,
    ) -> Result<ParamId, ModelError> {
        let own = self.free_linked_name(name, &read.name, &[], &BTreeSet::new());
        if own != read.name {
            lines.push(prefixed_line(name, &read.name, &own));
        }
        let spec = ParamSpec::new(ParamKind::Linked, &own, &read.expression, read.unit)
            .with_comment(&read.comment);
        let id = self.parameters.add(spec, None)?;
        self.linked_parameters.insert(
            id,
            LinkedParameter {
                component,
                source: read.source,
                created,
                name: read.name,
                group: read.group,
                gone: false,
            },
        );
        Ok(id)
    }

    /// Whether a linked design's parameter can be named `name` here: no
    /// table and no parameter has it but one of `left`, which are given
    /// other names in the same step.
    fn linked_name_free(&self, name: &str, left: &[ParamId]) -> bool {
        self.parameters
            .find(name)
            .is_none_or(|holder| left.contains(&holder))
            && !is_reserved_name(name)
            && !self.parameters.tables().is_some_and(|t| t.has_table(name))
    }

    /// The name a linked design's parameter `name` takes here: its own
    /// where it is free ([`Self::linked_name_free`]) and not among `given`,
    /// the names given in the same step, else with the name of its
    /// component `component` before it, numbered when that is taken too.
    fn free_linked_name(
        &self,
        component: &str,
        name: &str,
        left: &[ParamId],
        given: &BTreeSet<String>,
    ) -> String {
        let free = |name: &str| !given.contains(name) && self.linked_name_free(name, left);
        if free(name) {
            return name.to_owned();
        }
        let prefixed = format!("{}_{name}", name_prefix(component));
        std::iter::once(prefixed.clone())
            .chain((2..).map(|n| format!("{prefixed}_{n}")))
            .find(|name| free(name))
            .expect("a free name exists")
    }

    /// Removes a linked parameter that nothing uses.
    fn remove_linked_parameter(&mut self, id: ParamId) -> Result<(), ModelError> {
        self.parameters.remove(id)?;
        self.linked_parameters.remove(&id);
        Ok(())
    }

    /// What this design names by the parameter's name rather than by its
    /// id follows its rename: the configurations' rules, CAM's values, the
    /// flow studies' lists, the texts of drawings, properties, comments,
    /// bindings, options of linked designs, equation curves, the form, the
    /// formulas of names and the steps of explode views.
    /// `Document::apply_inner` does the same for a rename here, and for one
    /// of these whose old name nothing has any more (which changes nothing
    /// again); one whose old name another parameter took is followed only
    /// here.
    fn follow_parameter_rename(&mut self, old: &str, new: &str) -> Result<(), ModelError> {
        self.configurations
            .rename_parameter(old, new)
            .map_err(invalid)?;
        self.cam.rename_parameter(old, new);
        self.simulation.rename_parameter(old, new);
        for drawing in &mut self.drawings {
            crate::drawing::shared::Shared::change(drawing, |d| d.rename_parameter(old, new));
        }
        self.rename_parameter_in_properties(old, new);
        self.rename_in_comments(&[(old.to_owned(), new.to_owned())]);
        self.rename_in_bindings(old, new);
        self.rename_in_tree_options(old, new);
        self.rename_in_equation_curves(old, new);
        self.rename_in_parameter_forms(old, new);
        self.rename_in_name_formulas(old, new);
        self.rename_in_explode_views(old, new);
        Ok(())
    }

    /// Whether anything of this design uses a parameter: a feature, another
    /// parameter's formula or limits, or a text or an expression that names
    /// it (a rename of it would change something). A comment pinned to it
    /// is no use.
    fn parameter_in_use(&self, id: ParamId) -> bool {
        let name = self.parameters.name(id);
        if !self.parameter_users(&name).is_empty() {
            return true;
        }
        let mut probe = self.clone();
        probe.comments.clear();
        let mut before = probe.clone();
        if probe.follow_parameter_rename(&name, PROBE).is_err() {
            return true;
        }
        // (The parameters hold no names of others but in their formulas,
        // looked at above.)
        before.parameters = Parameters::default();
        probe.parameters = Parameters::default();
        probe != before
    }

    /// After every edit: the parameters of components that no longer follow
    /// a skeleton become user parameters where this design uses them, with
    /// a line each, and go where it does not; so do those gone from their
    /// skeleton that nothing uses any more.
    pub(super) fn settle_linked_parameters(&mut self) -> Result<Vec<String>, ModelError> {
        let mut lines = Vec::new();
        if self.linked_parameters.is_empty() {
            return Ok(lines);
        }
        for (id, linked) in self.linked_parameters.clone() {
            if !self.parameters.is_linked(id) {
                self.linked_parameters.remove(&id);
                continue;
            }
            let followed = self.gives_parameters(linked.component);
            if followed && !linked.gone {
                continue;
            }
            if !self.parameter_in_use(id) {
                self.remove_linked_parameter(id)?;
            } else if !followed {
                self.parameters.set_kind(id, ParamKind::User);
                self.linked_parameters.remove(&id);
                lines.push(format!(
                    "{} no longer follows a linked design: it is a user parameter of this design \
                     now, with its last value",
                    self.parameters.name(id)
                ));
            }
        }
        Ok(lines)
    }

    /// Replace Component (mitcad#2640) in all places: the parameters that
    /// the component `old` gives go on as those of the same name that its
    /// replacement `new` gives, so that what uses them here follows the
    /// replacement. One of another kind, or one the replacement lacks, is
    /// left to [`DocState::settle_linked_parameters`].
    pub(super) fn hand_over_parameters(
        &mut self,
        old: ComponentUid,
        new: ComponentUid,
    ) -> Result<(), ModelError> {
        let given = self.parameters_from(new);
        for (id, linked) in self.parameters_from(old) {
            let Some((copy, to)) = given.iter().find(|(_, l)| l.name == linked.name) else {
                continue;
            };
            let (Some(have), Some(p)) = (self.parameters.get(id), self.parameters.get(*copy))
            else {
                continue;
            };
            if !same_kind(have.unit(), p.unit()) {
                continue;
            }
            let (expression, unit) = (p.expression().to_owned(), p.unit());
            let comment = p.comment().to_owned();
            // A value something here refuses: the replacement's parameter
            // stays beside this one, which keeps its last value.
            let mut next = self.parameters.clone();
            if self.check_unit_change(id, unit).is_err()
                || next
                    .follow_linked(&[(id, expression.as_str(), unit, comment.as_str())])
                    .is_err()
            {
                continue;
            }
            // Nothing uses the one that came with the replacement: it is
            // this step's.
            next.remove(*copy)?;
            self.parameters = next;
            self.linked_parameters.remove(copy);
            self.linked_parameters.insert(id, to.clone());
        }
        Ok(())
    }

    /// The lines for the parameters of `component` that are named
    /// otherwise here than in its design.
    pub(super) fn prefixed_parameter_lines(&self, component: ComponentUid) -> Vec<String> {
        let name = self.assembly.name(component);
        self.parameters_from(component)
            .into_iter()
            .map(|(id, linked)| (self.parameters.name(id), linked.name))
            .filter(|(here, there)| here != there)
            .map(|(here, there)| prefixed_line(&name, &there, &here))
            .collect()
    }

    /// The lines for the parameters of `component` that its design no
    /// longer has (its file unchanged since, said again until nothing uses
    /// them).
    pub(super) fn gone_parameter_lines(&self, component: ComponentUid) -> Vec<String> {
        let name = self.assembly.name(component);
        self.parameters_from(component)
            .into_iter()
            .filter(|(_, linked)| linked.gone)
            .map(|(id, _)| self.gone_parameter_line(&name, id))
            .collect()
    }

    fn gone_parameter_line(&self, component: &str, id: ParamId) -> String {
        format!(
            "{component}: its design no longer has the parameter {}, which this design uses; it \
             keeps its last value until nothing uses it",
            self.parameters.name(id)
        )
    }

    /// The line for a linked component whose design could not be read; none
    /// when it gives this design no parameters.
    pub(super) fn kept_parameters_line(&self, component: ComponentUid) -> Option<String> {
        self.linked_parameters
            .values()
            .any(|l| l.component == component)
            .then(|| {
                format!(
                    "{}: its design could not be read, so its parameters keep their last values",
                    self.assembly.name(component)
                )
            })
    }

    /// The component `original` of `source`, copied with its link as
    /// `component` of this new design (Save Component as Design), gives
    /// this design the parameters it gives `source`: those the copied
    /// features use as they were copied, the others beside them.
    pub(super) fn copy_linked_parameters(
        &mut self,
        source: &DocState,
        original: ComponentUid,
        component: ComponentUid,
        copy: &ComponentCopy,
    ) -> Result<(), ModelError> {
        if !self.gives_parameters(component) || !self.parameters_from(component).is_empty() {
            return Ok(());
        }
        let name = self.assembly.name(component);
        for (id, linked) in source.parameters_from(original) {
            let to = LinkedParameter {
                component,
                ..linked
            };
            if let Some(copied) = copy.parameters.get(&id) {
                self.parameters.set_kind(*copied, ParamKind::Linked);
                self.linked_parameters.insert(*copied, to);
                continue;
            }
            let Some(p) = source.parameters.get(id) else {
                continue;
            };
            let spec = ParamSpec::new(
                ParamKind::Linked,
                &self.free_linked_name(&name, p.name(), &[], &BTreeSet::new()),
                p.expression(),
                p.unit(),
            )
            .with_comment(p.comment());
            let added = self.parameters.add(spec, None)?;
            self.linked_parameters.insert(added, to);
        }
        Ok(())
    }
}

/// The line for a parameter `there` of the linked component `component`
/// named `here` in this design.
fn prefixed_line(component: &str, there: &str, here: &str) -> String {
    format!(
        "{component}: its parameter {there} is named {here} in this design, which has another \
         {there}"
    )
}

impl DocState {
    /// This state, made by reading links, with the linked parameters
    /// `linked` taken, or, when a rule of the configurations refuses them,
    /// without them: they keep their last values, with a line, and their
    /// designs are read for them again next time. The rest that follows
    /// parameters does so as this state is taken (`Document::apply_inner`).
    pub(super) fn with_linked_parameters(
        self,
        linked: LinkedParameters,
        messages: &mut Vec<String>,
    ) -> Self {
        if linked.is_empty() {
            return self;
        }
        let components: Vec<ComponentUid> = linked.iter().map(|(c, _)| *c).collect();
        let mut taken = self.clone();
        let accepted = taken.take_linked_parameters(linked).and_then(|lines| {
            if taken.parameters != self.parameters {
                if let Some(problem) = taken.configurations.problems(&taken.parameters).first() {
                    return Err(invalid(format!("configurations: {problem}")));
                }
                // On a copy: the cascade itself is the step's.
                configurations::enforce(&self, &mut taken.clone())?;
            }
            Ok(lines)
        });
        match accepted {
            Ok(lines) => {
                messages.extend(lines);
                taken
            }
            Err(e) => {
                let mut kept = self;
                messages.extend(kept.refuse_parameters(&components, &e));
                kept
            }
        }
    }

    /// The parameters of `components` could not be taken, `e` says why:
    /// their designs are read for them again next time. A line each.
    fn refuse_parameters(&mut self, components: &[ComponentUid], e: &ModelError) -> Vec<String> {
        let mut lines = Vec::new();
        for component in components {
            if !self.gives_parameters(*component) {
                continue;
            }
            let name = self.assembly.name(*component);
            lines.push(
                FeatureError::new(format!(
                    "{name}: its parameters have values that this design cannot use; they keep \
                     their last values until this design allows the new ones"
                ))
                .with_detail(format!("{name}: its parameters could not be taken: {e}"))
                .text(),
            );
            if let Some(references) = self
                .assembly
                .component_mut(*component)
                .and_then(|c| c.link.as_mut()?.references.as_mut())
            {
                references.parameters = false;
            }
        }
        lines
    }
}

impl<K: Kernel> Document<K> {
    /// The linked parameters `linked` taken as the design opens: as an
    /// edit takes them, everything that uses them following, but without an
    /// undo step. A design that refuses them keeps their last values.
    /// Returns the lines about them.
    pub(super) fn take_linked_parameters_quietly(
        &mut self,
        linked: LinkedParameters,
    ) -> Result<Vec<String>, ModelError> {
        if linked.is_empty() {
            return Ok(Vec::new());
        }
        let components: Vec<ComponentUid> = linked.iter().map(|(c, _)| *c).collect();
        let mut lines = Vec::new();
        let next = self
            .state_to_edit()
            .with_linked_parameters(linked, &mut lines);
        if next.parameters == self.state.parameters {
            // Their groups or numbers alone: nothing is computed for them.
            if next.linked_parameters != self.state.linked_parameters
                || !next.assembly.same_but_counters(&self.state.assembly)
            {
                self.state = next;
                self.state_changed();
            }
            return Ok(lines);
        }
        let (depth, redo) = (self.undo.len(), self.redo.clone());
        let poses = self.pose_history.clone();
        match self.apply(|state| {
            *state = next;
            Ok((String::new(), ()))
        }) {
            Ok(()) => {
                if self.undo.len() > depth {
                    self.undo.pop();
                }
                self.redo = redo;
                self.pose_history.go_back_to(poses);
                lines.extend(self.take_link_messages());
            }
            Err(ModelError::Cancelled) => return Err(ModelError::Cancelled),
            Err(e) => {
                lines = self.state.refuse_parameters(&components, &e);
                self.state_changed();
            }
        }
        Ok(lines)
    }
}

#[cfg(test)]
mod tests {
    use super::{name_prefix, rename_steps};

    /// The names `held` after the steps, each checked to take a name that is
    /// free then.
    fn after(held: &[&str], renames: &[(&str, &str)]) -> (Vec<String>, usize) {
        let mut names: Vec<String> = held.iter().map(|n| (*n).to_owned()).collect();
        let pairs = renames
            .iter()
            .map(|(old, new)| ((*old).to_owned(), (*new).to_owned()))
            .collect();
        let steps = rename_steps(pairs, |name| held.contains(&name));
        for (old, new) in &steps {
            assert!(!names.contains(new), "{new} is taken: {steps:?}");
            let at = names.iter().position(|n| n == old).unwrap();
            names[at].clone_from(new);
        }
        (names, steps.len())
    }

    #[test]
    fn renames_of_one_read_are_made_one_after_another() {
        // Each takes the name the next one leaves.
        let (names, steps) = after(&["A", "B", "C"], &[("A", "B"), ("B", "C"), ("C", "D")]);
        assert_eq!((names.join(" ").as_str(), steps), ("B C D", 3));
        // Two swapped, and three in a circle: one step more for each.
        let (names, steps) = after(&["A", "B"], &[("A", "B"), ("B", "A")]);
        assert_eq!((names.join(" ").as_str(), steps), ("B A", 3));
        let circles = [("A", "B"), ("B", "C"), ("C", "A"), ("D", "E"), ("E", "D")];
        let (names, steps) = after(&["A", "B", "C", "D", "E", "_renamed_1_"], &circles);
        assert_eq!(
            (names.join(" ").as_str(), steps),
            ("B C A E D _renamed_1_", 7)
        );
        assert_eq!(after(&["A"], &[]).1, 0);
    }

    #[test]
    fn a_components_name_starts_a_parameters_name() {
        assert_eq!(name_prefix("Common"), "Common");
        assert_eq!(name_prefix("Common Things (2)"), "Common_Things_2");
        assert_eq!(name_prefix("100 frame"), "_100_frame");
        assert_eq!(name_prefix("Rør_ydre"), "Rør_ydre");
    }
}
