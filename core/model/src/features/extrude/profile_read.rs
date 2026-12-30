// SPDX-License-Identifier: MIT
//! What an extrusion reads of its sketch (mitcad#6080): the regions its
//! profiles find and the sketch's frame, not the sketch as a whole. A sketch
//! often holds the profiles of several extrusions (the texts of a design's
//! plates, each raised by its own extrusion): a change of one text then
//! leaves the extrusions of the others, and every feature after them, with
//! the results they have.
//!
//! It also reads which of the sketch's linked projections do not follow
//! their sources. A projection whose source is gone keeps its last geometry,
//! so its regions stay the same while what they stand for is lost: the
//! extrusion and the features after it are evaluated again then, and their
//! errors lead back through the sketch to the lost projection.

use super::{EvalContext, FeatureUid, Kernel, ProfileRef, ProfileRegion, RegionKey, SketchOutput};
use crate::fingerprint::Fingerprint;
use crate::recompute::{Read, Version};
use crate::sketch::project::ProjectionFollow;

/// The regions of a sketch an evaluation took
/// ([`crate::recompute::Read::Profiles`]).
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileRead {
    pub(crate) sketch: FeatureUid,
    /// The references' region keys, in the feature's order.
    pub(crate) regions: Vec<RegionKey>,
    /// The sketch's version the regions were taken of: a sketch of that
    /// version gives the same ones without looking.
    pub(crate) version: Version,
    /// The fingerprint of what they found ([`found_key`]).
    pub(crate) key: u128,
}

impl ProfileRead {
    /// Whether the references find the same in the sketch as it is now.
    pub(crate) fn holds(&self, version: Version, sketch: &SketchOutput) -> bool {
        version == self.version || self.key_in(sketch) == Some(self.key)
    }

    /// The key of what the references find in `sketch`; None where one finds
    /// nothing, or its region under another key.
    pub(crate) fn key_in(&self, sketch: &SketchOutput) -> Option<u128> {
        let profiles: Vec<ProfileRef> = self
            .regions
            .iter()
            .map(|region| ProfileRef::new(self.sketch, region.clone()))
            .collect();
        let (regions, warnings) = super::found_regions(sketch, &profiles, "").ok()?;
        if !warnings.is_empty() {
            return None;
        }
        found_key(sketch, &regions)
    }

    /// Whether the same linked projections of two evaluations of a sketch do
    /// not follow their sources, in the same way ([`found_key`]).
    pub(crate) fn follow_alike(a: &SketchOutput, b: &SketchOutput) -> bool {
        let of = |f: &ProjectionFollow| (f.projection, f.lost, f.kept, f.unfollowed.clone());
        staying(a).map(of).eq(staying(b).map(of))
    }

    /// Writes the read to a result's version: what was found, not the
    /// sketch's version, so that the result keeps its own while the sketch
    /// changes elsewhere.
    pub(crate) fn fingerprint(&self, fingerprint: &mut Fingerprint) {
        fingerprint.u64(self.sketch.0).u128(self.key);
    }
}

/// The linked projections of a sketch that do not follow their sources. (One
/// that follows another edge in its source's place follows.)
fn staying(sketch: &SketchOutput) -> impl Iterator<Item = &ProjectionFollow> {
    let stays = |f: &&ProjectionFollow| f.lost || f.kept || !f.unfollowed.is_empty();
    sketch.follow.iter().filter(stays)
}

/// The fingerprint of all an extrusion takes of a sketch on a plane: its
/// frame, the regions found, with their keys and curves, and the linked
/// projections that do not follow their sources, with how. None for a
/// sketch on a curved face, whose extrusion reads the face's development
/// too.
fn found_key(sketch: &SketchOutput, regions: &[ProfileRegion]) -> Option<u128> {
    if sketch.developed.is_some() {
        return None;
    }
    let mut key = Fingerprint::new("profiles");
    let frame = &sketch.frame;
    for v in [frame.origin, frame.x_axis, frame.y_axis].iter().flatten() {
        key.f64(*v);
    }
    key.u64(regions.len() as u64);
    for region in regions {
        key.str(&region.key.to_string())
            .u64(region.loops.len() as u64);
        for l in &region.loops {
            key.u64(l.segments.len() as u64);
            for segment in &l.segments {
                key.str(&segment.key.to_string());
                key.data(&serde_json::to_vec(&segment.geometry).ok()?);
            }
        }
    }
    key.u64(staying(sketch).count() as u64);
    for follow in staying(sketch) {
        key.u64(follow.projection as u64)
            .u8(u8::from(follow.lost))
            .u8(u8::from(follow.kept))
            .u64(follow.unfollowed.len() as u64);
        for entity in &follow.unfollowed {
            key.u64(u64::from(entity.0));
        }
    }
    Some(key.finish())
}

/// Takes the read of the whole sketch that finding the `profiles` made (the
/// only one from `before` on) as one of the `regions` they found. Left as it
/// is for profiles of another component's sketch, whose placement was read
/// too, and for a sketch on a curved face. (Not for references found under
/// other keys either: their warning is the sketch's as it is.)
pub(in crate::features) fn narrow<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    before: usize,
    profiles: &[ProfileRef],
    sketch: &SketchOutput,
    regions: &[ProfileRegion],
) {
    let [Read::Sketch(uid, Some(version))] = ctx.reads[before..] else {
        return;
    };
    if profiles.iter().any(|p| p.link.is_some() || p.sketch != uid) {
        return;
    }
    let Some(key) = found_key(sketch, regions) else {
        return;
    };
    ctx.reads[before] = Read::Profiles(Box::new(ProfileRead {
        sketch: uid,
        regions: profiles.iter().map(|p| p.region.clone()).collect(),
        version,
        key,
    }));
}
