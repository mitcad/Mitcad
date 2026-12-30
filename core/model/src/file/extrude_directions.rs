// SPDX-License-Identifier: MIT
//! Which way the one-sided extrusions up to an object of an older design go
//! (mitcad#7491), settled once, when the design is read.
//!
//! Before MitCad 0.97 such an extrusion went toward the object moved by its
//! offset; since then it goes toward the object where it lies itself
//! (mitcad#6978). The two differ where the extrusion is set to go away from
//! the object and its offset is longer than the way back: it used to go on
//! away from the object and end the rest of the offset ahead. A body face's
//! own sweep went the way it was set to go, wherever its object lay, and so
//! ended there too (mitcad#6987, mitcad#7495). So that an older design opens
//! as it was, its extrusions are marked
//! ([`ExtrudeDef::direction_by_offset`]), and the mark stays through edits
//! and saves. The file lists the marked ones at its top level ([`FIELD`]),
//! apart from the features, so that a MitCad without the list still opens
//! the design. A file with the list, an empty one too, says all; one without
//! it is read so:
//!
//! - **Saved last by a MitCad before 0.97** ([`DesignStatistics`]): every
//!   extrusion up to an object with an offset is marked.
//! - **By a later one, or not known** (`mitcad-cli` and the MCP server write
//!   no statistics): an extrusion can be of either time, so it goes the way
//!   every new one does, unless a sketch placed on its end tells that it
//!   ended the older way ([`ended_by_offset`]; of profiles only: where a
//!   body's face lay the file does not tell).
//!
//! So every save of a design with an extrusion whose offset had a say writes
//! the list, an empty one too ([`written`]): without it a new extrusion could
//! be taken for an older one, by the stamp, or by a sketch on its end, which
//! keeps where the end lay when it was placed there and not where a later
//! change of the offset put it.
//!
//! **A stale stamp.** A program that writes no statistics keeps those of the
//! application's last save. Where the file has a field that no program
//! before 0.97 wrote ([`LATER_FIELDS`]), its time is not known.

use std::collections::BTreeSet;
use std::sync::Arc;

use mitcad_vec3::{dot, norm, sub};
use serde_json::Value;

use super::DesignStatistics;
use crate::document::DocState;
use crate::features::{ExtrudeDef, FeatureDef, FeatureEntry, SketchDef, SketchPlane, Start};
use crate::ids::FeatureUid;
use crate::profile::SketchFrame;

/// The file's field that lists the marked extrusions.
pub(super) const FIELD: &str = "directions_by_offset";
/// The first version (major, minor) whose extrusions go toward the object
/// itself.
const OBJECT_SINCE: (u64, u64) = (0, 97);
/// The day (UTC) that came to the development branch.
const OBJECT_DAY: &str = "2026-12-26";
/// The file's fields that no program before 0.97 wrote.
const LATER_FIELDS: [&str; 8] = [
    "flow",
    "loudspeakers",
    "marker_before_entry",
    "modeled_threads",
    "next_component",
    "next_parameter",
    "nozzle_assignments",
    "timeline_entries",
];
/// How far apart two heights are different ones (mm).
const APART: f64 = 1e-6;

/// What a file tells about its extrusions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Saved {
    /// It lists those that go by their offset.
    Listed,
    /// A program saved it that let every one go so.
    Before,
    /// Neither.
    Unknown,
}

/// What the design file's object `value` tells.
pub(super) fn saved(value: &Value, statistics: Option<&DesignStatistics>) -> Saved {
    if value.get(FIELD).is_some() {
        Saved::Listed
    } else if statistics.is_some_and(|s| s.saved_before(OBJECT_SINCE, OBJECT_DAY))
        && LATER_FIELDS.iter().all(|key| value.get(key).is_none())
    {
        Saved::Before
    } else {
        Saved::Unknown
    }
}

/// Marks the extrusions the file listed, `listed`.
pub(super) fn take(entries: &mut [Arc<FeatureEntry>], listed: &BTreeSet<FeatureUid>) {
    for entry in entries.iter_mut().filter(|e| listed.contains(&e.uid)) {
        mark(entry);
    }
}

fn mark(entry: &mut Arc<FeatureEntry>) {
    if matches!(entry.def, FeatureDef::Extrude(_))
        && let FeatureDef::Extrude(extrude) = &mut Arc::make_mut(entry).def
    {
        extrude.direction_by_offset = Some(true);
    }
}

/// Marks the extrusions of a design read from a file that does not list
/// them (module docs).
pub(super) fn settle(state: &mut DocState, saved: Saved) {
    if saved == Saved::Listed {
        return;
    }
    let marked: Vec<usize> = (0..state.features.len())
        .filter(|&at| match &state.features[at].def {
            FeatureDef::Extrude(extrude) => {
                extrude.directing_offset().is_some()
                    && (saved == Saved::Before || ended_by_offset(state, at, extrude))
            }
            _ => false,
        })
        .collect();
    for at in marked {
        mark(&mut state.features[at]);
    }
}

/// The extrusions a file lists: those marked, an empty list where none is
/// but one could be taken for an older one without it (module docs); None,
/// no list, in a design without such extrusions.
pub(super) fn written(state: &DocState) -> Option<Vec<FeatureUid>> {
    let extrusions = || {
        state.features.iter().filter_map(|f| match &f.def {
            FeatureDef::Extrude(extrude) => Some((f.uid, extrude)),
            _ => None,
        })
    };
    let marked: Vec<FeatureUid> = extrusions()
        .filter(|(_, extrude)| extrude.direction_by_offset == Some(true))
        .map(|(uid, _)| uid)
        .collect();
    let listed = !marked.is_empty() || extrusions().any(|(_, e)| e.directing_offset().is_some());
    listed.then_some(marked)
}

/// Whether the extrusion `extrude`, the feature at `at`, once ended the way
/// only an older MitCad made it: a sketch on its end face keeps where that
/// face lay when it was placed there (mitcad#2409). Going toward the object
/// itself, an extrusion is at least as long as its positive offset; one that
/// ended less than the offset ahead of its start, the way it is set to go,
/// left the object behind.
fn ended_by_offset(state: &DocState, at: usize, extrude: &ExtrudeDef) -> bool {
    let value = |id| state.parameters.value(id);
    let Some(offset) = extrude.directing_offset().and_then(|id| value(*id)) else {
        return false;
    };
    let Some(frame) = extrude
        .profiles
        .first()
        .filter(|profile| profile.link.is_none())
        .and_then(|profile| state.entry(profile.sketch))
        .and_then(|entry| match &entry.def {
            FeatureDef::Sketch(sketch) => stored_frame(sketch),
            _ => None,
        })
    else {
        return false;
    };
    let start = match &extrude.start {
        Start::ProfilePlane => Some(0.0),
        Start::Offset { offset } => value(*offset),
        Start::Object { .. } => None,
    };
    let Some(start) = start else {
        return false;
    };
    // The way it is set to go, along the sketch normal.
    let normal = frame.normal();
    let along = extrude.direction.map_or(1.0, |d| dot(d, normal));
    let way = if (along < 0.0) == extrude.flip {
        1.0
    } else {
        -1.0
    };
    let uid = state.features[at].uid;
    state.features[at + 1..]
        .iter()
        // The face lies where the extrusion put it until something may move
        // it.
        .take_while(|entry| leaves_faces(&entry.def))
        .filter_map(|entry| match &entry.def {
            FeatureDef::Sketch(sketch) => end_frame(sketch, uid),
            _ => None,
        })
        .filter(|end| {
            let normal_there = end.normal();
            (dot(normal_there, normal).abs() - norm(normal_there) * norm(normal)).abs() <= 1e-9
        })
        .any(|end| {
            let ahead = way * dot(sub(end.origin, frame.origin), normal) - way * start;
            ahead > APART && ahead < offset - APART
        })
}

/// Where a sketch's own frame lies, where the file tells without building
/// anything: on an origin plane, or on a face as it lay when the sketch was
/// placed on it.
fn stored_frame(sketch: &SketchDef) -> Option<SketchFrame> {
    if sketch.plane_link.is_some() || sketch.placement.is_some() {
        return None;
    }
    let plane = match &sketch.plane {
        SketchPlane::Face { placed, .. } => **placed.as_ref()?,
        plane => plane.origin_frame()?,
    };
    Some(match &sketch.frame {
        Some(own) => own.apply(&plane),
        None => plane,
    })
}

/// Where the end face of extrusion `uid` lay when the sketch was placed on
/// it.
fn end_frame(sketch: &SketchDef, uid: FeatureUid) -> Option<SketchFrame> {
    match &sketch.plane {
        SketchPlane::Face {
            face,
            placed: Some(placed),
            ..
        } if sketch.plane_link.is_none() && face.feature == uid && face.role == "end" => {
            Some(**placed)
        }
        _ => None,
    }
}

/// Whether the feature leaves the planes of its bodies' faces where they
/// are.
fn leaves_faces(def: &FeatureDef) -> bool {
    matches!(
        def,
        FeatureDef::Sketch(_)
            | FeatureDef::Extrude(_)
            | FeatureDef::Revolve(_)
            | FeatureDef::Hole(_)
            | FeatureDef::Thread(_)
            | FeatureDef::Fillet(_)
            | FeatureDef::Chamfer(_)
            | FeatureDef::RectangularPattern(_)
            | FeatureDef::CircularPattern(_)
            | FeatureDef::Mirror(_)
            | FeatureDef::ConstructionPlane(_)
            | FeatureDef::ConstructionAxis(_)
            | FeatureDef::ConstructionPoint(_)
    )
}
