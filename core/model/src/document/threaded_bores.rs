// SPDX-License-Identifier: MIT
//! The bores of threaded holes as they were before their threads
//! ([`Document::threaded_bores`], mitcad#7246): a modelled thread, a
//! cosmetic tapering one or an undercut takes all or a part of the drilled
//! wall, and the feature that threads it keeps the wall as it measured it
//! ([`ThreadedWall`]): a tapped Hole, a Thread feature on a plain hole or a
//! cut circle, a pattern or mirror that repeats such a Thread
//! (mitcad#7247). CAM finds the holes by them
//! (`core/model-cam/src/document/cam/holes.rs`).
//!
//! The copies of a finished body or face are known by the names of their
//! faces, and the bore of one is the original's where the copier put it. A
//! bore goes with its body: the motions of the Moves, Aligns, Scales and
//! body transfers after it was measured are followed, those of the body a
//! copy was taken from up to the copy, then the copy's own. It goes on to the
//! body that a later feature joined its body to, or split from it, with the
//! motions of each while it was on it (`BodyHistory::ways`, mitcad#7251).
//! A Scale that leaves it round makes it wider and longer (mitcad#7248); one
//! that does not leaves no bore.

use std::collections::{HashMap, HashSet};

use mitcad_vec3::{add_scaled, distance, dot, sub, unit};

use super::Document;
use super::copied_holes::{CopiedHole, carry_placed};
use super::threads::unsplit;
use crate::FeatureStatus;
use crate::body_history::{Copier, WallsBefore};
use crate::copied_faces::{copied, made_by_thread};
use crate::features::FeatureDef;
use crate::features::combine::face_names;
use crate::features::hole::ThreadedWall;
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{Axis, Cylinder, Kernel};
use crate::topo::{FaceName, RoleKey};
use crate::transform::Transform;

/// The bore of a threaded hole as it was measured before the thread took
/// all or a part of it, or that of a copy of the hole.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadedBore {
    /// The Hole or the Thread feature with the thread.
    pub feature: FeatureUid,
    /// The bore's face, a copy's by the copy's name
    /// (`F4:inst1(F2:hole0.wall)`), whether any of it is left or not.
    pub wall: FaceName,
    /// In the coordinates of the body it is on.
    pub cylinder: Cylinder,
    /// The major and the minor diameter of the thread in it, those of a
    /// copy scaled whole or a body scaled after the thread scaled with it.
    pub major: f64,
    pub minor: f64,
}

/// The wall that `face` is, is a piece of or was made of by its thread, as
/// it is named there: `F4:inst1(F2:hole0.wall)` for
/// `F4:inst1(F3:thread(F2:hole0.wall))` and for
/// `F4:thread(F4:inst1(F2:hole0.wall))`. For any other face its own name.
/// Without the numbers of pieces.
pub fn wall_under_thread(face: &FaceName) -> FaceName {
    wall_levels(&unsplit(face)).swap_remove(0)
}

/// [`wall_under_thread`] of `face`, then the wall that one is a copy of, and
/// so on to the original, each as it is named where it is. All but the last
/// are copies.
pub(crate) fn wall_levels(face: &FaceName) -> Vec<FaceName> {
    let wall: &FaceName = match &face.key {
        Some(RoleKey::Face(threaded)) if made_by_thread(face) => threaded,
        _ => face,
    };
    let Some(inner) = copied(wall) else {
        return vec![wall.clone()];
    };
    let mut levels = wall_levels(inner);
    let mut copy = wall.clone();
    copy.key = Some(RoleKey::Face(Box::new(levels[0].clone())));
    levels.insert(0, copy);
    levels
}

/// A wall a feature measured before its thread took all or a part of it.
struct KeptWall<'a> {
    /// The feature that measured it.
    by: FeatureUid,
    /// The Hole or the Thread feature with the thread.
    thread: FeatureUid,
    /// Its name without pieces.
    name: FaceName,
    wall: &'a ThreadedWall,
}

/// `cylinder` moved, mirrored or scaled by `by`, and what that multiplies
/// its diameter by. None where it leaves it not round.
pub(super) fn carried(cylinder: &Cylinder, by: &Transform) -> Option<(Cylinder, f64)> {
    let axis = cylinder.axis;
    let (across, along) = CopiedHole::moved_whole(*by).stretch(|| Some(axis.direction))?;
    let there = Cylinder {
        axis: Axis {
            origin: by.apply_point(axis.origin),
            direction: unit(by.apply_vector(axis.direction))?,
        },
        radius: cylinder.radius * across,
        length: cylinder.length * along,
        internal: cylinder.internal,
    };
    Some((there, across))
}

/// Lengths within this (mm) are the same.
const NEAR: f64 = 1e-6;

/// Where the bore `a` begins and ends along the axis of `b`, when both are of
/// one wall, equally wide and on one axis.
fn span_along(a: &ThreadedBore, b: &ThreadedBore) -> Option<(f64, f64)> {
    let same = unsplit(&a.wall) == unsplit(&b.wall);
    let (a, b) = (&a.cylinder, &b.cylinder);
    let end = add_scaled(a.axis.origin, a.axis.direction, a.length);
    let along = |p| {
        let along = dot(sub(p, b.axis.origin), b.axis.direction);
        let foot = add_scaled(b.axis.origin, b.axis.direction, along);
        (distance(p, foot) < NEAR).then_some(along)
    };
    let (from, to) = (along(a.axis.origin)?, along(end)?);
    (same && (a.radius - b.radius).abs() < NEAR).then_some((from.min(to), from.max(to)))
}

/// Whether the bore `inner` is a part of `whole`: what an earlier thread
/// left of a wall that has two.
fn is_part(inner: &ThreadedBore, whole: &ThreadedBore) -> bool {
    span_along(inner, whole)
        .is_some_and(|(from, to)| from > -NEAR && to < whole.cylinder.length + NEAR)
}

/// Adds a bore, unless it is a part of one that is there. The bores of one
/// thread in a wall that meet end to end are one: a hole through two bodies
/// that were joined (mitcad#7251).
fn add_bore(bores: &mut Vec<ThreadedBore>, mut bore: ThreadedBore) {
    if bores.iter().any(|whole| is_part(&bore, whole)) {
        return;
    }
    while let Some((i, (from, to))) = bores.iter().enumerate().find_map(|(i, other)| {
        let (from, to) = span_along(other, &bore)?;
        let meet = from < bore.cylinder.length + NEAR && to > -NEAR;
        (meet && other.feature == bore.feature).then_some((i, (from, to)))
    }) {
        bores.swap_remove(i);
        let whole = &mut bore.cylinder;
        let start = from.min(0.0);
        whole.axis.origin = add_scaled(whole.axis.origin, whole.axis.direction, start);
        whole.length = to.max(whole.length) - start;
    }
    bores.push(bore);
}

impl<K: Kernel> Document<K> {
    /// The bores of the threaded holes on `body` whose threads took all or a
    /// part of their walls, as they were measured before the threads, where
    /// the body is now, and those of the copies of such holes on it. A hole
    /// may have come from another body that was joined to it. A later feature
    /// may have cut or filled any of them: the caller checks that.
    pub fn threaded_bores(&self, body: BodyUid) -> Vec<ThreadedBore> {
        let Some(shape) = self.body_shape(body) else {
            return Vec::new();
        };
        let kept = self.kept_walls();
        if kept.is_empty() {
            return Vec::new();
        }
        let mut by_name: HashMap<&FaceName, Vec<&KeptWall<'_>>> = HashMap::new();
        for wall in &kept {
            by_name.entry(&wall.name).or_default().push(wall);
        }
        let steps = self.body_steps();
        let history = self.body_history(&steps);
        let read = WallsBefore::default();
        let mut bores: Vec<ThreadedBore> = Vec::new();
        // Takes the walls kept that the copies `copies` on the body, named
        // `name`, are of; whether there is one on the body they came from.
        let mut take = |copies: &[Copier], name: &FaceName, sources: &[&KeptWall<'_>]| {
            let mut found = false;
            for kept in sources {
                if !carry_placed(&self.state, copies, kept.by) {
                    continue;
                }
                let ways = history.ways(kept.by, body, copies, &kept.name, &read);
                for way in ways.iter().filter(|way| way.body == kept.wall.body) {
                    found = true;
                    let there = way
                        .moved
                        .and_then(|by| carried(&kept.wall.cylinder, &by))
                        .zip(self.thread_diameters(kept.thread, kept.wall.scale));
                    let Some(((cylinder, across), (major, minor))) = there else {
                        continue;
                    };
                    let wall = match copies {
                        [] => &kept.wall.wall,
                        _ => name,
                    };
                    // (A wall with two threads as it was before the first.)
                    add_bore(
                        &mut bores,
                        ThreadedBore {
                            feature: kept.thread,
                            wall: wall.clone(),
                            cylinder,
                            major: major * across,
                            minor: minor * across,
                        },
                    );
                }
            }
            found
        };
        let mut seen: HashSet<FaceName> = HashSet::new();
        for name in face_names(self.kernel(), shape).iter().flatten() {
            let Ok(face) = name.parse::<FaceName>() else {
                continue;
            };
            let levels = wall_levels(&unsplit(&face));
            if !seen.insert(levels[0].clone()) {
                continue;
            }
            // By the nearest copy whose wall was measured.
            for (i, wall) in levels.iter().enumerate() {
                let Some(sources) = by_name.get(wall) else {
                    continue;
                };
                let copies: Vec<Copier> = levels[..i]
                    .iter()
                    .map(|wall| (wall.feature, wall.role.clone()))
                    .collect();
                if take(&copies, &levels[0], sources) {
                    break;
                }
            }
        }
        // Those with no face left that names them.
        for own in kept.iter().filter(|kept| kept.wall.body == body) {
            if !seen.contains(&own.name) {
                take(&[], &own.name, &[own]);
            }
        }
        bores
    }

    /// The walls of holes that the features kept as they were before their
    /// threads.
    fn kept_walls(&self) -> Vec<KeptWall<'_>> {
        let mut kept = Vec::new();
        for entry in self.features() {
            if self.status(entry.uid) != Some(&FeatureStatus::Ok) {
                continue;
            }
            let Some(output) = self
                .feature_result(entry.uid)
                .and_then(|result| result.output.as_deref())
            else {
                continue;
            };
            for wall in output.threaded_walls.iter().filter(|w| w.cylinder.internal) {
                let thread = match &entry.def {
                    FeatureDef::Hole(_) | FeatureDef::Thread(_) => Some(entry.uid),
                    _ => wall.thread,
                };
                kept.extend(thread.map(|thread| KeptWall {
                    by: entry.uid,
                    thread,
                    name: unsplit(&wall.wall),
                    wall,
                }));
            }
        }
        kept
    }

    /// The body that `copies`, outermost first, took `body` from, one after
    /// another; `body` itself without any. None where that is not known: a
    /// copy on the body it was taken from, one joined to another body.
    pub(super) fn copied_from(
        &self,
        body: BodyUid,
        copies: &[(FeatureUid, String)],
    ) -> Option<BodyUid> {
        copies.iter().try_fold(body, |body, (copier, _)| {
            if let FeatureDef::Derive(derive) = &self.feature(*copier)?.def {
                return (body.feature == *copier)
                    .then(|| derive.bodies.get(body.index as usize).copied())
                    .flatten();
            }
            let output = self.feature_result(*copier)?.output.as_deref()?;
            output.made_from.get(&body).copied()
        })
    }

    /// Where the copy `role` that `copier` made of a finished body or face
    /// was put ([`BodyHistory::copy_step`]).
    pub(super) fn copy_step(
        &self,
        copier: FeatureUid,
        role: &str,
        on: Option<BodyUid>,
    ) -> Option<Transform> {
        let steps = self.body_steps();
        self.body_history(&steps).copy_step(copier, role, on)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wall is known by what is left of it and by any face its thread made
    /// of it, through copies of copies and threads repeated on them.
    #[test]
    fn a_wall_is_known_by_its_threads_faces_too() {
        let of = |name: &str| -> Vec<String> {
            let levels = wall_levels(&unsplit(&name.parse().unwrap()));
            levels.iter().map(ToString::to_string).collect()
        };
        const WALL: &str = "F2:hole0.wall";
        const COPY: &str = "F4:inst1(F2:hole0.wall)";
        const AGAIN: &str = "F7:inst2(F4:inst1(F2:hole0.wall))";
        for made in [
            "F2:hole0.wall",
            "F2:hole0.wall#1",
            "F2:thread(F2:hole0.wall)",
            "F3:thread(F2:hole0.wall)",
            "F2:low_thread(F2:hole0.wall)",
            "F3:thread_taper(F2:hole0.wall)#1",
            "F2:thread_undercut(F2:hole0.wall)",
        ] {
            assert_eq!(of(made), [WALL], "{made}");
            assert_eq!(of(&format!("F4:inst1({made})")), [COPY, WALL], "{made}");
            let twice = format!("F7:inst2(F4:inst1({made}))#0");
            assert_eq!(of(&twice), [AGAIN, COPY, WALL], "{made}");
        }
        // The thread repeated on the copy, and that copied again.
        assert_eq!(of("F4:thread(F4:inst1(F2:hole0.wall))"), [COPY, WALL]);
        assert_eq!(
            of("F7:inst2(F4:thread(F4:inst1(F2:hole0.wall))#3)"),
            [AGAIN, COPY, WALL]
        );
        assert_eq!(of("F4:inst1(F1:top)"), ["F4:inst1(F1:top)", "F1:top"]);
        assert_eq!(
            wall_under_thread(&"F4:thread(F4:inst1(F2:hole0.wall))#2".parse().unwrap()).to_string(),
            COPY
        );
    }

    /// The bores of a hole through two bodies are one where they meet, and
    /// an earlier thread's is a part of the whole.
    #[test]
    fn bores_that_meet_end_to_end_are_one() {
        let bore = |low: f64, high: f64, up: bool, wall: &str| ThreadedBore {
            feature: FeatureUid(3),
            wall: wall.parse().unwrap(),
            cylinder: Cylinder {
                axis: Axis {
                    origin: [10.0, 20.0, if up { low } else { high }],
                    direction: [0.0, 0.0, if up { 1.0 } else { -1.0 }],
                },
                radius: 2.5,
                length: high - low,
                internal: true,
            },
            major: 6.0,
            minor: 5.0,
        };
        const WALL: &str = "F3:hole0.wall";
        let spans = |added: Vec<ThreadedBore>| -> Vec<(f64, f64)> {
            let mut bores = Vec::new();
            for bore in added {
                add_bore(&mut bores, bore);
            }
            let mut spans: Vec<(f64, f64)> = bores
                .iter()
                .map(|bore| {
                    let axis = bore.cylinder.axis;
                    let from = axis.origin[2];
                    let to = from + axis.direction[2] * bore.cylinder.length;
                    (from.min(to), from.max(to))
                })
                .collect();
            spans.sort_by(|a, b| a.0.total_cmp(&b.0));
            spans
        };
        let (low, high) = (bore(0.0, 10.0, true, WALL), bore(10.0, 30.0, false, WALL));
        assert_eq!(spans(vec![low.clone(), high.clone()]), [(0.0, 30.0)]);
        assert_eq!(spans(vec![high.clone(), low.clone()]), [(0.0, 30.0)]);
        // A part of one, and one between two others.
        let part = bore(2.0, 8.0, true, WALL);
        assert_eq!(spans(vec![low.clone(), part]), [(0.0, 10.0)]);
        let top = bore(30.0, 40.0, true, WALL);
        assert_eq!(spans(vec![low.clone(), top.clone(), high]), [(0.0, 40.0)]);
        // Apart, and of two holes.
        assert_eq!(spans(vec![low.clone(), top]), [(0.0, 10.0), (30.0, 40.0)]);
        let other = bore(10.0, 30.0, true, "F3:hole1.wall");
        assert_eq!(spans(vec![low, other]), [(0.0, 10.0), (10.0, 30.0)]);
    }

    /// A bore scaled with its body is wider by the scale across it and
    /// longer by the one along it, whichever way it lies; one that is not
    /// round any more is none (mitcad#7248).
    #[test]
    fn a_scaled_bore_is_as_wide_and_as_long_as_its_body_makes_it() {
        let bore = Cylinder {
            axis: Axis {
                origin: [10.0, 20.0, 2.0],
                direction: [0.0, 0.0, 1.0],
            },
            radius: 2.5,
            length: 8.0,
            internal: true,
        };
        let scale = |by: [f64; 3]| Transform::scale([10.0, 0.0, 10.0], by);
        // Z to X.
        let turn = Transform::rotation([0.0; 3], [0.0, 1.0, 0.0], std::f64::consts::FRAC_PI_2)
            .expect("a unit axis");
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
        for (by, radius, length, origin) in [
            (scale([1.5; 3]), 3.75, 12.0, [10.0, 30.0, -2.0]),
            (scale([1.25, 1.25, 2.0]), 3.125, 16.0, [10.0, 25.0, -6.0]),
            // Turned first, its axis lies along X.
            (
                Transform::scale([0.0; 3], [2.0, 1.0, 1.0]).after(&turn),
                2.5,
                16.0,
                [4.0, 20.0, -10.0],
            ),
        ] {
            let (there, across) = carried(&bore, &by).expect("a round bore");
            assert!(near(there.radius, radius), "{there:?}");
            assert!(near(across, radius / 2.5), "{across}");
            assert!(near(there.length, length), "{there:?}");
            assert!(distance(there.axis.origin, origin) < 1e-9, "{there:?}");
        }
        assert_eq!(carried(&bore, &scale([1.5, 1.0, 1.0])), None);
        assert_eq!(carried(&bore, &turn.after(&scale([1.0, 1.5, 1.0]))), None);
    }
}
