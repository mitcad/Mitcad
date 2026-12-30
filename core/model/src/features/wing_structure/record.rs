// SPDX-License-Identifier: MIT
//! What an evaluated Wing Structure tells of its bodies (mitcad#7196): each
//! one's part of the structure, the name, material and thickness the
//! definition gives it. The document reads it (`document/wing_structures.rs`)
//! for names, folders, materials and bills of materials.

use serde::{Deserialize, Serialize};

use super::built::Grain;
use super::parts::{SourceUse, StructureOutput};
use crate::features::path::CurvePath;
use crate::ids::{BodyUid, FeatureUid};

/// What a body of the structure is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartKind {
    Rib,
    Spar,
    /// Ribs and spars that touch, one solid.
    Joined,
    /// Leading or trailing edge stock.
    Edge,
    /// Sheeting or a hollow shell.
    Skin,
    /// A joiner, a sleeve or a pin.
    Joint,
    /// An aileron or a flap.
    Control,
    /// A leaf or the pin of a hinge.
    Hinge,
}

impl PartKind {
    /// It moves against the rest or comes off it: never made one with what
    /// it touches.
    pub fn apart(self) -> bool {
        matches!(self, Self::Joint | Self::Control | Self::Hinge)
    }
}

/// What a body is made from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StockForm {
    /// A sheet of `thickness`.
    Sheet,
    /// A strip or a bar, `width` by `height`.
    Bar,
    /// A round rod of `diameter`.
    Rod,
    /// A round tube of `diameter` and `wall`.
    Tube,
    /// `width` by `height` and `wall`.
    RectangularTube,
    /// A block that the part is shaped from, `width` by `height`.
    Block,
    /// A hollow part that is printed or laid up.
    Shell,
    /// A bought or machined part.
    Hardware,
}

/// On which side of the airplane a body is, seen from its seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartSide {
    /// On the root's plane, or on both sides of it.
    #[default]
    Both,
    Left,
    Right,
}

/// The stock a body is made from, mm and radians; what it does not have is
/// left out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StockRecord {
    pub form: StockForm,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thickness: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diameter: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall: Option<f64>,
    /// Along it, between the middles of its ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<f64>,
    /// How far the cuts at its two ends lean from square.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_angles: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grain: Option<Grain>,
    /// Two parallel plane faces and an edge square to them: it can be cut
    /// from a sheet by its outline.
    #[serde(default)]
    pub flat: bool,
}

impl StockRecord {
    pub fn new(form: StockForm) -> Self {
        Self {
            form,
            thickness: None,
            width: None,
            height: None,
            diameter: None,
            wall: None,
            length: None,
            end_angles: None,
            grain: None,
            flat: false,
        }
    }
}

/// A body of the structure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StructurePart {
    pub body: BodyUid,
    pub kind: PartKind,
    /// The rib's key (`r1:p1.3`) or the spar's id, a panel's behind it for
    /// one body of several (`s1:p2`); `:m` on the mirrored half. Of a joined
    /// solid the first of its parts'.
    pub key: String,
    /// The name the definition gives it.
    pub name: String,
    /// The id of the material the definition gives it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    /// A rib's, mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thickness: Option<f64>,
    /// The number of the panel it is in; none for a rib at an end and for
    /// what goes through several.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel: Option<u32>,
    /// On the mirrored half.
    #[serde(default)]
    pub mirrored: bool,
    #[serde(default)]
    pub side: PartSide,
    /// Which of the pieces that the wing comes apart into it belongs to.
    #[serde(default)]
    pub section: u32,
    /// None for a joined solid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stock: Option<StockRecord>,
}

/// The points of a spar's own path as it was evaluated.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PathRecord {
    pub path: CurvePath,
    /// In the wing's coordinates, from its start.
    pub points: Vec<[f64; 3]>,
}

/// The structure's bodies and what it does to the wing's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WingStructureRecord {
    /// The wing.
    pub source: FeatureUid,
    pub source_use: SourceUse,
    pub output: StructureOutput,
    /// In the order of the ribs from the root, then the spars.
    pub parts: Vec<StructurePart>,
    /// The spars' own paths, for the query that works the structure out
    /// again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<PathRecord>,
}

/// What a body is to a structure that stands in the place of its wing
/// (`document/wing_structures.rs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WingMark {
    /// The same text for the wing's bodies and the structure's, another one
    /// for each other wing and each other placement of this one.
    pub wing: String,
    /// The wing, which is only a reference; else a body of the structure.
    pub reference: bool,
}

impl WingStructureRecord {
    pub fn part(&self, body: BodyUid) -> Option<&StructurePart> {
        self.parts.iter().find(|part| part.body == body)
    }
}
