// SPDX-License-Identifier: MIT
//! Other features' picks and drawings' references on the components inside
//! a replaced component (mitcad#4178): a sketch on a footprint's face, a
//! drawing's dimension on a footprint's body.
//!
//! Each reference is read through its path inside the replaced occurrence
//! (`O7`, `O7/O9`). The path goes to the replacement's path of the paired
//! occurrences ([`InnerMap`]: of the same reference, else at the same
//! place); its body to the paired component's body by the feature map, its
//! face, edge or vertex to that component's of the same name, else at the
//! same place, as the origins on them are (mitcad#4154). What has no
//! counterpart is told apart, for the caller to mark or list.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::frames::feature_map;
use super::inner::{InnerMap, going};
use super::{Element, InnerEdit, ReplaceMatch, Wanted, map_body};
use crate::document::Document;
use crate::features::GeomRef;
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;

/// Where a path inside the replaced component goes in the replacement.
#[derive(Debug, Clone)]
pub(super) struct Land {
    /// The replacement's path.
    pub tail: Vec<OccurrenceUid>,
    /// By place when any of its occurrences was paired by place.
    pub how: ReplaceMatch,
    /// The component the old path ends at.
    pub from: ComponentUid,
    /// The component the new path ends at.
    pub to: ComponentUid,
}

/// The references between one old component inside the replaced one and
/// the replacement's paired with it.
struct Group {
    features: BTreeMap<FeatureUid, FeatureUid>,
    /// The paired component's bodies, sorted.
    bodies: Vec<BodyUid>,
    /// The old one's, sorted.
    olds: Vec<BodyUid>,
    wanted: Vec<Wanted>,
    index: HashMap<(BodyUid, String), usize>,
    matches: Vec<Option<(BodyUid, Element, ReplaceMatch)>>,
}

impl Group {
    fn new<K: Kernel>(doc: &Document<K>, from: ComponentUid, to: ComponentUid) -> Self {
        let mut bodies = doc.component_bodies(to);
        bodies.sort();
        let mut olds = doc.component_bodies(from);
        olds.sort();
        Self {
            features: feature_map(&doc.state, from, to),
            bodies,
            olds,
            wanted: Vec::new(),
            index: HashMap::new(),
            matches: Vec::new(),
        }
    }

    /// The old body a face, edge or vertex picked without its body is on,
    /// else one its feature made.
    fn body_of<K: Kernel>(&self, doc: &Document<K>, element: &Element) -> Option<BodyUid> {
        self.olds
            .iter()
            .copied()
            .find(|b| {
                doc.body_shape(*b)
                    .and_then(|shape| element.place(doc.kernel(), shape))
                    .is_some()
            })
            .or_else(|| {
                let made = element.features();
                self.olds
                    .iter()
                    .copied()
                    .find(|b| made.contains(&b.feature))
            })
    }
}

/// The references read through paths inside the replaced component, with
/// where they go.
pub(super) struct InnerRefs {
    map: InnerMap,
    new: ComponentUid,
    /// The components that go with the replaced one.
    going: BTreeSet<ComponentUid>,
    lands: HashMap<Vec<OccurrenceUid>, Option<Land>>,
    groups: BTreeMap<(ComponentUid, ComponentUid), Group>,
}

impl InnerRefs {
    pub(super) fn new<K: Kernel>(doc: &Document<K>, old: ComponentUid, new: ComponentUid) -> Self {
        let a = &doc.state.assembly;
        Self {
            map: InnerMap::new(a, old, new),
            new,
            going: going(a, old),
            lands: HashMap::new(),
            groups: BTreeMap::new(),
        }
    }

    /// Where `tail`, a path inside the replaced component, goes; None
    /// without a counterpart.
    pub(super) fn land<K: Kernel>(
        &mut self,
        doc: &Document<K>,
        tail: &[OccurrenceUid],
    ) -> Option<Land> {
        if let Some(known) = self.lands.get(tail) {
            return known.clone();
        }
        let a = &doc.state.assembly;
        let landed = self.map.path(a, self.new, tail).and_then(|(path, how)| {
            let from = a.occurrence(*tail.last()?)?.component;
            let to = a.occurrence(*path.last()?)?.component;
            Some(Land {
                tail: path,
                how,
                from,
                to,
            })
        });
        if let Some(land) = &landed {
            self.groups
                .entry((land.from, land.to))
                .or_insert_with(|| Group::new(doc, land.from, land.to));
        }
        self.lands.insert(tail.to_vec(), landed.clone());
        landed
    }

    /// Adds a face, edge or vertex read through `tail` (on `body`, None:
    /// found among its component's bodies) to those to match.
    pub(super) fn want<K: Kernel>(
        &mut self,
        doc: &Document<K>,
        tail: &[OccurrenceUid],
        body: Option<BodyUid>,
        element: &Element,
    ) {
        let Some(land) = self.land(doc, tail) else {
            return;
        };
        if land.from == land.to {
            return;
        }
        let Some(group) = self.groups.get_mut(&(land.from, land.to)) else {
            return;
        };
        let Some(body) = body.or_else(|| group.body_of(doc, element)) else {
            return;
        };
        let key = (body, element.text());
        if group.index.contains_key(&key) {
            return;
        }
        let place = doc
            .body_shape(body)
            .and_then(|shape| element.place(doc.kernel(), shape));
        let by_name = map_body(body, &group.features)
            .filter(|b| group.bodies.contains(b))
            .zip(element.mapped(&group.features));
        group.index.insert(key, group.wanted.len());
        group.wanted.push(Wanted {
            element: element.clone(),
            place,
            by_name,
            own: None,
        });
    }

    /// Matches what was added, each group on its paired component's
    /// bodies.
    pub(super) fn solve<K: Kernel>(&mut self, doc: &Document<K>) {
        for group in self.groups.values_mut() {
            group.matches = doc.match_elements(&group.wanted, &group.bodies);
        }
    }

    fn landed(&self, tail: &[OccurrenceUid]) -> Option<(&Land, &Group)> {
        let land = self.lands.get(tail)?.as_ref()?;
        let group = self.groups.get(&(land.from, land.to))?;
        Some((land, group))
    }

    /// Where `tail` went, when it has a counterpart.
    pub(super) fn path(&self, tail: &[OccurrenceUid]) -> Option<&Land> {
        self.landed(tail).map(|(land, _)| land)
    }

    /// The paired component's first body, where what read through `tail`
    /// has no match is marked; None when `tail` has no counterpart or that
    /// component has no bodies.
    pub(super) fn marker_body(&self, tail: &[OccurrenceUid]) -> Option<BodyUid> {
        let (_, group) = self.landed(tail)?;
        group.bodies.first().copied()
    }

    /// The counterpart of a face, edge or vertex read through `tail` (on
    /// `body`, None: found among its component's bodies): its body, its
    /// element and how it was matched (by place when its path or itself
    /// was).
    pub(super) fn element<K: Kernel>(
        &self,
        doc: &Document<K>,
        tail: &[OccurrenceUid],
        body: Option<BodyUid>,
        element: &Element,
    ) -> Option<(BodyUid, Element, ReplaceMatch)> {
        let (land, group) = self.landed(tail)?;
        let body = body.or_else(|| group.body_of(doc, element))?;
        if land.from == land.to {
            // The same component inside both: it stays as it is.
            return Some((body, element.clone(), land.how));
        }
        let at = *group.index.get(&(body, element.text()))?;
        let (b, e, how) = group.matches.get(at)?.clone()?;
        Some((b, e, how.max(land.how)))
    }

    /// The counterpart of a body read through `tail`, by the feature map,
    /// and how its path was matched.
    pub(super) fn body(
        &self,
        tail: &[OccurrenceUid],
        body: BodyUid,
    ) -> Option<(BodyUid, ReplaceMatch)> {
        let (land, group) = self.landed(tail)?;
        if land.from == land.to {
            return Some((body, land.how));
        }
        map_body(body, &group.features)
            .filter(|b| group.bodies.contains(b))
            .map(|b| (b, land.how))
    }

    /// The counterpart of a sketch or construction geometry read through
    /// `tail`, by the feature map, and how its path was matched. A mount
    /// frame's is [`super::frames::FrameMap`]'s.
    pub(super) fn feature(
        &self,
        tail: &[OccurrenceUid],
        uid: FeatureUid,
    ) -> Option<(FeatureUid, ReplaceMatch)> {
        let (land, group) = self.landed(tail)?;
        if land.from == land.to {
            return Some((uid, land.how));
        }
        let to = group.features.get(&uid).copied()?;
        Some((to, land.how))
    }

    /// A derived part's own mount frame read through `tail` on the derived
    /// part that stands for it, when that has the frame, and how its path
    /// was matched (mitcad#6937). None: it goes by
    /// [`Document::frame_landing`].
    pub(super) fn frame<K: Kernel>(
        &self,
        doc: &Document<K>,
        tail: &[OccurrenceUid],
        geometry: &GeomRef,
    ) -> Option<InnerEdit> {
        let (land, group) = self.landed(tail)?;
        let to = if land.from == land.to {
            geometry.clone()
        } else {
            doc.pointed(geometry, &group.features)?
        };
        Some((land.tail.clone(), to, land.how))
    }

    /// The features of the components that go with the replaced one, each
    /// with its counterpart, where a reference was read into them.
    pub(super) fn feature_pairs(&self) -> impl Iterator<Item = (FeatureUid, FeatureUid)> + '_ {
        self.groups
            .iter()
            .filter(|((from, to), _)| from != to && self.going.contains(from))
            .flat_map(|(_, group)| group.features.iter().map(|(from, to)| (*from, *to)))
    }

    /// Whether the texts of what is read through `tail` (its bodies, faces,
    /// edges and vertices) may be renamed everywhere: its component goes
    /// with the replaced one and is not the counterpart itself.
    pub(super) fn renames(&self, tail: &[OccurrenceUid]) -> bool {
        self.path(tail)
            .is_some_and(|land| land.from != land.to && self.going.contains(&land.from))
    }

    /// The paths that went to the replacement's, each with its new one,
    /// where what has no match can be marked (the counterpart has a body).
    pub(super) fn tails(&self) -> HashMap<Vec<OccurrenceUid>, Vec<OccurrenceUid>> {
        self.lands
            .iter()
            .filter(|(tail, _)| self.marker_body(tail).is_some())
            .filter_map(|(tail, land)| Some((tail.clone(), land.as_ref()?.tail.clone())))
            .collect()
    }
}
