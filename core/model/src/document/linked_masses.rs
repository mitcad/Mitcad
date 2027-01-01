// SPDX-License-Identifier: MIT
//! The mass overrides of linked designs (mitcad#8185; `mass_overrides.rs`):
//! a mass entered in a part's own file is the part's mass wherever the file
//! is linked, at any depth.
//!
//! **What a link keeps** ([`ExternalLink::masses`], [`LinkedMass`]): every
//! override in effect in its design, its own and those of the designs it
//! links in turn, in that design's names. A link takes them with the
//! design's policy (`linked_policy.rs`), so whenever a changed file is
//! taken: changed values come, and an override taken away there goes here.
//! They are known without the file. A link saved before it kept them takes
//! those of its unchanged file once ([`wants_masses`]).
//!
//! **What they mean here** ([`DocState::inherited_mass`]): nothing is copied
//! into the design's own overrides. A target of this design is named as the
//! linked design names it, by the records of what was made for what
//! ([`crate::assembly::LinkTree`], `LinkedSource::body`, `LinkLook::body`),
//! and looked up there. So the design's own override of the same target
//! counts first, and restoring it shows what the link gives now.
//!
//! **A design that comes in flat** has no components here. The one component
//! a design stands for ([`LinkedMass::whole`]) is the linked component
//! itself; the override of any other component stands for the bodies that
//! came in through it, a part of the linked component's
//! ([`DocState::inherited_part`]). Its center and moments are moved from the
//! component's coordinates into the linked one's by where the evaluated
//! design places it ([`Document::place_masses`]).
//!
//! **Of chosen parts**, an override of a component counts where the whole
//! component was chosen: it is not the mass of a piece of it. Nor is it that
//! of one part of a library design of several parts, which are told by
//! their bodies alone.
//!
//! **A copy has no link** ([`Unlinked`]): Paste New, Insert Component as a
//! copy, Make Unique and the copies for another design make what the links
//! give the copy's own overrides, this design's own first. The override of
//! a component that came in flat is then that of the component or the body
//! that stands for the same alone; one of some of several bodies has none
//! and is left out, which is said ([`LeftOut::linked_masses`]). Save
//! Component as Design keeps the links with what they give.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::accepted_overlaps::{base_of, source_body};
use super::component_options::{configured_part, file_source};
use super::copy::LeftOut;
use super::link_tree::single_component;
use super::mass_overrides::{MassOverride, MassOverrideFile, MassTarget};
use super::{ComponentCopy, DocState, Document, ModelError};
use crate::assembly::{Assembly, ExternalLink, LinkTree};
use crate::features::{FeatureDef, OccurrencePath, is_false};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::transform::Transform;

/// How deep linked occurrences are followed (a guard against cycles in
/// loaded data).
const MAX_DEPTH: usize = 64;

/// An override in effect in a linked design, in that design's names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "LinkedMassFile", into = "LinkedMassFile")]
pub struct LinkedMass {
    target: MassTarget,
    value: MassOverride,
    /// For a component's: the occurrences that place it there, by which a
    /// flat link knows the bodies that came through it.
    occurrences: Vec<OccurrenceUid>,
    /// For a component's that stands for some of its bodies only (a part of
    /// a design linked flat there): those. Empty: all the component holds.
    bodies: Vec<BodyUid>,
    /// It is on the one component the design stands for.
    whole: bool,
    /// With a center or moments given: where the design places the target's
    /// coordinates, by the path; none for a design linked with its
    /// components, which has them here too.
    places: Vec<(Vec<OccurrenceUid>, Transform)>,
}

/// A [`LinkedMass`] as the design file has it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LinkedMassFile {
    of: MassOverrideFile,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    occurrences: Vec<OccurrenceUid>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    bodies: Vec<BodyUid>,
    #[serde(default, skip_serializing_if = "is_false")]
    whole: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    places: Vec<LinkedPlace>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LinkedPlace {
    occurrence: OccurrencePath,
    transform: Transform,
}

impl From<LinkedMass> for LinkedMassFile {
    fn from(mass: LinkedMass) -> Self {
        Self {
            of: MassOverrideFile::of(&mass.target, &mass.value),
            occurrences: mass.occurrences,
            bodies: mass.bodies,
            whole: mass.whole,
            places: mass
                .places
                .into_iter()
                .map(|(path, transform)| LinkedPlace {
                    occurrence: OccurrencePath(path),
                    transform,
                })
                .collect(),
        }
    }
}

impl TryFrom<LinkedMassFile> for LinkedMass {
    type Error = String;

    fn try_from(file: LinkedMassFile) -> Result<Self, String> {
        let (target, value) = file.of.read()?;
        Ok(Self {
            target,
            value,
            occurrences: file.occurrences,
            bodies: file.bodies,
            whole: file.whole,
            places: file
                .places
                .into_iter()
                .map(|place| (place.occurrence.0, place.transform))
                .collect(),
        })
    }
}

/// Whether the value has coordinates of its own.
fn is_given(value: &MassOverride) -> bool {
    value.center.is_some() || value.inertia.is_some()
}

impl LinkedMass {
    /// Its value in the coordinates of a flat link's component, for the
    /// bodies that came in through `path`. None where the place of a given
    /// center is not known, which no link taken as this module takes it has.
    fn placed_at(&self, link: &ExternalLink, path: &[OccurrenceUid]) -> Option<MassOverride> {
        // The root's own bodies, or those of the one component whose
        // coordinates the link has.
        let own =
            path.is_empty() || (path.len() == 1 && link.references.as_ref().is_some_and(|r| r.top));
        if own || !is_given(&self.value) {
            return Some(self.value);
        }
        let (_, place) = self.places.iter().find(|(at, _)| at == path)?;
        Some(self.value.placed(place))
    }

    /// The path of the one component of the design, when it is on that.
    fn whole_path(&self) -> Option<Vec<OccurrenceUid>> {
        if !self.whole {
            return None;
        }
        match &self.target {
            MassTarget::Occurrence(path) => Some(path.clone()),
            _ => Some(self.occurrences.clone()),
        }
    }
}

/// Whether the design file `text` may have mass overrides. A design read
/// from it says which: this only spares reading one that has none.
fn names_masses(text: &str) -> bool {
    ["\"mass_overrides\"", "\"linked_masses\""]
        .iter()
        .any(|key| text.contains(key))
}

/// Whether `link`, whose source `text` is unchanged, was made before links
/// kept their designs' mass overrides and has any to take: it is read again,
/// once. A board's file has none.
pub(super) fn wants_masses(link: &ExternalLink, text: &str) -> bool {
    link.masses.is_empty() && link.board.is_none() && names_masses(text)
}

/// The occurrences of the linked design that `inside`, occurrences here from
/// its linked component down, were made for, from its root. A flat link has
/// none.
fn source_path(link: &ExternalLink, inside: &[OccurrenceUid]) -> Option<Vec<OccurrenceUid>> {
    let Some(tree) = &link.tree else {
        return inside.is_empty().then(Vec::new);
    };
    let mut path: Vec<OccurrenceUid> = tree.top.iter().map(|top| top.occurrence).collect();
    for occurrence in inside {
        let made = tree
            .occurrences
            .iter()
            .find(|o| o.occurrence == *occurrence)?;
        path.push(made.source);
    }
    Some(path)
}

/// Whether the component the linked design places by `path` came in whole.
fn came_whole(link: &ExternalLink, path: &[OccurrenceUid]) -> bool {
    link.parts.as_ref().is_none_or(|parts| {
        parts
            .iter()
            .any(|part| part.body.is_none() && path.starts_with(&part.occurrence))
    })
}

/// The component of the linked design that `component` stands for: one made
/// for its components, or the linked one `of` for its one component.
fn source_component(
    tree: &LinkTree,
    of: ComponentUid,
    component: ComponentUid,
) -> Option<ComponentUid> {
    if component == of {
        return tree.top.map(|top| top.component);
    }
    tree.components
        .iter()
        .find(|made| made.component == component)
        .map(|made| made.source)
}

/// An override that a linked design gives a target here.
pub(super) struct InheritedMass {
    /// The linked component whose design gives it.
    pub from: ComponentUid,
    pub target: MassTarget,
    /// The bodies of the target it stands for; empty: all it holds.
    pub bodies: Vec<BodyUid>,
    pub value: MassOverride,
}

impl DocState {
    /// Whether any override counts in the design: its own or a linked
    /// design's.
    pub(super) fn has_masses(&self) -> bool {
        !self.mass_overrides.is_empty() || self.links_give_masses()
    }

    fn links_give_masses(&self) -> bool {
        self.assembly
            .components
            .iter()
            .any(|c| c.link.as_ref().is_some_and(|l| !l.masses.is_empty()))
    }

    /// The overrides the link of `component` keeps.
    fn kept_masses(&self, component: ComponentUid) -> &[LinkedMass] {
        self.assembly
            .component(component)
            .and_then(|c| c.link.as_ref())
            .map(|link| link.masses.as_slice())
            .unwrap_or_default()
    }

    /// Whether the component `component` linked with options has given
    /// centers or moments to be placed again: its options `changed`, or its
    /// link took others than the design had `before`.
    pub(super) fn masses_to_place(
        &self,
        before: &DocState,
        component: ComponentUid,
        changed: bool,
    ) -> bool {
        let masses = self.kept_masses(component);
        masses.iter().any(|mass| is_given(&mass.value))
            && (changed || before.kept_masses(component) != masses)
    }

    /// The link of `component` keeps `masses`.
    pub(super) fn keep_masses(&mut self, component: ComponentUid, masses: Vec<LinkedMass>) {
        if let Some(link) = self
            .assembly
            .component_mut(component)
            .and_then(|c| c.link.as_mut())
        {
            link.masses = masses;
        }
    }

    /// The linked component that `component` is or was made for, when its
    /// design has overrides.
    fn mass_link_of(&self, component: ComponentUid) -> Option<(ComponentUid, &ExternalLink)> {
        self.assembly.components.iter().find_map(|c| {
            let link = c.link.as_ref().filter(|link| !link.masses.is_empty())?;
            let holds = c.uid == component
                || link
                    .tree
                    .as_ref()
                    .is_some_and(|t| t.components.iter().any(|m| m.component == component));
            holds.then_some((c.uid, link))
        })
    }

    /// The linked component on `path` whose design has overrides, with how
    /// many occurrences of the path place it.
    fn mass_link_on(&self, path: &[OccurrenceUid]) -> Option<(usize, ComponentUid, &ExternalLink)> {
        path.iter().zip(1usize..).find_map(|(o, depth)| {
            let component = self.assembly.occurrence(*o)?.component;
            let link = self.assembly.component(component)?.link.as_ref()?;
            (!link.masses.is_empty()).then_some((depth, component, link))
        })
    }

    /// The body of the linked design that `body` is, with the occurrences a
    /// flat link brought it through.
    fn mass_source(
        &self,
        link: &ExternalLink,
        body: BodyUid,
    ) -> Option<(BodyUid, Vec<OccurrenceUid>)> {
        match &self.entry(body.feature)?.def {
            FeatureDef::Base(def) => def
                .bodies
                .iter()
                .zip(0u32..)
                .find(|(_, i)| def.body_uid(body.feature, *i) == body)
                .and_then(|(b, _)| source_body(&b.source.as_ref()?.body)),
            FeatureDef::DerivedPart(_) if link.feature == body.feature => link
                .given
                .get(usize::try_from(body.index).ok()?)
                .and_then(|look| source_body(look.body.as_ref()?)),
            _ => None,
        }
    }

    /// Whether the linked design's components can be told from the bodies
    /// of the flat link `link`: not from those of one part of a library
    /// design of several parts, which may have but some of a component's.
    fn tells_components(&self, link: &ExternalLink) -> bool {
        !matches!(
            self.entry(link.feature).map(|e| &e.def),
            Some(FeatureDef::DerivedPart(def)) if !def.bodies.is_empty()
        )
    }

    /// The override of the one component a linked design stands for, in the
    /// linked component's coordinates: its occurrence's first.
    fn whole_mass(&self, link: &ExternalLink) -> Option<MassOverride> {
        let stands = match &link.tree {
            Some(tree) => tree.top.is_some(),
            None => self.tells_components(link),
        };
        if !stands {
            return None;
        }
        let of = |occurrence: bool| {
            link.masses.iter().find_map(|mass| {
                let path = mass.whole_path()?;
                let its = matches!(mass.target, MassTarget::Occurrence(_)) == occurrence;
                if !its || !mass.bodies.is_empty() || !came_whole(link, &path) {
                    return None;
                }
                if link.tree.is_some() || mass.places.is_empty() {
                    // The component's own coordinates.
                    return Some(mass.value);
                }
                mass.placed_at(link, &path)
            })
        };
        of(true).or_else(|| of(false))
    }

    /// Where the design of a link with its components has the component
    /// `component`, made for one of its: the occurrences there of the first
    /// placement here.
    fn linked_example(
        &self,
        of: ComponentUid,
        link: &ExternalLink,
        component: ComponentUid,
    ) -> Option<Vec<OccurrenceUid>> {
        let tree = link.tree.as_ref()?;
        let mut inside = Vec::new();
        let mut at = component;
        while at != of {
            let placed = self
                .assembly
                .occurrences_of(at)
                .find(|o| tree.occurrences.iter().any(|m| m.occurrence == o.uid))?;
            inside.push(placed.uid);
            at = placed.parent;
            if inside.len() > MAX_DEPTH {
                return None;
            }
        }
        inside.reverse();
        source_path(link, &inside)
    }

    /// The override a linked design gives `target`, whatever this design
    /// has for it: a body's of a flat link by the placement it came through
    /// first.
    pub(super) fn inherited_mass(
        &self,
        target: &MassTarget,
    ) -> Option<(ComponentUid, MassOverride)> {
        let find = |link: &ExternalLink, wanted: &MassTarget| {
            link.masses
                .iter()
                .find(|mass| mass.target == *wanted && mass.bodies.is_empty())
                .map(|mass| mass.value)
        };
        match target {
            MassTarget::Component(component) => {
                let (of, link) = self.mass_link_of(*component)?;
                let value = if *component == of {
                    self.whole_mass(link)
                } else {
                    let source = source_component(link.tree.as_ref()?, of, *component)?;
                    let found = find(link, &MassTarget::Component(source))?;
                    let whole = link.parts.is_none()
                        || self
                            .linked_example(of, link, *component)
                            .is_some_and(|path| came_whole(link, &path));
                    whole.then_some(found)
                }?;
                Some((of, value))
            }
            MassTarget::Occurrence(path) => {
                let (depth, of, link) = self.mass_link_on(path)?;
                // The linked component's own placement is this design's.
                if depth == path.len() {
                    return None;
                }
                let there = source_path(link, &path[depth..])?;
                if !came_whole(link, &there) {
                    return None;
                }
                Some((of, find(link, &MassTarget::Occurrence(there))?))
            }
            MassTarget::BodyAt(body, path) => {
                let (depth, of, link) = self.mass_link_on(path)?;
                link.tree.as_ref()?;
                let there = source_path(link, &path[depth..])?;
                let (source, _) = self.mass_source(link, *body)?;
                Some((of, find(link, &MassTarget::BodyAt(source, there))?))
            }
            MassTarget::Body(body) => {
                let (of, link) = self.mass_link_of(self.entry(body.feature)?.component)?;
                let (source, inside) = self.mass_source(link, *body)?;
                if link.tree.is_some() {
                    return Some((of, find(link, &MassTarget::Body(source))?));
                }
                let at = |wanted: MassTarget| {
                    let mass = link.masses.iter().find(|mass| mass.target == wanted)?;
                    mass.placed_at(link, &inside)
                };
                let value = at(MassTarget::body_at(source, inside.clone()))
                    .or_else(|| at(MassTarget::Body(source)))?;
                Some((of, value))
            }
        }
    }

    /// The override a linked design gives a component of its that came in
    /// flat, `body` among its bodies: it stands for those, some of the
    /// component's that holds them here. Its value in that one's
    /// coordinates.
    pub(super) fn inherited_part(&self, body: BodyUid) -> Option<InheritedMass> {
        let component = self.entry(body.feature)?.component;
        let (of, link) = self.mass_link_of(component)?;
        let parts_here = |takes: &dyn Fn(BodyUid, &[OccurrenceUid]) -> bool| -> Vec<BodyUid> {
            self.linked_source_bodies(link, body.feature)
                .into_iter()
                .filter(|(_, (source, inside), _)| takes(*source, inside))
                .map(|(here, _, _)| here)
                .collect()
        };
        let made = |bodies: Vec<BodyUid>, value: MassOverride| InheritedMass {
            from: of,
            target: MassTarget::Component(component),
            bodies,
            value,
        };
        let (source, inside) = self.mass_source(link, body)?;
        if let Some(tree) = &link.tree {
            // A part there already, of a design that one links flat.
            let there = MassTarget::Component(source_component(tree, of, component)?);
            let mass = link
                .masses
                .iter()
                .find(|mass| mass.target == there && mass.bodies.contains(&source))?;
            let bodies = parts_here(&|source, _| mass.bodies.contains(&source));
            return Some(made(bodies, mass.value));
        }
        if !self.tells_components(link) {
            return None;
        }
        // From the outermost component it came through down, each by its
        // occurrence first.
        for depth in 1..=inside.len() {
            let prefix = &inside[..depth];
            if !came_whole(link, prefix) {
                continue;
            }
            let last = inside[depth - 1];
            let own = depth == inside.len();
            let found = |rank: usize| {
                link.masses.iter().filter(|mass| !mass.whole).find(|mass| {
                    match (&mass.target, rank) {
                        (MassTarget::Occurrence(path), 0) => path == prefix,
                        (MassTarget::Component(_), 1) => {
                            mass.bodies.is_empty() && mass.occurrences.contains(&last)
                        }
                        (MassTarget::Component(_), 2) => {
                            own && mass.bodies.contains(&source) && mass.occurrences.contains(&last)
                        }
                        _ => false,
                    }
                })
            };
            if let Some(mass) = (0..3).find_map(found) {
                let bodies = parts_here(&|source, at| {
                    if mass.bodies.is_empty() {
                        at.starts_with(prefix)
                    } else {
                        at == prefix && mass.bodies.contains(&source)
                    }
                });
                return Some(made(bodies, mass.placed_at(link, prefix)?));
            }
        }
        None
    }

    /// Every override the linked designs give, with the target here,
    /// whatever this design has for it.
    pub(super) fn inherited_masses(&self) -> Vec<InheritedMass> {
        let mut found: Vec<InheritedMass> = Vec::new();
        for c in &self.assembly.components {
            let Some(link) = c.link.as_ref().filter(|link| !link.masses.is_empty()) else {
                continue;
            };
            let mut add = |target: MassTarget| {
                if let Some((from, value)) = self.inherited_mass(&target) {
                    found.push(InheritedMass {
                        from,
                        target,
                        bodies: Vec::new(),
                        value,
                    });
                }
            };
            let made = link.tree.iter().flat_map(|tree| &tree.components);
            let holders: Vec<(ComponentUid, FeatureUid)> = std::iter::once((c.uid, link.feature))
                .chain(made.map(|m| (m.component, m.feature)))
                .collect();
            let bodies_of = |component: ComponentUid| -> Vec<BodyUid> {
                holders
                    .iter()
                    .filter(|(holder, _)| *holder == component)
                    .flat_map(|(_, feature)| self.linked_source_bodies(link, *feature))
                    .map(|(body, _, _)| body)
                    .collect()
            };
            for (component, _) in &holders {
                add(MassTarget::Component(*component));
                for body in bodies_of(*component) {
                    add(MassTarget::Body(body));
                }
            }
            if link.tree.is_some() {
                let mut todo: Vec<(ComponentUid, Vec<OccurrenceUid>, usize)> = self
                    .assembly
                    .paths_to(c.uid)
                    .into_iter()
                    .map(|at| (c.uid, at, 0))
                    .collect();
                while let Some((component, path, depth)) = todo.pop() {
                    if depth > 0 {
                        add(MassTarget::Occurrence(path.clone()));
                    }
                    for body in bodies_of(component) {
                        add(MassTarget::BodyAt(body, path.clone()));
                    }
                    if depth < MAX_DEPTH {
                        for child in self.assembly.children(component) {
                            let mut inner = path.clone();
                            inner.push(child.uid);
                            todo.push((child.component, inner, depth + 1));
                        }
                    }
                }
            }
            let bodies: Vec<BodyUid> = holders.iter().flat_map(|(c, _)| bodies_of(*c)).collect();
            for body in bodies {
                if found.iter().any(|known| known.bodies.contains(&body)) {
                    continue;
                }
                found.extend(self.inherited_part(body));
            }
        }
        found
    }

    /// The overrides a design that links this one keeps on its link: all
    /// that are in effect here, this design's own first. Where given
    /// centers lie is still to be added ([`Document::place_masses`]).
    pub(super) fn masses_for_links(&self) -> Vec<LinkedMass> {
        if !self.has_masses() {
            return Vec::new();
        }
        let mut all: BTreeMap<(MassTarget, Vec<BodyUid>), MassOverride> = self
            .mass_overrides
            .iter()
            .map(|(target, value)| ((target.clone(), Vec::new()), *value))
            .collect();
        for mass in self.inherited_masses() {
            all.entry((mass.target, mass.bodies)).or_insert(mass.value);
        }
        let top = single_component(self);
        all.into_iter()
            .map(|((target, bodies), value)| {
                let occurrences = match &target {
                    MassTarget::Component(component) => self
                        .assembly
                        .occurrences_of(*component)
                        .map(|o| o.uid)
                        .collect(),
                    _ => Vec::new(),
                };
                let whole = top.is_some_and(|top| match &target {
                    MassTarget::Component(component) => *component == top.component,
                    MassTarget::Occurrence(path) => *path == [top.occurrence],
                    _ => false,
                });
                LinkedMass {
                    target,
                    value,
                    occurrences,
                    whole: whole && bodies.is_empty(),
                    bodies,
                    places: Vec::new(),
                }
            })
            .collect()
    }

    /// The bodies that a feature before the marker puts into another
    /// component; with `turned`, those whose coordinates that changes.
    fn bodies_put_elsewhere(&self, turned: bool) -> BTreeSet<BodyUid> {
        self.features[..self.marker]
            .iter()
            .filter(|f| !f.suppressed)
            .filter_map(|f| match &f.def {
                FeatureDef::BodyTransfer(def) => Some(&def.bodies),
                FeatureDef::ComponentFromBodies(def) if !turned => Some(&def.bodies),
                _ => None,
            })
            .flatten()
            .copied()
            .collect()
    }

    /// Whether `component`, made by a link, holds `bodies` and nothing else,
    /// but for those of its that `moved` out of it.
    fn holds_only(
        &self,
        component: ComponentUid,
        bodies: &BTreeSet<BodyUid>,
        moved: &BTreeSet<BodyUid>,
    ) -> bool {
        let Some((of, link)) = self.mass_link_of(component) else {
            return false;
        };
        let feature = if component == of {
            Some(link.feature)
        } else {
            link.tree.as_ref().and_then(|tree| {
                let made = tree.components.iter().find(|m| m.component == component)?;
                Some(made.feature)
            })
        };
        let Some(feature) = feature else {
            return false;
        };
        let made: BTreeSet<BodyUid> = match self.entry(feature).map(|e| &e.def) {
            Some(FeatureDef::Base(def)) => def
                .bodies
                .iter()
                .zip(0u32..)
                .map(|(_, i)| def.body_uid(feature, i))
                .collect(),
            Some(FeatureDef::DerivedPart(_)) => link
                .given
                .iter()
                .zip(0u32..)
                .map(|(_, i)| BodyUid::new(feature, i))
                .collect(),
            _ => return false,
        };
        made.difference(moved).eq(bodies)
            && !self.transfers_into(component)
            && self.assembly.children(component).next().is_none()
    }

    /// The overrides this design has once its links are gone: its own, and
    /// those its links give the other targets. `place`: from the
    /// coordinates a body was made in to those of its component; None: not
    /// known here, and a given center on it is then not among them.
    ///
    /// The override of a component that came in flat stands for some bodies
    /// here ([`DocState::inherited_part`]), which no target of the design's
    /// own does: it is that of the component when this holds no others, else
    /// that of the body when it is one. That one goes before the body's own
    /// overrides while the link is there, so it takes their place.
    fn masses_without_links(
        &self,
        place: &dyn Fn(BodyUid) -> Option<Transform>,
    ) -> MassesWithoutLinks {
        let mut masses: BTreeMap<MassTarget, (Option<ComponentUid>, MassOverride)> = self
            .mass_overrides
            .iter()
            .map(|(target, value)| (target.clone(), (None, *value)))
            .collect();
        let mut left_out = Vec::new();
        let (whole, parts): (Vec<_>, Vec<_>) = self
            .inherited_masses()
            .into_iter()
            .partition(|mass| mass.bodies.is_empty());
        for mass in whole {
            let value = match &mass.target {
                MassTarget::Body(body) | MassTarget::BodyAt(body, _) if is_given(&mass.value) => {
                    match place(*body) {
                        Some(place) => mass.value.placed(&place),
                        None => continue,
                    }
                }
                _ => mass.value,
            };
            masses
                .entry(mass.target)
                .or_insert((Some(mass.from), value));
        }
        let moved = self.bodies_put_elsewhere(false);
        for part in parts {
            let MassTarget::Component(component) = part.target else {
                continue;
            };
            // (It does not count for a body that left the component.)
            let bodies: BTreeSet<BodyUid> = part
                .bodies
                .iter()
                .copied()
                .filter(|body| !moved.contains(body))
                .collect();
            let Some(first) = bodies.first().copied() else {
                continue;
            };
            let value = (Some(part.from), part.value);
            let free = !masses.contains_key(&part.target);
            if free && self.holds_only(component, &bodies, &moved) {
                masses.insert(part.target, value);
            } else if free && bodies.len() == 1 {
                let before = masses.len();
                masses.retain(|target, _| {
                    !matches!(target, MassTarget::Body(b) | MassTarget::BodyAt(b, _) if *b == first)
                });
                left_out.extend((masses.len()..before).map(|_| component));
                masses.insert(MassTarget::Body(first), value);
            } else {
                left_out.push(component);
            }
        }
        MassesWithoutLinks { masses, left_out }
    }

    /// The overrides that the links of the components `of` names give are
    /// this design's own: what they were on goes on without the link.
    pub(super) fn own_link_masses(
        &mut self,
        of: impl Fn(ComponentUid) -> bool,
        place: &dyn Fn(BodyUid) -> Option<Transform>,
    ) {
        if !self.links_give_masses() {
            return;
        }
        for (target, (from, value)) in self.masses_without_links(place).masses {
            if from.is_some_and(&of) {
                self.mass_overrides.insert(target, value);
            }
        }
    }

    /// What the links give components of theirs, for
    /// [`DocState::keep_masses_given`] once a link has gone.
    pub(super) fn masses_given(&self) -> Vec<(ComponentUid, MassTarget, MassOverride)> {
        if !self.links_give_masses() {
            return Vec::new();
        }
        let turned = self.bodies_put_elsewhere(true);
        let place = |body: BodyUid| (!turned.contains(&body)).then_some(Transform::IDENTITY);
        self.masses_without_links(&place)
            .masses
            .into_iter()
            .filter_map(|(target, (from, value))| Some((from?, target, value)))
            .collect()
    }

    /// After components went: what a link that went with them gave one that
    /// is still placed (Paste New of a linked design shares the components
    /// placed in it) is this design's own from now on.
    pub(super) fn keep_masses_given(
        &mut self,
        given: Vec<(ComponentUid, MassTarget, MassOverride)>,
    ) {
        for (from, target, value) in given {
            if !self.assembly.exists(from)
                && self.mass_target_exists(&target)
                && self.inherited_mass(&target).is_none()
            {
                self.mass_overrides.entry(target).or_insert(value);
            }
        }
    }
}

/// The overrides of a design without its links
/// ([`DocState::masses_without_links`]).
struct MassesWithoutLinks {
    /// Each with the linked component whose design gives it; None: the
    /// design's own.
    masses: BTreeMap<MassTarget, (Option<ComponentUid>, MassOverride)>,
    /// The components with an override that no target can have, once for
    /// each.
    left_out: Vec<ComponentUid>,
}

/// A design to copy components from into ones without their links: what the
/// links give is the design's own override, as far as a target can have it.
pub(super) struct Unlinked<'a> {
    pub state: Cow<'a, DocState>,
    left_out: Vec<ComponentUid>,
}

impl<'a> Unlinked<'a> {
    fn of(state: &'a DocState, place: &dyn Fn(BodyUid) -> Option<Transform>) -> Self {
        let mut state = Cow::Borrowed(state);
        let mut left_out = Vec::new();
        if state.links_give_masses() {
            let without = state.masses_without_links(place);
            left_out = without.left_out;
            let own = state.to_mut();
            own.mass_overrides = without
                .masses
                .into_iter()
                .map(|(target, (_, value))| (target, value))
                .collect();
            for component in &mut own.assembly.components {
                if let Some(link) = component.link.as_mut() {
                    link.masses.clear();
                }
            }
        }
        Self { state, left_out }
    }

    /// The same apart from the document it was made of.
    pub(super) fn owned(self) -> Unlinked<'static> {
        Unlinked {
            state: Cow::Owned(self.state.into_owned()),
            left_out: self.left_out,
        }
    }

    /// The overrides that a copy of the components `copied` names leaves
    /// out.
    pub(super) fn left_out(&self, copied: impl Fn(ComponentUid) -> bool) -> LeftOut {
        LeftOut {
            linked_masses: self.left_out.iter().filter(|c| copied(**c)).count(),
            ..LeftOut::default()
        }
    }

    /// Those that the copy `copy` of the component `from` with all placed in
    /// it leaves out, as far as `assembly` still has it.
    pub(super) fn left_out_of(
        &self,
        from: ComponentUid,
        copy: &ComponentCopy,
        assembly: &Assembly,
    ) -> LeftOut {
        self.left_out(|component| {
            component == from
                || self.state.assembly.occurrences_of(component).any(|o| {
                    copy.occurrences
                        .get(&o.uid)
                        .is_some_and(|copied| assembly.occurrence(*copied).is_some())
                })
        })
    }
}

impl<K: Kernel> Document<K> {
    /// This design to copy components from into ones without their links.
    pub(super) fn unlinked(&self) -> Unlinked<'_> {
        Unlinked::of(&self.state, &|body| Some(self.overlap_base(body)))
    }

    /// The design `source`, read from `file`, to copy components from into
    /// ones without their links. It is evaluated only when a linked body
    /// with a given center or moments was moved to another component there.
    pub(super) fn unlinked_source<'a>(
        &self,
        source: &'a DocState,
        file: &str,
    ) -> Result<Unlinked<'a>, ModelError> {
        let turned = source.links_give_masses() && {
            let turned = source.bodies_put_elsewhere(true);
            !turned.is_empty()
                && source.inherited_masses().iter().any(|mass| {
                    is_given(&mass.value)
                        && matches!(&mass.target, MassTarget::Body(b) | MassTarget::BodyAt(b, _)
                                    if turned.contains(b))
                })
        };
        let result = if turned {
            Some(self.recompute_linked(source, file)?)
        } else {
            None
        };
        Ok(Unlinked::of(source, &|body| {
            Some(
                result
                    .as_ref()
                    .map_or(Transform::IDENTITY, |result| base_of(source, result, body)),
            )
        }))
    }

    /// The overrides `masses` of the design `source`, read from `file`, with
    /// where the evaluated design places the coordinates of given centers
    /// and moments: a link without its components (`flat`) needs that. The
    /// design is evaluated only when one has any.
    pub(super) fn place_masses(
        &self,
        source: &DocState,
        file: &str,
        flat: bool,
        masses: &mut [LinkedMass],
    ) -> Result<(), ModelError> {
        // A linked body that the design moved to another component: what its
        // link gives is in the coordinates it came in.
        let transferred = |mass: &LinkedMass| match &mass.target {
            MassTarget::Body(body) | MassTarget::BodyAt(body, _) => !source
                .mass_overrides
                .contains_key(&mass.target)
                && source.features.iter().any(
                    |f| matches!(&f.def, FeatureDef::BodyTransfer(d) if d.bodies.contains(body)),
                ),
            _ => false,
        };
        let placed_inside = !source.assembly.occurrences.is_empty();
        let wanted = |mass: &LinkedMass| {
            is_given(&mass.value) && ((flat && placed_inside) || transferred(mass))
        };
        if !masses.iter().any(wanted) {
            return Ok(());
        }
        let result = self.recompute_linked(source, file)?;
        let assembly = source.placed_assembly(&result.placements);
        let place = |path: &[OccurrenceUid]| {
            path.iter().fold(Transform::IDENTITY, |t, o| {
                t.after(
                    &result
                        .placements
                        .get(o)
                        .copied()
                        .unwrap_or(Transform::IDENTITY),
                )
            })
        };
        for mass in masses.iter_mut().filter(|mass| is_given(&mass.value)) {
            if transferred(&*mass)
                && let MassTarget::Body(body) | MassTarget::BodyAt(body, _) = &mass.target
            {
                mass.value = mass.value.placed(&base_of(source, &result, *body));
            }
            if !flat {
                continue;
            }
            let paths = match &mass.target {
                MassTarget::BodyAt(_, path) | MassTarget::Occurrence(path) => vec![path.clone()],
                MassTarget::Component(component) => assembly.paths_to(*component),
                MassTarget::Body(body) => result
                    .owners
                    .get(body)
                    .map(|owner| assembly.paths_to(*owner))
                    .unwrap_or_default(),
            };
            mass.places = paths
                .into_iter()
                .filter(|path| !path.is_empty())
                .map(|path| {
                    let transform = place(&path);
                    (path, transform)
                })
                .collect();
        }
        Ok(())
    }

    /// [`DocState::masses_for_links`] of the design `source`, read from
    /// `file`, placed for a link that is `flat`.
    pub(super) fn masses_to_link(
        &self,
        source: &DocState,
        file: &str,
        flat: bool,
    ) -> Result<Vec<LinkedMass>, ModelError> {
        let mut masses = source.masses_for_links();
        self.place_masses(source, file, flat, &mut masses)?;
        Ok(masses)
    }

    /// The overrides that the link `link` of `component` takes from its
    /// design `source`, read again. A part linked with options has given
    /// centers where the design places them in the part's row and values.
    pub(super) fn masses_taken(
        &self,
        source: &DocState,
        component: ComponentUid,
        link: &ExternalLink,
    ) -> Result<Vec<LinkedMass>, ModelError> {
        let flat = link.tree.is_none();
        let part = self.state.options_part(component).filter(|_| {
            flat && source
                .masses_for_links()
                .iter()
                .any(|mass| is_given(&mass.value))
        });
        // One whose values the design refuses does not build.
        let configured = part.and_then(|part| {
            let design = file_source(&link.path, source, "design").ok()?;
            configured_part(&self.state, part, &design, None).ok()
        });
        self.masses_to_link(configured.as_ref().unwrap_or(source), &link.path, flat)
    }

    /// The override a linked design gives a target, whatever this design
    /// has for it, with the linked component: what Restore Automatic brings
    /// back.
    pub fn inherited_mass_override(
        &self,
        target: &MassTarget,
    ) -> Option<(ComponentUid, MassOverride)> {
        let (from, value) = self.state.inherited_mass(target)?;
        let value = match target {
            // One moved to another component here since it came in.
            MassTarget::Body(body) | MassTarget::BodyAt(body, _) if is_given(&value) => {
                value.placed(&self.overlap_base(*body))
            }
            _ => value,
        };
        Some((from, value))
    }

    /// The override of a target in effect: this design's own, else the one
    /// its linked design gives it.
    pub fn mass_in_effect(&self, target: &MassTarget) -> Option<MassOverride> {
        self.mass_override(target)
            .copied()
            .or_else(|| Some(self.inherited_mass_override(target)?.1))
    }

    /// Every override the linked designs give where this design has none of
    /// its own: the linked component, the target, the bodies of it that it
    /// stands for (empty: all it holds) and the value.
    pub fn inherited_mass_overrides(
        &self,
    ) -> Vec<(ComponentUid, MassTarget, Vec<BodyUid>, MassOverride)> {
        self.state
            .inherited_masses()
            .into_iter()
            .filter(|mass| !mass.bodies.is_empty() || self.mass_override(&mass.target).is_none())
            .map(|mass| (mass.from, mass.target, mass.bodies, mass.value))
            .collect()
    }

    /// The override that a component of a linked design, come in without its
    /// components, has for the bodies that came through it, `body` among
    /// them: its mass (kg) and those bodies. It counts once for each
    /// placement of the component that holds them.
    pub(crate) fn linked_part_mass(&self, body: BodyUid) -> Option<(f64, Vec<BodyUid>)> {
        let part = self.state.inherited_part(body)?;
        Some((part.value.mass, part.bodies))
    }
}
