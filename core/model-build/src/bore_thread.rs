// SPDX-License-Identifier: MIT
//! Threads on a core bore that is as wide as their drill already
//! (mitcad#8176; `reference/build.md`, "Connections"). A Hole feature cuts
//! such a bore nowhere and fails, so the thread goes on the bore's own wall:
//! a cosmetic Thread feature as the Thread command makes it, as deep from the
//! end as the hole would be. The bore keeps its diameter.
//!
//! The wall is measured on the profile's body, not taken from the library's
//! frames. Where no wall is found that a thread of the asked size fits, the
//! hole stays a Hole feature and says itself what is wrong with it. The
//! record of the component that brought the thread ([`BoreThread`]) keeps
//! the drill's size and its place, by which the cut list and the supplier's
//! codes read it as the drilled hole it stands for.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::connect::{Hole, hole_def};
use crate::connection::BORE;
use crate::geometry::{V3, add, cross, dot, norm, scale, sub, z_axis};
use crate::holes::{one_axis, part_holes};
use crate::parts::PartInfo;
use crate::place::{add_feature, refuse};
use crate::{BoreThread, BuildItem, HoleMeta, MetaValue};
use mitcad_model::features::thread::ThreadEnd;
use mitcad_model::features::thread_table::{self, ThreadStandard};
use mitcad_model::features::{FaceRef, FeatureDef, ValueInput};
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::kernel::{Cylinder, Kernel};
use mitcad_model::topo::FaceName;
use mitcad_model::{DocState, Document, ModelError};

/// How far a wall may end from the plane of the profile's end, mm.
const AT_END: f64 = 1e-3;

/// How far the pieces of one core bore may lie from one centre, and their
/// radii apart, mm: as `make-profile-library.py` finds the bores.
const CENTRE: f64 = 0.05;

/// A wall round a hole's axis that opens at the profile's end.
struct Wall {
    face: FaceRef,
    location: ThreadEnd,
    width: f64,
    /// The widest hole on the axis that cuts nothing of it.
    free: f64,
    /// Whether it still opens there on the body as it is now.
    stands: bool,
}

/// A threaded hole into a profile's end, as it is asked for.
pub(crate) struct Threaded<'a> {
    /// The mount frame of the end.
    pub end: &'a str,
    /// Where its axis is, in the profile's coordinates.
    pub point: V3,
    /// Its drill's diameter.
    pub diameter: f64,
    pub thread: &'a str,
}

/// The wall of a core bore that takes a thread without drilling.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BoreWall {
    faces: Vec<FaceRef>,
    /// The end of the wall that is the profile's end.
    location: ThreadEnd,
}

impl BoreWall {
    /// The wall that `hole` finds in the profile `info`: the core bore on its
    /// axis, open at its end, whole or as the pieces that the grooves of a
    /// core leave of it. It is at least as wide as a tapped hole of the size
    /// is bored (its minor diameter) and narrower than the thread. Its size,
    /// as the profile lists it for its threads (the drawn one can be wider),
    /// else as drawn, is within [`BORE`] of the drill's, as for a connection.
    /// None: there is something to drill, or no such bore. `going`: the
    /// profile's features that go when the hole is made.
    pub(crate) fn of<K: Kernel>(
        doc: &Document<K>,
        info: &PartInfo,
        hole: &Threaded<'_>,
        going: &BTreeSet<FeatureUid>,
    ) -> Option<Self> {
        let size = thread_table::lookup(ThreadStandard::default(), hole.thread.trim()).ok()?;
        let end = info.mount(hole.end)?;
        let out = z_axis(end);
        let into = scale(out, -1.0);
        let origin = sub(
            hole.point,
            scale(out, dot(sub(hole.point, end.translation), out)),
        );
        // The end of a wall that lies in the end's plane.
        let opens = |c: &Cylinder| {
            let low = c.axis.origin;
            let high = add(low, scale(c.axis.direction, c.length));
            let there = |p: V3| dot(sub(p, origin), into).abs() <= AT_END;
            if there(low) {
                Some(ThreadEnd::LowEnd)
            } else {
                there(high).then_some(ThreadEnd::HighEnd)
            }
        };
        // Its names are those of the profile's body before anything was cut
        // into it: a hole across the bore splits the wall, and the whole
        // name stands for all its pieces.
        let state = doc.state();
        let next = state.features.get(state.position(info.part?)? + 1);
        let next = next.map(|entry| entry.uid);
        // A wider hole that goes with the change does not count.
        let taken_back = part_holes(doc, info)
            .iter()
            .any(|h| going.contains(&h.feature) && one_axis(h.origin, h.direction, origin, into));
        let kernel = doc.kernel();
        let mut walls: Vec<Wall> = Vec::new();
        for body in doc.component_bodies(info.component) {
            let Some(now) = doc.body_shape(body) else {
                continue;
            };
            let made = match next {
                Some(next) => doc.body_before(next, body),
                None => Some(now),
            };
            let Some(made) = made else { continue };
            for listed in kernel.faces(made).ok()? {
                if listed.surface != "cylinder" {
                    continue;
                }
                let Some(face) = listed
                    .names
                    .first()
                    .and_then(|name| name.parse::<FaceName>().ok())
                else {
                    continue;
                };
                let Ok(wall) = kernel.face_cylinder(made, &face) else {
                    continue;
                };
                let along = wall.axis.direction;
                let beside = norm(cross(sub(origin, wall.axis.origin), along));
                if !wall.internal || norm(cross(along, into)) > 1e-6 || beside > CENTRE {
                    continue;
                }
                let Some(location) = opens(&wall) else {
                    continue;
                };
                // Another feature may have widened its mouth since.
                let still = || {
                    kernel
                        .face_cylinder(now, &face)
                        .is_ok_and(|c| opens(&c).is_some())
                };
                walls.push(Wall {
                    width: 2.0 * wall.radius,
                    free: 2.0 * (wall.radius - beside),
                    stands: taken_back || still(),
                    face: FaceRef { body, face },
                    location,
                });
            }
        }
        // The innermost ring is the bore; the others are its grooves' floors.
        let width = walls.iter().map(|w| w.width).reduce(f64::min)?;
        walls.retain(|w| w.width <= width + 2.0 * CENTRE);
        let listed = info
            .mounts
            .iter()
            .filter(|(name, _)| info.frame_kind(name) == "bore")
            .find(|(_, t)| one_axis(t.translation, into, origin, into))
            .and_then(|(name, _)| info.meta.frame(name)?.diameter.as_ref()?.millimetres());
        let fits = (listed.unwrap_or(width) - hole.diameter).abs() <= BORE + 1e-6;
        let location = walls.first()?.location;
        let takes = |w: &Wall| {
            w.stands
                && w.location == location
                && w.free >= size.minor - 1e-6
                && w.width < size.major - 1e-6
        };
        (fits && walls.iter().all(takes)).then(|| BoreWall {
            faces: walls.into_iter().map(|w| w.face).collect(),
            location,
        })
    }

    /// The Thread feature on it, `depth` from the profile's end; None:
    /// along the whole bore.
    pub(crate) fn definition(&self, thread: &str, depth: Option<f64>) -> Value {
        let mut def = json!({
            "type": "thread",
            "faces": self.faces,
            "thread": {"designation": thread.trim()},
            "location": self.location,
        });
        if let Some(depth) = depth {
            def["length"] = json!(depth);
        }
        def
    }

    /// Whether `feature` is made as `wall` wants it: a thread on that wall,
    /// or without one a hole.
    pub(crate) fn stands<K: Kernel>(
        wall: Option<&Self>,
        doc: &Document<K>,
        feature: FeatureUid,
    ) -> bool {
        match (doc.feature(feature).map(|e| &e.def), wall) {
            (Some(FeatureDef::Thread(def)), Some(wall)) => {
                def.faces == wall.faces && def.location == wall.location
            }
            (Some(FeatureDef::Thread(_)), None) | (_, Some(_)) => false,
            (_, None) => true,
        }
    }
}

/// A hole at a mount frame of a profile (a connector's, or the profile's own
/// end machining): a Hole feature, or a thread on the core bore's wall where
/// that needs no drill. None without a diameter. (One with a counterbore or
/// a countersink has its mouth to cut and stays a Hole feature.)
pub(crate) fn hole_at<K: Kernel>(
    doc: &Document<K>,
    info: &PartInfo,
    frame: &str,
    point: V3,
    hole: &HoleMeta,
    going: &BTreeSet<FeatureUid>,
) -> Option<Hole> {
    let def = hole_def(info, frame, point, hole)?;
    let diameter = hole.diameter.as_ref()?.millimetres()?;
    let thread = hole.thread.as_deref().map(str::trim);
    let wall = thread
        .filter(|t| !t.is_empty() && def.get("kind").is_none())
        .and_then(|thread| {
            let asked = Threaded {
                end: frame,
                point,
                diameter,
                thread,
            };
            let wall = BoreWall::of(doc, info, &asked, going)?;
            Some(wall.definition(thread, def["extent"]["depth"].as_f64()))
        });
    let bore = wall.is_some().then(|| BoreThread {
        // (Its feature's once it is made.)
        feature: FeatureUid(0),
        end: frame.to_owned(),
        point,
        diameter,
    });
    Some(Hole {
        component: info.component,
        def: wall.unwrap_or(def),
        bore,
    })
}

/// Makes a planned hole; what the record of the component that brings it
/// keeps of a thread on a bore's wall is added there by the caller.
pub(crate) fn make_hole(
    state: &mut DocState,
    hole: &Hole,
) -> Result<(FeatureUid, Option<BoreThread>), ModelError> {
    let feature = add_feature(state, read(hole)?, hole.component)?;
    let bore = hole.bore.clone().map(|b| BoreThread { feature, ..b });
    Ok((feature, bore))
}

fn read(hole: &Hole) -> Result<FeatureDef<ValueInput>, ModelError> {
    serde_json::from_value(hole.def.clone()).map_err(|e| refuse(format!("the hole: {e}")))
}

/// Puts a hole that `lead` brought (its feature `old`) as planned anew: its
/// feature edited, or another one in its place where a hole becomes a thread
/// on the bore's wall or the other way round.
pub(crate) fn put_hole(
    state: &mut DocState,
    lead: ComponentUid,
    old: FeatureUid,
    hole: &Hole,
) -> Result<(), ModelError> {
    let def = read(hole)?;
    let alike = state.entry(old).is_some_and(|e| {
        matches!(
            (&e.def, &def),
            (FeatureDef::Hole(_), FeatureDef::Hole(_))
                | (FeatureDef::Thread(_), FeatureDef::Thread(_))
        )
    });
    let now = if alike {
        state.edit_feature(old, &def)?;
        old
    } else {
        let now = add_feature(state, def, hole.component)?;
        let mut gone = BTreeSet::from([old]);
        gone.extend(state.dependents(&gone));
        state.remove_features(&gone);
        now
    };
    if let Some(record) = state
        .assembly
        .component_mut(lead)
        .and_then(|c| c.build.as_mut())
    {
        for item in &mut record.adds {
            if *item == BuildItem::Feature(old) {
                *item = BuildItem::Feature(now);
            }
        }
        record.threads.retain(|t| t.feature != old);
        record
            .threads
            .extend(hole.bore.clone().map(|b| BoreThread { feature: now, ..b }));
    }
    Ok(())
}

/// The profiles' own end machining again where their ends changed: a thread
/// whose bore is another one now, or a hole that has nothing to drill any
/// more. One that other features stand on stays.
pub(crate) fn refresh_own<K: Kernel>(
    doc: &mut Document<K>,
    components: &BTreeSet<ComponentUid>,
    label: &str,
) -> Result<(), ModelError> {
    for component in components {
        let Some(info) = doc.part_info(*component) else {
            continue;
        };
        let own: BTreeSet<FeatureUid> = info
            .record
            .adds
            .iter()
            .filter_map(|item| match item {
                BuildItem::Feature(f) => Some(*f),
                BuildItem::Component(_) => None,
            })
            .collect();
        let mut anew: Vec<(FeatureUid, Hole)> = Vec::new();
        for hole in part_holes(doc, &info) {
            let Some(thread) = hole
                .thread
                .as_deref()
                .filter(|_| own.contains(&hole.feature) && hole.mouth.is_none())
            else {
                continue;
            };
            let Some(end) = ["end_a", "end_b"].into_iter().find(|end| {
                info.mount(end)
                    .is_some_and(|t| dot(z_axis(t), hole.direction) < -1.0 + 1e-6)
            }) else {
                continue;
            };
            let asked = Threaded {
                end,
                point: hole.origin,
                diameter: hole.diameter,
                thread,
            };
            let wall = BoreWall::of(doc, &info, &asked, &own);
            if BoreWall::stands(wall.as_ref(), doc, hole.feature)
                || !doc
                    .state()
                    .dependents(&BTreeSet::from([hole.feature]))
                    .is_empty()
            {
                continue;
            }
            let meta = HoleMeta {
                diameter: Some(MetaValue::Number(hole.diameter)),
                depth: hole.depth.map(MetaValue::Number),
                thread: hole.thread.clone(),
                through: hole.depth.is_none(),
                ..HoleMeta::default()
            };
            let planned = hole_at(doc, &info, end, hole.origin, &meta, &own);
            anew.extend(planned.map(|planned| (hole.feature, planned)));
        }
        if anew.is_empty() {
            continue;
        }
        doc.apply(|state| {
            for (old, hole) in &anew {
                put_hole(state, *component, *old, hole)?;
            }
            Ok((label.to_owned(), ()))
        })?;
    }
    Ok(())
}
