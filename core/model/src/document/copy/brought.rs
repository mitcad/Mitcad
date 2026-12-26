// SPDX-License-Identifier: MIT
//! Which placement the names of faces came through (mitcad#6502). A
//! Combine, a Derive and a few other features bring faces named after
//! another component's features into a component. When Make Unique gives
//! one placement of that component a copy, the names that came through it
//! are the copy's from then on, and those that came through the
//! component's other placements stay the original's.
//!
//! [`Brought`] goes through the features in timeline order and notes, for
//! what each of them makes, the copied components whose names it carries
//! and through which placements they came ([`Ways`]):
//!
//! - by body: a Combine's target takes the names of its tools, a Pocket
//!   Insert's target those of the seated part, each body of a Derive those
//!   of the one it copies;
//! - by the feature whose names hold such names: a Derive's
//!   `F9:inst1(F5:top)`, a split's `F9:split(F5:top)`, a pattern's copies;
//!   a Reference Faces' by its sources, which its instances tell apart;
//! - by component, for a name that neither of those places.
//!
//! A [`Scope`] answers which feature a name means where it stands: the
//! innermost feature whose name holds it decides, then the body it is
//! beside, then what the feature refers to as a whole, then the component.
//! Where the same part came through both placements and nothing tells the
//! two apart (one body joined with the part from both), the name stays the
//! original's.

use std::collections::{BTreeMap, HashMap};

use super::DocState;
use super::unique::{Reach, may_link};
use crate::assembly::Assembly;
use crate::features::feature_links::{FeatureLink, LinkKey};
use crate::features::{FeatureDef, FeatureEntry};
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::joints::path_component;
use crate::links::OccurrenceLink;
use crate::topo::FaceName;

/// How the names of one component came: through an occurrence that places
/// its copy now, through one that places the original, or both. Neither:
/// they did not leave the component made unique.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Way {
    copy: bool,
    original: bool,
}

/// The copied components whose names something carries.
#[derive(Debug, Default, Clone)]
pub(super) struct Ways(BTreeMap<ComponentUid, Way>);

impl Ways {
    /// Names of `component` that are the original's.
    pub(super) fn original(component: ComponentUid) -> Self {
        let way = Way {
            copy: false,
            original: true,
        };
        Self(BTreeMap::from([(component, way)]))
    }

    fn add(&mut self, other: &Self) {
        for (component, way) in &other.0 {
            let own = self.0.entry(*component).or_default();
            own.copy |= way.copy;
            own.original |= way.original;
        }
    }

    /// Seen through an occurrence that places a copy now (`copy`) or an
    /// original. What came from elsewhere before stays as it came.
    fn seen(mut self, copy: bool) -> Self {
        for way in self.0.values_mut() {
            if *way == Way::default() {
                *way = Way {
                    copy,
                    original: !copy,
                };
            }
        }
        self
    }

    /// Whether the names of `component` came through a copy; None when
    /// they came through both or it is not known.
    fn came(&self, component: ComponentUid) -> Option<bool> {
        let way = self.0.get(&component)?;
        (way.copy != way.original).then_some(way.copy)
    }

    /// Whether some of the names came through a copy.
    pub(super) fn has_copy(&self) -> bool {
        self.0.values().any(|way| way.copy)
    }
}

/// The names of copied components that the features so far brought into
/// others (the module documentation).
#[doc(hidden)]
pub struct Brought<'a> {
    /// The design before Make Unique.
    source: &'a Assembly,
    reach: &'a Reach,
    /// The copied features, each with its component and its copy.
    copies: HashMap<FeatureUid, (ComponentUid, FeatureUid)>,
    bodies: BTreeMap<BodyUid, Ways>,
    makers: BTreeMap<FeatureUid, Ways>,
    /// Of a Reference Faces, by the role of its instances' names.
    instances: BTreeMap<FeatureUid, BTreeMap<String, Ways>>,
    components: BTreeMap<ComponentUid, Ways>,
}

impl<'a> Brought<'a> {
    pub(super) fn new(
        source: &'a DocState,
        reach: &'a Reach,
        copied: &HashMap<FeatureUid, FeatureUid>,
    ) -> Self {
        let copies = copied
            .iter()
            .filter_map(|(of, to)| {
                let component = source.entry(*of)?.component;
                Some((*of, (component, *to)))
            })
            .collect();
        Self {
            source: &source.assembly,
            reach,
            copies,
            bodies: BTreeMap::new(),
            makers: BTreeMap::new(),
            instances: BTreeMap::new(),
            components: BTreeMap::new(),
        }
    }

    fn is_empty(&self) -> bool {
        self.bodies.is_empty() && self.makers.is_empty()
    }

    fn inside(&self, component: ComponentUid) -> bool {
        self.reach.inside.contains(&component)
    }

    /// The names that what the feature `uid` made may carry.
    fn of_feature(&self, uid: FeatureUid) -> Ways {
        let mut ways = self.makers.get(&uid).cloned().unwrap_or_default();
        let bodies = BodyUid::new(uid, 0)..=BodyUid::new(uid, u32::MAX);
        for (_, body) in self.bodies.range(bodies) {
            ways.add(body);
        }
        self.with_own(ways, uid)
    }

    /// The names a body carries.
    fn of_body(&self, body: BodyUid) -> Ways {
        let ways = self
            .bodies
            .get(&body)
            .or_else(|| self.makers.get(&body.feature));
        self.with_own(ways.cloned().unwrap_or_default(), body.feature)
    }

    /// With the names of the feature's own component, when it is copied.
    fn with_own(&self, mut ways: Ways, uid: FeatureUid) -> Ways {
        if let Some((component, _)) = self.copies.get(&uid) {
            ways.0.entry(*component).or_default();
        }
        ways
    }

    /// `ways` as the feature sees them through `link`, or in its own
    /// component without one.
    fn placed(&self, entry: &FeatureEntry, ways: Ways, link: Option<&OccurrenceLink>) -> Ways {
        match link {
            Some(link) if self.reach.leads_into(&link.source) => ways.seen(true),
            Some(_) if !self.inside(entry.component) => ways.seen(false),
            _ => ways,
        }
    }

    fn linked(&self, entry: &FeatureEntry, link: &FeatureLink<'_>) -> Ways {
        let ways = match &link.key {
            LinkKey::Body(body) => self.of_body(*body),
            key => {
                let mut ways = Ways::default();
                for uid in key.features() {
                    ways.add(&self.of_feature(uid));
                }
                ways
            }
        };
        self.placed(entry, ways, Some(link.link))
    }

    /// The names of what the feature refers to, whatever links it has.
    pub(super) fn named(&self, entry: &FeatureEntry) -> Ways {
        let mut ways = Ways::default();
        if !self.is_empty() {
            for uid in entry.def.info().references().features {
                ways.add(&self.of_feature(uid));
            }
        }
        ways
    }

    /// Whether bodies that carry the copy's names came into the component.
    pub(super) fn came_into(&self, component: ComponentUid) -> bool {
        self.components.get(&component).is_some_and(Ways::has_copy)
    }

    /// Notes what the feature, as it was before Make Unique, brings where;
    /// `named` is what it refers to ([`Brought::named`]).
    pub(super) fn take(&mut self, entry: &FeatureEntry, named: &Ways) {
        let inside = self.inside(entry.component);
        let links = if may_link(&entry.def) {
            entry.def.links()
        } else {
            Vec::new()
        };
        let mut all = named.clone();
        for link in links.iter().filter(|link| link.is_read()) {
            all.add(&self.linked(entry, link));
        }
        let mut bodies: Vec<(BodyUid, Ways)> = Vec::new();
        let mut instances: BTreeMap<String, Ways> = BTreeMap::new();
        let into_component = match &entry.def {
            FeatureDef::Combine(d) => {
                let mut tools = Ways::default();
                for tool in &d.tools {
                    let link = tool.link.as_ref().or_else(|| d.tool_links.get(&tool.body));
                    tools.add(&self.placed(entry, self.of_body(tool.body), link));
                }
                // Its target, or the Target Bodies of a cut across an
                // assembly.
                let picked = d.cut_scope.iter().flat_map(|scope| scope.picked_bodies());
                for target in d.target.into_iter().chain(picked.map(|b| b.body)) {
                    if inside || !self.copies.contains_key(&target.feature) {
                        let mut ways = self.of_body(target);
                        ways.add(&tools);
                        bodies.push((target, ways));
                    }
                }
                all.add(&tools);
                true
            }
            FeatureDef::Derive(d) => {
                for (number, body) in (0..).zip(&d.bodies) {
                    let ways = self.of_body(*body);
                    let ways = match d.from_component {
                        // A mirrored component's (mitcad#5521): the copy's
                        // when its mirror repeats a part of the copy now.
                        Some(_) if self.reach.mirrored.contains(&entry.component) => {
                            ways.seen(true)
                        }
                        Some(_) if !inside => ways.seen(false),
                        Some(_) => ways,
                        None => self.placed(entry, ways, d.links.get(body)),
                    };
                    all.add(&ways);
                    bodies.push((BodyUid::new(entry.uid, number), ways));
                }
                true
            }
            FeatureDef::ReferenceFaces(d) => {
                for (number, source) in (1..).zip(&d.sources) {
                    let ways = self.of_body(source.body);
                    let ways = self.placed(entry, ways, source.link.as_ref());
                    all.add(&ways);
                    instances.insert(format!("inst{number}"), ways);
                }
                true
            }
            FeatureDef::BodyTransfer(d) => {
                for body in &d.bodies {
                    let ways = self.placed(entry, self.of_body(*body), Some(&d.link));
                    all.add(&ways);
                    bodies.push((*body, ways));
                }
                true
            }
            // The pocket's faces are named after the seated part's.
            FeatureDef::PocketInsert(d) => {
                let mut part = Ways::default();
                if let Ok(component) =
                    path_component(self.source, ComponentUid::ROOT, &d.part_occurrence.0)
                {
                    for (uid, (of, _)) in &self.copies {
                        if *of == component {
                            part.add(&self.of_feature(*uid));
                        }
                    }
                }
                if self.reach.leads_into(&d.part_occurrence) {
                    part = part.seen(true);
                } else if !inside {
                    part = part.seen(false);
                }
                if inside || !self.copies.contains_key(&d.target.body.feature) {
                    let mut ways = self.of_body(d.target.body);
                    ways.add(&part);
                    bodies.push((d.target.body, ways));
                }
                all.add(&part);
                true
            }
            _ => false,
        };
        // Within the component made unique, only the names of the other
        // components in it matter.
        let brings = all.0.iter().any(|(component, way)| {
            *way != Way::default() || (inside && *component != entry.component)
        });
        if !brings {
            return;
        }
        self.bodies.extend(bodies);
        if !instances.is_empty() {
            self.instances.insert(entry.uid, instances);
        }
        if into_component {
            self.components
                .entry(entry.component)
                .or_default()
                .add(&all);
        }
        self.makers.insert(entry.uid, all);
    }

    /// The names in a feature with links into the occurrence: the copy's,
    /// but for those `kept` says are the original's.
    pub(super) fn reaching<'b>(&'b self, kept: Option<&'b Ways>) -> Scope<'b> {
        self.scope(kept, Last::Copy)
    }

    /// The names in a feature of `component` that refers to `named`.
    pub(super) fn within<'b>(&'b self, component: ComponentUid, named: &'b Ways) -> Scope<'b> {
        self.scope(Some(named), self.component(component))
    }

    /// Only the names beside a body that carries others', and those inside
    /// the names of a feature that brought them. `moved`: also the bodies
    /// a Body Transfer moved out of the occurrence.
    pub(super) fn beside_bodies(&self, moved: bool) -> Scope<'_> {
        self.scope(None, if moved { Last::Kept } else { Last::Stays })
    }

    /// The names of a body of `component`, None when none came through the
    /// occurrence made unique.
    pub(super) fn on_body(&self, body: BodyUid, component: ComponentUid) -> Option<Scope<'_>> {
        let ways = self
            .bodies
            .get(&body)
            .or_else(|| self.makers.get(&body.feature));
        (ways.is_some_and(Ways::has_copy) || self.came_into(component))
            .then(|| self.scope(ways, self.component(component)))
    }

    fn component(&self, component: ComponentUid) -> Last<'_> {
        Last::Component {
            ways: self.components.get(&component),
            inside: self.inside(component),
        }
    }

    fn scope<'b>(&'b self, ways: Option<&'b Ways>, last: Last<'b>) -> Scope<'b> {
        Scope {
            brought: self,
            ways,
            outer: None,
            last,
        }
    }
}

/// What a name means when nothing nearer tells.
#[derive(Clone, Copy)]
enum Last<'a> {
    /// The copy's feature.
    Copy,
    /// The original's.
    Kept,
    /// The original's, and so do the names beside its own bodies.
    Stays,
    /// As they came into the component. A name that came no known way is
    /// the copy's when bodies came from it, as long as the component is
    /// not one that was copied.
    Component {
        ways: Option<&'a Ways>,
        inside: bool,
    },
}

/// Where a name stands in a feature's definition (the module
/// documentation).
#[derive(Clone, Copy)]
#[doc(hidden)]
pub struct Scope<'a> {
    brought: &'a Brought<'a>,
    ways: Option<&'a Ways>,
    outer: Option<&'a Scope<'a>>,
    last: Last<'a>,
}

impl Scope<'_> {
    /// The copied feature that a name's `uid` means here; None: `uid`
    /// itself.
    pub(super) fn renamed(&self, uid: FeatureUid) -> Option<FeatureUid> {
        let (component, copy) = *self.brought.copies.get(&uid)?;
        let mut both = false;
        let mut scope = Some(self);
        while let Some(here) = scope {
            if let Some(ways) = here.ways {
                if let Some(copied) = ways.came(component) {
                    return copied.then_some(copy);
                }
                both |= ways.0.get(&component).is_some_and(|way| way.copy);
            }
            scope = here.outer;
        }
        let copied = match self.last {
            Last::Copy => !both,
            Last::Kept | Last::Stays => false,
            Last::Component { ways, inside } => ways.is_some_and(|ways| {
                match ways.0.get(&component).filter(|way| **way != Way::default()) {
                    Some(way) => way.copy && !way.original,
                    None => !inside && ways.has_copy(),
                }
            }),
        };
        copied.then_some(copy)
    }

    /// Beside `body` in the definition; None when the body carries no
    /// other names than its own.
    pub(super) fn beside(&self, body: BodyUid) -> Option<Scope<'_>> {
        if matches!(self.last, Last::Stays) && self.brought.copies.contains_key(&body.feature) {
            return None;
        }
        let ways = self
            .brought
            .bodies
            .get(&body)
            .or_else(|| self.brought.makers.get(&body.feature))?;
        Some(self.inner(ways))
    }

    /// Inside the name of `face`.
    pub(super) fn within(&self, face: &FaceName) -> Scope<'_> {
        let ways = self
            .brought
            .instances
            .get(&face.feature)
            .and_then(|instances| instances.get(&face.role))
            .or_else(|| self.brought.makers.get(&face.feature));
        match ways {
            Some(ways) => self.inner(ways),
            None => *self,
        }
    }

    fn inner<'b>(&'b self, ways: &'b Ways) -> Scope<'b> {
        Scope {
            brought: self.brought,
            ways: Some(ways),
            outer: Some(self),
            last: self.last,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::OccurrenceUid;
    use std::collections::BTreeSet;

    const RAIL: ComponentUid = ComponentUid(3);
    const POST: ComponentUid = ComponentUid(2);

    fn way(copy: bool, original: bool) -> Way {
        Way { copy, original }
    }

    /// What was brought by hand: the rail's F5 (copied as F15) and the
    /// post's F4 (copied as F14).
    fn brought<'a>(assembly: &'a Assembly, reach: &'a Reach) -> Brought<'a> {
        Brought {
            source: assembly,
            reach,
            copies: HashMap::from([
                (FeatureUid(5), (RAIL, FeatureUid(15))),
                (FeatureUid(4), (POST, FeatureUid(14))),
            ]),
            bodies: BTreeMap::new(),
            makers: BTreeMap::new(),
            instances: BTreeMap::new(),
            components: BTreeMap::new(),
        }
    }

    #[test]
    fn what_came_before_stays_as_it_came() {
        let mut ways = Ways(BTreeMap::from([(RAIL, way(false, false))])).seen(true);
        assert_eq!(ways.came(RAIL), Some(true));
        assert_eq!(ways.clone().seen(false).came(RAIL), Some(true));
        ways.add(&Ways::original(RAIL));
        // Through both: nobody knows.
        assert_eq!(ways.came(RAIL), None);
        assert!(ways.has_copy());
        assert_eq!(ways.came(POST), None);
    }

    #[test]
    fn the_nearest_place_that_knows_decides() {
        let assembly = Assembly::default();
        let reach = Reach {
            occurrence: OccurrenceUid(1),
            inside: BTreeSet::new(),
            through: BTreeSet::new(),
            mirrored: BTreeSet::new(),
            features: BTreeSet::new(),
            places: Vec::new(),
        };
        let mut brought = brought(&assembly, &reach);
        // One derive took the rail from the copy, another from the
        // original; body F9.b0 holds both, F8.b0 the original's.
        let copy = Ways(BTreeMap::from([(RAIL, way(true, false))]));
        let both = Ways(BTreeMap::from([(RAIL, way(true, true))]));
        brought.makers.insert(FeatureUid(6), copy.clone());
        brought.makers.insert(FeatureUid(7), Ways::original(RAIL));
        brought
            .bodies
            .insert(BodyUid::new(FeatureUid(9), 0), both.clone());
        brought
            .bodies
            .insert(BodyUid::new(FeatureUid(8), 0), Ways::original(RAIL));
        brought.components.insert(ComponentUid::ROOT, both);

        let scope = brought.within(ComponentUid::ROOT, &copy);
        let rail = FeatureUid(5);
        assert_eq!(scope.renamed(rail), Some(FeatureUid(15)));
        let beside = scope.beside(BodyUid::new(FeatureUid(8), 0)).unwrap();
        assert_eq!(beside.renamed(rail), None);
        // Beside a body with both, what the feature refers to decides.
        let beside = scope.beside(BodyUid::new(FeatureUid(9), 0)).unwrap();
        assert_eq!(beside.renamed(rail), Some(FeatureUid(15)));
        let within = |uid: u64| {
            let face = FaceName::new(FeatureUid(uid), "inst1", None);
            beside.within(&face).renamed(rail)
        };
        assert_eq!(within(7), None);
        assert_eq!(within(6), Some(FeatureUid(15)));
        assert!(scope.beside(BodyUid::new(FeatureUid(20), 0)).is_none());

        // The root alone took the rail both ways: its names stay. The
        // post's came no known way, but bodies came from the copy.
        let none = Ways::default();
        let scope = brought.within(ComponentUid::ROOT, &none);
        assert_eq!(scope.renamed(rail), None);
        assert_eq!(scope.renamed(FeatureUid(4)), Some(FeatureUid(14)));
        assert_eq!(scope.renamed(FeatureUid(20)), None);
        // Another component took nothing.
        let scope = brought.within(ComponentUid(8), &none);
        assert_eq!(scope.renamed(rail), None);
        assert_eq!(scope.renamed(FeatureUid(4)), None);
    }
}
