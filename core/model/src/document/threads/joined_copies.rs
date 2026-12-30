// SPDX-License-Identifier: MIT
//! The copies of a straight cosmetic thread on a part of its face
//! (mitcad#7425), and of a tapering one whose original is gone (mitcad#7638).
//! The part is measured from an end of the face, and that end of the copy, or
//! of the original before it was copied, may be gone: a join or an Extrude
//! closed it, a cut took it, or the thread's own undercut (mitcad#7427). So the copy's thread is measured on the face it was cut
//! into, as long as that was then, and taken from there by what the wall's
//! history tells ([`BodyHistory::ways`]): the moves, scales, joins and copiers
//! since. What is left of the copy at the marker tells only how much of the
//! thread is gone (`ThreadsLocal::thread_json_from`).
//!
//! [`BodyHistory::ways`]: crate::body_history::BodyHistory::ways

use super::{
    Came, CopyTrail, CutWall, NEAR, ThreadOf, ThreadsLocal, carried, chamfer_depth, copy_as_built,
    cut_wall, find_face, has_face, made_on_copy, places_on,
};
use crate::body_history::{BodyStretch, WallsBefore, Way};
use crate::copied_faces::copied;
use crate::document::{CopiedHole, Document};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{Axis, Cylinder, Kernel};
use crate::topo::FaceName;

/// The face a thread was cut into, as it was before that.
struct Uncut {
    cylinder: Cylinder,
    /// Measured on what the thread left of it: the width of the thread's
    /// groove at the end its part is measured from, 0 without one. None where
    /// the face was kept as it was.
    groove: Option<f64>,
}

/// Where the thread of a copy was cut ([`Document::cut_into`]).
pub(super) struct CutInto<'f, 'c> {
    /// The feature that cut it: the thread's, or the pattern or mirror that
    /// cut it anew into the copy it built.
    pub by: FeatureUid,
    /// The face it was cut into.
    pub face: &'f FaceName,
    /// The copiers since, which took the finished face along, outermost first.
    pub along: &'c CopyTrail,
    /// Those that built the face, likewise.
    pub anew: &'c CopyTrail,
}

impl<K: Kernel> Document<K> {
    /// Where the thread `of` of the copy `copy` of its face `original` through
    /// `copies` was cut.
    pub(super) fn cut_into<'f, 'c>(
        &self,
        of: &ThreadOf<'_>,
        (copy, original): (&'f FaceName, &'f FaceName),
        copies: &'c CopyTrail,
    ) -> Option<CutInto<'f, 'c>> {
        let history = self.body_history(&of.steps);
        // A pattern or mirror of features cut the thread anew into the copy
        // it built; the copiers after those took the finished face along.
        let anew = copies
            .iter()
            .rev()
            .take_while(|(copier, _)| history.copies_features(*copier))
            .count();
        let (along, anew) = copies.split_at(copies.len() - anew);
        let (by, face) = match anew.first() {
            None => (of.by, original),
            Some((copier, _)) => {
                let mut built = std::iter::successors(Some(copy), |face| copied(face));
                (*copier, built.nth(along.len())?)
            }
        };
        Some(CutInto {
            by,
            face,
            along,
            anew,
        })
    }

    /// The thread `sized` of the copy `copy` on `body`, a copy of the face
    /// `original` of the thread `of` through `copies`, set to be measured on
    /// the face it was cut into: once for each way that face came to `body`
    /// and what is left of the copy lies along. Nothing where the history
    /// does not tell it, or a feature moved or resized the copy on its body
    /// since; it is then measured on what is there.
    pub(super) fn copies_as_cut<'a>(
        &self,
        (of, sized): (&ThreadOf<'a>, &ThreadOf<'a>),
        body: BodyUid,
        (copy, original): (&FaceName, &FaceName),
        copies: &CopyTrail,
        before: &WallsBefore,
    ) -> Vec<ThreadOf<'a>> {
        let history = self.body_history(&of.steps);
        let Some(CutInto {
            by,
            face,
            along,
            anew,
        }) = self.cut_into(of, (copy, original), copies)
        else {
            return Vec::new();
        };
        // What is left of the copy.
        let kernel = self.kernel();
        let left = self.body_shape(body).and_then(|shape| {
            let found = find_face(kernel, shape, history.cut_walls_on(body), copy)?;
            kernel.face_cylinder(shape, &found).ok()
        });
        let there = |way: &Way| {
            let moved = way.moved?;
            let uncut = if anew.is_empty() {
                Uncut {
                    cylinder: self.face_threaded(of, way.body, face)?.1?,
                    groove: None,
                }
            } else {
                self.built_uncut(of, (by, way.body), face, (anew, original))?
            };
            // How much larger the copiers made the copy than that face, and
            // the scales of its bodies besides.
            let was = uncut.cylinder;
            let axis = || Some(was.axis.direction);
            let (across, length) = self.copied_whole(along).stretch(axis)?;
            let stretch = if way.scaled {
                let (all_across, all_along) = CopiedHole::moved_whole(moved).stretch(axis)?;
                BodyStretch {
                    across: all_across / across,
                    along: all_along / length,
                }
            } else {
                BodyStretch::NONE
            };
            let cylinder = Cylinder {
                radius: was.radius * across,
                length: was.length * length,
                ..was
            };
            let now = Cylinder {
                radius: cylinder.radius * stretch.across,
                ..carried(&cylinder, &moved)?
            };
            if left.is_some_and(|left| places_on(&now, &left).is_none()) {
                return None;
            }
            // What is left of a face shows its groove: the thread starts past
            // the one at its end, and stops at the other.
            let (part, undercut) = match uncut.groove {
                None => (sized.part, sized.undercut),
                Some(width) => {
                    let width = width * length;
                    let part = sized.part;
                    let past =
                        part.map(|(long, offset, high)| (long - width, offset + width, high));
                    (past, None)
                }
            };
            // Which end a tapering one starts at, its part's too, shows on
            // its cone as it was cut (mitcad#7638).
            let high = of
                .tapers
                .then(|| self.cone_starts_high(of, (by, way.body), face, was.axis.direction))
                .flatten();
            let part = part.map(|(long, offset, from)| (long, offset, high.unwrap_or(from)));
            Some(ThreadOf {
                part,
                undercut,
                wall: Some(CutWall {
                    cylinder,
                    high: high.unwrap_or(of.starts_high),
                    by,
                }),
                stretched: Some(stretch),
                came: Some(Came {
                    from: way.body,
                    moved: Some(moved),
                }),
                ..sized.clone()
            })
        };
        let ways = history.ways(by, body, along, face, before);
        ways.iter().filter_map(there).collect()
    }

    /// The face `face` that the pattern or mirror `by` built on `body` and
    /// cut the thread `of` into anew, `copies` of the thread's `original`:
    /// as the pattern kept it, else what the thread left of it, longer by
    /// the end chamfers and by the groove at the end its part is measured
    /// from.
    fn built_uncut(
        &self,
        of: &ThreadOf<'_>,
        (by, body): (FeatureUid, BodyUid),
        face: &FaceName,
        (copies, original): (&CopyTrail, &FaceName),
    ) -> Option<Uncut> {
        if let Some(cylinder) = cut_wall(self, body, face) {
            return Some(Uncut {
                cylinder,
                groove: None,
            });
        }
        if of.tapers {
            // (Its cone took what the ends would be measured on.)
            return None;
        }
        let kernel = self.kernel();
        let shape = self.body_after(by, body)?;
        let walls = self.body_history(&of.steps).cut_walls_on(body);
        let found = find_face(kernel, shape, walls, face)?;
        let left = kernel.face_cylinder(shape, &found).ok()?;
        let built = copy_as_built(self, of, copies, original)?;
        let data = built.data.as_ref()?;
        let chamfer = |role: &str| {
            let made = made_on_copy(of.by, role, face);
            built
                .chamfer
                .filter(|_| made.iter().any(|name| has_face(kernel, shape, name)))
                .map_or(0.0, |chamfer| chamfer_depth(&built, data, &left, chamfer))
        };
        let (mut low, mut high) = (
            chamfer("thread_chamfer_low"),
            chamfer("thread_chamfer_high"),
        );
        let mut groove = 0.0;
        if let Some((_, offset, from_high)) = built.part
            && offset <= NEAR
            && let Some(undercut) = built.undercut
        {
            let (at, end) = if from_high {
                (undercut.ends.1, &mut high)
            } else {
                (undercut.ends.0, &mut low)
            };
            if at {
                // (The groove took a chamfer there with it.)
                groove = undercut.width(data, left.internal)?;
                *end = groove;
            }
        }
        let axis = &left.axis;
        Some(Uncut {
            cylinder: Cylinder {
                axis: Axis {
                    origin: mitcad_vec3::add_scaled(axis.origin, axis.direction, -low),
                    ..*axis
                },
                length: left.length + low + high,
                ..left
            },
            groove: Some(groove),
        })
    }
}
