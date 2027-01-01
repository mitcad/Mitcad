// SPDX-License-Identifier: MIT
//! Extrusions of a body face that an older design names by a piece number
//! though the face was whole (W-847), settled once, when the design is read.
//!
//! A join's faces on one plane are made one either by the geometry kernel's
//! own merge, and the face keeps its name, or by the join of faces after it
//! where that merge left them apart: then the pieces have their numbers
//! already, and the one face holds the names of them all (`F2:side(c1)#0`,
//! `F2:side(c1)#1`; after a second such join `#0#0`, `#0#1`, …). A pick stored
//! the first of them. Where the kernel's merge makes that face today, no face
//! has a number, and the stored name finds none.
//!
//! The name alone does not tell such a face from a real piece, which must not
//! be taken for the whole face (mitcad#1794). The first of the names has only
//! zeros, so no other can have been a whole face's; whether one with zeros was
//! is told by the programs that had the design ([`Joined`], W-1010): one that
//! joined the faces itself left no such piece, and one that did not left the
//! pieces faces of their own.
//!
//! - **The joins of features** (Extrude, Revolve, …) make one face of the
//!   pieces since mitcad#1261, before 0.78.
//! - **The union** of a Combine, a pattern, a mirror and the features made of
//!   parts does since mitcad#3825: 0.83 still left them apart, 0.89 did not.
//!
//! So an extrusion is marked ([`ExtrudeDef::whole_profile_face`]) where the
//! design was made and last saved by such programs
//! ([`DesignStatistics::only_since`]); by 0.78 to 0.88, only where nothing but
//! features that do not use the union ([`joins_as_a_feature`]) is between the
//! one that made the face and the extrusion. No other is, nor one of a design
//! whose programs are not known (`mitcad-cli` and the MCP server write no
//! statistics): its piece stays lost, with the message to pick it again.
//!
//! A marked one whose name finds nothing, where the kernel knows that a join
//! made the whole face of such pieces, takes the whole face, with a warning
//! (`EvalContext::whole_face_on`). The mark stays through edits that keep the
//! face, and saves.
//!
//! The file lists the marked ones at its top level ([`FIELD`]), apart from the
//! features, so that a MitCad without the list still opens the design. A file
//! with the list, an empty one too, says all; one without it is an older
//! design. Every save of a design with an extrusion of a face named so writes
//! the list, so that a new one is not taken for an older one.
//!
//! **Limits.** Two things no file tells, so that a real piece `#0` is marked
//! too: that the join of faces was given up in the older program, as the body
//! would not have been valid with it, and that the extrusion was in error
//! already when the design was saved. It finds its piece while that is there;
//! once a join makes the piece part of a larger face it takes that one, with
//! the warning.

use std::collections::BTreeSet;
use std::sync::Arc;

use serde_json::Value;

use super::DesignStatistics;
use crate::document::DocState;
use crate::features::{ExtrudeDef, FeatureDef, FeatureEntry};
use crate::ids::{BodyUid, FeatureUid};

/// The file's field that lists the marked extrusions.
pub(super) const FIELD: &str = "whole_profile_faces";

/// A version (major, minor) whose features' joins make one face of the pieces
/// on a plane, and the day (UTC) from which on it was there.
const FEATURES_SINCE: (u64, u64) = (0, 78);
const FEATURES_DAY: &str = "2026-11-30";
/// The same for the union of a Combine, a pattern and a mirror.
const UNIONS_SINCE: (u64, u64) = (0, 89);
const UNIONS_DAY: &str = "2026-12-12";

/// Which joins left no pieces of a plane apart in every program that had a
/// design.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Joined {
    /// All.
    All,
    /// Those of features; a union can have.
    Features,
}

impl Joined {
    /// None where any can have, or the programs are not known.
    fn by(statistics: Option<&DesignStatistics>) -> Option<Self> {
        let statistics = statistics?;
        if statistics.only_since(UNIONS_SINCE, UNIONS_DAY) {
            Some(Self::All)
        } else if statistics.only_since(FEATURES_SINCE, FEATURES_DAY) {
            Some(Self::Features)
        } else {
            None
        }
    }
}

/// Whether the design file's object `value` lists them.
pub(super) fn listed(value: &Value) -> bool {
    value.get(FIELD).is_some()
}

/// Marks the extrusions the file listed, `listed`.
pub(super) fn take(entries: &mut [Arc<FeatureEntry>], listed: &BTreeSet<FeatureUid>) {
    for entry in entries.iter_mut().filter(|e| listed.contains(&e.uid)) {
        mark(entry);
    }
}

fn mark(entry: &mut Arc<FeatureEntry>) {
    if extrusion(entry).is_some_and(ExtrudeDef::face_named_by_first_piece)
        && let FeatureDef::Extrude(extrude) = &mut Arc::make_mut(entry).def
    {
        extrude.whole_profile_face = Some(true);
    }
}

fn extrusion(entry: &FeatureEntry) -> Option<&ExtrudeDef> {
    match &entry.def {
        FeatureDef::Extrude(extrude) => Some(extrude),
        _ => None,
    }
}

/// Marks the extrusions of a design read from a file without the list whose
/// face was whole by what its `statistics` tell (module docs).
pub(super) fn settle(state: &mut DocState, statistics: Option<&DesignStatistics>) {
    let Some(joined) = Joined::by(statistics) else {
        return;
    };
    let marked: Vec<usize> = (0..state.features.len())
        .filter(|&at| was_whole(&state.features, at, joined))
        .collect();
    for at in marked {
        mark(&mut state.features[at]);
    }
}

/// Whether the profile face of the extrusion at `at`, named by a first piece,
/// can have been no piece: every feature from the one that made the face on
/// joined such pieces.
fn was_whole(features: &[Arc<FeatureEntry>], at: usize, joined: Joined) -> bool {
    let Some(face) = extrusion(&features[at])
        .filter(|extrude| extrude.face_named_by_first_piece())
        .and_then(|extrude| extrude.profile_face.as_ref())
    else {
        return false;
    };
    let Some(made) = features[..at]
        .iter()
        .position(|f| f.uid == face.face.feature)
    else {
        return false;
    };
    joined == Joined::All
        || features[made..at]
            .iter()
            .all(|f| f.suppressed || joins_as_a_feature(&f.def, face.body))
}

/// Whether the feature leaves the body `body` without a use of the union: a
/// list of those that are known to, as any other may use it for its parts.
fn joins_as_a_feature(def: &FeatureDef, body: BodyUid) -> bool {
    match def {
        // (Of other bodies: what it makes of them is not this one.)
        FeatureDef::Combine(combine) => {
            combine.target.is_some_and(|target| target != body)
                && combine.tools.iter().all(|tool| tool.body != body)
        }
        FeatureDef::Sketch(_)
        | FeatureDef::SpatialSketch(_)
        | FeatureDef::ConstructionPlane(_)
        | FeatureDef::ConstructionAxis(_)
        | FeatureDef::ConstructionPoint(_)
        | FeatureDef::CoordinateSystem(_)
        | FeatureDef::ComponentFromBodies(_)
        | FeatureDef::MoveOccurrence(_)
        | FeatureDef::CapturePosition(_)
        | FeatureDef::Joint(_)
        | FeatureDef::AsBuiltJoint(_)
        | FeatureDef::JointOrigin(_)
        | FeatureDef::RigidGroup(_)
        | FeatureDef::RemoveBody(_)
        | FeatureDef::Extrude(_)
        | FeatureDef::Revolve(_)
        | FeatureDef::Sweep(_)
        | FeatureDef::Loft(_)
        | FeatureDef::Hole(_)
        | FeatureDef::Fillet(_)
        | FeatureDef::Chamfer(_)
        | FeatureDef::Shell(_)
        | FeatureDef::Draft(_)
        | FeatureDef::OffsetFace(_)
        | FeatureDef::DeleteFace(_)
        | FeatureDef::ReplaceFace(_)
        | FeatureDef::SplitBody(_)
        | FeatureDef::SplitFace(_)
        | FeatureDef::Move(_)
        | FeatureDef::Align(_)
        | FeatureDef::Box(_)
        | FeatureDef::Cylinder(_)
        | FeatureDef::Sphere(_)
        | FeatureDef::Torus(_) => true,
        _ => false,
    }
}

/// The extrusions a file lists: those marked, an empty list where none is but
/// one could be taken for an older one without it; None, no list, in a design
/// without a face named so.
pub(super) fn written(state: &DocState) -> Option<Vec<FeatureUid>> {
    let named: Vec<(FeatureUid, bool)> = state
        .features
        .iter()
        .filter_map(|entry| Some((entry.uid, extrusion(entry)?)))
        .filter(|(_, extrude)| extrude.face_named_by_first_piece())
        .map(|(uid, extrude)| (uid, extrude.whole_profile_face == Some(true)))
        .collect();
    (!named.is_empty()).then(|| {
        named
            .into_iter()
            .filter_map(|(uid, marked)| marked.then_some(uid))
            .collect()
    })
}
