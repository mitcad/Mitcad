// SPDX-License-Identifier: MIT
//! Features outside a component made unique that reach into it
//! (mitcad#2705, mitcad#6485). Make Unique gives an occurrence a copy of
//! its component, whose parts are other occurrences and whose features
//! have other uids. What a feature of an outer component refers to through
//! that occurrence is the copy's from then on:
//!
//! - the links to geometry ([`FeatureDef::links`]: a sketch's plane and
//!   projections, an extrusion's object, a weld's parts), with the
//!   geometry they lead to; a move's references and an assembly cut's
//!   places too;
//! - the occurrence paths of joints, patterns and mirrors of components
//!   ([`crate::joints::follow_copy`]), and of wood joints, mortises and
//!   tenons and Pocket Inserts (mitcad#6502), whose parts follow each by its
//!   own path and body (mitcad#6651). The copies such a pattern made of a
//!   part of the occurrence (or of the occurrence itself) stay its own,
//!   under their new keys, and place the copy's part; so what refers to
//!   one of them follows as well. A mirror's mirrored component of such a
//!   part mirrors the copy's part;
//! - the names a body brought in (a combine's tool, a derived body) gave
//!   the faces of the outer component's bodies, in later features and in
//!   the looks of those faces ([`Brought`], mitcad#6502).
//!
//! What is kept beside the timeline (analyses, annotations, decals, drawings
//! and the rest) follows the same way (`copy/beside.rs`, mitcad#6505).
//!
//! What is seen through the other occurrences of the component stays the
//! original's. The component's own features see through another of its
//! placements what they saw through that occurrence ([`Elsewhere`]); only
//! what they saw there from another placement follows the copy too.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use super::beside::{Beside, Places, Standing};
use super::brought::{Brought, Scope, Ways};
use super::elsewhere::Elsewhere;
use super::{
    CopyNames, CopyReferences, DocState, Ids, ModelError, TopologyCopy, copy_def_keeping,
    remap_name, renamed_def,
};
use crate::assembly::Assembly;
use crate::document::ComponentCopy;
use crate::features::component_pattern;
use crate::features::feature_links::LinkPlaceMut;
use crate::features::moves::MoveSpec;
use crate::features::pattern::repeated;
use crate::features::{FeatureDef, FeatureEntry, OccurrencePath, PatternObjects};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::joints;
use crate::links::{OccurrenceLink, OccurrenceLinkExt};
use crate::topo::FaceName;

/// What reaches into an occurrence from outside, before it is made unique
/// ([`DocState::reach_into`]).
pub(in crate::document) struct Reach {
    /// The occurrence made unique.
    pub(super) occurrence: OccurrenceUid,
    /// Its component, with every component placed in it.
    pub(super) inside: BTreeSet<ComponentUid>,
    /// The occurrence, and the copies patterns and mirrors outside made of
    /// it or of what is placed in it.
    pub(super) through: BTreeSet<OccurrenceUid>,
    /// The mirrored components of such mirrors, with those placed in them.
    pub(super) mirrored: BTreeSet<ComponentUid>,
    /// The features of other components that reach through one of
    /// `through`, and those of its own that do so from another placement.
    pub(super) features: BTreeSet<FeatureUid>,
    /// Where those before the marker are in the timeline, in order.
    pub(in crate::document) places: Vec<usize>,
}

impl Reach {
    pub(super) fn leads_into(&self, path: &OccurrencePath) -> bool {
        self.leads_through(&path.0)
    }

    fn leads_through(&self, path: &[OccurrenceUid]) -> bool {
        path.iter().any(|o| self.through.contains(o))
    }

    /// Whether a feature of a component inside, `component`, sees what
    /// `link` shows in the occurrence from another placement.
    pub(super) fn link_crosses(
        &self,
        assembly: &Assembly,
        link: &OccurrenceLink,
        component: ComponentUid,
    ) -> bool {
        self.leads_into(&link.source)
            && link
                .target_path(assembly, component)
                .is_ok_and(|seen| !self.leads_through(&seen))
    }

    /// The same of a move's picked points and axes.
    pub(super) fn move_crosses(
        &self,
        assembly: &Assembly,
        spec: &MoveSpec,
        component: ComponentUid,
    ) -> bool {
        spec.occurrence_paths()
            .into_iter()
            .any(|path| self.leads_into(path))
            && spec
                .seen_at(assembly, component)
                .is_ok_and(|seen| !self.leads_through(&seen))
    }

    /// Whether a feature of a component inside reaches into the occurrence
    /// from another placement.
    fn crosses(&self, assembly: &Assembly, f: &FeatureEntry) -> bool {
        f.def
            .move_spec()
            .is_some_and(|spec| self.move_crosses(assembly, spec, f.component))
            || (may_link(&f.def)
                && f.def
                    .links()
                    .iter()
                    .any(|link| self.link_crosses(assembly, link.link, f.component)))
    }

    /// Whether a feature of a component inside sees anything through the
    /// occurrence, itself or its own component.
    pub(super) fn is_seen_by(&self, def: &FeatureDef) -> bool {
        self.reaches(def)
            || matches!(def, FeatureDef::MoveOccurrence(m)
                if m.parent_occurrence.as_ref().is_some_and(|path| self.leads_into(path)))
            || (may_link(def)
                && def
                    .links()
                    .iter()
                    .any(|link| self.leads_into(&link.link.target)))
    }

    /// Whether the definition of an outer component's feature reaches in.
    fn reaches(&self, def: &FeatureDef) -> bool {
        let into = |path: &OccurrencePath| self.leads_into(path);
        joints::leads_through(def, &self.through)
            || def.move_spec().is_some_and(|spec| {
                spec.placed_references()
                    .into_iter()
                    .any(|(_, path)| path.is_some_and(into))
            })
            || def.stored_cut_scope().is_some_and(|scope| {
                scope
                    .paths()
                    .into_iter()
                    .chain(scope.frames.iter().map(|f| &f.occurrence))
                    .any(into)
            })
            || (may_link(def) && def.links().iter().any(|link| into(&link.link.source)))
    }

    /// The copies the pattern or mirror `f` made of what is inside: what
    /// is seen through them follows too.
    fn add_copies(&mut self, assembly: &Assembly, f: &FeatureEntry) {
        let objects = match &f.def {
            FeatureDef::PatternAtPoints(d) => Some(&d.objects),
            def => repeated(def).map(|(objects, _)| objects),
        };
        let Some(PatternObjects::Components { occurrences }) = objects else {
            return;
        };
        for source in occurrences {
            if !self.leads_into(source) {
                continue;
            }
            let Ok(component) = joints::path_component(assembly, ComponentUid::ROOT, &source.0)
            else {
                continue;
            };
            let mirrored = component_pattern::mirrored_of(
                assembly,
                component_pattern::mirrored(&f.def),
                source,
            )
            .map(|m| m.component);
            if let Some(mirrored) = mirrored {
                self.mirrored.extend(placed_in(assembly, mirrored));
            }
            let copies = assembly.occurrences.iter().filter(|o| {
                o.pattern
                    .as_ref()
                    .is_some_and(|key| key.feature == f.uid && key.source == *source)
                    && (o.component == component || Some(o.component) == mirrored)
            });
            self.through.extend(copies.map(|o| o.uid));
        }
    }
}

/// `component` with every component placed in it.
fn placed_in(assembly: &Assembly, component: ComponentUid) -> BTreeSet<ComponentUid> {
    let mut found = BTreeSet::new();
    let mut todo = vec![component];
    while let Some(c) = todo.pop() {
        if found.insert(c) {
            todo.extend(assembly.children(c).map(|o| o.component));
        }
    }
    found
}

/// Whether the feature can have a link: most features of a large design
/// are sketches without one, whose projections need no look then.
pub(super) fn may_link(def: &FeatureDef) -> bool {
    match def {
        FeatureDef::Sketch(sketch) => {
            sketch.plane_link.is_some()
                || sketch
                    .projections
                    .iter()
                    .chain(&sketch.unlinked_projections)
                    .any(|p| p.link.is_some())
        }
        _ => true,
    }
}

/// What a feature that reaches in follows.
struct Follower<'a> {
    source: &'a Assembly,
    reach: &'a Reach,
    copy: &'a ComponentCopy,
    /// The copied components, each with its copy.
    components: &'a BTreeMap<ComponentUid, ComponentUid>,
    /// The components below the occurrence that stayed as they are.
    kept: &'a BTreeSet<ComponentUid>,
    /// The copied features a feature may name, each with its copy.
    copied: &'a HashMap<FeatureUid, FeatureUid>,
    names: &'a CopyNames,
}

impl Follower<'_> {
    /// The definition of `entry` after Make Unique; None when nothing in it
    /// can change. `named` is what it refers to ([`Brought::named`]).
    fn follow(
        &self,
        destination: &Assembly,
        brought: &Brought<'_>,
        entry: &FeatureEntry,
        named: &Ways,
    ) -> Result<Option<FeatureDef>, ModelError> {
        let component = entry.component;
        let reaches = self.reach.features.contains(&entry.uid);
        if !reaches && self.reach.mirrored.contains(&component) {
            let mirrored = mirror_of_copy(&entry.def, self.components, self.copied);
            if mirrored.is_some() {
                return Ok(mirrored);
            }
        }
        // It refers to a body that carries names from the occurrence.
        let carried = named.has_copy();
        if !reaches && !carried && !brought.came_into(component) {
            return Ok(None);
        }
        if joints::names_occurrences(&entry.def) {
            if !reaches && !carried {
                return Ok(None);
            }
            let mut def = entry.def.clone();
            if reaches {
                let copy = &self.copy.occurrences;
                joints::follow_copy(&mut def, &self.reach.through, copy, self.copied, self.names);
                if let FeatureDef::PocketInsert(pocket) = &mut def
                    && self.reach.leads_into(&pocket.target.occurrence)
                    && let Some(copied) = self.components.get(&pocket.target.component)
                {
                    pocket.target.component = *copied;
                }
            }
            if carried {
                let scope = brought.beside_bodies(true);
                match joined_parts(&mut def) {
                    Some(parts) => {
                        for part in parts {
                            self.follow_part(scope, component, part);
                        }
                    }
                    None => def = renamed_def(&def, scope)?,
                }
            }
            return Ok(Some(def));
        }
        // What a link shows outside the occurrence stays, but for the names
        // that came to that body from the occurrence.
        let renamed;
        let def = if carried {
            renamed = renamed_def(&entry.def, brought.beside_bodies(false))?;
            &renamed
        } else {
            &entry.def
        };
        // Within the component that was copied, the feature's own geometry
        // is the original's.
        let own = Ways::original(component);
        let inside = self.reach.inside.contains(&component);
        let scope = if reaches {
            brought.reaching(inside.then_some(&own))
        } else {
            brought.within(component, named)
        };
        self.followed(destination, component, def, scope).map(Some)
    }

    /// A part of a wood joint or of a mortise and tenon of `component` with
    /// the names its own body carries (mitcad#6651): its path says which
    /// component it is in, whatever the joint's other part is.
    fn follow_part(&self, scope: Scope<'_>, component: ComponentUid, part: JoinedPart<'_>) {
        // (Through the occurrence it is the copy's already.)
        if self.reach.leads_into(part.at) {
            return;
        }
        // Where the copied components are seen elsewhere, their bodies are
        // the originals'.
        let outside = part.at.is_empty()
            || joints::path_component(self.source, component, &part.at.0)
                .is_ok_and(|placed| !self.reach.inside.contains(&placed));
        let beside = if outside {
            scope.beside(*part.body)
        } else {
            None
        };
        let ids = Ids::Came(beside.unwrap_or(scope));
        *part.body = BodyUid::new(ids.uid(part.body.feature), part.body.index);
        if let Some(face) = part.face {
            *face = TopologyCopy { ids }.face(face);
        }
    }

    /// The definition `def` of a feature of `component` with its links, a
    /// move's references and a cut's places through the occurrence leading
    /// to the copy, and the names `scope` says are the copy's.
    fn followed(
        &self,
        destination: &Assembly,
        component: ComponentUid,
        original: &FeatureDef,
        scope: Scope<'_>,
    ) -> Result<FeatureDef, ModelError> {
        // Bodies and construction geometry seen elsewhere keep their names.
        let outside = |link: &OccurrenceLink| !self.reach.leads_into(&link.source);
        let mut keep: BTreeSet<String> = BTreeSet::new();
        for place in original.clone().link_places_mut() {
            match place {
                LinkPlaceMut::Bodies(links) => keep.extend(
                    links
                        .iter()
                        .filter(|(_, link)| outside(link))
                        .map(|(body, _)| body.to_string()),
                ),
                LinkPlaceMut::Features(links) => keep.extend(
                    links
                        .iter()
                        .filter(|(_, link)| outside(link))
                        .map(|(uid, _)| uid.to_string()),
                ),
                LinkPlaceMut::Origins(_) | LinkPlaceMut::One(..) => {}
            }
        }
        let ids = Ids::Came(scope);
        let mut def = copy_def_keeping(original, &HashMap::new(), &ids, &keep)?;
        let uids: HashMap<FeatureUid, FeatureUid> = self
            .copied
            .iter()
            .filter(|(of, _)| scope.renamed(**of).is_some())
            .map(|(of, to)| (*of, *to))
            .collect();
        let references = CopyReferences {
            source: self.source,
            destination,
            source_path: &[],
            prefix: &[],
            occurrences: &self.copy.occurrences,
            components: self.components,
            uids: &uids,
            same_document: true,
            before: &[],
            kept: self.kept,
            through: Some(&self.reach.through),
            own: component,
            came: Some(scope),
        };
        references.links(&mut def, original, component)?;
        Ok(def)
    }

    /// The levels of `path` after the occurrence as the copy has them;
    /// whether it leads through one.
    fn lead(&self, path: &mut OccurrencePath) -> bool {
        let Some(at) = path.0.iter().position(|o| self.reach.through.contains(o)) else {
            return false;
        };
        for o in &mut path.0[at + 1..] {
            if let Some(copied) = self.copy.occurrences.get(o) {
                *o = *copied;
            }
        }
        true
    }
}

impl DocState {
    /// What reaches into the occurrence from the components outside it.
    pub(in crate::document) fn reach_into(&self, occurrence: OccurrenceUid) -> Reach {
        let inside = self
            .assembly
            .occurrence(occurrence)
            .map(|o| placed_in(&self.assembly, o.component))
            .unwrap_or_default();
        let mut reach = Reach {
            occurrence,
            inside,
            through: BTreeSet::from([occurrence]),
            mirrored: BTreeSet::new(),
            features: BTreeSet::new(),
            places: Vec::new(),
        };
        // In timeline order: a feature names earlier patterns' copies only.
        for (place, f) in self.features.iter().enumerate() {
            let inside = reach.inside.contains(&f.component);
            let reaches = if inside {
                reach.crosses(&self.assembly, f)
            } else {
                reach.reaches(&f.def)
            };
            if !reaches {
                continue;
            }
            reach.features.insert(f.uid);
            if place < self.marker {
                reach.places.push(place);
            }
            if !inside {
                reach.add_copies(&self.assembly, f);
            }
        }
        reach
    }

    /// After Make Unique gave the occurrence of `reach` a component of its
    /// own (`source` is the design before it, `copy` what was copied and
    /// `standing` where the bodies stood, for what gives no path): the
    /// features outside that reach into it follow the copy, with what they
    /// brought from it, and those of the component it placed before see
    /// through another placement (the module documentation). What is kept
    /// beside the timeline follows too ([`Beside`]).
    pub(in crate::document) fn follow_unique_copy(
        &mut self,
        source: &DocState,
        reach: &Reach,
        copy: &ComponentCopy,
        standing: &Standing,
    ) -> Result<(), ModelError> {
        let mut components = BTreeMap::new();
        for (of, to) in copy
            .occurrences
            .iter()
            .chain([(&reach.occurrence, &reach.occurrence)])
        {
            if let (Some(of), Some(to)) = (
                source.assembly.occurrence(*of),
                self.assembly.occurrence(*to),
            ) && of.component != to.component
            {
                components.insert(of.component, to.component);
            }
        }
        let kept: BTreeSet<ComponentUid> = reach
            .inside
            .iter()
            .chain(&reach.mirrored)
            .filter(|c| !components.contains_key(*c))
            .copied()
            .collect();
        // (The sheet rules a copy brings along stay the outer features' own.)
        let copied: HashMap<FeatureUid, FeatureUid> = copy
            .features
            .iter()
            .filter(|(of, _)| {
                source
                    .entry(**of)
                    .is_some_and(|f| components.contains_key(&f.component))
            })
            .map(|(of, to)| (*of, *to))
            .collect();
        let names = CopyNames::new(&copied.iter().map(|(of, to)| (*of, *to)).collect());
        let follower = Follower {
            source: &source.assembly,
            reach,
            copy,
            components: &components,
            kept: &kept,
            copied: &copied,
            names: &names,
        };

        // The copies the patterns and mirrors made: of the copy's parts
        // now, numbered on from those, under the keys their patterns ask
        // for, so that each stays the same occurrence.
        for uid in reach.through.iter().filter(|o| **o != reach.occurrence) {
            let Some(component) = source
                .assembly
                .occurrence(*uid)
                .and_then(|o| follower.components.get(&o.component))
            else {
                continue;
            };
            let number = self.assembly.next_number(*component);
            if let Some(o) = self.assembly.occurrence_mut(*uid) {
                o.component = *component;
                o.number = number;
            }
        }
        for key in self
            .assembly
            .occurrences
            .iter_mut()
            .filter_map(|o| o.pattern.as_mut())
            .filter(|key| reach.features.contains(&key.feature))
        {
            follower.lead(&mut key.source);
            if let Some(target) = &mut key.target
                && let Some(occurrence) = &mut target.occurrence
                && follower.lead(occurrence)
                && let Ok(point) = names.json(&target.point)
            {
                target.point = point;
            }
        }

        // The component's other placements keep its patterns (mitcad#6459)
        // and links.
        let elsewhere = Elsewhere::new(
            &source.assembly,
            &self.assembly,
            reach,
            copy,
            &components,
            &kept,
        );
        self.keep_patterns_placed(&elsewhere);
        self.keep_links_placed(&elsewhere);
        let mut brought = Brought::new(source, reach, &copied);
        if !reach.features.is_empty() {
            let made: BTreeSet<FeatureUid> = copy.features.values().copied().collect();
            for i in 0..self.features.len() {
                let entry = Arc::clone(&self.features[i]);
                if made.contains(&entry.uid) {
                    continue;
                }
                let named = brought.named(&entry);
                let def = follower.follow(&self.assembly, &brought, &entry, &named)?;
                brought.take(&entry, &named);
                if let Some(def) = def
                    && def != entry.def
                {
                    Arc::make_mut(&mut self.features[i]).def = def;
                }
            }
            self.follow_looks(source, &brought);
        }
        // The properties of the occurrences that place the copy now name its
        // dimensions (mitcad#6735).
        self.follow_copied_parameters(source, &reach.through, &copy.parameters);
        self.follow_unique_beside(&Beside {
            source,
            reach,
            copy,
            components: &components,
            names: &names,
            brought: &brought,
            standing,
            places: Places::default(),
        });
        Ok(())
    }

    /// The looks of faces that came from the occurrence made unique, by
    /// their names now: the bodies' face appearances, the filament
    /// materials beside them, the faces on the print bed and those a print
    /// appearance names.
    fn follow_looks(&mut self, source: &DocState, brought: &Brought<'_>) {
        for (body, attributes) in &mut self.body_attributes {
            // (A copied body has its own already, `copy_component_sharing`.)
            let Some(maker) = source.entry(body.feature) else {
                continue;
            };
            let Some(scope) = brought.on_body(*body, maker.component) else {
                continue;
            };
            let ids = Ids::Came(scope);
            attributes.rename_faces(&|face| Some(remap_name(face, &ids)));
        }
    }
}

/// A part of a wood joint or of a mortise and tenon.
struct JoinedPart<'a> {
    /// Where it is placed; empty in the joint's own component.
    at: &'a OccurrencePath,
    body: &'a mut BodyUid,
    /// The end face of the first part.
    face: Option<&'a mut FaceName>,
}

/// The two parts of a wood joint or of a mortise and tenon, which are all
/// it names; None for another feature.
fn joined_parts(def: &mut FeatureDef) -> Option<[JoinedPart<'_>; 2]> {
    let (first, face, second) = match def {
        FeatureDef::WoodJoint(w) => (
            (&w.body_occurrence, &mut w.body),
            &mut w.face,
            (&w.other_occurrence, &mut w.other),
        ),
        FeatureDef::MortiseTenon(m) => (
            (&m.body_occurrence, &mut m.body),
            &mut m.face,
            (&m.mortise_occurrence, &mut m.mortise_body),
        ),
        _ => return None,
    };
    Some([
        JoinedPart {
            at: first.0,
            body: first.1,
            face: Some(face),
        },
        JoinedPart {
            at: second.0,
            body: second.1,
            face: None,
        },
    ])
}

/// The feature of a mirrored component that copies its source's bodies
/// (mitcad#5521), of the copied component's.
fn mirror_of_copy(
    def: &FeatureDef,
    components: &BTreeMap<ComponentUid, ComponentUid>,
    copied: &HashMap<FeatureUid, FeatureUid>,
) -> Option<FeatureDef> {
    let FeatureDef::Derive(derive) = def else {
        return None;
    };
    let component = *components.get(&derive.from_component?)?;
    let mut derive = derive.clone();
    derive.from_component = Some(component);
    for body in &mut derive.bodies {
        if let Some(feature) = copied.get(&body.feature) {
            *body = BodyUid::new(*feature, body.index);
        }
    }
    Some(FeatureDef::Derive(derive))
}
