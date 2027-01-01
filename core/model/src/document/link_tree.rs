// SPDX-License-Identifier: MIT
//! A whole design linked with its components (mitcad#2209).
//!
//! Insert Component, linked, of a whole design that has components keeps
//! the design's structure, read only: the linked component holds the
//! bodies of the design's root (a base feature that may hold none), each
//! component of the design becomes a component of its own placed in it
//! (or in another of them) as the design places it, holding the
//! component's own bodies as a base feature, and the design's joints,
//! as-built joints and rigid groups come along as features of the
//! components they belong to, their occurrences grounded as the design
//! grounds them. Supported constraint sets and motion links come along
//! too (mitcad#2252): a motion link whose coupling has numbers for sizes
//! and both of whose joints come along, its joints those made here. A
//! joint's origins become fixed planes at the frames the
//! design gives them, its values numbers, so that nothing of it depends
//! on the design's history. [`crate::assembly::LinkTree`] records what was
//! made for what, by the design's uids.
//!
//! The design is read at rest (mitcad#2695, [`at_rest`]): each free
//! motion of its joints at its rest value, else at 0 within its limits
//! (the lower limit when 0 is below it), so that a drive or a drag saved
//! in the file moves neither the placements read nor the joints made
//! here. A flexible occurrence's own values still place it. A mechanism
//! of the design (relationships joined through the occurrences they join
//! and through motion links) with a relationship that does not hold at
//! rest, which holds with the drives and drags the file has, keeps those
//! instead (mitcad#2902, [`rest_pose`]), with a line saying so: rest
//! values that cannot hold together (a closed loop that cannot close with
//! every free motion at rest) would otherwise leave its relationships out,
//! and the parts they place would come in loose.
//!
//! A design linked with options (mitcad#2695, `link_tree_options.rs`) is
//! read in its row and values instead of as the file has it. An occurrence
//! the design shows by a condition takes the condition's visibility each
//! time the design is read; the others keep the visibility this design
//! gives them.
//!
//! None of it can be changed here ([`DocState::editable`] refuses the
//! components, so their features and occurrences, and the joints of the
//! linked component itself): it changes only with the file. An occurrence
//! of the linked component can be made Flexible as any subassembly's
//! (mitcad#1793, mitcad#2016): its joints then move in its parent for it
//! alone, and the parent's joints may join the design's parts.
//!
//! Reading the file again (Update Link, Update All Links, opening the
//! design) updates everything in place: bodies, placements, grounding,
//! joints (whose uids stay, so a flexible occurrence keeps its own values
//! of them, within their new limits), new components, occurrences and
//! joints come in, and those the design no longer has go. The joints and
//! the other relationships take their names there with their definitions,
//! unless they were renamed here (mitcad#7367, `linked_feature_names.rs`).
//! A part gone that a feature of this design uses (a joint of the parent on
//! it) stays where it was, with its saved bodies and a message; a flexible
//! occurrence's own values of a joint gone are dropped with a message.
//! The design's components and occurrences are followed by their numbers
//! there, which it gives to no others once a file has had them, also after
//! an undo (mitcad#6877, mitcad#6879, `parameter_numbers.rs`) or when an
//! older version is restored (mitcad#6880, `file/parameter_numbers.rs`).
//!
//! Choosing parts on a tree prunes its components and relationships.
//! A design without components, a link initially inserted with chosen
//! parts (mitcad#2130), and links saved before keep the flat form: the
//! bodies as one base feature.
//!
//! A design whose root holds nothing of its own and one component (a new
//! design's shape: the root and Component1, mitcad#2429) comes in as that
//! component, without the root's level: the linked component stands for
//! it ([`LinkTop`], [`single_component`]), its occurrence placed where the
//! insert places it composed with the component's placement in the
//! design. Read again while the design keeps that shape, it stays so; once
//! the design has root content or more components, the design's whole
//! structure comes in, with a line saying so. Chosen parts keep their
//! paths from the design's root; the selection starts below the one
//! component. The one component then gets
//! a component of its own inside the linked one, which takes the base
//! feature of its bodies and the joints made for its own as they are, and
//! the references of this design to its parts follow it (mitcad#2441,
//! `DocState::open_top`): a joint or pick of `part:1/Key:1` names
//! `part:1/Component1:1/Key:1`, one on the bodies of `part:1` names
//! `part:1/Component1:1`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use super::board_link::board_properties;
use super::copy::CopySource;
use super::linked_looks::SourceLook;
use super::mounts::SourceMount;
use super::unbuilt_bodies::{UnbuiltRoot, unbuilt_root_bodies};
use super::{ComponentCopy, DocState, Document, ModelError, invalid};
use crate::assembly::{
    Assembly, ExternalLink, Flex, Instance, LinkPart, LinkTop, LinkTree, LinkedComponent,
    LinkedFeature, LinkedOccurrence,
};
use crate::constraints::GeoKind;
use crate::ended_placements::EndedBelow;
use crate::exchange::ImportBody;
use crate::features::{
    BaseBody, BaseDef, FeatureDef, GeomRef, JointOrigin, OccurrencePath, References, ValueInput,
};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::joints::Motion;
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::policy::Policy;
use crate::transform::Transform;

/// A design read to link with its components: its root's own bodies and
/// mount frames, its components, occurrences and joints.
pub(super) struct TreeRead {
    /// The root's own visible bodies, in its coordinates, and what the
    /// design gives each (mitcad#1921). Among them the saved shapes of the
    /// chosen ones whose features failed, which it gives nothing now
    /// (mitcad#7200, [`TreeRead::kept_root`]).
    pub root: Vec<BaseBody>,
    pub root_looks: Vec<SourceLook>,
    /// The design's mount frames (mitcad#525), as a flat link has them.
    pub mounts: Vec<SourceMount>,
    pub components: Vec<ReadComponent>,
    pub occurrences: Vec<ReadOccurrence>,
    pub features: Vec<ReadFeature>,
    pub parts: Option<Vec<LinkPart>>,
    pub messages: Vec<String>,
    /// Read as its one component (mitcad#2429): "the root" above is that
    /// component, its components those placed in it.
    pub top: Option<LinkTop>,
    /// The purchased items the linked component lists per placement
    /// (mitcad#2941) and its flow data (mitcad#7193): the design's root's
    /// (and its one component's), none for chosen parts.
    pub root_given: super::given_facts::GivenFacts,
}

impl TreeRead {
    /// The numbers of the root's bodies that are saved shapes: those of the
    /// chosen parts whose features failed (mitcad#7200).
    fn kept_root(&self) -> BTreeSet<u32> {
        let gone: BTreeSet<String> = self
            .parts
            .iter()
            .flatten()
            .filter(|part| part.gone)
            .filter_map(|part| part.body.map(|body| body.to_string()))
            .collect();
        self.root
            .iter()
            .filter(|b| b.source.as_ref().is_some_and(|s| gone.contains(&s.body)))
            .filter_map(|b| b.number)
            .collect()
    }

    /// Whether the design gives any of its bodies a grain direction
    /// (mitcad#7659).
    pub(super) fn gives_grain(&self) -> bool {
        std::iter::once(&self.root_looks)
            .chain(self.components.iter().map(|c| &c.looks))
            .any(|looks| super::linked_looks::gives_grain(looks))
    }
}

/// A component of the design placed in it, with its own visible bodies in
/// its coordinates.
pub(super) struct ReadComponent {
    pub source: ComponentUid,
    variant: Variant,
    previous: Option<ComponentUid>,
    pub name: String,
    pub policy: Policy,
    pub bodies: Vec<BaseBody>,
    pub looks: Vec<SourceLook>,
    /// Its properties from a linked board's file (source `pcb`,
    /// mitcad#2648), which the component made for it follows; none for a
    /// design file's.
    pub properties: Vec<crate::properties::PropertyGroup>,
    /// The purchased items it lists per placement in the design
    /// (mitcad#2941) and its flow data (mitcad#7193), which the component
    /// made for it keeps.
    pub given: super::given_facts::GivenFacts,
    /// The design has it from a library (mitcad#7679).
    library: bool,
    /// The file the design links it from in turn (mitcad#8096).
    nested: Option<crate::assembly::NestedLink>,
}

/// An occurrence of the design: where the design places it at its marker.
pub(super) struct ReadOccurrence {
    pub source: OccurrenceUid,
    component: Variant,
    parent: Variant,
    previous: Option<OccurrenceUid>,
    pub transform: Transform,
    pub visible: bool,
    /// Shown by a condition of the design (mitcad#2695): its visibility
    /// follows the design each time the design is read.
    pub conditioned: bool,
    pub transparent: bool,
    pub grounded: bool,
    /// Flexible in the design, with its own values (mitcad#1805), by the
    /// design's uids.
    pub flexible: Option<Flex>,
}

/// A joint, as-built joint or rigid group of the design: its definition
/// with numbers for values and fixed planes for origins, its paths still
/// the design's occurrences.
pub(super) struct ReadFeature {
    pub source: FeatureUid,
    pub name: String,
    component: Variant,
    pub def: FeatureDef<ValueInput>,
}

/// A linked design kept with its components, read again: the component,
/// the file's digest and name, and what was read (None: nothing is read
/// again, only the options change, mitcad#2695).
pub(super) struct TreeUpdate {
    pub component: ComponentUid,
    pub digest: String,
    pub file: String,
    pub read: Option<TreeRead>,
    pub envelopes: Vec<(FeatureUid, Vec<BaseBody>)>,
    /// Linked with options (mitcad#2695): the options it is read in now,
    /// with the source the design keeps for them when that changed.
    pub options: Option<super::link_tree_options::OptionsRead>,
    /// What failed in the design as it was read (mitcad#7658); not taken
    /// when nothing was.
    pub failures: Vec<crate::source_failures::SourceFailure>,
}

/// Whether a whole design linked now keeps its components: it has
/// components placed in its root.
pub(super) fn has_components(source: &DocState) -> bool {
    source
        .assembly
        .children(ComponentUid::ROOT)
        .any(|o| o.pattern.is_none())
}

/// Whether a library part linked now keeps its components (mitcad#2911):
/// its design has components placed in its root and a joint (or an
/// as-built joint) that holds them, which then comes along so that the
/// part moves as the design's joints let it (a hinge that opens). A
/// library design without joints comes in flat, as before.
pub(super) fn library_keeps_components(source: &DocState) -> bool {
    has_components(source)
        && source.features[..source.marker].iter().any(|f| {
            !f.suppressed && matches!(f.def, FeatureDef::Joint(_) | FeatureDef::AsBuiltJoint(_))
        })
}

/// The design `source` at rest (mitcad#2695), as a design linked with its
/// components reads it: its joints' drives (`position`) and drags
/// (`start`) left out, each free motion of a joint starting at its rest
/// value, else at 0 within its limits (the lower limit when 0 is below
/// it, the upper when 0 is above it); an as-built joint, which stands at
/// 0 without a position, is held at its rest value or at that limit. A
/// flexible occurrence of the design keeps its own values.
fn at_rest(source: &DocState) -> DocState {
    at_rest_but(source, &BTreeSet::new())
}

/// [`at_rest`] but for the joints `kept`, which keep their drives and
/// drags as the file has them (mitcad#2902, [`rest_pose`]).
fn at_rest_but(source: &DocState, kept: &BTreeSet<FeatureUid>) -> DocState {
    let mut posed = source.clone();
    let params = &source.parameters;
    let value = |id: Option<ParamId>| id.and_then(|id| params.value(id));
    for f in &mut posed.features {
        if kept.contains(&f.uid) {
            continue;
        }
        let mut def = f.def.clone();
        let changed = match &mut def {
            FeatureDef::Joint(j) => {
                let mut start = BTreeMap::new();
                for motion in j.kind.motions(j.slide_axis) {
                    let limit = j.limits.get(&motion);
                    let rest = limit.and_then(|l| value(l.rest));
                    let min = limit.and_then(|l| value(l.min));
                    let max = limit.and_then(|l| value(l.max));
                    let held = rest.unwrap_or_else(|| {
                        0.0_f64
                            .max(min.unwrap_or(f64::NEG_INFINITY))
                            .min(max.unwrap_or(f64::INFINITY))
                    });
                    start.insert(motion, held);
                }
                let changed = !j.position.is_empty() || j.start != start;
                j.position.clear();
                j.start = start;
                changed
            }
            FeatureDef::AsBuiltJoint(j) => {
                let mut position = BTreeMap::new();
                for motion in j.kind.motions(j.slide_axis) {
                    let Some(limit) = j.limits.get(&motion) else {
                        continue;
                    };
                    let held = limit.rest.or_else(|| {
                        if value(limit.min).is_some_and(|min| min > 0.0) {
                            limit.min
                        } else if value(limit.max).is_some_and(|max| max < 0.0) {
                            limit.max
                        } else {
                            None
                        }
                    });
                    if let Some(id) = held {
                        position.insert(motion, id);
                    }
                }
                let changed = j.position != position;
                j.position = position;
                changed
            }
            _ => false,
        };
        if changed {
            Arc::make_mut(f).def = def;
        }
    }
    posed
}

/// Whether a feature is a relationship a linked tree reads: a joint, an
/// as-built joint, a constraint set or a motion link.
fn is_relation(def: &FeatureDef) -> bool {
    matches!(
        def,
        FeatureDef::Joint(_)
            | FeatureDef::AsBuiltJoint(_)
            | FeatureDef::ConstraintSet(_)
            | FeatureDef::MotionLink(_)
    )
}

/// The relationships of an evaluated design that hold.
fn holding_relations<S>(
    state: &DocState,
    result: &crate::recompute::Recomputed<S>,
) -> BTreeSet<FeatureUid> {
    result
        .results
        .iter()
        .filter(|r| r.status.is_ok())
        .filter(|r| state.entry(r.uid).is_some_and(|e| is_relation(&e.def)))
        .map(|r| r.uid)
        .collect()
}

/// The joints and as-built joints of the mechanisms of `source` that the
/// relationships `failing` belong to (mitcad#2902): the relationships
/// before the marker joined to them through the occurrences they join
/// (the top-level occurrences of their paths in their component, a rigid
/// group's members joining its occurrences) and through motion links.
fn mechanism_joints(source: &DocState, failing: &BTreeSet<FeatureUid>) -> BTreeSet<FeatureUid> {
    type Part = (ComponentUid, OccurrenceUid);
    let mut parts_of = BTreeMap::<FeatureUid, Vec<Part>>::new();
    let mut linked = Vec::<(FeatureUid, FeatureUid)>::new();
    let end = source.marker.min(source.features.len());
    let active = || source.features[..end].iter().filter(|f| !f.suppressed);
    // Fixed occurrences join nothing: grounded ones, and those a rigid
    // group joins to one.
    let a = &source.assembly;
    let mut fixed: BTreeSet<OccurrenceUid> = a
        .occurrences
        .iter()
        .filter(|o| o.grounded)
        .map(|o| o.uid)
        .collect();
    for f in active() {
        // Groups of occurrences placed in their component (not of the parts
        // of a Flexible placement, mitcad#4009).
        if let FeatureDef::RigidGroup(g) = &f.def
            && let Some(members) = g.joined_in_component()
            && members.iter().any(|o| fixed.contains(o))
        {
            fixed.extend(members);
        }
    }
    for f in active() {
        let c = f.component;
        let top = |path: &[OccurrenceUid]| {
            path.first()
                .filter(|o| !fixed.contains(*o))
                .map(|o| (c, *o))
        };
        let parts: Vec<Part> = match &f.def {
            FeatureDef::Joint(j) => [top(&j.a.occurrence.0), top(&j.b.occurrence.0)]
                .into_iter()
                .flatten()
                .collect(),
            FeatureDef::AsBuiltJoint(j) => {
                [top(&j.a.0), top(&j.b.0)].into_iter().flatten().collect()
            }
            FeatureDef::RigidGroup(g) => g.occurrences.iter().filter_map(|p| top(&p.0)).collect(),
            FeatureDef::ConstraintSet(set) => set
                .rows
                .iter()
                .flat_map(|row| {
                    [&row.a, &row.b]
                        .into_iter()
                        .chain(row.a2.iter())
                        .chain(row.b2.iter())
                })
                .filter_map(|o| top(&o.occurrence.0))
                .collect(),
            FeatureDef::MotionLink(l) => {
                linked.push((f.uid, l.a.joint));
                linked.push((f.uid, l.b.joint));
                Vec::new()
            }
            _ => continue,
        };
        parts_of.insert(f.uid, parts);
    }
    let mut reached = failing.clone();
    loop {
        let parts: BTreeSet<Part> = reached
            .iter()
            .filter_map(|uid| parts_of.get(uid))
            .flatten()
            .copied()
            .collect();
        let mut next = reached.clone();
        next.extend(
            parts_of
                .iter()
                .filter(|(_, p)| p.iter().any(|x| parts.contains(x)))
                .map(|(uid, _)| *uid),
        );
        for (a, b) in &linked {
            if next.contains(a) || next.contains(b) {
                next.insert(*a);
                next.insert(*b);
            }
        }
        if next.len() == reached.len() {
            break;
        }
        reached = next;
    }
    reached
        .into_iter()
        .filter(|uid| {
            source.entry(*uid).is_some_and(|e| {
                matches!(e.def, FeatureDef::Joint(_) | FeatureDef::AsBuiltJoint(_))
            })
        })
        .collect()
}

/// A design posed as a linked tree reads it: the state, its evaluation and
/// the line saying that a mechanism keeps the file's values ([`rest_pose`]).
pub(super) type RestPose<S> = (DocState, crate::recompute::Recomputed<S>, Option<String>);

/// The design `source` as a linked tree reads it, evaluated (mitcad#2695,
/// mitcad#2902): [`at_rest`], but a mechanism of it with a relationship
/// that does not hold at rest keeps the drives and drags the file has
/// ([`mechanism_joints`]) when more of its relationships hold so, with a
/// line saying so (`file` names the design in it). A mechanism whose rest
/// values do not hold together (a closed loop that cannot close with every
/// free motion at rest) would else lose those relationships: the parts
/// they place would come in loose and could not move together. One read
/// ([`Document::linked_read`]) serves all the evaluations; a cancel stops
/// them.
pub(super) fn rest_pose<K: Kernel>(
    document: &Document<K>,
    source: &DocState,
    file: &str,
) -> Result<RestPose<K::Shape>, ModelError> {
    let mut read = document.linked_read(source, file);
    let posed = at_rest(source);
    let result = read.recompute(&posed)?;
    let held = holding_relations(&posed, &result);
    let failing: BTreeSet<FeatureUid> = source.features[..source.marker.min(source.features.len())]
        .iter()
        .filter(|f| !f.suppressed && is_relation(&f.def) && !held.contains(&f.uid))
        .map(|f| f.uid)
        .collect();
    if failing.is_empty() {
        return Ok((posed, result, None));
    }
    let kept = mechanism_joints(source, &failing);
    if kept.is_empty() {
        return Ok((posed, result, None));
    }
    let mut saved = at_rest_but(source, &kept);
    let mut again = read.recompute(&saved)?;
    // Only the mechanisms that hold so: one that fails as the file has it
    // too stays at rest.
    let now = holding_relations(&saved, &again);
    let recovered: BTreeSet<FeatureUid> = failing.intersection(&now).copied().collect();
    if recovered.is_empty() {
        return Ok((posed, result, None));
    }
    let only = mechanism_joints(source, &recovered);
    if only != kept {
        saved = at_rest_but(source, &only);
        again = read.recompute(&saved)?;
    }
    if holding_relations(&saved, &again).len() <= held.len() {
        return Ok((posed, result, None));
    }
    let line = format!(
        "Some joints of {} do not hold together at their rest values, so they keep the \
         positions the file was saved with; give them rest values at which they hold together \
         to bring them in at rest",
        super::components::file_label(file)
    );
    Ok((saved, again, Some(line)))
}

/// Resolved part names for the picker and a message for each missing part.
/// A chosen body of the root that the design shows and whose feature failed
/// (`unbuilt`, mitcad#7200) has none: `DocState::failure_lines` names it. It
/// is `gone` only for its saved shape to stay; one the design hides brings
/// nothing, as any hidden body.
fn tree_parts(
    assembly: &Assembly,
    root_bodies: &[BodyUid],
    names: &BTreeMap<BodyUid, String>,
    unbuilt: &BTreeMap<BodyUid, UnbuiltRoot>,
    file: &str,
    chosen: Option<&[LinkPart]>,
) -> (Option<Vec<LinkPart>>, Vec<String>) {
    let mut messages = Vec::new();
    let parts = chosen.map(|chosen| {
        chosen
            .iter()
            .cloned()
            .map(|mut part| {
                let failed = part
                    .body
                    .filter(|_| part.occurrence.is_empty())
                    .and_then(|body| unbuilt.get(&body));
                part.gone = !super::link_parts::part_in(assembly, root_bodies, &part);
                if let Some(root) = failed {
                    part.gone = root.shown;
                    part.name.clone_from(&root.name);
                } else if !part.gone {
                    part.name = part.body.map_or_else(
                        || assembly.path_name(&part.occurrence),
                        |body| names.get(&body).cloned().unwrap_or_default(),
                    );
                } else {
                    let name = if part.name.is_empty() {
                        "A chosen item"
                    } else {
                        &part.name
                    };
                    messages.push(format!(
                        "{name} is no longer in {}",
                        super::components::file_label(file)
                    ));
                }
                part
            })
            .collect()
    });
    (parts, messages)
}

/// A component's occurrence paths can request different subsets of the
/// same source definition. Give each distinct subset its own definition
/// and relationship namespace. Keep previously distinct definitions even
/// when their selections become equal, so existing paths still resolve.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Variant(usize);

impl Variant {
    const ROOT: Self = Self(0);
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct SelectionKey {
    source: ComponentUid,
    previous: Option<ComponentUid>,
    /// None when this component and all its descendants are selected.
    parts: Option<Vec<Vec<OccurrenceUid>>>,
    /// What Remove Component steps of the source took out of this
    /// placement of it (mitcad#8216).
    ended: EndedBelow,
}

struct SelectedComponent {
    source: ComponentUid,
    previous: Option<ComponentUid>,
    example: Vec<OccurrenceUid>,
    own: bool,
}

struct SelectedOccurrence {
    source: OccurrenceUid,
    parent: Variant,
    component: Variant,
    previous: Option<OccurrenceUid>,
}

/// Index the old link by parent and source occurrence, so pre-existing
/// shared or split definitions can both be followed during a refresh.
#[derive(Default)]
struct PriorOccurrences {
    by_parent: BTreeMap<(ComponentUid, OccurrenceUid), (OccurrenceUid, ComponentUid)>,
    unique: BTreeMap<OccurrenceUid, Option<(OccurrenceUid, ComponentUid)>>,
    unique_components: BTreeMap<ComponentUid, Option<ComponentUid>>,
    /// A link that stood for its design's one component, read with its
    /// root now (mitcad#2441): that component's occurrence in the design
    /// and the linked component, where what was made for the parts placed
    /// in it is placed.
    opened: Option<(OccurrenceUid, ComponentUid)>,
}

#[derive(Default)]
struct TreeSelection {
    known: BTreeMap<SelectionKey, Variant>,
    components: Vec<SelectedComponent>,
    occurrences: Vec<SelectedOccurrence>,
}

impl TreeSelection {
    fn visit(
        &mut self,
        assembly: &Assembly,
        previous: &PriorOccurrences,
        key: SelectionKey,
        path: Vec<OccurrenceUid>,
    ) -> Variant {
        if let Some(variant) = self.known.get(&key) {
            return *variant;
        }
        let variant = Variant(self.components.len());
        self.components.push(SelectedComponent {
            source: key.source,
            previous: key.previous,
            example: path.clone(),
            own: key.parts.is_none(),
        });
        self.known.insert(key.clone(), variant);
        for child in assembly.children(key.source) {
            let Some(ended) = key.ended.through(assembly, child.uid, child.component) else {
                continue;
            };
            let parts = if let Some(selected) = &key.parts {
                let tails: Vec<_> = selected
                    .iter()
                    .filter_map(|part| part.strip_prefix(&[child.uid]).map(|tail| tail.to_vec()))
                    .collect();
                if tails.is_empty() {
                    continue;
                }
                (!tails.iter().any(Vec::is_empty)).then_some(tails)
            } else {
                None
            };
            let old = key
                .previous
                .and_then(|parent| previous.by_parent.get(&(parent, child.uid)).copied())
                .or_else(|| previous.unique.get(&child.uid).copied().flatten());
            // The one component the link stood for (mitcad#2441): what was
            // made for the parts in it is in the linked component itself.
            let opened = previous
                .opened
                .filter(|(at, made)| {
                    key.source.is_root() && *at == child.uid && key.previous == Some(*made)
                })
                .map(|(_, made)| made);
            let mut child_path = path.clone();
            child_path.push(child.uid);
            let component = self.visit(
                assembly,
                previous,
                SelectionKey {
                    source: child.component,
                    previous: old.map(|(_, c)| c).or(opened).or_else(|| {
                        if parts.is_none() && ended.is_empty() {
                            previous
                                .unique_components
                                .get(&child.component)
                                .copied()
                                .flatten()
                        } else {
                            None
                        }
                    }),
                    parts,
                    ended,
                },
                child_path,
            );
            self.occurrences.push(SelectedOccurrence {
                source: child.uid,
                parent: variant,
                component,
                previous: old.map(|(o, _)| o),
            });
        }
        variant
    }
}

/// The selection from the design's root, or from its one component `top`
/// (mitcad#2429): the chosen parts' paths, from the design's root, then
/// below that component (the component itself chosen: all of it).
fn tree_selection(
    assembly: &Assembly,
    parts: Option<&[LinkPart]>,
    existing: Option<(ComponentUid, &LinkTree)>,
    host: &Assembly,
    top: Option<&LinkTop>,
) -> TreeSelection {
    let selected = parts.map(|parts| {
        let mut paths: Vec<_> = parts
            .iter()
            .filter(|part| !part.gone && part.body.is_none())
            .map(|part| part.occurrence.clone())
            .collect();
        paths.sort_unstable();
        paths.dedup();
        paths
    });
    let selected = match (selected, top) {
        (Some(paths), Some(top)) => {
            let tails: Vec<Vec<OccurrenceUid>> = paths
                .iter()
                .filter_map(|path| path.strip_prefix(&[top.occurrence]).map(<[_]>::to_vec))
                .collect();
            (!tails.iter().any(Vec::is_empty)).then_some(tails)
        }
        (selected, _) => selected,
    };
    let mut previous = PriorOccurrences::default();
    if let Some((made, tree)) = existing {
        // It stood for the one component and comes in with its root now
        // (mitcad#2441, `DocState::open_top`).
        if top.is_none() {
            previous.opened = tree.top.map(|before| (before.occurrence, made));
        }
        for item in tree.components.iter().filter(|item| !item.gone) {
            previous
                .unique_components
                .entry(item.source)
                .and_modify(|row| *row = None)
                .or_insert(Some(item.component));
        }
        let rows = tree.occurrences.iter();
        for item in rows
            .clone()
            .filter(|item| item.gone)
            .chain(rows.filter(|item| !item.gone))
        {
            if let Some(occurrence) = host.occurrence(item.occurrence) {
                previous.by_parent.insert(
                    (occurrence.parent, item.source),
                    (occurrence.uid, occurrence.component),
                );
                if parts.is_none() && !item.gone {
                    previous
                        .unique
                        .entry(item.source)
                        .and_modify(|row| *row = None)
                        .or_insert(Some((occurrence.uid, occurrence.component)));
                }
            }
        }
    }
    let mut selection = TreeSelection::default();
    let source = top.map_or(ComponentUid::ROOT, |t| t.component);
    let ended = EndedBelow::of(assembly, ComponentUid::ROOT);
    let ended = match top {
        Some(top) => ended
            .through(assembly, top.occurrence, source)
            .unwrap_or_default(),
        None => ended,
    };
    selection.visit(
        assembly,
        &previous,
        SelectionKey {
            source,
            previous: existing.map(|(component, _)| component),
            parts: selected,
            ended,
        },
        top.map(|t| vec![t.occurrence]).unwrap_or_default(),
    );
    selection
}

/// The one component a design comes in as (mitcad#2429): its root holds
/// no feature of its own (no body, sketch, feature or construction, also
/// none suppressed or rolled back), no drawing, and exactly one occurrence, of a
/// component placed only there that is neither linked, a library part nor
/// made by a feature. None: the design comes in with its root.
pub(crate) fn single_component(source: &DocState) -> Option<LinkTop> {
    // A drawing of the root is the root's own too: a copy of the one
    // component would leave it behind.
    if source.features.iter().any(|f| f.component.is_root())
        || source.drawings.iter().any(|d| d.component.is_root())
    {
        return None;
    }
    let a = &source.assembly;
    let mut children = a.children(ComponentUid::ROOT);
    let only = children.next()?;
    if children.next().is_some() || only.pattern.is_some() {
        return None;
    }
    let component = a.component(only.component)?;
    let plain = component.link.is_none()
        && component.library.is_none()
        && component.created_by.is_none()
        && !component.in_place;
    if !plain || a.occurrences_of(only.component).count() != 1 {
        return None;
    }
    Some(LinkTop {
        component: only.component,
        occurrence: only.uid,
        placement: only.transform,
    })
}

/// Mount frames of a design (in its root's coordinates) in those of its
/// one component `top` (mitcad#2429).
pub(super) fn mounts_in_top(top: &LinkTop, mounts: Vec<SourceMount>) -> Vec<SourceMount> {
    let inverse = crate::assembly::inverse(&top.placement);
    mounts
        .into_iter()
        .map(|m| {
            // A frame of a component placed in the one component keeps
            // its way from there (mitcad#4955); one of the one component
            // itself is the link's own.
            let inside = m.inside.as_ref().and_then(|i| match i.path.split_first() {
                Some((first, rest)) if *first == top.occurrence && !rest.is_empty() => {
                    Some(super::mounts::FrameInside {
                        path: rest.to_vec(),
                        local: i.local,
                    })
                }
                _ => None,
            });
            SourceMount {
                frame: inverse.after(&m.frame),
                inside,
                ..m
            }
        })
        .collect()
}

/// Where a frame of a design linked with its components rides
/// (mitcad#4955): the component made here for the frame's component and
/// the frame in its coordinates. None for a frame of the root (or of the
/// one component the link stands for) and for one whose component is not
/// made here (a part not chosen).
fn frame_home(placed: &PlacedTree, mount: &SourceMount) -> Option<(ComponentUid, Transform)> {
    let inside = mount.inside.as_ref()?;
    let mut path = inside.path.clone();
    let variant = placed.map_path(Variant::ROOT, &mut path)?;
    let component = *placed.components.get(&variant)?;
    Some((component, inside.local))
}

/// What a link that stands for its design's one component (mitcad#2429)
/// stands for when the design is read again: that, while the design keeps
/// the shape, else (None) the design's root. A link of the root stays so.
pub(super) fn top_now(tree: &LinkTree, source: &DocState) -> Option<LinkTop> {
    tree.top.and_then(|_| single_component(source))
}

/// A joint origin at a frame: a fixed plane through it on the same path.
fn fixed_origin(origin: &JointOrigin, frame: &Transform) -> JointOrigin {
    JointOrigin {
        occurrence: origin.occurrence.clone(),
        geometry: super::mounts::fixed_plane(frame),
        direction: None,
        frame_override: None,
    }
}

/// An as-built slider's line (mitcad#3856) at its direction frame (z along
/// it): a fixed axis along it on the same path.
fn fixed_line(line: &JointOrigin, frame: &Transform) -> JointOrigin {
    let [origin, _, _, z] = crate::joints::frame_parts(frame);
    JointOrigin {
        occurrence: line.occurrence.clone(),
        geometry: GeomRef::FixedAxis {
            origin,
            direction: z,
        },
        direction: None,
        frame_override: None,
    }
}

/// A fixed frame or an origin plane, axis or point: geometry of any
/// component, which goes along with the path it is seen through.
fn fixed_frame(geometry: &GeomRef) -> bool {
    matches!(
        geometry,
        GeomRef::Origin(_)
            | GeomRef::FixedPlane { .. }
            | GeomRef::FixedAxis { .. }
            | GeomRef::FixedPoint(_)
    )
}

/// The geometry a joint origin's direction takes when it cannot go along
/// with its point (mitcad#3480): on `body`, a face no face is, as Replace
/// Component marks a direction it finds no match for (mitcad#3388).
fn lost_direction(body: BodyUid) -> GeomRef {
    GeomRef::Face {
        body,
        face: crate::topo::FaceName::new(body.feature, crate::topo::REPLACED_ROLE, None),
    }
}

fn flexible_components(assembly: &Assembly, root: ComponentUid) -> BTreeSet<ComponentUid> {
    let mut components = BTreeSet::from([root]);
    let mut todo = vec![root];
    while let Some(parent) = todo.pop() {
        for child in assembly
            .children(parent)
            .filter(|child| child.flexible.is_some())
        {
            if components.insert(child.component) {
                todo.push(child.component);
            }
        }
    }
    components
}

/// A base feature of a design linked with its components: its bodies
/// from the file `file`, none allowed.
fn tree_base(bodies: Vec<BaseBody>, file: &str) -> FeatureDef<ValueInput> {
    FeatureDef::Base(BaseDef {
        source: Some(file.to_owned()),
        linked_tree: true,
        ..BaseDef::new(bodies)
    })
}

/// What was made for the selected source, scoped to the definition that
/// owns each occurrence and feature.
struct PlacedTree {
    components: BTreeMap<Variant, ComponentUid>,
    occurrences: BTreeMap<(Variant, OccurrenceUid), (OccurrenceUid, Variant)>,
    features: BTreeMap<(Variant, FeatureUid), FeatureUid>,
}

impl PlacedTree {
    fn new(root: ComponentUid) -> Self {
        Self {
            components: BTreeMap::from([(Variant::ROOT, root)]),
            occurrences: BTreeMap::new(),
            features: BTreeMap::new(),
        }
    }

    /// Map an entire path in order; one source occurrence can have
    /// different host IDs below different retained parents.
    fn map_path(&self, mut at: Variant, path: &mut [OccurrenceUid]) -> Option<Variant> {
        for occurrence in path {
            let (host, next) = self.occurrences.get(&(at, *occurrence))?;
            *occurrence = *host;
            at = *next;
        }
        Some(at)
    }

    fn inside(&self, root: Variant) -> BTreeSet<Variant> {
        let mut inside = BTreeSet::from([root]);
        let mut todo = vec![root];
        while let Some(parent) = todo.pop() {
            for (_, (_, child)) in self
                .occurrences
                .range((parent, OccurrenceUid(0))..=(parent, OccurrenceUid(u32::MAX)))
            {
                if inside.insert(*child) {
                    todo.push(*child);
                }
            }
        }
        inside
    }

    fn flex(&self, source: &Flex, root: Variant) -> Flex {
        let inside = self.inside(root);
        let values = |old: &BTreeMap<FeatureUid, BTreeMap<Motion, f64>>| {
            self.features
                .iter()
                .filter_map(|((at, src), &uid)| {
                    if !inside.contains(at) {
                        return None;
                    }
                    Some((uid, old.get(src)?.clone()))
                })
                .collect()
        };
        Flex {
            position: values(&source.position),
            start: values(&source.start),
            free_parts: source.free_parts,
            placements: source
                .placements
                .iter()
                .filter_map(|placement| {
                    let mut placement = placement.clone();
                    self.map_path(root, &mut placement.path)?;
                    Some(placement)
                })
                .collect(),
        }
    }
}

/// Before a placement starts using its own definition, keep the paths
/// and shape references of the parent relationships attached to it.
struct LinkPathRemap<'a> {
    root: ComponentUid,
    before: &'a Assembly,
    old: &'a LinkTree,
    new: &'a LinkTree,
    placed: &'a PlacedTree,
}

impl LinkPathRemap<'_> {
    fn path(
        &self,
        mut owner: ComponentUid,
        path: &mut [OccurrenceUid],
    ) -> Option<(ComponentUid, ComponentUid)> {
        let mut offset = 0;
        while owner != self.root {
            let old = self.before.occurrence(*path.get(offset)?)?;
            if old.parent != owner {
                return None;
            }
            owner = old.component;
            offset += 1;
        }
        let mut source_path = Vec::new();
        let mut original = self.root;
        for uid in &path[offset..] {
            let old = self.before.occurrence(*uid)?;
            if old.parent != original {
                return None;
            }
            source_path.push(
                self.old
                    .occurrences
                    .iter()
                    .find(|row| row.occurrence == *uid)?
                    .source,
            );
            original = old.component;
        }
        let variant = self.placed.map_path(Variant::ROOT, &mut source_path)?;
        path[offset..].copy_from_slice(&source_path);
        Some((original, self.placed.components[&variant]))
    }

    fn origin(
        &self,
        owner: ComponentUid,
        origin: &mut JointOrigin,
        split: &BTreeSet<OccurrenceUid>,
    ) -> bool {
        let must_follow = origin.occurrence.0.iter().any(|uid| split.contains(uid));
        let Some((from, to)) = self.path(owner, &mut origin.occurrence.0) else {
            return !must_follow;
        };
        if from == to {
            return true;
        }
        let old = self
            .old
            .components
            .iter()
            .find(|entry| entry.component == from);
        let new = self
            .new
            .components
            .iter()
            .find(|entry| entry.component == to);
        if let (Some(old), Some(new)) = (old, new) {
            // With its direction's (mitcad#3185).
            for geometry in origin.geometries_mut() {
                *geometry = super::copy::copy_geometry(
                    geometry,
                    &HashMap::from([(old.feature, new.feature)]),
                );
            }
        }
        true
    }
}

/// A read relationship in its new owner's reference namespace. An
/// endpoint outside the selection makes the relationship inapplicable.
fn tree_feature_def(f: &ReadFeature, placed: &PlacedTree) -> Option<FeatureDef<ValueInput>> {
    let mut def = f.def.clone();
    let map = |path: &mut [OccurrenceUid]| placed.map_path(f.component, path);
    match &mut def {
        // With its offsets' references (mitcad#5789).
        FeatureDef::Joint(j) => {
            // What it is aimed at may be outside: it is then square.
            if let Some(aim) = &j.aim
                && map(&mut aim.to.occurrence.0.clone()).is_none()
            {
                j.aim = None;
            }
            for origin in j.origins_mut() {
                map(&mut origin.occurrence.0)?;
            }
        }
        FeatureDef::AsBuiltJoint(j) => {
            map(&mut j.a.0)?;
            map(&mut j.b.0)?;
            // With the slide's line (mitcad#3856).
            for origin in j.origins_mut() {
                map(&mut origin.occurrence.0)?;
            }
        }
        FeatureDef::RigidGroup(g) => {
            for member in &mut g.occurrences {
                map(&mut member.0)?;
            }
        }
        FeatureDef::ConstraintSet(set) => {
            for row in &mut set.rows {
                for origin in [&mut row.a, &mut row.b]
                    .into_iter()
                    .chain(row.a2.iter_mut())
                    .chain(row.b2.iter_mut())
                {
                    map(&mut origin.occurrence.0)?;
                }
            }
        }
        FeatureDef::MotionLink(link) => {
            for motion in [&mut link.a, &mut link.b] {
                let variant = match motion.occurrence.as_mut() {
                    Some(uid) => map(std::slice::from_mut(uid))?,
                    None => f.component,
                };
                motion.joint = *placed.features.get(&(variant, motion.joint))?;
            }
        }
        _ => return None,
    }
    Some(def)
}

impl<K: Kernel> Document<K> {
    /// The design `source` (read from `path`; the images of its
    /// appearances through `origin`) to link with its components: one
    /// evaluation at its marker. Relationships that are suppressed or
    /// rolled back, fail there, or depend on geometry that a frozen frame
    /// cannot represent are left out. Refused when no bodies are selected.
    /// With `top` (mitcad#2429, [`single_component`]) it is read as that
    /// component: its bodies, mount frames and relationships as the
    /// root's, the components placed in it as the design's, the root's
    /// level left out.
    pub(super) fn design_tree(
        &self,
        source: &DocState,
        path: &str,
        origin: &CopySource<'_>,
        chosen: Option<&[LinkPart]>,
        existing: Option<(ComponentUid, &LinkTree)>,
        top: Option<&LinkTop>,
    ) -> Result<TreeRead, ModelError> {
        let host = &self.state.assembly;
        self.design_tree_in(host, source, path, origin, chosen, existing, top)
    }

    /// [`Document::design_tree`] for the linked component `existing` of a
    /// state of this design whose assembly is `host` (a state an edit
    /// makes, mitcad#2695). The design is read at rest ([`at_rest`]).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn design_tree_in(
        &self,
        host: &Assembly,
        source: &DocState,
        path: &str,
        origin: &CopySource<'_>,
        chosen: Option<&[LinkPart]>,
        existing: Option<(ComponentUid, &LinkTree)>,
        top: Option<&LinkTop>,
    ) -> Result<TreeRead, ModelError> {
        let kernel = &self.kernel;
        // Its joints at rest (mitcad#2695): what the file was left driven
        // or dragged to moves nothing here; a mechanism that does not hold
        // at rest keeps its saved values (mitcad#2902). A cancel (P7) stops
        // this too.
        let (posed, result, rest_line) = rest_pose(self, source, path)?;
        let source = &posed;
        let mut mounts = super::mounts::evaluated_mounts(source, &result);
        super::mounts::measure_feet(kernel, source, &result, &mut mounts);
        if let Some(top) = top {
            mounts = mounts_in_top(top, mounts);
        }
        let names = super::display_names(source, &result);
        // What its copies were made from, for their looks (mitcad#3623).
        let made = super::made_from::made_from_map(&result);
        // And the materials its Wing Structures give (mitcad#7196).
        let with_materials = super::wing_structures::with_materials(source, &result);
        let source: &DocState = &with_materials;
        let a = source.placed_assembly(&result.placements);
        let root_bodies: Vec<_> = result
            .owners
            .iter()
            .filter(|(_, c)| c.is_root())
            .map(|(body, _)| *body)
            .collect();
        let unbuilt = if chosen.is_some() {
            unbuilt_root_bodies(source, &result)
        } else {
            BTreeMap::new()
        };
        let (parts, mut messages) = tree_parts(&a, &root_bodies, &names, &unbuilt, path, chosen);
        messages.extend(rest_line);
        let envelope_body = |component, body| {
            a.component(component)
                .and_then(|c| c.link.as_ref())
                .and_then(|link| link.tree.as_ref())
                .is_some_and(|tree| tree.is_envelope_body(body))
        };
        // From the design's root, or from its one component (mitcad#2429),
        // which then stands for the root (Variant::ROOT).
        let selection = tree_selection(&a, parts.as_deref(), existing, host, top);
        let mut by_source = BTreeMap::<ComponentUid, Vec<Variant>>::new();
        for (index, chosen) in selection.components.iter().enumerate() {
            by_source
                .entry(chosen.source)
                .or_default()
                .push(Variant(index));
        }
        // The chosen root bodies the link holds now, each with its number
        // and first face (mitcad#3958).
        let before_root: Vec<BaseBody> = match existing {
            Some((component, _)) if parts.is_some() => self
                .state
                .assembly
                .component(component)
                .and_then(|c| c.link.as_ref())
                .and_then(
                    |link| match self.state.entry(link.feature).map(|e| &e.def) {
                        Some(FeatureDef::Base(base)) => {
                            Some(self.numbered_bodies(link.feature, &base.bodies))
                        }
                        _ => None,
                    },
                )
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        // Those of them whose features failed (mitcad#7200) keep their saved
        // shapes, each with its face count.
        let mut saved_root = Vec::new();
        for (uid, _) in unbuilt.iter().filter(|(uid, root)| {
            let chosen = |part: &LinkPart| part.body == Some(**uid);
            root.shown && parts.iter().flatten().any(chosen)
        }) {
            let from = uid.to_string();
            let saved = before_root
                .iter()
                .find(|b| b.source.as_ref().is_some_and(|s| s.body == from));
            if let Some(body) = saved {
                saved_root.push((*uid, body.clone(), self.saved_faces(body)?));
            }
        }
        // The bodies' cosmetic threads (mitcad#6575).
        let threads = self.design_threads(source, &result);
        // And how those with an accepted overlap lie (mitcad#7242).
        let accepted = source.overlap_bodies();
        // A component's own visible bodies, in its coordinates.
        let own =
            |selected: &SelectedComponent| -> Result<(Vec<BaseBody>, Vec<SourceLook>), ModelError> {
                let c = selected.source;
                let mut bodies = Vec::new();
                let mut looks = Vec::new();
                let mut numbers = Vec::new();
                let mut uids = Vec::new();
                let mut sources = Vec::new();
                let mut wings = Vec::new();
                let mut number = 0;
                let mut first_face = Some(0u32);
                for body in &result.bodies_of(c) {
                    let shown = source.body_attributes.get(body).is_none_or(|b| b.visible);
                    if !shown || envelope_body(c, *body) {
                        continue;
                    }
                    let Some(shape) = result.bodies.get(body) else {
                        continue;
                    };
                    let take_body = if c.is_root() {
                        parts
                            .as_ref()
                            .is_none_or(|parts| parts.iter().any(|p| p.body == Some(*body)))
                    } else {
                        selected.own
                    };
                    let place = number;
                    let place_face = first_face;
                    number += 1;
                    let mut faces = None;
                    if c.is_root() && parts.is_some() {
                        faces = kernel
                            .face_count(&shape.value)
                            .ok()
                            .and_then(|count| u32::try_from(count).ok());
                        first_face = first_face.zip(faces).and_then(|(f, n)| f.checked_add(n));
                    }
                    let index = (place, place_face, faces);
                    if !take_body {
                        continue;
                    }
                    bodies.push(ImportBody {
                        name: names.get(body).cloned(),
                        color: None,
                        shape: shape.value.clone(),
                        face_colors: Vec::new(),
                    });
                    let instance = Instance {
                        path: selected.example.clone(),
                        component: c,
                        body: *body,
                        transform: Transform::IDENTITY,
                        visible: true,
                    };
                    looks.push(super::linked_looks::whole_look(
                        kernel,
                        source,
                        &result,
                        &made,
                        &instance,
                        &shape.value,
                        origin,
                    ));
                    // Its faces' names there (mitcad#3643).
                    let mut linked = super::linked_faces::linked_source(
                        kernel,
                        body.to_string(),
                        &shape.value,
                        // Its threads, in its component (mitcad#6575).
                        &|names| threads.recorded(*body, &Transform::IDENTITY, names),
                    );
                    if let Some(linked) = &mut linked {
                        linked.made_at =
                            source.overlap_made_at(&result, &accepted, *body, &Transform::IDENTITY);
                    }
                    sources.push(linked);
                    wings.push(super::wing_structures::wing_mark(
                        source,
                        &result,
                        *body,
                        &selected.example,
                    ));
                    numbers.push(index);
                    uids.push(*body);
                }
                let mut bodies = self.base_bodies(&bodies)?;
                // Each records where its faces come from (mitcad#3643).
                super::linked_faces::give_sources(&mut bodies, sources);
                super::wing_structures::mark_wings(&mut bodies, wings);
                if c.is_root() && parts.is_some() {
                    // The saved ones where the design has them, in the
                    // order of their ids as the others.
                    for (uid, body, faces) in &saved_root {
                        let at = uids.partition_point(|other| other < uid);
                        uids.insert(at, *uid);
                        numbers.insert(
                            at,
                            (body.number.unwrap_or(0), body.first_face, Some(*faces)),
                        );
                        bodies.insert(at, body.clone());
                    }
                    // By their places, a body the link held keeping its
                    // number (mitcad#3958: a preset that hides or
                    // suppresses another body renumbers nothing).
                    super::linked_numbers::keep_chosen_numbers(&before_root, &mut bodies, &numbers);
                }
                Ok((bodies, looks))
            };
        let (root, root_looks) = own(&selection.components[Variant::ROOT.0])?;
        let mut components = Vec::with_capacity(selection.components.len().saturating_sub(1));
        let from_library = source.library_components();
        let nested = super::nested_links::nested_links(source);
        for c in &a.components {
            for &variant in by_source.get(&c.uid).into_iter().flatten() {
                // The one component read as the root (mitcad#2429).
                if variant == Variant::ROOT {
                    continue;
                }
                let selected = &selection.components[variant.0];
                let (bodies, looks) = own(selected)?;
                components.push(ReadComponent {
                    source: c.uid,
                    variant,
                    previous: selected.previous,
                    name: c.name.clone(),
                    policy: c.policy,
                    bodies,
                    looks,
                    properties: board_properties(source, c.uid),
                    given: source.facts_of(c.uid),
                    library: from_library.contains(&c.uid),
                    nested: nested.get(&c.uid).cloned(),
                });
            }
        }
        // A new link whose chosen part the design does not have (in its
        // preset, mitcad#3958) is refused by its caller, which names it.
        let chosen_gone = existing.is_none() && parts.iter().flatten().any(|part| part.gone);
        if root.is_empty() && components.iter().all(|c| c.bodies.is_empty()) && !chosen_gone {
            return Err(invalid(format!("{path} has no bodies to show")));
        }
        let mut selected_occurrences = selection.occurrences;
        selected_occurrences.sort_by_key(|o| (o.source, o.parent));
        let occurrences = selected_occurrences
            .into_iter()
            .filter_map(|selected| {
                let o = a.occurrence(selected.source)?;
                Some(ReadOccurrence {
                    source: o.uid,
                    component: selected.component,
                    parent: selected.parent,
                    previous: selected.previous,
                    transform: result
                        .placements
                        .get(&o.uid)
                        .copied()
                        .unwrap_or(o.transform),
                    visible: o.visible,
                    conditioned: source.bindings.occurrence_visible_when.contains_key(&o.uid),
                    transparent: o.transparent,
                    grounded: o.grounded,
                    flexible: o.flexible.clone(),
                })
            })
            .collect();
        // The joints that hold at the marker, with their values as numbers
        // and their origins where the design has them.
        let holding: BTreeSet<FeatureUid> = result
            .results
            .iter()
            .filter(|r| r.status.is_ok())
            .map(|r| r.uid)
            .collect();
        let mut features = Vec::new();
        for entry in &source.features[..source.marker] {
            let wanted = matches!(
                entry.def,
                FeatureDef::Joint(_)
                    | FeatureDef::AsBuiltJoint(_)
                    | FeatureDef::RigidGroup(_)
                    | FeatureDef::ConstraintSet(_)
                    | FeatureDef::MotionLink(_)
            );
            if !wanted
                || entry.suppressed
                || !by_source.contains_key(&entry.component)
                || !holding.contains(&entry.uid)
            {
                continue;
            }
            let number = entry.def.map_params(&mut |_, id: &ParamId| {
                source
                    .parameters
                    .value(*id)
                    .map(ValueInput::Number)
                    .ok_or(())
            });
            let Ok(mut def) = number else {
                continue;
            };
            let fixed = |o: &JointOrigin| {
                crate::joints::resolved_origin_frame(kernel, source, &result, entry.component, o)
                    .ok()
                    .map(|frame| fixed_origin(o, &frame))
            };
            let framed = match (&entry.def, &mut def) {
                (FeatureDef::Joint(j), FeatureDef::Joint(d)) => match (
                    fixed(&j.a),
                    // Where its place on a face puts it (mitcad#6892).
                    crate::joints::resolved_place_frame(
                        kernel,
                        source,
                        &result,
                        entry.component,
                        j,
                    )
                    .ok()
                    .map(|frame| fixed_origin(&j.b, &frame)),
                ) {
                    (Some(a), Some(mut b)) => {
                        // An aimed joint's side b goes in as it stands
                        // turned.
                        if j.aim.is_some()
                            && let Some(made) = result.joints.joints.get(&entry.uid)
                        {
                            let place = crate::joints::path_placement(
                                &result.placements,
                                &result.joints.flexed,
                                &j.b.occurrence.0,
                            );
                            let turned = crate::assembly::inverse(&place).after(&made.frame_b);
                            b = fixed_origin(&j.b, &turned);
                        }
                        d.aim = None;
                        d.a = a;
                        d.b = b;
                        d.place = None;
                        // Offsets measured from faces (mitcad#5789) go in
                        // as the plain values they gave, as the frames go
                        // in fixed; threaded ends (mitcad#6756) with the
                        // depth they stood at, their Gap in it.
                        let made = result.joints.joints.get(&entry.uid);
                        let seat = made.and_then(|r| r.seat.as_ref());
                        d.gap = None;
                        let plain = made
                            .and_then(|r| r.offsets)
                            .map(|[x, y, z]| [x, y, z + seat.map_or(0.0, |s| s.shift)]);
                        match plain {
                            _ if d.offset_from.is_empty() && seat.is_none() => true,
                            None => false,
                            Some(plain) => {
                                let value = |v: f64| (v != 0.0).then_some(ValueInput::Number(v));
                                d.x_offset = value(plain[0]);
                                d.y_offset = value(plain[1]);
                                d.offset = value(plain[2]);
                                d.offset_from = crate::features::OffsetFrom::default();
                                true
                            }
                        }
                    }
                    _ => false,
                },
                (FeatureDef::AsBuiltJoint(j), FeatureDef::AsBuiltJoint(d)) => {
                    let origin = match &j.origin {
                        None => true,
                        Some(o) => {
                            d.origin = fixed(o);
                            d.origin.is_some()
                        }
                    };
                    // The slide's line (mitcad#3856): a fixed axis along it.
                    let line = match &j.slide_direction {
                        None => true,
                        Some(o) => {
                            d.slide_direction = crate::joints::resolved_direction_frame(
                                kernel,
                                source,
                                &result,
                                entry.component,
                                o,
                            )
                            .ok()
                            .map(|frame| fixed_line(o, &frame));
                            d.slide_direction.is_some()
                        }
                    };
                    origin && line
                }
                (_, FeatureDef::ConstraintSet(set)) => set.rows.iter_mut().all(|row| {
                    [&mut row.a, &mut row.b]
                        .into_iter()
                        .chain(row.a2.iter_mut())
                        .chain(row.b2.iter_mut())
                        .all(|o| {
                            let Ok(geo) = crate::joints::resolved_constraint_geo(
                                kernel,
                                source,
                                &result,
                                entry.component,
                                o,
                            ) else {
                                return false;
                            };
                            let [origin, _, _, direction] = crate::joints::frame_parts(&geo.frame);
                            o.geometry = match geo.kind {
                                GeoKind::Point => GeomRef::FixedPoint(origin),
                                GeoKind::Plane => super::mounts::fixed_plane(&geo.frame),
                                GeoKind::Axis => GeomRef::FixedAxis { origin, direction },
                                GeoKind::Circle | GeoKind::Cylinder | GeoKind::Sphere => {
                                    return false;
                                }
                            };
                            o.frame_override = None;
                            true
                        })
                }),
                (_, FeatureDef::MotionLink(link)) => link.coupling.origins().is_empty(),
                _ => true,
            };
            if framed {
                for &variant in &by_source[&entry.component] {
                    features.push(ReadFeature {
                        source: entry.uid,
                        name: entry.name.clone(),
                        component: variant,
                        def: def.clone(),
                    });
                }
            }
        }
        // The design's own purchased items, with its one component's when
        // it stands for that (mitcad#2941); chosen parts list those of the
        // components chosen only.
        let root_given = if parts.is_some() {
            Default::default()
        } else {
            source.inserted_facts(top.map_or(ComponentUid::ROOT, |t| t.component))
        };
        Ok(TreeRead {
            root,
            root_looks,
            mounts,
            components,
            occurrences,
            features,
            parts,
            messages,
            top: top.copied(),
            root_given,
        })
    }
}

impl DocState {
    fn remap_parent_links(
        &mut self,
        remap: &LinkPathRemap<'_>,
        split: &BTreeSet<OccurrenceUid>,
    ) -> Result<(), ModelError> {
        for index in 0..self.features.len() {
            let feature = &self.features[index];
            let component = feature.component;
            if component == remap.root
                || remap.old.holds(component)
                || remap.new.holds(component)
                || !crate::joints::referenced_occurrences(&feature.def)
                    .iter()
                    .any(|uid| split.contains(uid))
            {
                continue;
            }
            let mut entry = (**feature).clone();
            let fixed_move = entry.def.move_spec().is_none_or(|spec| {
                spec.occurrence_paths()
                    .iter()
                    .all(|path| !path.0.iter().any(|uid| split.contains(uid)))
            });
            let path = |path: &mut [OccurrenceUid]| {
                let must_follow = path.iter().any(|uid| split.contains(uid));
                remap.path(component, path).is_some() || !must_follow
            };
            let origin = |origin: &mut JointOrigin| remap.origin(component, origin, split);
            let followed = match &mut entry.def {
                // With its offsets' references (mitcad#5789).
                FeatureDef::Joint(joint) => joint.origins_mut().all(origin),
                FeatureDef::AsBuiltJoint(joint) => {
                    path(&mut joint.a.0)
                        && path(&mut joint.b.0)
                        // With the slide's line (mitcad#3856).
                        && joint.origins_mut().all(origin)
                }
                FeatureDef::ConstraintSet(set) => set.rows.iter_mut().all(|row| {
                    [&mut row.a, &mut row.b]
                        .into_iter()
                        .chain(row.a2.iter_mut())
                        .chain(row.b2.iter_mut())
                        .all(origin)
                }),
                // These features use the placement itself, which keeps
                // its ID, rather than geometry inside its definition.
                FeatureDef::RigidGroup(_) | FeatureDef::CapturePosition(_) => continue,
                FeatureDef::MoveOccurrence(_) if fixed_move => continue,
                _ => {
                    return Err(invalid(format!(
                        "{} uses a placement that needs its own linked parts; its references cannot follow this choice",
                        entry.name
                    )));
                }
            };
            if !followed || self.check_feature(index, &entry).is_err() {
                return Err(invalid(format!(
                    "{} uses a part that this choice would leave out",
                    entry.name
                )));
            }
            self.features[index] = Arc::new(entry);
        }
        Ok(())
    }

    /// Makes the components, occurrences and joints of a design read to
    /// link with its components in the linked component `made` (its own
    /// base feature and mount frames are made by the insert); `file` names
    /// the file in the base features. Returns what was made for what.
    pub(super) fn build_link_tree(
        &mut self,
        made: ComponentUid,
        read: &TreeRead,
        file: &str,
    ) -> Result<LinkTree, ModelError> {
        let mut tree = LinkTree {
            // Standing for the design's one component (mitcad#2429).
            top: read.top,
            ..LinkTree::default()
        };
        // The design's own purchased items (mitcad#2941).
        if let Some(c) = self.assembly.component_mut(made) {
            c.take_given(read.root_given.clone());
        }
        let mut placed = PlacedTree::new(made);
        for c in &read.components {
            let record = self.new_tree_component(c, file)?;
            placed.components.insert(c.variant, record.component);
            tree.components.push(record);
        }
        for o in &read.occurrences {
            let uid = self.place_tree_occurrence(
                placed.components[&o.component],
                placed.components[&o.parent],
                o,
            );
            placed
                .occurrences
                .insert((o.parent, o.source), (uid, o.component));
            tree.occurrences.push(LinkedOccurrence {
                source: o.source,
                occurrence: uid,
                gone: false,
            });
        }
        for f in &read.features {
            let Some(def) = tree_feature_def(f, &placed) else {
                continue;
            };
            let feature = self.add_tree_feature(f, placed.components[&f.component], &def)?;
            placed.features.insert((f.component, f.source), feature);
            tree.features.push(LinkedFeature {
                source: f.source,
                feature,
                name: self.entry(feature).map(|e| e.name.clone()),
            });
        }
        self.take_inner_flex(read, &placed);
        self.seat_tree_frames(made, &read.mounts, &placed, &tree)?;
        Ok(tree)
    }

    /// The mount frames of the design's components ride on the components
    /// made for them (mitcad#4955): each frame's joint origin, which the
    /// insert made in the linked component `made` at the root's frame, goes
    /// into the component made for the frame's component, at the frame in
    /// its coordinates, after what was made for the tree and in the order of
    /// the design's frames, for the first face frame is the one a component
    /// is mounted by (mitcad#7928); its uid is kept, so that the insert's
    /// frames and plan still name it. A rod clevis
    /// joined to a rod's end frame then follows the rod when the design's
    /// slider moves it. Frames of the root stay in `made`.
    fn seat_tree_frames(
        &mut self,
        made: ComponentUid,
        mounts: &[SourceMount],
        placed: &PlacedTree,
        tree: &LinkTree,
    ) -> Result<(), ModelError> {
        // The last feature made for the tree: the frames go after it, each
        // after the one before it.
        let mut seated: Option<FeatureUid> = None;
        let last = |state: &Self| {
            tree.components
                .iter()
                .map(|c| c.feature)
                .chain(tree.features.iter().map(|f| f.feature))
                .filter_map(|uid| state.position(uid))
                .max()
        };
        for mount in mounts {
            let Some((component, local)) = frame_home(placed, mount) else {
                continue;
            };
            if component == made {
                continue;
            }
            let Some(position) = self.features.iter().position(|e| {
                e.component == made
                    && matches!(&e.def, FeatureDef::JointOrigin(d)
                        if d.mount.as_ref().is_some_and(|s| s.name == mount.spec.name))
            }) else {
                continue;
            };
            let mut entry = (*self.features[position]).clone();
            let uid = entry.uid;
            entry.component = component;
            if let FeatureDef::JointOrigin(def) = &mut entry.def {
                def.geometry = super::mounts::fixed_plane(&local);
            }
            self.features[position] = Arc::new(entry);
            let before = seated.and_then(|frame| self.position(frame));
            if let Some(after) = last(self).max(before)
                && after > position
            {
                let moved = self.features.remove(position);
                self.features.insert(after, moved);
            }
            seated = Some(uid);
        }
        Ok(())
    }

    /// A component made for one of the design's, with its bodies.
    fn new_tree_component(
        &mut self,
        c: &ReadComponent,
        file: &str,
    ) -> Result<LinkedComponent, ModelError> {
        let name = self.free_component_name(&c.name);
        let component = self.assembly.create(Some(&name), None);
        self.assembly.set_policy(component, c.policy);
        let added = self.add_feature_in(&tree_base(c.bodies.clone(), file), None, component)?;
        self.give_new_link_looks(added.uid, &c.looks)?;
        // Its bodies' names in the design (mitcad#3623).
        self.give_new_link_names(added.uid);
        self.follow_board_properties(component, &c.properties);
        // Its purchased items in the design (mitcad#2941).
        if let Some(def) = self.assembly.component_mut(component) {
            def.take_given(c.given.clone());
        }
        Ok(LinkedComponent {
            source: c.source,
            name: c.name.clone(),
            component,
            feature: added.uid,
            gone: false,
            library: Some(c.library),
            nested: Some(c.nested.clone()),
        })
    }

    /// An occurrence made for one of the design's, as the design has it.
    fn place_tree_occurrence(
        &mut self,
        component: ComponentUid,
        parent: ComponentUid,
        o: &ReadOccurrence,
    ) -> OccurrenceUid {
        let uid = self.assembly.place(component, parent, o.transform);
        if let Some(placed) = self.assembly.occurrence_mut(uid) {
            placed.grounded = o.grounded;
            placed.visible = o.visible;
            placed.transparent = o.transparent;
        }
        uid
    }

    /// A joint, as-built joint or rigid group made for one of the design's,
    /// under its name there when that is free.
    fn add_tree_feature(
        &mut self,
        f: &ReadFeature,
        component: ComponentUid,
        def: &FeatureDef<ValueInput>,
    ) -> Result<FeatureUid, ModelError> {
        let name = (!f.name.trim().is_empty() && self.check_feature_name(&f.name).is_ok())
            .then(|| f.name.clone());
        Ok(self.add_feature_in(def, name.as_deref(), component)?.uid)
    }

    /// The relationships made for a linked design read again, in the
    /// order the design's timeline has them (mitcad#2902): `kept` is in
    /// that order. One that stands after the next one here (new in the
    /// design, so added at the end, or moved earlier in the design's
    /// timeline) goes just before that one, unless it would pass a feature
    /// it uses; one made new now (`fresh`) goes just after the one before
    /// it, as reading the design the first time places it, before the
    /// features this design added after the link. A rigid group joins its
    /// members for the joints after it only: added at the end, one the
    /// design has before its joints, or a new one before this design's
    /// joints on the linked parts, would hold nothing together for them.
    fn order_tree_features(&mut self, kept: &[LinkedFeature], fresh: &BTreeSet<FeatureUid>) {
        let moved = |state: &mut DocState, at: usize, to: usize| {
            let uses = state.features[at].def.info().references().features;
            if state.features[to..at].iter().any(|f| uses.contains(&f.uid)) {
                return;
            }
            let entry = state.features.remove(at);
            state.features.insert(to, entry);
            // Brought before the marker from after it: the marker's
            // feature stays the last evaluated.
            if at >= state.marker && to < state.marker {
                state.marker += 1;
            }
        };
        for i in 1..kept.len() {
            if !fresh.contains(&kept[i].feature) {
                continue;
            }
            let (Some(before), Some(at)) = (
                self.position(kept[i - 1].feature),
                self.position(kept[i].feature),
            ) else {
                continue;
            };
            if at > before + 1 {
                moved(self, at, before + 1);
            }
        }
        for i in (0..kept.len().saturating_sub(1)).rev() {
            let (Some(at), Some(next)) = (
                self.position(kept[i].feature),
                self.position(kept[i + 1].feature),
            ) else {
                continue;
            };
            if at > next {
                moved(self, at, next);
            }
        }
    }

    /// The occurrences inside the linked component flexible as the design
    /// has them (mitcad#1805), with its own values of the joints made here.
    fn take_inner_flex(&mut self, read: &TreeRead, placed: &PlacedTree) {
        for o in &read.occurrences {
            let Some(&(uid, component)) = placed.occurrences.get(&(o.parent, o.source)) else {
                continue;
            };
            let flex = o.flexible.as_ref().map(|f| placed.flex(f, component));
            if let Some(occurrence) = self.assembly.occurrence_mut(uid) {
                occurrence.flexible = flex;
            }
        }
    }

    /// A base feature of the tree takes new bodies, with what the design
    /// gives them (mitcad#1921) and their names there (mitcad#3623; not an
    /// envelope's, read without looks). Those numbered in `kept` are saved
    /// shapes and keep what they have (mitcad#7200); `looks` has none of
    /// them.
    fn set_tree_bodies(
        &mut self,
        feature: FeatureUid,
        mut bodies: Vec<BaseBody>,
        looks: &[SourceLook],
        kept: &BTreeSet<u32>,
    ) -> Result<(), ModelError> {
        let position = self.require(feature)?;
        let mut entry = (*self.features[position]).clone();
        if let FeatureDef::Base(base) = &mut entry.def {
            // Keeping their numbers by where they come from (mitcad#3800;
            // not an envelope's, which records nothing).
            let mut looks = looks.to_vec();
            if !looks.is_empty() {
                super::linked_numbers::keep_source_numbers(&base.bodies, &mut bodies, &mut looks);
            }
            super::link_parts::give_chosen_looks(
                self,
                feature,
                &base.bodies,
                &mut bodies,
                &looks,
                kept,
            );
            base.bodies = bodies;
            base.linked_tree = true;
        }
        self.features[position] = Arc::new(entry);
        Ok(())
    }

    /// The occurrences that features other than the linked design's own
    /// use (a joint of the parent on a part of it): every occurrence on
    /// their paths.
    fn used_outside(&self, tree: &LinkTree, made: ComponentUid) -> BTreeSet<OccurrenceUid> {
        self.features
            .iter()
            .filter(|f| !tree.made(f.uid) && f.component != made && !tree.holds(f.component))
            .flat_map(|f| crate::joints::referenced_occurrences(&f.def))
            .collect()
    }

    /// A joint's limits now: per motion its least and greatest value.
    /// Also what a drive in a flexible occurrence is held to
    /// (mitcad#2911, `Document::drive_flexible_joint`).
    pub(super) fn joint_limits(
        &self,
        joint: FeatureUid,
    ) -> BTreeMap<Motion, (Option<f64>, Option<f64>)> {
        let limits = match self.entry(joint).map(|e| &e.def) {
            Some(FeatureDef::Joint(j)) => &j.limits,
            Some(FeatureDef::AsBuiltJoint(j)) => &j.limits,
            _ => return BTreeMap::new(),
        };
        let value = |id: Option<ParamId>| id.and_then(|id| self.parameters.value(id));
        limits
            .iter()
            .map(|(m, l)| (*m, (value(l.min), value(l.max))))
            .collect()
    }

    /// A linked design that came in as its one component (mitcad#2429)
    /// read again as `now` (None: with its root, as the design has more
    /// now): the occurrences of the linked component `made` follow where
    /// the design's root places what the linked component stands for
    /// (the one component's placement, or the root's identity), the moves
    /// made here kept. Returns the one component it stood for when the
    /// design now comes in with its root (`DocState::open_top` then
    /// gives that component one of its own). A design linked with its root
    /// stays so.
    fn take_top(
        &mut self,
        made: ComponentUid,
        tree: &mut LinkTree,
        now: Option<LinkTop>,
    ) -> Option<LinkTop> {
        let before = tree.top?;
        let placement = now.map_or(Transform::IDENTITY, |t| t.placement);
        if placement != before.placement {
            // An occurrence at T ∘ before goes to T ∘ placement.
            let shift = crate::assembly::inverse(&before.placement).after(&placement);
            for o in self
                .assembly
                .occurrences
                .iter_mut()
                .filter(|o| o.component == made)
            {
                o.transform = o.transform.after(&shift);
            }
        }
        tree.top = now;
        now.is_none().then_some(before)
    }

    /// A linked design that came in as its one component `top`
    /// (mitcad#2429), read again with its root as `read` (mitcad#2441):
    /// that component gets a component of its own, placed in the linked
    /// component `made` where the design places it, and takes the base
    /// feature of its bodies and the joints made for its own, which keep
    /// their uids; the linked component gets a new base feature for the
    /// root's bodies (`link` follows). The references of this design to
    /// its parts follow, so that they name the same parts and geometry: a
    /// path through an occurrence of `made` to a part placed in the one
    /// component goes on through the new occurrence (as Reparent
    /// Occurrence makes it follow), and so does one that ends at it and
    /// names the geometry of its bodies (as Move History into Component
    /// makes it follow) or a fixed frame or origin plane of a joint origin
    /// (`deepen_fixed_origins`). `read` then takes the new component and
    /// occurrence as what was made for the one component before, so that
    /// the update keeps them. The line of the update that says so, naming
    /// what could not follow; when the design no longer places the one
    /// component in its root, nothing can follow and the line says that
    /// the parts may need to be picked again.
    fn open_top(
        &mut self,
        made: ComponentUid,
        link: &mut ExternalLink,
        tree: &mut LinkTree,
        top: &LinkTop,
        read: &mut TreeRead,
        file: &str,
    ) -> Result<String, ModelError> {
        let name = self.assembly.name(made);
        let at_o = read.occurrences.iter().position(|o| {
            o.source == top.occurrence && o.parent == Variant::ROOT && o.previous.is_none()
        });
        let at_c = at_o.and_then(|i| {
            let variant = read.occurrences[i].component;
            read.components
                .iter()
                .position(|c| c.variant == variant && c.source == top.component)
        });
        let (Some(at_o), Some(at_c)) = (at_o, at_c) else {
            return Ok(format!(
                "{name} changed its structure: {file} now holds more than its one component, so \
                 it comes in with its root and components as the file has them; joints and \
                 references to its parts may need to be picked again"
            ));
        };
        let (c, o) = (&read.components[at_c], &read.occurrences[at_o]);
        let variant = c.variant;
        let old = link.feature;
        let bodies: Vec<BodyUid> = match self.entry(old).map(|e| &e.def) {
            Some(FeatureDef::Base(base)) => (0u32..)
                .zip(&base.bodies)
                .map(|(i, _)| base.body_uid(old, i))
                .collect(),
            _ => Vec::new(),
        };
        // The one component's own, with its occurrence.
        let component_name = self.free_component_name(&c.name);
        let component = self.assembly.create(Some(&component_name), None);
        self.assembly.set_policy(component, c.policy);
        let occurrence = self.place_tree_occurrence(component, made, o);
        tree.occurrences.push(LinkedOccurrence {
            source: o.source,
            occurrence,
            gone: false,
        });
        // Its bodies' base feature and the joints made for its own go into
        // it, as they are.
        for f in &mut self.features {
            if f.component == made && (f.uid == old || tree.made(f.uid)) {
                Arc::make_mut(f).component = component;
            }
        }
        tree.components.push(LinkedComponent {
            source: c.source,
            name: c.name.clone(),
            component,
            feature: old,
            gone: false,
            library: Some(c.library),
            nested: Some(c.nested.clone()),
        });
        // The update keeps them as what was made for it.
        read.components[at_c].previous = Some(component);
        read.occurrences[at_o].previous = Some(occurrence);
        // The linked component's own bodies are the root's now.
        let added = self.add_feature_in(&tree_base(read.root.clone(), file), None, made)?;
        self.give_new_link_looks(added.uid, &read.root_looks)?;
        self.give_new_link_names(added.uid);
        link.feature = added.uid;
        if let Some(l) = self
            .assembly
            .component_mut(made)
            .and_then(|c| c.link.as_mut())
        {
            l.feature = added.uid;
        }

        // What the design made for it goes its own way.
        let skip: BTreeSet<FeatureUid> = self
            .features
            .iter()
            .filter(|f| f.component == made || tree.holds(f.component) || tree.made(f.uid))
            .map(|f| f.uid)
            .collect();
        // The geometry of its bodies and its fixed frames, seen through an
        // occurrence of the linked component.
        super::move_features::follow_into(
            self,
            made,
            component,
            occurrence,
            &[old],
            &bodies,
            !read.root.is_empty(),
        );
        // A direction that cannot go along with its fixed point is marked
        // on a body of the one component (mitcad#3480).
        let marker = bodies.first().copied().unwrap_or(BodyUid::new(old, 0));
        let lost = self.deepen_fixed_origins(made, occurrence, marker, &skip);
        self.deepen_picked_points(made, occurrence, &BTreeSet::from([old]), &skip);
        // The parts placed in it, one level down: those made for them
        // before, placed in the linked component (`tree_selection` looks
        // them up there).
        let inside: Vec<OccurrenceUid> = read
            .occurrences
            .iter()
            .filter(|r| r.parent == variant)
            .filter_map(|r| r.previous)
            .filter(|uid| {
                self.assembly
                    .occurrence(*uid)
                    .is_some_and(|x| x.parent == made)
            })
            .collect();
        let mut moves = Vec::new();
        for path in self.assembly.paths_to(made) {
            for part in &inside {
                let mut old = path.clone();
                old.push(*part);
                let mut new = path.clone();
                new.extend([occurrence, *part]);
                moves.push((old, new));
            }
        }
        let mut stuck = super::reparent::follow_moved_down(self, &moves, &skip);
        stuck.extend(lost);
        for part in &inside {
            if let Some(x) = self.assembly.occurrence_mut(*part) {
                x.parent = component;
            }
        }
        Ok(if stuck.is_empty() {
            format!(
                "{name} changed its structure: {file} now holds more than its one component, so \
                 it comes in with its root and components as the file has them; the references \
                 to its parts follow them"
            )
        } else {
            format!(
                "{name} changed its structure: {file} now holds more than its one component, so \
                 it comes in with its root and components as the file has them; the references \
                 to its parts follow them except these, which may need to be picked again: {}",
                stuck.join("; ")
            )
        })
    }

    /// The points and axes of this design's features (not `skip`) picked
    /// on the linked component `made` that its joint origins' rewrites do
    /// not carry (mitcad#2466): Pattern at Points' targets and anchor and
    /// moves' picked points and axes (paths from the root that end at an
    /// occurrence of `made`), when fixed or an origin plane, axis or point
    /// or on the geometry of `moved` (the bodies of the one component it
    /// stood for), and motion links' origins on that geometry (the fixed
    /// ones go in [`DocState::deepen_fixed_origins`]), go on through
    /// `occurrence`, which places that component now. The occurrences a
    /// pattern made keep their keys.
    fn deepen_picked_points(
        &mut self,
        made: ComponentUid,
        occurrence: OccurrenceUid,
        moved: &BTreeSet<FeatureUid>,
        skip: &BTreeSet<FeatureUid>,
    ) {
        let assembly = self.assembly.clone();
        // From `from`, fixed geometry too when `fixed`.
        let deepen =
            |from: ComponentUid, path: &mut OccurrencePath, geometry: &GeomRef, fixed: bool| {
                if crate::joints::path_component(&assembly, from, &path.0) != Ok(made) {
                    return false;
                }
                let is_fixed = matches!(
                    geometry,
                    GeomRef::Origin(_)
                        | GeomRef::FixedPlane { .. }
                        | GeomRef::FixedAxis { .. }
                        | GeomRef::FixedPoint(_)
                );
                let mut refs = References::default();
                geometry.add_to(&mut refs);
                if (fixed && is_fixed) || refs.features.iter().any(|f| moved.contains(f)) {
                    path.0.push(occurrence);
                    return true;
                }
                false
            };
        let mut patterns = Vec::new();
        for f in &mut self.features {
            if skip.contains(&f.uid) {
                continue;
            }
            let mut def = f.def.clone();
            let mut changed = false;
            match &mut def {
                FeatureDef::PatternAtPoints(p) => {
                    for point in p.targets.iter_mut().chain(p.anchor.iter_mut()) {
                        if let Some(path) = point.occurrence.as_mut() {
                            changed |= deepen(ComponentUid::ROOT, path, &point.point, true);
                        }
                    }
                }
                // A rectangular pattern of components' directions and the
                // objects it measures from and patterns to (mitcad#6559).
                FeatureDef::RectangularPattern(p) => {
                    for (geometry, path) in p.placed_references_mut() {
                        changed |= deepen(ComponentUid::ROOT, path, geometry, true);
                    }
                }
                FeatureDef::MotionLink(link) => {
                    for o in link.coupling.origins_mut() {
                        changed |= deepen(f.component, &mut o.occurrence, &o.geometry, false);
                    }
                }
                other => {
                    if let Some(spec) = other.move_spec_mut() {
                        for (geometry, path) in spec.placed_references_mut() {
                            if let Some(path) = path.as_mut() {
                                changed |= deepen(ComponentUid::ROOT, path, geometry, true);
                            }
                        }
                    }
                }
            }
            if !changed {
                continue;
            }
            if let (FeatureDef::PatternAtPoints(before), FeatureDef::PatternAtPoints(after)) =
                (&f.def, &def)
            {
                patterns.push((f.uid, before.clone(), after.clone()));
            }
            Arc::make_mut(f).def = def;
        }
        for (uid, before, after) in patterns {
            self.follow_point_pattern(uid, &before, &after);
        }
    }

    /// The joint origins of this design's features (not `skip`) on a fixed
    /// frame or an origin plane, axis or point of the linked component
    /// `made` (a path that ends at one of its occurrences) go on through
    /// `occurrence` (mitcad#2441): they were in the coordinates of the one
    /// component it stood for, which that occurrence places now. Joints,
    /// as-built joints' origins, constraint rows, bound lengths and motion
    /// links. A joint origin's direction (mitcad#3185) is geometry of the
    /// same component on the same path, so it goes along (mitcad#3388): a
    /// fixed or origin axis with its point here, the bodies' geometry in
    /// `follow_into` before (`move_features::follow_origin` reads the
    /// direction's references too), whose path then no longer ends at
    /// `made`. A direction on geometry that stays with `made` while its
    /// point goes on (one of its mount frames, mitcad#3480) cannot follow:
    /// it is marked on `marker`, a body of the one component, on a face no
    /// face is ([`crate::topo::FaceName`]'s `replaced` role), so that the
    /// joint keeps its direction field and fails saying in words that its
    /// direction is gone (`OriginDirection::kept`). Returns a line for each
    /// joint whose direction was lost, as `name: why`, for the update's
    /// line.
    fn deepen_fixed_origins(
        &mut self,
        made: ComponentUid,
        occurrence: OccurrenceUid,
        marker: BodyUid,
        skip: &BTreeSet<FeatureUid>,
    ) -> Vec<String> {
        let assembly = self.assembly.clone();
        let made_name = assembly.name(made);
        let inner_name = assembly
            .occurrence(occurrence)
            .map(|o| assembly.name(o.component))
            .unwrap_or_default();
        let mut lost_lines = Vec::new();
        for f in &mut self.features {
            if skip.contains(&f.uid) {
                continue;
            }
            let component = f.component;
            let deepen = |path: &mut OccurrencePath, geometry: &GeomRef| -> bool {
                if fixed_frame(geometry)
                    && crate::joints::path_component(&assembly, component, &path.0) == Ok(made)
                {
                    path.0.push(occurrence);
                    return true;
                }
                false
            };
            let mut lost = false;
            let mut origin = |o: &mut JointOrigin| {
                let deepened = deepen(&mut o.occurrence, &o.geometry);
                // A fixed or origin axis goes along on the same path; any
                // other direction names geometry that stays with `made`.
                if deepened
                    && let Some(d) = o.direction.as_mut()
                    && !fixed_frame(&d.geometry)
                {
                    d.geometry = lost_direction(marker);
                    lost = true;
                }
                deepened
            };
            let mut def = f.def.clone();
            let mut changed = false;
            match &mut def {
                // With its offsets' references (mitcad#5789).
                FeatureDef::Joint(j) => {
                    for o in j.origins_mut() {
                        changed |= origin(o);
                    }
                }
                FeatureDef::AsBuiltJoint(j) => {
                    // With the slide's line (mitcad#3856).
                    for o in j.origins_mut() {
                        changed |= origin(o);
                    }
                }
                FeatureDef::ConstraintSet(set) => {
                    for row in &mut set.rows {
                        for o in [&mut row.a, &mut row.b]
                            .into_iter()
                            .chain(row.a2.as_mut())
                            .chain(row.b2.as_mut())
                        {
                            changed |= origin(o);
                        }
                    }
                }
                FeatureDef::BoundLength(b) => {
                    changed |= deepen(&mut b.from.occurrence, &b.from.geometry);
                    changed |= deepen(&mut b.to.occurrence, &b.to.geometry);
                }
                // The faces an edge frame's ends are cut to (mitcad#8196).
                FeatureDef::EdgeFrame(e) => {
                    for (_, trim) in e.trims_mut() {
                        changed |= deepen(&mut trim.occurrence, &trim.geometry);
                    }
                }
                // A Measured Parameter's picks (mitcad#4708).
                FeatureDef::MeasuredParameter(m) => {
                    for p in m.all_picks_mut() {
                        changed |= deepen(&mut p.occurrence, &p.geometry);
                    }
                }
                FeatureDef::MotionLink(l) => {
                    for o in l.coupling.origins_mut() {
                        changed |= origin(o);
                    }
                }
                _ => {}
            }
            if lost {
                lost_lines.push(format!(
                    "{}: its point goes on into {inner_name}, but the geometry its direction is \
                     along stays with {made_name}; the direction is lost, and the joint fails \
                     until it is given a new one",
                    f.name
                ));
            }
            if changed {
                Arc::make_mut(f).def = def;
            }
        }
        lost_lines
    }

    /// A linked design kept with its components read again: everything
    /// made for it updated in place (see the module docs). Adds a line to
    /// `messages` per part gone that stays and per flexible occurrence's
    /// own value dropped.
    pub(super) fn update_link_tree(
        &mut self,
        update: TreeUpdate,
        messages: &mut Vec<String>,
    ) -> Result<(), ModelError> {
        let TreeUpdate {
            component: made,
            digest,
            file,
            read,
            envelopes,
            options,
            failures,
        } = update;
        let Some(mut link) = self.assembly.component(made).and_then(|c| c.link.clone()) else {
            return Ok(());
        };
        let Some(mut tree) = link.tree.clone() else {
            return Ok(());
        };
        // It has the file; what the design links in turn is recorded after
        // (mitcad#8165).
        self.linked_through.remove(&made);
        // Linked with options (mitcad#2695): the options it is read in, its
        // source kept in the design.
        if let Some(options) = options {
            tree.options = Some(self.keep_tree_options(options));
        }
        // Only the options changed: what was made stays as it was.
        let Some(mut read) = read else {
            if let Some(l) = self
                .assembly
                .component_mut(made)
                .and_then(|c| c.link.as_mut())
            {
                l.digest = digest;
                l.tree = Some(tree);
            }
            return Ok(());
        };
        messages.extend(read.messages.iter().cloned());
        // Standing for the design's one component, or its root again
        // (mitcad#2429): back with its root, the one component it stood
        // for gets one of its own and the references follow (mitcad#2441),
        // before what was made is taken as the link's previous state, so
        // that the update keeps that component as made for it.
        if let Some(top) = self.take_top(made, &mut tree, read.top) {
            let line = self.open_top(made, &mut link, &mut tree, &top, &mut read, &file)?;
            messages.push(line);
        }
        let prior_tree = tree.clone();
        let prior_assembly = self.assembly.clone();
        // The root's own bodies (its mount frames once the components are
        // placed, mitcad#4955).
        let kept = read.kept_root();
        self.set_tree_bodies(link.feature, read.root.clone(), &read.root_looks, &kept)?;
        // A board's bodies keep the names its design gives them
        // (mitcad#3006).
        if link.board.is_some() {
            self.name_board_bodies(link.feature);
        }
        // The design's own purchased items now (mitcad#2941).
        if let Some(c) = self.assembly.component_mut(made) {
            c.take_given(read.root_given.clone());
        }
        for (feature, bodies) in envelopes {
            self.set_tree_bodies(feature, bodies, &[], &BTreeSet::new())?;
        }

        // The components: taken again, or new.
        let mut placed = PlacedTree::new(made);
        for record in &mut tree.components {
            record.gone = true;
        }
        for c in &read.components {
            let found = tree.components.iter().position(|t| {
                t.gone
                    && Some(t.component) == c.previous
                    && t.source == c.source
                    && self.assembly.exists(t.component)
                    && self.entry(t.feature).is_some()
            });
            match found {
                Some(i) => {
                    let (component, feature) =
                        (tree.components[i].component, tree.components[i].feature);
                    self.set_tree_bodies(feature, c.bodies.clone(), &c.looks, &BTreeSet::new())?;
                    self.follow_board_properties(component, &c.properties);
                    // Renamed in the design: renamed here.
                    if tree.components[i].name != c.name {
                        let name = self.free_component_name(&c.name);
                        if let Some(def) = self.assembly.component_mut(component) {
                            def.name = name;
                        }
                    }
                    // Its purchased items in the design now (mitcad#2941).
                    if let Some(def) = self.assembly.component_mut(component) {
                        def.take_given(c.given.clone());
                    }
                    self.assembly.set_policy(component, c.policy);
                    tree.components[i].name = c.name.clone();
                    tree.components[i].gone = false;
                    tree.components[i].library = Some(c.library);
                    tree.components[i].nested = Some(c.nested.clone());
                    placed.components.insert(c.variant, component);
                }
                None => {
                    let record = self.new_tree_component(c, &file)?;
                    if let Some(previous) = c.previous.and_then(|previous| {
                        prior_tree
                            .components
                            .iter()
                            .find(|r| r.component == previous)
                    }) {
                        let position = self.require(record.feature)?;
                        let after = self.require(previous.feature)? + 1;
                        if after < position {
                            let entry = self.features.remove(position);
                            self.features.insert(after, entry);
                        }
                    }
                    placed.components.insert(c.variant, record.component);
                    tree.components.push(record);
                }
            }
        }

        // The occurrences: placed and grounded again, or new. Shown and
        // see-through stay as this design has them, but for those the
        // design shows by a condition (mitcad#2695).
        for record in &mut tree.occurrences {
            record.gone = true;
        }
        let mut split = BTreeSet::new();
        let whole = link.parts.is_none() && read.parts.is_none();
        for o in &read.occurrences {
            let component = placed.components[&o.component];
            let parent = placed.components[&o.parent];
            let found = tree.occurrences.iter().position(|t| {
                t.gone
                    && Some(t.occurrence) == o.previous
                    && t.source == o.source
                    && self.assembly.occurrence(t.occurrence).is_some_and(|x| {
                        (x.parent == parent
                            || (whole
                                && prior_tree
                                    .occurrences
                                    .iter()
                                    .filter(|row| row.source == o.source && !row.gone)
                                    .count()
                                    == 1))
                            && read
                                .components
                                .iter()
                                .find(|c| c.variant == o.component)
                                .is_some_and(|c| {
                                    prior_tree.components.iter().any(|old| {
                                        old.component == x.component && old.source == c.source
                                    })
                                })
                    })
            });
            let uid = match found {
                Some(i) => {
                    tree.occurrences[i].gone = false;
                    let uid = tree.occurrences[i].occurrence;
                    if let Some(x) = self.assembly.occurrence_mut(uid) {
                        if x.component != component {
                            split.insert(uid);
                        }
                        x.parent = parent;
                        x.component = component;
                        x.transform = o.transform;
                        x.grounded = o.grounded;
                        // Shown by a condition of the design: as the
                        // condition says now (mitcad#2695).
                        if o.conditioned {
                            x.visible = o.visible;
                        }
                    }
                    uid
                }
                None => {
                    let uid = self.place_tree_occurrence(component, parent, o);
                    tree.occurrences.push(LinkedOccurrence {
                        source: o.source,
                        occurrence: uid,
                        gone: false,
                    });
                    uid
                }
            };
            placed
                .occurrences
                .insert((o.parent, o.source), (uid, o.component));
        }
        // The mount frames: the root's in the linked component, those of
        // the design's components on the components made for them
        // (mitcad#4955).
        let homes: Vec<Option<(ComponentUid, Transform)>> =
            read.mounts.iter().map(|m| frame_home(&placed, m)).collect();
        super::mounts::update_tree_mounts(self, made, &read.mounts, &homes, &|c| tree.holds(c))?;
        let remap = LinkPathRemap {
            root: made,
            before: &prior_assembly,
            old: &prior_tree,
            new: &tree,
            placed: &placed,
        };
        self.remap_parent_links(&remap, &split)?;

        // The joints, as-built joints and rigid groups: edited in place
        // (their uids stay), new, or gone.
        let mut kept = Vec::new();
        let mut replacements = BTreeMap::<FeatureUid, Vec<FeatureUid>>::new();
        for f in &read.features {
            let Some(def) = tree_feature_def(f, &placed) else {
                continue;
            };
            let component = placed.components[&f.component];
            let same = tree
                .features
                .iter()
                .find(|row| {
                    row.source == f.source
                        && self.entry(row.feature).is_some_and(|e| {
                            e.component == component && e.def.type_name() == def.type_name()
                        })
                })
                .cloned();
            // The name goes with the definition (mitcad#7367).
            let mut named = None;
            let feature = match same {
                Some(row) => {
                    named = Some(self.follow_feature_name(&row, row.feature, &f.name)?);
                    self.edit_feature(row.feature, &def)?;
                    row.feature
                }
                None => {
                    let feature = self.add_tree_feature(f, component, &def)?;
                    if let Some(previous) = prior_tree
                        .features
                        .iter()
                        .find(|row| row.source == f.source)
                    {
                        let position = self.require(feature)?;
                        let after = self.require(previous.feature)? + 1;
                        if after < position {
                            let entry = self.features.remove(position);
                            self.features.insert(after, entry);
                        }
                    }
                    feature
                }
            };
            placed.features.insert((f.component, f.source), feature);
            let owner = if f.component == Variant::ROOT {
                Some(made)
            } else {
                read.components
                    .iter()
                    .find(|c| c.variant == f.component)
                    .and_then(|c| c.previous)
            };
            if let Some(old) = prior_tree.features.iter().find(|row| {
                row.source == f.source
                    && self
                        .entry(row.feature)
                        .is_some_and(|e| Some(e.component) == owner)
            }) && old.feature != feature
            {
                // It takes the place of one that may have been renamed here.
                named = Some(self.follow_feature_name(old, feature, &f.name)?);
                replacements.entry(old.feature).or_default().push(feature);
            }
            if let Some(old) = named.as_ref().and_then(|n| n.replaced.as_ref()) {
                messages.push(self.replaced_name_line(made, old, &f.name, &file));
            }
            kept.push(LinkedFeature {
                source: f.source,
                feature,
                name: match named {
                    Some(named) => Some(named.given),
                    None => self.entry(feature).map(|e| e.name.clone()),
                },
            });
        }
        let gone: BTreeSet<FeatureUid> = tree
            .features
            .iter()
            .map(|f| f.feature)
            .filter(|uid| !kept.iter().any(|k| k.feature == *uid) && self.entry(*uid).is_some())
            .collect();
        let gone_names: BTreeMap<FeatureUid, String> = gone
            .iter()
            .filter_map(|uid| Some((*uid, self.entry(*uid)?.name.clone())))
            .collect();
        let choosing = !crate::assembly::same_parts(read.parts.as_deref(), link.parts.as_deref());
        if !gone.is_empty() {
            if choosing {
                messages.extend(gone_names.iter().filter(|(uid, _)| !replacements.contains_key(uid)).map(|(_, name)| {
                    format!(
                        "{name} was dropped because its parts or related joints were not chosen"
                    )
                }));
            }
            let mut removed = gone.clone();
            removed.extend(self.dependents(&gone));
            self.remove_features(&removed);
        }
        let fresh: BTreeSet<FeatureUid> = kept
            .iter()
            .map(|k| k.feature)
            .filter(|uid| !prior_tree.features.iter().any(|row| row.feature == *uid))
            .collect();
        self.order_tree_features(&kept, &fresh);
        tree.features = kept;
        let remap = LinkPathRemap {
            root: made,
            before: &prior_assembly,
            old: &prior_tree,
            new: &tree,
            placed: &placed,
        };
        self.take_inner_flex(&read, &placed);

        // A flexible occurrence of the linked component keeps its own
        // values of the joints still there, within their limits now; those
        // of joints gone are dropped, with a line.
        let flexible: Vec<OccurrenceUid> = self
            .assembly
            .occurrences
            .iter()
            .filter(|o| {
                o.flexible.is_some()
                    && (o.component == made || prior_assembly.contains(o.component, made))
            })
            .map(|o| o.uid)
            .collect();
        for uid in flexible {
            let name = self.assembly.occurrence_name(uid);
            let Some(occurrence) = self.assembly.occurrence(uid) else {
                continue;
            };
            let scope = occurrence.component;
            let Some(mut flex) = occurrence.flexible.clone() else {
                continue;
            };
            let accessible = flexible_components(&self.assembly, scope);
            for (joint, joint_name) in &gone_names {
                if !replacements.contains_key(joint)
                    && (flex.position.contains_key(joint) || flex.start.contains_key(joint))
                {
                    let why = if choosing {
                        "the chosen parts no longer have the joint".to_owned()
                    } else {
                        format!("{file} no longer has the joint")
                    };
                    messages.push(format!(
                        "{name}: its own value of {joint_name} is dropped, as {why}"
                    ));
                }
            }
            for values in [&mut flex.position, &mut flex.start] {
                for (old, new) in &replacements {
                    if let Some(value) = values.get(old).cloned() {
                        for uid in new {
                            if self
                                .entry(*uid)
                                .is_some_and(|entry| accessible.contains(&entry.component))
                            {
                                values.entry(*uid).or_insert_with(|| value.clone());
                            }
                        }
                    }
                }
            }
            for placement in &mut flex.placements {
                remap.path(scope, &mut placement.path);
            }
            let keep = |joint: &FeatureUid, _: &mut BTreeMap<Motion, f64>| {
                self.entry(*joint).is_some_and(|entry| {
                    !replacements.contains_key(joint) || accessible.contains(&entry.component)
                })
            };
            flex.position.retain(keep);
            flex.start.retain(keep);
            for (joint, values) in flex.position.iter_mut().chain(flex.start.iter_mut()) {
                let limits = self.joint_limits(*joint);
                for (motion, v) in values.iter_mut() {
                    if let Some((min, max)) = limits.get(motion) {
                        *v = v
                            .max(min.unwrap_or(f64::NEG_INFINITY))
                            .min(max.unwrap_or(f64::INFINITY));
                    }
                }
            }
            if let Some(o) = self.assembly.occurrence_mut(uid) {
                o.flexible = Some(flex);
            }
        }
        // The parts the design no longer has: those a feature of this
        // design uses stay where they are, with their saved bodies and a
        // line; the others go, with the components no longer placed.
        // A part the design no longer has lists none of its purchased
        // items (mitcad#2941) and has none of its flow data.
        for record in tree.components.iter().filter(|t| t.gone) {
            if let Some(def) = self.assembly.component_mut(record.component) {
                def.take_given(Default::default());
            }
        }
        let used = self.used_outside(&tree, made);
        let mut dropped = BTreeSet::new();
        for record in tree.occurrences.iter().filter(|t| t.gone) {
            if self.assembly.occurrence(record.occurrence).is_none() {
                continue;
            }
            if used.contains(&record.occurrence) {
                let name = self.assembly.occurrence_name(record.occurrence);
                let why = if choosing {
                    "was not chosen".to_owned()
                } else {
                    format!("is no longer in {file}")
                };
                messages.push(format!(
                    "{name} {why}; it stays where it was, as this design uses it"
                ));
            } else {
                dropped.insert(record.occurrence);
            }
        }
        self.assembly
            .occurrences
            .retain(|o| !dropped.contains(&o.uid));
        let unplaced: BTreeSet<ComponentUid> = tree
            .components
            .iter()
            .map(|t| t.component)
            .filter(|c| {
                self.assembly.exists(*c) && self.assembly.occurrences_of(*c).next().is_none()
            })
            .collect();
        if !unplaced.is_empty() {
            self.delete_components(unplaced);
        }
        let mut orphans = crate::joints::orphaned(self);
        if !orphans.is_empty() {
            orphans.extend(self.dependents(&orphans));
            self.remove_features(&orphans);
        }
        tree.components
            .retain(|t| self.assembly.exists(t.component) && self.entry(t.feature).is_some());
        tree.occurrences
            .retain(|t| self.assembly.occurrence(t.occurrence).is_some());
        tree.features.retain(|t| self.entry(t.feature).is_some());

        if let Some(l) = self
            .assembly
            .component_mut(made)
            .and_then(|c| c.link.as_mut())
        {
            l.digest = digest;
            l.looks = true;
            l.grain = true;
            l.parts = read.parts;
            l.tree = Some(tree);
            l.failures = failures;
        }
        Ok(())
    }
}

/// Puts linked designs kept with their components, read again, into a
/// state (`update_links`, `update_link`); the lines they give.
pub(super) fn apply_tree_updates(
    state: &mut DocState,
    updates: Vec<TreeUpdate>,
) -> Result<Vec<String>, ModelError> {
    let mut messages = Vec::new();
    for update in updates {
        state.update_link_tree(update, &mut messages)?;
    }
    Ok(messages)
}

/// A linked design's record of what was made for its components
/// (mitcad#2209) after a copy of the linked component into `design`
/// (Save Component, the links inside the saved one): by the copies'
/// uids, leaving out what was not copied.
pub(super) fn copied_tree(
    tree: &LinkTree,
    source: &DocState,
    design: &DocState,
    copy: &ComponentCopy,
) -> LinkTree {
    let components: BTreeMap<ComponentUid, ComponentUid> = copy
        .occurrences
        .iter()
        .filter_map(|(from, to)| {
            Some((
                source.assembly.occurrence(*from)?.component,
                design.assembly.occurrence(*to)?.component,
            ))
        })
        .collect();
    LinkTree {
        components: tree
            .components
            .iter()
            .filter_map(|c| {
                Some(LinkedComponent {
                    component: *components.get(&c.component)?,
                    feature: *copy.features.get(&c.feature)?,
                    ..c.clone()
                })
            })
            .collect(),
        occurrences: tree
            .occurrences
            .iter()
            .filter_map(|o| {
                Some(LinkedOccurrence {
                    occurrence: *copy.occurrences.get(&o.occurrence)?,
                    ..o.clone()
                })
            })
            .collect(),
        features: tree
            .features
            .iter()
            .filter_map(|f| {
                Some(LinkedFeature {
                    feature: *copy.features.get(&f.feature)?,
                    ..f.clone()
                })
            })
            .collect(),
        envelopes: tree
            .envelopes
            .iter()
            .filter_map(|envelope| {
                Some(crate::assembly::TreeEnvelope {
                    feature: *copy.features.get(&envelope.feature)?,
                    occurrences: envelope
                        .occurrences
                        .iter()
                        .filter_map(|o| copy.occurrences.get(o).copied())
                        .collect(),
                    detail: envelope.detail,
                })
            })
            .collect(),
        // It stands for the design's one component as before (mitcad#2429).
        top: tree.top,
        // Read in the same options (mitcad#2695); the saved design keeps
        // the sources.
        options: tree.options.clone(),
    }
}
