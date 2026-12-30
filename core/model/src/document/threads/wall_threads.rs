// SPDX-License-Identifier: MIT
//! The thread each wall of a hole has (mitcad#7247), for CAM, which finds
//! the holes by their walls (`core/model-cam/src/document/cam/holes.rs`): a
//! tapped hole's own or a Thread feature's, at the size and with the values
//! the wall's copy was built with, as the `threads` query lists it
//! ([`copy_thread`]). Known by the wall's name alone, so also for a wall
//! that its thread took, modelled or cosmetic.

use std::collections::HashMap;
use std::sync::Arc;

use super::{ThreadOf, copy_thread, feature_thread, find_face, hole_thread, unsplit};
use crate::FeatureStatus;
use crate::body_history::{BodySteps, BodyStretch, WallsBefore};
use crate::document::Document;
use crate::document::copied_holes::{carry_placed, carry_thread};
use crate::document::threaded_bores::wall_levels;
use crate::features::thread::ThreadScale;
use crate::features::{FeatureDef, ThreadData};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::topo::FaceName;

/// Where a thread along a part of its wall is measured from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreadStart {
    /// The start of its Hole feature's hole.
    Hole,
    /// The low end of the axis of the wall's cylinder.
    Low,
    /// The high end of it.
    High,
}

/// The thread of a wall ([`WallThreads::of`]).
#[derive(Debug, Clone, PartialEq)]
pub struct WallThread {
    /// The Hole or the Thread feature it comes from.
    pub feature: FeatureUid,
    /// Its size there: a scaled copy's is the copy's own, and in a body
    /// scaled after the thread it is the one it has there (mitcad#7249).
    pub data: ThreadData,
    /// The major and the minor diameter its body has it cut at: those of
    /// its size, scaled with the body.
    pub cut: (f64, f64),
    pub starts: u32,
    pub class: Option<String>,
    pub right_handed: bool,
    pub modeled: bool,
    /// A taper pipe thread that tapers.
    pub tapers: bool,
    /// Its length and its offset from where it is measured from; None: the
    /// whole wall.
    pub part: Option<(f64, f64, ThreadStart)>,
}

/// The threads of a document's walls ([`Document::wall_threads`]).
pub struct WallThreads<'a, K: Kernel> {
    doc: &'a Document<K>,
    /// The threads that Thread features, and the patterns and mirrors that
    /// repeat them, put on walls, by the walls' names without pieces.
    put: HashMap<FaceName, Vec<Put<'a>>>,
    /// What moved and scaled the bodies.
    steps: Arc<BodySteps>,
    /// The walls the bodies had before the joins that were asked about.
    before: WallsBefore,
}

/// A thread put on a wall.
struct Put<'a> {
    body: BodyUid,
    /// The Thread feature, or the pattern or mirror that repeated it there.
    by: FeatureUid,
    repeated: bool,
    thread: ThreadOf<'a>,
}

impl<K: Kernel> Document<K> {
    /// The threads of the walls of the bodies at the marker.
    pub fn wall_threads(&self) -> WallThreads<'_, K> {
        let params = self.parameters();
        let steps = Arc::new(self.body_steps());
        let mut put: HashMap<FaceName, Vec<Put<'_>>> = HashMap::new();
        let mut threads: HashMap<FeatureUid, ThreadOf<'_>> = HashMap::new();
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
            if let FeatureDef::Thread(def) = &entry.def {
                let thread = feature_thread(entry, def, params, false, &steps);
                // (Under the name a sketch change gave the face too.)
                let mut walls: Vec<(BodyUid, FaceName)> = Vec::new();
                for face in &def.faces {
                    walls.push((face.body, unsplit(&face.face)));
                    // (As it was then on one that was joined to another
                    // since, mitcad#7252.)
                    let now = self
                        .body_shape(face.body)
                        .or_else(|| self.body_before(entry.uid, face.body))
                        .and_then(|shape| {
                            let walls = self.body_history(&steps).cut_walls_on(face.body);
                            find_face(self.kernel(), shape, walls, &face.face)
                        });
                    walls.extend(now.map(|now| (face.body, unsplit(&now))));
                }
                let taken = output.threaded_walls.iter();
                walls.extend(taken.map(|w| (w.body, unsplit(&w.wall))));
                for (i, (body, wall)) in walls.iter().enumerate() {
                    if walls[..i].iter().any(|(b, w)| b == body && w == wall) {
                        continue;
                    }
                    put.entry(wall.clone()).or_default().push(Put {
                        body: *body,
                        by: entry.uid,
                        repeated: false,
                        thread: thread.clone(),
                    });
                }
                threads.insert(entry.uid, thread);
                continue;
            }
            // Those a pattern or mirror kept: walls the thread took all or a
            // part of, and faces it found by their places.
            let kept = output
                .threaded_walls
                .iter()
                .filter_map(|w| Some((w.thread?, w.body, &w.wall, w.scale)));
            let placed = output
                .placed_threads
                .iter()
                .map(|p| (p.thread, p.body, &p.face, p.scale));
            for (thread, body, wall, scale) in kept.chain(placed) {
                let Some(there) = threads.get(&thread).and_then(|t| t.put_at(scale)) else {
                    continue;
                };
                put.entry(unsplit(wall)).or_default().push(Put {
                    body,
                    by: entry.uid,
                    repeated: true,
                    thread: ThreadOf {
                        by: entry.uid,
                        ..there
                    },
                });
            }
        }
        WallThreads {
            doc: self,
            put,
            steps,
            before: WallsBefore::default(),
        }
    }

    /// The major and the minor diameter of the thread of `feature`, a Hole
    /// or a Thread feature, scaled by `scale`.
    pub(in crate::document) fn thread_diameters(
        &self,
        feature: FeatureUid,
        scale: ThreadScale,
    ) -> Option<(f64, f64)> {
        let entry = self.feature(feature)?;
        // (As it was cut: whatever scaled its bodies since.)
        let (params, steps) = (self.parameters(), Arc::default());
        let thread = match &entry.def {
            FeatureDef::Thread(def) => feature_thread(entry, def, params, false, &steps),
            _ => hole_thread(entry, params, false, &steps)?,
        };
        // (A thread that gives its profile's diameters is cut at those,
        // mitcad#7288.)
        let there = thread.put_at(scale)?;
        let own = there.profile.0;
        let data = there.data?;
        Some(own.unwrap_or((data.major, data.minor)))
    }
}

impl<K: Kernel> WallThreads<'_, K> {
    /// The thread of the wall that `face` of `body` is, is a piece of or was
    /// made of by the thread, by the nearest copy that has one: what a Thread
    /// feature put on a copy goes before the original's. The wall may have
    /// been threaded on another body that was joined to `body` since
    /// (mitcad#7251). None for a wall without a thread, for one that a scale
    /// of its body left not round, and for a scaled one that no size of its
    /// thread's series is small enough for.
    pub fn of(&self, body: BodyUid, face: &FaceName) -> Option<WallThread> {
        let levels = wall_levels(&unsplit(face));
        let copies: Vec<(FeatureUid, String)> = levels
            .iter()
            .map(|wall| (wall.feature, wall.role.clone()))
            .collect();
        for (i, wall) in levels.iter().enumerate() {
            let copies = &copies[..i];
            let on = self.doc.copied_from(body, copies);
            let puts = self.put.get(wall).into_iter().flatten();
            let puts: Vec<&Put<'_>> = puts
                .filter(|put| {
                    if put.repeated {
                        carry_placed(&self.doc.state, copies, put.by)
                    } else {
                        carry_thread(&self.doc.state, copies, put.by)
                    }
                })
                .collect();
            let put = puts
                .iter()
                .find(|put| on == Some(put.body))
                .or_else(|| {
                    let mut puts = puts.iter();
                    puts.find(|put| self.came_from(put, body, copies, wall))
                })
                .or_else(|| puts.first().filter(|_| on.is_none()));
            let thread = match put {
                Some(put) => put.thread.clone(),
                None => match self.of_hole(wall) {
                    Some(thread) => thread,
                    None => continue,
                },
            };
            return listed(copy_thread(self.doc, &thread, body, copies, wall)?);
        }
        None
    }

    /// Whether the copy of `wall` that `copies` name on `body`, or a piece of
    /// it, was on the body that `put` threaded it on.
    fn came_from(
        &self,
        put: &Put<'_>,
        body: BodyUid,
        copies: &[(FeatureUid, String)],
        wall: &FaceName,
    ) -> bool {
        self.doc
            .body_history(&self.steps)
            .ways(put.by, body, copies, wall, &self.before)
            .iter()
            .any(|way| way.body == put.body)
    }

    /// The thread of the tapped hole that drilled `wall` (`F5:hole2.wall`);
    /// its other faces, as a counterbore's wall, have none.
    fn of_hole(&self, wall: &FaceName) -> Option<ThreadOf<'_>> {
        let (index, part) = wall.role.strip_prefix("hole")?.split_once('.')?;
        index.parse::<usize>().ok().filter(|_| part == "wall")?;
        if self.doc.status(wall.feature) != Some(&FeatureStatus::Ok) {
            return None;
        }
        let entry = self.doc.feature(wall.feature)?;
        hole_thread(entry, self.doc.parameters(), false, &self.steps)
    }
}

/// What CAM reads of a thread; None for one without a size.
fn listed(of: ThreadOf<'_>) -> Option<WallThread> {
    let stretched = of.stretched.unwrap_or(BodyStretch::NONE);
    let data = of.at_size(stretched)?.data?;
    let own = of.profile.0;
    let made = of.data?;
    let (major, minor) = own.unwrap_or((made.major, made.minor));
    // (A custom thread's numerical name, mitcad#4503.)
    let data = match of.custom {
        Some(c) => ThreadData::custom_on(c.basis, data.major, data.pitch, "").ok()?,
        None => data,
    };
    let part = of.part.map(|(length, offset, high)| {
        let start = match (of.on_input, high) {
            (false, _) => ThreadStart::Hole,
            (true, true) => ThreadStart::High,
            (true, false) => ThreadStart::Low,
        };
        (length * stretched.along, offset * stretched.along, start)
    });
    Some(WallThread {
        feature: of.entry.uid,
        data,
        cut: (major * stretched.across, minor * stretched.across),
        starts: of.starts,
        class: of.size.class,
        right_handed: of.size.right_handed,
        modeled: of.modeled,
        tapers: of.tapers,
        part,
    })
}
