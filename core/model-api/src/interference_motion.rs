// SPDX-License-Identifier: MIT
//! The `interference` query over a motion (mitcad#7238): bodies checked
//! against each other while a joint goes over its range or a motion study
//! over its steps, on the exact shapes, and the `motion_pose` query that
//! shows one position of it.
//!
//! `mitcad_model::MotionPoser` places the bodies at a position (as a study's
//! playback does), `mitcad_model::motion_search` decides which positions of
//! a pair are measured, and this module measures them
//! (`Kernel::measure_between`, `Kernel::interference_check`, less the
//! mating threads of `thread_joints.rs`), pair beside pair on the machine's
//! processors. Pairs that move together are left out, pairs whose boxes
//! stay apart over the whole motion are told by them alone. What was found
//! stays when the check is cancelled or its time is over. A pair about which
//! the design has an accepted overlap (`accepted_overlaps.rs`, mitcad#7242)
//! is judged at every position at which its overlap was measured.
//! See `reference/construction-measure.md`, "Interference over a motion".

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};
use std::thread::Builder as ThreadBuilder;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::accepted_overlaps::{
    OverlapSide, Verdict, accepted_lines, grown_line, judge, records_about,
};
use super::analysis::{CheckedInstance, pair_json};
use super::prelude::*;
use super::thread_joints::{JointSide, joint_of};
use mitcad_model::analysis::Selection;
use mitcad_model::assembly::{inverse, matrix4};
use mitcad_model::datum::{SurfaceGeometry, Vec3};
use mitcad_model::features::{FeatureDef, ValueInput};
use mitcad_model::ids::{FeatureUid, OccurrenceUid};
use mitcad_model::joints::Motion;
use mitcad_model::kernel::{BoundingBox, FaceSeparation, Kernel};
use mitcad_model::monitor::{self, RecomputeMonitor};
use mitcad_model::motion_search::{
    At, Halt, Measured, PairFound, PairMotion, PairSearch, PairSettings, Range, Start, TOUCHING,
    bisect, faces_stay_apart, keeps_surface, merged, movement,
};
use mitcad_model::transform::Transform;
use mitcad_model::{
    AnalysisDef, BodyThreads, CheckedJoint, CheckedMotion, CheckedStudy, Document,
    InterferenceAnalysis, InterferenceBody, LEAST_STEPS, MOST_STEPS, ModelError, MotionPose,
    MotionPoser, MotionRange, ResolvedOverlap,
};
use mitcad_model_commands::prelude::*;
use mitcad_vec3::{cross, distance, dot, sub, unit};

/// How closely the ends of a range are found, mm of movement.
const TOLERANCE: f64 = 1e-4;
/// Two positions without a contact this close (mm of movement) have none
/// between them that is looked for.
const GRAZE: f64 = 1e-3;
/// The most positions measured for a pair to rule spans out.
const MOST_PROBES: usize = 400;
/// An overlap no thicker than this (mm) over the smaller body's faces is
/// what the kernel's tolerances make of a touch, not a collision.
const FILM: f64 = 1e-5;
/// Bodies whose places against each other differ by less than this (mm)
/// over the motion move together.
const TOGETHER: f64 = 1e-6;
/// A surface moves along itself to this (mm).
const ALONG: f64 = 1e-4;
/// The most faces two bodies have together to be asked whether they slide
/// on each other over the whole motion.
const MOST_SLIDING_FACES: usize = 2000;
/// Where the motion can be made is found to this part of its length.
const EDGE: f64 = 1e-4;
/// The most pairs measured at once.
const MOST_THREADS: usize = 8;
/// The stack of a thread that measures: as a recompute's workers have.
const STACK: usize = 64 << 20;
/// The longest a check's time may be, s.
const LONGEST_TIME_LIMIT: f64 = 86_400.0;

// ---------------------------------------------------------------------
// The query.

/// The motion of a check: `{"joint", "motion", "occurrence", "from", "to"}`
/// or `{"study"}`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MotionInput {
    #[serde(default)]
    study: Option<String>,
    /// A joint by its uid or name.
    #[serde(default)]
    joint: Option<String>,
    /// Its first free motion when left out.
    #[serde(default)]
    motion: Option<Motion>,
    /// The flexible occurrence it moves in.
    #[serde(default)]
    occurrence: Option<String>,
    /// mm or radians, or expressions; the joint's limits when left out.
    #[serde(default)]
    from: Option<ValueInput>,
    #[serde(default)]
    to: Option<ValueInput>,
    /// Where a kept check's whole turn begins (radians, mitcad#7400); the
    /// joint's present value when left out.
    #[serde(default)]
    start: Option<ValueInput>,
}

/// A joint by its uid or name (one it shares with other features too,
/// mitcad#1107).
fn joint_of_motion<K: Kernel>(doc: &Document<K>, text: &str) -> Result<FeatureUid, ApiError> {
    let is_joint =
        |def: &FeatureDef| matches!(def, FeatureDef::Joint(_) | FeatureDef::AsBuiltJoint(_));
    match doc.feature_by_text(text, Some(&is_joint))? {
        Some(found) if is_joint(&found.def) => Ok(found.uid),
        _ => Err(ApiError(format!("no joint {text}"))),
    }
}

/// The motion a query's `motion` means.
pub(super) fn checked_motion<K: Kernel>(
    doc: &Document<K>,
    input: &MotionInput,
) -> Result<CheckedMotion, ApiError> {
    let joint = match (&input.study, &input.joint) {
        (Some(study), None) => {
            if input.motion.is_some()
                || input.occurrence.is_some()
                || input.from.is_some()
                || input.to.is_some()
                || input.start.is_some()
            {
                return Err(ApiError(
                    "a motion study is checked over all its steps: motion, occurrence, from and \
                     to go with a joint"
                        .to_owned(),
                ));
            }
            return Ok(CheckedMotion::Study(CheckedStudy {
                study: study.clone(),
            }));
        }
        (None, Some(joint)) => joint_of_motion(doc, joint)?,
        _ => {
            return Err(ApiError(
                "give the motion a joint or a motion study".to_owned(),
            ));
        }
    };
    let Some(motion) = input
        .motion
        .or_else(|| doc.free_motions(joint).first().copied())
    else {
        let name = doc.feature(joint).map_or("The joint", |f| f.name.as_str());
        return Err(ApiError(format!("{name} has no free motion")));
    };
    let value = |given: &Option<ValueInput>| {
        given
            .as_ref()
            .map(|value| doc.motion_value(value, motion))
            .transpose()
    };
    Ok(CheckedMotion::Joint(CheckedJoint {
        joint,
        motion,
        occurrence: input
            .occurrence
            .as_deref()
            .map(|text| doc.occurrence_ref(text))
            .transpose()?,
        from: value(&input.from)?,
        to: value(&input.to)?,
        start: value(&input.start)?,
    }))
}

/// What an `interference` query asks of a motion.
pub(super) struct MotionAsk {
    pub(super) motion: Option<CheckedMotion>,
    pub(super) clearance: Option<f64>,
    pub(super) steps: Option<u32>,
    pub(super) time_limit: Option<f64>,
}

/// The same, checked.
pub(super) struct MotionCheck {
    motion: CheckedMotion,
    clearance: f64,
    steps: u32,
    time_limit: Option<Duration>,
}

impl MotionAsk {
    /// None without a motion.
    pub(super) fn checked(self) -> Result<Option<MotionCheck>, ApiError> {
        let Some(motion) = self.motion else {
            if self.clearance.is_some() || self.steps.is_some() || self.time_limit.is_some() {
                return Err(ApiError(
                    "clearance, steps and time_limit go with a motion".to_owned(),
                ));
            }
            return Ok(None);
        };
        let steps = self.steps.unwrap_or(LEAST_STEPS);
        if !(1..=MOST_STEPS).contains(&steps) {
            return Err(ApiError(format!("steps must be from 1 to {MOST_STEPS}")));
        }
        let time_limit = match self.time_limit {
            None => None,
            Some(s) if s > 0.0 && s <= LONGEST_TIME_LIMIT => Some(Duration::from_secs_f64(s)),
            Some(_) => {
                return Err(ApiError(format!(
                    "time_limit must be more than 0 and at most {LONGEST_TIME_LIMIT} s"
                )));
            }
        };
        Ok(Some(MotionCheck {
            motion,
            clearance: self.clearance.unwrap_or(0.0),
            steps,
            time_limit,
        }))
    }
}

// ---------------------------------------------------------------------
// The bodies and their places.

/// Stops the check: with the document's job, or when its time is over.
struct Watch {
    check: Arc<RecomputeMonitor>,
    /// The document's job, which also shows the progress.
    job: Option<Arc<RecomputeMonitor>>,
}

impl Watch {
    fn new(job: Option<&Arc<RecomputeMonitor>>, time_limit: Option<Duration>) -> Self {
        let deadline = time_limit.and_then(|limit| monitor::now().checked_add(limit));
        Self {
            check: Arc::new(RecomputeMonitor::within(
                job.cloned().into_iter().collect(),
                deadline,
            )),
            job: job.cloned(),
        }
    }

    fn halted(&self) -> Option<Halt> {
        if !self.check.is_cancelled() {
            None
        } else if self.job.as_ref().is_some_and(|job| job.is_cancelled()) {
            Some(Halt::Cancelled)
        } else {
            Some(Halt::Time)
        }
    }

    fn go_on(&self) -> Result<(), Halt> {
        self.halted().map_or(Ok(()), Err)
    }

    fn progress(&self, name: &str, done: usize, total: usize) {
        if let Some(job) = &self.job {
            job.evaluating(name);
            // (Its cancel is asked for by itself.)
            let _ = job.enter(done.min(total), total);
        }
    }
}

/// A body of the check.
struct Checked<'a, S> {
    shape: &'a S,
    name: &'a str,
    /// Its placement among the poser's paths; None for the root's bodies,
    /// which stay at `fixed`.
    path: Option<usize>,
    fixed: Transform,
    bounds: BoundingBox,
    corners: Vec<Vec3>,
    area: OnceLock<f64>,
}

impl<S> Checked<'_, S> {
    fn placed(&self, pose: &MotionPose) -> Transform {
        self.path.map_or(self.fixed, |path| pose.placed[path])
    }

    /// The area of its faces, mm².
    fn area<K: Kernel<Shape = S>>(&self, kernel: &K) -> f64 {
        *self.area.get_or_init(|| {
            kernel.mass_properties(self.shape).map_or_else(
                |_| {
                    let [x, y, z] = sub(self.bounds.max, self.bounds.min);
                    2.0 * (x * y + y * z + z * x)
                },
                |found| found.area,
            )
        })
    }
}

/// The poses of the motion, for all threads.
struct Poses<K: Kernel> {
    poser: Mutex<MotionPoser<K>>,
    made: RwLock<BTreeMap<u64, Arc<MotionPose>>>,
}

fn key(t: f64) -> u64 {
    (t + 0.0).to_bits()
}

impl<K: Kernel> Poses<K> {
    fn at(&self, t: f64) -> Result<Arc<MotionPose>, ModelError> {
        if let Some(pose) = self
            .made
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key(t))
        {
            return Ok(Arc::clone(pose));
        }
        let pose = self
            .poser
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pose(t)?;
        self.made
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key(t), Arc::clone(&pose));
        Ok(pose)
    }

    fn made(&self) -> usize {
        self.made
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }
}

/// Everything a pair's search needs, for all threads.
struct Scene<'a, K: Kernel> {
    bodies: Vec<Checked<'a, K::Shape>>,
    instances: &'a [&'a CheckedInstance<'a, K::Shape>],
    poses: Poses<K>,
    watch: Watch,
    /// The mating threads (mitcad#6575); None: not recognised.
    threads: Option<BodyThreads>,
    min_volume: f64,
    /// The pairs that accepted overlaps of the design are about
    /// (mitcad#7242), and what each of them shares at the positions it was
    /// measured at, for the judgement (mitcad#7642).
    accepted: BTreeSet<(usize, usize)>,
    overlaps: Mutex<Overlaps<K::Shape>>,
}

/// The volume and the shape a pair shares, by the pair and the position.
type Overlaps<S> = BTreeMap<(usize, usize, u64), (f64, S)>;

/// A distance (mm) two boxes surely have, `b` placed by `relative` in the
/// coordinates of `a`: the widest gap across a side or a pair of edges.
fn boxes_apart(a: &BoundingBox, b: &BoundingBox, relative: &Transform) -> f64 {
    let middle = |bounds: &BoundingBox| {
        std::array::from_fn::<f64, 3, _>(|i| f64::midpoint(bounds.min[i], bounds.max[i]))
    };
    let half = |bounds: &BoundingBox| {
        std::array::from_fn::<f64, 3, _>(|i| (bounds.max[i] - bounds.min[i]) / 2.0)
    };
    let between = sub(relative.apply_point(middle(b)), middle(a));
    let (half_a, half_b) = (half(a), half(b));
    let axes_a = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let axes_b = axes_a.map(|axis| relative.apply_vector(axis));
    let gap = |axis: Vec3| {
        let reach = |axes: &[Vec3; 3], half: &[f64; 3]| -> f64 {
            axes.iter()
                .zip(half)
                .map(|(side, half)| dot(*side, axis).abs() * half)
                .sum()
        };
        dot(between, axis).abs() - reach(&axes_a, &half_a) - reach(&axes_b, &half_b)
    };
    let edges = axes_a
        .iter()
        .flat_map(|a| axes_b.iter().filter_map(move |b| unit(cross(*a, *b))));
    axes_a
        .iter()
        .chain(&axes_b)
        .copied()
        .chain(edges)
        .map(gap)
        .fold(0.0, f64::max)
}

/// The points a pair is closest at, or the middle of its overlap, in the
/// first body's coordinates.
#[derive(Clone, Copy)]
enum Place {
    Closest([Vec3; 2]),
    Overlap(Vec3),
}

/// A pair of the check as the search asks about it, on one thread.
struct BodyPair<'a, K: Kernel> {
    scene: &'a Scene<'a, K>,
    kernel: &'a K,
    a: usize,
    b: usize,
    kept: Kept,
}

/// What a pair's search keeps between its two phases.
#[derive(Default)]
struct Kept {
    places: BTreeMap<u64, Place>,
    /// The faces near each other at a position, up to a distance.
    near: BTreeMap<u64, (f64, Vec<FaceSeparation>)>,
    /// The faces' surfaces, of the first and of the second body.
    surfaces: [BTreeMap<usize, Option<SurfaceGeometry>>; 2],
    /// The corners of the faces' boxes, the same.
    extents: [BTreeMap<usize, Option<Vec<Vec3>>>; 2],
}

impl<K: Kernel> BodyPair<'_, K> {
    fn side(&self, side: usize) -> &Checked<'_, K::Shape> {
        &self.scene.bodies[[self.a, self.b][side]]
    }

    /// The second body's placement in the first one's coordinates; None
    /// where the motion cannot be made.
    fn relative(&self, t: f64) -> Result<Option<Transform>, Halt> {
        self.scene.watch.go_on()?;
        let pose = self
            .scene
            .poses
            .at(t)
            .map_err(|_| self.scene.watch.halted().unwrap_or(Halt::Cancelled))?;
        Ok(pose
            .failed
            .is_none()
            .then(|| inverse(&self.side(0).placed(&pose)).after(&self.side(1).placed(&pose))))
    }

    /// The second body moved to where it is at `relative`.
    fn moved(&self, relative: &Transform) -> Option<K::Shape> {
        self.kernel
            .move_shape(self.side(1).shape, relative, None)
            .ok()
    }

    /// The overlap of the two less their mating threads, and its shape
    /// where there is one; None where the kernel has no answer.
    fn shared(&self, moved: &K::Shape, relative: &Transform) -> Option<(f64, Option<K::Shape>)> {
        let min_volume = self.scene.min_volume;
        let found = self
            .kernel
            .interference_check(&[self.side(0).shape, moved], min_volume)
            .ok()?;
        if !found.uncomputed.is_empty() {
            return None;
        }
        let Some(overlap) = found.pairs.into_iter().next() else {
            return Some((0.0, None));
        };
        let (volume, left) = match &self.scene.threads {
            None => (overlap.volume, None),
            Some(known) => {
                let uid = |i: usize| self.scene.instances[i].uid;
                let sides = [
                    JointSide::new(known, uid(self.a), &Transform::IDENTITY),
                    JointSide::new(known, uid(self.b), relative),
                ];
                let joint = joint_of(self.kernel, &overlap, &sides, min_volume);
                (joint.left_volume(), joint.left)
            }
        };
        let shape = (volume > 0.0).then(|| left.unwrap_or(overlap.shape));
        Some((volume, shape))
    }

    /// The same at `t` with the overlap's middle; the overlap itself is kept
    /// where the judgement of the accepted ones asks for it.
    fn overlap(
        &self,
        t: f64,
        moved: &K::Shape,
        relative: &Transform,
    ) -> Option<(f64, Option<Vec3>)> {
        let (volume, shape) = self.shared(moved, relative)?;
        let middle = shape
            .as_ref()
            .and_then(|shape| self.kernel.mass_properties(shape).ok())
            .map(|found| found.center);
        if let Some(shape) = shape
            && self.scene.accepted.contains(&(self.a, self.b))
        {
            self.scene
                .overlaps
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert((self.a, self.b, key(t)), (volume, shape));
        }
        Some((volume, middle))
    }

    /// The faces nearer than `within` at `t`; None where the kernel cannot
    /// tell.
    fn near(&mut self, t: f64, within: f64) -> Result<Option<&[FaceSeparation]>, Halt> {
        let known = self
            .kept
            .near
            .get(&key(t))
            .is_some_and(|(reach, _)| *reach >= within);
        if !known {
            let Some(relative) = self.relative(t)? else {
                return Ok(None);
            };
            let Some(moved) = self.moved(&relative) else {
                return Ok(None);
            };
            // (A little farther: the next span asks for about the same.)
            let within = within * 1.05;
            let found = self
                .kernel
                .face_separations(self.side(0).shape, &moved, within);
            self.scene.watch.go_on()?;
            let Ok(found) = found else {
                return Ok(None);
            };
            self.kept.near.insert(key(t), (within, found));
        }
        Ok(self
            .kept
            .near
            .get(&key(t))
            .map(|(_, found)| found.as_slice()))
    }

    fn surface(&mut self, side: usize, face: usize) -> Option<SurfaceGeometry> {
        if let Some(known) = self.kept.surfaces[side].get(&face) {
            return known.clone();
        }
        let found = self
            .kernel
            .recognised_face_geometries(self.side(side).shape, &[face])
            .ok()
            .and_then(|found| found.into_iter().next());
        self.kept.surfaces[side].insert(face, found.clone());
        found
    }

    /// How far a face reaches along `axis`, `placed` first; None where the
    /// kernel cannot tell.
    fn reach(
        &mut self,
        side: usize,
        face: usize,
        placed: &Transform,
        axis: Vec3,
    ) -> Option<[f64; 2]> {
        let corners = match self.kept.extents[side].get(&face) {
            Some(known) => known.clone(),
            None => {
                let found: Option<Vec<Vec3>> = self
                    .kernel
                    .face_bounding_boxes(self.side(side).shape, &[face])
                    .ok()
                    .and_then(|found| found.into_iter().next())
                    .flatten()
                    .map(|bounds| bounds.corners().collect());
                self.kept.extents[side].insert(face, found.clone());
                found
            }
        }?;
        Some(
            corners
                .iter()
                .map(|corner| dot(placed.apply_point(*corner), axis))
                .fold([f64::INFINITY, f64::NEG_INFINITY], |[low, high], at| {
                    [low.min(at), high.max(at)]
                }),
        )
    }

    /// Reads the surfaces of these faces at once; false where the kernel
    /// cannot tell them.
    fn read_surfaces(&mut self, side: usize, faces: &[usize]) -> bool {
        let Ok(found) = self
            .kernel
            .recognised_face_geometries(self.side(side).shape, faces)
        else {
            return false;
        };
        let known = &mut self.kept.surfaces[side];
        for (face, surface) in faces.iter().zip(found) {
            known.insert(*face, Some(surface));
        }
        true
    }

    /// Whether the motions `by` move a face's surface along itself, to
    /// `within` mm.
    fn keeps(&mut self, side: usize, face: usize, by: &[Transform], within: f64) -> bool {
        let Some(surface) = self.surface(side, face) else {
            return false;
        };
        let origin = match &surface {
            SurfaceGeometry::Plane { origin, .. }
            | SurfaceGeometry::Cylinder { origin, .. }
            | SurfaceGeometry::Cone { origin, .. } => *origin,
            SurfaceGeometry::Sphere { center, .. } | SurfaceGeometry::Torus { center, .. } => {
                *center
            }
            SurfaceGeometry::Other { .. } => return false,
        };
        let extent = self
            .side(side)
            .corners
            .iter()
            .map(|corner| distance(*corner, origin))
            .fold(0.0, f64::max);
        by.iter()
            .all(|by| keeps_surface(&surface, by, extent, within))
    }

    /// Whether every one of these pairs of faces, the second body at
    /// `start`, stays on the two sides of a layer that nothing moves across:
    /// `axes` are the directions nothing moves along.
    fn layered(
        &mut self,
        faces: &[Vec<usize>; 2],
        start: &Transform,
        axes: &[Vec3],
    ) -> Result<bool, Halt> {
        // How far each face reaches along each axis.
        let mut reaches: Vec<[Vec<[f64; 2]>; 2]> = Vec::with_capacity(axes.len());
        for axis in axes {
            self.scene.watch.go_on()?;
            let mut both = [Vec::new(), Vec::new()];
            for (side, placed) in [&Transform::IDENTITY, start].into_iter().enumerate() {
                for face in &faces[side] {
                    let Some(reach) = self.reach(side, *face, placed, *axis) else {
                        return Ok(false);
                    };
                    both[side].push(reach);
                }
            }
            reaches.push(both);
        }
        for a in 0..faces[0].len() {
            self.scene.watch.go_on()?;
            for b in 0..faces[1].len() {
                let apart = reaches.iter().any(|[of_a, of_b]| {
                    let (a, b) = (of_a[a], of_b[b]);
                    (a[0] - b[1]).max(b[0] - a[1]) >= -FILM
                });
                if !apart {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
}

/// The directions among the axes of both bodies (the second at `start`),
/// the turn's axis and `normals` that nothing moves along (to `within` mm)
/// when the second body moves `by`.
fn still_along(
    start: &Transform,
    by: &[Transform],
    corners: &[Vec3],
    normals: Vec<Vec3>,
    within: f64,
) -> Vec<Vec3> {
    let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    // (Of the motion that shows it best: none does at a half or whole turn.)
    let turn = by
        .iter()
        .map(|by| {
            let r = &by.linear;
            [r[2][1] - r[1][2], r[0][2] - r[2][0], r[1][0] - r[0][1]]
        })
        .max_by(|a, b| dot(*a, *a).total_cmp(&dot(*b, *b)))
        .unwrap_or_default();
    let points: Vec<Vec3> = corners.iter().map(|c| start.apply_point(*c)).collect();
    axes.into_iter()
        .chain(axes.map(|axis| start.apply_vector(axis)))
        .chain([turn])
        .chain(normals)
        .filter_map(unit)
        .filter(|axis| {
            by.iter().all(|by| {
                points
                    .iter()
                    .all(|p| dot(sub(by.apply_point(*p), *p), *axis).abs() <= within)
            })
        })
        .collect()
}

impl<K: Kernel> PairMotion for BodyPair<'_, K> {
    fn movement(&mut self, a: f64, b: f64) -> Result<Option<f64>, Halt> {
        let (Some(a), Some(middle), Some(b)) = (
            self.relative(a)?,
            self.relative(f64::midpoint(a, b))?,
            self.relative(b)?,
        ) else {
            return Ok(None);
        };
        // Seen from either body; both hold.
        let of_b = movement(&a, &middle, &b, &self.side(1).corners);
        let of_a = movement(
            &inverse(&a),
            &inverse(&middle),
            &inverse(&b),
            &self.side(0).corners,
        );
        Ok(Some(of_b.min(of_a)))
    }

    fn surely_apart(&mut self, t: f64) -> Result<Option<f64>, Halt> {
        Ok(self
            .relative(t)?
            .map(|relative| boxes_apart(&self.side(0).bounds, &self.side(1).bounds, &relative)))
    }

    fn measure(&mut self, t: f64) -> Result<Measured, Halt> {
        let Some(relative) = self.relative(t)? else {
            return Ok(Measured::Unknown);
        };
        let Some(moved) = self.moved(&relative) else {
            return Ok(Measured::Unknown);
        };
        let whole = |shape| Selection { shape, name: None };
        let found = self
            .kernel
            .measure_between(&whole(self.side(0).shape), &whole(&moved));
        self.scene.watch.go_on()?;
        let Ok(found) = found else {
            return Ok(Measured::Unknown);
        };
        self.kept
            .places
            .insert(key(t), Place::Closest([found.on_a, found.on_b]));
        if found.distance > TOUCHING && !found.inside {
            return Ok(Measured::Known {
                clearance: found.distance,
                volume: 0.0,
            });
        }
        let overlap = self.overlap(t, &moved, &relative);
        self.scene.watch.go_on()?;
        let Some((volume, middle)) = overlap else {
            return Ok(Measured::Unknown);
        };
        if let Some(middle) = middle {
            self.kept.places.insert(key(t), Place::Overlap(middle));
        }
        Ok(Measured::Known {
            clearance: 0.0,
            volume,
        })
    }

    fn slides(&mut self, a: f64, b: f64, way: f64, keep: f64) -> Result<bool, Halt> {
        // The faces that come closer than `keep` anywhere between are this
        // near at the two ends together.
        let limit = way + 2.0 * keep;
        if !limit.is_finite() {
            return Ok(false);
        }
        let mut pairs: BTreeMap<(usize, usize), [f64; 2]> = BTreeMap::new();
        for (end, t) in [a, b].into_iter().enumerate() {
            let Some(near) = self.near(t, limit)? else {
                return Ok(false);
            };
            for found in near {
                // (Not among those near at an end: farther than `limit`
                // there, so never as near as `keep`.)
                let ends = pairs
                    .entry((found.face_a, found.face_b))
                    .or_insert([f64::INFINITY; 2]);
                ends[end] = ends[end].min(found.distance);
            }
        }
        let (Some(start), Some(middle), Some(end)) = (
            self.relative(a)?,
            self.relative(f64::midpoint(a, b))?,
            self.relative(b)?,
        ) else {
            return Ok(false);
        };
        // How the second body moves in the first one's coordinates, and the
        // first in the second one's.
        let of_b = [&middle, &end].map(|t| t.after(&inverse(&start)));
        let of_a = [&middle, &end].map(|t| inverse(t).after(&start));
        // Two such faces come no closer than `keep` where the motion moves
        // one of them along itself (what lies beside it stays the same), or
        // where they stay on the two sides of a layer that thick which
        // nothing moves across (an arm above the plate it swings over).
        let mut layers: Option<Vec<Vec3>> = None;
        for (&(face_a, face_b), ends) in &pairs {
            if faces_stay_apart(*ends, way, keep)
                || self.keeps(0, face_a, &of_b, ALONG)
                || self.keeps(1, face_b, &of_a, ALONG)
            {
                continue;
            }
            if layers.is_none() {
                let mut normals = Vec::new();
                for &(face_a, face_b) in pairs.keys() {
                    if let Some(SurfaceGeometry::Plane { normal, .. }) = self.surface(0, face_a) {
                        normals.push(normal);
                    }
                    if let Some(SurfaceGeometry::Plane { normal, .. }) = self.surface(1, face_b) {
                        normals.push(start.apply_vector(normal));
                    }
                }
                layers = Some(still_along(
                    &start,
                    &of_b,
                    &self.side(1).corners,
                    normals,
                    ALONG,
                ));
            }
            let apart = layers.iter().flatten().any(|axis| {
                let (Some(a), Some(b)) = (
                    self.reach(0, face_a, &Transform::IDENTITY, *axis),
                    self.reach(1, face_b, &start, *axis),
                ) else {
                    return false;
                };
                (a[0] - b[1]).max(b[0] - a[1]) >= keep - FILM
            });
            if !apart {
                return Ok(false);
            }
        }
        self.scene.watch.go_on()?;
        Ok(true)
    }

    fn slides_throughout(&mut self, positions: &[f64]) -> Result<bool, Halt> {
        let Some((first, others)) = positions.split_first() else {
            return Ok(false);
        };
        let count = |side: usize| self.kernel.face_count(self.side(side).shape).ok();
        let (Some(of_first), Some(of_second)) = (count(0), count(1)) else {
            return Ok(false);
        };
        if of_first + of_second > MOST_SLIDING_FACES {
            return Ok(false);
        }
        let Some(start) = self.relative(*first)? else {
            return Ok(false);
        };
        // How the second body moves from the start in the first one's
        // coordinates, and the first in the second one's.
        let back = inverse(&start);
        let mut of_b = Vec::with_capacity(others.len());
        let mut of_a = Vec::with_capacity(others.len());
        for t in others {
            let Some(at) = self.relative(*t)? else {
                return Ok(false);
            };
            of_b.push(at.after(&back));
            of_a.push(inverse(&at).after(&start));
        }
        let faces: [Vec<usize>; 2] = [(0..of_first).collect(), (0..of_second).collect()];
        for (side, faces) in faces.iter().enumerate() {
            if !self.read_surfaces(side, faces) {
                return Ok(false);
            }
            self.scene.watch.go_on()?;
        }
        // As in `slides`, but of all faces, from the start to every position,
        // and no farther off than an overlap that is only a touch is thick:
        // no measurement at the positions tells a drift.
        let moving = [(0, &of_b), (1, &of_a)].map(|(side, by)| {
            faces[side]
                .iter()
                .copied()
                .filter(|face| !self.keeps(side, *face, by, FILM))
                .collect::<Vec<usize>>()
        });
        if moving.iter().any(Vec::is_empty) {
            return Ok(true);
        }
        let mut normals: Vec<Vec3> = Vec::new();
        for (side, placed) in [&Transform::IDENTITY, &start].into_iter().enumerate() {
            for face in &faces[side] {
                if let Some(SurfaceGeometry::Plane { normal, .. }) = self.surface(side, *face) {
                    let normal = placed.apply_vector(normal);
                    if !normals.iter().any(|known| parallel(*known, normal)) {
                        normals.push(normal);
                    }
                }
            }
        }
        let axes = still_along(&start, &of_b, &self.side(1).corners, normals, FILM);
        self.layered(&moving, &start, &axes)
    }
}

/// Whether two unit vectors lie along one line.
fn parallel(a: Vec3, b: Vec3) -> bool {
    let across = cross(a, b);
    dot(across, across) <= 1e-24
}

// ---------------------------------------------------------------------
// The accepted overlaps (mitcad#7242).

/// What the design's accepted overlaps say of a pair over the motion.
struct Judged {
    verdict: Verdict,
    /// The position it is said of; of an accepted pair its largest overlap.
    at: f64,
}

impl<K: Kernel> BodyPair<'_, K> {
    /// What `records` say of the pair's overlap at `t`.
    fn verdict(
        &self,
        records: &[ResolvedOverlap],
        sides: &[OverlapSide<'_, K::Shape>],
        t: f64,
    ) -> Verdict {
        // (A check that was stopped has no answer there.)
        let Ok(Some(relative)) = self.relative(t) else {
            return Verdict::Unmeasured;
        };
        let Some(moved) = self.moved(&relative) else {
            return Verdict::Unmeasured;
        };
        // What the search measured there.
        let known = self
            .scene
            .overlaps
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&(self.a, self.b, key(t)));
        let shared = known
            .map(|(volume, overlap)| (volume, Some(overlap)))
            .or_else(|| self.shared(&moved, &relative));
        let Some((volume, Some(overlap))) = shared else {
            return Verdict::Unmeasured;
        };
        let both = [
            sides[self.a].moved(self.side(0).shape, &Transform::IDENTITY),
            sides[self.b].moved(&moved, &relative),
        ];
        judge(self.kernel, records, &both, &overlap, volume).unwrap_or(Verdict::Unmeasured)
    }

    /// What `records` say of the pair over the motion, asked at `positions`,
    /// the largest overlap first: accepted when it is at every one, else
    /// what is said where it is not.
    fn judged(
        &self,
        records: &[ResolvedOverlap],
        sides: &[OverlapSide<'_, K::Shape>],
        positions: &[f64],
    ) -> Option<Judged> {
        let mut found: Option<Judged> = None;
        for &at in positions {
            let verdict = self.verdict(records, sides, at);
            let Verdict::Accepted { depth: there, .. } = verdict else {
                return Some(Judged { verdict, at });
            };
            match &mut found {
                Some(Judged {
                    verdict: Verdict::Accepted { depth, .. },
                    ..
                }) => *depth = depth.max(there),
                _ => found = Some(Judged { verdict, at }),
            }
        }
        found
    }
}

/// Each body where it was made, for the accepted overlaps; a pair's position
/// moves it from there.
fn overlap_sides<'a, K: Kernel>(
    doc: &Document<K>,
    scene: &'a Scene<'a, K>,
) -> Vec<OverlapSide<'a, K::Shape>> {
    scene
        .instances
        .iter()
        .map(|instance| OverlapSide::new(doc, instance, instance.shape, &Transform::IDENTITY))
        .collect()
}

/// Which of the `pairs` the records are about.
fn accepted_pairs<K: Kernel>(
    doc: &Document<K>,
    scene: &Scene<'_, K>,
    records: &[ResolvedOverlap],
    pairs: &[(usize, usize)],
) -> BTreeSet<(usize, usize)> {
    if records.is_empty() {
        return BTreeSet::new();
    }
    let sides = overlap_sides(doc, scene);
    pairs
        .iter()
        .copied()
        .filter(|(a, b)| {
            let both =
                [*a, *b].map(|i| sides[i].moved(scene.bodies[i].shape, &Transform::IDENTITY));
            !records_about(records, &both).is_empty()
        })
        .collect()
}

/// What the design's accepted overlaps say of the pairs that overlap
/// somewhere in the motion, by their places in `searched`; nothing of a pair
/// that no record is about.
fn judged_pairs<K: Kernel>(
    doc: &Document<K>,
    scene: &Scene<'_, K>,
    records: &[ResolvedOverlap],
    searched: &[Searched],
) -> BTreeMap<usize, Judged> {
    if scene.accepted.is_empty() {
        return BTreeMap::new();
    }
    let sides = overlap_sides(doc, scene);
    let asked: Vec<(usize, usize, usize, Vec<f64>)> = searched
        .iter()
        .enumerate()
        .filter(|(_, pair)| scene.accepted.contains(&(pair.a, pair.b)))
        .map(|(i, pair)| {
            let worst = key(pair.found.deepest.map_or(0.0, |deepest| deepest.at));
            let mut positions: Vec<f64> = pair.search.overlaps().iter().map(|at| at.at).collect();
            positions.sort_by_key(|t| key(*t) != worst);
            (i, pair.a, pair.b, positions)
        })
        .collect();
    on_threads(
        doc.kernel(),
        &scene.watch.check,
        asked.len(),
        |kernel, at| {
            let (i, a, b, positions) = &asked[at];
            let pair = BodyPair {
                scene,
                kernel,
                a: *a,
                b: *b,
                kept: Kept::default(),
            };
            Some((*i, pair.judged(records, &sides, positions)?))
        },
    )
    .into_iter()
    .collect()
}

// ---------------------------------------------------------------------
// The check.

/// A pair and what its search found.
struct Searched {
    a: usize,
    b: usize,
    search: PairSearch,
    found: PairFound,
    kept: Kept,
}

/// `work` done for 0..count with a fork of `kernel` of the thread's own, on
/// as many threads as the machine has; here where the kernel cannot fork.
/// The results in no order. `monitor` interrupts the kernel.
fn on_threads<K: Kernel, R: Send>(
    kernel: &K,
    monitor: &Arc<RecomputeMonitor>,
    count: usize,
    work: impl Fn(&K, usize) -> Option<R> + Sync,
) -> Vec<R> {
    let threads = std::thread::available_parallelism()
        .map_or(1, std::num::NonZeroUsize::get)
        .min(MOST_THREADS)
        .min(count);
    let forks: Vec<K> = if threads > 1 {
        (0..threads).map_while(|_| kernel.fork()).collect()
    } else {
        Vec::new()
    };
    let next = AtomicUsize::new(0);
    let run = |kernel: &K| {
        kernel.interruptible(monitor, || {
            let mut done = Vec::new();
            loop {
                let at = next.fetch_add(1, Ordering::Relaxed);
                if at >= count {
                    break done;
                }
                done.extend(work(kernel, at));
            }
        })
    };
    std::thread::scope(|scope| {
        let run = &run;
        let workers: Vec<_> = forks
            .into_iter()
            .filter_map(|fork| {
                ThreadBuilder::new()
                    .name("mitcad-motion-check".to_owned())
                    .stack_size(STACK)
                    .spawn_scoped(scope, move || fork.worker_thread(|| run(&fork)))
                    .ok()
            })
            .collect();
        // (No fork, or no thread to be had: everything here.)
        let here = if workers.is_empty() {
            run(kernel)
        } else {
            Vec::new()
        };
        workers
            .into_iter()
            .flat_map(|worker| {
                worker
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .chain(here)
            .collect()
    })
}

/// The bodies of a check with their boxes; an empty body is none.
fn checked_bodies<'a, K: Kernel>(
    kernel: &K,
    instances: &'a [CheckedInstance<'a, K::Shape>],
    paths: &mut Vec<Vec<OccurrenceUid>>,
) -> Result<Vec<Option<Checked<'a, K::Shape>>>, ApiError> {
    let mut known: BTreeMap<&[OccurrenceUid], usize> = BTreeMap::new();
    instances
        .iter()
        .map(|instance| {
            let bounds = kernel
                .enclosing_box(instance.shape)
                .map_err(|e| ApiError(format!("interference: {e}")))?;
            let of = instance.occurrence.0.as_slice();
            let path = (!of.is_empty()).then(|| {
                *known.entry(of).or_insert_with(|| {
                    paths.push(of.to_vec());
                    paths.len() - 1
                })
            });
            Ok(bounds.map(|bounds| Checked {
                shape: instance.shape,
                name: &instance.name,
                path,
                fixed: instance.placed,
                corners: bounds.corners().collect(),
                bounds,
                area: OnceLock::new(),
            }))
        })
        .collect()
}

/// Where the motion cannot be made, with why, each to [`EDGE`] of its
/// length and no shorter than it is.
fn failed_ranges<K: Kernel>(
    poses: &Poses<K>,
    positions: &[f64],
    length: f64,
) -> Result<Vec<(Range, String)>, ModelError> {
    let mut failed: Vec<(Range, String)> = Vec::new();
    for w in positions.windows(2) {
        let (from, to) = (w[0], w[1]);
        let ends = [poses.at(from)?.failed.clone(), poses.at(to)?.failed.clone()];
        let (range, why) = match ends {
            [None, None] => continue,
            [Some(why), Some(_)] => (Range { from, to }, why),
            [one, other] => {
                let (clear, hit) = if one.is_some() {
                    (to, from)
                } else {
                    (from, to)
                };
                let (clear, _) = bisect(
                    clear,
                    hit,
                    |clear, hit| Ok::<_, ModelError>((hit - clear).abs() <= length * EDGE),
                    |t| Ok(poses.at(t)?.failed.is_some()),
                )?;
                let range = Range {
                    from: clear.min(hit),
                    to: clear.max(hit),
                };
                (range, one.or(other).unwrap_or_default())
            }
        };
        match failed.last_mut() {
            Some((last, _)) if range.from <= last.to => last.to = last.to.max(range.to),
            _ => failed.push((range, why)),
        }
    }
    Ok(failed)
}

/// `ranges` without those `taken` out, what is shorter than `least` left
/// away.
fn without(ranges: &[Range], taken: &[(Range, String)], least: f64) -> Vec<Range> {
    let mut left = ranges.to_vec();
    for (cut, _) in taken {
        left = left
            .into_iter()
            .flat_map(|range| {
                if cut.to <= range.from || cut.from >= range.to {
                    return vec![range];
                }
                [
                    Range {
                        from: range.from,
                        to: cut.from,
                    },
                    Range {
                        from: cut.to,
                        to: range.to,
                    },
                ]
                .into_iter()
                .filter(|rest| rest.to - rest.from > least)
                .collect()
            })
            .collect();
    }
    left
}

/// The box (in the design) a body stays in over the motion.
fn swept(places: &[Transform], ways: &[f64], corners: &[Vec3]) -> BoundingBox {
    let mut low = [f64::INFINITY; 3];
    let mut high = [f64::NEG_INFINITY; 3];
    for place in places {
        for corner in corners {
            let p = place.apply_point(*corner);
            low = std::array::from_fn(|i| low[i].min(p[i]));
            high = std::array::from_fn(|i| high[i].max(p[i]));
        }
    }
    // Between two positions a point is at most half its way from one.
    let beside = ways.iter().copied().fold(0.0, f64::max) / 2.0;
    BoundingBox {
        min: low.map(|v| v - beside),
        max: high.map(|v| v + beside),
    }
}

/// What the grid tells of the bodies: which pairs move against each other,
/// and how far their boxes stay apart.
struct Broad {
    /// The pairs whose boxes come near each other.
    near: Vec<(usize, usize)>,
    /// The others with the distance their boxes keep.
    far: Vec<(usize, usize, f64)>,
}

fn broad<K: Kernel>(
    bodies: &[Checked<'_, K::Shape>],
    poses: &Poses<K>,
    grid: &[f64],
    wanted: f64,
) -> Result<Broad, ModelError> {
    // (Where the motion cannot be made is told by itself.)
    let mut placed: Vec<Arc<MotionPose>> = Vec::with_capacity(grid.len());
    let mut middles: Vec<Option<Arc<MotionPose>>> = Vec::with_capacity(grid.len());
    for (i, t) in grid.iter().enumerate() {
        let pose = poses.at(*t)?;
        if pose.failed.is_some() {
            continue;
        }
        placed.push(pose);
        middles.push(match grid.get(i + 1) {
            Some(next) if poses.at(*next)?.failed.is_none() => {
                Some(poses.at(f64::midpoint(*t, *next))?).filter(|pose| pose.failed.is_none())
            }
            _ => None,
        });
    }
    let places: Vec<Vec<Transform>> = bodies
        .iter()
        .map(|body| placed.iter().map(|pose| body.placed(pose)).collect())
        .collect();
    let farthest = |body: &Checked<'_, K::Shape>, places: &mut dyn Iterator<Item = Transform>| {
        let Some(first) = places.next() else {
            return 0.0;
        };
        let first: Vec<Vec3> = body.corners.iter().map(|c| first.apply_point(*c)).collect();
        places
            .flat_map(|place| {
                body.corners
                    .iter()
                    .zip(&first)
                    .map(|(corner, was)| distance(place.apply_point(*corner), *was))
                    .collect::<Vec<_>>()
            })
            .fold(0.0, f64::max)
    };
    let still: Vec<bool> = bodies
        .iter()
        .zip(&places)
        .map(|(body, places)| farthest(body, &mut places.iter().copied()) <= TOGETHER)
        .collect();
    let boxes: Vec<BoundingBox> = bodies
        .iter()
        .zip(&places)
        .map(|(body, places)| {
            let ways: Vec<f64> = middles
                .iter()
                .enumerate()
                .filter_map(|(i, middle)| {
                    let middle = body.placed(middle.as_ref()?);
                    Some(movement(
                        &places[i],
                        &middle,
                        places.get(i + 1)?,
                        &body.corners,
                    ))
                })
                .collect();
            swept(places, &ways, &body.corners)
        })
        .collect();
    let mut found = Broad {
        near: Vec::new(),
        far: Vec::new(),
    };
    for a in 0..bodies.len() {
        for b in a + 1..bodies.len() {
            let same = bodies[a].path.is_some() && bodies[a].path == bodies[b].path;
            if same || (still[a] && still[b]) {
                continue;
            }
            let mut against = places[a]
                .iter()
                .zip(&places[b])
                .map(|(a, b)| inverse(a).after(b));
            if !still[a] && !still[b] && farthest(&bodies[b], &mut against) <= TOGETHER {
                continue;
            }
            let apart = distance_between(&boxes[a], &boxes[b]);
            if apart > wanted.max(TOUCHING) {
                found.far.push((a, b, apart));
            } else {
                found.near.push((a, b));
            }
        }
    }
    Ok(found)
}

/// The distance of two boxes along the axes.
fn distance_between(a: &BoundingBox, b: &BoundingBox) -> f64 {
    (0..3)
        .map(|i| (b.min[i] - a.max[i]).max(a.min[i] - b.max[i]).max(0.0))
        .map(|gap| gap * gap)
        .sum::<f64>()
        .sqrt()
}

/// Checks `instances` against each other over the motion; `targets` are the
/// bodies as the query names them, for the check it can be kept as.
pub(super) fn over_motion<K: Kernel>(
    doc: &Document<K>,
    instances: &[CheckedInstance<'_, K::Shape>],
    targets: Vec<InterferenceBody>,
    threads: bool,
    min_volume: f64,
    ask: &MotionCheck,
) -> Result<Value, ApiError> {
    let mut def = InterferenceAnalysis {
        bodies: targets,
        threads,
        motion: Some(doc.kept_motion(&ask.motion)),
        clearance: ask.clearance,
        checked: None,
    };
    def.check().map_err(ApiError)?;
    let range = doc.motion_range(&ask.motion)?;
    def.checked = doc.checked_state(&def);
    let kernel = doc.kernel();
    let watch = Watch::new(doc.monitor(), ask.time_limit);
    if let Some(job) = &watch.job {
        job.test_pause();
    }

    let mut paths = Vec::new();
    let bodies = checked_bodies(kernel, instances, &mut paths)?;
    let (instances, bodies): (Vec<&CheckedInstance<'_, K::Shape>>, Vec<_>) = instances
        .iter()
        .zip(bodies)
        .filter_map(|(instance, body)| Some((instance, body?)))
        .unzip();
    let mut poser = doc.motion_poser(range.clone(), paths, Some(&watch.check))?;
    let moving = motion_name(doc, &ask.motion);
    let steps = usize::try_from(ask.steps.max(LEAST_STEPS)).unwrap_or(usize::MAX);
    let grid = poser.grid(ask.steps, &mut |made| {
        watch.progress(&moving, made, steps);
        watch.halted().is_some()
    });
    let mut answer = json!({
        "bodies": instances.len(),
        "motion": motion_json(doc, &ask.motion, &range),
        "clearance": ask.clearance,
        "clear": false,
        "pairs": [],
    });
    let known = threads.then(|| {
        let uids: BTreeSet<_> = instances.iter().map(|instance| instance.uid).collect();
        doc.mating_threads_on(&uids)
    });
    let mut scene = Scene {
        bodies,
        instances: &instances,
        poses: Poses {
            poser: Mutex::new(poser),
            made: RwLock::default(),
        },
        watch,
        threads: known,
        min_volume,
        accepted: BTreeSet::new(),
        overlaps: Mutex::default(),
    };
    let prepared = grid.and_then(|grid| {
        if scene.watch.halted().is_some() {
            return Err(ModelError::Cancelled);
        }
        let positions: Vec<f64> = grid
            .windows(2)
            .flat_map(|w| [w[0], f64::midpoint(w[0], w[1])])
            .chain(grid.last().copied())
            .collect();
        let failed = failed_ranges(&scene.poses, &positions, range.length())?;
        let broad = broad(&scene.bodies, &scene.poses, &grid, ask.clearance)?;
        Ok((grid, failed, broad))
    });
    let (grid, failed, broad) = match (prepared, scene.watch.halted()) {
        (Ok(prepared), _) => prepared,
        // Out of time before a pair was looked at.
        (Err(_), Some(Halt::Time)) => {
            answer["stopped"] = stopped_json(Halt::Time, 0, None);
            answer["check"] = json!(AnalysisDef::Interference(def));
            return Ok(answer);
        }
        (Err(e), _) => return Err(e.into()),
    };
    if let [(whole, why)] = failed.as_slice()
        && whole.to - whole.from >= range.length()
    {
        return Err(ApiError(why.clone()));
    }
    if broad.near.is_empty() && broad.far.is_empty() {
        return Err(ApiError(
            "the motion moves none of these bodies against another".to_owned(),
        ));
    }
    // What of the motion the design accepts (mitcad#7242).
    let records = doc.resolved_overlaps();
    scene.accepted = accepted_pairs(doc, &scene, &records, &broad.near);
    let settings = |kernel: &K, a: usize, b: usize| {
        let area = scene.bodies[a]
            .area(kernel)
            .min(scene.bodies[b].area(kernel));
        PairSettings {
            length: range.length(),
            wanted: ask.clearance,
            min_volume: min_volume.max(area * FILM),
            area,
            tolerance: TOLERANCE,
            graze: GRAZE,
            most_probes: MOST_PROBES,
        }
    };
    let search_pair = |kernel: &K, a: usize, b: usize| {
        let mut pair = BodyPair {
            scene: &scene,
            kernel,
            a,
            b,
            kept: Kept::default(),
        };
        let mut search = PairSearch::new(settings(kernel, a, b));
        let found = search.run(&mut pair, &grid);
        Searched {
            a,
            b,
            search,
            found,
            kept: pair.kept,
        }
    };
    let total = broad.near.len();
    let begun = AtomicUsize::new(0);
    let mut searched = on_threads(kernel, &scene.watch.check, total, |kernel, at| {
        let (a, b) = broad.near[at];
        if scene.watch.halted().is_some() {
            return None;
        }
        let name = format!("{} / {}", scene.bodies[a].name, scene.bodies[b].name);
        scene
            .watch
            .progress(&name, begun.fetch_add(1, Ordering::Relaxed) + 1, total);
        Some(search_pair(kernel, a, b))
    });
    searched.sort_by_key(|pair| (pair.a, pair.b));

    let view = Answering {
        doc,
        scene: &scene,
        range: &range,
    };
    let judged = judged_pairs(doc, &scene, &records, &searched);
    let mut taken: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut accepted: Vec<(usize, Value)> = Vec::new();
    let mut listed: Vec<(f64, f64, Value)> = Vec::new();
    let mut overlapping: Vec<Value> = Vec::new();
    for (i, pair) in searched.iter().enumerate() {
        let (worst, mut value) = if let Some((volume, clearance, value)) = view.listed(pair) {
            (Some((volume, clearance)), value)
        } else if let Some(value) = view.overlapping(pair) {
            (None, value)
        } else {
            continue;
        };
        if let Some(judged) = judged.get(&i) {
            if let Some(by) = judged.verdict.write(doc, &records, &mut value) {
                accepted.push((by, value));
                taken.insert((pair.a, pair.b));
                continue;
            }
            if value["grown"].is_object() {
                value["grown"]["at"] = json!(range.value(judged.at) + 0.0);
            }
        }
        match worst {
            Some((volume, clearance)) => listed.push((volume, clearance, value)),
            None => overlapping.push(value),
        }
    }
    accepted.sort_by_key(|(by, _)| *by);
    // The largest overlap first, then the smallest clearance.
    listed.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.total_cmp(&b.1)));
    let touching = searched
        .iter()
        .filter(|pair| pair.found.start == Start::Touching)
        .count();
    let whole = |pair: &Searched| pair.found.halted.is_none();
    let checked = searched.iter().filter(|pair| whole(pair)).count() + broad.far.len();
    let mut unchecked: Vec<Value> = failed
        .iter()
        .map(|(part, why)| {
            let mut value = view.range_json(*part);
            value["reason"] = json!("motion");
            value["message"] = json!(why);
            value
        })
        .collect();
    for pair in searched.iter().filter(|pair| whole(pair)) {
        for part in without(&pair.found.unchecked, &failed, 3.0 * EDGE * range.length()) {
            let mut value = view.pair(pair);
            let ends = view.range_json(part);
            value["from"] = ends["from"].clone();
            value["to"] = ends["to"].clone();
            value["reason"] = json!("close");
            value["message"] = json!(TOO_CLOSE);
            unchecked.push(value);
        }
    }

    // Nothing to list: how close the bodies come, those that are meant to
    // overlap left out.
    if listed.is_empty() && scene.watch.halted().is_none() {
        searched.retain(|pair| !taken.contains(&(pair.a, pair.b)));
        let least = least_of_all(&scene, kernel, &broad, searched, &search_pair);
        if let Some((pair, at)) = least {
            let mut value = view.pair(&pair);
            value["distance"] = json!(at.value);
            view.place(&pair, at, &mut value);
            answer["least"] = value;
        }
    }
    let halted = scene.watch.halted();
    answer["clear"] = json!(
        listed.is_empty() && overlapping.is_empty() && unchecked.is_empty() && halted.is_none()
    );
    answer["pairs"] = listed.into_iter().map(|(_, _, value)| value).collect();
    answer["overlapping"] = Value::Array(overlapping);
    if !accepted.is_empty() {
        answer["accepted"] = accepted.into_iter().map(|(_, value)| value).collect();
    }
    answer["touching"] = json!(touching);
    answer["unchecked"] = Value::Array(unchecked);
    answer["checked"] = json!(checked);
    answer["of"] = json!(total + broad.far.len());
    answer["positions"] = json!(scene.poses.made());
    if let Some(halt) = halted {
        let why = scene.watch.job.as_ref().and_then(|job| job.cancel_reason());
        answer["stopped"] = stopped_json(halt, checked, why);
    }
    answer["check"] = json!(AnalysisDef::Interference(def));
    Ok(answer)
}

/// Why a span of a pair is told.
const TOO_CLOSE: &str = "The two are too close to each other there to rule a collision out.";

/// The smallest clearance of the pairs clear at the start, with its pair:
/// the pairs that can come nearest first, the others left as soon as they
/// cannot come nearer than the nearest found.
fn least_of_all<'a, K: Kernel>(
    scene: &'a Scene<'a, K>,
    kernel: &K,
    broad: &Broad,
    searched: Vec<Searched>,
    search_pair: &(impl Fn(&K, usize, usize) -> Searched + Sync),
) -> Option<(Searched, At)> {
    struct Candidate {
        a: usize,
        b: usize,
        at_least: f64,
        searched: Mutex<Option<Searched>>,
    }
    fn pair_of<'a, K: Kernel>(
        scene: &'a Scene<'a, K>,
        kernel: &'a K,
        searched: &mut Searched,
    ) -> BodyPair<'a, K> {
        BodyPair {
            scene,
            kernel,
            a: searched.a,
            b: searched.b,
            kept: std::mem::take(&mut searched.kept),
        }
    }
    let mut candidates: Vec<Candidate> = broad
        .far
        .iter()
        .map(|(a, b, apart)| Candidate {
            a: *a,
            b: *b,
            at_least: *apart,
            searched: Mutex::new(None),
        })
        .collect();
    let mut nearest = f64::INFINITY;
    for mut searched in searched {
        if !matches!(searched.found.start, Start::Clear | Start::Unknown) {
            continue;
        }
        if let Some(least) = searched.found.least {
            nearest = nearest.min(least.value);
        }
        let mut pair = pair_of(scene, kernel, &mut searched);
        let at_least = searched.search.least_possible(&mut pair).unwrap_or(0.0);
        searched.kept = pair.kept;
        candidates.push(Candidate {
            a: searched.a,
            b: searched.b,
            at_least,
            searched: Mutex::new(Some(searched)),
        });
    }
    candidates.sort_by(|x, y| {
        x.at_least
            .total_cmp(&y.at_least)
            .then((x.a, x.b).cmp(&(y.a, y.b)))
    });
    let best = Mutex::new(nearest);
    let nearest = || *best.lock().unwrap_or_else(PoisonError::into_inner);
    let count = candidates.len();
    let mut found = on_threads(kernel, &scene.watch.check, count, |kernel, at| {
        let candidate = &candidates[at];
        if scene.watch.halted().is_some() {
            return None;
        }
        let known = candidate
            .searched
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        // (One that was measured already may hold the nearest.)
        let measured = known
            .as_ref()
            .and_then(|searched| searched.found.least)
            .is_some_and(|least| least.value <= nearest());
        if !measured && candidate.at_least >= nearest() {
            return None;
        }
        let name = |i: usize| scene.bodies[i].name;
        scene.watch.progress(
            &format!("{} / {}", name(candidate.a), name(candidate.b)),
            at + 1,
            count,
        );
        let mut searched = known.unwrap_or_else(|| search_pair(kernel, candidate.a, candidate.b));
        let mut pair = pair_of(scene, kernel, &mut searched);
        let least = searched.search.least(&mut pair, &nearest);
        searched.kept = pair.kept;
        // A halt leaves what was measured before it.
        let least = least.unwrap_or(searched.found.least)?;
        let mut best = best.lock().unwrap_or_else(PoisonError::into_inner);
        *best = best.min(least.value);
        Some((searched, least))
    });
    found.sort_by(|(p, x), (q, y)| {
        x.value
            .total_cmp(&y.value)
            .then((p.a, p.b).cmp(&(q.a, q.b)))
    });
    found.into_iter().next()
}

// ---------------------------------------------------------------------
// The answer.

/// What the bodies are placed along, in a progress line.
fn motion_name<K: Kernel>(doc: &Document<K>, motion: &CheckedMotion) -> String {
    match motion {
        CheckedMotion::Study(study) => study.study.clone(),
        CheckedMotion::Joint(joint) => doc
            .feature(joint.joint)
            .map_or_else(String::new, |f| f.name.clone()),
    }
}

fn motion_json<K: Kernel>(doc: &Document<K>, motion: &CheckedMotion, range: &MotionRange) -> Value {
    let mut value = match motion {
        CheckedMotion::Study(study) => json!({"study": study.study}),
        CheckedMotion::Joint(joint) => {
            let mut value = json!({
                "joint": joint.joint,
                "joint_name": motion_name(doc, motion),
                "motion": joint.motion,
            });
            if let Some(occurrence) = joint.occurrence {
                value["occurrence"] = json!(occurrence);
                value["occurrence_name"] = json!(doc.assembly().occurrence_name(occurrence));
            }
            value
        }
    };
    value["from"] = json!(range.from);
    value["to"] = json!(range.to);
    value["unit"] = json!(range.unit.as_str());
    value
}

fn stopped_json(halt: Halt, checked: usize, why: Option<String>) -> Value {
    let (reason, words) = match halt {
        Halt::Cancelled => ("cancelled", "The check was canceled"),
        Halt::Time => ("time", "The time for the check was over"),
    };
    json!({
        "reason": reason,
        "checked": checked,
        "message": why.unwrap_or_else(|| format!("{words} before every pair was checked.")),
    })
}

struct Answering<'a, K: Kernel> {
    doc: &'a Document<K>,
    scene: &'a Scene<'a, K>,
    range: &'a MotionRange,
}

impl<K: Kernel> Answering<'_, K> {
    fn pair(&self, pair: &Searched) -> Value {
        let of = &self.scene.instances;
        pair_json(self.doc, of[pair.a], of[pair.b])
    }

    /// A range in the joint's units or the study's steps, as the motion
    /// goes: `from` is where it begins.
    fn range_json(&self, range: Range) -> Value {
        json!({
            "from": self.range.value(range.from) + 0.0,
            "to": self.range.value(range.to) + 0.0,
        })
    }

    /// Where the pair is at `at`, and what is there, in the design's
    /// coordinates at that position: `points` closest to each other, or the
    /// `center` of the overlap.
    fn place(&self, pair: &Searched, at: At, value: &mut Value) {
        value["at"] = json!(self.range.value(at.at) + 0.0);
        let Some(place) = pair.kept.places.get(&key(at.at)) else {
            return;
        };
        let Ok(pose) = self.scene.poses.at(at.at) else {
            return;
        };
        let placed = self.scene.bodies[pair.a].placed(&pose);
        match place {
            Place::Closest(points) => {
                value["points"] = json!(points.map(|p| placed.apply_point(p)));
            }
            Place::Overlap(middle) => value["center"] = json!(placed.apply_point(*middle)),
        }
    }

    /// A pair that collides or is closer than wanted, with its overlap and
    /// its clearance to sort by.
    fn listed(&self, pair: &Searched) -> Option<(f64, f64, Value)> {
        let found = &pair.found;
        let mut value = self.pair(pair);
        let (kind, ranges) = if found.collides.is_empty() {
            ("close", &found.close)
        } else {
            ("collides", &found.collides)
        };
        let first = ranges.first()?;
        value["kind"] = json!(kind);
        value["first"] = json!(self.range.value(first.from) + 0.0);
        value["ranges"] = merged(ranges.clone())
            .into_iter()
            .map(|range| self.range_json(range))
            .collect();
        if kind == "collides" {
            let deepest = found.deepest?;
            value["volume"] = json!(deepest.value);
            if let Start::Overlapping(before) = found.start {
                value["volume_at_start"] = json!(before);
            }
            self.place(pair, deepest, &mut value);
            Some((deepest.value, 0.0, value))
        } else {
            let least = found.least?;
            value["distance"] = json!(least.value);
            self.place(pair, least, &mut value);
            Some((0.0, least.value, value))
        }
    }

    /// A pair that overlaps from the start, no more than there.
    fn overlapping(&self, pair: &Searched) -> Option<Value> {
        let Start::Overlapping(volume) = pair.found.start else {
            return None;
        };
        let mut value = self.pair(pair);
        value["volume"] = json!(volume);
        self.place(
            pair,
            At {
                at: 0.0,
                value: volume,
            },
            &mut value,
        );
        Some(value)
    }
}

/// The answer as text (`mitcad-cli analyze`); `side` names a pair's body.
pub(super) fn motion_text(answer: &Value, side: impl Fn(&Value, usize) -> String) -> String {
    let motion = &answer["motion"];
    let unit = motion["unit"].as_str().unwrap_or_default();
    let at = |value: &Value| {
        let value = value.as_f64().unwrap_or(0.0);
        match unit {
            "rad" => format!("{:.3}\u{b0}", value.to_degrees() + 0.0),
            "mm" => format!("{:.3} mm", value + 0.0),
            _ => format!("step {:.2}", value + 0.0),
        }
    };
    let pair = |value: &Value| format!("{} and {}", side(value, 0), side(value, 1));
    let list = |key: &str| answer[key].as_array().cloned().unwrap_or_default();
    let mut text = String::new();
    let name = motion["study"]
        .as_str()
        .or_else(|| motion["joint_name"].as_str())
        .unwrap_or_default();
    let _ = writeln!(
        text,
        "Motion: {name}, {} to {}",
        at(&motion["from"]),
        at(&motion["to"])
    );
    let pairs = list("pairs");
    let count = |kind: &str| pairs.iter().filter(|pair| pair["kind"] == kind).count();
    let _ = writeln!(text, "Collisions: {}", count("collides"));
    let close = count("close");
    if close > 0 {
        let _ = writeln!(text, "Closer than wanted: {close}");
    }
    for found in &pairs {
        let ranges: Vec<String> = found["ranges"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|range| format!("{} to {}", at(&range["from"]), at(&range["to"])))
            .collect();
        let worst = match found["volume"].as_f64() {
            Some(volume) => format!("{volume:.3} mm3"),
            None => format!("{:.3} mm", found["distance"].as_f64().unwrap_or(0.0)),
        };
        let _ = writeln!(
            text,
            "  {}: first at {}, {}; {worst} at {}",
            pair(found),
            at(&found["first"]),
            ranges.join(", "),
            at(&found["at"])
        );
        if let Some(line) = grown_line(found) {
            let _ = writeln!(text, "    {line}");
        }
    }
    let overlapping = list("overlapping");
    if !overlapping.is_empty() {
        let _ = writeln!(text, "Overlapping from the start: {}", overlapping.len());
        for found in &overlapping {
            let volume = found["volume"].as_f64().unwrap_or(0.0);
            let _ = writeln!(text, "  {}: {volume:.3} mm3", pair(found));
            if let Some(line) = grown_line(found) {
                let _ = writeln!(text, "    {line}");
            }
        }
    }
    let accepted = list("accepted");
    if !accepted.is_empty() {
        for line in accepted_lines(&accepted, &side) {
            let _ = writeln!(text, "{line}");
        }
    }
    for part in list("unchecked") {
        let who = if part["a"].is_null() {
            String::new()
        } else {
            format!("{}: ", pair(&part))
        };
        let _ = writeln!(
            text,
            "Not checked: {who}{} to {}",
            at(&part["from"]),
            at(&part["to"])
        );
    }
    if let Some(message) = answer["stopped"]["message"].as_str() {
        let _ = writeln!(text, "Stopped: {message}");
    }
    let least = &answer["least"];
    if let Some(distance) = least["distance"].as_f64() {
        let _ = writeln!(
            text,
            "Least clearance: {distance:.3} mm, {} at {}",
            pair(least),
            at(&least["at"])
        );
    }
    if answer["clear"] == true {
        let _ = writeln!(text, "Clear over the whole motion.");
    }
    text
}

// ---------------------------------------------------------------------
// One position of a motion.

/// The `motion_pose` query: where a motion puts the occurrences at a
/// position.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MotionPoseQuery {
    motion: MotionInput,
    /// The joint's value (mm, radians) or the study's step.
    at: f64,
}

/// The position `at` of a range, refused outside it.
fn position_in(range: &MotionRange, at: f64) -> Result<f64, ApiError> {
    let (low, high) = (range.from.min(range.to), range.from.max(range.to));
    // (An end as a file or a caller rounds it.)
    let beside = 1e-6 * range.length().max(1.0);
    if !(low - beside..=high + beside).contains(&at) {
        return Err(ApiError(
            "the position is not in the range of the motion".to_owned(),
        ));
    }
    Ok(range.position(at))
}

pub(super) fn motion_pose<K: Kernel>(
    doc: &Document<K>,
    query: &MotionPoseQuery,
) -> Result<Value, ApiError> {
    let range = doc.motion_range(&checked_motion(doc, &query.motion)?)?;
    let position = position_in(&range, query.at)?;
    let mut poser = doc.motion_poser(range, Vec::new(), None)?;
    let placements: Vec<Value> = poser
        .placements(position)?
        .iter()
        .map(|(path, placed)| {
            let path: Vec<String> = path.iter().map(ToString::to_string).collect();
            json!({"path": path.join("/"), "transform": matrix4(placed)})
        })
        .collect();
    Ok(json!({"at": query.at, "placements": placements}))
}

/// Puts the instances where a motion has them at a position, for the
/// overlap shown there.
pub(super) fn place_along<K: Kernel>(
    doc: &Document<K>,
    motion: &MotionInput,
    at: Option<f64>,
    instances: &mut [CheckedInstance<'_, K::Shape>],
) -> Result<(), ApiError> {
    let range = doc.motion_range(&checked_motion(doc, motion)?)?;
    let at = at.ok_or_else(|| ApiError("give the position of the motion: at".to_owned()))?;
    let position = position_in(&range, at)?;
    let paths = instances.iter().map(|i| i.occurrence.0.clone()).collect();
    let pose = doc.motion_poser(range, paths, None)?.pose(position)?;
    if let Some(why) = &pose.failed {
        return Err(ApiError(why.clone()));
    }
    for (instance, placed) in instances.iter_mut().zip(&pose.placed) {
        if !instance.occurrence.is_empty() {
            instance.placed = *placed;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const Z: Vec3 = [0.0, 0.0, 1.0];

    fn cube(size: f64) -> BoundingBox {
        BoundingBox {
            min: [0.0; 3],
            max: [size; 3],
        }
    }

    #[test]
    fn boxes_are_apart_by_their_widest_gap() {
        let (a, b) = (cube(10.0), cube(10.0));
        let at = |x, y| boxes_apart(&a, &b, &Transform::translation([x, y, 0.0]));
        assert!((at(15.0, 0.0) - 5.0).abs() < 1e-9);
        assert!(at(5.0, 5.0).abs() < 1e-9);
        // Corner to corner no more than the way between them.
        assert!((at(14.0, 13.0) - 4.0).abs() < 1e-9);
        // Turned by 45 degrees its corner points at the other one.
        let half = 10.0 * std::f64::consts::FRAC_1_SQRT_2;
        let turned = Transform::translation([20.0, 5.0 - half, 0.0])
            .after(&Transform::rotation([0.0; 3], Z, std::f64::consts::FRAC_PI_4).unwrap());
        let apart = boxes_apart(&a, &b, &turned);
        let corner = 20.0 - half - 10.0;
        assert!((apart - corner).abs() < 1e-9, "{apart} is not {corner}");
    }

    #[test]
    fn what_cannot_be_moved_is_taken_out_of_a_range() {
        let range = |from, to| Range { from, to };
        let cut = |from, to| (range(from, to), String::new());
        assert_eq!(
            without(&[range(0.0, 10.0)], &[cut(2.0, 3.0), cut(9.5, 12.0)], 0.1),
            [range(0.0, 2.0), range(3.0, 9.5)]
        );
        assert!(without(&[range(0.0, 1.0)], &[cut(0.05, 1.0)], 0.1).is_empty());
        assert_eq!(
            without(&[range(0.0, 1.0)], &[cut(1.0, 2.0)], 0.1),
            [range(0.0, 1.0)]
        );
    }

    #[test]
    fn a_swept_box_holds_what_is_between_two_positions() {
        let corners: Vec<Vec3> = cube(10.0).corners().collect();
        let places = [
            Transform::IDENTITY,
            Transform::translation([20.0, 0.0, 0.0]),
        ];
        let found = swept(&places, &[20.0], &corners);
        assert_eq!(found.min, [-10.0; 3]);
        assert_eq!(found.max, [40.0, 20.0, 20.0]);
    }

    #[test]
    fn a_turn_moves_nothing_along_its_axis() {
        let turn = Transform::rotation([3.0, 0.0, 0.0], Z, 0.2).unwrap();
        let corners: Vec<Vec3> = cube(10.0).corners().collect();
        let found = |by: Transform, normals| {
            still_along(&Transform::IDENTITY, &[by, by], &corners, normals, ALONG)
        };
        assert!(
            found(turn, Vec::new())
                .iter()
                .all(|axis| dot(*axis, Z).abs() > 1.0 - 1e-9)
        );
        assert!(!found(turn, Vec::new()).is_empty());
        // Risen at once it moves along every axis.
        let screw = Transform::translation([0.0, 0.0, 1.0]).after(&turn);
        assert!(found(screw, Vec::new()).is_empty());
        // A slide along x stays between the sides of a dovetail.
        let slide = Transform::translation([5.0, 0.0, 0.0]);
        let slant = [0.0, 0.6, 0.8];
        assert!(found(slide, vec![slant]).contains(&slant));
    }
}
