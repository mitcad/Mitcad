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
//! and kind make a group.

#[allow(unused_imports)]
use crate::ops::*;

use std::str::FromStr;

use serde_json::{Value, json};

use super::super::{Document, ModelError, invalid};
use super::SetupFrame;
use crate::cam::outline::WorkFrame;
use std::borrow::Cow;

use crate::cam::{
    CamInput, CamOperation, CamOperationInput, CamSetup, HoleSelectMode, OperationKind, SetupRef,
    ValueKind,
};
use crate::datum::SurfaceGeometry;
use crate::features::geom_ref::GeomRef;
use crate::features::{FeatureDef, OccurrencePath, ThreadData};
use crate::ids::BodyUid;
use crate::ids::FeatureUid;
use crate::kernel::Cylinder;
use crate::kernel::Kernel;
use crate::topo::FaceName;
use crate::topo::RoleKey;
use crate::transform::Transform;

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
    /// A hole's end (a boss: none).
    pub end: Option<HoleBottom>,
    /// Its wall is not a whole turn.
    pub partial: bool,
    /// A cone at a hole's top.
    pub countersink: bool,
    /// No material over its top: a tool comes to it from the setup's side
    /// (None: not known, the kernel cannot test points).
    pub open: Option<bool>,
    /// The Hole feature that made it and the hole's index there (H1c).
    pub feature: Option<(FeatureUid, usize)>,
    /// Its Hole feature's thread (H1c).
    pub thread: Option<FoundThread>,
    /// Its drilled wall is a modelled thread's bore, no face of the body:
    /// a drill input is a point on its axis (`axis_point`, in the model).
    pub modelled_thread: bool,
    pub axis_point: [f64; 3],
}

/// A hole's thread as its Hole feature gives it (H1c).
#[derive(Debug, Clone, PartialEq)]
pub struct FoundThread {
    /// `M6x1`, then the class (` - 6H`) and ` LH` when so.
    pub designation: String,
    pub major: f64,
    pub minor: f64,
    pub pitch: f64,
    pub right_handed: bool,
    pub modelled: bool,
    /// How far down from the hole's start it goes; None: the whole wall.
    pub depth: Option<f64>,
    /// A taper pipe thread.
    pub tapers: bool,
    /// Its size, as the thread table or its own size has it.
    pub data: ThreadData,
}

impl FoundThread {
    fn json(&self) -> Value {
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
            "steps": self.steps.iter().map(|s| json!({
                "diameter": round(s.diameter), "top": round(s.top), "bottom": round(s.bottom)
            })).collect::<Vec<_>>(),
        });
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

/// The holes found in a setup's bodies last (`cam_holes`, H1a), with what
/// they were found from (the revision, the setup without its operations, the
/// frame): an operation panel asks often, and finding them takes a while
/// (user 2026-12-14). A side cache of the document: never saved or undone.
#[derive(Default)]
struct CamHolesFound(std::sync::Mutex<Option<(String, Vec<FoundHole>)>>);

/// The Hole feature a face was made by and the hole's index there
/// (`F5:hole2.wall`, `F5:hole2.cbore_wall`), also inside the name of a
/// face made from it (a pattern's copy, a thread's piece).
fn hole_of(face: &FaceName) -> Option<(FeatureUid, usize)> {
    let index = face
        .role
        .strip_prefix("hole")
        .and_then(|rest| rest.split_once('.'))
        .and_then(|(digits, _)| digits.parse::<usize>().ok());
    match (index, &face.key) {
        (Some(index), _) => Some((face.feature, index)),
        (None, Some(RoleKey::Face(inner))) => hole_of(inner),
        _ => None,
    }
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
    /// A tapped hole's bore whose face its modelled thread took (H1c).
    modelled_thread: bool,
    /// The radius around its Hole feature's modelled thread (H1c): the
    /// thread leaves pieces of the wall, so its area is no whole turn's.
    around: Option<f64>,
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
}

/// A cone on an axis along the work Z: its radius at a work Z.
#[derive(Debug, Clone, Copy)]
struct Cone {
    center: [f64; 2],
    /// Radius `r0` at work Z `z0`, changing by `slope` per mm up.
    z0: f64,
    r0: f64,
    slope: f64,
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
    /// for a through one.
    fn ends(&self, wall: &Wall) -> bool {
        self.meets(wall.center, wall.radius, wall.bottom)
            || wall.around.is_some_and(|around| {
                same_axis(self.center, wall.center)
                    && self.slope > 1e-9
                    && (wall.radius / 2.0..around).contains(&self.radius_at(wall.bottom))
            })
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
    })
}

/// A body's walls and cones along the work Z; `threaded`: the walls of
/// tapped holes whose modelled threads took their faces (H1c), as the
/// Hole features measured them (their bores).
fn walls_of<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    placed: &Transform,
    frame: &WorkFrame,
    threaded: &[(FaceName, Cylinder)],
) -> Result<(Vec<Wall>, Vec<Cone>), String> {
    let faces = kernel
        .faces(shape)
        .map_err(|e| format!("The setup's bodies' faces cannot be listed: {e}"))?;
    let work_point = |p: [f64; 3]| frame.to_work(placed.apply_point(p));
    let work_direction = |v: [f64; 3]| unit(frame.direction(placed.apply_vector(v)));
    let mut walls = Vec::new();
    let mut cones = Vec::new();
    for face in &faces {
        let Some(name) = face.names.iter().find_map(|n| FaceName::from_str(n).ok()) else {
            continue;
        };
        match face.surface.as_str() {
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
                });
            }
            _ => {}
        }
    }
    for (name, c) in threaded {
        if walls
            .iter()
            .any(|w| w.aliases.iter().any(|a| a.matches(name)))
        {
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
/// overlapping along the axis.
fn join_pieces(mut walls: Vec<Wall>) -> Vec<Wall> {
    let mut joined: Vec<Wall> = Vec::new();
    walls.sort_by(|a, b| a.bottom.total_cmp(&b.bottom));
    'next: for w in walls {
        for j in joined.iter_mut() {
            if j.internal == w.internal
                && same_axis(j.center, w.center)
                && (j.radius - w.radius).abs() < SAME
                && w.bottom < j.top - SAME
                && w.top > j.bottom + SAME
            {
                j.names.extend(w.names);
                j.aliases.extend(w.aliases);
                j.area += w.area;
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

/// A hole's modelled thread's crests and roots, coaxial walls alongside
/// each other (their spans overlap), as one (H1c): the bore, the smallest.
/// Walls meeting end to end (a counterbore over its hole) and walls
/// without a modelled thread (a half hole beside a wider one) stay apart.
fn join_overlaps(walls: Vec<Wall>) -> Vec<Wall> {
    let mut kept: Vec<Wall> = Vec::new();
    for w in walls {
        let alongside = kept.iter().position(|k| {
            k.internal
                && w.internal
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
        let (mut main, other) = if w.radius < k.radius {
            (w, k.clone())
        } else {
            (k.clone(), w)
        };
        main.names.extend(other.names);
        main.aliases.extend(other.aliases);
        if other.top > main.top {
            main.top = other.top;
            main.high_end = other.high_end;
        }
        if other.bottom < main.bottom {
            main.bottom = other.bottom;
            main.low_end = other.low_end;
        }
        main.around = main.around.or(other.around);
        *k = main;
    }
    kept
}

/// Points around a bore (in its body's coordinates) at `radius`, sixteen a
/// turn, at each share of its length.
fn ring(c: &Cylinder, radius: f64, shares: &[f64]) -> Vec<[f64; 3]> {
    let Some(d) = unit(c.axis.direction) else {
        return Vec::new();
    };
    let Some(x) = unit(cross(d, [1.0, 0.0, 0.0]))
        .filter(|_| d[0].abs() < 0.9)
        .or_else(|| unit(cross(d, [0.0, 1.0, 0.0])))
    else {
        return Vec::new();
    };
    let y = cross(d, x);
    shares
        .iter()
        .flat_map(|share| {
            (0..16).map(move |k| {
                let (sin, cos) = (std::f64::consts::TAU * f64::from(k) / 16.0).sin_cos();
                std::array::from_fn(|i| {
                    c.axis.origin[i] + d[i] * c.length * share + (x[i] * cos + y[i] * sin) * radius
                })
            })
        })
        .collect()
}

/// Whether a bore its Hole feature measured before its modelled thread is
/// still in the body (H1c): a later feature may have filled it, moved the
/// body or cut a wider hole there. Nothing in it out to its wall, and
/// material around its thread for most of the turn. `inside` tells which
/// points are in the body; when it cannot, the bore is not taken (never
/// plunge into a place not known to be a hole).
fn bore_stands(
    c: &Cylinder,
    around: f64,
    inside: impl Fn(&[[f64; 3]]) -> Option<Vec<bool>>,
) -> bool {
    const SHARES: [f64; 7] = [0.03, 0.2, 0.35, 0.5, 0.65, 0.8, 0.97];
    let mut within = ring(c, 0.0, &SHARES);
    within.extend(ring(c, (c.radius - UNDER).max(0.0), &SHARES));
    let about = ring(c, around, &[0.25, 0.5, 0.75]);
    let (Some(within), Some(about)) = (inside(&within), inside(&about)) else {
        return false;
    };
    !within.is_empty()
        && within.iter().all(|i| !i)
        && 2 * about.iter().filter(|i| **i).count() > about.len()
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

    /// [`Self::cam_holes`] found afresh.
    fn cam_holes_found_now(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
    ) -> Result<Vec<FoundHole>, String>;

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

    /// The bores of a body's tapped holes whose modelled threads took
    /// their walls' faces, as each Hole feature measured them before the
    /// thread (H1c), in the body's coordinates: those still in its shape
    /// ([`bore_stands`]).
    fn cam_threaded_walls(&self, body: BodyUid, shape: &K::Shape) -> Vec<(FaceName, Cylinder)>;

    /// A Hole feature's thread (H1c): its size from the thread table or
    /// its custom major diameter and pitch.
    fn cam_hole_thread(&self, uid: FeatureUid) -> Option<FoundThread>;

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
            sf.frame
        );
        let last = self.side_cache::<CamHolesFound>();
        if let Ok(kept) = last.0.lock()
            && let Some((k, holes)) = kept.as_ref()
            && *k == key
        {
            return Ok(holes.clone());
        }
        let holes = self.cam_holes_found_now(setup, sf)?;
        if let Ok(mut kept) = last.0.lock() {
            *kept = Some((key, holes.clone()));
        }
        Ok(holes)
    }

    fn cam_holes_found_now(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
    ) -> Result<Vec<FoundHole>, String> {
        let kernel = self.kernel();
        let mut found = Vec::new();
        for (body, placed, occurrence) in self.cam_setup_bodies_at(setup)? {
            let Some(shape) = self.body_shape(body) else {
                continue;
            };
            let threaded = self.cam_threaded_walls(body, shape);
            let (walls, cones) = walls_of(kernel, shape, &placed, &sf.frame, &threaded)?;
            let mut walls = join_pieces(walls);
            for w in walls.iter_mut().filter(|w| w.internal) {
                w.around = w
                    .aliases
                    .iter()
                    .find_map(hole_of)
                    .and_then(|(uid, _)| self.cam_hole_thread(uid))
                    .filter(|t| t.modelled)
                    .map(|t| w.radius.max(t.major / 2.0) + AROUND);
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
                    let z = sf.frame.to_work(placed.apply_point(p))[2];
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
                        let points = ring(&w.cylinder(), around, &[0.5]);
                        return kernel
                            .points_inside(shape, &points)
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
                        .any(|c| c.meets(first_wall.center, first_wall.radius, top));
                // (A countersink's cone is over a hole's top wall.)
                let open = if countersink {
                    Some(true)
                } else {
                    self.cam_hole_open(shape, first_wall, true, span)
                };
                // The Hole feature that made it, by a face's name (a
                // copy's, a thread's piece's inner name too).
                let feature = chain
                    .iter()
                    .flat_map(|&k| &walls[k].aliases)
                    .find_map(hole_of);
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
                    end,
                    partial,
                    countersink,
                    open,
                    feature,
                    thread: feature.and_then(|(uid, _)| self.cam_hole_thread(uid)),
                    modelled_thread: walls[drill_wall].modelled_thread,
                    axis_point: placed.apply_point(walls[drill_wall].high_end),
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
        let picked: Vec<usize> = op
            .inputs
            .iter()
            .filter_map(|input| {
                let CamInput::Point {
                    at: GeomRef::Face { body, face },
                    occurrence,
                    ..
                } = input
                else {
                    return None;
                };
                holes.iter().position(|h| {
                    h.hole
                        && h.body == *body
                        && (occurrence.is_empty() || h.occurrence == *occurrence)
                        && h.aliases.iter().any(|n| n.matches(face))
                })
            })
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
        let thread = |h: &FoundHole| h.thread.as_ref().map(|t| t.designation.clone());
        if by_thread && !picked.is_empty() && picked.iter().all(|&p| thread(&holes[p]).is_none()) {
            return Err(plain(
                "Same Thread takes the thread of a picked tapped hole: no picked hole has one \
                 (a Hole feature's thread)."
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

    fn cam_threaded_walls(&self, body: BodyUid, shape: &K::Shape) -> Vec<(FaceName, Cylinder)> {
        self.features()
            .filter(|f| {
                !f.suppressed
                    && matches!(&f.def, FeatureDef::Hole(h)
                        if h.thread.as_ref().is_some_and(|t| t.modeled))
            })
            .filter_map(|f| {
                let major = self.cam_hole_thread(f.uid)?.major;
                Some((major, self.feature_result(f.uid)?.output.as_deref()?))
            })
            .flat_map(|(major, output)| output.threaded_walls.iter().map(move |w| (major, w)))
            .filter(|(major, w)| {
                let around = w.cylinder.radius.max(major / 2.0) + AROUND;
                w.body == body
                    && bore_stands(&w.cylinder, around, |points| {
                        self.kernel().points_inside(shape, points).ok()
                    })
            })
            .map(|(_, w)| (w.wall.clone(), w.cylinder))
            .collect()
    }

    fn cam_hole_thread(&self, uid: FeatureUid) -> Option<FoundThread> {
        let FeatureDef::Hole(def) = &self.feature(uid)?.def else {
            return None;
        };
        let t = def.thread.as_ref()?;
        let value = |id| self.parameters().value(id);
        let data = match &t.custom {
            // (Its basis's diameters; its numerical name, mitcad#4503.)
            Some(c) => ThreadData::custom_on(c.basis, value(c.major)?, value(c.pitch)?, "").ok()?,
            None => t.size().data().ok()?,
        };
        let mut designation = data.designation.clone();
        if let Some(class) = t.class.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
            designation.push_str(&format!(" - {class}"));
        }
        if !t.right_handed {
            designation.push_str(" LH");
        }
        let depth = t
            .length
            .and_then(value)
            .map(|l| t.offset.and_then(value).unwrap_or(0.0) + l);
        Some(FoundThread {
            designation,
            major: data.major,
            minor: data.minor,
            pitch: data.pitch,
            right_handed: t.right_handed,
            modelled: t.modeled,
            depth,
            tapers: t.tapers(),
            data,
        })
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
            let h = &found[i];
            // A modelled thread's bore has no face: a point on its axis
            // where the body is placed (H1c).
            if h.modelled_thread {
                op.inputs.push(CamInput::Point {
                    at: GeomRef::FixedPoint(h.axis_point),
                    occurrence: OccurrencePath::default(),
                    copies_of: Vec::new(),
                });
                continue;
            }
            let face = FaceName::from_str(&h.drill_face)
                .map_err(|_| format!("A found hole's face {} has no name.", h.drill_face))?;
            op.inputs.push(CamInput::Point {
                at: GeomRef::Face { body: h.body, face },
                occurrence: h.occurrence.clone(),
                copies_of: Vec::new(),
            });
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
        let OperationKind::Drill {
            oversize_ok: false, ..
        } = &op.kind
        else {
            return None;
        };
        if op.suppressed || self.cam_on_lathe(setup) {
            return None;
        }
        let tool = setup
            .machine
            .as_deref()
            .and_then(|m| self.state().cam.machine(m))
            .and_then(|m| m.tools.get(op.tool))?;
        if !matches!(tool.shape, crate::cam::ToolKind::Drill { .. }) {
            return None;
        }
        let sf = self.cam_setup_frame(setup).ok()?;
        let holes = self.cam_holes(setup, &sf).ok()?;
        let (picked, added) = self.cam_hole_selection(setup, op, &holes).ok()?;
        // The hole the drill is most over.
        let mut worst: Option<(f64, &FoundHole)> = None;
        for h in picked.iter().chain(&added).filter_map(|&i| holes.get(i)) {
            let allowed = match &h.thread {
                Some(t) => t.major - t.pitch + crate::cam::hole_tools::TAP_DRILL_OVER,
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
                round(t.major - t.pitch),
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
        let point_of = |h: &FoundHole| {
            let mut input =
                json!({"kind": "point", "at": {"body": h.body.to_string(), "face": h.drill_face}});
            if !h.occurrence.is_empty() {
                input["occurrence"] = json!(h.occurrence.to_string());
            }
            input
        };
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
                    .collect()
            } else {
                vec![point_of(h)]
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
                        .collect()
                } else {
                    kind["holes"] = json!({
                        "mode": "diameter_range",
                        "min": round(low),
                        "max": round(high),
                        "same_top": true,
                    });
                    vec![point_of(&holes[at[0].members[0]])]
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
                if missing > 0 && setup.stock_material.is_none() {
                    words.push_str(&match ask.material {
                        Some(m) => format!(
                            " The setup has no Stock Material: the made tools' speeds are for {}, your default.",
                            m.label()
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
        let material = setup.stock_material.or(ask.material);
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
        tap_drill: h.thread.as_ref().map(|t| t.major - t.pitch),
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
    a.hole == b.hole
        && a.end == b.end
        && a.partial == b.partial
        && a.countersink == b.countersink
        && a.open == b.open
        && a.thread.as_ref().map(|t| &t.designation) == b.thread.as_ref().map(|t| &t.designation)
        && a.thread.as_ref().map(|t| t.depth) == b.thread.as_ref().map(|t| t.depth)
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

    #[test]
    fn a_modelled_threads_bore_is_taken_only_while_it_is_there() {
        let around = 3.0 + AROUND;
        let c = bore([20.0, 20.0]);
        assert!(bore_stands(&c, around, block([20.0, 20.0], false)));
        // Near an edge, most of the turn in material: still a hole.
        assert!(bore_stands(
            &bore([3.1, 20.0]),
            around,
            block([3.1, 20.0], false)
        ));
        // Filled, or the body moved (far, or by a little).
        assert!(!bore_stands(&c, around, block([20.0, 20.0], true)));
        assert!(!bore_stands(&c, around, block([40.0, 20.0], false)));
        for off in [0.1, 0.5, 1.0] {
            assert!(
                !bore_stands(&c, around, block([20.0 + off, 20.0], false)),
                "moved by {off}"
            );
        }
        // Nothing around it: a wider hole or a pocket there now.
        assert!(!bore_stands(&c, around, |p| Some(vec![false; p.len()])));
        // A kernel that cannot tell.
        assert!(!bore_stands(&c, around, |_| None));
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
        };
        assert!(cone.ends(&wall));
        wall.around = None;
        assert!(!cone.ends(&wall));
        wall.radius = 2.5;
        assert!(cone.ends(&wall));
    }
}
