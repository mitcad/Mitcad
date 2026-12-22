// SPDX-License-Identifier: MIT
//! The colours of a Print Regions feature (mitcad#3837,
//! `features/print_regions.rs`) as appearances, set in the change that adds
//! or edits it, so that the view, the 3MF export and the OBJ export show
//! and write them as they do any appearance:
//!
//! - colours: region k's face of the new body (`<feature>:import(<k + 1>)`)
//!   gets the appearance of the region's colour;
//! - split: body k, the first piece of region k, gets it as its own
//!   appearance (its further pieces are made from it and show as it).
//!
//! Each colour's appearance is `Print color <r> <g> <b>` (its sRGB bytes):
//! one of the document of that name and colour is used again, else one is
//! made. The feature's colours replace what an appearance set on its
//! bodies by hand gave them when it is edited; the appearances of the other
//! mode's bodies are taken away, so that switching between colours and
//! split leaves no colour on the wrong body.

use super::DocState;
use crate::appearance::{Appearance, AppearanceChange};
use crate::features::FeatureDef;
use crate::ids::{BodyUid, FeatureUid};
use crate::topo::{FaceName, RoleKey};

/// A colour's sRGB bytes.
fn bytes(color: [f64; 3]) -> [u8; 3] {
    color.map(|c| (c * 255.0).round().clamp(0.0, 255.0) as u8)
}

/// The name of a region colour's appearance.
fn look_name(color: [f64; 3]) -> String {
    let [r, g, b] = bytes(color);
    format!("Print color {r} {g} {b}")
}

impl DocState {
    /// The appearance of a region's colour: the document's of its name and
    /// colour, else a new one.
    fn print_color_look(&mut self, color: [f64; 3]) -> String {
        let name = look_name(color);
        let key = bytes(color);
        if let Some(found) = self
            .appearances
            .iter()
            .find(|a| a.name == name && bytes(a.display_color()) == key)
        {
            return found.id.clone();
        }
        let id = (1..)
            .map(|n| format!("custom{n}"))
            .find(|id| self.appearances.iter().all(|a| a.id != *id))
            .expect("a free appearance id");
        let mut look = Appearance {
            id: id.clone(),
            ..Appearance::default()
        };
        AppearanceChange {
            name: Some(name),
            base_color: Some(color),
            ..AppearanceChange::default()
        }
        .apply_to(&mut look);
        self.appearances.push(look);
        id
    }

    /// Gives the bodies of the Print Regions feature `uid` its regions'
    /// colours (see the module docs); nothing for another feature.
    pub(super) fn sync_print_region_looks(&mut self, uid: FeatureUid) {
        let Some(FeatureDef::PrintRegions(def)) = self.entry(uid).map(|e| &e.def) else {
            return;
        };
        let colors: Vec<[f64; 3]> = def.regions.iter().map(|r| r.color).collect();
        let split = def.split;
        let looks: Vec<String> = colors.iter().map(|c| self.print_color_look(*c)).collect();
        // What an earlier definition set on the feature's bodies.
        let prefix = format!("{uid}:import(");
        let bodies: Vec<BodyUid> = self
            .body_attributes
            .keys()
            .copied()
            .filter(|b| b.feature == uid)
            .collect();
        for body in bodies {
            if let Some(attributes) = self.body_attributes.get_mut(&body) {
                attributes
                    .face_appearances
                    .retain(|face, _| !face.starts_with(&prefix));
                attributes.appearance = None;
            }
        }
        if split {
            for (k, look) in (0u32..).zip(looks) {
                self.body_attributes
                    .entry(BodyUid::new(uid, k))
                    .or_default()
                    .appearance = Some(look);
            }
        } else {
            let attributes = self
                .body_attributes
                .entry(BodyUid::new(uid, 0))
                .or_default();
            for (k, look) in (1u32..).zip(looks) {
                let face = FaceName::new(uid, "import", Some(RoleKey::Index(k))).to_string();
                attributes.face_appearances.insert(face, look);
            }
        }
        // The filament materials of region faces (mitcad#5758) stay on the
        // faces that keep a colour, and go with the others.
        for (body, attributes) in &mut self.body_attributes {
            if body.feature == uid {
                attributes.retain_face_materials();
            }
        }
    }
}
