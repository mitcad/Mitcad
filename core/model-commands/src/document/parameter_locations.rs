// SPDX-License-Identifier: MIT
//! Where each parameter is used, by model location (mitcad#3255, GitHub
//! mitcad/Mitcad#957): Edit Parameters groups the parameters by the
//! places that use them, or lists each parameter's places under it, both
//! from this one answer. A parameter's references are its direct uses: a
//! sketch dimension or a feature field whose value is the parameter or
//! refers to it in a formula, a field's own parameter in its own place,
//! another parameter's formula, and the other stored uses the model names
//! when it refuses a delete (Where Used's `other`, `parameter_uses.rs`). A
//! dimension's or a field's reference carries its model paths, each from
//! child to parent: the sketch, the feature, the body the feature made or
//! changed and the occurrences of the component it is in, up to the root
//! (a component placed twice gives two paths). Places that do not apply
//! are left out: a feature without a sketch starts with the feature, a
//! sketch no feature uses ends with its component, a feature that made no
//! body at the marker has none, and a place in the root has no component.

#[allow(unused_imports)]
use crate::ops::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::parameter_uses::{ParameterUse, ParameterUseKind, slot_words};
use super::{DocState, Document};
use crate::features::{FeatureDef, FeatureEntry};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::recompute::ChangeHead;

/// What a place of a model path is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelPlaceKind {
    Sketch,
    Feature,
    Body,
    Component,
}

impl ModelPlaceKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sketch => "sketch",
            Self::Feature => "feature",
            Self::Body => "body",
            Self::Component => "component",
        }
    }
}

/// One place of a model path ([`ParameterLocation::paths`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelPlace {
    pub kind: ModelPlaceKind,
    /// The sketch's or feature's uid (`F3`), the body's (`F4.b0`) or the
    /// component's (`C2`).
    pub uid: String,
    /// Its name: the sketch's, feature's or body's, an occurrence's
    /// (`Peg:1`), or the component's for a component placed nowhere.
    pub name: String,
    /// The placement it is seen in: the occurrence path from the root
    /// (`O1/O3`) of its component's occurrence on this path, a
    /// component's own occurrence's path; empty in the root and for a
    /// component placed nowhere.
    pub occurrence: String,
    /// The timeline's feature for it: a sketch's or a feature's own, a
    /// body's creating feature; None for a component.
    pub feature: Option<FeatureUid>,
}

/// One reference of a parameter: its use, as Where Used words it, and the
/// model paths of a dimension's or a field's use (none for a formula and
/// another use).
#[derive(Debug, Clone, PartialEq)]
pub struct ParameterLocation {
    pub usage: ParameterUse,
    pub paths: Vec<Vec<ModelPlace>>,
}

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait ParameterLocationsCommands<K: Kernel> {
    /// Every parameter's direct references with their model paths
    /// (mitcad#3255), in the parameters' order: the dimensions and fields
    /// in timeline order (a field's own parameter in its own place, the
    /// parameters its formula refers to there too), then the formulas of
    /// other parameters, then the other stored uses. A parameter used
    /// nowhere has none. Nothing changes.
    fn parameter_locations(&self) -> Vec<(String, Vec<ParameterLocation>)>;
}

impl<K: Kernel> ParameterLocationsCommands<K> for Document<K> {
    fn parameter_locations(&self) -> Vec<(String, Vec<ParameterLocation>)> {
        let state = &self.state;
        let places = Places::new(self);
        let mut found: BTreeMap<ParamId, Vec<ParameterLocation>> = BTreeMap::new();
        // A field's own parameter: its formula is the field's value, so
        // the parameters it refers to are the field's, not a formula's.
        let mut fields_own: BTreeSet<ParamId> = BTreeSet::new();
        for entry in &state.features {
            let mut slots: Vec<(String, ParamId)> = Vec::new();
            let _ = entry.def.map_params(&mut |slot, p: &ParamId| {
                slots.push((slot.to_owned(), *p));
                Ok::<_, ()>(())
            });
            if slots.is_empty() {
                continue;
            }
            let paths = places.paths_of(entry);
            for (slot, p) in slots {
                let measured = state.parameters.is_reference(p);
                let own = measured || state.parameters.owner(p) == Some(entry.uid);
                let parameter = state.parameters.name(p);
                let formula = state
                    .parameters
                    .get(p)
                    .map(|q| q.expression().to_owned())
                    .unwrap_or_default();
                let field_use = |own: bool, expression: String| {
                    let (dimension, words) = slot_words(&slot);
                    let kind = if dimension {
                        ParameterUseKind::Dimension
                    } else {
                        ParameterUseKind::Field
                    };
                    let mut usage = ParameterUse::new(kind, Vec::new());
                    usage.owner = Some(entry.name.clone());
                    usage.owner_type = Some(entry.def.type_name().to_owned());
                    usage.component = state.component_of_use(entry.component);
                    usage.suppressed = entry.suppressed;
                    usage.field = Some(words);
                    usage.slot = Some(slot.clone());
                    usage.parameter = Some(parameter.clone());
                    usage.own = own;
                    usage.expression = Some(expression);
                    ParameterLocation {
                        usage,
                        paths: paths.clone(),
                    }
                };
                if own {
                    fields_own.insert(p);
                    found
                        .entry(p)
                        .or_default()
                        .push(field_use(true, formula.clone()));
                    if !measured {
                        for q in dependencies(state, p) {
                            found
                                .entry(q)
                                .or_default()
                                .push(field_use(true, formula.clone()));
                        }
                    }
                } else {
                    found
                        .entry(p)
                        .or_default()
                        .push(field_use(false, parameter.clone()));
                }
            }
        }
        // The formulas of the other parameters.
        for user in state.parameters.iter() {
            let p = user.id();
            if fields_own.contains(&p) {
                continue;
            }
            for q in dependencies(state, p) {
                let mut usage = ParameterUse::new(ParameterUseKind::Formula, Vec::new());
                if let Some(owner) = state.parameters.owner(p).and_then(|uid| state.entry(uid)) {
                    usage.owner = Some(owner.name.clone());
                    usage.owner_type = Some(owner.def.type_name().to_owned());
                    usage.component = state.component_of_use(owner.component);
                    usage.suppressed = owner.suppressed;
                }
                usage.parameter = Some(user.name().to_owned());
                usage.expression = Some(user.expression().to_owned());
                found.entry(q).or_default().push(ParameterLocation {
                    usage,
                    paths: Vec::new(),
                });
            }
        }
        // The other stored uses.
        let mut listed = Vec::new();
        for parameter in state.parameters.iter() {
            let mut references = found.remove(&parameter.id()).unwrap_or_default();
            for text in state.other_parameter_users(parameter.name()) {
                let mut usage = ParameterUse::new(ParameterUseKind::Other, Vec::new());
                usage.text = Some(text);
                references.push(ParameterLocation {
                    usage,
                    paths: Vec::new(),
                });
            }
            listed.push((parameter.name().to_owned(), references));
        }
        listed
    }
}

/// The parameters a parameter's formula refers to, each once.
fn dependencies(state: &DocState, p: ParamId) -> Vec<ParamId> {
    let mut seen = BTreeSet::new();
    state
        .parameters
        .get(p)
        .map(|q| q.dependencies().to_vec())
        .unwrap_or_default()
        .into_iter()
        .filter(|q| *q != p && seen.insert(*q))
        .collect()
}

fn is_sketch(entry: &FeatureEntry) -> bool {
    matches!(
        entry.def,
        FeatureDef::Sketch(_) | FeatureDef::SpatialSketch(_)
    )
}

/// What the model paths are made of, read once for all parameters.
pub(crate) struct Places<'a> {
    state: &'a DocState,
    entries: HashMap<FeatureUid, &'a FeatureEntry>,
    /// The sketches each feature uses, in timeline order.
    sketches: BTreeMap<FeatureUid, Vec<FeatureUid>>,
    /// The features other than sketches that use each sketch, in
    /// timeline order.
    users: BTreeMap<FeatureUid, Vec<FeatureUid>>,
    /// The bodies at the marker each feature set.
    bodies: BTreeMap<FeatureUid, Vec<BodyUid>>,
    body_names: BTreeMap<BodyUid, String>,
    body_components: BTreeMap<BodyUid, ComponentUid>,
}

impl<'a> Places<'a> {
    fn new<K: Kernel>(doc: &'a Document<K>) -> Self {
        let state = &doc.state;
        let entries: HashMap<FeatureUid, &FeatureEntry> =
            state.features.iter().map(|e| (e.uid, e.as_ref())).collect();
        let sketches = state.sketches_used_by();
        let mut users: BTreeMap<FeatureUid, Vec<FeatureUid>> = BTreeMap::new();
        for entry in &state.features {
            if is_sketch(entry) {
                continue;
            }
            for sketch in sketches.get(&entry.uid).into_iter().flatten() {
                users.entry(*sketch).or_default().push(entry.uid);
            }
        }
        let mut bodies: BTreeMap<FeatureUid, Vec<BodyUid>> = BTreeMap::new();
        for result in &doc.result.results {
            let Some(output) = result.output.as_ref().filter(|_| result.status.is_ok()) else {
                continue;
            };
            for head in output.changes.heads() {
                if let ChangeHead::Set(body, _) = head
                    && doc.result.bodies.contains_key(body)
                {
                    let made = bodies.entry(result.uid).or_default();
                    if !made.contains(body) {
                        made.push(*body);
                    }
                }
            }
        }
        let body_components = bodies
            .values()
            .flatten()
            .filter_map(|body| doc.body_component(*body).map(|c| (*body, c)))
            .collect();
        Self {
            state,
            entries,
            sketches,
            users,
            bodies,
            body_names: super::display_names(&doc.state, &doc.result),
            body_components,
        }
    }

    /// The model paths of a use in `entry`, each from child to parent.
    fn paths_of(&self, entry: &FeatureEntry) -> Vec<Vec<ModelPlace>> {
        // The sketch and the feature each path starts with.
        let mut heads: Vec<(Option<&FeatureEntry>, Option<&FeatureEntry>)> = Vec::new();
        if is_sketch(entry) {
            for user in self.users.get(&entry.uid).into_iter().flatten() {
                if let Some(user) = self.entries.get(user) {
                    heads.push((Some(entry), Some(*user)));
                }
            }
            if heads.is_empty() {
                heads.push((Some(entry), None));
            }
        } else {
            for sketch in self.sketches.get(&entry.uid).into_iter().flatten() {
                if let Some(sketch) = self.entries.get(sketch) {
                    heads.push((Some(*sketch), Some(entry)));
                }
            }
            if heads.is_empty() {
                heads.push((None, Some(entry)));
            }
        }
        let mut paths = Vec::new();
        for (sketch, feature) in heads {
            let holder = feature.or(sketch).unwrap_or(entry);
            let made = feature
                .and_then(|f| self.bodies.get(&f.uid))
                .cloned()
                .unwrap_or_default();
            let bases: Vec<(Option<BodyUid>, ComponentUid)> = if made.is_empty() {
                vec![(None, holder.component)]
            } else {
                made.into_iter()
                    .map(|body| {
                        let component = self
                            .body_components
                            .get(&body)
                            .copied()
                            .unwrap_or(holder.component);
                        (Some(body), component)
                    })
                    .collect()
            };
            for (body, component) in bases {
                for (occurrence, chain) in self.chains(component) {
                    let mut path = Vec::new();
                    for item in [sketch, feature].into_iter().flatten() {
                        path.push(ModelPlace {
                            kind: if is_sketch(item) {
                                ModelPlaceKind::Sketch
                            } else {
                                ModelPlaceKind::Feature
                            },
                            uid: item.uid.to_string(),
                            name: item.name.clone(),
                            occurrence: self.occurrence_of(item.component, component, &occurrence),
                            feature: Some(item.uid),
                        });
                    }
                    // A sketch's path starts with the sketch: the feature
                    // follows it, and the body that feature made.
                    if let Some(body) = body {
                        path.push(ModelPlace {
                            kind: ModelPlaceKind::Body,
                            uid: body.to_string(),
                            name: self
                                .body_names
                                .get(&body)
                                .cloned()
                                .unwrap_or_else(|| body.to_string()),
                            occurrence: occurrence.clone(),
                            feature: Some(body.feature),
                        });
                    }
                    path.extend(chain);
                    if !paths.contains(&path) {
                        paths.push(path);
                    }
                }
            }
        }
        paths
    }

    /// The placement a sketch or a feature of `component` is seen in on a
    /// path through `occurrence` (the placement of `through`): that one
    /// when it is the same component, else its component's first.
    fn occurrence_of(
        &self,
        component: ComponentUid,
        through: ComponentUid,
        occurrence: &str,
    ) -> String {
        if component == through {
            return occurrence.to_owned();
        }
        self.state
            .assembly
            .paths_to(component)
            .first()
            .map(|path| path_text(path))
            .unwrap_or_default()
    }

    /// A component's occurrences up to the root, one chain per placement,
    /// each from the component's own occurrence to the top one, with the
    /// path of its own occurrence; one empty chain for the root, one place
    /// of the component without an occurrence when it is placed nowhere.
    fn chains(&self, component: ComponentUid) -> Vec<(String, Vec<ModelPlace>)> {
        if component.is_root() {
            return vec![(String::new(), Vec::new())];
        }
        let assembly = &self.state.assembly;
        let paths = assembly.paths_to(component);
        if paths.is_empty() {
            return vec![(
                String::new(),
                vec![ModelPlace {
                    kind: ModelPlaceKind::Component,
                    uid: component.to_string(),
                    name: assembly.name(component),
                    occurrence: String::new(),
                    feature: None,
                }],
            )];
        }
        paths
            .iter()
            .map(|path| {
                let chain = (0..path.len())
                    .rev()
                    .map(|at| {
                        let uid = path[at];
                        ModelPlace {
                            kind: ModelPlaceKind::Component,
                            uid: assembly
                                .occurrence(uid)
                                .map_or_else(String::new, |o| o.component.to_string()),
                            name: assembly.occurrence_name(uid),
                            occurrence: path_text(&path[..=at]),
                            feature: None,
                        }
                    })
                    .collect();
                (path_text(path), chain)
            })
            .collect()
    }
}

/// An occurrence path as the application names placements: `O1/O3`.
fn path_text(path: &[OccurrenceUid]) -> String {
    path.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("/")
}
