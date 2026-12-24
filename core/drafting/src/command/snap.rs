// SPDX-License-Identifier: MIT
//! Object snap overrides typed at a point prompt (mitcad#4735): `END`,
//! `MID`, `CEN`, … for the next point only, and the point modifiers
//! `FROM` (a base point and an offset from it) and `M2P` (the middle of
//! two points), which the command line works out itself.

use serde::{Deserialize, Serialize};

/// A snap typed for the next point only: the view snaps the next click to
/// it alone (the snaps themselves: mitcad#4738).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapOverride {
    Endpoint,
    Midpoint,
    Intersection,
    ApparentIntersection,
    Extension,
    Center,
    Quadrant,
    Tangent,
    Perpendicular,
    Parallel,
    Node,
    Insertion,
    Nearest,
    /// The origin of the user coordinate system, or the world's
    /// (mitcad#5932).
    Origin,
    /// No snap for the next point.
    None,
    /// A temporary tracking point: the next point is tracked from it.
    Tracking,
}

/// What is typed for each snap override: its short name first (as the
/// prompt shows it), then other names.
const SNAP_NAMES: [(SnapOverride, &[&str]); 16] = [
    (SnapOverride::Endpoint, &["end", "endpoint"]),
    (SnapOverride::Midpoint, &["mid", "midpoint"]),
    (SnapOverride::Intersection, &["int", "intersection"]),
    (SnapOverride::ApparentIntersection, &["app", "apparent"]),
    (SnapOverride::Extension, &["ext", "extension"]),
    (SnapOverride::Center, &["cen", "center", "centre"]),
    (SnapOverride::Quadrant, &["qua", "quadrant"]),
    (SnapOverride::Tangent, &["tan", "tangent"]),
    (SnapOverride::Perpendicular, &["per", "perpendicular"]),
    (SnapOverride::Parallel, &["par", "parallel"]),
    (SnapOverride::Node, &["nod", "node"]),
    (SnapOverride::Insertion, &["ins", "insertion"]),
    (SnapOverride::Nearest, &["nea", "nearest"]),
    (SnapOverride::Origin, &["ori", "origin"]),
    (SnapOverride::None, &["non", "none"]),
    (SnapOverride::Tracking, &["tt", "tk", "tracking"]),
];

impl SnapOverride {
    /// The snap override typed, in any case; None for anything else.
    pub fn typed(text: &str) -> Option<SnapOverride> {
        let key = text.trim().to_lowercase();
        SNAP_NAMES
            .iter()
            .find(|(_, names)| names.contains(&key.as_str()))
            .map(|(snap, _)| *snap)
    }

    /// Its short name as the prompt shows it (`END`).
    pub fn short_name(self) -> String {
        SNAP_NAMES
            .iter()
            .find(|(snap, _)| *snap == self)
            .map_or_else(String::new, |(_, names)| names[0].to_uppercase())
    }

    /// Every snap override.
    pub fn all() -> impl Iterator<Item = SnapOverride> {
        SNAP_NAMES.iter().map(|(snap, _)| *snap)
    }
}

/// A point worked out from other points, typed at a point prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PointModifier {
    /// `FROM`: a base point, then an offset from it (`@dx,dy`).
    From,
    /// `M2P`: the middle of two points.
    MidBetween,
}

impl PointModifier {
    /// The point modifier typed, in any case; None for anything else.
    pub fn typed(text: &str) -> Option<PointModifier> {
        match text.trim().to_lowercase().as_str() {
            "from" | "fro" => Some(PointModifier::From),
            "m2p" | "mtp" => Some(PointModifier::MidBetween),
            _ => None,
        }
    }
}
