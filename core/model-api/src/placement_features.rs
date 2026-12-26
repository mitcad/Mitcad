// SPDX-License-Identifier: MIT
//! The `placement_features` query (mitcad#3536): the Timeline features
//! that insert, move or join what is picked in the 3D view, so that the
//! Timeline can mark them beside the feature that made a picked body.
//!
//! A pick is an occurrence path from the root (`"O1/O4"`; empty for the
//! root itself) and optionally a body seen through it. A body picked
//! inside a placed component stands for that occurrence too. A feature
//! matches a pick when it is
//!
//! - an insertion of the picked occurrence: the feature that made its
//!   component (a new-component operation, Component from Bodies), the
//!   base feature of a linked component, or the pattern that places the
//!   occurrence as one of its copies;
//! - a Move/Copy of the picked body (shared by every occurrence of the
//!   body's component), or a Move/Copy or Capture Position of the picked
//!   occurrence;
//! - a joint or as-built joint with either side on the picked occurrence or
//!   on geometry inside it, or with a side on the picked body itself; or a
//!   rigid group with the picked occurrence among its members.
//!
//! Features store occurrence paths relative to their own component. Such a
//! path matches a pick when the pick's path is an occurrence of that
//! component followed by the stored path: a feature of a component placed
//! several times applies to each of its occurrences, while a feature of
//! the root names one placement by its full path (also through repeated
//! nested subassemblies). A placement without a Timeline feature of its
//! own (made empty, copied or inserted as a copy) has no insertion among
//! the features; the Timeline entry of the operation that placed it
//! (mitcad#6671) is listed apart, that of the picked occurrence alone.

use serde::Deserialize;
use serde_json::{Value, json};

use mitcad_model::assembly::Assembly;
use mitcad_model::features::{FeatureDef, GeomRef, JointOrigin, OccurrencePath};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, FeatureEntry};

/// The `placement_features` query: what is picked.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PlacementFeaturesQuery {
    picks: Vec<Pick>,
}

/// One picked item: an occurrence, or a body seen through one.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pick {
    /// From the root; empty for a body of the root.
    #[serde(default)]
    occurrence: OccurrencePath,
    #[serde(default)]
    body: Option<BodyUid>,
}

/// `{"features": [uid, …], "entries": [occurrence, …]}`: every feature that
/// matches one of the picks and every Timeline entry of a picked
/// occurrence, each once, in Timeline order.
pub(crate) fn placement_features_json<K: Kernel>(
    doc: &Document<K>,
    query: &PlacementFeaturesQuery,
) -> Value {
    let a = doc.assembly();
    let features: Vec<FeatureUid> = doc
        .features()
        .filter(|entry| query.picks.iter().any(|pick| matches(a, entry, pick)))
        .map(|entry| entry.uid)
        .collect();
    // An entry is of one occurrence: a sibling's Paste stays out.
    let entries: Vec<OccurrenceUid> = doc
        .timeline_entries()
        .iter()
        .map(|e| e.occurrence)
        .filter(|uid| {
            query
                .picks
                .iter()
                .any(|pick| pick.occurrence.0.last() == Some(uid))
        })
        .collect();
    json!({ "features": features, "entries": entries })
}

fn matches(a: &Assembly, entry: &FeatureEntry, pick: &Pick) -> bool {
    let path = pick.occurrence.0.as_slice();
    if path.last().is_some_and(|last| inserts(a, entry.uid, *last)) {
        return true;
    }
    let component = entry.component;
    // A Move/Copy, Capture Position or rigid group places the occurrence
    // itself; a joint also uses geometry inside it.
    let places =
        |target: &OccurrenceUid| reaches(a, component, path, std::slice::from_ref(target), false);
    let uses = |target: &OccurrencePath| reaches(a, component, path, &target.0, true);
    match &entry.def {
        FeatureDef::Move(m) => pick.body.is_some_and(|body| m.bodies.contains(&body)),
        FeatureDef::MoveOccurrence(m) => m.occurrences.iter().any(places),
        FeatureDef::CapturePosition(c) => c.positions.iter().any(|p| places(&p.occurrence)),
        // A member by its path, through Flexible placements too
        // (mitcad#4009).
        FeatureDef::RigidGroup(g) => g
            .occurrences
            .iter()
            .any(|member| reaches(a, component, path, &member.0, false)),
        FeatureDef::Joint(j) => [&j.a, &j.b]
            .into_iter()
            .any(|side| side_uses(side, pick, &uses)),
        FeatureDef::AsBuiltJoint(j) => [&j.a, &j.b].into_iter().any(uses),
        _ => false,
    }
}

/// Whether `feature` inserted the occurrence: it made the occurrence's
/// component, holds the bodies of the linked design it shows, or is the
/// pattern whose copy it is.
fn inserts(a: &Assembly, feature: FeatureUid, occurrence: OccurrenceUid) -> bool {
    let Some(o) = a.occurrence(occurrence) else {
        return false;
    };
    o.pattern.as_ref().is_some_and(|p| p.feature == feature)
        || a.component(o.component).is_some_and(|c| {
            c.created_by == Some(feature) || c.link.as_ref().is_some_and(|l| l.feature == feature)
        })
}

/// Whether a joint's side is on the pick: on the picked occurrence or
/// inside it, or (a side on its component's own geometry) on the picked
/// body.
fn side_uses(side: &JointOrigin, pick: &Pick, uses: &impl Fn(&OccurrencePath) -> bool) -> bool {
    if side.occurrence.is_empty() {
        return pick.body.is_some() && geometry_body(&side.geometry) == pick.body;
    }
    uses(&side.occurrence)
}

/// The body a face, edge, vertex or body reference is on.
fn geometry_body(geometry: &GeomRef) -> Option<BodyUid> {
    match geometry {
        GeomRef::Face { body, .. } | GeomRef::Edge { body, .. } | GeomRef::Vertex { body, .. } => {
            Some(*body)
        }
        GeomRef::Body(body) => Some(*body),
        _ => None,
    }
}

/// Whether `target`, a path stored by a feature of `component` (from that
/// component down), names the picked occurrence `path` (from the root):
/// `path` is an occurrence of `component` followed by `target`. With
/// `within`, also a target inside the picked occurrence (`path` followed
/// by more occurrences). An empty target names nothing.
fn reaches(
    a: &Assembly,
    component: ComponentUid,
    path: &[OccurrenceUid],
    target: &[OccurrenceUid],
    within: bool,
) -> bool {
    if target.is_empty() {
        return false;
    }
    (0..path.len()).any(|start| {
        let rest = &path[start..];
        let fits = rest == target || (within && target.starts_with(rest));
        fits && placed_component(a, &path[..start]) == Some(component)
    })
}

/// The component an occurrence path from the root places (the root for
/// the empty path), or None when it leads nowhere.
fn placed_component(a: &Assembly, path: &[OccurrenceUid]) -> Option<ComponentUid> {
    match path.last() {
        None => Some(ComponentUid::ROOT),
        Some(last) => a.occurrence(*last).map(|o| o.component),
    }
}
