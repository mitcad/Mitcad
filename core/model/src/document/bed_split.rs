// SPDX-License-Identifier: MIT
//! Split for the print bed in the design (mitcad#2691,
//! [`crate::features::split_for_bed`]): the printer's bed the feature
//! reads, the names of its pieces and connector parts, and the pieces
//! that are alike, which a print plate counts as copies of the first.
//!
//! **Alike pieces.** The bodies of one Split for the print bed, its pieces
//! and apart from them its connector parts, are compared by the kernel
//! ([`Kernel::rigid_copies`]): a body that is another moved by a rigid
//! motion prints as a further copy of that one. Only what no plate item
//! names is counted so ([`Document::unplaced_counted`]): on the first
//! plate the first piece prints as many times as there are such pieces,
//! the others not on their own, as an item with a count would.
//!
//! **Print orientation.** The pieces and connector parts are made as the
//! body lies on the bed by its print orientation (mitcad#2942); each that
//! has none of its own takes the body's as a direction
//! ([`Document::bed_piece_orientation`]), so the plates and the exports lay
//! them so too.

use std::collections::BTreeMap;

use super::{DocState, Document, PrintOrientation};
use crate::features::FeatureDef;
use crate::features::split_for_bed::{CONNECTOR_BASE, COPY_TOLERANCE, face_down};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::print_keys;
use crate::print_profile::{PROFILE_KEY, ProfileKind, from_property};
use crate::properties::{PropertyOwner, PropertyValue};

/// A placement on no plate, with the bodies it stands for besides itself
/// (alike pieces printed as its copies).
pub(crate) type CountedPlacement = (BodyUid, Option<Vec<OccurrenceUid>>, Vec<BodyUid>);

impl DocState {
    /// The design's printer's bed, its size along X and Y (the box of its
    /// bed shape), and its height (`max_print_height`, 0 without one), mm:
    /// the root's own Print Printer values, else the printer profile it
    /// chooses; None without a bed shape.
    pub(crate) fn design_print_volume(&self) -> Option<[f64; 3]> {
        let Some(print_keys::Value::Points(bed)) = self.design_printer_value("bed_shape") else {
            return None;
        };
        if bed.is_empty() {
            return None;
        }
        let (min, max) = print_keys::bounds(&bed);
        let size = [max[0] - min[0], max[1] - min[1]];
        if !size.iter().all(|s| s.is_finite() && *s > 0.0) {
            return None;
        }
        let height = match self.design_printer_value("max_print_height") {
            Some(print_keys::Value::Number(h)) if h.is_finite() && h > 0.0 => h,
            Some(print_keys::Value::Integer(i)) if i > 0 => i as f64,
            _ => 0.0,
        };
        Some([size[0], size[1], height])
    }

    /// A printer value of the design: the root's own, else that of the
    /// printer profile it chooses.
    fn design_printer_value(&self, key: &str) -> Option<print_keys::Value> {
        let root = PropertyOwner::Component(ComponentUid::ROOT);
        let kind = ProfileKind::Printer;
        let set = kind.set().property_set();
        let def = print_keys::key(key).filter(|d| d.set == kind.set())?;
        let own = self
            .properties
            .get(root, set, def.key)
            .and_then(|property| from_property(def, &property.value).ok());
        own.or_else(|| {
            let property = self.properties.get(root, set, PROFILE_KEY)?;
            let PropertyValue::Text(id) = &property.value else {
                return None;
            };
            self.print_profile(id.trim())
                .filter(|p| p.kind == kind)?
                .value(def.key)
        })
    }

    /// Whether the design splits a body for the print bed (mitcad#2691):
    /// those read the printer's bed.
    pub(crate) fn has_bed_splits(&self) -> bool {
        self.features
            .iter()
            .any(|entry| matches!(entry.def, FeatureDef::SplitForBed(_)))
    }
}

/// The name of a piece or a connector part of a Split for the print bed,
/// after the body it split (`names`, the bodies' names so far): `Shelf
/// piece 2`, `Shelf pin 1`; None for another body.
pub(super) fn part_name(
    state: &DocState,
    names: &BTreeMap<BodyUid, String>,
    uid: BodyUid,
) -> Option<String> {
    let entry = state.entry(uid.feature)?;
    let FeatureDef::SplitForBed(def) = &entry.def else {
        return None;
    };
    let body = names.get(&def.body)?;
    Some(if uid.index >= CONNECTOR_BASE {
        format!("{body} pin {}", uid.index - CONNECTOR_BASE + 1)
    } else {
        format!("{body} piece {}", uid.index + 1)
    })
}

impl<K: Kernel> Document<K> {
    /// The print orientation a piece or connector part of a Split for the
    /// print bed takes from the body it split when it has none of its own
    /// (mitcad#2942, [`Document::print_orientation`]): the body's direction
    /// down, or its print bed face's outward normal in the body as it was
    /// before the split, as a direction; so the plates and the exports lay
    /// the pieces as the split laid the body. None for another body, or
    /// when the split body has none or its face is not found.
    pub(crate) fn bed_piece_orientation(&self, piece: BodyUid) -> Option<PrintOrientation> {
        let entry = self.state.entry(piece.feature)?;
        let FeatureDef::SplitForBed(def) = &entry.def else {
            return None;
        };
        if def.body.feature == piece.feature {
            return None; // never its own piece: a body made before it
        }
        match self.print_orientation(def.body)? {
            PrintOrientation::Down(down) => Some(PrintOrientation::Down(down)),
            PrintOrientation::Face(face) => {
                let shape = self.body_before(piece.feature, def.body)?;
                face_down(self.kernel(), shape, &face).map(PrintOrientation::Down)
            }
        }
    }

    /// The bodies that print as copies of another (mitcad#2691): each
    /// piece or connector part of a Split for the print bed that is an
    /// earlier one of the same feature moved by a rigid motion, with the
    /// first of its kind. Empty where the kernel cannot compare bodies.
    pub(crate) fn bed_piece_copies(&self) -> BTreeMap<BodyUid, BodyUid> {
        let mut groups: BTreeMap<(FeatureUid, bool), Vec<BodyUid>> = BTreeMap::new();
        for body in self.bodies() {
            let uid = body.uid;
            let Some(entry) = self.state.entry(uid.feature) else {
                continue;
            };
            if matches!(entry.def, FeatureDef::SplitForBed(_)) {
                groups
                    .entry((uid.feature, uid.index >= CONNECTOR_BASE))
                    .or_default()
                    .push(uid);
            }
        }
        let mut copies = BTreeMap::new();
        for uids in groups.values().filter(|u| u.len() > 1) {
            let shapes: Vec<&K::Shape> = uids.iter().filter_map(|u| self.body_shape(*u)).collect();
            if shapes.len() != uids.len() {
                continue;
            }
            let Ok(found) = self.kernel().rigid_copies(&shapes, COPY_TOLERANCE) else {
                continue;
            };
            for (i, copy) in found.iter().enumerate() {
                if copy.of != i && copy.of < uids.len() && i < uids.len() {
                    copies.insert(uids[i], uids[copy.of]);
                }
            }
        }
        copies
    }

    /// The placements on no plate ([`Document::unplaced`]), with the alike
    /// pieces of a Split for the print bed counted together
    /// (mitcad#2691): a piece placed as the first of its kind is, stands
    /// for it and is left out on its own.
    pub(crate) fn unplaced_counted(&self) -> Vec<CountedPlacement> {
        let unplaced = self.unplaced();
        let copies = self.bed_piece_copies();
        let mut out: Vec<CountedPlacement> = Vec::with_capacity(unplaced.len());
        for (uid, path) in &unplaced {
            if let Some(first) = copies.get(uid)
                && let Some(entry) = out.iter_mut().find(|(u, p, _)| u == first && p == path)
            {
                entry.2.push(*uid);
                continue;
            }
            out.push((*uid, path.clone(), Vec::new()));
        }
        out
    }
}
