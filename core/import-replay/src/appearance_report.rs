// SPDX-License-Identifier: MIT
//! The report of the file's appearances and physical materials
//! (mitcad#228): what `DesignReport::appearances` holds. The appearances
//! themselves come in in `mitcad-import-appearances`, a crate above the
//! core (mitcad#791); the report's types are here, where the design's
//! report is.

use std::collections::BTreeMap;

use mitcad_model::appearance::Color;
use serde::Serialize;

/// How the file's appearances and materials came in.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct AppearanceReport {
    /// The file's bodies with an appearance, and the replay's bodies that
    /// got theirs.
    pub bodies: usize,
    pub bodies_set: usize,
    /// The file's faces with an appearance of their own (one per face
    /// GUID and body), and those that got it.
    pub faces: usize,
    pub faces_set: usize,
    /// The file's bodies with a physical material, those whose material is
    /// one of Mitcad's and was set.
    pub materials: usize,
    pub materials_set: usize,
    /// Occurrences whose appearance overrides their bodies', and those
    /// applied.
    pub overrides: usize,
    pub overrides_set: usize,
    /// Body records of bodies the stored design does not hold (a snapshot
    /// blob's copies of bodies the history holds, bodies taken by later
    /// operations), left out.
    pub not_in_design: usize,
    /// The file's bodies whose light bulb is off, and the replay's bodies
    /// hidden for them (mitcad#1175).
    #[serde(skip_serializing_if = "is_zero")]
    pub hidden: usize,
    #[serde(skip_serializing_if = "is_zero")]
    pub hidden_set: usize,
    /// The file's bodies with a name of their own, and the replay's bodies
    /// named so (mitcad#1802); a body record that stores no name leaves
    /// MitCad's.
    #[serde(skip_serializing_if = "is_zero")]
    pub named: usize,
    #[serde(skip_serializing_if = "is_zero")]
    pub named_set: usize,
    /// The file's bodies in a folder of the browser, and the replay's
    /// bodies put into it (mitcad#1802).
    #[serde(skip_serializing_if = "is_zero")]
    pub in_folders: usize,
    #[serde(skip_serializing_if = "is_zero")]
    pub in_folders_set: usize,
    /// The bodies the file took out of the design (a removal) that the
    /// replay still holds at its end, because their removals did not come
    /// in (mitcad#1802): hidden, and named in `gaps`.
    #[serde(skip_serializing_if = "is_zero")]
    pub removed_left: usize,
    /// The stored solids no body record names that were hidden: no
    /// bodies of the design (mitcad#1802).
    #[serde(skip_serializing_if = "is_zero")]
    pub unnamed_hidden: usize,
    /// The document appearances made.
    pub appearances: Vec<AppearanceEntry>,
    /// The file's physical materials.
    pub physical_materials: Vec<MaterialEntry>,
    /// What did not come in, and why.
    pub gaps: Vec<String>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl AppearanceReport {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// A document appearance made from an asset.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct AppearanceEntry {
    pub id: String,
    pub name: String,
    /// The asset's GUID, schema and library preset.
    pub asset: String,
    pub schema: String,
    pub preset: String,
    pub base_color: Color,
    /// What of the asset Mitcad's parameters do not hold.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub texture: Option<TextureEntry>,
    /// The images the asset's other maps come from (mitcad#313), by
    /// Mitcad's map name (`roughness`, `normal`, `bump`, `cutout`), as the
    /// asset names them. A roughness or normal map whose image the file
    /// holds is in the appearance's texture (mitcad#8092).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub maps: BTreeMap<String, String>,
    /// The images of `texture` and `maps` that the file does not hold (the
    /// library's; mitcad#8092), as the asset names them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub missing_images: Vec<String>,
}

/// A texture image an appearance's colour comes from.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct TextureEntry {
    /// The image as the asset names it: `adp:?asset=/...` one of the
    /// user's own, which the file holds and the appearance embeds
    /// (mitcad#8092), else a library resource, which is not in the file.
    pub image: String,
    /// One repeat of the image, mm.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<[f64; 2]>,
    /// Its offset, mm.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<[f64; 2]>,
    /// Its rotation, radians.
    pub rotation: f64,
}

/// A physical material of the file.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MaterialEntry {
    pub asset: String,
    pub preset: String,
    /// The asset's description (`Steel, mill finish`).
    pub name: String,
    pub category: String,
    pub classification: String,
    /// kg/m³, where the file gives it in a known unit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub density: Option<f64>,
    /// Mitcad's material set for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mitcad: Option<String>,
    /// The file's bodies with it.
    pub bodies: usize,
}
