// SPDX-License-Identifier: MIT
//! What a placed piping component's timeline cell holds
//! (`reference/build.md`, "Piping"). One Place of the Piping panel makes
//! several features; the timeline shows them as one cell, as a mount's
//! (`mount_cell`), and a click on it edits the component in the panel.
//!
//! - The cell stands at the component's **joint**, the one it was placed by;
//!   one placed without a target at the first feature of its component.
//! - It holds the component's features from the library (its derived part,
//!   its ends' frames, its inner joints). Occurrences that share a component
//!   have a cell each, and the earliest one holds those.
//! - A pipe's **bound length**, held as the component's features are.
//! - The **welds** between the component and one placed before it.
//! - The **bolts, washers and nuts** in a flange's holes, with their
//!   components' features.
//!
//! The matching flange and the gasket are piping components themselves and
//! have their own cells. Nothing is stored: the cells are read from the
//! design each time, so that older designs have them too.

use std::collections::{BTreeMap, BTreeSet};

use mitcad_model::features::joint::MOUNT_PREFIX;
use mitcad_model::features::{DerivedPartDef, FeatureDef, GeomRef, OccurrencePath};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, ModelError};

use crate::place::refuse;

/// A placed piping component's cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipingCell {
    pub occurrence: OccurrenceUid,
    pub component: ComponentUid,
    /// The feature the cell stands at.
    pub head: FeatureUid,
    /// The joint it was placed by.
    pub joint: Option<FeatureUid>,
    /// The bound length of a pipe that runs to an end or a face.
    pub run: Option<FeatureUid>,
    /// The welds with components placed before it.
    pub welds: Vec<FeatureUid>,
    /// Its component's features from the library.
    pub own: Vec<FeatureUid>,
    /// The fasteners in a flange's holes, by component.
    pub fasteners: Vec<PipingFastener>,
}

/// The bolts, washers or nuts of one component in a flange's holes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipingFastener {
    pub component: ComponentUid,
    pub occurrences: Vec<OccurrenceUid>,
    /// Their joints, and the component's features held here.
    pub features: Vec<FeatureUid>,
}

/// The features a library component came with, its own and those of the
/// components in it, not what was added to it later.
fn from_library<K: Kernel>(doc: &Document<K>, component: ComponentUid) -> Vec<FeatureUid> {
    let assembly = doc.assembly();
    let mut inside = BTreeSet::new();
    let mut todo = vec![component];
    while let Some(c) = todo.pop() {
        if inside.insert(c) {
            todo.extend(assembly.children(c).map(|o| o.component));
        }
    }
    let part = derived_part(doc, component).map(|(part, _)| part);
    let linked = |c: ComponentUid| assembly.component(c).is_some_and(|def| def.link.is_some());
    // (All of a design linked with its components is the library's.)
    let whole = part.is_none() && linked(component);
    doc.features()
        .filter(|entry| inside.contains(&entry.component))
        .filter(|entry| {
            whole
                || part == Some(entry.uid)
                || (entry.name.starts_with(MOUNT_PREFIX)
                    && matches!(&entry.def, FeatureDef::JointOrigin(o) if o.mount.is_some()))
        })
        .map(|entry| entry.uid)
        .collect()
}

/// The cells of the piping components placed in the design, in the order of
/// the timeline.
pub fn piping_cells<K: Kernel>(doc: &Document<K>) -> Vec<PipingCell> {
    let assembly = doc.assembly();
    let mut known: BTreeMap<ComponentUid, bool> = BTreeMap::new();
    let mut placed: BTreeMap<OccurrenceUid, (ComponentUid, ComponentUid)> = BTreeMap::new();
    for o in &assembly.occurrences {
        let piping = *known.entry(o.component).or_insert_with(|| {
            assembly
                .component(o.component)
                .is_some_and(|def| def.library.is_some() && def.build.is_none())
                && doc.placed_piping(o.component).is_some()
        });
        if piping && o.pattern.is_none() && doc.state().editable(o.parent).is_ok() {
            placed.insert(o.uid, (o.component, o.parent));
        }
    }
    if placed.is_empty() {
        return Vec::new();
    }
    let host = |o: Option<&OccurrenceUid>| o.and_then(|o| placed.get(o)).map(|(_, host)| *host);
    // Whether an origin is on a mount frame, as a piping component's end is.
    let on_frame = |geometry: &GeomRef| {
        let GeomRef::Datum(uid) = geometry else {
            return false;
        };
        doc.feature(*uid).is_some_and(
            |entry| matches!(&entry.def, FeatureDef::JointOrigin(o) if o.mount.is_some()),
        )
    };
    // The joint each was placed by, the last one of its own ends, and the
    // fasteners put in a flange's holes.
    let mut joints: BTreeMap<OccurrenceUid, FeatureUid> = BTreeMap::new();
    let mut bolts: BTreeMap<OccurrenceUid, Vec<(OccurrenceUid, FeatureUid)>> = BTreeMap::new();
    for entry in doc.features() {
        let FeatureDef::Joint(def) = &entry.def else {
            continue;
        };
        let first = |path: &OccurrencePath| path.0.first().copied();
        let (a, b) = (first(&def.a.occurrence), first(&def.b.occurrence));
        if let Some(own) = a
            && host(Some(&own)) == Some(entry.component)
            && on_frame(&def.a.geometry)
        {
            joints.insert(own, entry.uid);
        } else if let (Some(bolt), Some(flange)) = (a, b)
            && host(Some(&flange)) == Some(entry.component)
            && on_frame(&def.b.geometry)
            && (def.b.frame_override.as_ref())
                .and_then(|o| o.relative.as_ref()?.z_axis)
                .is_some_and(|z| z == [0.0, 0.0, -1.0])
        {
            bolts.entry(flange).or_default().push((bolt, entry.uid));
        }
    }
    let mut own: BTreeMap<ComponentUid, Vec<FeatureUid>> = BTreeMap::new();
    let mut of_component =
        |c: ComponentUid| own.entry(c).or_insert_with(|| from_library(doc, c)).clone();
    let place = |uid: FeatureUid| doc.state().position(uid).unwrap_or(usize::MAX);
    let mut order: Vec<(usize, OccurrenceUid)> = placed
        .iter()
        .filter_map(|(o, (component, _))| {
            let head = joints.get(o).copied();
            let head = head.or_else(|| of_component(*component).first().copied())?;
            Some((place(head), *o))
        })
        .collect();
    order.sort_unstable();
    let rank: BTreeMap<OccurrenceUid, usize> = order
        .iter()
        .enumerate()
        .map(|(k, (_, o))| (*o, k))
        .collect();

    // The welds, each in the later one's cell.
    let mut welds: BTreeMap<OccurrenceUid, Vec<FeatureUid>> = BTreeMap::new();
    for entry in doc.features() {
        let FeatureDef::Weld(def) = &entry.def else {
            continue;
        };
        let side = |link: Option<&mitcad_model::OccurrenceLink>| {
            let link = link.filter(|link| link.position.is_none())?;
            let below = link.source.0.strip_prefix(link.target.0.as_slice())?;
            let first = below.first().copied();
            first.filter(|o| host(Some(o)) == Some(entry.component))
        };
        if let (Some(a), Some(b)) = (side(def.first_link()), side(def.second_link()))
            && a != b
            && let (Some(at_a), Some(at_b)) = (rank.get(&a), rank.get(&b))
        {
            let later = if at_a > at_b { a } else { b };
            welds.entry(later).or_default().push(entry.uid);
        }
    }

    let mut taken: BTreeSet<FeatureUid> = BTreeSet::new();
    let mut cells = Vec::with_capacity(order.len());
    for (_, occurrence) in &order {
        let (component, _) = placed[occurrence];
        let joint = joints.get(occurrence).copied();
        let features = of_component(component);
        let Some(head) = joint.or(features.first().copied()) else {
            continue;
        };
        let own: Vec<FeatureUid> = features.into_iter().filter(|f| taken.insert(*f)).collect();
        let mut fasteners: Vec<PipingFastener> = Vec::new();
        for (bolt, joint) in bolts.remove(occurrence).unwrap_or_default() {
            let Some(component) = assembly.occurrence(bolt).map(|o| o.component) else {
                continue;
            };
            let at = fasteners.iter().position(|f| f.component == component);
            let at = at.unwrap_or_else(|| {
                let own = of_component(component).into_iter();
                fasteners.push(PipingFastener {
                    component,
                    occurrences: Vec::new(),
                    features: own.filter(|f| taken.insert(*f)).collect(),
                });
                fasteners.len() - 1
            });
            fasteners[at].occurrences.push(bolt);
            fasteners[at].features.push(joint);
        }
        cells.push(PipingCell {
            occurrence: *occurrence,
            component,
            head,
            joint,
            run: run_of(doc, component).filter(|run| taken.insert(*run)),
            welds: welds.remove(occurrence).unwrap_or_default(),
            own,
            fasteners,
        });
    }
    cells
}

/// The bound length a component has its length from.
fn run_of<K: Kernel>(doc: &Document<K>, component: ComponentUid) -> Option<FeatureUid> {
    let (_, def) = derived_part(doc, component)?;
    doc.features().find_map(|entry| match &entry.def {
        FeatureDef::BoundLength(bound)
            if def.parameters.values().any(|id| *id == bound.parameter) =>
        {
            Some(entry.uid)
        }
        _ => None,
    })
}

/// The derived part that makes a library component; None for a design linked
/// with its components.
fn derived_part<K: Kernel>(
    doc: &Document<K>,
    component: ComponentUid,
) -> Option<(FeatureUid, &DerivedPartDef)> {
    doc.features().find_map(|entry| match &entry.def {
        FeatureDef::DerivedPart(def) if entry.component == component => Some((entry.uid, def)),
        _ => None,
    })
}

/// Removes a placed piping component with all that its cell holds: its
/// joint, its bound length, its welds and the fasteners in its holes. What
/// is joined to it stays where it is. One undo step. Gives its name.
pub fn piping_remove<K: Kernel>(
    doc: &mut Document<K>,
    occurrence: OccurrenceUid,
) -> Result<String, ModelError> {
    let cell = piping_cells(doc)
        .into_iter()
        .find(|cell| cell.occurrence == occurrence)
        .ok_or_else(|| refuse("The component is not a placed piping component."))?;
    let name = doc.assembly().occurrence_name(occurrence);
    let steps = doc.undo_depth();
    doc.all_or_nothing(|doc| {
        for bolt in cell.fasteners.iter().flat_map(|f| &f.occurrences) {
            doc.delete_occurrence(*bolt)?;
        }
        for weld in &cell.welds {
            if doc.feature(*weld).is_some() {
                doc.delete_feature(*weld, true)?;
            }
        }
        doc.delete_occurrence(occurrence)?;
        // Its bound length unless another occurrence of the pipe has it.
        if let Some(run) = cell.run
            && doc.feature(run).is_some()
            && doc
                .assembly()
                .occurrences_of(cell.component)
                .next()
                .is_none()
        {
            doc.delete_feature(run, true)?;
        }
        doc.merge_undo(steps, &format!("Delete {name}"));
        Ok(name.clone())
    })
}
