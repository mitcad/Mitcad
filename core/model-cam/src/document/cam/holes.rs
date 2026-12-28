// SPDX-License-Identifier: MIT
//! Hole selection, finding the holes (H1a, `cam_holes`): every cylindrical
//! face of a mill setup's bodies whose axis lies along the setup's Z, in
//! work coordinates. A face whose material lies outside it is a hole's
//! wall, else a boss's. The pieces of a split face are one; coaxial walls
//! meeting end to end (a counterbore over its hole, the hole under a
//! counter-drill) are one hole with steps, its diameter the smallest. A
//! hole ends in a drill point when a cone on its axis meets its lowest
//! wall's bottom, else it is through when the material does not go on past
//! its bottom (the kernel's point test just under it on the axis; without
//! one, when it reaches the body's lowest point), else flat. It is partial
//! when its wall is not a whole turn (an open side at an edge), countersunk
//! when a cone meets its top, and open when a tool can come to it from
//! above (no material just over its top; without the point test, when its
//! top is the body's highest point, else not known). Holes with the same steps, end, sides
//! and kind make a group. The cone of a cosmetic taper pipe thread is no
//! countersink but the part of the drilled wall it was cut into
//! (mitcad#7229).

#[allow(unused_imports)]
use crate::ops::*;

use std::collections::HashMap;
use std::str::FromStr;

use serde_json::{Value, json};

use super::super::{Document, ModelError, invalid};
use super::SetupFrame;
use crate::cam::outline::WorkFrame;
use std::borrow::Cow;

use crate::cam::{
    CamInput, CamOperation, CamOperationInput, CamSetup, CamTool, HoleSelectMode, OperationKind,
    SetupRef, ValueKind,
};
use crate::datum::{DatumAxis, SurfaceGeometry, canonical_axis};
use crate::features::geom_ref::GeomRef;
use crate::features::{OccurrencePath, ThreadData};
use crate::ids::BodyUid;
use crate::ids::FeatureUid;
use crate::kernel::Cylinder;
use crate::kernel::FaceInfo;
use crate::kernel::Kernel;
use crate::thread_mates::{ResolvedThread, ThreadProblem};
use crate::topo::{FaceName, RoleKey};
use crate::transform::Transform;
use crate::{
    BodyThreads, FaceThreads, OwnThread, ThreadStart, WallThreads, thread_words, wall_under_thread,
};
use std::collections::BTreeSet;

// What the kernel told of the bores modelled threads took (mitcad#7234).
mod told;
use told::CamBoresTold;

/// Lengths within this (mm) are the same: the axes of one hole, ends
/// that meet, diameters and depths of one group.
pub(super) const SAME: f64 = 1e-3;
/// An axis this close to the work Z (cosine of 0.1°) is along it.
const ALONG_Z: f64 = 0.999_998_5;
/// A wall whose area is less than this share of a whole turn's is partial.
const WHOLE_TURN: f64 = 0.98;
/// Hole Selection on a lathe setup.
pub(super) const LATHE_SELECTION: &str =
    "Hole Selection finds holes in a mill setup's bodies: on a lathe pick the points.";
/// How far outside a modelled thread's major diameter its material is
/// looked for (mm): past a radial clearance's roots.
const AROUND: f64 = 0.3;
/// How many pitches Make Hole Operations keeps a tap above the last of a
/// blind hole's full width when Tap Clear of Blind Bottom is left empty: a
/// rigid tap runs on past its Bottom until the spindle has reversed. How
/// far is the machine's own; this is a start, not a measured value.
const TAP_CLEAR_PITCHES: f64 = 3.0;
/// How far a tap's pitch may be from its hole's thread's (mm): an inch
/// size's typed to two decimals.
const TAP_PITCH: f64 = 0.01;
/// How far under a hole's bottom the point test looks (mm).
const UNDER: f64 = 0.02;

/// One step of a hole: a wall's diameter and its top and bottom (work Z).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HoleStep {
    pub diameter: f64,
    pub top: f64,
    pub bottom: f64,
}

/// How a hole ends at its bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoleBottom {
    /// The material does not go on past it.
    Through,
    /// A flat floor (or one not known).
    Flat,
    /// A cone on its axis: a drill's point.
    DrillPoint,
}

impl HoleBottom {
    fn word(self) -> &'static str {
        match self {
            HoleBottom::Through => "through",
            HoleBottom::Flat => "flat",
            HoleBottom::DrillPoint => "drill_point",
        }
    }
}

/// A hole or a boss found in a setup's bodies.
#[derive(Debug, Clone, PartialEq)]
pub struct FoundHole {
    pub body: BodyUid,
    /// The placement it is in (empty: the root's, or a component placed
    /// once).
    pub occurrence: OccurrencePath,
    /// The names of its walls' faces.
    pub faces: Vec<String>,
    /// Every name of those faces (a pick of one of them is this hole).
    pub aliases: Vec<FaceName>,
    /// A face of its smallest step's wall (a boss's largest): where a
    /// drill input points (its axis, its blind floor).
    pub drill_face: String,
    /// A hole (the material outside its walls), else a boss.
    pub hole: bool,
    /// Its axis in work X and Y.
    pub center: [f64; 2],
    /// A hole's smallest step, a boss's largest.
    pub diameter: f64,
    pub top: f64,
    pub bottom: f64,
    /// From the top down.
    pub steps: Vec<HoleStep>,
    /// The thread each step's wall has, in the same order (mitcad#7221).
    pub step_threads: Vec<Option<FoundThread>>,
    /// A hole's end (a boss: none).
    pub end: Option<HoleBottom>,
    /// Its wall is not a whole turn.
    pub partial: bool,
    /// A cone at a hole's top.
    pub countersink: bool,
    /// No material over its top: a tool comes to it from the setup's side
    /// (None: not known, the kernel cannot test points).
    pub open: Option<bool>,
    /// The Hole feature of this design that made it and the hole's index
    /// there (H1c): only told, nothing is read by it.
    pub feature: Option<(FeatureUid, usize)>,
    /// The thread of its smallest step's wall (a boss's largest), as the
    /// design has it (H1c, mitcad#7221): a Hole feature's or a Thread
    /// feature's, of this design or of the one the body comes from, on a
    /// copy at the copy's size, and one in a body scaled after it at the
    /// size it has there (mitcad#7249).
    pub thread: Option<FoundThread>,
    /// Why it has none though the hole it is a copy of has one.
    pub thread_problem: Option<ThreadProblem>,
    /// Its drilled wall is a modelled thread's bore, no face of the body:
    /// `drill_face` names the wall the thread took, which a drill input
    /// reads as the bore (`cam_threaded_wall`).
    pub modelled_thread: bool,
    /// A point on its axis at its drilled wall's top, in the model.
    pub axis_point: [f64; 3],
    /// Its drilled wall is the bore as it was measured before the thread
    /// took all or a part of it (mitcad#7246).
    pub threaded_bore: bool,
    /// What CAM found here before mitcad#7221: whether the hole, and the
    /// thread it took it to have.
    pub(crate) before: FoundBefore,
}

/// What of a hole CAM found before mitcad#7221, for telling what a Same
/// Thread made then found.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct FoundBefore {
    pub(crate) found: bool,
    pub(crate) thread: Option<String>,
    /// How far down from the hole's top that went; None: to its bottom.
    pub(crate) depth: Option<f64>,
}

/// A thread of the setup's bodies as the design has it (H1c, mitcad#7221).
#[derive(Debug, Clone, PartialEq)]
pub struct FoundThread {
    /// `M6x1`, then the class (` - 6H`) and ` LH` when so ([`thread_words`]).
    pub designation: String,
    pub major: f64,
    pub minor: f64,
    pub pitch: f64,
    pub right_handed: bool,
    pub modelled: bool,
    /// How far down from the hole's top it goes; None: to its bottom.
    pub depth: Option<f64>,
    /// How far down from there it starts; None: at the top of its wall (and
    /// a Hole feature's of this design, cut from the hole's start).
    pub from: Option<f64>,
    /// A taper pipe thread.
    pub tapers: bool,
    /// Its size, as the thread table or its own size has it.
    pub data: ThreadData,
}

impl FoundThread {
    /// A thread the resolver found; None for one whose size is not known.
    pub(crate) fn of(thread: &ResolvedThread) -> Option<Self> {
        let data = thread.data()?;
        Some(Self {
            designation: thread_words(
                &data.designation,
                &thread.class,
                thread.starts,
                thread.right_handed,
            ),
            major: data.major,
            minor: data.minor,
            pitch: data.pitch,
            right_handed: thread.right_handed,
            modelled: thread.modeled.is_some(),
            depth: None,
            from: None,
            tapers: thread.tapers,
            data,
        })
    }

    /// The drill its hole is drilled with: the thread table's rule, the
    /// Hole panel's too (mitcad#7220).
    pub fn tap_drill(&self) -> f64 {
        self.data.tap_drill()
    }

    pub(crate) fn json(&self) -> Value {
        json!({
            "designation": self.designation,
            "major": round(self.major),
            "minor": round(self.minor),
            "pitch": round(self.pitch),
            "hand": if self.right_handed { "right" } else { "left" },
            "modelled": self.modelled,
            "depth": self.depth.map(round),
            "tapers": self.tapers,
        })
    }
}

impl FoundHole {
    pub fn depth(&self) -> f64 {
        self.top - self.bottom
    }

    /// The drill input that picks it: its drilled wall where its body is
    /// placed.
    pub(super) fn input(&self) -> Result<CamInput, String> {
        let face = FaceName::from_str(&self.drill_face)
            .map_err(|_| format!("A found hole's face {} has no name.", self.drill_face))?;
        Ok(CamInput::Point {
            at: GeomRef::Face {
                body: self.body,
                face,
            },
            occurrence: self.occurrence.clone(),
            copies_of: Vec::new(),
        })
    }

    /// Whether a point input picks this hole: by a name of its walls'
    /// faces, or by the point on the axis of a modelled thread's bore that
    /// templates gave such a hole before its wall's name was read
    /// (mitcad#7234).
    pub(crate) fn is_picked(&self, input: &CamInput) -> bool {
        let CamInput::Point { at, occurrence, .. } = input else {
            return false;
        };
        self.hole
            && match at {
                GeomRef::Face { body, face } => {
                    self.body == *body
                        && (occurrence.is_empty() || self.occurrence == *occurrence)
                        && self.aliases.iter().any(|n| n.matches(face))
                }
                GeomRef::FixedPoint(p) => {
                    self.modelled_thread && (0..3).all(|i| (p[i] - self.axis_point[i]).abs() < SAME)
                }
                _ => false,
            }
    }

    /// [`Self::is_picked`], as the templates ask it.
    pub(super) fn picked_by(&self, input: &CamInput) -> bool {
        self.is_picked(input)
    }

    fn json(&self, id: usize) -> Value {
        let mut value = json!({
            "id": id,
            "kind": if self.hole { "hole" } else { "boss" },
            "body": self.body.to_string(),
            "faces": self.faces,
            "center": [round(self.center[0]), round(self.center[1])],
            "diameter": round(self.diameter),
            "top": round(self.top),
            "bottom": round(self.bottom),
            "depth": round(self.depth()),
            "end": self.end.map(HoleBottom::word),
            "partial": self.partial,
            "countersink": self.countersink,
            "open": self.open,
            "thread": self.thread.as_ref().map(FoundThread::json),
            "steps": self.steps.iter().zip(&self.step_threads).map(|(s, thread)| {
                let mut step = json!({
                    "diameter": round(s.diameter), "top": round(s.top), "bottom": round(s.bottom)
                });
                // (Its own is the hole's, above.)
                if let Some(thread) = thread.as_ref().filter(|t| Some(*t) != self.thread.as_ref()) {
                    step["thread"] = thread.json();
                }
                step
            }).collect::<Vec<_>>(),
        });
        if let Some(problem) = self.thread_problem {
            value["thread_problem"] = json!(no_thread_words(problem));
        }
        if !self.occurrence.is_empty() {
            value["occurrence"] = json!(self.occurrence.to_string());
        }
        if let Some((feature, index)) = self.feature {
            value["feature"] = json!(feature.to_string());
            value["feature_hole"] = json!(index);
        }
        value
    }
}

/// Why a copy of a tapped hole has no thread, in words.
pub(crate) fn no_thread_words(problem: ThreadProblem) -> &'static str {
    if problem == ThreadProblem::Resized {
        "A pattern made this copy of a modeled thread at another size: it has no thread of a known size."
    } else {
        "This copy has another size, and no size of its thread's series suits it: it has no thread."
    }
}

/// The holes found in a setup's bodies last (`cam_holes`, H1a), with what
/// they were found from (the revision, the setup without its operations, the
/// frame): an operation panel asks often, and finding them takes a while
/// (user 2026-12-14). A side cache of the document: never saved or undone.
#[derive(Default)]
struct CamHolesFound(std::sync::Mutex<Option<(String, Vec<FoundHole>)>>);

/// Each drilling's oversize warning (or none) with what it was worked out
/// from: `cam_setups` asks for all of them after every change, and finding
/// a setup's holes takes a while (mitcad#7220). A side cache of the
/// document: never saved or undone.
#[derive(Default)]
struct CamDrillsOver(std::sync::Mutex<HashMap<u32, (String, Option<String>)>>);

/// Whether a face is a thread's own along the wall it is on (a modelled
/// one's crests, roots and flanks, a cosmetic tapering one's cone, an
/// undercut), also inside a copy's name. (A chamfer at its end is not: it
/// opens the hole as a countersink does.)
fn of_thread(face: &FaceName) -> bool {
    match &face.key {
        Some(RoleKey::Face(inner)) => {
            matches!(
                face.role.as_str(),
                "thread" | "low_thread" | "high_thread" | "thread_taper" | "thread_undercut"
            ) || of_thread(inner)
        }
        _ => false,
    }
}

/// Whether a tool is a cutting tap without a Tap Drill of its own: its size
/// alone tells a straight thread's.
fn takes_the_threads_drill(tool: &CamTool) -> bool {
    matches!(
        tool.shape,
        crate::cam::ToolKind::Tap {
            forming: false,
            tap_drill: None,
            ..
        }
    )
}

/// Such a tap with the tap drill of the taper pipe threads of its size
/// among `threads` (mitcad#7220): the smallest; none without one, or for
/// another tool.
fn tap_in_threads<'a>(
    tool: &CamTool,
    threads: impl IntoIterator<Item = &'a FoundThread>,
) -> Option<CamTool> {
    let mut tool = tool.clone();
    let size = tool.diameter;
    let crate::cam::ToolKind::Tap {
        pitch,
        forming: false,
        tap_drill: tap_drill @ None,
        ..
    } = &mut tool.shape
    else {
        return None;
    };
    let drill = threads
        .into_iter()
        .filter(|t| {
            t.data.taper.is_some()
                && (t.pitch - *pitch).abs() < TAP_PITCH
                && (t.major - size).abs() < t.pitch
        })
        .map(FoundThread::tap_drill)
        .reduce(f64::min)?;
    *tap_drill = Some(drill);
    Some(tool)
}

/// To the micrometre, for the answer (the sums of placements leave
/// digits that mean nothing).
fn round(v: f64) -> f64 {
    let r = (v * 1000.0).round() / 1000.0;
    if r == 0.0 { 0.0 } else { r }
}

/// A cylindrical face (or the pieces of one) in work coordinates.
#[derive(Debug, Clone)]
pub(crate) struct Wall {
    names: Vec<String>,
    /// Every name of its faces, for a pick to match.
    aliases: Vec<FaceName>,
    center: [f64; 2],
    radius: f64,
    bottom: f64,
    top: f64,
    internal: bool,
    /// The faces' area (0: not known).
    area: f64,
    /// The ends lower and higher in work Z and the unit direction up the
    /// axis, in the body's own coordinates (for the point tests under and
    /// over it).
    low_end: [f64; 3],
    high_end: [f64; 3],
    up: [f64; 3],
    /// A tapped hole's bore whose face its thread took (H1c).
    modelled_thread: bool,
    /// The radius around its thread where that took a part of the wall
    /// (H1c): the pieces left have no whole turn's area.
    around: Option<f64>,
    /// A cosmetic taper pipe thread's cone took it, or a part of it, and
    /// counts as the wall as drilled (mitcad#7229).
    coned: Coned,
    /// The thread on it (mitcad#7221).
    thread: Option<WallThread>,
    /// The whole bore a tapped hole's thread was cut into (mitcad#7239,
    /// mitcad#7246): its size and its ends are the hole's.
    bore: bool,
    /// The axis of its cylinder points up the work Z: its high end, which a
    /// Thread feature's part may be measured from, is the top.
    axis_up: bool,
    /// Its thread's top and bottom ends of the bore (work Z), which a body
    /// joined since may have made longer (mitcad#7251).
    threaded: Option<(f64, f64)>,
}

/// Two spans (top, bottom) as one.
fn both(a: Option<(f64, f64)>, b: Option<(f64, f64)>) -> Option<(f64, f64)> {
    match (a, b) {
        (Some(a), Some(b)) => Some((a.0.max(b.0), a.1.min(b.1))),
        (a, b) => a.or(b),
    }
}

/// How much of a wall is a cosmetic taper pipe thread's cone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Coned {
    No,
    Partly,
    /// No cylinder of it is left.
    Whole,
}

/// A wall's thread and the work Z it starts and ends at.
#[derive(Debug, Clone)]
struct WallThread {
    thread: FoundThread,
    top: f64,
    bottom: f64,
}

impl WallThread {
    /// The thread of `wall` on a body with the threads `known`, `on_faces`
    /// by their faces, as the resolver of the design's threads has it
    /// ([`Self::on`]), which follows a modelled one by its wall's history
    /// through moves, scales and joins (mitcad#7416). `own` is the one a
    /// feature of this design gave the wall by its name ([`WallThreads`]).
    /// It still counts where the resolver has none, for the modelled threads
    /// that it leaves out: of a copy that a pattern made at another size,
    /// which the interference check does not compare but which has its size
    /// for CAM, and of a face that a pattern or mirror put a Thread feature
    /// on by its place, whose grooves are not named after the thread.
    fn of<'a>(
        wall: &Wall,
        own: Option<&OwnThread>,
        on_faces: &FaceThreads<'_>,
        mut known: impl Iterator<Item = &'a ResolvedThread>,
        work: &dyn Fn([f64; 3]) -> f64,
    ) -> Option<Self> {
        let listed = Self::on(wall, on_faces, work);
        if listed.is_some() {
            return listed;
        }
        let own = own?;
        // (Found on another piece of the wall alone: not on this one.)
        let walls: Vec<FaceName> = wall.aliases.iter().map(wall_under_thread).collect();
        let elsewhere = known.any(|thread| {
            let mut on = thread.on.iter();
            on.any(|on| walls.contains(&wall_under_thread(on)))
        });
        (!elsewhere).then(|| Self::followed(wall, own))
    }

    /// The thread `own` along `wall`: over the part of the bore it was put
    /// on, or from the end of that which it is measured from.
    fn followed(wall: &Wall, own: &OwnThread) -> Self {
        let (top, bottom) = wall.threaded.unwrap_or((wall.top, wall.bottom));
        let (top, bottom) = match own.part {
            None => (top, bottom),
            Some((length, offset, start)) => {
                let from_top = match start {
                    ThreadStart::Hole => true,
                    ThreadStart::High => wall.axis_up,
                    ThreadStart::Low => !wall.axis_up,
                };
                if from_top {
                    let start = top - offset;
                    (start, (start - length).max(bottom))
                } else {
                    let start = bottom + offset;
                    ((start + length).min(top), start)
                }
            }
        };
        let mut data = own.data.clone();
        data.starts = own.starts;
        let class = own.class.as_deref().unwrap_or_default();
        let designation = thread_words(&data.designation, class, own.starts, own.right_handed);
        Self {
            thread: FoundThread {
                designation,
                major: data.major,
                minor: data.minor,
                pitch: data.pitch,
                right_handed: own.right_handed,
                modelled: own.modeled,
                depth: None,
                from: None,
                tapers: own.tapers,
                data,
            },
            top,
            bottom,
        }
    }

    /// The thread on `wall`, of those the resolver found on its faces: of
    /// several on parts of one face the one that covers most of it. One that
    /// runs along another part of the face alone, such as past a slot that
    /// cuts the face in two, is not on it; a tapering thread's cone took the
    /// wall it is on, so what is left of that touches it at the most.
    fn on(wall: &Wall, threads: &FaceThreads<'_>, work: &dyn Fn([f64; 3]) -> f64) -> Option<Self> {
        let mut best: Option<(f64, Self)> = None;
        for found in wall.aliases.iter().flat_map(|face| threads.on(face)) {
            let (a, b) = (work(found.start), work(found.end));
            let (bottom, top) = (a.min(b), a.max(b));
            let over = top.min(wall.top) - bottom.max(wall.bottom);
            if found.internal != wall.internal
                || (over <= SAME && !found.tapers)
                || best.as_ref().is_some_and(|(most, _)| over <= *most)
            {
                continue;
            }
            if let Some(thread) = FoundThread::of(found) {
                let on = Self {
                    thread,
                    top,
                    bottom,
                };
                best = Some((over, on));
            }
        }
        best.map(|(_, thread)| thread)
    }

    /// It as a hole or a boss from `top` to `bottom` has it on the step from
    /// `wall_top` on; `here`: of a Hole feature of this design.
    fn told(&self, (top, bottom): (f64, f64), wall_top: f64, here: bool) -> FoundThread {
        FoundThread {
            depth: (self.bottom > bottom + SAME).then_some(top - self.bottom),
            from: (!here && self.top < wall_top - SAME).then_some(top - self.top),
            ..self.thread.clone()
        }
    }
}

impl Wall {
    /// The wall in its body's coordinates, from its low end up.
    fn cylinder(&self) -> Cylinder {
        Cylinder {
            axis: crate::kernel::Axis {
                origin: self.low_end,
                direction: self.up,
            },
            radius: self.radius,
            length: self.top - self.bottom,
            internal: self.internal,
        }
    }

    /// Its top (`above`) or its bottom put at a work Z.
    fn end_at(&mut self, above: bool, z: f64) {
        let (end, point) = if above {
            (&mut self.top, &mut self.high_end)
        } else {
            (&mut self.bottom, &mut self.low_end)
        };
        for (p, up) in point.iter_mut().zip(self.up) {
            *p += up * (z - *end);
        }
        *end = z;
    }

    /// Whether this wall is of the wall named `name` that `bore` was, on its
    /// axis and as wide.
    fn along(&self, name: &FaceName, bore: &Wall) -> bool {
        self.internal
            && self.aliases.iter().any(|a| a.matches(name))
            && same_axis(self.center, bore.center)
            && (self.radius - bore.radius).abs() < SAME
    }

    /// Whether this wall is a piece of the wall named `name` that `bore` was,
    /// or goes on from it: that of a body joined since, whose hole is one
    /// with it (mitcad#7251).
    fn piece_of(&self, name: &FaceName, bore: &Wall) -> bool {
        self.along(name, bore) && self.bottom < bore.top + SAME && self.top > bore.bottom - SAME
    }
}

/// A cone on an axis along the work Z: its radius at a work Z.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Cone {
    center: [f64; 2],
    /// Radius `r0` at work Z `z0`, changing by `slope` per mm up.
    z0: f64,
    r0: f64,
    slope: f64,
    /// A thread's own face (a taper pipe thread's crest or its cosmetic
    /// cone, a fade): no drill point and no countersink.
    thread: bool,
}

impl Cone {
    fn radius_at(&self, z: f64) -> f64 {
        self.r0 + self.slope * (z - self.z0)
    }

    /// It is on the axis at `center` and meets a wall of `radius` at `z`,
    /// wider above (a drill point under a hole's bottom, a countersink over
    /// its top).
    fn meets(&self, center: [f64; 2], radius: f64, z: f64) -> bool {
        let tol = (radius * 0.01).max(SAME);
        same_axis(self.center, center)
            && (self.radius_at(z) - radius).abs() < tol
            && self.slope > 1e-9
    }

    /// It is under a bored `wall` as its drill point. A modelled thread's
    /// crest (H1c) may be wider than the bore the point was drilled with:
    /// there a cone of about its size, so that a blind hole is never taken
    /// for a through one. So too under a wall that is all a taper pipe
    /// thread's cone, when only that cone tells its size (mitcad#7229).
    fn ends(&self, wall: &Wall) -> bool {
        let widest = match wall.coned {
            Coned::Whole => Some(wall.radius + SAME),
            _ => wall.around,
        };
        !self.thread
            && (self.meets(wall.center, wall.radius, wall.bottom)
                || widest.is_some_and(|widest| {
                    same_axis(self.center, wall.center)
                        && self.slope > 1e-9
                        && (wall.radius / 2.0..widest).contains(&self.radius_at(wall.bottom))
                }))
    }
}

pub(super) fn same_axis(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < SAME
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(v: [f64; 3]) -> Option<[f64; 3]> {
    let l = dot(v, v).sqrt();
    (l > 1e-12).then(|| [v[0] / l, v[1] / l, v[2] / l])
}

/// A cylinder along the work Z as a wall (`area` 0: not known); none for
/// one across it or of no size.
fn wall_of(
    c: &Cylinder,
    name: String,
    aliases: Vec<FaceName>,
    area: f64,
    placed: &Transform,
    frame: &WorkFrame,
) -> Option<Wall> {
    let work_point = |p: [f64; 3]| frame.to_work(placed.apply_point(p));
    let d = unit(frame.direction(placed.apply_vector(c.axis.direction)))?;
    if d[2].abs() < ALONG_Z || !(c.radius > 0.0 && c.length > 0.0) {
        return None;
    }
    let start = c.axis.origin;
    let end: [f64; 3] = std::array::from_fn(|i| start[i] + c.axis.direction[i] * c.length);
    let (a, b) = (work_point(start), work_point(end));
    let (low, high, low_end, high_end) = if a[2] <= b[2] {
        (a, b, start, end)
    } else {
        (b, a, end, start)
    };
    let along = c.axis.direction;
    let up = unit(if a[2] <= b[2] {
        along
    } else {
        [-along[0], -along[1], -along[2]]
    })
    .unwrap_or([0.0, 0.0, 1.0]);
    Some(Wall {
        names: vec![name],
        aliases,
        center: [low[0], low[1]],
        radius: c.radius,
        bottom: low[2],
        top: high[2],
        internal: c.internal,
        area: area.max(0.0),
        low_end,
        high_end,
        up,
        modelled_thread: false,
        around: None,
        coned: Coned::No,
        thread: None,
        bore: false,
        axis_up: a[2] <= b[2],
        threaded: None,
    })
}

/// The cone of a cosmetic taper pipe thread in a hole, as the part of the
/// drilled wall it was cut into (mitcad#7229).
pub(super) struct ConedWall {
    /// The bore as drilled along the cone, in the body's coordinates.
    pub cylinder: Cylinder,
    /// The cone's radii at the cylinder's start and end: as wide as the
    /// bore or wider.
    radii: [f64; 2],
    /// How much of a whole turn the cone is.
    pub share: f64,
}

/// The face `name` of a body as a [`ConedWall`]; `faces` are the body's.
/// None for any other face, for a thread outside a shaft, and when the
/// kernel cannot measure the cone. The bore is as wide as what is left of
/// it beside the cone, else as the feature that cut the cone tells
/// ([`Document::coned_bore`]), else as the cone where it is narrowest: the
/// widest drill that goes through it.
pub(super) fn coned_wall<K: Kernel>(
    doc: &Document<K>,
    shape: &K::Shape,
    faces: &[FaceInfo],
    name: &FaceName,
) -> Option<ConedWall> {
    let bore = doc.coned_bore(name)?;
    let kernel = doc.kernel();
    let cone = kernel.face_cone(shape, name).ok().filter(|c| c.internal)?;
    let axis = crate::kernel::Axis {
        origin: cone.apex,
        direction: unit(cone.axis)?,
    };
    let [from, to] = kernel
        .faces_along(shape, std::slice::from_ref(name), &axis)
        .ok()
        .flatten()?;
    let length = to - from;
    let radii = [from, to].map(|at| at * cone.half_angle.tan());
    if !(from > 0.0 && length > SAME) {
        return None;
    }
    let left = faces
        .iter()
        .filter(|f| f.surface == "cylinder")
        .flat_map(|f| &f.names)
        .filter_map(|n| FaceName::from_str(n).ok())
        .filter(|n| bore.is_wall(n))
        .find_map(|n| kernel.face_cylinder(shape, &n).ok())
        .map(|c| c.radius);
    let radius = left
        .or(bore.radius)
        .filter(|r| *r > 0.0 && *r < radii[0] + SAME)
        .unwrap_or(radii[0]);
    let area = faces
        .iter()
        .find(|f| f.names.contains(&name.to_string()))
        .map_or(0.0, |f| f.area);
    let whole = std::f64::consts::PI * (radii[0] + radii[1]) * length / cone.half_angle.cos();
    Some(ConedWall {
        cylinder: Cylinder {
            axis: crate::kernel::Axis {
                origin: std::array::from_fn(|i| axis.origin[i] + axis.direction[i] * from),
                direction: axis.direction,
            },
            radius,
            length,
            internal: true,
        },
        radii,
        share: if area > 0.0 { area / whole } else { 1.0 },
    })
}

/// A taper pipe thread's cone runs a little out of its bore into a
/// countersink, whose cone is narrower there: the bore ends where the
/// countersink is as wide as it. `radii`: the taper's at the wall's bottom
/// and top.
fn end_at_countersinks(wall: &mut Wall, radii: [f64; 2], cones: &[Cone]) {
    for c in cones
        .iter()
        .filter(|c| !c.thread && same_axis(c.center, wall.center))
    {
        let past =
            |z: f64, taper: f64| (wall.radius + SAME..taper + SAME).contains(&c.radius_at(z));
        let at = c.z0 + (wall.radius - c.r0) / c.slope;
        let (above, below) = (
            c.slope > 1e-9 && past(wall.top, radii[1]),
            c.slope < -1e-9 && past(wall.bottom, radii[0]),
        );
        if !(above || below) || at <= wall.bottom + SAME || at >= wall.top - SAME {
            continue;
        }
        let kept = if above {
            at - wall.bottom
        } else {
            wall.top - at
        };
        wall.area *= kept / (wall.top - wall.bottom);
        let (end, by) = if above {
            (&mut wall.high_end, at - wall.top)
        } else {
            (&mut wall.low_end, at - wall.bottom)
        };
        for (e, u) in end.iter_mut().zip(wall.up) {
            *e += u * by;
        }
        if above {
            wall.top = at;
        } else {
            wall.bottom = at;
        }
    }
}

/// The kind of a face's surface. An uneven scale that puts one face of a
/// body out of round keeps every face as a spline (mitcad#7248,
/// mitcad#7355): what that lies on is asked of each face of a body scaled
/// unevenly (`uneven`; the wall of a cut circle is none of a Hole
/// feature's, mitcad#7249), and of any other of a Hole feature's faces and of
/// walls with a thread (or why one is not known), which are few, not of a
/// free form's.
fn kind_of<K: Kernel>(
    doc: &Document<K>,
    (body, shape, uneven): (BodyUid, &K::Shape, bool),
    on_faces: &FaceThreads<'_>,
    own: &WallThreads<'_, K>,
    name: &FaceName,
    listed: &str,
) -> String {
    let asked = listed == "bspline"
        && !of_thread(name)
        && (uneven
            || doc.hole_of_face(name).is_some()
            || on_faces.on(name).next().is_some()
            || on_faces.problem(name).is_some()
            || own.of(body, name).is_some());
    if asked && let Ok(surface) = doc.kernel().face_geometry(shape, name) {
        return surface.kind().to_owned();
    }
    listed.to_owned()
}

/// A body's walls and cones along the work Z; `threaded`: the shafts whose
/// faces their modelled threads took (H1c), as they were before the thread.
/// (Threaded bores are put in by [`CamHolesOps::cam_take_threaded_bores`].)
/// `uneven` where the body was scaled more one way than another.
fn walls_of<K: Kernel>(
    doc: &Document<K>,
    (body, shape, uneven): (BodyUid, &K::Shape, bool),
    on_faces: &FaceThreads<'_>,
    own: &WallThreads<'_, K>,
    placed: &Transform,
    frame: &WorkFrame,
    threaded: &[(FaceName, Cylinder)],
) -> Result<(Vec<Wall>, Vec<Cone>), String> {
    let kernel = doc.kernel();
    let faces = kernel
        .faces(shape)
        .map_err(|e| format!("The setup's bodies' faces cannot be listed: {e}"))?;
    let work_point = |p: [f64; 3]| frame.to_work(placed.apply_point(p));
    let work_direction = |v: [f64; 3]| unit(frame.direction(placed.apply_vector(v)));
    let mut walls = Vec::new();
    let mut cones = Vec::new();
    let mut coned = Vec::new();
    for face in &faces {
        let Some(name) = face.names.iter().find_map(|n| FaceName::from_str(n).ok()) else {
            continue;
        };
        let on_body = (body, shape, uneven);
        let kind = kind_of(doc, on_body, on_faces, own, &name, &face.surface);
        match kind.as_str() {
            "cylinder" => {
                let Ok(c) = kernel.face_cylinder(shape, &name) else {
                    continue;
                };
                let aliases = face
                    .names
                    .iter()
                    .filter_map(|n| FaceName::from_str(n).ok())
                    .collect();
                if let Some(wall) =
                    wall_of(&c, face.names[0].clone(), aliases, face.area, placed, frame)
                {
                    walls.push(wall);
                }
            }
            "cone" => {
                let aliases: Vec<FaceName> = face
                    .names
                    .iter()
                    .filter_map(|n| FaceName::from_str(n).ok())
                    .collect();
                let bore = aliases
                    .iter()
                    .find_map(|n| coned_wall(doc, shape, &faces, n));
                if let Some(bore) = bore {
                    let c = &bore.cylinder;
                    let area = bore.share * std::f64::consts::TAU * c.radius * c.length;
                    if let Some(mut wall) =
                        wall_of(c, face.names[0].clone(), aliases, area, placed, frame)
                    {
                        wall.coned = Coned::Whole;
                        let [start, end] = bore.radii;
                        let up = dot(wall.up, c.axis.direction) > 0.0;
                        coned.push((wall, if up { [start, end] } else { [end, start] }));
                    }
                    continue;
                }
                let Ok(SurfaceGeometry::Cone {
                    origin,
                    axis,
                    radius,
                    half_angle,
                }) = kernel.face_geometry(shape, &name)
                else {
                    continue;
                };
                let Some(d) = work_direction(axis) else {
                    continue;
                };
                if d[2].abs() < ALONG_Z {
                    continue;
                }
                let o = work_point(origin);
                // The radius grows along the axis: up the work Z when the
                // axis points up.
                let slope = half_angle.tan() * d[2].signum();
                cones.push(Cone {
                    center: [o[0], o[1]],
                    z0: o[2],
                    r0: radius,
                    slope,
                    thread: of_thread(&name),
                });
            }
            _ => {}
        }
    }
    for (mut wall, radii) in coned {
        end_at_countersinks(&mut wall, radii, &cones);
        walls.push(wall);
    }
    for (name, c) in threaded {
        if walls.iter().any(|w| {
            (w.radius - c.radius).abs() < SAME && w.aliases.iter().any(|a| a.matches(name))
        }) {
            continue;
        }
        if let Some(mut wall) = wall_of(c, name.to_string(), vec![name.clone()], 0.0, placed, frame)
        {
            wall.modelled_thread = true;
            walls.push(wall);
        }
    }
    Ok((walls, cones))
}

/// The pieces of a split face as one wall: same axis, radius and side,
/// overlapping along the axis. A taper pipe thread's cone and what it left
/// of the wall it was cut into meet end to end (mitcad#7229).
fn join_pieces(mut walls: Vec<Wall>) -> Vec<Wall> {
    let mut joined: Vec<Wall> = Vec::new();
    walls.sort_by(|a, b| a.bottom.total_cmp(&b.bottom));
    'next: for w in walls {
        for j in joined.iter_mut() {
            let coned = j.coned != Coned::No || w.coned != Coned::No;
            let over = if coned { -SAME } else { SAME };
            if j.internal == w.internal
                && same_axis(j.center, w.center)
                && (j.radius - w.radius).abs() < SAME
                && w.bottom < j.top - over
                && w.top > j.bottom + over
            {
                // (What is left of the wall first: a drill input's face.)
                if j.coned == Coned::Whole && w.coned != Coned::Whole {
                    j.names.splice(0..0, w.names);
                    j.aliases.splice(0..0, w.aliases);
                } else {
                    j.names.extend(w.names);
                    j.aliases.extend(w.aliases);
                }
                // (Not known beside a cone whose area is.)
                j.area = if coned && (j.area <= 0.0 || w.area <= 0.0) {
                    0.0
                } else {
                    j.area + w.area
                };
                if j.coned != w.coned {
                    j.coned = Coned::Partly;
                }
                j.bore |= w.bore;
                j.around = j.around.or(w.around);
                j.threaded = both(j.threaded, w.threaded);
                if w.top > j.top {
                    j.top = w.top;
                    j.high_end = w.high_end;
                }
                continue 'next;
            }
        }
        joined.push(w);
    }
    joined
}

/// A modelled thread's crests and roots, coaxial walls alongside each other
/// (their spans overlap), as one (H1c): a hole's bore, the smallest, a
/// boss's shaft, the largest.
/// Walls meeting end to end (a counterbore over its hole) and walls
/// without a modelled thread (a half hole beside a wider one) stay apart.
/// A whole bore ([`Wall::bore`]) is the hole as it is: its size, though a
/// crest is narrower, and its ends.
fn join_overlaps(mut walls: Vec<Wall>) -> Vec<Wall> {
    let mut kept: Vec<Wall> = Vec::new();
    // (The bores first: each takes all that is alongside it.)
    walls.sort_by_key(|w| !w.bore);
    for w in walls {
        let alongside = kept.iter().position(|k| {
            k.internal == w.internal
                && (k.around.is_some() || w.around.is_some())
                && same_axis(k.center, w.center)
                && w.bottom < k.top - SAME
                && w.top > k.bottom + SAME
        });
        let Some(i) = alongside else {
            kept.push(w);
            continue;
        };
        let k = &mut kept[i];
        let first = if w.bore == k.bore {
            (w.radius < k.radius) == k.internal && w.radius != k.radius
        } else {
            w.bore
        };
        let (mut main, other) = if first {
            (w, k.clone())
        } else {
            (k.clone(), w)
        };
        main.names.extend(other.names);
        main.aliases.extend(other.aliases);
        if other.top > main.top && !main.bore {
            main.top = other.top;
            main.high_end = other.high_end;
        }
        if other.bottom < main.bottom && !main.bore {
            main.bottom = other.bottom;
            main.low_end = other.low_end;
        }
        main.around = main.around.or(other.around);
        main.thread = main.thread.or(other.thread);
        *k = main;
    }
    kept
}

/// The bore of a threaded hole as it was measured before its thread
/// ([`CamHolesOps::cam_measured_bores`]).
#[derive(Debug, Clone)]
pub(crate) struct MeasuredBore {
    /// The faces it is, or was; the first is its wall's name.
    names: Vec<FaceName>,
    /// In its body's coordinates.
    cylinder: Cylinder,
    /// The thread's diameters there.
    major: f64,
    minor: f64,
    /// The design's resolver has its thread and no feature of this design
    /// kept its wall.
    resolved: bool,
}

impl MeasuredBore {
    /// The radius around it where the material of its thread is looked for.
    fn around(&self) -> f64 {
        self.cylinder.radius.max(self.major / 2.0) + AROUND
    }

    /// How far out it is empty: to its wall, or to the crests of a straight
    /// thread, which stand inside a wall drilled wider than its minor
    /// diameter.
    fn clear(&self) -> f64 {
        self.cylinder.radius.min(self.minor / 2.0)
    }
}

/// A [`MeasuredBore`] as far as it is in the body now
/// ([`CamHolesOps::cam_take_threaded_bores`]).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BoreNow {
    /// The faces it is, or was; the first is its wall's name.
    names: Vec<FaceName>,
    /// In its body's coordinates.
    cylinder: Cylinder,
    /// A whole turn, with no open side at an edge.
    whole: bool,
}

/// The points a turn of [`ring`].
const TURN: usize = 16;

/// A unit vector square to the unit vector `d`.
fn square_to(d: [f64; 3]) -> Option<[f64; 3]> {
    unit(cross(d, [1.0, 0.0, 0.0]))
        .filter(|_| d[0].abs() < 0.9)
        .or_else(|| unit(cross(d, [0.0, 1.0, 0.0])))
}

/// A frame at the origin whose Z is `direction`.
fn frame_along(direction: [f64; 3]) -> Option<WorkFrame> {
    let z = unit(direction)?;
    let x = square_to(z)?;
    Some(WorkFrame {
        origin: [0.0; 3],
        x,
        y: cross(z, x),
        z,
    })
}

/// Points around a bore (in its body's coordinates) at `radius`, sixteen a
/// turn, at each share of its length.
pub(super) fn ring(c: &Cylinder, radius: f64, shares: &[f64]) -> Vec<[f64; 3]> {
    let Some(d) = unit(c.axis.direction) else {
        return Vec::new();
    };
    let Some(x) = square_to(d) else {
        return Vec::new();
    };
    let y = cross(d, x);
    shares
        .iter()
        .flat_map(|share| {
            (0..TURN).map(move |k| {
                let (sin, cos) = (std::f64::consts::TAU * k as f64 / TURN as f64).sin_cos();
                std::array::from_fn(|i| {
                    c.axis.origin[i] + d[i] * c.length * share + (x[i] * cos + y[i] * sin) * radius
                })
            })
        })
        .collect()
}

/// The state (in the body or not) at the share `at` of a segment that starts
/// in the state `start`, by its crossings (`Kernel::segment_crossings`). None
/// when they do not take turns: one was missed or is counted twice.
fn state_at(start: bool, crossings: &[(f64, bool)], at: f64) -> Option<bool> {
    let mut state = start;
    for &(_, enters) in crossings.iter().take_while(|(t, _)| *t <= at) {
        if enters == state {
            return None;
        }
        state = enters;
    }
    Some(state)
}

/// Which of `points` around the axis of `c` are in the body, as `inside`
/// tells it of points, but asked of it for one point only (mitcad#7246): the
/// lowest on the axis. The others are reached from there along the axis and
/// across it, by what those short segments cross on the way (`crossings`).
/// `inside` casts rays through the whole body, which on the hundreds of
/// spline faces of modelled threads takes tens of milliseconds a point; a
/// segment meets the few faces beside it. What the crossings do not settle
/// is asked of `inside`. None when that cannot tell.
fn states_about(
    c: &Cylinder,
    points: &[[f64; 3]],
    inside: impl Fn(&[[f64; 3]]) -> Option<Vec<bool>>,
    crossings: impl Fn(&[([f64; 3], [f64; 3])]) -> Option<Vec<Vec<(f64, bool)>>>,
) -> Option<Vec<bool>> {
    /// Places nearer than this (mm) are one.
    const ONE: f64 = 1e-6;
    let Some(d) = unit(c.axis.direction) else {
        return inside(points);
    };
    let from_origin =
        |p: &[f64; 3]| -> [f64; 3] { std::array::from_fn(|i| p[i] - c.axis.origin[i]) };
    let along: Vec<f64> = points.iter().map(|p| dot(from_origin(p), d)).collect();
    let foot = |t: f64| -> [f64; 3] { std::array::from_fn(|i| c.axis.origin[i] + d[i] * t) };
    let mut heights = along.clone();
    heights.sort_by(f64::total_cmp);
    heights.dedup_by(|a, b| (*a - *b).abs() < ONE);
    let (Some(&low), Some(&high)) = (heights.first(), heights.last()) else {
        return Some(Vec::new());
    };
    let start = inside(&[foot(low)])?.first().copied()?;
    let mut axis: Vec<(f64, bool)> = Vec::new();
    if heights.len() > 1 {
        match crossings(&[(foot(low), foot(high))]).and_then(|all| all.into_iter().next()) {
            Some(found) => axis = found,
            None => return inside(points),
        }
    }
    let mut states: Vec<Option<bool>> = along
        .iter()
        .map(|t| {
            let share = if high - low < ONE {
                0.0
            } else {
                (t - low) / (high - low)
            };
            state_at(start, &axis, share)
        })
        .collect();
    let (off, spokes): (Vec<usize>, Vec<_>) = (0..points.len())
        .map(|i| (i, (foot(along[i]), points[i])))
        .filter(|(_, (from, to))| {
            let across: [f64; 3] = std::array::from_fn(|k| to[k] - from[k]);
            dot(across, across).sqrt() > ONE
        })
        .unzip();
    if !spokes.is_empty() {
        let Some(found) = crossings(&spokes).filter(|found| found.len() == spokes.len()) else {
            return inside(points);
        };
        for (i, found) in off.into_iter().zip(found) {
            states[i] = states[i].and_then(|state| state_at(state, &found, 1.0));
        }
    }
    let unsettled: Vec<usize> = (0..points.len()).filter(|&i| states[i].is_none()).collect();
    if !unsettled.is_empty() {
        let asked: Vec<[f64; 3]> = unsettled.iter().map(|&i| points[i]).collect();
        for (i, state) in unsettled.into_iter().zip(inside(&asked)?) {
            states[i] = Some(state);
        }
    }
    states.into_iter().collect()
}

/// [`states_about`] of a body.
fn inside_about<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    c: &Cylinder,
    points: &[[f64; 3]],
) -> Option<Vec<bool>> {
    states_about(
        c,
        points,
        |points| kernel.points_inside(shape, points).ok(),
        |segments| kernel.segments_crossings(shape, segments).ok(),
    )
}

/// Whether the bore `c` whose thread took all or a part of its wall is a
/// whole turn: material at the radius `around` its thread everywhere halfway
/// down, no open side at an edge. None when the kernel cannot tell.
fn whole_turn<K: Kernel>(kernel: &K, shape: &K::Shape, c: &Cylinder, around: f64) -> Option<bool> {
    let points = ring(c, around, &[0.5]);
    let inside = inside_about(kernel, shape, c, &points)?;
    // (Asked again: one crossing missed at an edge of the thread's faces
    // would open a whole hole.)
    let empty: Vec<[f64; 3]> = points
        .into_iter()
        .zip(inside)
        .filter_map(|(p, inside)| (!inside).then_some(p))
        .collect();
    if empty.is_empty() {
        return Some(true);
    }
    let inside = kernel.points_inside(shape, &empty).ok()?;
    Some(inside.iter().all(|i| *i))
}

/// Whether a bore that was measured before its thread is still in
/// the body (H1c): a later feature may have filled it, bent the body or cut
/// a wider hole there. Nothing in it out to the radius `clear` (its wall, or
/// a straight thread's crests, which stand inside a wall drilled wider than
/// its minor diameter), and material around its thread for most of the turn.
/// `inside` tells which points are in the body; when it cannot, the bore is
/// not taken (never plunge into a place not known to be a hole).
fn bore_open(
    c: &Cylinder,
    clear: f64,
    around: f64,
    inside: impl Fn(&[[f64; 3]]) -> Option<Vec<bool>>,
) -> bool {
    const SHARES: [f64; 7] = [0.03, 0.2, 0.35, 0.5, 0.65, 0.8, 0.97];
    // (On the axis a turn is one point.)
    let mut within: Vec<[f64; 3]> = ring(c, 0.0, &SHARES).into_iter().step_by(TURN).collect();
    within.extend(ring(c, (clear - UNDER).max(0.0), &SHARES));
    let about = ring(c, around, &[0.25, 0.5, 0.75]);
    let (Some(within), Some(about)) = (inside(&within), inside(&about)) else {
        return false;
    };
    !within.is_empty()
        && within.iter().all(|i| !i)
        && 2 * about.iter().filter(|i| **i).count() > about.len()
}

/// Whether the shaft a modelled thread was cut into is still in the body
/// (mitcad#7221): material in it out to the thread's `root`, none around it
/// for most of the turn. Not looked at near its ends, which chamfers take.
fn shaft_stands(
    c: &Cylinder,
    root: f64,
    around: f64,
    inside: impl Fn(&[[f64; 3]]) -> Option<Vec<bool>>,
) -> bool {
    const SHARES: [f64; 3] = [0.25, 0.5, 0.75];
    let within = ring(c, (root - UNDER).max(0.0), &SHARES);
    let about = ring(c, around, &SHARES);
    let (Some(within), Some(about)) = (inside(&within), inside(&about)) else {
        return false;
    };
    2 * within.iter().filter(|i| **i).count() > within.len()
        && 2 * about.iter().filter(|i| !**i).count() > about.len()
}

/// The work Z where the bore `bore` is empty from its top (`above`) or its
/// bottom on: its end, or, where a body joined since fills it there (a boss
/// sunk into the plate it was joined to, mitcad#7251), the last place that a
/// line along it comes out of the material. `clear` is the radius that is
/// empty in it. None when it is filled from end to end, or when the kernel
/// cannot tell.
fn emptied<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    bore: &Wall,
    clear: f64,
    above: bool,
) -> Option<f64> {
    let (end, other, within) = if above {
        (bore.top, bore.bottom, bore.top - UNDER)
    } else {
        (bore.bottom, bore.top, bore.bottom + UNDER)
    };
    // The lines along the bore, at a work Z: on its axis, then around it.
    let cylinder = bore.cylinder();
    let at = |z: f64, radius: f64| {
        let share = (z - bore.bottom) / (bore.top - bore.bottom);
        ring(&cylinder, radius, &[share])
    };
    let on_axis = at(within, 0.0);
    let on_axis = on_axis.get(..1)?;
    if !kernel.points_inside(shape, on_axis).ok()?.contains(&true) {
        return Some(end);
    }
    let lines = |z: f64| {
        let mut points = at(z, (clear - UNDER).max(0.0));
        points.extend(at(z, 0.0).into_iter().take(1));
        points
    };
    let starts = lines(within);
    // (Something in it that does not fill it leaves it as it is.)
    if kernel.points_inside(shape, &starts).ok()?.contains(&false) {
        return Some(end);
    }
    let mut out = 0.0_f64;
    for (from, to) in starts.into_iter().zip(lines(other)) {
        let crossings = kernel.segment_crossings(shape, from, to).ok()?;
        let (t, _) = crossings.iter().find(|(_, enters)| !enters)?;
        out = out.max(*t);
    }
    Some(within + out * (other - within))
}

/// The bore of the wall `name`, measured before its thread (`hole`: its
/// Hole feature's hole), each end
/// brought back to where later features left it (mitcad#7239): to a wider
/// hole cut over it (a counterbore), to a cone on its axis that opens it (a
/// countersink), to where a body joined since stops filling it
/// ([`emptied`], within the radius `clear`), and, with no material left
/// around the end, to where the material around it starts (the face cut
/// lower). None when that cannot be told.
#[allow(clippy::too_many_arguments)]
fn bore_left<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    mut bore: Wall,
    name: &FaceName,
    hole: Option<(FeatureUid, usize)>,
    hole_of: &dyn Fn(&FaceName) -> Option<(FeatureUid, usize)>,
    (clear, around): (f64, f64),
    walls: &[Wall],
    cones: &[Cone],
) -> Option<Wall> {
    // Points around the bore at a work Z.
    let about = |bore: &Wall, radius: f64, z: f64| {
        let share = (z - bore.bottom) / (bore.top - bore.bottom);
        ring(&bore.cylinder(), radius, &[share])
    };
    // (Not the same hole's own steps, nor what its thread made of the wall.)
    let wall = wall_under_thread(name);
    let wider = |bore: &Wall, w: &Wall| {
        w.internal
            && same_axis(w.center, bore.center)
            && w.radius > bore.radius + SAME
            && (hole.is_none() || w.aliases.iter().find_map(hole_of) != hole)
            && !w.aliases.iter().any(|a| wall_under_thread(a) == wall)
    };
    for above in [true, false] {
        while let Some(z) = walls.iter().find_map(|w| {
            let (past, z) = if above {
                (w.top > bore.top - SAME, w.bottom)
            } else {
                (w.bottom < bore.bottom + SAME, w.top)
            };
            (past && z > bore.bottom + SAME && z < bore.top - SAME && wider(&bore, w)).then_some(z)
        }) {
            bore.end_at(above, z);
        }
        for c in cones {
            if c.thread || !same_axis(c.center, bore.center) || c.slope.abs() < 1e-9 {
                continue;
            }
            let z = c.z0 + (bore.radius - c.r0) / c.slope;
            if (c.slope > 0.0) != above || z < bore.bottom + SAME || z > bore.top - SAME {
                continue;
            }
            // Its face is there: empty out to it, halfway to the end. (A
            // cone elsewhere on the axis, outside the part, is not.)
            let end = if above { bore.top } else { bore.bottom };
            let half = (z + end) / 2.0;
            let empty = about(&bore, c.radius_at(half) - UNDER, half);
            let inside = inside_about(kernel, shape, &bore.cylinder(), &empty)?;
            if inside.iter().all(|i| !i) {
                bore.end_at(above, z);
            }
        }
        let z = emptied(kernel, shape, &bore, clear, above)?;
        bore.end_at(above, z);
        let (end, other, beside) = if above {
            (bore.top, bore.bottom, bore.top - UNDER)
        } else {
            (bore.bottom, bore.top, bore.bottom + UNDER)
        };
        let beside = about(&bore, around, beside);
        if inside_about(kernel, shape, &bore.cylinder(), &beside)?.contains(&true) {
            continue;
        }
        // The nearest to the end that a line along the bore enters it.
        let mut nearest: Option<f64> = None;
        let lines: Vec<([f64; 3], [f64; 3])> = about(&bore, around, end)
            .into_iter()
            .zip(about(&bore, around, other))
            .collect();
        for crossings in kernel.segments_crossings(shape, &lines).ok()? {
            if let Some((t, _)) = crossings.iter().find(|(_, enters)| *enters) {
                nearest = Some(nearest.map_or(*t, |n| n.min(*t)));
            }
        }
        let z = end + nearest? * (other - end);
        bore.end_at(above, z);
    }
    (bore.top - bore.bottom > SAME).then_some(bore)
}

/// Commands and queries of this file, on a document.
pub trait CamHolesCommands<K: Kernel> {
    /// `cam_holes` (H1a): the holes and bosses of a mill setup's bodies
    /// along its Z, and their groups.
    /// With a drilling (`operation` edited with `changes`, or a new one's
    /// `changes`), also `drilled`: `{picked, added}` the ids of the holes
    /// it picks and its Hole Selection adds, or `{error}`.
    fn cam_holes_json(
        &self,
        setup: &SetupRef,
        operation: Option<u32>,
        changes: Option<CamOperationInput>,
        tool_search: Option<&crate::cam::hole_tools::ToolSearch>,
    ) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamHolesCommands<K> for Document<K> {
    fn cam_holes_json(
        &self,
        setup: &SetupRef,
        operation: Option<u32>,
        changes: Option<CamOperationInput>,
        tool_search: Option<&crate::cam::hole_tools::ToolSearch>,
    ) -> Result<Value, ModelError> {
        let index = self.cam_setup_index(setup)?;
        let setup = &self.state().cam.setups[index];
        if self.cam_on_lathe(setup) {
            return Err(invalid(
                "Holes are found in a mill setup's bodies: a lathe setup drills on its axis.",
            ));
        }
        let sf = self.cam_setup_frame(setup).map_err(invalid)?;
        let holes = self.cam_holes(setup, &sf).map_err(invalid)?;
        let mut answer = json!({
            "holes": holes.iter().enumerate().map(|(i, h)| h.json(i)).collect::<Vec<_>>(),
            "groups": groups(&holes),
        });
        if operation.is_some() || changes.is_some() {
            let op = self.cam_operation_with(setup, operation, changes.unwrap_or_default())?;
            answer["drilled"] = match self.cam_hole_selection_fix(setup, &op, &holes) {
                Ok((picked, added)) => {
                    // The drill they call for (HR1).
                    if let Some(search) = tool_search {
                        answer["tool"] = self.cam_hole_tool(
                            setup, operation, &op, &holes, &picked, &added, search,
                        )?;
                    }
                    json!({"picked": picked, "added": added})
                }
                // The fix where one is known (idea A1): the Bottom to use.
                Err((e, Some(bottom))) => json!({"error": e, "fix": {"bottom": bottom}}),
                Err((e, None)) => json!({"error": e}),
            };
        }
        Ok(answer)
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamHolesOps<K: Kernel> {
    /// The holes and bosses of a mill setup's bodies (H1a), in the order:
    /// holes before bosses, by diameter, then from the highest top, then
    /// by Y and X.
    fn cam_holes(&self, setup: &CamSetup, sf: &SetupFrame) -> Result<Vec<FoundHole>, String>;

    /// [`Self::cam_holes`] along the Z of a frame: a lathe setup's too,
    /// whose hole on the spindle axis is at 0, 0 (mitcad#7230).
    fn cam_holes_along(
        &self,
        setup: &CamSetup,
        frame: &WorkFrame,
    ) -> Result<Vec<FoundHole>, String>;

    /// [`Self::cam_holes_along`] found afresh.
    fn cam_holes_found_now(
        &self,
        setup: &CamSetup,
        frame: &WorkFrame,
    ) -> Result<Vec<FoundHole>, String>;

    /// Puts the bores of a body's threaded holes, as they were `measured`
    /// before their threads ([`Self::cam_measured_bores`]), in place of what
    /// the threads left of their walls. The pieces left become the whole
    /// bore (mitcad#7239), and a bore with no piece left is added (H1c).
    /// Each as far as it is still in the body ([`bore_left`],
    /// [`bore_open`]): the answer has those, in the body's coordinates.
    /// `placed` and `frame` are what `walls` and `cones` were read with.
    fn cam_take_threaded_bores(
        &self,
        measured: Vec<MeasuredBore>,
        shape: &K::Shape,
        placed: &Transform,
        frame: &WorkFrame,
        walls: &mut Vec<Wall>,
        cones: &[Cone],
    ) -> Vec<(MeasuredBore, Cylinder)>;

    /// Whether there is no material past a wall's end (`above`: its top,
    /// else its bottom): for a hole the point on its axis just past it (a
    /// floor thinner than that is a break-out), for a boss a point just
    /// outside its wall there; without the kernel's point test, yes when
    /// the end is the body's highest or lowest point, else not known.
    fn cam_hole_open(
        &self,
        shape: &K::Shape,
        wall: &Wall,
        above: bool,
        span: Option<(f64, f64)>,
    ) -> Option<bool>;

    /// The holes a drilling's Hole Selection (H1b) adds to its picks: the
    /// indices in `holes` of the picked holes and of the added ones, in
    /// that order. A pick that is no hole's wall (a sketch point, an
    /// edge) is drilled but compares with nothing. A found blind hole
    /// the drilling's Bottom would go deeper than is refused (the drill's
    /// point may go past a drill point's wall by its own length).
    fn cam_hole_selection(
        &self,
        setup: &CamSetup,
        op: &CamOperation,
        holes: &[FoundHole],
    ) -> Result<(Vec<usize>, Vec<usize>), String>;

    /// As [`Self::cam_hole_selection`], a refusal with its fix where one
    /// is known (idea A1): for a found blind hole too shallow, the deepest
    /// Bottom that keeps the tip in every found blind hole (work Z, mm,
    /// rounded up to 0.01 so it is never deeper).
    fn cam_hole_selection_fix(
        &self,
        setup: &CamSetup,
        op: &CamOperation,
        holes: &[FoundHole],
    ) -> Result<(Vec<usize>, Vec<usize>), SelectionRefusal>;

    /// [`Self::cam_hole_selection_fix`]; with `before`, as CAM read the
    /// holes and their threads before mitcad#7221 ([`FoundBefore`]).
    fn cam_hole_selection_as(
        &self,
        setup: &CamSetup,
        op: &CamOperation,
        holes: &[FoundHole],
        before: bool,
    ) -> Result<(Vec<usize>, Vec<usize>), SelectionRefusal>;

    /// The shafts of a body whose faces their modelled threads took, as they
    /// were before the thread (H1c, `threads` has them, mitcad#7221), in the
    /// body's coordinates: those still in its shape ([`shaft_stands`]).
    fn cam_threaded_walls(
        &self,
        threads: &BodyThreads,
        body: BodyUid,
        shape: &K::Shape,
    ) -> Vec<(FaceName, Cylinder)>;

    /// The bore whose wall is named `face`: what a pick of a threaded hole's
    /// wall is once its thread took the face (mitcad#7234), where its body
    /// is now and as far as later features left it, as `cam_holes` finds it
    /// (mitcad#7247).
    fn cam_threaded_wall(&self, body: BodyUid, face: &FaceName) -> Option<Cylinder>;

    /// As [`Self::cam_threaded_wall`], for a bore that is a whole turn: no
    /// open side at an edge, by the material around its thread.
    fn cam_whole_threaded_wall(&self, body: BodyUid, face: &FaceName) -> Option<Cylinder>;

    /// The axis of a reference: its own, or, for a tapped hole's wall its
    /// modelled thread took, the bore's.
    fn cam_axis(&self, at: &GeomRef) -> Option<DatumAxis>;

    /// The one of [`Self::cam_measured_bores`] named `face` as it is in the
    /// body now, taken along its own axis as [`Self::cam_take_threaded_bores`]
    /// takes it; asked of the kernel once for each version of the body
    /// ([`CamBoresTold`]).
    fn cam_threaded_bore(&self, body: BodyUid, face: &FaceName) -> Option<BoreNow>;

    /// The bores of a body's threaded holes as they were before their
    /// threads, whether or not they are still in the body: those the Hole
    /// and Thread features kept, their copies' too
    /// ([`Document::threaded_bores`], mitcad#7246, mitcad#7247), and those of
    /// the modelled threads that only the design's resolver has (`threads`,
    /// mitcad#7221).
    fn cam_measured_bores(&self, threads: &BodyThreads, body: BodyUid) -> Vec<MeasuredBore>;

    /// `op` with the holes its Hole Selection finds added to its inputs
    /// (H1b), as Generate, Auto Bottom and the panel's values read it;
    /// itself when it has none.
    fn cam_op_with_holes<'a>(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &'a CamOperation,
    ) -> Result<Cow<'a, CamOperation>, String>;
}

impl<K: Kernel> CamHolesOps<K> for Document<K> {
    fn cam_holes(&self, setup: &CamSetup, sf: &SetupFrame) -> Result<Vec<FoundHole>, String> {
        self.cam_holes_along(setup, &sf.frame)
    }

    fn cam_holes_along(
        &self,
        setup: &CamSetup,
        frame: &WorkFrame,
    ) -> Result<Vec<FoundHole>, String> {
        // Found once per revision, setup and frame (a
        // drilling's panel with every hole picked was slow).
        let bare = CamSetup {
            operations: Vec::new(),
            ..setup.clone()
        };
        let key = format!(
            "{}|{}|{:?}",
            self.revision(),
            serde_json::to_string(&bare).unwrap_or_default(),
            frame
        );
        let last = self.side_cache::<CamHolesFound>();
        if let Ok(kept) = last.0.lock()
            && let Some((k, holes)) = kept.as_ref()
            && *k == key
        {
            return Ok(holes.clone());
        }
        let holes = self.cam_holes_found_now(setup, frame)?;
        // (A read of the threads that a cancel stopped is asked for again.)
        if !self.monitor().is_some_and(|m| m.is_cancelled())
            && let Ok(mut kept) = last.0.lock()
        {
            *kept = Some((key, holes.clone()));
        }
        Ok(holes)
    }

    fn cam_holes_found_now(
        &self,
        setup: &CamSetup,
        frame: &WorkFrame,
    ) -> Result<Vec<FoundHole>, String> {
        let kernel = self.kernel();
        let mut found = Vec::new();
        let bodies = self.cam_setup_bodies_at(setup)?;
        let machined: BTreeSet<BodyUid> = bodies.iter().map(|(body, ..)| *body).collect();
        let threads = self.cam_threads(&machined);
        // (Those the resolver leaves out, and the diameters they were cut at.)
        let wall_threads = self.wall_threads();
        for (body, placed, occurrence) in bodies {
            let Some(shape) = self.body_shape(body) else {
                continue;
            };
            let on_faces = threads.by_face(body);
            let work = |point: [f64; 3]| frame.to_work(placed.apply_point(point))[2];
            let threaded = self.cam_threaded_walls(&threads, body, shape);
            let (mut walls, cones) = walls_of(
                self,
                (body, shape, self.scaled_unevenly(body)),
                &on_faces,
                &wall_threads,
                &placed,
                frame,
                &threaded,
            )?;
            let measured = self.cam_measured_bores(&threads, body);
            self.cam_take_threaded_bores(measured, shape, &placed, frame, &mut walls, &cones);
            let mut walls = join_pieces(walls);
            for w in &mut walls {
                let own = w.aliases.iter().find_map(|a| wall_threads.of(body, a));
                w.thread = WallThread::of(w, own.as_ref(), &on_faces, threads.of(body), &work);
                // (A bore put in has it already; else a modelled thread's
                // crests are the wall. Its roots are as far out of the wall
                // as it was cut, scaled with a body scaled after it,
                // mitcad#7248.)
                if w.around.is_none() {
                    let modelled = w.thread.as_ref().map(|t| &t.thread).filter(|t| t.modelled);
                    w.around = modelled.map(|t| {
                        let (major, minor) = own.as_ref().map_or((t.major, t.minor), |o| o.cut);
                        let roots = if !w.internal || w.aliases.iter().any(of_thread) {
                            w.radius.max(major / 2.0)
                        } else {
                            w.radius * major / minor
                        };
                        roots + AROUND
                    });
                }
            }
            let walls = join_overlaps(walls);
            // The body's lowest and highest work Z, when the kernel cannot
            // test points.
            let span = kernel.bounding_box(shape).ok().flatten().map(|b| {
                let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
                for i in 0..8 {
                    let p = [
                        if i & 1 == 0 { b.min[0] } else { b.max[0] },
                        if i & 2 == 0 { b.min[1] } else { b.max[1] },
                        if i & 4 == 0 { b.min[2] } else { b.max[2] },
                    ];
                    let z = frame.to_work(placed.apply_point(p))[2];
                    low = low.min(z);
                    high = high.max(z);
                }
                (low, high)
            });
            // Chains of coaxial walls of one side meeting end to end (or
            // across a cone between them), from the top down.
            let mut used = vec![false; walls.len()];
            let mut order: Vec<usize> = (0..walls.len()).collect();
            order.sort_by(|&a, &b| walls[b].top.total_cmp(&walls[a].top));
            for &first in &order {
                if used[first] {
                    continue;
                }
                used[first] = true;
                let mut chain = vec![first];
                loop {
                    let last = &walls[*chain.last().unwrap_or(&first)];
                    let next = order.iter().copied().find(|&k| {
                        let w = &walls[k];
                        !used[k]
                            && w.internal == last.internal
                            && same_axis(w.center, last.center)
                            && (w.top - last.bottom).abs() < SAME.max(gap_cone(&cones, last, w))
                    });
                    let Some(k) = next else { break };
                    used[k] = true;
                    chain.push(k);
                }
                let steps: Vec<HoleStep> = chain
                    .iter()
                    .map(|&k| HoleStep {
                        diameter: 2.0 * walls[k].radius,
                        top: walls[k].top,
                        bottom: walls[k].bottom,
                    })
                    .collect();
                let first_wall = &walls[chain[0]];
                let last_wall = &walls[*chain.last().unwrap_or(&chain[0])];
                let hole = first_wall.internal;
                let diameters = steps.iter().map(|s| s.diameter);
                let diameter = if hole {
                    diameters.fold(f64::INFINITY, f64::min)
                } else {
                    diameters.fold(0.0, f64::max)
                };
                // (A modelled thread leaves pieces of its bore: its open
                // side is where no material is around the thread.)
                let partial = chain.iter().any(|&k| {
                    let w = &walls[k];
                    if let Some(around) = w.around {
                        if !w.internal {
                            return false;
                        }
                        let points = ring(&w.cylinder(), around, &[0.5]);
                        let Some(inside) = inside_about(kernel, shape, &w.cylinder(), &points)
                        else {
                            return false;
                        };
                        // (Asked again: one crossing missed at an edge of the
                        // thread's faces would make a whole hole partial.)
                        let empty: Vec<[f64; 3]> = points
                            .into_iter()
                            .zip(inside)
                            .filter_map(|(p, inside)| (!inside).then_some(p))
                            .collect();
                        return !empty.is_empty()
                            && kernel
                                .points_inside(shape, &empty)
                                .is_ok_and(|inside| inside.iter().any(|i| !i));
                    }
                    let whole = std::f64::consts::TAU * w.radius * (w.top - w.bottom);
                    w.area > 0.0 && w.area < WHOLE_TURN * whole
                });
                let (top, bottom) = (first_wall.top, last_wall.bottom);
                let end = hole.then(|| {
                    if cones.iter().any(|c| c.ends(last_wall)) {
                        HoleBottom::DrillPoint
                    } else if self.cam_hole_open(shape, last_wall, false, span) == Some(true) {
                        HoleBottom::Through
                    } else {
                        HoleBottom::Flat
                    }
                });
                let countersink = hole
                    && cones
                        .iter()
                        .any(|c| !c.thread && c.meets(first_wall.center, first_wall.radius, top));
                // (A countersink's cone is over a hole's top wall.)
                let open = if countersink {
                    Some(true)
                } else {
                    self.cam_hole_open(shape, first_wall, true, span)
                };
                // The Hole feature of this design that made it, for telling.
                let faces: Vec<&FaceName> = chain.iter().flat_map(|&k| &walls[k].aliases).collect();
                let feature = faces.iter().find_map(|face| self.hole_of_face(face));
                let told_before = faces.iter().find_map(|face| self.thread_told_before(face));
                let here = feature.is_some() && told_before.is_some();
                let drill_wall = chain
                    .iter()
                    .copied()
                    .min_by(|&a, &b| {
                        let (ra, rb) = (walls[a].radius, walls[b].radius);
                        if hole {
                            ra.total_cmp(&rb)
                        } else {
                            rb.total_cmp(&ra)
                        }
                    })
                    .unwrap_or(chain[0]);
                let step_threads: Vec<Option<FoundThread>> = chain
                    .iter()
                    .map(|&k| {
                        let on = walls[k].thread.as_ref()?;
                        Some(on.told((top, bottom), walls[k].top, here))
                    })
                    .collect();
                let drilled = chain.iter().position(|&k| k == drill_wall);
                let thread = drilled.and_then(|k| step_threads[k].clone());
                let thread_problem = if thread.is_none() {
                    let mut own = walls[drill_wall].aliases.iter();
                    own.find_map(|face| on_faces.problem(face))
                } else {
                    None
                };
                let before = FoundBefore {
                    // (A modelled thread's bore: only a Hole feature's own,
                    // no copy's.)
                    found: !walls[drill_wall].modelled_thread
                        || (told_before.is_some()
                            && walls[drill_wall]
                                .aliases
                                .iter()
                                .any(|face| face.role.starts_with("hole"))),
                    depth: told_before
                        .as_ref()
                        .and_then(|(_, depth)| *depth)
                        .filter(|depth| *depth < top - bottom - SAME),
                    thread: told_before.map(|(words, _)| words),
                };
                found.push(FoundHole {
                    body,
                    occurrence: occurrence.clone(),
                    drill_face: walls[drill_wall].names[0].clone(),
                    faces: chain.iter().flat_map(|&k| walls[k].names.clone()).collect(),
                    aliases: chain
                        .iter()
                        .flat_map(|&k| walls[k].aliases.clone())
                        .collect(),
                    hole,
                    center: first_wall.center,
                    diameter,
                    top,
                    bottom,
                    steps,
                    step_threads,
                    end,
                    partial,
                    countersink,
                    open,
                    feature,
                    thread,
                    thread_problem,
                    before,
                    modelled_thread: walls[drill_wall].modelled_thread,
                    axis_point: placed.apply_point(walls[drill_wall].high_end),
                    threaded_bore: walls[drill_wall].bore,
                });
            }
        }
        found.sort_by(|a, b| {
            b.hole
                .cmp(&a.hole)
                .then(a.diameter.total_cmp(&b.diameter))
                .then(b.top.total_cmp(&a.top))
                .then(a.center[1].total_cmp(&b.center[1]))
                .then(a.center[0].total_cmp(&b.center[0]))
        });
        Ok(found)
    }

    fn cam_take_threaded_bores(
        &self,
        measured: Vec<MeasuredBore>,
        shape: &K::Shape,
        placed: &Transform,
        frame: &WorkFrame,
        walls: &mut Vec<Wall>,
        cones: &[Cone],
    ) -> Vec<(MeasuredBore, Cylinder)> {
        let kernel = self.kernel();
        let hole_of = |face: &FaceName| self.hole_of_face(face);
        let mut taken = Vec::new();
        let mut bores: Vec<(MeasuredBore, Wall)> = Vec::new();
        for measured in measured {
            let names = measured.names.clone();
            let bore = names
                .first()
                .map(ToString::to_string)
                .and_then(|name| wall_of(&measured.cylinder, name, names, 0.0, placed, frame));
            let Some(bore) = bore else {
                continue;
            };
            let known = measured.resolved
                && bores.iter().any(|(_, b)| {
                    same_axis(b.center, bore.center)
                        && (b.radius - bore.radius).abs() < SAME
                        && bore.bottom < b.top - SAME
                        && bore.top > b.bottom + SAME
                });
            if !known {
                bores.push((measured, bore));
            }
        }
        // (The wider first: a narrower one on its axis ends where it does.)
        bores.sort_by(|a, b| b.1.radius.total_cmp(&a.1.radius));
        for (measured, bore) in bores {
            let names = &measured.names;
            let pieces: Vec<usize> = (0..walls.len())
                .filter(|&i| {
                    let w = &walls[i];
                    names.iter().any(|name| w.piece_of(name, &bore))
                        // (A cosmetic taper pipe thread's cone on it.)
                        || (w.coned != Coned::No
                            && w.internal
                            && same_axis(w.center, bore.center)
                            && (w.radius - bore.radius).abs() < SAME
                            && w.bottom < bore.top - SAME
                            && w.top > bore.bottom + SAME)
                })
                .collect();
            // (Its face is elsewhere: a later feature bent the body. One on
            // its axis is of another body joined since, mitcad#7251.)
            let elsewhere = pieces.is_empty()
                && walls.iter().any(|w| {
                    w.aliases
                        .iter()
                        .any(|a| names.iter().any(|name| a.matches(name)))
                        && !names.iter().any(|name| w.along(name, &bore))
                });
            if elsewhere {
                continue;
            }
            let (around, clear) = (measured.around(), measured.clear());
            let hole = names.iter().find_map(hole_of);
            let Some(mut bore) = bore_left(
                kernel,
                shape,
                bore,
                &names[0],
                hole,
                &hole_of,
                (clear, around),
                walls,
                cones,
            ) else {
                continue;
            };
            let c = bore.cylinder();
            if !bore_open(&c, clear, around, |points| {
                inside_about(kernel, shape, &c, points)
            }) {
                continue;
            }
            let threaded = Some((bore.top, bore.bottom));
            for &i in &pieces {
                let piece = &mut walls[i];
                piece.threaded = both(piece.threaded, threaded);
                // (A wall the thread took has no face that shows where it
                // ends now: it ends where the bore does, also under a later
                // counterbore.)
                if bore.top > piece.top || piece.modelled_thread {
                    piece.end_at(true, bore.top);
                }
                if bore.bottom < piece.bottom || piece.modelled_thread {
                    piece.end_at(false, bore.bottom);
                }
                piece.bore = true;
                piece.around = Some(around);
            }
            if pieces.is_empty() {
                bore.modelled_thread = true;
                bore.bore = true;
                bore.around = Some(around);
                bore.threaded = threaded;
                walls.push(bore);
            }
            taken.push((measured, c));
        }
        taken
    }

    fn cam_hole_open(
        &self,
        shape: &K::Shape,
        wall: &Wall,
        above: bool,
        span: Option<(f64, f64)>,
    ) -> Option<bool> {
        let (end, step) = if above {
            (wall.high_end, UNDER)
        } else {
            (wall.low_end, -UNDER)
        };
        let mut probe: [f64; 3] = std::array::from_fn(|i| end[i] + wall.up[i] * step);
        if !wall.internal {
            // Beside the boss, any way square to its axis, back inside its
            // height.
            let side = unit(cross(wall.up, [1.0, 0.0, 0.0]))
                .or_else(|| unit(cross(wall.up, [0.0, 1.0, 0.0])))
                .unwrap_or([1.0, 0.0, 0.0]);
            let off = wall.radius + UNDER;
            probe = std::array::from_fn(|i| end[i] + side[i] * off - wall.up[i] * step);
        }
        match self.kernel().points_inside(shape, &[probe]) {
            Ok(inside) => inside.first().map(|inside| !inside),
            Err(_) => span
                .is_some_and(|(low, high)| {
                    if above {
                        wall.top >= high - SAME
                    } else {
                        wall.bottom <= low + SAME
                    }
                })
                .then_some(true),
        }
    }

    fn cam_hole_selection(
        &self,
        setup: &CamSetup,
        op: &CamOperation,
        holes: &[FoundHole],
    ) -> Result<(Vec<usize>, Vec<usize>), String> {
        self.cam_hole_selection_fix(setup, op, holes)
            .map_err(|(e, _)| e)
    }

    fn cam_hole_selection_fix(
        &self,
        setup: &CamSetup,
        op: &CamOperation,
        holes: &[FoundHole],
    ) -> Result<(Vec<usize>, Vec<usize>), SelectionRefusal> {
        self.cam_hole_selection_as(setup, op, holes, false)
    }

    fn cam_hole_selection_as(
        &self,
        setup: &CamSetup,
        op: &CamOperation,
        holes: &[FoundHole],
        before: bool,
    ) -> Result<(Vec<usize>, Vec<usize>), SelectionRefusal> {
        let picked: Vec<usize> = op
            .inputs
            .iter()
            .filter_map(|input| holes.iter().position(|h| h.is_picked(input)))
            .collect();
        let Some(rule) = op.kind.hole_selection() else {
            return Ok((picked, Vec::new()));
        };
        let plain = |e: String| (e, None);
        rule.check().map_err(plain)?;
        let min = self
            .cam_value(&rule.min, ValueKind::Length)
            .map_err(plain)?;
        let max = self
            .cam_value(&rule.max, ValueKind::Length)
            .map_err(plain)?;
        if let (Some(min), Some(max)) = (min, max)
            && min > max + SAME
        {
            return Err(plain(
                "Hole Selection's smallest diameter is larger than its largest.".to_owned(),
            ));
        }
        let by_thread = rule.mode == HoleSelectMode::SameThread;
        let compares = rule.mode == HoleSelectMode::SameDiameter
            || by_thread
            || rule.same_depth
            || rule.same_top;
        // The thread of a hole, as compared (idea C6).
        let thread = |h: &FoundHole| {
            if before {
                h.before.thread.clone()
            } else {
                h.thread.as_ref().map(|t| t.designation.clone())
            }
        };
        if by_thread && !picked.is_empty() && picked.iter().all(|&p| thread(&holes[p]).is_none()) {
            return Err(plain(
                "Same Thread takes the thread of a picked tapped hole: no picked hole has one \
                 (a Hole feature's or a Thread's)."
                    .to_owned(),
            ));
        }
        if compares && picked.is_empty() {
            return Err(plain(if rule.mode == HoleSelectMode::SameDiameter {
                "Same Diameter takes the diameter of a picked hole: pick a hole's wall."
            } else if by_thread {
                "Same Thread takes the thread of a picked hole: pick a tapped hole's wall."
            } else {
                "Only Same Hole Depth and Only Same Z Top compare with a picked hole: pick a hole's wall."
            }
            .to_owned()));
        }
        let near = |a: f64, b: f64| (a - b).abs() < SAME;
        let like = |c: &FoundHole, p: &FoundHole| {
            (rule.mode != HoleSelectMode::SameDiameter || near(c.diameter, p.diameter))
                && (!by_thread || (thread(c).is_some() && thread(c) == thread(p)))
                && (!rule.same_depth || near(c.depth(), p.depth()))
                && (!rule.same_top || near(c.top, p.top))
        };
        let in_range = |c: &FoundHole| {
            rule.mode != HoleSelectMode::DiameterRange
                || (min.is_none_or(|m| c.diameter >= m - SAME)
                    && max.is_none_or(|m| c.diameter <= m + SAME))
        };
        let added: Vec<usize> = (0..holes.len())
            .filter(|i| !picked.contains(i))
            .filter(|&i| {
                let c = &holes[i];
                // Never a hole under material or not known to be open.
                c.hole
                    && (!before || c.before.found)
                    && c.open == Some(true)
                    && (rule.partial || !c.partial)
                    && in_range(c)
                    && (!compares || picked.iter().any(|&p| like(c, &holes[p])))
            })
            .collect();
        // The tip's lowest Z with a Bottom given (Auto Bottom takes the
        // blind walls' shared floor itself).
        if let Some(bottom) = self
            .cam_value(&op.depths.bottom, ValueKind::Length)
            .map_err(plain)?
        {
            // (A Helical Bore's end mill has no point.)
            let point = setup
                .machine
                .as_deref()
                .and_then(|m| self.state().cam.machine(m))
                .and_then(|m| m.tools.get(op.tool))
                .map_or(0.0, super::drill_point_length);
            let tip = match &op.kind {
                OperationKind::Drill {
                    tip_through: true,
                    break_through,
                    ..
                } => {
                    bottom
                        - point
                        - self
                            .cam_value(break_through, ValueKind::Length)
                            .map_err(plain)?
                            .unwrap_or(0.0)
                }
                _ => bottom,
            };
            // The first too shallow hole is named; the fix clears them all.
            let mut first: Option<usize> = None;
            let mut need = 0.0_f64;
            for &i in &added {
                let h = &holes[i];
                let allowed = match h.end {
                    Some(HoleBottom::Through) | None => continue,
                    Some(HoleBottom::DrillPoint) => h.bottom - point,
                    Some(HoleBottom::Flat) => h.bottom,
                };
                if tip < allowed - SAME {
                    first.get_or_insert(i);
                    need = need.max(allowed - tip);
                }
            }
            if let Some(i) = first {
                let h = &holes[i];
                let fix = ((bottom + need) * 100.0).ceil() / 100.0;
                if matches!(
                    op.kind,
                    OperationKind::HelicalBore { .. } | OperationKind::ThreadMill { .. }
                ) {
                    return Err((
                        "Hole Selection found a hole less deep than the Bottom: leave the Bottom empty, so that each hole is cut to its own."
                            .to_owned(),
                        Some(fix),
                    ));
                }
                // Which hole: a place the view shows, its X and Y only in
                // the detail for agents and the log (mitcad#6495).
                let depth = round(h.depth());
                return Err((
                    crate::notice::placed(
                        format!(
                            "Hole Selection found a hole {depth} mm deep: the drilling's Bottom goes deeper. \
                             Tick Only Same Hole Depth, or set the Bottom."
                        ),
                        crate::notice::NoticePlace::point(h.axis_point),
                        format!(
                            "Hole Selection found a hole {depth} mm deep at X{} Y{}: the drilling's Bottom goes deeper. \
                             Tick Only Same Hole Depth, or set the Bottom.",
                            round(h.center[0]),
                            round(h.center[1]),
                        ),
                    ),
                    Some(fix),
                ));
            }
        }
        Ok((picked, added))
    }

    fn cam_threaded_walls(
        &self,
        threads: &BodyThreads,
        body: BodyUid,
        shape: &K::Shape,
    ) -> Vec<(FaceName, Cylinder)> {
        threads
            .of(body)
            .filter_map(|thread| {
                let modelled = thread.modeled.as_ref()?;
                let wall = thread.wall_cylinder().filter(|w| !w.internal)?;
                let name = thread.on.last().or(thread.on_grooves.first())?;
                let around = wall.radius.max(thread.major / 2.0) + AROUND;
                let inside = |points: &[[f64; 3]]| self.kernel().points_inside(shape, points).ok();
                shaft_stands(&wall, modelled.root / 2.0, around, inside)
                    .then(|| (name.clone(), wall))
            })
            .collect()
    }

    fn cam_threaded_wall(&self, body: BodyUid, face: &FaceName) -> Option<Cylinder> {
        self.cam_threaded_bore(body, face).map(|bore| bore.cylinder)
    }

    fn cam_whole_threaded_wall(&self, body: BodyUid, face: &FaceName) -> Option<Cylinder> {
        let bore = self.cam_threaded_bore(body, face)?;
        bore.whole.then_some(bore.cylinder)
    }

    fn cam_axis(&self, at: &GeomRef) -> Option<DatumAxis> {
        if let Ok(axis) = self.resolve_axis(at) {
            return Some(axis);
        }
        let GeomRef::Face { body, face } = at else {
            return None;
        };
        let axis = self.cam_threaded_wall(*body, face)?.axis;
        // (As the axis of any cylindrical face points.)
        Some(DatumAxis {
            origin: axis.origin,
            direction: canonical_axis(unit(axis.direction)?),
        })
    }

    fn cam_threaded_bore(&self, body: BodyUid, face: &FaceName) -> Option<BoreNow> {
        let shape = self.body_shape(body)?;
        let threads = self.cam_threads(&BTreeSet::from([body]));
        let measured = self.cam_measured_bores(&threads, body);
        let named = |names: &[FaceName]| names.iter().any(|name| name.matches(face));
        measured
            .iter()
            .filter(|bore| named(&bore.names))
            .find_map(|bore| {
                let axis = bore.cylinder.axis;
                let frame = frame_along(axis.direction)?;
                let asked = self
                    .body_version(body)
                    .map(|version| format!("{version}|{:?}|{measured:?}", frame.z));
                let bores = self.side_cache::<CamBoresTold>().told(asked, || {
                    // (Nothing is known of a bore without the point test.)
                    let kernel = self.kernel();
                    kernel.points_inside(shape, &[axis.origin]).ok()?;
                    let placed = Transform::IDENTITY;
                    let (mut walls, cones) = walls_of(
                        self,
                        (body, shape, self.scaled_unevenly(body)),
                        &threads.by_face(body),
                        &self.wall_threads(),
                        &placed,
                        &frame,
                        &[],
                    )
                    .ok()?;
                    let taken = self.cam_take_threaded_bores(
                        measured.clone(),
                        shape,
                        &placed,
                        &frame,
                        &mut walls,
                        &cones,
                    );
                    let now = taken.into_iter().map(|(bore, cylinder)| BoreNow {
                        whole: whole_turn(kernel, shape, &cylinder, bore.around()) == Some(true),
                        names: bore.names,
                        cylinder,
                    });
                    Some(now.collect())
                })?;
                bores.iter().find(|now| named(&now.names)).cloned()
            })
    }

    fn cam_measured_bores(&self, threads: &BodyThreads, body: BodyUid) -> Vec<MeasuredBore> {
        let mut bores: Vec<MeasuredBore> = self
            .threaded_bores(body)
            .into_iter()
            .map(|b| MeasuredBore {
                names: vec![b.wall],
                cylinder: b.cylinder,
                major: b.major,
                minor: b.minor,
                resolved: false,
            })
            .collect();
        let kept: Vec<FaceName> = bores
            .iter()
            .flat_map(|bore| bore.names.iter().map(wall_under_thread))
            .collect();
        // The other modelled threads' (linked designs').
        for thread in threads.of(body) {
            if thread.modeled.is_none() || !thread.internal {
                continue;
            }
            // (Its wall is among those above.)
            let mut on = thread.on.iter().chain(&thread.on_grooves);
            if on.any(|on| kept.contains(&wall_under_thread(on))) {
                continue;
            }
            let names: Vec<FaceName> = if thread.on.is_empty() {
                thread.on_grooves.iter().take(1).cloned().collect()
            } else {
                thread.on.iter().rev().cloned().collect()
            };
            if let Some(cylinder) = thread.wall_cylinder() {
                bores.push(MeasuredBore {
                    names,
                    cylinder,
                    major: thread.major,
                    minor: thread.minor,
                    resolved: true,
                });
            }
        }
        bores
    }

    fn cam_op_with_holes<'a>(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &'a CamOperation,
    ) -> Result<Cow<'a, CamOperation>, String> {
        if op.kind.hole_selection().is_none() {
            return Ok(Cow::Borrowed(op));
        }
        if self.cam_on_lathe(setup) {
            return Err(LATHE_SELECTION.to_owned());
        }
        let found = self.cam_holes(setup, sf)?;
        let (_, added) = self.cam_hole_selection(setup, op, &found)?;
        let mut op = op.clone();
        for i in added {
            op.inputs.push(found[i].input()?);
        }
        Ok(Cow::Owned(op))
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamHolesOps2<K: Kernel> {
    /// A drilling whose drill is larger than its holes (HR1), in words,
    /// unless its Accept Oversize is ticked: a plain hole's diameter, a
    /// tapped hole's tap drill and a little over
    /// ([`crate::cam::hole_tools::TAP_DRILL_OVER`]). None for any other
    /// operation, a tool not a drill, and holes not found.
    fn cam_drill_oversize(&self, setup: &CamSetup, op: &CamOperation) -> Option<String>;

    /// The same, kept while the operation's `fingerprint`, its name, the
    /// threads of the setup's bodies and the bodies are what they were
    /// (`cam_setups`, for the Browser's mark; mitcad#7220). None while no
    /// body is built.
    fn cam_drill_oversize_kept(
        &self,
        setup: &CamSetup,
        op: &CamOperation,
        fingerprint: u128,
    ) -> Option<String>;

    /// The drill of a drilling whose size is checked against its holes:
    /// none for another operation or tool, a suppressed one, one with
    /// Accept Oversize ticked and one on a lathe.
    fn cam_drill_checked(&self, setup: &CamSetup, op: &CamOperation) -> Option<&CamTool>;

    /// A cutting tap without a Tap Drill of its own, tapping holes of a
    /// taper pipe thread of its size: the tap with that thread's tap drill
    /// (mitcad#7220). A tap tells its size only, so alone it wants a
    /// straight thread's, wider than the hole. None for any other tool or
    /// holes: the tool is as it is.
    fn cam_tap_of_holes(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
        tool: &CamTool,
    ) -> Option<CamTool>;

    /// The same on a lathe (mitcad#7230): the tap going down to `to` (work
    /// Z) on the spindle axis of a setup's `frame`, by the threads of the
    /// Hole features whose holes on the axis it reaches.
    fn cam_tap_on_axis(
        &self,
        setup: &CamSetup,
        frame: &WorkFrame,
        tool: &CamTool,
        to: f64,
    ) -> Option<CamTool>;

    /// The `tool` of `cam_holes` (HR1): the drill for the holes a drilling
    /// drills, from its setup's tools, its machine's, the crib and the
    /// user's libraries.
    #[allow(clippy::too_many_arguments)]
    fn cam_hole_tool(
        &self,
        setup: &CamSetup,
        operation: Option<u32>,
        op: &CamOperation,
        holes: &[FoundHole],
        picked: &[usize],
        added: &[usize],
        search: &crate::cam::hole_tools::ToolSearch,
    ) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamHolesOps2<K> for Document<K> {
    fn cam_drill_oversize(&self, setup: &CamSetup, op: &CamOperation) -> Option<String> {
        let tool = self.cam_drill_checked(setup, op)?;
        let sf = self.cam_setup_frame(setup).ok()?;
        let holes = self.cam_holes(setup, &sf).ok()?;
        let (picked, added) = self.cam_hole_selection(setup, op, &holes).ok()?;
        // The hole the drill is most over.
        let mut worst: Option<(f64, &FoundHole)> = None;
        for h in picked.iter().chain(&added).filter_map(|&i| holes.get(i)) {
            let allowed = match &h.thread {
                Some(t) => t.tap_drill() + crate::cam::hole_tools::TAP_DRILL_OVER,
                None => h.diameter,
            };
            let over = tool.diameter - allowed;
            if over > SAME && worst.is_none_or(|(w, _)| over > w) {
                worst = Some((over, h));
            }
        }
        let (_, h) = worst?;
        Some(match &h.thread {
            Some(t) => format!(
                "{}: the Ø{} drill is over the tap drill Ø{} of its {} holes: the thread would be shallow.",
                op.name,
                round(tool.diameter),
                round(t.tap_drill()),
                t.designation
            ),
            None => format!(
                "{}: Ø{} drill for Ø{} holes: {} mm oversize. Tick Accept Oversize in the drilling if it is meant \
                 (clearance holes).",
                op.name,
                round(tool.diameter),
                round(h.diameter),
                round(tool.diameter - h.diameter)
            ),
        })
    }

    fn cam_drill_oversize_kept(
        &self,
        setup: &CamSetup,
        op: &CamOperation,
        fingerprint: u128,
    ) -> Option<String> {
        self.cam_drill_checked(setup, op)?;
        // A hole made narrower where it is changes no fingerprint: a
        // drilling's has its picks' places, not the bodies they are on.
        let machined: BTreeSet<BodyUid> = self
            .cam_setup_bodies(setup)
            .ok()?
            .into_iter()
            .map(|(body, _)| body)
            .collect();
        let bodies: Vec<Option<u128>> = machined.iter().map(|b| self.body_version(*b)).collect();
        // (The threads are kept for the revision, which building the bodies
        // does not change: not asked for before that.)
        if bodies.iter().all(Option::is_none) {
            return None;
        }
        // Nor does a thread changed on the same bore, which changes no shape.
        let known = self.cam_threads(&machined);
        let threads: Vec<&ResolvedThread> =
            machined.iter().flat_map(|body| known.of(*body)).collect();
        let key = format!("{fingerprint}|{}|{threads:?}|{bodies:?}", op.name);
        let kept = self.side_cache::<CamDrillsOver>();
        if let Ok(map) = kept.0.lock()
            && let Some((k, warning)) = map.get(&op.id)
            && *k == key
        {
            return warning.clone();
        }
        let warning = self.cam_drill_oversize(setup, op);
        if let Ok(mut map) = kept.0.lock() {
            map.insert(op.id, (key, warning.clone()));
        }
        warning
    }

    fn cam_drill_checked(&self, setup: &CamSetup, op: &CamOperation) -> Option<&CamTool> {
        let OperationKind::Drill {
            oversize_ok: false, ..
        } = &op.kind
        else {
            return None;
        };
        if op.suppressed || self.cam_on_lathe(setup) {
            return None;
        }
        setup
            .machine
            .as_deref()
            .and_then(|m| self.state().cam.machine(m))
            .and_then(|m| m.tools.get(op.tool))
            .filter(|t| matches!(t.shape, crate::cam::ToolKind::Drill { .. }))
    }

    fn cam_tap_of_holes(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
        tool: &CamTool,
    ) -> Option<CamTool> {
        if !takes_the_threads_drill(tool)
            || !matches!(op.kind, OperationKind::Drill { .. })
            || self.cam_on_lathe(setup)
        {
            return None;
        }
        let holes = self.cam_holes(setup, sf).ok()?;
        let (picked, added) = self.cam_hole_selection(setup, op, &holes).ok()?;
        let threads = picked
            .iter()
            .chain(&added)
            .filter_map(|&i| holes.get(i)?.thread.as_ref());
        tap_in_threads(tool, threads)
    }

    fn cam_tap_on_axis(
        &self,
        setup: &CamSetup,
        frame: &WorkFrame,
        tool: &CamTool,
        to: f64,
    ) -> Option<CamTool> {
        if !takes_the_threads_drill(tool) {
            return None;
        }
        // (Every step's thread: one may be threaded at the bottom of
        // another's.)
        let holes = self.cam_holes_along(setup, frame).ok()?;
        let threads = holes
            .iter()
            .filter(|h| h.hole && same_axis(h.center, [0.0, 0.0]) && h.top > to + SAME)
            .flat_map(|h| h.thread.iter().chain(h.step_threads.iter().flatten()));
        tap_in_threads(tool, threads)
    }

    #[allow(clippy::too_many_arguments)]
    fn cam_hole_tool(
        &self,
        setup: &CamSetup,
        operation: Option<u32>,
        op: &CamOperation,
        holes: &[FoundHole],
        picked: &[usize],
        added: &[usize],
        search: &crate::cam::hole_tools::ToolSearch,
    ) -> Result<Value, ModelError> {
        use crate::cam::hole_tools::{DrilledHole, places, suggest};
        // The flutes reach from the drilling's Top, the stock top when it
        // sets none, as Generate checks them (mitcad#5406).
        let top = match self
            .cam_value(&op.depths.top, ValueKind::Length)
            .map_err(invalid)?
        {
            Some(top) => top,
            None => self.cam_setup_frame(setup).map_err(invalid)?.stock_max[2],
        };
        let drilled: Vec<DrilledHole> = picked
            .iter()
            .chain(added)
            .filter_map(|&i| holes.get(i))
            .map(|h| drilled_hole(h, top))
            .collect();
        let break_through = match &op.kind {
            OperationKind::Drill {
                tip_through: true,
                break_through,
                ..
            } => self
                .cam_value(break_through, ValueKind::Length)
                .map_err(invalid)?
                .unwrap_or(0.0),
            _ => 0.0,
        };
        let used: Vec<u32> = setup
            .operations
            .iter()
            .filter(|o| Some(o.id) != operation)
            .map(|o| o.tool)
            .collect();
        let machine = setup
            .machine
            .as_deref()
            .and_then(|m| self.state().cam.machine(m));
        Ok(suggest(
            &drilled,
            &places(machine, &used, None),
            search,
            break_through,
        ))
    }
}

/// Commands and queries of this file, on a document.
pub trait CamHolesCommands2<K: Kernel> {
    /// The `cam_hole_plan` query (Make Hole Operations…, HR2): the setup's
    /// holes in groups (as `cam_holes`' `groups`)
    /// within the asked diameters, each with the drill HR1's rule picks
    /// for it (a tapped group its tap drill), and the operations that drill
    /// them: one Drill a group, kept to it by its Hole Selection (Same
    /// Diameter, or Same Thread when tapped, with Only Same Hole Depth and
    /// Only Same Z Top), and one Spot for the ticked groups at each top,
    /// to the Spot Diameter (the smallest drill's when not asked), before
    /// them. A group no drill fits is offered a Helical Bore with an end
    /// mill at hand (`bore`, mitcad#6014): planned when that end mill is
    /// chosen as its tool, and for holes larger than every drill.
    /// Ready for `cam_operation_add`; nothing is changed. A group
    /// without a tool gets an operation without one (tool 0), flagged.
    fn cam_hole_plan_json(
        &self,
        setup: &SetupRef,
        ask: &crate::cam::hole_tools::HolePlanAsk,
    ) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamHolesCommands2<K> for Document<K> {
    fn cam_hole_plan_json(
        &self,
        setup: &SetupRef,
        ask: &crate::cam::hole_tools::HolePlanAsk,
    ) -> Result<Value, ModelError> {
        use crate::cam::hole_tools::{places, spot_depth, spot_pick, suggest, tap_pick};
        let index = self.cam_setup_index(setup)?;
        let setup = &self.state().cam.setups[index];
        if self.cam_on_lathe(setup) {
            return Err(invalid(
                "Make Hole Operations is for a mill setup: a lathe setup drills on its axis.",
            ));
        }
        let sf = self.cam_setup_frame(setup).map_err(invalid)?;
        let holes = self.cam_holes(setup, &sf).map_err(invalid)?;
        // The Top Generate measures the planned operations' flutes from:
        // they set none, so the stock top (mitcad#5406).
        let stock_top = sf.stock_max[2];
        let search = ask.tool_search.clone().unwrap_or_default();
        let used: Vec<u32> = setup.operations.iter().map(|o| o.tool).collect();
        let machine = setup
            .machine
            .as_deref()
            .and_then(|m| self.state().cam.machine(m));
        let places = places(machine, &used, None);
        let machine_tool = |n: u32| machine.and_then(|m| m.tools.get(n));
        // The largest drill searched: a hole larger is for a pocket.
        let largest = places
            .iter()
            .filter(|p| !search.skip.contains(&p.key))
            .flat_map(|p| &p.tools)
            .filter(|t| matches!(t.tool.shape, crate::cam::ToolKind::Drill { .. }))
            .map(|t| t.tool.diameter)
            .fold(0.0, f64::max);
        let in_range =
            |d: f64| ask.min.is_none_or(|m| d >= m - SAME) && ask.max.is_none_or(|m| d <= m + SAME);
        // The input Hole Selection and the templates give a hole, one whose
        // modelled thread took its wall too (`FoundHole::input` alone says
        // how a hole is named).
        let point_of =
            |h: &FoundHole| -> Result<Value, ModelError> { Ok(json!(h.input().map_err(invalid)?)) };
        struct Row {
            group: usize,
            members: Vec<usize>,
            drill: f64,
            number: Option<u32>,
            // HR1's answer, for a tool to add when none is at hand.
            answer: Value,
            // What a Drill's Hole Selection tells apart: the thread or
            // the diameter, the depth and the top. Groups alike in it (a
            // counterbored hole and a plain one of its drill) are one
            // Drill.
            key: String,
            // Bored by an end mill down a helix, not drilled.
            bore: bool,
        }
        // Drillable groups not ticked, by their key.
        let mut left_keys: Vec<String> = Vec::new();
        let mut rows: Vec<Value> = Vec::new();
        let mut ticked: Vec<Row> = Vec::new();
        // Holes drillable here but not ticked: a Spot's Diameter Range
        // must not take them.
        let mut left: Vec<usize> = Vec::new();
        let mut drills: Vec<Value> = Vec::new();
        for (g, members) in group_members(&holes).into_iter().enumerate() {
            let h = &holes[members[0]];
            if !h.hole || !in_range(h.diameter) {
                continue;
            }
            // The plan's Drills set no Top: Generate measures their
            // flutes from the stock top (mitcad#5406).
            let drilled: Vec<_> = members
                .iter()
                .map(|&i| drilled_hole(&holes[i], stock_top))
                .collect();
            let tool = suggest(&drilled, &places, &search, 0.0);
            let target = drilled[0].tap_drill.unwrap_or(h.diameter);
            let chosen = ask.tools.iter().find(|t| t.group == g).map(|t| t.tool);
            // The end mill that bores holes no drill fits (mitcad#6014); a
            // tapped hole keeps its tap drill.
            let deepest = drilled.iter().map(|d| d.depth).fold(0.0, f64::max);
            let bore = if tool.get("pick").is_none() && h.thread.is_none() {
                crate::cam::hole_tools::bore_pick(&places, &search, h.diameter, deepest)
            } else {
                None
            };
            let past_drills = tool.get("pick").is_none()
                && tool.get("short").is_none()
                && target > largest.max(DRILLS_UP_TO) + LARGER_THAN_DRILLS;
            // Bored: with an end mill chosen, or past every drill.
            let bored = match chosen.and_then(machine_tool) {
                Some(t) => crate::cam::hole_tools::bores(t),
                None => past_drills && bore.is_some(),
            };
            let reason = if h.partial {
                Some("Partial holes (cut open at an edge): not drilled here.".to_owned())
            } else if members.iter().any(|&i| holes[i].open != Some(true)) {
                Some("Not open from this setup's side.".to_owned())
            } else if past_drills && !bored {
                Some(format!(
                    "No drill this large (the largest searched is Ø{}): use a Pocket or a Helical Bore.",
                    round(largest)
                ))
            } else {
                None
            };
            let pick = tool.get("pick");
            let from = pick.and_then(|p| p["from"].as_str()).unwrap_or("");
            let bore_number = || {
                let number = bore.as_ref().filter(|_| bored)?["number"].as_u64()?;
                u32::try_from(number).ok()
            };
            let number = chosen.or_else(bore_number).or_else(|| {
                (from == "setup" || from == "machine")
                    .then(|| pick.and_then(|p| p["number"].as_u64()).map(|n| n as u32))
                    .flatten()
            });
            let drill = number
                .and_then(machine_tool)
                .map(|t| t.diameter)
                .or_else(|| pick.and_then(|p| p["diameter"].as_f64()))
                .unwrap_or(target);
            let on = reason.is_none() && !ask.skip_groups.contains(&g);
            let mut row = json!({
                "group": g,
                "count": members.len(),
                "holes": members,
                "diameter": round(h.diameter),
                "drill_diameter": round(target),
                "thread": h.thread.as_ref().map(|t| t.designation.clone()),
                "depth": round(h.depth()),
                "end": h.end.map(HoleBottom::word),
                "top": round(h.top),
                "steps": h.steps.len(),
                "tool": tool.clone(),
                "ticked": on,
            });
            if let Some(n) = number {
                row["number"] = json!(n);
            }
            if let Some(bore) = &bore {
                row["bore"] = bore.clone();
            }
            if bored {
                row["operation"] = json!("helical_bore");
            }
            if let Some(reason) = &reason {
                row["reason"] = json!(reason);
            }
            if let Some(t) = &h.thread {
                row["note"] = json!(if t.tapers {
                    format!("{}: a taper thread, tap drill only.", t.designation)
                } else if ask.tap.unwrap_or(true) {
                    format!("{}: tap drill, then tapped.", t.designation)
                } else {
                    format!(
                        "{}: tap drill only (Tap Threaded Holes is off).",
                        t.designation
                    )
                });
            }
            if let Some(problem) = h.thread_problem {
                row["note"] = json!(no_thread_words(problem));
            }
            if h.steps.len() > 1 && reason.is_none() {
                row["note"] = json!(format!(
                    "{}Stepped (counterbore Ø{}): drilled only, the counterbore later.",
                    row["note"]
                        .as_str()
                        .map(|n| format!("{n} "))
                        .unwrap_or_default(),
                    round(h.steps[0].diameter)
                ));
                if bored {
                    row["note"] = json!(format!(
                        "Stepped (counterbore Ø{}): the narrow hole only, the counterbore later.",
                        round(h.steps[0].diameter)
                    ));
                }
            }
            rows.push(row);
            let key = format!(
                "{}{}|{}|{}",
                if bored { "bore " } else { "" },
                h.thread
                    .as_ref()
                    .map(|t| t.designation.clone())
                    .unwrap_or_else(|| format!("{}", round(h.diameter))),
                round(h.depth()),
                round(h.top)
            );
            if !on {
                if reason.is_none() {
                    left.extend(&members);
                    left_keys.push(key);
                }
                continue;
            }
            ticked.push(Row {
                group: g,
                members,
                drill,
                number,
                answer: tool,
                key,
                bore: bored,
            });
        }
        // Tools not at hand: put in the machine with the operations, under
        // the next free numbers (a library's or the crib's as it is; none
        // fitting: one made to the holes, named to be checked).
        let mut next = machine
            .map(|m| m.tools.tools.iter().map(|t| t.number).max().unwrap_or(0))
            .unwrap_or(0)
            + 1;
        let mut adds: Vec<Value> = Vec::new();
        for r in ticked.iter_mut().filter(|r| r.number.is_none()) {
            r.number = Some(plan_tool(&r.answer, None, &mut next, &mut adds));
        }
        // One Drill a key, its tool the first group's.
        let mut keys: Vec<&str> = Vec::new();
        for r in &ticked {
            if !keys.contains(&r.key.as_str()) {
                keys.push(&r.key);
            }
        }
        let mut drill_rows: Vec<&Row> = Vec::new();
        let tapping = ask.tap.unwrap_or(true);
        let mut taps: Vec<Value> = Vec::new();
        let mut tap_rows: Vec<(usize, Value)> = Vec::new();
        for key in keys {
            let same: Vec<&Row> = ticked.iter().filter(|r| r.key == key).collect();
            let first = same[0];
            let h = &holes[first.members[0]];
            let drill = first.drill;
            let number = first.number;
            let mut kind = json!({"type": "drill", "holes": {
                "mode": if h.thread.is_some() { "same_thread" } else { "same_diameter" },
                "same_depth": true,
                "same_top": true,
            }});
            // The Bottom at the holes' wall bottom; through or ending in a
            // drill point, the point below it (Drill Tip Through Bottom).
            // A flat blind hole is drilled to its floor, never deeper.
            if matches!(
                h.end,
                Some(HoleBottom::Through) | Some(HoleBottom::DrillPoint)
            ) {
                kind["tip_through"] = json!(true);
            }
            let name = match &h.thread {
                Some(t) => format!("Drill {} (Ø{})", t.designation, round(drill)),
                None => format!("Drill Ø{}", round(h.diameter)),
            };
            // A Helical Bore instead (mitcad#6014), each hole to its own
            // bottom, with a finishing pass.
            if first.bore {
                kind = json!({"type": "helical_bore", "finish": {}, "holes": kind["holes"]});
            }
            let name = if first.bore {
                format!("Bore Ø{}", round(h.diameter))
            } else {
                name
            };
            // A group alike but not of this operation: the holes
            // themselves, so the rule cannot take it.
            let alike =
                |other: &str| other.trim_start_matches("bore ") == key.trim_start_matches("bore ");
            let shared = left_keys.iter().any(|k| alike(k))
                || ticked.iter().any(|r| r.key != key && alike(&r.key));
            let inputs: Vec<Value> = if shared {
                kind.as_object_mut().map(|k| k.remove("holes"));
                same.iter()
                    .flat_map(|r| r.members.iter().map(|&i| point_of(&holes[i])))
                    .collect::<Result<_, _>>()?
            } else {
                vec![point_of(h)?]
            };
            // Its tapping (H7a): after the drills, kept to the
            // same holes, to the thread's depth (the whole wall when the
            // thread has none: never past the hole's bottom), and in a
            // hole the drill's point ends in, no lower than where the
            // drill is still its whole width (the drilled-first check
            // refuses the cone; a Helical Bore's end mill leaves none). A
            // taper pipe thread is not tapped here.
            if tapping && let Some(t) = h.thread.as_ref().filter(|t| !t.tapers) {
                let mut bottom = t.depth.map_or(h.bottom, |d| (h.top - d).max(h.bottom));
                let mut floor = h.bottom;
                if kind.get("tip_through").is_none() && !first.bore {
                    let angle = number
                        .and_then(machine_tool)
                        .map(|t| t.shape.clone())
                        .or_else(|| {
                            adds.iter()
                                .find(|a| a["tool"]["number"].as_u64() == number.map(u64::from))
                                .and_then(|a| {
                                    serde_json::from_value(a["tool"]["shape"].clone()).ok()
                                })
                        })
                        .and_then(|s| match s {
                            crate::cam::ToolKind::Drill { point_angle } => Some(point_angle),
                            _ => None,
                        })
                        .unwrap_or(118.0);
                    let point = drill / 2.0 / (angle.to_radians() / 2.0).tan();
                    floor = h.bottom + point;
                    bottom = bottom.max(floor);
                }
                // Tap Clear of Blind Bottom; left empty,
                // the room a rigid tap runs on into, where the thread does
                // not end above it anyway.
                let mut raised = false;
                if !matches!(h.end, Some(HoleBottom::Through)) {
                    match ask.tap_clearance {
                        Some(clear) => bottom += clear.max(0.0),
                        None => {
                            let clear = floor + TAP_CLEAR_PITCHES * t.pitch;
                            raised = bottom < clear - 1e-9;
                            bottom = bottom.max(clear);
                        }
                    }
                }
                let depth = h.top - bottom;
                if depth <= 0.0 {
                    tap_rows.push((
                        first.group,
                        json!({"message": if raised {
                            "Too shallow to tap three pitches above its blind bottom: not tapped. Set Tap Clear of Blind Bottom to what your spindle needs."
                        } else {
                            "Too shallow to tap with this Tap Clear of Blind Bottom: not tapped."
                        }}),
                    ));
                } else {
                    let mut answer =
                        tap_pick(&places, &search, t.major, t.pitch, !t.right_handed, depth);
                    if raised {
                        let words = answer["message"].as_str().unwrap_or("").to_owned();
                        let kept = "The tap stops three pitches above the blind bottom, as a rigid tap runs on past its Bottom.";
                        answer["message"] = json!(format!("{words} {kept}").trim());
                    }
                    let from = answer["pick"]["from"].as_str().unwrap_or("");
                    let tool = if from == "setup" || from == "machine" {
                        answer["pick"]["number"].as_u64().unwrap_or(0) as u32
                    } else {
                        plan_tap(&answer, drill, t, &mut next, &mut adds)
                    };
                    let mut tap_kind = json!({"type": "drill", "cycle": "tapping"});
                    if let Some(holes) = kind.get("holes") {
                        tap_kind["holes"] = holes.clone();
                    }
                    taps.push(json!({
                        "name": format!("Tap {}", t.designation),
                        "kind": tap_kind,
                        "tool": tool,
                        "inputs": inputs.clone(),
                        "depths": {"bottom": round(bottom)},
                    }));
                    tap_rows.push((first.group, answer));
                }
            }
            let mut planned = json!({
                "name": name,
                "kind": kind,
                "tool": number.unwrap_or(0),
                "inputs": inputs,
            });
            if !first.bore {
                planned["depths"] = json!({"bottom": round(h.bottom)});
            }
            drills.push(planned);
            drill_rows.push(first);
        }
        // Several groups of one name: told apart by their depth.
        let names: Vec<String> = drills
            .iter()
            .map(|d| d["name"].as_str().unwrap_or("").to_owned())
            .collect();
        for (i, d) in drills.iter_mut().enumerate() {
            if names.iter().filter(|n| **n == names[i]).count() > 1 {
                let r = drill_rows[i];
                d["name"] = json!(format!(
                    "{} x {}",
                    names[i],
                    round(holes[r.members[0]].depth())
                ));
            }
        }
        let mut operations: Vec<Value> = Vec::new();
        let mut spot = Value::Null;
        // (A bored hole needs no spot, and no Spot's range takes it.)
        let spotted: Vec<&Row> = ticked.iter().filter(|r| !r.bore).collect();
        left.extend(ticked.iter().filter(|r| r.bore).flat_map(|r| &r.members));
        if ask.spot.unwrap_or(true) && !spotted.is_empty() {
            let smallest = spotted
                .iter()
                .map(|r| r.drill)
                .fold(f64::INFINITY, f64::min);
            let diameter = ask.spot_diameter.filter(|d| *d > 0.0).unwrap_or(smallest);
            // One Spot for the groups at each top.
            let mut tops: Vec<f64> = Vec::new();
            for r in &spotted {
                let top = holes[r.members[0]].top;
                if !tops.iter().any(|t| (t - top).abs() < SAME) {
                    tops.push(top);
                }
            }
            tops.sort_by(|a, b| b.total_cmp(a));
            // Generate measures a Spot's flutes from the stock top
            // (mitcad#5406): the lowest top's Spot needs the most.
            let lowest = tops.iter().copied().fold(f64::INFINITY, f64::min);
            let above = (stock_top - lowest).max(0.0);
            spot = spot_pick(&places, &search, diameter, above);
            let from = spot["pick"]["from"].as_str().unwrap_or("").to_owned();
            let at_hand = ask.spot_tool.or_else(|| {
                (from == "setup" || from == "machine")
                    .then(|| spot["pick"]["number"].as_u64().map(|n| n as u32))
                    .flatten()
            });
            let number =
                at_hand.unwrap_or_else(|| plan_tool(&spot, Some(diameter), &mut next, &mut adds));
            // Its depth: the tool's cone; without a tool a 90° point's.
            let depth = machine_tool(number)
                .and_then(|t| spot_depth(t, diameter))
                .or_else(|| spot["depth"].as_f64())
                .unwrap_or(diameter / 2.0);
            spot["number"] = json!(number);
            spot["depth"] = json!((depth * 1000.0).round() / 1000.0);
            // The flutes of the Spot's tool: the machine's, or the one the
            // plan puts in.
            let flutes = machine_tool(number).map(|t| t.flute_length).or_else(|| {
                adds.iter()
                    .find(|a| a["tool"]["number"].as_u64() == Some(u64::from(number)))
                    .and_then(|a| a["tool"]["flute_length"].as_f64())
            });
            // A Spot its tool's flutes do not reach from the stock top
            // would fail Generate: left out, and said why (a tool chosen
            // too short; the plan's own pick is long enough).
            let mut too_deep: Vec<f64> = Vec::new();
            for (k, top) in tops.iter().enumerate() {
                let needed = stock_top - top + depth;
                if flutes.is_some_and(|f| needed > f + 1e-6) {
                    too_deep.push(needed);
                    continue;
                }
                let at: Vec<&Row> = spotted
                    .iter()
                    .copied()
                    .filter(|r| (holes[r.members[0]].top - top).abs() < SAME)
                    .collect();
                let low = at
                    .iter()
                    .map(|r| holes[r.members[0]].diameter)
                    .fold(f64::INFINITY, f64::min);
                let high = at
                    .iter()
                    .map(|r| holes[r.members[0]].diameter)
                    .fold(0.0, f64::max);
                // A Diameter Range would take a hole left out: the holes
                // themselves instead.
                let takes_left = left.iter().any(|&i| {
                    let c = &holes[i];
                    (c.top - top).abs() < SAME
                        && c.diameter >= low - SAME
                        && c.diameter <= high + SAME
                });
                let mut kind = json!({"type": "drill", "cycle": "spot"});
                let inputs: Vec<Value> = if takes_left {
                    at.iter()
                        .flat_map(|r| r.members.iter().map(|&i| point_of(&holes[i])))
                        .collect::<Result<_, _>>()?
                } else {
                    kind["holes"] = json!({
                        "mode": "diameter_range",
                        "min": round(low),
                        "max": round(high),
                        "same_top": true,
                    });
                    vec![point_of(&holes[at[0].members[0]])?]
                };
                let name = if tops.len() > 1 {
                    format!("Spot {}", k + 1)
                } else {
                    "Spot".to_owned()
                };
                operations.push(json!({
                    "name": name,
                    "kind": kind,
                    "tool": number,
                    "inputs": inputs,
                    "depths": {"bottom": round(top - depth)},
                }));
            }
            if let (Some(most), Some(f)) = (too_deep.iter().copied().reduce(f64::max), flutes) {
                let words = if too_deep.len() == tops.len() {
                    format!(
                        "The Spot is left out: T{number} has {} mm of flute, the spot needs {} mm from the stock top. Choose a spot tool with longer flutes.",
                        round(f),
                        round(most)
                    )
                } else {
                    format!(
                        "Spots left out: {} of {}. T{number} has {} mm of flute, the deepest spot needs {} mm from the stock top. Choose a spot tool with longer flutes.",
                        too_deep.len(),
                        tops.len(),
                        round(f),
                        round(most)
                    )
                };
                spot["left_out"] = json!(too_deep.len());
                spot["flute_needed"] = json!(round(most));
                spot["message"] = json!(words);
            }
        }
        // Drills of one tool together, in the order their tools first
        // come (Sort by Tool needs toolpaths: a made tool has none yet).
        let mut order: Vec<u64> = Vec::new();
        for d in &drills {
            let t = d["tool"].as_u64().unwrap_or(0);
            if !order.contains(&t) {
                order.push(t);
            }
        }
        drills.sort_by_key(|d| {
            let t = d["tool"].as_u64().unwrap_or(0);
            order.iter().position(|o| *o == t).unwrap_or(0)
        });
        operations.extend(drills);
        // The taps after every drill, one tool's together; several of one
        // name told apart by their depth.
        let tap_names: Vec<String> = taps
            .iter()
            .map(|d| d["name"].as_str().unwrap_or("").to_owned())
            .collect();
        for (i, d) in taps.iter_mut().enumerate() {
            if tap_names.iter().filter(|n| **n == tap_names[i]).count() > 1 {
                let bottom = d["depths"]["bottom"].as_f64().unwrap_or(0.0);
                d["name"] = json!(format!("{} to Z{}", tap_names[i], round(bottom)));
            }
        }
        let mut tap_order: Vec<u64> = Vec::new();
        for d in &taps {
            let t = d["tool"].as_u64().unwrap_or(0);
            if !tap_order.contains(&t) {
                tap_order.push(t);
            }
        }
        taps.sort_by_key(|d| {
            let t = d["tool"].as_u64().unwrap_or(0);
            tap_order.iter().position(|o| *o == t).unwrap_or(0)
        });
        operations.extend(taps);
        // Each tapped row says how it is tapped.
        for (group, answer) in &tap_rows {
            if let Some(row) = rows.iter_mut().find(|r| r["group"] == json!(group)) {
                row["tap"] = answer.clone();
            }
        }
        let groups = ticked.iter().map(|r| r.group).collect::<Vec<_>>();
        // The setup's Stock Material as the calculator takes it, and the
        // user's made default beside it, with its name (mitcad#7215).
        let stock = self.cam_stock_picked(setup);
        let usual = ask.material.clone().and_then(|given| {
            let given = self.given_stock(given).ok()?;
            let name = self.stock_name(&given)?;
            Some((given, name))
        });
        let missing = adds.iter().filter(|a| a["from"] == json!("made")).count();
        let message = if ticked.is_empty() {
            "No holes to drill in this setup's range.".to_owned()
        } else {
            let mut words = format!(
                "{} operation{} for {} group{} of holes.",
                operations.len(),
                if operations.len() == 1 { "" } else { "s" },
                groups.len(),
                if groups.len() == 1 { "" } else { "s" }
            );
            if !adds.is_empty() {
                words.push_str(&format!(
                    " {} tool{} put in the machine",
                    adds.len(),
                    if adds.len() == 1 { "" } else { "s" }
                ));
                if missing > 0 {
                    words.push_str(&format!(
                        ", {missing} of them made to the holes: check {} before posting",
                        if missing == 1 { "it" } else { "them" }
                    ));
                }
                words.push('.');
                if missing > 0 && stock.is_none() {
                    words.push_str(&match &usual {
                        Some((_, name)) => format!(
                            " The setup has no Stock Material: the made tools' speeds are for {name}, your default."
                        ),
                        None => " The setup has no Stock Material: the made tools get no speeds. Set it in Edit Setup, or right-click Stock Material › Make Default for your usual one.".to_owned(),
                    });
                }
            }
            words
        };
        // A new tool's speeds, when it has none, from the calculator for the setup's
        // material (flood), as Calculate… gives them: it is new, nothing of
        // the user's is changed. Without a material it has none (Post
        // Process asks).
        let material = stock.or(usual.map(|(given, _)| given));
        let mut message = message;
        if let (Some(material), Some(id)) = (material, setup.machine.as_deref()) {
            // A library's or crib's tool without speeds too (a
            // library chamfer mill as the Spot's tool had
            // none): only what is empty is filled. One the calculator
            // refuses (a tap too slow for the spindle) is said.
            for add in adds
                .iter_mut()
                .filter(|a| a["tool"].get("cutting").is_none_or(Value::is_null))
            {
                let asked = json!({"material": material, "tool": add["tool"], "machine": id});
                let row =
                    serde_json::from_value::<crate::cam::cutting_query::CuttingCalculate>(asked)
                        .map_err(|e| e.to_string())
                        .and_then(|q| {
                            self.cam_cutting_calculate_json(&q)
                                .map_err(|e| e.to_string())
                        });
                match row.as_ref().map(|r| &r["row"]) {
                    Ok(row) if row["spindle_rpm"].is_number() => {
                        add["tool"]["cutting"] = json!({
                            "spindle_rpm": row["spindle_rpm"],
                            "feed": row["feed"],
                            "plunge_feed": row["plunge_feed"],
                        });
                    }
                    Err(e) if add["tool"]["shape"]["kind"] == json!("tap") => {
                        message.push_str(&format!(
                            " T{} gets no speeds: {}",
                            add["tool"]["number"],
                            e.trim_start_matches("invalid command: ")
                                .trim_start_matches("invalid query: ")
                        ));
                    }
                    _ => {}
                }
            }
        }
        // The new tools' rows are first in the batch: the operations use
        // them.
        let mut tools: Vec<Value> = Vec::new();
        if let Some(id) = setup.machine.as_deref() {
            for add in &adds {
                tools.push(json!({"machine": id, "tool": add["tool"], "from": add["from"], "words": add["words"]}));
            }
        }
        Ok(json!({
            "rows": rows,
            "spot": spot,
            "tools": tools,
            "operations": operations,
            "message": message,
        }))
    }
}

/// A tool for Make Hole Operations (HR2) that is not at hand, from HR1's
/// answer (or the spot tool's, `spot` its Spot Diameter): the crib's or a
/// library's pick as it is, else one made to the holes, its name saying
/// to check it (no speeds: Post Process asks for them). Put in `adds`
/// under the next free number, once for one tool.
fn plan_tool(answer: &Value, spot: Option<f64>, next: &mut u32, adds: &mut Vec<Value>) -> u32 {
    // A drill being added already that suits these holes too: its
    // diameter, flutes long enough.
    if spot.is_none() {
        let want = answer
            .get("pick")
            .and_then(|p| p["diameter"].as_f64())
            .or_else(|| answer["make"]["diameter"].as_f64())
            .or_else(|| answer["short"]["diameter"].as_f64());
        let need = answer
            .get("pick")
            .and_then(|p| p["flute_needed"].as_f64())
            .or_else(|| answer["make"]["flute_length"].as_f64())
            .unwrap_or(f64::INFINITY);
        if let Some(want) = want
            && let Some(old) = adds.iter().find(|a| {
                a["tool"]["shape"]["kind"] == json!("drill")
                    && a["tool"]["diameter"]
                        .as_f64()
                        .is_some_and(|d| (d - want).abs() < 1e-3)
                    && a["tool"]["flute_length"].as_f64().unwrap_or(0.0) + 1e-6 >= need
            })
        {
            return old["tool"]["number"].as_u64().unwrap_or(0) as u32;
        }
    }
    let (from, mut tool, words) = if let Some(pick) = answer.get("pick") {
        (
            pick["from"].as_str().unwrap_or("").to_owned(),
            pick["tool"].clone(),
            format!(
                "{} {}",
                pick["place"].as_str().unwrap_or(""),
                pick["name"].as_str().unwrap_or("")
            ),
        )
    } else if let Some(d) = spot {
        // A 90° spot drill a little wider than the spot, its flutes
        // reaching from the stock top (`make`, mitcad#5406).
        let body = (d + 2.0).max(6.0).ceil();
        let flutes = (body / 2.0 + 2.0)
            .ceil()
            .max(answer["make"]["flute_length"].as_f64().unwrap_or(0.0));
        (
            "made".to_owned(),
            json!({"name": format!("{body} mm spot drill (made, check)"),
                   "shape": {"kind": "spot_drill", "point_angle": 90.0},
                   "diameter": body, "flute_length": flutes, "length": (flutes + 40.0).max(50.0)}),
            format!("a {body} mm spot drill made"),
        )
    } else {
        let make = &answer["make"];
        let d = make["diameter"].as_f64().unwrap_or(0.0);
        let flutes = make["flute_length"].as_f64().unwrap_or(0.0);
        (
            "made".to_owned(),
            json!({"name": format!("{} mm drill (made, check)", round(d)),
                   "shape": {"kind": "drill", "point_angle": 118.0},
                   "diameter": d, "flute_length": flutes, "length": (flutes + 20.0).ceil()}),
            format!("a {} mm drill made", round(d)),
        )
    };
    // The same tool for several groups: added once.
    if let Some(old) = adds.iter().find(|a| {
        a["from"] == json!(from)
            && a["tool"]["name"] == tool["name"]
            && a["tool"]["diameter"] == tool["diameter"]
            && a["tool"]["flute_length"] == tool["flute_length"]
    }) {
        return old["tool"]["number"].as_u64().unwrap_or(0) as u32;
    }
    let number = *next;
    *next += 1;
    tool["number"] = json!(number);
    if let Some(t) = tool.as_object_mut() {
        t.remove("id");
    }
    adds.push(json!({"tool": tool, "from": from, "words": words}));
    number
}

/// A tap for Make Hole Operations (H7a) that is not at hand: the crib's
/// or a library's pick as it is, else one made to the thread (its tap
/// drill the drill the plan uses, its name saying to check it). Put in
/// `adds` under the next free number, once for one tool.
fn plan_tap(
    answer: &Value,
    drill: f64,
    thread: &FoundThread,
    next: &mut u32,
    adds: &mut Vec<Value>,
) -> u32 {
    let (from, mut tool, words) = if let Some(pick) = answer.get("pick") {
        (
            pick["from"].as_str().unwrap_or("").to_owned(),
            pick["tool"].clone(),
            format!(
                "{} {}",
                pick["place"].as_str().unwrap_or(""),
                pick["name"].as_str().unwrap_or("")
            ),
        )
    } else {
        let make = &answer["make"];
        let flutes = make["flute_length"].as_f64().unwrap_or(0.0);
        let size = format!(
            "M{}x{}{}",
            round(thread.major),
            round(thread.pitch),
            if thread.right_handed { "" } else { " LH" }
        );
        let mut shape = json!({"kind": "tap", "pitch": thread.pitch, "tap_drill": round(drill)});
        if !thread.right_handed {
            shape["left_hand"] = json!(true);
        }
        (
            "made".to_owned(),
            json!({"name": format!("{size} tap (made, check)"),
                   "shape": shape,
                   "diameter": thread.major, "flute_length": flutes,
                   "length": (flutes + 40.0).ceil()}),
            format!("an {size} tap made"),
        )
    };
    if let Some(old) = adds.iter().find(|a| {
        a["from"] == json!(from)
            && a["tool"]["name"] == tool["name"]
            && a["tool"]["diameter"] == tool["diameter"]
            && a["tool"]["flute_length"] == tool["flute_length"]
    }) {
        return old["tool"]["number"].as_u64().unwrap_or(0) as u32;
    }
    let number = *next;
    *next += 1;
    tool["number"] = json!(number);
    if let Some(t) = tool.as_object_mut() {
        t.remove("id");
    }
    adds.push(json!({"tool": tool, "from": from, "words": words}));
    number
}

/// Drills a shop has up to this diameter (the default drill library's
/// largest): a hole is "for a pocket" only past it and
/// past the largest drill searched.
const DRILLS_UP_TO: f64 = 20.0;

/// Holes past the largest drill by more than this are for a pocket
/// (Make Hole Operations' "use a Pocket or a Helical Bore").
const LARGER_THAN_DRILLS: f64 = crate::cam::hole_tools::LARGER;

/// A found hole as the drill rule needs it (HR1), its depth from `top`,
/// the Top Generate measures the drilling's flutes from (the stock top
/// when the drilling sets none, mitcad#5406); never less than the hole's
/// own depth.
fn drilled_hole(h: &FoundHole, top: f64) -> crate::cam::hole_tools::DrilledHole {
    crate::cam::hole_tools::DrilledHole {
        diameter: h.diameter,
        depth: (top - h.bottom).max(h.depth()),
        point_below: matches!(
            h.end,
            Some(HoleBottom::DrillPoint) | Some(HoleBottom::Through)
        ),
        through: matches!(h.end, Some(HoleBottom::Through)),
        tap_drill: h.thread.as_ref().map(FoundThread::tap_drill),
        thread: h.thread.as_ref().map(|t| t.designation.clone()),
    }
}

/// The holes of each group of alike holes, in the order found.
fn group_members(holes: &[FoundHole]) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (i, h) in holes.iter().enumerate() {
        match groups.iter_mut().find(|g| alike(&holes[g[0]], h)) {
            Some(members) => members.push(i),
            None => groups.push(vec![i]),
        }
    }
    groups
}

/// A Hole Selection refused: the words, and the Bottom that fixes it when
/// one is known (idea A1).
pub(crate) type SelectionRefusal = (String, Option<f64>);

/// How far apart two coaxial walls may be and still be one hole: the
/// height of a cone on their axis that meets the upper wall's bottom and
/// the lower wall's top (a counter-drill's or a countersink's taper).
fn gap_cone(cones: &[Cone], upper: &Wall, lower: &Wall) -> f64 {
    cones
        .iter()
        .filter(|c| {
            let tol = (upper.radius * 0.01).max(SAME);
            same_axis(c.center, upper.center)
                && (c.radius_at(upper.bottom) - upper.radius).abs() < tol
                && (c.radius_at(lower.top) - lower.radius).abs() < tol
        })
        .map(|_| (upper.bottom - lower.top).abs() + SAME)
        .fold(0.0, f64::max)
}

/// Whether two holes are alike: the same kind, steps (diameters, tops and
/// bottoms), end, and whole or partial.
pub fn alike(a: &FoundHole, b: &FoundHole) -> bool {
    let near = |x: f64, y: f64| (x - y).abs() < SAME;
    let depth = |h: &FoundHole| h.thread.as_ref().and_then(|t| t.depth);
    let as_deep = match (depth(a), depth(b)) {
        (Some(x), Some(y)) => near(x, y),
        (x, y) => x.is_none() && y.is_none(),
    };
    a.hole == b.hole
        && a.end == b.end
        && a.partial == b.partial
        && a.countersink == b.countersink
        && a.open == b.open
        && a.thread.as_ref().map(|t| &t.designation) == b.thread.as_ref().map(|t| &t.designation)
        && as_deep
        && a.thread_problem == b.thread_problem
        && a.steps.len() == b.steps.len()
        && a.steps.iter().zip(&b.steps).all(|(s, t)| {
            near(s.diameter, t.diameter) && near(s.top, t.top) && near(s.bottom, t.bottom)
        })
}

/// Alike holes ([`alike`]), each group with its holes' ids (the order of
/// `holes`).
fn groups(holes: &[FoundHole]) -> Vec<Value> {
    group_members(holes)
        .into_iter()
        .map(|members| {
            let h = &holes[members[0]];
            json!({
                "kind": if h.hole { "hole" } else { "boss" },
                "diameter": round(h.diameter),
                "depth": round(h.depth()),
                "top": round(h.top),
                "end": h.end.map(HoleBottom::word),
                "thread": h.thread.as_ref().map(|t| t.designation.clone()),
                "steps": h.steps.len(),
                "partial": h.partial,
                "count": members.len(),
                "holes": members,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 5 mm bore 8 deep in a block 60 x 60 from Z 2 to 10, tapped M6
    /// (major 6, its roots taken as a groove half of each pitch), at
    /// `at`; `plug`: filled again.
    fn block(at: [f64; 2], plug: bool) -> impl Fn(&[[f64; 3]]) -> Option<Vec<bool>> {
        move |points| {
            Some(
                points
                    .iter()
                    .map(|p| {
                        let block = (0.0..60.0).contains(&p[0])
                            && (0.0..60.0).contains(&p[1])
                            && p[2] > 0.0
                            && p[2] < 10.0;
                        let r = (p[0] - at[0]).hypot(p[1] - at[1]);
                        let wall = if p[2].fract() < 0.5 { 3.0 } else { 2.5 };
                        block && (plug || r > wall || p[2] < 2.0)
                    })
                    .collect(),
            )
        }
    }

    fn bore(at: [f64; 2]) -> Cylinder {
        Cylinder {
            axis: crate::kernel::Axis {
                origin: [at[0], at[1], 2.0],
                direction: [0.0, 0.0, 1.0],
            },
            radius: 2.5,
            length: 8.0,
            internal: true,
        }
    }

    /// A point takes the kernel some ten milliseconds beside a modelled
    /// thread: each is asked once, those on the axis too (mitcad#7234).
    #[test]
    fn each_point_around_a_bore_is_asked_once() {
        let asked = std::cell::RefCell::new(Vec::new());
        let body = block([20.0, 20.0], false);
        let c = bore([20.0, 20.0]);
        assert!(bore_open(&c, c.radius, 3.0 + AROUND, |points| {
            let points_bits = points.iter().map(|p| p.map(f64::to_bits));
            asked.borrow_mut().extend(points_bits);
            body(points)
        }));
        let mut asked = asked.into_inner();
        assert_eq!(asked.len(), 7 + (7 + 3) * TURN);
        asked.sort_unstable();
        asked.dedup();
        assert_eq!(asked.len(), 7 + (7 + 3) * TURN);
    }

    #[test]
    fn a_modelled_threads_bore_is_taken_only_while_it_is_there() {
        let around = 3.0 + AROUND;
        let c = bore([20.0, 20.0]);
        let wall = c.radius;
        assert!(bore_open(&c, wall, around, block([20.0, 20.0], false)));
        // Near an edge, most of the turn in material: still a hole.
        assert!(bore_open(
            &bore([3.1, 20.0]),
            wall,
            around,
            block([3.1, 20.0], false)
        ));
        // Filled, or the body moved (far, or by a little).
        assert!(!bore_open(&c, wall, around, block([20.0, 20.0], true)));
        assert!(!bore_open(&c, wall, around, block([40.0, 20.0], false)));
        for off in [0.1, 0.5, 1.0] {
            assert!(
                !bore_open(&c, wall, around, block([20.0 + off, 20.0], false)),
                "moved by {off}"
            );
        }
        // Nothing around it: a wider hole or a pocket there now.
        assert!(!bore_open(&c, wall, around, |p| Some(vec![false; p.len()])));
        // A kernel that cannot tell.
        assert!(!bore_open(&c, wall, around, |_| None));
    }

    /// A straight thread's crests inside a wall drilled wider than its
    /// minor diameter (mitcad#7239): the bore is there, a plug is not.
    #[test]
    fn a_bore_stands_with_the_threads_crests_inside_its_wall() {
        let around = 3.0 + AROUND;
        let c = bore([20.0, 20.0]);
        let crest = 2.4;
        let threaded = |points: &[[f64; 3]]| {
            let drilled = block([20.0, 20.0], false)(points)?;
            Some(
                points
                    .iter()
                    .zip(drilled)
                    .map(|(p, inside)| {
                        let r = (p[0] - 20.0).hypot(p[1] - 20.0);
                        // From Z 5 up the crests between the roots.
                        inside || (p[2] > 5.0 && p[2] < 10.0 && p[2].fract() >= 0.5 && r > crest)
                    })
                    .collect(),
            )
        };
        assert!(!bore_open(&c, c.radius, around, threaded));
        assert!(bore_open(&c, crest, around, threaded));
        assert!(!bore_open(&c, crest, around, block([20.0, 20.0], true)));
    }

    /// What a segment crosses of the body `inside` tells, by many points
    /// along it.
    fn crossed(
        inside: &impl Fn(&[[f64; 3]]) -> Option<Vec<bool>>,
        (from, to): ([f64; 3], [f64; 3]),
    ) -> Vec<(f64, bool)> {
        const STEPS: u32 = 4000;
        let share = |k: u32| f64::from(k) / f64::from(STEPS);
        let points: Vec<[f64; 3]> = (0..=STEPS)
            .map(|k| std::array::from_fn(|i| from[i] + (to[i] - from[i]) * share(k)))
            .collect();
        let states = inside(&points).unwrap();
        (1..=STEPS)
            .filter(|&k| states[k as usize] != states[k as usize - 1])
            .map(|k| (share(k), states[k as usize]))
            .collect()
    }

    /// The points around a bore are told by what the way to them crosses,
    /// with one point asked of the slow test (mitcad#7246): where the bore
    /// is, beside it, filled, and near the block's edge. Crossings that
    /// cannot be right, or none told, are left to that test.
    #[test]
    fn the_points_around_a_bore_are_told_by_the_way_to_them() {
        use std::cell::Cell;
        let shares = [0.03, 0.35, 0.65, 0.97];
        for (at, plug, c) in [
            ([20.0, 20.0], false, bore([20.0, 20.0])),
            ([20.0, 20.0], false, bore([20.5, 20.0])),
            ([40.0, 20.0], false, bore([20.0, 20.0])),
            ([20.0, 20.0], true, bore([20.0, 20.0])),
            ([2.0, 20.0], false, bore([2.0, 20.0])),
        ] {
            let body = block(at, plug);
            let mut points = ring(&c, 0.0, &shares);
            points.extend(ring(&c, c.radius - UNDER, &shares));
            points.extend(ring(&c, 3.0 + AROUND, &shares));
            let wanted = body(&points);
            let asked = Cell::new(0);
            let inside = |points: &[[f64; 3]]| {
                asked.set(asked.get() + points.len());
                body(points)
            };
            let ways = |segments: &[([f64; 3], [f64; 3])]| {
                Some(segments.iter().map(|s| crossed(&body, *s)).collect())
            };
            assert_eq!(states_about(&c, &points, inside, ways), wanted, "{at:?}");
            assert_eq!(asked.get(), 1, "{at:?}");
            // A crossing into the material the way is in already.
            let twice = |segments: &[([f64; 3], [f64; 3])]| {
                Some(vec![vec![(0.1, true), (0.2, true)]; segments.len()])
            };
            assert_eq!(states_about(&c, &points, inside, twice), wanted, "{at:?}");
            assert_eq!(states_about(&c, &points, inside, |_| None), wanted);
            assert_eq!(states_about(&c, &points, |_| None, ways), None);
        }
    }

    /// The drill point of the 5 mm bore under a crest of 5.2 mm: the hole
    /// is blind. Without a modelled thread the sizes must agree.
    #[test]
    fn a_threads_crest_wider_than_its_bore_still_ends_in_the_drill_point() {
        let cone = Cone {
            center: [20.0, 20.0],
            r0: 2.5,
            z0: 2.0,
            slope: 1.66,
            thread: false,
        };
        let mut wall = Wall {
            names: Vec::new(),
            aliases: Vec::new(),
            center: [20.0, 20.0],
            radius: 2.6,
            bottom: 2.0,
            top: 10.0,
            internal: true,
            area: 0.0,
            low_end: [20.0, 20.0, 2.0],
            high_end: [20.0, 20.0, 10.0],
            up: [0.0, 0.0, 1.0],
            modelled_thread: false,
            around: Some(3.0 + AROUND),
            coned: Coned::No,
            thread: None,
            bore: false,
            axis_up: true,
            threaded: None,
        };
        assert!(cone.ends(&wall));
        // (A taper pipe thread's own cone is no drill point.)
        assert!(
            !Cone {
                thread: true,
                ..cone
            }
            .ends(&wall)
        );
        wall.around = None;
        assert!(!cone.ends(&wall));
        // A wall that is all a taper pipe thread's cone, as wide as that is
        // at its narrowest (mitcad#7229).
        wall.coned = Coned::Whole;
        assert!(cone.ends(&wall));
        wall.coned = Coned::Partly;
        assert!(!cone.ends(&wall));
        wall.radius = 2.5;
        assert!(cone.ends(&wall));
    }

    /// The drill of a hole tapped with each size of the thread table
    /// (mitcad#7220) is the table's: a straight thread's major diameter
    /// less its pitch, a taper one's minor diameter its gauge length into
    /// the hole. A cutting tap of a straight size without a Tap Drill of
    /// its own wants the same.
    #[test]
    fn every_size_of_the_thread_table_has_its_own_tap_drill() {
        use mitcad_model::features::ThreadStandard;
        use mitcad_model::features::thread_table::{lookup, sizes};
        let (mut straight, mut tapered) = (0, 0);
        for standard in ThreadStandard::ALL {
            for designation in sizes(standard).into_iter().flat_map(|s| s.designations) {
                let data = lookup(standard, &designation).unwrap();
                let wanted = match data.taper {
                    Some(taper) => {
                        tapered += 1;
                        let (_, minor, _) = data.taper_start(true).unwrap();
                        minor - taper.length / 16.0
                    }
                    None => {
                        straight += 1;
                        data.major - data.pitch
                    }
                };
                if data.taper.is_none() && data.pitch < data.major / 2.0 {
                    let tap: CamTool = serde_json::from_value(json!({
                        "number": 1, "shape": {"kind": "tap", "pitch": data.pitch},
                        "diameter": data.major, "flute_length": 20, "length": 50}))
                    .unwrap();
                    let drill = tap.tap_drill_diameter().unwrap();
                    assert!((drill - wanted).abs() < 1e-9, "{designation}: {drill}");
                }
                let hole = FoundHole {
                    body: BodyUid::new(FeatureUid(1), 0),
                    occurrence: OccurrencePath::default(),
                    faces: Vec::new(),
                    aliases: Vec::new(),
                    drill_face: String::new(),
                    hole: true,
                    center: [0.0, 0.0],
                    diameter: data.minor,
                    top: 0.0,
                    bottom: -10.0,
                    steps: Vec::new(),
                    step_threads: Vec::new(),
                    end: Some(HoleBottom::Through),
                    partial: false,
                    countersink: false,
                    open: Some(true),
                    feature: None,
                    thread: Some(FoundThread {
                        designation: designation.clone(),
                        major: data.major,
                        minor: data.minor,
                        pitch: data.pitch,
                        right_handed: true,
                        modelled: false,
                        depth: None,
                        from: None,
                        tapers: data.taper.is_some(),
                        data,
                    }),
                    thread_problem: None,
                    modelled_thread: false,
                    axis_point: [0.0, 0.0, 0.0],
                    threaded_bore: false,
                    before: FoundBefore::default(),
                };
                let drill = drilled_hole(&hole, 0.0).tap_drill.unwrap();
                assert!((drill - wanted).abs() < 1e-9, "{designation}: {drill}");
            }
        }
        assert!(
            straight > 100 && tapered > 30,
            "{straight} straight, {tapered} tapered"
        );
    }
}
