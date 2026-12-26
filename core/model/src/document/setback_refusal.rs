// SPDX-License-Identifier: MIT
//! Setback Corners of a Fillet or a Chamfer (mitcad#3952) as commands take
//! them (mitcad#4000):
//!
//! - **Refused with nothing changed.** A creation or an edit of a fillet or
//!   chamfer whose definition lists `setbacks` is refused when the feature
//!   then fails at a listed corner: a setback too small for the roundings'
//!   or bevels' reach, longer than an edge or a rounding at the corner, a
//!   pair at an edge's two ends that leaves none of it between them, a
//!   vertex that is no corner the feature sets back, a corner patch that
//!   cannot be built or fails its checks. The geometry places each of these
//!   at the listed vertex (and the edge where one is involved); the refusal
//!   carries the failure's words and places, so that the vertex and the
//!   edge are painted. A failure elsewhere (an unlisted corner, an edge the
//!   fillet cannot round) fails the feature as before.
//! - **Every body's corners.** The preview's corners carry the body they
//!   are on, and a preview of several features (a fillet on each body of
//!   the picks, mitcad#3829) reports the corners of all of them, so that a
//!   panel row on any body starts at its corner's worked-out distance.

use super::{DocState, ModelError, invalid};
use crate::features::FeatureDef;
use crate::ids::{BodyUid, FeatureUid};
use crate::notice::{FeatureError, NoticePlace};
use crate::recompute::{FeatureStatus, Recomputed};
use crate::topo::VertexName;

/// A corner a fillet or chamfer sets back, with the setback it works out
/// there and the body it is on (mitcad#3952, mitcad#4000). Written
/// `{"body": "F2.b0", "vertex": "V{…}", "distance": 4.5}`.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct SetbackCorner {
    pub body: BodyUid,
    pub vertex: VertexName,
    pub distance: f64,
}

/// The body a fillet or chamfer rounds or bevels and the vertices its
/// Setback Corners list; None for other features.
fn listed_setbacks(def: &FeatureDef) -> Option<(BodyUid, Vec<&VertexName>)> {
    match def {
        FeatureDef::Fillet(fillet) => Some((
            fillet.body,
            fillet.setbacks.iter().map(|s| &s.vertex).collect(),
        )),
        FeatureDef::Chamfer(chamfer) => Some((
            chamfer.body,
            chamfer.setbacks.iter().map(|s| &s.vertex).collect(),
        )),
        _ => None,
    }
}

/// The corners feature `uid` sets back as computed in `result`, each with
/// its body; None when it reported none (another feature, a corner type
/// that sets none back).
pub(super) fn setback_corners_of<S>(
    state: &DocState,
    result: &Recomputed<S>,
    uid: FeatureUid,
) -> Option<Vec<SetbackCorner>> {
    let corners = result
        .result(uid)?
        .output
        .as_ref()?
        .setback_corners
        .as_ref()?;
    let (body, _) = listed_setbacks(&state.entry(uid)?.def)?;
    Some(
        corners
            .iter()
            .map(|corner| SetbackCorner {
                body,
                vertex: corner.vertex.clone(),
                distance: corner.distance,
            })
            .collect(),
    )
}

/// Whether a failure is about one of `listed`: one of its places is a
/// listed vertex.
fn about_listed(failure: &str, listed: &[&VertexName]) -> bool {
    FeatureError::from_text(failure).places.iter().any(|place| {
        matches!(place, NoticePlace::Vertex { .. })
            && place
                .name()
                .and_then(|name| name.parse::<VertexName>().ok())
                .is_some_and(|vertex| listed.contains(&&vertex))
    })
}

/// A command that made or changed feature `uid` refused when the feature
/// lists Setback Corners and fails at one of them in `result`
/// (mitcad#4000): the failure's words and places, the design unchanged.
#[doc(hidden)]
pub fn refuse_failed_setbacks<S>(
    state: &DocState,
    result: &Recomputed<S>,
    uid: FeatureUid,
) -> Result<(), ModelError> {
    let Some((_, listed)) = state.entry(uid).and_then(|e| listed_setbacks(&e.def)) else {
        return Ok(());
    };
    if listed.is_empty() {
        return Ok(());
    }
    match result.result(uid).map(|r| &r.status) {
        Some(FeatureStatus::Failed(failure)) if about_listed(failure, &listed) => {
            Err(invalid(failure.clone()))
        }
        _ => Ok(()),
    }
}

/// Whether a definition is a fillet or chamfer that lists Setback Corners:
/// its creation or edit is checked by [`refuse_failed_setbacks`].
#[doc(hidden)]
pub fn lists_setbacks<P>(def: &crate::features::FeatureDef<P>) -> bool {
    match def {
        FeatureDef::Fillet(fillet) => !fillet.setbacks.is_empty(),
        FeatureDef::Chamfer(chamfer) => !chamfer.setbacks.is_empty(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::about_listed;
    use crate::notice::{NoticePlace, placed};
    use crate::topo::VertexName;

    #[test]
    fn a_failure_is_the_setbacks_when_placed_at_a_listed_vertex() {
        let listed: VertexName = "V{F2:a|F2:b|F2:c}".parse().unwrap();
        let other: VertexName = "V{F2:a|F2:b|F2:d}".parse().unwrap();
        let at = |vertex: &VertexName| {
            placed(
                "the setback at a corner is too small",
                NoticePlace::vertex(vertex.to_string()),
                format!("the setback at vertex {vertex} is too small"),
            )
        };
        assert!(about_listed(&at(&listed), &[&listed]));
        // The same vertex with its faces in another order.
        let reordered = at(&listed).replace("F2:a|F2:b|F2:c", "F2:c|F2:a|F2:b");
        assert!(about_listed(&reordered, &[&listed]));
        // Another corner's failure, or one with no place, is not.
        assert!(!about_listed(&at(&other), &[&listed]));
        assert!(!about_listed("the fillet could not be built", &[&listed]));
        let edge = placed(
            "an edge could not be rounded",
            NoticePlace::edge("E{F2:a|F2:b}"),
            "edge E{F2:a|F2:b} could not be rounded",
        );
        assert!(!about_listed(&edge, &[&listed]));
    }
}
