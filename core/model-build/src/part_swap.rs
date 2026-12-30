// SPDX-License-Identifier: MIT
//! Placed profiles made from another part, or in another row or values, in
//! their places (`build_edit` with `part`, or with `components`,
//! mitcad#7465; `reference/build.md`, *Another part for placed profiles*).
//!
//! The components, their occurrences and their derived parts stay, and so
//! does everything that names them. A change is made in this order, as one
//! undo step, all or nothing:
//!
//! 1. every part is planned and checked, and how each profile the change
//!    moves stands now is read ([`Seat`]);
//! 2. every derived part takes its new source, row and values together, so
//!    that two profiles that name each other are both the new ones before
//!    anything is worked out from them, whatever order they were given in;
//! 3. what named the old parts' faces and mount frames follows
//!    (`Document::follow_swapped_parts`);
//! 4. the profiles are seated again as they stood, for the new sections:
//!    flush stays flush, centred stays centred, a corner closes at its
//!    outer corner, a lying part rests on its plane; then, in timeline
//!    order, the spacing sets are laid out and the members by two points
//!    placed anew, their ends cut back to the members they run between;
//!    then those between others on a side, and the panels, once their
//!    neighbours are placed;
//! 5. the joints of members along lines keep their new sections, and
//!    connectors and mounted components are placed again where they fit.

use std::collections::{BTreeMap, BTreeSet};

use crate::edge::{AlongLine, along_of, turn_and_shift};
use crate::geometry::{V3, add, box_along, dot, inverse, parts, scale, sub, unit, z_axis};

use crate::parallel::{contact_override, parallel_of};
use crate::parts::{
    PartInfo, as_input, edited_row, inherit_appearance, source_option_values,
    source_state_with_options,
};
use crate::place::{
    EditCrateOps, LengthPlan, Plan, SourceUse, Spot, corner_shift, current_bounds, edit_bound,
    edit_part, offset_of, plus, reach_along_x, refuse, same_lie_x, side_lie, side_offset, slide_of,
    write_retilt,
};
use crate::prelude::*;
use crate::spacing::SetDef;
use crate::{BuildRole, EditInput, Lie, PartInput, PlaceInput, SideFrom, SpacingInput};
use mitcad_model::datum::OriginDatum;
use mitcad_model::expr::Expr;
use mitcad_model::features::bound_length::{BoundFrom, BoundMode, RayDirection, ShiftAxis};
use mitcad_model::features::derived_part::Ends;
use mitcad_model::features::{FeatureDef, FrameOverride, GeomRef, JointDef, ValueInput};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::internal::joints::{alignment, apply_override, origin_frame, path_component};
use mitcad_model::joints::{JointKind, Motion};
use mitcad_model::kernel::{BoundingBox, Kernel};
use mitcad_model::parameters::ParamId;
use mitcad_model::standards_region::ChosenStandard;
use mitcad_model::transform::Transform;
use mitcad_model::{DocState, Document, FeatureStatus, ModelError, PartShape, ReplaceMatch};

/// Lengths this near are one, mm.
const SAME: f64 = 1e-6;

/// What one component of the command got.
#[derive(Debug, Clone, PartialEq)]
pub struct EditedPart {
    pub component: ComponentUid,
    pub name: String,
    /// `part`, `config`, `parameters`: what changed.
    pub changed: Vec<String>,
    pub warnings: Vec<String>,
}

/// A reference or a length that has no counterpart on the new part.
#[derive(Debug, Clone, PartialEq)]
pub struct Unmatched {
    pub feature: FeatureUid,
    pub name: String,
    /// Which of its fields, as Replace Component names them; `length` for a
    /// bound length that no longer reaches what it ends on.
    pub field: String,
    pub reason: String,
}

/// What a change of parts did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PartsEdited {
    /// What the edit changed, as `build_edit` answers it; `frame` first for
    /// the members of a frame along sketch lines.
    pub changed: Vec<String>,
    /// The components in timeline order: those named, and the other members
    /// of their spacing sets.
    pub components: Vec<EditedPart>,
    pub unmatched: Vec<Unmatched>,
    /// About what is on the parts and between them.
    pub warnings: Vec<String>,
}

/// What the parts change to.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Change<'a> {
    pub part: Option<&'a PartInput>,
    pub config: Option<&'a str>,
    pub parameters: &'a BTreeMap<String, ValueInput>,
    /// The standard another part is named by, when one is asked for by its
    /// name (Replace Component's `library.standard`); empty: by its region.
    pub standard: &'a str,
}

impl PartsEdited {
    /// Everything it says, in words: each component's warnings, those about
    /// what is on them, and what has no counterpart.
    pub fn words(&self) -> Vec<String> {
        let own = self
            .components
            .iter()
            .flat_map(|c| c.warnings.iter().map(|w| format!("{}: {w}", c.name)));
        let lost = self
            .unmatched
            .iter()
            .map(|u| format!("{}: {}", u.name, u.reason));
        own.chain(self.warnings.iter().cloned())
            .chain(lost)
            .collect()
    }
}

impl<'a> Change<'a> {
    pub fn of(input: &'a EditInput) -> Self {
        Self {
            part: input.part.as_ref(),
            config: input.config.as_deref(),
            parameters: &input.parameters,
            standard: "",
        }
    }

    fn fields(&self) -> Vec<String> {
        [
            ("part", self.part.is_some()),
            ("config", self.config.is_some()),
            ("parameters", !self.parameters.is_empty()),
        ]
        .into_iter()
        .filter(|(_, given)| *given)
        .map(|(field, _)| field.to_owned())
        .collect()
    }
}

/// One profile's change, planned.
struct Swap {
    component: ComponentUid,
    part: FeatureUid,
    name: String,
    /// The new source, with the row the profile takes.
    source: SourceUse,
    /// Another part: the values are all its own, the others go.
    replace: bool,
    values: BTreeMap<String, ValueInput>,
    /// Its own constants that go with the row it leaves.
    gone: BTreeSet<String>,
    old_length: String,
    new_length: String,
    /// The placement a member by two points keeps, for the new part.
    points: Option<PlaceInput>,
    /// The definition of the spacing set it leads, likewise.
    set: Option<SetDef>,
    warnings: Vec<String>,
    /// The standard it is named by (mitcad#7938).
    standard: Option<ChosenStandard>,
}

/// How a profile lies on the side it stands on.
#[derive(Debug, Clone, Copy)]
enum SideLie {
    /// As its joint has it.
    Kept,
    /// As placing it turned it: with its host's section (mitcad#492).
    Placed,
    /// In parallel, on the face of its section this many quarter turns on.
    Contact(i64),
    Tilted(f64),
}

/// How a profile stands before the change, to seat it so after it.
#[derive(Debug, Clone)]
enum Seat {
    /// Without a joint, lying: its lowest point in the host.
    Lying { occurrence: OccurrenceUid, low: f64 },
    /// Lying on a plane or a face, its axis this far off it.
    OnPlane { joint: FeatureUid, lift: f64 },
    /// On a side: its offset from what it is placed from.
    Side {
        joint: FeatureUid,
        from: SideFrom,
        offset: f64,
        lie: SideLie,
    },
    /// On an end: at a corner whether its outer corner meets the other's
    /// (else it is on the end's face), and how far off that it is; and
    /// whether it lies as placing it turned it.
    End {
        joint: FeatureUid,
        corner: Option<(bool, V3)>,
        placed: bool,
    },
    /// Along an edge or a sketch line.
    Along {
        joint: FeatureUid,
        lie: Lie,
        line: Option<AlongLine>,
    },
    /// By two points: placed anew from what it was placed with.
    Points {
        /// Whether its length is the one its points and the members they
        /// are in give, to be worked out again; else it was typed or is
        /// bound, and stays.
        trimmed: bool,
        /// How far its start is off the plane or face it lies on.
        off: Option<f64>,
    },
}

/// A panel in or on a frame whose profiles change.
struct PanelSeat {
    component: ComponentUid,
    joint: FeatureUid,
    /// The profile it is joined to, and the depth of its slots.
    on: ComponentUid,
    depth: f64,
    /// The frames it is measured from, with how far its near edge is from
    /// each along the frame's z, and how far the profile reaches behind it.
    edges: Vec<PanelEdge>,
}

struct PanelEdge {
    /// The bound length measured from the frame, and whether it goes
    /// through the profiles (a panel on them); None for the frame the
    /// panel is joined to.
    bound: Option<(FeatureUid, bool)>,
    near: f64,
    behind: f64,
}

/// The document's method of this block, as an extension trait (mitcad#777).
pub(crate) trait PartSwapCrateOps<K: Kernel> {
    /// Changes the profiles `components` as `change` says, as one undo step
    /// named `label`.
    fn swap_parts(
        &mut self,
        components: &[ComponentUid],
        change: Change<'_>,
        label: &str,
    ) -> Result<PartsEdited, ModelError>;
}

impl<K: Kernel> PartSwapCrateOps<K> for Document<K> {
    fn swap_parts(
        &mut self,
        components: &[ComponentUid],
        change: Change<'_>,
        label: &str,
    ) -> Result<PartsEdited, ModelError> {
        let mut told = Vec::new();
        let components = with_sets(self, components, &mut told);
        let swaps = plan_swaps(self, &components, change)?;
        let depth = self.undo_depth();
        self.taken_back_if_failed(|doc| {
            let mut done = change_parts(doc, &swaps, label)?;
            done.warnings.splice(0..0, told);
            done.changed = change.fields();
            // The connections of the profiles follow them (mitcad#7472).
            let parts: BTreeSet<ComponentUid> = swaps.iter().map(|s| s.component).collect();
            done.warnings
                .extend(crate::connection::ConnectionBuild::refresh_connections(
                    doc, &parts,
                )?);
            doc.merge_undo(depth, label);
            done.components = swaps
                .iter()
                .map(|s| {
                    let mut warnings = s.warnings.clone();
                    warnings.extend(length_problem(doc, s.component));
                    EditedPart {
                        component: s.component,
                        name: doc.assembly().name(s.component),
                        changed: change.fields(),
                        warnings,
                    }
                })
                .collect();
            Ok(done)
        })
    }
}

/// `build_edit` with `part` or `components`: which profiles change, checked;
/// None for an edit that is neither.
pub(crate) fn edit_parts<K: Kernel>(
    doc: &mut Document<K>,
    input: &EditInput,
) -> Result<Option<PartsEdited>, ModelError> {
    if input.components.is_empty() {
        if input.component.is_empty() {
            return Err(refuse(
                "name what to edit: `component`, or `components` for several",
            ));
        }
        let component = doc.component_by_ref(&input.component)?;
        let change = Change::of(input);
        if change.fields().is_empty() {
            return Ok(None);
        }
        // The members of a frame along sketch lines in one (`set`, or its
        // own component).
        if input.set || doc.part_info(component).is_none() {
            let rest = EditInput {
                part: None,
                config: None,
                parameters: BTreeMap::new(),
                set: false,
                ..input.clone()
            };
            let Some((lead, def)) = doc
                .lines_frame(component)
                .filter(|_| !has_other_fields(&rest))
            else {
                return Ok(None);
            };
            let members = doc.lines_frame_members(lead);
            let label = format!("Edit {}", def.name);
            let mut done = doc.swap_parts(&members, change, &label)?;
            done.changed.insert(0, "frame".to_owned());
            return Ok(Some(done));
        }
        if input.part.is_none() {
            return Ok(None);
        }
        let label = format!("Edit {}", doc.assembly().name(component));
        // Other fields beside the part: edited after it, in its step.
        let rest = EditInput {
            part: None,
            config: None,
            parameters: BTreeMap::new(),
            ..input.clone()
        };
        if !has_other_fields(&rest) {
            return doc.swap_parts(&[component], change, &label).map(Some);
        }
        let depth = doc.undo_depth();
        return doc.taken_back_if_failed(|doc| {
            let mut done = doc.swap_parts(&[component], change, &label)?;
            let (changed, warnings) = doc.build_edit_warned(&rest)?;
            doc.merge_undo(depth, &label);
            done.changed.extend(changed.clone());
            if let Some(own) = done
                .components
                .iter_mut()
                .find(|c| c.component == component)
            {
                own.changed.extend(changed);
            }
            done.warnings.extend(warnings);
            Ok(Some(done))
        });
    }
    if !input.component.is_empty() {
        return Err(refuse(
            "give `component` for one part or `components` for several, not both",
        ));
    }
    let rest = EditInput {
        part: None,
        config: None,
        parameters: BTreeMap::new(),
        ..input.clone()
    };
    if let Some(field) = other_field(&rest) {
        return Err(refuse(format!(
            "several components are edited together in their part, their row and their option \
             values: edit `{field}` on one component"
        )));
    }
    let change = Change::of(input);
    if change.fields().is_empty() {
        return Err(refuse(
            "name what the components change to: a part, a row (`config`) or option values \
             (`parameters`)",
        ));
    }
    let mut components = Vec::new();
    for text in &input.components {
        let component = doc.component_by_ref(text)?;
        if !components.contains(&component) {
            components.push(component);
        }
    }
    let label = match components[..] {
        [one] => format!("Edit {}", doc.assembly().name(one)),
        _ => format!("Edit {} components", components.len()),
    };
    // Another row or other values of what is no profile (a panel, a
    // connector, a fastener): each as an edit of its own.
    let is_profile = |doc: &Document<K>, c: ComponentUid| {
        doc.part_info(c)
            .is_some_and(|i| i.record.role == BuildRole::Profile && i.is_cut_to_length())
    };
    let (profiles, others): (Vec<_>, Vec<_>) = components
        .into_iter()
        .partition(|c| change.part.is_some() || is_profile(doc, *c));
    let depth = doc.undo_depth();
    doc.taken_back_if_failed(|doc| {
        let mut done = if profiles.is_empty() {
            PartsEdited::default()
        } else {
            doc.swap_parts(&profiles, change, &label)?
        };
        for component in in_timeline_order(doc, others) {
            let one = EditInput {
                component: component.to_string(),
                config: input.config.clone(),
                parameters: input.parameters.clone(),
                ..EditInput::default()
            };
            let (changed, warnings) = doc.build_edit_warned(&one)?;
            done.components.push(EditedPart {
                component,
                name: doc.assembly().name(component),
                changed,
                warnings,
            });
        }
        done.changed = change.fields();
        doc.merge_undo(depth, &label);
        Ok(Some(done))
    })
}

/// Replace Component of a placed profile by a library's profile cut to
/// length (mitcad#7465): the profile made from it in its place, as
/// `build_edit` with `part` does it, so that it stays the Build part it is
/// for every list. Only the occurrence picked with `all` false: it gets a
/// component of its own first. The profile keeps its length, whatever
/// `part` says of it: a picker offers the new part's own. It is named by
/// `standard` where its row has it (mitcad#7938; empty: the row's first).
/// Returns the component and what was done; None for any other component or
/// replacement, with nothing changed.
pub fn replace_build_part<K: Kernel>(
    doc: &mut Document<K>,
    occurrence: OccurrenceUid,
    all: bool,
    part: &PartInput,
    standard: &str,
) -> Result<Option<(ComponentUid, PartsEdited)>, ModelError> {
    let Some(component) = doc.assembly().occurrence(occurrence).map(|o| o.component) else {
        return Ok(None);
    };
    let is_profile = doc
        .part_info(component)
        .is_some_and(|i| i.record.role == BuildRole::Profile && i.is_cut_to_length());
    if !is_profile {
        return Ok(None);
    }
    // (One that cannot be read is said so by the replacing itself.)
    let Ok(source) = doc.source_use(part) else {
        return Ok(None);
    };
    let Some(length) = source
        .meta
        .length
        .as_ref()
        .filter(|_| source.meta.role == BuildRole::Profile)
        .map(|l| l.parameter.clone())
    else {
        return Ok(None);
    };
    let label = format!("Edit {}", doc.assembly().name(component));
    let mut part = part.clone();
    part.parameters.remove(&length);
    let depth = doc.undo_depth();
    let values = BTreeMap::new();
    let change = Change {
        part: Some(&part),
        config: None,
        parameters: &values,
        standard,
    };
    doc.taken_back_if_failed(|doc| {
        let alone = doc.assembly().occurrences_of(component).nth(1).is_none();
        let target = if all || alone {
            component
        } else {
            own_component(doc, component, occurrence, &label)?
        };
        let done = doc.swap_parts(&[target], change, &label)?;
        doc.merge_undo(depth, &label);
        Ok(Some((target, done)))
    })
}

/// A component of its own for one occurrence of a Build part placed several
/// times: the copy is the Build part there, with the joint when that one
/// places it.
fn own_component<K: Kernel>(
    doc: &mut Document<K>,
    component: ComponentUid,
    occurrence: OccurrenceUid,
    label: &str,
) -> Result<ComponentUid, ModelError> {
    let record = doc
        .part_info(component)
        .map(|i| i.record)
        .ok_or_else(|| refuse("the component is no Build part"))?;
    let (made, copy) = doc.make_unique(occurrence)?;
    let part = record.part.and_then(|p| copy.features.get(&p).copied());
    let places = record
        .joint
        .filter(|joint| match doc.feature(*joint).map(|e| &e.def) {
            Some(FeatureDef::Joint(j)) => j.a.occurrence.0.contains(&occurrence),
            _ => false,
        });
    doc.apply(|state| {
        let mut own = record.clone();
        own.part = part;
        own.joint = places;
        own.bound = Vec::new();
        own.adds = Vec::new();
        own.set = None;
        own.spacing = None;
        own.frame = None;
        own.framing = None;
        own.member = None;
        if places.is_none() {
            own.points = None;
            own.from = None;
            own.gap = None;
            own.tilt = None;
            own.parallel = false;
        }
        if let Some(c) = state.assembly.component_mut(made) {
            c.build = Some(own);
        }
        if places.is_some()
            && let Some(old) = state
                .assembly
                .component_mut(component)
                .and_then(|c| c.build.as_mut())
        {
            old.joint = None;
        }
        Ok((label.to_owned(), ()))
    })?;
    Ok(made)
}

/// The first field of an edit beside those several components take.
fn other_field(input: &EditInput) -> Option<&'static str> {
    [
        ("at", input.at.is_some()),
        ("rotate", input.rotate.is_some()),
        ("flip", input.flip.is_some()),
        ("length", input.length.is_some()),
        ("ends", input.ends.is_some()),
        ("tilt", input.tilt.is_some()),
        ("machining", input.machining.is_some()),
        ("spacing", input.spacing.is_some()),
        ("grade", input.grade.is_some()),
        ("cuts", input.cuts.is_some()),
        ("to", input.to.is_some()),
        ("lie", input.lie.is_some()),
        ("frame", input.frame.is_some()),
        ("along", input.along.is_some()),
        ("shared_mitre", input.shared_mitre.is_some()),
        ("limits", input.limits.is_some()),
        ("joint", input.joint.is_some()),
        ("grain", input.grain.is_some()),
        ("edge_banding", input.edge_banding.is_some()),
        ("slot", input.slot.is_some()),
        ("set", input.set),
        ("corners", input.corners.is_some()),
        ("connection", input.connection.is_some()),
        ("fasteners", input.fasteners.is_some()),
    ]
    .into_iter()
    .find(|(_, given)| *given)
    .map(|(field, _)| field)
}

fn has_other_fields(input: &EditInput) -> bool {
    other_field(input).is_some()
}

/// Components in the order of their parts in the timeline, so that no order
/// they are given in makes another result.
fn in_timeline_order<K: Kernel>(
    doc: &Document<K>,
    mut components: Vec<ComponentUid>,
) -> Vec<ComponentUid> {
    components.sort_by_key(|c| {
        let part = doc
            .assembly()
            .component(*c)
            .and_then(|c| c.build.as_ref()?.part);
        (part.and_then(|p| doc.state().position(p)), *c)
    });
    components.dedup();
    components
}

/// The components with the other members of their spacing sets: a set is a
/// row of equal profiles, laid out as one.
fn with_sets<K: Kernel>(
    doc: &Document<K>,
    components: &[ComponentUid],
    told: &mut Vec<String>,
) -> Vec<ComponentUid> {
    let mut all = components.to_vec();
    for component in components {
        let Some(lead) = doc.part_info(*component).and_then(|i| i.record.set) else {
            continue;
        };
        let members = doc.set_members(lead);
        if members.iter().all(|m| all.contains(m)) {
            continue;
        }
        told.push(format!(
            "{} is in a spacing set: all its members change with it",
            doc.assembly().name(*component)
        ));
        for member in members {
            if !all.contains(&member) {
                all.push(member);
            }
        }
    }
    in_timeline_order(doc, all)
}

/// Why the length a profile has now is not one its part is cut to.
fn length_problem<K: Kernel>(doc: &Document<K>, component: ComponentUid) -> Option<String> {
    let info = doc.part_info(component)?;
    let (_, length) = info.length?;
    info.meta.length.as_ref()?.outside(length)
}

/// Plans every change against the design as it is; an error for the first
/// one that cannot be made.
fn plan_swaps<K: Kernel>(
    doc: &Document<K>,
    components: &[ComponentUid],
    change: Change<'_>,
) -> Result<Vec<Swap>, ModelError> {
    // The other part, its row the command's `config`, else its own, with
    // the values given, which may choose it.
    let other = match change.part {
        Some(part) => {
            let mut part = part.clone();
            if let Some(config) = change.config {
                part.config = Some(config.to_owned());
            }
            if part.section.is_none() {
                part.parameters.extend(change.parameters.clone());
            }
            let source = doc.source_use(&part)?;
            if source.meta.role != BuildRole::Profile || source.meta.length.is_none() {
                return Err(refuse(format!(
                    "{} is no profile cut to length: only one takes a placed profile's place",
                    source.def.label()
                )));
            }
            Some((source, part.parameters))
        }
        None => None,
    };
    components
        .iter()
        .map(|component| plan_swap(doc, *component, change, other.as_ref()))
        .collect()
}

fn plan_swap<K: Kernel>(
    doc: &Document<K>,
    component: ComponentUid,
    change: Change<'_>,
    other: Option<&(SourceUse, BTreeMap<String, ValueInput>)>,
) -> Result<Swap, ModelError> {
    let name = doc.assembly().name(component);
    let info = doc
        .part_info(component)
        .ok_or_else(|| refuse(format!("{name} is no Build part: it has no part to change")))?;
    let not_a_profile = || {
        refuse(match info.record.role {
            BuildRole::Fastener => format!(
                "{name} is a fastener: another one takes its place with build_swap_fasteners"
            ),
            BuildRole::Connector => format!(
                "{name} is a connector: remove it and connect the junction with the other one"
            ),
            BuildRole::Mounted => format!(
                "{name} is a mounted component: another one takes its place with Replace \
                 Component"
            ),
            _ => format!("{name} is no profile cut to length: only one takes another part"),
        })
    };
    if info.record.role != BuildRole::Profile {
        return Err(not_a_profile());
    }
    if other.is_some() && info.record.frame.is_some() && doc.lines_frame(component).is_none() {
        return Err(refuse(format!(
            "{name} is a member of a timber frame: change the frame's parts with `frame`"
        )));
    }
    let (Some(part), Some(old_length), Some(def)) = (
        info.part,
        info.meta.length.as_ref().map(|l| l.parameter.clone()),
        info.def.as_ref(),
    ) else {
        return Err(not_a_profile());
    };
    let mut warnings = Vec::new();
    let mut gone = BTreeSet::new();
    let (source, values, standard) = match other {
        Some((source, given)) => {
            let new_length = length_name(source)?;
            let mut values = given.clone();
            // A length bound to something stays so.
            if !current_bounds(doc.state(), component).is_empty() {
                values.remove(&new_length);
            }
            // Made of these values at the profile's length: what the part's
            // own rules move is written as moved, as placing it does.
            let mut tried = values.clone();
            if let Some((_, length)) = info.length {
                tried
                    .entry(new_length.clone())
                    .or_insert(ValueInput::Number(length));
            }
            let label = source.def.label();
            let chosen = source_option_values(doc, &source.def, &tried)?;
            let configured =
                source_state_with_options(&source.def, source.config.as_deref(), &chosen)
                    .map_err(|e| refuse(format!("{label}: {e}")))?;
            for moved in configured.moves.iter().filter(|m| m.option != new_length) {
                values.insert(
                    moved.option.clone(),
                    ValueInput::Name(moved.to_expression.clone()),
                );
                warnings.push(format!("{label}: {}", moved.text));
            }
            // Another component starts with the standard asked for; the same
            // one keeps its own (mitcad#7938).
            let same = info.source.as_ref().is_some_and(|s| {
                s.section.is_none()
                    && s.library.library == source.def.library.library
                    && s.library.component == source.def.library.component
            });
            let asked = change.standard.trim();
            let standard = if !asked.is_empty() {
                Some(ChosenStandard {
                    name: asked.to_owned(),
                    region: source.region,
                })
            } else if same {
                info.record.standard.clone()
            } else {
                source.standard(&chosen.values.iter().cloned().collect())
            };
            (source.clone(), values, standard)
        }
        None => {
            let source = info
                .source
                .clone()
                .ok_or_else(|| refuse(format!("{name} has no library source")))?;
            if let Some(config) = change.config
                && source
                    .design
                    .state()
                    .map_err(refuse)?
                    .configurations
                    .row(config)
                    .is_none()
            {
                return Err(refuse(format!(
                    "{} has no configuration {config}",
                    source.label()
                )));
            }
            let chosen = edited_row(doc, &info, change.config, change.parameters)?;
            gone = chosen.gone;
            let source = SourceUse {
                def: source,
                new: false,
                meta: info.meta.clone(),
                config: chosen.row.or_else(|| def.config.clone()),
                region: info.record.standards_region(),
            };
            let standard = info.record.standard.clone();
            (source, change.parameters.clone(), standard)
        }
    };
    let new_length = length_name(&source)?;
    let replace = other.is_some();
    let rebased = |base: PlaceInput| -> Result<PlaceInput, ModelError> {
        let mut base = base;
        if replace {
            let length = base
                .parameters
                .remove(&old_length)
                .or_else(|| base.part.parameters.remove(&old_length));
            base.part = PartInput {
                config: source.config.clone(),
                standards_region: standard.as_ref().and_then(|s| s.region),
                ..PartInput::default()
            };
            base.parameters = values.clone();
            if let Some(length) = length {
                base.parameters.entry(new_length.clone()).or_insert(length);
            }
        } else {
            crate::parts::follow_part_row(doc, &mut base, &info)?;
            crate::parts::rebase_row(doc, &mut base, change.config, change.parameters)?;
        }
        Ok(base)
    };
    let points = info
        .record
        .points
        .clone()
        .and_then(|v| serde_json::from_value::<PlaceInput>(v).ok())
        .map(rebased)
        .transpose()?;
    let set = match info
        .record
        .spacing
        .clone()
        .and_then(|v| serde_json::from_value::<SetDef>(v).ok())
    {
        Some(mut set) => {
            set.base = rebased(set.base)?;
            Some(set)
        }
        None => None,
    };
    Ok(Swap {
        component,
        part,
        name,
        source,
        replace,
        values,
        gone,
        old_length,
        new_length,
        points,
        set,
        warnings,
        standard,
    })
}

/// The name of the parameter a part is cut to length by.
fn length_name(source: &SourceUse) -> Result<String, ModelError> {
    source
        .meta
        .length
        .as_ref()
        .map(|l| l.parameter.clone())
        .ok_or_else(|| refuse(format!("{} is not cut to length", source.def.label())))
}

/// What fails in the design, with its message.
fn failures<K: Kernel>(doc: &Document<K>) -> BTreeMap<FeatureUid, String> {
    doc.features()
        .filter_map(|entry| match &doc.feature_result(entry.uid)?.status {
            FeatureStatus::Failed(error) => Some((entry.uid, error.to_string())),
            _ => None,
        })
        .collect()
}

/// Steps 1 to 5 of the module documentation.
fn change_parts<K: Kernel>(
    doc: &mut Document<K>,
    swaps: &[Swap],
    label: &str,
) -> Result<PartsEdited, ModelError> {
    let swapped: BTreeSet<ComponentUid> = swaps.iter().map(|s| s.component).collect();
    let failed_before = failures(doc);
    let shapes: Vec<PartShape<K::Shape>> = swaps
        .iter()
        .filter_map(|s| doc.part_shape(s.component))
        .collect();
    let (mut seats, centred) = read_seats(doc, &swapped);
    // A length the command gives stays too.
    for (component, seat) in &mut seats {
        if let Seat::Points { trimmed, .. } = seat {
            *trimmed &= !swaps
                .iter()
                .any(|s| s.component == *component && s.values.contains_key(&s.new_length));
        }
    }
    let panels = read_panels(doc, &swapped);
    // A set's members keep their own end cuts.
    let ends: Vec<(FeatureUid, Ends<ValueInput>)> = swaps
        .iter()
        .filter(|s| in_set(doc, s.component))
        .filter_map(|s| {
            let entry = doc.feature(s.part)?;
            match as_input(&entry.def, doc.parameters()) {
                FeatureDef::DerivedPart(def) => Some((s.part, def.ends)),
                _ => None,
            }
        })
        .collect();
    write_parts(doc, swaps, label)?;
    let rows = doc.follow_swapped_parts(&shapes, &centred, label)?;
    let mut done = PartsEdited::default();
    for row in rows {
        let Some(feature) = row.feature else {
            continue;
        };
        match row.matched {
            None => done.unmatched.push(Unmatched {
                feature,
                name: row.feature_name,
                field: row.slot,
                reason: row.message,
            }),
            Some(ReplaceMatch::Order) => done
                .warnings
                .push(format!("{}: {}", row.feature_name, row.message)),
            Some(_) => {}
        }
    }
    // The profiles as they stood, all from the design as it is now; then
    // the sets laid out for their new sections and the members by two
    // points cut back to those they run between, each once what comes
    // before it is placed; then those in the middle of a free stretch,
    // between neighbours that are placed.
    seat_again(doc, &seats, &panels, label)?;
    let sets: BTreeSet<ComponentUid> = swaps
        .iter()
        .filter(|s| s.set.is_some())
        .map(|s| s.component)
        .collect();
    let by_points: BTreeMap<ComponentUid, &Seat> = seats
        .iter()
        .filter(|(_, seat)| matches!(seat, Seat::Points { .. }))
        .map(|(component, seat)| (*component, seat))
        .collect();
    let in_turn = in_timeline_order(doc, sets.iter().chain(by_points.keys()).copied().collect());
    for component in in_turn {
        if sets.contains(&component) {
            lay_out_set(doc, component, label)?;
        } else if let Some(seat) = by_points.get(&component) {
            let writes = seat_writes(doc, component, seat)?;
            write_all(doc, writes, label)?;
        }
    }
    keep_ends(doc, &ends, label)?;
    seat_between(doc, &seats, label)?;
    move_panels(doc, &panels, label)?;
    for swap in swaps {
        crate::conditions::ConditionsCrateOps::refresh_joints(doc, swap.component, false)?;
    }
    cut_joinery_again(doc, swaps, label, &mut done.warnings)?;
    place_what_is_on(doc, &swapped, &mut done.warnings)?;
    // What the change broke: a length that no longer reaches, anything else
    // that could not follow.
    for (feature, reason) in failures(doc) {
        if failed_before.contains_key(&feature)
            || done.unmatched.iter().any(|u| u.feature == feature)
        {
            continue;
        }
        let Some(entry) = doc.feature(feature) else {
            continue;
        };
        let field = match entry.def {
            FeatureDef::BoundLength(_) => "length",
            _ => "geometry",
        };
        done.unmatched.push(Unmatched {
            feature,
            name: entry.name.clone(),
            field: field.to_owned(),
            reason,
        });
    }
    Ok(done)
}

fn in_set<K: Kernel>(doc: &Document<K>, component: ComponentUid) -> bool {
    doc.part_info(component)
        .is_some_and(|i| i.record.set.is_some())
}

/// Step 2: every derived part and record takes its new source, row and
/// values, the length its own under the new part's name for it.
fn write_parts<K: Kernel>(
    doc: &mut Document<K>,
    swaps: &[Swap],
    label: &str,
) -> Result<(), ModelError> {
    // A sketch's region as the section (mitcad#6248): the sketch as it is
    // now, should it have to move before a member.
    let section = swaps.first().and_then(|s| s.source.def.section.clone());
    let drawn = section
        .as_ref()
        .and_then(|s| doc.sketch_output(s.sketch))
        .cloned();
    let sketch_moved = doc.apply(|state| {
        let mut sketch_moved = false;
        for swap in swaps {
            if swap.replace
                && let Some(section) = &section
            {
                sketch_moved |= state
                    .section_sketch_before(section, swap.part)
                    .map_err(refuse)?;
            }
            let id = crate::swap::source_id(state, &swap.source);
            // The rows' standards, for a source saved without them.
            if swap.replace && !swap.source.new && swap.standard.is_some() {
                state.library_sources.keep(&swap.source.def);
            }
            edit_part(state, swap.part, |def| {
                let length = def.parameters.remove(&swap.old_length);
                def.config = swap.source.config.clone();
                if swap.replace {
                    def.source = id;
                    def.parameters = swap.values.clone();
                } else {
                    def.parameters.retain(|name, _| !swap.gone.contains(name));
                    def.parameters.extend(swap.values.clone());
                }
                if let Some(length) = length {
                    def.parameters
                        .entry(swap.new_length.clone())
                        .or_insert(length);
                }
            })?;
            if swap.replace {
                inherit_appearance(state, swap.part, &swap.source.def);
            }
            let mut set = swap.set.clone();
            let mut points = swap.points.clone();
            for base in set.iter_mut().map(|s| &mut s.base).chain(&mut points) {
                base.part.source = Some(id);
            }
            if let Some(record) = state
                .assembly
                .component_mut(swap.component)
                .and_then(|c| c.build.as_mut())
            {
                record.source = Some(id);
                record.standard = swap.standard.clone();
                let json = |e: serde_json::Error| refuse(e.to_string());
                if let Some(points) = &points {
                    record.points = Some(serde_json::to_value(points).map_err(json)?);
                }
                if let Some(set) = &set {
                    record.spacing = Some(serde_json::to_value(set).map_err(json)?);
                }
            }
        }
        Ok((label.to_owned(), sketch_moved))
    })?;
    // Moved, the sketch is as it was drawn (as `edit_along` checks it).
    if sketch_moved && let (Some(section), Some(drawn)) = (&section, &drawn) {
        let same = doc.sketch_output(section.sketch).is_some_and(|now| {
            now.frame == drawn.frame && now.regions == drawn.regions && now.moved == drawn.moved
        });
        if !same {
            let name = doc
                .feature(section.sketch)
                .map(|e| e.name.clone())
                .unwrap_or_default();
            return Err(refuse(format!(
                "{name} follows a change that comes after the profiles in the timeline: pick \
                 a section that does not need it"
            )));
        }
    }
    Ok(())
}

// How the profiles stand.

/// The part a joint or a bound length in component `in_component` names
/// through an occurrence path.
fn part_at<K: Kernel>(
    doc: &Document<K>,
    feature: FeatureUid,
    path: &[OccurrenceUid],
) -> Option<PartInfo> {
    let host = doc.feature(feature)?.component;
    doc.part_info(path_component(doc.assembly(), host, path).ok()?)
}

fn joint_of<K: Kernel>(doc: &Document<K>, info: &PartInfo) -> Option<(FeatureUid, JointDef)> {
    let uid = info.record.joint?;
    match &doc.feature(uid)?.def {
        FeatureDef::Joint(j) => Some((uid, j.clone())),
        _ => None,
    }
}

fn mount_name(geometry: &GeomRef) -> Option<&str> {
    match geometry {
        GeomRef::Mount { name, .. } => Some(name),
        _ => None,
    }
}

fn value_of<K: Kernel>(doc: &Document<K>, id: Option<ParamId>) -> f64 {
    id.and_then(|id| doc.parameters().value(id)).unwrap_or(0.0)
}

/// A profile's box in its own coordinates, as placing it reads it: without
/// its end cuts and its joinery, which leave its section as it is. A ripped
/// board is as wide as it was ripped to.
fn section_box<K: Kernel>(doc: &Document<K>, info: &PartInfo) -> Option<BoundingBox> {
    let cut = info.def.as_ref().is_some_and(|def| {
        (!def.ends.is_square() || !def.cut_back.is_none() || !def.cuts.is_empty())
            && !def.cuts.iter().any(|c| c.kind == "rip")
    });
    cut.then(|| crate::conditions::uncut_box(doc, info))
        .flatten()
        .or_else(|| doc.part_bounds(info.component))
}

/// What a member by two points was placed with.
fn placed_by_points(info: &PartInfo) -> Option<PlaceInput> {
    serde_json::from_value(info.record.points.clone()?).ok()
}

/// How far the start of a member by two points is off the plane or face it
/// lies on, and the way off it, in the host's coordinates; None for a free
/// one.
fn off_plane<K: Kernel>(doc: &Document<K>, base: &PlaceInput) -> Option<(f64, V3)> {
    let at = base.at.as_ref()?;
    let path = doc.path_from_host(&at.occurrence).ok()?;
    let local = origin_frame(&mut doc.resolver(), at.geometry.as_ref()?).ok()?;
    let plane = doc.path_transform(&path).after(&local);
    let up = z_axis(&plane);
    Some((dot(sub(at.point?, plane.translation), up), up))
}

/// Whether two placements are one.
fn same_place(a: &Transform, b: &Transform) -> bool {
    [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]
        .into_iter()
        .all(|p| crate::geometry::norm(sub(a.apply_point(p), b.apply_point(p))) <= SAME)
}

/// How a member by two points stands. None for one that stays as it is: a
/// free one moved off its points since, and one that does not change
/// itself, does not lie on a part that does (`on_changed`) and is not cut
/// back.
fn by_points<K: Kernel>(
    doc: &Document<K>,
    info: &PartInfo,
    base: &PlaceInput,
    changes: bool,
    on_changed: bool,
) -> Option<Seat> {
    let off = off_plane(doc, base).map(|(off, _)| off);
    let Ok(plan) = doc.plan_place_between(base, Some(info.component)) else {
        return changes.then_some(Seat::Points {
            trimmed: false,
            off,
        });
    };
    if let Spot::Grounded(planned) = &plan.spot {
        let now = doc.path_transform(&doc.placed_in_host(info.component)?);
        if !same_place(&now, planned) {
            return None;
        }
    }
    let cut = plan.between.as_ref().is_some_and(|b| b.cut.contains(&true));
    if !changes && !on_changed && !cut {
        return None;
    }
    // A number of the part's own that is what the points give; any other
    // was typed since, or follows something.
    let own_number = |id: ParamId| {
        let params = doc.parameters();
        info.part.is_some()
            && params.owner(id) == info.part
            && params
                .get(id)
                .is_some_and(|p| Expr::parse(p.expression()).is_ok_and(|e| e.is_constant()))
    };
    let trimmed = base.length.is_none()
        && current_bounds(doc.state(), info.component).is_empty()
        && match (&plan.length, info.length) {
            (LengthPlan::Value(_, planned), Some((id, now))) => {
                (planned - now).abs() <= SAME && own_number(id)
            }
            _ => false,
        };
    Some(Seat::Points { trimmed, off })
}

/// How every profile the change moves stands: those that change, and those
/// standing on one that does, cut back to one that does (by two points) or
/// between others of a side; and the joints
/// and bound lengths of the profiles that stand centred on a side, where
/// they stay when it has other slots.
fn read_seats<K: Kernel>(
    doc: &Document<K>,
    swapped: &BTreeSet<ComponentUid>,
) -> (Vec<(ComponentUid, Seat)>, BTreeSet<FeatureUid>) {
    let mut seats = Vec::new();
    let mut centred = BTreeSet::new();
    let near: Vec<crate::timber::Near> = doc
        .members_near(None)
        .into_iter()
        .filter(|m| swapped.contains(&m.component()))
        .collect();
    let order: Vec<ComponentUid> = in_timeline_order(
        doc,
        doc.assembly().components.iter().map(|c| c.uid).collect(),
    );
    for component in order {
        let Some(info) = doc
            .part_info(component)
            .filter(|i| i.record.role == BuildRole::Profile)
        else {
            continue;
        };
        let changes = swapped.contains(&component);
        let joint = joint_of(doc, &info);
        let host = joint
            .as_ref()
            .and_then(|(uid, j)| part_at(doc, *uid, &j.b.occurrence.0));
        let on_changed = host
            .as_ref()
            .is_some_and(|h| swapped.contains(&h.component));
        if on_changed {
            centred.extend(joint.as_ref().map(|(uid, _)| *uid));
            centred.extend(current_bounds(doc.state(), component));
        }
        // A set's members go where the set's layout puts them.
        if changes && info.record.set.is_some() {
            continue;
        }
        if info.record.set.is_none()
            && let Some(base) = placed_by_points(&info)
        {
            let start = base.at.as_ref().and_then(|a| a.point);
            let end = base.to.as_ref().map(|t| t.point);
            let between = start
                .into_iter()
                .chain(end)
                .any(|p| near.iter().any(|m| m.holds(p)));
            if changes || on_changed || between {
                let seat = by_points(doc, &info, &base, changes, on_changed);
                seats.extend(seat.map(|seat| (component, seat)));
                continue;
            }
        }
        if !changes && !on_changed && info.record.from != Some(SideFrom::Gap) {
            continue;
        }
        let found = match (joint, along_of(doc, component), host) {
            (None, ..) => lying(doc, &info),
            (Some(_), Some(along), _) => Some(Seat::Along {
                joint: along.joint,
                lie: along.lie,
                line: along.line,
            }),
            (Some((uid, j)), None, Some(host)) => match j.kind {
                JointKind::Slider => on_side(doc, &info, uid, &j, &host),
                JointKind::Rigid => on_end(doc, &info, uid, &j, &host),
                _ => None,
            },
            (Some((uid, _)), None, None) => {
                rest_of(doc, &info).map(|(_, lift)| Seat::OnPlane { joint: uid, lift })
            }
        };
        seats.extend(found.map(|seat| (component, seat)));
    }
    (seats, centred)
}

/// A part without a joint, when it lies along the host's XY plane.
fn lying<K: Kernel>(doc: &Document<K>, info: &PartInfo) -> Option<Seat> {
    let path = doc.placed_in_host(info.component)?;
    let t = doc.path_transform(&path);
    let up = crate::geometry::Z;
    if dot(z_axis(&t), up).abs() >= SAME {
        return None;
    }
    let bounds = section_box(doc, info)?;
    Some(Seat::Lying {
        occurrence: *path.last()?,
        low: box_along(&bounds, &t, [0.0; 3], up).0,
    })
}

/// Where a part lying on a plane or a face rests, at its own turn.
fn rest_of<K: Kernel>(doc: &Document<K>, info: &PartInfo) -> Option<(V3, f64)> {
    let (_, j) = joint_of(doc, info)?;
    doc.plan_rest(info, Some(value_of(doc, j.angle)), None)
}

/// How far a profile on a side reaches along it from its slide, its own
/// frame turned as `own` says.
fn reach<K: Kernel>(
    doc: &Document<K>,
    info: &PartInfo,
    j: &JointDef,
    own: Option<&FrameOverride>,
) -> (f64, f64) {
    if crate::tilt::is_tilted(info.record.tilt) {
        return (0.0, 0.0);
    }
    let Some(frame) = own_frame_turned(info, j, own) else {
        return (0.0, 0.0);
    };
    reach_along_x(
        section_box(doc, info).as_ref(),
        &frame,
        value_of(doc, j.angle),
        j.flip,
    )
}

fn own_frame_turned(
    info: &PartInfo,
    j: &JointDef,
    own: Option<&FrameOverride>,
) -> Option<Transform> {
    let frame = *info.mount(mount_name(&j.a.geometry)?)?;
    match own {
        Some(o) => apply_override(&frame, o).ok(),
        None => Some(frame),
    }
}

/// The turn of a member's own frame that placing it on the side gives
/// (mitcad#492); None inside: none.
fn placed_side_lie<K: Kernel>(
    doc: &Document<K>,
    info: &PartInfo,
    j: &JointDef,
    host: &PartInfo,
) -> Option<Option<FrameOverride>> {
    if !info.is_timber() || !host.is_timber() {
        return None;
    }
    let slot = host.mount(mount_name(&j.b.geometry)?)?;
    let own = info.mount(mount_name(&j.a.geometry)?)?;
    let bounds = section_box(doc, info)?;
    let on = section_box(doc, host)?;
    Some(side_lie(slot, own, &bounds, &on))
}

fn on_side<K: Kernel>(
    doc: &Document<K>,
    info: &PartInfo,
    joint: FeatureUid,
    j: &JointDef,
    host: &PartInfo,
) -> Option<Seat> {
    if !host.is_side(mount_name(&j.b.geometry)?) {
        return None;
    }
    let from = info.record.from.unwrap_or_default();
    let offset = if from == SideFrom::Gap {
        side_offset(doc, info.component)?
    } else {
        let (near, far) = reach(doc, info, j, j.a.frame_override.as_ref());
        let slide = value_of(doc, j.position.get(&Motion::Tx).copied());
        offset_of(from, slide, near, far, host.length.map(|(_, l)| l))
    };
    let lie = if let Some(tilt) = info
        .record
        .tilt
        .filter(|t| crate::tilt::is_tilted(Some(*t)))
    {
        SideLie::Tilted(tilt)
    } else if let Some(parallel) = parallel_of(doc, info.component) {
        // A rotation is a few quarter turns: the cast cannot overflow.
        #[allow(clippy::cast_possible_truncation)]
        let quarter = (parallel.rotate / std::f64::consts::FRAC_PI_2).round() as i64;
        SideLie::Contact(quarter)
    } else if placed_side_lie(doc, info, j, host) == Some(j.a.frame_override) {
        SideLie::Placed
    } else {
        SideLie::Kept
    };
    Some(Seat::Side {
        joint,
        from,
        offset,
        lie,
    })
}

/// A corner's shift from the end it is at, in the host's coordinates, as
/// placing it gives it: with the outer corners meeting, and on the end's
/// face flush with the outer side.
struct Corner {
    /// The end's frame turned to the part's axis.
    turned: Transform,
    outer: V3,
    face: V3,
}

fn corner_of<K: Kernel>(
    doc: &Document<K>,
    info: &PartInfo,
    j: &JointDef,
    host: &PartInfo,
    o: &FrameOverride,
) -> Option<Corner> {
    let end = host.mount(mount_name(&j.b.geometry)?)?;
    let [e, _, _, u] = parts(end);
    let d = unit(o.z_axis?)?;
    if dot(d, u).abs() > 1.0 - 1e-9 {
        return None;
    }
    let turned = apply_override(end, &FrameOverride { shift: None, ..*o }).ok()?;
    let own = own_frame_turned(info, j, j.a.frame_override.as_ref())?;
    let to_host = turned
        .after(&alignment(value_of(doc, j.angle), 0.0, j.flip))
        .after(&inverse(&own));
    let bounds = section_box(doc, info)?;
    let on = section_box(doc, host)?;
    let shift = |meets| corner_shift(e, u, d, &on, &bounds, &to_host, 0.0, meets);
    Some(Corner {
        turned,
        outer: shift(true),
        face: shift(false),
    })
}

/// The x axis placing a member at a member's end turns its frame to, so
/// that both lie the same way (mitcad#485); None for others.
fn placed_end_lie<K: Kernel>(
    doc: &Document<K>,
    info: &PartInfo,
    j: &JointDef,
    host: &PartInfo,
) -> Option<Option<V3>> {
    if !info.is_timber() || !host.is_timber() {
        return None;
    }
    let end = host.mount(mount_name(&j.b.geometry)?)?;
    let [_, ex, ey, u] = parts(end);
    let own = info.mount(mount_name(&j.a.geometry)?)?;
    let bounds = section_box(doc, info)?;
    let on = section_box(doc, host)?;
    let bend = j.b.frame_override.and_then(|o| o.z_axis).and_then(unit);
    Some(match bend {
        Some(d) => {
            let hint = [ex, ey, u]
                .into_iter()
                .find(|a| dot(*a, d).abs() < 1.0 - 1e-6)
                .unwrap_or(ex);
            Some(same_lie_x(end, d, hint, own, &bounds, &on).unwrap_or(hint))
        }
        None => same_lie_x(end, u, ex, own, &bounds, &on),
    })
}

/// Whether two axes, either of which may be left out, are one.
fn same_axis(a: Option<V3>, b: Option<V3>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => (0..3).all(|i| (a[i] - b[i]).abs() <= SAME),
        (None, None) => true,
        _ => false,
    }
}

fn on_end<K: Kernel>(
    doc: &Document<K>,
    info: &PartInfo,
    joint: FeatureUid,
    j: &JointDef,
    host: &PartInfo,
) -> Option<Seat> {
    if host.frame_kind(mount_name(&j.b.geometry)?) != "end" {
        return None;
    }
    let o = j.b.frame_override.unwrap_or_default();
    let corner = corner_of(doc, info, j, host, &o).map(|c| {
        let shift = c.turned.apply_vector(o.shift.unwrap_or_default());
        let (outer, face) = (sub(shift, c.outer), sub(shift, c.face));
        // On the end's face it may be set off along its own axis; with the
        // outer corners meeting it is not.
        if crate::geometry::norm(outer) <= SAME {
            (true, [0.0; 3])
        } else {
            (false, face)
        }
    });
    let placed = placed_end_lie(doc, info, j, host)
        .is_some_and(|x| same_axis(x, j.b.frame_override.and_then(|o| o.x_axis)));
    Some(Seat::End {
        joint,
        corner,
        placed,
    })
}

// Seating them again.

/// What seating one profile again writes.
enum Write {
    Occurrence(OccurrenceUid, Transform),
    Joint(FeatureUid, Box<JointDef<ValueInput>>),
    /// A bound length's start, in its frame's axes; the direction too, when
    /// the frame it is given in may have turned.
    Ray(FeatureUid, V3, Option<RayDirection>),
    /// A bound length's start moved along its frame's z.
    Lift(FeatureUid, f64),
    /// A bound length's added length changed.
    Add(FeatureUid, f64),
    /// A profile's length, under its parameter's name in the part.
    Length(FeatureUid, String, ValueInput),
    /// What a member by two points is placed with.
    Points(ComponentUid, serde_json::Value),
    Tilt(
        ComponentUid,
        FeatureUid,
        FeatureUid,
        Box<crate::tilt::Retilt>,
    ),
}

/// Joints in command form.
fn joint_input<K: Kernel>(doc: &Document<K>, joint: FeatureUid) -> Option<JointDef<ValueInput>> {
    match as_input(&doc.feature(joint)?.def, doc.parameters()) {
        FeatureDef::Joint(j) => Some(j),
        _ => None,
    }
}

/// The value of a parameter in a slot of feature `owner`, moved by `by` mm:
/// a number stays one, an expression keeps what it follows.
fn moved_value(state: &DocState, owner: FeatureUid, id: ParamId, by: f64) -> ValueInput {
    let params = &state.parameters;
    let name = params.name(id);
    if by.abs() < 1e-9 {
        return ValueInput::Name(name);
    }
    let Some(own) = params
        .get(id)
        .filter(|_| params.owner(id) == Some(owner))
        .map(|p| p.expression().to_owned())
    else {
        // A parameter of the design: it stays as it is.
        return ValueInput::Name(format!("{name}{}", plus(by)));
    };
    if Expr::parse(&own).is_ok_and(|e| e.is_constant())
        && let Some(value) = params.value(id)
    {
        return ValueInput::Number(value + by);
    }
    let (head, tail) = numeric_tail(&own).unwrap_or_else(|| (format!("({own})"), 0.0));
    ValueInput::Name(format!("{head}{}", plus(tail + by)))
}

/// An expression that ends in a number added or taken away (`d12 / 2 - 15`),
/// apart: what is before it and the number. None for another one.
fn numeric_tail(text: &str) -> Option<(String, f64)> {
    let plain = |c: char| c.is_alphanumeric() || "_ .+-*/()".contains(c);
    if !text.chars().all(plain) {
        return None;
    }
    let at = text.rfind(' ')?;
    let number: f64 = text[at + 1..].parse().ok().filter(|n: &f64| *n >= 0.0)?;
    let before = text[..at].trim_end();
    let (head, sign) = if let Some(head) = before.strip_suffix('+') {
        (head, 1.0)
    } else {
        (before.strip_suffix('-')?, -1.0)
    };
    let head = head.trim_end();
    let mut open = 0i32;
    for c in head.chars() {
        open += match c {
            '(' => 1,
            ')' => -1,
            _ => 0,
        };
        if open < 0 {
            return None;
        }
    }
    (open == 0 && Expr::parse(head).is_ok()).then(|| (head.to_owned(), sign * number))
}

/// Every profile as it stood, planned from the design as it is now and
/// written in one step, with the panels' sizes; those by two points come
/// after it, once the members they run between are placed.
fn seat_again<K: Kernel>(
    doc: &mut Document<K>,
    seats: &[(ComponentUid, Seat)],
    panels: &[PanelSeat],
    label: &str,
) -> Result<(), ModelError> {
    let mut writes = Vec::new();
    for (component, seat) in seats {
        if !matches!(seat, Seat::Points { .. }) {
            writes.extend(seat_writes(doc, *component, seat)?);
        }
    }
    for panel in panels {
        let deeper = slot_depth(doc, panel.on) - panel.depth;
        for edge in &panel.edges {
            let Some((bound, through)) = edge.bound else {
                continue;
            };
            let by = if through {
                behind_of(doc, bound).map_or(0.0, |b| b - edge.behind)
            } else {
                2.0 * deeper
            };
            writes.push(Write::Add(bound, by));
        }
    }
    write_all(doc, writes, label)
}

fn write_all<K: Kernel>(
    doc: &mut Document<K>,
    writes: Vec<Write>,
    label: &str,
) -> Result<(), ModelError> {
    if writes.is_empty() {
        return Ok(());
    }
    doc.apply(|state| {
        for write in writes {
            match write {
                Write::Occurrence(uid, t) => {
                    if let Some(o) = state.assembly.occurrence_mut(uid) {
                        o.transform = t;
                    }
                }
                Write::Joint(joint, def) => {
                    state.edit_feature(joint, &FeatureDef::Joint(*def))?;
                }
                Write::Ray(bound, start, direction) => edit_bound(state, bound, |b| {
                    for (axis, value) in [
                        (ShiftAxis::X, start[0]),
                        (ShiftAxis::Y, start[1]),
                        (ShiftAxis::Z, start[2]),
                    ] {
                        if value.abs() > 1e-12 {
                            b.from.shift.insert(axis, ValueInput::Number(value));
                        } else {
                            b.from.shift.remove(&axis);
                        }
                    }
                    if let Some(direction) = direction {
                        b.direction = direction;
                    }
                })?,
                Write::Lift(bound, by) => {
                    let now = bound_value(state, bound, |b| b.from.shift.get(&ShiftAxis::Z));
                    let value = now.map_or(ValueInput::Number(by), |id| {
                        moved_value(state, bound, id, by)
                    });
                    edit_bound(state, bound, |b| {
                        b.from.shift.insert(ShiftAxis::Z, value);
                    })?;
                }
                Write::Add(bound, by) => {
                    if by.abs() <= SAME {
                        continue;
                    }
                    let now = bound_value(state, bound, |b| b.add.as_ref());
                    let value = now.map_or(ValueInput::Number(by), |id| {
                        moved_value(state, bound, id, by)
                    });
                    edit_bound(state, bound, |b| b.add = Some(value))?;
                }
                Write::Length(part, name, value) => edit_part(state, part, |def| {
                    def.parameters.insert(name, value);
                })?,
                Write::Points(component, points) => {
                    if let Some(record) = state
                        .assembly
                        .component_mut(component)
                        .and_then(|c| c.build.as_mut())
                    {
                        record.points = Some(points);
                    }
                }
                Write::Tilt(component, part, joint, tilt) => {
                    write_retilt(state, component, part, joint, &tilt)?;
                }
            }
        }
        Ok((label.to_owned(), ()))
    })
}

/// The parameter in a slot of a bound length.
fn bound_value(
    state: &DocState,
    bound: FeatureUid,
    slot: impl Fn(&mitcad_model::features::bound_length::BoundLengthDef) -> Option<&ParamId>,
) -> Option<ParamId> {
    match &state.entry(bound)?.def {
        FeatureDef::BoundLength(b) => slot(b).copied(),
        _ => None,
    }
}

fn seat_writes<K: Kernel>(
    doc: &Document<K>,
    component: ComponentUid,
    seat: &Seat,
) -> Result<Vec<Write>, ModelError> {
    let Some(info) = doc.part_info(component) else {
        return Ok(Vec::new());
    };
    let bounds = current_bounds(doc.state(), component);
    let mut out = Vec::new();
    match seat {
        Seat::Lying { occurrence, low } => {
            let Some(Seat::Lying { low: now, .. }) = lying(doc, &info) else {
                return Ok(out);
            };
            let by = low - now;
            let Some(path) = doc.placed_in_host(component).filter(|_| by.abs() > SAME) else {
                return Ok(out);
            };
            let Some(o) = doc.assembly().occurrence(*occurrence) else {
                return Ok(out);
            };
            let parent = doc.path_transform(&path[..path.len().saturating_sub(1)]);
            let up = inverse(&parent).apply_vector(scale(crate::geometry::Z, by));
            out.push(Write::Occurrence(
                *occurrence,
                Transform::translation(up).after(&o.transform),
            ));
            // Its length is measured from its start in the host.
            out.extend(bounds.into_iter().map(|b| Write::Lift(b, by)));
        }
        Seat::OnPlane { joint, lift } => {
            let (Some((origin, now)), Some(mut j)) =
                (rest_of(doc, &info), joint_input(doc, *joint))
            else {
                return Ok(out);
            };
            let by = now - lift;
            if by.abs() <= SAME {
                return Ok(out);
            }
            let local = origin_frame(&mut doc.resolver(), &j.b.geometry).map_err(refuse)?;
            if let Some(o) = &j.b.frame_override {
                // Raised by as much as its section reaches further down: one
                // set off its rest stays so.
                let mut o = mitcad_model::internal::joints::absolute_override(&local, o);
                let up = z_axis(&local);
                let at = o.origin.unwrap_or(origin);
                o.origin = Some(add(at, scale(up, by)));
                j.b.frame_override = Some(crate::place::relative_to_geometry(
                    doc,
                    &j.b.geometry,
                    &local,
                    o,
                ));
            }
            out.push(Write::Joint(*joint, Box::new(j)));
            out.extend(bounds.into_iter().map(|b| Write::Lift(b, by)));
        }
        Seat::Side {
            joint,
            from,
            offset,
            lie,
        } => {
            if let SideLie::Tilted(tilt) = lie {
                if let Some(part) = info.part {
                    let plan = doc.plan_retilt(&info, *tilt, None, None, None)?;
                    out.push(Write::Tilt(component, part, *joint, Box::new(plan)));
                }
                return Ok(out);
            }
            let Some((now, host)) = joint_of(doc, &info)
                .and_then(|(uid, j)| Some((j.clone(), part_at(doc, uid, &j.b.occurrence.0)?)))
            else {
                return Ok(out);
            };
            let own = match lie {
                SideLie::Contact(quarter) => match (section_box(doc, &info), info.mount("end_a")) {
                    (Some(section), Some(end)) => Some(contact_override(&section, end, *quarter)),
                    _ => now.a.frame_override,
                },
                SideLie::Placed => {
                    placed_side_lie(doc, &info, &now, &host).unwrap_or(now.a.frame_override)
                }
                SideLie::Kept | SideLie::Tilted(_) => now.a.frame_override,
            };
            // Between others on the side: once they are placed.
            let by = if *from == SideFrom::Gap {
                0.0
            } else {
                let (near, far) = reach(doc, &info, &now, own.as_ref());
                let length = host.length.map(|(_, l)| l);
                let slide = value_of(doc, now.position.get(&Motion::Tx).copied());
                slide_of(*from, *offset, near, far, length)? - slide
            };
            out.extend(slid(doc, *joint, by, |j| j.a.frame_override = own));
        }
        Seat::End {
            joint,
            corner,
            placed,
        } => {
            let Some((now, host)) = joint_of(doc, &info)
                .and_then(|(uid, j)| Some((j.clone(), part_at(doc, uid, &j.b.occurrence.0)?)))
            else {
                return Ok(out);
            };
            let mut o = now.b.frame_override.unwrap_or_default();
            if *placed && let Some(x) = placed_end_lie(doc, &info, &now, &host) {
                o.x_axis = x;
            }
            let mut ray = None;
            if let Some((outer, off)) = corner
                && let Some(c) = corner_of(doc, &info, &now, &host, &o)
                && let Some(end) = mount_name(&now.b.geometry).and_then(|n| host.mount(n))
            {
                let shift = add(if *outer { c.outer } else { c.face }, *off);
                o.shift = Some(inverse(&c.turned).apply_vector(shift));
                let into = inverse(end);
                ray = Some((
                    into.apply_vector(shift),
                    RayDirection::Vector(into.apply_vector(z_axis(&c.turned))),
                ));
            }
            let Some(mut j) = joint_input(doc, *joint) else {
                return Ok(out);
            };
            let o = (o != FrameOverride::default()).then_some(o);
            if j.b.frame_override != o {
                j.b.frame_override = o;
                out.push(Write::Joint(*joint, Box::new(j)));
            }
            if let Some((start, direction)) = ray {
                out.extend(
                    bounds
                        .into_iter()
                        .map(|b| Write::Ray(b, start, Some(direction))),
                );
            }
        }
        Seat::Along { joint, lie, line } => {
            let section = section_box(doc, &info);
            let line = line.map(|l| (l.rotate, l.align));
            let (angle, shift) = turn_and_shift(section.as_ref(), *lie, line);
            let Some(mut j) = joint_input(doc, *joint) else {
                return Ok(out);
            };
            let was = value_of(doc, joint_of(doc, &info).and_then(|(_, j)| j.angle));
            if (was - angle).abs() > 1e-12 {
                j.angle = (angle.abs() > 1e-12).then_some(ValueInput::Number(angle));
            }
            j.b.frame_override = Some(FrameOverride {
                shift: Some(shift),
                ..FrameOverride::default()
            });
            out.push(Write::Joint(*joint, Box::new(j)));
        }
        Seat::Points { trimmed, off } => {
            let Some(mut base) = placed_by_points(&info) else {
                return Ok(out);
            };
            // Its points go with the face it lies on.
            let by = off
                .zip(off_plane(doc, &base))
                .map(|(was, (now, up))| scale(up, was - now))
                .filter(|by| crate::geometry::norm(*by) > SAME);
            if let Some(by) = by {
                let start = base.at.as_mut().and_then(|a| a.point.as_mut());
                let end = base.to.as_mut().map(|t| &mut t.point);
                for point in start.into_iter().chain(end) {
                    *point = add(*point, by);
                }
            }
            let plan = doc.plan_place_between(&base, Some(component))?;
            out.extend(planned_writes(doc, &info, &plan)?);
            if *trimmed
                && let (Some(part), Some(meta), LengthPlan::Value(value, _)) =
                    (info.part, &plan.source.meta.length, &plan.length)
            {
                out.push(Write::Length(part, meta.parameter.clone(), value.clone()));
            }
            if by.is_some()
                && let Some(points) = plan.points
            {
                out.push(Write::Points(component, points));
            }
        }
    }
    Ok(out)
}

/// A joint's slide moved by `by` mm with what else `edit` changes; nothing
/// when neither does.
fn slid<K: Kernel>(
    doc: &Document<K>,
    joint: FeatureUid,
    by: f64,
    edit: impl FnOnce(&mut JointDef<ValueInput>),
) -> Option<Write> {
    let mut j = joint_input(doc, joint)?;
    let before = j.clone();
    edit(&mut j);
    if by.abs() > SAME
        && let Some(FeatureDef::Joint(def)) = doc.feature(joint).map(|e| &e.def)
    {
        let value = match def.position.get(&Motion::Tx) {
            Some(id) => moved_value(doc.state(), joint, *id, by),
            None => ValueInput::Number(by),
        };
        j.position.insert(Motion::Tx, value);
    }
    (j != before).then(|| Write::Joint(joint, Box::new(j)))
}

/// A profile where a plan puts it, its joint, its bound lengths (measured
/// from where it starts now) and its own values staying.
fn planned_writes<K: Kernel>(
    doc: &Document<K>,
    info: &PartInfo,
    plan: &Plan,
) -> Result<Vec<Write>, ModelError> {
    let mut out = Vec::new();
    match &plan.spot {
        Spot::Grounded(t) => {
            let path = doc.placed_in_host(info.component).unwrap_or_default();
            if let Some(occurrence) = path.last() {
                let parent = doc.path_transform(&path[..path.len() - 1]);
                out.push(Write::Occurrence(*occurrence, inverse(&parent).after(t)));
                // Its length is measured from its start in the host.
                if !same_place(&doc.path_transform(&path), t) {
                    out.extend(
                        current_bounds(doc.state(), info.component)
                            .into_iter()
                            .filter(|b| {
                                bound_from(doc, *b).is_some_and(|(from, _)| {
                                    from.occurrence.0.is_empty()
                                        && from.geometry == GeomRef::Origin(OriginDatum::Xy)
                                })
                            })
                            .map(|b| Write::Ray(b, t.translation, None)),
                    );
                }
            }
        }
        Spot::Joint(planned) => {
            let gone = || refuse(format!("{} has no joint", info.name));
            let joint = info.record.joint.ok_or_else(gone)?;
            let mut j = joint_input(doc, joint).ok_or_else(gone)?;
            j.b.frame_override = planned.b.frame_override;
            j.a.frame_override = planned.own_override;
            if let Some((motion, value, _)) = &planned.slide_value {
                j.position.insert(*motion, value.clone());
            }
            out.push(Write::Joint(joint, Box::new(j)));
            // One measured from the joint's slide follows it.
            if let Some(ray) = planned.ray.as_ref().filter(|r| !r.shift_by_joint) {
                out.extend(
                    current_bounds(doc.state(), info.component)
                        .into_iter()
                        .map(|b| Write::Ray(b, ray.shift, Some(ray.direction))),
                );
            }
        }
    }
    Ok(out)
}

/// A spacing set laid out for its members' new section: each where the
/// layout puts it, or the set made again when it takes another count or a
/// ripped board.
fn lay_out_set<K: Kernel>(
    doc: &mut Document<K>,
    lead: ComponentUid,
    label: &str,
) -> Result<(), ModelError> {
    let def: Option<SetDef> = doc
        .part_info(lead)
        .and_then(|i| i.record.spacing)
        .and_then(|v| serde_json::from_value(v).ok());
    let Some(def) = def else {
        return Ok(());
    };
    let members = doc.set_members(lead);
    let set = doc.plan_set(&def.base, &def.spacing)?;
    let ripped = members.iter().any(|m| {
        doc.part_info(*m)
            .and_then(|i| i.def)
            .is_some_and(|d| d.cuts.iter().any(|c| c.kind == "rip"))
    });
    if set.plans.len() != members.len()
        || set.rip.is_some()
        || ripped
        || def.base.tilt.is_some()
        || def.spacing.fastener.is_some()
    {
        doc.edit_set(lead, &SpacingInput::default(), None, &BTreeMap::new())?;
        return Ok(());
    }
    let mut writes = Vec::new();
    for (member, plan) in members.iter().zip(&set.plans) {
        if let Some(info) = doc.part_info(*member) {
            writes.extend(planned_writes(doc, &info, plan)?);
        }
    }
    write_all(doc, writes, label)
}

/// The end cuts of a set's members as they were before it was laid out
/// again; those the layout gives stay.
fn keep_ends<K: Kernel>(
    doc: &mut Document<K>,
    ends: &[(FeatureUid, Ends<ValueInput>)],
    label: &str,
) -> Result<(), ModelError> {
    let lost: Vec<&(FeatureUid, Ends<ValueInput>)> = ends
        .iter()
        .filter(|(part, ends)| {
            let now = doc.feature(*part).map(|e| &e.def);
            matches!(now, Some(FeatureDef::DerivedPart(def))
                if (def.ends.a.is_none() && ends.a.is_some())
                    || (def.ends.b.is_none() && ends.b.is_some()))
        })
        .collect();
    if lost.is_empty() {
        return Ok(());
    }
    doc.apply(|state| {
        // The angles' own parameters went with the cuts: their values.
        for (part, ends) in lost {
            let known =
                |cut: &mitcad_model::features::derived_part::EndCut<ValueInput>| match &cut.angle {
                    ValueInput::Name(name) => state.parameters.find(name).is_some(),
                    ValueInput::Number(_) => true,
                };
            let (a, b) = (
                ends.a.clone().filter(|c| known(c)),
                ends.b.clone().filter(|c| known(c)),
            );
            edit_part(state, *part, |def| {
                def.ends.a = def.ends.a.take().or(a);
                def.ends.b = def.ends.b.take().or(b);
            })?;
        }
        Ok((label.to_owned(), ()))
    })
}

/// The profiles in the middle of a free stretch, now that those around
/// them are placed.
fn seat_between<K: Kernel>(
    doc: &mut Document<K>,
    seats: &[(ComponentUid, Seat)],
    label: &str,
) -> Result<(), ModelError> {
    for (component, seat) in seats {
        let Seat::Side {
            joint,
            from: SideFrom::Gap,
            offset,
            ..
        } = seat
        else {
            continue;
        };
        let Some(info) = doc.part_info(*component) else {
            continue;
        };
        let Some((uid, j)) = joint_of(doc, &info) else {
            continue;
        };
        let length = part_at(doc, uid, &j.b.occurrence.0).and_then(|h| h.length);
        let (near, far) = reach(doc, &info, &j, j.a.frame_override.as_ref());
        let middle = (near + far) / 2.0;
        let slide = value_of(doc, j.position.get(&Motion::Tx).copied());
        let gap = crate::gap::gap_of_part(
            &*doc,
            *component,
            &info.name,
            &j,
            slide + middle,
            length.map(|(_, l)| l),
            None,
        )?;
        let by = gap.middle() + offset - middle - slide;
        let write = slid(doc, *joint, by, |_| {});
        write_all(doc, write.into_iter().collect(), label)?;
    }
    Ok(())
}

// Panels.

fn slot_depth<K: Kernel>(doc: &Document<K>, component: ComponentUid) -> f64 {
    doc.part_info(component)
        .map_or(0.0, |i| i.meta.slot_depth())
}

/// A mount frame a feature names on a Build part, in the host's
/// coordinates, with the part and where it is.
fn frame_in_host<K: Kernel>(
    doc: &Document<K>,
    feature: FeatureUid,
    path: &[OccurrenceUid],
    geometry: &GeomRef,
) -> Option<(Transform, PartInfo, Transform)> {
    let info = part_at(doc, feature, path)?;
    let placement = doc.path_transform(path);
    let frame = placement.after(info.mount(mount_name(geometry)?)?);
    Some((frame, info, placement))
}

fn bound_from<K: Kernel>(doc: &Document<K>, bound: FeatureUid) -> Option<(BoundFrom, BoundMode)> {
    match &doc.feature(bound)?.def {
        FeatureDef::BoundLength(b) => Some((b.from.clone(), b.mode)),
        _ => None,
    }
}

/// How far the profile a bound length starts at reaches behind the frame
/// it starts from.
fn behind_of<K: Kernel>(doc: &Document<K>, bound: FeatureUid) -> Option<f64> {
    let (from, _) = bound_from(doc, bound)?;
    let (frame, info, placement) = frame_in_host(doc, bound, &from.occurrence.0, &from.geometry)?;
    let bounds = section_box(doc, &info)?;
    Some(-box_along(&bounds, &placement, frame.translation, z_axis(&frame)).0)
}

/// How far the near edge of a panel is from a frame along its z.
fn near_edge<K: Kernel>(doc: &Document<K>, panel: ComponentUid, frame: &Transform) -> Option<f64> {
    let placement = doc.path_transform(&doc.placed_in_host(panel)?);
    let bounds = doc.part_bounds(panel)?;
    Some(box_along(&bounds, &placement, frame.translation, z_axis(frame)).0)
}

/// The frame a panel's edge is measured from, now.
fn edge_frame<K: Kernel>(
    doc: &Document<K>,
    panel: &PanelSeat,
    edge: &PanelEdge,
) -> Option<Transform> {
    let (feature, path, geometry) = match edge.bound {
        Some((bound, _)) => {
            let (from, _) = bound_from(doc, bound)?;
            (bound, from.occurrence, from.geometry)
        }
        None => match &doc.feature(panel.joint)?.def {
            FeatureDef::Joint(j) => (panel.joint, j.b.occurrence.clone(), j.b.geometry.clone()),
            _ => return None,
        },
    };
    frame_in_host(doc, feature, &path.0, &geometry).map(|(frame, ..)| frame)
}

/// The panels in or on frames of profiles that change.
fn read_panels<K: Kernel>(doc: &Document<K>, swapped: &BTreeSet<ComponentUid>) -> Vec<PanelSeat> {
    doc.build_parts_info()
        .into_iter()
        .filter(|i| i.record.role == BuildRole::Panel)
        .filter_map(|info| {
            let (joint, j) = joint_of(doc, &info)?;
            let on = part_at(doc, joint, &j.b.occurrence.0)?;
            let bounds = current_bounds(doc.state(), info.component);
            let touches = |bound: &FeatureUid| {
                let ends = match doc.feature(*bound).map(|e| &e.def) {
                    Some(FeatureDef::BoundLength(b)) => {
                        [b.from.occurrence.clone(), b.to.occurrence.clone()]
                    }
                    _ => return false,
                };
                ends.iter()
                    .filter_map(|path| part_at(doc, *bound, &path.0))
                    .any(|p| swapped.contains(&p.component))
            };
            if !swapped.contains(&on.component) && !bounds.iter().any(touches) {
                return None;
            }
            let mut edges = Vec::new();
            let mut measured = false;
            for bound in bounds {
                let (from, mode) = bound_from(doc, bound)?;
                measured |= from.geometry == j.b.geometry;
                let (frame, ..) = frame_in_host(doc, bound, &from.occurrence.0, &from.geometry)?;
                edges.push(PanelEdge {
                    bound: Some((bound, mode == BoundMode::Through)),
                    near: near_edge(doc, info.component, &frame)?,
                    behind: behind_of(doc, bound)?,
                });
            }
            // Lying on the profile's face, or of a fixed size: held from the
            // frame it is joined to as well. (A bound length through the
            // profiles starts at that frame, but runs across it.)
            if !measured
                || edges
                    .iter()
                    .any(|e| e.bound.is_some_and(|(_, through)| through))
            {
                let (frame, ..) = frame_in_host(doc, joint, &j.b.occurrence.0, &j.b.geometry)?;
                edges.push(PanelEdge {
                    bound: None,
                    near: near_edge(doc, info.component, &frame)?,
                    behind: 0.0,
                });
            }
            Some(PanelSeat {
                component: info.component,
                joint,
                on: on.component,
                depth: on.meta.slot_depth(),
                edges,
            })
        })
        .collect()
}

/// Every panel at its place in the frame as it is now: its edges as deep
/// in the slots as the new ones let them, on a face flush with its outer
/// sides.
fn move_panels<K: Kernel>(
    doc: &mut Document<K>,
    panels: &[PanelSeat],
    label: &str,
) -> Result<(), ModelError> {
    let mut writes = Vec::new();
    for panel in panels {
        let deeper = slot_depth(doc, panel.on) - panel.depth;
        let mut by = [0.0; 3];
        for edge in &panel.edges {
            let Some(frame) = edge_frame(doc, panel, edge) else {
                continue;
            };
            let Some(now) = near_edge(doc, panel.component, &frame) else {
                continue;
            };
            let wanted = match edge.bound {
                Some((bound, true)) => {
                    edge.near - behind_of(doc, bound).map_or(0.0, |b| b - edge.behind)
                }
                Some((_, false)) => edge.near - deeper,
                None => edge.near,
            };
            by = add(by, scale(z_axis(&frame), wanted - now));
        }
        if crate::geometry::norm(by) <= SAME {
            continue;
        }
        let Some(mut j) = joint_input(doc, panel.joint) else {
            continue;
        };
        let path = j.b.occurrence.0.clone();
        let Some(o) = j.b.frame_override.as_mut() else {
            continue;
        };
        if let Some(origin) = o.origin {
            let local = inverse(&doc.path_transform(&path)).apply_vector(by);
            o.origin = Some(add(origin, local));
            writes.push(Write::Joint(panel.joint, Box::new(j)));
        }
    }
    write_all(doc, writes, label)
}

/// The timber joints of the members that changed, cut anew from where the
/// members are (`build_edit`'s `cuts` `refit`).
fn cut_joinery_again<K: Kernel>(
    doc: &mut Document<K>,
    swaps: &[Swap],
    label: &str,
    warnings: &mut Vec<String>,
) -> Result<(), ModelError> {
    for swap in swaps {
        let cut = doc
            .part_info(swap.component)
            .and_then(|i| i.def)
            .is_some_and(|d| d.cuts.iter().any(|c| c.kind != "rip"));
        if !cut {
            continue;
        }
        match doc.refit_plan(swap.component) {
            Ok(parts) => doc.apply(|state| {
                for (part, cuts) in parts {
                    edit_part(state, part, |def| def.cuts = cuts)?;
                }
                Ok((label.to_owned(), ()))
            })?,
            Err(ModelError::Cancelled) => return Err(ModelError::Cancelled),
            Err(error) => warnings.push(format!(
                "{}: its timber joints stay as they were cut ({error})",
                swap.name
            )),
        }
    }
    Ok(())
}

// What is on the profiles.

/// The connectors, fasteners, caps, carriages and mounted components on the
/// profiles that changed: placed again where they fit, else named in the
/// warnings where they stay.
fn place_what_is_on<K: Kernel>(
    doc: &mut Document<K>,
    swapped: &BTreeSet<ComponentUid>,
    warnings: &mut Vec<String>,
) -> Result<(), ModelError> {
    for component in in_timeline_order(
        doc,
        doc.assembly().components.iter().map(|c| c.uid).collect(),
    ) {
        let Some(info) = doc
            .part_info(component)
            // (Caps and frame plates follow their members by themselves.)
            .filter(|i| {
                !matches!(
                    i.record.role,
                    BuildRole::Profile | BuildRole::EndCap | BuildRole::FramePlate
                )
            })
        else {
            continue;
        };
        let mut on: Vec<PartInfo> = joint_of(doc, &info)
            .and_then(|(uid, j)| part_at(doc, uid, &j.b.occurrence.0))
            .into_iter()
            .collect();
        if let Some(junction) = &info.record.junction {
            for side in junction.split('|') {
                let part = side
                    .split(':')
                    .next()
                    .and_then(|c| c.parse::<ComponentUid>().ok())
                    .filter(|c| !on.iter().any(|p| p.component == *c));
                on.extend(part.and_then(|c| doc.part_info(c)));
            }
        }
        if !on.iter().any(|p| swapped.contains(&p.component)) {
            continue;
        }
        let misfit = on
            .iter()
            .find(|p| swapped.contains(&p.component) && !info.meta.fits(p.meta.system.as_ref()));
        if let Some(profile) = misfit {
            let fits: Vec<String> = info.meta.systems.iter().map(|s| s.label()).collect();
            warnings.push(format!(
                "{} stays where it is, but does not fit {}: it fits {}, {} is {}",
                info.name,
                profile.name,
                fits.join(", "),
                profile.name,
                profile
                    .meta
                    .system
                    .as_ref()
                    .map_or_else(|| "of no system".to_owned(), |s| s.label())
            ));
            continue;
        }
        // (Each takes back what it did when it fails: the part then stays.)
        let again: Result<(), ModelError> = match info.record.role {
            BuildRole::Connector if info.record.junction.is_some() => doc
                .taken_back_if_failed(|doc| crate::connect::place_connector_again(doc, component)),
            BuildRole::Mounted => doc.taken_back_if_failed(|doc| {
                let made = doc.build_mount_again(component, &serde_json::json!({}))?;
                warnings.extend(made.warnings);
                Ok(())
            }),
            _ => Ok(()),
        };
        match again {
            Err(ModelError::Cancelled) => return Err(ModelError::Cancelled),
            Err(error) => warnings.push(format!(
                "{} stays where it is: it could not be placed again on the new part ({error})",
                info.name
            )),
            Ok(()) => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_at_the_end_of_an_expression_is_taken_apart() {
        let tail = |text: &str| numeric_tail(text);
        assert_eq!(tail("d12 / 2 - 15"), Some(("d12 / 2".to_owned(), -15.0)));
        assert_eq!(tail("(width) + 7.5"), Some(("(width)".to_owned(), 7.5)));
        // No sum of its own at the top.
        assert_eq!(tail("d12 * (a - 15)"), None);
        assert_eq!(tail("d12 * 15"), None);
        assert_eq!(tail("(a - 15"), None);
        assert_eq!(tail("width"), None);
        // A choice's last branch is not the whole.
        assert_eq!(tail("if(a > 1; b; c) ? 1 : d - 15"), None);
    }
}
