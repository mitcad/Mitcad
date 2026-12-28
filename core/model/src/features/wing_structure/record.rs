// SPDX-License-Identifier: MIT
//! What an evaluated Wing Structure tells of its bodies (mitcad#7196): each
//! one's part of the structure, the name, material and thickness the
//! definition gives it. The document reads it (`document/wing_structures.rs`)
//! for names, folders, materials and bills of materials.

use serde::{Deserialize, Serialize};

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
